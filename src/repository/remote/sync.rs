//! Deliberate synchronization composes the owned state and scoped transport seams.
#![allow(clippy::result_large_err)]
#[cfg(test)]
#[path = "sync_tests.rs"]
mod tests;
#[cfg(windows)]
#[path = "windows_resolution.rs"]
mod windows_resolution;
use super::*;
use crate::repository::discovery::ContextKey;
use crate::repository::integration::{artifacts, prepare, resolution, validate};
use crate::repository::promotion::record::ChildExecution;
use crate::repository::{keys::*, transport::*, *};
use reservation::{PublicationIntent, PublicationSettlement, PushIntentRelation};
use state::{
    SynchronizationAuthority as Authority, SynchronizationCheckpoint as Checkpoint,
    SynchronizationEvidence as Evidence,
};
#[cfg(windows)]
use windows_resolution::{
    ResolutionIndexLock, open_ref_log_file, ref_log_stamp, ref_root_identity,
    refuse_ambiguous_resolution_backend_locks, sync_git_role,
};
#[cfg(test)]
type ResolutionIndexLockHook = std::sync::Mutex<Vec<(PathBuf, Box<dyn FnOnce() + Send>)>>;
#[cfg(test)]
static RESOLUTION_INDEX_LOCK_HOOK: std::sync::OnceLock<ResolutionIndexLockHook> =
    std::sync::OnceLock::new();
#[cfg(test)]
static RESOLUTION_INDEX_PERSIST_HOOK: std::sync::OnceLock<ResolutionIndexLockHook> =
    std::sync::OnceLock::new();
#[cfg(test)]
static RESOLUTION_INDEX_SCRATCH_HOOK: std::sync::OnceLock<ResolutionIndexLockHook> =
    std::sync::OnceLock::new();
#[cfg(test)]
static RESOLUTION_INDEX_INSTALL_HOOK: std::sync::OnceLock<ResolutionIndexLockHook> =
    std::sync::OnceLock::new();
#[cfg(test)]
static RESOLUTION_INDEX_EFFECT_HOOK: std::sync::OnceLock<ResolutionIndexLockHook> =
    std::sync::OnceLock::new();
#[cfg(test)]
static RESOLUTION_INDEX_RETIRE_HOOK: std::sync::OnceLock<ResolutionIndexLockHook> =
    std::sync::OnceLock::new();
#[cfg(test)]
static RESOLUTION_REF_REFRESH_HOOK: std::sync::OnceLock<ResolutionIndexLockHook> =
    std::sync::OnceLock::new();
#[cfg(test)]
static LOCAL_RECONCILIATION_PREPARED_HOOK: std::sync::OnceLock<ResolutionIndexLockHook> =
    std::sync::OnceLock::new();
#[cfg(test)]
static MERGE_METADATA_OBSERVED_HOOK: std::sync::OnceLock<ResolutionIndexLockHook> =
    std::sync::OnceLock::new();
#[cfg(test)]
static CANDIDATE_RECONCILIATION_OBSERVED_HOOK: std::sync::OnceLock<ResolutionIndexLockHook> =
    std::sync::OnceLock::new();
#[cfg(test)]
static MERGE_METADATA_UNLINKED_HOOK: std::sync::OnceLock<ResolutionIndexLockHook> =
    std::sync::OnceLock::new();

#[cfg(test)]
fn resolution_hook_root(root: &Path) -> PathBuf {
    // Fixture aliases and libgit2's plain Windows paths must key the same
    // test callback as canonical public roots. Missing roots retain their key;
    // this best-effort lookup is never used for production authorization.
    root.canonicalize().unwrap_or_else(|_| root.to_owned())
}

#[cfg(test)]
fn set_resolution_index_lock_hook(root: PathBuf, hook: impl FnOnce() + Send + 'static) {
    RESOLUTION_INDEX_LOCK_HOOK
        .get_or_init(|| std::sync::Mutex::new(Vec::new()))
        .lock()
        .expect("resolution index-lock hook")
        .push((resolution_hook_root(&root), Box::new(hook)));
}

#[cfg(test)]
fn set_resolution_index_persist_hook(root: PathBuf, hook: impl FnOnce() + Send + 'static) {
    RESOLUTION_INDEX_PERSIST_HOOK
        .get_or_init(|| std::sync::Mutex::new(Vec::new()))
        .lock()
        .expect("resolution index-persist hook")
        .push((resolution_hook_root(&root), Box::new(hook)));
}

#[cfg(test)]
fn set_resolution_index_scratch_hook(root: PathBuf, hook: impl FnOnce() + Send + 'static) {
    RESOLUTION_INDEX_SCRATCH_HOOK
        .get_or_init(|| std::sync::Mutex::new(Vec::new()))
        .lock()
        .expect("resolution index-scratch hook")
        .push((resolution_hook_root(&root), Box::new(hook)));
}

#[cfg(test)]
fn set_resolution_index_install_hook(root: PathBuf, hook: impl FnOnce() + Send + 'static) {
    RESOLUTION_INDEX_INSTALL_HOOK
        .get_or_init(|| std::sync::Mutex::new(Vec::new()))
        .lock()
        .expect("resolution index-install hook")
        .push((resolution_hook_root(&root), Box::new(hook)));
}

#[cfg(test)]
fn set_resolution_index_effect_hook(root: PathBuf, hook: impl FnOnce() + Send + 'static) {
    RESOLUTION_INDEX_EFFECT_HOOK
        .get_or_init(|| std::sync::Mutex::new(Vec::new()))
        .lock()
        .expect("resolution index-effect hook")
        .push((resolution_hook_root(&root), Box::new(hook)));
}

#[cfg(test)]
fn set_resolution_index_retire_hook(root: PathBuf, hook: impl FnOnce() + Send + 'static) {
    RESOLUTION_INDEX_RETIRE_HOOK
        .get_or_init(|| std::sync::Mutex::new(Vec::new()))
        .lock()
        .expect("resolution index-retire hook")
        .push((resolution_hook_root(&root), Box::new(hook)));
}

#[cfg(test)]
fn set_resolution_ref_refresh_hook(root: PathBuf, hook: impl FnOnce() + Send + 'static) {
    RESOLUTION_REF_REFRESH_HOOK
        .get_or_init(|| std::sync::Mutex::new(Vec::new()))
        .lock()
        .expect("resolution ref-refresh hook")
        .push((resolution_hook_root(&root), Box::new(hook)));
}

#[cfg(test)]
fn set_local_reconciliation_prepared_hook(root: PathBuf, hook: impl FnOnce() + Send + 'static) {
    LOCAL_RECONCILIATION_PREPARED_HOOK
        .get_or_init(|| std::sync::Mutex::new(Vec::new()))
        .lock()
        .expect("local reconciliation prepared hook")
        .push((resolution_hook_root(&root), Box::new(hook)));
}

#[cfg(test)]
fn set_merge_metadata_observed_hook(root: PathBuf, hook: impl FnOnce() + Send + 'static) {
    MERGE_METADATA_OBSERVED_HOOK
        .get_or_init(|| std::sync::Mutex::new(Vec::new()))
        .lock()
        .expect("merge metadata observed hook")
        .push((resolution_hook_root(&root), Box::new(hook)));
}

/// Runs once the generic candidate path has finished its checks outside the
/// lease, directly before it takes the lease to observe the recorded effect.
#[cfg(test)]
fn set_candidate_reconciliation_observed_hook(root: PathBuf, hook: impl FnOnce() + Send + 'static) {
    CANDIDATE_RECONCILIATION_OBSERVED_HOOK
        .get_or_init(|| std::sync::Mutex::new(Vec::new()))
        .lock()
        .expect("candidate reconciliation observed hook")
        .push((resolution_hook_root(&root), Box::new(hook)));
}

/// Runs after one owned merge-metadata member was unlinked. Callbacks
/// registered for a root are consumed in order, one per unlink.
#[cfg(test)]
fn set_merge_metadata_unlinked_hook(root: PathBuf, hook: impl FnOnce() + Send + 'static) {
    MERGE_METADATA_UNLINKED_HOOK
        .get_or_init(|| std::sync::Mutex::new(Vec::new()))
        .lock()
        .expect("merge metadata unlinked hook")
        .push((resolution_hook_root(&root), Box::new(hook)));
}

#[cfg(test)]
fn run_resolution_index_hook(hooks: &std::sync::OnceLock<ResolutionIndexLockHook>, root: &Path) {
    let root = resolution_hook_root(root);
    let hook = {
        let mut hooks = hooks
            .get_or_init(|| std::sync::Mutex::new(Vec::new()))
            .lock()
            .expect("resolution index hook");
        hooks
            .iter()
            .position(|(expected_root, _)| expected_root == &root)
            .map(|position| hooks.remove(position).1)
    };
    if let Some(hook) = hook {
        hook();
    }
}

#[cfg(test)]
fn run_resolution_index_lock_hook(root: &Path) {
    run_resolution_index_hook(&RESOLUTION_INDEX_LOCK_HOOK, root);
}

#[cfg(test)]
fn run_resolution_index_persist_hook(root: &Path) {
    run_resolution_index_hook(&RESOLUTION_INDEX_PERSIST_HOOK, root);
}

#[cfg(test)]
fn run_resolution_index_scratch_hook(root: &Path) {
    run_resolution_index_hook(&RESOLUTION_INDEX_SCRATCH_HOOK, root);
}

#[cfg(test)]
fn run_resolution_index_install_hook(root: &Path) {
    run_resolution_index_hook(&RESOLUTION_INDEX_INSTALL_HOOK, root);
}

#[cfg(test)]
fn run_resolution_index_effect_hook(root: &Path) {
    run_resolution_index_hook(&RESOLUTION_INDEX_EFFECT_HOOK, root);
}

#[cfg(test)]
fn run_resolution_index_retire_hook(root: &Path) {
    run_resolution_index_hook(&RESOLUTION_INDEX_RETIRE_HOOK, root);
}

#[cfg(test)]
use std::path::PathBuf;
use std::{fmt, io::Read, path::Path};

#[cfg(unix)]
use std::{
    ffi::CString,
    io::Write,
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::{ffi::OsStrExt, fs::MetadataExt},
    },
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PublishPendingReason {
    NoPublicationRemote,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SynchronizationOutcome {
    Published {
        target: SynchronizationTarget,
        oid: git2::Oid,
    },
    AlreadyCurrent {
        target: SynchronizationTarget,
        oid: git2::Oid,
    },
    PublishPending {
        target: SynchronizationTarget,
        local_oid: git2::Oid,
        reason: PublishPendingReason,
    },
}
/// A redacted inspected conflict entry. The path is represented only by its
/// capability token; callers cannot substitute a repository path.
#[derive(Clone, Debug)]
pub struct SynchronizationConflictPath {
    pub token: merge::ConflictPathToken,
    pub eligibility: merge::ConflictEligibility,
}

/// Actual Git state correlated with one retained durable integration step.
#[derive(Clone, Debug)]
pub struct SynchronizationConflictInspection {
    pub operation_id: OperationId,
    pub target: SynchronizationTarget,
    pub stage: SynchronizationStage,
    pub local_parent: git2::Oid,
    pub incoming_parent: git2::Oid,
    pub observation: merge::ConflictObservation,
    pub paths: Vec<SynchronizationConflictPath>,
}

/// Explicit, ephemeral conflict sides. Debug formatting redacts every body.
#[derive(Clone)]
pub struct EphemeralSynchronizationConflictSides {
    pub base: Option<merge::RedactedConflictBytes>,
    pub local: Option<merge::RedactedConflictBytes>,
    pub incoming: Option<merge::RedactedConflictBytes>,
    pub current: Option<merge::RedactedConflictBytes>,
}

impl fmt::Debug for EphemeralSynchronizationConflictSides {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("EphemeralSynchronizationConflictSides(<redacted>)")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SynchronizationStage {
    Context,
    Primary,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SynchronizationResult {
    Complete(SynchronizationOutcome),
    IndexPending(IndexPending<SynchronizationOutcome>),
}
/// What the observer of a synchronization asks of it at a safe point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SafePointRequest {
    Continue,
    /// Stop here. The synchronization requests its own cancellation, as
    /// `cancel_remote_operation` does for it from outside, and the safe
    /// point it has reached then honors it: the operation ends
    /// cancelled, with what it had done kept.
    Cancel,
    /// Go no further in this call, and leave the operation as it is:
    /// the call ends with `RecoveryRequired`, nothing is asked of the
    /// operation, and a later call under its ID takes it up. For an
    /// observer that cannot tell whether to go on.
    Stop,
}

/// What `synchronize_remote_observed` tells of the safe points a
/// synchronization reaches, and asks at each whether to go on.
///
/// It is called on the thread that runs the synchronization, once at
/// each safe point and before the synchronization's own check of it.
/// `BeforeLocalUpdate` and `AfterLocalUpdate` are reached while the
/// repository's lease is held: an observer must not call an operation
/// of the repository from here.
pub trait SynchronizationObserver {
    fn safe_point(&mut self, point: RemoteOperationSafePoint) -> SafePointRequest;

    /// Told once the remote is known to hold `commit` on the target's
    /// branch, before the safe point that follows verification:
    /// `published` says a push of this operation put it there, and not
    /// that the remote held it already. The operation's row does not
    /// say which until its outcome is recorded, so an observer that is
    /// about to stop the synchronization at that safe point learns it
    /// here.
    fn verified(&mut self, _commit: git2::Oid, _published: bool) {}

    /// Told once, when a synchronization that publishes past a conflict
    /// (`SynchronizationSettings::publish_past_primary_conflict`) found that
    /// merging the primary into the branch conflicts, and went on without the
    /// merge. `paths` are the conflicted paths, sorted, never their contents.
    /// Nothing remembers it: a later synchronization tries the merge again.
    fn primary_merge_skipped(&mut self, _paths: Vec<String>) {}
}

/// The observer of a synchronization nothing observes.
struct Unobserved;

impl SynchronizationObserver for Unobserved {
    fn safe_point(&mut self, _: RemoteOperationSafePoint) -> SafePointRequest {
        SafePointRequest::Continue
    }
}

/// How `synchronize_remote_observed` is to synchronize.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SynchronizationSettings {
    /// Never merge. A target whose local and remote history have
    /// diverged is `MergeRequired`, before anything of a merge is
    /// prepared: no integration window, no candidate and no conflict is
    /// left. A synchronization that already holds a merge of its own,
    /// begun without this setting, is `RecoveryRequired` and is not
    /// continued.
    pub refuse_divergence: bool,
    /// When merging the primary into a context's branch conflicts, publish
    /// the branch as it stands, without the merge, and tell the observer
    /// (`primary_merge_skipped`), instead of stopping on a pending conflict.
    /// The merge is left to whoever works the branch next. Only the primary
    /// stage of a context target is passed over: a conflict with the remote
    /// copy of the branch still stops, since pushing would not fast-forward.
    pub publish_past_primary_conflict: bool,
}

#[derive(Debug)]
pub enum SynchronizationError {
    Repository(RepositoryError),
    Transport(SshTransportError),
    Busy,
    PollYielding,
    Interrupted,
    TargetNotMaterialized,
    WorktreeNotClean {
        target: SynchronizationTarget,
    },
    WorktreeConflicted {
        target: SynchronizationTarget,
    },
    PrimaryMissing,
    RemoteContextDeleted,
    /// Push proof from an earlier generation left the history unknown:
    /// resumable, and a poll can settle it.
    HistoryUnknown,
    /// The evidence for the context says its history is unknown. Terminal:
    /// the operation is ended and the reservation let go, and only the
    /// owner's repair (`remote history`) settles it.
    HistoryUnresolved,
    /// A real Git merge is installed in the target worktree. The branch HEAD
    /// remains on the local parent and callers must inspect/repair explicitly.
    ConflictPending {
        target: SynchronizationTarget,
        operation_id: OperationId,
        stage: SynchronizationStage,
    },
    /// A divergent merge needs a committing identity; no candidate or merge
    /// state was created. An explicit restart may supply a
    /// `ConfirmedCommitIdentity` carrying this `expected_configuration`, the
    /// digest of the observed Git identity configuration.
    IdentityRequired {
        target: SynchronizationTarget,
        expected_configuration: merge::ExpectedConfiguration,
    },
    ExternalResolutionRequired {
        target: SynchronizationTarget,
        operation_id: OperationId,
    },
    MergeRequired {
        target: SynchronizationTarget,
    },
    /// A pull-only synchronization of the primary (a pull-request
    /// repository's own, design Part D) found commits on the local primary
    /// that the remote does not have, which it never merges or pushes.
    /// `commits` are the newest of them, at most 20, newest first, each
    /// with its summary line, and `complete` says whether that is all of
    /// them. Terminal: the operation is ended and the reservation let go.
    PrimaryHasLocalCommits {
        commits: Vec<(git2::Oid, String)>,
        complete: bool,
    },
    /// A ticket context's head lacks the closure the primary it fetched
    /// holds, and nothing was merged that could give it that closure
    /// (R-30): it is not pushed. Terminal for an `item sync`, as
    /// `HistoryUnresolved` is: the operation is ended and the reservation
    /// let go. A lifecycle child is kept for its parent.
    TicketClosed,
    PushRejected,
    ExternalChange,
    RecoveryRequired,
}
impl SynchronizationError {
    /// The operation whose row the synchronization was refused for, when
    /// another's row is why; see `RepositoryError::blocker`.
    pub fn blocker(&self) -> Option<&crate::repository::Blocker> {
        match self {
            Self::Repository(error) => error.blocker(),
            _ => None,
        }
    }
}

impl fmt::Display for SynchronizationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Repository(_) => "synchronization repository unavailable",
            Self::Transport(_) => "synchronization transport unavailable",
            Self::Busy => "remote operation busy",
            Self::PollYielding => "automatic observation yielding",
            Self::Interrupted => "synchronization interrupted",
            Self::TargetNotMaterialized => "target not materialized",
            Self::WorktreeNotClean { .. } => "target worktree not clean",
            Self::WorktreeConflicted { .. } => "target worktree conflicted",
            Self::PrimaryMissing => "primary missing",
            Self::RemoteContextDeleted => "remote context deleted",
            Self::HistoryUnknown => "publication history unknown",
            Self::HistoryUnresolved => "publication history unresolved",
            Self::ConflictPending { .. } => "synchronization conflict pending",
            Self::IdentityRequired { .. } => "commit identity required",
            Self::ExternalResolutionRequired { .. } => "external conflict resolution required",
            Self::MergeRequired { .. } => "merge required",
            Self::PrimaryHasLocalCommits { .. } => "primary has local commits",
            Self::TicketClosed => "ticket closed",
            Self::PushRejected => "push rejected",
            Self::ExternalChange => "external change",
            Self::RecoveryRequired => "synchronization recovery required",
        })
    }
}
impl std::error::Error for SynchronizationError {}
impl From<RepositoryError> for SynchronizationError {
    fn from(error: RepositoryError) -> Self {
        Self::Repository(error)
    }
}
impl From<integration::Error> for SynchronizationError {
    fn from(error: integration::Error) -> Self {
        match error {
            integration::Error::RecoveryRequired => Self::RecoveryRequired,
            integration::Error::ExternalChange => Self::ExternalChange,
        }
    }
}
impl From<SshTransportError> for SynchronizationError {
    fn from(error: SshTransportError) -> Self {
        if error.kind == SshTransportErrorKind::PushRejected {
            Self::PushRejected
        } else {
            Self::Transport(error)
        }
    }
}
#[derive(Clone, Copy)]
enum PushAbsenceBoundary {
    Deleted,
    Unknown,
    /// A push was intended that nothing answered. `blocker` is the newest
    /// operation whose push that is, when it is not the caller's own.
    Ambiguous {
        blocker: Option<OperationId>,
    },
}
impl PushAbsenceBoundary {
    /// What a synchronization meeting the boundary is answered with. An
    /// ambiguity of another operation's push is `recovery_required` naming
    /// that operation, which only the person can answer, by its abandon;
    /// one of the caller's own names nothing, as before.
    fn error(self) -> SynchronizationError {
        match self {
            Self::Deleted => SynchronizationError::RemoteContextDeleted,
            Self::Unknown => SynchronizationError::HistoryUnknown,
            Self::Ambiguous {
                blocker: Some(operation_id),
            } => SynchronizationError::Repository(state::recovery_required().with_blocker(Some(
                crate::repository::Blocker {
                    family: crate::repository::OperationFamily::Remote,
                    operation_id,
                    live: None,
                    seen: None,
                },
            ))),
            Self::Ambiguous { blocker: None } => SynchronizationError::RecoveryRequired,
        }
    }
}
fn unverified_push_error(error: SynchronizationError) -> SynchronizationError {
    match error {
        SynchronizationError::ExternalChange => SynchronizationError::RecoveryRequired,
        SynchronizationError::Transport(error)
            if error.kind == SshTransportErrorKind::EndpointChanged =>
        {
            SynchronizationError::RecoveryRequired
        }
        other => other,
    }
}
/// What a scoped action's call checks of the operation around a step on
/// its connection: the reservation's boundary, that the action snapshot
/// (`expected`) still holds, and that the connection's endpoint is the
/// action's (`expectation`). A failed boundary or snapshot is the call's
/// answer (`Ok(Err(..))`); a failed endpoint check is the transport's.
struct ActionChecks<'c> {
    service: &'c RepositoryService,
    root: &'c Path,
    plan: &'c RemoteRefPlan,
    expected: &'c super::observation::ObservationConfiguration,
    expectation: &'c crate::repository::transport::SshScopeExpectation,
    boundary: &'c dyn Fn(&Path) -> Result<(), SynchronizationError>,
}
impl ActionChecks<'_> {
    /// Before a step: the boundary, the snapshot, then the endpoint.
    fn before(
        &self,
        remote: &crate::repository::transport::AuthenticatedSshRemote<'_, '_>,
    ) -> Result<Result<(), SynchronizationError>, SshTransportError> {
        if let Err(error) = self.held(remote) {
            return Ok(Err(error));
        }
        remote.require_action_expectation(self.expectation)?;
        Ok(Ok(()))
    }
    /// After a step: the endpoint, then the boundary and the snapshot.
    fn after(
        &self,
        remote: &crate::repository::transport::AuthenticatedSshRemote<'_, '_>,
    ) -> Result<Result<(), SynchronizationError>, SshTransportError> {
        remote.require_action_expectation(self.expectation)?;
        Ok(self.held(remote))
    }
    /// The boundary and the snapshot, its key read on the call's registry
    /// connection.
    fn held(
        &self,
        remote: &crate::repository::transport::AuthenticatedSshRemote<'_, '_>,
    ) -> Result<(), SynchronizationError> {
        (self.boundary)(self.root)?;
        if self.service.synchronization_configuration_matches_reading(
            Some(remote.call_registry()),
            self.root,
            self.plan,
            self.expected,
        )? {
            Ok(())
        } else {
            Err(SynchronizationError::ExternalChange)
        }
    }
}
fn decision(value: RemoteSafePointOutcome) -> Result<(), SynchronizationError> {
    match value {
        RemoteSafePointOutcome::Continue => Ok(()),
        _ => Err(SynchronizationError::Interrupted),
    }
}

// Worktree paths are derived here and never enter requests, records or errors.
fn local_target(
    service: &RepositoryService,
    root: &Path,
    primary: &str,
    target: &SynchronizationTarget,
) -> Result<git2::Repository, SynchronizationError> {
    checked_target(service, root, primary, target, false)
}
fn inspected_target(
    service: &RepositoryService,
    root: &Path,
    primary: &str,
    target: &SynchronizationTarget,
) -> Result<git2::Repository, SynchronizationError> {
    checked_target(service, root, primary, target, true)
}
/// A context is validated from its worktree's files with `filesystem`, and
/// otherwise from its committed tree, which `service` remembers it accepted.
fn checked_target(
    service: &RepositoryService,
    root: &Path,
    primary: &str,
    target: &SynchronizationTarget,
    filesystem: bool,
) -> Result<git2::Repository, SynchronizationError> {
    let linked = materialized_target(root, primary, target)?;
    if let SynchronizationTarget::Context { kind, item_id } = target {
        let repository =
            git2::Repository::open(root).map_err(|_| SynchronizationError::RecoveryRequired)?;
        let context = ItemContext {
            root: root.to_owned(),
            kind: *kind,
            item_id: item_id.clone(),
            branch: format!("manyhands/{}/{}", authoring_kind_segment(kind), item_id),
            worktree: root.join(".manyhands/worktrees").join(item_id.to_string()),
        };
        let operation = RepositoryOperation::RepositorySnapshot;
        if filesystem {
            validate_context_worktree(&repository, &context, true, operation).map_err(|error| {
                // A worktree beyond the traversal's bound is not an item that
                // is not materialized: the bound's own error is answered, as
                // `invalid_path`, instead of `item_not_found`.
                match traversal_limit_error_at(error, root) {
                    Some(error) => SynchronizationError::Repository(error),
                    None => SynchronizationError::TargetNotMaterialized,
                }
            })?;
        } else {
            validate_context_worktree_identity(&repository, &context, operation)
                .and_then(|()| service.validate_context_tree(&linked, &context, operation))
                .map_err(|_| SynchronizationError::TargetNotMaterialized)?;
        }
    }
    require_clean_target(&linked, target)?;
    Ok(linked)
}

/// The error of the inspection a synchronization makes when it is taken up
/// again, as it is answered. After a local checkpoint the inspection's
/// failure is `RecoveryRequired`, since the target may have been changed
/// under the operation. An `InvalidPath` (a worktree beyond the traversal's
/// bound) fails the same way on every resume, whatever the operation did:
/// it is answered as itself, which names what to fix, and the same request
/// goes on once it is fixed.
fn resumed_inspection_error(
    checkpoint: Option<Checkpoint>,
    error: SynchronizationError,
) -> SynchronizationError {
    let after_local_work = matches!(
        checkpoint,
        Some(
            Checkpoint::LocalPrepared
                | Checkpoint::LocalFastForwarded
                | Checkpoint::PushPrepared
                | Checkpoint::PushReturned
                | Checkpoint::PushVerified
        )
    );
    let repeats = matches!(
        &error,
        SynchronizationError::Repository(inner) if inner.kind == RepositoryErrorKind::InvalidPath
    );
    if after_local_work && !repeats {
        SynchronizationError::RecoveryRequired
    } else {
        error
    }
}

/// Identity validation is also needed before inspecting an owned unfinished
/// merge. It deliberately makes no claim about cleanliness or effect proof.
pub(in super::super) fn materialized_target(
    root: &Path,
    primary: &str,
    target: &SynchronizationTarget,
) -> Result<git2::Repository, SynchronizationError> {
    let repository =
        git2::Repository::open(root).map_err(|_| SynchronizationError::RecoveryRequired)?;
    let (path, branch) = match target {
        SynchronizationTarget::Primary => (root.to_owned(), primary.to_owned()),
        SynchronizationTarget::Context { kind, item_id } => {
            let context = ItemContext {
                root: root.to_owned(),
                kind: *kind,
                item_id: item_id.clone(),
                branch: format!("manyhands/{}/{}", authoring_kind_segment(kind), item_id),
                worktree: root.join(".manyhands/worktrees").join(item_id.to_string()),
            };
            validate_existing_authoring_worktree_path(
                &context,
                RepositoryOperation::RepositorySnapshot,
            )
            .map_err(|_| SynchronizationError::TargetNotMaterialized)?;
            let registered = repository
                .find_worktree(&item_id.to_string())
                .map_err(|_| SynchronizationError::TargetNotMaterialized)?;
            if !path_identity::is_at(registered.path(), &context.worktree).unwrap_or(false) {
                return Err(SynchronizationError::TargetNotMaterialized);
            }
            (context.worktree, context.branch)
        }
    };
    if repository.is_worktree() {
        return Err(SynchronizationError::TargetNotMaterialized);
    }
    if matches!(target, SynchronizationTarget::Primary)
        && repository
            .find_reference(&format!("refs/heads/{primary}"))
            .is_err()
    {
        return Err(SynchronizationError::PrimaryMissing);
    }
    let linked =
        git2::Repository::open(path).map_err(|_| SynchronizationError::TargetNotMaterialized)?;
    if linked
        .find_reference("HEAD")
        .ok()
        .and_then(|r| r.symbolic_target().map(str::to_owned))
        != Some(format!("refs/heads/{branch}"))
    {
        return Err(SynchronizationError::TargetNotMaterialized);
    }
    Ok(linked)
}

pub(in super::super) fn require_clean_target(
    linked: &git2::Repository,
    target: &SynchronizationTarget,
) -> Result<(), SynchronizationError> {
    require_clean_target_with(linked, target, false)
}

/// The state files a clean target holds none of, in its own Git directory
/// or the common one: a merge's, a rebase's and a cherry-pick's.
pub(super) const CLEAN_TARGET_FOREIGN_STATE: [&str; 7] = [
    "MERGE_HEAD",
    "MERGE_MSG",
    "MERGE_MODE",
    "REBASE_HEAD",
    "CHERRY_PICK_HEAD",
    "rebase-apply",
    "rebase-merge",
];

/// `own_merge_metadata` is passed only after the caller proved that every
/// remaining MERGE_HEAD/MERGE_MSG/MERGE_MODE member of this target's own gitdir
/// equals the digests this operation recorded for its own conflicted merge.
/// Every other state file, and the same names in a shared common directory,
/// stay foreign.
fn require_clean_target_with(
    linked: &git2::Repository,
    target: &SynchronizationTarget,
    own_merge_metadata: bool,
) -> Result<(), SynchronizationError> {
    require_clean_target_state(linked, target, own_merge_metadata)?;
    // A clean index/worktree must actually describe the checked-out commit.
    let commit = linked
        .head()
        .and_then(|h| h.peel_to_commit())
        .map_err(|_| SynchronizationError::RecoveryRequired)?;
    let tree = linked
        .index()
        .and_then(|mut i| i.write_tree())
        .map_err(|_| SynchronizationError::RecoveryRequired)?;
    if tree != commit.tree_id() {
        return Err(SynchronizationError::RecoveryRequired);
    }
    drop(commit);
    Ok(())
}

/// Every check of `require_clean_target_with` that writes nothing: no
/// foreign state file, a clean repository state (or this operation's own
/// merge, with `own_merge_metadata`), no conflict, and no change or
/// untracked file. It is not yet proved that the index describes HEAD's
/// tree.
///
/// A target found not clean is `WorktreeConflicted` or `WorktreeNotClean`;
/// one Git could not read is `RecoveryRequired`. The conflict read judges an
/// outside repair with it, as a restart does.
pub(super) fn require_clean_target_state(
    linked: &git2::Repository,
    target: &SynchronizationTarget,
    own_merge_metadata: bool,
) -> Result<(), SynchronizationError> {
    // A new synchronization must never adopt a foreign merge, rebase, or
    // cherry-pick merely because libgit2's state cache or index looks clean.
    let foreign_state = CLEAN_TARGET_FOREIGN_STATE.iter().any(|name| {
        [linked.path(), linked.commondir()].into_iter().any(|root| {
            if own_merge_metadata
                && root == linked.path()
                && RESOLUTION_MERGE_MEMBERS.contains(name)
            {
                return false;
            }
            !matches!(
                std::fs::symlink_metadata(root.join(name)),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound
            )
        })
    });
    if foreign_state
        || !(linked.state() == git2::RepositoryState::Clean
            || (own_merge_metadata && linked.state() == git2::RepositoryState::Merge))
        || linked
            .index()
            .map_err(|_| SynchronizationError::RecoveryRequired)?
            .has_conflicts()
    {
        return Err(SynchronizationError::WorktreeConflicted {
            target: target.clone(),
        });
    }
    let mut options = git2::StatusOptions::new();
    options.include_untracked(true).recurse_untracked_dirs(true);
    let statuses = linked
        .statuses(Some(&mut options))
        .map_err(|_| SynchronizationError::RecoveryRequired)?;
    if !statuses.is_empty() {
        return Err(SynchronizationError::WorktreeNotClean {
            target: target.clone(),
        });
    }
    Ok(())
}
pub(super) fn local_oid(repository: &git2::Repository) -> Result<git2::Oid, SynchronizationError> {
    repository
        .head()
        .and_then(|h| h.peel_to_commit())
        .map(|c| c.id())
        .map_err(|_| SynchronizationError::RecoveryRequired)
}
fn advertised_oid(
    advertised: &[(String, git2::Oid)],
    name: &str,
) -> Result<Option<git2::Oid>, SynchronizationError> {
    let mut found = advertised.iter().filter(|(n, _)| n == name);
    let oid = found.next().map(|(_, oid)| *oid);
    if found.next().is_some() {
        return Err(SynchronizationError::ExternalChange);
    }
    Ok(oid)
}
fn target_ref(plan: &RemoteRefPlan, target: &SynchronizationTarget) -> RemoteRefTarget {
    match target {
        SynchronizationTarget::Primary => plan.primary().clone(),
        SynchronizationTarget::Context { kind, item_id } => plan.context(*kind, item_id),
    }
}
pub(in super::super) use prepare::{MergePreparation, PreparedMerge};

pub(in super::super) use validate::CanonicalTreeSnapshot;

fn stage_name(stage: merge::IntegrationStage) -> SynchronizationStage {
    match stage {
        merge::IntegrationStage::Context => SynchronizationStage::Context,
        merge::IntegrationStage::Primary => SynchronizationStage::Primary,
    }
}

fn index_digest(tree: git2::Oid) -> [u8; 32] {
    *blake3::hash(tree.as_bytes()).as_bytes()
}

/// Merge preparation is deliberately done through a separately opened handle
/// with a high-priority memory ODB, so preparation never writes the repository.
/// The result holds the stage-0 entries; only the bytes of objects the merge
/// itself created are retained, to be imported and verified while applying.
pub(in super::super) fn prepare_clean_merge(
    path: &Path,
    local: git2::Oid,
    incoming: git2::Oid,
) -> Result<MergePreparation, SynchronizationError> {
    prepare::prepare_clean_merge(path, local, incoming).map_err(Into::into)
}

/// `prepare_clean_merge` on a caller's handle that already has a
/// high-priority memory ODB, so `incoming` may itself live only in memory
/// (the closure preview's unreferenced checkpoint). `path` opens the stored
/// repository that tells stored objects from generated ones.
pub(in super::super) fn prepare_clean_merge_in(
    worker: &git2::Repository,
    path: &Path,
    local: git2::Oid,
    incoming: git2::Oid,
) -> Result<MergePreparation, SynchronizationError> {
    prepare::prepare_clean_merge_in(worker, path, local, incoming).map_err(Into::into)
}

/// A ticket context's merge, given the primary it fetched (R-30, Part G):
/// `prepared` is `prepare_clean_merge`'s answer for `local` and `incoming`.
/// Only a ticket context's has any effect; any other target's is as it is.
fn keep_primary_closure(
    path: &Path,
    target: &SynchronizationTarget,
    stage: merge::IntegrationStage,
    local: git2::Oid,
    incoming: git2::Oid,
    primary: git2::Oid,
    prepared: MergePreparation,
) -> Result<MergePreparation, SynchronizationError> {
    let SynchronizationTarget::Context {
        kind: AuthoringKind::Ticket,
        item_id,
    } = target
    else {
        return Ok(prepared);
    };
    prepare::keep_primary_closure(
        path,
        &crate::repository::closure::observe::ticket_path(item_id),
        local,
        incoming,
        primary,
        stage == merge::IntegrationStage::Context,
        prepared,
    )
    .map_err(Into::into)
}

/// Import the objects the merge created and write its tree. An entry that was
/// already stored is not rewritten; writing the tree fails if it has vanished.
pub(in super::super) fn import_prepared_tree(
    repository: &git2::Repository,
    prepared: &PreparedMerge,
) -> Result<git2::Oid, SynchronizationError> {
    prepare::import_prepared_tree(repository, prepared).map_err(Into::into)
}

/// Descriptor-observed bytes and filesystem identity of a regular index artifact.
#[cfg(any(unix, windows))]
use artifacts::IndexFileImage;

#[cfg(unix)]
fn index_file_image_at(
    parent: &std::fs::File,
    name: &CString,
) -> Result<(std::fs::File, IndexFileImage), SynchronizationError> {
    artifacts::index_file_image_at(parent, name).map_err(Into::into)
}

#[cfg(any(unix, windows))]
fn index_image_is_exact(observed: &IndexFileImage, expected: &IndexFileImage) -> bool {
    observed.device == expected.device
        && observed.inode == expected.inode
        && observed.bytes == expected.bytes
}

#[cfg(any(unix, windows))]
fn index_entries_match(left: &git2::Index, right: &git2::Index) -> bool {
    left.len() == right.len()
        && left.iter().zip(right.iter()).all(|(left, right)| {
            left.id == right.id && left.mode == right.mode && left.path == right.path
        })
}

#[cfg(any(unix, windows))]
fn approved_index_extensions(raw: &[u8]) -> Result<(), SynchronizationError> {
    const HEADER_LEN: usize = 12;
    const ENTRY_PREFIX_LEN: usize = 62;
    const CHECKSUM_LEN: usize = 20;
    if raw.len() < HEADER_LEN + CHECKSUM_LEN
        || &raw[..4] != b"DIRC"
        || u32::from_be_bytes(raw[4..8].try_into().expect("fixed index header")) != 2
    {
        return Err(SynchronizationError::ExternalChange);
    }
    let checksum_start = raw.len() - CHECKSUM_LEN;
    let entries = u32::from_be_bytes(raw[8..12].try_into().expect("fixed index header"));
    let mut offset = HEADER_LEN;
    for _ in 0..entries {
        let entry_start = offset;
        if offset + ENTRY_PREFIX_LEN > checksum_start {
            return Err(SynchronizationError::ExternalChange);
        }
        let flags = u16::from_be_bytes(
            raw[offset + 60..offset + ENTRY_PREFIX_LEN]
                .try_into()
                .expect("fixed index entry flags"),
        );
        offset += ENTRY_PREFIX_LEN;
        if flags & 0x4000 != 0 {
            if offset + 2 > checksum_start {
                return Err(SynchronizationError::ExternalChange);
            }
            offset += 2;
        }
        let Some(nul) = raw[offset..checksum_start]
            .iter()
            .position(|byte| *byte == 0)
        else {
            return Err(SynchronizationError::ExternalChange);
        };
        offset += nul + 1;
        offset = entry_start + (offset - entry_start).next_multiple_of(8);
        if offset > checksum_start {
            return Err(SynchronizationError::ExternalChange);
        }
    }
    while offset < checksum_start {
        if offset + 8 > checksum_start {
            return Err(SynchronizationError::ExternalChange);
        }
        let signature = &raw[offset..offset + 4];
        let length = u32::from_be_bytes(
            raw[offset + 4..offset + 8]
                .try_into()
                .expect("fixed index extension length"),
        ) as usize;
        offset += 8;
        let Some(end) = offset.checked_add(length) else {
            return Err(SynchronizationError::ExternalChange);
        };
        if end > checksum_start {
            return Err(SynchronizationError::ExternalChange);
        }
        // Git's lowercase signatures are required extensions, while uppercase
        // signatures are optional. Locked libgit2 preserves REUC/NAME semantics;
        // these advisory caches may be normalized or dropped. All other formats
        // remain fail-closed before canonical writes.
        let permitted = matches!(
            signature,
            b"REUC" | b"NAME" | b"TREE" | b"UNTR" | b"FSMN" | b"EOIE" | b"IEOT"
        );
        if !permitted {
            return Err(SynchronizationError::ExternalChange);
        }
        offset = end;
    }
    Ok(())
}

#[cfg(unix)]
fn index_leaf_present(
    parent: &std::fs::File,
    name: &CString,
) -> Result<bool, SynchronizationError> {
    artifacts::index_leaf_present(parent, name).map_err(Into::into)
}

#[cfg(unix)]
fn index_from_private_path(
    file: &std::fs::File,
    path: &Path,
) -> Result<git2::Index, SynchronizationError> {
    let parent_path = path.parent().ok_or(SynchronizationError::ExternalChange)?;
    let parent = native_resolution::open_directory(parent_path)
        .map_err(|_| SynchronizationError::ExternalChange)?;
    let name = CString::new(
        path.file_name()
            .ok_or(SynchronizationError::ExternalChange)?
            .as_bytes(),
    )
    .map_err(|_| SynchronizationError::ExternalChange)?;
    let stamp = ref_log_stamp(file)?;
    let (current, _) = index_file_image_at(&parent, &name)?;
    if ref_log_stamp(&current)? != stamp {
        return Err(SynchronizationError::ExternalChange);
    }
    // Stock libgit2 requires a pathname. Cooperative private namespace plus
    // descriptor pre/post proof works on macOS too; no /proc filesystem required.
    let index = git2::Index::open(path).map_err(|_| SynchronizationError::ExternalChange)?;
    let (current, _) = index_file_image_at(&parent, &name)?;
    if ref_log_stamp(file)? != stamp
        || ref_log_stamp(&current)? != stamp
        || !native_resolution::directory_matches(parent_path, &parent)
            .map_err(|_| SynchronizationError::ExternalChange)?
    {
        return Err(SynchronizationError::ExternalChange);
    }
    Ok(index)
}

#[cfg(unix)]
fn fixed_index_name(name: &str) -> CString {
    CString::new(name).expect("fixed artifact role")
}

#[cfg(unix)]
fn open_index_directory(
    parent: &std::fs::File,
    name: &CString,
) -> Result<std::fs::File, SynchronizationError> {
    native_resolution::open_directory_at(parent, name)
        .map_err(|_| SynchronizationError::ExternalChange)
}

#[cfg(unix)]
fn write_private_index_file(
    parent: &std::fs::File,
    name: &str,
    bytes: &[u8],
) -> Result<(), SynchronizationError> {
    let name = fixed_index_name(name);
    let fd = unsafe {
        libc::openat(
            parent.as_raw_fd(),
            name.as_ptr(),
            libc::O_WRONLY | libc::O_CREAT | libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK,
            0o600,
        )
    };
    if fd < 0 {
        return Err(SynchronizationError::ExternalChange);
    }
    let mut file = unsafe { std::fs::File::from_raw_fd(fd) };
    let metadata = file
        .metadata()
        .map_err(|_| SynchronizationError::ExternalChange)?;
    if !metadata.is_file() || metadata.mode() & 0o111 != 0 {
        return Err(SynchronizationError::ExternalChange);
    }
    file.set_len(0)
        .and_then(|()| file.write_all(bytes))
        .and_then(|()| file.sync_all())
        .map_err(|_| SynchronizationError::ExternalChange)
}

#[cfg(unix)]
fn backend_lock_present_at(
    parent: &std::fs::File,
    relative: &Path,
) -> Result<bool, SynchronizationError> {
    let mut components = relative.components().peekable();
    let mut directory = parent
        .try_clone()
        .map_err(|_| SynchronizationError::RecoveryRequired)?;
    while let Some(component) = components.next() {
        let std::path::Component::Normal(name) = component else {
            return Err(SynchronizationError::RecoveryRequired);
        };
        let name =
            CString::new(name.as_bytes()).map_err(|_| SynchronizationError::RecoveryRequired)?;
        if components.peek().is_none() {
            return index_leaf_present(&directory, &name)
                .map_err(|_| SynchronizationError::RecoveryRequired);
        }
        if !index_leaf_present(&directory, &name)
            .map_err(|_| SynchronizationError::RecoveryRequired)?
        {
            return Ok(false);
        }
        directory = open_index_directory(&directory, &name)
            .map_err(|_| SynchronizationError::RecoveryRequired)?;
    }
    Err(SynchronizationError::RecoveryRequired)
}

/// Relevant files-backend lock roles have no application-created durable
/// provenance. In particular, a loose-ref lock may guard partial reflog appends.
#[cfg(unix)]
fn refuse_ambiguous_resolution_backend_locks(
    repository: &git2::Repository,
) -> Result<(), SynchronizationError> {
    let branch = repository
        .head()
        .map_err(|_| SynchronizationError::RecoveryRequired)?
        .name()
        .ok_or(SynchronizationError::RecoveryRequired)?
        .to_owned();
    if !branch.starts_with("refs/heads/") {
        return Err(SynchronizationError::RecoveryRequired);
    }
    for (root, roles) in [
        (
            repository.path(),
            vec![PathBuf::from("HEAD.lock"), PathBuf::from("logs/HEAD.lock")],
        ),
        (
            repository.commondir(),
            vec![
                PathBuf::from("packed-refs.lock"),
                PathBuf::from(format!("{branch}.lock")),
                PathBuf::from(format!("logs/{branch}.lock")),
            ],
        ),
    ] {
        let parent = open_ref_log_root(root)?;
        for role in roles {
            if backend_lock_present_at(&parent, &role)? {
                return Err(SynchronizationError::RecoveryRequired);
            }
        }
    }
    Ok(())
}

#[cfg(any(unix, windows))]
const RESOLUTION_REF_MESSAGE: &str = "manyhands resolution";

#[cfg(unix)]
fn open_ref_log_root(path: &Path) -> Result<std::fs::File, SynchronizationError> {
    native_resolution::open_directory(path).map_err(|_| SynchronizationError::RecoveryRequired)
}

#[cfg(unix)]
fn ref_root_identity(path: &Path) -> Result<[u64; 2], SynchronizationError> {
    let meta = open_ref_log_root(path)?
        .metadata()
        .map_err(|_| SynchronizationError::RecoveryRequired)?;
    Ok([meta.dev(), meta.ino()])
}

#[cfg(unix)]
fn open_ref_log_file(
    root: &Path,
    role: &Path,
) -> Result<Option<std::fs::File>, SynchronizationError> {
    let mut parent = open_ref_log_root(root)?;
    let mut components = role.components().peekable();
    while let Some(component) = components.next() {
        let std::path::Component::Normal(name) = component else {
            return Err(SynchronizationError::RecoveryRequired);
        };
        let name =
            CString::new(name.as_bytes()).map_err(|_| SynchronizationError::RecoveryRequired)?;
        if !index_leaf_present(&parent, &name)
            .map_err(|_| SynchronizationError::RecoveryRequired)?
        {
            return Ok(None);
        }
        if components.peek().is_some() {
            parent = open_index_directory(&parent, &name)
                .map_err(|_| SynchronizationError::RecoveryRequired)?;
        } else {
            // NONBLOCK prevents FIFO/device reads from hanging before fstat refusal.
            let fd = unsafe {
                libc::openat(
                    parent.as_raw_fd(),
                    name.as_ptr(),
                    libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK,
                )
            };
            if fd < 0 {
                return Err(SynchronizationError::RecoveryRequired);
            }
            let file = unsafe { std::fs::File::from_raw_fd(fd) };
            ref_log_stamp(&file)?;
            return Ok(Some(file));
        }
    }
    Err(SynchronizationError::RecoveryRequired)
}

#[cfg(any(unix, windows))]
type RefLogStamp = (u64, u64, u64, u32, i64, i64, i64, i64);

/// Ordinary file and containing-directory barriers for a fixed Git role. An
/// absent loose object may already live in a pack/alternate; that backend's
/// storage ordering remains governed by its existing fsync policy. No config
/// or global libgit2 option is changed, and no exhaustive power-loss guarantee
/// (including macOS full device-cache flush) is inferred from these barriers.
#[cfg(unix)]
fn sync_git_role(root: &Path, role: &Path) -> Result<(), SynchronizationError> {
    if let Some(file) = open_ref_log_file(root, role)? {
        file.sync_all()
            .map_err(|_| SynchronizationError::RecoveryRequired)?;
    }
    let mut directories = vec![open_ref_log_root(root)?];
    let parent = role
        .parent()
        .ok_or(SynchronizationError::RecoveryRequired)?;
    for component in parent.components() {
        let std::path::Component::Normal(name) = component else {
            return Err(SynchronizationError::RecoveryRequired);
        };
        let name =
            CString::new(name.as_bytes()).map_err(|_| SynchronizationError::RecoveryRequired)?;
        let directory = directories
            .last()
            .ok_or(SynchronizationError::RecoveryRequired)?;
        if !index_leaf_present(directory, &name)? {
            break;
        }
        directories.push(open_index_directory(directory, &name)?);
    }
    for directory in directories.iter().rev() {
        directory
            .sync_all()
            .map_err(|_| SynchronizationError::RecoveryRequired)?;
    }
    Ok(())
}

#[cfg(any(unix, windows))]
fn sync_resolution_candidate(
    repository: &git2::Repository,
    candidate: git2::Oid,
    resolutions: &[(merge::ConflictPathToken, merge::RedactedConflictBytes)],
) -> Result<(), SynchronizationError> {
    let commit = repository
        .find_commit(candidate)
        .map_err(|_| SynchronizationError::RecoveryRequired)?;
    let tree = commit
        .tree()
        .map_err(|_| SynchronizationError::RecoveryRequired)?;
    let mut objects = std::collections::BTreeSet::from([candidate, tree.id()]);
    // Tree serialization can create nested tree objects, not just the root.
    tree.walk(git2::TreeWalkMode::PostOrder, |_, entry| {
        if entry.kind() == Some(git2::ObjectType::Tree) {
            objects.insert(entry.id());
        }
        git2::TreeWalkResult::Ok
    })
    .map_err(|_| SynchronizationError::RecoveryRequired)?;
    for (token, _) in resolutions {
        let path =
            std::str::from_utf8(&token.path).map_err(|_| SynchronizationError::RecoveryRequired)?;
        objects.insert(
            tree.get_path(Path::new(path))
                .map_err(|_| SynchronizationError::RecoveryRequired)?
                .id(),
        );
    }
    for oid in objects {
        let oid = oid.to_string();
        sync_git_role(
            repository.commondir(),
            Path::new(&format!("objects/{}/{}", &oid[..2], &oid[2..])),
        )?;
    }
    Ok(())
}

#[cfg(unix)]
fn ref_log_stamp(file: &std::fs::File) -> Result<RefLogStamp, SynchronizationError> {
    let meta = file
        .metadata()
        .map_err(|_| SynchronizationError::RecoveryRequired)?;
    if !meta.is_file() || meta.mode() & 0o111 != 0 {
        return Err(SynchronizationError::RecoveryRequired);
    }
    Ok((
        meta.dev(),
        meta.ino(),
        meta.len(),
        meta.mode(),
        meta.mtime(),
        meta.mtime_nsec(),
        meta.ctime(),
        meta.ctime_nsec(),
    ))
}

#[cfg(any(unix, windows))]
#[derive(Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct RefLogImage {
    present: bool,
    length: u64,
    digest: [u8; 32],
    // Consistent observation, NOT live lock ownership or required operator inode.
    identity: Option<[u64; 2]>,
}

#[cfg(any(unix, windows))]
impl RefLogImage {
    fn same_image(&self, other: &Self) -> bool {
        self.present == other.present && self.length == other.length && self.digest == other.digest
    }
}

#[cfg(any(unix, windows))]
struct RefLogObservation {
    #[cfg(windows)]
    namespace: native_resolution::Directory,
    file: Option<std::fs::File>,
    stamp: Option<RefLogStamp>,
    hash: blake3::Hasher,
    image: RefLogImage,
}

#[cfg(any(unix, windows))]
impl RefLogObservation {
    fn read(root: &Path, role: &Path) -> Result<Self, SynchronizationError> {
        #[cfg(windows)]
        let namespace = windows_resolution::observation_namespace(root, role)?;
        let mut file = open_ref_log_file(root, role)?;
        let stamp = file.as_ref().map(ref_log_stamp).transpose()?;
        let mut hash = blake3::Hasher::new();
        if let Some(file) = &mut file {
            let mut buffer = [0; 65536];
            loop {
                let length = file
                    .read(&mut buffer)
                    .map_err(|_| SynchronizationError::RecoveryRequired)?;
                if length == 0 {
                    break;
                }
                hash.update(&buffer[..length]);
            }
            if Some(ref_log_stamp(file)?) != stamp {
                return Err(SynchronizationError::RecoveryRequired);
            }
        }
        let image = RefLogImage {
            present: file.is_some(),
            length: stamp.map_or(0, |s| s.2),
            digest: *hash.finalize().as_bytes(),
            identity: stamp.map(|s| [s.0, s.1]),
        };
        Ok(Self {
            #[cfg(windows)]
            namespace,
            file,
            stamp,
            hash,
            image,
        })
    }
    fn revalidate(&self, root: &Path, role: &Path) -> Result<(), SynchronizationError> {
        #[cfg(windows)]
        self.namespace
            .revalidate()
            .map_err(|_| SynchronizationError::RecoveryRequired)?;
        let current = open_ref_log_file(root, role)?;
        if current.as_ref().map(ref_log_stamp).transpose()? != self.stamp
            || self.file.as_ref().map(ref_log_stamp).transpose()? != self.stamp
        {
            return Err(SynchronizationError::RecoveryRequired);
        }
        Ok(())
    }
    fn intended(&self, entry: Option<&[u8]>) -> RefLogImage {
        let mut image = self.image.clone();
        if let Some(entry) = entry {
            let mut hash = self.hash.clone();
            hash.update(entry);
            image.present = true;
            image.length += entry.len() as u64;
            image.digest = *hash.finalize().as_bytes();
        }
        image
    }
}

#[cfg(any(unix, windows))]
fn resolution_log_policy(repository: &git2::Repository) -> Result<u8, SynchronizationError> {
    let config = repository
        .config()
        .map_err(|_| SynchronizationError::RecoveryRequired)?;
    // Files backend only. Unknown policy is rejected, not defaulted to logging.
    match config.get_string("extensions.refstorage") {
        Err(error) if error.code() == git2::ErrorCode::NotFound => {}
        Ok(value) if value == "files" => {}
        _ => return Err(SynchronizationError::RecoveryRequired),
    }
    match config.get_string("core.logallrefupdates") {
        Err(error) if error.code() == git2::ErrorCode::NotFound && !repository.is_bare() => Ok(1),
        Ok(value) if value == "always" => Ok(3),
        Ok(_) => match config.get_bool("core.logallrefupdates") {
            Ok(false) => Ok(0),
            Ok(true) => Ok(2),
            _ => Err(SynchronizationError::RecoveryRequired),
        },
        _ => Err(SynchronizationError::RecoveryRequired),
    }
}

#[cfg(any(unix, windows))]
struct RefLogSnapshot {
    branch: String,
    policy: u8,
    roots: [[u64; 2]; 2],
    logs: [RefLogObservation; 2], // fixed roles: common branch, target-worktree HEAD
}

#[cfg(any(unix, windows))]
impl RefLogSnapshot {
    fn storage_barrier(&self, repository: &git2::Repository) -> Result<(), SynchronizationError> {
        self.revalidate(repository)?;
        for (root, role) in [
            (repository.commondir(), PathBuf::from(&self.branch)),
            (repository.commondir(), PathBuf::from("packed-refs")),
            (repository.path(), PathBuf::from("HEAD")),
            (
                repository.commondir(),
                PathBuf::from(format!("logs/{}", self.branch)),
            ),
            (repository.path(), PathBuf::from("logs/HEAD")),
        ] {
            sync_git_role(root, &role)?;
        }
        self.revalidate(repository)
    }

    fn read(repository: &git2::Repository) -> Result<Self, SynchronizationError> {
        let head = repository
            .find_reference("HEAD")
            .map_err(|_| SynchronizationError::RecoveryRequired)?;
        let branch = head
            .symbolic_target()
            .ok_or(SynchronizationError::RecoveryRequired)?
            .to_owned();
        if !branch.starts_with("refs/heads/")
            || !git2::Reference::is_valid_name(&branch)
            || branch.as_bytes().iter().any(|c| c.is_ascii_control())
        {
            return Err(SynchronizationError::RecoveryRequired);
        }
        if repository
            .find_reference(&branch)
            .ok()
            .and_then(|reference| reference.target())
            .is_none()
        {
            return Err(SynchronizationError::RecoveryRequired);
        }
        for (root, role) in [
            (repository.commondir(), Path::new(branch.as_str())),
            (repository.commondir(), Path::new("packed-refs")),
            (repository.path(), Path::new("HEAD")),
        ] {
            open_ref_log_file(root, role)?;
        }
        let policy = resolution_log_policy(repository)?;
        refuse_ambiguous_resolution_backend_locks(repository)?;
        let roots = [repository.commondir(), repository.path()]
            .map(ref_root_identity)
            .into_iter()
            .collect::<Result<Vec<_>, SynchronizationError>>()?
            .try_into()
            .map_err(|_| SynchronizationError::RecoveryRequired)?;
        let logs = [
            RefLogObservation::read(repository.commondir(), Path::new(&format!("logs/{branch}")))?,
            RefLogObservation::read(repository.path(), Path::new("logs/HEAD"))?,
        ];
        Ok(Self {
            branch,
            policy,
            roots,
            logs,
        })
    }
    fn revalidate(&self, repository: &git2::Repository) -> Result<(), SynchronizationError> {
        if repository
            .find_reference("HEAD")
            .ok()
            .and_then(|head| head.symbolic_target().map(str::to_owned))
            .as_deref()
            != Some(&self.branch)
            || resolution_log_policy(repository)? != self.policy
            || repository
                .find_reference(&self.branch)
                .ok()
                .and_then(|reference| reference.target())
                .is_none()
        {
            return Err(SynchronizationError::RecoveryRequired);
        }
        for (root, role) in [
            (repository.commondir(), Path::new(self.branch.as_str())),
            (repository.commondir(), Path::new("packed-refs")),
            (repository.path(), Path::new("HEAD")),
        ] {
            open_ref_log_file(root, role)?;
        }
        for (index, root) in [repository.commondir(), repository.path()]
            .iter()
            .enumerate()
        {
            if ref_root_identity(root)? != self.roots[index] {
                return Err(SynchronizationError::RecoveryRequired);
            }
        }
        self.logs[0].revalidate(
            repository.commondir(),
            Path::new(&format!("logs/{}", self.branch)),
        )?;
        self.logs[1].revalidate(repository.path(), Path::new("logs/HEAD"))
    }
    fn matches(&self, images: &[RefLogImage; 2]) -> bool {
        self.logs
            .iter()
            .zip(images)
            .all(|(log, image)| log.image.same_image(image))
    }

    // Caller holds the reacquired common-Git lease. A refreshed snapshot must
    // authenticate the frozen target, not merely its own current branch/images.
    fn validate_final_proof(
        &self,
        repository: &git2::Repository,
        proof: &RefLogManifest,
        candidate: git2::Oid,
    ) -> Result<(), SynchronizationError> {
        self.revalidate(repository)?;
        if !self.matches(
            proof
                .intended
                .as_ref()
                .ok_or(SynchronizationError::RecoveryRequired)?,
        ) || self.policy != proof.policy
            || self.roots != proof.roots
            || *blake3::hash(self.branch.as_bytes()).as_bytes() != proof.branch_digest
            || repository
                .refname_to_id("HEAD")
                .map_err(|_| SynchronizationError::RecoveryRequired)?
                != candidate
        {
            return Err(SynchronizationError::RecoveryRequired);
        }
        Ok(())
    }
}

/// The signer of the resolution's ref-log entry: the candidate's committer at
/// the fixed zero time the ref-log proof predicts byte for byte. Only the
/// commit object itself carries the attempt's recorded time.
#[cfg(any(unix, windows))]
fn resolution_ref_signature(
    commit: &git2::Commit<'_>,
) -> Result<git2::Signature<'static>, SynchronizationError> {
    let committer = commit.committer();
    git2::Signature::new(
        committer
            .name()
            .ok_or(SynchronizationError::RecoveryRequired)?,
        committer
            .email()
            .ok_or(SynchronizationError::RecoveryRequired)?,
        &git2::Time::new(0, 0),
    )
    .map_err(|_| SynchronizationError::RecoveryRequired)
}

#[cfg(any(unix, windows))]
fn resolution_signer_digest(
    signature: &git2::Signature<'_>,
) -> Result<[u8; 32], SynchronizationError> {
    let name = signature
        .name()
        .ok_or(SynchronizationError::RecoveryRequired)?;
    let email = signature
        .email()
        .ok_or(SynchronizationError::RecoveryRequired)?;
    if [name, email].iter().any(|s| {
        s.is_empty() || s.trim() != *s || s.chars().any(|c| c.is_control() || c == '<' || c == '>')
    }) || signature.when().seconds() != 0
        || signature.when().offset_minutes() != 0
    {
        return Err(SynchronizationError::RecoveryRequired);
    }
    let mut hash = blake3::Hasher::new();
    hash.update(b"manyhands-resolution-ref-signer-v1\0");
    preflight_bytes(&mut hash, name.as_bytes());
    preflight_bytes(&mut hash, email.as_bytes());
    hash.update(&0i64.to_be_bytes());
    hash.update(&0i32.to_be_bytes());
    Ok(*hash.finalize().as_bytes())
}

#[cfg(any(unix, windows))]
#[derive(Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct RefLogManifest {
    version: u8,
    operation: String,
    attempt: String,
    ordinal: u8,
    observation: [u8; 32],
    input: [u8; 32],
    old: [u8; 20],
    candidate: Option<[u8; 20]>,
    sentinel_identity: [u64; 2],
    sentinel_digest: [u8; 32],
    branch_digest: [u8; 32],
    roots: [[u64; 2]; 2],
    policy: u8,
    signer_digest: [u8; 32],
    message_digest: [u8; 32],
    baseline: [RefLogImage; 2],
    intended: Option<[RefLogImage; 2]>,
    baseline_manifest_digest: Option<[u8; 32]>,
}

#[cfg(any(unix, windows))]
#[derive(Clone, Copy)]
struct RefLogContext<'a> {
    service: &'a RepositoryService,
    root: &'a Path,
    owner: &'a RemoteReservation,
    request: &'a merge::ResolveSynchronizationRequest,
    input: [u8; 32],
}

#[cfg(unix)]
fn ref_manifest_image_at(
    parent: &std::fs::File,
    name: &CString,
) -> Result<IndexFileImage, SynchronizationError> {
    let fd = unsafe {
        libc::openat(
            parent.as_raw_fd(),
            name.as_ptr(),
            libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK,
        )
    };
    if fd < 0 {
        return Err(SynchronizationError::RecoveryRequired);
    }
    let mut file = unsafe { std::fs::File::from_raw_fd(fd) };
    let stamp = ref_log_stamp(&file)?;
    if stamp.2 > 16384 || stamp.3 & 0o777 != 0o600 {
        return Err(SynchronizationError::RecoveryRequired);
    }
    let mut bytes = Vec::new();
    (&mut file)
        .take(16385)
        .read_to_end(&mut bytes)
        .map_err(|_| SynchronizationError::RecoveryRequired)?;
    if ref_log_stamp(&file)? != stamp || bytes.len() as u64 != stamp.2 {
        return Err(SynchronizationError::RecoveryRequired);
    }
    Ok(IndexFileImage {
        bytes,
        device: stamp.0,
        inode: stamp.1,
    })
}

#[cfg(unix)]
impl ResolutionIndexLock {
    fn ref_manifest(
        &self,
        service: &RepositoryService,
        root: &Path,
        owner: &RemoteReservation,
        attempt: OperationId,
        role: &str,
    ) -> Result<Option<(RefLogManifest, state::ResolutionRefLogArtifact)>, SynchronizationError>
    {
        let artifact = state::with_transaction(service, root, |tx, id| {
            let record = state::read_operation(tx, id, owner.operation_id())?
                .ok_or_else(state::recovery_required)?;
            state::resolution_ref_log_artifact(tx, &record, attempt, role)
        })?;
        let Some(artifact) = artifact else {
            return Ok(None);
        };
        let name = format!("ref-log-{role}");
        let anchor_name = format!("{name}-anchor");
        let image = ref_manifest_image_at(&self.staging, &fixed_index_name(&name))?;
        let anchor = ref_manifest_image_at(&self.staging, &fixed_index_name(&anchor_name))?;
        if !index_image_is_exact(&image, &anchor)
            || image.device != artifact.device
            || image.inode != artifact.inode
            || *blake3::hash(&image.bytes).as_bytes() != artifact.digest
        {
            return Err(SynchronizationError::RecoveryRequired);
        }
        let manifest = serde_yaml::from_slice(&image.bytes)
            .map_err(|_| SynchronizationError::RecoveryRequired)?;
        Ok(Some((manifest, artifact)))
    }
    fn persist_ref_manifest(
        &self,
        service: &RepositoryService,
        root: &Path,
        owner: &RemoteReservation,
        attempt: OperationId,
        role: &str,
        manifest: &RefLogManifest,
    ) -> Result<(), SynchronizationError> {
        if let Some((existing, _)) = self.ref_manifest(service, root, owner, attempt, role)? {
            return if existing == *manifest {
                Ok(())
            } else {
                Err(SynchronizationError::RecoveryRequired)
            };
        }
        // Until provenance is journaled, only these fixed private preparation
        // roles are disposable under the approved cooperative staging convention.
        let name = format!("ref-log-{role}");
        let anchor = format!("{name}-anchor");
        for role in [&name, &anchor] {
            let role = fixed_index_name(role);
            if index_leaf_present(&self.staging, &role)? {
                ref_manifest_image_at(&self.staging, &role)?;
                if unsafe { libc::unlinkat(self.staging.as_raw_fd(), role.as_ptr(), 0) } != 0 {
                    return Err(SynchronizationError::RecoveryRequired);
                }
            }
        }
        let bytes = serde_yaml::to_string(manifest)
            .map_err(|_| SynchronizationError::RecoveryRequired)?
            .into_bytes();
        write_private_index_file(&self.staging, &name, &bytes)?;
        if unsafe {
            libc::linkat(
                self.staging.as_raw_fd(),
                fixed_index_name(&name).as_ptr(),
                self.staging.as_raw_fd(),
                fixed_index_name(&anchor).as_ptr(),
                0,
            )
        } != 0
        {
            return Err(SynchronizationError::RecoveryRequired);
        }
        self.staging
            .sync_all()
            .and_then(|()| self.parent.sync_all())
            .map_err(|_| SynchronizationError::RecoveryRequired)?;
        let (_, image) = index_file_image_at(&self.staging, &fixed_index_name(&name))?;
        service.prepare_synchronization_ref_log_artifact(
            root,
            owner,
            attempt,
            role,
            &state::ResolutionRefLogArtifact {
                device: image.device,
                inode: image.inode,
                digest: *blake3::hash(&bytes).as_bytes(),
            },
        )?;
        self.ref_manifest(service, root, owner, attempt, role)?
            .ok_or(SynchronizationError::RecoveryRequired)?;
        Ok(())
    }
}

#[cfg(any(unix, windows))]
impl ResolutionIndexLock {
    fn bind_ref_baseline(
        &self,
        context: RefLogContext<'_>,
        snapshot: &RefLogSnapshot,
        signature: &git2::Signature<'_>,
    ) -> Result<(), SynchronizationError> {
        let RefLogContext {
            service,
            root,
            owner,
            request,
            input,
        } = context;
        let manifest = RefLogManifest {
            version: 1,
            operation: owner.operation_id().to_string(),
            attempt: request.attempt_id.to_string(),
            ordinal: request.observation.ordinal,
            observation: request.observation.fingerprint,
            input,
            old: request
                .observation
                .head
                .as_bytes()
                .try_into()
                .map_err(|_| SynchronizationError::RecoveryRequired)?,
            candidate: None,
            sentinel_identity: [self.artifact.device, self.artifact.inode],
            sentinel_digest: self.artifact.sentinel_digest,
            branch_digest: *blake3::hash(snapshot.branch.as_bytes()).as_bytes(),
            roots: snapshot.roots,
            policy: snapshot.policy,
            signer_digest: resolution_signer_digest(signature)?,
            message_digest: *blake3::hash(RESOLUTION_REF_MESSAGE.as_bytes()).as_bytes(),
            baseline: snapshot.logs.each_ref().map(|log| log.image.clone()),
            intended: None,
            baseline_manifest_digest: None,
        };
        if let Some((existing, _)) =
            self.ref_manifest(service, root, owner, request.attempt_id, "baseline")?
        {
            let mut expected = manifest;
            expected.baseline = existing.baseline.clone(); // Restored images need not retain old inode.
            if existing != expected || !snapshot.matches(&existing.baseline) {
                return Err(SynchronizationError::RecoveryRequired);
            }
            return Ok(());
        }
        self.persist_ref_manifest(
            service,
            root,
            owner,
            request.attempt_id,
            "baseline",
            &manifest,
        )
    }
    fn bind_ref_transition(
        &self,
        context: RefLogContext<'_>,
        candidate: git2::Oid,
        snapshot: &RefLogSnapshot,
        signature: &git2::Signature<'_>,
    ) -> Result<RefLogManifest, SynchronizationError> {
        let RefLogContext {
            service,
            root,
            owner,
            request,
            input,
        } = context;
        let (baseline, provenance) = self
            .ref_manifest(service, root, owner, request.attempt_id, "baseline")?
            .ok_or(SynchronizationError::RecoveryRequired)?;
        if baseline.version != 1
            || baseline.operation != owner.operation_id().to_string()
            || baseline.attempt != request.attempt_id.to_string()
            || baseline.ordinal != request.observation.ordinal
            || baseline.observation != request.observation.fingerprint
            || baseline.input != input
            || baseline.old.as_slice() != request.observation.head.as_bytes()
            || baseline.candidate.is_some()
            || baseline.intended.is_some()
            || baseline.baseline_manifest_digest.is_some()
            || baseline.sentinel_identity != [self.artifact.device, self.artifact.inode]
            || baseline.sentinel_digest != self.artifact.sentinel_digest
            || baseline.branch_digest != *blake3::hash(snapshot.branch.as_bytes()).as_bytes()
            || baseline.roots != snapshot.roots
            || baseline.policy != snapshot.policy
            || baseline.signer_digest != resolution_signer_digest(signature)?
            || baseline.message_digest
                != *blake3::hash(RESOLUTION_REF_MESSAGE.as_bytes()).as_bytes()
        {
            return Err(SynchronizationError::RecoveryRequired);
        }
        if let Some((transition, _)) =
            self.ref_manifest(service, root, owner, request.attempt_id, "transition")?
        {
            let mut expected = baseline.clone();
            expected.candidate = Some(
                candidate
                    .as_bytes()
                    .try_into()
                    .map_err(|_| SynchronizationError::RecoveryRequired)?,
            );
            expected.intended = transition.intended.clone();
            expected.baseline_manifest_digest = Some(provenance.digest);
            if transition != expected || transition.intended.is_none() {
                return Err(SynchronizationError::RecoveryRequired);
            }
            return Ok(transition);
        }
        if self.artifact.ref_phase != "not_started" || !snapshot.matches(&baseline.baseline) {
            return Err(SynchronizationError::RecoveryRequired);
        }
        // EXPECTATION ONLY, never passed to any log writer. Locked source
        // serialize_reflog_entry and seven API characterization tests establish
        // this fixed-message, validated-identity, zero-time/UTC append format.
        let entry = format!(
            "{} {} {} <{}> 0 +0000\t{}\n",
            request.observation.head,
            candidate,
            signature
                .name()
                .ok_or(SynchronizationError::RecoveryRequired)?,
            signature
                .email()
                .ok_or(SynchronizationError::RecoveryRequired)?,
            RESOLUTION_REF_MESSAGE
        );
        let mut transition = baseline;
        transition.candidate = Some(
            candidate
                .as_bytes()
                .try_into()
                .map_err(|_| SynchronizationError::RecoveryRequired)?,
        );
        transition.intended = Some(
            snapshot
                .logs
                .each_ref()
                .map(|log| log.intended((snapshot.policy != 0).then_some(entry.as_bytes()))),
        );
        transition.baseline_manifest_digest = Some(provenance.digest);
        self.persist_ref_manifest(
            service,
            root,
            owner,
            request.attempt_id,
            "transition",
            &transition,
        )?;
        Ok(transition)
    }
}

#[cfg(any(unix, windows))]
fn apply_resolution_ref(
    repository: &git2::Repository,
    context: RefLogContext<'_>,
    candidate: git2::Oid,
    snapshot: &RefLogSnapshot,
    proof: &RefLogManifest,
) -> Result<(), SynchronizationError> {
    let RefLogContext {
        service,
        root,
        owner,
        request,
        ..
    } = context;
    refuse_ambiguous_resolution_backend_locks(repository)?;
    let mut transaction = repository
        .transaction()
        .map_err(|_| SynchronizationError::RecoveryRequired)?;
    transaction
        .lock_ref(&snapshot.branch)
        .map_err(|_| SynchronizationError::RecoveryRequired)?;
    #[cfg(test)]
    tests::process_death_boundary(root, "ref-locked");
    snapshot.revalidate(repository)?;
    if repository
        .refname_to_id(&snapshot.branch)
        .ok()
        .is_none_or(|oid| oid.as_bytes() != proof.old)
        || !snapshot.matches(&proof.baseline)
    {
        return Err(SynchronizationError::RecoveryRequired);
    }
    let commit = repository
        .find_commit(candidate)
        .map_err(|_| SynchronizationError::RecoveryRequired)?;
    let signature = resolution_ref_signature(&commit)?;
    if resolution_signer_digest(&signature)? != proof.signer_digest {
        return Err(SynchronizationError::RecoveryRequired);
    }
    let (progress, resolved) = state::with_transaction(service, root, |tx, id| {
        let record = state::read_operation(tx, id, owner.operation_id())?
            .ok_or_else(state::recovery_required)?;
        let resolved = match record.target.item() {
            Some((_, item_id)) => ContextKey::Item(item_id.clone()),
            None => ContextKey::Primary,
        };
        Ok((
            state::resolution_index_artifact(tx, &record, request.attempt_id)?
                .ok_or_else(state::recovery_required)?
                .ref_phase,
            resolved,
        ))
    })?;
    // Operator restoration can restore baseline after ref observation but before
    // checkpoint observation. Keep progress monotonic; actual-state proof, not
    // this marker, authorizes the native effect. The wrapper still fences owner.
    service.advance_synchronization_resolution_ref_effect(
        root,
        owner,
        request.attempt_id,
        if progress == "observed" {
            "observed"
        } else {
            "intent"
        },
    )?;
    #[cfg(test)]
    tests::process_death_boundary(root, "ref-intent");
    // The resolution's checkpoint is its synchronization's local update:
    // its context is marked before its branch moves, under the lease the
    // move holds, and again when the checkpoint is recorded applied.
    mark_updated_context(service, root, resolved)?;
    transaction
        .set_target(
            &snapshot.branch,
            candidate,
            Some(&signature),
            RESOLUTION_REF_MESSAGE,
        )
        .map_err(|_| SynchronizationError::RecoveryRequired)?;
    transaction
        .commit()
        .map_err(|_| SynchronizationError::RecoveryRequired)?;
    #[cfg(test)]
    tests::process_death_boundary(root, "ref-committed");
    Ok(())
}

/// Fixed journal order of the merge metadata an operation may own.
pub(super) const RESOLUTION_MERGE_MEMBERS: [&str; 3] = ["MERGE_HEAD", "MERGE_MSG", "MERGE_MODE"];

/// Operation-private hard-link anchor and durable immutable identity establish
/// ownership, not sentinel contents. Never exchanged with or installed as index.
#[cfg(not(windows))]
struct ResolutionIndexLock {
    #[cfg(unix)]
    parent: std::fs::File,
    #[cfg(unix)]
    staging: std::fs::File,
    #[cfg(unix)]
    parent_path: PathBuf,
    #[cfg(unix)]
    staging_path: PathBuf,
    #[cfg(unix)]
    baseline: IndexFileImage,
    #[cfg(unix)]
    sentinel: IndexFileImage,
    #[cfg(unix)]
    artifact: state::ResolutionIndexArtifact,
    #[cfg(all(test, unix))]
    workdir: PathBuf,
}

#[cfg(not(windows))]
impl ResolutionIndexLock {
    #[cfg(unix)]
    fn acquire(
        repository: &git2::Repository,
        service: &RepositoryService,
        root: &Path,
        owner: &RemoteReservation,
        attempt: OperationId,
    ) -> Result<Self, SynchronizationError> {
        let parent_path = repository.path().to_owned();
        let parent = native_resolution::open_directory(&parent_path)
            .map_err(|_| SynchronizationError::ExternalChange)?;
        let retained = state::with_transaction(service, root, |tx, id| {
            let record = state::read_operation(tx, id, owner.operation_id())?
                .ok_or_else(state::recovery_required)?;
            state::resolution_index_artifact(tx, &record, attempt)
        })?;
        let stage_name = fixed_index_name(&format!(".manyhands-resolution-{attempt}"));
        let staging_path = parent_path.join(format!(".manyhands-resolution-{attempt}"));
        let lock_name = fixed_index_name("index.lock");
        if retained.is_none() && index_leaf_present(&parent, &lock_name)? {
            // No journaled anchor means no authority over any live lock.
            return Err(SynchronizationError::ExternalChange);
        }
        if retained.is_none()
            && !index_leaf_present(&parent, &stage_name)?
            && unsafe { libc::mkdirat(parent.as_raw_fd(), stage_name.as_ptr(), 0o700) } != 0
        {
            return Err(SynchronizationError::ExternalChange);
        }
        let staging = open_index_directory(&parent, &stage_name)?;
        if staging
            .metadata()
            .map_err(|_| SynchronizationError::ExternalChange)?
            .dev()
            != parent
                .metadata()
                .map_err(|_| SynchronizationError::ExternalChange)?
                .dev()
        {
            return Err(SynchronizationError::ExternalChange);
        }
        let artifact = if let Some(artifact) = retained {
            artifact
        } else {
            let (_, baseline) = index_file_image_at(&parent, &fixed_index_name("index"))?;
            approved_index_extensions(&baseline.bytes)?;
            // Locked libgit2 validates checksum and the supported v2 format before effects.
            write_private_index_file(&staging, "baseline", &baseline.bytes)?;
            let (file, _) = index_file_image_at(&staging, &fixed_index_name("baseline"))?;
            index_from_private_path(&file, &staging_path.join("baseline"))?;
            let sentinel_bytes = format!(
                "manyhands-resolution-sentinel-v2\n{}\n{attempt}\n",
                owner.operation_id()
            )
            .into_bytes();
            write_private_index_file(&staging, "sentinel", &sentinel_bytes)?;
            let (_, sentinel) = index_file_image_at(&staging, &fixed_index_name("sentinel"))?;
            let mut metadata = [None; 3];
            for (ordinal, name) in RESOLUTION_MERGE_MEMBERS.iter().enumerate() {
                let name = fixed_index_name(name);
                if index_leaf_present(&parent, &name)? {
                    metadata[ordinal] = Some(
                        *blake3::hash(&index_file_image_at(&parent, &name)?.1.bytes).as_bytes(),
                    );
                }
            }
            staging
                .sync_all()
                .and_then(|()| parent.sync_all())
                .map_err(|_| SynchronizationError::ExternalChange)?;
            let artifact = state::ResolutionIndexArtifact {
                device: sentinel.device,
                inode: sentinel.inode,
                sentinel_digest: *blake3::hash(&sentinel.bytes).as_bytes(),
                baseline_digest: *blake3::hash(&baseline.bytes).as_bytes(),
                baseline_identity: (baseline.device, baseline.inode),
                metadata,
                output: None,
                ref_phase: "not_started".into(),
                phase: "intent".into(),
            };
            service.prepare_synchronization_index_artifact(root, owner, attempt, &artifact)?;
            artifact
        };
        let (_, baseline) = index_file_image_at(&staging, &fixed_index_name("baseline"))?;
        let (_, sentinel) = index_file_image_at(&staging, &fixed_index_name("sentinel"))?;
        if *blake3::hash(&baseline.bytes).as_bytes() != artifact.baseline_digest
            || sentinel.device != artifact.device
            || sentinel.inode != artifact.inode
            || *blake3::hash(&sentinel.bytes).as_bytes() != artifact.sentinel_digest
        {
            return Err(SynchronizationError::ExternalChange);
        }
        let mut held = Self {
            parent,
            staging,
            parent_path,
            staging_path,
            baseline,
            sentinel,
            artifact,
            #[cfg(test)]
            workdir: repository
                .workdir()
                .ok_or(SynchronizationError::ExternalChange)?
                .to_owned(),
        };
        if held.artifact.output.is_none() {
            let (_, live_baseline) = index_file_image_at(&held.parent, &fixed_index_name("index"))?;
            if live_baseline.bytes != held.baseline.bytes
                || (live_baseline.device, live_baseline.inode) != held.artifact.baseline_identity
            {
                return Err(SynchronizationError::ExternalChange);
            }
        }
        if held.artifact.phase == "intent" {
            // Only publish into absence, or recognize this exact retained inode.
            if !index_leaf_present(&held.parent, &lock_name)?
                && unsafe {
                    libc::linkat(
                        held.staging.as_raw_fd(),
                        fixed_index_name("sentinel").as_ptr(),
                        held.parent.as_raw_fd(),
                        lock_name.as_ptr(),
                        0,
                    )
                } != 0
            {
                return Err(SynchronizationError::ExternalChange);
            }
            held.verify_sentinel()?;
            #[cfg(test)]
            tests::process_death_boundary(&held.workdir, "sentinel-linked");
            held.parent
                .sync_all()
                .and_then(|()| held.staging.sync_all())
                .map_err(|_| SynchronizationError::ExternalChange)?;
            #[cfg(test)]
            run_resolution_index_lock_hook(
                repository
                    .workdir()
                    .ok_or(SynchronizationError::ExternalChange)?,
            );
            held.verify_sentinel()?;
            let (_, current) = index_file_image_at(&held.parent, &fixed_index_name("index"))?;
            if current.bytes != held.baseline.bytes
                || (current.device, current.inode) != held.artifact.baseline_identity
            {
                return Err(SynchronizationError::ExternalChange);
            }
            service.advance_synchronization_index_artifact(root, owner, attempt, "published")?;
            held.artifact.phase = "published".into();
        } else if held.artifact.phase == "published"
            || index_leaf_present(&held.parent, &lock_name)?
        {
            held.verify_sentinel()?;
        }
        Ok(held)
    }

    #[cfg(not(unix))]
    fn acquire(
        _repository: &git2::Repository,
        _service: &RepositoryService,
        _root: &Path,
        _owner: &RemoteReservation,
        _attempt: OperationId,
    ) -> Result<Self, SynchronizationError> {
        Err(SynchronizationError::ExternalChange)
    }

    #[cfg(unix)]
    fn verify_namespace(&self) -> Result<(), SynchronizationError> {
        if native_resolution::directory_matches(&self.parent_path, &self.parent)
            .map_err(|_| SynchronizationError::ExternalChange)?
            && native_resolution::directory_matches(&self.staging_path, &self.staging)
                .map_err(|_| SynchronizationError::ExternalChange)?
        {
            Ok(())
        } else {
            Err(SynchronizationError::ExternalChange)
        }
    }

    #[cfg(unix)]
    fn verify_sentinel(&self) -> Result<(), SynchronizationError> {
        self.verify_namespace()?;
        let (_, anchor) = index_file_image_at(&self.staging, &fixed_index_name("sentinel"))?;
        let (_, live) = index_file_image_at(&self.parent, &fixed_index_name("index.lock"))?;
        if index_image_is_exact(&anchor, &self.sentinel)
            && index_image_is_exact(&live, &self.sentinel)
        {
            Ok(())
        } else {
            Err(SynchronizationError::ExternalChange)
        }
    }

    #[cfg(unix)]
    fn authoritative_index(&self) -> Result<git2::Index, SynchronizationError> {
        self.verify_sentinel()?;
        // Private preparation is disposable until output identity is journaled.
        // Rebuild solely the operation-derived, fixed private index role.
        if self.artifact.output.is_some() {
            return Err(SynchronizationError::RecoveryRequired);
        }
        let private_lock = fixed_index_name("index.lock");
        if index_leaf_present(&self.staging, &private_lock)? {
            index_file_image_at(&self.staging, &private_lock)?;
            if unsafe { libc::unlinkat(self.staging.as_raw_fd(), private_lock.as_ptr(), 0) } != 0 {
                return Err(SynchronizationError::ExternalChange);
            }
        }
        write_private_index_file(&self.staging, "index", &self.baseline.bytes)?;
        let (file, _) = index_file_image_at(&self.staging, &fixed_index_name("index"))?;
        index_from_private_path(&file, &self.staging_path.join("index"))
    }

    #[cfg(not(unix))]
    fn authoritative_index(&self) -> Result<git2::Index, SynchronizationError> {
        Err(SynchronizationError::ExternalChange)
    }

    #[cfg(unix)]
    fn persisted_images_match(&self) -> Result<(), SynchronizationError> {
        self.verify_sentinel()?;
        self.installed_image_matches()
    }

    #[cfg(unix)]
    fn installed_image_matches(&self) -> Result<(), SynchronizationError> {
        self.verify_namespace()?;
        let (_, image) = index_file_image_at(&self.parent, &fixed_index_name("index"))?;
        match self.artifact.output {
            Some((device, inode, digest))
                if image.device == device
                    && image.inode == inode
                    && *blake3::hash(&image.bytes).as_bytes() == digest =>
            {
                Ok(())
            }
            _ => Err(SynchronizationError::ExternalChange),
        }
    }

    #[cfg(not(unix))]
    fn persisted_images_match(&self) -> Result<(), SynchronizationError> {
        Err(SynchronizationError::ExternalChange)
    }

    #[cfg(unix)]
    fn persist(
        &mut self,
        source: &mut git2::Index,
        _repository: &git2::Repository,
        service: &RepositoryService,
        root: &Path,
        owner: &RemoteReservation,
        attempt: OperationId,
    ) -> Result<(), SynchronizationError> {
        self.verify_sentinel()?;
        if source.path() != Some(self.staging_path.join("index").as_path()) {
            return Err(SynchronizationError::ExternalChange);
        }
        let (_, original) = index_file_image_at(&self.parent, &fixed_index_name("index"))?;
        if original.bytes != self.baseline.bytes
            || (original.device, original.inode) != self.artifact.baseline_identity
        {
            return Err(SynchronizationError::ExternalChange);
        }
        // Serialize the authoritative copy with the locked backend. REUC/NAME
        // remain semantic; optional cache extensions may be normalized/dropped.
        source
            .write()
            .map_err(|_| SynchronizationError::RecoveryRequired)?;
        #[cfg(test)]
        tests::process_death_boundary(&self.workdir, "scratch-serialized");
        let (file, prepared) = index_file_image_at(&self.staging, &fixed_index_name("index"))?;
        file.sync_all()
            .and_then(|()| self.staging.sync_all())
            .map_err(|_| SynchronizationError::ExternalChange)?;
        #[cfg(test)]
        run_resolution_index_scratch_hook(
            _repository
                .workdir()
                .ok_or(SynchronizationError::ExternalChange)?,
        );
        self.verify_namespace()?;
        let parsed = index_from_private_path(&file, &self.staging_path.join("index"))?;
        if !index_entries_match(&parsed, source) || parsed.has_conflicts() {
            return Err(SynchronizationError::ExternalChange);
        }
        let output = (
            prepared.device,
            prepared.inode,
            *blake3::hash(&prepared.bytes).as_bytes(),
        );
        service.prepare_synchronization_index_output(root, owner, attempt, output)?;
        self.artifact.output = Some(output);
        #[cfg(test)]
        run_resolution_index_persist_hook(
            _repository
                .workdir()
                .ok_or(SynchronizationError::ExternalChange)?,
        );
        self.install_prepared()?;
        #[cfg(test)]
        run_resolution_index_install_hook(
            _repository
                .workdir()
                .ok_or(SynchronizationError::ExternalChange)?,
        );
        self.persisted_images_match()
    }

    #[cfg(unix)]
    fn install_prepared(&self) -> Result<(), SynchronizationError> {
        self.verify_sentinel()?;
        let (_, current) = index_file_image_at(&self.parent, &fixed_index_name("index"))?;
        let Some((device, inode, digest)) = self.artifact.output else {
            return Err(SynchronizationError::RecoveryRequired);
        };
        if current.device == device
            && current.inode == inode
            && *blake3::hash(&current.bytes).as_bytes() == digest
        {
            return Ok(());
        }
        if current.bytes != self.baseline.bytes
            || (current.device, current.inode) != self.artifact.baseline_identity
        {
            return Err(SynchronizationError::ExternalChange);
        }
        let (_, prepared) = index_file_image_at(&self.staging, &fixed_index_name("index"))?;
        if prepared.device != device
            || prepared.inode != inode
            || *blake3::hash(&prepared.bytes).as_bytes() != digest
        {
            return Err(SynchronizationError::ExternalChange);
        }
        let install = fixed_index_name("install");
        if index_leaf_present(&self.staging, &install)? {
            let (_, image) = index_file_image_at(&self.staging, &install)?;
            if !index_image_is_exact(&image, &prepared) {
                return Err(SynchronizationError::ExternalChange);
            }
        } else if unsafe {
            libc::linkat(
                self.staging.as_raw_fd(),
                fixed_index_name("index").as_ptr(),
                self.staging.as_raw_fd(),
                install.as_ptr(),
                0,
            )
        } != 0
        {
            return Err(SynchronizationError::ExternalChange);
        }
        #[cfg(test)]
        tests::process_death_boundary(&self.workdir, "index-install-linked");
        if unsafe {
            libc::renameat(
                self.staging.as_raw_fd(),
                install.as_ptr(),
                self.parent.as_raw_fd(),
                fixed_index_name("index").as_ptr(),
            )
        } != 0
        {
            return Err(SynchronizationError::ExternalChange);
        }
        #[cfg(test)]
        tests::process_death_boundary(&self.workdir, "index-renamed");
        self.parent
            .sync_all()
            .and_then(|()| self.staging.sync_all())
            .map_err(|_| SynchronizationError::ExternalChange)?;
        self.persisted_images_match()
    }

    #[cfg(not(unix))]
    fn persist(
        &mut self,
        _source: &mut git2::Index,
        _repository: &git2::Repository,
        _service: &RepositoryService,
        _root: &Path,
        _owner: &RemoteReservation,
        _attempt: OperationId,
    ) -> Result<(), SynchronizationError> {
        Err(SynchronizationError::ExternalChange)
    }

    #[cfg(unix)]
    fn metadata_matches(&self, allow_absent: bool) -> Result<(), SynchronizationError> {
        self.verify_namespace()?;
        for (ordinal, member) in RESOLUTION_MERGE_MEMBERS.iter().enumerate() {
            let name = fixed_index_name(member);
            let present = index_leaf_present(&self.parent, &name)?;
            if present {
                let (_, image) = index_file_image_at(&self.parent, &name)?;
                if self.artifact.metadata[ordinal] != Some(*blake3::hash(&image.bytes).as_bytes()) {
                    return Err(SynchronizationError::ExternalChange);
                }
            } else if !allow_absent && self.artifact.metadata[ordinal].is_some() {
                return Err(SynchronizationError::ExternalChange);
            }
        }
        Ok(())
    }

    #[cfg(unix)]
    fn retire_metadata(&self) -> Result<(), SynchronizationError> {
        self.persisted_images_match()?;
        self.metadata_matches(true)?;
        // Absence is an observation of completion for each fixed member; a
        // foreign remnant stops without erasing it or releasing the sentinel.
        for member in RESOLUTION_MERGE_MEMBERS {
            let name = fixed_index_name(member);
            if index_leaf_present(&self.parent, &name)? {
                self.metadata_matches(true)?;
                if unsafe { libc::unlinkat(self.parent.as_raw_fd(), name.as_ptr(), 0) } != 0 {
                    return Err(SynchronizationError::ExternalChange);
                }
                #[cfg(test)]
                tests::process_death_boundary(
                    &self.workdir,
                    &format!("metadata-{member}-unlinked"),
                );
                self.parent
                    .sync_all()
                    .map_err(|_| SynchronizationError::ExternalChange)?;
                #[cfg(test)]
                tests::process_death_boundary(&self.workdir, &format!("metadata-{member}-barrier"));
            }
        }
        Ok(())
    }

    #[cfg(unix)]
    fn retire(
        &mut self,
        service: &RepositoryService,
        root: &Path,
        owner: &RemoteReservation,
        attempt: OperationId,
    ) -> Result<(), SynchronizationError> {
        if self.artifact.phase == "published" {
            self.persisted_images_match()?;
            service.advance_synchronization_index_artifact(
                root,
                owner,
                attempt,
                "release_intent",
            )?;
            self.artifact.phase = "release_intent".into();
        }
        #[cfg(test)]
        run_resolution_index_retire_hook(&self.workdir);
        self.verify_namespace()?;
        if index_leaf_present(&self.parent, &fixed_index_name("index.lock"))? {
            if self.artifact.phase == "released" {
                return Err(SynchronizationError::ExternalChange);
            }
            self.verify_sentinel()?;
            // Verified unlink under the approved cooperative namespace convention,
            // not an expected-inode CAS. The retained anchor survives release.
            if unsafe {
                libc::unlinkat(
                    self.parent.as_raw_fd(),
                    fixed_index_name("index.lock").as_ptr(),
                    0,
                )
            } != 0
            {
                return Err(SynchronizationError::ExternalChange);
            }
            #[cfg(test)]
            tests::process_death_boundary(&self.workdir, "sentinel-unlinked");
        }
        self.parent
            .sync_all()
            .map_err(|_| SynchronizationError::ExternalChange)?;
        #[cfg(test)]
        tests::process_death_boundary(&self.workdir, "sentinel-release-barrier");
        service.advance_synchronization_index_artifact(root, owner, attempt, "released")?;
        self.artifact.phase = "released".into();
        Ok(())
    }

    #[cfg(not(unix))]
    fn retire_metadata(&self) -> Result<(), SynchronizationError> {
        Err(SynchronizationError::ExternalChange)
    }
    #[cfg(not(unix))]
    fn retire(
        &mut self,
        _service: &RepositoryService,
        _root: &Path,
        _owner: &RemoteReservation,
        _attempt: OperationId,
    ) -> Result<(), SynchronizationError> {
        Err(SynchronizationError::ExternalChange)
    }
}

use resolution::{preflight_bytes, resolution_status_options};

pub(super) fn conflict_worktree_digest(
    root: &Path,
    relative: &Path,
) -> Result<[u8; 32], SynchronizationError> {
    resolution::conflict_worktree_digest(root, relative).map_err(Into::into)
}

/// The digest of the worktree file of each path the installed merge left
/// conflicted, as the install wrote it, ordered by path (the index lists its
/// conflicts in path order). A path that is not UTF-8 has no digest: the
/// give-up of such a conflict is refused as unproven.
fn conflicted_worktree_digests(
    repository: &git2::Repository,
) -> Result<state::WrittenPaths, SynchronizationError> {
    let workdir = repository
        .workdir()
        .ok_or(SynchronizationError::RecoveryRequired)?;
    let index = repository
        .index()
        .map_err(|_| SynchronizationError::RecoveryRequired)?;
    let mut digests = Vec::new();
    for conflict in index
        .conflicts()
        .map_err(|_| SynchronizationError::RecoveryRequired)?
    {
        let conflict = conflict.map_err(|_| SynchronizationError::RecoveryRequired)?;
        let entry = conflict
            .our
            .as_ref()
            .or(conflict.their.as_ref())
            .or(conflict.ancestor.as_ref())
            .ok_or(SynchronizationError::RecoveryRequired)?;
        let Ok(relative) = std::str::from_utf8(&entry.path) else {
            continue;
        };
        // A path the worktree holds as no regular file (a symlink, a
        // directory, a file that is gone) has no digest: the give-up of such
        // a conflict is refused as unproven, and the install goes on.
        if let Ok(digest) = conflict_worktree_digest(workdir, Path::new(relative)) {
            digests.push((entry.path.clone(), digest));
        }
    }
    Ok(digests)
}

fn resolution_path_needs_write(
    root: &Path,
    token: &merge::ConflictPathToken,
    result: &[u8],
    durable: &state::ResolutionPathEvidence,
) -> Result<bool, SynchronizationError> {
    if durable.ordinal != token.ordinal {
        return Err(SynchronizationError::ExternalChange);
    }
    let relative = Path::new(
        std::str::from_utf8(&token.path).map_err(|_| SynchronizationError::ExternalChange)?,
    );
    resolution::path_needs_write(
        root,
        relative,
        result,
        durable.result_digest,
        durable.prewrite_digest,
        durable.applied,
    )
    .map_err(Into::into)
}

fn owned_result_digest(root: &Path, relative: &Path) -> Result<[u8; 32], SynchronizationError> {
    resolution::owned_result_digest(root, relative).map_err(Into::into)
}

/// Every blob of `tree`, recursively, with its full path's bytes.
fn tree_blobs(
    repository: &git2::Repository,
    tree: &git2::Tree<'_>,
    prefix: &[u8],
    blobs: &mut Vec<(Vec<u8>, git2::Oid)>,
) -> Result<(), SynchronizationError> {
    for entry in tree.iter() {
        let mut path = prefix.to_vec();
        if !path.is_empty() {
            path.push(b'/');
        }
        path.extend_from_slice(entry.name_bytes());
        match entry.kind() {
            Some(git2::ObjectType::Tree) => {
                let child = repository
                    .find_tree(entry.id())
                    .map_err(|_| SynchronizationError::RecoveryRequired)?;
                tree_blobs(repository, &child, &path, blobs)?;
            }
            Some(git2::ObjectType::Blob) => blobs.push((path, entry.id())),
            _ => {}
        }
    }
    Ok(())
}

/// Whether every path of a resolution attempt still holds exactly what the
/// attempt left there, as its rows show. A path whose write was observed
/// holds its result. One whose write was not observed may have been written
/// all the same, so it holds either its result or its recorded pre-write
/// image. Each recorded path is found among the live conflict's paths by its
/// digest; one that is not found, or holds anything else, is changed, and so
/// is one that cannot be told.
fn written_paths_unchanged(
    repository: &git2::Repository,
    inspection: &SynchronizationConflictInspection,
    paths: &[state::ResolutionPathRecord],
) -> Result<bool, SynchronizationError> {
    let workdir = repository
        .workdir()
        .ok_or(SynchronizationError::RecoveryRequired)?;
    for recorded in paths {
        let Some(path) = inspection
            .paths
            .iter()
            .find(|path| blake3::hash(&path.token.path).as_bytes() == &recorded.path_digest)
        else {
            return Ok(false);
        };
        let Ok(relative) = std::str::from_utf8(&path.token.path) else {
            return Ok(false);
        };
        let relative = Path::new(relative);
        match owned_result_digest(workdir, relative) {
            Ok(digest) if digest == recorded.result_digest => continue,
            Ok(_) | Err(SynchronizationError::ExternalChange) => {}
            Err(error) => return Err(error),
        }
        if recorded.applied {
            return Ok(false);
        }
        match conflict_worktree_digest(workdir, relative) {
            Ok(digest) if digest == recorded.prewrite_digest => {}
            Ok(_) | Err(SynchronizationError::ExternalChange) => return Ok(false),
            Err(error) => return Err(error),
        }
    }
    Ok(true)
}

/// Whether a resolution attempt wrote none of its paths, as far as the
/// worktree can show: no write was observed, and every path holds its
/// recorded pre-write image, found among the live conflict's paths by its
/// digest. A path that is not found, or that cannot be told, is no proof.
fn paths_hold_their_prewrite_images(
    repository: &git2::Repository,
    inspection: &SynchronizationConflictInspection,
    paths: &[state::ResolutionPathRecord],
) -> Result<bool, SynchronizationError> {
    let workdir = repository
        .workdir()
        .ok_or(SynchronizationError::RecoveryRequired)?;
    for recorded in paths {
        if recorded.applied {
            return Ok(false);
        }
        let Some(path) = inspection
            .paths
            .iter()
            .find(|path| blake3::hash(&path.token.path).as_bytes() == &recorded.path_digest)
        else {
            return Ok(false);
        };
        let Ok(relative) = std::str::from_utf8(&path.token.path) else {
            return Ok(false);
        };
        match conflict_worktree_digest(workdir, Path::new(relative)) {
            Ok(digest) if digest == recorded.prewrite_digest => {}
            Ok(_) | Err(SynchronizationError::ExternalChange) => return Ok(false),
            Err(error) => return Err(error),
        }
    }
    Ok(true)
}

/// Releases the native index sentinel of a superseded attempt (decision
/// 18), which prepared no index output: `index.lock` is unlinked only when
/// it is exactly the sentinel the attempt journaled, by identity and
/// digest. Nothing is journaled, because the attempt's rows are deleted
/// next. An absent lock was released already; a lock that is not the
/// sentinel is never touched.
#[cfg(unix)]
fn release_superseded_sentinel(
    repository: &git2::Repository,
    artifact: &state::ResolutionIndexArtifact,
) -> Result<(), SynchronizationError> {
    if artifact.output.is_some() {
        return Err(SynchronizationError::RecoveryRequired);
    }
    let parent = native_resolution::open_directory(repository.path())
        .map_err(|_| SynchronizationError::ExternalChange)?;
    let lock = fixed_index_name("index.lock");
    if !index_leaf_present(&parent, &lock)? {
        return Ok(());
    }
    let (_, live) = index_file_image_at(&parent, &lock)?;
    if (live.device, live.inode) != (artifact.device, artifact.inode)
        || blake3::hash(&live.bytes).as_bytes() != &artifact.sentinel_digest
    {
        return Err(SynchronizationError::ExternalChange);
    }
    if unsafe { libc::unlinkat(parent.as_raw_fd(), lock.as_ptr(), 0) } != 0 {
        return Err(SynchronizationError::ExternalChange);
    }
    parent
        .sync_all()
        .map_err(|_| SynchronizationError::ExternalChange)
}

#[cfg(windows)]
fn release_superseded_sentinel(
    repository: &git2::Repository,
    artifact: &state::ResolutionIndexArtifact,
) -> Result<(), SynchronizationError> {
    if artifact.output.is_some() {
        return Err(SynchronizationError::RecoveryRequired);
    }
    let parent = native_resolution::Directory::open(repository.path())
        .map_err(|_| SynchronizationError::ExternalChange)?;
    if let Some(image) = parent
        .image("index.lock")
        .map_err(|_| SynchronizationError::ExternalChange)?
    {
        if image.stamp.identity != [artifact.device, artifact.inode]
            || blake3::hash(&image.bytes).as_bytes() != &artifact.sentinel_digest
        {
            return Err(SynchronizationError::ExternalChange);
        }
        parent
            .retire("index.lock", image)
            .map_err(|_| SynchronizationError::ExternalChange)?;
    }
    if parent
        .image("index.lock")
        .map_err(|_| SynchronizationError::ExternalChange)?
        .is_some()
    {
        return Err(SynchronizationError::ExternalChange);
    }
    Ok(())
}

#[cfg(not(any(unix, windows)))]
fn release_superseded_sentinel(
    _repository: &git2::Repository,
    _artifact: &state::ResolutionIndexArtifact,
) -> Result<(), SynchronizationError> {
    Err(SynchronizationError::ExternalChange)
}

fn conflict_token_digest(token: &merge::ConflictPathToken) -> [u8; 32] {
    let mut expected = blake3::Hasher::new();
    expected.update(b"manyhands-conflict-path-v1\0");
    // Keep existing window-zero attempt digests byte-for-byte compatible.
    // New passes bind capabilities to their immutable window and stage.
    if token.observation.window_number != 0 {
        expected.update(b"window\0");
        expected.update(&token.observation.window_number.to_be_bytes());
        expected.update(&[token.observation.ordinal]);
    }
    for (oid, mode) in [
        (token.base, token.base_mode),
        (token.local, token.local_mode),
        (token.incoming, token.incoming_mode),
    ] {
        expected.update(
            oid.map(|value| value.as_bytes().to_vec())
                .as_deref()
                .unwrap_or(&[]),
        );
        expected.update(&mode.unwrap_or_default().to_be_bytes());
    }
    *expected.finalize().as_bytes()
}

/// Fingerprint every local input which an owned resolution must not silently
/// absorb. Git's conflict fingerprint intentionally omits ordinary index and
/// worktree state, so it cannot be used for this purpose.
fn resolution_preflight(
    repository: &git2::Repository,
    resolutions: &[(merge::ConflictPathToken, merge::RedactedConflictBytes)],
) -> Result<[u8; 32], SynchronizationError> {
    let paths = resolutions
        .iter()
        .map(|(token, _)| (token.ordinal, token.path.as_slice()))
        .collect::<Vec<_>>();
    resolution::resolution_preflight(repository, &paths).map_err(Into::into)
}

fn only_resolution_paths_are_dirty(
    repository: &git2::Repository,
    resolutions: &[(merge::ConflictPathToken, merge::RedactedConflictBytes)],
) -> Result<bool, SynchronizationError> {
    let allowed = resolutions
        .iter()
        .map(|(token, _)| token.path.clone())
        .collect::<std::collections::BTreeSet<_>>();
    only_paths_are_dirty(repository, &allowed)
}

pub(super) fn only_paths_are_dirty(
    repository: &git2::Repository,
    allowed: &std::collections::BTreeSet<Vec<u8>>,
) -> Result<bool, SynchronizationError> {
    resolution::only_paths_are_dirty(repository, allowed).map_err(Into::into)
}

fn recorded_merge_index_matches_index(
    repository: &git2::Repository,
    actual: &git2::Index,
    local: git2::Oid,
    incoming: git2::Oid,
) -> Result<bool, SynchronizationError> {
    let expected = prepare_recorded_merge_index(repository, local, incoming)?;
    prepared_merge_index_matches_index(&expected, actual)
}

/// libgit2 merge_commits can generate clean blobs even when another path
/// conflicts. Inspection must route those writes into a private overlay on a
/// separately opened handle, never the destination's normal ODB. The returned
/// index owns only stage entries/OIDs; no generated bytes are imported.
pub(super) fn prepare_recorded_merge_index(
    repository: &git2::Repository,
    local: git2::Oid,
    incoming: git2::Oid,
) -> Result<git2::Index, SynchronizationError> {
    prepare::prepare_recorded_merge_index(repository, local, incoming).map_err(Into::into)
}

pub(super) fn prepared_merge_index_matches_index(
    expected: &git2::Index,
    actual: &git2::Index,
) -> Result<bool, SynchronizationError> {
    validate::prepared_merge_index_matches_index(expected, actual).map_err(Into::into)
}

fn recorded_merge_index_matches(
    repository: &git2::Repository,
    local: git2::Oid,
    incoming: git2::Oid,
) -> Result<bool, SynchronizationError> {
    let actual = repository
        .index()
        .map_err(|_| SynchronizationError::RecoveryRequired)?;
    recorded_merge_index_matches_index(repository, &actual, local, incoming)
}

/// State files of another Git command, in the target's own Git directory or
/// the common one, beside which no merge metadata is this operation's own.
pub(super) const FOREIGN_RESOLUTION_METADATA: [&str; 7] = [
    "REBASE_HEAD",
    "CHERRY_PICK_HEAD",
    "REVERT_HEAD",
    "BISECT_LOG",
    "rebase-merge",
    "rebase-apply",
    "sequencer",
];

pub(super) fn foreign_resolution_metadata_present(repository: &git2::Repository) -> bool {
    FOREIGN_RESOLUTION_METADATA.iter().any(|name| {
        [repository.path(), repository.commondir()]
            .into_iter()
            .any(|root| match std::fs::symlink_metadata(root.join(name)) {
                Ok(_) => true,
                Err(error) => error.kind() != std::io::ErrorKind::NotFound,
            })
    })
}

/// Only the exact merge that this integration step recorded may be retired.
/// Foreign rebase/cherry-pick state is never cleanup authority.
pub(super) fn exact_resolution_merge_metadata(
    repository: &mut git2::Repository,
    incoming: git2::Oid,
) -> Result<bool, SynchronizationError> {
    if foreign_resolution_metadata_present(repository) {
        return Ok(false);
    }
    let mut heads = Vec::new();
    if repository
        .mergehead_foreach(|oid| {
            heads.push(*oid);
            true
        })
        .is_err()
    {
        return Ok(false);
    }
    Ok(heads == [incoming])
}

fn conflict_digest(repository: &mut git2::Repository) -> Result<[u8; 32], SynchronizationError> {
    let index = repository
        .index()
        .map_err(|_| SynchronizationError::RecoveryRequired)?;
    if !index.has_conflicts() {
        return Err(SynchronizationError::RecoveryRequired);
    }
    let mut digest = conflict_index_hasher(&index)?;
    repository
        .mergehead_foreach(|oid| {
            digest.update(oid.as_bytes());
            true
        })
        .map_err(|_| SynchronizationError::RecoveryRequired)?;
    Ok(*digest.finalize().as_bytes())
}

fn conflict_index_hasher(index: &git2::Index) -> Result<blake3::Hasher, SynchronizationError> {
    let mut digest = blake3::Hasher::new();
    for conflict in index
        .conflicts()
        .map_err(|_| SynchronizationError::RecoveryRequired)?
    {
        let conflict = conflict.map_err(|_| SynchronizationError::RecoveryRequired)?;
        for entry in [conflict.ancestor, conflict.our, conflict.their]
            .into_iter()
            .flatten()
        {
            digest.update(&entry.mode.to_le_bytes());
            digest.update(entry.id.as_bytes());
            digest.update(&entry.path);
        }
    }
    Ok(digest)
}

fn bind_conflict_digest(raw: [u8; 32], window_number: u32, ordinal: u8) -> [u8; 32] {
    if window_number == 0 {
        return raw;
    }
    let mut digest = blake3::Hasher::new();
    digest.update(b"manyhands-window-conflict-v1\0");
    digest.update(&window_number.to_be_bytes());
    digest.update(&[ordinal]);
    digest.update(&raw);
    *digest.finalize().as_bytes()
}

pub(super) fn integration_conflict_digest(
    repository: &mut git2::Repository,
    window_number: u32,
    ordinal: u8,
) -> Result<[u8; 32], SynchronizationError> {
    Ok(bind_conflict_digest(
        conflict_digest(repository)?,
        window_number,
        ordinal,
    ))
}

fn prepared_conflict_digest(
    expected: &git2::Index,
    step: &state::IntegrationStepEvidence,
) -> Result<[u8; 32], SynchronizationError> {
    if !expected.has_conflicts() {
        return Err(SynchronizationError::RecoveryRequired);
    }
    let mut digest = conflict_index_hasher(expected)?;
    digest.update(step.intent.incoming_oid.as_bytes());
    Ok(bind_conflict_digest(
        *digest.finalize().as_bytes(),
        step.window_number,
        step.intent.ordinal,
    ))
}

use artifacts::MergeMetadataDirectory;

/// Digests of the merge metadata this operation's own `merge` just wrote.
/// Called under the lease directly after that effect; None when the exact
/// single recorded MERGE_HEAD cannot be shown, so nothing is ever claimed.
pub(super) fn own_merge_metadata_digests(
    repository: &mut git2::Repository,
    incoming: git2::Oid,
) -> Option<[Option<[u8; 32]>; 3]> {
    if !exact_resolution_merge_metadata(repository, incoming).ok()? {
        return None;
    }
    let directory = MergeMetadataDirectory::open(repository).ok()?;
    let mut digests = [None; 3];
    for (slot, member) in digests.iter_mut().zip(RESOLUTION_MERGE_MEMBERS) {
        *slot = directory.digest(member).ok()?;
    }
    // MERGE_HEAD is a fixed function of the recorded incoming parent.
    (digests[0] == Some(*blake3::hash(format!("{incoming}\n").as_bytes()).as_bytes()))
        .then_some(digests)
}

/// After an external whole-merge commit, decide whether merge metadata left in
/// the target's gitdir is exactly what this operation recorded as its own.
/// `None`: nothing remains. `Some`: every remaining member matches its
/// recorded digest. Anything unrecorded, altered, foreign, linked or already
/// journaled as retired is preserved and returns Recovery.
fn owned_merge_metadata_remnant(
    service: &RepositoryService,
    root: &Path,
    owner: &RemoteReservation,
    repository: &git2::Repository,
    step: &state::IntegrationStepEvidence,
) -> Result<Option<[Option<[u8; 32]>; 3]>, SynchronizationError> {
    // The journal is read only when metadata remains.
    if !merge_metadata_present(repository) {
        return Ok(None);
    }
    let recorded = service.synchronization_merge_metadata(root, owner, step)?;
    match merge_metadata_remnant(repository, recorded.as_ref())? {
        MergeMetadataRemnant::Absent => Ok(None),
        MergeMetadataRemnant::Owned(digests) => Ok(Some(digests)),
        MergeMetadataRemnant::Foreign => Err(SynchronizationError::RecoveryRequired),
    }
}

/// What merge metadata an outside repair left in the target's own Git
/// directory.
pub(super) enum MergeMetadataRemnant {
    /// No member remains.
    Absent,
    /// Every remaining member is what the operation recorded of its own
    /// conflicted merge, whose digests these are.
    Owned([Option<[u8; 32]>; 3]),
    /// What remains is not the operation's own: unrecorded, altered, beside
    /// another Git command's state, or already journaled as retired.
    Foreign,
}

/// Whether any merge member remains in the target's own Git directory.
pub(super) fn merge_metadata_present(repository: &git2::Repository) -> bool {
    RESOLUTION_MERGE_MEMBERS.iter().any(|member| {
        !matches!(
            std::fs::symlink_metadata(repository.path().join(member)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound
        )
    })
}

/// The rule of a restart's `owned_merge_metadata_remnant`, given what the
/// operation recorded of its own merge's metadata. A member that cannot be
/// read is an error; the conflict read judges an outside repair with it.
pub(super) fn merge_metadata_remnant(
    repository: &git2::Repository,
    recorded: Option<&state::MergeMetadataEvidence>,
) -> Result<MergeMetadataRemnant, SynchronizationError> {
    if !merge_metadata_present(repository) {
        return Ok(MergeMetadataRemnant::Absent);
    }
    let Some(recorded) = recorded else {
        return Ok(MergeMetadataRemnant::Foreign);
    };
    if recorded.phase == "retired" || foreign_resolution_metadata_present(repository) {
        return Ok(MergeMetadataRemnant::Foreign);
    }
    let directory = MergeMetadataDirectory::open(repository)?;
    for (member, expected) in RESOLUTION_MERGE_MEMBERS.iter().zip(recorded.digests) {
        if let Some(actual) = directory.digest(member)?
            && Some(actual) != expected
        {
            return Ok(MergeMetadataRemnant::Foreign);
        }
    }
    Ok(MergeMetadataRemnant::Owned(recorded.digests))
}

/// Also called by the conflict read, which judges an outside repair as a
/// restart would.
pub(super) fn refuse_local_reconciliation_locks(
    repository: &git2::Repository,
) -> Result<(), SynchronizationError> {
    // A generic integration has no owned index sentinel/ref-lock manifest.
    // Presence or uncertain inspection requires human verification, never
    // lock deletion, PID/age inference or automatic ref/log replay.
    match std::fs::symlink_metadata(repository.path().join("index.lock")) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        _ => return Err(SynchronizationError::RecoveryRequired),
    }
    #[cfg(any(unix, windows))]
    refuse_ambiguous_resolution_backend_locks(repository)?;
    Ok(())
}

fn configuration_identity_digest(
    repository: &git2::Repository,
) -> Result<[u8; 32], SynchronizationError> {
    let config = repository
        .config()
        .map_err(|_| SynchronizationError::RecoveryRequired)?;
    let mut digest = blake3::Hasher::new();
    for key in ["user.name", "user.email"] {
        digest.update(key.as_bytes());
        if let Ok(value) = config.get_string(key) {
            digest.update(value.as_bytes());
        }
        digest.update(&[0]);
    }
    Ok(*digest.finalize().as_bytes())
}

fn effective_identity(
    repository: &git2::Repository,
) -> Result<Option<CommitIdentity>, SynchronizationError> {
    let config = repository
        .config()
        .map_err(|_| SynchronizationError::RecoveryRequired)?;
    let name = config.get_string("user.name").ok();
    let email = config.get_string("user.email").ok();
    Ok(match (name, email) {
        (Some(name), Some(email)) if !name.is_empty() && !email.is_empty() => {
            Some(CommitIdentity { name, email })
        }
        _ => None,
    })
}

pub(in super::super) enum CommittingIdentity {
    Effective(CommitIdentity),
    Confirmed(CommitIdentity),
}

/// Shared read-only selection. Persistence belongs to the committing caller:
/// synchronization retains its existing owned journal; promotion uses an atomic
/// local-config edit under its integration lease and Git's config lock.
///
/// An identity a commit would not carry unchanged is none: a configured one
/// is `IdentityRequired`, as if it were absent, and a confirmed one
/// `ExternalChange`, before anything persists it. The configured pair still
/// comes from Git's cascade per key, not from one level as
/// `resolve_identity`'s does, so the two can disagree on a split
/// configuration.
pub(in super::super) fn select_committing_identity(
    repository: &git2::Repository,
    confirmation: Option<&ConfirmedCommitIdentity>,
    target: &SynchronizationTarget,
) -> Result<CommittingIdentity, SynchronizationError> {
    if let Some(identity) = effective_identity(repository)?.filter(commits_unchanged) {
        return Ok(CommittingIdentity::Effective(identity));
    }
    let Some(confirmation) = confirmation else {
        return Err(SynchronizationError::IdentityRequired {
            target: target.clone(),
            expected_configuration: merge::ExpectedConfiguration(configuration_identity_digest(
                repository,
            )?),
        });
    };
    if !commits_unchanged(&confirmation.identity)
        || configuration_identity_digest(repository)? != confirmation.expected_configuration.0
    {
        return Err(SynchronizationError::ExternalChange);
    }
    Ok(CommittingIdentity::Confirmed(confirmation.identity.clone()))
}

fn committing_identity(
    service: &RepositoryService,
    root: &Path,
    owner: &RemoteReservation,
    repository: &git2::Repository,
    request: &SynchronizeRemoteRequest,
) -> Result<CommitIdentity, SynchronizationError> {
    match select_committing_identity(
        repository,
        request.confirmed_identity.as_ref(),
        &request.target,
    )? {
        CommittingIdentity::Effective(identity) => return Ok(identity),
        CommittingIdentity::Confirmed(_) => {}
    }
    let confirmation = request
        .confirmed_identity
        .as_ref()
        .expect("validated confirmation");
    let mut input = blake3::Hasher::new();
    input.update(confirmation.confirmation_id.to_string().as_bytes());
    input.update(confirmation.identity.name.as_bytes());
    input.update(&[0]);
    input.update(confirmation.identity.email.as_bytes());
    service.prepare_synchronization_identity_confirmation(
        root,
        owner,
        &state::IdentityConfirmationIntent {
            confirmation_id: confirmation.confirmation_id,
            input_digest: *input.finalize().as_bytes(),
            configuration_digest: confirmation.expected_configuration.0,
        },
    )?;
    service.begin_synchronization_identity_confirmation_effect(
        root,
        owner,
        confirmation.confirmation_id,
    )?;
    let mut config = repository
        .config()
        .map_err(|_| SynchronizationError::RecoveryRequired)?;
    config
        .set_str("user.name", &confirmation.identity.name)
        .and_then(|_| config.set_str("user.email", &confirmation.identity.email))
        .map_err(|_| SynchronizationError::RecoveryRequired)?;
    let observed = configuration_identity_digest(repository)?;
    service.observe_synchronization_identity_confirmation_effect(
        root,
        owner,
        confirmation.confirmation_id,
        observed,
    )?;
    Ok(confirmation.identity.clone())
}

#[derive(Clone, Copy)]
struct ReconciledCandidate {
    window_number: u32,
    ordinal: u8,
    oid: git2::Oid,
    tree: git2::Oid,
}

/// Reconcile the newest recorded local stage before any clean-target preflight
/// or network. Completed effects are observations, never new merge preparation.
/// Publication still requires fresh direction-specific remote evidence.
fn reconcile_pending_candidate(
    service: &RepositoryService,
    root: &Path,
    primary_branch: &str,
    target: &SynchronizationTarget,
    owner: &RemoteReservation,
    evidence: &mut state::SynchronizationEvidence,
) -> Result<Option<ReconciledCandidate>, SynchronizationError> {
    let Some(step) = service.applying_synchronization_candidate(root, owner)? else {
        return Ok(None);
    };
    service.synchronization_boundary(root, owner)?;
    let repository = materialized_target(root, primary_branch, target)
        .map_err(|_| SynchronizationError::RecoveryRequired)?;
    refuse_local_reconciliation_locks(&repository)?;
    let unfinished_conflict = step.phase == state::IntegrationStepPhase::Applying
        && step.candidate_oid.is_none()
        && repository
            .index()
            .map_err(|_| SynchronizationError::RecoveryRequired)?
            .has_conflicts();
    if step.phase == state::IntegrationStepPhase::ConflictPending || unfinished_conflict {
        let head = local_oid(&repository)?;
        if head == step.intent.local_oid {
            // Prepare one isolated snapshot for both conflict-stage and
            // non-conflicting stage-zero checks. Rejection stays ODB-read-only
            // even before current merge metadata is proved under the lease.
            let expected = prepare_recorded_merge_index(
                &repository,
                step.intent.local_oid,
                step.intent.incoming_oid,
            )?;
            let expected_conflict = if unfinished_conflict {
                Some(prepared_conflict_digest(&expected, &step)?)
            } else {
                step.conflict_digest
            };
            let index = repository
                .index()
                .map_err(|_| SynchronizationError::RecoveryRequired)?;
            let allowed = index
                .iter()
                .filter(|entry| entry.flags >> 12 & 3 != 0)
                .map(|entry| entry.path)
                .collect::<std::collections::BTreeSet<_>>();
            if !only_paths_are_dirty(&repository, &allowed)? {
                return Err(SynchronizationError::RecoveryRequired);
            }
            let baseline_matches = prepared_merge_index_matches_index(&expected, &index)?;
            let preflight = resolution_preflight(&repository, &[])?;
            #[cfg(test)]
            run_resolution_index_hook(&LOCAL_RECONCILIATION_PREPARED_HOOK, root);
            let mut fresh = materialized_target(root, primary_branch, target)?;
            let _lease = repository_lease(&fresh, root, RepositoryOperation::RepositorySnapshot)?;
            service.synchronization_boundary(root, owner)?;
            refuse_local_reconciliation_locks(&fresh)?;
            // The preflight fingerprint covers index and status, not HEAD. A
            // same-tree ref movement during isolated preparation must not let
            // this conflict be recorded against the frozen local parent.
            if local_oid(&fresh)? != step.intent.local_oid
                || !exact_resolution_merge_metadata(&mut fresh, step.intent.incoming_oid)?
                || integration_conflict_digest(&mut fresh, step.window_number, step.intent.ordinal)
                    .ok()
                    != expected_conflict
                || !baseline_matches
                || resolution_preflight(&fresh, &[])? != preflight
            {
                return Err(SynchronizationError::RecoveryRequired);
            }
            if unfinished_conflict {
                service.release_synchronization_conflict_in_window(
                    root,
                    owner,
                    step.window_number,
                    step.intent.ordinal,
                    expected_conflict.ok_or(SynchronizationError::RecoveryRequired)?,
                )?;
            } else {
                service.release_inspected_synchronization_conflict(root, owner, &step)?;
            }
            return Err(SynchronizationError::ConflictPending {
                target: target.clone(),
                operation_id: owner.operation_id(),
                stage: stage_name(step.intent.stage),
            });
        }
        // Full context validation is deliberately outside the common Git lease.
        // Staged resolutions or marker removal alone are never completion proof.
        // An external tool that committed the whole merge without cleaning up
        // may leave this operation's own recorded merge metadata behind; that
        // exact remnant, and nothing else, is tolerated until it is retired.
        let remnant = owned_merge_metadata_remnant(service, root, owner, &repository, &step)?;
        require_clean_target_with(&repository, target, remnant.is_some())
            .map_err(|_| SynchronizationError::RecoveryRequired)?;
        let commit = repository
            .find_commit(head)
            .map_err(|_| SynchronizationError::RecoveryRequired)?;
        if commit.parent_count() != 2
            || [commit.parent_id(0).ok(), commit.parent_id(1).ok()]
                != [Some(step.intent.local_oid), Some(step.intent.incoming_oid)]
            || !RepositoryService::validates_external_integration(
                &repository,
                &step,
                service.synchronization_primary_side(
                    root,
                    owner.operation_id(),
                    step.window_number,
                )?,
                head,
            )?
        {
            return Err(SynchronizationError::RecoveryRequired);
        }
        let tree = commit.tree_id();
        #[cfg(test)]
        run_resolution_index_hook(&MERGE_METADATA_OBSERVED_HOOK, root);
        let _lease = repository_lease(&repository, root, RepositoryOperation::RepositorySnapshot)?;
        service.synchronization_boundary(root, owner)?;
        let mut fresh = materialized_target(root, primary_branch, target)
            .map_err(|_| SynchronizationError::RecoveryRequired)?;
        refuse_local_reconciliation_locks(&fresh)?;
        // The pre-lease observation only decided which cleanliness rule the
        // outside validation used. Ownership is decided here, under the lease,
        // from the members that exist now against the recorded digests.
        let remaining = owned_merge_metadata_remnant(service, root, owner, &fresh, &step)?;
        if let Some(recorded) = remaining {
            // Metadata that appeared only after the strict outside check was
            // never covered by it.
            require_clean_target_with(&fresh, target, true)
                .map_err(|_| SynchronizationError::RecoveryRequired)?;
            if remnant.is_none() || local_oid(&fresh)? != head {
                return Err(SynchronizationError::RecoveryRequired);
            }
            // Durable intent precedes the effect. A resumed partial retirement
            // re-enters here: absence of a member is completion, and a present
            // member must still equal its recorded digest.
            service.advance_synchronization_merge_metadata(root, owner, &step, "retire_intent")?;
            let directory = MergeMetadataDirectory::open(&fresh)?;
            for (member, expected) in RESOLUTION_MERGE_MEMBERS.iter().zip(recorded) {
                if directory.digest(member)?.is_some() {
                    directory.retire(
                        member,
                        expected.ok_or(SynchronizationError::RecoveryRequired)?,
                    )?;
                    #[cfg(test)]
                    run_resolution_index_hook(&MERGE_METADATA_UNLINKED_HOOK, root);
                }
            }
            fresh = materialized_target(root, primary_branch, target)
                .map_err(|_| SynchronizationError::RecoveryRequired)?;
        }
        // No recorded member remains. An intent journaled by this pass, by an
        // interrupted earlier one, or by another holder that finished the
        // unlinks is completed exactly once; a `recorded` row had nothing to
        // retire and stays as it is.
        if service
            .synchronization_merge_metadata(root, owner, &step)?
            .is_some_and(|metadata| metadata.phase == "retire_intent")
        {
            service.advance_synchronization_merge_metadata(root, owner, &step, "retired")?;
        }
        require_clean_target(&fresh, target).map_err(|_| SynchronizationError::RecoveryRequired)?;
        if local_oid(&fresh)? != head {
            return Err(SynchronizationError::RecoveryRequired);
        }
        service.observe_external_synchronization_integration(root, owner, &step, head, tree)?;
        evidence.local_oid = Some(head);
        return Ok(Some(ReconciledCandidate {
            window_number: step.window_number,
            ordinal: step.intent.ordinal,
            oid: head,
            tree,
        }));
    }
    if matches!(
        step.phase,
        state::IntegrationStepPhase::ResolutionPrepared
            | state::IntegrationStepPhase::CommitPrepared
    ) {
        // Only the identical resolution request can resume its native artifacts.
        return Err(SynchronizationError::RecoveryRequired);
    }
    if step.phase == state::IntegrationStepPhase::Prepared {
        let fresh = local_target(service, root, primary_branch, target)
            .map_err(|_| SynchronizationError::RecoveryRequired)?;
        if local_oid(&fresh)? != step.intent.local_oid {
            return Err(SynchronizationError::RecoveryRequired);
        }
        // There is no proven effect to observe. Its frozen intent is resumed
        // locally by ordered integration, never rebound to newly fetched refs.
        return Ok(None);
    }
    let candidate = if let Some(candidate) = step.candidate_oid.or(step.result_oid) {
        candidate
    } else {
        match merge::classify_integration(
            step.intent.local_oid,
            step.intent.incoming_oid,
            |older, newer| repository.graph_descendant_of(newer, older),
            |left, right| repository.merge_base(left, right).map(|_| true),
        )
        .map_err(|_| SynchronizationError::RecoveryRequired)?
        {
            merge::IntegrationDisposition::Equal
            | merge::IntegrationDisposition::IncomingAlreadyIntegrated => step.intent.local_oid,
            merge::IntegrationDisposition::FastForward => step.intent.incoming_oid,
            merge::IntegrationDisposition::MergeRequired => {
                return Err(SynchronizationError::RecoveryRequired);
            }
        }
    };
    require_clean_target(&repository, target)
        .map_err(|_| SynchronizationError::RecoveryRequired)?;
    let observed_head = local_oid(&repository)?;
    if step.phase == state::IntegrationStepPhase::Applied && observed_head != candidate {
        let released = state::with_transaction(service, root, |tx, id| {
            let record = reservation::owned(service, tx, id, owner)?;
            state::integration_resolution_released(tx, &record, &step)
        })?;
        if !released
            || step.intent.stage != merge::IntegrationStage::Primary
            || step.candidate_oid != Some(candidate)
            || step.result_oid != Some(candidate)
            || !repository
                .graph_descendant_of(observed_head, candidate)
                .unwrap_or(false)
            || !RepositoryService::validates_external_integration(
                &repository,
                &step,
                service.synchronization_primary_side(
                    root,
                    owner.operation_id(),
                    step.window_number,
                )?,
                observed_head,
            )?
        {
            return Err(SynchronizationError::RecoveryRequired);
        }
        // A completed and released local checkpoint is observation-only. A
        // later clean descendant is new pass input, never a changed candidate
        // or permission to replay the old transition/ref-log protocol.
        let tree = repository
            .find_commit(candidate)
            .map_err(|_| SynchronizationError::RecoveryRequired)?
            .tree_id();
        if step.observed_tree_oid != Some(tree) {
            return Err(SynchronizationError::RecoveryRequired);
        }
        let _lease = repository_lease(&repository, root, RepositoryOperation::RepositorySnapshot)?;
        service.synchronization_boundary(root, owner)?;
        let fresh = materialized_target(root, primary_branch, target)?;
        refuse_local_reconciliation_locks(&fresh)?;
        require_clean_target(&fresh, target).map_err(|_| SynchronizationError::RecoveryRequired)?;
        if local_oid(&fresh)? != observed_head {
            return Err(SynchronizationError::RecoveryRequired);
        }
        evidence.local_oid = Some(observed_head);
        return Ok(Some(ReconciledCandidate {
            window_number: step.window_number,
            ordinal: step.intent.ordinal,
            oid: candidate,
            tree,
        }));
    }
    #[cfg(test)]
    run_resolution_index_hook(&CANDIDATE_RECONCILIATION_OBSERVED_HOOK, root);
    let _lease = repository_lease(&repository, root, RepositoryOperation::RepositorySnapshot)?;
    service.synchronization_boundary(root, owner)?;
    let fresh = materialized_target(root, primary_branch, target)
        .map_err(|_| SynchronizationError::RecoveryRequired)?;
    refuse_local_reconciliation_locks(&fresh)?;
    require_clean_target(&fresh, target).map_err(|_| SynchronizationError::RecoveryRequired)?;
    let head = local_oid(&fresh)?;
    let commit = repository
        .find_commit(candidate)
        .map_err(|_| SynchronizationError::RecoveryRequired)?;
    let parents = [commit.parent_id(0).ok(), commit.parent_id(1).ok()];
    if step.candidate_oid.is_some()
        && (commit.parent_count() != 2
            || parents != [Some(step.intent.local_oid), Some(step.intent.incoming_oid)])
    {
        return Err(SynchronizationError::RecoveryRequired);
    }
    let tree = commit.tree_id();
    if step.phase == state::IntegrationStepPhase::Applied {
        // A released resolution has already proved and completed its native
        // ref/log effect. Restart only observes that exact checkpoint; external
        // restoration of an old/third HEAD never authorizes repeating it via
        // the generic fast-forward path.
        if head != candidate
            || step.result_oid != Some(candidate)
            || step.observed_tree_oid != Some(tree)
        {
            return Err(SynchronizationError::RecoveryRequired);
        }
    } else if step.phase != state::IntegrationStepPhase::Applying {
        return Err(SynchronizationError::RecoveryRequired);
    } else if head == step.intent.local_oid {
        let old = repository
            .find_commit(head)
            .map_err(|_| SynchronizationError::RecoveryRequired)?;
        if old.tree_id() != step.intent.baseline_tree_oid
            || index_digest(old.tree_id()) != step.intent.baseline_index_digest
        {
            return Err(SynchronizationError::RecoveryRequired);
        }
        let branch = repository
            .find_reference("HEAD")
            .ok()
            .and_then(|reference| reference.symbolic_target().map(str::to_owned))
            .ok_or(SynchronizationError::RecoveryRequired)?;
        if head != candidate {
            service.synchronization_boundary(root, owner)?;
            // The update the stopped call recorded and did not make is made
            // here, and marks its context as that call's would have: the
            // stopped call may not have marked it, or a store since may have
            // cleared its mark.
            mark_local_update(service, root, target)?;
            fast_forward(&repository, &branch, head, candidate)?;
            let _ = mark_local_update(service, root, target);
            record_primary_arrivals(
                service,
                root,
                target,
                &owner.operation_id(),
                head,
                candidate,
            );
        }
    } else if head != candidate {
        return Err(SynchronizationError::RecoveryRequired);
    }
    let observed = local_oid(&repository)?;
    if observed != candidate {
        return Err(SynchronizationError::RecoveryRequired);
    }
    if step.phase == state::IntegrationStepPhase::Applying {
        service.observe_synchronization_integration_effect_in_window(
            root,
            owner,
            step.window_number,
            step.intent.ordinal,
            candidate,
            tree,
        )?;
    }
    evidence.local_oid = Some(candidate);
    Ok(Some(ReconciledCandidate {
        window_number: step.window_number,
        ordinal: step.intent.ordinal,
        oid: candidate,
        tree,
    }))
}

/// Once the restarted Fetch has replaced the frozen tracking evidence, commit
/// the already-observed candidate into the outer synchronization envelope.
fn finalize_reconciled_candidate(
    service: &RepositoryService,
    root: &Path,
    owner: &RemoteReservation,
    candidate: ReconciledCandidate,
    evidence: &state::SynchronizationEvidence,
) -> Result<(), SynchronizationError> {
    decision(
        service.reconcile_synchronization_candidate_applied_in_window(
            root,
            owner,
            candidate.window_number,
            candidate.ordinal,
            candidate.oid,
            candidate.tree,
            evidence,
        )?,
    )
}

#[derive(Clone, Copy)]
struct DivergenceInputs<'a> {
    root: &'a Path,
    primary_branch: &'a str,
    target: &'a SynchronizationTarget,
    request: &'a SynchronizeRemoteRequest,
    owner: &'a RemoteReservation,
    plan: &'a RemoteRefPlan,
    configuration: &'a super::observation::ObservationConfiguration,
    selected: &'a RemoteRefTarget,
    primary_tracking: Option<git2::Oid>,
    selected_tracking: Option<git2::Oid>,
    context: Option<git2::Oid>,
    primary: git2::Oid,
    /// `SynchronizationSettings::publish_past_primary_conflict`.
    publish_past_primary_conflict: bool,
}

/// What `integrate_divergence` came to.
#[derive(Debug)]
struct Integrated {
    /// The head the target ended at.
    local: git2::Oid,
    /// The conflicted paths of a primary merge that was passed over.
    skipped_primary: Option<Vec<String>>,
}

/// Re-observe every input that was frozen after Fetch before mutating the
/// destination. Preparation is intentionally outside the lease; it is never
/// authority to apply a merge after configuration, tracking, branch, index or
/// worktree state changes.
fn recheck_divergence_inputs(
    service: &RepositoryService,
    input: &DivergenceInputs<'_>,
    expected_local: git2::Oid,
) -> Result<(), SynchronizationError> {
    let target_repository = materialized_target(input.root, input.primary_branch, input.target)?;
    require_clean_target(&target_repository, input.target)?;
    if local_oid(&target_repository)? != expected_local
        || service.observation_configuration(input.root, input.plan)? != *input.configuration
        || target_repository
            .refname_to_id(input.plan.primary().tracking_ref())
            .ok()
            != input.primary_tracking
        || target_repository
            .refname_to_id(input.selected.tracking_ref())
            .ok()
            != input.selected_tracking
    {
        return Err(SynchronizationError::ExternalChange);
    }
    Ok(())
}

fn integrate_divergence(
    service: &RepositoryService,
    input: DivergenceInputs<'_>,
) -> Result<Integrated, SynchronizationError> {
    let DivergenceInputs {
        root,
        primary_branch,
        target,
        request,
        owner,
        context,
        primary,
        publish_past_primary_conflict,
        ..
    } = input;
    let mut skipped_primary = None;
    let target_repository = local_target(service, root, primary_branch, target)?;
    let path = target_repository
        .workdir()
        .ok_or(SynchronizationError::RecoveryRequired)?
        .to_owned();
    let mut local = local_oid(&target_repository)?;
    let window = state::with_transaction(service, root, |tx, id| {
        let record = reservation::owned(service, tx, id, owner)?;
        state::latest_integration_window(tx, &record)
    })?;
    if window
        .intent
        .as_ref()
        .is_some_and(|pass| pass.primary_oid != primary || pass.context_oid != context)
    {
        return Err(SynchronizationError::RecoveryRequired);
    }
    let stages = merge::integration_stages(target, context.is_some());
    for stage in stages {
        let ordinal = match (target, stage) {
            (SynchronizationTarget::Context { .. }, merge::IntegrationStage::Primary) => 1,
            _ => 0,
        };
        service.synchronization_boundary(root, owner)?;
        let incoming = match stage {
            merge::IntegrationStage::Context => {
                context.ok_or(SynchronizationError::RecoveryRequired)?
            }
            merge::IntegrationStage::Primary => primary,
        };
        let recorded = state::with_transaction(service, root, |tx, id| {
            let record = reservation::owned(service, tx, id, owner)?;
            state::integration_step_in_window(tx, record.id, window.number, ordinal)
        })?;
        if let Some(step) = &recorded {
            if step.intent.stage != stage || step.intent.incoming_oid != incoming {
                return Err(SynchronizationError::RecoveryRequired);
            }
            if step.phase == state::IntegrationStepPhase::Applied {
                // Earlier stages remain immutable audit evidence. HEAD is at
                // the last completed stage, not necessarily this earlier one.
                continue;
            }
            if step.phase != state::IntegrationStepPhase::Prepared || step.intent.local_oid != local
            {
                return Err(SynchronizationError::RecoveryRequired);
            }
        }
        let classification = merge::classify_integration(
            local,
            incoming,
            |older, newer| target_repository.graph_descendant_of(newer, older),
            |left, right| {
                target_repository
                    .merge_base(left, right)
                    .map(|_| true)
                    .or_else(|error| {
                        if error.code() == git2::ErrorCode::NotFound {
                            Ok(false)
                        } else {
                            Err(error)
                        }
                    })
            },
        )
        .map_err(|_| SynchronizationError::RecoveryRequired)?;
        let local_commit = target_repository
            .find_commit(local)
            .map_err(|_| SynchronizationError::RecoveryRequired)?;
        let intent = state::IntegrationStepIntent {
            ordinal,
            stage,
            local_oid: local,
            incoming_oid: incoming,
            baseline_tree_oid: local_commit.tree_id(),
            baseline_index_digest: index_digest(local_commit.tree_id()),
        };
        drop(local_commit);
        // Persist the exact ordered parents before even preparing a candidate;
        // a restart must never synthesize another candidate for this stage.
        service.prepare_synchronization_integration_in_window(
            root,
            owner,
            window.number,
            &intent,
        )?;
        let prepared = if classification == merge::IntegrationDisposition::MergeRequired {
            let prepared = prepare_clean_merge(&path, local, incoming)?;
            Some(keep_primary_closure(
                &path, target, stage, local, incoming, primary, prepared,
            )?)
        } else {
            None
        };
        match classification {
            merge::IntegrationDisposition::Equal
            | merge::IntegrationDisposition::IncomingAlreadyIntegrated => {
                service.begin_synchronization_integration_effect_in_window(
                    root,
                    owner,
                    window.number,
                    ordinal,
                    None,
                )?;
                let tree = target_repository
                    .find_commit(local)
                    .map_err(|_| SynchronizationError::RecoveryRequired)?
                    .tree_id();
                service.observe_synchronization_integration_effect_in_window(
                    root,
                    owner,
                    window.number,
                    ordinal,
                    local,
                    tree,
                )?;
            }
            merge::IntegrationDisposition::FastForward => {
                let _lease = repository_lease(
                    &target_repository,
                    root,
                    RepositoryOperation::RepositorySnapshot,
                )?;
                #[cfg(test)]
                super::observation_tests::checkpoint(RemoteOperationSafePoint::BeforeLocalMutation);
                service.synchronization_boundary(root, owner)?;
                recheck_divergence_inputs(service, &input, local)?;
                if target_repository.find_commit(incoming).is_err() {
                    return Err(SynchronizationError::ExternalChange);
                }
                service.begin_synchronization_integration_effect_in_window(
                    root,
                    owner,
                    window.number,
                    ordinal,
                    None,
                )?;
                let branch = target_repository
                    .find_reference("HEAD")
                    .ok()
                    .and_then(|head| head.symbolic_target().map(str::to_owned))
                    .ok_or(SynchronizationError::ExternalChange)?;
                mark_local_update(service, root, target)?;
                fast_forward(&target_repository, &branch, local, incoming)?;
                let _ = mark_local_update(service, root, target);
                record_primary_arrivals(
                    service,
                    root,
                    target,
                    &owner.operation_id(),
                    local,
                    incoming,
                );
                let tree = target_repository
                    .find_commit(incoming)
                    .map_err(|_| SynchronizationError::RecoveryRequired)?
                    .tree_id();
                service.observe_synchronization_integration_effect_in_window(
                    root,
                    owner,
                    window.number,
                    ordinal,
                    incoming,
                    tree,
                )?;
                local = incoming;
            }
            merge::IntegrationDisposition::MergeRequired => {
                let prepared = match prepared.ok_or(SynchronizationError::RecoveryRequired)? {
                    MergePreparation::Clean(prepared) => Some(prepared),
                    MergePreparation::Conflict => None,
                };
                let mut repository = git2::Repository::open(&path)
                    .map_err(|_| SynchronizationError::RecoveryRequired)?;
                let _lease =
                    repository_lease(&repository, root, RepositoryOperation::RepositorySnapshot)?;
                #[cfg(test)]
                super::observation_tests::checkpoint(RemoteOperationSafePoint::BeforeLocalMutation);
                service.synchronization_boundary(root, owner)?;
                recheck_divergence_inputs(service, &input, local)?;
                if repository.find_commit(incoming).is_err() {
                    return Err(SynchronizationError::ExternalChange);
                }
                if let Some(prepared) = prepared {
                    // Decided before any identity or object effect.
                    let subject = match stage {
                        merge::IntegrationStage::Context => match target {
                            SynchronizationTarget::Context { item_id, .. } => {
                                format!("Merge remote context {item_id}")
                            }
                            // A context stage exists only for a context target.
                            SynchronizationTarget::Primary => {
                                return Err(SynchronizationError::RecoveryRequired);
                            }
                        },
                        merge::IntegrationStage::Primary => match target {
                            SynchronizationTarget::Primary => "Merge remote primary".into(),
                            SynchronizationTarget::Context { kind, item_id } => format!(
                                "Merge primary into {} {item_id}",
                                authoring_kind_segment(kind)
                            ),
                        },
                    };
                    let identity = committing_identity(service, root, owner, &repository, request)?;
                    let tree = prepare::import_owned_tree(&repository, &prepared, || {
                        state::with_transaction(service, root, |tx, id| {
                            reservation::owned(service, tx, id, owner).map(|_| ())
                        })
                        .map_err(SynchronizationError::from)
                    })?;
                    let local_commit = repository
                        .find_commit(local)
                        .map_err(|_| SynchronizationError::RecoveryRequired)?;
                    let incoming_commit = repository
                        .find_commit(incoming)
                        .map_err(|_| SynchronizationError::RecoveryRequired)?;
                    let tree = repository
                        .find_tree(tree)
                        .map_err(|_| SynchronizationError::RecoveryRequired)?;
                    let signature = git2::Signature::now(&identity.name, &identity.email)
                        .map_err(|_| SynchronizationError::RecoveryRequired)?;
                    let candidate = repository
                        .commit(
                            None,
                            &signature,
                            &signature,
                            &subject,
                            &tree,
                            &[&local_commit, &incoming_commit],
                        )
                        .map_err(|_| SynchronizationError::RecoveryRequired)?;
                    service.begin_synchronization_integration_effect_in_window(
                        root,
                        owner,
                        window.number,
                        ordinal,
                        Some(candidate),
                    )?;
                    let branch = repository
                        .find_reference("HEAD")
                        .ok()
                        .and_then(|head| head.symbolic_target().map(str::to_owned))
                        .ok_or(SynchronizationError::ExternalChange)?;
                    mark_local_update(service, root, target)?;
                    fast_forward(&repository, &branch, local, candidate)?;
                    let _ = mark_local_update(service, root, target);
                    record_primary_arrivals(
                        service,
                        root,
                        target,
                        &owner.operation_id(),
                        local,
                        candidate,
                    );
                    service.observe_synchronization_integration_effect_in_window(
                        root,
                        owner,
                        window.number,
                        ordinal,
                        candidate,
                        tree.id(),
                    )?;
                    local = candidate;
                } else if publish_past_primary_conflict
                    && stage == merge::IntegrationStage::Primary
                    && matches!(target, SynchronizationTarget::Context { .. })
                {
                    // The merge is passed over, as an effect that changed
                    // nothing, as for an incoming commit already integrated:
                    // no conflict is installed or recorded, and the branch
                    // is published as it stands.
                    let paths = prepare::conflicted_paths(&path, local, incoming)?;
                    service.begin_synchronization_integration_effect_in_window(
                        root,
                        owner,
                        window.number,
                        ordinal,
                        None,
                    )?;
                    let tree = repository
                        .find_commit(local)
                        .map_err(|_| SynchronizationError::RecoveryRequired)?
                        .tree_id();
                    service.observe_synchronization_integration_effect_in_window(
                        root,
                        owner,
                        window.number,
                        ordinal,
                        local,
                        tree,
                    )?;
                    skipped_primary = Some(paths);
                } else {
                    service.begin_synchronization_integration_effect_in_window(
                        root,
                        owner,
                        window.number,
                        ordinal,
                        None,
                    )?;
                    artifacts::install_conflict(&repository, incoming)?;
                    // Still under the lease that covered this merge: its
                    // metadata is provably this operation's own exactly now.
                    // Without this record a later remnant is never retired.
                    if let Some(digests) = own_merge_metadata_digests(&mut repository, incoming) {
                        service.record_synchronization_merge_metadata(
                            root,
                            owner,
                            window.number,
                            ordinal,
                            digests,
                        )?;
                    }
                    service.record_synchronization_written_paths(
                        root,
                        owner,
                        window.number,
                        ordinal,
                        &conflicted_worktree_digests(&repository)?,
                    )?;
                    let fingerprint =
                        integration_conflict_digest(&mut repository, window.number, ordinal)?;
                    service.release_synchronization_conflict_in_window(
                        root,
                        owner,
                        window.number,
                        ordinal,
                        fingerprint,
                    )?;
                    return Err(SynchronizationError::ConflictPending {
                        target: target.clone(),
                        operation_id: request.operation_id,
                        stage: stage_name(stage),
                    });
                }
            }
        }
    }
    Ok(Integrated {
        local,
        skipped_primary,
    })
}

/// Task 6's injected child seam executes the real local synchronization stack;
/// only advertisement/transport/publication are supplied by its fixture. No
/// production path uses this adapter or manufactures a synchronization owner.
#[cfg(test)]
pub(in super::super) fn promotion_test_drive_local(
    service: &RepositoryService,
    request: &SynchronizeRemoteRequest,
    incoming: git2::Oid,
) -> Result<git2::Oid, SynchronizationError> {
    promotion_test_drive_local_inner(service, request, incoming, None)
}
#[cfg(test)]
pub(in super::super) fn promotion_test_drive_local_bound(
    service: &RepositoryService,
    request: &SynchronizeRemoteRequest,
    incoming: git2::Oid,
    execution: &ChildExecution,
) -> Result<git2::Oid, SynchronizationError> {
    execution.validate_request(request)?;
    promotion_test_drive_local_inner(service, request, incoming, Some(execution))
}
#[cfg(test)]
fn promotion_test_drive_local_inner(
    service: &RepositoryService,
    request: &SynchronizeRemoteRequest,
    incoming: git2::Oid,
    execution: Option<&ChildExecution>,
) -> Result<git2::Oid, SynchronizationError> {
    let root = &request.root;
    let ConfigurationInspection::Valid(config) = read_configuration(root)? else {
        return Err(SynchronizationError::RecoveryRequired);
    };
    let plan = RemoteRefPlan::from_configuration(
        config
            .publication_remote
            .as_deref()
            .ok_or(SynchronizationError::RecoveryRequired)?,
        &config.primary_branch,
    )
    .map_err(|_| SynchronizationError::RecoveryRequired)?;
    let configuration = service.observation_configuration(root, &plan)?;
    let selected = target_ref(&plan, &request.target);
    let repo = git2::Repository::open(root).map_err(|_| SynchronizationError::RecoveryRequired)?;
    let target = request.target.operation_target(&plan);
    let existing = state::with_transaction(service, root, |tx, id| {
        if let Some(execution) = execution {
            execution.validate(tx, id, request.operation_id)?;
        }
        state::read_operation(tx, id, request.operation_id)
    })?;
    let reservation = if existing.is_some() {
        service.synchronization_restart_owned(root, request.operation_id, &target, execution)?
    } else {
        service.synchronization_reserve_owned(
            root,
            request.operation_id,
            &target,
            execution,
            true,
            false,
        )?
    };
    let RemoteReservationOutcome::Reserved(owner) = reservation else {
        return Err(SynchronizationError::RecoveryRequired);
    };
    let linked = materialized_target(root, &config.primary_branch, &request.target)?;
    let local = local_oid(&linked)?;
    let mut evidence = existing
        .as_ref()
        .map(|r| r.sync_evidence.clone())
        .unwrap_or(state::SynchronizationEvidence {
            expected_oid: Some(local),
            local_oid: Some(local),
            primary_tracking_oid: Some(incoming),
            tracking_oid: Some(incoming),
            ..Default::default()
        });
    if existing.is_some() {
        reconcile_pending_candidate(
            service,
            root,
            &config.primary_branch,
            &request.target,
            &owner,
            &mut evidence,
        )?;
    } else {
        service.checkpoint_synchronization(root, &owner, Checkpoint::FetchPrepared, &evidence)?;
        // Fixture advertisement has fetched this actual ODB object. Scope and
        // all frozen refs are still rechecked by the real integration helper.
        repo.reference(
            selected.tracking_ref(),
            incoming,
            true,
            "fixture advertisement",
        )
        .map_err(|_| SynchronizationError::RecoveryRequired)?;
    }
    let primary = repo
        .refname_to_id(plan.primary().tracking_ref())
        .map_err(|_| SynchronizationError::RecoveryRequired)?;
    let context = if matches!(request.target, SynchronizationTarget::Primary) {
        None
    } else {
        Some(incoming)
    };
    integrate_divergence(
        service,
        DivergenceInputs {
            root,
            primary_branch: &config.primary_branch,
            target: &request.target,
            request,
            owner: &owner,
            plan: &plan,
            configuration: &configuration,
            selected: &selected,
            primary_tracking: Some(primary),
            selected_tracking: Some(incoming),
            context,
            primary,
            publish_past_primary_conflict: false,
        },
    )
    .map(|integrated| integrated.local)
}

/// Classify a fresh Push-direction advertisement against one recorded intent
/// from actual commit ancestry. The advertised object is already local: the
/// Push observation downloads and re-proves an unknown target before this.
fn push_intent_relation(
    repository: &git2::Repository,
    intent: git2::Oid,
    advertised: Option<git2::Oid>,
) -> Result<PushIntentRelation, SynchronizationError> {
    let Some(advertised) = advertised else {
        return Ok(PushIntentRelation::Absent);
    };
    if advertised == intent {
        return Ok(PushIntentRelation::Equal);
    }
    let descends = |commit, ancestor| {
        repository
            .graph_descendant_of(commit, ancestor)
            .map_err(|_| SynchronizationError::RecoveryRequired)
    };
    Ok(if descends(intent, advertised)? {
        PushIntentRelation::Behind
    } else if descends(advertised, intent)? {
        PushIntentRelation::Ahead
    } else {
        PushIntentRelation::Diverged
    })
}

fn graph_plan(
    repository: &git2::Repository,
    target: &SynchronizationTarget,
    local: git2::Oid,
    primary: Option<git2::Oid>,
    context: Option<git2::Oid>,
    publication: RemotePublicationEvidence,
) -> Result<refs::CleanIntegrationPlan, SynchronizationError> {
    refs::plan_clean_integration(target, local, primary, context, publication, |a, b| {
        repository.graph_descendant_of(b, a)
    })
    .map_err(|error| match error {
        refs::CleanIntegrationError::PrimaryMissing => SynchronizationError::PrimaryMissing,
        refs::CleanIntegrationError::RemoteContextDeleted => {
            SynchronizationError::RemoteContextDeleted
        }
        refs::CleanIntegrationError::HistoryUnknown => SynchronizationError::HistoryUnresolved,
        refs::CleanIntegrationError::MergeRequired => SynchronizationError::MergeRequired {
            target: target.clone(),
        },
        refs::CleanIntegrationError::Ancestry(_) => SynchronizationError::RecoveryRequired,
    })
}
/// How many of a pull-only refusal's commits are listed (R-7).
const LISTED_LOCAL_COMMITS: usize = 20;
/// The commits of `local` that `remote` does not have, newest first
/// (`git2::Sort::TOPOLOGICAL | git2::Sort::TIME`), at most 20, each with
/// its summary line, and whether that is all of them (R-7).
pub(in super::super) fn local_only_commits(
    repository: &git2::Repository,
    local: git2::Oid,
    remote: git2::Oid,
) -> Result<(Vec<(git2::Oid, String)>, bool), git2::Error> {
    commits_missing_from(repository, local, Some(remote))
}
/// `local_only_commits`, against `remote` when there is one; with none,
/// every commit of `local` is missing from it.
fn commits_missing_from(
    repository: &git2::Repository,
    local: git2::Oid,
    remote: Option<git2::Oid>,
) -> Result<(Vec<(git2::Oid, String)>, bool), git2::Error> {
    let mut walk = repository.revwalk()?;
    walk.set_sorting(git2::Sort::TOPOLOGICAL | git2::Sort::TIME)?;
    walk.push(local)?;
    if let Some(remote) = remote {
        walk.hide(remote)?;
    }
    let mut commits = Vec::new();
    for oid in walk {
        let oid = oid?;
        if commits.len() == LISTED_LOCAL_COMMITS {
            return Ok((commits, false));
        }
        let commit = repository.find_commit(oid)?;
        let summary = String::from_utf8_lossy(commit.summary_bytes().unwrap_or_default());
        commits.push((oid, summary.into_owned()));
    }
    Ok((commits, true))
}
/// The refusal of a pull-only operation with the commits `listed` of its
/// local primary, or `RecoveryRequired` when they could not be read.
fn primary_has_local_commits(
    listed: Result<(Vec<(git2::Oid, String)>, bool), git2::Error>,
) -> SynchronizationError {
    match listed {
        Ok((commits, complete)) => {
            SynchronizationError::PrimaryHasLocalCommits { commits, complete }
        }
        Err(_) => SynchronizationError::RecoveryRequired,
    }
}
/// The pull-only decision after a plan (design Part D, O3, O4, O8): a
/// pull-only operation on the primary never pushes and never merges, so a
/// plan that would push (`push_needed`) or merge (`MergeRequired`) stops it
/// with the local primary's own commits, listed against the fetched remote
/// primary, before any merge window or local update. Anything else goes
/// on (`Ok`), and any other plan error is the caller's to answer as it is
/// today. A direct operation, and a context target, always go on.
fn pull_only_plan_refusal(
    repository: &git2::Repository,
    pull_only: bool,
    target: &SynchronizationTarget,
    local: git2::Oid,
    primary: Option<git2::Oid>,
    planned: &Result<refs::CleanIntegrationPlan, SynchronizationError>,
) -> Result<(), SynchronizationError> {
    if !pull_only || !matches!(target, SynchronizationTarget::Primary) {
        return Ok(());
    }
    match planned {
        Ok(plan) if !plan.push_needed => Ok(()),
        Ok(_) | Err(SynchronizationError::MergeRequired { .. }) => {
            let primary = primary.ok_or(SynchronizationError::RecoveryRequired)?;
            Err(primary_has_local_commits(local_only_commits(
                repository, local, primary,
            )))
        }
        Err(_) => Ok(()),
    }
}
/// What a pull-only operation's push call decides (R-15): never a push.
/// A push endpoint that advertises the candidate holds it: the operation
/// is `AlreadyCurrent`. Any other is refused with the candidate's commits
/// it lacks, listed against its advertised tip, or every commit of the
/// candidate when it advertises no primary. Known limit: a push endpoint
/// strictly ahead of the candidate lacks none of them, and is refused
/// with an empty list, since the operation cannot settle on a tip that is
/// not its candidate.
fn pull_only_push_decision(
    repository: &git2::Repository,
    candidate: git2::Oid,
    advertised: Option<git2::Oid>,
) -> Result<Authority, SynchronizationError> {
    if advertised == Some(candidate) {
        return Ok(Authority::AlreadyCurrent(candidate));
    }
    Err(primary_has_local_commits(commits_missing_from(
        repository, candidate, advertised,
    )))
}
/// How an operation settles: a pull-only one always `AlreadyCurrent`, on
/// its first call and on a resume after `PushVerified` alike, for it never
/// pushes (decision 4); a direct one as `authority` says.
fn pull_only_authority(pull_only: bool, authority: Authority) -> Authority {
    if pull_only {
        Authority::AlreadyCurrent(authority.oid())
    } else {
        authority
    }
}
#[cfg(test)]
pub(in super::super) fn promotion_test_publication_plan(
    service: &RepositoryService,
    root: &Path,
    target: &SynchronizationTarget,
) -> Result<(), SynchronizationError> {
    let ConfigurationInspection::Valid(config) = read_configuration(root)? else {
        return Err(SynchronizationError::RecoveryRequired);
    };
    let plan = RemoteRefPlan::from_configuration(
        config
            .publication_remote
            .as_deref()
            .ok_or(SynchronizationError::RecoveryRequired)?,
        &config.primary_branch,
    )
    .map_err(|_| SynchronizationError::RecoveryRequired)?;
    let repository = materialized_target(root, &config.primary_branch, target)?;
    let publication = state::with_transaction(service, root, |tx, id| {
        Ok(match target {
            SynchronizationTarget::Primary => RemotePublicationEvidence::HistoryUnknown,
            SynchronizationTarget::Context { kind, item_id } => {
                state::read_snapshot(tx, id)?.fetch_publication_evidence_for(*kind, item_id)
            }
        })
    })?;
    let context = if matches!(target, SynchronizationTarget::Primary) {
        None
    } else {
        repository
            .refname_to_id(target_ref(&plan, target).tracking_ref())
            .ok()
    };
    graph_plan(
        &repository,
        target,
        local_oid(&repository)?,
        repository.refname_to_id(plan.primary().tracking_ref()).ok(),
        context,
        publication,
    )
    .map(|_| ())
}
/// R-30: `TicketClosed` when `target` is a ticket context and `candidate`'s
/// ticket does not hold the closure the fetched `primary`'s ticket holds.
/// Any other target, and a primary that holds no closure, are not refused.
fn primary_closure_push_refusal(
    repository: &git2::Repository,
    target: &SynchronizationTarget,
    candidate: git2::Oid,
    primary: git2::Oid,
) -> Result<(), SynchronizationError> {
    let SynchronizationTarget::Context {
        kind: AuthoringKind::Ticket,
        item_id,
    } = target
    else {
        return Ok(());
    };
    let ticket = crate::repository::closure::observe::ticket_path(item_id);
    if prepare::lacks_primary_closure(repository, candidate, primary, &ticket)? {
        Err(SynchronizationError::TicketClosed)
    } else {
        Ok(())
    }
}
impl RepositoryService {
    /// `error`, after ending the operation when it is `HistoryUnresolved`,
    /// `PrimaryMissing`, `PrimaryHasLocalCommits` or `TicketClosed`: the
    /// owner's repair, a primary the remote lost, Git work outside
    /// Manyhands, or the forge's merge of the closure, not a
    /// call of the same request, settles those, so the
    /// operation is cancelled and the reservation let go (as for a refused
    /// push). With a push intended an earlier call may have published, and
    /// a lifecycle child belongs to its parent, which decides what becomes
    /// of it (it blocks on unresolved history before it runs one, and lets
    /// a child stopped by `TicketClosed` go): both are left as they are
    /// (`keep`). A
    /// pull-only operation is never kept: it pushes nothing (decision 5).
    /// Should the ending fail, the operation is still pending and still
    /// holds the reservation, which either answer would deny, so the answer
    /// is `RecoveryRequired` and the row says it is pending.
    fn ended_if_unresolved(
        &self,
        root: &Path,
        owner: &RemoteReservation,
        keep: bool,
        error: SynchronizationError,
    ) -> SynchronizationError {
        if matches!(
            error,
            SynchronizationError::HistoryUnresolved
                | SynchronizationError::PrimaryMissing
                | SynchronizationError::PrimaryHasLocalCommits { .. }
                | SynchronizationError::TicketClosed
        ) && !keep
            && self
                .request_synchronization_cancellation(root, owner)
                .and_then(|()| self.check_synchronization_requests(root, owner))
                .is_err()
        {
            return SynchronizationError::RecoveryRequired;
        }
        error
    }
    /// The paths of a primary merge this operation passed over, read back
    /// from its recorded steps: the Primary step applied with no change,
    /// whose incoming commit the head does not hold. It is what a finish
    /// that never integrates again (a recorded push verified on a retry or
    /// resume) tells `observer`, so that the answer warns as the
    /// interrupted one would have.
    fn recorded_primary_skip(
        &self,
        root: &Path,
        owner: &RemoteReservation,
        primary_branch: &str,
        target: &SynchronizationTarget,
        observer: &mut dyn SynchronizationObserver,
    ) -> Result<(), SynchronizationError> {
        let step = state::with_transaction(self, root, |tx, id| {
            let record = reservation::owned(self, tx, id, owner)?;
            let window = state::latest_integration_window(tx, &record)?;
            for ordinal in 0..=1 {
                if let Some(step) =
                    state::integration_step_in_window(tx, record.id, window.number, ordinal)?
                    && step.intent.stage == merge::IntegrationStage::Primary
                {
                    return Ok(Some(step));
                }
            }
            Ok(None)
        })?;
        let Some(step) = step else {
            return Ok(());
        };
        let local = step.intent.local_oid;
        if step.phase != state::IntegrationStepPhase::Applied || step.result_oid != Some(local) {
            return Ok(());
        }
        let repository = local_target(self, root, primary_branch, target)?;
        let incoming = step.intent.incoming_oid;
        if repository
            .graph_descendant_of(local, incoming)
            .unwrap_or(true)
            || local == incoming
        {
            return Ok(());
        }
        let path = repository
            .workdir()
            .ok_or(SynchronizationError::RecoveryRequired)?;
        let paths = prepare::conflicted_paths(path, local, incoming)?;
        if !paths.is_empty() {
            observer.primary_merge_skipped(paths);
        }
        Ok(())
    }
    /// The head `integrated` ended at, telling `observer` of a primary merge
    /// it passed over.
    fn integrated(
        &self,
        integrated: Integrated,
        observer: &mut dyn SynchronizationObserver,
    ) -> git2::Oid {
        if let Some(paths) = integrated.skipped_primary {
            observer.primary_merge_skipped(paths);
        }
        integrated.local
    }
    /// What the primary's absence from the fetch endpoint means, from what
    /// this repository saw of it: a lost history is unknown, a tracking ref
    /// says a fetch once saw the primary there (it is deleted since), and
    /// neither says it was never published. Fetches never prune a tracking
    /// ref, so the ref is the record that a poll or sync saw the primary.
    pub(super) fn primary_publication_evidence(
        &self,
        root: &Path,
        plan: &RemoteRefPlan,
    ) -> Result<RemotePublicationEvidence, SynchronizationError> {
        if self.remote_snapshot(root)?.history_unknown() {
            return Ok(RemotePublicationEvidence::HistoryUnknown);
        }
        let repository =
            git2::Repository::open(root).map_err(|_| SynchronizationError::RecoveryRequired)?;
        for name in [
            plan.primary().tracking_ref().to_owned(),
            primary_publication_marker(plan),
        ] {
            match repository.find_reference(&name) {
                Ok(_) => return Ok(RemotePublicationEvidence::ObservedPublished),
                Err(error) if error.code() == git2::ErrorCode::NotFound => {}
                Err(_) => return Err(SynchronizationError::RecoveryRequired),
            }
        }
        Ok(RemotePublicationEvidence::NeverPublished)
    }
    /// The tail of a publishing synchronization, from R-30's push decision
    /// to the push: a ticket context does not push a head whose ticket lacks
    /// the closure of the primary it fetched. Every path of a
    /// synchronization that publishes ends at one candidate head, a merge
    /// prepared in this pass having been given that closure already, so a
    /// head that lacks it here is one nothing merged: a fast-forward, or a
    /// head already integrated with the primary, even one the remote holds.
    /// It answers `TicketClosed` and never calls `push`, ending the
    /// operation as `ended_if_unresolved` does. `push` is the push itself
    /// (`push_call`; a test passes one that records its call), and its
    /// error is ended the same way.
    #[allow(clippy::too_many_arguments)]
    fn push_unless_unclosed(
        &self,
        root: &Path,
        owner: &RemoteReservation,
        keep: bool,
        repository: &git2::Repository,
        target: &SynchronizationTarget,
        candidate: git2::Oid,
        primary: Option<git2::Oid>,
        push: impl FnOnce() -> Result<bool, SynchronizationError>,
    ) -> Result<bool, SynchronizationError> {
        // The first publication of the primary has no fetched primary and,
        // as a primary push, no closure to hold.
        if let Some(primary) = primary {
            primary_closure_push_refusal(repository, target, candidate, primary)
                .map_err(|error| self.ended_if_unresolved(root, owner, keep, error))?;
        } else if !matches!(target, SynchronizationTarget::Primary) {
            return Err(SynchronizationError::PrimaryMissing);
        }
        push().map_err(|error| self.ended_if_unresolved(root, owner, keep, error))
    }
    /// The reservation of the operation `op`, a synchronization's or a
    /// lifecycle child's (`execution`). A new one (`new`: no row under its
    /// ID, as the caller read it before) has done nothing yet that a refusal
    /// would leave half done, and waits for a live holder in its way
    /// (`reserving`; a child's wait is decision 34's). One that takes up its
    /// own row, which holds what an earlier call did, is answered at once.
    /// A new synchronization's row stores `pull_only` in its INSERT (R-11);
    /// a child's never does, and a row taken up keeps what it stored.
    fn synchronization_reserve_owned(
        &self,
        root: &Path,
        op: OperationId,
        target: &RemoteOperationTarget,
        execution: Option<&ChildExecution>,
        new: bool,
        pull_only: bool,
    ) -> Result<RemoteReservationOutcome, RepositoryError> {
        match execution {
            Some(execution) => self.reserve_promotion_child(root, op, target, execution, new),
            None => {
                // `reserve_remote_operation`'s reservation of a
                // synchronization, with its mode.
                let reserve = || match self.reserve_remote_operation_kind(
                    root,
                    op,
                    target,
                    RemoteOperationPriority::Manual,
                    None,
                    None,
                    pull_only,
                )? {
                    reservation::RemotePollReservationOutcome::Reservation(outcome) => Ok(outcome),
                    reservation::RemotePollReservationOutcome::ConflictPending => {
                        Err(state::recovery_required())
                    }
                };
                if new {
                    self.reserving(root, op, reserve)
                } else {
                    reserve()
                }
            }
        }
    }
    fn synchronization_restart_owned(
        &self,
        root: &Path,
        op: OperationId,
        target: &RemoteOperationTarget,
        execution: Option<&ChildExecution>,
    ) -> Result<RemoteReservationOutcome, RepositoryError> {
        match execution {
            Some(execution) => self.restart_promotion_child(root, op, target, execution),
            None => self.restart_remote_synchronization(root, op, target),
        }
    }
    fn synchronization_boundary(
        &self,
        root: &Path,
        owner: &RemoteReservation,
    ) -> Result<(), SynchronizationError> {
        decision(self.check_synchronization_requests(root, owner)?)
    }
    fn synchronization_point(
        &self,
        root: &Path,
        owner: &RemoteReservation,
        point: RemoteOperationSafePoint,
        observer: &mut dyn SynchronizationObserver,
    ) -> Result<(), SynchronizationError> {
        #[cfg(test)]
        super::observation_tests::checkpoint(point);
        // The observer's request goes the way a request from outside
        // goes: it is recorded, and the safe point below honors it. It
        // is recorded only for the executor that still owns the
        // operation, so one that was fenced cannot stop its successor.
        match observer.safe_point(point) {
            SafePointRequest::Continue => {}
            SafePointRequest::Cancel => {
                self.request_synchronization_cancellation(root, owner)?;
            }
            SafePointRequest::Stop => return Err(SynchronizationError::RecoveryRequired),
        }
        decision(self.remote_safe_point(root, owner, point)?)
    }
    fn inspect_synchronization_local(
        &self,
        root: &Path,
        primary: &str,
        target: &SynchronizationTarget,
    ) -> Result<git2::Oid, SynchronizationError> {
        let observed = local_oid(&inspected_target(self, root, primary, target)?)?;
        let repository =
            git2::Repository::open(root).map_err(|_| SynchronizationError::RecoveryRequired)?;
        let _lease = repository_lease(&repository, root, RepositoryOperation::RepositorySnapshot)?;
        let current = local_oid(&local_target(self, root, primary, target)?)?;
        if current != observed {
            return Err(SynchronizationError::ExternalChange);
        }
        Ok(current)
    }
    pub(in super::super) fn synchronization_configuration_matches(
        &self,
        root: &Path,
        plan: &RemoteRefPlan,
        expected: &super::observation::ObservationConfiguration,
    ) -> Result<bool, SynchronizationError> {
        self.synchronization_configuration_matches_reading(None, root, plan, expected)
    }

    /// `synchronization_configuration_matches`, its key read during the
    /// remote call `call` on the call's registry connection.
    fn synchronization_configuration_matches_reading(
        &self,
        call: Option<&crate::repository::CallRegistry>,
        root: &Path,
        plan: &RemoteRefPlan,
        expected: &super::observation::ObservationConfiguration,
    ) -> Result<bool, SynchronizationError> {
        let ConfigurationInspection::Valid(config) = read_configuration(root)? else {
            return Ok(false);
        };
        let actual = config.publication_remote.as_ref().and_then(|remote| {
            RemoteRefPlan::from_configuration(remote, &config.primary_branch).ok()
        });
        Ok(actual.as_ref() == Some(plan)
            && self.observation_configuration_reading(call, root, plan)? == *expected)
    }

    /// Bind every authenticated scope to one action snapshot, including after
    /// credentials and safe-point hooks. The adapter pins its actual handle too.
    fn with_synchronization_remote<P: SessionCredentialProvider, T>(
        &self,
        request: VerifySshTransportRequest,
        session: &mut SessionCredentials<P>,
        owner: &RemoteReservation,
        plan: &RemoteRefPlan,
        expected: &super::observation::ObservationConfiguration,
        operation: impl FnOnce(
            &mut crate::repository::transport::AuthenticatedSshRemote<'_, '_>,
        ) -> Result<T, SshTransportError>,
    ) -> Result<T, SynchronizationError> {
        self.with_scoped_action_remote(
            request,
            session,
            plan,
            expected,
            |root| self.synchronization_boundary(root, owner),
            operation,
        )
    }

    /// Whether the publication remote's primary shows the ticket `item`
    /// closed, as of a fetch of that one ref into its tracking ref. The
    /// fetch holds no reservation and changes no local branch. A repository
    /// with no publication remote shows nothing. Any failure of the fetch is
    /// the caller's to read as "could not tell".
    pub(in super::super) fn remote_primary_closes_ticket<P: SessionCredentialProvider>(
        &self,
        root: &Path,
        item: &crate::canonical::ItemId,
        session: &mut SessionCredentials<P>,
    ) -> Result<bool, SynchronizationError> {
        // Publication off asks nothing of the remote, and a setting that
        // cannot be read is not read as on.
        if !matches!(
            self.registration_publication(root),
            Ok(Some(crate::repository::Publication::On) | None)
        ) {
            return Ok(false);
        }
        let ConfigurationInspection::Valid(config) = read_configuration(root)? else {
            return Ok(false);
        };
        let Some(remote) = config.publication_remote.as_deref() else {
            return Ok(false);
        };
        let plan = RemoteRefPlan::from_configuration(remote, &config.primary_branch)
            .map_err(|_| SynchronizationError::RecoveryRequired)?;
        let expected = self.observation_configuration(root, &plan)?;
        self.with_scoped_action_remote(
            VerifySshTransportRequest {
                root: root.to_owned(),
                direction: SshDirection::Fetch,
                approval: None,
            },
            session,
            &plan,
            &expected,
            |_| Ok(()),
            |r| r.fetch_exact(&plan, &SynchronizationTarget::Primary),
        )?;
        let repository =
            git2::Repository::open(root).map_err(|_| SynchronizationError::RecoveryRequired)?;
        let Ok(tip) = repository.refname_to_id(plan.primary().tracking_ref()) else {
            return Ok(false);
        };
        Ok(prepare::primary_holds_closure(
            &repository,
            tip,
            &crate::repository::closure::observe::ticket_path(item),
        )?)
    }

    /// `with_synchronization_remote`, for a call whose operation runs more
    /// than one step on the call's connection: see `with_scoped_action_call`.
    fn with_synchronization_call<P: SessionCredentialProvider, T>(
        &self,
        request: VerifySshTransportRequest,
        session: &mut SessionCredentials<P>,
        owner: &RemoteReservation,
        plan: &RemoteRefPlan,
        expected: &super::observation::ObservationConfiguration,
        operation: impl FnOnce(
            &mut crate::repository::transport::AuthenticatedSshRemote<'_, '_>,
            &ActionChecks<'_>,
        ) -> Result<Result<T, SynchronizationError>, SshTransportError>,
    ) -> Result<T, SynchronizationError> {
        self.with_scoped_action_call(
            request,
            session,
            plan,
            expected,
            &|root| self.synchronization_boundary(root, owner),
            operation,
        )
    }

    /// `remote_safe_point`, with `capture` run in the transaction that
    /// acknowledges the point, once it has: a lifecycle's own write that must
    /// land with the point's outcome, or never. It adds no rule of its own.
    pub(in super::super) fn remote_safe_point_then<T>(
        &self,
        root: &Path,
        owner: &RemoteReservation,
        point: RemoteOperationSafePoint,
        capture: impl FnOnce(
            &rusqlite::Transaction<'_>,
            i64,
            RemoteSafePointOutcome,
        ) -> Result<T, RepositoryError>,
    ) -> Result<T, RepositoryError> {
        self.remote_safe_point_with(root, owner, point, capture)
    }

    /// Shared authenticated action fence. The caller supplies its own owned
    /// boundary; synchronization and promotion keep their distinct journals.
    pub(in super::super) fn with_scoped_action_remote<P: SessionCredentialProvider, T>(
        &self,
        request: VerifySshTransportRequest,
        session: &mut SessionCredentials<P>,
        plan: &RemoteRefPlan,
        expected: &super::observation::ObservationConfiguration,
        boundary: impl Fn(&Path) -> Result<(), SynchronizationError>,
        operation: impl FnOnce(
            &mut crate::repository::transport::AuthenticatedSshRemote<'_, '_>,
        ) -> Result<T, SshTransportError>,
    ) -> Result<T, SynchronizationError> {
        self.with_scoped_action_call(
            request,
            session,
            plan,
            expected,
            &boundary,
            |remote, checks| {
                let result = operation(remote)?;
                Ok(checks.after(remote)?.map(|()| result))
            },
        )
    }

    /// The fence of `with_scoped_action_remote`, for an operation that makes
    /// its own checks after what it transfers. The call checks the boundary
    /// and the action snapshot before it connects and, on the connection,
    /// `checks.before`; the operation then runs `checks.after` after each
    /// step whose result it goes on to use, as a call of its own would after
    /// it. An `Err` answer of the operation is the call's answer as it is.
    fn with_scoped_action_call<P: SessionCredentialProvider, T>(
        &self,
        request: VerifySshTransportRequest,
        session: &mut SessionCredentials<P>,
        plan: &RemoteRefPlan,
        expected: &super::observation::ObservationConfiguration,
        boundary: &dyn Fn(&Path) -> Result<(), SynchronizationError>,
        operation: impl FnOnce(
            &mut crate::repository::transport::AuthenticatedSshRemote<'_, '_>,
            &ActionChecks<'_>,
        ) -> Result<Result<T, SynchronizationError>, SshTransportError>,
    ) -> Result<T, SynchronizationError> {
        boundary(&request.root)?;
        if !self.synchronization_configuration_matches(&request.root, plan, expected)? {
            return Err(SynchronizationError::ExternalChange);
        }
        let expectation = expected
            .transport_expectation(request.direction)
            .ok_or(SynchronizationError::RecoveryRequired)?;
        let root = request.root.clone();
        let checks = ActionChecks {
            service: self,
            root: &root,
            plan,
            expected,
            expectation: &expectation,
            boundary,
        };
        #[cfg(test)]
        crate::repository::transport::operation_tests::checkpoint(
            crate::repository::transport::operation_tests::Checkpoint::ActionSnapshotChecked,
        );
        self.with_authenticated_remote_expected(request, session, &expectation, |remote| {
            if let Err(error) = checks.before(remote)? {
                return Ok(Err(error));
            }
            operation(remote, &checks)
        })?
    }

    pub(super) fn inspect_conflict_target(
        root: &Path,
        target: &SynchronizationTarget,
    ) -> Result<git2::Repository, SynchronizationError> {
        let ConfigurationInspection::Valid(config) = read_configuration(root)? else {
            return Err(SynchronizationError::RecoveryRequired);
        };
        materialized_target(root, &config.primary_branch, target)
            .map_err(|_| SynchronizationError::ExternalChange)
    }

    fn conflict_configuration(root: &Path) -> Result<[u8; 32], SynchronizationError> {
        let bytes = crate::repository::read_configuration_bytes(root)
            .ok()
            .flatten()
            .ok_or(SynchronizationError::RecoveryRequired)?;
        Ok(*blake3::hash(&bytes).as_bytes())
    }

    /// Classify from immutable index entries, never marker text or a worktree
    /// path. This is intentionally conservative: any path, mode, encoding, or
    /// canonical identity ambiguity makes the whole merge external-only.
    fn classify_conflict_entry(
        repository: &git2::Repository,
        conflict: &git2::IndexConflict,
    ) -> merge::ConflictCandidate {
        validate::classify_conflict_entry(repository, conflict)
    }

    fn validates_resolution_sides(
        repository: &git2::Repository,
        token: &merge::ConflictPathToken,
        primary_side: Option<git2::Oid>,
        bytes: &[u8],
    ) -> Result<bool, SynchronizationError> {
        validate::validates_resolution_sides(
            repository,
            &token.path,
            [token.base, token.local, token.incoming],
            primary_side,
            bytes,
        )
        .map_err(Into::into)
    }

    /// Validate the prospective merged canonical context without a common-Git
    /// lease. The live index supplies every Git-selected non-conflict entry;
    /// callers supply only the observed conflict replacements.
    fn validates_prospective_context(
        repository: &git2::Repository,
        replacements: &std::collections::BTreeMap<
            u32,
            (&merge::ConflictPathToken, &merge::RedactedConflictBytes),
        >,
    ) -> Result<bool, SynchronizationError> {
        let sources = replacements
            .values()
            .map(|(token, bytes)| validate::ResolutionSource {
                path: &token.path,
                sides: [token.base, token.local, token.incoming],
                bytes: bytes.bytes(),
            })
            .collect::<Vec<_>>();
        validate::validates_prospective_context(repository, &sources).map_err(Into::into)
    }

    /// An external repair is a whole committed merge, including unsupported
    /// code conflicts. Read only its ODB tree; never stage external code or
    /// interpret a subject/authoring journal as commit authority.
    fn validates_external_integration(
        repository: &git2::Repository,
        step: &state::IntegrationStepEvidence,
        primary_side: Option<git2::Oid>,
        candidate: git2::Oid,
    ) -> Result<bool, SynchronizationError> {
        validate::validates_external_integration(
            repository,
            step.intent.local_oid,
            step.intent.incoming_oid,
            primary_side,
            candidate,
        )
        .map_err(Into::into)
    }

    pub(in super::super) fn canonical_tree_sources(
        repository: &git2::Repository,
        tree: &git2::Tree<'_>,
    ) -> Result<CanonicalTreeSnapshot, SynchronizationError> {
        validate::canonical_tree_sources(repository, tree).map_err(Into::into)
    }

    /// The primary side of a recorded synchronization's window, for the
    /// closure rule of the validators (R-12): given only in a ticket
    /// context's pinned window, none for a primary target or window zero.
    pub(in super::super) fn synchronization_primary_side(
        &self,
        root: &Path,
        operation_id: OperationId,
        window_number: u32,
    ) -> Result<Option<git2::Oid>, SynchronizationError> {
        state::with_transaction(self, root, |tx, id| {
            let record = state::read_operation(tx, id, operation_id)?
                .ok_or_else(state::recovery_required)?;
            state::window_primary_side(tx, &record, window_number)
        })
        .map_err(Into::into)
    }

    /// Inspect only the exact conflict retained by this synchronization. This
    /// reads actual Git state and never treats a foreign merge as owned.
    pub fn inspect_synchronization_recovery(
        &self,
        root: &Path,
        operation_id: OperationId,
    ) -> Result<SynchronizationConflictInspection, SynchronizationError> {
        let (_, root) = canonical_repository_root(root, RepositoryOperation::RepositorySnapshot)?;
        let record = state::with_transaction(self, &root, |tx, id| {
            state::read_operation(tx, id, operation_id)
        })?
        .ok_or(SynchronizationError::RecoveryRequired)?;
        let target = match record.target.action() {
            RemoteOperationAction::SynchronizePrimary => SynchronizationTarget::Primary,
            RemoteOperationAction::SynchronizeContext => {
                let (kind, item_id) = record.target.item().ok_or_else(state::recovery_required)?;
                SynchronizationTarget::Context {
                    kind,
                    item_id: item_id.clone(),
                }
            }
            _ => return Err(SynchronizationError::RecoveryRequired),
        };
        // State reads are bounded to this operation; exactly one retained
        // conflict-pending child is required for an inspectable conflict.
        let step = state::with_transaction(self, &root, |tx, _| {
            let mut pending = None;
            let window = state::latest_integration_window(tx, &record)?;
            for ordinal in 0..=1 {
                if let Some(step) =
                    state::integration_step_in_window(tx, record.id, window.number, ordinal)?
                    && matches!(
                        step.phase,
                        state::IntegrationStepPhase::ConflictPending
                            | state::IntegrationStepPhase::ResolutionPrepared
                            | state::IntegrationStepPhase::CommitPrepared
                    )
                {
                    if pending.is_some() {
                        return Err(state::recovery_required());
                    }
                    pending = Some((ordinal, step));
                }
            }
            pending.ok_or_else(state::recovery_required)
        })?;
        let (ordinal, step) = step;
        let mut repository = Self::inspect_conflict_target(&root, &target)?;
        let _lease = repository_lease(&repository, &root, RepositoryOperation::RepositorySnapshot)?;
        let head = local_oid(&repository)?;
        let fingerprint =
            integration_conflict_digest(&mut repository, step.window_number, ordinal)?;
        if head != step.intent.local_oid
            || fingerprint
                != step
                    .conflict_digest
                    .ok_or(SynchronizationError::RecoveryRequired)?
        {
            return Err(SynchronizationError::ExternalChange);
        }
        let configuration = Self::conflict_configuration(&root)?;
        let observation = merge::ConflictObservation {
            operation_id,
            window_number: step.window_number,
            ordinal,
            fingerprint,
            head,
            configuration,
            root: root.clone(),
        };
        let index = repository
            .index()
            .map_err(|_| SynchronizationError::RecoveryRequired)?;
        let mut tokens = Vec::new();
        let mut candidates = Vec::new();
        for (entry_ordinal, conflict) in index
            .conflicts()
            .map_err(|_| SynchronizationError::RecoveryRequired)?
            .enumerate()
        {
            let conflict = conflict.map_err(|_| SynchronizationError::RecoveryRequired)?;
            let entry = conflict
                .our
                .as_ref()
                .or(conflict.their.as_ref())
                .or(conflict.ancestor.as_ref())
                .ok_or(SynchronizationError::RecoveryRequired)?;
            candidates.push(Self::classify_conflict_entry(&repository, &conflict));
            tokens.push(merge::ConflictPathToken {
                observation: observation.clone(),
                ordinal: entry_ordinal as u32,
                path: entry.path.clone(),
                base: conflict.ancestor.as_ref().map(|entry| entry.id),
                base_mode: conflict.ancestor.as_ref().map(|entry| entry.mode),
                local: conflict.our.as_ref().map(|entry| entry.id),
                local_mode: conflict.our.as_ref().map(|entry| entry.mode),
                incoming: conflict.their.as_ref().map(|entry| entry.id),
                incoming_mode: conflict.their.as_ref().map(|entry| entry.mode),
            });
        }
        let eligibility = merge::conflict_eligibility(&candidates);
        let paths = tokens
            .into_iter()
            .map(|token| SynchronizationConflictPath { token, eligibility })
            .collect();
        Ok(SynchronizationConflictInspection {
            operation_id,
            target,
            stage: stage_name(step.intent.stage),
            local_parent: step.intent.local_oid,
            incoming_parent: step.intent.incoming_oid,
            observation,
            paths,
        })
    }

    /// Explicitly read the three Git index sides for an inspection-issued token.
    /// Every optimistic precondition is re-observed first; no content is saved.
    pub fn read_synchronization_conflict(
        &self,
        token: &merge::ConflictPathToken,
    ) -> Result<EphemeralSynchronizationConflictSides, SynchronizationError> {
        let inspection = self.inspect_synchronization_recovery(
            &token.observation.root,
            token.observation.operation_id,
        )?;
        if inspection.observation != token.observation
            || !inspection.paths.iter().any(|path| path.token == *token)
        {
            return Err(SynchronizationError::ExternalChange);
        }
        let safe_path = std::str::from_utf8(&token.path).ok().filter(|path| {
            !path.is_empty()
                && std::path::Path::new(path)
                    .components()
                    .all(|component| matches!(component, std::path::Component::Normal(_)))
        });
        if safe_path.is_none()
            || [token.base_mode, token.local_mode, token.incoming_mode]
                .into_iter()
                .flatten()
                .any(|mode| mode != 0o100644)
        {
            return Err(SynchronizationError::ExternalResolutionRequired {
                target: inspection.target,
                operation_id: token.observation.operation_id,
            });
        }
        let mut repository =
            Self::inspect_conflict_target(&token.observation.root, &inspection.target)?;
        let _lease = repository_lease(
            &repository,
            &token.observation.root,
            RepositoryOperation::RepositorySnapshot,
        )?;
        if local_oid(&repository)? != token.observation.head
            || Self::conflict_configuration(&token.observation.root)?
                != token.observation.configuration
            || integration_conflict_digest(
                &mut repository,
                token.observation.window_number,
                token.observation.ordinal,
            )? != token.observation.fingerprint
        {
            return Err(SynchronizationError::ExternalChange);
        }
        let read = |oid: Option<git2::Oid>| -> Result<Option<merge::RedactedConflictBytes>, SynchronizationError> {
            oid.map(|oid| {
                let blob = repository.find_blob(oid).map_err(|_| SynchronizationError::RecoveryRequired)?;
                if blob.is_binary() {
                    return Err(SynchronizationError::ExternalResolutionRequired {
                        target: inspection.target.clone(),
                        operation_id: token.observation.operation_id,
                    });
                }
                Ok(merge::RedactedConflictBytes::from_bytes(blob.content().to_vec()))
            }).transpose()
        };
        // Current worktree bytes are deliberately unavailable: a path-based
        // read could follow a post-inspection symlink. The three immutable index
        // stages above are the complete safe inspection surface.
        let sides = EphemeralSynchronizationConflictSides {
            base: read(token.base)?,
            local: read(token.local)?,
            incoming: read(token.incoming)?,
            current: None,
        };
        if [&sides.base, &sides.local, &sides.incoming]
            .into_iter()
            .flatten()
            .any(|bytes| std::str::from_utf8(bytes.bytes()).is_err())
        {
            return Err(SynchronizationError::ExternalResolutionRequired {
                target: inspection.target,
                operation_id: token.observation.operation_id,
            });
        }
        Ok(sides)
    }

    fn reconcile_resolution_candidate(
        &self,
        root: &Path,
        request: &merge::ResolveSynchronizationRequest,
    ) -> Result<Option<merge::ResolveSynchronizationOutcome>, SynchronizationError> {
        let record = state::with_transaction(self, root, |tx, id| {
            state::read_operation(tx, id, request.synchronization_id)
        })?
        .ok_or(SynchronizationError::RecoveryRequired)?;
        let Some((
            step,
            candidate,
            phase,
            expected_input_digest,
            requires_confirmation,
            expected_paths,
        )) = state::with_transaction(self, root, |tx, _| {
            state::resolution_candidate_for_attempt(tx, &record, request.attempt_id)
        })?
        else {
            return Ok(None);
        };
        if request.observation.window_number != step.window_number
            || request.observation.ordinal != step.intent.ordinal
            || request.observation.operation_id != request.synchronization_id
        {
            return Err(SynchronizationError::RecoveryRequired);
        }
        // Candidate recovery accepts only the immutable, complete request that
        // created this attempt, including its identity confirmation.
        let mut input = blake3::Hasher::new();
        input.update(b"manyhands-resolution-v1\0");
        if requires_confirmation {
            let Some(identity) = &request.identity else {
                return Err(SynchronizationError::RecoveryRequired);
            };
            input.update(identity.confirmation_id.to_string().as_bytes());
            input.update(identity.identity.name.as_bytes());
            input.update(identity.identity.email.as_bytes());
        }
        let mut resolutions = request.resolutions.iter().collect::<Vec<_>>();
        resolutions.sort_by_key(|(token, _)| token.ordinal);
        if resolutions.is_empty()
            || resolutions
                .windows(2)
                .any(|pair| pair[0].0.ordinal == pair[1].0.ordinal)
            || resolutions
                .iter()
                .any(|(token, _)| token.observation != request.observation)
        {
            return Err(SynchronizationError::RecoveryRequired);
        }
        if resolutions.len() != expected_paths.len()
            || resolutions.iter().zip(&expected_paths).any(
                |((token, bytes), (ordinal, path_digest, expected_digest, result_digest))| {
                    token.ordinal != *ordinal
                        || blake3::hash(&token.path).as_bytes() != path_digest
                        || conflict_token_digest(token) != *expected_digest
                        || blake3::hash(bytes.bytes()).as_bytes() != result_digest
                },
            )
        {
            return Err(SynchronizationError::RecoveryRequired);
        }
        for (token, bytes) in resolutions {
            input.update(&token.ordinal.to_be_bytes());
            input.update(&token.path);
            input.update(&conflict_token_digest(token));
            input.update(bytes.bytes());
        }
        if *input.finalize().as_bytes() != expected_input_digest {
            return Err(SynchronizationError::RecoveryRequired);
        }
        let target = state::synchronization_target(&record.target)
            .ok_or(SynchronizationError::RecoveryRequired)?;
        let ConfigurationInspection::Valid(config) = read_configuration(root)? else {
            return Err(SynchronizationError::RecoveryRequired);
        };
        let Some(remote) = config.publication_remote.as_deref() else {
            return Err(SynchronizationError::RecoveryRequired);
        };
        let plan = RemoteRefPlan::from_configuration(remote, &config.primary_branch)
            .map_err(|_| SynchronizationError::RecoveryRequired)?;
        let operation_target = target.operation_target(&plan);
        let repository = Self::inspect_conflict_target(root, &target)?;
        // Retained candidates from an earlier process/version receive the same
        // all-side invariant gate before index/ref/retirement effects.
        let primary_side = self.synchronization_primary_side(
            root,
            request.synchronization_id,
            step.window_number,
        )?;
        for (token, bytes) in &request.resolutions {
            if !Self::validates_resolution_sides(&repository, token, primary_side, bytes.bytes())? {
                return Ok(Some(merge::ResolveSynchronizationOutcome::ValidationFailed));
            }
        }
        #[cfg(any(unix, windows))]
        let mut ref_snapshot = RefLogSnapshot::read(&repository)?;
        let mut lease =
            repository_lease(&repository, root, RepositoryOperation::RepositorySnapshot)?;
        if foreign_resolution_metadata_present(&repository) {
            return Err(SynchronizationError::ExternalChange);
        }
        let owner = match self.reacquire_synchronization_conflict_in_window(
            root,
            request.synchronization_id,
            &operation_target,
            request.observation.window_number,
            request.observation.ordinal,
            request.observation.fingerprint,
        )? {
            RemoteReservationOutcome::Reserved(owner) => owner,
            RemoteReservationOutcome::Busy => return Err(SynchronizationError::Busy),
            _ => return Err(SynchronizationError::RecoveryRequired),
        };
        if Self::conflict_configuration(root)? != request.observation.configuration {
            return Err(SynchronizationError::ExternalChange);
        }
        #[cfg(any(unix, windows))]
        refuse_ambiguous_resolution_backend_locks(&repository)?;
        let mut index_lock =
            ResolutionIndexLock::acquire(&repository, self, root, &owner, request.attempt_id)?;
        #[cfg(any(unix, windows))]
        index_lock.metadata_matches(phase == "applied")?;
        let current_head = local_oid(&repository)?;
        #[cfg(any(unix, windows))]
        let ref_proof = {
            ref_snapshot.revalidate(&repository)?;
            let commit = repository
                .find_commit(candidate)
                .map_err(|_| SynchronizationError::RecoveryRequired)?;
            index_lock.bind_ref_transition(
                RefLogContext {
                    service: self,
                    root,
                    owner: &owner,
                    request,
                    input: expected_input_digest,
                },
                candidate,
                &ref_snapshot,
                &resolution_ref_signature(&commit)?,
            )?
        };
        #[cfg(any(unix, windows))]
        if (current_head == candidate
            && !ref_snapshot.matches(
                ref_proof
                    .intended
                    .as_ref()
                    .ok_or(SynchronizationError::RecoveryRequired)?,
            ))
            || (current_head == step.intent.local_oid && !ref_snapshot.matches(&ref_proof.baseline))
        {
            return Err(SynchronizationError::RecoveryRequired);
        }
        if current_head != candidate {
            if phase != "candidate_prepared" || current_head != step.intent.local_oid {
                return Err(SynchronizationError::ExternalChange);
            }
            #[cfg(any(unix, windows))]
            if index_lock.artifact.output.is_none() {
                // A recorded candidate never re-enters candidate creation or
                // identity preflight. Rebuild only its private index preparation.
                let commit = repository
                    .find_commit(candidate)
                    .map_err(|_| SynchronizationError::RecoveryRequired)?;
                let tree = commit
                    .tree()
                    .map_err(|_| SynchronizationError::RecoveryRequired)?;
                let mut index = index_lock.authoritative_index()?;
                if !only_resolution_paths_are_dirty(&repository, &request.resolutions)? {
                    return Err(SynchronizationError::ExternalChange);
                }
                for (token, bytes) in &request.resolutions {
                    let relative = Path::new(
                        std::str::from_utf8(&token.path)
                            .map_err(|_| SynchronizationError::RecoveryRequired)?,
                    );
                    let entry = tree
                        .get_path(relative)
                        .map_err(|_| SynchronizationError::RecoveryRequired)?;
                    let workdir = repository
                        .workdir()
                        .ok_or(SynchronizationError::RecoveryRequired)?;
                    if entry.filemode() != 0o100644
                        || repository
                            .find_blob(entry.id())
                            .map_err(|_| SynchronizationError::RecoveryRequired)?
                            .content()
                            != bytes.bytes()
                        || owned_result_digest(workdir, relative)?
                            != *blake3::hash(bytes.bytes()).as_bytes()
                    {
                        return Err(SynchronizationError::ExternalChange);
                    }
                    for stage in 1..=3 {
                        index
                            .remove(relative, stage)
                            .map_err(|_| SynchronizationError::RecoveryRequired)?;
                    }
                    index
                        .add(&git2::IndexEntry {
                            ctime: git2::IndexTime::new(0, 0),
                            mtime: git2::IndexTime::new(0, 0),
                            dev: 0,
                            ino: 0,
                            mode: 0o100644,
                            uid: 0,
                            gid: 0,
                            file_size: bytes.bytes().len() as u32,
                            id: entry.id(),
                            flags: 0,
                            flags_extended: 0,
                            path: token.path.clone(),
                        })
                        .map_err(|_| SynchronizationError::RecoveryRequired)?;
                }
                if index.has_conflicts()
                    || index
                        .write_tree_to(&repository)
                        .map_err(|_| SynchronizationError::RecoveryRequired)?
                        != tree.id()
                    || commit.parent_count() != 2
                    || commit.parent_id(0).ok() != Some(step.intent.local_oid)
                    || commit.parent_id(1).ok() != Some(step.intent.incoming_oid)
                {
                    return Err(SynchronizationError::ExternalChange);
                }
                index_lock.persist(
                    &mut index,
                    &repository,
                    self,
                    root,
                    &owner,
                    request.attempt_id,
                )?;
            }
            #[cfg(any(unix, windows))]
            index_lock.install_prepared()?;
            let commit = repository
                .find_commit(candidate)
                .map_err(|_| SynchronizationError::RecoveryRequired)?;
            let mut index = repository
                .index()
                .map_err(|_| SynchronizationError::RecoveryRequired)?;
            index
                .read(true)
                .map_err(|_| SynchronizationError::RecoveryRequired)?;
            if index.has_conflicts()
                || index
                    .write_tree_to(&repository)
                    .map_err(|_| SynchronizationError::RecoveryRequired)?
                    != commit.tree_id()
                || commit.parent_count() != 2
                || commit.parent_id(0).ok() != Some(step.intent.local_oid)
                || commit.parent_id(1).ok() != Some(step.intent.incoming_oid)
                || Self::conflict_configuration(root)? != request.observation.configuration
            {
                return Err(SynchronizationError::ExternalChange);
            }
            for (token, bytes) in &request.resolutions {
                let relative = Path::new(
                    std::str::from_utf8(&token.path)
                        .map_err(|_| SynchronizationError::RecoveryRequired)?,
                );
                let workdir = repository
                    .workdir()
                    .ok_or(SynchronizationError::RecoveryRequired)?;
                if owned_result_digest(workdir, relative)?
                    != *blake3::hash(bytes.bytes()).as_bytes()
                {
                    return Err(SynchronizationError::ExternalChange);
                }
            }
            let mut options = resolution_status_options();
            if repository
                .statuses(Some(&mut options))
                .map_err(|_| SynchronizationError::RecoveryRequired)?
                .iter()
                .any(|entry| {
                    entry.status().intersects(
                        git2::Status::WT_NEW
                            | git2::Status::WT_MODIFIED
                            | git2::Status::WT_DELETED
                            | git2::Status::WT_TYPECHANGE
                            | git2::Status::WT_RENAMED
                            | git2::Status::CONFLICTED,
                    )
                })
            {
                return Err(SynchronizationError::ExternalChange);
            }
            index_lock.persisted_images_match()?;
            let name = repository
                .head()
                .map_err(|_| SynchronizationError::RecoveryRequired)?
                .name()
                .ok_or(SynchronizationError::RecoveryRequired)?
                .to_owned();
            #[cfg(any(unix, windows))]
            {
                if name != ref_snapshot.branch {
                    return Err(SynchronizationError::RecoveryRequired);
                }
                apply_resolution_ref(
                    &repository,
                    RefLogContext {
                        service: self,
                        root,
                        owner: &owner,
                        request,
                        input: expected_input_digest,
                    },
                    candidate,
                    &ref_snapshot,
                    &ref_proof,
                )?;
                // Full image hashing stays outside the short common-Git lease;
                // the reservation and stable sentinel continue fencing writers.
                drop(lease);
                #[cfg(test)]
                run_resolution_index_hook(&RESOLUTION_REF_REFRESH_HOOK, root);
                ref_snapshot = RefLogSnapshot::read(&repository)?;
                lease =
                    repository_lease(&repository, root, RepositoryOperation::RepositorySnapshot)?;
            }
            #[cfg(not(any(unix, windows)))]
            {
                let _ = name;
                return Err(SynchronizationError::RecoveryRequired);
            }
        }
        #[cfg(any(unix, windows))]
        {
            ref_snapshot.validate_final_proof(&repository, &ref_proof, candidate)?;
            index_lock.installed_image_matches()?;
            index_lock.metadata_matches(phase == "applied")?;
        }
        if foreign_resolution_metadata_present(&repository) {
            return Err(SynchronizationError::ExternalChange);
        }
        let _held_lease = lease;
        let commit = repository
            .find_commit(candidate)
            .map_err(|_| SynchronizationError::RecoveryRequired)?;
        let mut candidate_status_options = resolution_status_options();
        let candidate_dirty = repository
            .statuses(Some(&mut candidate_status_options))
            .map_err(|_| SynchronizationError::RecoveryRequired)?
            .iter()
            .any(|entry| !entry.status().is_ignored());
        if commit.parent_count() != 2
            || commit
                .parent_id(0)
                .map_err(|_| SynchronizationError::RecoveryRequired)?
                != step.intent.local_oid
            || commit
                .parent_id(1)
                .map_err(|_| SynchronizationError::RecoveryRequired)?
                != step.intent.incoming_oid
            || repository
                .index()
                .map_err(|_| SynchronizationError::RecoveryRequired)?
                .has_conflicts()
            || candidate_dirty
        {
            return Err(SynchronizationError::ExternalChange);
        }
        let tree = commit
            .tree()
            .map_err(|_| SynchronizationError::RecoveryRequired)?;
        if request.resolutions.is_empty()
            || request.resolutions.iter().any(|(token, bytes)| {
                token.observation != request.observation
                    || tree
                        .get_path(Path::new(
                            std::str::from_utf8(&token.path).unwrap_or_default(),
                        ))
                        .ok()
                        .and_then(|entry| repository.find_blob(entry.id()).ok())
                        .is_none_or(|blob| blob.content() != bytes.bytes())
            })
        {
            return Err(SynchronizationError::RecoveryRequired);
        }
        let tree_id = tree.id();
        drop(tree);
        drop(commit);
        #[cfg(any(unix, windows))]
        refuse_ambiguous_resolution_backend_locks(&repository)?;
        #[cfg(any(unix, windows))]
        {
            sync_resolution_candidate(&repository, candidate, &request.resolutions)?;
            ref_snapshot.storage_barrier(&repository)?;
            ref_snapshot.validate_final_proof(&repository, &ref_proof, candidate)?;
        }
        self.advance_synchronization_resolution_ref_effect(
            root,
            &owner,
            request.attempt_id,
            "observed",
        )?;
        if phase == "candidate_prepared" {
            self.observe_synchronization_resolution_checkpoint(
                root,
                &owner,
                request.attempt_id,
                candidate,
                tree_id,
            )?;
            self.check_failure(
                FailurePoint::ResolutionAfterCheckpointObservation,
                RepositoryOperation::RepositorySnapshot,
                root,
            )?;
        }
        self.check_failure(
            FailurePoint::ResolutionBeforeMetadataRetirement,
            RepositoryOperation::RepositorySnapshot,
            root,
        )?;
        #[cfg(any(unix, windows))]
        if index_lock.artifact.phase == "published" {
            index_lock.retire_metadata()?;
        } else {
            // Release intent is reachable only after every metadata member is absent.
            if RESOLUTION_MERGE_MEMBERS
                .iter()
                .any(|name| repository.path().join(name).exists())
            {
                return Err(SynchronizationError::ExternalChange);
            }
        }
        index_lock.retire(self, root, &owner, request.attempt_id)?;
        self.check_failure(
            FailurePoint::ResolutionAfterIndexLockRetirement,
            RepositoryOperation::RepositorySnapshot,
            root,
        )?;
        self.finalize_synchronization_resolution(root, &owner, request.attempt_id, candidate)?;
        Ok(Some(
            merge::ResolveSynchronizationOutcome::LocalCheckpointComplete {
                commit_oid: candidate,
            },
        ))
    }

    /// Resolve an observed, all-canonical conflict without transport or
    /// publication. The caller must explicitly restart synchronization later.
    pub fn resolve_synchronization(
        &self,
        request: merge::ResolveSynchronizationRequest,
    ) -> Result<merge::ResolveSynchronizationOutcome, SynchronizationError> {
        let (_, root) =
            canonical_repository_root(&request.root, RepositoryOperation::RepositorySnapshot)?;
        if root != request.observation.root
            || request.synchronization_id != request.observation.operation_id
        {
            return Ok(merge::ResolveSynchronizationOutcome::StaleObservation);
        }
        if let Some(outcome) = self.reconcile_resolution_candidate(&root, &request)? {
            return Ok(outcome);
        }
        let inspection =
            self.inspect_synchronization_recovery(&root, request.synchronization_id)?;
        if inspection.observation != request.observation {
            return Ok(merge::ResolveSynchronizationOutcome::StaleObservation);
        }
        // A current observation of a set with any unsupported entry can never
        // be resolved here: say so, rather than a category that invites an
        // identical retry. Still before any write or attempt row.
        if inspection
            .paths
            .iter()
            .any(|path| path.eligibility != merge::ConflictEligibility::EligibleCanonical)
        {
            return Err(SynchronizationError::ExternalResolutionRequired {
                target: inspection.target,
                operation_id: request.synchronization_id,
            });
        }
        // No dedicated partial-set outcome exists; an incomplete submission
        // for a current, eligible set stays in the stale category.
        if request.resolutions.len() != inspection.paths.len() {
            return Ok(merge::ResolveSynchronizationOutcome::StaleObservation);
        }
        let preflight_repository = Self::inspect_conflict_target(&root, &inspection.target)?;
        let primary_side = self.synchronization_primary_side(
            &root,
            request.synchronization_id,
            request.observation.window_number,
        )?;
        let mut supplied = std::collections::BTreeMap::new();
        for (token, bytes) in &request.resolutions {
            if token.observation != request.observation
                || inspection.paths.iter().all(|path| path.token != *token)
                || supplied.insert(token.ordinal, (token, bytes)).is_some()
            {
                return Ok(merge::ResolveSynchronizationOutcome::ValidationFailed);
            }
            if !Self::validates_resolution_sides(
                &preflight_repository,
                token,
                primary_side,
                bytes.bytes(),
            )? {
                return Ok(merge::ResolveSynchronizationOutcome::ValidationFailed);
            }
        }
        if supplied.len() != inspection.paths.len()
            || !Self::validates_prospective_context(&preflight_repository, &supplied)?
        {
            return Ok(merge::ResolveSynchronizationOutcome::ValidationFailed);
        }
        // This is deliberately taken before acquiring the durable attempt: a
        // failed local preflight must leave no attempt metadata to resume.
        #[cfg(any(unix, windows))]
        let mut ref_snapshot = RefLogSnapshot::read(&preflight_repository)?;
        let preflight_digest = resolution_preflight(&preflight_repository, &request.resolutions)?;

        let ConfigurationInspection::Valid(config) = read_configuration(&root)? else {
            return Ok(merge::ResolveSynchronizationOutcome::RecoveryRequired);
        };
        let Some(remote) = config.publication_remote.as_deref() else {
            return Ok(merge::ResolveSynchronizationOutcome::RecoveryRequired);
        };
        let plan = RemoteRefPlan::from_configuration(remote, &config.primary_branch)
            .map_err(|_| SynchronizationError::RecoveryRequired)?;
        let target = inspection.target.operation_target(&plan);
        let owner = match self.reacquire_synchronization_conflict_in_window(
            &root,
            request.synchronization_id,
            &target,
            request.observation.window_number,
            request.observation.ordinal,
            request.observation.fingerprint,
        )? {
            RemoteReservationOutcome::Reserved(owner) => owner,
            RemoteReservationOutcome::Busy => return Err(SynchronizationError::Busy),
            _ => return Ok(merge::ResolveSynchronizationOutcome::RecoveryRequired),
        };
        // Fact 71, for a caller that asks: under the conflict's reservation,
        // and before this attempt is recorded, no other attempt of the
        // synchronization is unfinished.
        if request.alone
            && state::with_transaction(self, &root, |tx, id| {
                Ok(state::resolution_view(tx, id, request.synchronization_id)?
                    .is_some_and(|view| view.unfinished_besides(request.attempt_id)))
            })?
        {
            return Ok(merge::ResolveSynchronizationOutcome::RecoveryRequired);
        }
        let mut repository = Self::inspect_conflict_target(&root, &inspection.target)?;
        let lease = repository_lease(&repository, &root, RepositoryOperation::RepositorySnapshot)?;
        #[cfg(any(unix, windows))]
        ref_snapshot.revalidate(&repository)?;
        if local_oid(&repository)? != request.observation.head
            || Self::conflict_configuration(&root)? != request.observation.configuration
            || integration_conflict_digest(
                &mut repository,
                request.observation.window_number,
                request.observation.ordinal,
            )? != request.observation.fingerprint
            || !recorded_merge_index_matches(
                &repository,
                inspection.local_parent,
                inspection.incoming_parent,
            )?
            || !exact_resolution_merge_metadata(&mut repository, inspection.incoming_parent)?
            // Re-read the complete index/status/file preflight while the
            // repository lease is held, before durable intent or any write.
            || resolution_preflight(&repository, &request.resolutions)? != preflight_digest
        {
            return Ok(merge::ResolveSynchronizationOutcome::StaleObservation);
        }
        // Held to what `select_committing_identity` holds a merge's to. That
        // selector can't serve here: a resolution's confirmation is bound to its
        // observation's digest, not to the identity's alone.
        let effective_identity = effective_identity(&repository)?
            .filter(commits_unchanged)
            .map(|identity| (identity.name, identity.email));
        // A caller confirmation is evidence only when no effective repository
        // identity exists. Supplying one beside a valid signature must not
        // alter attempt input, durable bindings, or retry semantics.
        let confirmed_identity = effective_identity
            .is_none()
            .then(|| {
                request.identity.as_ref().filter(|identity| {
                    identity.expected_configuration.0 == request.observation.configuration
                        && commits_unchanged(&identity.identity)
                })
            })
            .flatten();
        let identity = effective_identity.or_else(|| {
            confirmed_identity.map(|identity| {
                (
                    identity.identity.name.clone(),
                    identity.identity.email.clone(),
                )
            })
        });
        let Some(identity) = identity.filter(|(name, email)| !name.is_empty() && !email.is_empty())
        else {
            return Ok(merge::ResolveSynchronizationOutcome::IdentityRequired);
        };
        // The ref-log signer keeps the fixed zero time its proof predicts.
        let signature = git2::Signature::new(&identity.0, &identity.1, &git2::Time::new(0, 0))
            .map_err(|_| SynchronizationError::RecoveryRequired)?;
        #[cfg(any(unix, windows))]
        resolution_signer_digest(&signature)?;
        // Captured once; a retry commits with the time its attempt recorded.
        let now = git2::Signature::now(&identity.0, &identity.1)
            .map_err(|_| SynchronizationError::RecoveryRequired)?
            .when();
        let mut input = blake3::Hasher::new();
        input.update(b"manyhands-resolution-v1\0");
        if let Some(identity) = confirmed_identity {
            input.update(identity.confirmation_id.to_string().as_bytes());
            input.update(identity.identity.name.as_bytes());
            input.update(identity.identity.email.as_bytes());
        }
        let mut path_intents = Vec::new();
        for path in &inspection.paths {
            let (token, result) = supplied
                .get(&path.token.ordinal)
                .expect("validated complete tokens");
            let expected_digest = conflict_token_digest(token);
            let relative = Path::new(
                std::str::from_utf8(&token.path)
                    .map_err(|_| SynchronizationError::RecoveryRequired)?,
            );
            let prewrite_digest = conflict_worktree_digest(
                preflight_repository
                    .workdir()
                    .ok_or(SynchronizationError::RecoveryRequired)?,
                relative,
            )?;
            input.update(&token.ordinal.to_be_bytes());
            input.update(&token.path);
            input.update(&expected_digest);
            input.update(result.bytes());
            path_intents.push(state::ResolutionPathIntent {
                ordinal: token.ordinal,
                path_digest: *blake3::hash(&token.path).as_bytes(),
                expected_digest,
                result_digest: *blake3::hash(result.bytes()).as_bytes(),
                prewrite_digest,
                base_blob_oid: token.base,
                local_blob_oid: token.local,
                incoming_blob_oid: token.incoming,
                mode: 0o100644,
            });
        }
        let identity_confirmation_id = confirmed_identity.map(|identity| identity.confirmation_id);
        if let Some(identity) = confirmed_identity {
            let mut identity_digest = blake3::Hasher::new();
            identity_digest.update(b"manyhands-resolution-identity-v1\0");
            identity_digest.update(identity.identity.name.as_bytes());
            identity_digest.update(identity.identity.email.as_bytes());
            self.prepare_synchronization_identity_confirmation(
                &root,
                &owner,
                &state::IdentityConfirmationIntent {
                    confirmation_id: identity.confirmation_id,
                    input_digest: *identity_digest.finalize().as_bytes(),
                    configuration_digest: request.observation.configuration,
                },
            )?;
            self.begin_synchronization_identity_confirmation_effect(
                &root,
                &owner,
                identity.confirmation_id,
            )?;
            self.observe_synchronization_identity_confirmation_effect(
                &root,
                &owner,
                identity.confirmation_id,
                request.observation.configuration,
            )?;
        }
        let (commit_seconds, commit_offset) = self
            .prepare_synchronization_resolution_attempt_in_window(
                &root,
                &owner,
                request.observation.window_number,
                &state::ResolutionAttemptIntent {
                    attempt_id: request.attempt_id,
                    step_ordinal: request.observation.ordinal,
                    observation_digest: request.observation.fingerprint,
                    input_digest: *input.finalize().as_bytes(),
                    preflight_digest,
                    identity_confirmation_id,
                    commit_time: (now.seconds(), now.offset_minutes()),
                },
                &path_intents,
            )?;
        let commit_signature = git2::Signature::new(
            &identity.0,
            &identity.1,
            &git2::Time::new(commit_seconds, commit_offset),
        )
        .map_err(|_| SynchronizationError::RecoveryRequired)?;
        self.begin_synchronization_resolution_path_effects(&root, &owner, request.attempt_id)?;
        let durable_paths = state::with_transaction(self, &root, |tx, id| {
            let record = state::read_operation(tx, id, request.synchronization_id)?
                .ok_or_else(state::recovery_required)?;
            state::resolution_paths_for_attempt(tx, &record, request.attempt_id)
        })?;
        if durable_paths.len() != inspection.paths.len() {
            return Ok(merge::ResolveSynchronizationOutcome::RecoveryRequired);
        }
        let mut index_lock =
            ResolutionIndexLock::acquire(&repository, self, &root, &owner, request.attempt_id)?;
        #[cfg(any(unix, windows))]
        {
            index_lock.metadata_matches(false)?;
            ref_snapshot.revalidate(&repository)?;
            refuse_ambiguous_resolution_backend_locks(&repository)?;
            index_lock.bind_ref_baseline(
                RefLogContext {
                    service: self,
                    root: &root,
                    owner: &owner,
                    request: &request,
                    input: *input.finalize().as_bytes(),
                },
                &ref_snapshot,
                &signature,
            )?;
        }
        // Git's index.lock now excludes external index writers while every
        // mutable input is checked one final time and through ref application.
        if !recorded_merge_index_matches(
            &repository,
            inspection.local_parent,
            inspection.incoming_parent,
        )? || !only_resolution_paths_are_dirty(&repository, &request.resolutions)?
            || !exact_resolution_merge_metadata(&mut repository, inspection.incoming_parent)?
            || resolution_preflight(&repository, &request.resolutions)? != preflight_digest
        {
            return Ok(merge::ResolveSynchronizationOutcome::StaleObservation);
        }

        let workdir = repository
            .workdir()
            .ok_or(SynchronizationError::RecoveryRequired)?;
        // Reject every third/unsafe image before completing any remaining
        // write in a multi-path attempt; recheck each member at its effect.
        for (path, durable) in inspection.paths.iter().zip(&durable_paths) {
            let (token, result) = supplied
                .get(&path.token.ordinal)
                .expect("validated complete tokens");
            resolution_path_needs_write(workdir, token, result.bytes(), durable)?;
        }
        let mut index = index_lock.authoritative_index()?;
        for (path, durable) in inspection.paths.iter().zip(&durable_paths) {
            let (token, result) = supplied
                .get(&path.token.ordinal)
                .expect("validated complete tokens");
            let relative = std::path::Path::new(
                std::str::from_utf8(&token.path)
                    .map_err(|_| SynchronizationError::RecoveryRequired)?,
            );
            let needs_write = resolution_path_needs_write(workdir, token, result.bytes(), durable)?;
            if needs_write {
                write_owned_document_if_prewrite_digest(
                    workdir,
                    relative,
                    result.bytes(),
                    durable.prewrite_digest,
                    RepositoryOperation::RepositorySnapshot,
                    &root,
                )?;
            }
            if !durable.applied {
                if owned_result_digest(workdir, relative)? != durable.result_digest {
                    return Err(SynchronizationError::ExternalChange);
                }
                // Equality proves only the bound path image, not ownership of
                // its inode or a private artifact. The fenced immutable attempt
                // authorizes observing it without another replacement.
                self.observe_synchronization_resolution_path_effect(
                    &root,
                    &owner,
                    request.attempt_id,
                    token.ordinal,
                )?;
                if needs_write {
                    self.check_failure(
                        FailurePoint::ResolutionAfterPathWrite,
                        RepositoryOperation::RepositorySnapshot,
                        &root,
                    )?;
                }
            }
            resolution::stage_result(&repository, &mut index, &token.path, result.bytes())?;
        }
        if index.has_conflicts() {
            return Ok(merge::ResolveSynchronizationOutcome::RecoveryRequired);
        }
        let tree_oid = index
            .write_tree_to(&repository)
            .map_err(|_| SynchronizationError::RecoveryRequired)?;
        let head = repository
            .head()
            .and_then(|value| value.peel_to_commit())
            .map_err(|_| SynchronizationError::RecoveryRequired)?;
        let incoming = repository
            .find_commit(inspection.incoming_parent)
            .map_err(|_| SynchronizationError::RecoveryRequired)?;
        if head.id() != inspection.local_parent {
            return Ok(merge::ResolveSynchronizationOutcome::StaleObservation);
        }
        let tree = repository
            .find_tree(tree_oid)
            .map_err(|_| SynchronizationError::RecoveryRequired)?;
        // A recorded retry must recreate exactly the same detached candidate.
        // The attempt's recorded time is part of that durable candidate contract.
        let candidate = repository
            .commit(
                None,
                &commit_signature,
                &commit_signature,
                &match &inspection.target {
                    SynchronizationTarget::Primary => "Resolve synchronization primary".to_owned(),
                    SynchronizationTarget::Context { kind, item_id } => format!(
                        "Resolve synchronization {} {item_id}",
                        authoring_kind_segment(kind)
                    ),
                },
                &tree,
                &[&head, &incoming],
            )
            .map_err(|_| SynchronizationError::RecoveryRequired)?;
        #[cfg(any(unix, windows))]
        sync_resolution_candidate(&repository, candidate, &request.resolutions)?;
        self.prepare_synchronization_resolution_candidate(
            &root,
            &owner,
            request.attempt_id,
            candidate,
        )?;
        #[cfg(any(unix, windows))]
        let ref_proof = index_lock.bind_ref_transition(
            RefLogContext {
                service: self,
                root: &root,
                owner: &owner,
                request: &request,
                input: *input.finalize().as_bytes(),
            },
            candidate,
            &ref_snapshot,
            &signature,
        )?;
        self.check_failure(
            FailurePoint::ResolutionAfterCandidatePrepared,
            RepositoryOperation::RepositorySnapshot,
            &root,
        )?;
        let head_ref = repository
            .head()
            .map_err(|_| SynchronizationError::RecoveryRequired)?;
        let Some(name) = head_ref
            .symbolic_target()
            .or_else(|| head_ref.name())
            .map(str::to_owned)
        else {
            return Ok(merge::ResolveSynchronizationOutcome::RecoveryRequired);
        };
        index_lock.persist(
            &mut index,
            &repository,
            self,
            &root,
            &owner,
            request.attempt_id,
        )?;
        #[cfg(test)]
        run_resolution_index_effect_hook(
            repository
                .workdir()
                .ok_or(SynchronizationError::RecoveryRequired)?,
        );
        // The worktree already contains every bound result and the merge's
        // non-conflicting entries. Checkout would rewrite caller paths again.
        // Reload the installed index, then validate without materialization.
        index_lock.persisted_images_match()?;
        let mut installed_index = repository
            .index()
            .map_err(|_| SynchronizationError::RecoveryRequired)?;
        installed_index
            .read(true)
            .map_err(|_| SynchronizationError::RecoveryRequired)?;
        for (token, bytes) in &request.resolutions {
            let relative = Path::new(
                std::str::from_utf8(&token.path)
                    .map_err(|_| SynchronizationError::ExternalChange)?,
            );
            if owned_result_digest(workdir, relative)? != *blake3::hash(bytes.bytes()).as_bytes() {
                return Err(SynchronizationError::ExternalChange);
            }
        }
        let mut options = resolution_status_options();
        if repository
            .statuses(Some(&mut options))
            .map_err(|_| SynchronizationError::RecoveryRequired)?
            .iter()
            .any(|entry| {
                entry.status().intersects(
                    git2::Status::WT_NEW
                        | git2::Status::WT_MODIFIED
                        | git2::Status::WT_DELETED
                        | git2::Status::WT_TYPECHANGE
                        | git2::Status::WT_RENAMED
                        | git2::Status::CONFLICTED,
                )
            })
            || Self::conflict_configuration(&root)? != request.observation.configuration
        {
            return Err(SynchronizationError::ExternalChange);
        }
        #[cfg(any(unix, windows))]
        index_lock.metadata_matches(false)?;
        #[cfg(any(unix, windows))]
        refuse_ambiguous_resolution_backend_locks(&repository)?;
        #[cfg(any(unix, windows))]
        {
            if name != ref_snapshot.branch {
                return Err(SynchronizationError::RecoveryRequired);
            }
            apply_resolution_ref(
                &repository,
                RefLogContext {
                    service: self,
                    root: &root,
                    owner: &owner,
                    request: &request,
                    input: *input.finalize().as_bytes(),
                },
                candidate,
                &ref_snapshot,
                &ref_proof,
            )?;
        }
        #[cfg(not(any(unix, windows)))]
        {
            let _ = name;
            return Err(SynchronizationError::RecoveryRequired);
        }
        index_lock.persisted_images_match()?;
        drop(head_ref);
        self.check_failure(
            FailurePoint::ResolutionAfterRefTransition,
            RepositoryOperation::RepositorySnapshot,
            &root,
        )?;
        drop(lease);
        #[cfg(test)]
        run_resolution_index_hook(&RESOLUTION_REF_REFRESH_HOOK, &root);
        #[cfg(any(unix, windows))]
        {
            ref_snapshot = RefLogSnapshot::read(&repository)?;
        }
        let _lease = repository_lease(&repository, &root, RepositoryOperation::RepositorySnapshot)?;
        #[cfg(any(unix, windows))]
        {
            ref_snapshot.validate_final_proof(&repository, &ref_proof, candidate)?;
        }
        index_lock.persisted_images_match()?;
        #[cfg(any(unix, windows))]
        index_lock.metadata_matches(false)?;
        if foreign_resolution_metadata_present(&repository)
            || Self::conflict_configuration(&root)? != request.observation.configuration
        {
            return Err(SynchronizationError::ExternalChange);
        }
        for (token, bytes) in &request.resolutions {
            let relative = Path::new(
                std::str::from_utf8(&token.path)
                    .map_err(|_| SynchronizationError::ExternalChange)?,
            );
            if owned_result_digest(workdir, relative)? != *blake3::hash(bytes.bytes()).as_bytes() {
                return Err(SynchronizationError::ExternalChange);
            }
        }
        let mut options = resolution_status_options();
        if repository
            .statuses(Some(&mut options))
            .map_err(|_| SynchronizationError::RecoveryRequired)?
            .iter()
            .any(|entry| {
                entry.status().intersects(
                    git2::Status::WT_NEW
                        | git2::Status::WT_MODIFIED
                        | git2::Status::WT_DELETED
                        | git2::Status::WT_TYPECHANGE
                        | git2::Status::WT_RENAMED
                        | git2::Status::CONFLICTED,
                )
            })
        {
            return Err(SynchronizationError::ExternalChange);
        }
        let observed = local_oid(&repository)?;
        let observed_tree = repository
            .head()
            .and_then(|value| value.peel_to_commit())
            .and_then(|commit| commit.tree())
            .map_err(|_| SynchronizationError::RecoveryRequired)?
            .id();
        if observed != candidate || observed_tree != tree_oid {
            return Ok(merge::ResolveSynchronizationOutcome::RecoveryRequired);
        }
        drop(tree);
        drop(incoming);
        drop(head);
        #[cfg(any(unix, windows))]
        refuse_ambiguous_resolution_backend_locks(&repository)?;
        #[cfg(any(unix, windows))]
        {
            ref_snapshot.storage_barrier(&repository)?;
            ref_snapshot.validate_final_proof(&repository, &ref_proof, candidate)?;
        }
        self.advance_synchronization_resolution_ref_effect(
            &root,
            &owner,
            request.attempt_id,
            "observed",
        )?;
        self.observe_synchronization_resolution_checkpoint(
            &root,
            &owner,
            request.attempt_id,
            candidate,
            observed_tree,
        )?;
        self.check_failure(
            FailurePoint::ResolutionAfterCheckpointObservation,
            RepositoryOperation::RepositorySnapshot,
            &root,
        )?;
        // Metadata retirement is deliberately after the durable checkpoint. If
        // this fails, restart reconciliation sees the exact candidate instead
        // of manufacturing another merge.
        self.check_failure(
            FailurePoint::ResolutionBeforeMetadataRetirement,
            RepositoryOperation::RepositorySnapshot,
            &root,
        )?;
        if !exact_resolution_merge_metadata(&mut repository, inspection.incoming_parent)? {
            return Ok(merge::ResolveSynchronizationOutcome::RecoveryRequired);
        }
        index_lock.retire_metadata()?;
        index_lock.retire(self, &root, &owner, request.attempt_id)?;
        self.check_failure(
            FailurePoint::ResolutionAfterIndexLockRetirement,
            RepositoryOperation::RepositorySnapshot,
            &root,
        )?;
        self.check_failure(
            FailurePoint::ResolutionAfterMetadataCleanup,
            RepositoryOperation::RepositorySnapshot,
            &root,
        )?;
        self.finalize_synchronization_resolution(&root, &owner, request.attempt_id, candidate)?;
        Ok(
            merge::ResolveSynchronizationOutcome::LocalCheckpointComplete {
                commit_oid: candidate,
            },
        )
    }

    /// Finishes the resolution attempt `attempt_id` of the synchronization
    /// `synchronization_id`, whose candidate commit is prepared or applied,
    /// from its durable rows alone (R-14, decision 18): no source is
    /// presented and none is stored. `None` for an attempt that has no
    /// candidate yet.
    ///
    /// The library's tokens are rebuilt for `reconcile_resolution_candidate`
    /// only, which checks them against the attempt's recorded window,
    /// ordinal, operation and input digest. Each path is found by hashing
    /// every path of the candidate's tree and matching the recorded path
    /// digest (fact 70), and its bytes are the candidate's blob there; each
    /// side's blob is the one the attempt recorded. The observation's
    /// configuration digest is the live one: it is not stored (fact 31),
    /// and the attempt is bound by its input digest, which holds none.
    pub(crate) fn finish_resolution_attempt(
        &self,
        root: &Path,
        synchronization_id: OperationId,
        attempt_id: OperationId,
    ) -> Result<Option<merge::ResolveSynchronizationOutcome>, SynchronizationError> {
        let (_, root) = canonical_repository_root(root, RepositoryOperation::RepositorySnapshot)?;
        let Some((target, step, candidate, paths)) =
            state::with_transaction(self, &root, |tx, id| {
                let record = state::read_operation(tx, id, synchronization_id)?
                    .ok_or_else(state::recovery_required)?;
                let Some((step, candidate, _, _, requires_confirmation, _)) =
                    state::resolution_candidate_for_attempt(tx, &record, attempt_id)?
                else {
                    return Ok(None);
                };
                // `conflict resolve` never confirms an identity: an attempt
                // that did is no request of its.
                if requires_confirmation {
                    return Err(state::recovery_required());
                }
                let paths = state::resolution_path_records(tx, &record, attempt_id)?;
                Ok(Some((record.target, step, candidate, paths)))
            })?
        else {
            return Ok(None);
        };
        let target =
            state::synchronization_target(&target).ok_or(SynchronizationError::RecoveryRequired)?;
        let repository = Self::inspect_conflict_target(&root, &target)?;
        let tree = repository
            .find_commit(candidate)
            .and_then(|commit| commit.tree())
            .map_err(|_| SynchronizationError::RecoveryRequired)?;
        let mut blobs = Vec::new();
        tree_blobs(&repository, &tree, &[], &mut blobs)?;
        let observation = merge::ConflictObservation {
            operation_id: synchronization_id,
            window_number: step.window_number,
            ordinal: step.intent.ordinal,
            fingerprint: step
                .conflict_digest
                .ok_or(SynchronizationError::RecoveryRequired)?,
            head: step.intent.local_oid,
            configuration: Self::conflict_configuration(&root)?,
            root: root.clone(),
        };
        let mut resolutions = Vec::with_capacity(paths.len());
        for recorded in &paths {
            let (path, blob) = blobs
                .iter()
                .find(|(path, _)| blake3::hash(path).as_bytes() == &recorded.path_digest)
                .ok_or(SynchronizationError::RecoveryRequired)?;
            let bytes = repository
                .find_blob(*blob)
                .map_err(|_| SynchronizationError::RecoveryRequired)?
                .content()
                .to_vec();
            // No side's mode is recorded: `classify_conflict_entry` admits only sides at `100644`.
            let [base, local, incoming] = recorded.sides;
            let mode = |side: Option<git2::Oid>| side.map(|_| 0o100644);
            resolutions.push((
                merge::ConflictPathToken {
                    observation: observation.clone(),
                    ordinal: recorded.ordinal,
                    path: path.clone(),
                    base,
                    base_mode: mode(base),
                    local,
                    local_mode: mode(local),
                    incoming,
                    incoming_mode: mode(incoming),
                },
                merge::RedactedConflictBytes::from_bytes(bytes),
            ));
        }
        drop(tree);
        self.resolve_synchronization(merge::ResolveSynchronizationRequest::new(
            root,
            synchronization_id,
            attempt_id,
            observation,
            resolutions,
            None,
        ))
        .map(Some)
    }

    /// The request that continues the attempt `attempt_id`, which has
    /// written paths and no candidate, for the request that made it, which
    /// presented `sources` again (R-14): the live inspection's observation
    /// and tokens, each path with the source whose digest the attempt
    /// recorded for it. `None` when the live conflict is not the attempt's,
    /// or a recorded result has no such source.
    pub(crate) fn resolution_request_again(
        &self,
        root: &Path,
        synchronization_id: OperationId,
        attempt_id: OperationId,
        sources: &[merge::RedactedConflictBytes],
    ) -> Result<Option<merge::ResolveSynchronizationRequest>, SynchronizationError> {
        let (_, root) = canonical_repository_root(root, RepositoryOperation::RepositorySnapshot)?;
        let paths = state::with_transaction(self, &root, |tx, id| {
            let record = state::read_operation(tx, id, synchronization_id)?
                .ok_or_else(state::recovery_required)?;
            state::resolution_path_records(tx, &record, attempt_id)
        })?;
        let inspection = self.inspect_synchronization_recovery(&root, synchronization_id)?;
        if inspection.paths.len() != paths.len() {
            return Ok(None);
        }
        let mut resolutions = Vec::with_capacity(paths.len());
        for (path, recorded) in inspection.paths.iter().zip(&paths) {
            if path.token.ordinal != recorded.ordinal
                || blake3::hash(&path.token.path).as_bytes() != &recorded.path_digest
            {
                return Ok(None);
            }
            let Some(source) = sources
                .iter()
                .find(|source| blake3::hash(source.bytes()).as_bytes() == &recorded.result_digest)
            else {
                return Ok(None);
            };
            resolutions.push((path.token.clone(), source.clone()));
        }
        Ok(Some(merge::ResolveSynchronizationRequest::new(
            root,
            synchronization_id,
            attempt_id,
            inspection.observation,
            resolutions,
            None,
        )))
    }

    /// Whether every path the attempt `attempt_id` wrote still holds
    /// exactly what it wrote, as its durable rows show and as
    /// `written_paths_unchanged` judges it: the condition under which a new
    /// request may supersede it (decision 18). Read only, under the
    /// repository's lease; nothing is reserved.
    pub(crate) fn resolution_paths_unchanged(
        &self,
        root: &Path,
        synchronization_id: OperationId,
        attempt_id: OperationId,
    ) -> Result<bool, SynchronizationError> {
        let (_, root) = canonical_repository_root(root, RepositoryOperation::RepositorySnapshot)?;
        let paths = state::with_transaction(self, &root, |tx, id| {
            let record = state::read_operation(tx, id, synchronization_id)?
                .ok_or_else(state::recovery_required)?;
            state::resolution_path_records(tx, &record, attempt_id)
        })?;
        let inspection = self.inspect_synchronization_recovery(&root, synchronization_id)?;
        let repository = Self::inspect_conflict_target(&root, &inspection.target)?;
        let _lease = repository_lease(&repository, &root, RepositoryOperation::RepositorySnapshot)?;
        written_paths_unchanged(&repository, &inspection, &paths)
    }

    /// The synchronization's live conflict, and its reservation taken again
    /// in the conflict's window: what a supersede and a close of an attempt
    /// act under.
    fn reserved_conflict(
        &self,
        root: &Path,
        synchronization_id: OperationId,
    ) -> Result<(SynchronizationConflictInspection, RemoteReservation), SynchronizationError> {
        let inspection = self.inspect_synchronization_recovery(root, synchronization_id)?;
        let ConfigurationInspection::Valid(config) = read_configuration(root)? else {
            return Err(SynchronizationError::RecoveryRequired);
        };
        let Some(remote) = config.publication_remote.as_deref() else {
            return Err(SynchronizationError::RecoveryRequired);
        };
        let plan = RemoteRefPlan::from_configuration(remote, &config.primary_branch)
            .map_err(|_| SynchronizationError::RecoveryRequired)?;
        let owner = match self.reacquire_synchronization_conflict_in_window(
            root,
            synchronization_id,
            &inspection.target.operation_target(&plan),
            inspection.observation.window_number,
            inspection.observation.ordinal,
            inspection.observation.fingerprint,
        )? {
            RemoteReservationOutcome::Reserved(owner) => owner,
            RemoteReservationOutcome::Busy => return Err(SynchronizationError::Busy),
            _ => return Err(SynchronizationError::RecoveryRequired),
        };
        Ok((inspection, owner))
    }

    /// Closes the attempt `attempt_id` when it wrote nothing, so that a
    /// refusal of it leaves the conflict as no attempt had begun it (Task 6
    /// review, I1): no path's write was observed, every path holds its
    /// recorded pre-write image, and no native index or ref-log artifact is
    /// retained or bound. `Ok(false)`, with nothing changed, when that cannot
    /// be proved.
    ///
    /// Under the conflict's reservation and the repository's lease, the
    /// paths are proved, and the attempt's rows and the record of its owner
    /// are deleted in one transaction that checks the rows again and puts
    /// the step back to `conflict_pending`, as a supersede closes one.
    pub(crate) fn close_unwritten_resolution_attempt(
        &self,
        root: &Path,
        synchronization_id: OperationId,
        attempt_id: OperationId,
    ) -> Result<bool, SynchronizationError> {
        let (_, root) = canonical_repository_root(root, RepositoryOperation::RepositorySnapshot)?;
        let (inspection, owner) = self.reserved_conflict(&root, synchronization_id)?;
        let repository = Self::inspect_conflict_target(&root, &inspection.target)?;
        let _lease = repository_lease(&repository, &root, RepositoryOperation::RepositorySnapshot)?;
        let paths = state::with_transaction(self, &root, |tx, id| {
            let record = reservation::owned(self, tx, id, &owner)?;
            state::resolution_path_records(tx, &record, attempt_id)
        })?;
        if !paths_hold_their_prewrite_images(&repository, &inspection, &paths)? {
            return Ok(false);
        }
        Ok(state::with_transaction(self, &root, |tx, id| {
            let record = reservation::owned(self, tx, id, &owner)?;
            state::close_unwritten_resolution_attempt(tx, &record, attempt_id)
        })?)
    }

    /// Decision 18's supersede: closes the attempt `attempt_id`, which has
    /// written paths and no candidate, so that a new request's attempt can
    /// proceed. `Ok(false)`, with nothing changed, when a path it wrote no
    /// longer holds exactly what it wrote.
    ///
    /// Under the conflict's reservation and the repository's lease, the
    /// written paths are proved unchanged again, the attempt's native index
    /// sentinel, when it is there, is verified as its own and released, and
    /// the attempt's rows and the record of its owner are deleted in one
    /// transaction. The paths it wrote are left as they are: the new
    /// attempt records them as its own preimage.
    pub(crate) fn supersede_resolution_attempt(
        &self,
        root: &Path,
        synchronization_id: OperationId,
        attempt_id: OperationId,
    ) -> Result<bool, SynchronizationError> {
        let (_, root) = canonical_repository_root(root, RepositoryOperation::RepositorySnapshot)?;
        let (inspection, owner) = self.reserved_conflict(&root, synchronization_id)?;
        let repository = Self::inspect_conflict_target(&root, &inspection.target)?;
        let _lease = repository_lease(&repository, &root, RepositoryOperation::RepositorySnapshot)?;
        let (paths, artifact) = state::with_transaction(self, &root, |tx, id| {
            let record = reservation::owned(self, tx, id, &owner)?;
            Ok((
                state::resolution_path_records(tx, &record, attempt_id)?,
                state::resolution_index_artifact(tx, &record, attempt_id)?,
            ))
        })?;
        if !written_paths_unchanged(&repository, &inspection, &paths)? {
            return Ok(false);
        }
        if let Some(artifact) = &artifact {
            release_superseded_sentinel(&repository, artifact)?;
        }
        state::with_transaction(self, &root, |tx, id| {
            let record = reservation::owned(self, tx, id, &owner)?;
            state::close_superseded_resolution_attempt(tx, &record, attempt_id)
        })?;
        Ok(true)
    }

    /// Synchronize one existing clean target; every publication is independently
    /// observed, and an authoritative replay performs only its index handoff.
    pub fn synchronize_remote<P: SessionCredentialProvider>(
        &self,
        request: SynchronizeRemoteRequest,
        session: &mut SessionCredentials<P>,
    ) -> Result<SynchronizationResult, SynchronizationError> {
        self.synchronize_remote_observed(
            request,
            session,
            SynchronizationSettings::default(),
            &mut Unobserved,
        )
    }

    /// `synchronize_remote`, telling `observer` of each safe point it
    /// reaches and synchronizing as `settings` says. With the default
    /// settings and an observer that always continues it is
    /// `synchronize_remote`.
    pub fn synchronize_remote_observed<P: SessionCredentialProvider>(
        &self,
        request: SynchronizeRemoteRequest,
        session: &mut SessionCredentials<P>,
        settings: SynchronizationSettings,
        observer: &mut dyn SynchronizationObserver,
    ) -> Result<SynchronizationResult, SynchronizationError> {
        self.synchronize_remote_observed_inner(request, session, settings, observer, None, false)
    }
    /// Parent-issued attempt identity never disappears into the ordinary-sync
    /// path. The reservation/restart transaction revalidates it atomically.
    pub(in super::super) fn synchronize_promotion_child_observed<P: SessionCredentialProvider>(
        &self,
        request: SynchronizeRemoteRequest,
        session: &mut SessionCredentials<P>,
        observer: &mut dyn SynchronizationObserver,
        execution: &ChildExecution,
    ) -> Result<SynchronizationResult, SynchronizationError> {
        self.synchronize_promotion_child_with(
            request,
            session,
            SynchronizationSettings::default(),
            false,
            observer,
            execution,
        )
    }
    /// `synchronize_promotion_child_observed`, as `settings` say, and, with
    /// `refuse_local_update`, refusing any update of the local branch: a plan
    /// that would fast-forward it answers `ExternalChange` before anything of
    /// the update is recorded or pushed. The close with expected tips asks
    /// for both on its children (a context child is the only one with a
    /// local update to refuse; a primary child's divergence is refused).
    pub(in super::super) fn synchronize_promotion_child_with<P: SessionCredentialProvider>(
        &self,
        request: SynchronizeRemoteRequest,
        session: &mut SessionCredentials<P>,
        settings: SynchronizationSettings,
        refuse_local_update: bool,
        observer: &mut dyn SynchronizationObserver,
        execution: &ChildExecution,
    ) -> Result<SynchronizationResult, SynchronizationError> {
        execution.validate_request(&request)?;
        self.synchronize_remote_observed_inner(
            request,
            session,
            settings,
            observer,
            Some(execution),
            refuse_local_update,
        )
    }
    fn synchronize_remote_observed_inner<P: SessionCredentialProvider>(
        &self,
        request: SynchronizeRemoteRequest,
        session: &mut SessionCredentials<P>,
        settings: SynchronizationSettings,
        observer: &mut dyn SynchronizationObserver,
        execution: Option<&ChildExecution>,
        refuse_local_update: bool,
    ) -> Result<SynchronizationResult, SynchronizationError> {
        let root = request.root.clone();
        let operation_id = request.operation_id;
        let target = request.target.clone();
        let whose = match &request.target {
            SynchronizationTarget::Primary => "the primary checkout".to_owned(),
            SynchronizationTarget::Context { item_id, .. } => {
                format!("the worktree of the context of item {item_id}")
            }
        };
        let result = self.synchronize_remote_observed_body(
            request,
            session,
            settings,
            observer,
            execution,
            refuse_local_update,
        );
        // A bound that fails the same way on every resume would leave the
        // operation holding the reservation with nothing to run: it is
        // interrupted instead, with its local work kept, and the request
        // asked again with `restart` takes it up once the bound is met.
        if execution.is_none()
            && let Err(SynchronizationError::Repository(error)) = &result
            && error.kind == RepositoryErrorKind::InvalidPath
        {
            let detail = format!(
                "{}: bring {whose} back within the bound (remove the extra folders or entries under its .manyhands directory), then resume this operation",
                error.message()
            );
            self.interrupt_stopped_synchronization(&root, operation_id, &detail)?;
        }
        // A resume of a conflict whose merge was aborted with Git finds nothing
        // it can finish, and would leave the row holding the repository with
        // no next action: it is interrupted, with the way out said.
        if execution.is_none()
            && matches!(&result, Err(SynchronizationError::RecoveryRequired))
            && self.conflict_merge_was_aborted(&root, operation_id, &target)
        {
            let detail = format!(
                "the merge of this conflict is no longer in {whose}: give the conflict up with conflict abandon, or merge the same two parents again"
            );
            self.interrupt_stopped_synchronization(&root, operation_id, &detail)?;
        }
        result
    }
    fn synchronize_remote_observed_body<P: SessionCredentialProvider>(
        &self,
        mut request: SynchronizeRemoteRequest,
        session: &mut SessionCredentials<P>,
        settings: SynchronizationSettings,
        observer: &mut dyn SynchronizationObserver,
        execution: Option<&ChildExecution>,
        refuse_local_update: bool,
    ) -> Result<SynchronizationResult, SynchronizationError> {
        let existing = match self.open_synchronization(&mut request, execution)? {
            Opened::Replayed(result) => return Ok(result),
            Opened::Taken(existing) => *existing,
        };
        let root = request.root.clone();
        // The context this call's own local update changes, a merge or a
        // fast-forward. Its hand-off observes it with no comparison of its
        // stored basis first, and checks the observation's basis again under
        // the lease before it stores it, as every write's index step does
        // (P-3).
        let mut updated = Vec::new();
        if execution.is_none()
            && existing.is_none()
            && let Some(oid) = self.local_synchronization_replay(&request)?
        {
            return self.synchronization_refresh(
                &request,
                None,
                SynchronizationOutcome::PublishPending {
                    target: request.target.clone(),
                    local_oid: oid,
                    reason: PublishPendingReason::NoPublicationRemote,
                },
                &[],
            );
        }
        // A local child is authority for its recorded pass, not for fresh
        // transport. Reconcile it before endpoint discovery or clean preflight;
        // an identical pending conflict therefore works entirely offline.
        let mut local_owner = None;
        let mut local_evidence = None;
        let mut locally_reconciled = None;
        if let Some(record) = &existing {
            let has_child = state::with_transaction(self, &root, |tx, _| {
                let window = state::latest_integration_window(tx, record)?;
                Ok(window.intent.is_some()
                    || state::integration_step_in_window(tx, record.id, window.number, 0)?
                        .is_some()
                    || state::integration_step_in_window(tx, record.id, window.number, 1)?
                        .is_some())
            })?;
            if has_child {
                // The operation holds a merge of its own, which a caller
                // that never merges did not begin and does not continue.
                if settings.refuse_divergence {
                    return Err(SynchronizationError::RecoveryRequired);
                }
                let owner = match self.synchronization_restart_owned(
                    &root,
                    request.operation_id,
                    &record.target,
                    execution,
                )? {
                    RemoteReservationOutcome::Reserved(owner) => owner,
                    RemoteReservationOutcome::Busy => return Err(SynchronizationError::Busy),
                    // A cancellation acknowledged by this restart: terminal, or
                    // a non-terminal stop that preserves a pending conflict.
                    RemoteReservationOutcome::Replay(record)
                        if matches!(
                            record.phase(),
                            RemoteOperationPhase::Cancelled | RemoteOperationPhase::Interrupted
                        ) =>
                    {
                        return Err(SynchronizationError::Interrupted);
                    }
                    _ => return Err(SynchronizationError::RecoveryRequired),
                };
                // Cannot arise: a pull-only operation never begins a merge.
                if self.synchronization_pull_only(&root, &owner)? {
                    return Err(SynchronizationError::RecoveryRequired);
                }
                let primary = record
                    .target
                    .primary_ref()
                    .remote_ref()
                    .strip_prefix("refs/heads/")
                    .ok_or(SynchronizationError::RecoveryRequired)?;
                let mut evidence = record.sync_evidence.clone();
                locally_reconciled = reconcile_pending_candidate(
                    self,
                    &root,
                    primary,
                    &request.target,
                    &owner,
                    &mut evidence,
                )?;
                local_owner = Some(owner);
                local_evidence = Some(evidence);
            }
        }
        let ConfigurationInspection::Valid(config) = read_configuration(&root)? else {
            return Err(SynchronizationError::RecoveryRequired);
        };
        let Some(remote_name) = config.publication_remote.as_ref() else {
            if execution.is_some() {
                return Err(SynchronizationError::ExternalChange);
            }
            if existing.is_some() {
                return Err(SynchronizationError::RecoveryRequired);
            }
            let oid = self.bind_local_synchronization(&request, &config.primary_branch)?;
            return self.synchronization_refresh(
                &request,
                None,
                SynchronizationOutcome::PublishPending {
                    target: request.target.clone(),
                    local_oid: oid,
                    reason: PublishPendingReason::NoPublicationRemote,
                },
                &[],
            );
        };
        let plan = RemoteRefPlan::from_configuration(remote_name, &config.primary_branch)
            .map_err(|_| SynchronizationError::RecoveryRequired)?;
        let target = request.target.operation_target(&plan);
        // A new operation's mode, decided here from the configuration this
        // call has just read and checked (R-14): its own new synchronization
        // of the primary in a pull-request repository is pull-only. A
        // context's, a lifecycle child's and a row taken up are not decided
        // here. Its row's INSERT stores it (R-11).
        let pull_only_if_new = existing.is_none()
            && execution.is_none()
            && matches!(request.target, SynchronizationTarget::Primary)
            && config.integration() == crate::canonical::Integration::PullRequest;
        // Inspect same-ID rows before reconfiguring or preflighting mutable Git.
        // The reservation controller validates root, target and local ID coexistence.
        let preflight = if existing.is_none() {
            Some(self.inspect_synchronization_local(
                &root,
                &config.primary_branch,
                &request.target,
            )?)
        } else {
            None
        };
        // Freeze exactly the snapshot that establishes this generation. A same-ID
        // restart reconciles persisted endpoint identity BEFORE receiving ownership.
        let configuration = self.observation_configuration(&root, &plan)?;
        state::with_transaction(self, &root, |tx, id| {
            if let Some(execution) = execution {
                execution.validate(tx, id, request.operation_id)?;
            }
            state::configure_endpoints(tx, id, &plan, &configuration.endpoint_digest())
        })?;
        let mut prior = None;
        let reservation = if let Some(owner) = local_owner {
            let record = existing
                .as_ref()
                .ok_or(SynchronizationError::RecoveryRequired)?;
            if record.target != target {
                return Err(SynchronizationError::RecoveryRequired);
            }
            prior = Some(record.clone().into());
            RemoteReservationOutcome::Reserved(owner)
        } else {
            // A new synchronization, a lifecycle child among them, waits for
            // a live holder of the reservation; one that takes up its own
            // row is answered at once (`synchronization_reserve_owned`).
            self.synchronization_reserve_owned(
                &root,
                request.operation_id,
                &target,
                execution,
                existing.is_none(),
                pull_only_if_new,
            )?
        };
        let reservation = match reservation {
            RemoteReservationOutcome::Replay(record) => {
                if let Some(authority) = record.authority() {
                    let outcome = authority_outcome(&request.target, authority);
                    return if record.index_pending() {
                        self.synchronization_refresh(&request, Some(&target), outcome, &[])
                    } else {
                        Ok(SynchronizationResult::Complete(outcome))
                    };
                }
                if record.phase() == RemoteOperationPhase::Cancelled {
                    return Err(SynchronizationError::Interrupted);
                }
                if !request.restart {
                    return Err(SynchronizationError::RecoveryRequired);
                }
                prior = Some(record);
                self.synchronization_restart_owned(&root, request.operation_id, &target, execution)
                    .map_err(|error| {
                        if error.kind == RepositoryErrorKind::RecoveryRequired {
                            SynchronizationError::RecoveryRequired
                        } else {
                            error.into()
                        }
                    })?
            }
            other => other,
        };
        let owner = match reservation {
            RemoteReservationOutcome::Reserved(owner) => owner,
            RemoteReservationOutcome::Busy => return Err(SynchronizationError::Busy),
            RemoteReservationOutcome::PollYielding => {
                return Err(SynchronizationError::PollYielding);
            }
            RemoteReservationOutcome::Replay(_) => {
                return Err(SynchronizationError::RecoveryRequired);
            }
        };
        // The operation's mode, as its row's INSERT stored it (R-11): every
        // pull-only check of this call is of this answer, never of the
        // configuration as it is now.
        let pull_only = self.synchronization_pull_only(&root, &owner)?;
        if !self.synchronization_configuration_matches(&root, &plan, &configuration)? {
            return Err(SynchronizationError::ExternalChange);
        }
        let mut evidence = local_evidence.unwrap_or_else(|| {
            prior
                .as_ref()
                .map(|r: &reservation::RemoteOperationInspection| r.sync_evidence().clone())
                .unwrap_or_default()
        });
        let mut pending_candidate = if locally_reconciled.is_some() {
            locally_reconciled
        } else if prior.is_some() {
            reconcile_pending_candidate(
                self,
                &root,
                &config.primary_branch,
                &request.target,
                &owner,
                &mut evidence,
            )?
        } else {
            None
        };
        if prior.is_some() {
            let (window, unfinished) = state::with_transaction(self, &root, |tx, id| {
                let record = reservation::owned(self, tx, id, &owner)?;
                let window = state::latest_integration_window(tx, &record)?;
                let first = state::integration_step_in_window(tx, record.id, window.number, 0)?;
                let primary_ordinal = u8::from(record.target.context_ref().is_some());
                let last = state::integration_step_in_window(
                    tx,
                    record.id,
                    window.number,
                    primary_ordinal,
                )?;
                let started = window.intent.is_some() || first.is_some() || last.is_some();
                let unfinished = started
                    && last
                        .as_ref()
                        .is_none_or(|step| step.phase != state::IntegrationStepPhase::Applied);
                Ok((window, unfinished))
            })?;
            // Cannot arise: a pull-only operation never begins a merge.
            if unfinished && pull_only {
                return Err(SynchronizationError::RecoveryRequired);
            }
            if unfinished {
                // Complete only the original frozen pass before any new Fetch.
                // In particular, an applied context never gets replayed when
                // only its primary slot remains prepared or absent.
                let frozen_primary = window
                    .intent
                    .as_ref()
                    .map(|pass| pass.primary_oid)
                    .or(evidence.primary_tracking_oid)
                    .ok_or(SynchronizationError::RecoveryRequired)?;
                let frozen_context = if let Some(pass) = &window.intent {
                    pass.context_oid
                } else {
                    state::with_transaction(self, &root, |tx, id| {
                        let record = reservation::owned(self, tx, id, &owner)?;
                        Ok(state::integration_step_in_window(tx, record.id, 0, 0)?
                            .filter(|step| step.intent.stage == merge::IntegrationStage::Context)
                            .map(|step| step.intent.incoming_oid))
                    })?
                };
                let selected = target_ref(&plan, &request.target);
                let primary_tracking = window
                    .intent
                    .as_ref()
                    .map(|pass| pass.primary_oid)
                    .or(evidence.primary_tracking_oid);
                let selected_tracking = if matches!(request.target, SynchronizationTarget::Primary)
                {
                    primary_tracking
                } else {
                    frozen_context
                };
                let merged = integrate_divergence(
                    self,
                    DivergenceInputs {
                        root: &root,
                        primary_branch: &config.primary_branch,
                        target: &request.target,
                        request: &request,
                        owner: &owner,
                        plan: &plan,
                        configuration: &configuration,
                        selected: &selected,
                        primary_tracking,
                        selected_tracking,
                        context: frozen_context,
                        primary: frozen_primary,
                        publish_past_primary_conflict: settings.publish_past_primary_conflict,
                    },
                )?;
                let merged = self.integrated(merged, observer);
                evidence.local_oid = Some(merged);
                // The frozen pass is this call's local update, whichever of
                // its stages it applied.
                updated = vec![hand_off_context(&request.target)];
                pending_candidate = reconcile_pending_candidate(
                    self,
                    &root,
                    &config.primary_branch,
                    &request.target,
                    &owner,
                    &mut evidence,
                )?;
            }
        }
        // A new synchronization that took up no earlier row has not touched
        // its target since the preflight: that inspection is its initial
        // one. Only its head is read again, for a writer that moved it while
        // the reservation was waited for; a change of status meanwhile is
        // refused by the inspection before the local update or the push.
        let initial = match preflight {
            Some(oid)
                if prior.is_none()
                    && materialized_target(&root, &config.primary_branch, &request.target)
                        .and_then(|target| local_oid(&target))
                        .is_ok_and(|head| head == oid) =>
            {
                Ok(oid)
            }
            _ => self.inspect_synchronization_local(&root, &config.primary_branch, &request.target),
        };
        let initial = initial.map_err(|error| {
            resumed_inspection_error(
                prior.as_ref().and_then(|record| record.sync_checkpoint()),
                error,
            )
        })?;
        if prior.is_none() {
            evidence = Evidence {
                expected_oid: Some(initial),
                local_oid: Some(initial),
                ..Evidence::default()
            };
        }
        let candidate_reconciled = pending_candidate.is_some();
        if prior.is_none() {
            decision(self.checkpoint_synchronization(
                &root,
                &owner,
                Checkpoint::FetchPrepared,
                &evidence,
            )?)?;
        }
        let Fetched {
            primary,
            context,
            changed,
            repository,
        } = self.fetch_and_observe(
            &Steps {
                request: &request,
                owner: &owner,
                plan: &plan,
                configuration: &configuration,
                primary_branch: &config.primary_branch,
            },
            session,
            observer,
        )?;
        if changed {
            return Err(SynchronizationError::ExternalChange);
        }
        let selected = target_ref(&plan, &request.target);
        evidence.primary_tracking_oid = primary;
        evidence.tracking_oid = if matches!(request.target, SynchronizationTarget::Primary) {
            primary
        } else {
            context
        };
        // A branch deleted at its merge, then edited: what the primary
        // lacks was never shared, so it reads as an unpublished branch and
        // the absence is no deletion.
        let edited_after_merge = match (&request.target, primary) {
            (SynchronizationTarget::Context { kind, item_id }, Some(primary)) => self
                .edited_after_merge(&root, &plan, *kind, item_id, primary, initial)
                .map_err(SynchronizationError::Repository)?,
            _ => false,
        };
        let publication = match &request.target {
            SynchronizationTarget::Primary => self.primary_publication_evidence(&root, &plan)?,
            SynchronizationTarget::Context { .. } if edited_after_merge => {
                RemotePublicationEvidence::NeverPublished
            }
            SynchronizationTarget::Context { kind, item_id } => self
                .remote_snapshot(&root)?
                .fetch_publication_evidence_for(*kind, item_id),
        };
        // Fetch and Push history are direction-specific. A verified publication
        // at this endpoint must not be recreated after deletion, even when its
        // Fetch advertisement has always been absent (distinct pushurl).
        let mut resumed = None;
        // A recorded Push intent is immutable history. A local stage observed
        // behind it never takes the local-handoff transition, which would have
        // to clear that intent; publication reconciliation decides instead,
        // from fresh Push-direction evidence.
        let push_intent = prior.is_some() && evidence.push_oid.is_some();
        // What a refusal that ends the operation leaves as it is. A
        // pull-only operation's is always ended: the `push_oid` its call
        // records with nothing pushed is no push intent (decision 5).
        let keep = !pull_only && (push_intent || execution.is_some());
        // Only the first publication of a primary this remote never had goes
        // on without a fetched primary.
        // A recorded push intent is the exception: it reconciles against
        // fresh Push evidence below, which refuses a primary the push
        // endpoint no longer holds.
        let primary_unpublishable =
            primary.is_none() && !primary_may_be_published(&request.target, pull_only, publication);
        if primary_refused_before_push_evidence(primary_unpublishable, &request.target, push_intent)
        {
            return Err(self.ended_if_unresolved(
                &root,
                &owner,
                keep,
                SynchronizationError::PrimaryMissing,
            ));
        }
        let mut continuation = false;
        if let Some(candidate) = pending_candidate {
            if push_intent {
                continuation = evidence.local_oid != Some(candidate.oid);
            } else {
                finalize_reconciled_candidate(self, &root, &owner, candidate, &evidence)?;
                let record = state::with_transaction(self, &root, |tx, id| {
                    state::read_operation(tx, id, request.operation_id)
                })?
                .ok_or(SynchronizationError::RecoveryRequired)?;
                evidence = record.sync_evidence;
                resumed = record.sync_checkpoint;
            }
        }
        let steps = Steps {
            request: &request,
            owner: &owner,
            plan: &plan,
            configuration: &configuration,
            primary_branch: &config.primary_branch,
        };
        let push_absence_boundary = self
            .synchronization_push_absence_boundary(&root, &owner, prior.is_some())?
            .filter(|_| !edited_after_merge);
        // The absence check comes before any local update. A new
        // synchronization whose plan, read from its initial head, makes none
        // leaves it to its push's call: that call's listing is the same
        // Push-direction observation, and its decision refuses an absence
        // with the same boundary before anything is pushed. A merge found
        // later, or an ordered pass, runs the check first, before it
        // records anything; a fast-forward plan that would make a local
        // update after all is refused as an external change.
        let mut absence_deferred = push_absence_boundary.is_some()
            && prior.is_none()
            && graph_plan(
                &repository,
                &request.target,
                initial,
                primary,
                context,
                publication,
            )
            .is_ok_and(|planned| !planned.local_update);
        if let Some(boundary) = push_absence_boundary
            && !absence_deferred
        {
            self.synchronization_push_absence_check(&steps, session, boundary)?;
        }
        // Set once the newest immutable push intent has been reconciled into an
        // open append-only publication attempt; the legacy push checkpoint is
        // then frozen and this invocation publishes through that attempt.
        let mut publication_open = false;
        if prior.is_some() && (!candidate_reconciled || push_intent) {
            let actual =
                self.inspect_synchronization_local(&root, &config.primary_branch, &request.target)?;
            // The stage observation validated one exact HEAD. A target that
            // moved since then has no proof behind it.
            if candidate_reconciled && push_intent && evidence.local_oid != Some(actual) {
                return Err(SynchronizationError::ExternalChange);
            }
            let intent = self.synchronization_publication_intent(&root, &owner)?;
            if intent == PublicationIntent::Open {
                // Already reconciled by an earlier invocation: nothing to
                // observe before the one pre-push observation below.
                decision(self.settle_synchronization_publication(
                    &root,
                    &owner,
                    &PublicationSettlement {
                        intent,
                        local_oid: actual,
                        continuation,
                        advertised_oid: None,
                        relation: None,
                    },
                )?)?;
            } else {
                let push = self.synchronization_push_observation(
                    &request,
                    session,
                    &owner,
                    &plan,
                    &configuration,
                    actual,
                )?;
                // The primary was published and is gone from the push
                // endpoint too: it is not recreated.
                if primary_unpublishable && push.is_none() {
                    return Err(self.ended_if_unresolved(
                        &root,
                        &owner,
                        keep,
                        SynchronizationError::PrimaryMissing,
                    ));
                }
                let relation = match intent {
                    PublicationIntent::Legacy(oid)
                    | PublicationIntent::Attempt(oid)
                    | PublicationIntent::Verified(oid) => {
                        Some(push_intent_relation(&repository, oid, push)?)
                    }
                    PublicationIntent::None | PublicationIntent::Open => None,
                };
                // Reconcile the old push first. Equal, strictly-behind or
                // never-advertised evidence for an intent that is still HEAD
                // keeps Cycle 05's exact retry/verification route.
                let legacy = match intent {
                    PublicationIntent::None => true,
                    PublicationIntent::Legacy(oid) => {
                        actual == oid
                            && !continuation
                            && matches!(
                                relation,
                                Some(
                                    PushIntentRelation::Equal
                                        | PushIntentRelation::Behind
                                        | PushIntentRelation::Absent
                                )
                            )
                    }
                    _ => false,
                };
                if legacy {
                    let ancestor = push.is_some_and(|oid| {
                        oid != actual
                            && repository.graph_descendant_of(actual, oid).unwrap_or(false)
                    });
                    // The reconcile records `actual` as where a restarted row
                    // began. That is only the head this invocation started from
                    // while no other writer moved it since.
                    if evidence.expected_oid.is_none() && actual != initial {
                        return Err(SynchronizationError::ExternalChange);
                    }
                    decision(self.reconcile_synchronization(
                        &root, &owner, actual, actual, push, ancestor,
                    )?)?;
                } else {
                    // The remote, or the local branch, has moved on from
                    // the push this operation intended. Going on under
                    // the same operation opens a publication attempt and
                    // an integration window, which a caller that never
                    // merges does not begin: it is refused here, before
                    // either is recorded.
                    if settings.refuse_divergence {
                        // The push endpoint advertises a descendant of
                        // the commit this operation set out to push: it
                        // holds that commit, and the push put it there.
                        if let (
                            PublicationIntent::Legacy(pushed),
                            Some(PushIntentRelation::Ahead),
                        ) = (intent, relation)
                        {
                            observer.verified(pushed, true);
                        }
                        return Err(SynchronizationError::MergeRequired {
                            target: request.target.clone(),
                        });
                    }
                    decision(self.settle_synchronization_publication(
                        &root,
                        &owner,
                        &PublicationSettlement {
                            intent,
                            local_oid: actual,
                            continuation,
                            advertised_oid: push,
                            relation,
                        },
                    )?)?;
                }
            }
            let record = state::with_transaction(self, &root, |tx, id| {
                state::read_operation(tx, id, request.operation_id)
            })?
            .ok_or(SynchronizationError::RecoveryRequired)?;
            evidence = record.sync_evidence;
            evidence.primary_tracking_oid = primary;
            evidence.tracking_oid = if matches!(request.target, SynchronizationTarget::Primary) {
                primary
            } else {
                context
            };
            resumed = record.sync_checkpoint;
            if resumed == Some(Checkpoint::PushVerified) {
                // Fresh owned reconciliation has re-proved this exact legacy
                // candidate at Push. Only classification remains; replaying a
                // Fetch-only first-publication plan could reject a consumed R1
                // permission on a distinct endpoint.
                if evidence.push_oid != Some(actual) || evidence.push_advertised_oid != Some(actual)
                {
                    return Err(SynchronizationError::RecoveryRequired);
                }
                if settings.publish_past_primary_conflict {
                    self.recorded_primary_skip(
                        &root,
                        &owner,
                        &config.primary_branch,
                        &request.target,
                        observer,
                    )?;
                }
                // A pull-only operation verified only that the push
                // endpoint holds its candidate: it published nothing.
                return self.finish_synchronization_publication(
                    session,
                    &request,
                    &owner,
                    &plan,
                    &configuration,
                    &target,
                    pull_only_authority(pull_only, Authority::Published(actual)),
                    observer,
                    &updated,
                );
            }
            match self.synchronization_publication_intent(&root, &owner)? {
                PublicationIntent::None | PublicationIntent::Legacy(_) => {}
                PublicationIntent::Open => {
                    // The frozen legacy local OID describes the old intent;
                    // this pass works from the validated actual HEAD.
                    publication_open = true;
                    evidence.local_oid = Some(actual);
                    resumed = None;
                }
                PublicationIntent::Verified(oid) if oid == actual => {
                    // Only classification of the proven attempt remains. Its
                    // kind comes from the same stored evidence as the
                    // uninterrupted path, never from when the crash happened.
                    let authority = self.synchronization_publication_authority(&root, &owner)?;
                    if settings.publish_past_primary_conflict {
                        self.recorded_primary_skip(
                            &root,
                            &owner,
                            &config.primary_branch,
                            &request.target,
                            observer,
                        )?;
                    }
                    return self.finish_synchronization_publication(
                        session,
                        &request,
                        &owner,
                        &plan,
                        &configuration,
                        &target,
                        pull_only_authority(pull_only, authority),
                        observer,
                        &updated,
                    );
                }
                PublicationIntent::Verified(_) | PublicationIntent::Attempt(_) => {
                    return Err(SynchronizationError::RecoveryRequired);
                }
            }
        }
        // Preserve Cycle 05's fresh all-clean virtual plan. Divergence and
        // existing ordered-pass continuations use the child journal.
        let divergence = {
            let local =
                self.inspect_synchronization_local(&root, &config.primary_branch, &request.target)?;
            let planned = graph_plan(
                &repository,
                &request.target,
                local,
                primary,
                context,
                publication,
            );
            // A pull-only operation never pushes or merges the primary: it
            // is refused here, before anything of a merge is recorded.
            pull_only_plan_refusal(
                &repository,
                pull_only,
                &request.target,
                local,
                primary,
                &planned,
            )
            .map_err(|error| self.ended_if_unresolved(&root, &owner, keep, error))?;
            match planned {
                Ok(_) => false,
                Err(SynchronizationError::MergeRequired { .. }) => true,
                Err(error) => {
                    return Err(self.ended_if_unresolved(&root, &owner, keep, error));
                }
            }
        };
        // An open publication attempt never replays the legacy local-update
        // checkpoints: its local progress is always an ordered window.
        let ordered_continuation = publication_open
            || state::with_transaction(self, &root, |tx, id| {
                let record = reservation::owned(self, tx, id, &owner)?;
                let window = state::latest_integration_window(tx, &record)?;
                Ok(record.sync_evidence.push_oid.is_none()
                    && (window.intent.is_some()
                        || state::integration_step_in_window(tx, record.id, window.number, 0)?
                            .is_some()
                        || state::integration_step_in_window(tx, record.id, window.number, 1)?
                            .is_some()))
            })?;
        if (divergence || ordered_continuation)
            && absence_deferred
            && let Some(boundary) = push_absence_boundary
        {
            self.synchronization_push_absence_check(&steps, session, boundary)?;
            absence_deferred = false;
        }
        // Refused before anything of a merge is recorded or prepared.
        if divergence && settings.refuse_divergence {
            return Err(SynchronizationError::MergeRequired {
                target: request.target.clone(),
            });
        }
        if divergence || ordered_continuation {
            let local =
                self.inspect_synchronization_local(&root, &config.primary_branch, &request.target)?;
            let (window, batch, completed_oid) = state::with_transaction(self, &root, |tx, id| {
                let record = reservation::owned(self, tx, id, &owner)?;
                let window = state::latest_integration_window(tx, &record)?;
                let batch = tx.query_row(
                    "SELECT id FROM remote_observation_batches WHERE repository_id=?1 AND is_current=1",
                    [id],
                    |row| row.get::<_, i64>(0),
                ).map_err(|_| state::recovery_required())?;
                let ordinal = u8::from(record.target.context_ref().is_some());
                let completed_oid =
                    state::integration_step_in_window(tx, record.id, window.number, ordinal)?
                        .and_then(|step| step.result_oid);
                Ok((window, batch, completed_oid))
            })?;
            let intent = state::IntegrationWindowIntent {
                observation_batch_id: batch,
                local_oid: local,
                primary_oid: primary.ok_or(SynchronizationError::PrimaryMissing)?,
                context_oid: context,
            };
            let unchanged = window.intent.as_ref().is_some_and(|old| {
                old.primary_oid == intent.primary_oid
                    && old.context_oid == intent.context_oid
                    && completed_oid == Some(local)
            });
            // An unchanged, fully integrated pass has no new local effect.
            // Changed refs or a released descendant get a new immutable pass.
            if !unchanged || divergence {
                self.prepare_synchronization_window(
                    &root,
                    &owner,
                    window
                        .number
                        .checked_add(1)
                        .ok_or(SynchronizationError::RecoveryRequired)?,
                    &intent,
                )?;
                let merged = integrate_divergence(
                    self,
                    DivergenceInputs {
                        root: &root,
                        primary_branch: &config.primary_branch,
                        target: &request.target,
                        request: &request,
                        owner: &owner,
                        plan: &plan,
                        configuration: &configuration,
                        selected: &selected,
                        primary_tracking: evidence.primary_tracking_oid,
                        // The tracking ref as it is here: a branch deleted
                        // at its merge advertises nothing, and its stale
                        // tracking ref is still the one the recheck must
                        // find unchanged.
                        selected_tracking: repository.refname_to_id(selected.tracking_ref()).ok(),
                        context,
                        primary: primary.ok_or(SynchronizationError::PrimaryMissing)?,
                        publish_past_primary_conflict: settings.publish_past_primary_conflict,
                    },
                )?;
                let merged = self.integrated(merged, observer);
                evidence.local_oid = Some(merged);
                if merged != local {
                    updated = vec![hand_off_context(&request.target)];
                }
                decision(self.checkpoint_synchronization_merge_applied(&root, &owner, &evidence)?)?;
            }
        } else {
            // Compute the entire virtual graph under one short lease before any write.
            {
                let _lease =
                    repository_lease(&repository, &root, RepositoryOperation::RepositorySnapshot)?;
                if self.observation_configuration(&root, &plan)? != configuration {
                    return Err(SynchronizationError::ExternalChange);
                }
                for (reference, oid) in [
                    (plan.primary(), primary),
                    (&selected, evidence.tracking_oid),
                ] {
                    if oid.is_some_and(|oid| {
                        repository.refname_to_id(reference.tracking_ref()).ok() != Some(oid)
                    }) {
                        return Err(SynchronizationError::ExternalChange);
                    }
                }
                let linked = local_target(self, &root, &config.primary_branch, &request.target)?;
                let local = local_oid(&linked)?;
                // The reconcile records where a restarted row began. A row
                // that took no reconcile on this pass has still none to compare
                // with here: it began at the head this invocation started
                // from, so a move since is still an external change.
                backfill_expected_oid(&mut evidence, initial);
                if evidence.expected_oid != Some(local)
                    && !matches!(
                        resumed,
                        Some(
                            Checkpoint::LocalFastForwarded
                                | Checkpoint::PushPrepared
                                | Checkpoint::PushVerified
                        )
                    )
                {
                    return Err(SynchronizationError::ExternalChange);
                }
                let integration = graph_plan(
                    &repository,
                    &request.target,
                    local,
                    primary,
                    context,
                    publication,
                );
                // As after the divergence block's plan: before the local
                // update, a pull-only operation that would push is refused.
                pull_only_plan_refusal(
                    &repository,
                    pull_only,
                    &request.target,
                    local,
                    primary,
                    &integration,
                )
                .map_err(|error| self.ended_if_unresolved(&root, &owner, keep, error))?;
                let integration = integration
                    .map_err(|error| self.ended_if_unresolved(&root, &owner, keep, error))?;
                if resumed.is_some_and(|c| {
                    matches!(
                        c,
                        Checkpoint::LocalFastForwarded
                            | Checkpoint::PushPrepared
                            | Checkpoint::PushVerified
                    )
                }) && integration.final_oid != local
                {
                    return Err(SynchronizationError::RecoveryRequired);
                }
                evidence.local_oid = Some(integration.final_oid);
                // The head is the initial one, so this is the plan that
                // deferred the absence check: it makes no local update.
                if integration.local_update && absence_deferred {
                    return Err(SynchronizationError::ExternalChange);
                }
                // The close with expected tips never takes in what moved
                // after its tips: no local update, a fast-forward included,
                // is recorded or pushed.
                if integration.local_update && refuse_local_update {
                    return Err(SynchronizationError::ExternalChange);
                }
                if integration.local_update {
                    decision(self.checkpoint_synchronization(
                        &root,
                        &owner,
                        Checkpoint::LocalPrepared,
                        &evidence,
                    )?)?;
                    self.synchronization_point(
                        &root,
                        &owner,
                        RemoteOperationSafePoint::BeforeLocalUpdate,
                        observer,
                    )?;
                    // Reopen at the actual mutation boundary after durable intent.
                    let fresh = local_target(self, &root, &config.primary_branch, &request.target)?;
                    if local_oid(&fresh)? != local {
                        return Err(SynchronizationError::ExternalChange);
                    }
                    mark_local_update(self, &root, &request.target)?;
                    fast_forward(&fresh, selected.remote_ref(), local, integration.final_oid)?;
                    let _ = mark_local_update(self, &root, &request.target);
                    record_primary_arrivals(
                        self,
                        &root,
                        &request.target,
                        &owner.operation_id(),
                        local,
                        integration.final_oid,
                    );
                    updated = vec![hand_off_context(&request.target)];
                    local_target(self, &root, &config.primary_branch, &request.target)
                        .map_err(|_| SynchronizationError::RecoveryRequired)?;
                    if local_oid(&fresh)? != integration.final_oid {
                        return Err(SynchronizationError::RecoveryRequired);
                    }
                    decision(self.checkpoint_synchronization(
                        &root,
                        &owner,
                        Checkpoint::LocalFastForwarded,
                        &evidence,
                    )?)?;
                    self.synchronization_point(
                        &root,
                        &owner,
                        RemoteOperationSafePoint::AfterLocalUpdate,
                        observer,
                    )?;
                }
            }
        }
        self.synchronization_boundary(&root, &owner)?;
        let candidate = evidence
            .local_oid
            .ok_or(SynchronizationError::RecoveryRequired)?;
        // With an open publication attempt, the old Push intent and its
        // checkpoint stay as recorded: this invocation's single push is
        // journaled in the attempt. A Push endpoint that no longer
        // fast-forwards to `candidate` is a typed rejection that leaves the
        // local merge and the open attempt intact for a later deliberate
        // invocation, never a refetch/merge loop, a regenerated candidate or
        // a forced update.
        // R-30: the one head every path above ends at, the plan's and a
        // merge's alike, is not pushed without the primary's closure.
        let pushed = self.push_unless_unclosed(
            &root,
            &owner,
            keep,
            &repository,
            &request.target,
            candidate,
            primary,
            || {
                self.push_call(
                    &steps,
                    session,
                    observer,
                    candidate,
                    &mut evidence,
                    |push, evidence, call| {
                        if self.observation_configuration_in(call, &root, &plan)? != configuration {
                            return Err(SynchronizationError::ExternalChange);
                        }
                        if push.is_none()
                            && let Some(boundary) = push_absence_boundary
                        {
                            return Err(boundary.error());
                        }
                        // R-15: a pull-only operation never pushes. The push
                        // endpoint holds the candidate, which is recorded as the
                        // ordinary call that pushes nothing records it, or the
                        // operation is refused with what that endpoint lacks.
                        if pull_only {
                            pull_only_push_decision(&repository, candidate, push)?;
                            if !publication_open {
                                evidence.push_oid = Some(candidate);
                                evidence.push_advertised_oid = push;
                            }
                            return Ok(None);
                        }
                        if publication_open {
                            if push == Some(candidate) {
                                return Ok(None);
                            }
                            // Fetch and Push are independent endpoints: only the
                            // Push-direction advertisement decides whether an
                            // ordinary update can apply.
                            //
                            // Known limit: when the Push endpoint is strictly AHEAD
                            // of the candidate (the candidate is already contained
                            // there, but a distinct Fetch endpoint does not yet show
                            // that descendant), this is still `PushRejected` on
                            // every invocation until Fetch catches up. Nothing is
                            // pushed and nothing is claimed; a verified attempt must
                            // equal the advertisement, and integrating Push-only
                            // history is refused by design.
                            if push.is_some()
                                && push_intent_relation(&repository, candidate, push)?
                                    != PushIntentRelation::Behind
                            {
                                return Err(SynchronizationError::PushRejected);
                            }
                            return Ok(Some(PushIntent::Attempt { advertised: push }));
                        }
                        evidence.push_oid = Some(candidate);
                        evidence.push_advertised_oid = push;
                        if push == Some(candidate) {
                            return Ok(None);
                        }
                        if resumed == Some(Checkpoint::PushVerified) {
                            return Err(SynchronizationError::RecoveryRequired);
                        }
                        if push.is_some_and(|oid| {
                            !repository
                                .graph_descendant_of(candidate, oid)
                                .unwrap_or(false)
                        }) {
                            return Err(SynchronizationError::PushRejected);
                        }
                        Ok(Some(PushIntent::Checkpoint { resumed }))
                    },
                )
            },
        )?;
        let authority = match (publication_open, pushed) {
            (true, false) => {
                decision(self.prepare_synchronization_publication(
                    &root,
                    &owner,
                    candidate,
                    Some(candidate),
                    true,
                )?)?;
                self.synchronization_publication_authority(&root, &owner)?
            }
            (true, true) => self.verify_attempt_push(&steps, session, observer, candidate)?,
            (false, false) => {
                if resumed != Some(Checkpoint::PushVerified) {
                    decision(self.checkpoint_synchronization(
                        &root,
                        &owner,
                        Checkpoint::PushVerified,
                        &evidence,
                    )?)?;
                }
                if prior.as_ref().is_some_and(|r| {
                    r.sync_checkpoint().is_some() && r.sync_evidence().push_oid.is_some()
                }) {
                    Authority::Published(candidate)
                } else {
                    Authority::AlreadyCurrent(candidate)
                }
            }
            (false, true) => {
                self.verify_push(
                    &steps,
                    session,
                    observer,
                    candidate,
                    &mut evidence,
                    AfterThePush::AsItIs,
                )?;
                Authority::Published(candidate)
            }
        };
        self.finish_synchronization_publication(
            session,
            &request,
            &owner,
            &plan,
            &configuration,
            &target,
            pull_only_authority(pull_only, authority),
            observer,
            &updated,
        )
    }

    /// Classify a verified publication and hand off to index-only discovery.
    #[allow(clippy::too_many_arguments)]
    fn finish_synchronization_publication<P: SessionCredentialProvider>(
        &self,
        session: &mut SessionCredentials<P>,
        request: &SynchronizeRemoteRequest,
        owner: &RemoteReservation,
        plan: &RemoteRefPlan,
        configuration: &super::observation::ObservationConfiguration,
        target: &RemoteOperationTarget,
        authority: Authority,
        observer: &mut dyn SynchronizationObserver,
        changed: &[ContextKey],
    ) -> Result<SynchronizationResult, SynchronizationError> {
        let root = &request.root;
        observer.verified(
            authority.oid(),
            matches!(authority, Authority::Published(_)),
        );
        self.synchronization_point(
            root,
            owner,
            RemoteOperationSafePoint::AfterPushVerification,
            observer,
        )?;
        if !self.synchronization_configuration_matches(root, plan, configuration)? {
            return Err(SynchronizationError::RecoveryRequired);
        }
        self.synchronization_boundary(root, owner)?;
        // Before the row is completed: a stop between the two leaves a verified
        // row whose next pass comes back here (decision 29).
        self.track_from_fetch(
            session,
            request,
            owner,
            plan,
            configuration,
            authority.oid(),
        );
        advance_tracking_to_authority(root, plan, configuration, &request.target, authority.oid())?;
        decision(self.classify_synchronization(root, owner, authority)?)?;
        self.synchronization_refresh(
            request,
            Some(target),
            authority_outcome(&request.target, authority),
            changed,
        )
    }

    /// Decision 29, where its local move leaves tracking behind: with
    /// separate endpoints, and for a context whose tracking ref does not
    /// exist yet. Tracking describes the Fetch endpoint, so it is moved by
    /// an exact fetch of the pushed ref from there, which writes it by the
    /// fetch's own compare-and-swap, as a poll would: to what Fetch
    /// advertises when that holds the pushed commit (`pushed`) and is
    /// forward of what tracking holds, and otherwise to what it was. The fetch is a cache's
    /// refresh, so any failure of it, a held lease included, fails nothing:
    /// the next fetch corrects it. A fetch of another that captured its old
    /// tips before the local move that follows is not failed by it (the
    /// transport leaves a tip moved past what it would write).
    fn track_from_fetch<P: SessionCredentialProvider>(
        &self,
        session: &mut SessionCredentials<P>,
        request: &SynchronizeRemoteRequest,
        owner: &RemoteReservation,
        plan: &RemoteRefPlan,
        configuration: &super::observation::ObservationConfiguration,
        pushed: git2::Oid,
    ) {
        let root = &request.root;
        let tracking_missing = || {
            git2::Repository::open(root).is_ok_and(|repository| {
                repository
                    .find_reference(target_ref(plan, &request.target).tracking_ref())
                    .is_err()
            })
        };
        let context = matches!(request.target, SynchronizationTarget::Context { .. });
        if configuration.fetch_and_push_share_endpoint() && !(context && tracking_missing()) {
            return;
        }
        let _ = self.with_synchronization_remote(
            VerifySshTransportRequest {
                root: root.clone(),
                direction: SshDirection::Fetch,
                approval: request.approval.clone(),
            },
            session,
            owner,
            plan,
            configuration,
            |r| r.fetch_exact_publication(plan, &request.target, pushed),
        );
    }

    /// What follows the one push of an open publication attempt, made by
    /// `push_call` with its intent durable before the effect: the record
    /// that it returned, the safe point after it, and a fresh advertisement
    /// of the push endpoint that must show `candidate`. The legacy Push
    /// intent is neither rewritten nor replayed.
    fn verify_attempt_push<P: SessionCredentialProvider>(
        &self,
        steps: &Steps<'_>,
        session: &mut SessionCredentials<P>,
        observer: &mut dyn SynchronizationObserver,
        candidate: git2::Oid,
    ) -> Result<Authority, SynchronizationError> {
        let Steps {
            request,
            owner,
            plan,
            configuration,
            primary_branch,
        } = *steps;
        let root = &request.root;
        decision(self.advance_synchronization_publication(
            root,
            owner,
            state::PublicationPhase::Returned,
            None,
        )?)?;
        self.synchronization_point(
            root,
            owner,
            RemoteOperationSafePoint::AfterPushReturn,
            observer,
        )?;
        let transport = VerifySshTransportRequest {
            root: root.clone(),
            direction: SshDirection::Push,
            approval: request.approval.clone(),
        };
        let verified = self
            .with_synchronization_remote(transport, session, owner, plan, configuration, |r| {
                r.fresh_advertisement()
            })
            .map_err(unverified_push_error)?;
        self.synchronization_boundary(root, owner)?;
        if self.inspect_synchronization_local(root, primary_branch, &request.target)? != candidate {
            return Err(SynchronizationError::RecoveryRequired);
        }
        let advertised = advertised_oid(&verified, target_ref(plan, &request.target).remote_ref())?;
        if advertised != Some(candidate) {
            return Err(SynchronizationError::RecoveryRequired);
        }
        if !self.synchronization_configuration_matches(root, plan, configuration)? {
            return Err(SynchronizationError::RecoveryRequired);
        }
        decision(self.advance_synchronization_publication(
            root,
            owner,
            state::PublicationPhase::Verified,
            advertised,
        )?)?;
        Ok(self.synchronization_publication_authority(root, owner)?)
    }
    /// Whether the published branch of the item is recorded as deleted, the
    /// primary at `primary` holds the last commit published on it, and the
    /// branch at `local` is past that commit: its deletion was the end of a
    /// merge, and `local` carries an edit made since.
    fn edited_after_merge(
        &self,
        root: &Path,
        plan: &RemoteRefPlan,
        kind: AuthoringKind,
        item_id: &crate::canonical::ItemId,
        primary: git2::Oid,
        local: git2::Oid,
    ) -> Result<bool, RepositoryError> {
        let shared = state::with_transaction(self, root, |tx, id| {
            merged_tip_in(tx, id, root, plan, kind, item_id)
        })?;
        let Some(shared) = shared else {
            return Ok(false);
        };
        let repository = git2::Repository::open(root).map_err(|_| state::recovery_required())?;
        Ok(super::poll::edited_past_merged_tip(
            &repository,
            primary,
            local,
            shared,
        ))
    }

    /// Endpoint-qualified proof stays in the existing envelope, never in Fetch
    /// history. Endpoint/plan edits monotonically fence configuration generations.
    fn synchronization_push_absence_boundary(
        &self,
        root: &Path,
        owner: &RemoteReservation,
        inherited: bool,
    ) -> Result<Option<PushAbsenceBoundary>, SynchronizationError> {
        state::with_transaction(self, root, |tx, id| {
            let current = reservation::owned(self, tx, id, owner)?;
            let own = (!inherited).then(|| owner.operation_id());
            // A resumed synchronization retries its own push intent that is
            // not known to have returned, so that intent is not an unanswered
            // push: the remote is observed before any retry.
            let unissued = inherited.then(|| owner.operation_id());
            Ok(push_absence(
                tx,
                id,
                root,
                current.generation,
                &current.target,
                own,
                unissued,
            )?
            .0)
        })
        .map_err(SynchronizationError::Repository)
    }

    /// The push-absence check: with `boundary`, the push endpoint, observed
    /// on a call of its own, must still advertise the target, or the
    /// synchronization is refused as `boundary` says.
    fn synchronization_push_absence_check<P: SessionCredentialProvider>(
        &self,
        steps: &Steps<'_>,
        session: &mut SessionCredentials<P>,
        boundary: PushAbsenceBoundary,
    ) -> Result<(), SynchronizationError> {
        let Steps {
            request,
            owner,
            plan,
            configuration,
            primary_branch,
        } = *steps;
        let actual =
            self.inspect_synchronization_local(&request.root, primary_branch, &request.target)?;
        let observed = self.synchronization_push_observation(
            request,
            session,
            owner,
            plan,
            configuration,
            actual,
        )?;
        if self.observation_configuration(&request.root, plan)? != *configuration {
            return Err(SynchronizationError::ExternalChange);
        }
        if observed.is_none() {
            return Err(boundary.error());
        }
        Ok(())
    }

    fn synchronization_push_observation<P: SessionCredentialProvider>(
        &self,
        request: &SynchronizeRemoteRequest,
        session: &mut SessionCredentials<P>,
        owner: &RemoteReservation,
        plan: &RemoteRefPlan,
        configuration: &super::observation::ObservationConfiguration,
        candidate: git2::Oid,
    ) -> Result<Option<git2::Oid>, SynchronizationError> {
        let transport = VerifySshTransportRequest {
            root: request.root.clone(),
            direction: SshDirection::Push,
            approval: request.approval.clone(),
        };
        let advertised = self.with_synchronization_remote(
            transport.clone(),
            session,
            owner,
            plan,
            configuration,
            |r| r.fresh_advertisement(),
        )?;
        self.synchronization_boundary(&request.root, owner)?;
        self.inspect_synchronization_local(
            &request.root,
            plan.primary()
                .remote_ref()
                .strip_prefix("refs/heads/")
                .ok_or(SynchronizationError::RecoveryRequired)?,
            &request.target,
        )?;
        let selected = target_ref(plan, &request.target);
        let oid = advertised_oid(&advertised, selected.remote_ref())?;
        if let Some(oid) = oid
            && oid != candidate
        {
            let repository = git2::Repository::open(&request.root)
                .map_err(|_| SynchronizationError::RecoveryRequired)?;
            // A commit already here was acquired by nothing: the listing
            // above is the push endpoint's own word for it.
            if repository.find_commit(oid).is_err() {
                self.acquire_push_target(
                    request,
                    session,
                    owner,
                    plan,
                    configuration,
                    &repository,
                    oid,
                )?;
                // Receive-pack proof after upload-pack object acquisition, never assume
                // that an upload-pack advertisement names the same current target.
                let fresh = self.with_synchronization_remote(
                    transport,
                    session,
                    owner,
                    plan,
                    configuration,
                    |r| r.fresh_advertisement(),
                )?;
                self.synchronization_boundary(&request.root, owner)?;
                if advertised_oid(&fresh, selected.remote_ref())? != Some(oid) {
                    return Err(SynchronizationError::ExternalChange);
                }
            }
        }
        Ok(oid)
    }

    /// Download the commit `oid`, which the push endpoint advertises for the
    /// target and which is not here, on the push target's own connection.
    /// A download that brings anything else is an external change. The
    /// caller proves `oid` again from the push endpoint's advertisement.
    #[allow(clippy::too_many_arguments)]
    fn acquire_push_target<P: SessionCredentialProvider>(
        &self,
        request: &SynchronizeRemoteRequest,
        session: &mut SessionCredentials<P>,
        owner: &RemoteReservation,
        plan: &RemoteRefPlan,
        configuration: &super::observation::ObservationConfiguration,
        repository: &git2::Repository,
        oid: git2::Oid,
    ) -> Result<(), SynchronizationError> {
        let transport = VerifySshTransportRequest {
            root: request.root.clone(),
            direction: SshDirection::Push,
            approval: request.approval.clone(),
        };
        let downloaded = self.with_synchronization_remote(
            transport,
            session,
            owner,
            plan,
            configuration,
            |r| r.download_push_target(plan, &request.target),
        )?;
        self.synchronization_boundary(&request.root, owner)?;
        if downloaded != Some(oid) || repository.find_commit(oid).is_err() {
            return Err(SynchronizationError::ExternalChange);
        }
        Ok(())
    }
    /// Binds a synchronization with no remote to publish to to its local
    /// head, under the repository's lease: the row it begins under its ID,
    /// tagged so that only the same target is taken up, is its index
    /// hand-off row (P-4), `synchronization-index-v1/<kind>/<item>/<oid>`
    /// (or `.../primary/<oid>`) at that head, of its item or of the primary,
    /// owing only that hand-off, as every synchronization's is. Older builds
    /// bound it under `synchronization-local-v1/`, a row of the whole
    /// repository; `local_synchronization_replay` still reads that one.
    fn bind_local_synchronization(
        &self,
        request: &SynchronizeRemoteRequest,
        primary: &str,
    ) -> Result<git2::Oid, SynchronizationError> {
        #[cfg(test)]
        tests::run_local_binding_hook(request.operation_id);
        let repository = git2::Repository::open(&request.root)
            .map_err(|_| SynchronizationError::RecoveryRequired)?;
        let observed = local_oid(&inspected_target(
            self,
            &request.root,
            primary,
            &request.target,
        )?)?;
        let _lease = repository_lease(
            &repository,
            &request.root,
            RepositoryOperation::RefreshRepository,
        )?;
        let oid = local_oid(&local_target(
            self,
            &request.root,
            primary,
            &request.target,
        )?)?;
        if oid != observed {
            return Err(SynchronizationError::ExternalChange);
        }
        let _guard = cache_write_guard(
            &self.registry_path,
            &request.root,
            RepositoryOperation::RefreshRepository,
        )?;
        let mut connection = open_registry(&self.registry_path, &mut |_| {})
            .map_err(|_| SynchronizationError::RecoveryRequired)?;
        crate::repository::recovery::begin_or_reconcile_local_synchronization(
            &mut connection,
            &request.root,
            RepositoryOperation::RefreshRepository,
            request.operation_id,
            &crate::repository::recovery::synchronization_index_target(&request.target, oid),
            self.clock.now().unix_timestamp(),
        )
        .map_err(|_| SynchronizationError::RecoveryRequired)?;
        Ok(oid)
    }

    /// The local head a synchronization with no remote to publish to bound
    /// under `request`'s ID, when its row is there: the hand-off row
    /// `bind_local_synchronization` begins, or the `synchronization-local-v1/`
    /// row an older build bound it with. Any other row under the ID is a
    /// mismatch. It is asked only when no remote row is under the ID, so a
    /// hand-off row there is no remote synchronization's.
    fn local_synchronization_replay(
        &self,
        request: &SynchronizeRemoteRequest,
    ) -> Result<Option<git2::Oid>, SynchronizationError> {
        let row = refresh_row(self, request)?;
        let Some((root, action, matcher, _, step)) = row else {
            return Ok(None);
        };
        refuse_abandoned_refresh(request, step.as_deref())?;
        if root != request.root.to_string_lossy() || action != "refresh" {
            return Err(identity_mismatch());
        }
        let Some((identity, oid)) = matcher.rsplit_once('/') else {
            return Err(identity_mismatch());
        };
        let oid = git2::Oid::from_str(oid).map_err(|_| identity_mismatch())?;
        if identity != local_refresh_identity(&request.target)
            && matcher
                != crate::repository::recovery::synchronization_index_target(&request.target, oid)
        {
            return Err(identity_mismatch());
        }
        Ok(Some(oid))
    }
    /// The index hand-off of a synchronization that came to `outcome`, and
    /// whose own local update changed `changed`: its local index step
    /// (`synchronization_index_hand_off`), and then, for one with a remote
    /// row, of `target`, that row's debt cleared.
    fn synchronization_refresh(
        &self,
        request: &SynchronizeRemoteRequest,
        target: Option<&RemoteOperationTarget>,
        outcome: SynchronizationOutcome,
        changed: &[ContextKey],
    ) -> Result<SynchronizationResult, SynchronizationError> {
        let indexed = self.synchronization_index_hand_off(request, changed, outcome)?;
        let SynchronizationResult::Complete(outcome) = indexed else {
            return Ok(indexed);
        };
        let finished = match target {
            None => true,
            Some(target) => hand_off_step(
                self.finish_synchronization_index(&request.root, request.operation_id, target)
                    .map(|()| true),
            )?,
        };
        Ok(if finished {
            SynchronizationResult::Complete(outcome)
        } else {
            SynchronizationResult::IndexPending(IndexPending::new(outcome))
        })
    }

    /// The local index step of a synchronization that came to `outcome`,
    /// under a local `refresh` row of the synchronization's own ID:
    /// `Complete` once the index holds what the synchronization changed,
    /// and `IndexPending` while it is owed.
    ///
    /// The row's target says what it hands off. A synchronization that
    /// published, or found the remote current, begins a row of its item, or
    /// of the primary (P-4): `recovery::synchronization_index_target`, at the
    /// authoritative commit, owing that context. One with no remote to
    /// publish to began that row, at the local head it bound, when it bound
    /// it (`bind_local_synchronization`), and takes it up here. Its step
    /// indexes that context alone, never the whole repository. A merge or a
    /// fast-forward this call made (`changed`) is indexed with no prior
    /// basis comparison (`index_contexts`, which still checks the basis of
    /// what it observed under the lease before it stores): it moved the
    /// context. Otherwise the context is indexed only when its basis no
    /// longer holds or it is marked dirty (`complete_hand_off_unobserved`),
    /// as an earlier call's local update, a conflict's resolution or a
    /// commit made outside Manyhands leaves it; a push alone, or a binding
    /// with nothing to publish, observes nothing.
    ///
    /// A lifecycle's child, a close's or a promotion's synchronization,
    /// begins no row: its hand-off is its parent's, whose exit indexes what
    /// the child changed in its one index step (P-4, Task 22). It is so
    /// whether its parent runs it or it is taken up under its own ID
    /// (`operation resume`): it is known by its parent's record
    /// (`lifecycle_record::is_child`). Its local update marked its context
    /// dirty, so until that exit the context reads as owed an indexing.
    ///
    /// What keeps today's refresh of the whole repository: what an older
    /// build began under the ID, which is taken up as it is: a row with no
    /// target (a lifecycle child's included), or the
    /// `synchronization-local-v1/` row it bound a synchronization with no
    /// remote to publish to with. A completed one of those is the hand-off
    /// done, as before.
    fn synchronization_index_hand_off(
        &self,
        request: &SynchronizeRemoteRequest,
        changed: &[ContextKey],
        outcome: SynchronizationOutcome,
    ) -> Result<SynchronizationResult, SynchronizationError> {
        let authoritative = !matches!(outcome, SynchronizationOutcome::PublishPending { .. });
        // An index that cannot be read now owes the hand-off, as one that
        // cannot be written does (`hand_off_step`).
        let lifecycle_child = authoritative
            && match state::with_transaction(self, &request.root, |tx, _| {
                crate::repository::promotion::lifecycle_record::is_child(tx, request.operation_id)
            }) {
                Ok(child) => child,
                Err(_) => {
                    return Ok(SynchronizationResult::IndexPending(IndexPending::new(
                        outcome,
                    )));
                }
            };
        // The local row under the ID, when the journal can be read. One
        // that was abandoned is `completed` and is not a refresh that
        // was done: the synchronization is refused, and nothing is
        // written or reported as complete under it. A lifecycle's child
        // that cannot read it cannot tell whether an older build began its
        // hand-off there: it owes the hand-off.
        let row = match refresh_row(self, request) {
            Ok(row) => row,
            Err(_) if lifecycle_child => {
                return Ok(SynchronizationResult::IndexPending(IndexPending::new(
                    outcome,
                )));
            }
            Err(_) => None,
        };
        if let Some((_, _, _, _, step)) = &row {
            refuse_abandoned_refresh(request, step.as_deref())?;
        }
        // A lifecycle's child begins no hand-off of its own (P-4, Task 22).
        // What its local update changed it marked dirty under its lease
        // (`mark_local_update`), before the update and after it; its parent's
        // record names it by its role; and the parent's exit indexes it, with
        // the parent's own contexts, in one step. Its remote row's debt is
        // then cleared as any hand-off's is. Only a row an older build began
        // under its ID is taken up here, below.
        if lifecycle_child && row.is_none() {
            return Ok(SynchronizationResult::Complete(outcome));
        }
        let stored = row.as_ref().map(|(_, _, stored, _, _)| stored.as_str());
        // What an older build began: a row with no target, or the local
        // binding of the whole repository.
        let mut older = stored.is_some_and(str::is_empty);
        let matcher = match &outcome {
            SynchronizationOutcome::PublishPending {
                target, local_oid, ..
            } => {
                let bound = format!("{}/{local_oid}", local_refresh_identity(target));
                if stored == Some(bound.as_str()) {
                    older = true;
                    bound
                } else {
                    crate::repository::recovery::synchronization_index_target(target, *local_oid)
                }
            }
            _ if lifecycle_child => String::new(),
            SynchronizationOutcome::Published { target, oid }
            | SynchronizationOutcome::AlreadyCurrent { target, oid } => {
                crate::repository::recovery::synchronization_index_target(target, *oid)
            }
        };
        let completed = row.is_some_and(|(root, action, stored, state, _)| {
            root == request.root.to_string_lossy()
                && action == "refresh"
                && (stored == matcher || (authoritative && stored.is_empty()))
                && state == "completed"
        });
        let refresh = RefreshRepositoryRequest {
            root: request.root.clone(),
            operation_id: request.operation_id,
        };
        let indexed = completed
            || hand_off_step(if !lifecycle_child && !older {
                self.index_synchronization_hand_off(
                    refresh,
                    &matcher,
                    hand_off_context(&request.target),
                    changed,
                )
            } else {
                self.refresh_repository_target(refresh, &matcher, true)
                    .map(|refreshed| matches!(refreshed, RefreshOutcome::Refreshed { .. }))
            })?;
        Ok(if indexed {
            SynchronizationResult::Complete(outcome)
        } else {
            SynchronizationResult::IndexPending(IndexPending::new(outcome))
        })
    }
}
impl RepositoryService {
    /// Whether the synchronization `operation_id` of `target` is a
    /// lifecycle's child (`lifecycle_record::is_child`) whose context, the
    /// one its local update changes, the index does not hold yet. Its
    /// hand-off is its parent's exit (Task 22), so a child taken up under
    /// its own ID that completed is answered as owing nothing but a refresh,
    /// as a completed save's replay is (R-SDD-16). A parent's record that
    /// cannot be read is read as a child's: what decides is then whether the
    /// index holds the context, so a dirty one is not answered `current`
    /// (design decision 8), and one the index holds owes nothing.
    pub(crate) fn lifecycle_child_owes_its_parent(
        &self,
        root: &Path,
        operation_id: OperationId,
        target: &SynchronizationTarget,
    ) -> bool {
        state::with_transaction(self, root, |tx, _| {
            crate::repository::promotion::lifecycle_record::is_child(tx, operation_id)
        })
        .unwrap_or(true)
            && !self.contexts_indexed(root, &[hand_off_context(target)])
    }

    /// The index step of a lifecycle's child of `target` taken up under its
    /// own ID (R-SDD-66): its parent is not running in that call, so the
    /// child indexes its one context itself, in the step its parent's exit
    /// runs (`index_lifecycle_exit`), and the parent's later exit finds it
    /// clean. Says what the step came to. A step that did not complete
    /// leaves the context marked, and the row it left pending is closed
    /// (`close_pending_refresh`): nothing would take it up, and it would
    /// refuse the refresh that brings the index up to date. A row that could
    /// not be closed, or that a call is at work under, is said to be pending
    /// still (`LifecycleIndexStep::PendingUnderOperation`), as folder create
    /// says of its own.
    pub(crate) fn index_lifecycle_child(
        &self,
        root: &Path,
        target: &SynchronizationTarget,
    ) -> LifecycleIndexStep {
        self.index_lifecycle_exit(root, &[hand_off_context(target)])
    }
}
/// The context a synchronization of `target` changes and publishes: the
/// item's, or the primary.
fn hand_off_context(target: &SynchronizationTarget) -> ContextKey {
    match target {
        SynchronizationTarget::Primary => ContextKey::Primary,
        SynchronizationTarget::Context { item_id, .. } => ContextKey::Item(item_id.clone()),
    }
}
/// Records the arrivals of a synchronization's move of the local primary from
/// `before` to `after`, once it has been made; a move of a ticket's or a
/// document's branch is not the primary's and records nothing.
fn record_primary_arrivals(
    service: &RepositoryService,
    root: &Path,
    target: &SynchronizationTarget,
    operation: &OperationId,
    before: git2::Oid,
    after: git2::Oid,
) {
    if matches!(target, SynchronizationTarget::Primary) {
        crate::repository::item_merges::record_after_move(service, root, operation, before, after);
    }
}
/// Marks the context a synchronization of `target` updates dirty, as a
/// checkpoint marks the context it commits to, under the repository lease
/// the update holds. It is marked once the update's intent is recorded and
/// before Git is touched, so the context reads as owed an indexing from
/// before the update, as a row's owed contexts do from its creation; no
/// index store can clear the mark before the update is made, since a store
/// takes that lease. It is marked again once the update is made.
fn mark_local_update(
    service: &RepositoryService,
    root: &Path,
    target: &SynchronizationTarget,
) -> Result<(), SynchronizationError> {
    mark_updated_context(service, root, hand_off_context(target))
}
/// Marks `context`, which a synchronization's local update moves, dirty;
/// see `mark_local_update`.
fn mark_updated_context(
    service: &RepositoryService,
    root: &Path,
    context: ContextKey,
) -> Result<(), SynchronizationError> {
    crate::repository::mark_contexts_dirty(
        &service.registry_path,
        root,
        &[context],
        RepositoryOperation::RepositorySnapshot,
    )
    .map_err(SynchronizationError::from)
}
/// Whether a step of a synchronization's index hand-off that answered
/// `result` is done (`true`), or owed to the synchronization's resume or
/// retry (`false`), which `IndexPending` reports; or the refusal answered
/// in its place.
///
/// Owed: an index that is held by another owner, or was left dirty because
/// a basis moved; a row of another operation in the hand-off's way (Table
/// B), or a yielding poll; a busy lease; an index or registry that cannot be
/// read or written; a failure the row is left `failed` at. Each clears, and
/// the same request then completes the hand-off.
///
/// Refused: `OperationMismatch` and `OperationAbandoned`, a refusal of the
/// ID itself, which every resume and retry would meet again. Answering one
/// as owed would send its caller to a resume that cannot complete, and hide
/// the refusal; it is answered as itself.
fn hand_off_step(result: Result<bool, RepositoryError>) -> Result<bool, SynchronizationError> {
    match result {
        Ok(done) => Ok(done),
        Err(error)
            if matches!(
                error.kind,
                RepositoryErrorKind::OperationMismatch | RepositoryErrorKind::OperationAbandoned
            ) =>
        {
            Err(error.into())
        }
        Err(_) => Ok(false),
    }
}
#[cfg(test)]
impl RepositoryService {
    /// The publication remote's plan, `origin`'s, recorded in the index of
    /// `root`.
    pub(in super::super) fn configure_origin_plan_for_testing(&self, root: &Path) -> RemoteRefPlan {
        let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
        state::with_transaction(self, root, |tx, id| {
            state::configure(tx, id, Some(&plan), state::ConfigurationChange::Plan)
        })
        .unwrap();
        plan
    }

    /// A synchronization of `target` under `operation`, classified with no
    /// transport as having published `oid` (`published`), or as having
    /// found the remote current at it: its reservation's own checkpoints,
    /// under `plan`, stand in for the fetch and the push, and its remote row
    /// is completed, owing only its index hand-off, with no local row under
    /// its ID. The request that replays it, which runs that hand-off, is
    /// returned.
    pub(in super::super) fn classified_synchronization_for_testing(
        &self,
        root: &Path,
        plan: &RemoteRefPlan,
        target: &SynchronizationTarget,
        operation: OperationId,
        oid: git2::Oid,
        published: bool,
    ) -> SynchronizeRemoteRequest {
        let RemoteReservationOutcome::Reserved(owner) = self
            .reserve_remote_operation(root, operation, &target.operation_target(plan))
            .unwrap()
        else {
            panic!("the classified synchronization's reservation");
        };
        self.checkpoint_synchronization(
            root,
            &owner,
            Checkpoint::FetchPrepared,
            &Evidence::default(),
        )
        .unwrap();
        self.remote_safe_point(root, &owner, RemoteOperationSafePoint::BeforeFetch)
            .unwrap();
        let observation =
            RemoteRefObservation::from_advertisement(plan, "refs/heads/main", oid, Some(oid))
                .unwrap();
        reservation::commit_observation_batch(self, root, &owner, plan, &[observation], 1).unwrap();
        let evidence = Evidence {
            expected_oid: Some(oid),
            local_oid: Some(oid),
            tracking_oid: Some(oid),
            primary_tracking_oid: Some(oid),
            push_oid: Some(oid),
            push_advertised_oid: Some(oid),
        };
        self.checkpoint_synchronization(root, &owner, Checkpoint::PushVerified, &evidence)
            .unwrap();
        let authority = if published {
            Authority::Published(oid)
        } else {
            Authority::AlreadyCurrent(oid)
        };
        self.classify_synchronization(root, &owner, authority)
            .unwrap();
        SynchronizeRemoteRequest {
            root: root.into(),
            operation_id: operation,
            target: target.clone(),
            approval: None,
            confirmed_identity: None,
            restart: false,
        }
    }
}
/// Record where a synchronization began when the evidence does not say, as the
/// consented local tip does for `republish_reserved`: `FetchPrepared` is the
/// only checkpoint that establishes `expected_oid`, and a restarted row skips
/// it. `reconcile_synchronization` does the same for the stored row. A
/// recorded value is never overwritten.
fn backfill_expected_oid(evidence: &mut Evidence, local: git2::Oid) {
    evidence.expected_oid.get_or_insert(local);
}

/// What the push evidence of the earlier synchronizations of `target`'s
/// context says of an absence at the push endpoint, for a synchronization
/// under `generation`: the classification `synchronization_push_absence_boundary`
/// gives, which `republish_evidence` reads too, with no reservation. `own`
/// is an operation left out of it: the synchronization's own, unless it
/// inherited an earlier call's push.
///
/// `unissued` is the resuming synchronization's own operation, when it
/// inherited an earlier call's push: its intent still at `PushPrepared`, with
/// no publication attempt or authority, for a context never published, is not
/// known to have returned. `PushPrepared` is recorded before the push is
/// issued, so a dropped connection can leave it after a push that landed;
/// the remote is observed before any retry, and the push is retried rather
/// than counted. At `PushReturned`, with publication evidence, or for any
/// other operation's row, the intent stays an unanswered push.
///
/// The second value is the commit the newest publication of the context
/// put there, among those the classification counts as proven: `None` with
/// no such publication. The third is the commit of every publication the
/// classification counts, proven or an intent, compatible or not, in row
/// order: `None` for one whose commit is not recorded.
fn push_absence(
    connection: &rusqlite::Connection,
    id: i64,
    root: &Path,
    generation: i64,
    target: &RemoteOperationTarget,
    own: Option<OperationId>,
    unissued: Option<OperationId>,
) -> Result<PushAbsence, RepositoryError> {
    let Some((kind, item_id)) = target.item() else {
        return Ok((None, None, Vec::new()));
    };
    // R1 retires only the previous context's publication history. New
    // ambiguous/verified attempts must still fence absence, even before
    // classification consumes the retirement. No timestamp/ULID ordering
    // or mere absence is retirement proof: require a validated retained
    // row, no masking state, and ancestry inside its actually retired tip.
    use rusqlite::OptionalExtension;
    let snapshot = state::read_snapshot(connection, id)?;
    let retired: Option<String> = connection.query_row(
        "SELECT retired_oid FROM retired_contexts WHERE repository_id=?1 AND kind=?2 AND item_id=?3 AND NOT EXISTS(SELECT 1 FROM remote_context_states WHERE repository_id=?1 AND kind=?2 AND item_id=?3)",
        rusqlite::params![id,authoring_kind_segment(&kind),item_id.to_string()], |row| row.get(0)
    ).optional().map_err(|_|state::recovery_required())?;
    let never_published = snapshot.fetch_publication_evidence_for(kind, item_id)
        == RemotePublicationEvidence::NeverPublished;
    let retired = retired
        .filter(|_| never_published)
        .map(|oid| git2::Oid::from_str(&oid).map_err(|_| state::recovery_required()))
        .transpose()?;
    let repository = retired
        .map(|_| git2::Repository::open(root).map_err(|_| state::recovery_required()))
        .transpose()?;
    let mut query = connection.prepare("SELECT operation_ulid FROM remote_operation_records WHERE repository_id=?1 AND action='synchronize_context' AND kind=?2 AND item_id=?3").map_err(|_|state::recovery_required())?;
    let ids = query
        .query_map(
            rusqlite::params![id, authoring_kind_segment(&kind), item_id.to_string()],
            |row| row.get::<_, String>(0),
        )
        .map_err(|_| state::recovery_required())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| state::recovery_required())?;
    let mut verified = false;
    let mut ambiguous = false;
    // The row and the ID of the newest operation not the caller's whose
    // push made the absence ambiguous.
    let mut ambiguous_by: Option<(i64, OperationId)> = None;
    let mut incompatible = false;
    // The row and the commit of the newest proven publication.
    let mut newest: Option<(i64, git2::Oid)> = None;
    let mut counted = Vec::new();
    for operation in ids {
        let operation = OperationId::parse(&operation).map_err(|_| state::recovery_required())?;
        if Some(operation) == own {
            continue;
        }
        let record = state::read_operation(connection, id, operation)?
            .ok_or_else(state::recovery_required)?;
        if record.generation > generation
            || record.target.local_branch() != target.local_branch()
            || record.target.context_ref().map(RemoteRefTarget::remote_ref)
                != target.context_ref().map(RemoteRefTarget::remote_ref)
        {
            return Err(state::recovery_required());
        }
        let evidence = &record.sync_evidence;
        // A verified newest publication attempt is the same proof as a
        // legacy PushVerified checkpoint: absence afterwards is deletion.
        let attempt = state::latest_publication_attempt(connection, &record)?;
        let attempt_verified = attempt
            .as_ref()
            .is_some_and(|attempt| attempt.phase == state::PublicationPhase::Verified);
        let proven = record.authority.is_some()
            || attempt_verified
            || record.sync_checkpoint == Some(Checkpoint::PushVerified)
                && evidence.push_oid.is_some()
                && evidence.push_advertised_oid == evidence.push_oid;
        // A push the remote refused, as its operation ended, was answered:
        // nothing of it is on the remote (`acknowledge_refused_push`). So
        // was one whose operation the person abandoned, having seen what
        // the row last saw of the remote (`close_abandoned`): only that
        // records a push at `push_returned` refused.
        let refused = record.phase == RemoteOperationPhase::Cancelled
            && record.outcome == Some(RemoteOutcomeCategory::ProtocolRejected)
            && matches!(
                record.sync_checkpoint,
                Some(Checkpoint::PushPrepared | Checkpoint::PushReturned)
            );
        let retried = Some(operation) == unissued
            && never_published
            && attempt.is_none()
            && record.authority.is_none()
            && record.sync_checkpoint == Some(Checkpoint::PushPrepared);
        let intent = !refused
            && !retried
            && evidence.push_oid.is_some()
            && matches!(
                record.sync_checkpoint,
                Some(Checkpoint::PushPrepared | Checkpoint::PushReturned)
            );
        if proven || intent {
            let published = record
                .authority
                .map(|a| a.oid())
                .or(attempt.and_then(|a| a.candidate_oid))
                .or(evidence.push_oid);
            if let (Some(retired), Some(repo), Some(published)) =
                (retired, repository.as_ref(), published)
                && (retired == published
                    || repo
                        .graph_descendant_of(retired, published)
                        .map_err(|_| state::recovery_required())?)
            {
                continue;
            }
            counted.push(published);
            if record.generation != generation || record.target != *target {
                incompatible = true;
            } else if proven {
                verified = true;
                if let Some(published) = published
                    && newest.is_none_or(|(at, _)| record.id > at)
                {
                    newest = Some((record.id, published));
                }
            } else {
                ambiguous = true;
                let foreign = Some(operation) != own && Some(operation) != unissued;
                if foreign && ambiguous_by.is_none_or(|(at, _)| record.id > at) {
                    ambiguous_by = Some((record.id, operation));
                }
            }
        }
    }
    Ok((
        if verified {
            Some(PushAbsenceBoundary::Deleted)
        } else if ambiguous {
            Some(PushAbsenceBoundary::Ambiguous {
                blocker: ambiguous_by.map(|(_, operation)| operation),
            })
        } else if incompatible {
            Some(PushAbsenceBoundary::Unknown)
        } else {
            None
        },
        newest,
        counted,
    ))
}

/// What `push_absence` classifies: the boundary, the journal row and the
/// commit of the newest proven publication, and the commit of every
/// publication it counts.
type PushAbsence = (
    Option<PushAbsenceBoundary>,
    Option<(i64, git2::Oid)>,
    Vec<Option<git2::Oid>>,
);

/// How the deletion of an item's published editing branch is recorded, as
/// the preview of `item republish` reads it (fact 55): from the records the
/// refusals of `item sync` use (fact 36), with no reservation and no
/// connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DeletionEvidence {
    /// A fetch found the published branch gone, and marked it
    /// `remotely_deleted`.
    Fetched,
    /// No fetch records the branch, and the push evidence of its
    /// publication is classified `Deleted`: a synchronization finds it gone
    /// at the push endpoint.
    Pushed,
    /// The push evidence is classified `Ambiguous`: a push was intended
    /// that nothing proved.
    Ambiguous,
    /// The push evidence is classified `Unknown`: it is of another
    /// configuration.
    Unknown,
    /// No deletion is recorded: the branch was never published, or a fetch
    /// last found it there, its deletion not yet observed.
    None,
}

/// What `republish_evidence` reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RepublishEvidence {
    pub(crate) deletion: DeletionEvidence,
    /// The commit last published on the branch, as the record of its
    /// deletion holds it: what a fetch last found there, or what the newest
    /// proven push put there. `None` for no recorded deletion.
    pub(crate) last_published: Option<git2::Oid>,
}

impl RepublishEvidence {
    /// Whether the deletion is recorded: only then is a republish previewed.
    pub(crate) fn deleted(&self) -> bool {
        matches!(
            self.deletion,
            DeletionEvidence::Fetched | DeletionEvidence::Pushed
        )
    }
}

/// What the owner of an `item republish` consented to, as its preview
/// showed it: the branch to push, the commit last published there, and
/// exactly the local commit to push (decision 11).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RepublishConsent {
    /// The branch, as its full reference name.
    pub(crate) branch: String,
    pub(crate) last_published: Option<git2::Oid>,
    pub(crate) local: git2::Oid,
}

/// What `republish_evidence_in` reads: the evidence, the commit of every
/// publication the push-absence classification counts in row order (`None`
/// for one whose commit is not recorded), and the journal row of the newest
/// proven one.
pub(crate) type RepublishRead = (RepublishEvidence, Vec<Option<git2::Oid>>, Option<i64>);

/// `republish_evidence` over a registry transaction, for the plan of the
/// repository at `root`. A closure's prepare reads it in its own
/// read-only transaction.
pub(crate) fn republish_evidence_in(
    tx: &rusqlite::Connection,
    id: i64,
    root: &Path,
    plan: &RemoteRefPlan,
    kind: AuthoringKind,
    item_id: &crate::canonical::ItemId,
) -> Result<RepublishRead, RepositoryError> {
    use rusqlite::OptionalExtension;
    let target = SynchronizationTarget::Context {
        kind,
        item_id: item_id.clone(),
    }
    .operation_target(plan);
    let generation = state::generation(tx, id)?;
    let (boundary, newest, counted) = push_absence(tx, id, root, generation, &target, None, None)?;
    let proven = newest.map(|(_, published)| published);
    let fetched: Option<(String, Option<String>)> = tx
        .query_row(
            "SELECT state, last_advertised_oid FROM remote_context_states
                  WHERE repository_id = ?1 AND kind = ?2 AND item_id = ?3",
            rusqlite::params![id, authoring_kind_segment(&kind), item_id.to_string()],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(|_| state::recovery_required())?;
    let none = |deletion| RepublishEvidence {
        deletion,
        last_published: None,
    };
    // History lost (a row, or the cache-loss flag) but a tracking ref
    // says a fetch once saw the branch, and a current batch does not
    // advertise it now: a deletion, last published at the tracking ref.
    let lost_then_gone = if fetched
        .as_ref()
        .is_none_or(|(state, _)| state == "history_unknown")
    {
        let snapshot = state::read_snapshot(tx, id)?;
        let target = plan.context(kind, item_id);
        if snapshot.fetch_publication_evidence_for(kind, item_id)
            == RemotePublicationEvidence::HistoryUnknown
            && snapshot.has_current_batch()
            && !snapshot
                .observations()
                .iter()
                .any(|observation| observation.remote_ref() == Some(target.remote_ref()))
        {
            git2::Repository::open(root)
                .map_err(|_| state::recovery_required())?
                .refname_to_id(target.tracking_ref())
                .ok()
        } else {
            None
        }
    } else {
        None
    };
    let evidence = match (boundary, fetched) {
        (Some(PushAbsenceBoundary::Ambiguous { .. }), _) => none(DeletionEvidence::Ambiguous),
        (Some(PushAbsenceBoundary::Unknown), _) => none(DeletionEvidence::Unknown),
        (Some(PushAbsenceBoundary::Deleted) | None, Some((state, advertised)))
            if state == "remotely_deleted" =>
        {
            RepublishEvidence {
                deletion: DeletionEvidence::Fetched,
                last_published: advertised
                    .map(|oid| git2::Oid::from_str(&oid).map_err(|_| state::recovery_required()))
                    .transpose()?,
            }
        }
        // A fetch last found the branch there.
        (Some(PushAbsenceBoundary::Deleted) | None, Some((state, _)))
            if matches!(state.as_str(), "observed" | "unmaterialized" | "malformed") =>
        {
            none(DeletionEvidence::None)
        }
        (None, _) if lost_then_gone.is_some() => RepublishEvidence {
            deletion: DeletionEvidence::Fetched,
            last_published: lost_then_gone,
        },
        (Some(PushAbsenceBoundary::Deleted), _) => RepublishEvidence {
            deletion: DeletionEvidence::Pushed,
            last_published: proven,
        },
        (None, _) => none(DeletionEvidence::None),
    };
    Ok((evidence, counted, newest.map(|(row, _)| row)))
}

/// The commit the newest proven push of the item's context put on its
/// remote branch, when no fetch has seen that branch gone and no push
/// evidence of it is ambiguous or of another configuration. It is what a
/// guarded delete of a branch with no tracking ref expects: a branch that
/// holds any other commit has moved and is not deleted. `None` when the
/// context was never pushed or the evidence does not say.
pub(crate) fn pushed_tip_in(
    tx: &rusqlite::Connection,
    id: i64,
    root: &Path,
    plan: &RemoteRefPlan,
    kind: AuthoringKind,
    item_id: &crate::canonical::ItemId,
) -> Result<Option<git2::Oid>, RepositoryError> {
    let (evidence, ..) = republish_evidence_in(tx, id, root, plan, kind, item_id)?;
    // `Pushed` is a proven push no fetch has yet seen the branch of: it
    // stands until a fetch says otherwise.
    if !matches!(
        evidence.deletion,
        DeletionEvidence::None | DeletionEvidence::Pushed
    ) {
        return Ok(None);
    }
    let target = SynchronizationTarget::Context {
        kind,
        item_id: item_id.clone(),
    }
    .operation_target(plan);
    let generation = state::generation(tx, id)?;
    let (_, newest, _) = push_absence(tx, id, root, generation, &target, None, None)?;
    Ok(newest.map(|(_, published)| published))
}

/// The last commit published on the item's branch when its deletion is
/// recorded and every publication the push evidence counts is recorded and
/// lies at or below it, so that whatever holds it holds all of them. `None`
/// otherwise, including for ambiguous, unknown or newer unrecorded push
/// evidence: the deletion then stands. Poll and synchronization read the
/// same evidence through this.
pub(crate) fn merged_tip_in(
    tx: &rusqlite::Connection,
    id: i64,
    root: &Path,
    plan: &RemoteRefPlan,
    kind: AuthoringKind,
    item_id: &crate::canonical::ItemId,
) -> Result<Option<git2::Oid>, RepositoryError> {
    let (evidence, counted, _) = republish_evidence_in(tx, id, root, plan, kind, item_id)?;
    let Some(shared) = evidence.last_published.filter(|_| evidence.deleted()) else {
        return Ok(None);
    };
    let repository = git2::Repository::open(root).map_err(|_| state::recovery_required())?;
    Ok(counted
        .iter()
        .all(|published| {
            published.is_some_and(|oid| {
                oid == shared || repository.graph_descendant_of(shared, oid) == Ok(true)
            })
        })
        .then_some(shared))
}

impl RepositoryService {
    /// How the deletion of the editing branch of the item `item_id`, of
    /// `kind`, in the repository at `root` is recorded. Read only: it
    /// takes no reservation and makes no connection.
    ///
    /// The push evidence is asked first, as `item sync` asks it before it
    /// plans: `Ambiguous` or `Unknown` evidence is what that synchronization
    /// would be refused for, whatever a fetch recorded. Otherwise a fetch
    /// that found the published branch gone is the deletion; one that last
    /// found it there says none is recorded yet; and with no fetch of it,
    /// push evidence classified `Deleted` is.
    pub(crate) fn republish_evidence(
        &self,
        root: &Path,
        kind: AuthoringKind,
        item_id: &crate::canonical::ItemId,
    ) -> Result<RepublishEvidence, RepositoryError> {
        let ConfigurationInspection::Valid(config) = read_configuration(root)? else {
            return Err(state::recovery_required());
        };
        let Some(remote_name) = config.publication_remote.as_ref() else {
            return Err(state::recovery_required());
        };
        let plan = RemoteRefPlan::from_configuration(remote_name, &config.primary_branch)
            .map_err(|_| state::recovery_required())?;
        state::with_transaction(self, root, |tx, id| {
            republish_evidence_in(tx, id, root, &plan, kind, item_id).map(|(evidence, ..)| evidence)
        })
    }

    /// The push-only path of `item republish` (decision 11, R-18): the
    /// editing branch of `request`'s item, which the remote deleted, is
    /// pushed again at exactly the local commit its owner consented to, and
    /// nothing is integrated. The next `item sync` integrates primary as
    /// usual.
    ///
    /// It opens, fetches and pushes through the steps a synchronization
    /// takes (`open_synchronization`, `fetch_and_observe`,
    /// `push_and_verify`), and differs from one only where the consent
    /// stands in for its checks:
    ///
    /// - The operation is recorded in the remote journal as a
    ///   synchronization of the context (fact 78), and holds the
    ///   reservation with every check of it, an unfinished local-context
    ///   sync's among them (fact 80).
    /// - It proves the branch absent at both endpoints. A context
    ///   advertised again, or a local tip other than `consent.local`, is
    ///   `ExternalChange`, before any push.
    /// - It pushes that commit, with no plan and none of the push-absence
    ///   boundary and per-record refusal that refuse a deleted branch to
    ///   `item sync`: the consent replaces them. A branch recreated
    ///   elsewhere meanwhile is refused by the remote, `PushRejected`.
    /// - An error read after the push returned that says something changed
    ///   is `RecoveryRequired` (`AfterThePush::Unverified`), so that
    ///   `ExternalChange` is never said once something may be on the remote.
    ///
    /// A change since the preview, or a push the remote refused, ends the
    /// operation as a cancellation would, with nothing of it on the remote:
    /// the reservation is let go, and the answer is final. A refused push is
    /// recorded as refused, so that its intent does not make the deletion
    /// read as ambiguous to the next prepare. That is not so for an
    /// operation that began with an earlier call's push unaccounted for:
    /// such a change is `RecoveryRequired`, and the operation is left.
    /// Any other stop leaves the operation as a synchronization's is, for
    /// the same request to take up with `restart`, which asks the remote
    /// what it holds before it pushes again. An operation with its outcome
    /// is replayed, and a cancelled one is final.
    pub(crate) fn republish_context<P: SessionCredentialProvider>(
        &self,
        mut request: SynchronizeRemoteRequest,
        consent: &RepublishConsent,
        session: &mut SessionCredentials<P>,
        observer: &mut dyn SynchronizationObserver,
    ) -> Result<SynchronizationResult, SynchronizationError> {
        let existing = match self.open_synchronization(&mut request, None)? {
            Opened::Replayed(result) => return Ok(result),
            Opened::Taken(existing) => *existing,
        };
        let root = request.root.clone();
        let SynchronizationTarget::Context { kind, item_id } = request.target.clone() else {
            return Err(SynchronizationError::RecoveryRequired);
        };
        let ConfigurationInspection::Valid(config) = read_configuration(&root)? else {
            return Err(SynchronizationError::RecoveryRequired);
        };
        let Some(remote_name) = config.publication_remote.as_ref() else {
            return Err(SynchronizationError::RecoveryRequired);
        };
        let plan = RemoteRefPlan::from_configuration(remote_name, &config.primary_branch)
            .map_err(|_| SynchronizationError::RecoveryRequired)?;
        let target = request.target.operation_target(&plan);
        if target_ref(&plan, &request.target).remote_ref() != consent.branch {
            return Err(SynchronizationError::ExternalChange);
        }
        // A new operation: what was consented to is still what is recorded
        // and what is checked out, before anything is reserved.
        if existing.is_none() {
            let evidence = self.republish_evidence(&root, kind, &item_id)?;
            if !evidence.deleted() || evidence.last_published != consent.last_published {
                return Err(SynchronizationError::ExternalChange);
            }
            if self.inspect_synchronization_local(&root, &config.primary_branch, &request.target)?
                != consent.local
            {
                return Err(SynchronizationError::ExternalChange);
            }
        }
        let configuration = self.observation_configuration(&root, &plan)?;
        state::with_transaction(self, &root, |tx, id| {
            state::configure_endpoints(tx, id, &plan, &configuration.endpoint_digest())
        })?;
        let prior: Option<reservation::RemoteOperationInspection> =
            existing.clone().map(Into::into);
        let reservation = match &existing {
            // A new operation waits for a live holder of the reservation,
            // as a new synchronization does.
            None => self.synchronization_reserve_owned(
                &root,
                request.operation_id,
                &target,
                None,
                true,
                false,
            )?,
            Some(record) => {
                if record.target != target {
                    return Err(SynchronizationError::RecoveryRequired);
                }
                self.synchronization_restart_owned(&root, request.operation_id, &target, None)
                    .map_err(|error| {
                        if error.kind == RepositoryErrorKind::RecoveryRequired {
                            SynchronizationError::RecoveryRequired
                        } else {
                            error.into()
                        }
                    })?
            }
        };
        // As for a synchronization: a restart that acknowledged a
        // cancellation, or found an outcome, owns nothing, and the
        // operation's row says what became of it.
        let owner = match reservation {
            RemoteReservationOutcome::Reserved(owner) => owner,
            RemoteReservationOutcome::Busy => return Err(SynchronizationError::Busy),
            RemoteReservationOutcome::PollYielding => {
                return Err(SynchronizationError::PollYielding);
            }
            RemoteReservationOutcome::Replay(_) => {
                return Err(SynchronizationError::RecoveryRequired);
            }
        };
        // An earlier call of the operation recorded its intent to push.
        let inherited = prior
            .as_ref()
            .is_some_and(|record| record.sync_evidence().push_oid.is_some());
        let republished = self.republish_reserved(
            &Steps {
                request: &request,
                owner: &owner,
                plan: &plan,
                configuration: &configuration,
                primary_branch: &config.primary_branch,
            },
            consent,
            session,
            observer,
            prior.as_ref(),
        );
        match republished {
            // What an earlier push did is not known: the remote is what
            // is looked at, and the operation is left.
            Err(SynchronizationError::ExternalChange) if inherited => {
                Err(SynchronizationError::RecoveryRequired)
            }
            Err(
                error @ (SynchronizationError::ExternalChange | SynchronizationError::PushRejected),
            ) if !inherited => {
                // Nothing of the operation is on the remote. It ends as a
                // cancellation ends it; should that fail, it stays pending,
                // and its row says so to whoever reads it. A push the remote
                // refused is recorded as refused as it ends, so that its
                // intent no longer counts as one nothing answered: a new
                // prepare offers the republish again.
                if self
                    .request_synchronization_cancellation(&root, &owner)
                    .is_ok()
                {
                    let _ = if matches!(error, SynchronizationError::PushRejected) {
                        self.acknowledge_refused_push(&root, &owner)
                    } else {
                        self.check_synchronization_requests(&root, &owner)
                    };
                }
                Err(error)
            }
            other => other,
        }
    }

    /// `republish_context` once the reservation is held: the fetch, the
    /// proof of the absence, the push and its verification. `prior` is the
    /// operation as an earlier call left it, for a restart.
    fn republish_reserved<P: SessionCredentialProvider>(
        &self,
        steps: &Steps<'_>,
        consent: &RepublishConsent,
        session: &mut SessionCredentials<P>,
        observer: &mut dyn SynchronizationObserver,
        prior: Option<&reservation::RemoteOperationInspection>,
    ) -> Result<SynchronizationResult, SynchronizationError> {
        let Steps {
            request,
            owner,
            plan,
            configuration,
            primary_branch,
        } = *steps;
        let root = &request.root;
        let target = request.target.operation_target(plan);
        if !self.synchronization_configuration_matches(root, plan, configuration)? {
            return Err(SynchronizationError::ExternalChange);
        }
        // The commit an earlier call of the operation set out to push.
        let intended = prior.and_then(|record| record.sync_evidence().push_oid);
        let mut evidence = match prior {
            Some(record) => record.sync_evidence().clone(),
            None => Evidence {
                expected_oid: Some(consent.local),
                local_oid: Some(consent.local),
                ..Evidence::default()
            },
        };
        if prior.is_none() {
            decision(self.checkpoint_synchronization(
                root,
                owner,
                Checkpoint::FetchPrepared,
                &evidence,
            )?)?;
        }
        let Fetched {
            primary,
            context,
            changed,
            repository: _,
        } = self.fetch_and_observe(steps, session, observer)?;
        if changed {
            return Err(SynchronizationError::ExternalChange);
        }
        if primary.is_none() {
            return Err(SynchronizationError::PrimaryMissing);
        }
        evidence.primary_tracking_oid = primary;
        evidence.tracking_oid = context;
        // The local tip is the one consented to, and the one the operation
        // began at.
        let local = self.inspect_synchronization_local(root, primary_branch, &request.target)?;
        if local != consent.local || evidence.expected_oid.is_some_and(|began| began != local) {
            return Err(SynchronizationError::ExternalChange);
        }
        // The branch advertised again at the fetch endpoint is not the
        // absence that was consented to, unless it is this operation's own
        // push, made by an earlier call.
        if context.is_some() && context != intended {
            return Err(SynchronizationError::ExternalChange);
        }
        // Nor at the push endpoint, which is asked independently, on the
        // push's own call.
        let pushed = self.push_call(
            steps,
            session,
            observer,
            local,
            &mut evidence,
            |push, evidence, call| {
                if self.observation_configuration_in(call, root, plan)? != *configuration
                    || push.is_some() && push != intended
                {
                    return Err(SynchronizationError::ExternalChange);
                }
                let mut resumed = None;
                if prior.is_some() {
                    // An earlier call's progress is reconciled with what the push
                    // endpoint holds: its push verified, intended again, or none.
                    decision(
                        self.reconcile_synchronization(root, owner, local, local, push, false)?,
                    )?;
                    let record = state::with_transaction(self, root, |tx, id| {
                        state::read_operation(tx, id, request.operation_id)
                    })?
                    .ok_or(SynchronizationError::RecoveryRequired)?;
                    *evidence = record.sync_evidence;
                    evidence.primary_tracking_oid = primary;
                    evidence.tracking_oid = context;
                    // An earlier call that stopped before it recorded where it
                    // began began here: the local tip is the consented one.
                    backfill_expected_oid(evidence, local);
                    resumed = record.sync_checkpoint;
                }
                if resumed == Some(Checkpoint::PushVerified) {
                    if evidence.push_oid != Some(local)
                        || evidence.push_advertised_oid != Some(local)
                    {
                        return Err(SynchronizationError::RecoveryRequired);
                    }
                    return Ok(None);
                }
                evidence.local_oid = Some(local);
                evidence.push_oid = Some(local);
                evidence.push_advertised_oid = None;
                // The push is not guarded as a create (fact 77): a branch made
                // elsewhere since the absence was proved refuses it.
                Ok(Some(PushIntent::Checkpoint { resumed }))
            },
        )?;
        if pushed {
            self.verify_push(
                steps,
                session,
                observer,
                local,
                &mut evidence,
                AfterThePush::Unverified,
            )?;
        }
        self.finish_synchronization_publication(
            session,
            request,
            owner,
            plan,
            configuration,
            &target,
            Authority::Published(local),
            observer,
            &[],
        )
    }
}

/// What the steps of one call of a synchronization, or of a republish,
/// share: the request, the reservation it holds, and the plan,
/// configuration and primary branch it was begun under.
#[derive(Clone, Copy)]
struct Steps<'a> {
    request: &'a SynchronizeRemoteRequest,
    owner: &'a RemoteReservation,
    plan: &'a RemoteRefPlan,
    configuration: &'a super::observation::ObservationConfiguration,
    primary_branch: &'a str,
}

/// What the opening of a call found of the operation it names.
enum Opened {
    /// The operation has its outcome: this is it, replayed with only the
    /// index hand-off it owes.
    Replayed(SynchronizationResult),
    /// The operation is to be begun, or taken up with `restart`: its
    /// record, when it has one.
    Taken(Box<Option<state::StoredRemoteOperation>>),
}

/// What a fetch found: what the fetch endpoint advertises of primary and
/// of the target's context, whether either moved while it was asked or
/// differs from its tracking reference, and the repository it was read
/// against.
struct Fetched {
    primary: Option<git2::Oid>,
    /// `None` for a synchronization of primary.
    context: Option<git2::Oid>,
    changed: bool,
    repository: git2::Repository,
}

/// How an error read after the push returned is answered, by the local
/// inspection or the reading of the push endpoint's advertisement that
/// verifies the push.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AfterThePush {
    /// As a synchronization answers it: as it is.
    AsItIs,
    /// As a republish answers it: through `unverified_push_error`, as every
    /// other error after its push is, so that one which says something
    /// changed is `RecoveryRequired`. A republish that answers
    /// `ExternalChange` ends its operation as having pushed nothing.
    Unverified,
}

/// A fetch that failed on a held repository lease is answered `busy`, to be
/// repeated; any other failure keeps its own answer.
fn held_lease_is_busy(error: SynchronizationError, lease_busy: bool) -> SynchronizationError {
    if lease_busy {
        SynchronizationError::Busy
    } else {
        error
    }
}

impl RepositoryService {
    /// The opening a synchronization's call and a republish's share. The
    /// request's root is made canonical, and the operation of its ID is
    /// read: it must be of this repository and of the request's target.
    /// An operation with its outcome is replayed, one that was cancelled is
    /// `Interrupted`, and one an ordinary repeat finds stopped is
    /// `RecoveryRequired`; each asks the reservation first, as a repeat
    /// does. Otherwise the record, if any, is handed back.
    fn open_synchronization(
        &self,
        request: &mut SynchronizeRemoteRequest,
        execution: Option<&ChildExecution>,
    ) -> Result<Opened, SynchronizationError> {
        let (_, root) =
            canonical_repository_root(&request.root, RepositoryOperation::RepositorySnapshot)?;
        request.root = root.clone();
        let existing = state::with_transaction(self, &root, |tx, id| {
            if let Some(execution) = execution {
                execution.validate(tx, id, request.operation_id)?;
            }
            let other_root: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM remote_operation_records WHERE operation_ulid=?1 AND repository_id!=?2)",rusqlite::params![request.operation_id.to_string(),id],|row|row.get(0)).map_err(|_|state::recovery_required())?;
            if other_root {
                return Err(identity_error());
            }
            state::read_operation(tx, id, request.operation_id)
        })?;
        // Historical identity is independent of current publication settings.
        // Check it before every replay/restart or live local-only selection.
        if let Some(record) = &existing {
            validate_record_target(&record.target, &request.target)?;
        }
        if let Some(record) = &existing
            && record.authority.is_some()
        {
            let RemoteReservationOutcome::Replay(inspection) = self.synchronization_reserve_owned(
                &root,
                request.operation_id,
                &record.target,
                execution,
                false,
                false,
            )?
            else {
                return Err(SynchronizationError::RecoveryRequired);
            };
            let outcome = authority_outcome(
                &request.target,
                inspection
                    .authority()
                    .ok_or(SynchronizationError::RecoveryRequired)?,
            );
            return if inspection.index_pending() {
                self.synchronization_refresh(request, Some(&record.target), outcome, &[])
            } else {
                Ok(SynchronizationResult::Complete(outcome))
            }
            .map(Opened::Replayed);
        }
        if let Some(record) = &existing
            && record.phase == RemoteOperationPhase::Cancelled
        {
            self.synchronization_reserve_owned(
                &root,
                request.operation_id,
                &record.target,
                execution,
                false,
                false,
            )?;
            return Err(SynchronizationError::Interrupted);
        }
        if let Some(record) = &existing
            && !request.restart
        {
            self.synchronization_reserve_owned(
                &root,
                request.operation_id,
                &record.target,
                execution,
                false,
                false,
            )?;
            return Err(SynchronizationError::RecoveryRequired);
        }
        Ok(Opened::Taken(Box::new(existing)))
    }

    /// The fetch a synchronization's call and a republish's share, from the
    /// safe point before it to the one after it: the exact fetch, which
    /// lists and downloads on one connection, and the fetch endpoint's
    /// advertisement after it, on a connection of its own (a listing after
    /// a download on the fetch's connection would be the one it made
    /// before). Each is followed by the reservation's boundary. Then the
    /// complete observation batch, committed under the reservation, records
    /// what the fetch endpoint advertises of every context. Whether anything
    /// moved is given back for the caller to refuse, after the safe point.
    /// The fetch changes nothing of the target, so it is not inspected here:
    /// the inspections that stay come before each local update and the push.
    fn fetch_and_observe<P: SessionCredentialProvider>(
        &self,
        steps: &Steps<'_>,
        session: &mut SessionCredentials<P>,
        observer: &mut dyn SynchronizationObserver,
    ) -> Result<Fetched, SynchronizationError> {
        let Steps {
            request,
            owner,
            plan,
            configuration,
            ..
        } = *steps;
        let root = &request.root;
        self.synchronization_point(root, owner, RemoteOperationSafePoint::BeforeFetch, observer)?;
        let transport_request = |direction| VerifySshTransportRequest {
            root: root.clone(),
            direction,
            approval: request.approval.clone(),
        };
        // A held lease is another's short local work, not a protocol failure
        // of this fetch: the call is answered `busy`, to be repeated.
        let lease_busy = std::cell::Cell::new(false);
        let before = self
            .with_synchronization_remote(
                transport_request(SshDirection::Fetch),
                session,
                owner,
                plan,
                configuration,
                |r| {
                    let fetched = r.fetch_exact_advertised(plan, &request.target);
                    lease_busy.set(fetched.is_err() && r.lease_was_busy());
                    fetched
                },
            )
            .map_err(|error| held_lease_is_busy(error, lease_busy.get()))?;
        self.synchronization_boundary(root, owner)?;
        let after = self.with_synchronization_remote(
            transport_request(SshDirection::Fetch),
            session,
            owner,
            plan,
            configuration,
            |r| r.fresh_advertisement(),
        )?;
        self.synchronization_boundary(root, owner)?;
        let selected = target_ref(plan, &request.target);
        let primary = advertised_oid(&after, plan.primary().remote_ref())?;
        let context = if matches!(request.target, SynchronizationTarget::Context { .. }) {
            advertised_oid(&after, selected.remote_ref())?
        } else {
            None
        };
        let repository =
            git2::Repository::open(root).map_err(|_| SynchronizationError::RecoveryRequired)?;
        let mut changed = false;
        for relevant in [plan.primary(), &selected] {
            let final_oid = advertised_oid(&after, relevant.remote_ref())?;
            if advertised_oid(&before, relevant.remote_ref())? != final_oid
                || final_oid.is_some_and(|oid| {
                    repository.refname_to_id(relevant.tracking_ref()).ok() != Some(oid)
                })
            {
                changed = true;
            }
        }
        let observations = after
            .iter()
            .filter_map(|(name, oid)| {
                RemoteRefObservation::from_advertisement(
                    plan,
                    name,
                    *oid,
                    plan.tracking_ref_for(name)
                        .and_then(|name| repository.refname_to_id(&name).ok()),
                )
            })
            .collect::<Vec<_>>();
        if self.observation_configuration(root, plan)? != *configuration {
            return Err(SynchronizationError::ExternalChange);
        }
        decision(reservation::commit_observation_batch(
            self,
            root,
            owner,
            plan,
            &observations,
            time::OffsetDateTime::now_utc().unix_timestamp().max(0),
        )?)?;
        self.synchronization_point(root, owner, RemoteOperationSafePoint::AfterFetch, observer)?;
        Ok(Fetched {
            primary,
            context,
            changed,
            repository,
        })
    }

    /// The push a synchronization's call and a republish's share, of
    /// `candidate`, on one connection with the push endpoint's listing that
    /// decides it (design Phase 2, "Fewer listings"). After the listing the
    /// call checks what a listing's own call checked after it, and that the
    /// target is still at `candidate`, clean. `decide` is given the commit
    /// the push endpoint advertises for the target, `evidence`, and the
    /// call's registry connection for its key reads, and asks for the push
    /// by giving its intent, or for none. Then, on the same
    /// connection: the intent is recorded, the safe point before the push
    /// passed and the target inspected, the call checks what a push's own
    /// call checked before it, and the push is made, its return recorded at
    /// once for a legacy intent. Gives back whether it pushed; the caller
    /// verifies what it pushed.
    ///
    /// An error once the call has begun what a push's own call did is
    /// answered as one after the push intent (`unverified_push_error`). An
    /// advertised commit that is not here ends the call before `decide`:
    /// it is downloaded on its own connection and the call is made again,
    /// whose listing must still advertise it.
    #[allow(clippy::too_many_arguments)]
    fn push_call<P: SessionCredentialProvider>(
        &self,
        steps: &Steps<'_>,
        session: &mut SessionCredentials<P>,
        observer: &mut dyn SynchronizationObserver,
        candidate: git2::Oid,
        evidence: &mut Evidence,
        decide: impl FnOnce(
            Option<git2::Oid>,
            &mut Evidence,
            &crate::repository::CallRegistry,
        ) -> Result<Option<PushIntent>, SynchronizationError>,
    ) -> Result<bool, SynchronizationError> {
        let Steps {
            request,
            owner,
            plan,
            configuration,
            primary_branch,
        } = *steps;
        let root = &request.root;
        let transport = VerifySshTransportRequest {
            root: root.clone(),
            direction: SshDirection::Push,
            approval: request.approval.clone(),
        };
        let selected = target_ref(plan, &request.target);
        let repository =
            git2::Repository::open(root).map_err(|_| SynchronizationError::RecoveryRequired)?;
        let mut decide = Some(decide);
        let mut proved = None;
        loop {
            let mut pushing = false;
            let mut returned = None;
            let called = self.with_synchronization_call(
                transport.clone(),
                session,
                owner,
                plan,
                configuration,
                |r, checks| {
                    let advertised = r.fresh_advertisement()?;
                    if let Err(error) = checks.after(r)? {
                        return Ok(Err(error));
                    }
                    let listed = (|| {
                        if self.inspect_synchronization_local(
                            root,
                            primary_branch,
                            &request.target,
                        )? != candidate
                        {
                            return Err(SynchronizationError::ExternalChange);
                        }
                        let oid = advertised_oid(&advertised, selected.remote_ref())?;
                        // After a download, the push endpoint must still
                        // advertise what was downloaded.
                        if proved.is_some() && oid != proved {
                            return Err(SynchronizationError::ExternalChange);
                        }
                        if let Some(oid) = oid
                            && oid != candidate
                            && repository.find_commit(oid).is_err()
                        {
                            return if proved.is_some() {
                                Err(SynchronizationError::ExternalChange)
                            } else {
                                Ok(Listed::Unknown(oid))
                            };
                        }
                        let decide = decide
                            .take()
                            .ok_or(SynchronizationError::RecoveryRequired)?;
                        Ok(Listed::Decided(decide(oid, evidence, r.call_registry())?))
                    })();
                    let intent = match listed {
                        Ok(Listed::Decided(Some(intent))) => intent,
                        Ok(Listed::Decided(None)) => return Ok(Ok(PushCalled::Unpushed)),
                        Ok(Listed::Unknown(oid)) => return Ok(Ok(PushCalled::Unknown(oid))),
                        Err(error) => return Ok(Err(error)),
                    };
                    let ready = (|| {
                        match intent {
                            PushIntent::Checkpoint { resumed } => {
                                if resumed != Some(Checkpoint::PushPrepared) {
                                    decision(self.checkpoint_synchronization(
                                        root,
                                        owner,
                                        Checkpoint::PushPrepared,
                                        evidence,
                                    )?)?;
                                }
                            }
                            PushIntent::Attempt { advertised } => {
                                decision(self.prepare_synchronization_publication(
                                    root, owner, candidate, advertised, false,
                                )?)?;
                            }
                        }
                        self.synchronization_point(
                            root,
                            owner,
                            RemoteOperationSafePoint::BeforePush,
                            observer,
                        )?;
                        if self.inspect_synchronization_local(
                            root,
                            primary_branch,
                            &request.target,
                        )? != candidate
                        {
                            return Err(SynchronizationError::ExternalChange);
                        }
                        Ok(())
                    })();
                    if let Err(error) = ready {
                        return Ok(Err(error));
                    }
                    // From here the call does what a push's own call did.
                    pushing = true;
                    if let Err(error) = checks.before(r)? {
                        return Ok(Err(error));
                    }
                    r.push_exact(plan, &request.target)?;
                    // That the push returned is recorded the moment it does,
                    // before anything can stop the operation: a cancellation
                    // or a yield that is honored at the boundary after the
                    // push then ends an operation whose row says the remote
                    // took its push.
                    if matches!(intent, PushIntent::Checkpoint { .. }) {
                        returned = Some(self.checkpoint_synchronization(
                            root,
                            owner,
                            Checkpoint::PushReturned,
                            evidence,
                        ));
                    }
                    Ok(checks.after(r)?.map(|()| PushCalled::Pushed))
                },
            );
            if let Some(recorded) = returned {
                decision(recorded?)?;
            }
            let called = called.map_err(|error| {
                if pushing {
                    unverified_push_error(error)
                } else {
                    error
                }
            })?;
            match called {
                PushCalled::Unpushed => return Ok(false),
                PushCalled::Pushed => return Ok(true),
                PushCalled::Unknown(oid) => {
                    self.acquire_push_target(
                        request,
                        session,
                        owner,
                        plan,
                        configuration,
                        &repository,
                        oid,
                    )?;
                    proved = Some(oid);
                }
            }
        }
    }

    /// What follows a push `push_call` made under a legacy intent, up to its
    /// verified checkpoint: the safe point after the push, and a fresh
    /// advertisement of the push endpoint that must show `candidate`.
    /// `after_the_push` says how an error read after the push returned is
    /// answered. The caller classifies the publication.
    fn verify_push<P: SessionCredentialProvider>(
        &self,
        steps: &Steps<'_>,
        session: &mut SessionCredentials<P>,
        observer: &mut dyn SynchronizationObserver,
        candidate: git2::Oid,
        evidence: &mut Evidence,
        after_the_push: AfterThePush,
    ) -> Result<(), SynchronizationError> {
        let Steps {
            request,
            owner,
            plan,
            configuration,
            primary_branch,
        } = *steps;
        let root = &request.root;
        let after = |error| match after_the_push {
            AfterThePush::AsItIs => error,
            AfterThePush::Unverified => unverified_push_error(error),
        };
        self.synchronization_point(
            root,
            owner,
            RemoteOperationSafePoint::AfterPushReturn,
            observer,
        )?;
        let verified = self
            .with_synchronization_remote(
                VerifySshTransportRequest {
                    root: root.clone(),
                    direction: SshDirection::Push,
                    approval: request.approval.clone(),
                },
                session,
                owner,
                plan,
                configuration,
                |r| r.fresh_advertisement(),
            )
            .map_err(unverified_push_error)?;
        self.synchronization_boundary(root, owner)?;
        if self
            .inspect_synchronization_local(root, primary_branch, &request.target)
            .map_err(after)?
            != candidate
        {
            return Err(SynchronizationError::RecoveryRequired);
        }
        evidence.push_advertised_oid =
            advertised_oid(&verified, target_ref(plan, &request.target).remote_ref())
                .map_err(after)?;
        if evidence.push_advertised_oid != Some(candidate) {
            return Err(SynchronizationError::RecoveryRequired);
        }
        if !self.synchronization_configuration_matches(root, plan, configuration)? {
            return Err(SynchronizationError::RecoveryRequired);
        }
        decision(self.checkpoint_synchronization(
            root,
            owner,
            Checkpoint::PushVerified,
            evidence,
        )?)?;
        Ok(())
    }
}

/// How a push's call records its intent before it pushes.
#[derive(Clone, Copy)]
enum PushIntent {
    /// The legacy envelope's `PushPrepared` checkpoint, unless `resumed`
    /// says the operation already holds it; the push's return is recorded
    /// as `PushReturned` the moment it returns.
    Checkpoint { resumed: Option<Checkpoint> },
    /// The open publication attempt's push of the candidate over the
    /// commit the push endpoint advertises; its caller records the return.
    Attempt { advertised: Option<git2::Oid> },
}

/// Whether a synchronization that fetched no primary goes on to publish
/// one: only a direct-mode primary synchronization, for a primary this
/// remote never had. A pull-only operation never pushes.
fn primary_may_be_published(
    target: &SynchronizationTarget,
    pull_only: bool,
    publication: RemotePublicationEvidence,
) -> bool {
    matches!(target, SynchronizationTarget::Primary)
        && !pull_only
        && publication == RemotePublicationEvidence::NeverPublished
}

/// Whether a synchronization that fetched no primary and may not publish
/// one is refused before any Push evidence is read. A recorded push intent
/// of a primary synchronization is not: its publication may already have
/// landed (a stop between the published marker and its classification), so
/// fresh Push evidence decides, and refuses a primary Push no longer holds.
fn primary_refused_before_push_evidence(
    unpublishable: bool,
    target: &SynchronizationTarget,
    push_intent: bool,
) -> bool {
    unpublishable && !(push_intent && matches!(target, SynchronizationTarget::Primary))
}

/// The ref that records that this repository published the primary, kept
/// whether or not Fetch and Push are one endpoint (a tracking ref describes
/// Fetch only).
fn primary_publication_marker(plan: &RemoteRefPlan) -> String {
    format!(
        "refs/manyhands/published/{}",
        plan.primary()
            .tracking_ref()
            .trim_start_matches("refs/remotes/")
    )
}

/// What a push's call found after its listing.
enum Listed {
    /// The push endpoint advertises the target at a commit not here.
    Unknown(git2::Oid),
    /// What `decide` asked for: a push with this intent, or none.
    Decided(Option<PushIntent>),
}

/// How a push's call ended.
enum PushCalled {
    /// Nothing was pushed: the push endpoint's advertisement answered.
    Unpushed,
    /// The push was made and returned.
    Pushed,
    /// The push endpoint advertises the target at a commit not here.
    Unknown(git2::Oid),
}

/// Decision 29: moves the pushed ref's tracking ref forward to `oid`, which
/// the Push endpoint is verified to hold. Only when Fetch and Push are one
/// endpoint, since tracking describes Fetch, and only a ref that exists: one
/// made here would outlive a remote deletion that a cache loss forgot. A ref
/// already at `oid`, or past or beside it, is left. A failure leaves tracking
/// as stale as before, for the next fetch to correct, and fails nothing.
///
/// The primary is the exception, and its record is not a cache: its first
/// publication makes its tracking ref (or, with separate endpoints, its
/// published marker), the only record that the remote once held it, so that
/// a deletion after it is never answered by publishing the primary again.
/// A failure to write that record fails the synchronization, whose verified
/// operation is kept, and the next pass writes it again.
fn advance_tracking_to_authority(
    root: &Path,
    plan: &RemoteRefPlan,
    configuration: &super::observation::ObservationConfiguration,
    target: &SynchronizationTarget,
    oid: git2::Oid,
) -> Result<(), SynchronizationError> {
    advance_tracking(
        root,
        plan,
        configuration.fetch_and_push_share_endpoint(),
        target,
        oid,
    )
}

/// `advance_tracking_to_authority`, given whether Fetch and Push are one
/// endpoint.
fn advance_tracking(
    root: &Path,
    plan: &RemoteRefPlan,
    shared_endpoint: bool,
    target: &SynchronizationTarget,
    oid: git2::Oid,
) -> Result<(), SynchronizationError> {
    advance_tracking_waiting(
        root,
        plan,
        shared_endpoint,
        target,
        oid,
        crate::repository::coordination::LEASE_TIMEOUT,
    )
}

/// `advance_tracking`, waiting `wait` for a held repository lease, so that a
/// test of the held lease spends no real time.
fn advance_tracking_waiting(
    root: &Path,
    plan: &RemoteRefPlan,
    shared_endpoint: bool,
    target: &SynchronizationTarget,
    oid: git2::Oid,
    wait: std::time::Duration,
) -> Result<(), SynchronizationError> {
    let primary = matches!(target, SynchronizationTarget::Primary);
    let open = git2::Repository::open(root);
    let repository = match open {
        Ok(repository) => repository,
        Err(_) if primary => return Err(SynchronizationError::RecoveryRequired),
        Err(_) => return Ok(()),
    };
    let lease = crate::repository::coordination::repository_lease_waiting(
        &repository,
        root,
        RepositoryOperation::RepositorySnapshot,
        wait,
    );
    if lease.is_err() {
        return if primary {
            Err(SynchronizationError::RecoveryRequired)
        } else {
            Ok(())
        };
    }
    let record = |name: &str, force: bool, message: &str| {
        repository
            .reference(name, oid, force, message)
            .map(drop)
            .map_err(|_| SynchronizationError::RecoveryRequired)
    };
    if !shared_endpoint {
        // No tracking ref describes the Push endpoint, which now holds
        // the primary: keep the record that it was published.
        return if primary {
            record(
                &primary_publication_marker(plan),
                true,
                "manyhands: a primary publication",
            )
        } else {
            Ok(())
        };
    }
    let pushed = target_ref(plan, target);
    let tracking = pushed.tracking_ref();
    let Some(current) = repository
        .find_reference(tracking)
        .ok()
        .and_then(|reference| reference.target())
    else {
        return if primary {
            record(
                tracking,
                false,
                "manyhands: tracking a first primary publication",
            )
        } else {
            Ok(())
        };
    };
    if current == oid
        || !repository
            .graph_descendant_of(oid, current)
            .unwrap_or(false)
    {
        return Ok(());
    }
    let _ = repository.reference_matching(
        tracking,
        oid,
        true,
        current,
        "manyhands: tracking a verified push",
    );
    Ok(())
}

fn authority_outcome(
    target: &SynchronizationTarget,
    authority: Authority,
) -> SynchronizationOutcome {
    match authority {
        Authority::Published(oid) => SynchronizationOutcome::Published {
            target: target.clone(),
            oid,
        },
        Authority::AlreadyCurrent(oid) => SynchronizationOutcome::AlreadyCurrent {
            target: target.clone(),
            oid,
        },
    }
}
pub(in super::super) fn fast_forward(
    repository: &git2::Repository,
    branch: &str,
    old: git2::Oid,
    new: git2::Oid,
) -> Result<(), SynchronizationError> {
    // Existing callers already passed their distinct synchronization, polling or
    // lifecycle owner gate under the lease. Keep that policy in those adapters.
    artifacts::fast_forward(
        repository,
        branch,
        old,
        new,
        || Ok(()),
        || {
            #[cfg(test)]
            super::observation_tests::checkpoint(RemoteOperationSafePoint::BeforeLocalMutation);
        },
    )
}
fn identity_mismatch() -> SynchronizationError {
    identity_error().into()
}
fn identity_error() -> RepositoryError {
    RepositoryError::new(
        RepositoryOperation::RepositorySnapshot,
        None,
        RepositoryErrorKind::OperationMismatch,
        "synchronization identity mismatch",
    )
}
fn local_refresh_identity(target: &SynchronizationTarget) -> String {
    match target {
        SynchronizationTarget::Primary => "synchronization-local-v1/primary".into(),
        SynchronizationTarget::Context { kind, item_id } => format!(
            "synchronization-local-v1/{}/{item_id}",
            authoring_kind_segment(kind)
        ),
    }
}
fn validate_record_target(
    record: &RemoteOperationTarget,
    target: &SynchronizationTarget,
) -> Result<(), SynchronizationError> {
    let valid = match target {
        SynchronizationTarget::Primary => {
            record.action() == RemoteOperationAction::SynchronizePrimary && record.item().is_none()
        }
        SynchronizationTarget::Context { kind, item_id } => {
            record.action() == RemoteOperationAction::SynchronizeContext
                && record.item() == Some((*kind, item_id))
        }
    };
    if valid {
        Ok(())
    } else {
        Err(identity_mismatch())
    }
}
/// The local row under a synchronization's ID: its root, action, target,
/// state and last step.
/// Refuses a synchronization whose local row was closed as abandoned: its
/// ID is neither replayed as completed nor begun again.
fn refuse_abandoned_refresh(
    request: &SynchronizeRemoteRequest,
    step: Option<&str>,
) -> Result<(), SynchronizationError> {
    if crate::repository::recovery::is_abandoned_step(step) {
        return Err(crate::repository::recovery::abandoned(
            RepositoryOperation::RefreshRepository,
            &request.root,
        )
        .into());
    }
    Ok(())
}
type RefreshRow = (String, String, String, String, Option<String>);
fn refresh_row(
    service: &RepositoryService,
    request: &SynchronizeRemoteRequest,
) -> Result<Option<RefreshRow>, RepositoryError> {
    use rusqlite::OptionalExtension;
    state::with_transaction(service, &request.root, |tx, _| {
        tx.query_row("SELECT root_path,action,coalesce(target,''),state,completed_step FROM operation_records WHERE operation_ulid=?1",[request.operation_id.to_string()],|row|Ok((row.get(0)?,row.get(1)?,row.get(2)?,row.get(3)?,row.get(4)?))).optional().map_err(|_|state::recovery_required())
    })
}
