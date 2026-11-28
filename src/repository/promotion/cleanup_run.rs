//! The runner of `context cleanup`, the third path beside the direct and the
//! branch lifecycles' (Wave 06 Cycle 05, design Part E). A cleanup record has no
//! context child, no integration and no publication: it retires a context that
//! work reached the primary from some other way, and it maps its own stops.
//!
//! This part of it runs a repository with no publication remote: the record
//! begins at `confirmed` and goes to the local retirement, with no connection
//! and no reservation. A repository with a remote answers `recovery_required`
//! for now.
#![allow(clippy::result_large_err)]
use super::{
    cleanup_observe::{
        self, ContextCleanupExpectation, ContextCleanupPreflight, PreviewContextCleanupRequest,
        lifecycle_kind,
    },
    lifecycle::{
        CancellationProbe, DocumentCleanup, LifecycleKind, LifecycleRecord, ParentStep as Step,
        RecordPath,
    },
    lifecycle_record::{self as parent, CleanupBegin, ParentRecord},
    record::{CleanupCategory as Clean, RemoteBranchOutcome},
    run::{self, RunEvent, RunObserver},
    *,
};
use crate::repository::{
    FailurePoint,
    cleanup::{BranchDeletion, ContextCleanup, TrackingDeletion, WorktreeRemoval},
    remote::state,
    *,
};

/// What a cleanup is asked to run: the item, its kind, and what the consent bound.
#[derive(Clone)]
pub(in super::super) struct CleanupContextRequest {
    pub root: PathBuf,
    pub kind: AuthoringKind,
    pub operation_id: OperationId,
    pub item_id: ItemId,
    pub expected: ContextCleanupExpectation,
}
impl std::fmt::Debug for CleanupContextRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CleanupContextRequest")
            .field("kind", &self.kind)
            .field("operation_id", &self.operation_id)
            .field("item_id", &self.item_id)
            .finish_non_exhaustive()
    }
}

/// What a finished cleanup says: its operation, and what the remote's branch
/// was found to be when the record went past it (R-42).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContextCleanupOutcome {
    operation_id: OperationId,
    remote_branch: RemoteBranchOutcome,
}
impl ContextCleanupOutcome {
    pub fn operation_id(&self) -> OperationId {
        self.operation_id
    }
    pub(in super::super) fn remote_branch(&self) -> RemoteBranchOutcome {
        self.remote_branch
    }
}

/// A finished cleanup, and whether the index holds what it changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ContextCleanupResult {
    Complete(ContextCleanupOutcome),
    IndexPending(IndexPending<ContextCleanupOutcome>),
}

/// What stops a cleanup before it can report that. A refusal of what was
/// consented to ends the record `abandoned`, or records none when it comes
/// before one began; the other stops keep the record at its step.
pub enum ContextCleanupError {
    Repository(RepositoryError),
    /// A difference from consent (CC9, CC10).
    ExternalChange,
    Busy,
    /// A cancellation, or what interrupted the run.
    Interrupted,
    OperationMismatch,
    RecoveryRequired,
    /// The publication remote or the primary branch the registry holds is not
    /// the one the record began with (K-22): what the record began with.
    ConfigurationChanged {
        remote: Option<String>,
        primary: Option<String>,
    },
}
impl std::fmt::Debug for ContextCleanupError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Repository(error) => f.debug_tuple("Repository").field(&error.kind).finish(),
            Self::ExternalChange => f.write_str("ExternalChange"),
            Self::Busy => f.write_str("Busy"),
            Self::Interrupted => f.write_str("Interrupted"),
            Self::OperationMismatch => f.write_str("OperationMismatch"),
            Self::RecoveryRequired => f.write_str("RecoveryRequired"),
            Self::ConfigurationChanged { .. } => f.write_str("ConfigurationChanged"),
        }
    }
}
impl From<RepositoryError> for ContextCleanupError {
    fn from(error: RepositoryError) -> Self {
        mapped(error)
    }
}
fn mapped(error: RepositoryError) -> ContextCleanupError {
    match error.kind {
        RepositoryErrorKind::OperationMismatch => ContextCleanupError::OperationMismatch,
        RepositoryErrorKind::RepositoryBusy => ContextCleanupError::Busy,
        RepositoryErrorKind::RecoveryRequired => ContextCleanupError::RecoveryRequired,
        _ => ContextCleanupError::Repository(error),
    }
}

/// A cleanup record's own fields, which the runner reads and writes beside the
/// shared parent's.
pub(in super::super) trait CleanupRecord: ParentRecord {
    fn remote_branch(&self) -> Option<RemoteBranchOutcome>;
    fn set_remote_branch(&mut self, outcome: RemoteBranchOutcome);
    fn primary_branch(&self) -> Option<&str>;
    /// The record ends refused: `abandoned`, with the external change, and no
    /// stop of the removal left on it.
    fn refuse(&mut self);
}

/// What differs between the two tables of a cleanup: how a record is found
/// and begun, and how it is saved.
pub(in super::super) trait CleanupLifecycle {
    type Record: CleanupRecord;
    const KIND: LifecycleKind;

    /// The operation's record, when it has one: refused for another item or
    /// another consent.
    fn existing(
        tx: &rusqlite::Transaction<'_>,
        id: i64,
        op: OperationId,
        item: &ItemId,
        expectation: [u8; 32],
    ) -> Result<Option<Self::Record>, RepositoryError>;
    /// A new `confirmed` record, or the operation's own. Any other unfinished
    /// record of the item holds it off (R-33).
    fn begin(
        tx: &rusqlite::Transaction<'_>,
        id: i64,
        op: OperationId,
        item: &ItemId,
        expectation: [u8; 32],
        remote: Option<&str>,
        begin: &CleanupBegin,
    ) -> Result<Self::Record, RepositoryError>;
    fn save_record(
        tx: &rusqlite::Transaction<'_>,
        id: i64,
        r: &Self::Record,
    ) -> Result<(), RepositoryError>;
    fn read_record(
        db: &rusqlite::Connection,
        id: i64,
        op: OperationId,
    ) -> Result<Option<Self::Record>, RepositoryError> {
        parent::read_record::<Self::Record>(db, id, op)
    }
    fn clear_cancellation(
        tx: &rusqlite::Transaction<'_>,
        id: i64,
        op: OperationId,
    ) -> Result<(), RepositoryError> {
        parent::clear_cancellation::<Self::Record>(tx, id, op)
    }
    fn complete_record(
        tx: &rusqlite::Transaction<'_>,
        service: &RepositoryService,
        id: i64,
        op: OperationId,
        evidence: &crate::repository::cleanup::RetirementEvidence<'_>,
        owner: Option<&crate::repository::remote::reservation::RemoteReservation>,
    ) -> Result<(), RepositoryError> {
        parent::complete_record::<Self::Record>(tx, service, id, op, evidence, owner)
    }
    fn reconcile_completion(
        tx: &rusqlite::Transaction<'_>,
        id: i64,
        op: OperationId,
    ) -> Result<bool, RepositoryError> {
        parent::reconcile_completion::<Self::Record>(tx, id, op)
    }
}

/// The run's own record, saved with the cancellation flag the requesting
/// thread owns left as it is.
fn save<C: CleanupLifecycle>(
    service: &RepositoryService,
    root: &Path,
    r: &C::Record,
) -> Result<(), RepositoryError> {
    state::with_transaction(service, root, |tx, id| {
        let mut updated = r.clone();
        updated.set_cancel_requested(
            C::read_record(tx, id, r.operation_id())?
                .ok_or_else(state::recovery_required)?
                .cancel_requested(),
        );
        C::save_record(tx, id, &updated)
    })
}

/// Whether the call, the request or the record was asked to stop.
fn cancelled<C: CleanupLifecycle>(
    service: &RepositoryService,
    request: &CleanupContextRequest,
    probe: Option<&CancellationProbe>,
) -> Result<bool, RepositoryError> {
    let asked = state::with_transaction(service, &request.root, |tx, id| {
        Ok(C::read_record(tx, id, request.operation_id)?
            .ok_or_else(state::recovery_required)?
            .cancel_requested())
    })?;
    if asked {
        return Ok(true);
    }
    match probe {
        Some(probe) => probe.asked(service),
        None => Ok(false),
    }
}

/// A refusal of the consent: the observation changed, a blocker stands, or the
/// configuration no longer validates.
fn refuses(error: &RepositoryError) -> bool {
    matches!(
        error.kind,
        RepositoryErrorKind::ExternalChange | RepositoryErrorKind::InvalidConfiguration
    )
}

/// The registry's publication remote and primary branch, as the retirement
/// reads them (K-22).
fn registry_plan(
    tx: &rusqlite::Transaction<'_>,
    id: i64,
) -> Result<(Option<String>, Option<String>), RepositoryError> {
    tx.query_row(
        "SELECT remote_name,primary_branch FROM remote_polling_state WHERE repository_id=?1",
        [id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
    .map_err(|_| state::recovery_required())
}

/// The plan the record began with: its remote and the primary it consented to,
/// and `(none, none)` with no remote, whatever primary it consented to, as the
/// registry holds none then.
fn recorded_plan<R: CleanupRecord>(r: &R) -> (Option<String>, Option<String>) {
    match r.remote_name() {
        Some(remote) => (
            Some(remote.to_owned()),
            r.primary_branch().map(str::to_owned),
        ),
        None => (None, None),
    }
}

/// `context cleanup`'s runner, for the lifecycle `C`, telling `progress` of the
/// step it takes.
pub(in super::super) fn run_cleanup_lifecycle<C: CleanupLifecycle>(
    service: &RepositoryService,
    mut request: CleanupContextRequest,
    probe: Option<CancellationProbe>,
    progress: &mut dyn RunObserver,
) -> Result<ContextCleanupResult, ContextCleanupError> {
    let (_, root) =
        canonical_repository_root(&request.root, RepositoryOperation::RepositorySnapshot)?;
    request.root = root.clone();
    let expected = request.expected.to_bytes();
    let prior = state::with_transaction(service, &root, |tx, id| {
        C::existing(tx, id, request.operation_id, &request.item_id, expected)
    })
    .map_err(mapped)?;
    let (mut r, recheck) = match prior {
        Some(record) => {
            // A record of another verb is not this request's, whatever its ID
            // and digest say.
            if record.path() != RecordPath::Cleanup {
                return Err(ContextCleanupError::OperationMismatch);
            }
            match record.step() {
                Step::Complete => return refresh::<C>(service, &root, &record, true),
                // A refused cleanup answers its refusal again, with nothing done.
                Step::Abandoned => return Err(ContextCleanupError::ExternalChange),
                Step::Superseded => return Err(ContextCleanupError::OperationMismatch),
                _ => {}
            }
            // The same request goes on over a stop between its steps.
            state::with_transaction(service, &root, |tx, id| {
                C::clear_cancellation(tx, id, request.operation_id)
            })
            .map_err(mapped)?;
            // Until a remote is run, its record is answered `recovery_required`.
            if record.remote_name().is_some() {
                return Err(ContextCleanupError::RecoveryRequired);
            }
            (record, true)
        }
        None => (begin::<C>(service, &request)?, false),
    };
    if !recheck {
        run::boundary(service, &root, FailurePoint::AfterConfirmed)?;
    }
    if cancelled::<C>(service, &request, probe.as_ref())? {
        return Err(stopped::<C>(service, &root, &mut r, Clean::Cancelled));
    }
    // Consent, again, of a run that did not begin the record (b): its begin's
    // own revalidation was this run's.
    if recheck && r.step() == Step::Confirmed {
        match consent_holds::<C>(service, &request) {
            Ok(true) => {}
            Ok(false) => return Err(refused::<C>(service, &root, &mut r)),
            Err(error) => return Err(error),
        }
    }
    match retire_locally::<C>(service, &request, probe.as_ref(), &mut r, progress) {
        Ok(()) => refresh::<C>(service, &root, &r, false),
        Err(Local::Refused) => Err(refused::<C>(service, &root, &mut r)),
        Err(Local::Configuration) => Err(configuration_changed::<C>(service, &root, &mut r)),
        Err(Local::Stopped(category)) => Err(stopped::<C>(service, &root, &mut r, category)),
    }
}

/// What the local retirement stops for.
enum Local {
    /// A difference from consent, found before any removal: the record ends
    /// refused (R1).
    Refused,
    /// K-22: the registry's remote or primary is no longer the record's (R11).
    Configuration,
    /// A stop of the removal, kept at its step with its category (R7, R8).
    Stopped(Clean),
}

/// A new request: observe, then take the lease and observe again, and only then
/// begin the record, in the lease (R0, CC9). A difference, a blocker or an
/// invalid configuration answers `external_change` with nothing recorded.
fn begin<C: CleanupLifecycle>(
    service: &RepositoryService,
    request: &CleanupContextRequest,
) -> Result<C::Record, ContextCleanupError> {
    let root = &request.root;
    let preview_request = PreviewContextCleanupRequest {
        root: root.clone(),
        kind: C::KIND.authoring(),
        item_id: request.item_id.clone(),
    };
    let prepared = match cleanup_observe::prepare(service, &preview_request) {
        Ok(prepared) => prepared,
        Err(error) if refuses(&error) => return Err(ContextCleanupError::ExternalChange),
        Err(error) => return Err(mapped(error)),
    };
    // Until a remote is run, a repository with one answers `recovery_required`.
    if prepared.configuration.publication_remote.is_some() {
        return Err(ContextCleanupError::RecoveryRequired);
    }
    let (repository, _) = canonical_repository_root(root, RepositoryOperation::RepositorySnapshot)?;
    let _lease = repository_lease(&repository, root, RepositoryOperation::RepositorySnapshot)?;
    let preview = match prepared.revalidate(service, &repository) {
        Ok(ContextCleanupPreflight::Ready(preview))
            if preview.expectation() == request.expected =>
        {
            preview
        }
        Ok(_) => return Err(ContextCleanupError::ExternalChange),
        Err(error) if refuses(&error) => return Err(ContextCleanupError::ExternalChange),
        Err(error) => return Err(mapped(error)),
    };
    let began = preview.begin(prepared.configuration.integration());
    state::with_transaction(service, root, |tx, id| {
        C::begin(
            tx,
            id,
            request.operation_id,
            &request.item_id,
            request.expected.to_bytes(),
            None,
            &began,
        )
    })
    .map_err(mapped)
}

/// (b): whether what the record consented to still stands, read under the
/// lease: the same digest, no blocker, and a configuration that validates.
fn consent_holds<C: CleanupLifecycle>(
    service: &RepositoryService,
    request: &CleanupContextRequest,
) -> Result<bool, ContextCleanupError> {
    let root = &request.root;
    let preview_request = PreviewContextCleanupRequest {
        root: root.clone(),
        kind: C::KIND.authoring(),
        item_id: request.item_id.clone(),
    };
    let prepared = match cleanup_observe::prepare(service, &preview_request) {
        Ok(prepared) => prepared,
        Err(error) if refuses(&error) => return Ok(false),
        Err(error) => return Err(mapped(error)),
    };
    let (repository, _) = canonical_repository_root(root, RepositoryOperation::RepositorySnapshot)?;
    let _lease = repository_lease(&repository, root, RepositoryOperation::RepositorySnapshot)?;
    match prepared.revalidate(service, &repository) {
        Ok(ContextCleanupPreflight::Ready(preview)) => {
            Ok(preview.expectation() == request.expected)
        }
        Ok(ContextCleanupPreflight::Blocked { .. }) => Ok(false),
        Err(error) if refuses(&error) => Ok(false),
        Err(error) => Err(mapped(error)),
    }
}

/// The record ends refused: `abandoned`, `external_change`, with nothing
/// deleted.
fn refused<C: CleanupLifecycle>(
    service: &RepositoryService,
    root: &Path,
    r: &mut C::Record,
) -> ContextCleanupError {
    r.refuse();
    match save::<C>(service, root, r) {
        Ok(()) => ContextCleanupError::ExternalChange,
        Err(error) => mapped(error),
    }
}

/// A stop of the removal: its category is kept with the record, at its step,
/// and the same request goes on from there.
fn stopped<C: CleanupLifecycle>(
    service: &RepositoryService,
    root: &Path,
    r: &mut C::Record,
    category: Clean,
) -> ContextCleanupError {
    r.set_cleanup(Some(category));
    let _ = save::<C>(service, root, r);
    match category {
        Clean::Cancelled => ContextCleanupError::Interrupted,
        _ => ContextCleanupError::RecoveryRequired,
    }
}

/// K-22's stop: the same request finishes once the configuration is restored.
fn configuration_changed<C: CleanupLifecycle>(
    service: &RepositoryService,
    root: &Path,
    r: &mut C::Record,
) -> ContextCleanupError {
    r.set_cleanup(Some(Clean::RemoteDeletionConfiguration));
    let _ = save::<C>(service, root, r);
    ContextCleanupError::ConfigurationChanged {
        remote: r.remote_name().map(str::to_owned),
        primary: r.primary_branch().map(str::to_owned),
    }
}

/// (g) with no remote: the worktree removed and the local branch deleted at `L`
/// by compare-and-swap, the tracking ref left as it is (there is none), and the
/// context recorded retired at `L`, in one transaction with the record's
/// completion.
fn retire_locally<C: CleanupLifecycle>(
    service: &RepositoryService,
    request: &CleanupContextRequest,
    probe: Option<&CancellationProbe>,
    r: &mut C::Record,
    progress: &mut dyn RunObserver,
) -> Result<(), Local> {
    let root = &request.root;
    let recovery = |_| Local::Stopped(Clean::RecoveryRequired);
    let kind = C::KIND.authoring();
    // K-22: the registry's plan is the record's. A difference before anything
    // was removed is a difference from consent (R1), and from then on it is
    // the configuration's (R11).
    let plan = recorded_plan(r);
    let in_registry = state::with_transaction(service, root, registry_plan).map_err(recovery)?;
    if in_registry != plan {
        return Err(if r.step() == Step::Confirmed {
            Local::Refused
        } else {
            Local::Configuration
        });
    }
    if cancelled::<C>(service, request, probe).map_err(recovery)? {
        return Err(Local::Stopped(Clean::Cancelled));
    }
    progress.event(RunEvent::CleaningUp);
    let oid = r
        .merged_context()
        .ok_or(Local::Stopped(Clean::RecoveryRequired))?;
    let cleanup = ContextCleanup::acquire(root).map_err(recovery)?;
    // No remote to delete: the outcome is `none`, and is written with the step
    // that goes to the worktree.
    let fresh = r.step() == Step::Confirmed;
    if fresh {
        r.set_step(Step::WorktreeRemoving);
        r.set_remote_branch(RemoteBranchOutcome::Unneeded);
        r.set_cleanup(None);
        save::<C>(service, root, r).map_err(recovery)?;
    }
    if r.step() == Step::WorktreeRemoving {
        run::boundary(service, root, FailurePoint::DuringWorktreeRemoval).map_err(recovery)?;
        if cancelled::<C>(service, request, probe).map_err(recovery)? {
            return Err(Local::Stopped(Clean::Cancelled));
        }
        // The removal's own full check refuses what is there, and the same
        // request resumes it. In the attempt that records `worktree_removing` no
        // prune has run, so that check answers first.
        let removal = if fresh {
            cleanup.remove_fresh_context_worktree(service, kind, r.item_id(), oid)
        } else {
            cleanup.remove_context_worktree(service, kind, r.item_id(), oid)
        };
        match removal {
            WorktreeRemoval::Removed | WorktreeRemoval::AlreadyAbsent => {}
            WorktreeRemoval::Changed => return Err(Local::Stopped(Clean::ContextChanged)),
            WorktreeRemoval::RecoveryRequired => {
                return Err(Local::Stopped(Clean::RecoveryRequired));
            }
        }
        r.set_step(Step::WorktreeRemoved);
        r.set_cleanup(None);
        save::<C>(service, root, r).map_err(recovery)?;
    }
    if cancelled::<C>(service, request, probe).map_err(recovery)? {
        return Err(Local::Stopped(Clean::Cancelled));
    }
    if r.step() == Step::WorktreeRemoved {
        run::boundary(service, root, FailurePoint::BeforeBranchDeletion).map_err(recovery)?;
        if cancelled::<C>(service, request, probe).map_err(recovery)? {
            return Err(Local::Stopped(Clean::Cancelled));
        }
        match cleanup.delete_context_branch(kind, r.item_id(), oid) {
            BranchDeletion::Deleted | BranchDeletion::AlreadyAbsent => {}
            BranchDeletion::Changed => return Err(Local::Stopped(Clean::ContextChanged)),
        }
        r.set_step(Step::BranchDeleted);
        save::<C>(service, root, r).map_err(recovery)?;
    }
    if cancelled::<C>(service, request, probe).map_err(recovery)? {
        return Err(Local::Stopped(Clean::Cancelled));
    }
    if r.step() != Step::BranchDeleted {
        return Err(Local::Stopped(Clean::RecoveryRequired));
    }
    // Git first, with its absence guard held through ONE transaction for the
    // history, the retirement and the record.
    run::boundary(service, root, FailurePoint::BeforeCompletion).map_err(recovery)?;
    if cancelled::<C>(service, request, probe).map_err(recovery)? {
        return Err(Local::Stopped(Clean::Cancelled));
    }
    cleanup
        .require_local_cleanup_absent(kind, r.item_id())
        .map_err(|error| match error {
            TrackingDeletion::Changed => Local::Stopped(Clean::ContextChanged),
            TrackingDeletion::RecoveryRequired => Local::Stopped(Clean::RecoveryRequired),
        })?;
    // With no remote there is no tracking ref to delete: the evidence names none.
    let evidence = cleanup
        .delete_tracking_ref(None, kind, r.item_id(), None, r.operation_id(), oid)
        .map_err(|_| Local::Stopped(Clean::RecoveryRequired))?;
    let completed = state::with_transaction(service, root, |tx, id| {
        // Reappearance after the Git effect is also a refusal, with the record
        // and the retirement unchanged by the transaction's rollback.
        cleanup
            .require_local_cleanup_absent(kind, r.item_id())
            .map_err(|_| state::recovery_required())?;
        // K-22 again, in the transaction that retires.
        if registry_plan(tx, id)? != plan {
            return Ok(false);
        }
        C::complete_record(tx, service, id, r.operation_id(), &evidence, None)?;
        Ok(true)
    });
    let completed = match completed {
        Ok(true) => run::boundary(service, root, FailurePoint::PromotionAfterCompletionCommit)
            .map(|()| true),
        other => other,
    };
    match completed {
        Ok(true) => {}
        Ok(false) => return Err(Local::Configuration),
        // A commit error does not prove rollback: the record is what says.
        Err(_)
            if !state::with_transaction(service, root, |tx, id| {
                C::reconcile_completion(tx, id, r.operation_id())
            })
            .unwrap_or(false) =>
        {
            return Err(Local::Stopped(Clean::RecoveryRequired));
        }
        Err(_) => {}
    }
    r.set_step(Step::Complete);
    r.set_cleanup(None);
    drop(evidence);
    drop(cleanup);
    run::boundary(service, root, FailurePoint::AfterCompletion).map_err(recovery)?;
    Ok(())
}

/// What a finished record answers: the item and the remote branch's outcome.
fn outcome_of<C: CleanupLifecycle>(
    r: &C::Record,
) -> Result<ContextCleanupOutcome, RepositoryError> {
    Ok(ContextCleanupOutcome {
        operation_id: r.operation_id(),
        remote_branch: r.remote_branch().ok_or_else(state::recovery_required)?,
    })
}

/// The exit's one index step: what a cleanup changed is its item's context
/// alone, marked in the completion's transaction, and indexed here. A replay
/// is complete once the index holds it.
fn refresh<C: CleanupLifecycle>(
    service: &RepositoryService,
    root: &Path,
    r: &C::Record,
    replay: bool,
) -> Result<ContextCleanupResult, ContextCleanupError> {
    let outcome = outcome_of::<C>(r)?;
    let contexts = [ContextKey::Item(r.item_id().clone())];
    if replay && service.contexts_indexed(root, &contexts) {
        return Ok(ContextCleanupResult::Complete(outcome));
    }
    let marked = mark_lifecycle_contexts_dirty(
        &service.registry_path,
        root,
        &contexts,
        RepositoryOperation::RepositorySnapshot,
    )
    .is_ok();
    Ok(if marked && run::index_exit(service, root, &contexts) {
        ContextCleanupResult::Complete(outcome)
    } else {
        ContextCleanupResult::IndexPending(IndexPending::new(outcome))
    })
}

impl RepositoryService {
    /// What a cleanup of `request.item_id` would do, read from local state alone.
    pub(in super::super) fn preview_context_cleanup(
        &self,
        request: PreviewContextCleanupRequest,
    ) -> Result<ContextCleanupPreflight, RepositoryError> {
        cleanup_observe::preview(self, &request)
    }

    /// A cleanup, stopping at each safe point when `probe` says so, and
    /// telling `progress` of its steps.
    pub(in super::super) fn cleanup_context_observed(
        &self,
        request: CleanupContextRequest,
        probe: CancellationProbe,
        progress: &mut dyn RunObserver,
    ) -> Result<ContextCleanupResult, ContextCleanupError> {
        match lifecycle_kind(request.kind) {
            LifecycleKind::TicketClosure => run_cleanup_lifecycle::<
                crate::repository::closure::lifecycle::TicketCleanup,
            >(self, request, Some(probe), progress),
            LifecycleKind::DocumentPromotion => {
                run_cleanup_lifecycle::<DocumentCleanup>(self, request, Some(probe), progress)
            }
        }
    }
}
