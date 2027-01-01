//! Durable arbitration only. Tokens hold no SQLite guard, Git lease or transport.
#[cfg(test)]
#[path = "reservation_tests.rs"]
mod tests;
use std::{path::Path, sync::Arc};

use rusqlite::{OptionalExtension, Transaction, params};

use super::{
    RemoteOperationAction, RemoteOperationPhase, RemoteOperationPriority, RemoteOperationSafePoint,
    RemoteOperationTarget, RemoteOutcomeCategory, state,
};
use crate::repository::{
    Blocker, OperationId, RepositoryError, RepositoryErrorKind, RepositoryOperation,
    RepositoryService, promotion::lifecycle::LifecycleKind,
};

#[cfg(test)]
type PromotionReservationHook = Box<dyn FnOnce()>;
#[cfg(test)]
thread_local! {static PROMOTION_RESERVATION_HOOKS:std::cell::RefCell<std::collections::BTreeMap<String,PromotionReservationHook>>=std::cell::RefCell::new(std::collections::BTreeMap::new());}
#[cfg(test)]
pub(in super::super) fn set_promotion_reservation_hook(
    op: OperationId,
    hook: impl FnOnce() + 'static,
) {
    PROMOTION_RESERVATION_HOOKS.with(|h| h.borrow_mut().insert(op.to_string(), Box::new(hook)));
}
#[cfg(test)]
fn promotion_reservation_checkpoint(op: OperationId) {
    if let Some(hook) = PROMOTION_RESERVATION_HOOKS.with(|h| h.borrow_mut().remove(&op.to_string()))
    {
        hook();
    }
}

/// Ownership is granted once. Exact replay returns inspection, never another token.
#[derive(Debug)]
pub struct RemoteReservation {
    scope: Arc<()>,
    operation_id: OperationId,
    repository_id: i64,
    generation: i64,
    epoch: i64,
    retirement: Option<Box<crate::repository::context_retirement::record::ObserverExecution>>,
    original_source: Option<Box<crate::repository::context_retirement::source::OriginalPollSource>>,
}

impl RemoteReservation {
    pub(in super::super) fn capture_retirement_target(
        &self,
        service: &RepositoryService,
        git: &git2::Repository,
        cleanup: &crate::repository::cleanup::ContextCleanup,
        ordinal: usize,
        row: &super::PollTargetReport,
    ) -> Result<(), RepositoryError> {
        if let Some(source) = &self.original_source {
            source.capture_target(service, git, cleanup, ordinal, row)?;
        }
        Ok(())
    }
    pub(in super::super) fn set_retirement_cancellation(
        &mut self,
        cancel: crate::repository::CancellationToken,
    ) -> Result<(), RepositoryError> {
        self.retirement
            .as_deref_mut()
            .ok_or_else(state::recovery_required)?
            .set_cancellation(cancel);
        Ok(())
    }
    pub fn operation_id(&self) -> OperationId {
        self.operation_id
    }
}

#[derive(Clone, Debug)]
pub struct RemoteOperationInspection {
    operation_id: OperationId,
    phase: RemoteOperationPhase,
    completed_step: Option<RemoteOperationSafePoint>,
    yield_requested: bool,
    cancel_requested: bool,
    outcome: Option<RemoteOutcomeCategory>,
    sync_checkpoint: Option<state::SynchronizationCheckpoint>,
    sync_evidence: state::SynchronizationEvidence,
    authority: Option<state::SynchronizationAuthority>,
    index_pending: bool,
}

impl From<state::StoredRemoteOperation> for RemoteOperationInspection {
    fn from(record: state::StoredRemoteOperation) -> Self {
        Self {
            operation_id: record.operation_id,
            phase: record.phase,
            completed_step: record.completed_step,
            yield_requested: record.yield_requested,
            cancel_requested: record.cancel_requested,
            outcome: record.outcome,
            sync_checkpoint: record.sync_checkpoint,
            sync_evidence: record.sync_evidence,
            authority: record.authority,
            index_pending: record.index_pending,
        }
    }
}

impl RemoteOperationInspection {
    pub(crate) fn sync_checkpoint(&self) -> Option<state::SynchronizationCheckpoint> {
        self.sync_checkpoint
    }
    pub(crate) fn sync_evidence(&self) -> &state::SynchronizationEvidence {
        &self.sync_evidence
    }
    pub(crate) fn authority(&self) -> Option<state::SynchronizationAuthority> {
        self.authority
    }
    pub(crate) fn index_pending(&self) -> bool {
        self.index_pending
    }

    pub fn operation_id(&self) -> OperationId {
        self.operation_id
    }
    pub fn phase(&self) -> RemoteOperationPhase {
        self.phase
    }
    pub fn completed_step(&self) -> Option<RemoteOperationSafePoint> {
        self.completed_step
    }
    pub fn yield_requested(&self) -> bool {
        self.yield_requested
    }
    pub fn cancel_requested(&self) -> bool {
        self.cancel_requested
    }
    pub fn outcome(&self) -> Option<RemoteOutcomeCategory> {
        self.outcome
    }
}

#[derive(Debug)]
pub enum RemoteReservationOutcome {
    Reserved(RemoteReservation),
    Replay(RemoteOperationInspection),
    PollYielding,
    Busy,
}

/// Internal full-poll gate; the public poll result belongs to Task 6.
#[derive(Debug)]
pub(crate) enum RemotePollReservationOutcome {
    Reservation(RemoteReservationOutcome),
    ConflictPending,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoteSafePointOutcome {
    Continue,
    Interrupted,
    Cancelled,
}

/// How one fresh Push-direction advertisement relates to a recorded immutable
/// push intent. The caller computes it from actual commit ancestry; a Fetch
/// advertisement is never an input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PushIntentRelation {
    Equal,
    /// The advertised commit is a strict ancestor of the intent.
    Behind,
    /// The advertised commit is a strict descendant of the intent.
    Ahead,
    Diverged,
    Absent,
}

/// The newest publication intent of a synchronization, read under ownership.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PublicationIntent {
    None,
    /// The immutable `push_oid` of the legacy envelope; no attempt follows it.
    Legacy(git2::Oid),
    /// The candidate of the newest prepared or returned publication attempt.
    Attempt(git2::Oid),
    /// The earlier intent is reconciled and no new push intent exists yet.
    Open,
    /// The newest attempt is verified; only classification remains.
    Verified(git2::Oid),
}

/// Freshly proved inputs for reconciling the newest publication intent.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PublicationSettlement {
    pub intent: PublicationIntent,
    /// Clean, validated HEAD of the target.
    pub local_oid: git2::Oid,
    /// The caller validated `local_oid` as a clean descendant of a released
    /// local checkpoint rather than the recorded intent itself.
    pub continuation: bool,
    pub advertised_oid: Option<git2::Oid>,
    /// None only for an already open attempt, which needs no observation.
    pub relation: Option<PushIntentRelation>,
}

fn mismatch() -> RepositoryError {
    RepositoryError::new(
        RepositoryOperation::RepositorySnapshot,
        None,
        RepositoryErrorKind::OperationMismatch,
        "the remote operation ID is bound to a different action or target",
    )
}

/// The sole allowed local-ID coexistence is the exact authoritative action's
/// refresh handoff: a refresh with the synchronization's hand-off target at
/// its authoritative commit (P-4), or with no target, as older builds and a
/// lifecycle's child begin it. Check every row, including failed/in-progress
/// rows.
fn validate_index_identity(
    tx: &Transaction<'_>,
    id: i64,
    record: &state::StoredRemoteOperation,
) -> Result<(), RepositoryError> {
    let hand_off = state::synchronization_target(&record.target)
        .zip(record.authority)
        .map(|(target, authority)| {
            crate::repository::recovery::synchronization_index_target(&target, authority.oid())
        });
    let unrelated: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM operation_records WHERE operation_ulid=?1 AND (repository_id IS NULL OR repository_id!=?2 OR root_path!=(SELECT root_path FROM repositories WHERE id=?2) OR action!='refresh' OR target IS NULL OR (target!='' AND target IS NOT ?3)))",params![record.operation_id.to_string(),id,hand_off],|row|row.get(0)).map_err(|_| state::recovery_required())?;
    if unrelated { Err(mismatch()) } else { Ok(()) }
}

fn now() -> i64 {
    time::OffsetDateTime::now_utc().unix_timestamp().max(0)
}

fn token(
    service: &RepositoryService,
    repository_id: i64,
    record: &state::StoredRemoteOperation,
) -> RemoteReservation {
    RemoteReservation {
        scope: Arc::clone(&service.remote_reservation_scope),
        operation_id: record.operation_id,
        repository_id,
        generation: record.generation,
        epoch: record.owner_epoch,
        retirement: None,
        original_source: None,
    }
}

pub(in super::super) fn retirement_token(
    service: &RepositoryService,
    repository_id: i64,
    record: &state::StoredRemoteOperation,
    execution: crate::repository::context_retirement::record::ObserverExecution,
) -> RemoteReservation {
    let mut owner = token(service, repository_id, record);
    owner.retirement = Some(Box::new(execution));
    owner
}

impl RemoteReservation {
    pub(in super::super) fn retirement_execution(
        &self,
    ) -> Result<&crate::repository::context_retirement::record::ObserverExecution, RepositoryError>
    {
        self.retirement
            .as_deref()
            .ok_or_else(state::recovery_required)
    }
}

/// Whether an operation in `phase` holds its registration's reservation.
pub(in super::super) fn holds_reservation(phase: RemoteOperationPhase) -> bool {
    active(phase)
}

fn active(phase: RemoteOperationPhase) -> bool {
    matches!(
        phase,
        RemoteOperationPhase::Reserved
            | RemoteOperationPhase::Advertising
            | RemoteOperationPhase::Persisting
            | RemoteOperationPhase::FetchPrepared
            | RemoteOperationPhase::FetchObserved
            | RemoteOperationPhase::LocalPrepared
            | RemoteOperationPhase::LocalFastForwarded
            | RemoteOperationPhase::PushPrepared
            | RemoteOperationPhase::PushReturned
            | RemoteOperationPhase::PushVerified
            | RemoteOperationPhase::Reconciling
    )
}

/// Called inside the same immediate transaction as the following state write.
pub(in super::super) fn owned(
    service: &RepositoryService,
    tx: &Transaction<'_>,
    repository_id: i64,
    owner: &RemoteReservation,
) -> Result<state::StoredRemoteOperation, RepositoryError> {
    let record = owned_record(service, tx, repository_id, owner)?;
    if let Some(source) = &owner.original_source {
        source.validate(service, tx, repository_id, &record)?;
    } else if let Some(execution) = &owner.retirement {
        execution.validate_observer(service, tx, repository_id, &record)?;
    } else {
        if record.poll_kind == Some(state::PollKind::Update) {
            crate::repository::context_retirement::record::require_update_poll_id_available(
                tx,
                repository_id,
                owner.operation_id,
                record.priority,
            )?;
        } else {
            crate::repository::context_retirement::record::require_foreign_id_available(
                tx,
                owner.operation_id,
            )?;
        }
        crate::repository::recovery::require_no_pending_local(
            tx,
            repository_id,
            &crate::repository::recovery::CallScope::of_remote(&record.target),
        )?;
    }
    Ok(record)
}

/// Only STOP-aware entry points use this path. It preserves full source ownership
/// validation, but routes CURRENT-F2 cancellation into normal acknowledgement.
/// All other owned mutations remain continuation-strict; ordinary owners retain
/// their existing predicates and request handling unchanged.
fn owned_for_acknowledgement(
    service: &RepositoryService,
    tx: &Transaction<'_>,
    repository_id: i64,
    owner: &RemoteReservation,
) -> Result<state::StoredRemoteOperation, RepositoryError> {
    if let Some(source) = &owner.original_source {
        let mut record = owned_record(service, tx, repository_id, owner)?;
        record.cancel_requested |=
            source.validate_ownership(service, tx, repository_id, &record)?;
        Ok(record)
    } else {
        owned(service, tx, repository_id, owner)
    }
}

/// Whether the generation of `record` is the repository's, or the row is a
/// conflict that is carried into the repository's newer generation: its own
/// remote is still the configured one (`state::conflict_generation_accepted`).
/// A fence ends every active row, so an active row of an older generation
/// exists only where a person's resolve or resume took a carried conflict up.
fn current_or_carried(
    tx: &Transaction<'_>,
    repository_id: i64,
    record: &state::StoredRemoteOperation,
) -> Result<bool, RepositoryError> {
    Ok(record.generation == state::generation(tx, repository_id)?
        || state::has_conflict_history(tx, record.id)?
            && state::conflict_generation_accepted(tx, repository_id, record.generation)?)
}

// Only verifies the immutable reservation token. Source sealing and the STOP
// adapter independently apply the complete A0 ownership predicate afterward.
fn owned_record(
    service: &RepositoryService,
    tx: &Transaction<'_>,
    repository_id: i64,
    owner: &RemoteReservation,
) -> Result<state::StoredRemoteOperation, RepositoryError> {
    if !Arc::ptr_eq(&service.remote_reservation_scope, &owner.scope) {
        return Err(state::recovery_required());
    }
    let record = state::read_operation(tx, repository_id, owner.operation_id)?
        .ok_or_else(state::recovery_required)?;
    if repository_id != owner.repository_id
        || record.generation != owner.generation
        || !current_or_carried(tx, repository_id, &record)?
        || record.owner_epoch != owner.epoch
        || !active(record.phase)
    {
        return Err(state::recovery_required());
    }
    Ok(record)
}

/// A configuration fence can end this executor before its next safe point.
/// Read its terminal evidence only if scope, repository, ID and epoch still
/// identify this executor; a restarted owner is never adopted as its result.
pub(super) fn fenced_poll_record(
    service: &RepositoryService,
    tx: &Transaction<'_>,
    id: i64,
    owner: &RemoteReservation,
) -> Result<state::StoredRemoteOperation, RepositoryError> {
    let record =
        state::read_operation(tx, id, owner.operation_id)?.ok_or_else(state::recovery_required)?;
    if !Arc::ptr_eq(&service.remote_reservation_scope, &owner.scope)
        || id != owner.repository_id
        || record.generation != owner.generation
        || record.owner_epoch != owner.epoch
        || record.poll_kind != Some(state::PollKind::Update)
        || record.phase != RemoteOperationPhase::Interrupted
    {
        return Err(state::recovery_required());
    }
    Ok(record)
}

fn publication_intent(
    tx: &Transaction<'_>,
    record: &state::StoredRemoteOperation,
) -> Result<PublicationIntent, RepositoryError> {
    Ok(match state::latest_publication_attempt(tx, record)? {
        Some(attempt) => match (attempt.phase, attempt.candidate_oid) {
            (state::PublicationPhase::Open, None) => PublicationIntent::Open,
            (state::PublicationPhase::Verified, Some(candidate)) => {
                PublicationIntent::Verified(candidate)
            }
            (
                state::PublicationPhase::Prepared | state::PublicationPhase::Returned,
                Some(candidate),
            ) => PublicationIntent::Attempt(candidate),
            _ => return Err(state::recovery_required()),
        },
        None => record
            .sync_evidence
            .push_oid
            .map_or(PublicationIntent::None, PublicationIntent::Legacy),
    })
}

/// C1, C9: from `closing` until retirement a ticket context may hold its
/// closure checkpoint, which a synchronization of that context would push to
/// the remote context branch. Such a reservation or restart is `Busy`: but for
/// the publication child of the branch record that holds the context, which
/// is the one synchronization that publishes the closure the record wrote.
/// `execution` is the validated attempt of a lifecycle child, when this is
/// one; `operation_id` is the synchronization asked for. The record's own
/// publication child is also the one `operation_id` names when `conflict
/// resolve` continues it, which carries no attempt (R-5, R-17): exactly the
/// record's `primary_sync_id`, and no other synchronization.
fn closure_holds_context(
    tx: &Transaction<'_>,
    id: i64,
    target: &RemoteOperationTarget,
    execution: Option<&crate::repository::promotion::record::ChildExecution>,
    operation_id: OperationId,
) -> Result<bool, RepositoryError> {
    use crate::repository::promotion::lifecycle::{LifecycleKind, RecordPath};
    match target.item() {
        Some((crate::repository::AuthoringKind::Ticket, item))
            if target.action() == RemoteOperationAction::SynchronizeContext =>
        {
            Ok(
                match crate::repository::closure::record::written_closure_holder(tx, id, item)? {
                    None => false,
                    Some((holder, RecordPath::Branch)) => {
                        !(execution.is_some_and(|execution| {
                            execution.is_publication_of(LifecycleKind::TicketClosure, holder)
                        }) || crate::repository::closure::record::is_publication_child(
                            tx,
                            id,
                            holder,
                            operation_id,
                        )?)
                    }
                    Some((_, RecordPath::Direct | RecordPath::Cleanup)) => true,
                },
            )
        }
        _ => Ok(false),
    }
}
fn is_sync(target: &RemoteOperationTarget) -> bool {
    matches!(
        target.action(),
        RemoteOperationAction::SynchronizePrimary | RemoteOperationAction::SynchronizeContext
    )
}
fn phase_name(phase: RemoteOperationPhase) -> &'static str {
    match phase {
        RemoteOperationPhase::Reserved => "reserved",
        RemoteOperationPhase::Advertising => "advertising",
        RemoteOperationPhase::Persisting => "persisting",
        RemoteOperationPhase::Completed => "completed",
        RemoteOperationPhase::Interrupted => "interrupted",
        RemoteOperationPhase::Cancelled => "cancelled",
        RemoteOperationPhase::Failed => "failed",
        RemoteOperationPhase::FetchPrepared => "fetch_prepared",
        RemoteOperationPhase::FetchObserved => "fetch_observed",
        RemoteOperationPhase::LocalPrepared => "local_prepared",
        RemoteOperationPhase::LocalFastForwarded => "local_fast_forwarded",
        RemoteOperationPhase::PushPrepared => "push_prepared",
        RemoteOperationPhase::PushReturned => "push_returned",
        RemoteOperationPhase::PushVerified => "push_verified",
        RemoteOperationPhase::Reconciling => "reconciling",
    }
}
fn validate_sync_point(
    record: &state::StoredRemoteOperation,
    point: RemoteOperationSafePoint,
) -> Result<(), RepositoryError> {
    use RemoteOperationSafePoint as P;
    use state::SynchronizationCheckpoint as C;
    let valid = match point {
        P::BeforeFetch => matches!(
            record.phase,
            RemoteOperationPhase::FetchPrepared | RemoteOperationPhase::Reconciling
        ),
        P::AfterFetch => record.completed_step == Some(P::AfterFetch),
        P::BeforeLocalUpdate => {
            !record.reconciliation_required && record.sync_checkpoint == Some(C::LocalPrepared)
        }
        P::AfterLocalUpdate => {
            !record.reconciliation_required && record.sync_checkpoint == Some(C::LocalFastForwarded)
        }
        P::BeforePush => {
            !record.reconciliation_required && record.sync_checkpoint == Some(C::PushPrepared)
        }
        P::AfterPushReturn => {
            !record.reconciliation_required && record.sync_checkpoint == Some(C::PushReturned)
        }
        P::AfterPushVerification => {
            !record.reconciliation_required && record.sync_checkpoint == Some(C::PushVerified)
        }
        P::BeforeDiscovery => false, // classified outcomes release the remote reservation for index-only replay
        // Cycle 04 exposed this boundary for manual targets before action
        // checkpoints existed. Retain it, but never infer a retry-safe effect.
        P::BeforeLocalMutation => record.sync_checkpoint.is_none(),
        _ => false,
    };
    if valid {
        Ok(())
    } else {
        Err(state::recovery_required())
    }
}

fn point_name(point: RemoteOperationSafePoint) -> &'static str {
    match point {
        RemoteOperationSafePoint::BeforeTransport => "before_transport",
        RemoteOperationSafePoint::AfterAdvertisement => "after_advertisement",
        RemoteOperationSafePoint::BetweenObservations => "between_observations",
        RemoteOperationSafePoint::BeforeBatchCommit => "before_batch_commit",
        RemoteOperationSafePoint::AfterBatchCommit => "after_batch_commit",
        RemoteOperationSafePoint::BeforeLocalMutation => "before_local_mutation",
        RemoteOperationSafePoint::BeforeFetch => "before_fetch",
        RemoteOperationSafePoint::AfterFetch => "after_fetch",
        RemoteOperationSafePoint::BeforeLocalUpdate => "before_local_update",
        RemoteOperationSafePoint::AfterLocalUpdate => "after_local_update",
        RemoteOperationSafePoint::BeforePush => "before_push",
        RemoteOperationSafePoint::AfterPushReturn => "after_push_return",
        RemoteOperationSafePoint::AfterPushVerification => "after_push_verification",
        RemoteOperationSafePoint::BeforeDiscovery => "before_discovery",
    }
}

fn point_order(point: RemoteOperationSafePoint) -> u8 {
    match point {
        RemoteOperationSafePoint::BeforeTransport => 0,
        RemoteOperationSafePoint::AfterAdvertisement => 1,
        RemoteOperationSafePoint::BetweenObservations => 2,
        RemoteOperationSafePoint::BeforeBatchCommit => 3,
        RemoteOperationSafePoint::AfterBatchCommit => 4,
        RemoteOperationSafePoint::BeforeLocalMutation => 5,
        RemoteOperationSafePoint::BeforeFetch => 0,
        RemoteOperationSafePoint::AfterFetch => 1,
        RemoteOperationSafePoint::BeforeLocalUpdate => 2,
        RemoteOperationSafePoint::AfterLocalUpdate => 3,
        RemoteOperationSafePoint::BeforePush => 4,
        RemoteOperationSafePoint::AfterPushReturn => 5,
        RemoteOperationSafePoint::AfterPushVerification => 6,
        RemoteOperationSafePoint::BeforeDiscovery => 7,
    }
}

/// Whether the operation's newest recorded pass holds an installed conflict or
/// an owned resolution that only this same operation can finish.
fn pending_recovery_stage(
    tx: &Transaction<'_>,
    record: &state::StoredRemoteOperation,
) -> Result<bool, RepositoryError> {
    let window = state::latest_integration_window(tx, record)?;
    for ordinal in 0..=1 {
        let Some(step) = state::integration_step_in_window(tx, record.id, window.number, ordinal)?
        else {
            continue;
        };
        if matches!(
            step.phase,
            state::IntegrationStepPhase::ConflictPending
                | state::IntegrationStepPhase::ResolutionPrepared
                | state::IntegrationStepPhase::CommitPrepared
        ) {
            return Ok(true);
        }
        // An applied resolution still owns cleanup until its existing artifact
        // and ref-release evidence is complete. Ordinary applied clean merges
        // have no attempt, and released resolutions retain terminal cancellation.
        if step.phase == state::IntegrationStepPhase::Applied
            && state::integration_has_resolution_attempt(tx, record, &step)?
            && !state::integration_resolution_released(tx, record, &step)?
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Ownership-first parent probe. A clean candidate still belongs to the child
/// until it releases/reconciles its integration; outer errors cannot erase it.
pub(in super::super) fn retains_promotion_child(
    db: &rusqlite::Connection,
    record: &state::StoredRemoteOperation,
) -> Result<bool, RepositoryError> {
    let window = state::latest_integration_window(db, record)?;
    for ordinal in 0..=1 {
        if let Some(step) =
            state::integration_step_in_window(db, record.id, window.number, ordinal)?
            && step.phase != state::IntegrationStepPhase::GivenUp
            && (step.phase != state::IntegrationStepPhase::Applied
                || state::integration_has_resolution_attempt(db, record, &step)?
                    && !state::integration_resolution_released(db, record, &step)?)
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// A user's completed canonical resolution has released its local artifacts,
/// but publication still belongs to that bound synchronization. This is distinct
/// from retained (unfinished) ownership and from a no-local-work transient failure.
pub(in super::super) fn promotion_child_has_resolution(
    db: &rusqlite::Connection,
    record: &state::StoredRemoteOperation,
) -> Result<bool, RepositoryError> {
    let window = state::latest_integration_window(db, record)?;
    for ordinal in 0..=1 {
        if let Some(step) =
            state::integration_step_in_window(db, record.id, window.number, ordinal)?
            && state::integration_has_resolution_attempt(db, record, &step)?
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The local moves the context child's operation `record` made, in the
/// order it made them. First its envelope's fast-forward: from the head it
/// began at (`expected_oid`) to `local_oid`, counted only when `local_oid`
/// is a tip it fetched (`tracking_oid` or `primary_tracking_oid`), which a
/// clean plan's fast-forward always ends at. A merge is never such a tip,
/// though `checkpoint_synchronization_merge_applied` records it as
/// `local_oid` at `local_fast_forwarded`. It is counted from `local_prepared`
/// on: a process lost between `fast_forward` and `local_fast_forwarded`
/// leaves `local_prepared` with the move made, and the only head the pair can
/// add is the tip the child planned. Then each integration step it applied (a
/// fast-forward, a merge, a resolution through the conflict verbs), from the
/// head before it to the head it left. For a parent that tells its child's own
/// moves from a commit the child did not make (Cycle 04 RR1, RR4).
pub(in super::super) fn promotion_child_moves(
    db: &rusqlite::Connection,
    record: &state::StoredRemoteOperation,
) -> Result<Vec<(git2::Oid, git2::Oid)>, RepositoryError> {
    use state::SynchronizationCheckpoint as C;
    let evidence = &record.sync_evidence;
    let mut moves = Vec::new();
    if let (Some(from), Some(to)) = (evidence.expected_oid, evidence.local_oid)
        && from != to
        && (Some(to) == evidence.tracking_oid || Some(to) == evidence.primary_tracking_oid)
        && matches!(
            record.sync_checkpoint,
            Some(
                C::LocalPrepared
                    | C::LocalFastForwarded
                    | C::PushPrepared
                    | C::PushReturned
                    | C::PushVerified
            )
        )
    {
        moves.push((from, to));
    }
    let mut steps = db
        .prepare("SELECT local_oid,result_oid FROM remote_integration_steps WHERE operation_record_id=?1 AND phase='applied' ORDER BY window_number,ordinal")
        .map_err(|_| state::recovery_required())?;
    let rows = steps
        .query_map([record.id], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?))
        })
        .map_err(|_| state::recovery_required())?;
    for row in rows {
        let (from, to) = row.map_err(|_| state::recovery_required())?;
        // An applied step always has its result (`state.rs`, the table's CHECK).
        let to = to.ok_or_else(state::recovery_required)?;
        moves.push((
            git2::Oid::from_str(&from).map_err(|_| state::recovery_required())?,
            git2::Oid::from_str(&to).map_err(|_| state::recovery_required())?,
        ));
    }
    Ok(moves)
}

/// The commit a context child's operation `record` is about to push at its
/// `BeforePush` safe point: its push intent (`push_oid` at `push_prepared`),
/// when it has no publication attempt; `None` otherwise.
pub(in super::super) fn promotion_child_push_candidate(
    db: &rusqlite::Connection,
    record: &state::StoredRemoteOperation,
) -> Result<Option<git2::Oid>, RepositoryError> {
    Ok(
        if state::latest_publication_attempt(db, record)?.is_none()
            && record.sync_checkpoint == Some(state::SynchronizationCheckpoint::PushPrepared)
        {
            record.sync_evidence.push_oid
        } else {
            None
        },
    )
}

/// Whether the context child's operation `record` ended before its push: its
/// cancellation was acknowledged at `BeforePush` (phase `cancelled`,
/// `completed_step` `before_push`), with its intent at `push_prepared`, no
/// publication attempt and no authority. `push_exact` comes only after that
/// safe point lets the call go on, so nothing of the intent is on the remote.
/// When the outcome is still `cancelled`, the intent is recorded answered, as
/// a refused or an abandoned push is (`record_refused_push`). Then no later
/// synchronization of the context counts it unanswered (`push_absence`).
pub(in super::super) fn settle_unsent_promotion_push(
    tx: &Transaction<'_>,
    record: &state::StoredRemoteOperation,
) -> Result<bool, RepositoryError> {
    let settled = record.phase == RemoteOperationPhase::Cancelled
        && record.completed_step == Some(RemoteOperationSafePoint::BeforePush)
        && record.sync_checkpoint == Some(state::SynchronizationCheckpoint::PushPrepared)
        && record.sync_evidence.push_oid.is_some()
        && record.authority.is_none()
        && state::latest_publication_attempt(tx, record)?.is_none()
        && matches!(
            record.outcome,
            Some(RemoteOutcomeCategory::Cancelled | RemoteOutcomeCategory::ProtocolRejected)
        );
    if settled && record.outcome == Some(RemoteOutcomeCategory::Cancelled) {
        record_refused_push(tx, record.id)?;
    }
    Ok(settled)
}

fn acknowledge(
    tx: &Transaction<'_>,
    record: &state::StoredRemoteOperation,
    point: RemoteOperationSafePoint,
) -> Result<RemoteSafePointOutcome, RepositoryError> {
    if matches!(
        record.target.action(),
        RemoteOperationAction::Promote | RemoteOperationAction::Close
    ) && (record.cancel_requested || record.yield_requested)
    {
        // After F6 a promotion or closure slot excludes polls until
        // completion or explicit supersession. A recoverable stop must not
        // release it or write poll bookkeeping; the parent records the
        // cancellation between whole steps.
        tx.execute("UPDATE remote_operation_records SET phase='reserved',outcome=NULL,completed_step=?2,cancel_requested=0,yield_requested=0,updated_at=max(updated_at,?3) WHERE id=?1",params![record.id,point_name(point),now()]).map_err(|_|state::recovery_required())?;
        return Ok(if record.cancel_requested {
            RemoteSafePointOutcome::Cancelled
        } else {
            RemoteSafePointOutcome::Interrupted
        });
    }
    // A pending conflict or owned resolution is the recoverable transition a
    // cancellation must preserve: stop this owner without ending the
    // operation, so restart, reacquisition and external repair stay possible.
    if record.cancel_requested && is_sync(&record.target) && pending_recovery_stage(tx, record)? {
        tx.execute(
            "UPDATE remote_operation_records SET phase='interrupted',outcome=NULL,cancel_requested=0,updated_at=max(updated_at,?2) WHERE id=?1",
            params![record.id, now()],
        )
        .map_err(|_| state::recovery_required())?;
        return Ok(RemoteSafePointOutcome::Cancelled);
    }
    let (phase, outcome, result) = if record.cancel_requested {
        (
            "cancelled",
            Some("cancelled"),
            RemoteSafePointOutcome::Cancelled,
        )
    } else if record.yield_requested {
        ("interrupted", None, RemoteSafePointOutcome::Interrupted)
    } else {
        (
            match point {
                RemoteOperationSafePoint::BeforeTransport
                | RemoteOperationSafePoint::AfterAdvertisement => "advertising",
                RemoteOperationSafePoint::BeforeLocalMutation
                | RemoteOperationSafePoint::BeforeDiscovery
                    if record.poll_kind == Some(state::PollKind::Update) =>
                {
                    "local_prepared"
                }
                _ => "persisting",
            },
            None,
            RemoteSafePointOutcome::Continue,
        )
    };
    let phase = if result == RemoteSafePointOutcome::Continue && is_sync(&record.target) {
        phase_name(record.phase)
    } else {
        phase
    };
    tx.execute("UPDATE remote_operation_records SET phase=?2,completed_step=?3,outcome=?4,updated_at=max(updated_at,?5) WHERE id=?1",
        params![record.id,phase,point_name(point),outcome,now()]).map_err(|_| state::recovery_required())?;
    if result == RemoteSafePointOutcome::Cancelled && !is_sync(&record.target) {
        tx.execute("UPDATE remote_polling_state SET latest_outcome='cancelled' WHERE repository_id=(SELECT repository_id FROM remote_operation_records WHERE id=?1)",
            [record.id]).map_err(|_| state::recovery_required())?;
        let id = tx
            .query_row(
                "SELECT repository_id FROM remote_operation_records WHERE id=?1",
                [record.id],
                |row| row.get(0),
            )
            .map_err(|_| state::recovery_required())?;
        state::record_poll_attempt(
            tx,
            id,
            time::OffsetDateTime::from_unix_timestamp(now())
                .map_err(|_| state::recovery_required())?,
            None,
        )?;
    }
    if result != RemoteSafePointOutcome::Continue
        && record.poll_kind == Some(state::PollKind::Update)
    {
        let id = tx
            .query_row(
                "SELECT repository_id FROM remote_operation_records WHERE id=?1",
                [record.id],
                |r| r.get(0),
            )
            .map_err(|_| state::recovery_required())?;
        state::record_poll_completion(tx, id, record.operation_id, now())?;
    }
    if result != RemoteSafePointOutcome::Continue {
        crate::repository::context_retirement::source::close_stopped(tx, record)?;
    }
    Ok(result)
}

/// Records a cancellation asked of the operation `record_id`, as `request
/// cancel` records one: the operation's next safe point, or a restart, or
/// an abandon, acknowledges it.
fn request_cancel(tx: &Transaction<'_>, record_id: i64) -> Result<(), RepositoryError> {
    tx.execute(
        "UPDATE remote_operation_records SET cancel_requested=1,updated_at=max(updated_at,?2) WHERE id=?1",
        params![record_id, now()],
    )
    .map_err(|_| state::recovery_required())?;
    Ok(())
}

/// Records, on the operation `record_id` that has just ended `cancelled`,
/// that the push it intended was answered as refused: its outcome is
/// `protocol_rejected`, the category a poll records a refused push under.
/// The intent itself is immutable history and is kept; the outcome is what
/// tells `push_absence` that it was answered. The remote's own refusal is
/// recorded so (`acknowledge_refused_push`), and so is a person's, by a
/// confirmed `operation abandon` (`close_abandoned`).
fn record_refused_push(tx: &Transaction<'_>, record_id: i64) -> Result<(), RepositoryError> {
    tx.execute(
        "UPDATE remote_operation_records SET outcome=?2 WHERE id=?1 AND phase='cancelled'",
        params![
            record_id,
            state::outcome_name(RemoteOutcomeCategory::ProtocolRejected)
        ],
    )
    .map_err(|_| state::recovery_required())?;
    Ok(())
}

/// What the remote journal holds of the push a synchronization intended,
/// for the preview of its abandon. Nothing is fetched: what the remote holds
/// is what the row last saw of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) struct AbandonEvidence {
    /// The commit the operation set out to push: its newest publication
    /// attempt's candidate, else its push intent. `None` for an operation
    /// that recorded no push.
    pub(in super::super) push_oid: Option<git2::Oid>,
    /// What the row last saw at the ref it publishes to: `Some(None)` for a
    /// ref it saw absent, `None` for an operation that recorded no look, or
    /// whose push returned after its newest look; see `last_look`. It is
    /// the push endpoint's advertisement, the newest look, for an operation
    /// that recorded a push (the newest attempt's when it is past `open`,
    /// else the one the push intent was written with, which a reconcile
    /// refreshes); else what its fetch recorded of the ref.
    pub(in super::super) observed: Option<Option<git2::Oid>>,
    /// Whether that push is one nothing answered, as `push_absence` counts
    /// one: an intent at `push_prepared` or `push_returned` that no
    /// publication proved. A confirmed abandon records it refused.
    pub(in super::super) unanswered: bool,
    /// Whether the push returned after the row's newest look; see
    /// `push_returned`. `observed` is then `None`.
    pub(in super::super) push_returned: bool,
}

/// Whether `operation abandon` may close the remote operation `record`,
/// which has not ended: a synchronization of the primary branch or of a
/// context, with no authority recorded and no index hand-off owed. Not one
/// with a row of the local journal under its ID, nor one a promotion, a
/// closure, a retirement or a local synchronization is bound to: each of
/// those has its own way on, and its own way out. Not one that holds
/// integration or resolution work of its own, a merge applied or a
/// conflict left for the conflict verbs: that work is the operation's own
/// to finish or to give up through them.
pub(in super::super) fn abandonable(
    db: &rusqlite::Connection,
    record: &state::StoredRemoteOperation,
) -> Result<bool, RepositoryError> {
    let sqlite = |_| state::recovery_required();
    let operation = record.operation_id.to_string();
    if !is_sync(&record.target) || record.authority.is_some() || record.index_pending {
        return Ok(false);
    }
    let local: bool = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM operation_records WHERE operation_ulid=?1)",
            [&operation],
            |row| row.get(0),
        )
        .map_err(sqlite)?;
    if local {
        return Ok(false);
    }
    for table in ["document_promotions", "ticket_closures"] {
        if crate::repository::recovery::has_table(db, table).map_err(|_| state::recovery_required())?
            && db
                .query_row(
                    &format!("SELECT EXISTS(SELECT 1 FROM {table} WHERE operation_id=?1 OR context_sync_id=?1 OR primary_sync_id=?1)"),
                    [&operation],
                    |row| row.get::<_, bool>(0),
                )
                .map_err(sqlite)?
        {
            return Ok(false);
        }
    }
    if crate::repository::local_sync::record::require_foreign_id_available(db, record.operation_id)
        .is_err()
    {
        return Ok(false);
    }
    Ok(!retains_promotion_child(db, record)?)
}

/// What the newest publication attempt of a synchronization recorded of the
/// push endpoint, for `last_look`.
#[derive(Clone, Copy, Debug)]
struct LookedAt {
    phase: state::PublicationPhase,
    advertised_oid: Option<git2::Oid>,
}

/// What a synchronization's row last saw at the ref it publishes to: see
/// `AbandonEvidence::observed`. `attempt` is its newest publication
/// attempt, `checkpoint` and `evidence` its legacy envelope.
///
/// Once an attempt is past `open`, its advertisement is the newest look,
/// and a ref absent there was absent, whatever an earlier look, the legacy
/// intent's or the one the attempt was opened with, saw. A push that returned, an attempt's or the legacy
/// intent's, was taken by the remote after the newest look, which then says
/// nothing of what the remote holds: nothing is said.
fn last_look(
    attempt: Option<LookedAt>,
    checkpoint: Option<state::SynchronizationCheckpoint>,
    evidence: &state::SynchronizationEvidence,
) -> Option<Option<git2::Oid>> {
    use state::{PublicationPhase as A, SynchronizationCheckpoint as C};
    if push_returned(attempt, checkpoint, evidence) {
        return None;
    }
    let pushed = evidence.push_oid.is_some()
        && matches!(
            checkpoint,
            Some(C::PushPrepared | C::PushReturned | C::PushVerified)
        );
    match attempt {
        Some(LookedAt {
            phase: A::Prepared | A::Verified,
            advertised_oid,
        }) => Some(advertised_oid),
        _ if pushed => Some(evidence.push_advertised_oid),
        _ if checkpoint.is_some_and(|checkpoint| checkpoint != C::FetchPrepared) => {
            Some(evidence.tracking_oid)
        }
        _ => None,
    }
}

/// Whether the push a synchronization recorded returned after its newest
/// look at the push endpoint: its newest publication attempt returned, or,
/// with none past `open`, its legacy intent is at `push_returned`. The
/// remote took that push then; whatever the row saw before says nothing of
/// what it holds now. A cancellation acknowledged as the push returned
/// leaves the step before the push the last recorded, so this is what says
/// the push went out.
fn push_returned(
    attempt: Option<LookedAt>,
    checkpoint: Option<state::SynchronizationCheckpoint>,
    evidence: &state::SynchronizationEvidence,
) -> bool {
    use state::{PublicationPhase as A, SynchronizationCheckpoint as C};
    match attempt {
        Some(LookedAt {
            phase: A::Returned, ..
        }) => true,
        Some(LookedAt {
            phase: A::Prepared | A::Verified,
            ..
        }) => false,
        _ => evidence.push_oid.is_some() && checkpoint == Some(C::PushReturned),
    }
}

/// What a preview of the abandon of `record` names of its push; see
/// `AbandonEvidence`.
pub(in super::super) fn abandon_evidence(
    db: &rusqlite::Connection,
    record: &state::StoredRemoteOperation,
) -> Result<AbandonEvidence, RepositoryError> {
    use state::SynchronizationCheckpoint as C;
    let evidence = &record.sync_evidence;
    let attempt = state::latest_publication_attempt(db, record)?;
    let push_oid = attempt
        .as_ref()
        .and_then(|attempt| attempt.candidate_oid)
        .or(evidence.push_oid);
    let looked = attempt.as_ref().map(|attempt| LookedAt {
        phase: attempt.phase,
        advertised_oid: attempt.advertised_oid,
    });
    let observed = last_look(looked, record.sync_checkpoint, evidence);
    let returned = push_returned(looked, record.sync_checkpoint, evidence);
    let proven = record.authority.is_some()
        || attempt
            .as_ref()
            .is_some_and(|attempt| attempt.phase == state::PublicationPhase::Verified)
        || record.sync_checkpoint == Some(C::PushVerified)
            && evidence.push_oid.is_some()
            && evidence.push_advertised_oid == evidence.push_oid;
    let unanswered = !proven
        && evidence.push_oid.is_some()
        && matches!(
            record.sync_checkpoint,
            Some(C::PushPrepared | C::PushReturned)
        );
    Ok(AbandonEvidence {
        push_oid,
        observed,
        unanswered,
        push_returned: returned,
    })
}

/// Closes the remote operation `record` of the registration
/// `repository_id`, which `abandonable` allows, in the caller's
/// transaction: as a cancellation ends it, `cancelled`, its cancellation
/// asked and acknowledged at the last step it recorded (one already
/// cancelled stays so). A push it intended
/// that nothing answered is recorded refused (`record_refused_push`), so a
/// later synchronization of the context no longer counts it as unanswered.
/// The reconciliation a restart recorded as owed is let go: what the
/// operation left in Git stays where it is, for its user, as an abandon of
/// a local operation leaves its files. The row's attribution and owner
/// epoch are kept, and so are its evidence and every publication attempt:
/// they are history. Returns whether a push was recorded refused.
pub(in super::super) fn close_abandoned(
    tx: &Transaction<'_>,
    repository_id: i64,
    record: &state::StoredRemoteOperation,
) -> Result<bool, RepositoryError> {
    let unanswered = abandon_evidence(tx, record)?.unanswered;
    // One a cancellation already ended owes only its reconciliation.
    if record.phase != RemoteOperationPhase::Cancelled {
        request_cancel(tx, record.id)?;
        let current = state::read_operation(tx, repository_id, record.operation_id)?
            .ok_or_else(state::recovery_required)?;
        let decision = acknowledge(
            tx,
            &current,
            current
                .completed_step
                .unwrap_or(RemoteOperationSafePoint::BeforeFetch),
        )?;
        if decision != RemoteSafePointOutcome::Cancelled {
            return Err(state::recovery_required());
        }
    }
    if unanswered {
        record_refused_push(tx, record.id)?;
    }
    tx.execute(
        "UPDATE remote_operation_records SET reconciliation_required=0 WHERE id=?1 AND phase='cancelled'",
        [record.id],
    )
    .map_err(|_| state::recovery_required())?;
    // The row reads as the store keeps it: an abandon leaves none that its
    // next reader would refuse.
    state::read_operation(tx, repository_id, record.operation_id)?
        .filter(|closed| closed.phase == RemoteOperationPhase::Cancelled)
        .ok_or_else(state::recovery_required)?;
    Ok(unanswered)
}

/// Read-only, bounded progress probe. Never migrates, takes a lease or writes.
pub(super) fn poll_progress(
    service: &RepositoryService,
    owner: &RemoteReservation,
) -> Result<RemoteSafePointOutcome, RepositoryError> {
    if !Arc::ptr_eq(&service.remote_reservation_scope, &owner.scope) {
        return Err(state::recovery_required());
    }
    let db = rusqlite::Connection::open_with_flags(
        &service.registry_path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|_| state::recovery_required())?;
    db.busy_timeout(std::time::Duration::from_millis(250))
        .map_err(|_| state::recovery_required())?;
    let (yielded,cancelled,generation,epoch,phase,policy_generation):(bool,bool,i64,i64,String,i64)=db.query_row("SELECT o.yield_requested,o.cancel_requested,o.configuration_generation,o.owner_epoch,o.phase,p.configuration_generation FROM remote_operation_records o JOIN remote_polling_state p ON p.repository_id=o.repository_id WHERE o.repository_id=?1 AND o.operation_ulid=?2",params![owner.repository_id,owner.operation_id.to_string()],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?))).map_err(|_|state::recovery_required())?;
    Ok(
        if generation != owner.generation
            || policy_generation != owner.generation
            || epoch != owner.epoch
            || !matches!(
                phase.as_str(),
                "reserved" | "advertising" | "persisting" | "local_prepared"
            )
        {
            RemoteSafePointOutcome::Interrupted
        } else if cancelled {
            RemoteSafePointOutcome::Cancelled
        } else if yielded {
            RemoteSafePointOutcome::Interrupted
        } else {
            RemoteSafePointOutcome::Continue
        },
    )
}

/// The only observation publication path for a reservation. Ownership, requests,
/// complete-batch writes and the durable post-commit checkpoint commit together.
pub(in super::super) fn commit_observation_batch(
    service: &RepositoryService,
    root: &Path,
    owner: &RemoteReservation,
    plan: &super::RemoteRefPlan,
    observations: &[super::RemoteRefObservation],
    observed_at: i64,
) -> Result<RemoteSafePointOutcome, RepositoryError> {
    commit_observation_batch_with(
        service,
        root,
        owner,
        plan,
        observations,
        observed_at,
        |_, _| Ok(()),
    )
}

/// Full poll supplies metadata writes in the same ownership-checked transaction.
/// Existing observation/synchronization callers use the no-op wrapper above.
#[allow(clippy::too_many_arguments)]
pub(super) fn commit_observation_batch_with(
    service: &RepositoryService,
    root: &Path,
    owner: &RemoteReservation,
    plan: &super::RemoteRefPlan,
    observations: &[super::RemoteRefObservation],
    observed_at: i64,
    write: impl FnOnce(&Transaction<'_>, i64) -> Result<(), RepositoryError>,
) -> Result<RemoteSafePointOutcome, RepositoryError> {
    commit_observation_batch_with_capture(
        service,
        root,
        owner,
        plan,
        observations,
        observed_at,
        write,
        |_, _, decision| Ok(decision),
    )
}

/// Capture an original executor's result before a terminal transition releases
/// the reservation. Existing callers keep the identity capture above.
#[allow(clippy::too_many_arguments)]
pub(super) fn commit_observation_batch_with_capture<T>(
    service: &RepositoryService,
    root: &Path,
    owner: &RemoteReservation,
    plan: &super::RemoteRefPlan,
    observations: &[super::RemoteRefObservation],
    observed_at: i64,
    write: impl FnOnce(&Transaction<'_>, i64) -> Result<(), RepositoryError>,
    capture: impl FnOnce(&Transaction<'_>, i64, RemoteSafePointOutcome) -> Result<T, RepositoryError>,
) -> Result<T, RepositoryError> {
    state::with_transaction(service, root, |tx, id| {
        let record = owned_for_acknowledgement(service, tx, id, owner)?;
        let synchronization = is_sync(&record.target);
        if synchronization {
            if record.authority.is_some()
                || !(record.phase == RemoteOperationPhase::FetchPrepared
                    || record.phase == RemoteOperationPhase::Reconciling)
                || record.completed_step != Some(RemoteOperationSafePoint::BeforeFetch)
            {
                return Err(state::recovery_required());
            }
        } else if record.target.action() != RemoteOperationAction::Poll
            || record.completed_step != Some(RemoteOperationSafePoint::BeforeBatchCommit)
        {
            return Err(state::recovery_required());
        }
        let decision = acknowledge(
            tx,
            &record,
            if synchronization {
                RemoteOperationSafePoint::BeforeFetch
            } else {
                RemoteOperationSafePoint::BeforeBatchCommit
            },
        )?;
        if decision != RemoteSafePointOutcome::Continue {
            return capture(tx, id, decision);
        }
        let batch = if synchronization || record.poll_kind == Some(state::PollKind::Update) {
            state::persist_complete_advertisement(
                tx,
                id,
                plan,
                state::generation(tx, id)?,
                observations,
                observed_at,
            )?
        } else {
            state::complete_batch(
                tx,
                id,
                plan,
                state::generation(tx, id)?,
                observations,
                observed_at,
            )?
        };
        if let Some(execution) = &owner.retirement {
            execution.capture_advertisement(service, tx, id, &record, batch)?;
        }
        if let Some(source) = &owner.original_source {
            source.capture(service, tx, id, &record, batch)?;
        }
        write(tx, id)?;
        let decision = if synchronization {
            // Fresh Fetch evidence cannot erase an unresolved local/push checkpoint.
            tx.execute("UPDATE remote_operation_records SET phase=CASE WHEN reconciliation_required=1 THEN 'reconciling' ELSE 'fetch_observed' END,sync_checkpoint=CASE WHEN reconciliation_required=1 THEN sync_checkpoint ELSE 'fetch_observed' END WHERE id=?1",[record.id]).map_err(|_| state::recovery_required())?;
            let current = state::read_operation(tx, id, owner.operation_id)?
                .ok_or_else(state::recovery_required)?;
            acknowledge(tx, &current, RemoteOperationSafePoint::AfterFetch)
        } else {
            acknowledge(tx, &record, RemoteOperationSafePoint::AfterBatchCommit)
        }?;
        capture(tx, id, decision)
    })
}

fn finish(
    tx: &Transaction<'_>,
    id: i64,
    record: &state::StoredRemoteOperation,
    category: RemoteOutcomeCategory,
) -> Result<(), RepositoryError> {
    finish_at(
        tx,
        id,
        record,
        category,
        time::OffsetDateTime::from_unix_timestamp(now()).map_err(|_| state::recovery_required())?,
    )
}
fn finish_at(
    tx: &Transaction<'_>,
    id: i64,
    record: &state::StoredRemoteOperation,
    category: RemoteOutcomeCategory,
    completed_at: time::OffsetDateTime,
) -> Result<(), RepositoryError> {
    let phase = match category {
        RemoteOutcomeCategory::Completed => "completed",
        RemoteOutcomeCategory::Cancelled => "cancelled",
        _ => "failed",
    };
    // Persist future automatic retry policy, without scheduling or delaying this
    // call. Attention states and explicit failures retain the existing policy.
    if !is_sync(&record.target) {
        let snapshot = state::read_snapshot(tx, id)?;
        let policy = snapshot.polling();
        let previous = policy.automatic_backoff();
        let next = super::poll::next_eligible(
            category,
            if record.priority == RemoteOperationPriority::Poll {
                super::RemotePollInvocation::Automatic
            } else {
                super::RemotePollInvocation::Explicit
            },
            completed_at,
            policy,
        );
        let delay = match category {
            RemoteOutcomeCategory::Completed => None,
            RemoteOutcomeCategory::TransportUnavailable
            | RemoteOutcomeCategory::ProtocolRejected
                if record.priority == RemoteOperationPriority::Poll =>
            {
                Some(previous.map_or(60, |delay| delay.as_secs().saturating_mul(2).min(900)))
            }
            _ => previous.map(|delay| delay.as_secs()),
        };
        let backoff = delay
            .map(super::AutomaticBackoff::from_seconds)
            .transpose()
            .map_err(|_| state::recovery_required())?;
        state::record_outcome(tx, id, category, backoff)?;
        state::record_poll_attempt(tx, id, completed_at, next)?;
    }
    tx.execute("UPDATE remote_operation_records SET phase=?2,outcome=?3,updated_at=max(updated_at,?4) WHERE id=?1",
        params![record.id,phase,state::outcome_name(category),completed_at.unix_timestamp()]).map_err(|_| state::recovery_required())?;
    if record.poll_kind == Some(state::PollKind::Update) {
        state::record_poll_completion(tx, id, record.operation_id, completed_at.unix_timestamp())?;
    }
    Ok(())
}

/// SQL-only finalization. Retirement and parent completion belong to this same
/// caller-owned transaction; promotion never updates automatic poll policy.
///
/// The parent's own reservation ends with its record's end, which the
/// parent's table says: a promotion is complete, and its context retired at
/// its merged context; a direct closure is complete and its ticket context
/// retired at the adopted synchronization, else its checkpoint, else its
/// synchronized context, the reservation `completed`; a new branch's
/// retirement (the record at `retired`, its old context retired at its
/// `retired_oid`) ends it `completed` as well, and a new branch abandoned
/// under it, holding no pending ref, ends it `cancelled`, as a superseded
/// parent's does.
pub(in super::super) fn finish_parent(
    kind: LifecycleKind,
    service: &RepositoryService,
    tx: &Transaction<'_>,
    id: i64,
    owner: &RemoteReservation,
) -> Result<(), RepositoryError> {
    let record = owned(service, tx, id, owner)?;
    if record.target.action() != kind.action()
        || record.priority != RemoteOperationPriority::Manual
        || record.completed_step != Some(RemoteOperationSafePoint::AfterAdvertisement)
    {
        return Err(state::recovery_required());
    }
    let end: Option<String> = match kind {
        LifecycleKind::DocumentPromotion => tx
            .query_row("SELECT CASE WHEN EXISTS(SELECT 1 FROM document_promotions p JOIN retired_contexts r ON r.repository_id=p.repository_id AND r.item_id=p.item_id AND r.kind='document' AND r.operation_id=p.operation_id AND r.retired_oid=p.context_oid WHERE p.repository_id=?1 AND p.operation_id=?2 AND p.step='complete') THEN 'completed' WHEN EXISTS(SELECT 1 FROM document_promotions p WHERE p.repository_id=?1 AND p.operation_id=?2 AND p.action='cleanup' AND p.step='abandoned') THEN 'cancelled' END",params![id,owner.operation_id.to_string()],|r|r.get(0)),
        LifecycleKind::TicketClosure => tx
            .query_row("SELECT CASE WHEN EXISTS(SELECT 1 FROM ticket_closures c JOIN retired_contexts r ON r.repository_id=c.repository_id AND r.item_id=c.item_id AND r.kind='ticket' AND r.operation_id=c.operation_id AND r.retired_oid=coalesce(c.adopted_context_oid,c.closure_oid,c.context_oid) WHERE c.repository_id=?1 AND c.operation_id=?2 AND c.step='complete') THEN 'completed' WHEN EXISTS(SELECT 1 FROM ticket_closures c JOIN retired_contexts r ON r.repository_id=c.repository_id AND r.item_id=c.item_id AND r.kind='ticket' AND r.operation_id=c.operation_id AND r.retired_oid=c.retired_oid WHERE c.repository_id=?1 AND c.operation_id=?2 AND c.action='new_branch' AND c.step='retired') THEN 'completed' WHEN EXISTS(SELECT 1 FROM ticket_closures c WHERE c.repository_id=?1 AND c.operation_id=?2 AND c.action='new_branch' AND c.step='abandoned' AND c.retired_oid IS NOT NULL AND c.pending_ref IS NULL) THEN 'cancelled' WHEN EXISTS(SELECT 1 FROM ticket_closures c WHERE c.repository_id=?1 AND c.operation_id=?2 AND c.action='cleanup' AND c.step='abandoned') THEN 'cancelled' END",params![id,owner.operation_id.to_string()],|r|r.get(0)),
    }
    .map_err(|_| state::recovery_required())?;
    // No end is `recovery_required`, as a parent that is not complete is.
    let Some(end) = end else {
        return Err(state::recovery_required());
    };
    tx.execute("UPDATE remote_operation_records SET phase=?3,outcome=?3,cancel_requested=0,yield_requested=0,updated_at=max(updated_at,?2) WHERE id=?1",params![record.id,now(),end]).map_err(|_|state::recovery_required())?;
    Ok(())
}

impl RepositoryService {
    /// Test-only composition bridge for parent ownership-policy cases. It uses
    /// the real child journal, without exposing synchronization internals to the
    /// production promotion runner.
    #[cfg(test)]
    pub(in super::super) fn prepare_promotion_test_child(
        &self,
        root: &Path,
        owner: &RemoteReservation,
        primary: bool,
        local: git2::Oid,
        incoming: git2::Oid,
    ) -> Result<(), RepositoryError> {
        let repository = git2::Repository::open(root).map_err(|_| state::recovery_required())?;
        self.prepare_synchronization_integration(
            root,
            owner,
            &state::IntegrationStepIntent {
                ordinal: 0,
                stage: if primary {
                    super::merge::IntegrationStage::Primary
                } else {
                    super::merge::IntegrationStage::Context
                },
                local_oid: local,
                incoming_oid: incoming,
                baseline_tree_oid: repository
                    .find_commit(local)
                    .map_err(|_| state::recovery_required())?
                    .tree_id(),
                baseline_index_digest: [7; 32],
            },
        )?;
        Ok(())
    }
    #[allow(dead_code)] // Composed by the Task 6 promotion runner.
    pub(crate) fn restart_remote_promotion(
        &self,
        root: &Path,
        operation_id: OperationId,
        target: &RemoteOperationTarget,
    ) -> Result<RemoteReservationOutcome, RepositoryError> {
        self.restart_remote_lifecycle(LifecycleKind::DocumentPromotion, root, operation_id, target)
    }
    pub(in super::super) fn restart_remote_lifecycle(
        &self,
        kind: LifecycleKind,
        root: &Path,
        operation_id: OperationId,
        target: &RemoteOperationTarget,
    ) -> Result<RemoteReservationOutcome, RepositoryError> {
        // A restart takes the row over: it records this process as the row's
        // holder, read before the registry transaction begins.
        let holder = crate::repository::recovery::Holder::this_process();
        state::with_transaction(self, root, |tx, id| {
            crate::repository::promotion::record::validate_remote_identity(
                tx,
                id,
                operation_id,
                target,
                RemoteOperationPriority::Manual,
            )?;
            let record = state::read_operation(tx, id, operation_id)?
                .ok_or_else(state::recovery_required)?;
            if record.target != *target
                || target.action() != kind.action()
                || record.priority != RemoteOperationPriority::Manual
            {
                return Err(mismatch());
            }
            // A refused or replaced parent of this kind never restarts its slot.
            if crate::repository::promotion::lifecycle_record::ParentFacts::read(
                tx,
                kind,
                id,
                operation_id,
            )?
            .is_some_and(|parent| parent.ended())
            {
                return Err(state::recovery_required());
            }
            if record.phase == RemoteOperationPhase::Completed {
                return Ok(RemoteReservationOutcome::Replay(record.into()));
            }
            if record.generation != state::generation(tx, id)? {
                return Err(state::recovery_required());
            }
            crate::repository::recovery::require_no_pending_local(
                tx,
                id,
                &crate::repository::recovery::CallScope::of_remote(target),
            )?;
            if let Some(other) = state::read_operation_rows(tx, id, true)?
                .into_iter()
                .find(|other| other.id != record.id)
            {
                if other.priority == RemoteOperationPriority::Poll {
                    tx.execute("UPDATE remote_operation_records SET yield_requested=1,updated_at=max(updated_at,?2) WHERE id=?1",params![other.id,now()]).map_err(|_|state::recovery_required())?;
                    return Ok(RemoteReservationOutcome::PollYielding);
                }
                return Ok(RemoteReservationOutcome::Busy);
            }
            let epoch = record
                .owner_epoch
                .checked_add(1)
                .ok_or_else(state::recovery_required)?;
            tx.execute("UPDATE remote_operation_records SET phase='reserved',completed_step=NULL,outcome=NULL,cancel_requested=0,yield_requested=0,owner_epoch=?2,updated_at=max(updated_at,?3),host=?4,pid=?5,installation=(SELECT id FROM registry_installation),pid_started=?6 WHERE id=?1",params![record.id,epoch,now(),holder.host,holder.pid,holder.pid_started]).map_err(|_|state::recovery_required())?;
            let record = state::read_operation(tx, id, operation_id)?
                .ok_or_else(state::recovery_required)?;
            Ok(RemoteReservationOutcome::Reserved(token(self, id, &record)))
        })
    }
    pub(crate) fn reserve_remote_poll(
        &self,
        root: &Path,
        operation_id: OperationId,
        target: &RemoteOperationTarget,
        priority: RemoteOperationPriority,
    ) -> Result<RemotePollReservationOutcome, RepositoryError> {
        if target.action() != RemoteOperationAction::Poll {
            return Err(mismatch());
        }
        self.reserve_remote_operation_kind(
            root,
            operation_id,
            target,
            priority,
            Some(state::PollKind::Update),
            None,
            false,
        )
    }

    pub(crate) fn restart_remote_poll(
        &self,
        root: &Path,
        operation_id: OperationId,
        target: &RemoteOperationTarget,
    ) -> Result<RemoteReservationOutcome, RepositoryError> {
        if target.action() != RemoteOperationAction::Poll {
            return Err(mismatch());
        }
        self.restart_remote_operation_kind(root, operation_id, target, state::PollKind::Update)
    }

    /// Reserves an already-preflighted, validated target. Configuration is supplied
    /// to the state layer by the caller; this method performs no Git/transport work.
    pub fn reserve_remote_operation(
        &self,
        root: &Path,
        operation_id: OperationId,
        target: &RemoteOperationTarget,
    ) -> Result<RemoteReservationOutcome, RepositoryError> {
        let priority = if target.action() == RemoteOperationAction::Poll {
            RemoteOperationPriority::Poll
        } else {
            RemoteOperationPriority::Manual
        };
        self.reserve_remote_operation_with_priority(root, operation_id, target, priority)
    }

    /// Explicit observations are Poll actions with Manual priority. Only
    /// automatic observations use Poll priority and yield to manual requests.
    pub fn reserve_remote_operation_with_priority(
        &self,
        root: &Path,
        operation_id: OperationId,
        target: &RemoteOperationTarget,
        priority: RemoteOperationPriority,
    ) -> Result<RemoteReservationOutcome, RepositoryError> {
        let kind =
            (target.action() == RemoteOperationAction::Poll).then_some(state::PollKind::Observe);
        match self.reserve_remote_operation_kind(
            root,
            operation_id,
            target,
            priority,
            kind,
            None,
            false,
        )? {
            RemotePollReservationOutcome::Reservation(outcome) => Ok(outcome),
            RemotePollReservationOutcome::ConflictPending => Err(state::recovery_required()),
        }
    }

    /// The reservation of a promotion's or a closure's child. A new child,
    /// one with no row under its ID yet (`new`, as its caller read it before
    /// this call, as a synchronization reads `existing`), always waits in
    /// `reserving` for a live operation in its way, whatever refused it: a
    /// live sync hand-off of its item or of the primary, which a close or a
    /// promotion waits for (decision 34), a live holder of the reservation,
    /// or a lease or the registry's lock held while an operation is at work.
    /// Its parent holds nothing while it waits. A child whose row is there
    /// makes one attempt and is answered at once, as a synchronization that
    /// takes up its own row is.
    pub(in super::super) fn reserve_promotion_child(
        &self,
        root: &Path,
        operation_id: OperationId,
        target: &RemoteOperationTarget,
        execution: &crate::repository::promotion::record::ChildExecution,
        new: bool,
    ) -> Result<RemoteReservationOutcome, RepositoryError> {
        let reserve = || match self.reserve_remote_operation_kind(
            root,
            operation_id,
            target,
            RemoteOperationPriority::Manual,
            None,
            Some(execution),
            false,
        )? {
            RemotePollReservationOutcome::Reservation(outcome) => Ok(outcome),
            RemotePollReservationOutcome::ConflictPending => Err(state::recovery_required()),
        };
        if new {
            self.reserving(root, operation_id, reserve)
        } else {
            reserve()
        }
    }

    /// A new row stores `pull_only` in its INSERT, and nothing changes it
    /// after (R-11): only a synchronization of the primary of its own, not
    /// a poll and not a lifecycle's child, can be pull-only. A row already
    /// there keeps what it stored, whatever `pull_only` says now.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn reserve_remote_operation_kind(
        &self,
        root: &Path,
        operation_id: OperationId,
        target: &RemoteOperationTarget,
        priority: RemoteOperationPriority,
        poll_kind: Option<state::PollKind>,
        execution: Option<&crate::repository::promotion::record::ChildExecution>,
        pull_only: bool,
    ) -> Result<RemotePollReservationOutcome, RepositoryError> {
        if priority == RemoteOperationPriority::Poll
            && target.action() != RemoteOperationAction::Poll
        {
            return Err(mismatch());
        }
        if pull_only
            && (target.action() != RemoteOperationAction::SynchronizePrimary
                || poll_kind.is_some()
                || execution.is_some())
        {
            return Err(mismatch());
        }
        #[cfg(test)]
        promotion_reservation_checkpoint(operation_id);
        // Read before the registry transaction begins, so no Git
        // configuration is read while it holds the database's write lock.
        let origin =
            crate::repository::recovery::RowOrigin::here(root, self.clock.now().unix_timestamp());
        state::with_transaction(self, root, |tx, repository_id| {
            if poll_kind == Some(state::PollKind::Update) {
                crate::repository::context_retirement::record::require_update_poll_id_available(
                    tx,
                    repository_id,
                    operation_id,
                    priority,
                )?;
            } else {
                crate::repository::context_retirement::record::require_foreign_id_available(
                    tx,
                    operation_id,
                )?;
            }
            if let Some(execution) = execution {
                execution.validate(tx, repository_id, operation_id)?;
            }
            crate::repository::promotion::record::validate_poll_identity(
                tx,
                repository_id,
                operation_id,
                target,
                priority,
                poll_kind,
            )?;
            let binding = tx.query_row("SELECT b.kind,b.item_ulid,b.checkpoint_oid,o.root_path,o.state,o.completed_step FROM comment_publication_bindings b
                JOIN operation_records o ON o.id=b.local_record_id WHERE b.synchronization_ulid=?1", [operation_id.to_string()],
                |r| Ok((r.get::<_, String>(0)?,r.get::<_, String>(1)?,r.get::<_, Option<String>>(2)?,r.get::<_, String>(3)?,r.get::<_, String>(4)?,r.get::<_, Option<String>>(5)?))).optional().map_err(|_| state::recovery_required())?;
            if let Some((kind, item, checkpoint, parent_root, parent_state, parent_step)) = binding
            {
                let registered_root: String = tx
                    .query_row(
                        "SELECT root_path FROM repositories WHERE id=?1",
                        [repository_id],
                        |r| r.get(0),
                    )
                    .map_err(|_| state::recovery_required())?;
                let identity_matches = target.item().is_some_and(|(target_kind, target_item)| {
                    crate::repository::authoring_kind_segment(&target_kind) == kind
                        && target_item.to_string() == item
                });
                if parent_root != registered_root
                    || target.action() != RemoteOperationAction::SynchronizeContext
                    || !identity_matches
                {
                    return Err(mismatch());
                }
                // The submission this synchronization is of was abandoned.
                // Its row is under another ID than the one reserved here,
                // so the refusal below, which reads the row of this ID,
                // does not see it. A replay or a retry that read its
                // binding before the abandon comes here next, and is
                // stopped in the transaction that would reserve: nothing
                // is begun on the remote for it.
                if parent_state == "completed"
                    && crate::repository::recovery::is_abandoned_step(parent_step.as_deref())
                {
                    return Err(crate::repository::recovery::abandoned(
                        RepositoryOperation::SubmitComment,
                        root,
                    ));
                }
                if checkpoint.is_none() {
                    return Err(state::recovery_required());
                }
            }
            // The last step of the local row under the ID, when there is
            // one.
            let local: Option<Option<String>> = tx
                .query_row(
                    "SELECT completed_step FROM operation_records WHERE operation_ulid=?1 ORDER BY id LIMIT 1",
                    [operation_id.to_string()],
                    |row| row.get(0),
                )
                .optional()
                .map_err(|_| state::recovery_required())?;
            // An ID whose local operation was abandoned is closed for
            // good: nothing is reserved or replayed under it, so no
            // remote work is begun whose index hand-off, a local row
            // under the same ID, would then be refused.
            if local
                .as_ref()
                .is_some_and(|step| crate::repository::recovery::is_abandoned_step(step.as_deref()))
            {
                return Err(crate::repository::recovery::abandoned(
                    RepositoryOperation::RepositorySnapshot,
                    root,
                ));
            }
            let local_id = local.is_some();
            let other_root: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM remote_operation_records WHERE operation_ulid=?1 AND repository_id!=?2)",params![operation_id.to_string(), repository_id],|row|row.get(0)).map_err(|_|state::recovery_required())?;
            if is_sync(target) && other_root {
                return Err(mismatch());
            }
            if let Some(record) = state::read_operation(tx, repository_id, operation_id)? {
                if &record.target != target
                    || record.priority != priority
                    || record.poll_kind != poll_kind
                {
                    return Err(mismatch());
                }
                if record.authority.is_some()
                    && record.phase == RemoteOperationPhase::Completed
                    && is_sync(target)
                {
                    validate_index_identity(tx, repository_id, &record)?;
                } else if local_id {
                    return Err(mismatch());
                }
                return Ok(RemotePollReservationOutcome::Reservation(
                    RemoteReservationOutcome::Replay(record.into()),
                ));
            }
            if local_id {
                return Err(mismatch());
            }
            let call = crate::repository::recovery::CallScope::of_remote(target);
            crate::repository::recovery::require_no_pending_local(tx, repository_id, &call)?;
            // A new synchronization is held by a classified one of its own
            // item, or of the primary (design decision 16), that has not yet
            // begun its hand-off row (design decision 19, question 3). A
            // poll, a promotion and a close are not.
            if is_sync(target) {
                crate::repository::recovery::require_no_remote_index_debt(
                    tx,
                    repository_id,
                    &call,
                )?;
            }
            if closure_holds_context(tx, repository_id, target, execution, operation_id)? {
                return Ok(RemotePollReservationOutcome::Reservation(
                    RemoteReservationOutcome::Busy,
                ));
            }
            if poll_kind == Some(state::PollKind::Update)
                && state::has_pending_conflict(tx, repository_id)?
            {
                return Ok(RemotePollReservationOutcome::ConflictPending);
            }
            if is_sync(target) && state::has_pending_conflict(tx, repository_id)? {
                return Ok(RemotePollReservationOutcome::Reservation(
                    RemoteReservationOutcome::Busy,
                ));
            }
            state::read_snapshot(tx, repository_id)?;
            self.end_dead_poll_rows(tx, repository_id)?;
            if let Some(record) = state::read_operation_rows(tx, repository_id, true)?
                .into_iter()
                .next()
            {
                if priority == RemoteOperationPriority::Manual
                    && record.priority == RemoteOperationPriority::Poll
                {
                    tx.execute("UPDATE remote_operation_records SET yield_requested=1,updated_at=max(updated_at,?2) WHERE id=?1",params![record.id,now()]).map_err(|_| state::recovery_required())?;
                    return Ok(RemotePollReservationOutcome::Reservation(
                        RemoteReservationOutcome::PollYielding,
                    ));
                }
                return Ok(RemotePollReservationOutcome::Reservation(
                    RemoteReservationOutcome::Busy,
                ));
            }
            let inserted = if poll_kind == Some(state::PollKind::Update) || pull_only {
                state::insert_operation_with_kind(
                    tx,
                    repository_id,
                    operation_id,
                    target,
                    priority,
                    poll_kind,
                    pull_only,
                    now(),
                )?
            } else {
                state::insert_operation(tx, repository_id, operation_id, target, priority, now())?
            };
            crate::repository::recovery::attribute_remote_row(tx, inserted, &origin)
                .map_err(|_| state::recovery_required())?;
            let record = state::read_operation(tx, repository_id, operation_id)?
                .ok_or_else(state::recovery_required)?;
            Ok(RemotePollReservationOutcome::Reservation(
                RemoteReservationOutcome::Reserved(token(self, repository_id, &record)),
            ))
        })
    }

    /// Ends the automatic poll rows of the repository whose holder is gone:
    /// a desktop poll that Quit now or a crash killed leaves its row active,
    /// and with it the reservation, whatever the repository's eligibility
    /// lets a restart do. The row is `interrupted` with no outcome and no
    /// attempt recorded, as `poll_interrupt` leaves one. A row of another
    /// process that still exists, one this process holds, and one that
    /// names no holder are left as they are (`liveness::holder_gone`).
    fn end_dead_poll_rows(
        &self,
        tx: &Transaction<'_>,
        repository_id: i64,
    ) -> Result<(), RepositoryError> {
        let host = crate::repository::liveness::HostIdentity::this(
            crate::repository::recovery::installation_id(tx)
                .ok()
                .flatten(),
        );
        for record in state::read_operation_rows(tx, repository_id, true)? {
            if record.priority != RemoteOperationPriority::Poll {
                continue;
            }
            let holder = tx
                .query_row(
                    "SELECT host, installation, pid, pid_started FROM remote_operation_records WHERE id=?1",
                    [record.id],
                    |row| crate::repository::liveness::StoredHolder::from_row(row, 0),
                )
                .map_err(|_| state::recovery_required())?;
            let row = crate::repository::liveness::AttributionRow {
                host: holder.host,
                installation: holder.installation,
                pid: holder.pid,
                pid_started: holder.pid_started,
                index_heartbeat_fresh: false,
            };
            if !crate::repository::liveness::holder_gone(
                &row,
                &host,
                std::process::id(),
                &*self.process_probe,
            ) {
                continue;
            }
            let at = now();
            tx.execute(
                "UPDATE remote_operation_records SET phase='interrupted',outcome=NULL,cancel_requested=0,yield_requested=0,updated_at=max(updated_at,?2) WHERE id=?1",
                params![record.id, at],
            )
            .map_err(|_| state::recovery_required())?;
            state::record_poll_completion(tx, repository_id, record.operation_id, at)?;
        }
        Ok(())
    }

    pub fn active_remote_operation(
        &self,
        root: &Path,
    ) -> Result<Option<RemoteOperationInspection>, RepositoryError> {
        state::with_transaction(self, root, |tx, id| {
            Ok(state::read_operation_rows(tx, id, true)?
                .into_iter()
                .next()
                .map(RemoteOperationInspection::from))
        })
    }

    /// The remote operation that holds the reservation of the repository at
    /// `root`, when it is not `own`: what a reservation that answered
    /// `Busy` because another operation holds the reservation was refused
    /// for. It is read after the refusal, so an operation that let the
    /// reservation go since is not named. `None` also when nothing can be
    /// read.
    pub(crate) fn reservation_holder(&self, root: &Path, own: OperationId) -> Option<Blocker> {
        let active = self.active_remote_operation(root).ok().flatten()?;
        let operation_id = active.operation_id();
        (operation_id != own).then_some(Blocker {
            family: crate::repository::OperationFamily::Remote,
            operation_id,
            live: None,
            seen: None,
        })
    }

    /// What `reserve` comes to, tried again while another operation is in
    /// its way and that operation's holder still works: the call waits for
    /// it as a writer waits for a live peer's row, a poll at a time, for as
    /// long as `WaitPolicy` lets it (`slept`). The budget is a fresh one
    /// (`start_wait`), under the same policy, not what is left of the
    /// budget of a `begin_lifecycle` before it; one budget serves both ways
    /// in which another operation refuses the call:
    ///
    /// - `Busy`. The reservation is refused for one of three reasons that
    ///   `reserve` does not tell apart: another operation holds the
    ///   reservation, a closure holds the item's context
    ///   (`closure_holds_context`), or another item's conflict waits for an
    ///   answer (`has_pending_conflict`). The call then asks whether a live
    ///   operation holds the reservation (`reservation_holder`, not `own`).
    ///   If one does, it waits, whatever else refused the call, and when the
    ///   budget is spent, or the holder is gone, it gives the last `Busy`
    ///   back. If none does (no holder, or a stale one, or one that cannot
    ///   be read), the `Busy` is given back at once, with no wait. So a
    ///   `Busy` for a closure or a conflict is not waited on for itself,
    ///   only for a live holder that happens to be there; the answer is the
    ///   same either way, and the caller answers it as it answers a `Busy`
    ///   it was given at once.
    /// - `recovery_required` naming another operation's unfinished local
    ///   row, as a peer's index hand-off leaves one just after it lets the
    ///   reservation go: as `waited` judges it for a writer's begin. A live
    ///   or unreadable row is slept on and the budget then ends in `busy`
    ///   naming it; a stale one is answered at once, `recovery_required`
    ///   naming it stale.
    ///
    /// Only the reservation of a new operation, one with no row yet, is
    /// given to it: nothing of the call is recorded before it, so an
    /// attempt that is refused leaves nothing to undo, and the next is
    /// the first. Between two attempts the call holds nothing: each
    /// attempt is one registry transaction, which has ended when it
    /// answers, and no lease or guard is taken around it.
    ///
    /// Any other answer, and any other error, is given back as it is.
    pub(crate) fn reserving(
        &self,
        root: &Path,
        own: OperationId,
        mut reserve: impl FnMut() -> Result<RemoteReservationOutcome, RepositoryError>,
    ) -> Result<RemoteReservationOutcome, RepositoryError> {
        let mut wait = self.start_wait();
        loop {
            let outcome = match reserve() {
                Ok(outcome) => outcome,
                Err(error) => match self.waited(root, &mut wait, error) {
                    crate::repository::blocker::Waited::Again => continue,
                    crate::repository::blocker::Waited::Refused(error) => return Err(error),
                },
            };
            if !matches!(outcome, RemoteReservationOutcome::Busy) {
                return Ok(outcome);
            }
            let live = self.reservation_holder(root, own).is_some_and(|holder| {
                self.judge_blocker(root, &holder).judged == crate::repository::blocker::Judged::Live
            });
            if !live || !self.slept(&mut wait) {
                return Ok(outcome);
            }
        }
    }

    /// Read-only correlation adapter: existence and historical authority, never
    /// a reservation token or permission to restart.
    pub(crate) fn comment_child_authority(
        &self,
        root: &Path,
        operation_id: OperationId,
    ) -> Result<Option<bool>, RepositoryError> {
        state::with_transaction(self, root, |tx, id| {
            Ok(state::read_operation(tx, id, operation_id)?
                .map(|record| record.authority.is_some()))
        })
    }

    /// Answers a cancellation that stopped a promotion's or a closure's parent
    /// for its child `child`, in one immediate transaction, so that no owner
    /// passes a checkpoint between the guards and the write. It returns whether
    /// the child was let go.
    ///
    /// A child with nothing to lose ends `cancelled` here, with no connection,
    /// and the reservation is free: unfinished, under the current generation,
    /// with no authority, no retained or released resolution, no reconciliation
    /// owed, no integration begun, no publication attempt or recorded push, and
    /// a checkpoint no further than its fetch. Any other child keeps all of that
    /// for the same request, and only the flag `request cancel` set on its row
    /// goes, since the cancellation has been answered: left, it would end the
    /// row at the next restart.
    ///
    /// Whether an owner is alive isn't known. One that is finds its row ended,
    /// or goes on, and is fenced by a restart as for any other retry.
    pub(in super::super) fn release_promotion_child(
        &self,
        root: &Path,
        child: OperationId,
        execution: &crate::repository::promotion::record::ChildExecution,
    ) -> Result<bool, RepositoryError> {
        state::with_transaction(self, root, |tx, id| {
            execution.validate(tx, id, child)?;
            let Some(record) = state::read_operation(tx, id, child)? else {
                return Ok(false);
            };
            if !active(record.phase) {
                return Ok(false);
            }
            use state::SynchronizationCheckpoint as C;
            let window = state::latest_integration_window(tx, &record)?;
            let nothing_to_lose = record.authority.is_none()
                && record.generation == state::generation(tx, id)?
                && !record.reconciliation_required
                && record.sync_evidence.push_oid.is_none()
                && matches!(
                    record.sync_checkpoint,
                    None | Some(C::FetchPrepared | C::FetchObserved)
                )
                && !retains_promotion_child(tx, &record)?
                && !promotion_child_has_resolution(tx, &record)?
                && window.intent.is_none()
                && state::integration_step_in_window(tx, record.id, window.number, 0)?.is_none()
                && state::integration_step_in_window(tx, record.id, window.number, 1)?.is_none()
                && state::latest_publication_attempt(tx, &record)?.is_none();
            if !nothing_to_lose {
                tx.execute(
                    "UPDATE remote_operation_records SET cancel_requested=0,updated_at=max(updated_at,?2) WHERE id=?1",
                    params![record.id, now()],
                )
                .map_err(|_| state::recovery_required())?;
                return Ok(false);
            }
            request_cancel(tx, record.id)?;
            let record =
                state::read_operation(tx, id, child)?.ok_or_else(state::recovery_required)?;
            acknowledge(
                tx,
                &record,
                record
                    .completed_step
                    .unwrap_or(RemoteOperationSafePoint::BeforeFetch),
            )?;
            Ok(true)
        })
    }

    pub fn cancel_remote_operation(
        &self,
        root: &Path,
        operation_id: OperationId,
    ) -> Result<(), RepositoryError> {
        state::with_transaction(self, root, |tx, id| {
            let record = state::read_operation(tx, id, operation_id)?
                .ok_or_else(state::recovery_required)?;
            if active(record.phase) {
                request_cancel(tx, record.id)?;
            }
            Ok(())
        })
    }

    /// The cancellation an executor asks of its own operation: recorded
    /// as `cancel_remote_operation` records one, and only while `owner`
    /// still owns the operation. The next safe point honors it.
    pub(crate) fn request_synchronization_cancellation(
        &self,
        root: &Path,
        owner: &RemoteReservation,
    ) -> Result<(), RepositoryError> {
        self.check_failure(
            crate::repository::FailurePoint::BeforeSynchronizationCancellation,
            RepositoryOperation::RepositorySnapshot,
            root,
        )?;
        state::with_transaction(self, root, |tx, id| {
            let record = owned(self, tx, id, owner)?;
            request_cancel(tx, record.id)
        })
    }

    /// Invoked at non-transfer boundaries only: a transfer's callback uses
    /// `poll_progress`. Returns only after the durable transition.
    pub fn remote_safe_point(
        &self,
        root: &Path,
        owner: &RemoteReservation,
        point: RemoteOperationSafePoint,
    ) -> Result<RemoteSafePointOutcome, RepositoryError> {
        self.remote_safe_point_with(root, owner, point, |_, _, decision| Ok(decision))
    }

    pub(super) fn remote_safe_point_with<T>(
        &self,
        root: &Path,
        owner: &RemoteReservation,
        point: RemoteOperationSafePoint,
        capture: impl FnOnce(
            &Transaction<'_>,
            i64,
            RemoteSafePointOutcome,
        ) -> Result<T, RepositoryError>,
    ) -> Result<T, RepositoryError> {
        state::with_transaction(self, root, |tx, id| {
            let record = owned_for_acknowledgement(self, tx, id, owner)?;
            if is_sync(&record.target) {
                if let Some(attempt) = state::latest_publication_attempt(tx, &record)? {
                    // The legacy push checkpoint is frozen behind this attempt
                    // and is never replayed; push boundaries follow the
                    // attempt's own forward-only phase instead.
                    use RemoteOperationSafePoint as P;
                    use state::PublicationPhase as A;
                    let valid = match point {
                        P::BeforeFetch => record.phase == RemoteOperationPhase::Reconciling,
                        P::AfterFetch => record.completed_step == Some(P::AfterFetch),
                        P::BeforePush => {
                            !record.reconciliation_required && attempt.phase == A::Prepared
                        }
                        P::AfterPushReturn => {
                            !record.reconciliation_required && attempt.phase == A::Returned
                        }
                        P::AfterPushVerification => {
                            !record.reconciliation_required && attempt.phase == A::Verified
                        }
                        _ => false,
                    };
                    if !valid {
                        return Err(state::recovery_required());
                    }
                } else {
                    validate_sync_point(&record, point)?;
                }
            } else if record.poll_kind == Some(state::PollKind::Update) {
                use RemoteOperationSafePoint as P;
                let valid = match point {
                    P::BeforeTransport
                    | P::AfterAdvertisement
                    | P::BetweenObservations
                    | P::BeforeBatchCommit => true,
                    P::AfterBatchCommit => record.completed_step == Some(P::AfterBatchCommit),
                    P::BeforeLocalMutation => matches!(
                        record.completed_step,
                        Some(P::AfterBatchCommit | P::BeforeLocalMutation)
                    ),
                    P::BeforeDiscovery => matches!(
                        record.completed_step,
                        Some(P::AfterBatchCommit | P::BeforeLocalMutation)
                    ),
                    _ => false,
                };
                if !valid {
                    return Err(state::recovery_required());
                }
            } else if matches!(
                point,
                RemoteOperationSafePoint::BeforeFetch
                    | RemoteOperationSafePoint::AfterFetch
                    | RemoteOperationSafePoint::BeforeLocalUpdate
                    | RemoteOperationSafePoint::AfterLocalUpdate
                    | RemoteOperationSafePoint::BeforePush
                    | RemoteOperationSafePoint::AfterPushReturn
                    | RemoteOperationSafePoint::AfterPushVerification
                    | RemoteOperationSafePoint::BeforeDiscovery
            ) {
                return Err(state::recovery_required());
            }
            if record
                .completed_step
                .is_some_and(|previous| point_order(previous) > point_order(point))
                || point == RemoteOperationSafePoint::AfterBatchCommit
                    && record.completed_step != Some(point)
                    && !record.cancel_requested
                    && !record.yield_requested
            {
                return Err(state::recovery_required());
            }
            let decision = acknowledge(tx, &record, point)?;
            capture(tx, id, decision)
        })
    }

    /// Explicit recovery of read-only polling. Opening another service never
    /// steals ownership. Restart fences the old executor before returning a token.
    pub fn restart_remote_observation(
        &self,
        root: &Path,
        operation_id: OperationId,
        target: &RemoteOperationTarget,
    ) -> Result<RemoteReservationOutcome, RepositoryError> {
        self.restart_remote_operation_kind(root, operation_id, target, state::PollKind::Observe)
    }

    fn restart_remote_operation_kind(
        &self,
        root: &Path,
        operation_id: OperationId,
        target: &RemoteOperationTarget,
        poll_kind: state::PollKind,
    ) -> Result<RemoteReservationOutcome, RepositoryError> {
        // A restart takes the row over: it records this process as the row's
        // holder, read before the registry transaction begins.
        let holder = crate::repository::recovery::Holder::this_process();
        state::with_transaction(self, root, |tx, id| {
            let record = state::read_operation(tx, id, operation_id)?
                .ok_or_else(state::recovery_required)?;
            if poll_kind == state::PollKind::Update {
                crate::repository::context_retirement::record::require_update_poll_id_available(
                    tx,
                    id,
                    operation_id,
                    record.priority,
                )?;
            } else {
                crate::repository::context_retirement::record::require_foreign_id_available(
                    tx,
                    operation_id,
                )?;
            }
            if &record.target != target
                || target.action() == RemoteOperationAction::Poll
                    && record.poll_kind != Some(poll_kind)
            {
                return Err(mismatch());
            }
            if matches!(
                record.phase,
                RemoteOperationPhase::Completed | RemoteOperationPhase::Cancelled
            ) {
                return Ok(RemoteReservationOutcome::Replay(record.into()));
            }
            crate::repository::recovery::require_no_pending_local(
                tx,
                id,
                &crate::repository::recovery::CallScope::of_remote(target),
            )?;
            if record.generation != state::generation(tx, id)?
                || target.action() != RemoteOperationAction::Poll
                || poll_kind == state::PollKind::Observe
                    && record.completed_step == Some(RemoteOperationSafePoint::BeforeLocalMutation)
            {
                return Err(state::recovery_required());
            }
            if state::read_operation_rows(tx, id, true)?
                .iter()
                .any(|other| other.id != record.id)
            {
                return Ok(RemoteReservationOutcome::Busy);
            }
            // A restart itself is before any new transport. A yield on an
            // active row is pending; Interrupted already durably acknowledged
            // it. Cancellation remains terminal and is never cleared here.
            if record.cancel_requested || record.yield_requested && active(record.phase) {
                acknowledge(
                    tx,
                    &record,
                    record
                        .completed_step
                        .unwrap_or(RemoteOperationSafePoint::BeforeTransport),
                )?;
            } else if poll_kind == state::PollKind::Observe
                && record.completed_step == Some(RemoteOperationSafePoint::AfterBatchCommit)
            {
                finish(tx, id, &record, RemoteOutcomeCategory::Completed)?;
            } else {
                let epoch = record
                    .owner_epoch
                    .checked_add(1)
                    .ok_or_else(state::recovery_required)?;
                tx.execute("UPDATE remote_operation_records SET phase='reserved',completed_step=NULL,outcome=NULL,yield_requested=0,owner_epoch=?2,updated_at=max(updated_at,?3),host=?4,pid=?5,installation=(SELECT id FROM registry_installation),pid_started=?6 WHERE id=?1",
                    params![record.id,epoch,now(),holder.host,holder.pid,holder.pid_started]).map_err(|_| state::recovery_required())?;
                let restarted = state::read_operation(tx, id, operation_id)?
                    .ok_or_else(state::recovery_required)?;
                // Normal P restart fences only its exact old source hold. It
                // never reinstalls capture or retirement authority.
                if poll_kind == state::PollKind::Update {
                    crate::repository::context_retirement::source::close_stopped(tx, &restarted)?;
                }
                return Ok(RemoteReservationOutcome::Reserved(token(
                    self, id, &restarted,
                )));
            }
            let record = state::read_operation(tx, id, operation_id)?
                .ok_or_else(state::recovery_required)?;
            Ok(RemoteReservationOutcome::Replay(record.into()))
        })
    }

    /// Original-live producer seam. A real P token, exact current accepted
    /// request and durable opted pass are required; public IDs confer no opt-in.
    pub(in super::super) fn seal_original_poll_source(
        &self,
        root: &Path,
        mut owner: RemoteReservation,
        accepted: &crate::repository::mutation::Accepted,
    ) -> Result<RemoteReservation, RepositoryError> {
        state::with_transaction(self, root, |tx, id| {
            if owner.retirement.is_some() || owner.original_source.is_some() {
                return Err(state::recovery_required());
            }
            let record = owned_record(self, tx, id, &owner)?;
            let source = crate::repository::context_retirement::source::OriginalPollSource::seal(
                self, tx, id, root, &record, accepted,
            )?;
            owner.original_source = Some(Box::new(source));
            Ok(())
        })?;
        Ok(owner)
    }

    /// A transport failure completes only at a previously acknowledged boundary.
    /// Successful polling requires an atomically persisted complete batch.
    pub fn finish_remote_operation(
        &self,
        root: &Path,
        owner: &RemoteReservation,
        category: RemoteOutcomeCategory,
    ) -> Result<RemoteSafePointOutcome, RepositoryError> {
        self.finish_remote_operation_with(root, owner, category, |_, _, decision| Ok(decision))
    }

    pub(super) fn finish_remote_operation_with<T>(
        &self,
        root: &Path,
        owner: &RemoteReservation,
        category: RemoteOutcomeCategory,
        capture: impl FnOnce(
            &Transaction<'_>,
            i64,
            RemoteSafePointOutcome,
        ) -> Result<T, RepositoryError>,
    ) -> Result<T, RepositoryError> {
        self.finish_remote_operation_capturing(root, owner, category, None, capture)
            .map(|(result, _)| result)
    }

    pub(super) fn finish_remote_operation_capturing<T>(
        &self,
        root: &Path,
        owner: &RemoteReservation,
        category: RemoteOutcomeCategory,
        pass: Option<&super::poll::FullPass<'_>>,
        capture: impl FnOnce(
            &Transaction<'_>,
            i64,
            RemoteSafePointOutcome,
        ) -> Result<T, RepositoryError>,
    ) -> Result<
        (
            T,
            Option<crate::repository::context_retirement::handoff::Capture>,
        ),
        RepositoryError,
    > {
        state::with_transaction(self, root, |tx, id| {
            let record = owned_for_acknowledgement(self, tx, id, owner)?;
            let point = record.completed_step.ok_or_else(state::recovery_required)?;
            // Unbound A1 is not A2 manifest/finalization authority.
            if owner.original_source.is_some()
                && category == RemoteOutcomeCategory::Completed
                && pass.is_none()
            {
                return Err(state::recovery_required());
            }
            let completion_point = if record.poll_kind == Some(state::PollKind::Update) {
                RemoteOperationSafePoint::BeforeDiscovery
            } else {
                RemoteOperationSafePoint::AfterBatchCommit
            };
            if !(record.target.action() == RemoteOperationAction::Poll || is_sync(&record.target))
                || category == RemoteOutcomeCategory::Completed
                    && (is_sync(&record.target) || point != completion_point)
            {
                return Err(state::recovery_required());
            }
            let decision = acknowledge(tx, &record, point)?;
            if decision != RemoteSafePointOutcome::Continue {
                return Ok((capture(tx, id, decision)?, None));
            }
            let at = time::OffsetDateTime::from_unix_timestamp(now())
                .map_err(|_| state::recovery_required())?;
            let token = if let Some(source) = &owner.original_source {
                if category == RemoteOutcomeCategory::Completed {
                    let report = pass.ok_or_else(state::recovery_required)?.report(
                        tx,
                        id,
                        owner.operation_id,
                        at,
                    )?;
                    Some(source.freeze(self, tx, id, &record, &report)?)
                } else {
                    None
                }
            } else {
                None
            };
            finish_at(tx, id, &record, category, at)?;
            if owner.original_source.is_some() && token.is_none() {
                crate::repository::context_retirement::source::close_stopped(tx, &record)?;
            }
            let decision = if category == RemoteOutcomeCategory::Cancelled {
                RemoteSafePointOutcome::Cancelled
            } else {
                RemoteSafePointOutcome::Continue
            };
            let result = capture(tx, id, decision)?;
            if token.is_some() {
                crate::repository::context_retirement::record::audit_connection(tx)?;
            }
            Ok((result, token))
        })
    }
}

// These crate-private transitions are consumed by Task 4, never by a caller's
// request. Their OIDs must come from re-opened Git/worktree and scoped observations.
impl RepositoryService {
    /// Repeated inter-call boundary: fence ownership and honor requests without
    /// advancing the action checkpoint or claiming any effect proof.
    pub(crate) fn check_synchronization_requests(
        &self,
        root: &Path,
        owner: &RemoteReservation,
    ) -> Result<RemoteSafePointOutcome, RepositoryError> {
        state::with_transaction(self, root, |tx, id| {
            let record = owned(self, tx, id, owner)?;
            if !is_sync(&record.target) {
                return Err(state::recovery_required());
            }
            if record.cancel_requested || record.yield_requested {
                acknowledge(
                    tx,
                    &record,
                    record
                        .completed_step
                        .unwrap_or(RemoteOperationSafePoint::BeforeFetch),
                )
            } else {
                Ok(RemoteSafePointOutcome::Continue)
            }
        })
    }

    /// `check_synchronization_requests` for a synchronization whose push the
    /// remote refused, `PushRejected`, and whose executor has just asked to
    /// cancel it: in the transaction that acknowledges the cancellation,
    /// the operation's outcome records the refusal as `protocol_rejected`,
    /// the category a poll records a refused push under.
    ///
    /// The refusal is the remote's answer to the one ref update the push
    /// intent names, so nothing of the operation is on the remote. The
    /// intent itself is immutable history and is kept: the outcome is what
    /// tells `push_absence` that the intent was answered. Only an operation
    /// at its push intent, with the safe point before the push its last
    /// step and with no publication attempt, authority or reconciliation,
    /// is so recorded. Any other is cancelled exactly as
    /// `check_synchronization_requests` cancels it.
    pub(crate) fn acknowledge_refused_push(
        &self,
        root: &Path,
        owner: &RemoteReservation,
    ) -> Result<RemoteSafePointOutcome, RepositoryError> {
        use state::SynchronizationCheckpoint as C;
        state::with_transaction(self, root, |tx, id| {
            let record = owned(self, tx, id, owner)?;
            if !is_sync(&record.target) {
                return Err(state::recovery_required());
            }
            if !(record.cancel_requested || record.yield_requested) {
                return Ok(RemoteSafePointOutcome::Continue);
            }
            let refused = record.cancel_requested
                && record.authority.is_none()
                && !record.reconciliation_required
                && record.sync_checkpoint == Some(C::PushPrepared)
                && record.sync_evidence.push_oid.is_some()
                && record.completed_step == Some(RemoteOperationSafePoint::BeforePush)
                && state::latest_publication_attempt(tx, &record)?.is_none();
            let decision = acknowledge(
                tx,
                &record,
                record
                    .completed_step
                    .unwrap_or(RemoteOperationSafePoint::BeforeFetch),
            )?;
            if refused && decision == RemoteSafePointOutcome::Cancelled {
                record_refused_push(tx, record.id)?;
            }
            Ok(decision)
        })
    }

    /// Child intent is durable before a merge/index effect. The owner epoch is
    /// captured in the immutable row; a later reacquisition receives a new
    /// token and cannot rewrite the earlier intent.
    #[cfg(test)] // Window-zero form, used by the journal tests only.
    pub(super) fn prepare_synchronization_integration(
        &self,
        root: &Path,
        owner: &RemoteReservation,
        intent: &state::IntegrationStepIntent,
    ) -> Result<state::IntegrationStepEvidence, RepositoryError> {
        self.prepare_synchronization_integration_in_window(root, owner, 0, intent)
    }

    /// Append-only pass evidence. Git identity, clean/continuation ancestry and
    /// the exact advertised/tracking pass must be observed by the caller; this
    /// transition only fences and persists that intent, never proves an effect.
    pub(super) fn prepare_synchronization_window(
        &self,
        root: &Path,
        owner: &RemoteReservation,
        number: u32,
        intent: &state::IntegrationWindowIntent,
    ) -> Result<state::IntegrationWindowEvidence, RepositoryError> {
        state::with_transaction(self, root, |tx, id| {
            let record = owned(self, tx, id, owner)?;
            if record.cancel_requested || record.yield_requested {
                return Err(state::recovery_required());
            }
            state::prepare_integration_window(tx, &record, number, intent)
        })
    }

    pub(super) fn prepare_synchronization_integration_in_window(
        &self,
        root: &Path,
        owner: &RemoteReservation,
        window_number: u32,
        intent: &state::IntegrationStepIntent,
    ) -> Result<state::IntegrationStepEvidence, RepositoryError> {
        state::with_transaction(self, root, |tx, id| {
            let record = owned(self, tx, id, owner)?;
            if window_number == 0 {
                state::prepare_integration_step(tx, &record, intent)
            } else {
                if record.cancel_requested || record.yield_requested {
                    return Err(state::recovery_required());
                }
                state::prepare_integration_step_in_window(tx, &record, window_number, intent)
            }
        })
    }

    /// Read one owned, fenced candidate application during explicit restart.
    /// The returned immutable intent is never reconstructed from live refs.
    pub(super) fn applying_synchronization_candidate(
        &self,
        root: &Path,
        owner: &RemoteReservation,
    ) -> Result<Option<state::IntegrationStepEvidence>, RepositoryError> {
        state::with_transaction(self, root, |tx, id| {
            let record = owned(self, tx, id, owner)?;
            if !is_sync(&record.target) || !record.reconciliation_required {
                return Err(state::recovery_required());
            }
            // Prefer the latest stage. A locally completed resolution retains
            // its publication handoff until explicit restart observes Fetch.
            let window = state::latest_integration_window(tx, &record)?;
            for ordinal in (0..=1).rev() {
                if let Some(step) =
                    state::integration_step_in_window(tx, record.id, window.number, ordinal)?
                {
                    if step.phase == state::IntegrationStepPhase::Applied
                        && state::integration_has_resolution_attempt(tx, &record, &step)?
                        && !state::integration_resolution_released(tx, &record, &step)?
                    {
                        return Err(state::recovery_required());
                    }
                    if step.phase == state::IntegrationStepPhase::Applied
                        && record.sync_evidence.push_oid.is_some()
                        && state::latest_publication_attempt(tx, &record)?.is_none()
                        && step.result_oid != record.sync_evidence.local_oid
                    {
                        // The frozen legacy envelope must still describe this
                        // stage. Once an append-only publication attempt
                        // exists, the newest window is the local authority.
                        return Err(state::recovery_required());
                    }
                    // A recorded Push intent is never cleared or rewritten by
                    // this local observation; the caller routes it to
                    // publication reconciliation instead of local handoff.
                    // Never fall back to an earlier applied context while the
                    // primary has an unfinished effect or owned resolution.
                    return Ok(Some(step));
                }
            }
            Ok(None)
        })
    }

    /// Commit the already-observed child application into the legacy envelope.
    /// This is the only restart transition permitted for a pending candidate.
    #[cfg(test)] // Window-zero form, used by the journal tests only.
    pub(super) fn reconcile_synchronization_candidate_applied(
        &self,
        root: &Path,
        owner: &RemoteReservation,
        ordinal: u8,
        candidate: git2::Oid,
        tree: git2::Oid,
        evidence: &state::SynchronizationEvidence,
    ) -> Result<RemoteSafePointOutcome, RepositoryError> {
        self.reconcile_synchronization_candidate_applied_in_window(
            root, owner, 0, ordinal, candidate, tree, evidence,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn reconcile_synchronization_candidate_applied_in_window(
        &self,
        root: &Path,
        owner: &RemoteReservation,
        window_number: u32,
        ordinal: u8,
        candidate: git2::Oid,
        tree: git2::Oid,
        evidence: &state::SynchronizationEvidence,
    ) -> Result<RemoteSafePointOutcome, RepositoryError> {
        state::with_transaction(self, root, |tx, id| {
            let record = owned(self, tx, id, owner)?;
            use state::SynchronizationCheckpoint as C;
            let step = state::integration_step_in_window(tx, record.id, window_number, ordinal)?
                .ok_or_else(state::recovery_required)?;
            let continuation = evidence.local_oid != Some(candidate);
            if continuation
                && (evidence.local_oid.is_none()
                    || step.intent.stage != super::merge::IntegrationStage::Primary
                    || step.candidate_oid != Some(candidate)
                    || !state::integration_resolution_released(tx, &record, &step)?)
            {
                return Err(state::recovery_required());
            }
            if !is_sync(&record.target)
                || !record.reconciliation_required
                || !matches!(
                    record.sync_checkpoint,
                    Some(C::FetchObserved | C::LocalFastForwarded)
                )
                || record.completed_step != Some(RemoteOperationSafePoint::AfterFetch)
                || record.sync_evidence.push_oid.is_some()
                || step.phase != state::IntegrationStepPhase::Applied
                || step.candidate_oid.is_some_and(|oid| oid != candidate)
                || (state::integration_has_resolution_attempt(tx, &record, &step)?
                    && !state::integration_resolution_released(tx, &record, &step)?)
                || step.result_oid != Some(candidate)
                || step.observed_tree_oid != Some(tree)
                || evidence.expected_oid != record.sync_evidence.expected_oid
                || evidence.primary_tracking_oid.is_none()
                || state::latest_integration_window(tx, &record)?.number != window_number
            {
                return Err(state::recovery_required());
            }
            tx.execute(
                "UPDATE remote_operation_records SET phase='local_fast_forwarded', sync_checkpoint='local_fast_forwarded', reconciliation_required=0, local_oid=?2, tracking_oid=?3, primary_tracking_oid=?4, updated_at=max(updated_at,?5) WHERE id=?1",
                params![record.id, evidence.local_oid.map(|oid| oid.to_string()), evidence.tracking_oid.map(|oid| oid.to_string()), evidence.primary_tracking_oid.map(|oid| oid.to_string()), now()],
            ).map_err(|_| state::recovery_required())?;
            Ok(RemoteSafePointOutcome::Continue)
        })
    }

    pub(super) fn observe_external_synchronization_integration(
        &self,
        root: &Path,
        owner: &RemoteReservation,
        step: &state::IntegrationStepEvidence,
        candidate: git2::Oid,
        tree: git2::Oid,
    ) -> Result<(), RepositoryError> {
        state::with_transaction(self, root, |tx, id| {
            let record = owned(self, tx, id, owner)?;
            if record.cancel_requested || record.yield_requested || !record.reconciliation_required
            {
                return Err(state::recovery_required());
            }
            state::observe_external_integration(
                tx,
                &record,
                step.window_number,
                step.intent.ordinal,
                candidate,
                tree,
            )
        })
    }

    pub(super) fn release_inspected_synchronization_conflict(
        &self,
        root: &Path,
        owner: &RemoteReservation,
        step: &state::IntegrationStepEvidence,
    ) -> Result<(), RepositoryError> {
        state::with_transaction(self, root, |tx, id| {
            let record = owned(self, tx, id, owner)?;
            if state::integration_step_in_window(
                tx,
                record.id,
                step.window_number,
                step.intent.ordinal,
            )?
            .as_ref()
                != Some(step)
                || step.phase != state::IntegrationStepPhase::ConflictPending
            {
                return Err(state::recovery_required());
            }
            tx.execute(
                "UPDATE remote_operation_records SET phase='interrupted',outcome=NULL,cancel_requested=0 WHERE id=?1",
                [record.id],
            )
            .map_err(|_| state::recovery_required())?;
            Ok(())
        })
    }

    #[cfg(test)] // Window-zero form, used by the journal tests only.
    pub(super) fn begin_synchronization_integration_effect(
        &self,
        root: &Path,
        owner: &RemoteReservation,
        ordinal: u8,
        candidate_oid: Option<git2::Oid>,
    ) -> Result<(), RepositoryError> {
        self.begin_synchronization_integration_effect_in_window(
            root,
            owner,
            0,
            ordinal,
            candidate_oid,
        )
    }

    pub(super) fn begin_synchronization_integration_effect_in_window(
        &self,
        root: &Path,
        owner: &RemoteReservation,
        window_number: u32,
        ordinal: u8,
        candidate_oid: Option<git2::Oid>,
    ) -> Result<(), RepositoryError> {
        state::with_transaction(self, root, |tx, id| {
            let record = owned(self, tx, id, owner)?;
            if window_number == 0 {
                state::begin_integration_effect(tx, &record, ordinal, candidate_oid)
            } else {
                if record.cancel_requested || record.yield_requested {
                    return Err(state::recovery_required());
                }
                state::begin_integration_effect_in_window(
                    tx,
                    &record,
                    window_number,
                    ordinal,
                    candidate_oid,
                )
            }
        })
    }

    #[cfg(test)] // Window-zero form, used by the journal tests only.
    pub(super) fn observe_synchronization_integration_effect(
        &self,
        root: &Path,
        owner: &RemoteReservation,
        ordinal: u8,
        result_oid: git2::Oid,
        observed_tree_oid: git2::Oid,
    ) -> Result<(), RepositoryError> {
        self.observe_synchronization_integration_effect_in_window(
            root,
            owner,
            0,
            ordinal,
            result_oid,
            observed_tree_oid,
        )
    }

    pub(super) fn observe_synchronization_integration_effect_in_window(
        &self,
        root: &Path,
        owner: &RemoteReservation,
        window_number: u32,
        ordinal: u8,
        result_oid: git2::Oid,
        observed_tree_oid: git2::Oid,
    ) -> Result<(), RepositoryError> {
        state::with_transaction(self, root, |tx, id| {
            let record = owned(self, tx, id, owner)?;
            if window_number == 0 {
                state::observe_integration_effect(
                    tx,
                    &record,
                    ordinal,
                    result_oid,
                    observed_tree_oid,
                )
            } else {
                // Observation must remain durable even if cancellation arrived
                // after the effect. The next mutation boundary handles it.
                state::observe_integration_effect_in_window(
                    tx,
                    &record,
                    window_number,
                    ordinal,
                    result_oid,
                    observed_tree_oid,
                )
            }
        })
    }

    /// A conflict is observed after the Git effect and then releases only the
    /// active slot. The immutable operation/stage remains for explicit matching
    /// reconciliation; another synchronization cannot adopt it.
    #[cfg(test)] // Window-zero form, used by the journal tests only.
    pub(super) fn release_synchronization_conflict(
        &self,
        root: &Path,
        owner: &RemoteReservation,
        ordinal: u8,
        conflict_digest: [u8; 32],
    ) -> Result<(), RepositoryError> {
        self.release_synchronization_conflict_in_window(root, owner, 0, ordinal, conflict_digest)
    }

    pub(super) fn release_synchronization_conflict_in_window(
        &self,
        root: &Path,
        owner: &RemoteReservation,
        window_number: u32,
        ordinal: u8,
        conflict_digest: [u8; 32],
    ) -> Result<(), RepositoryError> {
        state::with_transaction(self, root, |tx, id| {
            let record = owned(self, tx, id, owner)?;
            if window_number == 0 {
                state::record_integration_conflict(tx, &record, ordinal, conflict_digest)?;
            } else {
                state::record_integration_conflict_in_window(
                    tx,
                    &record,
                    window_number,
                    ordinal,
                    conflict_digest,
                )?;
            }
            tx.execute(
                "UPDATE remote_operation_records SET phase='interrupted',outcome=NULL,cancel_requested=0,updated_at=max(updated_at,?2) WHERE id=?1 AND owner_epoch=?3",
                params![record.id, now(), owner.epoch],
            )
            .map_err(|_| state::recovery_required())?;
            Ok(())
        })
    }

    /// Ends this process's hold of the reservation of the synchronization
    /// `operation_id`, which stopped with an error that repeats, without
    /// ending the operation: the row is `interrupted`, so that it is listed
    /// as resumable and no longer excludes another synchronization. Its
    /// evidence, checkpoint and any reconciliation it owes are kept. The
    /// operation list then says why it stopped: failure code
    /// `repository_unavailable`, the repository's tree failing its check,
    /// and `detail`, the check's own words on what to fix (`operation
    /// resume` takes it up once that tree is repaired). A row
    /// that is not this process's, not holding the reservation or not past
    /// its first checkpoint is left as it is.
    pub(super) fn interrupt_stopped_synchronization(
        &self,
        root: &Path,
        operation_id: OperationId,
        detail: &str,
    ) -> Result<(), RepositoryError> {
        let holder = crate::repository::recovery::Holder::this_process();
        state::with_transaction(self, root, |tx, id| {
            let Some(record) = state::read_operation(tx, id, operation_id)? else {
                return Ok(());
            };
            if !is_sync(&record.target) || record.sync_checkpoint.is_none() {
                return Ok(());
            }
            let interrupted = tx.execute(
                "UPDATE remote_operation_records SET phase='interrupted',outcome='repository_unavailable',yield_requested=0,updated_at=max(updated_at,?2) WHERE id=?1 AND host=?3 AND pid=?4 AND phase IN ('reserved','advertising','persisting','fetch_prepared','fetch_observed','local_prepared','local_fast_forwarded','push_prepared','push_returned','push_verified','reconciling')",
                params![record.id, now(), holder.host, holder.pid],
            )
            .map_err(|_| state::recovery_required())?;
            if interrupted == 1 {
                let detail: String = detail.chars().take(1024).collect();
                tx.execute(
                    "INSERT OR REPLACE INTO remote_operation_failure_details(repository_id,operation_ulid,detail) VALUES(?1,?2,?3)",
                    params![id, operation_id.to_string(), detail],
                )
                .map_err(|_| state::recovery_required())?;
            }
            Ok(())
        })
    }

    /// Reacquisition is deliberately separate from ordinary restart: it proves
    /// the exact durable operation, target, generation and conflict digest.
    #[cfg(test)] // Window-zero form, used by the journal tests only.
    pub(super) fn reacquire_synchronization_conflict(
        &self,
        root: &Path,
        operation_id: OperationId,
        target: &RemoteOperationTarget,
        ordinal: u8,
        conflict_digest: [u8; 32],
    ) -> Result<RemoteReservationOutcome, RepositoryError> {
        self.reacquire_synchronization_conflict_in_window(
            root,
            operation_id,
            target,
            0,
            ordinal,
            conflict_digest,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(in super::super) fn reacquire_synchronization_conflict_in_window(
        &self,
        root: &Path,
        operation_id: OperationId,
        target: &RemoteOperationTarget,
        window_number: u32,
        ordinal: u8,
        conflict_digest: [u8; 32],
    ) -> Result<RemoteReservationOutcome, RepositoryError> {
        // A restart takes the row over: it records this process as the row's
        // holder, read before the registry transaction begins.
        let holder = crate::repository::recovery::Holder::this_process();
        state::with_transaction(self, root, |tx, id| {
            crate::repository::local_sync::record::require_no_pending(tx, id)?;
            let record = state::read_operation(tx, id, operation_id)?
                .ok_or_else(state::recovery_required)?;
            if &record.target != target
                || !is_sync(target)
                || !matches!(
                    record.phase,
                    RemoteOperationPhase::Interrupted | RemoteOperationPhase::Reconciling
                )
                || !current_or_carried(tx, id, &record)?
                || record.cancel_requested
            {
                return Err(state::recovery_required());
            }
            let step = state::integration_step_in_window(tx, record.id, window_number, ordinal)?
                .ok_or_else(state::recovery_required)?;
            if !matches!(
                step.phase,
                state::IntegrationStepPhase::ConflictPending
                    | state::IntegrationStepPhase::ResolutionPrepared
                    | state::IntegrationStepPhase::CommitPrepared
                    | state::IntegrationStepPhase::Applied
            ) || step.conflict_digest != Some(conflict_digest)
            {
                return Err(state::recovery_required());
            }
            if state::read_operation_rows(tx, id, true)?
                .iter()
                .any(|other| other.id != record.id)
            {
                return Ok(RemoteReservationOutcome::Busy);
            }
            let epoch = record
                .owner_epoch
                .checked_add(1)
                .ok_or_else(state::recovery_required)?;
            tx.execute(
                "UPDATE remote_operation_records SET phase='reconciling',reconciliation_required=1,completed_step=NULL,yield_requested=0,owner_epoch=?2,updated_at=max(updated_at,?3),host=?4,pid=?5,installation=(SELECT id FROM registry_installation),pid_started=?6 WHERE id=?1",
                params![record.id, epoch, now(), holder.host, holder.pid, holder.pid_started],
            )
            .map_err(|_| state::recovery_required())?;
            let reacquired = state::read_operation(tx, id, operation_id)?
                .ok_or_else(state::recovery_required)?;
            Ok(RemoteReservationOutcome::Reserved(token(
                self,
                id,
                &reacquired,
            )))
        })
    }

    /// Release only local execution ownership after verified metadata/sentinel
    /// retirement. Retain the original synchronization and frozen child evidence
    /// for explicit re-fetch/publication reconciliation, never published authority.
    pub(super) fn finalize_synchronization_resolution(
        &self,
        root: &Path,
        owner: &RemoteReservation,
        attempt: OperationId,
        checkpoint: git2::Oid,
    ) -> Result<(), RepositoryError> {
        state::with_transaction(self, root, |tx, id| {
            let record = owned(self, tx, id, owner)?;
            let (step, candidate, phase, _, _, _) =
                state::resolution_candidate_for_attempt(tx, &record, attempt)?
                    .ok_or_else(state::recovery_required)?;
            let artifact = state::resolution_index_artifact(tx, &record, attempt)?
                .ok_or_else(state::recovery_required)?;
            if record.phase != RemoteOperationPhase::Reconciling
                || !record.reconciliation_required
                || record.authority.is_some()
                || phase != "applied"
                || candidate != checkpoint
                || step.phase != state::IntegrationStepPhase::Applied
                || step.result_oid != Some(checkpoint)
                || artifact.phase != "released"
                || artifact.ref_phase != "observed"
            {
                return Err(state::recovery_required());
            }
            // Like both conflict releases, completion consumes a cancellation
            // requested while this owner ran: left set, the next restart would
            // end the operation with its resolution commit unpublished.
            tx.execute(
                "UPDATE remote_operation_records SET phase='interrupted',outcome=NULL,cancel_requested=0,updated_at=max(updated_at,?2) WHERE id=?1 AND owner_epoch=?3",
                params![record.id, now(), owner.epoch],
            ).map_err(|_| state::recovery_required())?;
            Ok(())
        })
    }

    pub(super) fn prepare_synchronization_identity_confirmation(
        &self,
        root: &Path,
        owner: &RemoteReservation,
        intent: &state::IdentityConfirmationIntent,
    ) -> Result<(), RepositoryError> {
        state::with_transaction(self, root, |tx, id| {
            let record = owned(self, tx, id, owner)?;
            state::prepare_identity_confirmation(tx, &record, intent)
        })
    }

    #[cfg(test)] // Window-zero form, used by the journal tests only.
    pub(super) fn prepare_synchronization_resolution_attempt(
        &self,
        root: &Path,
        owner: &RemoteReservation,
        intent: &state::ResolutionAttemptIntent,
        paths: &[state::ResolutionPathIntent],
    ) -> Result<(), RepositoryError> {
        self.prepare_synchronization_resolution_attempt_in_window(root, owner, 0, intent, paths)
            .map(|_| ())
    }

    pub(super) fn prepare_synchronization_resolution_attempt_in_window(
        &self,
        root: &Path,
        owner: &RemoteReservation,
        window_number: u32,
        intent: &state::ResolutionAttemptIntent,
        paths: &[state::ResolutionPathIntent],
    ) -> Result<(i64, i32), RepositoryError> {
        state::with_transaction(self, root, |tx, id| {
            let record = owned(self, tx, id, owner)?;
            state::prepare_resolution_attempt_in_window(tx, &record, window_number, intent, paths)
        })
    }

    pub(super) fn prepare_synchronization_ref_log_artifact(
        &self,
        root: &Path,
        owner: &RemoteReservation,
        attempt: OperationId,
        role: &str,
        artifact: &state::ResolutionRefLogArtifact,
    ) -> Result<(), RepositoryError> {
        state::with_transaction(self, root, |tx, id| {
            let record = owned(self, tx, id, owner)?;
            state::prepare_resolution_ref_log_artifact(tx, &record, attempt, role, artifact)
        })
    }

    pub(super) fn prepare_synchronization_index_artifact(
        &self,
        root: &Path,
        owner: &RemoteReservation,
        attempt: OperationId,
        artifact: &state::ResolutionIndexArtifact,
    ) -> Result<(), RepositoryError> {
        state::with_transaction(self, root, |tx, id| {
            let record = owned(self, tx, id, owner)?;
            state::prepare_resolution_index_artifact(tx, &record, attempt, artifact)
        })
    }

    pub(super) fn prepare_synchronization_index_output(
        &self,
        root: &Path,
        owner: &RemoteReservation,
        attempt: OperationId,
        output: (u64, u64, [u8; 32]),
    ) -> Result<(), RepositoryError> {
        state::with_transaction(self, root, |tx, id| {
            let record = owned(self, tx, id, owner)?;
            state::prepare_resolution_index_output(tx, &record, attempt, output)
        })
    }

    pub(super) fn advance_synchronization_resolution_ref_effect(
        &self,
        root: &Path,
        owner: &RemoteReservation,
        attempt: OperationId,
        next: &str,
    ) -> Result<(), RepositoryError> {
        state::with_transaction(self, root, |tx, id| {
            let record = owned(self, tx, id, owner)?;
            state::advance_resolution_ref_effect(tx, &record, attempt, next)
        })
    }

    pub(super) fn advance_synchronization_index_artifact(
        &self,
        root: &Path,
        owner: &RemoteReservation,
        attempt: OperationId,
        next: &str,
    ) -> Result<(), RepositoryError> {
        state::with_transaction(self, root, |tx, id| {
            let record = owned(self, tx, id, owner)?;
            state::advance_resolution_index_artifact(tx, &record, attempt, next)
        })
    }

    pub(super) fn begin_synchronization_resolution_path_effects(
        &self,
        root: &Path,
        owner: &RemoteReservation,
        attempt: OperationId,
    ) -> Result<(), RepositoryError> {
        state::with_transaction(self, root, |tx, id| {
            let record = owned(self, tx, id, owner)?;
            state::begin_resolution_path_effects(tx, &record, attempt)
        })
    }

    pub(super) fn observe_synchronization_resolution_path_effect(
        &self,
        root: &Path,
        owner: &RemoteReservation,
        attempt: OperationId,
        ordinal: u32,
    ) -> Result<(), RepositoryError> {
        state::with_transaction(self, root, |tx, id| {
            let record = owned(self, tx, id, owner)?;
            state::observe_resolution_path_effect(tx, &record, attempt, ordinal)
        })
    }

    pub(super) fn prepare_synchronization_resolution_candidate(
        &self,
        root: &Path,
        owner: &RemoteReservation,
        attempt: OperationId,
        candidate_oid: git2::Oid,
    ) -> Result<(), RepositoryError> {
        state::with_transaction(self, root, |tx, id| {
            let record = owned(self, tx, id, owner)?;
            state::prepare_resolution_candidate(tx, &record, attempt, candidate_oid)
        })
    }

    pub(super) fn observe_synchronization_resolution_checkpoint(
        &self,
        root: &Path,
        owner: &RemoteReservation,
        attempt: OperationId,
        checkpoint_oid: git2::Oid,
        observed_tree_oid: git2::Oid,
    ) -> Result<(), RepositoryError> {
        state::with_transaction(self, root, |tx, id| {
            let record = owned(self, tx, id, owner)?;
            state::observe_resolution_checkpoint(
                tx,
                &record,
                attempt,
                checkpoint_oid,
                observed_tree_oid,
            )
        })
    }

    pub(super) fn begin_synchronization_identity_confirmation_effect(
        &self,
        root: &Path,
        owner: &RemoteReservation,
        confirmation: OperationId,
    ) -> Result<(), RepositoryError> {
        state::with_transaction(self, root, |tx, id| {
            let record = owned(self, tx, id, owner)?;
            state::begin_identity_confirmation_effect(tx, &record, confirmation)
        })
    }

    pub(super) fn observe_synchronization_identity_confirmation_effect(
        &self,
        root: &Path,
        owner: &RemoteReservation,
        confirmation: OperationId,
        applied_configuration_digest: [u8; 32],
    ) -> Result<(), RepositoryError> {
        state::with_transaction(self, root, |tx, id| {
            let record = owned(self, tx, id, owner)?;
            state::observe_identity_confirmation_effect(
                tx,
                &record,
                confirmation,
                applied_configuration_digest,
            )
        })
    }

    /// Records a completed ordered merge after the child step has durably
    /// observed its guarded ref transition. Unlike a fast-forward, the merge
    /// application has its own child intent/effect journal rather than the
    /// legacy before-local-update safe point.
    pub(super) fn checkpoint_synchronization_merge_applied(
        &self,
        root: &Path,
        owner: &RemoteReservation,
        evidence: &state::SynchronizationEvidence,
    ) -> Result<RemoteSafePointOutcome, RepositoryError> {
        state::with_transaction(self, root, |tx, id| {
            let record = owned(self, tx, id, owner)?;
            use state::SynchronizationCheckpoint as C;
            let window = state::latest_integration_window(tx, &record)?;
            let ordinal = u8::from(record.target.context_ref().is_some());
            let applied = state::integration_step_in_window(tx, record.id, window.number, ordinal)?
                .is_some_and(|step| {
                    step.phase == state::IntegrationStepPhase::Applied
                        && step.result_oid == evidence.local_oid
                });
            if state::latest_publication_attempt(tx, &record)?
                .is_some_and(|attempt| attempt.phase == state::PublicationPhase::Open)
            {
                // The legacy checkpoint and local OID stay frozen behind the
                // old Push intent. The applied child stage is the durable
                // record; binding the publication candidate rechecks it.
                if !is_sync(&record.target)
                    || record.reconciliation_required
                    || record.authority.is_some()
                    || !applied
                    || evidence.expected_oid != record.sync_evidence.expected_oid
                {
                    return Err(state::recovery_required());
                }
                return Ok(if record.cancel_requested || record.yield_requested {
                    acknowledge(
                        tx,
                        &record,
                        record
                            .completed_step
                            .unwrap_or(RemoteOperationSafePoint::BeforeFetch),
                    )?
                } else {
                    RemoteSafePointOutcome::Continue
                });
            }
            if !is_sync(&record.target)
                || record.reconciliation_required
                || !matches!(
                    record.sync_checkpoint,
                    Some(C::FetchObserved | C::LocalFastForwarded)
                )
                || record.sync_evidence.push_oid.is_some()
                || !applied
                || evidence.expected_oid != record.sync_evidence.expected_oid
                || evidence.local_oid.is_none()
            {
                return Err(state::recovery_required());
            }
            tx.execute(
                "UPDATE remote_operation_records SET phase='local_fast_forwarded',sync_checkpoint='local_fast_forwarded',local_oid=?2,tracking_oid=?3,primary_tracking_oid=?4,updated_at=max(updated_at,?5) WHERE id=?1",
                params![record.id,evidence.local_oid.map(|oid|oid.to_string()),evidence.tracking_oid.map(|oid|oid.to_string()),evidence.primary_tracking_oid.map(|oid|oid.to_string()),now()],
            ).map_err(|_| state::recovery_required())?;
            Ok(RemoteSafePointOutcome::Continue)
        })
    }

    pub(crate) fn checkpoint_synchronization(
        &self,
        root: &Path,
        owner: &RemoteReservation,
        checkpoint: state::SynchronizationCheckpoint,
        evidence: &state::SynchronizationEvidence,
    ) -> Result<RemoteSafePointOutcome, RepositoryError> {
        use state::SynchronizationCheckpoint as C;
        state::with_transaction(self, root, |tx, id| {
            let record = owned(self, tx, id, owner)?;
            // Once a publication attempt exists the legacy envelope is frozen:
            // no legacy checkpoint may move it, even with unchanged evidence.
            if !is_sync(&record.target)
                || record.authority.is_some()
                || record.reconciliation_required
                || state::latest_publication_attempt(tx, &record)?.is_some()
            {
                return Err(state::recovery_required());
            }
            let valid = match checkpoint {
                C::FetchPrepared => record.sync_checkpoint.is_none(),
                C::FetchObserved | C::DiscoveryPending => false, // only atomic batch/classification writes
                C::LocalPrepared => record.sync_checkpoint == Some(C::FetchObserved),
                C::LocalFastForwarded => {
                    record.sync_checkpoint == Some(C::LocalPrepared)
                        && record.completed_step
                            == Some(RemoteOperationSafePoint::BeforeLocalUpdate)
                }
                C::PushPrepared => matches!(
                    record.sync_checkpoint,
                    Some(C::FetchObserved | C::LocalFastForwarded)
                ),
                C::PushReturned => {
                    record.sync_checkpoint == Some(C::PushPrepared)
                        && record.completed_step == Some(RemoteOperationSafePoint::BeforePush)
                }
                C::PushVerified => matches!(
                    record.sync_checkpoint,
                    Some(
                        C::FetchObserved
                            | C::LocalFastForwarded
                            | C::PushPrepared
                            | C::PushReturned
                    )
                ),
            };
            if !valid {
                return Err(state::recovery_required());
            }
            let previous = &record.sync_evidence;
            if previous.expected_oid.is_some() && previous.expected_oid != evidence.expected_oid
                || previous.push_oid.is_some() && previous.push_oid != evidence.push_oid
                || previous.local_oid.is_some()
                    && previous.local_oid != evidence.local_oid
                    && !(checkpoint == C::LocalPrepared
                        && previous.local_oid == previous.expected_oid)
                || checkpoint != C::FetchPrepared
                    && (evidence.expected_oid.is_none()
                        || evidence.local_oid.is_none()
                        || (evidence.primary_tracking_oid.is_none()
                            && !(record.target.action()
                                == RemoteOperationAction::SynchronizePrimary
                                && matches!(
                                    checkpoint,
                                    C::PushPrepared | C::PushReturned | C::PushVerified
                                ))))
                || matches!(
                    checkpoint,
                    C::PushPrepared | C::PushReturned | C::PushVerified
                ) && (evidence.push_oid.is_none() || evidence.local_oid != evidence.push_oid)
                || checkpoint == C::PushVerified
                    && evidence.push_advertised_oid != evidence.push_oid
                || checkpoint == C::FetchPrepared
                    && (evidence.push_oid.is_some() || evidence.push_advertised_oid.is_some())
            {
                return Err(state::recovery_required());
            }
            let record_id = record.id;
            let write = || {
                tx.execute("UPDATE remote_operation_records SET phase=?2,sync_checkpoint=?2,expected_oid=?3,local_oid=?4,tracking_oid=?5,primary_tracking_oid=?6,push_oid=?7,push_advertised_oid=?8,updated_at=max(updated_at,?9) WHERE id=?1",
                    params![record_id,checkpoint.name(),evidence.expected_oid.map(|v|v.to_string()),evidence.local_oid.map(|v|v.to_string()),evidence.tracking_oid.map(|v|v.to_string()),evidence.primary_tracking_oid.map(|v|v.to_string()),evidence.push_oid.map(|v|v.to_string()),evidence.push_advertised_oid.map(|v|v.to_string()),now()]).map_err(|_| state::recovery_required())
            };
            // That the push returned is an effect that has happened, and
            // is recorded before a requested cancellation or yield is
            // acknowledged: the operation may then end, and its row says
            // the remote took its push. Every other checkpoint is an
            // intent or a local step, and a request is honored before it
            // is written.
            let record = if checkpoint == C::PushReturned {
                write()?;
                state::read_operation(tx, id, owner.operation_id)?
                    .ok_or_else(state::recovery_required)?
            } else {
                record
            };
            if let Some(point) = record.completed_step {
                let decision = acknowledge(tx, &record, point)?;
                if decision != RemoteSafePointOutcome::Continue {
                    return Ok(decision);
                }
            } else if record.cancel_requested || record.yield_requested {
                return acknowledge(tx, &record, RemoteOperationSafePoint::BeforeFetch);
            }
            if checkpoint != C::PushReturned {
                write()?;
            }
            if checkpoint == C::PushVerified {
                state::consume_retirement_on_publication(tx, &record)?;
            }
            Ok(RemoteSafePointOutcome::Continue)
        })
    }

    /// Explicit restart fences the old executor but retains every unproved effect.
    /// An ordinary duplicate and any authoritative outcome can never get a token.
    pub(crate) fn restart_remote_synchronization(
        &self,
        root: &Path,
        operation_id: OperationId,
        target: &RemoteOperationTarget,
    ) -> Result<RemoteReservationOutcome, RepositoryError> {
        self.restart_synchronization_guarded(root, operation_id, target, None)
    }
    /// The restart of a promotion's or a closure's child, which takes up its
    /// own row: answered at once, with no wait, as a synchronization's
    /// restart is.
    pub(in super::super) fn restart_promotion_child(
        &self,
        root: &Path,
        operation_id: OperationId,
        target: &RemoteOperationTarget,
        execution: &crate::repository::promotion::record::ChildExecution,
    ) -> Result<RemoteReservationOutcome, RepositoryError> {
        self.restart_synchronization_guarded(root, operation_id, target, Some(execution))
    }
    fn restart_synchronization_guarded(
        &self,
        root: &Path,
        operation_id: OperationId,
        target: &RemoteOperationTarget,
        execution: Option<&crate::repository::promotion::record::ChildExecution>,
    ) -> Result<RemoteReservationOutcome, RepositoryError> {
        // A restart takes the row over: it records this process as the row's
        // holder, read before the registry transaction begins.
        let holder = crate::repository::recovery::Holder::this_process();
        state::with_transaction(self, root, |tx, id| {
            if let Some(execution) = execution {
                execution.validate(tx, id, operation_id)?;
            }
            let record = state::read_operation(tx, id, operation_id)?
                .ok_or_else(state::recovery_required)?;
            if &record.target != target || !is_sync(target) {
                return Err(mismatch());
            }
            crate::repository::promotion::record::validate_remote_identity(
                tx,
                id,
                operation_id,
                target,
                record.priority,
            )?;
            if record.authority.is_some() {
                validate_index_identity(tx, id, &record)?;
            } else if tx
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM operation_records WHERE operation_ulid=?1)",
                    [operation_id.to_string()],
                    |row| row.get::<_, bool>(0),
                )
                .map_err(|_| state::recovery_required())?
            {
                return Err(mismatch());
            }
            if record.authority.is_some() || record.phase == RemoteOperationPhase::Cancelled {
                return Ok(RemoteReservationOutcome::Replay(record.into()));
            }
            if closure_holds_context(tx, id, target, execution, operation_id)? {
                return Ok(RemoteReservationOutcome::Busy);
            }
            let foreign_conflict: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM remote_integration_steps step JOIN remote_operation_records operation ON operation.id=step.operation_record_id WHERE operation.repository_id=?1 AND operation.id!=?2 AND step.phase IN ('conflict_pending','resolution_prepared','commit_prepared') AND NOT EXISTS(SELECT 1 FROM remote_conflict_give_ups given_up WHERE given_up.operation_ulid=operation.operation_ulid AND given_up.window_number=step.window_number AND given_up.ordinal=step.ordinal))",
                params![id, record.id], |row| row.get(0),
            ).map_err(|_| state::recovery_required())?;
            if foreign_conflict {
                return Err(state::recovery_required());
            }
            crate::repository::recovery::require_no_pending_local(
                tx,
                id,
                &crate::repository::recovery::CallScope::of_remote(target),
            )?;
            if !current_or_carried(tx, id, &record)?
                || record.sync_checkpoint.is_none()
                    && record.completed_step == Some(RemoteOperationSafePoint::BeforeLocalMutation)
            {
                return Err(state::recovery_required());
            }
            if state::read_operation_rows(tx, id, true)?
                .iter()
                .any(|other| other.id != record.id)
            {
                return Ok(RemoteReservationOutcome::Busy);
            }
            if record.cancel_requested {
                acknowledge(
                    tx,
                    &record,
                    record
                        .completed_step
                        .unwrap_or(RemoteOperationSafePoint::BeforeFetch),
                )?;
                return Ok(RemoteReservationOutcome::Replay(
                    state::read_operation(tx, id, operation_id)?
                        .ok_or_else(state::recovery_required)?
                        .into(),
                ));
            }
            let epoch = record
                .owner_epoch
                .checked_add(1)
                .ok_or_else(state::recovery_required)?;
            tx.execute("UPDATE remote_operation_records SET phase='reconciling',reconciliation_required=1,completed_step=NULL,outcome=NULL,yield_requested=0,owner_epoch=?2,updated_at=max(updated_at,?3),host=?4,pid=?5,installation=(SELECT id FROM registry_installation),pid_started=?6 WHERE id=?1",params![record.id,epoch,now(),holder.host,holder.pid,holder.pid_started]).map_err(|_| state::recovery_required())?;
            tx.execute(
                "DELETE FROM remote_operation_failure_details WHERE repository_id=?1 AND operation_ulid=?2",
                params![id, operation_id.to_string()],
            )
            .map_err(|_| state::recovery_required())?;
            let record = state::read_operation(tx, id, operation_id)?
                .ok_or_else(state::recovery_required)?;
            Ok(RemoteReservationOutcome::Reserved(token(self, id, &record)))
        })
    }

    /// Caller must freshly prove identity, cleanliness, actual ref/worktree OIDs,
    /// complete Fetch and independent Push advertisement/ancestry. Neither a fresh
    /// Fetch nor the old push intent by itself authorizes another push.
    pub(crate) fn reconcile_synchronization(
        &self,
        root: &Path,
        owner: &RemoteReservation,
        local_oid: git2::Oid,
        worktree_oid: git2::Oid,
        push_advertised_oid: Option<git2::Oid>,
        push_is_ancestor: bool,
    ) -> Result<RemoteSafePointOutcome, RepositoryError> {
        use state::SynchronizationCheckpoint as C;
        state::with_transaction(self, root, |tx, id| {
            let record = owned(self, tx, id, owner)?;
            if !is_sync(&record.target)
                || !record.reconciliation_required
                || record.phase != RemoteOperationPhase::Reconciling
                || record.completed_step != Some(RemoteOperationSafePoint::AfterFetch)
                || local_oid != worktree_oid
                // A frozen legacy envelope is reconciled only through its
                // append-only publication attempts.
                || state::latest_publication_attempt(tx, &record)?.is_some()
            {
                return Err(state::recovery_required());
            }
            let evidence = &record.sync_evidence;
            let candidate = evidence.push_oid.or(evidence.local_oid);
            if push_is_ancestor
                && (push_advertised_oid.is_none() || push_advertised_oid == candidate)
            {
                return Err(state::recovery_required());
            }
            // No effect was prepared: actual graph planning remains Task 4's job.
            // Before any effect was prepared, a row that never recorded where
            // the operation began (a restart skips `FetchPrepared`) began at
            // the local tip proved here. Recording it keeps the row and the
            // evidence read back from it agreeing for every later checkpoint.
            let before_effect = matches!(
                record.sync_checkpoint,
                None | Some(C::FetchPrepared | C::FetchObserved)
            );
            let (checkpoint, phase) = if before_effect {
                if evidence
                    .expected_oid
                    .is_some_and(|expected| expected != local_oid)
                {
                    return Err(state::recovery_required());
                }
                (C::FetchObserved, "fetch_observed")
            } else {
                let candidate = candidate.ok_or_else(state::recovery_required)?;
                if local_oid != candidate {
                    if record.sync_checkpoint == Some(C::LocalPrepared)
                        && evidence.expected_oid == Some(local_oid)
                    {
                        (C::FetchObserved, "fetch_observed")
                    } else {
                        return Err(state::recovery_required());
                    }
                } else if evidence.push_oid.is_some() {
                    if record.sync_checkpoint == Some(C::PushVerified)
                        && push_advertised_oid != Some(candidate)
                    {
                        return Err(state::recovery_required());
                    }
                    if push_advertised_oid == Some(candidate) {
                        (C::PushVerified, "push_verified")
                    } else if (push_advertised_oid.is_some() && push_is_ancestor)
                        || (push_advertised_oid.is_none()
                            && evidence.push_advertised_oid.is_none()
                            && !push_is_ancestor)
                    {
                        (C::PushPrepared, "push_prepared")
                    } else {
                        return Err(state::recovery_required());
                    }
                } else {
                    (C::LocalFastForwarded, "local_fast_forwarded")
                }
            };
            let decision = acknowledge(tx, &record, RemoteOperationSafePoint::AfterFetch)?;
            if decision != RemoteSafePointOutcome::Continue {
                return Ok(decision);
            }
            tx.execute("UPDATE remote_operation_records SET phase=?2,sync_checkpoint=?3,reconciliation_required=0,local_oid=?4,push_advertised_oid=?5,expected_oid=CASE WHEN ?6 THEN COALESCE(expected_oid,?4) ELSE expected_oid END WHERE id=?1",
                params![record.id,phase,checkpoint.name(),local_oid.to_string(),push_advertised_oid.map(|v|v.to_string()),before_effect]).map_err(|_|state::recovery_required())?;
            if checkpoint == C::PushVerified {
                state::consume_retirement_on_publication(tx, &record)?;
            }
            Ok(RemoteSafePointOutcome::Continue)
        })
    }

    /// Whether the operation `owner` holds is pull-only: what its row's
    /// INSERT stored (R-11), never the configuration as it is now.
    pub(crate) fn synchronization_pull_only(
        &self,
        root: &Path,
        owner: &RemoteReservation,
    ) -> Result<bool, RepositoryError> {
        state::with_transaction(self, root, |tx, id| {
            let record = owned(self, tx, id, owner)?;
            state::read_pull_only(tx, record.id)
        })
    }

    /// Read the newest publication intent under ownership. The legacy Push
    /// intent and every earlier attempt are immutable history.
    pub(crate) fn synchronization_publication_intent(
        &self,
        root: &Path,
        owner: &RemoteReservation,
    ) -> Result<PublicationIntent, RepositoryError> {
        state::with_transaction(self, root, |tx, id| {
            let record = owned(self, tx, id, owner)?;
            if !is_sync(&record.target) {
                return Err(state::recovery_required());
            }
            publication_intent(tx, &record)
        })
    }

    /// Reconcile the newest immutable push intent against fresh, independent
    /// Push-direction evidence and leave restart reconciliation.
    ///
    /// The caller must have completed Fetch, proved the target clean at
    /// `local_oid`, and computed `relation` from a receive-pack advertisement
    /// and actual ancestry. An intent that is equal-and-current stays on the
    /// legacy route; everything else appends one open publication attempt that
    /// records the fixed disposition. Nothing here rewrites `push_oid`, an
    /// earlier attempt, the legacy checkpoint or the legacy local OID, and
    /// nothing authorizes a push: the new attempt has no candidate yet.
    pub(crate) fn settle_synchronization_publication(
        &self,
        root: &Path,
        owner: &RemoteReservation,
        settlement: &PublicationSettlement,
    ) -> Result<RemoteSafePointOutcome, RepositoryError> {
        use state::PublicationDisposition as D;
        use state::SynchronizationCheckpoint as C;
        enum Action {
            Resume,
            Verify,
            Open(git2::Oid, D),
        }
        state::with_transaction(self, root, |tx, id| {
            let record = owned(self, tx, id, owner)?;
            let Some(checkpoint) = record.sync_checkpoint else {
                return Err(state::recovery_required());
            };
            if !is_sync(&record.target)
                || !record.reconciliation_required
                || record.phase != RemoteOperationPhase::Reconciling
                || record.completed_step != Some(RemoteOperationSafePoint::AfterFetch)
                || record.authority.is_some()
                || record.sync_evidence.push_oid.is_none()
                || !matches!(
                    checkpoint,
                    C::PushPrepared | C::PushReturned | C::PushVerified
                )
                || publication_intent(tx, &record)? != settlement.intent
            {
                return Err(state::recovery_required());
            }
            let window = state::latest_integration_window(tx, &record)?;
            let ordinal = u8::from(record.target.context_ref().is_some());
            let last = state::integration_step_in_window(tx, record.id, window.number, ordinal)?
                .filter(|step| step.phase == state::IntegrationStepPhase::Applied);
            let last_result = last.as_ref().and_then(|step| step.result_oid);
            let released = match &last {
                Some(step) => state::integration_resolution_released(tx, &record, step)?,
                None => false,
            };
            let local = settlement.local_oid;
            let action = match settlement.intent {
                PublicationIntent::None => return Err(state::recovery_required()),
                PublicationIntent::Open => {
                    let attempt = state::latest_publication_attempt(tx, &record)?
                        .ok_or_else(state::recovery_required)?;
                    if settlement.relation.is_some()
                        || !(last_result == Some(local)
                            || (attempt.local_oid == local && !settlement.continuation)
                            || (settlement.continuation && released))
                    {
                        return Err(state::recovery_required());
                    }
                    Action::Resume
                }
                PublicationIntent::Verified(candidate) => {
                    if local != candidate
                        || settlement.relation != Some(PushIntentRelation::Equal)
                        || settlement.advertised_oid != Some(candidate)
                    {
                        return Err(state::recovery_required());
                    }
                    Action::Resume
                }
                PublicationIntent::Legacy(intent) | PublicationIntent::Attempt(intent) => {
                    let legacy = matches!(settlement.intent, PublicationIntent::Legacy(_));
                    let current = local == intent;
                    let relation = settlement.relation.ok_or_else(state::recovery_required)?;
                    if (current && settlement.continuation)
                        || (!current
                            && !(settlement.continuation
                                && released
                                && last_result == Some(intent)))
                        || (relation == PushIntentRelation::Absent)
                            != settlement.advertised_oid.is_none()
                        || (relation == PushIntentRelation::Equal)
                            != (settlement.advertised_oid == Some(intent))
                        || (legacy && checkpoint == C::PushVerified)
                    {
                        return Err(state::recovery_required());
                    }
                    match relation {
                        // An equal, behind or never-advertised intent that is
                        // still HEAD stays on the unchanged legacy route.
                        PushIntentRelation::Equal if current && legacy => {
                            return Err(state::recovery_required());
                        }
                        PushIntentRelation::Equal if current => Action::Verify,
                        PushIntentRelation::Equal => Action::Open(intent, D::Accepted),
                        PushIntentRelation::Behind if current && legacy => {
                            return Err(state::recovery_required());
                        }
                        PushIntentRelation::Behind => Action::Open(intent, D::NotAccepted),
                        PushIntentRelation::Ahead => Action::Open(intent, D::Contained),
                        PushIntentRelation::Diverged => Action::Open(intent, D::Displaced),
                        PushIntentRelation::Absent => {
                            // Absence after any recorded advertisement is
                            // remote deletion and is never recreated here.
                            if (current && legacy)
                                || state::publication_advertisement_recorded(tx, &record)?
                            {
                                return Err(state::recovery_required());
                            }
                            Action::Open(intent, D::NotAccepted)
                        }
                    }
                }
            };
            let decision = acknowledge(tx, &record, RemoteOperationSafePoint::AfterFetch)?;
            if decision != RemoteSafePointOutcome::Continue {
                return Ok(decision);
            }
            match action {
                Action::Resume => {}
                Action::Verify => {
                    state::advance_publication_attempt(
                        tx,
                        &record,
                        state::PublicationPhase::Verified,
                        settlement.advertised_oid,
                    )?;
                }
                Action::Open(previous, disposition) => {
                    state::open_publication_attempt(
                        tx,
                        &record,
                        previous,
                        settlement.advertised_oid,
                        disposition,
                        local,
                    )?;
                }
            }
            // Leave reconciliation without moving the frozen legacy checkpoint,
            // push intent or local OID.
            tx.execute(
                "UPDATE remote_operation_records SET phase=?2,reconciliation_required=0,updated_at=max(updated_at,?3) WHERE id=?1",
                params![record.id, checkpoint.name(), now()],
            )
            .map_err(|_| state::recovery_required())?;
            Ok(RemoteSafePointOutcome::Continue)
        })
    }

    /// Durable push intent of the open attempt, written BEFORE any push effect.
    /// With `verified`, the fresh Push advertisement already equals the
    /// candidate and no push will follow.
    pub(crate) fn prepare_synchronization_publication(
        &self,
        root: &Path,
        owner: &RemoteReservation,
        candidate: git2::Oid,
        advertised_oid: Option<git2::Oid>,
        verified: bool,
    ) -> Result<RemoteSafePointOutcome, RepositoryError> {
        state::with_transaction(self, root, |tx, id| {
            let record = owned(self, tx, id, owner)?;
            // An endpoint that advertised this target before and now advertises
            // nothing was deleted remotely; publication never recreates it.
            if !is_sync(&record.target)
                || record.reconciliation_required
                || (advertised_oid.is_none()
                    && state::publication_advertisement_recorded(tx, &record)?)
            {
                return Err(state::recovery_required());
            }
            if let Some(point) = record.completed_step {
                let decision = acknowledge(tx, &record, point)?;
                if decision != RemoteSafePointOutcome::Continue {
                    return Ok(decision);
                }
            } else if record.cancel_requested || record.yield_requested {
                return acknowledge(tx, &record, RemoteOperationSafePoint::BeforeFetch);
            }
            state::bind_publication_candidate(tx, &record, candidate, advertised_oid, verified)?;
            Ok(RemoteSafePointOutcome::Continue)
        })
    }

    /// Published or AlreadyCurrent for the verified newest attempt, derived
    /// only from stored evidence so it is identical before and after a restart.
    pub(crate) fn synchronization_publication_authority(
        &self,
        root: &Path,
        owner: &RemoteReservation,
    ) -> Result<state::SynchronizationAuthority, RepositoryError> {
        state::with_transaction(self, root, |tx, id| {
            let record = owned(self, tx, id, owner)?;
            if !is_sync(&record.target) {
                return Err(state::recovery_required());
            }
            state::publication_authority(tx, &record)
        })
    }

    /// Forward-only observation of the newest attempt's own push.
    pub(crate) fn advance_synchronization_publication(
        &self,
        root: &Path,
        owner: &RemoteReservation,
        phase: state::PublicationPhase,
        advertised_oid: Option<git2::Oid>,
    ) -> Result<RemoteSafePointOutcome, RepositoryError> {
        state::with_transaction(self, root, |tx, id| {
            let record = owned(self, tx, id, owner)?;
            if !is_sync(&record.target)
                || record.reconciliation_required
                || (phase == state::PublicationPhase::Returned
                    && record.completed_step != Some(RemoteOperationSafePoint::BeforePush))
            {
                return Err(state::recovery_required());
            }
            if let Some(point) = record.completed_step {
                let decision = acknowledge(tx, &record, point)?;
                if decision != RemoteSafePointOutcome::Continue {
                    return Ok(decision);
                }
            }
            state::advance_publication_attempt(tx, &record, phase, advertised_oid)?;
            Ok(RemoteSafePointOutcome::Continue)
        })
    }

    /// Record this operation's own merge metadata digests in the same fenced
    /// step that just produced them. Later retirement accepts nothing else.
    pub(super) fn record_synchronization_merge_metadata(
        &self,
        root: &Path,
        owner: &RemoteReservation,
        window_number: u32,
        ordinal: u8,
        digests: [Option<[u8; 32]>; 3],
    ) -> Result<(), RepositoryError> {
        state::with_transaction(self, root, |tx, id| {
            let record = owned(self, tx, id, owner)?;
            state::record_integration_merge_metadata(tx, &record, window_number, ordinal, digests)
        })
    }

    /// Record the digest of each conflicted path's worktree file as the merge
    /// just installed it, in the step that installed it.
    pub(super) fn record_synchronization_written_paths(
        &self,
        root: &Path,
        owner: &RemoteReservation,
        window_number: u32,
        ordinal: u8,
        paths: &[(Vec<u8>, [u8; 32])],
    ) -> Result<(), RepositoryError> {
        state::with_transaction(self, root, |tx, id| {
            let record = owned(self, tx, id, owner)?;
            state::record_conflict_written_paths(tx, &record, window_number, ordinal, paths)
        })
    }

    pub(super) fn synchronization_merge_metadata(
        &self,
        root: &Path,
        owner: &RemoteReservation,
        step: &state::IntegrationStepEvidence,
    ) -> Result<Option<state::MergeMetadataEvidence>, RepositoryError> {
        state::with_transaction(self, root, |tx, id| {
            let record = owned(self, tx, id, owner)?;
            state::integration_merge_metadata(tx, &record, step.window_number, step.intent.ordinal)
        })
    }

    pub(super) fn advance_synchronization_merge_metadata(
        &self,
        root: &Path,
        owner: &RemoteReservation,
        step: &state::IntegrationStepEvidence,
        phase: &str,
    ) -> Result<(), RepositoryError> {
        state::with_transaction(self, root, |tx, id| {
            let record = owned(self, tx, id, owner)?;
            if record.cancel_requested || record.yield_requested || !record.reconciliation_required
            {
                return Err(state::recovery_required());
            }
            state::advance_integration_merge_metadata(
                tx,
                &record,
                step.window_number,
                step.intent.ordinal,
                phase,
            )
        })
    }

    /// Persist authority and index-only handoff together before discovery. This
    /// releases the remote slot; exact-ID replay returns inspection, not ownership.
    pub(crate) fn classify_synchronization(
        &self,
        root: &Path,
        owner: &RemoteReservation,
        authority: state::SynchronizationAuthority,
    ) -> Result<RemoteSafePointOutcome, RepositoryError> {
        state::with_transaction(self, root, |tx, id| {
            let record = owned(self, tx, id, owner)?;
            if let Some(attempt) = state::latest_publication_attempt(tx, &record)? {
                // Authority comes from the newest verified attempt alone. The
                // legacy push columns keep describing the superseded intent.
                if !is_sync(&record.target)
                    || record.reconciliation_required
                    || attempt.phase != state::PublicationPhase::Verified
                    || attempt.candidate_oid != Some(authority.oid())
                    || attempt.advertised_oid != Some(authority.oid())
                {
                    return Err(state::recovery_required());
                }
            } else if !is_sync(&record.target)
                || record.reconciliation_required
                || record.sync_checkpoint != Some(state::SynchronizationCheckpoint::PushVerified)
                || record.sync_evidence.local_oid != Some(authority.oid())
                || record.sync_evidence.push_oid != Some(authority.oid())
                || record.sync_evidence.push_advertised_oid != Some(authority.oid())
            {
                return Err(state::recovery_required());
            }
            // Verified Git authority survives cancellation/yield. Discovery is
            // non-mutating and must remain the only possible exact-ID retry.
            // Verification already consumed R1 in its own transaction. Merely
            // classifying that older proof is not a new publication observation:
            // a concurrent confirmed cleanup may have earned NEW retirement
            // since verification, and that later proof must be preserved.
            tx.execute("UPDATE remote_operation_records SET phase='completed',sync_checkpoint='discovery_pending',completed_step='before_discovery',authoritative_kind=?2,authoritative_oid=?3,index_pending=1,outcome='completed',updated_at=max(updated_at,?4) WHERE id=?1",
                params![record.id,authority.name(),authority.oid().to_string(),now()]).map_err(|_| state::recovery_required())?;
            Ok(RemoteSafePointOutcome::Continue)
        })
    }

    pub(crate) fn finish_synchronization_index(
        &self,
        root: &Path,
        operation_id: OperationId,
        target: &RemoteOperationTarget,
    ) -> Result<(), RepositoryError> {
        state::with_transaction(self, root, |tx, id| {
            let record = state::read_operation(tx, id, operation_id)?
                .ok_or_else(state::recovery_required)?;
            if &record.target != target || !is_sync(target) {
                return Err(mismatch());
            }
            if record.authority.is_none() || record.phase != RemoteOperationPhase::Completed {
                return Err(state::recovery_required());
            }
            validate_index_identity(tx, id, &record)?;
            tx.execute("UPDATE remote_operation_records SET index_pending=0,updated_at=max(updated_at,?2) WHERE id=?1",params![record.id,now()]).map_err(|_| state::recovery_required())?;
            Ok(())
        })
    }
}
