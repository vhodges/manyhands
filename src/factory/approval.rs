//! The approval check: whether a person's approval of a ticket still holds,
//! immediately before the dispatcher closes it.
//!
//! The check reads the dispatcher's clone and the store's records (through
//! [`FactoryRecords`]) and writes nothing. It runs the steps of K-20 in the
//! order 1, 2, 5, 3; step 4 follows in a later task.

use std::{
    collections::{BTreeSet, HashMap},
    fmt,
    rc::Rc,
};

use git2::{ErrorCode, Oid, Repository};

use super::{
    history::{
        Bounds, HistoryProblem, Reader, StatusMemo, check_repository, reachable, ticket_status,
    },
    identity::{DISPATCHER_NAME, FACTORY_EMAIL, is_factory_address},
    workflow::Workflow,
};
use crate::canonical::ItemId;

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
    /// one (control characters escaped), then the reason.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.step {
            Some(step) => write!(formatter, "step {step}: ")?,
            None => write!(formatter, "repository: ")?,
        }
        if let Some(commit) = self.commit {
            write!(formatter, "{commit}: ")?;
        }
        if let Some(path) = &self.path {
            for character in path.chars() {
                if character.is_control() {
                    write!(formatter, "{}", character.escape_default())?;
                } else {
                    write!(formatter, "{character}")?;
                }
            }
            write!(formatter, ": ")?;
        }
        write!(formatter, "{}", self.reason.as_str())
    }
}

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
/// path.
///
/// The history is read once into nodes (parents, status, author class), and
/// "descends from A" and "is an ancestor of A" are two sets computed over the
/// nodes' own parent lists, so no step asks libgit2 a graph question and
/// every walk is iterative.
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
        // The status read takes it as no status, so it is not reached.
        HistoryProblem::TicketUnreadable | HistoryProblem::Unreadable(_) => {
            (None, ApprovalReason::Unreadable, None)
        }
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
            nodes.push(Node {
                oid: *oid,
                parents: commit
                    .parent_ids()
                    .filter_map(|parent| index.get(&parent).copied())
                    .collect(),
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
            if judged
                .iter()
                .all(|parent| self.nodes[*parent].status != commit.status)
            {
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
