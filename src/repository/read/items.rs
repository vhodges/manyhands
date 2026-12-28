//! Document and ticket lists, and complete reads of one item.
//!
//! A list is built from the index alone and opens no item file. A complete
//! read finds where the item is in the index and then reads that one file,
//! through a guarded reader that follows no symbolic link.

use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Component, Path, PathBuf},
    time::UNIX_EPOCH,
};

use rusqlite::{Connection, OptionalExtension};
use time::OffsetDateTime;

use super::{
    ChangeSource, ClosureDto, ClosurePublication, ClosureState, DependencyDto, DependencyState,
    DocumentFolderDto, DocumentFolderListDto, IndexState, IndexStateDto, ItemContextDto,
    ItemContextKind, ItemDto, ItemDtoKind, ItemListDto, OutstandingPullRequestDto,
    PathObservationDto, ProblemDto, PullRequestDto, ReadError, ReadinessState,
    RelationshipCheckDto, RelationshipRejectionDto, ResolvedRepository, TicketFieldsDto,
    graph::{MovedContexts, TicketGraph, TicketNode},
    index_state,
    invalid_contexts::{operation_holds, stored_invalid_contexts},
    resolve::open_exactly,
    root_action,
};
use crate::{
    canonical::{self, ItemId},
    repository::{
        AuthoringKind, DirtyContexts, GuardedFile, RemoteRefPlan, RepositoryOperation,
        RepositoryService, activity_source_name, authoring_kind_name,
        closure::observe,
        context_kind_name,
        discovery::{
            ContextKey, ContextObservation, ObservedCommentThread, ObservedItem, UnknownMetadata,
        },
        item_merges,
        mutation::absent_token,
        pull_request_links,
    },
    results::{
        ContextProblemReason, ProblemCode, RecoveryAction, RecoveryActionKind, ResultCode,
        absolute_path_string, relative_path_string, timestamp_string,
    },
};

/// Which tickets a list returns, by lifecycle closure metadata, whatever a
/// ticket's `status` text says: a ticket is closed when the primary's copy
/// of it carries `closed_at`, and closing when only another copy does (see
/// `ClosureState`). `Open` returns the open tickets and the closing ones,
/// which are not closed yet; `Closing` only the closing ones.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ClosureFilter {
    Open,
    Closed,
    Closing,
    #[default]
    All,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadinessFilter {
    Ready,
    Blocked,
}

/// Which tickets `list_tickets` returns. Each of `status`, `ticket_type`,
/// `project`, `team` and `priority` is a list of values, and a ticket matches
/// when its value is any of them; an empty list is no condition, and a
/// ticket without the field (a document's type, a ticket with no project)
/// never matches a non-empty list. Values are compared whole and
/// case-sensitively. `queue` and `assignee` are a `PresenceFilter`, which
/// can also ask for the tickets that lack the field; a field with a problem
/// is absent. The conditions are joined by "and". `slug` matches a ticket's
/// whole short code without regard to ASCII case, and never a ticket that
/// has none. `readiness` keeps the open tickets that are ready, or the ones
/// that are blocked, and never a closed or a closing ticket. The default
/// matches all of them.
///
/// A filter chooses which tickets are returned and never what a ticket
/// depends on: readiness is decided against every ticket the index holds.
///
/// A nonconforming entry has no metadata to match and is never removed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TicketFilter {
    /// Each list is "any of"; an empty list is no condition.
    pub status: Vec<String>,
    pub ticket_type: Vec<String>,
    pub project: Vec<String>,
    pub team: Vec<String>,
    pub queue: PresenceFilter,
    pub assignee: PresenceFilter,
    pub priority: Vec<u32>,
    pub closure: ClosureFilter,
    pub slug: Option<String>,
    pub readiness: Option<ReadinessFilter>,
    /// Every one must hold of the ticket's unknown metadata.
    pub metadata: Vec<MetadataMatch>,
}

/// How `list_tickets_ordered` orders the tickets it returns.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TicketOrder {
    /// Content-change time, latest first, and then ID.
    #[default]
    Changed,
    /// Tickets with a priority first, smallest first, and then ID; tickets
    /// without one follow, by ID.
    Priority,
}

/// A condition on a field a ticket may lack.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum PresenceFilter {
    #[default]
    Any,
    /// The ticket has the field, with one of these values. An empty list is
    /// no condition, as `Any` is.
    AnyOf(Vec<String>),
    /// The ticket lacks the field.
    Absent,
}

impl PresenceFilter {
    fn holds(&self, stored: Option<&String>) -> bool {
        match self {
            Self::Any => true,
            Self::AnyOf(wanted) => {
                wanted.is_empty() || stored.is_some_and(|stored| wanted.contains(stored))
            }
            Self::Absent => stored.is_none(),
        }
    }
}

/// One condition on an item's unknown (project-defined) front-matter keys:
/// the key is there, and, with a `value`, holds that text.
///
/// The text matches a string equal to it; a number whose JSON text
/// (`serde_json`'s `to_string`) equals it; a boolean whose `true` or `false`
/// equals it; or a list with an element that matches by those rules. A
/// `null`, a map and a nested list never match a value. Matching is exact and
/// case-sensitive. With no `value` the key need only be present, whatever it
/// holds, `null` included.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MetadataMatch {
    pub key: String,
    pub value: Option<String>,
}

/// Whether `values` satisfies every one of `matches`; an empty `matches`
/// holds of anything.
pub(super) fn metadata_holds(
    values: &serde_json::Map<String, serde_json::Value>,
    matches: &[MetadataMatch],
) -> bool {
    fn scalar_is(value: &serde_json::Value, text: &str) -> bool {
        match value {
            serde_json::Value::String(string) => string == text,
            serde_json::Value::Number(number) => number.to_string() == text,
            serde_json::Value::Bool(boolean) => (if *boolean { "true" } else { "false" }) == text,
            _ => false,
        }
    }
    matches.iter().all(|wanted| {
        values.get(&wanted.key).is_some_and(|value| {
            wanted.value.as_ref().is_none_or(|text| match value {
                serde_json::Value::Array(elements) => {
                    elements.iter().any(|element| scalar_is(element, text))
                }
                scalar => scalar_is(scalar, text),
            })
        })
    })
}

impl TicketFilter {
    /// `state` is the ticket's closure state as a read presents it (see
    /// `Targets::closure_state`), and `graph` is of every ticket, whatever
    /// the filter leaves out.
    pub(super) fn matches(
        &self,
        item: &StoredItem,
        state: ClosureState,
        graph: &TicketGraph,
    ) -> bool {
        let any_of = |wanted: &[String], stored: &Option<String>| {
            wanted.is_empty()
                || stored
                    .as_ref()
                    .is_some_and(|stored| wanted.contains(stored))
        };
        any_of(&self.status, &item.status)
            && metadata_holds(&item.unknown.values, &self.metadata)
            && any_of(&self.ticket_type, &item.ticket_type)
            && any_of(&self.project, &item.project)
            && any_of(&self.team, &item.team)
            && self.queue.holds(item.fields.queue.as_ref())
            && self.assignee.holds(item.fields.assignee.as_ref())
            && (self.priority.is_empty()
                || item
                    .fields
                    .priority
                    .is_some_and(|priority| self.priority.contains(&priority)))
            && match self.closure {
                ClosureFilter::Open => matches!(state, ClosureState::Open | ClosureState::Closing),
                ClosureFilter::Closed => state == ClosureState::Closed,
                ClosureFilter::Closing => state == ClosureState::Closing,
                ClosureFilter::All => true,
            }
            && self.slug.as_ref().is_none_or(|wanted| {
                item.relationships
                    .slug
                    .as_ref()
                    .is_some_and(|slug| slug.eq_ignore_ascii_case(wanted))
            })
            && self.readiness.is_none_or(|wanted| {
                // A closing ticket reads as an open one does, and no
                // readiness query returns it.
                !graph.is_closing(&item.id)
                    && graph.readiness_state(&item.id)
                        == Some(match wanted {
                            ReadinessFilter::Ready => ReadinessState::Ready,
                            ReadinessFilter::Blocked => ReadinessState::Blocked,
                        })
            })
    }
}

/// The `deps` and `parent` a save would give a ticket: the whole of each,
/// not a change to what the ticket has. An empty `deps` and no `parent`
/// propose a ticket with neither.
///
/// `deps` may be in any order and may repeat an entry.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProposedRelationships {
    pub deps: Vec<ItemId>,
    pub parent: Option<ItemId>,
}

/// The stored problems that say a file is not an item. Only these make a
/// nonconforming entry; a problem about a branch, a context, a comment or
/// an unreadable file is the index status read's to report.
const CONFORMITY_PROBLEMS: [ProblemCode; 7] = [
    ProblemCode::MissingFrontMatter,
    ProblemCode::MalformedFrontMatter,
    ProblemCode::MissingField,
    ProblemCode::InvalidField,
    ProblemCode::KindPathMismatch,
    ProblemCode::InvalidPath,
    ProblemCode::DuplicateId,
];

/// The problems an ignored relationship value is stored as, per item.
const RELATIONSHIP_PROBLEMS: [ProblemCode; 5] = [
    ProblemCode::RelationshipWrongType,
    ProblemCode::RelationshipInvalidId,
    ProblemCode::RelationshipSelfReference,
    ProblemCode::DuplicateDependency,
    ProblemCode::InvalidSlug,
];

/// The problems an ignored field value is stored as, per item.
const FIELD_PROBLEMS: [ProblemCode; 4] = [
    ProblemCode::InvalidQueue,
    ProblemCode::InvalidPriority,
    ProblemCode::InvalidAssignee,
    ProblemCode::InvalidWorker,
];

/// Where item worktrees are, below the repository root.
const WORKTREES_DIRECTORY: &str = ".manyhands/worktrees";
/// Where each item's comments are, below a context's worktree.
const COMMENTS_DIRECTORY: &str = ".manyhands/comments";

const DOCUMENTS_DIRECTORY: &str = "docs";
const DOCUMENT_PREFIX: &str = "docs/";
/// Where Manyhands keeps what it manages, and the tickets within it.
const MANAGED_DIRECTORY: &str = ".manyhands";
const TICKETS_DIRECTORY: &str = ".manyhands/tickets";
const TICKET_PREFIX: &str = ".manyhands/tickets/";

impl ItemDtoKind {
    /// The index stores a kind under its contract name.
    fn from_stored(stored: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == stored)
    }

    /// Where a file of this kind lives, as a path prefix.
    fn path_prefix(self) -> &'static str {
        match self {
            Self::Document => DOCUMENT_PREFIX,
            Self::Ticket => TICKET_PREFIX,
        }
    }
}

/// A context row: one working tree the index observed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct StoredContext {
    kind: ItemContextKind,
    branch: Option<String>,
    pub(super) worktree: String,
    head_oid: Option<String>,
}

impl StoredContext {
    pub(super) fn dto(&self) -> ItemContextDto {
        ItemContextDto {
            kind: self.kind,
            branch: self.branch.clone(),
            worktree: self.worktree.clone(),
            head_oid: self.head_oid.clone(),
        }
    }
}

/// An item row with its context.
pub(super) struct StoredItem {
    /// The row's own key in the index, which its comments are stored under.
    pub(super) row_id: i64,
    pub(super) context: StoredContext,
    pub(super) id: String,
    pub(super) kind: ItemDtoKind,
    pub(super) path: String,
    pub(super) title: String,
    ticket_type: Option<String>,
    status: Option<String>,
    project: Option<String>,
    team: Option<String>,
    pub(super) closed_at: Option<i64>,
    closed_by: Option<String>,
    pub(super) fields: StoredFields,
    unknown: UnknownMetadata,
    pub(super) relationships: Relationships,
    activity_at: i64,
    change_source: ChangeSource,
}

/// A ticket's five field values as the index stored them: an invalid value
/// is null, and `worker_since` is a Unix second, as `closed_at` is.
/// Empty for a document.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct StoredFields {
    pub(super) queue: Option<String>,
    pub(super) priority: Option<u32>,
    pub(super) assignee: Option<String>,
    pub(super) worker: Option<String>,
    pub(super) worker_since: Option<i64>,
}

impl StoredFields {
    /// What a refresh stores for `fields`.
    fn of(fields: &canonical::TicketFields) -> Self {
        Self {
            queue: fields.queue.clone(),
            priority: fields.priority,
            assignee: fields.assignee.clone(),
            worker: fields.worker.as_ref().map(|record| record.worker.clone()),
            worker_since: fields
                .worker
                .as_ref()
                .map(|record| record.since.unix_timestamp()),
        }
    }

    /// Whether this is what a refresh could have stored for a ticket: each
    /// value is one the reader accepts, and the worker record is whole or
    /// absent. Anything else is a tampered row.
    fn is_stored_form(&self) -> bool {
        self.queue.as_deref().is_none_or(canonical::is_valid_queue)
            && self
                .priority
                .is_none_or(|priority| canonical::is_valid_priority(u64::from(priority)))
            && self
                .assignee
                .as_deref()
                .is_none_or(canonical::is_valid_identity)
            && match (&self.worker, self.worker_since) {
                (None, None) => true,
                (Some(worker), Some(since)) => {
                    canonical::is_valid_identity(worker) && timestamp(since).is_some()
                }
                _ => false,
            }
    }

    fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    fn dto(&self) -> TicketFieldsDto {
        TicketFieldsDto {
            queue: self.queue.clone(),
            priority: self.priority,
            assignee: self.assignee.clone(),
            worker: self.worker.clone(),
            worker_since: self.worker_since.and_then(timestamp),
        }
    }
}

/// A ticket's short code, parent and dependencies as its file gives them,
/// and the problems of the values that were ignored. Empty for a document.
///
/// `deps` is in the file's order. Nothing here says what a target is: that
/// is decided against the items the index holds, each time it is read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Relationships {
    pub(super) slug: Option<String>,
    parent: Option<String>,
    deps: Vec<String>,
    /// Each with the item ID it is about, when it is about one.
    problems: Vec<(ProblemCode, Option<String>)>,
}

impl From<&canonical::TicketRelationships> for Relationships {
    fn from(view: &canonical::TicketRelationships) -> Self {
        Self {
            slug: view.slug.clone(),
            parent: view.parent.as_ref().map(ToString::to_string),
            deps: view.deps.iter().map(ToString::to_string).collect(),
            problems: view
                .problems
                .iter()
                .map(|problem| {
                    (
                        ProblemCode::from(problem.code),
                        problem.detail.as_ref().map(ToString::to_string),
                    )
                })
                .collect(),
        }
    }
}

impl Relationships {
    /// Lists the ignored field values after what is listed already, as the
    /// index stores them, so that a read from a file and one from the index
    /// give one list.
    fn with_field_problems(mut self, fields: &canonical::TicketFields) -> Self {
        self.problems.extend(
            fields
                .problems
                .iter()
                .map(|problem| (ProblemCode::from(*problem), None)),
        );
        self
    }
}

impl StoredItem {
    /// The ticket's state as a read presents it, this row being the copy
    /// read. `primary` is the closure of the ticket's primary copy.
    fn closure_state(&self, primary: &PrimaryClosures) -> ClosureState {
        derived_closure_state(
            self.closed_at.is_some(),
            is_primary_copy(&self.context),
            primary.get(&self.id),
        )
    }

    /// The row a store of the context `observation` writes for its `item`,
    /// as `stored_items` reads it back, under the key `row_id`. Each value
    /// goes by the name the index stores it under, so the row is the one a
    /// refresh would store.
    fn observed(
        observation: &ContextObservation,
        item: &ObservedItem,
        row_id: i64,
    ) -> Result<Self, ReadError> {
        Ok(Self {
            row_id,
            context: StoredContext {
                kind: stored_context_kind(context_kind_name(observation.context.kind))?,
                branch: observation.context.branch.clone(),
                worktree: observation.context.worktree.to_string_lossy().into_owned(),
                head_oid: observation.head.oid.map(|oid| oid.to_string()),
            },
            id: item.id.to_string(),
            kind: ItemDtoKind::from_stored(authoring_kind_name(item.kind))
                .ok_or_else(invalid_stored_data)?,
            path: item.path.to_string_lossy().into_owned(),
            title: item.title.clone(),
            ticket_type: item.ticket_type.clone(),
            status: item.status.clone(),
            project: item.project.clone(),
            team: item.team.clone(),
            closed_at: item.closed_at.map(OffsetDateTime::unix_timestamp),
            closed_by: item.closed_by.clone(),
            fields: StoredFields::of(&item.fields),
            unknown: item.unknown_metadata.clone(),
            relationships: Relationships::from(&item.relationships)
                .with_field_problems(&item.fields),
            activity_at: item.activity_at.unix_timestamp(),
            change_source: stored_change_source(activity_source_name(item.activity_source))?,
        })
    }
}

/// What an ID names among the items and comments the index holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    Document,
    Comment,
    OpenTicket,
    ClosingTicket,
    ClosedTicket,
}

/// The closure the primary's copy of a ticket holds, as the index stored it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct PrimaryClosure {
    closed_at: i64,
    closed_by: Option<String>,
}

/// For each ticket whose primary's copy holds a closure, that closure. A
/// read takes it from every stored row it holds, after the substitution of
/// a moved context's rows, and not from the effective rows alone: the
/// primary's copy of a ticket that has a worktree of its own is a row
/// the effective rows leave out. An ID not here has a primary's copy that
/// holds none, or none at all.
///
/// The primary's copy is the first stored row at rank `PRIMARY_COPY`: one
/// outside any item worktree, the root's working tree in the normal case.
/// An uncommitted closure there counts.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct PrimaryClosures(BTreeMap<String, PrimaryClosure>);

impl PrimaryClosures {
    /// Of the stored rows of every item in every context.
    pub(super) fn of(stored: &[StoredItem]) -> Self {
        let mut decided = BTreeSet::new();
        let mut closures = BTreeMap::new();
        for row in stored {
            if row.kind != ItemDtoKind::Ticket
                || !is_primary_copy(&row.context)
                || !decided.insert(row.id.as_str())
            {
                continue;
            }
            if let Some(closed_at) = row.closed_at {
                closures.insert(
                    row.id.clone(),
                    PrimaryClosure {
                        closed_at,
                        closed_by: row.closed_by.clone(),
                    },
                );
            }
        }
        Self(closures)
    }

    fn get(&self, id: &str) -> Option<&PrimaryClosure> {
        self.0.get(id)
    }
}

/// Whether the primary has closed the ticket while the copy read, `row`, is
/// still its item's active context: that copy is stale until the context is
/// retired. Among every stored row, `stored`.
pub(super) fn retire_pending(row: &StoredItem, stored: &[StoredItem]) -> bool {
    row.kind == ItemDtoKind::Ticket
        && row.context.kind == ItemContextKind::Active
        && row.closure_state(&PrimaryClosures::of(stored)) == ClosureState::Closed
}

/// Whether a copy is the primary's: read in a context outside every item
/// worktree, the root or one the index cannot verify, and not an item's.
fn is_primary_copy(context: &StoredContext) -> bool {
    context.kind != ItemContextKind::Active
}

/// A ticket's closure state as a read presents it, from the copy read
/// (whether it holds a closure, and whether it is the primary's copy) and
/// the closure the primary's copy holds (`PrimaryClosures`). A closure only
/// the primary's copy holds closes the ticket, whichever copy is read; a
/// closure only another copy holds is a closing one.
fn derived_closure_state(
    holds: bool,
    primary_copy: bool,
    primary: Option<&PrimaryClosure>,
) -> ClosureState {
    match (holds, primary_copy, primary) {
        (false, _, None) => ClosureState::Open,
        (false, _, Some(_)) | (true, true, _) | (true, false, Some(_)) => ClosureState::Closed,
        (true, false, None) => ClosureState::Closing,
    }
}

/// Everything the index holds that has an ID, by that ID, as the target of
/// a relationship. An ID that is not here is in no context the index has
/// seen, and a later fetch or merge may still bring a ticket for it.
pub(super) struct Targets<'a> {
    kinds: BTreeMap<&'a str, Target>,
    primary: PrimaryClosures,
}

impl<'a> Targets<'a> {
    /// `rows` holds one row for each item, its effective copy, `primary`
    /// the closure of the primary's copy of each ticket, from every stored
    /// row, and `comments` the ID of every stored comment a relationship
    /// read here can name.
    pub(super) fn of(
        rows: &[&'a StoredItem],
        primary: PrimaryClosures,
        comments: &'a [String],
    ) -> Self {
        let mut kinds: BTreeMap<&str, Target> = comments
            .iter()
            .map(|comment| (comment.as_str(), Target::Comment))
            .collect();
        // An item's row decides what its ID names.
        kinds.extend(rows.iter().map(|row| {
            let target = match row.kind {
                ItemDtoKind::Document => Target::Document,
                ItemDtoKind::Ticket => match row.closure_state(&primary) {
                    ClosureState::Open => Target::OpenTicket,
                    ClosureState::Closing => Target::ClosingTicket,
                    ClosureState::Closed => Target::ClosedTicket,
                },
            };
            (row.id.as_str(), target)
        }));
        Self { kinds, primary }
    }

    /// The closure the primary's copy of every ticket holds.
    pub(super) fn primary(&self) -> &PrimaryClosures {
        &self.primary
    }

    /// The state of the ticket in `row`.
    pub(super) fn closure_state(&self, row: &StoredItem) -> ClosureState {
        row.closure_state(&self.primary)
    }

    /// What a `deps` entry or a `parent` names: a ticket in some state, or
    /// `None` for something that is not a ticket.
    fn state(&self, id: &str) -> Option<DependencyState> {
        match self.kinds.get(id) {
            Some(Target::Document | Target::Comment) => None,
            Some(Target::OpenTicket) => Some(DependencyState::Open),
            Some(Target::ClosingTicket) => Some(DependencyState::Closing),
            Some(Target::ClosedTicket) => Some(DependencyState::Closed),
            None => Some(DependencyState::Unresolved),
        }
    }

    /// A ticket as the graph takes it: without a `parent` or a `deps` entry
    /// that names a document or a comment, which names no ticket.
    fn node(&self, id: &str, state: ClosureState, relationships: &Relationships) -> TicketNode {
        let names_a_ticket = |id: &&String| self.state(id).is_some();
        TicketNode {
            id: id.to_owned(),
            closed: state == ClosureState::Closed,
            closing: state == ClosureState::Closing,
            parent: relationships
                .parent
                .as_ref()
                .filter(names_a_ticket)
                .cloned(),
            deps: relationships
                .deps
                .iter()
                .filter(names_a_ticket)
                .cloned()
                .collect(),
        }
    }

    /// The ticket in `row` as the graph takes it.
    fn stored_node(&self, row: &StoredItem) -> TicketNode {
        self.node(&row.id, self.closure_state(row), &row.relationships)
    }
}

/// What a ticket's relationships are read against: what every ID names,
/// and the graph of every ticket, both from the effective copy of each
/// item the index holds.
pub(super) struct Related<'a> {
    targets: Targets<'a>,
    /// The effective copy of every ticket, which the graph was made from.
    tickets: Vec<&'a StoredItem>,
    pub(super) graph: TicketGraph,
}

impl<'a> Related<'a> {
    /// `rows` holds one row for each item, its effective copy, `primary`
    /// the closure of the primary's copy of each ticket, from every stored
    /// row (`PrimaryClosures::of`), and `comments` the ID of every stored
    /// comment a relationship read here can name.
    pub(super) fn of(
        rows: &[&'a StoredItem],
        primary: PrimaryClosures,
        comments: &'a [String],
    ) -> Self {
        let targets = Targets::of(rows, primary, comments);
        let tickets: Vec<&StoredItem> = rows
            .iter()
            .copied()
            .filter(|row| row.kind == ItemDtoKind::Ticket)
            .collect();
        let graph = TicketGraph::new(tickets.iter().map(|row| targets.stored_node(row)).collect());
        Self {
            targets,
            tickets,
            graph,
        }
    }

    /// The same for a read that returns no ticket: what every ID names,
    /// and a graph of nothing, which no document is looked up in.
    fn for_documents(rows: &[&'a StoredItem], comments: &'a [String]) -> Self {
        Self {
            targets: Targets::of(rows, PrimaryClosures::default(), comments),
            tickets: Vec::new(),
            graph: TicketGraph::new(Vec::new()),
        }
    }

    /// Whether `filter` matches the ticket in `row`, whose copy this read
    /// presents.
    pub(super) fn matches(&self, filter: &TicketFilter, row: &StoredItem) -> bool {
        filter.matches(row, self.targets.closure_state(row), &self.graph)
    }

    /// The graph with one ticket as its file has it now, in place of what
    /// the index stored for that ID, if it stored anything.
    fn graph_with(&self, ticket: TicketNode) -> TicketGraph {
        let mut nodes: Vec<TicketNode> = self
            .tickets
            .iter()
            .filter(|row| row.id != ticket.id)
            .map(|row| self.targets.stored_node(row))
            .collect();
        nodes.push(ticket);
        TicketGraph::new(nodes)
    }

    /// What giving the ticket `id` these `deps` and this `parent` comes
    /// to, against what the index holds. `id` need not be a ticket the
    /// index holds: a ticket about to be created is checked the same way.
    fn check(
        &self,
        id: &str,
        deps: BTreeSet<String>,
        parent: Option<String>,
        index: IndexStateDto,
        complete: bool,
    ) -> RelationshipCheckDto {
        let mut not_tickets = Vec::new();
        let mut unresolved = Vec::new();
        let named: BTreeSet<&String> = deps.iter().chain(&parent).collect();
        // The ticket's own ID names the ticket, whether or not the index
        // holds it yet.
        for target in named.into_iter().filter(|target| *target != id) {
            match self.targets.kinds.get(target.as_str()) {
                Some(Target::Document | Target::Comment) => not_tickets.push(target.clone()),
                Some(Target::OpenTicket | Target::ClosingTicket | Target::ClosedTicket) => {}
                None => unresolved.push(target.clone()),
            }
        }
        let names_itself = deps.contains(id) || parent.as_deref() == Some(id);
        let rejection = if !not_tickets.is_empty() {
            Some(RelationshipRejectionDto {
                code: ResultCode::InvalidRelationship,
                ids: not_tickets,
            })
        } else if names_itself {
            // Decided before the graph is asked, which would name every
            // ticket of a larger cycle the ticket is also on, and would
            // not see the edge at all for an ID that is no ticket's.
            Some(RelationshipRejectionDto {
                code: ResultCode::RelationshipCycle,
                ids: vec![id.to_owned()],
            })
        } else {
            let state = self
                .tickets
                .iter()
                .find(|row| row.id == id)
                .map_or(ClosureState::Open, |row| self.targets.closure_state(row));
            let proposed = Relationships {
                parent: parent.clone(),
                deps: deps.iter().cloned().collect(),
                ..Default::default()
            };
            let graph = self.graph_with(self.targets.node(id, state, &proposed));
            graph
                .dependency_cycle_ids(id)
                .or_else(|| graph.parent_cycle_ids(id))
                .map(|ids| RelationshipRejectionDto {
                    code: ResultCode::RelationshipCycle,
                    ids,
                })
        };
        RelationshipCheckDto {
            deps: deps.into_iter().collect(),
            parent,
            unresolved,
            rejection,
            complete,
            index,
        }
    }
}

/// The ID of every comment of a presented copy that one of the index's
/// stored edges names and that no presented item has: the only comments a
/// relationship can be read against. They are only compared with IDs that
/// were checked, so none is checked here.
///
/// `rows` holds one row for each item, its effective copy (see
/// `effective_rows`). A comment only another copy of an item holds, such as
/// the primary's copy that Table A hides behind the item's own worktree, is
/// no comment a read presents.
///
/// A comment no edge names is never asked about, and an ID an item has is
/// that item's whatever comment shares it, so leaving both out changes no
/// answer, and a registration's comments are not all loaded to read its
/// tickets.
pub(super) fn stored_comment_targets(
    connection: &Connection,
    repo: &ResolvedRepository,
    rows: &[&StoredItem],
) -> Result<Vec<String>, ReadError> {
    let mut statement = connection.prepare(
        "SELECT DISTINCT comments.item_id, comments.comment_id
           FROM discovered_comments AS comments
           JOIN discovered_items AS items ON items.id = comments.item_id
           JOIN contexts ON contexts.id = items.context_id
          WHERE contexts.repository_id = ?1
            AND comments.comment_id IN (
                SELECT edges.target_id
                  FROM item_edges AS edges
                  JOIN discovered_items AS sources ON sources.id = edges.item_id
                  JOIN contexts AS source_contexts
                    ON source_contexts.id = sources.context_id
                 WHERE source_contexts.repository_id = ?1)",
    )?;
    let found = statement
        .query_map([repo.registration_id()], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(presented_comments(rows, found))
}

/// Of `found`, each a comment's ID with the row of the item copy that holds
/// it, the IDs of the comments a copy in `rows` holds and no item in `rows`
/// has, each once.
pub(super) fn presented_comments(rows: &[&StoredItem], found: Vec<(i64, String)>) -> Vec<String> {
    let copies: BTreeSet<i64> = rows.iter().map(|row| row.row_id).collect();
    let items: BTreeSet<&str> = rows.iter().map(|row| row.id.as_str()).collect();
    let ids: BTreeSet<String> = found
        .into_iter()
        .filter(|(copy, id)| copies.contains(copy) && !items.contains(id.as_str()))
        .map(|(_, id)| id)
        .collect();
    ids.into_iter().collect()
}

/// How many IDs one statement asks about, well under what SQLite binds.
const IDS_IN_A_STATEMENT: usize = 500;

/// Those of `ids` that are the ID of a comment of a presented copy and of no
/// presented item. `rows` holds one row for each item, its effective copy,
/// as for `stored_comment_targets`.
pub(super) fn stored_comments_among(
    connection: &Connection,
    repo: &ResolvedRepository,
    rows: &[&StoredItem],
    ids: &[String],
) -> Result<Vec<String>, ReadError> {
    let mut found = Vec::new();
    for ids in ids.chunks(IDS_IN_A_STATEMENT) {
        let placeholders = vec!["?"; ids.len()].join(", ");
        let mut statement = connection.prepare(&format!(
            "SELECT DISTINCT comments.item_id, comments.comment_id
               FROM discovered_comments AS comments
               JOIN discovered_items AS items ON items.id = comments.item_id
               JOIN contexts ON contexts.id = items.context_id
              WHERE contexts.repository_id = ?
                AND comments.comment_id IN ({placeholders})"
        ))?;
        let parameters = std::iter::once(rusqlite::types::Value::from(repo.registration_id()))
            .chain(ids.iter().cloned().map(rusqlite::types::Value::from));
        let comments = statement.query_map(rusqlite::params_from_iter(parameters), |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })?;
        for comment in comments {
            found.push(comment?);
        }
    }
    Ok(presented_comments(rows, found))
}

/// What `substitute_observed` put among the stored rows.
#[derive(Default)]
pub(super) struct ObservedRows {
    /// The ID of each comment of a row it put in, with that row's key, as
    /// `presented_comments` takes them.
    pub(super) comments: Vec<(i64, String)>,
    /// The `parent` and the `deps` of every row it put in, which may name a
    /// comment no stored edge names.
    pub(super) targets: Vec<String>,
}

/// Puts in `stored`, in place of what the index holds of each context of
/// `observed`, the rows a store of that context's observation would write,
/// as `stored_items` reads them back: none for a context the reads do not
/// present (see `presents_context`), such as an item worktree that is not a
/// valid item context. Nothing is written to the index.
///
/// A row put in has a negative key, which no stored row has (SQLite gives a
/// row a positive one), so a comment the index stores under the row it
/// replaces is not presented with it. The rows of a context gone from disk,
/// which no observation is given for, stay as they are stored.
///
/// The observations were made before `connection`'s session began, and a
/// store can land between the two. A context whose stored indexed time is
/// later than the start of its observation was stored from an observation
/// begun after this one: its stored rows are newer than what was read, and
/// they stay in place of it.
pub(super) fn substitute_observed(
    connection: &Connection,
    repo: &ResolvedRepository,
    presentation: &Presentation,
    stored: &mut Vec<StoredItem>,
    observed: &[(ContextKey, ContextObservation)],
) -> Result<ObservedRows, ReadError> {
    let indexed_at = stored_indexed_times(connection, repo.registration_id())?;
    let observed: Vec<&(ContextKey, ContextObservation)> = observed
        .iter()
        .filter(|(key, observation)| {
            indexed_at
                .get(key)
                .is_none_or(|indexed_at| *indexed_at <= observation.started_at_ns)
        })
        .collect();
    let replaced: BTreeSet<&ContextKey> = observed.iter().map(|(key, _)| key).collect();
    stored.retain(|row| {
        stored_context_key(repo, &row.context.worktree).is_none_or(|key| !replaced.contains(&key))
    });
    let mut put = ObservedRows::default();
    let mut row_id = 0;
    for (_, observation) in observed {
        if !presentation.presents_context(context_kind_name(observation.context.kind)) {
            continue;
        }
        for item in &observation.items {
            row_id -= 1;
            let row = StoredItem::observed(observation, item, row_id)?;
            let edges = &row.relationships;
            put.targets
                .extend(edges.parent.iter().chain(&edges.deps).cloned());
            observed_comments(row_id, &item.comments, &mut put.comments);
            stored.push(row);
        }
    }
    Ok(put)
}

/// When each context of the registration `registration_id` was last stored,
/// in nanoseconds, by its key. A context stored with no indexed time, as an
/// older build stored it, is not here.
fn stored_indexed_times(
    connection: &Connection,
    registration_id: i64,
) -> Result<BTreeMap<ContextKey, i64>, ReadError> {
    let mut statement = connection.prepare(
        "SELECT item_id, indexed_at FROM contexts
          WHERE repository_id = ?1 AND indexed_at IS NOT NULL",
    )?;
    let rows = statement
        .query_map([registration_id], |row| {
            Ok((row.get::<_, Option<String>>(0)?, row.get::<_, i64>(1)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows
        .into_iter()
        .filter_map(|(item_id, indexed_at)| {
            let key = match item_id {
                None => ContextKey::Primary,
                Some(item_id) => ContextKey::Item(item_id.parse().ok()?),
            };
            Some((key, indexed_at))
        })
        .collect())
}

/// Each comment of `threads`, replies included, with the key `row_id` of the
/// item row they are stored under.
fn observed_comments(
    row_id: i64,
    threads: &[ObservedCommentThread],
    into: &mut Vec<(i64, String)>,
) {
    // The comments still to list at each depth, the deepest last, so that
    // no depth of replies uses the call stack.
    let mut pending = vec![threads.iter()];
    while let Some(level) = pending.last_mut() {
        match level.next() {
            Some(thread) => {
                into.push((row_id, thread.id.to_string()));
                pending.push(thread.replies.iter());
            }
            None => {
                pending.pop();
            }
        }
    }
}

/// The context whose worktree a stored row names: the primary for the
/// root, and an item's for its worktree under `.manyhands/worktrees/`.
/// `None` for any other path.
fn stored_context_key(repo: &ResolvedRepository, worktree: &str) -> Option<ContextKey> {
    let directory = context_directory(repo, worktree)?;
    match directory.file_name() {
        None => Some(ContextKey::Primary),
        Some(id) => id.to_str()?.parse().ok().map(ContextKey::Item),
    }
}

/// The comments a complete read of the file `source` reads relationships
/// against: the ones a stored edge names, and the ones only the file as it
/// is now names. `rows` holds one row for each item, its effective copy.
fn comment_targets(
    connection: &Connection,
    repo: &ResolvedRepository,
    rows: &[&StoredItem],
    source: &ReadSource,
) -> Result<Vec<String>, ReadError> {
    let mut comments = stored_comment_targets(connection, repo, rows)?;
    let unseen: Vec<String> = {
        let known: BTreeSet<&str> = comments
            .iter()
            .chain(rows.iter().map(|item| &item.id))
            .map(String::as_str)
            .collect();
        let unseen: BTreeSet<&String> = source
            .named()
            .filter(|id| !known.contains(id.as_str()))
            .collect();
        unseen.into_iter().cloned().collect()
    };
    comments.extend(stored_comments_among(connection, repo, rows, &unseen)?);
    Ok(comments)
}

/// A problem row that has both a path and a context.
pub(super) struct StoredProblem {
    pub(super) context: StoredContext,
    pub(super) path: String,
    pub(super) code: ProblemCode,
}

/// What an index row holds that is not what a read expects. No read
/// repairs or skips such a row.
pub(super) fn invalid_stored_data() -> ReadError {
    ReadError::new(ResultCode::InternalError)
}

fn stored_context_kind(stored: &str) -> Result<ItemContextKind, ReadError> {
    match stored {
        "primary" => Ok(ItemContextKind::Primary),
        "unverified" => Ok(ItemContextKind::Unverified),
        // An invalid item worktree is not one a read may act on, nor is
        // anything presented from it (see `presents_context`).
        "invalid" => Ok(ItemContextKind::Invalid),
        "active" => Ok(ItemContextKind::Active),
        _ => Err(invalid_stored_data()),
    }
}

/// Whether the reads present a context the index stores as `kind`, when
/// `item_contexts` says whether they present item contexts at all. The root
/// always is one. An item worktree that is not a valid item context never
/// is: nothing in it is presented, and the primary's copy of its item, if
/// any, is that item's.
pub(crate) fn presents_context(kind: &str, item_contexts: bool) -> bool {
    match kind {
        "active" => item_contexts,
        "invalid" => false,
        _ => true,
    }
}

/// Whether the reads present the registration's item contexts. Discovery
/// observes them only while the primary's configuration is valid, so none
/// is presented once the index holds that it is missing or invalid,
/// whatever item contexts it still holds.
pub(crate) fn presents_item_contexts(
    connection: &Connection,
    registration_id: i64,
) -> rusqlite::Result<bool> {
    connection.query_row(
        "SELECT NOT EXISTS(SELECT 1 FROM configuration_observations
                            WHERE repository_id = ?1 AND state != 'valid')",
        [registration_id],
        |row| row.get(0),
    )
}

/// Where the reads present a problem stored in a context.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ProblemPlacement {
    /// Nowhere: the problem is not presented.
    Hidden,
    /// In the primary, at the item worktree's path below the root (see
    /// `invalid_context_problem_path`).
    Primary,
    /// In the context that stores it, at its own path.
    Own,
}

/// The one rule that decides which stored rows the reads present (Table A of
/// the fast-writes design). The index store's check and every read apply it
/// through this type, so that they cannot differ:
///
/// - Nothing in a context the reads do not present (see `presents_context`).
/// - Of an item that the primary and its own worktree's item context both
///   hold, the worktree's copy alone: not the primary's copy, its comments
///   or its problems in the item's ticket and comment directories. Which
///   worktree is an item's own is told by the item ID the index stores for
///   the context. Which worktrees those are is what the index holds, so one
///   it still holds after it was removed outside Manyhands hides them until
///   the next refresh.
/// - A problem of an item worktree that is not a valid item context is the
///   primary's.
pub(crate) struct Presentation {
    item_contexts: bool,
    /// The IDs of the items in their own worktrees, as the reads present
    /// them.
    in_own_worktree: BTreeSet<String>,
}

impl Presentation {
    /// The rule over `contexts`, each stored kind with the item ID the index
    /// stores for it, when `item_contexts` says whether item contexts are
    /// presented at all.
    pub(crate) fn new<'a>(
        item_contexts: bool,
        contexts: impl IntoIterator<Item = (&'a str, Option<&'a str>)>,
    ) -> Self {
        let in_own_worktree = contexts
            .into_iter()
            .filter(|(kind, _)| *kind == "active" && presents_context(kind, item_contexts))
            .filter_map(|(_, item_id)| item_id.map(str::to_owned))
            .collect();
        Self {
            item_contexts,
            in_own_worktree,
        }
    }

    /// What the index stores of the registration `registration_id`'s contexts,
    /// read as `new` takes it.
    pub(crate) fn read(connection: &Connection, registration_id: i64) -> rusqlite::Result<Self> {
        let item_contexts = presents_item_contexts(connection, registration_id)?;
        let mut statement =
            connection.prepare("SELECT kind, item_id FROM contexts WHERE repository_id = ?1")?;
        let rows = statement
            .query_map([registration_id], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self::new(
            item_contexts,
            rows.iter()
                .map(|(kind, item_id)| (kind.as_str(), item_id.as_deref())),
        ))
    }

    /// Whether the reads present item contexts at all.
    pub(crate) fn presents_item_contexts(&self) -> bool {
        self.item_contexts
    }

    /// Whether the reads present a context stored as `kind`.
    pub(crate) fn presents_context(&self, kind: &str) -> bool {
        presents_context(kind, self.item_contexts)
    }

    /// Whether the reads leave out the item `item_id` stored in the primary,
    /// because its own worktree holds it.
    pub(crate) fn hides_primary_item(&self, item_id: &str) -> bool {
        self.in_own_worktree.contains(item_id)
    }

    /// Where the reads present a problem at `path` stored in a context of
    /// `kind`, which is the primary's when `in_primary`.
    pub(crate) fn place_problem(
        &self,
        kind: &str,
        in_primary: bool,
        path: Option<&str>,
    ) -> ProblemPlacement {
        if kind == "invalid" {
            ProblemPlacement::Primary
        } else if !self.presents_context(kind)
            || (in_primary
                && path.is_some_and(|path| {
                    self.in_own_worktree
                        .iter()
                        .any(|item| is_in_item_directories(path, item))
                }))
        {
            ProblemPlacement::Hidden
        } else {
            ProblemPlacement::Own
        }
    }
}

/// Where the reads present a problem stored in the item worktree that is
/// not a valid item context at `worktree`, relative to the root: in the
/// primary's frame, at the worktree itself, or at `path` inside it. That is
/// where a refresh that stores no context for such a worktree stores it.
pub(crate) fn invalid_context_problem_path(worktree: &str, path: Option<&str>) -> String {
    match path.filter(|path| !path.is_empty()) {
        Some(path) => format!("{worktree}/{path}"),
        None => worktree.to_owned(),
    }
}

/// Whether `path`, relative to the root, is inside the ticket or the comment
/// directory of the item `id`. While the item is in its own worktree, the
/// primary's problems there are not presented: that worktree's are.
pub(crate) fn is_in_item_directories(path: &str, id: &str) -> bool {
    [TICKETS_DIRECTORY, COMMENTS_DIRECTORY]
        .into_iter()
        .any(|directory| Path::new(path).starts_with(Path::new(directory).join(id)))
}

fn stored_change_source(stored: &str) -> Result<ChangeSource, ReadError> {
    match stored {
        "git" => Ok(ChangeSource::GitCommit),
        "filesystem" => Ok(ChangeSource::Uncommitted),
        _ => Err(invalid_stored_data()),
    }
}

fn timestamp(seconds: i64) -> Option<String> {
    OffsetDateTime::from_unix_timestamp(seconds)
        .ok()
        .and_then(timestamp_string)
}

/// The registration's index state and, in seconds, when it was last
/// refreshed. A registration removed since the repository was resolved is
/// `repository_not_registered`.
///
/// The row of an item worktree that is not a valid item context is no
/// context the reads present, and is not counted as one the index holds;
/// while it is dirty, the index is behind all the same.
pub(super) fn stored_index_state(
    connection: &Connection,
    repo: &ResolvedRepository,
) -> Result<(IndexStateDto, Option<i64>), ReadError> {
    let owed = DirtyContexts::read(connection, repo.registration_id())?;
    stored_index_state_with(connection, repo, &owed)
}

/// `stored_index_state`, with the contexts `owed` an indexing that a caller
/// read, so that a read which also needs them reads them once.
pub(super) fn stored_index_state_with(
    connection: &Connection,
    repo: &ResolvedRepository,
    owed: &DirtyContexts,
) -> Result<(IndexStateDto, Option<i64>), ReadError> {
    let stored: Option<(bool, Option<i64>, bool)> = connection
        .query_row(
            "SELECT refresh_required, refreshed_at,
                    EXISTS(SELECT 1 FROM contexts
                            WHERE contexts.repository_id = repositories.id
                              AND contexts.kind != 'invalid')
               FROM repositories
              WHERE id = ?1 AND root_path = ?2",
            rusqlite::params![repo.registration_id(), repo.root().to_str()],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    let (refresh_required, refreshed_at, has_contexts) =
        stored.ok_or_else(|| ReadError::new(ResultCode::RepositoryNotRegistered))?;
    let any_dirty = owed.any();
    Ok((
        index_state(refresh_required, refreshed_at, has_contexts, any_dirty),
        refreshed_at,
    ))
}

/// Every context of the registration the reads present, in worktree order.
/// See `presents_context`.
pub(super) fn stored_contexts(
    connection: &Connection,
    repo: &ResolvedRepository,
) -> Result<Vec<StoredContext>, ReadError> {
    let presentation = Presentation::read(connection, repo.registration_id())?;
    stored_contexts_with(connection, repo, &presentation)
}

/// `stored_contexts`, under the rule `presentation` that a caller read.
pub(super) fn stored_contexts_with(
    connection: &Connection,
    repo: &ResolvedRepository,
    presentation: &Presentation,
) -> Result<Vec<StoredContext>, ReadError> {
    let mut statement = connection.prepare(
        "SELECT kind, branch, worktree_path, head_oid FROM contexts
          WHERE repository_id = ?1
          ORDER BY worktree_path ASC, id ASC",
    )?;
    let rows = statement
        .query_map([repo.registration_id()], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, Option<String>>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, Option<String>>(3)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let mut contexts = Vec::new();
    for (kind, branch, worktree, head_oid) in rows {
        let context = StoredContext {
            kind: stored_context_kind(&kind)?,
            branch,
            worktree,
            head_oid,
        };
        if presentation.presents_context(&kind) {
            contexts.push(context);
        }
    }
    Ok(contexts)
}

/// Every document and ticket the index holds for the registration in a
/// context the reads present (see `presents_context`). The order is the
/// index's; each caller sorts what it returns.
pub(super) fn stored_items_with(
    connection: &Connection,
    repo: &ResolvedRepository,
    presentation: &Presentation,
) -> Result<Vec<StoredItem>, ReadError> {
    let mut statement = connection.prepare(
        "SELECT contexts.kind, contexts.branch, contexts.worktree_path, contexts.head_oid,
                items.item_id, items.kind, items.canonical_path, items.title,
                items.ticket_type, items.status, items.project, items.team,
                items.closed_at, items.closed_by, items.unknown_metadata,
                items.activity_at, items.activity_source, items.id, items.slug,
                items.queue, items.priority, items.assignee, items.worker,
                items.worker_since
           FROM discovered_items AS items
           JOIN contexts ON contexts.id = items.context_id
          WHERE contexts.repository_id = ?1
          ORDER BY items.id ASC",
    )?;
    let mut rows = statement.query([repo.registration_id()])?;
    let mut items = Vec::new();
    // Whether each row, in the same order, is in a context the reads
    // present. Every row is checked, and its edges attached, all the same.
    let mut presented = Vec::new();
    while let Some(row) = rows.next()? {
        let context_kind: String = row.get(0)?;
        presented.push(presentation.presents_context(&context_kind));
        let kind: String = row.get(5)?;
        let unknown: Option<String> = row.get(14)?;
        let activity_source: String = row.get(16)?;
        let kind = ItemDtoKind::from_stored(&kind).ok_or_else(invalid_stored_data)?;
        // Only what the grammar allows is stored, and only for a ticket.
        let slug: Option<String> = row.get(18)?;
        if slug
            .as_ref()
            .is_some_and(|slug| kind != ItemDtoKind::Ticket || !canonical::is_valid_slug(slug))
        {
            return Err(invalid_stored_data());
        }
        // Likewise the field values: only a ticket has them, and only
        // what the reader accepts is stored. A negative priority, or one
        // too large for a `u32`, does not read.
        let priority: Option<i64> = row.get(20)?;
        let fields = StoredFields {
            queue: row.get(19)?,
            priority: priority
                .map(u32::try_from)
                .transpose()
                .map_err(|_| invalid_stored_data())?,
            assignee: row.get(21)?,
            worker: row.get(22)?,
            worker_since: row.get(23)?,
        };
        if kind != ItemDtoKind::Ticket && !fields.is_empty() || !fields.is_stored_form() {
            return Err(invalid_stored_data());
        }
        items.push(StoredItem {
            row_id: row.get(17)?,
            context: StoredContext {
                kind: stored_context_kind(&context_kind)?,
                branch: row.get(1)?,
                worktree: row.get(2)?,
                head_oid: row.get(3)?,
            },
            id: row.get(4)?,
            kind,
            path: row.get(6)?,
            title: row.get(7)?,
            ticket_type: row.get(8)?,
            status: row.get(9)?,
            project: row.get(10)?,
            team: row.get(11)?,
            closed_at: row.get(12)?,
            closed_by: row.get(13)?,
            fields,
            // A row stored before the column existed holds nothing in it.
            // The migration that added the column marked the index for a
            // refresh, so the list that carries this says it is behind.
            unknown: match unknown {
                Some(stored) => {
                    // A refresh writes only what reads back, nesting
                    // included, so anything else is an invalid row.
                    let mut unknown =
                        UnknownMetadata::from_stored(&stored).ok_or_else(invalid_stored_data)?;
                    // An index written before a ticket's relationship and
                    // field keys were fields of their own stored them here.
                    if kind == ItemDtoKind::Ticket {
                        remove_relationship_keys(&mut unknown.values);
                    }
                    unknown
                }
                None => UnknownMetadata::default(),
            },
            relationships: Relationships {
                slug,
                ..Default::default()
            },
            activity_at: row.get(15)?,
            change_source: stored_change_source(&activity_source)?,
        });
    }
    stored_relationships(connection, repo, &mut items)?;
    // One flag for each row: a row without one is not dropped silently.
    if presented.len() != items.len() {
        return Err(invalid_stored_data());
    }
    let mut presented = presented.into_iter();
    items.retain(|_| presented.next() == Some(true));
    Ok(items)
}

/// Takes a ticket's relationship and field keys out of metadata the index
/// stored, leaving every other key where it was.
///
/// Not `Map::remove`: where `serde_json` keeps insertion order, as it does
/// in the desktop build, that moves the last key into the removed key's
/// place, and the keys are published in order.
fn remove_relationship_keys(values: &mut serde_json::Map<String, serde_json::Value>) {
    values.retain(|key, _| {
        !canonical::RELATIONSHIP_KEYS.contains(&key.as_str())
            && !canonical::FIELD_KEYS.contains(&key.as_str())
    });
}

/// The item stored in the row `row_id`, among `items` in row order.
fn item_with_row(items: &mut [StoredItem], row_id: i64) -> Result<&mut StoredItem, ReadError> {
    let position = items
        .binary_search_by_key(&row_id, |item| item.row_id)
        .map_err(|_| invalid_stored_data())?;
    Ok(&mut items[position])
}

/// Adds to each of `items`, which are in row order, the edges and the
/// relationship problems stored under its row.
///
/// A row is checked as it is read, in time that does not grow with the
/// number of edges a ticket already has. An edge belongs to a ticket and names
/// another item by a well-formed ID, a ticket has at most one parent, and a
/// problem's detail is an item ID or nothing: discovery stores nothing
/// else, so anything else fails the read. A problem code this build does
/// not know as a relationship problem is `unknown_problem`, and is given
/// no ID.
fn stored_relationships(
    connection: &Connection,
    repo: &ResolvedRepository,
    items: &mut [StoredItem],
) -> Result<(), ReadError> {
    let mut statement = connection.prepare(
        "SELECT edges.item_id, edges.target_id, edges.kind
           FROM item_edges AS edges
           JOIN discovered_items AS items ON items.id = edges.item_id
           JOIN contexts ON contexts.id = items.context_id
          WHERE contexts.repository_id = ?1
          ORDER BY edges.id ASC",
    )?;
    let mut rows = statement.query([repo.registration_id()])?;
    // The dependencies read so far, by item row. The index's own unique
    // constraint keeps an edge from being stored twice; a stored row is
    // checked all the same.
    let mut seen: BTreeSet<(i64, String)> = BTreeSet::new();
    while let Some(row) = rows.next()? {
        let item = item_with_row(items, row.get(0)?)?;
        let target: String = row.get(1)?;
        let kind: String = row.get(2)?;
        if item.kind != ItemDtoKind::Ticket
            || target.parse::<ItemId>().is_err()
            || target == item.id
        {
            return Err(invalid_stored_data());
        }
        match kind.as_str() {
            "parent" if item.relationships.parent.is_none() => {
                item.relationships.parent = Some(target);
            }
            "deps" if seen.insert((item.row_id, target.clone())) => {
                item.relationships.deps.push(target);
            }
            _ => return Err(invalid_stored_data()),
        }
    }

    let mut statement = connection.prepare(
        "SELECT problems.item_id, problems.code, problems.detail
           FROM item_problems AS problems
           JOIN discovered_items AS items ON items.id = problems.item_id
           JOIN contexts ON contexts.id = items.context_id
          WHERE contexts.repository_id = ?1
          ORDER BY problems.id ASC",
    )?;
    let mut rows = statement.query([repo.registration_id()])?;
    while let Some(row) = rows.next()? {
        let item = item_with_row(items, row.get(0)?)?;
        let code: String = row.get(1)?;
        let detail: Option<String> = row.get(2)?;
        if item.kind != ItemDtoKind::Ticket
            || detail
                .as_ref()
                .is_some_and(|detail| detail.parse::<ItemId>().is_err())
        {
            return Err(invalid_stored_data());
        }
        let code = ProblemCode::from_stored(&code);
        // A field problem is about no other item.
        if FIELD_PROBLEMS.contains(&code) && detail.is_some() {
            return Err(invalid_stored_data());
        }
        item.relationships.problems.push(
            if RELATIONSHIP_PROBLEMS.contains(&code) || FIELD_PROBLEMS.contains(&code) {
                (code, detail)
            } else {
                (ProblemCode::UnknownProblem, None)
            },
        );
    }
    Ok(())
}

/// Every stored problem that has a path and a context, as the reads present
/// it (see `presented_problems_with`), in context, path, code and then insertion
/// order.
pub(super) fn stored_problems(
    connection: &Connection,
    repo: &ResolvedRepository,
) -> Result<Vec<StoredProblem>, ReadError> {
    let presentation = Presentation::read(connection, repo.registration_id())?;
    stored_problems_with(connection, repo, &presentation)
}

/// `stored_problems`, under the rule `presentation` that a caller read.
pub(super) fn stored_problems_with(
    connection: &Connection,
    repo: &ResolvedRepository,
    presentation: &Presentation,
) -> Result<Vec<StoredProblem>, ReadError> {
    Ok(presented_problems_with(connection, repo, presentation)?
        .into_iter()
        .filter_map(|problem| {
            Some(StoredProblem {
                context: problem.context?,
                path: problem.path?,
                code: problem.code,
            })
        })
        .collect())
}

/// A stored problem as the reads present it: the context it is in, when it
/// is in one, and its path there, when it has one.
pub(super) struct PresentedProblem {
    pub(super) context: Option<StoredContext>,
    pub(super) path: Option<String>,
    pub(super) code: ProblemCode,
    /// Why an item worktree is not a valid context, for its
    /// `context_problem`: as the index stored it, or `operation_pending`
    /// while an unfinished operation holds the item.
    pub(super) reason: Option<ContextProblemReason>,
}

/// Every stored problem the reads present, under the rule `presentation` that
/// a caller read, in context, path, code and then
/// insertion order. The stored guidance is not read: it can hold a parser's
/// or the operating system's own words.
///
/// Each is presented in the context the index presents its item from, as
/// Table A of the fast-writes design says, whether the index stores it
/// there or in the context it was found in:
///
/// - A problem of an item worktree that is not a valid item context is the
///   primary's, at the worktree's path below the root (see
///   `invalid_context_problem_path`).
/// - The problems of an item context are not presented while no item
///   context is (see `presents_item_contexts`).
/// - The primary's problems inside the ticket and comment directories of an
///   item whose own worktree is an item context the reads present are not
///   presented: that worktree's are. Which worktrees those are is what the
///   index holds, so one it still holds after it was removed outside
///   Manyhands hides them until the next refresh.
pub(super) fn presented_problems_with(
    connection: &Connection,
    repo: &ResolvedRepository,
    presentation: &Presentation,
) -> Result<Vec<PresentedProblem>, ReadError> {
    let root = absolute_path_string(repo.root()).ok_or_else(invalid_stored_data)?;
    let mut statement = connection.prepare(
        "SELECT id, kind, branch, worktree_path, head_oid, item_id FROM contexts
          WHERE repository_id = ?1",
    )?;
    let mut contexts: BTreeMap<i64, (String, StoredContext)> = BTreeMap::new();
    let mut context_items: BTreeMap<i64, String> = BTreeMap::new();
    let mut rows = statement.query([repo.registration_id()])?;
    while let Some(row) = rows.next()? {
        let kind: String = row.get(1)?;
        let context = StoredContext {
            kind: stored_context_kind(&kind)?,
            branch: row.get(2)?,
            worktree: row.get(3)?,
            head_oid: row.get(4)?,
        };
        let context_id: i64 = row.get(0)?;
        if let Some(item_id) = row.get::<_, Option<String>>(5)? {
            context_items.insert(context_id, item_id);
        }
        contexts.insert(context_id, (kind, context));
    }
    let root_context = contexts
        .values()
        .map(|(_, context)| context)
        .find(|context| context.worktree == root)
        .cloned()
        .unwrap_or_else(|| unobserved_root(root.clone()));

    let mut statement = connection.prepare(
        "SELECT id, context_id, path, code, reason FROM problems WHERE repository_id = ?1",
    )?;
    let mut rows = statement.query([repo.registration_id()])?;
    let mut problems = Vec::new();
    while let Some(row) = rows.next()? {
        let id: i64 = row.get(0)?;
        let context_id: Option<i64> = row.get(1)?;
        let path: Option<String> = row.get(2)?;
        let code: String = row.get(3)?;
        let stored_reason: Option<String> = row.get(4)?;
        let mut reason = stored_reason
            .as_deref()
            .and_then(ContextProblemReason::from_stored);
        let (context, path) = match context_id {
            None => (None, path),
            Some(context_id) => {
                let (kind, context) = contexts.get(&context_id).ok_or_else(invalid_stored_data)?;
                match presentation.place_problem(kind, context.worktree == root, path.as_deref()) {
                    ProblemPlacement::Primary => {
                        if ProblemCode::from_stored(&code) == ProblemCode::ContextProblem
                            && let Some(item) = context_items.get(&context_id)
                            && operation_holds(connection, repo.registration_id(), item)?
                        {
                            reason = Some(ContextProblemReason::OperationPending);
                        }
                        let worktree = context_directory(repo, &context.worktree)
                            .filter(|directory| !directory.as_os_str().is_empty())
                            .and_then(|directory| relative_path_string(&directory))
                            .ok_or_else(invalid_stored_data)?;
                        (
                            Some(root_context.clone()),
                            Some(invalid_context_problem_path(&worktree, path.as_deref())),
                        )
                    }
                    ProblemPlacement::Hidden => continue,
                    ProblemPlacement::Own => (Some(context.clone()), path),
                }
            }
        };
        problems.push((
            id,
            code.clone(),
            PresentedProblem {
                context,
                path,
                code: ProblemCode::from_stored(&code),
                reason,
            },
        ));
    }
    problems.sort_by(|left, right| problem_order(left).cmp(&problem_order(right)));
    Ok(problems
        .into_iter()
        .map(|(_, _, problem)| problem)
        .collect())
}

/// The order the index sorts problem rows in, as they are presented: by
/// worktree, path, stored code and then row, with an absent value first.
fn problem_order(
    (id, code, problem): &(i64, String, PresentedProblem),
) -> (Option<&str>, Option<&str>, &str, i64) {
    (
        problem
            .context
            .as_ref()
            .map(|context| context.worktree.as_str()),
        problem.path.as_deref(),
        code,
        *id,
    )
}

/// Whether the last refresh saw every place an item of `kind` can be, as
/// far as the index says: false when it stored that it could not read, or
/// stopped part of the way through, a directory that holds them.
///
/// A refresh stores that as a `source` problem at the directory, relative
/// to the context and written with canonical forward slashes, and
/// completes, so the index still reads `current`. Paths are compared by
/// their components and never as text.
///
/// - Tickets are each in a directory of their own directly under
///   `.manyhands/tickets`, so only that directory, or `.manyhands` above
///   it, can hide tickets.
/// - Documents can be in any directory under `docs`, and the limit on how
///   many entries a refresh reads is for that whole tree, so it is stored
///   at whichever directory the refresh was in. Every problem at `docs` or
///   below it counts, except at a path whose name ends in `.md`: that is
///   one file the refresh could not read, as an unreadable ticket file is,
///   and not a directory. A directory that is itself named `*.md` is not
///   told apart from such a file.
/// - For either kind, `.manyhands/worktrees`: the effective copy of an
///   item can be in an item worktree, and when the directory that holds
///   them could not be read, was not a directory or had more entries than
///   a refresh reads, an item there is missing or is served from the
///   primary copy. A problem at one worktree is about one item and does
///   not count, as one unreadable file does not.
///
/// A problem in any context of the registration counts: each can hold the
/// effective copy of an item.
pub(super) fn is_completely_observed(kind: ItemDtoKind, problems: &[StoredProblem]) -> bool {
    !problems.iter().any(|problem| {
        let path = Path::new(&problem.path);
        problem.code == ProblemCode::SourceUnreadable
            && (path == Path::new(WORKTREES_DIRECTORY)
                || match kind {
                    ItemDtoKind::Document => {
                        let is_file = path
                            .file_name()
                            .and_then(|name| name.to_str())
                            .is_some_and(|name| name.ends_with(".md"));
                        path == Path::new(DOCUMENTS_DIRECTORY)
                            || (path.starts_with(DOCUMENTS_DIRECTORY) && !is_file)
                    }
                    ItemDtoKind::Ticket => {
                        path == Path::new(TICKETS_DIRECTORY) || path == Path::new(MANAGED_DIRECTORY)
                    }
                })
    })
}

/// Whether the last refresh listed every directory under `docs` of the
/// primary worktree, whose path in the index is `root`, as far as the
/// index says. It is the document half of `is_completely_observed`, for
/// the one context folders are stored for: a problem in an item worktree,
/// or at the directory that holds them, hides no folder.
fn folders_are_completely_observed(root: &str, problems: &[StoredProblem]) -> bool {
    !problems.iter().any(|problem| {
        let path = Path::new(&problem.path);
        let is_file = path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.ends_with(".md"));
        problem.code == ProblemCode::SourceUnreadable
            && problem.context.worktree == root
            && (path == Path::new(DOCUMENTS_DIRECTORY)
                || (path.starts_with(DOCUMENTS_DIRECTORY) && !is_file))
    })
}

/// The folders the index holds for the primary worktree, in path order.
/// A row whose path is not one under `docs/` is not what a refresh
/// stores, and fails the read.
fn stored_folders(
    connection: &Connection,
    repo: &ResolvedRepository,
    root: &str,
) -> Result<Vec<DocumentFolderDto>, ReadError> {
    let mut statement = connection.prepare(
        "SELECT discovered_folders.path, discovered_folders.is_empty
           FROM discovered_folders
           JOIN contexts ON contexts.id = discovered_folders.context_id
          WHERE contexts.repository_id = ?1 AND contexts.worktree_path = ?2
          ORDER BY discovered_folders.path ASC, discovered_folders.id ASC",
    )?;
    let rows = statement
        .query_map(rusqlite::params![repo.registration_id(), root], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, bool>(1)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    rows.into_iter()
        .map(|(path, empty)| {
            if path.starts_with(DOCUMENT_PREFIX) && is_plain_relative(&path) {
                Ok(DocumentFolderDto { path, empty })
            } else {
                Err(invalid_stored_data())
            }
        })
        .collect()
}

pub(super) fn problem(code: ProblemCode, path: &str) -> ProblemDto {
    ProblemDto {
        code,
        path: Some(path.to_owned()),
        target_id: None,
        reason: None,
    }
}

/// Puts tickets in the ticket list ordering: content-change time, latest
/// first, and then ID.
pub(super) fn ticket_list_order(tickets: &mut [&StoredItem]) {
    tickets.sort_by(|left, right| {
        (Reverse(left.activity_at), &left.id).cmp(&(Reverse(right.activity_at), &right.id))
    });
}

/// Puts tickets in priority order: those with a priority first, smallest
/// first, and then ID. Ties and tickets without a priority go by ID. The
/// time of a change plays no part.
pub(super) fn ticket_priority_order(tickets: &mut [&StoredItem]) {
    tickets.sort_by(|left, right| {
        let key = |item: &StoredItem| (item.fields.priority.is_none(), item.fields.priority);
        (key(left), &left.id).cmp(&(key(right), &right.id))
    });
}

/// An item DTO that says where a file is and nothing about what it holds.
/// This is the whole of a nonconforming entry, and what a conforming item
/// is filled in from.
fn bare_item(
    kind: ItemDtoKind,
    path: &str,
    context: &StoredContext,
    problems: Vec<ProblemDto>,
    index: &IndexStateDto,
) -> ItemDto {
    ItemDto {
        id: None,
        kind,
        path: path.to_owned(),
        title: None,
        ticket_type: None,
        status: None,
        project: None,
        team: None,
        fields: TicketFieldsDto::default(),
        closure: None,
        slug: None,
        parent: None,
        deps: Vec::new(),
        readiness: None,
        pull_request: None,
        merged_at: None,
        unknown_metadata: serde_json::Map::new(),
        body: None,
        source: None,
        observation: None,
        context: context.dto(),
        changed_at: None,
        change_source: None,
        problems,
        index: index.clone(),
    }
}

/// The closure a read presents for a ticket: the state follows both copies
/// (`derived_closure_state`), and the fields are set exactly when it is
/// `closed` or `closing`. They are the primary's copy's when a closure it
/// holds closes the ticket and the copy read is not that one, and the copy
/// read's own otherwise.
///
/// `closed_at` and `closed_by` are what the copy read holds, `primary_copy`
/// is whether it is the primary's, and `primary` is what the primary's copy
/// holds.
fn closure(
    closed_at: Option<String>,
    closed_by: Option<String>,
    primary_copy: bool,
    primary: Option<&PrimaryClosure>,
) -> ClosureDto {
    let holds = closed_at.is_some();
    let state = derived_closure_state(holds, primary_copy, primary);
    match primary {
        Some(primary) if state == ClosureState::Closed && !(holds && primary_copy) => ClosureDto {
            state,
            closed_at: timestamp(primary.closed_at),
            closed_by: primary.closed_by.clone(),
            merged_at: None,
            publication: None,
        },
        _ => ClosureDto {
            state,
            closed_at,
            closed_by,
            merged_at: None,
            publication: None,
        },
    }
}

/// The items whose link this clone gave and which `show_item` still gives it
/// for, ordered by kind (`document`, then `ticket`) and ID. Each is read as
/// `show_item` reads it, so the rule is that one: a closed ticket, a document
/// the primary holds and one with no active context give none. A row whose
/// item the index does not hold has nothing to offer and is left out.
pub(super) fn outstanding_pull_requests(
    connection: &Connection,
    repo: &ResolvedRepository,
) -> Result<Vec<OutstandingPullRequestDto>, ReadError> {
    let mut outstanding = Vec::new();
    for (_, id) in pull_request_links::linked_items(connection, repo.registration_id())? {
        let item = match show_item_in(connection, repo, &id) {
            Ok(item) => item,
            Err(error) if error.code() == ResultCode::ItemNotFound => continue,
            Err(error) => return Err(error),
        };
        if let Some(pull_request) = item.pull_request {
            outstanding.push(OutstandingPullRequestDto {
                id,
                kind: item.kind,
                slug: item.slug,
                pull_request,
            });
        }
    }
    Ok(outstanding)
}

/// `show_item` in the caller's read session.
pub(super) fn show_item_in(
    connection: &Connection,
    repo: &ResolvedRepository,
    id: &str,
) -> Result<ItemDto, ReadError> {
    let owed = DirtyContexts::read(connection, repo.registration_id())?;
    let (index, refreshed_at) = stored_index_state_with(connection, repo, &owed)?;
    let presentation = Presentation::read(connection, repo.registration_id())?;
    let stored = stored_items_with(connection, repo, &presentation)?;
    let invalid = stored_invalid_contexts(connection, repo, &presentation)?
        .into_iter()
        .find(|invalid| invalid.id == id);
    // An item that only its authoring branch holds, whose worktree is not a
    // valid context, is here and needs repair: not a missing item.
    if !stored.iter().any(|item| item.id == id)
        && let Some(entry) = invalid
            .as_ref()
            .and_then(|invalid| invalid.entry(repo, &index))
    {
        return Ok(entry);
    }
    let EffectiveCopy { row, file, index } = effective_copy(repo, &stored, id, index)?;
    let observation = observation_token(row.context.branch.as_deref(), &row.path, &file.bytes);
    let freshness = ContextFreshness::read(connection, repo, &row.context.worktree, &owed)?;
    let newer = freshness.is_behind(&file, refreshed_at);
    let read = ReadSource::of(file.bytes, &row.path);
    let rows = effective_rows(repo, &stored).0;
    let comments = comment_targets(connection, repo, &rows, &read)?;
    let related = Related::of(&rows, PrimaryClosures::of(&stored), &comments);
    let listed = stored_item_dto(row, &related, &index);
    let mut item = match parse_file(read, &row.path, &row.context, &index, &related) {
        ParsedFile::Item { dto, source } => {
            // Another item is now where this one was.
            if dto.id != listed.id || dto.kind != listed.kind {
                return Err(item_not_found(repo, true));
            }
            let mut item = *dto;
            if newer || !same_indexed_metadata(&item, &listed) {
                item.index = behind(&index);
            }
            item.changed_at = listed.changed_at;
            item.change_source = listed.change_source;
            item.source = Some(source);
            item
        }
        // The index holds an item here, and the file is not one.
        ParsedFile::Nonconforming { code, source } => ItemDto {
            source,
            ..bare_item(
                row.kind,
                &row.path,
                &row.context,
                vec![problem(code, &row.path)],
                &behind(&index),
            )
        },
    };
    item.observation = Some(observation);
    fill_complete_read(connection, repo, &mut item)?;
    if retire_pending(row, &stored) {
        item.problems
            .push(problem(ProblemCode::RetirePending, &item.path));
    }
    if let Some(invalid) = &invalid {
        invalid.add_problems_to(&mut item);
    }
    Ok(item)
}

/// What a complete read adds to what the index lists: the pull request link
/// this clone gave the item and, for a closing ticket in a pull-request
/// repository, whether its closure is on the remote yet, and when the item
/// reached the primary, as this clone recorded it. A closed ticket is given
/// no link, whether or not its row remains. A document's link is the row's
/// while the primary does not hold the document and the read is of its active
/// context (design Part E). A ticket's time is on its closure, and only a
/// closed ticket has one; a document's is on the item, whichever copy is read.
/// A list reads the index only, and leaves all of them null.
fn fill_complete_read(
    connection: &Connection,
    repo: &ResolvedRepository,
    item: &mut ItemDto,
) -> Result<(), ReadError> {
    let Some(id) = item.id.clone() else {
        return Ok(());
    };
    let kind = match item.kind {
        ItemDtoKind::Ticket => AuthoringKind::Ticket,
        ItemDtoKind::Document => AuthoringKind::Document,
    };
    let ticket_closed = matches!(
        &item.closure,
        Some(closure) if closure.state == ClosureState::Closed
    );
    item.pull_request = pull_request_links::link_of(
        connection,
        repo.registration_id(),
        authoring_kind_name(kind),
        &id,
    )?
    .filter(|_| match kind {
        AuthoringKind::Ticket => !ticket_closed,
        AuthoringKind::Document => document_link_offered(connection, repo, item, &id),
    })
    .as_ref()
    .map(PullRequestDto::from);
    let merged_at = item_merges::merge_of(connection, repo.registration_id(), kind, &id)?
        .and_then(|merge| timestamp(merge.merged_at));
    match (kind, &mut item.closure) {
        (AuthoringKind::Document, _) => item.merged_at = merged_at,
        (AuthoringKind::Ticket, Some(closure)) if closure.state == ClosureState::Closed => {
            closure.merged_at = merged_at;
        }
        _ => {}
    }
    let publication = match &item.closure {
        Some(closure) if closure.state == ClosureState::Closing => {
            publication_of(connection, repo, &id, closure)?
        }
        _ => None,
    };
    if let Some(closure) = &mut item.closure {
        closure.publication = publication;
    }
    Ok(())
}

/// Whether the link row of a document read stays offered: the read is of the
/// document's active context, and the primary does not hold the document, by
/// the cheap check of Part E. Whatever cannot be read leaves the primary not
/// holding it, as the proof's refusals do.
fn document_link_offered(
    connection: &Connection,
    repo: &ResolvedRepository,
    item: &ItemDto,
    id: &str,
) -> bool {
    if item.context.kind != ItemContextKind::Active {
        return false;
    }
    let Some(branch) = item.context.branch.as_deref() else {
        return true;
    };
    // The link is read in either mode; the primary it is judged against is
    // the configuration's, which is absent when it was never observed.
    let configuration: Option<(Option<String>, Option<String>)> = connection
        .query_row(
            "SELECT publication_remote, primary_branch
               FROM configuration_observations
              WHERE repository_id = ?1 AND state = 'valid'",
            [repo.registration_id()],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .ok()
        .flatten();
    let (Some(git), Ok(item_id)) = (open_exactly(repo.root()).ok(), id.parse::<ItemId>()) else {
        return true;
    };
    let tip = git
        .find_reference(&format!("refs/heads/{branch}"))
        .and_then(|reference| reference.peel_to_commit())
        .map(|commit| commit.id());
    let (Some((Some(remote), Some(primary))), Ok(tip)) = (configuration, tip) else {
        return true;
    };
    let tracking_primary = RemoteRefPlan::from_configuration(&remote, &primary)
        .ok()
        .and_then(|plan| git.refname_to_id(plan.primary().tracking_ref()).ok());
    crate::repository::promotion::observe::document_link_outstanding(
        &git,
        tip,
        &item.path,
        tracking_primary,
        &primary,
        &remote,
        &item_id,
        false,
    )
}

/// Whether a closing ticket's closure is published: `published` when the
/// ticket at the tracking ref of its branch on the publication remote holds
/// the same closure, `pending` when it does not, or there is no such ref or
/// remote, or the ref cannot be read. Null in direct mode, where a closure
/// on the ticket's branch alone is never published.
fn publication_of(
    connection: &Connection,
    repo: &ResolvedRepository,
    id: &str,
    closure: &ClosureDto,
) -> Result<Option<ClosurePublication>, ReadError> {
    let configuration: Option<(Option<String>, Option<String>, Option<String>)> = connection
        .query_row(
            "SELECT integration, publication_remote, primary_branch
               FROM configuration_observations
              WHERE repository_id = ?1 AND state = 'valid'",
            [repo.registration_id()],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    let Some((Some(integration), remote, primary)) = configuration else {
        return Ok(None);
    };
    if integration != canonical::Integration::PullRequest.as_str() {
        return Ok(None);
    }
    let held = remote
        .zip(primary)
        .and_then(|(remote, primary)| RemoteRefPlan::from_configuration(&remote, &primary).ok())
        .zip(id.parse::<ItemId>().ok())
        .and_then(|(plan, id)| {
            let tracking = plan.context(AuthoringKind::Ticket, &id);
            tracked_closure(repo.root(), tracking.tracking_ref(), &id)
        });
    let shown = (closure.closed_at.clone(), closure.closed_by.clone());
    Ok(Some(
        if closure.closed_at.is_some() && held == Some(shown) {
            ClosurePublication::Published
        } else {
            ClosurePublication::Pending
        },
    ))
}

/// The `closed_at` and `closed_by` of the ticket at the tracking ref
/// `reference`, as a read presents them, or `None` when there is no such ref
/// or ticket, or either cannot be read.
fn tracked_closure(
    root: &Path,
    reference: &str,
    id: &ItemId,
) -> Option<(Option<String>, Option<String>)> {
    let git = open_exactly(root).ok()?;
    let commit = git.find_reference(reference).ok()?.peel_to_commit().ok()?;
    let path = observe::ticket_path(id);
    let held = observe::tree_ticket(&git, commit.tree_id(), &path, root).ok()??;
    match canonical::parse_item(&path, std::str::from_utf8(&held.bytes).ok()?).ok()? {
        canonical::CanonicalItem::Ticket(ticket) => Some((
            ticket.closed_at.and_then(timestamp_string),
            ticket.closed_by,
        )),
        _ => None,
    }
}

/// The problems an item's own metadata gives it.
pub(super) fn metadata_problems(unknown: &UnknownMetadata, path: &str) -> Vec<ProblemDto> {
    unknown
        .not_representable
        .then(|| problem(ProblemCode::MetadataNotRepresentable, path))
        .into_iter()
        .collect()
}

/// Fills in a ticket's `slug`, `parent`, `deps` and `readiness`, and adds
/// the problems of its relationship values after the ones it already has.
///
/// The parent and each dependency say what their target is among what the
/// index holds now: an open ticket, a closed one, or `unresolved` when no
/// context holds anything with that ID. A `deps` entry or a `parent` that
/// names a document or a comment names no ticket: it is left out and
/// reported with the ID. A problem the item already carries, about the
/// same ID, is not repeated.
///
/// `graph` holds the ticket as `relationships` has it. It gives the
/// readiness; `dependency_cycle`, with the lowest ID of the cycle, for
/// every ticket on a dependency cycle, closed ones and ones the cycle does
/// not block included; and `parent_cycle`, with the parent's ID, for a
/// ticket whose `parent` links lead back to it. Such a ticket is a root,
/// and is still shown the parent its file names. A document is no ticket
/// of the graph and gets none of these.
///
/// Every ID here was parsed as one, from the file or from the index, so a
/// problem's `target_id` is never text taken from front matter.
fn relate(
    dto: &mut ItemDto,
    relationships: &Relationships,
    targets: &Targets<'_>,
    graph: &TicketGraph,
) {
    let mut problems = relationships.problems.clone();
    let mut target = |id: &String| {
        let state = targets.state(id);
        if state.is_none() {
            problems.push((ProblemCode::RelationshipNotATicket, Some(id.clone())));
        }
        state.map(|state| DependencyDto {
            id: id.clone(),
            state,
        })
    };
    dto.slug = relationships.slug.clone();
    dto.parent = relationships.parent.as_ref().and_then(&mut target);
    dto.deps = relationships.deps.iter().filter_map(&mut target).collect();
    if let Some(id) = &dto.id {
        dto.readiness = graph.readiness(id);
        if let Some(lowest) = graph.dependency_cycle(id) {
            problems.push((ProblemCode::DependencyCycle, Some(lowest.to_owned())));
        }
        if graph.on_parent_cycle(id) {
            problems.push((ProblemCode::ParentCycle, relationships.parent.clone()));
        }
    }
    for (code, target_id) in problems {
        let problem = ProblemDto {
            target_id,
            ..problem(code, &dto.path)
        };
        if !dto.problems.contains(&problem) {
            dto.problems.push(problem);
        }
    }
}

/// An item as the index stored it: the list form.
pub(super) fn stored_item_dto(
    item: &StoredItem,
    related: &Related<'_>,
    index: &IndexStateDto,
) -> ItemDto {
    let is_ticket = item.kind == ItemDtoKind::Ticket;
    let mut dto = ItemDto {
        id: Some(item.id.clone()),
        title: Some(item.title.clone()),
        ticket_type: item.ticket_type.clone(),
        status: item.status.clone(),
        project: item.project.clone(),
        team: item.team.clone(),
        fields: item.fields.dto(),
        closure: is_ticket.then(|| {
            closure(
                item.closed_at.and_then(timestamp),
                item.closed_by.clone(),
                is_primary_copy(&item.context),
                related.targets.primary().get(&item.id),
            )
        }),
        unknown_metadata: item.unknown.values.clone(),
        changed_at: timestamp(item.activity_at),
        change_source: Some(item.change_source),
        problems: metadata_problems(&item.unknown, &item.path),
        ..bare_item(item.kind, &item.path, &item.context, Vec::new(), index)
    };
    relate(
        &mut dto,
        &item.relationships,
        &related.targets,
        &related.graph,
    );
    dto
}

/// A parsed file as an item with no index row behind it. `None` for a
/// comment, which is not an item.
///
/// A ticket's readiness is decided from its file: its own closure and
/// dependencies as they are there, against what the index holds of every
/// other ticket.
fn parsed_item_dto(
    item: canonical::CanonicalItem,
    relationships: &Relationships,
    path: &str,
    context: &StoredContext,
    index: &IndexStateDto,
    related: &Related<'_>,
) -> Option<ItemDto> {
    let (kind, id, title, unknown, body) = match &item {
        canonical::CanonicalItem::Document(document) => (
            ItemDtoKind::Document,
            &document.id,
            &document.title,
            UnknownMetadata::from_yaml(&document.unknown),
            &document.body,
        ),
        // The relationship keys are fields of their own, not unknown.
        canonical::CanonicalItem::Ticket(ticket) => (
            ItemDtoKind::Ticket,
            &ticket.id,
            &ticket.title,
            UnknownMetadata::from_ticket(ticket),
            &ticket.body,
        ),
        canonical::CanonicalItem::Comment(_) => return None,
    };
    let mut dto = ItemDto {
        id: Some(id.to_string()),
        title: Some(title.clone()),
        body: Some(body.clone()),
        problems: metadata_problems(&unknown, path),
        unknown_metadata: unknown.values,
        ..bare_item(kind, path, context, Vec::new(), index)
    };
    if let canonical::CanonicalItem::Ticket(ticket) = item {
        // As the index stores them, so that a list and a complete read
        // print one value.
        let fields = StoredFields::of(&canonical::ticket_fields(&ticket)).dto();
        let targets = &related.targets;
        let id = ticket.id.to_string();
        let primary_copy = is_primary_copy(context);
        let primary = targets.primary().get(&id);
        let closed_at = ticket.closed_at.and_then(timestamp_string);
        let closure = closure(closed_at, ticket.closed_by, primary_copy, primary);
        let graph = related.graph_with(targets.node(&id, closure.state, relationships));
        relate(&mut dto, relationships, targets, &graph);
        dto.closure = Some(closure);
        dto.ticket_type = Some(ticket.ticket_type);
        dto.status = Some(ticket.status);
        dto.project = ticket.project;
        dto.team = ticket.team;
        dto.fields = fields;
    }
    Some(dto)
}

/// Whether what the file holds is what the index stored for it, as far as
/// the index stores it.
fn same_indexed_metadata(file: &ItemDto, stored: &ItemDto) -> bool {
    file.id == stored.id
        && file.kind == stored.kind
        && file.title == stored.title
        && file.ticket_type == stored.ticket_type
        && file.status == stored.status
        && file.project == stored.project
        && file.team == stored.team
        && file.fields == stored.fields
        && file.closure == stored.closure
        && file.slug == stored.slug
        && file.parent == stored.parent
        && file.deps == stored.deps
        && file.unknown_metadata == stored.unknown_metadata
        && file.problems == stored.problems
}

/// `index`, or `stale` when it claims to be current.
pub(super) fn behind(index: &IndexStateDto) -> IndexStateDto {
    IndexStateDto {
        state: match index.state {
            IndexState::Current => IndexState::Stale,
            state => state,
        },
        refreshed_at: index.refreshed_at.clone(),
    }
}

/// The observation token of a file: `v1:` and the lowercase hexadecimal
/// BLAKE3 digest of these bytes, in this order:
///
/// 1. one byte, `0x01` when the context has a branch and `0x00` when it has
///    none; and, only when it has one, the branch name's length in bytes as
///    an unsigned 64-bit little-endian integer followed by the name;
/// 2. the repository-relative path's length in bytes, encoded the same
///    way, followed by the path with forward slashes;
/// 3. the file's length in bytes, encoded the same way, followed by the
///    file's bytes as they are on disk.
///
/// The branch is the one the result's `context.branch` reports. Each part
/// is length-prefixed so that no two different triples give the same input.
pub(super) fn observation_token(branch: Option<&str>, path: &str, source: &[u8]) -> String {
    fn part(hasher: &mut blake3::Hasher, bytes: &[u8]) {
        hasher.update(&(bytes.len() as u64).to_le_bytes());
        hasher.update(bytes);
    }
    let mut hasher = blake3::Hasher::new();
    match branch {
        Some(branch) => {
            hasher.update(&[1]);
            part(&mut hasher, branch.as_bytes());
        }
        None => {
            hasher.update(&[0]);
        }
    }
    part(&mut hasher, path.as_bytes());
    part(&mut hasher, source);
    format!("v1:{}", hasher.finalize().to_hex())
}

/// An item file as it is on disk.
pub(super) struct ItemFile {
    pub(super) bytes: Vec<u8>,
    /// When it was last modified, in whole seconds, where the platform
    /// says.
    modified: Option<i64>,
}

/// What reading an item file found, short of a failure of the read itself.
pub(super) enum ItemFileRead {
    Found(ItemFile),
    /// Nothing is at the path.
    Missing,
    /// Something is at the path that is not a regular file reached through
    /// real directories: a symbolic link, a directory, a pipe, a device.
    NotAFile,
}

/// Where a context's worktree is, relative to the repository root: nowhere
/// for the root itself, and `.manyhands/worktrees/<item id>` for an item
/// worktree. Discovery records no other place, so any other is `None`.
fn context_directory(repo: &ResolvedRepository, worktree: &str) -> Option<PathBuf> {
    let relative = Path::new(worktree).strip_prefix(repo.root()).ok()?;
    if relative.as_os_str().is_empty() {
        return Some(PathBuf::new());
    }
    let id = relative.strip_prefix(WORKTREES_DIRECTORY).ok()?.to_str()?;
    id.parse::<ItemId>().ok()?;
    Some(Path::new(WORKTREES_DIRECTORY).join(id))
}

/// `root` followed by each component of `relative`, which is written with
/// forward slashes, so that the result uses the platform's own separator.
fn below(root: &Path, relative: &Path) -> PathBuf {
    relative
        .components()
        .fold(root.to_owned(), |path, component| path.join(component))
}

/// Whether `path` is written as a path inside a context: relative, with
/// forward slashes, with no NUL, no empty, `.` or `..` component, and not
/// under the directory that holds item worktrees. This says nothing about whether it
/// is a place an item can be.
pub(crate) fn is_plain_relative(path: &str) -> bool {
    !path.is_empty()
        && !path.contains(['\\', '\0'])
        && path
            .split('/')
            .all(|segment| !segment.is_empty() && segment != "." && segment != "..")
        && Path::new(path)
            .components()
            .all(|component| matches!(component, Component::Normal(_)))
        && !Path::new(path).starts_with(WORKTREES_DIRECTORY)
}

/// The kind of item `path` is the canonical place of, if any:
/// `docs/**/*.md` or `.manyhands/tickets/<id>/ticket.md`.
fn canonical_item_kind(path: &str) -> Option<ItemDtoKind> {
    match canonical::item_path_kind(Path::new(path)) {
        Ok(canonical::ItemKind::Document) => Some(ItemDtoKind::Document),
        Ok(canonical::ItemKind::Ticket) => Some(ItemDtoKind::Ticket),
        Ok(canonical::ItemKind::Comment) | Err(_) => None,
    }
}

/// Reads the file at `path` in the context whose worktree is `worktree`,
/// following no symbolic link below the repository root.
///
/// Both come from the index or from a caller, so both are checked first:
/// the worktree must be the root or an item worktree under it, and the
/// path a plain relative one. A row that is neither is not read from. The
/// caller decides which plain paths it reads.
///
/// The bytes come from the guarded reader, given the repository root and
/// the whole path below it, so that it opens every directory on the way,
/// the worktree's own included, and the file itself without following
/// links. What it cannot open for any reason other than what is at the
/// path, such as a file this user may not read, is
/// `repository_inaccessible`.
pub(super) fn read_item_file(
    repo: &ResolvedRepository,
    worktree: &str,
    path: &str,
) -> Result<ItemFileRead, ReadError> {
    let directory = context_directory(repo, worktree).ok_or_else(invalid_stored_data)?;
    if !is_plain_relative(path) {
        return Err(invalid_stored_data());
    }
    match guarded_item_file(repo.root(), &directory.join(path)) {
        Ok(GuardedFile::Found { bytes, modified }) => Ok(ItemFileRead::Found(ItemFile {
            bytes,
            modified: modified
                .and_then(|modified| modified.duration_since(UNIX_EPOCH).ok())
                .and_then(|modified| i64::try_from(modified.as_secs()).ok()),
        })),
        Ok(GuardedFile::Missing) => Ok(ItemFileRead::Missing),
        Ok(GuardedFile::NotAFile) => Ok(ItemFileRead::NotAFile),
        Err(error) => Err(ReadError::new(ResultCode::RepositoryInaccessible).with_source(error)),
    }
}

#[cfg(unix)]
fn guarded_item_file(root: &Path, path: &Path) -> io::Result<GuardedFile> {
    crate::repository::guarded_file(root, path)
}

// Weaker than the Unix reader, and never compiled or executed here: making
// it sound and proving it on its platforms is a native obligation.
//
// The Unix reader opens each directory through the one before it without
// following links and inspects the descriptor it opened. This one checks
// the path and then uses the path: it checks each component's type, compares
// the file's real location with the path, and only then reads. Something that
// replaces the file or a directory between those steps is read. It can
// also wait on a file that is not a regular one if it is swapped in after
// the check.
#[cfg(not(unix))]
fn guarded_item_file(root: &Path, path: &Path) -> io::Result<GuardedFile> {
    // As the Unix reader opens the root first, and fails when it cannot: a
    // repository folder that is gone or moved is inaccessible, not an item
    // file that is missing.
    if !fs::symlink_metadata(root)?.file_type().is_dir() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut file = root.to_owned();
    let mut components = path.components().peekable();
    while let Some(component) = components.next() {
        let Component::Normal(component) = component else {
            return Err(io::ErrorKind::InvalidInput.into());
        };
        file.push(component);
        let metadata = match fs::symlink_metadata(&file) {
            Ok(metadata) => metadata,
            Err(error) if item_path_is_missing(&error) => return Ok(GuardedFile::Missing),
            Err(error) => return Err(error),
        };
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;

            if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                return Ok(GuardedFile::NotAFile);
            }
        }
        // Windows reports PATH_NOT_FOUND for a descendant of a regular
        // file too. Check each ancestor before looking for its child.
        if components.peek().is_some() {
            if !metadata.file_type().is_dir() {
                return Ok(GuardedFile::NotAFile);
            }
            continue;
        }
        // The root is canonical, so a file reached through no link is where
        // its path says.
        if !metadata.file_type().is_file()
            || !crate::repository::path_identity::is_at(&file, &file)?
        {
            return Ok(GuardedFile::NotAFile);
        }
        return Ok(GuardedFile::Found {
            bytes: fs::read(&file)?,
            modified: metadata.modified().ok(),
        });
    }
    Ok(GuardedFile::NotAFile)
}

#[cfg(not(unix))]
fn item_path_is_missing(error: &io::Error) -> bool {
    if error.kind() == io::ErrorKind::NotFound {
        return true;
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::{ERROR_FILENAME_EXCED_RANGE, ERROR_INVALID_NAME};

        // Like Unix ENAMETOOLONG, a syntactically valid item path whose
        // component cannot exist names nothing. Other IO failures, including
        // access and sharing denials, retain their inaccessible classification.
        matches!(
            error
                .raw_os_error()
                .and_then(|code| u32::try_from(code).ok()),
            Some(ERROR_FILENAME_EXCED_RANGE | ERROR_INVALID_NAME)
        )
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Nanoseconds in the second a file's modification time and the
/// repository's `refreshed_at` are kept in.
const NANOSECONDS_PER_SECOND: i64 = 1_000_000_000;

impl ItemFile {
    /// Whether the file was modified in a later second than the one its
    /// context's observation began in (`indexed_at_ns`, in nanoseconds), or,
    /// for a context stored with no such time, than the one the last
    /// completed refresh began observing in (`refreshed_at`).
    ///
    /// That time is taken before the observation looks at anything, so a
    /// file changed while it runs is newer. This still misses a change
    /// made in the same second the observation began, a change that keeps or
    /// sets back the file's modification time, and any change where the
    /// platform reports no time; and a file whose time is in the future
    /// reads as newer until that time passes. A change to metadata the
    /// index stores is seen separately, by comparing it.
    pub(super) fn newer_than(&self, indexed_at_ns: Option<i64>, refreshed_at: Option<i64>) -> bool {
        self.modified
            .zip(
                indexed_at_ns
                    .map(|indexed| indexed.div_euclid(NANOSECONDS_PER_SECOND))
                    .or(refreshed_at),
            )
            .is_some_and(|(modified, indexed)| modified > indexed)
    }
}

/// How the index stands with one context: when it was last indexed, and
/// whether it is owed an indexing.
///
/// A read judges a file of the context against this, not against when the
/// repository was last refreshed as a whole. A write indexes the contexts it
/// changed and leaves the repository's refresh time where it was, so a file
/// the write did not touch must not read as changed for it.
#[derive(Clone, Copy, Debug)]
pub(super) struct ContextFreshness {
    /// When the context's observation began, in nanoseconds; none for a row
    /// an older build stored.
    indexed_at: Option<i64>,
    dirty: bool,
}

impl ContextFreshness {
    /// What the index holds of the context whose worktree is `worktree`.
    /// The root with no row of its own is the primary, which no observation
    /// has stored a time for.
    /// `owed` is what is owed an indexing, which a read that also needs it
    /// reads once.
    pub(super) fn read(
        connection: &Connection,
        repo: &ResolvedRepository,
        worktree: &str,
        owed: &DirtyContexts,
    ) -> Result<Self, ReadError> {
        let (indexed_at, item_id): (Option<i64>, Option<String>) = connection
            .query_row(
                "SELECT indexed_at, item_id FROM contexts
                  WHERE repository_id = ?1 AND worktree_path = ?2",
                rusqlite::params![repo.registration_id(), worktree],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?
            .unwrap_or_default();
        let dirty = match item_id.as_deref().map(str::parse::<ItemId>) {
            None => owed.any_of(&[ContextKey::Primary]),
            Some(Ok(id)) => owed.any_of(&[ContextKey::Item(id)]),
            // A key no context can have: nothing says what is owed it.
            Some(Err(_)) => true,
        };
        Ok(Self { indexed_at, dirty })
    }

    /// Whether the index may not hold `file` of this context as it is: the
    /// context is dirty or owed an indexing, or the file is newer than its
    /// indexing (see `ItemFile::newer_than`).
    pub(super) fn is_behind(&self, file: &ItemFile, refreshed_at: Option<i64>) -> bool {
        self.dirty || file.newer_than(self.indexed_at, refreshed_at)
    }
}

/// What a file is, once read: an item, or the reason it is not one.
enum ParsedFile {
    Item {
        dto: Box<ItemDto>,
        source: String,
    },
    Nonconforming {
        code: ProblemCode,
        source: Option<String>,
    },
}

/// A file's text as it parses, before anything is said about what its
/// relationships name.
enum ReadSource {
    Parsed {
        item: Box<canonical::CanonicalItem>,
        /// Empty unless the item is a ticket.
        relationships: Relationships,
        source: String,
    },
    Nonconforming {
        code: ProblemCode,
        source: Option<String>,
    },
}

impl ReadSource {
    fn of(bytes: Vec<u8>, path: &str) -> Self {
        let Ok(source) = String::from_utf8(bytes) else {
            return Self::Nonconforming {
                code: ProblemCode::SourceUnreadable,
                source: None,
            };
        };
        // The problem's message can repeat the file's text; only its code
        // is kept.
        match canonical::parse_item(Path::new(path), &source) {
            Ok(item) => Self::Parsed {
                relationships: match &item {
                    canonical::CanonicalItem::Ticket(ticket) => {
                        Relationships::from(&canonical::ticket_relationships(ticket))
                            .with_field_problems(&canonical::ticket_fields(ticket))
                    }
                    canonical::CanonicalItem::Document(_)
                    | canonical::CanonicalItem::Comment(_) => Relationships::default(),
                },
                item: Box::new(item),
                source,
            },
            Err(problem) => Self::Nonconforming {
                code: ProblemCode::from(&problem.code),
                source: Some(source),
            },
        }
    }

    /// The IDs the file's `parent` and `deps` name.
    fn named(&self) -> impl Iterator<Item = &String> {
        let relationships = match self {
            Self::Parsed { relationships, .. } => Some(relationships),
            Self::Nonconforming { .. } => None,
        };
        relationships
            .into_iter()
            .flat_map(|relationships| relationships.parent.iter().chain(&relationships.deps))
    }
}

fn parse_file(
    read: ReadSource,
    path: &str,
    context: &StoredContext,
    index: &IndexStateDto,
    related: &Related<'_>,
) -> ParsedFile {
    match read {
        ReadSource::Parsed {
            item,
            relationships,
            source,
        } => match parsed_item_dto(*item, &relationships, path, context, index, related) {
            Some(dto) => ParsedFile::Item {
                dto: Box::new(dto),
                source,
            },
            None => ParsedFile::Nonconforming {
                code: ProblemCode::KindPathMismatch,
                source: Some(source),
            },
        },
        ReadSource::Nonconforming { code, source } => ParsedFile::Nonconforming { code, source },
    }
}

/// Whether the context's worktree is still a directory. Only asked when the
/// index holds one item twice.
fn context_exists(repo: &ResolvedRepository, context: &StoredContext) -> bool {
    context_directory(repo, &context.worktree).is_some_and(|directory| {
        fs::symlink_metadata(below(repo.root(), &directory))
            .is_ok_and(|metadata| metadata.file_type().is_dir())
    })
}

/// Whether the row is the item's copy in the worktree created to edit that
/// item: an active context at `.manyhands/worktrees/<the item's own ID>`.
/// An item worktree's checkout holds every other item too, and a row for
/// one of those is never the effective copy.
fn is_own_worktree_row(repo: &ResolvedRepository, row: &StoredItem) -> bool {
    row.context.kind == ItemContextKind::Active
        && context_directory(repo, &row.context.worktree)
            .is_some_and(|directory| directory == Path::new(WORKTREES_DIRECTORY).join(&row.id))
}

const OWN_WORKTREE: u8 = 0;
const PRIMARY_COPY: u8 = 1;
const OTHER_WORKTREE: u8 = 2;

/// The order in which the rows of one item are tried: its own worktree's,
/// then one outside any item worktree, then a copy in another item's.
///
/// That last kind is never the effective copy and is never preferred. It is
/// still answered from when the index offers nothing better, as a last
/// resort, because it is the only place the index knows the item to be; the
/// index is then reported as behind.
fn row_rank(repo: &ResolvedRepository, row: &StoredItem) -> u8 {
    if is_own_worktree_row(repo, row) {
        OWN_WORKTREE
    } else if row.context.kind != ItemContextKind::Active {
        PRIMARY_COPY
    } else {
        OTHER_WORKTREE
    }
}

/// The rows of one item in the order they are tried, and whether Table A
/// of the fast-writes design explains the index holding them: once, or as
/// the primary's copy and the copy in the item's own worktree, which is
/// what the first edit of an item the primary holds makes. Any other set of
/// rows is what a refresh leaves part of the way through, or a copy in
/// another item's worktree, and the index is behind.
fn ranked<'a>(
    repo: &ResolvedRepository,
    mut rows: Vec<&'a StoredItem>,
) -> (Vec<&'a StoredItem>, bool) {
    // The sort keeps the index's order within each rank.
    rows.sort_by_key(|row| row_rank(repo, row));
    let explained = match rows.as_slice() {
        [_] => true,
        [own, primary] => {
            row_rank(repo, own) == OWN_WORKTREE && row_rank(repo, primary) == PRIMARY_COPY
        }
        _ => false,
    };
    (rows, explained)
}

/// One row for each item, and whether the index is known to be behind.
///
/// This and `effective_copy` are where a read chooses the copy of an item
/// it presents. Each takes the rows of the contexts the reads present
/// (`stored_items`), and the stored shape makes no difference: an index
/// that leaves out the primary's copy of an item in its own worktree is
/// read as one that holds both.
///
/// The row of the item's own worktree is the effective one while that
/// worktree is there, and otherwise the primary one. The index is behind
/// when it holds an item as Table A does not explain (see `ranked`), when
/// the item's own worktree it holds is no longer there, or when it holds an
/// item only as a copy in another item's worktree.
///
/// A refresh stores the root, each item worktree and the removal of
/// worktrees that are gone in separate transactions, so a read can find an
/// item both in the primary context and in the row of a worktree that no
/// longer exists. The primary's copy is then the effective one, and the
/// index, which is in the middle of changing, is behind.
pub(super) fn effective_rows<'a>(
    repo: &ResolvedRepository,
    stored: &'a [StoredItem],
) -> (Vec<&'a StoredItem>, bool) {
    let mut by_id: BTreeMap<&str, Vec<&StoredItem>> = BTreeMap::new();
    for item in stored {
        by_id.entry(&item.id).or_default().push(item);
    }
    let mut is_behind = false;
    let rows = by_id
        .into_values()
        .map(|rows| {
            let (rows, explained) = ranked(repo, rows);
            is_behind |= !explained;
            let row = rows
                .iter()
                .find(|row| {
                    rows.len() == 1
                        || row_rank(repo, row) != OWN_WORKTREE
                        || context_exists(repo, &row.context)
                })
                .copied()
                .unwrap_or(rows[0]);
            is_behind |= !std::ptr::eq(row, rows[0]) || row_rank(repo, row) == OTHER_WORKTREE;
            row
        })
        .collect();
    (rows, is_behind)
}

/// The effective copy of one item: the row the index holds it in, the file
/// that row names as it is now, and the index state to report with it.
pub(super) struct EffectiveCopy<'a> {
    pub(super) row: &'a StoredItem,
    pub(super) file: ItemFile,
    pub(super) index: IndexStateDto,
}

/// Finds the effective copy of the item `id` among the stored rows and
/// reads its file.
///
/// The rows are tried in `row_rank` order: the item's own worktree first,
/// then the primary copy, and a copy in another item's worktree last. Only
/// a row with nothing behind it gives way to the next; a copy that is there
/// and cannot be read is a failure, not a reason to answer from another
/// copy. `index` comes back `stale` when it claimed to be current and held
/// the item as Table A does not explain (see `ranked`), when the copy read
/// is not the first tried, or when it is a copy in another item's worktree.
///
/// No row, and no row with a file behind it, is `item_not_found`.
pub(super) fn effective_copy<'a>(
    repo: &ResolvedRepository,
    stored: &'a [StoredItem],
    id: &str,
    index: IndexStateDto,
) -> Result<EffectiveCopy<'a>, ReadError> {
    let rows: Vec<&StoredItem> = stored.iter().filter(|item| item.id == id).collect();
    // A refresh can only find the item if the index is behind.
    if rows.is_empty() {
        return Err(item_not_found(repo, index.state != IndexState::Current));
    }
    let (rows, explained) = ranked(repo, rows);
    let index = if explained { index } else { behind(&index) };
    for (tried, row) in rows.into_iter().enumerate() {
        if canonical_item_kind(&row.path).is_none() {
            return Err(invalid_stored_data());
        }
        match read_item_file(repo, &row.context.worktree, &row.path)? {
            ItemFileRead::Found(file) => {
                // Answered from a copy the index did not offer first, its
                // own being gone, or from a copy in another item's
                // worktree, a last resort: the index is behind for offering
                // nothing better.
                let index = if tried > 0 || row_rank(repo, row) == OTHER_WORKTREE {
                    behind(&index)
                } else {
                    index
                };
                return Ok(EffectiveCopy { row, file, index });
            }
            ItemFileRead::Missing | ItemFileRead::NotAFile => {}
        }
    }
    Err(item_not_found(repo, true))
}

impl RepositoryService {
    /// Every managed document, ordered by path and then ID, with a
    /// nonconforming entry for each file under `docs/` that is not one.
    ///
    /// The list is what the index holds; `index` says how far behind the
    /// repository that is. No file is opened.
    pub fn list_documents(&self, repo: &ResolvedRepository) -> Result<ItemListDto, ReadError> {
        self.list_items(repo, ItemDtoKind::Document, None, &[], TicketOrder::Changed)
    }

    /// The managed documents whose unknown metadata satisfies every one of
    /// `metadata`, ordered as `list_documents` orders them, with the same
    /// nonconforming entries, which no filter removes.
    pub fn list_documents_matching(
        &self,
        repo: &ResolvedRepository,
        metadata: &[MetadataMatch],
    ) -> Result<ItemListDto, ReadError> {
        self.list_items(
            repo,
            ItemDtoKind::Document,
            None,
            metadata,
            TicketOrder::Changed,
        )
    }

    /// Every directory under `docs/` in the primary worktree, ordered by
    /// path, with whether it is empty.
    ///
    /// The list is what the index holds; `index` says how far behind the
    /// repository that is. No directory is listed and no file is opened:
    /// a folder made since the last refresh is not here until the next.
    pub fn list_document_folders(
        &self,
        repo: &ResolvedRepository,
    ) -> Result<DocumentFolderListDto, ReadError> {
        self.read_session(RepositoryOperation::Read, |connection| {
            let (index, _) = stored_index_state(connection, repo)?;
            let root = repo.root().to_str().ok_or_else(invalid_stored_data)?;
            let problems = stored_problems(connection, repo)?;
            Ok(DocumentFolderListDto {
                items: stored_folders(connection, repo, root)?,
                complete: folders_are_completely_observed(root, &problems),
                index,
            })
        })
        .map_err(|error| repo.failure(error))
    }

    /// The tickets `filter` matches, ordered by content-change time, latest
    /// first, and then ID. Each says whether it is ready, blocked or closed.
    /// A nonconforming entry for each file under `.manyhands/tickets/` that
    /// is not a ticket follows them, in path order, whatever the filter.
    ///
    /// The list is what the index holds; `index` says how far behind the
    /// repository that is. No file is opened.
    pub fn list_tickets(
        &self,
        repo: &ResolvedRepository,
        filter: &TicketFilter,
    ) -> Result<ItemListDto, ReadError> {
        self.list_tickets_ordered(repo, filter, TicketOrder::Changed)
    }

    /// `list_tickets` with the tickets in `order`: by content-change time
    /// as it does, or by priority and then ID. The nonconforming entries
    /// follow the tickets, in path order, in both.
    pub fn list_tickets_ordered(
        &self,
        repo: &ResolvedRepository,
        filter: &TicketFilter,
        order: TicketOrder,
    ) -> Result<ItemListDto, ReadError> {
        self.list_items(repo, ItemDtoKind::Ticket, Some(filter), &[], order)
    }

    fn list_items(
        &self,
        repo: &ResolvedRepository,
        kind: ItemDtoKind,
        filter: Option<&TicketFilter>,
        metadata: &[MetadataMatch],
        order: TicketOrder,
    ) -> Result<ItemListDto, ReadError> {
        self.read_session(RepositoryOperation::Read, |connection| {
            let (index, _) = stored_index_state(connection, repo)?;
            let presentation = Presentation::read(connection, repo.registration_id())?;
            let stored = stored_items_with(connection, repo, &presentation)?;
            let problems = stored_problems_with(connection, repo, &presentation)?;
            let (rows, is_behind) = effective_rows(repo, &stored);
            let index = if is_behind { behind(&index) } else { index };
            let comments = stored_comment_targets(connection, repo, &rows)?;
            let related = match kind {
                ItemDtoKind::Document => Related::for_documents(&rows, &comments),
                ItemDtoKind::Ticket => Related::of(&rows, PrimaryClosures::of(&stored), &comments),
            };

            let mut listed: Vec<&StoredItem> = rows
                .into_iter()
                .filter(|item| item.kind == kind)
                .filter(|item| filter.is_none_or(|filter| related.matches(filter, item)))
                .filter(|item| {
                    kind != ItemDtoKind::Document || metadata_holds(&item.unknown.values, metadata)
                })
                .collect();
            let mut nonconforming = nonconforming_entries(kind, &stored, &problems, &index);
            // An item whose own worktree is not a valid context carries its
            // problems, and is an entry of its own when only its branch holds
            // it, whatever the filter, as a nonconforming file is.
            let invalid = stored_invalid_contexts(connection, repo, &presentation)?;
            nonconforming.extend(
                invalid
                    .iter()
                    .filter(|invalid| invalid.kind == Some(kind))
                    .filter(|invalid| !stored.iter().any(|item| item.id == invalid.id))
                    .filter_map(|invalid| invalid.entry(repo, &index)),
            );
            let with_problems = |item: &StoredItem| {
                let mut dto = stored_item_dto(item, &related, &index);
                if let Some(invalid) = invalid.iter().find(|invalid| invalid.id == item.id) {
                    invalid.add_problems_to(&mut dto);
                }
                dto
            };
            let items = match kind {
                ItemDtoKind::Document => {
                    let mut items: Vec<ItemDto> = listed
                        .into_iter()
                        .map(with_problems)
                        .chain(nonconforming)
                        .collect();
                    // A nonconforming entry has no ID and sorts before an
                    // item at the same path; the worktree settles the rest.
                    items.sort_by(|left, right| {
                        (&left.path, &left.id, &left.context.worktree).cmp(&(
                            &right.path,
                            &right.id,
                            &right.context.worktree,
                        ))
                    });
                    items
                }
                ItemDtoKind::Ticket => {
                    match order {
                        TicketOrder::Changed => ticket_list_order(&mut listed),
                        TicketOrder::Priority => ticket_priority_order(&mut listed),
                    }
                    nonconforming.sort_by(|left, right| {
                        (&left.path, &left.context.worktree)
                            .cmp(&(&right.path, &right.context.worktree))
                    });
                    listed
                        .into_iter()
                        .map(with_problems)
                        .chain(nonconforming)
                        .collect()
                }
            };
            Ok(ItemListDto {
                items,
                complete: is_completely_observed(kind, &problems),
                index,
            })
        })
        .map_err(|error| repo.failure(error))
    }

    /// The item with this ID, read from its effective copy: the worktree
    /// created to edit it when there is one, otherwise the primary copy.
    /// `context` says which.
    ///
    /// The index says where the item is; everything else comes from the
    /// file as it is now. When that is no longer what the index stored,
    /// `index.state` is `stale`. A file that is gone, is no longer a
    /// regular file or now holds another item is `item_not_found`, with a
    /// refresh as the recovery. A file that no longer parses is returned in
    /// the nonconforming form with its source. A file that cannot be opened
    /// is `repository_inaccessible`.
    ///
    /// When the index holds the item in more than one context, the copy in
    /// the item's own worktree is read if it is still there, otherwise the
    /// primary copy. Holding the primary's copy and that worktree's, as the
    /// first edit of an item the primary holds does, leaves the index as it
    /// is; reading the primary's because the worktree's is gone, or holding
    /// the item any other way, which it can while a refresh is under way,
    /// makes it `stale` (see `effective_copy`). A copy that is there and
    /// cannot be read fails the read.
    pub fn show_item(&self, repo: &ResolvedRepository, id: &ItemId) -> Result<ItemDto, ReadError> {
        let id = id.to_string();
        self.read_session(RepositoryOperation::Read, |connection| {
            show_item_in(connection, repo, &id)
        })
        .map_err(|error| {
            let mut error = repo.failure(error);
            error.scope.item_id = Some(id.clone());
            error
        })
    }

    /// `show_item` for a write that looks an item up before it acts: an item
    /// that only its authoring branch holds, whose worktree is not a valid
    /// context, is `item_not_found` here, as every write has always answered
    /// it. A read presents that item (see `show_item`); a write never acts
    /// on a broken context.
    pub fn show_item_for_write(
        &self,
        repo: &ResolvedRepository,
        id: &ItemId,
    ) -> Result<ItemDto, ReadError> {
        let item = self.show_item(repo, id)?;
        if item.context.kind == ItemContextKind::Invalid {
            let mut error = repo.failure(item_not_found(
                repo,
                item.index.state != IndexState::Current,
            ));
            error.scope.item_id = Some(id.to_string());
            return Err(error);
        }
        Ok(item)
    }

    /// Whether the index holds a context of this item's own: the worktree
    /// and authoring branch made to edit it, at `.manyhands/worktrees/<ID>`.
    /// An unknown ID has none.
    ///
    /// This is about the context, not about the copy `show_item` presents.
    /// That copy is the primary's whenever the item's own worktree no longer
    /// holds the file, so a copy of the primary's says nothing of whether
    /// the item has a context. An item worktree counts here whether the
    /// index holds it as an active context, as it does until a refresh sees
    /// the file gone, or as one that is no valid item context, as it does
    /// after (see `presents_context`): either way the item has a worktree of
    /// its own, which a save would not be making.
    ///
    /// This reads the index and nothing else: a worktree removed outside
    /// Manyhands is still one until the next refresh.
    pub fn item_has_context(
        &self,
        repo: &ResolvedRepository,
        id: &ItemId,
    ) -> Result<bool, ReadError> {
        let item_id = id.to_string();
        self.read_session(RepositoryOperation::Read, |connection| {
            // A registration removed since the repository was resolved is
            // `repository_not_registered`.
            stored_index_state(connection, repo)?;
            Ok(connection.query_row(
                "SELECT EXISTS(SELECT 1 FROM contexts
                                WHERE repository_id = ?1 AND item_id = ?2)",
                rusqlite::params![repo.registration_id(), item_id],
                |row| row.get(0),
            )?)
        })
        .map_err(|error| {
            let mut error = repo.failure(error);
            error.scope.item_id = Some(item_id.clone());
            error
        })
    }

    /// The file at exactly `path`, whether or not it is an item: the way to
    /// read a nonconforming entry, which has no ID.
    ///
    /// `path` is relative to the context, written with forward slashes and
    /// with no empty, `.` or `..` component, and not under
    /// `.manyhands/worktrees`. It must be either a canonical item path,
    /// `docs/**/*.md` or `.manyhands/tickets/<id>/ticket.md`, or the path
    /// of a nonconforming entry the lists show for that context: one under
    /// `docs/` or `.manyhands/tickets/` for which the index holds a
    /// conformity problem. Anything else is `invalid_path` and nothing is
    /// read. So is a path that reaches the file through a symbolic link, or
    /// names something that is not a regular file. Nothing at the path is
    /// `path_not_found`, and a file that cannot be opened is
    /// `repository_inaccessible`.
    ///
    /// `context` is the repository root, or the worktree of one of its
    /// item contexts as the index has it; `None` is the root. Any other
    /// path is `invalid_path`. Reading by path does not choose the
    /// effective copy: it reads the copy in the context that was named.
    pub fn show_path(
        &self,
        repo: &ResolvedRepository,
        context: Option<&Path>,
        path: &Path,
    ) -> Result<ItemDto, ReadError> {
        self.read_path(repo, context, path)
            .map_err(|error| repo.failure(error))
    }

    fn read_path(
        &self,
        repo: &ResolvedRepository,
        context: Option<&Path>,
        path: &Path,
    ) -> Result<ItemDto, ReadError> {
        let path = path
            .to_str()
            .filter(|path| is_plain_relative(path))
            .ok_or_else(ReadError::invalid_path)?;
        let worktree = named_worktree(repo, context)?;
        self.read_session(RepositoryOperation::Read, |connection| {
            let owed = DirtyContexts::read(connection, repo.registration_id())?;
            let (index, refreshed_at) = stored_index_state_with(connection, repo, &owed)?;
            let context = named_context(connection, repo, &worktree)?;
            let (kind, here) = readable_path(connection, repo, &index, &worktree, path)?;
            let file = match read_item_file(repo, &context.worktree, path)? {
                ItemFileRead::Found(file) => file,
                ItemFileRead::Missing => return Err(ReadError::new(ResultCode::PathNotFound)),
                ItemFileRead::NotAFile => return Err(ReadError::invalid_path()),
            };
            let observation = observation_token(context.branch.as_deref(), path, &file.bytes);
            let freshness = ContextFreshness::read(connection, repo, &context.worktree, &owed)?;
            let newer = freshness.is_behind(&file, refreshed_at);
            let presentation = Presentation::read(connection, repo.registration_id())?;
            let stored = stored_items_with(connection, repo, &presentation)?;
            let invalid = stored_invalid_contexts(connection, repo, &presentation)?;
            let read = ReadSource::of(file.bytes, path);
            let rows = effective_rows(repo, &stored).0;
            let comments = comment_targets(connection, repo, &rows, &read)?;
            let related = Related::of(&rows, PrimaryClosures::of(&stored), &comments);
            let row = stored
                .iter()
                .find(|item| item.context.worktree == worktree && item.path == path);
            let mut item = match parse_file(read, path, &context, &index, &related) {
                ParsedFile::Item { dto, source } => {
                    let mut item = *dto;
                    match row.map(|row| stored_item_dto(row, &related, &index)) {
                        Some(listed) if listed.id == item.id => {
                            if newer || !same_indexed_metadata(&item, &listed) {
                                item.index = behind(&index);
                            }
                            item.changed_at = listed.changed_at;
                            item.change_source = listed.change_source;
                            // The primary's copy of an item whose own worktree
                            // is not a valid context is read as `show_item`
                            // reads it.
                            if let Some(invalid) = invalid.iter().find(|invalid| {
                                Some(&invalid.id) == item.id.as_ref()
                                    && context.kind != ItemContextKind::Active
                            }) {
                                invalid.add_problems_to(&mut item);
                            }
                        }
                        // The index holds another item at this path.
                        Some(_) => item.index = behind(&index),
                        None => {
                            // A file can parse and still not be an item of
                            // its context: another file there has its ID.
                            let duplicate = here.contains(&ProblemCode::DuplicateId);
                            if duplicate {
                                item.problems.push(problem(ProblemCode::DuplicateId, path));
                            }
                            // Otherwise, where no context holds this item
                            // the index has not seen it. Where another
                            // context does, this is a copy that is not the
                            // effective one, and the index is right not to
                            // list it here.
                            let known = duplicate
                                || stored
                                    .iter()
                                    .any(|other| Some(&other.id) == item.id.as_ref());
                            if newer || !known {
                                item.index = behind(&index);
                            }
                        }
                    }
                    item.source = Some(source);
                    item
                }
                ParsedFile::Nonconforming { code, source } => {
                    // Behind unless the index already holds this problem
                    // for this file as it is now.
                    let index = if row.is_none() && here.contains(&code) && !newer {
                        index.clone()
                    } else {
                        behind(&index)
                    };
                    ItemDto {
                        source,
                        ..bare_item(kind, path, &context, vec![problem(code, path)], &index)
                    }
                }
            };
            item.observation = Some(observation);
            fill_complete_read(connection, repo, &mut item)?;
            // The stale copy is the one the index lists at this path.
            if row.is_some_and(|row| {
                item.id.as_deref() == Some(row.id.as_str()) && retire_pending(row, &stored)
            }) {
                item.problems
                    .push(problem(ProblemCode::RetirePending, path));
            }
            Ok(item)
        })
    }

    /// `path observe`: the observation token of `path` in a context,
    /// whether or not anything is there.
    ///
    /// A file has the token `show_item` and `show_path` give for it. A
    /// path where nothing exists has the absent token of the context's
    /// branch and the path, which a write that expects absence takes.
    /// Anything else at the path, a directory or a symbolic link among
    /// them, is `invalid_path`.
    ///
    /// `path` and `context` are written as `show_path` takes them and
    /// are refused where that read refuses them: the path must be one an
    /// item can be at, or a nonconforming entry the lists show. No other
    /// file is opened, so no token says anything of what a file that is
    /// not Manyhands content holds. A move's destination is an item path.
    /// Nothing is parsed.
    pub fn observe_path(
        &self,
        repo: &ResolvedRepository,
        context: Option<&Path>,
        path: &Path,
    ) -> Result<PathObservationDto, ReadError> {
        let observe = || -> Result<PathObservationDto, ReadError> {
            let path = path
                .to_str()
                .filter(|path| is_plain_relative(path))
                .ok_or_else(ReadError::invalid_path)?;
            let worktree = named_worktree(repo, context)?;
            let context = self.read_session(RepositoryOperation::Read, |connection| {
                let (index, _) = stored_index_state(connection, repo)?;
                let context = named_context(connection, repo, &worktree)?;
                readable_path(connection, repo, &index, &worktree, path)?;
                Ok(context)
            })?;
            let observed =
                observe_in_context(repo, context.branch.as_deref(), &context.worktree, path)?;
            Ok(PathObservationDto {
                path: path.to_owned(),
                exists: observed.bytes.is_some(),
                observation: observed.token,
                context: ItemContextDto {
                    kind: context.kind,
                    branch: context.branch,
                    worktree: context.worktree,
                    head_oid: context.head_oid,
                },
            })
        };
        observe().map_err(|error| repo.failure(error))
    }

    /// Whether a save that gave the ticket `id` the `deps` and `parent` of
    /// `proposed` would be rejected, decided without writing anything.
    ///
    /// The answer is a success whether or not the proposal is acceptable:
    /// `rejection` is `None` for one a save may write, and otherwise names
    /// the code the save would be rejected with.
    ///
    /// - A proposed ID the index holds as a document or a comment is
    ///   `invalid_relationship`, naming every such ID.
    /// - The proposed edges replace the ticket's stored ones in the graph
    ///   of every ticket the index holds. A dependency cycle or a parent
    ///   cycle through the ticket is then `relationship_cycle`, naming the
    ///   cycle's tickets. A ticket naming itself is a cycle of one. Whether
    ///   a ticket is closed makes no difference.
    /// - An ID the index does not hold is accepted and listed in
    ///   `unresolved`.
    ///
    /// When several apply, one is reported: `invalid_relationship`, then the
    /// ticket naming itself, which names the ticket alone whatever other
    /// cycle the proposal closes, then a dependency cycle, then a parent
    /// cycle.
    ///
    /// `id` need not be a ticket the index holds, so a ticket can be
    /// checked before it is created. That `id` is a ticket's and not a
    /// document's is the save's to decide, not this read's.
    ///
    /// The check reads the index and scans nothing. Against an index that
    /// is behind it uses what the index has: a cycle through a ticket the
    /// index does not hold yet is accepted here, and is reported on the
    /// tickets when they are next read, as one that arrives by a merge is.
    ///
    /// `index` and `complete` say what the answer was made from, as they do
    /// on every other ticket relationship read: an answer from an index
    /// that is not `current`, or with `complete` false, may lack tickets a
    /// refresh would bring, and so a cycle through them.
    pub fn check_ticket_relationships(
        &self,
        repo: &ResolvedRepository,
        id: &ItemId,
        proposed: &ProposedRelationships,
    ) -> Result<RelationshipCheckDto, ReadError> {
        self.check_relationships_over(repo, id, proposed, None)
    }

    /// `check_ticket_relationships` as a save makes it, before it writes a
    /// ticket's `deps` or `parent`: the basis of every context, the primary
    /// included, is first compared with the one the index stores, by stat
    /// and by the hash of each file too new for its stat, and each context
    /// whose basis moved is read from disk, its tickets and comments
    /// standing in the check for what the index holds of it. So a cycle that
    /// a commit made outside Manyhands closes is found before the next
    /// refresh. Nothing is written to the index: what was read is not
    /// stored, and no context is marked.
    ///
    /// No lease is taken, and none is to be held by the caller: reading a
    /// context is a scan, and no scan runs under the lease.
    pub(crate) fn check_ticket_relationships_reading_moved_contexts(
        &self,
        repo: &ResolvedRepository,
        id: &ItemId,
        proposed: &ProposedRelationships,
    ) -> Result<RelationshipCheckDto, ReadError> {
        let moved = MovedContexts::observe(self, repo).map_err(|mut error| {
            error.scope.item_id = Some(id.to_string());
            error
        })?;
        self.check_relationships_over(repo, id, proposed, Some(&moved))
    }

    /// The check both of those make: over the index, with the contexts of
    /// `moved`, when it is given, read from disk in place of what the index
    /// holds of them.
    fn check_relationships_over(
        &self,
        repo: &ResolvedRepository,
        id: &ItemId,
        proposed: &ProposedRelationships,
        moved: Option<&MovedContexts>,
    ) -> Result<RelationshipCheckDto, ReadError> {
        let id = id.to_string();
        let deps: BTreeSet<String> = proposed.deps.iter().map(ToString::to_string).collect();
        let parent = proposed.parent.as_ref().map(ToString::to_string);
        // The comments a stored edge names, as every relationship read
        // has them, and the ones only the proposal names.
        let named: BTreeSet<&String> = deps.iter().chain(&parent).collect();
        let named: Vec<String> = named.into_iter().cloned().collect();
        self.read_tickets_naming(repo, &named, moved, |tickets| {
            Ok(tickets
                .related
                .check(&id, deps, parent, tickets.index.clone(), tickets.complete))
        })
        .map_err(|mut error| {
            error.scope.item_id = Some(id.clone());
            error
        })
    }
}

/// The nonconforming entries of a list of `kind`: one for each file, in
/// each context, that has a stored conformity problem, lies where an item
/// of that kind lives, and is not the file of an item the index holds in
/// that context. A file with several problems is one entry, and a problem
/// stored twice is listed once.
fn nonconforming_entries(
    kind: ItemDtoKind,
    stored: &[StoredItem],
    problems: &[StoredProblem],
    index: &IndexStateDto,
) -> Vec<ItemDto> {
    let mut entries: Vec<ItemDto> = Vec::new();
    for stored_problem in problems {
        if !CONFORMITY_PROBLEMS.contains(&stored_problem.code)
            || !stored_problem.path.starts_with(kind.path_prefix())
            || stored.iter().any(|item| {
                item.context.worktree == stored_problem.context.worktree
                    && item.path == stored_problem.path
            })
        {
            continue;
        }
        let dto = problem(stored_problem.code, &stored_problem.path);
        // The problems arrive in context and then path order.
        match entries.last_mut() {
            Some(entry)
                if entry.path == stored_problem.path
                    && entry.context.worktree == stored_problem.context.worktree =>
            {
                if !entry.problems.contains(&dto) {
                    entry.problems.push(dto);
                }
            }
            _ => entries.push(bare_item(
                kind,
                &stored_problem.path,
                &stored_problem.context,
                vec![dto],
                index,
            )),
        }
    }
    entries
}

/// `item_not_found`, with a refresh of the repository as its recovery when
/// a refresh could change the answer.
pub(super) fn item_not_found(repo: &ResolvedRepository, refresh: bool) -> ReadError {
    let error = ReadError::new(ResultCode::ItemNotFound);
    if !refresh {
        return error;
    }
    error.with_recovery(vec![refresh_action(repo)])
}

/// The worktree a caller named as a read's context, as the index writes
/// one: `None` is the repository root.
fn named_worktree(repo: &ResolvedRepository, context: Option<&Path>) -> Result<String, ReadError> {
    match context {
        None => absolute_path_string(repo.root()),
        Some(context) => fs::canonicalize(context)
            .ok()
            .and_then(|context| absolute_path_string(&context)),
    }
    .ok_or_else(ReadError::invalid_path)
}

/// The context whose worktree is `worktree`: the repository root, or an
/// item context the index holds as active and the reads present. Any other
/// is `invalid_path`.
fn named_context(
    connection: &Connection,
    repo: &ResolvedRepository,
    worktree: &str,
) -> Result<StoredContext, ReadError> {
    let root = absolute_path_string(repo.root()).ok_or_else(ReadError::invalid_path)?;
    match stored_contexts(connection, repo)?
        .into_iter()
        .find(|context| context.worktree == worktree)
    {
        Some(context) if worktree == root || context.kind == ItemContextKind::Active => Ok(context),
        Some(_) => Err(ReadError::invalid_path()),
        None if worktree == root => Ok(unobserved_root(root)),
        None => Err(ReadError::invalid_path()),
    }
}

/// The root, whose worktree is `root`, when the index holds no context for
/// it. The root is a context whether or not it has been observed;
/// unobserved, nothing has verified its branch.
fn unobserved_root(root: String) -> StoredContext {
    StoredContext {
        kind: ItemContextKind::Unverified,
        branch: None,
        worktree: root,
        head_oid: None,
    }
}

/// The path rule of the reads by path. `path` is read in the context
/// whose worktree is `worktree` only when it is a canonical item path,
/// `docs/**/*.md` or `.manyhands/tickets/<id>/ticket.md`, or the path of
/// a nonconforming entry a list shows for that context: the same rule
/// that makes the entry. Anything else is `invalid_path`.
///
/// Returns the kind of item the path is a place of, and the problems the
/// index holds for the file there.
fn readable_path(
    connection: &Connection,
    repo: &ResolvedRepository,
    index: &IndexStateDto,
    worktree: &str,
    path: &str,
) -> Result<(ItemDtoKind, Vec<ProblemCode>), ReadError> {
    // What the index holds for this file in this context.
    let here: Vec<ProblemCode> = stored_problems(connection, repo)?
        .into_iter()
        .filter(|problem| problem.context.worktree == worktree && problem.path == path)
        .map(|problem| problem.code)
        .collect();
    let kind = canonical_item_kind(path)
        .or_else(|| {
            ItemDtoKind::ALL
                .into_iter()
                .find(|kind| path.starts_with(kind.path_prefix()))
                .filter(|_| here.iter().any(|code| CONFORMITY_PROBLEMS.contains(code)))
        })
        .ok_or_else(|| {
            // An index that is behind may not yet hold the problem that
            // would make this path one a list shows.
            let error = ReadError::invalid_path();
            if index.state == IndexState::Current {
                error
            } else {
                error.with_recovery(vec![refresh_action(repo)])
            }
        })?;
    Ok((kind, here))
}

/// What is at a path in a context, as a write's precondition states it.
pub(crate) struct ObservedPath {
    /// The file's token, or the absent token of the branch and the path.
    pub(crate) token: String,
    /// The file's bytes. `None` when nothing is at the path.
    pub(crate) bytes: Option<Vec<u8>>,
}

/// Observes `path` in the context whose worktree is `worktree` and whose
/// branch the index holds as `branch`. Something at the path that is not a
/// regular file reached through real directories is `invalid_path`.
pub(crate) fn observe_in_context(
    repo: &ResolvedRepository,
    branch: Option<&str>,
    worktree: &str,
    path: &str,
) -> Result<ObservedPath, ReadError> {
    match read_item_file(repo, worktree, path)? {
        ItemFileRead::Found(file) => Ok(ObservedPath {
            token: observation_token(branch, path, &file.bytes),
            bytes: Some(file.bytes),
        }),
        ItemFileRead::Missing => Ok(ObservedPath {
            token: absent_token(branch, path),
            bytes: None,
        }),
        ItemFileRead::NotAFile => Err(ReadError::invalid_path()),
    }
}

/// The recovery that refreshes this repository's index.
fn refresh_action(repo: &ResolvedRepository) -> RecoveryAction {
    let root = absolute_path_string(repo.root());
    root_action(RecoveryActionKind::IndexRefresh, root.as_deref())
}

#[cfg(test)]
#[path = "items_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "freshness_tests.rs"]
mod freshness_tests;
