//! `operation resume`, for the operations that need no server: the index
//! hand-off a local operation still owes is run, and anything that needs
//! the input of the request that began it is left exactly as it was, for
//! that request. A synchronization's resume is in the test target
//! `mutation_remote`.

use manyhands::{
    repository::{
        AbandonOperationOutcome, AbandonOperationRequest, CancellationToken, FailurePoint,
        Mutation, MutationCall, MutationDataDto, OperationFamily, OperationId,
        OperationResumeInput, ProgressStage, RemoteAddInput, RequestId, RequestState,
        keys::SessionCredentials,
        request_store::{
            DigestSalt, FinalKind, IntentDigest, JournalRow, NewRequest, RequestOperation, ScopeKey,
        },
    },
    results::{
        CheckpointEffect, DiscoveryEffect, Effects, Envelope, FailureClass, Outcome, ResultCode,
        WriteEffect,
    },
};

use crate::support::mutation::Previewed as _;
use crate::support::{
    FailOnce,
    conformance::{Ask, Row},
    items::{self, TICKET_A},
    mutation::{
        self, Events, KeyWorld, NoPassphrase, REQUEST_1, REQUEST_2, REQUEST_3, TITLE, World,
        recovery_actions,
    },
    operations::{self, OPERATION_A, OPERATION_B, OPERATION_C},
};

/// An operation ID no journal holds.
const UNKNOWN: &str = "01ARZ3NDEKTSV4RRFFQ69G5FZZ";

/// A request ID beyond the support module's three, for a resume.
const RESUME_REQUEST: &str = "01ARZ3NDEKTSV4RRFFQ69G5FX4";

/// Another, for a request on the whole repository.
const REMOTE_REQUEST: &str = "01ARZ3NDEKTSV4RRFFQ69G5FX5";

/// Another, for a request of a pending row's own item.
const OWN_ITEM_REQUEST: &str = "01ARZ3NDEKTSV4RRFFQ69G5FX6";

/// Another, for a refresh of the whole repository.
const REFRESH_REQUEST: &str = "01ARZ3NDEKTSV4RRFFQ69G5FX7";

fn resume_in(root: &std::path::Path, operation_id: &str) -> Mutation {
    Mutation::OperationResume(OperationResumeInput {
        root: root.to_owned(),
        operation_id: OperationId::parse(operation_id).unwrap(),
    })
}

fn resume(world: &World, operation_id: &str) -> Mutation {
    resume_in(&world.root, operation_id)
}

/// A remote added to the repository: work on the whole repository, which
/// a pending row of any item is in the way of.
fn probe_remote(world: &World) -> Mutation {
    Mutation::RemoteAdd(RemoteAddInput {
        root: world.root.clone(),
        name: "probe".to_owned(),
        url: "https://example.invalid/probe.git".to_owned(),
    })
}

/// A local row as the journal stores it: its state, its step, when it
/// was last touched and how often its hand-off was claimed.
type Stored = (String, Option<String>, i64, i64);

fn stored(world: &World, operation_id: &str) -> Stored {
    items::index(world.data.path())
        .query_row(
            "SELECT state, completed_step, observed_at, index_owner_epoch
               FROM operation_records WHERE operation_ulid = ?1",
            [operation_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .unwrap()
}

/// Sets the state and the time of a local row, as a call that stopped
/// there would have left them.
fn set_state(world: &World, operation_id: &str, state: &str, observed_at: i64) {
    let changed = items::index(world.data.path())
        .execute(
            "UPDATE operation_records SET state = ?2, observed_at = ?3 WHERE operation_ulid = ?1",
            rusqlite::params![operation_id, state, observed_at],
        )
        .unwrap();
    assert_eq!(changed, 1);
}

/// The index brought up to date and nothing else: what a resume that ran
/// a hand-off reports.
fn current() -> Effects {
    Effects {
        discovery: DiscoveryEffect::Current,
        ..Effects::not_requested()
    }
}

/// A world in which `REQUEST_1` saved `TICKET_A`, committed, and failed
/// its index hand-off: the save's envelope, with its operation pending
/// and its record accepted.
fn save_owing_its_hand_off() -> (World, String, Envelope<MutationDataDto>) {
    let world = World::with_service(|data| {
        FailOnce::at(FailurePoint::BeforeIndexTransactionCommit).open_service(data)
    });
    let token = world.token(TICKET_A);
    let owed = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_eq!(owed.code, ResultCode::DiscoveryPending);
    assert_eq!(world.pending_journal_rows(), 1);
    (world, token, owed)
}

fn operation_of(envelope: &Envelope<MutationDataDto>) -> String {
    envelope.operation_id.clone().expect("an operation ID")
}

/// Asserts that a resume was refused with nothing recorded of it.
fn assert_refused(
    world: &World,
    request_id: &str,
    envelope: &Envelope<MutationDataDto>,
    outcome: Outcome,
    code: ResultCode,
) {
    assert_eq!(envelope.command, "operation resume");
    assert_eq!((envelope.outcome, envelope.code), (outcome, code));
    assert_eq!(envelope.effects, Effects::not_requested());
    assert_eq!(envelope.operation_id, None);
    assert_eq!(envelope.data, None);
    assert!(world.record(request_id).is_none(), "a request record");
}

#[test]
fn a_resume_runs_the_hand_off_a_save_owes_and_the_save_s_request_is_then_finished() {
    let (world, token, owed) = save_owing_its_hand_off();
    let operation_id = operation_of(&owed);
    let commit = world.branch_tip(TICKET_A).unwrap();
    // The action the save's result offered is this request.
    assert_eq!(owed.recovery[0].action.as_str(), "operation.resume");
    assert_eq!(owed.recovery[0].operation_id, owed.operation_id);

    let resumed = world.execute(REQUEST_2, resume(&world, &operation_id));
    assert_eq!(resumed.command, "operation resume");
    assert_eq!(
        (resumed.outcome, resumed.code, resumed.failure_class()),
        (Outcome::Success, ResultCode::Ok, None)
    );
    // The hand-off is what it did: the write and the commit are the
    // save's, and are not claimed.
    assert_eq!(resumed.effects, current());
    assert_eq!(resumed.request_id.as_deref(), Some(REQUEST_2));
    // The operation is another request's, and is this one's target.
    assert_eq!(resumed.operation_id, None);
    assert_eq!(resumed.data, None);
    assert!(resumed.recovery.is_empty());
    assert_eq!(resumed.scope.repository.as_deref(), world.root.to_str());
    assert_eq!(resumed.scope.item_id, None);

    let record = world.record(REQUEST_2).expect("the resume's record");
    assert_eq!(record.state, RequestState::Finished);
    assert_eq!(record.target, operation_id);
    assert!(record.operations.is_empty());
    assert_eq!(
        world.journal_row(&operation_id),
        JournalRow::Final {
            kind: FinalKind::Completed,
            owes_work: false,
            checkpointed: true,
        }
    );
    assert_eq!(world.pending_journal_rows(), 0);
    // The save's record is still its own to finish, and was entered
    // when its operation was taken up: a call of the save that was
    // still running would settle nothing.
    let owner = world.record(REQUEST_1).expect("the save's record");
    assert_eq!((owner.state, owner.attempt), (RequestState::Accepted, 2));

    // The save's own request, sent again, is finished from what its
    // operation did: nothing is written or committed a second time.
    let source = world.worktree_source(TICKET_A);
    let finished = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_eq!(
        (finished.outcome, finished.code),
        (Outcome::Success, ResultCode::Ok)
    );
    assert_eq!(finished.effects.write, WriteEffect::Written);
    assert_eq!(finished.effects.checkpoint, CheckpointEffect::Committed);
    assert_eq!(finished.effects.discovery, DiscoveryEffect::Current);
    assert_eq!(finished.effects.commit_oid, Some(commit.to_string()));
    assert_eq!(finished.operation_id.as_deref(), Some(&*operation_id));
    assert_eq!(world.branch_tip(TICKET_A), Some(commit));
    assert_eq!(world.branch_commits(TICKET_A), 1);
    assert_eq!(world.worktree_source(TICKET_A), source);
    assert_eq!(
        world.record(REQUEST_1).unwrap().state,
        RequestState::Finished
    );
    assert_eq!(world.pending_journal_rows(), 0);
}

#[test]
fn a_resume_finishes_an_invalidated_authoritative_hand_off_after_executor_loss() {
    let (mut world, token, owed) = save_owing_its_hand_off();
    let operation_id = operation_of(&owed);
    let commit = world.branch_tip(TICKET_A).unwrap();
    let source = world.worktree_source(TICKET_A);
    // Model the durable fence left by promotion completion when this save's
    // index executor is lost. The real F11 race tests cover writing this fence;
    // this test covers its public recovery after reopening, with no executor.
    let changed = items::index(world.data.path())
        .execute(
            "UPDATE operation_records SET state='index_invalidated',
                 index_owner_epoch=index_owner_epoch+1 WHERE operation_ulid=?1",
            [&operation_id],
        )
        .unwrap();
    assert_eq!(changed, 1);
    let before = stored(&world, &operation_id);
    assert_eq!(before.1.as_deref(), Some("authoring_checkpoint_observed"));
    world.reopen();
    assert_eq!(stored(&world, &operation_id), before);

    // A refresh of the whole repository goes on past the fenced row (Table
    // B) and indexes the ticket's commit, leaving the row as it was.
    let refreshed = world.execute(
        REFRESH_REQUEST,
        Mutation::IndexRefresh(manyhands::repository::IndexRefreshInput {
            root: world.root.clone(),
        }),
    );
    assert_eq!(refreshed.code, ResultCode::Ok, "{refreshed:?}");
    assert_eq!(stored(&world, &operation_id), before);
    // A request of the row's own item is refused for it (Table B: another
    // item's request goes on): a save of the ticket as the refresh indexed
    // it.
    let later_token = world.token(TICKET_A);
    let later = || {
        let mut input = world.save_input(TICKET_A, &later_token);
        input.draft = World::draft("A later title", "A later body.\n");
        Mutation::TicketSave(input)
    };
    let blocked = world.execute(OWN_ITEM_REQUEST, later());
    assert_eq!(blocked.code, ResultCode::RecoveryRequired);
    assert_eq!(
        recovery_actions(&blocked),
        [
            "operation.resume",
            "repo.inspect",
            "operation.show",
            "operation.abandon"
        ]
    );
    assert_eq!(
        blocked.recovery[0].operation_id.as_deref(),
        Some(&*operation_id)
    );
    assert!(world.record(OWN_ITEM_REQUEST).is_none());

    let resumed = world.execute(REQUEST_3, resume(&world, &operation_id));
    assert_eq!(
        (resumed.outcome, resumed.code),
        (Outcome::Success, ResultCode::Ok)
    );
    assert_eq!(resumed.effects, current());
    let after = stored(&world, &operation_id);
    assert_eq!(after.0, "completed");
    assert_eq!(after.1, before.1);
    assert_eq!(after.3, before.3 + 1);
    assert_eq!(world.pending_journal_rows(), 0);
    assert_eq!(world.branch_tip(TICKET_A), Some(commit));
    assert_eq!(world.branch_commits(TICKET_A), 1);
    assert_eq!(world.worktree_source(TICKET_A), source);
    assert_eq!(
        world.execute(REQUEST_3, resume(&world, &operation_id)),
        resumed
    );
    assert_eq!(stored(&world, &operation_id), after);

    let finished = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_eq!(
        (finished.outcome, finished.code),
        (Outcome::Success, ResultCode::Ok)
    );
    assert_eq!(finished.effects.commit_oid, Some(commit.to_string()));
    assert_eq!(world.branch_commits(TICKET_A), 1);
    assert_eq!(world.worktree_source(TICKET_A), source);
    assert_eq!(
        world.record(REQUEST_1).unwrap().state,
        RequestState::Finished
    );

    // The request that was refused, sent again, succeeds.
    let saved = world.execute(OWN_ITEM_REQUEST, later());
    assert_eq!(
        (saved.outcome, saved.code),
        (Outcome::Success, ResultCode::Ok),
        "{saved:?}"
    );

    let created = world.execute(REQUEST_2, world.create(mutation::TICKET_NEW));
    assert_eq!(
        (created.outcome, created.code),
        (Outcome::Success, ResultCode::Ok)
    );
}

#[test]
fn an_invalidated_authoritative_hand_off_needs_no_original_request_record() {
    let mut world = World::with_service(|data| {
        FailOnce::at(FailurePoint::BeforeIndexTransactionCommit).open_service(data)
    });
    let operation_id = OperationId::new();
    world
        .service
        .add_remote(manyhands::repository::AddRemoteRequest {
            root: world.root.clone(),
            name: "origin".into(),
            url: "ssh://git@example.invalid/team/project.git".into(),
            operation_id,
        })
        .unwrap();
    let operation_id = operation_id.to_string();
    assert_eq!(world.request_rows(), 0);
    let (_, step, observed_at, _) = stored(&world, &operation_id);
    assert_eq!(step.as_deref(), Some("remote_changed"));
    set_state(&world, &operation_id, "index_invalidated", observed_at);
    let before = stored(&world, &operation_id);
    let config_path = world.root.join(".git/config");
    let config = std::fs::read(&config_path).unwrap();
    world.reopen();

    let resumed = world.execute(REQUEST_1, resume(&world, &operation_id));
    assert_eq!(
        (resumed.outcome, resumed.code),
        (Outcome::Success, ResultCode::Ok)
    );
    assert_eq!(resumed.effects, current());
    assert_eq!(world.pending_journal_rows(), 0);
    let after = stored(&world, &operation_id);
    assert_eq!(after.0, "completed");
    assert_eq!(after.1, before.1);
    assert_eq!(after.3, before.3 + 1);
    assert_eq!(std::fs::read(&config_path).unwrap(), config);
}

#[test]
fn an_invalidated_state_without_an_authoritative_step_still_needs_the_original_request() {
    let mut world =
        World::with_service(|data| FailOnce::at(FailurePoint::BeforeItemWrite).open_service(data));
    let token = world.token(TICKET_A);
    let interrupted = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_eq!(interrupted.code, ResultCode::InternalError);
    let operation_id = operation_of(&interrupted);
    let (_, _, observed_at, _) = stored(&world, &operation_id);
    set_state(&world, &operation_id, "index_invalidated", observed_at);
    world.reopen();
    let before = stored(&world, &operation_id);
    let owner = world.record(REQUEST_1);

    let refused = world.execute(REQUEST_2, resume(&world, &operation_id));
    assert_refused(
        &world,
        REQUEST_2,
        &refused,
        Outcome::Blocked,
        ResultCode::OriginalRequestRequired,
    );
    assert_eq!(recovery_actions(&refused), ["request.retry"]);
    assert_eq!(refused.recovery[0].arguments["request_id"], REQUEST_1);
    assert_eq!(stored(&world, &operation_id), before);
    assert_eq!(world.record(REQUEST_1), owner);
    assert_eq!(world.branch_commits(TICKET_A), 0);
    assert!(!world.worktree_source(TICKET_A).contains(TITLE));
}

#[test]
fn a_resume_of_a_save_interrupted_before_its_write_needs_the_original_request() {
    let world =
        World::with_service(|data| FailOnce::at(FailurePoint::BeforeItemWrite).open_service(data));
    let token = world.token(TICKET_A);
    let interrupted = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_eq!(interrupted.code, ResultCode::InternalError);
    let operation_id = operation_of(&interrupted);
    assert!(!world.worktree_source(TICKET_A).contains(TITLE));
    let before = stored(&world, &operation_id);
    let record = world.record(REQUEST_1);

    let refused = world.execute(REQUEST_2, resume(&world, &operation_id));
    assert_refused(
        &world,
        REQUEST_2,
        &refused,
        Outcome::Blocked,
        ResultCode::OriginalRequestRequired,
    );
    assert_eq!(refused.failure_class(), Some(FailureClass::Blocked));
    // The request to send is the one that began the operation.
    assert_eq!(recovery_actions(&refused), ["request.retry"]);
    assert_eq!(refused.recovery[0].arguments["request_id"], REQUEST_1);
    assert_eq!(refused.recovery[0].operation_id, None);

    // The row is exactly as it was: no step was recorded on it, it was
    // not claimed and it was not touched. The write is not marked done.
    assert_eq!(stored(&world, &operation_id), before);
    assert_eq!(world.record(REQUEST_1), record);
    assert!(!world.worktree_source(TICKET_A).contains(TITLE));
    assert_eq!(world.branch_commits(TICKET_A), 0);

    // And so the original request still does the write, once.
    let finished = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_eq!(
        (finished.outcome, finished.code),
        (Outcome::Success, ResultCode::Ok)
    );
    assert_eq!(finished.effects.write, WriteEffect::Written);
    assert!(world.worktree_source(TICKET_A).contains(TITLE));
    assert_eq!(world.branch_commits(TICKET_A), 1);
}

#[test]
fn a_resume_of_a_save_that_wrote_and_did_not_commit_needs_the_original_request() {
    let world = World::with_service(|data| {
        FailOnce::at(FailurePoint::AfterOwnedWriteBeforeLifecyclePersistence).open_service(data)
    });
    let token = world.token(TICKET_A);
    let partial = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_eq!(partial.outcome, Outcome::Partial);
    let operation_id = operation_of(&partial);
    let before = stored(&world, &operation_id);

    let refused = world.execute(REQUEST_2, resume(&world, &operation_id));
    assert_refused(
        &world,
        REQUEST_2,
        &refused,
        Outcome::Blocked,
        ResultCode::OriginalRequestRequired,
    );
    assert_eq!(refused.recovery[0].arguments["request_id"], REQUEST_1);
    assert_eq!(stored(&world, &operation_id), before);
    assert_eq!(world.branch_commits(TICKET_A), 0);
}

#[test]
fn a_resume_of_a_row_whose_work_is_recorded_and_whose_hand_off_has_not_begun_is_left_alone() {
    let (world, _token, owed) = save_owing_its_hand_off();
    let operation_id = operation_of(&owed);
    // As a call that died between recording its checkpoint and handing
    // off would leave the row.
    let (_, step, observed_at, _) = stored(&world, &operation_id);
    let step = step.expect("the checkpoint step");
    assert_eq!(step, "authoring_checkpoint_observed");
    set_state(&world, &operation_id, &step, observed_at);
    let before = stored(&world, &operation_id);

    let refused = world.execute(REQUEST_2, resume(&world, &operation_id));
    assert_refused(
        &world,
        REQUEST_2,
        &refused,
        Outcome::Blocked,
        ResultCode::OriginalRequestRequired,
    );
    assert_eq!(refused.recovery[0].arguments["request_id"], REQUEST_1);
    assert_eq!(stored(&world, &operation_id), before);
}

#[test]
fn a_resume_of_an_interrupted_key_generation_needs_the_original_request() {
    let world = KeyWorld::with_service(|data| {
        FailOnce::at(FailurePoint::GenerationAfterPublicWrite).open_service(data)
    });
    let interrupted = world.execute(
        REQUEST_1,
        world.generate("Work laptop", Some(mutation::PASSPHRASE)),
    );
    assert_eq!(interrupted.outcome, Outcome::Partial);
    let operation_id = operation_of(&interrupted);
    let phase = || -> String {
        items::index(world.data.path())
            .query_row(
                "SELECT phase FROM key_material_operations WHERE operation_id = ?1",
                [&operation_id],
                |row| row.get(0),
            )
            .unwrap()
    };
    let before = phase();

    // A key operation is the application's: it is found whatever
    // directory the resume names.
    let refused = world.execute(REQUEST_2, resume_in(world.home.path(), &operation_id));
    assert_eq!(
        (refused.outcome, refused.code),
        (Outcome::Blocked, ResultCode::OriginalRequestRequired)
    );
    assert_eq!(refused.effects, Effects::not_requested());
    assert_eq!(recovery_actions(&refused), ["request.retry"]);
    assert_eq!(refused.recovery[0].arguments["request_id"], REQUEST_1);
    assert!(world.record(REQUEST_2).is_none());
    assert_eq!(phase(), before);
    assert!(world.keys().is_empty());

    // The original request registers the key: one key.
    let finished = world.execute(
        REQUEST_1,
        world.generate("Work laptop", Some(mutation::PASSPHRASE)),
    );
    assert_eq!(finished.outcome, Outcome::Success);
    assert_eq!(world.keys().len(), 1);
    assert_eq!(world.private_key_files().len(), 1);

    // Nothing is owed by a generation that has ended.
    let ended = world.execute(REQUEST_2, resume_in(world.home.path(), &operation_id));
    assert_eq!(
        (ended.outcome, ended.code),
        (Outcome::Noop, ResultCode::AlreadyApplied)
    );
    assert!(world.record(REQUEST_2).is_none());
}

#[test]
fn a_resume_of_an_operation_no_journal_holds_is_operation_not_found() {
    let world = World::new();
    let unknown = world.execute(REQUEST_1, resume(&world, UNKNOWN));
    assert_refused(
        &world,
        REQUEST_1,
        &unknown,
        Outcome::Error,
        ResultCode::OperationNotFound,
    );
    assert_eq!(unknown.failure_class(), Some(FailureClass::Input));
    assert!(unknown.recovery.is_empty());
    assert_eq!(world.request_rows(), 0);
    assert_eq!(world.pending_journal_rows(), 0);
}

#[test]
fn a_resume_is_replayed_under_its_request_id_and_refused_for_another_operation() {
    let (world, _token, owed) = save_owing_its_hand_off();
    let operation_id = operation_of(&owed);
    let resumed = world.execute(REQUEST_2, resume(&world, &operation_id));
    assert_eq!(resumed.outcome, Outcome::Success);
    let record = world.record(REQUEST_2);
    let row = stored(&world, &operation_id);

    // The same request again: the stored result, and nothing runs.
    let again = world.execute(REQUEST_2, resume(&world, &operation_id));
    assert_eq!(again, resumed);
    assert_eq!(world.record(REQUEST_2), record);
    assert_eq!(stored(&world, &operation_id), row);

    // The same request ID for another operation is another request.
    let mismatch = world.execute(REQUEST_2, resume(&world, UNKNOWN));
    assert_eq!(
        (mismatch.outcome, mismatch.code, mismatch.failure_class()),
        (
            Outcome::Error,
            ResultCode::RequestMismatch,
            Some(FailureClass::Input)
        )
    );
    assert_eq!(mismatch.effects, Effects::not_requested());
    assert_eq!(world.record(REQUEST_2), record);
    assert_eq!(world.request_rows(), 2);
}

#[test]
fn a_resume_of_an_abandoned_operation_is_refused_and_the_row_stays_abandoned() {
    let (world, _token, owed) = save_owing_its_hand_off();
    let operation_id = operation_of(&owed);
    // Its hand-off was owed, which a resume would have run.
    let abandoned = world
        .service
        .abandon_operation(AbandonOperationRequest {
            root: world.root.clone(),
            operation_id: OperationId::parse(&operation_id).unwrap(),
            expected: None,
        })
        .unwrap();
    assert!(matches!(abandoned, AbandonOperationOutcome::Abandoned(_)));
    let before = stored(&world, &operation_id);
    assert_eq!(
        (before.0.as_str(), before.1.as_deref()),
        ("completed", Some("abandoned"))
    );

    // It is not resumed, and is not taken to be done.
    let refused = world.execute(REQUEST_2, resume(&world, &operation_id));
    assert_refused(
        &world,
        REQUEST_2,
        &refused,
        Outcome::Blocked,
        ResultCode::ExternalChange,
    );
    assert!(refused.recovery.is_empty());
    assert_eq!(stored(&world, &operation_id), before);
}

#[test]
fn a_resume_of_an_operation_that_has_ended_is_a_no_op() {
    let world = World::new();
    let token = world.token(TICKET_A);
    let saved = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_eq!(saved.outcome, Outcome::Success);
    let operation_id = operation_of(&saved);
    let before = stored(&world, &operation_id);

    let noop = world.execute(REQUEST_2, resume(&world, &operation_id));
    assert_refused(
        &world,
        REQUEST_2,
        &noop,
        Outcome::Noop,
        ResultCode::AlreadyApplied,
    );
    assert_eq!(noop.failure_class(), None);
    assert!(noop.recovery.is_empty());
    assert_eq!(stored(&world, &operation_id), before);
    assert_eq!(world.branch_commits(TICKET_A), 1);
}

#[cfg(unix)]
#[test]
fn a_resume_of_an_operation_that_was_rejected_is_a_no_op() {
    use manyhands::repository::OwnedPathBoundary;

    let _hook_guard = mutation::owned_path_hook_test_lock();
    let world = World::new();
    let token = world.token(TICKET_A);
    let worktree = world.worktree(TICKET_A);
    let file = worktree.join(items::ticket_path(TICKET_A));
    let other = items::ticket_source(TICKET_A, "Changed elsewhere", "");
    world.service.set_owned_path_hook_for_root_for_testing(
        worktree,
        items::ticket_path(TICKET_A).into(),
        OwnedPathBoundary::Read,
        move || std::fs::write(&file, &other).unwrap(),
    );
    // The domain refused the save and closed its row as rejected.
    let rejected = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_eq!(rejected.code, ResultCode::ExternalChange);
    let operation_id = operation_of(&rejected);
    let before = stored(&world, &operation_id);
    assert_eq!(
        (before.0.as_str(), before.1.as_deref()),
        ("completed", Some("rejected"))
    );

    let noop = world.execute(REQUEST_2, resume(&world, &operation_id));
    assert_refused(
        &world,
        REQUEST_2,
        &noop,
        Outcome::Noop,
        ResultCode::AlreadyApplied,
    );
    assert_eq!(stored(&world, &operation_id), before);
}

#[test]
fn a_resume_runs_the_hand_off_a_remote_that_was_added_owes() {
    let world = World::with_service(|data| {
        FailOnce::at(FailurePoint::BeforeIndexTransactionCommit).open_service(data)
    });
    let add = || {
        Mutation::RemoteAdd(RemoteAddInput {
            root: world.root.clone(),
            name: "origin".to_owned(),
            url: "ssh://git@example.invalid/team/project.git".to_owned(),
        })
    };
    let owed = world.execute(REQUEST_1, add());
    assert_eq!(owed.code, ResultCode::DiscoveryPending);
    let operation_id = operation_of(&owed);
    // A remote commits nothing: its step is not a checkpoint's.
    assert_eq!(
        stored(&world, &operation_id).1.as_deref(),
        Some("remote_changed")
    );

    let resumed = world.execute(REQUEST_2, resume(&world, &operation_id));
    assert_eq!(
        (resumed.outcome, resumed.code),
        (Outcome::Success, ResultCode::Ok)
    );
    assert_eq!(resumed.effects, current());
    assert_eq!(world.pending_journal_rows(), 0);

    let finished = world.execute(REQUEST_1, add());
    assert_eq!(
        (finished.outcome, finished.code),
        (Outcome::Success, ResultCode::Ok)
    );
    assert_eq!(
        world.record(REQUEST_1).unwrap().state,
        RequestState::Finished
    );
}

#[test]
fn a_resume_of_a_row_another_call_is_indexing_under_is_busy_and_leaves_it() {
    const HEARTBEAT: i64 = 1_700_000_000;
    let (mut world, _token, owed) = save_owing_its_hand_off();
    let operation_id = operation_of(&owed);
    // Freeze admission after the ordinary save setup: an owner is live even
    // when its heartbeat equals the three-second stale cutoff.
    let clock = mutation::TestClock::at(HEARTBEAT);
    world.service = mutation::service_with_clock(world.data.path(), &clock);
    set_state(&world, &operation_id, "indexing", HEARTBEAT);
    let before = stored(&world, &operation_id);

    for now in [HEARTBEAT, HEARTBEAT + 3] {
        clock.set(now);
        let busy = world.execute(REQUEST_2, resume(&world, &operation_id));
        assert_refused(&world, REQUEST_2, &busy, Outcome::Error, ResultCode::Busy);
        assert_eq!(busy.failure_class(), Some(FailureClass::Transient));
        // The same resume is what to send again.
        assert_eq!(recovery_actions(&busy), ["request.retry"]);
        assert_eq!(busy.recovery[0].arguments["request_id"], REQUEST_2);
        assert_eq!(stored(&world, &operation_id), before);
    }

    // Only a strictly older heartbeat can be reclaimed by that same request.
    clock.set(HEARTBEAT + 4);
    let resumed = world.execute(REQUEST_2, resume(&world, &operation_id));
    assert_eq!(
        (resumed.outcome, resumed.code, resumed.failure_class()),
        (Outcome::Success, ResultCode::Ok, None)
    );
    assert_eq!(resumed.effects, current());
    assert_eq!(resumed.request_id.as_deref(), Some(REQUEST_2));
    assert_eq!(resumed.operation_id, None);
    assert_eq!(resumed.data, None);
    assert!(resumed.recovery.is_empty());
    let after = stored(&world, &operation_id);
    assert_eq!(after.0, "completed");
    assert_eq!(after.1, before.1);
    assert_eq!(after.3, before.3 + 1);
    assert_eq!(
        world.journal_row(&operation_id),
        JournalRow::Final {
            kind: FinalKind::Completed,
            owes_work: false,
            checkpointed: true,
        }
    );
    assert_eq!(world.pending_journal_rows(), 0);
    let record = world.record(REQUEST_2).expect("the resume's record");
    assert_eq!(record.state, RequestState::Finished);
    assert_eq!(record.target, operation_id);
    assert!(record.operations.is_empty());
}

#[test]
fn a_resume_does_nothing_on_a_journal_row_it_cannot_read() {
    let (world, _token, owed) = save_owing_its_hand_off();
    let operation_id = operation_of(&owed);
    let (_, _, observed_at, _) = stored(&world, &operation_id);
    // No state of a local operation has this form.
    set_state(&world, &operation_id, "Not A State", observed_at);
    let before = stored(&world, &operation_id);

    let unreadable = world.execute(REQUEST_2, resume(&world, &operation_id));
    assert_refused(
        &world,
        REQUEST_2,
        &unreadable,
        Outcome::Error,
        ResultCode::InternalError,
    );
    assert!(unreadable.recovery.is_empty());
    assert_eq!(stored(&world, &operation_id), before);
    assert_eq!(
        world.record(REQUEST_1).unwrap().state,
        RequestState::Accepted
    );

    // Put back, so that the world's own scans read the journal.
    set_state(&world, &operation_id, "failed", observed_at);
}

#[test]
fn a_resume_that_died_before_its_hand_off_is_taken_up_by_the_same_request() {
    let (mut world, _token, owed) = save_owing_its_hand_off();
    let operation_id = operation_of(&owed);
    world.service =
        FailOnce::at(FailurePoint::BeforeRequestDomainCall).open_service(world.data.path());
    let before = stored(&world, &operation_id);

    let died = world.execute(REQUEST_2, resume(&world, &operation_id));
    assert_eq!(died.code, ResultCode::InternalError);
    assert_eq!(stored(&world, &operation_id), before);
    let record = world.record(REQUEST_2).expect("the record stays");
    assert_eq!((record.state, record.attempt), (RequestState::Accepted, 1));

    world.reopen();
    let resumed = world.execute(REQUEST_2, resume(&world, &operation_id));
    assert_eq!(
        (resumed.outcome, resumed.code),
        (Outcome::Success, ResultCode::Ok)
    );
    assert_eq!(resumed.effects, current());
    assert_eq!(world.pending_journal_rows(), 0);
    let record = world.record(REQUEST_2).unwrap();
    assert_eq!((record.state, record.attempt), (RequestState::Finished, 2));
}

#[test]
fn a_resume_whose_answer_was_lost_finds_the_operation_ended_and_is_a_no_op() {
    let (mut world, _token, owed) = save_owing_its_hand_off();
    let operation_id = operation_of(&owed);
    world.service =
        FailOnce::at(FailurePoint::BeforeRequestSettlement).open_service(world.data.path());

    let lost = world.execute(REQUEST_2, resume(&world, &operation_id));
    assert_eq!(lost.code, ResultCode::InternalError);
    // The hand-off ran, and nothing was recorded of the request's end.
    assert_eq!(world.pending_journal_rows(), 0);
    assert_eq!(
        world.record(REQUEST_2).unwrap().state,
        RequestState::Accepted
    );
    let row = stored(&world, &operation_id);

    world.reopen();
    // The row does not say whose call completed it: nothing is claimed.
    let found = world.execute(REQUEST_2, resume(&world, &operation_id));
    assert_eq!(
        (found.outcome, found.code),
        (Outcome::Noop, ResultCode::AlreadyApplied)
    );
    assert_eq!(found.effects, Effects::not_requested());
    assert_eq!(stored(&world, &operation_id), row);
    assert_eq!(
        world.record(REQUEST_2).unwrap().state,
        RequestState::Finished
    );
    assert_eq!(
        world.execute(REQUEST_2, resume(&world, &operation_id)),
        found
    );
}

#[test]
fn a_resume_entered_again_on_an_operation_it_cannot_resume_leaves_no_record() {
    let (mut world, _token, owed) = save_owing_its_hand_off();
    let operation_id = operation_of(&owed);
    world.service =
        FailOnce::at(FailurePoint::BeforeRequestDomainCall).open_service(world.data.path());
    let died = world.execute(REQUEST_2, resume(&world, &operation_id));
    assert_eq!(died.code, ResultCode::InternalError);
    assert!(world.record(REQUEST_2).is_some());
    world.reopen();
    // The operation was abandoned meanwhile.
    world
        .service
        .abandon_operation(AbandonOperationRequest {
            root: world.root.clone(),
            operation_id: OperationId::parse(&operation_id).unwrap(),
            expected: None,
        })
        .unwrap();
    let before = stored(&world, &operation_id);

    let refused = world.execute(REQUEST_2, resume(&world, &operation_id));
    assert_refused(
        &world,
        REQUEST_2,
        &refused,
        Outcome::Blocked,
        ResultCode::ExternalChange,
    );
    assert_eq!(stored(&world, &operation_id), before);
    // Its ID is free: the same ID is a new request.
    let unknown = world.execute(REQUEST_2, resume(&world, UNKNOWN));
    assert_eq!(unknown.code, ResultCode::OperationNotFound);
}

#[test]
fn a_resume_reports_that_it_looks_at_the_operation_and_then_indexes() {
    let (world, _token, owed) = save_owing_its_hand_off();
    let operation_id = operation_of(&owed);
    let mut events = Events::default();
    let resumed = world.service.execute(
        MutationCall {
            request_id: RequestId::parse(REQUEST_2).unwrap(),
            confirmation: None,
            mutation: resume(&world, &operation_id),
        },
        &mut SessionCredentials::new(NoPassphrase),
        &mut events,
        &CancellationToken::new(),
    );
    assert_eq!(resumed.outcome, Outcome::Success);
    assert_eq!(
        events.0.iter().map(|event| event.stage).collect::<Vec<_>>(),
        [
            ProgressStage::Accepted,
            ProgressStage::Observing,
            ProgressStage::Indexing
        ]
    );
    for event in &events.0 {
        assert_eq!(event.request_id, REQUEST_2);
        assert_eq!(event.command, "operation resume");
        // The request has no operation of its own.
        assert_eq!(event.operation_id, None);
        assert_eq!(event.scope, resumed.scope);
        assert_eq!(event.effects, Effects::not_requested());
    }

    // Refused before it is accepted: nothing is reported.
    let mut events = Events::default();
    let unknown = world.service.execute(
        MutationCall {
            request_id: RequestId::parse(REQUEST_3).unwrap(),
            confirmation: None,
            mutation: resume(&world, UNKNOWN),
        },
        &mut SessionCredentials::new(NoPassphrase),
        &mut events,
        &CancellationToken::new(),
    );
    assert_eq!(unknown.code, ResultCode::OperationNotFound);
    assert!(events.0.is_empty());
}

#[test]
fn a_resume_cancelled_before_it_is_accepted_does_nothing() {
    let (world, _token, owed) = save_owing_its_hand_off();
    let operation_id = operation_of(&owed);
    let before = stored(&world, &operation_id);
    let cancel = CancellationToken::new();
    cancel.cancel();
    let cancelled = mutation::execute_cancellable(
        &world.service,
        REQUEST_2,
        resume(&world, &operation_id),
        &cancel,
    );
    assert_refused(
        &world,
        REQUEST_2,
        &cancelled,
        Outcome::Cancelled,
        ResultCode::Cancelled,
    );
    assert_eq!(stored(&world, &operation_id), before);
}

#[test]
fn a_resume_presenting_a_confirmation_is_not_confirmable() {
    let (world, _token, owed) = save_owing_its_hand_off();
    let operation_id = operation_of(&owed);
    let before = stored(&world, &operation_id);
    let refused = mutation::execute_confirmed(
        &world.service,
        REQUEST_2,
        "01ARZ3NDEKTSV4RRFFQ69G5FN1",
        resume(&world, &operation_id),
    );
    assert_refused(
        &world,
        REQUEST_2,
        &refused,
        Outcome::Error,
        ResultCode::NotConfirmable,
    );
    assert_eq!(stored(&world, &operation_id), before);
    // And `prepare` gives no preview of it.
    let prepared = world
        .service
        .prepare(&resume(&world, &operation_id))
        .previewed();
    assert_eq!(prepared.code, ResultCode::NotConfirmable);
}

// The remote journal, with rows no call here can leave: what a resume
// makes of each without a server. A synchronization it takes up is in
// the test target `mutation_remote`.

/// A remote row as the journal stores what a call changes of it.
type StoredRemote = (String, i64, i64, i64, Option<String>);

fn stored_remote(world: &World, operation_id: &str) -> StoredRemote {
    items::index(world.data.path())
        .query_row(
            "SELECT phase, updated_at, owner_epoch, cancel_requested, sync_checkpoint
               FROM remote_operation_records WHERE operation_ulid = ?1",
            [operation_id],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                ))
            },
        )
        .unwrap()
}

fn set_remote(world: &World, operation_id: &str, assignments: &str) {
    items::index(world.data.path())
        .execute_batch(&format!(
            "UPDATE remote_operation_records SET {assignments}
              WHERE operation_ulid = '{operation_id}'"
        ))
        .unwrap();
}

/// A synchronization of the primary branch in `phase`.
fn insert_synchronization(world: &World, operation_id: &str, phase: &str) {
    operations::insert_remote_synchronization(
        world.data.path(),
        operation_id,
        None,
        phase,
        Some("before_fetch"),
        None,
    );
}

fn remote_world() -> World {
    let world = World::new();
    operations::configure_remote(world.data.path());
    world
}

#[test]
fn a_resume_of_a_remote_operation_that_has_ended_is_a_no_op() {
    let world = remote_world();
    insert_synchronization(&world, OPERATION_A, "completed");
    insert_synchronization(&world, OPERATION_B, "cancelled");
    operations::insert_remote_poll(
        world.data.path(),
        OPERATION_C,
        "completed",
        Some("after_batch_commit"),
        Some("completed"),
    );
    for operation_id in [OPERATION_A, OPERATION_B, OPERATION_C] {
        let before = stored_remote(&world, operation_id);
        let noop = world.execute(REQUEST_1, resume(&world, operation_id));
        assert_refused(
            &world,
            REQUEST_1,
            &noop,
            Outcome::Noop,
            ResultCode::AlreadyApplied,
        );
        assert!(noop.recovery.is_empty(), "{operation_id}");
        assert_eq!(
            stored_remote(&world, operation_id),
            before,
            "{operation_id}"
        );
    }
}

/// A synchronization cancelled after a restart recorded its reconciliation
/// as owed is still listed, and nothing resumes it: the repository is what
/// is looked at, and its abandon is the way out. Confirmed, the abandon
/// lets the reconciliation go, and the operation is then one that has
/// ended.
#[test]
fn a_resume_of_a_cancelled_synchronization_that_left_work_says_to_look_at_the_repository() {
    let world = remote_world();
    insert_synchronization(&world, OPERATION_A, "cancelled");
    set_remote(&world, OPERATION_A, "reconciliation_required = 1");
    let before = stored_remote(&world, OPERATION_A);

    let left = world.execute(REQUEST_1, resume(&world, OPERATION_A));
    assert_refused(
        &world,
        REQUEST_1,
        &left,
        Outcome::Blocked,
        ResultCode::RecoveryRequired,
    );
    assert_eq!(
        recovery_actions(&left),
        ["repo.inspect", "operation.abandon"]
    );
    assert_eq!(left.recovery[1].operation_id.as_deref(), Some(OPERATION_A));
    assert_eq!(stored_remote(&world, OPERATION_A), before);

    let abandon = || {
        Mutation::OperationAbandon(manyhands::repository::OperationAbandonInput {
            root: world.root.clone(),
            operation_id: OperationId::parse(OPERATION_A).unwrap(),
        })
    };
    let previewed = crate::support::confirmation::prepare_with(&world.service, &abandon());
    assert_eq!(previewed.code, ResultCode::Ok, "{}", previewed.message);
    let confirmation = previewed.data.expect("a preview").confirmation_id;
    let abandoned =
        mutation::execute_confirmed(&world.service, REQUEST_2, &confirmation, abandon());
    assert_eq!(abandoned.code, ResultCode::Ok, "{}", abandoned.message);
    let reconciliation: i64 = items::index(world.data.path())
        .query_row(
            "SELECT reconciliation_required FROM remote_operation_records WHERE operation_ulid = ?1",
            [OPERATION_A],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(reconciliation, 0);
    let ended = world.execute(REQUEST_3, resume(&world, OPERATION_A));
    assert_eq!(ended.code, ResultCode::AlreadyApplied, "{}", ended.message);
}

/// The record of the synchronization that holds `operation_id`,
/// accepted and not finished.
fn accept_synchronization(world: &World, request_id: &str, operation_id: &str) {
    use manyhands::repository::{
        OperationFamily,
        request_store::{DigestSalt, IntentDigest, NewRequest, RequestOperation, ScopeKey},
    };
    let scope = ScopeKey::for_repository(&world.root).unwrap();
    let request_id = RequestId::parse(request_id).unwrap();
    world
        .service
        .insert_request(&NewRequest {
            request_id,
            intent_digest: IntentDigest::builder(
                DigestSalt::Request(request_id),
                "repo sync",
                &scope,
                "",
            )
            .finish(),
            scope,
            command: "repo sync".to_owned(),
            target: String::new(),
            confirmation: None,
            base_ref: Some("refs/heads/main".to_owned()),
            base_oid: Some(world.primary_head()),
            expected_digest: None,
            operations: vec![RequestOperation {
                family: OperationFamily::Remote,
                operation_id: OperationId::parse(operation_id).unwrap(),
            }],
        })
        .unwrap();
}

#[test]
fn a_resume_of_a_fenced_synchronization_is_not_taken_up_and_names_its_request() {
    let world = remote_world();
    insert_synchronization(&world, OPERATION_A, "interrupted");
    // The remote's endpoints or the selected key changed since it began.
    items::index(world.data.path())
        .execute_batch(
            "UPDATE remote_polling_state
                SET configuration_generation = configuration_generation + 1",
        )
        .unwrap();
    let before = stored_remote(&world, OPERATION_A);

    // No unfinished record holds it: there is no request that could go
    // on, and the answer does not say one must be sent. It says what
    // the row is, as the request that began it was told.
    let unowned = world.execute(REQUEST_2, resume(&world, OPERATION_A));
    assert_refused(
        &world,
        REQUEST_2,
        &unowned,
        Outcome::Blocked,
        ResultCode::ExternalChange,
    );
    assert!(unowned.recovery.is_empty());
    assert_eq!(stored_remote(&world, OPERATION_A), before);

    // Its own request, sent again, is what is given its final answer.
    accept_synchronization(&world, REQUEST_1, OPERATION_A);
    let refused = world.execute(REQUEST_2, resume(&world, OPERATION_A));
    assert_refused(
        &world,
        REQUEST_2,
        &refused,
        Outcome::Blocked,
        ResultCode::OriginalRequestRequired,
    );
    assert_eq!(recovery_actions(&refused), ["request.retry"]);
    assert_eq!(refused.recovery[0].arguments["request_id"], REQUEST_1);
    assert_eq!(stored_remote(&world, OPERATION_A), before);
    assert_eq!(
        world.record(REQUEST_1).unwrap().state,
        RequestState::Accepted
    );
}

/// The synchronization a comment's binding keeps is taken up by the
/// comment's own retry, which first proves that the branch still holds
/// the comment and may merge. A resume of it is that retry (R-20): it
/// publishes the comment under the synchronization's ID, and never takes
/// the branch up as a plain synchronization, which could publish a branch
/// the comment was missing from. Here no publication remote is configured
/// and no server runs, so the publication goes no further than the
/// synchronization's refusal: the answer is the comment's, its
/// publication pending on its synchronization, and nothing of the row
/// changes. `mutation_remote`'s `c4_resume_comment_publication` publishes
/// one. The list and `operation show` offer Resume for it, as they do for
/// the same row with no binding.
#[test]
fn a_resume_of_a_comment_s_synchronization_is_the_comment_s_publication() {
    use manyhands::repository::{
        AuthoringKind, CommentAddInput, CommentPendingReason, OperationNextAction,
    };
    use manyhands::results::PublicationEffect;
    let world = remote_world();
    // A comment checkpointed, which no publication remote published.
    let added = world.execute(
        REQUEST_2,
        Mutation::CommentAdd(CommentAddInput {
            root: world.root.clone(),
            kind: AuthoringKind::Ticket,
            id: items::item_id(TICKET_A),
            comment_id: items::item_id(items::COMMENT_A),
            parent_id: None,
            body: "A comment whose publication a resume takes up.\n".to_owned(),
            created_by: None,
            metadata: Default::default(),
        }),
    );
    assert_eq!(added.code, ResultCode::Ok, "{}", added.message);
    let Some(MutationDataDto::Comment(comment)) = added.data.as_ref() else {
        panic!("a comment's data");
    };
    let synchronization = comment.synchronization_id.clone();
    // Its synchronization stopped, and so did one of the same branch that
    // no binding keeps.
    for operation_id in [synchronization.as_str(), OPERATION_C] {
        operations::insert_remote_synchronization(
            world.data.path(),
            operation_id,
            Some(("ticket", TICKET_A)),
            "interrupted",
            Some("before_fetch"),
            None,
        );
    }
    let before = stored_remote(&world, &synchronization);
    let repo = world.service.resolve_repository(&world.root).unwrap();
    let next_action = |operation_id: &str| {
        let shown = world
            .service
            .show_operation(&repo, OperationId::parse(operation_id).unwrap())
            .unwrap();
        let listed = world
            .service
            .list_operations(&repo)
            .unwrap()
            .items
            .into_iter()
            .find(|operation| operation.operation_id.as_deref() == Some(operation_id))
            .expect("a synchronization that stopped is listed");
        assert_eq!(listed, shown);
        shown.next_action
    };

    assert_eq!(
        next_action(&synchronization),
        Some(OperationNextAction::Resume)
    );
    // The same row with no binding is one a resume goes on with.
    assert_eq!(next_action(OPERATION_C), Some(OperationNextAction::Resume));

    let pending = world.execute(REQUEST_1, resume(&world, &synchronization));
    assert_eq!(pending.command, "operation resume");
    assert_eq!(
        (pending.outcome, pending.code),
        (Outcome::Blocked, ResultCode::RecoveryRequired),
        "{pending:?}"
    );
    // The comment's publication: it writes and commits nothing.
    assert_eq!(
        pending.effects,
        Effects {
            publication: PublicationEffect::Pending,
            ..Effects::not_requested()
        }
    );
    let Some(MutationDataDto::Comment(data)) = pending.data.as_ref() else {
        panic!("a comment's data: {pending:?}");
    };
    assert_eq!(data.synchronization_id, synchronization);
    assert_eq!(data.comment_id, items::COMMENT_A);
    assert_eq!(data.publication, PublicationEffect::Pending);
    assert_eq!(
        data.pending_reason,
        Some(CommentPendingReason::Synchronization)
    );
    assert_eq!(pending.operation_id, None);
    assert!(world.record(REQUEST_1).is_none(), "a request record");
    // Both synchronizations that stopped are offered their way on and their
    // way out, as every pending operation no process works under is.
    assert_eq!(
        recovery_actions(&pending),
        [
            "operation.resume",
            "operation.resume",
            "repo.inspect",
            "operation.abandon",
            "operation.abandon"
        ]
    );
    let named = |at: usize| pending.recovery[at].operation_id.as_deref();
    assert_eq!(
        [named(0), named(1), named(3), named(4)],
        [
            Some(synchronization.as_str()),
            Some(OPERATION_C),
            Some(synchronization.as_str()),
            Some(OPERATION_C)
        ]
    );
    assert_eq!(stored_remote(&world, &synchronization), before);
}

#[test]
fn a_resume_of_a_poll_that_has_not_ended_is_not_taken_up() {
    let world = remote_world();
    operations::insert_remote_poll(world.data.path(), OPERATION_A, "interrupted", None, None);
    let before = stored_remote(&world, OPERATION_A);

    let refused = world.execute(REQUEST_1, resume(&world, OPERATION_A));
    // No accepted record holds this poll, and nothing takes one up under its
    // ID: the ID is not one this command is for. A record that holds it is
    // named, in the row below.
    assert_refused(
        &world,
        REQUEST_1,
        &refused,
        Outcome::Error,
        ResultCode::InvalidInput,
    );
    assert!(refused.recovery.is_empty());
    assert_eq!(stored_remote(&world, OPERATION_A), before);
}

/// E-10: what a request record holds is named, a poll's as any other's.
#[test]
fn a_resume_of_a_poll_an_accepted_request_holds_names_that_request() {
    let world = remote_world();
    operations::insert_remote_poll(world.data.path(), OPERATION_A, "interrupted", None, None);
    let before = stored_remote(&world, OPERATION_A);
    let holder = RequestId::parse(REQUEST_2).unwrap();
    let scope = ScopeKey::for_repository(&world.root).unwrap();
    world
        .service
        .insert_request(&NewRequest {
            request_id: holder,
            command: "poll once".to_owned(),
            target: OPERATION_A.to_owned(),
            intent_digest: IntentDigest::builder(
                DigestSalt::Request(holder),
                "poll once",
                &scope,
                OPERATION_A,
            )
            .finish(),
            scope,
            confirmation: None,
            base_ref: None,
            base_oid: None,
            expected_digest: None,
            operations: vec![RequestOperation {
                family: OperationFamily::Remote,
                operation_id: OperationId::parse(OPERATION_A).unwrap(),
            }],
        })
        .unwrap();

    let refused = world.execute(REQUEST_1, resume(&world, OPERATION_A));
    assert_refused(
        &world,
        REQUEST_1,
        &refused,
        Outcome::Blocked,
        ResultCode::OriginalRequestRequired,
    );
    assert_eq!(recovery_actions(&refused), ["request.retry"]);
    assert!(
        refused.recovery[0]
            .arguments
            .values()
            .any(|value| value == REQUEST_2),
        "names the request: {:?}",
        refused.recovery
    );
    assert_eq!(stored_remote(&world, OPERATION_A), before);
}

#[test]
fn a_resume_does_not_take_up_promotion_through_an_invalidated_local_hand_off() {
    let world = remote_world();
    items::index(world.data.path())
        .execute(
            "INSERT INTO remote_operation_records (
                 repository_id, operation_ulid, configuration_generation, remote_name,
                 primary_branch, primary_ref, primary_tracking_ref, context_ref,
                 context_tracking_ref, kind, item_id, local_branch, action, priority,
                 phase, created_at, updated_at
             ) SELECT id, ?1, 0, 'origin', 'main', 'refs/heads/main',
                      'refs/remotes/origin/main', ?2, ?3, 'document', ?4, ?5,
                      'promote', 'manual', 'interrupted', ?6, ?6 FROM repositories",
            rusqlite::params![
                OPERATION_A,
                format!("refs/heads/manyhands/document/{TICKET_A}"),
                format!("refs/remotes/origin/manyhands/document/{TICKET_A}"),
                TICKET_A,
                format!("manyhands/document/{TICKET_A}"),
                operations::STORED_AT,
            ],
        )
        .unwrap();
    operations::insert_local(
        world.data.path(),
        Some(OPERATION_A),
        "refresh",
        "index_invalidated",
        Some("authoritative_observed"),
    );
    let before = stored_remote(&world, OPERATION_A);
    let local = stored(&world, OPERATION_A);

    let refused = world.execute(REQUEST_1, resume(&world, OPERATION_A));
    assert_refused(
        &world,
        REQUEST_1,
        &refused,
        Outcome::Error,
        ResultCode::InvalidInput,
    );
    assert!(refused.recovery.is_empty());
    assert_eq!(stored_remote(&world, OPERATION_A), before);
    assert_eq!(stored(&world, OPERATION_A), local);
}

#[test]
fn a_resume_does_nothing_on_a_remote_row_it_cannot_read() {
    let world = remote_world();
    // No item has this ID.
    operations::insert_remote_synchronization(
        world.data.path(),
        OPERATION_A,
        Some(("ticket", "not-an-item")),
        "interrupted",
        Some("before_fetch"),
        None,
    );
    let before = stored_remote(&world, OPERATION_A);

    let unreadable = world.execute(REQUEST_1, resume(&world, OPERATION_A));
    assert_refused(
        &world,
        REQUEST_1,
        &unreadable,
        Outcome::Error,
        ResultCode::InternalError,
    );
    assert!(unreadable.recovery.is_empty());
    assert_eq!(stored_remote(&world, OPERATION_A), before);
}

#[test]
fn a_resume_of_another_repository_s_operation_is_not_found() {
    let world = remote_world();
    insert_synchronization(&world, OPERATION_A, "interrupted");
    let before = stored_remote(&world, OPERATION_A);
    // A directory that is no repository of the journal's.
    let elsewhere = tempfile::tempdir().unwrap();

    let unknown = world.execute(REQUEST_1, resume_in(elsewhere.path(), OPERATION_A));
    assert_eq!(
        (unknown.outcome, unknown.code),
        (Outcome::Error, ResultCode::OperationNotFound)
    );
    assert!(world.record(REQUEST_1).is_none());
    assert_eq!(stored_remote(&world, OPERATION_A), before);
}

/// The review's I2. A pending local row no request record holds: there
/// is no request to send again, and the answer does not say there is.
/// The repository is what is looked at, and the row is offered to be
/// abandoned, which is the way out and which succeeds.
#[test]
fn a_resume_of_a_pending_local_row_no_request_holds_offers_its_abandon() {
    use manyhands::repository::OperationAbandonInput;

    let world = World::new();
    operations::insert_local(
        world.data.path(),
        Some(OPERATION_A),
        "save_ticket",
        "worktree_observed",
        Some("worktree_observed"),
    );
    let before = stored(&world, OPERATION_A);

    let refused = world.execute(REQUEST_1, resume(&world, OPERATION_A));
    assert_refused(
        &world,
        REQUEST_1,
        &refused,
        Outcome::Blocked,
        ResultCode::RecoveryRequired,
    );
    assert_eq!(
        recovery_actions(&refused),
        ["repo.inspect", "operation.abandon"]
    );
    for action in &refused.recovery {
        assert_eq!(
            action.arguments.get("root").and_then(|root| root.as_str()),
            world.root.to_str()
        );
    }
    assert_eq!(
        refused.recovery[1].operation_id.as_deref(),
        Some(OPERATION_A)
    );
    assert_eq!(stored(&world, OPERATION_A), before);

    // The offered abandon, taken, closes the row.
    let abandon = || {
        Mutation::OperationAbandon(OperationAbandonInput {
            root: world.root.clone(),
            operation_id: OperationId::parse(OPERATION_A).unwrap(),
        })
    };
    let preview = world.service.prepare(&abandon()).previewed();
    assert_eq!(preview.outcome, Outcome::Success);
    let confirmation = preview.data.unwrap().confirmation_id;
    let abandoned =
        mutation::execute_confirmed(&world.service, REQUEST_2, &confirmation, abandon());
    assert_eq!(abandoned.outcome, Outcome::Success);
    assert_eq!(world.pending_journal_rows(), 0);
    // And the row, abandoned, is then refused as one.
    let after = world.execute(REQUEST_1, resume(&world, OPERATION_A));
    assert_eq!(after.code, ResultCode::ExternalChange);
}

/// The same for a key operation no request record holds: the answer
/// does not say a request must be sent again.
#[test]
fn a_resume_of_a_pending_key_operation_no_request_holds_names_no_request() {
    let world = World::new();
    operations::insert_key_material(world.data.path(), OPERATION_A, "generate", "reserved", None);

    let refused = world.execute(REQUEST_1, resume(&world, OPERATION_A));
    assert_refused(
        &world,
        REQUEST_1,
        &refused,
        Outcome::Blocked,
        ResultCode::RecoveryRequired,
    );
    assert_eq!(recovery_actions(&refused), ["repo.inspect"]);
}

/// A save that committed and owes its index hand-off stands in the way
/// of every other request of its item; another item's request goes on, and
/// so does a request on the whole repository, such as a remote's addition
/// (Table B). A request it refuses is offered the resume of that operation,
/// which finishes it, before the abandon, which gives it up; and it is not
/// offered the save's own request, which is another caller's to send.
#[test]
fn a_request_refused_for_a_hand_off_another_request_owes_is_offered_its_resume_first() {
    let (world, _token, owed) = save_owing_its_hand_off();
    let operation_id = operation_of(&owed);

    let other_item = world.execute(REQUEST_3, world.create(mutation::TICKET_NEW));
    assert_eq!(
        (other_item.outcome, other_item.code),
        (Outcome::Success, ResultCode::Ok),
        "{other_item:?}"
    );
    let whole = world.execute(REMOTE_REQUEST, probe_remote(&world));
    assert_eq!(
        (whole.outcome, whole.code),
        (Outcome::Success, ResultCode::Ok),
        "{whole:?}"
    );
    assert!(whole.recovery.is_empty());
    assert_eq!(world.pending_journal_rows(), 1);

    // A request of its own item is refused for it: a save of the ticket as
    // the remote's refresh indexed it.
    let token = world.token(TICKET_A);
    let later = || {
        let mut input = world.save_input(TICKET_A, &token);
        input.draft = World::draft("A later title", "A later body.\n");
        Mutation::TicketSave(input)
    };
    let blocked = world.execute(REQUEST_2, later());
    assert_eq!(
        (blocked.outcome, blocked.code),
        (Outcome::Blocked, ResultCode::RecoveryRequired)
    );
    assert_eq!(
        recovery_actions(&blocked),
        [
            "operation.resume",
            "repo.inspect",
            "operation.show",
            "operation.abandon"
        ]
    );
    for action in [
        &blocked.recovery[0],
        &blocked.recovery[2],
        &blocked.recovery[3],
    ] {
        assert_eq!(action.operation_id.as_deref(), Some(operation_id.as_str()));
    }
    assert!(world.record(REQUEST_2).is_none());

    // The offered resume, taken, runs the hand-off.
    let resumed = world.execute(RESUME_REQUEST, resume(&world, &operation_id));
    assert_eq!(
        (resumed.outcome, resumed.code),
        (Outcome::Success, ResultCode::Ok)
    );
    assert_eq!(resumed.effects, current());
    assert_eq!(world.pending_journal_rows(), 0);

    // And the request that was refused, sent again, succeeds.
    let saved = world.execute(REQUEST_2, later());
    assert_eq!(
        (saved.outcome, saved.code),
        (Outcome::Success, ResultCode::Ok),
        "{saved:?}"
    );
    assert!(saved.recovery.is_empty());
}

/// Names `pid` on this host as the holder of the local row `operation_id`,
/// with the request and command that began it.
fn held_by(world: &World, operation_id: &str, pid: i64) {
    let host = manyhands::repository::this_host();
    operations::attribute_local(
        world.data.path(),
        operation_id,
        &operations::Attribution {
            request: Some(REQUEST_1),
            command: Some("ticket save"),
            author: Some("Ada <ada@example.com>"),
            host: Some(&host),
            pid: Some(pid),
            started_at: Some(operations::STORED_AT),
        },
        None,
    );
}

/// The service of `world`, asking `table` whether a process exists.
fn probing(world: &mut World, table: Vec<u32>) {
    world.service = manyhands::repository::RepositoryService::open_at(world.data.path())
        .unwrap()
        .with_process_probe_for_testing(std::sync::Arc::new(operations::ProcessTable(table)));
}

/// A pid the process table of `probing` holds, and one it does not.
const LIVE_PID: u32 = 4242;
const DEAD_PID: u32 = 4243;

/// A writer held off by the repository's lease, whose holder has no row, is
/// not told that a row of another process is its holder. The row here is
/// one a call left pending, by an error after a durable effect, for
/// `operation resume`, and its process, a long-lived application's, goes on:
/// by the rule an operation read judges with it reads live whenever the
/// lease is held, and it is not untouched, so it is not named for a lease it
/// does not hold. A row the same process touched a moment ago, which a call
/// at work does as it goes, is named, as ordinary writers are
/// (`a_second_writer_held_off_by_the_lease_waits_for_the_live_peer_and_names_it`).
#[cfg(unix)]
#[test]
fn a_row_left_pending_by_a_live_process_is_not_named_the_holder_of_a_lease_it_does_not_hold() {
    use manyhands::repository::{LeaseKind, RepositoryService};

    let (mut world, _token, owed) = save_owing_its_hand_off();
    let operation_id = operation_of(&owed);
    held_by(&world, &operation_id, i64::from(LIVE_PID));
    let clock = mutation::StepClock::new();
    world.service = RepositoryService::open_at(world.data.path())
        .unwrap()
        .with_process_probe_for_testing(std::sync::Arc::new(operations::ProcessTable(vec![
            LIVE_PID,
        ])))
        .with_clock_for_testing(clock.clone())
        .with_sleeper_for_testing(clock.clone())
        .with_wait_policy_for_testing(mutation::SHORT_WAIT)
        .with_lease_wait_for_testing(std::time::Duration::ZERO)
        .with_index_lock_wait_for_testing(std::time::Duration::ZERO);
    let lease = RepositoryService::hold_lease_for_testing(
        &world.root,
        world.data.path(),
        LeaseKind::Repository,
    )
    .unwrap();

    // Untouched for an hour by the service's clock.
    set_state(
        &world,
        &operation_id,
        "created",
        mutation::STEP_CLOCK_START - 3600,
    );
    let left = world.execute(REQUEST_2, world.create(mutation::TICKET_NEW));
    assert_eq!(left.code, ResultCode::Busy, "{left:?}");
    assert_eq!(
        serde_json::to_value(&left).unwrap()["data"],
        serde_json::json!({"reason": "repository_lease"}),
    );
    assert_eq!(clock.slept(), 0, "a row not at work is not waited for");

    // Touched just now: a call at work, by the same evidence.
    set_state(&world, &operation_id, "created", mutation::STEP_CLOCK_START);
    let named = world.execute(REQUEST_2, world.create(mutation::TICKET_NEW));
    assert_eq!(named.code, ResultCode::Busy, "{named:?}");
    let blocker = serde_json::to_value(&named).unwrap()["data"]["blocker"].clone();
    assert_eq!(blocker["operation_id"], operation_id.as_str());
    assert_eq!(clock.slept(), 5);
    drop(lease);
}

/// A row in the way whose holder is gone is not waited for: the request is
/// refused `recovery_required` at once, naming the operation and its
/// holder, with the ways on and out a stale row has always been offered,
/// and `operation.show` for the operation. No row is begun for it.
#[test]
fn a_stale_row_answers_recovery_required_naming_the_operation() {
    let (mut world, token, owed) = save_owing_its_hand_off();
    let operation_id = operation_of(&owed);
    held_by(&world, &operation_id, i64::from(DEAD_PID));
    let clock = mutation::StepClock::new();
    world.service = manyhands::repository::RepositoryService::open_at(world.data.path())
        .unwrap()
        .with_process_probe_for_testing(std::sync::Arc::new(operations::ProcessTable(vec![
            LIVE_PID,
        ])))
        .with_sleeper_for_testing(clock.clone());

    // A request of the row's own item: the row is in its way.
    let blocked = world.execute(REQUEST_2, world.save(TICKET_A, &token));
    assert_eq!(
        (blocked.outcome, blocked.code),
        (Outcome::Blocked, ResultCode::RecoveryRequired)
    );
    assert_eq!(
        recovery_actions(&blocked),
        [
            "operation.resume",
            "repo.inspect",
            "operation.show",
            "operation.abandon"
        ]
    );
    assert_eq!(
        blocked.recovery[2].operation_id.as_deref(),
        Some(operation_id.as_str())
    );
    let data = serde_json::to_value(&blocked).unwrap()["data"].clone();
    crate::support::schema::check_published("blocked.schema.json", &data).unwrap();
    let host = manyhands::repository::this_host();
    assert_eq!(
        data,
        serde_json::json!({
            "blocker": {
                "operation_id": operation_id,
                "family": "local",
                "action": "save_ticket",
                "item_id": TICKET_A,
                "request_id": REQUEST_1,
                "author": "Ada <ada@example.com>",
                "host": host,
                "pid": DEAD_PID,
                "started_at": operations::STORED_AT_TEXT,
                "live": false,
            }
        })
    );
    assert_eq!(clock.slept(), 0, "a stale row is not waited for");
    assert!(world.record(REQUEST_2).is_none());
    assert_eq!(world.pending_journal_rows(), 1);
}

/// A resume of an operation whose holder, another process, still works is
/// refused `busy`, naming it, and takes nothing up: the row is as it was.
/// Once the holder is gone the same operation is resumed as before.
#[test]
fn resume_of_a_live_owned_row_is_refused_with_the_blocker() {
    let (mut world, _token, owed) = save_owing_its_hand_off();
    let operation_id = operation_of(&owed);
    // Another process of this host indexes under the row: it claimed it,
    // and its heartbeat is fresh.
    held_by(&world, &operation_id, i64::from(LIVE_PID));
    let now = time::OffsetDateTime::now_utc().unix_timestamp();
    set_state(&world, &operation_id, "indexing", now);
    probing(&mut world, vec![LIVE_PID]);
    let before = stored(&world, &operation_id);

    let refused = world.execute(REQUEST_3, resume(&world, &operation_id));
    assert_eq!(
        (refused.outcome, refused.code, refused.failure_class()),
        (
            Outcome::Error,
            ResultCode::Busy,
            Some(FailureClass::Transient)
        )
    );
    assert_eq!(refused.effects, Effects::not_requested());
    assert_eq!(
        recovery_actions(&refused),
        ["request.retry", "operation.show"]
    );
    let mut golden = serde_json::to_value(&refused).unwrap();
    let blocker = &mut golden["data"]["blocker"];
    assert_eq!(blocker["operation_id"], operation_id.as_str());
    assert_eq!(blocker["pid"], LIVE_PID);
    assert_eq!(blocker["live"], true);
    // The host is this machine's, and is replaced in the golden alone: a
    // short name could stand anywhere in the envelope.
    assert_eq!(blocker["host"], manyhands::repository::this_host());
    blocker["host"] = "<this-host>".into();
    mutation::assert_contract_at(
        "operation_resume_busy_blocked",
        world.root.to_str().unwrap(),
        Some("blocked.schema.json"),
        &[(operation_id.as_str(), "<blocker>")],
        &golden,
    );
    assert_eq!(stored(&world, &operation_id), before);
    assert!(world.record(REQUEST_3).is_none());

    // The holder is gone, and so, a moment later, is its heartbeat: the
    // resume takes the row up.
    probing(&mut world, Vec::new());
    set_state(&world, &operation_id, "indexing", operations::STORED_AT);
    let resumed = world.execute(REQUEST_3, resume(&world, &operation_id));
    assert_eq!(
        (resumed.outcome, resumed.code),
        (Outcome::Success, ResultCode::Ok)
    );
    assert_eq!(world.pending_journal_rows(), 0);
}

/// A resume of an operation whose row cannot be read, to say whose it is,
/// does not go ahead: it is `busy`, and nothing is recorded or run. The
/// row is damaged here only where the resume's own reading of it does not
/// look: the item it names is no ID.
#[test]
fn resume_of_a_row_that_cannot_be_read_is_refused_and_runs_nothing() {
    let (world, _token, owed) = save_owing_its_hand_off();
    let operation_id = operation_of(&owed);
    let damage = |item: &str| {
        let changed = items::index(world.data.path())
            .execute(
                "UPDATE operation_records SET item_id = ?2 WHERE operation_ulid = ?1",
                [operation_id.as_str(), item],
            )
            .unwrap();
        assert_eq!(changed, 1);
    };
    damage("not-an-item");
    let before = stored(&world, &operation_id);

    let refused = world.execute(REQUEST_3, resume(&world, &operation_id));
    assert_eq!(
        (refused.outcome, refused.code, refused.failure_class()),
        (
            Outcome::Error,
            ResultCode::Busy,
            Some(FailureClass::Transient)
        )
    );
    assert_eq!(refused.effects, Effects::not_requested());
    assert_eq!(refused.data, None);
    assert_eq!(recovery_actions(&refused), ["request.retry"]);
    assert_eq!(stored(&world, &operation_id), before);
    assert!(world.record(REQUEST_3).is_none());

    // Readable again, it is taken up.
    damage(TICKET_A);
    let resumed = world.execute(REQUEST_3, resume(&world, &operation_id));
    assert_eq!(
        (resumed.outcome, resumed.code),
        (Outcome::Success, ResultCode::Ok)
    );
}

/// The row of `operation resume` in the conformance table: the resume
/// of the hand-off a save owes.
pub(crate) const CONFORMANCE: [Row; 1] = [Row::new(
    "operation resume",
    false,
    "operation_not_found",
    |rule| {
        let (world, _token, owed) = save_owing_its_hand_off();
        let operation_id = operation_of(&owed);
        mutation::drive_plain(
            &world.service,
            world.data.path(),
            &|ask| match ask {
                Ask::Same | Ask::Unconsented => resume(&world, &operation_id),
                // Another operation, and one no journal holds.
                Ask::Changed | Ask::Refused => resume(&world, UNKNOWN),
            },
            rule,
        );
        Ok(())
    },
)];
