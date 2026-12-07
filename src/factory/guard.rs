//! The guard: it judges a worker's run, before anything from it is
//! published, against the rules of the implementation queues RFC.
//!
//! The checks run in a fixed order and the first refusal is the answer, so
//! that an answer is stable. The guard reads the dispatcher's clone and
//! writes nothing to it.

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
};

use git2::{ErrorCode, ObjectType, Oid, Reference, Repository, Signature};
use time::OffsetDateTime;

use super::{
    agent::AgentDefinition,
    history::{
        Bounds, HistoryProblem, Reader, check_repository, is_ancestor, reachable, unreadable,
    },
    identity::FactoryIdentity,
    workflow::Workflow,
};
use crate::canonical::ItemId;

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
            GuardSubject::Ref(text) | GuardSubject::Path(text) => {
                for character in text.chars() {
                    if character.is_control() {
                        write!(formatter, "{}", character.escape_default())?;
                    } else {
                        write!(formatter, "{character}")?;
                    }
                }
            }
            GuardSubject::Commit(oid) | GuardSubject::Object(oid) => write!(formatter, "{oid}")?,
        }
        write!(formatter, ": {}", self.reason.as_str())
    }
}

/// Judges the run `input` describes against the clone `repository`.
pub fn guard(repository: &Repository, input: &GuardInput<'_>) -> Result<GuardPass, GuardRefusal> {
    guard_with(repository, input, &Bounds::DEFAULT)
}

/// [`guard`] with its bounds given, so that a test can show each one at a
/// small limit.
///
/// Steps 1 to 5 of the order: the repository checks and the published refs;
/// rule 2's names and S; the new commits; rule 2's T; rule 1.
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
        // Read from the tickets' files by the steps after these.
        began: String::new(),
        status: String::new(),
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
/// with the object it names as the subject.
fn history(problem: HistoryProblem) -> GuardRefusal {
    let (subject, reason) = match problem {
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
        HistoryProblem::Unreadable(_) => (GuardSubject::Repository, GuardReason::Unreadable),
    };
    refusal(GuardRule::Repository, subject, reason)
}

/// The commits that were published when the guard began.
struct Published {
    /// Those reachable from the ticket's published branch.
    ticket: BTreeSet<Oid>,
    /// Those reachable from any published ref.
    commits: BTreeSet<Oid>,
    /// Those reachable from the published primary, P.
    primary: BTreeSet<Oid>,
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
    let references = reader
        .repository()
        .references()
        .map_err(|error| history(unreadable(error)))?;
    for reference in references {
        let reference = reference.map_err(|error| history(unreadable(error)))?;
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
    if !tips.contains_key(primary.as_bytes()) {
        return Err(refusal(
            GuardRule::Refs,
            GuardSubject::Ref(primary),
            GuardReason::PrimaryMissing,
        ));
    }
    let nothing = BTreeSet::new();
    let all: Vec<Oid> = tips.values().copied().collect();
    let (commits, _) = reachable(reader, &all, &nothing, None).map_err(history)?;
    let primary = match tips.get(primary.as_bytes()) {
        Some(tip) => {
            reachable(reader, &[*tip], &nothing, None)
                .map_err(history)?
                .0
        }
        None => Vec::new(),
    };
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
    })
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
/// the ticket's branch that descends from S.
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
        let mut from_s = false;
        for commit in reached {
            if is_ancestor(reader, s, commit).map_err(history)? {
                from_s = true;
                break;
            }
        }
        from_s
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
