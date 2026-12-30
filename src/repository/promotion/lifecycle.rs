//! The seam between the one durable parent runner and the lifecycle it drives.
//! The runner reaches records, errors, observation and integration only
//! through these traits. Document promotion is the only implementation at
//! Cycle 10 Task 1; its methods forward to the promotion module's existing
//! functions and fields.
use super::{
    BranchPromotionOutcome, DocumentPromotionError, DocumentPromotionOutcome,
    DocumentPromotionPreflight, DocumentPromotionPreview, DocumentPromotionResult,
    PlannedIntegration, PreviewDocumentPromotionRequest, PromotionCleanup, PromotionExpectation,
    PromotionIntegration, PromotionOutcome, PromotionPublication, answer,
    cleanup_run::{CleanupLifecycle, CleanupRecord},
    integrate, lifecycle_record, observe,
    record::{
        self, ChildExecution, ChildRole, ChildState, CleanupCategory, IntegrationKind,
        PromotionRecord, PromotionStep, PublicationCategory,
    },
};
use crate::{
    canonical::{ItemId, RepositoryConfig},
    repository::{
        AuthoringKind, ClosureTips, CommitIdentity, ConfirmedCommitIdentity, ExpectedConfiguration,
        IndexPending, OperationId, RemoteOperationAction, RemoteOperationSafePoint,
        RepositoryError, RepositoryService, SynchronizationError, SynchronizationOutcome,
        SynchronizationTarget,
        cleanup::RetirementEvidence,
        mutation::{CancellationToken, RequestId},
        remote::{reservation::RemoteReservation, state, sync},
        transport::HostApproval,
    },
};
use git2::Oid;
use rusqlite::{Connection, Transaction};
use std::path::{Path, PathBuf};
use time::OffsetDateTime;

/// Which parent lifecycle a runner, child fence or reservation arm serves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) enum LifecycleKind {
    DocumentPromotion,
    TicketClosure,
}
impl LifecycleKind {
    pub(in super::super) fn authoring(self) -> AuthoringKind {
        match self {
            Self::DocumentPromotion => AuthoringKind::Document,
            Self::TicketClosure => AuthoringKind::Ticket,
        }
    }
    pub(in super::super) fn action(self) -> RemoteOperationAction {
        match self {
            Self::DocumentPromotion => RemoteOperationAction::Promote,
            Self::TicketClosure => RemoteOperationAction::Close,
        }
    }
    /// The merge commit subject, also the integration reconciliation key.
    pub(in super::super) fn merge_subject(self, item: &ItemId) -> String {
        match self {
            Self::DocumentPromotion => format!("Promote document {item}"),
            Self::TicketClosure => format!("Integrate closed ticket {item}"),
        }
    }
    pub(in super::super) fn context_ref(self, item: &ItemId) -> String {
        format!("refs/heads/{}", self.context_branch(item))
    }
    pub(in super::super) fn context_branch(self, item: &ItemId) -> String {
        match self {
            Self::DocumentPromotion => format!("manyhands/document/{item}"),
            Self::TicketClosure => format!("manyhands/ticket/{item}"),
        }
    }
    /// The canonical directory whose primary and context metadata the
    /// observation guard hashes.
    pub(in super::super) fn guarded_directory(self) -> &'static str {
        match self {
            Self::DocumentPromotion => "docs",
            Self::TicketClosure => ".manyhands/tickets",
        }
    }
}

/// What stops a run besides its parent's own flag, for a run the mutation
/// boundary makes: the call's token, and the flag `request cancel` sets on the
/// request's record. A same-ID call clears the parent's flag, and neither of
/// these, so a run reads them at every safe point its parent's flag is read at.
#[derive(Clone)]
pub(in super::super) struct CancellationProbe {
    token: CancellationToken,
    request: RequestId,
}
impl CancellationProbe {
    pub(in super::super) fn new(token: CancellationToken, request: RequestId) -> Self {
        Self { token, request }
    }
    /// Whether the call's token has been cancelled. It reads nothing, so a
    /// transfer's callback can ask it with no registry involved.
    pub(in super::super) fn token_asked(&self) -> bool {
        self.token.is_cancelled()
    }

    /// Whether the run has been asked to stop. The flag is read and left set:
    /// the boundary takes it once the request has answered `cancelled`. A flag
    /// that cannot be read is an error, and is not taken for "no".
    pub(in super::super) fn asked(
        &self,
        service: &RepositoryService,
    ) -> Result<bool, RepositoryError> {
        if self.token.is_cancelled() {
            return Ok(true);
        }
        service
            .cancellation_requested(self.request)
            .map_err(|_| state::recovery_required())
    }
}

/// The runner's kind-neutral request. Each lifecycle's public request
/// converts into it field for field. `probe` is the boundary's, through an
/// `_observed` entry point: the public signatures have none.
#[derive(Clone)]
pub(in super::super) struct LifecycleRequest<E> {
    pub(in super::super) root: PathBuf,
    pub(in super::super) operation_id: OperationId,
    pub(in super::super) item_id: ItemId,
    pub(in super::super) expected: E,
    pub(in super::super) approval: Option<HostApproval>,
    pub(in super::super) confirmed_identity: Option<ConfirmedCommitIdentity>,
    pub(in super::super) probe: Option<CancellationProbe>,
    /// The commits a close for the dispatcher closes against: none for every
    /// other request. With tips, the run never merges into the ticket's
    /// branch or the primary what moved after them.
    pub(in super::super) tips: Option<ClosureTips>,
    /// The time a record that stores one is given: the builders default it
    /// to the wall clock, and a test injects its own.
    pub(in super::super) clock: fn() -> OffsetDateTime,
}

/// The parent steps the runner branches on, shared by every lifecycle. A
/// lifecycle's own extra steps (closure's `closing`) stay behind its
/// `pre_integration` hook.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) enum ParentStep {
    Confirmed,
    ContextSynchronized,
    Integrating,
    Integrated,
    Published,
    PublicationPending,
    /// A cleanup record's: the remote delete may have been sent (R-35).
    RemoteDeleting,
    RemoteDeleted,
    WorktreeRemoving,
    WorktreeRemoved,
    BranchDeleted,
    Complete,
    Abandoned,
    Superseded,
}

/// Whether a parent is left to continue under its own ID: it has not ended
/// and no consent refusal ended it. `operation resume` continues such a
/// parent, or names the accepted request that holds it, and the operation
/// list offers resume for it, held or not, so the two never disagree (D5
/// decision 10). A complete, abandoned or superseded parent owes nothing.
pub(in super::super) fn resumable(record: &impl LifecycleRecord) -> bool {
    match record.step() {
        ParentStep::Complete | ParentStep::Abandoned | ParentStep::Superseded => false,
        ParentStep::Confirmed
        | ParentStep::ContextSynchronized
        | ParentStep::Integrating
        | ParentStep::Integrated
        | ParentStep::Published
        | ParentStep::PublicationPending
        | ParentStep::RemoteDeleting
        | ParentStep::RemoteDeleted
        | ParentStep::WorktreeRemoving
        | ParentStep::WorktreeRemoved
        | ParentStep::BranchDeleted => {
            // Defensive: the schema CHECK ties a refusal to `abandoned`.
            record.refusal().is_none()
        }
    }
}

/// Which tail of the runner a record takes. A promotion and a direct close
/// integrate into the primary; a branch record (a pull-request close) never
/// does, and publishes its context instead; a `context cleanup`'s record
/// (whatever mode it recorded) runs neither and has its own runner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) enum RecordPath {
    Direct,
    Branch,
    Cleanup,
}

/// What a branch record's step 3 gave: the commit it records is written, or
/// the record ended with its answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) enum BranchStep {
    /// The record is at `closing`: its closure is as consented, and written
    /// when it records one. Its publication child is next.
    Closing,
    /// The hook abandoned the record with its answer.
    Finished,
}

/// Why a branch record ends before it publishes, when it is the runner that
/// knows.
#[derive(Clone, Copy, Debug)]
pub(in super::super) enum BranchEnd<'a> {
    /// The context branch is gone after its child ran.
    ContextGone,
    /// The context child stopped with an end it cannot get past, with
    /// nothing written: its own error says which.
    ContextChild(&'a SynchronizationError),
}

/// What a branch record's re-run table (Cycle 04 decision 14, the design's
/// table RR) gives a call of its request, before its context child and
/// again when the child stops.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) enum BranchRerun {
    /// RR2: the context child completed: the record finishes by
    /// `branch_step`, with no remote, endpoint, tip or cancellation check.
    Finish,
    /// RR7: the context branch is gone and the child did not complete: the
    /// child is let go and the record ends as `BranchEnd::ContextGone`.
    Gone,
    /// RR5, RR4: the record ends refused (`external_change`) once its child
    /// is let go, before the child runs again.
    Refuse,
    /// RR3, RR6, RR1: the child runs, or continues, under `child()`.
    Run,
}

/// Exactly the parent fields the runner reads and writes.
pub(in super::super) trait LifecycleRecord: Clone {
    type Expectation;
    type Refusal;
    fn repository_id(&self) -> i64;
    fn operation_id(&self) -> OperationId;
    fn item_id(&self) -> &ItemId;
    fn expectation(&self) -> Self::Expectation;
    fn remote_name(&self) -> Option<&str>;
    fn step(&self) -> ParentStep;
    fn set_step(&mut self, step: ParentStep);
    /// Every record is direct but a closure's branch record.
    fn path(&self) -> RecordPath {
        RecordPath::Direct
    }
    /// A finished branch record has the answer it gave stored, and answers
    /// from it ever after. No other record has one.
    fn answered(&self) -> bool {
        false
    }
    /// Whether the record's run begins with a child that synchronizes its
    /// context: every record's but a new branch's, which makes its context
    /// instead.
    fn synchronizes_context(&self) -> bool {
        true
    }
    fn context_sync_id(&self) -> Option<OperationId>;
    fn primary_sync_id(&self) -> Option<OperationId>;
    fn base_oid(&self) -> Option<Oid>;
    fn set_base_oid(&mut self, oid: Option<Oid>);
    fn context_oid(&self) -> Option<Oid>;
    fn set_context_oid(&mut self, oid: Option<Oid>);
    /// The context commit integration merges and crash reconciliation
    /// searches for: a written checkpoint when one exists, else `context_oid`.
    fn merged_context(&self) -> Option<Oid>;
    /// The consented effect may already be written (closure `closing` or
    /// later with a checkpoint): consent is then not re-previewed by the
    /// runner, and the lifecycle's `resume_written` decides under the lease.
    fn effect_written(&self) -> bool;
    fn integration_oid(&self) -> Option<Oid>;
    fn set_integration_oid(&mut self, oid: Option<Oid>);
    fn integration_kind(&self) -> Option<IntegrationKind>;
    fn set_integration_kind(&mut self, kind: Option<IntegrationKind>);
    fn remote_context_oid(&self) -> Option<Oid>;
    fn set_remote_context_oid(&mut self, oid: Option<Oid>);
    /// The OID the guarded remote context delete expects, given the context
    /// child's verified publication (`None`: no context child ran, its child
    /// state is absent; any other unpublished state is refused by the runner).
    /// A promotion that ran a child guards it with that publication (T7-1);
    /// one that ran none (a contained context) with the tip its context step
    /// recorded: the tracking ref's, else its newest proven push's.
    fn remote_delete_guard(&self, published: Option<Oid>) -> Option<Oid> {
        published.or_else(|| {
            self.remote_context_oid()
                .filter(|_| self.context_sync_id().is_none())
        })
    }
    /// Cleanup deletes the remote context branch under the parent's own
    /// reservation. Promotion's Cycle 09 rule: with a remote, unless the
    /// context was already contained and no tracking context was observed.
    fn remote_deletion_required(&self) -> bool {
        self.remote_name().is_some()
            && !(self.integration_kind() == Some(IntegrationKind::AlreadyContained)
                && self.remote_context_oid().is_none())
    }
    fn publication(&self) -> Option<PublicationCategory>;
    fn set_publication(&mut self, category: Option<PublicationCategory>);
    fn cleanup(&self) -> Option<CleanupCategory>;
    fn set_cleanup(&mut self, category: Option<CleanupCategory>);
    fn cancel_requested(&self) -> bool;
    fn set_cancel_requested(&mut self, requested: bool);
    fn refusal(&self) -> Option<&Self::Refusal>;
    fn set_refusal(&mut self, refusal: Option<Self::Refusal>);
}

/// Exactly the error variants the runner produces or matches.
pub(in super::super) trait LifecycleError: From<RepositoryError> {
    fn busy() -> Self;
    fn operation_mismatch() -> Self;
    fn recovery_required() -> Self;
    fn interrupted() -> Self;
    fn primary_advanced() -> Self;
    fn context_synchronization(error: Box<SynchronizationError>) -> Self;
    fn external_change() -> Self;
    fn reconfirmation_required() -> Self;
    fn identity_required(expected_configuration: ExpectedConfiguration) -> Self;
    fn is_primary_advanced(&self) -> bool;
    /// `Blocked`, `ReconfirmationRequired` or `ExternalChange`: a refusal of
    /// the consented effect, abandoned before integration.
    fn is_consent_refusal(&self) -> bool;
}

/// The two refusals the runner records itself; `Blocked` comes from `ready`.
pub(in super::super) trait LifecycleRefusal: Clone {
    fn external_change() -> Self;
    fn reconfirmation_required() -> Self;
    /// A `Blocked` refusal naming the integration conflict blocker: under the
    /// integration lease it is `ReconfirmationRequired`, not `Blocked`.
    fn integration_conflict(&self) -> bool;
}

/// The preview facts the runner reads.
pub(in super::super) trait LifecyclePreview {
    type Expectation;
    fn expectation(&self) -> Self::Expectation;
    fn context_oid(&self) -> Oid;
    fn tracking_context(&self) -> Option<Oid>;
    fn integration(&self) -> PlannedIntegration;
    fn primary_branch(&self) -> &str;
    fn publication_remote(&self) -> Option<&str>;
    fn primary_oid(&self) -> Oid;
    fn tracking_primary(&self) -> Option<Oid>;
    /// With a remote, a context child synchronizes the context before
    /// integration. Promotion's Cycle 09 rule: unless the context is already
    /// contained and no tracking context was observed.
    fn runs_context_child(&self) -> bool {
        !(self.integration() == PlannedIntegration::AlreadyContained
            && self.tracking_context().is_none())
    }
}

/// The hook's input: what the integration stage holds under its lease. The
/// operation and record are absent only for an integration called outside
/// the runner (unit tests).
pub(in super::super) struct LeasedIntegration<'a, R> {
    pub(in super::super) repository: &'a git2::Repository,
    pub(in super::super) root: &'a Path,
    pub(in super::super) context: &'a integrate::IntegrationContext,
    pub(in super::super) base: Oid,
    pub(in super::super) record: Option<&'a R>,
}

/// The hook's output. `Checkpoint` names the context commit to merge in place
/// of the observed context tip, with what the hook prepared under the lease:
/// the integration base, the result tree (already in the ODB), and the merge
/// signer, which after a checkpoint is the checkpoint's own author (C9).
#[derive(Clone)]
pub(in super::super) enum PreIntegration {
    None,
    Checkpoint {
        base: Oid,
        merged_context: Oid,
        result_tree: Oid,
        signer: CommitIdentity,
    },
}
impl PartialEq for PreIntegration {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::None, Self::None) => true,
            (
                Self::Checkpoint {
                    base,
                    merged_context,
                    result_tree,
                    signer,
                },
                Self::Checkpoint {
                    base: b,
                    merged_context: m,
                    result_tree: t,
                    signer: s,
                },
            ) => {
                (
                    base,
                    merged_context,
                    result_tree,
                    &signer.name,
                    &signer.email,
                ) == (b, m, t, &s.name, &s.email)
            }
            _ => false,
        }
    }
}
impl Eq for PreIntegration {}
/// OIDs only: the signer is personal data.
impl std::fmt::Debug for PreIntegration {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::None => f.write_str("None"),
            Self::Checkpoint {
                base,
                merged_context,
                result_tree,
                ..
            } => f
                .debug_struct("Checkpoint")
                .field("base", base)
                .field("merged_context", merged_context)
                .field("result_tree", result_tree)
                .finish_non_exhaustive(),
        }
    }
}

/// One method per record, observation and integration function the runner
/// calls, with the promotion argument and return types translated to the
/// associated types.
pub(in super::super) trait Lifecycle {
    type Record: LifecycleRecord<Expectation = Self::Expectation, Refusal = Self::Refusal>;
    type Error: LifecycleError;
    type Preview: LifecyclePreview<Expectation = Self::Expectation>;
    type Expectation: Copy + PartialEq;
    type Preflight;
    type PreviewRequest;
    type Observation;
    type Refusal: LifecycleRefusal;
    type ReplacementGuard: PartialEq;
    type Outcome;
    type Output;
    /// What a branch record's publication answers with, read once and kept
    /// whole until it is stored with the record's completion.
    type BranchFinish: Clone;
    const KIND: LifecycleKind;

    // Record storage.
    fn read_record(
        db: &Connection,
        id: i64,
        op: OperationId,
    ) -> Result<Option<Self::Record>, RepositoryError>;
    fn save_record(tx: &Transaction<'_>, id: i64, r: &Self::Record) -> Result<(), RepositoryError>;
    /// `observed` is the revalidated preview a new record is inserted from;
    /// `None` when the record already exists (a replay or resume).
    fn begin_record(
        tx: &Transaction<'_>,
        id: i64,
        op: OperationId,
        item: &ItemId,
        expectation: Self::Expectation,
        remote: Option<&str>,
        observed: Option<&Self::Preview>,
    ) -> Result<Self::Record, RepositoryError>;
    fn replacement_guard(
        tx: &Transaction<'_>,
        id: i64,
        item: &ItemId,
    ) -> Result<Self::ReplacementGuard, RepositoryError>;
    /// `observed` is the revalidated preview, `None` when the refusal came
    /// before any observation was made (a blocked or failed revalidation).
    /// `config` is the configuration the revalidation observed with.
    #[allow(clippy::too_many_arguments)] // Promotion's refusal shape plus the observation.
    fn refuse_record(
        tx: &Transaction<'_>,
        id: i64,
        op: OperationId,
        item: &ItemId,
        expectation: Self::Expectation,
        config: &RepositoryConfig,
        observed: Option<&Self::Preview>,
        refusal: &Self::Refusal,
    ) -> Result<Self::Record, RepositoryError>;
    fn clear_cancellation(
        tx: &Transaction<'_>,
        id: i64,
        op: OperationId,
    ) -> Result<(), RepositoryError>;
    fn reset_context_after_primary_advance(
        tx: &Transaction<'_>,
        id: i64,
        op: OperationId,
    ) -> Result<Self::Record, RepositoryError>;
    /// Steps a record at `integrating` back to its integration's preparation
    /// when the primary moved past its base and never took its candidate.
    fn reset_integration_after_primary_advance(
        tx: &Transaction<'_>,
        id: i64,
        op: OperationId,
    ) -> Result<Self::Record, RepositoryError>;
    fn child_state(
        db: &Connection,
        r: &Self::Record,
        role: ChildRole,
    ) -> Result<ChildState, RepositoryError>;
    fn child_execution(
        r: &Self::Record,
        role: ChildRole,
    ) -> Result<ChildExecution, RepositoryError>;
    fn next_attempt(
        tx: &Transaction<'_>,
        id: i64,
        op: OperationId,
        role: ChildRole,
    ) -> Result<Self::Record, RepositoryError>;
    fn complete_record(
        tx: &Transaction<'_>,
        service: &RepositoryService,
        id: i64,
        op: OperationId,
        evidence: &RetirementEvidence<'_>,
        owner: Option<&RemoteReservation>,
    ) -> Result<(), RepositoryError>;
    fn reconcile_completion(
        tx: &Transaction<'_>,
        id: i64,
        op: OperationId,
    ) -> Result<bool, RepositoryError>;

    // Observation.
    /// `identity` is the request's configuration-bound confirmation, which a
    /// lifecycle whose consent binds an identity observes with. `record` is
    /// the record a continuation observes for, `None` for a new request: a
    /// lifecycle whose observation has modes observes a record in its own.
    fn preview_request(
        root: PathBuf,
        item_id: ItemId,
        identity: Option<&ConfirmedCommitIdentity>,
        record: Option<&Self::Record>,
    ) -> Self::PreviewRequest;
    fn preview(
        service: &RepositoryService,
        request: Self::PreviewRequest,
    ) -> Result<Self::Preflight, RepositoryError>;
    fn prepare(
        service: &RepositoryService,
        request: Self::PreviewRequest,
    ) -> Result<Self::Observation, RepositoryError>;
    fn configuration(observation: &Self::Observation) -> &RepositoryConfig;
    fn revalidate(
        observation: &Self::Observation,
        service: &RepositoryService,
        repository: &git2::Repository,
    ) -> Result<Self::Preflight, RepositoryError>;
    /// A ready preview, or the `Blocked` refusal of a blocked preflight.
    fn ready(preflight: Self::Preflight) -> Result<Self::Preview, Self::Refusal>;
    /// What a new record needs of the identity, asked once its preview is
    /// known unchanged. A refusal leaves no record. Closure needs nothing
    /// here: its preview has checked, and a change is `ExternalChange`.
    fn require_identity(
        _preview: &Self::Preview,
        _repository: &git2::Repository,
        _confirmation: Option<&ConfirmedCommitIdentity>,
    ) -> Result<(), Self::Error> {
        Ok(())
    }
    fn refusal_error(refusal: &Self::Refusal) -> Self::Error;
    /// Whether a request of this lifecycle continues `r`. A closure verb
    /// continues only a record of its own action; every other record is its
    /// lifecycle's own.
    fn continues(_r: &Self::Record) -> bool {
        true
    }

    // Integration.
    fn reconcile_integration(
        repository: &git2::Repository,
        base: Oid,
        context: &integrate::IntegrationContext,
    ) -> integrate::IntegrationState {
        integrate::reconcile_integration_for(Self::KIND, repository, base, context)
    }
    fn primary_clean(root: &Path) -> bool {
        integrate::primary_clean(root)
    }
    /// The preview's integration request, bound to the recorded consent and
    /// the exact synchronized context.
    fn integration_request(
        preview: &Self::Preview,
        expected: Self::Expectation,
        context: Oid,
    ) -> integrate::IntegrationRequest<Self::Expectation>;
    fn prepare_integration(
        &self,
        service: &RepositoryService,
        root: &Path,
        request: &integrate::IntegrationRequest<Self::Expectation>,
        identity: Option<&ConfirmedCommitIdentity>,
        parent: Option<&Self::Record>,
    ) -> Result<integrate::PreparedIntegration, Self::Error>;
    fn write_commit(
        prepared: integrate::PreparedIntegration,
    ) -> Result<integrate::IntegrationCandidate, Self::Error>;
    fn resume_candidate(
        prepared: integrate::PreparedIntegration,
        oid: Oid,
    ) -> Result<integrate::IntegrationCandidate, Self::Error>;
    fn apply(
        candidate: integrate::IntegrationCandidate,
    ) -> Result<integrate::Integrated, Self::Error>;
    /// Runs inside the integration lease, after revalidation and before the
    /// result tree is chosen.
    fn pre_integration(
        &self,
        stage: &mut LeasedIntegration<'_, Self::Record>,
    ) -> Result<PreIntegration, Self::Error>;
    /// The hook as the integration calls it: `pre_integration` with what a
    /// lifecycle that writes inside the lease also needs, the service (its
    /// record and failure points), the revalidated preview and the request's
    /// identity confirmation.
    fn pre_integration_with(
        &self,
        service: &RepositoryService,
        preview: &Self::Preview,
        identity: Option<&ConfirmedCommitIdentity>,
        stage: &mut LeasedIntegration<'_, Self::Record>,
    ) -> Result<PreIntegration, Self::Error> {
        let _ = (service, preview, identity);
        self.pre_integration(stage)
    }
    /// Under the integration lease and before any consent check: an effect
    /// the lifecycle already wrote (closure C9) is resumed, never re-consented.
    /// `Some` is integrated as is; `None` continues with revalidation. The
    /// stage's `base` is the local primary as read under the lease.
    fn resume_written(
        &self,
        service: &RepositoryService,
        stage: &mut LeasedIntegration<'_, Self::Record>,
    ) -> Result<Option<PreIntegration>, Self::Error> {
        let _ = (service, stage);
        Ok(None)
    }

    // Branch records: no integration, a publication child in its place.
    /// Step 3 of a branch record, under its own lease: what the record
    /// consented to is written, or the record ends with its answer.
    fn branch_step(
        &self,
        service: &RepositoryService,
        request: &LifecycleRequest<Self::Expectation>,
        r: &Self::Record,
    ) -> Result<BranchStep, Self::Error>;
    /// Abandons a record at `confirmed` with the answer `end` gives.
    fn end_branch(
        service: &RepositoryService,
        root: &Path,
        r: &Self::Record,
        end: BranchEnd<'_>,
    ) -> Result<(), RepositoryError>;
    /// Whether the record's branch run is decided by a re-run table
    /// (`rerun`), not by the checks of a closure's branch record. Only a
    /// pull-request promotion's is.
    fn reruns_by_table(_r: &Self::Record) -> bool {
        false
    }
    /// The re-run table's answer for a record `reruns_by_table`, which it
    /// may record on the record (its accepted head, that an attempt may have
    /// pushed). Never called for a lifecycle whose `reruns_by_table` is false.
    fn rerun(
        _service: &RepositoryService,
        _root: &Path,
        _r: &Self::Record,
    ) -> Result<BranchRerun, RepositoryError> {
        Err(state::recovery_required())
    }
    /// Whether a new attempt of the context child of a record that re-runs
    /// by a table may go on at its `BeforeFetch` or `BeforePush` safe point:
    /// it began at the head the table accepted, and pushes only what its own
    /// moves made from there (RR4).
    fn admits_context_point(
        _service: &RepositoryService,
        _root: &Path,
        _r: &Self::Record,
        _point: RemoteOperationSafePoint,
    ) -> Result<bool, RepositoryError> {
        Ok(true)
    }
    /// Mints the publication child and moves the record to `publication_pending`,
    /// in one transaction.
    fn begin_publication(
        tx: &Transaction<'_>,
        id: i64,
        op: OperationId,
    ) -> Result<Self::Record, RepositoryError>;
    /// What a publication child's result answers, or `None` when the stop
    /// stands and the record stays at `publication_pending`. `child` is
    /// `None` when no child ran, because the publication remote the record
    /// was made for is not the one configured. `primary` is the branch the
    /// record runs by: the one its base recorded.
    fn branch_answer(
        service: &RepositoryService,
        request: &LifecycleRequest<Self::Expectation>,
        r: &Self::Record,
        primary: &str,
        child: Option<&Result<SynchronizationOutcome, SynchronizationError>>,
    ) -> Result<Option<Self::BranchFinish>, RepositoryError>;
    fn complete_branch(
        tx: &Transaction<'_>,
        id: i64,
        op: OperationId,
        finish: &Self::BranchFinish,
    ) -> Result<(), RepositoryError>;
    fn branch_outcome(r: &Self::Record, publication: Option<PromotionPublication>)
    -> Self::Outcome;

    // Outcome.
    fn outcome(
        r: &Self::Record,
        integration: PromotionIntegration,
        publication: PromotionPublication,
        cleanup: PromotionCleanup,
    ) -> Self::Outcome;
    fn complete(outcome: Self::Outcome) -> Self::Output;
    fn index_pending(outcome: Self::Outcome) -> Self::Output;
}

impl From<PromotionStep> for ParentStep {
    fn from(step: PromotionStep) -> Self {
        match step {
            PromotionStep::Confirmed => Self::Confirmed,
            PromotionStep::ContextSynchronized => Self::ContextSynchronized,
            PromotionStep::Integrating => Self::Integrating,
            PromotionStep::Integrated => Self::Integrated,
            PromotionStep::Published => Self::Published,
            PromotionStep::PublicationPending => Self::PublicationPending,
            PromotionStep::RemoteDeleting => Self::RemoteDeleting,
            PromotionStep::RemoteDeleted => Self::RemoteDeleted,
            PromotionStep::WorktreeRemoving => Self::WorktreeRemoving,
            PromotionStep::WorktreeRemoved => Self::WorktreeRemoved,
            PromotionStep::BranchDeleted => Self::BranchDeleted,
            PromotionStep::Complete => Self::Complete,
            PromotionStep::Abandoned => Self::Abandoned,
            PromotionStep::Superseded => Self::Superseded,
        }
    }
}
impl From<ParentStep> for PromotionStep {
    fn from(step: ParentStep) -> Self {
        match step {
            ParentStep::Confirmed => Self::Confirmed,
            ParentStep::ContextSynchronized => Self::ContextSynchronized,
            ParentStep::Integrating => Self::Integrating,
            ParentStep::Integrated => Self::Integrated,
            ParentStep::Published => Self::Published,
            ParentStep::PublicationPending => Self::PublicationPending,
            ParentStep::RemoteDeleting => Self::RemoteDeleting,
            ParentStep::RemoteDeleted => Self::RemoteDeleted,
            ParentStep::WorktreeRemoving => Self::WorktreeRemoving,
            ParentStep::WorktreeRemoved => Self::WorktreeRemoved,
            ParentStep::BranchDeleted => Self::BranchDeleted,
            ParentStep::Complete => Self::Complete,
            ParentStep::Abandoned => Self::Abandoned,
            ParentStep::Superseded => Self::Superseded,
        }
    }
}

impl LifecycleRecord for PromotionRecord {
    type Expectation = PromotionExpectation;
    type Refusal = record::Refusal;
    fn repository_id(&self) -> i64 {
        self.repository_id
    }
    fn operation_id(&self) -> OperationId {
        self.operation_id
    }
    fn item_id(&self) -> &ItemId {
        &self.item_id
    }
    fn expectation(&self) -> PromotionExpectation {
        self.expectation
    }
    fn remote_name(&self) -> Option<&str> {
        self.remote_name.as_deref()
    }
    fn step(&self) -> ParentStep {
        self.step.into()
    }
    fn set_step(&mut self, step: ParentStep) {
        self.step = step.into();
    }
    fn path(&self) -> RecordPath {
        PromotionRecord::path(self)
    }
    fn answered(&self) -> bool {
        PromotionRecord::answered(self)
    }
    fn context_sync_id(&self) -> Option<OperationId> {
        self.context_sync_id
    }
    fn primary_sync_id(&self) -> Option<OperationId> {
        self.primary_sync_id
    }
    fn base_oid(&self) -> Option<Oid> {
        self.base_oid
    }
    fn set_base_oid(&mut self, oid: Option<Oid>) {
        self.base_oid = oid;
    }
    fn context_oid(&self) -> Option<Oid> {
        self.context_oid
    }
    fn set_context_oid(&mut self, oid: Option<Oid>) {
        self.context_oid = oid;
    }
    /// Promotion writes nothing before integration: the synchronized context.
    fn merged_context(&self) -> Option<Oid> {
        self.context_oid
    }
    fn effect_written(&self) -> bool {
        false
    }
    fn integration_oid(&self) -> Option<Oid> {
        self.integration_oid
    }
    fn set_integration_oid(&mut self, oid: Option<Oid>) {
        self.integration_oid = oid;
    }
    fn integration_kind(&self) -> Option<IntegrationKind> {
        self.integration_kind
    }
    fn set_integration_kind(&mut self, kind: Option<IntegrationKind>) {
        self.integration_kind = kind;
    }
    fn remote_context_oid(&self) -> Option<Oid> {
        self.remote_context_oid
    }
    fn set_remote_context_oid(&mut self, oid: Option<Oid>) {
        self.remote_context_oid = oid;
    }
    fn publication(&self) -> Option<PublicationCategory> {
        self.publication
    }
    fn set_publication(&mut self, category: Option<PublicationCategory>) {
        self.publication = category;
    }
    fn cleanup(&self) -> Option<CleanupCategory> {
        self.cleanup
    }
    fn set_cleanup(&mut self, category: Option<CleanupCategory>) {
        self.cleanup = category;
    }
    fn cancel_requested(&self) -> bool {
        self.cancel_requested
    }
    fn set_cancel_requested(&mut self, requested: bool) {
        self.cancel_requested = requested;
    }
    fn refusal(&self) -> Option<&record::Refusal> {
        self.refusal.as_ref()
    }
    fn set_refusal(&mut self, refusal: Option<record::Refusal>) {
        self.refusal = refusal;
    }
}

impl LifecycleError for DocumentPromotionError {
    fn busy() -> Self {
        Self::Busy
    }
    fn operation_mismatch() -> Self {
        Self::OperationMismatch
    }
    fn recovery_required() -> Self {
        Self::RecoveryRequired
    }
    fn interrupted() -> Self {
        Self::Interrupted
    }
    fn primary_advanced() -> Self {
        Self::PrimaryAdvanced
    }
    fn context_synchronization(error: Box<SynchronizationError>) -> Self {
        Self::ContextSynchronization(error)
    }
    fn external_change() -> Self {
        Self::ExternalChange
    }
    fn reconfirmation_required() -> Self {
        Self::ReconfirmationRequired
    }
    fn identity_required(expected_configuration: ExpectedConfiguration) -> Self {
        Self::IdentityRequired {
            expected_configuration,
        }
    }
    fn is_primary_advanced(&self) -> bool {
        matches!(self, Self::PrimaryAdvanced)
    }
    fn is_consent_refusal(&self) -> bool {
        matches!(
            self,
            Self::Blocked(_) | Self::ReconfirmationRequired | Self::ExternalChange
        )
    }
}

impl LifecyclePreview for DocumentPromotionPreview {
    type Expectation = PromotionExpectation;
    fn expectation(&self) -> PromotionExpectation {
        self.expectation
    }
    fn context_oid(&self) -> Oid {
        self.context_oid
    }
    fn tracking_context(&self) -> Option<Oid> {
        self.tracking_context
    }
    fn integration(&self) -> PlannedIntegration {
        self.integration
    }
    fn primary_branch(&self) -> &str {
        DocumentPromotionPreview::primary_branch(self)
    }
    fn publication_remote(&self) -> Option<&str> {
        DocumentPromotionPreview::publication_remote(self)
    }
    fn primary_oid(&self) -> Oid {
        DocumentPromotionPreview::primary_oid(self)
    }
    fn tracking_primary(&self) -> Option<Oid> {
        DocumentPromotionPreview::tracking_primary(self)
    }
    /// A pull-request promotion always runs its context child: it
    /// synchronizes the branch with its remote copy and the remote's primary
    /// and publishes it (R-19), contained or not.
    fn runs_context_child(&self) -> bool {
        // Defensive: a pull-request record does not reach this through `rerun_branch`.
        self.pull_request().is_some()
            || !(self.integration() == PlannedIntegration::AlreadyContained
                && self.tracking_context().is_none())
    }
}

pub(in super::super) struct DocumentPromotionLifecycle;

impl Lifecycle for DocumentPromotionLifecycle {
    type Record = PromotionRecord;
    type Error = DocumentPromotionError;
    type Preview = DocumentPromotionPreview;
    type Expectation = PromotionExpectation;
    type Preflight = DocumentPromotionPreflight;
    type PreviewRequest = PreviewDocumentPromotionRequest;
    type Observation = observe::PreparedObservation;
    type Refusal = record::Refusal;
    type ReplacementGuard = record::ReplacementGuard;
    type Outcome = PromotionOutcome;
    type Output = DocumentPromotionResult;
    type BranchFinish = std::convert::Infallible;
    const KIND: LifecycleKind = LifecycleKind::DocumentPromotion;

    fn read_record(
        db: &Connection,
        id: i64,
        op: OperationId,
    ) -> Result<Option<PromotionRecord>, RepositoryError> {
        record::read_record(db, id, op)
    }
    fn save_record(
        tx: &Transaction<'_>,
        id: i64,
        r: &PromotionRecord,
    ) -> Result<(), RepositoryError> {
        record::save_record(tx, id, r)
    }
    fn begin_record(
        tx: &Transaction<'_>,
        id: i64,
        op: OperationId,
        item: &ItemId,
        expectation: PromotionExpectation,
        remote: Option<&str>,
        observed: Option<&DocumentPromotionPreview>,
    ) -> Result<PromotionRecord, RepositoryError> {
        // A pull-request preview begins a pull-request record, with what it
        // consented to; any other request continues its own record, in the
        // mode it began in, or begins a direct one.
        let r = match observed.and_then(|p| p.pull_request().map(|f| (p, f))) {
            None => record::begin_record(tx, id, op, item, expectation, remote)?,
            Some((preview, facts)) => {
                let remote = remote.ok_or_else(state::recovery_required)?;
                record::begin_pull_request_record(
                    tx,
                    id,
                    op,
                    item,
                    expectation,
                    Some(remote),
                    &record::PullRequestBegin {
                        consented: preview.context_oid(),
                        situation: facts.situation,
                        primary_branch: preview.primary_branch().to_owned(),
                        endpoint_digest: endpoint_digest_at_begin(tx, id, remote)?,
                    },
                )?
            }
        };
        if !Self::continues(&r) {
            return Err(record::action_mismatch());
        }
        Ok(r)
    }
    /// A promote's verb continues only a record of its own: not a cleanup's.
    fn continues(r: &PromotionRecord) -> bool {
        r.action == record::PromotionAction::Promote
    }
    fn replacement_guard(
        tx: &Transaction<'_>,
        id: i64,
        item: &ItemId,
    ) -> Result<record::ReplacementGuard, RepositoryError> {
        record::replacement_guard(tx, id, item)
    }
    fn refuse_record(
        tx: &Transaction<'_>,
        id: i64,
        op: OperationId,
        item: &ItemId,
        expectation: PromotionExpectation,
        config: &RepositoryConfig,
        _observed: Option<&DocumentPromotionPreview>,
        refusal: &record::Refusal,
    ) -> Result<PromotionRecord, RepositoryError> {
        // The refused confirm's own mode: the configuration it observed in.
        let r = record::refuse_record_on(
            tx,
            id,
            op,
            item,
            expectation,
            config.publication_remote.as_deref(),
            refusal,
            config.integration(),
        )?;
        if !Self::continues(&r) {
            return Err(record::action_mismatch());
        }
        Ok(r)
    }
    fn clear_cancellation(
        tx: &Transaction<'_>,
        id: i64,
        op: OperationId,
    ) -> Result<(), RepositoryError> {
        record::clear_cancellation(tx, id, op)
    }
    fn reset_context_after_primary_advance(
        tx: &Transaction<'_>,
        id: i64,
        op: OperationId,
    ) -> Result<PromotionRecord, RepositoryError> {
        record::reset_context_after_primary_advance(tx, id, op)
    }
    fn reset_integration_after_primary_advance(
        tx: &Transaction<'_>,
        id: i64,
        op: OperationId,
    ) -> Result<PromotionRecord, RepositoryError> {
        lifecycle_record::reset_integration_after_primary_advance(tx, id, op)
    }
    fn child_state(
        db: &Connection,
        r: &PromotionRecord,
        role: ChildRole,
    ) -> Result<ChildState, RepositoryError> {
        record::child_state(db, r, role)
    }
    fn child_execution(
        r: &PromotionRecord,
        role: ChildRole,
    ) -> Result<ChildExecution, RepositoryError> {
        record::child_execution(r, role)
    }
    fn next_attempt(
        tx: &Transaction<'_>,
        id: i64,
        op: OperationId,
        role: ChildRole,
    ) -> Result<PromotionRecord, RepositoryError> {
        record::next_attempt(tx, id, op, role)
    }
    fn complete_record(
        tx: &Transaction<'_>,
        service: &RepositoryService,
        id: i64,
        op: OperationId,
        evidence: &RetirementEvidence<'_>,
        owner: Option<&RemoteReservation>,
    ) -> Result<(), RepositoryError> {
        record::complete_record(tx, service, id, op, evidence, owner)
    }
    fn reconcile_completion(
        tx: &Transaction<'_>,
        id: i64,
        op: OperationId,
    ) -> Result<bool, RepositoryError> {
        record::reconcile_completion(tx, id, op)
    }
    fn preview_request(
        root: PathBuf,
        item_id: ItemId,
        _identity: Option<&ConfirmedCommitIdentity>,
        _record: Option<&PromotionRecord>,
    ) -> PreviewDocumentPromotionRequest {
        PreviewDocumentPromotionRequest { root, item_id }
    }
    fn preview(
        service: &RepositoryService,
        request: PreviewDocumentPromotionRequest,
    ) -> Result<DocumentPromotionPreflight, RepositoryError> {
        observe::preview(service, request)
    }
    fn prepare(
        service: &RepositoryService,
        request: PreviewDocumentPromotionRequest,
    ) -> Result<observe::PreparedObservation, RepositoryError> {
        observe::prepare(service, request)
    }
    fn configuration(observation: &observe::PreparedObservation) -> &RepositoryConfig {
        &observation.configuration
    }
    fn revalidate(
        observation: &observe::PreparedObservation,
        service: &RepositoryService,
        repository: &git2::Repository,
    ) -> Result<DocumentPromotionPreflight, RepositoryError> {
        observation.revalidate(service, repository)
    }
    /// A planned merge commit needs a usable identity, and a request
    /// that has none has not begun. A record's own run stays the guard.
    fn require_identity(
        preview: &DocumentPromotionPreview,
        repository: &git2::Repository,
        confirmation: Option<&ConfirmedCommitIdentity>,
    ) -> Result<(), DocumentPromotionError> {
        // A pull-request promotion commits nothing of its own: its child's
        // own identity stop answers as `item sync`'s does. Defensive: a
        // pull-request record does not reach this through `rerun_branch`.
        if preview.pull_request().is_some()
            || preview.integration() == PlannedIntegration::AlreadyContained
        {
            return Ok(());
        }
        sync::select_committing_identity(repository, confirmation, &SynchronizationTarget::Primary)
            .map(|_| ())
            .map_err(|error| match error {
                SynchronizationError::IdentityRequired {
                    expected_configuration,
                    ..
                } => DocumentPromotionError::IdentityRequired {
                    expected_configuration,
                },
                SynchronizationError::ExternalChange => DocumentPromotionError::ExternalChange,
                SynchronizationError::Repository(error) => {
                    DocumentPromotionError::Repository(error)
                }
                _ => DocumentPromotionError::RecoveryRequired,
            })
    }
    fn ready(
        preflight: DocumentPromotionPreflight,
    ) -> Result<DocumentPromotionPreview, record::Refusal> {
        match preflight {
            DocumentPromotionPreflight::Ready(preview) => Ok(preview),
            DocumentPromotionPreflight::Blocked { blockers } => {
                Err(record::Refusal::Blocked(blockers))
            }
            DocumentPromotionPreflight::PrimaryHolds => Err(record::Refusal::ExternalChange),
        }
    }
    fn refusal_error(refusal: &record::Refusal) -> DocumentPromotionError {
        match refusal {
            record::Refusal::Blocked(b) => DocumentPromotionError::Blocked(b.clone()),
            record::Refusal::ExternalChange => DocumentPromotionError::ExternalChange,
            record::Refusal::ReconfirmationRequired => {
                DocumentPromotionError::ReconfirmationRequired
            }
        }
    }
    fn integration_request(
        preview: &DocumentPromotionPreview,
        expected: PromotionExpectation,
        context: Oid,
    ) -> integrate::IntegrationRequest<PromotionExpectation> {
        let mut input = integrate::IntegrationRequest::from_preview(preview);
        input.expected = expected;
        input.context.oid = context;
        input
    }
    fn prepare_integration(
        &self,
        service: &RepositoryService,
        root: &Path,
        request: &integrate::IntegrationRequest<PromotionExpectation>,
        identity: Option<&ConfirmedCommitIdentity>,
        parent: Option<&PromotionRecord>,
    ) -> Result<integrate::PreparedIntegration, DocumentPromotionError> {
        integrate::prepare_integration_for(self, service, root, request, identity, parent)
    }
    fn write_commit(
        prepared: integrate::PreparedIntegration,
    ) -> Result<integrate::IntegrationCandidate, DocumentPromotionError> {
        prepared.write_commit_for()
    }
    fn resume_candidate(
        prepared: integrate::PreparedIntegration,
        oid: Oid,
    ) -> Result<integrate::IntegrationCandidate, DocumentPromotionError> {
        prepared.resume_candidate_for(oid)
    }
    fn apply(
        candidate: integrate::IntegrationCandidate,
    ) -> Result<integrate::Integrated, DocumentPromotionError> {
        candidate.apply_for()
    }
    fn pre_integration(
        &self,
        _stage: &mut LeasedIntegration<'_, PromotionRecord>,
    ) -> Result<PreIntegration, DocumentPromotionError> {
        Ok(PreIntegration::None)
    }
    /// A pull-request record's step 3: the first answer table, which
    /// finishes the record. It has no publication child, so the runner never
    /// goes on to one.
    fn branch_step(
        &self,
        service: &RepositoryService,
        request: &LifecycleRequest<PromotionExpectation>,
        r: &PromotionRecord,
    ) -> Result<BranchStep, DocumentPromotionError> {
        answer::finish(service, request, r)?;
        Ok(BranchStep::Finished)
    }
    /// A pull-request record is run by its re-run table.
    fn reruns_by_table(r: &PromotionRecord) -> bool {
        r.path() == RecordPath::Branch
    }
    fn rerun(
        service: &RepositoryService,
        root: &Path,
        r: &PromotionRecord,
    ) -> Result<BranchRerun, RepositoryError> {
        super::rerun::decide(service, root, r)
    }
    fn admits_context_point(
        service: &RepositoryService,
        root: &Path,
        r: &PromotionRecord,
        point: RemoteOperationSafePoint,
    ) -> Result<bool, RepositoryError> {
        super::rerun::admits_point(service, root, r, point)
    }
    /// The second answer table, for a context child that ended.
    fn end_branch(
        service: &RepositoryService,
        root: &Path,
        r: &PromotionRecord,
        end: BranchEnd<'_>,
    ) -> Result<(), RepositoryError> {
        answer::end(service, root, r, end)
    }
    fn begin_publication(
        _tx: &Transaction<'_>,
        _id: i64,
        _op: OperationId,
    ) -> Result<PromotionRecord, RepositoryError> {
        Err(state::recovery_required())
    }
    fn branch_answer(
        _service: &RepositoryService,
        _request: &LifecycleRequest<PromotionExpectation>,
        _r: &PromotionRecord,
        _primary: &str,
        _child: Option<&Result<SynchronizationOutcome, SynchronizationError>>,
    ) -> Result<Option<std::convert::Infallible>, RepositoryError> {
        Err(state::recovery_required())
    }
    fn complete_branch(
        _tx: &Transaction<'_>,
        _id: i64,
        _op: OperationId,
        finish: &std::convert::Infallible,
    ) -> Result<(), RepositoryError> {
        match *finish {}
    }
    /// What a finished pull-request record says: its answer, and what its
    /// context child published, which the record holds as the child's
    /// category and the tip the branch had once the child was done. The
    /// runner's own `publication` is the second slot's, which it has none of.
    fn branch_outcome(
        r: &PromotionRecord,
        _publication: Option<PromotionPublication>,
    ) -> PromotionOutcome {
        let publication = r.context_oid.and_then(|oid| match r.publication {
            Some(PublicationCategory::Published) => Some(PromotionPublication::Published { oid }),
            Some(PublicationCategory::AlreadyCurrent) => {
                Some(PromotionPublication::AlreadyCurrent { oid })
            }
            _ => None,
        });
        PromotionOutcome::Branch(BranchPromotionOutcome {
            operation_id: r.operation_id,
            answer: r
                .answer_code
                .expect("a finished branch record has its answer"),
            publication,
        })
    }
    fn outcome(
        r: &PromotionRecord,
        integration: PromotionIntegration,
        publication: PromotionPublication,
        cleanup: PromotionCleanup,
    ) -> PromotionOutcome {
        PromotionOutcome::Direct(DocumentPromotionOutcome {
            operation_id: r.operation_id,
            integration,
            publication,
            cleanup,
        })
    }
    fn complete(outcome: PromotionOutcome) -> DocumentPromotionResult {
        match outcome {
            PromotionOutcome::Direct(outcome) => DocumentPromotionResult::Complete(outcome),
            PromotionOutcome::Branch(outcome) => DocumentPromotionResult::Branch(outcome),
        }
    }
    fn index_pending(outcome: PromotionOutcome) -> DocumentPromotionResult {
        match outcome {
            PromotionOutcome::Direct(outcome) => {
                DocumentPromotionResult::IndexPending(IndexPending::new(outcome))
            }
            PromotionOutcome::Branch(outcome) => {
                DocumentPromotionResult::BranchIndexPending(IndexPending::new(outcome))
            }
        }
    }
}

/// `context cleanup` of a document: its record is a `document_promotions` row of
/// the action `cleanup`.
pub(in super::super) struct DocumentCleanup;

impl CleanupRecord for PromotionRecord {
    fn remote_branch(&self) -> Option<record::RemoteBranchOutcome> {
        self.remote_branch
    }
    fn set_remote_branch(&mut self, outcome: record::RemoteBranchOutcome) {
        self.remote_branch = Some(outcome);
    }
    fn primary_branch(&self) -> Option<&str> {
        self.primary_branch.as_deref()
    }
    fn endpoint_digest(&self) -> Option<[u8; 32]> {
        self.endpoint_digest
    }
    fn refuse(&mut self) {
        self.step = PromotionStep::Abandoned;
        self.cleanup = None;
        self.refusal = Some(record::Refusal::ExternalChange);
    }
}

impl CleanupLifecycle for DocumentCleanup {
    type Record = PromotionRecord;
    const KIND: LifecycleKind = LifecycleKind::DocumentPromotion;

    fn existing(
        tx: &Transaction<'_>,
        id: i64,
        op: OperationId,
        item: &ItemId,
        expectation: [u8; 32],
    ) -> Result<Option<PromotionRecord>, RepositoryError> {
        lifecycle_record::existing_record::<PromotionRecord>(
            tx,
            id,
            op,
            item,
            PromotionExpectation::from_bytes(expectation),
        )
    }
    fn begin(
        tx: &Transaction<'_>,
        id: i64,
        op: OperationId,
        item: &ItemId,
        expectation: [u8; 32],
        remote: Option<&str>,
        begin: &lifecycle_record::CleanupBegin,
    ) -> Result<PromotionRecord, RepositoryError> {
        record::begin_cleanup_record(
            tx,
            id,
            op,
            item,
            PromotionExpectation::from_bytes(expectation),
            remote,
            begin,
        )
    }
    fn save_record(
        tx: &Transaction<'_>,
        id: i64,
        r: &PromotionRecord,
    ) -> Result<(), RepositoryError> {
        record::save_record(tx, id, r)
    }
}

/// The digest of the publication remote's endpoints, read when a
/// pull-request record begins: under the lease its revalidation held, from
/// the repository the registration names.
fn endpoint_digest_at_begin(
    tx: &Transaction<'_>,
    id: i64,
    remote: &str,
) -> Result<[u8; 32], RepositoryError> {
    let root: String = tx
        .query_row(
            "SELECT root_path FROM repositories WHERE id=?1",
            [id],
            |row| row.get(0),
        )
        .map_err(|_| state::recovery_required())?;
    let repository = git2::Repository::open(root).map_err(|_| state::recovery_required())?;
    Ok(crate::repository::remote::observation::endpoint_digest_of(
        &repository,
        remote,
    ))
}

#[cfg(test)]
#[path = "lifecycle_tests.rs"]
mod tests;
