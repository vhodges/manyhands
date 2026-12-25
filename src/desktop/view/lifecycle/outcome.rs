//! What the lifecycle dialog says once a run is sent (D5 design, A2
//! Running; A3 Outcomes): each step's state, lit from L3's stages while it
//! runs and from the answer once it ends; how it ended; the outcome lines,
//! which report the merge, the sharing and the tidy-up apart; and the way
//! out in words where it has no button yet. The dialog's drawing and its
//! buttons are `lifecycle/running.rs`.
//!
//! - **Running.** A stage lights its step (L3): `connecting`, `fetching`,
//!   `updating_local` and `pushing` Share with origin; `recording` Mark as
//!   closed; `integrating` Merge into main; `publishing` Share main;
//!   `cleaning_up` Tidy up. The steps before it are done. Save is done
//!   before the run starts. `integrating` comes only when a merge runs
//!   (R-14), so an already-contained merge is done once a later stage comes.
//!   A pull-request path lights its own steps (`stage_step` by path): the
//!   primary is never merged into or shared, so no stage of it passes
//!   `Merge`.
//! - **Ending.** Success or no change is Done: a local-only run whose
//!   tidy-up completed among them (R-7). `cancelled` is Stopped, `busy` still
//!   running (P22) unless main was already reached with sharing or the
//!   tidy-up pending (Failed), and any other answer Failed: a remote publication or
//!   tidy-up left pending among them.
//! - **Steps at the end.** What the answer reports done is done, and so is
//!   every step before the last stage this dialog saw. The first step not
//!   done failed, or for a stop is not done; the rest are not done.
//!
//! Nothing here holds a title, body or path: only step titles, which may
//! name a remote or the main branch, and fixed words.

use manyhands::{
    repository::{
        ItemDtoKind, LifecycleMutationDto, LifecyclePublicationPendingReason, LifecycleWayOut,
        ProgressStage,
    },
    results::ResultCode,
};

use super::{
    COULDNT_CLOSE, close_title,
    confirm::{
        KEEP_LOCAL, MARK_CLOSED, SAVE_STEP, SHARE_WITH_THE_REMOTE, Step, TIDY_UP, cleanup_steps,
        pull_request_steps,
    },
};
// The outcome types, words and lines live in the model so Activity's rows
// can read them without a view module (R-41); each keeps its old path.
#[cfg(all(test, feature = "desktop-test-support"))]
pub(crate) use crate::desktop::model::activity::lifecycle_lines::{
    ENDING_DONE, ENDING_FAILED, ENDING_STOPPED, SHARED, SHARING_PENDING, STATE_DONE, STATE_FAILED,
    STATE_NOT_DONE, STATE_NOT_STARTED, STATE_RUNNING, TIDIED_UP, merged, not_merged,
};
pub(crate) use crate::desktop::model::activity::lifecycle_lines::{
    Ending, LifecyclePath, Reach, StepKey, StepState, cleanup_reason, lifecycle_data, outcome_lines,
};
use crate::desktop::{
    model::{
        activity::copy::{
            CLEANING_UP_TITLE, COULDNT_CLEAN_UP, COULDNT_FINISH_APPROVING, COULDNT_WITHDRAW,
            RECORDING_THE_CLOSURE, SHARING, WITHDRAWING, approve_for_pull_request_title,
            clean_up_title, withdraw_title,
        },
        publication::{HOST_CODES, KEY_CODES},
    },
    services::requests::Intent,
};

// The model owns these words (R-41); the dialog keeps its old paths.
pub(crate) use crate::desktop::model::activity::copy::{
    CHECK_HOST, OPEN_SHARING_AND_KEYS, STOP, STOPPING, UNLOCK, share_main,
};
/// A stop at a safe point answered `cancelled` (MH-COLLAB-006).
pub(crate) const CANCELLATION_FINISHED: &str =
    "The cancellation finished: nothing after the completed steps ran.";
/// Stop was pressed, and the run finished first.
pub(crate) const FINISHED_BEFORE_STOP: &str = "It finished before it could stop.";
/// P18: the run stopped with no parent record, and the library deleted its
/// request: a new prepare is what follows.
pub(crate) const NO_RECORD: &str = "This run stopped before it changed anything, and nothing of it is kept. Prepare again to see what it would do now.";
/// The run was taken off the queue before it ran.
pub(crate) const REMOVED: &str = "Cancelled before it ran. Nothing was changed.";
/// The run's entry was dismissed from the operation area, and its answer
/// with it.
pub(crate) const DISMISSED: &str = "This run was dismissed from Activity.";
pub(crate) const OPEN_REPOSITORY_DETAILS: &str = "Open repository details\u{2026}";

/// A pull-request path's titles (Part F item 5, R-18, R-19): what Ask, Running
/// and Failed read; Done reads the answer's own header, and Stopped and
/// Waiting keep today's words.
pub(crate) struct Titles {
    pub ask: String,
    pub running: &'static str,
    pub failed: &'static str,
}

/// The titles of `path` for the item `short` names; `None` for the direct
/// path, whose titles stay Wave 04 Cycle 05b's.
pub(crate) fn titles(path: LifecyclePath, short: &str) -> Option<Titles> {
    match path {
        LifecyclePath::PullRequestClose | LifecyclePath::NewBranch => Some(Titles {
            ask: close_title(short),
            running: RECORDING_THE_CLOSURE,
            failed: COULDNT_CLOSE,
        }),
        LifecyclePath::PullRequestPromote => Some(Titles {
            ask: approve_for_pull_request_title(short),
            running: SHARING,
            failed: COULDNT_FINISH_APPROVING,
        }),
        LifecyclePath::Withdraw => Some(Titles {
            ask: withdraw_title(short),
            running: WITHDRAWING,
            failed: COULDNT_WITHDRAW,
        }),
        LifecyclePath::Cleanup => Some(Titles {
            ask: clean_up_title(short),
            running: CLEANING_UP_TITLE,
            failed: COULDNT_CLEAN_UP,
        }),
        LifecyclePath::Direct => None,
    }
}

/// The step a stage lights (L3) on `path`; `None` for a stage before the
/// steps, one no lifecycle reports, or one the path never reports. A direct
/// path's mapping is today's; a pull-request path's maps `recording` to
/// `RecordClosure` (where the path has it) and `publishing` to
/// `ShareBranch`, and never passes `Merge` (Ruling 0-1, R-17, R-38):
///
/// - a pull-request close: `connecting` to `pushing` bring in the primary
///   and share, `recording` records, `publishing` shares the branch;
/// - a new branch: no context child, so `recording` and `publishing` only;
/// - a withdraw: `recording`, which only a rerun, retry, resend or resume
///   reports, lights its second step as `publishing` does (Ruling 6a-4);
/// - a pull-request promote reports `connecting` to `pushing` only
///   (decision 12);
/// - a cleanup's `cleaning_up` is its one step.
pub(crate) fn stage_step(path: LifecyclePath, stage: ProgressStage) -> Option<StepKey> {
    use ProgressStage::{
        Accepted, CleaningUp, Connecting, Fetching, Indexing, Integrating, Observing, Publishing,
        Pushing, Recording, Stopping, UpdatingLocal, Verifying, Writing,
    };
    let context = matches!(stage, Connecting | Fetching | UpdatingLocal | Pushing);
    match (path, stage) {
        (LifecyclePath::Direct, _) => match stage {
            Connecting | Fetching | UpdatingLocal | Pushing => Some(StepKey::ShareContext),
            Recording => Some(StepKey::MarkClosed),
            Integrating => Some(StepKey::Merge),
            Publishing => Some(StepKey::SharePrimary),
            CleaningUp => Some(StepKey::TidyUp),
            Accepted | Observing | Writing | Verifying | Indexing | Stopping => None,
        },
        (LifecyclePath::PullRequestClose, Recording) => Some(StepKey::RecordClosure),
        (LifecyclePath::NewBranch, Recording) => Some(StepKey::RecordClosure),
        (LifecyclePath::Withdraw, Recording) => Some(StepKey::ShareBranch),
        (
            LifecyclePath::PullRequestClose | LifecyclePath::NewBranch | LifecyclePath::Withdraw,
            Publishing,
        ) => Some(StepKey::ShareBranch),
        (
            LifecyclePath::PullRequestClose
            | LifecyclePath::PullRequestPromote
            | LifecyclePath::Withdraw,
            _,
        ) if context => Some(StepKey::ShareContext),
        (LifecyclePath::Cleanup, CleaningUp) => Some(StepKey::TidyUp),
        _ => None,
    }
}

/// The step lit once the run reports `stage` on `path`, after `reached`
/// was lit: the furthest of the two, so what is lit never goes back. `stage`
/// is `None` where the run reports none or no path is known.
pub(crate) fn lit(
    reached: Option<StepKey>,
    stage: Option<(LifecyclePath, ProgressStage)>,
) -> Option<StepKey> {
    reached.max(stage.and_then(|(path, stage)| stage_step(path, stage)))
}

/// The steps of a run whose preview this dialog does not hold (opened
/// again from the operation area, or a Continue or Resume): by the `path` its
/// verb, answer and the repository's mode name (LP8), naming the main branch
/// `primary` and the publication remote the workspace knows (`remote`:
/// `None` when it knows none, `Some(None)` when the repository has none). A
/// direct path's are by the item's kind, local-only when it has no remote, or
/// the answer says main waits for one (review M-5); a pull-request path's
/// are `pull_request_steps`, and a cleanup's its one step, which names no
/// branch here (the preview names it).
pub(crate) fn steps_by_kind(
    path: LifecyclePath,
    kind: ItemDtoKind,
    answer: Option<&LifecycleMutationDto>,
    primary: &str,
    remote: Option<Option<&str>>,
) -> Vec<Step> {
    if path == LifecyclePath::Cleanup {
        return cleanup_steps(None, remote);
    }
    if path != LifecyclePath::Direct {
        return pull_request_steps(path, primary, remote.flatten());
    }
    let local = remote == Some(None)
        || answer.is_some_and(|data| {
            data.publication_pending == Some(LifecyclePublicationPendingReason::NoPublicationRemote)
        });
    let named = remote.flatten();
    let mut steps = vec![Step::new(StepKey::Save, SAVE_STEP, "")];
    steps.push(match (local, named) {
        (true, _) => Step::new(StepKey::ShareContext, KEEP_LOCAL, ""),
        (false, Some(remote)) => {
            Step::new(StepKey::ShareContext, format!("Share with {remote}"), "")
        }
        (false, None) => Step::new(StepKey::ShareContext, SHARE_WITH_THE_REMOTE, ""),
    });
    if kind == ItemDtoKind::Ticket {
        steps.push(Step::new(StepKey::MarkClosed, MARK_CLOSED, ""));
    }
    steps.push(Step::new(
        StepKey::Merge,
        format!("Merge into {primary}"),
        "",
    ));
    if !local {
        let title = match named {
            Some(remote) => format!("Share {primary} with {remote}"),
            None => share_main(primary),
        };
        steps.push(Step::new(StepKey::SharePrimary, title, ""));
    }
    steps.push(Step::new(StepKey::TidyUp, TIDY_UP, ""));
    steps
}

/// The states while it runs: Save done, the steps before the last stage
/// seen (`reached`) done, its step running, the rest not started.
pub(crate) fn running_states(keys: &[StepKey], reached: Option<StepKey>) -> Vec<StepState> {
    keys.iter()
        .map(|key| match reached {
            _ if *key == StepKey::Save => StepState::Done,
            Some(reached) if *key < reached => StepState::Done,
            Some(reached) if *key == reached => StepState::Running,
            _ => StepState::NotStarted,
        })
        .collect()
}

/// A way out of an execute result in words, for one with no button here;
/// `None` for one the dialog offers as a button (Retry, Resume, Continue,
/// Share main). Repair locally… and Review changes… are buttons beside
/// their words (`repair.rs`), and so are Republish… and Stop and
/// republish… (`republish.rs`).
pub(crate) fn guidance(
    way_out: &LifecycleWayOut,
    item: &'static str,
    primary: &str,
) -> Option<String> {
    Some(match way_out {
        LifecycleWayOut::RepairLocally { .. } => {
            format!("Bring {primary} into this {item}'s working copy, then retry.")
        }
        LifecycleWayOut::ResolveChildConflict { .. } => {
            format!("This {item}'s shared copy has a conflict to resolve first, then retry.")
        }
        LifecycleWayOut::Republish { .. } => {
            format!("This {item}'s shared copy was deleted: share it again, then retry.")
        }
        LifecycleWayOut::CancelThenSendAgain { .. } => {
            format!("Stop this run first, then share this {item} again.")
        }
        LifecycleWayOut::RepairOutside => {
            format!("Fix the conflict with {primary} outside Manyhands, then retry.")
        }
        LifecycleWayOut::PollOnce
        | LifecycleWayOut::ResolveHistory
        | LifecycleWayOut::SaveItem { .. }
        | LifecycleWayOut::Inspect => {
            return super::prepare::guidance(way_out, item, primary);
        }
        LifecycleWayOut::SendAgain
        | LifecycleWayOut::PrepareAgain
        | LifecycleWayOut::RetryRequest { .. }
        | LifecycleWayOut::ResumeOperation { .. }
        | LifecycleWayOut::SyncItem { .. }
        | LifecycleWayOut::SharePrimary => return None,
    })
}

/// A credential stop, with D4's recovery (A3).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Credential {
    /// Unlock… and Open Sharing & keys.
    Locked,
    /// Open Sharing & keys, then Retry.
    Key,
    /// Check host, then Retry.
    Host,
}

impl Credential {
    pub(crate) fn of(code: ResultCode) -> Option<Self> {
        // D4's routing of a share's credential codes (`publication.rs`).
        match code {
            ResultCode::UnlockRequired | ResultCode::UnlockFailed => Some(Self::Locked),
            code if KEY_CODES.contains(&code) => Some(Self::Key),
            code if HOST_CODES.contains(&code) => Some(Self::Host),
            _ => None,
        }
    }
}

/// The item's ID a lifecycle request names, for its entry.
pub(crate) fn item_of(intent: &Intent) -> Option<String> {
    intent
        .lifecycle_item()
        .map(|(_, _, id)| super::short_id(&id.to_string()))
}
