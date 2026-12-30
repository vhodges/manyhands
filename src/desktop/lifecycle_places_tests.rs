//! Design Part K's LP2 and R-46: every place of the desktop that asks
//! whether a request is a lifecycle, or which item it is about, answers the
//! same for every verb, and no close-or-promote match stands outside the
//! execution ledger's list (Appendix C, Table K and section 7).
//!
//! `lp2_every_place_knows_a_lifecycle` has a row per place that Table K
//! pins to Task 6b, each fed a close and a promote. A place that needs a
//! window to run (the dialog's reopening, its repair, its republish, the
//! sheet's follow-up) decides through `Intent::lifecycle_item` or
//! `SheetSource::lifecycle`, which its row feeds: the shell tests Table K
//! names for the place run the rest. The withdraw's rows are Task 9's, and
//! the cleanup's Task 11's. Every row is built and then judged, so one run
//! names every row that fails.

use std::{
    fmt::Debug,
    fs,
    path::{Path, PathBuf},
};

use manyhands::{
    canonical::ItemId,
    repository::{
        AuthoringKind, ConflictNextAction, ConflictNextDto, ContextMutationDto, ItemDtoKind,
        LifecycleBlocker, LifecycleCleanupState, LifecycleIntegrationKind, LifecycleMadeReadyDto,
        LifecycleMadeReadyState, LifecycleMutationDto, LifecycleMutationType,
        LifecyclePublicationState, MutationDataDto, OperationAction, OperationDto, OperationFamily,
        OperationId, OperationListDto, OperationNextAction, OperationOwner,
        PullRequestClosureMutationDto, RequestId, SynchronizationConflictMutationDto,
        SynchronizationConflictType,
    },
    results::{
        CheckpointEffect, CleanupEffect, Effects, Envelope, IntegrationEffect, Outcome,
        PublicationEffect, RecoveryAction, RecoveryActionKind, ResultCode, Scope,
    },
};
use serde_json::json;

use crate::desktop::{
    model::{
        activity::lifecycle_lines::{Ending, STILL_RUNNING},
        activity::{
            Inputs, SharingFacts, copy::RESUME, derive, requests::RequestFacts,
            rows::ActivityAction, rows::Derived, rows::RowKey, states::DraftsInput,
        },
        lifecycle_lock::LockKey,
        operations::{LifecycleRow, Operations, ReviewOf},
        polling::{KeyId, PollSchedule},
        stamp::RepoKey,
    },
    services::{
        JobKind, ReadResult,
        created_contexts::{ContextKey, CreatedContexts},
        lifecycle_of,
        pending_conflicts::{PendingConflict, PendingSource, candidates},
        published_item,
        requests::{DesktopRequest, DesktopRequestId, Intent, Lane, LifecycleVerb, RequestState},
        worker::{WorkerEvent, WorkerHandle},
    },
    test_support::fixtures::{Fixture, item_id},
    view::{
        conflict::{Entry, NOTE_CLOSE, NOTE_MERGE, NOTE_WITHDRAW, SheetSource},
        lifecycle::{MadeReady, item_of as dialog_item_of},
    },
};

const ROOT: &str = "/fixture/a";
const TICKET: &str = "01ARZ3NDEKTSV4RRFFQ69G5KC0";
const DOCUMENT: &str = "01ARZ3NDEKTSV4RRFFQ69G5KD0";
const LISTED: &str = "01ARZ3NDEKTSV4RRFFQ69G5FY1";
const OTHER: &str = "01ARZ3NDEKTSV4RRFFQ69G5KE0";
const PARENT: &str = "01ARZ3NDEKTSV4RRFFQ69G5FY3";

fn root() -> PathBuf {
    PathBuf::from(ROOT)
}

fn close() -> Intent {
    Intent::TicketClose {
        root: root(),
        id: item_id(TICKET),
    }
}

fn promote() -> Intent {
    Intent::DocumentPromote {
        root: root(),
        id: item_id(DOCUMENT),
    }
}

fn withdraw() -> Intent {
    Intent::TicketWithdrawClosure {
        root: root(),
        id: item_id(TICKET),
    }
}

fn clean_up() -> Intent {
    Intent::ContextCleanup {
        root: root(),
        id: item_id(TICKET),
        kind: ItemDtoKind::Ticket,
    }
}

fn clean_up_document() -> Intent {
    Intent::ContextCleanup {
        root: root(),
        id: item_id(DOCUMENT),
        kind: ItemDtoKind::Document,
    }
}

/// A cleanup's answer data: what became of the remote's branch, and why it
/// stopped, as the library stores it.
pub(crate) fn cleaned(
    kind: &str,
    item: &str,
    remote_branch: Option<&str>,
    pending: Option<&str>,
) -> MutationDataDto {
    MutationDataDto::ContextCleanup(Box::new(
        manyhands::repository::ContextCleanupMutationDto::from_stored_for_testing(&json!({
            "type": "context_cleanup",
            "item_id": item,
            "kind": kind,
            "operation_id": LISTED,
            "remote_branch": remote_branch,
            "pending": pending,
            "configuration": (pending == Some("configuration_changed"))
                .then(|| json!({"remote": "origin", "primary_branch": "main"})),
        }))
        .expect("a cleanup's data"),
    ))
}

/// A host stop's data, which a cleanup's stop at a host that is not trusted
/// carries.
pub(crate) fn host_stop() -> MutationDataDto {
    MutationDataDto::Synchronization(manyhands::repository::SynchronizationMutationDto {
        host: "git.example.invalid".to_owned(),
        port: 22,
        presented_algorithm: "ssh-ed25519".to_owned(),
        presented_fingerprint: "SHA256:fixture".to_owned(),
        pinned_algorithm: None,
        pinned_fingerprint: None,
    })
}

fn resume(operation: &str) -> Intent {
    Intent::OperationResume {
        root: root(),
        operation_id: OperationId::parse(operation).unwrap(),
    }
}

/// Each row of a table is judged, never stopped on.
struct Rows(Vec<String>);

impl Rows {
    fn expect<T: PartialEq + Debug>(&mut self, row: &str, found: T, expected: T) {
        if found != expected {
            self.0
                .push(format!("{row}: found {found:?}, expected {expected:?}"));
        }
    }

    fn holds(&mut self, row: &str, holds: bool) {
        if !holds {
            self.0.push(format!("{row}: does not hold"));
        }
    }
}

fn answer(
    outcome: Outcome,
    code: ResultCode,
    data: Option<MutationDataDto>,
    effects: Effects,
) -> Envelope<MutationDataDto> {
    let mut envelope = Envelope::<MutationDataDto>::mutation(
        "fixture",
        Scope {
            item_id: Some(TICKET.to_owned()),
            ..Scope::default()
        },
        outcome,
        code,
    );
    envelope.effects = effects;
    envelope.data = data;
    envelope
}

/// A direct close's or promotion's data, tidied up.
fn direct(kind: ItemDtoKind, item: &str) -> MutationDataDto {
    MutationDataDto::Lifecycle(Box::new(LifecycleMutationDto {
        r#type: LifecycleMutationType::Lifecycle,
        kind,
        item_id: item.to_owned(),
        recording: None,
        checkpoint_oid: None,
        integration: Some(LifecycleIntegrationKind::Merged),
        integration_oid: None,
        publication: Some(LifecyclePublicationState::Published),
        publication_oid: None,
        publication_pending: None,
        cleanup: Some(LifecycleCleanupState::Complete),
        cleanup_pending: None,
        blockers: Vec::new(),
        made_ready: None,
        made_ready_state: None,
    }))
}

fn branch(action: &str) -> MutationDataDto {
    MutationDataDto::PullRequestClosure(Box::new(
        PullRequestClosureMutationDto::from_stored_for_testing(&json!({
            "type": "pull_request_closure",
            "action": action,
            "closure": {"recording": "recorded", "closed_at": null},
            "checkpoint_oid": null,
            "publication": "published",
            "retired_context": null,
            "pull_request": null,
            "blockers": [],
        }))
        .expect("a pull-request closure's data"),
    ))
}

fn queue(operations: &mut Operations, n: u64, intent: Intent) -> DesktopRequestId {
    let id = DesktopRequestId(n);
    operations.apply(WorkerEvent::Queued(DesktopRequest {
        id,
        request_id: RequestId::new(),
        intent,
        confirmation: None,
        lane: Lane::User,
        attempt: 1,
        state: RequestState::Queued,
        registered_root: None,
    }));
    operations.apply(WorkerEvent::Started(id));
    id
}

fn finish(operations: &mut Operations, id: DesktopRequestId, envelope: Envelope<MutationDataDto>) {
    operations.apply(WorkerEvent::Finished(id, Box::new(envelope)));
}

/// The rows Activity derives over `operations`, with nothing else in it.
/// `running` says whether every item's lifecycle is in flight in the worker.
pub(crate) fn derived(operations: &Operations, running: bool) -> Vec<Derived> {
    let schedule = PollSchedule::default();
    let requests = |_: DesktopRequestId| RequestFacts::none();
    let waits = |_: &RepoKey, _: &str| false;
    let title = |_: &RepoKey, _: AuthoringKind, _: &ItemId| None;
    let primary = |_: &RepoKey| Some("trunk".to_owned());
    let sharing = |_: &RepoKey| SharingFacts::default();
    let unlock = |_: &KeyId| false;
    let running = |_: &RepoKey, _: &ItemId| running;
    let pending = operations.pending_shown();
    derive(&Inputs {
        operations,
        pending: &pending,
        schedule: &schedule,
        repositories: &[],
        drafts: DraftsInput {
            flush_failures: Vec::new(),
            unavailable: None,
            recovered: None,
        },
        requests: &requests,
        conflict_waits: &waits,
        title: &title,
        primary: &primary,
        sharing: &sharing,
        unlock_target: &unlock,
        lifecycle_running: &running,
    })
}

fn row_of(rows: &[Derived], id: DesktopRequestId) -> &Derived {
    rows.iter()
        .find(|row| row.key == RowKey::Request(id))
        .expect("the request's row")
}

/// What a lifecycle that merged, shared and tidied up reports in its effects.
fn merged_and_shared() -> Effects {
    Effects {
        publication: PublicationEffect::Published,
        integration: IntegrationEffect::Complete,
        cleanup: CleanupEffect::Complete,
        ..Effects::not_requested()
    }
}

/// A close stopped on its context child's conflict, as the library answers
/// a direct one: the child's operation is `PARENT`'s, with the same request
/// to send again.
fn child_conflict() -> Envelope<MutationDataDto> {
    let mut envelope = answer(
        Outcome::Partial,
        ResultCode::RecoveryRequired,
        Some(MutationDataDto::Lifecycle(Box::new(LifecycleMutationDto {
            r#type: LifecycleMutationType::Lifecycle,
            kind: ItemDtoKind::Ticket,
            item_id: TICKET.to_owned(),
            recording: None,
            checkpoint_oid: None,
            integration: None,
            integration_oid: None,
            publication: None,
            publication_oid: None,
            publication_pending: None,
            cleanup: None,
            cleanup_pending: None,
            blockers: vec![
                LifecycleBlocker::ContextConflicted,
                LifecycleBlocker::ConflictPending,
            ],
            made_ready: None,
            made_ready_state: None,
        }))),
        Effects::not_requested(),
    );
    envelope.command = "ticket close".to_owned();
    envelope.operation_id = Some(PARENT.to_owned());
    envelope.recovery = vec![RecoveryAction::new(
        RecoveryActionKind::RequestRetry,
        [("request_id", RequestId::new().to_string().into())],
    )];
    envelope
}

/// A branch record's child that stopped on a conflict answers as `item
/// sync` does (`way_out.rs`): its own data, naming no item.
fn branch_conflict(command: &str) -> Envelope<MutationDataDto> {
    let mut envelope = answer(
        Outcome::Partial,
        ResultCode::RecoveryRequired,
        Some(MutationDataDto::SynchronizationConflict(
            SynchronizationConflictMutationDto {
                r#type: SynchronizationConflictType::SynchronizationConflict,
                conflict: ConflictNextDto {
                    operation_id: PARENT.to_owned(),
                    next_action: ConflictNextAction::Resolve,
                },
            },
        )),
        Effects::not_requested(),
    );
    envelope.command = command.to_owned();
    envelope
}

fn pending_row(action: OperationAction, item: &str) -> OperationDto {
    OperationDto {
        owes_only_index_hand_off: false,
        operation_id: Some(LISTED.to_owned()),
        family: OperationFamily::Remote,
        owner: OperationOwner::Repository,
        action,
        state: "integrating".to_owned(),
        completed_step: None,
        next_action: Some(OperationNextAction::Resume),
        item_id: Some(item.to_owned()),
        key_id: None,
        worktree: None,
        updated_at: None,
        failure_code: None,
        failure_detail: None,
        attribution: Default::default(),
    }
}

/// A direct close's answer that made a ticket ready.
fn made_ready(kind: ItemDtoKind, item: &str) -> MutationDataDto {
    let MutationDataDto::Lifecycle(mut data) = direct(kind, item) else {
        unreachable!("a direct answer's data");
    };
    data.made_ready = Some(vec![LifecycleMadeReadyDto {
        id: OTHER.to_owned(),
        slug: None,
    }]);
    data.made_ready_state = Some(LifecycleMadeReadyState::Current);
    MutationDataDto::Lifecycle(data)
}

#[test]
fn lp2_every_place_knows_a_lifecycle() {
    let mut rows = Rows(Vec::new());
    let ticket = item_id(TICKET);
    let document = item_id(DOCUMENT);

    // S11 to S14, S16, S17, S25 (the places that need a window): the
    // dialog's reopening, resumed dialog, item, held request, and
    // republish, and the sheet's follow-up all decide by the request's
    // verb, kind and item.
    for (name, intent, verb, kind, item) in [
        (
            "close",
            close(),
            LifecycleVerb::Close,
            ItemDtoKind::Ticket,
            &ticket,
        ),
        (
            "promote",
            promote(),
            LifecycleVerb::Promote,
            ItemDtoKind::Document,
            &document,
        ),
        // K45 to K66, K69, K72, K97: a withdraw is a lifecycle of its ticket.
        (
            "withdraw",
            withdraw(),
            LifecycleVerb::Withdraw,
            ItemDtoKind::Ticket,
            &ticket,
        ),
        // K46 to K73, K97: a cleanup is a lifecycle of its ticket or its
        // document, the kind its intent names.
        (
            "cleanup",
            clean_up(),
            LifecycleVerb::Cleanup,
            ItemDtoKind::Ticket,
            &ticket,
        ),
        (
            "a document's cleanup",
            clean_up_document(),
            LifecycleVerb::Cleanup,
            ItemDtoKind::Document,
            &document,
        ),
    ] {
        rows.expect(
            &format!("S11-S17 {name}: lifecycle_item"),
            intent.lifecycle_item(),
            Some((verb, kind, item)),
        );
        rows.expect(
            &format!("S11-S17 {name}: lifecycle_verb"),
            intent.lifecycle_verb(),
            Some(verb),
        );
        // K59/K62: a request rebuilt of its verb is the request it was.
        let rebuilt = verb.request(root(), item.clone(), kind);
        rows.expect(
            &format!("S13, S25 {name}: rebuilt of its verb"),
            rebuilt
                .lifecycle_item()
                .map(|(verb, kind, id)| (verb, kind, id.clone())),
            Some((verb, kind, item.clone())),
        );
        // S18: the entry's item is its short ID.
        rows.expect(
            &format!("S18 {name}: the entry's item"),
            dialog_item_of(&intent),
            Some(item.to_string()[item.to_string().len() - 8..].to_owned()),
        );
    }
    let other = Intent::IndexRefresh { root: root() };
    rows.expect(
        "S11-S18: another request",
        other.lifecycle_item().is_none(),
        true,
    );
    rows.expect("S18: another request", dialog_item_of(&other), None);

    // S9, S27: the lifecycle of an item in flight: its close or merge, or a
    // resume of one of its operations.
    let key = LockKey::new(ROOT, TICKET);
    let listed = vec![LISTED.to_owned()];
    rows.expect(
        "S9 close of the key",
        lifecycle_of(&close(), &key, &[]),
        true,
    );
    rows.expect(
        "K39 S9 withdraw of the key",
        lifecycle_of(&withdraw(), &key, &[]),
        true,
    );
    rows.expect(
        "K39 S9 withdraw of another item",
        lifecycle_of(&withdraw(), &LockKey::new(ROOT, OTHER), &[]),
        false,
    );
    rows.expect(
        "K40 S9 cleanup of the key",
        lifecycle_of(&clean_up(), &key, &[]),
        true,
    );
    rows.expect(
        "K40 S9 cleanup of another item",
        lifecycle_of(&clean_up(), &LockKey::new(ROOT, OTHER), &[]),
        false,
    );
    rows.expect(
        "K40 S9 a document's cleanup of its key",
        lifecycle_of(&clean_up_document(), &LockKey::new(ROOT, DOCUMENT), &[]),
        true,
    );
    rows.expect(
        "S9 promote of another item",
        lifecycle_of(&promote(), &key, &[]),
        false,
    );
    rows.expect(
        "S9 promote of the key's document",
        lifecycle_of(&promote(), &LockKey::new(ROOT, DOCUMENT), &[]),
        true,
    );
    rows.expect(
        "S9 resume of a listed operation",
        lifecycle_of(&resume(LISTED), &key, &listed),
        true,
    );
    rows.expect(
        "S9 resume of an unlisted operation",
        lifecycle_of(&resume(LISTED), &key, &[]),
        false,
    );
    rows.expect(
        "S9 another request",
        lifecycle_of(&other, &key, &listed),
        false,
    );

    // S26: a share, a republish or a lifecycle that publishes clears the
    // item's comment chips.
    for (name, intent, item) in [
        ("close", close(), &ticket),
        ("promote", promote(), &document),
        ("K92 withdraw", withdraw(), &ticket),
    ] {
        rows.expect(
            &format!("S26 {name}"),
            published_item(&intent).map(|(root, id)| (root.to_path_buf(), id.clone())),
            Some((root(), item.clone())),
        );
    }
    rows.expect(
        "K93 S26 a cleanup publishes nothing, so none clear",
        published_item(&clean_up()).is_none() && published_item(&clean_up_document()).is_none(),
        true,
    );
    rows.expect(
        "S26 a release publishes nothing",
        published_item(&Intent::ContextRelease {
            root: root(),
            kind: AuthoringKind::Ticket,
            id: ticket.clone(),
        })
        .is_none(),
        true,
    );

    // S10: a lifecycle request sent again under a library request ID that
    // is already out is that request; another one is another request.
    {
        let fixture = Fixture::new();
        let repository = fixture.create_repository("a");
        let backend = fixture.delaying_backend();
        let held = backend.hold_job(JobKind::TicketClose);
        let (worker, _events) = WorkerHandle::spawn(backend);
        let named = RequestId::new();
        let close = |id: &str| Intent::TicketClose {
            root: repository.clone(),
            id: item_id(id),
        };
        let promote = |id: &str| Intent::DocumentPromote {
            root: repository.clone(),
            id: item_id(id),
        };
        let first = worker.submit_with_request_id(close(TICKET), Lane::User, named);
        held.wait_reached();
        rows.expect(
            "S10 the same close again",
            worker.submit_with_request_id(close(TICKET), Lane::User, named),
            first,
        );
        rows.expect(
            "S10 a promote under the close's library request",
            worker.submit_with_request_id(promote(DOCUMENT), Lane::User, named),
            first,
        );
        rows.holds(
            "S10 another library request is another request",
            worker.submit_with_request_id(close(TICKET), Lane::User, RequestId::new()) != first,
        );
        held.release();
    }
    // K42, S10: a withdraw sent again under a library request ID already out
    // is that request, whatever lifecycle asks again; another is another.
    {
        let fixture = Fixture::new();
        let repository = fixture.create_repository("a");
        let backend = fixture.delaying_backend();
        let held = backend.hold_job(JobKind::TicketWithdrawClosure);
        let (worker, _events) = WorkerHandle::spawn(backend);
        let named = RequestId::new();
        let withdraw = |id: &str| Intent::TicketWithdrawClosure {
            root: repository.clone(),
            id: item_id(id),
        };
        let first = worker.submit_with_request_id(withdraw(TICKET), Lane::User, named);
        held.wait_reached();
        rows.expect(
            "K42 the same withdraw again",
            worker.submit_with_request_id(withdraw(TICKET), Lane::User, named),
            first,
        );
        rows.expect(
            "K42 a close under the withdraw's library request",
            worker.submit_with_request_id(
                Intent::TicketClose {
                    root: repository.clone(),
                    id: item_id(TICKET),
                },
                Lane::User,
                named,
            ),
            first,
        );
        rows.holds(
            "K42 another library request is another request",
            worker.submit_with_request_id(withdraw(TICKET), Lane::User, RequestId::new()) != first,
        );
        held.release();
    }

    // K43, S10: a cleanup sent again under a library request ID already out
    // is that request, whatever lifecycle asks again; another is another.
    {
        let fixture = Fixture::new();
        let repository = fixture.create_repository("a");
        let backend = fixture.delaying_backend();
        let held = backend.hold_job(JobKind::ContextCleanup);
        let (worker, _events) = WorkerHandle::spawn(backend);
        let named = RequestId::new();
        let cleanup = |id: &str| Intent::ContextCleanup {
            root: repository.clone(),
            id: item_id(id),
            kind: ItemDtoKind::Ticket,
        };
        let first = worker.submit_with_request_id(cleanup(TICKET), Lane::User, named);
        held.wait_reached();
        rows.expect(
            "K43 the same cleanup again",
            worker.submit_with_request_id(cleanup(TICKET), Lane::User, named),
            first,
        );
        rows.expect(
            "K43 a close under the cleanup's library request",
            worker.submit_with_request_id(
                Intent::TicketClose {
                    root: repository.clone(),
                    id: item_id(TICKET),
                },
                Lane::User,
                named,
            ),
            first,
        );
        rows.holds(
            "K43 another library request is another request",
            worker.submit_with_request_id(cleanup(TICKET), Lane::User, RequestId::new()) != first,
        );
        held.release();
    }

    // S7, S19, S20: Activity's rows. A lifecycle's own request and a resume
    // of it read the same kept answer; the item is by its kind; a finished
    // one that did not succeed offers Open….
    let mut operations = Operations::default();
    let own_close = queue(&mut operations, 1, close());
    finish(
        &mut operations,
        own_close,
        answer(
            Outcome::Success,
            ResultCode::Ok,
            Some(direct(ItemDtoKind::Ticket, TICKET)),
            merged_and_shared(),
        ),
    );
    let resumed_close = queue(&mut operations, 2, resume(LISTED));
    finish(
        &mut operations,
        resumed_close,
        answer(
            Outcome::Success,
            ResultCode::Ok,
            Some(direct(ItemDtoKind::Ticket, TICKET)),
            merged_and_shared(),
        ),
    );
    let own_branch = queue(&mut operations, 3, close());
    finish(
        &mut operations,
        own_branch,
        answer(
            Outcome::Success,
            ResultCode::Ok,
            Some(branch("close")),
            Effects::not_requested(),
        ),
    );
    let resumed_branch = queue(&mut operations, 4, resume(LISTED));
    finish(
        &mut operations,
        resumed_branch,
        answer(
            Outcome::Success,
            ResultCode::Ok,
            Some(branch("close")),
            Effects::not_requested(),
        ),
    );
    let failed_close = queue(&mut operations, 5, close());
    finish(
        &mut operations,
        failed_close,
        answer(
            Outcome::Partial,
            ResultCode::RecoveryRequired,
            Some(direct(ItemDtoKind::Ticket, TICKET)),
            Effects::not_requested(),
        ),
    );
    let failed_promote = queue(&mut operations, 6, promote());
    finish(
        &mut operations,
        failed_promote,
        answer(
            Outcome::Partial,
            ResultCode::RecoveryRequired,
            None,
            Effects::not_requested(),
        ),
    );
    // K32: a withdraw's own request and its resume read the kept answer too;
    // a failed one is a lifecycle's, offering Open… (K72); a stopped one is
    // read by Enter (K23).
    let own_withdraw = queue(&mut operations, 10, withdraw());
    finish(
        &mut operations,
        own_withdraw,
        answer(
            Outcome::Success,
            ResultCode::Ok,
            Some(branch("withdraw")),
            Effects::not_requested(),
        ),
    );
    // The resumed withdraw's operation is listed with the command of its
    // request, so the resume reads as the withdraw's by its row's verb.
    const WITHDRAWN: &str = "01ARZ3NDEKTSV4RRFFQ69G5FY4";
    let stamp = operations.load_pending(ROOT.to_owned());
    operations.apply_pending(
        stamp,
        ReadResult::Ok(OperationListDto {
            items: vec![OperationDto {
                operation_id: Some(WITHDRAWN.to_owned()),
                attribution: manyhands::repository::OperationAttributionDto {
                    command: Some("ticket withdraw-closure".to_owned()),
                    ..Default::default()
                },
                ..pending_row(OperationAction::Close, TICKET)
            }],
            complete: true,
        }),
    );
    let resumed_withdraw = queue(&mut operations, 11, resume(WITHDRAWN));
    finish(
        &mut operations,
        resumed_withdraw,
        answer(
            Outcome::Success,
            ResultCode::Ok,
            Some(branch("withdraw")),
            Effects::not_requested(),
        ),
    );
    let failed_withdraw = queue(&mut operations, 12, withdraw());
    finish(
        &mut operations,
        failed_withdraw,
        answer(
            Outcome::Partial,
            ResultCode::RecoveryRequired,
            Some(branch("withdraw")),
            Effects::not_requested(),
        ),
    );
    let stopped_withdraw = queue(&mut operations, 13, withdraw());
    finish(
        &mut operations,
        stopped_withdraw,
        answer(
            Outcome::Cancelled,
            ResultCode::Cancelled,
            None,
            Effects::not_requested(),
        ),
    );
    // K33: a cleanup's own request and its resume read the kept answer too;
    // a host stop is a failed run, offering Open… (K73); a stop with a
    // reason pending is a stopped one (K24); neither reads made-ready
    // tickets (K28). The resumed cleanup's operation is listed with the
    // command of its request, as a cleanup's row is.
    let own_cleanup = queue(&mut operations, 14, clean_up());
    finish(
        &mut operations,
        own_cleanup,
        answer(
            Outcome::Success,
            ResultCode::Ok,
            Some(cleaned("ticket", TICKET, Some("deleted"), None)),
            Effects::not_requested(),
        ),
    );
    const CLEANED: &str = "01ARZ3NDEKTSV4RRFFQ69G5FY5";
    let stamp = operations.load_pending(ROOT.to_owned());
    operations.apply_pending(
        stamp,
        ReadResult::Ok(OperationListDto {
            items: vec![OperationDto {
                operation_id: Some(CLEANED.to_owned()),
                attribution: manyhands::repository::OperationAttributionDto {
                    command: Some("context cleanup".to_owned()),
                    ..Default::default()
                },
                ..pending_row(OperationAction::Close, TICKET)
            }],
            complete: true,
        }),
    );
    let resumed_cleanup = queue(&mut operations, 15, resume(CLEANED));
    finish(
        &mut operations,
        resumed_cleanup,
        answer(
            Outcome::Success,
            ResultCode::Ok,
            Some(cleaned("ticket", TICKET, Some("deleted"), None)),
            Effects::not_requested(),
        ),
    );
    let failed_cleanup = queue(&mut operations, 16, clean_up());
    finish(
        &mut operations,
        failed_cleanup,
        answer(
            Outcome::Partial,
            ResultCode::HostApprovalRequired,
            Some(host_stop()),
            Effects::not_requested(),
        ),
    );
    let stopped_cleanup = queue(&mut operations, 17, clean_up());
    finish(
        &mut operations,
        stopped_cleanup,
        answer(
            Outcome::Cancelled,
            ResultCode::Cancelled,
            Some(cleaned("ticket", TICKET, None, Some("cancelled"))),
            Effects::not_requested(),
        ),
    );
    let own_document_cleanup = queue(&mut operations, 18, clean_up_document());
    finish(
        &mut operations,
        own_document_cleanup,
        answer(
            Outcome::Success,
            ResultCode::Ok,
            Some(cleaned("document", DOCUMENT, Some("absent"), None)),
            Effects::not_requested(),
        ),
    );
    // S5, S6: Enter and the made-ready titles read the kept answer.
    let ready_close = queue(&mut operations, 7, close());
    finish(
        &mut operations,
        ready_close,
        answer(
            Outcome::Success,
            ResultCode::Ok,
            Some(made_ready(ItemDtoKind::Ticket, TICKET)),
            merged_and_shared(),
        ),
    );
    let ready_promote = queue(&mut operations, 8, promote());
    finish(
        &mut operations,
        ready_promote,
        answer(
            Outcome::Success,
            ResultCode::Ok,
            Some(made_ready(ItemDtoKind::Document, DOCUMENT)),
            merged_and_shared(),
        ),
    );
    let stopped_promote = queue(&mut operations, 9, promote());
    finish(
        &mut operations,
        stopped_promote,
        answer(
            Outcome::Cancelled,
            ResultCode::Cancelled,
            None,
            Effects::not_requested(),
        ),
    );
    for (name, id, ending) in [
        ("a done close", own_close, Ending::Done),
        ("a failed close", failed_close, Ending::Failed),
        ("a done promote", ready_promote, Ending::Done),
        ("a failed promote", failed_promote, Ending::Failed),
        ("a stopped promote", stopped_promote, Ending::Stopped),
        ("K23 a done withdraw", own_withdraw, Ending::Done),
        ("K23 a failed withdraw", failed_withdraw, Ending::Failed),
        ("K23 a stopped withdraw", stopped_withdraw, Ending::Stopped),
        ("K24 a done cleanup", own_cleanup, Ending::Done),
        ("K24 a failed cleanup", failed_cleanup, Ending::Failed),
        ("K24 a stopped cleanup", stopped_cleanup, Ending::Stopped),
        (
            "K24 a done document cleanup",
            own_document_cleanup,
            Ending::Done,
        ),
    ] {
        rows.expect(
            &format!("K21 Enter on {name} reads the kept answer"),
            operations
                .lifecycle_answer(id)
                .map(|kept| Ending::of(kept).words()),
            Some(ending.words()),
        );
    }
    let ready = |id| {
        operations
            .lifecycle_answer(id)
            .map(MadeReady::of)
            .map(|ready| match ready {
                MadeReady::Listed {
                    tickets,
                    incomplete,
                } => Some((
                    tickets
                        .iter()
                        .map(|ticket| ticket.id.clone())
                        .collect::<Vec<_>>(),
                    incomplete,
                )),
                _ => None,
            })
    };
    rows.expect(
        "K25 a close's titles are read for the kept answer's made-ready tickets",
        ready(ready_close),
        Some(Some((vec![OTHER.to_owned()], false))),
    );
    rows.expect(
        "K25 a promotion reads none",
        ready(ready_promote),
        Some(None),
    );
    rows.expect("K27 a withdraw reads none", ready(own_withdraw), Some(None));
    rows.expect("K28 a cleanup reads none", ready(own_cleanup), Some(None));

    let activity = derived(&operations, false);
    let described = |id| row_of(&activity, id).description.clone();
    rows.holds(
        "K29 a close's own row says what it did",
        described(own_close).is_some_and(|lines| !lines.is_empty()),
    );
    rows.expect(
        "K30 a resumed lifecycle's row reads the same kept answer",
        described(resumed_close),
        described(own_close),
    );
    rows.holds(
        "K31 a pull-request close's own row reads its kept answer",
        described(own_branch).is_some(),
    );
    rows.expect(
        "K31 a resumed pull-request close's row reads it too",
        described(resumed_branch),
        described(own_branch),
    );
    rows.holds(
        "K32 a withdraw's own row reads its kept answer",
        described(own_withdraw).is_some_and(|lines| !lines.is_empty()),
    );
    rows.expect(
        "K32 a resumed withdraw's row reads it too",
        described(resumed_withdraw),
        described(own_withdraw),
    );
    rows.expect(
        "K33 a cleanup's own row reads its kept answer",
        described(own_cleanup),
        Some("Deleted the branch on the remote. Removed the copy on this computer.".to_owned()),
    );
    rows.expect(
        "K33 a resumed cleanup's row reads it too, its lifecycle row gone",
        described(resumed_cleanup),
        described(own_cleanup),
    );
    rows.expect(
        "K33 a document's cleanup's own row",
        described(own_document_cleanup),
        Some(
            "The branch was already gone from the remote. Removed the copy on this computer."
                .to_owned(),
        ),
    );
    for (name, id, kind, item) in [
        ("close", failed_close, AuthoringKind::Ticket, &ticket),
        (
            "promote",
            failed_promote,
            AuthoringKind::Document,
            &document,
        ),
        (
            "K69 K72 withdraw",
            failed_withdraw,
            AuthoringKind::Ticket,
            &ticket,
        ),
        (
            "K70 K73 cleanup",
            failed_cleanup,
            AuthoringKind::Ticket,
            &ticket,
        ),
    ] {
        let row = row_of(&activity, id);
        rows.expect(
            &format!("S19 {name}: the row's item"),
            row.item.as_ref().map(|item| (item.kind, item.id.clone())),
            Some((kind, item.clone())),
        );
        rows.holds(
            &format!("S20 {name}: a failed run offers Open…"),
            row.menu
                .iter()
                .any(|offer| offer.action == ActivityAction::Open(id)),
        );
    }

    // S21: a tidied direct close takes its created context out; a branch
    // record that committed does too, as a save does (Ruling 6a-1), whether
    // its own request or a resume's, a withdraw's included; one that wrote
    // nothing, and a pull-request promotion (which reports no checkpoint),
    // change nothing.
    let prepared = |contexts: &mut CreatedContexts| {
        contexts.finished(
            &Intent::ContextPrepare {
                root: root(),
                kind: AuthoringKind::Ticket,
                id: ticket.clone(),
                intent: manyhands::repository::ContextPrepareIntent::Edit,
            },
            &answer(
                Outcome::Success,
                ResultCode::Ok,
                Some(MutationDataDto::Context(ContextMutationDto {
                    id: TICKET.to_owned(),
                    kind: "ticket".to_owned(),
                    branch: format!("manyhands/ticket/{TICKET}"),
                    worktree: format!("{ROOT}/.manyhands/worktrees/{TICKET}"),
                    created: true,
                })),
                Effects::not_requested(),
            ),
        );
    };
    let context = ContextKey::new(ROOT, ItemDtoKind::Ticket, TICKET);
    let committed = Effects {
        checkpoint: CheckpointEffect::Committed,
        ..Effects::not_requested()
    };
    let promotion = MutationDataDto::PullRequestPromotion(Box::new(
        manyhands::repository::PullRequestPromotionMutationDto::from_stored_for_testing(&json!({
            "type": "pull_request_promotion",
            "item_id": DOCUMENT,
            "publication": "published",
            "primary_holds": false,
            "pull_request": null,
            "blockers": [],
        }))
        .expect("a pull-request promotion's data"),
    ));
    for (name, intent, data, effects, taken) in [
        (
            "K74 a tidied direct close",
            close(),
            direct(ItemDtoKind::Ticket, TICKET),
            Effects::not_requested(),
            true,
        ),
        (
            "K75 a new branch that committed",
            close(),
            branch("new_branch"),
            committed.clone(),
            true,
        ),
        (
            "K76 a pull-request close that committed",
            close(),
            branch("close"),
            committed.clone(),
            true,
        ),
        (
            "K76 a pull-request close that wrote nothing",
            close(),
            branch("close"),
            Effects::not_requested(),
            false,
        ),
        (
            "K76 a pull-request promotion",
            promote(),
            promotion,
            Effects::not_requested(),
            false,
        ),
        (
            "K77 a withdraw's own request that committed",
            withdraw(),
            branch("withdraw"),
            committed.clone(),
            true,
        ),
        (
            "K77 a withdraw's own request that wrote nothing",
            withdraw(),
            branch("withdraw"),
            Effects::not_requested(),
            false,
        ),
        (
            "K77 a resumed withdraw that committed",
            resume(LISTED),
            branch("withdraw"),
            committed.clone(),
            true,
        ),
        (
            "K77 a resumed withdraw that wrote nothing",
            resume(LISTED),
            branch("withdraw"),
            Effects::not_requested(),
            false,
        ),
        // K78: a cleanup that went past the remote's branch with nothing
        // pending removed the item's copy; one that stopped did not, and one
        // that has not gone past the branch has not.
        (
            "K78 a cleanup that deleted the remote's branch",
            clean_up(),
            cleaned("ticket", TICKET, Some("deleted"), None),
            Effects::not_requested(),
            true,
        ),
        (
            "K78 a cleanup with no remote branch to delete",
            clean_up(),
            cleaned("ticket", TICKET, Some("none"), None),
            Effects::not_requested(),
            true,
        ),
        (
            "K78 a resumed cleanup that finished",
            resume(LISTED),
            cleaned("ticket", TICKET, Some("absent"), None),
            Effects::not_requested(),
            true,
        ),
        (
            "K78 a cleanup that stopped",
            clean_up(),
            cleaned("ticket", TICKET, Some("deleted"), Some("recovery_required")),
            Effects::not_requested(),
            false,
        ),
        (
            "K78 a cleanup not past the remote's branch",
            clean_up(),
            cleaned("ticket", TICKET, None, None),
            Effects::not_requested(),
            false,
        ),
    ] {
        let mut contexts = CreatedContexts::default();
        prepared(&mut contexts);
        rows.holds(
            &format!("{name}: the context is made first"),
            contexts.contains(&context),
        );
        contexts.finished(
            &intent,
            &answer(Outcome::Success, ResultCode::Ok, Some(data), effects),
        );
        rows.expect(
            &format!("{name}: its context is out"),
            !contexts.contains(&context),
            taken,
        );
    }

    // S22, S23, S24: the conflict sheet's source of a finished request or a
    // pending row, and the conflict an answer stopped on.
    let mut conflicts = Operations::default();
    let direct_close = queue(&mut conflicts, 1, close());
    finish(&mut conflicts, direct_close, child_conflict());
    let branch_close = queue(&mut conflicts, 2, close());
    finish(
        &mut conflicts,
        branch_close,
        branch_conflict("ticket close"),
    );
    let branch_promote = queue(&mut conflicts, 3, promote());
    finish(
        &mut conflicts,
        branch_promote,
        branch_conflict("document promote"),
    );
    let branch_withdraw = queue(&mut conflicts, 4, withdraw());
    finish(
        &mut conflicts,
        branch_withdraw,
        branch_conflict("ticket withdraw-closure"),
    );
    // K81: a cleanup has no child, so none of its answers is a conflict: a
    // host stop and a stop with a reason pending open no sheet.
    let host_cleanup = queue(&mut conflicts, 5, clean_up());
    finish(
        &mut conflicts,
        host_cleanup,
        answer(
            Outcome::Partial,
            ResultCode::HostApprovalRequired,
            Some(host_stop()),
            Effects::not_requested(),
        ),
    );
    let stopped_cleanup = queue(&mut conflicts, 6, clean_up());
    finish(
        &mut conflicts,
        stopped_cleanup,
        answer(
            Outcome::Partial,
            ResultCode::RecoveryRequired,
            Some(cleaned("ticket", TICKET, None, Some("recovery_required"))),
            Effects::not_requested(),
        ),
    );
    let sourced = |id: DesktopRequestId, pull_request: bool| {
        let request = conflicts.request(id).expect("the request");
        Entry::of_request(request, &conflicts, pull_request).map(|entry| entry.source())
    };
    rows.expect(
        "K79 a close's own child conflict",
        sourced(direct_close, false),
        Some(SheetSource::Close(Some(direct_close))),
    );
    rows.expect(
        "K86 a pull-request close's own child conflict",
        sourced(branch_close, true),
        Some(SheetSource::Close(Some(branch_close))),
    );
    rows.expect(
        "K79 a direct promote's own child conflict",
        sourced(branch_promote, false),
        Some(SheetSource::Merge(Some(branch_promote))),
    );
    rows.expect(
        "K90c a pull-request promote's own child conflict",
        sourced(branch_promote, true),
        Some(SheetSource::Approve(Some(branch_promote))),
    );
    rows.expect(
        "K80 a withdraw's own child conflict",
        sourced(branch_withdraw, true),
        Some(SheetSource::Withdraw(Some(branch_withdraw))),
    );
    rows.expect(
        "K81 a cleanup's host stop opens no sheet",
        sourced(host_cleanup, true),
        None,
    );
    rows.expect(
        "K81 a cleanup that stopped opens no sheet",
        sourced(stopped_cleanup, false),
        None,
    );
    rows.expect(
        "K81 a cleanup's answers name no conflict",
        [host_cleanup, stopped_cleanup].map(|id| conflicts.review(id).is_none()),
        [true, true],
    );
    // Final review M-2: a resume whose answer stopped on a lifecycle's child
    // conflict reads the verb of the row it names, as the rows last read list
    // it; a row not listed reads as its kind's (a ticket's, a close).
    let resumed_conflict = queue(&mut conflicts, 7, resume(LISTED));
    finish(&mut conflicts, resumed_conflict, child_conflict());
    let resume_source = |conflicts: &Operations| {
        let request = conflicts.request(resumed_conflict).expect("the request");
        Entry::of_request(request, conflicts, true).map(|entry| entry.source())
    };
    rows.expect(
        "M-2 a resume of a row not listed reads as its kind's",
        resume_source(&conflicts),
        Some(SheetSource::Close(None)),
    );
    let stamp = conflicts.load_pending(ROOT.to_owned());
    conflicts.apply_pending(
        stamp,
        ReadResult::Ok(OperationListDto {
            items: vec![OperationDto {
                operation_id: Some(PARENT.to_owned()),
                attribution: manyhands::repository::OperationAttributionDto {
                    command: Some("ticket withdraw-closure".to_owned()),
                    ..Default::default()
                },
                ..pending_row(OperationAction::Close, TICKET)
            }],
            complete: true,
        }),
    );
    rows.expect(
        "M-2 a resume of a withdraw's listed row reads as the withdraw's",
        resume_source(&conflicts),
        Some(SheetSource::Withdraw(None)),
    );
    // K83: a withdraw's listed row is a `Close` row, so it reads as its
    // kind's: Review changes… on it resumes the row.
    let withdrawn_row = OperationDto {
        attribution: manyhands::repository::OperationAttributionDto {
            command: Some("ticket withdraw-closure".to_owned()),
            ..Default::default()
        },
        ..pending_row(OperationAction::Close, TICKET)
    };
    rows.expect(
        "K83 a withdraw's listed row is a close row's candidate",
        candidates(&OperationListDto {
            items: vec![withdrawn_row],
            complete: true,
        })
        .into_iter()
        .map(|candidate| (candidate.source, candidate.item.to_string()))
        .collect::<Vec<_>>(),
        vec![(PendingSource::Close, TICKET.to_owned())],
    );
    // K84: a cleanup's row is listed as a close's or a promote's, by its
    // action, and its conflict read settles: it has no child, so Review
    // changes… is never offered on it.
    let cleanup_rows = |action, item| OperationListDto {
        items: vec![OperationDto {
            attribution: manyhands::repository::OperationAttributionDto {
                command: Some("context cleanup".to_owned()),
                ..Default::default()
            },
            ..pending_row(action, item)
        }],
        complete: true,
    };
    for (name, action, item, source) in [
        (
            "ticket",
            OperationAction::Close,
            TICKET,
            PendingSource::Close,
        ),
        (
            "document",
            OperationAction::Promote,
            DOCUMENT,
            PendingSource::Promote,
        ),
    ] {
        let candidates = candidates(&cleanup_rows(action, item));
        rows.expect(
            &format!("K84 a {name} cleanup's row is a candidate of its kind"),
            candidates
                .iter()
                .map(|candidate| (candidate.source, candidate.item.to_string()))
                .collect::<Vec<_>>(),
            vec![(source, item.to_owned())],
        );
        rows.expect(
            &format!("K84 a {name} cleanup's row offers no Review changes…"),
            crate::desktop::services::pending_conflicts::offered(
                &candidates,
                &[crate::desktop::services::pending_conflicts::Probe::Settled],
            ),
            Vec::<usize>::new(),
        );
    }
    for (name, source, pull_request, expected) in [
        (
            "close",
            PendingSource::Close,
            false,
            SheetSource::Close(None),
        ),
        (
            "close",
            PendingSource::Close,
            true,
            SheetSource::Close(None),
        ),
        (
            "promote",
            PendingSource::Promote,
            false,
            SheetSource::Merge(None),
        ),
        (
            "promote",
            PendingSource::Promote,
            true,
            SheetSource::Approve(None),
        ),
    ] {
        let conflict = PendingConflict {
            operation_id: OperationId::parse(PARENT).unwrap(),
            source,
            item: ticket.clone(),
            kind: ItemDtoKind::Ticket,
            slug: None,
            folder: None,
        };
        rows.expect(
            &format!("K82 a pending {name} row (pull request {pull_request})"),
            Entry::of_pending(root(), &conflict, pull_request, None).source(),
            expected,
        );
    }
    let review = conflicts.review(direct_close).cloned();
    rows.expect(
        "K85 a direct close's child conflict names its item",
        review.map(|review| {
            (
                review.of,
                review.operation_id.to_string(),
                review.item.map(|(item, kind)| (item.to_string(), kind)),
            )
        }),
        Some((
            ReviewOf::Lifecycle,
            PARENT.to_owned(),
            Some((TICKET.to_owned(), ItemDtoKind::Ticket)),
        )),
    );
    let review = conflicts.review(branch_close).cloned();
    rows.expect(
        "K86 a branch record's child conflict names no item",
        review.map(|review| (review.of, review.item)),
        Some((ReviewOf::Synchronization, None)),
    );
    let review = conflicts.review(branch_withdraw).cloned();
    rows.expect(
        "K87 a withdraw's child conflict names no item either",
        review.map(|review| (review.of, review.item)),
        Some((ReviewOf::Synchronization, None)),
    );

    // S25, S55: the sheet's verb, and its note by it: the close's and the
    // direct merge's as today; a pull-request promote's carries its verb
    // and says nothing of a merge.
    for (name, source, lifecycle) in [
        (
            "close",
            SheetSource::Close(None),
            Some((LifecycleVerb::Close, None)),
        ),
        (
            "merge",
            SheetSource::Merge(None),
            Some((LifecycleVerb::Promote, None)),
        ),
        (
            "approve",
            SheetSource::Approve(None),
            Some((LifecycleVerb::Promote, None)),
        ),
        (
            "withdraw",
            SheetSource::Withdraw(None),
            Some((LifecycleVerb::Withdraw, None)),
        ),
        ("share", SheetSource::Share, None),
        ("post", SheetSource::Post, None),
        ("local", SheetSource::Local, None),
    ] {
        rows.expect(
            &format!("S25 the {name} source's verb"),
            source.lifecycle(),
            lifecycle,
        );
    }
    rows.expect(
        "K90a the close's note",
        SheetSource::Close(None).note("main"),
        NOTE_CLOSE.to_owned(),
    );
    rows.expect(
        "K90b the direct merge's note",
        SheetSource::Merge(None).note("main"),
        NOTE_MERGE.to_owned(),
    );
    let withdrawal = SheetSource::Withdraw(None).note("main");
    rows.expect(
        "K90d the withdraw's note",
        withdrawal.clone(),
        NOTE_WITHDRAW.to_owned(),
    );
    rows.holds(
        "K90d the withdraw's note says neither a close nor a merge",
        withdrawal != NOTE_CLOSE && withdrawal != NOTE_MERGE && !withdrawal.contains("merge"),
    );
    let approve = SheetSource::Approve(None).note("main");
    rows.holds(
        "K90c the pull-request promote's note merges nothing",
        approve != NOTE_MERGE && !approve.contains("merge"),
    );

    // S27, S28, S29: a listed row of a close or a promote is the lifecycle
    // of its item, its kind by its action; its Activity row reads "Still
    // running…", disabled, while that lifecycle is in flight (K94), and
    // Resume otherwise.
    for (name, action, command, kind, item) in [
        (
            "close",
            OperationAction::Close,
            None,
            ItemDtoKind::Ticket,
            TICKET,
        ),
        (
            "promote",
            OperationAction::Promote,
            None,
            ItemDtoKind::Document,
            DOCUMENT,
        ),
        (
            "K95 withdraw",
            OperationAction::Close,
            Some("ticket withdraw-closure"),
            ItemDtoKind::Ticket,
            TICKET,
        ),
        (
            "K96 K97 cleanup",
            OperationAction::Close,
            Some("context cleanup"),
            ItemDtoKind::Ticket,
            TICKET,
        ),
        (
            "K96 K97 a document's cleanup",
            OperationAction::Promote,
            Some("context cleanup"),
            ItemDtoKind::Document,
            DOCUMENT,
        ),
    ] {
        let listed = OperationDto {
            attribution: manyhands::repository::OperationAttributionDto {
                command: command.map(str::to_owned),
                ..Default::default()
            },
            ..pending_row(action, item)
        };
        rows.expect(
            &format!("S27, S28 the {name} row"),
            LifecycleRow::of(&listed).map(|row| (row.kind, row.item, row.operation)),
            Some((kind, item.to_owned(), LISTED.to_owned())),
        );
        let mut pending = Operations::default();
        let stamp = pending.load_pending(ROOT.to_owned());
        pending.apply_pending(
            stamp,
            ReadResult::Ok(OperationListDto {
                items: vec![listed],
                complete: true,
            }),
        );
        for (running, label, enabled) in [(true, STILL_RUNNING, false), (false, RESUME, true)] {
            let shown = derived(&pending, running);
            let key = RowKey::Pending {
                root: ROOT.to_owned(),
                operation: LISTED.to_owned(),
            };
            rows.expect(
                &format!("K94 the {name} row while running is {running}"),
                shown
                    .iter()
                    .find(|row| row.key == key)
                    .and_then(|row| row.button.as_ref())
                    .map(|offer| (offer.label.as_str(), offer.enabled)),
                Some((label, enabled)),
            );
        }
    }

    assert!(
        rows.0.is_empty(),
        "LP2's rows that fail:\n{}",
        rows.0.join("\n")
    );
}

/// R-46: a close-or-promote pattern in a file the ledger does not list is a
/// place the sweep missed. The patterns and the list are the ledger's
/// (Appendix C section 7, revision 4), copied; `view/conflict/submit.rs` is
/// listed and no longer matches, since its places now ask `SheetSource`.
#[test]
fn no_lifecycle_match_outside_the_ledger() {
    const ALLOWED: &[&str] = &[
        "model/activity/copy/states.rs",
        "model/activity/intent_words.rs",
        "model/activity/lifecycle_lines.rs",
        "model/activity/requests.rs",
        "model/activity/requests/offers.rs",
        "model/activity/rows.rs",
        "model/activity/states/pending.rs",
        "model/lifecycle_lock.rs",
        "model/operations.rs",
        "model/operations/lifecycle.rs",
        "model/operations/pending.rs",
        "model/operations/progress.rs",
        "model/operations/review.rs",
        "services/created_contexts.rs",
        "services/mod.rs",
        "services/pending_conflicts.rs",
        "services/requests.rs",
        "services/requests/build.rs",
        "services/resends.rs",
        "services/scheduler/reconfigure.rs",
        "services/worker.rs",
        "view/activity/actions.rs",
        "view/confirm.rs",
        // Added by Ruling 6b-2: `SheetSource::lifecycle` (S25, S55).
        "view/conflict.rs",
        "view/conflict/entry.rs",
        "view/conflict/submit.rs",
        "view/drafts/row_actions.rs",
        "view/item.rs",
        "view/item/header.rs",
        "view/item/lock.rs",
        "view/lifecycle.rs",
        "view/lifecycle/actions.rs",
        "view/lifecycle/confirm.rs",
        "view/lifecycle/made_ready.rs",
        "view/lifecycle/outcome.rs",
        "view/lifecycle/prepare.rs",
        "view/lifecycle/repair.rs",
        "view/lifecycle/republish.rs",
        "view/lifecycle/resumed.rs",
        "view/lifecycle/running.rs",
        "view/operations.rs",
        "view/operations/resume.rs",
        "view/workspace/activity.rs",
        "view/workspace/activity_facts.rs",
    ];
    let found = scan(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src/desktop"));
    let outside: Vec<String> = found
        .iter()
        .filter(|(file, _)| !ALLOWED.contains(&file.as_str()))
        .map(|(file, lines)| format!("{file}: lines {lines:?}"))
        .collect();
    assert!(
        outside.is_empty(),
        "a close-or-promote match outside the ledger's list; list it with its outcome:\n{}",
        outside.join("\n")
    );
}

/// The files of `desktop` that match a pattern, by their path under it, with
/// their matching lines.
fn scan(desktop: &Path) -> Vec<(String, Vec<usize>)> {
    let mut files = Vec::new();
    walk(desktop, desktop, &mut files);
    files.sort();
    let mut found = Vec::new();
    for relative in files {
        let text = fs::read_to_string(desktop.join(&relative)).expect("a source file");
        let lines: Vec<usize> = text
            .lines()
            .enumerate()
            .filter(|(_, line)| !line.trim_start().starts_with("//"))
            .filter(|(_, line)| PATTERNS.iter().any(|pattern| pattern.matches(line)))
            .map(|(n, _)| n + 1)
            .collect();
        if !lines.is_empty() {
            found.push((relative, lines));
        }
    }
    found
}

/// Whether `relative` is a test-only file: its name ends `_tests.rs`, it is
/// under a directory whose name ends `_tests`, under `test_support/`, or it
/// is one of the `cfg(all(test, feature = "desktop-test-support"))` modules
/// not named for tests.
fn test_only(relative: &str) -> bool {
    const NAMED: &[&str] = &[
        "view/harness.rs",
        "view/activity_support.rs",
        "view/polling_window.rs",
        "view/item/composer/test_bench.rs",
        "view/item/composer/place/test_access.rs",
        "view/operations/attention_support.rs",
        "view/quit_support.rs",
        "view/settings/polling_support.rs",
        "services/scheduler_support.rs",
    ];
    let mut parts: Vec<&str> = relative.split('/').collect();
    let name = parts.pop().unwrap_or_default();
    name.ends_with("_tests.rs")
        || parts
            .iter()
            .any(|part| part.ends_with("_tests") || *part == "test_support")
        || NAMED.contains(&relative)
}

fn walk(base: &Path, folder: &Path, files: &mut Vec<String>) {
    for entry in fs::read_dir(folder).expect("a source folder") {
        let path = entry.expect("a source entry").path();
        if path.is_dir() {
            walk(base, &path, files);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            let relative = path
                .strip_prefix(base)
                .expect("under the base")
                .to_string_lossy()
                .replace('\\', "/");
            if !test_only(&relative) {
                files.push(relative);
            }
        }
    }
}

/// One alternative of a pattern, as the ledger's regular expressions are
/// written: an optional leading `\b`, a literal, one of `tails`, an optional
/// trailing `\b`.
struct Alt {
    lead: bool,
    literal: &'static str,
    tails: &'static [&'static str],
    trail: bool,
}

struct Pattern(&'static [Alt]);

fn word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

impl Pattern {
    fn matches(&self, line: &str) -> bool {
        self.0.iter().any(|alt| {
            line.match_indices(alt.literal).any(|(at, _)| {
                if alt.lead && line[..at].chars().next_back().is_some_and(word) {
                    return false;
                }
                let after = &line[at + alt.literal.len()..];
                alt.tails.iter().any(|tail| {
                    after
                        .strip_prefix(tail)
                        .is_some_and(|rest| !alt.trail || !rest.chars().next().is_some_and(word))
                })
            })
        })
    }
}

const fn alt(
    lead: bool,
    literal: &'static str,
    tails: &'static [&'static str],
    trail: bool,
) -> Alt {
    Alt {
        lead,
        literal,
        tails,
        trail,
    }
}

/// A whole word (`\bword\b`).
const fn whole(literal: &'static str) -> Alt {
    alt(true, literal, &[""], true)
}

/// Section 7's patterns, in its order. Each `\b(A|B)\b` is one alternative
/// per word.
static PATTERNS: &[Pattern] = &[
    // 1: \b(TicketClose|DocumentPromote|TicketWithdrawClosure|ContextCleanup)\b
    Pattern(&[
        whole("TicketClose"),
        whole("DocumentPromote"),
        whole("TicketWithdrawClosure"),
        whole("ContextCleanup"),
    ]),
    // 2: MutationDataDto::(Lifecycle|PullRequestClosure|PullRequestPromotion|ContextCleanup)\b
    Pattern(&[alt(
        false,
        "MutationDataDto::",
        &[
            "Lifecycle",
            "PullRequestClosure",
            "PullRequestPromotion",
            "ContextCleanup",
        ],
        true,
    )]),
    // 3: PreviewDetailsDto::(Lifecycle|PullRequestClosure|PullRequestPromotion|ContextCleanup)\b
    Pattern(&[alt(
        false,
        "PreviewDetailsDto::",
        &[
            "Lifecycle",
            "PullRequestClosure",
            "PullRequestPromotion",
            "ContextCleanup",
        ],
        true,
    )]),
    // 4: \b(LifecycleMutationDto|LifecycleWayOut|PullRequestClosureMutationDto|
    //    PullRequestPromotionMutationDto|ContextCleanupMutationDto)\b
    Pattern(&[
        whole("LifecycleMutationDto"),
        whole("LifecycleWayOut"),
        whole("PullRequestClosureMutationDto"),
        whole("PullRequestPromotionMutationDto"),
        whole("ContextCleanupMutationDto"),
    ]),
    // 5: OperationAction::(Close|Promote)\b
    Pattern(&[alt(false, "OperationAction::", &["Close", "Promote"], true)]),
    // 6: \b(lifecycle_data|lifecycle_answer|lifecycle_answered|lifecycle_of|lock_words|
    //    locked_text|lifecycle_verb|lifecycle_item)\b, and (Ruling 6c-2)
    //    \b(lock_words_of|locked_text_of|lock_held)\b
    Pattern(&[
        whole("lifecycle_data"),
        whole("lifecycle_answer"),
        whole("lifecycle_answered"),
        whole("lifecycle_of"),
        whole("lock_words"),
        whole("locked_text"),
        // Ruling 6c-2's lock-words places.
        whole("lock_words_of"),
        whole("locked_text_of"),
        whole("lock_held"),
        whole("lifecycle_verb"),
        whole("lifecycle_item"),
    ]),
    // 7: \b(LifecycleRow|ResumeLifecycle|LifecycleVerb)\b|\blifecycle::item_of\b
    Pattern(&[
        whole("LifecycleRow"),
        whole("ResumeLifecycle"),
        whole("LifecycleVerb"),
        whole("lifecycle::item_of"),
    ]),
    // 8: "(ticket close|document promote|context cleanup|ticket withdraw-closure)"
    Pattern(&[
        alt(false, "\"ticket close\"", &[""], false),
        alt(false, "\"document promote\"", &[""], false),
        alt(false, "\"context cleanup\"", &[""], false),
        alt(false, "\"ticket withdraw-closure\"", &[""], false),
    ]),
    // 9: \b(StepKey|stage_step|steps_by_kind|outcome_lines|stage_words)\b|\bReach::|
    //    \bMadeReady::of\b
    Pattern(&[
        whole("StepKey"),
        whole("stage_step"),
        whole("steps_by_kind"),
        whole("outcome_lines"),
        whole("stage_words"),
        alt(true, "Reach::", &[""], false),
        whole("MadeReady::of"),
    ]),
    // 10: \b(SheetSource|PendingSource)::(Close|Merge|Promote)\b|\bReviewOf::Lifecycle\b
    Pattern(&[
        alt(true, "SheetSource::", &["Close", "Merge", "Promote"], true),
        alt(
            true,
            "PendingSource::",
            &["Close", "Merge", "Promote"],
            true,
        ),
        whole("ReviewOf::Lifecycle"),
    ]),
    // Ruling 6b-2: the helpers Task 6b added, as words: \blifecycle_verb\(|\blifecycle_item\(|
    // \bLifecycleVerb::|\bSheetSource::(Approve|lifecycle)\b|\bpublished_item\b
    Pattern(&[
        alt(true, "lifecycle_verb(", &[""], false),
        alt(true, "lifecycle_item(", &[""], false),
        alt(true, "LifecycleVerb::", &[""], false),
        alt(true, "SheetSource::", &["Approve", "lifecycle"], true),
        whole("published_item"),
    ]),
    // Ruling 7-4: the path and the plan Task 7 added: \bLifecyclePath::|\bwithout_preview\(|
    // \bPlan::
    Pattern(&[
        alt(true, "LifecyclePath::", &[""], false),
        alt(true, "without_preview(", &[""], false),
        alt(true, "Plan::", &[""], false),
    ]),
];

/// A root that is not valid UTF-8 still has a lock: the key made of the
/// path is the one the lifecycle's request matches, where a conversion
/// that refused the path would have left the item unlocked.
#[cfg(unix)]
#[test]
fn a_root_that_is_not_utf8_still_locks_its_lifecycle() {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt, path::PathBuf};

    let root = PathBuf::from(OsStr::from_bytes(b"/tmp/not-utf8-\xff"));
    assert!(root.to_str().is_none());
    let request = Intent::TicketClose {
        root: root.clone(),
        id: item_id(TICKET),
    };
    let key = LockKey::new(&crate::desktop::model::stamp::repo_key(&root), TICKET);
    assert!(lifecycle_of(&request, &key, &[]));
    assert!(!lifecycle_of(&request, &LockKey::new(ROOT, TICKET), &[]));
}

/// Distinct roots never share a lock: two roots that differ only in bytes
/// that are not valid UTF-8, and a root that holds U+FFFD itself, each
/// lock their own item and no other's.
#[cfg(unix)]
#[test]
fn roots_that_differ_only_in_invalid_bytes_lock_apart() {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt, path::PathBuf};

    let roots = [
        PathBuf::from(OsStr::from_bytes(b"/repos/\xff")),
        PathBuf::from(OsStr::from_bytes(b"/repos/\xfe")),
        PathBuf::from("/repos/\u{FFFD}"),
    ];
    for (at, root) in roots.iter().enumerate() {
        let request = Intent::TicketClose {
            root: root.clone(),
            id: item_id(TICKET),
        };
        for (other, key_root) in roots.iter().enumerate() {
            let key = LockKey::new(&crate::desktop::model::stamp::repo_key(key_root), TICKET);
            assert_eq!(
                lifecycle_of(&request, &key, &[]),
                at == other,
                "{at} {other}"
            );
        }
    }
}
