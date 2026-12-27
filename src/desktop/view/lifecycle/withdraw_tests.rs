//! Task 9, Withdraw closure… (design Part E item 3, Part F; Part K, K179): a
//! closing ticket's withdraw, submitted from the header, and its whole life
//! in one test: the run, a resume of it and a resend of it after a restart,
//! each read in the dialog, Activity, the lock's words where they are shown
//! and the item read again.
//!
//! A closing ticket needs a closure on its branch and a published remote
//! that no fixture has, so the tab is shown the closing read as the header
//! tests show theirs (`show_closing`); every answer is canned, built from
//! library types, and nothing is asserted of the repository.

use gpui_kit::TestAppContext;
use manyhands::{
    repository::{
        ItemDtoKind, OperationAction, OperationAttributionDto, OperationDto, OperationFamily,
        OperationId, OperationListDto, OperationNextAction, OperationOwner, RequestId,
    },
    results::{Outcome, RecoveryAction, RecoveryActionKind, ResultCode},
};

use super::{
    outcome_canned_tests::{
        Action, Link, asking, branch_answer, closure, confirmed_as, effects, finished,
        follow_resume_of, retry, show_closing,
    },
    stages::Stage,
    tests::{TICKET, open, saved_ticket, shell, ticket, until_present},
};
use crate::desktop::{
    model::{
        activity::rows::{RowKey, Target},
        polling::{Answer, AttemptTarget, Clock, Disposition, PollAttempt, TargetKind},
    },
    services::{
        JobKind, ReadKind,
        requests::{DesktopRequestId, Intent, Lane, RequestState},
    },
    test_support::{
        drafts::{held, store_draft},
        fixtures::{Fixture, item_id},
    },
    view::{
        activity_support::{refresh, row},
        drafts::row_id,
        harness::{Shell, key},
        item::LIFECYCLE_ACTION,
        settings::polling_support::Rig,
    },
};

use crate::desktop::model::activity::copy::PULL_REQUEST_STAYS_OPEN;

const WITHDRAWING: &str = "Withdrawing\u{2026}";
const LISTED: &str = "01ARZ3NDEKTSV4RRFFQ69G5FY1";

/// Waits until the request `id` runs, held at its job.
async fn until_running(shell: &Shell, id: DesktopRequestId, cx: &mut TestAppContext) {
    shell
        .until(cx, move |operations| {
            operations
                .request(id)
                .is_some_and(|request| matches!(request.state, RequestState::Running { .. }))
        })
        .await;
}

/// The requests of the withdraw in `shell`, oldest first.
fn withdraws(shell: &Shell, cx: &mut TestAppContext) -> Vec<DesktopRequestId> {
    let mut sent = shell.requests(cx, |request| {
        matches!(request.intent, Intent::TicketWithdrawClosure { .. })
    });
    sent.sort_by_key(|id| id.0);
    sent
}

/// The withdraw the header submits, from a closing ticket of a pull-request
/// repository: Withdraw closure… opens the dialog on a canned preview, and
/// Confirm sends `TicketWithdrawClosure` of the ticket, confirmed, and no
/// `TicketClose`.
#[gpui_kit::test]
async fn withdraw_submits_ticket_withdraw_closure(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (shell, root) = shell(cx, |fixture, root| {
        saved_ticket(fixture, root, "Closing", "")
    });
    asking(&shell, &root, Action::Withdraw, cx).await;
    assert_eq!(
        shell.label(LIFECYCLE_ACTION, cx).as_deref(),
        Some("Withdraw closure\u{2026}")
    );
    assert_eq!(
        shell.label("lifecycle-confirm", cx).as_deref(),
        Some("Withdraw closure"),
        "Confirm names the request"
    );
    let answer = {
        let mut envelope = branch_answer(
            &root,
            ItemDtoKind::Ticket,
            ResultCode::Ok,
            Outcome::Success,
            Some(closure(
                "withdraw",
                "withdrawn",
                Some("published"),
                true,
                false,
                Link::None,
                &[],
            )),
            effects(true, true),
            vec![],
        );
        envelope.command = Action::Withdraw.command().to_owned();
        envelope
    };
    shell
        .backend
        .answer_job(JobKind::TicketWithdrawClosure, answer);
    shell.click("lifecycle-confirm", cx);
    let sent = withdraws(&shell, cx);
    assert_eq!(sent.len(), 1, "one withdraw was sent");
    let request = shell
        .operations(cx)
        .read_with(cx, |operations, _| operations.request(sent[0]).cloned())
        .expect("the request is listed");
    assert!(
        matches!(&request.intent, Intent::TicketWithdrawClosure { root: asked, id }
            if *asked == root && id.to_string() == TICKET),
        "the withdraw of the ticket"
    );
    assert!(request.confirmation.is_some(), "confirmed");
    assert!(
        shell
            .requests(cx, |request| matches!(
                request.intent,
                Intent::TicketClose { .. }
            ))
            .is_empty(),
        "no close was sent"
    );
}

/// K179, Ruling 6b-3: a withdraw submitted, answered, answered again to an
/// `OperationResume` of it, and resent after a restart, reading each time
/// the dialog (its stage, title and lines, the resumed and the resent run
/// through `follow_resume`), Activity (the request's and the resume's rows),
/// the lock's words at the tab and in Activity's unshared row (the windowed
/// places K44 to K62 and K88 for the withdraw), and that the item was read
/// again. The Drafts page lists a draft only while no tab of its item holds
/// it, so its words are read by `a_withdraw_says_withdrawing_in_the_drafts_row`,
/// beside this test.
///
/// LP9 (K172, K174, K175b) is read through the scheduler: the repository is
/// published over SSH (`publish_over_ssh`, nothing is contacted), paused, with
/// polling on and the clock moved by hand, so it stays scheduled and no poll
/// and no real wait happens. The ticket's unshared row is gone once a
/// published answer is heard (K172 the run's, K174 the resume's, K172 the
/// resend's) and present after a committed but unpublished one (K175b).
#[gpui_kit::test]
async fn a_withdraw_end_to_end(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let fixture = Fixture::new();
    let root = fixture.create_repository("a");
    saved_ticket(&fixture, &root, "Closing", "");
    fixture.refresh(&root);
    // The library's prepare of the ticket, made while no remote stands in
    // its way, gives the canned preview a real confirmation.
    let prepared = {
        use manyhands::repository::{Mutation, PrepareDataDto, TicketCloseInput};
        let mut prepared = fixture
            .service()
            .prepare(&Mutation::TicketClose(TicketCloseInput {
                root: root.clone(),
                id: item_id(TICKET),
            }));
        let Some(PrepareDataDto::Preview(preview)) = prepared.data.as_mut() else {
            panic!("the real prepare is ready");
        };
        preview.details = super::outcome_canned_tests::details(&root, Action::Withdraw);
        prepared
    };
    fixture.publish_over_ssh(&root);
    // Paused, so no poll replaces what a test reports.
    fixture.pause_polling(&root);
    let rig = Rig::over(fixture, vec![root.clone()], cx);
    let shell = &rig.shell;
    let _ = rig.services.clone().with_polling();
    rig.policy(
        0,
        crate::desktop::model::polling::Policy {
            paused: true,
            ..crate::desktop::view::settings::polling_support::policy()
        },
        cx,
    );
    // The ticket is unshared, as a poll that found it unpublished leaves it,
    // so that Activity has its row.
    let seed_unshared = |shell: &Shell, cx: &mut TestAppContext| {
        // Each answer is timed when heard: the hand-moved clock moves on, so
        // that no two are heard at one instant.
        rig.clock.advance(std::time::Duration::from_secs(1));
        let now = rig.clock.now();
        let attempt = PollAttempt {
            root: key(&root),
            operation: OperationId::new(),
            answer: Answer::Completed,
            completed_at: Some(now.utc),
            next_eligible_at: Some(now.utc + time::Duration::seconds(300)),
            targets: vec![AttemptTarget {
                item_id: Some(item_id(TICKET)),
                kind: Some(TargetKind::Ticket),
                disposition: Disposition::Unpublished,
                main: false,
            }],
            index_pending: false,
        };
        rig.services.scheduler().update(cx, |scheduler, cx| {
            scheduler.schedule_mut().after(&now, &attempt);
            cx.notify();
        });
        shell.run(cx);
    };
    seed_unshared(shell, cx);
    let unshared = RowKey::Unshared {
        root: key(&root),
        target: Target::Item(item_id(TICKET)),
    };
    let mut failures: Vec<String> = Vec::new();

    // The lock's words at the tab and in Activity's unshared row.
    let is_unshared = |shell: &Shell, cx: &mut TestAppContext| {
        shell.run(cx);
        refresh(shell, cx);
        row(shell, &unshared, cx).is_some()
    };
    let says_in_activity = |shell: &Shell, words: &str, cx: &mut TestAppContext| {
        refresh(shell, cx);
        row(shell, &unshared, cx).is_some_and(|row| row.row.detail.iter().any(|line| line == words))
    };
    let tab_and_activity = |phase: &str, shell: &Shell, cx: &mut TestAppContext| -> Vec<String> {
        shell.run(cx);
        let mut failures = Vec::new();
        // The pill says the words while a run or its record locks the item;
        // a dialog's lock says them in the refusal of an edit (LP4).
        let words = if shell.present("item-locked-note", cx) {
            shell.label("item-locked-note", cx)
        } else {
            shell.label("item-pill", cx)
        };
        if words.as_deref() != Some(WITHDRAWING) {
            failures.push(format!("{phase}: the tab says {words:?}"));
        }
        if !says_in_activity(shell, WITHDRAWING, cx) {
            failures.push(format!("{phase}: Activity's unshared row does not say it"));
        }
        failures
    };
    let read_dialog = |shell: &Shell, cx: &mut TestAppContext| {
        (
            super::tests::dialog(cx).read_with(cx, |dialog, cx| dialog.stage(cx)),
            shell.label("lifecycle-title", cx),
            shell.rows("lifecycle-outcome", cx),
        )
    };
    let withdrawn = || {
        (
            Stage::Done,
            Some("Closure withdrawn".to_owned()),
            vec![PULL_REQUEST_STAYS_OPEN.to_owned()],
        )
    };
    open(shell, ticket(&root), cx);
    shell.set_mode(true, cx);
    show_closing(shell, &root, cx);
    let item_reads = |shell: &Shell| shell.backend.reads_seen(ReadKind::Item);
    let mut reads = item_reads(shell);

    // 1. Submitted: Withdraw closure… opens the dialog on a canned preview;
    // the dialog holds the lock while it asks.
    let header = shell.label(LIFECYCLE_ACTION, cx);
    if header.as_deref() != Some("Withdraw closure\u{2026}") {
        failures.push(format!("1 the header reads {header:?}"));
    }
    shell
        .backend
        .answer_next_prepare(Action::Withdraw.command(), prepared);
    shell.click(LIFECYCLE_ACTION, cx);
    until_present(shell, "lifecycle-confirm", cx).await;
    let dialog = super::tests::dialog(cx);
    let stage = dialog.read_with(cx, |dialog, cx| dialog.stage(cx));
    if shell.label("lifecycle-title", cx).as_deref()
        != Some(&crate::desktop::model::activity::copy::withdraw_title(
            &super::short_id(TICKET),
        ))
    {
        failures.push(format!(
            "1 the dialog asks {:?} ({stage:?})",
            shell.label("lifecycle-title", cx)
        ));
    }
    failures.extend(tab_and_activity("1 asking", shell, cx));

    // 2. Answered: the run is held at its library call (Running); its lock
    // is the worker's once the dialog is hidden.
    let first = {
        let mut envelope = branch_answer(
            &root,
            ItemDtoKind::Ticket,
            ResultCode::Ok,
            Outcome::Success,
            Some(closure(
                "withdraw",
                "withdrawn",
                Some("published"),
                true,
                false,
                Link::None,
                &[],
            )),
            effects(true, true),
            vec![],
        );
        envelope.command = Action::Withdraw.command().to_owned();
        envelope
    };
    let gate = shell.backend.hold_job(JobKind::TicketWithdrawClosure);
    shell
        .backend
        .answer_job(JobKind::TicketWithdrawClosure, first);
    shell.click("lifecycle-confirm", cx);
    until_present(shell, "lifecycle-stop", cx).await;
    let found = (
        shell.label("lifecycle-title", cx),
        shell.rows("lifecycle-step", cx),
    );
    let want = (
        Some("Withdrawing\u{2026}".to_owned()),
        vec![
            "Bring in main and share with origin".to_owned(),
            "Withdraw the closure and share the branch".to_owned(),
        ],
    );
    if found != want {
        failures.push(format!("2 running: the dialog reads {found:?}"));
    }
    failures.extend(tab_and_activity("2 running", shell, cx));
    let sent = withdraws(shell, cx);
    let Some(&run) = sent.last() else {
        panic!("Confirm sent the withdraw");
    };
    refresh(shell, cx);
    let title = row(shell, &RowKey::Request(run), cx).map(|row| row.row.title.clone());
    if !title
        .as_deref()
        .is_some_and(|title| title.starts_with("Withdrawing the closure of"))
    {
        failures.push(format!("2 running: Activity's row reads {title:?}"));
    }
    // Escape hides the dialog; the run goes on, locking by the worker.
    shell.keys("escape", cx);
    shell.run(cx);
    failures.extend(tab_and_activity("2 running, hidden", shell, cx));
    gate.release();
    shell.until_ended(run, cx).await;
    shell.run(cx);
    // The dialog, opened again on the finished run, is at its Done stage, in
    // the withdraw's words.
    let services = shell
        .workspace
        .read_with(cx, |workspace, _| workspace.services().clone());
    let request = shell
        .operations(cx)
        .read_with(cx, |operations, _| operations.request(run).cloned())
        .expect("the withdraw is listed");
    shell.visual(cx).update(|window, cx| {
        let origin = cx.focus_handle();
        let heading = super::Heading {
            kind: ItemDtoKind::Ticket,
            short: super::short_id(TICKET),
            title: None,
            repository: "a".to_owned(),
            primary: Some("main".to_owned()),
            remote: Some(Some("origin".to_owned())),
        };
        super::reopen_as(&request, heading, origin, &services, window, cx);
    });
    until_present(shell, "lifecycle-ending", cx).await;
    let found = read_dialog(shell, cx);
    if found != withdrawn() {
        failures.push(format!("2 answered: the dialog reads {found:?}"));
    }
    shell.keys("escape", cx);
    shell.run(cx);
    if item_reads(shell) <= reads {
        failures.push("2 answered: the item was not read again".to_owned());
    }
    reads = item_reads(shell);
    refresh(shell, cx);
    let done = row(shell, &RowKey::Request(run), cx)
        .map(|row| (row.row.title.clone(), row.row.detail.clone()));
    if !done
        .as_ref()
        .is_some_and(|(title, _)| title.starts_with("Withdrew the closure of"))
    {
        failures.push(format!("2 answered: Activity's row reads {done:?}"));
    }
    // K172: its published answer was heard, so the ticket is no longer
    // unshared.
    if is_unshared(shell, cx) {
        failures.push("2 answered: the ticket still reads unshared (K172)".to_owned());
    }
    seed_unshared(shell, cx);
    // 3. Answered again, to an `OperationResume` of the withdraw's row: the
    // row is listed with its command, so the resume is the withdraw's by
    // verb; its answer is a withdraw's data that shared the branch.
    let operation = OperationId::parse(LISTED).unwrap();
    let listed = OperationDto {
        owes_only_index_hand_off: false,
        operation_id: Some(LISTED.to_owned()),
        family: OperationFamily::Remote,
        owner: OperationOwner::Repository,
        action: OperationAction::Close,
        state: "closing".to_owned(),
        completed_step: None,
        next_action: Some(OperationNextAction::Resume),
        item_id: Some(TICKET.to_owned()),
        key_id: None,
        worktree: None,
        updated_at: None,
        failure_code: None,
        failure_detail: None,
        attribution: OperationAttributionDto {
            command: Some("ticket withdraw-closure".to_owned()),
            ..Default::default()
        },
    };
    let seed = |shell: &Shell, cx: &mut TestAppContext| {
        let list = OperationListDto {
            items: vec![listed.clone()],
            complete: true,
        };
        shell.backend.answer_pending(Some(list.clone()));
        shell.operations(cx).update(cx, |operations, _| {
            let stamp = operations.load_pending(key(&root));
            operations.apply_pending(
                stamp,
                crate::desktop::services::ReadResult::Ok(list.clone()),
            );
            operations
                .locks_mut()
                .rows_read(&key(&root), &crate::desktop::services::ReadResult::Ok(list));
        });
    };
    seed(shell, cx);
    let resumed = {
        let mut envelope = branch_answer(
            &root,
            ItemDtoKind::Ticket,
            ResultCode::Ok,
            Outcome::Success,
            Some(closure(
                "withdraw",
                "withdrawn",
                Some("published"),
                true,
                false,
                Link::None,
                &[],
            )),
            effects(true, true),
            vec![],
        );
        envelope.command = "operation resume".to_owned();
        envelope
    };
    let gate = shell.backend.hold_job(JobKind::OperationResume);
    shell.backend.answer_job(JobKind::OperationResume, resumed);
    let resume = rig.services.worker().submit(
        Intent::OperationResume {
            root: root.clone(),
            operation_id: operation,
        },
        Lane::User,
        None,
        None,
    );
    until_running(shell, resume, cx).await;
    failures.extend(tab_and_activity("3 resuming", shell, cx));
    gate.release();
    shell.until_ended(resume, cx).await;
    shell.run(cx);
    if item_reads(shell) <= reads {
        failures.push("3 resumed: the item was not read again".to_owned());
    }
    reads = item_reads(shell);
    refresh(shell, cx);
    // The resumed row says what the answer says (K32), in the withdraw's
    // words, with its lifecycle row gone from the list: the workspace's own
    // reread dropped it once the resume settled it, and the answer's data
    // names the path (Ruling 9-4).
    refresh(shell, cx);
    let described = row(shell, &RowKey::Request(resume), cx).map(|row| {
        (
            row.row.title.clone(),
            row.row.detail.clone(),
            row.row.description.clone(),
        )
    });
    if !described
        .as_ref()
        .is_some_and(|(_, _, description)| description.as_deref() == Some(PULL_REQUEST_STAYS_OPEN))
    {
        failures.push(format!("3 resumed: Activity's row reads {described:?}"));
    }
    // The dialog follows the resume, as the row's Resume opens it (K51).
    follow_resume_of(shell, &root, Action::Withdraw, resume, cx);
    until_present(shell, "lifecycle-title", cx).await;
    shell.run(cx);
    let found = read_dialog(shell, cx);
    if found != withdrawn() {
        failures.push(format!("3 resumed: the dialog reads {found:?}"));
    }
    shell.keys("escape", cx);
    shell.run(cx);
    // K174: the published resume was heard.
    if is_unshared(shell, cx) {
        failures.push("3 resumed: the ticket still reads unshared (K174)".to_owned());
    }
    seed_unshared(shell, cx);
    // 4. Resent after a restart: a resume answered `original_request_required`
    // names the request that holds the operation, which this session never
    // had; the withdraw is rebuilt from the row's verb and sent again under
    // that request, not a close.
    let named = RequestId::new();
    let refused = {
        let mut envelope = branch_answer(
            &root,
            ItemDtoKind::Ticket,
            ResultCode::OriginalRequestRequired,
            Outcome::Blocked,
            None,
            effects(false, false),
            vec![RecoveryAction::new(
                RecoveryActionKind::RequestRetry,
                [("request_id", named.to_string().into())],
            )],
        );
        envelope.command = "operation resume".to_owned();
        envelope.data = None;
        envelope
    };
    let resent = {
        let mut envelope = branch_answer(
            &root,
            ItemDtoKind::Ticket,
            ResultCode::Ok,
            Outcome::Success,
            Some(closure(
                "withdraw",
                "withdrawn",
                Some("published"),
                true,
                false,
                Link::None,
                &[],
            )),
            effects(true, true),
            vec![],
        );
        envelope.command = Action::Withdraw.command().to_owned();
        envelope
    };
    seed(shell, cx);
    let before = withdraws(shell, cx).len();
    let gate = shell.backend.hold_job(JobKind::TicketWithdrawClosure);
    shell.backend.answer_job(JobKind::OperationResume, refused);
    shell
        .backend
        .answer_job(JobKind::TicketWithdrawClosure, resent);
    let resume = rig.services.worker().submit(
        Intent::OperationResume {
            root: root.clone(),
            operation_id: operation,
        },
        Lane::User,
        None,
        None,
    );
    shell
        .until(cx, move |operations| {
            operations.requests().iter().any(|request| {
                matches!(request.intent, Intent::TicketWithdrawClosure { .. })
                    && request.request_id == named
                    && matches!(request.state, RequestState::Running { .. })
            })
        })
        .await;
    let after = withdraws(shell, cx);
    if after.len() != before + 1 {
        failures.push(format!(
            "4 resent: {} withdraws, expected {}",
            after.len(),
            before + 1
        ));
    }
    let rebuilt = after.last().and_then(|id| {
        shell
            .operations(cx)
            .read_with(cx, |operations, _| operations.request(*id).cloned())
    });
    if !rebuilt
        .as_ref()
        .is_some_and(|request| request.request_id == named)
    {
        failures.push("4 resent: not under the request the answer names".to_owned());
    }
    if !shell
        .requests(cx, |request| {
            matches!(request.intent, Intent::TicketClose { .. })
        })
        .is_empty()
    {
        failures.push("4 resent: a close was sent".to_owned());
    }
    failures.extend(tab_and_activity("4 resent", shell, cx));
    gate.release();
    if let Some(&last) = after.last() {
        shell.until_ended(last, cx).await;
    }
    shell.until_ended(resume, cx).await;
    shell.run(cx);
    if item_reads(shell) <= reads {
        failures.push("4 resent: the item was not read again".to_owned());
    }
    refresh(shell, cx);
    let resent_row = after
        .last()
        .and_then(|id| row(shell, &RowKey::Request(*id), cx))
        .map(|row| row.row.title.clone());
    if !resent_row
        .as_deref()
        .is_some_and(|title| title.starts_with("Withdrew the closure of"))
    {
        failures.push(format!("4 resent: Activity's row reads {resent_row:?}"));
    }
    // The dialog follows the resume to the withdraw it sent again.
    follow_resume_of(shell, &root, Action::Withdraw, resume, cx);
    until_present(shell, "lifecycle-title", cx).await;
    shell.run(cx);
    let found = read_dialog(shell, cx);
    if found != withdrawn() {
        failures.push(format!("4 resent: the dialog reads {found:?}"));
    }
    shell.keys("escape", cx);
    shell.run(cx);
    // K172: the resent withdraw shared the branch.
    if is_unshared(shell, cx) {
        failures.push("4 resent: the ticket still reads unshared (K172)".to_owned());
    }

    // 5. LP9 on its own: a withdraw that committed and did not publish is
    // heard as a save of the ticket, so the ticket reads unshared (K175b); a
    // resume that published is heard as shared, and it reads shared (K174).
    let unpublished = {
        let mut envelope = branch_answer(
            &root,
            ItemDtoKind::Ticket,
            ResultCode::Ok,
            Outcome::Success,
            Some(closure(
                "withdraw",
                "withdrawn",
                None,
                true,
                false,
                Link::None,
                &[],
            )),
            effects(true, false),
            vec![],
        );
        envelope.command = Action::Withdraw.command().to_owned();
        envelope
    };
    rig.clock.advance(std::time::Duration::from_secs(1));
    shell
        .backend
        .answer_job(JobKind::TicketWithdrawClosure, unpublished);
    let saved = rig.services.worker().submit(
        Intent::TicketWithdrawClosure {
            root: root.clone(),
            id: item_id(TICKET),
        },
        Lane::User,
        None,
        None,
    );
    shell.until_ended(saved, cx).await;
    if !is_unshared(shell, cx) {
        failures.push("5 committed, not published: the ticket reads shared (K175b)".to_owned());
    }
    seed(shell, cx);
    let published = {
        let mut envelope = shared_withdraw(&root);
        envelope.command = "operation resume".to_owned();
        envelope
    };
    rig.clock.advance(std::time::Duration::from_secs(1));
    shell
        .backend
        .answer_job(JobKind::OperationResume, published);
    let shared = rig.services.worker().submit(
        Intent::OperationResume {
            root: root.clone(),
            operation_id: operation,
        },
        Lane::User,
        None,
        None,
    );
    shell.until_ended(shared, cx).await;
    if is_unshared(shell, cx) {
        failures.push("5 resumed and published: the ticket reads unshared (K174)".to_owned());
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// K131 for a withdraw: while the withdraw runs in this session (the worker
/// holds it) and while its listed row locks the ticket after a restart (the
/// record), the Drafts page refuses to restore the ticket's draft with
/// "Withdrawing…". No tab of the ticket is open, which would hold the draft.
#[gpui_kit::test]
async fn a_withdraw_says_withdrawing_in_the_drafts_row(cx: &mut TestAppContext) {
    use crate::desktop::{model::lifecycle_lock::LockState, view::lifecycle::lock_tests::lock};

    cx.executor().allow_parking();
    let fixture = Fixture::new();
    let root = fixture.create_repository("a");
    saved_ticket(&fixture, &root, "Closing", "");
    fixture.refresh(&root);
    let draft = store_draft(&fixture, &root, ItemDtoKind::Ticket, TICKET, "Mine");
    let shell = Shell::open(fixture, cx);
    shell.set_mode(true, cx);
    let mut failures: Vec<String> = Vec::new();
    let read = |phase: &str, shell: &Shell, cx: &mut TestAppContext| -> Vec<String> {
        let mut failures = Vec::new();
        shell.keys("secondary-shift-d", cx);
        shell.run(cx);
        if !shell.present(row_id(draft, "restore"), cx) {
            return vec![format!("{phase}: the draft is not listed")];
        }
        shell.click(row_id(draft, "restore"), cx);
        let found = shell.label(row_id(draft, "notice"), cx);
        if found.as_deref() != Some(WITHDRAWING) {
            failures.push(format!("{phase}: the notice reads {found:?}"));
        }
        let kept = matches!(
            held(&shell.fixture.draft_store(), draft),
            Some(manyhands::drafts::Held::No)
        );
        if !kept {
            failures.push(format!("{phase}: Restore claimed the draft"));
        }
        failures
    };

    // The worker: a withdraw held at its job, answered by a canned answer
    // (no library call runs).
    let mut answer = branch_answer(
        &root,
        ItemDtoKind::Ticket,
        ResultCode::Ok,
        Outcome::Success,
        Some(closure(
            "withdraw",
            "withdrawn",
            Some("published"),
            true,
            false,
            Link::None,
            &[],
        )),
        effects(true, true),
        vec![],
    );
    answer.command = Action::Withdraw.command().to_owned();
    shell
        .backend
        .answer_job(JobKind::TicketWithdrawClosure, answer);
    let gate = shell.backend.hold_job(JobKind::TicketWithdrawClosure);
    let run = shell
        .workspace
        .read_with(cx, |workspace, _| workspace.services().clone())
        .worker()
        .submit(
            Intent::TicketWithdrawClosure {
                root: root.clone(),
                id: item_id(TICKET),
            },
            Lane::User,
            None,
            None,
        );
    until_running(&shell, run, cx).await;
    if lock(&shell, &root, cx)
        != LockState::Locked(crate::desktop::model::lifecycle_lock::LockSource::Worker)
    {
        failures.push("the worker does not lock the ticket".to_owned());
    }
    failures.extend(read("the worker", &shell, cx));
    gate.release();
    shell.until_ended(run, cx).await;

    // The record: the withdraw's row is listed, with its command.
    let listed = OperationDto {
        owes_only_index_hand_off: false,
        operation_id: Some(LISTED.to_owned()),
        family: OperationFamily::Remote,
        owner: OperationOwner::Repository,
        action: OperationAction::Close,
        state: "closing".to_owned(),
        completed_step: None,
        next_action: Some(OperationNextAction::Resume),
        item_id: Some(TICKET.to_owned()),
        key_id: None,
        worktree: None,
        updated_at: None,
        failure_code: None,
        failure_detail: None,
        attribution: OperationAttributionDto {
            command: Some("ticket withdraw-closure".to_owned()),
            ..Default::default()
        },
    };
    let list = OperationListDto {
        items: vec![listed],
        complete: true,
    };
    shell.backend.answer_pending(Some(list.clone()));
    shell.operations(cx).update(cx, |operations, _| {
        operations
            .locks_mut()
            .rows_read(&key(&root), &crate::desktop::services::ReadResult::Ok(list));
    });
    shell.run(cx);
    if lock(&shell, &root, cx)
        != LockState::Locked(crate::desktop::model::lifecycle_lock::LockSource::Record)
    {
        failures.push("the withdraw's row does not lock the ticket".to_owned());
    }
    failures.extend(read("the record", &shell, cx));
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// A withdraw whose context child stopped on its deleted shared branch,
/// offering the request again: the library's way out is Republish…, then
/// the same request (`SendAgain`), which `republish_buttons` follows by
/// sending the withdraw again.
fn child_on_a_deleted_branch(
    root: &std::path::Path,
) -> manyhands::results::Envelope<manyhands::repository::MutationDataDto> {
    let request = RequestId::new();
    super::outcome_canned_tests::answer(
        Action::Withdraw.command(),
        root,
        ResultCode::RemoteBranchDeleted,
        Outcome::Blocked,
        super::outcome_canned_tests::short_of_main(ItemDtoKind::Ticket, TICKET, vec![]),
        effects(false, false),
        vec![retry(request)],
        request,
    )
}

/// A withdraw's canned answer: `code` as `outcome`, with its data's
/// `recording` and `publication`, and `effects`.
fn withdraw_answer(
    root: &std::path::Path,
    code: ResultCode,
    outcome: Outcome,
    data: Option<manyhands::repository::MutationDataDto>,
    effects: manyhands::results::Effects,
    recovery: Vec<RecoveryAction>,
) -> manyhands::results::Envelope<manyhands::repository::MutationDataDto> {
    let mut envelope = branch_answer(
        root,
        ItemDtoKind::Ticket,
        code,
        outcome,
        data,
        effects,
        recovery,
    );
    envelope.command = Action::Withdraw.command().to_owned();
    envelope
}

/// The withdraw's own `ok`, shared.
fn shared_withdraw(
    root: &std::path::Path,
) -> manyhands::results::Envelope<manyhands::repository::MutationDataDto> {
    withdraw_answer(
        root,
        ResultCode::Ok,
        Outcome::Success,
        Some(closure(
            "withdraw",
            "withdrawn",
            Some("published"),
            true,
            false,
            Link::None,
            &[],
        )),
        effects(true, true),
        vec![],
    )
}

/// What the lifecycle dialog on screen reads: its stage, title and lines.
fn dialog_reads(shell: &Shell, cx: &mut TestAppContext) -> (Stage, Option<String>, Vec<String>) {
    (
        super::tests::dialog(cx).read_with(cx, |dialog, cx| dialog.stage(cx)),
        shell.label("lifecycle-title", cx),
        shell.rows("lifecycle-outcome", cx),
    )
}

/// K48 (S12, `reopen_as`, which the conflict sheet's close and the dialog's
/// follow-ups use): a finished withdraw opened again by `reopen_as` opens the
/// withdraw's dialog, at its Done stage, not a close's.
#[gpui_kit::test]
async fn a_withdraw_is_reopened_by_reopen_as(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (shell, root) = shell(cx, |fixture, root| {
        saved_ticket(fixture, root, "Closing", "")
    });
    shell.set_mode(true, cx);
    let id = finished(
        &shell,
        700,
        Action::Withdraw.intent(&root),
        RequestId::new(),
        shared_withdraw(&root),
        cx,
    );
    shell.set_mode(true, cx);
    let services = shell
        .workspace
        .read_with(cx, |workspace, _| workspace.services().clone());
    let request = shell
        .operations(cx)
        .read_with(cx, |operations, _| operations.request(id).cloned())
        .expect("the request is listed");
    let opened = shell.visual(cx).update(|window, cx| {
        let origin = cx.focus_handle();
        let heading = super::Heading {
            kind: ItemDtoKind::Ticket,
            short: super::short_id(TICKET),
            title: None,
            repository: "a".to_owned(),
            primary: Some("main".to_owned()),
            remote: Some(Some("origin".to_owned())),
        };
        super::reopen_as(&request, heading, origin, &services, window, cx).is_some()
    });
    assert!(opened, "reopen_as opens a withdraw's dialog");
    until_present(&shell, "lifecycle-ending", cx).await;
    assert_eq!(
        dialog_reads(&shell, cx),
        (
            Stage::Done,
            Some("Closure withdrawn".to_owned()),
            vec![PULL_REQUEST_STAYS_OPEN.to_owned()]
        )
    );
}

/// K54, K63 (S14, S17): a withdraw whose context child stopped on its deleted
/// branch offers Republish… by its ticket; the republish asks to republish the
/// ticket (`ItemRepublish`), and once it is done the withdraw it waited for
/// is sent again under its own request, which the dialog follows to its end.
#[gpui_kit::test]
async fn a_withdraw_on_a_deleted_branch_republishes_then_goes_on(cx: &mut TestAppContext) {
    use crate::desktop::view::operations::republish::tests::{republish_preview, republished};

    cx.executor().allow_parking();
    let (shell, root) = shell(cx, |fixture, root| {
        saved_ticket(fixture, root, "Closing", "")
    });
    asking(&shell, &root, Action::Withdraw, cx).await;
    let deleted = child_on_a_deleted_branch(&root);
    let run = confirmed_as(&shell, Action::Withdraw, deleted, cx).await;
    assert!(shell.present("lifecycle-republish", cx), "Republish…");

    shell
        .backend
        .answer_next_prepare("item republish", republish_preview(&shell, &root));
    shell.click("lifecycle-republish", cx);
    until_present(&shell, "confirm-ok", cx).await;
    shell
        .backend
        .answer_job(JobKind::ItemRepublish, republished());
    shell
        .backend
        .answer_job(JobKind::TicketWithdrawClosure, shared_withdraw(&root));
    shell.click("confirm-ok", cx);
    // The withdraw it waited for ends again, answered `ok`.
    shell
        .until(cx, move |operations| {
            operations.request(run).is_some_and(|request| {
                request.attempt == 2 && matches!(request.state, RequestState::Finished(..))
            })
        })
        .await;
    shell.run(cx);
    let republishes = shell.requests(cx, |request| {
        matches!(&request.intent, Intent::ItemRepublish { id, .. } if id.to_string() == TICKET)
    });
    assert_eq!(republishes.len(), 1, "the ticket was republished");
    assert_eq!(
        withdraws(&shell, cx),
        vec![run],
        "the same withdraw, sent again"
    );
    assert!(
        shell
            .requests(cx, |request| matches!(
                request.intent,
                Intent::TicketClose { .. }
            ))
            .is_empty(),
        "no close"
    );
    assert_eq!(
        dialog_reads(&shell, cx).1.as_deref(),
        Some("Closure withdrawn"),
        "the dialog follows it"
    );
}

/// K36 (S8, `lifecycle_operation`): a withdraw the worker does not hold (its
/// entry opened from Activity) that stopped on a deleted branch is waited for
/// by its Republish…; once the republish is done, the follow-on cannot send
/// the request again, so it resumes the operation the answer names, and no
/// close is sent.
#[gpui_kit::test]
async fn a_withdraw_s_republish_follow_on_resumes_its_operation(cx: &mut TestAppContext) {
    use crate::desktop::view::{
        activity_support::act,
        operations::{
            OPEN_LIFECYCLE,
            republish::tests::{republish_preview, republished},
        },
    };

    cx.executor().allow_parking();
    let (shell, root) = shell(cx, |fixture, root| {
        saved_ticket(fixture, root, "Closing", "")
    });
    shell.set_mode(true, cx);
    let id = finished(
        &shell,
        710,
        Action::Withdraw.intent(&root),
        RequestId::new(),
        child_on_a_deleted_branch(&root),
        cx,
    );
    shell.set_mode(true, cx);
    act(&shell, &RowKey::Request(id), OPEN_LIFECYCLE, cx);
    until_present(&shell, "lifecycle-republish", cx).await;
    shell
        .backend
        .answer_next_prepare("item republish", republish_preview(&shell, &root));
    shell.click("lifecycle-republish", cx);
    until_present(&shell, "confirm-ok", cx).await;
    shell
        .backend
        .answer_job(JobKind::ItemRepublish, republished());
    let mut resumed = branch_answer(
        &root,
        ItemDtoKind::Ticket,
        ResultCode::Ok,
        Outcome::Success,
        Some(closure(
            "withdraw",
            "withdrawn",
            Some("published"),
            true,
            false,
            Link::None,
            &[],
        )),
        effects(true, true),
        vec![],
    );
    resumed.command = "operation resume".to_owned();
    shell.backend.answer_job(JobKind::OperationResume, resumed);
    shell.click("confirm-ok", cx);
    let operation = OperationId::parse(LISTED).unwrap();
    shell
        .until(cx, move |operations| {
            operations.requests().iter().any(|request| {
                matches!(&request.intent, Intent::OperationResume { operation_id, .. }
                    if *operation_id == operation)
            })
        })
        .await;
    assert!(
        shell
            .requests(cx, |request| matches!(
                request.intent,
                Intent::TicketClose { .. }
            ))
            .is_empty(),
        "no close"
    );
    assert_eq!(withdraws(&shell, cx), vec![id], "no second withdraw");
}

/// K89 (S25): a withdraw's child conflict, reviewed from its dialog and
/// resolved, sends the withdraw again on the sheet's close, and the dialog
/// opens on it as the withdraw's (Closure withdrawn), never a close.
#[gpui_kit::test]
async fn closing_a_withdraw_s_conflict_sheet_sends_the_withdraw_again(cx: &mut TestAppContext) {
    use manyhands::repository::{
        ConflictNextAction, ConflictNextDto, MutationDataDto, SynchronizationConflictMutationDto,
        SynchronizationConflictType,
    };

    use crate::desktop::view::conflict::{
        answer_tests::applied,
        tests::{canned, canned_path},
    };

    const PARENT: &str = "01ARZ3NDEKTSV4RRFFQ69G5FY9";
    cx.executor().allow_parking();
    let (shell, root) = shell(cx, |fixture, root| {
        saved_ticket(fixture, root, "Closing", "")
    });
    asking(&shell, &root, Action::Withdraw, cx).await;
    let stopped = withdraw_answer(
        &root,
        ResultCode::RecoveryRequired,
        Outcome::Partial,
        Some(MutationDataDto::SynchronizationConflict(
            SynchronizationConflictMutationDto {
                r#type: SynchronizationConflictType::SynchronizationConflict,
                conflict: ConflictNextDto {
                    operation_id: PARENT.to_owned(),
                    next_action: ConflictNextAction::Resolve,
                },
            },
        )),
        effects(false, false),
        vec![retry(RequestId::new())],
    );
    let run = confirmed_as(&shell, Action::Withdraw, stopped, cx).await;
    // The sheet reads the withdraw's own operation: the way out names it.
    shell.backend.answer_next_conflict_read(canned(
        OperationId::parse(LISTED).unwrap(),
        vec![canned_path(TICKET, '1')],
    ));
    shell.click("lifecycle-resolve-conflict", cx);
    until_present(&shell, "conflict-save", cx).await;
    assert_eq!(
        shell.label("conflict-note", cx).as_deref(),
        Some("Saving lets the withdrawal continue.")
    );
    shell.click(("conflict-keep-mine", 0usize), cx);
    shell
        .backend
        .answer_job(JobKind::ConflictResolve, applied());
    shell
        .backend
        .answer_job(JobKind::TicketWithdrawClosure, shared_withdraw(&root));
    shell.click("conflict-save", cx);
    shell
        .until(cx, move |operations| {
            operations.request(run).is_some_and(|request| {
                request.attempt == 2 && matches!(request.state, RequestState::Finished(..))
            })
        })
        .await;
    until_present(&shell, "lifecycle-ending", cx).await;
    assert_eq!(withdraws(&shell, cx), vec![run], "the withdraw, sent again");
    assert!(
        shell
            .requests(cx, |request| matches!(
                request.intent,
                Intent::TicketClose { .. }
            ))
            .is_empty(),
        "no close"
    );
    assert_eq!(
        dialog_reads(&shell, cx),
        (
            Stage::Done,
            Some("Closure withdrawn".to_owned()),
            vec![PULL_REQUEST_STAYS_OPEN.to_owned()]
        ),
        "the dialog is the withdraw's"
    );
}
