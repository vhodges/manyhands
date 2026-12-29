//! The give-up of a pending conflict: the states table of the design, each
//! checked against the worktree, the index, the merge state, the step, the row
//! and the repository's hold.

use super::*;
use crate::repository::remote::give_up::{
    ConflictGiveUpOutcome, ConflictGiveUpPreview, ConflictGiveUpRefusal, GiveUpWorktree,
};

const BASE: &str = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Document\"\n---\n\nbase\n";

fn files() -> Vec<(&'static str, String, String, String)> {
    vec![
        (
            "docs/document.md",
            BASE.to_owned(),
            BASE.replace("base", "local"),
            BASE.replace("base", "incoming"),
        ),
        // The merge takes this one cleanly, and stages it.
        (
            "notes/merged.txt",
            "one\n".to_owned(),
            "one\n".to_owned(),
            "two\n".to_owned(),
        ),
    ]
}

fn borrowed<'a>(
    files: &'a [(&'static str, String, String, String)],
) -> Vec<(&'static str, &'a str, &'a str, &'a str)> {
    files
        .iter()
        .map(|(path, base, local, incoming)| {
            (*path, base.as_str(), local.as_str(), incoming.as_str())
        })
        .collect()
}

fn pending(db: &rusqlite::Connection) -> bool {
    db.query_row(
        "SELECT EXISTS(SELECT 1 FROM remote_integration_steps step JOIN remote_operation_records operation ON operation.id=step.operation_record_id WHERE step.phase='conflict_pending' AND NOT EXISTS(SELECT 1 FROM remote_conflict_give_ups g WHERE g.operation_ulid=operation.operation_ulid))",
        [],
        |row| row.get(0),
    )
    .unwrap()
}

/// What each case does to the conflict before it is given up.
#[derive(Clone, Copy, Debug)]
enum Before {
    Nothing,
    EditConflictedPath,
    UntrackedFile,
    AbortWithGit,
    ResolutionPrepared,
    NotRecorded,
}

#[test]
fn giving_up_a_pending_conflict_by_state() {
    use Before::*;
    // (before, refusal, worktree)
    let cases: [(
        Before,
        Option<ConflictGiveUpRefusal>,
        Option<GiveUpWorktree>,
    ); 6] = [
        (Nothing, None, Some(GiveUpWorktree::Restore)),
        (AbortWithGit, None, Some(GiveUpWorktree::AlreadyClean)),
        (
            EditConflictedPath,
            Some(ConflictGiveUpRefusal::WorktreeChanged(vec![
                "docs/document.md".into(),
            ])),
            None,
        ),
        (
            UntrackedFile,
            Some(ConflictGiveUpRefusal::WorktreeChanged(vec![
                "scratch.txt".into(),
            ])),
            None,
        ),
        (
            ResolutionPrepared,
            Some(ConflictGiveUpRefusal::ResolutionInProgress),
            None,
        ),
        (NotRecorded, None, Some(GiveUpWorktree::Restore)),
    ];
    for (before, refusal, worktree) in cases {
        let files = files();
        let (root, data, service, operation, local, _incoming) = match before {
            NotRecorded => resolution_fixture(&borrowed(&files)),
            _ => recorded_resolution_fixture(&borrowed(&files)),
        };
        let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
        let repository = git2::Repository::open(root.path()).unwrap();
        match before {
            Nothing | NotRecorded => {}
            EditConflictedPath => {
                fs::write(root.path().join("docs/document.md"), "mine\n").unwrap();
            }
            UntrackedFile => fs::write(root.path().join("scratch.txt"), "x\n").unwrap(),
            AbortWithGit => {
                repository
                    .reset(
                        repository.find_commit(local).unwrap().as_object(),
                        git2::ResetType::Hard,
                        None,
                    )
                    .unwrap();
                repository.cleanup_state().unwrap();
            }
            ResolutionPrepared => {
                db.execute(
                    "UPDATE remote_integration_steps SET phase='resolution_prepared'",
                    [],
                )
                .unwrap();
            }
        }
        assert!(
            pending(&db) || matches!(before, ResolutionPrepared),
            "{before:?}"
        );
        let resolved = service.resolve_repository(root.path()).unwrap();
        let plan = match service
            .preview_conflict_give_up(&resolved, operation)
            .unwrap()
        {
            ConflictGiveUpPreview::Ready(plan) => {
                assert_eq!(refusal, None, "{before:?}");
                plan
            }
            ConflictGiveUpPreview::Refused(found) => {
                assert_eq!(Some(found), refusal, "{before:?}");
                // A refusal changes nothing.
                assert!(
                    pending(&db) || matches!(before, ResolutionPrepared),
                    "{before:?}"
                );
                let confirmed = service
                    .give_up_conflict(&resolved, operation, None, &OperationId::new().to_string())
                    .unwrap();
                assert!(
                    matches!(confirmed, ConflictGiveUpOutcome::Refused(_)),
                    "{before:?}"
                );
                continue;
            }
        };
        assert_eq!(Some(plan.standing.worktree), worktree, "{before:?}");
        if plan.standing.worktree == GiveUpWorktree::Restore {
            let named = plan
                .paths
                .iter()
                .map(|path| (path.display_path.as_str(), path.conflicted))
                .collect::<Vec<_>>();
            assert_eq!(
                named,
                vec![("docs/document.md", true), ("notes/merged.txt", false)]
            );
        }
        // Another synchronization is held while the conflict is pending.
        let plan_remote = RemoteRefPlan::from_configuration("origin", "main").unwrap();
        let target = RemoteOperationTarget::for_primary_synchronization(&plan_remote);
        assert!(matches!(
            service
                .reserve_remote_operation(root.path(), OperationId::new(), &target)
                .unwrap(),
            RemoteReservationOutcome::Busy
        ));
        let request = OperationId::new().to_string();
        let outcome = service
            .give_up_conflict(&resolved, operation, Some(&plan.standing), &request)
            .unwrap();
        assert!(
            matches!(outcome, ConflictGiveUpOutcome::GivenUp(_)),
            "{before:?}"
        );
        // The worktree is the item's last commit, the merge state is gone.
        let repository = git2::Repository::open(root.path()).unwrap();
        assert!(!repository.index().unwrap().has_conflicts(), "{before:?}");
        assert!(!sync::merge_metadata_present(&repository), "{before:?}");
        assert_eq!(
            repository.head().unwrap().target(),
            Some(local),
            "{before:?}"
        );
        assert!(repository.statuses(None).unwrap().is_empty(), "{before:?}");
        assert_eq!(
            fs::read_to_string(root.path().join("docs/document.md")).unwrap(),
            BASE.replace("base", "local"),
            "{before:?}"
        );
        assert_eq!(
            fs::read_to_string(root.path().join("notes/merged.txt")).unwrap(),
            "one\n",
            "{before:?}"
        );
        // The step keeps its phase, and its record says it was given up.
        assert_eq!(
            db.query_row("SELECT phase FROM remote_integration_steps", [], |row| {
                row.get::<_, String>(0)
            })
            .unwrap(),
            "conflict_pending"
        );
        assert_eq!(
            db.query_row(
                "SELECT request_ulid FROM remote_conflict_give_ups",
                [],
                |row| row.get::<_, String>(0)
            )
            .unwrap(),
            request
        );
        assert_eq!(
            db.query_row(
                "SELECT phase FROM remote_operation_records WHERE operation_ulid=?1",
                [operation.to_string()],
                |row| row.get::<_, String>(0)
            )
            .unwrap(),
            "cancelled"
        );
        assert!(!pending(&db));
        assert!(!state::has_pending_conflict(&db, 1).unwrap());
        // The repository is no longer held.
        assert!(matches!(
            service
                .reserve_remote_operation(root.path(), OperationId::new(), &target)
                .unwrap(),
            RemoteReservationOutcome::Reserved(_)
        ));
        // Sending it again finds nothing pending.
        assert!(matches!(
            service
                .give_up_conflict(&resolved, operation, None, &request)
                .unwrap(),
            ConflictGiveUpOutcome::Refused(ConflictGiveUpRefusal::NotAConflict)
        ));
    }
}

/// A resume after `git merge --abort` finds nothing it can finish. It no longer
/// leaves the row `reconciling` and holding the repository with no next
/// action: the row is `interrupted`, with the way out in its detail, and the
/// conflict can be given up.
#[test]
fn a_resume_after_an_aborted_merge_leaves_the_conflict_to_give_up() {
    let files = files();
    let (root, data, service, operation, local, _incoming) =
        recorded_resolution_fixture(&borrowed(&files));
    let repository = git2::Repository::open(root.path()).unwrap();
    repository
        .reset(
            repository.find_commit(local).unwrap().as_object(),
            git2::ResetType::Hard,
            None,
        )
        .unwrap();
    repository.cleanup_state().unwrap();
    let mut retry = request(root.path());
    retry.operation_id = operation;
    retry.restart = true;
    let stopped = RepositoryService::open_at(data.path())
        .unwrap()
        .synchronize_remote(retry, &mut SessionCredentials::new(NoPrompt));
    assert!(
        matches!(stopped, Err(SynchronizationError::RecoveryRequired)),
        "{stopped:?}"
    );
    let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
    assert_eq!(
        db.query_row(
            "SELECT phase FROM remote_operation_records WHERE operation_ulid=?1",
            [operation.to_string()],
            |row| row.get::<_, String>(0)
        )
        .unwrap(),
        "interrupted"
    );
    let detail: String = db
        .query_row(
            "SELECT detail FROM remote_operation_failure_details WHERE operation_ulid=?1",
            [operation.to_string()],
            |row| row.get(0),
        )
        .unwrap();
    assert!(detail.contains("conflict abandon"), "{detail}");
    let resolved = service.resolve_repository(root.path()).unwrap();
    let outcome = service
        .give_up_conflict(&resolved, operation, None, &OperationId::new().to_string())
        .unwrap();
    assert!(
        matches!(outcome, ConflictGiveUpOutcome::GivenUp(_)),
        "{outcome:?}"
    );
    assert!(!pending(&db));
}

/// The verb, through the mutation boundary: a preview that names the paths
/// the merge wrote and what it will do, a confirmed request that gives the
/// conflict up, and the same request again, which answers what it answered.
#[test]
fn the_verb_previews_confirms_and_answers_the_same_request_again() {
    use crate::repository::{
        CancellationToken, ConfirmationId, MutationCall, MutationDataDto, NoProgress,
        PreviewDetailsDto, PreviewEffect, RequestId,
    };
    let files = files();
    let (root, data, service, operation, local, _incoming) =
        recorded_resolution_fixture(&borrowed(&files));
    let input = || {
        crate::repository::Mutation::ConflictAbandon(crate::repository::ConflictAbandonInput {
            root: root.path().to_owned(),
            operation_id: operation,
        })
    };
    let prepared = service.prepare(&input());
    assert_eq!(prepared.code, crate::results::ResultCode::Ok);
    let preview = prepared
        .data
        .as_ref()
        .and_then(|data| data.preview())
        .unwrap();
    assert_eq!(preview.command, "conflict abandon");
    assert_eq!(
        preview
            .effects
            .iter()
            .map(|effect| effect.effect)
            .collect::<Vec<_>>(),
        vec![
            PreviewEffect::WorktreeRestored,
            PreviewEffect::ConflictClosed
        ]
    );
    let PreviewDetailsDto::ConflictAbandon(details) = &preview.details else {
        panic!("{:?}", preview.details)
    };
    assert_eq!(details.operation_id, operation.to_string());
    assert_eq!(details.worktree, ".");
    assert!(details.worktree_restored && details.files_changed);
    assert_eq!(
        details
            .paths
            .iter()
            .map(|path| (path.path.as_str(), path.conflicted))
            .collect::<Vec<_>>(),
        vec![("docs/document.md", true), ("notes/merged.txt", false)]
    );
    let confirmation = ConfirmationId::parse(&preview.confirmation_id).unwrap();
    let request = RequestId::new();
    let run = |confirmation| {
        service.execute(
            MutationCall {
                request_id: request,
                confirmation,
                mutation: input(),
            },
            &mut SessionCredentials::new(NoPrompt),
            &mut NoProgress,
            &CancellationToken::new(),
        )
    };
    // Without a confirmation the command does nothing.
    let refused = service.execute(
        MutationCall {
            request_id: RequestId::new(),
            confirmation: None,
            mutation: input(),
        },
        &mut SessionCredentials::new(NoPrompt),
        &mut NoProgress,
        &CancellationToken::new(),
    );
    assert_eq!(
        refused.code,
        crate::results::ResultCode::ConfirmationRequired
    );
    let done = run(Some(confirmation));
    assert_eq!(done.code, crate::results::ResultCode::Ok, "{done:?}");
    let Some(MutationDataDto::Operation(answer)) = &done.data else {
        panic!("{:?}", done.data)
    };
    assert_eq!(answer.operation_id, operation.to_string());
    assert_eq!(answer.state, "cancelled");
    assert_eq!(answer.step.as_deref(), Some("conflict_given_up"));
    assert_eq!(answer.paths.len(), 2);
    let repository = git2::Repository::open(root.path()).unwrap();
    assert_eq!(repository.head().unwrap().target(), Some(local));
    assert!(repository.statuses(None).unwrap().is_empty());
    // The same request again is answered from its record.
    let again = run(None);
    assert_eq!(again.code, crate::results::ResultCode::Ok);
    assert_eq!(again.data, done.data);
    let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
    assert!(!pending(&db));
}

/// A pending conflict is named where it holds the repository: the
/// synchronization is found for a `busy`, and `operation list` shows it as a
/// conflict, until it is given up.
#[test]
fn a_pending_conflict_is_named_until_it_is_given_up() {
    let files = files();
    let (root, _data, service, operation, _local, _incoming) =
        recorded_resolution_fixture(&borrowed(&files));
    let root_text = root.path().to_str().unwrap();
    let resolved = service.resolve_repository(root.path()).unwrap();
    let listed = |service: &RepositoryService| {
        service
            .list_operations(&resolved)
            .unwrap()
            .items
            .into_iter()
            .find(|item| item.operation_id.as_deref() == Some(&operation.to_string()))
            .map(|item| (item.state, item.failure_code))
    };
    assert_eq!(
        service.pending_conflict_operation(root_text),
        Some(operation)
    );
    assert_eq!(
        listed(&service),
        Some((
            "interrupted".to_owned(),
            Some(crate::results::OperationFailureCode::ConflictPending)
        ))
    );
    let outcome = service
        .give_up_conflict(&resolved, operation, None, &OperationId::new().to_string())
        .unwrap();
    assert!(matches!(outcome, ConflictGiveUpOutcome::GivenUp(_)));
    assert_eq!(service.pending_conflict_operation(root_text), None);
    // Ended: it is not a conflict any more, whatever else it is listed as.
    assert!(listed(&service).is_none_or(
        |(_, code)| code != Some(crate::results::OperationFailureCode::ConflictPending)
    ));
}

/// A given-up conflict is finished for every reader: another synchronization
/// restarted after it, which the conflict held, is no longer refused on its
/// account.
#[test]
fn a_restart_of_another_synchronization_passes_a_given_up_conflict() {
    let files = files();
    let (root, _data, service, operation, _local, _incoming) =
        recorded_resolution_fixture(&borrowed(&files));
    let resolved = service.resolve_repository(root.path()).unwrap();
    let plan_remote = RemoteRefPlan::from_configuration("origin", "main").unwrap();
    let target = RemoteOperationTarget::for_primary_synchronization(&plan_remote);
    let other = OperationId::new();
    let outcome = service
        .give_up_conflict(&resolved, operation, None, &OperationId::new().to_string())
        .unwrap();
    assert!(matches!(outcome, ConflictGiveUpOutcome::GivenUp(_)));
    assert!(matches!(
        service
            .reserve_remote_operation(root.path(), other, &target)
            .unwrap(),
        RemoteReservationOutcome::Reserved(_)
    ));
    assert!(matches!(
        service
            .restart_remote_synchronization(root.path(), other, &target)
            .unwrap(),
        RemoteReservationOutcome::Reserved(_)
    ));
}

/// A resolution that was prepared and then aborted or committed with Git is
/// given up as a conflict is, and the step then reads as finished.
#[test]
fn a_prepared_resolution_aborted_with_git_is_given_up() {
    for phase in ["resolution_prepared", "commit_prepared"] {
        let files = files();
        let (root, data, service, operation, local, _incoming) =
            recorded_resolution_fixture(&borrowed(&files));
        let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
        db.execute(
            "UPDATE remote_integration_steps SET phase=?1,candidate_oid=?2",
            rusqlite::params![phase, local.to_string()],
        )
        .unwrap();
        let repository = git2::Repository::open(root.path()).unwrap();
        repository
            .reset(
                repository.find_commit(local).unwrap().as_object(),
                git2::ResetType::Hard,
                None,
            )
            .unwrap();
        repository.cleanup_state().unwrap();
        let resolved = service.resolve_repository(root.path()).unwrap();
        let outcome = service
            .give_up_conflict(&resolved, operation, None, &OperationId::new().to_string())
            .unwrap();
        assert!(
            matches!(outcome, ConflictGiveUpOutcome::GivenUp(_)),
            "{phase}"
        );
        let record = state::read_operation(&db, 1, operation).unwrap().unwrap();
        assert_eq!(record.phase, RemoteOperationPhase::Cancelled, "{phase}");
        assert!(
            !reservation::retains_promotion_child(&db, &record).unwrap(),
            "{phase}"
        );
        assert!(
            !state::has_pending_context_conflict(&db, 1, "document", "01ARZ3NDEKTSV4RRFFQ69G5FAV")
                .unwrap()
        );
        assert!(
            service
                .pending_conflict_operation(root.path().to_str().unwrap())
                .is_none()
        );
    }
}

/// A process lost between installing the merge and recording anything of it
/// leaves the step `applying` with neither the merge metadata nor the written
/// paths recorded. That conflict is proven by recomputation and given up; with
/// the merge aborted by Git, or never installed, the give-up closes it
/// touching no file. The give-up never reads the configuration, so a changed
/// one does not matter.
#[test]
fn an_installed_but_unrecorded_conflict_is_given_up() {
    #[derive(Clone, Copy, Debug)]
    enum Crash {
        Installed,
        Edited,
        #[cfg(unix)]
        LinkedToTheSameBytes,
        AbortedWithGit,
    }
    for crash in [
        Crash::Installed,
        Crash::Edited,
        #[cfg(unix)]
        Crash::LinkedToTheSameBytes,
        Crash::AbortedWithGit,
    ] {
        let files = files();
        let (root, data, service, operation, local, _incoming) =
            resolution_fixture(&borrowed(&files));
        let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
        db.execute(
            "UPDATE remote_integration_steps SET phase='applying',conflict_digest=NULL",
            [],
        )
        .unwrap();
        let repository = git2::Repository::open(root.path()).unwrap();
        match crash {
            Crash::Installed => {}
            Crash::Edited => fs::write(root.path().join("docs/document.md"), "mine\n").unwrap(),
            #[cfg(unix)]
            Crash::LinkedToTheSameBytes => {
                let path = root.path().join("docs/document.md");
                let outside = data.path().join("outside.md");
                fs::copy(&path, &outside).unwrap();
                fs::remove_file(&path).unwrap();
                std::os::unix::fs::symlink(&outside, &path).unwrap();
            }
            Crash::AbortedWithGit => {
                repository
                    .reset(
                        repository.find_commit(local).unwrap().as_object(),
                        git2::ResetType::Hard,
                        None,
                    )
                    .unwrap();
                repository.cleanup_state().unwrap();
            }
        }
        let resolved = service.resolve_repository(root.path()).unwrap();
        let outcome = service
            .give_up_conflict(&resolved, operation, None, &OperationId::new().to_string())
            .unwrap();
        #[cfg(unix)]
        if matches!(crash, Crash::LinkedToTheSameBytes) {
            assert!(
                matches!(outcome, ConflictGiveUpOutcome::Refused(_)),
                "{crash:?}: {outcome:?}"
            );
            let path = root.path().join("docs/document.md");
            assert!(fs::symlink_metadata(&path).unwrap().is_symlink());
            let repository = git2::Repository::open(root.path()).unwrap();
            assert!(repository.index().unwrap().has_conflicts());
            assert!(sync::merge_metadata_present(&repository));
            continue;
        }
        if matches!(crash, Crash::Edited) {
            assert!(
                matches!(
                    outcome,
                    ConflictGiveUpOutcome::Refused(ConflictGiveUpRefusal::WorktreeChanged(_))
                        | ConflictGiveUpOutcome::Refused(ConflictGiveUpRefusal::Unproven)
                ),
                "{crash:?}: {outcome:?}"
            );
            assert_eq!(
                fs::read_to_string(root.path().join("docs/document.md")).unwrap(),
                "mine\n"
            );
            continue;
        }
        assert!(
            matches!(outcome, ConflictGiveUpOutcome::GivenUp(_)),
            "{crash:?}: {outcome:?}"
        );
        let repository = git2::Repository::open(root.path()).unwrap();
        assert!(!repository.index().unwrap().has_conflicts());
        assert!(!sync::merge_metadata_present(&repository));
        assert!(repository.statuses(None).unwrap().is_empty());
        let record = state::read_operation(&db, 1, operation).unwrap().unwrap();
        assert_eq!(record.phase, RemoteOperationPhase::Cancelled);
        assert!(!reservation::retains_promotion_child(&db, &record).unwrap());
    }
}

/// A restart that takes the row after the give-up judged the conflict and
/// before it writes anything is met by a refusal that changed nothing in Git.
#[test]
fn a_row_taken_after_the_judgement_leaves_git_untouched() {
    let files = files();
    let (root, data, service, operation, _local, _incoming) =
        recorded_resolution_fixture(&borrowed(&files));
    let resolved = service.resolve_repository(root.path()).unwrap();
    let image = |root: &std::path::Path| {
        let repository = git2::Repository::open(root).unwrap();
        (
            repository.head().unwrap().target(),
            fs::read(root.join("docs/document.md")).unwrap(),
            fs::read(repository.path().join("MERGE_HEAD")).unwrap(),
            fs::read(repository.path().join("index")).unwrap(),
        )
    };
    let before = image(root.path());
    let registry = data.path().join(REGISTRY_FILE);
    super::super::give_up::AFTER_JUDGED_HOOK
        .lock()
        .unwrap()
        .push((
            resolved.root().to_owned(),
            Box::new(move || {
                rusqlite::Connection::open(registry)
                    .unwrap()
                    .execute(
                        "UPDATE remote_operation_records SET owner_epoch=owner_epoch+1",
                        [],
                    )
                    .unwrap();
            }),
        ));
    let outcome = service
        .give_up_conflict(&resolved, operation, None, &OperationId::new().to_string())
        .unwrap();
    assert!(
        matches!(outcome, ConflictGiveUpOutcome::Changed),
        "{outcome:?}"
    );
    assert_eq!(image(root.path()), before);
    let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
    assert!(pending(&db));
    assert_eq!(
        db.query_row("SELECT COUNT(*) FROM remote_conflict_give_ups", [], |row| {
            row.get::<_, i64>(0)
        })
        .unwrap(),
        0
    );
}
