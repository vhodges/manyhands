//! `agent add`, `agent save`, `queue add` and `queue save`: one commit of
//! one definition file, journalled so that the same request sent again
//! finishes a write that stopped (Cycle 04 K-8, design Part D).
//!
//! This file holds the four commands' conformance rows, the outcomes of
//! the stopped-write table that need the boundary's record (W8, and
//! `operation resume` leaving W2, W4 and W5 to their request, decision 14),
//! and the refusals the boundary itself makes before it accepts one.

use manyhands::{
    repository::{
        FailurePoint, LifecycleLeasePhase, Mutation, OperationResumeInput, RequestState,
        request_store::JournalRow,
    },
    results::{DiscoveryEffect, Effects, FailureClass, Outcome, ResultCode, WriteEffect},
};

use crate::support::{
    FailOnce,
    conformance::{Ask, Row},
    mutation::{self, PULL_REQUEST_CONFIGURATION, REQUEST_1, REQUEST_2, World},
};

const OTHER_OWNER: &str = "Bob <b@x.io>";
const THIRD_OWNER: &str = "Carol <c@x.io>";

fn world() -> World {
    World::with_definitions(|data| manyhands::repository::RepositoryService::open_at(data).unwrap())
}

/// Every commit above `since` on primary, newest first.
fn commits_above(world: &World, since: git2::Oid) -> Vec<git2::Oid> {
    let repository = git2::Repository::open(&world.root).unwrap();
    let mut walk = repository.revwalk().unwrap();
    walk.push_head().unwrap();
    walk.hide(since).unwrap();
    walk.map(Result::unwrap).collect()
}

/// The rows of the four definition writes in the conformance table. A
/// request that is refused for its form leaves no record, as one refused
/// for the mode of the repository does.
pub(crate) const CONFORMANCE: [Row; 4] = [
    Row::new("agent add", false, "invalid_input", |rule| {
        let world = world();
        mutation::drive_plain(
            &world.service,
            world.data.path(),
            &|ask| match ask {
                Ask::Same | Ask::Unconsented => world.agent_add("b", "Work on it.\n"),
                Ask::Changed => world.agent_add("b", "Work on something else.\n"),
                // Not a name an agent can have.
                Ask::Refused => world.agent_add("Not A Name", "Work on it.\n"),
            },
            rule,
        );
        Ok(())
    }),
    Row::new("agent save", false, "invalid_input", |rule| {
        let world = world();
        let observation = World::agent_a_observation();
        mutation::drive_plain(
            &world.service,
            world.data.path(),
            &|ask| match ask {
                Ask::Same | Ask::Unconsented => world.agent_save(&observation, "Work harder.\n"),
                Ask::Changed => world.agent_save(&observation, "Work less.\n"),
                // Not a name an agent can have.
                Ask::Refused => match world.agent_save(&observation, "Work harder.\n") {
                    Mutation::AgentSave(mut input) => {
                        input.name = "Not A Name".to_owned();
                        Mutation::AgentSave(input)
                    }
                    _ => unreachable!(),
                },
            },
            rule,
        );
        Ok(())
    }),
    Row::new("queue add", false, "invalid_input", |rule| {
        let world = world();
        mutation::drive_plain(
            &world.service,
            world.data.path(),
            &|ask| match ask {
                Ask::Same | Ask::Unconsented => world.queue_add("docs", OTHER_OWNER),
                Ask::Changed => world.queue_add("docs", THIRD_OWNER),
                // Not an identity.
                Ask::Refused => world.queue_add("docs", "nobody"),
            },
            rule,
        );
        Ok(())
    }),
    Row::new("queue save", false, "invalid_input", |rule| {
        let world = world();
        mutation::drive_plain(
            &world.service,
            world.data.path(),
            &|ask| match ask {
                Ask::Same | Ask::Unconsented => world.queue_save("build", OTHER_OWNER),
                Ask::Changed => world.queue_save("build", THIRD_OWNER),
                // Not an identity.
                Ask::Refused => world.queue_save("build", "nobody"),
            },
            rule,
        );
        Ok(())
    }),
];

/// A repository that works by pull requests refuses a write before it is
/// accepted: the answer is blocked, nothing is recorded, written or
/// committed, and the same request meets the same refusal.
#[test]
fn a_pull_request_repository_refuses_before_acceptance() {
    let world = world();
    let tip = World::commit_configuration_as_another(&world.root, PULL_REQUEST_CONFIGURATION);
    for mutation in [
        world.agent_add("b", "Work on it.\n"),
        world.agent_save(&World::agent_a_observation(), "Work harder.\n"),
        world.queue_add("docs", OTHER_OWNER),
        world.queue_save("build", OTHER_OWNER),
    ] {
        let command = mutation.command();
        let refused = world.execute(REQUEST_1, mutation);
        assert_eq!(
            (refused.outcome, refused.code, refused.failure_class()),
            (
                Outcome::Blocked,
                ResultCode::PullRequestMode,
                Some(FailureClass::Blocked)
            ),
            "{command}"
        );
        assert_eq!(refused.effects, Effects::not_requested(), "{command}");
        assert!(refused.data.is_none(), "{command}");
        assert!(world.record(REQUEST_1).is_none(), "{command}: a record");
        assert_eq!(world.pending_journal_rows(), 0, "{command}");
    }
    assert_eq!(world.primary_head(), tip);
}

/// W8, and what `operation resume` does with a write stopped at W2 (after
/// its intent), W4 (after its commit, before the step that records it) and
/// W5 (after that step): it answers `original_request_required` and leaves
/// the write to its request (decision 14), which finishes it with one
/// commit, whatever the process was doing when it stopped. A request that
/// finished is answered again byte for byte.
#[test]
fn a_stopped_write_is_left_to_its_request_by_resume_and_finished_by_it() {
    for (label, point, committed) in [
        ("W2", FailurePoint::AfterDefinitionIntent, false),
        ("W4", FailurePoint::AfterDefinitionCommit, true),
        ("W5", FailurePoint::AfterDefinitionCommitted, true),
    ] {
        let mut world = World::with_definitions(|data| FailOnce::at(point).open_service(data));
        let before = world.primary_head();
        let stopped = world.execute(REQUEST_1, world.agent_add("b", "Work on it.\n"));
        assert_eq!(stopped.code, ResultCode::InternalError, "{label}");
        assert_eq!(
            commits_above(&world, before).len(),
            usize::from(committed),
            "{label}"
        );
        let record = world.record(REQUEST_1).expect("the record stays");
        assert_eq!(record.state, RequestState::Accepted, "{label}");
        assert_eq!(world.pending_journal_rows(), 1, "{label}");
        let operation = record.operations[0].operation_id;
        assert!(
            matches!(
                world.journal_row(&operation.to_string()),
                JournalRow::Pending(_)
            ),
            "{label}"
        );

        // A resume leaves the write to its request.
        let resumed = world.execute(
            REQUEST_2,
            Mutation::OperationResume(OperationResumeInput {
                root: world.root.clone(),
                operation_id: operation,
            }),
        );
        assert_eq!(resumed.code, ResultCode::OriginalRequestRequired, "{label}");
        assert_eq!(world.pending_journal_rows(), 1, "{label}");
        assert_eq!(
            commits_above(&world, before).len(),
            usize::from(committed),
            "{label}"
        );

        // The same request, in a process that was not stopped, finishes it.
        world.reopen();
        let finished = world.execute(REQUEST_1, world.agent_add("b", "Work on it.\n"));
        assert_eq!(
            (finished.outcome, finished.code),
            (Outcome::Success, ResultCode::Ok),
            "{label}: {finished:?}"
        );
        assert_eq!(finished.effects.write, WriteEffect::Written, "{label}");
        assert_eq!(
            finished.effects.discovery,
            DiscoveryEffect::Current,
            "{label}"
        );
        assert_eq!(commits_above(&world, before).len(), 1, "{label}");
        assert_eq!(
            finished.effects.commit_oid.as_deref(),
            Some(world.primary_head().to_string().as_str()),
            "{label}"
        );
        assert_eq!(world.pending_journal_rows(), 0, "{label}");
        assert_eq!(
            world.record(REQUEST_1).unwrap().state,
            RequestState::Finished,
            "{label}"
        );
        assert!(
            world.root.join(".manyhands/factory/agents/b.md").is_file(),
            "{label}: the working tree holds the file"
        );

        // W8: sent again, a finished request is answered as it was.
        let again = world.execute(REQUEST_1, world.agent_add("b", "Work on it.\n"));
        assert_eq!(again, finished, "{label}");
        assert_eq!(commits_above(&world, before).len(), 1, "{label}");
    }
}

/// A second write of what a first one wrote changes nothing: the answer is
/// `already_applied`, with no commit, and the request is finished all the
/// same.
#[test]
fn a_write_that_changes_nothing_is_already_applied() {
    let world = world();
    let before = world.primary_head();
    // The owner `build` has.
    let same = world.execute(
        REQUEST_1,
        world.queue_save("build", mutation::DEFINITION_OWNER),
    );
    assert_eq!(
        (same.outcome, same.code),
        (Outcome::Noop, ResultCode::AlreadyApplied),
        "{same:?}"
    );
    assert_eq!(same.effects.commit_oid, None);
    assert_eq!(world.primary_head(), before);
    assert_eq!(world.pending_journal_rows(), 0);
    assert_eq!(
        world.record(REQUEST_1).unwrap().state,
        RequestState::Finished
    );
}

/// Moves the primary under a write by a commit of another writer's, which
/// changes nothing a write reads.
fn move_primary(world: &World) -> git2::Oid {
    let configuration = std::fs::read_to_string(world.root.join(".manyhands/config.toml")).unwrap();
    World::commit_configuration_as_another(&world.root, &configuration)
}

/// A write that the repository moved under is refused as `external_change`,
/// and that ends the operation (ruling 6-12): the request is finished with
/// the answer, which the same request is given again byte for byte, nothing
/// is left pending and nothing of the write is in the repository. The first
/// run meets a tip that is not the one it was accepted at (the primary moved
/// before the lease), its commit is refused for the same reason (W7), and a
/// retry of a stopped write meets it after the intent (W3).
#[test]
fn a_write_the_repository_moved_under_is_refused_and_kept() {
    for label in ["first run", "W7", "W3"] {
        let mut world = World::with_definitions(|data| match label {
            "W3" => FailOnce::at(FailurePoint::AfterDefinitionIntent).open_service(data),
            _ => manyhands::repository::RepositoryService::open_at(data).unwrap(),
        });
        let moved = std::sync::Arc::new(std::sync::Mutex::new(None));
        let phase = match label {
            "first run" => Some(LifecycleLeasePhase::DefinitionWriteBegun),
            "W7" => Some(LifecycleLeasePhase::DefinitionWriteBeforeCommit),
            _ => None,
        };
        if let Some(phase) = phase {
            let (root, moved) = (world.root.clone(), moved.clone());
            world
                .service
                .set_lifecycle_lease_hook_for_testing(phase, move || {
                    let configuration =
                        std::fs::read_to_string(root.join(".manyhands/config.toml")).unwrap();
                    *moved.lock().unwrap() = Some(World::commit_configuration_as_another(
                        &root,
                        &configuration,
                    ));
                });
        }
        let write = |world: &World| world.agent_add("b", "Work on it.\n");
        let first = world.execute(REQUEST_1, write(&world));
        let foreign = if label == "W3" {
            assert_eq!(first.code, ResultCode::InternalError, "{label}");
            let foreign = move_primary(&world);
            world.reopen();
            foreign
        } else {
            moved.lock().unwrap().expect("the primary moved")
        };
        let refused = if label == "W3" {
            world.execute(REQUEST_1, write(&world))
        } else {
            first
        };
        assert_eq!(
            (refused.outcome, refused.code),
            (Outcome::Blocked, ResultCode::ExternalChange),
            "{label}: {refused:?}"
        );
        assert_eq!(refused.effects, Effects::not_requested(), "{label}");
        assert_eq!(
            world.primary_head(),
            foreign,
            "{label}: nothing was committed"
        );
        assert!(
            !world.root.join(".manyhands/factory/agents/b.md").exists(),
            "{label}"
        );
        assert_eq!(world.pending_journal_rows(), 0, "{label}");
        assert_eq!(
            world.record(REQUEST_1).unwrap().state,
            RequestState::Finished,
            "{label}"
        );
        assert_eq!(world.execute(REQUEST_1, write(&world)), refused, "{label}");
    }
}

/// A write whose index hand-off is owed keeps its record. When another call
/// completes the hand-off, the write stands: sent again with another branch
/// checked out, the request is not finished with `wrong_branch` as a refused
/// write is, since its commit is in the primary.
#[test]
fn a_write_whose_hand_off_another_call_finished_is_not_finished_as_refused() {
    let mut world = world();
    world.service =
        FailOnce::at(FailurePoint::BeforeIndexTransactionCommit).open_service(world.data.path());
    let write = |world: &World| world.agent_add("b", "Work on it.\n");
    let owed = world.execute(REQUEST_1, write(&world));
    assert_eq!(owed.code, ResultCode::DiscoveryPending, "{owed:?}");
    let commit = world.primary_head();
    let operation = world.record(REQUEST_1).unwrap().operations[0].operation_id;
    world.reopen();
    // Another call finishes the owed hand-off.
    let resumed = world.execute(
        REQUEST_2,
        Mutation::OperationResume(OperationResumeInput {
            root: world.root.clone(),
            operation_id: operation,
        }),
    );
    assert_eq!(resumed.outcome, Outcome::Success, "{resumed:?}");
    assert_eq!(world.pending_journal_rows(), 0);
    // The primary is not checked out when the request is sent again.
    let repository = git2::Repository::open(&world.root).unwrap();
    let head = repository.head().unwrap().peel_to_commit().unwrap();
    repository.branch("other", &head, false).unwrap();
    repository.set_head("refs/heads/other").unwrap();
    let again = world.execute(REQUEST_1, write(&world));
    assert_eq!(again.code, ResultCode::WrongBranch, "{again:?}");
    assert_eq!(world.primary_head(), commit);
    assert_ne!(
        world.record(REQUEST_1).map(|record| record.state),
        Some(RequestState::Finished),
        "the write stands: its record is not finished with the refusal"
    );
}
