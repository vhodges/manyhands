//! What the lifecycle dialog shows of an answer, read from its model: Table
//! F7's rows (`outcome_canned_tests::pull_request_rows`), and the stops with
//! no data that depend on the preview the dialog holds.
//!
//! What an answer means is a function of the answer, the preview held and the
//! path: the stage, title, outcome lines, guidance, buttons, link and
//! sentence. Each row builds a dialog on its finished request and reads
//! `LifecycleDialog::stage`, `header` and `ended_model`, the decisions the
//! dialog draws from, so no frame is drawn per row. The windows that
//! remain (`outcome_canned_tests`) pin that the dialog draws what its model
//! says, and what needs a window: a click that sends a request, the dialog
//! opening, a replayed answer and the link box.

use std::path::Path;

use gpui_kit::{AppContext, Entity, TestAppContext};
use manyhands::{
    repository::{ItemDtoKind, MutationDataDto, OperationId, RequestId},
    results::{Envelope, Outcome, RecoveryAction, RecoveryActionKind, ResultCode},
};

use super::{
    Heading, LifecycleDialog, Opening, Phase, Plan,
    outcome_canned_tests::{
        Action, BUTTONS, LINKS, Seen, Want, branch_answer, details, effects, finish,
        list_lifecycle_row, no_data_rows, pull_request_rows,
    },
    running::Shown,
    short_id,
    tests::{DOCUMENT, TICKET, saved_ticket, shell},
};
use crate::desktop::{
    model::link_actions::LinkActions,
    services::requests::Intent,
    view::{harness::Shell, lifecycle::privacy_promote_tests::saved_document},
};

/// How the dialog came to show the answer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Way {
    /// The run was confirmed with its preview, which the dialog holds (A).
    Held,
    /// A finished request opened again from Activity, with no preview (B).
    Reopened,
    /// The answer of a resume the dialog follows, with no preview (C).
    Resumed,
}

/// What the dialog shows of an answer, besides `Seen`.
#[derive(PartialEq, Eq, Debug)]
pub(super) struct Cause {
    /// It says the cancellation finished, or which steps completed: a stop
    /// that no cleanup makes (F7-45 to F7-49, Ruling 11-1).
    pub says_cancelled: bool,
    /// The steps a stop says completed (F7-6).
    pub completed: Option<String>,
    /// The message and the code it shows, where it shows them.
    pub reads: (Option<String>, Option<String>),
    /// The blockers of the answer's data it lists.
    pub blockers: usize,
}

/// A dialog on the finished request `request` of `action`'s run, built and
/// never opened: the model is read, and no frame is drawn. `held` says
/// whether it holds the preview the run was confirmed with.
fn dialog_on(
    shell: &Shell,
    root: &Path,
    action: Action,
    request: crate::desktop::services::requests::DesktopRequestId,
    held: bool,
    cx: &mut TestAppContext,
) -> Entity<LifecycleDialog> {
    let services = shell
        .workspace
        .read_with(cx, |workspace, _| workspace.services().clone());
    let item = match action.kind() {
        ItemDtoKind::Ticket => TICKET,
        ItemDtoKind::Document => DOCUMENT,
    };
    let heading = Heading {
        kind: action.kind(),
        short: short_id(item),
        title: None,
        repository: "a".to_owned(),
        primary: Some("main".to_owned()),
        remote: Some(None),
    };
    let dialog = shell.visual(cx).update(|window, cx| {
        let origin = cx.focus_handle();
        let opening = Opening {
            intent: action.intent(root),
            heading,
            origin,
            saving: None,
            following: Some(request),
            repaired: false,
        };
        cx.new(|cx| LifecycleDialog::new(opening, services, window, cx))
    });
    if held {
        dialog.update(cx, |dialog, _| {
            dialog.plan = Plan::of(&details(root, action));
        });
    }
    dialog
}

/// `envelope`, as the answer of `action`'s run shown the `way`, read from the
/// dialog's model; `n` makes its request's number.
fn modelled(
    shell: &Shell,
    root: &Path,
    n: u64,
    action: Action,
    way: Way,
    mut envelope: Envelope<MutationDataDto>,
    cx: &mut TestAppContext,
) -> (Seen, Cause) {
    let request = match way {
        Way::Held | Way::Reopened => finish(
            shell,
            n,
            action.intent(root),
            RequestId::new(),
            envelope,
            cx,
        ),
        Way::Resumed => {
            list_lifecycle_row(shell, root, action, cx);
            envelope.command = "operation resume".to_owned();
            finish(
                shell,
                n,
                Intent::OperationResume {
                    root: root.to_owned(),
                    operation_id: OperationId::parse(
                        super::outcome_canned_tests::RESUMED_OPERATION,
                    )
                    .unwrap(),
                },
                RequestId::new(),
                envelope,
                cx,
            )
        }
    };
    let dialog = dialog_on(shell, root, action, request, way == Way::Held, cx);
    dialog.read_with(cx, |dialog, cx| read(dialog, cx))
}

/// What the dialog's model says of the answer it shows.
pub(super) fn read(dialog: &LifecycleDialog, cx: &gpui_kit::App) -> (Seen, Cause) {
    let Phase::Submitted(id) = dialog.phase else {
        panic!("the dialog shows a run");
    };
    let Shown::Ended(envelope) = dialog.shown(id, cx) else {
        panic!("the run has its answer");
    };
    let ended = dialog.ended_model(id, envelope, cx);
    let (link, sentence) = ended
        .outcome
        .as_ref()
        .and_then(|outcome| outcome.link.as_ref())
        .map(LinkActions::of)
        .map(|actions| {
            let ids: Vec<&str> = actions
                .actions
                .iter()
                .map(|action| match action {
                    crate::desktop::model::link_actions::LinkAction::OpenPage(_) => {
                        "lifecycle-open-pull-request"
                    }
                    crate::desktop::model::link_actions::LinkAction::CopyLink(_) => {
                        "lifecycle-copy-link"
                    }
                    crate::desktop::model::link_actions::LinkAction::CopyBranchName(_) => {
                        "lifecycle-copy-branch-name"
                    }
                })
                .collect();
            (
                LINKS.into_iter().filter(|id| ids.contains(id)).collect(),
                actions.sentence,
            )
        })
        .unwrap_or_default();
    let made_ready = match super::MadeReady::of(envelope) {
        super::MadeReady::Nothing => false,
        super::MadeReady::Listed { tickets, .. } => !tickets.is_empty(),
        super::MadeReady::Unknown => true,
    };
    let ids: Vec<&str> = ended.buttons.iter().map(|button| button.id()).collect();
    let seen = Seen {
        stage: dialog.stage(cx),
        title: dialog.header(cx).title.to_string(),
        lines: ended.lines,
        guidance: ended.guidance,
        buttons: BUTTONS.into_iter().filter(|id| ids.contains(id)).collect(),
        link,
        sentence,
        no_record: ended.offers.no_record,
        made_ready,
    };
    let cause = Cause {
        says_cancelled: ended.completed.is_some(),
        completed: ended
            .completed
            .as_ref()
            .filter(|steps| !steps.is_empty())
            .map(|steps| format!("Completed: {}.", steps.join(", "))),
        blockers: ended.blockers.len(),
        reads: (
            (ended.says_code && ended.failed.is_none()).then_some(ended.message),
            ended.says_code.then(|| envelope.code.as_str().to_owned()),
        ),
    };
    (seen, cause)
}

/// What a cleanup's Stopped stage says of its cause: its message and code
/// when `pending` is `recovery_required` under another code, else none
/// (Ruling 11-1).
fn expected_cause(action: Action, envelope: &Envelope<MutationDataDto>, want: &Want) -> Cause {
    let caused = action.is_cleanup()
        && want.stage == super::stages::Stage::Stopped
        && matches!(&envelope.data, Some(MutationDataDto::ContextCleanup(data))
            if data.pending == Some(manyhands::repository::ContextCleanupPending::RecoveryRequired))
        && envelope.code != ResultCode::RecoveryRequired;
    Cause {
        says_cancelled: false,
        completed: None,
        blockers: 0,
        reads: if caused {
            (
                Some(envelope.code.message().to_owned()),
                Some(envelope.code.as_str().to_owned()),
            )
        } else {
            (None, None)
        },
    }
}

/// Whether the cleanup's `want` is a stop whose cause the dialog reads at all:
/// every other stage's message and code are the Failed stage's own.
fn reads_cause(action: Action, want: &Want) -> bool {
    action.is_cleanup() && want.stage == super::stages::Stage::Stopped
}

/// Table F7's rows, from a canned answer shown with the preview its run was
/// confirmed with (A), shown without it as a finished request opened again
/// from Activity (B), and as the answer of a resume the dialog follows (C):
/// each path's stage, header, lines, way out and link, with a link address
/// and without. No outcome names a merge into the primary branch or a
/// sharing of it (Ruling 0-1).
#[gpui_kit::test]
async fn pull_request_outcomes_by_model(cx: &mut TestAppContext) {
    let (shell, root) = shell(cx, |fixture, root| {
        saved_ticket(fixture, root, "Outcomes", "");
        saved_document(fixture, root);
    });
    shell.set_mode(true, cx);
    let mut failures = Vec::new();
    let mut n = 0;
    for (name, action, envelope, want) in pull_request_rows(&root) {
        let cause = reads_cause(action, &want).then(|| expected_cause(action, &envelope, &want));
        // A canned `busy` is waited out and taken again by the worker, so
        // that the run's own answer is never one (F7-48): it is read shown
        // from Activity (B) and as a resume's (C), which `Operations` hears
        // as the library gave it.
        let ways: &[Way] = match (envelope.code == ResultCode::Busy, envelope.data.is_some()) {
            (false, true) => &[Way::Held, Way::Reopened, Way::Resumed],
            (false, false) => &[Way::Held, Way::Reopened],
            // A resume answered with no data stays `Resumed`: not a run's.
            (true, true) => &[Way::Reopened, Way::Resumed],
            (true, false) => &[Way::Reopened],
        };
        for way in ways {
            n += 1;
            let expected = want.seen(if *way == Way::Held {
                "origin"
            } else {
                "the remote"
            });
            let (found, found_cause) =
                modelled(&shell, &root, 400 + n, action, *way, envelope.clone(), cx);
            if found != expected {
                failures.push(format!(
                    "{way:?}, {name}: found {found:?}, expected {expected:?}"
                ));
            }
            if action.is_cleanup() && found_cause.says_cancelled {
                failures.push(format!("{way:?}, {name}: says a cancellation finished"));
            }
            if let Some(cause) = &cause
                && found_cause.reads != cause.reads
            {
                failures.push(format!(
                    "{way:?}, {name}: the cause reads {:?}, expected {:?}",
                    found_cause.reads, cause.reads
                ));
            }
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// A close's or promote's `recovery_required` with no data and no recovery
/// (Ruling 8-1a). The library runs a close's context child before it records
/// anything, so an unresolved history writes nothing (F7-16a: the history
/// guidance, when the held preview names the existing-branch path); a new
/// branch's refused removal of its old copy comes after its commit (F7-23). A
/// stop with a commit written never says nothing of it is kept and offers no
/// Prepare again; one with nothing written and no such preview is today's
/// (F7-18): Prepare again and NO_RECORD. The answers offer `request.prepare`
/// so that a withheld offer shows.
#[gpui_kit::test]
async fn stops_with_no_data_by_model(cx: &mut TestAppContext) {
    let (shell, root) = shell(cx, |fixture, root| {
        saved_ticket(fixture, root, "Stops", "");
        saved_document(fixture, root);
    });
    shell.set_mode(true, cx);
    let rows = no_data_rows();
    let mut failures = Vec::new();
    for (n, (name, action, held, effects, want)) in rows.into_iter().enumerate() {
        let mut stopped = branch_answer(
            &root,
            action.kind(),
            ResultCode::RecoveryRequired,
            Outcome::Partial,
            None,
            effects,
            vec![RecoveryAction::new(RecoveryActionKind::RequestPrepare, [])],
        );
        stopped.command = action.command().to_owned();
        let way = if held { Way::Held } else { Way::Reopened };
        let (found, _) = modelled(&shell, &root, 700 + n as u64, action, way, stopped, cx);
        let want = want.seen("origin");
        if found != want {
            failures.push(format!("{name}: found {found:?}, expected {want:?}"));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// F7-6: a stop at a safe point is Stopped, naming the steps that completed,
/// and no merge.
#[gpui_kit::test]
async fn a_stop_at_a_safe_point_names_the_completed_steps(cx: &mut TestAppContext) {
    use super::outcome_canned_tests::{Link, closure};

    let (shell, root) = shell(cx, |fixture, root| {
        saved_ticket(fixture, root, "Stops", "");
    });
    shell.set_mode(true, cx);
    let mut failures = Vec::new();
    for (n, (name, action, data, completed)) in [
        (
            "F7-6 a stopped close",
            Action::Close,
            closure("close", "recorded", None, true, false, Link::None, &[]),
            "Completed: Save your latest edits, Bring in main and share with origin, Record the closure.",
        ),
        (
            "F7-6 a stopped withdraw",
            Action::Withdraw,
            closure("withdraw", "withdrawn", None, true, false, Link::None, &[]),
            "Completed: Bring in main and share with origin.",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let mut stopped = branch_answer(
            &root,
            action.kind(),
            ResultCode::Cancelled,
            Outcome::Cancelled,
            Some(data),
            effects(true, false),
            vec![],
        );
        stopped.command = action.command().to_owned();
        let (seen, cause) = modelled(&shell, &root, 800 + n as u64, action, Way::Held, stopped, cx);
        // Nothing is said of a merge, or of a sharing not asked.
        let found = (seen.stage, seen.title, cause.completed, seen.lines);
        let want = (
            super::stages::Stage::Stopped,
            "Stopped at a safe point".to_owned(),
            Some(completed.to_owned()),
            Vec::<String>::new(),
        );
        if found != want {
            failures.push(format!("{name}: found {found:?}, expected {want:?}"));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// F7-18a, decision 11: a resumed close, withdraw, approval or cleanup, with
/// no preview, that stops on its child's conflict or on a host shows the stop
/// as its own run does: Review changes… and Check host.
#[gpui_kit::test]
async fn a_resumed_stop_offers_its_conflict_or_host(cx: &mut TestAppContext) {
    use super::{outcome_canned_tests::resumed_stops, stages::Stage};

    let (shell, root) = shell(cx, |fixture, root| {
        saved_ticket(fixture, root, "Resumed", "");
        saved_document(fixture, root);
    });
    shell.set_mode(true, cx);
    let mut failures = Vec::new();
    for (n, (name, action, envelope, conflict)) in resumed_stops(&root).into_iter().enumerate() {
        let (seen, _) = modelled(
            &shell,
            &root,
            900 + n as u64,
            action,
            Way::Resumed,
            envelope,
            cx,
        );
        let found = (
            seen.stage,
            seen.title,
            seen.buttons.contains(&"lifecycle-resolve-conflict"),
            seen.buttons.contains(&"lifecycle-check-host"),
            seen.no_record,
        );
        let want = (
            Stage::Failed,
            super::outcome_canned_tests::resumed_stop_title(action).to_owned(),
            conflict,
            !conflict,
            false,
        );
        if found != want {
            failures.push(format!("F7-18a {name}: found {found:?}, expected {want:?}"));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// F7-18: the stops of a pull-request close's, withdraw's and promote's own
/// run that carry no outcome of their own: a child's conflict, a locked key,
/// the transport and a blocker.
#[gpui_kit::test]
async fn the_stops_of_a_run_with_no_outcome_of_its_own(cx: &mut TestAppContext) {
    use super::outcome_canned_tests::own_run_stops;

    let (shell, root) = shell(cx, |fixture, root| {
        saved_ticket(fixture, root, "Own stops", "");
        saved_document(fixture, root);
    });
    shell.set_mode(true, cx);
    let mut failures = Vec::new();
    for (n, stop) in own_run_stops(&root).into_iter().enumerate() {
        let (seen, cause) = modelled(
            &shell,
            &root,
            1000 + n as u64,
            stop.action,
            Way::Held,
            stop.answer,
            cx,
        );
        let found = (seen, cause.blockers);
        let want = (stop.want, stop.blockers);
        if found != want {
            failures.push(format!("{}: found {found:?}, expected {want:?}", stop.name));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// F7-3, F7-4, F7-5, F7-30: a refused consent (Stale), a blocked prepare and
/// a held item keep their path's Ask title: a close's and a new branch's name
/// the ticket, a withdraw's, a promote's and a cleanup's their own.
#[gpui_kit::test]
async fn a_dialog_before_its_run_is_titled_by_its_path(cx: &mut TestAppContext) {
    use manyhands::repository::LifecycleWayOut;

    use crate::desktop::model::activity::copy::{
        approve_for_pull_request_title, clean_up_title, withdraw_title,
    };

    let (shell, root) = shell(cx, |fixture, root| {
        saved_ticket(fixture, root, "Titles", "");
        saved_document(fixture, root);
    });
    shell.set_mode(true, cx);
    let (ticket, document) = (short_id(TICKET), short_id(DOCUMENT));
    let mut failures = Vec::new();
    for (n, (name, action, title)) in [
        ("close", Action::Close, super::close_title(&ticket)),
        ("new branch", Action::NewBranch, super::close_title(&ticket)),
        ("withdraw", Action::Withdraw, withdraw_title(&ticket)),
        (
            "promote",
            Action::Promote,
            approve_for_pull_request_title(&document),
        ),
        ("cleanup", Action::Cleanup, clean_up_title(&ticket)),
        (
            "document cleanup",
            Action::CleanupDocument,
            clean_up_title(&document),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let request = finish(
            &shell,
            1100 + n as u64,
            action.intent(&root),
            RequestId::new(),
            branch_answer(
                &root,
                action.kind(),
                ResultCode::ExternalChange,
                Outcome::Blocked,
                None,
                effects(false, false),
                vec![],
            ),
            cx,
        );
        // A stale run holds the preview it was confirmed with; a blocked
        // prepare and a held item hold none.
        for (phase_name, held, phase) in [
            (
                "stale",
                true,
                Phase::Stale {
                    code: ResultCode::ExternalChange,
                    message: String::new(),
                },
            ),
            (
                "blocked",
                false,
                Phase::Blocked {
                    code: ResultCode::RecoveryRequired,
                    blockers: vec![],
                    way_out: vec![],
                    shared: false,
                },
            ),
            (
                "held",
                false,
                Phase::Held {
                    way_out: LifecycleWayOut::SendAgain,
                },
            ),
        ] {
            let dialog = dialog_on(&shell, &root, action, request, held, cx);
            let found = dialog.update(cx, |dialog, cx| {
                dialog.phase = phase;
                (dialog.stage(cx), dialog.header(cx).title.to_string())
            });
            let want = (super::stages::Stage::Ask, title.clone());
            if found != want {
                failures.push(format!(
                    "a {phase_name} {name}: found {found:?}, expected {want:?}"
                ));
            }
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// F7-41: a blocked cleanup lists each blocker in its own words.
#[test]
fn a_blocker_is_worded_by_its_own_words() {
    use manyhands::repository::LifecycleBlocker as B;

    use super::prepare::blocker_words;

    for (blocker, words) in [
        (
            B::NotDoneOnPrimary,
            "This item is not on the primary branch in this repository yet.",
        ),
        (
            B::ContextBehindRemote,
            "This item's working copy is behind its shared copy.",
        ),
        (
            B::ContextDirty,
            "This item's working copy has changes that are not saved.",
        ),
    ] {
        assert_eq!(blocker_words(blocker, Some("main")), words, "{blocker:?}");
    }
}

/// The Ask stage of each pull-request path (Part F item 6, R-35, F7-33,
/// F7-40): the steps, the branch, the remote and the tip that is shared; for
/// a new branch what the old copy holds that the primary does not, and the
/// old copy that goes; for a cleanup what the primary does not hold.
#[test]
fn asks_say_their_lists() {
    use super::outcome_canned_tests::ask_rows;

    let root = Path::new("/repository");
    for ask in ask_rows() {
        let plan = Plan::of(&details(root, ask.action)).expect("a plan");
        let found = plan.ask();
        let got = (
            found
                .steps
                .iter()
                .map(|step| step.title.clone())
                .collect::<Vec<_>>(),
            found.branch,
            found.remote,
            found.tip,
            found
                .unheld
                .iter()
                .map(|change| change.path.clone())
                .collect::<Vec<_>>(),
            found.unheld_heading,
            found.old_copy,
        );
        let want = (
            ask.steps,
            ask.branch,
            ask.remote,
            ask.tip,
            ask.unheld,
            ask.heading,
            ask.old_copy,
        );
        assert_eq!(got, want, "Ask, {}", ask.name);
    }
}

/// F7-28, F7-34, F7-34a: a prepare that gave no preview says its own words
/// for a promote of a document the primary already holds and for a withdraw
/// of a branch that holds no closure; any other answer keeps its path's Ask
/// title and the library's message.
#[gpui_kit::test]
async fn a_prepare_with_no_preview_says_its_own_words(cx: &mut TestAppContext) {
    use crate::desktop::{
        model::activity::copy::withdraw_title, services::requests::DesktopRequestId,
    };

    let (shell, root) = shell(cx, |fixture, root| {
        saved_ticket(fixture, root, "Answered", "");
        saved_document(fixture, root);
    });
    shell.set_mode(true, cx);
    let mut failures = Vec::new();
    for (name, action, code, own) in [
        (
            "F7-28 a promote of a document the primary holds",
            Action::Promote,
            ResultCode::AlreadyApplied,
            Some(("Already in main", "main already holds this document.")),
        ),
        (
            "F7-34 nothing to withdraw",
            Action::Withdraw,
            ResultCode::AlreadyApplied,
            Some(("Nothing to withdraw", "The branch holds no closure.")),
        ),
        (
            "F7-34a no publication remote",
            Action::Withdraw,
            ResultCode::PublicationRemoteRequired,
            None,
        ),
    ] {
        let dialog = dialog_on(
            &shell,
            &root,
            action,
            DesktopRequestId(super::outcome_canned_tests::FABRICATED),
            false,
            cx,
        );
        let found = dialog.update(cx, |dialog, cx| {
            dialog.phase = Phase::Answered {
                code,
                message: code.message().to_owned(),
            };
            (
                dialog.stage(cx),
                dialog.header(cx).title.to_string(),
                dialog.answered_words(cx),
                dialog.message_of(code, code.message()),
            )
        });
        let want = (
            super::stages::Stage::Ask,
            own.map_or_else(
                || withdraw_title(&short_id(TICKET)),
                |(header, _)| header.to_owned(),
            ),
            own.map(|(header, line)| (header.to_owned(), line.to_owned())),
            code.message().to_owned(),
        );
        if found != want {
            failures.push(format!("{name}: found {found:?}, expected {want:?}"));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}
