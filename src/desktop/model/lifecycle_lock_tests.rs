//! The lifecycle lock's derivation (D5 design, A2; R-21, R-22), apart from
//! any view: the steps that lock, the rows a read leaves, and L-4's
//! exemption. The rows and answers are built from library types.

use gpui_kit::EntityId;
use manyhands::{
    repository::{
        ItemDtoKind, LifecycleCleanupPendingReason, LifecycleCleanupState, LifecycleMutationDto,
        LifecycleMutationType, OperationAction, OperationDto, OperationFamily, OperationListDto,
        OperationNextAction, OperationOwner,
    },
    results::ResultCode,
};

use super::{LifecycleLocks, LockKey, LockSource, LockState, Untidied, step_locks};
use crate::desktop::services::{ReadFailure, ReadResult, requests::DesktopRequestId};

const ROOT: &str = "/repo";
const ITEM: &str = "01ARZ3NDEKTSV4RRFFQ69G5KC0";
const OPERATION: &str = "01ARZ3NDEKTSV4RRFFQ69G5FY1";

fn key() -> LockKey {
    LockKey::new(ROOT, ITEM)
}

/// A closure's row at `step`, last updated at `updated`.
fn row(step: &str, updated: &str) -> OperationDto {
    OperationDto {
        owes_only_index_hand_off: false,
        operation_id: Some(OPERATION.to_owned()),
        family: OperationFamily::Remote,
        owner: OperationOwner::Repository,
        action: OperationAction::Close,
        state: step.to_owned(),
        completed_step: Some(step.to_owned()),
        next_action: Some(OperationNextAction::Resume),
        item_id: Some(ITEM.to_owned()),
        key_id: None,
        worktree: None,
        updated_at: Some(updated.to_owned()),
        failure_code: None,
        failure_detail: None,
        attribution: Default::default(),
    }
}

fn read(rows: Vec<OperationDto>) -> ReadResult<OperationListDto> {
    ReadResult::Ok(OperationListDto {
        items: rows,
        complete: true,
    })
}

fn state(locks: &LifecycleLocks) -> LockState {
    locks.state(&key(), false, false)
}

/// A lifecycle answer whose tidy-up is pending for `reason`.
fn pending(reason: Option<LifecycleCleanupPendingReason>) -> LifecycleMutationDto {
    LifecycleMutationDto {
        r#type: LifecycleMutationType::Lifecycle,
        kind: ItemDtoKind::Ticket,
        item_id: ITEM.to_owned(),
        recording: None,
        checkpoint_oid: None,
        integration: None,
        integration_oid: None,
        publication: None,
        publication_oid: None,
        publication_pending: None,
        cleanup: reason.map(|_| LifecycleCleanupState::Pending),
        cleanup_pending: reason,
        blockers: Vec::new(),
        made_ready: None,
        made_ready_state: None,
    }
}

/// R-21: L-1's steps leave the item editable; every other listed step,
/// closure `closing` and the tidy-up steps included, and a step the
/// desktop does not know, lock it.
#[test]
fn every_step_from_closing_or_integrating_on_locks() {
    for step in ["confirmed", "context_synchronized"] {
        assert!(!step_locks(step), "{step}");
    }
    for step in [
        "closing",
        "integrating",
        "integrated",
        "published",
        "publication_pending",
        "remote_deleted",
        "worktree_removing",
        "worktree_removed",
        "branch_deleted",
        "a_step_not_known_yet",
    ] {
        assert!(step_locks(step), "{step}");
    }
}

/// The record source, from a read; a busy read keeps the rows, a failed
/// one clears them (R-21).
#[test]
fn a_busy_read_keeps_the_rows_and_a_failed_one_clears_them() {
    let mut locks = LifecycleLocks::default();
    assert_eq!(state(&locks), LockState::Open, "nothing read");
    assert_eq!(locks.state(&key(), false, true), LockState::Awaiting);
    locks.rows_read(ROOT, &read(vec![row("integrated", "t1")]));
    assert_eq!(state(&locks), LockState::Locked(LockSource::Record));
    assert_eq!(locks.operations(&key()), [OPERATION]);
    locks.rows_read(ROOT, &ReadResult::Busy);
    assert_eq!(state(&locks), LockState::Locked(LockSource::Record));
    locks.rows_read(
        ROOT,
        &ReadResult::Failed(ReadFailure {
            code: ResultCode::RepositoryNotRegistered,
            recovery: Vec::new(),
        }),
    );
    assert_eq!(state(&locks), LockState::Open);
    locks.rows_read(ROOT, &read(vec![row("context_synchronized", "t2")]));
    assert_eq!(state(&locks), LockState::Open, "L-1");
}

/// The dialog and the worker lock whatever the rows say; a lifecycle
/// answer awaits its rows.
#[test]
fn the_dialog_and_the_worker_lock_and_an_answer_awaits_its_rows() {
    let mut locks = LifecycleLocks::default();
    locks.rows_read(ROOT, &read(Vec::new()));
    let dialog = EntityId::from(7u64);
    assert!(locks.set_dialog(dialog, key(), true));
    assert_eq!(state(&locks), LockState::Locked(LockSource::Dialog));
    assert!(locks.set_dialog(dialog, key(), false));
    assert_eq!(state(&locks), LockState::Open);
    assert_eq!(
        locks.state(&key(), true, false),
        LockState::Locked(LockSource::Worker)
    );
    locks.answered(key(), DesktopRequestId(1), None);
    assert_eq!(state(&locks), LockState::Awaiting);
    locks.rows_read(ROOT, &read(Vec::new()));
    assert_eq!(state(&locks), LockState::Open, "L-5");
}

/// L-4 and R-22: a tidy-up refused for a change the person can undo
/// exempts the row, until a later answer or the row's update; a refused
/// remote deletion does not (L-3).
#[test]
fn an_undoable_tidy_up_stop_exempts_its_row_until_it_changes() {
    let request = DesktopRequestId(4);
    for reason in [
        LifecycleCleanupPendingReason::ContextChanged,
        LifecycleCleanupPendingReason::IgnoredFiles,
        LifecycleCleanupPendingReason::RemoteContextChanged,
    ] {
        let mut locks = LifecycleLocks::default();
        locks.answered(key(), request, Some(&pending(Some(reason))));
        locks.rows_read(ROOT, &read(vec![row("publication_pending", "t1")]));
        let untidied = LockState::Untidied(Untidied { reason, request });
        assert_eq!(state(&locks), untidied, "{reason:?}");
        locks.rows_read(ROOT, &read(vec![row("publication_pending", "t1")]));
        assert_eq!(state(&locks), untidied, "the same row");
        locks.rows_read(ROOT, &read(vec![row("publication_pending", "t2")]));
        assert_eq!(
            state(&locks),
            LockState::Locked(LockSource::Record),
            "the row changed outside: {reason:?}"
        );
    }
    // A read that fails says nothing of the row: the exemption stays, and
    // the next good read of the same row is still not locked (R-21, R-22).
    let mut locks = LifecycleLocks::default();
    let changed = Some(LifecycleCleanupPendingReason::ContextChanged);
    locks.answered(key(), request, Some(&pending(changed)));
    locks.rows_read(ROOT, &read(vec![row("publication_pending", "t1")]));
    locks.rows_read(
        ROOT,
        &ReadResult::Failed(ReadFailure {
            code: ResultCode::RepositoryNotRegistered,
            recovery: Vec::new(),
        }),
    );
    assert_eq!(state(&locks), LockState::Open, "nothing is known meanwhile");
    locks.rows_read(ROOT, &read(vec![row("publication_pending", "t1")]));
    assert_eq!(
        state(&locks),
        LockState::Untidied(Untidied {
            reason: LifecycleCleanupPendingReason::ContextChanged,
            request
        }),
        "the same row after a failed read"
    );
    locks.rows_read(
        ROOT,
        &ReadResult::Failed(ReadFailure {
            code: ResultCode::RepositoryNotRegistered,
            recovery: Vec::new(),
        }),
    );
    locks.rows_read(ROOT, &read(vec![row("publication_pending", "t2")]));
    assert_eq!(
        state(&locks),
        LockState::Locked(LockSource::Record),
        "a row changed meanwhile still ends it"
    );

    let mut locks = LifecycleLocks::default();
    locks.answered(
        key(),
        request,
        Some(&pending(Some(
            LifecycleCleanupPendingReason::RemoteDeletionRejected,
        ))),
    );
    locks.rows_read(ROOT, &read(vec![row("published", "t1")]));
    assert_eq!(state(&locks), LockState::Locked(LockSource::Record));

    let mut locks = LifecycleLocks::default();
    let changed = Some(LifecycleCleanupPendingReason::ContextChanged);
    locks.answered(key(), request, Some(&pending(changed)));
    locks.rows_read(ROOT, &read(vec![row("publication_pending", "t1")]));
    locks.answered(key(), request, Some(&pending(None)));
    locks.rows_read(ROOT, &read(vec![row("publication_pending", "t1")]));
    assert_eq!(
        state(&locks),
        LockState::Locked(LockSource::Record),
        "a later answer"
    );
}

/// M-5: any of the item's rows in a locking step locks it, whatever order
/// the read lists them in.
#[test]
fn any_locking_row_of_the_item_locks_it() {
    let mut locks = LifecycleLocks::default();
    locks.rows_read(
        ROOT,
        &read(vec![
            row("context_synchronized", "t1"),
            row("closing", "t1"),
        ]),
    );
    assert_eq!(state(&locks), LockState::Locked(LockSource::Record));
}

/// M-6: a repository no longer listed is forgotten: listed again, it
/// awaits its first read.
#[test]
fn a_forgotten_repository_awaits_its_first_read_again() {
    let mut locks = LifecycleLocks::default();
    locks.rows_read(ROOT, &read(Vec::new()));
    locks.forget(ROOT);
    assert!(!locks.read(ROOT));
    assert_eq!(locks.state(&key(), false, true), LockState::Awaiting);
}

/// Design Part K's LP4 (R-14): the lock's words follow the verb and the mode,
/// from every source (the open dialog, the worker, the listed row), and the
/// tab, the drafts row and the workspace's Activity say them through one
/// function, `locked_text_of`. With no verb known they follow the item's
/// kind and mode, as for a close or a promote; a stranded cleanup's row at
/// `abandoned` reads "Cleanup stopped". Every row is built and then judged,
/// so one run names every row that fails.
#[test]
fn lp4_lock_words_follow_the_verb() {
    use manyhands::repository::OperationAttributionDto;

    use crate::desktop::{
        services::requests::LifecycleVerb,
        view::item::{lock_words_of, locked_text_of},
    };

    const CLOSING: &str = "Closing\u{2026}";
    const MERGING: &str = "Merging\u{2026}";
    const APPROVING: &str = "Approving\u{2026}";
    const WITHDRAWING: &str = "Withdrawing\u{2026}";
    const CLEANING_UP: &str = "Cleaning up\u{2026}";
    const STOPPED: &str = "Cleanup stopped";
    const RETIRING: &str = "Retiring\u{2026}";

    let mut failures: Vec<String> = Vec::new();
    let mut expect = |row: &str, found: &str, expected: &str| {
        if found != expected {
            failures.push(format!("{row}: found {found:?}, expected {expected:?}"));
        }
    };

    // The record source: a listed row of `action`, whose request's command
    // is `command`, in `step`, of an item of the action's kind, in a
    // direct or a pull-request repository.
    let listed = |action, command: Option<&str>, step: &str| OperationDto {
        action,
        state: step.to_owned(),
        attribution: OperationAttributionDto {
            command: command.map(str::to_owned),
            ..Default::default()
        },
        ..row(step, "t1")
    };
    let record = [
        (
            "K123 a ticket close row",
            OperationAction::Close,
            Some("ticket close"),
            "closing",
            false,
            CLOSING,
        ),
        (
            "K124 a direct promote row",
            OperationAction::Promote,
            Some("document promote"),
            "integrating",
            false,
            MERGING,
        ),
        (
            "K125 a pull-request promote row",
            OperationAction::Promote,
            Some("document promote"),
            "integrating",
            true,
            APPROVING,
        ),
        (
            "K126 a withdraw row",
            OperationAction::Close,
            Some("ticket withdraw-closure"),
            "closing",
            true,
            WITHDRAWING,
        ),
        (
            "K127 a ticket's cleanup row",
            OperationAction::Close,
            Some("context cleanup"),
            "remote_deleting",
            true,
            CLEANING_UP,
        ),
        (
            "K127 a document's cleanup row",
            OperationAction::Promote,
            Some("context cleanup"),
            "remote_deleting",
            false,
            CLEANING_UP,
        ),
        (
            "K128 a ticket row with no command",
            OperationAction::Close,
            None,
            "closing",
            true,
            CLOSING,
        ),
        (
            "K128 a direct document row with no command",
            OperationAction::Promote,
            None,
            "integrating",
            false,
            MERGING,
        ),
        (
            "K128 a pull-request document row with no command",
            OperationAction::Promote,
            None,
            "integrating",
            true,
            APPROVING,
        ),
        (
            "K129 a stranded cleanup row at abandoned",
            OperationAction::Close,
            Some("context cleanup"),
            "abandoned",
            true,
            STOPPED,
        ),
        (
            "K129 a document's stranded cleanup row",
            OperationAction::Promote,
            Some("context cleanup"),
            "abandoned",
            false,
            STOPPED,
        ),
    ];
    for (name, action, command, step, pull_request, words) in record {
        let kind = match action {
            OperationAction::Close => ItemDtoKind::Ticket,
            _ => ItemDtoKind::Document,
        };
        let mut locks = LifecycleLocks::default();
        locks.set_mode(ROOT, pull_request);
        locks.rows_read(ROOT, &read(vec![listed(action, command, step)]));
        let locked = state(&locks);
        expect(
            &format!("{name}: the item is locked by its record"),
            &format!("{locked:?}"),
            &format!("{:?}", LockState::Locked(LockSource::Record)),
        );
        // The tab, the drafts row and Activity say these words.
        expect(
            name,
            locked_text_of(locked, kind, locks.held(&key(), None)),
            words,
        );
    }

    // The dialog and the worker name their own verb, over the row's; a
    // dialog that names none leaves the row to answer (K114 to K120).
    let dialog = EntityId::from(7u64);
    let sources = [
        (
            "K114 a close dialog",
            Some(LifecycleVerb::Close),
            false,
            ItemDtoKind::Ticket,
            CLOSING,
        ),
        (
            "K115 a direct promote dialog",
            Some(LifecycleVerb::Promote),
            false,
            ItemDtoKind::Document,
            MERGING,
        ),
        (
            "K116 a pull-request promote dialog",
            Some(LifecycleVerb::Promote),
            true,
            ItemDtoKind::Document,
            APPROVING,
        ),
        (
            "a withdraw dialog",
            Some(LifecycleVerb::Withdraw),
            true,
            ItemDtoKind::Ticket,
            WITHDRAWING,
        ),
        (
            "a cleanup dialog",
            Some(LifecycleVerb::Cleanup),
            true,
            ItemDtoKind::Ticket,
            CLEANING_UP,
        ),
        (
            "a dialog with no verb, a ticket",
            None,
            true,
            ItemDtoKind::Ticket,
            CLOSING,
        ),
        (
            "a dialog with no verb, a direct document",
            None,
            false,
            ItemDtoKind::Document,
            MERGING,
        ),
        (
            "a dialog with no verb, a pull-request document",
            None,
            true,
            ItemDtoKind::Document,
            APPROVING,
        ),
    ];
    for (name, verb, pull_request, kind, words) in sources {
        let mut locks = LifecycleLocks::default();
        locks.set_mode(ROOT, pull_request);
        locks.rows_read(ROOT, &read(Vec::new()));
        locks.hold_dialog(dialog, key(), verb, true);
        let locked = state(&locks);
        expect(
            &format!("{name}: the dialog locks"),
            &format!("{locked:?}"),
            &format!("{:?}", LockState::Locked(LockSource::Dialog)),
        );
        expect(
            name,
            locked_text_of(locked, kind, locks.held(&key(), None)),
            words,
        );
    }
    let workers = [
        (
            "K119 a close in the worker",
            Some(LifecycleVerb::Close),
            false,
            ItemDtoKind::Ticket,
            CLOSING,
        ),
        (
            "K119 a direct promote in the worker",
            Some(LifecycleVerb::Promote),
            false,
            ItemDtoKind::Document,
            MERGING,
        ),
        (
            "K120 a pull-request promote in the worker",
            Some(LifecycleVerb::Promote),
            true,
            ItemDtoKind::Document,
            APPROVING,
        ),
        (
            "a withdraw in the worker",
            Some(LifecycleVerb::Withdraw),
            true,
            ItemDtoKind::Ticket,
            WITHDRAWING,
        ),
        (
            "a cleanup in the worker",
            Some(LifecycleVerb::Cleanup),
            true,
            ItemDtoKind::Document,
            CLEANING_UP,
        ),
        (
            "a resume in the worker names no verb: the row's",
            None,
            true,
            ItemDtoKind::Document,
            APPROVING,
        ),
    ];
    for (name, verb, pull_request, kind, words) in workers {
        let mut locks = LifecycleLocks::default();
        locks.set_mode(ROOT, pull_request);
        // A resume in the worker is the item's lifecycle; its listed row
        // is a promote's of the document, or a close's of the ticket.
        let action = match kind {
            ItemDtoKind::Ticket => OperationAction::Close,
            ItemDtoKind::Document => OperationAction::Promote,
        };
        locks.rows_read(ROOT, &read(vec![listed(action, None, "confirmed")]));
        let locked = locks.state(&key(), true, false);
        expect(
            &format!("{name}: the worker locks"),
            &format!("{locked:?}"),
            &format!("{:?}", LockState::Locked(LockSource::Worker)),
        );
        expect(
            name,
            locked_text_of(locked, kind, locks.held(&key(), verb)),
            words,
        );
    }

    // The verb unknown from every source: by the kind and the mode.
    for (name, kind, pull_request, words) in [
        ("no source, a ticket", ItemDtoKind::Ticket, false, CLOSING),
        (
            "no source, a document",
            ItemDtoKind::Document,
            false,
            MERGING,
        ),
        (
            "no source, a pull-request document",
            ItemDtoKind::Document,
            true,
            APPROVING,
        ),
    ] {
        let mut locks = LifecycleLocks::default();
        locks.set_mode(ROOT, pull_request);
        expect(name, lock_words_of(kind, locks.held(&key(), None)), words);
    }

    // "Retiring…" comes before any lifecycle's words, whoever holds the item
    // (K133 reads the order in `Services::lock`).
    let mut locks = LifecycleLocks::default();
    locks.rows_read(
        ROOT,
        &read(vec![listed(OperationAction::Close, None, "closing")]),
    );
    expect(
        "a retirement says so, not the row's words",
        locked_text_of(
            LockState::Locked(LockSource::Retiring),
            ItemDtoKind::Ticket,
            locks.held(&key(), None),
        ),
        RETIRING,
    );

    // A repository the workspace no longer lists is not in pull-request
    // mode: its words go by its kind as a direct one's.
    let mut locks = LifecycleLocks::default();
    locks.set_mode(ROOT, true);
    locks.forget(ROOT);
    expect(
        "a forgotten repository's mode",
        lock_words_of(ItemDtoKind::Document, locks.held(&key(), None)),
        MERGING,
    );

    assert!(
        failures.is_empty(),
        "LP4's rows that fail:\n{}",
        failures.join("\n")
    );
}

/// R-26 and K-4 (design Part J item 2): a record the list shows at
/// `confirmed` leaves its item editable, whatever its command and mode. The
/// list cannot tell a pull-request close's record on a new branch from a
/// close stopped at its synchronization, which stays editable so the person
/// can fix it, so a pull-request repository's `confirmed` record does not
/// lock either. Unchanged behaviour: this row is exempt from a red run.
#[test]
fn a_new_branch_record_at_confirmed_stays_unlocked() {
    for (name, action, command) in [
        ("a close", OperationAction::Close, "ticket close"),
        (
            "a withdraw",
            OperationAction::Close,
            "ticket withdraw-closure",
        ),
        ("a promote", OperationAction::Promote, "document promote"),
        ("a cleanup", OperationAction::Close, "context cleanup"),
    ] {
        for pull_request in [false, true] {
            let mut locks = LifecycleLocks::default();
            locks.set_mode(ROOT, pull_request);
            let mut listed = row("confirmed", "t1");
            listed.action = action;
            listed.attribution.command = Some(command.to_owned());
            locks.rows_read(ROOT, &read(vec![listed]));
            assert_eq!(
                state(&locks),
                LockState::Open,
                "{name} at confirmed, pull request {pull_request}"
            );
        }
    }
}
