//! The guard: it judges a worker's run, before anything from it is
//! published, against the rules of the implementation queues RFC.
//!
//! The checks run in a fixed order and the first refusal is the answer, so
//! that an answer is stable. The guard reads the dispatcher's clone and
//! writes nothing to it.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    fmt,
    ops::Bound,
    path::{Path, PathBuf},
    rc::Rc,
};

use git2::{ErrorCode, ObjectType, Oid, Reference, Repository, Signature, Tree, TreeEntry};
use serde_yaml::{Mapping, Value};
use time::OffsetDateTime;

use super::{
    agent::AgentDefinition,
    history::{
        Bounds, HistoryProblem, Merged, Reader, Snapshot, Version, Visit, check_repository,
        is_ancestor, is_regular, lookup, merge_base, merge_paths, reachable, snapshot, status_of,
        ticket_front_matter, unreadable, visited,
    },
    identity::FactoryIdentity,
    paths::{
        PathProblem, check_tree_names, ci_paths_of, ci_seconds, is_ci_path, is_ci_second,
        is_special, special_fold, write_escaped,
    },
    workflow::Workflow,
};
use crate::canonical::{
    CanonicalItem, Comment, ItemId, front_matter, parse_item, ticket_fields, validate_context,
};

/// When the run began and ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RunWindow {
    pub began: OffsetDateTime,
    pub ended: OffsetDateTime,
}

/// What the guard judges.
#[derive(Clone, Debug)]
pub struct GuardInput<'a> {
    /// The ticket the worker was assigned.
    pub ticket: &'a ItemId,
    /// The publication remote's name.
    pub remote: &'a str,
    /// The primary branch's name.
    pub primary: &'a str,
    /// The refs the worker was given, by full name.
    pub given: &'a BTreeMap<String, Oid>,
    /// The refs the worker returned, as it listed them.
    pub returned: &'a [(String, Oid)],
    pub worker: &'a FactoryIdentity,
    pub run: RunWindow,
    pub workflow: &'a Workflow,
    pub agent: &'a AgentDefinition,
    /// The item IDs the caller knows.
    pub known_ids: &'a BTreeSet<ItemId>,
}

/// A run the guard passes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuardPass {
    /// The refs to publish: the ticket's branch when its tip is a new
    /// commit, and each new ticket's branch.
    pub refs: BTreeMap<String, Oid>,
    /// The commits the run made, in ID order.
    pub new_commits: Vec<Oid>,
    /// The new tickets' IDs, in order.
    pub new_tickets: Vec<ItemId>,
    /// The status the ticket had when the run began.
    pub began: String,
    /// The status the run left it at.
    pub status: String,
}

/// A run the guard refuses: the rule, what it was about and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuardRefusal {
    pub rule: GuardRule,
    pub subject: GuardSubject,
    pub reason: GuardReason,
}

/// The rule that refused, by the RFC's numbering; `Repository` is the checks
/// on the clone itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuardRule {
    Repository,
    NewCommits,
    Refs,
    Origin,
    Manyhands,
    Elsewhere,
    Paths,
    NewTickets,
}

impl GuardRule {
    /// The RFC's rule number; none for the repository checks.
    pub fn number(self) -> Option<u8> {
        match self {
            GuardRule::Repository => None,
            GuardRule::NewCommits => Some(1),
            GuardRule::Refs => Some(2),
            GuardRule::Origin => Some(3),
            GuardRule::Manyhands => Some(4),
            GuardRule::Elsewhere => Some(5),
            GuardRule::Paths => Some(6),
            GuardRule::NewTickets => Some(7),
        }
    }
}

/// What a refusal is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GuardSubject {
    Repository,
    Ref(String),
    Commit(Oid),
    Object(Oid),
    Path(String),
}

/// Why a rule refused. Each rule uses some of them; the list is the guard's
/// whole vocabulary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuardReason {
    // The repository checks.
    Grafts,
    Shallow,
    ReplaceRefs,
    Alternates,
    CommitGraph,
    MissingObject,
    WrongObjectType,
    MalformedTree,
    GitDirectory,
    TooLarge,
    Unreadable,
    // Rule 2, refs.
    InvalidRef,
    RepeatedRef,
    NotACommit,
    GivenBranchMissing,
    TicketBranchMissing,
    PrimaryMissing,
    GivenNotPublished,
    NotFromGiven,
    RefChanged,
    TooManyTickets,
    // Rule 1, new commits.
    AuthorNotWorker,
    CommitterNotWorker,
    TooManyParents,
    ParentNotAllowed,
    TimeOutsideRun,
    TooManyCommits,
    TicketUnreadable,
    StatusNotAllowed,
    ReservedFieldChanged,
    OtherTicketChanged,
    PersonOnlyFile,
    // Rules 3 and 7, merge bases.
    NoMergeBase,
    SeveralMergeBases,
    // Rule 6, paths.
    NotUtf8,
    ManyhandsAlias,
    ShortName,
    FoldsAlike,
    // Rule 4, under `.manyhands/`.
    TicketNotRegular,
    TicketNotConforming,
    FieldProblem,
    OutsideTheTicket,
    CommentChanged,
    CommentNotRegular,
    CommentNotConforming,
    CommentAuthor,
    CommentTime,
    KnownId,
    IdTime,
    TooManyComments,
    // Rule 7, new tickets.
    NotFromPrimary,
    TicketMissing,
    OutsideTheNewTicket,
    ReservedFieldSet,
    ClosureSet,
    StatusReserved,
}

impl GuardReason {
    /// The reason as the guard's answer writes it.
    pub fn as_str(self) -> &'static str {
        match self {
            GuardReason::Grafts => "grafts",
            GuardReason::Shallow => "shallow",
            GuardReason::ReplaceRefs => "replace_refs",
            GuardReason::Alternates => "alternates",
            GuardReason::CommitGraph => "commit_graph",
            GuardReason::MissingObject => "missing_object",
            GuardReason::WrongObjectType => "wrong_object_type",
            GuardReason::MalformedTree => "malformed_tree",
            GuardReason::GitDirectory => "git_directory",
            GuardReason::TooLarge => "too_large",
            GuardReason::Unreadable => "unreadable",
            GuardReason::InvalidRef => "invalid_ref",
            GuardReason::RepeatedRef => "repeated_ref",
            GuardReason::NotACommit => "not_a_commit",
            GuardReason::GivenBranchMissing => "given_branch_missing",
            GuardReason::TicketBranchMissing => "ticket_branch_missing",
            GuardReason::PrimaryMissing => "primary_missing",
            GuardReason::GivenNotPublished => "given_not_published",
            GuardReason::NotFromGiven => "not_from_given",
            GuardReason::RefChanged => "ref_changed",
            GuardReason::TooManyTickets => "too_many_tickets",
            GuardReason::AuthorNotWorker => "author_not_worker",
            GuardReason::CommitterNotWorker => "committer_not_worker",
            GuardReason::TooManyParents => "too_many_parents",
            GuardReason::ParentNotAllowed => "parent_not_allowed",
            GuardReason::TimeOutsideRun => "time_outside_run",
            GuardReason::TooManyCommits => "too_many_commits",
            GuardReason::TicketUnreadable => "ticket_unreadable",
            GuardReason::StatusNotAllowed => "status_not_allowed",
            GuardReason::ReservedFieldChanged => "reserved_field_changed",
            GuardReason::OtherTicketChanged => "other_ticket_changed",
            GuardReason::PersonOnlyFile => "person_only_file",
            GuardReason::NoMergeBase => "no_merge_base",
            GuardReason::SeveralMergeBases => "several_merge_bases",
            GuardReason::NotUtf8 => "not_utf8",
            GuardReason::ManyhandsAlias => "manyhands_alias",
            GuardReason::ShortName => "short_name",
            GuardReason::FoldsAlike => "folds_alike",
            GuardReason::TicketNotRegular => "ticket_not_regular",
            GuardReason::TicketNotConforming => "ticket_not_conforming",
            GuardReason::FieldProblem => "field_problem",
            GuardReason::OutsideTheTicket => "outside_the_ticket",
            GuardReason::CommentChanged => "comment_changed",
            GuardReason::CommentNotRegular => "comment_not_regular",
            GuardReason::CommentNotConforming => "comment_not_conforming",
            GuardReason::CommentAuthor => "comment_author",
            GuardReason::CommentTime => "comment_time",
            GuardReason::KnownId => "known_id",
            GuardReason::IdTime => "id_time",
            GuardReason::TooManyComments => "too_many_comments",
            GuardReason::NotFromPrimary => "not_from_primary",
            GuardReason::TicketMissing => "ticket_missing",
            GuardReason::OutsideTheNewTicket => "outside_the_new_ticket",
            GuardReason::ReservedFieldSet => "reserved_field_set",
            GuardReason::ClosureSet => "closure_set",
            GuardReason::StatusReserved => "status_reserved",
        }
    }
}

impl fmt::Display for GuardRefusal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.rule.number() {
            Some(number) => write!(formatter, "rule {number}")?,
            None => write!(formatter, "repository")?,
        }
        write!(formatter, ": ")?;
        match &self.subject {
            GuardSubject::Repository => write!(formatter, "repository")?,
            GuardSubject::Ref(text) | GuardSubject::Path(text) => write_escaped(formatter, text)?,
            GuardSubject::Commit(oid) | GuardSubject::Object(oid) => write!(formatter, "{oid}")?,
        }
        write!(formatter, ": {}", self.reason.as_str())
    }
}

impl std::error::Error for GuardRefusal {}

/// Judges the run `input` describes against the clone `repository`.
pub fn guard(repository: &Repository, input: &GuardInput<'_>) -> Result<GuardPass, GuardRefusal> {
    guard_with(repository, input, &Bounds::DEFAULT)
}

/// [`guard`] with its bounds given, so that a test can show each one at a
/// small limit.
///
/// The steps of the order: the repository checks and the published refs;
/// rule 2's names and S; the new commits; rule 2's T; rule 1; rule 3; rule 6;
/// rule 4; rule 5; rule 7; K-14's check of every new commit; the answer.
pub(crate) fn guard_with(
    repository: &Repository,
    input: &GuardInput<'_>,
    bounds: &Bounds,
) -> Result<GuardPass, GuardRefusal> {
    check_repository(repository).map_err(history)?;
    let reader = Reader::new(repository, *bounds);
    let published = read_published(&reader, input)?;
    let returned = check_refs(&reader, input, bounds, &published)?;
    let new_commits = enumerate_new_commits(&reader, &returned, bounds, &published)?;
    check_tip(&reader, bounds, &returned, &published, &new_commits)?;
    check_new_commits(&reader, input, &published, &new_commits)?;
    let snapshots = check_origin(&reader, &returned, &published)?;
    let judged = judge(&snapshots.s, &snapshots.t, &snapshots.b, &snapshots.m);
    let mut names_checked = HashSet::new();
    check_paths(&reader, returned.t, GuardRule::Paths, &mut names_checked)?;
    let mut judging = Judging {
        reader: &reader,
        input,
        bounds,
        published: &published,
        returned: &returned,
        new_commits: &new_commits,
        snapshots: &snapshots,
        judged: &judged,
        known: Known::new(input, &published, &returned),
        new_comments: 0,
        names_checked,
        memo: Memo::default(),
    };
    let statuses = judging.check_manyhands()?;
    judging.check_elsewhere()?;
    judging.check_new_tickets()?;
    judging.check_every_commit(&statuses)?;

    let mut refs = BTreeMap::new();
    if new_commits.contains(&returned.t) {
        refs.insert(returned.branch.clone(), returned.t);
    }
    let mut new_tickets = Vec::new();
    for (id, name, tip) in &returned.new_tickets {
        refs.insert(name.clone(), *tip);
        new_tickets.push(id.clone());
    }
    new_tickets.sort();
    Ok(GuardPass {
        refs,
        new_commits,
        new_tickets,
        began: statuses.began,
        status: statuses.status,
    })
}

fn refusal(rule: GuardRule, subject: GuardSubject, reason: GuardReason) -> GuardRefusal {
    GuardRefusal {
        rule,
        subject,
        reason,
    }
}

fn reference(name: &str) -> GuardSubject {
    GuardSubject::Ref(name.to_owned())
}

/// A problem with the clone or its history, reported under the repository
/// with the object it names as the subject; a merge base problem is rule 3's,
/// with the first commit as the subject.
fn history(problem: HistoryProblem) -> GuardRefusal {
    let (rule, subject, reason) = match problem {
        HistoryProblem::NoMergeBase(first, _) => (
            GuardRule::Origin,
            GuardSubject::Commit(first),
            GuardReason::NoMergeBase,
        ),
        HistoryProblem::SeveralMergeBases(first, _) => (
            GuardRule::Origin,
            GuardSubject::Commit(first),
            GuardReason::SeveralMergeBases,
        ),
        other => {
            let (subject, reason) = repository_problem(other);
            (GuardRule::Repository, subject, reason)
        }
    };
    refusal(rule, subject, reason)
}

/// The subject and the reason of a problem that is the repository's own.
fn repository_problem(problem: HistoryProblem) -> (GuardSubject, GuardReason) {
    match problem {
        HistoryProblem::Grafts => (GuardSubject::Repository, GuardReason::Grafts),
        HistoryProblem::Shallow => (GuardSubject::Repository, GuardReason::Shallow),
        HistoryProblem::ReplaceRefs => (GuardSubject::Repository, GuardReason::ReplaceRefs),
        HistoryProblem::Alternates => (GuardSubject::Repository, GuardReason::Alternates),
        HistoryProblem::CommitGraph => (GuardSubject::Repository, GuardReason::CommitGraph),
        HistoryProblem::MissingObject(oid) => {
            (GuardSubject::Object(oid), GuardReason::MissingObject)
        }
        HistoryProblem::WrongObjectType(oid) => {
            (GuardSubject::Object(oid), GuardReason::WrongObjectType)
        }
        HistoryProblem::MalformedTree(oid) => {
            (GuardSubject::Object(oid), GuardReason::MalformedTree)
        }
        HistoryProblem::GitDirectory(oid) => (GuardSubject::Object(oid), GuardReason::GitDirectory),
        HistoryProblem::TooLarge(Some(oid)) => (GuardSubject::Object(oid), GuardReason::TooLarge),
        HistoryProblem::TooLarge(None) => (GuardSubject::Repository, GuardReason::TooLarge),
        // Rule 3's, taken before this is asked.
        HistoryProblem::NoMergeBase(..) | HistoryProblem::SeveralMergeBases(..) => {
            (GuardSubject::Repository, GuardReason::Unreadable)
        }
        // The rule that reads the file gives it its own reason.
        HistoryProblem::TicketUnreadable | HistoryProblem::Unreadable(_) => {
            (GuardSubject::Repository, GuardReason::Unreadable)
        }
    }
}

/// The commits that were published when the guard began.
struct Published {
    /// Those reachable from the ticket's published branch.
    ticket: BTreeSet<Oid>,
    /// Those reachable from any published ref.
    commits: BTreeSet<Oid>,
    /// Those reachable from the published primary, P.
    primary: BTreeSet<Oid>,
    /// The published primary's tip.
    p: Oid,
    /// The IDs that a local or a published branch of the clone names as
    /// `manyhands/ticket/<ID>` or `manyhands/document/<ID>`.
    named: BTreeSet<ItemId>,
}

/// Step 1, after the repository checks: reads the refs under
/// `refs/remotes/<remote>/` once, and the commits they reach, which are
/// the dispatcher's own and walked without a limit. A published ref that
/// points nowhere is left out.
fn read_published(reader: &Reader<'_>, input: &GuardInput<'_>) -> Result<Published, GuardRefusal> {
    let prefix = format!("refs/remotes/{}/", input.remote);
    let primary = format!("{prefix}{}", input.primary);
    let ticket = format!("{prefix}manyhands/ticket/{}", input.ticket);
    let mut tips: BTreeMap<Vec<u8>, Oid> = BTreeMap::new();
    let mut named = BTreeSet::new();
    let references = reader
        .repository()
        .references()
        .map_err(|error| history(unreadable(error)))?;
    for reference in references {
        let reference = reference.map_err(|error| history(unreadable(error)))?;
        named.extend(named_item(reference.name_bytes()));
        if !reference.name_bytes().starts_with(prefix.as_bytes()) {
            continue;
        }
        let name = reference.name_bytes().to_vec();
        match reference.resolve() {
            Ok(resolved) => {
                if let Some(oid) = resolved.target() {
                    tips.insert(name, oid);
                }
            }
            Err(error) if error.code() == ErrorCode::NotFound => {}
            Err(error) => return Err(history(unreadable(error))),
        }
    }
    let Some(&p) = tips.get(primary.as_bytes()) else {
        return Err(refusal(
            GuardRule::Refs,
            GuardSubject::Ref(primary),
            GuardReason::PrimaryMissing,
        ));
    };
    let nothing = BTreeSet::new();
    let all: Vec<Oid> = tips.values().copied().collect();
    let (commits, _) = reachable(reader, &all, &nothing, None).map_err(history)?;
    let primary = reachable(reader, &[p], &nothing, None).map_err(history)?.0;
    let ticket = match tips.get(ticket.as_bytes()) {
        Some(tip) => {
            reachable(reader, &[*tip], &nothing, None)
                .map_err(history)?
                .0
        }
        None => Vec::new(),
    };
    Ok(Published {
        ticket: ticket.into_iter().collect(),
        commits: commits.into_iter().collect(),
        primary: primary.into_iter().collect(),
        p,
        named,
    })
}

/// The item a branch's name gives an ID to (K-13): a local branch
/// `refs/heads/manyhands/ticket/<ID>` or `refs/heads/manyhands/document/<ID>`,
/// or the same under a remote, `refs/remotes/<remote>/manyhands/…`. A ref in
/// any other namespace names nothing: the quarantine refs (Cycle 05
/// obligation 4) and a worker's tags are not branches.
fn named_item(name: &[u8]) -> Option<ItemId> {
    let text = std::str::from_utf8(name).ok()?;
    let mut parts = text.rsplitn(4, '/');
    let id = parts.next()?;
    let kind = parts.next()?;
    let namespace = parts.next()?;
    let before = parts.next()?;
    if !matches!(kind, "ticket" | "document") || namespace != "manyhands" {
        return None;
    }
    let remote = before
        .strip_prefix("refs/remotes/")
        .is_some_and(|remote| !remote.is_empty());
    if before != "refs/heads" && !remote {
        return None;
    }
    id.parse().ok()
}

/// What rule 2's names and S leave: the refs under `refs/heads/` the worker
/// returned, and the commits that matter among them.
struct Returned {
    /// The ticket's branch.
    branch: String,
    /// The commit the worker was given.
    s: Oid,
    /// The worker's tip of the ticket's branch.
    t: Oid,
    /// The returned refs under `refs/heads/`, by name.
    heads: BTreeMap<String, Oid>,
    /// The new tickets: ID, branch and tip.
    new_tickets: Vec<(ItemId, String, Oid)>,
}

/// Step 2, rule 2's names and S. Refs outside `refs/heads/` are dropped:
/// they are never published.
fn check_refs(
    reader: &Reader<'_>,
    input: &GuardInput<'_>,
    bounds: &Bounds,
    published: &Published,
) -> Result<Returned, GuardRefusal> {
    let branch = format!("refs/heads/manyhands/ticket/{}", input.ticket);
    let mut heads = BTreeMap::new();
    for (name, oid) in input.returned {
        if !name.starts_with("refs/heads/") {
            continue;
        }
        // `Reference::is_valid_name` panics on a NUL.
        if name.contains('\0') || !Reference::is_valid_name(name) {
            return Err(refusal(
                GuardRule::Refs,
                reference(name),
                GuardReason::InvalidRef,
            ));
        }
        if heads.insert(name.clone(), *oid).is_some() {
            return Err(refusal(
                GuardRule::Refs,
                reference(name),
                GuardReason::RepeatedRef,
            ));
        }
        match reader.header(*oid) {
            Ok((_, ObjectType::Commit)) => {}
            Ok(_) => {
                return Err(refusal(
                    GuardRule::Refs,
                    reference(name),
                    GuardReason::NotACommit,
                ));
            }
            Err(problem) => return Err(history(problem)),
        }
    }
    let Some(&s) = input.given.get(&branch) else {
        return Err(refusal(
            GuardRule::Refs,
            reference(&branch),
            GuardReason::GivenBranchMissing,
        ));
    };
    let Some(&t) = heads.get(&branch) else {
        return Err(refusal(
            GuardRule::Refs,
            reference(&branch),
            GuardReason::TicketBranchMissing,
        ));
    };
    if !published.ticket.contains(&s) {
        return Err(refusal(
            GuardRule::Refs,
            GuardSubject::Commit(s),
            GuardReason::GivenNotPublished,
        ));
    }
    // Every other returned ref is as it was given, or a new ticket's branch.
    let mut new_tickets = Vec::new();
    for (name, oid) in input.returned {
        if !name.starts_with("refs/heads/") || *name == branch {
            continue;
        }
        match input.given.get(name) {
            Some(given) if given == oid => {}
            Some(_) => {
                return Err(refusal(
                    GuardRule::Refs,
                    reference(name),
                    GuardReason::RefChanged,
                ));
            }
            None => {
                let id = name
                    .strip_prefix("refs/heads/manyhands/ticket/")
                    .and_then(|text| text.parse::<ItemId>().ok());
                let Some(id) = id else {
                    return Err(refusal(
                        GuardRule::Refs,
                        reference(name),
                        GuardReason::RefChanged,
                    ));
                };
                if new_tickets.len() >= bounds.new_tickets {
                    return Err(refusal(
                        GuardRule::Refs,
                        reference(name),
                        GuardReason::TooManyTickets,
                    ));
                }
                new_tickets.push((id, name.clone(), *oid));
            }
        }
    }
    Ok(Returned {
        branch,
        s,
        t,
        heads,
        new_tickets,
    })
}

/// Step 3: the new commits, those reachable from a returned ref and not
/// published, counted as they are enumerated, in ID order.
fn enumerate_new_commits(
    reader: &Reader<'_>,
    returned: &Returned,
    bounds: &Bounds,
    published: &Published,
) -> Result<Vec<Oid>, GuardRefusal> {
    let tips: Vec<Oid> = returned.heads.values().copied().collect();
    let (mut commits, _) = reachable(reader, &tips, &published.commits, Some(bounds.new_commits))
        .map_err(|problem| match problem {
        HistoryProblem::TooLarge(None) => refusal(
            GuardRule::NewCommits,
            GuardSubject::Repository,
            GuardReason::TooManyCommits,
        ),
        other => history(other),
    })?;
    commits.sort();
    Ok(commits)
}

/// Step 4, rule 2's T: T is S; or a new commit whose own walk reached a
/// published commit that is S or descends from it; or a published commit of
/// the ticket's branch that descends from S. The check asks libgit2's graph
/// walk at most once, however many published commits T's walk reached.
fn check_tip(
    reader: &Reader<'_>,
    bounds: &Bounds,
    returned: &Returned,
    published: &Published,
    new_commits: &[Oid],
) -> Result<(), GuardRefusal> {
    let (s, t) = (returned.s, returned.t);
    let from_given = if t == s {
        true
    } else if new_commits.contains(&t) {
        let (_, reached) = reachable(reader, &[t], &published.commits, Some(bounds.new_commits))
            .map_err(history)?;
        // S itself is the common stop. Otherwise one walk down from every
        // stop, ending at S, answers for all of them: a question per stop
        // would be a walk of the history each, and the worker chooses how
        // many stops there are and in which order.
        reached.contains(&s) || {
            let (_, found) =
                reachable(reader, &reached, &BTreeSet::from([s]), None).map_err(history)?;
            found.contains(&s)
        }
    } else {
        published.ticket.contains(&t) && is_ancestor(reader, s, t).map_err(history)?
    };
    if from_given {
        Ok(())
    } else {
        Err(refusal(
            GuardRule::Refs,
            GuardSubject::Commit(t),
            GuardReason::NotFromGiven,
        ))
    }
}

/// Step 5, rule 1. For each new commit in ID order: the author and the
/// committer are the worker, at most two parents, each a new commit or one
/// reachable from the ticket's published branch or from P, and a committer
/// time within the run, to the second (the author's time is the worker's own
/// to set). Then, in the same order, every tree each new commit reaches goes
/// through the reader, each tree once, so that an intermediate commit's tree
/// is judged as T's is.
fn check_new_commits(
    reader: &Reader<'_>,
    input: &GuardInput<'_>,
    published: &Published,
    new_commits: &[Oid],
) -> Result<(), GuardRefusal> {
    let new: BTreeSet<Oid> = new_commits.iter().copied().collect();
    let first = input.run.began.unix_timestamp();
    let last = input.run.ended.unix_timestamp();
    let mut trees = Vec::with_capacity(new_commits.len());
    for &oid in new_commits {
        let commit = reader.commit(oid).map_err(history)?;
        let refuse = |reason| refusal(GuardRule::NewCommits, GuardSubject::Commit(oid), reason);
        let is_worker = |signature: &Signature<'_>| {
            signature.name_bytes() == input.worker.name.as_bytes()
                && signature.email_bytes() == input.worker.email.as_bytes()
        };
        if !is_worker(&commit.author()) {
            return Err(refuse(GuardReason::AuthorNotWorker));
        }
        if !is_worker(&commit.committer()) {
            return Err(refuse(GuardReason::CommitterNotWorker));
        }
        // libgit2 reads the first `author` and the first `committer` line and
        // stops a name at a NUL; Git's own formats read the last, and fsck
        // refuses all three.
        let header = reader.commit_header(oid).map_err(history)?;
        let lines = |key: &[u8]| {
            header
                .split(|byte| *byte == b'\n')
                .filter(|line| line.starts_with(key))
                .count()
        };
        if lines(b"author ") > 1 {
            return Err(refuse(GuardReason::AuthorNotWorker));
        }
        if lines(b"committer ") > 1 {
            return Err(refuse(GuardReason::CommitterNotWorker));
        }
        if header.contains(&0) {
            return Err(refusal(
                GuardRule::Repository,
                GuardSubject::Commit(oid),
                GuardReason::Unreadable,
            ));
        }
        if commit.parent_count() > 2 {
            return Err(refuse(GuardReason::TooManyParents));
        }
        for parent in commit.parent_ids() {
            if !(new.contains(&parent)
                || published.ticket.contains(&parent)
                || published.primary.contains(&parent))
            {
                return Err(refuse(GuardReason::ParentNotAllowed));
            }
        }
        let time = commit.time().seconds();
        if time < first || time > last {
            return Err(refuse(GuardReason::TimeOutsideRun));
        }
        trees.push(commit.tree_id());
    }
    for tree in trees {
        reader.check_trees(tree).map_err(history)?;
    }
    Ok(())
}

/// The four snapshots rules 3 and 5 judge, each taken once (K-3's totals
/// count each once).
struct Snapshots {
    s: Snapshot,
    t: Snapshot,
    b: Snapshot,
    m: Snapshot,
}

/// Step 6, rule 3's bases and snapshots: B is the merge base of T and P, M
/// the merge base of S and B; a base problem refuses under rule 3 with the
/// first commit asked about as the subject.
fn check_origin(
    reader: &Reader<'_>,
    returned: &Returned,
    published: &Published,
) -> Result<Snapshots, GuardRefusal> {
    let b = merge_base(reader, returned.t, published.p).map_err(history)?;
    let m = merge_base(reader, returned.s, b).map_err(history)?;
    Ok(Snapshots {
        s: snapshot(reader, returned.s).map_err(history)?,
        t: snapshot(reader, returned.t).map_err(history)?,
        b: snapshot(reader, b).map_err(history)?,
        m: snapshot(reader, m).map_err(history)?,
    })
}

/// E (K-6), the merge of S and B over M, and the agent's changes against it.
pub(crate) struct Judged {
    /// Every path E has, as a version or a conflict.
    expected: BTreeMap<Vec<u8>, Merged>,
    /// The paths that are the agent's changes: where T's version differs from
    /// E's, or E is a conflict. In path order.
    pub(crate) changes: Vec<Vec<u8>>,
}

/// E and the agent's changes, from the snapshots step 6 took.
pub(crate) fn judge(s: &Snapshot, t: &Snapshot, b: &Snapshot, m: &Snapshot) -> Judged {
    let expected = merge_paths(m, s, b);
    let mut changes: BTreeSet<Vec<u8>> = BTreeSet::new();
    for (path, outcome) in &expected {
        match outcome {
            Merged::Version(version) if t.get(path) == Some(*version) => {}
            _ => {
                changes.insert(path.clone());
            }
        }
    }
    // What T has that E lacks.
    for path in t.paths.keys() {
        if !expected.contains_key(path) {
            changes.insert(path.clone());
        }
    }
    Judged {
        expected,
        changes: changes.into_iter().collect(),
    }
}

/// The paths that are the agent's changes (K-6), as the tables of rule 3 ask
/// for them: [`judge`] over four snapshots.
#[cfg(test)]
pub(crate) fn agent_changes(
    s: &Snapshot,
    t: &Snapshot,
    b: &Snapshot,
    m: &Snapshot,
) -> Vec<Vec<u8>> {
    judge(s, t, b, m).changes
}

/// Step 7, rule 6: `check_tree_names` on every tree of the commit `commit`,
/// each distinct tree once, at the first path the walk reaches it by, the
/// root first and each folder in entry order. A refusal's subject is the
/// folder's path with the offending name, under `rule`: rule 6 itself for T,
/// rule 7 for a new ticket's tip. `checked` holds the trees that passed, so
/// that a tree shared by several tips is judged once, as a root or as a folder
/// (K-9's root checks are not made of a folder).
fn check_paths(
    reader: &Reader<'_>,
    commit: Oid,
    rule: GuardRule,
    checked: &mut HashSet<(Oid, bool)>,
) -> Result<(), GuardRefusal> {
    struct Frame<'a> {
        tree: Tree<'a>,
        next: usize,
        /// The bytes of path before this tree's entry names.
        prefix: usize,
    }
    let root = reader.commit(commit).map_err(history)?.tree_id();
    if !checked.insert((root, true)) {
        return Ok(());
    }
    let mut path: Vec<u8> = Vec::new();
    let tree = reader.tree(root).map_err(history)?;
    check_tree_names(&tree, true).map_err(|problem| paths_refusal(rule, &path, problem))?;
    let mut stack = vec![Frame {
        tree,
        next: 0,
        prefix: 0,
    }];
    while let Some(top) = stack.len().checked_sub(1) {
        let frame = &mut stack[top];
        let mut folder = None;
        while folder.is_none() {
            let Some(entry) = frame.tree.get(frame.next) else {
                break;
            };
            frame.next += 1;
            if entry.kind() == Some(ObjectType::Tree) {
                folder = Some((entry.id(), entry.name_bytes().to_vec()));
            }
        }
        path.truncate(frame.prefix);
        let Some((id, name)) = folder else {
            stack.pop();
            continue;
        };
        if !checked.insert((id, false)) {
            continue;
        }
        path.extend_from_slice(&name);
        path.push(b'/');
        let tree = reader.tree(id).map_err(history)?;
        check_tree_names(&tree, false).map_err(|problem| paths_refusal(rule, &path, problem))?;
        stack.push(Frame {
            tree,
            next: 0,
            prefix: path.len(),
        });
    }
    Ok(())
}

/// `rule`'s refusal of `problem` in the folder at `folder` (its path with a
/// trailing `/`, or nothing for the root): the subject is the folder's path
/// joined with the offending name, which for names that fold alike is the
/// second of the two in byte order.
fn paths_refusal(rule: GuardRule, folder: &[u8], problem: PathProblem) -> GuardRefusal {
    let (name, reason) = match problem {
        PathProblem::NotUtf8(bytes) => (bytes, GuardReason::NotUtf8),
        PathProblem::ManyhandsAlias(name) => (name.into_bytes(), GuardReason::ManyhandsAlias),
        PathProblem::ShortName(name) => (name.into_bytes(), GuardReason::ShortName),
        PathProblem::FoldsAlike(_, second) => (second.into_bytes(), GuardReason::FoldsAlike),
    };
    let mut path = folder.to_vec();
    path.extend_from_slice(&name);
    refusal(
        rule,
        GuardSubject::Path(String::from_utf8_lossy(&path).into_owned()),
        reason,
    )
}

/// What rule 4 learned of the ticket: S's status and T's, and S's raw front
/// matter, which every new commit's file is compared with (K-14).
struct Statuses {
    began: String,
    status: String,
    front: Mapping,
}

/// Whether an ID's time, the milliseconds of its ULID, is within the run: from
/// the run's start floored to the second to its end rounded up to the next
/// (R-27).
fn id_in_run(id: &ItemId, run: &RunWindow) -> bool {
    let Ok(ulid) = ulid::Ulid::from_string(&id.to_string()) else {
        return false;
    };
    let time = i128::from(ulid.timestamp_ms());
    let first = i128::from(run.began.unix_timestamp()) * 1000;
    let last =
        i128::from(run.ended.unix_timestamp() + i64::from(run.ended.nanosecond() > 0)) * 1000;
    first <= time && time <= last
}

/// The item ID an entry's name gives, with `suffix` taken off it.
fn item_name(name: &[u8], suffix: &str) -> Option<ItemId> {
    std::str::from_utf8(name)
        .ok()?
        .strip_suffix(suffix)?
        .parse()
        .ok()
}

/// The folder `name` in `tree`, through the reader.
fn folder<'a>(
    reader: &Reader<'a>,
    tree: &Tree<'a>,
    name: &[u8],
) -> Result<Option<Tree<'a>>, HistoryProblem> {
    for entry in tree.iter() {
        if entry.name_bytes() == name {
            return if entry.kind() == Some(ObjectType::Tree) {
                reader.tree(entry.id()).map(Some)
            } else {
                Ok(None)
            };
        }
    }
    Ok(None)
}

/// The IDs `commit` names under `.manyhands/`: a ticket folder, a comment
/// folder or a comment file (K-13).
fn ids_at(reader: &Reader<'_>, commit: Oid) -> Result<BTreeSet<ItemId>, HistoryProblem> {
    let mut ids = BTreeSet::new();
    let root = reader.tree(reader.commit(commit)?.tree_id())?;
    let Some(manyhands) = folder(reader, &root, b".manyhands")? else {
        return Ok(ids);
    };
    if let Some(tickets) = folder(reader, &manyhands, b"tickets")? {
        ids.extend(
            tickets
                .iter()
                .filter_map(|entry| item_name(entry.name_bytes(), "")),
        );
    }
    if let Some(comments) = folder(reader, &manyhands, b"comments")? {
        for entry in comments.iter() {
            ids.extend(item_name(entry.name_bytes(), ""));
            if entry.kind() == Some(ObjectType::Tree) {
                let inside = reader.tree(entry.id())?;
                ids.extend(
                    inside
                        .iter()
                        .filter_map(|file| item_name(file.name_bytes(), ".md")),
                );
            }
        }
    }
    Ok(ids)
}

/// Which IDs are known (K-13): the caller's, those a branch ref of the clone
/// names (`manyhands/ticket/<ID>` or `manyhands/document/<ID>`, local or under
/// a remote; no other ref names an item), the assigned ticket's, each new
/// ticket's, each new comment that passed its rule (4 or 7), the ID of each
/// changed managed document that rule 5 took in, and those S and P name under
/// `.manyhands/`, which are read the first time they are asked for.
struct Known {
    /// The caller's, the branch refs', the assigned ticket's, each new
    /// comment that passed, and each managed document's ID rule 5 took in.
    fixed: BTreeSet<ItemId>,
    /// The new tickets' IDs.
    tickets: BTreeSet<ItemId>,
    s: Oid,
    p: Oid,
    at: Option<BTreeSet<ItemId>>,
}

impl Known {
    fn new(input: &GuardInput<'_>, published: &Published, returned: &Returned) -> Known {
        let mut fixed = input.known_ids.clone();
        fixed.extend(published.named.iter().cloned());
        fixed.insert(input.ticket.clone());
        Known {
            fixed,
            tickets: returned
                .new_tickets
                .iter()
                .map(|(id, ..)| id.clone())
                .collect(),
            s: returned.s,
            p: published.p,
            at: None,
        }
    }

    /// Whether `id` is known: a new ticket's included.
    fn knows(&mut self, reader: &Reader<'_>, id: &ItemId) -> Result<bool, HistoryProblem> {
        Ok(self.tickets.contains(id) || self.known_before(reader, id)?)
    }

    /// Whether `id` is known other than as a new ticket's: a new ticket's own
    /// ID is its own, and no other new ticket has it.
    fn known_before(&mut self, reader: &Reader<'_>, id: &ItemId) -> Result<bool, HistoryProblem> {
        if self.fixed.contains(id) {
            return Ok(true);
        }
        if self.at.is_none() {
            let mut ids = ids_at(reader, self.s)?;
            ids.extend(ids_at(reader, self.p)?);
            self.at = Some(ids);
        }
        Ok(self.at.as_ref().is_some_and(|ids| ids.contains(id)))
    }
}

/// What rules 4, 5 and 7 and K-14's check of every new commit judge a run
/// with: the snapshots step 6 took and E and the agent's changes from them,
/// each once, and what the checks share (the known IDs, the new comments
/// taken in, the memos).
struct Judging<'a, 'r> {
    reader: &'r Reader<'a>,
    input: &'r GuardInput<'r>,
    bounds: &'r Bounds,
    published: &'r Published,
    returned: &'r Returned,
    /// The new commits, in ID order.
    new_commits: &'r [Oid],
    snapshots: &'r Snapshots,
    judged: &'r Judged,
    known: Known,
    /// The new comments rules 4 and 7 have taken in, in all: K-3's bound
    /// counts them together.
    new_comments: usize,
    /// The trees whose names rule 6 has judged, for T and each new ticket,
    /// each with whether it was judged as a root: a root has checks a folder
    /// has not, so a tree judged as a folder is judged again as a root.
    names_checked: HashSet<(Oid, bool)>,
    memo: Memo,
}

/// The entries of a folder below a root name that are the second part of a
/// CI path beginning with that name, by name: name and version. Shared by
/// every root name and tree that reaches the folder with the same second
/// parts ([`ci_seconds`]).
type CiChildren = Rc<Vec<(Vec<u8>, Version)>>;

/// What a root name holds of CI configuration (K-14, decision 17).
enum CiName {
    /// A name that is a one-part CI path, with its version.
    Path(Version),
    /// A folder that is the first part of a longer one and holds a CI path
    /// below it: the folder's tree and its CI children, by name.
    Folder {
        first: &'static str,
        tree: Oid,
        children: CiChildren,
    },
}

/// A comparison of CI folders: the first part, the commit's tree and its
/// parents' trees, none for absent.
type CiPair = (&'static str, Option<Oid>, Vec<Option<Oid>>);

/// A root tree's CI names, by the name as the tree spells it.
type CiState = BTreeMap<Vec<u8>, CiName>;

/// What K-14 has judged, so that a file or a tree shared by many commits is
/// judged once: the verdict is a function of the blob or of the trees.
#[derive(Default)]
struct Memo {
    /// Blobs of the assigned ticket's file that passed.
    assigned: HashSet<Oid>,
    /// Blobs of a new ticket's file that passed.
    new_tickets: HashSet<Oid>,
    /// The special-file check's projections and comparisons.
    specials: Specials,
    /// The tickets trees, with the tickets trees of the parents they were
    /// compared with, that passed the check of the other tickets' files.
    other_tickets: HashSet<(Option<Oid>, Vec<Option<Oid>>)>,
    /// Each tickets tree's `ticket.md` versions by folder name, built once.
    ticket_files: HashMap<Oid, Rc<BTreeMap<Vec<u8>, Version>>>,
    /// The `ticket.md` version in each folder tree, read once: many names of
    /// a tickets tree may name one folder.
    folder_files: HashMap<Oid, Option<Version>>,
    /// The CI configuration of each root tree, built once.
    ci_states: HashMap<Oid, Rc<CiState>>,
    /// The CI entries of each folder below a root name, by the folder's
    /// tree and the second parts the root name reads there ([`ci_seconds`]),
    /// scanned once: `.gitea` and `.forgejo` share one copy, which holds
    /// only their CI children.
    ci_children: HashMap<(Oid, u64), CiChildren>,
    /// The root trees, with their parents' root trees, sorted and
    /// deduplicated, that passed the CI check.
    ci_commits: HashSet<(Oid, Vec<Oid>)>,
    /// The comparisons of differing CI folders that passed: the first part,
    /// the commit's tree and its parents' trees, none for absent.
    ci_compared: HashSet<CiPair>,
}

/// The special projection of a tree: what it holds of special names
/// (`.gitattributes`, `.gitmodules`, by any spelling a file system reads as
/// one), at any depth. Its own entries so named, with their versions, and,
/// for each folder that holds any special name, the folder's projection. A
/// tree that holds none has the empty projection, `0`. Projections are
/// interned, so that two trees hold the same special names at the same
/// paths, with the same versions, if and only if their projections are the
/// same number; the junk beside the specials, and the trees' IDs, do not
/// matter.
#[derive(Default, PartialEq, Eq, Hash)]
struct Content {
    /// Entries so named, with their versions.
    direct: BTreeMap<Vec<u8>, Version>,
    /// Folders whose projections are not empty, by name.
    nested: BTreeMap<Vec<u8>, usize>,
}

/// The ticket's raw keys that T may not change: the five field keys the
/// workflow reserves, the ticket's own identity and closure, its slug, and the
/// workflow's reserved fields (R-7).
fn protected_keys(workflow: &Workflow) -> Vec<String> {
    let mut keys: Vec<String> = ["queue", "priority", "assignee", "worker", "worker_since"]
        .into_iter()
        .filter(|key| workflow.is_reserved_field(key))
        .map(str::to_owned)
        .collect();
    keys.extend(["closed_at", "closed_by", "id", "slug"].map(str::to_owned));
    keys.extend(workflow.reserved_fields.iter().cloned());
    keys
}

/// The agent's changes at or under `.manyhands`, then all the others.
fn partition_changes(judged: &Judged) -> (Vec<&Vec<u8>>, Vec<&Vec<u8>>) {
    judged
        .changes
        .iter()
        .partition(|path| path.as_slice() == b".manyhands" || path.starts_with(b".manyhands/"))
}

/// A raw key's value, a null being an absent key (R-22).
fn raw<'m>(front: &'m Mapping, key: &str) -> Option<&'m Value> {
    front.get(key).filter(|value| !value.is_null())
}

impl Judging<'_, '_> {
    /// Whether `path` is one of the agent's changes.
    fn is_change(&self, path: &[u8]) -> bool {
        self.judged
            .changes
            .binary_search_by(|change| change.as_slice().cmp(path))
            .is_ok()
    }

    /// Step 8, rule 4: the ticket's own file, then each change under
    /// `.manyhands/`.
    fn check_manyhands(&mut self) -> Result<Statuses, GuardRefusal> {
        let ticket_path = ticket_file(self.input.ticket);
        let fail = |reason| {
            refusal(
                GuardRule::Manyhands,
                path_subject(ticket_path.as_bytes()),
                reason,
            )
        };
        let (began, status, text, front) = self.check_ticket(&ticket_path, &fail)?;
        self.check_comments(&ticket_path, &text)?;
        Ok(Statuses {
            began,
            status,
            front,
        })
    }

    /// S's `ticket.md` and T's against it: both regular and conforming, T
    /// without a field problem, the protected keys as S has them and the
    /// status S's or one the agent may set. Returns S's status, T's, T's text
    /// and S's raw front matter.
    fn check_ticket(
        &self,
        path: &str,
        fail: &dyn Fn(GuardReason) -> GuardRefusal,
    ) -> Result<(String, String, String, Mapping), GuardRefusal> {
        let (reader, snapshots) = (self.reader, self.snapshots);
        let s_version = snapshots
            .s
            .get(path.as_bytes())
            .filter(|version| version.mode == 0o100644)
            .ok_or_else(|| fail(GuardReason::TicketUnreadable))?;
        let s_front = match ticket_front_matter(reader, self.returned.s, self.input.ticket) {
            Ok(Some(front)) => front,
            Ok(None) | Err(HistoryProblem::TicketUnreadable) => {
                return Err(fail(GuardReason::TicketUnreadable));
            }
            Err(problem) => return Err(history(problem)),
        };
        let s_text = String::from_utf8(
            reader
                .blob(s_version.id, reader.item_bytes(), false)
                .map_err(history)?,
        )
        .map_err(|_| fail(GuardReason::TicketUnreadable))?;
        if !matches!(
            parse_item(Path::new(path), &s_text),
            Ok(CanonicalItem::Ticket(_))
        ) {
            return Err(fail(GuardReason::TicketUnreadable));
        }
        let began = status_of(&s_front).ok_or_else(|| fail(GuardReason::TicketUnreadable))?;

        let (text, t_front) = conforming_ticket(
            reader,
            snapshots.t.get(path.as_bytes()),
            path,
            self.is_change(path.as_bytes()),
            GuardReason::TicketUnreadable,
            fail,
        )?;
        if protected_keys(self.input.workflow)
            .iter()
            .any(|key| raw(&s_front, key) != raw(&t_front, key))
        {
            return Err(fail(GuardReason::ReservedFieldChanged));
        }
        let status = status_of(&t_front).ok_or_else(|| fail(GuardReason::TicketNotConforming))?;
        if !status_allowed(self.input, &began, &status) {
            return Err(fail(GuardReason::StatusNotAllowed));
        }
        Ok((began, status, text, s_front))
    }

    /// The agent's changes under `.manyhands/` besides the ticket's file: a
    /// change to or removal of what S or E has in the ticket's comment folder
    /// is `comment_changed`, anything else that is not a new comment is
    /// `outside_the_ticket`; each new comment is then judged.
    fn check_comments(&mut self, ticket_path: &str, t_text: &str) -> Result<(), GuardRefusal> {
        let folder = format!(".manyhands/comments/{}/", self.input.ticket).into_bytes();
        let snapshots = self.snapshots;
        let judged = self.judged;
        let mut new: Vec<(Vec<u8>, ItemId, Version)> = Vec::new();
        for path in partition_changes(judged).0 {
            if path.as_slice() == ticket_path.as_bytes() {
                continue;
            }
            let refuse = |reason| refusal(GuardRule::Manyhands, path_subject(path), reason);
            let existing =
                snapshots.s.get(path).is_some() || self.judged.expected.contains_key(path);
            let Some(name) = path.strip_prefix(folder.as_slice()) else {
                return Err(refuse(GuardReason::OutsideTheTicket));
            };
            if existing {
                return Err(refuse(GuardReason::CommentChanged));
            }
            let id = item_name(name, ".md").filter(|_| !name.contains(&b'/'));
            let (Some(id), Some(version)) = (id, snapshots.t.get(path)) else {
                return Err(refuse(GuardReason::OutsideTheTicket));
            };
            self.count_new_comment(GuardRule::Manyhands, path)?;
            new.push((path.clone(), id, version));
        }
        if new.is_empty() {
            return Ok(());
        }
        // The comments of the folder at T that the run did not add, so that a
        // new comment's parent can be one of them.
        let after = {
            let mut end = folder.clone();
            end.pop();
            end.push(b'/' + 1);
            end
        };
        let added: BTreeSet<&Vec<u8>> = new.iter().map(|(path, ..)| path).collect();
        let existing: Vec<(Vec<u8>, Version)> = snapshots
            .t
            .paths
            .range::<[u8], _>((
                Bound::Included(folder.as_slice()),
                Bound::Excluded(after.as_slice()),
            ))
            .filter(|(path, _)| !added.contains(path))
            .map(|(path, version)| (path.clone(), *version))
            .collect();
        self.judge_comments(GuardRule::Manyhands, ticket_path, t_text, &new, &existing)
    }

    /// Counts a new comment toward K-3's bound, which rules 4 and 7 share.
    fn count_new_comment(&mut self, rule: GuardRule, path: &[u8]) -> Result<(), GuardRefusal> {
        self.new_comments += 1;
        if self.new_comments > self.bounds.new_comments {
            return Err(refusal(
                rule,
                path_subject(path),
                GuardReason::TooManyComments,
            ));
        }
        Ok(())
    }

    /// The new comments `new` of one ticket, whose file at its tip is
    /// `ticket_text`, judged under `rule`: each a regular file within the item
    /// bound, one `validate_context` over the ticket, the folder's other
    /// comments `existing` and the new ones, then each one's author, time and
    /// ID. A published file over its bound, not UTF-8 or not a file is left
    /// out of the context: a reply to it is not conforming.
    fn judge_comments(
        &mut self,
        rule: GuardRule,
        ticket_path: &str,
        ticket_text: &str,
        new: &[(Vec<u8>, ItemId, Version)],
        existing: &[(Vec<u8>, Version)],
    ) -> Result<(), GuardRefusal> {
        let reader = self.reader;
        let mut sources: Vec<(PathBuf, String)> =
            vec![(PathBuf::from(ticket_path), ticket_text.to_owned())];
        let mut texts = BTreeMap::new();
        for (path, _, version) in new {
            let refuse = |reason| refusal(rule, path_subject(path), reason);
            if version.mode != 0o100644 {
                return Err(refuse(GuardReason::CommentNotRegular));
            }
            let bytes = reader
                .blob(version.id, reader.item_bytes(), true)
                .map_err(history)?;
            let text =
                String::from_utf8(bytes).map_err(|_| refuse(GuardReason::CommentNotConforming))?;
            texts.insert(path.to_vec(), text);
        }
        for (path, version) in existing {
            if !is_regular(version.mode) {
                continue;
            }
            match reader.blob(version.id, reader.item_bytes(), false) {
                Ok(bytes) => {
                    if let Ok(text) = String::from_utf8(bytes) {
                        sources.push((
                            PathBuf::from(String::from_utf8_lossy(path).into_owned()),
                            text,
                        ));
                    }
                }
                Err(HistoryProblem::TooLarge(_)) => {}
                Err(problem) => return Err(history(problem)),
            }
        }
        sources.extend(texts.iter().map(|(path, text)| {
            (
                PathBuf::from(String::from_utf8_lossy(path).into_owned()),
                text.clone(),
            )
        }));
        let context = validate_context(sources);
        let worker = self.input.worker.text();
        let first = self.input.run.began.unix_timestamp();
        let ended = self.input.run.ended;
        for (path, id, _) in new {
            let refuse = |reason| refusal(rule, path_subject(path), reason);
            let named = PathBuf::from(String::from_utf8_lossy(path).into_owned());
            let comment: Option<&Comment> = context.items.iter().find_map(|item| match item {
                CanonicalItem::Comment(comment) if comment.id == *id => Some(comment),
                _ => None,
            });
            let comment = match comment {
                Some(comment) if !context.problems.iter().any(|problem| problem.path == named) => {
                    comment
                }
                _ => return Err(refuse(GuardReason::CommentNotConforming)),
            };
            if comment.created_by.as_deref() != Some(worker.as_str()) {
                return Err(refuse(GuardReason::CommentAuthor));
            }
            // K-10, "within the run": the start is judged to the second, as
            // rule 1 judges a committer's time, and the end exactly (D-20).
            if comment.created_at.unix_timestamp() < first || comment.created_at > ended {
                return Err(refuse(GuardReason::CommentTime));
            }
            if self.known.knows(reader, id).map_err(history)? {
                return Err(refuse(GuardReason::KnownId));
            }
            if !id_in_run(id, &self.input.run) {
                return Err(refuse(GuardReason::IdTime));
            }
            // Another item of the run may not take it.
            self.known.fixed.insert(id.clone());
        }
        Ok(())
    }

    /// Step 9, rule 5: the agent's changes outside `.manyhands/`.
    fn check_elsewhere(&mut self) -> Result<(), GuardRefusal> {
        let mut seen: BTreeSet<ItemId> = BTreeSet::new();
        let mut moved: Option<BTreeSet<ItemId>> = None;
        let reader = self.reader;
        let judged = self.judged;
        for path in partition_changes(judged).1 {
            let refuse = |reason| refusal(GuardRule::Elsewhere, path_subject(path), reason);
            let text = String::from_utf8_lossy(path);
            if text
                .split('/')
                .any(|part| is_special(part, ".gitattributes") || is_special(part, ".gitmodules"))
                || is_ci_path(path)
            {
                return Err(refuse(GuardReason::PersonOnlyFile));
            }
            let Some(version) = self.snapshots.t.get(path).filter(|v| is_regular(v.mode)) else {
                continue;
            };
            if !is_document_path(path) {
                continue;
            }
            let bytes = reader
                .blob(version.id, self.bounds.document_bytes, true)
                .map_err(history)?;
            let Some(id) = managed_id(&bytes) else {
                continue;
            };
            if !seen.insert(id.clone()) {
                return Err(refuse(GuardReason::KnownId));
            }
            if self.known.knows(reader, &id).map_err(history)? {
                if moved.is_none() {
                    moved = Some(self.removed_ids()?);
                }
                let at_path = self.expected_id(path)?;
                let kept = at_path.as_ref() == Some(&id)
                    || moved.as_ref().is_some_and(|ids| ids.contains(&id));
                if !kept {
                    return Err(refuse(GuardReason::KnownId));
                }
            }
            // Another item of the run may not take it, whichever rule meets
            // it second (K-12, K-13).
            self.known.fixed.insert(id);
        }
        Ok(())
    }

    /// The managed document's ID E has at `path`, when it has one there.
    fn expected_id(&self, path: &[u8]) -> Result<Option<ItemId>, GuardRefusal> {
        let Some(Merged::Version(version)) = self.judged.expected.get(path) else {
            return Ok(None);
        };
        self.document_id(*version)
    }

    /// The IDs of the managed documents E has at paths T no longer has.
    fn removed_ids(&self) -> Result<BTreeSet<ItemId>, GuardRefusal> {
        let mut ids = BTreeSet::new();
        for path in &self.judged.changes {
            if self.snapshots.t.get(path).is_some() || !is_document_path(path) {
                continue;
            }
            if let Some(Merged::Version(version)) = self.judged.expected.get(path) {
                ids.extend(self.document_id(*version)?);
            }
        }
        Ok(ids)
    }

    /// The managed document's ID in the file `version` names, when it is a
    /// regular file within the document bound: a published file over it has
    /// none.
    fn document_id(&self, version: Version) -> Result<Option<ItemId>, GuardRefusal> {
        if !is_regular(version.mode) {
            return Ok(None);
        }
        match self
            .reader
            .blob(version.id, self.bounds.document_bytes, false)
        {
            Ok(bytes) => Ok(managed_id(&bytes)),
            Err(HistoryProblem::TooLarge(_)) => Ok(None),
            Err(problem) => Err(history(problem)),
        }
    }
}

/// The path of the ticket `id`'s `ticket.md`.
fn ticket_file(id: &ItemId) -> String {
    format!(".manyhands/tickets/{id}/ticket.md")
}

/// The mode of a folder's entry.
const FOLDER_MODE: u32 = 0o040000;

/// The object and raw mode of a tree's entry.
fn entry_version(entry: &TreeEntry<'_>) -> Version {
    Version {
        id: entry.id(),
        mode: entry.filemode_raw() as u32,
    }
}

/// Whether the ticket may be left at `status` by a run that began at `began`:
/// that status, or one the agent may set that the workflow does not reserve
/// (R-8).
fn status_allowed(input: &GuardInput<'_>, began: &str, status: &str) -> bool {
    status == began
        || (input.agent.may_set.iter().any(|allowed| allowed == status)
            && !input.workflow.is_reserved_status(status))
}

/// A ticket's file at `version`, read as rules 4 and 7 read one: a regular
/// file (mode `100644`) within the item bound, UTF-8 with front matter,
/// conforming and without a field problem. `unparsed` is the reason for bytes
/// or front matter that cannot be read. Returns the text and the raw front
/// matter.
fn conforming_ticket(
    reader: &Reader<'_>,
    version: Option<Version>,
    path: &str,
    parsed: bool,
    unparsed: GuardReason,
    fail: &dyn Fn(GuardReason) -> GuardRefusal,
) -> Result<(String, Mapping), GuardRefusal> {
    let version = version
        .filter(|version| version.mode == 0o100644)
        .ok_or_else(|| fail(GuardReason::TicketNotRegular))?;
    let bytes = reader
        .blob(version.id, reader.item_bytes(), parsed)
        .map_err(history)?;
    let text = String::from_utf8(bytes).map_err(|_| fail(unparsed))?;
    let front = front_matter(&text).ok_or_else(|| fail(unparsed))?;
    let Ok(CanonicalItem::Ticket(ticket)) = parse_item(Path::new(path), &text) else {
        return Err(fail(GuardReason::TicketNotConforming));
    };
    if !ticket_fields(&ticket).problems.is_empty() {
        return Err(fail(GuardReason::FieldProblem));
    }
    Ok((text, front))
}

/// What a new ticket's file holds that only the factory may set (K-11).
#[derive(Clone, Copy)]
enum Reserved {
    /// A non-null key the workflow reserves.
    Field,
    /// `closed_at` or `closed_by`.
    Closure,
    /// A status the workflow reserves.
    Status,
}

/// What `front`, a new ticket's raw front matter, holds that is reserved.
fn reserved_in(workflow: &Workflow, front: &Mapping) -> Option<Reserved> {
    let field = front.iter().any(|(key, value)| {
        !value.is_null()
            && key
                .as_str()
                .is_some_and(|key| workflow.is_reserved_field(key))
    });
    if field {
        return Some(Reserved::Field);
    }
    if ["closed_at", "closed_by"]
        .iter()
        .any(|key| raw(front, key).is_some())
    {
        return Some(Reserved::Closure);
    }
    status_of(front)
        .filter(|status| workflow.is_reserved_status(status))
        .map(|_| Reserved::Status)
}

/// A problem met in rule 7: a merge base problem is rule 7's, with the first
/// commit asked about as the subject, any other is as everywhere.
fn new_ticket_history(problem: HistoryProblem) -> GuardRefusal {
    match problem {
        HistoryProblem::NoMergeBase(first, _) => refusal(
            GuardRule::NewTickets,
            GuardSubject::Commit(first),
            GuardReason::NoMergeBase,
        ),
        HistoryProblem::SeveralMergeBases(first, _) => refusal(
            GuardRule::NewTickets,
            GuardSubject::Commit(first),
            GuardReason::SeveralMergeBases,
        ),
        other => history(other),
    }
}

/// What a walk of [`diff_trees`] calls for each entry that differs: its path
/// and its version before and after, none for an entry that is absent. A
/// folder that is not entered is given as itself, with the mode of a folder.
type Leaf<'f> = dyn FnMut(&[u8], Option<Version>, Option<Version>) -> Result<(), GuardRefusal> + 'f;

/// Calls `visit` for every entry that differs between the tree `before` and
/// the tree `after` and is not a pair of folders to enter: a file, link or
/// submodule on either side, a file against a folder, and a folder that
/// `enter` says not to go into (given the folder's path), alone or against
/// another. The walk goes only into folders `enter` allows, so that it is
/// bounded by the entries of those folders however a tree is reused below
/// the others; it is a stack of frames and stops at the first refusal `visit`
/// gives.
fn diff_trees(
    reader: &Reader<'_>,
    before: Oid,
    after: Oid,
    enter: &dyn Fn(&[u8]) -> bool,
    visit: &mut Leaf<'_>,
) -> Result<(), GuardRefusal> {
    struct Frame<'a> {
        before: Option<Tree<'a>>,
        after: Option<Tree<'a>>,
        next: usize,
        /// The bytes of path before this tree's entry names.
        prefix: usize,
    }
    if before == after {
        return Ok(());
    }
    let mut path: Vec<u8> = Vec::new();
    let mut stack = vec![Frame {
        before: Some(reader.tree(before).map_err(history)?),
        after: Some(reader.tree(after).map_err(history)?),
        next: 0,
        prefix: 0,
    }];
    while let Some(top) = stack.len().checked_sub(1) {
        let frame = &mut stack[top];
        path.truncate(frame.prefix);
        let after_len = frame.after.as_ref().map_or(0, Tree::len);
        let before_len = frame.before.as_ref().map_or(0, Tree::len);
        let index = frame.next;
        if index >= after_len + before_len {
            stack.pop();
            continue;
        }
        frame.next += 1;
        visited(Visit::Walk, 1);
        // The entries of `after`, then those only `before` has.
        let (name, now, was) = if index < after_len {
            let tree = frame.after.as_ref().expect("an after tree has entries");
            let entry = tree.get(index).expect("an entry within the length");
            let was = frame
                .before
                .as_ref()
                .and_then(|tree| tree.get_name_bytes(entry.name_bytes()))
                .map(|entry| entry_version(&entry));
            (
                entry.name_bytes().to_vec(),
                Some(entry_version(&entry)),
                was,
            )
        } else {
            let tree = frame.before.as_ref().expect("a before tree has entries");
            let entry = tree
                .get(index - after_len)
                .expect("an entry within the length");
            let kept = frame
                .after
                .as_ref()
                .is_some_and(|tree| tree.get_name_bytes(entry.name_bytes()).is_some());
            if kept {
                continue;
            }
            (
                entry.name_bytes().to_vec(),
                None,
                Some(entry_version(&entry)),
            )
        };
        if now == was {
            continue;
        }
        path.extend_from_slice(&name);
        let is_folder = |version: Option<Version>| version.is_some_and(|v| v.mode == FOLDER_MODE);
        // A folder is entered when no file stands against it, and the walk may.
        let both_or_alone = |version: Option<Version>| version.is_none() || is_folder(version);
        let enters = (is_folder(was) || is_folder(now))
            && both_or_alone(was)
            && both_or_alone(now)
            && enter(&path);
        if !enters {
            visit(&path, was, now)?;
            continue;
        }
        let descend = |version: Option<Version>| match version {
            Some(version) => reader.tree(version.id).map(Some).map_err(history),
            None => Ok(None),
        };
        let frame = Frame {
            before: descend(was)?,
            after: descend(now)?,
            next: 0,
            prefix: path.len() + 1,
        };
        path.push(b'/');
        stack.push(frame);
    }
    Ok(())
}

impl Judging<'_, '_> {
    /// Step 10, rule 7: each new ticket, in ID order.
    fn check_new_tickets(&mut self) -> Result<(), GuardRefusal> {
        let returned = self.returned;
        let mut tickets: Vec<&(ItemId, String, Oid)> = returned.new_tickets.iter().collect();
        tickets.sort_by(|first, second| first.0.cmp(&second.0));
        for (id, name, tip) in tickets {
            self.check_new_ticket(id, name, *tip)?;
        }
        Ok(())
    }

    /// One new ticket: its ID unknown and its time within the run; every new
    /// commit under its tip built on the primary; its changes from the merge
    /// base with P only its own `ticket.md`, which is absent there, and new
    /// comments in its own folder; the file regular, conforming and free of
    /// what is reserved; its comments as rule 4 judges them.
    fn check_new_ticket(&mut self, id: &ItemId, name: &str, tip: Oid) -> Result<(), GuardRefusal> {
        let reader = self.reader;
        let on_branch = |reason| refusal(GuardRule::NewTickets, reference(name), reason);
        if self.known.known_before(reader, id).map_err(history)? {
            return Err(on_branch(GuardReason::KnownId));
        }
        if !id_in_run(id, &self.input.run) {
            return Err(on_branch(GuardReason::IdTime));
        }
        self.check_built_on_primary(tip)?;
        let base = merge_base(reader, tip, self.published.p).map_err(new_ticket_history)?;
        check_paths(reader, tip, GuardRule::NewTickets, &mut self.names_checked)?;

        let path = ticket_file(id);
        let fail = |reason| refusal(GuardRule::NewTickets, path_subject(path.as_bytes()), reason);
        let before = lookup(reader, base, path.as_bytes()).map_err(history)?;
        let after = lookup(reader, tip, path.as_bytes()).map_err(history)?;
        if before.is_some() || after.is_none() {
            return Err(fail(GuardReason::TicketMissing));
        }
        let folder = format!(".manyhands/comments/{id}/").into_bytes();
        let new = self.new_ticket_changes(base, tip, path.as_bytes(), &folder)?;
        let (text, front) = conforming_ticket(
            reader,
            after,
            &path,
            true,
            GuardReason::TicketNotConforming,
            &fail,
        )?;
        match reserved_in(self.input.workflow, &front) {
            Some(Reserved::Field) => return Err(fail(GuardReason::ReservedFieldSet)),
            Some(Reserved::Closure) => return Err(fail(GuardReason::ClosureSet)),
            Some(Reserved::Status) => return Err(fail(GuardReason::StatusReserved)),
            None => {}
        }
        if new.is_empty() {
            return Ok(());
        }
        for (comment, ..) in &new {
            self.count_new_comment(GuardRule::NewTickets, comment)?;
        }
        let existing = self.comments_at(tip, &folder, &new)?;
        self.judge_comments(GuardRule::NewTickets, &path, &text, &new, &existing)
    }

    /// Every new commit reachable from `tip` has only parents that are new or
    /// reachable from P.
    fn check_built_on_primary(&self, tip: Oid) -> Result<(), GuardRefusal> {
        let reader = self.reader;
        let (commits, _) = reachable(
            reader,
            &[tip],
            &self.published.commits,
            Some(self.bounds.new_commits),
        )
        .map_err(history)?;
        for oid in commits {
            let commit = reader.commit(oid).map_err(history)?;
            for parent in commit.parent_ids() {
                if self.new_commits.binary_search(&parent).is_err()
                    && !self.published.primary.contains(&parent)
                {
                    return Err(refusal(
                        GuardRule::NewTickets,
                        GuardSubject::Commit(oid),
                        GuardReason::NotFromPrimary,
                    ));
                }
            }
        }
        Ok(())
    }

    /// The changes from `base` to `tip` of a new ticket: its own `ticket.md`,
    /// `ticket`, and files added to its comment folder `folder`, which are
    /// returned; anything else is `outside_the_new_ticket`. At most the
    /// new-comments bound are held: the shared count follows once the ticket's
    /// file has passed.
    fn new_ticket_changes(
        &self,
        base: Oid,
        tip: Oid,
        ticket: &[u8],
        folder: &[u8],
    ) -> Result<Vec<(Vec<u8>, ItemId, Version)>, GuardRefusal> {
        let reader = self.reader;
        let before = reader.commit(base).map_err(history)?.tree_id();
        let after = reader.commit(tip).map_err(history)?.tree_id();
        let limit = self.bounds.new_comments;
        let mut new: Vec<(Vec<u8>, ItemId, Version)> = Vec::new();
        // The walk goes along the new ticket's own folders and no further;
        // any other entry that differs is outside it.
        let id = ticket
            .strip_prefix(b".manyhands/tickets/")
            .and_then(|rest| rest.strip_suffix(b"/ticket.md"))
            .unwrap_or_default();
        let allowed: Vec<Vec<u8>> = [
            b".manyhands".to_vec(),
            b".manyhands/tickets".to_vec(),
            [b".manyhands/tickets/", id].concat(),
            b".manyhands/comments".to_vec(),
            [b".manyhands/comments/", id].concat(),
        ]
        .into();
        let enter = |path: &[u8]| allowed.iter().any(|folder| folder == path);
        diff_trees(reader, before, after, &enter, &mut |path, was, now| {
            if path == ticket {
                return Ok(());
            }
            let refuse = |reason| refusal(GuardRule::NewTickets, path_subject(path), reason);
            let name = path.strip_prefix(folder);
            let id = name.and_then(|name| item_name(name, ".md").filter(|_| !name.contains(&b'/')));
            let (None, Some(version), Some(id)) = (was, now, id) else {
                return Err(refuse(GuardReason::OutsideTheNewTicket));
            };
            if new.len() >= limit {
                return Err(refuse(GuardReason::TooManyComments));
            }
            new.push((path.to_vec(), id, version));
            Ok(())
        })?;
        Ok(new)
    }

    /// The files of the comment folder `folder` at `tip` that are not among
    /// the new comments.
    fn comments_at(
        &self,
        tip: Oid,
        folder: &[u8],
        new: &[(Vec<u8>, ItemId, Version)],
    ) -> Result<Vec<(Vec<u8>, Version)>, GuardRefusal> {
        let reader = self.reader;
        let named = &folder[..folder.len() - 1];
        let Some(version) = lookup(reader, tip, named)
            .map_err(history)?
            .filter(|version| version.mode == FOLDER_MODE)
        else {
            return Ok(Vec::new());
        };
        let added: BTreeSet<&Vec<u8>> = new.iter().map(|(path, ..)| path).collect();
        let tree = reader.tree(version.id).map_err(history)?;
        let mut files = Vec::new();
        for entry in tree.iter() {
            let mut path = folder.to_vec();
            path.extend_from_slice(entry.name_bytes());
            if !added.contains(&path) {
                files.push((path, entry_version(&entry)));
            }
        }
        Ok(files)
    }

    /// The new commits parents first: each comes after the new parents it
    /// has, and of the commits ready at once the smallest ID goes first (X-7).
    fn parents_first(&self) -> Result<Vec<Oid>, GuardRefusal> {
        let reader = self.reader;
        let mut waiting: BTreeMap<Oid, usize> = BTreeMap::new();
        let mut children: BTreeMap<Oid, Vec<Oid>> = BTreeMap::new();
        for &oid in self.new_commits {
            let commit = reader.commit(oid).map_err(history)?;
            let parents: BTreeSet<Oid> = commit
                .parent_ids()
                .filter(|parent| self.new_commits.binary_search(parent).is_ok())
                .collect();
            waiting.insert(oid, parents.len());
            for parent in parents {
                children.entry(parent).or_default().push(oid);
            }
        }
        let mut ready: BTreeSet<Oid> = waiting
            .iter()
            .filter(|(_, count)| **count == 0)
            .map(|(oid, _)| *oid)
            .collect();
        let mut order = Vec::with_capacity(waiting.len());
        while let Some(oid) = ready.pop_first() {
            order.push(oid);
            for child in children.get(&oid).into_iter().flatten() {
                if let Some(count) = waiting.get_mut(child) {
                    *count -= 1;
                    if *count == 0 {
                        ready.insert(*child);
                    }
                }
            }
        }
        Ok(order)
    }

    /// Step 11, K-14, reported under rule 1 with the commit as the subject.
    /// For each new commit, parents first (X-7), the commits ready at once in
    /// ID order: the assigned ticket's file, each new ticket's, every other
    /// ticket's, the special files and the CI configuration (decision 17).
    fn check_every_commit(&mut self, statuses: &Statuses) -> Result<(), GuardRefusal> {
        let ticket = ticket_file(self.input.ticket);
        let returned = self.returned;
        let mut ids: Vec<&ItemId> = returned.new_tickets.iter().map(|(id, ..)| id).collect();
        ids.sort();
        let files: Vec<String> = ids.iter().map(|id| ticket_file(id)).collect();
        let own: BTreeSet<Vec<u8>> = ids
            .iter()
            .copied()
            .chain([self.input.ticket])
            .map(|id| id.to_string().into_bytes())
            .collect();
        for oid in self.parents_first()? {
            self.check_assigned_file(oid, &ticket, statuses)?;
            for file in &files {
                self.check_new_file(oid, file)?;
            }
            self.check_other_tickets(oid, &own)?;
            self.check_special_files(oid)?;
            self.check_ci_files(oid)?;
        }
        Ok(())
    }

    /// The raw front matter of the ticket file at `path` in the commit `oid`:
    /// an unreadable file refuses. Its blob is charged once to the
    /// parsed-bytes bound (K-3), unless it is `given`, the blob S has there,
    /// which the agent neither added nor changed.
    fn front_in(&self, oid: Oid, path: &str, given: Option<Oid>) -> Result<Mapping, GuardRefusal> {
        let refuse = |reason| refusal(GuardRule::NewCommits, GuardSubject::Commit(oid), reason);
        let id = path
            .strip_prefix(".manyhands/tickets/")
            .and_then(|rest| rest.strip_suffix("/ticket.md"))
            .and_then(|id| id.parse::<ItemId>().ok())
            .ok_or_else(|| refuse(GuardReason::TicketUnreadable))?;
        if let Some(version) = lookup(self.reader, oid, path.as_bytes()).map_err(history)?
            && is_regular(version.mode)
            && Some(version.id) != given
        {
            self.reader.charge_parsed(version.id).map_err(history)?;
        }
        match ticket_front_matter(self.reader, oid, &id) {
            Ok(Some(front)) => Ok(front),
            Ok(None) | Err(HistoryProblem::TicketUnreadable) => {
                Err(refuse(GuardReason::TicketUnreadable))
            }
            Err(problem) => Err(history(problem)),
        }
    }

    /// The assigned ticket's file in the commit `oid`, when it has one:
    /// readable, with a status that is S's or allowed, and the protected keys
    /// as S has them. A file that passed once passes in every commit.
    fn check_assigned_file(
        &mut self,
        oid: Oid,
        path: &str,
        statuses: &Statuses,
    ) -> Result<(), GuardRefusal> {
        let refuse = |reason| refusal(GuardRule::NewCommits, GuardSubject::Commit(oid), reason);
        let Some(version) = lookup(self.reader, oid, path.as_bytes()).map_err(history)? else {
            return Ok(());
        };
        if is_regular(version.mode) && self.memo.assigned.contains(&version.id) {
            return Ok(());
        }
        let given = self.snapshots.s.get(path.as_bytes()).map(|s| s.id);
        let front = self.front_in(oid, path, given)?;
        let allowed = status_of(&front)
            .is_some_and(|status| status_allowed(self.input, &statuses.began, &status));
        if !allowed {
            return Err(refuse(GuardReason::StatusNotAllowed));
        }
        if protected_keys(self.input.workflow)
            .iter()
            .any(|key| raw(&statuses.front, key) != raw(&front, key))
        {
            return Err(refuse(GuardReason::ReservedFieldChanged));
        }
        self.memo.assigned.insert(version.id);
        Ok(())
    }

    /// A new ticket's file in the commit `oid`, when it has one: readable,
    /// with nothing reserved set, no closure and no reserved status.
    fn check_new_file(&mut self, oid: Oid, path: &str) -> Result<(), GuardRefusal> {
        let refuse = |reason| refusal(GuardRule::NewCommits, GuardSubject::Commit(oid), reason);
        let Some(version) = lookup(self.reader, oid, path.as_bytes()).map_err(history)? else {
            return Ok(());
        };
        if is_regular(version.mode) && self.memo.new_tickets.contains(&version.id) {
            return Ok(());
        }
        let front = self.front_in(oid, path, None)?;
        match reserved_in(self.input.workflow, &front) {
            Some(Reserved::Field | Reserved::Closure) => {
                return Err(refuse(GuardReason::ReservedFieldChanged));
            }
            Some(Reserved::Status) => return Err(refuse(GuardReason::StatusNotAllowed)),
            None => {}
        }
        self.memo.new_tickets.insert(version.id);
        Ok(())
    }

    /// The `ticket.md` versions of the ticket folders of the tickets tree
    /// `tree`, by folder name, built once per tree. A folder with no
    /// `ticket.md`, and anything that is not a folder, is left out: for
    /// K-14 it is as if absent.
    fn ticket_files(&mut self, tree: Oid) -> Result<Rc<BTreeMap<Vec<u8>, Version>>, GuardRefusal> {
        if let Some(done) = self.memo.ticket_files.get(&tree) {
            return Ok(done.clone());
        }
        let reader = self.reader;
        let tickets = reader.tree(tree).map_err(history)?;
        let mut files = BTreeMap::new();
        for entry in tickets.iter() {
            visited(Visit::Tickets, 1);
            if entry.kind() != Some(ObjectType::Tree) {
                continue;
            }
            let file = match self.memo.folder_files.get(&entry.id()) {
                Some(known) => *known,
                None => {
                    let folder = reader.tree(entry.id()).map_err(history)?;
                    let file = folder
                        .get_name_bytes(b"ticket.md")
                        .map(|file| entry_version(&file));
                    self.memo.folder_files.insert(entry.id(), file);
                    file
                }
            };
            if let Some(file) = file {
                files.insert(entry.name_bytes().to_vec(), file);
            }
        }
        let files = Rc::new(files);
        self.memo.ticket_files.insert(tree, files.clone());
        Ok(files)
    }

    /// Every other ticket's `ticket.md` in the commit `oid` has a version one
    /// of its parents has at that path, absent included, unless the commit's
    /// `.manyhands/tickets/` is one of its parents' tree. A commit with no
    /// parent is compared with an empty tree. Each tickets tree is summarised
    /// once and each pair of a tree and its parents' trees is compared once,
    /// so a run of commits that alternates between two large trees costs the
    /// two summaries and their joins.
    fn check_other_tickets(
        &mut self,
        oid: Oid,
        own: &BTreeSet<Vec<u8>>,
    ) -> Result<(), GuardRefusal> {
        let reader = self.reader;
        let tickets: &[u8] = b".manyhands/tickets";
        let commit = reader.commit(oid).map_err(history)?;
        let parents: Vec<Oid> = commit.parent_ids().collect();
        let mine = lookup(reader, oid, tickets).map_err(history)?;
        let mut theirs = Vec::new();
        for parent in &parents {
            theirs.push(lookup(reader, *parent, tickets).map_err(history)?);
        }
        if parents.is_empty() {
            theirs.push(None);
        }
        if theirs.contains(&mine) {
            return Ok(());
        }
        // A tickets path that is not a folder holds no ticket.
        let folder = |version: Option<Version>| version.filter(|v| v.mode == FOLDER_MODE);
        let mut others: Vec<Option<Oid>> = theirs
            .iter()
            .map(|version| folder(*version).map(|v| v.id))
            .collect();
        others.sort();
        others.dedup();
        if !self
            .memo
            .other_tickets
            .insert((folder(mine).map(|v| v.id), others))
        {
            return Ok(());
        }
        let mut summary = |version: Option<Version>| match folder(version) {
            Some(version) => self.ticket_files(version.id),
            None => Ok(Rc::new(BTreeMap::new())),
        };
        let mine = summary(mine)?;
        let mut parents = Vec::new();
        for version in theirs {
            parents.push(summary(version)?);
        }
        // The names where the commit differs from the first parent, joined
        // in one pass over the two sorted summaries; each other parent then
        // clears the names it agrees on.
        let mut differing: Vec<&Vec<u8>> = Vec::new();
        let (mut here, mut there) = (mine.iter().peekable(), parents[0].iter().peekable());
        loop {
            visited(Visit::Tickets, 1);
            match (here.peek(), there.peek()) {
                (None, None) => break,
                (Some((name, _)), None) => {
                    differing.push(name);
                    here.next();
                }
                (None, Some((name, _))) => {
                    differing.push(name);
                    there.next();
                }
                (Some((first, mine_version)), Some((second, their_version))) => {
                    match first.cmp(second) {
                        std::cmp::Ordering::Less => {
                            differing.push(first);
                            here.next();
                        }
                        std::cmp::Ordering::Greater => {
                            differing.push(second);
                            there.next();
                        }
                        std::cmp::Ordering::Equal => {
                            if mine_version != their_version {
                                differing.push(first);
                            }
                            here.next();
                            there.next();
                        }
                    }
                }
            }
        }
        for other in &parents[1..] {
            differing.retain(|name| mine.get(*name) != other.get(*name));
        }
        if differing.iter().any(|name| !own.contains(name.as_slice())) {
            return Err(refusal(
                GuardRule::NewCommits,
                GuardSubject::Commit(oid),
                GuardReason::OtherTicketChanged,
            ));
        }
        Ok(())
    }

    /// The CI configuration of a root tree ([`CI_PATHS`]), per root name: the
    /// version of a root name that is a one-part CI path, and, for a root
    /// folder that is the first part of a longer one (`.github`), the folder's
    /// tree with its CI children, shared by every name that reaches the same
    /// tree with the same set of second parts (`.github` and `.gitea` read
    /// different ones, so they share a tree's children only when the sets are
    /// equal). A root file or link that is only the first part of a longer path
    /// is no CI path, and neither is a root folder with no CI child: neither
    /// enters the state, which K-14 reads as absent. Built once per root
    /// tree: one pass over its root names, each name that is the first part
    /// of a CI path counting one toward K-3's entries in all (decision 10);
    /// no path is copied beyond the root name, so the state does not grow
    /// with the product of root names and children.
    fn ci_state(&mut self, tree: Oid) -> Result<Rc<CiState>, GuardRefusal> {
        if let Some(done) = self.memo.ci_states.get(&tree) {
            return Ok(done.clone());
        }
        let reader = self.reader;
        let root = reader.tree(tree).map_err(history)?;
        let mut state = CiState::new();
        for entry in root.iter() {
            let paths = ci_paths_of(entry.name_bytes());
            if paths.is_empty() {
                continue;
            }
            reader.count_compared(1).map_err(history)?;
            let version = entry_version(&entry);
            let name = entry.name_bytes().to_vec();
            if paths.iter().any(|parts| parts.len() == 1) {
                state.insert(name, CiName::Path(version));
            } else if version.mode == FOLDER_MODE {
                let first = paths[0][0];
                let children = self.ci_children(version.id, first, &paths)?;
                if !children.is_empty() {
                    state.insert(
                        name,
                        CiName::Folder {
                            first,
                            tree: version.id,
                            children,
                        },
                    );
                }
            }
        }
        let state = Rc::new(state);
        self.memo.ci_states.insert(tree, state.clone());
        Ok(state)
    }

    /// The entries of the folder `tree` that are the second part of a CI
    /// path beginning with `first` (`paths`, from [`ci_paths_of`]), by name:
    /// only those are copied. Scanned once per distinct tree and set of second
    /// parts, however many root names reach it, each name scanned counting
    /// toward K-3's entries in all.
    fn ci_children(
        &mut self,
        tree: Oid,
        first: &str,
        paths: &[&[&str]],
    ) -> Result<CiChildren, GuardRefusal> {
        debug_assert!(
            paths.iter().all(|parts| parts.first() == Some(&first)),
            "the paths begin with the folder's first part only"
        );
        let key = (tree, ci_seconds(first));
        if let Some(done) = self.memo.ci_children.get(&key) {
            return Ok(done.clone());
        }
        let reader = self.reader;
        let inside = reader.tree(tree).map_err(history)?;
        reader.count_compared(inside.len()).map_err(history)?;
        visited(Visit::Ci, inside.len());
        let mut children: Vec<(Vec<u8>, Version)> = inside
            .iter()
            .filter(|child| is_ci_second(paths, child.name_bytes()))
            .map(|child| (child.name_bytes().to_vec(), entry_version(&child)))
            .collect();
        children.sort_unstable_by(|left, right| left.0.cmp(&right.0));
        visited(Visit::CiCopied, children.len());
        let children = Rc::new(children);
        self.memo.ci_children.insert(key, children.clone());
        Ok(children)
    }

    /// Every CI path of the commit `oid` ([`CI_PATHS`], by any spelling a
    /// file system reads as one) has a version one of its parents has,
    /// absent included, as K-14 asks of the special files; otherwise the
    /// commit is refused (owner decision 17). The comparison is per root CI
    /// name: a one-part path by its version, a folder by its tree (equal to
    /// a parent's, every CI path below it is that parent's) and otherwise by
    /// its CI children. The verdict is a function of the commit's root tree
    /// and its parents' root trees, so each such set is judged once. Each
    /// root name counts one per parent toward K-3's entries in all, and the
    /// children of a pair of differing trees count once, as each distinct
    /// comparison is made once.
    fn check_ci_files(&mut self, oid: Oid) -> Result<(), GuardRefusal> {
        let reader = self.reader;
        let commit = reader.commit(oid).map_err(history)?;
        let tree = commit.tree_id();
        let mut parents = Vec::new();
        for parent in commit.parent_ids() {
            parents.push(reader.commit(parent).map_err(history)?.tree_id());
        }
        let mut others = parents.clone();
        others.sort();
        others.dedup();
        let key = (tree, others);
        if self.memo.ci_commits.contains(&key) {
            return Ok(());
        }
        let mine = self.ci_state(tree)?;
        let mut theirs = Vec::new();
        for parent in parents {
            theirs.push(self.ci_state(parent)?);
        }
        // A commit with no parent is compared with an empty tree.
        if theirs.is_empty() {
            theirs.push(Rc::default());
        }
        let names: BTreeSet<&Vec<u8>> = mine
            .keys()
            .chain(theirs.iter().flat_map(|state| state.keys()))
            .collect();
        for name in names {
            reader.count_compared(theirs.len()).map_err(history)?;
            visited(Visit::CiNames, theirs.len());
            let here = mine.get(name);
            let there: Vec<Option<&CiName>> = theirs.iter().map(|state| state.get(name)).collect();
            if !self.ci_name_holds(here, &there)? {
                return Err(refusal(
                    GuardRule::NewCommits,
                    GuardSubject::Commit(oid),
                    GuardReason::PersonOnlyFile,
                ));
            }
        }
        self.memo.ci_commits.insert(key);
        Ok(())
    }

    /// Whether a root CI name `here` in a commit holds against the same name
    /// `there` in its parents, none for a name that is absent.
    fn ci_name_holds(
        &mut self,
        here: Option<&CiName>,
        there: &[Option<&CiName>],
    ) -> Result<bool, GuardRefusal> {
        let tree_of = |name: Option<&CiName>| match name {
            Some(CiName::Folder { tree, .. }) => Some(*tree),
            _ => None,
        };
        let version_of = |name: Option<&CiName>| match name {
            Some(CiName::Path(version)) => Some(*version),
            _ => None,
        };
        let folder = [here].iter().chain(there).find_map(|name| match name {
            Some(CiName::Folder { first, .. }) => Some(*first),
            _ => None,
        });
        let Some(first) = folder else {
            let mine = version_of(here);
            return Ok(there.iter().any(|name| version_of(*name) == mine));
        };
        let mine = tree_of(here);
        if there.iter().any(|name| tree_of(*name) == mine) {
            return Ok(true);
        }
        let mut others: Vec<Option<Oid>> = there.iter().map(|name| tree_of(*name)).collect();
        others.sort();
        others.dedup();
        let key = (first, mine, others);
        if self.memo.ci_compared.contains(&key) {
            return Ok(true);
        }
        let empty = CiChildren::default();
        let children = |name: Option<&CiName>| match name {
            Some(CiName::Folder { children, .. }) => children.clone(),
            _ => empty.clone(),
        };
        let (mine, theirs) = (
            children(here),
            there.iter().map(|name| children(*name)).collect::<Vec<_>>(),
        );
        self.reader
            .count_compared(mine.len() + theirs.iter().map(|list| list.len()).sum::<usize>())
            .map_err(history)?;
        let at = |list: &CiChildren, name: &[u8]| {
            list.binary_search_by(|(have, _)| have.as_slice().cmp(name))
                .ok()
                .map(|index| list[index].1)
        };
        // Each child of the commit is a parent's; each child a parent has
        // that the commit lacks is lacking in a parent too. The folders are
        // all of one root name, so they hold the same second parts.
        let holds = mine
            .iter()
            .all(|(name, version)| theirs.iter().any(|list| at(list, name) == Some(*version)))
            && theirs.iter().all(|list| {
                list.iter().all(|(name, _)| {
                    at(&mine, name).is_some()
                        || theirs.iter().any(|other| at(other, name).is_none())
                })
            });
        if holds {
            self.memo.ci_compared.insert(key);
        }
        Ok(holds)
    }

    /// Every path in the commit `oid` whose last part is `.gitattributes` or
    /// `.gitmodules`, under any spelling a file system reads as one, has a
    /// version one of its parents has, absent included (see
    /// [`Specials::holds`]); otherwise the commit is refused.
    fn check_special_files(&mut self, oid: Oid) -> Result<(), GuardRefusal> {
        let reader = self.reader;
        let commit = reader.commit(oid).map_err(history)?;
        let mut parents = Vec::new();
        for parent in commit.parent_ids() {
            parents.push(reader.commit(parent).map_err(history)?.tree_id());
        }
        if self
            .memo
            .specials
            .holds(reader, commit.tree_id(), &parents)
            .map_err(history)?
        {
            return Ok(());
        }
        Err(refusal(
            GuardRule::NewCommits,
            GuardSubject::Commit(oid),
            GuardReason::PersonOnlyFile,
        ))
    }
}

/// K-14's special-file check, its projections and what it has compared,
/// kept for the run.
#[derive(Default)]
pub(super) struct Specials {
    /// The projection of each tree, built once (see [`Content`]).
    projection: HashMap<Oid, usize>,
    /// The content of each projection but the empty one, which is `0`: the
    /// projection `n` is `contents[n - 1]`.
    contents: Vec<Rc<Content>>,
    /// The projections by content, so that equal content is one projection.
    interned: HashMap<Rc<Content>, usize>,
    /// The content of the empty projection.
    empty: Rc<Content>,
    /// Projections, with the projections of the parents they were compared
    /// with, below which everything passed.
    compared: HashSet<(usize, Vec<usize>)>,
    /// The names every one of the projections holds, per set of parents'
    /// projections, found once.
    common: HashMap<Vec<usize>, Rc<Common>>,
}

/// The names that every one of some parents' projections holds.
#[derive(Default)]
struct Common {
    /// Special-named entries.
    direct: Vec<Vec<u8>>,
    /// Folders that hold special names.
    nested: Vec<Vec<u8>>,
}

impl Specials {
    /// Whether every special path of the tree `tree` (a name whose special
    /// fold is `.gitattributes` or `.gitmodules`, at any depth; a folder or
    /// submodule so named compared whole) has, in `tree`, the version, absent
    /// included, that one of the trees `parents` has at that path. A tree
    /// with no parent is compared with an empty tree.
    ///
    /// The comparison is of special projections, never of trees. Equal to a
    /// parent's, nothing special differs from that parent at any path, and
    /// the tree passes; with one parent, a different projection fails. With
    /// two or more parents the paths are compared by name where the
    /// projections differ, and only at the tree's own names and the names
    /// every parent holds: a name the tree lacks and some parent lacks too is
    /// absent at every path below it, as in that parent, and passes. A
    /// special-named entry must equal one parent's at that name (absent
    /// included), and a folder whose projection equals one parent's there
    /// passes; any other is compared in turn, a parent with no specials at
    /// the route standing for absence. A triple that passed is compared once
    /// for the run; one that did not (an answer of `false`, or an error) is
    /// compared again by a later call (see below). The names its parents hold
    /// in common are found once per set of parents. The work for one name
    /// compared is O(parents), at most two.
    ///
    /// The work, in K-3's terms: at most K-3's tree entries in all (Cycle 05
    /// decision 10). Building the projections is one pass over the entries
    /// of each distinct tree the check meets, each tree loaded through the
    /// reader, which validates it and counts its entries toward that bound
    /// once. A tree with one parent, or whose root projection equals a
    /// parent's, then costs a comparison of numbers. A merge costs, for each
    /// distinct triple it reaches, the tree's own names in that projection
    /// plus the names its parents' projections there hold in common and the
    /// tree lacks, and finding those common names costs, once per set of
    /// parents' projections, the names of the smallest of them. The triples
    /// a merge reaches can be as many as the product of its parents' routes
    /// that hold specials (two parents that keep different parts of one
    /// layout, crossed, give each pair of their routes a triple), and one
    /// projection of the tree can be paid for once per route. So every name
    /// compared and every name scanned for the common names counts toward
    /// the same bound as the entries validated, before it is looked at, and
    /// past it the check answers `TooLarge` with no object to name.
    ///
    /// A triple is kept in `compared` only when the call that took it
    /// answers that the tree holds; an answer of `false` or an error leaves
    /// no triple of its call behind, so the memo holds only triples below
    /// which everything passed.
    pub(super) fn holds(
        &mut self,
        reader: &Reader<'_>,
        tree: Oid,
        parents: &[Oid],
    ) -> Result<bool, HistoryProblem> {
        let root = self.projection_of(reader, tree)?;
        let mut there = Vec::new();
        for parent in parents {
            there.push(self.projection_of(reader, *parent)?);
        }
        // A commit with no parent is compared with an empty tree.
        if there.is_empty() {
            there.push(0);
        }
        // The triples this call takes into `compared` leave it again unless
        // the answer is that the tree holds: a triple is remembered only once
        // everything below it has passed.
        let mut fresh = Vec::new();
        let answer = self.compare(reader, root, there, &mut fresh);
        if !matches!(answer, Ok(true)) {
            for triple in fresh {
                self.compared.remove(&triple);
            }
        }
        answer
    }

    /// The comparison of [`Specials::holds`] from the projection `root` and
    /// its parents' projections `there`; the triples it takes into
    /// `compared` are added to `fresh`.
    fn compare(
        &mut self,
        reader: &Reader<'_>,
        root: usize,
        there: Vec<usize>,
        fresh: &mut Vec<(usize, Vec<usize>)>,
    ) -> Result<bool, HistoryProblem> {
        let mut pending = vec![(root, there)];
        while let Some((here, mut there)) = pending.pop() {
            there.sort();
            there.dedup();
            if there.contains(&here) {
                continue;
            }
            // Different from the only parent: some special path differs.
            if there.len() == 1 {
                return Ok(false);
            }
            if !self.compared.insert((here, there.clone())) {
                continue;
            }
            fresh.push((here, there.clone()));
            visited(Visit::Pairs, 1);
            let mine = self.content(here);
            let theirs: Vec<Rc<Content>> = there.iter().map(|id| self.content(*id)).collect();
            let common = self.common(reader, &there, &theirs)?;
            let names = mine.direct.keys().chain(
                common
                    .direct
                    .iter()
                    .filter(|name| !mine.direct.contains_key(*name)),
            );
            for name in names {
                reader.count_compared(1)?;
                visited(Visit::Special, 1);
                let version = mine.direct.get(name);
                if !theirs
                    .iter()
                    .any(|content| content.direct.get(name) == version)
                {
                    return Ok(false);
                }
            }
            let names = mine.nested.keys().chain(
                common
                    .nested
                    .iter()
                    .filter(|name| !mine.nested.contains_key(*name)),
            );
            for name in names {
                reader.count_compared(1)?;
                visited(Visit::Special, 1);
                let child = mine.nested.get(name).copied().unwrap_or(0);
                let below: Vec<usize> = theirs
                    .iter()
                    .map(|content| content.nested.get(name).copied().unwrap_or(0))
                    .collect();
                if !below.contains(&child) {
                    pending.push((child, below));
                }
            }
        }
        Ok(true)
    }

    /// The names every one of the projections `there` (sorted, with
    /// contents `theirs`) holds, found once per set: the smallest content's
    /// names that each other holds. The names scanned count toward K-3's
    /// entries in all first.
    fn common(
        &mut self,
        reader: &Reader<'_>,
        there: &[usize],
        theirs: &[Rc<Content>],
    ) -> Result<Rc<Common>, HistoryProblem> {
        if let Some(known) = self.common.get(there) {
            return Ok(known.clone());
        }
        let smallest = |size: fn(&Content) -> usize| {
            theirs
                .iter()
                .min_by_key(|content| size(content))
                .expect("two parents or more")
        };
        let direct = smallest(|content| content.direct.len());
        let nested = smallest(|content| content.nested.len());
        reader.count_compared(direct.direct.len() + nested.nested.len())?;
        visited(Visit::Special, direct.direct.len() + nested.nested.len());
        let common = Rc::new(Common {
            direct: direct
                .direct
                .keys()
                .filter(|name| theirs.iter().all(|other| other.direct.contains_key(*name)))
                .cloned()
                .collect(),
            nested: nested
                .nested
                .keys()
                .filter(|name| theirs.iter().all(|other| other.nested.contains_key(*name)))
                .cloned()
                .collect(),
        });
        self.common.insert(there.to_vec(), common.clone());
        Ok(common)
    }

    /// The content of the projection `projection`.
    fn content(&self, projection: usize) -> Rc<Content> {
        match projection.checked_sub(1) {
            Some(index) => self.contents[index].clone(),
            None => self.empty.clone(),
        }
    }

    /// The projection of the tree `root`, built once per distinct tree and
    /// iteratively from its entries and its folders' projections. The work is
    /// one pass over the entries of each tree the check meets.
    fn projection_of(&mut self, reader: &Reader<'_>, root: Oid) -> Result<usize, HistoryProblem> {
        struct Level<'a> {
            oid: Oid,
            tree: Tree<'a>,
            next: usize,
            /// The name of the entry this tree is the folder of.
            name: Vec<u8>,
            found: Content,
        }
        if let Some(done) = self.projection.get(&root) {
            return Ok(*done);
        }
        let mut stack = vec![Level {
            oid: root,
            tree: reader.tree(root)?,
            next: 0,
            name: Vec::new(),
            found: Content::default(),
        }];
        loop {
            let top = stack.len() - 1;
            let level = &mut stack[top];
            if level.next >= level.tree.len() {
                let done = stack.pop().expect("the level just looked at");
                let projection = if done.found == Content::default() {
                    0
                } else if let Some(known) = self.interned.get(&done.found) {
                    *known
                } else {
                    let content = Rc::new(done.found);
                    self.contents.push(content.clone());
                    let projection = self.contents.len();
                    self.interned.insert(content, projection);
                    projection
                };
                self.projection.insert(done.oid, projection);
                match stack.last_mut() {
                    None => return Ok(projection),
                    Some(parent) if projection != 0 => {
                        parent.found.nested.insert(done.name, projection);
                    }
                    Some(_) => {}
                }
                continue;
            }
            let (version, name) = {
                let entry = level
                    .tree
                    .get(level.next)
                    .expect("an entry within the length");
                (entry_version(&entry), entry.name_bytes().to_vec())
            };
            level.next += 1;
            visited(Visit::Special, 1);
            let text = String::from_utf8_lossy(&name);
            if is_special(&text, ".gitattributes") || is_special(&text, ".gitmodules") {
                level.found.direct.insert(name, version);
                continue;
            }
            if version.mode != FOLDER_MODE {
                continue;
            }
            match self.projection.get(&version.id) {
                Some(0) => {}
                Some(known) => {
                    level.found.nested.insert(name, *known);
                }
                None => {
                    let tree = reader.tree(version.id)?;
                    stack.push(Level {
                        oid: version.id,
                        tree,
                        next: 0,
                        name,
                        found: Content::default(),
                    });
                }
            }
        }
    }
}

/// Whether `path` is a document's, a `.md` file under `docs/` as discovery
/// reads it: the first part is `docs` as a file system reads it (K-9: the
/// ignorable code points removed and everything from a `:` dropped, as
/// [`special_fold`] does, and folded), so that `Docs/`, `DOCS/` and a folder
/// with a zero-width non-joiner count where a file system reads them so.
fn is_document_path(path: &[u8]) -> bool {
    let Some(slash) = path.iter().position(|byte| *byte == b'/') else {
        return false;
    };
    path.ends_with(b".md") && special_fold(&path[..slash]) == "docs"
}

/// The ID of the managed document `bytes` holds: its front matter has
/// `manyhands_managed: true` and an `id`.
fn managed_id(bytes: &[u8]) -> Option<ItemId> {
    let front = front_matter(std::str::from_utf8(bytes).ok()?)?;
    if front.get("manyhands_managed")?.as_bool() != Some(true) {
        return None;
    }
    front.get("id")?.as_str()?.parse().ok()
}

/// A path as a refusal's subject.
fn path_subject(path: &[u8]) -> GuardSubject {
    GuardSubject::Path(String::from_utf8_lossy(path).into_owned())
}
