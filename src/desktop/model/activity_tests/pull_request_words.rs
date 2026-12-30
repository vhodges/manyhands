//! Part F item 4, Activity's request words for a pull-request repository: a
//! close reads "Recording the closure of <item>" and "Recorded the closure
//! of <item>", a promote "Approving <item>" and "Approved <item>", with the
//! `Words.verb` forms "record the closure of <item>" and "approve <item>"
//! and the stage words of the path. A direct repository's words are today's.
//! A withdraw reads "Withdrawing the closure of <item>" and "Withdrew the
//! closure of <item>" (Task 9), and a cleanup "Cleaning up <item>" and
//! "Cleaned up <item>" (Task 11).

use manyhands::repository::{
    OperationAction, OperationDto, OperationFamily, OperationId, OperationListDto,
    OperationNextAction, OperationOwner, ProgressStage,
};

use super::support::{
    ITEM, ROOT, answer, derive_in, facts, finish, item, queue, root, row_of, stage, start,
};
use crate::desktop::{
    model::{activity::SharingFacts, operations::Operations},
    services::{ReadResult, requests::Intent},
};

#[test]
fn pull_request_request_words() {
    use manyhands::results::{Outcome, ResultCode};
    let close = || Intent::TicketClose {
        root: root(),
        id: item(),
    };
    let promote = || Intent::DocumentPromote {
        root: root(),
        id: item(),
    };
    let withdraw = || Intent::TicketWithdrawClosure {
        root: root(),
        id: item(),
    };
    let clean_up = || Intent::ContextCleanup {
        root: root(),
        id: item(),
        kind: manyhands::repository::ItemDtoKind::Ticket,
    };
    // Intent, the repository's mode, then what its row says queued, running
    // at a stage, finished and refused.
    #[allow(clippy::type_complexity)]
    let rows: Vec<(&str, Intent, bool, [ProgressStage; 2], [&str; 5])> = vec![
        (
            "a pull-request close",
            close(),
            true,
            [ProgressStage::Recording, ProgressStage::Publishing],
            [
                "Waiting to record the closure of \u{201c}Plan\u{201d}",
                "Recording the closure of \u{201c}Plan\u{201d}\u{2026} \u{b7} Recording the closure\u{2026}",
                "Recording the closure of \u{201c}Plan\u{201d}\u{2026} \u{b7} Sharing the branch\u{2026}",
                "Recorded the closure of \u{201c}Plan\u{201d}",
                "Couldn't record the closure of \u{201c}Plan\u{201d}",
            ],
        ),
        (
            "a withdraw",
            withdraw(),
            true,
            // `recording` is reported by a rerun, retry, resend or resume
            // only, and says what the step does (Ruling 6a-4).
            [ProgressStage::Recording, ProgressStage::Publishing],
            [
                "Waiting to withdraw the closure of \u{201c}Plan\u{201d}",
                "Withdrawing the closure of \u{201c}Plan\u{201d}\u{2026} \u{b7} Withdrawing the closure\u{2026}",
                "Withdrawing the closure of \u{201c}Plan\u{201d}\u{2026} \u{b7} Sharing the branch\u{2026}",
                "Withdrew the closure of \u{201c}Plan\u{201d}",
                "Couldn't withdraw the closure of \u{201c}Plan\u{201d}",
            ],
        ),
        (
            "a cleanup",
            clean_up(),
            true,
            // Its one step: the remote's branch deleted reports nothing, and
            // `cleaning_up` says what the step does (Part F item 4).
            [ProgressStage::Observing, ProgressStage::CleaningUp],
            [
                "Waiting to clean up \u{201c}Plan\u{201d}",
                "Cleaning up \u{201c}Plan\u{201d}\u{2026} \u{b7} Getting ready\u{2026}",
                "Cleaning up \u{201c}Plan\u{201d}\u{2026} \u{b7} Cleaning up\u{2026}",
                "Cleaned up \u{201c}Plan\u{201d}",
                "Couldn't clean up \u{201c}Plan\u{201d}",
            ],
        ),
        (
            "a pull-request promote",
            promote(),
            true,
            // A pull-request promote reports `connecting` to `pushing` only.
            [ProgressStage::Connecting, ProgressStage::Pushing],
            [
                "Waiting to approve \u{201c}Plan\u{201d}",
                "Approving \u{201c}Plan\u{201d}\u{2026} \u{b7} Connecting\u{2026}",
                "Approving \u{201c}Plan\u{201d}\u{2026} \u{b7} Sending your saved changes\u{2026}",
                "Approved \u{201c}Plan\u{201d}",
                "Couldn't approve \u{201c}Plan\u{201d}",
            ],
        ),
        (
            "a direct close",
            close(),
            false,
            [ProgressStage::Recording, ProgressStage::Publishing],
            [
                "Waiting to close \u{201c}Plan\u{201d}",
                "Closing \u{201c}Plan\u{201d}\u{2026} \u{b7} Marking it closed\u{2026}",
                "Closing \u{201c}Plan\u{201d}\u{2026} \u{b7} Sharing trunk\u{2026}",
                "Closed \u{201c}Plan\u{201d}",
                "Couldn't close \u{201c}Plan\u{201d}",
            ],
        ),
        (
            "a direct promote",
            promote(),
            false,
            [ProgressStage::Recording, ProgressStage::Publishing],
            [
                "Waiting to approve and merge \u{201c}Plan\u{201d}",
                "Approving and merging \u{201c}Plan\u{201d}\u{2026} \u{b7} Marking it closed\u{2026}",
                "Approving and merging \u{201c}Plan\u{201d}\u{2026} \u{b7} Sharing trunk\u{2026}",
                "Approved and merged \u{201c}Plan\u{201d}",
                "Couldn't approve and merge \u{201c}Plan\u{201d}",
            ],
        ),
    ];
    let mut failures = Vec::new();
    for (name, intent, pull_request, stages, want) in rows {
        let sharing = SharingFacts {
            pull_request,
            remote: Some("origin".to_owned()),
        };
        let title = |operations: &Operations| {
            let rows = derive_in(operations, &|_| facts(), true, Some("trunk"), &sharing);
            row_of(&rows, 1).title.clone()
        };
        let mut operations = Operations::default();
        queue(&mut operations, 1, intent.clone());
        let mut found = vec![title(&operations)];
        start(&mut operations, 1);
        stage(&mut operations, 1, stages[0], None);
        found.push(title(&operations));
        stage(&mut operations, 1, stages[1], None);
        found.push(title(&operations));
        finish(&mut operations, 1, answer(Outcome::Success, ResultCode::Ok));
        found.push(title(&operations));
        let mut refused = Operations::default();
        queue(&mut refused, 1, intent);
        start(&mut refused, 1);
        finish(
            &mut refused,
            1,
            answer(Outcome::Error, ResultCode::PushRejected),
        );
        found.push(title(&refused));
        for (found, want) in found.iter().zip(want) {
            if found != want {
                failures.push(format!("{name}: found {found:?}, expected {want:?}"));
            }
        }
    }
    // Ruling 7-2: a resume names no verb (`Intent::OperationResume`), so its
    // stage words follow the verb of the lifecycle row of its operation, by
    // the mode; the title and the tooltip say the same. A resume of an
    // operation no lifecycle row lists reads as before.
    const LISTED: &str = "01ARZ3NDEKTSV4RRFFQ69G5FY1";
    const OTHER: &str = "01ARZ3NDEKTSV4RRFFQ69G5FY2";
    let resumed = |operation: &str| Intent::OperationResume {
        root: root(),
        operation_id: OperationId::parse(operation).unwrap(),
    };
    let listed = |(action, command): (OperationAction, Option<&'static str>)| OperationDto {
        owes_only_index_hand_off: false,
        operation_id: Some(LISTED.to_owned()),
        family: OperationFamily::Remote,
        owner: OperationOwner::Repository,
        action,
        state: "integrating".to_owned(),
        completed_step: None,
        next_action: Some(OperationNextAction::Resume),
        item_id: Some(ITEM.to_owned()),
        key_id: None,
        worktree: None,
        updated_at: None,
        failure_code: None,
        failure_detail: None,
        attribution: manyhands::repository::OperationAttributionDto {
            command: command.map(str::to_owned),
            ..Default::default()
        },
    };
    // Name, the mode, the row listed (its action and its request's
    // command), the operation resumed, and the stage words after each of
    // `Recording` and `Publishing`.
    #[allow(clippy::type_complexity)]
    let resumes: Vec<(
        &str,
        bool,
        Option<(OperationAction, Option<&'static str>)>,
        &str,
        [&str; 2],
    )> = vec![
        (
            "a resumed pull-request close",
            true,
            Some((OperationAction::Close, None)),
            LISTED,
            [
                "Recording the closure\u{2026}",
                "Sharing the branch\u{2026}",
            ],
        ),
        (
            "a resumed withdraw (its row's command)",
            true,
            Some((OperationAction::Close, Some("ticket withdraw-closure"))),
            LISTED,
            [
                "Withdrawing the closure\u{2026}",
                "Sharing the branch\u{2026}",
            ],
        ),
        (
            "a resumed pull-request promote",
            true,
            Some((OperationAction::Promote, None)),
            LISTED,
            [
                "Recording the closure\u{2026}",
                "Sharing the branch\u{2026}",
            ],
        ),
        (
            "a resumed direct close",
            false,
            Some((OperationAction::Close, None)),
            LISTED,
            ["Marking it closed\u{2026}", "Sharing trunk\u{2026}"],
        ),
        (
            "a resume of an operation no lifecycle row lists, in a pull-request repository",
            true,
            Some((OperationAction::Close, None)),
            OTHER,
            ["Marking it closed\u{2026}", "Sharing trunk\u{2026}"],
        ),
        (
            "a resume with no row listed",
            true,
            None,
            LISTED,
            ["Marking it closed\u{2026}", "Sharing trunk\u{2026}"],
        ),
    ];
    for (name, pull_request, row, operation, want) in resumes {
        let sharing = SharingFacts {
            pull_request,
            remote: Some("origin".to_owned()),
        };
        let mut operations = Operations::default();
        let stamp = operations.load_pending(ROOT.to_owned());
        operations.apply_pending(
            stamp,
            ReadResult::Ok(OperationListDto {
                items: row.map(listed).into_iter().collect(),
                complete: true,
            }),
        );
        queue(&mut operations, 1, resumed(operation));
        start(&mut operations, 1);
        for (stage_at, want) in [ProgressStage::Recording, ProgressStage::Publishing]
            .into_iter()
            .zip(want)
        {
            stage(&mut operations, 1, stage_at, None);
            let rows = derive_in(&operations, &|_| facts(), true, Some("trunk"), &sharing);
            let row = row_of(&rows, 1);
            let title = format!("Finishing an operation in demo\u{2026} \u{b7} {want}");
            if row.title != title {
                failures.push(format!("{name}: found {:?}, expected {title:?}", row.title));
            }
            if row.detail.last().map(String::as_str) != Some(want) {
                failures.push(format!(
                    "{name}: the tooltip ends {:?}, expected {want:?}",
                    row.detail.last()
                ));
            }
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// K31, Part F item 7: a kept pull-request answer's entry in Activity says
/// what the answer says (its outcome lines), never "Nothing was merged into
/// <primary>.". A direct answer's words are today's.
#[test]
fn pull_request_answer_lines() {
    use manyhands::{
        repository::{
            MutationDataDto, PullRequestClosureMutationDto, PullRequestPromotionMutationDto,
        },
        results::{Envelope, Outcome, ResultCode, Scope},
    };
    use serde_json::json;

    let close_data = |action: &str, publication: Option<&str>| {
        MutationDataDto::PullRequestClosure(Box::new(
            PullRequestClosureMutationDto::from_stored_for_testing(&json!({
                "type": "pull_request_closure",
                "action": action,
                "closure": {"recording": "recorded", "closed_at": null},
                "checkpoint_oid": "0123456789012345678901234567890123456789",
                "publication": publication,
                "retired_context": null,
                "pull_request": null,
                "blockers": [],
            }))
            .expect("a pull-request closure's data"),
        ))
    };
    let promote_data = |publication: Option<&str>, holds: bool| {
        MutationDataDto::PullRequestPromotion(Box::new(
            PullRequestPromotionMutationDto::from_stored_for_testing(&json!({
                "type": "pull_request_promotion",
                "item_id": ITEM,
                "publication": publication,
                "primary_holds": holds,
                "pull_request": null,
                "blockers": [],
            }))
            .expect("a pull-request promotion's data"),
        ))
    };
    let cleanup_data = |remote_branch: Option<&str>, pending: Option<&str>| {
        MutationDataDto::ContextCleanup(Box::new(
            manyhands::repository::ContextCleanupMutationDto::from_stored_for_testing(&json!({
                "type": "context_cleanup",
                "item_id": ITEM,
                "kind": "ticket",
                "operation_id": LISTED,
                "remote_branch": remote_branch,
                "pending": pending,
                "configuration": null,
            }))
            .expect("a cleanup's data"),
        ))
    };
    // A cleanup's scope names the primary branch it is placed on, not the
    // item's branch: its words never name it.
    let primary_scope = Scope {
        branch: Some("trunk".to_owned()),
        ..Scope::default()
    };
    let clean_up = || Intent::ContextCleanup {
        root: root(),
        id: item(),
        kind: manyhands::repository::ItemDtoKind::Ticket,
    };
    let scope = Scope {
        branch: Some("manyhands/ticket/tk".to_owned()),
        ..Scope::default()
    };
    let close = || Intent::TicketClose {
        root: root(),
        id: item(),
    };
    let promote = || Intent::DocumentPromote {
        root: root(),
        id: item(),
    };
    let withdraw = || Intent::TicketWithdrawClosure {
        root: root(),
        id: item(),
    };
    #[allow(clippy::type_complexity)]
    let rows: Vec<(&str, Intent, bool, Envelope<MutationDataDto>, Option<&str>)> = vec![
        // F7-42 to F7-45, K33: a cleanup's lines, the remote's name from the
        // repository, no branch named, and a stop's reason.
        (
            "a cleanup that deleted its branch",
            clean_up(),
            true,
            Envelope::mutation(
                "context cleanup",
                primary_scope.clone(),
                Outcome::Success,
                ResultCode::Ok,
            )
            .with_data(cleanup_data(Some("deleted"), None)),
            Some("Deleted the branch on origin. Removed the copy on this computer."),
        ),
        (
            "a cleanup that found its branch gone",
            clean_up(),
            false,
            Envelope::mutation(
                "context cleanup",
                primary_scope.clone(),
                Outcome::Success,
                ResultCode::Ok,
            )
            .with_data(cleanup_data(Some("absent"), None)),
            Some("The branch was already gone from origin. Removed the copy on this computer."),
        ),
        (
            "a cleanup with no remote branch",
            clean_up(),
            true,
            Envelope::mutation(
                "context cleanup",
                primary_scope,
                Outcome::Success,
                ResultCode::Ok,
            )
            .with_data(cleanup_data(Some("none"), None)),
            Some("No remote branch to delete. Removed the copy on this computer."),
        ),
        (
            "a pull-request close, shared",
            close(),
            true,
            Envelope::mutation(
                "ticket close",
                scope.clone(),
                Outcome::Success,
                ResultCode::Ok,
            )
            .with_data(close_data("close", Some("published"))),
            Some("Recorded on manyhands/ticket/tk. Shared with origin."),
        ),
        (
            "a pull-request close, sharing pending",
            close(),
            true,
            Envelope::mutation(
                "ticket close",
                scope.clone(),
                Outcome::Success,
                ResultCode::Ok,
            )
            .with_data(close_data("close", None)),
            Some(
                "Recorded on manyhands/ticket/tk. Sharing is pending: share the ticket to finish.",
            ),
        ),
        (
            "a new branch",
            close(),
            true,
            Envelope::mutation(
                "ticket close",
                scope.clone(),
                Outcome::Success,
                ResultCode::Ok,
            )
            .with_data(close_data("new_branch", Some("published"))),
            None,
        ),
        (
            "a pull-request close already closing",
            close(),
            true,
            Envelope::mutation(
                "ticket close",
                scope.clone(),
                Outcome::Noop,
                ResultCode::AlreadyClosing,
            )
            .with_data(close_data("close", Some("published"))),
            Some("The branch already holds a closure."),
        ),
        (
            "a withdraw, shared",
            withdraw(),
            true,
            Envelope::mutation(
                "ticket withdraw-closure",
                scope.clone(),
                Outcome::Success,
                ResultCode::Ok,
            )
            .with_data(close_data("withdraw", Some("published"))),
            Some(
                "The pull request stays open: decline it on the forge, or close the ticket again later.",
            ),
        ),
        (
            "a withdraw of a branch that holds no closure",
            withdraw(),
            true,
            Envelope::mutation(
                "ticket withdraw-closure",
                scope.clone(),
                Outcome::Noop,
                ResultCode::AlreadyApplied,
            )
            .with_data(close_data("withdraw", None)),
            Some("The branch holds no closure."),
        ),
        (
            "a pull-request promote, shared",
            promote(),
            true,
            Envelope::mutation(
                "document promote",
                scope.clone(),
                Outcome::Success,
                ResultCode::Ok,
            )
            .with_data(promote_data(Some("published"), false)),
            Some("Shared with origin."),
        ),
        (
            "a pull-request promote of a document the primary holds",
            promote(),
            true,
            Envelope::mutation(
                "document promote",
                scope.clone(),
                Outcome::Noop,
                ResultCode::AlreadyApplied,
            )
            .with_data(promote_data(None, true)),
            Some("trunk already holds this document."),
        ),
        (
            "a direct close that kept nothing of main",
            close(),
            false,
            Envelope::mutation("ticket close", scope, Outcome::Success, ResultCode::Ok),
            Some("Nothing was merged into trunk."),
        ),
    ];
    let mut failures = Vec::new();
    for (name, intent, pull_request, envelope, want) in rows {
        let sharing = SharingFacts {
            pull_request,
            remote: Some("origin".to_owned()),
        };
        let mut operations = Operations::default();
        queue(&mut operations, 1, intent);
        start(&mut operations, 1);
        finish(&mut operations, 1, envelope);
        let rows = derive_in(&operations, &|_| facts(), true, Some("trunk"), &sharing);
        let found = row_of(&rows, 1).description.clone();
        let want = want.map(str::to_owned);
        if found != want {
            failures.push(format!("{name}: found {found:?}, expected {want:?}"));
        }
        if found
            .as_deref()
            .is_some_and(|found| found.contains("merged into"))
            && pull_request
        {
            failures.push(format!("{name}: names a merge: {found:?}"));
        }
    }
    // Ruling 7-2, K31: the resume of a lifecycle row, which names no verb,
    // reads the pull-request words of the row's verb: a resumed close and a
    // resumed promote say what the answer says, not "Nothing was merged into
    // <primary>.".
    const LISTED: &str = "01ARZ3NDEKTSV4RRFFQ69G5FY1";
    for (name, action, command, envelope, want) in [
        (
            "a resumed withdraw",
            OperationAction::Close,
            Some("ticket withdraw-closure"),
            Envelope::mutation(
                "operation resume",
                Scope {
                    branch: Some("manyhands/ticket/tk".to_owned()),
                    ..Scope::default()
                },
                Outcome::Success,
                ResultCode::Ok,
            )
            .with_data(close_data("withdraw", Some("published"))),
            "The pull request stays open: decline it on the forge, or close the ticket again later.",
        ),
        (
            "a resumed pull-request close",
            OperationAction::Close,
            None,
            Envelope::mutation(
                "operation resume",
                Scope {
                    branch: Some("manyhands/ticket/tk".to_owned()),
                    ..Scope::default()
                },
                Outcome::Success,
                ResultCode::Ok,
            )
            .with_data(close_data("close", Some("published"))),
            "Recorded on manyhands/ticket/tk. Shared with origin.",
        ),
        (
            "a resumed pull-request promote",
            OperationAction::Promote,
            None,
            Envelope::mutation(
                "operation resume",
                Scope::default(),
                Outcome::Success,
                ResultCode::Ok,
            )
            .with_data(promote_data(Some("published"), false)),
            "Shared with origin.",
        ),
    ] {
        let mut operations = Operations::default();
        let stamp = operations.load_pending(ROOT.to_owned());
        operations.apply_pending(
            stamp,
            ReadResult::Ok(OperationListDto {
                items: vec![OperationDto {
                    owes_only_index_hand_off: false,
                    operation_id: Some(LISTED.to_owned()),
                    family: OperationFamily::Remote,
                    owner: OperationOwner::Repository,
                    action,
                    state: "integrating".to_owned(),
                    completed_step: None,
                    next_action: Some(OperationNextAction::Resume),
                    item_id: Some(ITEM.to_owned()),
                    key_id: None,
                    worktree: None,
                    updated_at: None,
                    failure_code: None,
                    failure_detail: None,
                    attribution: manyhands::repository::OperationAttributionDto {
                        command: command.map(str::to_owned),
                        ..Default::default()
                    },
                }],
                complete: true,
            }),
        );
        queue(
            &mut operations,
            1,
            Intent::OperationResume {
                root: root(),
                operation_id: OperationId::parse(LISTED).unwrap(),
            },
        );
        start(&mut operations, 1);
        finish(&mut operations, 1, envelope);
        let sharing = SharingFacts {
            pull_request: true,
            remote: Some("origin".to_owned()),
        };
        let rows = derive_in(&operations, &|_| facts(), true, Some("trunk"), &sharing);
        let found = row_of(&rows, 1).description.clone();
        if found.as_deref() != Some(want) {
            failures.push(format!("{name}: found {found:?}, expected {want:?}"));
        }
    }
    // Ruling 9-4: a finished resume whose lifecycle row has dropped from the
    // list (the resume settled it) names no verb, so its path is the
    // answer's data's, in LP8's order; its words are the pull-request words.
    for (name, envelope, want) in [
        (
            "a resumed pull-request close, its row gone",
            Envelope::mutation(
                "operation resume",
                Scope {
                    branch: Some("manyhands/ticket/tk".to_owned()),
                    ..Scope::default()
                },
                Outcome::Success,
                ResultCode::Ok,
            )
            .with_data(close_data("close", Some("published"))),
            "Recorded on manyhands/ticket/tk. Shared with origin.",
        ),
        (
            "a resumed pull-request promote, its row gone",
            Envelope::mutation(
                "operation resume",
                Scope::default(),
                Outcome::Success,
                ResultCode::Ok,
            )
            .with_data(promote_data(Some("published"), false)),
            "Shared with origin.",
        ),
        (
            "a resumed cleanup, its row gone",
            Envelope::mutation(
                "operation resume",
                Scope::default(),
                Outcome::Success,
                ResultCode::Ok,
            )
            .with_data(cleanup_data(Some("deleted"), None)),
            "Deleted the branch on origin. Removed the copy on this computer.",
        ),
        (
            "a resumed withdraw, its row gone",
            Envelope::mutation(
                "operation resume",
                Scope::default(),
                Outcome::Success,
                ResultCode::Ok,
            )
            .with_data(close_data("withdraw", Some("published"))),
            "The pull request stays open: decline it on the forge, or close the ticket again later.",
        ),
    ] {
        let mut operations = Operations::default();
        queue(
            &mut operations,
            1,
            Intent::OperationResume {
                root: root(),
                operation_id: OperationId::parse(LISTED).unwrap(),
            },
        );
        start(&mut operations, 1);
        finish(&mut operations, 1, envelope);
        let sharing = SharingFacts {
            pull_request: true,
            remote: Some("origin".to_owned()),
        };
        let rows = derive_in(&operations, &|_| facts(), true, Some("trunk"), &sharing);
        let found = row_of(&rows, 1).description.clone();
        if found.as_deref() != Some(want) {
            failures.push(format!("{name}: found {found:?}, expected {want:?}"));
        }
    }
    // Ruling 11-1, F7-46: a cleanup that stopped with `pending`
    // `recovery_required` and no remote branch passed, for a cause that is
    // not the removal's (the library gives `recovery_required` to every stop
    // but a cancel, a changed configuration, busy and a yielding poll): the
    // row says that cause, the answer's own message, and never that the
    // copy's removal failed.
    for code in [
        ResultCode::TransportUnavailable,
        ResultCode::UnlockRequired,
        ResultCode::PushRejected,
    ] {
        let mut operations = Operations::default();
        queue(&mut operations, 1, clean_up());
        start(&mut operations, 1);
        finish(
            &mut operations,
            1,
            Envelope::mutation(
                "context cleanup",
                Scope {
                    branch: Some("trunk".to_owned()),
                    ..Scope::default()
                },
                Outcome::Partial,
                code,
            )
            .with_data(cleanup_data(None, Some("recovery_required"))),
        );
        let sharing = SharingFacts {
            pull_request: true,
            remote: Some("origin".to_owned()),
        };
        let rows = derive_in(&operations, &|_| facts(), true, Some("trunk"), &sharing);
        let found = row_of(&rows, 1).description.clone();
        let want = format!("{} Your work is safe on this computer.", code.message());
        if found.as_deref() != Some(want.as_str()) {
            failures.push(format!(
                "a cleanup stopped by {}: found {found:?}, expected {want:?}",
                code.as_str()
            ));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}
