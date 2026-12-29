//! A pending conflict under a new configuration generation: carried and
//! resolvable when every fence since its generation carried the evidence, refused
//! with the way out when one did.

use super::*;

const BASE: &str = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Document\"\n---\n\nbase\n";

/// What the registry sees change after the conflict is pending.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Change {
    /// Credentials only: forgets nothing.
    Key,
    /// A plan nobody could read: dormant, forgets nothing.
    Unavailable,
    /// A different fetch or push URL.
    Url,
    /// A different publication remote name.
    RemoteName,
    /// A different primary branch.
    PrimaryBranch,
}

fn apply(service: &RepositoryService, root: &Path, change: Change) {
    let origin = RemoteRefPlan::from_configuration("origin", "main").unwrap();
    state::with_transaction(service, root, |tx, id| {
        match change {
            Change::Key => {
                state::configure(
                    tx,
                    id,
                    Some(&origin),
                    state::ConfigurationChange::Credentials,
                )?;
            }
            Change::Unavailable => {
                state::configure(tx, id, None, state::ConfigurationChange::Unavailable)?;
            }
            Change::Url => {
                state::configure_endpoints(tx, id, &origin, &[1; 32])?;
                state::configure_endpoints(tx, id, &origin, &[2; 32])?;
            }
            Change::RemoteName => {
                let plan = RemoteRefPlan::from_configuration("upstream", "main").unwrap();
                state::configure(tx, id, Some(&plan), state::ConfigurationChange::Plan)?;
            }
            Change::PrimaryBranch => {
                let plan = RemoteRefPlan::from_configuration("origin", "trunk").unwrap();
                state::configure(tx, id, Some(&plan), state::ConfigurationChange::Plan)?;
            }
        }
        Ok(())
    })
    .unwrap();
}

/// What the plan is when the next registration reads the configuration file
/// (the file says what the person changed it to).
fn write_configuration(root: &Path, change: Change) {
    let (remote, branch) = match change {
        Change::RemoteName => ("upstream", "main"),
        Change::PrimaryBranch => ("origin", "trunk"),
        _ => return,
    };
    fs::write(
        root.join(".manyhands/config.toml"),
        format!(
            "format_version = 1\nprimary_branch = \"{branch}\"\npublication_remote = \"{remote}\"\n"
        ),
    )
    .unwrap();
}

#[test]
fn a_conflict_is_carried_into_a_new_generation_unless_a_fence_forgot() {
    use Change::*;
    // (change, carried)
    for (change, carried) in [
        (Key, true),
        (Unavailable, true),
        (Url, false),
        (RemoteName, false),
        (PrimaryBranch, false),
    ] {
        let files = [("docs/document.md", BASE, "local", "incoming")];
        let files: Vec<(&str, String, String, String)> = files
            .iter()
            .map(|(path, base, local, incoming)| {
                (
                    *path,
                    (*base).to_owned(),
                    base.replace("base", local),
                    base.replace("base", incoming),
                )
            })
            .collect();
        let borrowed: Vec<(&str, &str, &str, &str)> = files
            .iter()
            .map(|(p, b, l, i)| (*p, b.as_str(), l.as_str(), i.as_str()))
            .collect();
        let (root, _data, service, operation, _local, _incoming) =
            recorded_resolution_fixture(&borrowed);
        let before =
            state::with_transaction(&service, root.path(), |tx, id| state::generation(tx, id))
                .unwrap();
        apply(&service, root.path(), change);
        let after =
            state::with_transaction(&service, root.path(), |tx, id| state::generation(tx, id))
                .unwrap();
        assert!(after > before, "{change:?} fenced");
        write_configuration(root.path(), change);
        // The row stays on its own generation.
        let merged = BASE.replace("base", "merged");
        let outcome = service
            .inspect_synchronization_recovery(root.path(), operation)
            .map_err(|error| format!("{error:?}"))
            .and_then(|inspection| {
                let resolutions = inspection
                    .paths
                    .iter()
                    .map(|path| {
                        (
                            path.token.clone(),
                            RedactedConflictBytes::from_bytes(merged.as_bytes().to_vec()),
                        )
                    })
                    .collect();
                service
                    .resolve_synchronization(ResolveSynchronizationRequest::new(
                        root.path().to_owned(),
                        operation,
                        OperationId::new(),
                        inspection.observation,
                        resolutions,
                        None,
                    ))
                    .map_err(|error| format!("{error:?}"))
            });
        if carried {
            assert!(
                matches!(
                    outcome,
                    Ok(ResolveSynchronizationOutcome::LocalCheckpointComplete { .. })
                ),
                "{change:?}: {outcome:?}"
            );
        } else {
            assert!(outcome.is_err(), "{change:?}: {outcome:?}");
        }
    }
}

/// A real conflict from a synchronization over the publication seam's world,
/// a key change over it, then its resolve and its resume: carried, they finish
/// and publish. The same under a changed remote name is refused until the
/// conflict is given up.
mod over_a_world {
    use super::*;
    use crate::repository::ConflictReadNextAction;
    use crate::repository::{
        AuthoringKind, DocumentDraft, Mutation,
        mutation::{DocumentCreateInput, ItemSyncInput},
        transport::local_remote::RemoteWorld,
    };
    use crate::results::ResultCode;
    use std::path::PathBuf;

    const DOCUMENT: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAV";

    fn branch() -> String {
        format!("refs/heads/manyhands/document/{DOCUMENT}")
    }

    fn commit_body(repository: &git2::Repository, root: &Path, body: &str, at: i64) -> git2::Oid {
        let file = root.join("docs/c.md");
        let text = fs::read_to_string(&file)
            .unwrap()
            .replace("# Shared\n", body);
        fs::write(&file, text).unwrap();
        let mut index = repository.index().unwrap();
        index.add_path(Path::new("docs/c.md")).unwrap();
        index.write().unwrap();
        let tree = repository.find_tree(index.write_tree().unwrap()).unwrap();
        let parent = repository.head().unwrap().peel_to_commit().unwrap();
        let signature = git2::Signature::new(
            "Someone",
            "someone@example.invalid",
            &git2::Time::new(at, 0),
        )
        .unwrap();
        repository
            .commit(
                Some("HEAD"),
                &signature,
                &signature,
                "Edit",
                &tree,
                &[&parent],
            )
            .unwrap()
    }

    /// A shared document with a local edit and a peer's, which conflict; the
    /// local synchronization stops on the conflict.
    fn conflicted() -> (RemoteWorld, OperationId, SynchronizationTarget) {
        let world = RemoteWorld::new();
        let created = world.execute(Mutation::DocumentCreate(DocumentCreateInput {
            root: world.root.clone(),
            id: DOCUMENT.parse().unwrap(),
            path: PathBuf::from("docs/c.md"),
            draft: DocumentDraft {
                title: "Shared".into(),
                body: "# Shared\n".into(),
            },
            metadata: Default::default(),
        }));
        assert_eq!(created.code, ResultCode::Ok, "{created:?}");
        let synced = world.execute(Mutation::ItemSync(ItemSyncInput {
            root: world.root.clone(),
            kind: AuthoringKind::Document,
            id: DOCUMENT.parse().unwrap(),
        }));
        assert_eq!(synced.code, ResultCode::Ok, "{synced:?}");
        let peer = git2::Repository::open(&world.peer).unwrap();
        let branch = branch();
        peer.find_remote("origin")
            .unwrap()
            .fetch(&[format!("+{branch}:{branch}")], None, None)
            .unwrap();
        let tip = peer.find_reference(&branch).unwrap().target().unwrap();
        peer.set_head_detached(tip).unwrap();
        peer.checkout_head(Some(git2::build::CheckoutBuilder::new().force()))
            .unwrap();
        let theirs = commit_body(&peer, &world.peer, "peer\n", 1_700_000_300);
        peer.find_remote("origin")
            .unwrap()
            .push(&[&format!("{theirs}:{branch}")], None)
            .unwrap();
        let worktree = world.root.join(".manyhands/worktrees").join(DOCUMENT);
        let local = git2::Repository::open(&worktree).unwrap();
        commit_body(&local, &worktree, "local\n", 1_700_000_200);
        let target = SynchronizationTarget::Context {
            kind: AuthoringKind::Document,
            item_id: DOCUMENT.parse().unwrap(),
        };
        let operation = OperationId::new();
        let result = world.service.synchronize_remote(
            ask(&world, operation, &target, false),
            &mut SessionCredentials::new(NoPrompt),
        );
        assert!(
            matches!(result, Err(SynchronizationError::ConflictPending { operation_id, .. }) if operation_id == operation),
            "{result:?}"
        );
        (world, operation, target)
    }

    fn ask(
        world: &RemoteWorld,
        operation_id: OperationId,
        target: &SynchronizationTarget,
        restart: bool,
    ) -> SynchronizeRemoteRequest {
        SynchronizeRemoteRequest {
            root: world.root.clone(),
            operation_id,
            target: target.clone(),
            approval: None,
            confirmed_identity: None,
            restart,
        }
    }

    /// The resolve of the one conflicted path: the local side's file with the
    /// body the person chose.
    fn resolve(
        world: &RemoteWorld,
        operation: OperationId,
    ) -> Result<ResolveSynchronizationOutcome, String> {
        let worktree = world.root.join(".manyhands/worktrees").join(DOCUMENT);
        let repository = git2::Repository::open(&worktree).unwrap();
        let head = repository.head().unwrap().peel_to_commit().unwrap();
        let blob = head
            .tree()
            .unwrap()
            .get_path(Path::new("docs/c.md"))
            .unwrap()
            .to_object(&repository)
            .unwrap()
            .peel_to_blob()
            .unwrap();
        let merged = String::from_utf8(blob.content().to_vec())
            .unwrap()
            .replace("local\n", "merged\n");
        let inspection = world
            .service
            .inspect_synchronization_recovery(&world.root, operation)
            .map_err(|error| format!("{error:?}"))?;
        let resolutions = inspection
            .paths
            .iter()
            .map(|path| {
                (
                    path.token.clone(),
                    RedactedConflictBytes::from_bytes(merged.as_bytes().to_vec()),
                )
            })
            .collect();
        world
            .service
            .resolve_synchronization(ResolveSynchronizationRequest::new(
                world.root.clone(),
                operation,
                OperationId::new(),
                inspection.observation,
                resolutions,
                None,
            ))
            .map_err(|error| format!("{error:?}"))
    }

    fn generation(world: &RemoteWorld) -> i64 {
        state::with_transaction(&world.service, &world.root, |tx, id| {
            state::generation(tx, id)
        })
        .unwrap()
    }

    #[test]
    fn a_key_change_leaves_the_conflict_resolvable_and_its_resume_publishes() {
        let (world, operation, target) = conflicted();
        let before = generation(&world);
        let key = world.service.list_shared_keys().unwrap().remove(0);
        world.service.clear_shared_key_selection().unwrap();
        world.service.select_shared_key(key.id).unwrap();
        assert!(generation(&world) > before, "fenced");
        let repository = world.service.resolve_repository(&world.root).unwrap();
        assert_eq!(
            world
                .service
                .show_conflict(&repository, operation)
                .unwrap()
                .next_action,
            ConflictReadNextAction::Resolve
        );
        let resolved = resolve(&world, operation);
        assert!(
            matches!(
                resolved,
                Ok(ResolveSynchronizationOutcome::LocalCheckpointComplete { .. })
            ),
            "{resolved:?}"
        );
        let finished = world
            .service
            .synchronize_remote(
                ask(&world, operation, &target, true),
                &mut SessionCredentials::new(NoPrompt),
            )
            .unwrap();
        assert!(
            matches!(
                finished,
                SynchronizationResult::Complete(SynchronizationOutcome::Published { .. })
            ),
            "{finished:?}"
        );
        assert_eq!(world.bare_tip(&branch()), world.clone_tip(&branch()));
    }

    fn resume(
        world: &RemoteWorld,
        operation: OperationId,
    ) -> crate::results::Envelope<crate::repository::mutation::MutationDataDto> {
        world.execute(Mutation::OperationResume(
            crate::repository::mutation::OperationResumeInput {
                root: world.root.clone(),
                operation_id: operation,
            },
        ))
    }

    #[test]
    fn the_public_resume_of_a_carried_conflict_is_not_fenced_and_publishes() {
        let (world, operation, _target) = conflicted();
        let key = world.service.list_shared_keys().unwrap().remove(0);
        world.service.clear_shared_key_selection().unwrap();
        world.service.select_shared_key(key.id).unwrap();
        let resolved = resolve(&world, operation);
        assert!(
            matches!(
                resolved,
                Ok(ResolveSynchronizationOutcome::LocalCheckpointComplete { .. })
            ),
            "{resolved:?}"
        );
        let resumed = resume(&world, operation);
        assert_ne!(resumed.code, ResultCode::ExternalChange, "{resumed:?}");
        assert_eq!(resumed.code, ResultCode::Ok, "{resumed:?}");
        assert_eq!(world.bare_tip(&branch()), world.clone_tip(&branch()));
    }

    #[test]
    fn an_unreadable_configuration_strands_the_conflict_and_offers_the_give_up() {
        let (world, operation, _target) = conflicted();
        let key = world.service.list_shared_keys().unwrap().remove(0);
        world.service.clear_shared_key_selection().unwrap();
        world.service.select_shared_key(key.id).unwrap();
        let shown = |world: &RemoteWorld| {
            let resolved = world.service.resolve_repository(&world.root).unwrap();
            world
                .service
                .show_conflict(&resolved, operation)
                .unwrap()
                .next_action
        };
        assert_eq!(shown(&world), ConflictReadNextAction::Resolve);
        // A configuration that names no publication remote.
        fs::write(
            world.root.join(".manyhands/config.toml"),
            "format_version = 1\nprimary_branch = \"main\"\n",
        )
        .unwrap();
        assert_eq!(shown(&world), ConflictReadNextAction::Abandon);
        assert!(
            world
                .service
                .conflict_needs_abandon(world.root.to_str().unwrap(), operation)
        );
        assert!(
            !matches!(
                resolve(&world, operation),
                Ok(ResolveSynchronizationOutcome::LocalCheckpointComplete { .. })
            ),
            "refused"
        );
        let resumed = resume(&world, operation);
        assert!(
            resumed
                .recovery
                .iter()
                .any(|action| action.action == crate::results::RecoveryActionKind::ConflictAbandon),
            "{resumed:?}"
        );
        // A file that cannot be parsed, then a missing one: the conflict is
        // still shown, as one to give up, and resolve and resume say why they
        // refuse and offer the way out.
        let config = world.root.join(".manyhands/config.toml");
        for contents in [Some("not = [valid\n"), None] {
            match contents {
                Some(contents) => fs::write(&config, contents).unwrap(),
                None => fs::remove_file(&config).unwrap(),
            }
            assert!(
                world
                    .service
                    .conflict_needs_abandon(world.root.to_str().unwrap(), operation)
            );
            let resolved = world.service.resolve_repository(&world.root).unwrap();
            let shown = world.service.show_conflict(&resolved, operation).unwrap();
            assert_eq!(shown.next_action, ConflictReadNextAction::Abandon);
            assert_eq!(shown.operation_id, operation.to_string());
            let resumed = resume(&world, operation);
            assert!(resumed.message.contains("conflict abandon"), "{resumed:?}");
            assert!(
                resumed
                    .recovery
                    .iter()
                    .any(|action| action.action
                        == crate::results::RecoveryActionKind::ConflictAbandon),
                "{resumed:?}"
            );
        }
    }

    #[test]
    fn a_changed_remote_name_strands_the_conflict_until_it_is_given_up() {
        let (world, operation, target) = conflicted();
        let shown = |world: &RemoteWorld| {
            let resolved = world.service.resolve_repository(&world.root).unwrap();
            world
                .service
                .show_conflict(&resolved, operation)
                .unwrap()
                .next_action
        };
        assert_eq!(shown(&world), ConflictReadNextAction::Resolve);
        apply(&world.service, &world.root, Change::RemoteName);
        write_configuration(&world.root, Change::RemoteName);
        assert_eq!(shown(&world), ConflictReadNextAction::Abandon);
        assert!(resolve(&world, operation).is_err());
        // The refused resume says so and offers the way out.
        let resumed = world.execute(Mutation::OperationResume(
            crate::repository::mutation::OperationResumeInput {
                root: world.root.clone(),
                operation_id: operation,
            },
        ));
        assert!(
            matches!(
                resumed.code,
                ResultCode::RecoveryRequired | ResultCode::ExternalChange
            ),
            "{resumed:?}"
        );
        assert!(resumed.message.contains("conflict abandon"), "{resumed:?}");
        assert!(
            resumed
                .recovery
                .iter()
                .any(|action| action.action == crate::results::RecoveryActionKind::ConflictAbandon),
            "{resumed:?}"
        );
        let resumed = world.service.synchronize_remote(
            ask(&world, operation, &target, true),
            &mut SessionCredentials::new(NoPrompt),
        );
        assert!(
            matches!(
                resumed,
                Err(SynchronizationError::RecoveryRequired
                    | SynchronizationError::Repository(_)
                    | SynchronizationError::ExternalChange)
            ),
            "{resumed:?}"
        );
        assert!(
            world
                .service
                .conflict_needs_abandon(world.root.to_str().unwrap(), operation)
        );
        let resolved = world.service.resolve_repository(&world.root).unwrap();
        let plan = match world
            .service
            .preview_conflict_give_up(&resolved, operation)
            .unwrap()
        {
            crate::repository::remote::give_up::ConflictGiveUpPreview::Ready(plan) => plan,
            other => panic!("{other:?}"),
        };
        let outcome = world
            .service
            .give_up_conflict(
                &resolved,
                operation,
                Some(&plan.standing),
                &OperationId::new().to_string(),
            )
            .unwrap();
        assert!(matches!(
            outcome,
            crate::repository::remote::give_up::ConflictGiveUpOutcome::GivenUp(_)
        ));
        assert!(
            world
                .service
                .pending_conflict_operation(world.root.to_str().unwrap())
                .is_none()
        );
    }
}

#[test]
fn an_advance_without_a_record_fails_closed() {
    let files = [(
        "docs/document.md",
        BASE,
        BASE.replace("base", "local"),
        BASE.replace("base", "incoming"),
    )];
    let (root, data, service, operation, _local, _incoming) =
        recorded_resolution_fixture(&[(files[0].0, files[0].1, &files[0].2, &files[0].3)]);
    let not_carried = || {
        let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
        let id: i64 = db
            .query_row("SELECT id FROM repositories", [], |row| row.get(0))
            .unwrap();
        state::conflict_not_carried(&db, id, &operation.to_string()).unwrap()
    };
    apply(&service, root.path(), Change::Key);
    assert!(!not_carried(), "a key change is recorded as carried");
    // An older build advances the generation (a URL-only change) and writes
    // no record: this build cannot prove the remote is the same.
    let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
    db.execute_batch(
        "UPDATE remote_polling_state SET configuration_generation=configuration_generation+1",
    )
    .unwrap();
    assert!(not_carried(), "an unrecorded advance is not carried");
}

#[test]
fn a_registry_made_before_the_record_carries_nothing() {
    let files = [(
        "docs/document.md",
        BASE,
        BASE.replace("base", "local"),
        BASE.replace("base", "incoming"),
    )];
    let (root, data, service, operation, _local, _incoming) =
        recorded_resolution_fixture(&[(files[0].0, files[0].1, &files[0].2, &files[0].3)]);
    apply(&service, root.path(), Change::Key);
    let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
    let id: i64 = db
        .query_row("SELECT id FROM repositories", [], |row| row.get(0))
        .unwrap();
    assert!(!state::conflict_not_carried(&db, id, &operation.to_string()).unwrap());
    db.execute_batch("DROP TABLE remote_carried_generations")
        .unwrap();
    drop(db);
    drop(RepositoryService::open_at(data.path()).unwrap());
    let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
    assert!(state::conflict_not_carried(&db, id, &operation.to_string()).unwrap());
    let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
    let rows: i64 = db
        .query_row(
            "SELECT COUNT(*) FROM remote_carried_generations",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(rows, 0);
}
