//! Re-entering a request: what `execute` does with a request whose record
//! is `accepted`, because an earlier call of it started and its end was
//! not recorded.

use manyhands::{
    canonical::{
        metadata::{MetadataChange, MetadataPatch},
        short_code,
    },
    repository::{
        FailurePoint, Mutation, MutationDataDto, RelationshipWrite, RequestState,
        TicketCreateInput, TicketSaveInput, request_store::JournalRow,
    },
    results::{
        CheckpointEffect, DiscoveryEffect, Effects, Envelope, FailureClass, Outcome, ResultCode,
        WriteEffect,
    },
};

use crate::support::{
    FailOnce,
    items::TICKET_A,
    mutation::{
        self, BODY, REQUEST_1, REQUEST_2, REQUEST_3, TICKET_NEW, TITLE, World, recovery_actions,
        ticket_data,
    },
};

fn failing_at(point: FailurePoint) -> World {
    World::with_service(|data| FailOnce::at(point).open_service(data))
}

/// A save of `TICKET_A` with another body than `World::save` gives it.
fn earlier_save(world: &World, token: &str) -> Mutation {
    Mutation::TicketSave(TicketSaveInput {
        draft: World::draft("An earlier title", "An earlier body.\n"),
        ..world.save_input(TICKET_A, token)
    })
}

/// Asserts that `envelope` is the result of a save that wrote and
/// committed, that its commit is the newest of `commits` checkpoints on
/// the ticket's branch, and that the request's record is finished with it.
fn assert_finished_with_its_commit(
    world: &World,
    request_id: &str,
    envelope: &Envelope<MutationDataDto>,
    commits: usize,
    what: &str,
) {
    assert_eq!(
        (envelope.outcome, envelope.code),
        (Outcome::Success, ResultCode::Ok),
        "{what}"
    );
    assert_eq!(envelope.effects.write, WriteEffect::Written, "{what}");
    assert_eq!(
        envelope.effects.checkpoint,
        CheckpointEffect::Committed,
        "{what}"
    );
    assert_eq!(
        envelope.effects.discovery,
        DiscoveryEffect::Current,
        "{what}"
    );
    assert_eq!(world.branch_commits(TICKET_A), commits, "{what}");
    assert_eq!(
        envelope.effects.commit_oid,
        world.branch_tip(TICKET_A).map(|tip| tip.to_string()),
        "{what}"
    );
    assert!(recovery_actions(envelope).is_empty(), "{what}");
    let source = world.worktree_source(TICKET_A);
    assert!(source.contains(TITLE) && source.contains(BODY), "{what}");

    let record = world.record(request_id).expect("a record");
    assert_eq!(record.state, RequestState::Finished, "{what}");
    let result = record.result.expect("a stored result");
    assert_eq!(result.outcome, Outcome::Success, "{what}");
    assert_eq!(result.effects, envelope.effects, "{what}");
    // The operation the request began is the one that finished.
    assert_eq!(
        Some(record.operations[0].operation_id.to_string()),
        envelope.operation_id,
        "{what}"
    );
    assert!(
        matches!(
            world.journal_row(&envelope.operation_id.clone().unwrap()),
            JournalRow::Final {
                owes_work: false,
                ..
            }
        ),
        "{what}"
    );
    assert_eq!(world.pending_journal_rows(), 0, "{what}");
}

#[test]
fn a_retry_finishes_a_request_that_stopped_after_its_write() {
    let mut world = failing_at(FailurePoint::AfterOwnedWriteBeforeLifecyclePersistence);
    let token = world.token(TICKET_A);
    let first = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_eq!(first.outcome, Outcome::Partial);
    assert_eq!(first.effects.checkpoint, CheckpointEffect::Pending);
    assert_eq!(world.branch_commits(TICKET_A), 0);

    world.reopen();
    let retry = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_finished_with_its_commit(&world, REQUEST_1, &retry, 1, "the retry");
    assert_eq!(retry.operation_id, first.operation_id);
    assert_eq!(world.record(REQUEST_1).unwrap().attempt, 2);

    // And the finished request is then answered from its record.
    let replay = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_eq!(replay.effects, retry.effects);
    assert_eq!(world.branch_commits(TICKET_A), 1);
}

#[test]
fn a_retry_completes_a_metadata_save_that_stopped_after_its_write() {
    let mut world = failing_at(FailurePoint::AfterOwnedWriteBeforeLifecyclePersistence);
    let token = world.token(TICKET_A);
    let metadata = || MetadataPatch {
        entries: vec![
            ("wave".to_owned(), MetadataChange::Set(serde_json::json!(3))),
            (
                "component".to_owned(),
                MetadataChange::Set(serde_json::json!("parser")),
            ),
        ],
    };
    let save = |world: &World| {
        Mutation::TicketSave(TicketSaveInput {
            metadata: metadata(),
            ..world.save_input(TICKET_A, &token)
        })
    };
    let first = world.execute(REQUEST_1, save(&world));
    assert_eq!(first.outcome, Outcome::Partial);
    assert_eq!(first.effects.checkpoint, CheckpointEffect::Pending);
    assert_eq!(world.branch_commits(TICKET_A), 0);
    assert!(
        world
            .worktree_source(TICKET_A)
            .contains("wave: 3\ncomponent: parser\n")
    );

    // Re-entry runs neither `prepare` nor `validate`: the patch the binding
    // holds reaches the domain call all the same.
    world.reopen();
    let retry = world.execute(REQUEST_1, save(&world));
    assert_finished_with_its_commit(&world, REQUEST_1, &retry, 1, "the retry");
    assert_eq!(retry.operation_id, first.operation_id);
    let committed = world.worktree_source(TICKET_A);
    assert!(
        committed.contains("wave: 3\ncomponent: parser\n"),
        "{committed}"
    );
    assert_eq!(world.branch_commits(TICKET_A), 1);
}

#[test]
fn a_retry_finishes_a_request_that_stopped_before_discovery() {
    let mut world = failing_at(FailurePoint::BeforeIndexTransactionCommit);
    let token = world.token(TICKET_A);
    let first = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_eq!(
        (first.outcome, first.code),
        (Outcome::Partial, ResultCode::DiscoveryPending)
    );
    let commit = first.effects.commit_oid.clone().expect("a commit");

    world.reopen();
    let retry = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    // The domain's second call changes nothing and names no commit; the
    // commit is the one the request's first attempt made.
    assert_finished_with_its_commit(&world, REQUEST_1, &retry, 1, "the retry");
    assert_eq!(retry.effects.commit_oid, Some(commit));
}

/// The four points a save can be interrupted at, and whether the file was
/// written by then.
const INTERRUPTIONS: [(FailurePoint, bool); 4] = [
    (FailurePoint::BeforeItemWrite, false),
    (
        FailurePoint::AfterOwnedWriteBeforeLifecyclePersistence,
        true,
    ),
    (FailurePoint::BeforeCheckpointCommit, true),
    (FailurePoint::BeforeIndexTransactionCommit, true),
];

#[test]
fn a_retry_completes_a_save_interrupted_at_each_fault_point() {
    for (point, written) in INTERRUPTIONS {
        // `false`: the ticket's first save, which creates its editing
        // context. `true`: a ticket that has one, which the index knows,
        // so the caller's token is of the file the save rewrites.
        for has_context in [false, true] {
            let what = format!("{point:?}, context {has_context}");
            let mut world = World::new();
            let mut commits = 0;
            if has_context {
                let earlier =
                    world.execute(REQUEST_2, earlier_save(&world, &world.token(TICKET_A)));
                assert_eq!(earlier.outcome, Outcome::Success, "{what}");
                commits = 1;
            }
            world.service = FailOnce::at(point).open_service(world.data.path());
            let token = world.token(TICKET_A);
            let first = world.execute(REQUEST_1, world.save(TICKET_A, &token));
            // Nothing was written before `BeforeItemWrite`: the file is
            // not what the request intended, so the result is an error.
            // The domain marked its effect before that point, so its row
            // is pending and the record stays all the same.
            let expected = if written {
                Outcome::Partial
            } else {
                Outcome::Error
            };
            assert_eq!(first.outcome, expected, "{what}");
            assert_eq!(
                world.worktree_source(TICKET_A).contains(TITLE),
                written,
                "{what}"
            );
            let record = world.record(REQUEST_1).expect("the record stays");
            assert_eq!(record.state, RequestState::Accepted, "{what}");
            assert!(
                world
                    .journal_row(&first.operation_id.clone().unwrap())
                    .in_flight(),
                "{what}"
            );
            // The first attempt's own write made the caller's token stale.
            assert_eq!(
                world.token(TICKET_A) != token,
                written && has_context,
                "{what}"
            );

            // A fresh service, as the next process would open, and the
            // same input, token included.
            world.reopen();
            let retry = world.execute(REQUEST_1, world.save(TICKET_A, &token));
            assert_finished_with_its_commit(&world, REQUEST_1, &retry, commits + 1, &what);
            assert_eq!(retry.operation_id, first.operation_id, "{what}");
        }
    }
}

/// A world whose first accepted request loses its output: the domain call
/// runs, and the result is discarded before the record is settled, as a
/// process that died there would leave it.
fn losing_output() -> World {
    failing_at(FailurePoint::BeforeRequestSettlement)
}

/// Asserts that the request's record is as a dead process leaves it:
/// accepted, with no result, and its operation completed.
fn assert_output_lost(world: &World, request_id: &str, lost: &Envelope<MutationDataDto>) {
    assert_eq!(
        (lost.outcome, lost.code),
        (Outcome::Error, ResultCode::InternalError)
    );
    assert_eq!(lost.effects.commit_oid, None);
    let record = world.record(request_id).expect("the record stays");
    assert_eq!((record.state, record.attempt), (RequestState::Accepted, 1));
    assert_eq!(record.result, None);
    assert!(matches!(
        world.journal_row(&record.operations[0].operation_id.to_string()),
        JournalRow::Final {
            owes_work: false,
            ..
        }
    ));
    assert_eq!(world.pending_journal_rows(), 0);
}

#[test]
fn a_retry_after_lost_output_reports_the_commit_and_makes_none() {
    let mut world = losing_output();
    let token = world.token(TICKET_A);
    let lost = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_output_lost(&world, REQUEST_1, &lost);
    assert_eq!(world.branch_commits(TICKET_A), 1, "the save committed");
    let commit = world.branch_tip(TICKET_A).unwrap();

    world.reopen();
    let retry = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_finished_with_its_commit(&world, REQUEST_1, &retry, 1, "the retry");
    assert_eq!(retry.effects.commit_oid, Some(commit.to_string()));
    assert_eq!(world.branch_tip(TICKET_A), Some(commit), "no second commit");
}

#[test]
fn a_retry_after_lost_output_and_another_save_reports_the_first_commit() {
    let mut world = losing_output();
    let token = world.token(TICKET_A);
    let lost = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_output_lost(&world, REQUEST_1, &lost);
    let first_commit = world.branch_tip(TICKET_A).unwrap();

    // Another request saves the ticket with other content.
    world.reopen();
    let second = world.execute(REQUEST_2, earlier_save(&world, &world.token(TICKET_A)));
    assert_eq!(second.outcome, Outcome::Success);
    let second_commit = world.branch_tip(TICKET_A).unwrap();
    assert_ne!(second_commit, first_commit);
    let saved = world.worktree_source(TICKET_A);
    assert!(saved.contains("An earlier body."));

    let retry = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_eq!(
        (retry.outcome, retry.code),
        (Outcome::Success, ResultCode::Ok)
    );
    assert_eq!(retry.effects.write, WriteEffect::Written);
    assert_eq!(retry.effects.checkpoint, CheckpointEffect::Committed);
    assert_eq!(retry.effects.discovery, DiscoveryEffect::Current);
    assert_eq!(retry.effects.commit_oid, Some(first_commit.to_string()));
    assert!(recovery_actions(&retry).is_empty());
    // The later save is still what the branch and the file hold.
    assert_eq!(world.branch_tip(TICKET_A), Some(second_commit));
    assert_eq!(world.branch_commits(TICKET_A), 2);
    assert_eq!(world.worktree_source(TICKET_A), saved);
    let record = world.record(REQUEST_1).expect("a record");
    assert_eq!(record.state, RequestState::Finished);
    assert_eq!(record.result.unwrap().effects, retry.effects);

    // And again, from the record.
    let replay = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_eq!(replay.effects, retry.effects);
    assert_eq!(world.worktree_source(TICKET_A), saved);
    assert_eq!(world.pending_journal_rows(), 0);
}

#[test]
fn a_retry_after_the_lost_output_of_a_save_that_changed_nothing_is_a_no_op() {
    // `false`: the ticket's first save, of what its file already holds.
    // `true`: the same content saved twice, so an earlier commit on the
    // branch holds exactly what the request intends.
    for committed_before in [false, true] {
        let what = format!("committed before: {committed_before}");
        let mut world = World::new();
        let mut commits = 0;
        if committed_before {
            let earlier = world.execute(REQUEST_2, world.save(TICKET_A, &world.token(TICKET_A)));
            assert_eq!(earlier.outcome, Outcome::Success, "{what}");
            commits = 1;
        }
        world.service =
            FailOnce::at(FailurePoint::BeforeRequestSettlement).open_service(world.data.path());
        let token = world.token(TICKET_A);
        let draft = if committed_before {
            World::draft(TITLE, BODY)
        } else {
            World::unchanged_draft()
        };
        let save = |world: &World| {
            Mutation::TicketSave(TicketSaveInput {
                draft: draft.clone(),
                ..world.save_input(TICKET_A, &token)
            })
        };
        let lost = world.execute(REQUEST_1, save(&world));
        assert_output_lost(&world, REQUEST_1, &lost);
        assert_eq!(world.branch_commits(TICKET_A), commits, "{what}");

        world.reopen();
        let retry = world.execute(REQUEST_1, save(&world));
        assert_eq!(
            (retry.outcome, retry.code),
            (Outcome::Noop, ResultCode::AlreadyApplied),
            "{what}"
        );
        assert_eq!(retry.effects.write, WriteEffect::Unchanged, "{what}");
        assert_eq!(
            retry.effects.checkpoint,
            CheckpointEffect::Unchanged,
            "{what}"
        );
        assert_eq!(
            retry.effects.discovery,
            DiscoveryEffect::NotRequested,
            "{what}"
        );
        assert_eq!(retry.effects.commit_oid, None, "{what}");
        assert_eq!(world.branch_commits(TICKET_A), commits, "{what}");
        let record = world.record(REQUEST_1).expect("a record");
        assert_eq!(record.state, RequestState::Finished, "{what}");
        assert_eq!(record.result.unwrap().outcome, Outcome::Noop, "{what}");
    }
}

/// A path no request touches.
const UNRELATED: &str = "notes/unrelated.md";

#[test]
fn unrelated_commits_do_not_stop_a_retry() {
    // An item with no editing context: the first save is interrupted
    // before the context exists, and then once it does, and someone
    // commits to primary in between.
    for point in [
        FailurePoint::BeforeContextBranchCreation,
        FailurePoint::BeforeItemWrite,
    ] {
        let what = format!("no context, {point:?}");
        let mut world = failing_at(point);
        let token = world.token(TICKET_A);
        let first = world.execute(REQUEST_1, world.save(TICKET_A, &token));
        assert_eq!(first.outcome, Outcome::Error, "{what}");
        assert_eq!(
            world.record(REQUEST_1).map(|record| record.state),
            Some(RequestState::Accepted),
            "{what}"
        );
        world.commit_on_primary(UNRELATED, "A developer's commit.\n");

        world.reopen();
        let retry = world.execute(REQUEST_1, world.save(TICKET_A, &token));
        assert_eq!(
            (retry.outcome, retry.code),
            (Outcome::Success, ResultCode::Ok),
            "{what}"
        );
        assert_eq!(
            retry.effects.commit_oid,
            world.branch_tip(TICKET_A).map(|tip| tip.to_string()),
            "{what}"
        );
        assert_eq!(world.branch_commits(TICKET_A), 1, "{what}");
        assert!(world.worktree_source(TICKET_A).contains(TITLE), "{what}");
        assert_eq!(
            world.record(REQUEST_1).map(|record| record.state),
            Some(RequestState::Finished),
            "{what}"
        );
        assert_eq!(world.pending_journal_rows(), 0, "{what}");
    }

    // An item with an editing context: someone commits another path to
    // its branch between the interruption and the retry.
    for (point, _) in INTERRUPTIONS {
        let what = format!("context, {point:?}");
        let mut world = World::new();
        let earlier = world.execute(REQUEST_2, earlier_save(&world, &world.token(TICKET_A)));
        assert_eq!(earlier.outcome, Outcome::Success, "{what}");
        world.service = FailOnce::at(point).open_service(world.data.path());
        let token = world.token(TICKET_A);
        let first = world.execute(REQUEST_1, world.save(TICKET_A, &token));
        assert_ne!(first.outcome, Outcome::Success, "{what}");
        let unrelated = world.commit_in_context(TICKET_A, UNRELATED, "A comment, say.\n");

        world.reopen();
        let retry = world.execute(REQUEST_1, world.save(TICKET_A, &token));
        assert_eq!(
            (retry.outcome, retry.code),
            (Outcome::Success, ResultCode::Ok),
            "{what}"
        );
        // One commit of the request's, whichever side of the unrelated
        // commit it is on, and it is the one reported.
        assert_eq!(world.branch_commits(TICKET_A), 3, "{what}");
        let reported = retry.effects.commit_oid.clone().expect("a commit");
        assert_ne!(reported, unrelated.to_string(), "{what}");
        assert_ne!(Some(reported), earlier.effects.commit_oid, "{what}");
        assert!(world.worktree_source(TICKET_A).contains(TITLE), "{what}");
        assert_eq!(
            world.record(REQUEST_1).map(|record| record.state),
            Some(RequestState::Finished),
            "{what}"
        );
        assert_eq!(world.pending_journal_rows(), 0, "{what}");
    }
}

/// The ticket's file as someone else would leave it: not what any request
/// here intends.
fn foreign_source() -> String {
    crate::support::items::ticket_source(TICKET_A, "Changed by someone else", "")
}

/// What a refused request left of its own operation, which decides what
/// its result offers.
#[derive(Clone, Copy)]
enum Own {
    /// Its operation is still pending, and its record accepted: the
    /// result ends with `repo.inspect` and the abandon of that operation.
    Pending,
    /// Nothing is in flight: the result offers nothing.
    Nothing,
}

/// Asserts that `envelope` is `external_change` with nothing done, and
/// that it does not offer the same request again: the caller reads the
/// item again and submits a new request. Whether the request's own
/// operation is offered to be abandoned is `own`, which each caller
/// knows; it is asserted both ways.
fn assert_external_change(envelope: &Envelope<MutationDataDto>, what: &str, own: Own) {
    assert_eq!(
        (envelope.outcome, envelope.code, envelope.failure_class()),
        (
            Outcome::Blocked,
            ResultCode::ExternalChange,
            Some(FailureClass::Blocked)
        ),
        "{what}"
    );
    assert_eq!(envelope.effects, Effects::not_requested(), "{what}");
    let offered = match own {
        Own::Pending => crate::support::mutation::recovery_before_own_abandon(envelope),
        Own::Nothing => recovery_actions(envelope),
    };
    assert!(offered.is_empty(), "{what}: {offered:?}");
}

#[test]
fn a_foreign_commit_to_the_file_of_a_request_in_flight_is_an_external_change() {
    // Whether the first attempt died before it wrote or after, and
    // whether the foreign commit was made in the worktree, which changes
    // the file there too, or behind it, which leaves the worktree's file
    // as the first attempt left it. In the second case the domain would
    // find its file as expected, write, and commit over the foreign
    // change: only the evidence check stands in the way.
    for (point, _) in &INTERRUPTIONS[..3] {
        for behind in [false, true] {
            let what = format!("{point:?}, behind the worktree: {behind}");
            let mut world = failing_at(*point);
            let token = world.token(TICKET_A);
            let first = world.execute(REQUEST_1, world.save(TICKET_A, &token));
            let operation_id = first.operation_id.clone().unwrap();
            assert!(world.journal_row(&operation_id).in_flight(), "{what}");
            let path = crate::support::items::ticket_path(TICKET_A);
            let directory = world.worktree(TICKET_A);
            let foreign = if behind {
                World::commit_behind(&directory, &path, &foreign_source())
            } else {
                World::commit_in(&directory, &path, &foreign_source())
            };
            let left = world.worktree_source(TICKET_A);

            world.reopen();
            let retry = world.execute(REQUEST_1, world.save(TICKET_A, &token));
            assert_external_change(&retry, &what, Own::Pending);
            // Nothing is written and nothing is run.
            assert_eq!(world.branch_tip(TICKET_A), Some(foreign), "{what}");
            assert_eq!(world.worktree_source(TICKET_A), left, "{what}");
            // The operation is still in flight, so the record stays: this
            // is the journal's open case, and only abandoning the
            // operation clears it.
            assert!(world.journal_row(&operation_id).in_flight(), "{what}");
            let record = world.record(REQUEST_1).expect("the record stays");
            assert_eq!(
                (record.state, record.attempt),
                (RequestState::Accepted, 2),
                "{what}"
            );
            // The same answer again, and still nothing written.
            let again = world.execute(REQUEST_1, world.save(TICKET_A, &token));
            assert_external_change(&again, &what, Own::Pending);
            assert_eq!(world.branch_tip(TICKET_A), Some(foreign), "{what}");
            assert_eq!(world.worktree_source(TICKET_A), left, "{what}");
        }
    }
}

#[test]
fn a_foreign_commit_to_the_file_of_a_request_that_never_ran_frees_the_request() {
    // The request was accepted and its process died before the domain
    // call: no journal row exists.
    // `behind`: the foreign commit leaves the worktree as it is, so the
    // domain would find the file it expects and save over the commit.
    for (has_context, behind) in [(true, false), (true, true), (false, false)] {
        let what = format!("context {has_context}, behind the worktree: {behind}");
        let mut world = World::new();
        if has_context {
            let earlier = world.execute(REQUEST_2, earlier_save(&world, &world.token(TICKET_A)));
            assert_eq!(earlier.outcome, Outcome::Success, "{what}");
        }
        world.service =
            FailOnce::at(FailurePoint::BeforeRequestDomainCall).open_service(world.data.path());
        let token = world.token(TICKET_A);
        let died = world.execute(REQUEST_1, world.save(TICKET_A, &token));
        assert_eq!(died.code, ResultCode::InternalError, "{what}");
        let record = world.record(REQUEST_1).expect("the record stays");
        assert_eq!(record.state, RequestState::Accepted, "{what}");
        let operation_id = record.operations[0].operation_id.to_string();
        assert_eq!(world.journal_row(&operation_id), JournalRow::Absent);

        // Someone else commits other content to the ticket's file: in its
        // context when it has one, on primary when it has none.
        let path = crate::support::items::ticket_path(TICKET_A);
        let foreign = match (has_context, behind) {
            (true, false) => world.commit_in_context(TICKET_A, &path, &foreign_source()),
            (true, true) => {
                World::commit_behind(&world.worktree(TICKET_A), &path, &foreign_source())
            }
            (false, _) => world.commit_on_primary(&path, &foreign_source()),
        };

        world.reopen();
        let retry = world.execute(REQUEST_1, world.save(TICKET_A, &token));
        assert_external_change(&retry, &what, Own::Nothing);
        // Nothing is in flight, so nothing is left of the request.
        assert!(world.record(REQUEST_1).is_none(), "{what}");
        assert_eq!(world.pending_journal_rows(), 0, "{what}");
        assert_eq!(world.journal_row(&operation_id), JournalRow::Absent);
        if has_context {
            assert_eq!(world.branch_tip(TICKET_A), Some(foreign), "{what}");
        } else {
            assert_eq!(world.primary_head(), foreign, "{what}");
            assert_eq!(world.branch_commits(TICKET_A), 0, "{what}");
        }

        // The caller reads the item again and saves with a new request.
        if !has_context {
            crate::support::items::refresh_completely(&world.service, &world.root);
        }
        let fresh = world.execute(REQUEST_3, world.save(TICKET_A, &world.token(TICKET_A)));
        assert_eq!(
            (fresh.outcome, fresh.code),
            (Outcome::Success, ResultCode::Ok),
            "{what}"
        );
    }
}

#[test]
fn a_foreign_commit_over_the_commit_of_a_request_in_flight_reports_that_commit() {
    // The first attempt committed and stopped before its index hand-off:
    // its row is pending. Someone then commits other content on top.
    let mut world = failing_at(FailurePoint::BeforeIndexTransactionCommit);
    let token = world.token(TICKET_A);
    let first = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_eq!(first.code, ResultCode::DiscoveryPending);
    let own = first.effects.commit_oid.clone().expect("a commit");
    let foreign = world.commit_in_context(
        TICKET_A,
        &crate::support::items::ticket_path(TICKET_A),
        &foreign_source(),
    );

    world.reopen();
    let retry = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    // The request is not run again; what it did is still reported.
    assert_eq!(
        (retry.outcome, retry.code, retry.failure_class()),
        (
            Outcome::Partial,
            ResultCode::ExternalChange,
            Some(FailureClass::Incomplete)
        )
    );
    assert_eq!(retry.effects.write, WriteEffect::Written);
    assert_eq!(retry.effects.checkpoint, CheckpointEffect::Committed);
    assert_eq!(retry.effects.discovery, DiscoveryEffect::Pending);
    assert_eq!(retry.effects.commit_oid, Some(own));
    assert!(crate::support::mutation::recovery_before_own_abandon(&retry).is_empty());
    assert_eq!(world.branch_tip(TICKET_A), Some(foreign));
    assert_eq!(world.worktree_source(TICKET_A), foreign_source());
    let record = world.record(REQUEST_1).expect("the record stays");
    assert_eq!(record.state, RequestState::Accepted);
    assert!(
        world
            .journal_row(&first.operation_id.clone().unwrap())
            .in_flight()
    );
}

#[test]
fn identical_content_from_another_request_is_already_applied_and_not_this_request_s_commit() {
    for has_context in [false, true] {
        let what = format!("context {has_context}");
        let mut world = World::new();
        let mut commits = 0;
        if has_context {
            let earlier = world.execute(REQUEST_3, earlier_save(&world, &world.token(TICKET_A)));
            assert_eq!(earlier.outcome, Outcome::Success, "{what}");
            commits = 1;
        }
        // The first request is accepted and never reaches the domain.
        world.service =
            FailOnce::at(FailurePoint::BeforeRequestDomainCall).open_service(world.data.path());
        let token = world.token(TICKET_A);
        let died = world.execute(REQUEST_1, world.save(TICKET_A, &token));
        assert_eq!(died.code, ResultCode::InternalError, "{what}");
        assert_eq!(world.branch_commits(TICKET_A), commits, "{what}");

        // A second request saves the same content.
        world.reopen();
        let second = world.execute(REQUEST_2, world.save(TICKET_A, &token));
        assert_eq!(second.outcome, Outcome::Success, "{what}");
        let commit = second.effects.commit_oid.clone().expect("a commit");
        assert_eq!(world.branch_commits(TICKET_A), commits + 1, "{what}");

        // The first, retried, asks for the state that already exists. The
        // commit that holds it is in range and is not this request's.
        let retry = world.execute(REQUEST_1, world.save(TICKET_A, &token));
        assert_eq!(
            (retry.outcome, retry.code),
            (Outcome::Noop, ResultCode::AlreadyApplied),
            "{what}"
        );
        assert_eq!(retry.effects.write, WriteEffect::Unchanged, "{what}");
        assert_eq!(
            retry.effects.checkpoint,
            CheckpointEffect::Unchanged,
            "{what}"
        );
        assert_eq!(retry.effects.commit_oid, None, "{what}");
        assert_eq!(world.branch_commits(TICKET_A), commits + 1, "{what}");
        assert_eq!(
            world.branch_tip(TICKET_A).map(|tip| tip.to_string()),
            Some(commit),
            "{what}"
        );
        let record = world.record(REQUEST_1).expect("a record");
        assert_eq!(record.state, RequestState::Finished, "{what}");
        assert_eq!(record.result.unwrap().outcome, Outcome::Noop, "{what}");
        assert_eq!(world.pending_journal_rows(), 0, "{what}");
    }
}

#[test]
fn intended_content_that_is_not_committed_is_an_external_change_for_a_request_that_never_ran() {
    let mut world = World::new();
    let earlier = world.execute(REQUEST_2, earlier_save(&world, &world.token(TICKET_A)));
    assert_eq!(earlier.outcome, Outcome::Success);
    world.service =
        FailOnce::at(FailurePoint::BeforeRequestDomainCall).open_service(world.data.path());
    let token = world.token(TICKET_A);
    let died = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_eq!(died.code, ResultCode::InternalError);

    // Someone edits the file to exactly what the request intends and does
    // not commit it.
    let edited = world
        .worktree_source(TICKET_A)
        .replace("An earlier title", TITLE)
        .replace("An earlier body.\n", BODY);
    std::fs::write(
        world
            .worktree(TICKET_A)
            .join(crate::support::items::ticket_path(TICKET_A)),
        &edited,
    )
    .unwrap();

    world.reopen();
    let retry = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_external_change(&retry, "the retry", Own::Nothing);
    assert_eq!(world.branch_commits(TICKET_A), 1);
    assert_eq!(world.worktree_source(TICKET_A), edited);
    assert!(world.record(REQUEST_1).is_none());
    assert_eq!(world.pending_journal_rows(), 0);
}

#[test]
fn a_request_that_never_ran_does_not_take_another_request_s_identical_commit() {
    // The first request asks for what the file already holds, is
    // accepted, and never reaches the domain.
    let mut world = World::new();
    let earlier = world.execute(REQUEST_2, world.save(TICKET_A, &world.token(TICKET_A)));
    assert_eq!(earlier.outcome, Outcome::Success);
    world.service =
        FailOnce::at(FailurePoint::BeforeRequestDomainCall).open_service(world.data.path());
    let token = world.token(TICKET_A);
    let died = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_eq!(died.code, ResultCode::InternalError);

    // Other requests save something else and then the same content again:
    // a commit in range now leaves the file exactly as the first intends.
    world.reopen();
    let other = world.execute(REQUEST_3, earlier_save(&world, &world.token(TICKET_A)));
    assert_eq!(other.outcome, Outcome::Success);
    let again = world.execute(
        "01ARZ3NDEKTSV4RRFFQ69G5FX4",
        world.save(TICKET_A, &world.token(TICKET_A)),
    );
    assert_eq!(again.outcome, Outcome::Success);
    assert_eq!(world.branch_commits(TICKET_A), 3);
    // The file is byte for byte what it was when the first was accepted,
    // so its token is current again and the domain finds what it expects.
    assert_eq!(world.token(TICKET_A), token);

    let retry = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_eq!(
        (retry.outcome, retry.code),
        (Outcome::Noop, ResultCode::AlreadyApplied)
    );
    assert_eq!(retry.effects.checkpoint, CheckpointEffect::Unchanged);
    assert_eq!(retry.effects.commit_oid, None);
    assert_eq!(world.branch_commits(TICKET_A), 3);
    assert_eq!(
        world.record(REQUEST_1).map(|record| record.state),
        Some(RequestState::Finished)
    );
}

/// What someone else would commit for a created ticket with every field
/// the request sets and no short code.
fn created_without_slug(id: &str) -> String {
    format!(
        "---\nmanyhands_managed: true\nmanyhands_kind: ticket\nid: {id}\ntitle: {TITLE}\n\
         type: task\nstatus: open\n---\n{BODY}"
    )
}

#[test]
fn a_create_retried_after_the_initials_and_the_prefix_changed_keeps_its_short_code() {
    let mut world = failing_at(FailurePoint::AfterOwnedWriteBeforeLifecyclePersistence);
    let first = world.execute(REQUEST_1, world.create(TICKET_NEW));
    assert_eq!(first.outcome, Outcome::Partial);
    assert_eq!(first.effects.checkpoint, CheckpointEffect::Pending);
    let written = world.slug(TICKET_NEW).expect("a short code");
    assert_eq!(written, format!("mt-{}", short_code(TICKET_NEW, 5)));
    assert_eq!(world.branch_commits(TICKET_NEW), 0);

    // The prefix and the code length change, and the user's initials
    // become something no short code can be composed from.
    world.commit_configuration("ticket_slug_prefix = \"mh\"\nticket_slug_code_length = 7\n");
    world.set_local_config("manyhands.initials", "!!");
    world.reopen();
    let retry = world.execute(REQUEST_1, world.create(TICKET_NEW));
    assert_eq!(
        (retry.outcome, retry.code),
        (Outcome::Success, ResultCode::Ok)
    );
    assert_eq!(retry.effects.checkpoint, CheckpointEffect::Committed);
    assert_eq!(world.branch_commits(TICKET_NEW), 1);
    assert_eq!(
        retry.effects.commit_oid,
        world.branch_tip(TICKET_NEW).map(|tip| tip.to_string())
    );
    // The short code first written is the one committed and reported.
    assert_eq!(world.slug(TICKET_NEW), Some(written.clone()));
    assert_eq!(ticket_data(&retry).slug, Some(written));
    assert_eq!(
        world.record(REQUEST_1).map(|record| record.state),
        Some(RequestState::Finished)
    );
    assert_eq!(world.pending_journal_rows(), 0);

    // A create that has to compose one is refused for the initials.
    let refused = world.execute(REQUEST_3, world.create("01ARZ3NDEKTSV4RRFFQ69G5FCQ"));
    assert_eq!(refused.code, ResultCode::InitialsRequired);
}

#[test]
fn a_foreign_commit_of_a_created_ticket_without_a_short_code_is_not_the_request_s_own() {
    // The create stops before it writes: its context exists and its row
    // is pending.
    let mut world = failing_at(FailurePoint::BeforeItemWrite);
    let first = world.execute(REQUEST_1, world.create(TICKET_NEW));
    assert_eq!(first.outcome, Outcome::Error);
    assert!(world.worktree(TICKET_NEW).is_dir());

    // Someone commits the ticket with every other field equal.
    let path = crate::support::items::ticket_path(TICKET_NEW);
    let foreign = world.commit_in_context(TICKET_NEW, &path, &created_without_slug(TICKET_NEW));

    world.reopen();
    let retry = world.execute(REQUEST_1, world.create(TICKET_NEW));
    // A create's own commit holds a short code. This one is someone
    // else's: it is not reported, and the request is not run over it.
    assert_external_change(&retry, "the retry", Own::Pending);
    assert_eq!(retry.effects.commit_oid, None);
    assert_eq!(world.branch_tip(TICKET_NEW), Some(foreign));
    assert_eq!(world.slug(TICKET_NEW), None);
    let record = world.record(REQUEST_1).expect("the record stays");
    assert_eq!(record.state, RequestState::Accepted);
    assert!(
        world
            .journal_row(&first.operation_id.clone().unwrap())
            .in_flight()
    );
}

/// The journal update that follows a save's commit finds the cache guard
/// held by another process.
#[cfg(unix)]
#[test]
fn a_commit_whose_journal_step_was_refused_is_finished_by_a_retry() {
    use std::sync::{Arc, Mutex};

    use crate::support::{LeaseHolder, hold_lease_in_child, mutation::owned_path_hook_test_lock};
    use manyhands::repository::{LeaseKind, OwnedPathBoundary, RepositoryService};

    let _hook_guard = owned_path_hook_test_lock();
    let mut world = World::new();
    let earlier = world.execute(REQUEST_2, earlier_save(&world, &world.token(TICKET_A)));
    assert_eq!(earlier.outcome, Outcome::Success);

    // The file in the context already holds what the request intends,
    // uncommitted, and the caller has seen it: the save writes nothing,
    // so the first journal update after the lease is the one that
    // follows the commit.
    let path = crate::support::items::ticket_path(TICKET_A);
    let intended = world
        .worktree_source(TICKET_A)
        .replace("An earlier title", TITLE)
        .replace("An earlier body.\n", BODY);
    std::fs::write(world.worktree(TICKET_A).join(&path), &intended).unwrap();
    let token = world.token(TICKET_A);

    // Once the request is accepted and its domain call is about to start,
    // a hook is set on the save's first read of the file under its lease.
    // There, a child process takes the cache guard for reading: the
    // save's own reads of the index go on, its commit is made, and the
    // journal update after it cannot take the guard for writing.
    let holder: Arc<Mutex<Option<LeaseHolder>>> = Arc::default();
    {
        let holder = holder.clone();
        let root = world.root.clone();
        let data = world.data.path().to_owned();
        let worktree = world.worktree(TICKET_A);
        let relative = std::path::PathBuf::from(&path);
        world.service.set_request_hook_for_testing(move || {
            let hooks = RepositoryService::open_at(&data).unwrap();
            let held = holder.clone();
            hooks.set_owned_path_hook_for_root_for_testing(
                worktree,
                relative,
                OwnedPathBoundary::Read,
                move || {
                    *held.lock().unwrap() =
                        Some(hold_lease_in_child(&root, &data, LeaseKind::CacheRead));
                },
            );
        });
    }

    let first = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    let held = holder.lock().unwrap().take().expect("the guard was taken");
    assert_eq!(
        (first.outcome, first.code, first.failure_class()),
        (
            Outcome::Partial,
            ResultCode::Busy,
            Some(FailureClass::Incomplete)
        )
    );
    assert_eq!(world.branch_commits(TICKET_A), 2, "the save committed");
    let commit = world.branch_tip(TICKET_A).unwrap().to_string();
    assert_eq!(first.effects.write, WriteEffect::Written);
    assert_eq!(first.effects.checkpoint, CheckpointEffect::Committed);
    assert_eq!(first.effects.commit_oid, Some(commit.clone()));
    assert_eq!(
        crate::support::mutation::recovery_before_own_abandon(&first),
        ["request.retry"]
    );
    held.release();
    let operation_id = first.operation_id.clone().unwrap();
    assert!(world.journal_row(&operation_id).in_flight());
    let record = world.record(REQUEST_1).expect("the record stays");
    assert_eq!((record.state, record.attempt), (RequestState::Accepted, 1));

    // The retry calls the save again. It writes and commits nothing,
    // completes its row and its hand-off, and the record is finished
    // with the commit the first attempt made.
    world.reopen();
    let retry = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_finished_with_its_commit(&world, REQUEST_1, &retry, 2, "the retry");
    assert_eq!(retry.effects.commit_oid, Some(commit));

    // A different request then succeeds.
    let next = world.execute(REQUEST_3, earlier_save(&world, &world.token(TICKET_A)));
    assert_eq!(
        (next.outcome, next.code),
        (Outcome::Success, ResultCode::Ok)
    );
    assert_eq!(world.branch_commits(TICKET_A), 3);
}

#[test]
fn a_retry_after_lost_output_reports_the_commit_whatever_the_file_has_become() {
    let mut world = losing_output();
    let token = world.token(TICKET_A);
    let lost = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_output_lost(&world, REQUEST_1, &lost);
    let commit = world.branch_tip(TICKET_A).unwrap();

    // Someone edits the file afterwards and does not commit. The request
    // finished before that: its operation completed and its commit is
    // there. Calling the save again would only be refused for the edit.
    let file = world
        .worktree(TICKET_A)
        .join(crate::support::items::ticket_path(TICKET_A));
    std::fs::write(&file, foreign_source()).unwrap();

    world.reopen();
    let retry = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_eq!(
        (retry.outcome, retry.code),
        (Outcome::Success, ResultCode::Ok)
    );
    assert_eq!(retry.effects.checkpoint, CheckpointEffect::Committed);
    assert_eq!(retry.effects.commit_oid, Some(commit.to_string()));
    assert_eq!(world.branch_tip(TICKET_A), Some(commit));
    assert_eq!(world.worktree_source(TICKET_A), foreign_source());
    assert_eq!(
        world.record(REQUEST_1).map(|record| record.state),
        Some(RequestState::Finished)
    );
}

/// A save of `TICKET_A` in the repository at `root`, as `World::save`
/// makes it, for a caller that holds no `World`.
fn save_at(root: &std::path::Path, token: &str) -> Mutation {
    Mutation::TicketSave(TicketSaveInput {
        root: root.to_owned(),
        id: crate::support::items::item_id(TICKET_A),
        draft: World::draft(TITLE, BODY),
        deps: manyhands::repository::RelationshipWrite::Unchanged,
        parent: manyhands::repository::RelationshipWrite::Unchanged,
        observation: token.to_owned(),
        metadata: Default::default(),
        fields: Default::default(),
    })
}

/// While one call is inside the domain operation, a second call of the
/// same request finds the repository busy.
#[cfg(unix)]
#[test]
fn a_concurrent_duplicate_is_busy_and_a_third_call_finishes_the_record() {
    use std::sync::mpsc;

    use crate::support::mutation::{execute_with, owned_path_hook_test_lock};
    use manyhands::repository::{OwnedPathBoundary, RepositoryService};

    let _hook_guard = owned_path_hook_test_lock();
    let world = World::new();
    let token = world.token(TICKET_A);

    // The first call is held at its save's first read of the file, which
    // is made under the repository lease.
    let (entered, has_entered) = mpsc::channel::<()>();
    let (release, released) = mpsc::channel::<()>();
    let first_service = RepositoryService::open_at(world.data.path()).unwrap();
    first_service.set_owned_path_hook_for_root_for_testing(
        world.worktree(TICKET_A),
        crate::support::items::ticket_path(TICKET_A).into(),
        OwnedPathBoundary::Read,
        move || {
            entered.send(()).unwrap();
            released.recv().unwrap();
        },
    );
    let first = {
        let root = world.root.clone();
        let token = token.clone();
        std::thread::spawn(move || execute_with(&first_service, REQUEST_1, save_at(&root, &token)))
    };
    has_entered.recv().unwrap();
    let record = world.record(REQUEST_1).expect("accepted");
    assert_eq!((record.state, record.attempt), (RequestState::Accepted, 1));

    // The second call enters the record and cannot take the lease.
    let second = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_eq!(
        (second.outcome, second.code, second.failure_class()),
        (
            Outcome::Error,
            ResultCode::Busy,
            Some(FailureClass::Transient)
        )
    );
    assert_eq!(second.effects, Effects::not_requested());
    assert_eq!(recovery_actions(&second), ["request.retry"]);
    let record = world.record(REQUEST_1).expect("the record stays");
    assert_eq!((record.state, record.attempt), (RequestState::Accepted, 2));
    assert_eq!(world.branch_commits(TICKET_A), 0);

    // The first completes and returns its commit to its caller. Its
    // attempt is no longer the record's, so it does not settle it.
    release.send(()).unwrap();
    let first = first.join().unwrap();
    assert_eq!(
        (first.outcome, first.code),
        (Outcome::Success, ResultCode::Ok)
    );
    let commit = world.branch_tip(TICKET_A).unwrap().to_string();
    assert_eq!(first.effects.commit_oid, Some(commit.clone()));
    let record = world.record(REQUEST_1).expect("the record stays");
    assert_eq!((record.state, record.attempt), (RequestState::Accepted, 2));
    assert_eq!(record.result, None);

    // A third call finishes the record with that same commit.
    let third = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_finished_with_its_commit(&world, REQUEST_1, &third, 1, "the third call");
    assert_eq!(third.effects.commit_oid, Some(commit));
    assert_eq!(world.record(REQUEST_1).unwrap().attempt, 3);
}

/// A save of `TICKET_A` under `REQUEST_1`, on a service of its own, held
/// inside its operation once it has let the repository lease go: in its
/// index hand-off, while its row is `indexing` with the heartbeat of its
/// claim. Returns the call, the sender that lets it go on, and its
/// operation.
///
/// Its heartbeat does not beat again while it is held: each beat takes the
/// index's lock for a moment, and on a loaded machine that moment can
/// outlast the lock's timeout for the writer under test, which would make
/// what that writer is answered depend on the load. The row stays live by
/// the clock of a `waiting_service`, which reads its claim's heartbeat as
/// fresh. Once let go, the heartbeat beats as ever.
#[cfg(unix)]
fn first_writer_held_in_its_hand_off(
    world: &World,
    token: &str,
) -> (
    std::thread::JoinHandle<manyhands::results::Envelope<MutationDataDto>>,
    std::sync::mpsc::Sender<()>,
    String,
) {
    writer_held_in_its_hand_off(world, save_at(&world.root, token))
}

/// A refresh of the whole repository under `REQUEST_1`, held as
/// `first_writer_held_in_its_hand_off` holds a writer: between its
/// observation and its store, its row `indexing` with the heartbeat of its
/// claim. A running whole-repository refresh is in every call's way (Table
/// B), so every writer waits for it. Returns what that function returns.
#[cfg(unix)]
fn refresh_held_in_its_observation(
    world: &World,
) -> (
    std::thread::JoinHandle<manyhands::results::Envelope<MutationDataDto>>,
    std::sync::mpsc::Sender<()>,
    String,
) {
    writer_held_in_its_hand_off(
        world,
        Mutation::IndexRefresh(manyhands::repository::IndexRefreshInput {
            root: world.root.clone(),
        }),
    )
}

/// `first_writer_held_in_its_hand_off`, for the request `mutation`.
#[cfg(unix)]
fn writer_held_in_its_hand_off(
    world: &World,
    mutation: Mutation,
) -> (
    std::thread::JoinHandle<manyhands::results::Envelope<MutationDataDto>>,
    std::sync::mpsc::Sender<()>,
    String,
) {
    use std::sync::mpsc;

    let (entered, has_entered) = mpsc::channel::<()>();
    let (release, released) = mpsc::channel::<()>();
    let (beat, beats) = mpsc::channel::<()>();
    let service = manyhands::repository::RepositoryService::open_at(world.data.path()).unwrap();
    // Run by the heartbeat before its first beat: it waits for the hold to
    // end, which drops the sender.
    service.set_index_owner_heartbeat_hook_for_testing(move || {
        let _ = beats.recv();
    });
    service.set_observation_hook_for_testing(move || {
        entered.send(()).unwrap();
        // A test that failed while it was held drops the sender too.
        let _ = released.recv();
        drop(beat);
    });
    let call = std::thread::spawn(move || {
        crate::support::mutation::execute_with(&service, REQUEST_1, mutation)
    });
    has_entered.recv().unwrap();
    let operation = world.record(REQUEST_1).expect("accepted").operations[0]
        .operation_id
        .to_string();
    assert!(world.journal_row(&operation).in_flight());
    (call, release, operation)
}

/// A writer that cannot take the repository's lease in time while a live
/// peer's operation is unfinished waits for that peer, as it waits for the
/// peer's row in its way, and when the wait is over answers `busy` naming
/// it. Here the lease is held for the second writer's first look only;
/// its later looks find the peer's row, which is of the same ticket and so
/// in its way while the peer is in its hand-off (Table B).
#[cfg(unix)]
#[test]
fn a_second_writer_held_off_by_the_lease_waits_for_the_live_peer_and_names_it() {
    use manyhands::repository::{LeaseKind, RepositoryService};

    let mut world = World::new();
    let token = world.token(TICKET_A);
    let clock = crate::support::mutation::StepClock::new();
    world.service = crate::support::mutation::waiting_service(world.data.path(), &clock);
    let (first, release, held) = first_writer_held_in_its_hand_off(&world, &token);
    let lease = RepositoryService::hold_lease_for_testing(
        &world.root,
        world.data.path(),
        LeaseKind::Repository,
    )
    .unwrap();
    let lease = std::sync::Mutex::new(Some(lease));
    let lease = std::sync::Arc::new(lease);
    {
        let lease = lease.clone();
        clock.at_first_sleep(move || drop(lease.lock().unwrap().take()));
    }
    let rows = journal_rows(&world);

    // A save of the same ticket with its own content, which would write.
    let second = world.execute(REQUEST_2, earlier_save(&world, &token));
    assert_eq!(
        (second.outcome, second.code, second.failure_class()),
        (
            Outcome::Error,
            ResultCode::Busy,
            Some(FailureClass::Transient)
        ),
        "{second:?}"
    );
    assert!(lease.lock().unwrap().is_none(), "the lease was not let go");
    assert_eq!(
        recovery_actions(&second),
        ["request.retry", "operation.show"]
    );
    let blocker = blocker_of(&second);
    assert_eq!(blocker["operation_id"], held.as_str());
    assert_eq!(blocker["live"], true);
    assert_eq!(clock.slept(), 5);
    assert_eq!(journal_rows(&world), rows);
    assert!(world.record(REQUEST_2).is_none());

    release.send(()).unwrap();
    assert_eq!(first.join().unwrap().code, ResultCode::Ok);
}

/// A service of `world` that spends no real time on any wait: its clock
/// and its sleeps are `clock`'s, and the repository's lease and the index's
/// lock are tried once.
#[cfg(unix)]
fn without_real_waits(
    world: &World,
    clock: &std::sync::Arc<mutation::StepClock>,
) -> manyhands::repository::RepositoryService {
    mutation::waiting_service(world.data.path(), clock)
        .with_lease_wait_for_testing(std::time::Duration::ZERO)
        .with_index_lock_wait_for_testing(std::time::Duration::ZERO)
}

/// The `data` of an envelope.
#[cfg(unix)]
fn data_of(envelope: &Envelope<MutationDataDto>) -> serde_json::Value {
    serde_json::to_value(envelope).unwrap()["data"].clone()
}

/// A writer held off by the repository's lease, whose holder has no
/// operation row (a conflict read's snapshot lease is one), is answered
/// `busy` at once: nothing is waited for, since no row is at work. Neither
/// the lease nor its holder is recorded, so the answer names nobody and says
/// that the repository's lease was in the way, in `data.reason`. The same
/// request, sent again once the lease is free, completes.
#[cfg(unix)]
#[test]
fn a_writer_held_off_by_a_lease_with_no_row_is_answered_at_once_with_the_lease_reason() {
    use manyhands::repository::{LeaseKind, RepositoryService};

    let mut world = World::new();
    let token = world.token(TICKET_A);
    let clock = crate::support::mutation::StepClock::new();
    world.service = without_real_waits(&world, &clock);
    let lease = RepositoryService::hold_lease_for_testing(
        &world.root,
        world.data.path(),
        LeaseKind::Repository,
    )
    .unwrap();
    let rows = journal_rows(&world);

    let second = world.execute(REQUEST_2, earlier_save(&world, &token));
    assert_eq!(
        (second.outcome, second.code, second.failure_class()),
        (
            Outcome::Error,
            ResultCode::Busy,
            Some(FailureClass::Transient)
        ),
        "{second:?}"
    );
    // The request may be sent again; no operation is offered to show.
    assert_eq!(recovery_actions(&second), ["request.retry"]);
    // The reason is beside the ticket's own data, and no row is named.
    assert_eq!(data_of(&second)["reason"], "repository_lease");
    assert!(data_of(&second)["data"]["id"].is_string());
    assert!(data_of(&second).get("blocker").is_none());
    assert_eq!(clock.slept(), 0, "nothing was waited for");
    assert_eq!(journal_rows(&world), rows);
    assert!(world.record(REQUEST_2).is_none());
    crate::support::schema::check_published("busy_reason.schema.json", &data_of(&second)).unwrap();

    drop(lease);
    let retried = world.execute(REQUEST_2, earlier_save(&world, &token));
    assert_eq!(
        (retried.outcome, retried.code),
        (Outcome::Success, ResultCode::Ok)
    );
}

/// The index's lock in the way of a request's acceptance. Readers hold it
/// shared, and the acceptance needs it exclusive, so a writer meets it
/// held by any read of the data directory. It waits as a writer refused the
/// lease does: for a live operation, and then names it; with none at
/// work it is answered at once, saying it was the index's lock. The
/// lock's wait is the test's own (none), and the sleeps are the step
/// clock's: no real time passes.
#[cfg(unix)]
#[test]
fn a_request_held_off_by_the_index_lock_waits_for_a_live_peer_and_names_it() {
    use manyhands::repository::{LeaseKind, RepositoryService};

    let mut world = World::new();
    let token = world.token(TICKET_A);
    let clock = crate::support::mutation::StepClock::new();
    world.service = without_real_waits(&world, &clock);
    let (first, release, held) = first_writer_held_in_its_hand_off(&world, &token);
    let reader = RepositoryService::hold_lease_for_testing(
        &world.root,
        world.data.path(),
        LeaseKind::CacheRead,
    )
    .unwrap();
    let rows = journal_rows(&world);

    let second = world.execute(REQUEST_2, earlier_save(&world, &token));
    assert_eq!(
        (second.outcome, second.code, second.failure_class()),
        (
            Outcome::Error,
            ResultCode::Busy,
            Some(FailureClass::Transient)
        ),
        "{second:?}"
    );
    assert_eq!(
        recovery_actions(&second),
        ["request.retry", "operation.show"],
        "{second:?}"
    );
    let blocker = blocker_of(&second);
    assert_eq!(blocker["operation_id"], held.as_str());
    assert_eq!(blocker["live"], true);
    assert_eq!(clock.slept(), 5, "the whole budget, by the step clock");
    assert_eq!(journal_rows(&world), rows);
    // Not accepted: the index's lock was not taken.
    assert!(world.record(REQUEST_2).is_none());
    drop(reader);
    release.send(()).unwrap();
    assert_eq!(first.join().unwrap().code, ResultCode::Ok);
}

/// As above, with no operation at work: the answer is at once, without a
/// sleep, and its `data.reason` says the index's lock was in the way.
#[cfg(unix)]
#[test]
fn a_request_held_off_by_the_index_lock_with_no_live_peer_gives_the_index_lock_reason() {
    use manyhands::repository::{LeaseKind, RepositoryService};

    let mut world = World::new();
    let clock = crate::support::mutation::StepClock::new();
    world.service = without_real_waits(&world, &clock);
    let reader = RepositoryService::hold_lease_for_testing(
        &world.root,
        world.data.path(),
        LeaseKind::CacheRead,
    )
    .unwrap();

    let busy = world.execute(REQUEST_2, world.create(TICKET_NEW));
    assert_eq!(
        (busy.outcome, busy.code, busy.failure_class()),
        (
            Outcome::Error,
            ResultCode::Busy,
            Some(FailureClass::Transient)
        ),
        "{busy:?}"
    );
    assert_eq!(
        data_of(&busy),
        serde_json::json!({"reason": "index_lock", "data": null})
    );
    crate::support::schema::check_published("busy_reason.schema.json", &data_of(&busy)).unwrap();
    assert_eq!(recovery_actions(&busy), ["request.retry"]);
    assert_eq!(clock.slept(), 0);

    drop(reader);
    let created = world.execute(REQUEST_2, world.create(TICKET_NEW));
    assert_eq!(
        (created.outcome, created.code),
        (Outcome::Success, ResultCode::Ok)
    );
}

/// Re-entering an accepted request meets the index's lock the same way:
/// refused `busy`, saying the lock was in the way, with the request kept
/// accepted and its attempt not counted, so that the same request goes on
/// once the lock is free.
#[cfg(unix)]
#[test]
fn a_reentered_request_held_off_by_the_index_lock_stays_accepted_and_says_why() {
    use manyhands::repository::{LeaseKind, RepositoryService};

    let mut world = failing_at(FailurePoint::BeforeIndexTransactionCommit);
    let token = world.token(TICKET_A);
    let first = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_eq!(
        (first.outcome, first.code),
        (Outcome::Partial, ResultCode::DiscoveryPending)
    );
    world.reopen();
    let clock = crate::support::mutation::StepClock::new();
    world.service = without_real_waits(&world, &clock);
    let reader = RepositoryService::hold_lease_for_testing(
        &world.root,
        world.data.path(),
        LeaseKind::CacheRead,
    )
    .unwrap();

    let busy = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_eq!(busy.code, ResultCode::Busy, "{busy:?}");
    assert_eq!(
        data_of(&busy),
        serde_json::json!({"reason": "index_lock", "data": null})
    );
    assert_eq!(clock.slept(), 0);
    let record = world.record(REQUEST_1).unwrap();
    assert_eq!((record.state, record.attempt), (RequestState::Accepted, 1));

    drop(reader);
    let retry = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_finished_with_its_commit(&world, REQUEST_1, &retry, 1, "the retry");
}

/// How many rows the local journal holds, whatever their state.
#[cfg(unix)]
fn journal_rows(world: &World) -> i64 {
    crate::support::items::index(world.data.path())
        .query_row("SELECT COUNT(*) FROM operation_records", [], |row| {
            row.get(0)
        })
        .unwrap()
}

/// The blocker an envelope's data names.
fn blocker_of(envelope: &Envelope<MutationDataDto>) -> serde_json::Value {
    serde_json::to_value(envelope).unwrap()["data"]["blocker"].clone()
}

/// While one writer is inside its operation, a second with another request
/// on the same ticket waits for it, sleeping with nothing held, and when
/// the wait is over answers `busy`, naming the operation in its way and its
/// holder, with the same request to send again. It leaves no row, no
/// record and no commit. (The peer is in its index hand-off, which holds
/// writes on its own item only: Table B.)
#[cfg(unix)]
#[test]
fn a_second_writer_waits_for_a_live_peer_then_answers_busy_naming_it() {
    let mut world = World::new();
    let token = world.token(TICKET_A);
    let clock = crate::support::mutation::StepClock::new();
    world.service = crate::support::mutation::waiting_service(world.data.path(), &clock);
    let (first, release, held) = first_writer_held_in_its_hand_off(&world, &token);
    let rows = journal_rows(&world);
    let commits = world.branch_commits(TICKET_A);

    // A save of the same ticket with its own content, which would write.
    let second = world.execute(REQUEST_2, earlier_save(&world, &token));
    assert_eq!(
        (second.outcome, second.code, second.failure_class()),
        (
            Outcome::Error,
            ResultCode::Busy,
            Some(FailureClass::Transient)
        )
    );
    assert_eq!(second.effects, Effects::not_requested());
    // The whole answer is shown on a failure: once in a while, on a loaded
    // machine, this busy has named no blocker.
    assert_eq!(
        recovery_actions(&second),
        ["request.retry", "operation.show"],
        "{second:?}"
    );
    assert_eq!(
        second.recovery[1].operation_id.as_deref(),
        Some(held.as_str())
    );
    let blocker = blocker_of(&second);
    assert_eq!(blocker["operation_id"], held.as_str());
    assert_eq!(blocker["family"], "local");
    assert_eq!(blocker["action"], "save_ticket");
    assert_eq!(blocker["request_id"], REQUEST_1);
    assert_eq!(blocker["pid"], i64::from(std::process::id()));
    assert_eq!(blocker["host"], manyhands::repository::this_host());
    assert_eq!(blocker["live"], true);
    // It waited the whole budget, in steps of the poll, and no longer.
    assert_eq!(clock.slept(), 5);
    // Nothing of the second request is left.
    assert_eq!(journal_rows(&world), rows);
    assert!(world.record(REQUEST_2).is_none());
    assert_eq!(world.branch_commits(TICKET_A), commits);

    release.send(()).unwrap();
    let first = first.join().unwrap();
    assert_eq!(
        (first.outcome, first.code),
        (Outcome::Success, ResultCode::Ok)
    );
}

/// The busy request, sent again with the same request ID once the call in
/// its way has finished, completes. The holder is a running refresh of the
/// whole repository, which every writer waits for (Table B).
#[cfg(unix)]
#[test]
fn a_busy_request_completes_when_retried_after_the_holder_finishes() {
    let mut world = World::new();
    let clock = crate::support::mutation::StepClock::new();
    world.service = crate::support::mutation::waiting_service(world.data.path(), &clock);
    let (first, release, _held) = refresh_held_in_its_observation(&world);

    let busy = world.execute(REQUEST_2, world.create(TICKET_NEW));
    assert_eq!(busy.code, ResultCode::Busy);
    assert_eq!(recovery_actions(&busy), ["request.retry", "operation.show"]);

    release.send(()).unwrap();
    assert_eq!(first.join().unwrap().code, ResultCode::Ok);

    let retried = world.execute(REQUEST_2, world.create(TICKET_NEW));
    assert_eq!(
        (retried.outcome, retried.code),
        (Outcome::Success, ResultCode::Ok)
    );
    assert!(recovery_actions(&retried).is_empty());
    assert_eq!(
        world.record(REQUEST_2).map(|record| record.state),
        Some(RequestState::Finished)
    );
    assert_eq!(world.pending_journal_rows(), 0);
}

/// A call in the way that finishes while the second writer waits lets the
/// second go on: it sleeps once, with nothing held, the first finishes
/// meanwhile, and the second's next look finds the way clear. The first is
/// a running refresh of the whole repository, which every writer waits for
/// (Table B).
#[cfg(unix)]
#[test]
fn a_peer_that_finishes_inside_the_wait_lets_the_second_writer_complete() {
    use std::sync::mpsc;

    let mut world = World::new();
    let clock = crate::support::mutation::StepClock::new();
    world.service = crate::support::mutation::waiting_service(world.data.path(), &clock);
    let (first, release, _held) = refresh_held_in_its_observation(&world);
    let (finished, has_finished) = mpsc::channel();
    clock.at_first_sleep(move || {
        // Inside the second writer's sleep: it holds no lease and no
        // transaction, so the first can finish.
        release.send(()).unwrap();
        finished.send(first.join().unwrap()).unwrap();
    });

    let second = world.execute(REQUEST_2, world.create(TICKET_NEW));
    assert_eq!(
        (second.outcome, second.code),
        (Outcome::Success, ResultCode::Ok)
    );
    assert_eq!(clock.slept(), 1);
    let first = has_finished.recv().unwrap();
    assert_eq!(
        (first.outcome, first.code),
        (Outcome::Success, ResultCode::Ok)
    );
    assert_eq!(world.pending_journal_rows(), 0);
}

/// One writer's save of `TICKET_A` is left unfinished: it committed, its
/// index hand-off failed, and no call is at work under its row. A second
/// writer, with another request, creates another ticket. The row is of
/// another item, so it is not in the second writer's way: the second
/// completes at once, with no wait. The row owes only its hand-off, so a
/// refresh of the whole repository goes on past it too, and indexes the
/// unfinished ticket as it indexes any other, leaving the row open; the
/// first request, sent again, then finishes its hand-off.
#[test]
fn writers_on_two_tickets_both_complete_while_one_is_unfinished() {
    let mut world = failing_at(FailurePoint::BeforeIndexTransactionCommit);
    let token = world.token(TICKET_A);
    let first = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_eq!(first.code, ResultCode::DiscoveryPending, "{first:?}");
    let unfinished = first.operation_id.clone().expect("an operation");
    let commit = first.effects.commit_oid.clone().expect("a commit");
    assert_eq!(world.pending_journal_rows(), 1);

    let clock = crate::support::mutation::StepClock::new();
    world.service = crate::support::mutation::waiting_service(world.data.path(), &clock);
    let second = world.execute(REQUEST_2, world.create(TICKET_NEW));
    assert_eq!(
        (second.outcome, second.code),
        (Outcome::Success, ResultCode::Ok),
        "{second:?}"
    );
    assert!(second.recovery.is_empty(), "{second:?}");
    assert_eq!(clock.slept(), 0, "the second writer waited");
    assert_eq!(
        world.record(REQUEST_2).map(|record| record.state),
        Some(RequestState::Finished)
    );
    assert_eq!(world.branch_commits(TICKET_NEW), 1);
    // The first writer's row is still the one pending, and its request is
    // still accepted.
    assert_eq!(world.pending_journal_rows(), 1);
    assert!(world.journal_row(&unfinished).in_flight());
    assert_eq!(
        world.record(REQUEST_1).map(|record| record.state),
        Some(RequestState::Accepted)
    );

    // A refresh of the whole repository is not held by the row (Table B,
    // E-5): it indexes the unfinished ticket's commit, and neither takes
    // the row up nor changes it.
    let refresh = world.execute(
        REQUEST_3,
        Mutation::IndexRefresh(manyhands::repository::IndexRefreshInput {
            root: world.root.clone(),
        }),
    );
    assert_eq!(
        (refresh.code, refresh.effects.discovery),
        (ResultCode::Ok, DiscoveryEffect::Current),
        "{refresh:?}"
    );
    let indexed = world
        .service
        .show_item(&world.resolved(), &crate::support::items::item_id(TICKET_A))
        .unwrap();
    assert_eq!(indexed.title.as_deref(), Some(TITLE));
    assert_eq!(world.pending_journal_rows(), 1);
    assert!(world.journal_row(&unfinished).in_flight());

    // The first request, sent again, finishes with its commit.
    let retried = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_finished_with_its_commit(&world, REQUEST_1, &retried, 1, "the retry");
    assert_eq!(retried.effects.commit_oid, Some(commit));
    assert_eq!(world.pending_journal_rows(), 0);
    assert_eq!(world.branch_commits(TICKET_NEW), 1);
}

/// Two items' index steps side by side (the fast-writes design's "the hold,
/// beyond Table B", and P-3). A save of `TICKET_A` is held in its index
/// step, after it observed its context and before it takes the lease again
/// to store it: its row is `indexing`, its commit made, and it holds no
/// lease. A create of another ticket meanwhile runs whole, with no wait: it
/// takes the lease, commits, observes and stores its own context, and
/// completes, `discovery: current`. Let go, the save stores its context and
/// completes as well. Both rows are complete, and both tickets read current
/// from their own contexts.
#[cfg(unix)]
#[test]
fn a_write_of_another_ticket_completes_while_one_ticket_s_index_step_is_held() {
    let mut world = World::new();
    let token = world.token(TICKET_A);
    let clock = crate::support::mutation::StepClock::new();
    world.service = crate::support::mutation::waiting_service(world.data.path(), &clock);
    let (first, release, held) = first_writer_held_in_its_hand_off(&world, &token);

    let second = world.execute(REQUEST_2, world.create(TICKET_NEW));
    assert_eq!(
        (second.outcome, second.code, second.effects.discovery),
        (Outcome::Success, ResultCode::Ok, DiscoveryEffect::Current),
        "{second:?}"
    );
    assert!(second.effects.commit_oid.is_some(), "{second:?}");
    assert_eq!(clock.slept(), 0, "the second writer waited");
    assert_eq!(world.branch_commits(TICKET_NEW), 1);
    assert_eq!(
        world.record(REQUEST_2).map(|record| record.state),
        Some(RequestState::Finished)
    );
    // The held save is still in its index step.
    assert!(world.journal_row(&held).in_flight());
    assert_eq!(world.pending_journal_rows(), 1);

    release.send(()).unwrap();
    let first = first.join().unwrap();
    assert_eq!(
        (first.outcome, first.code, first.effects.discovery),
        (Outcome::Success, ResultCode::Ok, DiscoveryEffect::Current),
        "{first:?}"
    );
    assert_eq!(world.pending_journal_rows(), 0);
    for id in [TICKET_A, TICKET_NEW] {
        let shown = world
            .service
            .show_item(&world.resolved(), &crate::support::items::item_id(id))
            .unwrap();
        assert_eq!(shown.title.as_deref(), Some(TITLE), "{id}");
        assert_eq!(
            shown.index.state,
            manyhands::repository::IndexState::Current,
            "{id}"
        );
        assert!(
            shown.context.worktree.ends_with(id),
            "{id}: {:?}",
            shown.context
        );
    }
}

/// A save of `id`, as `World::save` makes it, that makes the ticket
/// depend on `on`.
fn depends(world: &World, id: &str, token: &str, on: &str) -> Mutation {
    Mutation::TicketSave(TicketSaveInput {
        deps: RelationshipWrite::Set(vec![on.to_owned()]),
        ..world.save_input(id, token)
    })
}

/// A save that sets relationships is checked for cycles and kinds against
/// the other tickets as the index holds them, and as each context whose
/// basis moved since it was indexed is on disk. One ticket, `TICKET_A`, is
/// saved to depend on another, `TICKET_NEW`, and a save making
/// `TICKET_NEW` depend on `TICKET_A` is then sent while A's save is
/// unfinished:
///
/// - A's save stopped mid-write, before its file was written: no cycle is
///   on disk to see, and the save is refused for the unfinished row, which
///   it names, and writes nothing.
/// - A's save, sent again, committed and its index hand-off failed, so its
///   row owes only that hand-off and the index does not hold the
///   dependency. A's worktree does: the save is checked against it, and is
///   rejected as the cycle it is, writing nothing.
///
/// Once the first request finishes its hand-off, the same save is still
/// rejected as that cycle.
#[test]
fn a_save_that_sets_relationships_is_refused_behind_another_item_s_unfinished_save() {
    let mut world = World::new();
    let made = world.execute(REQUEST_3, world.create(TICKET_NEW));
    assert_eq!(made.code, ResultCode::Ok, "{made:?}");
    let token = world.token(TICKET_A);
    let commits = world.branch_commits(TICKET_NEW);
    let other = world.token(TICKET_NEW);

    world.service = FailOnce::at(FailurePoint::BeforeItemWrite).open_service(world.data.path());
    let stopped = world.execute(REQUEST_1, depends(&world, TICKET_A, &token, TICKET_NEW));
    let unfinished = stopped.operation_id.clone().expect("an operation");
    assert!(world.journal_row(&unfinished).in_flight(), "{stopped:?}");
    world.reopen();
    let refused = world.execute(REQUEST_2, depends(&world, TICKET_NEW, &other, TICKET_A));
    assert_eq!(
        (refused.outcome, refused.code),
        (Outcome::Blocked, ResultCode::RecoveryRequired),
        "{refused:?}"
    );
    assert_eq!(blocker_of(&refused)["operation_id"], unfinished.as_str());
    assert_eq!(world.branch_commits(TICKET_NEW), commits);
    assert!(world.record(REQUEST_2).is_none());
    assert_eq!(world.pending_journal_rows(), 1);

    world.service =
        FailOnce::at(FailurePoint::BeforeIndexTransactionCommit).open_service(world.data.path());
    let first = world.execute(REQUEST_1, depends(&world, TICKET_A, &token, TICKET_NEW));
    assert_eq!(first.code, ResultCode::DiscoveryPending, "{first:?}");
    assert_eq!(first.operation_id.as_deref(), Some(unfinished.as_str()));
    world.reopen();
    let read_from_disk = world.execute(REQUEST_2, depends(&world, TICKET_NEW, &other, TICKET_A));
    assert_eq!(
        (read_from_disk.outcome, read_from_disk.code),
        (Outcome::Error, ResultCode::RelationshipCycle),
        "{read_from_disk:?}"
    );
    assert_eq!(world.branch_commits(TICKET_NEW), commits);
    assert!(world.record(REQUEST_2).is_none());
    assert_eq!(world.pending_journal_rows(), 1);

    let retried = world.execute(REQUEST_1, depends(&world, TICKET_A, &token, TICKET_NEW));
    assert_eq!(retried.code, ResultCode::Ok, "{retried:?}");
    let cycle = world.execute(REQUEST_2, depends(&world, TICKET_NEW, &other, TICKET_A));
    assert_eq!(cycle.code, ResultCode::RelationshipCycle, "{cycle:?}");
    assert_eq!(world.branch_commits(TICKET_NEW), commits);
}

/// A save that sets relationships never waits for a live peer, and never
/// writes on a stale check: the check reads from disk each context whose
/// basis moved since it was indexed, so a peer's change that is committed
/// and not yet indexed is part of it. Sent again once the peer finishes, the
/// same request is rejected from the index as well.
///
/// The peer saves `TICKET_A` to depend on `TICKET_NEW`, commits, and is held
/// in its index hand-off. The second save, making `TICKET_NEW` depend on
/// `TICKET_A`, reads A's worktree as the peer left it and is rejected as the
/// cycle it would close. Were it to sleep, the peer would finish inside that
/// sleep.
#[cfg(unix)]
#[test]
fn a_save_that_sets_relationships_never_waits_or_writes_behind_a_live_peer() {
    use std::sync::{Arc, Mutex};

    let mut world = World::new();
    let made = world.execute(REQUEST_3, world.create(TICKET_NEW));
    assert_eq!(made.code, ResultCode::Ok, "{made:?}");
    let clock = crate::support::mutation::StepClock::new();
    world.service = crate::support::mutation::waiting_service(world.data.path(), &clock);
    let token = world.token(TICKET_A);
    let (first, release, _held) =
        writer_held_in_its_hand_off(&world, depends(&world, TICKET_A, &token, TICKET_NEW));
    let peer = Arc::new(Mutex::new(Some((first, release))));
    let finished = Arc::new(Mutex::new(None));
    {
        let (peer, finished) = (peer.clone(), finished.clone());
        clock.at_first_sleep(move || {
            let (first, release) = peer.lock().unwrap().take().unwrap();
            release.send(()).unwrap();
            *finished.lock().unwrap() = Some(first.join().unwrap());
        });
    }

    // The peer's dependency is in A's worktree and not in the index: the
    // check reads it from disk, at once, and nothing is written.
    let commits = world.branch_commits(TICKET_NEW);
    let other = world.token(TICKET_NEW);
    let rejected = world.execute(REQUEST_2, depends(&world, TICKET_NEW, &other, TICKET_A));
    assert_eq!(
        (rejected.outcome, rejected.code),
        (Outcome::Error, ResultCode::RelationshipCycle),
        "{rejected:?}"
    );
    assert_eq!(clock.slept(), 0, "the save waited");
    assert_eq!(world.branch_commits(TICKET_NEW), commits);
    assert!(world.record(REQUEST_2).is_none());

    // The peer finishes; the same request, sent again, is checked against
    // an index that holds the peer's dependency.
    if let Some((first, release)) = peer.lock().unwrap().take() {
        release.send(()).unwrap();
        *finished.lock().unwrap() = Some(first.join().unwrap());
    }
    let first = finished.lock().unwrap().take().unwrap();
    assert_eq!(first.code, ResultCode::Ok, "{first:?}");
    let cycle = world.execute(REQUEST_2, depends(&world, TICKET_NEW, &other, TICKET_A));
    assert_eq!(cycle.code, ResultCode::RelationshipCycle, "{cycle:?}");
    assert_eq!(world.branch_commits(TICKET_NEW), commits);
}

/// A second call reads its evidence before the first commits and makes
/// its domain call after: the commit it finds was not there before, and
/// is the request's. `edited`: someone also edits the file between the
/// two, so the second call's save is refused.
fn second_call_after_the_first_commits(edited: bool) {
    use std::sync::mpsc;

    use crate::support::mutation::execute_with;
    use manyhands::repository::RepositoryService;

    let world = World::new();
    let token = world.token(TICKET_A);

    // The first call is accepted and held before its domain call: no
    // journal row and no commit exist yet.
    let (accepted, is_accepted) = mpsc::channel::<()>();
    let (go, gone) = mpsc::channel::<()>();
    let first_service = RepositoryService::open_at(world.data.path()).unwrap();
    first_service.set_request_hook_for_testing(move || {
        accepted.send(()).unwrap();
        gone.recv().unwrap();
    });
    let (done, is_done) = mpsc::channel();
    let first = {
        let root = world.root.clone();
        let token = token.clone();
        std::thread::spawn(move || {
            let envelope = execute_with(&first_service, REQUEST_1, save_at(&root, &token));
            done.send(()).unwrap();
            envelope
        })
    };
    is_accepted.recv().unwrap();
    let operation_id = world.record(REQUEST_1).unwrap().operations[0]
        .operation_id
        .to_string();
    assert_eq!(world.journal_row(&operation_id), JournalRow::Absent);

    // The second call has read the journal row and the evidence when its
    // hook runs. Only then does the first go on, to its end.
    let file = world
        .worktree(TICKET_A)
        .join(crate::support::items::ticket_path(TICKET_A));
    world.service.set_request_hook_for_testing(move || {
        go.send(()).unwrap();
        is_done.recv().unwrap();
        if edited {
            std::fs::write(&file, foreign_source()).unwrap();
        }
    });
    let second = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    let first = first.join().unwrap();
    assert_eq!(
        (first.outcome, first.code),
        (Outcome::Success, ResultCode::Ok)
    );
    let commit = world.branch_tip(TICKET_A).unwrap().to_string();
    assert_eq!(first.effects.commit_oid, Some(commit.clone()));

    // Not a no-op: the request committed, and the second call says so.
    assert_eq!(
        (second.outcome, second.code),
        (Outcome::Success, ResultCode::Ok),
        "edited: {edited}"
    );
    assert_eq!(second.effects.checkpoint, CheckpointEffect::Committed);
    assert_eq!(second.effects.commit_oid, Some(commit));
    assert_eq!(world.branch_commits(TICKET_A), 1);
    let record = world.record(REQUEST_1).expect("a record");
    assert_eq!((record.state, record.attempt), (RequestState::Finished, 2));
    assert_eq!(record.result.unwrap().effects, second.effects);
    assert_eq!(world.pending_journal_rows(), 0);
}

#[test]
fn a_second_call_that_read_its_evidence_before_the_first_committed_reports_that_commit() {
    second_call_after_the_first_commits(false);
}

#[test]
fn a_second_call_whose_save_is_refused_after_the_first_committed_reports_that_commit() {
    second_call_after_the_first_commits(true);
}

const SAME_REQUEST_ROOT: &str = "MANYHANDS_SAME_REQUEST_ROOT";
const SAME_REQUEST_DATA: &str = "MANYHANDS_SAME_REQUEST_DATA";
const SAME_REQUEST_TOKEN: &str = "MANYHANDS_SAME_REQUEST_TOKEN";
const SAME_REQUEST_GO: &str = "MANYHANDS_SAME_REQUEST_GO";
const SAME_REQUEST_OUT: &str = "MANYHANDS_SAME_REQUEST_OUT";

/// The process `two_processes_...` starts twice: it submits the request
/// when it is told to and writes the envelope it gets.
#[test]
fn same_request_child() {
    let Some(root) = std::env::var_os(SAME_REQUEST_ROOT) else {
        return;
    };
    let variable = |name: &str| std::path::PathBuf::from(std::env::var_os(name).unwrap());
    let service =
        manyhands::repository::RepositoryService::open_at(&variable(SAME_REQUEST_DATA)).unwrap();
    let token = std::env::var(SAME_REQUEST_TOKEN).unwrap();
    let out = variable(SAME_REQUEST_OUT);
    std::fs::write(out.with_extension("ready"), b"").unwrap();
    let go = variable(SAME_REQUEST_GO);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while !go.exists() {
        assert!(std::time::Instant::now() < deadline, "never told to go");
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    let envelope = crate::support::mutation::execute_with(
        &service,
        REQUEST_1,
        save_at(std::path::Path::new(&root), &token),
    );
    std::fs::write(&out, serde_json::to_vec(&envelope).unwrap()).unwrap();
}

#[test]
fn two_processes_submitting_the_same_new_request_make_one_commit() {
    first_call_reports_commit_while_duplicate_owns_index();
    let world = World::new();
    let token = world.token(TICKET_A);
    let scratch = tempfile::tempdir().unwrap();
    let go = scratch.path().join("go");
    let outs = [scratch.path().join("a.json"), scratch.path().join("b.json")];
    let mut children: Vec<std::process::Child> = outs
        .iter()
        .map(|out| {
            std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "reenter::same_request_child", "--nocapture"])
                .env(SAME_REQUEST_ROOT, &world.root)
                .env(SAME_REQUEST_DATA, world.data.path())
                .env(SAME_REQUEST_TOKEN, &token)
                .env(SAME_REQUEST_GO, &go)
                .env(SAME_REQUEST_OUT, out)
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect();
    for (child, out) in children.iter_mut().zip(&outs) {
        crate::support::wait_for_path(child, &out.with_extension("ready"));
    }
    std::fs::write(&go, b"").unwrap();
    for child in children {
        let output = child.wait_with_output().unwrap();
        assert!(
            output.status.success(),
            "a child failed:\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    // One set of effects.
    assert_eq!(world.branch_commits(TICKET_A), 1);
    let commit = world.branch_tip(TICKET_A).unwrap().to_string();
    assert_eq!(world.request_rows(), 1);
    // Each caller gets the request's result, or is told the repository
    // was busy; at least one of them made the commit and says so.
    let mut succeeded = 0;
    for out in &outs {
        let envelope: serde_json::Value =
            serde_json::from_slice(&std::fs::read(out).unwrap()).unwrap();
        let what = envelope.to_string();
        match envelope["code"].as_str().unwrap() {
            "ok" => {
                succeeded += 1;
                assert_eq!(envelope["outcome"], "success", "{what}");
                assert_eq!(envelope["effects"]["commit_oid"], commit, "{what}");
                assert_eq!(envelope["effects"]["checkpoint"], "committed", "{what}");
            }
            // Busy before anything was written: nothing to report.
            "busy" if envelope["outcome"] == "error" => {
                assert!(envelope["effects"]["commit_oid"].is_null(), "{what}");
            }
            // Busy part of the way through, while the other process held
            // the repository (both seen on Windows): what was done is
            // reported and the request is to be sent again. Busy after
            // the commit, at the index hand-off, reports the commit; busy
            // after the write, before the commit, reports the write alone
            // and the other process made the commit.
            "busy" => {
                assert_eq!(envelope["outcome"], "partial", "{what}");
                assert_eq!(envelope["effects"]["write"], "written", "{what}");
                if envelope["effects"]["checkpoint"] == "committed" {
                    succeeded += 1;
                    assert_eq!(envelope["effects"]["commit_oid"], commit, "{what}");
                } else {
                    assert_eq!(envelope["effects"]["checkpoint"], "pending", "{what}");
                    assert!(envelope["effects"]["commit_oid"].is_null(), "{what}");
                }
                assert_eq!(envelope["effects"]["discovery"], "pending", "{what}");
                assert_eq!(envelope["recovery"][0]["action"], "request.retry", "{what}");
            }
            // The other process had handed off and was indexing: its
            // row is left to it, and the commit is reported.
            "discovery_pending" => {
                succeeded += 1;
                assert_eq!(envelope["outcome"], "partial", "{what}");
                assert_eq!(envelope["effects"]["commit_oid"], commit, "{what}");
                assert_eq!(envelope["effects"]["checkpoint"], "committed", "{what}");
                assert_eq!(envelope["effects"]["discovery"], "pending", "{what}");
                // What is owed needs no input: the operation is resumed.
                // Or, when the other process completed the row between
                // this answer and its recovery being offered, there is
                // nothing left to resume, and the request is sent again.
                if envelope["recovery"][0]["action"] == "request.retry" {
                    assert!(envelope["recovery"][0]["operation_id"].is_null(), "{what}");
                } else {
                    assert_eq!(
                        envelope["recovery"][0]["action"], "operation.resume",
                        "{what}"
                    );
                    assert_eq!(
                        envelope["recovery"][0]["operation_id"], envelope["operation_id"],
                        "{what}"
                    );
                }
            }
            other => panic!("neither a result nor busy: {other}: {what}"),
        }
    }
    assert!(succeeded >= 1);

    // Whatever each was told, the request is answered with its commit
    // from here on, and nothing is left in flight.
    let after = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_eq!(
        (after.outcome, after.code),
        (Outcome::Success, ResultCode::Ok)
    );
    assert_eq!(after.effects.commit_oid, Some(commit));
    assert_eq!(world.branch_commits(TICKET_A), 1);
    assert_eq!(
        world.record(REQUEST_1).map(|record| record.state),
        Some(RequestState::Finished)
    );
    assert_eq!(world.pending_journal_rows(), 0);
}

// Force the interleaving seen on native ARM: the original accepted call has
// not entered the domain when its duplicate commits and owns index discovery.
fn first_call_reports_commit_while_duplicate_owns_index() {
    use crate::support::mutation::execute_with;
    use manyhands::repository::RepositoryService;
    use std::sync::mpsc;
    use std::time::Duration;

    let world = World::new();
    let token = world.token(TICKET_A);
    let (accepted_tx, accepted_rx) = mpsc::channel();
    let (first_go_tx, first_go_rx) = mpsc::channel();
    let first_service = RepositoryService::open_at(world.data.path()).unwrap();
    first_service.set_request_hook_for_testing(move || {
        accepted_tx.send(()).unwrap();
        first_go_rx.recv_timeout(Duration::from_secs(30)).unwrap();
    });
    let first = {
        let root = world.root.clone();
        let token = token.clone();
        std::thread::spawn(move || execute_with(&first_service, REQUEST_1, save_at(&root, &token)))
    };
    accepted_rx.recv_timeout(Duration::from_secs(30)).unwrap();
    let (index_tx, index_rx) = mpsc::channel();
    let (index_go_tx, index_go_rx) = mpsc::channel();
    let duplicate_service = RepositoryService::open_at(world.data.path()).unwrap();
    duplicate_service.set_observation_hook_for_testing(move || {
        index_tx.send(()).unwrap();
        index_go_rx.recv_timeout(Duration::from_secs(30)).unwrap();
    });
    let duplicate = {
        let root = world.root.clone();
        let token = token.clone();
        std::thread::spawn(move || {
            execute_with(&duplicate_service, REQUEST_1, save_at(&root, &token))
        })
    };
    index_rx.recv_timeout(Duration::from_secs(30)).unwrap();
    first_go_tx.send(()).unwrap();
    let first = first.join().unwrap();
    let commit = world.branch_tip(TICKET_A).unwrap().to_string();
    // Release and join even when the assertions below fail.
    index_go_tx.send(()).unwrap();
    let duplicate = duplicate.join().unwrap();
    assert_eq!(first.code, ResultCode::DiscoveryPending);
    assert_eq!(first.effects.commit_oid, Some(commit.clone()));
    assert_eq!(first.effects.checkpoint, CheckpointEffect::Committed);
    assert_eq!(recovery_actions(&first), ["operation.resume"]);
    assert_eq!(duplicate.effects.commit_oid, Some(commit.clone()));
    assert_eq!(world.branch_commits(TICKET_A), 1);
    let replay = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_eq!(replay.code, ResultCode::Ok);
    assert_eq!(replay.effects.commit_oid, Some(commit));
    assert_eq!(world.pending_journal_rows(), 0);
}

const KILLED_ROOT: &str = "MANYHANDS_KILLED_ROOT";
const KILLED_DATA: &str = "MANYHANDS_KILLED_DATA";
const KILLED_TOKEN: &str = "MANYHANDS_KILLED_TOKEN";
const KILLED_POINT: &str = "MANYHANDS_KILLED_POINT";

/// The process `a_retry_completes_a_save_whose_process_was_killed...`
/// starts: it submits the save and its process ends at the fault point,
/// inside the domain operation, with nothing after it run.
#[test]
fn killed_at_fault_point_child() {
    let Some(root) = std::env::var_os(KILLED_ROOT) else {
        return;
    };
    let name = std::env::var(KILLED_POINT).unwrap();
    let point = INTERRUPTIONS
        .into_iter()
        .map(|(point, _)| point)
        .chain([FailurePoint::BeforeRequestSettlement])
        .find(|point| format!("{point:?}") == name)
        .expect("a known fault point");
    let service = manyhands::repository::RepositoryService::open_at_with_exit_point_for_testing(
        std::path::Path::new(&std::env::var_os(KILLED_DATA).unwrap()),
        point,
    )
    .unwrap();
    let token = std::env::var(KILLED_TOKEN).unwrap();
    crate::support::mutation::execute_with(
        &service,
        REQUEST_1,
        save_at(std::path::Path::new(&root), &token),
    );
    // Not reached: the process ended at the fault point.
}

#[test]
fn a_retry_completes_a_save_whose_process_was_killed_at_each_fault_point() {
    for (point, written) in INTERRUPTIONS {
        let what = format!("{point:?}");
        let mut world = World::new();
        let token = world.token(TICKET_A);
        killed_at(&world, &token, point);

        // What a dead process leaves: the record accepted and never
        // settled, and the journal row pending, in every case.
        let record = world.record(REQUEST_1).expect("the record stays");
        assert_eq!(
            (record.state, record.attempt),
            (RequestState::Accepted, 1),
            "{what}"
        );
        let operation_id = record.operations[0].operation_id.to_string();
        assert!(
            matches!(world.journal_row(&operation_id), JournalRow::Pending(_)),
            "{what}"
        );
        assert_eq!(
            world.worktree_source(TICKET_A).contains(TITLE),
            written,
            "{what}"
        );
        let committed = point == FailurePoint::BeforeIndexTransactionCommit;
        assert_eq!(
            world.branch_commits(TICKET_A),
            usize::from(committed),
            "{what}"
        );

        // The retry, with the same body, completes.
        world.reopen();
        let mut retry = world.execute(REQUEST_1, world.save(TICKET_A, &token));
        if retry.code == ResultCode::DiscoveryPending {
            // The process died while it was indexing, and its heartbeat
            // is not yet old: nothing tells it from a call at work, so
            // its row is left to it and the commit is reported. Once the
            // heartbeat is old the same request takes the hand-off up.
            // It is made old here: a test does not wait.
            assert!(committed, "{what}");
            assert_eq!(retry.outcome, Outcome::Partial, "{what}");
            assert_eq!(
                retry.recovery[0].action.as_str(),
                "operation.resume",
                "{what}"
            );
            assert_eq!(retry.recovery[0].operation_id, retry.operation_id, "{what}");
            assert_eq!(
                retry.effects.commit_oid,
                world.branch_tip(TICKET_A).map(|tip| tip.to_string()),
                "{what}"
            );
            crate::support::items::index(world.data.path())
                .execute(
                    "UPDATE operation_records SET observed_at = 0 WHERE operation_ulid = ?1",
                    [&operation_id],
                )
                .unwrap();
            retry = world.execute(REQUEST_1, world.save(TICKET_A, &token));
        }
        assert_finished_with_its_commit(&world, REQUEST_1, &retry, 1, &what);
        assert_eq!(retry.operation_id, Some(operation_id), "{what}");
    }
}

/// Runs the save in a child process that ends at `point`.
fn killed_at(world: &World, token: &str, point: FailurePoint) {
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "reenter::killed_at_fault_point_child",
            "--nocapture",
        ])
        .env(KILLED_ROOT, &world.root)
        .env(KILLED_DATA, world.data.path())
        .env(KILLED_TOKEN, token)
        .env(KILLED_POINT, format!("{point:?}"))
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .unwrap();
    assert_eq!(
        status.code(),
        Some(manyhands::repository::FAILURE_POINT_EXIT_STATUS),
        "{point:?}: the child ended at the fault point"
    );
}

#[test]
fn a_retry_after_a_process_killed_before_it_settled_reports_its_commit() {
    let mut world = World::new();
    let token = world.token(TICKET_A);
    killed_at(&world, &token, FailurePoint::BeforeRequestSettlement);
    // The save ran to its end in the process that died.
    let record = world.record(REQUEST_1).expect("the record stays");
    assert_eq!((record.state, record.attempt), (RequestState::Accepted, 1));
    assert_eq!(world.pending_journal_rows(), 0);
    assert_eq!(world.branch_commits(TICKET_A), 1);
    let commit = world.branch_tip(TICKET_A).unwrap().to_string();

    world.reopen();
    let retry = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_finished_with_its_commit(&world, REQUEST_1, &retry, 1, "the retry");
    assert_eq!(retry.effects.commit_oid, Some(commit));
}

#[test]
fn a_retry_that_cannot_read_git_changes_nothing_and_claims_nothing() {
    let mut world = losing_output();
    let token = world.token(TICKET_A);
    let lost = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_output_lost(&world, REQUEST_1, &lost);
    let commit = world.branch_tip(TICKET_A).unwrap();

    // The file the request committed cannot be read from Git: its object
    // is there and is not an object.
    let repository = git2::Repository::open(&world.root).unwrap();
    let blob = repository
        .find_commit(commit)
        .unwrap()
        .tree()
        .unwrap()
        .get_path(std::path::Path::new(&crate::support::items::ticket_path(
            TICKET_A,
        )))
        .unwrap()
        .id()
        .to_string();
    let object = repository
        .path()
        .join("objects")
        .join(&blob[..2])
        .join(&blob[2..]);
    drop(repository);
    let intact = std::fs::read(&object).unwrap();
    let mut permissions = std::fs::metadata(&object).unwrap().permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    permissions.set_readonly(false);
    std::fs::set_permissions(&object, permissions).unwrap();
    std::fs::write(&object, b"not an object").unwrap();

    // Whether the request committed cannot be told. It is not called a
    // no-op, which would be stored and replayed for good; no commit is
    // reported; and the record is neither finished nor deleted.
    world.reopen();
    let retry = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_eq!(
        (retry.outcome, retry.code, retry.failure_class()),
        (
            Outcome::Error,
            ResultCode::InternalError,
            Some(FailureClass::Internal)
        )
    );
    assert_eq!(retry.effects, Effects::not_requested());
    assert_eq!(recovery_actions(&retry), ["request.retry"]);
    let record = world.record(REQUEST_1).expect("the record stays");
    assert_eq!((record.state, record.attempt), (RequestState::Accepted, 2));
    assert_eq!(record.result, None);
    assert_eq!(world.branch_tip(TICKET_A), Some(commit));

    // Once Git can be read again the same request is finished with its
    // commit.
    std::fs::write(&object, intact).unwrap();
    world.reopen();
    let again = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_finished_with_its_commit(&world, REQUEST_1, &again, 1, "the next retry");
    assert_eq!(again.effects.commit_oid, Some(commit.to_string()));
}

fn assert_no_op_without_a_commit(envelope: &Envelope<MutationDataDto>, what: &str) {
    assert_eq!(
        (envelope.outcome, envelope.code),
        (Outcome::Noop, ResultCode::AlreadyApplied),
        "{what}"
    );
    assert_eq!(envelope.effects.write, WriteEffect::Unchanged, "{what}");
    assert_eq!(
        envelope.effects.checkpoint,
        CheckpointEffect::Unchanged,
        "{what}"
    );
    assert_eq!(envelope.effects.commit_oid, None, "{what}");
}

#[test]
fn a_save_that_changed_nothing_does_not_take_a_later_commit_of_the_same_content() {
    // The first request asks for what the file already holds. It runs, as
    // a no-op, and its output is lost.
    let mut world = World::new();
    let earlier = world.execute(REQUEST_2, world.save(TICKET_A, &world.token(TICKET_A)));
    assert_eq!(earlier.outcome, Outcome::Success);
    world.service =
        FailOnce::at(FailurePoint::BeforeRequestSettlement).open_service(world.data.path());
    let token = world.token(TICKET_A);
    let lost = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_output_lost(&world, REQUEST_1, &lost);
    assert_eq!(world.branch_commits(TICKET_A), 1);

    // Other requests save something else and then the same content again.
    world.reopen();
    let other = world.execute(REQUEST_3, earlier_save(&world, &world.token(TICKET_A)));
    assert_eq!(other.outcome, Outcome::Success);
    let again = world.execute(
        "01ARZ3NDEKTSV4RRFFQ69G5FX4",
        world.save(TICKET_A, &world.token(TICKET_A)),
    );
    assert_eq!(again.outcome, Outcome::Success);
    let tip = world.branch_tip(TICKET_A);
    assert_eq!(world.branch_commits(TICKET_A), 3);

    // That commit left the file as the first request intends, and it was
    // not made from the state the first request was accepted against.
    let retry = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_no_op_without_a_commit(&retry, "the retry");
    assert_eq!(world.branch_tip(TICKET_A), tip);
    assert_eq!(world.branch_commits(TICKET_A), 3);
    let record = world.record(REQUEST_1).expect("a record");
    assert_eq!(record.state, RequestState::Finished);
    assert_eq!(record.result.unwrap().outcome, Outcome::Noop);
}

fn remove_identity(world: &World) {
    let mut local = git2::Repository::open(&world.root)
        .unwrap()
        .config()
        .unwrap()
        .open_level(git2::ConfigLevel::Local)
        .unwrap();
    local.remove("user.name").unwrap();
    local.remove("user.email").unwrap();
}

fn set_identity(world: &World) {
    world.set_local_config("user.name", "Manyhands Test");
    world.set_local_config("user.email", "manyhands-test@example.invalid");
}

/// A world in which the first request has stopped for want of an
/// identity and lost its output: the domain completed its row, having
/// written nothing, and the record is still `accepted`. Returns the
/// world, the request's token and its operation ID.
fn stopped_for_an_identity_and_lost() -> (World, String, String) {
    let world = losing_output();
    let token = world.token(TICKET_A);
    remove_identity(&world);
    let lost = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_output_lost(&world, REQUEST_1, &lost);
    assert_eq!(world.branch_commits(TICKET_A), 0);
    assert!(!world.worktree_source(TICKET_A).contains(TITLE));
    let operation_id = world.record(REQUEST_1).unwrap().operations[0]
        .operation_id
        .to_string();
    // The row never reached a checkpoint: the step the journal kept is
    // the context's.
    assert_eq!(
        world.journal_row(&operation_id),
        JournalRow::Final {
            kind: manyhands::repository::request_store::FinalKind::Completed,
            owes_work: false,
            checkpointed: false,
        }
    );
    let step: String = crate::support::items::index(world.data.path())
        .query_row(
            "SELECT completed_step FROM operation_records WHERE action = 'save_ticket'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(step, "worktree_observed");
    (world, token, operation_id)
}

#[test]
fn a_request_that_stopped_for_an_identity_does_not_take_another_request_s_commit() {
    if !mutation::in_a_process_without_an_identity(
        "reenter::a_request_that_stopped_for_an_identity_does_not_take_another_request_s_commit",
    ) {
        return;
    }
    let (mut world, token, _) = stopped_for_an_identity_and_lost();

    // An identity is set and another request saves the same content.
    set_identity(&world);
    world.reopen();
    let second = world.execute(REQUEST_2, world.save(TICKET_A, &world.token(TICKET_A)));
    assert_eq!(second.outcome, Outcome::Success);
    let tip = world.branch_tip(TICKET_A);
    assert_eq!(world.branch_commits(TICKET_A), 1);

    // The first request's record is of a request that did nothing and
    // was never answered. It is released, and the retry is a new request:
    // what it asks for is there, committed by someone else.
    let retry = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_no_op_without_a_commit(&retry, "the retry");
    assert_eq!(retry.operation_id, None, "no operation ran");
    assert_eq!(world.branch_tip(TICKET_A), tip);
    assert_eq!(world.branch_commits(TICKET_A), 1);
    assert!(world.record(REQUEST_1).is_none(), "the record is released");
    assert_eq!(world.pending_journal_rows(), 0);
}

#[test]
fn a_request_that_stopped_for_an_identity_runs_as_a_new_request_once_there_is_one() {
    if !mutation::in_a_process_without_an_identity(
        "reenter::a_request_that_stopped_for_an_identity_runs_as_a_new_request_once_there_is_one",
    ) {
        return;
    }
    let (mut world, token, stopped_operation) = stopped_for_an_identity_and_lost();
    set_identity(&world);
    world.reopen();

    // The retry runs the save the first attempt never ran, under a new
    // operation ID, commits once, and reports that commit.
    let retry = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_finished_with_its_commit(&world, REQUEST_1, &retry, 1, "the retry");
    assert_ne!(retry.operation_id, Some(stopped_operation.clone()));
    assert_eq!(world.record(REQUEST_1).unwrap().attempt, 1);
    // The stopped operation's row is final and is left as it was.
    assert_eq!(
        world.journal_row(&stopped_operation),
        JournalRow::Final {
            kind: manyhands::repository::request_store::FinalKind::Completed,
            owes_work: false,
            checkpointed: false,
        }
    );
}

#[test]
fn a_request_that_stopped_for_an_identity_takes_no_commit_however_often_it_is_retried() {
    if !mutation::in_a_process_without_an_identity(
        "reenter::a_request_that_stopped_for_an_identity_takes_no_commit_however_often_it_is_retried",
    ) {
        return;
    }
    let (mut world, token, _) = stopped_for_an_identity_and_lost();

    // An identity is set and another request saves the same content.
    set_identity(&world);
    world.reopen();
    let second = world.execute(REQUEST_2, world.save(TICKET_A, &world.token(TICKET_A)));
    assert_eq!(second.outcome, Outcome::Success);
    let tip = world.branch_tip(TICKET_A);

    // The first request is retried. Its record is released and it is
    // answered as a new request, before it is accepted: no domain call is
    // made and no record is left. Calling the save on the stopped
    // operation's row instead would find nothing to change, record a
    // checkpoint on that row and complete it: the row would then say the
    // request may have committed, and the next retry could take the
    // other request's commit.
    let retry = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_no_op_without_a_commit(&retry, "the retry");
    assert_eq!(retry.operation_id, None, "no operation ran");
    assert!(world.record(REQUEST_1).is_none());

    // A third call is answered the same way, and never with the other
    // request's commit.
    world.reopen();
    let third = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_no_op_without_a_commit(&third, "the third call");
    assert_eq!(world.branch_tip(TICKET_A), tip);
    assert_eq!(world.branch_commits(TICKET_A), 1);
    assert!(world.record(REQUEST_1).is_none());
    assert_eq!(world.pending_journal_rows(), 0);
}

#[test]
fn a_retry_completes_after_the_branch_was_rewritten_under_a_request_in_flight() {
    // A save of a ticket with a context is killed after its write: its
    // row is pending and its file is written and not committed.
    let mut world = World::new();
    let earlier = world.execute(REQUEST_2, earlier_save(&world, &world.token(TICKET_A)));
    assert_eq!(earlier.outcome, Outcome::Success);
    world.service =
        FailOnce::at(FailurePoint::BeforeCheckpointCommit).open_service(world.data.path());
    let token = world.token(TICKET_A);
    let first = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_eq!(first.outcome, Outcome::Partial);
    assert!(world.worktree_source(TICKET_A).contains(TITLE));

    // Someone amends the branch's tip. The recorded commit is no longer
    // an ancestor of the branch, so the evidence is looked for in all of
    // it, where the newest change to the file is the earlier save: not
    // what this request intends, and not a change from elsewhere either.
    let recorded = world.record(REQUEST_1).unwrap().base_oid.unwrap();
    let amended = world.amend_branch_tip(TICKET_A);
    assert_ne!(amended, recorded);
    assert_eq!(world.branch_commits(TICKET_A), 1);

    world.reopen();
    let retry = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_eq!(
        (retry.outcome, retry.code),
        (Outcome::Success, ResultCode::Ok)
    );
    assert_eq!(retry.effects.checkpoint, CheckpointEffect::Committed);
    // One commit of the request's, on top of the amended one, and it is
    // the one reported: it was not there before the call.
    assert_eq!(world.branch_commits(TICKET_A), 2);
    let tip = world.branch_tip(TICKET_A).unwrap();
    assert_eq!(retry.effects.commit_oid, Some(tip.to_string()));
    assert_eq!(
        git2::Repository::open(&world.root)
            .unwrap()
            .find_commit(tip)
            .unwrap()
            .parent_id(0)
            .unwrap(),
        amended
    );
    assert_eq!(
        world.record(REQUEST_1).map(|record| record.state),
        Some(RequestState::Finished)
    );
    assert_eq!(world.pending_journal_rows(), 0);
}

#[test]
fn an_older_commit_of_the_same_content_is_not_reported_after_the_branch_was_reset() {
    // The branch's history holds the intended content, then something
    // else, which is what the request is accepted against.
    let mut world = World::new();
    let old = world.execute(REQUEST_2, world.save(TICKET_A, &world.token(TICKET_A)));
    assert_eq!(old.outcome, Outcome::Success);
    let old_commit = world.branch_tip(TICKET_A).unwrap();
    let between = world.execute(REQUEST_3, earlier_save(&world, &world.token(TICKET_A)));
    assert_eq!(between.outcome, Outcome::Success);

    // The request saves the intended content again, commits, and its
    // output is lost.
    world.service =
        FailOnce::at(FailurePoint::BeforeRequestSettlement).open_service(world.data.path());
    let token = world.token(TICKET_A);
    let lost = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_output_lost(&world, REQUEST_1, &lost);
    let own = world.branch_tip(TICKET_A).unwrap();
    assert_eq!(world.branch_commits(TICKET_A), 3);

    // The branch is reset behind the commit the request was accepted at:
    // the request's own commit is gone from it, and the range is all of
    // the branch, where an old commit holds the same content.
    world.reset_context(TICKET_A, old_commit);
    assert_eq!(world.branch_commits(TICKET_A), 1);

    world.reopen();
    let retry = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    // The old commit is not the request's and is not reported. Nor is
    // the request's own, which the branch no longer holds. What it asked
    // for is what the branch holds, committed: a no-op.
    assert_no_op_without_a_commit(&retry, "the retry");
    assert_ne!(retry.effects.commit_oid, Some(old_commit.to_string()));
    assert_ne!(retry.effects.commit_oid, Some(own.to_string()));
    assert_eq!(world.branch_tip(TICKET_A), Some(old_commit));
    assert_eq!(world.branch_commits(TICKET_A), 1);
    assert_eq!(
        world.record(REQUEST_1).map(|record| record.state),
        Some(RequestState::Finished)
    );
}

/// Starts the save on another thread, with a service of its own, and
/// holds it after the request is accepted and before its domain call.
/// Returns the thread and what lets it go on.
fn first_call_held_before_the_domain(
    world: &World,
    token: &str,
) -> (
    std::thread::JoinHandle<Envelope<MutationDataDto>>,
    std::sync::mpsc::Sender<()>,
) {
    use std::sync::mpsc;

    let (accepted, is_accepted) = mpsc::channel::<()>();
    let (go, gone) = mpsc::channel::<()>();
    let service = manyhands::repository::RepositoryService::open_at(world.data.path()).unwrap();
    service.set_request_hook_for_testing(move || {
        accepted.send(()).unwrap();
        gone.recv().unwrap();
    });
    let root = world.root.clone();
    let token = token.to_owned();
    let thread = std::thread::spawn(move || {
        crate::support::mutation::execute_with(&service, REQUEST_1, save_at(&root, &token))
    });
    is_accepted.recv().unwrap();
    (thread, go)
}

/// The known limit of settling from the journal row alone: a call that
/// re-enters while the first call has not yet begun its row finds nothing
/// in flight. The backstop is the already-applied rule.
#[test]
fn a_record_deleted_under_a_first_call_that_had_not_begun_is_answered_as_already_applied() {
    use crate::support::hold_lease_in_child;
    use manyhands::repository::LeaseKind;

    let world = World::new();
    let token = world.token(TICKET_A);
    let (first, go) = first_call_held_before_the_domain(&world, &token);

    // An unrelated operation holds the repository lease. The second call
    // of the request reads no journal row, cannot take the lease, and
    // still finds no row: nothing is in flight, so the record is deleted.
    let lease = hold_lease_in_child(&world.root, world.data.path(), LeaseKind::Repository);
    let second = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_eq!(
        (second.outcome, second.code),
        (Outcome::Error, ResultCode::Busy)
    );
    assert_eq!(second.effects, Effects::not_requested());
    assert!(world.record(REQUEST_1).is_none(), "the record is deleted");
    lease.release();

    // The first call then runs. Its caller gets its commit; there is no
    // record left for it to settle.
    go.send(()).unwrap();
    let first = first.join().unwrap();
    assert_eq!(
        (first.outcome, first.code),
        (Outcome::Success, ResultCode::Ok)
    );
    let commit = world.branch_tip(TICKET_A).unwrap();
    assert_eq!(first.effects.commit_oid, Some(commit.to_string()));
    assert_eq!(world.branch_commits(TICKET_A), 1);
    assert!(world.record(REQUEST_1).is_none());
    assert_eq!(world.pending_journal_rows(), 0);

    // A later retry is a request no record holds. What it asks for is
    // there and committed: nothing is written and no commit is claimed.
    let source = world.worktree_source(TICKET_A);
    let later = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_no_op_without_a_commit(&later, "the later retry");
    assert_eq!(world.branch_tip(TICKET_A), Some(commit));
    assert_eq!(world.branch_commits(TICKET_A), 1);
    assert_eq!(world.worktree_source(TICKET_A), source);
    assert_eq!(world.pending_journal_rows(), 0);
}

#[test]
fn a_second_call_that_runs_before_the_first_reaches_the_domain_commits_and_finishes() {
    let world = World::new();
    let token = world.token(TICKET_A);
    let (first, go) = first_call_held_before_the_domain(&world, &token);

    // The second call enters the record, finds nothing begun, and does
    // the work itself.
    let second = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_finished_with_its_commit(&world, REQUEST_1, &second, 1, "the second call");
    assert_eq!(world.record(REQUEST_1).unwrap().attempt, 2);
    let commit = second.effects.commit_oid.clone();

    // The first call's save then finds everything done under its
    // operation ID. It made no commit and says so; the record is the
    // second call's and is not changed.
    go.send(()).unwrap();
    let first = first.join().unwrap();
    assert_no_op_without_a_commit(&first, "the first call");
    assert_eq!(first.operation_id, second.operation_id);
    assert_eq!(world.branch_commits(TICKET_A), 1);
    let record = world.record(REQUEST_1).expect("a record");
    assert_eq!((record.state, record.attempt), (RequestState::Finished, 2));
    assert_eq!(record.result.unwrap().effects.commit_oid, commit);
    assert_eq!(world.pending_journal_rows(), 0);
}

#[test]
fn a_third_call_finishes_what_a_killed_second_call_committed() {
    // The first call writes and stops.
    let mut world = failing_at(FailurePoint::AfterOwnedWriteBeforeLifecyclePersistence);
    let token = world.token(TICKET_A);
    let first = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_eq!(first.outcome, Outcome::Partial);
    assert_eq!(world.branch_commits(TICKET_A), 0);

    // The second re-enters, commits, and its process is killed before it
    // settles the record.
    killed_at(&world, &token, FailurePoint::BeforeRequestSettlement);
    assert_eq!(world.branch_commits(TICKET_A), 1);
    let commit = world.branch_tip(TICKET_A).unwrap().to_string();
    let record = world.record(REQUEST_1).expect("the record stays");
    assert_eq!((record.state, record.attempt), (RequestState::Accepted, 2));
    assert_eq!(world.pending_journal_rows(), 0);

    world.reopen();
    let third = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_finished_with_its_commit(&world, REQUEST_1, &third, 1, "the third call");
    assert_eq!(third.effects.commit_oid, Some(commit));
    assert_eq!(world.record(REQUEST_1).unwrap().attempt, 3);
}

#[test]
fn a_hand_off_that_keeps_failing_keeps_the_commit_and_the_record() {
    let mut world = failing_at(FailurePoint::BeforeIndexTransactionCommit);
    let token = world.token(TICKET_A);
    let first = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_eq!(first.code, ResultCode::DiscoveryPending);
    let commit = first.effects.commit_oid.clone().expect("a commit");

    // The hand-off fails twice more.
    for attempt in [2, 3] {
        world.service = FailOnce::at(FailurePoint::BeforeIndexTransactionCommit)
            .open_service(world.data.path());
        let retry = world.execute(REQUEST_1, world.save(TICKET_A, &token));
        assert_eq!(
            (retry.outcome, retry.code, retry.failure_class()),
            (
                Outcome::Partial,
                ResultCode::DiscoveryPending,
                Some(FailureClass::Incomplete)
            ),
            "attempt {attempt}"
        );
        assert_eq!(retry.effects.checkpoint, CheckpointEffect::Committed);
        assert_eq!(retry.effects.discovery, DiscoveryEffect::Pending);
        assert_eq!(retry.effects.commit_oid, Some(commit.clone()));
        assert_eq!(
            crate::support::mutation::recovery_before_own_abandon(&retry),
            ["operation.resume"]
        );
        assert_eq!(world.branch_commits(TICKET_A), 1, "attempt {attempt}");
        let record = world.record(REQUEST_1).expect("the record stays");
        assert_eq!(
            (record.state, record.attempt),
            (RequestState::Accepted, attempt)
        );
    }

    world.reopen();
    let last = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_finished_with_its_commit(&world, REQUEST_1, &last, 1, "the last retry");
    assert_eq!(last.effects.commit_oid, Some(commit));
}

#[test]
fn a_rejected_attempt_that_died_before_its_record_was_deleted_leaves_nothing_on_the_retry() {
    let mut world = World::new();
    let earlier = world.execute(REQUEST_2, earlier_save(&world, &world.token(TICKET_A)));
    assert_eq!(earlier.outcome, Outcome::Success);
    let token = world.token(TICKET_A);

    // Between the boundary's check and the domain's, someone edits the
    // file. The domain rejects the save and closes its row; the process
    // dies before the record is deleted.
    world.service =
        FailOnce::at(FailurePoint::BeforeRequestSettlement).open_service(world.data.path());
    let file = world
        .worktree(TICKET_A)
        .join(crate::support::items::ticket_path(TICKET_A));
    world
        .service
        .set_request_hook_for_testing(move || std::fs::write(&file, foreign_source()).unwrap());
    let died = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_eq!(died.code, ResultCode::InternalError);
    let record = world.record(REQUEST_1).expect("the record stays");
    assert_eq!(record.state, RequestState::Accepted);
    let operation_id = record.operations[0].operation_id.to_string();
    assert_eq!(world.journal_row(&operation_id), JournalRow::Absent);
    assert_eq!(world.pending_journal_rows(), 0);

    // The same input again: rejected again, and this time nothing is left.
    world.reopen();
    let retry = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_external_change(&retry, "the retry", Own::Nothing);
    assert!(world.record(REQUEST_1).is_none());
    assert_eq!(world.request_rows(), 1, "only the earlier request's");
    assert_eq!(world.pending_journal_rows(), 0);
    assert_eq!(world.journal_row(&operation_id), JournalRow::Absent);
    assert_eq!(world.branch_commits(TICKET_A), 1);
    assert_eq!(world.worktree_source(TICKET_A), foreign_source());

    // The request ID is free: with a fresh read it runs.
    let fresh = world.execute(REQUEST_1, world.save(TICKET_A, &world.token(TICKET_A)));
    assert_eq!(
        (fresh.outcome, fresh.code),
        (Outcome::Success, ResultCode::Ok)
    );
}

#[test]
fn a_re_entry_that_cannot_set_up_its_call_keeps_the_record_of_a_request_that_committed() {
    let mut world = losing_output();
    let token = world.token(TICKET_A);
    let lost = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_output_lost(&world, REQUEST_1, &lost);
    let commit = world.branch_tip(TICKET_A).unwrap();

    // The repository cannot be resolved for a while: its Git directory is
    // away. The index, with the record and the journal, is where it was.
    let git = world.root.join(".git");
    let away = world.root.join(".git-away");
    std::fs::rename(&git, &away).unwrap();
    world.reopen();
    let retry = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    std::fs::rename(&away, &git).unwrap();
    assert_ne!(retry.outcome, Outcome::Success);
    assert_ne!(retry.outcome, Outcome::Noop);
    assert_eq!(retry.code, ResultCode::NotRepository);
    assert_eq!(retry.effects, Effects::not_requested());
    // The request committed and its operation is complete: nothing is in
    // flight, and the record stays all the same, because this call
    // learned nothing of what the request did.
    let record = world.record(REQUEST_1).expect("the record stays");
    assert_eq!((record.state, record.attempt), (RequestState::Accepted, 2));
    assert_eq!(record.result, None);

    // The next retry finishes it with its commit.
    world.reopen();
    let again = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_finished_with_its_commit(&world, REQUEST_1, &again, 1, "the next retry");
    assert_eq!(again.effects.commit_oid, Some(commit.to_string()));
    assert_eq!(world.record(REQUEST_1).unwrap().attempt, 3);
}

#[test]
fn a_retry_during_which_git_becomes_unreadable_claims_nothing() {
    // The first attempt committed and stopped before its hand-off.
    let mut world = failing_at(FailurePoint::BeforeIndexTransactionCommit);
    let token = world.token(TICKET_A);
    let first = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_eq!(first.code, ResultCode::DiscoveryPending);
    let commit = world.branch_tip(TICKET_A).unwrap();

    // The file as it was committed when the request was accepted: the
    // evidence reads it to tell the request's own commit, and the save,
    // which finds its file written and committed, never opens it.
    let repository = git2::Repository::open(&world.root).unwrap();
    let blob = repository
        .find_commit(world.primary_head())
        .unwrap()
        .tree()
        .unwrap()
        .get_path(std::path::Path::new(&crate::support::items::ticket_path(
            TICKET_A,
        )))
        .unwrap()
        .id()
        .to_string();
    let object = repository
        .path()
        .join("objects")
        .join(&blob[..2])
        .join(&blob[2..]);
    drop(repository);
    let intact = std::fs::read(&object).unwrap();
    let mut permissions = std::fs::metadata(&object).unwrap().permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    permissions.set_readonly(false);
    std::fs::set_permissions(&object, permissions).unwrap();

    // The retry reads its journal row and its evidence, which are fine.
    // Then, before its domain call, the committed file's object stops
    // being one: the evidence cannot be read after the call.
    world.reopen();
    {
        let object = object.clone();
        world.service.set_request_hook_for_testing(move || {
            std::fs::write(&object, b"not an object").unwrap()
        });
    }
    let retry = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_eq!(
        (retry.outcome, retry.code),
        (Outcome::Error, ResultCode::InternalError)
    );
    assert_eq!(retry.effects, Effects::not_requested());
    assert_eq!(recovery_actions(&retry), ["request.retry"]);
    // The save itself ran to its end: its row and its hand-off are
    // complete. Only what the request committed could not be read.
    assert!(
        !world
            .journal_row(&first.operation_id.clone().unwrap())
            .in_flight()
    );
    assert_eq!(world.pending_journal_rows(), 0);
    let record = world.record(REQUEST_1).expect("the record stays");
    assert_eq!((record.state, record.attempt), (RequestState::Accepted, 2));
    assert_eq!(record.result, None);
    assert_eq!(world.branch_tip(TICKET_A), Some(commit));

    std::fs::write(&object, intact).unwrap();
    world.reopen();
    let again = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_finished_with_its_commit(&world, REQUEST_1, &again, 1, "the next retry");
    assert_eq!(again.effects.commit_oid, Some(commit.to_string()));
}

/// Pins what a retry returns once the branch the request committed to is
/// gone, and its commit with it. Neither case is a no-op: nothing holds
/// what the request asked for, committed.
#[test]
fn a_retry_after_lost_output_and_the_deletion_of_the_context_branch() {
    // `false`: only the branch is deleted, and the worktree is left with
    // its head pointing at nothing. `true`: the whole editing context is
    // removed, worktree and branch.
    for whole in [false, true] {
        let what = format!("the whole context removed: {whole}");
        let mut world = losing_output();
        let token = world.token(TICKET_A);
        let lost = world.execute(REQUEST_1, world.save(TICKET_A, &token));
        assert_output_lost(&world, REQUEST_1, &lost);
        assert!(world.branch_tip(TICKET_A).is_some(), "{what}");

        let repository = git2::Repository::open(&world.root).unwrap();
        if whole {
            std::fs::remove_dir_all(world.worktree(TICKET_A)).unwrap();
            for name in repository.worktrees().unwrap().iter().flatten() {
                repository
                    .find_worktree(name)
                    .unwrap()
                    .prune(Some(
                        git2::WorktreePruneOptions::new()
                            .working_tree(true)
                            .valid(true),
                    ))
                    .unwrap();
            }
        }
        repository
            .find_reference(&format!("refs/heads/{}", World::branch(TICKET_A)))
            .unwrap()
            .delete()
            .unwrap();
        drop(repository);

        world.reopen();
        let retry = world.execute(REQUEST_1, world.save(TICKET_A, &token));
        if whole {
            // The save, called again, makes the context from primary,
            // finds the file as the request expected it, and writes and
            // commits: the commit is made again and is the request's. It
            // is not compared with the first: the same tree, parent,
            // author and message committed within the same second have
            // the same ID.
            assert_eq!(
                (retry.outcome, retry.code),
                (Outcome::Success, ResultCode::Ok),
                "{what}"
            );
            assert_eq!(world.branch_commits(TICKET_A), 1, "{what}");
            let tip = world.branch_tip(TICKET_A).unwrap();
            assert_eq!(retry.effects.commit_oid, Some(tip.to_string()), "{what}");
            assert!(world.worktree_source(TICKET_A).contains(TITLE), "{what}");
            let record = world.record(REQUEST_1).expect("a record");
            assert_eq!(record.state, RequestState::Finished, "{what}");
        } else {
            // The save cannot work in a worktree whose branch is gone.
            // Nothing is claimed; the operation had completed, so nothing
            // is in flight and the record is deleted.
            assert_eq!(
                (retry.outcome, retry.code),
                (Outcome::Error, ResultCode::InternalError),
                "{what}"
            );
            assert_eq!(retry.effects, Effects::not_requested(), "{what}");
            assert!(world.record(REQUEST_1).is_none(), "{what}");
            assert_eq!(world.branch_tip(TICKET_A), None, "{what}");
            // The file still holds what the request wrote, uncommitted.
            assert!(world.worktree_source(TICKET_A).contains(TITLE), "{what}");
        }
        assert_eq!(world.pending_journal_rows(), 0, "{what}");
    }
}

#[test]
fn a_save_that_changed_nothing_does_not_take_a_commit_that_leaves_its_fields_alone() {
    // The first request asks for what the file already holds. It runs, as
    // a no-op, and its output is lost.
    let mut world = World::new();
    let earlier = world.execute(REQUEST_2, world.save(TICKET_A, &world.token(TICKET_A)));
    assert_eq!(earlier.outcome, Outcome::Success);
    world.service =
        FailOnce::at(FailurePoint::BeforeRequestSettlement).open_service(world.data.path());
    let token = world.token(TICKET_A);
    let lost = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_output_lost(&world, REQUEST_1, &lost);
    assert_eq!(world.branch_commits(TICKET_A), 1);

    // Another request saves the same title and body and sets the
    // dependencies, which the first request leaves unchanged. Its commit
    // is made from exactly what the first expected, and leaves every
    // field the first sets as the first intends.
    world.reopen();
    let other = world.execute(
        REQUEST_3,
        Mutation::TicketSave(TicketSaveInput {
            deps: manyhands::repository::RelationshipWrite::Set(vec![
                crate::support::items::TICKET_ABSENT.to_owned(),
            ]),
            ..world.save_input(TICKET_A, &world.token(TICKET_A))
        }),
    );
    assert_eq!(other.outcome, Outcome::Success);
    let tip = world.branch_tip(TICKET_A);
    assert_eq!(world.branch_commits(TICKET_A), 2);

    // The first request had nothing to commit when it was accepted, so no
    // commit is its own.
    let retry = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_no_op_without_a_commit(&retry, "the retry");
    assert_eq!(world.branch_tip(TICKET_A), tip);
    assert_eq!(world.branch_commits(TICKET_A), 2);
    assert!(world.worktree_source(TICKET_A).contains("deps:"));
}

#[test]
fn a_foreign_revert_of_the_commit_of_a_request_in_flight_is_not_undone() {
    // The first attempt committed and stopped before its hand-off.
    let mut world = failing_at(FailurePoint::BeforeIndexTransactionCommit);
    let token = world.token(TICKET_A);
    let before = world.primary_source(TICKET_A);
    let first = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_eq!(first.code, ResultCode::DiscoveryPending);
    let own = first.effects.commit_oid.clone().expect("a commit");

    // Someone reverts it: the branch's tip holds the file exactly as the
    // request expected it again.
    let revert = world.commit_in_context(
        TICKET_A,
        &crate::support::items::ticket_path(TICKET_A),
        &before,
    );

    world.reopen();
    let retry = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    // A change from elsewhere over the request's own commit: the request
    // is not run again, and what it did is reported.
    assert_eq!(
        (retry.outcome, retry.code),
        (Outcome::Partial, ResultCode::ExternalChange)
    );
    assert_eq!(retry.effects.checkpoint, CheckpointEffect::Committed);
    assert_eq!(retry.effects.commit_oid, Some(own));
    assert!(crate::support::mutation::recovery_before_own_abandon(&retry).is_empty());
    assert_eq!(world.branch_tip(TICKET_A), Some(revert));
    assert_eq!(world.branch_commits(TICKET_A), 2);
    assert_eq!(world.worktree_source(TICKET_A), before);
    assert_eq!(
        world.record(REQUEST_1).map(|record| record.state),
        Some(RequestState::Accepted)
    );
}

#[test]
fn identical_content_committed_and_undone_by_someone_else_does_not_stop_a_request_that_never_ran() {
    // The request was accepted against a committed file and its process
    // died before the domain call: no journal row exists.
    let mut world = World::new();
    let earlier = world.execute(REQUEST_2, earlier_save(&world, &world.token(TICKET_A)));
    assert_eq!(earlier.outcome, Outcome::Success);
    world.service =
        FailOnce::at(FailurePoint::BeforeRequestDomainCall).open_service(world.data.path());
    let token = world.token(TICKET_A);
    let accepted_against = world.worktree_source(TICKET_A);
    let died = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_eq!(died.code, ResultCode::InternalError);
    let record = world.record(REQUEST_1).expect("the record stays");
    assert_eq!(record.state, RequestState::Accepted);
    let operation_id = record.operations[0].operation_id.to_string();
    assert_eq!(world.journal_row(&operation_id), JournalRow::Absent);

    // Another request saves the same content, from the same state: a
    // commit that looks exactly like one this request would have made.
    world.reopen();
    let other = world.execute(REQUEST_3, world.save(TICKET_A, &world.token(TICKET_A)));
    assert_eq!(
        (other.outcome, other.code),
        (Outcome::Success, ResultCode::Ok)
    );
    let look_alike = other.effects.commit_oid.clone().expect("a commit");
    // And someone undoes it: the branch's tip holds the file exactly as
    // this request expected it again.
    let undone = world.commit_in_context(
        TICKET_A,
        &crate::support::items::ticket_path(TICKET_A),
        &accepted_against,
    );
    assert_eq!(world.branch_commits(TICKET_A), 3);
    assert_eq!(world.worktree_source(TICKET_A), accepted_against);

    // The request cannot have committed, so the look-alike is not its
    // own and nobody undid anything of its: nothing foreign stands at the
    // path. It runs, commits once, and reports that commit.
    world.reopen();
    let retry = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_finished_with_its_commit(&world, REQUEST_1, &retry, 4, "the retry");
    assert_ne!(retry.effects.commit_oid, Some(look_alike));
    assert_ne!(retry.effects.commit_oid, Some(undone.to_string()));
    assert_eq!(retry.operation_id, Some(operation_id));
}

/// A request ID for the fourth request of a scenario.
const REQUEST_4: &str = "01ARZ3NDEKTSV4RRFFQ69G5FX4";

/// Asserts that `envelope` is the rejection of a relationship cycle
/// through `TICKET_A` and `TICKET_NEW`, with nothing done.
fn assert_cycle_rejected(envelope: &Envelope<MutationDataDto>) {
    assert_eq!(
        (envelope.outcome, envelope.code, envelope.failure_class()),
        (
            Outcome::Error,
            ResultCode::RelationshipCycle,
            Some(FailureClass::Input)
        )
    );
    assert_eq!(envelope.effects, Effects::not_requested());
    let mut members = [TICKET_A, TICKET_NEW];
    members.sort_unstable();
    assert_eq!(ticket_data(envelope).rejected, members);
    assert!(recovery_actions(envelope).is_empty());
}

#[test]
fn a_save_that_never_ran_is_rejected_for_a_cycle_another_request_closed_meanwhile() {
    let mut world = World::new();
    let created = world.execute(REQUEST_3, world.create(TICKET_NEW));
    assert_eq!(created.code, ResultCode::Ok);

    // A save of A that depends on the new ticket is accepted, and its
    // process dies before the domain call: no journal row exists.
    world.service =
        FailOnce::at(FailurePoint::BeforeRequestDomainCall).open_service(world.data.path());
    let token = world.token(TICKET_A);
    let depending = || {
        Mutation::TicketSave(TicketSaveInput {
            deps: RelationshipWrite::Set(vec![TICKET_NEW.to_owned()]),
            ..world.save_input(TICKET_A, &token)
        })
    };
    let died = world.execute(REQUEST_1, depending());
    assert_eq!(died.code, ResultCode::InternalError);
    let record = world.record(REQUEST_1).expect("the record stays");
    assert_eq!(record.state, RequestState::Accepted);
    let operation_id = record.operations[0].operation_id.to_string();
    assert_eq!(world.journal_row(&operation_id), JournalRow::Absent);

    // Another request saves the new ticket depending on A. Nothing of
    // the first request is written, so no cycle is there to refuse.
    let other = world.execute(
        REQUEST_2,
        Mutation::TicketSave(TicketSaveInput {
            deps: RelationshipWrite::Set(vec![TICKET_A.to_owned()]),
            ..world.save_input(TICKET_NEW, &world.token(TICKET_NEW))
        }),
    );
    assert_eq!(
        (other.outcome, other.code),
        (Outcome::Success, ResultCode::Ok)
    );
    let commits = world.branch_commits(TICKET_NEW);

    // The first request again would now close the cycle: it is rejected
    // as a first call of it would be, and nothing is left of it.
    let retry = world.execute(REQUEST_1, depending());
    assert_cycle_rejected(&retry);
    world.assert_nothing_exists(REQUEST_1, TICKET_A);
    assert_eq!(world.journal_row(&operation_id), JournalRow::Absent);
    assert!(!world.primary_source(TICKET_A).contains("deps:"));
    assert_eq!(world.branch_commits(TICKET_NEW), commits);

    // The repository still works: another request saves A.
    let fresh = world.execute(REQUEST_4, world.save(TICKET_A, &world.token(TICKET_A)));
    assert_eq!(
        (fresh.outcome, fresh.code),
        (Outcome::Success, ResultCode::Ok)
    );
    assert!(!world.worktree_source(TICKET_A).contains("deps:"));
}

#[test]
fn a_create_that_never_ran_is_rejected_for_a_cycle_another_request_closed_meanwhile() {
    let mut world = World::new();

    // A create that depends on A is accepted, and its process dies before
    // the domain call: no journal row exists.
    world.service =
        FailOnce::at(FailurePoint::BeforeRequestDomainCall).open_service(world.data.path());
    let depending = || {
        Mutation::TicketCreate(TicketCreateInput {
            deps: vec![TICKET_A.to_owned()],
            ..world.create_input(TICKET_NEW)
        })
    };
    let died = world.execute(REQUEST_1, depending());
    assert_eq!(died.code, ResultCode::InternalError);
    let record = world.record(REQUEST_1).expect("the record stays");
    assert_eq!(record.state, RequestState::Accepted);
    let operation_id = record.operations[0].operation_id.to_string();
    assert_eq!(world.journal_row(&operation_id), JournalRow::Absent);

    // Another request saves A depending on the ticket that is not there
    // yet: an unknown target is accepted.
    let other = world.execute(
        REQUEST_2,
        Mutation::TicketSave(TicketSaveInput {
            deps: RelationshipWrite::Set(vec![TICKET_NEW.to_owned()]),
            ..world.save_input(TICKET_A, &world.token(TICKET_A))
        }),
    );
    assert_eq!(
        (other.outcome, other.code),
        (Outcome::Success, ResultCode::Ok)
    );

    // The create again would now close the cycle: it is rejected as a
    // first call of it would be, and nothing is left of it.
    let retry = world.execute(REQUEST_1, depending());
    assert_cycle_rejected(&retry);
    world.assert_nothing_exists(REQUEST_1, TICKET_NEW);
    assert_eq!(world.journal_row(&operation_id), JournalRow::Absent);
    assert_eq!(world.branch_commits(TICKET_A), 1);

    // The repository still works: another request creates the ticket
    // with no relationship.
    let fresh = world.execute(REQUEST_4, world.create(TICKET_NEW));
    assert_eq!(
        (fresh.outcome, fresh.code),
        (Outcome::Success, ResultCode::Ok)
    );
    assert!(!world.worktree_source(TICKET_NEW).contains("deps:"));
}

#[test]
fn a_save_that_committed_is_finished_whatever_the_relationship_check_says_now() {
    let mut world = World::new();
    let created = world.execute(REQUEST_3, world.create(TICKET_NEW));
    assert_eq!(created.code, ResultCode::Ok);

    // A save of A that depends on the new ticket commits, and its process
    // dies before its result is recorded.
    world.service =
        FailOnce::at(FailurePoint::BeforeRequestSettlement).open_service(world.data.path());
    let token = world.token(TICKET_A);
    let depending = |world: &World| {
        Mutation::TicketSave(TicketSaveInput {
            deps: RelationshipWrite::Set(vec![TICKET_NEW.to_owned()]),
            ..world.save_input(TICKET_A, &token)
        })
    };
    let died = world.execute(REQUEST_1, depending(&world));
    assert_eq!(died.code, ResultCode::InternalError);
    let commit = world.branch_tip(TICKET_A).expect("the save's commit");
    assert_eq!(
        world.record(REQUEST_1).map(|record| record.state),
        Some(RequestState::Accepted)
    );

    // Someone commits the other edge by hand, and the index reads it: the
    // check now finds a cycle in what the request asks for.
    world.commit_in_context(
        TICKET_NEW,
        &crate::support::items::ticket_path(TICKET_NEW),
        &world.worktree_source(TICKET_NEW).replacen(
            "\n---\n",
            &format!("\ndeps:\n  - {TICKET_A}\n---\n"),
            1,
        ),
    );
    crate::support::items::refresh_completely(&world.service, &world.root);
    let refused = world.execute(
        REQUEST_2,
        Mutation::TicketSave(TicketSaveInput {
            deps: RelationshipWrite::Set(vec![TICKET_NEW.to_owned()]),
            draft: World::draft("Another title", "Another body.\n"),
            ..world.save_input(TICKET_A, &world.token(TICKET_A))
        }),
    );
    assert_eq!(refused.code, ResultCode::RelationshipCycle);

    // The request's own commit already holds the relationship: it is
    // answered with what it did.
    world.reopen();
    let retry = world.execute(REQUEST_1, depending(&world));
    assert_finished_with_its_commit(&world, REQUEST_1, &retry, 1, "the retry");
    assert_eq!(retry.effects.commit_oid, Some(commit.to_string()));
}

/// Asserts that a re-entry was stopped because its relationship check
/// could not be read: the read's own error, the same request offered,
/// nothing written, and the record left accepted for it.
fn assert_stopped_unchecked(
    world: &World,
    retry: &Envelope<MutationDataDto>,
    operation_id: &str,
    id: &str,
) {
    assert_eq!(
        (retry.outcome, retry.code, retry.failure_class()),
        (
            Outcome::Blocked,
            ResultCode::IndexUnavailable,
            Some(FailureClass::Blocked)
        )
    );
    assert_eq!(retry.effects, Effects::not_requested());
    assert_eq!(recovery_actions(retry), ["request.retry"]);
    assert_eq!(retry.recovery[0].arguments["request_id"], REQUEST_1);
    let record = world.record(REQUEST_1).expect("the record stays");
    assert_eq!((record.state, record.attempt), (RequestState::Accepted, 2));
    assert_eq!(record.result, None);
    // The domain, which checks no cycle, was not called: no row was
    // begun, and no context, branch or file was made or changed.
    assert_eq!(world.journal_row(operation_id), JournalRow::Absent);
    assert_eq!(world.pending_journal_rows(), 0);
    assert!(!world.worktree(id).exists());
    assert!(world.branch_tip(id).is_none());
}

/// A re-entry fails closed. Another request closed a cycle with this
/// one's relationship while it was accepted and had not run; the retry's
/// check cannot be read for a moment. Let through, the domain would
/// write the second edge.
#[test]
fn a_save_entered_again_whose_relationship_check_cannot_be_read_writes_nothing() {
    let mut world = World::new();
    let created = world.execute(REQUEST_3, world.create(TICKET_NEW));
    assert_eq!(created.code, ResultCode::Ok);
    world.service =
        FailOnce::at(FailurePoint::BeforeRequestDomainCall).open_service(world.data.path());
    let token = world.token(TICKET_A);
    let depending = |world: &World| {
        Mutation::TicketSave(TicketSaveInput {
            deps: RelationshipWrite::Set(vec![TICKET_NEW.to_owned()]),
            ..world.save_input(TICKET_A, &token)
        })
    };
    let died = world.execute(REQUEST_1, depending(&world));
    assert_eq!(died.code, ResultCode::InternalError);
    let operation_id = world
        .record(REQUEST_1)
        .expect("the record stays")
        .operations[0]
        .operation_id
        .to_string();
    let other = world.execute(
        REQUEST_2,
        Mutation::TicketSave(TicketSaveInput {
            deps: RelationshipWrite::Set(vec![TICKET_A.to_owned()]),
            ..world.save_input(TICKET_NEW, &world.token(TICKET_NEW))
        }),
    );
    assert_eq!(other.code, ResultCode::Ok);

    // The retry, with the check unreadable.
    world.service =
        FailOnce::at(FailurePoint::BeforeRequestRelationshipCheck).open_service(world.data.path());
    let retry = world.execute(REQUEST_1, depending(&world));
    assert_stopped_unchecked(&world, &retry, &operation_id, TICKET_A);
    assert!(!world.primary_source(TICKET_A).contains("deps:"));

    // The same request once the check can be read: the cycle is refused,
    // as it is for a re-entry whose check was read at once.
    world.reopen();
    let again = world.execute(REQUEST_1, depending(&world));
    assert_cycle_rejected(&again);
    world.assert_nothing_exists(REQUEST_1, TICKET_A);
}

/// The same for a create.
#[test]
fn a_create_entered_again_whose_relationship_check_cannot_be_read_writes_nothing() {
    let mut world = World::new();
    world.service =
        FailOnce::at(FailurePoint::BeforeRequestDomainCall).open_service(world.data.path());
    let depending = |world: &World| {
        Mutation::TicketCreate(TicketCreateInput {
            deps: vec![TICKET_A.to_owned()],
            ..world.create_input(TICKET_NEW)
        })
    };
    let died = world.execute(REQUEST_1, depending(&world));
    assert_eq!(died.code, ResultCode::InternalError);
    let operation_id = world
        .record(REQUEST_1)
        .expect("the record stays")
        .operations[0]
        .operation_id
        .to_string();

    world.service =
        FailOnce::at(FailurePoint::BeforeRequestRelationshipCheck).open_service(world.data.path());
    let retry = world.execute(REQUEST_1, depending(&world));
    assert_stopped_unchecked(&world, &retry, &operation_id, TICKET_NEW);

    // Nothing stands in its way, and the same request creates the ticket.
    world.reopen();
    let again = world.execute(REQUEST_1, depending(&world));
    assert_eq!(
        (again.outcome, again.code),
        (Outcome::Success, ResultCode::Ok)
    );
    assert!(world.worktree_source(TICKET_NEW).contains("deps:"));
}

/// The guard of the rejection on re-entry: it stands only while the
/// request has no commit of its own. A save that committed and whose
/// hand-off failed has its row pending and its own commit in range; the
/// index then learns of an edge that closes a cycle with it. The check
/// rejects what the request asks for, and the request is finished with
/// its commit all the same: the check is about a state the request made.
#[test]
fn a_save_in_flight_that_committed_is_finished_though_its_check_now_finds_a_cycle() {
    let mut world = World::new();
    let created = world.execute(REQUEST_3, world.create(TICKET_NEW));
    assert_eq!(created.code, ResultCode::Ok);
    world.service =
        FailOnce::at(FailurePoint::BeforeIndexTransactionCommit).open_service(world.data.path());
    let token = world.token(TICKET_A);
    let depending = |world: &World| {
        Mutation::TicketSave(TicketSaveInput {
            deps: RelationshipWrite::Set(vec![TICKET_NEW.to_owned()]),
            ..world.save_input(TICKET_A, &token)
        })
    };
    let first = world.execute(REQUEST_1, depending(&world));
    assert_eq!(
        (first.outcome, first.code),
        (Outcome::Partial, ResultCode::DiscoveryPending)
    );
    let commit = first.effects.commit_oid.clone().expect("a commit");
    assert_eq!(world.pending_journal_rows(), 1);

    // The index reads an edge from the new ticket to A, made by hand:
    // nothing else can write one while the row is pending.
    let edges = crate::support::items::index(world.data.path())
        .execute(
            "INSERT INTO item_edges (item_id, target_id, kind)
             SELECT id, ?1, 'deps' FROM discovered_items WHERE item_id = ?2",
            [TICKET_A, TICKET_NEW],
        )
        .unwrap();
    assert!(edges > 0, "the new ticket is indexed");
    let check = world
        .service
        .check_ticket_relationships(
            &world.resolved(),
            &crate::support::items::item_id(TICKET_A),
            &manyhands::repository::ProposedRelationships {
                deps: vec![crate::support::items::item_id(TICKET_NEW)],
                parent: None,
            },
        )
        .unwrap();
    assert_eq!(
        check.rejection.map(|rejection| rejection.code),
        Some(ResultCode::RelationshipCycle),
        "the check rejects what the request asks for"
    );

    world.reopen();
    let retry = world.execute(REQUEST_1, depending(&world));
    assert_finished_with_its_commit(&world, REQUEST_1, &retry, 1, "the retry");
    assert_eq!(retry.effects.commit_oid, Some(commit));
}

/// Asserts that `envelope` tells its caller to send the request again,
/// first of whatever else it offers, and that the record is still
/// accepted.
fn assert_told_to_send_again(world: &World, envelope: &Envelope<MutationDataDto>, what: &str) {
    assert_eq!(
        recovery_actions(envelope).first(),
        Some(&"request.retry"),
        "{what}"
    );
    assert_eq!(
        envelope.recovery[0].arguments["request_id"], REQUEST_1,
        "{what}"
    );
    assert_eq!(
        recovery_actions(envelope)
            .iter()
            .filter(|action| **action == "request.retry")
            .count(),
        1,
        "{what}"
    );
    assert_eq!(
        world.record(REQUEST_1).map(|record| record.state),
        Some(RequestState::Accepted),
        "{what}"
    );
}

/// A result that could not be stored is not reported as final. The save
/// committed and its record could not be finished: the envelope says
/// what was done, unchanged, and that the request is to be sent again,
/// which finishes the record with the same commit.
#[test]
fn a_result_that_could_not_be_stored_tells_its_caller_to_send_the_request_again() {
    let world = failing_at(FailurePoint::BeforeRequestSettlementWrite);
    let token = world.token(TICKET_A);
    let first = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_eq!(
        (first.outcome, first.code),
        (Outcome::Success, ResultCode::Ok)
    );
    let commit = world.branch_tip(TICKET_A).unwrap().to_string();
    assert_eq!(first.effects.commit_oid, Some(commit.clone()));
    assert_eq!(first.effects.write, WriteEffect::Written);
    assert_eq!(first.effects.checkpoint, CheckpointEffect::Committed);
    assert_told_to_send_again(&world, &first, "the first call");

    let retry = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_finished_with_its_commit(&world, REQUEST_1, &retry, 1, "the retry");
    assert_eq!(retry.effects.commit_oid, Some(commit));
    assert!(retry.recovery.is_empty());
}

/// The same for a record that could not be deleted. A re-entry was
/// refused for a cycle with nothing in flight, which frees the request
/// ID; its record stayed. The envelope keeps its code and its data, and
/// offers the same request, which is refused again and then leaves
/// nothing.
#[test]
fn a_refusal_whose_record_could_not_be_deleted_tells_its_caller_to_send_the_request_again() {
    let mut world = World::new();
    let created = world.execute(REQUEST_3, world.create(TICKET_NEW));
    assert_eq!(created.code, ResultCode::Ok);
    world.service =
        FailOnce::at(FailurePoint::BeforeRequestDomainCall).open_service(world.data.path());
    let token = world.token(TICKET_A);
    let depending = |world: &World| {
        Mutation::TicketSave(TicketSaveInput {
            deps: RelationshipWrite::Set(vec![TICKET_NEW.to_owned()]),
            ..world.save_input(TICKET_A, &token)
        })
    };
    let died = world.execute(REQUEST_1, depending(&world));
    assert_eq!(died.code, ResultCode::InternalError);
    let other = world.execute(
        REQUEST_2,
        Mutation::TicketSave(TicketSaveInput {
            deps: RelationshipWrite::Set(vec![TICKET_A.to_owned()]),
            ..world.save_input(TICKET_NEW, &world.token(TICKET_NEW))
        }),
    );
    assert_eq!(other.code, ResultCode::Ok);

    world.service =
        FailOnce::at(FailurePoint::BeforeRequestSettlementWrite).open_service(world.data.path());
    let refused = world.execute(REQUEST_1, depending(&world));
    assert_eq!(
        (refused.outcome, refused.code),
        (Outcome::Error, ResultCode::RelationshipCycle)
    );
    assert_eq!(refused.effects, Effects::not_requested());
    assert_eq!(ticket_data(&refused).rejected.len(), 2);
    assert_told_to_send_again(&world, &refused, "the refusal");
    assert_eq!(recovery_actions(&refused), ["request.retry"]);

    // The same request: refused as before, and its record goes.
    let again = world.execute(REQUEST_1, depending(&world));
    assert_cycle_rejected(&again);
    world.assert_nothing_exists(REQUEST_1, TICKET_A);
}

/// A call whose record another call of the request has entered since
/// settles nothing. Where that other call has not settled it either, the
/// record stays accepted, and the first call says so.
#[test]
fn a_call_whose_record_was_entered_again_and_left_accepted_tells_its_caller_to_send_it_again() {
    let world = World::new();
    let token = world.token(TICKET_A);
    let (first, go) = first_call_held_before_the_domain(&world, &token);

    // A second call enters the record and dies before its domain call.
    let second = mutation::execute_with(
        &FailOnce::at(FailurePoint::BeforeRequestDomainCall).open_service(world.data.path()),
        REQUEST_1,
        world.save(TICKET_A, &token),
    );
    assert_eq!(second.code, ResultCode::InternalError);
    assert_eq!(world.record(REQUEST_1).unwrap().attempt, 2);

    // The first call does its work. Its attempt is no longer the
    // record's, so it finishes nothing.
    go.send(()).unwrap();
    let first = first.join().unwrap();
    assert_eq!(
        (first.outcome, first.code),
        (Outcome::Success, ResultCode::Ok)
    );
    let commit = world.branch_tip(TICKET_A).unwrap().to_string();
    assert_eq!(first.effects.commit_oid, Some(commit.clone()));
    assert_told_to_send_again(&world, &first, "the first call");
    assert_eq!(world.record(REQUEST_1).unwrap().attempt, 2);

    let retry = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_finished_with_its_commit(&world, REQUEST_1, &retry, 1, "the retry");
    assert_eq!(retry.effects.commit_oid, Some(commit));
}

/// A call whose record another call finished meanwhile is not given as
/// the request's last word: what it found need not be what the record
/// stores. Here it found the save made and is a no-op without a commit,
/// and the record holds the commit. It is told to send the request
/// again, which reads the stored result.
#[test]
fn a_call_whose_record_another_call_finished_is_told_to_send_it_again_for_the_stored_result() {
    let world = World::new();
    let token = world.token(TICKET_A);
    let (first, go) = first_call_held_before_the_domain(&world, &token);
    let second = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_finished_with_its_commit(&world, REQUEST_1, &second, 1, "the second call");
    go.send(()).unwrap();
    let first = first.join().unwrap();
    assert_no_op_without_a_commit(&first, "the first call");
    assert_eq!(recovery_actions(&first), ["request.retry"]);
    assert_eq!(first.recovery[0].arguments["request_id"], REQUEST_1);
    assert_eq!(
        world.execute(REQUEST_1, world.save(TICKET_A, &token)),
        second
    );
}

/// A resume that takes an operation up raises the attempt of the request
/// that owns it, so that a call of that request still running settles
/// nothing. Where the resume did not finish the record either, the
/// owner's call says that its request is to be sent again.
#[test]
fn a_call_of_a_request_whose_attempt_a_resume_raised_tells_its_caller_to_send_it_again() {
    use manyhands::repository::{OperationId, OperationResumeInput};

    // The save committed and its hand-off failed: its row is pending.
    let world = failing_at(FailurePoint::BeforeIndexTransactionCommit);
    let token = world.token(TICKET_A);
    let owed = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_eq!(owed.code, ResultCode::DiscoveryPending);
    let commit = owed.effects.commit_oid.clone().expect("a commit");
    let operation = owed.operation_id.clone().expect("an operation");

    // The owner's request is entered again and held before its domain
    // call.
    let (first, go) = first_call_held_before_the_domain(&world, &token);
    assert_eq!(world.record(REQUEST_1).unwrap().attempt, 2);

    // A resume takes the operation up, and its hand-off fails too: the
    // owner's attempt is raised, and its record is left accepted.
    let resuming =
        FailOnce::at(FailurePoint::BeforeIndexTransactionCommit).open_service(world.data.path());
    let resume = Mutation::OperationResume(OperationResumeInput {
        root: world.root.clone(),
        operation_id: OperationId::parse(&operation).unwrap(),
    });
    let resume = mutation::execute_with(&resuming, REQUEST_2, resume);
    assert_eq!(resume.code, ResultCode::InternalError);
    assert_eq!(world.record(REQUEST_1).unwrap().attempt, 3);

    // The owner's call then completes the hand-off, and cannot finish
    // its record.
    go.send(()).unwrap();
    let first = first.join().unwrap();
    assert_eq!(
        (first.outcome, first.code),
        (Outcome::Success, ResultCode::Ok)
    );
    assert_eq!(first.effects.commit_oid, Some(commit.clone()));
    assert_told_to_send_again(&world, &first, "the owner's call");
    assert_eq!(world.record(REQUEST_1).unwrap().attempt, 3);

    let retry = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_finished_with_its_commit(&world, REQUEST_1, &retry, 1, "the retry");
    assert_eq!(retry.effects.commit_oid, Some(commit));
}

/// A record that is accepted and cannot be entered: its operation is
/// gone from the store. The call is refused before anything is read or
/// run, and the record is still there, so the answer is not the
/// request's last word and says so.
#[test]
fn a_call_that_cannot_enter_its_accepted_record_offers_the_same_request() {
    let mut world = World::with_service(|data| {
        FailOnce::at(FailurePoint::BeforeRequestDomainCall).open_service(data)
    });
    let token = world.token(TICKET_A);
    let died = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_eq!(died.code, ResultCode::InternalError);
    assert_eq!(
        world.record(REQUEST_1).unwrap().state,
        RequestState::Accepted
    );
    crate::support::items::index(world.data.path())
        .execute("DELETE FROM request_operations", [])
        .unwrap();
    world.reopen();

    let refused = world.execute(REQUEST_1, world.save(TICKET_A, &token));

    assert_eq!(
        (refused.outcome, refused.code),
        (Outcome::Error, ResultCode::InternalError)
    );
    assert_eq!(recovery_actions(&refused), ["request.retry"]);
    assert_eq!(refused.recovery[0].arguments["request_id"], REQUEST_1);
    assert_eq!(
        world.record(REQUEST_1).unwrap().state,
        RequestState::Accepted
    );
    assert_eq!(world.branch_commits(TICKET_A), 0);
}

/// A refusal for a lock no operation's row stands behind says which lock
/// for every command, not for a ticket save alone: the command's own data,
/// when its answer has any, keeps its place and the reason is beside it
/// (`ticket create` and `document create`), and a command with none gives
/// the reason alone (`index refresh`, `index rebuild`). A preview refused
/// for the index's lock says so too. Nothing is waited for by the real
/// clock, and no row is named.
#[cfg(unix)]
#[test]
fn a_lock_with_no_row_is_answered_with_its_reason_for_every_kind_of_command() {
    use manyhands::repository::{
        IndexRebuildInput, IndexRefreshInput, LeaseKind, PrepareDataDto, RepoRemoveInput,
        RepositoryService,
    };

    let mut world = World::new();
    let clock = crate::support::mutation::StepClock::new();
    world.service = without_real_waits(&world, &clock);
    let lease = RepositoryService::hold_lease_for_testing(
        &world.root,
        world.data.path(),
        LeaseKind::Repository,
    )
    .unwrap();
    let root = world.root.clone();
    type Build<'a> = (&'a str, Mutation, bool);
    let cases: [Build<'_>; 4] = [
        ("ticket create", world.create(TICKET_NEW), true),
        (
            "document create",
            world.document_create(TICKET_NEW, "docs/lease.md"),
            true,
        ),
        (
            "index refresh",
            Mutation::IndexRefresh(IndexRefreshInput { root: root.clone() }),
            false,
        ),
        (
            "index rebuild",
            Mutation::IndexRebuild(IndexRebuildInput { root: root.clone() }),
            false,
        ),
    ];
    for (case, mutation, has_own_data) in cases {
        let busy = world.execute(REQUEST_2, mutation);
        assert_eq!(busy.code, ResultCode::Busy, "{case}: {busy:?}");
        let data = data_of(&busy);
        assert_eq!(data["reason"], "repository_lease", "{case}: {data}");
        assert!(data.get("blocker").is_none(), "{case}: {data}");
        assert_eq!(data["data"].is_object(), has_own_data, "{case}: {data}");
        crate::support::schema::check_published("busy_reason.schema.json", &data).expect(case);
        assert_eq!(clock.slept(), 0, "{case}");
    }
    drop(lease);

    // A preview refused for the index's lock, held for writing.
    let writer = RepositoryService::hold_lease_for_testing(
        &world.root,
        world.data.path(),
        LeaseKind::CacheWrite,
    )
    .unwrap();
    let preview = world
        .service
        .prepare(&Mutation::RepoRemove(RepoRemoveInput { root }));
    assert_eq!(preview.code, ResultCode::Busy, "{preview:?}");
    let value = serde_json::to_value(&preview).unwrap()["data"].clone();
    assert!(
        matches!(preview.data, Some(PrepareDataDto::Busy(_))),
        "{value}"
    );
    assert_eq!(
        value,
        serde_json::json!({"reason": "index_lock", "data": null})
    );
    drop(writer);
}

/// A refusal met where no binding read the error that carried its reason
/// (a context release meets the lease deep in its domain call) is still
/// answered with the lock: the call's last refusal is taken as the call
/// answers, before the locks its diagnostic reads and settlement take.
#[cfg(unix)]
#[test]
fn a_lock_refused_deep_in_a_call_is_answered_with_its_reason() {
    use manyhands::repository::{ContextReleaseInput, LeaseKind, RepositoryService};

    let mut world = World::new();
    let clock = crate::support::mutation::StepClock::new();
    world.service = without_real_waits(&world, &clock);
    let lease = RepositoryService::hold_lease_for_testing(
        &world.root,
        world.data.path(),
        LeaseKind::Repository,
    )
    .unwrap();
    let answer = world.execute(
        REQUEST_2,
        Mutation::ContextRelease(ContextReleaseInput {
            root: world.root.clone(),
            kind: manyhands::repository::AuthoringKind::Ticket,
            id: crate::support::items::item_id(TICKET_A),
        }),
    );
    assert_eq!(answer.code, ResultCode::Busy, "{answer:?}");
    assert_eq!(
        data_of(&answer),
        serde_json::json!({"reason": "repository_lease", "data": null})
    );
    assert_eq!(clock.slept(), 0);
    drop(lease);
}
