//! The lifecycle dialog's outcomes that a local-only repository cannot
//! reach (D5 decision 9): a refused remote deletion (P6) and each way out of
//! L1 with its button or guidance. The credential stops, with D4's
//! recovery, are `credential_tests.rs`, over these helpers. Each answer is canned, built from library types, and names the
//! library test that produces the real one; nothing is asserted of the
//! repository.
//!
//! Most are put in the request model as finished requests through
//! `Operations::apply`, and the dialog is opened on them from the
//! operation area's Open…. Two run a real close, held once its library call
//! returned and answered with the canned envelope
//! (`hold_job_return_answering`).

use std::path::Path;

use gpui_kit::TestAppContext;
use manyhands::{
    repository::{
        ContextCleanupPreviewDto, ContextCleanupPreviewType, DocumentPromoteInput, ItemDtoKind,
        LifecycleBlocker, LifecycleCleanupPendingReason, LifecycleCleanupState,
        LifecycleIntegrationKind, LifecycleMadeReadyState, LifecycleMutationDto,
        LifecycleMutationType, LifecyclePathChangeDto, LifecyclePathChangeKind,
        LifecyclePlannedClosureDto, LifecyclePlannedPublication, LifecyclePublicationPendingReason,
        LifecyclePublicationState, LifecycleRecording, Mutation, MutationDataDto, OperationId,
        PrepareDataDto, PreviewDetailsDto, PullRequestClosureAction, PullRequestClosureMutationDto,
        PullRequestClosurePreviewDto, PullRequestClosurePreviewType, PullRequestDto,
        PullRequestPromotionMutationDto, PullRequestPromotionPreviewDto,
        PullRequestPromotionPreviewType, PullRequestPromotionSituation, RequestId,
        TicketCloseInput,
    },
    results::{
        CheckpointEffect, CleanupEffect, DiscoveryEffect, Effects, Envelope, IntegrationEffect,
        Outcome, PublicationEffect, RecoveryAction, RecoveryActionKind, ResultCode, Scope,
        WriteEffect,
    },
};

use serde_json::json;

use super::{
    outcome::{ENDING_FAILED, OPEN_REPOSITORY_DETAILS, SHARED, STATE_DONE, STATE_FAILED, merged},
    privacy_promote_tests::saved_document,
    stages::Stage,
    tests::{
        DOCUMENT, TICKET, closes, dialog, open, pane, request, saved_ticket, shell, shown, ticket,
        until_present,
    },
};
use crate::desktop::{
    model::{
        activity::rows::{ActivityAction, RowKey},
        navigation::OpenTarget,
        operations::HISTORY_UNRESOLVED_GUIDANCE,
    },
    services::{
        JobKind,
        requests::{DesktopRequest, DesktopRequestId, Intent, Lane, RequestState},
        worker::WorkerEvent,
    },
    test_support::fixtures::item_id,
    view::{
        activity_support::{act, offered, refresh, row},
        harness::{Shell, key},
        item::LIFECYCLE_ACTION,
        operations::OPEN_LIFECYCLE,
        settings::Shown,
    },
};

const OPERATION: &str = "01ARZ3NDEKTSV4RRFFQ69G5FY1";
const OID: &str = "0123456789012345678901234567890123456789";
/// Fabricated requests stand far above the worker's own numbering.
pub(super) const FABRICATED: u64 = 3_000_000;

/// A lifecycle's data for the item `id` of `kind` that reached main,
/// merged, published and tidied up, naming `blockers`.
pub(super) fn reached(
    kind: ItemDtoKind,
    id: &str,
    blockers: Vec<LifecycleBlocker>,
) -> LifecycleMutationDto {
    let closes = kind == ItemDtoKind::Ticket;
    LifecycleMutationDto {
        r#type: LifecycleMutationType::Lifecycle,
        kind,
        item_id: id.to_owned(),
        recording: closes.then_some(LifecycleRecording::Record),
        checkpoint_oid: closes.then(|| OID.to_owned()),
        integration: Some(LifecycleIntegrationKind::Merged),
        integration_oid: Some(OID.to_owned()),
        publication: Some(LifecyclePublicationState::Published),
        publication_oid: Some(OID.to_owned()),
        publication_pending: None,
        cleanup: Some(LifecycleCleanupState::Complete),
        cleanup_pending: None,
        blockers,
        made_ready: closes.then(Vec::new),
        made_ready_state: closes.then_some(LifecycleMadeReadyState::IndexPending),
    }
}

/// Data that names the item and nothing of how far it got, with
/// `blockers`: a stop before main was reached.
pub(super) fn short_of_main(
    kind: ItemDtoKind,
    id: &str,
    blockers: Vec<LifecycleBlocker>,
) -> LifecycleMutationDto {
    LifecycleMutationDto {
        recording: None,
        checkpoint_oid: None,
        integration: None,
        integration_oid: None,
        publication: None,
        publication_oid: None,
        cleanup: None,
        made_ready_state: (kind == ItemDtoKind::Ticket)
            .then_some(LifecycleMadeReadyState::NotComputed),
        ..reached(kind, id, blockers)
    }
}

/// Effects of a run that reached main and published it, its tidy-up as
/// `cleanup` says.
pub(super) fn reached_effects(cleanup: CleanupEffect) -> Effects {
    Effects {
        write: WriteEffect::NotRequested,
        checkpoint: CheckpointEffect::Committed,
        discovery: DiscoveryEffect::Pending,
        publication: PublicationEffect::Published,
        integration: IntegrationEffect::Complete,
        cleanup,
        commit_oid: Some(OID.to_owned()),
    }
}

/// A canned answer of `command` in `root`: `code`, as `outcome`, with
/// `data`, `effects` and `recovery`, naming `request`.
#[allow(clippy::too_many_arguments)]
pub(super) fn answer(
    command: &str,
    root: &Path,
    code: ResultCode,
    outcome: Outcome,
    data: LifecycleMutationDto,
    effects: Effects,
    recovery: Vec<RecoveryAction>,
    request: RequestId,
) -> Envelope<MutationDataDto> {
    let mut envelope = Envelope::<MutationDataDto>::classified_mutation(
        command,
        Scope {
            repository: Some(key(root)),
            item_id: Some(data.item_id.clone()),
            ..Scope::default()
        },
        false,
        code,
        Effects::not_requested(),
        false,
    );
    envelope.outcome = outcome;
    envelope.effects = effects;
    envelope.recovery = recovery;
    envelope.request_id = Some(request.to_string());
    envelope.operation_id = Some(OPERATION.to_owned());
    envelope.data = Some(MutationDataDto::Lifecycle(Box::new(data)));
    envelope
}

pub(super) fn retry(request: RequestId) -> RecoveryAction {
    RecoveryAction::new(
        RecoveryActionKind::RequestRetry,
        [("request_id", request.to_string().into())],
    )
}

fn cancel(request: RequestId) -> RecoveryAction {
    RecoveryAction::new(
        RecoveryActionKind::RequestCancel,
        [("request_id", request.to_string().into())],
    )
}

pub(super) fn inspect(root: &Path) -> RecoveryAction {
    RecoveryAction::new(
        RecoveryActionKind::RepoInspect,
        [("root", key(root).into())],
    )
}

fn resume() -> RecoveryAction {
    RecoveryAction::for_operation(RecoveryActionKind::OperationResume, OPERATION, [])
}

pub(super) fn intent(root: &Path, kind: ItemDtoKind) -> Intent {
    match kind {
        ItemDtoKind::Ticket => Intent::TicketClose {
            root: root.to_owned(),
            id: item_id(TICKET),
        },
        ItemDtoKind::Document => Intent::DocumentPromote {
            root: root.to_owned(),
            id: item_id(DOCUMENT),
        },
    }
}

/// Puts the request `n` of `intent`, under `request_id`, in the request
/// model, finished with `envelope`, through `Operations::apply`.
pub(super) fn finished(
    shell: &Shell,
    n: u64,
    intent: Intent,
    request_id: RequestId,
    envelope: Envelope<MutationDataDto>,
    cx: &mut TestAppContext,
) -> DesktopRequestId {
    let id = finish(shell, n, intent, request_id, envelope, cx);
    shell.operations(cx).update(cx, |_, cx| cx.notify());
    shell.run(cx);
    id
}

/// `finished`, without telling the views of it or letting their reads run:
/// for a test that reads the model and draws nothing.
pub(super) fn finish(
    shell: &Shell,
    n: u64,
    intent: Intent,
    request_id: RequestId,
    envelope: Envelope<MutationDataDto>,
    cx: &mut TestAppContext,
) -> DesktopRequestId {
    let id = DesktopRequestId(FABRICATED + n);
    let request = DesktopRequest {
        id,
        request_id,
        intent,
        confirmation: None,
        lane: Lane::User,
        attempt: 1,
        state: RequestState::Queued,
        registered_root: None,
    };
    shell.operations(cx).update(cx, |operations, _| {
        operations.apply(WorkerEvent::Queued(request));
        operations.apply(WorkerEvent::Started(id));
        operations.apply(WorkerEvent::Finished(id, Box::new(envelope)));
    });
    id
}

/// Opens the dialog on the finished request `id` from its entry's Open….
pub(super) async fn reopen(shell: &Shell, id: DesktopRequestId, cx: &mut TestAppContext) {
    act(shell, &RowKey::Request(id), OPEN_LIFECYCLE, cx);
    until_present(shell, "lifecycle-ending", cx).await;
}

/// The buttons of an outcome that a way out or a credential stop offers,
/// by their IDs, in this order, as drawn.
pub(super) fn buttons(shell: &Shell, cx: &mut TestAppContext) -> Vec<&'static str> {
    [
        "lifecycle-retry",
        "lifecycle-repair-locally",
        "lifecycle-resolve-conflict",
        "lifecycle-resume",
        "lifecycle-prepare-again",
        "lifecycle-unlock",
        "lifecycle-sharing-and-keys",
        "lifecycle-check-host",
        "lifecycle-inspect",
        "lifecycle-open-folder",
        "lifecycle-stop-and-republish",
        "lifecycle-republish",
    ]
    .into_iter()
    .filter(|id| shell.present(*id, cx))
    .collect()
}

/// L1, A3, canned: each way out of an execute result shows as the dialog's
/// button, beside its guidance where it has some, or as guidance where its
/// button is a later task's. The answers
/// are `src/repository/mutation/way_out_tests.rs`'s, one per route, whose
/// real ones are:
/// - a refused closure checkpoint merge, `RepairLocally` then the same
///   request (`tests/mutation_remote/c5_lifecycle.rs`, the
///   `ticket_close_checkpoint_merge_refused` golden): guidance, Retry,
///   Repair locally… and Open repository details;
/// - a document's child conflict under a resume
///   (`tests/mutation_remote/c5_child_conflict.rs`): guidance, Resolve
///   conflict… and Resume;
/// - a deleted shared branch (`c5_lifecycle.rs` `child_remote_branch_deleted`):
///   guidance, Stop and republish… (Task 14) and no Republish… beside it, and
///   no Retry, which the same request cannot get past;
/// - a document's refused merge (`way_out_tests.rs`
///   `an_execute_result_for_a_documents_integration_conflict_is_repair_outside`):
///   guidance to repair outside, then Retry;
/// - the repository's details alone (`c5_lifecycle.rs` `blocked_at_run`):
///   Open repository details, which opens Settings › Repositories.
#[gpui_kit::test]
async fn each_way_out_offers_its_button(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (shell, root) = shell(cx, |fixture, root| saved_ticket(fixture, root, "Ways", ""));
    let request = RequestId::new();
    let partial = |code, kind, blockers, recovery| {
        answer(
            "ticket close",
            &root,
            code,
            Outcome::Partial,
            short_of_main(kind, TICKET, blockers),
            Effects::not_requested(),
            recovery,
            request,
        )
    };
    let (ticket, document) = (ItemDtoKind::Ticket, ItemDtoKind::Document);
    let mut merge_refused = partial(
        ResultCode::RecoveryRequired,
        ticket,
        vec![LifecycleBlocker::IntegrationConflict],
        vec![retry(request), inspect(&root)],
    );
    if let Some(MutationDataDto::Lifecycle(data)) = merge_refused.data.as_mut() {
        data.recording = Some(LifecycleRecording::Record);
    }
    let rows = [
        (
            ticket,
            merge_refused,
            vec![
                "lifecycle-retry",
                "lifecycle-repair-locally",
                "lifecycle-inspect",
            ],
            2,
        ),
        (
            document,
            partial(
                ResultCode::RecoveryRequired,
                document,
                vec![
                    LifecycleBlocker::ContextConflicted,
                    LifecycleBlocker::ConflictPending,
                ],
                vec![resume()],
            ),
            vec!["lifecycle-resolve-conflict", "lifecycle-resume"],
            1,
        ),
        (
            ticket,
            partial(
                ResultCode::RemoteBranchDeleted,
                ticket,
                vec![],
                vec![cancel(request), inspect(&root)],
            ),
            vec!["lifecycle-inspect", "lifecycle-stop-and-republish"],
            3,
        ),
        (
            document,
            partial(
                ResultCode::RecoveryRequired,
                document,
                vec![LifecycleBlocker::IntegrationConflict],
                vec![retry(request), inspect(&root)],
            ),
            vec!["lifecycle-retry", "lifecycle-inspect"],
            2,
        ),
    ];
    for (n, (kind, envelope, expected, guidance)) in rows.into_iter().enumerate() {
        let id = finished(&shell, n as u64, intent(&root, kind), request, envelope, cx);
        reopen(&shell, id, cx).await;
        assert_eq!(buttons(&shell, cx), expected, "row {n}");
        assert_eq!(
            shell.rows("lifecycle-way-out", cx).len(),
            guidance,
            "row {n}: {:?}",
            shell.rows("lifecycle-way-out", cx)
        );
        shell.keys("escape", cx);
    }

    // Resume resumes the operation the answer names.
    let id = finished(
        &shell,
        10,
        intent(&root, document),
        request,
        partial(
            ResultCode::RecoveryRequired,
            document,
            vec![
                LifecycleBlocker::ContextConflicted,
                LifecycleBlocker::ConflictPending,
            ],
            vec![resume()],
        ),
        cx,
    );
    reopen(&shell, id, cx).await;
    shell.click("lifecycle-resume", cx);
    let resumed = shell.requests(cx, |request| {
        matches!(&request.intent, Intent::OperationResume { operation_id, .. }
            if *operation_id == OperationId::parse(RESUMED_OPERATION).unwrap())
    });
    assert_eq!(resumed.len(), 1, "Resume sent its operation");
    shell.until_ended(resumed[0], cx).await;
    shell.keys("escape", cx);

    // Open repository details opens the repository's details.
    let id = finished(
        &shell,
        11,
        intent(&root, ticket),
        request,
        answer(
            "ticket close",
            &root,
            ResultCode::RecoveryRequired,
            Outcome::Blocked,
            short_of_main(ticket, TICKET, vec![LifecycleBlocker::PrimaryDirty]),
            Effects::not_requested(),
            vec![inspect(&root)],
            request,
        ),
        cx,
    );
    reopen(&shell, id, cx).await;
    assert_eq!(
        shell.label("lifecycle-inspect", cx).as_deref(),
        Some(OPEN_REPOSITORY_DETAILS)
    );
    shell.click("lifecycle-inspect", cx);
    shell.run(cx);
    assert!(!shell.present("lifecycle-dialog", cx));
    // The Add repository sheet, checking the repository, not Settings
    // (Wave 04 Cycle 05a AW-4, decision 13; E-8).
    let shown = shell
        .workspace
        .read_with(cx, |workspace, cx| workspace.settings_shown(cx));
    assert!(matches!(shown, Shown::Tabs));
    assert!(shell.present("add-sheet", cx), "AW-4 opens the Add sheet");
    assert!(
        shell.holds_focus("add-path", cx),
        "AW-4 lands on the Add folder (G1)"
    );
}

/// P6, canned (decision 9): a remote that refuses the shared branch's
/// deletion cannot be reached here. The answer is the library's
/// (`tests/mutation_remote/c5_lifecycle.rs` `deletion_rejected`, the
/// `ticket_close_deletion_rejected` golden: `push_rejected`, partial, merged,
/// published, cleanup pending `remote_deletion_rejected`, `request.retry`).
/// The preview is this repository's, with a remote as
/// `a_remote_preview_shares_with_origin` cans it. The dialog says Failed,
/// with every step checked but the tidy-up, which failed; merged and shared
/// are reported apart from the tidy-up, and Enter retries the same request.
#[gpui_kit::test]
async fn cleanup_refused_is_failed_with_retry(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (shell, root) = shell(cx, |fixture, root| {
        saved_ticket(fixture, root, "Refused", "")
    });
    let mut prepared = shell
        .fixture
        .service()
        .prepare(&Mutation::TicketClose(TicketCloseInput {
            root: root.clone(),
            id: item_id(TICKET),
        }));
    let Some(manyhands::repository::PrepareDataDto::Preview(preview)) = prepared.data.as_mut()
    else {
        panic!("the close is ready");
    };
    let PreviewDetailsDto::Lifecycle(details) = &mut preview.details else {
        panic!("a lifecycle preview");
    };
    details.remote = Some("origin".to_owned());
    details.publication = LifecyclePlannedPublication::Publish;
    details.cleanup.remote_branch = true;
    shell.backend.answer_next_prepare("ticket close", prepared);
    super::tests::open(&shell, ticket(&root), cx);
    shell.click(LIFECYCLE_ACTION, cx);
    until_present(&shell, "lifecycle-confirm", cx).await;

    let mut data = reached(ItemDtoKind::Ticket, TICKET, vec![]);
    data.cleanup = Some(LifecycleCleanupState::Pending);
    data.cleanup_pending = Some(LifecycleCleanupPendingReason::RemoteDeletionRejected);
    // The canned answer names a request of its own: the dialog retries the
    // request it sent, whatever the answer names.
    let canned = RequestId::new();
    let gate = shell.backend.hold_job_return_answering(
        JobKind::TicketClose,
        answer(
            "ticket close",
            &root,
            ResultCode::PushRejected,
            Outcome::Partial,
            data,
            reached_effects(CleanupEffect::Pending),
            vec![retry(canned)],
            canned,
        ),
    );
    shell.click("lifecycle-confirm", cx);
    let first = closes(&shell, cx)[0];
    let asked = request(&shell, first, cx).request_id;
    gate.release();
    shell.until_ended(first, cx).await;
    until_present(&shell, "lifecycle-ending", cx).await;

    assert_eq!(
        shell.label("lifecycle-ending", cx).as_deref(),
        Some(ENDING_FAILED)
    );
    assert_eq!(
        shell.rows("lifecycle-step", cx),
        [
            "Save your latest edits",
            "Share with origin",
            "Mark as closed",
            "Merge into main",
            "Share main with origin",
            "Tidy up",
        ]
    );
    assert_eq!(
        shell.rows("lifecycle-step-state", cx),
        [
            STATE_DONE,
            STATE_DONE,
            STATE_DONE,
            STATE_DONE,
            STATE_DONE,
            STATE_FAILED
        ]
    );
    assert_eq!(
        shell.rows("lifecycle-outcome", cx),
        [
            merged("main"),
            SHARED.to_owned(),
            "Not tidied up yet: the remote refused to delete the shared branch".to_owned(),
        ]
    );
    assert!(shell.present("lifecycle-retry", cx));

    shell.keys("enter", cx);
    let sent = closes(&shell, cx);
    assert_eq!(sent.len(), 2, "Enter retried");
    assert_eq!(
        request(&shell, sent[0], cx).request_id,
        asked,
        "the same request"
    );
    shell.until_ended(sent[0], cx).await;
}

/// A3, R-7, canned (the library's: `bind/lifecycle.rs` `reached_code`, a
/// push to origin refused because another process holds the repository:
/// `busy`, partial, merged, publication pending `busy`, `request.retry`).
/// `busy` before main is reached is still running (P22); once the merge
/// happened the answer is a pending remote publication, so Failed: merged,
/// not shared, with Retry. Without a merge, `busy` is still running.
#[gpui_kit::test]
async fn busy_after_the_merge_is_failed_not_still_running(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (shell, root) = shell(cx, |fixture, root| saved_ticket(fixture, root, "Busy", ""));
    let ticket = ItemDtoKind::Ticket;
    let request = RequestId::new();
    let mut after_merge = reached(ticket, TICKET, vec![]);
    after_merge.publication = Some(LifecyclePublicationState::Pending);
    after_merge.publication_oid = None;
    after_merge.publication_pending = Some(LifecyclePublicationPendingReason::Busy);
    after_merge.cleanup = Some(LifecycleCleanupState::Pending);
    after_merge.cleanup_pending = Some(LifecycleCleanupPendingReason::AwaitingPublication);
    let mut effects = reached_effects(CleanupEffect::Pending);
    effects.publication = PublicationEffect::Pending;
    let id = finished(
        &shell,
        1,
        intent(&root, ticket),
        request,
        answer(
            "ticket close",
            &root,
            ResultCode::Busy,
            Outcome::Partial,
            after_merge,
            effects,
            vec![retry(request)],
            request,
        ),
        cx,
    );
    reopen(&shell, id, cx).await;
    assert_eq!(
        shell.label("lifecycle-ending", cx).as_deref(),
        Some(ENDING_FAILED)
    );
    assert!(!shell.present("lifecycle-still-running", cx));
    assert_eq!(
        shell.rows("lifecycle-outcome", cx),
        [
            merged("main"),
            "Not shared: another operation holds the repository".to_owned(),
            "Not tidied up yet: main is not shared yet".to_owned(),
        ]
    );
    assert!(shell.present("lifecycle-retry", cx));
}

/// R-1, V8, canned (`identity_required` of a lifecycle run carries only
/// `repo.identity_set`): the operation area's entry of a close leaves Retry
/// and Prepare again to its dialog, and keeps drawing what the dialog does
/// not own, Set identity.
#[gpui_kit::test]
async fn a_lifecycle_entry_keeps_the_recovery_its_dialog_does_not_own(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (shell, root) = shell(cx, |fixture, root| saved_ticket(fixture, root, "Who", ""));
    let ticket = ItemDtoKind::Ticket;
    let request = RequestId::new();
    let identity = RecoveryAction::new(
        RecoveryActionKind::RepoIdentitySet,
        [("root", key(&root).into())],
    );
    let prepare = RecoveryAction::new(RecoveryActionKind::RequestPrepare, []);
    let id = finished(
        &shell,
        1,
        intent(&root, ticket),
        request,
        answer(
            "ticket close",
            &root,
            ResultCode::IdentityRequired,
            Outcome::Blocked,
            short_of_main(ticket, TICKET, vec![]),
            Effects::not_requested(),
            vec![identity, retry(request), prepare],
            request,
        ),
        cx,
    );
    let entry = RowKey::Request(id);
    refresh(&shell, cx);
    let menu = row(&shell, &entry, cx)
        .expect("the close's entry is listed")
        .row
        .menu;
    let has = |action: ActivityAction| menu.iter().any(|offer| offer.action == action);
    assert!(
        offered(&shell, &entry, OPEN_LIFECYCLE, cx).is_some_and(|offer| offer.enabled),
        "{menu:?}"
    );
    assert!(
        has(ActivityAction::Recovery(id, 0)),
        "Set identity: {menu:?}"
    );
    assert!(!has(ActivityAction::Recovery(id, 1)), "no raw Retry");
    assert!(
        !has(ActivityAction::Recovery(id, 2)),
        "no raw Prepare again"
    );
}

/// A3, R-7, P22: which `busy` answers are Failed. Only one that merged and
/// left the sharing with a remote pending is; one before main was reached,
/// and one of a repository with no remote (nothing to share), are another
/// call holding the item, still running.
#[test]
fn busy_is_failed_only_when_a_remote_share_was_left_pending() {
    use super::outcome::Ending;
    let root = Path::new("/repository");
    let ticket = ItemDtoKind::Ticket;
    let pending = |reason| {
        let mut data = reached(ticket, TICKET, vec![]);
        data.publication = Some(LifecyclePublicationState::Pending);
        data.publication_oid = None;
        data.publication_pending = Some(reason);
        data.cleanup = Some(LifecycleCleanupState::Pending);
        data.cleanup_pending = Some(LifecycleCleanupPendingReason::AwaitingPublication);
        data
    };
    let request = RequestId::new();
    for (name, data, expected) in [
        (
            "merged, the remote's share pending",
            pending(LifecyclePublicationPendingReason::Busy),
            Ending::Failed,
        ),
        (
            "no remote",
            pending(LifecyclePublicationPendingReason::NoPublicationRemote),
            Ending::StillRunning,
        ),
        (
            "no merge",
            short_of_main(ticket, TICKET, vec![]),
            Ending::StillRunning,
        ),
    ] {
        let envelope = answer(
            "ticket close",
            root,
            ResultCode::Busy,
            Outcome::Partial,
            data,
            Effects::not_requested(),
            vec![retry(request)],
            request,
        );
        assert!(Ending::of(&envelope) == expected, "{name}");
    }
}

// Task 8: the pull-request paths' outcomes (design Part F items 5 to 7,
// Table F7). Every answer is canned: a real prepare whose preview's details
// are a pull-request path's (`answer_next_prepare`), and a first run answered
// without a library call (`answer_job`), or a finished request opened again
// from Activity. A pull-request repository is the fixture repository with
// its list entry's mode replaced (`set_mode`).

/// The branch every canned answer names, and the address of the pull
/// request a link has.
pub(super) const BRANCH: &str = "manyhands/ticket/tk";
pub(super) const PAGE: &str = "https://forge.invalid/ada/demo/pull/7";
const OLD_TIP: &str = "89abcdef0123456789abcdef0123456789abcdef";
const TIP: &str = "0123456789012345678901234567890123456789";

/// Which link a canned answer gives.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Link {
    None,
    Url,
    NoUrl,
}

fn link_json(link: Link) -> serde_json::Value {
    match link {
        Link::None => serde_json::Value::Null,
        Link::Url => json!({
            "source": BRANCH, "target": "main", "forge": "github", "url": PAGE,
        }),
        Link::NoUrl => json!({
            "source": BRANCH, "target": "main", "forge": null, "url": null,
        }),
    }
}

pub(super) fn link_dto(url: bool) -> PullRequestDto {
    PullRequestDto {
        source: BRANCH.to_owned(),
        target: "main".to_owned(),
        forge: url.then(|| "github".to_owned()),
        url: url.then(|| PAGE.to_owned()),
    }
}

/// A pull-request close's or new branch's answer data.
#[allow(clippy::too_many_arguments)]
pub(super) fn closure(
    action: &str,
    recording: &str,
    publication: Option<&str>,
    written: bool,
    retired: bool,
    link: Link,
    blockers: &[&str],
) -> MutationDataDto {
    MutationDataDto::PullRequestClosure(Box::new(
        PullRequestClosureMutationDto::from_stored_for_testing(&json!({
            "type": "pull_request_closure",
            "action": action,
            "closure": {"recording": recording, "closed_at": null},
            "checkpoint_oid": written.then_some(TIP),
            "publication": publication,
            "retired_context": retired.then_some(OLD_TIP),
            "pull_request": link_json(link),
            "blockers": blockers,
        }))
        .expect("a pull-request closure's data"),
    ))
}

/// A pull-request promote's answer data.
pub(super) fn promotion(
    publication: Option<&str>,
    primary_holds: bool,
    link: Link,
    blockers: &[&str],
) -> MutationDataDto {
    MutationDataDto::PullRequestPromotion(Box::new(
        PullRequestPromotionMutationDto::from_stored_for_testing(&json!({
            "type": "pull_request_promotion",
            "item_id": DOCUMENT,
            "publication": publication,
            "primary_holds": primary_holds,
            "pull_request": link_json(link),
            "blockers": blockers,
        }))
        .expect("a pull-request promotion's data"),
    ))
}

/// What a run that wrote its commit and shared (or did not) reports.
pub(super) fn effects(committed: bool, published: bool) -> Effects {
    Effects {
        checkpoint: if committed {
            CheckpointEffect::Committed
        } else {
            CheckpointEffect::NotRequested
        },
        publication: if published {
            PublicationEffect::Published
        } else {
            PublicationEffect::NotRequested
        },
        ..Effects::not_requested()
    }
}

/// A canned answer of `kind`'s command in `root`, as a pull-request
/// path answers it: `data` its own, naming the branch in its scope.
#[allow(clippy::too_many_arguments)]
pub(super) fn branch_answer(
    root: &Path,
    kind: ItemDtoKind,
    code: ResultCode,
    outcome: Outcome,
    data: Option<MutationDataDto>,
    effects: Effects,
    recovery: Vec<manyhands::results::RecoveryAction>,
) -> Envelope<MutationDataDto> {
    let (command, item) = match kind {
        ItemDtoKind::Ticket => ("ticket close", TICKET),
        ItemDtoKind::Document => ("document promote", DOCUMENT),
    };
    // The helper builds no cancellation: the code is set on what it builds.
    let built = if code == ResultCode::Cancelled {
        ResultCode::Busy
    } else {
        code
    };
    let mut envelope = answer(
        command,
        root,
        built,
        outcome,
        short_of_main(kind, item, vec![]),
        effects,
        recovery,
        RequestId::new(),
    );
    envelope.code = code;
    envelope.data = data;
    envelope.scope.branch = Some(BRANCH.to_owned());
    envelope
}

/// Which path a canned preview plans.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Action {
    Close,
    NewBranch,
    /// A closing ticket's withdraw (Task 9): a pull-request repository's only.
    Withdraw,
    /// A closed ticket's cleanup, and a merged document's (Task 11): neither
    /// is offered by a header's action but a ticket's.
    Cleanup,
    CleanupDocument,
    Promote,
}

impl Action {
    pub(super) fn kind(self) -> ItemDtoKind {
        match self {
            Self::Close | Self::NewBranch | Self::Withdraw | Self::Cleanup => ItemDtoKind::Ticket,
            Self::Promote | Self::CleanupDocument => ItemDtoKind::Document,
        }
    }

    /// Whether the run is a cleanup's.
    pub(super) fn is_cleanup(self) -> bool {
        matches!(self, Self::Cleanup | Self::CleanupDocument)
    }

    /// The action of the close or promote of `kind`.
    pub(super) fn of_kind(kind: ItemDtoKind) -> Self {
        match kind {
            ItemDtoKind::Ticket => Self::Close,
            ItemDtoKind::Document => Self::Promote,
        }
    }

    /// The library command the action's request runs.
    pub(super) fn command(self) -> &'static str {
        match self {
            Self::Close | Self::NewBranch => "ticket close",
            Self::Withdraw => "ticket withdraw-closure",
            Self::Cleanup | Self::CleanupDocument => "context cleanup",
            Self::Promote => "document promote",
        }
    }

    /// The job its request is.
    pub(super) fn job(self) -> JobKind {
        match self {
            Self::Close | Self::NewBranch => JobKind::TicketClose,
            Self::Withdraw => JobKind::TicketWithdrawClosure,
            Self::Cleanup | Self::CleanupDocument => JobKind::ContextCleanup,
            Self::Promote => JobKind::DocumentPromote,
        }
    }

    /// The request the action sends, of the fixture's item.
    pub(super) fn intent(self, root: &Path) -> Intent {
        match self {
            Self::Withdraw => Intent::TicketWithdrawClosure {
                root: root.to_owned(),
                id: item_id(TICKET),
            },
            Self::Cleanup => Intent::ContextCleanup {
                root: root.to_owned(),
                id: item_id(TICKET),
                kind: ItemDtoKind::Ticket,
            },
            Self::CleanupDocument => Intent::ContextCleanup {
                root: root.to_owned(),
                id: item_id(DOCUMENT),
                kind: ItemDtoKind::Document,
            },
            other => intent(root, other.kind()),
        }
    }
}

/// The ticket tab shows the item as closing, in a pull-request repository's
/// words: the header then offers Withdraw closure…. A library that read a
/// closure on a ticket's branch would say it (a closing ticket needs a
/// published remote no fixture has), so the read is put in the tab as the
/// header tests put theirs.
pub(super) fn show_closing(shell: &Shell, root: &Path, cx: &mut TestAppContext) {
    show_ticket(shell, root, true, cx);
}

/// The ticket tab shows the item as the library reads it (open), or as
/// closing (`show_closing`): a tab that showed it closing earlier is put
/// back, so the header offers Close ticket… again.
pub(super) fn show_ticket(shell: &Shell, root: &Path, closing: bool, cx: &mut TestAppContext) {
    use manyhands::repository::{ClosureDto, ClosurePublication, ClosureState};

    use crate::desktop::{model::item::ItemReads, services::ReadResult};

    let mut item = shown(shell, root, TICKET);
    item.closure = closing.then(|| ClosureDto {
        state: ClosureState::Closing,
        closed_at: Some("2026-11-29T10:00:00Z".to_owned()),
        closed_by: Some("Ada <ada@example.invalid>".to_owned()),
        merged_at: None,
        publication: Some(ClosurePublication::Published),
    });
    pane(shell, cx).update(cx, |pane, cx| {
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

/// The details of a canned preview of `action`: a remote `origin`, the
/// branch `BRANCH`, and for a new branch two changes the primary does
/// not hold and an old copy to retire.
pub(super) fn details(root: &Path, action: Action) -> PreviewDetailsDto {
    match action {
        Action::Close | Action::NewBranch | Action::Withdraw => {
            let new_branch = action == Action::NewBranch;
            PreviewDetailsDto::PullRequestClosure(Box::new(PullRequestClosurePreviewDto {
                r#type: PullRequestClosurePreviewType::PullRequestClosurePreview,
                root: key(root),
                action: match action {
                    Action::NewBranch => PullRequestClosureAction::NewBranch,
                    Action::Withdraw => PullRequestClosureAction::Withdraw,
                    _ => PullRequestClosureAction::Close,
                },
                item_id: TICKET.to_owned(),
                slug: None,
                branch: BRANCH.to_owned(),
                primary_branch: "main".to_owned(),
                remote: Some("origin".to_owned()),
                // A new branch's `context_oid` is the old copy's tip, which is
                // also what it retires, as the library gives it.
                context_oid: Some(if new_branch { OLD_TIP } else { TIP }.to_owned()),
                tracking_primary_oid: None,
                closure: LifecyclePlannedClosureDto {
                    recording: if action == Action::Withdraw {
                        LifecycleRecording::Existing
                    } else {
                        LifecycleRecording::Record
                    },
                    closed_by: "Ada <ada@example.invalid>".to_owned(),
                },
                retired_context: new_branch.then(|| OLD_TIP.to_owned()),
                unheld: if new_branch {
                    vec![
                        LifecyclePathChangeDto {
                            path: "docs/notes.md".to_owned(),
                            change: LifecyclePathChangeKind::Added,
                        },
                        LifecyclePathChangeDto {
                            path: "src/lib.rs".to_owned(),
                            change: LifecyclePathChangeKind::Modified,
                        },
                    ]
                } else {
                    Vec::new()
                },
                pull_request: Some(link_dto(true)),
            }))
        }
        // A ticket's cleanup finds the remote's branch at a tip and two
        // changes the primary does not hold; a document's finds neither.
        Action::Cleanup | Action::CleanupDocument => {
            let ticket = action == Action::Cleanup;
            PreviewDetailsDto::ContextCleanup(Box::new(ContextCleanupPreviewDto {
                r#type: ContextCleanupPreviewType::ContextCleanupPreview,
                item_id: if ticket { TICKET } else { DOCUMENT }.to_owned(),
                kind: action.kind(),
                slug: None,
                branch: BRANCH.to_owned(),
                primary_branch: "main".to_owned(),
                remote: Some("origin".to_owned()),
                context_oid: TIP.to_owned(),
                remote_context_oid: ticket.then(|| OLD_TIP.to_owned()),
                primary_oid: TIP.to_owned(),
                unheld: if ticket {
                    vec![
                        LifecyclePathChangeDto {
                            path: "docs/notes.md".to_owned(),
                            change: LifecyclePathChangeKind::Added,
                        },
                        LifecyclePathChangeDto {
                            path: "src/lib.rs".to_owned(),
                            change: LifecyclePathChangeKind::Modified,
                        },
                    ]
                } else {
                    Vec::new()
                },
            }))
        }
        Action::Promote => {
            PreviewDetailsDto::PullRequestPromotion(Box::new(PullRequestPromotionPreviewDto {
                r#type: PullRequestPromotionPreviewType::PullRequestPromotionPreview,
                item_id: DOCUMENT.to_owned(),
                path: "docs/plan.md".to_owned(),
                branch: BRANCH.to_owned(),
                primary_branch: "main".to_owned(),
                remote: Some("origin".to_owned()),
                context_oid: TIP.to_owned(),
                remote_context_oid: None,
                situation: PullRequestPromotionSituation::First,
                pull_request: link_dto(true),
            }))
        }
    }
}

pub(super) fn command_of(kind: ItemDtoKind) -> &'static str {
    match kind {
        ItemDtoKind::Ticket => "ticket close",
        ItemDtoKind::Document => "document promote",
    }
}

pub(super) fn job_of(kind: ItemDtoKind) -> JobKind {
    match kind {
        ItemDtoKind::Ticket => JobKind::TicketClose,
        ItemDtoKind::Document => JobKind::DocumentPromote,
    }
}

pub(super) fn target(kind: ItemDtoKind, root: &Path) -> OpenTarget {
    let id = match kind {
        ItemDtoKind::Ticket => TICKET,
        ItemDtoKind::Document => DOCUMENT,
    };
    OpenTarget::Item {
        repo: key(root),
        kind,
        id: item_id(id),
    }
}

/// The library's real prepare of `kind`'s command, its preview's details
/// replaced by `details`: a canned preview, with a real confirmation.
pub(super) fn canned_prepare(
    shell: &Shell,
    root: &Path,
    kind: ItemDtoKind,
    details: PreviewDetailsDto,
) -> Envelope<PrepareDataDto> {
    let mutation = match kind {
        ItemDtoKind::Ticket => Mutation::TicketClose(TicketCloseInput {
            root: root.to_owned(),
            id: item_id(TICKET),
        }),
        ItemDtoKind::Document => Mutation::DocumentPromote(DocumentPromoteInput {
            root: root.to_owned(),
            id: item_id(DOCUMENT),
        }),
    };
    let mut prepared = shell.fixture.service().prepare(&mutation);
    let Some(PrepareDataDto::Preview(preview)) = prepared.data.as_mut() else {
        panic!("the real prepare is ready");
    };
    preview.details = details;
    prepared
}

/// Opens the item's tab and the dialog on a canned preview of `action`,
/// and waits for its confirm stage.
pub(super) async fn asking(shell: &Shell, root: &Path, action: Action, cx: &mut TestAppContext) {
    let kind = action.kind();
    shell.backend.answer_next_prepare(
        action.command(),
        canned_prepare(shell, root, kind, details(root, action)),
    );
    open(shell, target(kind, root), cx);
    // Opening the tab read the list again: its mode is the fixture's until
    // the list says otherwise.
    shell.set_mode(true, cx);
    if action.is_cleanup() {
        // No header offers a document's cleanup, and a ticket's waits for the
        // rows and a context: the dialog opens as Activity's offer opens it
        // (Task 12), and the header's own offer is `the_header_offers_clean_up`.
        open_cleanup(shell, root, action, cx);
        until_present(shell, "lifecycle-confirm", cx).await;
        return;
    }
    if action.kind() == ItemDtoKind::Ticket {
        show_ticket(shell, root, action == Action::Withdraw, cx);
    }
    shell.click(LIFECYCLE_ACTION, cx);
    until_present(shell, "lifecycle-confirm", cx).await;
}

/// Opens the lifecycle dialog on the cleanup `action` sends, as the poll's
/// offer does: no header's action is pressed.
pub(super) fn open_cleanup(shell: &Shell, root: &Path, action: Action, cx: &mut TestAppContext) {
    let services = shell
        .workspace
        .read_with(cx, |workspace, _| workspace.services().clone());
    let item = match action.kind() {
        ItemDtoKind::Ticket => TICKET,
        ItemDtoKind::Document => DOCUMENT,
    };
    let heading = super::Heading {
        kind: action.kind(),
        short: super::short_id(item),
        title: None,
        repository: "a".to_owned(),
        primary: Some("main".to_owned()),
        remote: None,
    };
    shell.visual(cx).update(|window, cx| {
        let origin = cx.focus_handle();
        super::open(
            super::Opening {
                intent: action.intent(root),
                heading,
                origin,
                saving: None,
                following: None,
                repaired: false,
            },
            &services,
            window,
            cx,
        )
    });
    shell.run(cx);
}

/// Confirms the open dialog, the run answered `envelope` without a
/// library call, and waits for it to end.
pub(super) async fn confirmed(
    shell: &Shell,
    kind: ItemDtoKind,
    envelope: Envelope<MutationDataDto>,
    cx: &mut TestAppContext,
) -> DesktopRequestId {
    confirmed_as(shell, Action::of_kind(kind), envelope, cx).await
}

/// `confirmed`, for the run `action` sends.
pub(super) async fn confirmed_as(
    shell: &Shell,
    action: Action,
    envelope: Envelope<MutationDataDto>,
    cx: &mut TestAppContext,
) -> DesktopRequestId {
    shell.backend.answer_job(action.job(), envelope);
    shell.click("lifecycle-confirm", cx);
    let id = own_requests_as(shell, action, cx)
        .pop()
        .expect("Confirm sent the run");
    shell.until_ended(id, cx).await;
    shell.run(cx);
    id
}

/// The runs this dialog sent for `kind`, not the fabricated ones.
pub(super) fn own_requests(
    shell: &Shell,
    kind: ItemDtoKind,
    cx: &mut TestAppContext,
) -> Vec<DesktopRequestId> {
    own_requests_as(shell, Action::of_kind(kind), cx)
}

/// The runs this dialog sent for `action`, not the fabricated ones.
pub(super) fn own_requests_as(
    shell: &Shell,
    action: Action,
    cx: &mut TestAppContext,
) -> Vec<DesktopRequestId> {
    let mut sent = shell.requests(cx, |request| {
        matches!(
            (&request.intent, action),
            (
                Intent::TicketClose { .. },
                Action::Close | Action::NewBranch
            ) | (Intent::TicketWithdrawClosure { .. }, Action::Withdraw)
                | (
                    Intent::ContextCleanup { .. },
                    Action::Cleanup | Action::CleanupDocument
                )
                | (Intent::DocumentPromote { .. }, Action::Promote)
        ) && request.id.0 < FABRICATED
    });
    // The oldest first, so that the last is the one just sent.
    sent.sort_by_key(|id| id.0);
    sent
}

/// The canned finished request `n` of the run `action` sends, opened again from Activity
/// as `reopen` does for a run whose preview the dialog does not hold.
pub(super) async fn reopened(
    shell: &Shell,
    root: &Path,
    n: u64,
    action: Action,
    envelope: Envelope<MutationDataDto>,
    cx: &mut TestAppContext,
) {
    let id = finished(
        shell,
        n,
        action.intent(root),
        RequestId::new(),
        envelope,
        cx,
    );
    // The request's own refresh read the list again: its mode is the
    // fixture's until the list says otherwise.
    shell.set_mode(true, cx);
    let services = shell
        .workspace
        .read_with(cx, |workspace, _| workspace.services().clone());
    let request = shell
        .operations(cx)
        .read_with(cx, |operations, _| operations.request(id).cloned())
        .expect("the request is listed");
    shell.visual(cx).update(|window, cx| {
        let origin = cx.focus_handle();
        super::reopen(
            &request,
            (Some("main".to_owned()), Some(None)),
            origin,
            &services,
            window,
            cx,
        )
    });
    until_present(shell, "lifecycle-title", cx).await;
    shell.run(cx);
}

/// What an open dialog shows of an outcome.
#[derive(PartialEq, Eq, Debug)]
pub(super) struct Seen {
    pub stage: Stage,
    pub title: String,
    pub lines: Vec<String>,
    pub guidance: Vec<String>,
    pub buttons: Vec<&'static str>,
    pub link: Vec<&'static str>,
    pub sentence: Option<String>,
    pub no_record: bool,
    /// The made-ready part, which only a direct closure's answer has (K26).
    pub made_ready: bool,
}

/// Every button a pull-request outcome may offer, by ID.
pub(super) const BUTTONS: [&str; 14] = [
    "lifecycle-retry",
    "lifecycle-repair-locally",
    "lifecycle-resolve-conflict",
    "lifecycle-resume",
    "lifecycle-prepare-again",
    "lifecycle-unlock",
    "lifecycle-sharing-and-keys",
    "lifecycle-check-host",
    "lifecycle-share",
    "lifecycle-inspect",
    "lifecycle-open-folder",
    "lifecycle-stop-and-republish",
    "lifecycle-republish",
    "lifecycle-confirm",
];
pub(super) const LINKS: [&str; 3] = [
    "lifecycle-open-pull-request",
    "lifecycle-copy-link",
    "lifecycle-copy-branch-name",
];

pub(super) fn seen(shell: &Shell, cx: &mut TestAppContext) -> Seen {
    Seen {
        stage: dialog(cx).read_with(cx, |dialog, cx| dialog.stage(cx)),
        title: shell.label("lifecycle-title", cx).unwrap_or_default(),
        lines: shell.rows("lifecycle-outcome", cx),
        guidance: shell.rows("lifecycle-way-out", cx),
        buttons: BUTTONS
            .into_iter()
            .filter(|id| shell.present(*id, cx))
            .collect(),
        link: LINKS
            .into_iter()
            .filter(|id| shell.present(*id, cx))
            .collect(),
        sentence: shell.label("lifecycle-link-sentence", cx),
        no_record: shell.present("lifecycle-no-record", cx),
        made_ready: [
            "lifecycle-made-ready-lead",
            "lifecycle-made-ready-unknown",
            "lifecycle-open-ready",
        ]
        .into_iter()
        .any(|id| shell.present(id, cx)),
    }
}

/// What an outcome row expects.
pub(super) struct Want {
    pub stage: Stage,
    pub title: &'static str,
    /// `{remote}` reads "origin" for a run with its preview, "the
    /// remote" for one without.
    pub lines: Vec<&'static str>,
    pub guidance: Vec<&'static str>,
    pub buttons: Vec<&'static str>,
    pub link: Link,
    pub no_record: bool,
}

impl Want {
    pub(super) fn seen(&self, remote: &str) -> Seen {
        // A cleanup's scope names the primary branch, not the item's: its
        // words name the branch only with the preview held (shown as "origin").
        let (cleaned, upper) = if remote == "origin" {
            (BRANCH, BRANCH)
        } else {
            ("the branch", "The branch")
        };
        let (link, sentence) = match self.link {
            Link::None => (vec![], None),
            Link::Url => (
                vec!["lifecycle-open-pull-request", "lifecycle-copy-link"],
                None,
            ),
            Link::NoUrl => (
                vec!["lifecycle-copy-branch-name"],
                Some(format!("Open a pull request from {BRANCH} into main")),
            ),
        };
        Seen {
            stage: self.stage,
            title: self.title.to_owned(),
            lines: self
                .lines
                .iter()
                .map(|line| {
                    line.replace("{remote}", remote)
                        .replace("{branch}", BRANCH)
                        .replace("{cleaned}", cleaned)
                        .replace("{Cleaned}", upper)
                })
                .collect(),
            guidance: self
                .guidance
                .iter()
                .map(|line| (*line).to_owned())
                .collect(),
            buttons: self.buttons.clone(),
            link,
            sentence,
            no_record: self.no_record,
            made_ready: false,
        }
    }
}

/// The outcome rows of Table F7 for a pull-request close (C), a close
/// through a new branch (N) and a pull-request promote (P): the dialog's
/// stage, its header, its outcome lines, its way out and its link box, from
/// each answer.
pub(super) fn pull_request_rows(
    root: &Path,
) -> Vec<(&'static str, Action, Envelope<MutationDataDto>, Want)> {
    let prepare = || RecoveryAction::new(RecoveryActionKind::RequestPrepare, []);
    let inspect_ = || inspect(root);
    let retry_ = || retry(RequestId::new());
    let answered = |action: Action, code, outcome, data, effects, recovery| {
        let mut envelope =
            branch_answer(root, action.kind(), code, outcome, data, effects, recovery);
        envelope.command = action.command().to_owned();
        envelope
    };
    let none = || Effects::not_requested();
    let (done, failed) = (Stage::Done, Stage::Failed);
    let (close, new_branch, promote) = (Action::Close, Action::NewBranch, Action::Promote);
    let withdraw = Action::Withdraw;
    // A withdraw's rows that read alike (Part F item 7, Table F7).
    let withdraw_closed = |blockers: &'static [&'static str], line: &'static str| {
        (
            answered(
                withdraw,
                ResultCode::TicketClosed,
                Outcome::Blocked,
                Some(closure(
                    "withdraw",
                    "none",
                    None,
                    false,
                    false,
                    Link::None,
                    blockers,
                )),
                none(),
                vec![prepare()],
            ),
            Want {
                stage: failed,
                title: "Already closed",
                lines: vec![line],
                guidance: vec![],
                buttons: vec![],
                link: Link::None,
                no_record: false,
            },
        )
    };
    let withdraw_gone = |written: bool| {
        (
            answered(
                withdraw,
                ResultCode::RemoteBranchDeleted,
                Outcome::Blocked,
                Some(closure(
                    "withdraw",
                    if written { "withdrawn" } else { "none" },
                    None,
                    written,
                    false,
                    Link::None,
                    &[],
                )),
                effects(written, false),
                // The library names a new prepare only for a withdraw that
                // wrote nothing (`way_out.rs`).
                vec![prepare()],
            ),
            Want {
                stage: failed,
                title: "Its branch was deleted",
                lines: vec![if written {
                    "Republish it to share the withdrawal."
                } else {
                    "Its branch is gone from {remote}. Republish it, then withdraw again."
                }],
                guidance: vec![],
                buttons: if written {
                    vec!["lifecycle-republish"]
                } else {
                    vec!["lifecycle-prepare-again", "lifecycle-republish"]
                },
                link: Link::None,
                no_record: false,
            },
        )
    };
    // A close's and a new branch's rows that read alike.
    let closed_already = |action: Action, name_action: &str| {
        answered(
            action,
            ResultCode::TicketClosed,
            Outcome::Blocked,
            Some(closure(
                name_action,
                "none",
                None,
                false,
                false,
                Link::None,
                &["already_closed"],
            )),
            none(),
            vec![prepare()],
        )
    };
    let closed_already_want = || Want {
        stage: failed,
        title: "Already closed",
        lines: vec!["main already holds a closure of this ticket."],
        guidance: vec![],
        buttons: vec![],
        link: Link::None,
        no_record: false,
    };
    let branch_gone = |action: Action, name_action: &str| {
        answered(
            action,
            ResultCode::RemoteBranchDeleted,
            Outcome::Blocked,
            Some(closure(
                name_action,
                "recorded",
                None,
                true,
                false,
                Link::None,
                &[],
            )),
            effects(true, false),
            vec![prepare()],
        )
    };
    let branch_gone_want = || Want {
        stage: failed,
        title: "Its branch was deleted",
        lines: vec![
            "Its branch is gone from {remote}. Close the ticket again to record the closure on a new branch.",
        ],
        guidance: vec![],
        buttons: vec!["lifecycle-prepare-again"],
        link: Link::None,
        no_record: false,
    };
    let remote_changed = |action: Action, name_action: &str| {
        answered(
            action,
            ResultCode::RecoveryRequired,
            Outcome::Partial,
            Some(closure(
                name_action,
                "recorded",
                None,
                true,
                false,
                Link::None,
                &[],
            )),
            effects(true, false),
            vec![inspect_(), prepare()],
        )
    };
    let remote_changed_want = || Want {
        stage: failed,
        title: "Couldn't finish closing",
        lines: vec![
            "Recorded on {branch}.",
            "The remote changed, so the branch wasn't shared: share the ticket to finish.",
        ],
        guidance: vec!["The repository's details in Repositories say more."],
        buttons: vec!["lifecycle-share", "lifecycle-inspect"],
        link: Link::None,
        no_record: false,
    };
    let retrying = |title: &'static str| Want {
        stage: failed,
        title,
        lines: vec![],
        guidance: vec![],
        buttons: vec!["lifecycle-retry"],
        link: Link::None,
        no_record: false,
    };
    vec![
        (
            "F7-9 a close recorded and shared",
            close,
            answered(
                close,
                ResultCode::Ok,
                Outcome::Success,
                Some(closure(
                    "close",
                    "recorded",
                    Some("published"),
                    true,
                    false,
                    Link::Url,
                    &[],
                )),
                effects(true, true),
                vec![],
            ),
            Want {
                stage: done,
                title: "Closure recorded",
                lines: vec!["Recorded on {branch}.", "Shared with {remote}."],
                guidance: vec![],
                buttons: vec![],
                link: Link::Url,
                no_record: false,
            },
        ),
        (
            "F7-10 a close recorded, sharing pending, no address",
            close,
            answered(
                close,
                ResultCode::Ok,
                Outcome::Success,
                Some(closure(
                    "close",
                    "recorded",
                    None,
                    true,
                    false,
                    Link::NoUrl,
                    &[],
                )),
                effects(true, false),
                vec![],
            ),
            Want {
                stage: done,
                title: "Closure recorded",
                lines: vec![
                    "Recorded on {branch}.",
                    "Sharing is pending: share the ticket to finish.",
                ],
                guidance: vec![],
                buttons: vec![],
                link: Link::NoUrl,
                no_record: false,
            },
        ),
        (
            "F7-11 the primary holds this closure (kept, found current)",
            close,
            answered(
                close,
                ResultCode::Ok,
                Outcome::Success,
                Some(closure(
                    "close",
                    "existing",
                    Some("current"),
                    false,
                    false,
                    Link::Url,
                    &[],
                )),
                none(),
                vec![],
            ),
            Want {
                stage: done,
                title: "Closure recorded",
                lines: vec!["Recorded on {branch}.", "Shared with {remote}."],
                guidance: vec![],
                buttons: vec![],
                link: Link::Url,
                no_record: false,
            },
        ),
        (
            "F7-12 the published head holds no closure",
            close,
            answered(
                close,
                ResultCode::Ok,
                Outcome::Success,
                Some(closure(
                    "close",
                    "none",
                    Some("published"),
                    true,
                    false,
                    Link::Url,
                    &[],
                )),
                effects(true, true),
                vec![],
            ),
            Want {
                stage: done,
                title: "Closure recorded",
                lines: vec!["Recorded on {branch}.", "Shared with {remote}."],
                guidance: vec![],
                buttons: vec![],
                link: Link::Url,
                no_record: false,
            },
        ),
        (
            "F7-13 a close already closing",
            close,
            answered(
                close,
                ResultCode::AlreadyClosing,
                Outcome::Noop,
                Some(closure(
                    "close",
                    "existing",
                    Some("published"),
                    false,
                    false,
                    Link::Url,
                    &[],
                )),
                none(),
                vec![],
            ),
            Want {
                stage: done,
                title: "Already closing",
                lines: vec!["The branch already holds a closure."],
                guidance: vec![],
                buttons: vec![],
                link: Link::Url,
                no_record: false,
            },
        ),
        (
            "F7-14 a close of a ticket closed on the primary",
            close,
            closed_already(close, "close"),
            closed_already_want(),
        ),
        (
            "F7-15 a close whose branch was deleted",
            close,
            branch_gone(close, "close"),
            branch_gone_want(),
        ),
        (
            "F7-16 a close whose remote changed",
            close,
            remote_changed(close, "close"),
            remote_changed_want(),
        ),
        (
            "F7-17 a close whose index step is owed",
            close,
            answered(
                close,
                ResultCode::DiscoveryPending,
                Outcome::Partial,
                Some(closure(
                    "close",
                    "recorded",
                    Some("published"),
                    true,
                    false,
                    Link::Url,
                    &[],
                )),
                effects(true, true),
                vec![retry_()],
            ),
            retrying("Couldn't finish closing"),
        ),
        (
            "F7-20 a new branch recorded and shared",
            new_branch,
            answered(
                new_branch,
                ResultCode::Ok,
                Outcome::Success,
                Some(closure(
                    "new_branch",
                    "recorded",
                    Some("published"),
                    true,
                    true,
                    Link::Url,
                    &[],
                )),
                effects(true, true),
                vec![],
            ),
            Want {
                stage: done,
                title: "Closure recorded on a new branch",
                lines: vec!["The old copy was removed."],
                guidance: vec![],
                buttons: vec![],
                link: Link::Url,
                no_record: false,
            },
        ),
        (
            "Ruling 8-2 a new branch recorded, sharing pending",
            new_branch,
            answered(
                new_branch,
                ResultCode::Ok,
                Outcome::Success,
                Some(closure(
                    "new_branch",
                    "recorded",
                    None,
                    true,
                    true,
                    Link::NoUrl,
                    &[],
                )),
                effects(true, false),
                vec![],
            ),
            Want {
                stage: done,
                title: "Closure recorded on a new branch",
                lines: vec![
                    "The old copy was removed.",
                    "Sharing is pending: share the ticket to finish.",
                ],
                guidance: vec![],
                buttons: vec![],
                link: Link::NoUrl,
                no_record: false,
            },
        ),
        (
            "F7-21 a new branch already closing",
            new_branch,
            answered(
                new_branch,
                ResultCode::AlreadyClosing,
                Outcome::Noop,
                Some(closure(
                    "new_branch",
                    "existing",
                    Some("published"),
                    false,
                    false,
                    Link::Url,
                    &[],
                )),
                none(),
                vec![],
            ),
            Want {
                stage: done,
                title: "Already closing",
                lines: vec!["The branch already holds a closure."],
                guidance: vec![],
                buttons: vec![],
                link: Link::Url,
                no_record: false,
            },
        ),
        (
            "F7-22 a new branch of a ticket closed on the primary",
            new_branch,
            closed_already(new_branch, "new_branch"),
            closed_already_want(),
        ),
        (
            "F7-22a a new branch whose branch was deleted",
            new_branch,
            branch_gone(new_branch, "new_branch"),
            branch_gone_want(),
        ),
        (
            "F7-22b a new branch whose remote changed",
            new_branch,
            remote_changed(new_branch, "new_branch"),
            remote_changed_want(),
        ),
        (
            "F7-23 a new branch whose old copy's removal was refused",
            new_branch,
            answered(
                new_branch,
                ResultCode::RecoveryRequired,
                Outcome::Partial,
                None,
                effects(true, false),
                vec![prepare()],
            ),
            Want {
                stage: failed,
                title: "Couldn't finish closing",
                lines: vec![],
                guidance: vec![],
                buttons: vec![],
                link: Link::None,
                no_record: false,
            },
        ),
        (
            "F7-24 a promote shared",
            promote,
            answered(
                promote,
                ResultCode::Ok,
                Outcome::Success,
                Some(promotion(Some("published"), false, Link::Url, &[])),
                effects(false, true),
                vec![],
            ),
            Want {
                stage: done,
                title: "Ready for a pull request",
                lines: vec!["Shared with {remote}."],
                guidance: vec![],
                buttons: vec![],
                link: Link::Url,
                no_record: false,
            },
        ),
        (
            "F7-25 a promote found shared, no address",
            promote,
            answered(
                promote,
                ResultCode::Ok,
                Outcome::Success,
                Some(promotion(Some("current"), false, Link::NoUrl, &[])),
                none(),
                vec![],
            ),
            Want {
                stage: done,
                title: "Ready for a pull request",
                lines: vec!["Already shared."],
                guidance: vec![],
                buttons: vec![],
                link: Link::NoUrl,
                no_record: false,
            },
        ),
        (
            "F7-26 a promote already approved, saves shared since",
            promote,
            answered(
                promote,
                ResultCode::AlreadyApplied,
                Outcome::Noop,
                Some(promotion(Some("published"), false, Link::Url, &[])),
                effects(false, true),
                vec![],
            ),
            Want {
                stage: done,
                title: "Already approved",
                lines: vec!["Saves made since were shared."],
                guidance: vec![],
                buttons: vec![],
                link: Link::Url,
                no_record: false,
            },
        ),
        (
            "F7-26 a promote already approved, nothing shared since",
            promote,
            answered(
                promote,
                ResultCode::AlreadyApplied,
                Outcome::Noop,
                Some(promotion(Some("current"), false, Link::Url, &[])),
                none(),
                vec![],
            ),
            Want {
                stage: done,
                title: "Already approved",
                lines: vec![],
                guidance: vec![],
                buttons: vec![],
                link: Link::Url,
                no_record: false,
            },
        ),
        (
            "F7-27 a promote of a document the primary holds",
            promote,
            answered(
                promote,
                ResultCode::AlreadyApplied,
                Outcome::Noop,
                Some(promotion(None, true, Link::None, &[])),
                none(),
                vec![],
            ),
            Want {
                stage: done,
                title: "Already in main",
                lines: vec!["main already holds this document."],
                guidance: vec![],
                buttons: vec![],
                link: Link::None,
                no_record: false,
            },
        ),
        (
            "F7-29 a promote whose branch was deleted",
            promote,
            answered(
                promote,
                ResultCode::RemoteBranchDeleted,
                Outcome::Blocked,
                Some(promotion(None, false, Link::None, &[])),
                none(),
                vec![prepare()],
            ),
            Want {
                stage: failed,
                title: "Its branch was deleted",
                lines: vec!["Its branch is gone from {remote}. Republish it, then approve again."],
                guidance: vec![],
                buttons: vec!["lifecycle-prepare-again", "lifecycle-republish"],
                link: Link::None,
                no_record: false,
            },
        ),
        (
            "F7-31 a promote stopped at an unresolved history",
            promote,
            answered(
                promote,
                ResultCode::RecoveryRequired,
                Outcome::Partial,
                Some(promotion(None, false, Link::None, &["history_unresolved"])),
                none(),
                vec![prepare()],
            ),
            Want {
                stage: failed,
                title: "Couldn't finish approving",
                lines: vec![],
                guidance: vec![HISTORY_UNRESOLVED_GUIDANCE],
                buttons: vec![],
                link: Link::None,
                no_record: false,
            },
        ),
        (
            "F7-32 a promote whose index step is owed",
            promote,
            answered(
                promote,
                ResultCode::DiscoveryPending,
                Outcome::Partial,
                Some(promotion(Some("published"), false, Link::Url, &[])),
                effects(false, true),
                vec![retry_()],
            ),
            retrying("Couldn't finish approving"),
        ),
        // A withdraw's rows (F7-35 to F7-39b): no link, whatever the
        // answer's data carries, and no merge into the primary.
        (
            "F7-35 a withdraw of a branch that holds no closure",
            withdraw,
            answered(
                withdraw,
                ResultCode::AlreadyApplied,
                Outcome::Noop,
                Some(closure("withdraw", "none", None, false, false, Link::None, &[])),
                none(),
                vec![],
            ),
            Want {
                stage: done,
                title: "Nothing to withdraw",
                lines: vec!["The branch holds no closure."],
                guidance: vec![],
                buttons: vec![],
                link: Link::None,
                no_record: false,
            },
        ),
        (
            "F7-36 a withdraw, shared, whose data carries the earlier close's link",
            withdraw,
            answered(
                withdraw,
                ResultCode::Ok,
                Outcome::Success,
                Some(closure(
                    "withdraw",
                    "withdrawn",
                    Some("published"),
                    true,
                    false,
                    Link::Url,
                    &[],
                )),
                effects(true, true),
                vec![],
            ),
            Want {
                stage: done,
                title: "Closure withdrawn",
                lines: vec![
                    "The pull request stays open: decline it on the forge, or close the ticket again later.",
                ],
                guidance: vec![],
                buttons: vec![],
                link: Link::None,
                no_record: false,
            },
        ),
        (
            "F7-37 a withdraw of a closure the primary or the shared branch holds",
            withdraw,
            withdraw_closed(
                &[],
                "main or the ticket's shared branch already holds a closure, so it can't be withdrawn.",
            )
            .0,
            withdraw_closed(&[], "main or the ticket's shared branch already holds a closure, so it can't be withdrawn.").1,
        ),
        (
            "F7-37 a withdraw of a ticket the primary closed (`already_closed`)",
            withdraw,
            withdraw_closed(
                &["already_closed"],
                "main already holds the closure, so it can't be withdrawn.",
            )
            .0,
            withdraw_closed(&["already_closed"], "main already holds the closure, so it can't be withdrawn.").1,
        ),
        (
            "F7-38 a withdraw whose branch was deleted, nothing written",
            withdraw,
            withdraw_gone(false).0,
            withdraw_gone(false).1,
        ),
        (
            "F7-38 a withdraw whose branch was deleted, its commit written",
            withdraw,
            withdraw_gone(true).0,
            withdraw_gone(true).1,
        ),
        (
            "F7-39 a withdraw whose remote changed",
            withdraw,
            answered(
                withdraw,
                ResultCode::RecoveryRequired,
                Outcome::Partial,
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
                vec![inspect_(), prepare()],
            ),
            Want {
                stage: failed,
                title: "Couldn't withdraw the closure",
                lines: vec![
                    "Withdrawn on {branch}.",
                    "The remote changed, so the branch wasn't shared: share the ticket to finish.",
                ],
                guidance: vec!["The repository's details in Repositories say more."],
                buttons: vec!["lifecycle-share", "lifecycle-inspect"],
                link: Link::None,
                no_record: false,
            },
        ),
        (
            "F7-39b a withdraw whose index step is owed",
            withdraw,
            answered(
                withdraw,
                ResultCode::DiscoveryPending,
                Outcome::Partial,
                Some(closure(
                    "withdraw",
                    "withdrawn",
                    Some("published"),
                    true,
                    false,
                    Link::Url,
                    &[],
                )),
                effects(true, true),
                vec![retry_()],
            ),
            retrying("Couldn't withdraw the closure"),
        ),
    ]
    .into_iter()
    .chain(cleanup_rows(root))
    .collect()
}

/// Table F7's cleanup rows, F7-42 to F7-51: a finished cleanup's header and
/// lines by what became of the remote's branch, a stopped one's reason in
/// the Stopped stage whatever its code (D8), and the stops that keep today's
/// Failed handling, with Retry or the credential and host offers and never
/// NO_RECORD (decision 9). A cleanup has no child and the library routes it
/// no way out (D9), so no row offers Review changes…, Republish… or Open
/// repository details…: the buttons are read whole (K61, K64, K90).
fn cleanup_rows(root: &Path) -> Vec<(&'static str, Action, Envelope<MutationDataDto>, Want)> {
    use crate::desktop::lifecycle_places_tests::{cleaned, host_stop};

    let prepare = || RecoveryAction::new(RecoveryActionKind::RequestPrepare, []);
    let retry_ = || retry(RequestId::new());
    // A cleanup's answer: its scope names the primary branch it is placed on,
    // not the item's branch.
    let answered = |action: Action, code, outcome, data, effects, recovery| {
        let mut envelope =
            branch_answer(root, action.kind(), code, outcome, data, effects, recovery);
        envelope.command = action.command().to_owned();
        envelope.scope.branch = Some("main".to_owned());
        envelope
    };
    let data = |action: Action, remote_branch: Option<&str>, pending: Option<&str>| {
        let (kind, item) = match action.kind() {
            ItemDtoKind::Ticket => ("ticket", TICKET),
            ItemDtoKind::Document => ("document", DOCUMENT),
        };
        Some(cleaned(kind, item, remote_branch, pending))
    };
    let none = || Effects::not_requested();
    let ended = |action: Action, remote_branch: &str, lines: Vec<&'static str>| {
        (
            answered(
                action,
                ResultCode::Ok,
                Outcome::Success,
                data(action, Some(remote_branch), None),
                none(),
                vec![],
            ),
            Want {
                stage: Stage::Done,
                title: "Cleaned up",
                lines,
                guidance: vec![],
                buttons: vec![],
                link: Link::None,
                no_record: false,
            },
        )
    };
    // A cleanup that stopped: the Stopped stage, its reason, and Retry.
    let stopped = |action: Action, code, outcome, pending: &str, line: &'static str| {
        (
            answered(
                action,
                code,
                outcome,
                data(action, None, Some(pending)),
                none(),
                vec![retry_(), prepare()],
            ),
            Want {
                stage: Stage::Stopped,
                title: "Stopped at a safe point",
                lines: vec![line],
                guidance: vec![],
                buttons: vec!["lifecycle-retry"],
                link: Link::None,
                no_record: false,
            },
        )
    };
    // The stops that stay Failed: no outcome lines, no NO_RECORD, no Prepare
    // again (each answer offers `request.prepare`, so that a withheld offer
    // shows).
    let failed = |buttons: Vec<&'static str>| Want {
        stage: Stage::Failed,
        title: "Couldn't clean up",
        lines: vec![],
        guidance: vec![],
        buttons,
        link: Link::None,
        no_record: false,
    };
    let deleted = [
        "Deleted {cleaned} on {remote}.",
        "Removed the copy on this computer.",
    ];
    let absent = [
        "{Cleaned} was already gone from {remote}.",
        "Removed the copy on this computer.",
    ];
    let unneeded = [
        "No remote branch to delete.",
        "Removed the copy on this computer.",
    ];
    let (ticket, document) = (Action::Cleanup, Action::CleanupDocument);
    let mut rows = Vec::new();
    for (name, action, remote_branch, lines) in [
        (
            "F7-42 a ticket's cleanup deleted its branch",
            ticket,
            "deleted",
            deleted.to_vec(),
        ),
        (
            "F7-42 a document's cleanup deleted its branch",
            document,
            "deleted",
            deleted.to_vec(),
        ),
        (
            "F7-43 a ticket's cleanup found its branch gone",
            ticket,
            "absent",
            absent.to_vec(),
        ),
        (
            "F7-43 a document's cleanup found its branch gone",
            document,
            "absent",
            absent.to_vec(),
        ),
        (
            "F7-44 a ticket's cleanup with no remote branch",
            ticket,
            "none",
            unneeded.to_vec(),
        ),
        (
            "F7-44 a document's cleanup with no remote branch",
            document,
            "none",
            unneeded.to_vec(),
        ),
    ] {
        let (envelope, want) = ended(action, remote_branch, lines);
        rows.push((name, action, envelope, want));
    }
    for (name, action, code, outcome, pending, line) in [
        (
            "F7-45 a ticket's cleanup cancelled",
            ticket,
            ResultCode::Cancelled,
            Outcome::Cancelled,
            "cancelled",
            "The cleanup was stopped before it finished.",
        ),
        (
            "F7-45 a document's cleanup cancelled",
            document,
            ResultCode::Cancelled,
            Outcome::Cancelled,
            "cancelled",
            "The cleanup was stopped before it finished.",
        ),
        (
            "F7-46 a cleanup that needs recovery (today Failed)",
            ticket,
            ResultCode::RecoveryRequired,
            Outcome::Partial,
            "recovery_required",
            "The cleanup stopped, and the repository needs attention before it can finish.",
        ),
        (
            "F7-47 a cleanup whose configuration changed (today Failed)",
            ticket,
            ResultCode::RecoveryRequired,
            Outcome::Partial,
            "configuration_changed",
            "The publication remote or the primary branch changed since the cleanup began. Restore it, then retry.",
        ),
        (
            "F7-48 a cleanup refused as busy (today Still running)",
            ticket,
            ResultCode::Busy,
            Outcome::Blocked,
            "busy",
            "Another operation holds the repository. Retry once it has finished.",
        ),
        (
            "F7-49 a cleanup refused for a poll yielding (today Failed)",
            ticket,
            ResultCode::PollYielding,
            Outcome::Blocked,
            "poll_yielding",
            "A check for others' changes holds the repository. Retry once it has finished.",
        ),
    ] {
        let (envelope, want) = stopped(action, code, outcome, pending, line);
        rows.push((name, action, envelope, want));
    }
    // Ruling 11-1, F7-46: the library gives `pending` `recovery_required` to
    // every stop but a cancel, a changed configuration, busy and a yielding
    // poll, a failed remote delete among them, which carries its own code
    // (`transport_unavailable`, `unlock_required`, `push_rejected`, …) with the
    // cleanup's data, `pending` `recovery_required` and no remote branch. The
    // Stopped stage says the cause as the Failed stage does (its message and
    // code, read by `pull_request_outcomes`), with that code's offers.
    for (name, code, outcome, buttons) in [
        (
            "F7-46 a cleanup whose remote delete could not reach the remote",
            ResultCode::TransportUnavailable,
            Outcome::Partial,
            vec!["lifecycle-retry"],
        ),
        (
            "F7-46 a cleanup whose remote delete found the key locked: the credential offers",
            ResultCode::UnlockRequired,
            Outcome::Blocked,
            vec!["lifecycle-unlock", "lifecycle-sharing-and-keys"],
        ),
        (
            "F7-46 a cleanup whose remote delete the remote refused",
            ResultCode::PushRejected,
            Outcome::Blocked,
            vec!["lifecycle-retry"],
        ),
    ] {
        let (envelope, mut want) = stopped(
            ticket,
            code,
            outcome,
            "recovery_required",
            "The cleanup stopped, and the repository needs attention before it can finish.",
        );
        want.buttons = buttons;
        rows.push((name, ticket, envelope, want));
    }
    rows.extend([
        // F7-51, decision 9: today's handling, never NO_RECORD.
        (
            "F7-51 a cleanup whose index step is owed",
            ticket,
            answered(
                ticket,
                ResultCode::DiscoveryPending,
                Outcome::Partial,
                data(ticket, Some("deleted"), None),
                none(),
                vec![retry_(), prepare()],
            ),
            failed(vec!["lifecycle-retry"]),
        ),
        (
            "F7-51 a cleanup stopped at a host that is not trusted: the host offers",
            ticket,
            answered(
                ticket,
                ResultCode::HostApprovalRequired,
                Outcome::Partial,
                Some(host_stop()),
                none(),
                vec![retry_(), prepare()],
            ),
            failed(vec!["lifecycle-retry", "lifecycle-check-host"]),
        ),
        (
            "F7-51 a cleanup stopped at a completed step, with no data",
            ticket,
            answered(
                ticket,
                ResultCode::RecoveryRequired,
                Outcome::Partial,
                None,
                none(),
                vec![retry_(), prepare()],
            ),
            failed(vec!["lifecycle-retry"]),
        ),
        (
            "F7-51 a document's cleanup stopped at a completed step, with no data",
            document,
            answered(
                document,
                ResultCode::RecoveryRequired,
                Outcome::Partial,
                None,
                none(),
                vec![retry_(), prepare()],
            ),
            failed(vec!["lifecycle-retry"]),
        ),
    ]);
    rows
}

/// Table F7's rows, from a canned preview and answer (A) and from the same
/// answer shown without its preview (B, a finished request opened again from
/// Activity): a pull-request close's, a new branch's and a promote's header,
/// lines, way out and link, with a link address and without; and the Ask
/// stage's lists. No outcome names a merge into the primary branch or a
/// sharing of it (Ruling 0-1).
#[gpui_kit::test]
async fn pull_request_outcomes(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (shell, root) = shell(cx, |fixture, root| {
        saved_ticket(fixture, root, "Outcomes", "");
        saved_document(fixture, root);
    });
    shell.set_mode(true, cx);
    let mut failures = Vec::new();

    // The Ask stage (Part F item 6, R-35): the steps, the branch, the remote
    // and the tip that is shared; for a new branch what the old copy holds
    // that the primary does not, and the old copy that goes. No paths of a
    // merge, and no Git line.
    let tip = "Shared tip: 01234567";
    type Ask = (
        &'static str,
        Action,
        Vec<&'static str>,
        Vec<&'static str>,
        Vec<&'static str>,
    );
    let asks: [Ask; 6] = [
        (
            "a close",
            Action::Close,
            vec![
                "Save your latest edits",
                "Bring in main and share with origin",
                "Record the closure",
                "Share the branch with origin",
            ],
            vec![],
            vec![],
        ),
        (
            "a new branch",
            Action::NewBranch,
            vec![
                "Record the closure on a new branch from main",
                "Share the branch with origin",
            ],
            vec!["docs/notes.md", "src/lib.rs"],
            vec!["The old copy, at 89abcdef, is removed."],
        ),
        // F7-33: a withdraw has no Save step, and names the shared tip.
        (
            "a withdraw",
            Action::Withdraw,
            vec![
                "Bring in main and share with origin",
                "Withdraw the closure and share the branch",
            ],
            vec![],
            vec![],
        ),
        (
            "a promote",
            Action::Promote,
            vec![
                "Save your latest edits",
                "Bring in main and share the branch with origin",
            ],
            vec![],
            vec![],
        ),
        // F7-40: a cleanup's one step, the branch, the remote and its tip,
        // and what the primary does not hold, listed under the primary's
        // name. The step names the branch the preview does.
        (
            "a ticket's cleanup",
            Action::Cleanup,
            vec!["Delete manyhands/ticket/tk on origin and remove the copy on this computer"],
            vec!["docs/notes.md", "src/lib.rs"],
            vec![],
        ),
        (
            "a document's cleanup",
            Action::CleanupDocument,
            vec!["Delete manyhands/ticket/tk on origin and remove the copy on this computer"],
            vec![],
            vec![],
        ),
    ];
    for (name, action, steps, unheld, old_copy) in asks {
        asking(&shell, &root, action, cx).await;
        let seen = (
            shell.rows("lifecycle-step", cx),
            shell.label("lifecycle-branch", cx),
            shell.label("lifecycle-remote", cx),
            shell.label("lifecycle-tip", cx),
            shell.rows("lifecycle-path", cx),
            shell.label("lifecycle-unheld-heading", cx),
            shell.label("lifecycle-old-copy", cx),
            shell.present("lifecycle-paths-heading", cx) || shell.present("lifecycle-git", cx),
        );
        let heading = (!unheld.is_empty()).then(|| "main doesn't hold these changes".to_owned());
        let want = (
            steps
                .iter()
                .map(|step| (*step).to_owned())
                .collect::<Vec<_>>(),
            Some(format!("Branch: {BRANCH}")),
            Some("Remote: origin".to_owned()),
            match action {
                Action::NewBranch | Action::CleanupDocument => None,
                // A cleanup's tip is the remote branch's, which goes.
                Action::Cleanup => Some("Shared tip: 89abcdef".to_owned()),
                _ => Some(tip.to_owned()),
            },
            unheld
                .iter()
                .map(|path| (*path).to_owned())
                .collect::<Vec<_>>(),
            heading,
            old_copy.first().map(|line| (*line).to_owned()),
            false,
        );
        if seen != want {
            failures.push(format!("Ask, {name}: found {seen:?}, expected {want:?}"));
        }
        shell.keys("escape", cx);
        shell.run(cx);
    }

    // A: the canned preview and answer; B: the same answer shown without
    // its preview, which names the remote as the workspace does, none here.
    let rows = pull_request_rows(&root);
    let mut n = 0;
    // A cleanup that stopped says why in its outcome lines, from its `pending`
    // value (F7-45 to F7-49): never that a cancellation finished, nor which
    // steps completed, which are a stopped close's words.
    let says_cancelled = |shell: &Shell, cx: &mut TestAppContext| {
        shell.present("lifecycle-cancellation", cx) || shell.present("lifecycle-completed", cx)
    };
    // A cleanup's Stopped stage says the stop's own cause when its `pending`
    // is `recovery_required` under another code, as the Failed stage reads it:
    // the message and the code (Ruling 11-1); every other Stopped cleanup says
    // none, its `pending` words naming theirs.
    let reads_cause = |shell: &Shell, cx: &mut TestAppContext| {
        (
            shell.label("lifecycle-message", cx),
            shell.label("lifecycle-code", cx),
        )
    };
    for (name, action, envelope, want) in rows {
        let cause = (action.is_cleanup() && want.stage == Stage::Stopped).then(|| {
            let caused = matches!(&envelope.data, Some(MutationDataDto::ContextCleanup(data))
                    if data.pending == Some(manyhands::repository::ContextCleanupPending::RecoveryRequired))
                && envelope.code != ResultCode::RecoveryRequired;
            if caused {
                (
                    Some(envelope.code.message().to_owned()),
                    Some(envelope.code.as_str().to_owned()),
                )
            } else {
                (None, None)
            }
        });
        // A canned `busy` is waited out and taken again by the worker, so
        // that the run's own answer is never one (F7-48): it is read shown
        // from Activity (B) and as a resume's (C), which `Operations` hears
        // as the library gave it.
        if envelope.code != ResultCode::Busy {
            asking(&shell, &root, action, cx).await;
            confirmed_as(&shell, action, envelope.clone(), cx).await;
            let found = seen(&shell, cx);
            let expected = want.seen("origin");
            if found != expected {
                failures.push(format!("A, {name}: found {found:?}, expected {expected:?}"));
            }
            if action.is_cleanup() && says_cancelled(&shell, cx) {
                failures.push(format!("A, {name}: says a cancellation finished"));
            }
            if let Some(want) = &cause {
                let found = reads_cause(&shell, cx);
                if found != *want {
                    failures.push(format!(
                        "A, {name}: the cause reads {found:?}, expected {want:?}"
                    ));
                }
            }
            shell.keys("escape", cx);
            shell.run(cx);
        }

        n += 1;
        reopened(&shell, &root, 400 + n, action, envelope.clone(), cx).await;
        let found = seen(&shell, cx);
        let expected = want.seen("the remote");
        if found != expected {
            failures.push(format!("B, {name}: found {found:?}, expected {expected:?}"));
        }
        if action.is_cleanup() && says_cancelled(&shell, cx) {
            failures.push(format!("B, {name}: says a cancellation finished"));
        }
        if let Some(want) = &cause {
            let found = reads_cause(&shell, cx);
            if found != *want {
                failures.push(format!(
                    "B, {name}: the cause reads {found:?}, expected {want:?}"
                ));
            }
        }
        shell.keys("escape", cx);
        shell.run(cx);

        // C: an answer that carries data, as the answer of a resume the
        // dialog follows (a resume answered with no data stays `Resumed`).
        if envelope.data.is_some() {
            n += 1;
            resumed_dialog(&shell, &root, 400 + n, action, envelope, cx).await;
            let found = seen(&shell, cx);
            if found != expected {
                failures.push(format!("C, {name}: found {found:?}, expected {expected:?}"));
            }
            if action.is_cleanup() && says_cancelled(&shell, cx) {
                failures.push(format!("C, {name}: says a cancellation finished"));
            }
            if let Some(want) = &cause {
                let found = reads_cause(&shell, cx);
                if found != *want {
                    failures.push(format!(
                        "C, {name}: the cause reads {found:?}, expected {want:?}"
                    ));
                }
            }
            shell.keys("escape", cx);
            shell.run(cx);
        }
    }

    // A close's or promote's `recovery_required` with no data and no recovery
    // (Ruling 8-1a). The library runs a close's context child before it
    // records anything, so an unresolved history writes nothing (F7-16a: the
    // history guidance, when the held preview names the existing-branch
    // path); a new branch's refused removal of its old copy comes after its
    // commit (F7-23). A stop with a commit written never says nothing of it
    // is kept and offers no Prepare again; one with nothing written and no
    // such preview is today's (F7-18): Prepare again and NO_RECORD. The
    // answers offer `request.prepare` so that a withheld offer shows.
    let nothing = || Effects::not_requested();
    let again = |no_record: bool| Want {
        stage: Stage::Failed,
        title: "Couldn't finish closing",
        lines: vec![],
        guidance: vec![],
        buttons: vec!["lifecycle-prepare-again"],
        link: Link::None,
        no_record,
    };
    let plain = |title: &'static str, guidance: Vec<&'static str>| Want {
        stage: Stage::Failed,
        title,
        lines: vec![],
        guidance,
        buttons: vec![],
        link: Link::None,
        no_record: false,
    };
    let no_data_rows = [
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
    for (name, action, held, effects, want) in no_data_rows {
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
        if held {
            asking(&shell, &root, action, cx).await;
            confirmed_as(&shell, action, stopped, cx).await;
        } else {
            n += 1;
            reopened(&shell, &root, 400 + n, action, stopped, cx).await;
        }
        let found = seen(&shell, cx);
        let want = want.seen("origin");
        if found != want {
            failures.push(format!("{name}: found {found:?}, expected {want:?}"));
        }
        shell.keys("escape", cx);
        shell.run(cx);
    }

    // F7-28: a promote's prepare of a document the primary already holds.
    let mut holds = Envelope::<PrepareDataDto>::failure(
        "document promote",
        Scope {
            repository: Some(key(&root)),
            item_id: Some(DOCUMENT.to_owned()),
            ..Scope::default()
        },
        ResultCode::AlreadyApplied,
        vec![],
    );
    holds.outcome = Outcome::Noop;
    shell.backend.answer_next_prepare("document promote", holds);
    open(&shell, target(ItemDtoKind::Document, &root), cx);
    shell.set_mode(true, cx);
    shell.click(LIFECYCLE_ACTION, cx);
    until_present(&shell, "lifecycle-code", cx).await;
    // The refused prepare made the views read the list again.
    shell.set_mode(true, cx);
    let found = (
        shell.label("lifecycle-title", cx),
        shell.rows("lifecycle-outcome", cx),
        shell.present("lifecycle-confirm", cx),
    );
    let want = (
        Some("Already in main".to_owned()),
        vec!["main already holds this document.".to_owned()],
        false,
    );
    if found != want {
        failures.push(format!("F7-28: found {found:?}, expected {want:?}"));
    }
    shell.keys("escape", cx);
    shell.run(cx);

    // F7-34, F7-34a: a withdraw's prepare that finds the branch holds no
    // closure says so, in the withdraw's words; one answered
    // `publication_remote_required` stays Answered, with the library's message
    // and code, and shows no NO_RECORD.
    for (name, code, outcome, header, line) in [
        (
            "F7-34 nothing to withdraw",
            ResultCode::AlreadyApplied,
            Outcome::Noop,
            Some("Nothing to withdraw".to_owned()),
            Some("The branch holds no closure.".to_owned()),
        ),
        (
            "F7-34a no publication remote",
            ResultCode::PublicationRemoteRequired,
            Outcome::Blocked,
            None,
            None,
        ),
    ] {
        let mut refused = Envelope::<PrepareDataDto>::failure(
            Action::Withdraw.command(),
            Scope {
                repository: Some(key(&root)),
                item_id: Some(TICKET.to_owned()),
                ..Scope::default()
            },
            code,
            vec![],
        );
        refused.outcome = outcome;
        let message = refused.message.clone();
        shell
            .backend
            .answer_next_prepare(Action::Withdraw.command(), refused);
        open(&shell, target(ItemDtoKind::Ticket, &root), cx);
        shell.set_mode(true, cx);
        show_closing(&shell, &root, cx);
        shell.click(LIFECYCLE_ACTION, cx);
        until_present(&shell, "lifecycle-code", cx).await;
        // The refused prepare made the views read the list again.
        shell.set_mode(true, cx);
        let found = (
            shell.label("lifecycle-title", cx),
            shell.rows("lifecycle-outcome", cx),
            shell.label("lifecycle-message", cx),
            shell.label("lifecycle-code", cx),
            shell.present("lifecycle-confirm", cx),
            shell.present("lifecycle-no-record", cx),
            shell.present("lifecycle-prepare-again", cx),
        );
        let want = (
            Some(header.unwrap_or_else(|| {
                crate::desktop::model::activity::copy::withdraw_title(&super::short_id(TICKET))
            })),
            line.iter().cloned().collect::<Vec<_>>(),
            line.is_none().then_some(message),
            Some(code.as_str().to_owned()),
            false,
            false,
            false,
        );
        if found != want {
            failures.push(format!("{name}: found {found:?}, expected {want:?}"));
        }
        shell.keys("escape", cx);
        shell.run(cx);
    }

    // The link box acts through `LinkActions` (R-7): with an address, Open
    // pull request page opens it and Copy link copies it; without, Copy
    // branch name copies the source branch.
    asking(&shell, &root, Action::Close, cx).await;
    let with_url = branch_answer(
        &root,
        ItemDtoKind::Ticket,
        ResultCode::Ok,
        Outcome::Success,
        Some(closure(
            "close",
            "recorded",
            Some("published"),
            true,
            false,
            Link::Url,
            &[],
        )),
        effects(true, true),
        vec![],
    );
    confirmed(&shell, ItemDtoKind::Ticket, with_url, cx).await;
    let copied = |cx: &mut TestAppContext| cx.read_from_clipboard().and_then(|item| item.text());
    if cx.opened_url().is_some() {
        failures.push("a page was opened before Open pull request page".to_owned());
    }
    shell.click("lifecycle-open-pull-request", cx);
    if cx.opened_url().as_deref() != Some(PAGE) {
        failures.push(format!(
            "Open pull request page opened {:?}",
            cx.opened_url()
        ));
    }
    shell.click("lifecycle-copy-link", cx);
    if copied(cx).as_deref() != Some(PAGE) {
        failures.push(format!("Copy link copied {:?}", copied(cx)));
    }
    shell.keys("escape", cx);
    shell.run(cx);
    asking(&shell, &root, Action::Close, cx).await;
    let without_url = branch_answer(
        &root,
        ItemDtoKind::Ticket,
        ResultCode::Ok,
        Outcome::Success,
        Some(closure(
            "close",
            "recorded",
            None,
            true,
            false,
            Link::NoUrl,
            &[],
        )),
        effects(true, false),
        vec![],
    );
    confirmed(&shell, ItemDtoKind::Ticket, without_url, cx).await;
    shell.click("lifecycle-copy-branch-name", cx);
    if copied(cx).as_deref() != Some(BRANCH) {
        failures.push(format!("Copy branch name copied {:?}", copied(cx)));
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// The dialog opened on the resume `resume` of the run `action` sends, as
/// Resume on an entry does: it holds no preview.
pub(super) fn follow_resume_of(
    shell: &Shell,
    root: &Path,
    action: Action,
    resume: DesktopRequestId,
    cx: &mut TestAppContext,
) {
    let kind = action.kind();
    let services = shell
        .workspace
        .read_with(cx, |workspace, _| workspace.services().clone());
    let item = match kind {
        ItemDtoKind::Ticket => TICKET,
        ItemDtoKind::Document => DOCUMENT,
    };
    let heading = super::Heading {
        kind,
        short: super::short_id(item),
        title: None,
        repository: "a".to_owned(),
        primary: Some("main".to_owned()),
        remote: Some(None),
    };
    shell.visual(cx).update(|window, cx| {
        let origin = cx.focus_handle();
        super::follow_resume(
            action.intent(root),
            heading,
            resume,
            origin,
            &services,
            window,
            cx,
        )
    });
}

/// The operation a canned resume names, and the lifecycle row that lists it.
pub(super) const RESUMED_OPERATION: &str = "01ARZ3NDEKTSV4RRFFQ69G5FY1";

/// The pending list of `root` lists the lifecycle row of the run `action`
/// sends (a withdraw's names its command, LP3), which `RESUMED_OPERATION` is, so that an answer of its resume that carries
/// data is kept (decision 11, Ruling 6a-7).
pub(super) fn list_lifecycle_row(
    shell: &Shell,
    root: &Path,
    action: Action,
    cx: &mut TestAppContext,
) {
    use manyhands::repository::{
        OperationAction, OperationAttributionDto, OperationDto, OperationFamily, OperationListDto,
        OperationNextAction, OperationOwner,
    };
    let (action, item, command) = match action.kind() {
        ItemDtoKind::Ticket => (OperationAction::Close, TICKET, action.command()),
        ItemDtoKind::Document => (OperationAction::Promote, DOCUMENT, action.command()),
    };
    let listed = OperationDto {
        operation_id: Some(RESUMED_OPERATION.to_owned()),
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
        attribution: OperationAttributionDto {
            command: Some(command.to_owned()),
            ..Default::default()
        },
    };
    let root_key = key(root);
    shell.operations(cx).update(cx, |operations, _| {
        let stamp = operations.load_pending(root_key);
        operations.apply_pending(
            stamp,
            crate::desktop::services::ReadResult::Ok(OperationListDto {
                items: vec![listed],
                complete: true,
            }),
        );
    });
}

/// The answer `envelope` as the answer of a resume of the lifecycle row of
/// the item `action`'s run is about, which the dialog follows with no
/// preview held.
async fn resumed_dialog(
    shell: &Shell,
    root: &Path,
    n: u64,
    action: Action,
    mut envelope: Envelope<MutationDataDto>,
    cx: &mut TestAppContext,
) {
    list_lifecycle_row(shell, root, action, cx);
    envelope.command = "operation resume".to_owned();
    let resume = finished(
        shell,
        n,
        Intent::OperationResume {
            root: root.to_owned(),
            operation_id: OperationId::parse(RESUMED_OPERATION).unwrap(),
        },
        RequestId::new(),
        envelope,
        cx,
    );
    shell.set_mode(true, cx);
    follow_resume_of(shell, root, action, resume, cx);
    until_present(shell, "lifecycle-title", cx).await;
    shell.set_mode(true, cx);
}

/// Table F7's failures in a pull-request path: a stale confirm (Prepare
/// again), a blocked prepare, a held item, a stop at a safe point, a replayed
/// answer, a resumed run without its preview that stops on a conflict or a
/// host (decision 11), and a promote's deleted branch offering Republish….
#[gpui_kit::test]
async fn pull_request_failures(cx: &mut TestAppContext) {
    use crate::desktop::{
        model::activity::copy::approve_for_pull_request_title,
        view::operations::republish::tests::republish_preview,
    };
    use manyhands::repository::{
        ConflictNextAction, ConflictNextDto, LifecycleBlockedDto,
        SynchronizationConflictMutationDto, SynchronizationConflictType,
        SynchronizationMutationDto,
    };

    cx.executor().allow_parking();
    let (shell, root) = shell(cx, |fixture, root| {
        saved_ticket(fixture, root, "Failures", "");
        saved_document(fixture, root);
    });
    let mut failures = Vec::new();
    let mut judge = |name: &str, found: String, want: String| {
        if found != want {
            failures.push(format!("{name}: found {found}, expected {want}"));
        }
    };
    let escape = |cx: &mut TestAppContext| {
        shell.keys("escape", cx);
        shell.run(cx);
    };
    let prepare = || RecoveryAction::new(RecoveryActionKind::RequestPrepare, []);
    let close_ask = super::close_title(&super::short_id(TICKET));
    let approve_ask = approve_for_pull_request_title(&super::short_id(DOCUMENT));
    let withdraw_ask =
        crate::desktop::model::activity::copy::withdraw_title(&super::short_id(TICKET));
    let clean_up_ask =
        crate::desktop::model::activity::copy::clean_up_title(&super::short_id(TICKET));
    let clean_up_document_ask =
        crate::desktop::model::activity::copy::clean_up_title(&super::short_id(DOCUMENT));

    // F7-5, F7-30: a refused consent is Stale, with Prepare again, which
    // prepares afresh (a new confirm stage); nothing is lost of the run.
    for (name, action, data, title) in [
        (
            "close",
            Action::Close,
            Some(closure(
                "close",
                "none",
                None,
                false,
                false,
                Link::None,
                &[],
            )),
            &close_ask,
        ),
        (
            "new branch",
            Action::NewBranch,
            Some(closure(
                "new_branch",
                "none",
                None,
                false,
                false,
                Link::None,
                &[],
            )),
            &close_ask,
        ),
        (
            "withdraw",
            Action::Withdraw,
            Some(closure(
                "withdraw",
                "none",
                None,
                false,
                false,
                Link::None,
                &[],
            )),
            &withdraw_ask,
        ),
        (
            "promote",
            Action::Promote,
            Some(promotion(None, false, Link::None, &[])),
            &approve_ask,
        ),
        // F7-50: a cleanup's refused consent carries no data.
        ("cleanup", Action::Cleanup, None, &clean_up_ask),
        (
            "document cleanup",
            Action::CleanupDocument,
            None,
            &clean_up_document_ask,
        ),
    ] {
        asking(&shell, &root, action, cx).await;
        let mut refused = branch_answer(
            &root,
            action.kind(),
            ResultCode::ExternalChange,
            Outcome::Blocked,
            data,
            effects(false, false),
            vec![prepare()],
        );
        refused.command = action.command().to_owned();
        confirmed_as(&shell, action, refused, cx).await;
        let found = (
            shell.label("lifecycle-title", cx),
            shell.present("lifecycle-stale", cx),
            shell.present("lifecycle-prepare-again", cx),
            shell.present("lifecycle-confirm", cx),
            shell.present("lifecycle-no-record", cx),
        );
        judge(
            &format!("F7-5 a stale {name}"),
            format!("{found:?}"),
            format!("{:?}", (Some(title.clone()), true, true, false, false)),
        );
        shell.backend.answer_next_prepare(
            action.command(),
            canned_prepare(&shell, &root, action.kind(), details(&root, action)),
        );
        shell.click("lifecycle-prepare-again", cx);
        until_present(&shell, "lifecycle-confirm", cx).await;
        escape(cx);
    }

    // F7-3, F7-4 for a withdraw: its header offers it for a closing ticket.
    // A blocked prepare lists its blockers, a closed ticket offers nothing to
    // prepare again, and a held item offers Continue.
    for (name, code, blockers, again) in [
        (
            "blocked",
            ResultCode::RecoveryRequired,
            vec![LifecycleBlocker::PrimaryAheadOfRemote],
            true,
        ),
        (
            "a closed ticket",
            ResultCode::TicketClosed,
            vec![LifecycleBlocker::AlreadyClosed],
            false,
        ),
    ] {
        let mut blocked = Envelope::<PrepareDataDto>::failure(
            Action::Withdraw.command(),
            Scope {
                repository: Some(key(&root)),
                item_id: Some(TICKET.to_owned()),
                ..Scope::default()
            },
            code,
            vec![],
        );
        blocked.data = Some(PrepareDataDto::LifecycleBlocked(LifecycleBlockedDto {
            blockers: blockers.clone(),
        }));
        shell
            .backend
            .answer_next_prepare(Action::Withdraw.command(), blocked);
        open(&shell, target(ItemDtoKind::Ticket, &root), cx);
        shell.set_mode(true, cx);
        show_closing(&shell, &root, cx);
        shell.click(LIFECYCLE_ACTION, cx);
        until_present(&shell, "lifecycle-lead", cx).await;
        shell.set_mode(true, cx);
        let found = (
            shell.label("lifecycle-title", cx),
            shell.rows("lifecycle-blocker", cx).len(),
            shell.present("lifecycle-prepare-again", cx),
            shell.present("lifecycle-confirm", cx),
        );
        judge(
            &format!("F7-3 a withdraw, {name}"),
            format!("{found:?}"),
            format!(
                "{:?}",
                (Some(withdraw_ask.clone()), blockers.len(), again, false)
            ),
        );
        escape(cx);
    }
    let held_withdraw = Envelope::<PrepareDataDto>::failure(
        Action::Withdraw.command(),
        Scope {
            repository: Some(key(&root)),
            item_id: Some(TICKET.to_owned()),
            ..Scope::default()
        },
        ResultCode::RecoveryRequired,
        vec![retry(RequestId::new())],
    );
    shell
        .backend
        .answer_next_prepare(Action::Withdraw.command(), held_withdraw);
    open(&shell, target(ItemDtoKind::Ticket, &root), cx);
    shell.set_mode(true, cx);
    show_closing(&shell, &root, cx);
    shell.click(LIFECYCLE_ACTION, cx);
    until_present(&shell, "lifecycle-lead", cx).await;
    judge(
        "F7-4 a held withdraw offers Continue",
        format!("{}", shell.present("lifecycle-continue", cx)),
        "true".to_owned(),
    );
    escape(cx);

    // F7-3, F7-4, F7-41 for a cleanup: a blocked prepare lists its blockers,
    // `not_done_on_primary` in its own words, and offers Prepare again; a
    // held item offers Continue.
    for (name, action, blockers, words) in [
        (
            "not done on the primary",
            Action::Cleanup,
            vec![LifecycleBlocker::NotDoneOnPrimary],
            vec!["This item is not on the primary branch in this repository yet."],
        ),
        (
            "behind the remote",
            Action::Cleanup,
            vec![LifecycleBlocker::ContextBehindRemote],
            vec!["This item's working copy is behind its shared copy."],
        ),
        (
            "a document's, dirty and not done",
            Action::CleanupDocument,
            vec![
                LifecycleBlocker::ContextDirty,
                LifecycleBlocker::NotDoneOnPrimary,
            ],
            vec![
                "This item's working copy has changes that are not saved.",
                "This item is not on the primary branch in this repository yet.",
            ],
        ),
    ] {
        let (kind, item) = match action.kind() {
            ItemDtoKind::Ticket => (ItemDtoKind::Ticket, TICKET),
            ItemDtoKind::Document => (ItemDtoKind::Document, DOCUMENT),
        };
        let mut blocked = Envelope::<PrepareDataDto>::failure(
            action.command(),
            Scope {
                repository: Some(key(&root)),
                item_id: Some(item.to_owned()),
                ..Scope::default()
            },
            ResultCode::RecoveryRequired,
            vec![],
        );
        blocked.data = Some(PrepareDataDto::LifecycleBlocked(LifecycleBlockedDto {
            blockers,
        }));
        shell.backend.answer_next_prepare(action.command(), blocked);
        open(&shell, target(kind, &root), cx);
        shell.set_mode(true, cx);
        open_cleanup(&shell, &root, action, cx);
        until_present(&shell, "lifecycle-lead", cx).await;
        let found = (
            shell.label("lifecycle-title", cx),
            shell.rows("lifecycle-blocker", cx),
            shell.present("lifecycle-prepare-again", cx),
            shell.present("lifecycle-confirm", cx),
            shell.present("lifecycle-no-record", cx),
        );
        let ask = if kind == ItemDtoKind::Ticket {
            &clean_up_ask
        } else {
            &clean_up_document_ask
        };
        judge(
            &format!("F7-3 F7-41 a cleanup, {name}"),
            format!("{found:?}"),
            format!(
                "{:?}",
                (
                    Some(ask.clone()),
                    words
                        .iter()
                        .map(|line| (*line).to_owned())
                        .collect::<Vec<_>>(),
                    true,
                    false,
                    false
                )
            ),
        );
        escape(cx);
    }
    let held_cleanup = Envelope::<PrepareDataDto>::failure(
        Action::Cleanup.command(),
        Scope {
            repository: Some(key(&root)),
            item_id: Some(TICKET.to_owned()),
            ..Scope::default()
        },
        ResultCode::RecoveryRequired,
        vec![retry(RequestId::new())],
    );
    shell
        .backend
        .answer_next_prepare(Action::Cleanup.command(), held_cleanup);
    open(&shell, target(ItemDtoKind::Ticket, &root), cx);
    shell.set_mode(true, cx);
    open_cleanup(&shell, &root, Action::Cleanup, cx);
    until_present(&shell, "lifecycle-lead", cx).await;
    judge(
        "F7-4 a held cleanup offers Continue",
        format!("{}", shell.present("lifecycle-continue", cx)),
        "true".to_owned(),
    );
    escape(cx);

    // F7-3, F7-4: a blocked prepare lists its blockers, and a held item
    // offers Continue, as in a direct repository; a closed ticket offers
    // nothing to prepare again.
    for (name, kind, code, blockers, again) in [
        (
            "blocked",
            ItemDtoKind::Ticket,
            ResultCode::RecoveryRequired,
            vec![LifecycleBlocker::PrimaryAheadOfRemote],
            true,
        ),
        (
            "a closed ticket",
            ItemDtoKind::Ticket,
            ResultCode::TicketClosed,
            vec![LifecycleBlocker::AlreadyClosed],
            false,
        ),
        (
            "blocked document",
            ItemDtoKind::Document,
            ResultCode::RecoveryRequired,
            vec![LifecycleBlocker::PrimaryAheadOfRemote],
            true,
        ),
    ] {
        let mut blocked = Envelope::<PrepareDataDto>::failure(
            command_of(kind),
            Scope {
                repository: Some(key(&root)),
                item_id: Some(
                    match kind {
                        ItemDtoKind::Ticket => TICKET,
                        ItemDtoKind::Document => DOCUMENT,
                    }
                    .to_owned(),
                ),
                ..Scope::default()
            },
            code,
            vec![],
        );
        blocked.data = Some(PrepareDataDto::LifecycleBlocked(LifecycleBlockedDto {
            blockers: blockers.clone(),
        }));
        shell.backend.answer_next_prepare(command_of(kind), blocked);
        open(&shell, target(kind, &root), cx);
        shell.click(LIFECYCLE_ACTION, cx);
        until_present(&shell, "lifecycle-lead", cx).await;
        shell.set_mode(true, cx);
        let found = (
            shell.label("lifecycle-title", cx),
            shell.rows("lifecycle-blocker", cx).len(),
            shell.present("lifecycle-prepare-again", cx),
            shell.present("lifecycle-confirm", cx),
        );
        let title = match kind {
            ItemDtoKind::Ticket => close_ask.clone(),
            ItemDtoKind::Document => approve_ask.clone(),
        };
        judge(
            &format!("F7-3 {name}"),
            format!("{found:?}"),
            format!("{:?}", (Some(title), blockers.len(), again, false)),
        );
        escape(cx);
    }
    let held = Envelope::<PrepareDataDto>::failure(
        "ticket close",
        Scope {
            repository: Some(key(&root)),
            item_id: Some(TICKET.to_owned()),
            ..Scope::default()
        },
        ResultCode::RecoveryRequired,
        vec![retry(RequestId::new())],
    );
    shell.backend.answer_next_prepare("ticket close", held);
    open(&shell, target(ItemDtoKind::Ticket, &root), cx);
    shell.click(LIFECYCLE_ACTION, cx);
    until_present(&shell, "lifecycle-lead", cx).await;
    judge(
        "F7-4 a held close offers Continue",
        format!("{}", shell.present("lifecycle-continue", cx)),
        "true".to_owned(),
    );
    escape(cx);

    // F7-6: a stop at a safe point is Stopped, naming the steps that
    // completed, and no merge.
    asking(&shell, &root, Action::Close, cx).await;
    let stopped = branch_answer(
        &root,
        ItemDtoKind::Ticket,
        ResultCode::Cancelled,
        Outcome::Cancelled,
        Some(closure(
            "close",
            "recorded",
            None,
            true,
            false,
            Link::None,
            &[],
        )),
        effects(true, false),
        vec![],
    );
    confirmed(&shell, ItemDtoKind::Ticket, stopped, cx).await;
    let found = (
        dialog(cx).read_with(cx, |dialog, cx| dialog.stage(cx)),
        shell.label("lifecycle-title", cx),
        shell.label("lifecycle-completed", cx),
        shell.rows("lifecycle-outcome", cx),
    );
    judge(
        "F7-6 a stopped close",
        format!("{found:?}"),
        format!(
            "{:?}",
            (
                Stage::Stopped,
                Some("Stopped at a safe point".to_owned()),
                Some(
                    "Completed: Save your latest edits, Bring in main and share with origin, Record the closure."
                        .to_owned()
                ),
                // Nothing is said of a merge, or of a sharing not asked.
                Vec::<String>::new(),
            )
        ),
    );
    escape(cx);

    // F7-7: the same request answered again, as a replay, shows the same
    // outcome as the first.
    asking(&shell, &root, Action::Promote, cx).await;
    let owed = || {
        branch_answer(
            &root,
            ItemDtoKind::Document,
            ResultCode::DiscoveryPending,
            Outcome::Partial,
            Some(promotion(Some("published"), false, Link::Url, &[])),
            effects(false, true),
            vec![retry(RequestId::new())],
        )
    };
    confirmed(&shell, ItemDtoKind::Document, owed(), cx).await;
    let before = seen(&shell, cx);
    // Earlier rows left promotions of their own, and they ended long ago:
    // the retry is the one request that is new, and the row waits for it.
    let sent_before = own_requests(&shell, ItemDtoKind::Document, cx);
    shell.backend.answer_job(JobKind::DocumentPromote, owed());
    shell.click("lifecycle-retry", cx);
    let again = own_requests(&shell, ItemDtoKind::Document, cx)
        .into_iter()
        .find(|id| !sent_before.contains(id))
        .expect("Retry sent the request again");
    shell.until_ended(again, cx).await;
    shell.run(cx);
    judge(
        "F7-7 a replayed answer",
        format!("{:?}", seen(&shell, cx)),
        format!("{before:?}"),
    );
    escape(cx);

    // F7-6, F7-7 for a withdraw: a stop at a safe point names the steps that
    // completed, and a replayed answer shows the same outcome.
    asking(&shell, &root, Action::Withdraw, cx).await;
    let mut stopped = branch_answer(
        &root,
        ItemDtoKind::Ticket,
        ResultCode::Cancelled,
        Outcome::Cancelled,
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
    stopped.command = Action::Withdraw.command().to_owned();
    confirmed_as(&shell, Action::Withdraw, stopped, cx).await;
    let found = (
        dialog(cx).read_with(cx, |dialog, cx| dialog.stage(cx)),
        shell.label("lifecycle-title", cx),
        shell.label("lifecycle-completed", cx),
        shell.rows("lifecycle-outcome", cx),
    );
    judge(
        "F7-6 a stopped withdraw",
        format!("{found:?}"),
        format!(
            "{:?}",
            (
                Stage::Stopped,
                Some("Stopped at a safe point".to_owned()),
                Some("Completed: Bring in main and share with origin.".to_owned()),
                Vec::<String>::new(),
            )
        ),
    );
    escape(cx);
    asking(&shell, &root, Action::Withdraw, cx).await;
    let owed_withdraw = || {
        let mut envelope = branch_answer(
            &root,
            ItemDtoKind::Ticket,
            ResultCode::DiscoveryPending,
            Outcome::Partial,
            Some(closure(
                "withdraw",
                "withdrawn",
                Some("published"),
                true,
                false,
                Link::Url,
                &[],
            )),
            effects(true, true),
            vec![retry(RequestId::new())],
        );
        envelope.command = Action::Withdraw.command().to_owned();
        envelope
    };
    confirmed_as(&shell, Action::Withdraw, owed_withdraw(), cx).await;
    let before = seen(&shell, cx);
    // As above: the withdraws earlier rows sent ended long ago.
    let sent_before = own_requests_as(&shell, Action::Withdraw, cx);
    shell
        .backend
        .answer_job(JobKind::TicketWithdrawClosure, owed_withdraw());
    shell.click("lifecycle-retry", cx);
    let again = own_requests_as(&shell, Action::Withdraw, cx)
        .into_iter()
        .find(|id| !sent_before.contains(id))
        .expect("Retry sent the request again");
    shell.until_ended(again, cx).await;
    shell.run(cx);
    judge(
        "F7-7 a replayed withdraw answer",
        format!("{:?}", seen(&shell, cx)),
        format!("{before:?}"),
    );
    escape(cx);

    // F7-7 for a cleanup: the same request answered again shows the same
    // outcome.
    asking(&shell, &root, Action::Cleanup, cx).await;
    let owed_cleanup = || {
        let mut envelope = branch_answer(
            &root,
            ItemDtoKind::Ticket,
            ResultCode::DiscoveryPending,
            Outcome::Partial,
            Some(crate::desktop::lifecycle_places_tests::cleaned(
                "ticket",
                TICKET,
                Some("deleted"),
                None,
            )),
            effects(false, false),
            vec![retry(RequestId::new())],
        );
        envelope.command = Action::Cleanup.command().to_owned();
        envelope
    };
    confirmed_as(&shell, Action::Cleanup, owed_cleanup(), cx).await;
    let before = seen(&shell, cx);
    // Earlier rows left cleanups of their own: the retry is the one request
    // that is new.
    let sent_before = own_requests_as(&shell, Action::Cleanup, cx);
    shell
        .backend
        .answer_job(JobKind::ContextCleanup, owed_cleanup());
    shell.click("lifecycle-retry", cx);
    let again = own_requests_as(&shell, Action::Cleanup, cx)
        .into_iter()
        .find(|id| !sent_before.contains(id))
        .expect("Retry sent the request again");
    shell.until_ended(again, cx).await;
    shell.run(cx);
    judge(
        "F7-7 a replayed cleanup answer",
        format!("{:?}", seen(&shell, cx)),
        format!("{before:?}"),
    );
    escape(cx);

    // F7-18a, decision 11: a resumed close or approval, with no preview,
    // that stops on its child's conflict or on a host shows the stop as its
    // own run does: Review changes… and Check host.
    for (n, (name, action, stop)) in [
        ("conflict", Action::Close, true),
        ("host", Action::Close, false),
        ("conflict", Action::Withdraw, true),
        ("host", Action::Withdraw, false),
        ("conflict", Action::Promote, true),
        ("host", Action::Promote, false),
        // A cleanup has no child, so only a host stops its resume.
        ("host", Action::Cleanup, false),
    ]
    .into_iter()
    .enumerate()
    {
        let kind = action.kind();
        list_lifecycle_row(&shell, &root, action, cx);
        let (code, data, recovery) = if stop {
            (
                ResultCode::RecoveryRequired,
                MutationDataDto::SynchronizationConflict(SynchronizationConflictMutationDto {
                    r#type: SynchronizationConflictType::SynchronizationConflict,
                    conflict: ConflictNextDto {
                        operation_id: "01ARZ3NDEKTSV4RRFFQ69G5FY9".to_owned(),
                        next_action: ConflictNextAction::Resolve,
                    },
                }),
                vec![],
            )
        } else {
            (
                ResultCode::HostApprovalRequired,
                MutationDataDto::Synchronization(SynchronizationMutationDto {
                    host: "git.example.invalid".to_owned(),
                    port: 22,
                    presented_algorithm: "ssh-ed25519".to_owned(),
                    presented_fingerprint: "SHA256:fixture".to_owned(),
                    pinned_algorithm: None,
                    pinned_fingerprint: None,
                }),
                vec![],
            )
        };
        let mut envelope = branch_answer(
            &root,
            kind,
            code,
            Outcome::Partial,
            Some(data),
            effects(false, false),
            recovery,
        );
        envelope.command = "operation resume".to_owned();
        let resume = finished(
            &shell,
            500 + n as u64,
            Intent::OperationResume {
                root: root.clone(),
                operation_id: OperationId::parse(RESUMED_OPERATION).unwrap(),
            },
            RequestId::new(),
            envelope,
            cx,
        );
        shell.set_mode(true, cx);
        follow_resume_of(&shell, &root, action, resume, cx);
        until_present(&shell, "lifecycle-title", cx).await;
        shell.set_mode(true, cx);
        let found = (
            dialog(cx).read_with(cx, |dialog, cx| dialog.stage(cx)),
            shell.label("lifecycle-title", cx),
            shell.present("lifecycle-resolve-conflict", cx),
            shell.present("lifecycle-check-host", cx),
            shell.present("lifecycle-no-record", cx),
        );
        let title = match action {
            Action::Close | Action::NewBranch => "Couldn't finish closing",
            Action::Withdraw => "Couldn't withdraw the closure",
            Action::Cleanup | Action::CleanupDocument => "Couldn't clean up",
            Action::Promote => "Couldn't finish approving",
        };
        judge(
            &format!("F7-18a a resumed {action:?} stopped on a {name}"),
            format!("{found:?}"),
            format!(
                "{:?}",
                (Stage::Failed, Some(title.to_owned()), stop, !stop, false)
            ),
        );
        escape(cx);
    }

    // F7-18: the stops of a pull-request close's and promote's own run that
    // carry no outcome of their own: a child's conflict, a locked key, the
    // transport and a blocker. Their outcome lines are empty (nothing is said
    // of a merge), no NO_RECORD shows for a written commit, and the blockers
    // of the answer's data are listed. Each answer offers `request.prepare`
    // so that a withheld Prepare again shows.
    for (name_of, action) in [
        ("close", Action::Close),
        ("withdraw", Action::Withdraw),
        ("promote", Action::Promote),
    ] {
        let kind = action.kind();
        let (title, item) = match action {
            Action::Close | Action::NewBranch => ("Couldn't finish closing", "ticket"),
            Action::Withdraw => ("Couldn't withdraw the closure", "ticket"),
            Action::Promote => ("Couldn't finish approving", "document"),
            Action::Cleanup | Action::CleanupDocument => {
                unreachable!("a cleanup has no child: its stops are F7-51's")
            }
        };
        let conflict =
            MutationDataDto::SynchronizationConflict(SynchronizationConflictMutationDto {
                r#type: SynchronizationConflictType::SynchronizationConflict,
                conflict: ConflictNextDto {
                    operation_id: "01ARZ3NDEKTSV4RRFFQ69G5FY9".to_owned(),
                    next_action: ConflictNextAction::Resolve,
                },
            });
        let blocked = MutationDataDto::Lifecycle(Box::new(short_of_main(
            kind,
            match kind {
                ItemDtoKind::Ticket => TICKET,
                ItemDtoKind::Document => DOCUMENT,
            },
            vec![LifecycleBlocker::PrimaryDirty],
        )));
        let stop_rows = [
            (
                "a child's conflict",
                ResultCode::RecoveryRequired,
                Outcome::Partial,
                Some(conflict),
                effects(true, false),
                vec!["lifecycle-retry", "lifecycle-resolve-conflict"],
                vec![format!(
                    "This {item}'s shared copy has a conflict to resolve first, then retry."
                )],
                0,
            ),
            (
                "a locked key",
                ResultCode::UnlockRequired,
                Outcome::Blocked,
                None,
                effects(true, false),
                vec!["lifecycle-unlock", "lifecycle-sharing-and-keys"],
                vec![],
                0,
            ),
            (
                "the transport",
                ResultCode::TransportUnavailable,
                Outcome::Partial,
                None,
                effects(true, false),
                vec!["lifecycle-retry"],
                vec![],
                0,
            ),
            (
                "a blocker",
                ResultCode::RecoveryRequired,
                Outcome::Blocked,
                Some(blocked),
                effects(true, false),
                vec!["lifecycle-retry", "lifecycle-open-folder"],
                vec![],
                1,
            ),
        ];
        for (stop, code, outcome, data, effects, buttons, guidance, blockers) in stop_rows {
            asking(&shell, &root, action, cx).await;
            let mut answer = branch_answer(
                &root,
                kind,
                code,
                outcome,
                data,
                effects,
                vec![retry(RequestId::new()), prepare()],
            );
            answer.command = action.command().to_owned();
            confirmed_as(&shell, action, answer, cx).await;
            let found = (seen(&shell, cx), shell.rows("lifecycle-blocker", cx).len());
            let want = (
                Seen {
                    stage: Stage::Failed,
                    title: title.to_owned(),
                    lines: vec![],
                    guidance,
                    buttons,
                    link: vec![],
                    sentence: None,
                    no_record: false,
                    made_ready: false,
                },
                blockers,
            );
            judge(
                &format!("F7-18 a {name_of} stopped by {stop}"),
                format!("{found:?}"),
                format!("{want:?}"),
            );
            escape(cx);
        }
    }

    // F7-29: a promote whose branch was deleted offers Republish…, which
    // asks to republish the item.
    asking(&shell, &root, Action::Promote, cx).await;
    let deleted = branch_answer(
        &root,
        ItemDtoKind::Document,
        ResultCode::RemoteBranchDeleted,
        Outcome::Blocked,
        Some(promotion(None, false, Link::None, &[])),
        effects(false, false),
        vec![prepare()],
    );
    confirmed(&shell, ItemDtoKind::Document, deleted, cx).await;
    shell
        .backend
        .answer_next_prepare("item republish", republish_preview(&shell, &root));
    shell.click("lifecycle-republish", cx);
    until_present(&shell, "confirm-ok", cx).await;
    judge(
        "F7-29 Republish… asks to republish",
        format!("{}", shell.present("confirm-ok", cx)),
        "true".to_owned(),
    );
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}
