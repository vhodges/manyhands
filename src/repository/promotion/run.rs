//! Durable parent orchestration. Children own transport/integration recovery;
//! this journal owns consent, primary integration and ordered retirement.
#![allow(clippy::result_large_err)]
use super::*;
use crate::canonical::RepositoryConfig;
use crate::repository::{
    cleanup::{BranchDeletion, ContextCleanup, Precheck, TrackingDeletion, WorktreeRemoval},
    remote::{observation::ObservationConfiguration, reservation, state},
    transport::*,
    *,
};
use lifecycle::{
    BranchEnd, BranchRerun, BranchStep, CancellationProbe, DocumentPromotionLifecycle, Lifecycle,
    LifecycleError, LifecycleKind, LifecyclePreview, LifecycleRecord, LifecycleRefusal,
    LifecycleRequest, ParentStep as Step, RecordPath,
};
use record::{
    ChildRole, ChildState, CleanupCategory as Clean, IntegrationKind, PublicationCategory as Pub,
};

// The production adapter calls the existing children and exact-delete transport.
// Tests inject only those external calls; all parent storage/Git/cleanup remains real.
pub(in super::super) trait PromotionIo {
    fn synchronize(
        &mut self,
        service: &RepositoryService,
        request: SynchronizeRemoteRequest,
        observer: &mut dyn SynchronizationObserver,
        execution: &record::ChildExecution,
    ) -> Result<SynchronizationResult, SynchronizationError>;
    /// The guarded delete of the item's remote context branch at `expected`.
    /// `before_send` is called with the branch's tip from the call's own
    /// advertisement, after it and before anything is sent, and decides what
    /// the call does (`BeforeSend`).
    #[allow(clippy::too_many_arguments)]
    fn delete(
        &mut self,
        service: &RepositoryService,
        request: VerifySshTransportRequest,
        plan: &RemoteRefPlan,
        owner: &RemoteReservation,
        configuration: &ObservationConfiguration,
        expected: Oid,
        item: &ItemId,
        before_send: &mut dyn FnMut(Option<Oid>) -> Result<BeforeSend, RepositoryError>,
    ) -> Result<RemoteDeletion, SynchronizationError>;
    /// The tip of the item's remote context branch from a fresh advertisement,
    /// and none when it is not advertised: sends nothing. It fails closed by
    /// default.
    fn advertise(
        &mut self,
        _service: &RepositoryService,
        _request: VerifySshTransportRequest,
        _plan: &RemoteRefPlan,
        _owner: &RemoteReservation,
        _configuration: &ObservationConfiguration,
        _item: &ItemId,
    ) -> Result<Option<Oid>, SynchronizationError> {
        Err(SynchronizationError::RecoveryRequired)
    }
}

/// What the caller of a guarded delete has the call do once it has seen the
/// branch's tip in its own advertisement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) enum BeforeSend {
    /// Send the guarded delete.
    Send,
    /// The branch is not advertised: send nothing.
    Absent,
    /// The branch is at another tip than the one the delete guards: send
    /// nothing, and keep what was advertised.
    Moved(Oid),
    /// The caller is asked to stop at this point: send nothing.
    Held,
}

/// What a guarded delete came to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) enum RemoteDeletion {
    /// The branch was not advertised, and nothing was sent.
    Absent,
    /// The branch was advertised at another tip, and nothing was sent.
    Moved(Oid),
    /// The caller held the call before it sent anything.
    Held,
    /// The delete was sent, and what a fresh advertisement then showed.
    Sent(DeleteObservation),
}

/// What a run is about to do, as its observer is told it (D5 decision 11).
/// It is the domain's: the mutation boundary maps it to its progress stages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) enum RunEvent {
    /// A child synchronization of `ChildRole` is about to run. A child
    /// adopted as complete, and the acknowledgement of a cancelled one, are
    /// not started.
    ChildStarting(ChildRole),
    /// A safe point of a started child.
    ChildSafePoint(ChildRole, RemoteOperationSafePoint),
    /// A closure's checkpoint is about to be written.
    Recording,
    /// Primary is about to be moved to a merge.
    Integrating,
    /// The context is about to be retired.
    CleaningUp,
}

/// What is told of a run's steps, each as it starts, and only the steps that
/// run (D5 decision 11).
pub(in super::super) trait RunObserver {
    fn event(&mut self, event: RunEvent);
}

/// The observer of a run no one watches.
pub(in super::super) struct Unobserved;
impl RunObserver for Unobserved {
    fn event(&mut self, _event: RunEvent) {}
}

pub(super) fn promote<P: SessionCredentialProvider>(
    service: &RepositoryService,
    request: PromoteDocumentRequest,
    session: &mut SessionCredentials<P>,
    probe: Option<CancellationProbe>,
    progress: &mut dyn RunObserver,
) -> Result<DocumentPromotionResult, DocumentPromotionError> {
    run_lifecycle(
        &DocumentPromotionLifecycle,
        service,
        LifecycleRequest {
            probe,
            ..lifecycle_request(request)
        },
        session,
        progress,
    )
}

/// Any lifecycle over the production children and exact-delete transport,
/// telling `progress` of its steps.
pub(in super::super) fn run_lifecycle<L: Lifecycle, P: SessionCredentialProvider>(
    lifecycle: &L,
    service: &RepositoryService,
    request: LifecycleRequest<L::Expectation>,
    session: &mut SessionCredentials<P>,
    progress: &mut dyn RunObserver,
) -> Result<L::Output, L::Error> {
    // A close with tips refuses divergence in both its children, and its
    // context child refuses any update of the ticket's branch.
    let expecting = request.tips.is_some();
    run_observed(
        lifecycle,
        service,
        request,
        &mut Direct(session, L::KIND, expecting),
        progress,
    )
}

pub(super) struct Direct<'a, P>(
    pub(super) &'a mut SessionCredentials<P>,
    pub(super) LifecycleKind,
    /// Whether the run is a close with expected tips.
    pub(super) bool,
);
impl<P: SessionCredentialProvider> Direct<'_, P> {
    /// The reservation's own boundary of a call: a run asked to stop, or to
    /// yield, is refused around the transport call, with no word of it.
    fn owned_boundary<'b>(
        service: &'b RepositoryService,
        owner: &'b RemoteReservation,
    ) -> impl Fn(&Path) -> Result<(), SynchronizationError> + 'b {
        move |root: &Path| {
            state::with_transaction(service, root, |tx, id| {
                let r = reservation::owned(service, tx, id, owner)?;
                if r.cancel_requested || r.yield_requested {
                    return Err(state::recovery_required());
                }
                Ok(())
            })?;
            Ok(())
        }
    }
}
impl<P: SessionCredentialProvider> PromotionIo for Direct<'_, P> {
    fn synchronize(
        &mut self,
        service: &RepositoryService,
        request: SynchronizeRemoteRequest,
        observer: &mut dyn SynchronizationObserver,
        execution: &record::ChildExecution,
    ) -> Result<SynchronizationResult, SynchronizationError> {
        if !self.2 {
            return service
                .synchronize_promotion_child_observed(request, self.0, observer, execution);
        }
        let context = matches!(request.target, SynchronizationTarget::Context { .. });
        service.synchronize_promotion_child_with(
            request,
            self.0,
            SynchronizationSettings {
                refuse_divergence: true,
                publish_past_primary_conflict: false,
            },
            context,
            observer,
            execution,
        )
    }
    fn delete(
        &mut self,
        service: &RepositoryService,
        request: VerifySshTransportRequest,
        plan: &RemoteRefPlan,
        owner: &RemoteReservation,
        configuration: &ObservationConfiguration,
        expected: Oid,
        item: &ItemId,
        before_send: &mut dyn FnMut(Option<Oid>) -> Result<BeforeSend, RepositoryError>,
    ) -> Result<RemoteDeletion, SynchronizationError> {
        /// What the call's connection came to before the delete is observed.
        enum Reached {
            Held,
            Absent,
            Moved(Oid),
            Attempt(DeleteAttempt),
        }
        let root = request.root.clone();
        let boundary = Self::owned_boundary(service, owner);
        let target = SynchronizationTarget::Context {
            kind: self.1.authoring(),
            item_id: item.clone(),
        };
        let reference = plan.context(self.1.authoring(), item);
        let reached = service.with_scoped_action_remote(
            request.clone(),
            self.0,
            plan,
            configuration,
            &boundary,
            |remote| {
                // Reach the advertised safe point before the guarded update,
                // after credentials/host review, without a repository lease.
                let advertised = remote.fresh_advertisement()?;
                let tip = advertised
                    .iter()
                    .find(|(name, _)| name == reference.remote_ref())
                    .map(|(_, oid)| *oid);
                match before_send(tip) {
                    Ok(BeforeSend::Send) => (),
                    Ok(BeforeSend::Absent) => return Ok(Ok(Reached::Absent)),
                    Ok(BeforeSend::Moved(oid)) => return Ok(Ok(Reached::Moved(oid))),
                    Ok(BeforeSend::Held) => return Ok(Ok(Reached::Held)),
                    Err(e) => return Ok(Err(e.into())),
                }
                Ok(remote
                    .delete_exact(plan, &target, expected)
                    .map(Reached::Attempt)
                    .map_err(SynchronizationError::from))
            },
        )??;
        // Preserve the collaborator's replacement as fetched tracking/object
        // evidence too. Reuse exact scoped Fetch, outside the lease, under
        // this same owner/configuration fence; never merge or republish it.
        let preserve = |this: &mut Self| {
            if configuration.fetch_and_push_share_endpoint() {
                service.with_scoped_action_remote(
                    VerifySshTransportRequest {
                        root: root.clone(),
                        direction: SshDirection::Fetch,
                        approval: None,
                    },
                    this.0,
                    plan,
                    configuration,
                    &boundary,
                    |remote| remote.fetch_exact(plan, &target),
                )?;
            }
            Ok::<_, SynchronizationError>(())
        };
        let attempt = match reached {
            Reached::Held => return Ok(RemoteDeletion::Held),
            Reached::Absent => return Ok(RemoteDeletion::Absent),
            Reached::Moved(oid) => {
                preserve(self)?;
                return Ok(RemoteDeletion::Moved(oid));
            }
            Reached::Attempt(attempt) => attempt,
        };
        // The delete's push closed its connection: the verification listing
        // is a remote call of its own, under the same owner and fence.
        let observed = match attempt {
            DeleteAttempt::Absent => return Ok(RemoteDeletion::Absent),
            DeleteAttempt::Sent => service.with_scoped_action_remote(
                request,
                self.0,
                plan,
                configuration,
                &boundary,
                |remote| remote.observe_delete(plan, &target, expected),
            )?,
        };
        if matches!(observed, DeleteObservation::Changed(_)) {
            preserve(self)?;
        }
        Ok(RemoteDeletion::Sent(observed))
    }
    fn advertise(
        &mut self,
        service: &RepositoryService,
        request: VerifySshTransportRequest,
        plan: &RemoteRefPlan,
        owner: &RemoteReservation,
        configuration: &ObservationConfiguration,
        item: &ItemId,
    ) -> Result<Option<Oid>, SynchronizationError> {
        let boundary = Self::owned_boundary(service, owner);
        let reference = plan.context(self.1.authoring(), item);
        service.with_scoped_action_remote(
            request,
            self.0,
            plan,
            configuration,
            &boundary,
            |remote| {
                Ok(remote
                    .fresh_advertisement()?
                    .into_iter()
                    .find(|(name, _)| name == reference.remote_ref())
                    .map(|(_, oid)| oid))
            },
        )
    }
}

fn mapped<E: LifecycleError>(error: RepositoryError) -> E {
    match error.kind {
        RepositoryErrorKind::OperationMismatch => E::operation_mismatch(),
        RepositoryErrorKind::RepositoryBusy => E::busy(),
        RepositoryErrorKind::RecoveryRequired => E::recovery_required(),
        _ => E::from(error),
    }
}
pub(in super::super) fn load<L: Lifecycle>(
    service: &RepositoryService,
    root: &Path,
    op: OperationId,
) -> Result<L::Record, RepositoryError> {
    state::with_transaction(service, root, |tx, id| {
        L::read_record(tx, id, op)?.ok_or_else(state::recovery_required)
    })
}
pub(in super::super) fn save<L: Lifecycle>(
    service: &RepositoryService,
    root: &Path,
    r: &L::Record,
) -> Result<(), RepositoryError> {
    state::with_transaction(service, root, |tx, id| {
        let mut updated = r.clone();
        // Cancellation is owned by the requesting thread, never overwritten by
        // the executor's earlier snapshot of the parent.
        updated.set_cancel_requested(
            L::read_record(tx, id, r.operation_id())?
                .ok_or_else(state::recovery_required)?
                .cancel_requested(),
        );
        L::save_record(tx, id, &updated)
    })
}
pub(in super::super) fn boundary(
    service: &RepositoryService,
    root: &Path,
    point: FailurePoint,
) -> Result<(), RepositoryError> {
    #[cfg(test)]
    super::run_tests::checkpoint(service, root, point);
    service.check_failure(point, RepositoryOperation::RepositorySnapshot, root)
}
fn preview<L: Lifecycle>(
    service: &RepositoryService,
    root: &Path,
    item: &ItemId,
    identity: Option<&ConfirmedCommitIdentity>,
    record: Option<&L::Record>,
) -> Result<L::Preflight, RepositoryError> {
    L::preview(
        service,
        L::preview_request(root.into(), item.clone(), identity, record),
    )
}
fn abandon<L: Lifecycle>(
    service: &RepositoryService,
    root: &Path,
    r: &mut L::Record,
    refusal: L::Refusal,
) -> L::Error {
    let error = L::refusal_error(&refusal);
    abandon_as::<L>(service, root, r, refusal, error)
}
/// `abandon`, answering `error`: the record keeps `refusal` (what a replay
/// of the operation answers), and the call answers the stop that ended it.
fn abandon_as<L: Lifecycle>(
    service: &RepositoryService,
    root: &Path,
    r: &mut L::Record,
    refusal: L::Refusal,
    error: L::Error,
) -> L::Error {
    r.set_step(Step::Abandoned);
    r.set_refusal(Some(refusal));
    match save::<L>(service, root, r) {
        Ok(()) => error,
        Err(e) => mapped::<L::Error>(e),
    }
}
pub(in super::super) fn cancelled<L: Lifecycle>(
    service: &RepositoryService,
    request: &LifecycleRequest<L::Expectation>,
    r: &L::Record,
) -> Result<bool, RepositoryError> {
    if load::<L>(service, &request.root, r.operation_id())?.cancel_requested() {
        return Ok(true);
    }
    match &request.probe {
        Some(probe) => probe.asked(service),
        None => Ok(false),
    }
}

pub(super) fn lifecycle_request(
    request: PromoteDocumentRequest,
) -> LifecycleRequest<PromotionExpectation> {
    let PromoteDocumentRequest {
        root,
        operation_id,
        item_id,
        expected,
        approval,
        confirmed_identity,
    } = request;
    LifecycleRequest {
        root,
        operation_id,
        item_id,
        expected,
        approval,
        confirmed_identity,
        probe: None,
        tips: None,
        clock: time::OffsetDateTime::now_utc,
    }
}

#[cfg(test)]
pub(super) fn promote_with_io(
    service: &RepositoryService,
    request: PromoteDocumentRequest,
    io: &mut impl PromotionIo,
) -> Result<DocumentPromotionResult, DocumentPromotionError> {
    run_with_io(
        &DocumentPromotionLifecycle,
        service,
        lifecycle_request(request),
        io,
    )
}
#[cfg(test)]
pub(in super::super) fn run_with_io<L: Lifecycle>(
    lifecycle: &L,
    service: &RepositoryService,
    request: LifecycleRequest<L::Expectation>,
    io: &mut impl PromotionIo,
) -> Result<L::Output, L::Error> {
    run_observed(lifecycle, service, request, io, &mut Unobserved)
}
/// `run_with_io`, telling `progress` of the steps that run.
#[cfg(test)]
pub(in super::super) fn run_with_io_observed<L: Lifecycle>(
    lifecycle: &L,
    service: &RepositoryService,
    request: LifecycleRequest<L::Expectation>,
    io: &mut impl PromotionIo,
    progress: &mut dyn RunObserver,
) -> Result<L::Output, L::Error> {
    run_observed(lifecycle, service, request, io, progress)
}
fn run_observed<L: Lifecycle>(
    lifecycle: &L,
    service: &RepositoryService,
    request: LifecycleRequest<L::Expectation>,
    io: &mut impl PromotionIo,
    progress: &mut dyn RunObserver,
) -> Result<L::Output, L::Error> {
    let result = promote_inner(lifecycle, service, request.clone(), io, progress);
    let Err(error) = result else {
        return result;
    };
    // An executor may stop before its first reconciliation (lease/config/SQL
    // failure), or another same-ID executor may have just recorded the effect.
    // Only return an error after checking the matching durable/Git authority.
    let Ok((repo, root)) =
        canonical_repository_root(&request.root, RepositoryOperation::RepositorySnapshot)
    else {
        return Err(error);
    };
    let Ok(mut r) = load::<L>(service, &root, request.operation_id) else {
        return Err(error);
    };
    // A record of another verb is not this request's, whatever its ID and
    // digest say: it is never answered from.
    if r.item_id() != &request.item_id || r.expectation() != request.expected || !L::continues(&r) {
        return Err(error);
    }
    // A branch record never integrates: a finished one answers from its
    // record, and an unfinished one owes what its children changed.
    if r.path() == RecordPath::Branch {
        if r.answered() {
            return Ok(refresh::<L>(service, &root, &r, true));
        }
        index_children_owed(service, &root, &r);
        return Err(error);
    }
    // An exit before integration (an abandon, an interruption, a primary
    // that advanced, a child that failed) still owes what its children
    // changed: their one index step is this exit's (Task 22).
    if r.integration_oid().is_none() {
        index_children_owed(service, &root, &r);
        return Err(error);
    }
    if r.step() == Step::Complete || r.step() == Step::Superseded {
        return Ok(refresh::<L>(service, &root, &r, r.step() == Step::Complete));
    }
    if r.step() == Step::Integrating {
        let state = recorded_primary(&root, &r)
            .ok()
            .and_then(|primary| integration_context::<_, L::Error>(&r, &primary).ok())
            .map(|context| {
                if r.integration_kind() == Some(IntegrationKind::AlreadyContained) {
                    let tip = repo
                        .refname_to_id(&format!("refs/heads/{}", context.primary_branch))
                        .ok();
                    if tip.is_some_and(|tip| {
                        tip == r.base_oid().unwrap()
                            || repo
                                .graph_descendant_of(tip, r.base_oid().unwrap())
                                .unwrap_or(false)
                    }) {
                        integrate::IntegrationState::Integrated {
                            oid: r.base_oid().unwrap(),
                        }
                    } else {
                        integrate::IntegrationState::RecoveryRequired
                    }
                } else {
                    L::reconcile_integration(&repo, r.base_oid().unwrap(), &context)
                }
            })
            .unwrap_or(integrate::IntegrationState::RecoveryRequired);
        match state {
            integrate::IntegrationState::NotIntegrated if L::primary_clean(&root) => {
                index_children_owed(service, &root, &r);
                return Err(error);
            }
            integrate::IntegrationState::Integrated { oid } if Some(oid) == r.integration_oid() => {
                r.set_step(Step::Integrated);
                let _ = save::<L>(service, &root, &r);
            }
            integrate::IntegrationState::RecoveryRequired
                if recorded_primary(&root, &r).is_ok_and(|primary| {
                    reset_stale_integration::<L>(
                        service, &root, &repo, &primary, &mut r, None, false,
                    )
                }) =>
            {
                index_children_owed(service, &root, &r);
                return Err(L::Error::primary_advanced());
            }
            _ => (),
        }
        // When the recorded primary cannot be read to tell, it fails closed.
        let unverified = r.integration_kind() == Some(IntegrationKind::Merged)
            && recorded_primary(&root, &r)
                .map_or(true, |primary| unapplied_candidate(&repo, &primary, &r));
        if unverified {
            index_children_owed(service, &root, &r);
            return Err(L::Error::recovery_required());
        }
    }
    Ok(recovery::<L>(service, &root, &mut r))
}
/// Whether `r`, at `integrating`, holds a candidate merge the primary does not
/// contain. Nothing of the integration happened then, so no exit may report
/// one: it stops as `recovery_required` and keeps the row.
fn unapplied_candidate<R: LifecycleRecord>(repo: &git2::Repository, primary: &str, r: &R) -> bool {
    if r.step() != Step::Integrating || r.integration_kind() != Some(IntegrationKind::Merged) {
        return false;
    }
    let Some(candidate) = r.integration_oid() else {
        return false;
    };
    match repo.refname_to_id(&format!("refs/heads/{primary}")) {
        Ok(tip) => tip != candidate && !repo.graph_descendant_of(tip, candidate).unwrap_or(false),
        Err(_) => true,
    }
}
/// A record at `integrating` whose recorded candidate merge the primary never
/// took, while the primary moved past the base the candidate was built on (or
/// the base a fresh preparation takes did), holds a stale candidate. Its
/// integration is prepared again from before the candidate: the record steps
/// back and `true` says so, with `r` the stepped-back record. Any other
/// divergence is not this and changes nothing. `advanced` is the
/// preparation's own proof that the published primary moved.
fn reset_stale_integration<L: Lifecycle>(
    service: &RepositoryService,
    root: &Path,
    repo: &git2::Repository,
    primary: &str,
    r: &mut L::Record,
    fresh_base: Option<Oid>,
    advanced: bool,
) -> bool {
    let (Some(candidate), Some(base), Ok(tip)) = (
        r.integration_oid(),
        r.base_oid(),
        repo.refname_to_id(&format!("refs/heads/{primary}")),
    ) else {
        return false;
    };
    let past_base = |oid: Oid| oid != base && repo.graph_descendant_of(oid, base).unwrap_or(false);
    if r.step() != Step::Integrating
        || r.integration_kind() != Some(IntegrationKind::Merged)
        || tip == candidate
        || repo.graph_descendant_of(tip, candidate).unwrap_or(true)
        || !(advanced || past_base(tip) || fresh_base.is_some_and(past_base))
    {
        return false;
    }
    match state::with_transaction(service, root, |tx, id| {
        L::reset_integration_after_primary_advance(tx, id, r.operation_id())
    }) {
        Ok(reset) => {
            *r = reset;
            true
        }
        Err(_) => false,
    }
}
fn recorded_primary<R: LifecycleRecord>(root: &Path, r: &R) -> Result<String, RepositoryError> {
    Ok(recorded_config(root, r)?.primary_branch)
}
/// The configuration the record's base commit holds: what a record past its
/// base is run by, whatever the live configuration says now.
pub(in super::super) fn recorded_config<R: LifecycleRecord>(
    root: &Path,
    r: &R,
) -> Result<RepositoryConfig, RepositoryError> {
    let repo = git2::Repository::open(root).map_err(|_| state::recovery_required())?;
    let tree = repo
        .find_commit(r.base_oid().ok_or_else(state::recovery_required)?)
        .and_then(|c| c.tree())
        .map_err(|_| state::recovery_required())?;
    let entry = tree
        .get_path(Path::new(".manyhands/config.toml"))
        .map_err(|_| state::recovery_required())?;
    let blob = repo
        .find_blob(entry.id())
        .map_err(|_| state::recovery_required())?;
    let source = std::str::from_utf8(blob.content()).map_err(|_| state::recovery_required())?;
    crate::canonical::parse_repository_config(source).map_err(|_| state::recovery_required())
}
fn promote_inner<L: Lifecycle>(
    lifecycle: &L,
    service: &RepositoryService,
    mut request: LifecycleRequest<L::Expectation>,
    io: &mut impl PromotionIo,
    progress: &mut dyn RunObserver,
) -> Result<L::Output, L::Error> {
    let (_, root) =
        canonical_repository_root(&request.root, RepositoryOperation::RepositorySnapshot)?;
    request.root = root.clone();
    let prior = state::with_transaction(service, &root, |tx, id| {
        L::read_record(tx, id, request.operation_id)
    })
    .map_err(mapped::<L::Error>)?;
    if let Some(prior) = &prior {
        let mut validated = state::with_transaction(service, &root, |tx, id| {
            L::begin_record(
                tx,
                id,
                request.operation_id,
                &request.item_id,
                request.expected,
                prior.remote_name(),
                None,
            )
        })
        .map_err(mapped::<L::Error>)?;
        // A finished branch record answers from what it stored, whatever
        // ended it.
        if validated.answered() {
            return Ok(refresh::<L>(service, &root, &validated, true));
        }
        if let Some(refusal) = validated.refusal() {
            return Err(L::refusal_error(refusal));
        }
        if validated.step() == Step::Complete {
            return Ok(refresh::<L>(service, &root, &validated, true));
        }
        if validated.step() == Step::Superseded {
            return Err(L::Error::operation_mismatch());
        }
        // A record its lifecycle re-runs by a table (a pull-request promotion,
        // Cycle 04 decision 14) is run by that table from here: a completed
        // child finishes, and a gone branch ends, with no live configuration
        // (RR2, RR7, R-27), so none is read first.
        if L::reruns_by_table(&validated) {
            return rerun_branch::<L>(
                lifecycle,
                service,
                &request,
                &mut validated,
                true,
                io,
                progress,
            );
        }
        // Live configuration is not a prerequisite for reporting an existing
        // primary effect. Invalid/unreadable configuration stops unfinished work
        // as an Ok recovery outcome, and cannot turn integration into an Err.
        let configured = matches!(
            read_configuration(&root),
            Ok(ConfigurationInspection::Valid(_))
        );
        if !configured && validated.integration_oid().is_some() {
            // A candidate main does not hold is never reported, and when the
            // recorded primary cannot be read to tell, it fails closed.
            let unapplied = validated.step() == Step::Integrating
                && validated.integration_kind() == Some(IntegrationKind::Merged);
            let unapplied = unapplied
                && git2::Repository::open(&root)
                    .ok()
                    .zip(recorded_primary(&root, &validated).ok())
                    .is_none_or(|(repo, primary)| unapplied_candidate(&repo, &primary, &validated));
            if unapplied {
                return Err(L::Error::recovery_required());
            }
            return Ok(recovery::<L>(service, &root, &mut validated));
        }
        // A branch record that has its publication child has no live
        // configuration to publish by: it completes with its commit kept on
        // the local branch (R-35), by the primary its base recorded.
        if !configured
            && validated.path() == RecordPath::Branch
            && validated.primary_sync_id().is_some()
        {
            let primary = recorded_primary(&root, &validated).map_err(mapped::<L::Error>)?;
            return finish_branch::<L>(
                service,
                &request,
                None,
                &primary,
                &mut validated,
                io,
                progress,
            );
        }
    }
    let ConfigurationInspection::Valid(mut config) = read_configuration(&root)? else {
        return Err(L::Error::recovery_required());
    };
    let mut preflight_lease = None;
    let predecessor = if prior.is_none() {
        Some(
            state::with_transaction(service, &root, |tx, id| {
                L::replacement_guard(tx, id, &request.item_id)
            })
            .map_err(mapped::<L::Error>)?,
        )
    } else {
        None
    };
    // The revalidated preview a new record is inserted from (its observed
    // effect), absent when revalidation refused before observing one.
    let mut observed = None;
    let refusal = if prior.is_none() {
        let observation = L::prepare(
            service,
            L::preview_request(
                root.clone(),
                request.item_id.clone(),
                request.confirmed_identity.as_ref(),
                None,
            ),
        )?;
        config = L::configuration(&observation).clone();
        let (repository, _) =
            canonical_repository_root(&root, RepositoryOperation::RepositorySnapshot)?;
        // Discovery is complete before acquiring the common lease. Only bounded
        // checkout/Git/configuration revalidation and the atomic record change
        // run inside it; no filesystem discovery is called from this interval.
        preflight_lease = Some(repository_lease(
            &repository,
            &root,
            RepositoryOperation::RepositorySnapshot,
        )?);
        match L::revalidate(&observation, service, &repository).map(L::ready) {
            Ok(Err(blocked)) => Some(blocked),
            Ok(Ok(p)) => {
                // With tips the digest, which binds no commit with a remote,
                // is not all: the ticket's branch and the published primary
                // must be the commits the tips name.
                let changed = p.expectation() != request.expected
                    || request.tips.is_some_and(|tips| !tips_hold(tips, &p));
                if !changed {
                    L::require_identity(&p, &repository, request.confirmed_identity.as_ref())?;
                }
                observed = Some(p);
                changed.then(L::Refusal::external_change)
            }
            Err(error) if error.kind == RepositoryErrorKind::ExternalChange => {
                Some(L::Refusal::external_change())
            }
            Err(error) => return Err(mapped::<L::Error>(error)),
        }
    } else {
        None
    };
    let (mut r, existing) = state::with_transaction(service, &root, |tx, id| {
        let existing = L::read_record(tx, id, request.operation_id)?.is_some();
        let predecessor_changed = match &predecessor {
            Some(expected) => L::replacement_guard(tx, id, &request.item_id)? != *expected,
            None => false,
        };
        let refusal = if predecessor_changed {
            Some(L::Refusal::external_change())
        } else {
            refusal.clone()
        };
        let r = if let Some(refusal) = &refusal {
            L::refuse_record(
                tx,
                id,
                request.operation_id,
                &request.item_id,
                request.expected,
                &config,
                observed.as_ref(),
                refusal,
            )?
        } else {
            L::begin_record(
                tx,
                id,
                request.operation_id,
                &request.item_id,
                request.expected,
                config.publication_remote.as_deref(),
                observed.as_ref(),
            )?
        };
        Ok((r, existing))
    })
    .map_err(mapped::<L::Error>)?;
    drop(preflight_lease);
    if r.answered() {
        return Ok(refresh::<L>(service, &root, &r, true));
    }
    if let Some(refusal) = r.refusal() {
        return Err(L::refusal_error(refusal));
    }
    if r.step() == Step::Superseded {
        return Err(L::Error::operation_mismatch());
    }
    if r.step() == Step::Complete {
        return Ok(refresh::<L>(service, &root, &r, true));
    }
    // A second call explicitly continues an inter-step cancellation. Child
    // ownership/cancel acknowledgement is reconciled separately below.
    if existing {
        continue_cancellation::<L>(service, &root, &mut r)?;
    }
    // Before integration the digest binds the branch name. Afterwards use its
    // immutable base commit's configuration, never a newly edited live setting,
    // to locate the primary whose effect must be reconciled/reported.
    let bound_primary = if r.base_oid().is_some() {
        match recorded_primary(&root, &r) {
            Ok(primary) => primary,
            Err(_) if r.integration_oid().is_some() => {
                // A candidate whose primary cannot be read is unverified: it
                // fails closed, never reported as a merge.
                if r.step() == Step::Integrating
                    && r.integration_kind() == Some(IntegrationKind::Merged)
                {
                    return Err(L::Error::recovery_required());
                }
                return Ok(recovery::<L>(service, &root, &mut r));
            }
            Err(e) => return Err(mapped::<L::Error>(e)),
        }
    } else {
        config.primary_branch.clone()
    };
    // A branch record publishes its context instead of integrating it.
    if r.path() == RecordPath::Branch {
        return promote_branch::<L>(
            lifecycle,
            service,
            &request,
            &config,
            &bound_primary,
            &mut r,
            existing,
            observed.as_ref(),
            io,
            progress,
        );
    }
    // Reconcile Git before configuration/preflight errors can escape.
    if r.step() == Step::Integrating {
        let (repo, _) = canonical_repository_root(&root, RepositoryOperation::RepositorySnapshot)?;
        let _lease = repository_lease(&repo, &root, RepositoryOperation::RepositorySnapshot)?;
        let context = integration_context::<_, L::Error>(&r, &bound_primary)?;
        let base = r.base_oid().ok_or_else(L::Error::recovery_required)?;
        let state = if r.integration_kind() == Some(IntegrationKind::AlreadyContained) {
            let tip = repo.refname_to_id(&format!("refs/heads/{bound_primary}"));
            if tip.ok().is_some_and(|tip| {
                tip == base || repo.graph_descendant_of(tip, base).unwrap_or(false)
            }) {
                integrate::IntegrationState::Integrated { oid: base }
            } else {
                integrate::IntegrationState::RecoveryRequired
            }
        } else {
            L::reconcile_integration(&repo, base, &context)
        };
        match state {
            integrate::IntegrationState::Integrated { oid } => {
                if r.integration_oid().is_some_and(|stored| stored != oid) {
                    // Main holds another merge than the recorded candidate:
                    // the candidate is unapplied and is never reported.
                    let unapplied = unapplied_candidate(&repo, &bound_primary, &r);
                    drop(_lease);
                    if unapplied {
                        return Err(L::Error::recovery_required());
                    }
                    return Ok(recovery::<L>(service, &root, &mut r));
                }
                r.set_integration_oid(Some(oid));
                r.set_step(Step::Integrated);
                if save::<L>(service, &root, &r).is_err() {
                    drop(_lease);
                    return Ok(recovery::<L>(service, &root, &mut r));
                }
            }
            integrate::IntegrationState::NotIntegrated => (),
            integrate::IntegrationState::RecoveryRequired => {
                let stale = reset_stale_integration::<L>(
                    service,
                    &root,
                    &repo,
                    &bound_primary,
                    &mut r,
                    None,
                    false,
                );
                let unapplied = !stale && unapplied_candidate(&repo, &bound_primary, &r);
                drop(_lease);
                if stale {
                    return Err(L::Error::primary_advanced());
                }
                if unapplied {
                    return Err(L::Error::recovery_required());
                }
                return Ok(recovery::<L>(service, &root, &mut r));
            }
        }
    }
    if r.integration_oid().is_some() && r.step() != Step::Integrating {
        return Ok(finish_integrated::<L>(
            service,
            &request,
            &bound_primary,
            &mut r,
            io,
            progress,
        ));
    }
    if r.remote_name() != config.publication_remote.as_deref() {
        return Err(L::Error::interrupted());
    }
    if !existing {
        boundary(service, &root, FailurePoint::AfterConfirmed)?;
    }
    if cancelled::<L>(service, &request, &r)? {
        if r.step() == Step::Confirmed {
            release_child::<L>(service, &request, &r, ChildRole::Context);
        }
        return Err(L::Error::interrupted());
    }
    if r.step() == Step::Confirmed {
        match context_step::<L>(
            service,
            &request,
            &config.primary_branch,
            &mut r,
            observed.as_ref(),
            io,
            progress,
        ) {
            Ok(ContextStep::Synchronized) => (),
            Ok(ContextStep::Gone) => {
                return Err(abandon::<L>(
                    service,
                    &root,
                    &mut r,
                    L::Refusal::reconfirmation_required(),
                ));
            }
            // A close with tips ends at every stop of its synchronization
            // that is not transient: the child is let go, so that no
            // reservation stays held, and the record ends, answering the
            // child's stop. A child that is retained (a conflict) is the
            // user's: its stop stands.
            Err(ContextStop::Child(error)) => {
                if request.tips.is_some()
                    && !transient_context_stop(&error)
                    && let_go::<L>(service, &request, &r, ChildRole::Context, io)?
                {
                    return Err(abandon_as::<L>(
                        service,
                        &root,
                        &mut r,
                        L::Refusal::reconfirmation_required(),
                        L::Error::context_synchronization(error),
                    ));
                }
                return Err(L::Error::context_synchronization(error));
            }
            Err(ContextStop::Error(error)) => return Err(error),
        }
        // The synchronization may have changed the ticket's branch or the
        // published primary under a close with tips: it ends here, with
        // nothing more written.
        if let Some(tips) = request.tips
            && !tips_hold_synchronized::<L>(tips, &root, &r, &bound_primary)?
        {
            return Err(abandon::<L>(
                service,
                &root,
                &mut r,
                L::Refusal::external_change(),
            ));
        }
    }
    if cancelled::<L>(service, &request, &r)? {
        return Err(L::Error::interrupted());
    }
    // The exact synchronized context, not a later edit, is integrated.
    let context = r.context_oid().ok_or_else(L::Error::recovery_required)?;
    let mut input = if r.effect_written() {
        // A written effect is never re-previewed or abandoned here: the
        // lifecycle reconciles it under the integration lease (C9).
        written_request::<L>(&root, &r, &bound_primary, context)?
    } else if r.step() == Step::Integrating {
        // A resumed integration that wrote no effect keeps its preview: one
        // that is not ready abandons it, which a refusal under the lease does
        // not at `integrating`.
        let p = match L::ready(preview::<L>(
            service,
            &root,
            r.item_id(),
            request.confirmed_identity.as_ref(),
            Some(&r),
        )?) {
            Ok(p) => p,
            _ => {
                return Err(abandon::<L>(
                    service,
                    &root,
                    &mut r,
                    L::Refusal::reconfirmation_required(),
                ));
            }
        };
        L::integration_request(&p, r.expectation(), context)
    } else {
        // No preview of its own: the integration preview checks this request
        // and the consent, and a refusal there abandons as one here did. A
        // primary branch that is gone cannot be consented.
        match synchronized_request::<L>(&root, &r, &bound_primary, context)? {
            Some(input) => input,
            None => {
                return Err(abandon::<L>(
                    service,
                    &root,
                    &mut r,
                    L::Refusal::reconfirmation_required(),
                ));
            }
        }
    };
    input.tips = request.tips;
    // A closure's checkpoint is written in the integration's hook, unless an
    // earlier run wrote it. Whether the closure is new is the boundary's to
    // say: it knows what the request consented to (R-15). A record whose
    // `closing` was recorded by an earlier run (it reads as
    // `context_synchronized`, with its checkpoint named) has the hook write
    // the checkpoint in this call, so this call reports it; one at
    // `integrating` or later wrote it long ago.
    if L::KIND == LifecycleKind::TicketClosure
        && (!r.effect_written() || r.step() == Step::ContextSynchronized)
    {
        progress.event(RunEvent::Recording);
    }
    let prepared = match lifecycle.prepare_integration(
        service,
        &root,
        &input,
        request.confirmed_identity.as_ref(),
        Some(&r),
    ) {
        Ok(p) => p,
        Err(e) if e.is_primary_advanced() && r.step() == Step::ContextSynchronized => {
            state::with_transaction(service, &root, |tx, id| {
                L::reset_context_after_primary_advance(tx, id, r.operation_id())
            })
            .map_err(mapped::<L::Error>)?;
            return Err(L::Error::primary_advanced());
        }
        // A candidate merge recorded at `integrating` that the published
        // primary has since left behind is stale: the integration is
        // prepared again, as from `context_synchronized`.
        Err(e) if e.is_primary_advanced() && r.step() == Step::Integrating => {
            if let Ok((repo, _)) =
                canonical_repository_root(&root, RepositoryOperation::RepositorySnapshot)
            {
                reset_stale_integration::<L>(
                    service,
                    &root,
                    &repo,
                    &bound_primary,
                    &mut r,
                    None,
                    true,
                );
            }
            return Err(e);
        }
        Err(e) if e.is_consent_refusal() && r.step() != Step::Integrating => {
            return Err(abandon::<L>(
                service,
                &root,
                &mut r,
                L::Refusal::reconfirmation_required(),
            ));
        }
        Err(e) => return Err(e),
    };
    if prepared.checkpointed() {
        // The hook recorded `closing` (and its base) under this lease: the
        // snapshot taken before it is stale and would overwrite it (R-T1-4).
        r = load::<L>(service, &root, r.operation_id())?;
    }
    let evidence = prepared.evidence();
    if r.step() == Step::Integrating && r.base_oid() != Some(evidence.base) {
        let fresh_base = evidence.base;
        let stale = canonical_repository_root(&root, RepositoryOperation::RepositorySnapshot)
            .ok()
            .is_some_and(|(repo, _)| {
                reset_stale_integration::<L>(
                    service,
                    &root,
                    &repo,
                    &bound_primary,
                    &mut r,
                    Some(fresh_base),
                    false,
                )
            });
        drop(prepared);
        if stale {
            return Err(L::Error::primary_advanced());
        }
        let unapplied = canonical_repository_root(&root, RepositoryOperation::RepositorySnapshot)
            .ok()
            .is_none_or(|(repo, _)| unapplied_candidate(&repo, &bound_primary, &r));
        if unapplied {
            return Err(L::Error::recovery_required());
        }
        return Ok(recovery::<L>(service, &root, &mut r));
    }
    r.set_base_oid(Some(evidence.base));
    // The primary as the integration found it, read before `write_commit`
    // consumes `prepared`: the move's `before`.
    let old_primary = evidence.old_primary;
    r.set_integration_kind(Some(match evidence.kind {
        PlannedIntegration::MergeCommit => IntegrationKind::Merged,
        PlannedIntegration::AlreadyContained => IntegrationKind::AlreadyContained,
    }));
    r.set_step(Step::Integrating);
    save::<L>(service, &root, &r)?;
    let candidate = if let Some(oid) = r.integration_oid() {
        L::resume_candidate(prepared, oid)?
    } else {
        L::write_commit(prepared)?
    };
    r.set_integration_oid(Some(candidate.oid()));
    save::<L>(service, &root, &r)?;
    boundary(service, &root, FailurePoint::BeforeIntegrationRef)?;
    // Before the cancellation check that precedes the merge, so a stop asked
    // at `integrating` lands before it. A context primary already holds is not
    // merged, and reports nothing (R-14).
    if r.integration_kind() == Some(IntegrationKind::Merged) {
        progress.event(RunEvent::Integrating);
    }
    if cancelled::<L>(service, &request, &r)? {
        return Err(L::Error::interrupted());
    }
    // The merge moves main, the primary's context, so the primary is marked
    // owed an indexing before it does, under the integration's lease, which
    // `candidate` holds: as a synchronization marks the context its local
    // update moves before Git is touched (R-SDD-49), and folder create the
    // primary before it makes a directory. Every store takes that lease, so
    // none can clear the mark before main has moved, and a process lost after
    // the merge leaves the primary reading owed until an indexing stores it:
    // its exit's, a refresh's, or the same request's (the final review's F-1).
    // A mark that cannot be written refuses the integration with nothing
    // moved, as it refuses a folder's creation. A merge refused once the mark
    // is written leaves it, and the next store of the primary clears it. A
    // context the primary already holds is not merged, and marks nothing.
    if r.integration_kind() == Some(IntegrationKind::Merged) {
        mark_contexts_dirty(
            &service.registry_path,
            &root,
            &[ContextKey::Primary],
            RepositoryOperation::RepositorySnapshot,
        )?;
    }
    let integrated = L::apply(candidate)?;
    if integrated == integrate::Integrated::RecoveryRequired {
        // A checkout effect without the ref move leaves the candidate unapplied.
        let unapplied = canonical_repository_root(&root, RepositoryOperation::RepositorySnapshot)
            .ok()
            .is_none_or(|(repo, _)| unapplied_candidate(&repo, &bound_primary, &r));
        if unapplied {
            return Err(L::Error::recovery_required());
        }
        return Ok(recovery::<L>(service, &root, &mut r));
    }
    // The integration's lease is released: record what the move of the primary
    // brought, a failure of which is dropped. A context the primary already
    // held moved nothing.
    if let integrate::Integrated::Merged { oid } = integrated {
        crate::repository::item_merges::record_after_move(
            service,
            &root,
            &r.operation_id(),
            old_primary,
            oid,
        );
    }
    // F4 may exit after the ref and before SQL. No post-effect error escapes.
    if boundary(service, &root, FailurePoint::AfterIntegrationRef).is_err() {
        return Ok(recovery::<L>(service, &root, &mut r));
    }
    r.set_step(Step::Integrated);
    if save::<L>(service, &root, &r).is_err() {
        return Ok(recovery::<L>(service, &root, &mut r));
    }
    Ok(finish_integrated::<L>(
        service,
        &request,
        &bound_primary,
        &mut r,
        io,
        progress,
    ))
}

/// A branch record's run: no integration, no cleanup. Its context is
/// synchronized, its closure written on the context by the lifecycle's
/// hook, and its context published by a child of its own.
#[allow(clippy::too_many_arguments)] // The runner's whole state, as `promote_inner` holds it.
fn promote_branch<L: Lifecycle>(
    lifecycle: &L,
    service: &RepositoryService,
    request: &LifecycleRequest<L::Expectation>,
    config: &RepositoryConfig,
    primary: &str,
    r: &mut L::Record,
    existing: bool,
    observed: Option<&L::Preview>,
    io: &mut impl PromotionIo,
    progress: &mut dyn RunObserver,
) -> Result<L::Output, L::Error> {
    let root = &request.root;
    // The publication child exists: what is left is its.
    if r.primary_sync_id().is_some() {
        return finish_branch::<L>(service, request, Some(config), primary, r, io, progress);
    }
    // A record its lifecycle re-runs by a table: the table, not the two
    // checks below, decides each call (Cycle 04 decision 14).
    if L::reruns_by_table(r) {
        return rerun_branch::<L>(lifecycle, service, request, r, existing, io, progress);
    }
    // Before `closing` (it records a base) the remote the record was made
    // for is the one configured; after it, the answer says.
    if r.base_oid().is_none() && r.remote_name() != config.publication_remote.as_deref() {
        return Err(L::Error::interrupted());
    }
    if !existing {
        boundary(service, root, FailurePoint::AfterConfirmed)?;
    }
    if cancelled::<L>(service, request, r)? {
        if r.step() == Step::Confirmed {
            release_child::<L>(service, request, r, ChildRole::Context);
        }
        return Err(L::Error::interrupted());
    }
    if r.step() == Step::Confirmed && r.synchronizes_context() {
        match context_step::<L>(service, request, primary, r, observed, io, progress) {
            Ok(ContextStep::Synchronized) => (),
            Ok(ContextStep::Gone) => {
                return end_and_refresh::<L>(service, root, r, BranchEnd::ContextGone);
            }
            // A stop with nothing written that only a new prepare gets past
            // (D6): the child is let go and the record ends with its code.
            Err(ContextStop::Child(error))
                if ends_context_child(&error)
                    && let_go::<L>(service, request, r, ChildRole::Context, io)? =>
            {
                return end_and_refresh::<L>(service, root, r, BranchEnd::ContextChild(&error));
            }
            // Any other stop, or an end whose child is retained (a conflict
            // is the user's): the child is left as it stands, kept or not,
            // for the same request, and the record stays `confirmed`.
            Err(ContextStop::Child(error)) => {
                return Err(L::Error::context_synchronization(error));
            }
            Err(ContextStop::Error(error)) => return Err(error),
        }
    }
    if cancelled::<L>(service, request, r)? {
        return Err(L::Error::interrupted());
    }
    if !r.effect_written() || r.step() == Step::ContextSynchronized {
        progress.event(RunEvent::Recording);
    }
    let step = lifecycle.branch_step(service, request, r)?;
    *r = load::<L>(service, root, r.operation_id())?;
    match step {
        BranchStep::Closing => {
            finish_branch::<L>(service, request, Some(config), primary, r, io, progress)
        }
        BranchStep::Finished => Ok(refresh::<L>(service, root, r, false)),
    }
}

/// A branch record its lifecycle re-runs by a table (the design's RR). The
/// table is asked on every call, the first included, once before the context
/// child and again when it stops. It, and not the checks of a closure's
/// branch record (the remote configured while no base is recorded, a
/// cancellation after the child), decides the call's way. A child that
/// completed finishes the record with no further check (RR2, R-26).
fn rerun_branch<L: Lifecycle>(
    lifecycle: &L,
    service: &RepositoryService,
    request: &LifecycleRequest<L::Expectation>,
    r: &mut L::Record,
    existing: bool,
    io: &mut impl PromotionIo,
    progress: &mut dyn RunObserver,
) -> Result<L::Output, L::Error> {
    let root = &request.root;
    // As `promote_inner` does for an existing record: a second call
    // explicitly continues an inter-step cancellation (C17).
    if existing {
        continue_cancellation::<L>(service, root, r)?;
    }
    if !existing {
        boundary(service, root, FailurePoint::AfterConfirmed)?;
    }
    let mut rerun = rerun_table::<L>(service, root, r)?;
    if rerun == BranchRerun::Run {
        if cancelled::<L>(service, request, r)? {
            release_child::<L>(service, request, r, ChildRole::Context);
            return Err(L::Error::interrupted());
        }
        // The attempt this call runs: a new one when `child()` minted it.
        let before = child_id(r, ChildRole::Context);
        rerun = match child::<L>(service, request, r, ChildRole::Context, io, progress) {
            Ok(_) => BranchRerun::Finish,
            Err(error) => {
                if cancelled::<L>(service, request, r)? {
                    release_child::<L>(service, request, r, ChildRole::Context);
                    return Err(L::Error::interrupted());
                }
                if ends_context_child(&error)
                    && let_go::<L>(service, request, r, ChildRole::Context, io)?
                {
                    return end_and_refresh::<L>(service, root, r, BranchEnd::ContextChild(&error));
                }
                // A new attempt that refused its own push with `ExternalChange`
                // sent nothing: once `pushing` is set, that error becomes
                // `RecoveryRequired` (`unverified_push_error`). So it is let
                // go, and the table below settles its intent as unsent and
                // refuses (RR4).
                if child_id(r, ChildRole::Context) != before
                    && matches!(error, SynchronizationError::ExternalChange)
                {
                    let_go::<L>(service, request, r, ChildRole::Context, io)?;
                }
                // What the child left: RR4 after the start or push check
                // cancelled it, or after the child refused its push; RR7
                // after its branch went. Otherwise its own stop stands.
                match rerun_table::<L>(service, root, r)? {
                    BranchRerun::Run => {
                        return Err(L::Error::context_synchronization(Box::new(error)));
                    }
                    ended => ended,
                }
            }
        };
    }
    match rerun {
        BranchRerun::Finish => finish_rerun::<L>(lifecycle, service, request, r),
        BranchRerun::Gone | BranchRerun::Refuse => {
            // A retained child cannot be let go (K-19); nor, until a later
            // call, can one whose acknowledgement left it live.
            if !let_go::<L>(service, request, r, ChildRole::Context, io)? {
                return Err(L::Error::recovery_required());
            }
            if rerun == BranchRerun::Refuse {
                return Err(abandon::<L>(
                    service,
                    root,
                    r,
                    L::Refusal::external_change(),
                ));
            }
            end_and_refresh::<L>(service, root, r, BranchEnd::ContextGone)
        }
        BranchRerun::Run => Err(L::Error::recovery_required()), // cannot arise: a run answers above
    }
}

/// A second call of a request explicitly continues an inter-step
/// cancellation: the record's request is cleared, and the record in hand
/// says so. Child ownership and its acknowledgement are reconciled apart.
fn continue_cancellation<L: Lifecycle>(
    service: &RepositoryService,
    root: &Path,
    r: &mut L::Record,
) -> Result<(), L::Error> {
    if r.cancel_requested() {
        state::with_transaction(service, root, |tx, id| {
            L::clear_cancellation(tx, id, r.operation_id())
        })
        .map_err(mapped::<L::Error>)?;
        r.set_cancel_requested(false);
    }
    Ok(())
}

/// A branch record's end after its context child (the second answer table):
/// the record ends with `end`'s answer, and what it now says is reported.
fn end_and_refresh<L: Lifecycle>(
    service: &RepositoryService,
    root: &Path,
    r: &mut L::Record,
    end: BranchEnd<'_>,
) -> Result<L::Output, L::Error> {
    L::end_branch(service, root, r, end).map_err(mapped::<L::Error>)?;
    *r = load::<L>(service, root, r.operation_id())?;
    Ok(refresh::<L>(service, root, r, false))
}

/// The table's answer for `r`, which it may have recorded on the record (its
/// accepted head, that an attempt may have pushed): `r` is read again.
fn rerun_table<L: Lifecycle>(
    service: &RepositoryService,
    root: &Path,
    r: &mut L::Record,
) -> Result<BranchRerun, L::Error> {
    let rerun = L::rerun(service, root, r).map_err(mapped::<L::Error>)?;
    *r = load::<L>(service, root, r.operation_id())?;
    Ok(rerun)
}

/// RR2: a record whose context child completed, in this call or an earlier
/// one, finishes by `branch_step`. The context it holds is the one the child
/// published or found current (its authority), whether or not the branch is
/// still there.
fn finish_rerun<L: Lifecycle>(
    lifecycle: &L,
    service: &RepositoryService,
    request: &LifecycleRequest<L::Expectation>,
    r: &mut L::Record,
) -> Result<L::Output, L::Error> {
    let root = &request.root;
    if r.step() == Step::Confirmed {
        let authority = match state::with_transaction(service, root, |tx, _| {
            L::child_state(tx, r, ChildRole::Context)
        })
        .map_err(mapped::<L::Error>)?
        {
            ChildState::Complete(stored) => {
                stored.authority.ok_or_else(L::Error::recovery_required)?
            }
            _ => return Err(L::Error::recovery_required()),
        };
        r.set_context_oid(Some(authority.oid()));
        r.set_step(Step::ContextSynchronized);
        save::<L>(service, root, r)?;
        boundary(service, root, FailurePoint::AfterContextSync)?;
    }
    let step = lifecycle.branch_step(service, request, r)?;
    *r = load::<L>(service, root, r.operation_id())?;
    match step {
        BranchStep::Finished => Ok(refresh::<L>(service, root, r, false)),
        BranchStep::Closing => Err(L::Error::recovery_required()),
    }
}

/// A branch record from its publication child on: the child mints, runs
/// and, with its result, answers the record, which completes with that
/// answer stored. A child that stops leaves the record at
/// `publication_pending` for the same request, unless the stop is one the
/// answer table ends the record over; a record whose remote is no longer
/// the one it was made for runs no child, and ends the same way (R-35).
fn finish_branch<L: Lifecycle>(
    service: &RepositoryService,
    request: &LifecycleRequest<L::Expectation>,
    config: Option<&RepositoryConfig>,
    primary: &str,
    r: &mut L::Record,
    io: &mut impl PromotionIo,
    progress: &mut dyn RunObserver,
) -> Result<L::Output, L::Error> {
    let root = &request.root;
    if r.primary_sync_id().is_none() {
        let op = r.operation_id();
        *r = state::with_transaction(service, root, |tx, id| L::begin_publication(tx, id, op))
            .map_err(mapped::<L::Error>)?;
    }
    // A completed child comes first, whatever the configuration or a
    // cancellation says: it cannot be undone, and the child replays it.
    let completed = matches!(
        state::with_transaction(service, root, |tx, _| L::child_state(
            tx,
            r,
            ChildRole::Publication
        )),
        Ok(ChildState::Complete(_))
    );
    let remote_current = config.is_some_and(|config| {
        config.primary_branch == primary && config.publication_remote.as_deref() == r.remote_name()
    });
    let result = if remote_current || completed {
        if !completed && cancelled::<L>(service, request, r)? {
            return Err(publication_cancelled::<L>(service, request, r));
        }
        let result = child::<L>(service, request, r, ChildRole::Publication, io, progress);
        let authority = match &result {
            Ok(SynchronizationOutcome::Published { oid, .. }) => {
                Some(state::SynchronizationAuthority::Published(*oid))
            }
            Ok(SynchronizationOutcome::AlreadyCurrent { oid, .. }) => {
                Some(state::SynchronizationAuthority::AlreadyCurrent(*oid))
            }
            Ok(SynchronizationOutcome::PublishPending { .. }) => {
                r.set_publication(Some(Pub::RecoveryRequired));
                save::<L>(service, root, r)?;
                return Err(L::Error::recovery_required());
            }
            Err(_) => None,
        };
        if let Some(authority) = authority {
            remember_publication(r, &mut None, authority)
                .map_err(|_| L::Error::recovery_required())?;
            save::<L>(service, root, r)?;
            boundary(service, root, FailurePoint::AfterPublication)?;
        } else if result.is_err() && cancelled::<L>(service, request, r)? {
            return Err(publication_cancelled::<L>(service, request, r));
        }
        Some(result)
    } else {
        None
    };
    let answered = L::branch_answer(service, request, r, primary, result.as_ref())
        .map_err(mapped::<L::Error>)?;
    // A child that stopped, or none that ran, is let go before the record
    // completes, or its row would hold the context (R-36). A retained child
    // is not let go: its stop stands.
    let gone = match &answered {
        Some(_) if !matches!(result, Some(Ok(_))) => {
            let_go::<L>(service, request, r, ChildRole::Publication, io)?
        }
        _ => true,
    };
    let (Some(finish), true) = (answered, gone) else {
        // The stop stands: the record keeps its step, with the category.
        let Some(Err(error)) = result else {
            return Err(L::Error::recovery_required());
        };
        r.set_publication(Some(publication_error(&error)));
        save::<L>(service, root, r)?;
        return Err(L::Error::context_synchronization(Box::new(error)));
    };
    boundary(service, root, FailurePoint::BeforeCompletion)?;
    let (op, root_path) = (r.operation_id(), root.as_path());
    let completed = state::with_transaction(service, root_path, |tx, id| {
        L::complete_branch(tx, id, op, &finish)
    });
    #[cfg(test)]
    let completed = super::run_tests::completion_returned(service, root_path, completed);
    let completed = completed.and_then(|()| {
        boundary(
            service,
            root_path,
            FailurePoint::PromotionAfterCompletionCommit,
        )
    });
    // A commit error does not prove rollback. Reopen the real durable
    // authority before returning recovery.
    if completed.is_err()
        && !state::with_transaction(service, root_path, |tx, id| {
            L::reconcile_completion(tx, id, op)
        })
        .unwrap_or(false)
    {
        return Err(L::Error::recovery_required());
    }
    *r = load::<L>(service, root, op)?;
    boundary(service, root, FailurePoint::AfterCompletion)?;
    Ok(refresh::<L>(service, root, r, false))
}

/// A cancellation that stops the publication: its child is let go, and the
/// record says so, at `publication_pending`, for the same request.
fn publication_cancelled<L: Lifecycle>(
    service: &RepositoryService,
    request: &LifecycleRequest<L::Expectation>,
    r: &mut L::Record,
) -> L::Error {
    release_child::<L>(service, request, r, ChildRole::Publication);
    r.set_publication(Some(Pub::Cancelled));
    match save::<L>(service, &request.root, r) {
        Ok(()) => L::Error::interrupted(),
        Err(error) => mapped::<L::Error>(error),
    }
}

/// What a record's context synchronization came to.
enum ContextStep {
    /// The context is as the child left it, and the record says so.
    Synchronized,
    /// The context branch is gone after its child ran.
    Gone,
}
/// What stopped it: the child, with its own error (not a cancellation), or
/// the run.
enum ContextStop<E> {
    Child(Box<SynchronizationError>),
    Error(E),
}
/// The record's step at `confirmed`: the context's child, with a remote that
/// has one to run, then the synchronized context as Git holds it, recorded
/// as `context_synchronized`. A cancellation lets the child go and
/// interrupts the run.
fn context_step<L: Lifecycle>(
    service: &RepositoryService,
    request: &LifecycleRequest<L::Expectation>,
    primary: &str,
    r: &mut L::Record,
    observed: Option<&L::Preview>,
    io: &mut impl PromotionIo,
    progress: &mut dyn RunObserver,
) -> Result<ContextStep, ContextStop<L::Error>> {
    let root = &request.root;
    let stop = |error: RepositoryError| ContextStop::Error(L::Error::from(error));
    // Two previews per attempt: the consent preview, which this call took
    // when it inserted the record, says whether a context child runs. A
    // resumed attempt has none, so with a remote it previews for that.
    let cleanup_only = r.remote_name().is_some()
        && match observed {
            Some(p) => !p.runs_context_child(),
            None => preview::<L>(
                service,
                root,
                r.item_id(),
                request.confirmed_identity.as_ref(),
                Some(&*r),
            )
            .ok()
            .and_then(|p| L::ready(p).ok())
            .is_some_and(|p| !p.runs_context_child()),
        };
    if r.remote_name().is_some()
        && !cleanup_only
        && let Err(error) = child::<L>(service, request, r, ChildRole::Context, io, progress)
    {
        if cancelled::<L>(service, request, r).map_err(stop)? {
            release_child::<L>(service, request, r, ChildRole::Context);
            return Err(ContextStop::Error(L::Error::interrupted()));
        }
        return Err(ContextStop::Child(Box::new(error)));
    }
    // The synchronized context as Git holds it. The integration preview
    // checks it, and the consent, under the integration lease
    // (`prepare_integration_for`); a refusal there abandons as one here
    // did. A context branch that is gone cannot be consented.
    let Some((context, tracking)) =
        synchronized_context::<L>(root, r, primary).map_err(ContextStop::Error)?
    else {
        return Ok(ContextStep::Gone);
    };
    // A contained context ran no child and has no tracking ref: the tip its
    // proven push left guards the delete of its remote branch, which the
    // preview planned only with that evidence (the same read).
    let tracking = match (tracking, r.remote_name()) {
        (None, Some(remote)) if cleanup_only => {
            let plan = RemoteRefPlan::from_configuration(remote, primary)
                .map_err(|_| stop(observe::unavailable(root)))?;
            state::with_transaction(service, root, |tx, id| {
                crate::repository::remote::sync::pushed_tip_in(
                    tx,
                    id,
                    root,
                    &plan,
                    L::KIND.authoring(),
                    r.item_id(),
                )
            })
            .map_err(stop)?
        }
        _ => tracking,
    };
    r.set_context_oid(Some(context));
    r.set_remote_context_oid(tracking);
    r.set_step(Step::ContextSynchronized);
    save::<L>(service, root, r).map_err(stop)?;
    boundary(service, root, FailurePoint::AfterContextSync).map_err(stop)?;
    Ok(ContextStep::Synchronized)
}

/// The context branch's tip and, with a remote, its tracking ref, as a
/// preview reads them (`observe::context_presence`, `observe::remote_facts`);
/// `None` when the context branch is gone.
fn synchronized_context<L: Lifecycle>(
    root: &Path,
    r: &L::Record,
    primary: &str,
) -> Result<Option<(Oid, Option<Oid>)>, L::Error> {
    let (repo, _) = canonical_repository_root(root, RepositoryOperation::RepositorySnapshot)?;
    let Some(context) = observe::reference_oid(&repo, &L::KIND.context_ref(r.item_id()), root)?
    else {
        return Ok(None);
    };
    let tracking = match r.remote_name() {
        Some(remote) => {
            let plan = RemoteRefPlan::from_configuration(remote, primary)
                .map_err(|_| observe::unavailable(root))?;
            let tracking = plan.context(L::KIND.authoring(), r.item_id());
            observe::reference_oid(&repo, tracking.tracking_ref(), root)?
        }
        None => None,
    };
    Ok(Some((context, tracking)))
}
/// The integration request of a synchronized context whose effect is not
/// written: bound to the record and the local primary as a preview reads it
/// (`observe::primary_presence`), with no preview; `None` when the local
/// primary is gone.
fn synchronized_request<L: Lifecycle>(
    root: &Path,
    r: &L::Record,
    primary: &str,
    context: Oid,
) -> Result<Option<integrate::IntegrationRequest<L::Expectation>>, L::Error> {
    let (repo, _) = canonical_repository_root(root, RepositoryOperation::RepositorySnapshot)?;
    let primary_ref = format!("refs/heads/{primary}");
    let Some(primary_oid) = observe::reference_oid(&repo, &primary_ref, root)? else {
        return Ok(None);
    };
    Ok(Some(integrate::IntegrationRequest {
        expected: r.expectation(),
        context: integrate::IntegrationContext {
            item_id: r.item_id().clone(),
            primary_branch: primary.into(),
            oid: context,
        },
        primary_oid,
        publication_remote: r.remote_name().map(str::to_owned),
        tips: None,
    }))
}
/// The integration request of a record whose effect may be written: bound to
/// the record and the local primary as it is now, with no preview.
fn written_request<L: Lifecycle>(
    root: &Path,
    r: &L::Record,
    primary: &str,
    context: Oid,
) -> Result<integrate::IntegrationRequest<L::Expectation>, L::Error> {
    let (repo, _) = canonical_repository_root(root, RepositoryOperation::RepositorySnapshot)?;
    Ok(integrate::IntegrationRequest {
        expected: r.expectation(),
        context: integrate::IntegrationContext {
            item_id: r.item_id().clone(),
            primary_branch: primary.into(),
            oid: context,
        },
        primary_oid: repo
            .refname_to_id(&format!("refs/heads/{primary}"))
            .map_err(|_| L::Error::recovery_required())?,
        publication_remote: r.remote_name().map(str::to_owned),
        tips: None,
    })
}
fn integration_context<R: LifecycleRecord, E: LifecycleError>(
    r: &R,
    primary: &str,
) -> Result<integrate::IntegrationContext, E> {
    Ok(integrate::IntegrationContext {
        item_id: r.item_id().clone(),
        primary_branch: primary.into(),
        // The merged context: a written checkpoint when one exists (R-T1-4).
        oid: r.merged_context().ok_or_else(E::recovery_required)?,
    })
}
struct CancellationObserver<'a, L: Lifecycle> {
    service: &'a RepositoryService,
    request: &'a LifecycleRequest<L::Expectation>,
    record: &'a L::Record,
    /// Where a started child's safe points are told, by its role. An
    /// acknowledgement's are not.
    progress: Option<(&'a mut dyn RunObserver, ChildRole)>,
    /// Whether `child()` restarted the attempt this observer watches (a held
    /// child, RR6) rather than minting a new one. The acknowledgement of a
    /// cancelled row is a restart too.
    restart: bool,
}
impl<L: Lifecycle> SynchronizationObserver for CancellationObserver<'_, L> {
    fn safe_point(&mut self, point: RemoteOperationSafePoint) -> SafePointRequest {
        if let Some((progress, role)) = &mut self.progress {
            progress.event(RunEvent::ChildSafePoint(*role, point));
        }
        // A record its lifecycle re-runs by a table takes a new attempt of its
        // context child only from the head the table accepted, and lets it
        // push only what its own moves made from there: a save between the
        // table and the child's read of its head ends the attempt before its
        // fetch, and one that a merging child took in during its fetch ends it
        // before its push (RR4). An attempt `child()` restarted is a held
        // child, which goes on to its own end unchecked (RR6, decision 15).
        if !self.restart
            && matches!(
                point,
                RemoteOperationSafePoint::BeforeFetch | RemoteOperationSafePoint::BeforePush
            )
            && L::reruns_by_table(self.record)
        {
            match L::admits_context_point(self.service, &self.request.root, self.record, point) {
                Ok(true) => {}
                Ok(false) => return SafePointRequest::Cancel,
                Err(_) => return SafePointRequest::Stop,
            }
        }
        match cancelled::<L>(self.service, self.request, self.record) {
            Ok(true) => SafePointRequest::Cancel,
            Ok(false) => SafePointRequest::Continue,
            Err(_) => SafePointRequest::Stop,
        }
    }
}
fn child_id<R: LifecycleRecord>(r: &R, role: ChildRole) -> Option<OperationId> {
    match role {
        ChildRole::Context => r.context_sync_id(),
        ChildRole::Primary | ChildRole::Publication => r.primary_sync_id(),
    }
}
/// Whether the commits a preview shows are the ones `tips` name: the ticket's
/// branch, and the published primary, which is the base an integration takes
/// (the tracking primary with a publication remote, else the local primary).
fn tips_hold<P: LifecyclePreview>(tips: ClosureTips, preview: &P) -> bool {
    let published = preview
        .tracking_primary()
        .filter(|_| preview.publication_remote().is_some())
        .unwrap_or(preview.primary_oid());
    preview.context_oid() == tips.context && published == tips.published_primary
}
/// `tips_hold`, for the commits the run synchronized to: the record's context
/// and the published primary as Git holds them now.
fn tips_hold_synchronized<L: Lifecycle>(
    tips: ClosureTips,
    root: &Path,
    r: &L::Record,
    primary: &str,
) -> Result<bool, L::Error> {
    let (repo, _) = canonical_repository_root(root, RepositoryOperation::RepositorySnapshot)?;
    Ok(r.context_oid() == Some(tips.context)
        && integrate::published_primary(&repo, primary, r.remote_name())
            == Some(tips.published_primary))
}

/// Whether a stop of a close's context child is transient, which the same
/// request with the same tips continues: decided by the code the binding
/// answers it with, against K-1's closed list. An interruption is a
/// cancellation.
pub(in super::super) fn transient_context_stop(error: &SynchronizationError) -> bool {
    use crate::results::ResultCode;
    transient_code(match error {
        SynchronizationError::Interrupted => ResultCode::Cancelled,
        error => crate::repository::mutation::outcome::synchronization_error_code(error),
    })
}
/// K-1's transient codes: the stop leaves the close unfinished, and the same
/// request continues it.
pub(crate) fn transient_code(code: crate::results::ResultCode) -> bool {
    use crate::results::ResultCode as C;
    matches!(
        code,
        C::Busy
            | C::PollYielding
            | C::TransportUnavailable
            | C::Cancelled
            | C::UnlockRequired
            | C::UnlockFailed
            | C::NoSelectedKey
            | C::KeyUnavailable
            | C::KeyRejected
            | C::HostApprovalRequired
            | C::HostReplacementRequired
    )
}
/// Whether a stop of the primary's publication is transient, by the code the
/// binding answers its category with (`publication_code`).
pub(in super::super) fn transient_publication(category: Pub) -> bool {
    matches!(
        category,
        Pub::Busy | Pub::Yielding | Pub::Transport | Pub::Cancelled
    )
}
/// Whether a stop of the cleanup is transient, by the code the binding answers
/// it with (`reached_code`, `deletion_code`).
pub(in super::super) fn transient_cleanup(category: Clean) -> bool {
    matches!(
        category,
        Clean::Cancelled
            | Clean::RemoteDeletionTransport
            | Clean::RemoteDeletionKey
            | Clean::RemoteDeletionUnlock
            | Clean::RemoteDeletionHost
    )
}

/// The stops of a context child that `ended_if_unresolved` keeps for a
/// lifecycle child, or that only `request cancel` lets go: with nothing
/// written, they end a branch record (D6).
fn ends_context_child(error: &SynchronizationError) -> bool {
    matches!(
        error,
        SynchronizationError::RemoteContextDeleted
            | SynchronizationError::HistoryUnresolved
            | SynchronizationError::TicketClosed
    )
}
/// Lets a stopped child go before its record ends or completes over it
/// (R-36), or its row would hold the context: released when it has nothing
/// to lose, otherwise cancelled and acknowledged. A child that is retained
/// (a conflict, a resolution) is the user's, and is not let go: the answer is
/// `false`, and the caller lets the child's own stop stand. `true` says the
/// child is gone.
fn let_go<L: Lifecycle>(
    service: &RepositoryService,
    request: &LifecycleRequest<L::Expectation>,
    r: &L::Record,
    role: ChildRole,
    io: &mut impl PromotionIo,
) -> Result<bool, L::Error> {
    let root = &request.root;
    release_child::<L>(service, request, r, role);
    let ended = |phase: RemoteOperationPhase| {
        matches!(
            phase,
            RemoteOperationPhase::Cancelled
                | RemoteOperationPhase::Interrupted
                | RemoteOperationPhase::Failed
                | RemoteOperationPhase::Completed
        )
    };
    let mut state = state::with_transaction(service, root, |tx, _| L::child_state(tx, r, role))
        .map_err(mapped::<L::Error>)?;
    if let ChildState::Unowned(stored) = &state
        && !ended(stored.phase)
    {
        acknowledge_cancellation::<L>(service, request, r, role, stored.operation_id, io)
            .map_err(|_| L::Error::recovery_required())?;
        state = state::with_transaction(service, root, |tx, _| L::child_state(tx, r, role))
            .map_err(mapped::<L::Error>)?;
    }
    match state {
        ChildState::Absent | ChildState::Complete(_) => Ok(true),
        ChildState::Unowned(stored) if ended(stored.phase) => Ok(true),
        ChildState::Retained(_) => Ok(false),
        ChildState::Unowned(_) => Err(L::Error::recovery_required()),
    }
}
/// Cancels a child's row and runs the acknowledgement, as a real child does at
/// its first safe point: the row ends. A cancellation acknowledgement may
/// itself return `RecoveryRequired`; the durable state of the row, never that
/// error, decides what comes next.
fn acknowledge_cancellation<L: Lifecycle>(
    service: &RepositoryService,
    request: &LifecycleRequest<L::Expectation>,
    r: &L::Record,
    role: ChildRole,
    child: OperationId,
    io: &mut impl PromotionIo,
) -> Result<(), SynchronizationError> {
    service.cancel_remote_operation(&request.root, child)?;
    let ack = SynchronizeRemoteRequest {
        root: request.root.clone(),
        operation_id: child,
        target: synchronization_target(L::KIND, role, r.item_id()),
        approval: request.approval.clone(),
        confirmed_identity: request.confirmed_identity.clone(),
        restart: true,
    };
    let mut observer = CancellationObserver::<L> {
        service,
        request,
        record: r,
        progress: None,
        restart: true,
    };
    let execution = L::child_execution(r, role)?;
    let _ack_result = io.synchronize(service, ack, &mut observer, &execution);
    Ok(())
}
/// A cancellation that stops the parent lets its stopped child go, or the
/// child's reservation would refuse what the caller does next. The
/// guards and the end of its row are one transaction, in
/// `release_promotion_child`. Nothing proves that no other process still runs
/// the child: one that does is fenced at its next safe point, as `child()`'s
/// retry would fence it, and a new attempt learns of any push by fetching. A
/// failure here leaves the row as it was, for the same request.
fn release_child<L: Lifecycle>(
    service: &RepositoryService,
    request: &LifecycleRequest<L::Expectation>,
    r: &L::Record,
    role: ChildRole,
) {
    let Some(child) = child_id(r, role) else {
        return;
    };
    if let Ok(execution) = L::child_execution(r, role) {
        let _ = service.release_promotion_child(&request.root, child, &execution);
    }
}
fn child<L: Lifecycle>(
    service: &RepositoryService,
    request: &LifecycleRequest<L::Expectation>,
    r: &mut L::Record,
    role: ChildRole,
    io: &mut impl PromotionIo,
    progress: &mut dyn RunObserver,
) -> Result<SynchronizationOutcome, SynchronizationError> {
    let root = &request.root;
    let observed = state::with_transaction(service, root, |tx, _| L::child_state(tx, r, role))?;
    let mut restart = false;
    let mut replace = child_id(r, role).is_none();
    match observed {
        ChildState::Complete(stored) => {
            return stored_child_outcome(L::KIND, &stored, role, r.item_id());
        }
        ChildState::Retained(_) => restart = true,
        // Busy/yielding insert no child row. A bound but unrun attempt can be
        // retired safely too; its replacement is persisted before execution.
        ChildState::Absent => replace = true,
        ChildState::Unowned(stored) => {
            // Released resolution history continues a nonterminal child, but
            // cannot resurrect a terminal cancellation/failure. Retained
            // ownership was classified first, so replacing a terminal unowned
            // child below still requires actual absence of pending artifacts.
            if !matches!(
                stored.phase,
                RemoteOperationPhase::Cancelled
                    | RemoteOperationPhase::Failed
                    | RemoteOperationPhase::Completed
            ) && state::with_transaction(service, root, |tx, _| {
                reservation::promotion_child_has_resolution(tx, &stored)
            })? {
                restart = true;
            } else {
                // IdentityRequired is the one no-candidate continuation. It has an
                // identity step/window, classified as retained by Task 5's seam.
                // All other unowned failed attempts retire their active slot first.
                if !matches!(
                    stored.phase,
                    RemoteOperationPhase::Cancelled
                        | RemoteOperationPhase::Interrupted
                        | RemoteOperationPhase::Failed
                ) {
                    acknowledge_cancellation::<L>(
                        service,
                        request,
                        r,
                        role,
                        stored.operation_id,
                        io,
                    )?;
                }
                // A cancellation acknowledgement may itself return RecoveryRequired;
                // durable ownership/terminal state, never that error, decides.
                let retired =
                    state::with_transaction(service, root, |tx, _| L::child_state(tx, r, role))?;
                match retired {
                    ChildState::Complete(stored) => {
                        return stored_child_outcome(L::KIND, &stored, role, r.item_id());
                    }
                    ChildState::Unowned(stored)
                        if matches!(
                            stored.phase,
                            RemoteOperationPhase::Cancelled
                                | RemoteOperationPhase::Interrupted
                                | RemoteOperationPhase::Failed
                        ) =>
                    {
                        replace = true
                    }
                    ChildState::Retained(_) => restart = true,
                    _ => return Err(SynchronizationError::RecoveryRequired),
                }
            }
        }
    }
    if replace {
        *r = state::with_transaction(service, root, |tx, id| {
            L::next_attempt(tx, id, r.operation_id(), role)
        })?;
        restart = false;
    }
    progress.event(RunEvent::ChildStarting(role));
    let mut observer = CancellationObserver::<L> {
        service,
        request,
        record: &*r,
        progress: Some((progress, role)),
        restart,
    };
    let execution = L::child_execution(r, role)?;
    let result = io.synchronize(
        service,
        SynchronizeRemoteRequest {
            root: root.clone(),
            operation_id: child_id(r, role).ok_or(SynchronizationError::RecoveryRequired)?,
            target: synchronization_target(L::KIND, role, r.item_id()),
            approval: request.approval.clone(),
            confirmed_identity: request.confirmed_identity.clone(),
            restart,
        },
        &mut observer,
        &execution,
    );
    // Durable completion wins over both a lost outer return and a concurrent
    // cancellation. Cancellation can stop unfinished work, not undo authority.
    match state::with_transaction(service, root, |tx, _| L::child_state(tx, r, role))? {
        ChildState::Complete(stored) => stored_child_outcome(L::KIND, &stored, role, r.item_id()),
        _ => {
            if result.is_err() && cancelled::<L>(service, request, r)? {
                return Err(SynchronizationError::Interrupted);
            }
            match result {
                Ok(SynchronizationResult::Complete(o)) => Ok(o),
                Ok(SynchronizationResult::IndexPending(p)) => Ok(p.authoritative),
                Err(e) => Err(e),
            }
        }
    }
}
fn synchronization_target(
    kind: LifecycleKind,
    role: ChildRole,
    item: &ItemId,
) -> SynchronizationTarget {
    match role {
        ChildRole::Primary => SynchronizationTarget::Primary,
        ChildRole::Context | ChildRole::Publication => SynchronizationTarget::Context {
            kind: kind.authoring(),
            item_id: item.clone(),
        },
    }
}
fn stored_child_outcome(
    kind: LifecycleKind,
    stored: &state::StoredRemoteOperation,
    role: ChildRole,
    item: &ItemId,
) -> Result<SynchronizationOutcome, SynchronizationError> {
    let target = synchronization_target(kind, role, item);
    match stored
        .authority
        .ok_or(SynchronizationError::RecoveryRequired)?
    {
        state::SynchronizationAuthority::Published(oid) => {
            Ok(SynchronizationOutcome::Published { target, oid })
        }
        state::SynchronizationAuthority::AlreadyCurrent(oid) => {
            Ok(SynchronizationOutcome::AlreadyCurrent { target, oid })
        }
    }
}
fn publication_error(error: &SynchronizationError) -> Pub {
    match error {
        SynchronizationError::ConflictPending { .. } => Pub::Conflict,
        SynchronizationError::PushRejected => Pub::Rejected,
        SynchronizationError::Transport(_) => Pub::Transport,
        SynchronizationError::IdentityRequired { .. } => Pub::Identity,
        SynchronizationError::Busy => Pub::Busy,
        // The child waited for a live operation in its way, its primary's
        // sync hand-off among them, until the wait was spent (decision 34).
        SynchronizationError::Repository(error)
            if error.kind == RepositoryErrorKind::RepositoryBusy && error.blocker().is_some() =>
        {
            Pub::Busy
        }
        SynchronizationError::PollYielding => Pub::Yielding,
        SynchronizationError::Interrupted => Pub::Cancelled,
        _ => Pub::RecoveryRequired,
    }
}

/// Exact publication evidence already returned by this frame's child, bound to
/// its child ID. It is not a new journal/claim and cannot be reused for a peer's
/// replacement attempt. Authority is immutable once stored by synchronization.
#[derive(Clone, Copy)]
struct KnownPublication {
    child: OperationId,
    authority: state::SynchronizationAuthority,
}
fn remember_publication<R: LifecycleRecord>(
    r: &mut R,
    known: &mut Option<KnownPublication>,
    authority: state::SynchronizationAuthority,
) -> Result<(), Clean> {
    *known = Some(KnownPublication {
        child: r.primary_sync_id().ok_or(Clean::RecoveryRequired)?,
        authority,
    });
    r.set_publication(Some(match authority {
        state::SynchronizationAuthority::Published(_) => Pub::Published,
        state::SynchronizationAuthority::AlreadyCurrent(_) => Pub::AlreadyCurrent,
    }));
    r.set_step(Step::Published);
    r.set_cleanup(None);
    Ok(())
}
/// Read one coherent authority view without taking SQLite's writer reservation.
/// Failure/absence is never evidence for a publication OID or completion kind.
fn primary_authority<L: Lifecycle>(
    service: &RepositoryService,
    root: &Path,
    r: &L::Record,
) -> Result<Option<state::SynchronizationAuthority>, RepositoryError> {
    if r.primary_sync_id().is_none() {
        return Ok(None);
    }
    let operation = RepositoryOperation::RepositorySnapshot;
    service.require_index_available(operation, Some(root))?;
    let _guard = cache_read_guard(&service.registry_path, root, operation)?;
    let mut connection = open_registry_read_only(&service.registry_path)?;
    let transaction = connection
        .transaction()
        .map_err(|_| state::recovery_required())?;
    let id = transaction
        .query_row(
            "SELECT id FROM repositories WHERE root_path=?1",
            [registry_root_key(root, operation)?],
            |row| row.get::<_, i64>(0),
        )
        .optional()
        .map_err(|_| state::recovery_required())?
        .ok_or_else(state::recovery_required)?;
    if id != r.repository_id() {
        return Err(state::recovery_required());
    }
    Ok(match L::child_state(&transaction, r, ChildRole::Primary)? {
        ChildState::Complete(child) => child.authority,
        _ => None,
    })
}

fn finish_integrated<L: Lifecycle>(
    service: &RepositoryService,
    request: &LifecycleRequest<L::Expectation>,
    primary: &str,
    r: &mut L::Record,
    io: &mut impl PromotionIo,
    progress: &mut dyn RunObserver,
) -> L::Output {
    let mut known = None;
    if let Err(category) = finish_steps::<L>(service, request, primary, r, io, progress, &mut known)
    {
        // A concurrent same-ID executor may have completed while this child's
        // index handoff was outside the lease. Stored completion outranks this
        // executor's now-obsolete unfinished-step snapshot.
        if let Ok(stored) = load::<L>(service, &request.root, r.operation_id())
            && stored.step() == Step::Complete
            && stored.item_id() == r.item_id()
            && stored.expectation() == r.expectation()
        {
            return refresh_with_publication::<L>(service, &request.root, &stored, true, known);
        }
        r.set_cleanup(Some(category));
        let _ = save::<L>(service, &request.root, r);
    }
    refresh_with_publication::<L>(service, &request.root, r, false, known)
}
fn finish_steps<L: Lifecycle>(
    service: &RepositoryService,
    request: &LifecycleRequest<L::Expectation>,
    primary: &str,
    r: &mut L::Record,
    io: &mut impl PromotionIo,
    progress: &mut dyn RunObserver,
    known: &mut Option<KnownPublication>,
) -> Result<(), Clean> {
    let mut owner = None;
    let stopped = finish_steps_owning::<L>(
        service, request, primary, r, io, progress, known, &mut owner,
    );
    // A close with tips that stops past its checkpoint for a reason that is
    // not transient leaves its operation to Manyhands' recovery, and no
    // reservation held: the cleanup's own slot ends, interrupted, as a
    // process lost at the stop would leave it. A transient stop keeps it, for
    // the same request. The operation is not ended: `restart_remote_lifecycle`
    // takes the slot again for the same ID.
    if let (Err(category), Some(owner), true) = (&stopped, &owner, request.tips.is_some())
        && !transient_cleanup(*category)
    {
        let _ = state::with_transaction(service, root_of(request), |tx, id| {
            reservation::owned(service, tx, id, owner)?;
            lifecycle_record::interrupt_parent_row(tx, id, r.operation_id())
        });
    }
    stopped
}
fn root_of<E>(request: &LifecycleRequest<E>) -> &Path {
    &request.root
}
#[allow(clippy::too_many_arguments)] // `finish_steps`' state, and the slot it takes.
fn finish_steps_owning<L: Lifecycle>(
    service: &RepositoryService,
    request: &LifecycleRequest<L::Expectation>,
    primary: &str,
    r: &mut L::Record,
    io: &mut impl PromotionIo,
    progress: &mut dyn RunObserver,
    known: &mut Option<KnownPublication>,
    owner: &mut Option<RemoteReservation>,
) -> Result<(), Clean> {
    let root = &request.root;
    let recovery = |_| Clean::RecoveryRequired;
    // A prior executor may have durably completed this exact primary child but
    // stopped before acknowledging it in the parent. Consume that authority
    // before configuration/cancellation can classify publication as unfinished.
    // This probe never mints, reserves, restarts or invokes a child/transport.
    if matches!(r.step(), Step::Integrated | Step::PublicationPending) && r.remote_name().is_some()
    {
        match primary_authority::<L>(service, root, r) {
            Ok(Some(authority)) => {
                remember_publication(r, known, authority)?;
                save::<L>(service, root, r).map_err(recovery)?;
                boundary(service, root, FailurePoint::AfterPublication).map_err(recovery)?;
            }
            Ok(None) => (),
            Err(_) => {
                // Uncertain child ownership/authority is publication recovery,
                // not cleanup recovery; never start a replacement or cleanup.
                r.set_publication(Some(Pub::RecoveryRequired));
                r.set_step(Step::PublicationPending);
                save::<L>(service, root, r).map_err(recovery)?;
                return Err(Clean::AwaitingPublication);
            }
        }
    }
    let ConfigurationInspection::Valid(config) = read_configuration(root).map_err(recovery)? else {
        return Err(Clean::RecoveryRequired);
    };
    if config.primary_branch != primary || config.publication_remote.as_deref() != r.remote_name() {
        return Err(Clean::RecoveryRequired);
    }
    if cancelled::<L>(service, request, r).map_err(recovery)? {
        if matches!(r.step(), Step::Integrated | Step::PublicationPending) {
            release_child::<L>(service, request, r, ChildRole::Primary);
            r.set_publication(Some(Pub::Cancelled));
            r.set_step(Step::PublicationPending);
        }
        return Err(Clean::Cancelled);
    }
    if matches!(r.step(), Step::Integrated | Step::PublicationPending) {
        if r.remote_name().is_none() {
            r.set_step(Step::PublicationPending);
            r.set_publication(Some(Pub::NoPublicationRemote));
            r.set_cleanup(None);
        } else {
            match child::<L>(service, request, r, ChildRole::Primary, io, progress) {
                Ok(SynchronizationOutcome::Published { oid, .. }) => {
                    remember_publication(
                        r,
                        known,
                        state::SynchronizationAuthority::Published(oid),
                    )?;
                }
                Ok(SynchronizationOutcome::AlreadyCurrent { oid, .. }) => {
                    remember_publication(
                        r,
                        known,
                        state::SynchronizationAuthority::AlreadyCurrent(oid),
                    )?;
                }
                Ok(_) => {
                    r.set_publication(Some(Pub::RecoveryRequired));
                    r.set_step(Step::PublicationPending);
                }
                Err(error) => {
                    if cancelled::<L>(service, request, r).unwrap_or(false) {
                        release_child::<L>(service, request, r, ChildRole::Primary);
                    } else if request.tips.is_some()
                        && !transient_publication(publication_error(&error))
                    {
                        // The close ends here for the operator: the child
                        // is let go, so that its reservation is not held
                        // (a retained child, which a close that refuses
                        // divergence should not leave, is left as it is).
                        let _ = let_go::<L>(service, request, r, ChildRole::Primary, io);
                    }
                    r.set_publication(Some(publication_error(&error)));
                    r.set_step(Step::PublicationPending);
                }
            }
        }
        save::<L>(service, root, r).map_err(recovery)?;
        if r.remote_name().is_some() && r.step() == Step::PublicationPending {
            return Err(Clean::AwaitingPublication);
        }
        boundary(service, root, FailurePoint::AfterPublication).map_err(recovery)?;
    }
    if cancelled::<L>(service, request, r).map_err(recovery)? {
        return Err(Clean::Cancelled);
    }
    progress.event(RunEvent::CleaningUp);
    require_configuration(root, primary, r.remote_name())?;
    // The merged context: what integration merged and the context branch now
    // holds. For promotion it is `context_oid`; for a closure, the checkpoint
    // (or an adopted synchronization over it) once written.
    let oid = r.merged_context().ok_or(Clean::RecoveryRequired)?;
    // P-1: the full check of the worktree runs inside its removal, and a
    // cheap one of its head and status just before the remote delete, so a
    // dirty worktree still stops it. When a remote delete is due, the full
    // check is asked here too, before the cleanup reserves (R-SDD-73): a
    // stopped cleanup that holds its reservation refuses every write, refresh
    // and poll of the repository, its exit's own index step included, so
    // whatever is already there, dirt or a repository nested in an ignored
    // directory or one that cannot be read, stops it with nothing reserved
    // and the remote branch kept, as before P-1. Only what appears after this
    // check, and that the cheap one cannot see, stops it after the delete.
    // With no remote delete to make nothing is reserved, and the full check
    // inside the removal alone decides.
    if r.remote_name().is_some()
        && r.remote_deletion_required()
        && matches!(r.step(), Step::Published | Step::PublicationPending)
    {
        let cleanup = ContextCleanup::acquire(root).map_err(recovery)?;
        match cleanup.full_check(service, L::KIND.authoring(), r.item_id(), oid) {
            Precheck::Ok => (),
            _ => return Err(Clean::ContextChanged),
        }
    }
    let plan = r
        .remote_name()
        .map(|name| RemoteRefPlan::from_configuration(name, primary))
        .transpose()
        .map_err(|_| Clean::RecoveryRequired)?;
    let needs_owner = plan.is_some() && r.remote_deletion_required();
    let mut configuration = None;
    if needs_owner {
        let plan = plan.as_ref().ok_or(Clean::RecoveryRequired)?;
        let frozen = service
            .observation_configuration(root, plan)
            .map_err(recovery)?;
        state::with_transaction(service, root, |tx, id| {
            state::configure_endpoints(tx, id, plan, &frozen.endpoint_digest())?;
            if let Some(child) = r.primary_sync_id() {
                let child =
                    state::read_operation(tx, id, child)?.ok_or_else(state::recovery_required)?;
                if child.generation != state::generation(tx, id)? {
                    return Err(state::recovery_required());
                }
            }
            Ok(())
        })
        .map_err(recovery)?;
        let target = RemoteOperationTarget::for_context(
            plan,
            L::KIND.action(),
            L::KIND.authoring(),
            r.item_id().clone(),
        )
        .map_err(|_| Clean::RecoveryRequired)?;
        let exists = state::with_transaction(service, root, |tx, id| {
            Ok(state::read_operation(tx, id, r.operation_id())?.is_some())
        })
        .map_err(recovery)?;
        // A new reservation waits for a live holder in its way, a live sync
        // hand-off of its item or of the primary among them, as a new
        // synchronization does (decision 34), holding nothing. A restart takes
        // up its own row and is answered at once. Its `busy` once the wait is
        // spent has no cleanup category of its own: it stops as a refusal.
        *owner = Some(
            match if exists {
                service.restart_remote_lifecycle(L::KIND, root, r.operation_id(), &target)
            } else {
                service.reserving(root, r.operation_id(), || {
                    service.reserve_remote_operation(root, r.operation_id(), &target)
                })
            }
            .map_err(recovery)?
            {
                RemoteReservationOutcome::Reserved(o) => o,
                _ => return Err(Clean::RecoveryRequired),
            },
        );
        safe(
            service,
            root,
            owner.as_ref().unwrap(),
            RemoteOperationSafePoint::BeforeTransport,
        )?;
        configuration = Some(frozen);
    }
    if matches!(r.step(), Step::Published | Step::PublicationPending)
        && let Some(plan) = plan.as_ref()
    {
        if needs_owner {
            boundary(service, root, FailurePoint::BeforeRemoteDeletion).map_err(recovery)?;
            if cancelled::<L>(service, request, r).map_err(recovery)? {
                return Err(Clean::Cancelled);
            }
            validate_cleanup_owner(
                service,
                root,
                owner.as_ref(),
                Some(plan),
                configuration.as_ref(),
                primary,
            )?;
            {
                // P-1's cheap check before the delete. A repository nested in
                // an ignored directory, or one that cannot be read, that has
                // appeared since the full check before the reservation is left
                // to the full check inside the removal, which then stops the
                // cleanup after the delete.
                let cleanup = ContextCleanup::acquire(root).map_err(recovery)?;
                match cleanup.precheck_head_and_status(
                    service,
                    L::KIND.authoring(),
                    r.item_id(),
                    oid,
                ) {
                    Precheck::Ok => (),
                    _ => return Err(Clean::ContextChanged),
                }
            } // Drop the precheck lease before credentials/advertisement/delete.
            // T(C) is the fetched, pre-push observation, not necessarily the
            // context tip the child verified as published. Keep that tracking
            // evidence for guarded local retirement, but guard the remote delete
            // with the child's durable publication authority. A lifecycle that
            // ran no context child chooses its own guard (R-T3-3).
            let published = state::with_transaction(service, root, |tx, _| {
                match L::child_state(tx, r, ChildRole::Context)? {
                    ChildState::Complete(child) => child
                        .authority
                        .map(|authority| Some(authority.oid()))
                        .ok_or_else(state::recovery_required),
                    ChildState::Absent => Ok(None),
                    _ => Err(state::recovery_required()),
                }
            })
            .map_err(recovery)?;
            let published_context = r
                .remote_delete_guard(published)
                .ok_or(Clean::RecoveryRequired)?;
            // The safe point is passed once the call's advertisement is seen,
            // before the guarded update is sent.
            let mut before_send = |_: Option<Oid>| {
                Ok(
                    match service.remote_safe_point(
                        root,
                        owner.as_ref().unwrap(),
                        RemoteOperationSafePoint::AfterAdvertisement,
                    )? {
                        RemoteSafePointOutcome::Continue => BeforeSend::Send,
                        _ => BeforeSend::Held,
                    },
                )
            };
            let observed = io
                .delete(
                    service,
                    VerifySshTransportRequest {
                        root: root.clone(),
                        direction: SshDirection::Delete,
                        approval: request.approval.clone(),
                    },
                    plan,
                    owner.as_ref().unwrap(),
                    configuration.as_ref().unwrap(),
                    published_context,
                    r.item_id(),
                    &mut before_send,
                )
                .map_err(|e| match &e {
                    // The reservation's own boundary refuses a run asked to
                    // stop, around the transport call and with no word of it.
                    // A rejection, a key or a transport failure is its own.
                    SynchronizationError::Repository(error)
                        if error.kind == RepositoryErrorKind::RecoveryRequired
                            && cancelled::<L>(service, request, r).unwrap_or(false) =>
                    {
                        Clean::Cancelled
                    }
                    _ => deletion_error(&e),
                })?;
            // A call held at its safe point is the stop that safe point took.
            if observed == RemoteDeletion::Held {
                return Err(Clean::Cancelled);
            }
            safe(
                service,
                root,
                owner.as_ref().unwrap(),
                RemoteOperationSafePoint::AfterAdvertisement,
            )?;
            match observed {
                RemoteDeletion::Absent | RemoteDeletion::Sent(DeleteObservation::Deleted) => (),
                RemoteDeletion::Held => return Err(Clean::Cancelled),
                RemoteDeletion::Moved(_) | RemoteDeletion::Sent(DeleteObservation::Changed(_)) => {
                    return Err(Clean::RemoteContextChanged);
                }
                RemoteDeletion::Sent(DeleteObservation::StillPresent(_)) => {
                    return Err(Clean::RemoteDeletionRejected);
                }
            }
        }
        r.set_step(Step::RemoteDeleted);
        r.set_cleanup(None);
        save::<L>(service, root, r).map_err(recovery)?;
        boundary(service, root, FailurePoint::AfterRemoteDeletion).map_err(recovery)?;
    } else if let Some(owner) = &owner {
        // Restart from a local cleanup step needs no network. Re-establish the
        // exact safe-point evidence under the new epoch before SQL completion.
        safe(
            service,
            root,
            owner,
            RemoteOperationSafePoint::AfterAdvertisement,
        )?;
    }
    if cancelled::<L>(service, request, r).map_err(recovery)? {
        return Err(Clean::Cancelled);
    }
    let cleanup = ContextCleanup::acquire(root).map_err(recovery)?;
    validate_cleanup_owner(
        service,
        root,
        owner.as_ref(),
        plan.as_ref(),
        configuration.as_ref(),
        primary,
    )?;
    // No check here (P-1): the removal's own full check refuses, once
    // `worktree_removing` is recorded, and the same request resumes it. In
    // the attempt that records it no prune has run, so that check answers
    // first (`remove_fresh_context_worktree`), as the check here did; a
    // resume keeps the removal's own reading of a prune that may have begun.
    let fresh = matches!(
        r.step(),
        Step::PublicationPending | Step::RemoteDeleted | Step::Published
    );
    if fresh {
        r.set_step(Step::WorktreeRemoving);
        save::<L>(service, root, r).map_err(recovery)?;
    }
    if r.step() == Step::WorktreeRemoving {
        boundary(service, root, FailurePoint::DuringWorktreeRemoval).map_err(recovery)?;
        if cancelled::<L>(service, request, r).map_err(recovery)? {
            return Err(Clean::Cancelled);
        }
        validate_cleanup_owner(
            service,
            root,
            owner.as_ref(),
            plan.as_ref(),
            configuration.as_ref(),
            primary,
        )?;
        cleanup
            .mark_context_owed(service, r.item_id())
            .map_err(recovery)?;
        let removal = if fresh {
            cleanup.remove_fresh_context_worktree(service, L::KIND.authoring(), r.item_id(), oid)
        } else {
            cleanup.remove_context_worktree(service, L::KIND.authoring(), r.item_id(), oid)
        };
        match removal {
            WorktreeRemoval::Removed => {
                #[cfg(test)]
                super::run_tests::local_effect(service, root, "worktree_remove");
            }
            WorktreeRemoval::AlreadyAbsent => (),
            WorktreeRemoval::Changed => return Err(Clean::ContextChanged),
            WorktreeRemoval::RecoveryRequired => return Err(Clean::RecoveryRequired),
        }
        r.set_step(Step::WorktreeRemoved);
        r.set_cleanup(None);
        save::<L>(service, root, r).map_err(recovery)?;
    }
    if cancelled::<L>(service, request, r).map_err(recovery)? {
        return Err(Clean::Cancelled);
    }
    if r.step() == Step::WorktreeRemoved {
        boundary(service, root, FailurePoint::BeforeBranchDeletion).map_err(recovery)?;
        if cancelled::<L>(service, request, r).map_err(recovery)? {
            return Err(Clean::Cancelled);
        }
        validate_cleanup_owner(
            service,
            root,
            owner.as_ref(),
            plan.as_ref(),
            configuration.as_ref(),
            primary,
        )?;
        cleanup
            .mark_context_owed(service, r.item_id())
            .map_err(recovery)?;
        match cleanup.delete_context_branch(L::KIND.authoring(), r.item_id(), oid) {
            BranchDeletion::Deleted => {
                #[cfg(test)]
                super::run_tests::local_effect(service, root, "branch_delete");
            }
            BranchDeletion::AlreadyAbsent => (),
            BranchDeletion::Changed => return Err(Clean::ContextChanged),
        }
        r.set_step(Step::BranchDeleted);
        save::<L>(service, root, r).map_err(recovery)?;
    }
    if cancelled::<L>(service, request, r).map_err(recovery)? {
        return Err(Clean::Cancelled);
    }
    if r.step() != Step::BranchDeleted {
        return Err(Clean::RecoveryRequired);
    }
    // T4-1: durable branch_deleted, then Git first with its absence guard held
    // through ONE transaction for history, retirement, parent, reservation.
    validate_cleanup_owner(
        service,
        root,
        owner.as_ref(),
        plan.as_ref(),
        configuration.as_ref(),
        primary,
    )?;
    boundary(service, root, FailurePoint::BeforeCompletion).map_err(recovery)?;
    if cancelled::<L>(service, request, r).map_err(recovery)? {
        return Err(Clean::Cancelled);
    }
    cleanup
        .require_local_cleanup_absent(L::KIND.authoring(), r.item_id())
        .map_err(|error| match error {
            TrackingDeletion::Changed => Clean::ContextChanged,
            TrackingDeletion::RecoveryRequired => Clean::RecoveryRequired,
        })?;
    // A permitted poll between publication and F6 may fetch the just-published
    // context into T(C). Both the original fetched value and this exact durable
    // child authority are bound evidence; arbitrary/newer or symbolic refs are
    // still refused by the guarded cleanup helper.
    let mut expected_tracking = r.remote_context_oid();
    if let Some(plan) = &plan {
        let published = state::with_transaction(service, root, |tx, _| {
            Ok(match L::child_state(tx, r, ChildRole::Context)? {
                ChildState::Complete(child) => child.authority.map(|a| a.oid()),
                _ => None,
            })
        })
        .map_err(recovery)?;
        let repo = git2::Repository::open(root).map_err(|_| Clean::RecoveryRequired)?;
        let target = plan.context(L::KIND.authoring(), r.item_id());
        match repo.find_reference(target.tracking_ref()) {
            Ok(reference) if published.is_some() && reference.target() == published => {
                expected_tracking = published
            }
            Ok(_) => (),
            Err(error) if error.code() == git2::ErrorCode::NotFound => (),
            Err(_) => return Err(Clean::RecoveryRequired),
        }
    }
    let evidence = cleanup
        .delete_tracking_ref(
            plan.as_ref(),
            L::KIND.authoring(),
            r.item_id(),
            expected_tracking,
            r.operation_id(),
            oid,
        )
        .map_err(|_| Clean::RecoveryRequired)?;
    #[cfg(test)]
    super::run_tests::tracking_deleted(service, root);
    boundary(service, root, FailurePoint::PromotionAfterTrackingDeletion).map_err(recovery)?;
    let completed = state::with_transaction(service, root, |tx, id| {
        // Reappearance after the Git tracking effect is also a refusal, with
        // SQL history/retirement/parent/owner unchanged by transaction rollback.
        cleanup
            .require_local_cleanup_absent(L::KIND.authoring(), r.item_id())
            .map_err(|_| state::recovery_required())?;
        L::complete_record(tx, service, id, r.operation_id(), &evidence, owner.as_ref())
    });
    #[cfg(test)]
    let completed = super::run_tests::completion_returned(service, root, completed);
    let completed = completed
        .and_then(|()| boundary(service, root, FailurePoint::PromotionAfterCompletionCommit));
    // A commit error does not prove rollback. Reopen the real durable authority
    // before returning recovery, retaining the Git absence guard throughout.
    if completed.is_err()
        && !state::with_transaction(service, root, |tx, id| {
            L::reconcile_completion(tx, id, r.operation_id())
        })
        .unwrap_or(false)
    {
        return Err(Clean::RecoveryRequired);
    }
    r.set_step(Step::Complete);
    r.set_cleanup(None);
    drop(evidence);
    drop(cleanup);
    boundary(service, root, FailurePoint::AfterCompletion).map_err(recovery)?;
    Ok(())
}
pub(super) fn safe(
    service: &RepositoryService,
    root: &Path,
    owner: &RemoteReservation,
    point: RemoteOperationSafePoint,
) -> Result<(), Clean> {
    match service
        .remote_safe_point(root, owner, point)
        .map_err(|_| Clean::RecoveryRequired)?
    {
        RemoteSafePointOutcome::Continue => Ok(()),
        _ => Err(Clean::Cancelled),
    }
}
pub(in super::super) fn validate_cleanup_owner(
    service: &RepositoryService,
    root: &Path,
    owner: Option<&RemoteReservation>,
    plan: Option<&RemoteRefPlan>,
    configuration: Option<&ObservationConfiguration>,
    primary: &str,
) -> Result<(), Clean> {
    require_configuration(root, primary, plan.map(RemoteRefPlan::remote_name))?;
    if let Some(owner) = owner {
        state::with_transaction(service, root, |tx, id| {
            reservation::owned(service, tx, id, owner)?;
            Ok(())
        })
        .map_err(|_| Clean::RecoveryRequired)?;
    }
    if let (Some(plan), Some(configuration)) = (plan, configuration)
        && !service
            .synchronization_configuration_matches(root, plan, configuration)
            .unwrap_or(false)
    {
        return Err(Clean::RecoveryRequired);
    }
    Ok(())
}
pub(in super::super) fn require_configuration(
    root: &Path,
    primary: &str,
    remote: Option<&str>,
) -> Result<(), Clean> {
    match read_configuration(root) {
        Ok(ConfigurationInspection::Valid(config))
            if config.primary_branch == primary
                && config.publication_remote.as_deref() == remote =>
        {
            Ok(())
        }
        _ => Err(Clean::RecoveryRequired),
    }
}
pub(super) fn deletion_error(error: &SynchronizationError) -> Clean {
    if matches!(error, SynchronizationError::Interrupted) {
        return Clean::Cancelled;
    }
    if let SynchronizationError::Transport(error) = error {
        match error.kind {
            SshTransportErrorKind::PushRejected => Clean::RemoteDeletionRejected,
            SshTransportErrorKind::ConfigurationInvalid
            | SshTransportErrorKind::PublicationRemoteMissing
            | SshTransportErrorKind::UsernameRequired
            | SshTransportErrorKind::EndpointChanged => Clean::RemoteDeletionConfiguration,
            SshTransportErrorKind::NoSelectedKey
            | SshTransportErrorKind::KeyMissing
            | SshTransportErrorKind::KeyUnreadable
            | SshTransportErrorKind::KeySourceChanged
            | SshTransportErrorKind::SelectionChanged
            | SshTransportErrorKind::KeyInvalidOrUnsupported
            | SshTransportErrorKind::KeyRejected => Clean::RemoteDeletionKey,
            SshTransportErrorKind::UnlockCancelled
            | SshTransportErrorKind::ProviderUnavailable
            | SshTransportErrorKind::UnlockFailed => Clean::RemoteDeletionUnlock,
            SshTransportErrorKind::HostApprovalRequired { .. }
            | SshTransportErrorKind::HostReplacementRequired { .. }
            | SshTransportErrorKind::HostTrustChanged
            | SshTransportErrorKind::HostVerificationUnavailable => Clean::RemoteDeletionHost,
            _ => Clean::RemoteDeletionTransport,
        }
    } else if matches!(error, SynchronizationError::PushRejected) {
        Clean::RemoteDeletionRejected
    } else {
        Clean::RecoveryRequired
    }
}
fn recovery<L: Lifecycle>(
    service: &RepositoryService,
    root: &Path,
    r: &mut L::Record,
) -> L::Output {
    r.set_cleanup(Some(Clean::RecoveryRequired));
    let _ = save::<L>(service, root, r);
    refresh::<L>(service, root, r, false)
}
fn refresh<L: Lifecycle>(
    service: &RepositoryService,
    root: &Path,
    r: &L::Record,
    replay: bool,
) -> L::Output {
    refresh_with_publication::<L>(service, root, r, replay, None)
}
fn refresh_with_publication<L: Lifecycle>(
    service: &RepositoryService,
    root: &Path,
    r: &L::Record,
    replay: bool,
    known: Option<KnownPublication>,
) -> L::Output {
    let outcome = make_outcome::<L>(service, root, r, known);
    // What a branch record changed is its item's context alone: nothing of
    // it reaches the primary.
    let branch = r.path() == RecordPath::Branch;
    let branch_contexts = [ContextKey::Item(r.item_id().clone())];
    // A replay is complete once the index holds what this lifecycle
    // changed, whatever other contexts are owed.
    if replay
        && if branch {
            service.contexts_indexed(root, &branch_contexts)
        } else {
            service.lifecycle_indexed(root, r.item_id())
        }
    {
        return L::complete(outcome);
    }
    // Past integration, what the lifecycle and its children changed is its
    // two contexts (`lifecycle_contexts`): the primary, which its merge moved
    // and its primary's child published or fast-forwarded, and its item's,
    // which its checkpoint or its context's child moved and its cleanup
    // removes. Both are marked, the item's only while rows are stored for it
    // once it is gone, and indexed in the exit's one step.
    let contexts = if branch {
        branch_contexts.to_vec()
    } else {
        lifecycle_contexts(r.item_id()).to_vec()
    };
    let marked = mark_lifecycle_contexts_dirty(
        &service.registry_path,
        root,
        &contexts,
        RepositoryOperation::RepositorySnapshot,
    )
    .is_ok();
    let refreshed = marked && index_exit(service, root, &contexts);
    if refreshed {
        L::complete(outcome)
    } else {
        L::index_pending(outcome)
    }
}
/// The one index step of an exit (Task 22): `contexts`, which the
/// lifecycle and its children changed, are indexed and no other, under a
/// refresh row of the exit's own (`index_lifecycle_exit`); nothing of
/// the whole repository is observed. Says whether the index now holds them.
/// One that does not complete closes the row it began, as folder create's
/// does, and leaves them marked, for the next exit, resume or refresh.
pub(super) fn index_exit(
    service: &RepositoryService,
    root: &Path,
    contexts: &[ContextKey],
) -> bool {
    boundary(service, root, FailurePoint::RefreshFailure).is_ok()
        && service.index_lifecycle_exit(root, contexts) == LifecycleIndexStep::Indexed
}
/// The contexts the children `r` names may have left owed, each by its
/// role: the item's for the context's child, the primary for the primary's.
/// A child begins no index hand-off of its own (P-4): what its local update
/// changes it marks dirty under its lease, and its parent indexes it.
fn children_contexts<R: LifecycleRecord>(r: &R) -> Vec<ContextKey> {
    // A branch record's children both change its item's context.
    if r.path() == RecordPath::Branch {
        return if r.primary_sync_id().is_some() || r.context_sync_id().is_some() {
            vec![ContextKey::Item(r.item_id().clone())]
        } else {
            Vec::new()
        };
    }
    let mut contexts = Vec::new();
    if r.primary_sync_id().is_some() {
        contexts.push(ContextKey::Primary);
    }
    if r.context_sync_id().is_some() {
        contexts.push(ContextKey::Item(r.item_id().clone()));
    }
    contexts
}
/// The index step of an exit before integration, which has written
/// nothing of its own to index: of the contexts its children may have
/// changed (`children_contexts`), those still owed an indexing, in one step,
/// and none when nothing is owed. The exit answers as it would have: what
/// it reports of the index is read from the marks (`lifecycle_indexed`).
fn index_children_owed<R: LifecycleRecord>(service: &RepositoryService, root: &Path, r: &R) {
    let owed = service.owed_of(root, &children_contexts(r));
    if !owed.is_empty() {
        index_exit(service, root, &owed);
    }
}
fn make_outcome<L: Lifecycle>(
    service: &RepositoryService,
    root: &Path,
    r: &L::Record,
    known: Option<KnownPublication>,
) -> L::Outcome {
    if r.path() == RecordPath::Branch {
        // Its publication is the child's result, when the child completed.
        let publication = match primary_authority::<L>(service, root, r) {
            Ok(Some(state::SynchronizationAuthority::Published(oid))) => {
                Some(PromotionPublication::Published { oid })
            }
            Ok(Some(state::SynchronizationAuthority::AlreadyCurrent(oid))) => {
                Some(PromotionPublication::AlreadyCurrent { oid })
            }
            Ok(None) | Err(_) => None,
        };
        return L::branch_outcome(r, publication);
    }
    let oid = r
        .integration_oid()
        .or(r.base_oid())
        .expect("post-integration evidence");
    let authority =
        if let Some(known) = known.filter(|known| r.primary_sync_id() == Some(known.child)) {
            Ok(Some(known.authority))
        } else if r.primary_sync_id().is_none() {
            Ok(None)
        } else {
            #[cfg(test)]
            let authority = super::run_tests::outcome_authority_read(root)
                .and_then(|()| primary_authority::<L>(service, root, r));
            #[cfg(not(test))]
            let authority = primary_authority::<L>(service, root, r);
            authority
        };
    let publication = match authority {
        Ok(Some(state::SynchronizationAuthority::Published(oid))) => {
            PromotionPublication::Published { oid }
        }
        Ok(Some(state::SynchronizationAuthority::AlreadyCurrent(oid))) => {
            PromotionPublication::AlreadyCurrent { oid }
        }
        Err(_) => PromotionPublication::Pending {
            reason: PromotionPublicationPending::Synchronization(
                PromotionSynchronizationCategory::RecoveryRequired,
            ),
        },
        Ok(None) => match r.publication() {
            Some(Pub::Published | Pub::AlreadyCurrent) => PromotionPublication::Pending {
                reason: PromotionPublicationPending::Synchronization(
                    PromotionSynchronizationCategory::RecoveryRequired,
                ),
            },
            category => PromotionPublication::Pending {
                reason: match category {
                    Some(Pub::NoPublicationRemote) => {
                        PromotionPublicationPending::NoPublicationRemote
                    }
                    Some(Pub::Cancelled) => PromotionPublicationPending::Cancelled,
                    category => PromotionPublicationPending::Synchronization(match category {
                        Some(Pub::Conflict) => PromotionSynchronizationCategory::Conflict,
                        Some(Pub::Rejected) => PromotionSynchronizationCategory::Rejected,
                        Some(Pub::Transport) => PromotionSynchronizationCategory::Transport,
                        Some(Pub::Identity) => PromotionSynchronizationCategory::Identity,
                        Some(Pub::Busy) => PromotionSynchronizationCategory::Busy,
                        Some(Pub::Yielding) => PromotionSynchronizationCategory::Yielding,
                        _ => PromotionSynchronizationCategory::RecoveryRequired,
                    }),
                },
            },
        },
    };
    let cleanup = if r.step() == Step::Complete {
        PromotionCleanup::Complete
    } else {
        PromotionCleanup::Pending {
            reason: match r.cleanup() {
                Some(Clean::AwaitingPublication) => PromotionCleanupPending::AwaitingPublication,
                Some(Clean::ContextChanged) => PromotionCleanupPending::ContextChanged,
                Some(Clean::IgnoredFiles) => PromotionCleanupPending::IgnoredFiles,
                Some(Clean::RemoteContextChanged) => PromotionCleanupPending::RemoteContextChanged,
                Some(Clean::Cancelled) => PromotionCleanupPending::Cancelled,
                Some(Clean::RemoteDeletionTransport) => {
                    PromotionCleanupPending::RemoteDeletionFailed(
                        PromotionRemoteDeletionCategory::Transport,
                    )
                }
                Some(Clean::RemoteDeletionRejected) => {
                    PromotionCleanupPending::RemoteDeletionFailed(
                        PromotionRemoteDeletionCategory::Rejected,
                    )
                }
                Some(Clean::RemoteDeletionConfiguration) => {
                    PromotionCleanupPending::RemoteDeletionFailed(
                        PromotionRemoteDeletionCategory::Configuration,
                    )
                }
                Some(Clean::RemoteDeletionKey) => PromotionCleanupPending::RemoteDeletionFailed(
                    PromotionRemoteDeletionCategory::Key,
                ),
                Some(Clean::RemoteDeletionUnlock) => PromotionCleanupPending::RemoteDeletionFailed(
                    PromotionRemoteDeletionCategory::Unlock,
                ),
                Some(Clean::RemoteDeletionHost) => PromotionCleanupPending::RemoteDeletionFailed(
                    PromotionRemoteDeletionCategory::Host,
                ),
                _ => PromotionCleanupPending::RecoveryRequired,
            },
        }
    };
    L::outcome(
        r,
        match r.integration_kind() {
            Some(IntegrationKind::AlreadyContained) => {
                PromotionIntegration::AlreadyContained { oid }
            }
            _ => PromotionIntegration::Merged { oid },
        },
        publication,
        cleanup,
    )
}
