//! The approval check: whether a person's approval of a ticket still holds,
//! immediately before the dispatcher closes it.
//!
//! The check reads the dispatcher's clone and the store's records (through
//! [`FactoryRecords`]) and writes nothing. It runs the steps of K-20 in the
//! order 1, 2, 5, 3, 4.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fmt,
    path::Path,
    rc::Rc,
};

use git2::{ErrorCode, Oid, Repository};
use serde_yaml::{Mapping, Value};

use super::{
    history::{
        Bounds, HistoryProblem, Reader, Snapshot, StatusMemo, Version, check_repository,
        is_ancestor, is_regular, merge_base, reachable, snapshot, ticket_status,
    },
    identity::{DISPATCHER_NAME, FACTORY_EMAIL, is_factory_address},
    merge::{MergeProblem, merge_snapshots},
    paths::write_escaped,
    workflow::Workflow,
};
use crate::canonical::{CanonicalItem, ItemId, front_matter, parse_item};

/// What the dispatcher's store knows about the commits of a ticket.
pub trait FactoryRecords {
    /// Whether `commit` was seen from the publication remote.
    fn seen_from_remote(&self, commit: Oid) -> bool;
    /// Whether the factory published `commit`.
    fn published_by_factory(&self, commit: Oid) -> bool;
    /// The status the run that published `commit` began at, when known.
    fn run_began_at(&self, commit: Oid) -> Option<String>;
}

/// What the approval check judges.
#[derive(Clone, Copy)]
pub struct ApprovalInput<'a> {
    /// The ticket.
    pub ticket: &'a ItemId,
    /// The publication remote's name.
    pub remote: &'a str,
    /// The commit the close's preview names.
    pub tip: Oid,
    /// The published primary the close will merge with.
    pub primary: Oid,
    pub workflow: &'a Workflow,
    pub records: &'a dyn FactoryRecords,
}

/// An approval that holds: its commit and its author as `Name <email>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApprovalHolds {
    pub approval: Oid,
    pub approver: String,
}

/// An approval that is void: the step (none for the repository checks and
/// the published-branch check), the reason, and the commit (or object) or
/// the path it is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApprovalVoid {
    pub step: Option<u8>,
    pub reason: ApprovalReason,
    pub commit: Option<Oid>,
    pub path: Option<String>,
}

/// Why an approval is void.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApprovalReason {
    // The repository checks (as the guard's), step none.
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
    /// The ticket's published branch is missing, or not among the commits
    /// reachable from the tip (step none).
    BehindPublished,
    // Step 1.
    NoApproval,
    ConcurrentApprovals,
    // Step 2.
    Revoked,
    // Step 5.
    NoCloseAction,
    NotCloseStatus,
    // Step 3.
    CloseNotFromApprovedRun,
    CloseBeforeApproval,
    // Step 4.
    NoMergeBase,
    SeveralMergeBases,
    MergeConflict,
    ContentChanged,
    CloseConflict,
}

impl ApprovalReason {
    /// The reason as the check's answer writes it.
    pub fn as_str(self) -> &'static str {
        match self {
            ApprovalReason::Grafts => "grafts",
            ApprovalReason::Shallow => "shallow",
            ApprovalReason::ReplaceRefs => "replace_refs",
            ApprovalReason::Alternates => "alternates",
            ApprovalReason::CommitGraph => "commit_graph",
            ApprovalReason::MissingObject => "missing_object",
            ApprovalReason::WrongObjectType => "wrong_object_type",
            ApprovalReason::MalformedTree => "malformed_tree",
            ApprovalReason::GitDirectory => "git_directory",
            ApprovalReason::TooLarge => "too_large",
            ApprovalReason::Unreadable => "unreadable",
            ApprovalReason::BehindPublished => "behind_published",
            ApprovalReason::NoApproval => "no_approval",
            ApprovalReason::ConcurrentApprovals => "concurrent_approvals",
            ApprovalReason::Revoked => "revoked",
            ApprovalReason::NoCloseAction => "no_close_action",
            ApprovalReason::NotCloseStatus => "not_close_status",
            ApprovalReason::CloseNotFromApprovedRun => "close_not_from_approved_run",
            ApprovalReason::CloseBeforeApproval => "close_before_approval",
            ApprovalReason::NoMergeBase => "no_merge_base",
            ApprovalReason::SeveralMergeBases => "several_merge_bases",
            ApprovalReason::MergeConflict => "merge_conflict",
            ApprovalReason::ContentChanged => "content_changed",
            ApprovalReason::CloseConflict => "close_conflict",
        }
    }
}

impl fmt::Display for ApprovalVoid {
    /// `step N` or `repository`, then the commit or the path when there is
    /// one (control and format characters escaped), then the reason.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.step {
            Some(step) => write!(formatter, "step {step}: ")?,
            None => write!(formatter, "repository: ")?,
        }
        if let Some(commit) = self.commit {
            write!(formatter, "{commit}: ")?;
        }
        if let Some(path) = &self.path {
            write_escaped(formatter, path)?;
            write!(formatter, ": ")?;
        }
        write!(formatter, "{}", self.reason.as_str())
    }
}

impl std::error::Error for ApprovalVoid {}

/// Judges whether the approval of `input.ticket` holds for the close of
/// `input.tip`.
pub fn approval_check(
    repository: &Repository,
    input: &ApprovalInput<'_>,
) -> Result<ApprovalHolds, ApprovalVoid> {
    approval_check_with(repository, input, &Bounds::DEFAULT)
}

/// [`approval_check`] with its bounds given, so that a test can show each
/// one at a small limit.
///
/// The order (K-20): the repository checks; every commit reachable from the
/// tip, and the ticket's published branch among them; step 1, the approval;
/// step 2, revocation; step 5, the tip's status; step 3, the close status's
/// path; step 4, the content.
///
/// The history is read once into nodes (parents, status, author class), and
/// "descends from A" and "is an ancestor of A" are two sets computed over the
/// nodes' own parent lists, so steps 1 to 3 ask libgit2 no graph question and
/// every walk is iterative. Step 4 does ask: for merge bases, and once whether
/// one commit is an ancestor of another.
pub(crate) fn approval_check_with(
    repository: &Repository,
    input: &ApprovalInput<'_>,
    bounds: &Bounds,
) -> Result<ApprovalHolds, ApprovalVoid> {
    check_repository(repository).map_err(problem)?;
    let reader = Reader::new(repository, *bounds);
    let history = History::read(&reader, input)?;
    let approval = input.workflow.approval.as_str();
    let a = history.approval(input, approval)?;
    let after_a = history.after(a);
    history.check_revocation(a, &after_a, approval)?;
    let close = history.check_tip(input)?;
    history.check_close_path(input, &after_a, approval, close)?;
    check_content(&reader, input, history.nodes[a].oid)?;
    let commit = reader.commit(history.nodes[a].oid).map_err(problem)?;
    let author = commit.author();
    Ok(ApprovalHolds {
        approval: history.nodes[a].oid,
        approver: format!(
            "{} <{}>",
            String::from_utf8_lossy(author.name_bytes()),
            String::from_utf8_lossy(author.email_bytes())
        ),
    })
}

/// The void answer for a problem of the repository or its history.
fn problem(problem: HistoryProblem) -> ApprovalVoid {
    let (step, reason, commit) = match problem {
        HistoryProblem::Grafts => (None, ApprovalReason::Grafts, None),
        HistoryProblem::Shallow => (None, ApprovalReason::Shallow, None),
        HistoryProblem::ReplaceRefs => (None, ApprovalReason::ReplaceRefs, None),
        HistoryProblem::Alternates => (None, ApprovalReason::Alternates, None),
        HistoryProblem::CommitGraph => (None, ApprovalReason::CommitGraph, None),
        HistoryProblem::MissingObject(oid) => (None, ApprovalReason::MissingObject, Some(oid)),
        HistoryProblem::WrongObjectType(oid) => (None, ApprovalReason::WrongObjectType, Some(oid)),
        HistoryProblem::MalformedTree(oid) => (None, ApprovalReason::MalformedTree, Some(oid)),
        HistoryProblem::GitDirectory(oid) => (None, ApprovalReason::GitDirectory, Some(oid)),
        HistoryProblem::TooLarge(oid) => (None, ApprovalReason::TooLarge, oid),
        HistoryProblem::NoMergeBase(first, _) => {
            (Some(4), ApprovalReason::NoMergeBase, Some(first))
        }
        HistoryProblem::SeveralMergeBases(first, _) => {
            (Some(4), ApprovalReason::SeveralMergeBases, Some(first))
        }
        // The status read takes a ticket file that cannot be read as no
        // status, so this one is not reached.
        HistoryProblem::TicketUnreadable => (None, ApprovalReason::Unreadable, None),
        // Reached: a repository or graph question that failed (D-31).
        HistoryProblem::Unreadable(_) => (None, ApprovalReason::Unreadable, None),
    };
    ApprovalVoid {
        step,
        reason,
        commit,
        path: None,
    }
}

fn void(step: Option<u8>, reason: ApprovalReason, commit: Option<Oid>) -> ApprovalVoid {
    ApprovalVoid {
        step,
        reason,
        commit,
        path: None,
    }
}

/// Step 4 (K-19; decisions 2 and 6): the content T holds is what the person
/// approved, merged file by file with the primary, and T's merge with the
/// primary the close will use is clean.
///
/// B is the merge base of T and the primary. X, the content the person
/// approved as the primary has moved it, is A's snapshot when A is B or has B
/// as an ancestor, and otherwise the file-by-file merge of A's and B's over
/// their merge base (a conflict is `merge_conflict`). T's snapshot is then
/// compared with X (`content_changed` at the first path in byte order that
/// differs), and last T's and the primary's are merged over B (`close_conflict`).
/// Every snapshot is taken once.
fn check_content(
    reader: &Reader<'_>,
    input: &ApprovalInput<'_>,
    approval: Oid,
) -> Result<(), ApprovalVoid> {
    let b = merge_base(reader, input.tip, input.primary).map_err(problem)?;
    let at_b = snapshot(reader, b).map_err(problem)?;
    let merged;
    let x: &Snapshot = if b == approval {
        &at_b
    } else if is_ancestor(reader, b, approval).map_err(problem)? {
        merged = snapshot(reader, approval).map_err(problem)?;
        &merged
    } else {
        let base = merge_base(reader, approval, b).map_err(problem)?;
        let at_base = snapshot(reader, base).map_err(problem)?;
        let at_a = snapshot(reader, approval).map_err(problem)?;
        merged = merge_snapshots(reader, &at_base, &at_a, &at_b)
            .map_err(|error| merge_void(error, ApprovalReason::MergeConflict))?;
        &merged
    };
    let at_t = snapshot(reader, input.tip).map_err(problem)?;
    if let Some(path) = first_difference(reader, input.ticket, x, &at_t).map_err(problem)? {
        return Err(path_void(ApprovalReason::ContentChanged, &path));
    }
    let at_p = snapshot(reader, input.primary).map_err(problem)?;
    merge_snapshots(reader, &at_b, &at_t, &at_p)
        .map_err(|error| merge_void(error, ApprovalReason::CloseConflict))?;
    Ok(())
}

/// The step-4 answer for a merge that failed: the conflict under `reason`,
/// with its path, or the history's problem.
fn merge_void(error: MergeProblem, reason: ApprovalReason) -> ApprovalVoid {
    match error {
        MergeProblem::Conflict(path) => path_void(reason, &path),
        MergeProblem::History(history) => problem(history),
    }
}

/// A step-4 answer about a path.
fn path_void(reason: ApprovalReason, path: &[u8]) -> ApprovalVoid {
    ApprovalVoid {
        step: Some(4),
        reason,
        commit: None,
        path: Some(String::from_utf8_lossy(path).into_owned()),
    }
}

/// The first path, in byte order, at which the snapshot `t` does not hold what
/// `x` does (K-19). The ticket's comments that conform are left out of
/// whichever side has them; the ticket's `ticket.md` matches by
/// [`ticket_files_match`]; every other path matches only on an equal version.
fn first_difference(
    reader: &Reader<'_>,
    ticket: &ItemId,
    x: &Snapshot,
    t: &Snapshot,
) -> Result<Option<Vec<u8>>, HistoryProblem> {
    let ticket_file = format!(".manyhands/tickets/{ticket}/ticket.md").into_bytes();
    let folder = format!(".manyhands/comments/{ticket}/").into_bytes();
    let mut xs = x.paths.iter().peekable();
    let mut ts = t.paths.iter().peekable();
    loop {
        let (path, in_x, in_t) = match (xs.peek(), ts.peek()) {
            (None, None) => return Ok(None),
            (Some((path_x, _)), Some((path_t, _))) => match path_x.cmp(path_t) {
                std::cmp::Ordering::Equal => {
                    let (path, in_x) = xs.next().expect("peeked");
                    let (_, in_t) = ts.next().expect("peeked");
                    (path, Some(*in_x), Some(*in_t))
                }
                std::cmp::Ordering::Less => {
                    let (path, in_x) = xs.next().expect("peeked");
                    (path, Some(*in_x), None)
                }
                std::cmp::Ordering::Greater => {
                    let (path, in_t) = ts.next().expect("peeked");
                    (path, None, Some(*in_t))
                }
            },
            (Some(_), None) => {
                let (path, in_x) = xs.next().expect("peeked");
                (path, Some(*in_x), None)
            }
            (None, Some(_)) => {
                let (path, in_t) = ts.next().expect("peeked");
                (path, None, Some(*in_t))
            }
        };
        if in_x == in_t {
            continue;
        }
        let same = if *path == ticket_file {
            match (in_x, in_t) {
                (Some(in_x), Some(in_t)) => ticket_files_match(reader, ticket, path, in_x, in_t)?,
                _ => false,
            }
        } else if path.starts_with(&folder) {
            let left_out = |version: Option<Version>| -> Result<Option<Version>, HistoryProblem> {
                match version {
                    Some(version)
                        if conforming_comment(reader, ticket, &folder, path, version)? =>
                    {
                        Ok(None)
                    }
                    other => Ok(other),
                }
            };
            left_out(in_x)? == left_out(in_t)?
        } else {
            false
        };
        if !same {
            return Ok(Some(path.clone()));
        }
    }
}

/// Whether the file `version` at `path` is a conforming comment of `ticket`:
/// in the ticket's comment folder (`folder`), named by an item ID and `.md`,
/// a regular file of mode `100644` within the item bound, and parsing as a
/// comment of the ticket. A file over the bound, or one the clone does not
/// hold (a merged file was only hashed), is not.
fn conforming_comment(
    reader: &Reader<'_>,
    ticket: &ItemId,
    folder: &[u8],
    path: &[u8],
    version: Version,
) -> Result<bool, HistoryProblem> {
    let name = &path[folder.len()..];
    let named = std::str::from_utf8(name)
        .ok()
        .filter(|name| !name.contains('/'))
        .and_then(|name| name.strip_suffix(".md"))
        .and_then(|name| name.parse::<ItemId>().ok());
    if named.is_none() || version.mode != 0o100644 {
        return Ok(false);
    }
    let Some(text) = read_text(reader, version)? else {
        return Ok(false);
    };
    let Ok(path) = std::str::from_utf8(path) else {
        return Ok(false);
    };
    Ok(matches!(
        parse_item(Path::new(path), &text),
        Ok(CanonicalItem::Comment(comment)) if comment.item_id == *ticket
    ))
}

/// The text of the file `version`, within the item bound: `None` when it is
/// over it, not UTF-8, or not in the clone (a merged file was only hashed).
fn read_text(reader: &Reader<'_>, version: Version) -> Result<Option<String>, HistoryProblem> {
    match reader.blob(version.id, reader.item_bytes(), false) {
        Ok(bytes) => Ok(String::from_utf8(bytes).ok()),
        Err(HistoryProblem::TooLarge(_) | HistoryProblem::MissingObject(_)) => Ok(None),
        Err(other) => Err(other),
    }
}

/// The ticket keys a person's approval does not cover: the status, which the
/// factory moves, and the five fields it keeps (K-19).
const FACTORY_KEYS: [&str; 6] = [
    "status",
    "queue",
    "priority",
    "assignee",
    "worker",
    "worker_since",
];

/// Whether the ticket's file differs only as the factory's own commits make
/// it differ (K-19): the same mode on both and then equal versions; otherwise,
/// when both blobs can be read and parse, the same raw front matter without
/// [`FACTORY_KEYS`] and the same body. A null `parent`, and a null or empty
/// `deps`, read as an absent key, and `deps` is compared as a set (F-23,
/// decision 16); any other key that is null on one side and absent on the
/// other differs.
fn ticket_files_match(
    reader: &Reader<'_>,
    ticket: &ItemId,
    path: &[u8],
    x: Version,
    t: Version,
) -> Result<bool, HistoryProblem> {
    if x.mode != t.mode {
        return Ok(false);
    }
    if x == t {
        return Ok(true);
    }
    if !is_regular(x.mode) {
        return Ok(false);
    }
    let (Some(in_x), Some(in_t)) = (read_text(reader, x)?, read_text(reader, t)?) else {
        return Ok(false);
    };
    let Ok(path) = std::str::from_utf8(path) else {
        return Ok(false);
    };
    let parsed = |text: &str| {
        let front = front_matter(text)?;
        match parse_item(Path::new(path), text) {
            Ok(CanonicalItem::Ticket(found)) if found.id == *ticket => {
                Some((comparable(&front)?, found.body))
            }
            _ => None,
        }
    };
    Ok(matches!((parsed(&in_x), parsed(&in_t)), (Some(first), Some(second)) if first == second))
}

/// A ticket key's value, as the comparison reads it.
#[derive(PartialEq, Eq)]
enum Held {
    /// `deps` as a set of its entries.
    Set(BTreeSet<String>),
    /// Any other value, as YAML text.
    Value(String),
}

/// The raw front matter `front` as the comparison reads it: without
/// [`FACTORY_KEYS`], a null `parent`, and a null or empty `deps`; `deps` as a
/// set; every other key as it is, a null included; `None` when a value cannot
/// be written as text.
fn comparable(front: &Mapping) -> Option<BTreeMap<String, Held>> {
    let mut held = BTreeMap::new();
    for (key, value) in front {
        // Keys and values are matched as they are written: a YAML tag makes a
        // different key or value (`!x status` is not `status`, `!x ~` is not a
        // null), as the canonical parser keeps it as an unknown key. A null
        // value equals an absent key only for `parent` (the canonical writer
        // drops a null `parent`, F-23) and for `deps`, where a null and an
        // empty one are alike too (decision 16); the factory's keys are not
        // compared. Any other key that is null on one side differs.
        let Value::String(name) = key else {
            held.insert(
                serde_yaml::to_string(key).ok()?,
                Held::Value(serde_yaml::to_string(value).ok()?),
            );
            continue;
        };
        if FACTORY_KEYS.contains(&name.as_str())
            || (matches!(value, Value::Null) && matches!(name.as_str(), "parent" | "deps"))
        {
            continue;
        }
        let entry = match value {
            Value::Sequence(entries) if name == "deps" => {
                if entries.is_empty() {
                    continue;
                }
                Held::Set(
                    entries
                        .iter()
                        .map(|entry| serde_yaml::to_string(entry).ok())
                        .collect::<Option<_>>()?,
                )
            }
            _ => Held::Value(serde_yaml::to_string(value).ok()?),
        };
        held.insert(serde_yaml::to_string(key).ok()?, entry);
    }
    Some(held)
}

/// A set of node indices.
struct Bits(Vec<u64>);

impl Bits {
    fn new(size: usize) -> Bits {
        Bits(vec![0; size.div_ceil(64)])
    }

    fn get(&self, index: usize) -> bool {
        self.0[index / 64] >> (index % 64) & 1 == 1
    }

    fn set(&mut self, index: usize) {
        self.0[index / 64] |= 1 << (index % 64);
    }
}

/// A commit reachable from the tip, with what the steps read of it.
struct Node {
    oid: Oid,
    /// Indices of its parents.
    parents: Vec<usize>,
    /// The ticket's status at it (K-17).
    status: Option<Rc<str>>,
    /// Whether its author's address is the factory's (K-16).
    factory_address: bool,
    /// Whether it is authored as the dispatcher, exactly.
    dispatcher: bool,
    /// Whether the factory published it, as the records say.
    published: bool,
}

impl Node {
    /// A person's change: a commit the factory did not publish and whose
    /// author's address is not the factory's (K-17).
    fn person(&self) -> bool {
        !self.published && !self.factory_address
    }
}

/// Every commit reachable from the tip, in ID order (R-25), the answers a
/// step gives naming the first in that order.
struct History {
    nodes: Vec<Node>,
    tip: usize,
    /// The nodes with their parents first.
    order: Vec<usize>,
}

impl History {
    /// Reads every commit reachable from the tip (R-9: to the oldest), and
    /// checks that the ticket's published branch is among them. A symbolic
    /// published ref is refused as `unreadable` (fail closed): a ref that
    /// names another ref is not one the store published.
    fn read(reader: &Reader<'_>, input: &ApprovalInput<'_>) -> Result<History, ApprovalVoid> {
        reader.commit(input.tip).map_err(problem)?;
        let (mut commits, _) =
            reachable(reader, &[input.tip], &BTreeSet::new(), None).map_err(problem)?;
        commits.sort();
        let index: HashMap<Oid, usize> = commits
            .iter()
            .enumerate()
            .map(|(number, oid)| (*oid, number))
            .collect();
        let name = format!(
            "refs/remotes/{}/manyhands/ticket/{}",
            input.remote, input.ticket
        );
        match reader.repository().find_reference(&name) {
            Ok(reference) => match reference.target() {
                Some(oid) if index.contains_key(&oid) => {}
                Some(oid) => {
                    return Err(void(None, ApprovalReason::BehindPublished, Some(oid)));
                }
                None => return Err(void(None, ApprovalReason::Unreadable, None)),
            },
            Err(error) if error.code() == ErrorCode::NotFound => {
                return Err(void(None, ApprovalReason::BehindPublished, None));
            }
            Err(_) => return Err(void(None, ApprovalReason::Unreadable, None)),
        }
        let mut memo = StatusMemo::new();
        let mut nodes = Vec::with_capacity(commits.len());
        for oid in &commits {
            let commit = reader.commit(*oid).map_err(problem)?;
            let author = commit.author();
            let email = String::from_utf8_lossy(author.email_bytes()).into_owned();
            // Every parent of a commit reachable from the tip is reachable
            // too; one the index lacks is void (D-33), not dropped.
            let parents = commit
                .parent_ids()
                .map(|parent| {
                    index
                        .get(&parent)
                        .copied()
                        .ok_or_else(|| void(None, ApprovalReason::Unreadable, Some(parent)))
                })
                .collect::<Result<Vec<usize>, ApprovalVoid>>()?;
            nodes.push(Node {
                oid: *oid,
                parents,
                status: ticket_status(reader, *oid, input.ticket, &mut memo).map_err(problem)?,
                factory_address: is_factory_address(&email),
                dispatcher: author.name_bytes() == DISPATCHER_NAME.as_bytes()
                    && author.email_bytes() == FACTORY_EMAIL.as_bytes(),
                published: input.records.published_by_factory(*oid),
            });
        }
        let tip = index[&input.tip];
        let order = History::topological(&nodes, tip);
        Ok(History { nodes, tip, order })
    }

    /// The nodes reachable from `tip`, parents first, by an iterative
    /// depth-first walk.
    fn topological(nodes: &[Node], tip: usize) -> Vec<usize> {
        let mut order = Vec::with_capacity(nodes.len());
        let mut seen = Bits::new(nodes.len());
        seen.set(tip);
        let mut stack = vec![(tip, 0)];
        while let Some((node, next)) = stack.pop() {
            match nodes[node].parents.get(next) {
                Some(&parent) => {
                    stack.push((node, next + 1));
                    if !seen.get(parent) {
                        seen.set(parent);
                        stack.push((parent, 0));
                    }
                }
                None => order.push(node),
            }
        }
        order
    }

    /// `node` and its ancestors, by an iterative walk.
    fn ancestors(&self, node: usize) -> Bits {
        let mut seen = Bits::new(self.nodes.len());
        seen.set(node);
        let mut stack = vec![node];
        while let Some(current) = stack.pop() {
            for &parent in &self.nodes[current].parents {
                if !seen.get(parent) {
                    seen.set(parent);
                    stack.push(parent);
                }
            }
        }
        seen
    }

    /// `a` and the commits that have `a` as an ancestor: the commits "after
    /// A" are those with a parent in it.
    fn after(&self, a: usize) -> Bits {
        let mut after = Bits::new(self.nodes.len());
        for &node in &self.order {
            if node == a
                || self.nodes[node]
                    .parents
                    .iter()
                    .any(|parent| after.get(*parent))
            {
                after.set(node);
            }
        }
        after
    }

    /// Whether the node's status is `value` and no parent's is (K-18).
    fn sets(&self, node: usize, value: &str) -> bool {
        self.nodes[node].status.as_deref() == Some(value)
            && self.nodes[node]
                .parents
                .iter()
                .all(|parent| self.nodes[*parent].status.as_deref() != Some(value))
    }

    /// Step 1: the approval A. The candidates are the person's changes seen
    /// from the remote that set the approval status; A is the candidate that
    /// has every other as an ancestor (the latest), and when none does the
    /// approval is void as concurrent, naming the first candidate, in ID
    /// order, that is concurrent with an earlier one (Cycle 05 decision 11,
    /// X-10).
    fn approval(&self, input: &ApprovalInput<'_>, approval: &str) -> Result<usize, ApprovalVoid> {
        let candidates: Vec<usize> = (0..self.nodes.len())
            .filter(|node| {
                self.nodes[*node].person()
                    && input.records.seen_from_remote(self.nodes[*node].oid)
                    && self.sets(*node, approval)
            })
            .collect();
        let Some(&latest) = self
            .order
            .iter()
            .rev()
            .find(|node| candidates.binary_search(node).is_ok())
        else {
            return Err(void(Some(1), ApprovalReason::NoApproval, None));
        };
        let below = self.ancestors(latest);
        if candidates.iter().all(|candidate| below.get(*candidate)) {
            return Ok(latest);
        }
        // Void: name the first candidate in ID order concurrent with an
        // earlier one. This path alone builds a set per candidate.
        let sets: Vec<Bits> = candidates
            .iter()
            .map(|candidate| self.ancestors(*candidate))
            .collect();
        for (later, &candidate) in candidates.iter().enumerate() {
            let concurrent = (0..later).any(|earlier| {
                !sets[later].get(candidates[earlier]) && !sets[earlier].get(candidate)
            });
            if concurrent {
                return Err(void(
                    Some(1),
                    ApprovalReason::ConcurrentApprovals,
                    Some(self.nodes[candidate].oid),
                ));
            }
        }
        // Not reached: the latest candidate in topological order lacks some
        // candidate as an ancestor, and that candidate cannot descend from
        // it, so the pair is concurrent and the loop names it.
        Err(void(Some(1), ApprovalReason::ConcurrentApprovals, None))
    }

    /// Step 2: the first commit in ID order that is a person's change (seen
    /// or not), is not A and not an ancestor of A, changes its status and
    /// does not end at the approval status. A commit after A is judged
    /// against its parents after A only (R-28); another against every parent.
    /// A commit with no parents changes its status only when it has one
    /// (owner decision 20).
    fn check_revocation(
        &self,
        a: usize,
        after_a: &Bits,
        approval: &str,
    ) -> Result<(), ApprovalVoid> {
        let below_a = self.ancestors(a);
        for (node, commit) in self.nodes.iter().enumerate() {
            if !commit.person()
                || node == a
                || below_a.get(node)
                || commit.status.as_deref() == Some(approval)
            {
                continue;
            }
            let later: Vec<usize> = commit
                .parents
                .iter()
                .copied()
                .filter(|parent| after_a.get(*parent))
                .collect();
            let judged = if later.is_empty() {
                &commit.parents
            } else {
                &later
            };
            // A commit with no parents sets a status from nothing: it changes
            // the status only when its ticket file has one (owner decision 20,
            // which amends K-18 for this check).
            let changes = if judged.is_empty() {
                commit.status.is_some()
            } else {
                judged
                    .iter()
                    .all(|parent| self.nodes[*parent].status != commit.status)
            };
            if changes {
                return Err(void(Some(2), ApprovalReason::Revoked, Some(commit.oid)));
            }
        }
        Ok(())
    }

    /// Step 5: the workflow attaches `close` to a status, and the tip is at
    /// it. Gives the close status.
    fn check_tip<'a>(&self, input: &ApprovalInput<'a>) -> Result<&'a str, ApprovalVoid> {
        let Some(close) = input.workflow.close_status() else {
            return Err(void(Some(5), ApprovalReason::NoCloseAction, None));
        };
        if self.nodes[self.tip].status.as_deref() != Some(close) {
            return Err(void(
                Some(5),
                ApprovalReason::NotCloseStatus,
                Some(input.tip),
            ));
        }
        Ok(close)
    }

    /// Step 3: following the tip's parents while they carry the close
    /// status reaches the commits that set it (the setters) and the path.
    /// Each setter, in ID order, must have been published by a run that began
    /// at the approval status and have A as an ancestor. Every other commit
    /// on the path, in ID order, that the factory published or whose author's
    /// address is the factory's, except the dispatcher's own (authored as the
    /// dispatcher, exactly), must be published from such a run too (R-31;
    /// Cycle 05 decision 12).
    fn check_close_path(
        &self,
        input: &ApprovalInput<'_>,
        after_a: &Bits,
        approval: &str,
        close: &str,
    ) -> Result<(), ApprovalVoid> {
        let carries = |node: usize| self.nodes[node].status.as_deref() == Some(close);
        let from_approved_run = |node: usize| {
            let oid = self.nodes[node].oid;
            self.nodes[node].published
                && input.records.run_began_at(oid).as_deref() == Some(approval)
        };
        let mut on_path = Bits::new(self.nodes.len());
        on_path.set(self.tip);
        let mut stack = vec![self.tip];
        while let Some(node) = stack.pop() {
            for &parent in &self.nodes[node].parents {
                if carries(parent) && !on_path.get(parent) {
                    on_path.set(parent);
                    stack.push(parent);
                }
            }
        }
        let path: Vec<usize> = (0..self.nodes.len())
            .filter(|node| on_path.get(*node))
            .collect();
        for &node in &path {
            let is_setter = !self.nodes[node].parents.iter().any(|p| carries(*p));
            if !is_setter {
                continue;
            }
            let oid = self.nodes[node].oid;
            if !from_approved_run(node) {
                return Err(void(
                    Some(3),
                    ApprovalReason::CloseNotFromApprovedRun,
                    Some(oid),
                ));
            }
            if !after_a.get(node) {
                return Err(void(
                    Some(3),
                    ApprovalReason::CloseBeforeApproval,
                    Some(oid),
                ));
            }
        }
        for &node in &path {
            let commit = &self.nodes[node];
            if commit.dispatcher || !(commit.published || commit.factory_address) {
                continue;
            }
            if !from_approved_run(node) {
                return Err(void(
                    Some(3),
                    ApprovalReason::CloseNotFromApprovedRun,
                    Some(commit.oid),
                ));
            }
        }
        Ok(())
    }
}
