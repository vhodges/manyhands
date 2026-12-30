//! The runner of `context cleanup`, the third path beside the direct and the
//! branch lifecycles' (Wave 06 Cycle 05, design Part E). A cleanup record has no
//! context child, no integration and no publication: it retires a context that
//! work reached the primary from some other way, and it maps its own stops.
//!
//! With no publication remote the record begins at `confirmed` and goes to the
//! local retirement, with no connection and no reservation. With one, it
//! reserves the repository under the cleanup's own operation (a `close` of its
//! ticket or a `promote` of its document), deletes the item's remote branch at
//! the tip the consent bound, guarded by it, and retires the context once that
//! deletion was observed.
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
    run::{self, BeforeSend, PromotionIo, RemoteDeletion, RunEvent, RunObserver},
    *,
};
use crate::repository::{
    FailurePoint,
    cleanup::{BranchDeletion, ContextCleanup, Precheck, TrackingDeletion, WorktreeRemoval},
    remote::{observation::ObservationConfiguration, reservation, state},
    transport::*,
    *,
};
use std::cell::Cell;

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
    /// The reservation asked a poll to yield, and the poll has yet to.
    PollYielding,
    /// A cancellation, or what interrupted the run.
    Interrupted,
    OperationMismatch,
    RecoveryRequired,
    /// A configuration fence interrupted the cleanup's reservation before the
    /// remote branch's deletion was observed (R10): the operation to abandon.
    Fenced(OperationId),
    /// The remote stopped the cleanup: a transport, key or host stop, or a
    /// delete that did not take (R5, R6).
    Synchronization(Box<SynchronizationError>),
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
            Self::PollYielding => f.write_str("PollYielding"),
            Self::Interrupted => f.write_str("Interrupted"),
            Self::OperationMismatch => f.write_str("OperationMismatch"),
            Self::RecoveryRequired => f.write_str("RecoveryRequired"),
            Self::Fenced(_) => f.write_str("Fenced"),
            Self::Synchronization(error) => f.debug_tuple("Synchronization").field(error).finish(),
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
    /// The digest of the publication remote's endpoints the record began with.
    fn endpoint_digest(&self) -> Option<[u8; 32]>;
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
    /// The record ends refused and the reservation its run holds ends with it,
    /// in the caller's transaction: the record `abandoned`, and the row
    /// `cancelled`, as a parent that is not complete ends one.
    fn abandon_reserved(
        tx: &rusqlite::Transaction<'_>,
        service: &RepositoryService,
        id: i64,
        op: OperationId,
        owner: &RemoteReservation,
    ) -> Result<(), RepositoryError> {
        let mut r = Self::read_record(tx, id, op)?.ok_or_else(state::recovery_required)?;
        r.refuse();
        Self::save_record(tx, id, &r)?;
        reservation::finish_parent(Self::KIND, service, tx, id, owner)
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

/// `context cleanup`'s runner, for the lifecycle `C` over the transport `io`,
/// telling `progress` of the step it takes.
pub(in super::super) fn run_cleanup_lifecycle<C: CleanupLifecycle>(
    service: &RepositoryService,
    mut request: CleanupContextRequest,
    probe: Option<CancellationProbe>,
    io: &mut impl PromotionIo,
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
                // A refused cleanup answers its refusal again, with nothing
                // done but the end of a reservation a lost process left it (a0).
                Step::Abandoned => {
                    end_stranded_row(service, &root, request.operation_id)?;
                    return Err(ContextCleanupError::ExternalChange);
                }
                Step::Superseded => return Err(ContextCleanupError::OperationMismatch),
                _ => {}
            }
            // The same request goes on over a stop between its steps.
            state::with_transaction(service, &root, |tx, id| {
                C::clear_cancellation(tx, id, request.operation_id)
            })
            .map_err(mapped)?;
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
    let mut owner = None;
    let driven = drive::<C, _>(
        service,
        &request,
        probe.as_ref(),
        io,
        &mut r,
        recheck,
        &mut owner,
        progress,
    );
    match driven {
        Ok(()) => refresh::<C>(service, &root, &r, false),
        Err(halt) => Err(ended::<C>(service, &root, &mut r, owner.as_ref(), halt)),
    }
}

/// What stops a cleanup's run, before the error the caller is answered with.
enum Halt {
    /// A difference from consent, found before any reservation is held: the
    /// record ends refused (R1).
    Refused,
    /// A difference from consent, found while the run holds the reservation:
    /// the record ends refused and the reservation ends with it, in one
    /// transaction (R2).
    RefusedHeld,
    /// K-22: the registry's remote or primary is no longer the record's (R11).
    Configuration,
    /// A stop of the removal or a cancellation, kept at its step with its
    /// category (R7, R8, R9).
    Stopped(Clean),
    /// A stop of the remote, kept at its step with its category (R5, R6).
    Remote(SynchronizationError),
    /// An answer the record's step has no part in (R4, R10).
    Answer(ContextCleanupError),
}
impl From<RepositoryError> for Halt {
    fn from(error: RepositoryError) -> Self {
        Halt::Answer(mapped(error))
    }
}
impl From<ContextCleanupError> for Halt {
    fn from(error: ContextCleanupError) -> Self {
        Halt::Answer(error)
    }
}
/// The stop of a step that failed to be written or read: its record is kept
/// and its same request goes on.
fn recovery(_: impl Sized) -> Halt {
    Halt::Stopped(Clean::RecoveryRequired)
}

/// The error a halt is answered with, after what it leaves is done.
fn ended<C: CleanupLifecycle>(
    service: &RepositoryService,
    root: &Path,
    r: &mut C::Record,
    owner: Option<&RemoteReservation>,
    halt: Halt,
) -> ContextCleanupError {
    match halt {
        Halt::Refused => refused::<C>(service, root, r),
        Halt::RefusedHeld => match owner {
            Some(owner) => refused_held::<C>(service, root, r, owner),
            None => refused::<C>(service, root, r),
        },
        Halt::Configuration => configuration_changed::<C>(service, root, r),
        Halt::Stopped(category) => stopped::<C>(service, root, r, category),
        Halt::Remote(error) => {
            r.set_cleanup(Some(run::deletion_error(&error)));
            let _ = save::<C>(service, root, r);
            ContextCleanupError::Synchronization(Box::new(error))
        }
        Halt::Answer(error) => error,
    }
}

/// What the registry's row of the cleanup's operation stands for.
enum Row {
    /// There is none.
    Absent,
    /// A configuration change interrupted it: its generation is not the
    /// registry's.
    Fenced,
    /// It may be taken over.
    Restartable,
    /// It ended, though its record has not.
    Ended,
}

fn row_standing(
    service: &RepositoryService,
    root: &Path,
    op: OperationId,
) -> Result<Row, RepositoryError> {
    state::with_transaction(service, root, |tx, id| {
        Ok(match state::read_operation(tx, id, op)? {
            None => Row::Absent,
            Some(row) => match row.phase {
                RemoteOperationPhase::Completed
                | RemoteOperationPhase::Cancelled
                | RemoteOperationPhase::Failed => Row::Ended,
                _ if row.generation != state::generation(tx, id)? => Row::Fenced,
                _ => Row::Restartable,
            },
        })
    })
}

/// (a0): a refused record whose row a process lost after reserving left in a
/// reservation phase has that row ended, under the repository lease and in one
/// transaction, unless a process still works under it.
fn end_stranded_row(
    service: &RepositoryService,
    root: &Path,
    op: OperationId,
) -> Result<(), ContextCleanupError> {
    let (repository, _) = canonical_repository_root(root, RepositoryOperation::RepositorySnapshot)?;
    let _lease = repository_lease(&repository, root, RepositoryOperation::RepositorySnapshot)?;
    state::with_transaction(service, root, |tx, id| {
        let Some(row) = state::read_operation(tx, id, op)? else {
            return Ok(());
        };
        if !reservation::holds_reservation(row.phase) {
            return Ok(());
        }
        let holder = tx
            .query_row(
                "SELECT host, installation, pid, pid_started FROM remote_operation_records
                  WHERE id=?1",
                [row.id],
                |r| crate::repository::liveness::StoredHolder::from_row(r, 0),
            )
            .map_err(|_| state::recovery_required())?;
        if service.remote_holder_works(&service.host_identity(tx), holder, row.phase) {
            return Err(RepositoryError::new(
                RepositoryOperation::RepositorySnapshot,
                None,
                RepositoryErrorKind::RepositoryBusy,
                "another process is at work under the operation",
            )
            .with_blocker(Some(Blocker {
                family: OperationFamily::Remote,
                operation_id: op,
                live: Some(true),
                seen: None,
            })));
        }
        parent::end_parent_row(tx, id, op)
    })
    .map_err(|error| match error.kind {
        RepositoryErrorKind::RepositoryBusy => ContextCleanupError::Repository(error),
        _ => mapped(error),
    })
}

/// A reservation that is the cleanup's own, taken over after a stop (a) or made
/// new (c), with the configuration its endpoints were frozen under.
struct Reserved {
    configuration: ObservationConfiguration,
    plan: RemoteRefPlan,
}

/// The run after its record is begun or found: the remote branch's deletion
/// with a remote (a to f), then the local retirement (g).
#[allow(clippy::too_many_arguments)]
fn drive<C: CleanupLifecycle, I: PromotionIo>(
    service: &RepositoryService,
    request: &CleanupContextRequest,
    probe: Option<&CancellationProbe>,
    io: &mut I,
    r: &mut C::Record,
    recheck: bool,
    owner: &mut Option<RemoteReservation>,
    progress: &mut dyn RunObserver,
) -> Result<(), Halt> {
    let root = &request.root;
    let plan = match r.remote_name() {
        Some(remote) => Some(
            RemoteRefPlan::from_configuration(remote, r.primary_branch().unwrap_or_default())
                .map_err(recovery)?,
        ),
        None => None,
    };
    let mut reserved: Option<Reserved> = None;
    if let Some(plan) = &plan {
        // (a): the row of an earlier stop is taken over, or found fenced.
        match row_standing(service, root, r.operation_id()).map_err(recovery)? {
            Row::Absent if r.step() == Step::Confirmed => {}
            Row::Absent | Row::Ended => return Err(Halt::Stopped(Clean::RecoveryRequired)),
            Row::Fenced => {
                // A fence before the deletion was observed is the operation's
                // to abandon (R10); after it the run finishes the retirement
                // with no connection and ends the row with the record (R-39).
                if matches!(r.step(), Step::Confirmed | Step::RemoteDeleting) {
                    return Err(Halt::Answer(ContextCleanupError::Fenced(r.operation_id())));
                }
            }
            Row::Restartable => {
                let target = target_of::<C>(plan, r)?;
                let taken = service
                    .restart_remote_lifecycle(C::KIND, root, r.operation_id(), &target)
                    .map_err(mapped_busy)?;
                *owner = Some(held(taken)?);
                run::safe(
                    service,
                    root,
                    owner.as_ref().unwrap(),
                    RemoteOperationSafePoint::BeforeTransport,
                )
                .map_err(Halt::Stopped)?;
                // Before the delete, the endpoints the record consented to are
                // the ones the frozen configuration still holds.
                if matches!(r.step(), Step::Confirmed | Step::RemoteDeleting) {
                    let frozen = service
                        .observation_configuration(root, plan)
                        .map_err(recovery)?;
                    if r.endpoint_digest() != Some(frozen.endpoint_digest()) {
                        if r.step() == Step::Confirmed {
                            return Err(Halt::RefusedHeld);
                        }
                        // A live endpoint digest that differs at
                        // `remote_deleting` is a configuration change, which
                        // fences every held row.
                        state::with_transaction(service, root, |tx, id| {
                            state::configure_endpoints(tx, id, plan, &frozen.endpoint_digest())
                                .map(drop)
                        })
                        .map_err(recovery)?;
                        return Err(Halt::Answer(ContextCleanupError::Fenced(r.operation_id())));
                    }
                    reserved = Some(Reserved {
                        configuration: frozen,
                        plan: plan.clone(),
                    });
                }
            }
        }
    }
    // (b): what the record consented to, read again by a run that did not
    // begin it.
    if recheck && r.step() == Step::Confirmed && !consent_holds::<C>(service, request)? {
        return Err(if owner.is_some() {
            Halt::RefusedHeld
        } else {
            Halt::Refused
        });
    }
    if let Some(plan) = &plan {
        // (c): a new reservation, once the endpoints are the consented ones.
        if r.step() == Step::Confirmed && owner.is_none() {
            let frozen = service
                .observation_configuration(root, plan)
                .map_err(recovery)?;
            if r.endpoint_digest() != Some(frozen.endpoint_digest()) {
                return Err(Halt::Refused);
            }
            state::with_transaction(service, root, |tx, id| {
                state::configure_endpoints(tx, id, plan, &frozen.endpoint_digest()).map(drop)
            })
            .map_err(recovery)?;
            let target = target_of::<C>(plan, r)?;
            let taken = service
                .reserving(root, r.operation_id(), || {
                    service.reserve_remote_operation(root, r.operation_id(), &target)
                })
                .map_err(mapped_busy)?;
            *owner = Some(held(taken)?);
            // R3: an abandon landed before the reservation existed. It is
            // found before the safe point, which may refuse and leave the
            // row in a reservation phase under a record that ended (R-40).
            let op = r.operation_id();
            let ended = state::with_transaction(service, root, |tx, id| {
                reservation::owned(service, tx, id, owner.as_ref().unwrap())?;
                let record = C::read_record(tx, id, op)?.ok_or_else(state::recovery_required)?;
                if record.step().terminal() {
                    parent::end_parent_row(tx, id, op)?;
                    return Ok(true);
                }
                Ok(false)
            })
            .map_err(recovery)?;
            if ended {
                return Err(Halt::Answer(ContextCleanupError::ExternalChange));
            }
            run::safe(
                service,
                root,
                owner.as_ref().unwrap(),
                RemoteOperationSafePoint::BeforeTransport,
            )
            .map_err(Halt::Stopped)?;
            reserved = Some(Reserved {
                configuration: frozen,
                plan: plan.clone(),
            });
        }
        // (d) and (e): the checks before the delete, and the delete.
        if matches!(r.step(), Step::Confirmed | Step::RemoteDeleting) {
            let reserved = reserved.as_ref().ok_or(recovery(()))?;
            delete_remote::<C, I>(
                service,
                request,
                probe,
                io,
                r,
                owner.as_ref().ok_or(recovery(()))?,
                reserved,
            )?;
        } else if let Some(owner) = owner.as_ref() {
            // Restart from a local step needs no network. Re-establish the
            // exact safe-point evidence under the new epoch before completion.
            run::safe(
                service,
                root,
                owner,
                RemoteOperationSafePoint::AfterAdvertisement,
            )
            .map_err(Halt::Stopped)?;
        }
    }
    retire_locally::<C>(service, request, probe, r, owner, plan.as_ref(), progress)
}

/// A reservation answered as it was asked for: what holds it, or the answer
/// its code names (R4).
fn held(outcome: RemoteReservationOutcome) -> Result<RemoteReservation, Halt> {
    match outcome {
        RemoteReservationOutcome::Reserved(owner) => Ok(owner),
        RemoteReservationOutcome::Busy => Err(Halt::Answer(ContextCleanupError::Busy)),
        RemoteReservationOutcome::PollYielding => {
            Err(Halt::Answer(ContextCleanupError::PollYielding))
        }
        _ => Err(Halt::Stopped(Clean::RecoveryRequired)),
    }
}

/// An error of a reservation: a repository that is busy keeps what names its
/// holder.
fn mapped_busy(error: RepositoryError) -> Halt {
    match error.kind {
        RepositoryErrorKind::RepositoryBusy => Halt::Answer(ContextCleanupError::Repository(error)),
        _ => Halt::Answer(mapped(error)),
    }
}

fn target_of<C: CleanupLifecycle>(
    plan: &RemoteRefPlan,
    r: &C::Record,
) -> Result<RemoteOperationTarget, Halt> {
    RemoteOperationTarget::for_context(
        plan,
        C::KIND.action(),
        C::KIND.authoring(),
        r.item_id().clone(),
    )
    .map_err(recovery)
}

/// (d) to (e): the checks before anything is sent, then the remote branch's
/// deletion guarded by `R`, or with none, the fresh evidence that it is not
/// there; the outcome is written with the step after it (R-42).
fn delete_remote<C: CleanupLifecycle, I: PromotionIo>(
    service: &RepositoryService,
    request: &CleanupContextRequest,
    probe: Option<&CancellationProbe>,
    io: &mut I,
    r: &mut C::Record,
    owner: &RemoteReservation,
    reserved: &Reserved,
) -> Result<(), Halt> {
    let root = &request.root;
    let (plan, configuration) = (&reserved.plan, &reserved.configuration);
    let kind = C::KIND.authoring();
    let oid = r.merged_context().ok_or(recovery(()))?;
    let transport = || VerifySshTransportRequest {
        root: root.clone(),
        direction: SshDirection::Delete,
        approval: None,
    };
    if r.step() == Step::Confirmed {
        run::boundary(service, root, FailurePoint::BeforeRemoteDeletion).map_err(recovery)?;
        if cancelled::<C>(service, request, probe).map_err(recovery)? {
            return Err(Halt::Stopped(Clean::Cancelled));
        }
        // P-1's checks against `L`: the consented work is what is there, and
        // a worktree that is not clean, locked or holding another repository
        // refuses before anything is deleted.
        let cleanup = ContextCleanup::acquire(root).map_err(recovery)?;
        if !matches!(
            cleanup.precheck_head_and_status(service, kind, r.item_id(), oid),
            Precheck::Ok
        ) || !matches!(
            cleanup.full_check(service, kind, r.item_id(), oid),
            Precheck::Ok
        ) {
            return Err(Halt::RefusedHeld);
        }
    }
    let outcome = match r.remote_context_oid() {
        Some(tip) => {
            // The hook saves `remote_deleting` with the safe point, in the
            // transaction that acknowledges it, and only for the branch at `R`.
            let saved = Cell::new(r.step() == Step::RemoteDeleting);
            let base = r.clone();
            let mut before_send = |advertised: Option<Oid>| -> Result<BeforeSend, RepositoryError> {
                let op = base.operation_id();
                let (decision, writes) = service.remote_safe_point_then(
                    root,
                    owner,
                    RemoteOperationSafePoint::AfterAdvertisement,
                    |tx, id, decision| {
                        if decision != RemoteSafePointOutcome::Continue {
                            return Ok((BeforeSend::Held, false));
                        }
                        Ok(match advertised {
                            None => (BeforeSend::Absent, false),
                            Some(found) if found != tip => (BeforeSend::Moved(found), false),
                            Some(_) if saved.get() => (BeforeSend::Send, false),
                            Some(_) => {
                                let stored = C::read_record(tx, id, op)?
                                    .ok_or_else(state::recovery_required)?;
                                if stored.cancel_requested() {
                                    return Ok((BeforeSend::Held, false));
                                }
                                // The flag is the requesting thread's: the one stored
                                // is the one kept.
                                let mut deleting = base.clone();
                                deleting.set_cancel_requested(stored.cancel_requested());
                                deleting.set_step(Step::RemoteDeleting);
                                deleting.set_cleanup(None);
                                C::save_record(tx, id, &deleting)?;
                                (BeforeSend::Send, true)
                            }
                        })
                    },
                )?;
                if writes {
                    saved.set(true);
                }
                Ok(decision)
            };
            let deleted = io.delete(
                service,
                transport(),
                plan,
                owner,
                configuration,
                tip,
                r.item_id(),
                &mut before_send,
            );
            if saved.get() {
                r.set_step(Step::RemoteDeleting);
                r.set_cleanup(None);
            }
            match deleted {
                Err(error) => return Err(after_error::<C>(service, request, probe, r, error)),
                Ok(RemoteDeletion::Held) => return Err(Halt::Stopped(Clean::Cancelled)),
                // The branch was already gone: before the delete was saved,
                // it is not there to delete; once it was, an earlier try
                // took it (K-20).
                Ok(RemoteDeletion::Absent) => {
                    if saved.get() {
                        RemoteBranchOutcome::Deleted
                    } else {
                        RemoteBranchOutcome::Absent
                    }
                }
                Ok(RemoteDeletion::Moved(_))
                | Ok(RemoteDeletion::Sent(DeleteObservation::Changed(_))) => {
                    return Err(Halt::RefusedHeld);
                }
                Ok(RemoteDeletion::Sent(DeleteObservation::StillPresent(_))) => {
                    return Err(Halt::Remote(SynchronizationError::PushRejected));
                }
                Ok(RemoteDeletion::Sent(DeleteObservation::Deleted)) => {
                    run::safe(
                        service,
                        root,
                        owner,
                        RemoteOperationSafePoint::AfterAdvertisement,
                    )
                    .map_err(Halt::Stopped)?;
                    RemoteBranchOutcome::Deleted
                }
            }
        }
        None => {
            // With no tip observed, retirement requires fresh evidence that the
            // branch is not there either (R-31).
            let advertised = io
                .advertise(
                    service,
                    transport(),
                    plan,
                    owner,
                    configuration,
                    r.item_id(),
                )
                .map_err(|error| after_error::<C>(service, request, probe, r, error))?;
            run::safe(
                service,
                root,
                owner,
                RemoteOperationSafePoint::AfterAdvertisement,
            )
            .map_err(Halt::Stopped)?;
            if advertised.is_some() {
                return Err(Halt::RefusedHeld);
            }
            RemoteBranchOutcome::Unneeded
        }
    };
    r.set_step(Step::RemoteDeleted);
    r.set_remote_branch(outcome);
    r.set_cleanup(None);
    save::<C>(service, root, r).map_err(recovery)?;
    run::boundary(service, root, FailurePoint::AfterRemoteDeletion).map_err(recovery)?;
    Ok(())
}

/// What a delete or an advertisement that failed stops the run as: a fence
/// that interrupted the row first (R10), the stop of a run asked to (R8, R9),
/// or the remote's own (R5).
fn after_error<C: CleanupLifecycle>(
    service: &RepositoryService,
    request: &CleanupContextRequest,
    probe: Option<&CancellationProbe>,
    r: &C::Record,
    error: SynchronizationError,
) -> Halt {
    let fenced =
        state::with_transaction(
            service,
            &request.root,
            |tx, id| match state::read_operation(tx, id, r.operation_id())? {
                Some(row) => Ok(row.generation != state::generation(tx, id)?),
                None => Ok(false),
            },
        )
        .unwrap_or(false);
    if fenced {
        return Halt::Answer(ContextCleanupError::Fenced(r.operation_id()));
    }
    if let SynchronizationError::Repository(inner) = &error
        && inner.kind == RepositoryErrorKind::RecoveryRequired
        && cancelled::<C>(service, request, probe).unwrap_or(false)
    {
        return Halt::Stopped(Clean::Cancelled);
    }
    match run::deletion_error(&error) {
        Clean::Cancelled => Halt::Stopped(Clean::Cancelled),
        _ => Halt::Remote(error),
    }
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
            preview.publication_remote(),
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

/// The record ends refused, and the reservation the run holds ends with it, in
/// the transaction of the safe point that acknowledges it (R2).
fn refused_held<C: CleanupLifecycle>(
    service: &RepositoryService,
    root: &Path,
    r: &mut C::Record,
    owner: &RemoteReservation,
) -> ContextCleanupError {
    let op = r.operation_id();
    match service.remote_safe_point_then(
        root,
        owner,
        RemoteOperationSafePoint::AfterAdvertisement,
        |tx, id, _| C::abandon_reserved(tx, service, id, op, owner),
    ) {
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

/// Whether the cleanup's reservation is still the run's, or fenced: a row the
/// registry's configuration moved on from is ended with the record, and one
/// that is neither stops the run.
fn owned_or_fenced(
    service: &RepositoryService,
    root: &Path,
    owner: Option<&RemoteReservation>,
    op: OperationId,
) -> Result<(), Halt> {
    let Some(owner) = owner else {
        return Ok(());
    };
    state::with_transaction(service, root, |tx, id| {
        if reservation::owned(service, tx, id, owner).is_ok() {
            return Ok(());
        }
        match state::read_operation(tx, id, op)? {
            Some(row)
                if row.phase == RemoteOperationPhase::Interrupted
                    && row.generation != state::generation(tx, id)? =>
            {
                Ok(())
            }
            _ => Err(state::recovery_required()),
        }
    })
    .map_err(recovery)
}

/// (g): the worktree removed and the local branch deleted at `L` by
/// compare-and-swap, the tracking ref deleted with `R` as its expected value
/// (with a remote), and the context recorded retired at `L`, in one
/// transaction with the record's completion.
fn retire_locally<C: CleanupLifecycle>(
    service: &RepositoryService,
    request: &CleanupContextRequest,
    probe: Option<&CancellationProbe>,
    r: &mut C::Record,
    owner: &Option<RemoteReservation>,
    remote_plan: Option<&RemoteRefPlan>,
    progress: &mut dyn RunObserver,
) -> Result<(), Halt> {
    let root = &request.root;
    let kind = C::KIND.authoring();
    // K-22: the registry's plan is the record's. A difference before anything
    // was removed is a difference from consent (R1), and from then on it is
    // the configuration's (R11).
    let plan = recorded_plan(r);
    let in_registry = state::with_transaction(service, root, registry_plan).map_err(recovery)?;
    if in_registry != plan {
        return Err(if r.step() == Step::Confirmed {
            Halt::Refused
        } else {
            Halt::Configuration
        });
    }
    if cancelled::<C>(service, request, probe).map_err(recovery)? {
        return Err(Halt::Stopped(Clean::Cancelled));
    }
    progress.event(RunEvent::CleaningUp);
    let oid = r
        .merged_context()
        .ok_or(Halt::Stopped(Clean::RecoveryRequired))?;
    let cleanup = ContextCleanup::acquire(root).map_err(recovery)?;
    // CC12's two checks against `L`, as the remote path runs them before its
    // delete: with no remote, what they find at `confirmed` refuses with nothing
    // removed (R1), so no record is left at `worktree_removing` for a removal
    // that touched nothing, which `operation abandon` could not end.
    if r.step() == Step::Confirmed
        && (!matches!(
            cleanup.precheck_head_and_status(service, kind, r.item_id(), oid),
            Precheck::Ok
        ) || !matches!(
            cleanup.full_check(service, kind, r.item_id(), oid),
            Precheck::Ok
        ))
    {
        return Err(Halt::Refused);
    }
    // With no remote the outcome is `none`, and is written with the step that
    // goes to the worktree; with one it was written with the step after the
    // delete.
    let fresh = matches!(r.step(), Step::Confirmed | Step::RemoteDeleted);
    if fresh {
        owned_or_fenced(service, root, owner.as_ref(), r.operation_id())?;
        if r.step() == Step::Confirmed {
            r.set_remote_branch(RemoteBranchOutcome::Unneeded);
        }
        r.set_step(Step::WorktreeRemoving);
        r.set_cleanup(None);
        save::<C>(service, root, r).map_err(recovery)?;
    }
    if r.step() == Step::WorktreeRemoving {
        run::boundary(service, root, FailurePoint::DuringWorktreeRemoval).map_err(recovery)?;
        if cancelled::<C>(service, request, probe).map_err(recovery)? {
            return Err(Halt::Stopped(Clean::Cancelled));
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
            WorktreeRemoval::Changed => return Err(Halt::Stopped(Clean::ContextChanged)),
            WorktreeRemoval::RecoveryRequired => {
                return Err(Halt::Stopped(Clean::RecoveryRequired));
            }
        }
        r.set_step(Step::WorktreeRemoved);
        r.set_cleanup(None);
        save::<C>(service, root, r).map_err(recovery)?;
    }
    if cancelled::<C>(service, request, probe).map_err(recovery)? {
        return Err(Halt::Stopped(Clean::Cancelled));
    }
    if r.step() == Step::WorktreeRemoved {
        run::boundary(service, root, FailurePoint::BeforeBranchDeletion).map_err(recovery)?;
        if cancelled::<C>(service, request, probe).map_err(recovery)? {
            return Err(Halt::Stopped(Clean::Cancelled));
        }
        owned_or_fenced(service, root, owner.as_ref(), r.operation_id())?;
        match cleanup.delete_context_branch(kind, r.item_id(), oid) {
            BranchDeletion::Deleted | BranchDeletion::AlreadyAbsent => {}
            BranchDeletion::Changed => return Err(Halt::Stopped(Clean::ContextChanged)),
        }
        r.set_step(Step::BranchDeleted);
        save::<C>(service, root, r).map_err(recovery)?;
    }
    if cancelled::<C>(service, request, probe).map_err(recovery)? {
        return Err(Halt::Stopped(Clean::Cancelled));
    }
    if r.step() != Step::BranchDeleted {
        return Err(Halt::Stopped(Clean::RecoveryRequired));
    }
    // Git first, with its absence guard held through ONE transaction for the
    // history, the retirement and the record.
    run::boundary(service, root, FailurePoint::BeforeCompletion).map_err(recovery)?;
    if cancelled::<C>(service, request, probe).map_err(recovery)? {
        return Err(Halt::Stopped(Clean::Cancelled));
    }
    cleanup
        .require_local_cleanup_absent(kind, r.item_id())
        .map_err(|error| match error {
            TrackingDeletion::Changed => Halt::Stopped(Clean::ContextChanged),
            TrackingDeletion::RecoveryRequired => Halt::Stopped(Clean::RecoveryRequired),
        })?;
    // The tracking ref is deleted with `R` as its expected value, and there is
    // none to delete with no remote.
    let evidence = cleanup
        .delete_tracking_ref(
            remote_plan,
            kind,
            r.item_id(),
            remote_plan.and(r.remote_context_oid()),
            r.operation_id(),
            oid,
        )
        .map_err(|_| Halt::Stopped(Clean::RecoveryRequired))?;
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
        // The reservation is the run's, or fenced: a fenced row is ended with
        // the record, with no owner (R-39); anything else is refused by the
        // completion itself.
        let owned = owner
            .as_ref()
            .filter(|owner| reservation::owned(service, tx, id, owner).is_ok());
        C::complete_record(tx, service, id, r.operation_id(), &evidence, owned)?;
        Ok(true)
    });
    // The commit's result may be lost after it was made: a test says so.
    #[cfg(test)]
    let completed = match completed {
        Ok(true) => super::run_tests::completion_returned(service, root, Ok(())).map(|()| true),
        other => other,
    };
    let completed = match completed {
        Ok(true) => run::boundary(service, root, FailurePoint::PromotionAfterCompletionCommit)
            .map(|()| true),
        other => other,
    };
    match completed {
        Ok(true) => {}
        Ok(false) => return Err(Halt::Configuration),
        // A commit error does not prove rollback: the record is what says.
        Err(_)
            if !state::with_transaction(service, root, |tx, id| {
                C::reconcile_completion(tx, id, r.operation_id())
            })
            .unwrap_or(false) =>
        {
            return Err(Halt::Stopped(Clean::RecoveryRequired));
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

    /// A cleanup over the production transport, stopping at each safe point
    /// when `probe` says so, and telling `progress` of its steps.
    pub(in super::super) fn cleanup_context_observed<P: SessionCredentialProvider>(
        &self,
        request: CleanupContextRequest,
        session: &mut SessionCredentials<P>,
        probe: CancellationProbe,
        progress: &mut dyn RunObserver,
    ) -> Result<ContextCleanupResult, ContextCleanupError> {
        let kind = lifecycle_kind(request.kind);
        let mut io = run::Direct(session, kind, false);
        match kind {
            LifecycleKind::TicketClosure => run_cleanup_lifecycle::<
                crate::repository::closure::lifecycle::TicketCleanup,
            >(
                self, request, Some(probe), &mut io, progress
            ),
            LifecycleKind::DocumentPromotion => run_cleanup_lifecycle::<DocumentCleanup>(
                self,
                request,
                Some(probe),
                &mut io,
                progress,
            ),
        }
    }
}
