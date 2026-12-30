use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, mpsc},
};

use manyhands::{
    canonical,
    repository::{
        AuthoringKind, AuthoringTarget, ContextIntent, DiscoveredCommentThread, DiscoveredContext,
        DiscoveredItem, DiscoveryActivitySource, DiscoveryContextKind, DiscoveryProblem,
        DocumentDraft, FailurePoint, LeaseKind, LocalCheckpoint, RefreshOutcome,
        RepositoryErrorKind, RepositoryOperation, RepositoryService, RepositorySnapshot,
        SaveDocumentRequest, SaveOutcome, SnapshotConfiguration,
    },
};
use rusqlite::{Connection, params};
use time::OffsetDateTime;

mod support;

fn symlink_file(target: impl AsRef<Path>, link: impl AsRef<Path>) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, link)
    }
    #[cfg(windows)]
    {
        std::os::windows::fs::symlink_file(target, link)
    }
}

fn symlink_dir(target: impl AsRef<Path>, link: impl AsRef<Path>) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, link)
    }
    #[cfg(windows)]
    {
        std::os::windows::fs::symlink_dir(target, link)
    }
}

fn repository_with_symlinked_parent() -> (tempfile::TempDir, support::TestRepository) {
    let mut fixture = support::born_repository();
    let directory = tempfile::tempdir().unwrap();
    let parent = directory.path().join("parent-alias");
    symlink_dir(
        fixture.root.parent().unwrap().canonicalize().unwrap(),
        &parent,
    )
    .unwrap();
    fixture.root = parent.join(fixture.root.file_name().unwrap());
    assert_ne!(fixture.root, fixture.root.canonicalize().unwrap());
    (directory, fixture)
}

#[test]
fn cache_lease_child() {
    let Ok(root) = std::env::var("MANYHANDS_LEASE_ROOT") else {
        return;
    };
    let data_directory = PathBuf::from(std::env::var("MANYHANDS_LEASE_DATA_DIRECTORY").unwrap());
    let kind = LeaseKind::parse(&std::env::var("MANYHANDS_LEASE_KIND").unwrap()).unwrap();
    let ready = PathBuf::from(std::env::var("MANYHANDS_LEASE_READY").unwrap());
    let release = PathBuf::from(std::env::var("MANYHANDS_LEASE_RELEASE").unwrap());
    let _holder = RepositoryService::hold_lease_for_testing(
        std::path::Path::new(&root),
        &data_directory,
        kind,
    )
    .unwrap();
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(ready)
        .unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !release.exists() {
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

macro_rules! refresh_request {
    ($root:expr, $operation_id:expr) => {
        manyhands::repository::RefreshRepositoryRequest {
            root: $root.to_owned(),
            operation_id: $operation_id,
        }
    };
    ($root:expr) => {
        refresh_request!($root, support::operation_id())
    };
}

macro_rules! rebuild_request {
    ($root:expr, $operation_id:expr) => {
        manyhands::repository::RebuildRepositoryRequest {
            root: $root.to_owned(),
            operation_id: $operation_id,
        }
    };
    ($root:expr) => {
        rebuild_request!($root, support::operation_id())
    };
}

#[test]
fn retry_requests_retain_the_same_operation_id() {
    let root = PathBuf::from("/repository");
    let operation_id = support::operation_id();
    let initial = refresh_request!(&root, operation_id);
    let retry = refresh_request!(&root, operation_id);

    assert_eq!(initial.operation_id, retry.operation_id);
}

#[test]
fn concurrent_refreshes_with_the_same_operation_id_have_one_index_owner() {
    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    let second_service = RepositoryService::open_at(enabled.data_directory.path()).unwrap();
    second_service.set_observation_hook_for_testing(|| panic!("non-owner must not scan"));
    let operation_id = support::operation_id();
    let (claimed_send, claimed_receive) = mpsc::sync_channel(0);
    let (release_send, release_receive) = mpsc::sync_channel(0);
    enabled.service.set_refresh_claim_hook_for_testing(move || {
        claimed_send.send(()).unwrap();
        release_receive.recv().unwrap();
    });

    let (first_result, second_result) = std::thread::scope(|scope| {
        let first = scope.spawn(|| {
            enabled
                .service
                .refresh_repository(refresh_request!(&fixture.root, operation_id))
        });
        claimed_receive.recv().unwrap();
        let second = scope.spawn(|| {
            second_service.refresh_repository(refresh_request!(&fixture.root, operation_id))
        });
        // Keep the live owner paused until the contender has checked ownership.
        // Release it even if the contender panicked, before inspecting results.
        let second_result = second.join();
        release_send.send(()).unwrap();
        (first.join(), second_result)
    });

    assert!(matches!(
        first_result.unwrap().unwrap(),
        RefreshOutcome::Refreshed { .. }
    ));
    match second_result.unwrap() {
        Ok(outcome) => assert!(matches!(outcome, RefreshOutcome::IndexPending { .. })),
        Err(error) => assert_eq!(error.kind, RepositoryErrorKind::RepositoryBusy),
    }
    // A bounded Busy is replayed only after both calls stop. Even a successful
    // contender's replay must not scan or acquire a second indexing epoch.
    assert!(matches!(
        second_service
            .refresh_repository(refresh_request!(&fixture.root, operation_id))
            .unwrap(),
        RefreshOutcome::IndexPending { .. }
    ));
    assert_one_completed_refresh_owner(&enabled.service, operation_id);
}

fn assert_one_completed_refresh_owner(
    service: &RepositoryService,
    operation_id: manyhands::repository::OperationId,
) {
    let owners = service
        .with_registry_connection_for_testing(|connection| {
            connection
                .prepare(
                    "SELECT operation_ulid, state, index_owner_epoch FROM operation_records
                     WHERE action = 'refresh' ORDER BY id",
                )
                .unwrap()
                .query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, i64>(2)?,
                    ))
                })
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap()
        })
        .unwrap();
    assert_eq!(
        owners,
        vec![(operation_id.to_string(), "completed".to_owned(), 1)]
    );
}

#[test]
fn refresh_replays_the_original_id_after_explicit_git_or_cache_lease_release() {
    for kind in [LeaseKind::Repository, LeaseKind::CacheWrite] {
        let fixture = support::born_repository();
        let enabled = support::enabled_repository(&fixture);
        let operation_id = support::operation_id();
        let holder = support::hold_lease_in_child_for_test(
            &fixture.root,
            enabled.data_directory.path(),
            kind,
            "cache_lease_child",
        );
        let blocked = enabled
            .service
            .refresh_repository(refresh_request!(&fixture.root, operation_id));
        holder.release();

        let error = blocked.unwrap_err();
        assert_eq!(error.kind, RepositoryErrorKind::RepositoryBusy);
        assert_eq!(error.operation, RepositoryOperation::RefreshRepository);
        assert!(matches!(
            enabled
                .service
                .refresh_repository(refresh_request!(&fixture.root, operation_id))
                .unwrap(),
            RefreshOutcome::Refreshed { .. }
        ));
        let replay = RepositoryService::open_at(enabled.data_directory.path()).unwrap();
        replay.set_observation_hook_for_testing(|| panic!("completed replay must not scan"));
        assert!(matches!(
            replay
                .refresh_repository(refresh_request!(&fixture.root, operation_id))
                .unwrap(),
            RefreshOutcome::IndexPending { .. }
        ));
        assert_one_completed_refresh_owner(&enabled.service, operation_id);
    }
}

#[test]
fn refresh_reclaims_an_interrupted_index_owner_on_exact_replay() {
    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    let operation_id = support::operation_id();
    let interrupted = support::FailOnce::at(FailurePoint::AfterIndexClaim)
        .open_service(enabled.data_directory.path());

    assert_eq!(
        interrupted
            .refresh_repository(refresh_request!(&fixture.root, operation_id))
            .unwrap_err()
            .kind,
        RepositoryErrorKind::InjectedFailure
    );
    std::thread::sleep(std::time::Duration::from_secs(4));
    assert!(matches!(
        RepositoryService::open_at(enabled.data_directory.path())
            .unwrap()
            .refresh_repository(refresh_request!(&fixture.root, operation_id))
            .unwrap(),
        RefreshOutcome::Refreshed { .. }
    ));
}

#[test]
fn fresh_service_reclaims_owner_that_aborts_after_claim_without_timestamp_mutation() {
    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    let operation_id = support::operation_id();
    let (claimed_send, claimed_receive) = mpsc::sync_channel(0);
    let interrupted = RepositoryService::open_at(enabled.data_directory.path()).unwrap();
    interrupted.set_refresh_claim_hook_for_testing(move || {
        claimed_send.send(()).unwrap();
        panic!("owner aborted after claiming indexing");
    });
    let root = fixture.root.clone();

    let owner = std::thread::spawn(move || {
        interrupted.refresh_repository(refresh_request!(&root, operation_id))
    });
    claimed_receive.recv().unwrap();
    assert!(owner.join().is_err());

    std::thread::sleep(std::time::Duration::from_secs(4));
    assert!(matches!(
        RepositoryService::open_at(enabled.data_directory.path())
            .unwrap()
            .refresh_repository(refresh_request!(&fixture.root, operation_id))
            .unwrap(),
        RefreshOutcome::Refreshed { .. }
    ));
}

#[test]
fn active_paused_scan_heartbeats_without_being_stolen() {
    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    let second_service = RepositoryService::open_at(enabled.data_directory.path()).unwrap();
    second_service.set_observation_hook_for_testing(|| panic!("live owner must not be stolen"));
    let operation_id = support::operation_id();
    let (claimed_send, claimed_receive) = mpsc::sync_channel(0);
    let (release_send, release_receive) = mpsc::sync_channel(0);
    enabled.service.set_refresh_claim_hook_for_testing(move || {
        claimed_send.send(()).unwrap();
        release_receive.recv().unwrap();
    });

    std::thread::scope(|scope| {
        let owner = scope.spawn(|| {
            enabled
                .service
                .refresh_repository(refresh_request!(&fixture.root, operation_id))
        });
        claimed_receive.recv().unwrap();
        std::thread::sleep(std::time::Duration::from_secs(4));
        assert!(matches!(
            second_service
                .refresh_repository(refresh_request!(&fixture.root, operation_id))
                .unwrap(),
            RefreshOutcome::IndexPending { .. }
        ));
        release_send.send(()).unwrap();
        assert!(matches!(
            owner.join().unwrap().unwrap(),
            RefreshOutcome::Refreshed { .. }
        ));
    });
}

#[test]
fn reclaimed_owner_cannot_overwrite_newer_discovery_rows() {
    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    let document = support::write_document_source(&fixture.root, "docs/fixture.md");
    let first = RepositoryService::open_at(enabled.data_directory.path()).unwrap();
    let second = RepositoryService::open_at(enabled.data_directory.path()).unwrap();
    let operation_id = support::operation_id();
    let (observed_send, observed_receive) = mpsc::sync_channel(0);
    let (resume_send, resume_receive) = mpsc::sync_channel(0);
    let (heartbeat_send, heartbeat_receive) = mpsc::sync_channel(0);
    let (heartbeat_resume_send, heartbeat_resume_receive) = mpsc::sync_channel(0);
    first.set_observation_hook_for_testing(move || {
        observed_send.send(()).unwrap();
        resume_receive.recv().unwrap();
    });
    first.set_index_owner_heartbeat_hook_for_testing(move || {
        heartbeat_send.send(()).unwrap();
        heartbeat_resume_receive.recv().unwrap();
    });

    std::thread::scope(|scope| {
        let stale =
            scope.spawn(|| first.refresh_repository(refresh_request!(&fixture.root, operation_id)));
        observed_receive.recv().unwrap();
        heartbeat_receive.recv().unwrap();
        std::thread::sleep(std::time::Duration::from_secs(4));
        fs::write(
            &document,
            support::document_source().replace("Fixture document", "Second owner"),
        )
        .unwrap();
        assert!(matches!(
            second
                .refresh_repository(refresh_request!(&fixture.root, operation_id))
                .unwrap(),
            RefreshOutcome::Refreshed { .. }
        ));
        heartbeat_resume_send.send(()).unwrap();
        resume_send.send(()).unwrap();
        assert!(matches!(
            stale.join().unwrap().unwrap(),
            RefreshOutcome::IndexPending { .. }
        ));
    });

    let snapshot = enabled.service.repository_snapshot(&fixture.root).unwrap();
    assert!(
        snapshot
            .items
            .iter()
            .any(|item| item.title == "Second owner")
    );
}

#[derive(Debug, PartialEq, Eq)]
struct AvailableState {
    head: Option<git2::Oid>,
    fixture: Vec<u8>,
    registry_files: BTreeMap<PathBuf, Vec<u8>>,
}

fn available_state(fixture: &support::TestRepository, data: &Path) -> AvailableState {
    let registry_files = fs::read_dir(data)
        .unwrap()
        .map(|entry| {
            let entry = entry.unwrap();
            let path = entry.path();
            let name = path.file_name().unwrap().to_owned();
            (PathBuf::from(name), fs::read(path).unwrap())
        })
        .collect();

    AvailableState {
        head: fixture.repository.head().unwrap().target(),
        fixture: fs::read(fixture.root.join("fixture.txt")).unwrap(),
        registry_files,
    }
}

#[test]
fn snapshot_reads_stored_metadata_in_deterministic_order() {
    let fixture = support::born_repository();
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let root = fixture.root.canonicalize().unwrap();
    let primary = root.clone();
    let active = root
        .join(".manyhands/worktrees")
        .join(support::document_id().to_string());
    let document_id = support::document_id();
    let ticket_id = support::ticket_id();
    let root_comment_id = support::root_comment_id();
    let reply_id = support::reply_id();
    let later_reply_id = "01J00000000000000000000002"
        .parse::<canonical::ItemId>()
        .unwrap();
    let first_root_comment_id = "01B00000000000000000000001"
        .parse::<canonical::ItemId>()
        .unwrap();
    let first_reply_id = "01C00000000000000000000001"
        .parse::<canonical::ItemId>()
        .unwrap();

    service
        .with_registry_connection_for_testing(|connection| {
            connection.execute(
                "INSERT INTO repositories (root_path, enabled_at, accessibility, config_blob_oid, refresh_required)
                 VALUES (?1, 1, 'accessible', '0123456789012345678901234567890123456789', 1)",
                [root.to_str().unwrap()],
            ).unwrap();
            let repository_id = connection.last_insert_rowid();
            connection.execute(
                "INSERT INTO configuration_observations (
                    repository_id, state, primary_branch, publication_remote
                ) VALUES (?1, 'valid', 'main', 'origin')",
                [repository_id],
            ).unwrap();
            connection.execute(
                "INSERT INTO contexts (repository_id, kind, branch, worktree_path, item_id, head_oid)
                 VALUES (?1, 'active', ?2, ?3, ?4, ?5)",
                params![repository_id, format!("manyhands/document/{document_id}"), active.to_str().unwrap(), document_id.to_string(), "0123456789012345678901234567890123456789"],
            ).unwrap();
            let active_context_id = connection.last_insert_rowid();
            connection.execute(
                "INSERT INTO contexts (repository_id, kind, branch, worktree_path)
                 VALUES (?1, 'primary', 'main', ?2)",
                params![repository_id, primary.to_str().unwrap()],
            ).unwrap();
            let primary_context_id = connection.last_insert_rowid();
            connection.execute(
                "INSERT INTO discovered_items (context_id, item_id, kind, canonical_path, title, ticket_type, status, project, team, closed_at, activity_at, activity_source)
                 VALUES (?1, ?2, 'ticket', 'tickets/z.md', 'Zulu ticket', 'bug', 'open', 'Core', 'Platform', 30, 20, 'filesystem')",
                params![primary_context_id, ticket_id.to_string()],
            ).unwrap();
            connection.execute(
                "INSERT INTO discovered_items (context_id, item_id, kind, canonical_path, title, activity_at, activity_source)
                 VALUES (?1, ?2, 'document', 'docs/a.md', 'Alpha document', 10, 'git')",
                params![active_context_id, document_id.to_string()],
            ).unwrap();
            let document_row_id = connection.last_insert_rowid();
            for (comment_id, parent_comment_id, path, created_at) in [
                (first_reply_id.to_string(), Some(root_comment_id.to_string()), ".manyhands/comments/first-reply.md", 10_i64),
                (first_root_comment_id.to_string(), None, ".manyhands/comments/first-root.md", 10),
                (later_reply_id.to_string(), Some(reply_id.to_string()), ".manyhands/comments/later.md", 11_i64),
                (reply_id.to_string(), Some(root_comment_id.to_string()), ".manyhands/comments/reply.md", 10),
                (root_comment_id.to_string(), None, ".manyhands/comments/root.md", 10),
            ] {
                connection.execute(
                    "INSERT INTO discovered_comments (item_id, comment_id, parent_comment_id, canonical_path, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![document_row_id, comment_id, parent_comment_id, path, created_at],
                ).unwrap();
            }
            connection.execute(
                "INSERT INTO problems (repository_id, context_id, path, code, guidance, observed_at)
                 VALUES (?1, ?2, 'docs/a.md', 'later', 'later guidance', 20)",
                params![repository_id, primary_context_id],
            ).unwrap();
            connection.execute(
                "INSERT INTO problems (repository_id, code, guidance, observed_at)
                 VALUES (?1, 'earlier', 'earlier guidance', 10)",
                [repository_id],
            ).unwrap();
        })
        .unwrap();

    let snapshot = service.repository_snapshot(&fixture.root).unwrap();

    assert_eq!(snapshot.root, root);
    assert_eq!(
        snapshot.configuration,
        SnapshotConfiguration::Valid {
            primary_branch: "main".to_owned(),
            publication_remote: Some("origin".to_owned()),
        }
    );
    assert!(snapshot.refresh_required);
    assert_eq!(snapshot.contexts.len(), 2);
    assert_eq!(snapshot.contexts[0].worktree, primary);
    assert_eq!(snapshot.contexts[1].worktree, active);
    assert_eq!(snapshot.items.len(), 2);
    assert_eq!(snapshot.items[0].id, ticket_id);
    assert_eq!(snapshot.items[0].kind, AuthoringKind::Ticket);
    assert_eq!(snapshot.items[1].id, document_id);
    assert_eq!(snapshot.items[1].kind, AuthoringKind::Document);
    assert_eq!(snapshot.items[0].ticket_type.as_deref(), Some("bug"));
    assert_eq!(snapshot.items[0].status.as_deref(), Some("open"));
    assert_eq!(snapshot.items[0].project.as_deref(), Some("Core"));
    assert_eq!(snapshot.items[0].team.as_deref(), Some("Platform"));
    assert_eq!(
        snapshot.items[0].closed_at,
        Some(OffsetDateTime::from_unix_timestamp(30).unwrap())
    );
    assert_eq!(
        snapshot.items[0].activity_source,
        DiscoveryActivitySource::UncommittedFilesystem
    );
    assert_eq!(snapshot.items[1].comments.len(), 2);
    assert_eq!(snapshot.items[1].comments[0].id, root_comment_id);
    assert_eq!(snapshot.items[1].comments[1].id, first_root_comment_id);
    assert_eq!(snapshot.items[1].comments[0].replies[0].id, reply_id);
    assert_eq!(snapshot.items[1].comments[0].replies[1].id, first_reply_id);
    assert_eq!(
        snapshot.items[1].comments[0].replies[0].replies[0].id,
        later_reply_id
    );
    assert_eq!(snapshot.problems.len(), 2);
    assert_eq!(snapshot.problems[0].code, "earlier");
    assert_eq!(snapshot.problems[1].code, "later");
}

#[test]
fn discovery_public_types_hold_metadata_only() {
    let root = PathBuf::from("/repository");
    let context = root.join(".manyhands/worktrees/document");
    let item_id = support::document_id();
    let comment_id = support::root_comment_id();
    let reply_id = support::reply_id();
    let observed_at = OffsetDateTime::UNIX_EPOCH;
    let snapshot = RepositorySnapshot {
        remote: Default::default(),
        root: root.clone(),
        configuration: SnapshotConfiguration::Valid {
            primary_branch: "main".to_owned(),
            publication_remote: Some("origin".to_owned()),
        },
        refresh_required: true,
        contexts: vec![DiscoveredContext {
            kind: DiscoveryContextKind::Active,
            branch: Some("manyhands/document/item".to_owned()),
            worktree: context.clone(),
            item_id: Some(item_id.clone()),
            head_oid: None,
        }],
        items: vec![DiscoveredItem {
            context: context.clone(),
            id: item_id.clone(),
            kind: AuthoringKind::Document,
            path: PathBuf::from("docs/item.md"),
            title: "Item title".to_owned(),
            ticket_type: None,
            status: None,
            project: None,
            team: None,
            closed_at: None,
            activity_at: observed_at,
            activity_source: DiscoveryActivitySource::GitCommit,
            comments: vec![DiscoveredCommentThread {
                id: comment_id,
                path: PathBuf::from(".manyhands/comments/item/comment.md"),
                created_at: observed_at,
                replies: vec![DiscoveredCommentThread {
                    id: reply_id,
                    path: PathBuf::from(".manyhands/comments/item/reply.md"),
                    created_at: observed_at,
                    replies: Vec::new(),
                }],
            }],
        }],
        problems: vec![DiscoveryProblem {
            context: Some(context.clone()),
            path: Some(PathBuf::from("docs/item.md")),
            code: "invalid-front-matter".to_owned(),
            guidance: "repair front matter".to_owned(),
            observed_at,
        }],
    };
    let outcome = RefreshOutcome::Refreshed { snapshot };

    let RefreshOutcome::Refreshed { snapshot } = outcome else {
        panic!("expected a refreshed snapshot");
    };
    assert_eq!(snapshot.root, root);
    assert!(snapshot.refresh_required);
    assert!(matches!(
        snapshot.configuration,
        SnapshotConfiguration::Valid {
            ref primary_branch,
            ref publication_remote,
        } if primary_branch == "main" && publication_remote.as_deref() == Some("origin")
    ));
    assert_eq!(snapshot.contexts[0].worktree, context);
    assert_eq!(snapshot.items[0].id, item_id);
    assert_eq!(snapshot.items[0].activity_at, observed_at);
    assert!(matches!(
        snapshot.items[0].activity_source,
        DiscoveryActivitySource::GitCommit
    ));
    assert_eq!(snapshot.items[0].comments[0].replies.len(), 1);
    assert_eq!(snapshot.problems[0].code, "invalid-front-matter");
    assert!(matches!(
        SnapshotConfiguration::Invalid {
            code: canonical::ValidationCode::InvalidField,
            guidance: "fix field".to_owned(),
        },
        SnapshotConfiguration::Invalid { .. }
    ));
    assert!(matches!(
        SnapshotConfiguration::Missing,
        SnapshotConfiguration::Missing
    ));
    assert!(matches!(
        DiscoveryActivitySource::UncommittedFilesystem,
        DiscoveryActivitySource::UncommittedFilesystem
    ));
    assert!(matches!(
        DiscoveryContextKind::Invalid,
        DiscoveryContextKind::Invalid
    ));
    assert!(matches!(
        RefreshOutcome::RetryRequired {
            root: PathBuf::from("/repository"),
            context: Some(PathBuf::from("/repository/.manyhands/worktrees/document")),
        },
        RefreshOutcome::RetryRequired { .. }
    ));
}

#[test]
fn snapshot_reads_a_registered_cache_without_mutating_available_state() {
    let fixture = support::born_repository();
    assert_registered_cache_is_nonmutating(&fixture);
}

#[test]
fn snapshot_registered_cache_with_symlink_parent_is_nonmutating() {
    let (_parent, fixture) = repository_with_symlinked_parent();
    assert_registered_cache_is_nonmutating(&fixture);
}

fn assert_registered_cache_is_nonmutating(fixture: &support::TestRepository) {
    let root = fixture.root.canonicalize().unwrap();
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    service
        .with_registry_connection_for_testing(|connection| {
            connection.execute(
                "INSERT INTO repositories (root_path, enabled_at, accessibility, config_blob_oid, refresh_required)
                 VALUES (?1, 1, 'accessible', NULL, 0)",
                [root.to_str().unwrap()],
            )
            .unwrap();
        })
        .unwrap();
    let connection = Connection::open(data.path().join("manyhands.sqlite3")).unwrap();
    connection
        .execute_batch("PRAGMA journal_mode=DELETE")
        .unwrap();
    drop(connection);
    fs::File::create(data.path().join("manyhands.sqlite3.recovery.lock")).unwrap();
    let before = available_state(fixture, data.path());

    let snapshot = service.repository_snapshot(&fixture.root).unwrap();

    assert_eq!(snapshot.root, root);
    assert_eq!(snapshot.configuration, SnapshotConfiguration::Missing);
    assert_eq!(available_state(fixture, data.path()), before);
}

#[test]
fn refresh_requires_registration_but_rebuild_registers_the_explicit_root() {
    let fixture = support::born_repository();
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();

    let error = service
        .refresh_repository(refresh_request!(&fixture.root))
        .unwrap_err();

    assert_eq!(error.kind, RepositoryErrorKind::RepositoryNotRegistered);
    assert_eq!(error.operation, RepositoryOperation::RefreshRepository);
    assert!(
        service
            .rebuild_repository(rebuild_request!(&fixture.root))
            .is_ok()
    );
}

/// The arrival record is not index content: a rebuild, which discards and
/// rewrites the index's own rows, leaves a registration's `item_merges`.
#[test]
fn an_item_merge_survives_an_index_rebuild() {
    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    let data = enabled.data_directory.path().join("manyhands.sqlite3");
    let rows = || -> Vec<(String, String, String, i64, String)> {
        Connection::open(&data)
            .unwrap()
            .prepare(
                "SELECT kind, item_ulid, commit_oid, merged_at, operation_ulid
                   FROM item_merges ORDER BY kind, item_ulid",
            )
            .unwrap()
            .query_map([], |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                ))
            })
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    };
    let commit = "0123456789abcdef0123456789abcdef01234567";
    let operation = "01ARZ3NDEKTSV4RRFFQ69G5FA0";
    let connection = Connection::open(&data).unwrap();
    for (kind, item, seconds) in [
        ("ticket", "01ARZ3NDEKTSV4RRFFQ69G5FC0", 1_790_000_000),
        ("document", "01ARZ3NDEKTSV4RRFFQ69G5FD0", 1_790_000_060),
    ] {
        connection
            .execute(
                "INSERT INTO item_merges
                     (repository_id, kind, item_ulid, commit_oid, merged_at, operation_ulid)
                 SELECT id, ?1, ?2, ?3, ?4, ?5 FROM repositories",
                params![kind, item, commit, seconds, operation],
            )
            .unwrap();
    }
    drop(connection);
    let before = rows();
    assert_eq!(before.len(), 2);

    enabled
        .service
        .rebuild_repository(rebuild_request!(&fixture.root))
        .unwrap();

    assert_eq!(rows(), before);
}

#[test]
fn refresh_persists_primary_metadata_comments_and_activity() {
    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    support::write_document_source(&fixture.root, "docs/visible.md");
    let comment = fixture
        .root
        .join(".manyhands/comments/01ARZ3NDEKTSV4RRFFQ69G5FAV/01ARZ3NDEKTSV4RRFFQ69G5FAX.md");
    fs::create_dir_all(comment.parent().unwrap()).unwrap();
    fs::write(comment, support::root_comment_source()).unwrap();

    let RefreshOutcome::Refreshed { snapshot } = enabled
        .service
        .refresh_repository(refresh_request!(&fixture.root))
        .unwrap()
    else {
        panic!("expected stable refresh");
    };

    assert_eq!(snapshot.contexts.len(), 1);
    assert_eq!(snapshot.contexts[0].kind, DiscoveryContextKind::Primary);
    assert_eq!(snapshot.items.len(), 1);
    assert_eq!(snapshot.items[0].id, support::document_id());
    assert_eq!(snapshot.items[0].comments[0].id, support::root_comment_id());
    assert_eq!(
        snapshot.items[0].activity_source,
        DiscoveryActivitySource::UncommittedFilesystem
    );
    assert!(!snapshot.refresh_required);
}

#[test]
fn refresh_keeps_primary_and_active_contexts_with_active_item_precedence() {
    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    let mut index = fixture.repository.index().unwrap();
    index.add_path(Path::new(".manyhands/config.toml")).unwrap();
    index.write().unwrap();
    let failing = support::FailOnce::at(FailurePoint::BeforeRegistryWrite)
        .open_service(enabled.data_directory.path());
    let outcome = failing
        .save_document(SaveDocumentRequest {
            target: AuthoringTarget {
                root: fixture.root.clone(),
                kind: AuthoringKind::Document,
                item_id: support::document_id(),
                intent: ContextIntent::Create,
                operation_id: support::operation_id(),
            },
            source_path: None,
            destination_path: PathBuf::from("docs/active.md"),
            draft: DocumentDraft {
                title: "Active".to_owned(),
                body: String::new(),
            },
            expected_source: None,
            expected_destination: manyhands::repository::ExpectedPathObservation::Missing,
        })
        .unwrap();
    assert!(matches!(
        outcome,
        SaveOutcome::Saved {
            checkpoint: LocalCheckpoint::Checkpointed { .. },
            ..
        }
    ));
    support::write_document_source(&fixture.root, "docs/primary.md");

    let RefreshOutcome::Refreshed { snapshot } = enabled
        .service
        .refresh_repository(refresh_request!(&fixture.root))
        .unwrap()
    else {
        panic!("expected stable refresh");
    };

    assert_eq!(snapshot.contexts.len(), 2);
    assert_eq!(snapshot.contexts[0].kind, DiscoveryContextKind::Primary);
    assert_eq!(snapshot.contexts[1].kind, DiscoveryContextKind::Active);
    assert_eq!(snapshot.items.len(), 1);
    assert_eq!(snapshot.items[0].context, snapshot.contexts[1].worktree);
}

#[test]
fn refresh_after_pending_checkpoint_only_indexes_existing_git_state() {
    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    let mut index = fixture.repository.index().unwrap();
    index.add_path(Path::new(".manyhands/config.toml")).unwrap();
    index.write().unwrap();
    enabled
        .service
        .save_document(SaveDocumentRequest {
            target: AuthoringTarget {
                root: fixture.root.clone(),
                kind: AuthoringKind::Document,
                item_id: support::document_id(),
                intent: ContextIntent::Create,
                operation_id: support::operation_id(),
            },
            source_path: None,
            destination_path: PathBuf::from("docs/pending.md"),
            draft: DocumentDraft {
                title: "Pending".to_owned(),
                body: String::new(),
            },
            expected_source: None,
            expected_destination: manyhands::repository::ExpectedPathObservation::Missing,
        })
        .unwrap();
    let before = commit_count(&fixture.repository);

    let RefreshOutcome::Refreshed { snapshot } = enabled
        .service
        .refresh_repository(refresh_request!(&fixture.root))
        .unwrap()
    else {
        panic!("expected stable refresh");
    };

    assert_eq!(commit_count(&fixture.repository), before);
    assert!(!snapshot.refresh_required);
}

#[test]
fn refresh_removes_disappeared_context_and_item_rows() {
    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    support::write_document_source(&fixture.root, "docs/visible.md");
    enabled
        .service
        .refresh_repository(refresh_request!(&fixture.root))
        .unwrap();
    fs::remove_file(fixture.root.join("docs/visible.md")).unwrap();

    let RefreshOutcome::Refreshed { snapshot } = enabled
        .service
        .refresh_repository(refresh_request!(&fixture.root))
        .unwrap()
    else {
        panic!("expected stable refresh");
    };

    assert!(snapshot.items.is_empty());
    assert_eq!(snapshot.contexts.len(), 1);
}

#[test]
fn refresh_transaction_failure_retains_prior_rows_and_retries() {
    let fixture = support::born_repository();
    let data = tempfile::tempdir().unwrap();
    let initial = RepositoryService::open_at(data.path()).unwrap();
    initial
        .enable(manyhands::repository::EnableRepositoryRequest {
            root: fixture.root.clone(),
            primary_branch: "main".to_owned(),
            identity: None,
            operation_id: support::operation_id(),
        })
        .unwrap();
    support::write_document_source(&fixture.root, "docs/visible.md");
    let failing =
        support::FailOnce::at(FailurePoint::BeforeIndexTransactionCommit).open_service(data.path());
    let operation_id = support::operation_id();

    assert_eq!(
        failing
            .refresh_repository(refresh_request!(&fixture.root, operation_id))
            .unwrap_err()
            .kind,
        RepositoryErrorKind::InjectedFailure
    );
    assert!(
        initial
            .repository_snapshot(&fixture.root)
            .unwrap()
            .items
            .is_empty()
    );
    let RefreshOutcome::Refreshed { snapshot } = initial
        .refresh_repository(refresh_request!(&fixture.root, operation_id))
        .unwrap()
    else {
        panic!("expected stable retry");
    };
    assert_eq!(snapshot.items.len(), 1);
}

#[test]
fn refresh_sqlite_context_write_failure_preserves_git_and_recovers() {
    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    support::write_document_source(&fixture.root, "docs/visible.md");
    let head = fixture.repository.head().unwrap().target();
    let index = support::index_bytes(&fixture.repository).unwrap();
    enabled
        .service
        .with_registry_connection_for_testing(|connection| {
            connection
                .execute_batch(
                    "CREATE TRIGGER fail_refresh_context_insert BEFORE INSERT ON contexts
             BEGIN SELECT RAISE(ABORT, 'injected context write failure'); END;",
                )
                .unwrap();
        })
        .unwrap();
    let operation_id = support::operation_id();

    let error = enabled
        .service
        .refresh_repository(refresh_request!(&fixture.root, operation_id))
        .unwrap_err();
    assert_eq!(error.kind, RepositoryErrorKind::Sqlite);
    assert_eq!(error.operation, RepositoryOperation::RefreshRepository);
    assert_eq!(fixture.repository.head().unwrap().target(), head);
    assert_eq!(support::index_bytes(&fixture.repository).unwrap(), index);
    assert!(
        !enabled
            .service
            .repository_snapshot(&fixture.root)
            .unwrap()
            .refresh_required
    );

    enabled
        .service
        .with_registry_connection_for_testing(|connection| {
            connection
                .execute_batch("DROP TRIGGER fail_refresh_context_insert;")
                .unwrap();
        })
        .unwrap();
    let RefreshOutcome::Refreshed { snapshot } = enabled
        .service
        .refresh_repository(refresh_request!(&fixture.root, operation_id))
        .unwrap()
    else {
        panic!("expected retry recovery")
    };
    assert_eq!(snapshot.items.len(), 1);
    assert!(!snapshot.refresh_required);
}

#[test]
fn refresh_after_observation_failure_preserves_prior_rows_for_retry() {
    let fixture = support::born_repository();
    let data = tempfile::tempdir().unwrap();
    let initial = RepositoryService::open_at(data.path()).unwrap();
    initial
        .enable(manyhands::repository::EnableRepositoryRequest {
            root: fixture.root.clone(),
            primary_branch: "main".to_owned(),
            identity: None,
            operation_id: support::operation_id(),
        })
        .unwrap();
    let failing =
        support::FailOnce::at(FailurePoint::AfterContextObservation).open_service(data.path());
    let operation_id = support::operation_id();

    assert_eq!(
        failing
            .refresh_repository(refresh_request!(&fixture.root, operation_id))
            .unwrap_err()
            .kind,
        RepositoryErrorKind::InjectedFailure
    );
    assert!(
        !initial
            .repository_snapshot(&fixture.root)
            .unwrap()
            .refresh_required
    );
    assert!(matches!(
        initial
            .refresh_repository(refresh_request!(&fixture.root, operation_id))
            .unwrap(),
        RefreshOutcome::Refreshed { .. }
    ));
}

#[test]
fn refresh_scan_race_retains_previous_rows_then_converges_on_retry() {
    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    let document = support::write_document_source(&fixture.root, "docs/visible.md");
    enabled
        .service
        .refresh_repository(refresh_request!(&fixture.root))
        .unwrap();
    support::items::write_again(&document);
    enabled.service.set_observation_hook_for_testing({
        let document = document.clone();
        move || fs::write(document, "ordinary markdown\n").unwrap()
    });
    let operation_id = support::operation_id();

    assert!(matches!(
        enabled
            .service
            .refresh_repository(refresh_request!(&fixture.root, operation_id))
            .unwrap(),
        RefreshOutcome::RetryRequired {
            context: Some(_),
            ..
        }
    ));
    let retained = enabled.service.repository_snapshot(&fixture.root).unwrap();
    assert_eq!(retained.items.len(), 1);
    assert!(retained.refresh_required);

    let RefreshOutcome::Refreshed { snapshot } = enabled
        .service
        .refresh_repository(refresh_request!(&fixture.root, operation_id))
        .unwrap()
    else {
        panic!("expected stable retry");
    };
    assert!(snapshot.items.is_empty());
    assert!(!snapshot.refresh_required);
    assert!(
        !snapshot
            .problems
            .iter()
            .any(|problem| problem.code == "retry-required")
    );
}

#[test]
fn refresh_does_not_mutate_git_or_canonical_content() {
    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    support::write_document_source(&fixture.root, "docs/visible.md");
    let before = available_state(&fixture, enabled.data_directory.path());
    let index = support::index_bytes(&fixture.repository).unwrap();

    enabled
        .service
        .refresh_repository(refresh_request!(&fixture.root))
        .unwrap();

    assert_eq!(
        available_state(&fixture, enabled.data_directory.path()).head,
        before.head
    );
    assert_eq!(
        fs::read_to_string(fixture.root.join("docs/visible.md")).unwrap(),
        support::document_source()
    );
    assert_eq!(support::index_bytes(&fixture.repository).unwrap(), index);
}

#[test]
fn no_mutation_refresh_preserves_root_and_linked_worktree_state() {
    let (fixture, enabled) = repository_with_primary_and_context_content();
    let before = support::repository_and_worktree_snapshot(&fixture);

    enabled
        .service
        .refresh_repository(refresh_request!(&fixture.root))
        .unwrap();

    assert_eq!(support::repository_and_worktree_snapshot(&fixture), before);
}

#[test]
fn no_mutation_healthy_rebuild_preserves_root_and_linked_worktree_state() {
    let (fixture, enabled) = repository_with_primary_and_context_content();
    let before = support::repository_and_worktree_snapshot(&fixture);

    enabled
        .service
        .rebuild_repository(rebuild_request!(&fixture.root))
        .unwrap();

    assert_eq!(support::repository_and_worktree_snapshot(&fixture), before);
}

#[test]
fn no_mutation_corrupt_rebuild_preserves_root_and_linked_worktree_state() {
    let (fixture, enabled) = repository_with_primary_and_context_content();
    let data = enabled.data_directory.path();
    fs::remove_file(data.join("manyhands.sqlite3")).unwrap();
    fs::write(data.join("manyhands.sqlite3"), b"not sqlite").unwrap();
    let service = RepositoryService::open_at(data).unwrap();
    let before = support::repository_and_worktree_snapshot(&fixture);

    service
        .rebuild_repository(rebuild_request!(&fixture.root))
        .unwrap();

    assert_eq!(support::repository_and_worktree_snapshot(&fixture), before);
}

#[test]
fn no_mutation_invalid_source_observation_preserves_root_and_linked_worktree_state() {
    let (fixture, enabled) = repository_with_primary_and_context_content();
    symlink_file("missing.md", fixture.root.join("docs/inaccessible.md")).unwrap();
    let before = support::repository_and_worktree_snapshot(&fixture);

    let operation_id = support::operation_id();
    let RefreshOutcome::Refreshed { snapshot } = enabled
        .service
        .refresh_repository(refresh_request!(&fixture.root, operation_id))
        .unwrap()
    else {
        panic!("expected stable diagnostic refresh")
    };

    let root = fixture.root.canonicalize().unwrap();
    assert!(
        snapshot
            .problems
            .iter()
            .any(|problem| problem.code == "source"
                && problem.context.as_deref() == Some(root.as_path())
                && problem.path.as_deref() == Some(Path::new("docs/inaccessible.md")))
    );
    assert_stored_diagnostic(&enabled.service, &root, "source", "docs/inaccessible.md");
    let rows_before = stored_diagnostics(&enabled.service);
    assert_eq!(
        enabled.service.repository_snapshot(&fixture.root).unwrap(),
        snapshot
    );
    assert_eq!(
        enabled
            .service
            .refresh_repository(refresh_request!(&fixture.root, operation_id))
            .unwrap(),
        RefreshOutcome::IndexPending { root }
    );
    assert_eq!(
        enabled.service.repository_snapshot(&fixture.root).unwrap(),
        snapshot
    );
    assert_eq!(stored_diagnostics(&enabled.service), rows_before);

    assert_eq!(support::repository_and_worktree_snapshot(&fixture), before);
}

fn assert_stored_diagnostic(service: &RepositoryService, context: &Path, code: &str, path: &str) {
    service
        .with_registry_connection_for_testing(|connection| {
            let count: i64 = connection.query_row(
            "SELECT COUNT(*) FROM problems JOIN contexts ON contexts.id = problems.context_id
             WHERE contexts.worktree_path = ?1 AND problems.code = ?2 AND problems.path = ?3",
            params![context.to_str().unwrap(), code, path], |row| row.get(0)).unwrap();
            assert_eq!(count, 1);
        })
        .unwrap();
}

type StoredDiagnostic = (Option<String>, Option<String>, String, String, i64);

fn stored_diagnostics(service: &RepositoryService) -> Vec<StoredDiagnostic> {
    service.with_registry_connection_for_testing(|connection| {
        connection.prepare("SELECT contexts.worktree_path, problems.path, problems.code, problems.guidance, problems.observed_at
            FROM problems LEFT JOIN contexts ON contexts.id = problems.context_id ORDER BY problems.id").unwrap()
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)))
            .unwrap().collect::<Result<Vec<_>, _>>().unwrap()
    }).unwrap()
}

#[cfg(unix)]
#[test]
fn non_utf8_source_diagnostic_remains_visible_with_readable_root_and_context() {
    use std::os::unix::ffi::OsStringExt;
    let (fixture, enabled) = repository_with_primary_and_context_content();
    let root = fixture.root.canonicalize().unwrap();
    let primary_id = "01ARZ3NDEKTSV4RRFFQ69G5FC9"
        .parse::<canonical::ItemId>()
        .unwrap();
    fs::write(
        fixture.root.join("docs/primary.md"),
        document_source_with(&primary_id, "Readable primary"),
    )
    .unwrap();
    let name = std::ffi::OsString::from_vec(b"private-path-\xff.md".to_vec());
    let RefreshOutcome::Refreshed { snapshot: readable } = enabled
        .service
        .refresh_repository(refresh_request!(&fixture.root))
        .unwrap()
    else {
        panic!("expected readable fixture snapshot");
    };
    assert_readable_root_and_context(&readable, &root, &primary_id);
    assert!(readable.problems.is_empty());
    let filesystem_before = support::repository_and_worktree_snapshot(&fixture);
    let git_before = support::repository_git_file_bytes(&fixture);
    let cache_before = available_state(&fixture, enabled.data_directory.path());
    let created = match symlink_file("missing.md", fixture.root.join("docs").join(name)) {
        Ok(()) => true,
        Err(error) => {
            assert!(
                cfg!(target_os = "macos") && error.raw_os_error() == Some(libc::EILSEQ),
                "invalid-byte source fixture creation failed unexpectedly: {error}"
            );
            // APFS rejects this name before the application observes it. This proves the
            // native filesystem boundary and nonmutation, not NULL-path production.
            assert!(support::repository_and_worktree_snapshot(&fixture) == filesystem_before);
            assert!(support::repository_git_file_bytes(&fixture) == git_before);
            assert!(available_state(&fixture, enabled.data_directory.path()) == cache_before);
            for _ in 0..2 {
                let snapshot = enabled.service.repository_snapshot(&fixture.root).unwrap();
                assert_readable_root_and_context(&snapshot, &root, &primary_id);
                assert_eq!(snapshot, readable);
            }
            assert!(available_state(&fixture, enabled.data_directory.path()) == cache_before);
            assert!(support::repository_and_worktree_snapshot(&fixture) == filesystem_before);
            assert!(support::repository_git_file_bytes(&fixture) == git_before);
            false
        }
    };
    if created {
        let before = support::repository_and_worktree_snapshot(&fixture);

        for rebuild in [false, true] {
            let operation_id = support::operation_id();
            let outcome = if rebuild {
                enabled
                    .service
                    .rebuild_repository(rebuild_request!(&fixture.root, operation_id))
                    .map(|snapshot| RefreshOutcome::Refreshed { snapshot })
            } else {
                enabled
                    .service
                    .refresh_repository(refresh_request!(&fixture.root, operation_id))
            };
            let RefreshOutcome::Refreshed { snapshot } =
                outcome.expect("unrepresentable diagnostic does not reject readable contexts")
            else {
                panic!("expected readable diagnostic snapshot");
            };
            assert_readable_root_and_context(&snapshot, &root, &primary_id);
            assert_eq!(snapshot.problems.len(), 1);
            let problem = &snapshot.problems[0];
            assert_eq!(problem.context.as_deref(), Some(root.as_path()));
            assert_eq!(problem.path, None);
            assert_eq!(problem.code, "source");
            assert_eq!(problem.guidance, "symbolic links are not canonical sources");
            assert_eq!(
                stored_diagnostics(&enabled.service),
                vec![(
                    Some(root.to_str().unwrap().to_owned()),
                    None,
                    problem.code.clone(),
                    problem.guidance.clone(),
                    problem.observed_at.unix_timestamp()
                )]
            );
            assert!(!format!("{snapshot:?}").contains("private-path-"));
            assert_eq!(
                enabled.service.repository_snapshot(&fixture.root).unwrap(),
                snapshot
            );
            let rows_before = stored_diagnostics(&enabled.service);
            if !rebuild {
                let replay = enabled
                    .service
                    .refresh_repository(refresh_request!(&fixture.root, operation_id))
                    .unwrap();
                assert_eq!(replay, RefreshOutcome::IndexPending { root: root.clone() });
            }
            assert_eq!(
                enabled.service.repository_snapshot(&fixture.root).unwrap(),
                snapshot
            );
            assert_eq!(stored_diagnostics(&enabled.service), rows_before);
            assert!(
                support::repository_and_worktree_snapshot(&fixture) == before,
                "diagnostic observation or replay mutated canonical or Git state"
            );
            assert!(support::repository_git_file_bytes(&fixture) == git_before);
            support::assert_operation_records_hold_no_content(enabled.data_directory.path());
        }
    }
}

fn assert_readable_root_and_context(
    snapshot: &RepositorySnapshot,
    root: &Path,
    primary_id: &canonical::ItemId,
) {
    assert!(!snapshot.refresh_required);
    assert_eq!(snapshot.contexts.len(), 2);
    assert_eq!(snapshot.items.len(), 2);
    assert!(snapshot.items.iter().any(|item| &item.id == primary_id
        && item.context == root
        && item.path == Path::new("docs/primary.md")
        && item.title == "Readable primary"));
    let active = context_worktree(root, &support::document_id());
    assert!(
        snapshot
            .items
            .iter()
            .any(|item| item.id == support::document_id()
                && item.context == active
                && item.path == Path::new("docs/active.md")
                && item.title == "Active")
    );
}

#[test]
fn cached_null_diagnostic_path_decodes_with_readable_root_and_context_without_mutation() {
    let (fixture, enabled) = repository_with_primary_and_context_content();
    let root = fixture.root.canonicalize().unwrap();
    let primary_id = "01ARZ3NDEKTSV4RRFFQ69G5FC9"
        .parse::<canonical::ItemId>()
        .unwrap();
    fs::write(
        fixture.root.join("docs/primary.md"),
        document_source_with(&primary_id, "Readable primary"),
    )
    .unwrap();
    let RefreshOutcome::Refreshed { snapshot: readable } = enabled
        .service
        .refresh_repository(refresh_request!(&fixture.root))
        .unwrap()
    else {
        panic!("expected readable fixture snapshot");
    };
    assert_readable_root_and_context(&readable, &root, &primary_id);
    assert!(readable.problems.is_empty());
    // This is portable cache-decoder coverage, not a fabricated filesystem observation.
    enabled
        .service
        .with_registry_connection_for_testing(|connection| {
            assert_eq!(connection.execute(
            "INSERT INTO problems (repository_id, context_id, path, code, guidance, observed_at)
             SELECT repository_id, id, NULL, 'source', 'symbolic links are not canonical sources', 1
             FROM contexts WHERE worktree_path = ?1",
            [root.to_str().unwrap()],
        ).unwrap(), 1);
        })
        .unwrap();
    let connection =
        Connection::open(enabled.data_directory.path().join("manyhands.sqlite3")).unwrap();
    connection
        .execute_batch("PRAGMA journal_mode=DELETE")
        .unwrap();
    drop(connection);
    let rows_before = stored_diagnostics(&enabled.service);
    assert_eq!(
        rows_before,
        vec![(
            Some(root.to_str().unwrap().to_owned()),
            None,
            "source".to_owned(),
            "symbolic links are not canonical sources".to_owned(),
            1
        )]
    );
    let cache_before = available_state(&fixture, enabled.data_directory.path());
    let filesystem_before = support::repository_and_worktree_snapshot(&fixture);
    let git_before = support::repository_git_file_bytes(&fixture);
    let mut expected = readable;
    expected.problems.push(DiscoveryProblem {
        context: Some(root.clone()),
        path: None,
        code: "source".to_owned(),
        guidance: "symbolic links are not canonical sources".to_owned(),
        observed_at: OffsetDateTime::from_unix_timestamp(1).unwrap(),
    });
    for _ in 0..2 {
        let snapshot = enabled.service.repository_snapshot(&fixture.root).unwrap();
        assert_readable_root_and_context(&snapshot, &root, &primary_id);
        assert_eq!(snapshot, expected);
        assert_eq!(stored_diagnostics(&enabled.service), rows_before);
    }
    assert!(available_state(&fixture, enabled.data_directory.path()) == cache_before);
    assert!(support::repository_and_worktree_snapshot(&fixture) == filesystem_before);
    assert!(support::repository_git_file_bytes(&fixture) == git_before);
}

#[cfg(unix)]
#[test]
fn diagnostic_persistence_does_not_rewrite_literal_unix_backslashes() {
    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    fs::create_dir_all(fixture.root.join("docs")).unwrap();
    symlink_file("missing.md", fixture.root.join("docs/private\\name.md")).unwrap();
    fs::write(fixture.root.join("docs/plain\\name.md"), "not a document\n").unwrap();
    let RefreshOutcome::Refreshed { snapshot } = enabled
        .service
        .refresh_repository(refresh_request!(&fixture.root))
        .unwrap()
    else {
        panic!("expected a refreshed snapshot");
    };
    let reported = snapshot
        .problems
        .iter()
        .filter_map(|problem| problem.path.as_deref())
        .collect::<Vec<_>>();
    assert!(
        reported.contains(&Path::new("docs/private\\name.md")),
        "{reported:?}"
    );
    // A rebuilt snapshot of the stored index reads the same paths back.
    let again = enabled.service.repository_snapshot(&fixture.root).unwrap();
    assert_eq!(again.problems, snapshot.problems);
    enabled
        .service
        .rebuild_repository(rebuild_request!(&fixture.root))
        .unwrap();
}

#[test]
fn cached_diagnostic_paths_decode_strictly_without_mutating_or_repairing_rows() {
    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    let root = fixture.root.canonicalize().unwrap();
    let absolute = root.join("private-path.md").to_str().unwrap().to_owned();
    for (path, valid) in [
        ("docs/private-path.md", true),
        ("docs\\private-path.md", !cfg!(windows)),
        (absolute.as_str(), false),
        ("../private-path.md", false),
        ("docs/../private-path.md", false),
        ("docs/./private-path.md", false),
    ] {
        enabled.service.with_registry_connection_for_testing(|connection| {
            connection.execute("DELETE FROM problems", []).unwrap();
            for code in ["source", "context"] {
                connection.execute("INSERT INTO problems (repository_id, context_id, path, code, guidance, observed_at)
                    SELECT repository_id, id, ?1, ?2, 'fixed guidance', 1 FROM contexts WHERE worktree_path = ?3",
                    params![path, code, root.to_str().unwrap()]).unwrap();
            }
        }).unwrap();
        let connection =
            Connection::open(enabled.data_directory.path().join("manyhands.sqlite3")).unwrap();
        connection
            .execute_batch("PRAGMA journal_mode=DELETE")
            .unwrap();
        drop(connection);
        let cache_before = available_state(&fixture, enabled.data_directory.path());
        let git_before = support::repository_and_worktree_snapshot(&fixture);
        for _ in 0..2 {
            let result = enabled.service.repository_snapshot(&fixture.root);
            if valid {
                let snapshot = result.unwrap();
                assert_eq!(snapshot.problems.len(), 2);
                for problem in &snapshot.problems {
                    assert_eq!(problem.context.as_deref(), Some(root.as_path()));
                    assert_eq!(problem.path.as_deref(), Some(Path::new(path)));
                    assert_eq!(problem.guidance, "fixed guidance");
                }
                assert_eq!(
                    snapshot
                        .problems
                        .iter()
                        .map(|p| p.code.as_str())
                        .collect::<Vec<_>>(),
                    ["context", "source"]
                );
            } else {
                let error = result.unwrap_err();
                assert_eq!(error.kind, RepositoryErrorKind::IndexUnavailable);
                assert_eq!(error.operation, RepositoryOperation::RepositorySnapshot);
                assert_eq!(
                    error.to_string(),
                    "repository operation RepositorySnapshot failed (IndexUnavailable): stored relative path is invalid"
                );
                assert!(std::error::Error::source(&error).is_none());
                assert!(!format!("{error:?}").contains("private-path"));
            }
        }
        assert!(
            available_state(&fixture, enabled.data_directory.path()) == cache_before,
            "diagnostic read mutated cache files"
        );
        assert_eq!(
            support::repository_and_worktree_snapshot(&fixture),
            git_before
        );
    }
}

#[test]
fn no_mutation_sqlite_persistence_failure_preserves_root_and_linked_worktree_state() {
    let (fixture, enabled) = repository_with_primary_and_context_content();
    enabled
        .service
        .with_registry_connection_for_testing(|connection| {
            connection
                .execute_batch(
                    "CREATE TRIGGER fail_no_mutation_refresh BEFORE INSERT ON contexts
                     BEGIN SELECT RAISE(ABORT, 'injected persistence failure'); END;",
                )
                .unwrap();
        })
        .unwrap();
    let before = support::repository_and_worktree_snapshot(&fixture);

    assert_eq!(
        enabled
            .service
            .refresh_repository(refresh_request!(&fixture.root))
            .unwrap_err()
            .kind,
        RepositoryErrorKind::Sqlite
    );

    assert_eq!(support::repository_and_worktree_snapshot(&fixture), before);
}

#[test]
fn no_mutation_scan_race_retry_preserves_state_after_external_change() {
    let (fixture, enabled) = repository_with_primary_and_context_content();
    let document = fixture.root.join("docs/primary.md");
    let root = fixture.root.clone();
    let observed = Arc::new(Mutex::new(None));
    enabled.service.set_observation_hook_for_testing({
        let observed = Arc::clone(&observed);
        move || {
            fs::write(&document, "ordinary markdown\n").unwrap();
            *observed.lock().unwrap() = Some(support::repository_and_worktree_snapshot_at(&root));
        }
    });

    assert!(matches!(
        enabled
            .service
            .refresh_repository(refresh_request!(&fixture.root))
            .unwrap(),
        RefreshOutcome::RetryRequired { .. }
    ));

    assert_eq!(
        support::repository_and_worktree_snapshot(&fixture),
        observed.lock().unwrap().take().unwrap()
    );
}

#[test]
fn fixture_snapshot_detects_head_and_symlink_target_changes_without_following_links() {
    let fixture = support::born_repository();
    let initial = support::repository_and_worktree_snapshot(&fixture);
    let initial_oid = fixture.repository.head().unwrap().target().unwrap();
    assert!(matches!(
        &initial.root.head,
        support::HeadState::Attached {
            symbolic_target,
            target,
        } if symbolic_target == "refs/heads/main" && *target == initial_oid
    ));

    let commit = fixture.repository.head().unwrap().peel_to_commit().unwrap();
    fixture.repository.branch("other", &commit, false).unwrap();
    fixture.repository.set_head("refs/heads/other").unwrap();
    let attached = support::repository_and_worktree_snapshot(&fixture);

    assert_ne!(attached, initial);
    assert!(matches!(
        &attached.root.head,
        support::HeadState::Attached {
            symbolic_target,
            target,
        } if symbolic_target == "refs/heads/other" && *target == initial_oid
    ));

    fixture.repository.set_head_detached(initial_oid).unwrap();
    let detached = support::repository_and_worktree_snapshot(&fixture);

    assert_ne!(detached, attached);
    assert!(matches!(
        detached.root.head,
        support::HeadState::Detached { target } if target == initial_oid
    ));

    let link = fixture.root.join("docs/link.md");
    fs::create_dir_all(link.parent().unwrap()).unwrap();
    symlink_file("first-target.md", &link).unwrap();
    let first_link = support::repository_and_worktree_snapshot(&fixture);
    assert!(matches!(
        first_link.root.files.get(Path::new("docs/link.md")),
        Some(support::FilesystemEntry::Symlink { target }) if target == Path::new("first-target.md")
    ));

    fs::remove_file(&link).unwrap();
    symlink_file("second-target.md", &link).unwrap();
    let second_link = support::repository_and_worktree_snapshot(&fixture);

    assert_ne!(second_link, first_link);
    fs::remove_file(&link).unwrap();
    fs::write(&link, "replacement file\n").unwrap();
    let replacement_file = support::repository_and_worktree_snapshot(&fixture);

    assert_ne!(replacement_file, second_link);
    assert!(matches!(
        replacement_file.root.files.get(Path::new("docs/link.md")),
        Some(support::FilesystemEntry::File { bytes }) if bytes == b"replacement file\n"
    ));
}

fn repository_with_primary_and_context_content()
-> (support::TestRepository, support::EnabledRepository) {
    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    let mut index = fixture.repository.index().unwrap();
    index.add_path(Path::new(".manyhands/config.toml")).unwrap();
    index.write().unwrap();
    enabled
        .service
        .save_document(SaveDocumentRequest {
            target: AuthoringTarget {
                root: fixture.root.clone(),
                kind: AuthoringKind::Document,
                item_id: support::document_id(),
                intent: ContextIntent::Create,
                operation_id: support::operation_id(),
            },
            source_path: None,
            destination_path: PathBuf::from("docs/active.md"),
            draft: DocumentDraft {
                title: "Active".to_owned(),
                body: String::new(),
            },
            expected_source: None,
            expected_destination: manyhands::repository::ExpectedPathObservation::Missing,
        })
        .unwrap();
    support::write_document_source(&fixture.root, "docs/primary.md");
    (fixture, enabled)
}

fn commit_count(repository: &git2::Repository) -> usize {
    repository.revwalk().unwrap().count()
}

fn refresh_operation_states(service: &RepositoryService) -> Vec<(String, Option<String>)> {
    service
        .with_registry_connection_for_testing(|connection| {
            connection
                .prepare("SELECT state, context_path FROM operation_records WHERE action = 'refresh' ORDER BY id")
                .unwrap()
                .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap()
        })
        .unwrap()
}

fn refresh_operation_progress(service: &RepositoryService) -> (String, i64) {
    service.with_registry_connection_for_testing(|connection| {
        connection.query_row(
            "SELECT state, persisted_context_count FROM operation_records WHERE action = 'refresh' ORDER BY id DESC LIMIT 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        ).unwrap()
    }).unwrap()
}

#[test]
fn refresh_does_not_persist_private_markdown_while_detecting_source_races() {
    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    let private_body = "PRIVATE-MARKDOWN-BODY-01ARZ3NDEKTSV4RRFFQ69G5FAZ";
    let document = fixture.root.join("docs/private.md");
    let source = format!("{}\n{private_body}\n", support::document_source());
    fs::create_dir_all(document.parent().unwrap()).unwrap();
    fs::write(&document, &source).unwrap();

    enabled
        .service
        .refresh_repository(refresh_request!(&fixture.root))
        .unwrap();
    support::assert_operation_records_hold_no_content(enabled.data_directory.path());

    let changed_source = source.replace(private_body, "changed private Markdown body");
    support::items::write_again(&document);
    enabled
        .service
        .set_observation_hook_for_testing(move || fs::write(document, changed_source).unwrap());
    let operation_id = support::operation_id();
    assert!(matches!(
        enabled
            .service
            .refresh_repository(refresh_request!(&fixture.root, operation_id))
            .unwrap(),
        RefreshOutcome::RetryRequired { .. }
    ));

    enabled
        .service
        .refresh_repository(refresh_request!(&fixture.root, operation_id))
        .unwrap();
    support::assert_operation_records_hold_no_content(enabled.data_directory.path());
}

#[test]
fn refresh_records_each_stable_context_persisted_before_completion() {
    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    let mut index = fixture.repository.index().unwrap();
    index.add_path(Path::new(".manyhands/config.toml")).unwrap();
    index.write().unwrap();
    enabled
        .service
        .save_document(SaveDocumentRequest {
            target: AuthoringTarget {
                root: fixture.root.clone(),
                kind: AuthoringKind::Document,
                item_id: support::document_id(),
                intent: ContextIntent::Create,
                operation_id: support::operation_id(),
            },
            source_path: None,
            destination_path: PathBuf::from("docs/active.md"),
            draft: DocumentDraft {
                title: "Active".to_owned(),
                body: String::new(),
            },
            expected_source: None,
            expected_destination: manyhands::repository::ExpectedPathObservation::Missing,
        })
        .unwrap();

    enabled
        .service
        .refresh_repository(refresh_request!(&fixture.root))
        .unwrap();

    assert_eq!(
        refresh_operation_progress(&enabled.service),
        ("completed".to_owned(), 2)
    );
}

#[test]
fn refresh_removes_rows_for_a_stably_disappeared_active_worktree() {
    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    let mut index = fixture.repository.index().unwrap();
    index.add_path(Path::new(".manyhands/config.toml")).unwrap();
    index.write().unwrap();
    enabled
        .service
        .save_document(SaveDocumentRequest {
            target: AuthoringTarget {
                root: fixture.root.clone(),
                kind: AuthoringKind::Document,
                item_id: support::document_id(),
                intent: ContextIntent::Create,
                operation_id: support::operation_id(),
            },
            source_path: None,
            destination_path: PathBuf::from("docs/active.md"),
            draft: DocumentDraft {
                title: "Active".to_owned(),
                body: String::new(),
            },
            expected_source: None,
            expected_destination: manyhands::repository::ExpectedPathObservation::Missing,
        })
        .unwrap();
    support::write_ticket_source(
        &fixture.root,
        ".manyhands/tickets/01ARZ3NDEKTSV4RRFFQ69G5FAW/ticket.md",
    );
    enabled
        .service
        .refresh_repository(refresh_request!(&fixture.root))
        .unwrap();
    let active = fixture
        .root
        .join(".manyhands/worktrees/01ARZ3NDEKTSV4RRFFQ69G5FAV");
    fs::remove_dir_all(&active).unwrap();
    fixture
        .repository
        .find_worktree("01ARZ3NDEKTSV4RRFFQ69G5FAV")
        .unwrap()
        .prune(None)
        .unwrap();
    // Its branch goes with it: a branch left behind is a context with no
    // worktree, which a refresh lists.
    fixture
        .repository
        .find_branch(
            "manyhands/document/01ARZ3NDEKTSV4RRFFQ69G5FAV",
            git2::BranchType::Local,
        )
        .unwrap()
        .delete()
        .unwrap();

    let RefreshOutcome::Refreshed { snapshot } = enabled
        .service
        .refresh_repository(refresh_request!(&fixture.root))
        .unwrap()
    else {
        panic!("expected stable absence")
    };
    assert_eq!(snapshot.contexts.len(), 1);
    assert_eq!(snapshot.items.len(), 1);
    assert_eq!(snapshot.items[0].kind, AuthoringKind::Ticket);
    enabled
        .service
        .with_registry_connection_for_testing(|connection| {
            assert_eq!(
                connection
                    .query_row("SELECT COUNT(*) FROM contexts", [], |row| row
                        .get::<_, i64>(0))
                    .unwrap(),
                1
            );
            assert_eq!(
                connection
                    .query_row("SELECT COUNT(*) FROM discovered_comments", [], |row| row
                        .get::<_, i64>(0))
                    .unwrap(),
                0
            );
            assert_eq!(
                connection
                    .query_row(
                        "SELECT COUNT(*) FROM problems WHERE context_id IS NOT NULL",
                        [],
                        |row| row.get::<_, i64>(0)
                    )
                    .unwrap(),
                0
            );
        })
        .unwrap();
}

#[test]
fn refresh_active_worktree_race_keeps_prior_active_rows_and_updates_root() {
    let fixture = support::born_repository();
    assert_active_worktree_race_preserves_rows(&fixture);
}

#[test]
fn refresh_active_worktree_race_with_symlink_parent_preserves_rows() {
    let (_parent, fixture) = repository_with_symlinked_parent();
    assert_active_worktree_race_preserves_rows(&fixture);
}

fn assert_active_worktree_race_preserves_rows(fixture: &support::TestRepository) {
    let root = fixture.root.canonicalize().unwrap();
    let enabled = support::enabled_repository(fixture);
    let mut index = fixture.repository.index().unwrap();
    index.add_path(Path::new(".manyhands/config.toml")).unwrap();
    index.write().unwrap();
    enabled
        .service
        .save_document(SaveDocumentRequest {
            target: AuthoringTarget {
                root: fixture.root.clone(),
                kind: AuthoringKind::Document,
                item_id: support::document_id(),
                intent: ContextIntent::Create,
                operation_id: support::operation_id(),
            },
            source_path: None,
            destination_path: PathBuf::from("docs/active.md"),
            draft: DocumentDraft {
                title: "Active".to_owned(),
                body: String::new(),
            },
            expected_source: None,
            expected_destination: manyhands::repository::ExpectedPathObservation::Missing,
        })
        .unwrap();
    let ticket = fixture
        .root
        .join(".manyhands/tickets/01ARZ3NDEKTSV4RRFFQ69G5FAW/ticket.md");
    fs::create_dir_all(ticket.parent().unwrap()).unwrap();
    fs::write(&ticket, support::ticket_source()).unwrap();
    enabled
        .service
        .refresh_repository(refresh_request!(&fixture.root))
        .unwrap();
    fs::write(
        &ticket,
        support::ticket_source().replace("Fixture ticket", "Updated ticket"),
    )
    .unwrap();
    let active = fixture
        .root
        .join(".manyhands/worktrees/01ARZ3NDEKTSV4RRFFQ69G5FAV/docs/active.md");
    let changed_active = fs::read_to_string(&active)
        .unwrap()
        .replace("title: Active", "title: Changed");
    support::items::write_again(&active);
    enabled
        .service
        .set_observation_hook_for_testing(move || fs::write(active, changed_active).unwrap());
    let operation_id = support::operation_id();

    let RefreshOutcome::RetryRequired {
        context: Some(context),
        ..
    } = enabled
        .service
        .refresh_repository(refresh_request!(&fixture.root, operation_id))
        .unwrap()
    else {
        panic!("expected active retry")
    };
    assert_eq!(
        context,
        root.join(".manyhands/worktrees/01ARZ3NDEKTSV4RRFFQ69G5FAV")
    );
    let snapshot = enabled.service.repository_snapshot(&fixture.root).unwrap();
    assert!(
        snapshot
            .items
            .iter()
            .any(|item| item.title == "Updated ticket")
    );
    assert!(snapshot.items.iter().any(|item| item.title == "Active"));

    let RefreshOutcome::Refreshed { snapshot } = enabled
        .service
        .refresh_repository(refresh_request!(&fixture.root, operation_id))
        .unwrap()
    else {
        panic!("expected stable retry")
    };
    assert!(snapshot.items.iter().any(|item| item.title == "Changed"));
    assert!(
        snapshot
            .items
            .iter()
            .any(|item| item.title == "Updated ticket")
    );
}

#[test]
fn refresh_retry_replaces_a_previously_persisted_context_when_its_observation_changes() {
    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    let root_ticket = fixture
        .root
        .join(".manyhands/tickets/01ARZ3NDEKTSV4RRFFQ69G5FAW/ticket.md");
    fs::create_dir_all(root_ticket.parent().unwrap()).unwrap();
    fs::write(&root_ticket, support::ticket_source()).unwrap();
    let mut index = fixture.repository.index().unwrap();
    index.add_path(Path::new(".manyhands/config.toml")).unwrap();
    index.write().unwrap();
    enabled
        .service
        .save_document(SaveDocumentRequest {
            target: AuthoringTarget {
                root: fixture.root.clone(),
                kind: AuthoringKind::Document,
                item_id: support::document_id(),
                intent: ContextIntent::Create,
                operation_id: support::operation_id(),
            },
            source_path: None,
            destination_path: PathBuf::from("docs/active.md"),
            draft: DocumentDraft {
                title: "Active".to_owned(),
                body: String::new(),
            },
            expected_source: None,
            expected_destination: manyhands::repository::ExpectedPathObservation::Missing,
        })
        .unwrap();
    enabled
        .service
        .refresh_repository(refresh_request!(&fixture.root))
        .unwrap();
    let active = fixture
        .root
        .join(".manyhands/worktrees/01ARZ3NDEKTSV4RRFFQ69G5FAV/docs/active.md");
    let active_changed = fs::read_to_string(&active)
        .unwrap()
        .replace("title: Active", "title: Raced");
    support::items::write_again(&active);
    enabled
        .service
        .set_observation_hook_for_testing(move || fs::write(active, active_changed).unwrap());
    let operation_id = support::operation_id();
    assert!(matches!(
        enabled
            .service
            .refresh_repository(refresh_request!(&fixture.root, operation_id))
            .unwrap(),
        RefreshOutcome::RetryRequired { .. }
    ));
    fs::write(
        &root_ticket,
        support::ticket_source().replace("Fixture ticket", "Retry ticket"),
    )
    .unwrap();

    let RefreshOutcome::Refreshed { snapshot } = enabled
        .service
        .refresh_repository(refresh_request!(&fixture.root, operation_id))
        .unwrap()
    else {
        panic!("expected retry")
    };
    assert!(
        snapshot
            .items
            .iter()
            .any(|item| item.title == "Retry ticket")
    );
    assert!(!snapshot.refresh_required);
}

#[test]
fn refresh_retry_replaces_a_persisted_root_when_configuration_problem_changes() {
    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    let mut index = fixture.repository.index().unwrap();
    index.add_path(Path::new(".manyhands/config.toml")).unwrap();
    index.write().unwrap();
    enabled
        .service
        .save_document(SaveDocumentRequest {
            target: AuthoringTarget {
                root: fixture.root.clone(),
                kind: AuthoringKind::Document,
                item_id: support::document_id(),
                intent: ContextIntent::Create,
                operation_id: support::operation_id(),
            },
            source_path: None,
            destination_path: PathBuf::from("docs/active.md"),
            draft: DocumentDraft {
                title: "Active".to_owned(),
                body: String::new(),
            },
            expected_source: None,
            expected_destination: manyhands::repository::ExpectedPathObservation::Missing,
        })
        .unwrap();
    enabled
        .service
        .refresh_repository(refresh_request!(&fixture.root))
        .unwrap();
    let active = fixture
        .root
        .join(".manyhands/worktrees/01ARZ3NDEKTSV4RRFFQ69G5FAV/docs/active.md");
    let changed = fs::read_to_string(&active)
        .unwrap()
        .replace("title: Active", "title: Raced");
    support::items::write_again(&active);
    enabled
        .service
        .set_observation_hook_for_testing(move || fs::write(active, changed).unwrap());
    let operation_id = support::operation_id();
    assert!(matches!(
        enabled
            .service
            .refresh_repository(refresh_request!(&fixture.root, operation_id))
            .unwrap(),
        RefreshOutcome::RetryRequired { .. }
    ));
    fs::write(fixture.root.join(".manyhands/config.toml"), "not = [valid").unwrap();

    let RefreshOutcome::Refreshed { snapshot } = enabled
        .service
        .refresh_repository(refresh_request!(&fixture.root, operation_id))
        .unwrap()
    else {
        panic!("expected retry")
    };
    assert!(matches!(
        snapshot.configuration,
        SnapshotConfiguration::Invalid { .. }
    ));
    assert!(
        snapshot
            .problems
            .iter()
            .any(|problem| problem.code == "malformed-configuration")
    );
    assert!(!snapshot.refresh_required);
}

#[test]
fn refresh_lifecycle_failure_resumes_the_same_operation_to_completion() {
    let fixture = support::born_repository();
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    service
        .enable(manyhands::repository::EnableRepositoryRequest {
            root: fixture.root.clone(),
            primary_branch: "main".to_owned(),
            identity: None,
            operation_id: support::operation_id(),
        })
        .unwrap();
    let failing =
        support::FailOnce::at(FailurePoint::AfterContextObservation).open_service(data.path());
    let operation_id = support::operation_id();
    assert_eq!(
        failing
            .refresh_repository(refresh_request!(&fixture.root, operation_id))
            .unwrap_err()
            .kind,
        RepositoryErrorKind::InjectedFailure
    );
    assert_eq!(
        refresh_operation_states(&service),
        vec![("failed".to_owned(), None)]
    );
    service
        .refresh_repository(refresh_request!(&fixture.root, operation_id))
        .unwrap();
    assert_eq!(
        refresh_operation_states(&service),
        vec![("completed".to_owned(), None)]
    );
}

#[test]
fn refresh_lifecycle_marks_transaction_failure_then_resumes_without_duplicate_record() {
    let fixture = support::born_repository();
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    service
        .enable(manyhands::repository::EnableRepositoryRequest {
            root: fixture.root.clone(),
            primary_branch: "main".to_owned(),
            identity: None,
            operation_id: support::operation_id(),
        })
        .unwrap();
    let failing =
        support::FailOnce::at(FailurePoint::BeforeIndexTransactionCommit).open_service(data.path());
    let operation_id = support::operation_id();
    assert_eq!(
        failing
            .refresh_repository(refresh_request!(&fixture.root, operation_id))
            .unwrap_err()
            .kind,
        RepositoryErrorKind::InjectedFailure
    );
    assert_eq!(
        refresh_operation_states(&service),
        vec![("failed".to_owned(), None)]
    );
    service
        .refresh_repository(refresh_request!(&fixture.root, operation_id))
        .unwrap();
    assert_eq!(
        refresh_operation_states(&service),
        vec![("completed".to_owned(), None)]
    );
}

#[test]
fn refresh_records_only_a_valid_configuration_committed_blob_oid() {
    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    enabled
        .service
        .refresh_repository(refresh_request!(&fixture.root))
        .unwrap();
    let expected = fixture
        .repository
        .head()
        .unwrap()
        .peel_to_tree()
        .unwrap()
        .get_path(Path::new(".manyhands/config.toml"))
        .unwrap()
        .id()
        .to_string();
    enabled
        .service
        .with_registry_connection_for_testing(|connection| {
            let oid: Option<String> = connection
                .query_row("SELECT config_blob_oid FROM repositories", [], |row| {
                    row.get(0)
                })
                .unwrap();
            assert_eq!(oid.as_deref(), Some(expected.as_str()));
        })
        .unwrap();
    fs::remove_file(fixture.root.join(".manyhands/config.toml")).unwrap();
    enabled
        .service
        .refresh_repository(refresh_request!(&fixture.root))
        .unwrap();
    enabled
        .service
        .with_registry_connection_for_testing(|connection| {
            let oid: Option<String> = connection
                .query_row("SELECT config_blob_oid FROM repositories", [], |row| {
                    row.get(0)
                })
                .unwrap();
            let state: String = connection
                .query_row("SELECT state FROM configuration_observations", [], |row| {
                    row.get(0)
                })
                .unwrap();
            assert_eq!(oid, None);
            assert_eq!(state, "missing");
        })
        .unwrap();
    fs::create_dir_all(fixture.root.join(".manyhands")).unwrap();
    fs::write(fixture.root.join(".manyhands/config.toml"), "not = [valid").unwrap();
    enabled
        .service
        .refresh_repository(refresh_request!(&fixture.root))
        .unwrap();
    enabled
        .service
        .with_registry_connection_for_testing(|connection| {
            let oid: Option<String> = connection
                .query_row("SELECT config_blob_oid FROM repositories", [], |row| {
                    row.get(0)
                })
                .unwrap();
            let state: String = connection
                .query_row("SELECT state FROM configuration_observations", [], |row| {
                    row.get(0)
                })
                .unwrap();
            assert_eq!(oid, None);
            assert_eq!(state, "invalid");
        })
        .unwrap();
}

#[test]
fn snapshot_rejects_corrupt_cached_metadata() {
    let fixture = support::born_repository();
    assert_corrupt_cached_metadata_is_rejected(&fixture);
}

#[test]
fn snapshot_corrupt_cached_metadata_with_symlink_parent_is_rejected() {
    let (_parent, fixture) = repository_with_symlinked_parent();
    assert_corrupt_cached_metadata_is_rejected(&fixture);
}

fn assert_corrupt_cached_metadata_is_rejected(fixture: &support::TestRepository) {
    let root = fixture.root.canonicalize().unwrap();
    for corruption in [
        "item-id",
        "path",
        "oid",
        "timestamp",
        "enum",
        "configuration",
        "configuration-branch",
        "title",
        "document-ticket-data",
        "dot-path",
        "backslash-path",
        "active-context-without-item",
        "primary-external-path",
        "active-external-path",
        "active-branch-kind-mismatch",
        "active-branch-id-mismatch",
        "active-path-id-mismatch",
        "global-duplicate-id",
    ] {
        if corruption == "backslash-path" && !cfg!(windows) {
            // A backslash is an ordinary file-name character off Windows.
            continue;
        }
        let data = tempfile::tempdir().unwrap();
        let service = RepositoryService::open_at(data.path()).unwrap();
        service
            .with_registry_connection_for_testing(|connection| {
                connection.execute(
                    "INSERT INTO repositories (root_path, enabled_at, accessibility, config_blob_oid, refresh_required)
                     VALUES (?1, 1, 'accessible', NULL, 0)",
                    [root.to_str().unwrap()],
                )
                .unwrap();
                let repository_id = connection.last_insert_rowid();
                connection.execute(
                    "INSERT INTO contexts (repository_id, kind, branch, worktree_path, head_oid)
                     VALUES (?1, 'primary', 'main', ?2, ?3)",
                    params![repository_id, root.to_str().unwrap(), "0123456789012345678901234567890123456789"],
                )
                .unwrap();
                let context_id = connection.last_insert_rowid();
                connection.execute(
                    "INSERT INTO discovered_items (context_id, item_id, kind, canonical_path, title, activity_at, activity_source)
                     VALUES (?1, ?2, 'document', 'docs/item.md', 'Item', 1, 'git')",
                    params![context_id, support::document_id().to_string()],
                )
                .unwrap();
                let item_row_id = connection.last_insert_rowid();
                match corruption {
                    "item-id" => connection.execute("UPDATE discovered_items SET item_id = 'bad'", []).unwrap(),
                    "path" => connection.execute("UPDATE discovered_items SET canonical_path = '../outside.md'", []).unwrap(),
                    "oid" => connection.execute("UPDATE contexts SET head_oid = 'not-an-oid'", []).unwrap(),
                    "timestamp" => connection.execute("UPDATE discovered_items SET activity_at = ?1", [i64::MAX]).unwrap(),
                    "enum" => connection.execute("UPDATE discovered_items SET kind = 'unknown'", []).unwrap(),
                    "configuration" => connection.execute(
                        "INSERT INTO configuration_observations (repository_id, state, invalid_code, guidance)
                         VALUES (?1, 'invalid', 'unknown', 'repair')",
                        [repository_id],
                    ).unwrap(),
                    "configuration-branch" => connection.execute(
                        "INSERT INTO configuration_observations (repository_id, state, primary_branch)
                         VALUES (?1, 'valid', 'HEAD')",
                        [repository_id],
                    ).unwrap(),
                    "title" => connection.execute("UPDATE discovered_items SET title = ''", []).unwrap(),
                    "document-ticket-data" => connection.execute("UPDATE discovered_items SET ticket_type = 'bug'", []).unwrap(),
                    "dot-path" => connection.execute("UPDATE discovered_items SET canonical_path = 'docs/./item.md'", []).unwrap(),
                    "backslash-path" => connection.execute("UPDATE discovered_items SET canonical_path = 'docs\\item.md'", []).unwrap(),
                    "active-context-without-item" => connection.execute("UPDATE contexts SET kind = 'active'", []).unwrap(),
                    "primary-external-path" => connection.execute(
                        "UPDATE contexts SET worktree_path = '/outside/registered-root'", [],
                    ).unwrap(),
                    "active-external-path" => connection.execute(
                        "UPDATE contexts SET kind = 'active', branch = 'manyhands/document/01ARZ3NDEKTSV4RRFFQ69G5FAV', item_id = ?1, worktree_path = '/outside/registered-root'",
                        [support::document_id().to_string()],
                    ).unwrap(),
                    "active-branch-kind-mismatch" => connection.execute(
                        "UPDATE contexts SET kind = 'active', branch = 'manyhands/ticket/01ARZ3NDEKTSV4RRFFQ69G5FAV', item_id = ?1, worktree_path = ?2",
                        params![support::document_id().to_string(), root.join(".manyhands/worktrees/01ARZ3NDEKTSV4RRFFQ69G5FAV").to_str().unwrap()],
                    ).unwrap(),
                    "active-branch-id-mismatch" => connection.execute(
                        "UPDATE contexts SET kind = 'active', branch = 'manyhands/document/01ARZ3NDEKTSV4RRFFQ69G5FAW', item_id = ?1, worktree_path = ?2",
                        params![support::document_id().to_string(), root.join(".manyhands/worktrees/01ARZ3NDEKTSV4RRFFQ69G5FAV").to_str().unwrap()],
                    ).unwrap(),
                    "active-path-id-mismatch" => connection.execute(
                        "UPDATE contexts SET kind = 'active', branch = 'manyhands/document/01ARZ3NDEKTSV4RRFFQ69G5FAV', item_id = ?1, worktree_path = ?2",
                        params![support::document_id().to_string(), root.join(".manyhands/worktrees/01ARZ3NDEKTSV4RRFFQ69G5FAW").to_str().unwrap()],
                    ).unwrap(),
                    "global-duplicate-id" => connection.execute(
                        "INSERT INTO discovered_comments (item_id, comment_id, canonical_path, created_at)
                         VALUES (?1, ?2, 'comments/duplicate.md', 1)",
                        params![item_row_id, support::document_id().to_string()],
                    ).unwrap(),
                    _ => unreachable!(),
                };
            })
            .unwrap();

        let error = service.repository_snapshot(&fixture.root).unwrap_err();
        assert_eq!(
            error.kind,
            RepositoryErrorKind::IndexUnavailable,
            "{corruption}"
        );
        assert_eq!(
            error.operation,
            RepositoryOperation::RepositorySnapshot,
            "{corruption}"
        );
    }
}

#[test]
fn snapshot_maps_invalid_configuration_observation() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let root = PathBuf::from("/stored/root/does-not-need-to-exist");
    service
        .with_registry_connection_for_testing(|connection| {
            connection.execute(
                "INSERT INTO repositories (root_path, enabled_at, accessibility, config_blob_oid, refresh_required)
                 VALUES (?1, 1, 'accessible', NULL, 0)",
                [root.to_str().unwrap()],
            )
            .unwrap();
            let repository_id = connection.last_insert_rowid();
            connection.execute(
                "INSERT INTO configuration_observations (repository_id, state, invalid_code, guidance)
                 VALUES (?1, 'invalid', 'malformed-configuration', 'repair configuration')",
                [repository_id],
            )
            .unwrap();
        })
        .unwrap();

    let snapshot = service.repository_snapshot(&root).unwrap();

    assert_eq!(
        snapshot.configuration,
        SnapshotConfiguration::Invalid {
            code: canonical::ValidationCode::MalformedConfiguration,
            guidance: "repair configuration".to_owned(),
        }
    );
}

#[test]
fn snapshot_resolves_equivalent_and_symlinked_root_paths() {
    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    enabled
        .service
        .refresh_repository(refresh_request!(&fixture.root))
        .unwrap();
    let alias_parent = tempfile::tempdir().unwrap();
    let alias = alias_parent.path().join("repository-alias");
    symlink_dir(&fixture.root, &alias).unwrap();

    assert!(
        enabled
            .service
            .repository_snapshot(&fixture.root.join("."))
            .is_ok()
    );
    assert!(enabled.service.repository_snapshot(&alias).is_ok());
}

#[test]
fn rebuild_keeps_prior_snapshot_stale_when_observation_changes() {
    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    let document = support::write_document_source(&fixture.root, "docs/visible.md");
    enabled
        .service
        .refresh_repository(refresh_request!(&fixture.root))
        .unwrap();
    enabled.service.set_observation_hook_for_testing({
        let document = document.clone();
        move || {
            fs::write(
                document,
                support::document_source().replace("Fixture document", "Changed during rebuild"),
            )
            .unwrap()
        }
    });

    let snapshot = enabled
        .service
        .rebuild_repository(rebuild_request!(&fixture.root))
        .unwrap();

    assert!(snapshot.refresh_required);
    assert_eq!(snapshot.items[0].title, "Fixture document");
}

fn corrupt_diagnostic_exists(data: &Path) -> bool {
    corrupt_diagnostic_count(data) != 0
}

fn corrupt_diagnostic_count(data: &Path) -> usize {
    fs::read_dir(data)
        .unwrap()
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with("manyhands.sqlite3.corrupt-")
        })
        .count()
}

#[test]
fn rebuild_corrupt_cache_restores_only_the_explicit_root() {
    let first = support::born_repository();
    let second = support::born_repository();
    let data = tempfile::tempdir().unwrap();
    let initial = RepositoryService::open_at(data.path()).unwrap();
    initial
        .enable(manyhands::repository::EnableRepositoryRequest {
            root: first.root.clone(),
            primary_branch: "main".to_owned(),
            identity: None,
            operation_id: support::operation_id(),
        })
        .unwrap();
    initial
        .enable(manyhands::repository::EnableRepositoryRequest {
            root: second.root.clone(),
            primary_branch: "main".to_owned(),
            identity: None,
            operation_id: support::operation_id(),
        })
        .unwrap();
    support::write_document_source(&first.root, "docs/visible.md");
    let head = first.repository.head().unwrap().target();
    let index = support::index_bytes(&first.repository).unwrap();
    fs::remove_file(data.path().join("manyhands.sqlite3")).unwrap();
    fs::write(data.path().join("manyhands.sqlite3"), b"not sqlite").unwrap();

    let service = RepositoryService::open_at(data.path()).unwrap();
    for error in [
        service.inspect(&first.root).unwrap_err(),
        service
            .refresh_repository(refresh_request!(&first.root))
            .unwrap_err(),
        service.repository_snapshot(&first.root).unwrap_err(),
        service
            .remove_registration(manyhands::repository::RemoveRegistrationRequest {
                root: first.root.clone(),
                operation_id: support::operation_id(),
            })
            .unwrap_err(),
    ] {
        assert_eq!(error.kind, RepositoryErrorKind::IndexUnavailable);
    }

    let snapshot = service
        .rebuild_repository(rebuild_request!(&first.root.join(".")))
        .unwrap();

    assert_eq!(snapshot.root, first.root.canonicalize().unwrap());
    assert_eq!(snapshot.items.len(), 1);
    assert!(service.repository_snapshot(&first.root).is_ok());
    assert_eq!(
        service.repository_snapshot(&second.root).unwrap_err().kind,
        RepositoryErrorKind::RepositoryNotRegistered
    );
    assert!(corrupt_diagnostic_exists(data.path()));
    assert_eq!(first.repository.head().unwrap().target(), head);
    assert_eq!(support::index_bytes(&first.repository).unwrap(), index);
    assert_eq!(
        fs::read_to_string(first.root.join("docs/visible.md")).unwrap(),
        support::document_source()
    );
}

#[test]
fn rebuild_healthy_cache_replaces_only_requested_root_derived_rows() {
    let first = support::born_repository();
    let second = support::born_repository();
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    for fixture in [&first, &second] {
        service
            .enable(manyhands::repository::EnableRepositoryRequest {
                root: fixture.root.clone(),
                primary_branch: "main".to_owned(),
                identity: None,
                operation_id: support::operation_id(),
            })
            .unwrap();
    }
    support::write_document_source(&first.root, "docs/first.md");
    support::write_document_source(&second.root, "docs/second.md");
    service
        .refresh_repository(refresh_request!(&first.root))
        .unwrap();
    service
        .refresh_repository(refresh_request!(&second.root))
        .unwrap();
    fs::remove_file(second.root.join("docs/second.md")).unwrap();

    let snapshot = service
        .rebuild_repository(rebuild_request!(&first.root))
        .unwrap();

    assert_eq!(snapshot.items.len(), 1);
    assert_eq!(
        service
            .repository_snapshot(&second.root)
            .unwrap()
            .items
            .len(),
        1
    );
    assert!(!corrupt_diagnostic_exists(data.path()));
}

#[test]
fn corrupt_rebuild_failure_preserves_diagnostics_for_retry() {
    let fixture = support::born_repository();
    let data = tempfile::tempdir().unwrap();
    fs::write(data.path().join("manyhands.sqlite3"), b"not sqlite").unwrap();
    let failing = support::FailOnce::at(FailurePoint::BeforeCorruptCacheReplacement)
        .open_service(data.path());
    let operation_id = support::operation_id();

    let error = failing
        .rebuild_repository(rebuild_request!(&fixture.root, operation_id))
        .unwrap_err();

    assert_eq!(error.kind, RepositoryErrorKind::InjectedFailure);
    assert_eq!(error.operation, RepositoryOperation::RebuildRepository);
    assert_eq!(
        fs::read(data.path().join("manyhands.sqlite3")).unwrap(),
        b"not sqlite"
    );
    assert!(!corrupt_diagnostic_exists(data.path()));
    assert_eq!(
        failing.repository_snapshot(&fixture.root).unwrap_err().kind,
        RepositoryErrorKind::IndexUnavailable
    );

    let snapshot = failing
        .rebuild_repository(rebuild_request!(&fixture.root, operation_id))
        .unwrap();
    assert_eq!(snapshot.root, fixture.root.canonicalize().unwrap());
    assert!(corrupt_diagnostic_exists(data.path()));
}

fn rebuild_operation_states(service: &RepositoryService) -> Vec<(String, i64)> {
    service
        .with_registry_connection_for_testing(|connection| {
            connection
                .prepare(
                    "SELECT state, persisted_context_count FROM operation_records
                      WHERE action = 'rebuild' ORDER BY id",
                )
                .unwrap()
                .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap()
        })
        .unwrap()
}

fn rebuild_operation_states_at(data: &Path) -> Vec<(String, i64)> {
    Connection::open(data.join("manyhands.sqlite3"))
        .unwrap()
        .prepare(
            "SELECT state, persisted_context_count FROM operation_records
              WHERE action = 'rebuild' ORDER BY id",
        )
        .unwrap()
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap()
}

#[test]
fn rebuild_records_one_durable_operation_and_resumes_after_a_persistence_error() {
    let fixture = support::born_repository();
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    service
        .enable(manyhands::repository::EnableRepositoryRequest {
            root: fixture.root.clone(),
            primary_branch: "main".to_owned(),
            identity: None,
            operation_id: support::operation_id(),
        })
        .unwrap();
    service
        .with_registry_connection_for_testing(|connection| {
            connection
                .execute_batch(
                    "CREATE TRIGGER fail_rebuild_context_insert BEFORE INSERT ON contexts
                     BEGIN SELECT RAISE(ABORT, 'injected rebuild persistence failure'); END;",
                )
                .unwrap();
        })
        .unwrap();
    let operation_id = support::operation_id();

    let error = service
        .rebuild_repository(rebuild_request!(&fixture.root, operation_id))
        .unwrap_err();

    assert_eq!(error.kind, RepositoryErrorKind::Sqlite);
    assert_eq!(
        rebuild_operation_states_at(data.path()),
        vec![("error".to_owned(), 0)]
    );
    Connection::open(data.path().join("manyhands.sqlite3"))
        .unwrap()
        .execute_batch("DROP TRIGGER fail_rebuild_context_insert;")
        .unwrap();

    service
        .rebuild_repository(rebuild_request!(&fixture.root, operation_id))
        .unwrap();

    assert_eq!(
        rebuild_operation_states(&service),
        vec![("completed".to_owned(), 1)]
    );
}

#[test]
fn rebuild_error_does_not_overwrite_a_completed_same_id_retry() {
    let fixture = support::born_repository();
    let data = tempfile::tempdir().unwrap();
    let failing =
        support::FailOnce::at(FailurePoint::BeforeIndexTransactionCommit).open_service(data.path());
    let retry = RepositoryService::open_at(data.path()).unwrap();
    let operation_id = support::operation_id();
    let (paused_send, paused_receive) = mpsc::sync_channel(0);
    let (resume_send, resume_receive) = mpsc::sync_channel(0);
    failing.set_rebuild_error_hook_for_testing(move || {
        paused_send.send(()).unwrap();
        resume_receive.recv().unwrap();
    });

    std::thread::scope(|scope| {
        let original = scope
            .spawn(|| failing.rebuild_repository(rebuild_request!(&fixture.root, operation_id)));
        paused_receive.recv().unwrap();
        let retried = retry.rebuild_repository(rebuild_request!(&fixture.root, operation_id));
        resume_send.send(()).unwrap();
        let original = original.join().unwrap();
        retried.unwrap();
        assert_eq!(
            original.unwrap_err().kind,
            RepositoryErrorKind::InjectedFailure
        );
    });

    assert!(retry.recovery_inspection(&fixture.root).unwrap().is_empty());
}

#[test]
fn corrupt_rebuild_resumes_without_replacing_diagnostics_twice() {
    let fixture = support::born_repository();
    let data = tempfile::tempdir().unwrap();
    fs::write(data.path().join("manyhands.sqlite3"), b"not sqlite").unwrap();
    let service =
        support::FailOnce::at(FailurePoint::BeforeIndexTransactionCommit).open_service(data.path());
    let operation_id = support::operation_id();

    let error = service
        .rebuild_repository(rebuild_request!(&fixture.root, operation_id))
        .unwrap_err();

    assert_eq!(error.kind, RepositoryErrorKind::InjectedFailure);
    assert_eq!(
        rebuild_operation_states_at(data.path()),
        vec![("error".to_owned(), 0)]
    );
    let diagnostics = corrupt_diagnostic_count(data.path());
    assert_eq!(
        service.repository_snapshot(&fixture.root).unwrap_err().kind,
        RepositoryErrorKind::RepositoryNotRegistered
    );

    service
        .rebuild_repository(rebuild_request!(&fixture.root, operation_id))
        .unwrap();

    assert_eq!(corrupt_diagnostic_count(data.path()), diagnostics);
    assert_eq!(
        rebuild_operation_states_at(data.path()),
        vec![("completed".to_owned(), 1)]
    );
}

#[test]
fn root_scoped_incomplete_rebuild_does_not_block_other_root_discovery() {
    let first = support::born_repository();
    let second = support::born_repository();
    assert_incomplete_rebuild_is_root_scoped(&first, &second);
}

#[test]
fn root_scoped_incomplete_rebuild_with_symlink_parent_preserves_other_root() {
    let (_first_parent, first) = repository_with_symlinked_parent();
    let (_second_parent, second) = repository_with_symlinked_parent();
    assert_incomplete_rebuild_is_root_scoped(&first, &second);
}

fn assert_incomplete_rebuild_is_root_scoped(
    first: &support::TestRepository,
    second: &support::TestRepository,
) {
    let first_root = first.root.canonicalize().unwrap();
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    for fixture in [first, second] {
        service
            .enable(manyhands::repository::EnableRepositoryRequest {
                root: fixture.root.clone(),
                primary_branch: "main".to_owned(),
                identity: None,
                operation_id: support::operation_id(),
            })
            .unwrap();
    }
    service
        .with_registry_connection_for_testing(|connection| {
            connection
                .execute_batch(&format!(
                    "CREATE TRIGGER fail_first_rebuild BEFORE INSERT ON contexts
                     WHEN NEW.worktree_path = '{}'
                     BEGIN SELECT RAISE(ABORT, 'first rebuild failure'); END;",
                    first_root.to_str().unwrap().replace('\'', "''")
                ))
                .unwrap();
        })
        .unwrap();
    let operation_id = support::operation_id();

    assert_eq!(
        service
            .rebuild_repository(rebuild_request!(&first.root, operation_id))
            .unwrap_err()
            .kind,
        RepositoryErrorKind::Sqlite
    );
    Connection::open(data.path().join("manyhands.sqlite3"))
        .unwrap()
        .execute_batch("DROP TRIGGER fail_first_rebuild;")
        .unwrap();

    assert!(service.repository_snapshot(&second.root).is_ok());
    assert!(matches!(
        service
            .refresh_repository(refresh_request!(&second.root))
            .unwrap(),
        RefreshOutcome::Refreshed { .. }
    ));
    let restarted = RepositoryService::open_at(data.path()).unwrap();
    assert!(restarted.repository_snapshot(&second.root).is_ok());

    restarted
        .rebuild_repository(rebuild_request!(&first.root, operation_id))
        .unwrap();

    assert!(restarted.inspect(&second.root).is_ok());
}

#[test]
fn refresh_scan_releases_repository_lease_before_observation() {
    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    let root = fixture.root.clone();
    let data = enabled.data_directory.path().to_owned();
    enabled.service.set_observation_hook_for_testing(move || {
        support::hold_lease_in_child_for_test(
            &root,
            &data,
            LeaseKind::Repository,
            "cache_lease_child",
        )
        .release();
    });

    assert!(
        enabled
            .service
            .refresh_repository(refresh_request!(&fixture.root))
            .is_ok()
    );
}

#[test]
fn registration_git_reads_release_cache_guard_for_exclusive_replacement() {
    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    enabled.service.set_registration_git_hook_for_testing({
        let root = fixture.root.clone();
        let data = enabled.data_directory.path().to_owned();
        move || {
            support::hold_lease_in_child_for_test(
                &root,
                &data,
                LeaseKind::CacheWrite,
                "cache_lease_child",
            )
            .release();
        }
    });

    assert!(
        enabled
            .service
            .enable(support::enable_request(&fixture.root))
            .is_ok()
    );
}

#[test]
fn rebuild_clears_config_blob_oid_for_a_valid_uncommitted_config_edit() {
    let fixture = support::born_repository();
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    service
        .enable(manyhands::repository::EnableRepositoryRequest {
            root: fixture.root.clone(),
            primary_branch: "main".to_owned(),
            identity: None,
            operation_id: support::operation_id(),
        })
        .unwrap();
    fs::write(
        fixture.root.join(".manyhands/config.toml"),
        "format_version = 1\nprimary_branch = \"main\"\n# live edit\n",
    )
    .unwrap();

    let snapshot = service
        .rebuild_repository(rebuild_request!(&fixture.root))
        .unwrap();
    let oid: Option<String> = service
        .with_registry_connection_for_testing(|connection| {
            connection
                .query_row("SELECT config_blob_oid FROM repositories", [], |row| {
                    row.get(0)
                })
                .unwrap()
        })
        .unwrap();

    assert_eq!(oid, None);
    assert!(matches!(
        snapshot.configuration,
        SnapshotConfiguration::Valid { .. }
    ));
}

#[test]
fn concurrent_corrupt_rebuilds_replace_the_cache_once() {
    let fixture = support::born_repository();
    let data = tempfile::tempdir().unwrap();
    fs::write(data.path().join("manyhands.sqlite3"), b"not sqlite").unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let (observed_send, observed_receive) = mpsc::sync_channel(0);
    let (release_send, release_receive) = mpsc::sync_channel(0);
    service.set_observation_hook_for_testing(move || {
        observed_send.send(()).unwrap();
        release_receive.recv().unwrap();
    });
    let operation_id = support::operation_id();

    let results = std::thread::scope(|scope| {
        let first = scope
            .spawn(|| service.rebuild_repository(rebuild_request!(&fixture.root, operation_id)));
        observed_receive.recv().unwrap();
        let second = scope
            .spawn(|| service.rebuild_repository(rebuild_request!(&fixture.root, operation_id)));
        release_send.send(()).unwrap();
        (first.join(), second.join())
    });

    assert_eq!(corrupt_diagnostic_count(data.path()), 1);
    for result in [results.0, results.1] {
        if let Err(error) = result.unwrap() {
            assert_eq!(error.kind, RepositoryErrorKind::RepositoryBusy);
            service
                .rebuild_repository(rebuild_request!(&fixture.root, operation_id))
                .unwrap();
        }
    }
    assert_eq!(corrupt_diagnostic_count(data.path()), 1);
    assert_one_completed_rebuild(&service, operation_id);
    assert!(service.repository_snapshot(&fixture.root).is_ok());
}

#[test]
fn services_sharing_a_corrupt_cache_replace_it_once() {
    let fixture = support::born_repository();
    let data = tempfile::tempdir().unwrap();
    fs::write(data.path().join("manyhands.sqlite3"), b"not sqlite").unwrap();
    let first_service = RepositoryService::open_at(data.path()).unwrap();
    let second_service = RepositoryService::open_at(data.path()).unwrap();
    let (observed_send, observed_receive) = mpsc::sync_channel(0);
    let (release_send, release_receive) = mpsc::sync_channel(0);
    first_service.set_observation_hook_for_testing(move || {
        observed_send.send(()).unwrap();
        release_receive.recv().unwrap();
    });
    let operation_id = support::operation_id();

    let results = std::thread::scope(|scope| {
        let first = scope.spawn(|| {
            first_service.rebuild_repository(rebuild_request!(&fixture.root, operation_id))
        });
        observed_receive.recv().unwrap();
        let second = scope.spawn(|| {
            second_service.rebuild_repository(rebuild_request!(&fixture.root, operation_id))
        });
        release_send.send(()).unwrap();
        (first.join(), second.join())
    });

    assert_eq!(corrupt_diagnostic_count(data.path()), 1);
    for (service, result) in [(&first_service, results.0), (&second_service, results.1)] {
        if let Err(error) = result.unwrap() {
            assert_eq!(error.kind, RepositoryErrorKind::RepositoryBusy);
            service
                .rebuild_repository(rebuild_request!(&fixture.root, operation_id))
                .unwrap();
        }
    }
    assert_eq!(corrupt_diagnostic_count(data.path()), 1);
    assert_one_completed_rebuild(&first_service, operation_id);
    assert!(first_service.repository_snapshot(&fixture.root).is_ok());
    assert!(second_service.repository_snapshot(&fixture.root).is_ok());
}

fn assert_one_completed_rebuild(
    service: &RepositoryService,
    operation_id: manyhands::repository::OperationId,
) {
    let operations = service
        .with_registry_connection_for_testing(|connection| {
            connection
                .prepare(
                    "SELECT operation_ulid, state, persisted_context_count FROM operation_records
                     WHERE action = 'rebuild' ORDER BY id",
                )
                .unwrap()
                .query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, i64>(2)?,
                    ))
                })
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap()
        })
        .unwrap();
    assert_eq!(
        operations,
        vec![(operation_id.to_string(), "completed".to_owned(), 1)]
    );
}

#[test]
fn corrupt_rebuild_replays_the_original_id_after_explicit_git_or_cache_lease_release() {
    for kind in [LeaseKind::Repository, LeaseKind::CacheWrite] {
        let fixture = support::born_repository();
        let data = tempfile::tempdir().unwrap();
        fs::write(data.path().join("manyhands.sqlite3"), b"not sqlite").unwrap();
        let service = RepositoryService::open_at(data.path()).unwrap();
        let operation_id = support::operation_id();
        let holder = support::hold_lease_in_child_for_test(
            &fixture.root,
            data.path(),
            kind,
            "cache_lease_child",
        );
        let blocked = service.rebuild_repository(rebuild_request!(&fixture.root, operation_id));
        holder.release();

        let error = blocked.unwrap_err();
        assert_eq!(error.kind, RepositoryErrorKind::RepositoryBusy);
        assert_eq!(error.operation, RepositoryOperation::RebuildRepository);
        service
            .rebuild_repository(rebuild_request!(&fixture.root, operation_id))
            .unwrap();
        service
            .rebuild_repository(rebuild_request!(&fixture.root, operation_id))
            .unwrap();
        assert_eq!(corrupt_diagnostic_count(data.path()), 1);
        assert_one_completed_rebuild(&service, operation_id);
        assert!(service.repository_snapshot(&fixture.root).is_ok());
    }
}

#[test]
fn corrupt_cache_replacement_rechecks_after_the_exclusive_guard() {
    let fixture = support::born_repository();
    let data = tempfile::tempdir().unwrap();
    fs::write(data.path().join("manyhands.sqlite3"), b"not sqlite").unwrap();
    let first_service = RepositoryService::open_at(data.path()).unwrap();
    let second_service = RepositoryService::open_at(data.path()).unwrap();
    let decisions = Arc::new(std::sync::Barrier::new(2));
    for service in [&first_service, &second_service] {
        service.set_corrupt_cache_decision_hook_for_testing({
            let decisions = Arc::clone(&decisions);
            move || {
                decisions.wait();
            }
        });
    }
    let (entered_send, entered_receive) = mpsc::sync_channel(0);
    let (release_send, release_receive) = mpsc::sync_channel(0);
    let entered = Arc::new(Mutex::new(false));
    let release_receive = Arc::new(Mutex::new(release_receive));
    for service in [&first_service, &second_service] {
        service.set_corrupt_cache_critical_hook_for_testing({
            let entered = Arc::clone(&entered);
            let entered_send = entered_send.clone();
            let release_receive = Arc::clone(&release_receive);
            move || {
                let mut entered = entered.lock().unwrap();
                if !*entered {
                    *entered = true;
                    entered_send.send(()).unwrap();
                    release_receive.lock().unwrap().recv().unwrap();
                }
            }
        });
    }
    let operation_id = support::operation_id();

    let (first_result, second_result) = std::thread::scope(|scope| {
        let first = scope.spawn(|| {
            first_service.rebuild_repository(rebuild_request!(&fixture.root, operation_id))
        });
        let second = scope.spawn(|| {
            second_service.rebuild_repository(rebuild_request!(&fixture.root, operation_id))
        });
        entered_receive.recv().unwrap();
        release_send.send(()).unwrap();
        (first.join().unwrap(), second.join().unwrap())
    });

    assert_eq!(corrupt_diagnostic_count(data.path()), 1);
    // The overlapping calls must recheck under the exclusive guard, but the
    // bounded cache lease may return Busy while replacement/migration finishes.
    // Join both before retrying only that caller once with its original ID.
    for (service, result) in [
        (&first_service, first_result),
        (&second_service, second_result),
    ] {
        if let Err(error) = result {
            assert_eq!(error.kind, RepositoryErrorKind::RepositoryBusy);
            service
                .rebuild_repository(rebuild_request!(&fixture.root, operation_id))
                .unwrap();
        }
    }
    assert_eq!(corrupt_diagnostic_count(data.path()), 1);
    assert!(first_service.repository_snapshot(&fixture.root).is_ok());
    assert!(second_service.repository_snapshot(&fixture.root).is_ok());
}

#[test]
fn corrupt_rebuild_releases_cache_replacement_guard_before_observation() {
    let fixture = support::born_repository();
    let data = tempfile::tempdir().unwrap();
    fs::write(data.path().join("manyhands.sqlite3"), b"not sqlite").unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let (observed_send, observed_receive) = mpsc::sync_channel(0);
    let (release_send, release_receive) = mpsc::sync_channel(0);
    service.set_observation_hook_for_testing(move || {
        observed_send.send(()).unwrap();
        release_receive.recv().unwrap();
    });

    std::thread::scope(|scope| {
        let rebuild = scope.spawn(|| service.rebuild_repository(rebuild_request!(&fixture.root)));
        observed_receive.recv().unwrap();
        let reader = support::hold_lease_in_child_for_test(
            &fixture.root,
            data.path(),
            LeaseKind::CacheRead,
            "cache_lease_child",
        );
        reader.release();
        release_send.send(()).unwrap();
        rebuild.join().unwrap().unwrap();
    });
}

#[test]
fn rebuild_persists_observed_configuration_blob_or_null_for_every_state() {
    for corrupt in [false, true] {
        for state in ["valid", "missing", "malformed"] {
            let fixture = support::born_repository();
            let data = tempfile::tempdir().unwrap();
            let service = RepositoryService::open_at(data.path()).unwrap();
            service
                .enable(manyhands::repository::EnableRepositoryRequest {
                    root: fixture.root.clone(),
                    primary_branch: "main".to_owned(),
                    identity: None,
                    operation_id: support::operation_id(),
                })
                .unwrap();
            let expected = fixture
                .repository
                .head()
                .unwrap()
                .peel_to_tree()
                .unwrap()
                .get_path(Path::new(".manyhands/config.toml"))
                .unwrap()
                .id()
                .to_string();
            match state {
                "valid" => {}
                "missing" => fs::remove_file(fixture.root.join(".manyhands/config.toml")).unwrap(),
                "malformed" => {
                    fs::write(fixture.root.join(".manyhands/config.toml"), "not = [valid").unwrap()
                }
                _ => unreachable!(),
            }
            if corrupt {
                fs::remove_file(data.path().join("manyhands.sqlite3")).unwrap();
                fs::write(data.path().join("manyhands.sqlite3"), b"not sqlite").unwrap();
            }
            let service = RepositoryService::open_at(data.path()).unwrap();

            let snapshot = service
                .rebuild_repository(rebuild_request!(&fixture.root))
                .unwrap();
            let oid: Option<String> = service
                .with_registry_connection_for_testing(|connection| {
                    connection
                        .query_row("SELECT config_blob_oid FROM repositories", [], |row| {
                            row.get(0)
                        })
                        .unwrap()
                })
                .unwrap();

            match state {
                "valid" => {
                    assert_eq!(oid.as_deref(), Some(expected.as_str()), "corrupt={corrupt}");
                    assert!(matches!(
                        snapshot.configuration,
                        SnapshotConfiguration::Valid { .. }
                    ));
                }
                "missing" => {
                    assert_eq!(oid, None, "corrupt={corrupt}");
                    assert_eq!(snapshot.configuration, SnapshotConfiguration::Missing);
                }
                "malformed" => {
                    assert_eq!(oid, None, "corrupt={corrupt}");
                    assert!(matches!(
                        snapshot.configuration,
                        SnapshotConfiguration::Invalid { .. }
                    ));
                }
                _ => unreachable!(),
            }
        }
    }
}

const CYCLE_02_REPOSITORIES_SCHEMA: &str = "
    CREATE TABLE repositories (
        id INTEGER PRIMARY KEY,
        root_path TEXT NOT NULL UNIQUE,
        enabled_at INTEGER NOT NULL,
        accessibility TEXT NOT NULL,
        config_blob_oid TEXT NOT NULL,
        refresh_required INTEGER NOT NULL CHECK (refresh_required IN (0, 1))
    );
";

const PRE_CYCLE_01_REGISTRY_SCHEMA: &str = "
    CREATE TABLE repositories (
        id INTEGER PRIMARY KEY,
        root_path TEXT NOT NULL UNIQUE,
        enabled_at INTEGER NOT NULL,
        accessibility TEXT NOT NULL,
        config_blob_oid TEXT,
        refresh_required INTEGER NOT NULL CHECK (refresh_required IN (0, 1))
    );
    CREATE TABLE contexts (
        id INTEGER PRIMARY KEY,
        repository_id INTEGER NOT NULL REFERENCES repositories(id) ON DELETE CASCADE,
        kind TEXT NOT NULL,
        branch TEXT,
        worktree_path TEXT NOT NULL,
        item_id TEXT,
        head_oid TEXT,
        UNIQUE(repository_id, worktree_path)
    );
    CREATE TABLE discovered_items (
        id INTEGER PRIMARY KEY,
        context_id INTEGER NOT NULL REFERENCES contexts(id) ON DELETE CASCADE,
        item_id TEXT NOT NULL,
        kind TEXT NOT NULL,
        canonical_path TEXT NOT NULL,
        title TEXT NOT NULL,
        ticket_type TEXT,
        status TEXT,
        project TEXT,
        team TEXT,
        closed_at INTEGER,
        activity_at INTEGER NOT NULL,
        activity_source TEXT NOT NULL,
        UNIQUE(context_id, item_id)
    );
    CREATE TABLE discovered_comments (
        id INTEGER PRIMARY KEY,
        item_id INTEGER NOT NULL REFERENCES discovered_items(id) ON DELETE CASCADE,
        comment_id TEXT NOT NULL,
        parent_comment_id TEXT,
        canonical_path TEXT NOT NULL,
        created_at INTEGER NOT NULL,
        UNIQUE(item_id, comment_id)
    );
    CREATE TABLE problems (
        id INTEGER PRIMARY KEY,
        repository_id INTEGER NOT NULL REFERENCES repositories(id) ON DELETE CASCADE,
        context_id INTEGER REFERENCES contexts(id) ON DELETE CASCADE,
        path TEXT,
        code TEXT NOT NULL,
        guidance TEXT NOT NULL,
        observed_at INTEGER NOT NULL
    );
    CREATE TABLE configuration_observations (
        repository_id INTEGER PRIMARY KEY REFERENCES repositories(id) ON DELETE CASCADE,
        state TEXT NOT NULL,
        primary_branch TEXT,
        publication_remote TEXT,
        invalid_code TEXT,
        guidance TEXT
    );
    CREATE INDEX contexts_repository_id_idx ON contexts(repository_id, worktree_path);
    CREATE INDEX discovered_items_context_id_idx ON discovered_items(context_id, canonical_path);
    CREATE INDEX discovered_comments_item_id_idx
        ON discovered_comments(item_id, created_at, comment_id);
    CREATE INDEX problems_repository_id_idx ON problems(repository_id, context_id, observed_at);
    CREATE TABLE operation_records (
        id INTEGER PRIMARY KEY,
        repository_id INTEGER REFERENCES repositories(id) ON DELETE SET NULL,
        root_path TEXT NOT NULL,
        operation_ulid TEXT,
        action TEXT NOT NULL,
        target TEXT,
        item_id TEXT,
        context_path TEXT,
        state TEXT NOT NULL,
        completed_step TEXT,
        observed_at INTEGER NOT NULL,
        persisted_context_count INTEGER NOT NULL DEFAULT 0,
        redacted_error TEXT,
        index_owner_epoch INTEGER NOT NULL DEFAULT 0
    );
    CREATE INDEX operation_records_root_path_idx ON operation_records(root_path, observed_at);
    CREATE UNIQUE INDEX operation_records_root_operation_ulid_idx
        ON operation_records(root_path, operation_ulid) WHERE operation_ulid IS NOT NULL;
    CREATE TABLE operation_record_contexts (
        operation_record_id INTEGER NOT NULL REFERENCES operation_records(id) ON DELETE CASCADE,
        worktree_path TEXT NOT NULL,
        PRIMARY KEY (operation_record_id, worktree_path)
    );
    CREATE TABLE registry_migrations (name TEXT PRIMARY KEY);
    INSERT INTO registry_migrations (name) VALUES ('cycle_05_operation_records');
";

fn table_exists(connection: &Connection, table: &str) -> bool {
    connection
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1)",
            [table],
            |row| row.get(0),
        )
        .unwrap()
}

#[test]
fn migration_retains_cycle_02_registration_and_adds_discovery_tables() {
    let data = tempfile::tempdir().unwrap();
    let connection = Connection::open(data.path().join("manyhands.sqlite3")).unwrap();
    connection
        .execute_batch(CYCLE_02_REPOSITORIES_SCHEMA)
        .unwrap();
    connection
        .execute(
            "INSERT INTO repositories (
                root_path, enabled_at, accessibility, config_blob_oid, refresh_required
            ) VALUES (?1, ?2, ?3, ?4, ?5)",
            params!["/fixture", 42_i64, "accessible", "config-oid", 1_i64],
        )
        .unwrap();
    drop(connection);

    let service = RepositoryService::open_at(data.path()).unwrap();

    service
        .with_registry_connection_for_testing(|connection| {
            let registration: (String, i64, String, String, i64) = connection
                .query_row(
                    "SELECT root_path, enabled_at, accessibility, config_blob_oid, refresh_required
                     FROM repositories WHERE root_path = '/fixture'",
                    [],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
                )
                .unwrap();
            assert_eq!(registration, ("/fixture".to_owned(), 42, "accessible".to_owned(), "config-oid".to_owned(), 1));
            assert_eq!(
                connection
                    .query_row(
                        "SELECT \"notnull\" FROM pragma_table_info('repositories') WHERE name = 'config_blob_oid'",
                        [],
                        |row| row.get::<_, i64>(0),
                    )
                    .unwrap(),
                0
            );
            for table in [
                "contexts",
                "discovered_items",
                "discovered_comments",
                "problems",
                "operation_records",
                "configuration_observations",
            ] {
                assert!(table_exists(connection, table), "missing {table}");
            }
        })
        .unwrap();
}

#[test]
fn shared_ssh_key_migration_preserves_pre_cycle_01_registry_schema() {
    let data = tempfile::tempdir().unwrap();
    let connection = Connection::open(data.path().join("manyhands.sqlite3")).unwrap();
    connection
        .execute_batch(PRE_CYCLE_01_REGISTRY_SCHEMA)
        .unwrap();
    connection
        .execute(
            "INSERT INTO repositories (
                root_path, enabled_at, accessibility, config_blob_oid, refresh_required
            ) VALUES (?1, ?2, ?3, ?4, ?5)",
            params!["/pre-cycle-01", 42_i64, "accessible", "config-oid", 1_i64],
        )
        .unwrap();
    drop(connection);

    let service = RepositoryService::open_at(data.path()).unwrap();
    let schema_before =
        service
            .with_registry_connection_for_testing(|connection| {
                let registration: (String, i64, String, String, i64) = connection
                .query_row(
                    "SELECT root_path, enabled_at, accessibility, config_blob_oid, refresh_required
                     FROM repositories WHERE root_path = '/pre-cycle-01'",
                    [],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
                )
                .unwrap();
                assert_eq!(
                    registration,
                    (
                        "/pre-cycle-01".to_owned(),
                        42,
                        "accessible".to_owned(),
                        "config-oid".to_owned(),
                        1
                    )
                );
                assert!(table_exists(connection, "shared_ssh_keys"));
                assert_eq!(
                    connection
                        .prepare("PRAGMA index_list(shared_ssh_keys)")
                        .unwrap()
                        .query_map([], |row| {
                            Ok((
                                row.get::<_, String>(1)?,
                                row.get::<_, i64>(2)?,
                                row.get::<_, i64>(4)?,
                            ))
                        })
                        .unwrap()
                        .filter_map(Result::ok)
                        .find(|(name, _, _)| name == "shared_ssh_keys_one_selected_idx")
                        .unwrap(),
                    ("shared_ssh_keys_one_selected_idx".to_owned(), 1, 1)
                );
                connection
                    .prepare(
                        "SELECT type, name, sql FROM sqlite_master
                     WHERE sql IS NOT NULL ORDER BY type, name",
                    )
                    .unwrap()
                    .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
                    .unwrap()
                    .collect::<Result<Vec<(String, String, String)>, _>>()
                    .unwrap()
            })
            .unwrap();

    RepositoryService::open_at(data.path()).unwrap();

    let schema_after = service
        .with_registry_connection_for_testing(|connection| {
            connection
                .prepare(
                    "SELECT type, name, sql FROM sqlite_master
                     WHERE sql IS NOT NULL ORDER BY type, name",
                )
                .unwrap()
                .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
                .unwrap()
                .collect::<Result<Vec<(String, String, String)>, _>>()
                .unwrap()
        })
        .unwrap();

    assert_eq!(schema_after, schema_before);
}

#[test]
fn migration_is_idempotent() {
    let data = tempfile::tempdir().unwrap();
    RepositoryService::open_at(data.path()).unwrap();
    let connection = Connection::open(data.path().join("manyhands.sqlite3")).unwrap();
    let schema_before: String = connection
        .query_row(
            "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'repositories'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    drop(connection);

    RepositoryService::open_at(data.path()).unwrap();

    let connection = Connection::open(data.path().join("manyhands.sqlite3")).unwrap();
    let schema_after: String = connection
        .query_row(
            "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'repositories'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(schema_after, schema_before);
}

#[test]
fn remove_registration_cascades_only_its_derived_rows() {
    let first = support::born_repository();
    let second = support::born_repository();
    assert_registration_cascade_is_root_scoped(&first, &second);
}

#[test]
fn remove_registration_with_symlink_parent_cascades_only_its_rows() {
    let (_first_parent, first) = repository_with_symlinked_parent();
    let (_second_parent, second) = repository_with_symlinked_parent();
    assert_registration_cascade_is_root_scoped(&first, &second);
}

fn assert_registration_cascade_is_root_scoped(
    first: &support::TestRepository,
    second: &support::TestRepository,
) {
    assert_registration_cascade_paths(&first.root, &second.root, || {});
}

#[test]
fn remove_registration_missing_roots_cascade_only_their_derived_rows() {
    for git_only in [false, true] {
        let first = support::born_repository();
        let second = support::born_repository();
        let root = first.root.canonicalize().unwrap();
        let displaced = tempfile::tempdir().unwrap();
        drop(first.repository);
        drop(second.repository);
        assert_registration_cascade_paths(&root, &second.root, || {
            std::fs::rename(
                if git_only {
                    root.join(".git")
                } else {
                    root.clone()
                },
                displaced.path().join("moved"),
            )
            .unwrap();
        });
    }
}

fn assert_registration_cascade_paths(first: &Path, second: &Path, disappear: impl FnOnce()) {
    let first_root = first.canonicalize().unwrap();
    let second_root = second.canonicalize().unwrap();
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();

    service
        .with_registry_connection_for_testing(|connection| {
            for root in [&first_root, &second_root] {
                connection
                    .execute(
                        "INSERT INTO repositories (
                            root_path, enabled_at, accessibility, config_blob_oid, refresh_required
                        ) VALUES (?1, 1, 'accessible', 'oid', 0)",
                        [root.to_str().unwrap()],
                    )
                    .unwrap();
            }
            for repository_id in [1_i64, 2] {
                connection.execute("INSERT INTO contexts (repository_id, kind, worktree_path) VALUES (?1, 'primary', ?2)", params![repository_id, format!("/worktree/{repository_id}")]).unwrap();
                connection.execute("INSERT INTO discovered_items (context_id, item_id, kind, canonical_path, title, activity_at, activity_source) VALUES (?1, ?2, 'document', 'docs/item.md', 'Item', 1, 'git')", params![repository_id, format!("item-{repository_id}")]).unwrap();
                connection.execute("INSERT INTO discovered_comments (item_id, comment_id, canonical_path, created_at) VALUES (?1, ?2, 'comments/item.md', 1)", params![repository_id, format!("comment-{repository_id}")]).unwrap();
                connection.execute("INSERT INTO problems (repository_id, code, guidance, observed_at) VALUES (?1, 'problem', 'repair', 1)", [repository_id]).unwrap();
                connection.execute("INSERT INTO operation_records (repository_id, root_path, action, state, observed_at) VALUES (?1, ?2, 'refresh', 'completed', 1)", params![repository_id, if repository_id == 1 { first_root.to_str().unwrap() } else { second_root.to_str().unwrap() }]).unwrap();
                connection.execute("INSERT INTO remote_operation_records(repository_id,operation_ulid,configuration_generation,remote_name,primary_branch,primary_ref,primary_tracking_ref,action,priority,phase,created_at,updated_at) VALUES(?1,?2,0,'origin','main','refs/heads/main','refs/remotes/origin/main','poll','poll','completed',1,1)", params![repository_id, support::operation_id().to_string()]).unwrap();
            }
        })
        .unwrap();

    disappear();
    assert_eq!(
        service
            .remove_registration(manyhands::repository::RemoveRegistrationRequest {
                root: first.to_owned(),
                operation_id: support::operation_id(),
            })
            .unwrap(),
        manyhands::repository::RemoveRegistrationOutcome::Removed
    );

    service
        .with_registry_connection_for_testing(|connection| {
            for table in [
                "contexts",
                "discovered_items",
                "discovered_comments",
                "problems",
                "operation_records",
                "remote_operation_records",
            ] {
                let count: i64 = connection
                    .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
                        row.get(0)
                    })
                    .unwrap();
                assert_eq!(count, 1, "unexpected surviving rows in {table}");
            }
            let survivor: String = connection
                .query_row("SELECT root_path FROM repositories", [], |row| row.get(0))
                .unwrap();
            assert_eq!(survivor, second_root.to_str().unwrap());
        })
        .unwrap();
}

fn commit_primary_source(fixture: &support::TestRepository, path: &str, source: Option<&str>) {
    let absolute = fixture.root.join(path);
    let mut index = fixture.repository.index().unwrap();
    index.read(true).unwrap();
    match source {
        Some(source) => {
            fs::create_dir_all(absolute.parent().unwrap()).unwrap();
            fs::write(&absolute, source).unwrap();
            index.add_path(Path::new(path)).unwrap();
        }
        None => {
            fs::remove_file(&absolute).unwrap();
            index.remove_path(Path::new(path)).unwrap();
        }
    }
    index.write().unwrap();
    let tree = fixture
        .repository
        .find_tree(index.write_tree().unwrap())
        .unwrap();
    let parent = fixture.repository.head().unwrap().peel_to_commit().unwrap();
    let signature = git2::Signature::now("Manyhands Test", "test@example.invalid").unwrap();
    fixture
        .repository
        .commit(
            Some("HEAD"),
            &signature,
            &signature,
            "fixture",
            &tree,
            &[&parent],
        )
        .unwrap();
}

fn document_source_with(id: &canonical::ItemId, title: &str) -> String {
    format!(
        "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: {id}\ntitle: {title}\n---\n"
    )
}

fn create_document_context(
    service: &RepositoryService,
    root: &Path,
    id: &canonical::ItemId,
    path: &str,
) {
    let outcome = service
        .save_document(SaveDocumentRequest {
            target: AuthoringTarget {
                root: root.to_owned(),
                kind: AuthoringKind::Document,
                item_id: id.clone(),
                intent: ContextIntent::Create,
                operation_id: support::new_operation_id(),
            },
            source_path: None,
            destination_path: PathBuf::from(path),
            draft: DocumentDraft {
                title: path.to_owned(),
                body: String::new(),
            },
            expected_source: None,
            expected_destination: manyhands::repository::ExpectedPathObservation::Missing,
        })
        .unwrap();
    // The save's own index handoff is not what these tests assert; the
    // explicit refresh or rebuild that follows is.
    assert!(!matches!(outcome, SaveOutcome::IdentityRequired { .. }));
}

struct SharedItemFixture {
    fixture: support::TestRepository,
    enabled: support::EnabledRepository,
    shared: canonical::ItemId,
    first: canonical::ItemId,
    second: canonical::ItemId,
}

/// A primary document that both item worktrees contain as part of their
/// checkout, plus one document owned by each worktree.
fn repository_with_two_contexts_sharing_an_item() -> SharedItemFixture {
    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    let shared: canonical::ItemId = "01ARZ3NDEKTSV4RRFFQ69G5FB1".parse().unwrap();
    let first = support::document_id();
    let second: canonical::ItemId = "01ARZ3NDEKTSV4RRFFQ69G5FB0".parse().unwrap();
    commit_primary_source(
        &fixture,
        "docs/shared.md",
        Some(&document_source_with(&shared, "Shared")),
    );
    create_document_context(&enabled.service, &fixture.root, &first, "docs/first.md");
    create_document_context(&enabled.service, &fixture.root, &second, "docs/second.md");
    SharedItemFixture {
        fixture,
        enabled,
        shared,
        first,
        second,
    }
}

fn item_contexts(snapshot: &RepositorySnapshot) -> BTreeMap<String, PathBuf> {
    snapshot
        .items
        .iter()
        .map(|item| (item.id.to_string(), item.context.clone()))
        .collect()
}

fn context_worktree(root: &Path, id: &canonical::ItemId) -> PathBuf {
    root.join(".manyhands/worktrees")
        .join(id.to_string())
        .canonicalize()
        .unwrap()
}

fn assert_one_effective_copy(shared: &SharedItemFixture, snapshot: &RepositorySnapshot) {
    let root = shared.fixture.root.canonicalize().unwrap();
    assert_eq!(snapshot.items.len(), 3, "{:?}", snapshot.items);
    let contexts = item_contexts(snapshot);
    assert_eq!(contexts[&shared.shared.to_string()], root);
    assert_eq!(
        contexts[&shared.first.to_string()],
        context_worktree(&root, &shared.first)
    );
    assert_eq!(
        contexts[&shared.second.to_string()],
        context_worktree(&root, &shared.second)
    );
}

#[test]
fn item_checked_out_in_two_item_worktrees_is_indexed_once_from_primary() {
    let shared = repository_with_two_contexts_sharing_an_item();

    let RefreshOutcome::Refreshed { snapshot } = shared
        .enabled
        .service
        .refresh_repository(refresh_request!(&shared.fixture.root))
        .unwrap()
    else {
        panic!("expected stable refresh");
    };

    assert_one_effective_copy(&shared, &snapshot);
    assert!(snapshot.problems.is_empty(), "{:?}", snapshot.problems);
    let reread = shared
        .enabled
        .service
        .repository_snapshot(&shared.fixture.root)
        .unwrap();
    assert_one_effective_copy(&shared, &reread);
}

#[test]
fn rebuild_indexes_one_effective_copy_per_item_like_refresh() {
    let shared = repository_with_two_contexts_sharing_an_item();
    fs::remove_file(
        shared
            .enabled
            .data_directory
            .path()
            .join(manyhands::repository::REGISTRY_FILE),
    )
    .unwrap();
    let service = RepositoryService::open_at(shared.enabled.data_directory.path()).unwrap();

    let snapshot = service
        .rebuild_repository(rebuild_request!(&shared.fixture.root))
        .unwrap();

    assert_one_effective_copy(&shared, &snapshot);
    assert!(snapshot.problems.is_empty(), "{:?}", snapshot.problems);
}

#[test]
fn stale_or_malformed_copy_in_another_item_worktree_changes_nothing() {
    let shared = repository_with_two_contexts_sharing_an_item();
    let root = shared.fixture.root.canonicalize().unwrap();
    let foreign = context_worktree(&root, &shared.first);
    fs::write(foreign.join("docs/shared.md"), "---\nnot: [valid\n").unwrap();
    fs::write(
        foreign.join("docs/stray.md"),
        "---\nmanyhands_managed: true\n---\n",
    )
    .unwrap();

    let RefreshOutcome::Refreshed { snapshot } = shared
        .enabled
        .service
        .refresh_repository(refresh_request!(&shared.fixture.root))
        .unwrap()
    else {
        panic!("expected stable refresh");
    };

    assert_one_effective_copy(&shared, &snapshot);
    assert!(snapshot.problems.is_empty(), "{:?}", snapshot.problems);
}

#[test]
fn item_deleted_on_primary_is_not_listed_from_an_unrelated_worktree_checkout() {
    let shared = repository_with_two_contexts_sharing_an_item();
    commit_primary_source(&shared.fixture, "docs/shared.md", None);

    let RefreshOutcome::Refreshed { snapshot } = shared
        .enabled
        .service
        .refresh_repository(refresh_request!(&shared.fixture.root))
        .unwrap()
    else {
        panic!("expected stable refresh");
    };

    let contexts = item_contexts(&snapshot);
    assert_eq!(contexts.len(), 2, "{:?}", snapshot.items);
    assert!(!contexts.contains_key(&shared.shared.to_string()));
    assert!(snapshot.problems.is_empty(), "{:?}", snapshot.problems);
}

#[test]
fn item_worktree_contributes_only_its_own_comments() {
    let shared = repository_with_two_contexts_sharing_an_item();
    let root = shared.fixture.root.canonicalize().unwrap();
    let own = context_worktree(&root, &shared.first);
    let comment = |id: &str, item: &canonical::ItemId| {
        format!(
            "---\nmanyhands_managed: true\nmanyhands_kind: comment\nid: {id}\nitem_id: {item}\ncreated_at: 2026-09-30T12:00:00Z\n---\n"
        )
    };
    let own_comment = "01ARZ3NDEKTSV4RRFFQ69G5FC0";
    let foreign_comment = "01ARZ3NDEKTSV4RRFFQ69G5FC1";
    for (item, id) in [
        (&shared.first, own_comment),
        (&shared.shared, foreign_comment),
    ] {
        let directory = own.join(".manyhands/comments").join(item.to_string());
        fs::create_dir_all(&directory).unwrap();
        fs::write(directory.join(format!("{id}.md")), comment(id, item)).unwrap();
    }

    let RefreshOutcome::Refreshed { snapshot } = shared
        .enabled
        .service
        .refresh_repository(refresh_request!(&shared.fixture.root))
        .unwrap()
    else {
        panic!("expected stable refresh");
    };

    assert_one_effective_copy(&shared, &snapshot);
    let comments = |id: &canonical::ItemId| -> Vec<String> {
        snapshot
            .items
            .iter()
            .find(|item| item.id == *id)
            .unwrap()
            .comments
            .iter()
            .map(|thread| thread.id.to_string())
            .collect()
    };
    assert_eq!(comments(&shared.first), [own_comment]);
    assert!(comments(&shared.shared).is_empty());
    assert!(snapshot.problems.is_empty(), "{:?}", snapshot.problems);
}

#[test]
fn primary_does_not_report_problems_for_an_item_with_its_own_context() {
    let shared = repository_with_two_contexts_sharing_an_item();
    // Primary's own copy of the first item's files is not the effective copy.
    let directory = shared
        .fixture
        .root
        .join(".manyhands/comments")
        .join(shared.first.to_string());
    fs::create_dir_all(&directory).unwrap();
    fs::write(
        directory.join("01ARZ3NDEKTSV4RRFFQ69G5FC2.md"),
        "---\nmanyhands_managed: true\nmanyhands_kind: comment\n---\n",
    )
    .unwrap();
    // A problem with an item that has no context of its own is still reported.
    fs::write(
        shared.fixture.root.join("docs/broken.md"),
        "---\nmanyhands_managed: true\n---\n",
    )
    .unwrap();

    let RefreshOutcome::Refreshed { snapshot } = shared
        .enabled
        .service
        .refresh_repository(refresh_request!(&shared.fixture.root))
        .unwrap()
    else {
        panic!("expected stable refresh");
    };

    assert_one_effective_copy(&shared, &snapshot);
    let paths = snapshot
        .problems
        .iter()
        .filter_map(|problem| problem.path.clone())
        .collect::<Vec<_>>();
    assert_eq!(
        paths,
        [PathBuf::from("docs/broken.md")],
        "{:?}",
        snapshot.problems
    );
}

#[test]
fn primary_reports_an_unattributable_file_but_not_an_active_items_directories() {
    let shared = repository_with_two_contexts_sharing_an_item();
    // Unparseable, so primary cannot learn which item this file is. It stays a
    // primary problem even though it sits at the path of an active item.
    fs::write(
        shared.fixture.root.join("docs/first.md"),
        "---\nmanyhands_managed: true\nnot: [valid\n",
    )
    .unwrap();
    // A source-level problem in that item's comment directory on primary.
    let directory = shared
        .fixture
        .root
        .join(".manyhands/comments")
        .join(shared.first.to_string());
    fs::create_dir_all(&directory).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink("missing", directory.join("01ARZ3NDEKTSV4RRFFQ69G5FC3.md")).unwrap();

    let RefreshOutcome::Refreshed { snapshot } = shared
        .enabled
        .service
        .refresh_repository(refresh_request!(&shared.fixture.root))
        .unwrap()
    else {
        panic!("expected stable refresh");
    };

    assert_one_effective_copy(&shared, &snapshot);
    let paths = snapshot
        .problems
        .iter()
        .filter_map(|problem| problem.path.clone())
        .collect::<Vec<_>>();
    assert_eq!(
        paths,
        [PathBuf::from("docs/first.md")],
        "{:?}",
        snapshot.problems
    );
}

#[test]
fn document_worktree_with_a_second_source_for_its_item_is_rejected() {
    let shared = repository_with_two_contexts_sharing_an_item();
    let root = shared.fixture.root.canonicalize().unwrap();
    let own = context_worktree(&root, &shared.first);
    fs::write(
        own.join("docs/copy.md"),
        document_source_with(&shared.first, "Copy"),
    )
    .unwrap();

    let before = support::repository_and_worktree_snapshot(&shared.fixture);
    let operation_id = support::operation_id();
    let RefreshOutcome::Refreshed { snapshot } = shared
        .enabled
        .service
        .refresh_repository(refresh_request!(&shared.fixture.root, operation_id))
        .unwrap()
    else {
        panic!("expected stable refresh");
    };

    // The duplicate leaves the context without a valid identified item, so it
    // is reported as a context problem and not silently indexed.
    assert!(!item_contexts(&snapshot).contains_key(&shared.first.to_string()));
    assert!(
        snapshot
            .problems
            .iter()
            .any(|problem| problem.code == "context"),
        "{:?}",
        snapshot.problems
    );
    let path = format!(".manyhands/worktrees/{}", shared.first);
    assert!(
        snapshot
            .problems
            .iter()
            .any(|problem| problem.code == "context"
                && problem.context.as_deref() == Some(root.as_path())
                && problem.path.as_deref() == Some(Path::new(&path)))
    );
    assert_stored_diagnostic(&shared.enabled.service, &own, "context", "");
    let rows_before = stored_diagnostics(&shared.enabled.service);
    assert_eq!(
        shared
            .enabled
            .service
            .repository_snapshot(&shared.fixture.root)
            .unwrap(),
        snapshot
    );
    assert_eq!(
        shared
            .enabled
            .service
            .refresh_repository(refresh_request!(&shared.fixture.root, operation_id))
            .unwrap(),
        RefreshOutcome::IndexPending { root }
    );
    assert_eq!(
        shared
            .enabled
            .service
            .repository_snapshot(&shared.fixture.root)
            .unwrap(),
        snapshot
    );
    assert_eq!(stored_diagnostics(&shared.enabled.service), rows_before);
    assert_eq!(
        support::repository_and_worktree_snapshot(&shared.fixture),
        before
    );
}
