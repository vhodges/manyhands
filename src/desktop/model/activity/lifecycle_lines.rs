//! What the lifecycle dialog and Activity say of a run's outcome (D5
//! design, A3 Outcomes), moved out of the view so the model depends on no
//! view module (Wave 04 Cycle 03b, R-41): each step's state, how a run
//! ended, how far it got (`Reach`), and the outcome lines, which report the
//! merge, the sharing and the tidy-up apart.
//!
//! Nothing here holds a title, body or path: only step titles, which may
//! name a remote or the main branch, and fixed words. The dialog's
//! drawing and its buttons are `view/lifecycle/running.rs`; each item here
//! is re-exported from its old path in `view/lifecycle/outcome.rs`.

use manyhands::{
    repository::{
        ContextCleanupMutationDto, ContextCleanupPending, ContextCleanupRemoteBranch, ItemDtoKind,
        LifecycleBlocker, LifecycleCleanupPendingReason, LifecycleCleanupState,
        LifecycleIntegrationKind, LifecycleMutationDto, LifecyclePublicationPendingReason,
        LifecyclePublicationState, MutationDataDto, PullRequestClosureAction,
        PullRequestClosureRecording, PullRequestDto, PullRequestPromotionPublication,
    },
    results::{
        CleanupEffect, Effects, Envelope, IntegrationEffect, Outcome, PublicationEffect, ResultCode,
    },
};

use super::copy::{
    ALREADY_APPROVED, ALREADY_CLOSED, ALREADY_CLOSING, ALREADY_SHARED_BRANCH, BRANCH_DELETED,
    BRANCH_HOLDS_A_CLOSURE, BRANCH_HOLDS_NO_CLOSURE, CLEANED_UP, CLEANUP_BUSY, CLEANUP_CANCELLED,
    CLEANUP_CONFIGURATION_CHANGED, CLEANUP_NEEDS_RECOVERY, CLEANUP_POLL_YIELDING, CLOSURE_RECORDED,
    CLOSURE_RECORDED_ON_NEW_BRANCH, CLOSURE_WITHDRAWN, COPY_REMOVED, NO_REMOTE_BRANCH,
    NOTHING_TO_WITHDRAW, OLD_COPY_REMOVED, PULL_REQUEST_STAYS_OPEN, READY_FOR_A_PULL_REQUEST,
    REMOTE_CHANGED, REPUBLISH_TO_SHARE_THE_WITHDRAWAL, SAVES_SINCE_SHARED, SHARING_IS_PENDING,
    THE_REMOTE, already_gone_from, already_in, branch_gone_approve_again, branch_gone_close_again,
    branch_gone_withdraw_again, deleted_on, primary_holds_a_closure, primary_holds_the_closure,
    primary_holds_the_document, primary_or_branch_holds_a_closure, recorded_on, shared_with,
    withdrawn_on,
};
use crate::desktop::services::requests::LifecycleVerb;

/// Continue and Resume wait while the item's lifecycle runs (P22).
pub(crate) const STILL_RUNNING: &str = "Still running\u{2026}";
pub(crate) const ENDING_DONE: &str = "Done";
pub(crate) const ENDING_FAILED: &str = "Failed";
pub(crate) const ENDING_STOPPED: &str = "Stopped at a safe point";
pub(crate) const STATE_DONE: &str = "Done";
pub(crate) const STATE_RUNNING: &str = "Running";
pub(crate) const STATE_NOT_STARTED: &str = "Not started";
pub(crate) const STATE_NOT_DONE: &str = "Not done";
pub(crate) const STATE_FAILED: &str = "Failed";
/// The merge into the primary branch, named `primary` (R-35).
pub(crate) fn merged(primary: &str) -> String {
    format!("Merged into {primary}")
}
/// Nothing reached the primary branch, named `primary`.
pub(crate) fn not_merged(primary: &str) -> String {
    format!("Nothing was merged into {primary}.")
}
pub(crate) const SHARED: &str = "Shared";
pub(crate) const ALREADY_SHARED: &str = "Already shared";
pub(crate) const SHARING_PENDING: &str = "Sharing pending (no remote)";
pub(crate) const TIDIED_UP: &str = "Tidied up";

/// A step of the run, in the library's order (R-8). `RecordClosure` and
/// `ShareBranch` are a pull-request path's own, declared before
/// `MarkClosed`, so that no stage of a pull-request path passes `Merge`
/// and the direct paths' order is unchanged (Ruling 0-1, R-38).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum StepKey {
    Save,
    /// Share with origin, or Keep on this computer; in a pull-request path,
    /// bring in the primary and share.
    ShareContext,
    /// A pull-request path's closure, recorded on the ticket's branch.
    RecordClosure,
    /// A pull-request path's branch, shared with the remote.
    ShareBranch,
    MarkClosed,
    Merge,
    SharePrimary,
    TidyUp,
}

/// The path a lifecycle run takes (design Part F items 3 and 4; LP8): which
/// steps it shows, which stage lights which step, and the words of its
/// stages. `Direct` is the merge into the primary branch, today's, and also
/// every request that is no lifecycle.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum LifecyclePath {
    Direct,
    /// A pull-request repository's close: the closure recorded on the
    /// ticket's branch and the branch shared.
    PullRequestClose,
    /// The same close, through a new branch from the primary.
    NewBranch,
    /// A pull-request repository's promote: the document's branch shared.
    PullRequestPromote,
    /// A withdrawn closure: the closure taken back on the ticket's branch
    /// and the branch shared.
    Withdraw,
    /// A cleanup: the item's branch on the remote deleted and its copy on this
    /// computer removed.
    Cleanup,
}

impl LifecyclePath {
    /// The path of a request of `verb` in a repository whose mode is
    /// `pull_request`: a close or a promote reads by the mode.
    pub(crate) fn of_verb(verb: LifecycleVerb, pull_request: bool) -> Self {
        match verb {
            LifecycleVerb::Close if pull_request => Self::PullRequestClose,
            LifecycleVerb::Promote if pull_request => Self::PullRequestPromote,
            LifecycleVerb::Close | LifecycleVerb::Promote => Self::Direct,
            LifecycleVerb::Withdraw => Self::Withdraw,
            LifecycleVerb::Cleanup => Self::Cleanup,
        }
    }

    /// The path of a branch record's `action`.
    pub(crate) fn of_action(action: PullRequestClosureAction) -> Self {
        match action {
            PullRequestClosureAction::Close => Self::PullRequestClose,
            PullRequestClosureAction::NewBranch => Self::NewBranch,
            PullRequestClosureAction::Withdraw => Self::Withdraw,
        }
    }

    /// The path of a run whose preview the dialog does not hold (LP8, Ruling
    /// 6a-5): the answer's data variant when it names a pull-request path,
    /// else the row's `verb` (a close or a promote by the mode), else the
    /// item's `kind` by the mode `pull_request`; `None` when nothing is
    /// known, so that no steps are shown, only the outcome.
    pub(crate) fn without_preview(
        data: Option<&MutationDataDto>,
        verb: Option<LifecycleVerb>,
        pull_request: Option<bool>,
        kind: ItemDtoKind,
    ) -> Option<Self> {
        match data {
            Some(MutationDataDto::PullRequestClosure(data)) => {
                return Some(Self::of_action(data.action));
            }
            Some(MutationDataDto::PullRequestPromotion(_)) => {
                return Some(Self::PullRequestPromote);
            }
            Some(MutationDataDto::ContextCleanup(_)) => return Some(Self::Cleanup),
            // `Lifecycle` data is not only a direct answer's: a branch
            // record's blocked stop and a resume's refused consent carry it
            // (D5), so it is read by the verb or the mode like no data.
            _ => {}
        }
        let verb = verb.or_else(|| {
            pull_request.map(|_| match kind {
                ItemDtoKind::Ticket => LifecycleVerb::Close,
                ItemDtoKind::Document => LifecycleVerb::Promote,
            })
        })?;
        Some(Self::of_verb(verb, pull_request.unwrap_or(false)))
    }
}

/// Where a step stands.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum StepState {
    NotStarted,
    Running,
    Done,
    /// The run ended short of it.
    NotDone,
    /// The run failed here.
    Failed,
}

impl StepState {
    pub(crate) fn words(self) -> &'static str {
        match self {
            Self::NotStarted => STATE_NOT_STARTED,
            Self::Running => STATE_RUNNING,
            Self::Done => STATE_DONE,
            Self::NotDone => STATE_NOT_DONE,
            Self::Failed => STATE_FAILED,
        }
    }
}

/// How a run ended.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ending {
    Done,
    Failed,
    Stopped,
    /// `busy`: another call of it still holds the item (P22).
    StillRunning,
}

impl Ending {
    pub(crate) fn of(envelope: &Envelope<MutationDataDto>) -> Self {
        // A cleanup that stopped is Stopped whatever its code: the answer
        // names why in its `pending` value (Part F item 7, D8).
        if cleanup_pending(envelope).is_some() {
            return Self::Stopped;
        }
        match (envelope.outcome, envelope.code) {
            (Outcome::Success | Outcome::Noop, _) => Self::Done,
            (_, ResultCode::Cancelled) => Self::Stopped,
            (_, ResultCode::Busy) if Self::reached_main_pending(envelope) => Self::Failed,
            (_, ResultCode::Busy) => Self::StillRunning,
            _ => Self::Failed,
        }
    }

    /// A `busy` answer of a run that already merged into main and left its
    /// sharing with the remote pending (a push refused because another
    /// process holds the repository): nothing else is running it, and
    /// what is pending is Failed (A3, R-7), not a run in flight. A
    /// repository with no remote has no sharing to leave pending, so its
    /// `busy` is still another call holding the item (P22).
    fn reached_main_pending(envelope: &Envelope<MutationDataDto>) -> bool {
        lifecycle_data(envelope).is_some_and(|data| {
            data.integration.is_some()
                && data.publication == Some(LifecyclePublicationState::Pending)
                && data.publication_pending
                    != Some(LifecyclePublicationPendingReason::NoPublicationRemote)
        })
    }

    pub(crate) fn words(self) -> &'static str {
        match self {
            Self::Done => ENDING_DONE,
            Self::Failed => ENDING_FAILED,
            Self::Stopped => ENDING_STOPPED,
            Self::StillRunning => STILL_RUNNING,
        }
    }
}

/// Why a cleanup's answer stopped, from its data.
pub(crate) fn cleanup_pending(
    envelope: &Envelope<MutationDataDto>,
) -> Option<ContextCleanupPending> {
    match &envelope.data {
        Some(MutationDataDto::ContextCleanup(data)) => data.pending,
        _ => None,
    }
}

/// Whether a cleanup's Stopped stage also says the stop's own cause (Ruling
/// 11-1): the library gives `pending` `recovery_required` to every stop but a
/// cancel, a changed configuration, busy and a yielding poll, so those words
/// name no cause, and an answer whose code is another (`transport_unavailable`,
/// `unlock_required`, `push_rejected`, …) carries its own, read as the Failed
/// stage reads it: the message and the code.
pub(crate) fn cleanup_stop_cause(envelope: &Envelope<MutationDataDto>) -> bool {
    cleanup_pending(envelope) == Some(ContextCleanupPending::RecoveryRequired)
        && envelope.code != ResultCode::RecoveryRequired
}

/// A cleanup's data, when the answer is one.
fn cleanup_data(envelope: &Envelope<MutationDataDto>) -> Option<&ContextCleanupMutationDto> {
    match &envelope.data {
        Some(MutationDataDto::ContextCleanup(data)) => Some(data),
        _ => None,
    }
}

/// The lifecycle data of an answer.
pub(crate) fn lifecycle_data(
    envelope: &Envelope<MutationDataDto>,
) -> Option<&LifecycleMutationDto> {
    match &envelope.data {
        Some(MutationDataDto::Lifecycle(data)) => Some(data),
        _ => None,
    }
}

/// What stands in the way, as the answer's data names it: a direct or
/// blocked answer's, or a pull-request close's or promote's own (Ruling 6a-3,
/// F11).
pub(crate) fn answer_blockers(envelope: &Envelope<MutationDataDto>) -> &[LifecycleBlocker] {
    match &envelope.data {
        Some(MutationDataDto::Lifecycle(data)) => &data.blockers,
        Some(MutationDataDto::PullRequestClosure(data)) => &data.blockers,
        Some(MutationDataDto::PullRequestPromotion(data)) => &data.blockers,
        _ => &[],
    }
}

/// How far an ended run got, from its answer and the last stage seen.
pub(crate) struct Reach {
    /// What a branch record's answer reports (a pull-request path), none for
    /// any other answer.
    branch: Option<BranchReach>,
    /// Main holds the item: its data says how, or its effects report a
    /// merge with a tidy-up asked for, which only follows one into main
    /// (before it, an integration is the context's own).
    pub integrated: bool,
    pub recorded: bool,
    pub shared: bool,
    pub tidied: bool,
    reached: Option<StepKey>,
    /// The step the answer's blockers stand in the way of (review M-1).
    blocked_at: Option<StepKey>,
}

/// What a pull-request path's answer says it did (Table F3's marks): the
/// branch's own, never the primary's.
#[derive(Clone, Copy)]
struct BranchReach {
    /// A promote's one step is its sharing alone.
    promote: bool,
    /// A withdraw's commit takes a closure back: it is no closure recorded
    /// (Table F3).
    withdraw: bool,
    /// The record wrote or kept a closure, or shared the branch.
    started: bool,
    /// The closure is recorded, or the branch already held it.
    recorded: bool,
    /// The branch is published, or the remote held it.
    shared: bool,
}

impl BranchReach {
    fn of(data: Option<&MutationDataDto>) -> Option<Self> {
        match data? {
            MutationDataDto::PullRequestClosure(data) => {
                let shared = data.publication.is_some();
                Some(Self {
                    promote: false,
                    withdraw: data.action == PullRequestClosureAction::Withdraw,
                    started: data.closure.recording != PullRequestClosureRecording::Nothing
                        || shared,
                    recorded: matches!(
                        data.closure.recording,
                        PullRequestClosureRecording::Recorded
                            | PullRequestClosureRecording::Existing
                    ),
                    shared,
                })
            }
            MutationDataDto::PullRequestPromotion(data) => {
                let shared = data.publication.is_some();
                Some(Self {
                    promote: true,
                    withdraw: false,
                    started: shared,
                    recorded: false,
                    shared,
                })
            }
            _ => None,
        }
    }
}

impl Reach {
    /// How far the run of `path` got: its answer `envelope`'s, and the last
    /// stage this dialog saw (`reached`). A cleanup's answer, or any answer of
    /// a run on the cleanup's path, is the cleanup's whatever its data
    /// (Table F3).
    pub(crate) fn of(
        envelope: &Envelope<MutationDataDto>,
        reached: Option<StepKey>,
        path: LifecyclePath,
    ) -> Self {
        let data = lifecycle_data(envelope);
        let effects = &envelope.effects;
        let branch = BranchReach::of(envelope.data.as_ref());
        let cleans = path == LifecyclePath::Cleanup || cleanup_data(envelope).is_some();
        let cleanup = cleanup_data(envelope);
        // A branch record's or a cleanup's answer says what it did: the lit
        // step alone never reads as a merge or a sharing of the primary,
        // even if a run in a repository not yet listed lit it through the
        // direct map (Ruling 0-1, Ruling 7-3; Table F3's cleanup row, whose
        // lit TidyUp is above Merge and SharePrimary).
        let past = |key: StepKey| {
            branch.is_none() && !cleans && reached.is_some_and(|reached| reached > key)
        };
        let integrated = data.is_some_and(|data| data.integration.is_some())
            || (!cleans
                && effects.integration == IntegrationEffect::Complete
                && effects.cleanup != CleanupEffect::NotRequested)
            || past(StepKey::Merge);
        let shared = data.is_some_and(|data| {
            matches!(
                data.publication,
                Some(
                    LifecyclePublicationState::Published
                        | LifecyclePublicationState::AlreadyCurrent
                )
            )
        }) || (integrated
            && effects.cleanup != CleanupEffect::NotRequested
            && matches!(
                effects.publication,
                PublicationEffect::Published | PublicationEffect::Current
            ))
            || past(StepKey::SharePrimary);
        Self {
            branch,
            integrated,
            recorded: data.is_some_and(|data| data.recording.is_some())
                || (effects.checkpoint == manyhands::results::CheckpointEffect::Committed
                    && !branch.is_some_and(|branch| branch.withdraw)
                    && !cleans)
                || integrated
                || past(StepKey::MarkClosed),
            shared,
            // A cleanup's one step is done when it went past the remote's
            // branch and nothing is pending (Table F3).
            tidied: match cleanup {
                Some(data) => data.remote_branch.is_some() && data.pending.is_none(),
                None if cleans => false,
                None => {
                    data.is_some_and(|data| data.cleanup == Some(LifecycleCleanupState::Complete))
                        || effects.cleanup == CleanupEffect::Complete
                }
            },
            reached,
            blocked_at: data.and_then(|data| blocked_step(&data.blockers)),
        }
    }

    fn done(&self, key: StepKey, local: bool) -> bool {
        match key {
            StepKey::Save => true,
            // A promote's one step is its sharing, whatever else committed.
            StepKey::ShareContext if self.branch.is_some_and(|branch| branch.promote) => {
                self.branch.is_some_and(|branch| branch.shared)
            }
            StepKey::ShareContext => {
                self.recorded
                    || self.integrated
                    || self.branch.is_some_and(|branch| branch.started)
                    || self.passed(StepKey::ShareContext)
            }
            StepKey::RecordClosure => {
                self.branch.is_some_and(|branch| branch.recorded)
                    || self.passed(StepKey::RecordClosure)
            }
            StepKey::ShareBranch => self.branch.is_some_and(|branch| branch.shared),
            StepKey::MarkClosed => self.recorded,
            StepKey::Merge => self.integrated,
            // Local-only, main waits for a remote: nothing to do now.
            StepKey::SharePrimary => self.shared || (local && self.integrated),
            StepKey::TidyUp => self.tidied,
        }
    }

    /// Whether the last stage seen lit a step after `key`.
    fn passed(&self, key: StepKey) -> bool {
        self.reached.is_some_and(|reached| reached > key)
    }

    /// Each step's state once the run ended as `ending`.
    pub(crate) fn states(&self, keys: &[StepKey], ending: Ending, local: bool) -> Vec<StepState> {
        // Where the blockers stand in the way, that step failed; with none,
        // the first step not done.
        let at = self.blocked_at.filter(|at| keys.contains(at));
        let mut failed = false;
        keys.iter()
            .map(|key| {
                if self.done(*key, local) || ending == Ending::Done {
                    StepState::Done
                } else if !failed && ending == Ending::Failed && at.is_none_or(|at| at == *key) {
                    failed = true;
                    StepState::Failed
                } else {
                    StepState::NotDone
                }
            })
            .collect()
    }
}

/// The step a stop's blockers stand in the way of (review M-1): a dirty
/// main or a refused merge, the merge; a conflict on the item's own copy,
/// its sharing. The earliest, when they name more than one; `None` when
/// none of them names a step.
fn blocked_step(blockers: &[LifecycleBlocker]) -> Option<StepKey> {
    blockers
        .iter()
        .filter_map(|blocker| match blocker {
            LifecycleBlocker::PrimaryDirty | LifecycleBlocker::IntegrationConflict => {
                Some(StepKey::Merge)
            }
            LifecycleBlocker::ContextConflicted | LifecycleBlocker::ConflictPending => {
                Some(StepKey::ShareContext)
            }
            _ => None,
        })
        .min()
}

/// What a pull-request path's words name: the primary branch, the
/// publication remote and the ticket's or document's branch, where each is
/// known. `remote` is `None` where the workspace knows none: the words then
/// say "the remote".
pub(crate) struct BranchNames<'a> {
    pub primary: &'a str,
    pub remote: Option<&'a str>,
    pub branch: Option<&'a str>,
}

/// What the dialog and Activity say of a pull-request close's, a new
/// branch's, a withdraw's, a promote's or a cleanup's answer (Part F item 7,
/// Table F7). Nothing in it names a merge into the primary branch or a
/// sharing of it (Ruling 0-1).
#[derive(Default)]
pub(crate) struct BranchOutcome {
    /// The dialog's title once the run is done or failed, where the answer
    /// has one of its own; `None`: the path's Failed title.
    pub header: Option<String>,
    pub lines: Vec<String>,
    /// Where to open the pull request, where the answer gives a link.
    pub link: Option<PullRequestDto>,
    /// The answer has a way on of its own, which the library's route names
    /// (or no way on at all): nothing of it "is not kept", whatever its
    /// commit, and Prepare again is offered only where the route names it
    /// (decisions 9 and 10, Ruling 6a-3).
    pub own_way_on: bool,
}

/// Whether the answer's commit was written: its data names one, or its
/// effects say it was committed. Such an answer never says that nothing of
/// it is kept (Ruling 6a-3).
pub(crate) fn branch_written(envelope: &Envelope<MutationDataDto>) -> bool {
    let named = match &envelope.data {
        Some(MutationDataDto::PullRequestClosure(data)) => data.checkpoint_oid.is_some(),
        _ => false,
    };
    named || envelope.effects.checkpoint == manyhands::results::CheckpointEffect::Committed
}

/// The outcome of `envelope` on `path`, a pull-request close, new branch,
/// withdraw or promote, or a cleanup; `None` on the direct path, which says
/// what it says today.
pub(crate) fn branch_outcome(
    envelope: &Envelope<MutationDataDto>,
    path: LifecyclePath,
    names: &BranchNames,
) -> Option<BranchOutcome> {
    let remote = names.remote.unwrap_or(THE_REMOTE);
    let mut outcome = BranchOutcome::default();
    let code = envelope.code;
    // A close's answer says which record it was: the row's verb alone cannot
    // tell a close from a new branch.
    let path = match (&envelope.data, path) {
        (
            Some(MutationDataDto::PullRequestClosure(data)),
            LifecyclePath::PullRequestClose | LifecyclePath::NewBranch,
        ) => LifecyclePath::of_action(data.action),
        _ => path,
    };
    match path {
        LifecyclePath::PullRequestClose | LifecyclePath::NewBranch => {
            let new_branch = path == LifecyclePath::NewBranch;
            let data = match &envelope.data {
                Some(MutationDataDto::PullRequestClosure(data)) => Some(data),
                _ => None,
            };
            let shared = data.is_some_and(|data| data.publication.is_some());
            match code {
                ResultCode::Ok if new_branch => {
                    outcome.header = Some(CLOSURE_RECORDED_ON_NEW_BRANCH.to_owned());
                    if data.is_some_and(|data| data.retired_context.is_some()) {
                        outcome.lines.push(OLD_COPY_REMOVED.to_owned());
                    }
                    if !shared {
                        outcome.lines.push(SHARING_IS_PENDING.to_owned());
                    }
                    outcome.link = data.and_then(|data| data.pull_request.clone());
                }
                ResultCode::Ok => {
                    outcome.header = Some(CLOSURE_RECORDED.to_owned());
                    outcome.lines.extend(names.branch.map(recorded_on));
                    outcome.lines.push(if shared {
                        shared_with(remote)
                    } else {
                        SHARING_IS_PENDING.to_owned()
                    });
                    outcome.link = data.and_then(|data| data.pull_request.clone());
                }
                ResultCode::AlreadyClosing => {
                    outcome.header = Some(ALREADY_CLOSING.to_owned());
                    outcome.lines.push(BRANCH_HOLDS_A_CLOSURE.to_owned());
                    outcome.link = data.and_then(|data| data.pull_request.clone());
                }
                ResultCode::TicketClosed => {
                    outcome.header = Some(ALREADY_CLOSED.to_owned());
                    outcome.lines.push(primary_holds_a_closure(names.primary));
                    outcome.own_way_on = true;
                }
                ResultCode::RemoteBranchDeleted => {
                    outcome.header = Some(BRANCH_DELETED.to_owned());
                    outcome.lines.push(branch_gone_close_again(remote));
                    outcome.own_way_on = true;
                }
                // The publication remote changed after the commit was
                // written (decision 10); with no data, a stop of the
                // context child (C-7).
                ResultCode::RecoveryRequired if data.is_some() => {
                    if data.is_some_and(|data| data.checkpoint_oid.is_some()) {
                        outcome.lines.extend(names.branch.map(recorded_on));
                    }
                    outcome.lines.push(REMOTE_CHANGED.to_owned());
                    outcome.own_way_on = true;
                }
                // A no-data `recovery_required` is a stop of today's kind
                // unless its commit was written (`branch_written`) or the
                // dialog's held preview makes it an unresolved history
                // (Ruling 8-1a): the dialog reads those.
                ResultCode::DiscoveryPending => outcome.own_way_on = true,
                _ => {}
            }
        }
        LifecyclePath::PullRequestPromote => {
            let data = match &envelope.data {
                Some(MutationDataDto::PullRequestPromotion(data)) => Some(data),
                _ => None,
            };
            let publication = data.and_then(|data| data.publication);
            match code {
                ResultCode::Ok => {
                    outcome.header = Some(READY_FOR_A_PULL_REQUEST.to_owned());
                    match publication {
                        Some(PullRequestPromotionPublication::Published) => {
                            outcome.lines.push(shared_with(remote));
                        }
                        Some(PullRequestPromotionPublication::Current) => {
                            outcome.lines.push(ALREADY_SHARED_BRANCH.to_owned());
                        }
                        None => {}
                    }
                    outcome.link = data.and_then(|data| data.pull_request.clone());
                }
                ResultCode::AlreadyApplied if data.is_none_or(|data| data.primary_holds) => {
                    outcome.header = Some(already_in(names.primary));
                    outcome
                        .lines
                        .push(primary_holds_the_document(names.primary));
                }
                ResultCode::AlreadyApplied => {
                    outcome.header = Some(ALREADY_APPROVED.to_owned());
                    if publication == Some(PullRequestPromotionPublication::Published) {
                        outcome.lines.push(SAVES_SINCE_SHARED.to_owned());
                    }
                    outcome.link = data.and_then(|data| data.pull_request.clone());
                }
                ResultCode::RemoteBranchDeleted => {
                    outcome.header = Some(BRANCH_DELETED.to_owned());
                    outcome.lines.push(branch_gone_approve_again(remote));
                    outcome.own_way_on = true;
                }
                // Its history stop carries data (F7-31); a no-data stop is
                // today's (Ruling 8-1a).
                ResultCode::RecoveryRequired
                    if matches!(
                        envelope.data,
                        Some(MutationDataDto::PullRequestPromotion(_))
                    ) =>
                {
                    outcome.own_way_on = true;
                }
                ResultCode::DiscoveryPending => outcome.own_way_on = true,
                _ => {}
            }
        }
        LifecyclePath::Withdraw => {
            let data = match &envelope.data {
                Some(MutationDataDto::PullRequestClosure(data)) => Some(data),
                _ => None,
            };
            match code {
                // No link: a closing ticket's pull request is on the forge
                // already, and the answer's link is the earlier close's
                // (F7-36).
                ResultCode::Ok => {
                    outcome.header = Some(CLOSURE_WITHDRAWN.to_owned());
                    outcome.lines.push(PULL_REQUEST_STAYS_OPEN.to_owned());
                }
                ResultCode::AlreadyApplied => {
                    outcome.header = Some(NOTHING_TO_WITHDRAW.to_owned());
                    outcome.lines.push(BRANCH_HOLDS_NO_CLOSURE.to_owned());
                }
                // Four sources reach here (F7-37): the data tells one apart
                // by its `already_closed` blockers, and cannot tell the
                // others (Ruling 6a-8).
                ResultCode::TicketClosed => {
                    outcome.header = Some(ALREADY_CLOSED.to_owned());
                    outcome
                        .lines
                        .push(if data.is_some_and(|data| !data.blockers.is_empty()) {
                            primary_holds_the_closure(names.primary)
                        } else {
                            primary_or_branch_holds_a_closure(names.primary)
                        });
                    outcome.own_way_on = true;
                }
                // The library routes Republish…, and a new prepare only when
                // nothing was written (F7-38).
                ResultCode::RemoteBranchDeleted => {
                    outcome.header = Some(BRANCH_DELETED.to_owned());
                    outcome.lines.push(if branch_written(envelope) {
                        REPUBLISH_TO_SHARE_THE_WITHDRAWAL.to_owned()
                    } else {
                        branch_gone_withdraw_again(remote)
                    });
                    outcome.own_way_on = true;
                }
                // The publication remote changed after the commit was written
                // (decision 10, F7-39); with no data, a stop of the context
                // child (F7-39a).
                ResultCode::RecoveryRequired if data.is_some() => {
                    if data.is_some_and(|data| data.checkpoint_oid.is_some()) {
                        outcome.lines.extend(names.branch.map(withdrawn_on));
                    }
                    outcome.lines.push(REMOTE_CHANGED.to_owned());
                    outcome.own_way_on = true;
                }
                ResultCode::DiscoveryPending => outcome.own_way_on = true,
                _ => {}
            }
        }
        LifecyclePath::Cleanup => cleanup_outcome(envelope, remote, names.branch, &mut outcome),
        LifecyclePath::Direct => return None,
    }
    Some(outcome)
}

/// What a cleanup's answer says (Part F item 7, F7-42 to F7-51): a finished
/// one, what became of the branch on the remote and that the copy was
/// removed; one that stopped, why, from its `pending` value. Every other
/// answer has a way on of its own, Retry or the credential and host offers,
/// and never says that nothing of it is kept (decision 9); a refused consent
/// (`external_change`) is the exception, which offers Prepare again.
fn cleanup_outcome(
    envelope: &Envelope<MutationDataDto>,
    remote: &str,
    branch: Option<&str>,
    outcome: &mut BranchOutcome,
) {
    match (envelope.code, cleanup_data(envelope)) {
        (ResultCode::Ok, Some(data)) if data.pending.is_none() => {
            outcome.header = Some(CLEANED_UP.to_owned());
            outcome.lines.push(match data.remote_branch {
                Some(ContextCleanupRemoteBranch::Deleted) => deleted_on(branch, remote),
                Some(ContextCleanupRemoteBranch::Absent) => already_gone_from(branch, remote),
                Some(ContextCleanupRemoteBranch::Unneeded) | None => NO_REMOTE_BRANCH.to_owned(),
            });
            outcome.lines.push(COPY_REMOVED.to_owned());
        }
        (_, Some(data)) if data.pending.is_some() => {
            outcome
                .lines
                .extend(data.pending.map(cleanup_pending_words));
            outcome.own_way_on = true;
        }
        (ResultCode::ExternalChange, _) => {}
        _ => outcome.own_way_on = true,
    }
}

/// Why a cleanup stopped, in words (Part F item 7).
pub(crate) fn cleanup_pending_words(pending: ContextCleanupPending) -> String {
    match pending {
        ContextCleanupPending::Cancelled => CLEANUP_CANCELLED,
        ContextCleanupPending::RecoveryRequired => CLEANUP_NEEDS_RECOVERY,
        ContextCleanupPending::ConfigurationChanged => CLEANUP_CONFIGURATION_CHANGED,
        ContextCleanupPending::Busy => CLEANUP_BUSY,
        ContextCleanupPending::PollYielding => CLEANUP_POLL_YIELDING,
    }
    .to_owned()
}

/// The branch an answer's words name where the answer's own scope names it:
/// a pull-request path's does; a cleanup's scope names the primary branch it
/// is placed on, not the item's.
pub(crate) fn scope_branch(envelope: &Envelope<MutationDataDto>, cleanup: bool) -> Option<&str> {
    envelope
        .scope
        .branch
        .as_deref()
        .filter(|_| !cleanup && cleanup_data(envelope).is_none())
}

/// The outcome lines (A3): the merge, the sharing and the tidy-up, each
/// apart; before main, that nothing was merged. A pull-request close, new
/// branch or promote says what its branch did instead, and never names a
/// merge into the primary branch (`branch_outcome`).
pub(crate) fn outcome_lines(
    envelope: &Envelope<MutationDataDto>,
    reach: &Reach,
    path: LifecyclePath,
    names: &BranchNames,
) -> Vec<String> {
    if let Some(outcome) = branch_outcome(envelope, path, names) {
        return outcome.lines;
    }
    let primary = names.primary;
    if !reach.integrated {
        return vec![not_merged(primary)];
    }
    let data = lifecycle_data(envelope);
    let effects: &Effects = &envelope.effects;
    let mut lines = vec![match data.and_then(|data| data.integration) {
        Some(LifecycleIntegrationKind::AlreadyContained) => format!("Already in {primary}"),
        _ => merged(primary),
    }];
    let publication = match data.and_then(|data| data.publication) {
        Some(LifecyclePublicationState::Published) => Some(SHARED.to_owned()),
        Some(LifecyclePublicationState::AlreadyCurrent) => Some(ALREADY_SHARED.to_owned()),
        Some(LifecyclePublicationState::Pending) => {
            match data.and_then(|data| data.publication_pending) {
                Some(LifecyclePublicationPendingReason::NoPublicationRemote) => {
                    Some(SHARING_PENDING.to_owned())
                }
                reason => Some(format!(
                    "Not shared: {}",
                    publication_reason(reason, primary)
                )),
            }
        }
        None => match effects.publication {
            PublicationEffect::Published => Some(SHARED.to_owned()),
            PublicationEffect::Current => Some(ALREADY_SHARED.to_owned()),
            PublicationEffect::NotRequested | PublicationEffect::Pending => None,
        },
    };
    lines.extend(publication);
    let cleanup = match data.and_then(|data| data.cleanup) {
        Some(LifecycleCleanupState::Complete) => Some(TIDIED_UP.to_owned()),
        Some(LifecycleCleanupState::Pending) => Some(format!(
            "Not tidied up yet: {}",
            cleanup_reason(data.and_then(|data| data.cleanup_pending), primary)
        )),
        None => match effects.cleanup {
            CleanupEffect::Complete => Some(TIDIED_UP.to_owned()),
            CleanupEffect::Pending => Some("Not tidied up yet.".to_owned()),
            CleanupEffect::NotRequested => None,
        },
    };
    lines.extend(cleanup);
    lines
}

/// Why sharing is pending, in words; `primary` names the primary branch.
fn publication_reason(reason: Option<LifecyclePublicationPendingReason>, primary: &str) -> String {
    use LifecyclePublicationPendingReason as R;
    let words = match reason {
        Some(R::NoPublicationRemote) => "this repository has no remote",
        Some(R::Conflict) => return format!("{primary} on the remote has changes that conflict"),
        Some(R::Rejected) => "the remote refused it",
        Some(R::Transport) => "the remote could not be reached",
        Some(R::Identity) => "your name and email are not set",
        Some(R::Busy) => "another operation holds the repository",
        Some(R::Yielding) => "a check for others' changes is running",
        Some(R::RecoveryRequired) => "the repository needs attention",
        Some(R::Cancelled) => "it was stopped",
        None => "it did not finish",
    };
    words.to_owned()
}

/// Why tidying up is pending, in words; `primary` names the primary branch.
pub(crate) fn cleanup_reason(
    reason: Option<LifecycleCleanupPendingReason>,
    primary: &str,
) -> String {
    use LifecycleCleanupPendingReason as R;
    let words = match reason {
        Some(R::AwaitingPublication) => return format!("{primary} is not shared yet"),
        Some(R::ContextChanged) => "the working copy changed",
        Some(R::IgnoredFiles) => "the working copy holds ignored files",
        Some(R::RemoteContextChanged) => "the shared branch changed",
        Some(R::RemoteDeletionTransport) => "the remote could not be reached",
        Some(R::RemoteDeletionRejected) => "the remote refused to delete the shared branch",
        Some(R::RemoteDeletionConfiguration) => "the remote is not set up to delete it",
        Some(R::RemoteDeletionKey) => "no key could be used",
        Some(R::RemoteDeletionUnlock) => "the key must be unlocked",
        Some(R::RemoteDeletionHost) => "the host must be approved",
        Some(R::RecoveryRequired) => "the repository needs attention",
        Some(R::Cancelled) => "it was stopped",
        None => "it did not finish",
    };
    words.to_owned()
}
