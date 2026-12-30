use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, mpsc},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
#[cfg(unix)]
use std::{
    ffi::CString,
    io::{Read, Write},
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::{ffi::OsStrExt, fs::MetadataExt},
    },
};

use git2::{
    BranchType, Config, ConfigLevel, Index, IndexEntry, Repository, RepositoryInitOptions,
    Signature, Status, StatusOptions, WorktreeAddOptions,
};
use rusqlite::{OptionalExtension, TransactionBehavior, params};
use time::OffsetDateTime;

use crate::canonical::{self, metadata::MetadataPatch};

mod activity;
mod basis;
mod bridges;
mod cleanup;
mod closure;
pub use closure::factory_abandon::KeptCommit;
pub(crate) use closure::factory_abandon::{FactoryCloseAbandon, FactoryCloseAbandonError};
pub use closure::{
    BranchAnswer, BranchClosureOutcome, BranchRecording, CloseTicketRequest, ClosureAction,
    ClosureBlocker, ClosureExpectation, ClosureRecording, ClosureTips, ClosureWithdrawalPreflight,
    PlannedClosure, PreviewTicketClosureRequest, TicketClosureError, TicketClosureOutcome,
    TicketClosurePreflight, TicketClosurePreview, TicketClosureResult,
};
mod comment_publication;
mod context_materialize;
mod context_release;
mod context_retirement;
pub use context_release::{ContextReleaseOutcome, ReleaseContextRequest};
pub use context_retirement::{
    ContextRetirementOutcome, ContextRetirementReport, ReenterContextRetirementRequest,
    RetireContextRequest, RetirementAbandonMetadata, RetirementDisposition, RetirementRemoval,
};
pub use definition_write::{
    ApprovalByWrite, DefinitionChange, DefinitionWriteOutcome, DefinitionWriteRequest,
};
mod coordination;
mod definition_write;
#[cfg(test)]
mod definition_write_tests;
mod factory_writes;
#[cfg(test)]
mod factory_writes_tests;
#[cfg(test)]
mod remote_closure_comment_tests;
pub use comment_publication::*;
mod blocker;
#[cfg(test)]
mod command_index_tests;
#[cfg(test)]
mod comment_publication_tests;
#[cfg(test)]
mod context_index_tests;
#[cfg(test)]
mod context_materialize_tests;
mod discovery;
#[cfg(test)]
mod git_fixtures;
#[cfg(test)]
mod index_step_tests;
mod integration;
mod item_merges;
pub mod keys;
pub use blocker::{Blocker, BusyReason, Sleeper, WaitPolicy};
pub(crate) use blocker::{BlockerRow, LiveHolder, Waited};
mod liveness;
#[doc(hidden)]
pub use liveness::{ProcessProbe, SystemProbe, this_host};
mod local_sync;
mod mutation;
#[cfg(unix)]
mod native_resolution;
#[cfg(windows)]
#[path = "repository/native_resolution/windows.rs"]
mod native_resolution;
pub(crate) mod path_identity;
mod promotion;
pub(crate) use promotion::run::transient_code;
mod publication;
pub use publication::Publication;
mod pull_request_links;
mod read;
mod recovery;
mod registration_removal;
mod remote;
mod setup;
mod ticket_guard;
pub mod transport;
#[cfg(test)]
mod whole_refresh_tests;

use activity::PrimaryActivityMap;
use basis::Basis;
pub use bridges::abandon::{
    AbandonOperationOutcome, AbandonOperationRequest, AbandonableOperation, OperationRemains,
    PendingStanding,
};
pub use bridges::folder::{
    CreateFolderError, CreateFolderOutcome, CreateFolderRequest, DocumentFolderPath,
    DocumentFolderPathProblem, FolderDiscovery,
};
pub use bridges::identity::{
    InitialsChange, LocalIdentity, SetLocalIdentityOutcome, SetLocalIdentityRequest,
};
pub use bridges::repair::RepairItemRequest;
use coordination::{
    BootstrapLease, CacheReadGuard, CacheWriteGuard, RepositoryLease, bootstrap_lease,
    cache_read_guard, cache_read_guard_waiting, cache_write_guard, cache_write_guard_waiting,
    leases_are_free, repository_lease,
};
use discovery::{
    CANNOT_BE_INSPECTED, CANNOT_BE_READ, ContextKey, ContextObservation, ListedContext,
    ObservedActivity, ObservedCommentThread, ObservedContexts, RootConfiguration, RootObservation,
    RootObservationProblem, check_registry_integrity, migrate_registry, observe_contexts,
    open_registry, open_registry_read_only,
};
use factory_writes::WorkerWrite;
pub(crate) use factory_writes::{
    BringIn, BringInApplied, BringInPlan, WorkerRecordOutcome, WorkerRecordRequest,
    WorkerRecordValue,
};
pub use keys::{
    GeneratedKeyDeletionPreflight, KeyReadiness, PrivateKeySourceState, PublicKeyMetadataState,
    RegisterSharedKeyOutcome, RegisterSharedKeyRequest, SharedKeyId, SharedKeyIdParseError,
    SharedKeyOwnership, SharedKeyRegistration, SharedKeySelectionOutcome,
    UnregisterSharedKeyOutcome,
};
pub use local_sync::LocalContextSyncObservationDto;
#[cfg(test)]
pub(crate) use mutation::Accepted as RetirementAccepted;
pub use mutation::*;
pub use promotion::*;
pub use read::*;
use recovery::{
    IndexOwner, LocalStep, RecoveryRecord, advance_after_observation, begin_or_reconcile_operation,
    claim_indexing, discard_operation, owns_indexing, pending_for_root,
    record_owned_persisted_context, record_persisted_context as record_recovery_context,
    touch_indexing, transition_indexing,
};
#[doc(hidden)]
pub use remote::POLL_PROGRESS_THROTTLE;
pub use remote::{
    AutomaticBackoff, AutomaticPollEligibility, ConfirmedCommitIdentity, ConflictDto,
    ConflictEligibility, ConflictObservation, ConflictPathDto, ConflictPathKind,
    ConflictPathStructure, ConflictPathToken, ConflictReadEligibility, ConflictReadNextAction,
    ConflictStage, ConflictState, ConflictTarget, EphemeralSynchronizationConflictSides,
    ExpectedConfiguration, ObservePublicationRemoteRequest, PollCompletion, PollDisposition,
    PollIneligibility, PollPublicationRemoteRequest, PollTargetReport, PollingInterval,
    PublishPendingReason, RedactedConflictBytes, RemoteContextSnapshot, RemoteContextState,
    RemoteHistoryChoices, RemoteHistoryEntry, RemoteHistoryError, RemoteHistoryRelation,
    RemoteHistoryReport, RemoteObservationError, RemoteObservationOutcome, RemoteOperationAction,
    RemoteOperationInspection, RemoteOperationPhase, RemoteOperationPriority,
    RemoteOperationSafePoint, RemoteOperationTarget, RemoteOperationTargetError,
    RemoteOutcomeCategory, RemotePollError, RemotePollInvocation, RemotePollOutcome,
    RemotePollReport, RemotePollResult, RemotePollingConfiguration, RemotePollingValueError,
    RemotePublicationEvidence, RemoteRefClassification, RemoteRefObservation, RemoteRefPlan,
    RemoteRefPlanError, RemoteRefTarget, RemoteReservation, RemoteReservationOutcome,
    RemoteSafePointOutcome, RemoteSnapshot, ResolveSynchronizationOutcome,
    ResolveSynchronizationRequest, RootCheckout, SafePointRequest,
    SynchronizationConflictInspection, SynchronizationConflictPath, SynchronizationError,
    SynchronizationObserver, SynchronizationOutcome, SynchronizationResult,
    SynchronizationSettings, SynchronizationStage, SynchronizationTarget, SynchronizeRemoteRequest,
    root_checkout,
};
pub use setup::cancel::{
    CancelSetupRequest, LocalBranch, RemoteBranch, SetupCancelError, SetupCancelReport,
};
pub use setup::poll::{SetupPollError, SetupPollOutcome, SetupPollReport};

pub const REGISTRY_FILE: &str = "manyhands.sqlite3";
/// The attempt ID `conflict resolve` derives, for the source-included test
/// target that pins it.
#[cfg(test)]
#[allow(unused_imports)]
pub(crate) use mutation::conflict_resolve_attempt;
/// The conflict read's string tokens and display rule, for the
/// source-included test targets that pin them.
#[cfg(test)]
#[allow(unused_imports)]
pub(crate) use remote::conflict_read::{
    display_path as conflict_display_path, observation_text, path_tokens,
};
#[cfg(test)]
#[allow(unused_imports)] // Used by the source-included isolated SSH test runner.
pub(crate) use remote::observation_tests;
/// The poll's test seam, for the dispatcher's tests in `crate::factory` (Wave 07
/// Cycle 06, design R-7).
#[cfg(test)]
#[allow(unused_imports)]
pub(crate) use remote::synthetic_fetch;
const INDEX_OWNER_HEARTBEAT_INTERVAL: Duration = Duration::from_secs(1);
const INDEX_OWNER_STALE_AFTER: i64 = 3;
const REGISTRY_BUSY_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_DOCUMENT_DIRECTORY_DEPTH: usize = 16;
const MAX_DOCUMENT_DIRECTORY_ENTRIES: usize = 100_000;
const MAX_MANAGED_DIRECTORY_DEPTH: usize = 1;
const MAX_MANAGED_DIRECTORY_ENTRIES: usize = 100_000;
type LifecycleLeaseHook = (LifecycleLeasePhase, Box<dyn FnOnce() + Send>);
type PollBoundaryHook = Box<dyn FnMut(FailurePoint, Option<usize>) + Send>;
#[cfg(unix)]
type OwnedPathHook = (
    Option<PathBuf>,
    PathBuf,
    OwnedPathBoundary,
    Box<dyn FnOnce() + Send>,
);
#[cfg(unix)]
type OwnedPathHooks = Mutex<Vec<OwnedPathHook>>;
#[cfg(unix)]
static OWNED_PATH_HOOK: std::sync::OnceLock<OwnedPathHooks> = std::sync::OnceLock::new();

#[cfg(unix)]
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OwnedPathBoundary {
    Read,
    Replace,
    TempWritten,
    TempVerified,
    Remove,
}

fn remote_target_matcher(action: RepositoryOperation, name: &str, url: Option<&str>) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"manyhands.lifecycle.remote-target.v1\0");
    hasher.update(format!("{action:?}").as_bytes());
    hasher.update(&[0]);
    hasher.update(name.as_bytes());
    if let Some(url) = url {
        hasher.update(&[0]);
        hasher.update(url.as_bytes());
    }
    format!("remote-v1-{}", hasher.finalize().to_hex())
}

fn authoring_context_target(target: &AuthoringTarget) -> String {
    format!(
        "authoring-context-v1/{}/{}/{:?}",
        authoring_kind_segment(&target.kind),
        target.item_id,
        target.intent
    )
}

fn authoring_write_target(target: &AuthoringTarget, paths: &[&Path]) -> String {
    let paths = paths
        .iter()
        .map(|path| path.to_string_lossy())
        .collect::<Vec<_>>()
        .join("\0");
    format!("{}\0{}", authoring_context_target(target), paths)
}

/// Writes a save's relationship inputs into a ticket's unknown metadata, in
/// the form the file holds them: `deps` sorted by ID text with each ID
/// once, `parent` one string, and neither key for a clear or an empty list.
/// A key that is replaced keeps its place and a new one follows the others.
/// The ticket fields (`queue`, `priority`, `assignee`) follow `deps`, and
/// the metadata patch is applied last of all.
///
/// The short code is written once: only where the metadata has no `slug`
/// key or has it as null. Any other value, valid or not, stays.
fn apply_ticket_write_options(
    unknown: &mut serde_yaml::Mapping,
    options: TicketWriteOptions,
    worker: WorkerWrite,
) {
    if let Some(slug) = options.slug
        && unknown.get("slug").is_none_or(serde_yaml::Value::is_null)
    {
        unknown.insert("slug".into(), slug.into());
    }
    match options.parent {
        RelationshipWrite::Unchanged => {}
        RelationshipWrite::Clear => {
            unknown.shift_remove("parent");
        }
        RelationshipWrite::Set(parent) => {
            unknown.insert("parent".into(), parent.to_string().into());
        }
    }
    match options.deps {
        RelationshipWrite::Unchanged => {}
        RelationshipWrite::Clear => write_dependencies(unknown, Vec::new()),
        RelationshipWrite::Set(dependencies) => write_dependencies(unknown, dependencies),
    }
    write_field(unknown, "queue", options.fields.queue, |queue| queue.into());
    write_field(unknown, "priority", options.fields.priority, |priority| {
        serde_yaml::Value::Number(priority.into())
    });
    write_field(unknown, "assignee", options.fields.assignee, |assignee| {
        assignee.into()
    });
    worker.apply(unknown);
    options.metadata.apply(unknown);
}

/// Writes one of the ticket fields: `Set` inserts the key (a key already
/// there keeps its place, a new one is appended), `Clear` removes it and
/// `Unchanged` leaves whatever the file has, valid or not.
fn write_field<T>(
    unknown: &mut serde_yaml::Mapping,
    key: &str,
    write: RelationshipWrite<T>,
    value: impl FnOnce(T) -> serde_yaml::Value,
) {
    match write {
        RelationshipWrite::Unchanged => {}
        RelationshipWrite::Clear => {
            unknown.shift_remove(key);
        }
        RelationshipWrite::Set(set) => {
            unknown.insert(key.into(), value(set));
        }
    }
}

/// Writes `deps` sorted by ID text with each ID once, or no key for an
/// empty list.
fn write_dependencies(unknown: &mut serde_yaml::Mapping, dependencies: Vec<canonical::ItemId>) {
    let mut dependencies: Vec<String> = dependencies.iter().map(ToString::to_string).collect();
    dependencies.sort();
    dependencies.dedup();
    if dependencies.is_empty() {
        unknown.shift_remove("deps");
    } else {
        unknown.insert(
            "deps".into(),
            serde_yaml::Value::Sequence(dependencies.into_iter().map(Into::into).collect()),
        );
    }
}

/// The error of a save that was given the intent of a repair: a repair is
/// made by `repair_item`, which takes a corrected source and no draft.
fn repair_intent_error(operation: RepositoryOperation, root: &Path) -> RepositoryError {
    RepositoryError::new(
        operation,
        Some(root.to_owned()),
        RepositoryErrorKind::OperationMismatch,
        "a repair is made by repair_item, not by a save",
    )
}

/// The error of a save that was given the intent of a materialization: a
/// worktree is made on an existing branch by `context materialize`, which
/// writes no item.
fn materialize_intent_error(operation: RepositoryOperation, root: &Path) -> RepositoryError {
    RepositoryError::new(
        operation,
        Some(root.to_owned()),
        RepositoryErrorKind::OperationMismatch,
        "a context is materialized by context materialize, not by a save",
    )
}

/// Refuses a save that was given the intent of a repair, before its
/// operation begins.
fn refuse_repair_intent(
    intent: ContextIntent,
    operation: RepositoryOperation,
    root: &Path,
) -> Result<(), RepositoryError> {
    match intent {
        ContextIntent::Create | ContextIntent::Edit => Ok(()),
        ContextIntent::Repair => Err(repair_intent_error(operation, root)),
        ContextIntent::Materialize => Err(materialize_intent_error(operation, root)),
    }
}

/// The closed-ticket guard (C5) of an edit of a ticket, asked under the
/// lease once the call's row is begun. Only a new row is refused: a
/// resumed row predates any closure, since closure blocks while one
/// exists (C12). A creation, a repair and a write to another kind are not
/// asked. A configuration that is not valid is left for the call to
/// report.
///
/// A branch record that holds the ticket (R-17) is asked first, in either
/// mode, from the registry: `recovery_required` naming the record. A direct
/// record is no hold, and its closure is the guard's.
///
/// A materialization (`ContextIntent::Materialize`) is asked too, for either
/// kind of item, and has its own checks: see `context_materialize`.
fn refuse_closed_ticket(
    service: &RepositoryService,
    repository: &Repository,
    root: &Path,
    operation: RepositoryOperation,
    target: &AuthoringTarget,
    record: RecoveryRecord,
) -> Result<(), RepositoryError> {
    let materialize = matches!(target.intent, ContextIntent::Materialize);
    if !record.is_new
        || (!materialize
            && (!matches!(target.kind, AuthoringKind::Ticket)
                || !matches!(target.intent, ContextIntent::Edit)))
    {
        return Ok(());
    }
    let ConfigurationInspection::Valid(configuration) = read_configuration_for(root, operation)?
    else {
        return Ok(());
    };
    // A materialization has holds and a guard of its own, for either kind
    // of item, and they come before any check of the context (R-29).
    if materialize {
        return context_materialize::refuse_unmaterializable(
            service,
            repository,
            root,
            operation,
            target,
            &configuration.primary_branch,
            configuration.integration(),
        );
    }
    // A branch record that holds the ticket (R-17) refuses before the guard
    // below, which reads only the primary and so finds a closing ticket
    // open. A direct record is no hold here: its closure is the guard's.
    if let Some(holder) = service.branch_hold_of(root, &target.item_id, operation)? {
        return Err(closure::record::hold_refusal(holder).for_operation(operation, root));
    }
    ticket_guard::require_ticket_open(
        repository,
        &configuration.primary_branch,
        &target.item_id,
        configuration.integration(),
    )
    .map_err(|error| error.for_operation(operation, root))
}

fn creation_destination_is_safe(expected: &ExpectedPathObservation) -> bool {
    matches!(expected, ExpectedPathObservation::Missing)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct OperationId(ulid::Ulid);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OperationIdParseError;

impl OperationId {
    pub fn new() -> Self {
        Self(ulid::Ulid::new())
    }

    pub fn parse(value: &str) -> Result<Self, OperationIdParseError> {
        let id: ulid::Ulid = value.parse().map_err(|_| OperationIdParseError)?;
        (id.to_string() == value)
            .then_some(Self(id))
            .ok_or(OperationIdParseError)
    }
}

impl Default for OperationId {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for OperationId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

impl fmt::Display for OperationIdParseError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("operation ID must be a canonical uppercase ULID")
    }
}

impl std::error::Error for OperationIdParseError {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExpectedPathObservation {
    Missing,
    Blake3([u8; 32]),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExternalChangeExpectation {
    Missing,
    Changed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExternalChangeDiagnostic {
    pub root: PathBuf,
    pub operation: RepositoryOperation,
    pub item_id: canonical::ItemId,
    pub context: PathBuf,
    pub path: PathBuf,
    pub expectation: ExternalChangeExpectation,
}

impl ExpectedPathObservation {
    pub fn from_bytes(bytes: &[u8]) -> Self {
        Self::Blake3(*blake3::hash(bytes).as_bytes())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IndexPending<T> {
    pub authoritative: T,
}

impl<T> IndexPending<T> {
    pub fn new(authoritative: T) -> Self {
        Self { authoritative }
    }
}

pub struct RepositoryService {
    registry_path: PathBuf,
    /// The registry file as this service last migrated it: a call that
    /// opens the same file with the same schema does not migrate it again
    /// (`open_migrated_registry`). Registry open sets it.
    registry_memo: Mutex<Option<RegistryMemo>>,
    /// The ssh-agent socket (SSH_AUTH_SOCK as the process had it when the
    /// service opened), used only to sign for the selected key.
    agent_socket: Option<PathBuf>,
    remote_reservation_scope: Arc<()>,
    availability: Mutex<IndexAvailability>,
    failure_point: Mutex<Option<FailurePoint>>,
    /// Whether the process ends at the failure point instead of the call
    /// failing there: what a kill at that point leaves.
    failure_exits: std::sync::atomic::AtomicBool,
    lifecycle_lease_hook: Mutex<Option<LifecycleLeaseHook>>,
    poll_boundary_hook: Mutex<Option<PollBoundaryHook>>,
    observation_hook: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    refresh_persist_hook: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    refresh_claim_hook: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    index_owner_heartbeat_hook: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    registration_git_hook: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    corrupt_cache_decision_hook: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    corrupt_cache_critical_hook: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    rebuild_error_hook: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    /// What a test runs in the mutation boundary, immediately before a
    /// request's domain call.
    request_hook: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    acceptance_hook: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    /// What a test runs in `set_local_identity` while it holds the lock
    /// on the repository's configuration file.
    identity_lock_hook: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    /// Where the factory's approvals are kept, when the service has one:
    /// the library never reads the environment for it, nor creates it.
    factory_directory: Option<PathBuf>,
    /// What the request records read the time from.
    clock: Arc<dyn mutation::Clock>,
    /// The context trees `validate_context_tree` accepted, so that one it
    /// accepted is not walked again in this process.
    context_tree_validations: Mutex<ContextTreeValidations>,
    /// What an operation read asks whether a holder's process exists.
    process_probe: Arc<dyn liveness::ProcessProbe>,
    /// How long a writer waits for a live holder of the row in its way.
    wait_policy: WaitPolicy,
    /// How long a lifecycle waits for the repository lease before it is
    /// `busy`; a test shortens it.
    lease_wait: std::time::Duration,
    /// How long a call waits for the index's lock before it is `busy`; a
    /// test shortens it.
    index_lock_wait: std::time::Duration,
    /// What that wait lets its time pass with.
    sleeper: Arc<dyn Sleeper>,
}

/// What a registry open runs on the registry's path between its migration
/// and its audits (`set_registry_open_hook_for_testing`).
#[cfg(test)]
type RegistryOpenHook = Box<dyn FnOnce(&Path)>;

#[cfg(test)]
thread_local! {
    /// What the next registry open on this thread runs between its
    /// migration and its audits (`set_registry_open_hook_for_testing`).
    static REGISTRY_OPEN_HOOK: std::cell::RefCell<Option<RegistryOpenHook>> =
        const { std::cell::RefCell::new(None) };
}

/// Has the next registry open on this thread run `hook` on the registry's
/// path once it has migrated and before it audits, as a newer build's
/// change of the schema committed then would come.
#[cfg(test)]
fn set_registry_open_hook_for_testing(hook: impl FnOnce(&Path) + 'static) {
    REGISTRY_OPEN_HOOK.with(|slot| *slot.borrow_mut() = Some(Box::new(hook)));
}

#[cfg(test)]
fn run_registry_open_hook(path: &Path) {
    if let Some(hook) = REGISTRY_OPEN_HOOK.with(|slot| slot.borrow_mut().take()) {
        hook(path);
    }
}

/// A registry file as a service migrated it: the file's identity (its
/// device and inode, or volume and file ID) and its `PRAGMA
/// schema_version` once migrated. A file put in place of it has another
/// identity, and a change to its schema another version; either is
/// migrated again (design decision 9).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RegistryMemo {
    file: (u64, u128),
    schema_version: i64,
}

impl RegistryMemo {
    /// The memo of the registry file at `path`, which `connection` has
    /// open; `None` when either part cannot be read, and the file is then
    /// migrated by every call that opens it, as before there was a memo.
    fn of(connection: &rusqlite::Connection, path: &Path) -> Option<Self> {
        // Read without a descriptor of the registry: closing one would drop
        // this process's SQLite locks on it (`coordination::path_identity`).
        let file = coordination::path_identity(path).ok()?;
        let schema_version = connection
            .query_row("PRAGMA schema_version", [], |row| row.get(0))
            .ok()?;
        Some(Self {
            file,
            schema_version,
        })
    }
}

/// The registry connection one remote call reads the shared keys through
/// (design decision 36): the call opens it at its first key read, through
/// `open_migrated_registry`, and closes it when the call ends. It holds
/// the connection and nothing else. Each read takes the cache guard and a
/// read transaction of its own, as a read on a connection of its own does,
/// and so reads the rows as they are then; nothing a read finds is kept
/// for the next. A read that finds the registry file no longer the one the
/// call opened, or no longer as this service migrated it, opens it again
/// as `open_migrated_registry` would.
pub(crate) struct CallRegistry {
    held: std::cell::RefCell<Option<(rusqlite::Connection, RegistryMemo)>>,
}

impl CallRegistry {
    pub(crate) fn new() -> Self {
        #[cfg(test)]
        key_reads::call_begins();
        Self {
            held: std::cell::RefCell::new(None),
        }
    }
}

#[cfg(test)]
impl Drop for CallRegistry {
    fn drop(&mut self) {
        key_reads::call_ends();
    }
}

/// What a test counts of the key reads made on this thread: the remote
/// calls begun, the registry opens the key reads made, and how many of
/// those were made while a remote call was open.
#[cfg(test)]
pub(crate) mod key_reads {
    use std::cell::Cell;

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub(crate) struct KeyReadCounts {
        pub(crate) calls: usize,
        pub(crate) opens: usize,
        pub(crate) opens_in_calls: usize,
    }

    thread_local! {
        static COUNTS: Cell<KeyReadCounts> = const {
            Cell::new(KeyReadCounts { calls: 0, opens: 0, opens_in_calls: 0 })
        };
        static OPEN_CALLS: Cell<usize> = const { Cell::new(0) };
    }

    /// The counts on this thread so far.
    pub(crate) fn counts() -> KeyReadCounts {
        COUNTS.with(Cell::get)
    }
    pub(super) fn call_begins() {
        OPEN_CALLS.with(|open| open.set(open.get() + 1));
        COUNTS.with(|counts| {
            let mut value = counts.get();
            value.calls += 1;
            counts.set(value);
        });
    }
    pub(super) fn call_ends() {
        OPEN_CALLS.with(|open| open.set(open.get().saturating_sub(1)));
    }
    pub(super) fn registry_opened() {
        let in_call = OPEN_CALLS.with(Cell::get) > 0;
        COUNTS.with(|counts| {
            let mut value = counts.get();
            value.opens += 1;
            value.opens_in_calls += usize::from(in_call);
            counts.set(value);
        });
    }
}

struct IndexOwnerHeartbeat {
    stop: Option<mpsc::Sender<()>>,
    worker: Option<thread::JoinHandle<()>>,
}

impl IndexOwnerHeartbeat {
    fn start(
        registry_path: PathBuf,
        owner: IndexOwner,
        root: PathBuf,
        heartbeat_hook: Option<Box<dyn FnOnce() + Send>>,
    ) -> Self {
        Self::beating(heartbeat_hook, move || {
            // Heartbeats use their own brief cache guard so scans remain unguarded.
            let _ = touch_refresh_index_owner(&registry_path, owner.clone(), &root);
        })
    }

    /// The heartbeat of a rebuild, which claims no index ownership: its
    /// row is touched for as long as the rebuild works under it, so that
    /// the row shows a call at work while no lease is held.
    fn start_for_rebuild(registry_path: PathBuf, record_id: i64, root: PathBuf) -> Self {
        Self::beating(None, move || {
            let _ = touch_rebuild_operation(&registry_path, record_id, &root);
        })
    }

    /// Runs `touch` once in every heartbeat interval until dropped.
    fn beating(
        heartbeat_hook: Option<Box<dyn FnOnce() + Send>>,
        touch: impl Fn() + Send + 'static,
    ) -> Self {
        let (stop, stopped) = mpsc::channel();
        let worker = thread::spawn(move || {
            if let Some(hook) = heartbeat_hook {
                hook();
            }
            loop {
                match stopped.recv_timeout(INDEX_OWNER_HEARTBEAT_INTERVAL) {
                    Ok(()) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    Err(mpsc::RecvTimeoutError::Timeout) => touch(),
                }
            }
        });
        Self {
            stop: Some(stop),
            worker: Some(worker),
        }
    }
}

impl Drop for IndexOwnerHeartbeat {
    fn drop(&mut self) {
        self.stop.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum IndexAvailability {
    Ready,
    Degraded,
}

#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LifecycleLeasePhase {
    RemoveRemoteUnselected,
    SetPublicationRemoteExisting,
    /// A ticket repair holds the lease and its row is begun, before it asks
    /// anything of the item.
    RepairBegun,
    /// A definition write holds the lease with its row begun, before it
    /// reads anything of the repository.
    DefinitionWriteBegun,
    /// A definition write holds the lease with its intent journalled, and
    /// has made nothing in the repository yet.
    DefinitionWriteBeforeCommit,
}

/// The message of the commit enablement makes.
const INITIALIZATION_MESSAGE: &str = "Initialize Manyhands";

#[derive(Clone)]
pub struct CommitIdentity {
    pub name: String,
    pub email: String,
}

#[derive(Clone)]
pub struct CreateRepositoryRequest {
    pub root: PathBuf,
    pub primary_branch: String,
    pub identity: Option<CommitIdentity>,
    pub operation_id: OperationId,
}

#[derive(Clone)]
pub struct EnableRepositoryRequest {
    pub root: PathBuf,
    pub primary_branch: String,
    pub identity: Option<CommitIdentity>,
    pub operation_id: OperationId,
}

#[derive(Clone)]
pub struct AddRemoteRequest {
    pub root: PathBuf,
    pub name: String,
    pub url: String,
    pub operation_id: OperationId,
}

#[derive(Clone)]
pub struct SetPublicationRemoteRequest {
    pub root: PathBuf,
    pub name: Option<String>,
    pub operation_id: OperationId,
}

#[derive(Clone)]
pub struct RemoveRemoteRequest {
    pub root: PathBuf,
    pub name: String,
    pub operation_id: OperationId,
}

#[derive(Clone)]
pub struct RemoveRegistrationRequest {
    pub root: PathBuf,
    pub operation_id: OperationId,
}

#[derive(Clone)]
pub struct RefreshRepositoryRequest {
    pub root: PathBuf,
    pub operation_id: OperationId,
}

#[derive(Clone)]
pub struct RebuildRepositoryRequest {
    pub root: PathBuf,
    pub operation_id: OperationId,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecoveryInspection {
    Pending {
        operation_id: OperationId,
        operation: RepositoryOperation,
        root: PathBuf,
        item_id: Option<canonical::ItemId>,
        context: Option<PathBuf>,
        completed_step: Option<String>,
        next_action: RepositoryOperation,
    },
    LegacyIndexOperation {
        root: PathBuf,
        operation: RepositoryOperation,
        next_action: RepositoryOperation,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuthoringKind {
    Document,
    Ticket,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContextIntent {
    Create,
    Edit,
    /// The context of a nonconforming file that `repair_item` corrects.
    /// The item's ID need not be absent from primary, as a creation
    /// requires, nor be an item's there, as an edit requires: the file
    /// that will hold it is on primary and is not yet an item.
    Repair,
    /// The context of an item whose branch exists locally and whose
    /// worktree does not: the worktree is made on the branch as it is
    /// (`context materialize`). The item need not be on primary, and a
    /// branch that is not there is not made.
    Materialize,
}

#[derive(Clone)]
pub struct AuthoringTarget {
    pub root: PathBuf,
    pub kind: AuthoringKind,
    pub item_id: canonical::ItemId,
    pub intent: ContextIntent,
    pub operation_id: OperationId,
}

#[derive(Clone)]
pub struct ItemContext {
    pub root: PathBuf,
    pub kind: AuthoringKind,
    pub item_id: canonical::ItemId,
    pub branch: String,
    pub worktree: PathBuf,
}

pub enum ContextProvisionOutcome {
    Created(ItemContext),
    Reused(ItemContext),
    IndexPending { context: ItemContext },
}

#[derive(Clone)]
pub struct DocumentDraft {
    pub title: String,
    pub body: String,
}

#[derive(Clone)]
pub struct TicketDraft {
    pub title: String,
    pub ticket_type: String,
    pub status: String,
    pub project: Option<String>,
    pub team: Option<String>,
    pub body: String,
}

#[derive(Clone)]
pub struct SaveDocumentRequest {
    pub target: AuthoringTarget,
    pub source_path: Option<PathBuf>,
    pub destination_path: PathBuf,
    pub draft: DocumentDraft,
    pub expected_source: Option<ExpectedPathObservation>,
    pub expected_destination: ExpectedPathObservation,
}

#[derive(Clone)]
pub struct SaveTicketRequest {
    pub target: AuthoringTarget,
    pub draft: TicketDraft,
    pub expected_path: ExpectedPathObservation,
}

/// What a ticket save does with one key it writes into its front-matter
/// mapping.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub enum RelationshipWrite<T> {
    /// The key is carried through as the file has it.
    #[default]
    Unchanged,
    /// The key is removed.
    Clear,
    /// The key is written with this value.
    Set(T),
}

/// The relationship inputs of `RepositoryService::save_ticket_with`. The
/// default changes nothing and writes no short code.
///
/// The values are written as they are given. Whether a target exists,
/// whether a relationship closes a cycle and whether the short code follows
/// the grammar are the caller's to check before the call.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct TicketWriteOptions {
    /// `deps`. A set list is written sorted by ID text, each ID once; an
    /// empty one removes the key, as `Clear` does.
    pub deps: RelationshipWrite<Vec<canonical::ItemId>>,
    /// `parent`.
    pub parent: RelationshipWrite<canonical::ItemId>,
    /// The short code to write if the file has no `slug` key, or has it as
    /// null. A file with any other `slug` value, valid or not, keeps it,
    /// and the save is not rejected for that.
    ///
    /// A create that is tried again finds the file its first attempt
    /// wrote. When this is set and that file is a ticket with a `slug`
    /// that is not null, the file's value is adopted, so a different short
    /// code passed on the retry is ignored. When this is not set, nothing
    /// is adopted and the retry writes no `slug`.
    ///
    /// A retry must therefore set this if and only if the first attempt
    /// did. Otherwise what the retry would write differs from the file by
    /// its `slug`, and the retry is refused as an external change.
    pub slug: Option<String>,
    /// The project-defined front-matter keys to set or remove, applied after
    /// the relationship options. An empty patch leaves them alone. The patch
    /// is applied as given and must already have passed
    /// `MetadataPatch::check` (the mutation layer checks it): a direct
    /// library caller could otherwise write an owned key such as `slug`, or
    /// a value nested too deeply.
    pub metadata: MetadataPatch,
    /// `queue`, `priority` and `assignee`, written after the relationship
    /// options and before the metadata patch. The default leaves all three
    /// as the file has them. The values are written as they are given; the
    /// mutation layer checks them against the forms `canonical` defines.
    pub fields: TicketFieldsWrite,
}

/// What a ticket create or save does with `queue`, `priority` and
/// `assignee`. The default leaves all three as the file has them.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct TicketFieldsWrite {
    pub queue: RelationshipWrite<String>,
    pub priority: RelationshipWrite<u32>,
    pub assignee: RelationshipWrite<String>,
}

/// What a document write adds to the file beside its title and body. The
/// default changes nothing.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct DocumentWriteOptions {
    /// The project-defined front-matter keys to set or remove. An empty
    /// patch leaves them alone.
    pub metadata: MetadataPatch,
}

impl TicketWriteOptions {
    /// How far a save with these options reached: a save that sets `deps`
    /// or `parent` to anything was checked against the other tickets and
    /// items the index holds, for cycles and kinds, as
    /// `check_ticket_relationships` checks them; one that leaves both, or
    /// clears them, read nothing of another item.
    fn reach(&self) -> recovery::CallReach {
        let sets_deps = matches!(&self.deps, RelationshipWrite::Set(deps) if !deps.is_empty());
        if sets_deps || matches!(self.parent, RelationshipWrite::Set(_)) {
            recovery::CallReach::OtherItems
        } else {
            recovery::CallReach::OwnItem
        }
    }
}

#[derive(Clone)]
pub struct SubmitCommentRequest {
    pub target: AuthoringTarget,
    pub comment_id: canonical::ItemId,
    pub parent_id: Option<canonical::ItemId>,
    pub body: String,
    pub expected_destination: ExpectedPathObservation,
}

pub enum LocalCheckpoint {
    Checkpointed { commit_oid: git2::Oid },
    NoChange,
    RefreshPending { commit_oid: git2::Oid },
}

pub enum SaveOutcome {
    IdentityRequired {
        context: ItemContext,
    },
    Saved {
        context: ItemContext,
        checkpoint: LocalCheckpoint,
    },
    IndexPending {
        context: ItemContext,
        checkpoint: LocalCheckpoint,
    },
}

pub(crate) enum LocalCommentCheckpointOutcome {
    IdentityRequired {
        context: ItemContext,
    },
    Saved {
        context: ItemContext,
        checkpoint: LocalCheckpoint,
        binding: recovery::CommentBinding,
    },
    IndexPending {
        context: ItemContext,
        checkpoint: LocalCheckpoint,
        binding: recovery::CommentBinding,
    },
}

#[derive(Debug, PartialEq)]
pub struct RepositoryInspection {
    pub root: PathBuf,
    pub head_branch: Option<String>,
    pub local_branches: Vec<String>,
    pub configuration: ConfigurationInspection,
    pub identity: IdentityInspection,
    pub remotes: Vec<RemoteInfo>,
}

#[derive(Debug, PartialEq)]
pub enum ConfigurationInspection {
    Missing,
    Valid(canonical::RepositoryConfig),
    Invalid(canonical::ValidationProblem),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdentityInspection {
    Available,
    Required,
}

#[derive(Debug, PartialEq, Eq)]
pub struct RemoteInfo {
    pub name: String,
    pub fetch_url: String,
    pub push_url: String,
    pub publication_eligible: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum EnableRepositoryOutcome {
    Enabled { commit_oid: git2::Oid },
    AlreadyEnabled,
    IdentityRequired,
    IndexPending(IndexPending<git2::Oid>),
    RegistrationPending { commit_oid: git2::Oid },
}

#[derive(Debug, PartialEq, Eq)]
pub enum RemoteOutcome {
    Changed,
    NoChange,
    IndexPending { authoritative: RemoteChange },
}

#[derive(Debug, PartialEq, Eq)]
pub enum RemoteChange {
    Changed,
    NoChange,
}

#[derive(Debug, PartialEq, Eq)]
pub enum PublicationRemoteOutcome {
    Changed { commit_oid: git2::Oid },
    NoChange,
    RegistrationPending { commit_oid: git2::Oid },
    IndexPending { commit_oid: Option<git2::Oid> },
}

#[derive(Debug, PartialEq, Eq)]
pub enum RemoveRegistrationOutcome {
    Removed,
    NotRegistered,
}

#[derive(Debug, PartialEq, Eq)]
pub struct RepositorySnapshot {
    pub root: PathBuf,
    pub configuration: SnapshotConfiguration,
    /// Whether the index is behind the repository: it is marked behind as a
    /// whole, or some context is dirty or owed an indexing by a pending row.
    pub refresh_required: bool,
    pub contexts: Vec<DiscoveredContext>,
    pub items: Vec<DiscoveredItem>,
    pub problems: Vec<DiscoveryProblem>,
    pub remote: RemoteSnapshot,
}

#[derive(Debug, PartialEq, Eq)]
pub enum SnapshotConfiguration {
    Valid {
        primary_branch: String,
        publication_remote: Option<String>,
    },
    Invalid {
        code: canonical::ValidationCode,
        guidance: String,
    },
    Missing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiscoveryContextKind {
    Primary,
    Unverified,
    Active,
    /// An item worktree whose observation is not a valid item context. It
    /// is stored as a context of its own, with its problems, and is never
    /// an `Active` one.
    Invalid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiscoveryActivitySource {
    GitCommit,
    UncommittedFilesystem,
}

#[derive(Debug, PartialEq, Eq)]
pub struct DiscoveredContext {
    pub kind: DiscoveryContextKind,
    pub branch: Option<String>,
    pub worktree: PathBuf,
    pub item_id: Option<canonical::ItemId>,
    pub head_oid: Option<git2::Oid>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct DiscoveredItem {
    pub context: PathBuf,
    pub id: canonical::ItemId,
    pub kind: AuthoringKind,
    pub path: PathBuf,
    pub title: String,
    pub ticket_type: Option<String>,
    pub status: Option<String>,
    pub project: Option<String>,
    pub team: Option<String>,
    pub closed_at: Option<OffsetDateTime>,
    pub activity_at: OffsetDateTime,
    pub activity_source: DiscoveryActivitySource,
    pub comments: Vec<DiscoveredCommentThread>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct DiscoveredCommentThread {
    pub id: canonical::ItemId,
    pub path: PathBuf,
    pub created_at: OffsetDateTime,
    pub replies: Vec<DiscoveredCommentThread>,
}

impl Drop for DiscoveredCommentThread {
    /// Drops the replies without recursion, however long a chain of them
    /// is: the drop glue would use a stack frame for each level.
    fn drop(&mut self) {
        let mut pending = std::mem::take(&mut self.replies);
        while let Some(mut thread) = pending.pop() {
            pending.append(&mut thread.replies);
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct DiscoveryProblem {
    pub context: Option<PathBuf>,
    pub path: Option<PathBuf>,
    pub code: String,
    pub guidance: String,
    pub observed_at: OffsetDateTime,
}

#[derive(Debug, PartialEq, Eq)]
pub enum RefreshOutcome {
    IndexPending {
        root: PathBuf,
    },
    Refreshed {
        snapshot: RepositorySnapshot,
    },
    RetryRequired {
        root: PathBuf,
        context: Option<PathBuf>,
    },
}

#[doc(hidden)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegistryConnectionPhase {
    BeforeWal,
    AfterWal,
}
/// The status a process ends with at a failure point it was opened to
/// exit at.
#[doc(hidden)]
pub const FAILURE_POINT_EXIT_STATUS: i32 = 86;

#[doc(hidden)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailurePoint {
    LocalSyncAfterIntent,
    LocalSyncBeforeExecuteLease,
    LocalSyncAfterCandidate,
    LocalSyncBeforeObjectImport,
    LocalSyncAfterObjectImport,
    LocalSyncAfterCheckout,
    LocalSyncAfterRef,
    LocalSyncBeforeIndex,
    LocalSyncAfterIndex,
    LocalSyncDuringCheckout,
    LocalSyncBeforeCheckoutBackend,
    LocalSyncAfterCheckoutBackend,
    LocalSyncInsideRefWindow,
    LocalSyncAfterResolutionPath,
    LocalSyncAfterResolutionWriteBeforeObservation,
    LocalSyncBeforeCancellationAcknowledgement,
    LocalSyncAfterCancellationAcknowledgement,
    LocalSyncBeforeSideRead,
    AfterConfirmed,
    AfterContextSync,
    BeforeIntegrationRef,
    AfterIntegrationRef,
    AfterPublication,
    BeforeRemoteDeletion,
    // F7 uses AfterRemoteDeletion below, shared with remote configuration.
    DuringWorktreeRemoval,
    BeforeBranchDeletion,
    BeforeCompletion,
    /// Inside F10: Git tracking deletion has committed, SQL completion has not
    /// begun, and the backend ref lock is still held by retirement evidence.
    PromotionAfterTrackingDeletion,
    /// Inside F10/F11: SQL completion committed, before its result is consumed
    /// and before the backend ref lock is released (lost commit-result seam).
    PromotionAfterCompletionCommit,
    /// Ticket closure, inside the integration lease: the `closing` step and
    /// its unreferenced checkpoint commit are recorded, and the context is
    /// untouched.
    ClosureAfterClosingRecorded,
    /// Ticket closure: the checkpoint is checked out in the context worktree
    /// and the context ref has not moved.
    ClosureDuringCheckpointCheckout,
    /// Ticket closure: the context ref is at the checkpoint and nothing has
    /// reached the primary.
    AfterClosureCheckpoint,
    /// A new branch's closure commit is recorded in SQL, unreferenced; its
    /// pending ref is not made.
    NewBranchCommitRecorded,
    /// A new branch's closure commit is held by its pending ref; the old
    /// context is untouched.
    NewBranchCommitHeld,
    AfterCompletion,
    RefreshFailure,
    PollBeforeTarget,
    /// Inside the owned observation batch transaction, after advertisement and
    /// capture writes and the old disposition DELETE, before the first INSERT.
    PollBeforeDispositionInsert,
    /// Inside the owned local-target transaction, after Git effects and target
    /// capture, immediately before its disposition UPDATE. Refresh debt is durable.
    PollBeforeDispositionWrite,
    PollBeforeDiscovery,
    PollAfterCompletion,
    PollAfterMaterializationIntent,
    PollAfterMaterializationBranch,
    PollAfterFailedMaterializationWorktree,
    PollAfterMaterializationWorktree,
    CommentAfterLocalHandoff,
    CommentAfterDestinationPrepared,
    CommentAfterCheckpointIntent,
    GenerationEntropyUnavailable,
    GenerationAfterReservation,
    GenerationAfterExclusiveCreate,
    GenerationAfterPrivateWrite,
    GenerationAfterPublicWrite,
    GenerationBeforeFinalTransaction,
    GenerationAfterFinalTransaction,
    DeletionAfterIntent,
    DeletionAfterPrivateUnlink,
    DeletionAfterPrivatePhase,
    DeletionAfterPublicUnlink,
    DeletionAfterFilesPhase,
    DeletionBeforeFinalTransaction,
    DeletionAfterFinalTransaction,
    BeforeRepositoryInitialization,
    AfterRepositoryInitialization,
    BeforeConfigurationWrite,
    BeforeInitializationCommit,
    /// Enablement, after its initialization commit is made and before the
    /// supplied identity is installed in Git's configuration.
    BeforeEnablementIdentityInstall,
    /// Enablement, after its initialization commit is made and before
    /// the step that records it: the call ends there with the commit on
    /// the branch and the row holding the step before it.
    AfterInitializationCommit,
    BeforePublicationConfigurationCommit,
    /// `set_publication_remote`, after the commit and the step that records
    /// it, before the Git index is brought up to it.
    AfterPublicationConfigurationCommit,
    /// A definition write, after its intent is journalled and before it
    /// has made anything in the repository.
    AfterDefinitionIntent,
    /// A definition write, after its commit and before its approval.
    AfterDefinitionCommit,
    /// A definition write, after its approval and before the step that
    /// records the write committed.
    AfterDefinitionApproval,
    /// A definition write, after the step that records it committed and
    /// before its index entry and file are brought up to the commit.
    AfterDefinitionCommitted,
    BeforeContextBranchCreation,
    AfterContextBranchBeforeWorktreeGitFailure,
    BeforeWorktreeCreation,
    BeforeItemWrite,
    AfterOwnedWriteBeforeLifecyclePersistence,
    BeforeCheckpointCommit,
    BeforeRegistryWrite,
    BeforeRegistrationRemovalTransaction,
    AfterRemoteMutation,
    /// `remove_remote`, after the remote is deleted and before the step
    /// that records it: the call ends there with the remote gone and its
    /// row pending with no step.
    AfterRemoteDeletion,
    AfterContextObservation,
    BeforeIndexTransactionCommit,
    /// A write's hand-off, after its commit and after the row records that
    /// the hand-off is owed (`authoritative_observed`), before the index
    /// step claims the row. The call ends there with the commit made, its
    /// context marked dirty, and its row owing only the hand-off.
    AfterCheckpointBeforeIndexStep,
    AfterIndexClaim,
    BeforeCorruptCacheReplacement,
    ResolutionAfterPathWrite,
    ResolutionAfterCandidatePrepared,
    ResolutionAfterRefTransition,
    ResolutionAfterCheckpointObservation,
    ResolutionBeforeMetadataRetirement,
    ResolutionAfterIndexLockRetirement,
    ResolutionAfterMetadataCleanup,
    /// The mutation boundary, after a request is accepted or entered again
    /// and before its domain call: the call ends there as a process that
    /// died would leave it, with its record untouched.
    BeforeRequestDomainCall,
    /// The mutation boundary, after the domain call and before the record
    /// is settled: the result is discarded and the record left as it was.
    BeforeRequestSettlement,
    /// The mutation boundary, in the transaction that accepts a request
    /// with its confirmation: after the confirmation is marked as accepted
    /// and before the request's record is written. The transaction fails
    /// there, so neither is written.
    AfterConfirmationAcceptance,
    /// The mutation boundary, where a running request reads whether it
    /// was asked to stop: the read fails there, as the index being held
    /// or unreadable for a moment would have it fail.
    BeforeRequestCancellationRead,
    /// A synchronization, where it records on its own operation a
    /// cancellation its observer asked for: the write fails there, and
    /// nothing is recorded.
    BeforeSynchronizationCancellation,
    /// The mutation boundary, where a call writes what it settles its
    /// request's record with, a finished result or a deletion: the write
    /// fails there, and the record is left as it was.
    BeforeRequestSettlementWrite,
    /// The mutation boundary, where a ticket write reads whether the
    /// relationships it asks for are allowed: the read fails there, as
    /// the index being held or unreadable for a moment would have it
    /// fail.
    BeforeRequestRelationshipCheck,
    /// A change to the key registry made under an operation, before its
    /// transaction is begun: the call fails there, as the index being
    /// held by another writer past the wait would have it fail. Nothing
    /// is compared, changed or recorded.
    BeforeKeyRegistryChange,
    /// `set_local_identity`, after the name is set in what it will
    /// write and before the email is: the call fails there, with the
    /// repository's configuration file never touched.
    AfterLocalIdentityName,
    /// `create_folder`, after its directories are made and before the
    /// index is told of them: the call fails there, with the
    /// directories on disk and no refresh begun.
    AfterFolderCreation,
    /// `create_folder`, where it closes the row of a refresh that did
    /// not complete: the write fails there, as the index being held
    /// past the wait would have it fail, and the row is left as the
    /// refresh left it.
    BeforeFolderRefreshClose,
    /// `release_context`, once the checks before anything is touched
    /// have passed, and before the branch is deleted. When the context
    /// had a worktree, the worktree is removed and its step recorded, so
    /// the call ends with the worktree gone, the branch there and the row
    /// pending. When the context was a branch alone, nothing was removed
    /// and no step was recorded, so the new row is discarded.
    BeforeContextBranchRelease,
    /// `release_context`, after the context's branch is deleted and its
    /// step recorded, and before the index is told: the call ends there
    /// with the context gone and no refresh begun.
    AfterContextBranchRelease,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum RepositoryOperation {
    OpenRegistry,
    RegisterSharedKey,
    SelectSharedKey,
    ClearSharedKeySelection,
    UnregisterSharedKey,
    ListSharedKeys,
    PreflightGeneratedKeyDeletion,
    Inspect,
    CreateAndEnable,
    Enable,
    RemoveRegistration,
    /// `repo setup-cancel`: the cancel's own row, recorded at
    /// `setup_cancel_recorded`.
    CancelSetup,
    ListRemotes,
    AddRemote,
    RemoveRemote,
    SetPublicationRemote,
    PrepareContext,
    ReleaseContext,
    RetireContext,
    SaveDocument,
    SaveTicket,
    SubmitComment,
    RefreshRepository,
    RebuildRepository,
    RepositorySnapshot,
    Read,
    AbandonOperation,
    SetLocalIdentity,
    CreateFolder,
    RepairItem,
    ContextSyncLocal,
    /// `agent add`, `agent save`, `queue add` and `queue save`: one
    /// definition file committed to the primary.
    WriteDefinition,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum RepositoryErrorKind {
    InvalidSharedKeyMetadata,
    InvalidSharedKeySourcePath,
    SharedKeyRegistryUnavailable,
    SharedKeyMaterialPending,
    InvalidPath,
    InaccessibleRepository,
    NotRepository,
    BareRepository,
    DetachedHead,
    WrongCheckedOutBranch,
    DirtyWorktree,
    ConflictedWorktree,
    InvalidConfiguration,
    InvalidPublicationRemote,
    UnavailablePublicationRemote,
    SelectedRemoteRemoval,
    RemoteNameConflict,
    RegistryRefreshPending,
    RepositoryNotRegistered,
    IndexUnavailable,
    RepositoryBusy,
    OperationMismatch,
    /// The operation ID names an operation that was abandoned: it is
    /// neither replayed nor begun again.
    OperationAbandoned,
    RecoveryRequired,
    ExternalChange,
    DirtyConfigurationPath,
    InvalidIdentity,
    RepositoryNotEnabled,
    MissingAuthoringTarget,
    OccupiedItemPath,
    MismatchedAuthoringContext,
    /// A repair was asked of a path, or of a file, that `repair_item`
    /// does not repair: a path that is no canonical place of the item's
    /// kind, a file that is a conforming item already, one whose kind is
    /// another's, or one that holds a valid ID the corrected source does
    /// not keep.
    NotRepairable,
    /// The ID a repair would give its item is held by another item, or
    /// the file is one of several that hold one ID.
    AmbiguousIdentity,
    /// The corrected source of a repair is not a conforming item of its
    /// path, or changes a ticket's closure fields.
    InvalidItemSource,
    /// A new write to a ticket that its primary or context branch tip
    /// holds with closure fields (C5).
    TicketClosed,
    /// A definition write named a file, a queue or a workflow that is not
    /// there.
    PathNotFound,
    RollbackIncomplete,
    Io,
    Sqlite,
    Git,
    InjectedFailure,
    /// An enable asked for a publication setting other than the one the
    /// registration already holds.
    PublicationSettingDiffers,
    /// A definition write in a repository that works by pull requests: the
    /// configuration committed on the primary says so. Last, so that every
    /// cast of the kinds to numbers keeps its values.
    PullRequestMode,
}

#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeaseKind {
    Repository,
    Bootstrap,
    CacheRead,
    CacheWrite,
}

impl LeaseKind {
    #[doc(hidden)]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "repository" => Some(Self::Repository),
            "bootstrap" => Some(Self::Bootstrap),
            "cache-read" => Some(Self::CacheRead),
            "cache-write" => Some(Self::CacheWrite),
            _ => None,
        }
    }

    #[doc(hidden)]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Repository => "repository",
            Self::Bootstrap => "bootstrap",
            Self::CacheRead => "cache-read",
            Self::CacheWrite => "cache-write",
        }
    }
}

#[doc(hidden)]
pub struct LeaseHolderForTesting(LeaseGuardForTesting);

#[allow(dead_code)]
enum LeaseGuardForTesting {
    Repository(RepositoryLease),
    Bootstrap(BootstrapLease),
    CacheRead(CacheReadGuard),
    CacheWrite(CacheWriteGuard),
}

impl Drop for LeaseHolderForTesting {
    fn drop(&mut self) {
        match &self.0 {
            LeaseGuardForTesting::Repository(_)
            | LeaseGuardForTesting::Bootstrap(_)
            | LeaseGuardForTesting::CacheRead(_)
            | LeaseGuardForTesting::CacheWrite(_) => {}
        }
    }
}

#[derive(Debug)]
pub struct RepositoryError {
    pub root: Option<PathBuf>,
    pub operation: RepositoryOperation,
    pub kind: RepositoryErrorKind,
    message: String,
    source: Option<Box<dyn std::error::Error + Send + Sync + 'static>>,
    external_change: Option<Box<ExternalChangeDiagnostic>>,
    /// The operation whose row the call was refused for, when that is
    /// why it was refused: see `Blocker`.
    blocker: Option<Box<Blocker>>,
    /// Which lock held the call back, when it was refused `busy` for a lock
    /// that records no holder and no operation's row was to be named: see
    /// `BusyReason`.
    busy_reason: Option<BusyReason>,
}

impl RepositoryError {
    fn io(operation: RepositoryOperation, root: Option<PathBuf>, error: std::io::Error) -> Self {
        Self::with_source(operation, root, RepositoryErrorKind::Io, error)
    }

    fn sqlite(error: rusqlite::Error) -> Self {
        Self::with_source(
            RepositoryOperation::OpenRegistry,
            None,
            RepositoryErrorKind::Sqlite,
            error,
        )
    }

    fn git(operation: RepositoryOperation, root: Option<PathBuf>, error: git2::Error) -> Self {
        Self::with_source(operation, root, RepositoryErrorKind::Git, error)
    }

    fn new(
        operation: RepositoryOperation,
        root: Option<PathBuf>,
        kind: RepositoryErrorKind,
        error: impl fmt::Display,
    ) -> Self {
        Self {
            root,
            operation,
            kind,
            message: error.to_string(),
            source: None,
            external_change: None,
            blocker: None,
            busy_reason: None,
        }
    }

    fn with_source(
        operation: RepositoryOperation,
        root: Option<PathBuf>,
        kind: RepositoryErrorKind,
        error: impl std::error::Error + Send + Sync + 'static,
    ) -> Self {
        Self {
            root,
            operation,
            kind,
            message: error.to_string(),
            source: Some(Box::new(error)),
            external_change: None,
            blocker: None,
            busy_reason: None,
        }
    }

    fn for_operation(mut self, operation: RepositoryOperation, root: &Path) -> Self {
        self.operation = operation;
        self.root = Some(root.to_owned());
        self
    }

    fn external_change_error(diagnostic: ExternalChangeDiagnostic) -> Self {
        Self {
            root: Some(diagnostic.root.clone()),
            operation: diagnostic.operation,
            kind: RepositoryErrorKind::ExternalChange,
            message: "an owned path changed after it was observed".to_owned(),
            source: None,
            external_change: Some(Box::new(diagnostic)),
            blocker: None,
            busy_reason: None,
        }
    }

    /// What the error says went wrong, without the operation and kind that
    /// `Display` adds.
    pub(crate) fn message(&self) -> &str {
        &self.message
    }

    pub fn external_change(&self) -> Option<&ExternalChangeDiagnostic> {
        self.external_change.as_deref()
    }

    /// The operation whose unfinished row the call was refused for, when
    /// another operation's row is why it was refused.
    pub fn blocker(&self) -> Option<&Blocker> {
        self.blocker.as_deref()
    }

    /// The lock that held the call back, when it was refused `busy` and no
    /// operation is named for it.
    pub fn busy_reason(&self) -> Option<BusyReason> {
        self.busy_reason
    }

    /// The same error, saying `reason` is the lock that was in the way.
    pub(crate) fn with_busy_reason(mut self, reason: BusyReason) -> Self {
        self.busy_reason = Some(reason);
        self
    }

    /// The same error, naming `blocker` as what it was refused for.
    pub(crate) fn with_blocker(mut self, blocker: Option<Blocker>) -> Self {
        self.blocker = blocker.map(Box::new);
        self
    }
}

impl fmt::Display for RepositoryError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "repository operation {:?} failed ({:?}): {}",
            self.operation, self.kind, self.message
        )
    }
}

impl std::error::Error for RepositoryError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.source
            .as_deref()
            .map(|source| source as &(dyn std::error::Error + 'static))
    }
}

struct CheckpointSpec<'a> {
    operation: RepositoryOperation,
    subject: &'a str,
    added_paths: &'a [&'a Path],
    removed_source: Option<&'a Path>,
}

impl RepositoryService {
    pub fn open_default() -> Result<Self, RepositoryError> {
        Self::open_at(&default_data_directory()?)
    }

    pub fn open_at(data_directory: &Path) -> Result<Self, RepositoryError> {
        Self::open_at_with_registry_observer(data_directory, |_| {})
    }

    #[doc(hidden)]
    pub fn hold_lease_for_testing(
        root: &Path,
        data_directory: &Path,
        kind: LeaseKind,
    ) -> Result<LeaseHolderForTesting, RepositoryError> {
        let operation = RepositoryOperation::Inspect;
        let root = if kind == LeaseKind::Bootstrap {
            let parent = root.parent().ok_or_else(|| {
                RepositoryError::new(
                    operation,
                    Some(root.to_owned()),
                    RepositoryErrorKind::InvalidPath,
                    "the bootstrap target has no parent directory",
                )
            })?;
            let name = root.file_name().ok_or_else(|| {
                RepositoryError::new(
                    operation,
                    Some(root.to_owned()),
                    RepositoryErrorKind::InvalidPath,
                    "the bootstrap target must name a directory",
                )
            })?;
            std::fs::canonicalize(parent)
                .map_err(|error| RepositoryError::io(operation, Some(root.to_owned()), error))?
                .join(name)
        } else {
            std::fs::canonicalize(root)
                .map_err(|error| RepositoryError::io(operation, Some(root.to_owned()), error))?
        };
        let guard = match kind {
            LeaseKind::Repository => {
                let repository = Repository::discover(&root)
                    .map_err(|error| RepositoryError::git(operation, Some(root.clone()), error))?;
                LeaseGuardForTesting::Repository(repository_lease(&repository, &root, operation)?)
            }
            LeaseKind::Bootstrap => {
                LeaseGuardForTesting::Bootstrap(bootstrap_lease(data_directory, &root, operation)?)
            }
            LeaseKind::CacheRead => LeaseGuardForTesting::CacheRead(cache_read_guard(
                &data_directory.join(REGISTRY_FILE),
                &root,
                operation,
            )?),
            LeaseKind::CacheWrite => LeaseGuardForTesting::CacheWrite(cache_write_guard(
                &data_directory.join(REGISTRY_FILE),
                &root,
                operation,
            )?),
        };
        Ok(LeaseHolderForTesting(guard))
    }

    pub fn refresh_repository(
        &self,
        request: RefreshRepositoryRequest,
    ) -> Result<RefreshOutcome, RepositoryError> {
        self.refresh_repository_target(request, "", true)
    }

    /// The one index step of an exit of a promotion or a closure (Task 22):
    /// `contexts`, the ones it and its children changed, are indexed and no
    /// other, and nothing of the whole repository is observed. It runs under
    /// a refresh row of its own, a fresh ID's, as the refresh it replaces
    /// did: its target is none, so the row keeps the whole repository's scope
    /// in the way of other calls (Owner question 2), and it records no
    /// author, so whoever closed or promoted is kept by the index alone
    /// (Cycle 10). The row is recorded as owing `contexts` before it is
    /// claimed, as folder create's is (`refresh_contexts`), so its resume
    /// indexes them alone too. A context in it that is gone counts as
    /// indexed, and its rows are deleted.
    ///
    /// A step that does not complete has its row closed, as folder create
    /// closes its own (`close_pending_refresh`): nothing else would take it
    /// up under its fresh ID, and in the whole repository's way it would
    /// refuse every refresh, poll and write, and the next exit's step. What
    /// it owed stays marked, and the next refresh, under any ID, indexes it.
    /// A lifecycle's child taken up under its own ID runs the same step
    /// (`index_lifecycle_child`).
    fn index_lifecycle_exit(&self, root: &Path, contexts: &[ContextKey]) -> LifecycleIndexStep {
        let operation_id = OperationId::new();
        if matches!(
            self.index_lifecycle_exit_under(root, operation_id, contexts),
            Ok(RefreshOutcome::Refreshed { .. })
        ) {
            return LifecycleIndexStep::Indexed;
        }
        match self.close_pending_refresh(root, operation_id, RepositoryOperation::RefreshRepository)
        {
            // The step's own commit landed before it failed.
            Ok(ClosedRefresh::Completed) => LifecycleIndexStep::Indexed,
            Ok(ClosedRefresh::NothingPending) => LifecycleIndexStep::Pending,
            Ok(ClosedRefresh::AtWork) | Err(_) => LifecycleIndexStep::PendingUnderOperation,
        }
    }

    /// `index_lifecycle_exit`, under the fresh ID `operation_id` its caller
    /// chose, so that it can close the row the step leaves pending
    /// (`close_pending_refresh`).
    fn index_lifecycle_exit_under(
        &self,
        root: &Path,
        operation_id: OperationId,
        contexts: &[ContextKey],
    ) -> Result<RefreshOutcome, RepositoryError> {
        self.refresh_repository_as(
            RefreshRepositoryRequest {
                root: root.to_owned(),
                operation_id,
            },
            "",
            false,
            RefreshScope::Owing(contexts),
        )
    }

    /// Closes the row a refresh under `operation_id` left pending, unless a
    /// call is at work under it: what a call that indexes under a fresh ID
    /// of its own, which nothing else would take up, does once its step did
    /// not complete (folder create, a lifecycle's child taken up under its
    /// own ID). The row is closed as that of a call that left nothing
    /// behind; what it owed stays marked, and the next refresh, under any
    /// ID, brings the index up to date.
    fn close_pending_refresh(
        &self,
        root: &Path,
        operation_id: OperationId,
        operation: RepositoryOperation,
    ) -> Result<ClosedRefresh, RepositoryError> {
        let _cache_guard = cache_write_guard(&self.registry_path, root, operation)?;
        let root_path = registry_root_key(root, operation)?;
        let mut connection = open_registry(&self.registry_path, &mut |_| {})
            .map_err(|error| error.for_operation(operation, root))?;
        let sqlite = |error| RepositoryError::sqlite(error).for_operation(operation, root);
        let transaction = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(sqlite)?;
        let row = recovery::local_row(&transaction, root_path, operation_id).map_err(sqlite)?;
        let closed = match row {
            None => ClosedRefresh::NothingPending,
            Some(row) => match row.standing() {
                recovery::LocalStanding::Completed => ClosedRefresh::Completed,
                recovery::LocalStanding::Rejected | recovery::LocalStanding::Abandoned => {
                    ClosedRefresh::NothingPending
                }
                // An index owner whose heartbeat is fresh is at work,
                // with no lease held: another call of the same request.
                // Its row is not closed under it.
                recovery::LocalStanding::Pending
                    if row.has_live_heartbeat(bridges::abandon::stale_heartbeat()) =>
                {
                    ClosedRefresh::AtWork
                }
                recovery::LocalStanding::Pending => {
                    recovery::discard_operation(&transaction, row.id)
                        .map_err(|error| error.for_operation(operation, root))?;
                    ClosedRefresh::NothingPending
                }
            },
        };
        transaction.commit().map_err(sqlite)?;
        Ok(closed)
    }

    /// The index hand-off a local row owes, which `operation resume` runs
    /// under the row's own ID. A row that records the contexts it owes has
    /// those contexts indexed and nothing else. A context that is gone
    /// counts as indexed, and its rows are deleted. A row that records none
    /// (an older build's) gets a refresh of the whole repository, as before.
    pub(crate) fn resume_hand_off(
        &self,
        request: RefreshRepositoryRequest,
    ) -> Result<RefreshOutcome, RepositoryError> {
        self.refresh_repository_as(request, "", true, RefreshScope::Recorded)
    }

    /// The index step of a write whose only change is to `contexts`, under
    /// a refresh row of its own: the row is recorded as owing them before it
    /// is claimed, and they alone are indexed. Folder create's, for the
    /// primary.
    fn refresh_contexts(
        &self,
        request: RefreshRepositoryRequest,
        contexts: &[ContextKey],
    ) -> Result<RefreshOutcome, RepositoryError> {
        self.refresh_repository_as(request, "", true, RefreshScope::Owing(contexts))
    }

    // Only synchronization's validated local-only identity may use a nonempty
    // refresh matcher. Ordinary public refresh requests retain their contract.
    fn refresh_repository_target(
        &self,
        request: RefreshRepositoryRequest,
        target: &str,
        authored: bool,
    ) -> Result<RefreshOutcome, RepositoryError> {
        self.refresh_repository_as(request, target, authored, RefreshScope::Whole)
    }

    /// `refresh_repository_target`, indexing what `scope` says once the row
    /// is claimed. Unless it is `Whole`, a row that records the contexts it
    /// owes is indexed by those contexts alone (see `resume_hand_off`), and
    /// a retirement's row by the deletion of its context's rows (see
    /// `index_retirement_claimed`). A row that records none is a refresh of
    /// the whole repository.
    fn refresh_repository_as(
        &self,
        request: RefreshRepositoryRequest,
        target: &str,
        authored: bool,
        scope: RefreshScope<'_>,
    ) -> Result<RefreshOutcome, RepositoryError> {
        let root = &request.root;
        let operation = RepositoryOperation::RefreshRepository;
        self.require_index_available(operation, Some(root))?;
        let (repository, root) =
            canonical_repository_root(root, operation).inspect_err(|error| {
                if matches!(
                    error.kind,
                    RepositoryErrorKind::InvalidPath
                        | RepositoryErrorKind::NotRepository
                        | RepositoryErrorKind::InaccessibleRepository
                ) {
                    self.record_inaccessible(root);
                }
            })?;
        let owing = match scope {
            RefreshScope::Owing(contexts) => Some(contexts),
            RefreshScope::Whole | RefreshScope::Recorded => None,
        };
        let (repository_id, claimed) = {
            let _repository_lease = repository_lease(&repository, &root, operation)?;
            let repository_id = registered_repository_id(&self.registry_path, &root, operation)?;
            let Some(claimed) =
                self.claim_refresh_indexing(&root, request.operation_id, target, authored, owing)?
            else {
                return Ok(RefreshOutcome::IndexPending { root });
            };
            (repository_id, claimed)
        };
        let owner = claimed.owner;
        let owed = claimed
            .owed
            .filter(|_| !matches!(scope, RefreshScope::Whole));
        let heartbeat = IndexOwnerHeartbeat::start(
            self.registry_path.clone(),
            owner.clone(),
            root.clone(),
            self.take_index_owner_heartbeat_hook(),
        );
        if self.should_inject(FailurePoint::AfterIndexClaim, operation, &root)? {
            return Err(RepositoryError::new(
                operation,
                Some(root),
                RepositoryErrorKind::InjectedFailure,
                "the index owner stopped before observation",
            ));
        }
        self.run_refresh_claim_hook();
        let result = match owed {
            Some(contexts) if claimed.retirement => {
                self.index_retirement_claimed(&root, repository_id, owner.clone(), &contexts)
            }
            Some(contexts) => self
                .index_claimed_contexts(&repository, &root, repository_id, owner.clone(), &contexts)
                .and_then(|outcome| match outcome {
                    IndexOutcome::Current => Ok(RefreshOutcome::Refreshed {
                        snapshot: self.repository_snapshot(&root)?,
                    }),
                    IndexOutcome::LeftDirty => Ok(RefreshOutcome::RetryRequired {
                        root: root.clone(),
                        context: None,
                    }),
                }),
            None => self.refresh_repository_claimed(
                &repository,
                root.clone(),
                repository_id,
                owner.clone(),
            ),
        };
        drop(heartbeat);
        if result
            .as_ref()
            .is_err_and(|error| error.kind == RepositoryErrorKind::RecoveryRequired)
        {
            return Ok(RefreshOutcome::IndexPending { root });
        }
        if result.is_err() {
            let _ = set_refresh_operation(&self.registry_path, owner, "failed", None, &root);
        }
        result
    }

    /// Stores a registration whose root a refresh could not open as
    /// `inaccessible`; the next refresh that opens it stores `accessible`
    /// again. Reads never probe, so this is where the value is observed.
    /// Best effort: the refresh's own error is the answer, and a root that
    /// is not registered, or an index that cannot be written, changes
    /// nothing. A root that is gone is looked up as given, since it cannot
    /// be canonicalized.
    fn record_inaccessible(&self, root: &Path) {
        let operation = RepositoryOperation::RefreshRepository;
        let canonical = std::fs::canonicalize(root).ok();
        let Some(key) = canonical.as_deref().unwrap_or(root).to_str() else {
            return;
        };
        let Ok(_cache_guard) = cache_write_guard(&self.registry_path, root, operation) else {
            return;
        };
        let Ok(connection) = open_registry(&self.registry_path, &mut |_| {}) else {
            return;
        };
        let _ = connection.execute(
            "UPDATE repositories SET accessibility = 'inaccessible'
              WHERE root_path = ?1 AND accessibility != 'inaccessible'",
            [key],
        );
    }

    /// A refresh of the whole repository under `owner`'s claim of its row
    /// (`refresh_repository_indexed`), answered as a refresh is: once the
    /// index holds the repository, with a snapshot of it.
    fn refresh_repository_claimed(
        &self,
        repository: &Repository,
        root: PathBuf,
        repository_id: i64,
        owner: IndexOwner,
    ) -> Result<RefreshOutcome, RepositoryError> {
        match self.refresh_repository_indexed(repository, root.clone(), repository_id, owner)? {
            WholeRefresh::Current => Ok(RefreshOutcome::Refreshed {
                snapshot: self.repository_snapshot(&root)?,
            }),
            WholeRefresh::LeftDirty(context) => Ok(RefreshOutcome::RetryRequired {
                root,
                context: Some(context),
            }),
        }
    }

    /// A refresh of the whole repository under `owner`'s claim of its row,
    /// with no snapshot of the index read for an answer: what a write's
    /// hand-off runs, which asks only whether the index now holds the
    /// repository.
    fn refresh_repository_indexed(
        &self,
        repository: &Repository,
        root: PathBuf,
        repository_id: i64,
        owner: IndexOwner,
    ) -> Result<WholeRefresh, RepositoryError> {
        self.claimed_with_reclaim(&root, owner, |owner| {
            self.refresh_repository_observed(repository, root.clone(), repository_id, owner)
        })
    }

    /// One pass of an index step, `pass`, under `owner`'s claim of the row.
    /// When a promotion fenced the claim meanwhile (`index_invalidated`), it
    /// runs once more under a fresh epoch of the same row.
    fn claimed_with_reclaim<T>(
        &self,
        root: &Path,
        owner: IndexOwner,
        pass: impl Fn(IndexOwner) -> Result<T, RepositoryError>,
    ) -> Result<T, RepositoryError> {
        let root = root.to_owned();
        let first = pass(owner.clone());
        if !first
            .as_ref()
            .is_err_and(|e| e.kind == RepositoryErrorKind::RecoveryRequired)
        {
            return first;
        }
        let operation = RepositoryOperation::RefreshRepository;
        let reclaimed = {
            let _guard = cache_write_guard(&self.registry_path, &root, operation)?;
            let connection = open_registry(&self.registry_path, &mut |_| {})
                .map_err(|e| e.for_operation(operation, &root))?;
            let key = registry_root_key(&root, operation)?;
            recovery::reclaim_invalidated_indexing(&connection, owner, key)
                .map_err(|e| e.for_operation(operation, &root))?
        };
        let Some(fresh) = reclaimed else {
            return first;
        };
        // One bounded fresh pass under a newly claimed epoch of this SAME
        // record. The original heartbeat cannot touch the new epoch. No scan,
        // prompt or transport is performed while holding the claim guards.
        let heartbeat = IndexOwnerHeartbeat::start(
            self.registry_path.clone(),
            fresh.clone(),
            root.clone(),
            self.take_index_owner_heartbeat_hook(),
        );
        let result = pass(fresh.clone());
        drop(heartbeat);
        if result
            .as_ref()
            .is_err_and(|e| e.kind != RepositoryErrorKind::RepositoryNotRegistered)
        {
            let _ = set_refresh_operation(&self.registry_path, fresh, "failed", None, &root);
        }
        result
    }

    /// One pass of a refresh of the whole repository, under `owner`'s claim
    /// of its row, in two steps.
    ///
    /// Step 1, with no lease held: the contexts are listed, and each one's
    /// basis is checked against the one stored for it, by stat (a hash only
    /// of a file too new for its stat to be trusted). Each that moved, that
    /// is dirty or that a pending row owes, that is new, that has no basis,
    /// or that holds a transient problem is observed. The others are current
    /// and are not read: the primary is observed only when it moved.
    ///
    /// Step 2, under the repository's lease: see `store_refresh`. No
    /// observation runs under the lease.
    ///
    /// A context left dirty makes the answer `RetryRequired`, as a race
    /// does, and the next refresh observes it. A lease another call holds
    /// past its timeout leaves the index as it was: the row fails, and the
    /// answer is `busy`. The test hook `set_observation_hook_for_testing`
    /// runs between the two steps.
    fn refresh_repository_observed(
        &self,
        repository: &Repository,
        root: PathBuf,
        repository_id: i64,
        owner: IndexOwner,
    ) -> Result<WholeRefresh, RepositoryError> {
        let operation = RepositoryOperation::RefreshRepository;
        // Taken before anything is observed: the repository's refreshed
        // time, from which a file changed while it runs reads as changed.
        let observed_from = OffsetDateTime::now_utc().unix_timestamp();
        let stored = StoredContexts::read(&self.registry_path, &root, repository_id)?;
        let mut activity = load_activity_map(&self.registry_path, &root, operation)?;
        let found =
            discovery::observe_listed_contexts(repository, &root, &mut activity, |context| {
                stored.changed(repository, &root, context)
            });
        if let Err(error) =
            self.check_failure(FailurePoint::AfterContextObservation, operation, &root)
        {
            set_refresh_operation(&self.registry_path, owner, "failed", None, &root)?;
            return Err(error);
        }
        self.run_observation_hook(operation, &root)?;
        touch_refresh_index_owner(&self.registry_path, owner.clone(), &root)?;
        self.run_refresh_persist_hook(operation, &root)?;
        let outcome = repository_lease(repository, &root, operation).and_then(|lease| {
            let raced = self.store_refresh(
                repository,
                &root,
                repository_id,
                owner.clone(),
                (&stored, &found),
                observed_from,
            );
            drop(lease);
            raced
        });
        match outcome {
            Ok(Some(context)) => Ok(WholeRefresh::LeftDirty(context)),
            Ok(None) => Ok(WholeRefresh::Current),
            Err(error)
                if matches!(
                    error.kind,
                    RepositoryErrorKind::InjectedFailure | RepositoryErrorKind::RepositoryBusy
                ) =>
            {
                set_refresh_operation(&self.registry_path, owner, "failed", None, &root)?;
                Err(error)
            }
            Err(error) => Err(error),
        }
    }

    /// Step 2 of a refresh of the whole repository, with the repository's
    /// lease held, given what step 1 read of the index (`stored`) and found
    /// of the repository (`found`). It gives the first context left dirty,
    /// by worktree, or `None` once the refresh is complete.
    ///
    /// The contexts are listed again, and each that step 1 observed is
    /// checked again by stat; nothing is read but its few racy files. Then,
    /// in one transaction, for each of them in turn:
    ///
    /// - one whose row another store replaced since step 1, with what is on
    ///   disk now, is left as that store left it, unmarked;
    /// - one that still matches what step 1 observed is stored, its indexed
    ///   time when its observation began;
    /// - any other keeps what was stored for it, marked dirty, as
    ///   `persist_retry_problem` marks it.
    ///
    /// A context that appeared since step 1 was not observed: nothing is
    /// stored for it, and it is left dirty too. The primary is also left
    /// dirty when listing the worktree base meets other problems than it
    /// did. A context no longer listed is stored no more.
    ///
    /// The row counts each context it found current, stored or left as
    /// another store left it. With none left dirty, the rows of the contexts
    /// no longer listed are deleted and the index is current from
    /// `observed_from`, the time step 1 began
    /// (`reconcile_disappeared_contexts`).
    fn store_refresh(
        &self,
        repository: &Repository,
        root: &Path,
        repository_id: i64,
        owner: IndexOwner,
        (stored, found): (&StoredContexts, &discovery::ListedObservation),
        observed_from: i64,
    ) -> Result<Option<PathBuf>, RepositoryError> {
        let operation = RepositoryOperation::RefreshRepository;
        let (listed, listing) = discovery::list_again(repository, root, found.valid);
        let still_listed = |key: &ContextKey| listed.iter().any(|context| context.key == *key);
        let now = StoredContexts::read(&self.registry_path, root, repository_id)?;
        let mut store = Vec::new();
        let mut counted = Vec::new();
        let mut dirty = BTreeSet::new();
        if listing != found.listing {
            dirty.insert(root.to_owned());
        }
        for (context, observation) in &found.observed {
            let worktree = &observation.context.worktree;
            if !still_listed(&context.key) || dirty.contains(worktree) {
                continue;
            }
            if now.landed_since(stored, repository, root, context) {
                counted.push(worktree.clone());
            } else if !observation.left_dirty
                && discovery::basis_holds(
                    repository,
                    root,
                    context,
                    &observation.basis,
                    observation.started_at_ns,
                )
            {
                store.push(observation);
            } else {
                dirty.insert(worktree.clone());
            }
        }
        for context in &listed {
            if found
                .observed
                .iter()
                .any(|(observed, _)| observed.key == context.key)
            {
                continue;
            }
            if found.listed.iter().any(|before| before.key == context.key) {
                counted.push(context.worktree.clone());
            } else {
                dirty.insert(context.worktree.clone());
            }
        }

        let sqlite =
            |error: rusqlite::Error| RepositoryError::sqlite(error).for_operation(operation, root);
        let _cache_guard = cache_read_guard(&self.registry_path, root, operation)?;
        let mut connection = open_registry(&self.registry_path, &mut |_| {})
            .map_err(|error| error.for_operation(operation, root))?;
        let transaction = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(sqlite)?;
        require_index_owner(&transaction, owner.clone(), root)?;
        for observation in store {
            // One row per context, wherever its worktree was stored before.
            if let Some(item_id) = &observation.context.item_id {
                delete_context_rows(
                    &transaction,
                    repository_id,
                    &ContextKey::Item(item_id.clone()),
                )
                .map_err(sqlite)?;
            }
            persist_context_index(&transaction, repository_id, observation)
                .map_err(|error| error.for_operation(operation, root))?;
            counted.push(observation.context.worktree.clone());
        }
        for worktree in &counted {
            if !record_owned_persisted_context(&transaction, owner.clone(), worktree)
                .map_err(|error| error.for_operation(operation, root))?
            {
                return Err(nonowner_error(root));
            }
        }
        self.check_failure(FailurePoint::BeforeIndexTransactionCommit, operation, root)?;
        let raced = dirty.first().cloned();
        match &raced {
            Some(context) => {
                persist_retry_problem(&transaction, repository_id, context, &dirty, owner, root)?;
            }
            None => reconcile_disappeared_contexts(
                &transaction,
                repository_id,
                &listed,
                owner,
                observed_from,
                root,
            )?,
        }
        transaction.commit().map_err(sqlite)?;
        Ok(raced)
    }

    /// Runs the test hook `set_observation_hook_for_testing` set, once:
    /// after an index step has observed and before it stores.
    fn run_observation_hook(
        &self,
        operation: RepositoryOperation,
        root: &Path,
    ) -> Result<(), RepositoryError> {
        if let Some(hook) = self
            .observation_hook
            .lock()
            .map_err(|_| {
                RepositoryError::new(
                    operation,
                    Some(root.to_owned()),
                    RepositoryErrorKind::InjectedFailure,
                    "the test observation hook is unavailable",
                )
            })?
            .take()
        {
            hook();
        }
        Ok(())
    }

    /// Runs the test hook `set_refresh_persist_hook_for_testing` set, once:
    /// before an index step stores.
    fn run_refresh_persist_hook(
        &self,
        operation: RepositoryOperation,
        root: &Path,
    ) -> Result<(), RepositoryError> {
        if let Some(hook) = self
            .refresh_persist_hook
            .lock()
            .map_err(|_| {
                RepositoryError::new(
                    operation,
                    Some(root.to_owned()),
                    RepositoryErrorKind::InjectedFailure,
                    "the test refresh-persist hook is unavailable",
                )
            })?
            .take()
        {
            hook();
        }
        Ok(())
    }

    pub fn rebuild_repository(
        &self,
        request: RebuildRepositoryRequest,
    ) -> Result<RepositorySnapshot, RepositoryError> {
        let root = &request.root;
        let operation = RepositoryOperation::RebuildRepository;
        let (repository, root) = canonical_repository_root(root, operation)?;
        self.replace_corrupt_cache(operation, &root)?;
        let operation_id = {
            let _repository_lease = repository_lease(&repository, &root, operation)?;
            let record_id = begin_operation(
                &self.registry_path,
                &root,
                operation,
                request.operation_id,
                self.clock.now().unix_timestamp(),
            )?
            .id;
            // The row may be one an earlier call left: it is claimed
            // before the lease is let go, so that it shows this call, and
            // this process, at work from then on.
            claim_rebuild_operation(&self.registry_path, record_id, &root)?;
            record_id
        };
        // The repository is observed with no lease held, for as long as
        // reading it takes. The heartbeat is what says, meanwhile, that
        // a call is at work under the row: an abandon of it is busy.
        let heartbeat = IndexOwnerHeartbeat::start_for_rebuild(
            self.registry_path.clone(),
            operation_id,
            root.clone(),
        );
        let result = (|| {
            // As in a refresh: the time before the first observation.
            let observed_from = OffsetDateTime::now_utc().unix_timestamp();
            let mut activity = load_activity_map(&self.registry_path, &root, operation)?;
            let observation = observe_contexts(&repository, &root, &mut activity);
            self.run_observation_hook(operation, &root)?;
            let _repository_lease = repository_lease(&repository, &root, operation)?;
            let after = observe_contexts(&repository, &root, &mut activity);
            set_rebuild_operation(&self.registry_path, operation_id, "observed", &root)?;
            let changed = changed_contexts(&observation, &after);
            if !changed.is_empty() {
                persist_rebuild_retry(&self.registry_path, operation_id, &root, &changed)?;
                return read_repository_snapshot_from_registry(&self.registry_path, &root);
            }
            self.check_failure(FailurePoint::BeforeIndexTransactionCommit, operation, &root)?;
            persist_rebuild_observation(
                &self.registry_path,
                operation_id,
                &root,
                &observation,
                observed_from,
            )?;
            set_rebuild_operation(&self.registry_path, operation_id, "completed", &root)?;
            read_repository_snapshot_from_registry(&self.registry_path, &root)
        })();
        // This call is no longer at work under the row. Where it leaves
        // the row pending, the row says so at once, and does not go on
        // showing a call at work for as long as a heartbeat stays fresh.
        drop(heartbeat);
        let result = match result {
            Ok(snapshot) => Ok(snapshot),
            Err(error) => self
                .run_corrupt_cache_hook(&self.rebuild_error_hook, operation, &root)
                .and_then(|()| {
                    let _ =
                        set_rebuild_operation(&self.registry_path, operation_id, "error", &root);
                    Err(error)
                }),
        };
        // After the last thing this call records on the row.
        let _ = rest_rebuild_operation(&self.registry_path, operation_id, &root);
        result
    }

    /// The first step of a rebuild: an index that is not a usable
    /// database is set aside and an empty one put in its place.
    fn replace_corrupt_cache(
        &self,
        operation: RepositoryOperation,
        root: &Path,
    ) -> Result<(), RepositoryError> {
        if self.requires_corrupt_cache_replacement()? {
            self.run_corrupt_cache_hook(&self.corrupt_cache_decision_hook, operation, root)?;
            self.reconcile_corrupt_cache_replacement(operation, root)?;
        }
        Ok(())
    }

    /// Brings the index back to a database that can be read and written,
    /// for a rebuild of the repository at `root`, before that rebuild is
    /// begun: a corrupt index is replaced, exactly as a rebuild replaces
    /// it, and one whose file is gone is created empty. Nothing is done
    /// for a root that a rebuild would refuse.
    ///
    /// A service learns that its index is corrupt when it opens. One
    /// whose index went bad afterwards does not know, so the index is
    /// tested here whatever the service holds it to be: the replacement
    /// opens and migrates it under the exclusive index lock, reads the
    /// whole file with `PRAGMA quick_check`, and replaces it only if that
    /// finds it structurally corrupt. An index that passes is left as it
    /// is, also when it cannot be read for another reason: a busy or
    /// locked file, or a file this process may not open.
    ///
    /// A rebuild does this itself. The mutation boundary does it first
    /// because it records a request before the request's operation
    /// begins, and has nowhere to record one until the index is back.
    pub(crate) fn restore_index_for_rebuild(&self, root: &Path) -> Result<(), RepositoryError> {
        let operation = RepositoryOperation::RebuildRepository;
        let (_repository, root) = canonical_repository_root(root, operation)?;
        if self.requires_corrupt_cache_replacement()? {
            return self.replace_corrupt_cache(operation, &root);
        }
        // Not known to be corrupt, and unreadable all the same: damage
        // that opening did not meet is found by the integrity check. Opening
        // the index for writing creates a file that is gone; a file that
        // is there and is not a database is replaced.
        self.reconcile_corrupt_cache_replacement(operation, &root)
    }

    /// The test of the index that precedes recording a rebuild request,
    /// when the index is not known to be unavailable: as
    /// `restore_index_for_rebuild`, except that a root a rebuild would
    /// refuse is left for the rebuild to refuse, in its own words.
    pub(crate) fn test_index_for_rebuild(&self, root: &Path) -> Result<(), RepositoryError> {
        if canonical_repository_root(root, RepositoryOperation::RebuildRepository).is_err() {
            return Ok(());
        }
        self.restore_index_for_rebuild(root)
    }

    pub fn repository_snapshot(&self, root: &Path) -> Result<RepositorySnapshot, RepositoryError> {
        self.read_registration(root, read_repository_snapshot)
    }

    /// Reads the registration of `root` with `read`, in one read-only
    /// transaction, given the root as the snapshot resolves it and its
    /// registry key.
    fn read_registration<T>(
        &self,
        root: &Path,
        read: impl FnOnce(&rusqlite::Connection, &Path, &str) -> Result<T, RepositoryError>,
    ) -> Result<T, RepositoryError> {
        self.require_index_available(RepositoryOperation::RepositorySnapshot, Some(root))?;
        let root = match std::fs::canonicalize(root) {
            Ok(root) => root,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => root.to_owned(),
            Err(error) => {
                return Err(RepositoryError::io(
                    RepositoryOperation::RepositorySnapshot,
                    Some(root.to_owned()),
                    error,
                ));
            }
        };
        let _cache_guard = cache_read_guard(
            &self.registry_path,
            &root,
            RepositoryOperation::RepositorySnapshot,
        )?;
        let root_path = root.to_str().ok_or_else(|| {
            RepositoryError::new(
                RepositoryOperation::RepositorySnapshot,
                Some(root.clone()),
                RepositoryErrorKind::RepositoryNotRegistered,
                "the repository is not registered",
            )
        })?;
        let mut connection = open_registry_read_only(&self.registry_path)
            .map_err(|error| snapshot_index_error_source(&root, error))?;
        let transaction = connection
            .transaction_with_behavior(TransactionBehavior::Deferred)
            .map_err(|error| snapshot_index_error_source(&root, error))?;
        let read = read(&transaction, &root, root_path);
        transaction
            .rollback()
            .map_err(|error| snapshot_index_error_source(&root, error))?;
        read
    }

    pub fn recovery_inspection(
        &self,
        root: &Path,
    ) -> Result<Vec<RecoveryInspection>, RepositoryError> {
        let operation = RepositoryOperation::Inspect;
        let root = std::fs::canonicalize(root)
            .map_err(|error| RepositoryError::io(operation, Some(root.to_owned()), error))?;
        let _cache_guard = cache_read_guard(&self.registry_path, &root, operation)?;
        let connection = open_registry_read_only(&self.registry_path)
            .map_err(|error| error.for_operation(operation, &root))?;
        pending_for_root(&connection, &root).map_err(|error| error.for_operation(operation, &root))
    }

    pub fn prepare_context(
        &self,
        target: AuthoringTarget,
    ) -> Result<ContextProvisionOutcome, RepositoryError> {
        let operation = RepositoryOperation::PrepareContext;
        let operation_id = target.operation_id;
        self.require_index_available(operation, Some(&target.root))?;
        let (repository, root) = canonical_repository_root(&target.root, operation)?;
        match read_configuration_for(&root, operation)? {
            ConfigurationInspection::Valid(_) => {}
            ConfigurationInspection::Missing => {
                return Err(RepositoryError::new(
                    operation,
                    Some(root),
                    RepositoryErrorKind::RepositoryNotEnabled,
                    "a Manyhands configuration is required before authoring",
                ));
            }
            ConfigurationInspection::Invalid(problem) => {
                return Err(RepositoryError::new(
                    operation,
                    Some(root),
                    RepositoryErrorKind::InvalidConfiguration,
                    problem.message,
                ));
            }
        }
        let (lease, record) = self.begin_lifecycle(
            &repository,
            &root,
            operation,
            target.operation_id,
            &authoring_context_target(&target),
        )?;
        let effects = CallEffects::default();
        if let Err(error) =
            refuse_closed_ticket(self, &repository, &root, operation, &target, record)
        {
            return self.finish_authoring_lifecycle(&root, operation, record, &effects, Err(error));
        }
        let outcome = match self.prepare_context_unlocked(target, Some(record), &effects) {
            Ok(outcome) => outcome,
            Err(error) => {
                return self.finish_authoring_lifecycle(
                    &root,
                    operation,
                    record,
                    &effects,
                    Err(error),
                );
            }
        };
        let authoritative =
            matches!(outcome, ContextProvisionOutcome::Created(_)) || record.is_pending;
        if authoritative {
            let context = match outcome {
                ContextProvisionOutcome::Created(context)
                | ContextProvisionOutcome::Reused(context) => context,
                ContextProvisionOutcome::IndexPending { context } => context,
            };
            return if self.handoff_post_authoritative(
                &root,
                operation,
                record,
                operation_id,
                lease,
            )? {
                Ok(ContextProvisionOutcome::Created(context))
            } else {
                Ok(ContextProvisionOutcome::IndexPending { context })
            };
        }
        drop(lease);
        self.complete_lifecycle(&root, operation, record)?;
        Ok(outcome)
    }

    fn prepare_context_unlocked(
        &self,
        target: AuthoringTarget,
        record: Option<RecoveryRecord>,
        effects: &CallEffects,
    ) -> Result<ContextProvisionOutcome, RepositoryError> {
        let operation = RepositoryOperation::PrepareContext;
        self.require_index_available(operation, Some(&target.root))?;
        let (repository, root) = canonical_repository_root(&target.root, operation)?;
        let configuration = match read_configuration_for(&root, operation)? {
            ConfigurationInspection::Valid(configuration) => configuration,
            ConfigurationInspection::Missing => {
                return Err(RepositoryError::new(
                    operation,
                    Some(root),
                    RepositoryErrorKind::RepositoryNotEnabled,
                    "a Manyhands configuration is required before authoring",
                ));
            }
            ConfigurationInspection::Invalid(problem) => {
                return Err(RepositoryError::new(
                    operation,
                    Some(root),
                    RepositoryErrorKind::InvalidConfiguration,
                    problem.message,
                ));
            }
        };
        if checked_out_branch(&repository, &root, operation)? != configuration.primary_branch {
            return Err(RepositoryError::new(
                operation,
                Some(root.clone()),
                RepositoryErrorKind::WrongCheckedOutBranch,
                "the configured primary branch must be checked out at the repository root",
            ));
        }
        ensure_configuration_path_clean(&repository, &root, operation)?;

        let item_id = target.item_id.to_string();
        let branch = format!(
            "manyhands/{}/{item_id}",
            authoring_kind_segment(&target.kind)
        );
        if configuration.primary_branch == branch {
            return Err(RepositoryError::new(
                operation,
                Some(root.clone()),
                RepositoryErrorKind::MismatchedAuthoringContext,
                "the configured primary branch cannot be an authoring branch",
            ));
        }
        let worktree = root.join(".manyhands/worktrees").join(&item_id);
        let context = ItemContext {
            root: root.clone(),
            kind: target.kind,
            item_id: target.item_id,
            branch: branch.clone(),
            worktree: worktree.clone(),
        };
        let primary_context = canonical_context_at(&root, operation)?;
        let primary_has_target = primary_context
            .items
            .iter()
            .any(|item| authoring_item_matches(item, &context));

        if matches!(target.intent, ContextIntent::Create)
            && canonical_context_has_item_id(&primary_context, &context.item_id)
        {
            return Err(RepositoryError::new(
                operation,
                Some(root),
                RepositoryErrorKind::OccupiedItemPath,
                "the item ID already exists in the primary repository",
            ));
        }

        validate_deterministic_worktree_path_chain(&worktree, &root, operation)?;

        if branch_checked_out_in_another_worktree(
            &repository,
            &worktree,
            &branch,
            operation,
            &root,
        )? {
            return Err(RepositoryError::new(
                operation,
                Some(root),
                RepositoryErrorKind::MismatchedAuthoringContext,
                "the deterministic authoring branch is checked out in another worktree",
            ));
        }
        if worktree.exists() {
            validate_context_worktree(
                &repository,
                &context,
                matches!(
                    target.intent,
                    ContextIntent::Edit | ContextIntent::Materialize
                ),
                operation,
            )?;
            return Ok(ContextProvisionOutcome::Reused(context));
        }
        if matches!(target.intent, ContextIntent::Edit) && !primary_has_target {
            return Err(RepositoryError::new(
                operation,
                Some(root),
                RepositoryErrorKind::MissingAuthoringTarget,
                "the requested item is not a valid canonical item in the primary repository",
            ));
        }
        // A materialization makes its worktree on a branch that is there
        // and conforms, and makes nothing else: it is checked before the
        // base of the worktrees is.
        if matches!(target.intent, ContextIntent::Materialize) {
            context_materialize::require_conforming_branch(
                &repository,
                &root,
                &branch,
                context.kind,
                &context.item_id,
                operation,
            )?;
        }
        ensure_authoring_worktree_base(&root, operation)?;

        let reference = match repository.find_branch(&branch, BranchType::Local) {
            Ok(branch) => {
                if matches!(target.intent, ContextIntent::Edit) {
                    let primary_head = repository
                        .head()
                        .and_then(|head| head.peel_to_commit())
                        .map_err(|error| {
                            RepositoryError::git(operation, Some(root.clone()), error)
                        })?;
                    if !primary_has_target || branch.get().target() != Some(primary_head.id()) {
                        return Err(RepositoryError::new(
                            operation,
                            Some(root),
                            RepositoryErrorKind::MismatchedAuthoringContext,
                            "the deterministic authoring branch exists without its worktree",
                        ));
                    }
                }
                if let Some(record) = record {
                    self.advance_lifecycle(&root, operation, record, LocalStep::BranchObserved)?;
                }
                branch.into_reference()
            }
            Err(error) if error.code() == git2::ErrorCode::NotFound => {
                // A materialization never cuts a branch: one that went since
                // it was checked is as missing as one that never was.
                if matches!(target.intent, ContextIntent::Materialize) {
                    return Err(RepositoryError::new(
                        operation,
                        Some(root),
                        RepositoryErrorKind::MissingAuthoringTarget,
                        "the item has no local branch",
                    ));
                }
                let head = repository
                    .head()
                    .and_then(|head| head.peel_to_commit())
                    .map_err(|error| RepositoryError::git(operation, Some(root.clone()), error))?;
                effects.begin();
                self.check_failure(FailurePoint::BeforeContextBranchCreation, operation, &root)?;
                let reference = repository
                    .branch(&branch, &head, false)
                    .map_err(|error| RepositoryError::git(operation, Some(root.clone()), error))?
                    .into_reference();
                if let Some(record) = record {
                    self.advance_lifecycle(&root, operation, record, LocalStep::BranchObserved)?;
                }
                reference
            }
            Err(error) => return Err(RepositoryError::git(operation, Some(root), error)),
        };
        let mut options = WorktreeAddOptions::new();
        options.reference(Some(&reference));
        effects.begin();
        if self.should_inject(
            FailurePoint::AfterContextBranchBeforeWorktreeGitFailure,
            operation,
            &root,
        )? {
            return Err(RepositoryError::new(
                operation,
                Some(root.clone()),
                RepositoryErrorKind::Git,
                "the context worktree creation returned a Git error after branch creation",
            ));
        }
        self.check_failure(FailurePoint::BeforeWorktreeCreation, operation, &root)?;
        repository
            .worktree(&item_id, &worktree, Some(&options))
            .map_err(|error| RepositoryError::git(operation, Some(root), error))?;
        if let Some(record) = record {
            self.advance_lifecycle(
                &context.root,
                operation,
                record,
                LocalStep::WorktreeObserved,
            )?;
        }
        Ok(ContextProvisionOutcome::Created(context))
    }

    /// A ticket's editing context made at `commit`: its branch
    /// `manyhands/<kind>/<ID>` at `commit` and its worktree at
    /// `.manyhands/worktrees/<ID>` (a new branch's step 3). Unlike
    /// `prepare_context_unlocked` it does not require the root to be on the
    /// primary, nor the item to be in the primary: the commit, built on the
    /// tracking primary, holds it. The caller holds the repository lease and
    /// the item's closure hold, so no other writer makes the context.
    ///
    /// Idempotent over its own partial work: a branch already at `commit` is
    /// kept, and a worktree already made at it is checked and kept. The
    /// branch anywhere else, or one of the branch's worktree pair without the
    /// other, is `MismatchedAuthoringContext`, with nothing changed.
    fn context_at_commit(
        &self,
        root: &Path,
        kind: AuthoringKind,
        item_id: &canonical::ItemId,
        commit: git2::Oid,
    ) -> Result<ItemContext, RepositoryError> {
        self.context_at_commit_or_ahead(root, kind, item_id, commit, false)
    }

    /// `context_at_commit`, which with `ahead_ok` also keeps a branch that is
    /// ahead of `commit` (one that has `commit` in its history): the worktree
    /// is then made at the branch's tip, and a worktree already made must be
    /// at it. A branch that is behind `commit` or has diverged from it is
    /// refused as the branch anywhere else is.
    fn context_at_commit_or_ahead(
        &self,
        root: &Path,
        kind: AuthoringKind,
        item_id: &canonical::ItemId,
        commit: git2::Oid,
        ahead_ok: bool,
    ) -> Result<ItemContext, RepositoryError> {
        let operation = RepositoryOperation::PrepareContext;
        let (repository, root) = canonical_repository_root(root, operation)?;
        let configuration = match read_configuration_for(&root, operation)? {
            ConfigurationInspection::Valid(configuration) => configuration,
            ConfigurationInspection::Missing => {
                return Err(RepositoryError::new(
                    operation,
                    Some(root),
                    RepositoryErrorKind::RepositoryNotEnabled,
                    "a Manyhands configuration is required before authoring",
                ));
            }
            ConfigurationInspection::Invalid(problem) => {
                return Err(RepositoryError::new(
                    operation,
                    Some(root),
                    RepositoryErrorKind::InvalidConfiguration,
                    problem.message,
                ));
            }
        };
        let id = item_id.to_string();
        let branch = format!("manyhands/{}/{id}", authoring_kind_segment(&kind));
        if configuration.primary_branch == branch {
            return Err(RepositoryError::new(
                operation,
                Some(root.clone()),
                RepositoryErrorKind::MismatchedAuthoringContext,
                "the configured primary branch cannot be an authoring branch",
            ));
        }
        let worktree = root.join(".manyhands/worktrees").join(&id);
        let context = ItemContext {
            root: root.clone(),
            kind,
            item_id: item_id.clone(),
            branch: branch.clone(),
            worktree: worktree.clone(),
        };
        let git = |error| RepositoryError::git(operation, Some(root.clone()), error);
        let target = repository.find_commit(commit).map_err(git)?;
        validate_deterministic_worktree_path_chain(&worktree, &root, operation)?;
        if branch_checked_out_in_another_worktree(
            &repository,
            &worktree,
            &branch,
            operation,
            &root,
        )? {
            return Err(RepositoryError::new(
                operation,
                Some(root),
                RepositoryErrorKind::MismatchedAuthoringContext,
                "the deterministic authoring branch is checked out in another worktree",
            ));
        }
        let mismatched = |message: &str| {
            RepositoryError::new(
                operation,
                Some(root.clone()),
                RepositoryErrorKind::MismatchedAuthoringContext,
                message,
            )
        };
        let directory = match std::fs::symlink_metadata(&worktree) {
            Ok(_) => true,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
            Err(error) => return Err(RepositoryError::io(operation, Some(root.clone()), error)),
        };
        let registered = repository.find_worktree(&id).is_ok();
        let existing = match repository.find_branch(&branch, BranchType::Local) {
            Ok(existing) => Some(existing),
            Err(error) if error.code() == git2::ErrorCode::NotFound => None,
            Err(error) => return Err(git(error)),
        };
        // Where the branch must be for the context to be this call's: at
        // `commit`, or with `ahead_ok` anywhere that holds it.
        let mut expected = commit;
        if let Some(existing) = existing.as_ref() {
            let at = existing.get().target();
            let keeps = at == Some(commit)
                || (ahead_ok
                    && at.is_some_and(|tip| {
                        repository.graph_descendant_of(tip, commit).unwrap_or(false)
                    }));
            if !keeps {
                return Err(mismatched(
                    "the deterministic authoring branch exists at another commit",
                ));
            }
            expected = at.unwrap_or(commit);
        }
        if directory != registered {
            return Err(mismatched(
                "the deterministic worktree and its registration do not agree",
            ));
        }
        if directory {
            // Made by an earlier call: the branch must be here, at `commit`,
            // and checked out in it.
            if existing.is_none() {
                return Err(mismatched(
                    "the deterministic worktree has no authoring branch",
                ));
            }
            validate_context_worktree_identity(&repository, &context, operation)?;
            let linked = Repository::open(&worktree).map_err(git)?;
            let head = linked
                .head()
                .and_then(|head| head.peel_to_commit())
                .map_err(git)?;
            if head.id() != expected {
                return Err(mismatched(
                    "the deterministic worktree is not at the commit",
                ));
            }
            return Ok(context);
        }
        ensure_authoring_worktree_base(&root, operation)?;
        let reference = match existing {
            Some(existing) => existing.into_reference(),
            None => {
                self.check_failure(FailurePoint::BeforeContextBranchCreation, operation, &root)?;
                repository
                    .branch(&branch, &target, false)
                    .map_err(git)?
                    .into_reference()
            }
        };
        let mut options = WorktreeAddOptions::new();
        options.reference(Some(&reference));
        self.check_failure(FailurePoint::BeforeWorktreeCreation, operation, &root)?;
        repository
            .worktree(&id, &worktree, Some(&options))
            .map_err(git)?;
        Ok(context)
    }

    pub fn save_document(
        &self,
        request: SaveDocumentRequest,
    ) -> Result<SaveOutcome, RepositoryError> {
        self.save_document_with(request, DocumentWriteOptions::default())
    }

    /// `save_document` with what the caller adds to the document's file.
    /// The metadata patch is applied as given and must already have passed
    /// `MetadataPatch::check` (the mutation layer checks it): a direct
    /// library caller could otherwise write an owned key such as `title`,
    /// or a value nested too deeply.
    pub fn save_document_with(
        &self,
        request: SaveDocumentRequest,
        options: DocumentWriteOptions,
    ) -> Result<SaveOutcome, RepositoryError> {
        self.save_document_with_effective_config(request, None, options)
    }

    #[doc(hidden)]
    pub fn save_document_with_identity_config_for_testing(
        &self,
        request: SaveDocumentRequest,
        effective_config: &Config,
    ) -> Result<SaveOutcome, RepositoryError> {
        self.save_document_with_effective_config(
            request,
            Some(effective_config),
            DocumentWriteOptions::default(),
        )
    }

    fn save_document_with_effective_config(
        &self,
        request: SaveDocumentRequest,
        effective_config: Option<&Config>,
        options: DocumentWriteOptions,
    ) -> Result<SaveOutcome, RepositoryError> {
        let operation = RepositoryOperation::SaveDocument;
        self.require_index_available(operation, Some(&request.target.root))?;
        let (root_repository, root) = canonical_repository_root(&request.target.root, operation)?;
        refuse_repair_intent(request.target.intent, operation, &root)?;
        let source_target_path = request.source_path.clone().unwrap_or_default();
        let paths = [
            source_target_path.as_path(),
            request.destination_path.as_path(),
        ];
        self.reject_pending_synchronization_target(
            &root,
            &request.target.kind,
            &request.target.item_id,
            operation,
        )?;
        let (lease, record) = self.begin_lifecycle(
            &root_repository,
            &root,
            operation,
            request.target.operation_id,
            &authoring_write_target(&request.target, &paths),
        )?;
        // The row is another call's to finish while that call is
        // indexing under it: the save's own work is committed, or it
        // would not have handed off.
        if record.is_pending
            && self.is_being_indexed(&root, operation, request.target.operation_id)?
        {
            drop(lease);
            return Ok(SaveOutcome::IndexPending {
                context: item_context(&root, request.target.kind, request.target.item_id),
                checkpoint: LocalCheckpoint::NoChange,
            });
        }
        let effects = CallEffects::default();
        // Before any context is provisioned: a document save never makes
        // another kind's context, a closed ticket's among them (C5).
        if !matches!(request.target.kind, AuthoringKind::Document) {
            let error = authoring_error(
                operation,
                &root,
                RepositoryErrorKind::MissingAuthoringTarget,
                "document saves require a document target",
            );
            return self.finish_authoring_lifecycle(&root, operation, record, &effects, Err(error));
        }
        let result = (|| {
            let intent = request.target.intent;
            let context = match self.prepare_context_unlocked(
                AuthoringTarget {
                    root: request.target.root,
                    kind: request.target.kind,
                    item_id: request.target.item_id,
                    intent: request.target.intent,
                    operation_id: request.target.operation_id,
                },
                Some(record),
                &effects,
            )? {
                ContextProvisionOutcome::Created(context)
                | ContextProvisionOutcome::Reused(context)
                | ContextProvisionOutcome::IndexPending { context } => context,
            };
            // A whole editing context is reusable by any later operation.
            effects.undone();
            self.reject_pending_synchronization_merge(&context, operation)?;
            let repository = Repository::open(&context.worktree).map_err(|error| {
                RepositoryError::git(operation, Some(context.root.clone()), error)
            })?;
            let config = repository.config().map_err(|error| {
                RepositoryError::git(operation, Some(context.root.clone()), error)
            })?;
            let effective_config = effective_config.unwrap_or(&config);
            let Some((identity, _)) =
                resolve_identity(&config, effective_config, &context.worktree, operation)?
            else {
                return Ok(SaveOutcome::IdentityRequired { context });
            };

            let destination = owned_document_path(&request.destination_path, operation, &context)?;
            let source = request
                .source_path
                .as_deref()
                .map(|path| owned_document_path(path, operation, &context))
                .transpose()?;
            if matches!(intent, ContextIntent::Create)
                && let Some(existing) =
                    document_path_for_id(&context.worktree, &context.item_id, operation)?
                && existing != destination
            {
                return Err(authoring_error(
                    operation,
                    &context.root,
                    RepositoryErrorKind::OccupiedItemPath,
                    "the requested document ID already exists at a different path",
                ));
            }
            validate_safe_owned_parent(&context.worktree, &destination, operation, &context.root)?;
            if matches!(intent, ContextIntent::Create)
                && (!request.source_path.is_none()
                    || (record.is_new
                        && !creation_destination_is_safe(&request.expected_destination)))
            {
                return Err(authoring_error(
                    operation,
                    &context.root,
                    RepositoryErrorKind::OperationMismatch,
                    "document creation requires no source and a missing destination observation",
                ));
            }
            if let Some(source) = &source {
                validate_safe_owned_parent(&context.worktree, source, operation, &context.root)?;
            }
            if record.is_new {
                ensure_expected_owned_observation(
                    &context.worktree,
                    &destination,
                    &request.expected_destination,
                    operation,
                    &context,
                )?;
            }
            let document = match (intent, source.as_deref()) {
                (ContextIntent::Create, Some(_)) => {
                    return Err(authoring_error(
                        operation,
                        &context.root,
                        RepositoryErrorKind::InvalidPath,
                        "new documents cannot have a source path",
                    ));
                }
                (ContextIntent::Create, None) => {
                    let mut unknown = serde_yaml::Mapping::new();
                    options.metadata.apply(&mut unknown);
                    canonical::Document {
                        id: context.item_id.clone(),
                        title: request.draft.title,
                        body: request.draft.body,
                        unknown,
                    }
                }
                (ContextIntent::Edit, None) => {
                    return Err(authoring_error(
                        operation,
                        &context.root,
                        RepositoryErrorKind::MissingAuthoringTarget,
                        "editing a document requires its source path",
                    ));
                }
                // Refused before the operation began.
                (ContextIntent::Repair, _) => {
                    return Err(repair_intent_error(operation, &context.root));
                }
                (ContextIntent::Materialize, _) => {
                    return Err(materialize_intent_error(operation, &context.root));
                }
                (ContextIntent::Edit, Some(source)) => {
                    let expected_source =
                        if *source != destination && source_removed_by(record.completed_step) {
                            Some(ExpectedPathObservation::Missing)
                        } else {
                            request.expected_source.clone()
                        };
                    if let Some(expected_source) = &expected_source {
                        ensure_expected_owned_observation(
                            &context.worktree,
                            source,
                            expected_source,
                            operation,
                            &context,
                        )?;
                    }
                    let existing_path =
                        if source_exists(&context.worktree, source, operation, &context.root)? {
                            source
                        } else {
                            &destination
                        };
                    let canonical::CanonicalItem::Document(mut document) = read_owned_item(
                        &context.worktree,
                        existing_path,
                        operation,
                        &context.root,
                    )?
                    else {
                        return Err(authoring_error(
                            operation,
                            &context.root,
                            RepositoryErrorKind::MissingAuthoringTarget,
                            "the source path is not a canonical document",
                        ));
                    };
                    if document.id != context.item_id {
                        return Err(authoring_error(
                            operation,
                            &context.root,
                            RepositoryErrorKind::MissingAuthoringTarget,
                            "the source document ID does not match the selected target",
                        ));
                    }
                    document.title = request.draft.title;
                    document.body = request.draft.body;
                    options.metadata.apply(&mut document.unknown);
                    document
                }
            };
            let serialized = canonical::serialize_item(&canonical::CanonicalItem::Document(
                document,
            ))
            .map_err(|problem| {
                authoring_error(
                    operation,
                    &context.root,
                    RepositoryErrorKind::InvalidPath,
                    problem.message,
                )
            })?;
            let canonical::CanonicalItem::Document(destination_document) =
                canonical::parse_item(&destination, &serialized).map_err(|problem| {
                    authoring_error(
                        operation,
                        &context.root,
                        RepositoryErrorKind::InvalidPath,
                        problem.message,
                    )
                })?
            else {
                unreachable!("serialized document parses as a document")
            };
            if destination_document.id != context.item_id {
                return Err(authoring_error(
                    operation,
                    &context.root,
                    RepositoryErrorKind::InvalidPath,
                    "destination document ID does not match the selected target",
                ));
            }

            if !record.is_new {
                ensure_replayed_owned_destination(
                    &context.worktree,
                    &destination,
                    serialized.as_bytes(),
                    &request.expected_destination,
                    operation,
                    &context,
                )?;
            }

            let moving = source.as_ref().is_some_and(|source| source != &destination);
            let destination_exists =
                owned_file_exists(&context.worktree, &destination, operation, &context.root)?;
            if destination_exists && source.as_deref() != Some(destination.as_path()) {
                let existing =
                    read_owned_item(&context.worktree, &destination, operation, &context.root)?;
                if existing != canonical::CanonicalItem::Document(destination_document.clone()) {
                    return Err(authoring_error(
                        operation,
                        &context.root,
                        RepositoryErrorKind::OccupiedItemPath,
                        "the destination path is occupied by different content",
                    ));
                }
            }
            let source_present = source
                .as_ref()
                .map(|source| source_exists(&context.worktree, source, operation, &context.root))
                .transpose()?
                .unwrap_or(false);
            if moving && source_present {
                ensure_owned_file_removable(
                    &context.worktree,
                    source.as_ref().expect("move has a source"),
                    operation,
                    &context.root,
                )?;
            }
            if moving && !source_present && !destination_exists {
                return Err(authoring_error(
                    operation,
                    &context.root,
                    RepositoryErrorKind::MissingAuthoringTarget,
                    "neither move path contains the selected document",
                ));
            }
            let will_write_destination =
                !destination_exists || source.as_deref() == Some(destination.as_path());
            if moving && !source_present {
                validate_head_document_source(
                    &repository,
                    source.as_ref().expect("move has a source"),
                    &context,
                    operation,
                )?;
            }
            if will_write_destination {
                effects.begin();
                ensure_safe_owned_parent(
                    &context.worktree,
                    &destination,
                    operation,
                    &context.root,
                )?;
                self.check_failure(FailurePoint::BeforeItemWrite, operation, &context.root)?;
                self.with_write_intent(&context.root, operation, record, || {
                    write_owned_document(
                        &context.worktree,
                        &destination,
                        serialized.as_bytes(),
                        operation,
                        &context.root,
                    )
                })?;
                self.advance_lifecycle(
                    &context.root,
                    operation,
                    record,
                    LocalStep::DocumentDestinationObserved,
                )?;
            }
            if moving {
                let source = source.as_ref().expect("move has a source");
                if source_present {
                    let expected_source = if source_removed_by(record.completed_step) {
                        Some(ExpectedPathObservation::Missing)
                    } else {
                        request.expected_source.clone()
                    };
                    if let Some(expected_source) = &expected_source {
                        ensure_expected_owned_observation(
                            &context.worktree,
                            source,
                            expected_source,
                            operation,
                            &context,
                        )?;
                    }
                    effects.begin();
                    self.check_failure(FailurePoint::BeforeItemWrite, operation, &context.root)?;
                    self.with_write_intent(&context.root, operation, record, || {
                        remove_owned_file(&context.worktree, source, operation, &context.root)
                    })?;
                    self.advance_lifecycle(
                        &context.root,
                        operation,
                        record,
                        LocalStep::DocumentMoveObserved,
                    )?;
                }
            }
            effects.begin();
            let checkpoint = self.checkpoint_owned_paths(
                &repository,
                &context,
                &identity,
                CheckpointSpec {
                    operation: RepositoryOperation::SaveDocument,
                    subject: &format!("Checkpoint document {}", context.item_id),
                    added_paths: &[destination.as_path()],
                    removed_source: moving.then(|| source.as_deref().expect("move has a source")),
                },
            )?;
            self.advance_lifecycle(
                &context.root,
                operation,
                record,
                LocalStep::AuthoringCheckpointObserved,
            )?;
            Ok(SaveOutcome::Saved {
                context,
                checkpoint,
            })
        })();
        match result {
            Ok(SaveOutcome::Saved {
                context,
                checkpoint,
            }) if !matches!(checkpoint, LocalCheckpoint::NoChange) || record.is_pending => {
                if self.handoff_post_authoritative(
                    &root,
                    operation,
                    record,
                    request.target.operation_id,
                    lease,
                )? {
                    Ok(SaveOutcome::Saved {
                        context,
                        checkpoint: checkpoint_after_refresh(checkpoint),
                    })
                } else {
                    Ok(SaveOutcome::IndexPending {
                        context,
                        checkpoint,
                    })
                }
            }
            Ok(value) => {
                drop(lease);
                self.complete_lifecycle(&root, operation, record)?;
                Ok(value)
            }
            Err(error) => {
                self.finish_authoring_lifecycle(&root, operation, record, &effects, Err(error))
            }
        }
    }

    pub fn save_ticket(&self, request: SaveTicketRequest) -> Result<SaveOutcome, RepositoryError> {
        self.save_ticket_with(request, TicketWriteOptions::default())
    }

    /// `save_ticket`, with the ticket's relationships and short code written
    /// as `options` say. It reads no configuration and no initials, and
    /// checks no cycle.
    pub fn save_ticket_with(
        &self,
        request: SaveTicketRequest,
        options: TicketWriteOptions,
    ) -> Result<SaveOutcome, RepositoryError> {
        self.save_ticket_with_effective_config(request, options, None, WorkerWrite::Unchanged)
    }

    #[doc(hidden)]
    pub fn save_ticket_with_identity_config_for_testing(
        &self,
        request: SaveTicketRequest,
        effective_config: &Config,
    ) -> Result<SaveOutcome, RepositoryError> {
        self.save_ticket_with_effective_config(
            request,
            TicketWriteOptions::default(),
            Some(effective_config),
            WorkerWrite::Unchanged,
        )
    }

    fn save_ticket_with_effective_config(
        &self,
        request: SaveTicketRequest,
        options: TicketWriteOptions,
        effective_config: Option<&Config>,
        worker: WorkerWrite,
    ) -> Result<SaveOutcome, RepositoryError> {
        let operation = RepositoryOperation::SaveTicket;
        self.require_index_available(operation, Some(&request.target.root))?;
        let (root_repository, root) = canonical_repository_root(&request.target.root, operation)?;
        refuse_repair_intent(request.target.intent, operation, &root)?;
        self.reject_pending_synchronization_target(
            &root,
            &request.target.kind,
            &request.target.item_id,
            operation,
        )?;
        let (lease, record) = self.begin_lifecycle_reaching(
            &root_repository,
            &root,
            operation,
            request.target.operation_id,
            &authoring_write_target(&request.target, &[]),
            options.reach(),
        )?;
        // As for a document's save: a row a call is indexing under is
        // that call's to finish.
        if record.is_pending
            && self.is_being_indexed(&root, operation, request.target.operation_id)?
        {
            drop(lease);
            return Ok(SaveOutcome::IndexPending {
                context: item_context(&root, request.target.kind, request.target.item_id),
                checkpoint: LocalCheckpoint::NoChange,
            });
        }
        let effects = CallEffects::default();
        // Before any context is provisioned, as for a document's save: a
        // ticket save never makes another kind's context.
        if !matches!(request.target.kind, AuthoringKind::Ticket) {
            let error = authoring_error(
                operation,
                &root,
                RepositoryErrorKind::MissingAuthoringTarget,
                "ticket saves require a ticket target",
            );
            return self.finish_authoring_lifecycle(&root, operation, record, &effects, Err(error));
        }
        // Every ticket save, relationship and short-code write comes here.
        if let Err(error) = refuse_closed_ticket(
            self,
            &root_repository,
            &root,
            operation,
            &request.target,
            record,
        ) {
            return self.finish_authoring_lifecycle(&root, operation, record, &effects, Err(error));
        }
        let result = (|| {
            let intent = request.target.intent;
            let context = match self.prepare_context_unlocked(
                AuthoringTarget {
                    root: request.target.root,
                    kind: request.target.kind,
                    item_id: request.target.item_id,
                    intent,
                    operation_id: request.target.operation_id,
                },
                Some(record),
                &effects,
            )? {
                ContextProvisionOutcome::Created(context)
                | ContextProvisionOutcome::Reused(context)
                | ContextProvisionOutcome::IndexPending { context } => context,
            };
            // A whole editing context is reusable by any later operation.
            effects.undone();
            self.reject_pending_synchronization_merge(&context, operation)?;
            let repository = Repository::open(&context.worktree).map_err(|error| {
                RepositoryError::git(operation, Some(context.root.clone()), error)
            })?;
            let config = repository.config().map_err(|error| {
                RepositoryError::git(operation, Some(context.root.clone()), error)
            })?;
            let effective_config = effective_config.unwrap_or(&config);
            let Some((identity, _)) =
                resolve_identity(&config, effective_config, &context.worktree, operation)?
            else {
                return Ok(SaveOutcome::IdentityRequired { context });
            };
            let path = PathBuf::from(format!(".manyhands/tickets/{}/ticket.md", context.item_id));
            validate_safe_owned_parent(&context.worktree, &path, operation, &context.root)?;
            if matches!(intent, ContextIntent::Create)
                && record.is_new
                && !creation_destination_is_safe(&request.expected_path)
            {
                return Err(authoring_error(
                    operation,
                    &context.root,
                    RepositoryErrorKind::OperationMismatch,
                    "ticket creation requires a missing destination observation",
                ));
            }
            if record.is_new {
                ensure_expected_owned_observation(
                    &context.worktree,
                    &path,
                    &request.expected_path,
                    operation,
                    &context,
                )?;
            }
            if ticket_id_exists_at_a_different_path(
                &context.worktree,
                &context.item_id,
                &path,
                operation,
                &context.root,
            )? {
                return Err(authoring_error(
                    operation,
                    &context.root,
                    RepositoryErrorKind::OccupiedItemPath,
                    "the ticket ID already exists at a different ticket path",
                ));
            }
            let exists = owned_file_exists(&context.worktree, &path, operation, &context.root)?;
            let ticket = match intent {
                ContextIntent::Create => {
                    let mut unknown = serde_yaml::Mapping::new();
                    // A create that is tried again keeps the short code its
                    // first attempt wrote, whatever this attempt passes:
                    // the file's `slug`, when it is not null, is adopted
                    // here, and `apply_ticket_write_options` then leaves
                    // it, since it writes only where there is no `slug`
                    // key or a null one.
                    //
                    // It is adopted only when this attempt passes a short
                    // code. A retry that passes none where the first
                    // passed one writes no `slug`, and a retry that passes
                    // one where the first passed none writes one the file
                    // lacks: either way the result differs from the file
                    // and the replay comparison below refuses the retry as
                    // an external change.
                    //
                    // A file that cannot be read is reported below, where
                    // it always was.
                    if options.slug.is_some()
                        && exists
                        && let Ok(canonical::CanonicalItem::Ticket(written)) =
                            read_owned_item(&context.worktree, &path, operation, &context.root)
                        && let Some(slug) = written.unknown.get("slug")
                        && !slug.is_null()
                    {
                        unknown.insert("slug".into(), slug.clone());
                    }
                    apply_ticket_write_options(&mut unknown, options, worker);
                    canonical::Ticket {
                        id: context.item_id.clone(),
                        title: request.draft.title,
                        ticket_type: request.draft.ticket_type,
                        status: request.draft.status,
                        project: request.draft.project,
                        team: request.draft.team,
                        closed_at: None,
                        closed_by: None,
                        body: request.draft.body,
                        unknown,
                    }
                }
                ContextIntent::Edit => {
                    let canonical::CanonicalItem::Ticket(mut ticket) =
                        read_owned_item(&context.worktree, &path, operation, &context.root)?
                    else {
                        return Err(authoring_error(
                            operation,
                            &context.root,
                            RepositoryErrorKind::MissingAuthoringTarget,
                            "the ticket path does not contain a canonical ticket",
                        ));
                    };
                    if ticket.id != context.item_id {
                        return Err(authoring_error(
                            operation,
                            &context.root,
                            RepositoryErrorKind::MissingAuthoringTarget,
                            "the ticket ID does not match the selected target",
                        ));
                    }
                    ticket.title = request.draft.title;
                    ticket.ticket_type = request.draft.ticket_type;
                    ticket.status = request.draft.status;
                    ticket.project = request.draft.project;
                    ticket.team = request.draft.team;
                    ticket.body = request.draft.body;
                    apply_ticket_write_options(&mut ticket.unknown, options, worker);
                    ticket
                }
                // Refused before the operation began.
                ContextIntent::Repair => {
                    return Err(repair_intent_error(operation, &context.root));
                }
                ContextIntent::Materialize => {
                    return Err(materialize_intent_error(operation, &context.root));
                }
            };
            let serialized =
                canonical::serialize_item(&canonical::CanonicalItem::Ticket(ticket.clone()))
                    .map_err(|problem| {
                        authoring_error(
                            operation,
                            &context.root,
                            RepositoryErrorKind::InvalidPath,
                            problem.message,
                        )
                    })?;
            let canonical::CanonicalItem::Ticket(parsed) =
                canonical::parse_item(&path, &serialized).map_err(|problem| {
                    authoring_error(
                        operation,
                        &context.root,
                        RepositoryErrorKind::InvalidPath,
                        problem.message,
                    )
                })?
            else {
                unreachable!("serialized ticket parses as a ticket")
            };
            if parsed.id != context.item_id {
                return Err(authoring_error(
                    operation,
                    &context.root,
                    RepositoryErrorKind::InvalidPath,
                    "ticket ID does not match the selected target",
                ));
            }
            // A save never changes the closure: a person who edits those
            // fields by hand is refused, in both modes (R-11).
            if ticket_guard::closure_differs_from_head(&repository, &ticket)
                .map_err(|error| error.for_operation(operation, &context.root))?
            {
                return Err(authoring_error(
                    operation,
                    &context.root,
                    RepositoryErrorKind::InvalidItemSource,
                    "a ticket save does not change the ticket's closure",
                ));
            }
            if !record.is_new {
                ensure_replayed_owned_destination(
                    &context.worktree,
                    &path,
                    serialized.as_bytes(),
                    &request.expected_path,
                    operation,
                    &context,
                )?;
            }
            let write = if exists {
                let existing = read_owned_item(&context.worktree, &path, operation, &context.root)?;
                if matches!(intent, ContextIntent::Create)
                    && existing != canonical::CanonicalItem::Ticket(ticket.clone())
                {
                    return Err(authoring_error(
                        operation,
                        &context.root,
                        RepositoryErrorKind::OccupiedItemPath,
                        "the ticket path is occupied by different content",
                    ));
                }
                existing != canonical::CanonicalItem::Ticket(ticket)
            } else {
                true
            };
            if write {
                effects.begin();
                ensure_safe_owned_parent(&context.worktree, &path, operation, &context.root)?;
                self.check_failure(FailurePoint::BeforeItemWrite, operation, &context.root)?;
                self.with_write_intent(&context.root, operation, record, || {
                    write_owned_document(
                        &context.worktree,
                        &path,
                        serialized.as_bytes(),
                        operation,
                        &context.root,
                    )
                })?;
                self.advance_lifecycle(
                    &context.root,
                    operation,
                    record,
                    LocalStep::AuthoringDestinationObserved,
                )?;
            }
            effects.begin();
            let checkpoint = self.checkpoint_owned_paths(
                &repository,
                &context,
                &identity,
                CheckpointSpec {
                    operation: RepositoryOperation::SaveTicket,
                    subject: &format!("Checkpoint ticket {}", context.item_id),
                    added_paths: &[path.as_path()],
                    removed_source: None,
                },
            )?;
            self.advance_lifecycle(
                &context.root,
                operation,
                record,
                LocalStep::AuthoringCheckpointObserved,
            )?;
            Ok(SaveOutcome::Saved {
                context,
                checkpoint,
            })
        })();
        match result {
            Ok(SaveOutcome::Saved {
                context,
                checkpoint,
            }) if !matches!(checkpoint, LocalCheckpoint::NoChange) || record.is_pending => {
                if self.handoff_post_authoritative(
                    &root,
                    operation,
                    record,
                    request.target.operation_id,
                    lease,
                )? {
                    Ok(SaveOutcome::Saved {
                        context,
                        checkpoint: checkpoint_after_refresh(checkpoint),
                    })
                } else {
                    Ok(SaveOutcome::IndexPending {
                        context,
                        checkpoint,
                    })
                }
            }
            Ok(value) => {
                drop(lease);
                self.complete_lifecycle(&root, operation, record)?;
                Ok(value)
            }
            Err(error) => {
                self.finish_authoring_lifecycle(&root, operation, record, &effects, Err(error))
            }
        }
    }

    pub(crate) fn checkpoint_comment_locally(
        &self,
        request: SubmitCommentRequest,
        effective_config: Option<&Config>,
    ) -> Result<LocalCommentCheckpointOutcome, RepositoryError> {
        self.checkpoint_comment_locally_with(
            request,
            &MetadataPatch::default(),
            effective_config,
            None,
            false,
            &mut false,
        )
    }

    /// `checkpoint_comment_locally`, which calls this with no author and
    /// `release_unwritten: false`.
    ///
    /// `author`, when given, is the new comment's `created_by`, in place
    /// of the text of the identity that checkpoints it (R-7). It is
    /// written once: a file already written keeps the author it has. A
    /// commit identity is needed either way.
    ///
    /// `release_unwritten` selects the binding's semantics, which
    /// `comment add` asks for: a call that writes nothing leaves no
    /// binding behind. With it:
    ///
    /// - the parent is checked before a new binding row is inserted, so
    ///   a refused parent leaves no row (fact 19);
    /// - on `IdentityRequired`, when this operation recorded no write
    ///   step and the comment file is absent, one registry transaction
    ///   deletes the binding and marks the row `rejected`. The same
    ///   operation then begins again as new and binds afresh (R-34);
    /// - so too on a refusal after the binding row was inserted that left
    ///   nothing behind, as one for an occupied comment ID does. The
    ///   refusal is returned, and `released` is set (controller ruling,
    ///   Task 2b concern 2).
    ///
    /// Without it, the order and the standing are the public path's:
    /// the binding row is inserted first, and is kept with the completed
    /// row on `IdentityRequired` and on a refusal.
    pub(crate) fn checkpoint_comment_locally_with(
        &self,
        request: SubmitCommentRequest,
        metadata: &MetadataPatch,
        effective_config: Option<&Config>,
        author: Option<comment_publication::CommentAuthor>,
        release_unwritten: bool,
        released: &mut bool,
    ) -> Result<LocalCommentCheckpointOutcome, RepositoryError> {
        let operation = RepositoryOperation::SubmitComment;
        let operation_id = request.target.operation_id;
        self.require_index_available(operation, Some(&request.target.root))?;
        let (root_repository, root) = canonical_repository_root(&request.target.root, operation)?;
        // The comment's file in the item's editing worktree: a refusal
        // that releases its binding has not written it.
        let comment_file = item_context(&root, request.target.kind, request.target.item_id.clone())
            .worktree
            .join(format!(
                ".manyhands/comments/{}/{}.md",
                request.target.item_id, request.comment_id
            ));
        let comment_id = request.comment_id.to_string();
        let paths = [Path::new(".manyhands/comments"), Path::new(&comment_id)];
        self.reject_pending_synchronization_target(
            &root,
            &request.target.kind,
            &request.target.item_id,
            operation,
        )?;
        let (lease, record) = self.begin_lifecycle(
            &root_repository,
            &root,
            operation,
            request.target.operation_id,
            &authoring_write_target(&request.target, &paths),
        )?;
        // As for a save: a row a call is indexing under is that call's
        // to finish. A submission whose checkpoint is proved from Git
        // does not come here: its replay goes on from the receipt, and
        // the hand-off it repairs leaves an indexing row alone. What
        // comes here is a row with no proved checkpoint that a refresh
        // has claimed, as a refresh may claim any pending row it is given
        // the ID of. The steps below would be recorded on it, and the
        // commit made, under that call.
        if record.is_pending
            && self.is_being_indexed(&root, operation, request.target.operation_id)?
        {
            drop(lease);
            // The row is the indexing call's, and so is its binding: one
            // with no binding is not a submission this build began.
            let binding = self
                .read_comment_binding(&root, request.target.operation_id)?
                .ok_or_else(comment_publication::recovery_error)?;
            return Ok(LocalCommentCheckpointOutcome::IndexPending {
                context: item_context(&root, request.target.kind, request.target.item_id),
                checkpoint: LocalCheckpoint::NoChange,
                binding,
            });
        }
        let effects = CallEffects::default();
        // Before the publication binding is recorded: a refusal leaves
        // nothing for the row to owe.
        if let Err(error) = refuse_closed_ticket(
            self,
            &root_repository,
            &root,
            operation,
            &request.target,
            record,
        ) {
            return self.finish_authoring_lifecycle(&root, operation, record, &effects, Err(error));
        }
        let mut known_checkpoint = None;
        let mut retained_binding = None;
        // Set when the call stops for an identity with the comment file
        // absent.
        let mut unwritten = false;
        let result = (|| {
            if !matches!(request.target.intent, ContextIntent::Edit) {
                return Err(authoring_error(
                    operation,
                    &request.target.root,
                    RepositoryErrorKind::MissingAuthoringTarget,
                    "comment submission requires an edit target",
                ));
            }
            // Only a new row is given a new binding row.
            if release_unwritten && record.is_new {
                self.refuse_unknown_comment_parent(&root_repository, &root, &request)?;
            }
            retained_binding =
                Some(self.bind_comment_publication(&root_repository, &root, &request, record)?);
            if matches!(
                record.completed_step,
                Some(
                    LocalStep::CommentCheckpointIntent
                        | LocalStep::AuthoringCheckpointObserved
                        | LocalStep::AuthoritativeObserved
                )
            ) {
                return Err(comment_publication::recovery_error());
            }
            let context = match self.prepare_context_unlocked(
                AuthoringTarget {
                    root: request.target.root,
                    kind: request.target.kind,
                    item_id: request.target.item_id,
                    intent: ContextIntent::Edit,
                    operation_id: request.target.operation_id,
                },
                Some(record),
                &effects,
            )? {
                ContextProvisionOutcome::Created(context)
                | ContextProvisionOutcome::Reused(context)
                | ContextProvisionOutcome::IndexPending { context } => context,
            };
            // A whole editing context is reusable by any later operation.
            effects.undone();
            let binding = retained_binding
                .as_ref()
                .ok_or_else(comment_publication::recovery_error)?;
            let repository = Repository::open(&context.worktree)
                .map_err(|_| comment_publication::recovery_error())?;
            let head = repository
                .head()
                .and_then(|head| head.peel_to_commit())
                .map_err(|_| comment_publication::recovery_error())?;
            if head.id() != binding.pre_checkpoint_oid {
                return Err(comment_publication::recovery_error());
            }
            if !record.is_new && self.comment_checkpoint_candidate_exists(&root, binding)? {
                return Err(comment_publication::recovery_error());
            }
            self.reject_pending_synchronization_merge(&context, operation)?;
            let context_content = canonical_context_at(&context.worktree, operation)?;
            if !context_content
                .items
                .iter()
                .any(|item| authoring_item_matches(item, &context))
            {
                return Err(authoring_error(
                    operation,
                    &context.root,
                    RepositoryErrorKind::MissingAuthoringTarget,
                    "the selected context does not contain the requested canonical item",
                ));
            }
            if let Some(parent_id) = &request.parent_id
                && !context_content.items.iter().any(|item| {
                    matches!(item, canonical::CanonicalItem::Comment(comment)
                    if &comment.id == parent_id && comment.item_id == context.item_id)
                })
            {
                return Err(authoring_error(
                    operation,
                    &context.root,
                    RepositoryErrorKind::MissingAuthoringTarget,
                    "the requested parent is not a conforming comment for the selected item",
                ));
            }
            let path = PathBuf::from(format!(
                ".manyhands/comments/{}/{}.md",
                context.item_id, request.comment_id
            ));
            let existing_comment_paths =
                canonical_comment_paths_for_id(&context.worktree, &request.comment_id, operation)?;
            if canonical_context_has_item_id(&context_content, &request.comment_id)
                && (existing_comment_paths.len() != 1 || existing_comment_paths[0] != path)
            {
                return Err(authoring_error(
                    operation,
                    &context.root,
                    RepositoryErrorKind::OccupiedItemPath,
                    "the comment ID already exists at a different path",
                ));
            }

            validate_safe_owned_parent(&context.worktree, &path, operation, &context.root)?;
            if record.is_new && !creation_destination_is_safe(&request.expected_destination) {
                return Err(authoring_error(
                    operation,
                    &context.root,
                    RepositoryErrorKind::OperationMismatch,
                    "comment creation requires a missing destination observation",
                ));
            }
            if record.is_new {
                ensure_expected_owned_observation(
                    &context.worktree,
                    &path,
                    &request.expected_destination,
                    operation,
                    &context,
                )?;
            }
            let exists = owned_file_exists(&context.worktree, &path, operation, &context.root)?;
            if !exists
                && matches!(
                    record.completed_step,
                    Some(
                        LocalStep::CommentDestinationPrepared
                            | LocalStep::AuthoringDestinationObserved
                    )
                )
            {
                return Err(comment_publication::recovery_error());
            }
            // The keys a new comment holds besides its own, which a file a
            // retry finds must hold exactly.
            let intended_unknown = comment_publication::intended_unknown(metadata);
            let mut comment = if exists {
                let canonical::CanonicalItem::Comment(comment) =
                    read_owned_item(&context.worktree, &path, operation, &context.root)?
                else {
                    return Err(authoring_error(
                        operation,
                        &context.root,
                        RepositoryErrorKind::OccupiedItemPath,
                        "the comment path is occupied by a different canonical item",
                    ));
                };
                if comment.id != request.comment_id
                    || comment.item_id != context.item_id
                    || comment.parent_id != request.parent_id
                    || comment.body != request.body
                    || comment.unknown != intended_unknown
                {
                    return Err(authoring_error(
                        operation,
                        &context.root,
                        RepositoryErrorKind::OccupiedItemPath,
                        "the comment path is occupied by different content",
                    ));
                }
                comment
            } else {
                canonical::Comment {
                    id: request.comment_id.clone(),
                    item_id: context.item_id.clone(),
                    parent_id: request.parent_id.clone(),
                    created_at: match retained_binding
                        .as_ref()
                        .and_then(|binding| binding.created_at.as_deref())
                    {
                        Some(time) => time
                            .parse::<i128>()
                            .ok()
                            .and_then(|time| OffsetDateTime::from_unix_timestamp_nanos(time).ok())
                            .ok_or_else(comment_publication::recovery_error)?,
                        None => OffsetDateTime::now_utc(),
                    },
                    created_by: None,
                    body: request.body.clone(),
                    unknown: intended_unknown.clone(),
                }
            };
            let creation_time = comment.created_at.unix_timestamp_nanos().to_string();
            if retained_binding
                .as_ref()
                .and_then(|binding| binding.created_at.as_deref())
                .is_some_and(|time| time != creation_time)
            {
                return Err(comment_publication::recovery_error());
            }
            let serialize = |comment: &canonical::Comment| {
                canonical::serialize_item(&canonical::CanonicalItem::Comment(comment.clone()))
                    .map_err(|problem| {
                        authoring_error(
                            operation,
                            &context.root,
                            RepositoryErrorKind::InvalidPath,
                            problem.message,
                        )
                    })
            };
            let serialized = serialize(&comment)?;
            if !record.is_new {
                ensure_replayed_owned_destination(
                    &context.worktree,
                    &path,
                    serialized.as_bytes(),
                    &request.expected_destination,
                    operation,
                    &context,
                )?;
            }
            let mut context_sources = Vec::new();
            collect_canonical_sources(&context.worktree, &mut context_sources, operation)?;
            if !exists {
                context_sources.push((path.clone(), serialized.clone()));
            }
            // Only a problem of what the comment depends on refuses it.
            // Amended 2026-10-30 by C4 (dogfooding): any problem in the
            // context refused every comment, a plain document's missing
            // front matter among them.
            let dependencies = comment_dependency_paths(
                &context_sources,
                &path,
                &context,
                &request.comment_id,
                request.parent_id.as_ref(),
            );
            let validated = canonical::validate_context(context_sources);
            if validated
                .problems
                .iter()
                .any(|problem| dependencies.contains(&problem.path))
            {
                return Err(authoring_error(
                    operation,
                    &context.root,
                    RepositoryErrorKind::MissingAuthoringTarget,
                    "the selected context contains nonconforming canonical content",
                ));
            }
            if !validated.items.iter().any(|item| {
                matches!(item, canonical::CanonicalItem::Comment(comment)
                if comment.id == request.comment_id
                    && comment.item_id == context.item_id
                    && comment.parent_id == request.parent_id
                    && comment.body == request.body)
            }) {
                return Err(authoring_error(
                    operation,
                    &context.root,
                    RepositoryErrorKind::MissingAuthoringTarget,
                    "the submitted comment is not conforming in the selected context",
                ));
            }

            let repository = Repository::open(&context.worktree).map_err(|error| {
                RepositoryError::git(operation, Some(context.root.clone()), error)
            })?;
            let config = repository.config().map_err(|error| {
                RepositoryError::git(operation, Some(context.root.clone()), error)
            })?;
            let effective_config = effective_config.unwrap_or(&config);
            let Some((identity, _)) =
                resolve_identity(&config, effective_config, &context.worktree, operation)?
            else {
                unwritten = !exists;
                return Ok(LocalCommentCheckpointOutcome::IdentityRequired { context });
            };
            if !exists {
                // A new comment names the author it was given, or else the
                // identity that checkpoints it. A file already there keeps
                // the author it was written with, so a retry under another
                // identity or author rewrites nothing.
                comment.created_by = Some(match &author {
                    Some(author) => author.as_str().to_owned(),
                    None => format!("{} <{}>", identity.name, identity.email),
                });
                let serialized = serialize(&comment)?;
                effects.begin();
                self.check_failure(FailurePoint::BeforeItemWrite, operation, &context.root)?;
                let binding = retained_binding
                    .as_mut()
                    .ok_or_else(comment_publication::recovery_error)?;
                self.store_comment_creation_time(&root, binding, &creation_time)?;
                binding.created_at = Some(creation_time.clone());
                self.advance_lifecycle(
                    &root,
                    operation,
                    record,
                    LocalStep::CommentDestinationPrepared,
                )?;
                self.check_failure(
                    FailurePoint::CommentAfterDestinationPrepared,
                    operation,
                    &root,
                )?;
                ensure_safe_owned_parent(&context.worktree, &path, operation, &context.root)?;
                write_owned_document(
                    &context.worktree,
                    &path,
                    serialized.as_bytes(),
                    operation,
                    &context.root,
                )?;
                self.advance_lifecycle(
                    &context.root,
                    operation,
                    record,
                    LocalStep::AuthoringDestinationObserved,
                )?;
            }
            effects.begin();
            // The existing injected precommit stop is known not to have called
            // Git. Every later interruption is conservatively an attempted
            // checkpoint until immutable Git evidence proves the result.
            self.check_failure(FailurePoint::BeforeCheckpointCommit, operation, &root)?;
            self.advance_lifecycle(&root, operation, record, LocalStep::CommentCheckpointIntent)?;
            self.check_failure(FailurePoint::CommentAfterCheckpointIntent, operation, &root)?;
            let checkpoint = self.checkpoint_owned_paths(
                &repository,
                &context,
                &identity,
                CheckpointSpec {
                    operation,
                    subject: &format!("Checkpoint comment {}", request.comment_id),
                    added_paths: &[path.as_path()],
                    removed_source: None,
                },
            )?;
            let oid = match checkpoint {
                LocalCheckpoint::Checkpointed { commit_oid }
                | LocalCheckpoint::RefreshPending { commit_oid } => commit_oid,
                LocalCheckpoint::NoChange => repository
                    .head()
                    .and_then(|head| head.peel_to_commit())
                    .map(|commit| commit.id())
                    .map_err(|error| RepositoryError::git(operation, Some(root.clone()), error))?,
            };
            known_checkpoint = Some((context.clone(), oid));
            if !matches!(checkpoint, LocalCheckpoint::NoChange) {
                let mut binding = retained_binding
                    .clone()
                    .ok_or_else(comment_publication::recovery_error)?;
                binding.checkpoint_oid = Some(oid);
                let (receipt, time) = self.prove_comment_receipt(
                    &root,
                    &binding,
                    Some((&request.body, &intended_unknown)),
                )?;
                self.store_comment_receipt(&root, &binding, receipt.checkpoint_oid, &time)?;
                binding.created_at = Some(time);
                binding.receipt_recorded = true;
                retained_binding = Some(binding);
            }
            self.advance_lifecycle(
                &context.root,
                operation,
                record,
                LocalStep::AuthoringCheckpointObserved,
            )?;
            Ok(LocalCommentCheckpointOutcome::Saved {
                context,
                checkpoint,
                binding: retained_binding
                    .clone()
                    .ok_or_else(comment_publication::recovery_error)?,
            })
        })();
        match result {
            Ok(LocalCommentCheckpointOutcome::Saved {
                context,
                checkpoint,
                binding,
            }) if !matches!(checkpoint, LocalCheckpoint::NoChange) || record.is_pending => {
                if registered_repository_id(&self.registry_path, &root, operation)
                    .is_err_and(|error| error.kind == RepositoryErrorKind::RepositoryNotRegistered)
                {
                    let _ = self.park_comment_registration_handoff(&root, operation_id);
                    drop(lease);
                    return Ok(LocalCommentCheckpointOutcome::IndexPending {
                        context,
                        checkpoint,
                        binding,
                    });
                }
                if self
                    .handoff_post_authoritative(&root, operation, record, operation_id, lease)
                    .unwrap_or(false)
                {
                    Ok(LocalCommentCheckpointOutcome::Saved {
                        context,
                        checkpoint: checkpoint_after_refresh(checkpoint),
                        binding,
                    })
                } else {
                    Ok(LocalCommentCheckpointOutcome::IndexPending {
                        context,
                        checkpoint,
                        binding,
                    })
                }
            }
            Ok(LocalCommentCheckpointOutcome::IdentityRequired { context })
                if release_unwritten && unwritten =>
            {
                // Under the lease, so no other call under the ID takes the
                // binding up while it is released.
                let released =
                    self.release_unwritten_comment_binding(&root, record, operation_id)?;
                drop(lease);
                if !released {
                    self.complete_lifecycle(&root, operation, record)?;
                }
                Ok(LocalCommentCheckpointOutcome::IdentityRequired { context })
            }
            Ok(value) => {
                drop(lease);
                self.complete_lifecycle(&root, operation, record)?;
                Ok(value)
            }
            Err(error) => {
                if let Some((context, commit_oid)) = known_checkpoint {
                    return Ok(LocalCommentCheckpointOutcome::IndexPending {
                        context,
                        checkpoint: LocalCheckpoint::Checkpointed { commit_oid },
                        binding: retained_binding
                            .ok_or_else(comment_publication::recovery_error)?,
                    });
                }
                // With the binding's semantics, a refusal after the binding
                // row was inserted that left nothing behind releases it,
                // under the lease, as an identity stop does: no effect
                // begun, no write step, and no comment file. A release
                // its guard refuses leaves the binding, and the row is
                // settled as before; a registry that cannot be written is
                // reported, as for an identity stop.
                let unwritten = matches!(
                    comment_file.symlink_metadata(),
                    Err(missing) if missing.kind() == std::io::ErrorKind::NotFound
                );
                if release_unwritten
                    && retained_binding.is_some()
                    && effects.leave_nothing_behind(record)
                    && unwritten
                    && self.release_unwritten_comment_binding(&root, record, operation_id)?
                {
                    *released = true;
                    drop(lease);
                    return Err(error);
                }
                self.finish_authoring_lifecycle(&root, operation, record, &effects, Err(error))
            }
        }
    }

    /// Whether a call is indexing under the pending row of
    /// `operation_id`, with no lease held: the row's heartbeat is an
    /// index owner's and is fresh. Nothing is written.
    ///
    /// Two calls under one operation ID can run at once. One that finds
    /// the row so leaves it to the call at work: every step it would
    /// record sets the row's state, which takes the row out of
    /// `indexing` under its owner.
    fn is_being_indexed(
        &self,
        root: &Path,
        operation: RepositoryOperation,
        operation_id: OperationId,
    ) -> Result<bool, RepositoryError> {
        let Some(root_path) = root.to_str() else {
            return Ok(false);
        };
        // With no cache there is no row, as for the row's own beginning.
        if self.registry_path.is_dir() {
            return Ok(false);
        }
        let _cache_guard = cache_read_guard(&self.registry_path, root, operation)?;
        let connection = open_registry_read_only(&self.registry_path)
            .map_err(|error| error.for_operation(operation, root))?;
        let row = recovery::local_row(&connection, root_path, operation_id)
            .map_err(|error| RepositoryError::sqlite(error).for_operation(operation, root))?;
        Ok(row.is_some_and(|row| {
            row.standing() == recovery::LocalStanding::Pending
                && row.has_live_heartbeat(bridges::abandon::stale_heartbeat())
        }))
    }

    fn check_failure(
        &self,
        point: FailurePoint,
        operation: RepositoryOperation,
        root: &Path,
    ) -> Result<(), RepositoryError> {
        if self.should_inject(point, operation, root)? {
            return Err(RepositoryError::new(
                operation,
                Some(root.to_owned()),
                RepositoryErrorKind::InjectedFailure,
                format!("{point:?} was interrupted by a test failure hook"),
            ));
        }
        Ok(())
    }

    fn should_inject(
        &self,
        point: FailurePoint,
        operation: RepositoryOperation,
        root: &Path,
    ) -> Result<bool, RepositoryError> {
        let mut failure_point = self.failure_point.lock().map_err(|_| {
            RepositoryError::new(
                operation,
                Some(root.to_owned()),
                RepositoryErrorKind::InjectedFailure,
                "the fixed test failure state is unavailable",
            )
        })?;
        if *failure_point == Some(point) {
            *failure_point = None;
            if self.failure_exits.load(std::sync::atomic::Ordering::SeqCst) {
                // No destructor of this process runs: its leases and locks
                // are left for the operating system to release, as for a
                // process that was killed.
                std::process::exit(FAILURE_POINT_EXIT_STATUS);
            }
            Ok(true)
        } else {
            Ok(false)
        }
    }

    fn reconcile_registration(
        &self,
        repository: &Repository,
        root: &Path,
        operation: RepositoryOperation,
        publication: Publication,
    ) -> Result<(), RepositoryError> {
        self.check_failure(FailurePoint::BeforeRegistryWrite, operation, root)?;
        if let Some(hook) = self
            .registration_git_hook
            .lock()
            .map_err(|_| {
                RepositoryError::new(
                    operation,
                    Some(root.to_owned()),
                    RepositoryErrorKind::InjectedFailure,
                    "the test registration Git hook is unavailable",
                )
            })?
            .take()
        {
            hook();
        }
        reconcile_registration(self, repository, root, operation, publication)?;
        if operation == RepositoryOperation::SetPublicationRemote {
            let plan = match read_configuration(root)? {
                ConfigurationInspection::Valid(config) => config
                    .publication_remote
                    .as_deref()
                    .map(|name| RemoteRefPlan::from_configuration(name, &config.primary_branch))
                    .transpose()
                    .map_err(|_| remote::state::recovery_required())?,
                _ => None,
            };
            remote::state::with_transaction(self, root, |tx, id| {
                remote::state::configure(
                    tx,
                    id,
                    plan.as_ref(),
                    remote::state::ConfigurationChange::Plan,
                )
            })?;
        }
        Ok(())
    }

    /// Refuses a registration of `root` that holds the other publication
    /// setting than `requested`, with `PublicationSettingDiffers`. A root that
    /// is not registered holds none. It reads the registry afresh, and is
    /// called with the repository's lease held, so that two enables racing
    /// for one root cannot both go on with a setting neither compared (R-5).
    pub(crate) fn require_publication_setting(
        &self,
        root: &Path,
        operation: RepositoryOperation,
        requested: Publication,
    ) -> Result<(), RepositoryError> {
        let key = registry_root_key(root, operation)?;
        let _cache_guard = cache_read_guard(&self.registry_path, root, operation)?;
        let connection = self
            .open_migrated_registry(operation)
            .map_err(|error| error.for_operation(operation, root))?;
        let stored = publication::of(&connection, key)
            .map_err(|error| RepositoryError::sqlite(error).for_operation(operation, root))?;
        match stored {
            Some(stored) if stored != requested => Err(publication_setting_differs(
                operation, root, stored, requested,
            )),
            _ => Ok(()),
        }
    }

    fn begin_lifecycle(
        &self,
        repository: &Repository,
        root: &Path,
        operation: RepositoryOperation,
        operation_id: OperationId,
        target: &str,
    ) -> Result<(RepositoryLease, RecoveryRecord), RepositoryError> {
        self.begin_lifecycle_reaching(
            repository,
            root,
            operation,
            operation_id,
            target,
            recovery::CallReach::OwnItem,
        )
    }

    /// `begin_lifecycle`, for a call that reached as far as `reach` says
    /// before it began; see `recovery::CallReach`.
    fn begin_lifecycle_reaching(
        &self,
        repository: &Repository,
        root: &Path,
        operation: RepositoryOperation,
        operation_id: OperationId,
        target: &str,
        reach: recovery::CallReach,
    ) -> Result<(RepositoryLease, RecoveryRecord), RepositoryError> {
        // Another operation's row in the way is waited for while its holder
        // works: the lease is let go, and the begin's registry transaction
        // has ended, before the wait sleeps, and both are taken again for
        // the next look. Nothing a peer needs to finish is held meanwhile.
        //
        // A call checked against other items before it began is not: its
        // check was made before the peer's own change reached the index,
        // and a wait that saw the peer finish would go on with it. It is
        // answered at once, and the request, sent again, is checked anew.
        let mut wait = match reach {
            recovery::CallReach::OwnItem => self.start_wait(),
            recovery::CallReach::OtherItems => self.no_wait(),
        };
        loop {
            // A lease that cannot be taken in time is waited for as the row
            // of a live holder is, when one is at work; see `waited`.
            let begun = coordination::repository_lease_waiting(
                repository,
                root,
                operation,
                self.lease_wait,
            )
            .and_then(|lease| {
                self.begin_lifecycle_record_reaching(root, operation, operation_id, target, reach)
                    .map(|record| (lease, record))
            });
            match begun {
                Ok(begun) => return Ok(begun),
                Err(error) => match self.waited(root, &mut wait, error) {
                    blocker::Waited::Again => {}
                    blocker::Waited::Refused(error) => return Err(error),
                },
            }
        }
    }

    fn begin_lifecycle_record(
        &self,
        root: &Path,
        operation: RepositoryOperation,
        operation_id: OperationId,
        target: &str,
    ) -> Result<RecoveryRecord, RepositoryError> {
        self.begin_lifecycle_record_reaching(
            root,
            operation,
            operation_id,
            target,
            recovery::CallReach::OwnItem,
        )
    }

    fn begin_lifecycle_record_reaching(
        &self,
        root: &Path,
        operation: RepositoryOperation,
        operation_id: OperationId,
        target: &str,
        reach: recovery::CallReach,
    ) -> Result<RecoveryRecord, RepositoryError> {
        // Preserve authoritative local-Git behavior when the optional cache is unavailable.
        if self.registry_path.is_dir() {
            return Ok(RecoveryRecord {
                id: 0,
                is_new: true,
                is_pending: false,
                completed_step: None,
            });
        }
        let _cache_guard =
            cache_write_guard_waiting(&self.registry_path, root, operation, self.index_lock_wait)?;
        let mut connection = self
            .open_migrated_registry(operation)
            .map_err(|error| error.for_operation(operation, root))?;
        let record = recovery::begin_or_reconcile_operation_reaching(
            &mut connection,
            root,
            operation,
            operation_id,
            target,
            self.clock.now().unix_timestamp(),
            reach,
        )
        .map_err(|error| error.for_operation(operation, root))?;
        Ok(record)
    }

    /// Marks the local rows the call on this thread took up as left by a
    /// call that has answered, so that no later refusal names one of them
    /// as the holder of a lease it does not hold. Best effort: a registry
    /// that cannot be written in time leaves the rows as they were.
    pub(super) fn mark_call_rows_returned(&self, root: &Path) {
        let rows = recovery::take_call_rows();
        if rows.is_empty() {
            return;
        }
        let operation = RepositoryOperation::Read;
        let Ok(_guard) =
            cache_write_guard_waiting(&self.registry_path, root, operation, self.index_lock_wait)
        else {
            return;
        };
        if let Ok(connection) = self.open_migrated_registry(operation) {
            let _ = recovery::mark_calls_returned(&connection, &rows);
        }
    }

    fn complete_lifecycle(
        &self,
        root: &Path,
        operation: RepositoryOperation,
        record: RecoveryRecord,
    ) -> Result<(), RepositoryError> {
        if record.id == 0 {
            return Ok(());
        }
        let _cache_guard = cache_write_guard(&self.registry_path, root, operation)?;
        let connection = self
            .open_migrated_registry(operation)
            .map_err(|error| error.for_operation(operation, root))?;
        advance_after_observation(&connection, record.id, "completed", None, None)
            .map_err(|error| error.for_operation(operation, root))
    }

    /// Closes the row a call began and left nothing behind for, so a repeat
    /// of the same operation ID begins again instead of replaying.
    fn discard_lifecycle(
        &self,
        root: &Path,
        operation: RepositoryOperation,
        record: RecoveryRecord,
    ) -> Result<(), RepositoryError> {
        if record.id == 0 {
            return Ok(());
        }
        let _cache_guard = cache_write_guard(&self.registry_path, root, operation)?;
        let connection = self
            .open_migrated_registry(operation)
            .map_err(|error| error.for_operation(operation, root))?;
        discard_operation(&connection, record.id)
            .map_err(|error| error.for_operation(operation, root))
    }

    /// Closes the row a rejected call began, unless that call left an effect.
    fn settle_rejected_lifecycle<T>(
        &self,
        root: &Path,
        operation: RepositoryOperation,
        record: RecoveryRecord,
        effects: &CallEffects,
        result: Result<T, RepositoryError>,
    ) -> Result<T, RepositoryError> {
        if result.is_err() && effects.leave_nothing_behind(record) {
            self.discard_lifecycle(root, operation, record)?;
        }
        result
    }

    fn finish_authoring_lifecycle<T>(
        &self,
        root: &Path,
        operation: RepositoryOperation,
        record: RecoveryRecord,
        effects: &CallEffects,
        result: Result<T, RepositoryError>,
    ) -> Result<T, RepositoryError> {
        match result {
            Ok(value) => {
                self.complete_lifecycle(root, operation, record)?;
                Ok(value)
            }
            Err(error) if effects.leave_nothing_behind(record) => {
                self.discard_lifecycle(root, operation, record)?;
                Err(error)
            }
            Err(error)
                if self.is_definite_authoring_rejection(record, operation, root, &error)? =>
            {
                self.complete_lifecycle(root, operation, record)?;
                Err(error)
            }
            Err(error) => Err(error),
        }
    }

    fn is_definite_authoring_rejection(
        &self,
        record: RecoveryRecord,
        operation: RepositoryOperation,
        root: &Path,
        error: &RepositoryError,
    ) -> Result<bool, RepositoryError> {
        if record.id == 0
            || !matches!(
                error.kind,
                RepositoryErrorKind::InvalidPath
                    | RepositoryErrorKind::OperationMismatch
                    | RepositoryErrorKind::ExternalChange
                    | RepositoryErrorKind::MissingAuthoringTarget
                    | RepositoryErrorKind::OccupiedItemPath
                    | RepositoryErrorKind::MismatchedAuthoringContext
                    | RepositoryErrorKind::InvalidIdentity
                    // What a repair is refused for. Each is decided while
                    // no call under the operation has recorded a write.
                    | RepositoryErrorKind::NotRepairable
                    | RepositoryErrorKind::AmbiguousIdentity
                    | RepositoryErrorKind::InvalidItemSource
            )
        {
            return Ok(false);
        }
        let _cache_guard = cache_write_guard(&self.registry_path, root, operation)?;
        let connection = self
            .open_migrated_registry(operation)
            .map_err(|error| error.for_operation(operation, root))?;
        let step: Option<Option<String>> = connection
            .query_row(
                "SELECT completed_step FROM operation_records WHERE id = ?1",
                [record.id],
                |row| row.get(0),
            )
            .optional()
            .map_err(RepositoryError::sqlite)
            .map_err(|error| error.for_operation(operation, root))?;
        Ok(matches!(step, Some(None)))
    }

    /// Runs `change`, a write or removal of an owned file, after recording
    /// that it is about to change the file, so that a row whose file may
    /// have been written is never step-less. A refusal of the repeat then
    /// leaves the row pending instead of closing it as rejected. When the
    /// change is refused for its path before it touches anything, the
    /// intent is taken back and the row is as it was.
    fn with_write_intent(
        &self,
        root: &Path,
        operation: RepositoryOperation,
        record: RecoveryRecord,
        change: impl FnOnce() -> Result<(), RepositoryError>,
    ) -> Result<(), RepositoryError> {
        if record.id == 0 {
            return change();
        }
        let _cache_guard = cache_write_guard(&self.registry_path, root, operation)?;
        let connection = self
            .open_migrated_registry(operation)
            .map_err(|error| error.for_operation(operation, root))?;
        let recorded = recovery::record_write_intent(&connection, record.id)
            .map_err(|error| error.for_operation(operation, root))?;
        // The registry's lock is not held while the file system is.
        drop(_cache_guard);
        let result = change();
        if recorded
            && let Err(error) = &result
            && matches!(
                error.kind,
                RepositoryErrorKind::InvalidPath | RepositoryErrorKind::ExternalChange
            )
        {
            let _cache_guard = cache_write_guard(&self.registry_path, root, operation)?;
            recovery::withdraw_write_intent(&connection, record.id)
                .map_err(|error| error.for_operation(operation, root))?;
        }
        result
    }

    fn advance_lifecycle(
        &self,
        root: &Path,
        operation: RepositoryOperation,
        record: RecoveryRecord,
        step: LocalStep,
    ) -> Result<(), RepositoryError> {
        if record.id == 0 {
            return Ok(());
        }
        let follows_an_owned_write = match step {
            LocalStep::AuthoringDestinationObserved
            | LocalStep::DocumentDestinationObserved
            | LocalStep::DocumentMoveObserved
            | LocalStep::AuthoringCheckpointObserved => true,
            // Each of a comment's own steps is recorded before the write
            // it names, or with no write. So is an authoring write's intent.
            LocalStep::AuthoringWriteIntent
            | LocalStep::CommentDestinationPrepared
            | LocalStep::CommentCheckpointIntent
            | LocalStep::CommentRegistrationPending
            | LocalStep::BranchObserved
            | LocalStep::WorktreeObserved
            // A release's steps follow a removal, and no write of an item.
            | LocalStep::ContextWorktreeReleased
            | LocalStep::ContextBranchReleased
            | LocalStep::ContextRetirementAbsent
            | LocalStep::ContextRetirementPreserved
            | LocalStep::AuthoritativeObserved
            | LocalStep::RemoteChanged
            | LocalStep::PublicationConfigurationWritten
            | LocalStep::PublicationCommitted
            // A definition write records its intent before its commit and
            // its committed step after it.
            | LocalStep::DefinitionIntent
            | LocalStep::DefinitionCommitted
            | LocalStep::RepositoryInitialized
            | LocalStep::ConfigurationWritten
            | LocalStep::InitializationCommitted
            | LocalStep::Retry
            | LocalStep::Error
            | LocalStep::Completed
            | LocalStep::Rejected
            | LocalStep::Abandoned
            | LocalStep::LocalSyncPrepared
            // A setup's steps are recorded in the transaction that holds
            // the record, with no owned write before them.
            | LocalStep::SetupRecorded
            | LocalStep::SetupCancelRecorded => false,
        };
        if follows_an_owned_write
            && self.should_inject(
                FailurePoint::AfterOwnedWriteBeforeLifecyclePersistence,
                operation,
                root,
            )?
        {
            return Err(RepositoryError::new(
                operation,
                Some(root.to_owned()),
                RepositoryErrorKind::Sqlite,
                "the authoring lifecycle transition could not be persisted",
            ));
        }
        let _cache_guard = cache_write_guard(&self.registry_path, root, operation)?;
        let connection = self
            .open_migrated_registry(operation)
            .map_err(|error| error.for_operation(operation, root))?;
        advance_after_observation(&connection, record.id, step.as_str(), None, None)
            .map_err(|error| error.for_operation(operation, root))
    }

    fn checkpoint_owned_paths(
        &self,
        repository: &Repository,
        context: &ItemContext,
        identity: &CommitIdentity,
        spec: CheckpointSpec<'_>,
    ) -> Result<LocalCheckpoint, RepositoryError> {
        let CheckpointSpec {
            operation,
            subject,
            added_paths,
            removed_source,
        } = spec;
        self.reject_pending_synchronization_merge(context, operation)?;
        let head = repository
            .head()
            .and_then(|head| head.peel_to_commit())
            .map_err(|error| RepositoryError::git(operation, Some(context.root.clone()), error))?;
        let head_tree = head
            .tree()
            .map_err(|error| RepositoryError::git(operation, Some(context.root.clone()), error))?;
        let mut index = Index::new()
            .map_err(|error| RepositoryError::git(operation, Some(context.root.clone()), error))?;
        index
            .read_tree(&head_tree)
            .map_err(|error| RepositoryError::git(operation, Some(context.root.clone()), error))?;
        if let Some(source) = removed_source {
            index.remove_path(source).map_err(|error| {
                RepositoryError::git(operation, Some(context.root.clone()), error)
            })?;
        }
        for path in added_paths {
            add_owned_blob(
                &mut index,
                repository,
                &context.worktree,
                path,
                operation,
                &context.root,
            )?;
        }
        let tree_oid = index
            .write_tree_to(repository)
            .map_err(|error| RepositoryError::git(operation, Some(context.root.clone()), error))?;
        if tree_oid == head_tree.id() {
            // Also repair a stale owned entry left by an earlier failed index
            // write. Git is authoritative; index repair must not fail the save.
            let _ = refresh_owned_index(repository, &index, added_paths, removed_source);
            return match self.mark_checkpoint_refresh(context, operation) {
                Ok(()) => Ok(LocalCheckpoint::NoChange),
                Err(()) => Ok(LocalCheckpoint::RefreshPending {
                    commit_oid: head.id(),
                }),
            };
        }
        let tree = repository
            .find_tree(tree_oid)
            .map_err(|error| RepositoryError::git(operation, Some(context.root.clone()), error))?;
        let signature = Signature::now(&identity.name, &identity.email)
            .map_err(|error| RepositoryError::git(operation, Some(context.root.clone()), error))?;
        self.check_failure(
            FailurePoint::BeforeCheckpointCommit,
            operation,
            &context.root,
        )?;
        let commit_oid = repository
            .commit(
                Some("HEAD"),
                &signature,
                &signature,
                subject,
                &tree,
                &[&head],
            )
            .map_err(|error| RepositoryError::git(operation, Some(context.root.clone()), error))?;
        // The isolated index is the exact snapshot just committed. Do not read
        // worktree files again: an edit made since the commit must stay unstaged.
        // A foreign index.lock (or other write failure) leaves the commit intact
        // and can be repaired by a later save, including a no-change save.
        // This runs before handing off the save's existing authoring lease.
        let _ = refresh_owned_index(repository, &index, added_paths, removed_source);
        Ok(match self.mark_checkpoint_refresh(context, operation) {
            Ok(()) => LocalCheckpoint::Checkpointed { commit_oid },
            Err(()) => LocalCheckpoint::RefreshPending { commit_oid },
        })
    }

    fn reject_pending_synchronization_merge(
        &self,
        context: &ItemContext,
        operation: RepositoryOperation,
    ) -> Result<(), RepositoryError> {
        self.reject_pending_synchronization_target(
            &context.root,
            &context.kind,
            &context.item_id,
            operation,
        )
    }

    fn reject_pending_synchronization_target(
        &self,
        root: &Path,
        kind: &AuthoringKind,
        item_id: &canonical::ItemId,
        operation: RepositoryOperation,
    ) -> Result<(), RepositoryError> {
        let _cache_guard = cache_read_guard(&self.registry_path, root, operation)?;
        let connection = self
            .open_migrated_registry(operation)
            .map_err(|error| error.for_operation(operation, root))?;
        let root_path = registry_root_key(root, operation)?;
        let repository_id = connection
            .query_row(
                "SELECT id FROM repositories WHERE root_path=?1",
                [root_path],
                |row| row.get(0),
            )
            .optional()
            .map_err(|error| RepositoryError::sqlite(error).for_operation(operation, root))?;
        let Some(repository_id) = repository_id else {
            return Ok(());
        };
        if remote::state::has_pending_context_conflict(
            &connection,
            repository_id,
            authoring_kind_segment(kind),
            &item_id.to_string(),
        )
        .map_err(|error| error.for_operation(operation, root))?
        {
            return Err(authoring_error(
                operation,
                root,
                RepositoryErrorKind::RecoveryRequired,
                "an outstanding synchronization merge owns this authoring context",
            ));
        }
        Ok(())
    }

    /// Whether local work the registry holds already refuses a write of the
    /// item `item_id`: a synchronization merge that owns its context, or a
    /// pending local row in its way. Such a write is refused without a
    /// connection, and a caller that would open one first leaves it to that
    /// refusal. A pending row of `own`, the operation asking, is its retry's
    /// own and refuses nothing. A registry that cannot be read says no.
    fn local_work_refuses_write(
        &self,
        own: OperationId,
        root: &Path,
        kind: &AuthoringKind,
        item_id: &canonical::ItemId,
        operation: RepositoryOperation,
    ) -> bool {
        if self
            .reject_pending_synchronization_target(root, kind, item_id, operation)
            .is_err()
        {
            return true;
        }
        let Ok(_cache_guard) = cache_read_guard(&self.registry_path, root, operation) else {
            return false;
        };
        let Ok(connection) = self.open_migrated_registry(operation) else {
            return false;
        };
        let Ok(root_path) = registry_root_key(root, operation) else {
            return false;
        };
        let repository_id: Option<i64> = connection
            .query_row(
                "SELECT id FROM repositories WHERE root_path=?1",
                [root_path],
                |row| row.get(0),
            )
            .optional()
            .ok()
            .flatten();
        repository_id.is_some_and(|id| {
            recovery::require_no_pending_local(&connection, id, &recovery::CallScope::item(item_id))
                .is_err_and(|error| {
                    error
                        .blocker()
                        .is_none_or(|blocker| blocker.operation_id != own)
                })
        })
    }

    /// The branch record that holds the ticket (R-17), read from the
    /// registry. A repository the registry does not know has none.
    fn branch_hold_of(
        &self,
        root: &Path,
        item_id: &canonical::ItemId,
        operation: RepositoryOperation,
    ) -> Result<Option<OperationId>, RepositoryError> {
        let _cache_guard = cache_read_guard(&self.registry_path, root, operation)?;
        let connection = self
            .open_migrated_registry(operation)
            .map_err(|error| error.for_operation(operation, root))?;
        let root_path = registry_root_key(root, operation)?;
        let repository_id: Option<i64> = connection
            .query_row(
                "SELECT id FROM repositories WHERE root_path=?1",
                [root_path],
                |row| row.get(0),
            )
            .optional()
            .map_err(|error| RepositoryError::sqlite(error).for_operation(operation, root))?;
        let Some(repository_id) = repository_id else {
            return Ok(None);
        };
        closure::record::branch_hold(&connection, repository_id, item_id)
            .map_err(|error| error.for_operation(operation, root))
    }

    /// Marks the context a checkpoint committed to, and only it, as owed an
    /// indexing.
    fn mark_checkpoint_refresh(
        &self,
        context: &ItemContext,
        operation: RepositoryOperation,
    ) -> Result<(), ()> {
        let root = &context.root;
        self.check_failure(FailurePoint::BeforeRegistryWrite, operation, root)
            .and_then(|()| {
                mark_contexts_dirty(
                    &self.registry_path,
                    root,
                    &[ContextKey::Item(context.item_id.clone())],
                    operation,
                )
            })
            .map_err(|_| ())
    }

    /// The index hand-off of a write whose work is done and recorded:
    /// under the write's lease, the row records that the hand-off is owed
    /// and is claimed for indexing; then, with the lease let go, the index
    /// step runs. A row that records the contexts it owes (one of an item,
    /// from when it was begun) has those contexts indexed and nothing else;
    /// see `index_claimed_contexts`. A row that records none (a repository's
    /// remote or enablement, or one an older build began) has the whole
    /// repository refreshed, as before, with no snapshot of the index read
    /// after it: the answer is only whether the refresh completed. Says
    /// whether the index holds the write's work.
    fn handoff_post_authoritative(
        &self,
        root: &Path,
        operation: RepositoryOperation,
        record: RecoveryRecord,
        _operation_id: OperationId,
        lease: RepositoryLease,
    ) -> Result<bool, RepositoryError> {
        self.advance_lifecycle(root, operation, record, LocalStep::AuthoritativeObserved)?;
        if record.id == 0 {
            return Ok(false);
        }
        // The commit is made and the row owes only its hand-off, which
        // `operation resume` or the write's retry can run.
        if self.should_inject(
            FailurePoint::AfterCheckpointBeforeIndexStep,
            operation,
            root,
        )? {
            return Ok(false);
        }
        let Some((owner, owed)) = self.claim_lifecycle_indexing(root, operation, record)? else {
            return Ok(false);
        };
        let heartbeat = IndexOwnerHeartbeat::start(
            self.registry_path.clone(),
            owner.clone(),
            root.to_owned(),
            self.take_index_owner_heartbeat_hook(),
        );
        drop(lease);
        let indexed = (|| {
            let repository_id = registered_repository_id(&self.registry_path, root, operation)?;
            let (repository, root) = canonical_repository_root(root, operation)?;
            match &owed {
                Some(contexts) => self
                    .index_claimed_contexts(
                        &repository,
                        &root,
                        repository_id,
                        owner.clone(),
                        contexts,
                    )
                    .map(|outcome| outcome == IndexOutcome::Current),
                None => self
                    .refresh_repository_indexed(&repository, root, repository_id, owner.clone())
                    .map(|refreshed| refreshed == WholeRefresh::Current),
            }
        })();
        drop(heartbeat);
        self.settle_hand_off(root, owner, indexed)
    }

    /// What a hand-off answers for its index step's result, `indexed`: whether
    /// the index holds the write's work. The row of a step that failed is
    /// left `failed`, owing its hand-off still. A repository that is no longer
    /// registered has no index to hold anything, and its row completes.
    fn settle_hand_off(
        &self,
        root: &Path,
        owner: IndexOwner,
        indexed: Result<bool, RepositoryError>,
    ) -> Result<bool, RepositoryError> {
        if indexed
            .as_ref()
            .is_err_and(|error| error.kind != RepositoryErrorKind::RepositoryNotRegistered)
        {
            let _ = set_refresh_operation(&self.registry_path, owner.clone(), "failed", None, root);
        }
        match indexed {
            Ok(indexed) => Ok(indexed),
            Err(error)
                if matches!(
                    error.kind,
                    RepositoryErrorKind::InjectedFailure
                        | RepositoryErrorKind::Sqlite
                        | RepositoryErrorKind::IndexUnavailable
                ) =>
            {
                Ok(false)
            }
            Err(error) if error.kind == RepositoryErrorKind::RepositoryNotRegistered => {
                set_refresh_operation(&self.registry_path, owner, "completed", None, root)?;
                Ok(true)
            }
            Err(error) => Err(error),
        }
    }

    /// Records on the pending row of `record` that it owes an indexing of
    /// `contexts`, in place of what it recorded when it was begun (its own
    /// item's context). A command whose write reaches other contexts records
    /// them so before its commit. A row that is not pending, or not there,
    /// records nothing and is `RecoveryRequired`.
    #[cfg(test)]
    fn record_owed_contexts(
        &self,
        root: &Path,
        record: RecoveryRecord,
        contexts: &[ContextKey],
    ) -> Result<(), RepositoryError> {
        let operation = RepositoryOperation::RefreshRepository;
        let _cache_guard = cache_read_guard(&self.registry_path, root, operation)?;
        let connection = open_registry(&self.registry_path, &mut |_| {})
            .map_err(|error| error.for_operation(operation, root))?;
        if write_owed_contexts(&connection, record.id, contexts)
            .map_err(|error| RepositoryError::sqlite(error).for_operation(operation, root))?
        {
            Ok(())
        } else {
            Err(RepositoryError::new(
                operation,
                Some(root.to_owned()),
                RepositoryErrorKind::RecoveryRequired,
                "the operation's row is not pending",
            ))
        }
    }

    /// The index step of the pending row of `record` for `contexts`: the row
    /// is claimed for indexing under the repository's lease, and the step
    /// then runs with the lease let go; see `index_claimed_contexts`. With
    /// `Current` the row is complete; with `LeftDirty` it still owes its
    /// hand-off. A row another call is indexing under is `RecoveryRequired`.
    fn index_contexts(
        &self,
        root: &Path,
        record: RecoveryRecord,
        contexts: &[ContextKey],
    ) -> Result<IndexOutcome, RepositoryError> {
        let operation = RepositoryOperation::RefreshRepository;
        let (repository, root) = canonical_repository_root(root, operation)?;
        let repository_id = registered_repository_id(&self.registry_path, &root, operation)?;
        let owner = {
            let _repository_lease = repository_lease(&repository, &root, operation)?;
            let Some((owner, _)) = self.claim_lifecycle_indexing(&root, operation, record)? else {
                return Err(nonowner_error(&root));
            };
            owner
        };
        self.run_claimed_index_step(&repository, &root, repository_id, owner, contexts)
    }

    /// The hand-off of the pending row of `record`, whose write changed
    /// nothing of `context` the index does not hold already. Under the
    /// repository's lease, the basis stored for the context is checked: a
    /// stat of it, and the content of its few racy files. When it still
    /// holds and the context is not marked dirty, the row is claimed and
    /// completes with nothing observed. Otherwise the context is indexed by
    /// `index_contexts`. A completion that fails leaves the row `failed`,
    /// owing its hand-off still, as an index step that fails does.
    fn complete_hand_off_unobserved(
        &self,
        root: &Path,
        record: RecoveryRecord,
        context: ContextKey,
    ) -> Result<IndexOutcome, RepositoryError> {
        let operation = RepositoryOperation::RefreshRepository;
        let (repository, root) = canonical_repository_root(root, operation)?;
        let repository_id = registered_repository_id(&self.registry_path, &root, operation)?;
        {
            let _repository_lease = repository_lease(&repository, &root, operation)?;
            let stored = stored_context_basis(&self.registry_path, &root, repository_id, &context)?;
            let unmoved = discovery::listed_context(&root, &context)
                .zip(stored)
                .is_some_and(|(listed, (basis, indexed_at))| {
                    discovery::basis_holds(&repository, &root, &listed, &basis, indexed_at)
                });
            if unmoved {
                let Some((owner, _)) = self.claim_lifecycle_indexing(&root, operation, record)?
                else {
                    return Err(nonowner_error(&root));
                };
                // The completion is this step's one index transaction.
                let completed = self
                    .check_failure(FailurePoint::BeforeIndexTransactionCommit, operation, &root)
                    .and_then(|()| complete_index_step(&self.registry_path, &root, owner.clone()));
                if let Err(error) = completed {
                    let _ =
                        set_refresh_operation(&self.registry_path, owner, "failed", None, &root);
                    return Err(error);
                }
                return Ok(IndexOutcome::Current);
            }
        }
        self.index_contexts(&root, record, &[context])
    }

    /// The index step of a synchronization's hand-off (P-4), under the
    /// refresh row of `request`'s ID with the hand-off `target`: the row is
    /// begun, owing `context`, the one the synchronization changed or
    /// published, or the pending one is taken up; then, with the lease let
    /// go, that context alone is indexed. `changed`, the contexts the
    /// synchronization's own local update moved, are indexed with no basis
    /// check (`index_contexts`). With none, the context is indexed only when
    /// its basis no longer holds or it is marked dirty, and otherwise the
    /// row completes with nothing observed (`complete_hand_off_unobserved`).
    /// Says whether the index holds what the synchronization changed: `false`
    /// while the row still owes its hand-off.
    fn index_synchronization_hand_off(
        &self,
        request: RefreshRepositoryRequest,
        target: &str,
        context: ContextKey,
        changed: &[ContextKey],
    ) -> Result<bool, RepositoryError> {
        let operation = RepositoryOperation::RefreshRepository;
        self.require_index_available(operation, Some(&request.root))?;
        let (repository, root) = canonical_repository_root(&request.root, operation)?;
        let record = {
            let _repository_lease = repository_lease(&repository, &root, operation)?;
            registered_repository_id(&self.registry_path, &root, operation)?;
            let _cache_guard = cache_write_guard(&self.registry_path, &root, operation)?;
            let mut connection = self
                .open_migrated_registry(operation)
                .map_err(|error| error.for_operation(operation, &root))?;
            begin_or_reconcile_operation(
                &mut connection,
                &root,
                operation,
                request.operation_id,
                target,
                self.clock.now().unix_timestamp(),
            )
            .map_err(|error| error.for_operation(operation, &root))?
        };
        // The row is begun and owes only its hand-off, which the
        // synchronization's resume or retry runs.
        if self.should_inject(
            FailurePoint::AfterCheckpointBeforeIndexStep,
            operation,
            &root,
        )? {
            return Ok(false);
        }
        let indexed = if changed.is_empty() {
            self.complete_hand_off_unobserved(&root, record, context)
        } else {
            self.index_contexts(&root, record, changed)
        };
        indexed.map(|outcome| outcome == IndexOutcome::Current)
    }

    /// `index_claimed_contexts`, with the heartbeat of `owner`'s claim
    /// beating for as long as it runs. A step that fails leaves the row
    /// `failed`.
    fn run_claimed_index_step(
        &self,
        repository: &Repository,
        root: &Path,
        repository_id: i64,
        owner: IndexOwner,
        contexts: &[ContextKey],
    ) -> Result<IndexOutcome, RepositoryError> {
        let heartbeat = IndexOwnerHeartbeat::start(
            self.registry_path.clone(),
            owner.clone(),
            root.to_owned(),
            self.take_index_owner_heartbeat_hook(),
        );
        let result =
            self.index_claimed_contexts(repository, root, repository_id, owner.clone(), contexts);
        drop(heartbeat);
        if result
            .as_ref()
            .is_err_and(|error| error.kind != RepositoryErrorKind::RepositoryNotRegistered)
        {
            let _ = set_refresh_operation(&self.registry_path, owner, "failed", None, root);
        }
        result
    }

    /// The index step of a row `owner` has claimed, for the `contexts` it
    /// owes, with no lease held: see `index_observed_contexts`. It runs once
    /// more under a fresh epoch of the row when a promotion fenced the claim.
    fn index_claimed_contexts(
        &self,
        repository: &Repository,
        root: &Path,
        repository_id: i64,
        owner: IndexOwner,
        contexts: &[ContextKey],
    ) -> Result<IndexOutcome, RepositoryError> {
        self.claimed_with_reclaim(root, owner, |owner| {
            self.index_observed_contexts(repository, root, repository_id, owner, contexts)
        })
    }

    /// One pass of a write's index step (P-3).
    ///
    /// With no lease held, each of `contexts` that is still there is
    /// observed once. Then the repository's lease is taken, and each
    /// observation's basis is checked against the context as it is now: a
    /// stat, a listing only of a directory whose stat moved, and a hash of
    /// the few files modified too close to the observation for their stat
    /// to be trusted. No scan runs under the lease.
    ///
    /// Then, in one transaction:
    ///
    /// - each context that still matches is stored;
    /// - one that moved, or that changed while it was read, keeps what was
    ///   stored for it, marked dirty;
    /// - the rows of a context that is gone are deleted, so a gone context
    ///   counts as indexed.
    ///
    /// The row completes when every context is current (`Current`). When one
    /// is left dirty, the row moves to `retry` and still owes its hand-off
    /// (`LeftDirty`). A context nothing is stored for that moved has no mark
    /// to take: the row's list keeps it owed. Nothing whole-repository is
    /// touched: not the repository's `refresh_required`, nor its
    /// `refreshed_at`.
    ///
    /// A lease another call holds past its timeout leaves nothing that can
    /// be checked again. Nothing is stored and nothing deleted; every
    /// observed context is left dirty, as one that moved is. The write has
    /// committed by then, so it answers as a raced one does, its hand-off
    /// pending, not `busy`.
    fn index_observed_contexts(
        &self,
        repository: &Repository,
        root: &Path,
        repository_id: i64,
        owner: IndexOwner,
        contexts: &[ContextKey],
    ) -> Result<IndexOutcome, RepositoryError> {
        let operation = RepositoryOperation::RefreshRepository;
        let contexts = contexts.iter().collect::<BTreeSet<_>>();
        let mut activity = if contexts.contains(&ContextKey::Primary) {
            load_activity_map(&self.registry_path, root, operation)?
        } else {
            PrimaryActivityMap::default()
        };
        let mut observed = Vec::new();
        let mut gone = Vec::new();
        for &key in &contexts {
            match discovery::listed_context(root, key) {
                Some(listed) => {
                    let observation = match key {
                        ContextKey::Primary => {
                            discovery::observe_context(repository, root, &listed, &mut activity)
                        }
                        ContextKey::Item(_) => discovery::observe_context(
                            repository,
                            root,
                            &listed,
                            &mut PrimaryActivityMap::default(),
                        ),
                    };
                    observed.push((listed, observation));
                }
                None => gone.push(key),
            }
        }
        touch_refresh_index_owner(&self.registry_path, owner.clone(), root)?;
        self.run_observation_hook(operation, root)?;
        self.run_refresh_persist_hook(operation, root)?;

        let lease = match repository_lease(repository, root, operation) {
            Ok(lease) => Some(lease),
            Err(error) if error.kind == RepositoryErrorKind::RepositoryBusy => None,
            Err(error) => return Err(error),
        };
        let checked = observed
            .iter()
            .map(|(listed, observation)| {
                let current = lease.is_some()
                    && !observation.left_dirty
                    && discovery::basis_holds(
                        repository,
                        root,
                        listed,
                        &observation.basis,
                        observation.started_at_ns,
                    );
                (observation, current)
            })
            .collect::<Vec<_>>();
        let sqlite =
            |error: rusqlite::Error| RepositoryError::sqlite(error).for_operation(operation, root);
        let _cache_guard = cache_read_guard(&self.registry_path, root, operation)?;
        let mut connection = open_registry(&self.registry_path, &mut |_| {})
            .map_err(|error| error.for_operation(operation, root))?;
        let transaction = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(sqlite)?;
        require_index_owner(&transaction, owner.clone(), root)?;
        let mut moved = None;
        for (observation, current) in &checked {
            let worktree = &observation.context.worktree;
            if *current {
                persist_context_index(&transaction, repository_id, observation)
                    .map_err(|error| error.for_operation(operation, root))?;
                if !record_owned_persisted_context(&transaction, owner.clone(), worktree)
                    .map_err(|error| error.for_operation(operation, root))?
                {
                    return Err(nonowner_error(root));
                }
            } else {
                mark_context_dirty(&transaction, repository_id, worktree)
                    .map_err(|error| error.for_operation(operation, root))?;
                moved.get_or_insert(worktree.as_path());
            }
        }
        if lease.is_some() {
            for key in gone {
                delete_context_rows(&transaction, repository_id, key).map_err(sqlite)?;
            }
        }
        self.check_failure(FailurePoint::BeforeIndexTransactionCommit, operation, root)?;
        let (outcome, state) = match (&lease, moved) {
            (Some(_), None) => (IndexOutcome::Current, "completed"),
            (None, _) | (_, Some(_)) => (IndexOutcome::LeftDirty, "retry"),
        };
        if !transition_indexing(&transaction, owner, state, moved)
            .map_err(|error| error.for_operation(operation, root))?
        {
            return Err(nonowner_error(root));
        }
        transaction.commit().map_err(sqlite)?;
        Ok(outcome)
    }

    /// Claims the pending row of `record` for indexing, and reads the
    /// contexts it records it owes: `None` when it records none, and its
    /// hand-off is a refresh of the whole repository. `None` in place of
    /// the claim when another call is indexing under the row.
    ///
    /// Close, promotion and folder create never come here: they index
    /// under refresh rows of their own, which keep the whole repository's
    /// scope in the way of other calls (design decision 16), and record the
    /// contexts they owe before they claim them: an exit of a close or a
    /// promotion the contexts it and its children changed
    /// (`index_lifecycle_exit`), folder create's the primary
    /// (`refresh_contexts`). Each indexes those alone.
    fn claim_lifecycle_indexing(
        &self,
        root: &Path,
        operation: RepositoryOperation,
        record: RecoveryRecord,
    ) -> Result<Option<(IndexOwner, OwedContexts)>, RepositoryError> {
        let _cache_guard = cache_write_guard(&self.registry_path, root, operation)?;
        let connection = self
            .open_migrated_registry(operation)
            .map_err(|error| error.for_operation(operation, root))?;
        let Some(owner) = claim_indexing(
            &connection,
            record.id,
            OffsetDateTime::now_utc().unix_timestamp() - INDEX_OWNER_STALE_AFTER,
        )
        .map_err(|error| error.for_operation(operation, root))?
        else {
            return Ok(None);
        };
        let owed = recovery::recorded_owed_contexts(&connection, record.id)
            .map_err(|error| RepositoryError::sqlite(error).for_operation(operation, root))?;
        Ok(Some((owner, owed)))
    }

    /// Begins or takes up the refresh row of `operation_id` and claims it for
    /// indexing, giving the contexts the row records it owes; see
    /// `claim_lifecycle_indexing`. With `owing`, a pending row is first
    /// recorded as owing those contexts.
    fn claim_refresh_indexing(
        &self,
        root: &Path,
        operation_id: OperationId,
        target: &str,
        authored: bool,
        owing: Option<&[ContextKey]>,
    ) -> Result<Option<ClaimedRefresh>, RepositoryError> {
        let operation = RepositoryOperation::RefreshRepository;
        let _cache_guard = cache_write_guard(&self.registry_path, root, operation)?;
        let mut connection = self
            .open_migrated_registry(operation)
            .map_err(|error| error.for_operation(operation, root))?;
        let begin = if authored {
            begin_or_reconcile_operation
        } else {
            recovery::begin_or_reconcile_unauthored_operation
        };
        let record = begin(
            &mut connection,
            root,
            operation,
            operation_id,
            target,
            self.clock.now().unix_timestamp(),
        )
        .map_err(|error| error.for_operation(operation, root))?;
        let sqlite = |error| RepositoryError::sqlite(error).for_operation(operation, root);
        if let Some(contexts) = owing {
            write_owed_contexts(&connection, record.id, contexts).map_err(sqlite)?;
        }
        let Some(owner) = claim_indexing(
            &connection,
            record.id,
            self.clock.now().unix_timestamp() - INDEX_OWNER_STALE_AFTER,
        )
        .map_err(|error| error.for_operation(operation, root))?
        else {
            return Ok(None);
        };
        let owed = recovery::recorded_owed_contexts(&connection, record.id).map_err(sqlite)?;
        let retirement = connection
            .query_row(
                "SELECT action = 'retire_context' FROM operation_records WHERE id = ?1",
                [record.id],
                |row| row.get(0),
            )
            .map_err(sqlite)?;
        Ok(Some(ClaimedRefresh {
            owner,
            owed,
            retirement,
        }))
    }

    fn require_index_available(
        &self,
        operation: RepositoryOperation,
        root: Option<&Path>,
    ) -> Result<(), RepositoryError> {
        if self.index_is_unavailable()? {
            return Err(RepositoryError::new(
                operation,
                root.map(Path::to_owned),
                RepositoryErrorKind::IndexUnavailable,
                "the local repository index is unavailable until an explicit rebuild succeeds",
            ));
        }
        Ok(())
    }

    fn index_is_unavailable(&self) -> Result<bool, RepositoryError> {
        self.availability
            .lock()
            .map(|availability| matches!(*availability, IndexAvailability::Degraded))
            .map_err(|_| {
                RepositoryError::new(
                    RepositoryOperation::OpenRegistry,
                    None,
                    RepositoryErrorKind::InjectedFailure,
                    "the index availability state is unavailable",
                )
            })
    }

    fn requires_corrupt_cache_replacement(&self) -> Result<bool, RepositoryError> {
        self.availability
            .lock()
            .map(|availability| matches!(*availability, IndexAvailability::Degraded))
            .map_err(|_| {
                RepositoryError::new(
                    RepositoryOperation::OpenRegistry,
                    None,
                    RepositoryErrorKind::InjectedFailure,
                    "the index availability state is unavailable",
                )
            })
    }

    fn set_index_availability(
        &self,
        availability: IndexAvailability,
        operation: RepositoryOperation,
        root: &Path,
    ) -> Result<(), RepositoryError> {
        *self.availability.lock().map_err(|_| {
            RepositoryError::new(
                operation,
                Some(root.to_owned()),
                RepositoryErrorKind::InjectedFailure,
                "the index availability state is unavailable",
            )
        })? = availability;
        Ok(())
    }

    fn reconcile_corrupt_cache_replacement(
        &self,
        operation: RepositoryOperation,
        root: &Path,
    ) -> Result<(), RepositoryError> {
        let _cache_guard = cache_write_guard(&self.registry_path, root, operation)?;
        let availability =
            match open_registry(&self.registry_path, &mut |_| {}).and_then(|mut connection| {
                // A rebuild asks for the whole file to be read: damage that
                // opening does not meet counts as corruption. It is read
                // before migrating, whose audits turn any read error into
                // a recovery requirement.
                check_registry_integrity(&connection)?;
                migrate_registry(&mut connection)
            }) {
                Ok(()) => IndexAvailability::Ready,
                Err(error) if is_structural_sqlite_corruption(&error) => {
                    self.run_corrupt_cache_hook(
                        &self.corrupt_cache_critical_hook,
                        operation,
                        root,
                    )?;
                    self.check_failure(
                        FailurePoint::BeforeCorruptCacheReplacement,
                        operation,
                        root,
                    )?;
                    transport::trust::publish_reapproval_marker(
                        self.registry_path
                            .parent()
                            .expect("registry data directory"),
                    )
                    .map_err(|error| {
                        RepositoryError::io(operation, Some(root.to_owned()), error)
                    })?;
                    recovery::publish_remote_history_marker(
                        self.registry_path
                            .parent()
                            .expect("registry data directory"),
                    )
                    .map_err(|_| remote::state::recovery_required())?;
                    replace_corrupt_registry(&self.registry_path, root)?;
                    let mut connection = open_registry(&self.registry_path, &mut |_| {})
                        .map_err(|error| error.for_operation(operation, root))?;
                    migrate_registry(&mut connection)
                        .map_err(|error| error.for_operation(operation, root))?;
                    IndexAvailability::Ready
                }
                Err(error) => return Err(error.for_operation(operation, root)),
            };
        self.set_index_availability(availability, operation, root)
    }

    fn run_corrupt_cache_hook(
        &self,
        hook: &Mutex<Option<Box<dyn FnOnce() + Send>>>,
        operation: RepositoryOperation,
        root: &Path,
    ) -> Result<(), RepositoryError> {
        if let Some(hook) = hook
            .lock()
            .map_err(|_| {
                RepositoryError::new(
                    operation,
                    Some(root.to_owned()),
                    RepositoryErrorKind::InjectedFailure,
                    "the test corrupt-cache hook is unavailable",
                )
            })?
            .take()
        {
            hook();
        }
        Ok(())
    }

    /// Opens the registry for a call made after registry open. The
    /// registry is migrated, as registry open migrates it, only when it is
    /// not the file this service migrated last with the schema it had then
    /// (`RegistryMemo`): a file put in its place, or one whose schema has
    /// changed. Otherwise it is opened as it is, and neither its schema nor
    /// its records are audited here; what a caller reads, it audits by use
    /// (design decision 9).
    ///
    /// The caller holds the cache guard, which a replacement of the file
    /// waits for, so the file whose identity is read is the one opened.
    /// What fails to open or migrate answers as it did when every call
    /// migrated.
    fn open_migrated_registry(
        &self,
        operation: RepositoryOperation,
    ) -> Result<rusqlite::Connection, RepositoryError> {
        let memo_unavailable = || {
            RepositoryError::new(
                operation,
                None,
                RepositoryErrorKind::InjectedFailure,
                "the registry migration memo is unavailable",
            )
        };
        let mut connection = open_registry(&self.registry_path, &mut |_| {})?;
        let current = RegistryMemo::of(&connection, &self.registry_path);
        let migrated = *self.registry_memo.lock().map_err(|_| memo_unavailable())?;
        if current.is_some() && current == migrated {
            return Ok(connection);
        }
        migrate_registry(&mut connection)?;
        *self.registry_memo.lock().map_err(|_| memo_unavailable())? =
            RegistryMemo::of(&connection, &self.registry_path);
        Ok(connection)
    }

    /// A key read: `read` run on the registry as `open_migrated_registry`
    /// opens it, on a connection of its own outside a remote call and on
    /// the call's inside one (`read_in_call`). The outer `Err` is the
    /// open's failure, the inner result the read's own.
    fn read_key_registry<T>(
        &self,
        call: Option<&CallRegistry>,
        operation: RepositoryOperation,
        read: impl FnOnce(&mut rusqlite::Connection) -> Result<T, RepositoryError>,
    ) -> Result<Result<T, RepositoryError>, RepositoryError> {
        match call {
            Some(call) => self.read_in_call(call, operation, read),
            None => {
                #[cfg(test)]
                key_reads::registry_opened();
                Ok(read(&mut self.open_migrated_registry(operation)?))
            }
        }
    }

    /// `read` on the connection of the remote call `call`. A read opens it
    /// through `open_migrated_registry` when the call holds none, or when
    /// the one it holds is no longer what that would give: the registry
    /// file is not the one the call opened, or its schema is not the one
    /// this service migrated. The opened connection replaces the call's,
    /// so a file put in place of the registry during a call is migrated
    /// and read as a fresh open would. A read that fails drops the call's
    /// connection, and the next one opens afresh too.
    fn read_in_call<T>(
        &self,
        call: &CallRegistry,
        operation: RepositoryOperation,
        read: impl FnOnce(&mut rusqlite::Connection) -> Result<T, RepositoryError>,
    ) -> Result<Result<T, RepositoryError>, RepositoryError> {
        let mut held = call.held.try_borrow_mut().map_err(|_| {
            RepositoryError::new(
                operation,
                None,
                RepositoryErrorKind::InjectedFailure,
                "the call's registry connection is in use",
            )
        })?;
        let migrated = self.registry_memo.lock().ok().and_then(|memo| *memo);
        // A connection that no longer qualifies is dropped here, before the
        // open. One whose file was moved away is closed as SQLite closes a
        // moved database: no checkpoint, and the sidecars at the
        // registry's path are left alone.
        let reusable = held.take().filter(|(connection, opened)| {
            RegistryMemo::of(connection, &self.registry_path)
                .is_some_and(|current| current == *opened && Some(current) == migrated)
        });
        let (mut connection, opened) = match reusable {
            Some((connection, opened)) => (connection, Some(opened)),
            None => {
                #[cfg(test)]
                key_reads::registry_opened();
                let connection = self.open_migrated_registry(operation)?;
                // With no memo, every open migrates, and every read opens.
                let opened = RegistryMemo::of(&connection, &self.registry_path);
                (connection, opened)
            }
        };
        let result = read(&mut connection);
        if result.is_ok()
            && let Some(opened) = opened
        {
            *held = Some((connection, opened));
        }
        Ok(result)
    }

    #[doc(hidden)]
    pub fn open_at_with_registry_phase_observer(
        data_directory: &Path,
        observer: impl FnMut(RegistryConnectionPhase),
    ) -> Result<Self, RepositoryError> {
        Self::open_at_with_registry_observer(data_directory, observer)
    }

    fn open_at_with_registry_observer(
        data_directory: &Path,
        mut observer: impl FnMut(RegistryConnectionPhase),
    ) -> Result<Self, RepositoryError> {
        std::fs::create_dir_all(data_directory)
            .map_err(|error| RepositoryError::io(RepositoryOperation::OpenRegistry, None, error))?;
        let registry_path = data_directory.join(REGISTRY_FILE);
        let _cache_guard = cache_read_guard(
            &registry_path,
            data_directory,
            RepositoryOperation::OpenRegistry,
        )?;
        // Registry open migrates, and so audits the schema and the
        // unfinished records (design decision 9). The calls after it open
        // through `open_migrated_registry`, which migrates again only a
        // file that is no longer this one. The memo is of the schema the
        // migration left, taken before the audits, so a change another
        // build commits while they run is migrated by the next call; it is
        // kept only once the audits pass.
        let mut registry_memo = None;
        let availability =
            match open_registry(&registry_path, &mut observer).and_then(|mut connection| {
                migrate_registry(&mut connection)?;
                let migrated = RegistryMemo::of(&connection, &registry_path);
                #[cfg(test)]
                run_registry_open_hook(&registry_path);
                remote::state::audit_registry(&mut connection)?;
                context_retirement::record::audit_registry(&mut connection)?;
                registry_memo = migrated;
                Ok(())
            }) {
                Ok(()) => IndexAvailability::Ready,
                Err(error) if is_structural_sqlite_corruption(&error) => {
                    IndexAvailability::Degraded
                }
                Err(error) => return Err(error),
            };

        Ok(Self {
            registry_path,
            registry_memo: Mutex::new(registry_memo),
            agent_socket: std::env::var_os("SSH_AUTH_SOCK")
                .filter(|socket| !socket.is_empty())
                .map(PathBuf::from),
            remote_reservation_scope: Arc::new(()),
            availability: Mutex::new(availability),
            failure_point: Mutex::new(None),
            failure_exits: std::sync::atomic::AtomicBool::new(false),
            lifecycle_lease_hook: Mutex::new(None),
            poll_boundary_hook: Mutex::new(None),
            observation_hook: Mutex::new(None),
            refresh_persist_hook: Mutex::new(None),
            refresh_claim_hook: Mutex::new(None),
            index_owner_heartbeat_hook: Mutex::new(None),
            registration_git_hook: Mutex::new(None),
            corrupt_cache_decision_hook: Mutex::new(None),
            corrupt_cache_critical_hook: Mutex::new(None),
            rebuild_error_hook: Mutex::new(None),
            request_hook: Mutex::new(None),
            acceptance_hook: Mutex::new(None),
            identity_lock_hook: Mutex::new(None),
            factory_directory: None,
            clock: Arc::new(mutation::SystemClock),
            context_tree_validations: Mutex::new(ContextTreeValidations::default()),
            process_probe: Arc::new(liveness::SystemProbe),
            wait_policy: WaitPolicy::default(),
            lease_wait: coordination::LEASE_TIMEOUT,
            index_lock_wait: coordination::LEASE_TIMEOUT,
            sleeper: Arc::new(blocker::SystemSleeper),
        })
    }

    pub fn inspect(&self, root: &Path) -> Result<RepositoryInspection, RepositoryError> {
        self.require_index_available(RepositoryOperation::Inspect, Some(root))?;
        self.inspect_with_identity_provider(root, &mut RepositoryIdentityConfig)
    }

    pub fn enable(
        &self,
        request: EnableRepositoryRequest,
    ) -> Result<EnableRepositoryOutcome, RepositoryError> {
        self.enable_with_slug_prefix(request, None)
    }

    /// `enable`, writing `slug_prefix` to the configuration it commits as
    /// the repository's short code prefix. With none the configuration is
    /// the one `enable` writes. On a repository that is enabled already
    /// nothing writes it, so a prefix that is not the stored one is
    /// refused.
    pub(crate) fn enable_with_slug_prefix(
        &self,
        request: EnableRepositoryRequest,
        slug_prefix: Option<&str>,
    ) -> Result<EnableRepositoryOutcome, RepositoryError> {
        self.enable_direct_with(request, slug_prefix, None, None, Publication::On)
    }

    /// `enable_with_slug_prefix`, writing `remote` and `forge` to the
    /// configuration it commits as well (design R-9): a direct enable that
    /// names a publication remote or a forge writes them in its
    /// initialization commit. A remote that is missing or not eligible is
    /// refused before anything is written. With neither it is
    /// `enable_with_slug_prefix` byte for byte. On a repository that is
    /// enabled already nothing writes them, and the caller has checked that
    /// they are the configuration's.
    pub(crate) fn enable_direct_with(
        &self,
        request: EnableRepositoryRequest,
        slug_prefix: Option<&str>,
        remote: Option<&str>,
        forge: Option<&canonical::ForgeSetting>,
        publication: Publication,
    ) -> Result<EnableRepositoryOutcome, RepositoryError> {
        self.require_index_available(RepositoryOperation::Enable, Some(&request.root))?;
        self.enable_with_identity_provider(
            request,
            slug_prefix,
            remote,
            forge,
            publication,
            &mut RepositoryIdentityConfig,
        )
    }

    pub fn list_remotes(&self, root: &Path) -> Result<Vec<RemoteInfo>, RepositoryError> {
        self.require_index_available(RepositoryOperation::ListRemotes, Some(root))?;
        let (repository, root) = canonical_repository_root(root, RepositoryOperation::ListRemotes)?;
        remote_info_for(&repository, &root, RepositoryOperation::ListRemotes)
    }

    pub fn add_remote(&self, request: AddRemoteRequest) -> Result<RemoteOutcome, RepositoryError> {
        self.require_index_available(RepositoryOperation::AddRemote, Some(&request.root))?;
        let (repository, root) =
            canonical_repository_root(&request.root, RepositoryOperation::AddRemote)?;
        registry_root_key(&root, RepositoryOperation::AddRemote)?;
        let (lease, record) = self.begin_lifecycle(
            &repository,
            &root,
            RepositoryOperation::AddRemote,
            request.operation_id,
            &remote_target_matcher(
                RepositoryOperation::AddRemote,
                &request.name,
                Some(&request.url),
            ),
        )?;
        if record.is_pending
            && self.is_being_indexed(&root, RepositoryOperation::AddRemote, request.operation_id)?
        {
            drop(lease);
            return Ok(remote_left_to_its_index_owner(record));
        }
        let mut lease = Some(lease);
        let effects = CallEffects::default();
        let result = self.add_remote_recorded(
            request,
            repository,
            root.clone(),
            &mut lease,
            record,
            &effects,
        );
        self.settle_rejected_lifecycle(
            &root,
            RepositoryOperation::AddRemote,
            record,
            &effects,
            result,
        )
    }

    fn add_remote_recorded(
        &self,
        request: AddRemoteRequest,
        repository: Repository,
        root: PathBuf,
        lease: &mut Option<RepositoryLease>,
        record: RecoveryRecord,
        effects: &CallEffects,
    ) -> Result<RemoteOutcome, RepositoryError> {
        match repository.find_remote(&request.name) {
            Ok(remote) if remote.url() == Some(request.url.as_str()) => {
                if record.is_pending {
                    let changed = record.completed_step == Some(LocalStep::RemoteChanged);
                    return if self.handoff_post_authoritative(
                        &root,
                        RepositoryOperation::AddRemote,
                        record,
                        request.operation_id,
                        held_lease(lease),
                    )? {
                        Ok(if changed {
                            RemoteOutcome::Changed
                        } else {
                            RemoteOutcome::NoChange
                        })
                    } else {
                        Ok(RemoteOutcome::IndexPending {
                            authoritative: if changed {
                                RemoteChange::Changed
                            } else {
                                RemoteChange::NoChange
                            },
                        })
                    };
                }
                self.complete_lifecycle(&root, RepositoryOperation::AddRemote, record)?;
                return Ok(RemoteOutcome::NoChange);
            }
            Ok(_) => {
                self.complete_lifecycle(&root, RepositoryOperation::AddRemote, record)?;
                return Err(RepositoryError::new(
                    RepositoryOperation::AddRemote,
                    Some(root),
                    RepositoryErrorKind::RemoteNameConflict,
                    "a remote with this name already has a different fetch URL",
                ));
            }
            Err(error) if error.code() == git2::ErrorCode::NotFound => {}
            Err(error) => {
                return Err(RepositoryError::git(
                    RepositoryOperation::AddRemote,
                    Some(root),
                    error,
                ));
            }
        }
        effects.begin();
        repository
            .remote(&request.name, &request.url)
            .map_err(|error| {
                RepositoryError::git(RepositoryOperation::AddRemote, Some(root.clone()), error)
            })?;
        self.advance_lifecycle(
            &root,
            RepositoryOperation::AddRemote,
            record,
            LocalStep::RemoteChanged,
        )?;
        self.check_failure(
            FailurePoint::AfterRemoteMutation,
            RepositoryOperation::AddRemote,
            &root,
        )?;
        if self.handoff_post_authoritative(
            &root,
            RepositoryOperation::AddRemote,
            record,
            request.operation_id,
            held_lease(lease),
        )? {
            Ok(RemoteOutcome::Changed)
        } else {
            Ok(RemoteOutcome::IndexPending {
                authoritative: RemoteChange::Changed,
            })
        }
    }

    pub fn remove_remote(
        &self,
        request: RemoveRemoteRequest,
    ) -> Result<RemoteOutcome, RepositoryError> {
        let selected = &request.root;
        let name = &request.name;
        self.require_index_available(RepositoryOperation::RemoveRemote, Some(selected))?;
        let (repository, root) =
            canonical_repository_root(selected, RepositoryOperation::RemoveRemote)?;
        registry_root_key(&root, RepositoryOperation::RemoveRemote)?;
        let (lease, record) = self.begin_lifecycle(
            &repository,
            &root,
            RepositoryOperation::RemoveRemote,
            request.operation_id,
            &remote_target_matcher(RepositoryOperation::RemoveRemote, name, None),
        )?;
        if record.is_pending
            && self.is_being_indexed(
                &root,
                RepositoryOperation::RemoveRemote,
                request.operation_id,
            )?
        {
            drop(lease);
            return Ok(remote_left_to_its_index_owner(record));
        }
        let mut lease = Some(lease);
        let effects = CallEffects::default();
        let result = self.remove_remote_recorded(
            &request,
            repository,
            root.clone(),
            &mut lease,
            record,
            &effects,
        );
        self.settle_rejected_lifecycle(
            &root,
            RepositoryOperation::RemoveRemote,
            record,
            &effects,
            result,
        )
    }

    fn remove_remote_recorded(
        &self,
        request: &RemoveRemoteRequest,
        repository: Repository,
        root: PathBuf,
        lease: &mut Option<RepositoryLease>,
        record: RecoveryRecord,
        effects: &CallEffects,
    ) -> Result<RemoteOutcome, RepositoryError> {
        let name = &request.name;
        let configuration = read_configuration_for(&root, RepositoryOperation::RemoveRemote)?;
        if matches!(configuration, ConfigurationInspection::Valid(ref config) if config.publication_remote.as_deref() == Some(name))
        {
            self.complete_lifecycle(&root, RepositoryOperation::RemoveRemote, record)?;
            return Err(RepositoryError::new(
                RepositoryOperation::RemoveRemote,
                Some(root),
                RepositoryErrorKind::SelectedRemoteRemoval,
                "clear the publication remote before removing it",
            ));
        }
        self.run_lifecycle_lease_hook(LifecycleLeasePhase::RemoveRemoteUnselected);
        match repository.find_remote(name) {
            Ok(_) => {}
            Err(error) if error.code() == git2::ErrorCode::NotFound => {
                if record.is_pending {
                    let changed = record.completed_step == Some(LocalStep::RemoteChanged);
                    return if self.handoff_post_authoritative(
                        &root,
                        RepositoryOperation::RemoveRemote,
                        record,
                        request.operation_id,
                        held_lease(lease),
                    )? {
                        Ok(if changed {
                            RemoteOutcome::Changed
                        } else {
                            RemoteOutcome::NoChange
                        })
                    } else {
                        Ok(RemoteOutcome::IndexPending {
                            authoritative: if changed {
                                RemoteChange::Changed
                            } else {
                                RemoteChange::NoChange
                            },
                        })
                    };
                }
                self.complete_lifecycle(&root, RepositoryOperation::RemoveRemote, record)?;
                return Ok(RemoteOutcome::NoChange);
            }
            Err(error) => {
                return Err(RepositoryError::git(
                    RepositoryOperation::RemoveRemote,
                    Some(root),
                    error,
                ));
            }
        }
        effects.begin();
        repository.remote_delete(name).map_err(|error| {
            RepositoryError::git(RepositoryOperation::RemoveRemote, Some(root.clone()), error)
        })?;
        self.check_failure(
            FailurePoint::AfterRemoteDeletion,
            RepositoryOperation::RemoveRemote,
            &root,
        )?;
        self.advance_lifecycle(
            &root,
            RepositoryOperation::RemoveRemote,
            record,
            LocalStep::RemoteChanged,
        )?;
        self.check_failure(
            FailurePoint::AfterRemoteMutation,
            RepositoryOperation::RemoveRemote,
            &root,
        )?;
        if self.handoff_post_authoritative(
            &root,
            RepositoryOperation::RemoveRemote,
            record,
            request.operation_id,
            held_lease(lease),
        )? {
            Ok(RemoteOutcome::Changed)
        } else {
            Ok(RemoteOutcome::IndexPending {
                authoritative: RemoteChange::Changed,
            })
        }
    }

    pub fn set_publication_remote(
        &self,
        request: SetPublicationRemoteRequest,
    ) -> Result<PublicationRemoteOutcome, RepositoryError> {
        self.set_publication_remote_with(request, None, None)
    }

    /// `set_publication_remote`, with the `[forge]` table the same commit is
    /// to leave: `None` leaves it as it is, `Some(None)` removes it,
    /// `Some(Some(setting))` replaces it.
    ///
    /// With a `guard`, the change the caller planned the call from is planned
    /// again under the lease, on the configuration found there: anything but
    /// a direct commit (or nothing to do) is an `external_change` and nothing
    /// is committed, so that a request that is a pull-request one by its
    /// intent never commits to the primary.
    pub(crate) fn set_publication_remote_with(
        &self,
        request: SetPublicationRemoteRequest,
        forge: Option<Option<&canonical::ForgeSetting>>,
        guard: Option<&setup::change::Change<'_>>,
    ) -> Result<PublicationRemoteOutcome, RepositoryError> {
        let operation = RepositoryOperation::SetPublicationRemote;
        self.require_index_available(operation, Some(&request.root))?;
        let (repository, root) = canonical_repository_root(&request.root, operation)?;
        let (lease, record) = self.begin_lifecycle(
            &repository,
            &root,
            operation,
            request.operation_id,
            request.name.as_deref().unwrap_or(""),
        )?;
        // The commit, where the operation made one, is found by the
        // caller from the row's step: the head may have moved since.
        if record.is_pending && self.is_being_indexed(&root, operation, request.operation_id)? {
            drop(lease);
            return Ok(PublicationRemoteOutcome::IndexPending { commit_oid: None });
        }
        let mut lease = Some(lease);
        let effects = CallEffects::default();
        let result = self.set_publication_remote_recorded(
            request,
            forge,
            guard,
            repository,
            root.clone(),
            &mut lease,
            record,
            &effects,
        );
        self.settle_rejected_lifecycle(&root, operation, record, &effects, result)
    }

    #[allow(clippy::too_many_arguments)]
    fn set_publication_remote_recorded(
        &self,
        request: SetPublicationRemoteRequest,
        forge: Option<Option<&canonical::ForgeSetting>>,
        guard: Option<&setup::change::Change<'_>>,
        repository: Repository,
        root: PathBuf,
        lease: &mut Option<RepositoryLease>,
        record: RecoveryRecord,
        effects: &CallEffects,
    ) -> Result<PublicationRemoteOutcome, RepositoryError> {
        let operation = RepositoryOperation::SetPublicationRemote;
        let ConfigurationInspection::Valid(config) = read_configuration_for(&root, operation)?
        else {
            self.complete_lifecycle(&root, operation, record)?;
            return Err(RepositoryError::new(
                operation,
                Some(root),
                RepositoryErrorKind::InvalidConfiguration,
                "a valid Manyhands configuration is required",
            ));
        };
        if checked_out_branch(&repository, &root, operation)? != config.primary_branch {
            self.complete_lifecycle(&root, operation, record)?;
            return Err(RepositoryError::new(
                operation,
                Some(root),
                RepositoryErrorKind::WrongCheckedOutBranch,
                "the configured primary branch must be checked out",
            ));
        }
        if let Err(error) = ensure_configuration_path_clean(&repository, &root, operation) {
            self.complete_lifecycle(&root, operation, record)?;
            return Err(error);
        }
        if let Some(name) = request.name.as_deref() {
            match repository.find_remote(name) {
                Ok(_) => {}
                Err(error) if error.code() == git2::ErrorCode::NotFound => {
                    self.complete_lifecycle(&root, operation, record)?;
                    return Err(RepositoryError::new(
                        operation,
                        Some(root),
                        RepositoryErrorKind::UnavailablePublicationRemote,
                        "the selected publication remote does not exist",
                    ));
                }
                Err(error) => {
                    self.complete_lifecycle(&root, operation, record)?;
                    return Err(RepositoryError::git(operation, Some(root), error));
                }
            }
            if !publication_remote_eligible_for(&repository, &root, name, operation)? {
                self.complete_lifecycle(&root, operation, record)?;
                return Err(RepositoryError::new(
                    operation,
                    Some(root),
                    RepositoryErrorKind::InvalidPublicationRemote,
                    "the selected remote must have SSH-compatible fetch and push URLs",
                ));
            }
        }
        self.run_lifecycle_lease_hook(LifecycleLeasePhase::SetPublicationRemoteExisting);
        // What the commit leaves: the remote and, when a forge is given, the
        // `[forge]` table. With no forge this is the remote alone.
        let mut intended = config.clone();
        intended.publication_remote = request.name.clone();
        setup::intent::apply_forge(&mut intended, forge);
        let equal = intended == config;
        // A request that is a direct one by its intent, planned from a
        // configuration read before the lease, plans again from the one found
        // here: a primary that turned pull request meanwhile (a sync took a
        // collaborator's merged setup) is not committed over. A request that
        // names a mode or a forge is asked even when the file this call
        // intends is equal to the one found: it meant a direct selection,
        // which a primary now in pull-request mode is not, and the shortcut
        // below would answer it `already_applied`. A selection of a remote
        // alone has no guard and is as it was.
        if let Some(change) = guard
            && (!equal || change.integration.is_some() || change.forge.is_some())
            && !matches!(
                setup::change::path_of(&config, change),
                Ok(setup::change::ChangePath::Direct | setup::change::ChangePath::AlreadyApplied)
            )
        {
            self.complete_lifecycle(&root, operation, record)?;
            return Err(RepositoryError::new(
                operation,
                Some(root),
                RepositoryErrorKind::ExternalChange,
                "the configuration changed since the selection was planned",
            ));
        }
        if equal {
            // A selection already made may have stopped before its index
            // update, or come from a version that made none. The checks above
            // showed the file matches HEAD and the entry only lags behind it.
            publish_configuration_index(&repository, &root, operation)?;
            self.reconcile_registration(&repository, &root, operation, Publication::On)
                .map_err(|error| registry_refresh_pending(operation, &root, error))?;
            if !record.is_pending
                && (record.completed_step == Some(LocalStep::PublicationCommitted)
                    || request.name.is_some())
            {
                let commit_oid = repository
                    .head()
                    .and_then(|head| head.peel_to_commit())
                    .map_err(|error| RepositoryError::git(operation, Some(root.clone()), error))?
                    .id();
                self.complete_lifecycle(&root, operation, record)?;
                return Ok(PublicationRemoteOutcome::Changed { commit_oid });
            }
            if record.is_pending {
                let changed = record.completed_step == Some(LocalStep::PublicationCommitted);
                let commit_oid = repository
                    .head()
                    .and_then(|head| head.peel_to_commit())
                    .map_err(|error| RepositoryError::git(operation, Some(root.clone()), error))?
                    .id();
                return if self.handoff_post_authoritative(
                    &root,
                    operation,
                    record,
                    request.operation_id,
                    held_lease(lease),
                )? {
                    Ok(if changed {
                        PublicationRemoteOutcome::Changed { commit_oid }
                    } else {
                        PublicationRemoteOutcome::NoChange
                    })
                } else {
                    Ok(PublicationRemoteOutcome::IndexPending {
                        commit_oid: changed.then_some(commit_oid),
                    })
                };
            }
            self.complete_lifecycle(&root, operation, record)?;
            return Ok(PublicationRemoteOutcome::NoChange);
        }
        let local_config = repository
            .config()
            .map_err(|error| RepositoryError::git(operation, Some(root.clone()), error))?;
        let Some((identity, _)) = resolve_identity(&local_config, &local_config, &root, operation)?
        else {
            self.complete_lifecycle(&root, operation, record)?;
            return Err(RepositoryError::new(
                operation,
                Some(root),
                RepositoryErrorKind::InvalidIdentity,
                "configure user.name and user.email before changing the publication remote",
            ));
        };
        let source = canonical::serialize_repository_config(&intended).map_err(|problem| {
            RepositoryError::new(
                operation,
                Some(root.clone()),
                RepositoryErrorKind::InvalidConfiguration,
                problem.message,
            )
        })?;
        let path = root.join(canonical::CONFIG_PATH);
        let before = read_configuration_bytes(&root)
            .and_then(|bytes| bytes.ok_or_else(|| std::io::ErrorKind::NotFound.into()))
            .map_err(|error| RepositoryError::io(operation, Some(root.clone()), error))?;
        effects.begin();
        replace_bytes_atomically(&path, source.as_bytes(), &root)
            .map_err(|error| error.for_operation(operation, &root))?;
        self.advance_lifecycle(
            &root,
            operation,
            record,
            LocalStep::PublicationConfigurationWritten,
        )?;
        let result = (|| {
            let tree_id = configuration_tree(&repository, source.as_bytes(), &root, operation)?;
            let tree = repository
                .find_tree(tree_id)
                .map_err(|error| RepositoryError::git(operation, Some(root.clone()), error))?;
            let parent = repository
                .head()
                .and_then(|head| head.peel_to_commit())
                .map_err(|error| RepositoryError::git(operation, Some(root.clone()), error))?;
            let signature = Signature::now(&identity.name, &identity.email)
                .map_err(|error| RepositoryError::git(operation, Some(root.clone()), error))?;
            self.check_failure(
                FailurePoint::BeforePublicationConfigurationCommit,
                operation,
                &root,
            )?;
            repository
                .commit(
                    Some("HEAD"),
                    &signature,
                    &signature,
                    "Configure Manyhands publication remote",
                    &tree,
                    &[&parent],
                )
                .map_err(|error| RepositoryError::git(operation, Some(root.clone()), error))
        })();
        let commit_oid = match result {
            Ok(oid) => oid,
            Err(error) => {
                if let Err(restore) = replace_bytes_atomically(&path, &before, &root) {
                    return Err(rollback_incomplete_for(
                        operation,
                        &root,
                        error,
                        RestoreFailures {
                            config: Some(RestoreFileError::Repository(
                                restore.for_operation(operation, &root),
                            )),
                            exclude: None,
                            head: None,
                            branch: None,
                            directory: None,
                        },
                    ));
                }
                effects.undone();
                return Err(error);
            }
        };
        self.advance_lifecycle(&root, operation, record, LocalStep::PublicationCommitted)?;
        self.check_failure(
            FailurePoint::AfterPublicationConfigurationCommit,
            operation,
            &root,
        )?;
        publish_configuration_index(&repository, &root, operation)?;
        match self.reconcile_registration(&repository, &root, operation, Publication::On) {
            Ok(()) => {
                if self.handoff_post_authoritative(
                    &root,
                    operation,
                    record,
                    request.operation_id,
                    held_lease(lease),
                )? {
                    Ok(PublicationRemoteOutcome::Changed { commit_oid })
                } else {
                    Ok(PublicationRemoteOutcome::IndexPending {
                        commit_oid: Some(commit_oid),
                    })
                }
            }
            Err(_) => Ok(PublicationRemoteOutcome::RegistrationPending { commit_oid }),
        }
    }

    /// Use `socket` as the ssh-agent socket instead of the one in the
    /// environment. `None` means no agent.
    #[doc(hidden)]
    pub fn with_agent_socket_for_testing(mut self, socket: Option<PathBuf>) -> Self {
        self.agent_socket = socket;
        self
    }

    #[doc(hidden)]
    pub fn open_at_with_failure_point_for_testing(
        data_directory: &Path,
        failure_point: FailurePoint,
    ) -> Result<Self, RepositoryError> {
        let service = Self::open_at(data_directory)?;
        *service.failure_point.lock().map_err(|_| {
            RepositoryError::new(
                RepositoryOperation::OpenRegistry,
                None,
                RepositoryErrorKind::InjectedFailure,
                "the fixed test failure state is unavailable",
            )
        })? = Some(failure_point);
        Ok(service)
    }

    /// A service whose process ends, with `FAILURE_POINT_EXIT_STATUS`, the
    /// first time one of its calls reaches `failure_point`.
    #[doc(hidden)]
    pub fn open_at_with_exit_point_for_testing(
        data_directory: &Path,
        failure_point: FailurePoint,
    ) -> Result<Self, RepositoryError> {
        let service = Self::open_at_with_failure_point_for_testing(data_directory, failure_point)?;
        service
            .failure_exits
            .store(true, std::sync::atomic::Ordering::SeqCst);
        Ok(service)
    }

    /// Creates and enables a new repository at `request.root`.
    ///
    /// The caller must provide a trusted, non-shared parent directory. This
    /// path-based API cannot prevent another party from replacing the target
    /// between filesystem operations.
    pub fn create_and_enable(
        &self,
        request: CreateRepositoryRequest,
    ) -> Result<EnableRepositoryOutcome, RepositoryError> {
        self.create_and_enable_with_slug_prefix(request, None)
    }

    /// `create_and_enable`, with the short code prefix the new
    /// repository's configuration is to hold; see
    /// `enable_with_slug_prefix`.
    pub(crate) fn create_and_enable_with_slug_prefix(
        &self,
        request: CreateRepositoryRequest,
        slug_prefix: Option<&str>,
    ) -> Result<EnableRepositoryOutcome, RepositoryError> {
        self.require_index_available(RepositoryOperation::CreateAndEnable, Some(&request.root))?;
        canonical_configuration(
            &request.primary_branch,
            slug_prefix,
            &request.root,
            RepositoryOperation::CreateAndEnable,
        )?;
        let identity = match request.identity {
            Some(identity) => {
                validate_identity(&identity, RepositoryOperation::CreateAndEnable)?;
                identity
            }
            None => return Ok(EnableRepositoryOutcome::IdentityRequired),
        };
        let parent = request.root.parent().ok_or_else(|| {
            RepositoryError::new(
                RepositoryOperation::CreateAndEnable,
                None,
                RepositoryErrorKind::InvalidPath,
                "the selected target has no parent directory",
            )
        })?;
        let name = request.root.file_name().ok_or_else(|| {
            RepositoryError::new(
                RepositoryOperation::CreateAndEnable,
                None,
                RepositoryErrorKind::InvalidPath,
                "the selected target must name a directory",
            )
        })?;
        let parent = std::fs::canonicalize(parent)
            .map_err(|error| canonicalization_error(RepositoryOperation::CreateAndEnable, error))?;
        if !parent.is_dir() {
            return Err(RepositoryError::new(
                RepositoryOperation::CreateAndEnable,
                Some(parent),
                RepositoryErrorKind::InvalidPath,
                "the selected target parent is not a directory",
            ));
        }
        let root = parent.join(name);
        registry_root_key(&root, RepositoryOperation::CreateAndEnable)?;
        let bootstrap = bootstrap_lease(
            self.registry_path
                .parent()
                .unwrap_or_else(|| Path::new(".")),
            &root,
            RepositoryOperation::CreateAndEnable,
        )?;
        let resumes_create = self
            .recovery_inspection(&root)
            .unwrap_or_default()
            .iter()
            .any(|inspection| {
                matches!(
                    inspection,
                    RecoveryInspection::Pending {
                        operation: RepositoryOperation::CreateAndEnable,
                        operation_id: pending_id,
                        completed_step: Some(step),
                        ..
                    } if *pending_id == request.operation_id
                        && [
                            LocalStep::RepositoryInitialized,
                            LocalStep::ConfigurationWritten,
                            LocalStep::InitializationCommitted,
                        ]
                        .map(Some)
                        .contains(&LocalStep::parse(step))
                )
            });
        let record = self.begin_lifecycle_record(
            &root,
            RepositoryOperation::CreateAndEnable,
            request.operation_id,
            &request.primary_branch,
        )?;
        let mut bootstrap = Some(bootstrap);
        let effects = CallEffects::default();
        let result = self.create_and_enable_recorded(
            CreateRepositoryRequest {
                root: request.root,
                primary_branch: request.primary_branch,
                identity: None,
                operation_id: request.operation_id,
            },
            identity,
            slug_prefix,
            root.clone(),
            &mut bootstrap,
            resumes_create,
            &effects,
        );
        self.settle_rejected_lifecycle(
            &root,
            RepositoryOperation::CreateAndEnable,
            record,
            &effects,
            result,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn create_and_enable_recorded(
        &self,
        request: CreateRepositoryRequest,
        identity: CommitIdentity,
        slug_prefix: Option<&str>,
        root: PathBuf,
        bootstrap: &mut Option<BootstrapLease>,
        resumes_create: bool,
        effects: &CallEffects,
    ) -> Result<EnableRepositoryOutcome, RepositoryError> {
        if resumes_create && Repository::open(&root).is_ok() {
            let repository = Repository::open(&root).map_err(|error| {
                RepositoryError::git(
                    RepositoryOperation::CreateAndEnable,
                    Some(root.clone()),
                    error,
                )
            })?;
            let lease = repository_lease(&repository, &root, RepositoryOperation::CreateAndEnable)?;
            self.begin_lifecycle_record(
                &root,
                RepositoryOperation::CreateAndEnable,
                request.operation_id,
                &request.primary_branch,
            )?;
            drop(bootstrap.take());
            drop(lease);
            return self
                .enable_with_slug_prefix(
                    EnableRepositoryRequest {
                        root,
                        primary_branch: request.primary_branch,
                        identity: Some(identity),
                        operation_id: request.operation_id,
                    },
                    slug_prefix,
                )
                .map_err(|error| {
                    error.for_operation(RepositoryOperation::CreateAndEnable, &request.root)
                });
        }
        let created_target = match std::fs::symlink_metadata(&root) {
            Ok(metadata) if !metadata.is_dir() => {
                return Err(RepositoryError::new(
                    RepositoryOperation::CreateAndEnable,
                    Some(root),
                    RepositoryErrorKind::InvalidPath,
                    "the selected target is not a directory",
                ));
            }
            Ok(_) => {
                if std::fs::read_dir(&root)
                    .map_err(|error| {
                        RepositoryError::io(
                            RepositoryOperation::CreateAndEnable,
                            Some(root.clone()),
                            error,
                        )
                    })?
                    .next()
                    .transpose()
                    .map_err(|error| {
                        RepositoryError::io(
                            RepositoryOperation::CreateAndEnable,
                            Some(root.clone()),
                            error,
                        )
                    })?
                    .is_some()
                {
                    return Err(RepositoryError::new(
                        RepositoryOperation::CreateAndEnable,
                        Some(root),
                        RepositoryErrorKind::InvalidPath,
                        "the selected target directory is not empty",
                    ));
                }
                false
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                std::fs::create_dir(&root).map_err(|error| {
                    RepositoryError::io(
                        RepositoryOperation::CreateAndEnable,
                        Some(root.clone()),
                        error,
                    )
                })?;
                true
            }
            Err(error) => {
                return Err(RepositoryError::io(
                    RepositoryOperation::CreateAndEnable,
                    Some(root),
                    error,
                ));
            }
        };
        validate_creation_target(&root)?;
        let owned_target = created_target
            .then(|| OwnedTarget::new(&root))
            .transpose()?;
        let result = (|| {
            let injected = self.should_inject(
                FailurePoint::BeforeRepositoryInitialization,
                RepositoryOperation::CreateAndEnable,
                &root,
            )?;
            validate_creation_target(&root)?;
            if injected {
                // The hook stands for an interruption, which leaves its row.
                effects.begin();
                return Err(RepositoryError::new(
                    RepositoryOperation::CreateAndEnable,
                    Some(root.clone()),
                    RepositoryErrorKind::InjectedFailure,
                    "BeforeRepositoryInitialization was interrupted by a test failure hook",
                ));
            }
            let mut options = RepositoryInitOptions::new();
            options.initial_head(&request.primary_branch);
            effects.begin();
            Repository::init_opts(&root, &options).map_err(|error| {
                RepositoryError::git(
                    RepositoryOperation::CreateAndEnable,
                    Some(root.clone()),
                    error,
                )
            })?;
            let initialized = Repository::open(&root).map_err(|error| {
                RepositoryError::git(
                    RepositoryOperation::CreateAndEnable,
                    Some(root.clone()),
                    error,
                )
            })?;
            self.advance_lifecycle(
                &root,
                RepositoryOperation::CreateAndEnable,
                self.begin_lifecycle_record(
                    &root,
                    RepositoryOperation::CreateAndEnable,
                    request.operation_id,
                    &request.primary_branch,
                )?,
                LocalStep::RepositoryInitialized,
            )?;
            self.check_failure(
                FailurePoint::AfterRepositoryInitialization,
                RepositoryOperation::CreateAndEnable,
                &root,
            )?;
            // Serialize the handoff from path bootstrap to the common Git lease.
            let repository = initialized;
            let lease = repository_lease(&repository, &root, RepositoryOperation::CreateAndEnable)?;
            self.begin_lifecycle_record(
                &root,
                RepositoryOperation::CreateAndEnable,
                request.operation_id,
                &request.primary_branch,
            )?;
            drop(bootstrap.take());
            drop(lease);
            self.enable_with_slug_prefix(
                EnableRepositoryRequest {
                    root: root.clone(),
                    primary_branch: request.primary_branch,
                    identity: Some(identity),
                    operation_id: request.operation_id,
                },
                slug_prefix,
            )
            .map_err(|error| error.for_operation(RepositoryOperation::CreateAndEnable, &root))
        })();
        if let Err(original) = result {
            if let Some(owned_target) = owned_target
                && let Err(cleanup) = owned_target.remove_if_empty()
            {
                return Err(creation_cleanup_incomplete(&root, original, cleanup));
            }
            return Err(original);
        }
        result
    }

    #[doc(hidden)]
    pub fn enable_with_identity_config_for_testing(
        &self,
        request: EnableRepositoryRequest,
        effective_config: &mut Config,
    ) -> Result<EnableRepositoryOutcome, RepositoryError> {
        self.enable_with_identity_provider(
            request,
            None,
            None,
            None,
            Publication::On,
            &mut SuppliedIdentityConfig { effective_config },
        )
    }

    fn enable_with_identity_provider(
        &self,
        request: EnableRepositoryRequest,
        slug_prefix: Option<&str>,
        remote: Option<&str>,
        forge: Option<&canonical::ForgeSetting>,
        publication: Publication,
        identity_config: &mut impl IdentityConfigProvider,
    ) -> Result<EnableRepositoryOutcome, RepositoryError> {
        self.require_index_available(RepositoryOperation::Enable, Some(&request.root))?;
        let (repository, root) =
            canonical_repository_root(&request.root, RepositoryOperation::Enable)?;
        registry_root_key(&root, RepositoryOperation::Enable)?;
        let (lease, record) = self.begin_lifecycle(
            &repository,
            &root,
            RepositoryOperation::Enable,
            request.operation_id,
            &request.primary_branch,
        )?;
        // A creation that is taken up again comes through here too. The
        // commit named is the one checked out, as for a pending row that
        // is taken up.
        if record.is_pending
            && self.is_being_indexed(&root, RepositoryOperation::Enable, request.operation_id)?
        {
            let commit_oid = repository
                .head()
                .and_then(|head| head.peel_to_commit())
                .map_err(|error| {
                    RepositoryError::git(RepositoryOperation::Enable, Some(root.clone()), error)
                })?
                .id();
            drop(lease);
            return Ok(EnableRepositoryOutcome::IndexPending(IndexPending::new(
                commit_oid,
            )));
        }
        let mut lease = Some(lease);
        let effects = CallEffects::default();
        let result = self.enable_recorded(
            request,
            slug_prefix,
            remote,
            forge,
            publication,
            identity_config,
            repository,
            root.clone(),
            &mut lease,
            record,
            &effects,
        );
        self.settle_rejected_lifecycle(&root, RepositoryOperation::Enable, record, &effects, result)
    }

    #[allow(clippy::too_many_arguments)]
    fn enable_recorded(
        &self,
        request: EnableRepositoryRequest,
        slug_prefix: Option<&str>,
        remote: Option<&str>,
        forge: Option<&canonical::ForgeSetting>,
        publication: Publication,
        identity_config: &mut impl IdentityConfigProvider,
        repository: Repository,
        root: PathBuf,
        lease: &mut Option<RepositoryLease>,
        record: RecoveryRecord,
        effects: &CallEffects,
    ) -> Result<EnableRepositoryOutcome, RepositoryError> {
        // Under the lease: a registration made by another enable since the
        // request was checked has the setting it has, and this request goes
        // no further with the other one (R-5).
        match self.require_publication_setting(&root, RepositoryOperation::Enable, publication) {
            Err(error) if error.kind == RepositoryErrorKind::PublicationSettingDiffers => {
                return Err(error);
            }
            // A registry that cannot be read here does not stop the commit:
            // the registration's write transaction compares again (R-5, R-6).
            _ => {}
        }
        let requested_config = canonical_configuration_with(
            &request.primary_branch,
            slug_prefix,
            remote,
            forge,
            &root,
            RepositoryOperation::Enable,
        )?;
        let unborn = match repository.head() {
            Ok(_) => false,
            Err(error) if error.code() == git2::ErrorCode::UnbornBranch => true,
            Err(error) => {
                return Err(RepositoryError::git(
                    RepositoryOperation::Enable,
                    Some(root.clone()),
                    error,
                ));
            }
        };
        if unborn {
            // An unborn HEAD can coexist with other branches. Only create the
            // confirmed primary when it is absent; rollback owns no existing ref.
            match repository.find_reference(&format!("refs/heads/{}", request.primary_branch)) {
                Ok(_) => {
                    return Err(RepositoryError::new(
                        RepositoryOperation::Enable,
                        Some(root),
                        RepositoryErrorKind::WrongCheckedOutBranch,
                        "the requested primary branch is not checked out at the repository root",
                    ));
                }
                Err(error) if error.code() == git2::ErrorCode::NotFound => {}
                Err(error) => {
                    return Err(RepositoryError::git(
                        RepositoryOperation::Enable,
                        Some(root.clone()),
                        error,
                    ));
                }
            }
        } else {
            let branch = checked_out_branch(&repository, &root, RepositoryOperation::Enable)?;
            if branch != request.primary_branch {
                return Err(RepositoryError::new(
                    RepositoryOperation::Enable,
                    Some(root),
                    RepositoryErrorKind::WrongCheckedOutBranch,
                    "the requested primary branch is not checked out at the repository root",
                ));
            }
        }
        match worktree_state(&repository, &root)? {
            WorktreeState::Clean => {}
            WorktreeState::Dirty => {
                return Err(RepositoryError::new(
                    RepositoryOperation::Enable,
                    Some(root),
                    RepositoryErrorKind::DirtyWorktree,
                    "initialization requires a clean worktree",
                ));
            }
            WorktreeState::Conflicted => {
                return Err(RepositoryError::new(
                    RepositoryOperation::Enable,
                    Some(root),
                    RepositoryErrorKind::ConflictedWorktree,
                    "initialization requires a non-conflicted worktree",
                ));
            }
        }

        let configuration = read_configuration_for(&root, RepositoryOperation::Enable)?;
        match configuration {
            ConfigurationInspection::Invalid(problem) => {
                return Err(RepositoryError::new(
                    RepositoryOperation::Enable,
                    Some(root),
                    RepositoryErrorKind::InvalidConfiguration,
                    problem.message,
                ));
            }
            ConfigurationInspection::Valid(config) => {
                if config.primary_branch != request.primary_branch {
                    return Err(RepositoryError::new(
                        RepositoryOperation::Enable,
                        Some(root),
                        RepositoryErrorKind::InvalidConfiguration,
                        "the configured primary branch differs from the requested branch",
                    ));
                }
                // Nothing here writes the configuration, so a prefix that
                // is asked for and is not the one it holds would be lost.
                if let Some(requested) = slug_prefix
                    && canonical::slug_settings(&config)
                        .ok()
                        .and_then(|(stored, _)| stored)
                        .as_deref()
                        != Some(requested)
                {
                    return Err(RepositoryError::new(
                        RepositoryOperation::Enable,
                        Some(root),
                        RepositoryErrorKind::InvalidConfiguration,
                        "the configured short code prefix differs from the requested prefix",
                    ));
                }
                // A registration with publication off is made whatever the
                // remote is: nothing is published to it (R-4).
                if let Some(remote) = config.publication_remote
                    && publication == Publication::On
                    && !publication_remote_eligible(&repository, &root, &remote)?
                {
                    return Err(RepositoryError::new(
                        RepositoryOperation::Enable,
                        Some(root),
                        RepositoryErrorKind::UnavailablePublicationRemote,
                        "the configured publication remote is unavailable or ineligible",
                    ));
                }
                if matches!(
                    record.completed_step,
                    Some(LocalStep::ConfigurationWritten | LocalStep::InitializationCommitted)
                ) {
                    // This operation wrote the configuration. A prior attempt
                    // may have committed without publishing its index entry.
                    // Repair only an absent entry, from current HEAD: never
                    // regress later commits or overwrite subsequent staging.
                    let _ = refresh_missing_configuration_index(&repository, &root);
                    // The commit may have been made and the identity not
                    // installed (a failure or a kill between them): a retry
                    // that supplies one fills in a name or email the local
                    // configuration lacks, by one rename under Git's lock,
                    // touching no other setting and replacing no value: an
                    // install that finished before the step was recorded
                    // looks the same, and the value may be another
                    // program's since.
                    if record.completed_step == Some(LocalStep::ConfigurationWritten)
                        && let Some(identity) = &request.identity
                    {
                        validate_identity(identity, RepositoryOperation::Enable)?;
                        install_missing_local_identity(&repository, &root, identity)?;
                    }
                }
                ensure_worktree_exclusion(&repository, &root)?;
                if record.completed_step == Some(LocalStep::AuthoritativeObserved) {
                    let commit_oid = repository
                        .head()
                        .and_then(|head| head.peel_to_commit())
                        .map_err(|error| {
                            RepositoryError::git(
                                RepositoryOperation::Enable,
                                Some(root.clone()),
                                error,
                            )
                        })?
                        .id();
                    return if self.handoff_post_authoritative(
                        &root,
                        RepositoryOperation::Enable,
                        record,
                        request.operation_id,
                        held_lease(lease),
                    )? {
                        Ok(EnableRepositoryOutcome::AlreadyEnabled)
                    } else {
                        Ok(EnableRepositoryOutcome::IndexPending(IndexPending::new(
                            commit_oid,
                        )))
                    };
                }
                // A repository enabled in Git that this data directory
                // does not hold, enabled through another say, is
                // registered here and indexed, as after a commit.
                let newly_registered = registered_repository_id(
                    &self.registry_path,
                    &root,
                    RepositoryOperation::Enable,
                )
                .is_err_and(|error| error.kind == RepositoryErrorKind::RepositoryNotRegistered);
                self.reconcile_registration(
                    &repository,
                    &root,
                    RepositoryOperation::Enable,
                    publication,
                )?;
                if record.is_pending || newly_registered {
                    let commit_oid = repository
                        .head()
                        .and_then(|head| head.peel_to_commit())
                        .map_err(|error| {
                            RepositoryError::git(
                                RepositoryOperation::Enable,
                                Some(root.clone()),
                                error,
                            )
                        })?
                        .id();
                    return if self.handoff_post_authoritative(
                        &root,
                        RepositoryOperation::Enable,
                        record,
                        request.operation_id,
                        held_lease(lease),
                    )? {
                        Ok(EnableRepositoryOutcome::AlreadyEnabled)
                    } else {
                        Ok(EnableRepositoryOutcome::IndexPending(IndexPending::new(
                            commit_oid,
                        )))
                    };
                }
                self.complete_lifecycle(&root, RepositoryOperation::Enable, record)?;
                return Ok(EnableRepositoryOutcome::AlreadyEnabled);
            }
            ConfigurationInspection::Missing => {
                // A remote that is to be written is one this clone can
                // publish to; nothing is written for one that is not.
                if let Some(remote) = remote
                    && !publication_remote_eligible(&repository, &root, remote)?
                {
                    return Err(RepositoryError::new(
                        RepositoryOperation::Enable,
                        Some(root),
                        RepositoryErrorKind::UnavailablePublicationRemote,
                        "the publication remote is unavailable or ineligible",
                    ));
                }
            }
        }

        let (identity, write_identity) = match request.identity {
            Some(identity) => {
                validate_identity(&identity, RepositoryOperation::Enable)?;
                (identity, true)
            }
            None => {
                let local_config = repository.config().map_err(|error| {
                    RepositoryError::git(RepositoryOperation::Enable, Some(root.clone()), error)
                })?;
                let effective_config = identity_config.effective_config(
                    &repository,
                    &root,
                    RepositoryOperation::Enable,
                )?;
                let Some((identity, _)) = resolve_identity(
                    &local_config,
                    &effective_config,
                    &root,
                    RepositoryOperation::Enable,
                )?
                else {
                    self.complete_lifecycle(&root, RepositoryOperation::Enable, record)?;
                    return Ok(EnableRepositoryOutcome::IdentityRequired);
                };
                (identity, false)
            }
        };

        let config_path = root.join(canonical::CONFIG_PATH);
        let config_before = read_configuration_bytes(&root).map_err(|error| {
            RepositoryError::io(RepositoryOperation::Enable, Some(root.clone()), error)
        })?;
        let exclude_path = repository.commondir().join("info/exclude");
        let exclude_before =
            read_bytes_if_exists(&exclude_path, RepositoryOperation::Enable, &root)?;
        let original_head_target = unborn
            .then(|| snapshot_unborn_head(&repository, &root))
            .transpose()?;
        let mut created_manyhands_directory = false;
        // The identity is set in a private copy of the local configuration
        // under Git's lock on it, and installed by one rename after the
        // commit. Until then `.git/config` is not touched, so a failure has
        // nothing to restore and cannot erase what another program wrote.
        let mut local_config_edit = None;
        let result = (|| {
            effects.begin();
            if write_identity {
                local_config_edit = Some(stage_local_identity(&repository, &root, &identity)?);
            }
            if unborn {
                let reference = format!("refs/heads/{}", request.primary_branch);
                repository.set_head(&reference).map_err(|error| {
                    RepositoryError::git(RepositoryOperation::Enable, Some(root.clone()), error)
                })?;
            }
            ensure_worktree_exclusion(&repository, &root)?;
            created_manyhands_directory = prepare_configuration_parent(&root).map_err(|error| {
                RepositoryError::io(RepositoryOperation::Enable, Some(root.clone()), error)
            })?;
            self.check_failure(
                FailurePoint::BeforeConfigurationWrite,
                RepositoryOperation::Enable,
                &root,
            )?;
            write_configuration_atomically(&config_path, &requested_config, &root)?;
            self.advance_lifecycle(
                &root,
                RepositoryOperation::Enable,
                record,
                LocalStep::ConfigurationWritten,
            )?;
            let tree_id = initialization_tree(&repository, unborn, &root)?;
            let tree = repository.find_tree(tree_id).map_err(|error| {
                RepositoryError::git(RepositoryOperation::Enable, Some(root.clone()), error)
            })?;
            let signature = Signature::now(&identity.name, &identity.email).map_err(|error| {
                RepositoryError::git(RepositoryOperation::Enable, Some(root.clone()), error)
            })?;
            let parents = if unborn {
                Vec::new()
            } else {
                vec![
                    repository
                        .head()
                        .and_then(|head| head.peel_to_commit())
                        .map_err(|error| {
                            RepositoryError::git(
                                RepositoryOperation::Enable,
                                Some(root.clone()),
                                error,
                            )
                        })?,
                ]
            };
            self.check_failure(
                FailurePoint::BeforeInitializationCommit,
                RepositoryOperation::Enable,
                &root,
            )?;
            repository
                .commit(
                    Some("HEAD"),
                    &signature,
                    &signature,
                    INITIALIZATION_MESSAGE,
                    &tree,
                    &parents.iter().collect::<Vec<_>>(),
                )
                .map(|commit_oid| EnableRepositoryOutcome::Enabled { commit_oid })
                .map_err(|error| {
                    RepositoryError::git(RepositoryOperation::Enable, Some(root.clone()), error)
                })
        })();
        let commit_oid = match result {
            Ok(EnableRepositoryOutcome::Enabled { commit_oid }) => commit_oid,
            Ok(_) => unreachable!("initialization only returns an enabled commit"),
            Err(original) => {
                let rollback = restore_enablement(
                    &config_path,
                    config_before.as_deref(),
                    &exclude_path,
                    exclude_before.as_deref(),
                    created_manyhands_directory.then_some(config_path.parent().unwrap()),
                    unborn.then_some((
                        &repository,
                        original_head_target.as_deref(),
                        &request.primary_branch,
                    )),
                );
                return match rollback {
                    Ok(()) => {
                        effects.undone();
                        Err(original)
                    }
                    Err(failures) => Err(rollback_incomplete(&root, original, *failures)),
                };
            }
        };
        // The commit is authoritative, so a failure here is not rolled back:
        // the row stays pending and a retry resumes.
        if let Some(edit) = local_config_edit.take() {
            self.check_failure(
                FailurePoint::BeforeEnablementIdentityInstall,
                RepositoryOperation::Enable,
                &root,
            )?;
            edit.install()?;
        }
        // The commit is authoritative; this must stay outside the rollback
        // closure. Like save, index publication is best effort and runs under
        // our existing lease, before any post-commit interruption or handoff.
        let _ =
            refresh_configuration_index(&repository, commit_oid, IndexRefreshPolicy::ReplaceOwned);
        self.check_failure(
            FailurePoint::AfterInitializationCommit,
            RepositoryOperation::Enable,
            &root,
        )?;
        self.advance_lifecycle(
            &root,
            RepositoryOperation::Enable,
            record,
            LocalStep::InitializationCommitted,
        )?;
        match self.reconcile_registration(
            &repository,
            &root,
            RepositoryOperation::Enable,
            publication,
        ) {
            Ok(()) => {
                if self.handoff_post_authoritative(
                    &root,
                    RepositoryOperation::Enable,
                    record,
                    request.operation_id,
                    held_lease(lease),
                )? {
                    Ok(EnableRepositoryOutcome::Enabled { commit_oid })
                } else {
                    Ok(EnableRepositoryOutcome::IndexPending(IndexPending::new(
                        commit_oid,
                    )))
                }
            }
            Err(_) => Ok(EnableRepositoryOutcome::RegistrationPending { commit_oid }),
        }
    }

    #[doc(hidden)]
    pub fn inspect_with_identity_config_for_testing(
        &self,
        root: &Path,
        effective_config: &mut Config,
    ) -> Result<RepositoryInspection, RepositoryError> {
        self.inspect_with_identity_provider(root, &mut SuppliedIdentityConfig { effective_config })
    }

    fn inspect_with_identity_provider(
        &self,
        selected: &Path,
        identity_config: &mut impl IdentityConfigProvider,
    ) -> Result<RepositoryInspection, RepositoryError> {
        self.inspect_with_head_policy(
            selected,
            identity_config,
            false,
            ConfigurationReader::Unguarded,
        )
    }

    /// `inspect` for a read: a detached HEAD is reported as no head branch
    /// instead of being refused, and the configuration is taken through
    /// the guarded reader. Everything else is as `inspect` has it.
    fn inspect_reporting_detached_head(
        &self,
        root: &Path,
    ) -> Result<RepositoryInspection, RepositoryError> {
        self.inspect_with_head_policy(
            root,
            &mut RepositoryIdentityConfig,
            true,
            ConfigurationReader::Guarded,
        )
    }

    fn inspect_with_head_policy(
        &self,
        selected: &Path,
        identity_config: &mut impl IdentityConfigProvider,
        report_detached_head: bool,
        configuration_reader: ConfigurationReader,
    ) -> Result<RepositoryInspection, RepositoryError> {
        self.require_index_available(RepositoryOperation::Inspect, Some(selected))?;
        let (repository, root) = canonical_repository_root(selected, RepositoryOperation::Inspect)?;
        let head_branch = match checked_out_branch(&repository, &root, RepositoryOperation::Inspect)
        {
            Ok(branch) => Some(branch),
            Err(error)
                if report_detached_head && error.kind == RepositoryErrorKind::DetachedHead =>
            {
                None
            }
            Err(error) => return Err(error),
        };
        let local_branches = local_branches(&repository, &root)?;
        let configuration = match configuration_reader {
            ConfigurationReader::Guarded => {
                read_configuration_guarded(&root, RepositoryOperation::Inspect)?
            }
            ConfigurationReader::Unguarded => read_configuration(&root)?,
        };
        let local_config = repository.config().map_err(|error| {
            RepositoryError::git(RepositoryOperation::Inspect, Some(root.clone()), error)
        })?;
        let effective_config =
            identity_config.effective_config(&repository, &root, RepositoryOperation::Inspect)?;
        let identity = if resolve_identity(
            &local_config,
            &effective_config,
            &root,
            RepositoryOperation::Inspect,
        )?
        .is_some()
        {
            IdentityInspection::Available
        } else {
            IdentityInspection::Required
        };
        let remotes = remote_info(&repository, &root)?;

        Ok(RepositoryInspection {
            root,
            head_branch,
            local_branches,
            configuration,
            identity,
            remotes,
        })
    }

    #[doc(hidden)]
    pub fn with_registry_connection_for_testing<T>(
        &self,
        inspect: impl FnOnce(&rusqlite::Connection) -> T,
    ) -> Result<T, RepositoryError> {
        self.require_index_available(RepositoryOperation::OpenRegistry, None)?;
        let _cache_guard = cache_read_guard(
            &self.registry_path,
            self.registry_path
                .parent()
                .unwrap_or_else(|| Path::new(".")),
            RepositoryOperation::OpenRegistry,
        )?;
        let connection = open_registry(&self.registry_path, &mut |_| {})?;
        Ok(inspect(&connection))
    }

    #[doc(hidden)]
    pub fn set_observation_hook_for_testing(&self, hook: impl FnOnce() + Send + 'static) {
        *self
            .observation_hook
            .lock()
            .expect("test observation hook lock") = Some(Box::new(hook));
    }

    /// Deterministic local race boundary, available to harness=false SSH tests.
    /// The poll invokes this with no transport, registry guard or lease held.
    #[doc(hidden)]
    pub fn set_poll_boundary_hook_for_testing(
        &self,
        hook: impl FnMut(FailurePoint, Option<usize>) + Send + 'static,
    ) {
        *self.poll_boundary_hook.lock().expect("poll boundary hook") = Some(Box::new(hook));
    }

    fn poll_boundary(
        &self,
        point: FailurePoint,
        ordinal: Option<usize>,
        root: &Path,
    ) -> Result<(), RepositoryError> {
        self.check_failure(point, RepositoryOperation::RepositorySnapshot, root)?;
        if let Some(hook) = self
            .poll_boundary_hook
            .lock()
            .map_err(|_| remote::state::recovery_required())?
            .as_mut()
        {
            hook(point, ordinal);
        }
        Ok(())
    }

    #[doc(hidden)]
    pub fn set_refresh_claim_hook_for_testing(&self, hook: impl FnOnce() + Send + 'static) {
        *self
            .refresh_claim_hook
            .lock()
            .expect("test refresh-claim hook lock") = Some(Box::new(hook));
    }

    /// Both refresh observations have been captured, immediately before SQL
    /// persistence. No repository lease, cache guard or transaction is held.
    #[doc(hidden)]
    pub fn set_refresh_persist_hook_for_testing(&self, hook: impl FnOnce() + Send + 'static) {
        *self
            .refresh_persist_hook
            .lock()
            .expect("test refresh-persist hook") = Some(Box::new(hook));
    }

    #[doc(hidden)]
    pub fn set_index_owner_heartbeat_hook_for_testing(&self, hook: impl FnOnce() + Send + 'static) {
        *self
            .index_owner_heartbeat_hook
            .lock()
            .expect("test index-owner heartbeat hook lock") = Some(Box::new(hook));
    }

    fn take_index_owner_heartbeat_hook(&self) -> Option<Box<dyn FnOnce() + Send>> {
        self.index_owner_heartbeat_hook
            .lock()
            .expect("test index-owner heartbeat hook lock")
            .take()
    }

    fn run_refresh_claim_hook(&self) {
        if let Some(hook) = self
            .refresh_claim_hook
            .lock()
            .expect("test refresh-claim hook lock")
            .take()
        {
            hook();
        }
    }

    #[doc(hidden)]
    pub fn set_lifecycle_lease_hook_for_testing(
        &self,
        phase: LifecycleLeasePhase,
        hook: impl FnOnce() + Send + 'static,
    ) {
        *self
            .lifecycle_lease_hook
            .lock()
            .expect("test lifecycle lease hook lock") = Some((phase, Box::new(hook)));
    }

    fn run_lifecycle_lease_hook(&self, phase: LifecycleLeasePhase) {
        let hook = {
            let mut installed = self
                .lifecycle_lease_hook
                .lock()
                .expect("test lifecycle lease hook lock");
            match installed
                .as_ref()
                .map(|(installed_phase, _)| *installed_phase)
            {
                Some(installed_phase) if installed_phase == phase => installed.take(),
                _ => None,
            }
        };
        if let Some((_, hook)) = hook {
            hook();
        }
    }

    #[doc(hidden)]
    pub fn set_registration_git_hook_for_testing(&self, hook: impl FnOnce() + Send + 'static) {
        *self
            .registration_git_hook
            .lock()
            .expect("test registration Git hook lock") = Some(Box::new(hook));
    }

    #[doc(hidden)]
    pub fn set_corrupt_cache_decision_hook_for_testing(
        &self,
        hook: impl FnOnce() + Send + 'static,
    ) {
        *self
            .corrupt_cache_decision_hook
            .lock()
            .expect("test corrupt-cache decision hook lock") = Some(Box::new(hook));
    }

    #[doc(hidden)]
    pub fn set_corrupt_cache_critical_hook_for_testing(
        &self,
        hook: impl FnOnce() + Send + 'static,
    ) {
        *self
            .corrupt_cache_critical_hook
            .lock()
            .expect("test corrupt-cache critical hook lock") = Some(Box::new(hook));
    }

    #[doc(hidden)]
    pub fn set_rebuild_error_hook_for_testing(&self, hook: impl FnOnce() + Send + 'static) {
        *self
            .rebuild_error_hook
            .lock()
            .expect("test rebuild error hook lock") = Some(Box::new(hook));
    }

    #[cfg(unix)]
    #[doc(hidden)]
    pub fn set_owned_path_hook_for_testing(
        &self,
        relative: PathBuf,
        boundary: OwnedPathBoundary,
        hook: impl FnOnce() + Send + 'static,
    ) {
        OWNED_PATH_HOOK
            .get_or_init(|| Mutex::new(Vec::new()))
            .lock()
            .expect("test owned-path hook lock")
            .push((None, relative, boundary, Box::new(hook)));
    }

    #[cfg(unix)]
    #[doc(hidden)]
    pub fn set_owned_path_hook_for_root_for_testing(
        &self,
        root: PathBuf,
        relative: PathBuf,
        boundary: OwnedPathBoundary,
        hook: impl FnOnce() + Send + 'static,
    ) {
        OWNED_PATH_HOOK
            .get_or_init(|| Mutex::new(Vec::new()))
            .lock()
            .expect("test owned-path hook lock")
            .push((Some(root), relative, boundary, Box::new(hook)));
    }
}

/// The contexts an operation row records it owes an indexing, as its index
/// step reads them. `None` when it records none, or none this build can read:
/// its hand-off is a refresh of the whole repository.
type OwedContexts = Option<Vec<ContextKey>>;

/// What a write's index step came to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum IndexOutcome {
    /// Each context the step indexes is stored, or was gone and its rows
    /// deleted, and the row is complete.
    Current,
    /// A context moved between its observation and the store, and is left
    /// dirty. The row still owes its hand-off, as after a refresh that must
    /// be tried again (`RetryRequired`).
    LeftDirty,
}

/// What one pass of a refresh of the whole repository came to, before any
/// snapshot of the index is read to answer it.
#[derive(Clone, Debug, PartialEq, Eq)]
enum WholeRefresh {
    /// Every context is current, and the row is complete.
    Current,
    /// The context at this worktree, the first by worktree, was left dirty:
    /// the refresh is to be tried again (`RetryRequired`).
    LeftDirty(PathBuf),
}

/// What a refresh under a row's ID indexes once it has claimed the row.
#[derive(Clone, Copy)]
enum RefreshScope<'a> {
    /// The whole repository, whatever the row records.
    Whole,
    /// What the row records it owes; see `refresh_repository_as`.
    Recorded,
    /// `contexts`, which the row is recorded as owing before it is claimed.
    Owing(&'a [ContextKey]),
}

/// What a lifecycle's index step under a fresh ID came to
/// (`index_lifecycle_exit`), as folder create reads its own
/// (`FolderDiscovery`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LifecycleIndexStep {
    /// The index holds the contexts.
    Indexed,
    /// It does not, and no row is left pending under the step's ID: what
    /// the contexts owe stays marked, and any refresh that completes
    /// indexes them.
    Pending,
    /// As `Pending`, except that the step's row was not closed and may be
    /// pending still: it could not be written, or a call is at work under
    /// it. Until a call under that ID takes it up, or the call at work
    /// completes it, it refuses every other refresh.
    PendingUnderOperation,
}

/// What `close_pending_refresh` found of a refresh's row.
enum ClosedRefresh {
    /// The row has completed: the index was brought up to date under
    /// the ID, by another call.
    Completed,
    /// No row is pending under the ID: there was none, or it was closed
    /// here or before.
    NothingPending,
    /// The row is pending and a call is at work under it. It was left
    /// as it is.
    AtWork,
}

/// A row a refresh has claimed for indexing.
struct ClaimedRefresh {
    owner: IndexOwner,
    /// What the row records it owes.
    owed: OwedContexts,
    /// Whether the row is a retirement's, whose index step is its own.
    retirement: bool,
}

/// Whether the current call has begun a durable write that it has not undone.
///
/// A rejected call that began its own journal row and left nothing behind
/// completes that row, so the rejection does not block later operations. The
/// error kind and the recorded step cannot answer this: the same kinds are
/// returned before and after a write, and a step may fail to persist.
#[derive(Default)]
struct CallEffects(std::cell::Cell<bool>);

impl CallEffects {
    fn begin(&self) {
        self.0.set(true);
    }

    fn undone(&self) {
        self.0.set(false);
    }

    fn leave_nothing_behind(&self, record: RecoveryRecord) -> bool {
        record.is_new && !self.0.get()
    }
}

/// What an `add_remote` or a `remove_remote` answers for a row another
/// call is indexing under: the hand-off is that call's, and the row's
/// step says whether the operation changed the remote.
fn remote_left_to_its_index_owner(record: RecoveryRecord) -> RemoteOutcome {
    RemoteOutcome::IndexPending {
        authoritative: if record.completed_step == Some(LocalStep::RemoteChanged) {
            RemoteChange::Changed
        } else {
            RemoteChange::NoChange
        },
    }
}

fn held_lease<T>(lease: &mut Option<T>) -> T {
    lease
        .take()
        .expect("the lease is handed off at most once per call")
}

fn checkpoint_after_refresh(checkpoint: LocalCheckpoint) -> LocalCheckpoint {
    match checkpoint {
        LocalCheckpoint::RefreshPending { commit_oid } => {
            LocalCheckpoint::Checkpointed { commit_oid }
        }
        checkpoint => checkpoint,
    }
}

fn is_structural_sqlite_corruption(error: &RepositoryError) -> bool {
    error
        .source
        .as_deref()
        .and_then(|source| source.downcast_ref::<rusqlite::Error>())
        .is_some_and(|error| {
            matches!(
                error,
                rusqlite::Error::SqliteFailure(code, _)
                    if matches!(
                        code.code,
                        rusqlite::ErrorCode::DatabaseCorrupt | rusqlite::ErrorCode::NotADatabase
                    )
            )
        })
}

fn replace_corrupt_registry(registry_path: &Path, root: &Path) -> Result<(), RepositoryError> {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| {
            RepositoryError::new(
                RepositoryOperation::RebuildRepository,
                Some(root.to_owned()),
                RepositoryErrorKind::Io,
                error,
            )
        })?
        .as_nanos();
    let diagnostic = registry_path.with_file_name(format!("{REGISTRY_FILE}.corrupt-{timestamp}"));
    std::fs::rename(registry_path, &diagnostic).map_err(|error| {
        RepositoryError::io(
            RepositoryOperation::RebuildRepository,
            Some(root.to_owned()),
            error,
        )
    })?;
    for suffix in ["-wal", "-shm"] {
        let sidecar = registry_path.with_file_name(format!("{REGISTRY_FILE}{suffix}"));
        let diagnostic_sidecar = diagnostic.with_file_name(format!(
            "{}{}",
            diagnostic
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or_default(),
            suffix
        ));
        if sidecar.exists() {
            let _ = std::fs::rename(sidecar, diagnostic_sidecar);
        }
    }
    Ok(())
}

fn begin_operation(
    registry_path: &Path,
    root: &Path,
    operation: RepositoryOperation,
    operation_id: OperationId,
    started_at: i64,
) -> Result<recovery::RecoveryRecord, RepositoryError> {
    let _cache_guard = cache_read_guard(registry_path, root, operation)?;
    let mut connection = open_registry(registry_path, &mut |_| {})
        .map_err(|error| error.for_operation(operation, root))?;
    begin_or_reconcile_operation(
        &mut connection,
        root,
        operation,
        operation_id,
        "",
        started_at,
    )
    .map_err(|error| error.for_operation(operation, root))
}

fn registered_repository_id(
    registry_path: &Path,
    root: &Path,
    operation: RepositoryOperation,
) -> Result<i64, RepositoryError> {
    let _cache_guard = cache_read_guard(registry_path, root, operation)?;
    let root_path = registry_root_key(root, operation)?;
    let connection = open_registry(registry_path, &mut |_| {})
        .map_err(|error| error.for_operation(operation, root))?;
    connection
        .query_row(
            "SELECT id FROM repositories WHERE root_path = ?1",
            [root_path],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| RepositoryError::sqlite(error).for_operation(operation, root))?
        .ok_or_else(|| {
            RepositoryError::new(
                operation,
                Some(root.to_owned()),
                RepositoryErrorKind::RepositoryNotRegistered,
                "the repository is not registered",
            )
        })
}

/// The activity map the index holds for the repository at `root`, for the
/// primary's observation to bring to its head; an empty map, which that
/// observation builds, when the repository is not registered or nothing is
/// stored for it.
fn load_activity_map(
    registry_path: &Path,
    root: &Path,
    operation: RepositoryOperation,
) -> Result<PrimaryActivityMap, RepositoryError> {
    let _cache_guard = cache_read_guard(registry_path, root, operation)?;
    let root_path = registry_root_key(root, operation)?;
    let mut connection = open_registry(registry_path, &mut |_| {})
        .map_err(|error| error.for_operation(operation, root))?;
    // One read of the base and the entries, which a store writes together.
    let transaction = connection
        .transaction()
        .map_err(|error| RepositoryError::sqlite(error).for_operation(operation, root))?;
    let repository_id: Option<i64> = transaction
        .query_row(
            "SELECT id FROM repositories WHERE root_path = ?1",
            [root_path],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| RepositoryError::sqlite(error).for_operation(operation, root))?;
    match repository_id {
        Some(repository_id) => PrimaryActivityMap::load(&transaction, repository_id),
        None => Ok(PrimaryActivityMap::default()),
    }
    .map_err(|error| error.for_operation(operation, root))
}

fn set_rebuild_operation(
    registry_path: &Path,
    operation_id: i64,
    state: &str,
    root: &Path,
) -> Result<(), RepositoryError> {
    let _cache_guard =
        cache_read_guard(registry_path, root, RepositoryOperation::RebuildRepository)?;
    let connection = open_registry(registry_path, &mut |_| {})
        .map_err(|error| error.for_operation(RepositoryOperation::RebuildRepository, root))?;
    advance_after_observation(&connection, operation_id, state, None, None)
        .map_err(|error| error.for_operation(RepositoryOperation::RebuildRepository, root))?;
    Ok(())
}

/// Marks a rebuild's pending row as touched now and held by this process,
/// as the rebuild takes it up; see `recovery::claim_pending`.
fn claim_rebuild_operation(
    registry_path: &Path,
    record_id: i64,
    root: &Path,
) -> Result<(), RepositoryError> {
    let operation = RepositoryOperation::RebuildRepository;
    let holder = recovery::Holder::this_process();
    let _cache_guard = cache_read_guard(registry_path, root, operation)?;
    let connection = open_registry(registry_path, &mut |_| {})
        .map_err(|error| error.for_operation(operation, root))?;
    recovery::claim_pending(&connection, record_id, &holder)
        .map_err(|error| RepositoryError::sqlite(error).for_operation(operation, root))
}

/// Marks a rebuild's pending row as touched now; see
/// `recovery::touch_pending`.
fn touch_rebuild_operation(
    registry_path: &Path,
    record_id: i64,
    root: &Path,
) -> Result<(), RepositoryError> {
    let operation = RepositoryOperation::RebuildRepository;
    let _cache_guard = cache_read_guard(registry_path, root, operation)?;
    let connection = open_registry(registry_path, &mut |_| {})
        .map_err(|error| error.for_operation(operation, root))?;
    recovery::touch_pending(&connection, record_id)
        .map_err(|error| RepositoryError::sqlite(error).for_operation(operation, root))
}

/// Marks a rebuild's pending row as no longer worked under; see
/// `recovery::rest_pending`.
fn rest_rebuild_operation(
    registry_path: &Path,
    record_id: i64,
    root: &Path,
) -> Result<(), RepositoryError> {
    let operation = RepositoryOperation::RebuildRepository;
    let _cache_guard = cache_read_guard(registry_path, root, operation)?;
    let connection = open_registry(registry_path, &mut |_| {})
        .map_err(|error| error.for_operation(operation, root))?;
    recovery::rest_pending(
        &connection,
        record_id,
        OffsetDateTime::now_utc().unix_timestamp() - INDEX_OWNER_STALE_AFTER - 1,
    )
    .map_err(|error| RepositoryError::sqlite(error).for_operation(operation, root))
}

fn persist_rebuild_observation(
    registry_path: &Path,
    operation_id: i64,
    root: &Path,
    observation: &ObservedContexts,
    observed_from: i64,
) -> Result<(), RepositoryError> {
    let operation = RepositoryOperation::RebuildRepository;
    let _cache_guard = cache_read_guard(registry_path, root, operation)?;
    let root_path = registry_root_key(root, operation)?;
    let persisted_context_count = i64::try_from(observation.contexts().count()).map_err(|_| {
        RepositoryError::new(
            operation,
            Some(root.to_owned()),
            RepositoryErrorKind::Sqlite,
            "too many observed contexts to persist",
        )
    })?;
    let mut connection = open_registry(registry_path, &mut |_| {})
        .map_err(|error| error.for_operation(operation, root))?;
    let transaction = connection
        .transaction()
        .map_err(|error| RepositoryError::sqlite(error).for_operation(operation, root))?;
    transaction
        .execute(
            "INSERT INTO repositories (root_path, enabled_at, accessibility, config_blob_oid, refresh_required)
             VALUES (?1, ?2, 'accessible', NULL, 0)
             ON CONFLICT(root_path) DO UPDATE SET accessibility = 'accessible', refresh_required = 0",
            params![root_path, OffsetDateTime::now_utc().unix_timestamp()],
        )
        .map_err(|error| RepositoryError::sqlite(error).for_operation(operation, root))?;
    let repository_id: i64 = transaction
        .query_row(
            "SELECT id FROM repositories WHERE root_path = ?1",
            [root_path],
            |row| row.get(0),
        )
        .map_err(|error| RepositoryError::sqlite(error).for_operation(operation, root))?;
    transaction
        .execute(
            &format!(
                "UPDATE operation_records SET repository_id = ?2
                  WHERE id = ?1 AND root_path = ?3 AND {}",
                recovery::NOT_ABANDONED
            ),
            params![operation_id, repository_id, root_path],
        )
        .map_err(|error| RepositoryError::sqlite(error).for_operation(operation, root))?;
    persist_observation(&transaction, repository_id, observation, root)
        .map_err(|error| error.for_operation(operation, root))?;
    // The observation is stored and the index is current: this statement
    // says so, in the transaction that stores it, and records the time
    // from which the observation was made.
    transaction
        .execute(
            "UPDATE repositories SET accessibility = 'accessible', refresh_required = 0, refreshed_at = ?2 WHERE id = ?1",
            params![repository_id, observed_from],
        )
        .map_err(|error| RepositoryError::sqlite(error).for_operation(operation, root))?;
    transaction
        .commit()
        .map_err(|error| RepositoryError::sqlite(error).for_operation(operation, root))?;
    let connection = open_registry(registry_path, &mut |_| {})
        .map_err(|error| error.for_operation(operation, root))?;
    advance_after_observation(
        &connection,
        operation_id,
        "persisted",
        None,
        Some(persisted_context_count),
    )
    .map_err(|error| error.for_operation(operation, root))
}

/// What a rebuild that found the repository changing while it observed
/// stores: nothing it observed. The index is marked stale, and each context
/// that changed (`changed`, by worktree) keeps its rows, marked as owed an
/// indexing.
fn persist_rebuild_retry(
    registry_path: &Path,
    operation_id: i64,
    root: &Path,
    changed: &BTreeSet<PathBuf>,
) -> Result<(), RepositoryError> {
    let operation = RepositoryOperation::RebuildRepository;
    let _cache_guard = cache_read_guard(registry_path, root, operation)?;
    let root_path = registry_root_key(root, operation)?;
    let mut connection = open_registry(registry_path, &mut |_| {})
        .map_err(|error| error.for_operation(operation, root))?;
    let transaction = connection
        .transaction()
        .map_err(|error| RepositoryError::sqlite(error).for_operation(operation, root))?;
    let repository_id: i64 = transaction
        .query_row(
            "SELECT id FROM repositories WHERE root_path = ?1",
            [root_path],
            |row| row.get(0),
        )
        .map_err(|error| RepositoryError::sqlite(error).for_operation(operation, root))?;
    transaction
        .execute(
            "UPDATE repositories SET refresh_required = 1 WHERE id = ?1",
            [repository_id],
        )
        .map_err(|error| RepositoryError::sqlite(error).for_operation(operation, root))?;
    // The repository is marked behind as a whole above, so a context with
    // nothing stored to mark needs nothing more.
    for context in changed {
        mark_context_dirty(&transaction, repository_id, context)
            .map_err(|error| error.for_operation(operation, root))?;
    }
    transaction
        .execute(
            "INSERT INTO problems (repository_id, code, guidance, observed_at)
             VALUES (?1, 'retry-required', 'the repository changed while it was being observed; rebuild again', ?2)",
            params![repository_id, OffsetDateTime::now_utc().unix_timestamp()],
        )
        .map_err(|error| RepositoryError::sqlite(error).for_operation(operation, root))?;
    transaction
        .commit()
        .map_err(|error| RepositoryError::sqlite(error).for_operation(operation, root))?;
    let connection = open_registry(registry_path, &mut |_| {})
        .map_err(|error| error.for_operation(operation, root))?;
    advance_after_observation(&connection, operation_id, "retry", None, None)
        .map_err(|error| error.for_operation(operation, root))
}

fn read_repository_snapshot_from_registry(
    registry_path: &Path,
    root: &Path,
) -> Result<RepositorySnapshot, RepositoryError> {
    let _cache_guard =
        cache_read_guard(registry_path, root, RepositoryOperation::RebuildRepository)?;
    let root_path = registry_root_key(root, RepositoryOperation::RebuildRepository)?;
    let mut connection = open_registry_read_only(registry_path)
        .map_err(|error| error.for_operation(RepositoryOperation::RebuildRepository, root))?;
    let transaction = connection
        .transaction_with_behavior(TransactionBehavior::Deferred)
        .map_err(|error| {
            RepositoryError::sqlite(error)
                .for_operation(RepositoryOperation::RebuildRepository, root)
        })?;
    let snapshot = read_repository_snapshot(&transaction, root, root_path)
        .map_err(|error| error.for_operation(RepositoryOperation::RebuildRepository, root));
    transaction.rollback().map_err(|error| {
        RepositoryError::sqlite(error).for_operation(RepositoryOperation::RebuildRepository, root)
    })?;
    snapshot
}

fn set_refresh_operation(
    registry_path: &Path,
    owner: IndexOwner,
    state: &str,
    context: Option<&Path>,
    root: &Path,
) -> Result<(), RepositoryError> {
    let _cache_guard =
        cache_read_guard(registry_path, root, RepositoryOperation::RefreshRepository)?;
    let connection = open_registry(registry_path, &mut |_| {})
        .map_err(|error| error.for_operation(RepositoryOperation::RefreshRepository, root))?;
    if !transition_indexing(&connection, owner, state, context)
        .map_err(|error| error.for_operation(RepositoryOperation::RefreshRepository, root))?
    {
        return Err(RepositoryError::new(
            RepositoryOperation::RefreshRepository,
            Some(root.to_owned()),
            RepositoryErrorKind::RecoveryRequired,
            "the repository refresh no longer owns indexing",
        ));
    }
    Ok(())
}

fn touch_refresh_index_owner(
    registry_path: &Path,
    owner: IndexOwner,
    root: &Path,
) -> Result<(), RepositoryError> {
    let _cache_guard =
        cache_read_guard(registry_path, root, RepositoryOperation::RefreshRepository)?;
    let connection = open_registry(registry_path, &mut |_| {})
        .map_err(|error| error.for_operation(RepositoryOperation::RefreshRepository, root))?;
    if !touch_indexing(&connection, owner)
        .map_err(|error| error.for_operation(RepositoryOperation::RefreshRepository, root))?
    {
        return Err(RepositoryError::new(
            RepositoryOperation::RefreshRepository,
            Some(root.to_owned()),
            RepositoryErrorKind::RecoveryRequired,
            "the repository refresh no longer owns indexing",
        ));
    }
    Ok(())
}

#[allow(dead_code)]
fn record_persisted_context(
    registry_path: &Path,
    operation_id: i64,
    context: &Path,
    root: &Path,
) -> Result<(), RepositoryError> {
    let _cache_guard =
        cache_read_guard(registry_path, root, RepositoryOperation::RefreshRepository)?;
    let connection = open_registry(registry_path, &mut |_| {})
        .map_err(|error| error.for_operation(RepositoryOperation::RefreshRepository, root))?;
    record_recovery_context(&connection, operation_id, context)
        .map_err(|error| error.for_operation(RepositoryOperation::RefreshRepository, root))?;
    Ok(())
}

/// The contexts, by worktree, that changed between two observations of the
/// repository: each that either observation left dirty, that the two read
/// differently, or that only one of them found. None of them is stored.
fn changed_contexts(before: &ObservedContexts, after: &ObservedContexts) -> BTreeSet<PathBuf> {
    let mut changed = BTreeSet::new();
    for context in before.contexts() {
        let stable = after
            .contexts()
            .find(|candidate| candidate.context.worktree == context.context.worktree)
            .is_some_and(|candidate| observed_the_same(context, candidate));
        if !stable {
            changed.insert(context.context.worktree.clone());
        }
    }
    for context in after.contexts() {
        if !before
            .contexts()
            .any(|candidate| candidate.context.worktree == context.context.worktree)
        {
            changed.insert(context.context.worktree.clone());
        }
    }
    changed
}

/// Whether two observations of one context read the same, and neither was
/// left dirty. What either rests on (its basis, when it began, the activity
/// map) is not compared: only what would be stored.
fn observed_the_same(before: &ContextObservation, after: &ContextObservation) -> bool {
    !before.left_dirty
        && !after.left_dirty
        && before.head.oid == after.head.oid
        && before.head.branch == after.head.branch
        && before
            .configuration
            .as_ref()
            .map(|configuration| &configuration.source)
            == after
                .configuration
                .as_ref()
                .map(|configuration| &configuration.source)
        && before.sources == after.sources
        && before.folders == after.folders
        && format!(
            "{:?}{:?}{:?}{:?}",
            before.context, before.items, before.problems, before.validation
        ) == format!(
            "{:?}{:?}{:?}{:?}",
            after.context, after.items, after.problems, after.validation
        )
}

/// What a refresh that found contexts changing while it observed them
/// stores, in the caller's transaction: a problem on `context`, the first of
/// them, and each of `changed` keeping its rows, marked as owed an indexing,
/// which makes the index stale. One of them that nothing is stored for yet
/// has no row to mark: the repository is marked behind as a whole instead.
fn persist_retry_problem(
    transaction: &rusqlite::Transaction<'_>,
    repository_id: i64,
    context: &Path,
    changed: &BTreeSet<PathBuf>,
    owner: IndexOwner,
    root: &Path,
) -> Result<(), RepositoryError> {
    let operation = RepositoryOperation::RefreshRepository;
    let sqlite =
        |error: rusqlite::Error| RepositoryError::sqlite(error).for_operation(operation, root);
    let context_id: Option<i64> = transaction
        .query_row(
            "SELECT id FROM contexts WHERE repository_id = ?1 AND worktree_path = ?2",
            params![repository_id, context.to_str()],
            |row| row.get(0),
        )
        .optional()
        .map_err(sqlite)?;
    transaction.execute("INSERT INTO problems (repository_id, context_id, code, guidance, observed_at) VALUES (?1, ?2, 'retry-required', 'the context changed while it was being observed; refresh again', ?3)", params![repository_id, context_id, OffsetDateTime::now_utc().unix_timestamp()]).map_err(sqlite)?;
    let mut unstored = false;
    for worktree in changed.iter().map(PathBuf::as_path).chain([context]) {
        unstored |= !mark_context_dirty(transaction, repository_id, worktree)
            .map_err(|error| error.for_operation(operation, root))?;
    }
    if unstored {
        mark_repository_behind(transaction, repository_id)
            .map_err(|error| error.for_operation(operation, root))?;
    }
    if !transition_indexing(transaction, owner, "retry", Some(context))
        .map_err(|error| error.for_operation(operation, root))?
    {
        return Err(nonowner_error(root));
    }
    Ok(())
}

/// Completes a refresh that left no context dirty, in the caller's
/// transaction: the rows of each item context not among `listed` (a
/// worktree removed or released) go, and the index is marked current from
/// `observed_from`.
fn reconcile_disappeared_contexts(
    transaction: &rusqlite::Transaction<'_>,
    repository_id: i64,
    listed: &[discovery::ListedContext],
    owner: IndexOwner,
    observed_from: i64,
    root: &Path,
) -> Result<(), RepositoryError> {
    let operation = RepositoryOperation::RefreshRepository;
    let sqlite =
        |error: rusqlite::Error| RepositoryError::sqlite(error).for_operation(operation, root);
    let listed = listed
        .iter()
        .filter_map(|context| match &context.key {
            ContextKey::Primary => None,
            ContextKey::Item(item_id) => Some(item_id.to_string()),
        })
        .collect::<BTreeSet<_>>();
    let stored = transaction
        .prepare("SELECT item_id FROM contexts WHERE repository_id = ?1 AND item_id IS NOT NULL")
        .and_then(|mut statement| {
            statement
                .query_map([repository_id], |row| row.get::<_, String>(0))?
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(sqlite)?;
    for item_id in stored
        .into_iter()
        .filter(|item_id| !listed.contains(item_id))
    {
        transaction
            .execute(
                "DELETE FROM contexts WHERE repository_id = ?1 AND item_id = ?2",
                params![repository_id, item_id],
            )
            .map_err(sqlite)?;
    }
    transaction
        .execute(
            "DELETE FROM problems WHERE repository_id = ?1 AND code = 'retry-required'",
            [repository_id],
        )
        .map_err(sqlite)?;
    // Every context is current and the refresh is about to be recorded as
    // completed: this statement clears the stale mark, in that same
    // transaction, and records the time from which the refresh observed.
    // A refresh that fails or must be retried never reaches it.
    transaction.execute("UPDATE repositories SET accessibility = 'accessible', refresh_required = 0, refreshed_at = ?2 WHERE id = ?1", params![repository_id, observed_from]).map_err(sqlite)?;
    let retirement_completed = context_retirement::record::finalize_index(
        transaction,
        owner.clone(),
        repository_id,
        root,
    )?;
    if !retirement_completed
        && !transition_indexing(transaction, owner, "completed", None)
            .map_err(|error| error.for_operation(operation, root))?
    {
        return Err(nonowner_error(root));
    }
    Ok(())
}

fn require_index_owner(
    connection: &rusqlite::Connection,
    owner: IndexOwner,
    root: &Path,
) -> Result<(), RepositoryError> {
    if owns_indexing(connection, owner)
        .map_err(|error| error.for_operation(RepositoryOperation::RefreshRepository, root))?
    {
        Ok(())
    } else {
        Err(nonowner_error(root))
    }
}

fn nonowner_error(root: &Path) -> RepositoryError {
    RepositoryError::new(
        RepositoryOperation::RefreshRepository,
        Some(root.to_owned()),
        RepositoryErrorKind::RecoveryRequired,
        "the repository refresh no longer owns indexing",
    )
}

#[allow(dead_code)]
fn observations_match(before: &RootObservation, after: &RootObservation) -> bool {
    before.head.oid == after.head.oid
        && before.head.branch == after.head.branch
        && before.configuration_source == after.configuration_source
        && before.sources == after.sources
        && before.active_contexts.len() == after.active_contexts.len()
        && before
            .active_contexts
            .iter()
            .zip(&after.active_contexts)
            .all(|(left, right)| {
                left.context.worktree == right.context.worktree
                    && left.head.oid == right.head.oid
                    && left.head.branch == right.head.branch
                    && left.sources == right.sources
            })
}

/// Replaces every row the index holds for the repository with what
/// `observation` holds, each context's from its own observation through
/// `persist_context_index`: what a rebuild stores. Its caller has found no
/// context that changed while it was observed.
fn persist_observation(
    transaction: &rusqlite::Transaction<'_>,
    repository_id: i64,
    observation: &ObservedContexts,
    root: &Path,
) -> Result<(), RepositoryError> {
    let operation = RepositoryOperation::RefreshRepository;
    transaction
        .execute(
            "DELETE FROM contexts WHERE repository_id = ?1",
            [repository_id],
        )
        .map_err(|error| RepositoryError::sqlite(error).for_operation(operation, root))?;
    transaction
        .execute(
            "DELETE FROM problems WHERE repository_id = ?1",
            [repository_id],
        )
        .map_err(|error| RepositoryError::sqlite(error).for_operation(operation, root))?;
    for context in observation.contexts() {
        // Its rows are deleted above: one left dirty would keep none.
        debug_assert!(
            !context.left_dirty,
            "a context left dirty is never stored over the whole index"
        );
        persist_context_index(transaction, repository_id, context)
            .map_err(|error| error.for_operation(operation, root))?;
    }
    Ok(())
}

/// Stores one context's index rows from its own observation alone, in
/// place of what was stored for it: every store of index rows goes through
/// here.
///
/// The context's row records its basis, the time its observation began as
/// its indexed time, and no mark; under it go its items, with their edges
/// and comments, and its problems. An item worktree that is no valid item
/// context is a row of the kind `invalid` holding its one problem, at the
/// worktree itself (the empty path). The primary also stores the
/// configuration it read, its folders, the head its activity map is valid
/// for and, when the observation changed it, the map.
///
/// A context left dirty, one that changed while it was read, is not
/// stored: what was stored for it stays, marked as owed an indexing.
///
/// An error names no operation or root; the caller names them.
fn persist_context_index(
    transaction: &rusqlite::Transaction<'_>,
    repository_id: i64,
    observation: &ContextObservation,
) -> Result<(), RepositoryError> {
    let worktree = &observation.context.worktree;
    if observation.left_dirty {
        return mark_context_dirty(transaction, repository_id, worktree).map(drop);
    }
    // Its items, comments, edges, folders and problems go with it.
    transaction
        .execute(
            "DELETE FROM contexts WHERE repository_id = ?1 AND worktree_path = ?2",
            params![repository_id, worktree.to_str()],
        )
        .map_err(RepositoryError::sqlite)?;
    if let Some(configuration) = &observation.configuration {
        persist_configuration(transaction, repository_id, configuration)?;
    }
    persist_context(transaction, repository_id, observation)?;
    if let Some(ObservedActivity {
        changed: Some(activity),
        ..
    }) = &observation.activity
    {
        activity.store(transaction, repository_id)?;
    }
    Ok(())
}

/// Marks the context whose worktree is `worktree` as owed an indexing,
/// leaving what is stored for it as it is, and says whether anything is
/// stored for it to mark. A context nothing is stored for has nothing to
/// mark: the next refresh observes it as new.
fn mark_context_dirty(
    connection: &rusqlite::Connection,
    repository_id: i64,
    worktree: &Path,
) -> Result<bool, RepositoryError> {
    let marked = connection
        .execute(
            "UPDATE contexts SET dirty = 1 WHERE repository_id = ?1 AND worktree_path = ?2",
            params![repository_id, worktree.to_str()],
        )
        .map_err(RepositoryError::sqlite)?;
    Ok(marked != 0)
}

/// Deletes what the index holds for the context `key`, which is gone: its
/// row, and with it its items, comments, edges, folders and problems. The
/// primary is never gone.
fn delete_context_rows(
    connection: &rusqlite::Connection,
    repository_id: i64,
    key: &ContextKey,
) -> rusqlite::Result<()> {
    if let ContextKey::Item(item_id) = key {
        connection.execute(
            "DELETE FROM contexts WHERE repository_id = ?1 AND item_id = ?2",
            params![repository_id, item_id.to_string()],
        )?;
    }
    Ok(())
}

/// The basis stored for the context `key`, and when it was indexed, while
/// it is not marked dirty. `None` when nothing is stored for it, when it is
/// marked, or when its basis is one this build cannot read.
fn stored_context_basis(
    registry_path: &Path,
    root: &Path,
    repository_id: i64,
    key: &ContextKey,
) -> Result<Option<(Basis, i64)>, RepositoryError> {
    let operation = RepositoryOperation::RefreshRepository;
    let _cache_guard = cache_read_guard(registry_path, root, operation)?;
    let connection = open_registry(registry_path, &mut |_| {})
        .map_err(|error| error.for_operation(operation, root))?;
    let item_id = match key {
        ContextKey::Primary => None,
        ContextKey::Item(item_id) => Some(item_id.to_string()),
    };
    let stored: Option<(Option<String>, Option<i64>, bool)> = connection
        .query_row(
            "SELECT basis, indexed_at, dirty FROM contexts
              WHERE repository_id = ?1 AND item_id IS ?2",
            params![repository_id, item_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()
        .map_err(|error| RepositoryError::sqlite(error).for_operation(operation, root))?;
    Ok(match stored {
        Some((Some(basis), Some(indexed_at), false)) => {
            Basis::decode(&basis).map(|basis| (basis, indexed_at))
        }
        _ => None,
    })
}

/// Whether a stored problem may not stand when the context is read again,
/// as an SQL condition on a row of `problems`: a context that holds one is
/// observed again whatever its basis says.
///
/// A problem carries no kind that says it is transient. A read that failed
/// is stored with the code of where it was met (`source` or `context`) and
/// the I/O error in its guidance, so it is told by that text, not by a code.
/// The text is `CANNOT_BE_READ` and `CANNOT_BE_INSPECTED`, which these sites in
/// `discovery.rs` build their messages from: `collect_source` ("the source cannot be
/// inspected", "the canonical source cannot be read as UTF-8"),
/// `read_managed_directory` and `read_document_directory` ("a directory
/// entry cannot be read"), `directory_exists`, `read_managed_directory` and
/// `read_document_directory` ("the directory cannot be read"), the walks of
/// `collect_documents`, `collect_tickets`, `collect_comments`,
/// `collect_comment_directory` and `collect_managed_out_of_path_sources`
/// ("the directory entry type cannot be read"), and `list_item_contexts`
/// ("the worktree entry type cannot be read"). Rewording one of those
/// messages keeps it matched, as long as it keeps the constant. A `retry-required` problem
/// (`persist_retry_problem`, `persist_rebuild_retry`) is transient too. A
/// configuration that cannot be read is not matched here: it is stored as
/// a configuration that is not valid, which has the primary observed again
/// on its own.
fn transient_problem_sql() -> String {
    format!(
        "(problems.code = 'retry-required'
     OR (problems.code IN ('source', 'context')
         AND (problems.guidance LIKE '%{CANNOT_BE_READ}%'
              OR problems.guidance LIKE '%{CANNOT_BE_INSPECTED}%')))"
    )
}

/// What the index stores of each context of one registration, as a refresh
/// of the whole repository reads it, by context.
struct StoredContexts {
    contexts: BTreeMap<ContextKey, StoredContext>,
    /// What this build cannot read of a mark or of a row's list owes every
    /// context an indexing.
    every: bool,
}

struct StoredContext {
    /// `None` for no basis, or one this build cannot read.
    basis: Option<Basis>,
    indexed_at: Option<i64>,
    dirty: bool,
    /// Whether the context is owed an indexing whatever its basis says: it
    /// is marked dirty, a pending row owes it, or it holds a transient
    /// problem (one a read meets that may not stand, such as a file that
    /// cannot be read, or a retry that is required). For the primary also
    /// when its configuration is not valid, or it holds a problem of
    /// listing the worktree base, which its basis does not cover.
    owed: bool,
}

impl StoredContexts {
    fn read(
        registry_path: &Path,
        root: &Path,
        repository_id: i64,
    ) -> Result<Self, RepositoryError> {
        let operation = RepositoryOperation::RefreshRepository;
        let sqlite =
            |error: rusqlite::Error| RepositoryError::sqlite(error).for_operation(operation, root);
        let _cache_guard = cache_read_guard(registry_path, root, operation)?;
        let mut connection = open_registry(registry_path, &mut |_| {})
            .map_err(|error| error.for_operation(operation, root))?;
        // One read of the marks, the rows and their problems.
        let transaction = connection.transaction().map_err(sqlite)?;
        Self::of(&transaction, repository_id).map_err(sqlite)
    }

    /// What `connection` stores of each context of the registration
    /// `repository_id`, read in whatever transaction the caller holds it in.
    fn of(connection: &rusqlite::Connection, repository_id: i64) -> rusqlite::Result<Self> {
        let owing = DirtyContexts::read(connection, repository_id)?;
        let valid: bool = connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM configuration_observations
                            WHERE repository_id = ?1 AND state = 'valid')",
            [repository_id],
            |row| row.get(0),
        )?;
        let transient = transient_problem_sql();
        let mut statement = connection.prepare(&format!(
            "SELECT item_id, basis, indexed_at, dirty != 0,
                    EXISTS(SELECT 1 FROM problems
                            WHERE problems.context_id = contexts.id
                              AND ({transient}
                                   OR (contexts.item_id IS NULL
                                       AND (problems.path = '.manyhands/worktrees'
                                            OR problems.path LIKE '.manyhands/worktrees/%'))))
               FROM contexts WHERE repository_id = ?1"
        ))?;
        let rows = statement
            .query_map([repository_id], |row| {
                Ok((
                    row.get::<_, Option<String>>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, Option<i64>>(2)?,
                    row.get::<_, bool>(3)?,
                    row.get::<_, bool>(4)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let mut contexts = BTreeMap::new();
        for (item_id, basis, indexed_at, dirty, transient) in rows {
            let key = match item_id.map(|item_id| item_id.parse()) {
                None => ContextKey::Primary,
                Some(Ok(item_id)) => ContextKey::Item(item_id),
                // Never stored by this build; its row goes once the
                // refresh completes, as one no longer listed does.
                Some(Err(_)) => continue,
            };
            let owed = dirty
                || transient
                || owing.contexts.contains(&key)
                || (key == ContextKey::Primary && !valid);
            contexts.insert(
                key,
                StoredContext {
                    basis: basis.as_deref().and_then(Basis::decode),
                    indexed_at,
                    dirty,
                    owed,
                },
            );
        }
        Ok(Self {
            contexts,
            every: owing.every,
        })
    }

    /// Each stored context with its basis and indexed time, as
    /// `discovery::moved_contexts` compares them: with neither for one owed an
    /// indexing, whatever its basis says, which is so taken to have moved.
    fn bases(&self) -> Vec<(ContextKey, Option<(Basis, i64)>)> {
        self.contexts
            .iter()
            .map(|(key, stored)| {
                let basis = (!self.every && !stored.owed)
                    .then(|| stored.basis.clone().zip(stored.indexed_at))
                    .flatten();
                (key.clone(), basis)
            })
            .collect()
    }

    /// Whether `context` may have changed since it was stored, and is to be
    /// observed: nothing is stored for it, it is owed an indexing, its basis
    /// no longer holds, or it records a file modified in a later second than
    /// it was indexed in. That last one may hold what the index holds, its
    /// content settling by hash, and still reads stale; observing it again
    /// gives it a later indexed time, which clears it once that time has
    /// passed the file's.
    fn changed(&self, repository: &Repository, root: &Path, context: &ListedContext) -> bool {
        self.every
            || self.contexts.get(&context.key).is_none_or(|stored| {
                stored.owed
                    || stored.reads_newer_than_indexed()
                    || !stored.holds(repository, root, context)
            })
    }

    /// Whether another store replaced the row of `context` since `before`
    /// was read, with what the context holds now: its indexed time moved,
    /// it is not marked dirty, and its basis holds.
    fn landed_since(
        &self,
        before: &Self,
        repository: &Repository,
        root: &Path,
        context: &ListedContext,
    ) -> bool {
        self.contexts.get(&context.key).is_some_and(|now| {
            now.indexed_at
                != before
                    .contexts
                    .get(&context.key)
                    .and_then(|before| before.indexed_at)
                && !now.dirty
                && now.holds(repository, root, context)
        })
    }
}

impl StoredContext {
    /// Whether this row's basis records a file modified in a later second
    /// than the row was indexed in (`Basis::records_a_file_newer_than`).
    fn reads_newer_than_indexed(&self) -> bool {
        self.basis
            .as_ref()
            .zip(self.indexed_at)
            .is_some_and(|(basis, indexed_at)| basis.records_a_file_newer_than(indexed_at))
    }

    /// Whether the context `listed` is still as this row's basis says.
    fn holds(&self, repository: &Repository, root: &Path, listed: &ListedContext) -> bool {
        self.basis
            .as_ref()
            .zip(self.indexed_at)
            .is_some_and(|(basis, indexed_at)| {
                discovery::basis_holds(repository, root, listed, basis, indexed_at)
            })
    }
}

/// Completes the row `owner` has claimed, whose index step found nothing
/// to store.
fn complete_index_step(
    registry_path: &Path,
    root: &Path,
    owner: IndexOwner,
) -> Result<(), RepositoryError> {
    let operation = RepositoryOperation::RefreshRepository;
    let _cache_guard = cache_read_guard(registry_path, root, operation)?;
    let mut connection = open_registry(registry_path, &mut |_| {})
        .map_err(|error| error.for_operation(operation, root))?;
    let transaction = connection
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|error| RepositoryError::sqlite(error).for_operation(operation, root))?;
    require_index_owner(&transaction, owner.clone(), root)?;
    if !transition_indexing(&transaction, owner, "completed", None)
        .map_err(|error| error.for_operation(operation, root))?
    {
        return Err(nonowner_error(root));
    }
    transaction
        .commit()
        .map_err(|error| RepositoryError::sqlite(error).for_operation(operation, root))
}

/// Replaces the configuration the primary's observation read: its state,
/// and the blob of a valid configuration that the head holds as it is. A
/// valid configuration's row also holds its mode and `[forge]` keys; any
/// other row leaves them null.
fn persist_configuration(
    transaction: &rusqlite::Transaction<'_>,
    repository_id: i64,
    observed: &discovery::ObservedConfiguration,
) -> Result<(), RepositoryError> {
    transaction
        .execute(
            "DELETE FROM configuration_observations WHERE repository_id = ?1",
            [repository_id],
        )
        .map_err(RepositoryError::sqlite)?;
    transaction
        .execute(
            "UPDATE repositories SET config_blob_oid = ?2 WHERE id = ?1",
            params![
                repository_id,
                matches!(observed.configuration, RootConfiguration::Valid(_))
                    .then(|| observed.blob_oid.map(|oid| oid.to_string()))
                    .flatten()
            ],
        )
        .map_err(RepositoryError::sqlite)?;
    match &observed.configuration {
        RootConfiguration::Valid(configuration) => {
            let forge = configuration.forge();
            let forge = forge.as_ref();
            transaction.execute(
                "INSERT INTO configuration_observations (repository_id, state, primary_branch, publication_remote, integration, forge_kind, forge_web_url, forge_pull_request_url) VALUES (?1, 'valid', ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    repository_id,
                    configuration.primary_branch,
                    configuration.publication_remote,
                    configuration.integration().as_str(),
                    forge.and_then(|forge| forge.kind).map(canonical::ForgeKind::as_str),
                    forge.and_then(|forge| forge.web_url.as_deref()),
                    forge.and_then(|forge| forge.pull_request_url.as_deref()),
                ],
            )
        }
        RootConfiguration::Missing => transaction.execute(
            "INSERT INTO configuration_observations (repository_id, state) VALUES (?1, 'missing')", [repository_id],
        ),
        RootConfiguration::Invalid(problem) => transaction.execute(
            "INSERT INTO configuration_observations (repository_id, state, invalid_code, guidance) VALUES (?1, 'invalid', ?2, ?3)",
            params![repository_id, validation_code_name(problem.code.clone()), problem.message],
        ),
    }
    .map_err(RepositoryError::sqlite)?;
    Ok(())
}

/// Inserts the context's row and the rows under it, from its observation.
fn persist_context(
    transaction: &rusqlite::Transaction<'_>,
    repository_id: i64,
    observed: &ContextObservation,
) -> Result<(), RepositoryError> {
    let operation = RepositoryOperation::RefreshRepository;
    // Errors are named for the context; the caller names its own root.
    let root = observed.context.worktree.as_path();
    transaction.execute(
        "INSERT INTO contexts (repository_id, kind, branch, worktree_path, item_id, head_oid, basis, indexed_at, dirty, activity_base, item_kind) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 0, ?9, ?10)",
        params![
            repository_id,
            context_kind_name(observed.context.kind),
            observed.context.branch,
            observed.context.worktree.to_str(),
            observed.context.item_id.as_ref().map(ToString::to_string),
            observed.head.oid.map(|oid| oid.to_string()),
            observed.basis.encode(),
            observed.started_at_ns,
            observed
                .activity
                .as_ref()
                .and_then(|activity| activity.base)
                .map(|oid| oid.to_string()),
            observed
                .invalid
                .and_then(|invalid| invalid.item_kind)
                .map(authoring_kind_name),
        ],
    ).map_err(|error| RepositoryError::sqlite(error).for_operation(operation, root))?;
    let context_id = transaction.last_insert_rowid();
    for item in &observed.items {
        transaction.execute(
            "INSERT INTO discovered_items (context_id, item_id, kind, canonical_path, title, ticket_type, status, project, team, closed_at, activity_at, activity_source, closed_by, unknown_metadata, slug, queue, priority, assignee, worker, worker_since) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20)",
            params![context_id, item.id.to_string(), authoring_kind_name(item.kind), item.path.to_str(), item.title, item.ticket_type, item.status, item.project, item.team, item.closed_at.map(OffsetDateTime::unix_timestamp), item.activity_at.unix_timestamp(), activity_source_name(item.activity_source), item.closed_by, item.unknown_metadata.to_stored(), item.relationships.slug, item.fields.queue, item.fields.priority, item.fields.assignee, item.fields.worker.as_ref().map(|record| &record.worker), item.fields.worker.as_ref().map(|record| record.since.unix_timestamp())],
        ).map_err(|error| RepositoryError::sqlite(error).for_operation(operation, root))?;
        let item_row = transaction.last_insert_rowid();
        persist_relationships(transaction, item_row, &item.relationships, root)?;
        persist_field_problems(transaction, item_row, &item.fields, root)?;
        persist_comments(transaction, item_row, &item.comments, None, root)?;
    }
    // Nothing is deleted here: the folders of the context's earlier
    // observation went with its row when it was deleted to be replaced. Only
    // the primary's observation lists folders.
    for folder in &observed.folders {
        transaction
            .execute(
                "INSERT INTO discovered_folders (context_id, path, is_empty) VALUES (?1, ?2, ?3)",
                params![context_id, folder.path, folder.empty],
            )
            .map_err(|error| RepositoryError::sqlite(error).for_operation(operation, root))?;
    }
    let observed_at = OffsetDateTime::now_utc().unix_timestamp();
    for problem in &observed.problems {
        let (path, code, guidance) = match problem {
            RootObservationProblem::Configuration(problem) => (
                Some(problem.path.as_path()),
                validation_code_name(problem.code.clone()),
                problem.message.as_str(),
            ),
            RootObservationProblem::Branch { message } => (None, "branch", message.as_str()),
            RootObservationProblem::Source { path, message } => {
                (Some(path.as_path()), "source", message.as_str())
            }
            RootObservationProblem::Context { path, message } => {
                (Some(path.as_path()), "context", message.as_str())
            }
        };
        let stored_path = path.and_then(|path| {
            let relative = path
                .strip_prefix(&observed.context.worktree)
                .unwrap_or(path);
            // Match canonical source collection: join native components,
            // preserving literal Unix backslashes and invalid UTF-8 bytes.
            let canonical = if relative.is_absolute() {
                // An out-of-context absolute path is not a relative cache
                // path. Preserve it for strict rejection by the reader.
                relative.as_os_str().to_owned()
            } else {
                relative
                    .iter()
                    .collect::<Vec<_>>()
                    .join(std::ffi::OsStr::new("/"))
            };
            // Diagnostic paths are optional: an unrepresentable native
            // path must not suppress the problem or readable contexts.
            canonical.to_str().map(str::to_owned)
        });
        // An invalid context's own problem is stored with why it is invalid.
        let reason = matches!(problem, RootObservationProblem::Context { .. })
            .then(|| observed.invalid.map(|invalid| invalid.reason.stored()))
            .flatten();
        transaction.execute("INSERT INTO problems (repository_id, context_id, path, code, guidance, observed_at, reason) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)", params![repository_id, context_id, stored_path, code, guidance, observed_at, reason])
            .map_err(|error| RepositoryError::sqlite(error).for_operation(operation, root))?;
    }
    for problem in &observed.validation.problems {
        transaction.execute("INSERT INTO problems (repository_id, context_id, path, code, guidance, observed_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)", params![repository_id, context_id, problem.path.to_str(), validation_code_name(problem.code.clone()), problem.message, observed_at])
            .map_err(|error| RepositoryError::sqlite(error).for_operation(operation, root))?;
    }
    Ok(())
}

/// Stores a ticket's edges and its ignored relationship values under the
/// item row just inserted for it, in that row's transaction.
///
/// Nothing is deleted here: the rows of an item's earlier observation went
/// with that item row when its context was deleted to be replaced. An edge
/// is stored whether or not the index holds its target; what it resolves
/// to is decided when it is read.
fn persist_relationships(
    transaction: &rusqlite::Transaction<'_>,
    item_row: i64,
    relationships: &canonical::TicketRelationships,
    root: &Path,
) -> Result<(), RepositoryError> {
    let operation = RepositoryOperation::RefreshRepository;
    let edges = relationships
        .parent
        .iter()
        .map(|parent| (parent, "parent"))
        .chain(
            relationships
                .deps
                .iter()
                .map(|dependency| (dependency, "deps")),
        );
    for (target, kind) in edges {
        transaction
            .execute(
                "INSERT INTO item_edges (item_id, target_id, kind) VALUES (?1, ?2, ?3)",
                params![item_row, target.to_string(), kind],
            )
            .map_err(|error| RepositoryError::sqlite(error).for_operation(operation, root))?;
    }
    for problem in &relationships.problems {
        transaction
            .execute(
                "INSERT INTO item_problems (item_id, code, detail) VALUES (?1, ?2, ?3)",
                params![
                    item_row,
                    relationship_problem_code_name(problem.code),
                    problem.detail.as_ref().map(ToString::to_string)
                ],
            )
            .map_err(|error| RepositoryError::sqlite(error).for_operation(operation, root))?;
    }
    Ok(())
}

/// Stores a ticket's ignored field values under the item row just inserted
/// for it, after its relationship problems, with no detail.
fn persist_field_problems(
    transaction: &rusqlite::Transaction<'_>,
    item_row: i64,
    fields: &canonical::TicketFields,
    root: &Path,
) -> Result<(), RepositoryError> {
    for problem in &fields.problems {
        transaction
            .execute(
                "INSERT INTO item_problems (item_id, code, detail) VALUES (?1, ?2, NULL)",
                params![item_row, field_problem_code_name(*problem)],
            )
            .map_err(|error| {
                RepositoryError::sqlite(error)
                    .for_operation(RepositoryOperation::RefreshRepository, root)
            })?;
    }
    Ok(())
}

/// Stores each comment of `comments`, a comment before its replies, each
/// with its parent's ID. The replies are kept on a stack of their own, so
/// that no depth of replies uses the call stack.
fn persist_comments(
    transaction: &rusqlite::Transaction<'_>,
    item_id: i64,
    comments: &[ObservedCommentThread],
    parent: Option<&canonical::ItemId>,
    root: &Path,
) -> Result<(), RepositoryError> {
    // The comments still to store at each depth, with their parent's ID,
    // the deepest last.
    let mut pending = vec![(comments.iter(), parent)];
    while let Some((level, parent)) = pending.last_mut() {
        let parent = *parent;
        let Some(comment) = level.next() else {
            pending.pop();
            continue;
        };
        transaction.execute("INSERT INTO discovered_comments (item_id, comment_id, parent_comment_id, canonical_path, created_at) VALUES (?1, ?2, ?3, ?4, ?5)", params![item_id, comment.id.to_string(), parent.map(ToString::to_string), comment.path.to_str(), comment.created_at.unix_timestamp()])
            .map_err(|error| RepositoryError::sqlite(error).for_operation(RepositoryOperation::RefreshRepository, root))?;
        pending.push((comment.replies.iter(), Some(&comment.id)));
    }
    Ok(())
}

fn context_kind_name(kind: DiscoveryContextKind) -> &'static str {
    match kind {
        DiscoveryContextKind::Primary => "primary",
        DiscoveryContextKind::Unverified => "unverified",
        DiscoveryContextKind::Active => "active",
        DiscoveryContextKind::Invalid => "invalid",
    }
}
fn authoring_kind_name(kind: AuthoringKind) -> &'static str {
    match kind {
        AuthoringKind::Document => "document",
        AuthoringKind::Ticket => "ticket",
    }
}
fn activity_source_name(source: DiscoveryActivitySource) -> &'static str {
    match source {
        DiscoveryActivitySource::GitCommit => "git",
        DiscoveryActivitySource::UncommittedFilesystem => "filesystem",
    }
}
/// The code string the index stores for an ignored relationship value.
fn relationship_problem_code_name(code: canonical::RelationshipProblemCode) -> &'static str {
    match code {
        canonical::RelationshipProblemCode::WrongType => "relationship-wrong-type",
        canonical::RelationshipProblemCode::InvalidId => "relationship-invalid-id",
        canonical::RelationshipProblemCode::SelfReference => "relationship-self-reference",
        canonical::RelationshipProblemCode::DuplicateDependency => "duplicate-dependency",
        canonical::RelationshipProblemCode::InvalidSlug => "invalid-slug",
    }
}

/// The code string the index stores for an ignored field value.
fn field_problem_code_name(code: canonical::FieldProblemCode) -> &'static str {
    match code {
        canonical::FieldProblemCode::InvalidQueue => "invalid-queue",
        canonical::FieldProblemCode::InvalidPriority => "invalid-priority",
        canonical::FieldProblemCode::InvalidAssignee => "invalid-assignee",
        canonical::FieldProblemCode::InvalidWorker => "invalid-worker",
    }
}

fn validation_code_name(code: canonical::ValidationCode) -> &'static str {
    match code {
        canonical::ValidationCode::InvalidPath => "invalid-path",
        canonical::ValidationCode::MissingFrontMatter => "missing-front-matter",
        canonical::ValidationCode::MalformedFrontMatter => "malformed-front-matter",
        canonical::ValidationCode::MalformedConfiguration => "malformed-configuration",
        canonical::ValidationCode::MissingField => "missing-field",
        canonical::ValidationCode::InvalidField => "invalid-field",
        canonical::ValidationCode::KindPathMismatch => "kind-path-mismatch",
        canonical::ValidationCode::DuplicateId => "duplicate-id",
        canonical::ValidationCode::MissingCommentItem => "missing-comment-item",
        canonical::ValidationCode::MissingParent => "missing-parent",
        canonical::ValidationCode::CrossItemParent => "cross-item-parent",
        canonical::ValidationCode::CommentCycle => "comment-cycle",
    }
}

struct StoredComment {
    id: canonical::ItemId,
    parent_id: Option<canonical::ItemId>,
    path: PathBuf,
    created_at: OffsetDateTime,
}

fn read_repository_snapshot(
    connection: &rusqlite::Connection,
    root: &Path,
    root_path: &str,
) -> Result<RepositorySnapshot, RepositoryError> {
    let operation = RepositoryOperation::RepositorySnapshot;
    let registrations = connection
        .prepare(
            "SELECT id, config_blob_oid, refresh_required FROM repositories WHERE root_path = ?1",
        )
        .and_then(|mut statement| {
            statement
                .query_map([root_path], |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, Option<String>>(1)?,
                        row.get::<_, i64>(2)?,
                    ))
                })?
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(|error| snapshot_index_error_source(root, error))?;
    let [(repository_id, config_blob_oid, refresh_required)] = registrations.as_slice() else {
        return if registrations.is_empty() {
            Err(RepositoryError::new(
                operation,
                Some(root.to_owned()),
                RepositoryErrorKind::RepositoryNotRegistered,
                "the repository is not registered",
            ))
        } else {
            Err(snapshot_index_error(
                root,
                "repository registration is not unique",
            ))
        };
    };
    if let Some(config_blob_oid) = config_blob_oid {
        git2::Oid::from_str(config_blob_oid)
            .map_err(|_| snapshot_index_error(root, "configuration blob OID is invalid"))?;
    }
    let refresh_required = match refresh_required {
        0 => false,
        1 => true,
        _ => {
            return Err(snapshot_index_error(
                root,
                "refresh-required flag is invalid",
            ));
        }
    };
    // Behind as a whole, or in any one context: each dirty or owed an
    // indexing is behind what its sources hold.
    let refresh_required = refresh_required
        || DirtyContexts::read(connection, *repository_id)
            .map_err(|error| snapshot_index_error_source(root, error))?
            .any();
    let configuration = connection
        .query_row(
            "SELECT state, primary_branch, publication_remote, invalid_code, guidance
             FROM configuration_observations WHERE repository_id = ?1",
            [*repository_id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, Option<String>>(3)?,
                    row.get::<_, Option<String>>(4)?,
                ))
            },
        )
        .optional()
        .map_err(|error| snapshot_index_error_source(root, error))?
        .map(
            |(state, primary_branch, publication_remote, invalid_code, guidance)| {
                stored_configuration(
                    &state,
                    primary_branch,
                    publication_remote,
                    invalid_code,
                    guidance,
                    root,
                )
            },
        )
        .transpose()?
        .unwrap_or(SnapshotConfiguration::Missing);

    let contexts = connection
        .prepare(
            "SELECT id, kind, branch, worktree_path, item_id, head_oid
             FROM contexts WHERE repository_id = ?1
             ORDER BY worktree_path ASC, id ASC",
        )
        .and_then(|mut statement| {
            statement
                .query_map([*repository_id], |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, Option<String>>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, Option<String>>(4)?,
                        row.get::<_, Option<String>>(5)?,
                    ))
                })?
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(|error| snapshot_index_error_source(root, error))?;
    let presentation = read::Presentation::read(connection, *repository_id)
        .map_err(|error| snapshot_index_error_source(root, error))?;
    let stored_kinds: BTreeMap<i64, String> = contexts
        .iter()
        .map(|(id, kind, ..)| (*id, kind.clone()))
        .collect();
    let contexts = contexts
        .into_iter()
        .map(|(id, stored_kind, branch, worktree, item_id, head_oid)| {
            let worktree = stored_absolute_path(&worktree, root)?;
            let kind = stored_context_kind(&stored_kind, root)?;
            let item_id = item_id
                .as_deref()
                .map(|value| stored_item_id(value, root))
                .transpose()?;
            stored_context_fields(kind, branch.as_deref(), item_id.as_ref(), &worktree, root)?;
            Ok((
                id,
                presentation.presents_context(&stored_kind),
                DiscoveredContext {
                    kind,
                    branch,
                    worktree,
                    item_id,
                    head_oid: head_oid
                        .as_deref()
                        .map(|value| {
                            git2::Oid::from_str(value)
                                .map_err(|_| snapshot_index_error(root, "head OID is invalid"))
                        })
                        .transpose()?,
                },
            ))
        })
        .collect::<Result<Vec<_>, _>>()?;

    let items = connection
        .prepare(
            "SELECT discovered_items.id, contexts.worktree_path, discovered_items.item_id,
                    discovered_items.kind, discovered_items.canonical_path, discovered_items.title,
                    discovered_items.ticket_type, discovered_items.status, discovered_items.project,
                    discovered_items.team, discovered_items.closed_at, discovered_items.activity_at,
                    discovered_items.activity_source
             FROM discovered_items JOIN contexts ON contexts.id = discovered_items.context_id
             WHERE contexts.repository_id = ?1
             ORDER BY contexts.worktree_path ASC, discovered_items.canonical_path ASC,
                      discovered_items.item_id ASC, discovered_items.id ASC",
        )
        .and_then(|mut statement| {
            statement
                .query_map([*repository_id], |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                        row.get::<_, String>(5)?,
                        row.get::<_, Option<String>>(6)?,
                        row.get::<_, Option<String>>(7)?,
                        row.get::<_, Option<String>>(8)?,
                        row.get::<_, Option<String>>(9)?,
                        row.get::<_, Option<i64>>(10)?,
                        row.get::<_, i64>(11)?,
                        row.get::<_, String>(12)?,
                    ))
                })?
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(|error| snapshot_index_error_source(root, error))?;
    let mut items = items
        .into_iter()
        .map(
            |(
                row_id,
                context,
                id,
                kind,
                path,
                title,
                ticket_type,
                status,
                project,
                team,
                closed_at,
                activity_at,
                activity_source,
            )| {
                let comments = read_stored_comments(connection, root, row_id)?;
                let kind = stored_authoring_kind(&kind, root)?;
                stored_item_metadata(
                    kind,
                    &title,
                    (&ticket_type, &status, &project, &team),
                    closed_at,
                    root,
                )?;
                Ok(DiscoveredItem {
                    context: stored_absolute_path(&context, root)?,
                    id: stored_item_id(&id, root)?,
                    kind,
                    path: stored_relative_path(&path, root)?,
                    title,
                    ticket_type,
                    status,
                    project,
                    team,
                    closed_at: closed_at
                        .map(|value| stored_timestamp(value, root))
                        .transpose()?,
                    activity_at: stored_timestamp(activity_at, root)?,
                    activity_source: stored_activity_source(&activity_source, root)?,
                    comments,
                })
            },
        )
        .collect::<Result<Vec<_>, _>>()?;
    let mut item_ids = BTreeSet::new();
    for (_, _, context) in &contexts {
        if context.kind == DiscoveryContextKind::Active {
            let (branch_kind, branch_item_id) = stored_authoring_branch(
                context
                    .branch
                    .as_deref()
                    .expect("validated active context branch"),
            )
            .expect("validated active context branch");
            if !items.iter().any(|item| {
                item.context == context.worktree
                    && item.id == branch_item_id
                    && item.kind == branch_kind
            }) {
                return Err(snapshot_index_error(
                    root,
                    "stored active context does not contain its branch-identified item",
                ));
            }
        }
    }
    // What the reads present is `read::Presentation`'s rule (Table A of the
    // fast-writes design). Any other item the index holds twice is not what a
    // store writes.
    let presented: BTreeSet<&Path> = contexts
        .iter()
        .filter(|(_, presented, _)| *presented)
        .map(|(_, _, context)| context.worktree.as_path())
        .collect();
    items.retain(|item| {
        presented.contains(item.context.as_path())
            && !(item.context == root && presentation.hides_primary_item(&item.id.to_string()))
    });
    for item in &items {
        if !item_ids.insert(item.id.clone()) || !insert_comment_ids(&item.comments, &mut item_ids) {
            return Err(snapshot_index_error(
                root,
                "stored item ID is not globally unique",
            ));
        }
    }

    let problems = connection
        .prepare(
            "SELECT problems.context_id, contexts.worktree_path, problems.path, problems.code,
                    problems.guidance, problems.observed_at, problems.id
             FROM problems LEFT JOIN contexts ON contexts.id = problems.context_id
             WHERE problems.repository_id = ?1",
        )
        .and_then(|mut statement| {
            statement
                .query_map([*repository_id], |row| {
                    Ok((
                        row.get::<_, Option<i64>>(0)?,
                        row.get::<_, Option<String>>(1)?,
                        row.get::<_, Option<String>>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                        row.get::<_, i64>(5)?,
                        row.get::<_, i64>(6)?,
                    ))
                })?
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(|error| snapshot_index_error_source(root, error))?;
    let mut presented_problems = Vec::new();
    for (context_id, context, path, code, guidance, observed_at, id) in problems {
        let stored = context_id
            .map(|context_id| {
                contexts
                    .iter()
                    .find(|(row, _, _)| *row == context_id)
                    .zip(stored_kinds.get(&context_id))
                    .map(|((_, _, context), kind)| (kind, context))
                    .ok_or_else(|| {
                        snapshot_index_error(root, "stored problem names a context not stored")
                    })
            })
            .transpose()?;
        // Each is presented where `index status` lists it.
        let (context, path) = match stored {
            Some((kind, stored)) => {
                match presentation.place_problem(kind, stored.worktree == root, path.as_deref()) {
                    read::ProblemPlacement::Primary => {
                        let item = stored
                            .item_id
                            .as_ref()
                            .expect("validated invalid context item");
                        (
                            Some(root_path.to_owned()),
                            Some(read::invalid_context_problem_path(
                                &format!(".manyhands/worktrees/{item}"),
                                path.as_deref(),
                            )),
                        )
                    }
                    read::ProblemPlacement::Hidden => continue,
                    read::ProblemPlacement::Own => (context, path),
                }
            }
            None => (context, path),
        };
        presented_problems.push((
            (
                observed_at,
                context.clone(),
                path.clone(),
                code.clone(),
                guidance.clone(),
                id,
            ),
            DiscoveryProblem {
                context: context
                    .as_deref()
                    .map(|value| stored_absolute_path(value, root))
                    .transpose()?,
                path: path
                    .as_deref()
                    .map(|value| stored_relative_path(value, root))
                    .transpose()?,
                code,
                guidance,
                observed_at: stored_timestamp(observed_at, root)?,
            },
        ));
    }
    // The order the index sorts its rows in, as they are presented.
    presented_problems.sort_by(|(left, _), (right, _)| left.cmp(right));
    let problems = presented_problems
        .into_iter()
        .map(|(_, problem)| problem)
        .collect();

    Ok(RepositorySnapshot {
        root: root.to_owned(),
        configuration,
        refresh_required,
        contexts: contexts
            .into_iter()
            .map(|(_, _, context)| context)
            .collect(),
        items,
        problems,
        remote: remote::state::read_snapshot(connection, *repository_id)?,
    })
}

fn read_stored_comments(
    connection: &rusqlite::Connection,
    root: &Path,
    item_row_id: i64,
) -> Result<Vec<DiscoveredCommentThread>, RepositoryError> {
    let comments = connection
        .prepare(
            "SELECT comment_id, parent_comment_id, canonical_path, created_at
         FROM discovered_comments WHERE item_id = ?1
         ORDER BY created_at ASC, comment_id ASC, id ASC",
        )
        .and_then(|mut statement| {
            statement
                .query_map([item_row_id], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, Option<String>>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, i64>(3)?,
                    ))
                })?
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(|error| snapshot_index_error_source(root, error))?
        .into_iter()
        .map(|(id, parent_id, path, created_at)| {
            Ok(StoredComment {
                id: stored_item_id(&id, root)?,
                parent_id: parent_id
                    .as_deref()
                    .map(|value| stored_item_id(value, root))
                    .transpose()?,
                path: stored_relative_path(&path, root)?,
                created_at: stored_timestamp(created_at, root)?,
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    let ids = comments
        .iter()
        .map(|comment| comment.id.clone())
        .collect::<BTreeSet<_>>();
    if comments.iter().any(|comment| {
        comment
            .parent_id
            .as_ref()
            .is_some_and(|parent| !ids.contains(parent))
    }) {
        return Err(snapshot_index_error(root, "comment parent is missing"));
    }
    let threads = stored_comment_children(&comments, root)?;
    if comment_threads_len(&threads) != comments.len() {
        return Err(snapshot_index_error(root, "comment tree is cyclic"));
    }
    Ok(threads)
}

/// A stored comment whose replies are being read: those done, and those
/// still to read.
struct StoredInProgress<'comments> {
    comment: &'comments StoredComment,
    replies: Vec<DiscoveredCommentThread>,
    pending: std::slice::Iter<'comments, &'comments StoredComment>,
}

/// The stored comments as threads, from the root comments down, each
/// level in the order `comments` has them. A comment that is its own
/// ancestor is an error. The comments still to read at each level are kept
/// on a stack of their own, so that no depth of replies uses the call
/// stack.
fn stored_comment_children(
    comments: &[StoredComment],
    root: &Path,
) -> Result<Vec<DiscoveredCommentThread>, RepositoryError> {
    let mut by_parent = BTreeMap::<Option<canonical::ItemId>, Vec<&StoredComment>>::new();
    for comment in comments {
        by_parent
            .entry(comment.parent_id.clone())
            .or_default()
            .push(comment);
    }
    let children_of = |parent: Option<&canonical::ItemId>| {
        by_parent
            .get(&parent.cloned())
            .map_or(&[][..], Vec::as_slice)
            .iter()
    };
    let mut ancestors = BTreeSet::new();
    let mut roots = Vec::new();
    let mut root_pending = children_of(None);
    let mut open: Vec<StoredInProgress<'_>> = Vec::new();
    loop {
        let next = match open.last_mut() {
            Some(top) => top.pending.next(),
            None => root_pending.next(),
        };
        match next {
            Some(&comment) => {
                if !ancestors.insert(comment.id.clone()) {
                    return Err(snapshot_index_error(root, "comment tree is cyclic"));
                }
                open.push(StoredInProgress {
                    comment,
                    replies: Vec::new(),
                    pending: children_of(Some(&comment.id)),
                });
            }
            None => {
                let Some(done) = open.pop() else {
                    return Ok(roots);
                };
                ancestors.remove(&done.comment.id);
                let thread = DiscoveredCommentThread {
                    id: done.comment.id.clone(),
                    path: done.comment.path.clone(),
                    created_at: done.comment.created_at,
                    replies: done.replies,
                };
                match open.last_mut() {
                    Some(parent) => parent.replies.push(thread),
                    None => roots.push(thread),
                }
            }
        }
    }
}

/// How many comments there are in `threads`, replies included.
fn comment_threads_len(threads: &[DiscoveredCommentThread]) -> usize {
    let mut count = 0;
    let mut pending = vec![threads.iter()];
    while let Some(level) = pending.last_mut() {
        match level.next() {
            Some(thread) => {
                count += 1;
                pending.push(thread.replies.iter());
            }
            None => {
                pending.pop();
            }
        }
    }
    count
}

/// Adds the ID of each comment of `comments`, a comment before its replies,
/// to `ids`; false at the first that `ids` already has.
fn insert_comment_ids(
    comments: &[DiscoveredCommentThread],
    ids: &mut BTreeSet<canonical::ItemId>,
) -> bool {
    let mut pending = vec![comments.iter()];
    while let Some(level) = pending.last_mut() {
        match level.next() {
            Some(comment) => {
                if !ids.insert(comment.id.clone()) {
                    return false;
                }
                pending.push(comment.replies.iter());
            }
            None => {
                pending.pop();
            }
        }
    }
    true
}

fn stored_item_id(value: &str, root: &Path) -> Result<canonical::ItemId, RepositoryError> {
    value
        .parse()
        .map_err(|_| snapshot_index_error(root, "stored item ID is invalid"))
}
fn stored_configuration(
    state: &str,
    primary_branch: Option<String>,
    publication_remote: Option<String>,
    invalid_code: Option<String>,
    guidance: Option<String>,
    root: &Path,
) -> Result<SnapshotConfiguration, RepositoryError> {
    match state {
        "missing"
            if primary_branch.is_none()
                && publication_remote.is_none()
                && invalid_code.is_none()
                && guidance.is_none() =>
        {
            Ok(SnapshotConfiguration::Missing)
        }
        "valid" if invalid_code.is_none() && guidance.is_none() => primary_branch
            .filter(|branch| !branch.is_empty())
            .map(|primary_branch| {
                let mut source = format!(
                    "format_version = 1\nprimary_branch = {}\n",
                    toml::Value::String(primary_branch)
                );
                if let Some(remote) = publication_remote {
                    source.push_str(&format!(
                        "publication_remote = {}\n",
                        toml::Value::String(remote)
                    ));
                }
                let configuration = canonical::parse_repository_config(&source)
                    .map_err(|_| snapshot_index_error(root, "valid configuration is invalid"))?;
                Ok(SnapshotConfiguration::Valid {
                    primary_branch: configuration.primary_branch,
                    publication_remote: configuration.publication_remote,
                })
            })
            .unwrap_or_else(|| {
                Err(snapshot_index_error(
                    root,
                    "valid configuration is incomplete",
                ))
            }),
        "invalid" if primary_branch.is_none() && publication_remote.is_none() => {
            let code = invalid_code
                .as_deref()
                .and_then(stored_validation_code)
                .ok_or_else(|| {
                    snapshot_index_error(root, "invalid configuration code is invalid")
                })?;
            let guidance = guidance
                .filter(|guidance| !guidance.is_empty())
                .ok_or_else(|| {
                    snapshot_index_error(root, "invalid configuration guidance is missing")
                })?;
            Ok(SnapshotConfiguration::Invalid { code, guidance })
        }
        _ => Err(snapshot_index_error(
            root,
            "configuration observation is invalid",
        )),
    }
}
fn stored_validation_code(value: &str) -> Option<canonical::ValidationCode> {
    match value {
        "invalid-path" => Some(canonical::ValidationCode::InvalidPath),
        "missing-front-matter" => Some(canonical::ValidationCode::MissingFrontMatter),
        "malformed-front-matter" => Some(canonical::ValidationCode::MalformedFrontMatter),
        "malformed-configuration" => Some(canonical::ValidationCode::MalformedConfiguration),
        "missing-field" => Some(canonical::ValidationCode::MissingField),
        "invalid-field" => Some(canonical::ValidationCode::InvalidField),
        "kind-path-mismatch" => Some(canonical::ValidationCode::KindPathMismatch),
        "duplicate-id" => Some(canonical::ValidationCode::DuplicateId),
        "missing-comment-item" => Some(canonical::ValidationCode::MissingCommentItem),
        "missing-parent" => Some(canonical::ValidationCode::MissingParent),
        "cross-item-parent" => Some(canonical::ValidationCode::CrossItemParent),
        "comment-cycle" => Some(canonical::ValidationCode::CommentCycle),
        _ => None,
    }
}
fn stored_timestamp(value: i64, root: &Path) -> Result<OffsetDateTime, RepositoryError> {
    OffsetDateTime::from_unix_timestamp(value)
        .map_err(|_| snapshot_index_error(root, "stored timestamp is invalid"))
}
fn stored_absolute_path(value: &str, root: &Path) -> Result<PathBuf, RepositoryError> {
    let path = PathBuf::from(value);
    if path.is_absolute() {
        Ok(path)
    } else {
        Err(snapshot_index_error(
            root,
            "stored absolute path is invalid",
        ))
    }
}
fn stored_relative_path(value: &str, root: &Path) -> Result<PathBuf, RepositoryError> {
    let path = PathBuf::from(value);
    if !path.as_os_str().is_empty()
        && !path.is_absolute()
        && !(cfg!(windows) && value.contains('\\'))
        && !value
            .split('/')
            .any(|component| component.is_empty() || component == "." || component == "..")
        && !path
            .components()
            .any(|component| matches!(component, std::path::Component::ParentDir))
    {
        Ok(path)
    } else {
        Err(snapshot_index_error(
            root,
            "stored relative path is invalid",
        ))
    }
}
fn stored_item_metadata(
    kind: AuthoringKind,
    title: &str,
    (ticket_type, status, project, team): (
        &Option<String>,
        &Option<String>,
        &Option<String>,
        &Option<String>,
    ),
    closed_at: Option<i64>,
    root: &Path,
) -> Result<(), RepositoryError> {
    stored_text(title, root)?;
    match kind {
        AuthoringKind::Document
            if ticket_type.is_none()
                && status.is_none()
                && project.is_none()
                && team.is_none()
                && closed_at.is_none() =>
        {
            Ok(())
        }
        AuthoringKind::Ticket => {
            for value in [ticket_type, status, project, team].into_iter().flatten() {
                stored_text(value, root)?;
            }
            if ticket_type.is_none() || status.is_none() {
                return Err(snapshot_index_error(root, "ticket metadata is incomplete"));
            }
            Ok(())
        }
        AuthoringKind::Document => Err(snapshot_index_error(root, "document has ticket metadata")),
    }
}
fn stored_text(value: &str, root: &Path) -> Result<(), RepositoryError> {
    if value.is_empty() || value.contains('\0') {
        Err(snapshot_index_error(root, "stored text is invalid"))
    } else {
        Ok(())
    }
}
fn stored_context_kind(value: &str, root: &Path) -> Result<DiscoveryContextKind, RepositoryError> {
    match value {
        "primary" => Ok(DiscoveryContextKind::Primary),
        "unverified" => Ok(DiscoveryContextKind::Unverified),
        "active" => Ok(DiscoveryContextKind::Active),
        "invalid" => Ok(DiscoveryContextKind::Invalid),
        _ => Err(snapshot_index_error(root, "stored context kind is invalid")),
    }
}
fn stored_context_fields(
    kind: DiscoveryContextKind,
    branch: Option<&str>,
    item_id: Option<&canonical::ItemId>,
    worktree: &Path,
    root: &Path,
) -> Result<(), RepositoryError> {
    if let Some(branch) = branch {
        let source = format!(
            "format_version = 1\nprimary_branch = {}\n",
            toml::Value::String(branch.to_owned())
        );
        canonical::parse_repository_config(&source)
            .map_err(|_| snapshot_index_error(root, "stored context branch is invalid"))?;
    }
    match kind {
        DiscoveryContextKind::Primary
            if branch.is_some() && item_id.is_none() && worktree == root =>
        {
            Ok(())
        }
        DiscoveryContextKind::Unverified if item_id.is_none() && worktree == root => Ok(()),
        DiscoveryContextKind::Active if branch.is_some() && item_id.is_some() => {
            let (branch, item_id) = match (branch, item_id) {
                (Some(branch), Some(item_id)) => (branch, item_id),
                _ => unreachable!(),
            };
            let expected_worktree = root.join(".manyhands/worktrees").join(item_id.to_string());
            let Some((_, branch_id)) = stored_authoring_branch(branch) else {
                return Err(snapshot_index_error(
                    root,
                    "stored active context branch is invalid",
                ));
            };
            if branch_id == *item_id && worktree == expected_worktree {
                Ok(())
            } else {
                Err(snapshot_index_error(
                    root,
                    "stored active context path or branch does not match its item",
                ))
            }
        }
        // An item worktree that is not a valid item context: it is the
        // directory of an item, with whatever branch is checked out there,
        // or none. Nothing reads it as an authoring branch.
        DiscoveryContextKind::Invalid
            if item_id.is_some_and(|item_id| {
                worktree == root.join(".manyhands/worktrees").join(item_id.to_string())
            }) =>
        {
            Ok(())
        }
        _ => Err(snapshot_index_error(
            root,
            "stored context fields are inconsistent",
        )),
    }
}

fn stored_authoring_branch(branch: &str) -> Option<(AuthoringKind, canonical::ItemId)> {
    let mut segments = branch.strip_prefix("manyhands/")?.split('/');
    let kind = match segments.next()? {
        "document" => AuthoringKind::Document,
        "ticket" => AuthoringKind::Ticket,
        _ => return None,
    };
    let item_id = segments.next()?.parse().ok()?;
    (segments.next().is_none()).then_some((kind, item_id))
}
fn stored_authoring_kind(value: &str, root: &Path) -> Result<AuthoringKind, RepositoryError> {
    match value {
        "document" => Ok(AuthoringKind::Document),
        "ticket" => Ok(AuthoringKind::Ticket),
        _ => Err(snapshot_index_error(root, "stored item kind is invalid")),
    }
}
fn stored_activity_source(
    value: &str,
    root: &Path,
) -> Result<DiscoveryActivitySource, RepositoryError> {
    match value {
        "git" => Ok(DiscoveryActivitySource::GitCommit),
        "filesystem" => Ok(DiscoveryActivitySource::UncommittedFilesystem),
        _ => Err(snapshot_index_error(
            root,
            "stored activity source is invalid",
        )),
    }
}
fn snapshot_index_error(root: &Path, message: impl fmt::Display) -> RepositoryError {
    RepositoryError::new(
        RepositoryOperation::RepositorySnapshot,
        Some(root.to_owned()),
        RepositoryErrorKind::IndexUnavailable,
        message,
    )
}
fn snapshot_index_error_source(
    root: &Path,
    error: impl std::error::Error + Send + Sync + 'static,
) -> RepositoryError {
    RepositoryError::with_source(
        RepositoryOperation::RepositorySnapshot,
        Some(root.to_owned()),
        RepositoryErrorKind::IndexUnavailable,
        error,
    )
}

fn default_data_directory() -> Result<PathBuf, RepositoryError> {
    resolve_default_data_directory(
        directories::ProjectDirs::from("com", "manyhands", "Manyhands")
            .map(|directories| directories.data_local_dir().to_owned()),
    )
}

/// The editing context of the item `item_id`, by the names every
/// context is given. Neither its branch nor its worktree is looked at.
fn item_context(root: &Path, kind: AuthoringKind, item_id: canonical::ItemId) -> ItemContext {
    ItemContext {
        root: root.to_owned(),
        kind,
        branch: format!("manyhands/{}/{item_id}", authoring_kind_segment(&kind)),
        worktree: root.join(".manyhands/worktrees").join(item_id.to_string()),
        item_id,
    }
}

fn authoring_kind_segment(kind: &AuthoringKind) -> &'static str {
    match kind {
        AuthoringKind::Document => "document",
        AuthoringKind::Ticket => "ticket",
    }
}

fn authoring_error(
    operation: RepositoryOperation,
    root: &Path,
    kind: RepositoryErrorKind,
    message: impl fmt::Display,
) -> RepositoryError {
    RepositoryError::new(operation, Some(root.to_owned()), kind, message)
}

fn owned_document_path(
    path: &Path,
    operation: RepositoryOperation,
    context: &ItemContext,
) -> Result<PathBuf, RepositoryError> {
    canonical::parse_item(path, &canonical_document_probe(&context.item_id)).map_err(
        |problem| {
            authoring_error(
                operation,
                &context.root,
                RepositoryErrorKind::InvalidPath,
                problem.message,
            )
        },
    )?;
    if !path.starts_with("docs") {
        return Err(authoring_error(
            operation,
            &context.root,
            RepositoryErrorKind::InvalidPath,
            "document paths must be below docs",
        ));
    }
    Ok(path.to_owned())
}

fn canonical_document_probe(item_id: &canonical::ItemId) -> String {
    canonical::serialize_item(&canonical::CanonicalItem::Document(canonical::Document {
        id: item_id.clone(),
        title: "probe".to_owned(),
        body: String::new(),
        unknown: serde_yaml::Mapping::new(),
    }))
    .expect("fixed probe document is valid")
}

#[cfg(unix)]
fn run_owned_path_hook(root: &Path, relative: &Path, boundary: OwnedPathBoundary) {
    let hook = OWNED_PATH_HOOK.get().and_then(|installed| {
        let mut installed = installed.lock().expect("test owned-path hook lock");
        installed
            .iter()
            .position(|(expected_root, path, installed_boundary, _)| {
                expected_root
                    .as_ref()
                    .is_none_or(|expected_root| expected_root == root)
                    && path == relative
                    && *installed_boundary == boundary
            })
            .map(|position| installed.remove(position))
    });
    // Remove the hook before calling it so a panic cannot leak it into another test.
    if let Some((_, _, _, hook)) = hook {
        hook();
    }
}

#[cfg(unix)]
fn owned_leaf(
    relative: &Path,
    operation: RepositoryOperation,
    repository_root: &Path,
) -> Result<CString, RepositoryError> {
    let leaf = relative.file_name().ok_or_else(|| {
        authoring_error(
            operation,
            repository_root,
            RepositoryErrorKind::InvalidPath,
            "an owned path needs a file name",
        )
    })?;
    CString::new(leaf.as_bytes()).map_err(|_| {
        authoring_error(
            operation,
            repository_root,
            RepositoryErrorKind::InvalidPath,
            "owned paths cannot contain NUL",
        )
    })
}

#[cfg(unix)]
fn owned_parent_directory(
    root: &Path,
    relative: &Path,
    create: bool,
    operation: RepositoryOperation,
    repository_root: &Path,
) -> Result<std::fs::File, RepositoryError> {
    let mut directory = native_resolution::open_directory(root)
        .map_err(|error| RepositoryError::io(operation, Some(repository_root.to_owned()), error))?;
    let parent = relative.parent().ok_or_else(|| {
        authoring_error(
            operation,
            repository_root,
            RepositoryErrorKind::InvalidPath,
            "an owned path needs a parent directory",
        )
    })?;
    for component in parent.components() {
        let std::path::Component::Normal(component) = component else {
            return Err(authoring_error(
                operation,
                repository_root,
                RepositoryErrorKind::InvalidPath,
                "owned paths must be relative",
            ));
        };
        let name = CString::new(component.as_bytes()).map_err(|_| {
            authoring_error(
                operation,
                repository_root,
                RepositoryErrorKind::InvalidPath,
                "owned paths cannot contain NUL",
            )
        })?;
        let mut fd = unsafe {
            libc::openat(
                directory.as_raw_fd(),
                name.as_ptr(),
                libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
            )
        };
        if fd < 0
            && std::io::Error::last_os_error().kind() == std::io::ErrorKind::NotFound
            && create
        {
            if unsafe { libc::mkdirat(directory.as_raw_fd(), name.as_ptr(), 0o755) } < 0
                && std::io::Error::last_os_error().kind() != std::io::ErrorKind::AlreadyExists
            {
                return Err(RepositoryError::io(
                    operation,
                    Some(repository_root.to_owned()),
                    std::io::Error::last_os_error(),
                ));
            }
            fd = unsafe {
                libc::openat(
                    directory.as_raw_fd(),
                    name.as_ptr(),
                    libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
                )
            };
        }
        if fd < 0 {
            return Err(authoring_error(
                operation,
                repository_root,
                RepositoryErrorKind::InvalidPath,
                "an owned parent must be a real directory",
            ));
        }
        directory = unsafe { std::fs::File::from_raw_fd(fd) };
    }
    Ok(directory)
}

/// What reading one file for a read service found.
enum GuardedFile {
    Found {
        bytes: Vec<u8>,
        /// From the opened file itself, where the platform says.
        modified: Option<SystemTime>,
    },
    /// Nothing is at the path.
    Missing,
    /// Something is there that is not a regular file reached through real
    /// directories: a symbolic link, a directory, a pipe, a device.
    NotAFile,
}

/// Reads `root/relative` for a read service, following no symbolic link
/// below `root` and never waiting on what it opens.
///
/// This is the read-only sibling of `owned_file_bytes`: it creates nothing,
/// runs no test hook, and tells its outcomes apart. Each directory is opened
/// through the one before it without following links, and so is the file,
/// which is opened non-blocking so that a pipe cannot hold the read. The
/// file's type and modification time come from the descriptor that was
/// opened, not from a second look at the path.
///
/// A missing component, or one whose name is too long to exist, is
/// `Missing`. A component that is a symbolic link or not a directory, and a
/// file that is a link, a socket or otherwise not a regular file, is
/// `NotAFile`. Every other failure, such as a file or directory this user
/// may not open, is the error itself.
#[cfg(unix)]
fn guarded_file(root: &Path, relative: &Path) -> std::io::Result<GuardedFile> {
    // Without a bound nothing is too large.
    guarded_file_within(root, relative, None).map(|file| file.unwrap_or(GuardedFile::NotAFile))
}

/// `guarded_file`, reading at most `limit` bytes when there is one: `None`
/// for a regular file that holds more, of which nothing is returned.
#[cfg(unix)]
fn guarded_file_within(
    root: &Path,
    relative: &Path,
    limit: Option<u64>,
) -> std::io::Result<Option<GuardedFile>> {
    use std::io::{Error, ErrorKind};

    fn name(text: &std::ffi::OsStr) -> std::io::Result<CString> {
        CString::new(text.as_bytes()).map_err(|_| Error::from(ErrorKind::InvalidInput))
    }
    fn opened(descriptor: libc::c_int) -> std::io::Result<std::fs::File> {
        if descriptor < 0 {
            Err(Error::last_os_error())
        } else {
            Ok(unsafe { std::fs::File::from_raw_fd(descriptor) })
        }
    }
    /// `None` for a failure that is not about what is at the path.
    fn absent(error: &Error) -> Option<GuardedFile> {
        match error.raw_os_error() {
            // A name too long to exist names nothing.
            Some(libc::ENOENT | libc::ENAMETOOLONG) => Some(GuardedFile::Missing),
            // A symbolic link is ELOOP, or EMLINK on some systems; a socket
            // is ENXIO.
            Some(libc::ELOOP | libc::EMLINK | libc::ENOTDIR | libc::ENXIO) => {
                Some(GuardedFile::NotAFile)
            }
            // macOS refuses to open a socket with this instead. Elsewhere
            // the code keeps its own meaning and is the error itself.
            #[cfg(target_vendor = "apple")]
            Some(libc::EOPNOTSUPP) => Some(GuardedFile::NotAFile),
            _ => None,
        }
    }

    let directory_flags = libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC;
    let root_name = name(root.as_os_str())?;
    let mut directory = opened(unsafe { libc::open(root_name.as_ptr(), directory_flags) })?;
    let mut components = relative.components().peekable();
    while let Some(component) = components.next() {
        let std::path::Component::Normal(component) = component else {
            return Err(Error::from(ErrorKind::InvalidInput));
        };
        let component = name(component)?;
        let is_file = components.peek().is_none();
        let flags = if is_file {
            libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_NOCTTY | libc::O_CLOEXEC
        } else {
            directory_flags
        };
        let mut next = loop {
            let next =
                opened(unsafe { libc::openat(directory.as_raw_fd(), component.as_ptr(), flags) });
            match next {
                Ok(next) => break next,
                // Interrupted before anything was opened: ask again.
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(error) => return absent(&error).map(Some).ok_or(error),
            }
        };
        if !is_file {
            directory = next;
            continue;
        }
        let metadata = next.metadata()?;
        if !metadata.is_file() {
            return Ok(Some(GuardedFile::NotAFile));
        }
        let mut bytes = Vec::new();
        match limit {
            None => {
                next.read_to_end(&mut bytes)?;
            }
            Some(limit) => {
                if metadata.len() > limit {
                    return Ok(None);
                }
                // One byte past the bound shows a file that grew since.
                (&mut next)
                    .take(limit.saturating_add(1))
                    .read_to_end(&mut bytes)?;
                if bytes.len() as u64 > limit {
                    return Ok(None);
                }
            }
        }
        return Ok(Some(GuardedFile::Found {
            bytes,
            modified: metadata.modified().ok(),
        }));
    }
    // An empty path names the root, which is not a file.
    Ok(Some(GuardedFile::NotAFile))
}

#[cfg(unix)]
pub(crate) fn owned_file_bytes(
    root: &Path,
    relative: &Path,
    operation: RepositoryOperation,
    repository_root: &Path,
) -> Result<Option<Vec<u8>>, RepositoryError> {
    owned_file_bytes_with_mode_policy(root, relative, operation, repository_root, false)
}

/// Resolution images must be regular and non-executable on the same no-follow
/// descriptor used to read their bytes, not a separate pathname metadata check.
pub(crate) fn owned_resolution_file_bytes(
    root: &Path,
    relative: &Path,
    operation: RepositoryOperation,
    repository_root: &Path,
) -> Result<Option<Vec<u8>>, RepositoryError> {
    #[cfg(unix)]
    {
        owned_file_bytes_with_mode_policy(root, relative, operation, repository_root, true)
    }
    #[cfg(not(unix))]
    {
        owned_file_bytes(root, relative, operation, repository_root)
    }
}

#[cfg(unix)]
fn owned_file_bytes_with_mode_policy(
    root: &Path,
    relative: &Path,
    operation: RepositoryOperation,
    repository_root: &Path,
    require_non_executable: bool,
) -> Result<Option<Vec<u8>>, RepositoryError> {
    run_owned_path_hook(root, relative, OwnedPathBoundary::Read);
    let parent_path = relative.parent().ok_or_else(|| {
        authoring_error(
            operation,
            repository_root,
            RepositoryErrorKind::InvalidPath,
            "an owned path needs a parent directory",
        )
    })?;
    let mut parent = native_resolution::open_directory(root)
        .map_err(|error| RepositoryError::io(operation, Some(repository_root.to_owned()), error))?;
    for component in parent_path.components() {
        let std::path::Component::Normal(name) = component else {
            return Err(authoring_error(
                operation,
                repository_root,
                RepositoryErrorKind::InvalidPath,
                "owned paths must be relative",
            ));
        };
        let name = CString::new(name.as_bytes()).map_err(|_| {
            authoring_error(
                operation,
                repository_root,
                RepositoryErrorKind::InvalidPath,
                "owned paths cannot contain NUL",
            )
        })?;
        parent = match native_resolution::open_directory_at(&parent, &name) {
            Ok(directory) => directory,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => {
                return Err(RepositoryError::io(
                    operation,
                    Some(repository_root.to_owned()),
                    error,
                ));
            }
        };
    }
    let leaf = owned_leaf(relative, operation, repository_root)?;
    let fd = unsafe {
        libc::openat(
            parent.as_raw_fd(),
            leaf.as_ptr(),
            libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK,
        )
    };
    if fd < 0 && std::io::Error::last_os_error().kind() == std::io::ErrorKind::NotFound {
        return Ok(None);
    }
    if fd < 0 {
        return Err(authoring_error(
            operation,
            repository_root,
            RepositoryErrorKind::InvalidPath,
            "an owned path must be a regular non-symlink file",
        ));
    }
    let mut file = unsafe { std::fs::File::from_raw_fd(fd) };
    let metadata = file
        .metadata()
        .map_err(|error| RepositoryError::io(operation, Some(repository_root.to_owned()), error))?;
    if !metadata.is_file() || (require_non_executable && metadata.mode() & 0o111 != 0) {
        return Err(authoring_error(
            operation,
            repository_root,
            RepositoryErrorKind::InvalidPath,
            "an owned path must be a regular non-symlink file",
        ));
    }
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)
        .map_err(|error| RepositoryError::io(operation, Some(repository_root.to_owned()), error))?;
    Ok(Some(bytes))
}

#[cfg(windows)]
pub(crate) fn owned_file_bytes(
    root: &Path,
    relative: &Path,
    operation: RepositoryOperation,
    repository_root: &Path,
) -> Result<Option<Vec<u8>>, RepositoryError> {
    native_resolution::read_owned(root, relative)
        .map_err(|error| RepositoryError::io(operation, Some(repository_root.to_owned()), error))
}

#[cfg(not(any(unix, windows)))]
pub(crate) fn owned_file_bytes(
    _root: &Path,
    _relative: &Path,
    operation: RepositoryOperation,
    repository_root: &Path,
) -> Result<Option<Vec<u8>>, RepositoryError> {
    // Resolution must not fall back to path-based reads on platforms without
    // an equivalent descriptor-relative no-follow primitive.
    Err(authoring_error(
        operation,
        repository_root,
        RepositoryErrorKind::ExternalChange,
        "safe owned-file resolution is unavailable on this platform",
    ))
}

fn owned_prewrite_digest(bytes: Option<&[u8]>) -> [u8; 32] {
    let mut digest = blake3::Hasher::new();
    digest.update(b"manyhands-resolution-prewrite-v1\0");
    match bytes {
        Some(bytes) => {
            digest.update(&[1]);
            digest.update(&(bytes.len() as u64).to_be_bytes());
            digest.update(bytes);
        }
        None => {
            digest.update(&[0]);
        }
    }
    *digest.finalize().as_bytes()
}

#[cfg(unix)]
fn replace_owned_bytes(
    root: &Path,
    relative: &Path,
    bytes: &[u8],
    operation: RepositoryOperation,
    repository_root: &Path,
) -> Result<(), RepositoryError> {
    run_owned_path_hook(root, relative, OwnedPathBoundary::Replace);
    replace_owned_bytes_after_hook(root, relative, bytes, operation, repository_root)
}

#[cfg(unix)]
struct OwnedFileImage {
    bytes: Vec<u8>,
    device: u64,
    inode: u64,
}

#[cfg(unix)]
fn owned_file_image_at(
    parent: &std::fs::File,
    leaf: &CString,
    operation: RepositoryOperation,
    repository_root: &Path,
) -> Result<Option<OwnedFileImage>, RepositoryError> {
    let fd = unsafe {
        libc::openat(
            parent.as_raw_fd(),
            leaf.as_ptr(),
            libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK,
        )
    };
    if fd < 0 && std::io::Error::last_os_error().kind() == std::io::ErrorKind::NotFound {
        return Ok(None);
    }
    if fd < 0 {
        return Err(authoring_error(
            operation,
            repository_root,
            RepositoryErrorKind::InvalidPath,
            "an owned path must be a regular non-symlink file",
        ));
    }
    let mut file = unsafe { std::fs::File::from_raw_fd(fd) };
    let metadata = file
        .metadata()
        .map_err(|error| RepositoryError::io(operation, Some(repository_root.to_owned()), error))?;
    if !metadata.is_file() {
        return Err(authoring_error(
            operation,
            repository_root,
            RepositoryErrorKind::InvalidPath,
            "an owned path must be a regular non-symlink file",
        ));
    }
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)
        .map_err(|error| RepositoryError::io(operation, Some(repository_root.to_owned()), error))?;
    Ok(Some(OwnedFileImage {
        bytes,
        device: metadata.dev(),
        inode: metadata.ino(),
    }))
}

#[cfg(unix)]
fn owned_image_matches_at(
    parent: &std::fs::File,
    leaf: &CString,
    expected: &OwnedFileImage,
    operation: RepositoryOperation,
    repository_root: &Path,
) -> Result<bool, RepositoryError> {
    Ok(
        owned_file_image_at(parent, leaf, operation, repository_root)?.is_some_and(|observed| {
            observed.device == expected.device
                && observed.inode == expected.inode
                && observed.bytes == expected.bytes
        }),
    )
}

#[cfg(target_os = "linux")]
fn renameat2(
    source_parent: &std::fs::File,
    source: &CString,
    destination_parent: &std::fs::File,
    destination: &CString,
    flags: libc::c_uint,
) -> std::io::Result<()> {
    let result = unsafe {
        libc::syscall(
            libc::SYS_renameat2,
            source_parent.as_raw_fd(),
            source.as_ptr(),
            destination_parent.as_raw_fd(),
            destination.as_ptr(),
            flags,
        )
    };
    if result == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

#[cfg(target_os = "macos")]
fn renameat2(
    source_parent: &std::fs::File,
    source: &CString,
    destination_parent: &std::fs::File,
    destination: &CString,
    flags: libc::c_uint,
) -> std::io::Result<()> {
    let flags = match flags {
        1 => libc::RENAME_EXCL,
        2 => libc::RENAME_SWAP,
        _ => {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "invalid rename mode",
            ));
        }
    };
    let result = unsafe {
        libc::renameatx_np(
            source_parent.as_raw_fd(),
            source.as_ptr(),
            destination_parent.as_raw_fd(),
            destination.as_ptr(),
            flags,
        )
    };
    if result == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

#[cfg(all(unix, not(any(target_os = "linux", target_os = "macos"))))]
fn renameat2(
    _source_parent: &std::fs::File,
    _source: &CString,
    _destination_parent: &std::fs::File,
    _destination: &CString,
    _flags: libc::c_uint,
) -> std::io::Result<()> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "atomic guarded replacement is unavailable",
    ))
}

#[cfg(unix)]
fn unique_owned_temp_name() -> CString {
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);
    CString::new(format!(
        ".manyhands-write-{}-{}",
        std::process::id(),
        NEXT_TEMP.fetch_add(1, Ordering::Relaxed)
    ))
    .expect("fixed temporary name")
}

#[cfg(unix)]
fn write_owned_temp(
    parent: &std::fs::File,
    bytes: &[u8],
    retain_on_error: bool,
    operation: RepositoryOperation,
    repository_root: &Path,
) -> Result<(CString, OwnedFileImage), RepositoryError> {
    let temp = unique_owned_temp_name();
    let fd = unsafe {
        libc::openat(
            parent.as_raw_fd(),
            temp.as_ptr(),
            libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_NOFOLLOW | libc::O_CLOEXEC,
            0o600,
        )
    };
    if fd < 0 {
        return Err(RepositoryError::io(
            operation,
            Some(repository_root.to_owned()),
            std::io::Error::last_os_error(),
        ));
    }
    let mut file = unsafe { std::fs::File::from_raw_fd(fd) };
    if let Err(error) = file.write_all(bytes).and_then(|()| file.sync_all()) {
        if !retain_on_error {
            let _ = unsafe { libc::unlinkat(parent.as_raw_fd(), temp.as_ptr(), 0) };
        }
        return Err(RepositoryError::io(
            operation,
            Some(repository_root.to_owned()),
            error,
        ));
    }
    let metadata = file
        .metadata()
        .map_err(|error| RepositoryError::io(operation, Some(repository_root.to_owned()), error))?;
    Ok((
        temp,
        OwnedFileImage {
            bytes: bytes.to_vec(),
            device: metadata.dev(),
            inode: metadata.ino(),
        },
    ))
}

#[cfg(unix)]
fn owned_resolution_temp_directory(
    root: &Path,
    relative: &Path,
    operation: RepositoryOperation,
    repository_root: &Path,
) -> Result<std::fs::File, RepositoryError> {
    let Ok(repository) = git2::Repository::open(root) else {
        // This low-level helper also supports non-repository test callers.
        // They retain rather than clean up guarded leaves beside the target;
        // real synchronization always uses the private Git directory below.
        return owned_parent_directory(root, relative, true, operation, repository_root);
    };
    native_resolution::open_directory(repository.path())
        .map_err(|error| RepositoryError::io(operation, Some(repository_root.to_owned()), error))
}

#[cfg(unix)]
fn replace_owned_bytes_if_digest(
    root: &Path,
    relative: &Path,
    bytes: &[u8],
    expected_prewrite_digest: [u8; 32],
    operation: RepositoryOperation,
    repository_root: &Path,
) -> Result<(), RepositoryError> {
    let parent = owned_parent_directory(root, relative, true, operation, repository_root)?;
    let leaf = owned_leaf(relative, operation, repository_root)?;
    let expected = owned_file_image_at(&parent, &leaf, operation, repository_root)?;
    if owned_prewrite_digest(expected.as_ref().map(|image| image.bytes.as_slice()))
        != expected_prewrite_digest
    {
        return Err(authoring_error(
            operation,
            repository_root,
            RepositoryErrorKind::ExternalChange,
            "owned file changed before guarded replacement",
        ));
    }
    // The hook is intentionally after validating the descriptor image and
    // before the atomic directory-fd install, which is the relevant CAS race.
    run_owned_path_hook(root, relative, OwnedPathBoundary::Replace);
    // Put guarded temporary leaves in Git's private directory. An exchanged
    // old worktree image or suspicious source can then be retained without
    // becoming an untracked worktree file, and no guarded path unlinks it.
    let temp_parent = owned_resolution_temp_directory(root, relative, operation, repository_root)?;
    let (temp, written) = write_owned_temp(&temp_parent, bytes, true, operation, repository_root)?;
    match expected {
        Some(expected) => {
            // Check the target again after all pre-install work.
            if !owned_image_matches_at(&parent, &leaf, &expected, operation, repository_root)? {
                return Err(authoring_error(
                    operation,
                    repository_root,
                    RepositoryErrorKind::ExternalChange,
                    "owned file changed before guarded replacement",
                ));
            }
            // This hook deliberately runs after the temporary source is fully
            // written and synced, immediately before its atomic exchange.
            run_owned_path_hook(root, relative, OwnedPathBoundary::TempWritten);
            if !owned_image_matches_at(&parent, &leaf, &expected, operation, repository_root)? {
                return Err(authoring_error(
                    operation,
                    repository_root,
                    RepositoryErrorKind::ExternalChange,
                    "owned file changed before guarded replacement",
                ));
            }
            renameat2(&temp_parent, &temp, &parent, &leaf, 2).map_err(|error| {
                RepositoryError::io(operation, Some(repository_root.to_owned()), error)
            })?;
            // Both names are read back through no-follow descriptors. Never
            // infer the install from rename success: the source can have been
            // replaced or modified after it was synced.
            let installed =
                owned_image_matches_at(&parent, &leaf, &written, operation, repository_root)?;
            let displaced =
                owned_image_matches_at(&temp_parent, &temp, &expected, operation, repository_root)?;
            if !(installed && displaced) {
                // Persist the exchanged names before returning the fail-closed
                // result. Do not unlink or exchange either name here: at
                // least one may be external and no rollback is safe without
                // replacing it.
                parent.sync_all().map_err(|error| {
                    RepositoryError::io(operation, Some(repository_root.to_owned()), error)
                })?;
                return Err(authoring_error(
                    operation,
                    repository_root,
                    RepositoryErrorKind::ExternalChange,
                    "owned file changed during guarded replacement",
                ));
            }
            // Testable final cleanup boundary: a temp replacement here must
            // survive because guarded cleanup never pathname-unlinks it.
            run_owned_path_hook(root, relative, OwnedPathBoundary::TempVerified);
            // The exchanged former image is deliberately retained under its
            // private Git-directory name. A later substitution can never be
            // deleted by cleanup after this verification.
            temp_parent
                .sync_all()
                .and_then(|()| parent.sync_all())
                .map_err(|error| {
                    RepositoryError::io(operation, Some(repository_root.to_owned()), error)
                })
        }
        None => {
            // The same post-temp hook covers the expected-missing CAS case.
            run_owned_path_hook(root, relative, OwnedPathBoundary::TempWritten);
            match renameat2(&temp_parent, &temp, &parent, &leaf, 1) {
                Ok(()) => {
                    let installed = owned_image_matches_at(
                        &parent,
                        &leaf,
                        &written,
                        operation,
                        repository_root,
                    )?;
                    parent.sync_all().map_err(|error| {
                        RepositoryError::io(operation, Some(repository_root.to_owned()), error)
                    })?;
                    if installed {
                        Ok(())
                    } else {
                        Err(authoring_error(
                            operation,
                            repository_root,
                            RepositoryErrorKind::ExternalChange,
                            "owned file changed during guarded replacement",
                        ))
                    }
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                    Err(authoring_error(
                        operation,
                        repository_root,
                        RepositoryErrorKind::ExternalChange,
                        "owned file appeared before guarded replacement",
                    ))
                }
                Err(error) => Err(RepositoryError::io(
                    operation,
                    Some(repository_root.to_owned()),
                    error,
                )),
            }
        }
    }
}

#[cfg(unix)]
fn replace_owned_bytes_after_hook(
    root: &Path,
    relative: &Path,
    bytes: &[u8],
    operation: RepositoryOperation,
    repository_root: &Path,
) -> Result<(), RepositoryError> {
    let parent = owned_parent_directory(root, relative, true, operation, repository_root)?;
    let leaf = owned_leaf(relative, operation, repository_root)?;
    let (temp, _) = write_owned_temp(&parent, bytes, false, operation, repository_root)?;
    if unsafe {
        libc::renameat(
            parent.as_raw_fd(),
            temp.as_ptr(),
            parent.as_raw_fd(),
            leaf.as_ptr(),
        )
    } < 0
    {
        let error = std::io::Error::last_os_error();
        let _ = unsafe { libc::unlinkat(parent.as_raw_fd(), temp.as_ptr(), 0) };
        return Err(RepositoryError::io(
            operation,
            Some(repository_root.to_owned()),
            error,
        ));
    }
    Ok(())
}

fn owned_file_exists(
    root: &Path,
    relative: &Path,
    operation: RepositoryOperation,
    repository_root: &Path,
) -> Result<bool, RepositoryError> {
    #[cfg(unix)]
    return owned_file_bytes(root, relative, operation, repository_root)
        .map(|bytes| bytes.is_some());
    #[cfg(not(unix))]
    match std::fs::symlink_metadata(root.join(relative)) {
        Ok(metadata) if metadata.file_type().is_file() && !metadata.file_type().is_symlink() => {
            Ok(true)
        }
        Ok(_) => Err(authoring_error(
            operation,
            repository_root,
            RepositoryErrorKind::InvalidPath,
            "an owned path must be a regular non-symlink file",
        )),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(RepositoryError::io(
            operation,
            Some(repository_root.to_owned()),
            error,
        )),
    }
}

pub(crate) fn observe_owned_regular_file(
    root: &Path,
    relative: &Path,
    operation: RepositoryOperation,
    repository_root: &Path,
) -> Result<ExpectedPathObservation, RepositoryError> {
    #[cfg(unix)]
    return owned_file_bytes(root, relative, operation, repository_root).map(|bytes| {
        bytes.map_or(ExpectedPathObservation::Missing, |bytes| {
            ExpectedPathObservation::from_bytes(&bytes)
        })
    });
    #[cfg(not(unix))]
    {
        let path = root.join(relative);
        match std::fs::symlink_metadata(&path) {
            Ok(metadata)
                if metadata.file_type().is_file() && !metadata.file_type().is_symlink() =>
            {
                let bytes = std::fs::read(&path).map_err(|error| {
                    RepositoryError::io(operation, Some(repository_root.to_owned()), error)
                })?;
                Ok(ExpectedPathObservation::from_bytes(&bytes))
            }
            Ok(_) => Err(authoring_error(
                operation,
                repository_root,
                RepositoryErrorKind::InvalidPath,
                "an owned path must be a regular non-symlink file",
            )),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                Ok(ExpectedPathObservation::Missing)
            }
            Err(error) => Err(RepositoryError::io(
                operation,
                Some(repository_root.to_owned()),
                error,
            )),
        }
    }
}

fn ensure_expected_owned_observation(
    root: &Path,
    relative: &Path,
    expected: &ExpectedPathObservation,
    operation: RepositoryOperation,
    context: &ItemContext,
) -> Result<(), RepositoryError> {
    if observe_owned_regular_file(root, relative, operation, &context.root)? != *expected {
        return Err(RepositoryError::external_change_error(
            ExternalChangeDiagnostic {
                root: context.root.clone(),
                operation,
                item_id: context.item_id.clone(),
                context: context.worktree.clone(),
                path: relative.to_owned(),
                expectation: match expected {
                    ExpectedPathObservation::Missing => ExternalChangeExpectation::Missing,
                    ExpectedPathObservation::Blake3(_) => ExternalChangeExpectation::Changed,
                },
            },
        ));
    }
    Ok(())
}

/// Whether a document move that recorded `step` had removed its source by
/// then, so that a repeat expects the source missing whatever it observed at
/// first. The caller checks that the save moves.
fn source_removed_by(step: Option<LocalStep>) -> bool {
    matches!(
        step,
        Some(
            LocalStep::DocumentMoveObserved
                | LocalStep::AuthoringCheckpointObserved
                | LocalStep::AuthoritativeObserved
        )
    )
}

fn ensure_replayed_owned_destination(
    root: &Path,
    relative: &Path,
    intended: &[u8],
    uncompleted_expectation: &ExpectedPathObservation,
    operation: RepositoryOperation,
    context: &ItemContext,
) -> Result<(), RepositoryError> {
    let observed = observe_owned_regular_file(root, relative, operation, &context.root)?;
    match observed {
        ExpectedPathObservation::Missing => ensure_expected_owned_observation(
            root,
            relative,
            uncompleted_expectation,
            operation,
            context,
        ),
        _ if observed == ExpectedPathObservation::from_bytes(intended) => Ok(()),
        _ if observed == *uncompleted_expectation => Ok(()),
        _ => Err(RepositoryError::external_change_error(
            ExternalChangeDiagnostic {
                root: context.root.clone(),
                operation,
                item_id: context.item_id.clone(),
                context: context.worktree.clone(),
                path: relative.to_owned(),
                expectation: ExternalChangeExpectation::Changed,
            },
        )),
    }
}

fn source_exists(
    root: &Path,
    relative: &Path,
    operation: RepositoryOperation,
    repository_root: &Path,
) -> Result<bool, RepositoryError> {
    owned_file_exists(root, relative, operation, repository_root)
}

#[allow(clippy::needless_return)]
fn ensure_owned_file_removable(
    root: &Path,
    relative: &Path,
    operation: RepositoryOperation,
    repository_root: &Path,
) -> Result<(), RepositoryError> {
    #[cfg(unix)]
    {
        run_owned_path_hook(root, relative, OwnedPathBoundary::Remove);
        return owned_file_bytes(root, relative, operation, repository_root)?.map_or_else(
            || {
                Err(authoring_error(
                    operation,
                    repository_root,
                    RepositoryErrorKind::MissingAuthoringTarget,
                    "the owned file is missing",
                ))
            },
            |_| Ok(()),
        );
    }
    #[cfg(not(unix))]
    {
        if !owned_file_exists(root, relative, operation, repository_root)? {
            return Err(authoring_error(
                operation,
                repository_root,
                RepositoryErrorKind::MissingAuthoringTarget,
                "the owned file is missing",
            ));
        }
        Ok(())
    }
}

fn read_owned_item(
    root: &Path,
    relative: &Path,
    operation: RepositoryOperation,
    repository_root: &Path,
) -> Result<canonical::CanonicalItem, RepositoryError> {
    #[cfg(unix)]
    let source =
        owned_file_bytes(root, relative, operation, repository_root)?.ok_or_else(|| {
            authoring_error(
                operation,
                repository_root,
                RepositoryErrorKind::MissingAuthoringTarget,
                "the owned file is missing",
            )
        })?;
    #[cfg(not(unix))]
    let source = if !owned_file_exists(root, relative, operation, repository_root)? {
        return Err(authoring_error(
            operation,
            repository_root,
            RepositoryErrorKind::MissingAuthoringTarget,
            "the owned file is missing",
        ));
    } else {
        std::fs::read(root.join(relative)).map_err(|error| {
            RepositoryError::io(operation, Some(repository_root.to_owned()), error)
        })?
    };
    let source = String::from_utf8(source).map_err(|_| {
        authoring_error(
            operation,
            repository_root,
            RepositoryErrorKind::MissingAuthoringTarget,
            "the owned file is not canonical text",
        )
    })?;
    canonical::parse_item(relative, &source).map_err(|problem| {
        authoring_error(
            operation,
            repository_root,
            RepositoryErrorKind::MissingAuthoringTarget,
            problem.message,
        )
    })
}

pub(crate) fn write_owned_document(
    root: &Path,
    relative: &Path,
    bytes: &[u8],
    operation: RepositoryOperation,
    repository_root: &Path,
) -> Result<(), RepositoryError> {
    #[cfg(unix)]
    return replace_owned_bytes(root, relative, bytes, operation, repository_root);
    #[cfg(not(unix))]
    {
        ensure_safe_owned_parent(root, relative, operation, repository_root)?;
        let path = root.join(relative);
        let _ = owned_file_exists(root, relative, operation, repository_root)?;
        replace_bytes_atomically(&path, bytes, repository_root)
            .map_err(|error| error.for_operation(operation, repository_root))
    }
}

/// Replace an owned regular file only if its no-follow descriptor image still
/// equals the caller's durable pre-write observation.
pub(crate) fn write_owned_document_if_prewrite_digest(
    root: &Path,
    relative: &Path,
    bytes: &[u8],
    expected_prewrite_digest: [u8; 32],
    operation: RepositoryOperation,
    repository_root: &Path,
) -> Result<(), RepositoryError> {
    #[cfg(unix)]
    return replace_owned_bytes_if_digest(
        root,
        relative,
        bytes,
        expected_prewrite_digest,
        operation,
        repository_root,
    );
    #[cfg(windows)]
    {
        let repository = git2::Repository::open(root).map_err(|error| {
            RepositoryError::git(operation, Some(repository_root.to_owned()), error)
        })?;
        native_resolution::replace_owned(
            root,
            relative,
            repository.path(),
            bytes,
            expected_prewrite_digest,
        )
        .map_err(|error| {
            authoring_error(
                operation,
                repository_root,
                RepositoryErrorKind::ExternalChange,
                error,
            )
        })
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (root, relative, bytes, expected_prewrite_digest);
        // Do not silently downgrade durable resolution to path-based writes.
        Err(authoring_error(
            operation,
            repository_root,
            RepositoryErrorKind::ExternalChange,
            "safe guarded resolution is unavailable on this platform",
        ))
    }
}

#[allow(clippy::needless_return)]
fn ensure_safe_owned_parent(
    root: &Path,
    relative: &Path,
    operation: RepositoryOperation,
    repository_root: &Path,
) -> Result<(), RepositoryError> {
    #[cfg(unix)]
    {
        let _ = owned_parent_directory(root, relative, true, operation, repository_root)?;
        return Ok(());
    }
    #[cfg(not(unix))]
    {
        let parent = relative.parent().ok_or_else(|| {
            authoring_error(
                operation,
                repository_root,
                RepositoryErrorKind::InvalidPath,
                "an owned path needs a parent directory",
            )
        })?;
        let mut current = root.to_owned();
        for component in parent.components() {
            let std::path::Component::Normal(component) = component else {
                return Err(authoring_error(
                    operation,
                    repository_root,
                    RepositoryErrorKind::InvalidPath,
                    "owned paths must be relative",
                ));
            };
            current.push(component);
            match std::fs::symlink_metadata(&current) {
                Ok(metadata) if metadata.is_dir() && !metadata.file_type().is_symlink() => {}
                Ok(_) => {
                    return Err(authoring_error(
                        operation,
                        repository_root,
                        RepositoryErrorKind::InvalidPath,
                        "an owned parent must be a real directory",
                    ));
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    std::fs::create_dir(&current).map_err(|error| {
                        RepositoryError::io(operation, Some(repository_root.to_owned()), error)
                    })?
                }
                Err(error) => {
                    return Err(RepositoryError::io(
                        operation,
                        Some(repository_root.to_owned()),
                        error,
                    ));
                }
            }
        }
        Ok(())
    }
}

#[allow(clippy::needless_return)]
fn validate_safe_owned_parent(
    root: &Path,
    relative: &Path,
    operation: RepositoryOperation,
    repository_root: &Path,
) -> Result<(), RepositoryError> {
    #[cfg(unix)]
    {
        let root_name = CString::new(root.as_os_str().as_bytes()).map_err(|_| {
            authoring_error(
                operation,
                repository_root,
                RepositoryErrorKind::InvalidPath,
                "root cannot contain NUL",
            )
        })?;
        let root_fd = unsafe {
            libc::open(
                root_name.as_ptr(),
                libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
            )
        };
        if root_fd < 0 {
            return Err(RepositoryError::io(
                operation,
                Some(repository_root.to_owned()),
                std::io::Error::last_os_error(),
            ));
        }
        let mut directory = unsafe { std::fs::File::from_raw_fd(root_fd) };
        let parent = relative.parent().ok_or_else(|| {
            authoring_error(
                operation,
                repository_root,
                RepositoryErrorKind::InvalidPath,
                "an owned path needs a parent directory",
            )
        })?;
        for component in parent.components() {
            let std::path::Component::Normal(component) = component else {
                return Err(authoring_error(
                    operation,
                    repository_root,
                    RepositoryErrorKind::InvalidPath,
                    "owned paths must be relative",
                ));
            };
            let name = CString::new(component.as_bytes()).map_err(|_| {
                authoring_error(
                    operation,
                    repository_root,
                    RepositoryErrorKind::InvalidPath,
                    "owned paths cannot contain NUL",
                )
            })?;
            let fd = unsafe {
                libc::openat(
                    directory.as_raw_fd(),
                    name.as_ptr(),
                    libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
                )
            };
            if fd < 0 && std::io::Error::last_os_error().kind() == std::io::ErrorKind::NotFound {
                return Ok(());
            }
            if fd < 0 {
                return Err(authoring_error(
                    operation,
                    repository_root,
                    RepositoryErrorKind::InvalidPath,
                    "an owned parent must be a real directory",
                ));
            }
            directory = unsafe { std::fs::File::from_raw_fd(fd) };
        }
        return Ok(());
    }
    #[cfg(not(unix))]
    {
        let parent = relative.parent().ok_or_else(|| {
            authoring_error(
                operation,
                repository_root,
                RepositoryErrorKind::InvalidPath,
                "an owned path needs a parent directory",
            )
        })?;
        let mut current = root.to_owned();
        for component in parent.components() {
            let std::path::Component::Normal(component) = component else {
                return Err(authoring_error(
                    operation,
                    repository_root,
                    RepositoryErrorKind::InvalidPath,
                    "owned paths must be relative",
                ));
            };
            current.push(component);
            match std::fs::symlink_metadata(&current) {
                Ok(metadata) if metadata.is_dir() && !metadata.file_type().is_symlink() => {}
                Ok(_) => {
                    return Err(authoring_error(
                        operation,
                        repository_root,
                        RepositoryErrorKind::InvalidPath,
                        "an owned parent must be a real directory",
                    ));
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
                Err(error) => {
                    return Err(RepositoryError::io(
                        operation,
                        Some(repository_root.to_owned()),
                        error,
                    ));
                }
            }
        }
        Ok(())
    }
}

#[allow(clippy::needless_return)]
fn remove_owned_file(
    root: &Path,
    relative: &Path,
    operation: RepositoryOperation,
    repository_root: &Path,
) -> Result<(), RepositoryError> {
    #[cfg(unix)]
    {
        let parent = owned_parent_directory(root, relative, false, operation, repository_root)?;
        let leaf = owned_leaf(relative, operation, repository_root)?;
        let result =
            unsafe { libc::unlinkat(std::os::fd::AsRawFd::as_raw_fd(&parent), leaf.as_ptr(), 0) };
        if result == 0 || std::io::Error::last_os_error().kind() == std::io::ErrorKind::NotFound {
            return Ok(());
        }
        return Err(RepositoryError::io(
            operation,
            Some(repository_root.to_owned()),
            std::io::Error::last_os_error(),
        ));
    }
    #[cfg(not(unix))]
    {
        if !owned_file_exists(root, relative, operation, repository_root)? {
            return Ok(());
        }
        std::fs::remove_file(root.join(relative)).map_err(|error| {
            RepositoryError::io(operation, Some(repository_root.to_owned()), error)
        })
    }
}

struct OwnedIndexLock {
    path: PathBuf,
    file: Option<std::fs::File>,
    published: bool,
}

impl Drop for OwnedIndexLock {
    fn drop(&mut self) {
        // Close before unlinking on Windows. Only remove the lock we created.
        drop(self.file.take());
        if !self.published {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

fn refresh_owned_index(
    repository: &Repository,
    committed_index: &Index,
    added_paths: &[&Path],
    removed_source: Option<&Path>,
) -> Result<(), Box<dyn std::error::Error>> {
    refresh_owned_index_with_policy(
        repository,
        committed_index,
        added_paths,
        removed_source,
        IndexRefreshPolicy::ReplaceOwned,
    )
}

#[derive(Clone, Copy)]
enum IndexRefreshPolicy {
    ReplaceOwned,
    AddMissing,
}

fn refresh_configuration_index(
    repository: &Repository,
    commit: git2::Oid,
    policy: IndexRefreshPolicy,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut committed = Index::new()?;
    committed.read_tree(&repository.find_commit(commit)?.tree()?)?;
    refresh_owned_index_with_policy(
        repository,
        &committed,
        &[Path::new(canonical::CONFIG_PATH)],
        None,
        policy,
    )
}

/// Brings the live index's configuration entry up to HEAD's, leaving every
/// other entry alone. An entry already there writes nothing, and takes no
/// lock. A failure is the caller's: the same request heals it.
fn publish_configuration_index(
    repository: &Repository,
    root: &Path,
    operation: RepositoryOperation,
) -> Result<(), RepositoryError> {
    let git = |error| RepositoryError::git(operation, Some(root.to_owned()), error);
    let head = repository
        .head()
        .and_then(|head| head.peel_to_commit())
        .map_err(git)?;
    let committed = configuration_entry_from_tree(&head.tree().map_err(git)?);
    let mut index = repository.index().map_err(git)?;
    index.read(false).map_err(git)?;
    let current = index
        .get_path(Path::new(canonical::CONFIG_PATH), 0)
        .map(|entry| (entry.id, entry.mode));
    if current == committed {
        return Ok(());
    }
    refresh_configuration_index(repository, head.id(), IndexRefreshPolicy::ReplaceOwned).map_err(
        |_| {
            RepositoryError::io(
                operation,
                Some(root.to_owned()),
                std::io::Error::other("the Git index could not be updated"),
            )
        },
    )
}

fn refresh_missing_configuration_index(
    repository: &Repository,
    root: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    let head = repository.head()?.peel_to_commit()?;
    let Some((blob, _)) = configuration_entry_from_tree(&head.tree()?) else {
        return Ok(());
    };
    let path = root.join(canonical::CONFIG_PATH);
    if regular_nonexecutable_file(&std::fs::symlink_metadata(&path)?)
        && read_configuration_bytes(root).ok().flatten().as_deref()
            == Some(repository.find_blob(blob)?.content())
    {
        refresh_configuration_index(repository, head.id(), IndexRefreshPolicy::AddMissing)?;
    }
    Ok(())
}

fn refresh_owned_index_with_policy(
    repository: &Repository,
    committed_index: &Index,
    added_paths: &[&Path],
    removed_source: Option<&Path>,
    policy: IndexRefreshPolicy,
) -> Result<(), Box<dyn std::error::Error>> {
    use std::io::Write;

    let index_path = repository.path().join("index");
    let lock_path = repository.path().join("index.lock");
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&lock_path)?;
    let mut lock = OwnedIndexLock {
        path: lock_path,
        file: Some(file),
        published: false,
    };

    // Take Git's lock before loading the live snapshot so cooperating Git
    // writers cannot stage unrelated changes between the read and publication.
    // Serialize a detached index: repository-backed writes may zero unrelated
    // racy entries' stat fields. Never replace the live contents with read_tree.
    let index_modified = match std::fs::metadata(&index_path) {
        Ok(metadata) => Some(metadata.modified()?),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(error.into()),
    };
    let scratch = tempfile::tempdir_in(repository.path())?;
    let scratch_index = scratch.path().join("index");
    if index_modified.is_some() {
        std::fs::copy(&index_path, &scratch_index)?;
    }
    let mut index = Index::open(&scratch_index)?;
    let mut changed = false;
    if let Some(source) = removed_source
        && (0..=3).any(|stage| index.get_path(source, stage).is_some())
    {
        index.remove_path(source)?;
        changed = true;
    }
    for path in added_paths {
        if matches!(policy, IndexRefreshPolicy::AddMissing)
            && (0..=3).any(|stage| index.get_path(path, stage).is_some())
        {
            continue;
        }
        let entry = committed_index
            .get_path(path, 0)
            .ok_or_else(|| git2::Error::from_str("the committed owned entry is missing"))?;
        if index.iter().any(|current| {
            (current.path.starts_with(&entry.path)
                && current.path.get(entry.path.len()) == Some(&b'/'))
                || (entry.path.starts_with(&current.path)
                    && entry.path.get(current.path.len()) == Some(&b'/'))
        }) {
            // A staged ancestor/descendant is not ours to displace. Leave the
            // entire live index intact rather than publish a partial repair.
            return Err(git2::Error::from_str(
                "an unrelated staged path collides with the owned entry",
            )
            .into());
        }
        let conflicted = (1..=3).any(|stage| index.get_path(path, stage).is_some());
        let matches = index
            .get_path(path, 0)
            .is_some_and(|current| current.id == entry.id && current.mode == entry.mode)
            && !conflicted;
        if !matches {
            if conflicted {
                index.conflict_remove(path)?;
            }
            index.add(&entry)?;
            changed = true;
        }
    }
    if changed {
        index.write()?;
        let bytes = std::fs::read(&scratch_index)?;
        let file = lock.file.as_mut().expect("the index lock is open");
        file.write_all(&bytes)?;
        // Advancing the index timestamp could make an unchanged cached stat
        // entry stop being racy, hiding an unrelated same-stat worktree edit.
        if let Some(index_modified) = index_modified {
            file.set_times(std::fs::FileTimes::new().set_modified(index_modified))?;
        }
        file.sync_all()?;
        drop(lock.file.take());
        std::fs::rename(&lock.path, &index_path)?;
        lock.published = true;
    }
    Ok(())
}

fn add_owned_blob(
    index: &mut Index,
    repository: &Repository,
    root: &Path,
    relative: &Path,
    operation: RepositoryOperation,
    repository_root: &Path,
) -> Result<(), RepositoryError> {
    #[cfg(unix)]
    let bytes = owned_file_bytes(root, relative, operation, repository_root)?.ok_or_else(|| {
        authoring_error(
            operation,
            repository_root,
            RepositoryErrorKind::MissingAuthoringTarget,
            "the checkpoint destination is missing",
        )
    })?;
    #[cfg(not(unix))]
    let bytes = if !owned_file_exists(root, relative, operation, repository_root)? {
        return Err(authoring_error(
            operation,
            repository_root,
            RepositoryErrorKind::MissingAuthoringTarget,
            "the checkpoint destination is missing",
        ));
    } else {
        std::fs::read(root.join(relative)).map_err(|error| {
            RepositoryError::io(operation, Some(repository_root.to_owned()), error)
        })?
    };
    let blob = repository.blob(&bytes).map_err(|error| {
        RepositoryError::git(operation, Some(repository_root.to_owned()), error)
    })?;
    index
        .add(&IndexEntry {
            ctime: git2::IndexTime::new(0, 0),
            mtime: git2::IndexTime::new(0, 0),
            dev: 0,
            ino: 0,
            mode: 0o100644,
            uid: 0,
            gid: 0,
            file_size: bytes.len() as u32,
            id: blob,
            flags: 0,
            flags_extended: 0,
            path: relative.as_os_str().as_encoded_bytes().to_vec(),
        })
        .map_err(|error| RepositoryError::git(operation, Some(repository_root.to_owned()), error))
}

fn validate_head_document_source(
    repository: &Repository,
    source_path: &Path,
    context: &ItemContext,
    operation: RepositoryOperation,
) -> Result<bool, RepositoryError> {
    let tree = repository
        .head()
        .and_then(|head| head.peel_to_tree())
        .map_err(|error| RepositoryError::git(operation, Some(context.root.clone()), error))?;
    let entry = match tree.get_path(source_path) {
        Ok(entry) => entry,
        Err(error) if error.code() == git2::ErrorCode::NotFound => return Ok(false),
        Err(error) => {
            return Err(RepositoryError::git(
                operation,
                Some(context.root.clone()),
                error,
            ));
        }
    };
    let blob = repository
        .find_blob(entry.id())
        .map_err(|error| RepositoryError::git(operation, Some(context.root.clone()), error))?;
    let source = std::str::from_utf8(blob.content()).map_err(|_| {
        authoring_error(
            operation,
            &context.root,
            RepositoryErrorKind::MissingAuthoringTarget,
            "the move source is not canonical text",
        )
    })?;
    match canonical::parse_item(source_path, source) {
        Ok(canonical::CanonicalItem::Document(document)) if document.id == context.item_id => {
            Ok(true)
        }
        _ => Err(authoring_error(
            operation,
            &context.root,
            RepositoryErrorKind::MissingAuthoringTarget,
            "the move source in context HEAD is not the selected document",
        )),
    }
}

fn authoring_item_matches(item: &canonical::CanonicalItem, context: &ItemContext) -> bool {
    match (item, &context.kind) {
        (canonical::CanonicalItem::Document(document), AuthoringKind::Document) => {
            document.id == context.item_id
        }
        (canonical::CanonicalItem::Ticket(ticket), AuthoringKind::Ticket) => {
            ticket.id == context.item_id
        }
        _ => false,
    }
}

fn canonical_item_has_id(item: &canonical::CanonicalItem, item_id: &canonical::ItemId) -> bool {
    match item {
        canonical::CanonicalItem::Document(document) => &document.id == item_id,
        canonical::CanonicalItem::Ticket(ticket) => &ticket.id == item_id,
        canonical::CanonicalItem::Comment(comment) => &comment.id == item_id,
    }
}

struct CanonicalContext {
    items: Vec<canonical::CanonicalItem>,
    candidates: Vec<canonical::CanonicalItem>,
}

fn canonical_context_at(
    root: &Path,
    operation: RepositoryOperation,
) -> Result<CanonicalContext, RepositoryError> {
    #[cfg(test)]
    discovery::scan_checkpoint(root);
    let mut sources = Vec::new();
    collect_canonical_sources(root, &mut sources, operation)?;
    Ok(canonical_context_from_sources(sources))
}
fn canonical_context_from_sources(sources: Vec<(PathBuf, String)>) -> CanonicalContext {
    let candidates = sources
        .iter()
        .filter_map(|(path, source)| canonical::parse_item(path, source).ok())
        .collect();
    let items = canonical::validate_context(sources).items;
    CanonicalContext { items, candidates }
}

fn document_path_for_id(
    root: &Path,
    item_id: &canonical::ItemId,
    operation: RepositoryOperation,
) -> Result<Option<PathBuf>, RepositoryError> {
    let mut sources = Vec::new();
    collect_canonical_sources(root, &mut sources, operation)?;
    Ok(sources.into_iter().find_map(|(path, source)| {
        matches!(canonical::parse_item(&path, &source), Ok(canonical::CanonicalItem::Document(document)) if document.id == *item_id)
            .then_some(path)
    }))
}

fn ticket_id_exists_at_a_different_path(
    root: &Path,
    item_id: &canonical::ItemId,
    expected: &Path,
    operation: RepositoryOperation,
    repository_root: &Path,
) -> Result<bool, RepositoryError> {
    let tickets = root.join(".manyhands/tickets");
    for entry in read_directory_if_exists(&tickets, repository_root, operation)? {
        let file_type = entry.file_type().map_err(|error| {
            RepositoryError::io(operation, Some(repository_root.to_owned()), error)
        })?;
        if !file_type.is_dir() || file_type.is_symlink() {
            continue;
        }
        let path = entry.path().join("ticket.md");
        let relative = path.strip_prefix(root).map_err(|_| {
            authoring_error(
                operation,
                repository_root,
                RepositoryErrorKind::InvalidPath,
                "ticket path must remain inside the selected context",
            )
        })?;
        if relative == expected {
            continue;
        }
        match std::fs::symlink_metadata(&path) {
            Ok(metadata)
                if metadata.file_type().is_file() && !metadata.file_type().is_symlink() => {}
            Ok(_) => continue,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => {
                return Err(RepositoryError::io(
                    operation,
                    Some(repository_root.to_owned()),
                    error,
                ));
            }
        };
        let source = std::fs::read_to_string(&path).map_err(|error| {
            RepositoryError::io(operation, Some(repository_root.to_owned()), error)
        })?;
        if matches!(canonical::parse_item(expected, &source), Ok(canonical::CanonicalItem::Ticket(ticket)) if ticket.id == *item_id)
        {
            return Ok(true);
        }
    }
    Ok(false)
}

fn canonical_context_has_item_id(context: &CanonicalContext, item_id: &canonical::ItemId) -> bool {
    context
        .candidates
        .iter()
        .any(|item| canonical_item_has_id(item, item_id))
}

fn canonical_context_has_duplicate_item_id(
    context: &CanonicalContext,
    item_id: &canonical::ItemId,
) -> bool {
    context
        .candidates
        .iter()
        .filter(|item| canonical_item_has_id(item, item_id))
        .nth(1)
        .is_some()
}

fn canonical_comment_paths_for_id(
    root: &Path,
    item_id: &canonical::ItemId,
    operation: RepositoryOperation,
) -> Result<Vec<PathBuf>, RepositoryError> {
    let mut sources = Vec::new();
    collect_canonical_sources(root, &mut sources, operation)?;
    Ok(sources
        .into_iter()
        .filter_map(|(path, source)| {
            matches!(canonical::parse_item(&path, &source), Ok(canonical::CanonicalItem::Comment(comment)) if comment.id == *item_id)
                .then_some(path)
        })
        .collect())
}

/// The paths in `sources` that a new comment depends on: its own
/// `comment_path`, its item's file and its parent chain's files, with
/// every file that claims one of their IDs. A problem at one of these
/// refuses the comment. A problem anywhere else, such as another item's,
/// another comment's or a plain document's, does not (amended 2026-10-30
/// by C4, dogfooding).
fn comment_dependency_paths(
    sources: &[(PathBuf, String)],
    comment_path: &Path,
    context: &ItemContext,
    comment_id: &canonical::ItemId,
    parent_id: Option<&canonical::ItemId>,
) -> BTreeSet<PathBuf> {
    let parsed = sources
        .iter()
        .filter_map(|(path, source)| Some((path, canonical::parse_item(path, source).ok()?)))
        .collect::<Vec<_>>();
    let mut ids = BTreeSet::from([context.item_id.clone(), comment_id.clone()]);
    // Each parent's own parent, as every file under its ID names it, until
    // the chain ends or meets an ID already taken.
    let mut chain = parent_id.into_iter().cloned().collect::<Vec<_>>();
    while let Some(id) = chain.pop() {
        if !ids.insert(id.clone()) {
            continue;
        }
        chain.extend(parsed.iter().filter_map(|(_, item)| match item {
            canonical::CanonicalItem::Comment(comment) if comment.id == id => {
                comment.parent_id.clone()
            }
            _ => None,
        }));
    }
    let mut paths = parsed
        .into_iter()
        .filter(|(_, item)| ids.iter().any(|id| canonical_item_has_id(item, id)))
        .map(|(path, _)| path.clone())
        .collect::<BTreeSet<_>>();
    paths.insert(comment_path.to_owned());
    // A ticket's file has one path, whether or not it parses.
    if matches!(context.kind, AuthoringKind::Ticket) {
        paths.insert(PathBuf::from(format!(
            ".manyhands/tickets/{}/ticket.md",
            context.item_id
        )));
    }
    paths
}

fn ensure_authoring_worktree_base(
    root: &Path,
    operation: RepositoryOperation,
) -> Result<(), RepositoryError> {
    let parent = root.join(".manyhands");
    let parent_metadata = std::fs::symlink_metadata(&parent)
        .map_err(|error| RepositoryError::io(operation, Some(root.to_owned()), error))?;
    if parent_metadata.file_type().is_symlink() || !parent_metadata.is_dir() {
        return Err(RepositoryError::new(
            operation,
            Some(root.to_owned()),
            RepositoryErrorKind::MismatchedAuthoringContext,
            "the Manyhands directory must be a real directory",
        ));
    }
    let base = parent.join("worktrees");
    match std::fs::symlink_metadata(&base) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => {
            return Err(RepositoryError::new(
                operation,
                Some(root.to_owned()),
                RepositoryErrorKind::MismatchedAuthoringContext,
                "the Manyhands worktree base must be a real directory",
            ));
        }
        Ok(_) => return Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(RepositoryError::io(operation, Some(root.to_owned()), error)),
    }
    match std::fs::create_dir(&base) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(error) => return Err(RepositoryError::io(operation, Some(root.to_owned()), error)),
    }
    let metadata = std::fs::symlink_metadata(&base)
        .map_err(|error| RepositoryError::io(operation, Some(root.to_owned()), error))?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err(RepositoryError::new(
            operation,
            Some(root.to_owned()),
            RepositoryErrorKind::MismatchedAuthoringContext,
            "the Manyhands worktree base must be a real directory",
        ));
    }
    Ok(())
}

fn collect_canonical_sources(
    root: &Path,
    sources: &mut Vec<(PathBuf, String)>,
    operation: RepositoryOperation,
) -> Result<(), RepositoryError> {
    collect_document_sources(root, &root.join("docs"), sources, operation)?;
    collect_ticket_sources(root, &root.join(".manyhands/tickets"), sources, operation)?;
    collect_comment_sources(root, &root.join(".manyhands/comments"), sources, operation)?;
    Ok(())
}

fn collect_ticket_sources(
    root: &Path,
    directory: &Path,
    sources: &mut Vec<(PathBuf, String)>,
    operation: RepositoryOperation,
) -> Result<(), RepositoryError> {
    collect_managed_sources(root, directory, sources, operation, |path, depth, _| {
        depth == 1 && path.file_name().is_some_and(|name| name == "ticket.md")
    })
}

fn collect_comment_sources(
    root: &Path,
    directory: &Path,
    sources: &mut Vec<(PathBuf, String)>,
    operation: RepositoryOperation,
) -> Result<(), RepositoryError> {
    collect_managed_sources(
        root,
        directory,
        sources,
        operation,
        |path, depth, is_file| {
            is_file && depth == 1 && path.extension().is_some_and(|extension| extension == "md")
        },
    )
}

fn collect_managed_sources(
    root: &Path,
    directory: &Path,
    sources: &mut Vec<(PathBuf, String)>,
    operation: RepositoryOperation,
    is_canonical_source: impl Fn(&Path, usize, bool) -> bool,
) -> Result<(), RepositoryError> {
    match std::fs::symlink_metadata(directory) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => return Ok(()),
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(RepositoryError::io(operation, Some(root.to_owned()), error)),
    }
    let mut directories = vec![(directory.to_owned(), 0)];
    let mut entries = 0;
    while let Some((directory, depth)) = directories.pop() {
        for entry in read_directory_if_exists(&directory, root, operation)? {
            entries += 1;
            if entries > MAX_MANAGED_DIRECTORY_ENTRIES {
                return Err(managed_traversal_limit_error(root, operation));
            }
            let path = entry.path();
            let file_type = entry
                .file_type()
                .map_err(|error| RepositoryError::io(operation, Some(root.to_owned()), error))?;
            if file_type.is_dir() {
                if is_canonical_source(&path, depth, false) {
                    collect_canonical_source(root, &path, sources, operation)?;
                    continue;
                }
                if depth >= MAX_MANAGED_DIRECTORY_DEPTH {
                    return Err(managed_traversal_limit_error(root, operation));
                }
                directories.push((path, depth + 1));
            } else if file_type.is_file() && is_canonical_source(&path, depth, true) {
                collect_canonical_source(root, &path, sources, operation)?;
            }
        }
    }
    Ok(())
}

const MANAGED_TRAVERSAL_LIMIT_MESSAGE: &str =
    "the managed item directories exceed the bounded canonical source traversal limit";
const DOCUMENT_TRAVERSAL_LIMIT_MESSAGE: &str =
    "the docs directory exceeds the bounded canonical source traversal limit";

fn managed_traversal_limit_error(root: &Path, operation: RepositoryOperation) -> RepositoryError {
    RepositoryError::new(
        operation,
        Some(root.to_owned()),
        RepositoryErrorKind::InvalidPath,
        MANAGED_TRAVERSAL_LIMIT_MESSAGE,
    )
}

/// `error` told of `root`, when it is one of the canonical source
/// traversal's own bounds, entries or depth, and not another `InvalidPath`.
/// The traversal walks a worktree, whose path no error carries, so the
/// error is rebuilt with the repository's root: same operation, kind and
/// message.
fn traversal_limit_error_at(error: RepositoryError, root: &Path) -> Option<RepositoryError> {
    let is_limit = error.kind == RepositoryErrorKind::InvalidPath
        && [
            MANAGED_TRAVERSAL_LIMIT_MESSAGE,
            DOCUMENT_TRAVERSAL_LIMIT_MESSAGE,
        ]
        .contains(&error.message.as_str());
    is_limit.then(|| {
        RepositoryError::new(
            error.operation,
            Some(root.to_owned()),
            error.kind,
            error.message,
        )
    })
}

fn collect_document_sources(
    root: &Path,
    directory: &Path,
    sources: &mut Vec<(PathBuf, String)>,
    operation: RepositoryOperation,
) -> Result<(), RepositoryError> {
    match std::fs::symlink_metadata(directory) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => return Ok(()),
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(RepositoryError::io(operation, Some(root.to_owned()), error)),
    }
    let mut directories = vec![(directory.to_owned(), 0)];
    let mut entries = 0;
    while let Some((directory, depth)) = directories.pop() {
        for entry in read_directory_if_exists(&directory, root, operation)? {
            entries += 1;
            if entries > MAX_DOCUMENT_DIRECTORY_ENTRIES {
                return Err(document_traversal_limit_error(root, operation));
            }
            let path = entry.path();
            let file_type = entry
                .file_type()
                .map_err(|error| RepositoryError::io(operation, Some(root.to_owned()), error))?;
            if file_type.is_dir() {
                if depth >= MAX_DOCUMENT_DIRECTORY_DEPTH {
                    return Err(document_traversal_limit_error(root, operation));
                }
                directories.push((path, depth + 1));
            } else if file_type.is_file()
                && path.extension().is_some_and(|extension| extension == "md")
            {
                collect_canonical_source(root, &path, sources, operation)?;
            }
        }
    }
    Ok(())
}

fn document_traversal_limit_error(root: &Path, operation: RepositoryOperation) -> RepositoryError {
    RepositoryError::new(
        operation,
        Some(root.to_owned()),
        RepositoryErrorKind::InvalidPath,
        DOCUMENT_TRAVERSAL_LIMIT_MESSAGE,
    )
}

fn read_directory_if_exists(
    path: &Path,
    root: &Path,
    operation: RepositoryOperation,
) -> Result<Vec<std::fs::DirEntry>, RepositoryError> {
    match std::fs::read_dir(path) {
        Ok(entries) => entries
            .map(|entry| {
                entry.map_err(|error| RepositoryError::io(operation, Some(root.to_owned()), error))
            })
            .collect(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(RepositoryError::io(operation, Some(root.to_owned()), error)),
    }
}

fn collect_canonical_source(
    root: &Path,
    path: &Path,
    sources: &mut Vec<(PathBuf, String)>,
    operation: RepositoryOperation,
) -> Result<(), RepositoryError> {
    let source = match std::fs::read_to_string(path) {
        Ok(source) => source,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::InvalidData => return Ok(()),
        Err(error) => return Err(RepositoryError::io(operation, Some(root.to_owned()), error)),
    };
    let relative = path.strip_prefix(root).expect("source is below its root");
    // Match discovery: canonical paths use '/' even on Windows. Join native
    // components without rewriting a literal backslash in a Unix filename.
    let relative = PathBuf::from(
        relative
            .iter()
            .collect::<Vec<_>>()
            .join(std::ffi::OsStr::new("/")),
    );
    sources.push((relative, source));
    Ok(())
}

fn validate_context_worktree(
    repository: &Repository,
    context: &ItemContext,
    require_target: bool,
    operation: RepositoryOperation,
) -> Result<(), RepositoryError> {
    validate_context_worktree_identity(repository, context, operation)?;
    let worktree_context = canonical_context_at(&context.worktree, operation)?;
    validate_context_items(context, worktree_context, require_target, operation)
}
/// The context trees a service's `validate_context_tree` accepted (design
/// Phase 2, "Fewer inspections"; R-SDD-52). One synchronization validates
/// its target's tree at every inspection, and a first edit's branch shares
/// main's tree, so the same tree comes back again and again. Only accepted
/// trees are held, the oldest leaving first past `CONTEXT_TREE_VALIDATIONS`;
/// a refused tree is walked again each time. It lives in the service, not
/// the registry, so no other process shares it.
#[derive(Default)]
struct ContextTreeValidations {
    accepted: std::collections::VecDeque<ContextTreeValidation>,
    /// How many trees the service walked.
    #[cfg(test)]
    walks: usize,
}

/// Every input of a context tree's validation: the tree, the item's kind
/// and ID, the configuration blob in the tree, the validator's build, and
/// whether the item must be in the tree. The tree's OID already names its
/// configuration blob, and in one process the build is constant; both keep
/// the key sound should accepted trees ever be kept across processes.
#[derive(Clone, Debug, PartialEq, Eq)]
struct ContextTreeValidation {
    tree: git2::Oid,
    kind: AuthoringKind,
    item_id: canonical::ItemId,
    configuration: Option<git2::Oid>,
    build: &'static str,
    require_target: bool,
}

/// How many accepted context trees a service keeps.
const CONTEXT_TREE_VALIDATIONS: usize = 64;

/// The build of the validator, for its key. The crate's version is the only
/// build identity the crate has.
const CONTEXT_TREE_VALIDATOR_BUILD: &str = env!("CARGO_PKG_VERSION");

impl ContextTreeValidations {
    fn accepted(&self, key: &ContextTreeValidation) -> bool {
        self.accepted.contains(key)
    }

    fn accept(&mut self, key: ContextTreeValidation) {
        if self.accepted.contains(&key) {
            return;
        }
        if self.accepted.len() == CONTEXT_TREE_VALIDATIONS {
            self.accepted.pop_front();
        }
        self.accepted.push_back(key);
    }
}

impl RepositoryService {
    /// Same canonical policy as filesystem inspection, using immutable commit
    /// data for lease-held revalidation. No directory walk or working-tree
    /// scan occurs, and a tree this service already accepted for the same
    /// item is not walked again.
    fn validate_context_tree(
        &self,
        repository: &Repository,
        context: &ItemContext,
        operation: RepositoryOperation,
    ) -> Result<(), RepositoryError> {
        let tree = repository
            .head()
            .and_then(|head| head.peel_to_tree())
            .map_err(|_| uninspectable_context_tree(context, operation))?;
        let key = ContextTreeValidation {
            tree: tree.id(),
            kind: context.kind,
            item_id: context.item_id.clone(),
            configuration: tree
                .get_path(Path::new(canonical::CONFIG_PATH))
                .ok()
                .map(|entry| entry.id()),
            build: CONTEXT_TREE_VALIDATOR_BUILD,
            require_target: true,
        };
        // A poisoned cache answers nothing: the tree is walked as before.
        if self
            .context_tree_validations
            .lock()
            .is_ok_and(|validations| validations.accepted(&key))
        {
            return Ok(());
        }
        #[cfg(test)]
        if let Ok(mut validations) = self.context_tree_validations.lock() {
            validations.walks += 1;
        }
        validate_context_tree_at(repository, &tree, context, true, operation)?;
        if let Ok(mut validations) = self.context_tree_validations.lock() {
            validations.accept(key);
        }
        Ok(())
    }
}

fn uninspectable_context_tree(
    context: &ItemContext,
    operation: RepositoryOperation,
) -> RepositoryError {
    RepositoryError::new(
        operation,
        Some(context.root.clone()),
        RepositoryErrorKind::MismatchedAuthoringContext,
        "the canonical target commit cannot be inspected",
    )
}

/// `validate_context_tree` of the head's tree, with the item required in
/// the tree only when `require_target` says so: a context made for an item
/// that does not exist yet holds none, and is still checked for an item of
/// another kind, or two, under the ID.
fn validate_context_tree_items(
    repository: &Repository,
    context: &ItemContext,
    require_target: bool,
    operation: RepositoryOperation,
) -> Result<(), RepositoryError> {
    let tree = repository
        .head()
        .and_then(|head| head.peel_to_tree())
        .map_err(|_| uninspectable_context_tree(context, operation))?;
    validate_context_tree_at(repository, &tree, context, require_target, operation)
}

#[cfg(test)]
thread_local! {
    /// How many context trees this thread walked (`validate_context_tree_at`),
    /// through the service's cache or not: what a test of a lifecycle's
    /// cleanup counts (P-1).
    static CONTEXT_TREE_WALKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// How many context trees this thread has walked; see `CONTEXT_TREE_WALKS`.
#[cfg(test)]
pub(super) fn context_tree_walks_for_testing() -> usize {
    CONTEXT_TREE_WALKS.with(std::cell::Cell::get)
}

/// The canonical items of `tree`, walked, checked for `context`'s item.
fn validate_context_tree_at(
    repository: &Repository,
    tree: &git2::Tree<'_>,
    context: &ItemContext,
    require_target: bool,
    operation: RepositoryOperation,
) -> Result<(), RepositoryError> {
    #[cfg(test)]
    CONTEXT_TREE_WALKS.with(|walks| walks.set(walks.get() + 1));
    let inspect = || -> Result<CanonicalContext, ()> {
        let snapshot =
            RepositoryService::canonical_tree_sources(repository, tree).map_err(|_| ())?;
        let sources = snapshot
            .sources
            .iter()
            .filter_map(|(path, bytes)| {
                // Match the filesystem collector's regular-file boundary.
                // A symlink blob contains link bytes, not canonical source;
                // executable regular blobs remain valid under approved T2.
                if !matches!(
                    snapshot.entries.get(path),
                    Some((_, 0o100644 | 0o100755, Some(git2::ObjectType::Blob)))
                ) {
                    return None;
                }
                Some((
                    PathBuf::from(std::str::from_utf8(path).ok()?),
                    std::str::from_utf8(bytes).ok()?.to_owned(),
                ))
            })
            .collect();
        Ok(canonical_context_from_sources(sources))
    };
    let canonical = inspect().map_err(|_| uninspectable_context_tree(context, operation))?;
    validate_context_items(context, canonical, require_target, operation)
}
fn validate_context_items(
    context: &ItemContext,
    worktree_context: CanonicalContext,
    require_target: bool,
    operation: RepositoryOperation,
) -> Result<(), RepositoryError> {
    let has_target = worktree_context
        .items
        .iter()
        .any(|item| authoring_item_matches(item, context));
    let target_candidates = worktree_context
        .candidates
        .iter()
        .filter(|item| canonical_item_has_id(item, &context.item_id))
        .collect::<Vec<_>>();
    let only_matching_target_kind = !target_candidates.is_empty()
        && target_candidates
            .iter()
            .all(|item| authoring_item_matches(item, context));
    if (require_target && (!has_target && !only_matching_target_kind))
        || (!require_target
            && (canonical_context_has_duplicate_item_id(&worktree_context, &context.item_id)
                || worktree_context.candidates.iter().any(|item| {
                    canonical_item_has_id(item, &context.item_id)
                        && !authoring_item_matches(item, context)
                })))
    {
        return Err(RepositoryError::new(
            operation,
            Some(context.root.clone()),
            RepositoryErrorKind::MismatchedAuthoringContext,
            "the deterministic worktree does not contain the requested canonical item",
        ));
    }
    Ok(())
}
/// Bounded locator/registration/HEAD proof shared by lease-held callers that
/// validate canonical content from immutable Git trees instead of scanning FS.
fn validate_context_worktree_identity(
    repository: &Repository,
    context: &ItemContext,
    operation: RepositoryOperation,
) -> Result<(), RepositoryError> {
    validate_existing_authoring_worktree_path(context, operation)?;
    let worktree = repository
        .find_worktree(&context.item_id.to_string())
        .map_err(|error| {
            RepositoryError::new(
                operation,
                Some(context.root.clone()),
                RepositoryErrorKind::MismatchedAuthoringContext,
                error,
            )
        })?;
    let at_expected = path_identity::same(worktree.path(), &context.worktree)
        .map_err(|error| RepositoryError::io(operation, Some(context.root.clone()), error))?;
    if !at_expected {
        return Err(RepositoryError::new(
            operation,
            Some(context.root.clone()),
            RepositoryErrorKind::MismatchedAuthoringContext,
            "the deterministic worktree name is registered at a different path",
        ));
    }
    let linked = Repository::open(&context.worktree)
        .map_err(|error| RepositoryError::git(operation, Some(context.root.clone()), error))?;
    if checked_out_branch(&linked, &context.worktree, operation)? != context.branch {
        return Err(RepositoryError::new(
            operation,
            Some(context.root.clone()),
            RepositoryErrorKind::MismatchedAuthoringContext,
            "the deterministic worktree has a different checked-out branch",
        ));
    }
    Ok(())
}

fn validate_existing_authoring_worktree_path(
    context: &ItemContext,
    operation: RepositoryOperation,
) -> Result<(), RepositoryError> {
    for path in [
        context.root.as_path(),
        &context.root.join(".manyhands"),
        &context.root.join(".manyhands/worktrees"),
        context.worktree.as_path(),
    ] {
        let metadata = std::fs::symlink_metadata(path).map_err(|error| {
            RepositoryError::new(
                operation,
                Some(context.root.clone()),
                RepositoryErrorKind::MismatchedAuthoringContext,
                error,
            )
        })?;
        if metadata.file_type().is_symlink() || !metadata.is_dir() {
            return Err(RepositoryError::new(
                operation,
                Some(context.root.clone()),
                RepositoryErrorKind::MismatchedAuthoringContext,
                "the deterministic worktree path must contain only real directories",
            ));
        }
    }
    Ok(())
}

fn validate_deterministic_worktree_path_chain(
    worktree: &Path,
    root: &Path,
    operation: RepositoryOperation,
) -> Result<(), RepositoryError> {
    for path in [
        root,
        &root.join(".manyhands"),
        &root.join(".manyhands/worktrees"),
        worktree,
    ] {
        match std::fs::symlink_metadata(path) {
            Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => {
                return Err(RepositoryError::new(
                    operation,
                    Some(root.to_owned()),
                    RepositoryErrorKind::MismatchedAuthoringContext,
                    "the deterministic worktree path must contain only real directories",
                ));
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(RepositoryError::io(operation, Some(root.to_owned()), error)),
        }
    }
    Ok(())
}

fn branch_checked_out_in_another_worktree(
    repository: &Repository,
    expected_path: &Path,
    branch: &str,
    operation: RepositoryOperation,
    root: &Path,
) -> Result<bool, RepositoryError> {
    let expected = path_identity::canonical(expected_path).ok();
    let names = repository
        .worktrees()
        .map_err(|error| RepositoryError::git(operation, Some(root.to_owned()), error))?;
    for name in names.iter_bytes() {
        let name = std::str::from_utf8(name).map_err(|error| {
            RepositoryError::new(
                operation,
                Some(root.to_owned()),
                RepositoryErrorKind::MismatchedAuthoringContext,
                error,
            )
        })?;
        let worktree = repository
            .find_worktree(name)
            .map_err(|error| RepositoryError::git(operation, Some(root.to_owned()), error))?;
        let path = worktree.path();
        // libgit2 can register a plain native path while the validated intended
        // location is canonical (verbatim on Windows). Only an existing path
        // resolving to that location is ours; absent/unavailable paths refuse.
        // `registered_at` answers "not ours" for an alias that is not a plain
        // spelling, where this guard refuses it, so the two steps stay apart.
        let ours = match &expected {
            Some(expected) => path_identity::is_at(path, expected),
            None => path_identity::canonical(path).map(|_| false),
        }
        .map_err(|error| {
            RepositoryError::new(
                operation,
                Some(root.to_owned()),
                RepositoryErrorKind::MismatchedAuthoringContext,
                error,
            )
        })?;
        if ours {
            // Representation equivalence cannot make an untrusted root alias
            // ours. Check the registered spelling too before exempting it from
            // the other-worktree guard; later context validation stays intact.
            let plain = path_identity::plain_spelling(path).map_err(|error| {
                RepositoryError::new(
                    operation,
                    Some(root.to_owned()),
                    RepositoryErrorKind::MismatchedAuthoringContext,
                    error,
                )
            })?;
            if !plain {
                return Err(RepositoryError::new(
                    operation,
                    Some(root.to_owned()),
                    RepositoryErrorKind::MismatchedAuthoringContext,
                    "the registered authoring worktree path must contain only real directories",
                ));
            }
            continue;
        }
        let linked = Repository::open(path).map_err(|error| {
            RepositoryError::new(
                operation,
                Some(root.to_owned()),
                RepositoryErrorKind::MismatchedAuthoringContext,
                error,
            )
        })?;
        let checked_out = checked_out_branch(&linked, path, operation).map_err(|error| {
            RepositoryError::new(
                operation,
                Some(root.to_owned()),
                RepositoryErrorKind::MismatchedAuthoringContext,
                error,
            )
        })?;
        if checked_out == branch {
            return Ok(true);
        }
    }
    Ok(false)
}

fn resolve_default_data_directory(directory: Option<PathBuf>) -> Result<PathBuf, RepositoryError> {
    directory.ok_or_else(|| {
        RepositoryError::new(
            RepositoryOperation::OpenRegistry,
            None,
            RepositoryErrorKind::Io,
            "the platform did not provide an application data directory",
        )
    })
}

trait IdentityConfigProvider {
    fn effective_config(
        &mut self,
        repository: &Repository,
        root: &Path,
        operation: RepositoryOperation,
    ) -> Result<Config, RepositoryError>;
}

struct RepositoryIdentityConfig;

impl IdentityConfigProvider for RepositoryIdentityConfig {
    fn effective_config(
        &mut self,
        repository: &Repository,
        root: &Path,
        operation: RepositoryOperation,
    ) -> Result<Config, RepositoryError> {
        repository
            .config()
            .map_err(|error| RepositoryError::git(operation, Some(root.to_owned()), error))
    }
}

struct SuppliedIdentityConfig<'a> {
    effective_config: &'a mut Config,
}

impl IdentityConfigProvider for SuppliedIdentityConfig<'_> {
    fn effective_config(
        &mut self,
        _repository: &Repository,
        root: &Path,
        operation: RepositoryOperation,
    ) -> Result<Config, RepositoryError> {
        self.effective_config
            .snapshot()
            .map_err(|error| RepositoryError::git(operation, Some(root.to_owned()), error))
    }
}

fn canonical_repository_root(
    selected: &Path,
    operation: RepositoryOperation,
) -> Result<(Repository, PathBuf), RepositoryError> {
    let selected = std::fs::canonicalize(selected)
        .map_err(|error| canonicalization_error(operation, error))?;
    if !selected.is_dir() {
        return Err(RepositoryError::new(
            operation,
            None,
            RepositoryErrorKind::InvalidPath,
            "the selected path is not a directory",
        ));
    }
    let repository = Repository::discover(&selected).map_err(|error| {
        let kind = match error.code() {
            git2::ErrorCode::NotFound => RepositoryErrorKind::NotRepository,
            _ => RepositoryErrorKind::InaccessibleRepository,
        };
        RepositoryError::with_source(operation, None, kind, error)
    })?;

    if repository.is_bare() {
        return Err(RepositoryError::new(
            operation,
            Some(selected),
            RepositoryErrorKind::BareRepository,
            "bare repositories have no working directory",
        ));
    }

    let root = repository.workdir().ok_or_else(|| {
        RepositoryError::new(
            operation,
            Some(selected.clone()),
            RepositoryErrorKind::BareRepository,
            "repository has no working directory",
        )
    })?;
    // Both sides are resolved paths: `selected` was canonicalized above and
    // libgit2 reports the working directory in its own spelling.
    let at_root = path_identity::same(root, &selected)
        .map_err(|error| RepositoryError::io(operation, Some(selected.clone()), error))?;
    if !at_root {
        let root = path_identity::canonical(root)
            .map_err(|error| RepositoryError::io(operation, Some(selected.clone()), error))?;
        return Err(RepositoryError::new(
            operation,
            Some(root),
            RepositoryErrorKind::InvalidPath,
            "the selected path is not the repository working-directory root",
        ));
    }

    Ok((repository, selected))
}

fn canonicalization_error(
    operation: RepositoryOperation,
    error: std::io::Error,
) -> RepositoryError {
    let kind = match error.kind() {
        std::io::ErrorKind::NotFound
        | std::io::ErrorKind::NotADirectory
        | std::io::ErrorKind::InvalidInput => RepositoryErrorKind::InvalidPath,
        std::io::ErrorKind::PermissionDenied => RepositoryErrorKind::InaccessibleRepository,
        _ => RepositoryErrorKind::Io,
    };
    RepositoryError::with_source(operation, None, kind, error)
}

fn registry_root_key(root: &Path, operation: RepositoryOperation) -> Result<&str, RepositoryError> {
    root.to_str().ok_or_else(|| {
        RepositoryError::new(
            operation,
            Some(root.to_owned()),
            RepositoryErrorKind::InvalidPath,
            "the canonical repository root is not valid UTF-8",
        )
    })
}

fn checked_out_branch(
    repository: &Repository,
    root: &Path,
    operation: RepositoryOperation,
) -> Result<String, RepositoryError> {
    let head = repository
        .find_reference("HEAD")
        .map_err(|error| RepositoryError::git(operation, Some(root.to_owned()), error))?;
    let Some(name) = head.symbolic_target() else {
        return Err(RepositoryError::new(
            operation,
            Some(root.to_owned()),
            RepositoryErrorKind::DetachedHead,
            "HEAD is detached",
        ));
    };
    name.strip_prefix("refs/heads/")
        .map(str::to_owned)
        .ok_or_else(|| {
            RepositoryError::new(
                operation,
                Some(root.to_owned()),
                RepositoryErrorKind::DetachedHead,
                "HEAD does not name a local branch",
            )
        })
}

fn local_branches(repository: &Repository, root: &Path) -> Result<Vec<String>, RepositoryError> {
    let mut branches = repository
        .branches(Some(BranchType::Local))
        .map_err(|error| {
            RepositoryError::git(RepositoryOperation::Inspect, Some(root.to_owned()), error)
        })?
        .map(|branch| {
            let (branch, _) = branch.map_err(|error| {
                RepositoryError::git(RepositoryOperation::Inspect, Some(root.to_owned()), error)
            })?;
            branch
                .name()
                .map_err(|error| {
                    RepositoryError::git(RepositoryOperation::Inspect, Some(root.to_owned()), error)
                })
                .map(|name| name.map(str::to_owned))
        })
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .flatten()
        .collect::<Vec<_>>();
    branches.sort();
    Ok(branches)
}

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WorktreeState {
    Clean,
    Dirty,
    Conflicted,
}

#[allow(dead_code)]
fn worktree_state(repository: &Repository, root: &Path) -> Result<WorktreeState, RepositoryError> {
    let mut options = StatusOptions::new();
    options.include_untracked(true).recurse_untracked_dirs(true);
    let statuses = repository.statuses(Some(&mut options)).map_err(|error| {
        RepositoryError::git(RepositoryOperation::Enable, Some(root.to_owned()), error)
    })?;
    if statuses
        .iter()
        .any(|entry| entry.status().contains(Status::CONFLICTED))
    {
        Ok(WorktreeState::Conflicted)
    } else if statuses.iter().all(|entry| {
        entry.path() == Some(canonical::CONFIG_PATH)
            && committed_configuration_matches_worktree(repository, root).unwrap_or(false)
    }) {
        Ok(WorktreeState::Clean)
    } else {
        Ok(WorktreeState::Dirty)
    }
}

fn committed_configuration_matches_worktree(
    repository: &Repository,
    root: &Path,
) -> Result<bool, ()> {
    let head = repository
        .head()
        .and_then(|head| head.peel_to_commit())
        .map_err(|_| ())?;
    let entry = head
        .tree()
        .and_then(|tree| tree.get_path(Path::new(canonical::CONFIG_PATH)))
        .map_err(|_| ())?;
    let source = read_configuration_bytes(root).ok().flatten().ok_or(())?;
    // As Git reads it: a checkout through `core.autocrlf` leaves other bytes
    // than the blob's.
    Ok(integration::filtered::disk_holds_blob(
        repository,
        head.id(),
        entry.id(),
        canonical::CONFIG_PATH,
        &source,
    ))
}

fn read_configuration(root: &Path) -> Result<ConfigurationInspection, RepositoryError> {
    read_configuration_for(root, RepositoryOperation::Inspect)
}

fn read_configuration_for(
    root: &Path,
    operation: RepositoryOperation,
) -> Result<ConfigurationInspection, RepositoryError> {
    let source = match guarded_configuration_file(root) {
        Ok(Some(GuardedFile::Found { bytes, .. })) => {
            String::from_utf8(bytes).map_err(|error| {
                RepositoryError::io(
                    operation,
                    Some(root.to_owned()),
                    std::io::Error::new(std::io::ErrorKind::InvalidData, error),
                )
            })?
        }
        Ok(Some(GuardedFile::Missing)) => return Ok(ConfigurationInspection::Missing),
        // A link, a file that is not a regular file, or one over the bound:
        // something at the path that the person can fix, as the path check
        // reports it, not a fault of Manyhands.
        Ok(Some(GuardedFile::NotAFile) | None) => {
            return Err(RepositoryError::new(
                operation,
                Some(root.to_owned()),
                RepositoryErrorKind::DirtyConfigurationPath,
                format!(
                    "{} must be a regular file of at most {} KiB that is not a link; \
                     replace it or reset it to HEAD",
                    canonical::CONFIG_PATH,
                    MAX_READ_CONFIGURATION_BYTES / 1024
                ),
            ));
        }
        Err(error) => {
            return Err(RepositoryError::io(operation, Some(root.to_owned()), error));
        }
    };
    Ok(match canonical::parse_repository_config(&source) {
        Ok(config) => ConfigurationInspection::Valid(config),
        Err(problem) => ConfigurationInspection::Invalid(problem),
    })
}

/// How an inspection reads the repository's configuration file.
#[derive(Clone, Copy)]
enum ConfigurationReader {
    /// As a read service does: `read_configuration_guarded`.
    Guarded,
    /// As enablement and the other changes do: `read_configuration`.
    Unguarded,
}

/// The most configuration a read takes. A configuration holds a few short
/// keys; no other bound on it exists to agree with.
const MAX_READ_CONFIGURATION_BYTES: u64 = 64 * 1024;

/// The configuration as a read service reports it, read through the guarded
/// reader: no symbolic link is followed, nothing is waited on, and at most
/// `MAX_READ_CONFIGURATION_BYTES` are taken.
///
/// A configuration that is reached through a link, is not a regular file,
/// is larger than the bound or is not UTF-8 is invalid, the state the
/// indexer stores for a configuration it will not read. Nothing at the path
/// is `Missing`. A file or directory that cannot be opened is
/// `InaccessibleRepository`.
fn read_configuration_guarded(
    root: &Path,
    operation: RepositoryOperation,
) -> Result<ConfigurationInspection, RepositoryError> {
    let unsafe_configuration = || {
        ConfigurationInspection::Invalid(canonical::ValidationProblem {
            path: PathBuf::from(canonical::CONFIG_PATH),
            code: canonical::ValidationCode::MalformedConfiguration,
            message: "the repository configuration is not a readable regular file".to_owned(),
        })
    };
    let bytes = match guarded_configuration_file(root) {
        Ok(Some(GuardedFile::Found { bytes, .. })) => bytes,
        Ok(Some(GuardedFile::Missing)) => return Ok(ConfigurationInspection::Missing),
        Ok(Some(GuardedFile::NotAFile) | None) => return Ok(unsafe_configuration()),
        Err(error) => {
            return Err(RepositoryError::with_source(
                operation,
                Some(root.to_owned()),
                RepositoryErrorKind::InaccessibleRepository,
                error,
            ));
        }
    };
    let Ok(source) = String::from_utf8(bytes) else {
        return Ok(unsafe_configuration());
    };
    Ok(match canonical::parse_repository_config(&source) {
        Ok(config) => ConfigurationInspection::Valid(config),
        Err(problem) => ConfigurationInspection::Invalid(problem),
    })
}

/// The configuration's bytes through the guarded reader, for the paths that
/// change a repository: `None` when nothing is at the path, and an error for
/// what the guarded reader will not take (a link, a pipe, a device, a file
/// over `MAX_READ_CONFIGURATION_BYTES`).
fn read_configuration_bytes(root: &Path) -> std::io::Result<Option<Vec<u8>>> {
    match guarded_configuration_file(root)? {
        Some(GuardedFile::Found { bytes, .. }) => Ok(Some(bytes)),
        Some(GuardedFile::Missing) => Ok(None),
        Some(GuardedFile::NotAFile) | None => Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "the repository configuration is not a readable regular file of at most 64 KiB",
        )),
    }
}

#[cfg(unix)]
fn guarded_configuration_file(root: &Path) -> std::io::Result<Option<GuardedFile>> {
    guarded_file_within(
        root,
        Path::new(canonical::CONFIG_PATH),
        Some(MAX_READ_CONFIGURATION_BYTES),
    )
}

// Weaker than the Unix reader, and never compiled or executed here: it
// checks the path and then uses it, as the indexer's own configuration
// observation does. Making it sound is a native obligation.
#[cfg(not(unix))]
fn guarded_configuration_file(root: &Path) -> std::io::Result<Option<GuardedFile>> {
    use std::io::{ErrorKind, Read};

    let path = root.join(canonical::CONFIG_PATH);
    for (checked, is_file) in [(root.join(".manyhands"), false), (path.clone(), true)] {
        match std::fs::symlink_metadata(&checked) {
            Ok(metadata) if is_file && metadata.file_type().is_file() => {
                if metadata.len() > MAX_READ_CONFIGURATION_BYTES {
                    return Ok(None);
                }
            }
            Ok(metadata) if !is_file && metadata.file_type().is_dir() => {}
            Ok(_) => return Ok(Some(GuardedFile::NotAFile)),
            Err(error) if error.kind() == ErrorKind::NotFound => {
                return Ok(Some(GuardedFile::Missing));
            }
            Err(error) => return Err(error),
        }
    }
    let mut bytes = Vec::new();
    match std::fs::File::open(&path) {
        Ok(file) => {
            file.take(MAX_READ_CONFIGURATION_BYTES.saturating_add(1))
                .read_to_end(&mut bytes)?;
        }
        Err(error) if error.kind() == ErrorKind::NotFound => {
            return Ok(Some(GuardedFile::Missing));
        }
        Err(error) => return Err(error),
    }
    if bytes.len() as u64 > MAX_READ_CONFIGURATION_BYTES {
        return Ok(None);
    }
    Ok(Some(GuardedFile::Found {
        bytes,
        modified: None,
    }))
}

/// The configuration enablement writes: the primary branch and, when one
/// is asked for, the short code prefix. Without a prefix it holds no key
/// for one. A prefix that is not one to eight lowercase letters or digits
/// is refused: the configuration would parse and no short code could be
/// composed from it.
fn canonical_configuration(
    primary_branch: &str,
    slug_prefix: Option<&str>,
    root: &Path,
    operation: RepositoryOperation,
) -> Result<String, RepositoryError> {
    canonical_configuration_with(primary_branch, slug_prefix, None, None, root, operation)
}

/// `canonical_configuration` for a direct enable that names a publication
/// remote or a forge (design R-9): they are written with the primary branch
/// and the prefix. A configuration with none is the one without them, byte
/// for byte.
fn canonical_configuration_with(
    primary_branch: &str,
    slug_prefix: Option<&str>,
    remote: Option<&str>,
    forge: Option<&canonical::ForgeSetting>,
    root: &Path,
    operation: RepositoryOperation,
) -> Result<String, RepositoryError> {
    // A direct enable: today's file, with the remote and the forge when
    // they are named.
    let config = setup::intent::base_configuration(
        primary_branch,
        remote,
        canonical::Integration::Direct,
        forge,
    );
    canonical_configuration_for(config, slug_prefix, root, operation)
}

/// The file of `config`, with the short code prefix put in.
fn canonical_configuration_for(
    mut config: canonical::RepositoryConfig,
    slug_prefix: Option<&str>,
    root: &Path,
    operation: RepositoryOperation,
) -> Result<String, RepositoryError> {
    if let Some(prefix) = slug_prefix {
        config.unknown.insert(
            canonical::SLUG_PREFIX_KEY.to_owned(),
            toml::Value::String(prefix.to_owned()),
        );
    }
    if canonical::slug_settings(&config).is_err() {
        return Err(RepositoryError::new(
            operation,
            Some(root.to_owned()),
            RepositoryErrorKind::InvalidConfiguration,
            "the short code prefix must be one to eight lowercase letters or digits",
        ));
    }
    canonical::serialize_repository_config(&config).map_err(|problem| {
        RepositoryError::new(
            operation,
            Some(root.to_owned()),
            RepositoryErrorKind::InvalidConfiguration,
            problem.message,
        )
    })
}

fn validate_creation_target(root: &Path) -> Result<(), RepositoryError> {
    let metadata = std::fs::symlink_metadata(root).map_err(|error| {
        RepositoryError::io(
            RepositoryOperation::CreateAndEnable,
            Some(root.to_owned()),
            error,
        )
    })?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err(RepositoryError::new(
            RepositoryOperation::CreateAndEnable,
            Some(root.to_owned()),
            RepositoryErrorKind::InvalidPath,
            "the selected target is no longer a real directory",
        ));
    }
    // Whether `root` is already its own canonical spelling.
    let canonical = path_identity::is_at(root, root)
        .map_err(|error| canonicalization_error(RepositoryOperation::CreateAndEnable, error))?;
    if !canonical {
        return Err(RepositoryError::new(
            RepositoryOperation::CreateAndEnable,
            Some(root.to_owned()),
            RepositoryErrorKind::InvalidPath,
            "the selected target no longer resolves to its original path",
        ));
    }
    Ok(())
}

struct OwnedTarget {
    root: PathBuf,
    #[cfg(unix)]
    device: u64,
    #[cfg(unix)]
    inode: u64,
}

impl OwnedTarget {
    fn new(root: &Path) -> Result<Self, RepositoryError> {
        validate_creation_target(root)?;
        #[cfg(unix)]
        let metadata = std::fs::symlink_metadata(root).map_err(|error| {
            RepositoryError::io(
                RepositoryOperation::CreateAndEnable,
                Some(root.to_owned()),
                error,
            )
        })?;
        Ok(Self {
            root: root.to_owned(),
            #[cfg(unix)]
            device: {
                use std::os::unix::fs::MetadataExt;
                metadata.dev()
            },
            #[cfg(unix)]
            inode: {
                use std::os::unix::fs::MetadataExt;
                metadata.ino()
            },
        })
    }

    fn remove_if_empty(&self) -> Result<(), std::io::Error> {
        let metadata = std::fs::symlink_metadata(&self.root)?;
        if metadata.file_type().is_symlink() || !metadata.is_dir() {
            return Err(std::io::Error::other(
                "the operation-created target was replaced before cleanup",
            ));
        }
        if !path_identity::is_at(&self.root, &self.root)? {
            return Err(std::io::Error::other(
                "the operation-created target no longer resolves to its original path",
            ));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if metadata.dev() != self.device || metadata.ino() != self.inode {
                return Err(std::io::Error::other(
                    "the operation-created target was replaced before cleanup",
                ));
            }
        }
        if std::fs::read_dir(&self.root)?.next().is_some() {
            return Err(std::io::Error::other(
                "the operation-created target is no longer empty",
            ));
        }
        std::fs::remove_dir(&self.root)
    }
}

fn read_bytes_if_exists(
    path: &Path,
    operation: RepositoryOperation,
    root: &Path,
) -> Result<Option<Vec<u8>>, RepositoryError> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(RepositoryError::io(operation, Some(root.to_owned()), error)),
    }
}

fn ensure_worktree_exclusion(repository: &Repository, root: &Path) -> Result<(), RepositoryError> {
    let path = repository.commondir().join("info/exclude");
    let before = read_bytes_if_exists(&path, RepositoryOperation::Enable, root)?;
    let Some(source) = before else {
        return write_exclude(&path, b".manyhands/worktrees/\n", root);
    };
    let mut normalized = Vec::with_capacity(source.len());
    let mut matched = 0;
    let mut delimiter = None;
    let mut start = 0;
    while start < source.len() {
        let end = source[start..]
            .iter()
            .position(|byte| *byte == b'\n')
            .map(|offset| start + offset + 1)
            .unwrap_or(source.len());
        let line = &source[start..end];
        let content = line
            .strip_suffix(b"\n")
            .unwrap_or(line)
            .strip_suffix(b"\r")
            .unwrap_or(line.strip_suffix(b"\n").unwrap_or(line));
        if content == b".manyhands/worktrees/" {
            matched += 1;
            if delimiter.is_none() {
                delimiter = line
                    .ends_with(b"\r\n")
                    .then_some(b"\r\n".as_slice())
                    .or_else(|| line.ends_with(b"\n").then_some(b"\n".as_slice()));
            }
        } else {
            if delimiter.is_none() {
                delimiter = line
                    .ends_with(b"\r\n")
                    .then_some(b"\r\n".as_slice())
                    .or_else(|| line.ends_with(b"\n").then_some(b"\n".as_slice()));
            }
            normalized.extend_from_slice(line);
        }
        start = end;
    }
    if matched == 1 && source.ends_with(b"\n") {
        return Ok(());
    }
    let delimiter = delimiter.unwrap_or(b"\n");
    if !normalized.is_empty() && !normalized.ends_with(b"\n") {
        normalized.extend_from_slice(delimiter);
    }
    normalized.extend_from_slice(b".manyhands/worktrees/");
    normalized.extend_from_slice(delimiter);
    write_exclude(&path, &normalized, root)
}

fn write_exclude(path: &Path, source: &[u8], root: &Path) -> Result<(), RepositoryError> {
    replace_bytes_atomically(path, source, root)
}

fn write_configuration_atomically(
    path: &Path,
    source: &str,
    root: &Path,
) -> Result<(), RepositoryError> {
    replace_bytes_atomically(path, source.as_bytes(), root)?;
    Ok(())
}

fn prepare_configuration_parent(root: &Path) -> std::io::Result<bool> {
    match std::fs::create_dir(root.join(".manyhands")) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => Ok(false),
        Err(error) => Err(error),
    }
}

fn snapshot_unborn_head(repository: &Repository, root: &Path) -> Result<String, RepositoryError> {
    let head = repository.find_reference("HEAD").map_err(|error| {
        RepositoryError::git(RepositoryOperation::Enable, Some(root.to_owned()), error)
    })?;
    head.symbolic_target().map(str::to_owned).ok_or_else(|| {
        RepositoryError::new(
            RepositoryOperation::Enable,
            Some(root.to_owned()),
            RepositoryErrorKind::Git,
            "unborn repository HEAD is not symbolic",
        )
    })
}

fn replace_bytes_atomically(
    path: &Path,
    source: &[u8],
    root: &Path,
) -> Result<(), RepositoryError> {
    let parent = path.parent().expect("restored file has a parent");
    let mut temporary = tempfile::NamedTempFile::new_in(parent).map_err(|error| {
        RepositoryError::io(RepositoryOperation::Enable, Some(root.to_owned()), error)
    })?;
    use std::io::Write;
    temporary
        .write_all(source)
        .and_then(|()| temporary.flush())
        .map_err(|error| {
            RepositoryError::io(RepositoryOperation::Enable, Some(root.to_owned()), error)
        })?;
    temporary.persist(path).map_err(|error| {
        RepositoryError::io(
            RepositoryOperation::Enable,
            Some(root.to_owned()),
            error.error,
        )
    })?;
    Ok(())
}

fn initialization_tree(
    repository: &Repository,
    unborn: bool,
    root: &Path,
) -> Result<git2::Oid, RepositoryError> {
    let mut index = Index::new().map_err(|error| {
        RepositoryError::git(RepositoryOperation::Enable, Some(root.to_owned()), error)
    })?;
    if !unborn {
        let tree = repository
            .head()
            .and_then(|head| head.peel_to_tree())
            .map_err(|error| {
                RepositoryError::git(RepositoryOperation::Enable, Some(root.to_owned()), error)
            })?;
        index.read_tree(&tree).map_err(|error| {
            RepositoryError::git(RepositoryOperation::Enable, Some(root.to_owned()), error)
        })?;
    }
    let source = read_configuration_bytes(root)
        .and_then(|bytes| bytes.ok_or_else(|| std::io::Error::from(std::io::ErrorKind::NotFound)))
        .map_err(|error| {
            RepositoryError::io(RepositoryOperation::Enable, Some(root.to_owned()), error)
        })?;
    let blob = repository.blob(&source).map_err(|error| {
        RepositoryError::git(RepositoryOperation::Enable, Some(root.to_owned()), error)
    })?;
    index
        .add(&IndexEntry {
            ctime: git2::IndexTime::new(0, 0),
            mtime: git2::IndexTime::new(0, 0),
            dev: 0,
            ino: 0,
            mode: 0o100644,
            uid: 0,
            gid: 0,
            file_size: source.len() as u32,
            id: blob,
            flags: 0,
            flags_extended: 0,
            path: canonical::CONFIG_PATH.as_bytes().to_vec(),
        })
        .map_err(|error| {
            RepositoryError::git(RepositoryOperation::Enable, Some(root.to_owned()), error)
        })?;
    index.write_tree_to(repository).map_err(|error| {
        RepositoryError::git(RepositoryOperation::Enable, Some(root.to_owned()), error)
    })
}

fn restore_enablement(
    config_path: &Path,
    config_before: Option<&[u8]>,
    exclude_path: &Path,
    exclude_before: Option<&[u8]>,
    created_manyhands_directory: Option<&Path>,
    unborn: Option<(&Repository, Option<&str>, &str)>,
) -> Result<(), Box<RestoreFailures>> {
    let config = restore_file(config_path, config_before).err();
    let exclude = restore_file(exclude_path, exclude_before).err();
    let mut failures = RestoreFailures {
        config,
        exclude,
        head: None,
        branch: None,
        directory: None,
    };
    if let Some((repository, prior, branch)) = unborn {
        restore_unborn_head(repository, prior, branch, &mut failures);
    }
    if let Some(directory) = created_manyhands_directory {
        failures.directory = std::fs::remove_dir(directory).err();
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(Box::new(failures))
    }
}

fn restore_file(path: &Path, prior: Option<&[u8]>) -> Result<(), RestoreFileError> {
    match prior {
        Some(bytes) => {
            replace_bytes_atomically(path, bytes, path).map_err(RestoreFileError::Repository)
        }
        None => match std::fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(RestoreFileError::Io(error)),
        },
    }
}

#[derive(Debug)]
enum RestoreFileError {
    Io(std::io::Error),
    Repository(RepositoryError),
}

impl fmt::Display for RestoreFileError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => error.fmt(formatter),
            Self::Repository(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for RestoreFileError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Repository(error) => Some(error),
        }
    }
}

#[derive(Debug)]
struct RestoreFailures {
    config: Option<RestoreFileError>,
    exclude: Option<RestoreFileError>,
    head: Option<git2::Error>,
    branch: Option<git2::Error>,
    directory: Option<std::io::Error>,
}

impl RestoreFailures {
    fn is_empty(&self) -> bool {
        self.config.is_none()
            && self.exclude.is_none()
            && self.head.is_none()
            && self.branch.is_none()
            && self.directory.is_none()
    }
}

impl fmt::Display for RestoreFailures {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "canonical rollback did not complete")?;
        if let Some(error) = &self.config {
            write!(formatter, "; configuration restoration failed: {error}")?;
        }
        if let Some(error) = &self.exclude {
            write!(formatter, "; exclude restoration failed: {error}")?;
        }
        if let Some(error) = &self.head {
            write!(formatter, "; symbolic HEAD restoration failed: {error}")?;
        }
        if let Some(error) = &self.branch {
            write!(formatter, "; unborn branch cleanup failed: {error}")?;
        }
        if let Some(error) = &self.directory {
            write!(formatter, "; created .manyhands cleanup failed: {error}")?;
        }
        Ok(())
    }
}

impl std::error::Error for RestoreFailures {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.config
            .as_ref()
            .map(|error| error as &(dyn std::error::Error + 'static))
            .or_else(|| {
                self.exclude
                    .as_ref()
                    .map(|error| error as &(dyn std::error::Error + 'static))
            })
            .or_else(|| {
                self.head
                    .as_ref()
                    .map(|error| error as &(dyn std::error::Error + 'static))
            })
            .or_else(|| {
                self.branch
                    .as_ref()
                    .map(|error| error as &(dyn std::error::Error + 'static))
            })
            .or_else(|| {
                self.directory
                    .as_ref()
                    .map(|error| error as &(dyn std::error::Error + 'static))
            })
    }
}

#[derive(Debug)]
struct RollbackFailure {
    original: RepositoryError,
    restoration: RestoreFailures,
}

impl fmt::Display for RollbackFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{} after original failure: {}",
            self.restoration, self.original
        )
    }
}

impl std::error::Error for RollbackFailure {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.original)
    }
}

#[derive(Debug)]
struct CreationCleanupFailure {
    original: RepositoryError,
    cleanup: std::io::Error,
}

impl fmt::Display for CreationCleanupFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "operation-created target cleanup failed: {} after original failure: {}",
            self.cleanup, self.original
        )
    }
}

impl std::error::Error for CreationCleanupFailure {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.original)
    }
}

fn creation_cleanup_incomplete(
    root: &Path,
    original: RepositoryError,
    cleanup: std::io::Error,
) -> RepositoryError {
    RepositoryError::with_source(
        RepositoryOperation::CreateAndEnable,
        Some(root.to_owned()),
        RepositoryErrorKind::RollbackIncomplete,
        CreationCleanupFailure { original, cleanup },
    )
}

fn rollback_incomplete(
    root: &Path,
    original: RepositoryError,
    restoration: RestoreFailures,
) -> RepositoryError {
    rollback_incomplete_for(RepositoryOperation::Enable, root, original, restoration)
}

fn rollback_incomplete_for(
    operation: RepositoryOperation,
    root: &Path,
    original: RepositoryError,
    restoration: RestoreFailures,
) -> RepositoryError {
    RepositoryError::with_source(
        operation,
        Some(root.to_owned()),
        RepositoryErrorKind::RollbackIncomplete,
        RollbackFailure {
            original,
            restoration,
        },
    )
}

fn restore_unborn_head(
    repository: &Repository,
    prior: Option<&str>,
    primary_branch: &str,
    failures: &mut RestoreFailures,
) {
    if let Some(prior) = prior {
        failures.head = repository.set_head(prior).err();
    }
    match repository.find_reference(&format!("refs/heads/{primary_branch}")) {
        Ok(mut reference) => failures.branch = reference.delete().err(),
        Err(error) if error.code() == git2::ErrorCode::NotFound => {}
        Err(error) => failures.branch = Some(error),
    }
}

fn write_local_identity(
    repository: &Repository,
    root: &Path,
    identity: &CommitIdentity,
) -> Result<(), RepositoryError> {
    let mut config = repository.config().map_err(|error| {
        RepositoryError::git(RepositoryOperation::Enable, Some(root.to_owned()), error)
    })?;
    config
        .set_str("user.name", &identity.name)
        .map_err(|error| {
            RepositoryError::git(RepositoryOperation::Enable, Some(root.to_owned()), error)
        })?;
    config
        .set_str("user.email", &identity.email)
        .map_err(|error| {
            RepositoryError::git(RepositoryOperation::Enable, Some(root.to_owned()), error)
        })
}

fn stage_local_identity(
    repository: &Repository,
    root: &Path,
    identity: &CommitIdentity,
) -> Result<bridges::identity::LocalConfigEdit, RepositoryError> {
    let mut edit = bridges::identity::LocalConfigEdit::begin(repository, root)?;
    set_staged_identity(&mut edit, root, identity)?;
    Ok(edit)
}

fn set_staged_identity(
    edit: &mut bridges::identity::LocalConfigEdit,
    root: &Path,
    identity: &CommitIdentity,
) -> Result<(), RepositoryError> {
    let git =
        |error| RepositoryError::git(RepositoryOperation::Enable, Some(root.to_owned()), error);
    edit.config()
        .set_str("user.name", &identity.name)
        .map_err(git)?;
    edit.config()
        .set_str("user.email", &identity.email)
        .map_err(git)?;
    Ok(())
}

/// Completes a supplied identity on a retry whose install is unproven. The
/// step that left it so cannot tell "not installed" from "installed, then
/// changed by another program", so nothing is replaced and nothing is
/// guessed: both keys equal to the supplied values is the finished install,
/// both absent is the install that never ran (both are set under Git's lock,
/// in one rename), and any other state is refused with the keys named and
/// nothing written. A key another program deleted on purpose is therefore
/// reinstalled only when its partner is gone too; this is the known limit.
fn install_missing_local_identity(
    repository: &Repository,
    root: &Path,
    identity: &CommitIdentity,
) -> Result<(), RepositoryError> {
    let git =
        |error| RepositoryError::git(RepositoryOperation::Enable, Some(root.to_owned()), error);
    let mut edit = bridges::identity::LocalConfigEdit::begin(repository, root)?;
    let wanted = [
        ("user.name", &identity.name),
        ("user.email", &identity.email),
    ];
    let mut present = Vec::new();
    let mut absent = Vec::new();
    let mut differing = Vec::new();
    for (key, value) in wanted {
        match edit.config().get_string(key) {
            Ok(held) if &held == value => present.push(key),
            Ok(_) => differing.push(key),
            Err(error) if error.code() == git2::ErrorCode::NotFound => absent.push(key),
            Err(error) => return Err(git(error)),
        }
    }
    if absent.is_empty() && differing.is_empty() {
        return Ok(());
    }
    if present.is_empty() && differing.is_empty() {
        for (key, value) in wanted {
            edit.config().set_str(key, value).map_err(git)?;
        }
        return edit.install();
    }
    Err(RepositoryError::new(
        RepositoryOperation::Enable,
        Some(root.to_owned()),
        RepositoryErrorKind::RecoveryRequired,
        format!(
            "the local Git configuration holds {}, which does not match the supplied identity \
             that this enablement could not finish installing; nothing was changed. Set \
             user.name and user.email as intended, then retry",
            differing
                .iter()
                .map(|key| format!("a different {key}"))
                .chain(absent.iter().map(|key| format!("no {key}")))
                .collect::<Vec<_>>()
                .join(" and "),
        ),
    ))
}

fn publication_remote_eligible(
    repository: &Repository,
    root: &Path,
    name: &str,
) -> Result<bool, RepositoryError> {
    publication_remote_eligible_for(repository, root, name, RepositoryOperation::Enable)
}

fn publication_remote_eligible_for(
    repository: &Repository,
    root: &Path,
    name: &str,
    operation: RepositoryOperation,
) -> Result<bool, RepositoryError> {
    let remote = match repository.find_remote(name) {
        Ok(remote) => remote,
        Err(error) if error.code() == git2::ErrorCode::NotFound => return Ok(false),
        Err(error) => {
            return Err(RepositoryError::git(
                operation,
                Some(root.to_owned()),
                error,
            ));
        }
    };
    drop(remote);
    Ok([
        transport::SshDirection::Fetch,
        transport::SshDirection::Push,
    ]
    .into_iter()
    .all(|direction| {
        transport::endpoint::configured_remote_endpoint(repository, name, direction).is_ok()
    }))
}

/// The identity Git's configuration gives a commit, and the level it is
/// from: the first level that holds both a name and an email decides.
/// One that a commit would not carry unchanged is no identity, and no
/// level below stands in for it.
fn resolve_identity(
    local_config: &Config,
    effective_config: &Config,
    root: &Path,
    operation: RepositoryOperation,
) -> Result<Option<(CommitIdentity, ConfigLevel)>, RepositoryError> {
    Ok(
        deciding_identity(local_config, effective_config, root, operation)?
            .filter(|(identity, _)| commits_unchanged(identity)),
    )
}

fn deciding_identity(
    local_config: &Config,
    effective_config: &Config,
    root: &Path,
    operation: RepositoryOperation,
) -> Result<Option<(CommitIdentity, ConfigLevel)>, RepositoryError> {
    if let Some(identity) =
        complete_identity_at_level(local_config, ConfigLevel::Local, root, operation)?
    {
        return Ok(Some((identity, ConfigLevel::Local)));
    }
    for level in [
        ConfigLevel::Global,
        ConfigLevel::XDG,
        ConfigLevel::System,
        ConfigLevel::ProgramData,
        ConfigLevel::App,
    ] {
        if let Some(identity) =
            complete_identity_at_level(effective_config, level, root, operation)?
        {
            return Ok(Some((identity, level)));
        }
    }
    Ok(None)
}

fn complete_identity_at_level(
    config: &Config,
    level: ConfigLevel,
    root: &Path,
    operation: RepositoryOperation,
) -> Result<Option<CommitIdentity>, RepositoryError> {
    let mut name = None;
    let mut email = None;
    let mut entries = config
        .entries(Some("user.*"))
        .map_err(|error| RepositoryError::git(operation, Some(root.to_owned()), error))?;
    while let Some(entry) = entries.next() {
        let entry =
            entry.map_err(|error| RepositoryError::git(operation, Some(root.to_owned()), error))?;
        if entry.level() != level {
            continue;
        }
        match entry.name() {
            Some("user.name") => name = entry.value().map(str::to_owned),
            Some("user.email") => email = entry.value().map(str::to_owned),
            _ => {}
        }
    }
    Ok(match (name, email) {
        (Some(name), Some(email)) if !name.is_empty() && !email.is_empty() => {
            Some(CommitIdentity { name, email })
        }
        _ => None,
    })
}

/// Refuses a supplied identity that a commit would not carry unchanged,
/// before anything is written with it.
fn validate_identity(
    identity: &CommitIdentity,
    operation: RepositoryOperation,
) -> Result<(), RepositoryError> {
    if !commits_unchanged(identity) {
        return Err(RepositoryError::new(
            operation,
            None,
            RepositoryErrorKind::InvalidIdentity,
            "commit identity name and email must be nonempty, hold no control character, and be \
             ones a Git commit carries unchanged",
        ));
    }
    Ok(())
}

/// Whether a commit made as `identity` carries its name and its email as
/// they are. Git refuses `<` and `>` in either, drops white space and
/// `, : ; " \ '` from their ends, and refuses a value that is then empty.
/// It writes a line break into the commit as it is, where no reader can
/// parse it, so a value with a control character is not one either.
fn commits_unchanged(identity: &CommitIdentity) -> bool {
    let CommitIdentity { name, email } = identity;
    if [name, email]
        .iter()
        .any(|value| value.chars().any(char::is_control))
    {
        return false;
    }
    Signature::new(name, email, &git2::Time::new(0, 0)).is_ok_and(|signature| {
        signature.name() == Some(name.as_str()) && signature.email() == Some(email.as_str())
    })
}

fn remote_info(repository: &Repository, root: &Path) -> Result<Vec<RemoteInfo>, RepositoryError> {
    remote_info_for(repository, root, RepositoryOperation::Inspect)
}

fn remote_info_for(
    repository: &Repository,
    root: &Path,
    operation: RepositoryOperation,
) -> Result<Vec<RemoteInfo>, RepositoryError> {
    let mut remotes = Vec::new();
    for name in repository
        .remotes()
        .map_err(|error| RepositoryError::git(operation, Some(root.to_owned()), error))?
        .iter()
        .flatten()
    {
        let remote = repository
            .find_remote(name)
            .map_err(|error| RepositoryError::git(operation, Some(root.to_owned()), error))?;
        let Some(fetch_url) = remote.url() else {
            continue;
        };
        remotes.push(RemoteInfo {
            name: name.to_owned(),
            fetch_url: fetch_url.to_owned(),
            push_url: remote.pushurl().unwrap_or(fetch_url).to_owned(),
            publication_eligible: publication_remote_eligible_for(
                repository, root, name, operation,
            )?,
        });
    }
    remotes.sort_by(|left, right| left.name.cmp(&right.name));
    Ok(remotes)
}

fn ensure_configuration_path_clean(
    repository: &Repository,
    root: &Path,
    operation: RepositoryOperation,
) -> Result<(), RepositoryError> {
    let head = repository
        .head()
        .and_then(|head| head.peel_to_commit())
        .map_err(|error| RepositoryError::git(operation, Some(root.to_owned()), error))?;
    let head_entry = configuration_entry_from_tree(
        &head
            .tree()
            .map_err(|error| RepositoryError::git(operation, Some(root.to_owned()), error))?,
    );
    let worktree_matches_head = head_entry.is_some_and(|(oid, _)| {
        std::fs::symlink_metadata(root.join(canonical::CONFIG_PATH))
            .ok()
            .filter(regular_nonexecutable_file)
            .and_then(|_| read_configuration_bytes(root).ok().flatten())
            .is_some_and(|bytes| {
                // As Git reads it: a checkout through `core.autocrlf` leaves
                // other bytes than the blob's.
                integration::filtered::disk_holds_blob(
                    repository,
                    head.id(),
                    oid,
                    canonical::CONFIG_PATH,
                    &bytes,
                )
            })
    });
    let index = repository
        .index()
        .map_err(|error| RepositoryError::git(operation, Some(root.to_owned()), error))?;
    let index_entry = index
        .get_path(Path::new(canonical::CONFIG_PATH), 0)
        .map(|entry| (entry.id, entry.mode));
    let index_matches_ancestor = match index_entry {
        Some(index_entry) => {
            first_parent_configuration_holds(repository, &head, index_entry, operation, root)?
        }
        None => false,
    };
    if !worktree_matches_head || !index_matches_ancestor {
        return Err(RepositoryError::new(
            operation,
            Some(root.to_owned()),
            RepositoryErrorKind::DirtyConfigurationPath,
            "the Manyhands configuration path must match HEAD; stage or reset it before publication",
        ));
    }
    Ok(())
}

fn regular_nonexecutable_file(metadata: &std::fs::Metadata) -> bool {
    if !metadata.file_type().is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o111 != 0 {
            return false;
        }
    }
    true
}

/// Whether `wanted`, an entry for the configuration path, is the canonical
/// configuration of `commit` or of a commit on its first-parent history.
///
/// The walk stops at the first commit whose entry is `wanted`, and reads no
/// history past it. Whether an entry is canonical depends on its blob alone,
/// so that commit answers for every later one with the same entry: the blob
/// is read once, there, and only when the entries match.
fn first_parent_configuration_holds(
    repository: &Repository,
    commit: &git2::Commit<'_>,
    wanted: (git2::Oid, u32),
    operation: RepositoryOperation,
    root: &Path,
) -> Result<bool, RepositoryError> {
    let mut commit = commit.clone();
    loop {
        let tree = commit
            .tree()
            .map_err(|error| RepositoryError::git(operation, Some(root.to_owned()), error))?;
        if configuration_entry_from_tree(&tree) == Some(wanted) {
            return Ok(canonical_configuration_blob(repository, wanted.0));
        }
        if commit.parent_count() == 0 {
            return Ok(false);
        }
        commit = commit
            .parent(0)
            .map_err(|error| RepositoryError::git(operation, Some(root.to_owned()), error))?;
    }
}

/// Whether the blob `oid` holds a configuration exactly as it is serialized:
/// it parses, and serializing what it parses to gives its bytes back.
fn canonical_configuration_blob(repository: &Repository, oid: git2::Oid) -> bool {
    repository.find_blob(oid).ok().is_some_and(|blob| {
        std::str::from_utf8(blob.content()).is_ok_and(|source| {
            canonical::parse_repository_config(source).is_ok_and(|config| {
                canonical::serialize_repository_config(&config)
                    .is_ok_and(|canonical| canonical.as_bytes() == blob.content())
            })
        })
    })
}

fn configuration_entry_from_tree(tree: &git2::Tree<'_>) -> Option<(git2::Oid, u32)> {
    tree.get_path(Path::new(canonical::CONFIG_PATH))
        .ok()
        .filter(|entry| entry.filemode() == 0o100644)
        .map(|entry| (entry.id(), 0o100644))
}

fn configuration_tree(
    repository: &Repository,
    source: &[u8],
    root: &Path,
    operation: RepositoryOperation,
) -> Result<git2::Oid, RepositoryError> {
    let head_tree = repository
        .head()
        .and_then(|head| head.peel_to_tree())
        .map_err(|error| RepositoryError::git(operation, Some(root.to_owned()), error))?;
    let mut index = Index::new()
        .map_err(|error| RepositoryError::git(operation, Some(root.to_owned()), error))?;
    index
        .read_tree(&head_tree)
        .map_err(|error| RepositoryError::git(operation, Some(root.to_owned()), error))?;
    let blob = repository
        .blob(source)
        .map_err(|error| RepositoryError::git(operation, Some(root.to_owned()), error))?;
    index
        .add(&IndexEntry {
            ctime: git2::IndexTime::new(0, 0),
            mtime: git2::IndexTime::new(0, 0),
            dev: 0,
            ino: 0,
            mode: 0o100644,
            uid: 0,
            gid: 0,
            file_size: source.len() as u32,
            id: blob,
            flags: 0,
            flags_extended: 0,
            path: canonical::CONFIG_PATH.as_bytes().to_vec(),
        })
        .map_err(|error| RepositoryError::git(operation, Some(root.to_owned()), error))?;
    index
        .write_tree_to(repository)
        .map_err(|error| RepositoryError::git(operation, Some(root.to_owned()), error))
}

/// Marks each of `contexts` of the repository at `root` as owed an indexing,
/// leaving what is stored for it as it is: what a write that changed them
/// records once it has, where it marked the whole repository behind before.
/// A context the index stores nothing for yet, such as the worktree a create
/// has just made, has no row to mark: the repository is marked behind as a
/// whole instead, as before, and the next refresh stores the context.
///
/// A mark that cannot be written is `RegistryRefreshPending`: the write it
/// follows stands, and is answered as pending its indexing.
fn mark_contexts_dirty(
    registry_path: &Path,
    root: &Path,
    contexts: &[ContextKey],
    operation: RepositoryOperation,
) -> Result<(), RepositoryError> {
    mark_in_registration(
        registry_path,
        root,
        operation,
        |connection, repository_id| {
            mark_registered_contexts_dirty(connection, repository_id, contexts)
        },
    )
}

/// Runs `mark` on the registration of the repository at `root`, in one
/// transaction of its own; see `mark_contexts_dirty`, whose errors it gives.
fn mark_in_registration(
    registry_path: &Path,
    root: &Path,
    operation: RepositoryOperation,
    mark: impl FnOnce(&rusqlite::Connection, i64) -> Result<(), RepositoryError>,
) -> Result<(), RepositoryError> {
    let _cache_guard = cache_read_guard(registry_path, root, operation)?;
    let root_path = registry_root_key(root, operation)?;
    let mut connection = open_registry(registry_path, &mut |_| {})
        .map_err(|error| registry_refresh_pending(operation, root, error))?;
    let transaction = connection
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|error| registry_refresh_pending(operation, root, error))?;
    let repository_id: Option<i64> = transaction
        .query_row(
            "SELECT id FROM repositories WHERE root_path = ?1",
            [root_path],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| registry_refresh_pending(operation, root, error))?;
    let Some(repository_id) = repository_id else {
        return Err(registry_refresh_pending(
            operation,
            root,
            std::io::Error::other("the repository registration is missing"),
        ));
    };
    mark(&transaction, repository_id)
        .map_err(|error| registry_refresh_pending(operation, root, error))?;
    transaction
        .commit()
        .map_err(|error| registry_refresh_pending(operation, root, error))
}

/// Marks each of `contexts` of the registration `repository_id` as owed an
/// indexing, in the caller's transaction on `connection`; see
/// `mark_contexts_dirty`, which a write that holds no transaction of its own
/// calls instead. A context is found by its item, the primary by having
/// none, so the mark follows an item's context across its worktree being
/// made again.
///
/// A context nothing is stored for, that a pending row owes, needs no mark:
/// it reads as owed an indexing by that row's list, and that row's index
/// step stores it, as a create's stores the context it made. Only one no
/// pending row owes marks the repository behind as a whole.
///
/// An error names no operation or root; the caller names them.
fn mark_registered_contexts_dirty(
    connection: &rusqlite::Connection,
    repository_id: i64,
    contexts: &[ContextKey],
) -> Result<(), RepositoryError> {
    let mut unstored = Vec::new();
    for context in contexts {
        let marked = match context {
            ContextKey::Primary => connection.execute(
                "UPDATE contexts SET dirty = 1 WHERE repository_id = ?1 AND item_id IS NULL",
                [repository_id],
            ),
            ContextKey::Item(item_id) => connection.execute(
                "UPDATE contexts SET dirty = 1 WHERE repository_id = ?1 AND item_id = ?2",
                params![repository_id, item_id.to_string()],
            ),
        }
        .map_err(RepositoryError::sqlite)?;
        if marked == 0 {
            unstored.push(context.clone());
        }
    }
    if unstored.is_empty() {
        return Ok(());
    }
    let owed = DirtyContexts::read(connection, repository_id).map_err(RepositoryError::sqlite)?;
    if unstored
        .iter()
        .any(|context| !owed.any_of(std::slice::from_ref(context)))
    {
        mark_repository_behind(connection, repository_id)?;
    }
    Ok(())
}

/// `mark_registered_contexts_dirty`, for what a close or a promotion of the
/// repository at `root` changed (`lifecycle_contexts`). An item's context
/// that is gone from disk is marked only where rows are stored for it, for
/// the indexing that follows to delete. With none stored there is nothing to
/// index or to delete, and the repository is not marked behind for it as
/// for a context nothing is stored for: once the cleanup has removed the
/// worktree and an exit's index step has deleted its rows, the marks of the
/// retry's completion and its exit, or of a later replay, would otherwise
/// mark the repository behind, which only a whole refresh clears (Task 22).
/// A context that is there and has nothing stored keeps the rule.
fn mark_registered_lifecycle_contexts_dirty(
    connection: &rusqlite::Connection,
    repository_id: i64,
    root: &Path,
    contexts: &[ContextKey],
) -> Result<(), RepositoryError> {
    let (present, gone): (Vec<_>, Vec<_>) = contexts
        .iter()
        .cloned()
        .partition(|context| discovery::listed_context(root, context).is_some());
    for context in &gone {
        if let ContextKey::Item(item_id) = context {
            connection
                .execute(
                    "UPDATE contexts SET dirty = 1 WHERE repository_id = ?1 AND item_id = ?2",
                    params![repository_id, item_id.to_string()],
                )
                .map_err(RepositoryError::sqlite)?;
        }
    }
    mark_registered_contexts_dirty(connection, repository_id, &present)
}

/// `mark_contexts_dirty`, for what a close or a promotion changed; see
/// `mark_registered_lifecycle_contexts_dirty`.
fn mark_lifecycle_contexts_dirty(
    registry_path: &Path,
    root: &Path,
    contexts: &[ContextKey],
    operation: RepositoryOperation,
) -> Result<(), RepositoryError> {
    mark_in_registration(
        registry_path,
        root,
        operation,
        |connection, repository_id| {
            mark_registered_lifecycle_contexts_dirty(connection, repository_id, root, contexts)
        },
    )
}

/// What the row `record_id`, just closed in the caller's transaction on
/// `connection` without its index step, owed an indexing, turned into
/// marks. Each context it recorded that is stored is marked dirty. One that
/// nothing is stored for marks the repository behind, as for any write's
/// mark, unless another pending row owes it. A list this build cannot read
/// marks the repository behind. A row that recorded none, or whose root has
/// no registration, leaves nothing to mark.
///
/// So what the row's list made read as owed reads so still: the contexts
/// read dirty before the row was closed and after it, until an indexing
/// stores them.
///
/// An error names no operation or root; the caller names them.
fn mark_owed_by_closed_row(
    connection: &rusqlite::Connection,
    record_id: i64,
) -> Result<(), RepositoryError> {
    let owed: Option<(Option<i64>, rusqlite::types::Value)> = connection
        .query_row(
            "SELECT repositories.id, operation_records.owed_contexts
               FROM operation_records
               LEFT JOIN repositories ON repositories.root_path = operation_records.root_path
              WHERE operation_records.id = ?1",
            [record_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(RepositoryError::sqlite)?;
    let Some((Some(repository_id), owed)) = owed else {
        return Ok(());
    };
    match owed {
        rusqlite::types::Value::Null => Ok(()),
        rusqlite::types::Value::Text(owed) => match decode_owed_contexts(&owed) {
            Some(contexts) => mark_registered_contexts_dirty(connection, repository_id, &contexts),
            None => mark_repository_behind(connection, repository_id),
        },
        _ => mark_repository_behind(connection, repository_id),
    }
}

/// Marks the registration `repository_id` behind as a whole: what a context
/// with no stored row to mark falls back to.
fn mark_repository_behind(
    connection: &rusqlite::Connection,
    repository_id: i64,
) -> Result<(), RepositoryError> {
    connection
        .execute(
            "UPDATE repositories SET refresh_required = 1 WHERE id = ?1",
            [repository_id],
        )
        .map_err(RepositoryError::sqlite)?;
    Ok(())
}

/// The contexts a close or a promotion of `item` changes: the primary, which
/// its integration moves, and the item's own context, which its checkpoint
/// or synchronization moves and its cleanup removes. Each of its writes
/// marks both, and its answer of `discovery: current` reads both.
fn lifecycle_contexts(item: &canonical::ItemId) -> [ContextKey; 2] {
    [ContextKey::Primary, ContextKey::Item(item.clone())]
}

/// The contexts of one registration that the index owes an indexing: each
/// marked dirty, and each that a pending operation row owes (its
/// `owed_contexts`) until the index stores it from what the row committed.
/// Whether the repository is marked behind as a whole is read beside it.
/// What this build cannot read of a mark or of a row's list is owed in
/// full: every context is.
///
/// A context a pending row owes is no longer owed once the row's commit is
/// observed and the context is stored from an observation that began after
/// it (design decision 32): a whole refresh that indexes a crashed save's
/// context makes it read current, while the row stays open for its own
/// resume or retry. The row's time is its `observed_at`, which each of its
/// steps records once that step is done, so for a row past its commit
/// (`recovery::is_committed_and_owing`) it is at or after the commit; it is
/// kept in whole seconds, so only an observation that began in a later
/// second is known to follow it. A row still mid-write, or a context stored
/// with no time, stays owed.
#[derive(Debug, Default)]
pub(crate) struct DirtyContexts {
    every: bool,
    contexts: BTreeSet<ContextKey>,
}

impl DirtyContexts {
    fn read(connection: &rusqlite::Connection, repository_id: i64) -> rusqlite::Result<Self> {
        let mut dirty = Self::default();
        let mut marked = connection
            .prepare("SELECT item_id FROM contexts WHERE repository_id = ?1 AND dirty != 0")?;
        for item_id in marked.query_map([repository_id], |row| row.get::<_, Option<String>>(0))? {
            match item_id?.map(|item_id| item_id.parse()) {
                None => {
                    dirty.contexts.insert(ContextKey::Primary);
                }
                Some(Ok(item_id)) => {
                    dirty.contexts.insert(ContextKey::Item(item_id));
                }
                Some(Err(_)) => dirty.every = true,
            }
        }
        // When each stored context's observation began, in nanoseconds: the
        // earliest, for a context stored more than once, and none when any of
        // its rows has no time.
        let mut indexed: BTreeMap<ContextKey, Option<i64>> = BTreeMap::new();
        let mut stored = connection
            .prepare("SELECT item_id, indexed_at FROM contexts WHERE repository_id = ?1")?;
        for row in stored.query_map([repository_id], |row| {
            Ok((
                row.get::<_, Option<String>>(0)?,
                row.get::<_, Option<i64>>(1)?,
            ))
        })? {
            let (item_id, indexed_at) = row?;
            let key = match item_id.map(|item_id| item_id.parse()) {
                None => ContextKey::Primary,
                Some(Ok(item_id)) => ContextKey::Item(item_id),
                Some(Err(_)) => continue,
            };
            let earliest = indexed.entry(key).or_insert(indexed_at);
            *earliest = earliest
                .zip(indexed_at)
                .map(|(stored, again)| stored.min(again));
        }
        let mut owing = connection.prepare(
            "SELECT owed_contexts, state, completed_step, observed_at FROM operation_records
              WHERE root_path = (SELECT root_path FROM repositories WHERE id = ?1)
                AND state != 'completed' AND owed_contexts IS NOT NULL",
        )?;
        for row in owing.query_map([repository_id], |row| {
            Ok((
                row.get::<_, rusqlite::types::Value>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<String>>(2)?,
                row.get::<_, i64>(3)?,
            ))
        })? {
            let (owed, state, step, observed_at) = row?;
            // The first nanosecond known to follow the row's commit, if it is
            // committed.
            let after_commit = recovery::is_committed_and_owing(&state, step.as_deref())
                .then(|| observed_at.checked_add(1)?.checked_mul(1_000_000_000))
                .flatten();
            let stored_since_commit = |context: &ContextKey| {
                after_commit.is_some_and(|after| {
                    indexed
                        .get(context)
                        .copied()
                        .flatten()
                        .is_some_and(|indexed_at| indexed_at >= after)
                })
            };
            match owed {
                rusqlite::types::Value::Text(owed) => match decode_owed_contexts(&owed) {
                    Some(contexts) => dirty.contexts.extend(
                        contexts
                            .into_iter()
                            .filter(|context| !stored_since_commit(context)),
                    ),
                    None => dirty.every = true,
                },
                _ => dirty.every = true,
            }
        }
        Ok(dirty)
    }

    /// Whether any context is owed an indexing.
    fn any(&self) -> bool {
        self.every || !self.contexts.is_empty()
    }

    /// Whether any of `contexts` is owed an indexing.
    fn any_of(&self, contexts: &[ContextKey]) -> bool {
        self.every
            || contexts
                .iter()
                .any(|context| self.contexts.contains(context))
    }
}

/// Whether the index of the registration `repository_id` is behind its
/// repository as a whole: it is marked so, or any context is dirty or owed
/// an indexing. What a whole-repository operation reads before it answers
/// that the index is current.
fn index_behind(connection: &rusqlite::Connection, repository_id: i64) -> rusqlite::Result<bool> {
    let marked: bool = connection.query_row(
        "SELECT refresh_required FROM repositories WHERE id = ?1",
        [repository_id],
        |row| row.get(0),
    )?;
    Ok(marked || DirtyContexts::read(connection, repository_id)?.any())
}

/// Records on the row `record_id`, while it is pending, that it owes an
/// indexing of `contexts`. Says whether it was pending to record it on.
fn write_owed_contexts(
    connection: &rusqlite::Connection,
    record_id: i64,
    contexts: &[ContextKey],
) -> rusqlite::Result<bool> {
    connection
        .execute(
            "UPDATE operation_records SET owed_contexts = ?2
              WHERE id = ?1 AND state != 'completed'",
            params![record_id, encode_owed_contexts(contexts)],
        )
        .map(|written| written != 0)
}

/// The stored text of `contexts` as an operation row's `owed_contexts`; see
/// `decode_owed_contexts`.
fn encode_owed_contexts(contexts: &[ContextKey]) -> String {
    let keys = contexts.iter().map(ContextKey::encode).collect::<Vec<_>>();
    // Strings only: serializing them cannot fail. Were it to, the empty
    // text reads back as owing every context.
    serde_json::to_string(&keys).unwrap_or_default()
}

/// The contexts an operation row's `owed_contexts` names. It is stored as a
/// JSON array of context keys, each as `ContextKey::encode` writes it:
/// `["primary","01ARZ3NDEKTSV4RRFFQ69G5FAV"]`, or `[]` for a row that owes
/// none; NULL is a row that recorded nothing, which owes none. `None` for
/// any other value: a row this build cannot read owes every context.
fn decode_owed_contexts(stored: &str) -> Option<Vec<ContextKey>> {
    let keys: Vec<String> = serde_json::from_str(stored).ok()?;
    keys.iter().map(|key| ContextKey::decode(key)).collect()
}

impl RepositoryService {
    /// Whether the index holds what each of `contexts` holds, as far as it
    /// knows: the repository's snapshot reads, the repository is not marked
    /// behind as a whole, and none of them is dirty or owed an indexing by a
    /// pending row. What a write that changed only them reads to answer
    /// `discovery: current`: another context's mark does not hold it back.
    fn contexts_indexed(&self, root: &Path, contexts: &[ContextKey]) -> bool {
        self.read_registration(root, |connection, root, root_path| {
            // An index whose snapshot does not read holds nothing current.
            read_repository_snapshot(connection, root, root_path)?;
            let (repository_id, behind) = connection
                .query_row(
                    "SELECT id, refresh_required FROM repositories WHERE root_path = ?1",
                    [root_path],
                    |row| Ok((row.get::<_, i64>(0)?, row.get::<_, bool>(1)?)),
                )
                .map_err(|error| snapshot_index_error_source(root, error))?;
            let dirty = DirtyContexts::read(connection, repository_id)
                .map_err(|error| snapshot_index_error_source(root, error))?;
            Ok(!behind && !dirty.any_of(contexts))
        })
        .unwrap_or(false)
    }

    /// Whether the index holds what the local operation `operation_id`
    /// recorded it owes, read as `contexts_indexed` reads its contexts. A
    /// replay of a request whose row completed reads this before it answers
    /// that the index holds its commit. A list this build cannot read is
    /// read as the whole repository's.
    ///
    /// `None` when there is nothing to read, and such a replay answers as
    /// before: the row recorded no contexts (as an older build's did), there
    /// is no row, or the index cannot be read.
    pub(crate) fn recorded_contexts_indexed(
        &self,
        root: &Path,
        operation_id: OperationId,
    ) -> Option<bool> {
        self.read_registration(root, |connection, root, root_path| {
            let owed: Option<rusqlite::types::Value> = connection
                .query_row(
                    "SELECT owed_contexts FROM operation_records
                      WHERE root_path = ?1 AND operation_ulid = ?2",
                    params![root_path, operation_id.to_string()],
                    |row| row.get(0),
                )
                .optional()
                .map_err(|error| snapshot_index_error_source(root, error))?;
            let owed = match owed {
                None | Some(rusqlite::types::Value::Null) => return Ok(None),
                Some(rusqlite::types::Value::Text(owed)) => decode_owed_contexts(&owed),
                Some(_) => None,
            };
            let (repository_id, behind) = connection
                .query_row(
                    "SELECT id, refresh_required FROM repositories WHERE root_path = ?1",
                    [root_path],
                    |row| Ok((row.get::<_, i64>(0)?, row.get::<_, bool>(1)?)),
                )
                .map_err(|error| snapshot_index_error_source(root, error))?;
            let dirty = DirtyContexts::read(connection, repository_id)
                .map_err(|error| snapshot_index_error_source(root, error))?;
            Ok(Some(
                !behind
                    && match owed {
                        Some(contexts) => !dirty.any_of(&contexts),
                        None => !dirty.any(),
                    },
            ))
        })
        .ok()
        .flatten()
    }

    /// Whether the index holds what a close or a promotion of `item`
    /// changed; see `lifecycle_contexts`.
    fn lifecycle_indexed(&self, root: &Path, item: &canonical::ItemId) -> bool {
        self.contexts_indexed(root, &lifecycle_contexts(item))
    }

    /// Which of `contexts` the index owes an indexing, each read as
    /// `contexts_indexed` reads it: marked dirty, or owed by a pending row;
    /// or there on disk with nothing stored for it, whose change a write
    /// could record only by marking the repository behind as a whole. That
    /// mark itself is not read: an indexing of these contexts does not clear
    /// it. Every one of them when the index cannot be read, so a caller that
    /// indexes what this gives indexes too much rather than too little.
    fn owed_of(&self, root: &Path, contexts: &[ContextKey]) -> Vec<ContextKey> {
        self.read_registration(root, |connection, root, root_path| {
            let repository_id: i64 = connection
                .query_row(
                    "SELECT id FROM repositories WHERE root_path = ?1",
                    [root_path],
                    |row| row.get(0),
                )
                .map_err(|error| snapshot_index_error_source(root, error))?;
            let dirty = DirtyContexts::read(connection, repository_id)
                .map_err(|error| snapshot_index_error_source(root, error))?;
            let mut owed = Vec::new();
            for context in contexts {
                let unstored = || -> Result<bool, RepositoryError> {
                    let item = match context {
                        ContextKey::Primary => None,
                        ContextKey::Item(item_id) => Some(item_id.to_string()),
                    };
                    let stored: bool = connection
                        .query_row(
                            "SELECT EXISTS(SELECT 1 FROM contexts
                                WHERE repository_id = ?1 AND item_id IS ?2)",
                            params![repository_id, item],
                            |row| row.get(0),
                        )
                        .map_err(|error| snapshot_index_error_source(root, error))?;
                    Ok(!stored && discovery::listed_context(root, context).is_some())
                };
                if dirty.any_of(std::slice::from_ref(context)) || unstored()? {
                    owed.push(context.clone());
                }
            }
            Ok(owed)
        })
        .unwrap_or_else(|_| contexts.to_vec())
    }
}

fn registry_refresh_pending(
    operation: RepositoryOperation,
    root: &Path,
    error: impl std::error::Error + Send + Sync + 'static,
) -> RepositoryError {
    RepositoryError {
        root: Some(root.to_owned()),
        operation,
        kind: RepositoryErrorKind::RegistryRefreshPending,
        message: "Git remote configuration is authoritative; local registry refresh is pending"
            .to_owned(),
        source: Some(Box::new(error)),
        external_change: None,
        blocker: None,
        busy_reason: None,
    }
}

/// The refusal of a request for the other publication setting than the
/// registration holds.
fn publication_setting_differs(
    operation: RepositoryOperation,
    root: &Path,
    stored: Publication,
    requested: Publication,
) -> RepositoryError {
    RepositoryError::new(
        operation,
        Some(root.to_owned()),
        RepositoryErrorKind::PublicationSettingDiffers,
        format!(
            "the registration has publication {}, and the request asks for {}",
            stored.as_str(),
            requested.as_str()
        ),
    )
}

fn reconcile_registration(
    service: &RepositoryService,
    repository: &Repository,
    root: &Path,
    operation: RepositoryOperation,
    publication: Publication,
) -> Result<(), RepositoryError> {
    let config_blob_oid = committed_configuration_blob_oid(repository, root)?;
    let enabled_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| {
            RepositoryError::new(
                RepositoryOperation::Enable,
                Some(root.to_owned()),
                RepositoryErrorKind::Io,
                error,
            )
        })?
        .as_secs() as i64;
    let root_path = registry_root_key(root, RepositoryOperation::Enable)?;
    let _cache_guard = cache_read_guard(&service.registry_path, root, RepositoryOperation::Enable)?;
    let mut connection = service
        .open_migrated_registry(RepositoryOperation::Enable)
        .map_err(|error| error.for_operation(RepositoryOperation::Enable, root))?;
    let transaction = connection.transaction().map_err(|error| {
        RepositoryError::sqlite(error).for_operation(RepositoryOperation::Enable, root)
    })?;
    let inserted = transaction
        .execute(
            "INSERT INTO repositories (
                root_path, enabled_at, accessibility, config_blob_oid, refresh_required,
                publication
            ) VALUES (?1, ?2, 'accessible', ?3, 1, ?4)
            ON CONFLICT(root_path) DO NOTHING",
            (
                &root_path,
                enabled_at,
                config_blob_oid.to_string(),
                publication.as_str(),
            ),
        )
        .map_err(|error| {
            RepositoryError::sqlite(error).for_operation(RepositoryOperation::Enable, root)
        })?;
    if inserted == 0 {
        transaction
            .query_row(
                "SELECT id FROM repositories WHERE root_path = ?1",
                [&root_path],
                |row| row.get::<_, i64>(0),
            )
            .map_err(|error| {
                RepositoryError::sqlite(error).for_operation(RepositoryOperation::Enable, root)
            })?;
        // An enable compares the setting in this transaction, which the check
        // before its commit may not have been able to read (R-5, R-6). Other
        // operations carry `On` and leave the setting as it is. The refusal
        // drops the transaction uncommitted.
        if operation == RepositoryOperation::Enable {
            let stored = publication::of(&transaction, root_path).map_err(|error| {
                RepositoryError::sqlite(error).for_operation(RepositoryOperation::Enable, root)
            })?;
            if let Some(stored) = stored.filter(|stored| *stored != publication) {
                return Err(publication_setting_differs(
                    RepositoryOperation::Enable,
                    root,
                    stored,
                    publication,
                ));
            }
        }
        transaction
            .execute(
                "UPDATE repositories
                 SET accessibility = 'accessible', config_blob_oid = ?2, refresh_required = 1
                 WHERE root_path = ?1",
                (root_path, config_blob_oid.to_string()),
            )
            .map_err(|error| {
                RepositoryError::sqlite(error).for_operation(RepositoryOperation::Enable, root)
            })?;
    }
    transaction.commit().map_err(|error| {
        RepositoryError::sqlite(error).for_operation(RepositoryOperation::Enable, root)
    })
}

/// Registers the repository at `root` for a setup that has no configuration
/// in `HEAD` yet, in the caller's registry transaction, and returns its
/// registration ID. `reconcile_registration` cannot: it needs the file in
/// `HEAD`.
///
/// The row holds a null `config_blob_oid` and is marked accessible and for a
/// refresh. An enable runs only on a repository whose HEAD holds no
/// configuration, so a blob an existing row holds is stale, and would make
/// `repo list` read the setup as complete: it is cleared. Nothing else is
/// written.
fn register_setup_pending(
    transaction: &rusqlite::Transaction<'_>,
    root: &Path,
) -> Result<i64, RepositoryError> {
    let operation = RepositoryOperation::Enable;
    let enabled_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| {
            RepositoryError::new(
                operation,
                Some(root.to_owned()),
                RepositoryErrorKind::Io,
                error,
            )
        })?
        .as_secs() as i64;
    let root_path = registry_root_key(root, operation)?;
    transaction
        .execute(
            "INSERT INTO repositories (
                root_path, enabled_at, accessibility, config_blob_oid, refresh_required
            ) VALUES (?1, ?2, 'accessible', NULL, 1)
            ON CONFLICT(root_path) DO UPDATE
            SET accessibility = 'accessible', config_blob_oid = NULL, refresh_required = 1",
            (root_path, enabled_at),
        )
        .map_err(|error| RepositoryError::sqlite(error).for_operation(operation, root))?;
    transaction
        .query_row(
            "SELECT id FROM repositories WHERE root_path = ?1",
            [root_path],
            |row| row.get(0),
        )
        .map_err(|error| RepositoryError::sqlite(error).for_operation(operation, root))
}

fn committed_configuration_blob_oid(
    repository: &Repository,
    root: &Path,
) -> Result<git2::Oid, RepositoryError> {
    let config_oid = repository
        .head()
        .and_then(|head| head.peel_to_tree())
        .and_then(|tree| tree.get_path(Path::new(canonical::CONFIG_PATH)))
        .map(|entry| entry.id())
        .map_err(|error| {
            RepositoryError::git(RepositoryOperation::Enable, Some(root.to_owned()), error)
        })?;
    repository
        .find_blob(config_oid)
        .map(|_| config_oid)
        .map_err(|error| {
            RepositoryError::git(RepositoryOperation::Enable, Some(root.to_owned()), error)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every write, sync, recovery and enablement read of the configuration
    /// goes through `read_configuration_bytes`: a pipe, a link or an
    /// oversize file is refused (the read of a pipe returns), nothing at the
    /// path is `None`, and a valid file reads byte for byte.
    #[cfg(unix)]
    #[test]
    fn configuration_bytes_refuse_what_the_guarded_reader_refuses() {
        use std::os::unix::ffi::OsStrExt;

        let root = path_identity::test_support::canonical_tempdir();
        let config = root.path().join(canonical::CONFIG_PATH);
        assert!(read_configuration_bytes(root.path()).unwrap().is_none());
        std::fs::create_dir_all(config.parent().unwrap()).unwrap();
        assert!(read_configuration_bytes(root.path()).unwrap().is_none());

        let valid = b"format_version = 1\nprimary_branch = \"main\"\n".to_vec();
        std::fs::write(&config, &valid).unwrap();
        assert_eq!(read_configuration_bytes(root.path()).unwrap(), Some(valid));

        std::fs::remove_file(&config).unwrap();
        std::fs::write(
            &config,
            vec![b'#'; MAX_READ_CONFIGURATION_BYTES as usize + 1],
        )
        .unwrap();
        assert!(read_configuration_bytes(root.path()).is_err());

        std::fs::remove_file(&config).unwrap();
        std::fs::write(root.path().join("elsewhere.toml"), b"x").unwrap();
        std::os::unix::fs::symlink(root.path().join("elsewhere.toml"), &config).unwrap();
        assert!(read_configuration_bytes(root.path()).is_err());

        std::fs::remove_file(&config).unwrap();
        let path = std::ffi::CString::new(config.as_os_str().as_bytes()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(path.as_ptr(), 0o600) }, 0);
        let (sender, receiver) = std::sync::mpsc::channel();
        let target = root.path().to_owned();
        std::thread::spawn(move || {
            let _ = sender.send(read_configuration_bytes(&target).is_err());
        });
        assert!(
            receiver
                .recv_timeout(std::time::Duration::from_secs(30))
                .expect("the read of a pipe did not return")
        );
    }

    /// What the guarded reader refuses reaches every caller of
    /// `read_configuration_for` as a dirty configuration path, not as I/O.
    #[cfg(unix)]
    #[test]
    fn configuration_for_classifies_what_the_guarded_reader_refuses() {
        type Setup = fn(&Path, &Path);
        let cases: [(&str, Setup); 4] = [
            ("link", |root, config| {
                std::fs::write(root.join("elsewhere.toml"), b"x").unwrap();
                std::os::unix::fs::symlink(root.join("elsewhere.toml"), config).unwrap();
            }),
            ("directory", |_, config| {
                std::fs::create_dir(config).unwrap()
            }),
            ("oversized", |_, config| {
                std::fs::write(
                    config,
                    vec![b'#'; MAX_READ_CONFIGURATION_BYTES as usize + 1],
                )
                .unwrap();
            }),
            ("not UTF-8", |_, config| {
                std::fs::write(config, [0xff, 0xfe]).unwrap()
            }),
        ];
        for (name, setup) in cases {
            let root = path_identity::test_support::canonical_tempdir();
            let config = root.path().join(canonical::CONFIG_PATH);
            std::fs::create_dir_all(config.parent().unwrap()).unwrap();
            setup(root.path(), &config);
            let error = read_configuration_for(root.path(), RepositoryOperation::Inspect)
                .err()
                .unwrap_or_else(|| panic!("{name}: the read succeeded"));
            let expected = if name == "not UTF-8" {
                RepositoryErrorKind::Io
            } else {
                RepositoryErrorKind::DirtyConfigurationPath
            };
            assert_eq!(error.kind, expected, "{name}");
        }
    }

    /// Amended 2026-10-30 by C4 (dogfooding). A comment's problems are
    /// those of its own path, its item and its parent chain, with any file
    /// that claims one of their IDs. A plain document, a malformed file,
    /// a sibling reply and another item's comment are not its own.
    #[test]
    fn a_comment_depends_on_its_path_its_item_and_its_parent_chain_only() {
        let id = |text: &str| text.parse::<canonical::ItemId>().unwrap();
        let ticket = id("01ARZ3NDEKTSV4RRFFQ69G5FAW");
        let other = id("01ARZ3NDEKTSV4RRFFQ69G5FAV");
        let (first, reply, sibling, new) = (
            id("01ARZ3NDEKTSV4RRFFQ69G5FAX"),
            id("01ARZ3NDEKTSV4RRFFQ69G5FAY"),
            id("01ARZ3NDEKTSV4RRFFQ69G5FB0"),
            id("01ARZ3NDEKTSV4RRFFQ69G5FAZ"),
        );
        let comment_path = |item: &canonical::ItemId, comment: &canonical::ItemId| -> PathBuf {
            format!(".manyhands/comments/{item}/{comment}.md").into()
        };
        let comment = |item: &canonical::ItemId,
                       comment: &canonical::ItemId,
                       parent: Option<&canonical::ItemId>| {
            let parent = parent.map_or(String::new(), |parent| format!("parent_id: {parent}\n"));
            (
                comment_path(item, comment),
                format!(
                    "---\nmanyhands_managed: true\nmanyhands_kind: comment\nid: {comment}\n\
                     item_id: {item}\n{parent}created_at: 2026-09-30T12:00:00Z\n---\n"
                ),
            )
        };
        let ticket_path = PathBuf::from(format!(".manyhands/tickets/{ticket}/ticket.md"));
        let claims_first = PathBuf::from("docs/claims-first.md");
        let context = ItemContext {
            root: PathBuf::from("/repository"),
            kind: AuthoringKind::Ticket,
            item_id: ticket.clone(),
            branch: format!("manyhands/ticket/{ticket}"),
            worktree: PathBuf::from("/repository/.manyhands/worktrees").join(ticket.to_string()),
        };
        let mut sources = vec![
            (PathBuf::from("docs/notes.md"), "# Notes\n".to_owned()),
            (
                ticket_path.clone(),
                format!(
                    "---\nmanyhands_managed: true\nmanyhands_kind: ticket\nid: {ticket}\n\
                     title: Ticket\ntype: task\nstatus: open\n---\n"
                ),
            ),
            comment(&ticket, &first, None),
            comment(&ticket, &reply, Some(&first)),
            comment(&ticket, &sibling, Some(&first)),
            (
                PathBuf::from(format!(".manyhands/comments/{ticket}/bad.md")),
                "not canonical markdown\n".to_owned(),
            ),
            comment(&other, &id("01ARZ3NDEKTSV4RRFFQ69G5FB1"), None),
            (
                claims_first.clone(),
                format!(
                    "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: {first}\n\
                     title: Duplicate\n---\n"
                ),
            ),
        ];
        let new_path = comment_path(&ticket, &new);
        sources.push(comment(&ticket, &new, Some(&reply)));
        let expected = BTreeSet::from([
            new_path.clone(),
            ticket_path.clone(),
            comment_path(&ticket, &reply),
            comment_path(&ticket, &first),
            claims_first,
        ]);
        assert_eq!(
            comment_dependency_paths(&sources, &new_path, &context, &new, Some(&reply)),
            expected
        );
        // These have problems of their own, and none is the comment's.
        let problems = canonical::validate_context(sources.clone())
            .problems
            .into_iter()
            .map(|problem| problem.path)
            .collect::<BTreeSet<_>>();
        for unrelated in [
            PathBuf::from("docs/notes.md"),
            PathBuf::from(format!(".manyhands/comments/{ticket}/bad.md")),
            comment_path(&ticket, &sibling),
            comment_path(&other, &id("01ARZ3NDEKTSV4RRFFQ69G5FB1")),
        ] {
            assert!(problems.contains(&unrelated), "{}", unrelated.display());
            assert!(!expected.contains(&unrelated), "{}", unrelated.display());
        }

        // A chain that loops back to the new comment ends there.
        sources[2] = comment(&ticket, &first, Some(&new));
        assert_eq!(
            comment_dependency_paths(&sources, &new_path, &context, &new, Some(&reply)),
            expected
        );
        // A root comment depends on its own path and its item only, and
        // the ticket's path counts when the ticket does not parse.
        sources[1].1 = "# Not a ticket\n".to_owned();
        assert_eq!(
            comment_dependency_paths(&sources, &new_path, &context, &new, None),
            BTreeSet::from([new_path, ticket_path])
        );
    }

    #[test]
    fn enablement_s_configuration_holds_a_prefix_only_when_one_is_asked_for() {
        let root = Path::new("/repository");
        let write =
            |prefix| canonical_configuration("main", prefix, root, RepositoryOperation::Enable);
        // Without one the file is the one enablement has always written.
        let plain = write(None).unwrap();
        assert_eq!(plain, "format_version = 1\nprimary_branch = \"main\"\n");
        let prefixed = write(Some("mh")).unwrap();
        assert_eq!(
            prefixed,
            "format_version = 1\nprimary_branch = \"main\"\nticket_slug_prefix = \"mh\"\n"
        );
        let parsed = match canonical::parse_repository_config(&prefixed) {
            Ok(config) => config,
            Err(_) => panic!("the configuration does not parse"),
        };
        assert_eq!(
            canonical::slug_settings(&parsed).unwrap().0.as_deref(),
            Some("mh")
        );
        for invalid in ["", "MH", "too-long-", "abcdefghi", "a b"] {
            assert_eq!(
                write(Some(invalid)).unwrap_err().kind,
                RepositoryErrorKind::InvalidConfiguration,
                "{invalid:?}"
            );
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn guarded_missing_file_install_rejects_a_renamed_temp_source() {
        // The guarded writer opens every component without following links,
        // so the root is the canonical one.
        let root = path_identity::test_support::canonical_tempdir();
        std::fs::create_dir(root.path().join("docs")).unwrap();
        let data = tempfile::tempdir().unwrap();
        let service = RepositoryService::open_at(data.path()).unwrap();
        let relative = PathBuf::from("docs/document.md");
        let external = b"external file substituted for guarded temporary source\n".to_vec();
        let docs = root.path().join("docs");
        let hook_external = external.clone();
        service.set_owned_path_hook_for_root_for_testing(
            root.path().to_owned(),
            relative.clone(),
            OwnedPathBoundary::TempWritten,
            move || {
                let temp = std::fs::read_dir(&docs)
                    .unwrap()
                    .map(|entry| entry.unwrap().path())
                    .find(|path| {
                        path.file_name().is_some_and(|name| {
                            name.to_string_lossy().starts_with(".manyhands-write-")
                        })
                    })
                    .expect("guarded writer created its temporary source");
                let replacement = docs.join("external-temp-replacement");
                std::fs::write(&replacement, hook_external).unwrap();
                std::fs::rename(replacement, temp).unwrap();
            },
        );
        let error = write_owned_document_if_prewrite_digest(
            root.path(),
            &relative,
            b"owned result\n",
            owned_prewrite_digest(None),
            RepositoryOperation::RepositorySnapshot,
            root.path(),
        )
        .unwrap_err();
        assert_eq!(error.kind, RepositoryErrorKind::ExternalChange);
        assert_eq!(std::fs::read(root.path().join(relative)).unwrap(), external);
    }

    #[test]
    fn owned_index_refresh_in_primary_checkout_uses_committed_blobs_not_later_edits() {
        let directory = tempfile::tempdir().unwrap();
        // Guarded readers require the same physical root that public saves
        // resolve, including on macOS where the temporary path uses /var.
        let root = create_born_repository(directory.path())
            .canonicalize()
            .unwrap();
        let repository = Repository::open(&root).unwrap();
        let relative = Path::new("owned.md");
        std::fs::write(root.join(relative), b"committed\n").unwrap();
        let parent = repository.head().unwrap().peel_to_commit().unwrap();
        let mut committed = Index::new().unwrap();
        committed.read_tree(&parent.tree().unwrap()).unwrap();
        add_owned_blob(
            &mut committed,
            &repository,
            &root,
            relative,
            RepositoryOperation::SaveDocument,
            &root,
        )
        .unwrap();
        let tree = repository
            .find_tree(committed.write_tree_to(&repository).unwrap())
            .unwrap();
        let signature = Signature::now("Fixture", "fixture@example.invalid").unwrap();
        repository
            .commit(
                Some("HEAD"),
                &signature,
                &signature,
                "owned",
                &tree,
                &[&parent],
            )
            .unwrap();

        std::fs::write(root.join(relative), b"edited after commit\n").unwrap();
        std::fs::write(root.join("other.md"), b"unrelated staged\n").unwrap();
        let mut live = repository.index().unwrap();
        live.add_path(Path::new("other.md")).unwrap();
        live.write().unwrap();
        let unrelated_before = format!("{:?}", live.get_path(Path::new("other.md"), 0).unwrap());

        refresh_owned_index(&repository, &committed, &[relative], None).unwrap();
        let reopened = Repository::open(&root).unwrap();
        let index = reopened.index().unwrap();
        assert_eq!(
            index.get_path(relative, 0).unwrap().id,
            tree.get_path(relative).unwrap().id()
        );
        assert_eq!(
            reopened.status_file(relative).unwrap(),
            git2::Status::WT_MODIFIED
        );
        assert_eq!(
            format!("{:?}", index.get_path(Path::new("other.md"), 0).unwrap()),
            unrelated_before
        );
        assert_eq!(
            std::fs::read(root.join(relative)).unwrap(),
            b"edited after commit\n"
        );
    }

    #[test]
    fn repository_service_is_sync() {
        fn assert_sync<T: Sync>() {}

        assert_sync::<RepositoryService>();
    }

    #[test]
    fn enablement_index_preserves_changes_staged_after_validation() {
        // Identity resolution runs after the clean-worktree check. Use the
        // existing provider seam to model a Git writer staging at that point.
        #[derive(Default)]
        struct StageAfterValidation {
            entries: Vec<String>,
            modified: Option<std::time::SystemTime>,
        }
        impl IdentityConfigProvider for StageAfterValidation {
            fn effective_config(
                &mut self,
                repository: &Repository,
                root: &Path,
                _operation: RepositoryOperation,
            ) -> Result<Config, RepositoryError> {
                std::fs::write(root.join("fixture.txt"), b"staged modification\n").unwrap();
                std::fs::write(root.join("other.txt"), b"staged addition\n").unwrap();
                let mut index = repository.index().unwrap();
                index.add_path(Path::new("fixture.txt")).unwrap();
                index.add_path(Path::new("other.txt")).unwrap();
                index.write().unwrap();
                self.entries = index.iter().map(|entry| format!("{entry:?}")).collect();
                self.modified = Some(
                    std::fs::metadata(repository.path().join("index"))
                        .unwrap()
                        .modified()
                        .unwrap(),
                );
                std::fs::write(root.join("fixture.txt"), b"later unstaged modification\n").unwrap();
                Ok(repository.config().unwrap())
            }
        }
        let directory = tempfile::tempdir().unwrap();
        let root = create_born_repository(directory.path())
            .canonicalize()
            .unwrap();
        let repository = Repository::open(&root).unwrap();
        // This low-level fixture makes its baseline commit without an index.
        let mut baseline = repository.index().unwrap();
        baseline
            .read_tree(&repository.head().unwrap().peel_to_tree().unwrap())
            .unwrap();
        baseline.write().unwrap();
        let data = tempfile::tempdir().unwrap();
        let service = RepositoryService::open_at(data.path()).unwrap();
        let mut provider = StageAfterValidation::default();
        let outcome = service
            .enable_with_identity_provider(
                EnableRepositoryRequest {
                    root: root.clone(),
                    primary_branch: "main".to_owned(),
                    identity: None,
                    operation_id: OperationId::new(),
                },
                None,
                None,
                None,
                Publication::On,
                &mut provider,
            )
            .unwrap();
        assert!(matches!(outcome, EnableRepositoryOutcome::Enabled { .. }));
        let reopened = Repository::open(&root).unwrap();
        let index = reopened.index().unwrap();
        assert_eq!(
            index
                .iter()
                .filter(|entry| entry.path != canonical::CONFIG_PATH.as_bytes())
                .map(|entry| format!("{entry:?}"))
                .collect::<Vec<_>>(),
            provider.entries
        );
        assert_eq!(
            std::fs::metadata(repository.path().join("index"))
                .unwrap()
                .modified()
                .unwrap(),
            provider.modified.unwrap()
        );
        let tree = reopened.head().unwrap().peel_to_tree().unwrap();
        let path = Path::new(canonical::CONFIG_PATH);
        assert_eq!(
            index.get_path(path, 0).unwrap().id,
            tree.get_path(path).unwrap().id()
        );
        assert_eq!(reopened.status_file(path).unwrap(), Status::CURRENT);
        assert!(tree.get_path(Path::new("other.txt")).is_err());
        assert_eq!(
            reopened
                .find_blob(tree.get_path(Path::new("fixture.txt")).unwrap().id())
                .unwrap()
                .content(),
            b"fixture\n"
        );
        assert_eq!(
            std::fs::read(root.join("fixture.txt")).unwrap(),
            b"later unstaged modification\n"
        );
        assert_eq!(
            std::fs::read(root.join("other.txt")).unwrap(),
            b"staged addition\n"
        );
    }

    #[test]
    fn concurrent_cross_root_operation_ids_yield_one_mismatch() {
        let first_directory = tempfile::tempdir().unwrap();
        let second_directory = tempfile::tempdir().unwrap();
        let first_root = create_born_repository(first_directory.path());
        let second_root = create_born_repository(second_directory.path());
        let data = tempfile::tempdir().unwrap();
        let first_service = RepositoryService::open_at(data.path()).unwrap();
        let second_service = RepositoryService::open_at(data.path()).unwrap();
        let operation_id = OperationId::new();
        let _barrier = recovery::pause_before_begin_for_testing(
            operation_id,
            std::sync::Arc::new(std::sync::Barrier::new(2)),
        );

        let results = std::thread::scope(|scope| {
            let first_call = scope.spawn(|| {
                first_service.rebuild_repository(RebuildRepositoryRequest {
                    root: first_root,
                    operation_id,
                })
            });
            let second_call = scope.spawn(|| {
                second_service.rebuild_repository(RebuildRepositoryRequest {
                    root: second_root,
                    operation_id,
                })
            });
            [first_call.join().unwrap(), second_call.join().unwrap()]
        });

        assert_eq!(results.iter().filter(|result| result.is_ok()).count(), 1);
        assert_eq!(
            results
                .iter()
                .filter_map(|result| result.as_ref().err())
                .map(|error| error.kind)
                .collect::<Vec<_>>(),
            vec![RepositoryErrorKind::OperationMismatch]
        );
    }

    fn create_born_repository(root: &Path) -> PathBuf {
        let mut options = RepositoryInitOptions::new();
        options.initial_head("main");
        let repository = Repository::init_opts(root, &options).unwrap();
        let mut config = Config::open(&repository.path().join("config")).unwrap();
        config.set_str("user.name", "Manyhands Test").unwrap();
        config
            .set_str("user.email", "manyhands-test@example.invalid")
            .unwrap();
        std::fs::write(root.join("fixture.txt"), "fixture\n").unwrap();
        let mut index = repository.index().unwrap();
        index.add_path(Path::new("fixture.txt")).unwrap();
        let tree = repository.find_tree(index.write_tree().unwrap()).unwrap();
        let signature = Signature::new(
            "Manyhands Test",
            "manyhands-test@example.invalid",
            &git2::Time::new(0, 0),
        )
        .unwrap();
        repository
            .commit(
                Some("HEAD"),
                &signature,
                &signature,
                "Initial fixture commit",
                &tree,
                &[],
            )
            .unwrap();
        root.to_owned()
    }

    #[test]
    fn permission_denied_error_mappers_preserve_kind_operation_and_root() {
        let root = Path::new("/repository");

        let canonicalization = canonicalization_error(
            RepositoryOperation::Inspect,
            std::io::Error::from(std::io::ErrorKind::PermissionDenied),
        );
        assert_eq!(
            canonicalization.kind,
            RepositoryErrorKind::InaccessibleRepository
        );
        assert_eq!(canonicalization.operation, RepositoryOperation::Inspect);
        assert_eq!(canonicalization.root, None);

        let write = RepositoryError::io(
            RepositoryOperation::Enable,
            Some(root.to_owned()),
            std::io::Error::from(std::io::ErrorKind::PermissionDenied),
        );
        assert_eq!(write.kind, RepositoryErrorKind::Io);
        assert_eq!(write.operation, RepositoryOperation::Enable);
        assert_eq!(write.root.as_deref(), Some(root));
    }

    #[test]
    fn default_data_directory_reports_an_io_error_when_platform_data_is_absent() {
        let error = resolve_default_data_directory(None).unwrap_err();

        assert_eq!(error.operation, RepositoryOperation::OpenRegistry);
        assert_eq!(error.kind, RepositoryErrorKind::Io);
    }

    #[test]
    fn default_data_directory_preserves_a_platform_data_directory() {
        let supplied = PathBuf::from("/application/data");

        assert_eq!(
            resolve_default_data_directory(Some(supplied.clone())).unwrap(),
            supplied
        );
    }

    #[test]
    fn publication_rollback_incomplete_preserves_commit_failure_source() {
        let original = RepositoryError::new(
            RepositoryOperation::SetPublicationRemote,
            None,
            RepositoryErrorKind::Git,
            "commit failed",
        );
        let error = rollback_incomplete_for(
            RepositoryOperation::SetPublicationRemote,
            Path::new("/repository"),
            original,
            RestoreFailures {
                config: Some(RestoreFileError::Io(std::io::Error::other(
                    "restore failed",
                ))),
                exclude: None,
                head: None,
                branch: None,
                directory: None,
            },
        );

        assert_eq!(error.kind, RepositoryErrorKind::RollbackIncomplete);
        assert_eq!(error.operation, RepositoryOperation::SetPublicationRemote);
        assert!(
            std::error::Error::source(&error)
                .unwrap()
                .to_string()
                .contains("commit failed")
        );
        assert!(error.to_string().contains("restore failed"));
    }

    /// `ensure_configuration_path_clean` takes the index's entry for the
    /// configuration path when it is the canonical configuration of HEAD or
    /// of a commit on HEAD's first-parent history, and nothing else. Its walk
    /// of that history stops at the first commit whose entry it is: history
    /// past that commit is not read, so a commit missing from the object
    /// database beyond it changes nothing.
    #[test]
    fn the_configuration_check_takes_an_index_entry_from_first_parent_history_only() {
        let configuration = |primary: &str| {
            let source = format!("format_version = 1\nprimary_branch = \"{primary}\"\n");
            let parsed = canonical::parse_repository_config(&source).unwrap();
            assert_eq!(
                canonical::serialize_repository_config(&parsed).unwrap(),
                source
            );
            source
        };
        let first = configuration("main");
        let not_canonical = format!("{first}\n");
        let side = configuration("side");
        let head = configuration("develop");
        let elsewhere = configuration("elsewhere");
        // C1 holds `first`; C2, its child, holds `not_canonical`; S, another
        // child of C1, holds `side`; HEAD is C3, the merge of C2 and S, and
        // holds `head`. HEAD's first-parent history is C3, C2, C1.
        struct Fixture {
            _directory: tempfile::TempDir,
            root: PathBuf,
            c2: git2::Oid,
        }
        let fixture = || {
            let directory = tempfile::tempdir().unwrap();
            let root = directory.path().canonicalize().unwrap();
            let repository = Repository::init(&root).unwrap();
            let signature =
                Signature::new("Test", "test@example.invalid", &git2::Time::new(0, 0)).unwrap();
            let commit = |source: &str, update: Option<&str>, parents: &[&git2::Commit<'_>]| {
                let blob = repository.blob(source.as_bytes()).unwrap();
                let mut manyhands = repository.treebuilder(None).unwrap();
                manyhands.insert("config.toml", blob, 0o100644).unwrap();
                let manyhands = manyhands.write().unwrap();
                let mut tree = repository.treebuilder(None).unwrap();
                tree.insert(".manyhands", manyhands, 0o040000).unwrap();
                let tree = repository.find_tree(tree.write().unwrap()).unwrap();
                let oid = repository
                    .commit(update, &signature, &signature, "c", &tree, parents)
                    .unwrap();
                repository.find_commit(oid).unwrap()
            };
            let c1 = commit(&first, Some("HEAD"), &[]);
            let c2 = commit(&not_canonical, Some("HEAD"), &[&c1]);
            let s = commit(&side, None, &[&c1]);
            commit(&head, Some("HEAD"), &[&c2, &s]);
            Fixture {
                root,
                c2: c2.id(),
                _directory: directory,
            }
        };
        let stage = |fixture: &Fixture, source: Option<&str>| {
            let repository = Repository::open(&fixture.root).unwrap();
            let mut index = repository.index().unwrap();
            index.clear().unwrap();
            if let Some(source) = source {
                let blob = repository.blob(source.as_bytes()).unwrap();
                index
                    .add(&IndexEntry {
                        ctime: git2::IndexTime::new(0, 0),
                        mtime: git2::IndexTime::new(0, 0),
                        dev: 0,
                        ino: 0,
                        mode: 0o100644,
                        uid: 0,
                        gid: 0,
                        file_size: source.len() as u32,
                        id: blob,
                        flags: 0,
                        flags_extended: 0,
                        path: canonical::CONFIG_PATH.as_bytes().to_vec(),
                    })
                    .unwrap();
            }
            index.write().unwrap();
        };
        let on_disk = |fixture: &Fixture, source: &str| {
            let path = fixture.root.join(canonical::CONFIG_PATH);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, source).unwrap();
        };
        // C2's object is removed, so a walk that reads past HEAD fails.
        let lose_c2 = |fixture: &Fixture| {
            let hex = fixture.c2.to_string();
            let repository = Repository::open(&fixture.root).unwrap();
            std::fs::remove_file(
                repository
                    .path()
                    .join("objects")
                    .join(&hex[..2])
                    .join(&hex[2..]),
            )
            .unwrap();
        };
        // (row, the index's entry, the worktree's file, C2 lost, accepted)
        let rows: [(&str, Option<&str>, &str, bool, bool); 8] = [
            ("the index holds HEAD's", Some(&head), &head, false, true),
            (
                "the index holds a first-parent ancestor's",
                Some(&first),
                &head,
                false,
                true,
            ),
            (
                "the index holds a first-parent ancestor's that is not canonical",
                Some(&not_canonical),
                &head,
                false,
                false,
            ),
            (
                "the index holds only a second parent's",
                Some(&side),
                &head,
                false,
                false,
            ),
            (
                "the index holds one no commit holds",
                Some(&elsewhere),
                &head,
                false,
                false,
            ),
            ("the index holds none", None, &head, false, false),
            (
                "the worktree's file is not HEAD's",
                Some(&head),
                &first,
                false,
                false,
            ),
            (
                "the index holds HEAD's and HEAD's first parent is missing",
                Some(&head),
                &head,
                true,
                true,
            ),
        ];
        let mut wrong = Vec::new();
        for (row, index, worktree, lost, accepted) in rows {
            let fixture = fixture();
            stage(&fixture, index);
            on_disk(&fixture, worktree);
            if lost {
                lose_c2(&fixture);
            }
            let repository = Repository::open(&fixture.root).unwrap();
            let checked = ensure_configuration_path_clean(
                &repository,
                &fixture.root,
                RepositoryOperation::SetPublicationRemote,
            );
            let as_expected = match (&checked, accepted) {
                (Ok(()), true) => true,
                (Err(error), false) => error.kind == RepositoryErrorKind::DirtyConfigurationPath,
                _ => false,
            };
            if !as_expected {
                wrong.push(format!("{row}: {checked:?}"));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    #[test]
    fn nonblob_configuration_tree_entry_is_not_a_stale_index_candidate() {
        let directory = tempfile::tempdir().unwrap();
        let repository = Repository::init(directory.path()).unwrap();
        let empty = repository.treebuilder(None).unwrap().write().unwrap();
        let mut manyhands = repository.treebuilder(None).unwrap();
        manyhands.insert("config.toml", empty, 0o040000).unwrap();
        let manyhands = manyhands.write().unwrap();
        let mut root = repository.treebuilder(None).unwrap();
        root.insert(".manyhands", manyhands, 0o040000).unwrap();
        let tree = repository.find_tree(root.write().unwrap()).unwrap();
        let signature =
            Signature::new("Test", "test@example.invalid", &git2::Time::new(0, 0)).unwrap();
        let commit_oid = repository
            .commit(Some("HEAD"), &signature, &signature, "nonblob", &tree, &[])
            .unwrap();
        let commit = repository.find_commit(commit_oid).unwrap();
        let blob = repository
            .blob(b"format_version = 1\nprimary_branch = \"main\"\n")
            .unwrap();
        let mut index = Index::new().unwrap();
        index
            .add(&IndexEntry {
                ctime: git2::IndexTime::new(0, 0),
                mtime: git2::IndexTime::new(0, 0),
                dev: 0,
                ino: 0,
                mode: 0o100644,
                uid: 0,
                gid: 0,
                file_size: 0,
                id: blob,
                flags: 0,
                flags_extended: 0,
                path: canonical::CONFIG_PATH.as_bytes().to_vec(),
            })
            .unwrap();
        let staged = index
            .get_path(Path::new(canonical::CONFIG_PATH), 0)
            .map(|entry| (entry.id, entry.mode))
            .unwrap();

        // No entry is found in a tree whose configuration path is a tree:
        // not the index's, and not the tree entry itself, in either mode.
        for wanted in [staged, (empty, 0o100644), (empty, 0o040000)] {
            assert!(
                !first_parent_configuration_holds(
                    &repository,
                    &commit,
                    wanted,
                    RepositoryOperation::SetPublicationRemote,
                    directory.path(),
                )
                .unwrap(),
                "{wanted:?}"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn creation_target_validation_rejects_a_substituted_symlink() {
        use std::os::unix::fs::symlink;

        let parent = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let root = parent.path().join("project");
        std::fs::create_dir(&root).unwrap();
        std::fs::remove_dir(&root).unwrap();
        symlink(outside.path(), &root).unwrap();

        let error = validate_creation_target(&root).unwrap_err();

        assert_eq!(error.operation, RepositoryOperation::CreateAndEnable);
        assert_eq!(error.kind, RepositoryErrorKind::InvalidPath);
        assert!(
            std::fs::symlink_metadata(&root)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert!(std::fs::read_dir(outside.path()).unwrap().next().is_none());
    }

    #[test]
    fn owned_target_cleanup_refuses_a_nonempty_target() {
        let parent = tempfile::tempdir().unwrap();
        let root = parent.path().join("project");
        std::fs::create_dir(&root).unwrap();
        let root = std::fs::canonicalize(root).unwrap();
        let owned = OwnedTarget::new(&root).unwrap();
        std::fs::write(root.join("preserve.txt"), "preserve\n").unwrap();

        let error = owned.remove_if_empty().unwrap_err();

        assert!(error.to_string().contains("target is no longer empty"));
        assert!(root.join("preserve.txt").is_file());
    }

    fn isolated_config(level: ConfigLevel, source: &str) -> (tempfile::TempDir, Config) {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("config");
        std::fs::write(&path, source).unwrap();
        let mut config = Config::new().unwrap();
        config.add_file(&path, level, false).unwrap();
        (directory, config)
    }

    #[test]
    fn identity_resolver_uses_only_complete_values_from_one_configuration_level() {
        let (_local_directory, local) =
            isolated_config(ConfigLevel::Local, "[user]\nname = Local Name\n");
        let (_effective_directory, mut effective) = isolated_config(
            ConfigLevel::Global,
            "[user]\nemail = global@example.invalid\n",
        );

        assert!(
            resolve_identity(
                &local,
                &effective,
                Path::new("/"),
                RepositoryOperation::Inspect,
            )
            .unwrap()
            .is_none()
        );

        effective.set_str("user.name", "Global Name").unwrap();
        assert_eq!(
            resolve_identity(
                &local,
                &effective,
                Path::new("/"),
                RepositoryOperation::Inspect,
            )
            .unwrap()
            .map(|(identity, level)| (identity.name, identity.email, level)),
            Some((
                "Global Name".to_owned(),
                "global@example.invalid".to_owned(),
                ConfigLevel::Global
            ))
        );
    }

    #[test]
    fn identity_validation_rejects_empty_or_nul_values() {
        for identity in [
            CommitIdentity {
                name: String::new(),
                email: "person@example.invalid".to_owned(),
            },
            CommitIdentity {
                name: "Person".to_owned(),
                email: String::new(),
            },
            CommitIdentity {
                name: "Person\0Name".to_owned(),
                email: "person@example.invalid".to_owned(),
            },
            CommitIdentity {
                name: "Person".to_owned(),
                email: "person\0@example.invalid".to_owned(),
            },
        ] {
            let error = validate_identity(&identity, RepositoryOperation::Enable).unwrap_err();
            assert_eq!(error.kind, RepositoryErrorKind::InvalidIdentity);
        }

        assert!(
            validate_identity(
                &CommitIdentity {
                    name: "Person".to_owned(),
                    email: "person@example.invalid".to_owned(),
                },
                RepositoryOperation::Enable
            )
            .is_ok()
        );
    }

    /// What libgit2 1.9 makes a signature of: it refuses `<` and `>`
    /// in either value, drops white space and `, : ; " \ '` from both
    /// ends, and refuses a value that is then empty. It writes a line
    /// break into the commit as it is, which no reader can then parse.
    #[test]
    fn identity_validation_refuses_what_a_commit_would_not_carry_unchanged() {
        let plain = "Example Person";
        let email = "example@example.invalid";
        for (name, email) in [
            ("Example Person <example@example.invalid>", email),
            (plain, "<example@example.invalid>"),
            ("Example > Person", email),
            (plain, "example>@example.invalid"),
            ("Example\nPerson", email),
            (plain, "example@example.invalid\n"),
            ("Example\tPerson", email),
            (" Example Person", email),
            ("Example Person,", email),
            (plain, "'example@example.invalid'"),
            (";", email),
            (plain, " "),
        ] {
            let identity = CommitIdentity {
                name: name.to_owned(),
                email: email.to_owned(),
            };
            let error = validate_identity(&identity, RepositoryOperation::CreateAndEnable)
                .expect_err(&format!("{name:?} {email:?}"));
            assert_eq!(error.kind, RepositoryErrorKind::InvalidIdentity);
        }

        for (name, email) in [
            (plain, email),
            ("Ada O'Brien, Jr.", "ada.obrien@example.invalid"),
            ("Zoë Example", "zoë@example.invalid"),
            // An email need not hold an `@` for Git to commit as it.
            ("Person", "person"),
        ] {
            let identity = CommitIdentity {
                name: name.to_owned(),
                email: email.to_owned(),
            };
            assert!(
                validate_identity(&identity, RepositoryOperation::CreateAndEnable).is_ok(),
                "{name:?} {email:?}"
            );
        }
    }

    /// The level that holds a whole pair decides it: one Git cannot commit
    /// as is no identity, and a level below is not used in its place.
    #[test]
    fn identity_resolver_finds_none_where_the_deciding_pair_cannot_be_committed() {
        let bracketed = "[user]\nname = \"Example <example@example.invalid>\"\n\
                         email = example@example.invalid\n";
        let complete = "[user]\nname = Global Name\nemail = global@example.invalid\n";
        let resolved = |local: &str, global: &str| {
            let (_local_directory, local) = isolated_config(ConfigLevel::Local, local);
            let (_global_directory, global) = isolated_config(ConfigLevel::Global, global);
            resolve_identity(&local, &global, Path::new("/"), RepositoryOperation::Enable)
                .unwrap()
                .map(|(identity, level)| (identity.name, level))
        };

        assert_eq!(resolved(bracketed, complete), None);
        assert_eq!(resolved("", bracketed), None);
        assert_eq!(
            resolved("", complete),
            Some(("Global Name".to_owned(), ConfigLevel::Global))
        );
    }

    #[test]
    fn committed_configuration_oid_rejects_a_tree_entry() {
        let directory = tempfile::tempdir().unwrap();
        let repository = Repository::init(directory.path()).unwrap();
        let empty_tree = repository
            .find_tree(repository.treebuilder(None).unwrap().write().unwrap())
            .unwrap();
        let mut configuration_directory = repository.treebuilder(None).unwrap();
        configuration_directory
            .insert("config.toml", empty_tree.id(), 0o040000)
            .unwrap();
        let configuration_directory = repository
            .find_tree(configuration_directory.write().unwrap())
            .unwrap();
        let mut root = repository.treebuilder(None).unwrap();
        root.insert(".manyhands", configuration_directory.id(), 0o040000)
            .unwrap();
        let root = repository.find_tree(root.write().unwrap()).unwrap();
        let signature = Signature::now("Manyhands Test", "manyhands-test@example.invalid").unwrap();
        repository
            .commit(
                Some("HEAD"),
                &signature,
                &signature,
                "Tree configuration",
                &root,
                &[],
            )
            .unwrap();

        let error = committed_configuration_blob_oid(&repository, directory.path()).unwrap_err();

        assert_eq!(error.operation, RepositoryOperation::Enable);
        assert_eq!(error.kind, RepositoryErrorKind::Git);
        assert_eq!(error.root, Some(directory.path().to_owned()));
    }

    #[test]
    fn rollback_failure_from_real_files_preserves_both_restore_errors_and_original_context() {
        let directory = tempfile::tempdir().unwrap();
        let blocker = directory.path().join("not-a-directory");
        std::fs::write(&blocker, "blocker").unwrap();
        let failures = restore_enablement(
            &blocker.join("config"),
            Some(b"config"),
            &blocker.join("exclude"),
            Some(b"exclude"),
            None,
            None,
        )
        .unwrap_err();
        assert!(failures.config.is_some());
        assert!(failures.exclude.is_some());
        let original = RepositoryError::new(
            RepositoryOperation::Enable,
            Some(PathBuf::from("/repository")),
            RepositoryErrorKind::Git,
            "initialization commit failed",
        );
        let error = rollback_incomplete(Path::new("/repository"), original, *failures);

        assert_eq!(error.kind, RepositoryErrorKind::RollbackIncomplete);
        assert!(error.to_string().contains("initialization commit failed"));
        assert!(
            error
                .to_string()
                .contains("configuration restoration failed")
        );
        assert!(error.to_string().contains("exclude restoration failed"));
        assert!(std::error::Error::source(&error).is_some());
    }

    #[test]
    fn configuration_directory_creation_records_only_this_attempts_success() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();

        assert!(prepare_configuration_parent(root).unwrap());
        assert!(!prepare_configuration_parent(root).unwrap());
    }

    #[test]
    fn unborn_head_snapshot_reports_a_missing_head_as_enable_git_error() {
        let directory = tempfile::tempdir().unwrap();
        let repository = Repository::init(directory.path()).unwrap();
        std::fs::remove_file(repository.path().join("HEAD")).unwrap();

        let error = snapshot_unborn_head(&repository, directory.path()).unwrap_err();

        assert_eq!(error.operation, RepositoryOperation::Enable);
        assert_eq!(error.kind, RepositoryErrorKind::Git);
    }

    #[test]
    fn failed_replacement_after_prepared_parent_removes_owned_empty_directory() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        let config = root.join(canonical::CONFIG_PATH);
        let exclude = root.join("exclude");

        assert!(prepare_configuration_parent(root).unwrap());
        std::fs::create_dir(&config).unwrap();
        assert!(replace_bytes_atomically(&config, b"config", root).is_err());
        std::fs::remove_dir(&config).unwrap();

        restore_enablement(
            &config,
            None,
            &exclude,
            None,
            Some(config.parent().unwrap()),
            None,
        )
        .unwrap();

        assert!(!root.join(".manyhands").exists());
    }
}
