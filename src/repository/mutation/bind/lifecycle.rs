//! `document promote` and `ticket close`: one binding over the domain's one
//! lifecycle runner, generic over a small verb.
//!
//! **The preview** is the domain's: it contacts no remote and takes no lease.
//! `Ready` gives a confirmation whose observation digest binds the domain's
//! expectation, which binds everything the preview shows. `Blocked` gives no
//! confirmation and answers with every blocker. `Binding::prepare` observes
//! the same way, so a request whose state has moved since its preview is
//! `external_change` with no record. The one thing it answers itself is an
//! identity removed since the preview, alone, since a new preview would say the
//! same.
//!
//! **A run** calls the domain under the request's operation ID, with no host
//! approval and no confirmed identity. What is left of the
//! request is read from the parent record, not the journal, because a parent
//! usually has no journal row: no parent, the request is deleted and
//! a new prepare follows, unless a call entered again met a failure that
//! passes by itself; a parent a consent refusal ended or a superseded one
//! answers from what it holds, and that is stored; a complete one, or one
//! unfinished, leaves the request accepted, and never `Stopped{Absent}`.
//!
//! **Entered again,** `Confirmed::row` reads the same record. An
//! unfinished or complete parent is called again with the record's own
//! expectation and nothing compared, since the request's own work moved the
//! state. A parent that ended answers from what it holds. With no parent, what
//! is there is compared with what was previewed.
//!
//! **Cancellation.** The domain's safe points read the call's token and the
//! request's flag. A run that stops for either answers `cancelled` and its
//! request stays accepted, with its flag taken, so that the same request
//! continues.
//!
//! **`operation resume`** enters a parent no request record holds through
//! `Confirmed::row` and `Binding::rerun`, and decides its own record.
//!
//! **The made-ready report** is a closure's, read when an answer is made, so
//! each retry reads again and a finished request's stored envelope keeps the
//! last. A promotion reports none, by null, and reads nothing.
//!
//! **A branch record** (a pull-request close, a withdraw, a new branch) never
//! reaches primary, so it answers in a shape of its own (design Part H): its
//! preview is `PullRequestClosurePreviewDto`, its finished answers carry
//! `PullRequestClosureMutationDto`, and a child of it that stops answers as
//! `item sync` answers that stop. Its effects have no integration or cleanup,
//! and it reports no tickets made ready, since a closing ticket makes none.
//!
//! **A pull-request promote** is a branch record of its own (design Part D):
//! its preview is `PullRequestPromotionPreviewDto`, and every finished answer
//! of it carries `PullRequestPromotionMutationDto`, with the link record's link
//! of the document's kind. A child of it that stops answers as `item sync`
//! answers that stop.
//!
//! **Identity.** A promotion's preview has no blocker for it, so a ready
//! preview that plans a merge commit is answered as blocked here, last, with
//! nothing else in the way. A closure's preview names it itself.

use std::{
    marker::PhantomData,
    path::Path,
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
};

use crate::{
    canonical::ItemId,
    results::{
        CheckpointEffect, CleanupEffect, DiscoveryEffect, Effects, IntegrationEffect,
        PublicationEffect, RecoveryAction, RecoveryActionKind, ResultCode, Scope, WriteEffect,
        absolute_path_string,
    },
};

use super::{
    super::{
        super::{
            AuthoringKind, BranchAnswer, BranchClosureOutcome, BranchPromotionOutcome,
            BranchRecording, ClosureAction, ClosureRecording, ClosureTips, ItemDtoKind,
            OperationFamily, OperationId, PlannedClosure, PlannedIntegration, PlannedPublication,
            PromotionCleanup, PromotionCleanupPending, PromotionIntegration, PromotionPublication,
            PromotionPublicationPending, PromotionRemoteDeletionCategory,
            PromotionSynchronizationCategory, RemoteOperationSafePoint, RepositoryErrorKind,
            RepositoryOperation, RepositoryService, SynchronizationError,
            promotion::{
                ParentView,
                lifecycle::{ParentStep, RecordPath},
                lifecycle_record::{ChildRole, Refusal},
                record::{
                    IntegrationKind, PromotionAnswer, PromotionSituation, PublicationCategory,
                    RemoteBranchOutcome,
                },
                run::{RunEvent, RunObserver},
            },
            recovery::JournalRow,
        },
        command::Command,
        confirm::{self, Row, Seen},
        context::context_names,
        dto::{
            ContextCleanupConfigurationDto, ContextCleanupMutationDto, ContextCleanupMutationType,
            ContextCleanupPending, ContextCleanupPreviewDto, ContextCleanupPreviewType,
            ContextCleanupRemoteBranch, LifecycleBlockedDto, LifecycleBlocker,
            LifecycleCleanupState, LifecycleIntegrationKind, LifecycleMadeReadyDto,
            LifecycleMadeReadyState, LifecycleMutationDto, LifecycleMutationType,
            LifecyclePlannedCleanupDto, LifecyclePlannedClosureDto, LifecyclePlannedIntegration,
            LifecyclePlannedPublication, LifecyclePreviewDto, LifecyclePublicationState,
            LifecycleRecording, MutationDataDto, PreviewDetailsDto, PreviewEffect,
            PullRequestClosureAction, PullRequestClosureDto, PullRequestClosureMutationDto,
            PullRequestClosureMutationType, PullRequestClosurePreviewDto,
            PullRequestClosurePreviewType, PullRequestClosurePublication,
            PullRequestClosureRecording, PullRequestPromotionMutationDto,
            PullRequestPromotionMutationType, PullRequestPromotionPreviewDto,
            PullRequestPromotionPreviewType, PullRequestPromotionPublication,
            PullRequestPromotionSituation, SynchronizationConflictMutationDto,
            SynchronizationConflictType,
        },
        evidence::{self, Position},
        identity::{IntentDigestBuilder, RequestId, ScopeKey},
        observe::{Observation, ObservationDigest},
        outcome,
        progress::{ProgressStage, Session, Subject},
        records,
    },
    Accepted, Answer, Binding, CallContext, Confirmed, EndedWithoutCheckpoint, Entered, Place,
    Prepared, Previewed, Ran, Standing, primary_position, refused, resolve_root,
};

#[path = "lifecycle_factory.rs"]
mod factory;
#[path = "lifecycle_verb.rs"]
mod verb;
use verb::{BranchReady, CleanupReached, CleanupReady, Ready};
use verb::{
    Branched, Called, Observed, Reached, Stop, branch_code, cleanup_pending, path_change,
    promotion_branch_code, publication_pending,
};
pub(in super::super) use verb::{
    CleanupDocument, CleanupTicket, Close, LifecycleVerb, Promote, Withdraw,
};
pub use verb::{DocumentPromoteInput, TicketCloseInput, TicketWithdrawClosureInput};

pub(in super::super) struct LifecycleBinding<V> {
    root: PathBuf,
    id: ItemId,
    /// The expectation the request consents to, as `Binding::prepare`
    /// observed it. `None` for a state that is blocked now, which the
    /// boundary refuses before anything runs.
    expected: Option<[u8; 32]>,
    /// Whether what this call observed, and consented to, is a closure the
    /// ticket already holds: its run records nothing, and reports no
    /// `recording` (R-15). `false` when this call observed nothing.
    closure_exists: bool,
    /// Whether the request's record is a branch record, as far as this binding
    /// has learned: from what a prepare observed, from the parent it read, or
    /// from the answer a branch record gave. Decision 17: its answers name the
    /// ticket's branch and worktree in `scope`. Set through `&self`, since a
    /// run learns it from the parent it reads while it answers.
    branch_record: AtomicBool,
    verb: PhantomData<V>,
}

impl From<DocumentPromoteInput> for LifecycleBinding<Promote> {
    fn from(input: DocumentPromoteInput) -> Self {
        let DocumentPromoteInput { root, id } = input;
        Self {
            root,
            id,
            expected: None,
            closure_exists: false,
            branch_record: AtomicBool::new(false),
            verb: PhantomData,
        }
    }
}

impl From<TicketCloseInput> for LifecycleBinding<Close> {
    fn from(input: TicketCloseInput) -> Self {
        let TicketCloseInput { root, id } = input;
        Self {
            root,
            id,
            expected: None,
            closure_exists: false,
            branch_record: AtomicBool::new(false),
            verb: PhantomData,
        }
    }
}

impl From<TicketWithdrawClosureInput> for LifecycleBinding<Withdraw> {
    fn from(input: TicketWithdrawClosureInput) -> Self {
        let TicketWithdrawClosureInput { root, id } = input;
        Self {
            root,
            id,
            expected: None,
            closure_exists: false,
            branch_record: AtomicBool::new(false),
            verb: PhantomData,
        }
    }
}

/// The scope of a branch record's answers (decision 17): the ticket's branch
/// and its worktree, as `item sync`, `comment add` and `ticket save` name them
/// for the same commit. The worktree is named once the repository is known;
/// `root` stands in for a repository that is not.
pub(super) fn branch_scope(
    kind: &AuthoringKind,
    id: &ItemId,
    repository: Option<String>,
    root: &Path,
) -> Scope {
    let names = context_names(
        repository.as_deref().map_or(root, Path::new),
        kind,
        &id.to_string(),
    );
    Scope {
        item_id: Some(id.to_string()),
        branch: Some(
            names
                .branch_ref
                .strip_prefix("refs/heads/")
                .unwrap_or(&names.branch_ref)
                .to_owned(),
        ),
        worktree: repository
            .as_ref()
            .and_then(|_| absolute_path_string(&names.worktree)),
        repository,
        remote: None,
    }
}

/// The item, and its kind, whose branch record the operation `operation` is,
/// when its parent record is one: a ticket's closure, or a document's
/// pull-request promotion. An operation ID is in one of the two tables.
pub(super) fn branch_record_of(
    service: &RepositoryService,
    root: &Path,
    operation: OperationId,
) -> Option<(AuthoringKind, ItemId)> {
    let ticket = Close::parent(service, root, operation)
        .ok()
        .flatten()
        .filter(|parent| parent.path == RecordPath::Branch)
        .map(|parent| (AuthoringKind::Ticket, parent.item_id));
    ticket.or_else(|| {
        Promote::parent(service, root, operation)
            .ok()
            .flatten()
            .filter(|parent| parent.path == RecordPath::Branch)
            .map(|parent| (AuthoringKind::Document, parent.item_id))
    })
}

/// Whether `observed` is ready with a closure the ticket already holds (R-15).
fn closure_exists(observed: &Observed) -> bool {
    matches!(
        observed,
        Observed::Ready(ready) if matches!(ready.closure, Some(PlannedClosure::Existing { .. }))
    )
}

/// A run's steps as the request's progress stages (D5 decision 11). The
/// context's synchronization reports `connecting` as it starts, and its
/// fetch, local update and push as a share's do (U-4); the primary's reports
/// `publishing` once, and none of its safe points.
struct Stages<'a> {
    session: &'a dyn Session,
    subject: Subject,
    /// A closure the ticket already holds is not recorded again (R-15).
    closure_exists: bool,
}

impl RunObserver for Stages<'_> {
    fn event(&mut self, event: RunEvent) {
        let stage = match event {
            RunEvent::ChildStarting(ChildRole::Context) => ProgressStage::Connecting,
            RunEvent::ChildStarting(ChildRole::Primary | ChildRole::Publication) => {
                ProgressStage::Publishing
            }
            RunEvent::ChildSafePoint(ChildRole::Context, point) => match point {
                RemoteOperationSafePoint::BeforeFetch => ProgressStage::Fetching,
                RemoteOperationSafePoint::BeforeLocalUpdate => ProgressStage::UpdatingLocal,
                RemoteOperationSafePoint::BeforePush => ProgressStage::Pushing,
                RemoteOperationSafePoint::BeforeTransport
                | RemoteOperationSafePoint::AfterAdvertisement
                | RemoteOperationSafePoint::BetweenObservations
                | RemoteOperationSafePoint::BeforeBatchCommit
                | RemoteOperationSafePoint::AfterBatchCommit
                | RemoteOperationSafePoint::BeforeLocalMutation
                | RemoteOperationSafePoint::AfterFetch
                | RemoteOperationSafePoint::AfterLocalUpdate
                | RemoteOperationSafePoint::AfterPushReturn
                | RemoteOperationSafePoint::AfterPushVerification
                | RemoteOperationSafePoint::BeforeDiscovery => return,
            },
            RunEvent::ChildSafePoint(ChildRole::Primary | ChildRole::Publication, _) => return,
            RunEvent::Recording if self.closure_exists => return,
            RunEvent::Recording => ProgressStage::Recording,
            RunEvent::Integrating => ProgressStage::Integrating,
            RunEvent::CleaningUp => ProgressStage::CleaningUp,
        };
        self.session
            .report(&self.subject.event(stage, Effects::not_requested()));
    }
}

/// The pull request link of the ticket's branch as the configuration reads
/// now: where to open the request of its context branch into the primary,
/// from the forge the setting or the remote's address names. None without a
/// valid configuration and a publication remote, or a repository Git cannot
/// open: a link is never worth failing a step for.
fn configured_link(root: &Path, id: &ItemId) -> Option<crate::forge::PullRequestLink> {
    let crate::repository::ConfigurationInspection::Valid(config) =
        crate::repository::read_configuration_for(
            root,
            crate::repository::RepositoryOperation::RepositorySnapshot,
        )
        .ok()?
    else {
        return None;
    };
    let remote = config.publication_remote.as_deref()?;
    let repository = git2::Repository::open(root).ok()?;
    Some(crate::repository::closure::checkpoint::branch_link(
        &repository,
        &config.primary_branch,
        config.forge().as_ref(),
        remote,
        id,
    ))
}

/// A branch record's preview effects, in the order the record makes them
/// (design Part H): a close synchronizes the context, records its closure and
/// publishes it, and gives the link; one that keeps a closure has nothing to
/// record or push of its own; a withdraw removes the closure and publishes
/// that; a new branch retires an old context, makes the new one and publishes
/// it.
fn branch_effects(
    ready: &Ready,
    action: ClosureAction,
    closure: &PlannedClosure,
) -> Vec<PreviewEffect> {
    let records = matches!(closure, PlannedClosure::Record { .. });
    let mut effects = Vec::new();
    match action {
        ClosureAction::Close => {
            if ready.context_child {
                effects.push(PreviewEffect::ContextSynchronized);
            }
            if records {
                effects.extend([
                    PreviewEffect::ClosureRecorded,
                    PreviewEffect::ContextPublished,
                ]);
            }
            effects.push(PreviewEffect::PullRequestLink);
        }
        ClosureAction::Withdraw => {
            if ready.context_child {
                effects.push(PreviewEffect::ContextSynchronized);
            }
            effects.extend([
                PreviewEffect::ClosureWithdrawn,
                PreviewEffect::ContextPublished,
            ]);
        }
        ClosureAction::NewBranch => {
            if ready.cleanup.worktree {
                effects.push(PreviewEffect::WorktreeRemoved);
            }
            if ready.cleanup.local_branch {
                effects.push(PreviewEffect::BranchDeleted);
            }
            effects.push(PreviewEffect::ContextCreated);
            if records {
                effects.push(PreviewEffect::ClosureRecorded);
            }
            effects.extend([
                PreviewEffect::ContextPublished,
                PreviewEffect::PullRequestLink,
            ]);
        }
        // A cleanup record is no branch record: it previews its own effects.
        ClosureAction::Cleanup => {}
    }
    effects
}

/// The effects a ready preview lists, in the order the run makes them. A
/// pull-request promotion integrates and cleans up nothing: it synchronizes
/// the branch, publishes it and gives the link, whatever its situation (R-24:
/// the synchronization may merge the primary in and publish even when `L`
/// equals `R`), and never promises to publish the primary.
fn ready_effects(ready: &Ready) -> Vec<PreviewEffect> {
    if ready.pull_request.is_some() {
        return vec![
            PreviewEffect::ContextSynchronized,
            PreviewEffect::ContextPublished,
            PreviewEffect::PullRequestLink,
        ];
    }
    let mut effects = Vec::new();
    if ready.context_child {
        effects.push(PreviewEffect::ContextSynchronized);
    }
    if matches!(ready.closure, Some(PlannedClosure::Record { .. })) {
        effects.push(PreviewEffect::ClosureRecorded);
    }
    if ready.integration == PlannedIntegration::MergeCommit {
        effects.push(PreviewEffect::PrimaryIntegrated);
    }
    if ready.publication == PlannedPublication::Publish {
        effects.push(PreviewEffect::PrimaryPublished);
    }
    if ready.cleanup.remote_branch {
        effects.push(PreviewEffect::RemoteBranchDeleted);
    }
    if ready.cleanup.worktree {
        effects.push(PreviewEffect::WorktreeRemoved);
    }
    if ready.cleanup.local_branch {
        effects.push(PreviewEffect::BranchDeleted);
    }
    effects
}

/// The effects a ready cleanup lists: the remote's branch when the remote-
/// tracking ref names one (`R`), then the worktree and the local branch.
fn cleanup_effects(ready: &CleanupReady) -> Vec<PreviewEffect> {
    let mut effects = Vec::new();
    if ready.remote.is_some() && ready.tracking_context.is_some() {
        effects.push(PreviewEffect::RemoteBranchDeleted);
    }
    effects.extend([PreviewEffect::WorktreeRemoved, PreviewEffect::BranchDeleted]);
    effects
}

/// What a cleanup's preview shows (CC7): the names, commits and paths of
/// `ready`.
fn cleanup_preview(
    item: &ItemId,
    kind: ItemDtoKind,
    slug: Option<String>,
    ready: &CleanupReady,
) -> ContextCleanupPreviewDto {
    ContextCleanupPreviewDto {
        r#type: ContextCleanupPreviewType::ContextCleanupPreview,
        item_id: item.to_string(),
        kind,
        slug,
        branch: ready
            .branch
            .strip_prefix("refs/heads/")
            .unwrap_or(&ready.branch)
            .to_owned(),
        primary_branch: ready.primary_branch.clone(),
        remote: ready.remote.clone(),
        context_oid: ready.context_oid.to_string(),
        remote_context_oid: ready.tracking_context.map(|oid| oid.to_string()),
        primary_oid: ready.primary_oid.to_string(),
        unheld: ready.unheld.clone(),
    }
}

/// The answer of an observed state that offers nothing to confirm, when it
/// is one: a withdraw of a ticket with no closure and a promote of a
/// document the primary already holds (R-4) are `already_applied`, with no
/// data; a repository with no publication remote is its own code.
fn unoffered_answer(observed: &Observed) -> Option<Answer> {
    match observed {
        Observed::NothingToWithdraw | Observed::PrimaryHoldsDocument => {
            Some(Answer::stopped(ResultCode::AlreadyApplied))
        }
        Observed::PublicationRemoteRequired => {
            Some(Answer::stopped(ResultCode::PublicationRemoteRequired))
        }
        Observed::Ready(_) | Observed::Blocked(_) | Observed::Cleanup(_) => None,
    }
}

/// The action a pull-request closure's answer names. A cleanup record is no
/// pull-request closure, and has none: its callers answer `recovery_required`.
fn closure_action(action: ClosureAction) -> Option<PullRequestClosureAction> {
    match action {
        ClosureAction::Close => Some(PullRequestClosureAction::Close),
        ClosureAction::Withdraw => Some(PullRequestClosureAction::Withdraw),
        ClosureAction::NewBranch => Some(PullRequestClosureAction::NewBranch),
        ClosureAction::Cleanup => None,
    }
}

/// What a branch record's preview shows: the names, commits and paths of
/// `ready`, with the closure it plans (and its `closed_by`, as the direct
/// preview shows it) and the link its pull request opens by. A withdraw gives
/// no link.
fn branch_preview(
    root: &str,
    item: &ItemId,
    slug: Option<String>,
    ready: &Ready,
    record: &BranchReady,
    closure: &PlannedClosure,
    link: Option<crate::forge::PullRequestLink>,
) -> PullRequestClosurePreviewDto {
    PullRequestClosurePreviewDto {
        r#type: PullRequestClosurePreviewType::PullRequestClosurePreview,
        root: root.to_owned(),
        // `preview` refuses a cleanup action before it builds this.
        action: closure_action(record.action)
            .expect("a branch preview is of a pull-request closure"),
        item_id: item.to_string(),
        slug,
        branch: ready
            .branch
            .strip_prefix("refs/heads/")
            .unwrap_or(&ready.branch)
            .to_owned(),
        primary_branch: ready.primary_branch.clone(),
        remote: ready.remote.clone(),
        context_oid: record.context_oid.map(|oid| oid.to_string()),
        tracking_primary_oid: record.tracking_primary.map(|oid| oid.to_string()),
        closure: match closure {
            PlannedClosure::Record { closed_by } => LifecyclePlannedClosureDto {
                recording: LifecycleRecording::Record,
                closed_by: closed_by.clone(),
            },
            PlannedClosure::Existing {
                closed_at: _,
                closed_by,
            } => LifecyclePlannedClosureDto {
                recording: LifecycleRecording::Existing,
                closed_by: closed_by.clone(),
            },
        },
        retired_context: record.retired_oid.map(|oid| oid.to_string()),
        unheld: record.unheld.clone(),
        pull_request: link
            .filter(|_| record.action != ClosureAction::Withdraw)
            .as_ref()
            .map(crate::repository::PullRequestDto::from),
    }
}

/// What a pull-request promote's preview shows: the names, commits and path
/// of `ready`, and the link its pull request opens by (design Part B): the
/// row's for `again`, the one built now for `first`.
fn promotion_preview(
    item: &ItemId,
    ready: &Ready,
    facts: &crate::repository::promotion::PullRequestPromotion,
) -> PullRequestPromotionPreviewDto {
    PullRequestPromotionPreviewDto {
        r#type: PullRequestPromotionPreviewType::PullRequestPromotionPreview,
        item_id: item.to_string(),
        path: facts.document_path().to_string_lossy().replace('\\', "/"),
        branch: ready
            .branch
            .strip_prefix("refs/heads/")
            .unwrap_or(&ready.branch)
            .to_owned(),
        primary_branch: ready.primary_branch.clone(),
        remote: ready.remote.clone(),
        context_oid: ready.context_oid.to_string(),
        remote_context_oid: facts.unmerged_remote().map(|oid| oid.to_string()),
        situation: match facts.situation() {
            PromotionSituation::First => PullRequestPromotionSituation::First,
            PromotionSituation::Again => PullRequestPromotionSituation::Again,
        },
        pull_request: crate::repository::PullRequestDto::from(facts.link()),
    }
}

/// The digest a confirmation stores. The domain's expectation binds all the
/// preview shows, `closed_by` among it, so this holds a hash of a hash.
fn digest_of(command: Command, observed: &Observed) -> ObservationDigest {
    let name = command.name();
    let state = match observed {
        Observed::Ready(ready) => {
            let expectation: String = ready
                .expected
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect();
            Observation::of(name).text("expectation", &expectation)
        }
        // A cleanup's expectation binds all its preview shows (CC8).
        Observed::Cleanup(ready) => {
            let expectation: String = ready
                .expected
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect();
            Observation::of(name).text("expectation", &expectation)
        }
        Observed::Blocked(blockers) => {
            let names: Vec<&str> = blockers.iter().map(|blocker| blocker.as_str()).collect();
            Observation::of(name).text("blockers", &names.join(","))
        }
        // What a withdraw offers nothing for: a state of its own, which no
        // preview's consent was given for (Part E, Obligation 10).
        Observed::NothingToWithdraw => {
            Observation::of(name).text("unoffered", "nothing_to_withdraw")
        }
        // What a promote has nothing to offer for, as a withdraw's: a state of
        // its own, which no ready digest equals, so a confirm that finds the
        // document held is an external change at the boundary (R-29).
        Observed::PrimaryHoldsDocument => {
            Observation::of(name).text("unoffered", "primary_holds_document")
        }
        Observed::PublicationRemoteRequired => {
            Observation::of(name).text("unoffered", "publication_remote_required")
        }
    };
    ObservationDigest::of_state(name, state.finish())
}

/// The answer to what stands in the way of a verb, at a prepare or at a run.
/// The blockers are the caller's to read, whatever the code.
fn blocked_code(blockers: &[LifecycleBlocker]) -> ResultCode {
    match blockers {
        [LifecycleBlocker::IdentityRequired] => ResultCode::IdentityRequired,
        [LifecycleBlocker::AlreadyClosed] => ResultCode::TicketClosed,
        _ => ResultCode::RecoveryRequired,
    }
}

/// Where a made-ready report comes from, which says what it can answer.
enum MadeReadyFrom {
    /// Not yet on primary.
    BeforeIntegration,
    /// A cleanup only: this operation put nothing on primary.
    CleanupOnly,
    /// The domain's own `IndexPending`: its refresh is yet to run.
    IndexPending,
    /// The domain's outcome. `finished` is an answer that is the request's
    /// last, so a read that fails will not be made again.
    Outcome { finished: bool },
    /// A stop past integration, with no outcome from the domain. The request
    /// is owed, and an index that reads the ticket as open says nothing yet.
    Stop,
}

/// `made_ready` and `made_ready_state`, both null for a promotion.
type MadeReadyReport = (
    Option<Vec<LifecycleMadeReadyDto>>,
    Option<LifecycleMadeReadyState>,
);

thread_local! {
    /// What a test stages for the next report's read. A boundary runs on the
    /// thread its caller called it on. It is no field of the service, as the
    /// request hook is, so that the service holds no second test-only field for
    /// one read, and what it stages needn't be `Send`.
    static MADE_READY_HOOK: std::cell::RefCell<Option<Box<dyn FnOnce()>>> =
        const { std::cell::RefCell::new(None) };
}

impl RepositoryService {
    /// Has `hook` run immediately before the next made-ready report's read on
    /// this thread, whichever service makes it: after the domain has
    /// answered, so that a test can fail a read which that answer did not
    /// depend on. The hook is per thread, not per service, and the report
    /// that runs it consumes it: it runs once.
    #[doc(hidden)]
    pub fn set_made_ready_hook_for_testing(hook: impl FnOnce() + 'static) {
        MADE_READY_HOOK.with(|slot| *slot.borrow_mut() = Some(Box::new(hook)));
    }
}

/// The design's categories, for a publication that stopped.
fn publication_code(category: PromotionSynchronizationCategory) -> ResultCode {
    match category {
        PromotionSynchronizationCategory::Conflict
        | PromotionSynchronizationCategory::RecoveryRequired => ResultCode::RecoveryRequired,
        PromotionSynchronizationCategory::Rejected => ResultCode::PushRejected,
        PromotionSynchronizationCategory::Transport => ResultCode::TransportUnavailable,
        PromotionSynchronizationCategory::Identity => ResultCode::IdentityRequired,
        PromotionSynchronizationCategory::Busy => ResultCode::Busy,
        PromotionSynchronizationCategory::Yielding => ResultCode::PollYielding,
    }
}

/// The design's categories, for a remote branch that could not be deleted.
fn deletion_code(category: PromotionRemoteDeletionCategory) -> ResultCode {
    match category {
        PromotionRemoteDeletionCategory::Transport => ResultCode::TransportUnavailable,
        PromotionRemoteDeletionCategory::Rejected => ResultCode::PushRejected,
        PromotionRemoteDeletionCategory::Configuration => ResultCode::RecoveryRequired,
        PromotionRemoteDeletionCategory::Key => ResultCode::NoSelectedKey,
        PromotionRemoteDeletionCategory::Unlock => ResultCode::UnlockRequired,
        PromotionRemoteDeletionCategory::Host => ResultCode::HostApprovalRequired,
    }
}

/// The design's answers table, for an operation that reached primary. The
/// publication's stop comes first, since a cleanup awaiting it is its result.
fn reached_code(reached: &Reached) -> ResultCode {
    match (reached.publication, reached.cleanup) {
        (
            PromotionPublication::Pending {
                reason: PromotionPublicationPending::Cancelled,
            },
            _,
        )
        | (
            _,
            PromotionCleanup::Pending {
                reason: PromotionCleanupPending::Cancelled,
            },
        ) => ResultCode::Cancelled,
        (
            PromotionPublication::Pending {
                reason: PromotionPublicationPending::Synchronization(category),
            },
            _,
        ) => publication_code(category),
        (
            _,
            PromotionCleanup::Pending {
                reason: PromotionCleanupPending::RemoteDeletionFailed(category),
            },
        ) => deletion_code(category),
        (
            _,
            PromotionCleanup::Pending {
                reason:
                    PromotionCleanupPending::AwaitingPublication
                    | PromotionCleanupPending::ContextChanged
                    | PromotionCleanupPending::IgnoredFiles
                    | PromotionCleanupPending::RemoteContextChanged
                    | PromotionCleanupPending::RecoveryRequired,
            },
        ) => ResultCode::RecoveryRequired,
        (
            PromotionPublication::Published { oid: _ }
            | PromotionPublication::AlreadyCurrent { oid: _ }
            | PromotionPublication::Pending {
                reason: PromotionPublicationPending::NoPublicationRemote,
            },
            PromotionCleanup::Complete,
        ) => {
            if reached.index_pending {
                ResultCode::DiscoveryPending
            } else {
                ResultCode::Ok
            }
        }
    }
}

fn reached_effects(reached: &Reached) -> Effects {
    let integrated = match reached.integration {
        PromotionIntegration::Merged { oid } | PromotionIntegration::AlreadyContained { oid } => {
            oid
        }
    };
    Effects {
        write: WriteEffect::NotRequested,
        checkpoint: match reached.recording {
            Some(ClosureRecording::Recorded { checkpoint_oid: _ }) => CheckpointEffect::Committed,
            Some(ClosureRecording::Existing) | None => CheckpointEffect::NotRequested,
        },
        discovery: if reached.index_pending {
            DiscoveryEffect::Pending
        } else {
            DiscoveryEffect::Current
        },
        publication: match reached.publication {
            PromotionPublication::Published { oid: _ } => PublicationEffect::Published,
            PromotionPublication::AlreadyCurrent { oid: _ } => PublicationEffect::Current,
            PromotionPublication::Pending { reason: _ } => PublicationEffect::Pending,
        },
        integration: IntegrationEffect::Complete,
        cleanup: match reached.cleanup {
            PromotionCleanup::Complete => CleanupEffect::Complete,
            PromotionCleanup::Pending { reason: _ } => CleanupEffect::Pending,
        },
        commit_oid: Some(integrated.to_string()),
    }
}

/// The answer of a finished branch record, of either lifecycle: its code,
/// unless its index step is yet to run, which only an `ok` answer says (it is
/// then owed, and offers the request that gave it); any other is final.
fn branch_ran(
    accepted: &Accepted,
    code: ResultCode,
    index_pending: bool,
    effects: Effects,
    data: Option<MutationDataDto>,
) -> Ran {
    let pending = index_pending && code == ResultCode::Ok;
    Ran {
        answer: Answer {
            effects,
            data,
            recovery: if pending {
                vec![outcome::same_request(accepted.request_id)]
            } else {
                Vec::new()
            },
            ..Answer::stopped(if pending {
                ResultCode::DiscoveryPending
            } else {
                code
            })
        },
        standing: if pending {
            Standing::Owed
        } else {
            Standing::Final
        },
    }
}

impl<V: LifecycleVerb> LifecycleBinding<V> {
    /// Learns from the record's path whether its answers name the ticket's
    /// branch (decision 17). A binding that has learned a branch record keeps
    /// it: it serves one request.
    fn note_path(&self, path: RecordPath) {
        if path == RecordPath::Branch {
            self.branch_record.store(true, Ordering::Relaxed);
        }
    }

    /// Learns from what a prepare observed: only a ready branch record names
    /// its path. A blocked state, or one that answers before any record
    /// exists, names none, and keeps the scope a direct request has.
    fn note_observed(&self, observed: &Observed) {
        if matches!(
            observed,
            Observed::Ready(ready) if ready.record.is_some() || ready.pull_request.is_some()
        ) {
            self.branch_record.store(true, Ordering::Relaxed);
        }
    }

    pub(super) fn names_branch(&self) -> bool {
        self.branch_record.load(Ordering::Relaxed)
    }

    /// Reads the repository and what the domain's preview says of the item:
    /// the repository's root, its registration's ID, and the preview.
    fn observe(&self, service: &RepositoryService) -> Result<(PathBuf, i64, Observed), Answer> {
        let repository = resolve_root(service, &self.root)?;
        let root = repository.root().to_owned();
        let observed = V::observe(service, &root, &self.id).map_err(|error| {
            // A synchronization of the item's context that is not an
            // unfinished record's own is busy, naming it.
            let blocker = error.blocker().cloned();
            refused(error).naming(service, &root, blocker.as_ref())
        })?;
        self.note_observed(&observed);
        Ok((root, repository.registration_id(), observed))
    }

    /// Decision 33: while an unfinished parent that a new request can't
    /// supersede holds the item, a prepare is refused, and the way on is that
    /// parent's: the request whose accepted record holds its operation, or a
    /// resume of the operation when no record does.
    fn held(&self, service: &RepositoryService, repository_id: i64) -> Result<(), Answer> {
        let key = ScopeKey::for_repository(&self.root);
        // The parent and the request holding it, in one read.
        let held = service
            .read_session(RepositoryOperation::Read, |db| {
                let Some(operation) = V::holder(db, repository_id, &self.id)? else {
                    return Ok(None);
                };
                let Some(key) = &key else {
                    return Ok(Some((operation, None)));
                };
                let holder = records::operation_or_parent_holder(
                    db,
                    key.as_str(),
                    repository_id,
                    operation,
                )?;
                Ok(Some((operation, Some(holder))))
            })
            .map_err(|error| Answer::of_read(&error))?;
        let Some((operation, holder)) = held else {
            return Ok(());
        };
        let holder = holder.ok_or_else(|| Answer::stopped(ResultCode::InvalidPath))?;
        let action = match holder.and_then(|holder| RequestId::parse(&holder).ok()) {
            Some(request) => outcome::same_request(request),
            None => RecoveryAction::for_operation(
                RecoveryActionKind::OperationResume,
                operation.to_string(),
                [],
            ),
        };
        Err(Answer {
            recovery: vec![action],
            ..Answer::stopped(ResultCode::RecoveryRequired)
        })
    }

    /// A label from the index: one it does not hold is shown as none, and is
    /// no part of what is consented to.
    fn slug_of(&self, service: &RepositoryService, root: &Path) -> Option<String> {
        if !V::REPORTS_MADE_READY {
            return None;
        }
        resolve_root(service, root)
            .ok()
            .and_then(|repository| service.show_item(&repository, &self.id).ok())
            .and_then(|item| item.slug)
    }

    fn data(&self) -> LifecycleMutationDto {
        LifecycleMutationDto {
            r#type: LifecycleMutationType::Lifecycle,
            kind: V::DTO_KIND,
            item_id: self.id.to_string(),
            recording: None,
            checkpoint_oid: None,
            integration: None,
            integration_oid: None,
            publication: None,
            publication_oid: None,
            publication_pending: None,
            cleanup: None,
            cleanup_pending: None,
            blockers: Vec::new(),
            made_ready: V::REPORTS_MADE_READY.then(Vec::new),
            made_ready_state: V::REPORTS_MADE_READY.then_some(LifecycleMadeReadyState::NotComputed),
        }
    }

    /// Data that names the item and nothing of how far it got.
    pub(super) fn naming_its_item(&self) -> MutationDataDto {
        MutationDataDto::Lifecycle(Box::new(self.data()))
    }

    /// The made-ready report, read now. A read that fails or is incomplete is
    /// `final` only for an answer that is: an operation still owed is read
    /// again by its next call, so it says that instead.
    fn made_ready(
        &self,
        service: &RepositoryService,
        root: &Path,
        from: MadeReadyFrom,
    ) -> MadeReadyReport {
        if !V::REPORTS_MADE_READY {
            return (None, None);
        }
        let none = |state| (Some(Vec::new()), Some(state));
        match from {
            MadeReadyFrom::BeforeIntegration => {
                return none(LifecycleMadeReadyState::NotComputed);
            }
            MadeReadyFrom::CleanupOnly => return none(LifecycleMadeReadyState::NotApplicable),
            MadeReadyFrom::IndexPending => return none(LifecycleMadeReadyState::IndexPending),
            MadeReadyFrom::Outcome { finished: _ } | MadeReadyFrom::Stop => {}
        }
        if let Some(hook) = MADE_READY_HOOK.with(std::cell::RefCell::take) {
            hook();
        }
        let read = resolve_root(service, root)
            .ok()
            .and_then(|repository| service.tickets_made_ready(&repository, &self.id).ok());
        let stop = matches!(from, MadeReadyFrom::Stop);
        match read {
            Some(read) if read.complete && (read.target_closed || !stop) => (
                Some(
                    read.tickets
                        .into_iter()
                        .map(|ticket| LifecycleMadeReadyDto {
                            id: ticket.id,
                            slug: ticket.slug,
                        })
                        .collect(),
                ),
                Some(LifecycleMadeReadyState::Current),
            ),
            _ if matches!(from, MadeReadyFrom::Outcome { finished: true }) => {
                none(LifecycleMadeReadyState::IndexUnavailableFinal)
            }
            _ => none(LifecycleMadeReadyState::IndexPending),
        }
    }

    fn reached_data(
        &self,
        service: &RepositoryService,
        root: &Path,
        reached: &Reached,
    ) -> LifecycleMutationDto {
        let cleanup_only = reached.recording == Some(ClosureRecording::Existing)
            && matches!(
                reached.integration,
                PromotionIntegration::AlreadyContained { oid: _ }
            );
        let (made_ready, made_ready_state) = self.made_ready(
            service,
            root,
            if cleanup_only {
                MadeReadyFrom::CleanupOnly
            } else if reached.index_pending {
                MadeReadyFrom::IndexPending
            } else {
                MadeReadyFrom::Outcome {
                    finished: reached_code(reached) == ResultCode::Ok,
                }
            },
        );
        let (recording, checkpoint_oid) = match reached.recording {
            Some(ClosureRecording::Recorded { checkpoint_oid }) => {
                (Some(LifecycleRecording::Record), Some(checkpoint_oid))
            }
            Some(ClosureRecording::Existing) => (Some(LifecycleRecording::Existing), None),
            None => (None, None),
        };
        let (integration, integration_oid) = match reached.integration {
            PromotionIntegration::Merged { oid } => (LifecycleIntegrationKind::Merged, oid),
            PromotionIntegration::AlreadyContained { oid } => {
                (LifecycleIntegrationKind::AlreadyContained, oid)
            }
        };
        let (publication, publication_oid, pending) = match reached.publication {
            PromotionPublication::Published { oid } => {
                (LifecyclePublicationState::Published, Some(oid), None)
            }
            PromotionPublication::AlreadyCurrent { oid } => {
                (LifecyclePublicationState::AlreadyCurrent, Some(oid), None)
            }
            PromotionPublication::Pending { reason } => (
                LifecyclePublicationState::Pending,
                None,
                Some(publication_pending(reason)),
            ),
        };
        let (cleanup, cleanup_reason) = match reached.cleanup {
            PromotionCleanup::Complete => (LifecycleCleanupState::Complete, None),
            PromotionCleanup::Pending { reason } => (
                LifecycleCleanupState::Pending,
                Some(cleanup_pending(reason)),
            ),
        };
        LifecycleMutationDto {
            recording,
            checkpoint_oid: checkpoint_oid.map(|oid| oid.to_string()),
            integration: Some(integration),
            integration_oid: Some(integration_oid.to_string()),
            publication: Some(publication),
            publication_oid: publication_oid.map(|oid| oid.to_string()),
            publication_pending: pending,
            cleanup: Some(cleanup),
            cleanup_pending: cleanup_reason,
            made_ready,
            made_ready_state,
            ..self.data()
        }
    }

    /// The answer to an operation that reached primary. What it left to do
    /// is the same request's to continue, whatever stopped it.
    fn reached(&self, service: &RepositoryService, accepted: &Accepted, reached: &Reached) -> Ran {
        let code = reached_code(reached);
        // A code's own action for each of these would be wrong: a hand-off
        // is continued by the request that recomputes what it reports, and
        // a host category carries no authority to approve.
        let recovery: Vec<RecoveryAction> = match code {
            ResultCode::DiscoveryPending => vec![outcome::same_request(accepted.request_id)],
            ResultCode::HostApprovalRequired => {
                then_inspect(outcome::same_request(accepted.request_id), accepted)
            }
            _ => Vec::new(),
        };
        Ran {
            answer: Answer {
                effects: reached_effects(reached),
                recovery,
                ..Answer::stopped(code).with_data(MutationDataDto::Lifecycle(Box::new(
                    self.reached_data(service, &accepted.root(), reached),
                )))
            },
            standing: if code == ResultCode::Ok {
                Standing::Final
            } else {
                Standing::Owed
            },
        }
    }

    /// The answer of a pull-request close that finished, whatever way: its
    /// code is the answer's, and it names what the record wrote and what its
    /// publication did. Nothing reached primary. A close whose index step is
    /// yet to run is owed, and the request that gave the answer continues it.
    fn branch_reached(
        &self,
        service: &RepositoryService,
        accepted: &Accepted,
        outcome: &BranchClosureOutcome,
        index_pending: bool,
    ) -> Ran {
        let Some(action) = closure_action(outcome.action()) else {
            return Ran {
                answer: Answer::stopped(ResultCode::RecoveryRequired),
                standing: Standing::Owed,
            };
        };
        self.branch_record.store(true, Ordering::Relaxed);
        let code = branch_code(outcome.answer());
        let wrote = outcome.checkpoint_oid().is_some();
        let effects = Effects {
            write: if wrote {
                WriteEffect::Written
            } else {
                WriteEffect::NotRequested
            },
            checkpoint: if wrote {
                CheckpointEffect::Committed
            } else {
                CheckpointEffect::NotRequested
            },
            ..self.branch_published_effects(service, accepted, outcome.publication(), index_pending)
        };
        // The five answers that report what the record did; the others are
        // the consent's or the remote's, and carry nothing of it.
        // The sixth is R-35's: a record whose publication remote changed or
        // went left its commit on the local branch, and the data says what it
        // wrote, so that `item sync` is named as the way out.
        let data = (matches!(
            code,
            ResultCode::Ok
                | ResultCode::AlreadyClosing
                | ResultCode::AlreadyApplied
                | ResultCode::RemoteBranchDeleted
                | ResultCode::TicketClosed
        ) || outcome.answer() == BranchAnswer::RemoteChanged)
            .then(|| self.branch_data(service, &accepted.root(), action, outcome));
        branch_ran(accepted, code, index_pending, effects, data)
    }

    /// The answer of a pull-request promote that finished, whatever way: its
    /// code is the answer's, and it names what its context child published.
    /// Nothing reached primary. A promote whose index step is yet to run is
    /// owed, and the request that gave the answer continues it. Every such
    /// answer carries the promote's own data (design Part D).
    fn promotion_branch_reached(
        &self,
        service: &RepositoryService,
        accepted: &Accepted,
        outcome: &BranchPromotionOutcome,
        index_pending: bool,
    ) -> Ran {
        self.branch_record.store(true, Ordering::Relaxed);
        branch_ran(
            accepted,
            promotion_branch_code(outcome.answer()),
            index_pending,
            self.branch_published_effects(service, accepted, outcome.publication(), index_pending),
            Some(self.promotion_data(service, &accepted.root(), outcome)),
        )
    }

    /// What a finished pull-request promote did, as its answer's data: what
    /// its child published, whether the primary holds the document, and the
    /// link record's link as it stands. A document the primary holds is given
    /// no link. A `promoted` answer whose record wrote no row, because the
    /// document's context was gone when it finished (RR8), still gives the
    /// link, built at answer time from the record's own remote and primary
    /// branch, as the record built the one it would have written; that is
    /// the one choice here that reads anything but the row, and a replay
    /// answers with the envelope stored, so it never builds again.
    fn promotion_data(
        &self,
        service: &RepositoryService,
        root: &Path,
        outcome: &BranchPromotionOutcome,
    ) -> MutationDataDto {
        let answer = outcome.answer();
        let primary_holds = answer == PromotionAnswer::PrimaryHolds;
        let link = if primary_holds {
            None
        } else {
            resolve_root(service, root).ok().and_then(|repository| {
                service
                    .read_session(RepositoryOperation::Read, |connection| {
                        let id = self.id.to_string();
                        let row = crate::repository::pull_request_links::link_of(
                            connection,
                            repository.registration_id(),
                            crate::repository::authoring_kind_segment(&AuthoringKind::Document),
                            &id,
                        )?;
                        Ok(row.or_else(|| {
                            (answer == PromotionAnswer::Promoted)
                                .then(|| {
                                    crate::repository::promotion::answer::withheld_link(
                                        connection,
                                        repository.registration_id(),
                                        repository.root(),
                                        outcome.operation_id(),
                                    )
                                })
                                .flatten()
                        }))
                    })
                    .ok()
                    .flatten()
            })
        };
        MutationDataDto::PullRequestPromotion(Box::new(PullRequestPromotionMutationDto {
            r#type: PullRequestPromotionMutationType::PullRequestPromotion,
            item_id: self.id.to_string(),
            publication: match outcome.publication() {
                Some(PromotionPublication::Published { oid: _ }) => {
                    Some(PullRequestPromotionPublication::Published)
                }
                Some(PromotionPublication::AlreadyCurrent { oid: _ }) => {
                    Some(PullRequestPromotionPublication::Current)
                }
                Some(PromotionPublication::Pending { reason: _ }) | None => None,
            },
            primary_holds,
            pull_request: link.as_ref().map(crate::repository::PullRequestDto::from),
            blockers: if answer == PromotionAnswer::HistoryUnresolved {
                vec![LifecycleBlocker::HistoryUnresolved]
            } else {
                Vec::new()
            },
        }))
    }

    /// The effects every branch answer has: whether the index is current, and
    /// what the record's context child published. What a publication child
    /// pushed is its own result; a record that ran none (an abandon) still
    /// shows what its context child pushed (R-32).
    fn branch_published_effects(
        &self,
        service: &RepositoryService,
        accepted: &Accepted,
        publication: Option<PromotionPublication>,
        index_pending: bool,
    ) -> Effects {
        let published = match publication {
            Some(PromotionPublication::Published { oid }) => Some(oid),
            Some(PromotionPublication::AlreadyCurrent { oid: _ }) => None,
            Some(PromotionPublication::Pending { reason: _ }) | None => {
                self.context_child_push(service, accepted)
            }
        };
        Effects {
            discovery: if index_pending {
                DiscoveryEffect::Pending
            } else {
                DiscoveryEffect::Current
            },
            publication: match (publication, published) {
                (Some(PromotionPublication::AlreadyCurrent { oid: _ }), _) => {
                    PublicationEffect::Current
                }
                (_, Some(_)) => PublicationEffect::Published,
                (_, None) => PublicationEffect::NotRequested,
            },
            commit_oid: published.map(|oid| oid.to_string()),
            ..Effects::not_requested()
        }
    }

    /// The commit the record's context child pushed, which its row says the
    /// remote accepted.
    fn context_child_push(
        &self,
        service: &RepositoryService,
        accepted: &Accepted,
    ) -> Option<git2::Oid> {
        let parent = V::parent(service, &accepted.root(), accepted.operation_id)
            .ok()
            .flatten()?;
        landed_push(service, &accepted.scope, parent.children[0]?)
    }

    /// What a finished branch record did, as its answer's data: the record's
    /// own facts, and the link record's link as it stands (a withdraw keeps
    /// the one an earlier close gave).
    fn branch_data(
        &self,
        service: &RepositoryService,
        root: &Path,
        action: PullRequestClosureAction,
        outcome: &BranchClosureOutcome,
    ) -> MutationDataDto {
        let link = resolve_root(service, root).ok().and_then(|repository| {
            service
                .read_session(RepositoryOperation::Read, |connection| {
                    Ok(crate::repository::pull_request_links::link_of(
                        connection,
                        repository.registration_id(),
                        crate::repository::authoring_kind_segment(&AuthoringKind::Ticket),
                        &self.id.to_string(),
                    )?)
                })
                .ok()
                .flatten()
        });
        MutationDataDto::PullRequestClosure(Box::new(PullRequestClosureMutationDto {
            r#type: PullRequestClosureMutationType::PullRequestClosure,
            action,
            closure: PullRequestClosureDto {
                recording: match outcome.recording() {
                    BranchRecording::Recorded => PullRequestClosureRecording::Recorded,
                    BranchRecording::Existing => PullRequestClosureRecording::Existing,
                    BranchRecording::Withdrawn => PullRequestClosureRecording::Withdrawn,
                    BranchRecording::Nothing => PullRequestClosureRecording::Nothing,
                },
                closed_at: outcome.closed_at().map(str::to_owned),
            },
            checkpoint_oid: outcome.checkpoint_oid().map(|oid| oid.to_string()),
            publication: match outcome.publication() {
                Some(PromotionPublication::Published { oid: _ }) => {
                    Some(PullRequestClosurePublication::Published)
                }
                Some(PromotionPublication::AlreadyCurrent { oid: _ }) => {
                    Some(PullRequestClosurePublication::Current)
                }
                Some(PromotionPublication::Pending { reason: _ }) | None => None,
            },
            retired_context: outcome.retired_oid().map(|oid| oid.to_string()),
            pull_request: link.as_ref().map(crate::repository::PullRequestDto::from),
            // A closure that was closed already is what a closed ticket's
            // prepare names, and a step-3 refusal for it is named the same.
            blockers: if outcome.answer() == BranchAnswer::AlreadyClosed {
                vec![LifecycleBlocker::AlreadyClosed]
            } else {
                Vec::new()
            },
        }))
    }

    /// The data of an answer that names what stands in the way.
    fn blocked_data(&self, blockers: Vec<LifecycleBlocker>) -> MutationDataDto {
        MutationDataDto::Lifecycle(Box::new(LifecycleMutationDto {
            blockers,
            ..self.data()
        }))
    }

    /// The answer to an operation that stopped. What it left is the parent's
    /// to say: it is read after the call, and another call of the request may
    /// have moved it since this one's stop.
    #[cfg(test)]
    fn stopped(
        &self,
        service: &RepositoryService,
        accepted: &Accepted,
        stop: Stop,
        entered_again: bool,
    ) -> Ran {
        self.stopped_as(service, accepted, stop, entered_again, false)
    }

    /// `stopped`. With `own_stop`, a context child's stop that the library
    /// ended the parent over answers with the stop's own code and data, not
    /// with the ended record's refusal (the factory's close, ruling 2-3).
    fn stopped_as(
        &self,
        service: &RepositoryService,
        accepted: &Accepted,
        stop: Stop,
        entered_again: bool,
        own_stop: bool,
    ) -> Ran {
        let root = accepted.root();
        let primary = accepted.position.base_ref.as_deref();
        let (code, blockers, offers_nothing) = stop_answer(&stop);
        let parent = match V::parent(service, &root, accepted.operation_id) {
            // Nothing can be said of what it left: the record is left.
            Err(_) => {
                return Ran {
                    answer: Answer::stopped(code),
                    standing: Standing::Stopped { journal: None },
                };
            }
            Ok(parent) => parent,
        };
        let Some(view) = parent else {
            // A call entered again may be meeting the call it came after,
            // which has yet to begin its record: the record is that call's
            // too, and is not deleted under it.
            let (recovery, standing) = if entered_again && outcome::passes_by_itself(code) {
                (Vec::new(), Standing::Owed)
            } else {
                (
                    no_parent_recovery(code),
                    Standing::Stopped {
                        journal: Some(JournalRow::Absent),
                    },
                )
            };
            return Ran {
                answer: Answer {
                    recovery,
                    data: blockers.map(|blockers| self.blocked_data(blockers)),
                    offers_nothing,
                    ..Answer::stopped(code)
                },
                standing,
            };
        };
        if let Some(answer) = self.ended_answer(service, &root, primary, &view)
            && !(own_stop && matches!(stop, Stop::ContextSynchronization(_)))
        {
            return Ran {
                answer,
                standing: Standing::Final,
            };
        }
        let effects = parent_effects(&V::KIND, service, &root, primary, &view);
        if view.path == RecordPath::Branch {
            return self.branch_stopped(service, accepted, stop, &view, effects, blockers);
        }
        if view.path == RecordPath::Cleanup {
            return self.cleanup_stopped(service, accepted, stop, &view, effects);
        }
        let report = self.made_ready(
            service,
            &root,
            if !parent_integrated(&root, primary, &view) {
                MadeReadyFrom::BeforeIntegration
            } else if view.checkpoint.is_none()
                && view.integration_kind == Some(IntegrationKind::AlreadyContained)
            {
                MadeReadyFrom::CleanupOnly
            } else {
                MadeReadyFrom::Stop
            },
        );
        // This call's stop is not the request's last word: the next call gets
        // the outcome the parent stored.
        if view.step == ParentStep::Complete || view.answered {
            return Ran {
                answer: Answer {
                    effects,
                    data: self.stop_data(
                        None,
                        false,
                        &view,
                        CheckpointEffect::NotRequested,
                        report,
                    ),
                    recovery: vec![outcome::same_request(accepted.request_id)],
                    ..Answer::stopped(code)
                },
                standing: Standing::Owed,
            };
        }
        // A child's stop names the item for both verbs, as its route out is
        // the item's: the human answer prints it from this data.
        let child = matches!(stop, Stop::ContextSynchronization(_));
        let blockers = self.named_blockers(service, &root, &stop, blockers);
        Ran {
            answer: Answer {
                data: self.stop_data(blockers, child, &view, effects.checkpoint, report),
                effects,
                recovery: standing_recovery(code, accepted),
                offers_nothing,
                ..Answer::stopped(code)
            },
            standing: Standing::Owed,
        }
    }

    /// A binding of the item `id` in the repository at `root`, which has
    /// observed nothing yet.
    pub(super) fn new(root: PathBuf, id: ItemId) -> Self {
        Self {
            root,
            id,
            expected: None,
            closure_exists: false,
            branch_record: AtomicBool::new(false),
            verb: PhantomData,
        }
    }

    /// What a cleanup reports: the item and the operation, and what the
    /// remote's branch was found to be, when the record stored it.
    fn cleanup_data(
        &self,
        operation: OperationId,
        remote_branch: Option<ContextCleanupRemoteBranch>,
        pending: Option<ContextCleanupPending>,
        configuration: Option<ContextCleanupConfigurationDto>,
    ) -> MutationDataDto {
        MutationDataDto::ContextCleanup(Box::new(ContextCleanupMutationDto {
            r#type: ContextCleanupMutationType::ContextCleanup,
            item_id: self.id.to_string(),
            kind: V::DTO_KIND,
            operation_id: operation.to_string(),
            remote_branch,
            pending,
            configuration,
        }))
    }

    /// The answer of a cleanup that finished (CC17): `ok` with what the record
    /// stored of the remote's branch. A cleanup whose index step is yet to run
    /// is owed, and the request that gave the answer continues it.
    fn cleanup_reached(&self, accepted: &Accepted, reached: &CleanupReached) -> Ran {
        let outcome = &reached.outcome;
        let code = if reached.index_pending {
            ResultCode::DiscoveryPending
        } else {
            ResultCode::Ok
        };
        Ran {
            answer: Answer {
                effects: Effects {
                    discovery: if reached.index_pending {
                        DiscoveryEffect::Pending
                    } else {
                        DiscoveryEffect::Current
                    },
                    cleanup: CleanupEffect::Complete,
                    ..Effects::not_requested()
                },
                recovery: if reached.index_pending {
                    vec![outcome::same_request(accepted.request_id)]
                } else {
                    Vec::new()
                },
                ..Answer::stopped(code).with_data(self.cleanup_data(
                    outcome.operation_id(),
                    Some(remote_branch_state(outcome.remote_branch())),
                    None,
                    None,
                ))
            },
            standing: if reached.index_pending {
                Standing::Owed
            } else {
                Standing::Final
            },
        }
    }

    /// The answer to a cleanup that stopped (design Part E item 3). Its
    /// record is left at its step, and the same request goes on from there,
    /// once what stopped it is gone: a cancellation, a removal that found the
    /// context changed, a configuration that is not the one it began with.
    fn cleanup_stopped(
        &self,
        service: &RepositoryService,
        accepted: &Accepted,
        stop: Stop,
        view: &ParentView<LifecycleBlocker>,
        effects: Effects,
    ) -> Ran {
        let (code, _, offers_nothing) = stop_answer(&stop);
        // This call's stop is not the request's last word: the next call gets
        // the outcome the record stored.
        if view.step == ParentStep::Complete {
            return Ran {
                answer: Answer {
                    effects,
                    recovery: vec![outcome::same_request(accepted.request_id)],
                    ..Answer::stopped(code)
                },
                standing: Standing::Owed,
            };
        }
        let (pending, configuration) = match &stop {
            Stop::Cancelled | Stop::Interrupted => (ContextCleanupPending::Cancelled, None),
            Stop::ConfigurationChanged { remote, primary } => (
                ContextCleanupPending::ConfigurationChanged,
                Some(ContextCleanupConfigurationDto {
                    remote: remote.clone(),
                    primary_branch: primary.clone(),
                }),
            ),
            Stop::Busy => (ContextCleanupPending::Busy, None),
            Stop::PollYielding => (ContextCleanupPending::PollYielding, None),
            Stop::Repository(error) if error.kind == RepositoryErrorKind::RepositoryBusy => {
                (ContextCleanupPending::Busy, None)
            }
            Stop::ContextSynchronization(error)
                if matches!(error.as_ref(), SynchronizationError::Busy) =>
            {
                (ContextCleanupPending::Busy, None)
            }
            _ => (ContextCleanupPending::RecoveryRequired, None),
        };
        let remote_branch = V::remote_branch_of(service, &accepted.root(), accepted.operation_id)
            .map(remote_branch_state);
        // A host that is not trusted is answered with its data, as `item sync`
        // answers it: what the person needs to approve or replace it.
        let host = match &stop {
            Stop::ContextSynchronization(error) => super::sync::host_data(error),
            _ => None,
        };
        // The remote's branch, or the removal's first step, has been passed:
        // something durable has changed whatever the effects say.
        let removed = matches!(
            view.step,
            ParentStep::WorktreeRemoved | ParentStep::BranchDeleted
        );
        let recovery = match &stop {
            // The configuration is looked at, and restored, before the same
            // request goes on (K-22).
            Stop::ConfigurationChanged { .. } => {
                let mut actions = outcome::inspect_the_root_it_lies_in(&accepted.root());
                actions.push(outcome::same_request(accepted.request_id));
                actions
            }
            // The fenced reservation's operation is given up, after the
            // repository is looked at (R10).
            Stop::Fenced(operation) => {
                let mut actions = outcome::inspect_the_root_it_lies_in(&accepted.root());
                actions.extend(outcome::abandon_operation(&accepted.root(), *operation));
                actions
            }
            _ => standing_recovery(code, accepted),
        };
        // What it was refused for, named as `item sync` names it: the one a
        // busy error of the repository names, and the one that holds the
        // reservation a busy or yielding answer was refused.
        let reason = match &stop {
            Stop::Repository(error) => error.busy_reason(),
            _ => None,
        };
        let blocker = match &stop {
            Stop::Repository(error) if error.kind == RepositoryErrorKind::RepositoryBusy => {
                error.blocker().cloned()
            }
            Stop::Busy | Stop::PollYielding => {
                service.reservation_holder(&accepted.root(), accepted.operation_id)
            }
            Stop::ContextSynchronization(error) => error.blocker().cloned().or_else(|| {
                matches!(error.as_ref(), SynchronizationError::Busy)
                    .then(|| service.reservation_holder(&accepted.root(), accepted.operation_id))
                    .flatten()
            }),
            _ => None,
        };
        Ran {
            answer: Answer {
                data: host.or_else(|| {
                    Some(self.cleanup_data(
                        accepted.operation_id,
                        remote_branch,
                        Some(pending),
                        configuration,
                    ))
                }),
                effects,
                recovery,
                offers_nothing,
                local_change: removed,
                ..Answer::stopped(code)
            }
            .naming(service, &accepted.root(), blocker.as_ref())
            .held_back_by(reason),
            standing: Standing::Owed,
        }
    }

    /// The answer to a branch record that stopped. It closed nothing, so it
    /// reports no tickets made ready. A child that stopped answers as `item
    /// sync` answers that stop (design R-5), with its data: the host that is
    /// not trusted, or the conflict's next step; what stands in the way of the
    /// record's own step is named as a blocked prepare names it. Whichever
    /// call stopped it, the next call of the same request continues it.
    fn branch_stopped(
        &self,
        service: &RepositoryService,
        accepted: &Accepted,
        stop: Stop,
        view: &ParentView<LifecycleBlocker>,
        effects: Effects,
        blockers: Option<Vec<LifecycleBlocker>>,
    ) -> Ran {
        let (code, _, offers_nothing) = stop_answer(&stop);
        // This call's stop is not the request's last word: the next call gets
        // the answer the record stored.
        if view.step == ParentStep::Complete || view.answered {
            return Ran {
                answer: Answer {
                    effects,
                    recovery: vec![outcome::same_request(accepted.request_id)],
                    ..Answer::stopped(code)
                },
                standing: Standing::Owed,
            };
        }
        let data = match (&stop, blockers) {
            (_, Some(blockers)) => Some(self.blocked_data(blockers)),
            (Stop::ContextSynchronization(error), None) => match error.as_ref() {
                SynchronizationError::ConflictPending {
                    target: _,
                    operation_id,
                    stage: _,
                } => Some(MutationDataDto::SynchronizationConflict(
                    SynchronizationConflictMutationDto {
                        r#type: SynchronizationConflictType::SynchronizationConflict,
                        conflict: super::sync::conflict_next(
                            service,
                            &accepted.root(),
                            *operation_id,
                        ),
                    },
                )),
                error => super::sync::host_data(error),
            },
            _ => None,
        };
        // The operation it was refused for, named as `item sync` names it: the
        // one a busy error of the repository names, and the one that holds the
        // reservation a child was refused (ruling 61).
        let reason = match &stop {
            Stop::Repository(error) => error.busy_reason(),
            _ => None,
        };
        let blocker = match &stop {
            Stop::Repository(error) if error.kind == RepositoryErrorKind::RepositoryBusy => {
                error.blocker().cloned()
            }
            Stop::ContextSynchronization(error) => error.blocker().cloned().or_else(|| {
                matches!(error.as_ref(), SynchronizationError::Busy)
                    .then(|| service.reservation_holder(&accepted.root(), accepted.operation_id))
                    .flatten()
            }),
            _ => None,
        };
        Ran {
            answer: Answer {
                data,
                effects,
                recovery: standing_recovery(code, accepted),
                offers_nothing,
                ..Answer::stopped(code)
            }
            .naming(service, &accepted.root(), blocker.as_ref())
            .held_back_by(reason),
            standing: Standing::Owed,
        }
    }

    /// What a stop names as standing in the way. A refused merge or a child's
    /// conflict is the repository's to name, and a preview reads it with
    /// nothing changed.
    fn named_blockers(
        &self,
        service: &RepositoryService,
        root: &Path,
        stop: &Stop,
        blockers: Option<Vec<LifecycleBlocker>>,
    ) -> Option<Vec<LifecycleBlocker>> {
        let names_its_state = match stop {
            Stop::RecoveryRequired => true,
            Stop::ContextSynchronization(error) => {
                outcome::synchronization_error_code(error) == ResultCode::RecoveryRequired
            }
            _ => false,
        };
        match (blockers, names_its_state) {
            (Some(blockers), _) => Some(blockers),
            (None, true) => match V::observe(service, root, &self.id) {
                Ok(Observed::Blocked(blockers)) => Some(blockers),
                Ok(
                    Observed::Ready(_)
                    | Observed::Cleanup(_)
                    | Observed::NothingToWithdraw
                    | Observed::PrimaryHoldsDocument
                    | Observed::PublicationRemoteRequired,
                )
                | Err(_) => None,
            },
            (None, false) => None,
        }
    }

    /// The data of a stop: its blockers, with the checkpoint it wrote, and its
    /// report. A closure's stop reports; a promotion's has its blockers to
    /// say, and names its item when its child stopped (`child`).
    fn stop_data(
        &self,
        blockers: Option<Vec<LifecycleBlocker>>,
        child: bool,
        view: &ParentView<LifecycleBlocker>,
        checkpoint: CheckpointEffect,
        (made_ready, made_ready_state): MadeReadyReport,
    ) -> Option<MutationDataDto> {
        let data = match blockers {
            Some(blockers) => {
                let written = view
                    .checkpoint
                    .filter(|_| checkpoint == CheckpointEffect::Committed);
                LifecycleMutationDto {
                    blockers,
                    recording: written.map(|_| LifecycleRecording::Record),
                    checkpoint_oid: written.map(|oid| oid.to_string()),
                    ..self.data()
                }
            }
            None if V::REPORTS_MADE_READY || child => self.data(),
            None => return None,
        };
        Some(MutationDataDto::Lifecycle(Box::new(LifecycleMutationDto {
            made_ready,
            made_ready_state,
            ..data
        })))
    }

    /// The one domain call, under the request's operation ID, whose steps
    /// are reported to the call's sink.
    fn call(&self, call: &CallContext<'_>, accepted: &Accepted, entered_again: bool) -> Ran {
        self.call_with(call, accepted, entered_again, None)
    }

    /// `call`, or with `tips` the factory's close: the same call path, the
    /// domain close against the tips.
    fn call_with(
        &self,
        call: &CallContext<'_>,
        accepted: &Accepted,
        entered_again: bool,
        tips: Option<ClosureTips>,
    ) -> Ran {
        let mut stages = Stages {
            session: call.session,
            subject: Subject::of(self, accepted),
            closure_exists: self.closure_exists,
        };
        let called = self.expected.and_then(|expected| match tips {
            None => V::call(
                call.session,
                call.service,
                accepted.root(),
                accepted.operation_id,
                self.id.clone(),
                expected,
                accepted.request_id,
                &mut stages,
            ),
            Some(tips) => verb::close_expecting(
                call.session,
                call.service,
                accepted.root(),
                accepted.operation_id,
                self.id.clone(),
                expected,
                tips,
                accepted.request_id,
                &mut stages,
            ),
        });
        let ran = match called {
            Some(Ok(Called::Reached(reached))) => self.reached(call.service, accepted, &reached),
            Some(Ok(Called::Branch {
                outcome: Branched::Closure(outcome),
                index_pending,
            })) => self.branch_reached(call.service, accepted, &outcome, index_pending),
            Some(Ok(Called::Branch {
                outcome: Branched::Promotion(outcome),
                index_pending,
            })) => self.promotion_branch_reached(call.service, accepted, &outcome, index_pending),
            Some(Ok(Called::Cleanup(reached))) => self.cleanup_reached(accepted, &reached),
            Some(Err(stop)) => {
                let stop = self.interrupted_as_asked(call, accepted, stop);
                self.stopped_as(call.service, accepted, stop, entered_again, tips.is_some())
            }
            // No consent was observed, or the session has no credentials:
            // nothing was called, and the record is left as it is.
            None => Ran {
                answer: Answer::stopped(ResultCode::InternalError),
                standing: Standing::Stopped { journal: None },
            },
        };
        // The cancellation is answered, so the next call starts clean. A
        // call that dies before this, or a take that fails, leaves the flag,
        // and the next call answers `cancelled` once more.
        if ran.answer.code == ResultCode::Cancelled {
            let _ = call.service.take_cancellation(accepted.request_id);
        }
        ran
    }

    /// `Interrupted` is `cancelled` once the call, the request or the parent
    /// was asked to stop. Anything else that interrupts it is no cancellation.
    fn interrupted_as_asked(
        &self,
        call: &CallContext<'_>,
        accepted: &Accepted,
        stop: Stop,
    ) -> Stop {
        if !matches!(stop, Stop::Interrupted) {
            return stop;
        }
        let asked = call.session.cancelled()
            || call
                .service
                .cancellation_requested(accepted.request_id)
                .unwrap_or(false)
            || V::parent(call.service, &accepted.root(), accepted.operation_id)
                .is_ok_and(|parent| parent.is_some_and(|parent| parent.cancel_requested));
        if asked { Stop::Cancelled } else { stop }
    }

    /// The answer to what stands in the way of a request entered again with
    /// no parent, as a prepare gives it. Its data holds what a prepare's
    /// refusal would, since `execute` has no other place for it.
    fn blocked_again(
        &self,
        service: &RepositoryService,
        root: &Path,
        blockers: Vec<LifecycleBlocker>,
    ) -> Answer {
        if names_no_item(service, root, &self.id, &blockers) {
            return Answer::stopped(ResultCode::ItemNotFound);
        }
        Answer::stopped(blocked_code(&blockers)).with_data(self.blocked_data(blockers))
    }

    /// A parent that has ended answers its request from what it holds.
    fn ended_answer(
        &self,
        service: &RepositoryService,
        root: &Path,
        primary: Option<&str>,
        parent: &ParentView<LifecycleBlocker>,
    ) -> Option<Answer> {
        self.note_path(parent.path);
        // A finished branch record answers from its stored answer, which the
        // domain gives: whatever ended it, it is the run's to report.
        if parent.answered {
            return None;
        }
        let effects = parent_effects(&V::KIND, service, root, primary, parent);
        let answer = match &parent.refusal {
            Some(Refusal::Blocked(blockers)) => Answer::stopped(blocked_code(blockers))
                .with_data(self.blocked_data(blockers.clone())),
            Some(Refusal::ExternalChange | Refusal::ReconfirmationRequired) => {
                Answer::stopped(ResultCode::ExternalChange)
            }
            // The record's own check makes this unreachable: a parent that
            // says it was abandoned is not run, whatever it holds.
            None if parent.step == ParentStep::Abandoned => {
                Answer::stopped(ResultCode::ExternalChange)
            }
            None if parent.step == ParentStep::Superseded => Answer {
                offers_nothing: true,
                ..Answer::stopped(ResultCode::RequestMismatch)
            },
            None => return None,
        };
        Some(Answer { effects, ..answer })
    }
}

impl<V: LifecycleVerb> Binding for LifecycleBinding<V> {
    fn command(&self) -> Command {
        V::COMMAND
    }

    /// A parent's row is in the remote journal when it has one, and records
    /// phases and no checkpoint step.
    fn ended_without_checkpoint(&self) -> EndedWithoutCheckpoint {
        EndedWithoutCheckpoint::SaysNothing
    }

    fn place(&self) -> Place<'_> {
        Place::Repository(&self.root)
    }

    fn target(&self) -> String {
        format!(
            "{}/{}",
            super::super::super::authoring_kind_segment(&V::KIND),
            self.id
        )
    }

    fn fields(&self, builder: IntentDigestBuilder) -> IntentDigestBuilder {
        let Self {
            // What the digest is begun with: the scope and the target. The
            // request holds nothing else.
            root: _,
            id: _,
            // What a call observed, and no part of the request.
            expected: _,
            closure_exists: _,
            branch_record: _,
            verb: _,
        } = self;
        builder
    }

    /// A direct request's position is on primary, so its result names
    /// primary: the context's worktree does not outlive a complete run. A
    /// branch record is placed on primary too, but it never reaches it: its
    /// answers name the ticket's branch and its worktree, as `item sync`,
    /// `comment add` and `ticket save` do for the same commit (decision 17).
    fn scope(&self, repository: Option<String>, position: Option<&Position>) -> Scope {
        if self.names_branch() {
            return branch_scope(&V::KIND, &self.id, repository, &self.root);
        }
        Scope {
            repository,
            item_id: Some(self.id.to_string()),
            branch: position.and_then(|position| position.branch().map(str::to_owned)),
            worktree: None,
            remote: None,
        }
    }

    /// A stored answer is given again from the request's record, with no
    /// prepare to have observed it: the parent says which path it was.
    fn settled(&self, service: &RepositoryService, accepted: &Accepted) {
        if let Ok(Some(parent)) = V::parent(service, &accepted.root(), accepted.operation_id) {
            self.note_path(parent.path);
        }
    }

    /// Observes, and gives the digest the boundary compares with the
    /// confirmation's. What the preview covers is not checked here, with one
    /// exception: an identity removed since the preview, alone, is
    /// answered as what it is, since a new preview would only say the same.
    /// The request is placed on primary, whose reachability a replay checks.
    fn prepare(&mut self, call: &CallContext<'_>) -> Result<Prepared, Answer> {
        let (root, _, observed) = self.observe(call.service)?;
        if let Observed::Blocked(blockers) = &observed
            && matches!(blockers.as_slice(), [LifecycleBlocker::IdentityRequired])
        {
            return Err(Answer::stopped(ResultCode::IdentityRequired)
                .with_data(self.blocked_data(blockers.clone())));
        }
        // No publication remote is no change of state to consent to, as a
        // synchronization's is not: it is refused as it is at a preview.
        if matches!(observed, Observed::PublicationRemoteRequired) {
            return Err(Answer::stopped(ResultCode::PublicationRemoteRequired));
        }
        let position = primary_position(&root)?;
        self.expected = match &observed {
            Observed::Ready(ready) => Some(ready.expected),
            Observed::Cleanup(ready) => Some(ready.expected),
            Observed::Blocked(_)
            | Observed::NothingToWithdraw
            | Observed::PrimaryHoldsDocument
            | Observed::PublicationRemoteRequired => None,
        };
        self.closure_exists = closure_exists(&observed);
        Ok(Prepared {
            family: Some(OperationFamily::Remote),
            position,
            expected: None,
            observation: Some(digest_of(V::COMMAND, &observed).to_stored()),
        })
    }

    fn run(&self, call: &CallContext<'_>, accepted: &Accepted) -> Ran {
        self.call(call, accepted, false)
    }

    fn reenter(
        &mut self,
        call: &CallContext<'_>,
        accepted: &Accepted,
        journal: JournalRow,
    ) -> Result<Entered, Ran> {
        confirm::reenter(self, call, accepted, journal)
    }

    fn as_confirmed(&mut self) -> Option<&mut dyn Confirmed> {
        Some(self)
    }

    fn rerun(&self, call: &CallContext<'_>, accepted: &Accepted, _entered: &Entered) -> Ran {
        self.call(call, accepted, true)
    }
}

impl<V: LifecycleVerb> Confirmed for LifecycleBinding<V> {
    fn preview(&mut self, call: &CallContext<'_>) -> Result<Previewed, Answer> {
        let (root, repository_id, observed) = self.observe(call.service)?;
        // The configuration's answer comes ahead of the hold (R-33), and the
        // hold ahead of a withdraw's "nothing to withdraw" (decision 33,
        // ruling 35): an unfinished record of the ticket is what to go on with.
        if matches!(observed, Observed::PublicationRemoteRequired) {
            return Err(Answer::stopped(ResultCode::PublicationRemoteRequired));
        }
        self.held(call.service, repository_id)?;
        let digest = digest_of(V::COMMAND, &observed);
        let ready = match observed {
            Observed::Ready(ready) => ready,
            Observed::Cleanup(ready) => {
                return Ok(Previewed {
                    observation: digest.to_stored(),
                    effects: cleanup_effects(&ready),
                    details: PreviewDetailsDto::ContextCleanup(Box::new(cleanup_preview(
                        &self.id,
                        V::DTO_KIND,
                        self.slug_of(call.service, &root),
                        &ready,
                    ))),
                });
            }
            unoffered @ (Observed::NothingToWithdraw
            | Observed::PrimaryHoldsDocument
            | Observed::PublicationRemoteRequired) => {
                return Err(unoffered_answer(&unoffered).expect("a state with nothing to offer"));
            }
            Observed::Blocked(blockers) => {
                if names_no_item(call.service, &root, &self.id, &blockers) {
                    return Err(Answer::stopped(ResultCode::ItemNotFound));
                }
                return Err(Answer {
                    lifecycle_blocked: Some(LifecycleBlockedDto {
                        blockers: blockers.clone(),
                    }),
                    ..Answer::stopped(blocked_code(&blockers))
                });
            }
        };
        let key = ScopeKey::for_repository(&self.root)
            .ok_or_else(|| Answer::stopped(ResultCode::InvalidPath))?;
        if let (Some(record), Some(closure)) = (&ready.record, &ready.closure) {
            if closure_action(record.action).is_none() {
                return Err(Answer::stopped(ResultCode::RecoveryRequired));
            }
            // A label from the index, as the direct preview's is.
            let slug = self.slug_of(call.service, &root);
            return Ok(Previewed {
                observation: digest.to_stored(),
                effects: branch_effects(&ready, record.action, closure),
                details: PreviewDetailsDto::PullRequestClosure(Box::new(branch_preview(
                    key.as_str(),
                    &self.id,
                    slug,
                    &ready,
                    record,
                    closure,
                    configured_link(&root, &self.id),
                ))),
            });
        }
        if let Some(facts) = &ready.pull_request {
            return Ok(Previewed {
                observation: digest.to_stored(),
                effects: ready_effects(&ready),
                details: PreviewDetailsDto::PullRequestPromotion(Box::new(promotion_preview(
                    &self.id, &ready, facts,
                ))),
            });
        }
        let closure = ready.closure.as_ref().map(|closure| match closure {
            PlannedClosure::Record { closed_by } => LifecyclePlannedClosureDto {
                recording: LifecycleRecording::Record,
                closed_by: closed_by.clone(),
            },
            PlannedClosure::Existing {
                closed_at: _,
                closed_by,
            } => LifecyclePlannedClosureDto {
                recording: LifecycleRecording::Existing,
                closed_by: closed_by.clone(),
            },
        });
        let effects = ready_effects(&ready);
        let slug = self.slug_of(call.service, &root);
        Ok(Previewed {
            observation: digest.to_stored(),
            effects,
            details: PreviewDetailsDto::Lifecycle(Box::new(LifecyclePreviewDto {
                root: key.as_str().to_owned(),
                kind: V::DTO_KIND,
                item_id: self.id.to_string(),
                slug,
                branch: ready
                    .branch
                    .strip_prefix("refs/heads/")
                    .unwrap_or(&ready.branch)
                    .to_owned(),
                primary_branch: ready.primary_branch.clone(),
                remote: ready.remote.clone(),
                context_oid: ready.context_oid.to_string(),
                primary_oid: ready.primary_oid.to_string(),
                changes: ready.changes.iter().map(path_change).collect(),
                integration: match ready.integration {
                    PlannedIntegration::MergeCommit => LifecyclePlannedIntegration::MergeCommit,
                    PlannedIntegration::AlreadyContained => {
                        LifecyclePlannedIntegration::AlreadyContained
                    }
                },
                publication: match ready.publication {
                    PlannedPublication::Publish => LifecyclePlannedPublication::Publish,
                    PlannedPublication::PendingNoRemote => {
                        LifecyclePlannedPublication::PendingNoRemote
                    }
                },
                cleanup: LifecyclePlannedCleanupDto {
                    remote_branch: ready.cleanup.remote_branch,
                    worktree: ready.cleanup.worktree,
                    local_branch: ready.cleanup.local_branch,
                },
                closure,
            })),
        })
    }

    /// The parent record says where the request stands, as the module's
    /// comment says. A parent that goes on is called with the expectation it
    /// was begun with, not one read now.
    fn row(&mut self, call: &CallContext<'_>, accepted: &Accepted, _journal: &JournalRow) -> Row {
        let root = accepted.root();
        let parent = match V::parent(call.service, &root, accepted.operation_id) {
            Ok(Some(parent)) => parent,
            Ok(None) => return Row::Unrecorded,
            Err(error) => {
                return Row::answers(Ran {
                    answer: refused(error),
                    standing: Standing::Stopped { journal: None },
                });
            }
        };
        let primary = accepted.position.base_ref.as_deref();
        if let Some(answer) = self.ended_answer(call.service, &root, primary, &parent) {
            return Row::answers(Ran {
                answer,
                standing: Standing::Final,
            });
        }
        self.expected = Some(parent.expectation);
        Row::Unfinished
    }

    /// No parent: the request stopped before its record began. What is there
    /// is the consent's to judge, in `confirm::reenter`. A state now blocked
    /// answers as a prepare does, and the record is deleted.
    fn observe_again(
        &mut self,
        call: &CallContext<'_>,
        _accepted: &Accepted,
        _journal: &JournalRow,
    ) -> Result<Seen, Ran> {
        let (root, _, observed) = self.observe(call.service).map_err(|answer| Ran {
            answer,
            standing: Standing::Stopped { journal: None },
        })?;
        let found = digest_of(V::COMMAND, &observed);
        self.closure_exists = closure_exists(&observed);
        match observed {
            Observed::Ready(ready) => {
                self.expected = Some(ready.expected);
                Ok(Seen::State { found, own: None })
            }
            Observed::Cleanup(ready) => {
                self.expected = Some(ready.expected);
                Ok(Seen::State { found, own: None })
            }
            // A withdraw that has nothing left to withdraw is a state the
            // consent was not given for.
            Observed::NothingToWithdraw | Observed::PrimaryHoldsDocument => {
                self.expected = None;
                Ok(Seen::State { found, own: None })
            }
            Observed::PublicationRemoteRequired => Err(Ran {
                answer: Answer::stopped(ResultCode::PublicationRemoteRequired),
                standing: Standing::Stopped {
                    journal: Some(JournalRow::Absent),
                },
            }),
            Observed::Blocked(blockers) => Err(Ran {
                answer: self.blocked_again(call.service, &root, blockers),
                standing: Standing::Stopped {
                    journal: Some(JournalRow::Absent),
                },
            }),
        }
    }
}

/// What a request that has not settled shows of its effects, for a call that
/// finds its record accepted and does not run it.
pub(super) fn recorded_effects<V: LifecycleVerb>(
    service: &RepositoryService,
    accepted: &Accepted,
) -> Effects {
    let root = accepted.root();
    match V::parent(service, &root, accepted.operation_id) {
        Ok(Some(parent)) => parent_effects(
            &V::KIND,
            service,
            &root,
            accepted.position.base_ref.as_deref(),
            &parent,
        ),
        Ok(None) | Err(_) => Effects::not_requested(),
    }
}

/// What a cleanup request that has not settled shows of its effects: its
/// record is in the table of its item's kind, which the operation's ID says.
pub(super) fn recorded_cleanup_effects(
    service: &RepositoryService,
    accepted: &Accepted,
) -> Effects {
    let root = accepted.root();
    let parent = CleanupTicket::parent(service, &root, accepted.operation_id)
        .ok()
        .flatten()
        .map(|parent| (AuthoringKind::Ticket, parent))
        .or_else(|| {
            CleanupDocument::parent(service, &root, accepted.operation_id)
                .ok()
                .flatten()
                .map(|parent| (AuthoringKind::Document, parent))
        });
    match parent {
        Some((kind, parent)) => parent_effects(
            &kind,
            service,
            &root,
            accepted.position.base_ref.as_deref(),
            &parent,
        ),
        None => Effects::not_requested(),
    }
}

/// Whether primary holds what the parent integrates, read from its step: a
/// commit named by the record is not yet there, until primary holds
/// it, which a kill between the ref and the record leaves at `integrating`. A
/// superseded parent had reached cleanup, and only that is ever superseded.
fn parent_integrated(
    root: &Path,
    primary: Option<&str>,
    parent: &ParentView<LifecycleBlocker>,
) -> bool {
    // A branch record never integrates, nor does a cleanup record: whatever
    // its step, nothing reached primary.
    if matches!(parent.path, RecordPath::Branch | RecordPath::Cleanup) {
        return false;
    }
    match parent.step {
        ParentStep::Integrated
        | ParentStep::Published
        | ParentStep::PublicationPending
        | ParentStep::RemoteDeleted
        | ParentStep::WorktreeRemoving
        | ParentStep::WorktreeRemoved
        | ParentStep::BranchDeleted
        | ParentStep::Complete
        | ParentStep::Superseded => true,
        ParentStep::Integrating => parent
            .integration
            .is_some_and(|commit| evidence::still_reachable(root, primary, commit)),
        ParentStep::Confirmed
        | ParentStep::ContextSynchronized
        | ParentStep::RemoteDeleting
        | ParentStep::Abandoned => false,
    }
}

/// The commit a child's push is known to have put on the remote.
fn landed_push(
    service: &RepositoryService,
    scope: &ScopeKey,
    child: OperationId,
) -> Option<git2::Oid> {
    service
        .stored_push(scope, child)
        .ok()
        .flatten()
        .filter(|stored| stored.accepted)
        .map(|stored| stored.commit)
}

/// What a cleanup's record stored of the remote's branch, as the data says it.
fn remote_branch_state(outcome: RemoteBranchOutcome) -> ContextCleanupRemoteBranch {
    match outcome {
        RemoteBranchOutcome::Deleted => ContextCleanupRemoteBranch::Deleted,
        RemoteBranchOutcome::Absent => ContextCleanupRemoteBranch::Absent,
        RemoteBranchOutcome::Unneeded => ContextCleanupRemoteBranch::Unneeded,
    }
}

/// What a cleanup's record shows of its effects, by its step: nothing before
/// its removal, a cleanup that is pending through it, and a complete one once
/// it has finished, whose context the index holds when it has indexed it.
fn cleanup_parent_effects(
    service: &RepositoryService,
    root: &Path,
    parent: &ParentView<LifecycleBlocker>,
) -> Effects {
    match parent.step {
        ParentStep::Complete => Effects {
            discovery: if service.contexts_indexed(
                root,
                &[crate::repository::discovery::ContextKey::Item(
                    parent.item_id.clone(),
                )],
            ) {
                DiscoveryEffect::Current
            } else {
                DiscoveryEffect::Pending
            },
            cleanup: CleanupEffect::Complete,
            ..Effects::not_requested()
        },
        ParentStep::RemoteDeleting
        | ParentStep::RemoteDeleted
        | ParentStep::WorktreeRemoving
        | ParentStep::WorktreeRemoved
        | ParentStep::BranchDeleted => Effects {
            cleanup: CleanupEffect::Pending,
            ..Effects::not_requested()
        },
        ParentStep::Confirmed
        | ParentStep::ContextSynchronized
        | ParentStep::Integrating
        | ParentStep::Integrated
        | ParentStep::Published
        | ParentStep::PublicationPending
        | ParentStep::Abandoned
        | ParentStep::Superseded => Effects::not_requested(),
    }
}

/// The effects a parent shows: its own, by its step, and what its children made
/// that stays whatever stopped it. Before integration that is the
/// context child's merge on the context's branch and its landed push. After it,
/// the primary child's landed push, which the parent may not have recorded yet.
/// A branch record is never integrated: its second child is its publication
/// child, whose merge and push are on the context's branch too, and the commit
/// it wrote there is a write as well as a checkpoint.
/// Nothing is claimed of a row that can't be read.
fn parent_effects(
    kind: &AuthoringKind,
    service: &RepositoryService,
    root: &Path,
    primary: Option<&str>,
    parent: &ParentView<LifecycleBlocker>,
) -> Effects {
    if parent.path == RecordPath::Cleanup {
        return cleanup_parent_effects(service, root, parent);
    }
    let integrated = parent_integrated(root, primary, parent);
    let scope = ScopeKey::for_repository(root);
    // A checkpoint is written once the context's branch holds it, or primary
    // once that branch is gone: never whatever is checked out.
    let branch = context_names(root, kind, &parent.item_id.to_string()).branch_ref;
    let branch_stands = git2::Repository::open(root)
        .is_ok_and(|repository| repository.refname_to_id(&branch).is_ok());
    let holder = if branch_stands {
        Some(branch.as_str())
    } else {
        primary
    };
    let checkpoint = if parent
        .checkpoint
        .is_some_and(|commit| evidence::still_reachable(root, holder, commit))
    {
        CheckpointEffect::Committed
    } else {
        CheckpointEffect::NotRequested
    };
    // Current once the index holds what the parent changed, the primary and
    // the item's own context, whatever other contexts are owed.
    let discovery = || {
        if service.lifecycle_indexed(root, &parent.item_id) {
            DiscoveryEffect::Current
        } else {
            DiscoveryEffect::Pending
        }
    };
    let [context_child, primary_child] = parent.children;
    if !integrated {
        // A branch record's two children both work on the context's branch:
        // the second is its publication child, which pushes what the record
        // wrote. A direct close has only its context child before it
        // integrates.
        let branch_record = parent.path == RecordPath::Branch;
        let on_context = |child: Option<OperationId>| child.zip(scope.as_ref());
        let pushed = [primary_child.filter(|_| branch_record), context_child]
            .into_iter()
            .find_map(|child| {
                on_context(child).and_then(|(child, scope)| landed_push(service, scope, child))
            });
        let merged = [primary_child.filter(|_| branch_record), context_child]
            .into_iter()
            .find_map(|child| {
                on_context(child).and_then(|(child, scope)| {
                    super::sync::merge_made_on(service, scope, child, &branch)
                })
            });
        // The commit it wrote is a write as well as a checkpoint: the branch
        // record's whole work is on that branch.
        let write = if branch_record && checkpoint == CheckpointEffect::Committed {
            WriteEffect::Written
        } else {
            WriteEffect::NotRequested
        };
        if pushed.is_none() && merged.is_none() {
            return Effects {
                write,
                checkpoint,
                discovery: if write == WriteEffect::Written {
                    discovery()
                } else {
                    DiscoveryEffect::NotRequested
                },
                ..Effects::not_requested()
            };
        }
        return Effects {
            write,
            checkpoint,
            discovery: discovery(),
            publication: if pushed.is_some() {
                PublicationEffect::Published
            } else {
                PublicationEffect::NotRequested
            },
            integration: if merged.is_some() {
                IntegrationEffect::Complete
            } else {
                IntegrationEffect::NotRequested
            },
            commit_oid: pushed.or(merged).map(|oid| oid.to_string()),
            ..Effects::not_requested()
        };
    }
    Effects {
        write: WriteEffect::NotRequested,
        checkpoint,
        discovery: discovery(),
        publication: match parent.publication {
            Some(PublicationCategory::Published) => PublicationEffect::Published,
            Some(PublicationCategory::AlreadyCurrent) => PublicationEffect::Current,
            _ if primary_child
                .zip(scope.as_ref())
                .and_then(|(child, scope)| landed_push(service, scope, child))
                .is_some() =>
            {
                PublicationEffect::Published
            }
            _ => PublicationEffect::Pending,
        },
        integration: IntegrationEffect::Complete,
        cleanup: if parent.step == ParentStep::Complete {
            CleanupEffect::Complete
        } else {
            CleanupEffect::Pending
        },
        commit_oid: parent.integration.map(|oid| oid.to_string()),
    }
}

/// The code a stop answers with, the blockers it names, and whether the code's
/// actions are not to be offered. A repository error of any kind stays one: it
/// may follow a written checkpoint, so it never reads as a consent refusal.
fn stop_answer(stop: &Stop) -> (ResultCode, Option<Vec<LifecycleBlocker>>, bool) {
    match stop {
        Stop::Repository(error) => (outcome::repository_error_code(error.kind), None, false),
        Stop::Transport(error) => (outcome::ssh_transport_error_code(&error.kind), None, false),
        Stop::Blocked(blockers) => (blocked_code(blockers), Some(blockers.clone()), false),
        Stop::ExternalChange | Stop::ReconfirmationRequired | Stop::PrimaryAdvanced => {
            (ResultCode::ExternalChange, None, false)
        }
        Stop::IdentityRequired => (ResultCode::IdentityRequired, None, false),
        Stop::ContextSynchronization(error) => {
            (outcome::synchronization_error_code(error), None, false)
        }
        Stop::Busy => (ResultCode::Busy, None, false),
        Stop::PollYielding => (ResultCode::PollYielding, None, false),
        Stop::Cancelled => (ResultCode::Cancelled, None, false),
        Stop::Interrupted | Stop::RecoveryRequired | Stop::Fenced(_) => {
            (ResultCode::RecoveryRequired, None, false)
        }
        Stop::ConfigurationChanged {
            remote: _,
            primary: _,
        } => (ResultCode::RecoveryRequired, None, false),
        Stop::OperationMismatch => (ResultCode::RequestMismatch, None, true),
    }
}

/// With no parent the request is deleted, so a code whose own action is to
/// send it again offers a new preview. Any other code's action stands, and
/// `internal_error` has none.
fn no_parent_recovery(code: ResultCode) -> Vec<RecoveryAction> {
    if outcome::passes_by_itself(code) {
        vec![outcome::prepare_again()]
    } else {
        Vec::new()
    }
}

/// `first`, then a look at the repository.
fn then_inspect(first: RecoveryAction, accepted: &Accepted) -> Vec<RecoveryAction> {
    let mut actions = vec![first];
    actions.extend(outcome::inspect_the_root_it_lies_in(&accepted.root()));
    actions
}

/// What a code would offer wrongly while a parent stands. A host stop carries
/// no authority to approve. A child's `remote_branch_deleted` or
/// `merge_required` is one the same request cannot get past, so it isn't
/// offered: its cancellation lets the child go, and the repository shows what
/// happened to the branch. Every other code's own actions follow
/// the same request.
fn standing_recovery(code: ResultCode, accepted: &Accepted) -> Vec<RecoveryAction> {
    match code {
        ResultCode::HostApprovalRequired | ResultCode::HostReplacementRequired => {
            then_inspect(outcome::same_request(accepted.request_id), accepted)
        }
        _ if outcome::never_gets_past(code) => {
            then_inspect(outcome::request_cancel(accepted.request_id), accepted)
        }
        _ => Vec::new(),
    }
}

/// Whether `active`, the repository's reservation, is held by a child of the
/// parent `operation` of a promotion's or a closure's request. For any other
/// command there is no such parent.
pub(in super::super) fn held_by_its_child(
    service: &RepositoryService,
    command: Option<Command>,
    root: &Path,
    operation: OperationId,
    active: OperationId,
) -> bool {
    let parent = match command {
        Some(Command::DocumentPromote) => Promote::parent(service, root, operation),
        Some(Command::TicketClose) => Close::parent(service, root, operation),
        Some(Command::TicketWithdrawClosure) => Withdraw::parent(service, root, operation),
        _ => return false,
    };
    matches!(parent, Ok(Some(parent)) if parent.children.contains(&Some(active)))
}

/// An ID no item of this kind holds, as `item republish` answers it. An item
/// with no context reads as a missing context to the domain, and the index
/// tells the two apart, unless it is marked behind: then it cannot say.
fn names_no_item(
    service: &RepositoryService,
    root: &Path,
    id: &ItemId,
    blockers: &[LifecycleBlocker],
) -> bool {
    let unknown = blockers.contains(&LifecycleBlocker::ContextMissing)
        && service
            .repository_snapshot(root)
            .is_ok_and(|snapshot| !snapshot.refresh_required)
        && resolve_root(service, root).is_ok_and(|repository| {
            service
                .show_item_for_write(&repository, id)
                .is_err_and(|error| error.code() == ResultCode::ItemNotFound)
        });
    unknown
        || blockers.iter().any(|blocker| {
            matches!(
                blocker,
                LifecycleBlocker::NotADocument | LifecycleBlocker::NotATicket
            )
        })
}

#[cfg(test)]
#[path = "lifecycle_tests.rs"]
mod tests;
