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
        list_lifecycle_row, pull_request_rows,
    },
    running::Shown,
    short_id,
    tests::{DOCUMENT, TICKET, saved_ticket, shell},
};
use crate::desktop::{
    model::{link_actions::LinkActions, operations::HISTORY_UNRESOLVED_GUIDANCE},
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

/// What the dialog shows of a cleanup's stop, besides `Seen` (F7-45 to
/// F7-49, Ruling 11-1).
#[derive(PartialEq, Eq, Debug)]
pub(super) struct Cause {
    /// It says the cancellation finished, or which steps completed: a stop
    /// that no cleanup makes.
    pub says_cancelled: bool,
    /// The message and the code it shows, where it shows them.
    pub reads: (Option<String>, Option<String>),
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
    use super::stages::Stage;

    let (shell, root) = shell(cx, |fixture, root| {
        saved_ticket(fixture, root, "Stops", "");
        saved_document(fixture, root);
    });
    shell.set_mode(true, cx);
    let nothing = || manyhands::results::Effects::not_requested();
    let again = |no_record: bool| Want {
        stage: Stage::Failed,
        title: "Couldn't finish closing",
        lines: vec![],
        guidance: vec![],
        buttons: vec!["lifecycle-prepare-again"],
        link: super::outcome_canned_tests::Link::None,
        no_record,
    };
    let plain = |title: &'static str, guidance: Vec<&'static str>| Want {
        stage: Stage::Failed,
        title,
        lines: vec![],
        guidance,
        buttons: vec![],
        link: super::outcome_canned_tests::Link::None,
        no_record: false,
    };
    let rows = [
        (
            "F7-16a a close, its preview held, nothing written",
            Action::Close,
            true,
            nothing(),
            plain("Couldn't finish closing", vec![HISTORY_UNRESOLVED_GUIDANCE]),
        ),
        (
            "F7-23 a new branch, its preview held, commit written",
            Action::NewBranch,
            true,
            effects(true, false),
            plain("Couldn't finish closing", vec![]),
        ),
        (
            "F7-23 a close, no preview held, commit written",
            Action::Close,
            false,
            effects(true, false),
            plain("Couldn't finish closing", vec![]),
        ),
        (
            "F7-23 a close, its preview held, commit written",
            Action::Close,
            true,
            effects(true, false),
            plain("Couldn't finish closing", vec![]),
        ),
        (
            "F7-18 a close, no preview held, nothing written: as today",
            Action::Close,
            false,
            nothing(),
            again(true),
        ),
        (
            "F7-18 a new branch, its preview held, nothing written: as today",
            Action::NewBranch,
            true,
            nothing(),
            again(true),
        ),
        // Ruling 9-1: a withdraw's context child runs at `confirmed`, before
        // its record, as a close's does.
        (
            "F7-39a a withdraw, its preview held, nothing written",
            Action::Withdraw,
            true,
            nothing(),
            plain(
                "Couldn't withdraw the closure",
                vec![HISTORY_UNRESOLVED_GUIDANCE],
            ),
        ),
        (
            "F7-23 a withdraw, its preview held, commit written",
            Action::Withdraw,
            true,
            effects(true, false),
            plain("Couldn't withdraw the closure", vec![]),
        ),
        (
            "F7-18 a withdraw, no preview held, nothing written: as today",
            Action::Withdraw,
            false,
            nothing(),
            Want {
                title: "Couldn't withdraw the closure",
                ..again(true)
            },
        ),
        (
            "F7-18 a promote, its preview held, nothing written: as today",
            Action::Promote,
            true,
            nothing(),
            Want {
                title: "Couldn't finish approving",
                ..again(true)
            },
        ),
    ];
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
