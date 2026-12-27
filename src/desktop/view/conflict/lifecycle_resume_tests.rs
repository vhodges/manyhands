//! R-10 after a restart, then decision 10 (D5 B3's table, Part C; the Task
//! 11b note): a lifecycle child's resolution applied with no lifecycle
//! request in this session resumes the lifecycle's row; that resume names
//! the request that holds it, and the desktop sends that close again under
//! that request ID, with the sheet closed. The lifecycle dialog follows the
//! resume, then the close, to its end (E-16, owner 2026-11-05).
//!
//! The close is real: another process stranded it at `closing`, its request
//! accepted, before the window opened. The conflict read and the
//! resolution's answer are canned (decision 9): the read as
//! `tests/mutation_remote/conflict_read.rs` `c4_conflict_read_canonical`
//! gives one, the answer as `tests/mutation_remote/c5_child_conflict.rs`
//! `resolved_then_the_same_request` resolves the child. The resolution's
//! real call is refused, the close's operation holding no conflict.

use gpui_kit::TestAppContext;
use manyhands::{
    repository::{
        CancellationToken, ConfirmationId, FailurePoint, Mutation, MutationCall, MutationDataDto,
        NoProgress, OperationAction, OperationId, PrepareDataDto, RepositoryService, RequestId,
        TicketCloseInput, keys::SessionCredentials,
    },
    results::ResultCode,
};

use super::{
    SheetSource,
    answer_tests::applied,
    tests::{
        TICKET, canned, canned_path, local_shell, open_sheet, request, services, until_present,
    },
};
use crate::desktop::{
    model::{
        activity::rows::RowKey,
        lifecycle_lock::{LockSource, LockState},
    },
    services::{
        JobKind,
        requests::{Intent, RequestState},
    },
    test_support::fixtures::{NoPassphrase, item_id},
    view::{harness::key, lifecycle::OpenedLifecycle},
};

#[gpui_kit::test]
async fn a_child_resolutions_resume_sends_the_holding_close_again(cx: &mut TestAppContext) {
    let holder = RequestId::new();
    let (shell, root, operation) = local_shell(cx, |fixture, root| {
        fixture.commit_ticket(root, TICKET, "Untitled", "");
        fixture.refresh(root);
        fixture.save_ticket(root, TICKET, "Held");
        fixture.refresh(root);
        let failing = RepositoryService::open_at_with_failure_point_for_testing(
            fixture.data_dir(),
            FailurePoint::ClosureAfterClosingRecorded,
        )
        .unwrap();
        let mutation = || {
            Mutation::TicketClose(TicketCloseInput {
                root: root.to_owned(),
                id: item_id(TICKET),
            })
        };
        let prepared = failing.prepare(&mutation());
        let preview = prepared
            .data
            .as_ref()
            .and_then(PrepareDataDto::preview)
            .expect("the close is ready");
        let stopped = failing.execute(
            MutationCall {
                request_id: holder,
                confirmation: Some(ConfirmationId::parse(&preview.confirmation_id).unwrap()),
                mutation: mutation(),
            },
            &mut SessionCredentials::new(NoPassphrase),
            &mut NoProgress,
            &CancellationToken::new(),
        );
        assert_ne!(stopped.code, ResultCode::Ok, "{}", stopped.message);
        let service = fixture.service();
        let repo = service.resolve_repository(root).unwrap();
        let row = service
            .list_operations(&repo)
            .unwrap()
            .items
            .into_iter()
            .find(|row| row.action == OperationAction::Close)
            .expect("the close is listed");
        OperationId::parse(row.operation_id.as_deref().unwrap()).unwrap()
    });
    // The rows are read: the lock knows the close's operation.
    let services = services(&shell, cx);
    let repo = key(&root);
    shell
        .until_drawn(cx, "the close's rows", move |_, cx| {
            cx.read(|cx| services.lifecycle_lock(&repo, TICKET, cx))
                == LockState::Locked(LockSource::Record)
        })
        .await;

    shell
        .backend
        .answer_next_conflict_read(canned(operation, vec![canned_path(TICKET, '1')]));
    open_sheet(&shell, SheetSource::Close(None), &root, operation, cx);
    until_present(&shell, "conflict-save", cx).await;
    shell.click(("conflict-keep-mine", 0usize), cx);
    shell
        .backend
        .hold_job_return_answering(JobKind::ConflictResolve, applied())
        .release();
    shell.click("conflict-save", cx);

    shell
        .until(cx, |operations| {
            operations
                .requests()
                .iter()
                .any(|request| matches!(request.intent, Intent::TicketClose { .. }))
        })
        .await;
    let close = shell.requests(cx, |request| {
        matches!(request.intent, Intent::TicketClose { .. })
    })[0];
    let resumed = shell.requests(cx, |request| {
        matches!(request.intent, Intent::OperationResume { operation_id, .. }
            if operation_id == operation)
    });
    assert_eq!(resumed.len(), 1, "the row resumed once");
    assert_eq!(request(&shell, close, cx).request_id, holder);
    shell.until_ended(close, cx).await;
    assert!(matches!(
        request(&shell, close, cx).state,
        RequestState::Finished(_, ResultCode::Ok, ..)
    ));
    // E-16: the dialog follows the resume to the close it sent, and its end.
    let dialog = cx
        .update(|cx| {
            cx.try_global::<OpenedLifecycle>()
                .and_then(|opened| opened.0.upgrade())
        })
        .expect("the lifecycle dialog opened");
    shell
        .until_drawn(cx, "the close's end", |shell, cx| {
            shell.present("lifecycle-ending", cx)
        })
        .await;
    assert_eq!(
        dialog.read_with(cx, |dialog, _| dialog.submitted()),
        Some(close),
        "it shows the close sent again"
    );
    assert_eq!(shell.label("lifecycle-ending", cx).as_deref(), Some("Done"));
}

/// K83 and K163 (S25; design LP11, Ruling 13-2), canned: a withdraw's
/// listed row is a `Close` row, so Review changes… on it in Activity opens
/// the sheet as the close's, which holds no request (`PendingSource::Close`
/// reads as `SheetSource::Close(None)`, K83's row). The resolution's
/// follow-on resumes the row, and the dialog that follows the resume is the
/// row's verb's by its command: the withdraw's. A close's row, and a
/// promote's, still open theirs. The rows, the conflict reads and the
/// answers are canned: nothing is asserted of the repository.
#[gpui_kit::test]
async fn a_withdraw_rows_conflict_follows_on_as_the_withdraw(cx: &mut TestAppContext) {
    use manyhands::repository::{
        ItemDtoKind, OperationAttributionDto, OperationDto, OperationFamily, OperationListDto,
        OperationNextAction, OperationOwner,
    };
    use manyhands::results::{Envelope, Scope};

    use crate::desktop::{
        services::{
            ReadKind, ReadResult,
            pending_conflicts::{PendingConflict, PendingSource},
            requests::LifecycleVerb,
        },
        view::{
            activity_support::{act, offered, refresh},
            conflict::{NOTE_CLOSE, NOTE_WITHDRAW, REVIEW_CHANGES},
        },
    };

    let mut failures: Vec<String> = Vec::new();
    for (name, command, verb, note) in [
        (
            "K163 a withdraw's row",
            Some("ticket withdraw-closure"),
            LifecycleVerb::Withdraw,
            NOTE_WITHDRAW,
        ),
        (
            "K166 a close's row",
            Some("ticket close"),
            LifecycleVerb::Close,
            NOTE_CLOSE,
        ),
        (
            "K165 a row with no command",
            None,
            LifecycleVerb::Close,
            NOTE_CLOSE,
        ),
    ] {
        // The dialog an earlier row opened is another window's: its weak
        // handle stays upgradeable while that window lives, so the wait below
        // would end on it (under load, the close's row read the withdraw's).
        cx.update(|cx| {
            if cx.has_global::<OpenedLifecycle>() {
                cx.remove_global::<OpenedLifecycle>();
            }
        });
        let (shell, root, operation) = local_shell(cx, |fixture, root| {
            fixture.commit_ticket(root, TICKET, "Untitled", "");
            fixture.refresh(root);
            fixture.save_ticket(root, TICKET, "Held");
            fixture.refresh(root);
            OperationId::new()
        });
        let list = OperationListDto {
            items: vec![OperationDto {
                owes_only_index_hand_off: false,
                operation_id: Some(operation.to_string()),
                family: OperationFamily::Remote,
                owner: OperationOwner::Repository,
                action: OperationAction::Close,
                state: "integrating".to_owned(),
                completed_step: None,
                next_action: Some(OperationNextAction::Resume),
                item_id: Some(TICKET.to_owned()),
                key_id: None,
                worktree: None,
                updated_at: None,
                failure_code: None,
                failure_detail: None,
                attribution: OperationAttributionDto {
                    command: command.map(str::to_owned),
                    ..Default::default()
                },
            }],
            complete: true,
        };
        // The rows as the library lists them, and the probe's finding that
        // the row's conflict waits (the real list read cannot be canned).
        shell.backend.answer_pending(Some(list.clone()));
        shell.operations(cx).update(cx, |operations, _| {
            let stamp = operations.load_pending(key(&root));
            operations.apply_pending(stamp, ReadResult::Ok(list));
        });
        shell
            .backend
            .answer_next_conflict_read(canned(operation, vec![canned_path(TICKET, '1')]));
        shell.workspace.update(cx, |workspace, _| {
            workspace.seed_pending_conflicts(
                key(&root),
                vec![PendingConflict {
                    operation_id: operation,
                    source: PendingSource::Close,
                    item: item_id(TICKET),
                    kind: ItemDtoKind::Ticket,
                    slug: None,
                    folder: None,
                }],
            )
        });
        let entry = RowKey::Pending {
            root: key(&root),
            operation: operation.to_string(),
        };
        refresh(&shell, cx);
        assert!(
            offered(&shell, &entry, REVIEW_CHANGES, cx).is_some(),
            "{name}: Review changes… is offered on the row"
        );
        act(&shell, &entry, REVIEW_CHANGES, cx);
        until_present(&shell, "conflict-save", cx).await;
        // The sheet words the row's verb, as the lifecycle row lists it, not
        // the pending row's source (final review M-2).
        let shown = shell.label("conflict-note", cx);
        if shown.as_deref() != Some(note) {
            failures.push(format!(
                "{name}: the sheet says {shown:?}, expected {note:?}"
            ));
        }
        shell.click(("conflict-keep-mine", 0usize), cx);
        shell
            .backend
            .hold_job_return_answering(JobKind::ConflictResolve, applied())
            .release();
        shell.backend.answer_job(
            JobKind::OperationResume,
            Envelope::<MutationDataDto>::failure(
                "operation resume",
                Scope::default(),
                ResultCode::OperationNotFound,
                Vec::new(),
            ),
        );
        // The list is read again after each request, and the real one lists
        // none of these rows: the reread waits until the dialog has opened.
        let _list = shell.backend.hold_read(ReadKind::Operations);
        shell.click("conflict-save", cx);
        shell
            .until_drawn(cx, "the dialog follows the resume", |_, cx| {
                cx.update(|cx| {
                    cx.try_global::<OpenedLifecycle>()
                        .and_then(|opened| opened.0.upgrade())
                })
                .is_some()
            })
            .await;
        let opened = cx
            .update(|cx| {
                cx.try_global::<OpenedLifecycle>()
                    .and_then(|opened| opened.0.upgrade())
            })
            .map(|dialog| {
                dialog.read_with(cx, |dialog, _| {
                    dialog
                        .intent()
                        .lifecycle_item()
                        .map(|(verb, _, id)| (verb, id.to_string()))
                })
            });
        let expected = Some((verb, TICKET.to_owned()));
        if opened != Some(expected.clone()) {
            failures.push(format!(
                "{name}: the dialog opened on {opened:?}, expected {expected:?}"
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "the rows that fail:\n{}",
        failures.join("\n")
    );
}
