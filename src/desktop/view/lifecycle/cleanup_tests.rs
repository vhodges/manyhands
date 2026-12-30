//! Task 11, Clean up… (design Part I items 3 and 4, Part F; Part K, K180 and
//! K181): a closed ticket's cleanup, submitted from the header, and a ticket's
//! and a document's whole life in one test: the run, a resume of it and a
//! resend of it after a restart, each read in the dialog, Activity, the lock's
//! words where they are shown and the item read again.
//!
//! A closed ticket with an active context and a merged document need an
//! upstream merge that no fixture has, so the tab is shown the closed read as
//! the header tests show theirs (`show_closed`); every answer is canned, built
//! from library types, and nothing is asserted of the repository.

use std::path::Path;

use gpui_kit::TestAppContext;
use manyhands::{
    repository::{
        ItemDtoKind, Mutation, MutationDataDto, OperationAction, OperationAttributionDto,
        OperationDto, OperationFamily, OperationId, OperationListDto, OperationNextAction,
        OperationOwner, PrepareDataDto, RequestId, TicketCloseInput,
    },
    results::{Envelope, Outcome, RecoveryAction, RecoveryActionKind, ResultCode},
};

use super::{
    outcome_canned_tests::{
        Action, BRANCH, branch_answer, canned_prepare, details, effects, finished,
        follow_resume_of, open_cleanup, target,
    },
    stages::Stage,
    tests::{DOCUMENT, TICKET, open, saved_ticket, shell, shown, until_present},
};
use crate::desktop::{
    lifecycle_places_tests::cleaned,
    model::{
        activity::rows::{RowKey, Target},
        lifecycle_lock::{LockSource, LockState},
        navigation::Pane,
        polling::{Answer, AttemptTarget, Clock, Disposition, PollAttempt, TargetKind},
    },
    services::{
        JobKind, ReadKind, ReadResult,
        requests::{DesktopRequestId, Intent, Lane, RequestState},
    },
    test_support::{
        drafts::{held, store_draft},
        fixtures::{Fixture, item_id},
    },
    view::{
        activity_support::{act, refresh, row},
        drafts::row_id,
        harness::{Shell, key},
        item::LIFECYCLE_ACTION,
        settings::polling_support::Rig,
    },
};

const CLEANING_UP: &str = "Cleaning up\u{2026}";
const LISTED: &str = "01ARZ3NDEKTSV4RRFFQ69G5FY1";
const REMOVED: &str = "Removed the copy on this computer.";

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

/// The requests of the cleanup in `shell`, oldest first.
fn cleanups(shell: &Shell, cx: &mut TestAppContext) -> Vec<DesktopRequestId> {
    let mut sent = shell.requests(cx, |request| {
        matches!(request.intent, Intent::ContextCleanup { .. })
    });
    sent.sort_by_key(|id| id.0);
    sent
}

/// The ticket tab shows the ticket as closed, with its context still active,
/// which the library reads for a ticket whose closure merged and whose
/// working copy is still on this computer: the header then offers Clean up….
fn show_closed(shell: &Shell, root: &Path, cx: &mut TestAppContext) {
    use manyhands::repository::{ClosureDto, ClosurePublication, ClosureState, ItemContextKind};

    use crate::desktop::model::item::ItemReads;

    let mut item = shown(shell, root, TICKET);
    item.closure = Some(ClosureDto {
        state: ClosureState::Closed,
        closed_at: Some("2026-11-29T10:00:00Z".to_owned()),
        closed_by: Some("Ada <ada@example.invalid>".to_owned()),
        merged_at: Some("2026-11-29T11:00:00Z".to_owned()),
        publication: Some(ClosurePublication::Published),
    });
    item.context.kind = ItemContextKind::Active;
    super::tests::pane(shell, cx).update(cx, |pane, cx| {
        let stamp = pane.model.reload();
        assert!(pane.model.apply_reads(
            stamp,
            ItemReads {
                item: ReadResult::Ok(item),
                comments: None,
                dependents: None,
                children: None,
                parent: None,
            },
        ));
        cx.notify();
    });
    shell.run(cx);
}

/// The cleanup `action` sends, answered `ok`: the branch on the remote
/// deleted and the copy removed. `published` says whether its effects report
/// the primary shared, which no real cleanup's do: a cleanup shares nothing
/// whatever its effects say (LP9).
fn cleaned_up(root: &Path, action: Action, published: bool) -> Envelope<MutationDataDto> {
    let (kind, item) = match action.kind() {
        ItemDtoKind::Ticket => ("ticket", TICKET),
        ItemDtoKind::Document => ("document", DOCUMENT),
    };
    let mut envelope = branch_answer(
        root,
        action.kind(),
        ResultCode::Ok,
        Outcome::Success,
        Some(cleaned(kind, item, Some("deleted"), None)),
        effects(false, published),
        vec![],
    );
    envelope.command = action.command().to_owned();
    // A cleanup is placed on the primary branch, so its scope names that.
    envelope.scope.branch = Some("main".to_owned());
    envelope
}

/// What the lifecycle dialog on screen reads: its stage, title and lines.
fn dialog_reads(shell: &Shell, cx: &mut TestAppContext) -> (Stage, Option<String>, Vec<String>) {
    (
        super::tests::dialog(cx).read_with(cx, |dialog, cx| dialog.stage(cx)),
        shell.label("lifecycle-title", cx),
        shell.rows("lifecycle-outcome", cx),
    )
}

/// The cleanup the header submits, from a closed ticket whose context is
/// still active, once the rows are read: Clean up… opens the dialog on a
/// canned preview, and Confirm sends `ContextCleanup` of the ticket, naming
/// its kind, confirmed, and no close.
#[gpui_kit::test]
async fn clean_up_submits_context_cleanup(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (shell, root) = shell(cx, |fixture, root| {
        saved_ticket(fixture, root, "Merged", "")
    });
    shell.backend.answer_next_prepare(
        Action::Cleanup.command(),
        canned_prepare(
            &shell,
            &root,
            ItemDtoKind::Ticket,
            details(&root, Action::Cleanup),
        ),
    );
    open(&shell, target(ItemDtoKind::Ticket, &root), cx);
    shell.set_mode(true, cx);
    show_closed(&shell, &root, cx);
    assert_eq!(
        shell.label(LIFECYCLE_ACTION, cx).as_deref(),
        Some("Clean up\u{2026}")
    );
    shell.click(LIFECYCLE_ACTION, cx);
    until_present(&shell, "lifecycle-confirm", cx).await;
    assert_eq!(
        shell.label("lifecycle-confirm", cx).as_deref(),
        Some("Clean up"),
        "Confirm names the request"
    );
    shell.backend.answer_job(
        JobKind::ContextCleanup,
        cleaned_up(&root, Action::Cleanup, false),
    );
    shell.click("lifecycle-confirm", cx);
    let sent = cleanups(&shell, cx);
    assert_eq!(sent.len(), 1, "one cleanup was sent");
    let request = shell
        .operations(cx)
        .read_with(cx, |operations, _| operations.request(sent[0]).cloned())
        .expect("the request is listed");
    assert!(
        matches!(&request.intent, Intent::ContextCleanup { root: asked, id, kind }
            if *asked == root && id.to_string() == TICKET && *kind == ItemDtoKind::Ticket),
        "the cleanup of the ticket"
    );
    assert!(request.confirmation.is_some(), "confirmed");
    assert!(
        shell
            .requests(cx, |request| matches!(
                request.intent,
                Intent::TicketClose { .. } | Intent::TicketWithdrawClosure { .. }
            ))
            .is_empty(),
        "no close or withdraw was sent"
    );
    shell.until_ended(sent[0], cx).await;
    shell.run(cx);
    assert_eq!(
        dialog_reads(&shell, cx),
        (
            Stage::Done,
            Some("Cleaned up".to_owned()),
            vec![format!("Deleted {BRANCH} on origin."), REMOVED.to_owned()]
        )
    );
}

/// Part I item 4, K149: a poll that reported a ticket and a document `merged`
/// offers Clean up… for each in Activity, and the offer opens Task 11's
/// dialog on a cleanup of that item, not of another, whose Confirm sends
/// `ContextCleanup` of it, confirmed, naming its kind; nothing else is sent.
/// Every answer is canned (the preview and the job), and the poll is the
/// schedule's own, applied by hand, so nothing reaches a network and nothing
/// waits on a clock.
#[gpui_kit::test]
async fn clean_up_from_activity_opens_the_dialog(cx: &mut TestAppContext) {
    use manyhands::repository::DocumentPromoteInput;

    cx.executor().allow_parking();
    let fixture = Fixture::new();
    let root = fixture.create_repository("a");
    saved_ticket(&fixture, &root, "Merged", "");
    super::privacy_promote_tests::saved_document(&fixture, &root);
    fixture.refresh(&root);
    let prepared = |action: Action| {
        let mutation = match action.kind() {
            ItemDtoKind::Ticket => Mutation::TicketClose(TicketCloseInput {
                root: root.clone(),
                id: item_id(TICKET),
            }),
            ItemDtoKind::Document => Mutation::DocumentPromote(DocumentPromoteInput {
                root: root.clone(),
                id: item_id(DOCUMENT),
            }),
        };
        let mut prepared = fixture.service().prepare(&mutation);
        let Some(PrepareDataDto::Preview(preview)) = prepared.data.as_mut() else {
            panic!("the real prepare is ready");
        };
        preview.details = details(&root, action);
        prepared
    };
    let (ticket_prepared, document_prepared) =
        (prepared(Action::Cleanup), prepared(Action::CleanupDocument));
    // Paused, with polling on and the clock moved by hand, so that the
    // scheduler hears the requests and no poll replaces what the test reports.
    fixture.publish_over_ssh(&root);
    fixture.pause_polling(&root);
    let rig = Rig::over(fixture, vec![root.clone()], cx);
    let _ = rig.services.clone().with_polling();
    rig.policy(
        0,
        crate::desktop::model::polling::Policy {
            paused: true,
            ..crate::desktop::view::settings::polling_support::policy()
        },
        cx,
    );
    let shell = &rig.shell;
    shell.set_mode(true, cx);
    // The repository's lifecycle rows were read, and none is listed.
    shell.operations(cx).update(cx, |operations, cx| {
        let stamp = operations.load_pending(key(&root));
        let listed = ReadResult::Ok(OperationListDto {
            items: Vec::new(),
            complete: true,
        });
        assert!(operations.apply_pending(stamp, listed));
        cx.notify();
    });
    // The poll reported both `merged`.
    let now = rig.clock.now();
    let reported = |item: &str, kind| AttemptTarget {
        item_id: Some(item_id(item)),
        kind: Some(kind),
        disposition: Disposition::Merged,
        main: false,
    };
    let attempt = PollAttempt {
        root: key(&root),
        operation: OperationId::new(),
        answer: Answer::Completed,
        completed_at: Some(now.utc),
        next_eligible_at: Some(now.utc + time::Duration::seconds(300)),
        targets: vec![
            reported(TICKET, TargetKind::Ticket),
            reported(DOCUMENT, TargetKind::Document),
        ],
        index_pending: false,
    };
    // LP6, before any request exists to touch an item: once the lists have
    // shown when the ticket and the document changed (selecting the repository
    // reads both), an attempt that completed before that offers neither, and
    // one that completed after offers both. Only Activity's `changed` decides,
    // so this is where the lists' time reaches the rows. The last attempt is
    // the one the rest of the test runs on.
    shell.click(("repo-row", 0usize), cx);
    shell.use_list(Pane::Tickets, cx);
    let changed = shell
        .workspace
        .read_with(cx, |workspace, _| {
            workspace.changed_at(&key(&root), &item_id(TICKET))
        })
        .expect("the list showed when the ticket changed");
    for (completed, offered) in [
        (changed - time::Duration::hours(1), false),
        (changed + time::Duration::hours(1), true),
        (now.utc, true),
    ] {
        let attempt = PollAttempt {
            completed_at: Some(completed),
            ..attempt.clone()
        };
        rig.services.scheduler().update(cx, |scheduler, cx| {
            scheduler.schedule_mut().after(&now, &attempt);
            cx.notify();
        });
        shell.run(cx);
        refresh(shell, cx);
        for item in [TICKET, DOCUMENT] {
            let offer = RowKey::CleanupOffer {
                root: key(&root),
                item: item_id(item),
            };
            assert_eq!(
                row(shell, &offer, cx).is_some(),
                offered,
                "{item}: an attempt completed at {completed}, the list showed it changed at \
                 {changed}"
            );
        }
    }

    for (action, item, prepared) in [
        (Action::Cleanup, TICKET, ticket_prepared),
        (Action::CleanupDocument, DOCUMENT, document_prepared),
    ] {
        let offer = RowKey::CleanupOffer {
            root: key(&root),
            item: item_id(item),
        };
        let shown = row(shell, &offer, cx).unwrap_or_else(|| panic!("{action:?}: no offer"));
        assert_eq!(
            shown.row.button.as_ref().map(|offer| offer.label.as_str()),
            Some("Clean up\u{2026}"),
            "{action:?}: the offer's button"
        );
        let before = cleanups(shell, cx).len();
        shell
            .backend
            .answer_next_prepare(action.command(), prepared);
        act(shell, &offer, "Clean up\u{2026}", cx);
        until_present(shell, "lifecycle-confirm", cx).await;
        assert_eq!(
            shell.label("lifecycle-confirm", cx).as_deref(),
            Some("Clean up"),
            "{action:?}: the dialog is the cleanup's"
        );
        assert_eq!(
            cleanups(shell, cx).len(),
            before,
            "{action:?}: opening it sent nothing"
        );
        shell
            .backend
            .answer_job(JobKind::ContextCleanup, cleaned_up(&root, action, false));
        // Time passes before the person confirms: the request is heard after
        // the attempt completed.
        rig.clock.advance(std::time::Duration::from_secs(1));
        shell.click("lifecycle-confirm", cx);
        let sent = cleanups(shell, cx);
        assert_eq!(sent.len(), before + 1, "{action:?}: one cleanup was sent");
        let last = *sent.last().expect("a cleanup");
        let request = shell
            .operations(cx)
            .read_with(cx, |operations, _| operations.request(last).cloned())
            .expect("the request is listed");
        assert!(
            matches!(&request.intent, Intent::ContextCleanup { root: asked, id, kind }
                if *asked == root && id.to_string() == item && *kind == action.kind()),
            "{action:?}: the cleanup of the item the offer is for"
        );
        assert!(request.confirmation.is_some(), "{action:?}: confirmed");
        shell.until_ended(last, cx).await;
        shell.run(cx);
        shell.keys("escape", cx);
        // LP6: the request the scheduler heard after the attempt completed
        // takes the item's offer away, until a later attempt reports it.
        refresh(shell, cx);
        assert!(
            row(shell, &offer, cx).is_none(),
            "{action:?}: its offer is left out once it was asked to clean up"
        );
    }
    assert!(
        shell
            .requests(cx, |request| matches!(
                request.intent,
                Intent::TicketClose { .. }
                    | Intent::DocumentPromote { .. }
                    | Intent::TicketWithdrawClosure { .. }
                    | Intent::ContextRetire { .. }
            ))
            .is_empty(),
        "no close, approval, withdraw or retirement was sent"
    );
}

/// LP6 at the workspace (Table K place S45): an offer is left out while a
/// retirement of its item is queued or running in the worker, and is offered
/// again once it has ended. Polling is off, so the scheduler hears no request
/// and the request's touch does not leave the offer out: only the retirement
/// the worker holds does. The retirement is held at its job and answered by a
/// canned answer, and no clock moves.
#[gpui_kit::test]
async fn a_retirement_in_the_worker_leaves_out_the_offer(cx: &mut TestAppContext) {
    use manyhands::repository::{AuthoringKind, ContextRetirementState, RetirementRemoval};

    cx.executor().allow_parking();
    let fixture = Fixture::new();
    let root = fixture.create_repository("a");
    saved_ticket(&fixture, &root, "Merged", "");
    fixture.refresh(&root);
    let rig = Rig::over(fixture, vec![root.clone()], cx);
    let shell = &rig.shell;
    rig.schedule(0, cx);
    shell.operations(cx).update(cx, |operations, cx| {
        let stamp = operations.load_pending(key(&root));
        let listed = ReadResult::Ok(OperationListDto {
            items: Vec::new(),
            complete: true,
        });
        assert!(operations.apply_pending(stamp, listed));
        cx.notify();
    });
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
            disposition: Disposition::Merged,
            main: false,
        }],
        index_pending: false,
    };
    rig.services.scheduler().update(cx, |scheduler, cx| {
        scheduler.schedule_mut().after(&now, &attempt);
        cx.notify();
    });
    shell.run(cx);
    refresh(shell, cx);
    let offer = RowKey::CleanupOffer {
        root: key(&root),
        item: item_id(TICKET),
    };
    assert!(row(shell, &offer, cx).is_some(), "offered before");

    let held = shell.backend.hold_job(JobKind::ContextRetire);
    shell.backend.answer_job(
        JobKind::ContextRetire,
        crate::desktop::test_support::retire::answer(
            ContextRetirementState::Retired,
            ResultCode::Ok,
            RetirementRemoval::Observed,
        ),
    );
    let job = rig.services.worker().submit(
        Intent::ContextRetire {
            root: root.clone(),
            kind: AuthoringKind::Ticket,
            id: item_id(TICKET),
        },
        Lane::Background,
        None,
        None,
    );
    held.wait_reached();
    shell.run(cx);
    refresh(shell, cx);
    assert!(
        row(shell, &offer, cx).is_none(),
        "a retirement of the item runs, so it is not offered"
    );
    held.release();
    shell.until_ended(job, cx).await;
    shell.run(cx);
    refresh(shell, cx);
    assert!(
        row(shell, &offer, cx).is_some(),
        "the retirement ended, and the offer is back"
    );
}

/// What one cleanup's whole life reads at each phase: for `action`, a ticket's
/// or a document's cleanup.
///
/// The Drafts page lists a draft only while no tab of its item holds it, so
/// its words are read by `a_cleanup_says_cleaning_up_in_the_drafts_row`,
/// beside this.
async fn cleanup_lifecycle(
    rig: &Rig,
    root: &Path,
    action: Action,
    prepared: Envelope<PrepareDataDto>,
    cx: &mut TestAppContext,
) -> Vec<String> {
    let shell = &rig.shell;
    let kind = action.kind();
    let (item, unshared_kind, operation_action) = match kind {
        ItemDtoKind::Ticket => (TICKET, TargetKind::Ticket, OperationAction::Close),
        ItemDtoKind::Document => (DOCUMENT, TargetKind::Document, OperationAction::Promote),
    };
    let who = format!("{action:?}");
    let mut failures: Vec<String> = Vec::new();

    // The item is unshared, as a poll that found it unpublished leaves it, so
    // that Activity has its row; a cleanup shares nothing, so it stays so.
    let seed_unshared = |cx: &mut TestAppContext| {
        // Each answer is timed when heard: the hand-moved clock moves on, so
        // that no two are heard at one instant.
        rig.clock.advance(std::time::Duration::from_secs(1));
        let now = rig.clock.now();
        let attempt = PollAttempt {
            root: key(root),
            operation: OperationId::new(),
            answer: Answer::Completed,
            completed_at: Some(now.utc),
            next_eligible_at: Some(now.utc + time::Duration::seconds(300)),
            targets: vec![AttemptTarget {
                item_id: Some(item_id(item)),
                kind: Some(unshared_kind),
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
    let unshared = RowKey::Unshared {
        root: key(root),
        target: Target::Item(item_id(item)),
    };
    let is_unshared = |cx: &mut TestAppContext| {
        shell.run(cx);
        refresh(shell, cx);
        row(shell, &unshared, cx).is_some()
    };
    // The lock's words at the tab (its pill, or its dialog's refusal note) and
    // in Activity's unshared row. A closed ticket's tab draws no control that
    // waits for the lock, so while only the dialog holds it the tab has
    // nothing to say: the words are read at their source (`at_source`).
    let root_text = root.to_str().expect("a UTF-8 root").to_owned();
    let tab_and_activity = |phase: &str, at_source: bool, cx: &mut TestAppContext| -> Vec<String> {
        shell.run(cx);
        let mut failures = Vec::new();
        if at_source {
            let (state, held) = cx.read(|app| {
                (
                    rig.services.lifecycle_lock(&root_text, item, app),
                    rig.services.lock_held(&root_text, item, app),
                )
            });
            let words = crate::desktop::view::item::lock_words_of(kind, held);
            if words != CLEANING_UP || state != LockState::Locked(LockSource::Dialog) {
                failures.push(format!(
                    "{who} {phase}: the dialog's lock reads {words:?}, {state:?}"
                ));
            }
        } else {
            let words = if shell.present("item-locked-note", cx) {
                shell.label("item-locked-note", cx)
            } else {
                shell.label("item-pill", cx)
            };
            if words.as_deref() != Some(CLEANING_UP) {
                failures.push(format!("{who} {phase}: the tab says {words:?}"));
            }
        }
        refresh(shell, cx);
        let says = row(shell, &unshared, cx)
            .is_some_and(|row| row.row.detail.iter().any(|line| line == CLEANING_UP));
        if !says {
            failures.push(format!(
                "{who} {phase}: Activity's unshared row does not say it"
            ));
        }
        failures
    };
    let item_reads = || shell.backend.reads_seen(ReadKind::Item);
    let done = |remote: &str| {
        (
            Stage::Done,
            Some("Cleaned up".to_owned()),
            vec![
                format!("Deleted the branch on {remote}."),
                REMOVED.to_owned(),
            ],
        )
    };
    // The cleanup's row in Activity: the title, and the lines it describes.
    let described = |cx: &mut TestAppContext, id: DesktopRequestId| {
        refresh(shell, cx);
        row(shell, &RowKey::Request(id), cx)
            .map(|row| (row.row.title.clone(), row.row.description.clone()))
    };
    let lines_ok = |description: &Option<String>| {
        description.as_deref().is_some_and(|text| {
            text.starts_with("Deleted the branch on ") && text.ends_with(REMOVED)
        })
    };

    open(shell, target(kind, root), cx);
    shell.set_mode(true, cx);
    seed_unshared(cx);
    let mut reads = item_reads();

    // 1. Submitted: a ticket's header offers Clean up…; a document's is never
    // offered, so its dialog opens as Activity's offer opens it (Task 12).
    // The dialog holds the lock while it asks.
    shell
        .backend
        .answer_next_prepare(action.command(), prepared);
    if kind == ItemDtoKind::Ticket {
        show_closed(shell, root, cx);
        let header = shell.label(LIFECYCLE_ACTION, cx);
        if header.as_deref() != Some("Clean up\u{2026}") {
            failures.push(format!("{who} 1 the header reads {header:?}"));
        }
        shell.click(LIFECYCLE_ACTION, cx);
    } else {
        let header = shell.label(LIFECYCLE_ACTION, cx);
        if header.as_deref() == Some("Clean up\u{2026}") {
            failures.push(format!("{who} 1 a document's header offers Clean up…"));
        }
        open_cleanup(shell, root, action, cx);
    }
    until_present(shell, "lifecycle-confirm", cx).await;
    let asked = shell.label("lifecycle-title", cx);
    let ask = crate::desktop::model::activity::copy::clean_up_title(&super::short_id(item));
    if asked.as_deref() != Some(ask.as_str()) {
        failures.push(format!("{who} 1 the dialog asks {asked:?}"));
    }
    failures.extend(tab_and_activity(
        "1 asking",
        kind == ItemDtoKind::Ticket,
        cx,
    ));

    // 2. Answered: the run is held at its library call (Running); its lock
    // is the worker's once the dialog is hidden.
    let gate = shell.backend.hold_job(JobKind::ContextCleanup);
    shell
        .backend
        .answer_job(JobKind::ContextCleanup, cleaned_up(root, action, true));
    shell.click("lifecycle-confirm", cx);
    until_present(shell, "lifecycle-stop", cx).await;
    let found = (
        shell.label("lifecycle-title", cx),
        shell.rows("lifecycle-step", cx),
    );
    let want = (
        Some(CLEANING_UP.to_owned()),
        vec![format!(
            "Delete {BRANCH} on origin and remove the copy on this computer"
        )],
    );
    if found != want {
        failures.push(format!("{who} 2 running: the dialog reads {found:?}"));
    }
    failures.extend(tab_and_activity("2 running", false, cx));
    let Some(&run) = cleanups(shell, cx).last() else {
        panic!("Confirm sent the cleanup");
    };
    let title = described(cx, run).map(|(title, _)| title);
    if !title
        .as_deref()
        .is_some_and(|title| title.starts_with("Cleaning up"))
    {
        failures.push(format!("{who} 2 running: Activity's row reads {title:?}"));
    }
    // Escape hides the dialog; the run goes on, locking by the worker.
    shell.keys("escape", cx);
    shell.run(cx);
    failures.extend(tab_and_activity("2 running, hidden", false, cx));
    gate.release();
    shell.until_ended(run, cx).await;
    shell.run(cx);
    // The dialog, opened again on the finished run, is at its Done stage, in
    // the cleanup's words: it holds no preview, so it names the branch no
    // more.
    let services = shell
        .workspace
        .read_with(cx, |workspace, _| workspace.services().clone());
    let request = shell
        .operations(cx)
        .read_with(cx, |operations, _| operations.request(run).cloned())
        .expect("the cleanup is listed");
    shell.visual(cx).update(|window, cx| {
        let origin = cx.focus_handle();
        let heading = super::Heading {
            kind,
            short: super::short_id(item),
            title: None,
            repository: "a".to_owned(),
            primary: Some("main".to_owned()),
            remote: Some(Some("origin".to_owned())),
        };
        super::reopen_as(&request, heading, origin, &services, window, cx);
    });
    until_present(shell, "lifecycle-ending", cx).await;
    let found = dialog_reads(shell, cx);
    if found != done("origin") {
        failures.push(format!("{who} 2 answered: the dialog reads {found:?}"));
    }
    shell.keys("escape", cx);
    shell.run(cx);
    // K178: the item is read again.
    if item_reads() <= reads {
        failures.push(format!("{who} 2 answered: the item was not read again"));
    }
    reads = item_reads();
    let answered = described(cx, run);
    if !answered.as_ref().is_some_and(|(title, description)| {
        title.starts_with("Cleaned up") && lines_ok(description)
    }) {
        failures.push(format!(
            "{who} 2 answered: Activity's row reads {answered:?}"
        ));
    }
    // K173: a cleanup shares nothing, whatever its effects say, so the
    // item's unshared row stays.
    if !is_unshared(cx) {
        failures.push(format!(
            "{who} 2 answered: the cleanup cleared the item's unshared row (K173)"
        ));
    }

    // 3. Answered again, to an `OperationResume` of the cleanup's row: the
    // row is listed with its command, so the resume is the cleanup's by verb;
    // its answer is a cleanup's data.
    let operation = OperationId::parse(LISTED).unwrap();
    let listed = OperationDto {
        owes_only_index_hand_off: false,
        operation_id: Some(LISTED.to_owned()),
        family: OperationFamily::Remote,
        owner: OperationOwner::Repository,
        action: operation_action,
        state: "cleaning_up".to_owned(),
        completed_step: None,
        next_action: Some(OperationNextAction::Resume),
        item_id: Some(item.to_owned()),
        key_id: None,
        worktree: None,
        updated_at: None,
        failure_code: None,
        failure_detail: None,
        attribution: OperationAttributionDto {
            command: Some("context cleanup".to_owned()),
            ..Default::default()
        },
    };
    // The resume settled its row, and the list no longer holds it: what
    // Activity says of the resumed row comes from the answer alone.
    let unlist = |cx: &mut TestAppContext| -> bool {
        let empty = OperationListDto {
            items: vec![],
            complete: true,
        };
        shell.backend.answer_pending(Some(empty.clone()));
        shell.operations(cx).update(cx, |operations, _| {
            let stamp = operations.load_pending(key(root));
            operations.apply_pending(stamp, ReadResult::Ok(empty.clone()));
            operations
                .locks_mut()
                .rows_read(&key(root), &ReadResult::Ok(empty));
        });
        shell.run(cx);
        shell.operations(cx).read_with(cx, |operations, _| {
            operations.locks().item_of(&root_text, LISTED).is_none()
        })
    };
    let seed = |cx: &mut TestAppContext| {
        let list = OperationListDto {
            items: vec![listed.clone()],
            complete: true,
        };
        shell.backend.answer_pending(Some(list.clone()));
        shell.operations(cx).update(cx, |operations, _| {
            let stamp = operations.load_pending(key(root));
            operations.apply_pending(stamp, ReadResult::Ok(list.clone()));
            operations
                .locks_mut()
                .rows_read(&key(root), &ReadResult::Ok(list));
        });
    };
    seed(cx);
    let resumed = {
        let mut envelope = cleaned_up(root, action, true);
        envelope.command = "operation resume".to_owned();
        envelope
    };
    let gate = shell.backend.hold_job(JobKind::OperationResume);
    shell.backend.answer_job(JobKind::OperationResume, resumed);
    let resume = rig.services.worker().submit(
        Intent::OperationResume {
            root: root.to_path_buf(),
            operation_id: operation,
        },
        Lane::User,
        None,
        None,
    );
    until_running(shell, resume, cx).await;
    failures.extend(tab_and_activity("3 resuming", false, cx));
    gate.release();
    shell.until_ended(resume, cx).await;
    shell.run(cx);
    if item_reads() <= reads {
        failures.push(format!("{who} 3 resumed: the item was not read again"));
    }
    reads = item_reads();
    // The resumed row says what the answer says (K33), in the cleanup's
    // words, with its lifecycle row gone from the list: the answer's data
    // names the path (Ruling 9-4).
    if !unlist(cx) {
        failures.push(format!(
            "{who} 3 resumed: the lifecycle row is still listed"
        ));
    }
    let after_resume = described(cx, resume);
    if !after_resume
        .as_ref()
        .is_some_and(|(_, description)| lines_ok(description))
    {
        failures.push(format!(
            "{who} 3 resumed: Activity's row reads {after_resume:?}"
        ));
    }
    // The dialog follows the resume, as the row's Resume opens it (K52).
    follow_resume_of(shell, root, action, resume, cx);
    until_present(shell, "lifecycle-title", cx).await;
    shell.run(cx);
    let found = dialog_reads(shell, cx);
    if found != done("the remote") {
        failures.push(format!("{who} 3 resumed: the dialog reads {found:?}"));
    }
    shell.keys("escape", cx);
    shell.run(cx);
    if !is_unshared(cx) {
        failures.push(format!(
            "{who} 3 resumed: the resume cleared the item's unshared row (K174)"
        ));
    }

    // 4. Resent after a restart: a resume answered `original_request_required`
    // names the request that holds the operation, which this session never
    // had; the cleanup is rebuilt from the row's verb and sent again under
    // that request, not a close or a promote (K113, R-42).
    let named = RequestId::new();
    let refused = {
        let mut envelope = branch_answer(
            root,
            kind,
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
    seed(cx);
    let before = cleanups(shell, cx).len();
    let gate = shell.backend.hold_job(JobKind::ContextCleanup);
    shell.backend.answer_job(JobKind::OperationResume, refused);
    shell
        .backend
        .answer_job(JobKind::ContextCleanup, cleaned_up(root, action, true));
    let resume = rig.services.worker().submit(
        Intent::OperationResume {
            root: root.to_path_buf(),
            operation_id: operation,
        },
        Lane::User,
        None,
        None,
    );
    shell
        .until(cx, move |operations| {
            operations.requests().iter().any(|request| {
                matches!(request.intent, Intent::ContextCleanup { .. })
                    && request.request_id == named
                    && matches!(request.state, RequestState::Running { .. })
            })
        })
        .await;
    let after = cleanups(shell, cx);
    if after.len() != before + 1 {
        failures.push(format!(
            "{who} 4 resent: {} cleanups, expected {}",
            after.len(),
            before + 1
        ));
    }
    let rebuilt = after.last().and_then(|id| {
        shell
            .operations(cx)
            .read_with(cx, |operations, _| operations.request(*id).cloned())
    });
    match &rebuilt {
        Some(request) if request.request_id == named => {
            if !matches!(&request.intent, Intent::ContextCleanup { id, kind: asked, .. }
                if id.to_string() == item && *asked == kind)
            {
                failures.push(format!("{who} 4 resent: not the item's cleanup"));
            }
        }
        _ => failures.push(format!(
            "{who} 4 resent: not under the request the answer names"
        )),
    }
    if !shell
        .requests(cx, |request| {
            matches!(
                request.intent,
                Intent::TicketClose { .. } | Intent::DocumentPromote { .. }
            )
        })
        .is_empty()
    {
        failures.push(format!("{who} 4 resent: a close or a promote was sent"));
    }
    failures.extend(tab_and_activity("4 resent", false, cx));
    gate.release();
    if let Some(&last) = after.last() {
        shell.until_ended(last, cx).await;
    }
    shell.until_ended(resume, cx).await;
    shell.run(cx);
    if item_reads() <= reads {
        failures.push(format!("{who} 4 resent: the item was not read again"));
    }
    let resent_row = after.last().and_then(|id| described(cx, *id));
    if !resent_row.as_ref().is_some_and(|(title, description)| {
        title.starts_with("Cleaned up") && lines_ok(description)
    }) {
        failures.push(format!(
            "{who} 4 resent: Activity's row reads {resent_row:?}"
        ));
    }
    // The dialog follows the resume to the cleanup it sent again.
    follow_resume_of(shell, root, action, resume, cx);
    until_present(shell, "lifecycle-title", cx).await;
    shell.run(cx);
    let found = dialog_reads(shell, cx);
    if found != done("the remote") {
        failures.push(format!("{who} 4 resent: the dialog reads {found:?}"));
    }
    shell.keys("escape", cx);
    shell.run(cx);

    // 5. LP9 on its own: a cleanup that committed and did not publish, and
    // a resume that published, are heard as nothing: the item reads as it
    // did, shared with no unshared row.
    let unshared_before = is_unshared(cx);
    let mut committed = cleaned_up(root, action, false);
    committed.effects = effects(true, false);
    shell.backend.answer_job(JobKind::ContextCleanup, committed);
    rig.clock.advance(std::time::Duration::from_secs(1));
    let sent = rig.services.worker().submit(
        Intent::ContextCleanup {
            root: root.to_path_buf(),
            id: item_id(item),
            kind,
        },
        Lane::User,
        None,
        None,
    );
    shell.until_ended(sent, cx).await;
    if is_unshared(cx) != unshared_before {
        failures.push(format!(
            "{who} 5 committed, not published: the cleanup was heard (K173)"
        ));
    }
    failures
}

/// K180, K181, Ruling 6b-3: a ticket's cleanup and a document's, each
/// submitted, answered, answered again to an `OperationResume` of it, and
/// resent after a restart, reading each time the dialog (its stage, title
/// and lines, the resumed and the resent run through `follow_resume`),
/// Activity (the request's and the resume's rows), the lock's words at the
/// tab and in Activity's unshared row (the windowed places K46 to K64 and
/// K118, K122, K130 for the cleanup), and that the item was read again.
///
/// LP9 (K173, K174) is read through the scheduler: the repository is
/// published over SSH (`publish_over_ssh`, nothing is contacted), paused, with
/// polling on and the clock moved by hand, so it stays scheduled and no poll
/// and no real wait happens. The item's unshared row stays through every
/// cleanup answer, a published one and a committed one included: a cleanup
/// shares nothing.
#[gpui_kit::test]
async fn a_cleanup_end_to_end(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let fixture = Fixture::new();
    let root = fixture.create_repository("a");
    saved_ticket(&fixture, &root, "Merged", "");
    super::privacy_promote_tests::saved_document(&fixture, &root);
    fixture.refresh(&root);
    // The library's prepare of each item, made while no remote stands in its
    // way, gives the canned preview a real confirmation.
    let prepared = |action: Action| {
        use manyhands::repository::DocumentPromoteInput;
        let mutation = match action.kind() {
            ItemDtoKind::Ticket => Mutation::TicketClose(TicketCloseInput {
                root: root.clone(),
                id: item_id(TICKET),
            }),
            ItemDtoKind::Document => Mutation::DocumentPromote(DocumentPromoteInput {
                root: root.clone(),
                id: item_id(DOCUMENT),
            }),
        };
        let mut prepared = fixture.service().prepare(&mutation);
        let Some(PrepareDataDto::Preview(preview)) = prepared.data.as_mut() else {
            panic!("the real prepare is ready");
        };
        preview.details = details(&root, action);
        prepared
    };
    let (ticket_prepared, document_prepared) =
        (prepared(Action::Cleanup), prepared(Action::CleanupDocument));
    fixture.publish_over_ssh(&root);
    // Paused, so no poll replaces what a test reports.
    fixture.pause_polling(&root);
    let rig = Rig::over(fixture, vec![root.clone()], cx);
    let _ = rig.services.clone().with_polling();
    rig.policy(
        0,
        crate::desktop::model::polling::Policy {
            paused: true,
            ..crate::desktop::view::settings::polling_support::policy()
        },
        cx,
    );
    let mut failures = cleanup_lifecycle(&rig, &root, Action::Cleanup, ticket_prepared, cx).await;
    failures.extend(
        cleanup_lifecycle(&rig, &root, Action::CleanupDocument, document_prepared, cx).await,
    );
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// K131 for a cleanup: while the cleanup runs in this session (the worker
/// holds it) and while its listed row locks the ticket after a restart (the
/// record), the Drafts page refuses to restore the ticket's draft with
/// "Cleaning up…". No tab of the ticket is open, which would hold the draft.
#[gpui_kit::test]
async fn a_cleanup_says_cleaning_up_in_the_drafts_row(cx: &mut TestAppContext) {
    use crate::desktop::{model::lifecycle_lock::LockState, view::lifecycle::lock_tests::lock};

    cx.executor().allow_parking();
    let fixture = Fixture::new();
    let root = fixture.create_repository("a");
    saved_ticket(&fixture, &root, "Merged", "");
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
        if found.as_deref() != Some(CLEANING_UP) {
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

    // The worker: a cleanup held at its job, answered by a canned answer (no
    // library call runs).
    shell.backend.answer_job(
        JobKind::ContextCleanup,
        cleaned_up(&root, Action::Cleanup, false),
    );
    let gate = shell.backend.hold_job(JobKind::ContextCleanup);
    let run = shell
        .workspace
        .read_with(cx, |workspace, _| workspace.services().clone())
        .worker()
        .submit(
            Intent::ContextCleanup {
                root: root.clone(),
                id: item_id(TICKET),
                kind: ItemDtoKind::Ticket,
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

    // The record: the cleanup's row is listed, with its command.
    let listed = OperationDto {
        owes_only_index_hand_off: false,
        operation_id: Some(LISTED.to_owned()),
        family: OperationFamily::Remote,
        owner: OperationOwner::Repository,
        action: OperationAction::Close,
        state: "cleaning_up".to_owned(),
        completed_step: None,
        next_action: Some(OperationNextAction::Resume),
        item_id: Some(TICKET.to_owned()),
        key_id: None,
        worktree: None,
        updated_at: None,
        failure_code: None,
        failure_detail: None,
        attribution: OperationAttributionDto {
            command: Some("context cleanup".to_owned()),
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
            .rows_read(&key(&root), &ReadResult::Ok(list));
    });
    shell.run(cx);
    if lock(&shell, &root, cx)
        != LockState::Locked(crate::desktop::model::lifecycle_lock::LockSource::Record)
    {
        failures.push("the cleanup's row does not lock the ticket".to_owned());
    }
    failures.extend(read("the record", &shell, cx));
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// K49 (S12, `reopen_as`, which the conflict sheet's close and the dialog's
/// follow-ups use): a finished cleanup opened again by `reopen_as` opens the
/// cleanup's dialog, at its Done stage, of the item's kind, not a close's.
#[gpui_kit::test]
async fn a_cleanup_is_reopened_by_reopen_as(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (shell, root) = shell(cx, |fixture, root| {
        saved_ticket(fixture, root, "Merged", "");
        super::privacy_promote_tests::saved_document(fixture, root);
    });
    shell.set_mode(true, cx);
    for (n, action) in [Action::Cleanup, Action::CleanupDocument]
        .into_iter()
        .enumerate()
    {
        let id = finished(
            &shell,
            800 + n as u64,
            action.intent(&root),
            RequestId::new(),
            cleaned_up(&root, action, false),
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
        let item = match action.kind() {
            ItemDtoKind::Ticket => TICKET,
            ItemDtoKind::Document => DOCUMENT,
        };
        let opened = shell.visual(cx).update(|window, cx| {
            let origin = cx.focus_handle();
            let heading = super::Heading {
                kind: action.kind(),
                short: super::short_id(item),
                title: None,
                repository: "a".to_owned(),
                primary: Some("main".to_owned()),
                remote: Some(Some("origin".to_owned())),
            };
            super::reopen_as(&request, heading, origin, &services, window, cx).is_some()
        });
        assert!(opened, "reopen_as opens a cleanup's dialog: {action:?}");
        until_present(&shell, "lifecycle-ending", cx).await;
        assert_eq!(
            dialog_reads(&shell, cx),
            (
                Stage::Done,
                Some("Cleaned up".to_owned()),
                vec![
                    "Deleted the branch on origin.".to_owned(),
                    REMOVED.to_owned()
                ]
            ),
            "{action:?}"
        );
        shell.keys("escape", cx);
        shell.run(cx);
    }
}
