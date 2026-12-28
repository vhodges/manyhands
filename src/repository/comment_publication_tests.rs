use super::*;
use keys::{PassphraseResponse, SessionCredentialProvider, SessionCredentials, UnlockRequest};

#[test]
fn migrated_binding_audit_does_not_promote_a_concurrent_read_snapshot_to_writer() {
    let data = tempfile::tempdir().unwrap();
    RepositoryService::open_at(data.path()).unwrap();
    let registry = data.path().join(REGISTRY_FILE);
    let mut reader = discovery::open_registry(&registry, &mut |_| {}).unwrap();
    let snapshot = reader.transaction().unwrap();
    let markers: i64 = snapshot
        .query_row("SELECT COUNT(*) FROM registry_migrations", [], |row| {
            row.get(0)
        })
        .unwrap();
    let writer = discovery::open_registry(&registry, &mut |_| {}).unwrap();
    writer
        .execute(
            "INSERT INTO registry_migrations(name) VALUES('concurrent_test_marker')",
            [],
        )
        .unwrap();

    // A completed migration is an audit only. This snapshot predates the other
    // opener's committed write, so an unnecessary marker INSERT would produce
    // SQLITE_BUSY_SNAPSHOT rather than waiting for the busy timeout.
    let promotion = snapshot.execute("INSERT OR IGNORE INTO registry_migrations(name) VALUES('cycle_07_comment_publication_bindings')", []).unwrap_err();
    assert!(
        matches!(promotion, rusqlite::Error::SqliteFailure(code, _) if code.extended_code == rusqlite::ffi::SQLITE_BUSY_SNAPSHOT)
    );
    recovery::migrate_comment_bindings(&snapshot).unwrap();
    recovery::validate_comment_bindings(&snapshot).unwrap();
    assert_eq!(
        snapshot
            .query_row("SELECT COUNT(*) FROM registry_migrations", [], |row| row
                .get::<_, i64>(0))
            .unwrap(),
        markers
    );
    snapshot.commit().unwrap();
    assert_eq!(
        writer
            .query_row("SELECT COUNT(*) FROM registry_migrations", [], |row| row
                .get::<_, i64>(0))
            .unwrap(),
        markers + 1
    );
}

struct NoPrompt;
impl SessionCredentialProvider for NoPrompt {
    fn request_passphrase(&mut self, _: &UnlockRequest) -> PassphraseResponse {
        panic!("local comment must not prompt")
    }
}

struct Fixture {
    root: tempfile::TempDir,
    data: tempfile::TempDir,
    service: RepositoryService,
    item: canonical::ItemId,
    context: ItemContext,
}
impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let mut options = RepositoryInitOptions::new();
        options.initial_head("main");
        let repository = Repository::init_opts(root.path(), &options).unwrap();
        let mut config = repository.config().unwrap();
        config.set_str("user.name", "Comment fixture").unwrap();
        config
            .set_str("user.email", "comment@example.invalid")
            .unwrap();
        config.set_bool("core.autocrlf", false).unwrap();
        // Construct a born canonical fixture before any service operation. No
        // index repair follows an authoring save or a comment checkpoint.
        let item = canonical::ItemId::generate();
        std::fs::create_dir(root.path().join(".manyhands")).unwrap();
        std::fs::create_dir(root.path().join("docs")).unwrap();
        std::fs::write(
            root.path().join(".manyhands/config.toml"),
            canonical::serialize_repository_config(&canonical::RepositoryConfig {
                primary_branch: "main".into(),
                publication_remote: None,
                unknown: toml::Table::new(),
            })
            .unwrap(),
        )
        .unwrap();
        std::fs::write(
            root.path().join("docs/a.md"),
            canonical::serialize_item(&canonical::CanonicalItem::Document(canonical::Document {
                id: item.clone(),
                title: "Fixture".into(),
                body: "original document\n".into(),
                unknown: serde_yaml::Mapping::new(),
            }))
            .unwrap(),
        )
        .unwrap();
        let mut index = repository.index().unwrap();
        // This fixture authors its initial configuration before enablement;
        // staging it constructs the baseline commit, not an index repair.
        index.add_path(Path::new(".manyhands/config.toml")).unwrap();
        index.add_path(Path::new("docs/a.md")).unwrap();
        let tree = repository.find_tree(index.write_tree().unwrap()).unwrap();
        let signature = repository.signature().unwrap();
        repository
            .commit(Some("HEAD"), &signature, &signature, "Fixture", &tree, &[])
            .unwrap();
        index.write().unwrap();
        let service = RepositoryService::open_at(data.path()).unwrap();
        service
            .enable(EnableRepositoryRequest {
                root: root.path().into(),
                primary_branch: "main".into(),
                identity: None,
                operation_id: OperationId::new(),
            })
            .unwrap();
        let outcome = service
            .prepare_context(AuthoringTarget {
                root: root.path().into(),
                kind: AuthoringKind::Document,
                item_id: item.clone(),
                intent: ContextIntent::Edit,
                operation_id: OperationId::new(),
            })
            .unwrap();
        let context = match outcome {
            ContextProvisionOutcome::Created(context)
            | ContextProvisionOutcome::Reused(context) => context,
            _ => panic!("fixture checkpoint"),
        };
        Self {
            root,
            data,
            service,
            item,
            context,
        }
    }
    fn request(&self) -> PublishCommentRequest {
        PublishCommentRequest {
            comment: SubmitCommentRequest {
                target: AuthoringTarget {
                    root: self.root.path().into(),
                    kind: AuthoringKind::Document,
                    item_id: self.item.clone(),
                    intent: ContextIntent::Edit,
                    operation_id: OperationId::new(),
                },
                comment_id: canonical::ItemId::generate(),
                parent_id: None,
                body: "private-comment-sentinel\n".into(),
                expected_destination: ExpectedPathObservation::Missing,
            },
            approval: None,
            confirmed_identity: None,
        }
    }
    fn db(&self) -> rusqlite::Connection {
        rusqlite::Connection::open(self.data.path().join(REGISTRY_FILE)).unwrap()
    }
    fn configure_remote(&self) {
        self.service
            .add_remote(AddRemoteRequest {
                root: self.root.path().into(),
                name: "origin".into(),
                url: "ssh://fixture@localhost/repository".into(),
                operation_id: OperationId::new(),
            })
            .unwrap();
        self.service
            .set_publication_remote(SetPublicationRemoteRequest {
                root: self.root.path().into(),
                name: Some("origin".into()),
                operation_id: OperationId::new(),
            })
            .unwrap();
    }
}
fn saved(
    value: CommentSubmissionOutcome,
) -> (
    CommentReceipt,
    CommentPublicationState,
    CommentIndexingState,
) {
    match value {
        CommentSubmissionOutcome::Saved {
            receipt,
            publication,
            indexing,
            ..
        } => (*receipt, publication, indexing),
        _ => panic!("expected saved receipt"),
    }
}

#[test]
fn comment_publication_local_only_receipt_reuses_original_checkpoint_and_child() {
    let f = Fixture::new();
    let request = f.request();
    let mut session = SessionCredentials::new(NoPrompt);
    let (receipt, publication, indexing) = saved(
        f.service
            .submit_comment(request.clone(), &mut session)
            .unwrap(),
    );
    assert!(matches!(
        publication,
        CommentPublicationState::Pending {
            reason: CommentPublicationPendingReason::NoPublicationRemote
        }
    ));
    assert!(!indexing.local_pending && !indexing.remote_pending);
    assert_eq!(receipt.operation_id, request.comment.target.operation_id);
    assert_ne!(receipt.synchronization_id, receipt.operation_id);
    assert_eq!(receipt.comment_id, request.comment.comment_id);
    let repository = Repository::open(&f.context.worktree).unwrap();
    assert_eq!(
        repository.head().unwrap().target(),
        Some(receipt.checkpoint_oid)
    );
    let before = std::fs::read(f.context.worktree.join(&receipt.comment_path)).unwrap();
    let (again, _, _) = saved(
        f.service
            .retry_comment_publication(
                RetryCommentPublicationRequest {
                    root: f.root.path().into(),
                    operation_id: receipt.operation_id,
                    approval: None,
                    confirmed_identity: None,
                    restart: false,
                },
                &mut session,
            )
            .unwrap(),
    );
    assert_eq!(again.checkpoint_oid, receipt.checkpoint_oid);
    assert_eq!(again.synchronization_id, receipt.synchronization_id);
    assert_eq!(
        std::fs::read(f.context.worktree.join(&receipt.comment_path)).unwrap(),
        before
    );
    assert_eq!(
        f.db()
            .query_row(
                "SELECT COUNT(*) FROM comment_publication_bindings",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
        1
    );
    assert_eq!(
        f.db()
            .query_row("SELECT COUNT(*) FROM remote_operation_records", [], |r| r
                .get::<_, i64>(
                0
            ))
            .unwrap(),
        0
    );
}

/// A context worktree beyond the canonical source traversal's bound leaves
/// the publication pending with the bound's own kind, `InvalidPath`, told
/// of the repository and not of the worktree, and not as a context that
/// needs recovery.
#[test]
fn comment_publication_of_a_worktree_beyond_the_traversal_bound_is_pending_as_invalid_path() {
    let f = Fixture::new();
    let mut session = SessionCredentials::new(NoPrompt);
    let (receipt, _, _) = saved(f.service.submit_comment(f.request(), &mut session).unwrap());
    // A folder inside a comment folder breaks MAX_MANAGED_DIRECTORY_DEPTH.
    let nested = f
        .context
        .worktree
        .join(".manyhands/comments")
        .join(f.item.to_string())
        .join("nested");
    std::fs::create_dir_all(&nested).unwrap();

    let (_, publication, _) = saved(
        f.service
            .retry_comment_publication(
                RetryCommentPublicationRequest {
                    root: f.root.path().into(),
                    operation_id: receipt.operation_id,
                    approval: None,
                    confirmed_identity: None,
                    restart: false,
                },
                &mut session,
            )
            .unwrap(),
    );

    let CommentPublicationState::Pending {
        reason: CommentPublicationPendingReason::Synchronization(error),
    } = publication
    else {
        panic!("pending on the traversal bound: {publication:?}");
    };
    let SynchronizationError::Repository(error) = *error else {
        panic!("the traversal bound's own error: {error:?}");
    };
    assert_eq!(error.kind, RepositoryErrorKind::InvalidPath);
    assert_eq!(error.root, None);
}

#[test]
fn comment_publication_identity_required_never_writes_a_comment() {
    let f = Fixture::new();
    let request = f.request();
    let repository = Repository::open(&f.context.worktree).unwrap();
    let mut config = repository.config().unwrap();
    config.remove("user.name").unwrap();
    config.remove("user.email").unwrap();
    let effective = Config::new().unwrap();
    let result = f
        .service
        .submit_comment_with_identity_config_for_testing(
            request.clone(),
            &effective,
            &mut SessionCredentials::new(NoPrompt),
        )
        .unwrap();
    assert!(matches!(
        result,
        CommentSubmissionOutcome::IdentityRequired { .. }
    ));
    assert!(
        !f.context
            .worktree
            .join(format!(
                ".manyhands/comments/{}/{}.md",
                f.item, request.comment.comment_id
            ))
            .exists()
    );
}

#[test]
fn comment_publication_commit_then_journal_failure_still_returns_saved() {
    let f = Fixture::new();
    let request = f.request();
    f.db().execute_batch("CREATE TRIGGER stop_receipt BEFORE UPDATE ON operation_records WHEN NEW.completed_step='authoring_checkpoint_observed' BEGIN SELECT RAISE(ABORT, 'fixed failure'); END;").unwrap();
    let (receipt, state, index) = saved(
        f.service
            .submit_comment(request.clone(), &mut SessionCredentials::new(NoPrompt))
            .unwrap(),
    );
    assert!(index.local_pending);
    assert!(matches!(
        state,
        CommentPublicationState::Pending {
            reason: CommentPublicationPendingReason::LocalRecoveryRequired
        }
    ));
    assert_eq!(
        Repository::open(&f.context.worktree)
            .unwrap()
            .head()
            .unwrap()
            .target(),
        Some(receipt.checkpoint_oid)
    );
    f.db().execute_batch("DROP TRIGGER stop_receipt;").unwrap();
    let (again, _, repaired) = saved(
        f.service
            .retry_comment_publication(
                RetryCommentPublicationRequest {
                    root: f.root.path().into(),
                    operation_id: receipt.operation_id,
                    approval: None,
                    confirmed_identity: None,
                    restart: false,
                },
                &mut SessionCredentials::new(NoPrompt),
            )
            .unwrap(),
    );
    assert_eq!(again.checkpoint_oid, receipt.checkpoint_oid);
    assert!(
        !repaired.local_pending,
        "proved checkpoint must repair its unfinished journal/discovery handoff"
    );
}

#[test]
fn comment_publication_diagnostics_redact_request_and_receipt_paths() {
    let f = Fixture::new();
    let request = f.request();
    let text = format!("{request:?}");
    assert!(!text.contains("private-comment-sentinel"));
    assert!(!text.contains(f.root.path().to_str().unwrap()));
    let (receipt, _, _) = saved(
        f.service
            .submit_comment(request, &mut SessionCredentials::new(NoPrompt))
            .unwrap(),
    );
    assert!(!format!("{receipt:?}").contains(f.root.path().to_str().unwrap()));
}

#[test]
fn comment_publication_rejected_row_refresh_and_reopen_keep_one_binding() {
    let f = Fixture::new();
    let mut request = f.request();
    let parent = canonical::ItemId::generate();
    request.comment.parent_id = Some(parent.clone());
    assert!(
        f.service
            .submit_comment(request.clone(), &mut SessionCredentials::new(NoPrompt))
            .is_err()
    );
    let child: String = f
        .db()
        .query_row(
            "SELECT synchronization_ulid FROM comment_publication_bindings",
            [],
            |r| r.get(0),
        )
        .unwrap();
    f.service
        .refresh_repository(RefreshRepositoryRequest {
            root: f.root.path().into(),
            operation_id: request.comment.target.operation_id,
        })
        .unwrap();
    let reopened = RepositoryService::open_at(f.data.path()).unwrap();
    // A rejected call may run again; immutable parent identity still cannot change.
    request.comment.parent_id = None;
    assert!(
        matches!(reopened.submit_comment(request, &mut SessionCredentials::new(NoPrompt)), Err(error) if error.kind == RepositoryErrorKind::OperationMismatch)
    );
    assert_eq!(
        f.db()
            .query_row(
                "SELECT synchronization_ulid FROM comment_publication_bindings",
                [],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
        child
    );
}

#[test]
fn comment_publication_receiptless_identity_retry_refuses_changed_pre_checkpoint_before_write() {
    let f = Fixture::new();
    let request = f.request();
    let repository = Repository::open(&f.context.worktree).unwrap();
    let mut config = repository.config().unwrap();
    config.remove("user.name").unwrap();
    config.remove("user.email").unwrap();
    assert!(matches!(
        f.service
            .submit_comment_with_identity_config_for_testing(
                request.clone(),
                &Config::new().unwrap(),
                &mut SessionCredentials::new(NoPrompt)
            )
            .unwrap(),
        CommentSubmissionOutcome::IdentityRequired { .. }
    ));
    config.set_str("user.name", "Comment fixture").unwrap();
    config
        .set_str("user.email", "comment@example.invalid")
        .unwrap();
    let path = f.context.worktree.join("docs/a.md");
    f.service
        .save_document(SaveDocumentRequest {
            target: AuthoringTarget {
                root: f.root.path().into(),
                kind: AuthoringKind::Document,
                item_id: f.item.clone(),
                intent: ContextIntent::Edit,
                operation_id: OperationId::new(),
            },
            source_path: Some("docs/a.md".into()),
            destination_path: "docs/a.md".into(),
            draft: DocumentDraft {
                title: "Fixture".into(),
                body: "intervening checkpoint\n".into(),
            },
            expected_source: Some(ExpectedPathObservation::from_bytes(
                &std::fs::read(&path).unwrap(),
            )),
            expected_destination: ExpectedPathObservation::from_bytes(
                &std::fs::read(path).unwrap(),
            ),
        })
        .unwrap();
    let head = repository.head().unwrap().target();
    assert!(
        f.service
            .submit_comment(request.clone(), &mut SessionCredentials::new(NoPrompt))
            .is_err()
    );
    assert_eq!(
        repository.head().unwrap().target(),
        head,
        "refusal must precede a new comment checkpoint"
    );
    assert!(
        !f.context
            .worktree
            .join(format!(
                ".manyhands/comments/{}/{}.md",
                f.item, request.comment.comment_id
            ))
            .exists()
    );
}

#[test]
fn comment_publication_receiptless_replay_never_recreates_an_externally_deleted_checkpoint() {
    let f = Fixture::new();
    let request = f.request();
    f.db().execute_batch("CREATE TRIGGER stop_receipt BEFORE UPDATE OF checkpoint_oid ON comment_publication_bindings BEGIN SELECT RAISE(ABORT,'fixed failure'); END;").unwrap();
    let (receipt, _, _) = saved(
        f.service
            .submit_comment(request.clone(), &mut SessionCredentials::new(NoPrompt))
            .unwrap(),
    );
    f.db().execute_batch("DROP TRIGGER stop_receipt;").unwrap();
    let repository = Repository::open(&f.context.worktree).unwrap();
    std::fs::remove_file(f.context.worktree.join(&receipt.comment_path)).unwrap();
    let mut index = repository.index().unwrap();
    index.remove_path(&receipt.comment_path).unwrap();
    let tree = repository.find_tree(index.write_tree().unwrap()).unwrap();
    let parent = repository.find_commit(receipt.checkpoint_oid).unwrap();
    let signature = repository.signature().unwrap();
    let removed = repository
        .commit(
            Some("HEAD"),
            &signature,
            &signature,
            "External removal",
            &tree,
            &[&parent],
        )
        .unwrap();
    index.write().unwrap();
    let (again, state, _) = saved(
        f.service
            .submit_comment(request, &mut SessionCredentials::new(NoPrompt))
            .unwrap(),
    );
    assert_eq!(again.checkpoint_oid, receipt.checkpoint_oid);
    assert!(matches!(state, CommentPublicationState::Pending {
        reason: CommentPublicationPendingReason::Synchronization(error)
    } if matches!(*error, SynchronizationError::RecoveryRequired)));
    assert_eq!(repository.head().unwrap().target(), Some(removed));
    assert!(!f.context.worktree.join(&receipt.comment_path).exists());
}

#[test]
fn comment_publication_bound_child_cannot_be_consumed_by_local_context_or_plain_refresh() {
    for refresh in [false, true] {
        let f = Fixture::new();
        let (receipt, _, _) = saved(
            f.service
                .submit_comment(f.request(), &mut SessionCredentials::new(NoPrompt))
                .unwrap(),
        );
        let kind = if refresh {
            f.service
                .refresh_repository(RefreshRepositoryRequest {
                    root: f.root.path().into(),
                    operation_id: receipt.synchronization_id,
                })
                .err()
                .map(|e| e.kind)
        } else {
            f.service
                .prepare_context(AuthoringTarget {
                    root: f.root.path().into(),
                    kind: AuthoringKind::Document,
                    item_id: f.item.clone(),
                    intent: ContextIntent::Edit,
                    operation_id: receipt.synchronization_id,
                })
                .err()
                .map(|e| e.kind)
        };
        assert_eq!(kind, Some(RepositoryErrorKind::OperationMismatch));
        assert_eq!(
            f.db()
                .query_row(
                    "SELECT COUNT(*) FROM operation_records WHERE operation_ulid=?1",
                    [receipt.synchronization_id.to_string()],
                    |r| r.get::<_, i64>(0)
                )
                .unwrap(),
            0
        );
        assert!(RepositoryService::open_at(f.data.path()).is_ok());
    }
}

#[test]
fn comment_publication_bound_child_refuses_other_remote_actions_and_targets() {
    for action in [0, 1, 2] {
        let f = Fixture::new();
        let (receipt, _, _) = saved(
            f.service
                .submit_comment(f.request(), &mut SessionCredentials::new(NoPrompt))
                .unwrap(),
        );
        let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
        let target = match action {
            0 => RemoteOperationTarget::for_primary_synchronization(&plan),
            1 => RemoteOperationTarget::for_poll(&plan),
            _ => RemoteOperationTarget::for_context(
                &plan,
                RemoteOperationAction::SynchronizeContext,
                AuthoringKind::Document,
                canonical::ItemId::generate(),
            )
            .unwrap(),
        };
        assert!(
            matches!(f.service.reserve_remote_operation(f.root.path(), receipt.synchronization_id, &target), Err(e) if e.kind == RepositoryErrorKind::OperationMismatch)
        );
        assert_eq!(
            f.db()
                .query_row("SELECT COUNT(*) FROM remote_operation_records", [], |r| r
                    .get::<_, i64>(
                    0
                ))
                .unwrap(),
            0
        );
    }
}

#[test]
fn comment_publication_startup_refuses_substituted_schema_root_and_item_identity() {
    for corruption in [0, 1, 2] {
        let f = Fixture::new();
        saved(
            f.service
                .submit_comment(f.request(), &mut SessionCredentials::new(NoPrompt))
                .unwrap(),
        );
        match corruption {
            0 => f.db().execute_batch("PRAGMA foreign_keys=OFF; ALTER TABLE comment_publication_bindings RENAME TO old_bindings;
                CREATE TABLE comment_publication_bindings AS SELECT * FROM old_bindings; DROP TABLE old_bindings;").unwrap(),
            1 => { f.db().execute("UPDATE comment_publication_bindings SET root_digest=zeroblob(32)", []).unwrap(); },
            _ => { f.db().execute("UPDATE comment_publication_bindings SET item_ulid=?1", [canonical::ItemId::generate().to_string()]).unwrap(); },
        }
        assert!(
            RepositoryService::open_at(f.data.path()).is_err(),
            "substituted registry must fail closed; category={corruption}"
        );
    }
}

#[test]
fn comment_publication_unreachable_receiptless_checkpoint_never_generates_a_replacement() {
    let f = Fixture::new();
    let request = f.request();
    f.db().execute_batch("CREATE TRIGGER stop_receipt BEFORE UPDATE OF checkpoint_oid ON comment_publication_bindings BEGIN SELECT RAISE(ABORT,'fixed failure'); END;").unwrap();
    let (receipt, _, _) = saved(
        f.service
            .submit_comment(request.clone(), &mut SessionCredentials::new(NoPrompt))
            .unwrap(),
    );
    f.db().execute_batch("DROP TRIGGER stop_receipt;").unwrap();
    let repository = Repository::open(&f.context.worktree).unwrap();
    let pre = repository
        .find_commit(receipt.checkpoint_oid)
        .unwrap()
        .parent_id(0)
        .unwrap();
    repository
        .find_reference(&format!("refs/heads/{}", receipt.context_branch))
        .unwrap()
        .set_target(pre, "external reset")
        .unwrap();
    repository
        .checkout_head(Some(git2::build::CheckoutBuilder::new().force()))
        .unwrap();
    assert!(!f.context.worktree.join(&receipt.comment_path).exists());
    assert!(
        f.service
            .submit_comment(request, &mut SessionCredentials::new(NoPrompt))
            .is_err()
    );
    assert_eq!(repository.head().unwrap().target(), Some(pre));
    assert!(!f.context.worktree.join(&receipt.comment_path).exists());
}

#[test]
fn comment_publication_binding_and_file_faults_reopen_without_duplicate_effects() {
    for fault in [0, 1, 2, 3] {
        let f = Fixture::new();
        let request = f.request();
        let path = f.context.worktree.join(format!(
            ".manyhands/comments/{}/{}.md",
            f.item, request.comment.comment_id
        ));
        let service = match fault {
            1 => RepositoryService::open_at_with_failure_point_for_testing(
                f.data.path(),
                FailurePoint::BeforeItemWrite,
            )
            .unwrap(),
            2 => RepositoryService::open_at_with_failure_point_for_testing(
                f.data.path(),
                FailurePoint::BeforeCheckpointCommit,
            )
            .unwrap(),
            3 => RepositoryService::open_at_with_failure_point_for_testing(
                f.data.path(),
                FailurePoint::BeforeRegistryWrite,
            )
            .unwrap(),
            _ => {
                f.db().execute_batch("CREATE TRIGGER stop_binding BEFORE INSERT ON comment_publication_bindings BEGIN SELECT RAISE(ABORT,'fixed failure'); END;").unwrap();
                RepositoryService::open_at(f.data.path()).unwrap()
            }
        };
        let first = service.submit_comment(request.clone(), &mut SessionCredentials::new(NoPrompt));
        let retained = std::fs::read(&path).ok();
        let child: Option<String> = f
            .db()
            .query_row(
                "SELECT synchronization_ulid FROM comment_publication_bindings",
                [],
                |r| r.get(0),
            )
            .optional()
            .unwrap();
        if fault == 3 {
            assert!(first.is_ok());
        } else {
            assert!(first.is_err());
        }
        if fault == 0 {
            f.db().execute_batch("DROP TRIGGER stop_binding;").unwrap();
        }
        drop(service);
        let reopened = RepositoryService::open_at(f.data.path()).unwrap();
        let (receipt, state, indexing) = saved(
            reopened
                .submit_comment(request.clone(), &mut SessionCredentials::new(NoPrompt))
                .unwrap(),
        );
        assert_eq!(receipt.operation_id, request.comment.target.operation_id);
        if let Some(child) = child {
            assert_eq!(receipt.synchronization_id.to_string(), child);
        }
        if let Some(bytes) = retained {
            assert_eq!(std::fs::read(&path).unwrap(), bytes);
        }
        assert!(matches!(
            state,
            CommentPublicationState::Pending {
                reason: CommentPublicationPendingReason::NoPublicationRemote
            }
        ));
        assert!(!indexing.local_pending);
        let repository = Repository::open(&f.context.worktree).unwrap();
        assert_eq!(
            repository.head().unwrap().target(),
            Some(receipt.checkpoint_oid)
        );
        assert_eq!(
            f.db()
                .query_row(
                    "SELECT COUNT(*) FROM comment_publication_bindings",
                    [],
                    |r| r.get::<_, i64>(0)
                )
                .unwrap(),
            1
        );
    }
}

#[test]
fn comment_publication_binding_mismatch_and_changed_body_never_write_again() {
    let f = Fixture::new();
    let request = f.request();
    let (receipt, _, _) = saved(
        f.service
            .submit_comment(request.clone(), &mut SessionCredentials::new(NoPrompt))
            .unwrap(),
    );
    let repository = Repository::open(&f.context.worktree).unwrap();
    let bytes = std::fs::read(f.context.worktree.join(&receipt.comment_path)).unwrap();
    for change in [0, 1, 2, 3, 4] {
        let mut altered = request.clone();
        match change {
            0 => altered.comment.parent_id = Some(canonical::ItemId::generate()),
            1 => altered.comment.target.kind = AuthoringKind::Ticket,
            2 => altered.comment.comment_id = canonical::ItemId::generate(),
            3 => altered.comment.body = "different-body-sentinel\n".into(),
            _ => altered.comment.target.operation_id = OperationId::new(),
        }
        assert!(
            f.service
                .submit_comment(altered, &mut SessionCredentials::new(NoPrompt))
                .is_err()
        );
        assert_eq!(
            repository.head().unwrap().target(),
            Some(receipt.checkpoint_oid)
        );
        assert_eq!(
            std::fs::read(f.context.worktree.join(&receipt.comment_path)).unwrap(),
            bytes
        );
    }
    assert_eq!(
        f.db()
            .query_row(
                "SELECT COUNT(*) FROM comment_publication_bindings",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
        1
    );
}

#[test]
fn comment_publication_legacy_rows_migrate_without_inferred_correlation_or_publication() {
    let f = Fixture::new();
    let request = f.request();
    let (receipt, _, _) = saved(
        f.service
            .submit_comment(request, &mut SessionCredentials::new(NoPrompt))
            .unwrap(),
    );
    let original_step: String = f
        .db()
        .query_row(
            "SELECT completed_step FROM operation_records WHERE operation_ulid=?1",
            [receipt.operation_id.to_string()],
            |r| r.get(0),
        )
        .unwrap();
    f.db().execute_batch("DROP TABLE comment_publication_bindings; DELETE FROM registry_migrations WHERE name='cycle_07_comment_publication_bindings';").unwrap();
    let reopened = RepositoryService::open_at(f.data.path()).unwrap();
    assert_eq!(
        f.db()
            .query_row(
                "SELECT completed_step FROM operation_records WHERE operation_ulid=?1",
                [receipt.operation_id.to_string()],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
        original_step
    );
    assert_eq!(
        f.db()
            .query_row(
                "SELECT COUNT(*) FROM comment_publication_bindings",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
        0
    );
    assert!(
        matches!(reopened.retry_comment_publication(RetryCommentPublicationRequest { root: f.root.path().into(), operation_id: receipt.operation_id,
        approval: None, confirmed_identity: None, restart: false }, &mut SessionCredentials::new(NoPrompt)), Err(e) if e.kind == RepositoryErrorKind::RecoveryRequired)
    );
    assert_eq!(
        Repository::open(&f.context.worktree)
            .unwrap()
            .head()
            .unwrap()
            .target(),
        Some(receipt.checkpoint_oid)
    );
    assert_eq!(
        f.db()
            .query_row("SELECT COUNT(*) FROM remote_operation_records", [], |r| r
                .get::<_, i64>(
                0
            ))
            .unwrap(),
        0
    );
}

#[test]
fn comment_publication_persistence_excludes_bodies_and_body_fingerprints() {
    let f = Fixture::new();
    let db = f.db();
    db.execute_batch("PRAGMA journal_mode=WAL;").unwrap();
    let mut request = f.request();
    request.comment.body = "body-private-canary ssh://endpoint-private-canary passphrase-private-canary server-private-canary\n".into();
    let body_hash = blake3::hash(request.comment.body.as_bytes())
        .to_hex()
        .to_string();
    saved(
        f.service
            .submit_comment(request, &mut SessionCredentials::new(NoPrompt))
            .unwrap(),
    );
    for entry in std::fs::read_dir(f.data.path()).unwrap() {
        let entry = entry.unwrap();
        if entry.file_type().unwrap().is_file() {
            let bytes = std::fs::read(entry.path()).unwrap();
            for forbidden in [
                "body-private-canary",
                "endpoint-private-canary",
                "passphrase-private-canary",
                "server-private-canary",
                &body_hash,
            ] {
                assert!(
                    !bytes
                        .windows(forbidden.len())
                        .any(|window| window == forbidden.as_bytes()),
                    "persistence privacy category"
                );
            }
        }
    }
}

#[test]
fn comment_publication_correct_child_target_is_reserved_once() {
    let f = Fixture::new();
    let (receipt, _, _) = saved(
        f.service
            .submit_comment(f.request(), &mut SessionCredentials::new(NoPrompt))
            .unwrap(),
    );
    f.service
        .add_remote(AddRemoteRequest {
            root: f.root.path().into(),
            name: "origin".into(),
            url: "ssh://fixture@localhost/repository".into(),
            operation_id: OperationId::new(),
        })
        .unwrap();
    f.service
        .set_publication_remote(SetPublicationRemoteRequest {
            root: f.root.path().into(),
            name: Some("origin".into()),
            operation_id: OperationId::new(),
        })
        .unwrap();
    let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
    let target = RemoteOperationTarget::for_context(
        &plan,
        RemoteOperationAction::SynchronizeContext,
        receipt.kind,
        receipt.item_id.clone(),
    )
    .unwrap();
    assert!(matches!(
        f.service
            .reserve_remote_operation(f.root.path(), receipt.synchronization_id, &target)
            .unwrap(),
        RemoteReservationOutcome::Reserved(_)
    ));
    assert!(matches!(
        f.service
            .reserve_remote_operation(f.root.path(), receipt.synchronization_id, &target)
            .unwrap(),
        RemoteReservationOutcome::Replay(_)
    ));
    assert_eq!(
        f.db()
            .query_row("SELECT COUNT(*) FROM remote_operation_records", [], |r| r
                .get::<_, i64>(
                0
            ))
            .unwrap(),
        1
    );
}

#[cfg(unix)]
#[test]
fn comment_publication_simultaneous_services_keep_one_binding_and_checkpoint() {
    let f = Fixture::new();
    let request = f.request();
    let competing = RepositoryService::open_at(f.data.path()).unwrap();
    let db = f.db();
    let (ready_tx, ready_rx) = std::sync::mpsc::channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel();
    f.service.set_owned_path_hook_for_root_for_testing(
        f.context.worktree.clone(),
        format!(
            ".manyhands/comments/{}/{}.md",
            f.item, request.comment.comment_id
        )
        .into(),
        OwnedPathBoundary::Replace,
        move || {
            ready_tx.send(()).unwrap();
            release_rx
                .recv_timeout(std::time::Duration::from_secs(10))
                .unwrap();
        },
    );
    let first_request = request.clone();
    let service = f.service;
    let first = std::thread::spawn(move || {
        service.submit_comment(first_request, &mut SessionCredentials::new(NoPrompt))
    });
    ready_rx
        .recv_timeout(std::time::Duration::from_secs(10))
        .unwrap();
    let child: String = db
        .query_row(
            "SELECT synchronization_ulid FROM comment_publication_bindings",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let second = competing.submit_comment(request, &mut SessionCredentials::new(NoPrompt));
    release_tx.send(()).unwrap();
    assert!(matches!(second, Err(e) if e.kind == RepositoryErrorKind::RepositoryBusy));
    let (receipt, _, _) = saved(first.join().unwrap().unwrap());
    assert_eq!(receipt.synchronization_id.to_string(), child);
    assert_eq!(
        db.query_row(
            "SELECT COUNT(*) FROM comment_publication_bindings",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        1
    );
    assert_eq!(
        Repository::open(&f.context.worktree)
            .unwrap()
            .head()
            .unwrap()
            .target(),
        Some(receipt.checkpoint_oid)
    );
}

#[test]
fn comment_publication_original_action_cannot_move_to_another_registered_root() {
    let f = Fixture::new();
    let other = Fixture::new();
    let request = f.request();
    saved(
        f.service
            .submit_comment(request.clone(), &mut SessionCredentials::new(NoPrompt))
            .unwrap(),
    );
    f.service
        .enable(EnableRepositoryRequest {
            root: other.root.path().into(),
            primary_branch: "main".into(),
            identity: None,
            operation_id: OperationId::new(),
        })
        .unwrap();
    let mut foreign = other.request();
    foreign.comment.target.operation_id = request.comment.target.operation_id;
    assert!(
        matches!(f.service.submit_comment(foreign, &mut SessionCredentials::new(NoPrompt)), Err(e) if e.kind == RepositoryErrorKind::OperationMismatch)
    );
}

#[test]
fn comment_publication_binding_transaction_rechecks_the_parent_record_identity() {
    let f = Fixture::new();
    let request = f.request();
    let unrelated = f
        .db()
        .query_row(
            "SELECT id FROM operation_records WHERE action='prepare_context' LIMIT 1",
            [],
            |r| r.get::<_, i64>(0),
        )
        .unwrap();
    let repository = Repository::open(f.root.path()).unwrap();
    assert!(
        matches!(f.service.bind_comment_publication(&repository, f.root.path(), &request.comment,
        recovery::RecoveryRecord { id: unrelated, is_new: true, is_pending: false, completed_step: None }), Err(e) if e.kind == RepositoryErrorKind::OperationMismatch)
    );
    assert_eq!(
        f.db()
            .query_row(
                "SELECT COUNT(*) FROM comment_publication_bindings",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
        0
    );
}

#[test]
fn comment_publication_missing_receipt_authority_never_recreates_a_comment_or_checkpoint() {
    for missing in [0, 1, 2, 3] {
        let f = Fixture::new();
        let request = f.request();
        f.db().execute_batch("CREATE TRIGGER stop_receipt BEFORE UPDATE OF checkpoint_oid ON comment_publication_bindings BEGIN SELECT RAISE(ABORT,'fixed failure'); END;").unwrap();
        let (receipt, _, _) = saved(
            f.service
                .submit_comment(request.clone(), &mut SessionCredentials::new(NoPrompt))
                .unwrap(),
        );
        f.db().execute_batch("DROP TRIGGER stop_receipt;").unwrap();
        let repository = Repository::open(&f.context.worktree).unwrap();
        let commit = repository.find_commit(receipt.checkpoint_oid).unwrap();
        let pre = commit.parent_id(0).unwrap();
        let tree = commit.tree().unwrap();
        let missing_oid = match missing {
            0 => receipt.checkpoint_oid,
            1 => tree.id(),
            _ => tree.get_path(&receipt.comment_path).unwrap().id(),
        };
        let original_bytes = std::fs::read(f.context.worktree.join(&receipt.comment_path)).unwrap();
        repository
            .find_reference(&format!("refs/heads/{}", receipt.context_branch))
            .unwrap()
            .set_target(pre, "external reset")
            .unwrap();
        if missing != 3 {
            repository
                .checkout_head(Some(git2::build::CheckoutBuilder::new().force()))
                .unwrap();
        }
        let oid = missing_oid.to_string();
        std::fs::remove_file(
            repository
                .commondir()
                .join("objects")
                .join(&oid[..2])
                .join(&oid[2..]),
        )
        .unwrap();
        drop(tree);
        drop(commit);
        drop(repository);
        let reopened = RepositoryService::open_at(f.data.path()).unwrap();
        assert!(
            matches!(reopened.submit_comment(request, &mut SessionCredentials::new(NoPrompt)), Err(e) if e.kind == RepositoryErrorKind::RecoveryRequired),
            "missing authority category={missing}"
        );
        assert_eq!(
            Repository::open(&f.context.worktree)
                .unwrap()
                .head()
                .unwrap()
                .target(),
            Some(pre)
        );
        if missing == 3 {
            assert_eq!(
                std::fs::read(f.context.worktree.join(&receipt.comment_path)).unwrap(),
                original_bytes
            );
        } else {
            assert!(!f.context.worktree.join(&receipt.comment_path).exists());
        }
    }
}

fn metadata_rows(
    connection: &rusqlite::Connection,
    table: &str,
) -> Vec<Vec<rusqlite::types::Value>> {
    let mut statement = connection
        .prepare(&format!("SELECT * FROM {table} ORDER BY id"))
        .unwrap();
    let count = statement.column_count();
    statement
        .query_map([], |r| {
            (0..count)
                .map(|i| r.get(i))
                .collect::<rusqlite::Result<Vec<_>>>()
        })
        .unwrap()
        .collect::<rusqlite::Result<Vec<_>>>()
        .unwrap()
}

#[test]
fn comment_publication_migration_preserves_pending_comment_and_interrupted_remote_rows() {
    let f = Fixture::new();
    f.configure_remote();
    let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
    let operation = OperationId::new();
    let target = RemoteOperationTarget::for_context(
        &plan,
        RemoteOperationAction::SynchronizeContext,
        AuthoringKind::Ticket,
        canonical::ItemId::generate(),
    )
    .unwrap();
    assert!(matches!(
        f.service
            .reserve_remote_operation(f.root.path(), operation, &target)
            .unwrap(),
        RemoteReservationOutcome::Reserved(_)
    ));
    f.db()
        .execute(
            "UPDATE remote_operation_records SET phase='interrupted' WHERE operation_ulid=?1",
            [operation.to_string()],
        )
        .unwrap();
    let failing = RepositoryService::open_at_with_failure_point_for_testing(
        f.data.path(),
        FailurePoint::BeforeCheckpointCommit,
    )
    .unwrap();
    assert!(
        failing
            .submit_comment(f.request(), &mut SessionCredentials::new(NoPrompt))
            .is_err()
    );
    let local = metadata_rows(&f.db(), "operation_records");
    let remote = metadata_rows(&f.db(), "remote_operation_records");
    let head = Repository::open(&f.context.worktree)
        .unwrap()
        .head()
        .unwrap()
        .target();
    f.db().execute_batch("DROP TABLE comment_publication_bindings; DELETE FROM registry_migrations WHERE name='cycle_07_comment_publication_bindings';").unwrap();
    RepositoryService::open_at(f.data.path()).unwrap();
    assert!(
        metadata_rows(&f.db(), "operation_records") == local,
        "legacy local rows changed during migration"
    );
    assert!(
        metadata_rows(&f.db(), "remote_operation_records") == remote,
        "legacy remote rows changed during migration"
    );
    assert_eq!(
        Repository::open(&f.context.worktree)
            .unwrap()
            .head()
            .unwrap()
            .target(),
        head
    );
    assert_eq!(
        f.db()
            .query_row(
                "SELECT COUNT(*) FROM comment_publication_bindings",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
        0
    );
}

#[test]
fn comment_publication_migration_failure_after_table_creation_rolls_back_table_and_marker() {
    let f = Fixture::new();
    f.db().execute_batch("DROP TABLE comment_publication_bindings; DELETE FROM registry_migrations WHERE name='cycle_07_comment_publication_bindings';
        CREATE TRIGGER stop_migration BEFORE INSERT ON registry_migrations WHEN NEW.name='cycle_07_comment_publication_bindings' BEGIN SELECT RAISE(ABORT,'fixed failure'); END;").unwrap();
    assert!(RepositoryService::open_at(f.data.path()).is_err());
    assert!(!f.db().query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name='comment_publication_bindings')", [], |r| r.get::<_, bool>(0)).unwrap());
    assert!(!f.db().query_row("SELECT EXISTS(SELECT 1 FROM registry_migrations WHERE name='cycle_07_comment_publication_bindings')", [], |r| r.get::<_, bool>(0)).unwrap());
    f.db()
        .execute_batch("DROP TRIGGER stop_migration;")
        .unwrap();
    RepositoryService::open_at(f.data.path()).unwrap();
}

#[test]
fn comment_publication_competing_plausible_checkpoints_require_recovery() {
    let f = Fixture::new();
    let request = f.request();
    f.db().execute_batch("CREATE TRIGGER stop_receipt BEFORE UPDATE OF checkpoint_oid ON comment_publication_bindings BEGIN SELECT RAISE(ABORT,'fixed failure'); END;").unwrap();
    let (receipt, _, _) = saved(
        f.service
            .submit_comment(request.clone(), &mut SessionCredentials::new(NoPrompt))
            .unwrap(),
    );
    f.db().execute_batch("DROP TRIGGER stop_receipt;").unwrap();
    let repository = Repository::open(&f.context.worktree).unwrap();
    let original = repository.find_commit(receipt.checkpoint_oid).unwrap();
    let parent = original.parent(0).unwrap();
    let signature = Signature::new(
        "other",
        "other@example.invalid",
        &git2::Time::new(original.time().seconds() + 1, 0),
    )
    .unwrap();
    repository
        .commit(
            None,
            &signature,
            &signature,
            original.message().unwrap(),
            &original.tree().unwrap(),
            &[&parent],
        )
        .unwrap();
    assert!(
        matches!(f.service.retry_comment_publication(RetryCommentPublicationRequest { root: f.root.path().into(), operation_id: receipt.operation_id, approval: None, confirmed_identity: None, restart: false }, &mut SessionCredentials::new(NoPrompt)), Err(e) if e.kind == RepositoryErrorKind::RecoveryRequired)
    );
    assert_eq!(
        repository.head().unwrap().target(),
        Some(receipt.checkpoint_oid)
    );
}

#[test]
fn comment_publication_authoritative_child_allows_only_its_plain_refresh_and_reopen() {
    // Durable-authority shape is arranged here; actual SSH authority is Task 5.
    // The child's hand-off is its synchronization's replay, which refreshes
    // under a row of the comment's item at the authoritative commit (P-4);
    // a plain refresh under its ID with no target, as an older build began
    // the hand-off, is still allowed.
    for by_replay in [true, false] {
        let f = Fixture::new();
        let (receipt, _, _) = saved(
            f.service
                .submit_comment(f.request(), &mut SessionCredentials::new(NoPrompt))
                .unwrap(),
        );
        f.configure_remote();
        let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
        let target = RemoteOperationTarget::for_context(
            &plan,
            RemoteOperationAction::SynchronizeContext,
            receipt.kind,
            receipt.item_id.clone(),
        )
        .unwrap();
        f.service
            .reserve_remote_operation(f.root.path(), receipt.synchronization_id, &target)
            .unwrap();
        f.db().execute("UPDATE remote_operation_records SET phase='completed',sync_checkpoint='discovery_pending',completed_step='before_discovery',expected_oid=?2,local_oid=?2,primary_tracking_oid=?2,push_oid=?2,push_advertised_oid=?2,authoritative_kind='already_current',authoritative_oid=?2,index_pending=1,outcome='completed' WHERE operation_ulid=?1",
            params![receipt.synchronization_id.to_string(),receipt.checkpoint_oid.to_string()]).unwrap();
        let hand_off = if by_replay {
            let synchronized = SynchronizationTarget::Context {
                kind: receipt.kind,
                item_id: receipt.item_id.clone(),
            };
            assert_eq!(
                f.service
                    .synchronize_remote(
                        SynchronizeRemoteRequest {
                            root: f.root.path().into(),
                            operation_id: receipt.synchronization_id,
                            target: synchronized.clone(),
                            approval: None,
                            confirmed_identity: None,
                            restart: false,
                        },
                        &mut SessionCredentials::new(NoPrompt),
                    )
                    .unwrap(),
                SynchronizationResult::Complete(SynchronizationOutcome::AlreadyCurrent {
                    target: synchronized,
                    oid: receipt.checkpoint_oid,
                })
            );
            format!(
                "synchronization-index-v1/{}/{}/{}",
                authoring_kind_segment(&receipt.kind),
                receipt.item_id,
                receipt.checkpoint_oid
            )
        } else {
            assert!(matches!(
                f.service
                    .refresh_repository(RefreshRepositoryRequest {
                        root: f.root.path().into(),
                        operation_id: receipt.synchronization_id
                    })
                    .unwrap(),
                RefreshOutcome::Refreshed { .. }
            ));
            String::new()
        };
        RepositoryService::open_at(f.data.path()).unwrap();
        assert_eq!(f.db().query_row("SELECT COUNT(*) FROM operation_records WHERE operation_ulid=?1 AND action='refresh' AND target=?2", params![receipt.synchronization_id.to_string(), hand_off], |r| r.get::<_, i64>(0)).unwrap(), 1, "by replay: {by_replay}");
    }
}

#[test]
fn comment_publication_stops_in_pre_effect_intent_windows_require_recovery_without_replacement() {
    for point in [
        FailurePoint::CommentAfterDestinationPrepared,
        FailurePoint::CommentAfterCheckpointIntent,
    ] {
        let f = Fixture::new();
        let request = f.request();
        let failing =
            RepositoryService::open_at_with_failure_point_for_testing(f.data.path(), point)
                .unwrap();
        assert!(
            matches!(failing.submit_comment(request.clone(), &mut SessionCredentials::new(NoPrompt)), Err(e) if e.kind == RepositoryErrorKind::InjectedFailure)
        );
        let path = f.context.worktree.join(format!(
            ".manyhands/comments/{}/{}.md",
            f.item, request.comment.comment_id
        ));
        let before = std::fs::read(&path).ok();
        let head = Repository::open(&f.context.worktree)
            .unwrap()
            .head()
            .unwrap()
            .target();
        let time: String = f
            .db()
            .query_row(
                "SELECT created_at FROM comment_publication_bindings",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let reopened = RepositoryService::open_at(f.data.path()).unwrap();
        assert!(
            matches!(reopened.submit_comment(request, &mut SessionCredentials::new(NoPrompt)), Err(e) if e.kind == RepositoryErrorKind::RecoveryRequired)
        );
        assert_eq!(std::fs::read(&path).ok(), before);
        assert_eq!(
            Repository::open(&f.context.worktree)
                .unwrap()
                .head()
                .unwrap()
                .target(),
            head
        );
        assert_eq!(
            f.db()
                .query_row(
                    "SELECT created_at FROM comment_publication_bindings",
                    [],
                    |r| r.get::<_, String>(0)
                )
                .unwrap(),
            time
        );
        assert_eq!(
            f.db()
                .query_row(
                    "SELECT COUNT(*) FROM comment_publication_bindings",
                    [],
                    |r| r.get::<_, i64>(0)
                )
                .unwrap(),
            1
        );
    }
}

#[test]
fn comment_publication_missing_registration_is_index_pending_and_repairs_before_publication() {
    let f = Fixture::new();
    f.service
        .remove_registration(RemoveRegistrationRequest {
            root: f.root.path().into(),
            operation_id: OperationId::new(),
        })
        .unwrap();
    let (receipt, state, indexing) = saved(
        f.service
            .submit_comment(f.request(), &mut SessionCredentials::new(NoPrompt))
            .unwrap(),
    );
    assert!(indexing.local_pending);
    assert!(matches!(
        state,
        CommentPublicationState::Pending {
            reason: CommentPublicationPendingReason::LocalRecoveryRequired
        }
    ));
    assert_eq!(
        f.db()
            .query_row("SELECT COUNT(*) FROM remote_operation_records", [], |r| r
                .get::<_, i64>(
                0
            ))
            .unwrap(),
        0
    );
    f.service
        .enable(EnableRepositoryRequest {
            root: f.root.path().into(),
            primary_branch: "main".into(),
            identity: None,
            operation_id: OperationId::new(),
        })
        .unwrap();
    assert!(f.service.recovery_inspection(f.root.path()).unwrap().iter().any(|entry| matches!(entry, RecoveryInspection::Pending { operation_id, .. } if *operation_id==receipt.operation_id)));
    let repository_id = f
        .db()
        .query_row("SELECT id FROM repositories", [], |r| r.get::<_, i64>(0))
        .unwrap();
    // Asked by a call of the comment's own item, which the waiting comment
    // holds.
    let own = recovery::CallScope::item(&f.item);
    assert!(recovery::require_no_pending_local(&f.db(), repository_id, &own).is_err());
    let (again, state, indexing) = saved(
        f.service
            .retry_comment_publication(
                RetryCommentPublicationRequest {
                    root: f.root.path().into(),
                    operation_id: receipt.operation_id,
                    approval: None,
                    confirmed_identity: None,
                    restart: false,
                },
                &mut SessionCredentials::new(NoPrompt),
            )
            .unwrap(),
    );
    assert_eq!(again.checkpoint_oid, receipt.checkpoint_oid);
    assert!(!indexing.local_pending);
    assert!(matches!(
        state,
        CommentPublicationState::Pending {
            reason: CommentPublicationPendingReason::NoPublicationRemote
        }
    ));
    assert!(
        !f.service
            .repository_snapshot(f.root.path())
            .unwrap()
            .refresh_required
    );
    assert!(recovery::require_no_pending_local(&f.db(), repository_id, &own).is_ok());
}

#[test]
fn comment_publication_live_frontmatter_failure_does_not_mask_the_child_recovery() {
    let f = Fixture::new();
    let (receipt, _, _) = saved(
        f.service
            .submit_comment(f.request(), &mut SessionCredentials::new(NoPrompt))
            .unwrap(),
    );
    f.configure_remote();
    let conflict = b"<<<<<<< retained front matter conflict\n=======\n>>>>>>> incoming\n";
    std::fs::write(f.context.worktree.join("docs/a.md"), conflict).unwrap();
    let (again, state, _) = saved(
        f.service
            .retry_comment_publication(
                RetryCommentPublicationRequest {
                    root: f.root.path().into(),
                    operation_id: receipt.operation_id,
                    approval: None,
                    confirmed_identity: None,
                    restart: false,
                },
                &mut SessionCredentials::new(NoPrompt),
            )
            .unwrap(),
    );
    assert_eq!(again.checkpoint_oid, receipt.checkpoint_oid);
    assert!(
        matches!(state, CommentPublicationState::Pending { reason: CommentPublicationPendingReason::Synchronization(error) } if matches!(*error, SynchronizationError::TargetNotMaterialized))
    );
    assert_eq!(
        std::fs::read(f.context.worktree.join("docs/a.md")).unwrap(),
        conflict
    );
}

#[test]
fn comment_publication_pending_mapping_preserves_named_recoveries_and_redacts_repository_errors() {
    let target = SynchronizationTarget::Context {
        kind: AuthoringKind::Document,
        item_id: canonical::ItemId::generate(),
    };
    let operation_id = OperationId::new();
    let errors = vec![
        SynchronizationError::Busy,
        SynchronizationError::PollYielding,
        SynchronizationError::Interrupted,
        SynchronizationError::WorktreeNotClean {
            target: target.clone(),
        },
        SynchronizationError::WorktreeConflicted {
            target: target.clone(),
        },
        SynchronizationError::ConflictPending {
            target: target.clone(),
            operation_id,
            stage: SynchronizationStage::Context,
        },
        SynchronizationError::ExternalResolutionRequired {
            target: target.clone(),
            operation_id,
        },
        SynchronizationError::PushRejected,
        SynchronizationError::RemoteContextDeleted,
        SynchronizationError::ExternalChange,
        SynchronizationError::RecoveryRequired,
    ];
    for error in errors {
        let expected = std::mem::discriminant(&error);
        let CommentPublicationState::Pending {
            reason: CommentPublicationPendingReason::Synchronization(mapped),
        } = comment_publication::pending_synchronization(error)
        else {
            panic!("saved pending mapping");
        };
        assert_eq!(std::mem::discriminant(&*mapped), expected);
    }
    let error = SynchronizationError::Repository(RepositoryError::new(
        RepositoryOperation::RepositorySnapshot,
        Some("private-error-path-canary".into()),
        RepositoryErrorKind::Git,
        "private-server-message-canary",
    ));
    let result = comment_publication::pending_synchronization(error);
    assert!(!format!("{result:?}").contains("private-error-path-canary"));
    let CommentPublicationState::Pending {
        reason: CommentPublicationPendingReason::Synchronization(mapped),
    } = result
    else {
        panic!("repository mapping");
    };
    assert!(!format!("{mapped:?}").contains("private-server-message-canary"));
}

#[test]
fn comment_publication_registration_parking_recovers_after_metadata_interruptions() {
    for interruption in [0, 1] {
        let f = Fixture::new();
        f.service
            .remove_registration(RemoveRegistrationRequest {
                root: f.root.path().into(),
                operation_id: OperationId::new(),
            })
            .unwrap();
        f.db().execute_batch(if interruption==0 {
            "CREATE TRIGGER stop_handoff BEFORE UPDATE OF checkpoint_oid ON comment_publication_bindings BEGIN SELECT RAISE(ABORT,'fixed failure'); END;"
        } else {
            "CREATE TRIGGER stop_handoff BEFORE UPDATE ON operation_records WHEN NEW.completed_step='comment_registration_pending' BEGIN SELECT RAISE(ABORT,'fixed failure'); END;"
        }).unwrap();
        let (receipt, _, index) = saved(
            f.service
                .submit_comment(f.request(), &mut SessionCredentials::new(NoPrompt))
                .unwrap(),
        );
        assert!(index.local_pending);
        f.db().execute_batch("DROP TRIGGER stop_handoff;").unwrap();
        let request = RetryCommentPublicationRequest {
            root: f.root.path().into(),
            operation_id: receipt.operation_id,
            approval: None,
            confirmed_identity: None,
            restart: false,
        };
        let (again, state, index) = saved(
            f.service
                .retry_comment_publication(request.clone(), &mut SessionCredentials::new(NoPrompt))
                .unwrap(),
        );
        assert_eq!(again.checkpoint_oid, receipt.checkpoint_oid);
        assert!(index.local_pending);
        assert!(matches!(
            state,
            CommentPublicationState::Pending {
                reason: CommentPublicationPendingReason::LocalRecoveryRequired
            }
        ));
        f.service
            .enable(EnableRepositoryRequest {
                root: f.root.path().into(),
                primary_branch: "main".into(),
                identity: None,
                operation_id: OperationId::new(),
            })
            .unwrap();
        let (again, _, index) = saved(
            f.service
                .retry_comment_publication(request, &mut SessionCredentials::new(NoPrompt))
                .unwrap(),
        );
        assert_eq!(again.checkpoint_oid, receipt.checkpoint_oid);
        assert!(!index.local_pending);
    }
}

#[test]
fn comment_publication_discovery_releases_leases_and_retry_preserves_active_index_owner() {
    let f = Fixture::new();
    let request = f.request();
    let competing = RepositoryService::open_at(f.data.path()).unwrap();
    let root = f.root.path().to_path_buf();
    let data = f.data.path().to_path_buf();
    let db = f.db();
    let (ready_tx, ready_rx) = std::sync::mpsc::channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel();
    f.service.set_observation_hook_for_testing(move || {
        let lease =
            RepositoryService::hold_lease_for_testing(&root, &data, LeaseKind::Repository).unwrap();
        drop(lease);
        let lease =
            RepositoryService::hold_lease_for_testing(&root, &data, LeaseKind::CacheWrite).unwrap();
        drop(lease);
        ready_tx.send(()).unwrap();
        release_rx
            .recv_timeout(std::time::Duration::from_secs(10))
            .unwrap();
    });
    let id = request.comment.target.operation_id;
    let first = f.service;
    let worker = std::thread::spawn(move || {
        first.submit_comment(request, &mut SessionCredentials::new(NoPrompt))
    });
    ready_rx
        .recv_timeout(std::time::Duration::from_secs(10))
        .unwrap();
    let row = || {
        db.query_row(
            "SELECT state,index_owner_epoch FROM operation_records WHERE operation_ulid=?1",
            [id.to_string()],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)),
        )
        .unwrap()
    };
    let before = row();
    assert_eq!(before.0, "indexing");
    let (_, _, index) = saved(
        competing
            .retry_comment_publication(
                RetryCommentPublicationRequest {
                    root: f.root.path().into(),
                    operation_id: id,
                    approval: None,
                    confirmed_identity: None,
                    restart: false,
                },
                &mut SessionCredentials::new(NoPrompt),
            )
            .unwrap(),
    );
    assert!(index.local_pending);
    assert_eq!(row(), before);
    release_tx.send(()).unwrap();
    let (_, _, index) = saved(worker.join().unwrap().unwrap());
    assert!(!index.local_pending);
}

#[test]
fn comment_publication_retry_without_a_checkpoint_or_binding_never_accepts_a_replacement() {
    let f = Fixture::new();
    let request = f.request();
    let id = request.comment.target.operation_id;
    let retry = RetryCommentPublicationRequest {
        root: f.root.path().into(),
        operation_id: id,
        approval: None,
        confirmed_identity: None,
        restart: false,
    };
    assert!(
        matches!(f.service.retry_comment_publication(retry.clone(),&mut SessionCredentials::new(NoPrompt)),Err(e) if e.kind==RepositoryErrorKind::RecoveryRequired)
    );
    let failing = RepositoryService::open_at_with_failure_point_for_testing(
        f.data.path(),
        FailurePoint::BeforeCheckpointCommit,
    )
    .unwrap();
    assert!(
        failing
            .submit_comment(request.clone(), &mut SessionCredentials::new(NoPrompt))
            .is_err()
    );
    let path = f.context.worktree.join(format!(
        ".manyhands/comments/{}/{}.md",
        f.item, request.comment.comment_id
    ));
    let bytes = std::fs::read(&path).unwrap();
    let head = Repository::open(&f.context.worktree)
        .unwrap()
        .head()
        .unwrap()
        .target();
    assert!(
        matches!(f.service.retry_comment_publication(retry,&mut SessionCredentials::new(NoPrompt)),Err(e) if e.kind==RepositoryErrorKind::RecoveryRequired)
    );
    assert_eq!(std::fs::read(path).unwrap(), bytes);
    assert_eq!(
        Repository::open(&f.context.worktree)
            .unwrap()
            .head()
            .unwrap()
            .target(),
        head
    );
}

#[test]
fn comment_publication_cancel_before_unused_child_has_no_effect() {
    let f = Fixture::new();
    let (receipt, _, _) = saved(
        f.service
            .submit_comment(f.request(), &mut SessionCredentials::new(NoPrompt))
            .unwrap(),
    );
    assert!(
        !f.service
            .cancel_comment_publication(f.root.path(), receipt.operation_id)
            .unwrap()
    );
    assert_eq!(
        f.db()
            .query_row("SELECT COUNT(*) FROM remote_operation_records", [], |r| r
                .get::<_, i64>(
                0
            ))
            .unwrap(),
        0
    );
    assert_eq!(
        Repository::open(&f.context.worktree)
            .unwrap()
            .head()
            .unwrap()
            .target(),
        Some(receipt.checkpoint_oid)
    );
}

#[test]
fn comment_publication_recorded_receipt_refuses_reset_removed_or_replaced_comment_without_transport()
 {
    for change in [0, 1, 2] {
        let f = Fixture::new();
        let (receipt, _, _) = saved(
            f.service
                .submit_comment(f.request(), &mut SessionCredentials::new(NoPrompt))
                .unwrap(),
        );
        let repository = Repository::open(&f.context.worktree).unwrap();
        let original = repository.find_commit(receipt.checkpoint_oid).unwrap();
        let changed = if change == 0 {
            original.parent_id(0).unwrap()
        } else {
            let mut index = git2::Index::new().unwrap();
            index.read_tree(&original.tree().unwrap()).unwrap();
            if change == 1 {
                index.remove_path(&receipt.comment_path).unwrap();
            } else {
                let mut comment = match canonical::parse_item(
                    &receipt.comment_path,
                    &std::fs::read_to_string(f.context.worktree.join(&receipt.comment_path))
                        .unwrap(),
                )
                .unwrap()
                {
                    canonical::CanonicalItem::Comment(c) => c,
                    _ => panic!("original comment"),
                };
                comment.body = "replacement-body-canary\n".into();
                let bytes =
                    canonical::serialize_item(&canonical::CanonicalItem::Comment(comment)).unwrap();
                index
                    .add(&git2::IndexEntry {
                        ctime: git2::IndexTime::new(0, 0),
                        mtime: git2::IndexTime::new(0, 0),
                        dev: 0,
                        ino: 0,
                        mode: 0o100644,
                        uid: 0,
                        gid: 0,
                        file_size: bytes.len() as u32,
                        id: repository.blob(bytes.as_bytes()).unwrap(),
                        flags: 0,
                        flags_extended: 0,
                        path: receipt.comment_path.to_str().unwrap().as_bytes().to_vec(),
                    })
                    .unwrap();
            }
            let tree = repository
                .find_tree(index.write_tree_to(&repository).unwrap())
                .unwrap();
            let signature = repository.signature().unwrap();
            repository
                .commit(
                    None,
                    &signature,
                    &signature,
                    "external change",
                    &tree,
                    &[&original],
                )
                .unwrap()
        };
        repository
            .find_reference(&format!("refs/heads/{}", receipt.context_branch))
            .unwrap()
            .set_target(changed, "external change")
            .unwrap();
        repository
            .checkout_head(Some(git2::build::CheckoutBuilder::new().force()))
            .unwrap();
        let (again, state, _) = saved(
            f.service
                .retry_comment_publication(
                    RetryCommentPublicationRequest {
                        root: f.root.path().into(),
                        operation_id: receipt.operation_id,
                        approval: None,
                        confirmed_identity: None,
                        restart: false,
                    },
                    &mut SessionCredentials::new(NoPrompt),
                )
                .unwrap(),
        );
        assert_eq!(again.checkpoint_oid, receipt.checkpoint_oid);
        assert!(
            matches!(state,CommentPublicationState::Pending {reason:CommentPublicationPendingReason::Synchronization(e)} if matches!(*e,SynchronizationError::RecoveryRequired))
        );
        assert_eq!(repository.head().unwrap().target(), Some(changed));
        assert_eq!(
            f.db()
                .query_row("SELECT COUNT(*) FROM remote_operation_records", [], |r| r
                    .get::<_, i64>(
                    0
                ))
                .unwrap(),
            0
        );
    }
}

/// The columns that say whose an operation's row is, as the migration
/// `cycle_operation_attribution` adds them to each journal, in order.
const LOCAL_ATTRIBUTION: [&str; 7] = [
    "request_ulid",
    "command",
    "author",
    "host",
    "pid",
    "started_at",
    "comment_id",
];
const REMOTE_ATTRIBUTION: [&str; 6] = [
    "request_ulid",
    "command",
    "author",
    "host",
    "pid",
    "started_at",
];

fn column_names(connection: &rusqlite::Connection, table: &str) -> Vec<String> {
    connection
        .prepare("SELECT name FROM pragma_table_info(?1) ORDER BY cid")
        .unwrap()
        .query_map([table], |row| row.get(0))
        .unwrap()
        .collect::<rusqlite::Result<Vec<_>>>()
        .unwrap()
}

/// The registry as a build from before attribution left it: neither
/// journal has the columns, no marker says they were added, and no local
/// row names its item.
fn as_before_attribution(connection: &rusqlite::Connection) {
    for (table, columns) in [
        ("operation_records", &LOCAL_ATTRIBUTION[..]),
        ("remote_operation_records", &REMOTE_ATTRIBUTION[..]),
    ] {
        let present = column_names(connection, table);
        for column in columns {
            if present.iter().any(|name| name == column) {
                connection
                    .execute_batch(&format!("ALTER TABLE {table} DROP COLUMN {column}"))
                    .unwrap();
            }
        }
    }
    connection
        .execute_batch(
            "UPDATE operation_records SET item_id=NULL WHERE action IN ('save_ticket','submit_comment');
             DELETE FROM registry_migrations WHERE name='cycle_operation_attribution';",
        )
        .unwrap();
}

/// A registry an older build left, with a comment's submission pending and
/// an interrupted synchronization, gains the attribution columns when a
/// build with them opens it. Nothing else changes: each row keeps every
/// value it had, and says nothing of whose it is, which is unknown; no
/// item is read back from a target. The rows still read, and the pending
/// one is still taken up and finished by its own submission sent again.
/// A second open finds the migration done and changes nothing.
#[test]
fn a_legacy_registry_migrates_attribution_columns_and_old_rows_keep_null() {
    let f = Fixture::new();
    f.configure_remote();
    let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
    let synchronization = OperationId::new();
    let target = RemoteOperationTarget::for_context(
        &plan,
        RemoteOperationAction::SynchronizeContext,
        AuthoringKind::Ticket,
        canonical::ItemId::generate(),
    )
    .unwrap();
    assert!(matches!(
        f.service
            .reserve_remote_operation(f.root.path(), synchronization, &target)
            .unwrap(),
        RemoteReservationOutcome::Reserved(_)
    ));
    f.db()
        .execute(
            "UPDATE remote_operation_records SET phase='interrupted' WHERE operation_ulid=?1",
            [synchronization.to_string()],
        )
        .unwrap();
    let request = f.request();
    let failing = RepositoryService::open_at_with_failure_point_for_testing(
        f.data.path(),
        FailurePoint::BeforeCheckpointCommit,
    )
    .unwrap();
    assert!(
        failing
            .submit_comment(request.clone(), &mut SessionCredentials::new(NoPrompt))
            .is_err()
    );
    drop(failing);
    let comment = request.comment.target.operation_id.to_string();
    let pending_row: (i64, String) = f
        .db()
        .query_row(
            "SELECT id, state FROM operation_records WHERE operation_ulid=?1",
            [&comment],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_ne!(pending_row.1, "completed", "the submission is pending");
    as_before_attribution(&f.db());
    let legacy_columns = [
        column_names(&f.db(), "operation_records"),
        column_names(&f.db(), "remote_operation_records"),
    ];
    let legacy_rows = [
        metadata_rows(&f.db(), "operation_records"),
        metadata_rows(&f.db(), "remote_operation_records"),
    ];

    let reopened = RepositoryService::open_at(f.data.path()).unwrap();
    for open in 0..2 {
        if open == 1 {
            RepositoryService::open_at(f.data.path()).unwrap();
        }
        for (((table, added), legacy), rows) in [
            ("operation_records", &LOCAL_ATTRIBUTION[..]),
            ("remote_operation_records", &REMOTE_ATTRIBUTION[..]),
        ]
        .into_iter()
        .zip(&legacy_columns)
        .zip(&legacy_rows)
        {
            // The columns follow every column the older build had.
            let mut expected = legacy.clone();
            expected.extend(added.iter().map(|name| (*name).to_owned()));
            assert_eq!(
                column_names(&f.db(), table),
                expected,
                "{table}, open {open}"
            );
            let migrated = metadata_rows(&f.db(), table);
            assert_eq!(migrated.len(), rows.len(), "{table}");
            for (row, before) in migrated.iter().zip(rows) {
                assert_eq!(
                    &row[..before.len()],
                    &before[..],
                    "{table}: a value changed"
                );
                assert!(
                    row[before.len()..]
                        .iter()
                        .all(|value| *value == rusqlite::types::Value::Null),
                    "{table}: an older row says whose it is: {row:?}"
                );
            }
        }
        assert!(
            f.db()
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM registry_migrations WHERE name='cycle_operation_attribution')",
                    [],
                    |r| r.get::<_, bool>(0)
                )
                .unwrap()
        );
    }

    // Both rows still read.
    let repository = reopened.resolve_repository(f.root.path()).unwrap();
    let remote = reopened
        .show_operation(&repository, synchronization)
        .unwrap();
    assert_eq!(remote.state, "interrupted");
    let local = reopened
        .show_operation(&repository, request.comment.target.operation_id)
        .unwrap();
    assert_eq!(local.state, pending_row.1);
    // And the pending one is taken up and finished, under its own row.
    let (receipt, _, indexing) = saved(
        reopened
            .submit_comment(request.clone(), &mut SessionCredentials::new(NoPrompt))
            .unwrap(),
    );
    assert_eq!(receipt.operation_id, request.comment.target.operation_id);
    assert!(!indexing.local_pending);
    let finished: (i64, String) = f
        .db()
        .query_row(
            "SELECT id, state FROM operation_records WHERE operation_ulid=?1",
            [&comment],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(finished, (pending_row.0, "completed".to_owned()));
}

/// A clock a test sets, in seconds.
struct SetClock(std::sync::atomic::AtomicI64);
impl mutation::Clock for SetClock {
    fn now(&self) -> OffsetDateTime {
        OffsetDateTime::from_unix_timestamp(self.0.load(std::sync::atomic::Ordering::SeqCst))
            .unwrap()
    }
}

/// A ticket saved and a comment added through the mutation boundary each
/// begin a row that says whose it is: the request and its command, the
/// commit identity, this host and process, the time by the service's clock,
/// the item, and for the comment the comment. The synchronization the
/// comment's publication reserves says it is the comment's request's.
#[test]
fn a_new_authoring_row_records_request_host_pid_item_and_comment() {
    const SAVED_AT: i64 = 1_700_000_000;
    const COMMENTED_AT: i64 = 1_700_000_100;
    let f = Fixture::new();
    f.configure_remote();
    let clock = Arc::new(SetClock(std::sync::atomic::AtomicI64::new(SAVED_AT)));
    let service = RepositoryService::open_at(f.data.path())
        .unwrap()
        .with_clock_for_testing(clock.clone());
    let run = |request_id: RequestId, mutation: Mutation| {
        service.execute(
            MutationCall {
                request_id,
                confirmation: None,
                mutation,
            },
            &mut SessionCredentials::new(NoPrompt),
            &mut NoProgress,
            &CancellationToken::new(),
        )
    };
    let root: PathBuf = f.root.path().into();
    let ticket = canonical::ItemId::generate();
    let saving = RequestId::new();
    let created = run(
        saving,
        Mutation::TicketCreate(TicketCreateInput {
            root: root.clone(),
            id: ticket.clone(),
            draft: TicketDraft {
                title: "Attributed".into(),
                ticket_type: "task".into(),
                status: "open".into(),
                project: None,
                team: None,
                body: String::new(),
            },
            deps: Vec::new(),
            parent: None,
            initials: None,
            metadata: Default::default(),
            fields: Default::default(),
        }),
    );
    assert_eq!(created.code, crate::results::ResultCode::Ok, "{created:?}");
    clock
        .0
        .store(COMMENTED_AT, std::sync::atomic::Ordering::SeqCst);
    let commenting = RequestId::new();
    let comment = canonical::ItemId::generate();
    let added = run(
        commenting,
        Mutation::CommentAdd(CommentAddInput {
            root,
            kind: AuthoringKind::Ticket,
            id: ticket.clone(),
            comment_id: comment.clone(),
            parent_id: None,
            body: "An attributed comment.\n".into(),
            created_by: None,
            metadata: Default::default(),
        }),
    );
    let Some(MutationDataDto::Comment(data)) = added.data.as_ref() else {
        panic!("a comment's data: {added:?}");
    };
    type Attribution = (
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<i64>,
        Option<i64>,
    );
    let attribution = |table: &str, operation: &str| -> Attribution {
        f.db()
            .query_row(
                &format!(
                    "SELECT request_ulid, command, author, host, pid, started_at
                       FROM {table} WHERE operation_ulid=?1"
                ),
                [operation],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                    ))
                },
            )
            .unwrap()
    };
    let items = |operation: &str| -> (Option<String>, Option<String>) {
        f.db()
            .query_row(
                "SELECT item_id, comment_id FROM operation_records WHERE operation_ulid=?1",
                [operation],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap()
    };
    let whose = |request: RequestId, command: &str, at: i64| -> Attribution {
        (
            Some(request.to_string()),
            Some(command.to_owned()),
            Some("Comment fixture <comment@example.invalid>".to_owned()),
            Some(liveness::this_host()),
            Some(i64::from(std::process::id())),
            Some(at),
        )
    };
    let saved_operation = created.operation_id.clone().expect("the save's operation");
    let comment_operation = added.operation_id.clone().expect("the comment's operation");

    assert_eq!(
        attribution("operation_records", &saved_operation),
        whose(saving, "ticket create", SAVED_AT)
    );
    assert_eq!(items(&saved_operation), (Some(ticket.to_string()), None));
    assert_eq!(
        attribution("operation_records", &comment_operation),
        whose(commenting, "comment add", COMMENTED_AT)
    );
    assert_eq!(
        items(&comment_operation),
        (Some(ticket.to_string()), Some(comment.to_string()))
    );
    // The publication's synchronization was reserved, then stopped for a
    // key, since none is selected.
    assert_eq!(
        attribution("remote_operation_records", &data.synchronization_id),
        whose(commenting, "comment add", COMMENTED_AT)
    );
}

/// A row a promotion or a closure begins records no author: the identity
/// it commits with is whoever promoted or closed, which only the index
/// keeps (Cycle 10). So for a row whose request is `document promote` or
/// `ticket close`, and for the refresh a lifecycle hands its result to the
/// index with, under an ID of its own and no request; any other row
/// records the configured identity.
#[test]
fn a_promotion_s_or_a_closure_s_rows_record_no_author() {
    const AUTHOR: &str = "Comment fixture <comment@example.invalid>";
    let f = Fixture::new();
    let origin = recovery::RowOrigin::here(f.root.path(), 1_700_000_000);
    for (command, author) in [
        (Some("document promote"), None),
        (Some("ticket close"), None),
        (Some("ticket withdraw-closure"), None),
        (Some("ticket save"), Some(AUTHOR)),
        (Some("comment add"), Some(AUTHOR)),
        (None, Some(AUTHOR)),
    ] {
        assert_eq!(origin.author_for(command), author, "{command:?}");
    }
    let author_of = |unauthored: bool| -> Option<String> {
        let mut connection = f.db();
        let operation = OperationId::new();
        let begin = if unauthored {
            recovery::begin_or_reconcile_unauthored_operation
        } else {
            recovery::begin_or_reconcile_operation
        };
        begin(
            &mut connection,
            f.root.path(),
            RepositoryOperation::RefreshRepository,
            operation,
            "",
            1_700_000_000,
        )
        .unwrap();
        let author = connection
            .query_row(
                "SELECT author FROM operation_records WHERE operation_ulid = ?1",
                [operation.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        connection
            .execute(
                "UPDATE operation_records SET state = 'completed' WHERE operation_ulid = ?1",
                [operation.to_string()],
            )
            .unwrap();
        author
    };
    assert_eq!(author_of(false).as_deref(), Some(AUTHOR));
    assert_eq!(author_of(true), None);
}

/// What a row says of whose it is: the request that began it, its command,
/// the author and the start, then the host and the process that hold it.
type Whose = (
    Option<String>,
    Option<String>,
    Option<String>,
    Option<i64>,
    Option<String>,
    Option<i64>,
);

fn whose(connection: &rusqlite::Connection, table: &str, operation: OperationId) -> Whose {
    connection
        .query_row(
            &format!(
                "SELECT request_ulid, command, author, started_at, host, pid
                   FROM {table} WHERE operation_ulid=?1"
            ),
            [operation.to_string()],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                ))
            },
        )
        .unwrap()
}

/// A call that takes a row over records this process as the row's holder,
/// and changes nothing else of whose the row is: the request that began
/// it, its command, the author and the start keep naming where it came
/// from. A row from an older build, which says nothing, gains only its
/// holder. A live index owner's row is not taken over, and keeps its own.
#[test]
fn a_takeover_records_this_process_as_holder_and_keeps_the_row_s_origin() {
    const NOW: i64 = 1_700_000_000;
    enum Row {
        /// A comment's submission that stopped before its checkpoint, taken
        /// up by the same submission sent again.
        PendingComment,
        /// A refresh's row an index owner claimed, with its last heartbeat
        /// at `heartbeat`, taken up by a refresh under the same ID.
        Indexing { heartbeat: i64 },
        /// An interrupted synchronization, restarted.
        InterruptedSynchronization,
    }
    let foreign: Whose = (
        Some("01ARZ3NDEKTSV4RRFFQ69G5FX9".to_owned()),
        Some("comment add".to_owned()),
        Some("Someone <someone@example.invalid>".to_owned()),
        Some(111),
        Some("elsewhere".to_owned()),
        Some(i64::from(std::process::id()) + 1),
    );
    let legacy: Whose = (None, None, None, None, None, None);
    for (case, row, before, taken_over) in [
        (
            "a resumed submission whose process died",
            Row::PendingComment,
            foreign.clone(),
            true,
        ),
        (
            "a resumed submission an older build began",
            Row::PendingComment,
            legacy,
            true,
        ),
        (
            "a stale index owner's row",
            Row::Indexing { heartbeat: 0 },
            foreign.clone(),
            true,
        ),
        (
            "a live index owner's row",
            Row::Indexing { heartbeat: NOW },
            foreign.clone(),
            false,
        ),
        (
            "a restarted synchronization",
            Row::InterruptedSynchronization,
            foreign.clone(),
            true,
        ),
    ] {
        let f = Fixture::new();
        let service = RepositoryService::open_at(f.data.path())
            .unwrap()
            .with_clock_for_testing(Arc::new(SetClock(std::sync::atomic::AtomicI64::new(NOW))));
        type Act = Box<dyn Fn(&RepositoryService)>;
        let (table, operation, act): (&str, OperationId, Act) = match row {
            Row::PendingComment => {
                let request = f.request();
                let failing = RepositoryService::open_at_with_failure_point_for_testing(
                    f.data.path(),
                    FailurePoint::BeforeCheckpointCommit,
                )
                .unwrap();
                assert!(
                    failing
                        .submit_comment(request.clone(), &mut SessionCredentials::new(NoPrompt))
                        .is_err(),
                    "{case}"
                );
                let operation = request.comment.target.operation_id;
                let act: Act = Box::new(move |service| {
                    saved(
                        service
                            .submit_comment(request.clone(), &mut SessionCredentials::new(NoPrompt))
                            .unwrap(),
                    );
                });
                ("operation_records", operation, act)
            }
            Row::Indexing { heartbeat } => {
                let operation = OperationId::new();
                f.db()
                    .execute(
                        "INSERT INTO operation_records
                            (repository_id, root_path, operation_ulid, action, target, state,
                             observed_at, index_owner_epoch)
                         SELECT id, root_path, ?1, 'refresh', '', 'indexing', ?2, 1 FROM repositories",
                        params![operation.to_string(), heartbeat],
                    )
                    .unwrap();
                let root: PathBuf = f.root.path().into();
                let act: Act = Box::new(move |service| {
                    service
                        .refresh_repository(RefreshRepositoryRequest {
                            root: root.clone(),
                            operation_id: operation,
                        })
                        .unwrap();
                });
                ("operation_records", operation, act)
            }
            Row::InterruptedSynchronization => {
                f.configure_remote();
                let operation = OperationId::new();
                let target = RemoteOperationTarget::for_context(
                    &RemoteRefPlan::from_configuration("origin", "main").unwrap(),
                    RemoteOperationAction::SynchronizeContext,
                    AuthoringKind::Document,
                    f.item.clone(),
                )
                .unwrap();
                assert!(matches!(
                    f.service
                        .reserve_remote_operation(f.root.path(), operation, &target)
                        .unwrap(),
                    RemoteReservationOutcome::Reserved(_)
                ));
                f.db()
                    .execute(
                        "UPDATE remote_operation_records SET phase='interrupted' WHERE operation_ulid=?1",
                        [operation.to_string()],
                    )
                    .unwrap();
                let root: PathBuf = f.root.path().into();
                let act: Act = Box::new(move |service| {
                    assert!(matches!(
                        service
                            .restart_remote_synchronization(&root, operation, &target)
                            .unwrap(),
                        RemoteReservationOutcome::Reserved(_)
                    ));
                });
                ("remote_operation_records", operation, act)
            }
        };
        let (request, command, author, started_at, host, pid) = before.clone();
        f.db()
            .execute(
                &format!(
                    "UPDATE {table} SET request_ulid=?2, command=?3, author=?4, started_at=?5,
                            host=?6, pid=?7
                      WHERE operation_ulid=?1"
                ),
                params![
                    operation.to_string(),
                    request,
                    command,
                    author,
                    started_at,
                    host,
                    pid
                ],
            )
            .unwrap();

        act(&service);

        let expected = if taken_over {
            (
                before.0,
                before.1,
                before.2,
                before.3,
                Some(liveness::this_host()),
                Some(i64::from(std::process::id())),
            )
        } else {
            before
        };
        assert_eq!(whose(&f.db(), table, operation), expected, "{case}");
    }
}

/// A comment's publication left pending by its synchronization keeps what
/// that synchronization was refused for: the operation in its way, which
/// the comment's own answer names. The error is told as the submission's,
/// with nothing of its text kept, and of the same kind.
#[test]
fn a_pending_publication_keeps_the_operation_its_synchronization_was_refused_for() {
    let blocker = crate::repository::Blocker {
        family: crate::repository::OperationFamily::Remote,
        operation_id: OperationId::new(),
        live: None,
        seen: None,
    };
    let publication = pending_synchronization(SynchronizationError::Repository(
        remote::state::recovery_required().with_blocker(Some(blocker.clone())),
    ));
    let CommentPublicationState::Pending {
        reason: CommentPublicationPendingReason::Synchronization(error),
    } = publication
    else {
        panic!("a pending publication");
    };
    let SynchronizationError::Repository(error) = *error else {
        panic!("the synchronization's error");
    };
    assert_eq!(error.kind, RepositoryErrorKind::RecoveryRequired);
    assert_eq!(error.operation, RepositoryOperation::SubmitComment);
    assert_eq!(error.blocker(), Some(&blocker));
}

/// A comment's first submission proves its receipt from Git once: the local
/// checkpoint proves it and records it, and the publication that follows
/// takes the recorded receipt, of the same commit, without proving it again.
/// The receipt it answers with is the recorded one.
#[test]
fn a_comment_receipt_is_proved_once() {
    let f = Fixture::new();
    let request = f.request();
    let before = comment_publication::receipt_proofs_for_testing();
    let (receipt, publication, indexing) = saved(
        f.service
            .submit_comment(request.clone(), &mut SessionCredentials::new(NoPrompt))
            .unwrap(),
    );
    assert_eq!(
        comment_publication::receipt_proofs_for_testing() - before,
        1,
        "the receipt's proofs"
    );
    assert!(matches!(
        publication,
        CommentPublicationState::Pending {
            reason: CommentPublicationPendingReason::NoPublicationRemote
        }
    ));
    assert!(!indexing.local_pending && !indexing.remote_pending);
    assert_eq!(receipt.operation_id, request.comment.target.operation_id);
    assert_eq!(
        Repository::open(&f.context.worktree)
            .unwrap()
            .head()
            .unwrap()
            .target(),
        Some(receipt.checkpoint_oid)
    );
    let (checkpoint, created_at): (Option<String>, Option<String>) = f
        .db()
        .query_row(
            "SELECT checkpoint_oid, created_at FROM comment_publication_bindings
              WHERE operation_ulid = ?1",
            [receipt.operation_id.to_string()],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(checkpoint, Some(receipt.checkpoint_oid.to_string()));
    assert!(created_at.is_some());
}

/// A binding corrupted after registry open is audited where it is reused,
/// as the migration that every such call ran used to audit it: by the
/// submission that takes the binding up again, and by a refresh begun
/// under the binding's synchronization ID. Each property the migration
/// checks is a row: the root's digest, the submission's target, and the
/// correlation of the synchronization's hand-off row.
#[test]
fn a_reused_comment_binding_corrupted_after_open_is_refused() {
    let mut refusals = Vec::new();
    for corruption in ["root digest", "target", "hand-off"] {
        let f = Fixture::new();
        let request = f.request();
        saved(
            f.service
                .submit_comment(request.clone(), &mut SessionCredentials::new(NoPrompt))
                .unwrap(),
        );
        let (row, root, synchronization): (i64, String, String) = f
            .db()
            .query_row(
                "SELECT o.id,o.root_path,b.synchronization_ulid FROM comment_publication_bindings b
                  JOIN operation_records o ON o.id=b.local_record_id",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        let root = PathBuf::from(root);
        let synchronization = OperationId::parse(&synchronization).unwrap();
        let repository = Repository::open(&root).unwrap();
        let record = recovery::RecoveryRecord {
            id: row,
            is_new: false,
            is_pending: false,
            completed_step: None,
        };
        let reuse = || {
            f.service
                .bind_comment_publication(&repository, &root, &request.comment, record)
                .map(|_| ())
        };
        let hand_off = || {
            recovery::require_refresh_can_begin(
                &f.db(),
                &root,
                RepositoryOperation::RefreshRepository,
                synchronization,
            )
        };
        // Intact, the binding is taken up again, and no refresh is due
        // under its synchronization, which holds no authoritative result.
        reuse().unwrap();
        assert_eq!(
            hand_off().unwrap_err().kind,
            RepositoryErrorKind::OperationMismatch
        );
        match corruption {
            "root digest" => f
                .db()
                .execute(
                    "UPDATE comment_publication_bindings SET root_digest=zeroblob(32)",
                    [],
                )
                .unwrap(),
            "target" => f
                .db()
                .execute(
                    "UPDATE operation_records SET target=target||'-substituted' WHERE id=?1",
                    [row],
                )
                .unwrap(),
            _ => f
                .db()
                .execute(
                    "INSERT INTO operation_records(root_path,operation_ulid,action,target,state,observed_at)
                     VALUES(?1,?2,'refresh',?3,'created',1)",
                    params![
                        root.to_str(),
                        synchronization.to_string(),
                        format!(
                            "synchronization-index-v1/document/{}/{}",
                            canonical::ItemId::generate(),
                            "0".repeat(40)
                        )
                    ],
                )
                .unwrap(),
        };
        refusals.push((
            corruption,
            reuse().err().map(|error| error.kind),
            hand_off().err().map(|error| error.kind),
        ));
    }
    let refused = Some(RepositoryErrorKind::RecoveryRequired);
    assert_eq!(
        refusals,
        [
            ("root digest", refused, refused),
            ("target", refused, refused),
            ("hand-off", refused, refused),
        ]
    );
}

/// A forged checkpoint of `binding`'s comment: a commit with the given
/// parent and message, adding one file at `path` that holds a comment whose
/// keys besides its own are `unknown`. Only objects are written, no ref.
fn forged_checkpoint(
    f: &Fixture,
    binding: &recovery::CommentBinding,
    body: &str,
    unknown: serde_yaml::Mapping,
    parent: git2::Oid,
    message: &str,
    path: &Path,
) -> git2::Oid {
    let repository = Repository::open(&f.context.worktree).unwrap();
    let source =
        canonical::serialize_item(&canonical::CanonicalItem::Comment(canonical::Comment {
            id: binding.comment_id.clone(),
            item_id: binding.item_id.clone(),
            parent_id: binding.parent_id.clone(),
            created_at: OffsetDateTime::UNIX_EPOCH,
            created_by: Some("Fixture <fixture@example.invalid>".into()),
            body: body.to_owned(),
            unknown,
        }))
        .unwrap();
    let parent = repository.find_commit(parent).unwrap();
    let mut index = git2::Index::new().unwrap();
    index.read_tree(&parent.tree().unwrap()).unwrap();
    let blob = repository.blob(source.as_bytes()).unwrap();
    index
        .add(&git2::IndexEntry {
            ctime: git2::IndexTime::new(0, 0),
            mtime: git2::IndexTime::new(0, 0),
            dev: 0,
            ino: 0,
            mode: 0o100644,
            uid: 0,
            gid: 0,
            file_size: 0,
            id: blob,
            flags: 0,
            flags_extended: 0,
            path: path.to_str().unwrap().as_bytes().to_vec(),
        })
        .unwrap();
    let tree = repository
        .find_tree(index.write_tree_to(&repository).unwrap())
        .unwrap();
    let signature = repository.signature().unwrap();
    repository
        .commit(None, &signature, &signature, message, &tree, &[&parent])
        .unwrap()
}

fn reviewed(value: bool) -> serde_yaml::Mapping {
    let mut unknown = serde_yaml::Mapping::new();
    unknown.insert("reviewed".into(), value.into());
    unknown
}

/// A comment submitted with no remote: its binding, and the root the
/// registry knows it under.
fn submitted(f: &Fixture) -> (recovery::CommentBinding, PathBuf, PublishCommentRequest) {
    let request = f.request();
    let (receipt, _, _) = saved(
        f.service
            .submit_comment(request.clone(), &mut SessionCredentials::new(NoPrompt))
            .unwrap(),
    );
    let root = f.root.path().canonicalize().unwrap();
    let mut binding = f
        .service
        .read_comment_binding(&root, receipt.operation_id)
        .unwrap()
        .unwrap();
    // The forged commits carry their own creation time.
    binding.created_at = None;
    binding.receipt_recorded = false;
    (binding, root, request)
}

#[test]
fn checkpoint_comment_accepts_extra_keys_and_still_pins_the_commit() {
    let f = Fixture::new();
    let (binding, _, request) = submitted(&f);
    let repository = Repository::open(&f.context.worktree).unwrap();
    let path = PathBuf::from(format!(
        ".manyhands/comments/{}/{}.md",
        binding.item_id, binding.comment_id
    ));
    let message = format!("Checkpoint comment {}", binding.comment_id);
    let body = request.comment.body.as_str();
    let pre = binding.pre_checkpoint_oid;
    let elsewhere = PathBuf::from(format!(
        ".manyhands/comments/{}/{}.md",
        binding.item_id,
        canonical::ItemId::generate()
    ));
    let cases: [(&str, git2::Oid, bool); 5] = [
        (
            "extra keys",
            forged_checkpoint(&f, &binding, body, reviewed(true), pre, &message, &path),
            true,
        ),
        (
            "no extra keys",
            forged_checkpoint(
                &f,
                &binding,
                body,
                serde_yaml::Mapping::new(),
                pre,
                &message,
                &path,
            ),
            true,
        ),
        (
            "a wrong message",
            forged_checkpoint(&f, &binding, body, reviewed(true), pre, "Checkpoint", &path),
            false,
        ),
        (
            "a wrong parent",
            {
                // The real checkpoint is a commit that is not the one the
                // binding recorded as the parent.
                let real = repository.head().unwrap().target().unwrap();
                forged_checkpoint(&f, &binding, body, reviewed(true), real, &message, &path)
            },
            false,
        ),
        (
            "a file at another path",
            forged_checkpoint(
                &f,
                &binding,
                body,
                reviewed(true),
                pre,
                &message,
                &elsewhere,
            ),
            false,
        ),
    ];
    for (what, oid, accepted) in cases {
        let proved = comment_publication::checkpoint_comment(&repository, oid, &binding, &path);
        assert_eq!(proved.is_ok(), accepted, "{what}: {proved:?}");
        if accepted {
            let expected = if what == "extra keys" {
                reviewed(true)
            } else {
                serde_yaml::Mapping::new()
            };
            assert_eq!(proved.unwrap().unknown, expected, "{what}");
        }
    }
}

#[test]
fn a_receipt_with_a_request_compares_the_extra_keys() {
    let f = Fixture::new();
    let (binding, root, request) = submitted(&f);
    let path = PathBuf::from(format!(
        ".manyhands/comments/{}/{}.md",
        binding.item_id, binding.comment_id
    ));
    let message = format!("Checkpoint comment {}", binding.comment_id);
    let body = request.comment.body.as_str();
    let intended = reviewed(true);
    for (what, held, with_request, proved) in [
        ("the patch's value, with a request", true, true, true),
        ("another value, with a request", false, true, false),
        ("the patch's value, with none", true, false, true),
        ("another value, with none", false, false, true),
    ] {
        let oid = forged_checkpoint(
            &f,
            &binding,
            body,
            reviewed(held),
            binding.pre_checkpoint_oid,
            &message,
            &path,
        );
        let mut binding = binding.clone();
        binding.checkpoint_oid = Some(oid);
        let result = f.service.prove_comment_receipt(
            &root,
            &binding,
            with_request.then_some((body, &intended)),
        );
        match (proved, result) {
            (true, Ok((receipt, _))) => assert_eq!(receipt.checkpoint_oid, oid, "{what}"),
            (false, Err(error)) => {
                assert_eq!(error.kind, RepositoryErrorKind::OccupiedItemPath, "{what}")
            }
            (proved, result) => panic!("{what}: expected proved {proved}, got {result:?}"),
        }
    }
}

/// Design Part C and PG6, PG10: in a registration with publication off a
/// comment is saved and nothing is pending. `synchronize_comment_receipt`
/// answers `NotRequested` from the child's authority alone, before its
/// containment check and before the configuration is read, so a comment whose
/// context moved still does; the boundary answers `ok` with `not_requested`
/// and no pending reason, writes no remote row and lists nothing once its
/// hand-off is done, replays to the same answer, and shows `not_requested` in
/// its recorded effects; and a resume of it is refused with `publication_off`
/// (Part B item 5), writing nothing.
#[test]
fn a_comment_in_an_off_registration_is_not_requested() {
    use crate::results::{PublicationEffect, ResultCode};
    let remote_rows = |f: &Fixture| -> i64 {
        f.db()
            .query_row("SELECT COUNT(*) FROM remote_operation_records", [], |r| {
                r.get(0)
            })
            .unwrap()
    };
    let make_off = |f: &Fixture| {
        f.db()
            .execute("UPDATE repositories SET publication = 'off'", [])
            .unwrap();
    };
    let retry = |f: &Fixture, operation_id: OperationId| {
        saved(
            f.service
                .retry_comment_publication(
                    RetryCommentPublicationRequest {
                        root: f.root.path().into(),
                        operation_id,
                        approval: None,
                        confirmed_identity: None,
                        restart: false,
                    },
                    &mut SessionCredentials::new(NoPrompt),
                )
                .unwrap(),
        )
        .1
    };

    // The library: the state, and the retry's.
    let f = Fixture::new();
    make_off(&f);
    let (receipt, publication, indexing) = saved(
        f.service
            .submit_comment(f.request(), &mut SessionCredentials::new(NoPrompt))
            .unwrap(),
    );
    assert!(
        matches!(publication, CommentPublicationState::NotRequested),
        "{publication:?}"
    );
    assert!(!indexing.local_pending && !indexing.remote_pending);
    assert!(matches!(
        retry(&f, receipt.operation_id),
        CommentPublicationState::NotRequested
    ));
    assert_eq!(remote_rows(&f), 0);
    // The binding stays: it is the comment's local replay record.
    let bindings: i64 = f
        .db()
        .query_row(
            "SELECT COUNT(*) FROM comment_publication_bindings",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(bindings, 1);

    // The boundary.
    let root: PathBuf = f.root.path().into();
    let run = |request_id: RequestId, mutation: Mutation| {
        f.service.execute(
            MutationCall {
                request_id,
                confirmation: None,
                mutation,
            },
            &mut SessionCredentials::new(NoPrompt),
            &mut NoProgress,
            &CancellationToken::new(),
        )
    };
    let request = RequestId::new();
    // The same request is the same comment: its ID is fixed once.
    let comment_id = canonical::ItemId::generate();
    let again = || {
        Mutation::CommentAdd(CommentAddInput {
            root: root.clone(),
            kind: AuthoringKind::Document,
            id: f.item.clone(),
            comment_id: comment_id.clone(),
            parent_id: None,
            body: "A local comment.\n".into(),
            created_by: None,
            metadata: Default::default(),
        })
    };
    let added = run(request, again());
    assert_eq!(added.code, ResultCode::Ok, "{added:?}");
    assert_eq!(added.effects.publication, PublicationEffect::NotRequested);
    assert_eq!(
        added.effects.checkpoint,
        crate::results::CheckpointEffect::Committed
    );
    let Some(MutationDataDto::Comment(data)) = added.data.as_ref() else {
        panic!("a comment's data: {added:?}");
    };
    assert_eq!(data.publication, PublicationEffect::NotRequested);
    assert_eq!(data.pending_reason, None);
    assert_eq!(remote_rows(&f), 0);
    // The comment's own index hand-off is done, so nothing is listed.
    let repository = f.service.resolve_repository(f.root.path()).unwrap();
    assert!(
        f.service
            .list_operations(&repository)
            .unwrap()
            .items
            .is_empty()
    );
    // The same request again is the same answer.
    assert_eq!(run(request, again()), added);

    // What an unsettled request shows of it.
    let operation = OperationId::parse(added.operation_id.as_deref().unwrap()).unwrap();
    let accepted = mutation::Accepted {
        request_id: RequestId::new(),
        attempt: 1,
        scope: mutation::request_store::ScopeKey::for_repository(f.root.path()).unwrap(),
        family: Some(OperationFamily::Local),
        operation_id: operation,
        position: mutation::Position {
            base_ref: None,
            base_oid: None,
        },
        expected: None,
    };
    let shown = mutation::comment_recorded_effects(&f.service, &accepted);
    assert_eq!(
        shown.checkpoint,
        crate::results::CheckpointEffect::Committed
    );
    assert_eq!(shown.publication, PublicationEffect::NotRequested);

    // PG6: a resume of it is refused, and writes nothing.
    let requests = |f: &Fixture| -> i64 {
        f.db()
            .query_row("SELECT COUNT(*) FROM request_records", [], |r| r.get(0))
            .unwrap()
    };
    let before = requests(&f);
    let resumed = run(
        RequestId::new(),
        Mutation::OperationResume(OperationResumeInput {
            root: root.clone(),
            operation_id: operation,
        }),
    );
    assert_eq!(resumed.code, ResultCode::PublicationOff, "{resumed:?}");
    assert!(resumed.data.is_none(), "{resumed:?}");
    assert_eq!(resumed.effects, crate::results::Effects::not_requested());
    assert_eq!(requests(&f), before);
    assert_eq!(remote_rows(&f), 0);

    // PG10: a comment whose context moved before its publication step is
    // still not requested: the containment check is not reached. In a
    // registration with publication on it is the same move that is refused.
    let f = Fixture::new();
    let (moved, _, _) = saved(
        f.service
            .submit_comment(f.request(), &mut SessionCredentials::new(NoPrompt))
            .unwrap(),
    );
    let repository = Repository::open(&f.context.worktree).unwrap();
    let parent = repository
        .find_commit(moved.checkpoint_oid)
        .unwrap()
        .parent_id(0)
        .unwrap();
    repository
        .find_reference(&format!("refs/heads/{}", moved.context_branch))
        .unwrap()
        .set_target(parent, "move the context")
        .unwrap();
    repository
        .checkout_head(Some(git2::build::CheckoutBuilder::new().force()))
        .unwrap();
    assert!(matches!(
        retry(&f, moved.operation_id),
        CommentPublicationState::Pending {
            reason: CommentPublicationPendingReason::Synchronization(_)
        }
    ));
    make_off(&f);
    assert!(matches!(
        retry(&f, moved.operation_id),
        CommentPublicationState::NotRequested
    ));
    assert_eq!(remote_rows(&f), 0);
}

/// Part B items 5 and 7, Part F (R-11, R-12), and the final review's I-1: a
/// check outside the mutation boundary that cannot read the setting refuses
/// rather than reading it as on. The read fails here by a stored value the
/// library does not know, which fails the setting's own read and nothing
/// else: a held cache lease would fail every later read of the request as
/// well, and so would hide a check that failed open. A publication remote is
/// configured, so a check that let the request through would synchronize,
/// poll and reserve a remote row. The comment's publication step does not
/// call the remote, the poll refuses with a repository error and the
/// eligibility answers `Err`, and no remote table changes.
#[test]
fn a_setting_that_cannot_be_read_refuses_the_checks_outside_the_boundary() {
    use crate::repository::{
        CancellationToken,
        lifecycle::CancellationProbe,
        remote::{PollPublicationRemoteRequest, RemotePollError, RemotePollInvocation},
    };
    let remote_tables = |f: &Fixture| -> Vec<(String, Vec<Vec<rusqlite::types::Value>>)> {
        let db = f.db();
        let names = db
            .prepare("SELECT name FROM sqlite_master WHERE type='table' AND name LIKE 'remote\\_%' ESCAPE '\\' ORDER BY name")
            .unwrap()
            .query_map([], |row| row.get::<_, String>(0))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert!(names.iter().any(|name| name == "remote_operation_records"));
        assert!(names.iter().any(|name| name == "remote_polling_state"));
        names
            .into_iter()
            .map(|name| {
                let mut statement = db.prepare(&format!("SELECT * FROM {name}")).unwrap();
                let width = statement.column_count();
                let rows = statement
                    .query_map([], |row| {
                        (0..width)
                            .map(|i| row.get::<_, rusqlite::types::Value>(i))
                            .collect::<Result<Vec<_>, _>>()
                    })
                    .unwrap()
                    .collect::<Result<Vec<_>, _>>()
                    .unwrap();
                (name, rows)
            })
            .collect()
    };

    let f = Fixture::new();
    f.configure_remote();
    f.db()
        .execute("UPDATE repositories SET publication = 'off'", [])
        .unwrap();
    // The comment is saved while the setting can be read: not requested.
    let (receipt, publication, _) = saved(
        f.service
            .submit_comment(f.request(), &mut SessionCredentials::new(NoPrompt))
            .unwrap(),
    );
    assert!(
        matches!(publication, CommentPublicationState::NotRequested),
        "{publication:?}"
    );
    let before = remote_tables(&f);

    // The setting can no longer be read: the column's CHECK is set aside to
    // store a value it refuses.
    let db = f.db();
    db.execute_batch("PRAGMA ignore_check_constraints = ON")
        .unwrap();
    db.execute("UPDATE repositories SET publication = 'maybe'", [])
        .unwrap();
    assert!(f.service.registration_publication(f.root.path()).is_err());

    // The comment's publication step: the remote is never asked, and the
    // comment is left pending for recovery.
    let mut asked = 0;
    let mut indexing = CommentIndexingState::default();
    let state = f.service.synchronize_comment_receipt(
        &receipt,
        None,
        None,
        false,
        &mut |_| {
            asked += 1;
            None
        },
        &mut indexing,
    );
    let mut failed = Vec::new();
    if asked != 0 {
        failed.push(format!("the comment synchronized: {state:?}"));
    }
    if !matches!(
        state,
        CommentPublicationState::Pending {
            reason: CommentPublicationPendingReason::Synchronization(_)
        }
    ) {
        failed.push(format!("the comment's state: {state:?}"));
    }

    // The poll, by the entry that reads the setting first: a repository
    // error, whatever the invocation.
    let request = |invocation| PollPublicationRemoteRequest {
        root: f.root.path().into(),
        operation_id: OperationId::new(),
        invocation,
        approval: None,
        restart: false,
    };
    let mut session = SessionCredentials::new(NoPrompt);
    for invocation in [
        RemotePollInvocation::Explicit,
        RemotePollInvocation::Automatic,
    ] {
        let probe = CancellationProbe::new(CancellationToken::new(), RequestId::new());
        let polled =
            f.service
                .poll_publication_remote_observed(request(invocation), &mut session, probe);
        if !matches!(
            &polled,
            Err(RemotePollError::Repository(error))
                if error.kind == RepositoryErrorKind::RecoveryRequired
        ) {
            failed.push(format!("poll {invocation:?}: {polled:?}"));
        }
    }
    let eligibility = f.service.automatic_poll_eligibility(f.root.path());
    if !matches!(
        &eligibility,
        Err(error) if error.kind == RepositoryErrorKind::RecoveryRequired
    ) {
        failed.push(format!("eligibility: {eligibility:?}"));
    }
    if remote_tables(&f) != before {
        failed.push("a remote table changed".to_owned());
    }
    assert!(
        failed.is_empty(),
        "checks that let the request through: {failed:#?}"
    );
}
