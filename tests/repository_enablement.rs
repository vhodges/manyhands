use git2::{BranchType, Config, ConfigLevel, Repository};
use manyhands::{
    canonical,
    repository::{
        AddRemoteRequest, CommitIdentity, ConfigurationInspection, CreateRepositoryRequest,
        EnableRepositoryOutcome, EnableRepositoryRequest, FailurePoint, IdentityInspection,
        PublicationRemoteOutcome, REGISTRY_FILE, RecoveryInspection, RegistryConnectionPhase,
        RemoteOutcome, RemoveRegistrationOutcome, RemoveRegistrationRequest, RemoveRemoteRequest,
        RepositoryErrorKind, RepositoryOperation, RepositoryService, SetPublicationRemoteRequest,
    },
};
use rusqlite::{Connection, OptionalExtension};
use std::{
    process::Command,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

mod support;

#[path = "repository_enablement/enablement_index.rs"]
mod enablement_index;

#[path = "repository_enablement/unusable_identity.rs"]
mod unusable_identity;

fn isolated_effective_config(source: &str) -> (tempfile::TempDir, Config) {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("global.gitconfig");
    std::fs::write(&path, source).unwrap();
    let mut config = Config::new().unwrap();
    config.add_file(&path, ConfigLevel::Global, false).unwrap();
    (directory, config)
}

fn repository_snapshot(repository: &Repository, root: &std::path::Path) -> RepositorySnapshot {
    let mut references = repository
        .references()
        .unwrap()
        .map(|reference| {
            let reference = reference.unwrap();
            (
                reference.name().unwrap().to_owned(),
                reference.symbolic_target().map(str::to_owned),
                reference.target(),
            )
        })
        .collect::<Vec<_>>();
    references.sort_by(|left, right| left.0.cmp(&right.0));
    let head = repository.find_reference("HEAD").unwrap();

    RepositorySnapshot {
        head: (
            head.name().unwrap().to_owned(),
            head.symbolic_target().map(str::to_owned),
            head.target(),
        ),
        references,
        common_config: std::fs::read(repository.commondir().join("config")).unwrap(),
        exclude: std::fs::read(repository.commondir().join("info/exclude")).ok(),
        fixture: std::fs::read(root.join("fixture.txt")).ok(),
        statuses: repository
            .statuses(None)
            .unwrap()
            .iter()
            .map(|entry| (entry.path().unwrap().to_owned(), entry.status().bits()))
            .collect(),
    }
}

#[derive(Debug, PartialEq, Eq)]
struct RepositorySnapshot {
    head: (String, Option<String>, Option<git2::Oid>),
    references: Vec<(String, Option<String>, Option<git2::Oid>)>,
    common_config: Vec<u8>,
    exclude: Option<Vec<u8>>,
    fixture: Option<Vec<u8>>,
    statuses: Vec<(String, u32)>,
}

fn registry_row_count(data: &std::path::Path) -> i64 {
    Connection::open(data.join(REGISTRY_FILE))
        .unwrap()
        .query_row("SELECT COUNT(*) FROM repositories", [], |row| row.get(0))
        .unwrap()
}

fn registry_row(
    data: &std::path::Path,
    root: &std::path::Path,
) -> Option<(String, String, i64, i64)> {
    let root = fixture_root_key(root);
    Connection::open(data.join(REGISTRY_FILE))
        .unwrap()
        .query_row(
            "SELECT accessibility, config_blob_oid, refresh_required, enabled_at
             FROM repositories WHERE root_path = ?1",
            [root.to_str().unwrap()],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .optional()
        .expect("registry row query succeeds")
}

fn fixture_root_key(root: &std::path::Path) -> std::path::PathBuf {
    match root.canonicalize() {
        Ok(root) => root,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => root
            .parent()
            .expect("fixture target has a parent")
            .canonicalize()
            .expect("fixture target parent exists")
            .join(root.file_name().expect("fixture target has a leaf")),
        Err(error) => panic!("cannot resolve fixture root: {error}"),
    }
}

fn enable_request(root: &std::path::Path, primary_branch: &str) -> EnableRepositoryRequest {
    enable_request_with_operation_id(root, primary_branch, support::operation_id())
}

fn enable_request_with_operation_id(
    root: &std::path::Path,
    primary_branch: &str,
    operation_id: manyhands::repository::OperationId,
) -> EnableRepositoryRequest {
    EnableRepositoryRequest {
        root: root.to_owned(),
        primary_branch: primary_branch.to_owned(),
        identity: None,
        operation_id,
    }
}

fn create_request(root: &std::path::Path, primary_branch: &str) -> CreateRepositoryRequest {
    create_request_with_operation_id(root, primary_branch, support::operation_id())
}

fn create_request_with_operation_id(
    root: &std::path::Path,
    primary_branch: &str,
    operation_id: manyhands::repository::OperationId,
) -> CreateRepositoryRequest {
    CreateRepositoryRequest {
        root: root.to_owned(),
        primary_branch: primary_branch.to_owned(),
        identity: Some(CommitIdentity {
            name: "Created Author".to_owned(),
            email: "created@example.invalid".to_owned(),
        }),
        operation_id,
    }
}

fn add_remote_request(root: &std::path::Path, name: &str, url: &str) -> AddRemoteRequest {
    AddRemoteRequest {
        root: root.to_owned(),
        name: name.to_owned(),
        url: url.to_owned(),
        operation_id: support::operation_id(),
    }
}

fn publication_request(root: &std::path::Path, name: Option<&str>) -> SetPublicationRemoteRequest {
    publication_request_with_operation_id(root, name, support::operation_id())
}

fn publication_request_with_operation_id(
    root: &std::path::Path,
    name: Option<&str>,
    operation_id: manyhands::repository::OperationId,
) -> SetPublicationRemoteRequest {
    SetPublicationRemoteRequest {
        root: root.to_owned(),
        name: name.map(str::to_owned),
        operation_id,
    }
}

fn remove_remote_request(root: &std::path::Path, name: &str) -> RemoveRemoteRequest {
    RemoveRemoteRequest {
        root: root.to_owned(),
        name: name.to_owned(),
        operation_id: support::operation_id(),
    }
}

fn remove_registration_request(root: &std::path::Path) -> RemoveRegistrationRequest {
    remove_registration_request_with_operation_id(root, support::operation_id())
}

fn remove_registration_request_with_operation_id(
    root: &std::path::Path,
    operation_id: manyhands::repository::OperationId,
) -> RemoveRegistrationRequest {
    RemoveRegistrationRequest {
        root: root.to_owned(),
        operation_id,
    }
}

fn commit_count(repository: &Repository) -> usize {
    let mut walk = repository.revwalk().unwrap();
    walk.push_head().unwrap();
    walk.count()
}

fn head_configuration(repository: &Repository) -> Vec<u8> {
    let tree = repository.head().unwrap().peel_to_tree().unwrap();
    let entry = tree
        .get_path(std::path::Path::new(canonical::CONFIG_PATH))
        .unwrap();
    repository.find_blob(entry.id()).unwrap().content().to_vec()
}

fn head_configuration_oid(repository: &Repository) -> git2::Oid {
    let tree = repository.head().unwrap().peel_to_tree().unwrap();
    tree.get_path(std::path::Path::new(canonical::CONFIG_PATH))
        .unwrap()
        .id()
}

fn remote_names(repository: &Repository) -> Vec<String> {
    let mut names = repository
        .remotes()
        .unwrap()
        .iter()
        .flatten()
        .map(str::to_owned)
        .collect::<Vec<_>>();
    names.sort();
    names
}

fn assert_registry_matches_head(data: &std::path::Path, fixture: &support::TestRepository) {
    let row = registry_row(data, &fixture.root).unwrap();
    assert_eq!(
        row.1,
        head_configuration_oid(&fixture.repository).to_string()
    );
}

fn failing_service(data: &std::path::Path, point: FailurePoint) -> RepositoryService {
    support::FailOnce::at(point).open_service(data)
}

fn assert_pending_lifecycle(
    service: &RepositoryService,
    root: &std::path::Path,
    operation_id: manyhands::repository::OperationId,
    operation: RepositoryOperation,
    completed_step: Option<&str>,
) {
    assert_eq!(
        service.recovery_inspection(root).unwrap(),
        vec![RecoveryInspection::Pending {
            operation_id,
            operation,
            root: fixture_root_key(root),
            item_id: None,
            context: None,
            completed_step: completed_step.map(str::to_owned),
            next_action: operation,
        }]
    );
}

/// A failure whose writes were all restored leaves nothing to finish.
fn assert_no_pending_lifecycle(service: &RepositoryService, root: &std::path::Path) {
    assert_eq!(service.recovery_inspection(root).unwrap(), vec![]);
}

#[test]
fn create_nonexistent_project_initializes_enables_and_registers_main() {
    let data = tempfile::tempdir().unwrap();
    let parent = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let root = parent.path().join("project");

    let outcome = service
        .create_and_enable(create_request(&root, "main"))
        .unwrap();

    let EnableRepositoryOutcome::Enabled { commit_oid } = outcome else {
        panic!("expected an initialization commit");
    };
    let repository = Repository::open(&root).unwrap();
    assert_eq!(repository.head().unwrap().shorthand(), Some("main"));
    assert_eq!(support::head_commit(&repository), Some(commit_oid));
    assert_eq!(
        repository
            .config()
            .unwrap()
            .get_string("user.name")
            .unwrap(),
        "Created Author"
    );
    assert_eq!(
        repository
            .config()
            .unwrap()
            .get_string("user.email")
            .unwrap(),
        "created@example.invalid"
    );
    assert_eq!(
        repository.find_commit(commit_oid).unwrap().message(),
        Some("Initialize Manyhands")
    );
    assert_eq!(registry_row_count(data.path()), 1);
}

#[test]
fn create_existing_empty_project_initializes_enables_and_registers_main() {
    let data = tempfile::tempdir().unwrap();
    let parent = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let root = parent.path().join("project");
    std::fs::create_dir(&root).unwrap();

    let outcome = service
        .create_and_enable(create_request(&root, "main"))
        .unwrap();

    assert!(matches!(outcome, EnableRepositoryOutcome::Enabled { .. }));
    let repository = Repository::open(&root).unwrap();
    assert_eq!(repository.head().unwrap().shorthand(), Some("main"));
    assert_eq!(
        Config::open(&repository.path().join("config"))
            .unwrap()
            .get_string("user.name")
            .unwrap(),
        "Created Author"
    );
    assert_eq!(
        repository
            .find_commit(repository.head().unwrap().target().unwrap())
            .unwrap()
            .message(),
        Some("Initialize Manyhands")
    );
    assert_eq!(registry_row_count(data.path()), 1);
}

#[test]
fn create_rejects_invalid_requests_without_creating_a_repository_or_target() {
    let data = tempfile::tempdir().unwrap();
    let parent = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let nonempty = parent.path().join("nonempty");
    std::fs::create_dir(&nonempty).unwrap();
    std::fs::write(nonempty.join("file"), "content").unwrap();
    let missing_parent_target = parent.path().join("missing").join("project");
    let file_target = parent.path().join("file");
    std::fs::write(&file_target, "file\n").unwrap();
    let invalid_branch_target = parent.path().join("invalid-branch");
    let identity_required_target = parent.path().join("identity-required");

    let nonempty_error = service
        .create_and_enable(create_request(&nonempty, "main"))
        .unwrap_err();
    let missing_parent_error = service
        .create_and_enable(create_request(&missing_parent_target, "main"))
        .unwrap_err();
    let file_error = service
        .create_and_enable(create_request(&file_target, "main"))
        .unwrap_err();
    let invalid_branch_error = service
        .create_and_enable(create_request(&invalid_branch_target, "main..bad"))
        .unwrap_err();
    let identity_required = service
        .create_and_enable(CreateRepositoryRequest {
            root: identity_required_target.clone(),
            primary_branch: "main".to_owned(),
            identity: None,
            operation_id: support::operation_id(),
        })
        .unwrap();

    assert_eq!(
        nonempty_error.operation,
        RepositoryOperation::CreateAndEnable
    );
    assert_eq!(nonempty_error.kind, RepositoryErrorKind::InvalidPath);
    assert_eq!(
        missing_parent_error.operation,
        RepositoryOperation::CreateAndEnable
    );
    assert_eq!(missing_parent_error.kind, RepositoryErrorKind::InvalidPath);
    assert_eq!(file_error.operation, RepositoryOperation::CreateAndEnable);
    assert_eq!(file_error.kind, RepositoryErrorKind::InvalidPath);
    assert_eq!(
        invalid_branch_error.operation,
        RepositoryOperation::CreateAndEnable
    );
    assert_eq!(
        invalid_branch_error.kind,
        RepositoryErrorKind::InvalidConfiguration
    );
    assert_eq!(identity_required, EnableRepositoryOutcome::IdentityRequired);
    assert!(!missing_parent_target.exists());
    assert!(!invalid_branch_target.exists());
    assert!(!identity_required_target.exists());
    assert!(nonempty.join("file").is_file());
    assert!(!nonempty.join(".git").exists());
    assert!(file_target.is_file());
    assert_eq!(registry_row_count(data.path()), 0);
}

#[test]
fn create_preinitialization_failure_removes_only_its_own_empty_target() {
    let data = tempfile::tempdir().unwrap();
    let parent = tempfile::tempdir().unwrap();
    let created_root = parent.path().join("created");
    let existing_root = parent.path().join("existing");
    std::fs::create_dir(&existing_root).unwrap();

    for root in [&created_root, &existing_root] {
        let service = failing_service(data.path(), FailurePoint::BeforeRepositoryInitialization);

        let error = service
            .create_and_enable(create_request(root, "main"))
            .unwrap_err();

        assert_eq!(error.operation, RepositoryOperation::CreateAndEnable);
        assert_eq!(error.kind, RepositoryErrorKind::InjectedFailure);
    }
    assert!(!created_root.exists());
    assert!(existing_root.is_dir());
    assert!(std::fs::read_dir(&existing_root).unwrap().next().is_none());
    assert_eq!(registry_row_count(data.path()), 0);
}

#[test]
fn service_creates_its_local_registry_in_the_supplied_data_directory() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();

    assert!(data.path().join(REGISTRY_FILE).is_file());
    assert!(!data.path().join(".git").exists());
    #[allow(clippy::drop_non_drop)] // Retained to make future service cleanup explicit.
    drop(service);
}

#[test]
fn service_reports_an_io_error_when_its_data_directory_is_a_file() {
    let data_file = tempfile::NamedTempFile::new().unwrap();

    let error = match RepositoryService::open_at(data_file.path()) {
        Ok(_) => panic!("a regular file cannot be a data directory"),
        Err(error) => error,
    };

    assert_eq!(error.operation, RepositoryOperation::OpenRegistry);
    assert_eq!(error.kind, RepositoryErrorKind::Io);
}

#[test]
fn service_reports_a_sqlite_error_when_its_registry_path_is_a_directory() {
    let data = tempfile::tempdir().unwrap();
    std::fs::create_dir(data.path().join(REGISTRY_FILE)).unwrap();

    let error = match RepositoryService::open_at(data.path()) {
        Ok(_) => panic!("a directory cannot be a SQLite database"),
        Err(error) => error,
    };

    assert_eq!(error.operation, RepositoryOperation::OpenRegistry);
    assert_eq!(error.kind, RepositoryErrorKind::Sqlite);
    assert!(std::error::Error::source(&error).is_some());
}

#[test]
fn registry_creates_repository_and_discovery_metadata_schema() {
    let data = tempfile::tempdir().unwrap();
    RepositoryService::open_at(data.path()).unwrap();

    let connection = Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
    let tables = connection
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")
        .unwrap()
        .query_map([], |row| row.get::<_, String>(0))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    let columns = connection
        .prepare("PRAGMA table_info(repositories)")
        .unwrap()
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, i64>(5)?,
            ))
        })
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    let root_path_is_unique = connection
        .prepare("PRAGMA index_list(repositories)")
        .unwrap()
        .query_map([], |row| {
            Ok((row.get::<_, String>(1)?, row.get::<_, i64>(2)?))
        })
        .unwrap()
        .filter_map(Result::ok)
        .filter(|(_, unique)| *unique == 1)
        .any(|(index, _)| {
            connection
                .prepare(&format!("PRAGMA index_info({index})"))
                .unwrap()
                .query_row([], |row| row.get::<_, String>(2))
                .unwrap()
                == "root_path"
        });
    let shared_ssh_key_columns = connection
        .prepare("PRAGMA table_info(shared_ssh_keys)")
        .unwrap()
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, Option<String>>(4)?,
                row.get::<_, i64>(5)?,
            ))
        })
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    let private_key_path_is_unique = connection
        .prepare("PRAGMA index_list(shared_ssh_keys)")
        .unwrap()
        .query_map([], |row| {
            Ok((row.get::<_, String>(1)?, row.get::<_, i64>(2)?))
        })
        .unwrap()
        .filter_map(Result::ok)
        .filter(|(_, unique)| *unique == 1)
        .any(|(index, _)| {
            connection
                .prepare(&format!("PRAGMA index_info({index})"))
                .unwrap()
                .query_row([], |row| row.get::<_, String>(2))
                .unwrap()
                == "private_key_path"
        });
    let selected_index = connection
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
        .unwrap();
    let selected_index_column: String = connection
        .prepare("PRAGMA index_info(shared_ssh_keys_one_selected_idx)")
        .unwrap()
        .query_row([], |row| row.get(2))
        .unwrap();
    assert!(
        connection
            .execute(
                "INSERT INTO shared_ssh_keys (
                    id, label, ownership, private_key_path, private_source_state,
                    public_metadata_state, selected
                ) VALUES (NULL, 'Missing ID', 'imported', '/keys/missing-id', 'available', 'not-provided', 0)",
                [],
            )
            .is_err()
    );

    assert_eq!(
        tables,
        [
            "comment_publication_bindings",
            "configuration_observations",
            "confirmation_records",
            "context_retirement_absence_receipts",
            "context_retirement_attempts",
            "context_retirement_effect_intents",
            "context_retirement_index_claims",
            "context_retirement_preservation_claims",
            "context_retirement_preservations",
            "context_retirement_records",
            "context_retirement_reentries",
            "context_retirement_worktree_resumptions",
            "contexts",
            "discovered_comments",
            "discovered_folders",
            "discovered_items",
            "document_promotions",
            "item_edges",
            "item_merges",
            "item_problems",
            "key_material_operations",
            "key_registry_changes",
            "local_context_sync_conflicts",
            "local_context_sync_execution",
            "local_context_sync_images",
            "local_context_sync_records",
            "local_context_sync_request_control",
            "local_context_sync_resolution_cancellation",
            "local_context_sync_resolutions",
            "local_context_sync_steps",
            "operation_record_contexts",
            "operation_records",
            "owned_generated_keys",
            "poll_retirement_candidates",
            "poll_retirement_child_sources",
            "poll_retirement_passes",
            "poll_retirement_targets",
            "primary_activity",
            "problems",
            "pull_request_links",
            "registry_installation",
            "registry_migrations",
            "remote_carried_generations",
            "remote_conflict_give_ups",
            "remote_conflict_written_paths",
            "remote_context_states",
            "remote_identity_confirmations",
            "remote_integration_merge_metadata",
            "remote_integration_steps",
            "remote_integration_windows",
            "remote_observation_batches",
            "remote_operation_failure_details",
            "remote_operation_records",
            "remote_poll_dispositions",
            "remote_poll_materializations",
            "remote_polling_state",
            "remote_publication_attempts",
            "remote_ref_observations",
            "remote_resolution_attempts",
            "remote_resolution_index_artifacts",
            "remote_resolution_owners",
            "remote_resolution_paths",
            "remote_resolution_ref_log_artifacts",
            "repositories",
            "repository_setups",
            "request_operations",
            "request_prune_state",
            "request_records",
            "retired_contexts",
            "retirement_advertisement_provenance",
            "retirement_observation_pin_releases",
            "retirement_observation_pins",
            "retirement_observation_receipts",
            "shared_ssh_keys",
            "ssh_host_pins",
            "ticket_closures",
        ]
    );
    assert_eq!(
        columns,
        [
            ("id".to_owned(), "INTEGER".to_owned(), 0, 1),
            ("root_path".to_owned(), "TEXT".to_owned(), 1, 0),
            ("enabled_at".to_owned(), "INTEGER".to_owned(), 1, 0),
            ("accessibility".to_owned(), "TEXT".to_owned(), 1, 0),
            ("config_blob_oid".to_owned(), "TEXT".to_owned(), 0, 0),
            ("refresh_required".to_owned(), "INTEGER".to_owned(), 1, 0),
            ("refreshed_at".to_owned(), "INTEGER".to_owned(), 0, 0),
            ("publication".to_owned(), "TEXT".to_owned(), 1, 0),
        ]
    );
    assert!(root_path_is_unique);
    assert_eq!(
        shared_ssh_key_columns,
        [
            ("id".to_owned(), "TEXT".to_owned(), 1, None, 1),
            ("label".to_owned(), "TEXT".to_owned(), 1, None, 0),
            ("ownership".to_owned(), "TEXT".to_owned(), 1, None, 0),
            ("private_key_path".to_owned(), "TEXT".to_owned(), 1, None, 0),
            ("public_key_path".to_owned(), "TEXT".to_owned(), 0, None, 0),
            (
                "public_key_fingerprint".to_owned(),
                "TEXT".to_owned(),
                0,
                None,
                0
            ),
            (
                "private_source_state".to_owned(),
                "TEXT".to_owned(),
                1,
                None,
                0
            ),
            (
                "public_metadata_state".to_owned(),
                "TEXT".to_owned(),
                1,
                None,
                0
            ),
            (
                "selected".to_owned(),
                "INTEGER".to_owned(),
                1,
                Some("0".to_owned()),
                0
            ),
        ]
    );
    assert!(private_key_path_is_unique);
    assert_eq!(
        selected_index,
        ("shared_ssh_keys_one_selected_idx".to_owned(), 1, 1)
    );
    assert_eq!(selected_index_column, "selected");

    for (id, private_key_path, selected) in [
        ("key-one", "/keys/one", 1),
        ("key-two", "/keys/two", 0),
        ("key-three", "/keys/three", 0),
    ] {
        connection
            .execute(
                "INSERT INTO shared_ssh_keys (
                    id, label, ownership, private_key_path, private_source_state,
                    public_metadata_state, selected
                ) VALUES (?1, 'Key', 'imported', ?2, 'available', 'not-provided', ?3)",
                (id, private_key_path, selected),
            )
            .unwrap();
    }
    connection
        .execute(
            "INSERT INTO shared_ssh_keys (
                id, label, ownership, private_key_path, private_source_state,
                public_metadata_state
            ) VALUES ('key-default', 'Default', 'generated', '/keys/default', 'missing', 'not-provided')",
            [],
        )
        .unwrap();
    assert_eq!(
        connection
            .query_row(
                "SELECT selected FROM shared_ssh_keys WHERE id = 'key-default'",
                [],
                |row| row.get::<_, i64>(0),
            )
            .unwrap(),
        0
    );
    let private_source_states = ["available", "missing", "unavailable"];
    let public_metadata_states = ["not-provided", "available", "unavailable"];
    for private_source_state in private_source_states {
        for public_metadata_state in public_metadata_states {
            let id = format!("key-{private_source_state}-{public_metadata_state}");
            let private_key_path = format!("/keys/{id}");
            connection
                .execute(
                    "INSERT INTO shared_ssh_keys (
                        id, label, ownership, private_key_path, private_source_state,
                        public_metadata_state, selected
                    ) VALUES (?1, 'Allowed states', 'imported', ?2, ?3, ?4, 0)",
                    (
                        id,
                        private_key_path,
                        private_source_state,
                        public_metadata_state,
                    ),
                )
                .unwrap();
        }
    }
    for private_source_state in private_source_states {
        assert_eq!(
            connection
                .query_row(
                    "SELECT COUNT(*) FROM shared_ssh_keys
                     WHERE label = 'Allowed states' AND private_source_state = ?1",
                    [private_source_state],
                    |row| row.get::<_, i64>(0),
                )
                .unwrap(),
            public_metadata_states.len() as i64
        );
    }
    for public_metadata_state in public_metadata_states {
        assert_eq!(
            connection
                .query_row(
                    "SELECT COUNT(*) FROM shared_ssh_keys
                     WHERE label = 'Allowed states' AND public_metadata_state = ?1",
                    [public_metadata_state],
                    |row| row.get::<_, i64>(0),
                )
                .unwrap(),
            private_source_states.len() as i64
        );
    }
    for (id, ownership, private_source_state, public_metadata_state, selected) in [
        (
            "key-invalid-ownership",
            "unknown",
            "available",
            "not-provided",
            0,
        ),
        (
            "key-invalid-private-source-state",
            "imported",
            "unknown",
            "not-provided",
            0,
        ),
        (
            "key-invalid-public-metadata-state",
            "imported",
            "available",
            "unknown",
            0,
        ),
        (
            "key-invalid-selected",
            "imported",
            "available",
            "not-provided",
            2,
        ),
    ] {
        assert!(
            connection
                .execute(
                    "INSERT INTO shared_ssh_keys (
                    id, label, ownership, private_key_path, private_source_state,
                    public_metadata_state, selected
                ) VALUES (?1, 'Invalid', ?2, ?3, ?4, ?5, ?6)",
                    (
                        id,
                        ownership,
                        format!("/keys/{id}"),
                        private_source_state,
                        public_metadata_state,
                        selected,
                    ),
                )
                .is_err()
        );
    }
    assert!(
        connection
            .execute(
                "INSERT INTO shared_ssh_keys (
                id, label, ownership, private_key_path, private_source_state,
                public_metadata_state, selected
            ) VALUES ('key-four', 'Key', 'imported', '/keys/four', 'available', 'not-provided', 1)",
                [],
            )
            .is_err()
    );
    assert!(
        connection
            .execute(
                "INSERT INTO shared_ssh_keys (
                id, label, ownership, private_key_path, private_source_state,
                public_metadata_state, selected
            ) VALUES ('key-five', 'Key', 'imported', '/keys/one', 'available', 'not-provided', 0)",
                [],
            )
            .is_err()
    );

    for (root_path, refresh_required) in [("/repository/zero", 0), ("/repository/one", 1)] {
        connection
            .execute(
                "INSERT INTO repositories (
                    root_path, enabled_at, accessibility, config_blob_oid, refresh_required
                ) VALUES (?1, 1, 'accessible', 'blob', ?2)",
                (root_path, refresh_required),
            )
            .unwrap();
    }
    for (root_path, refresh_required) in [("/repository/two", 2), ("/repository/negative", -1)] {
        assert!(
            connection
                .execute(
                    "INSERT INTO repositories (
                        root_path, enabled_at, accessibility, config_blob_oid, refresh_required
                    ) VALUES (?1, 1, 'accessible', 'blob', ?2)",
                    (root_path, refresh_required),
                )
                .is_err()
        );
    }
}

#[test]
fn registry_migration_is_idempotent() {
    let data = tempfile::tempdir().unwrap();
    RepositoryService::open_at(data.path()).unwrap();
    let connection = Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
    let schema_before: String = connection
        .query_row(
            "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'repositories'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    drop(connection);

    RepositoryService::open_at(data.path()).unwrap();

    let connection = Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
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
fn registry_open_waits_for_a_brief_database_lock() {
    assert_registry_open_waits_for_a_brief_database_lock(|_| {});
}

#[test]
fn registry_open_waits_for_a_gated_slow_wal_phase_after_lock_release() {
    let (paused_sent, paused_received) = mpsc::channel();
    let (release_sent, release_received) = mpsc::channel();
    let gate_thread = thread::spawn(move || {
        let paused = paused_received.recv_timeout(Duration::from_secs(10));
        // Hold the observer gate beyond the former one-second phase budget.
        // This is an intentional absence probe, not a startup scheduling sleep.
        let still_paused = paused_received.recv_timeout(Duration::from_millis(1_100));
        let released = release_sent.send(());
        paused.unwrap();
        assert!(matches!(still_paused, Err(mpsc::RecvTimeoutError::Timeout)));
        released.unwrap();
    });

    assert_registry_open_waits_for_a_brief_database_lock(move |phase| {
        if phase == RegistryConnectionPhase::AfterWal {
            paused_sent.send(()).unwrap();
            release_received
                .recv_timeout(Duration::from_secs(10))
                .unwrap();
        }
    });
    gate_thread.join().unwrap();
}

fn assert_registry_open_waits_for_a_brief_database_lock(
    mut observer: impl FnMut(RegistryConnectionPhase) + Send + 'static,
) {
    // One watchdog covers SQLite's five-second busy budget plus startup work;
    // phase notifications describe ordering, not a one-second latency promise.
    const OPEN_WATCHDOG: Duration = Duration::from_secs(10);
    const LOCKED_WINDOW: Duration = Duration::from_millis(25);

    #[derive(Debug, PartialEq, Eq)]
    enum OpenEvent {
        Phase(RegistryConnectionPhase),
        Completed(Result<(), RepositoryErrorKind>),
    }

    let data = tempfile::tempdir().unwrap();
    RepositoryService::open_at(data.path()).unwrap();
    let registry_path = data.path().join(REGISTRY_FILE);
    let lock_connection = Connection::open(&registry_path).unwrap();
    lock_connection
        .pragma_update(None, "journal_mode", "DELETE")
        .unwrap();
    lock_connection.execute_batch("BEGIN EXCLUSIVE").unwrap();
    let (events_sent, events_received) = mpsc::channel();
    let worker_data_directory = data.path().to_path_buf();
    let deadline = Instant::now() + OPEN_WATCHDOG;

    let open_thread = thread::spawn(move || {
        let result = RepositoryService::open_at_with_registry_phase_observer(
            &worker_data_directory,
            |phase| {
                observer(phase);
                let _ = events_sent.send(OpenEvent::Phase(phase));
            },
        );
        let _ = events_sent.send(OpenEvent::Completed(
            result.map(|_| ()).map_err(|error| error.kind),
        ));
    });

    let before_wal =
        events_received.recv_timeout(deadline.saturating_duration_since(Instant::now()));
    let while_locked = events_received.recv_timeout(LOCKED_WINDOW);
    let lock_released = lock_connection.execute_batch("COMMIT");
    // Close the connection even if COMMIT failed, releasing its lock before any
    // assertion or worker join (including a missing BeforeWal notification).
    drop(lock_connection);

    let after_wal =
        events_received.recv_timeout(deadline.saturating_duration_since(Instant::now()));
    let worker_result =
        events_received.recv_timeout(deadline.saturating_duration_since(Instant::now()));
    let worker_joined = open_thread.join();

    lock_released.unwrap();
    assert_eq!(
        before_wal.unwrap(),
        OpenEvent::Phase(RegistryConnectionPhase::BeforeWal)
    );
    assert!(matches!(while_locked, Err(mpsc::RecvTimeoutError::Timeout)));
    assert_eq!(
        after_wal.unwrap(),
        OpenEvent::Phase(RegistryConnectionPhase::AfterWal)
    );
    worker_joined.unwrap();
    assert_eq!(worker_result.unwrap(), OpenEvent::Completed(Ok(())));
}

#[test]
fn registry_uses_wal_and_configures_connection_local_safety_pragmas() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let connection = Connection::open(data.path().join(REGISTRY_FILE)).unwrap();

    let journal_mode: String = connection
        .pragma_query_value(None, "journal_mode", |row| row.get(0))
        .unwrap();
    let (foreign_keys, busy_timeout) = service
        .with_registry_connection_for_testing(|connection| {
            let foreign_keys = connection
                .pragma_query_value(None, "foreign_keys", |row| row.get::<_, i64>(0))
                .unwrap();
            let busy_timeout = connection
                .pragma_query_value(None, "busy_timeout", |row| row.get::<_, i64>(0))
                .unwrap();
            (foreign_keys, busy_timeout)
        })
        .unwrap();

    assert_eq!(journal_mode, "wal");
    assert_eq!(foreign_keys, 1);
    assert!((1..=5_000).contains(&busy_timeout));
}

#[test]
fn inspect_born_repository_reports_its_local_state() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::born_repository();

    let inspection = service.inspect(&fixture.root).unwrap();

    assert_eq!(
        inspection.root,
        std::fs::canonicalize(&fixture.root).unwrap()
    );
    assert_eq!(inspection.head_branch.as_deref(), Some("main"));
    assert_eq!(inspection.local_branches, ["main"]);
    assert!(matches!(
        inspection.configuration,
        ConfigurationInspection::Missing
    ));
    assert_eq!(inspection.identity, IdentityInspection::Available);
    assert!(inspection.remotes.is_empty());
}

#[test]
fn inspect_valid_configuration_preserves_source_bytes() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::born_repository();
    let path = fixture.root.join(canonical::CONFIG_PATH);
    let source = support::config_source();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, &source).unwrap();

    let inspection = service.inspect(&fixture.root).unwrap();

    assert_eq!(
        inspection.configuration,
        ConfigurationInspection::Valid(canonical::parse_repository_config(&source).unwrap())
    );
    assert_eq!(std::fs::read_to_string(path).unwrap(), source);
}

#[test]
fn inspect_invalid_configuration_preserves_its_validation_problem_and_source_bytes() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::born_repository();
    let path = fixture.root.join(canonical::CONFIG_PATH);
    let source = "format_version = 3\nprimary_branch = \"main\"\n";
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, source).unwrap();
    let expected = canonical::parse_repository_config(source).unwrap_err();

    let inspection = service.inspect(&fixture.root).unwrap();

    assert_eq!(
        inspection.configuration,
        ConfigurationInspection::Invalid(expected)
    );
    assert_eq!(std::fs::read_to_string(path).unwrap(), source);
}

#[test]
fn inspect_non_git_path_returns_a_not_repository_error_without_mutation() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let selected = tempfile::tempdir().unwrap();

    let error = service.inspect(selected.path()).unwrap_err();

    assert_eq!(error.operation, RepositoryOperation::Inspect);
    assert_eq!(error.kind, RepositoryErrorKind::NotRepository);
    assert_eq!(error.root, None);
    assert!(!selected.path().join(".git").exists());
}

#[test]
fn inspect_bare_repository_returns_a_bare_repository_error_without_mutation() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::bare_repository();
    let config_before = std::fs::read(fixture.repository.path().join("config")).unwrap();

    let error = service.inspect(&fixture.root).unwrap_err();

    assert_eq!(error.operation, RepositoryOperation::Inspect);
    assert_eq!(error.kind, RepositoryErrorKind::BareRepository);
    assert_eq!(
        error.root,
        Some(std::fs::canonicalize(&fixture.root).unwrap())
    );
    assert_eq!(
        std::fs::read(fixture.repository.path().join("config")).unwrap(),
        config_before
    );
}

#[test]
fn inspect_non_root_repository_path_returns_a_path_validation_error() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::born_repository();
    let nested = fixture.root.join("nested");
    std::fs::create_dir(&nested).unwrap();
    let before = repository_snapshot(&fixture.repository, &fixture.root);
    let registry_before = registry_row_count(data.path());

    let error = service.inspect(&nested).unwrap_err();

    assert_eq!(error.operation, RepositoryOperation::Inspect);
    assert_eq!(error.kind, RepositoryErrorKind::InvalidPath);
    assert_eq!(
        error.root,
        Some(std::fs::canonicalize(&fixture.root).unwrap())
    );
    assert_eq!(
        repository_snapshot(&fixture.repository, &fixture.root),
        before
    );
    assert_eq!(registry_row_count(data.path()), registry_before);
}

#[test]
fn inspect_file_path_returns_a_path_validation_error() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let selected = tempfile::NamedTempFile::new().unwrap();

    let error = service.inspect(selected.path()).unwrap_err();

    assert_eq!(error.operation, RepositoryOperation::Inspect);
    assert_eq!(error.kind, RepositoryErrorKind::InvalidPath);
}

#[test]
fn inspect_detached_head_returns_a_recoverable_error_without_mutation() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::born_repository();
    let head = fixture.repository.head().unwrap().target().unwrap();
    fixture.repository.set_head_detached(head).unwrap();
    let before = repository_snapshot(&fixture.repository, &fixture.root);
    let registry_before = registry_row_count(data.path());

    let error = service.inspect(&fixture.root).unwrap_err();

    assert_eq!(error.operation, RepositoryOperation::Inspect);
    assert_eq!(error.kind, RepositoryErrorKind::DetachedHead);
    assert_eq!(
        error.root,
        Some(std::fs::canonicalize(&fixture.root).unwrap())
    );
    assert_eq!(
        repository_snapshot(&fixture.repository, &fixture.root),
        before
    );
    assert_eq!(registry_row_count(data.path()), registry_before);
}

#[test]
fn inspect_unborn_repository_reports_its_symbolic_branch_without_creating_a_commit() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::unborn_repository();
    fixture.repository.set_head("refs/heads/main").unwrap();
    let before = repository_snapshot(&fixture.repository, &fixture.root);
    let mut effective_config = Config::new().unwrap();

    let inspection = service
        .inspect_with_identity_config_for_testing(&fixture.root, &mut effective_config)
        .unwrap();

    assert_eq!(inspection.head_branch.as_deref(), Some("main"));
    assert!(inspection.local_branches.is_empty());
    assert_eq!(inspection.identity, IdentityInspection::Required);
    assert_eq!(
        repository_snapshot(&fixture.repository, &fixture.root),
        before
    );
    assert!(
        fixture
            .repository
            .find_reference("HEAD")
            .unwrap()
            .target()
            .is_none()
    );
}

#[test]
fn identity_local_complete_values_are_available() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::born_repository();

    let inspection = service.inspect(&fixture.root).unwrap();

    assert_eq!(inspection.identity, IdentityInspection::Available);
}

#[test]
fn identity_missing_effective_values_are_required_without_global_config() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::repository_without_local_identity();
    let mut effective_config = git2::Config::new().unwrap();

    let inspection = service
        .inspect_with_identity_config_for_testing(&fixture.root, &mut effective_config)
        .unwrap();

    assert_eq!(inspection.identity, IdentityInspection::Required);
}

#[test]
fn identity_partial_local_values_are_not_completed_by_effective_global_values() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::repository_without_local_identity();
    let local_config_path = fixture.repository.path().join("config");
    let mut local_config = Config::open(&local_config_path).unwrap();
    local_config.set_str("user.name", "Local Name").unwrap();
    let (config_directory, mut effective_config) =
        isolated_effective_config("[user]\nemail = global@example.invalid\n");
    let local_source = config_directory.path().join("local.gitconfig");
    std::fs::write(&local_source, "[user]\nname = Local Name\n").unwrap();
    effective_config
        .add_file(&local_source, ConfigLevel::Local, false)
        .unwrap();

    let inspection = service
        .inspect_with_identity_config_for_testing(&fixture.root, &mut effective_config)
        .unwrap();

    assert_eq!(inspection.identity, IdentityInspection::Required);
}

#[test]
fn identity_complete_same_level_effective_values_are_available() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::repository_without_local_identity();
    let (_config_directory, mut effective_config) =
        isolated_effective_config("[user]\nname = Global Name\nemail = global@example.invalid\n");

    let inspection = service
        .inspect_with_identity_config_for_testing(&fixture.root, &mut effective_config)
        .unwrap();

    assert_eq!(inspection.identity, IdentityInspection::Available);
}

#[test]
fn identity_uses_common_local_config_when_inspecting_a_linked_worktree() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::born_repository();
    let mut config = fixture.repository.config().unwrap();
    config.set_str("user.name", "Common Local Name").unwrap();
    config
        .set_str("user.email", "common-local@example.invalid")
        .unwrap();
    let worktree_directory = tempfile::tempdir().unwrap();
    let worktree_path = worktree_directory.path().join("linked");
    let worktree = fixture
        .repository
        .worktree("linked", &worktree_path, None)
        .unwrap();
    let linked = Repository::open_from_worktree(&worktree).unwrap();

    let inspection = service.inspect(&worktree_path).unwrap();

    assert!(linked.is_worktree());
    assert_eq!(inspection.identity, IdentityInspection::Available);
}

#[test]
fn enable_born_main_writes_canonical_config_exclusion_and_single_file_commit() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::born_repository();
    std::fs::write(fixture.repository.path().join("info/exclude"), b"*.tmp\r\n").unwrap();
    let before = support::head_commit(&fixture.repository).unwrap();

    let outcome = service
        .enable(enable_request(&fixture.root, "main"))
        .unwrap();

    let EnableRepositoryOutcome::Enabled { commit_oid } = outcome else {
        panic!("expected an initialization commit");
    };
    assert_ne!(commit_oid, before);
    assert_eq!(
        support::tracked_configuration(&fixture.root).unwrap(),
        canonical::serialize_repository_config(&canonical::RepositoryConfig {
            primary_branch: "main".to_owned(),
            publication_remote: None,
            unknown: toml::Table::new(),
        })
        .unwrap()
        .into_bytes()
    );
    let exclude = support::exclude_bytes(&fixture.repository).unwrap();
    assert_eq!(
        exclude
            .split(|byte| *byte == b'\n')
            .filter(|line| line.strip_suffix(b"\r").unwrap_or(line) == b".manyhands/worktrees/")
            .count(),
        1
    );
    let commit = fixture.repository.find_commit(commit_oid).unwrap();
    assert_eq!(commit.message(), Some("Initialize Manyhands"));
    let parent = commit.parent(0).unwrap();
    let diff = fixture
        .repository
        .diff_tree_to_tree(
            Some(&parent.tree().unwrap()),
            Some(&commit.tree().unwrap()),
            None,
        )
        .unwrap();
    assert_eq!(diff.deltas().len(), 1);
    assert_eq!(
        diff.deltas().next().unwrap().new_file().path(),
        Some(std::path::Path::new(canonical::CONFIG_PATH))
    );
    let root = std::fs::canonicalize(&fixture.root).unwrap();
    let entry = fixture
        .repository
        .head()
        .unwrap()
        .peel_to_tree()
        .unwrap()
        .get_path(std::path::Path::new(canonical::CONFIG_PATH))
        .unwrap();
    let row = registry_row(data.path(), &root).unwrap();
    assert_eq!(registry_row_count(data.path()), 1);
    assert_eq!(row.0, "accessible");
    assert!(!row.1.is_empty());
    assert_eq!(row.1, entry.id().to_string());
    assert_eq!(row.2, 0);
    assert!(row.3 > 0);
}

#[test]
fn registration_retries_existing_configuration_without_another_commit_or_row() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::born_repository();

    let operation_id = support::new_operation_id();
    let first_request = enable_request_with_operation_id(&fixture.root, "main", operation_id);
    let retry_request =
        enable_request_with_operation_id(&fixture.root.join("."), "main", operation_id);
    assert_eq!(first_request.operation_id, retry_request.operation_id);
    let first = service.enable(first_request).unwrap();
    let EnableRepositoryOutcome::Enabled { commit_oid } = first else {
        panic!("expected an initialization commit");
    };
    let canonical_root = std::fs::canonicalize(&fixture.root).unwrap();

    let second = service.enable(retry_request).unwrap();

    assert_eq!(second, EnableRepositoryOutcome::AlreadyEnabled);
    assert_eq!(support::head_commit(&fixture.repository), Some(commit_oid));
    assert_eq!(registry_row_count(data.path()), 1);
    assert!(registry_row(data.path(), &canonical_root).is_some());
}

/// A repository enabled through one data directory is enabled through a
/// second: the second registers it and indexes it, and commits nothing.
#[test]
fn enabling_a_repository_enabled_elsewhere_registers_and_indexes_it() {
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    let fixture = support::born_repository();
    let enabled = RepositoryService::open_at(first.path())
        .unwrap()
        .enable(enable_request(&fixture.root, "main"))
        .unwrap();
    assert!(matches!(enabled, EnableRepositoryOutcome::Enabled { .. }));
    let head = support::head_commit(&fixture.repository);
    let service = RepositoryService::open_at(second.path()).unwrap();
    let root = std::fs::canonicalize(&fixture.root).unwrap();
    assert_eq!(registry_row(second.path(), &root), None);

    let outcome = service
        .enable(enable_request(&fixture.root, "main"))
        .unwrap();

    assert_eq!(outcome, EnableRepositoryOutcome::AlreadyEnabled);
    assert_eq!(support::head_commit(&fixture.repository), head);
    let row = registry_row(second.path(), &root).expect("registered");
    assert_eq!(registry_row_count(second.path()), 1);
    assert_eq!(row.0, "accessible");
    // Indexed: nothing is left for a refresh to do.
    assert_eq!(row.2, 0);
}

#[test]
fn registration_reconciliation_preserves_the_original_enabled_timestamp() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::born_repository();
    service
        .enable(enable_request(&fixture.root, "main"))
        .unwrap();
    let root = std::fs::canonicalize(&fixture.root).unwrap();
    Connection::open(data.path().join(REGISTRY_FILE))
        .unwrap()
        .execute(
            "UPDATE repositories SET enabled_at = 123 WHERE root_path = ?1",
            [root.to_str().unwrap()],
        )
        .unwrap();

    let outcome = service
        .enable(enable_request(&fixture.root, "main"))
        .unwrap();

    assert_eq!(outcome, EnableRepositoryOutcome::AlreadyEnabled);
    assert_eq!(registry_row(data.path(), &root).unwrap().3, 123);
}

#[test]
fn remote_listing_addition_and_removal_use_only_local_configuration() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::born_repository();
    let unreachable = "ssh://git@127.0.0.1:1/never-contacted.git";

    assert_eq!(
        service
            .add_remote(add_remote_request(&fixture.root, "origin", unreachable))
            .unwrap(),
        RemoteOutcome::Changed
    );
    assert_eq!(
        service.list_remotes(&fixture.root).unwrap(),
        vec![manyhands::repository::RemoteInfo {
            name: "origin".to_owned(),
            fetch_url: unreachable.to_owned(),
            push_url: unreachable.to_owned(),
            publication_eligible: true,
        }]
    );
    assert_eq!(
        service
            .add_remote(add_remote_request(&fixture.root, "origin", unreachable))
            .unwrap(),
        RemoteOutcome::NoChange
    );
    let conflict = service
        .add_remote(add_remote_request(
            &fixture.root,
            "origin",
            "git@example.invalid:other.git",
        ))
        .unwrap_err();
    assert_eq!(conflict.kind, RepositoryErrorKind::RemoteNameConflict);
    assert_eq!(
        service
            .remove_remote(remove_remote_request(&fixture.root, "origin"))
            .unwrap(),
        RemoteOutcome::Changed
    );
    assert_eq!(
        service
            .remove_remote(remove_remote_request(&fixture.root, "origin"))
            .unwrap(),
        RemoteOutcome::NoChange
    );
}

#[test]
fn remote_mutations_refresh_registered_rows_and_preserve_authoritative_git_on_registry_failure() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::born_repository();
    service
        .enable(enable_request(&fixture.root, "main"))
        .unwrap();
    let root = std::fs::canonicalize(&fixture.root).unwrap();
    let registry = data.path().join(REGISTRY_FILE);

    Connection::open(&registry)
        .unwrap()
        .execute(
            "UPDATE repositories SET refresh_required = 0 WHERE root_path = ?1",
            [root.to_str().unwrap()],
        )
        .unwrap();
    service
        .add_remote(add_remote_request(
            &fixture.root,
            "origin",
            "git@example.invalid:project.git",
        ))
        .unwrap();
    assert_eq!(registry_row(data.path(), &root).unwrap().2, 0);
    Connection::open(&registry)
        .unwrap()
        .execute(
            "UPDATE repositories SET refresh_required = 0 WHERE root_path = ?1",
            [root.to_str().unwrap()],
        )
        .unwrap();
    service
        .remove_remote(remove_remote_request(&fixture.root, "origin"))
        .unwrap();
    assert_eq!(registry_row(data.path(), &root).unwrap().2, 0);

    std::fs::remove_file(&registry).unwrap();
    std::fs::create_dir(&registry).unwrap();
    let add_pending = service
        .add_remote(add_remote_request(
            &fixture.root,
            "origin",
            "git@example.invalid:project.git",
        ))
        .unwrap();
    assert!(matches!(add_pending, RemoteOutcome::IndexPending { .. }));
    assert!(fixture.repository.find_remote("origin").is_ok());

    let remove_pending = service
        .remove_remote(remove_remote_request(&fixture.root, "origin"))
        .unwrap();
    assert!(matches!(remove_pending, RemoteOutcome::IndexPending { .. }));
    assert!(fixture.repository.find_remote("origin").is_err());
}

#[test]
fn publication_remote_requires_ssh_fetch_and_effective_push_urls() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::born_repository();
    service
        .enable(enable_request(&fixture.root, "main"))
        .unwrap();

    for (name, url) in [
        ("ssh", "ssh://git@example.invalid/group/project.git"),
        ("ssh-no-user", "ssh://example.invalid/group/project.git"),
        ("scp", "git@example.invalid:group/project.git"),
        ("scp-absolute", "git@example.invalid:/group/project.git"),
        ("scp-home", "git@example.invalid:~/project.git"),
        ("url-home", "ssh://git@example.invalid/~/project.git"),
        ("scp-query", "git@example.invalid:project.git?other"),
        ("scp-fragment", "git@example.invalid:project.git#other"),
        ("url-query", "ssh://git@example.invalid/project.git?other"),
        (
            "url-fragment",
            "ssh://git@example.invalid/project.git#other",
        ),
        ("http", "https://example.invalid/group/project.git"),
        ("file", "file:///tmp/project.git"),
        ("local", "/tmp/project.git"),
        ("malformed", "ssh:///project.git"),
        ("drive", "C:/project.git"),
        ("drive-relative", "C:project.git"),
        ("drive-backslash", "C:\\project.git"),
        ("empty-port", "ssh://git@example.invalid:/project.git"),
        ("text-port", "ssh://git@example.invalid:abc/project.git"),
        ("large-port", "ssh://git@example.invalid:65536/project.git"),
        ("zero-port", "ssh://git@example.invalid:0/project.git"),
        (
            "encoded-authority",
            "ssh://git@%65xample.invalid/project.git",
        ),
        (
            "password-userinfo",
            "ssh://git:secret@example.invalid/project.git",
        ),
        ("file-scp", "file:repository.git"),
        ("https-scp", "https:repository.git"),
        ("http-scp", "http:repository.git"),
        ("local-colon", "/tmp:repository.git"),
        ("empty-user", "@example.invalid:repository.git"),
    ] {
        service
            .add_remote(add_remote_request(&fixture.root, name, url))
            .unwrap();
    }
    service
        .add_remote(add_remote_request(
            &fixture.root,
            "ssh-push-http",
            "git@example.invalid:fetch.git",
        ))
        .unwrap();
    service
        .add_remote(add_remote_request(
            &fixture.root,
            "http-push-ssh",
            "https://example.invalid/fetch.git",
        ))
        .unwrap();
    let mut config = fixture.repository.config().unwrap();
    config
        .set_str(
            "remote.ssh-push-http.pushurl",
            "https://example.invalid/push.git",
        )
        .unwrap();
    config
        .set_str(
            "remote.http-push-ssh.pushurl",
            "git@example.invalid:push.git",
        )
        .unwrap();

    for name in [
        "ssh",
        "ssh-no-user",
        "scp",
        "scp-absolute",
        "scp-home",
        "url-home",
        "scp-query",
        "scp-fragment",
    ] {
        assert!(matches!(
            service.set_publication_remote(publication_request(&fixture.root, Some(name))),
            Ok(PublicationRemoteOutcome::Changed { .. })
        ));
        let mut index = fixture.repository.index().unwrap();
        index
            .add_path(std::path::Path::new(canonical::CONFIG_PATH))
            .unwrap();
        index.write().unwrap();
    }
    for name in [
        "http",
        "file",
        "local",
        "malformed",
        "drive",
        "drive-relative",
        "drive-backslash",
        "empty-port",
        "text-port",
        "large-port",
        "zero-port",
        "encoded-authority",
        "password-userinfo",
        "file-scp",
        "https-scp",
        "http-scp",
        "local-colon",
        "empty-user",
        "ssh-push-http",
        "http-push-ssh",
        "url-query",
        "url-fragment",
    ] {
        let error = service
            .set_publication_remote(publication_request(&fixture.root, Some(name)))
            .unwrap_err();
        assert_eq!(error.kind, RepositoryErrorKind::InvalidPublicationRemote);
    }
}

#[test]
fn publication_remote_rejects_same_host_local_url_rewrites() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::born_repository();
    service
        .enable(enable_request(&fixture.root, "main"))
        .unwrap();
    service
        .add_remote(add_remote_request(
            &fixture.root,
            "origin",
            "git@example.invalid:group/project.git",
        ))
        .unwrap();
    fixture
        .repository
        .config()
        .unwrap()
        .set_str(
            "url.ssh://other@example.invalid/rewritten/.insteadOf",
            "git@example.invalid:",
        )
        .unwrap();

    let error = service
        .set_publication_remote(publication_request(&fixture.root, Some("origin")))
        .unwrap_err();

    assert_eq!(error.kind, RepositoryErrorKind::InvalidPublicationRemote);
}

#[test]
fn publication_remote_rejects_same_host_local_push_url_rewrites() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::born_repository();
    service
        .enable(enable_request(&fixture.root, "main"))
        .unwrap();
    service
        .add_remote(add_remote_request(
            &fixture.root,
            "origin",
            "git@example.invalid:group/project.git",
        ))
        .unwrap();
    fixture
        .repository
        .config()
        .unwrap()
        .set_str(
            "url.ssh://git@example.invalid/rewritten/.pushInsteadOf",
            "git@example.invalid:",
        )
        .unwrap();

    let error = service
        .set_publication_remote(publication_request(&fixture.root, Some("origin")))
        .unwrap_err();

    assert_eq!(error.kind, RepositoryErrorKind::InvalidPublicationRemote);
}

#[test]
fn publication_remote_rejects_global_fetch_and_push_url_rewrites() {
    const CHILD_MARKER: &str = "MANYHANDS_GLOBAL_REWRITE_TEST_CHILD";
    const CONFIG_DIRECTORY: &str = "MANYHANDS_GLOBAL_REWRITE_CONFIG_DIRECTORY";

    if std::env::var_os(CHILD_MARKER).is_none() {
        let global = tempfile::tempdir().unwrap();
        std::fs::write(
            global.path().join(".gitconfig"),
            "[url \"ssh://other@example.invalid/rewritten/\"]\n\
             \tinsteadOf = fetch-alias:\n\
             [url \"ssh://git@example.invalid/rewritten/\"]\n\
             \tpushInsteadOf = push-alias:\n",
        )
        .unwrap();
        let output = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "publication_remote_rejects_global_fetch_and_push_url_rewrites",
                "--nocapture",
            ])
            .env(CHILD_MARKER, "1")
            .env(CONFIG_DIRECTORY, global.path())
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "global rewrite child failed:\nstdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }

    let global = std::env::var_os(CONFIG_DIRECTORY).unwrap();
    // This exact-test child is the only code in its process using libgit2, so no
    // concurrent configuration access can overlap this global search-path setup.
    unsafe { git2::opts::set_search_path(ConfigLevel::Global, global).unwrap() };

    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::born_repository();
    service
        .enable(enable_request(&fixture.root, "main"))
        .unwrap();
    for (name, url) in [
        ("fetch-rewritten", "fetch-alias:group/project.git"),
        ("push-rewritten", "push-alias:group/project.git"),
    ] {
        service
            .add_remote(add_remote_request(&fixture.root, name, url))
            .unwrap();
    }

    for name in ["fetch-rewritten", "push-rewritten"] {
        let error = service
            .set_publication_remote(publication_request(&fixture.root, Some(name)))
            .unwrap_err();
        assert_eq!(error.kind, RepositoryErrorKind::InvalidPublicationRemote);
    }
}

#[test]
fn publication_selection_commits_only_canonical_configuration_changes() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::born_repository();
    service
        .enable(enable_request(&fixture.root, "main"))
        .unwrap();
    service
        .add_remote(add_remote_request(
            &fixture.root,
            "origin",
            "git@example.invalid:project.git",
        ))
        .unwrap();
    let before = support::head_commit(&fixture.repository).unwrap();

    let PublicationRemoteOutcome::Changed { commit_oid } = service
        .set_publication_remote(publication_request(&fixture.root, Some("origin")))
        .unwrap()
    else {
        panic!("expected publication commit");
    };
    let commit = fixture.repository.find_commit(commit_oid).unwrap();
    assert_eq!(
        commit.message(),
        Some("Configure Manyhands publication remote")
    );
    assert_eq!(commit.parent_id(0).unwrap(), before);
    assert!(
        support::tracked_configuration(&fixture.root)
            .unwrap()
            .windows("publication_remote = \"origin\"".len())
            .any(|line| line == b"publication_remote = \"origin\"")
    );
    let mut index = fixture.repository.index().unwrap();
    index
        .add_path(std::path::Path::new(canonical::CONFIG_PATH))
        .unwrap();
    index.write().unwrap();
    assert_eq!(
        service
            .set_publication_remote(publication_request(&fixture.root, Some("origin")))
            .unwrap(),
        PublicationRemoteOutcome::Changed { commit_oid }
    );
    assert!(matches!(
        service.set_publication_remote(publication_request(&fixture.root, None)),
        Ok(PublicationRemoteOutcome::Changed { .. })
    ));
}

#[test]
fn publication_remote_selection_keeps_mode_and_forge() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::born_repository();
    service
        .enable(enable_request(&fixture.root, "main"))
        .unwrap();
    for name in ["origin", "backup"] {
        service
            .add_remote(add_remote_request(
                &fixture.root,
                name,
                "git@example.invalid:project.git",
            ))
            .unwrap();
    }
    // The committed blob must be canonical, so it is the serializer's output.
    let mut config = canonical::parse_repository_config(
        "format_version = 2\nprimary_branch = \"main\"\npublication_remote = \"origin\"\nintegration = \"pull_request\"\n\n[forge]\nkind = \"bitbucket-cloud\"\nextra = true\n",
    )
    .unwrap();
    let expected_forge = config.forge();
    assert!(expected_forge.is_some());
    let source = canonical::serialize_repository_config(&config).unwrap();
    assert!(source.starts_with("format_version = 2\n"));
    support::commit_tracked_configuration(&fixture, &source);

    assert!(matches!(
        service.set_publication_remote(publication_request(&fixture.root, Some("backup"))),
        Ok(PublicationRemoteOutcome::Changed { .. })
    ));
    let committed = String::from_utf8(head_configuration(&fixture.repository)).unwrap();
    assert!(committed.starts_with("format_version = 2\n"), "{committed}");
    let reparsed = canonical::parse_repository_config(&committed).unwrap();
    assert_eq!(reparsed.publication_remote.as_deref(), Some("backup"));
    assert_eq!(reparsed.integration(), canonical::Integration::PullRequest);
    assert_eq!(reparsed.forge(), expected_forge);
    config.publication_remote = Some("backup".into());
    assert_eq!(reparsed, config);
    assert_eq!(
        reparsed.unknown["forge"]["extra"],
        toml::Value::Boolean(true)
    );

    // Clearing the remote of a pull-request repository is refused, and the
    // committed configuration stays as it was.
    let mut index = fixture.repository.index().unwrap();
    index
        .add_path(std::path::Path::new(canonical::CONFIG_PATH))
        .unwrap();
    index.write().unwrap();
    let before = head_configuration_oid(&fixture.repository);
    let head = support::head_commit(&fixture.repository).unwrap();
    let error = service
        .set_publication_remote(publication_request(&fixture.root, None))
        .unwrap_err();
    assert_eq!(error.kind, RepositoryErrorKind::InvalidConfiguration);
    assert_eq!(head_configuration_oid(&fixture.repository), before);
    assert_eq!(support::head_commit(&fixture.repository).unwrap(), head);
}

#[test]
fn publication_repeated_changes_accept_the_expected_stale_live_index() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::born_repository();
    service
        .enable(enable_request(&fixture.root, "main"))
        .unwrap();
    for name in ["origin", "backup"] {
        service
            .add_remote(add_remote_request(
                &fixture.root,
                name,
                "git@example.invalid:project.git",
            ))
            .unwrap();
    }

    let PublicationRemoteOutcome::Changed {
        commit_oid: selected,
    } = service
        .set_publication_remote(publication_request(&fixture.root, Some("origin")))
        .unwrap()
    else {
        panic!("expected selection commit");
    };
    let PublicationRemoteOutcome::Changed {
        commit_oid: replaced,
    } = service
        .set_publication_remote(publication_request(&fixture.root, Some("backup")))
        .unwrap()
    else {
        panic!("expected replacement commit");
    };
    let PublicationRemoteOutcome::Changed {
        commit_oid: cleared,
    } = service
        .set_publication_remote(publication_request(&fixture.root, None))
        .unwrap()
    else {
        panic!("expected clearing commit");
    };

    assert_ne!(selected, replaced);
    assert_ne!(replaced, cleared);
    assert_eq!(
        service
            .set_publication_remote(publication_request(&fixture.root, None))
            .unwrap(),
        PublicationRemoteOutcome::NoChange
    );
}

#[test]
fn publication_selection_rejects_a_missing_live_index_configuration_entry() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::born_repository();
    service
        .enable(enable_request(&fixture.root, "main"))
        .unwrap();
    service
        .add_remote(add_remote_request(
            &fixture.root,
            "origin",
            "git@example.invalid:project.git",
        ))
        .unwrap();
    let head_before = support::head_commit(&fixture.repository);
    // Enablement now leaves this entry current. Deliberately stage its
    // deletion while retaining the worktree file to exercise the refusal.
    let mut index = fixture.repository.index().unwrap();
    index
        .remove_path(std::path::Path::new(canonical::CONFIG_PATH))
        .unwrap();
    index.write().unwrap();

    let error = service
        .set_publication_remote(publication_request(&fixture.root, Some("origin")))
        .unwrap_err();

    assert_eq!(error.kind, RepositoryErrorKind::DirtyConfigurationPath);
    assert_eq!(support::head_commit(&fixture.repository), head_before);
}

#[test]
fn publication_selection_rejects_a_staged_malformed_ancestor_configuration_blob() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::born_repository();
    support::commit_tracked_configuration(
        &fixture,
        "format_version = 9\nprimary_branch = \"main\"\n",
    );
    let malformed = support::head_commit(&fixture.repository).unwrap();
    support::commit_tracked_configuration(&fixture, &support::config_source());
    service
        .add_remote(add_remote_request(
            &fixture.root,
            "origin",
            "git@example.invalid:project.git",
        ))
        .unwrap();
    let entry = fixture
        .repository
        .find_commit(malformed)
        .unwrap()
        .tree()
        .unwrap()
        .get_path(std::path::Path::new(canonical::CONFIG_PATH))
        .unwrap();
    let mut index = fixture.repository.index().unwrap();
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
            id: entry.id(),
            flags: 0,
            flags_extended: 0,
            path: canonical::CONFIG_PATH.as_bytes().to_vec(),
        })
        .unwrap();
    index.write().unwrap();

    let error = service
        .set_publication_remote(publication_request(&fixture.root, Some("origin")))
        .unwrap_err();

    assert_eq!(error.kind, RepositoryErrorKind::DirtyConfigurationPath);
}

#[test]
fn publication_selection_rejects_a_staged_valid_but_noncanonical_ancestor_configuration_blob() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::born_repository();
    support::commit_tracked_configuration(
        &fixture,
        "primary_branch = \"main\"\nformat_version = 1\n",
    );
    let noncanonical = support::head_commit(&fixture.repository).unwrap();
    support::commit_tracked_configuration(&fixture, &support::config_source());
    service
        .add_remote(add_remote_request(
            &fixture.root,
            "origin",
            "git@example.invalid:project.git",
        ))
        .unwrap();
    let entry = fixture
        .repository
        .find_commit(noncanonical)
        .unwrap()
        .tree()
        .unwrap()
        .get_path(std::path::Path::new(canonical::CONFIG_PATH))
        .unwrap();
    let mut index = fixture.repository.index().unwrap();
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
            id: entry.id(),
            flags: 0,
            flags_extended: 0,
            path: canonical::CONFIG_PATH.as_bytes().to_vec(),
        })
        .unwrap();
    index.write().unwrap();

    let error = service
        .set_publication_remote(publication_request(&fixture.root, Some("origin")))
        .unwrap_err();

    assert_eq!(error.kind, RepositoryErrorKind::DirtyConfigurationPath);
}

#[test]
fn publication_pending_commit_retries_registration_without_another_commit() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::born_repository();
    service
        .enable(enable_request(&fixture.root, "main"))
        .unwrap();
    service
        .add_remote(add_remote_request(
            &fixture.root,
            "origin",
            "git@example.invalid:project.git",
        ))
        .unwrap();
    let registry = data.path().join(REGISTRY_FILE);
    std::fs::remove_file(&registry).unwrap();
    std::fs::create_dir(&registry).unwrap();
    let operation_id = support::operation_id();

    let PublicationRemoteOutcome::RegistrationPending { commit_oid } = service
        .set_publication_remote(publication_request_with_operation_id(
            &fixture.root,
            Some("origin"),
            operation_id,
        ))
        .unwrap()
    else {
        panic!("expected pending registration");
    };
    assert_eq!(support::head_commit(&fixture.repository), Some(commit_oid));
    assert!(
        support::tracked_configuration(&fixture.root)
            .unwrap()
            .windows("publication_remote = \"origin\"".len())
            .any(|line| line == b"publication_remote = \"origin\"")
    );

    std::fs::remove_dir(&registry).unwrap();
    let mut index = fixture.repository.index().unwrap();
    index
        .add_path(std::path::Path::new(canonical::CONFIG_PATH))
        .unwrap();
    index.write().unwrap();
    let retry_service = RepositoryService::open_at(data.path()).unwrap();
    assert_eq!(
        retry_service
            .set_publication_remote(publication_request_with_operation_id(
                &fixture.root,
                Some("origin"),
                operation_id,
            ))
            .unwrap(),
        PublicationRemoteOutcome::Changed { commit_oid }
    );
    assert_eq!(support::head_commit(&fixture.repository), Some(commit_oid));
    let root = std::fs::canonicalize(&fixture.root).unwrap();
    assert_eq!(
        registry_row(data.path(), &root).unwrap().1,
        fixture
            .repository
            .find_commit(commit_oid)
            .unwrap()
            .tree()
            .unwrap()
            .get_path(std::path::Path::new(canonical::CONFIG_PATH))
            .unwrap()
            .id()
            .to_string()
    );

    std::fs::remove_file(&registry).unwrap();
    std::fs::create_dir(&registry).unwrap();
    let pending = retry_service
        .set_publication_remote(publication_request(&fixture.root, Some("origin")))
        .unwrap_err();
    assert_eq!(pending.kind, RepositoryErrorKind::RegistryRefreshPending);
    assert_eq!(support::head_commit(&fixture.repository), Some(commit_oid));
}

#[test]
fn publication_selection_blocks_selected_removal_and_dirty_configuration_path() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::born_repository();
    service
        .enable(enable_request(&fixture.root, "main"))
        .unwrap();
    service
        .add_remote(add_remote_request(
            &fixture.root,
            "origin",
            "git@example.invalid:project.git",
        ))
        .unwrap();
    service
        .set_publication_remote(publication_request(&fixture.root, Some("origin")))
        .unwrap();

    let removal = service
        .remove_remote(remove_remote_request(&fixture.root, "origin"))
        .unwrap_err();
    assert_eq!(removal.kind, RepositoryErrorKind::SelectedRemoteRemoval);
    let mut dirty_source =
        String::from_utf8(support::tracked_configuration(&fixture.root).unwrap()).unwrap();
    dirty_source.push_str("unrelated = true\n");
    std::fs::write(fixture.root.join(canonical::CONFIG_PATH), dirty_source).unwrap();
    let dirty = service
        .set_publication_remote(publication_request(&fixture.root, None))
        .unwrap_err();
    assert_eq!(dirty.kind, RepositoryErrorKind::DirtyConfigurationPath);
}

#[test]
fn publication_selection_rejects_a_staged_configuration_edit_without_mutation() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::born_repository();
    service
        .enable(enable_request(&fixture.root, "main"))
        .unwrap();
    service
        .add_remote(add_remote_request(
            &fixture.root,
            "origin",
            "git@example.invalid:project.git",
        ))
        .unwrap();
    let path = fixture.root.join(canonical::CONFIG_PATH);
    let source = std::fs::read(&path).unwrap();
    let mut staged = source.clone();
    staged.extend_from_slice(b"staged = true\n");
    std::fs::write(&path, &staged).unwrap();
    let mut index = fixture.repository.index().unwrap();
    index
        .add_path(std::path::Path::new(canonical::CONFIG_PATH))
        .unwrap();
    index.write().unwrap();
    std::fs::write(&path, &source).unwrap();
    let head_before = support::head_commit(&fixture.repository);

    let error = service
        .set_publication_remote(publication_request(&fixture.root, Some("origin")))
        .unwrap_err();

    assert_eq!(error.kind, RepositoryErrorKind::DirtyConfigurationPath);
    assert_eq!(support::head_commit(&fixture.repository), head_before);
    assert_eq!(std::fs::read(path).unwrap(), source);
}

#[test]
fn publication_selection_rejects_a_staged_configuration_type_change_without_mutation() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::born_repository();
    service
        .enable(enable_request(&fixture.root, "main"))
        .unwrap();
    service
        .add_remote(add_remote_request(
            &fixture.root,
            "origin",
            "git@example.invalid:project.git",
        ))
        .unwrap();
    let path = fixture.root.join(canonical::CONFIG_PATH);
    let source = std::fs::read(&path).unwrap();
    let mut index = fixture.repository.index().unwrap();
    let blob = fixture.repository.blob(&source).unwrap();
    index
        .add(&git2::IndexEntry {
            ctime: git2::IndexTime::new(0, 0),
            mtime: git2::IndexTime::new(0, 0),
            dev: 0,
            ino: 0,
            mode: 0o120000,
            uid: 0,
            gid: 0,
            file_size: source.len() as u32,
            id: blob,
            flags: 0,
            flags_extended: 0,
            path: canonical::CONFIG_PATH.as_bytes().to_vec(),
        })
        .unwrap();
    index.write().unwrap();
    let head_before = support::head_commit(&fixture.repository);

    let error = service
        .set_publication_remote(publication_request(&fixture.root, Some("origin")))
        .unwrap_err();

    assert_eq!(error.kind, RepositoryErrorKind::DirtyConfigurationPath);
    assert_eq!(support::head_commit(&fixture.repository), head_before);
    assert_eq!(std::fs::read(path).unwrap(), source);
}

#[test]
fn publication_selection_rejects_a_staged_configuration_deletion_with_restored_worktree() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::born_repository();
    service
        .enable(enable_request(&fixture.root, "main"))
        .unwrap();
    service
        .add_remote(add_remote_request(
            &fixture.root,
            "origin",
            "git@example.invalid:project.git",
        ))
        .unwrap();
    let path = fixture.root.join(canonical::CONFIG_PATH);
    let source = std::fs::read(&path).unwrap();
    let mut index = fixture.repository.index().unwrap();
    index
        .remove_path(std::path::Path::new(canonical::CONFIG_PATH))
        .unwrap();
    index.write().unwrap();
    std::fs::write(&path, &source).unwrap();
    let head_before = support::head_commit(&fixture.repository);

    let error = service
        .set_publication_remote(publication_request(&fixture.root, Some("origin")))
        .unwrap_err();

    assert_eq!(error.kind, RepositoryErrorKind::DirtyConfigurationPath);
    assert_eq!(support::head_commit(&fixture.repository), head_before);
    assert_eq!(std::fs::read(path).unwrap(), source);
}

#[cfg(unix)]
#[test]
fn publication_selection_rejects_an_executable_configuration_file_without_mutation() {
    use std::os::unix::fs::PermissionsExt;

    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::born_repository();
    service
        .enable(enable_request(&fixture.root, "main"))
        .unwrap();
    service
        .add_remote(add_remote_request(
            &fixture.root,
            "origin",
            "git@example.invalid:project.git",
        ))
        .unwrap();
    let path = fixture.root.join(canonical::CONFIG_PATH);
    let source = std::fs::read(&path).unwrap();
    let mut permissions = std::fs::metadata(&path).unwrap().permissions();
    permissions.set_mode(0o700);
    std::fs::set_permissions(&path, permissions).unwrap();
    let head_before = support::head_commit(&fixture.repository);
    let index_before = support::index_bytes(&fixture.repository);
    let registry_before = registry_row(data.path(), &std::fs::canonicalize(&fixture.root).unwrap());

    let error = service
        .set_publication_remote(publication_request(&fixture.root, Some("origin")))
        .unwrap_err();

    assert_eq!(error.kind, RepositoryErrorKind::DirtyConfigurationPath);
    assert_eq!(support::head_commit(&fixture.repository), head_before);
    assert_eq!(support::index_bytes(&fixture.repository), index_before);
    assert_eq!(std::fs::read(path).unwrap(), source);
    assert_eq!(
        registry_row(data.path(), &std::fs::canonicalize(&fixture.root).unwrap()),
        registry_before
    );
    assert_eq!(
        fixture.repository.find_remote("origin").unwrap().url(),
        Some("git@example.invalid:project.git")
    );
}

#[cfg(unix)]
#[test]
fn publication_selection_rejects_a_symlink_configuration_file_without_mutation() {
    use std::os::unix::fs::symlink;

    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::born_repository();
    service
        .enable(enable_request(&fixture.root, "main"))
        .unwrap();
    service
        .add_remote(add_remote_request(
            &fixture.root,
            "origin",
            "git@example.invalid:project.git",
        ))
        .unwrap();
    let path = fixture.root.join(canonical::CONFIG_PATH);
    let source = std::fs::read(&path).unwrap();
    let external = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(external.path(), &source).unwrap();
    std::fs::remove_file(&path).unwrap();
    symlink(external.path(), &path).unwrap();
    let head_before = support::head_commit(&fixture.repository);
    let index_before = support::index_bytes(&fixture.repository);
    let registry_before = registry_row(data.path(), &std::fs::canonicalize(&fixture.root).unwrap());

    let error = service
        .set_publication_remote(publication_request(&fixture.root, Some("origin")))
        .unwrap_err();

    assert_eq!(error.kind, RepositoryErrorKind::DirtyConfigurationPath);
    assert_eq!(support::head_commit(&fixture.repository), head_before);
    assert_eq!(support::index_bytes(&fixture.repository), index_before);
    assert_eq!(std::fs::read(path).unwrap(), source);
    assert_eq!(
        registry_row(data.path(), &std::fs::canonicalize(&fixture.root).unwrap()),
        registry_before
    );
    assert_eq!(
        fixture.repository.find_remote("origin").unwrap().url(),
        Some("git@example.invalid:project.git")
    );
}

#[test]
fn publication_noop_selection_rejects_a_staged_configuration_change() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::born_repository();
    service
        .enable(enable_request(&fixture.root, "main"))
        .unwrap();
    service
        .add_remote(add_remote_request(
            &fixture.root,
            "origin",
            "git@example.invalid:project.git",
        ))
        .unwrap();
    service
        .set_publication_remote(publication_request(&fixture.root, Some("origin")))
        .unwrap();
    let path = fixture.root.join(canonical::CONFIG_PATH);
    let source = std::fs::read(&path).unwrap();
    let mut index = fixture.repository.index().unwrap();
    index
        .add_path(std::path::Path::new(canonical::CONFIG_PATH))
        .unwrap();
    index.write().unwrap();
    let mut staged = source.clone();
    staged.extend_from_slice(b"staged = true\n");
    std::fs::write(&path, &staged).unwrap();
    let mut index = fixture.repository.index().unwrap();
    index
        .add_path(std::path::Path::new(canonical::CONFIG_PATH))
        .unwrap();
    index.write().unwrap();
    std::fs::write(&path, &source).unwrap();
    let head_before = support::head_commit(&fixture.repository);

    let error = service
        .set_publication_remote(publication_request(&fixture.root, Some("origin")))
        .unwrap_err();

    assert_eq!(error.kind, RepositoryErrorKind::DirtyConfigurationPath);
    assert_eq!(support::head_commit(&fixture.repository), head_before);
    assert_eq!(std::fs::read(path).unwrap(), source);
}

#[test]
fn publication_noop_clear_rejects_an_unstaged_configuration_change() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::born_repository();
    service
        .enable(enable_request(&fixture.root, "main"))
        .unwrap();
    let path = fixture.root.join(canonical::CONFIG_PATH);
    let mut dirty = std::fs::read(&path).unwrap();
    dirty.extend_from_slice(b"unstaged = true\n");
    std::fs::write(&path, &dirty).unwrap();
    let head_before = support::head_commit(&fixture.repository);

    let error = service
        .set_publication_remote(publication_request(&fixture.root, None))
        .unwrap_err();

    assert_eq!(error.kind, RepositoryErrorKind::DirtyConfigurationPath);
    assert_eq!(support::head_commit(&fixture.repository), head_before);
    assert_eq!(std::fs::read(path).unwrap(), dirty);
}

#[cfg(target_os = "linux")]
#[test]
fn registration_rejects_a_non_utf8_canonical_root_before_enablement_mutation() {
    use std::os::unix::ffi::OsStrExt;

    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let root = data
        .path()
        .join(std::ffi::OsStr::from_bytes(b"repository-\xff"));
    std::fs::create_dir(&root).unwrap();
    let repository = Repository::init(&root).unwrap();
    let before = repository_snapshot(&repository, &root);

    let error = service
        .enable(EnableRepositoryRequest {
            root: root.clone(),
            primary_branch: "main".to_owned(),
            identity: Some(CommitIdentity {
                name: "Rejected Author".to_owned(),
                email: "rejected@example.invalid".to_owned(),
            }),
            operation_id: support::operation_id(),
        })
        .unwrap_err();

    assert_eq!(error.operation, RepositoryOperation::Enable);
    assert_eq!(error.kind, RepositoryErrorKind::InvalidPath);
    assert_eq!(error.root, Some(std::fs::canonicalize(&root).unwrap()));
    assert_eq!(repository_snapshot(&repository, &root), before);
    assert_eq!(registry_row_count(data.path()), 0);
}

#[test]
fn registration_failure_after_commit_is_pending_and_a_retry_registers_without_committing() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::born_repository();
    let registry = data.path().join(REGISTRY_FILE);
    std::fs::remove_file(&registry).unwrap();
    std::fs::create_dir(&registry).unwrap();
    let operation_id = support::operation_id();

    let first = service
        .enable(enable_request_with_operation_id(
            &fixture.root,
            "main",
            operation_id,
        ))
        .unwrap();
    let EnableRepositoryOutcome::RegistrationPending { commit_oid } = first else {
        panic!("expected the committed initialization to remain pending registration");
    };
    assert_eq!(support::head_commit(&fixture.repository), Some(commit_oid));

    let error = service
        .enable(enable_request_with_operation_id(
            &fixture.root,
            "main",
            operation_id,
        ))
        .unwrap_err();
    assert_eq!(error.operation, RepositoryOperation::Enable);
    assert_eq!(error.kind, RepositoryErrorKind::Sqlite);

    std::fs::remove_dir(&registry).unwrap();
    let retry = service
        .enable(enable_request_with_operation_id(
            &fixture.root,
            "main",
            operation_id,
        ))
        .unwrap();

    assert_eq!(retry, EnableRepositoryOutcome::AlreadyEnabled);
    assert_eq!(support::head_commit(&fixture.repository), Some(commit_oid));
    assert_eq!(registry_row_count(data.path()), 1);
}

#[test]
fn remove_registration_only_deletes_its_canonical_registry_row() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::born_repository();
    service
        .enable(enable_request(&fixture.root, "main"))
        .unwrap();
    let before = repository_snapshot(&fixture.repository, &fixture.root);
    let operation_id = support::operation_id();

    let removed = service
        .remove_registration(remove_registration_request_with_operation_id(
            &fixture.root.join("."),
            operation_id,
        ))
        .unwrap();
    let retried = service
        .remove_registration(remove_registration_request_with_operation_id(
            &fixture.root,
            operation_id,
        ))
        .unwrap();

    assert_eq!(removed, RemoveRegistrationOutcome::Removed);
    assert_eq!(retried, RemoveRegistrationOutcome::NotRegistered);
    assert_eq!(registry_row_count(data.path()), 0);
    assert_eq!(
        repository_snapshot(&fixture.repository, &fixture.root),
        before
    );
}

#[test]
fn remove_registration_rejects_missing_and_file_roots_without_deleting_existing_rows() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::born_repository();
    service
        .enable(enable_request(&fixture.root, "main"))
        .unwrap();
    let missing = fixture.root.join("missing");
    let file = fixture.root.join("file");
    std::fs::write(&file, "file\n").unwrap();

    for root in [&missing, &file] {
        let error = service
            .remove_registration(remove_registration_request(root))
            .unwrap_err();
        assert_eq!(error.operation, RepositoryOperation::RemoveRegistration);
        assert_eq!(error.kind, RepositoryErrorKind::InvalidPath);
        assert_eq!(registry_row_count(data.path()), 1);
    }
}

#[test]
fn remove_registration_of_a_missing_root_preserves_the_displaced_repository() {
    assert_displaced_registration_is_removed(false);
}

#[test]
fn remove_registration_without_git_preserves_all_remaining_files() {
    assert_displaced_registration_is_removed(true);
}

fn assert_displaced_registration_is_removed(git_only: bool) {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::born_repository();
    service
        .enable(enable_request(&fixture.root, "main"))
        .unwrap();
    let root = fixture.root.canonicalize().unwrap();
    drop(fixture.repository);
    let displaced = tempfile::tempdir().unwrap();
    let moved = displaced.path().join("displaced");
    std::fs::rename(
        if git_only {
            root.join(".git")
        } else {
            root.clone()
        },
        &moved,
    )
    .unwrap();
    let before = support::confirmation::tree(displaced.path());
    let remaining = git_only.then(|| support::confirmation::tree(&root));

    assert_eq!(
        service
            .remove_registration(remove_registration_request(&root))
            .unwrap(),
        RemoveRegistrationOutcome::Removed
    );
    assert_eq!(registry_row_count(data.path()), 0);
    assert_eq!(support::confirmation::tree(displaced.path()), before);
    if let Some(remaining) = remaining {
        assert_eq!(support::confirmation::tree(&root), remaining);
    } else {
        assert!(!root.exists());
    }
    // No durable request receipt exists at this lower-level API.
    assert!(
        service
            .remove_registration(remove_registration_request(&root))
            .is_err()
    );
}

#[test]
fn remove_registration_without_git_does_not_open_the_ancestor_repository() {
    let fixture = support::born_repository();
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    service
        .enable(enable_request(&fixture.root, "main"))
        .unwrap();
    let nested = fixture.root.join("nested");
    drop(Repository::init(&nested).unwrap());
    let mut request = support::enable_request(&nested);
    request.identity = Some(CommitIdentity {
        name: "Manyhands Test".into(),
        email: "manyhands-test@example.invalid".into(),
    });
    let outcome = service.enable(request).unwrap();
    assert!(
        matches!(outcome, EnableRepositoryOutcome::Enabled { .. }),
        "nested fixture enablement failed: {outcome:?}"
    );
    let nested = nested.canonicalize().unwrap();
    assert_eq!(registry_row_count(data.path()), 2);
    assert!(registry_row(data.path(), &fixture.root).is_some());
    assert!(registry_row(data.path(), &nested).is_some());
    std::fs::remove_dir_all(nested.join(".git")).unwrap();
    let before = support::confirmation::tree(&fixture.root);

    assert_eq!(
        service
            .remove_registration(remove_registration_request(&nested))
            .unwrap(),
        RemoveRegistrationOutcome::Removed
    );

    assert_eq!(registry_row_count(data.path()), 1);
    assert!(registry_row(data.path(), &fixture.root).is_some());
    assert_eq!(support::confirmation::tree(&fixture.root), before);
}

#[test]
fn remove_registration_rejects_damaged_git_metadata_and_replaced_file_roots() {
    for damage in ["dangling-gitdir", "corrupt-config", "file-root"] {
        let data = tempfile::tempdir().unwrap();
        let service = RepositoryService::open_at(data.path()).unwrap();
        let fixture = support::born_repository();
        service
            .enable(enable_request(&fixture.root, "main"))
            .unwrap();
        let root = fixture.root.canonicalize().unwrap();
        drop(fixture.repository);
        let displaced = tempfile::tempdir().unwrap();
        match damage {
            "dangling-gitdir" => {
                std::fs::rename(root.join(".git"), displaced.path().join("git")).unwrap();
                std::fs::write(root.join(".git"), "gitdir: nowhere\n").unwrap();
            }
            "corrupt-config" => std::fs::write(root.join(".git/config"), "[broken\n").unwrap(),
            "file-root" => {
                std::fs::rename(&root, displaced.path().join("repository")).unwrap();
                std::fs::write(&root, "not a directory").unwrap();
            }
            _ => unreachable!(),
        }
        let before = root.is_dir().then(|| support::confirmation::tree(&root));
        assert!(
            service
                .remove_registration(remove_registration_request(&root))
                .is_err(),
            "{damage}"
        );
        assert_eq!(registry_row_count(data.path()), 1, "{damage}");
        if let Some(before) = before {
            assert_eq!(support::confirmation::tree(&root), before, "{damage}");
        } else {
            assert_eq!(std::fs::read(&root).unwrap(), b"not a directory");
            std::fs::remove_file(&root).unwrap();
        }
    }
}

#[cfg(unix)]
#[test]
fn remove_registration_accepts_live_aliases_but_does_not_guess_a_lost_alias() {
    let fixture = support::born_repository();
    let data = tempfile::tempdir().unwrap();
    let aliases = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    service
        .enable(enable_request(&fixture.root, "main"))
        .unwrap();
    let root = fixture.root.canonicalize().unwrap();
    drop(fixture.repository);
    let alias = aliases.path().join("alias");
    std::os::unix::fs::symlink(&root, &alias).unwrap();
    let moved = aliases.path().join("moved");
    std::fs::rename(&root, &moved).unwrap();
    let error = service
        .remove_registration(remove_registration_request(&alias))
        .unwrap_err();
    assert_eq!(error.kind, RepositoryErrorKind::InvalidPath);
    assert_eq!(registry_row_count(data.path()), 1);

    std::fs::rename(&moved, &root).unwrap();
    assert_eq!(
        service
            .remove_registration(remove_registration_request(&alias))
            .unwrap(),
        RemoveRegistrationOutcome::Removed
    );
}

#[test]
fn remove_registration_rejects_a_linked_worktree_as_a_registration_root() {
    let fixture = support::born_repository();
    let data = tempfile::tempdir().unwrap();
    let worktrees = tempfile::tempdir().unwrap();
    let linked = worktrees.path().join("linked");
    let service = RepositoryService::open_at(data.path()).unwrap();
    service
        .enable(enable_request(&fixture.root, "main"))
        .unwrap();
    fixture
        .repository
        .worktree("linked", &linked, None)
        .unwrap();
    let before = support::repository_and_worktree_snapshot(&fixture);

    let error = service
        .remove_registration(remove_registration_request(&linked))
        .unwrap_err();

    assert_eq!(error.kind, RepositoryErrorKind::InvalidPath);
    assert_eq!(registry_row_count(data.path()), 1);
    assert_eq!(support::repository_and_worktree_snapshot(&fixture), before);
}

#[test]
fn enable_unborn_head_main_ignores_a_different_initial_branch_default() {
    assert_enable_unborn_main_with_master_default("main");
}

#[test]
fn enable_unborn_head_main_repoints_to_confirmed_trunk_despite_initial_branch_default() {
    assert_enable_unborn_main_with_master_default("trunk");
}

fn assert_enable_unborn_main_with_master_default(primary_branch: &str) {
    let data = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    let mut options = git2::RepositoryInitOptions::new();
    options.initial_head("main");
    let repository = Repository::init_opts(root.path(), &options).unwrap();
    Config::open(&repository.path().join("config"))
        .unwrap()
        .set_str("init.defaultBranch", "master")
        .unwrap();
    assert_eq!(
        repository.head().err().unwrap().code(),
        git2::ErrorCode::UnbornBranch
    );
    assert_eq!(repository.references().unwrap().count(), 0);
    let service = RepositoryService::open_at(data.path()).unwrap();

    let outcome = service
        .enable(EnableRepositoryRequest {
            root: root.path().to_owned(),
            primary_branch: primary_branch.to_owned(),
            identity: Some(CommitIdentity {
                name: "Unborn Author".to_owned(),
                email: "unborn@example.invalid".to_owned(),
            }),
            operation_id: support::operation_id(),
        })
        .unwrap();

    let EnableRepositoryOutcome::Enabled { commit_oid } = outcome else {
        panic!("expected a first initialization commit");
    };
    assert_eq!(repository.head().unwrap().shorthand(), Some(primary_branch));
    assert_eq!(support::head_commit(&repository), Some(commit_oid));
    assert_eq!(
        repository.find_commit(commit_oid).unwrap().parent_count(),
        0
    );
    assert_eq!(repository.references().unwrap().count(), 1);
    assert_eq!(
        repository
            .config()
            .unwrap()
            .get_string("init.defaultBranch")
            .unwrap(),
        "master"
    );
    assert_eq!(
        canonical::parse_repository_config(
            std::str::from_utf8(&head_configuration(&repository)).unwrap()
        )
        .unwrap()
        .primary_branch,
        primary_branch
    );
    assert_eq!(registry_row_count(data.path()), 1);
}

#[test]
fn enable_unborn_head_refuses_an_existing_requested_primary_without_mutation() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::born_repository();
    let primary_commit = support::head_commit(&fixture.repository).unwrap();
    fixture.repository.set_head("refs/heads/unborn").unwrap();
    let mut index = fixture.repository.index().unwrap();
    index.clear().unwrap();
    index.write().unwrap();
    std::fs::remove_file(fixture.root.join("fixture.txt")).unwrap();
    assert_eq!(
        fixture.repository.head().err().unwrap().code(),
        git2::ErrorCode::UnbornBranch
    );
    assert!(fixture.repository.statuses(None).unwrap().is_empty());
    let before = repository_snapshot(&fixture.repository, &fixture.root);
    let index_before = support::index_bytes(&fixture.repository);

    let error = service
        .enable(EnableRepositoryRequest {
            root: fixture.root.clone(),
            primary_branch: "main".to_owned(),
            identity: Some(CommitIdentity {
                name: "Unborn Author".to_owned(),
                email: "unborn@example.invalid".to_owned(),
            }),
            operation_id: support::operation_id(),
        })
        .unwrap_err();

    assert_eq!(
        repository_snapshot(&fixture.repository, &fixture.root),
        before
    );
    assert_eq!(support::index_bytes(&fixture.repository), index_before);
    assert_eq!(error.kind, RepositoryErrorKind::WrongCheckedOutBranch);
    assert_eq!(
        fixture.repository.refname_to_id("refs/heads/main").unwrap(),
        primary_commit
    );
    assert!(!fixture.root.join(canonical::CONFIG_PATH).exists());
    assert_eq!(registry_row_count(data.path()), 0);
}

#[test]
fn enable_unborn_trunk_creates_its_first_commit_without_master() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::unborn_repository();

    let outcome = service
        .enable(EnableRepositoryRequest {
            root: fixture.root.clone(),
            primary_branch: "trunk".to_owned(),
            identity: Some(CommitIdentity {
                name: "Trunk Author".to_owned(),
                email: "trunk@example.invalid".to_owned(),
            }),
            operation_id: support::operation_id(),
        })
        .unwrap();

    assert!(matches!(outcome, EnableRepositoryOutcome::Enabled { .. }));
    assert_eq!(
        fixture.repository.head().unwrap().shorthand(),
        Some("trunk")
    );
    assert!(support::head_commit(&fixture.repository).is_some());
    assert!(
        fixture
            .repository
            .find_branch("trunk", BranchType::Local)
            .is_ok()
    );
    assert!(
        fixture
            .repository
            .find_branch("master", BranchType::Local)
            .is_err()
    );
    assert_eq!(
        canonical::parse_repository_config(
            std::str::from_utf8(&support::tracked_configuration(&fixture.root).unwrap()).unwrap()
        )
        .unwrap()
        .primary_branch,
        "trunk"
    );
}

#[test]
fn enable_unborn_untracked_worktree_rejects_without_mutation() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::unborn_repository();
    std::fs::write(fixture.root.join("untracked.txt"), "untracked\n").unwrap();
    let before = repository_snapshot(&fixture.repository, &fixture.root);
    let config_before = support::tracked_configuration(&fixture.root);
    let exclude_before = support::exclude_bytes(&fixture.repository);
    let index_before = support::index_bytes(&fixture.repository);

    let error = service
        .enable(EnableRepositoryRequest {
            root: fixture.root.clone(),
            primary_branch: "trunk".to_owned(),
            identity: Some(CommitIdentity {
                name: "Untracked Author".to_owned(),
                email: "untracked@example.invalid".to_owned(),
            }),
            operation_id: support::operation_id(),
        })
        .unwrap_err();

    assert_eq!(error.kind, RepositoryErrorKind::DirtyWorktree);
    assert_eq!(
        repository_snapshot(&fixture.repository, &fixture.root),
        before
    );
    assert_eq!(support::tracked_configuration(&fixture.root), config_before);
    assert_eq!(support::exclude_bytes(&fixture.repository), exclude_before);
    assert_eq!(support::index_bytes(&fixture.repository), index_before);
    assert_eq!(registry_row_count(data.path()), 0);
}

#[test]
fn enable_unborn_configuration_obstacle_rolls_back_all_precommit_mutations() {
    assert_unborn_configuration_obstacle_rolls_back(support::unborn_repository());
}

fn assert_unborn_configuration_obstacle_rolls_back(fixture: support::TestRepository) {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let mut config = fixture.repository.config().unwrap();
    config.set_str("user.name", "Configured Author").unwrap();
    config
        .set_str("user.email", "configured@example.invalid")
        .unwrap();
    drop(config);
    std::fs::write(
        fixture.repository.path().join("info/exclude"),
        b".manyhands\r\nexisting\r\n",
    )
    .unwrap();
    std::fs::write(fixture.root.join(".manyhands"), "obstacle\n").unwrap();
    let before = repository_snapshot(&fixture.repository, &fixture.root);
    let config_before = support::tracked_configuration(&fixture.root);
    let exclude_before = support::exclude_bytes(&fixture.repository);
    let index_before = support::index_bytes(&fixture.repository);
    let local_config_before = std::fs::read(fixture.repository.commondir().join("config")).unwrap();

    let error = service
        .enable(enable_request(&fixture.root, "trunk"))
        .unwrap_err();

    assert_eq!(error.kind, RepositoryErrorKind::DirtyConfigurationPath);
    assert_eq!(error.operation, RepositoryOperation::Enable);
    assert_eq!(error.root, Some(fixture_root_key(&fixture.root)));
    assert_eq!(
        repository_snapshot(&fixture.repository, &fixture.root),
        before
    );
    assert_eq!(support::tracked_configuration(&fixture.root), config_before);
    assert_eq!(support::exclude_bytes(&fixture.repository), exclude_before);
    assert_eq!(support::index_bytes(&fixture.repository), index_before);
    assert_eq!(
        std::fs::read(fixture.repository.commondir().join("config")).unwrap(),
        local_config_before
    );
    assert_eq!(
        std::fs::read(fixture.root.join(".manyhands")).unwrap(),
        b"obstacle\n"
    );
    assert!(
        fixture
            .repository
            .find_branch("trunk", BranchType::Local)
            .is_err()
    );
    assert_eq!(registry_row_count(data.path()), 0);
}

#[test]
fn enable_unborn_obstacle_restores_supplied_local_identity() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::unborn_repository();
    std::fs::write(
        fixture.repository.path().join("info/exclude"),
        b".manyhands\n",
    )
    .unwrap();
    std::fs::write(fixture.root.join(".manyhands"), "obstacle\n").unwrap();
    let before = repository_snapshot(&fixture.repository, &fixture.root);
    let local_config_before = std::fs::read(fixture.repository.commondir().join("config")).unwrap();
    let index_before = support::index_bytes(&fixture.repository);

    let error = service
        .enable(EnableRepositoryRequest {
            root: fixture.root.clone(),
            primary_branch: "trunk".to_owned(),
            identity: Some(CommitIdentity {
                name: "Temporary Author".to_owned(),
                email: "temporary@example.invalid".to_owned(),
            }),
            operation_id: support::operation_id(),
        })
        .unwrap_err();

    assert_eq!(error.kind, RepositoryErrorKind::DirtyConfigurationPath);
    assert_eq!(
        repository_snapshot(&fixture.repository, &fixture.root),
        before
    );
    assert_eq!(support::index_bytes(&fixture.repository), index_before);
    assert_eq!(
        std::fs::read(fixture.repository.commondir().join("config")).unwrap(),
        local_config_before
    );
    assert_eq!(registry_row_count(data.path()), 0);
}

fn identity_request(root: &std::path::Path) -> EnableRepositoryRequest {
    EnableRepositoryRequest {
        identity: Some(CommitIdentity {
            name: "Supplied Author".to_owned(),
            email: "supplied@example.invalid".to_owned(),
        }),
        ..enable_request(root, "trunk")
    }
}

#[test]
fn enable_with_identity_answers_busy_for_held_git_config_lock_and_writes_nothing() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::unborn_repository();
    let config = fixture.repository.commondir().join("config");
    let lock = fixture.repository.commondir().join("config.lock");
    std::fs::write(&lock, b"another program\n").unwrap();
    let config_before = std::fs::read(&config).unwrap();

    let error = service.enable(identity_request(&fixture.root)).unwrap_err();

    assert_eq!(error.kind, RepositoryErrorKind::RepositoryBusy);
    assert_eq!(std::fs::read(&config).unwrap(), config_before);
    assert_eq!(std::fs::read(&lock).unwrap(), b"another program\n");
    assert!(!fixture.root.join(".manyhands").exists());
    assert_eq!(registry_row_count(data.path()), 0);
}

#[cfg(unix)]
#[test]
fn enable_with_identity_installs_it_in_one_rename_keeping_mode_and_other_keys() {
    use std::os::unix::fs::PermissionsExt;

    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::unborn_repository();
    let config = fixture.repository.commondir().join("config");
    let mut text = std::fs::read_to_string(&config).unwrap();
    text.push_str("[remote \"origin\"]\n\turl = https://user:secret@example.invalid/r.git\n");
    std::fs::write(&config, text).unwrap();
    std::fs::set_permissions(&config, std::fs::Permissions::from_mode(0o600)).unwrap();

    service.enable(identity_request(&fixture.root)).unwrap();

    let after = std::fs::read_to_string(&config).unwrap();
    assert!(after.contains("url = https://user:secret@example.invalid/r.git"));
    assert!(after.contains("Supplied Author") && after.contains("supplied@example.invalid"));
    assert_eq!(
        std::fs::metadata(&config).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert!(!fixture.repository.commondir().join("config.lock").exists());
}

#[test]
fn enable_with_identity_failing_before_commit_leaves_git_config_and_no_lock() {
    let data = tempfile::tempdir().unwrap();
    let service = failing_service(data.path(), FailurePoint::BeforeInitializationCommit);
    let fixture = support::unborn_repository();
    let config = fixture.repository.commondir().join("config");
    let before = std::fs::read(&config).unwrap();

    service.enable(identity_request(&fixture.root)).unwrap_err();

    assert_eq!(std::fs::read(&config).unwrap(), before);
    assert!(!fixture.repository.commondir().join("config.lock").exists());
}

#[test]
fn enable_retry_installs_identity_missed_after_the_commit_and_keeps_other_settings() {
    let data = tempfile::tempdir().unwrap();
    let service = failing_service(data.path(), FailurePoint::BeforeEnablementIdentityInstall);
    let fixture = support::unborn_repository();

    let operation_id = support::operation_id();
    let request = || EnableRepositoryRequest {
        operation_id,
        ..identity_request(&fixture.root)
    };
    let error = service.enable(request()).unwrap_err();
    assert_eq!(error.kind, RepositoryErrorKind::InjectedFailure);
    let git_dir = fixture.repository.commondir();
    assert!(!git_dir.join("config.lock").exists());
    // Another program's change between the failure and the retry.
    fixture
        .repository
        .remote("origin", "https://example.invalid/r.git")
        .unwrap();

    service.enable(request()).unwrap();

    let config = git2::Repository::open(&fixture.root)
        .unwrap()
        .config()
        .unwrap()
        .snapshot()
        .unwrap();
    assert_eq!(config.get_string("user.name").unwrap(), "Supplied Author");
    assert_eq!(
        config.get_string("user.email").unwrap(),
        "supplied@example.invalid"
    );
    assert_eq!(
        config.get_string("remote.origin.url").unwrap(),
        "https://example.invalid/r.git"
    );
    assert!(!git_dir.join("config.lock").exists());
}

/// A retry whose identity install is unproven finishes only an install that
/// is complete or untouched; any other identity state is refused with
/// `recovery_required`, and nothing of the configuration changes.
#[test]
fn retry_with_an_unproven_identity_install_never_overwrites_and_reports() {
    // (failure point, identity change made before the retry, expected to finish)
    type Edit = fn(&mut git2::Config);
    let cases: [(&str, FailurePoint, Edit, bool); 5] = [
        (
            "installed and unchanged",
            FailurePoint::AfterInitializationCommit,
            |_| {},
            true,
        ),
        (
            "never installed, none before",
            FailurePoint::BeforeEnablementIdentityInstall,
            |_| {},
            true,
        ),
        (
            "never installed, a different identity before",
            FailurePoint::BeforeEnablementIdentityInstall,
            |config| {
                config.set_str("user.name", "Other Author").unwrap();
                config
                    .set_str("user.email", "other@example.invalid")
                    .unwrap();
            },
            false,
        ),
        (
            "never installed, a partial identity before",
            FailurePoint::BeforeEnablementIdentityInstall,
            |config| config.set_str("user.name", "Other Author").unwrap(),
            false,
        ),
        (
            "installed, then both values changed",
            FailurePoint::AfterInitializationCommit,
            |config| {
                config.set_str("user.name", "Later Author").unwrap();
                config
                    .set_str("user.email", "later@example.invalid")
                    .unwrap();
            },
            false,
        ),
    ];
    for (name, point, edit, finishes) in cases {
        let data = tempfile::tempdir().unwrap();
        let service = failing_service(data.path(), point);
        let fixture = support::unborn_repository();
        let operation_id = support::operation_id();
        let request = || EnableRepositoryRequest {
            operation_id,
            ..identity_request(&fixture.root)
        };
        // The "before" cases hold their identity from before enablement began.
        if matches!(point, FailurePoint::BeforeEnablementIdentityInstall) {
            edit(&mut fixture.repository.config().unwrap());
        }
        let error = service.enable(request()).unwrap_err();
        assert_eq!(error.kind, RepositoryErrorKind::InjectedFailure, "{name}");
        if matches!(point, FailurePoint::AfterInitializationCommit) {
            edit(&mut fixture.repository.config().unwrap());
        }
        fixture
            .repository
            .remote("origin", "https://example.invalid/r.git")
            .unwrap();
        let git_dir = fixture.repository.commondir();
        let before = std::fs::read(git_dir.join("config")).unwrap();

        let retry = service.enable(request());

        let after = std::fs::read(git_dir.join("config")).unwrap();
        if finishes {
            retry.unwrap_or_else(|error| panic!("{name}: {error}"));
            let config = git2::Repository::open(&fixture.root)
                .unwrap()
                .config()
                .unwrap()
                .snapshot()
                .unwrap();
            assert_eq!(
                config.get_string("user.name").unwrap(),
                "Supplied Author",
                "{name}"
            );
            assert_eq!(
                config.get_string("user.email").unwrap(),
                "supplied@example.invalid",
                "{name}"
            );
            assert_eq!(
                config.get_string("remote.origin.url").unwrap(),
                "https://example.invalid/r.git",
                "{name}"
            );
        } else {
            let error = retry.unwrap_err();
            assert_eq!(error.kind, RepositoryErrorKind::RecoveryRequired, "{name}");
            assert!(error.to_string().contains("user."), "{name}: {error}");
            assert_eq!(after, before, "{name}: the configuration changed");
        }
        assert!(!git_dir.join("config.lock").exists(), "{name}");
    }
}

#[test]
fn retry_with_an_unproven_install_after_a_deleted_identity_key_reports() {
    let data = tempfile::tempdir().unwrap();
    let service = failing_service(data.path(), FailurePoint::AfterInitializationCommit);
    let fixture = support::unborn_repository();
    let operation_id = support::operation_id();
    let request = || EnableRepositoryRequest {
        operation_id,
        ..identity_request(&fixture.root)
    };
    service.enable(request()).unwrap_err();
    // Another program deletes one key, to fall back to a global identity.
    let config_path = fixture.repository.commondir().join("config");
    let mut local = git2::Config::open(&config_path).unwrap();
    assert!(local.get_string("user.email").is_ok());
    local.remove("user.email").unwrap();
    drop(local);
    let before = std::fs::read(&config_path).unwrap();

    let error = service.enable(request()).unwrap_err();

    assert_eq!(error.kind, RepositoryErrorKind::RecoveryRequired);
    assert!(error.to_string().contains("no user.email"), "{error}");
    assert_eq!(
        std::fs::read(fixture.repository.commondir().join("config")).unwrap(),
        before
    );
}

#[test]
fn registration_retry_after_the_identity_install_keeps_a_later_identity_change() {
    let data = tempfile::tempdir().unwrap();
    let service = failing_service(data.path(), FailurePoint::BeforeRegistryWrite);
    let fixture = support::unborn_repository();
    let operation_id = support::operation_id();
    let request = || EnableRepositoryRequest {
        operation_id,
        ..identity_request(&fixture.root)
    };

    let first = service.enable(request()).unwrap();
    assert!(matches!(
        first,
        EnableRepositoryOutcome::RegistrationPending { .. }
    ));
    // Another program changes the identity and adds a remote.
    let mut config = fixture.repository.config().unwrap();
    config.set_str("user.name", "Later Author").unwrap();
    drop(config);
    fixture
        .repository
        .remote("origin", "https://example.invalid/r.git")
        .unwrap();

    let retry = service.enable(request()).unwrap();

    assert_eq!(retry, EnableRepositoryOutcome::AlreadyEnabled);
    let config = git2::Repository::open(&fixture.root)
        .unwrap()
        .config()
        .unwrap()
        .snapshot()
        .unwrap();
    assert_eq!(config.get_string("user.name").unwrap(), "Later Author");
    assert_eq!(
        config.get_string("remote.origin.url").unwrap(),
        "https://example.invalid/r.git"
    );
    assert!(!fixture.repository.commondir().join("config.lock").exists());
}

#[test]
fn enable_unborn_commit_lock_removes_owned_configuration_directory() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::unborn_repository();
    let mut config = fixture.repository.config().unwrap();
    config.set_str("user.name", "Configured Author").unwrap();
    config
        .set_str("user.email", "configured@example.invalid")
        .unwrap();
    drop(config);
    let exclude_path = fixture.repository.path().join("info/exclude");
    std::fs::write(&exclude_path, b"before\r\n").unwrap();
    let lock = fixture.repository.path().join("refs/heads/trunk.lock");
    std::fs::create_dir_all(lock.parent().unwrap()).unwrap();
    std::fs::write(&lock, "lock\n").unwrap();
    let exclude_before = support::exclude_bytes(&fixture.repository);

    let error = service
        .enable(enable_request(&fixture.root, "trunk"))
        .unwrap_err();

    assert_eq!(error.kind, RepositoryErrorKind::Git);
    assert_eq!(support::tracked_configuration(&fixture.root), None);
    assert_eq!(support::exclude_bytes(&fixture.repository), exclude_before);
    assert!(!fixture.root.join(".manyhands").exists());
    assert!(
        fixture
            .repository
            .find_branch("trunk", BranchType::Local)
            .is_err()
    );
    assert!(lock.exists());
    assert_eq!(registry_row_count(data.path()), 0);
    std::fs::remove_file(lock).unwrap();
}

#[test]
fn enable_unborn_commit_lock_preserves_non_owned_empty_configuration_directory() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::unborn_repository();
    let mut config = fixture.repository.config().unwrap();
    config.set_str("user.name", "Configured Author").unwrap();
    config
        .set_str("user.email", "configured@example.invalid")
        .unwrap();
    drop(config);
    std::fs::create_dir(fixture.root.join(".manyhands")).unwrap();
    std::fs::write(
        fixture.repository.path().join("info/exclude"),
        b".manyhands/\n",
    )
    .unwrap();
    let lock = fixture.repository.path().join("refs/heads/trunk.lock");
    std::fs::create_dir_all(lock.parent().unwrap()).unwrap();
    std::fs::write(&lock, "lock\n").unwrap();

    let error = service
        .enable(enable_request(&fixture.root, "trunk"))
        .unwrap_err();

    assert_eq!(error.kind, RepositoryErrorKind::Git);
    assert_eq!(support::tracked_configuration(&fixture.root), None);
    assert!(fixture.root.join(".manyhands").is_dir());
    assert!(lock.exists());
    std::fs::remove_file(lock).unwrap();
}

#[test]
fn enable_linked_worktree_writes_shared_common_exclude() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::born_repository();
    let head = fixture.repository.head().unwrap().peel_to_commit().unwrap();
    fixture.repository.branch("trunk", &head, false).unwrap();
    drop(head);
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("linked");
    let reference = fixture
        .repository
        .find_reference("refs/heads/trunk")
        .unwrap();
    let mut options = git2::WorktreeAddOptions::new();
    options.reference(Some(&reference));
    let worktree = fixture
        .repository
        .worktree("linked", &path, Some(&options))
        .unwrap();
    let linked = Repository::open_from_worktree(&worktree).unwrap();
    let common_exclude = linked.commondir().join("info/exclude");
    let per_worktree_exclude = linked.path().join("info/exclude");

    let outcome = service.enable(enable_request(&path, "trunk")).unwrap();

    assert!(matches!(outcome, EnableRepositoryOutcome::Enabled { .. }));
    assert!(support::tracked_configuration(&path).is_some());
    assert_eq!(
        std::fs::read(&common_exclude)
            .unwrap()
            .split(|byte| *byte == b'\n')
            .filter(|line| line.strip_suffix(b"\r").unwrap_or(line) == b".manyhands/worktrees/")
            .count(),
        1
    );
    assert_ne!(per_worktree_exclude, common_exclude);
    assert_eq!(registry_row_count(data.path()), 1);
}

#[test]
fn enable_wrong_checked_out_branch_preserves_repository_and_registry() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::born_repository();
    let head = fixture.repository.head().unwrap().peel_to_commit().unwrap();
    fixture.repository.branch("trunk", &head, false).unwrap();
    drop(head);
    let before = repository_snapshot(&fixture.repository, &fixture.root);
    let index_before = support::index_bytes(&fixture.repository);
    let registry_before = registry_row(data.path(), &fixture.root);

    let error = service
        .enable(enable_request(&fixture.root, "trunk"))
        .unwrap_err();

    assert_eq!(error.operation, RepositoryOperation::Enable);
    assert_eq!(error.kind, RepositoryErrorKind::WrongCheckedOutBranch);
    assert_eq!(
        repository_snapshot(&fixture.repository, &fixture.root),
        before
    );
    assert_eq!(support::index_bytes(&fixture.repository), index_before);
    assert_eq!(registry_row(data.path(), &fixture.root), registry_before);
}

#[test]
fn enable_rejects_dirty_staged_untracked_deleted_and_conflicted_worktrees_without_mutation() {
    for state in ["dirty", "staged", "untracked", "deleted", "conflicted"] {
        let data = tempfile::tempdir().unwrap();
        let service = RepositoryService::open_at(data.path()).unwrap();
        let fixture = support::born_repository();
        match state {
            "dirty" => std::fs::write(fixture.root.join("fixture.txt"), "changed\n").unwrap(),
            "staged" => {
                std::fs::write(fixture.root.join("fixture.txt"), "staged\n").unwrap();
                let mut index = fixture.repository.index().unwrap();
                index.add_path(std::path::Path::new("fixture.txt")).unwrap();
                index.write().unwrap();
            }
            "untracked" => std::fs::write(fixture.root.join("untracked.txt"), "new\n").unwrap(),
            "deleted" => std::fs::remove_file(fixture.root.join("fixture.txt")).unwrap(),
            "conflicted" => support::conflict_primary_worktree(&fixture),
            _ => unreachable!(),
        }
        let before = repository_snapshot(&fixture.repository, &fixture.root);
        let config_before = support::tracked_configuration(&fixture.root);
        let exclude_before = support::exclude_bytes(&fixture.repository);

        let error = service
            .enable(enable_request(&fixture.root, "main"))
            .unwrap_err();

        assert_eq!(error.operation, RepositoryOperation::Enable, "{state}");
        assert_eq!(
            error.kind,
            if state == "conflicted" {
                RepositoryErrorKind::ConflictedWorktree
            } else {
                RepositoryErrorKind::DirtyWorktree
            },
            "{state}"
        );
        assert_eq!(
            repository_snapshot(&fixture.repository, &fixture.root),
            before,
            "{state}"
        );
        assert_eq!(
            support::tracked_configuration(&fixture.root),
            config_before,
            "{state}"
        );
        assert_eq!(
            support::exclude_bytes(&fixture.repository),
            exclude_before,
            "{state}"
        );
        assert_eq!(registry_row_count(data.path()), 0, "{state}");
    }
}

#[test]
fn enable_identity_required_precedes_exclude_configuration_and_commit_writes() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::repository_without_local_identity();
    let mut effective_config = Config::new().unwrap();
    let before = repository_snapshot(&fixture.repository, &fixture.root);

    let outcome = service
        .enable_with_identity_config_for_testing(
            enable_request(&fixture.root, "main"),
            &mut effective_config,
        )
        .unwrap();

    assert_eq!(outcome, EnableRepositoryOutcome::IdentityRequired);
    assert_eq!(
        repository_snapshot(&fixture.repository, &fixture.root),
        before
    );
    assert_eq!(support::tracked_configuration(&fixture.root), None);
    assert_eq!(registry_row_count(data.path()), 0);
}

#[test]
fn enable_caller_identity_is_local_and_authors_initialization_commit() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::repository_without_local_identity();
    let identity = CommitIdentity {
        name: "Confirmed Author".to_owned(),
        email: "confirmed@example.invalid".to_owned(),
    };

    let outcome = service
        .enable(EnableRepositoryRequest {
            root: fixture.root.clone(),
            primary_branch: "main".to_owned(),
            identity: Some(identity),
            operation_id: support::operation_id(),
        })
        .unwrap();

    let EnableRepositoryOutcome::Enabled { commit_oid } = outcome else {
        panic!("expected an initialization commit");
    };
    let config = fixture.repository.config().unwrap();
    assert_eq!(config.get_string("user.name").unwrap(), "Confirmed Author");
    assert_eq!(
        config.get_string("user.email").unwrap(),
        "confirmed@example.invalid"
    );
    let commit = fixture.repository.find_commit(commit_oid).unwrap();
    assert_eq!(commit.author().name(), Some("Confirmed Author"));
    assert_eq!(commit.author().email(), Some("confirmed@example.invalid"));
    assert_eq!(commit.committer().name(), commit.author().name());
    assert_eq!(commit.committer().email(), commit.author().email());
}

#[test]
fn enable_existing_valid_configuration_preserves_unknown_source_and_creates_no_commit() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::born_repository();
    let path = fixture.root.join(canonical::CONFIG_PATH);
    let source = "format_version = 1\nprimary_branch = \"main\"\nfuture_value = \"preserve\"\n";
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, source).unwrap();
    let signature =
        git2::Signature::now("Manyhands Test", "manyhands-test@example.invalid").unwrap();
    let mut index = fixture.repository.index().unwrap();
    index
        .add_path(std::path::Path::new(canonical::CONFIG_PATH))
        .unwrap();
    let tree = fixture
        .repository
        .find_tree(index.write_tree().unwrap())
        .unwrap();
    let parent = fixture.repository.head().unwrap().peel_to_commit().unwrap();
    fixture
        .repository
        .commit(
            Some("HEAD"),
            &signature,
            &signature,
            "Existing configuration",
            &tree,
            &[&parent],
        )
        .unwrap();
    index.write().unwrap();
    drop(tree);
    drop(parent);
    let head_before = support::head_commit(&fixture.repository);

    let outcome = service
        .enable(enable_request(&fixture.root, "main"))
        .unwrap();

    assert_eq!(outcome, EnableRepositoryOutcome::AlreadyEnabled);
    assert_eq!(
        support::tracked_configuration(&fixture.root),
        Some(source.as_bytes().to_vec())
    );
    assert_eq!(support::head_commit(&fixture.repository), head_before);
    assert_eq!(registry_row_count(data.path()), 1);
}

#[test]
fn enable_existing_configuration_deduplicates_crlf_exclusion_rules() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::born_repository();
    support::commit_tracked_configuration(
        &fixture,
        "format_version = 1\nprimary_branch = \"main\"\n",
    );
    std::fs::write(
        fixture.repository.path().join("info/exclude"),
        b"first\r\n.manyhands/worktrees/\r\nsecond\n.manyhands/worktrees/\n",
    )
    .unwrap();

    let outcome = service
        .enable(enable_request(&fixture.root, "main"))
        .unwrap();

    assert_eq!(outcome, EnableRepositoryOutcome::AlreadyEnabled);
    assert_eq!(
        support::exclude_bytes(&fixture.repository),
        Some(b"first\r\nsecond\n.manyhands/worktrees/\r\n".to_vec())
    );
}

#[test]
fn enable_existing_configuration_delimits_a_lone_unterminated_exclusion_rule() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::born_repository();
    support::commit_tracked_configuration(
        &fixture,
        "format_version = 1\nprimary_branch = \"main\"\n",
    );
    std::fs::write(
        fixture.repository.path().join("info/exclude"),
        b"first\r\n.manyhands/worktrees/",
    )
    .unwrap();

    let outcome = service
        .enable(enable_request(&fixture.root, "main"))
        .unwrap();

    assert_eq!(outcome, EnableRepositoryOutcome::AlreadyEnabled);
    assert_eq!(
        support::exclude_bytes(&fixture.repository),
        Some(b"first\r\n.manyhands/worktrees/\r\n".to_vec())
    );
}

#[test]
fn enable_invalid_configuration_with_supplied_identity_preserves_all_state() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::repository_without_local_identity();
    support::commit_tracked_configuration(
        &fixture,
        "format_version = 3\nprimary_branch = \"main\"\n",
    );
    let before = repository_snapshot(&fixture.repository, &fixture.root);
    let index_before = support::index_bytes(&fixture.repository);
    let registry_before = registry_row(data.path(), &fixture.root);

    let error = service
        .enable(EnableRepositoryRequest {
            root: fixture.root.clone(),
            primary_branch: "main".to_owned(),
            identity: Some(CommitIdentity {
                name: "Must Not Persist".to_owned(),
                email: "must-not-persist@example.invalid".to_owned(),
            }),
            operation_id: support::operation_id(),
        })
        .unwrap_err();

    assert_eq!(error.kind, RepositoryErrorKind::InvalidConfiguration);
    assert_eq!(
        repository_snapshot(&fixture.repository, &fixture.root),
        before
    );
    assert_eq!(support::index_bytes(&fixture.repository), index_before);
    assert_eq!(registry_row(data.path(), &fixture.root), registry_before);
}

#[test]
fn enable_existing_valid_configuration_needs_no_identity_and_writes_no_identity_config() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let fixture = support::repository_without_local_identity();
    support::commit_tracked_configuration(
        &fixture,
        "format_version = 1\nprimary_branch = \"main\"\n",
    );
    std::fs::write(
        fixture.repository.path().join("info/exclude"),
        b".manyhands/worktrees/\n.manyhands/worktrees/\n",
    )
    .unwrap();
    let head_before = support::head_commit(&fixture.repository);
    let configuration_before = support::tracked_configuration(&fixture.root);
    let local_config_before = std::fs::read(fixture.repository.commondir().join("config")).unwrap();
    let mut effective_config = Config::new().unwrap();

    let outcome = service
        .enable_with_identity_config_for_testing(
            enable_request(&fixture.root, "main"),
            &mut effective_config,
        )
        .unwrap();

    assert_eq!(outcome, EnableRepositoryOutcome::AlreadyEnabled);
    assert_eq!(support::head_commit(&fixture.repository), head_before);
    assert_eq!(
        std::fs::read(fixture.repository.commondir().join("config")).unwrap(),
        local_config_before
    );
    assert_eq!(
        support::exclude_bytes(&fixture.repository),
        Some(b".manyhands/worktrees/\n".to_vec())
    );
    assert_eq!(
        support::tracked_configuration(&fixture.root),
        configuration_before
    );
    assert_eq!(registry_row_count(data.path()), 1);
}

#[test]
fn recovery_before_configuration_write_restores_unborn_state_then_retries() {
    assert_recovery_before_configuration_write(support::unborn_repository());
}

fn assert_recovery_before_configuration_write(fixture: support::TestRepository) {
    let data = tempfile::tempdir().unwrap();
    let mut config = Config::open(&fixture.repository.path().join("config")).unwrap();
    config.set_str("user.name", "Recovery Author").unwrap();
    config
        .set_str("user.email", "recovery@example.invalid")
        .unwrap();
    std::fs::write(
        fixture.repository.path().join("info/exclude"),
        b"before\r\n",
    )
    .unwrap();
    let repository_before = repository_snapshot(&fixture.repository, &fixture.root);
    let index_before = support::index_bytes(&fixture.repository);
    let remotes_before = remote_names(&fixture.repository);
    let exclude_before = support::exclude_bytes(&fixture.repository);
    let service = failing_service(data.path(), FailurePoint::BeforeConfigurationWrite);
    let operation_id = support::operation_id();

    let error = service
        .enable(enable_request_with_operation_id(
            &fixture.root,
            "trunk",
            operation_id,
        ))
        .unwrap_err();

    assert_eq!(error.operation, RepositoryOperation::Enable);
    assert_eq!(error.kind, RepositoryErrorKind::InjectedFailure);
    assert_eq!(error.root, Some(fixture_root_key(&fixture.root)));
    assert_no_pending_lifecycle(&service, &fixture.root);
    assert_eq!(
        repository_snapshot(&fixture.repository, &fixture.root),
        repository_before
    );
    assert_eq!(support::tracked_configuration(&fixture.root), None);
    assert_eq!(support::exclude_bytes(&fixture.repository), exclude_before);
    assert_eq!(support::index_bytes(&fixture.repository), index_before);
    assert_eq!(remote_names(&fixture.repository), remotes_before);
    assert!(fixture.repository.is_empty().unwrap());
    assert!(
        fixture
            .repository
            .find_branch("trunk", BranchType::Local)
            .is_err()
    );
    assert_eq!(registry_row_count(data.path()), 0);

    assert!(matches!(
        service
            .enable(enable_request_with_operation_id(
                &fixture.root,
                "trunk",
                operation_id
            ))
            .unwrap(),
        EnableRepositoryOutcome::Enabled { .. }
    ));
    assert_eq!(commit_count(&fixture.repository), 1);
    assert_eq!(
        head_configuration(&fixture.repository),
        support::tracked_configuration(&fixture.root).unwrap()
    );
    assert_eq!(
        support::exclude_bytes(&fixture.repository),
        Some(b"before\r\n.manyhands/worktrees/\r\n".to_vec())
    );
    enablement_index::assert_configuration_current(&fixture.root);
    assert_eq!(remote_names(&fixture.repository), remotes_before);
    assert_eq!(registry_row_count(data.path()), 1);
    assert_registry_matches_head(data.path(), &fixture);
    assert!(
        service
            .recovery_inspection(&fixture.root)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn recovery_before_initialization_commit_restores_unborn_state_then_retries() {
    assert_recovery_before_initialization_commit(support::unborn_repository());
}

fn assert_recovery_before_initialization_commit(fixture: support::TestRepository) {
    let data = tempfile::tempdir().unwrap();
    let mut config = Config::open(&fixture.repository.path().join("config")).unwrap();
    config.set_str("user.name", "Recovery Author").unwrap();
    config
        .set_str("user.email", "recovery@example.invalid")
        .unwrap();
    std::fs::write(
        fixture.repository.path().join("info/exclude"),
        b"before\r\n",
    )
    .unwrap();
    let repository_before = repository_snapshot(&fixture.repository, &fixture.root);
    let index_before = support::index_bytes(&fixture.repository);
    let remotes_before = remote_names(&fixture.repository);
    let exclude_before = support::exclude_bytes(&fixture.repository);
    let service = failing_service(data.path(), FailurePoint::BeforeInitializationCommit);
    let operation_id = support::operation_id();

    let error = service
        .enable(enable_request_with_operation_id(
            &fixture.root,
            "trunk",
            operation_id,
        ))
        .unwrap_err();

    assert_eq!(error.operation, RepositoryOperation::Enable);
    assert_eq!(error.kind, RepositoryErrorKind::InjectedFailure);
    assert_eq!(error.root, Some(fixture_root_key(&fixture.root)));
    assert_no_pending_lifecycle(&service, &fixture.root);
    assert_eq!(
        repository_snapshot(&fixture.repository, &fixture.root),
        repository_before
    );
    assert_eq!(support::tracked_configuration(&fixture.root), None);
    assert_eq!(support::exclude_bytes(&fixture.repository), exclude_before);
    assert_eq!(support::index_bytes(&fixture.repository), index_before);
    assert_eq!(remote_names(&fixture.repository), remotes_before);
    assert!(fixture.repository.is_empty().unwrap());
    assert!(
        fixture
            .repository
            .find_branch("trunk", BranchType::Local)
            .is_err()
    );
    assert_eq!(registry_row_count(data.path()), 0);

    assert!(matches!(
        service
            .enable(enable_request_with_operation_id(
                &fixture.root,
                "trunk",
                operation_id
            ))
            .unwrap(),
        EnableRepositoryOutcome::Enabled { .. }
    ));
    assert_eq!(commit_count(&fixture.repository), 1);
    assert_eq!(
        head_configuration(&fixture.repository),
        support::tracked_configuration(&fixture.root).unwrap()
    );
    assert_eq!(
        support::exclude_bytes(&fixture.repository),
        Some(b"before\r\n.manyhands/worktrees/\r\n".to_vec())
    );
    enablement_index::assert_configuration_current(&fixture.root);
    assert_eq!(remote_names(&fixture.repository), remotes_before);
    assert_eq!(registry_row_count(data.path()), 1);
    assert_registry_matches_head(data.path(), &fixture);
    assert!(
        service
            .recovery_inspection(&fixture.root)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn recovery_before_repository_initialization_removes_only_owned_target_then_retries() {
    let data = tempfile::tempdir().unwrap();
    let parent = tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let created = parent.path().join("created");
    let existing = parent.path().join("existing");
    std::fs::create_dir(&existing).unwrap();

    // Observe this backend's installed template before the app runs. Git
    // distributions ship different comments; all of their bytes must survive.
    let mut options = git2::RepositoryInitOptions::new();
    options.initial_head("main");
    let probe = Repository::init_opts(parent.path().join("template-probe"), &options).unwrap();
    let template = support::exclude_bytes(&probe).unwrap_or_default();
    drop(probe);
    let delimiter: &[u8] = match template.iter().position(|byte| *byte == b'\n') {
        Some(offset) if offset > 0 && template[offset - 1] == b'\r' => b"\r\n",
        _ => b"\n",
    };
    let mut owned_line = b".manyhands/worktrees/".to_vec();
    owned_line.extend_from_slice(delimiter);
    let mut expected_exclude = template;
    if !expected_exclude.is_empty() && !expected_exclude.ends_with(b"\n") {
        expected_exclude.extend_from_slice(delimiter);
    }
    expected_exclude.extend_from_slice(&owned_line);

    for root in [&created, &existing] {
        let service = failing_service(data.path(), FailurePoint::BeforeRepositoryInitialization);
        let registrations_before = registry_row_count(data.path());
        let operation_id = support::operation_id();
        let error = service
            .create_and_enable(create_request_with_operation_id(root, "main", operation_id))
            .unwrap_err();

        assert_eq!(error.kind, RepositoryErrorKind::InjectedFailure);
        assert_eq!(registry_row_count(data.path()), registrations_before);
        if root == &created {
            assert!(!root.exists());
        } else {
            assert!(root.is_dir());
            assert!(std::fs::read_dir(root).unwrap().next().is_none());
        }
        assert!(matches!(
            service
                .create_and_enable(create_request_with_operation_id(root, "main", operation_id))
                .unwrap(),
            EnableRepositoryOutcome::Enabled { .. }
        ));
        let repository = Repository::open(root).unwrap();
        assert!(!repository.is_bare());
        assert_eq!(repository.head().unwrap().shorthand(), Some("main"));
        assert!(repository.find_branch("main", BranchType::Local).is_ok());
        assert_eq!(commit_count(&repository), 1);
        let config_bytes = support::tracked_configuration(root).unwrap();
        let config =
            canonical::parse_repository_config(std::str::from_utf8(&config_bytes).unwrap())
                .unwrap();
        assert_eq!(config.primary_branch, "main");
        assert_eq!(config.publication_remote, None);
        assert!(config.unknown.is_empty());
        assert_eq!(
            config_bytes,
            canonical::serialize_repository_config(&config)
                .unwrap()
                .into_bytes()
        );
        let exclude = support::exclude_bytes(&repository).unwrap();
        assert!(exclude.ends_with(&owned_line));
        assert_eq!(
            exclude
                .windows(b".manyhands/worktrees/".len())
                .filter(|entry| *entry == b".manyhands/worktrees/")
                .count(),
            1
        );
        assert_eq!(exclude, expected_exclude);
        let registry = registry_row(data.path(), root).unwrap();
        assert_eq!(registry.0, "accessible");
        assert_eq!(registry.2, 0);
        assert!(!registry.1.is_empty());
        assert_eq!(registry.1, head_configuration_oid(&repository).to_string());
        assert_eq!(registry_row_count(data.path()), registrations_before + 1);
    }
    assert_eq!(registry_row_count(data.path()), 2);
}

#[test]
fn recovery_before_publication_configuration_commit_restores_config_and_live_index() {
    assert_recovery_before_publication_configuration_commit(support::born_repository());
}

fn assert_recovery_before_publication_configuration_commit(fixture: support::TestRepository) {
    let data = tempfile::tempdir().unwrap();
    let setup = RepositoryService::open_at(data.path()).unwrap();
    setup.enable(enable_request(&fixture.root, "main")).unwrap();
    setup
        .add_remote(add_remote_request(
            &fixture.root,
            "origin",
            "git@example.invalid:project.git",
        ))
        .unwrap();
    std::fs::write(fixture.root.join("fixture.txt"), "staged but unrelated\n").unwrap();
    let mut index = fixture.repository.index().unwrap();
    index.read(true).unwrap();
    index.add_path(std::path::Path::new("fixture.txt")).unwrap();
    index.write().unwrap();
    let config_before = support::tracked_configuration(&fixture.root);
    let index_before = support::index_bytes(&fixture.repository);
    let commits_before = commit_count(&fixture.repository);
    let remotes_before = remote_names(&fixture.repository);
    let registry_before = registry_row(data.path(), &fixture.root);
    assert!(
        registry_before.is_some(),
        "enabled fixture has a canonical registration"
    );
    let repository_before = repository_snapshot(&fixture.repository, &fixture.root);
    let service = failing_service(
        data.path(),
        FailurePoint::BeforePublicationConfigurationCommit,
    );
    let operation_id = support::operation_id();

    let error = service
        .set_publication_remote(publication_request_with_operation_id(
            &fixture.root,
            Some("origin"),
            operation_id,
        ))
        .unwrap_err();

    assert_eq!(error.operation, RepositoryOperation::SetPublicationRemote);
    assert_eq!(error.kind, RepositoryErrorKind::InjectedFailure);
    assert_eq!(error.root, Some(fixture_root_key(&fixture.root)));
    assert_no_pending_lifecycle(&service, &fixture.root);
    assert_eq!(support::tracked_configuration(&fixture.root), config_before);
    assert_eq!(support::index_bytes(&fixture.repository), index_before);
    assert_eq!(commit_count(&fixture.repository), commits_before);
    assert_eq!(remote_names(&fixture.repository), remotes_before);
    assert_eq!(registry_row(data.path(), &fixture.root), registry_before);
    assert_eq!(
        repository_snapshot(&fixture.repository, &fixture.root),
        repository_before
    );
    assert_eq!(
        canonical::parse_repository_config(
            std::str::from_utf8(&support::tracked_configuration(&fixture.root).unwrap()).unwrap()
        )
        .unwrap()
        .publication_remote,
        None
    );

    let PublicationRemoteOutcome::Changed { commit_oid } = service
        .set_publication_remote(publication_request_with_operation_id(
            &fixture.root,
            Some("origin"),
            operation_id,
        ))
        .unwrap()
    else {
        panic!("expected the unfinished publication commit");
    };
    assert_eq!(commit_count(&fixture.repository), commits_before + 1);
    enablement_index::assert_configuration_current(&fixture.root);
    assert_eq!(remote_names(&fixture.repository), remotes_before);
    assert_eq!(support::head_commit(&fixture.repository), Some(commit_oid));
    assert_eq!(
        head_configuration(&fixture.repository),
        support::tracked_configuration(&fixture.root).unwrap()
    );
    let worktree_config = canonical::parse_repository_config(
        std::str::from_utf8(&support::tracked_configuration(&fixture.root).unwrap()).unwrap(),
    )
    .unwrap();
    let head_config = canonical::parse_repository_config(
        std::str::from_utf8(&head_configuration(&fixture.repository)).unwrap(),
    )
    .unwrap();
    assert_eq!(
        worktree_config.publication_remote.as_deref(),
        Some("origin")
    );
    assert_eq!(head_config.publication_remote.as_deref(), Some("origin"));
    let registry = registry_row(data.path(), &fixture.root).unwrap();
    assert_eq!(registry_row_count(data.path()), 1);
    assert_eq!(
        registry.1,
        head_configuration_oid(&fixture.repository).to_string()
    );
    assert_eq!(registry.2, 0);
    assert!(
        service
            .recovery_inspection(&fixture.root)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn recovery_before_registry_write_preserves_authoritative_commit_then_retries_registration() {
    assert_recovery_before_registry_write(support::born_repository(), support::born_repository());
}

fn assert_recovery_before_registry_write(
    fixture: support::TestRepository,
    publication_fixture: support::TestRepository,
) {
    let data = tempfile::tempdir().unwrap();
    let service = failing_service(data.path(), FailurePoint::BeforeRegistryWrite);
    let operation_id = support::operation_id();

    let outcome = service
        .enable(enable_request_with_operation_id(
            &fixture.root,
            "main",
            operation_id,
        ))
        .unwrap();

    let EnableRepositoryOutcome::RegistrationPending { commit_oid } = outcome else {
        panic!("expected registration pending after the authoritative commit");
    };
    assert_eq!(support::head_commit(&fixture.repository), Some(commit_oid));
    assert!(support::tracked_configuration(&fixture.root).is_some());
    assert_eq!(commit_count(&fixture.repository), 2);
    assert_eq!(registry_row_count(data.path()), 0);
    assert_pending_lifecycle(
        &service,
        &fixture.root,
        operation_id,
        RepositoryOperation::Enable,
        Some("initialization_committed"),
    );
    let pending_repository = repository_snapshot(&fixture.repository, &fixture.root);
    let pending_index = support::index_bytes(&fixture.repository);

    assert_eq!(
        service
            .enable(enable_request_with_operation_id(
                &fixture.root,
                "main",
                operation_id
            ))
            .unwrap(),
        EnableRepositoryOutcome::AlreadyEnabled
    );
    assert_eq!(support::head_commit(&fixture.repository), Some(commit_oid));
    assert_eq!(commit_count(&fixture.repository), 2);
    assert_eq!(registry_row_count(data.path()), 1);
    assert_eq!(
        repository_snapshot(&fixture.repository, &fixture.root),
        pending_repository
    );
    assert_eq!(support::index_bytes(&fixture.repository), pending_index);
    assert!(
        service
            .recovery_inspection(&fixture.root)
            .unwrap()
            .is_empty()
    );

    let publication_data = tempfile::tempdir().unwrap();
    let setup = RepositoryService::open_at(publication_data.path()).unwrap();
    setup
        .enable(enable_request(&publication_fixture.root, "main"))
        .unwrap();
    setup
        .add_remote(add_remote_request(
            &publication_fixture.root,
            "origin",
            "git@example.invalid:project.git",
        ))
        .unwrap();
    let publication_service =
        failing_service(publication_data.path(), FailurePoint::BeforeRegistryWrite);
    let publication_operation_id = support::operation_id();

    let outcome = publication_service
        .set_publication_remote(publication_request_with_operation_id(
            &publication_fixture.root,
            Some("origin"),
            publication_operation_id,
        ))
        .unwrap();

    let PublicationRemoteOutcome::RegistrationPending { commit_oid } = outcome else {
        panic!("expected registration pending after the publication commit");
    };
    assert_eq!(
        support::head_commit(&publication_fixture.repository),
        Some(commit_oid)
    );
    assert_eq!(commit_count(&publication_fixture.repository), 3);
    assert_eq!(registry_row_count(publication_data.path()), 1);
    let pending_config = support::tracked_configuration(&publication_fixture.root).unwrap();
    let pending_index = support::index_bytes(&publication_fixture.repository);
    let pending_remotes = remote_names(&publication_fixture.repository);
    let pending_registry =
        registry_row(publication_data.path(), &publication_fixture.root).unwrap();
    let pending_repository =
        repository_snapshot(&publication_fixture.repository, &publication_fixture.root);
    assert_pending_lifecycle(
        &publication_service,
        &publication_fixture.root,
        publication_operation_id,
        RepositoryOperation::SetPublicationRemote,
        Some("publication_committed"),
    );
    assert_eq!(
        head_configuration(&publication_fixture.repository),
        pending_config
    );
    assert_eq!(
        canonical::parse_repository_config(std::str::from_utf8(&pending_config).unwrap())
            .unwrap()
            .publication_remote,
        Some("origin".to_owned())
    );
    assert_eq!(
        publication_service
            .set_publication_remote(publication_request_with_operation_id(
                &publication_fixture.root,
                Some("origin"),
                publication_operation_id,
            ))
            .unwrap(),
        PublicationRemoteOutcome::Changed { commit_oid }
    );
    assert_eq!(
        support::head_commit(&publication_fixture.repository),
        Some(commit_oid)
    );
    assert_eq!(commit_count(&publication_fixture.repository), 3);
    assert_eq!(
        support::tracked_configuration(&publication_fixture.root),
        Some(pending_config)
    );
    assert_eq!(
        head_configuration_oid(&publication_fixture.repository).to_string(),
        registry_row(publication_data.path(), &publication_fixture.root)
            .unwrap()
            .1
    );
    assert_ne!(
        pending_registry.1,
        head_configuration_oid(&publication_fixture.repository).to_string()
    );
    assert_eq!(
        support::index_bytes(&publication_fixture.repository),
        pending_index
    );
    assert_eq!(
        remote_names(&publication_fixture.repository),
        pending_remotes
    );
    assert_eq!(registry_row_count(publication_data.path()), 1);
    assert_eq!(
        repository_snapshot(&publication_fixture.repository, &publication_fixture.root),
        pending_repository
    );
    assert!(
        publication_service
            .recovery_inspection(&publication_fixture.root)
            .unwrap()
            .is_empty()
    );
}

#[cfg(unix)]
#[test]
fn enablement_rollback_and_recovery_with_symlink_parent_use_canonical_roots() {
    fn alias(mut fixture: support::TestRepository) -> (tempfile::TempDir, support::TestRepository) {
        let directory = tempfile::tempdir().unwrap();
        let parent = directory.path().join("parent-alias");
        std::os::unix::fs::symlink(
            fixture.root.parent().unwrap().canonicalize().unwrap(),
            &parent,
        )
        .unwrap();
        fixture.root = parent.join(fixture.root.file_name().unwrap());
        assert_ne!(fixture.root, fixture.root.canonicalize().unwrap());
        (directory, fixture)
    }

    let (_alias, fixture) = alias(support::unborn_repository());
    assert_unborn_configuration_obstacle_rolls_back(fixture);
    let (_alias, fixture) = alias(support::unborn_repository());
    assert_recovery_before_configuration_write(fixture);
    let (_alias, fixture) = alias(support::unborn_repository());
    assert_recovery_before_initialization_commit(fixture);
    let (_alias, fixture) = alias(support::born_repository());
    assert_recovery_before_publication_configuration_commit(fixture);
    let (_alias, fixture) = alias(support::born_repository());
    let (_publication_alias, publication_fixture) = alias(support::born_repository());
    assert_recovery_before_registry_write(fixture, publication_fixture);

    let parent = tempfile::tempdir().unwrap();
    let alias_parent = parent.path().join("parent-alias");
    let real_parent = parent.path().join("real-parent");
    std::fs::create_dir(&real_parent).unwrap();
    std::os::unix::fs::symlink(&real_parent, &alias_parent).unwrap();
    for existed in [false, true] {
        let data = tempfile::tempdir().unwrap();
        let root = alias_parent.join(if existed { "existing" } else { "created" });
        if existed {
            std::fs::create_dir(&root).unwrap();
        }
        let key = real_parent
            .canonicalize()
            .unwrap()
            .join(root.file_name().unwrap());
        assert_eq!(fixture_root_key(&root), key);
        let service = failing_service(data.path(), FailurePoint::BeforeRepositoryInitialization);
        let operation_id = support::operation_id();
        let error = service
            .create_and_enable(create_request_with_operation_id(
                &root,
                "main",
                operation_id,
            ))
            .unwrap_err();
        assert_eq!(error.kind, RepositoryErrorKind::InjectedFailure);
        assert_eq!(root.exists(), existed);
        if existed {
            assert!(std::fs::read_dir(&root).unwrap().next().is_none());
        }
        assert_eq!(registry_row_count(data.path()), 0);
        assert_eq!(registry_row(data.path(), &root), None);
        let record: (String, String, Option<String>) = Connection::open(data.path().join(REGISTRY_FILE)).unwrap()
            .query_row("SELECT root_path, state, completed_step FROM operation_records WHERE operation_ulid = ?1",
                [operation_id.to_string()], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?))).unwrap();
        assert_eq!(
            record,
            (key.to_str().unwrap().to_owned(), "created".to_owned(), None)
        );
        assert!(matches!(
            service
                .create_and_enable(create_request_with_operation_id(
                    &root,
                    "main",
                    operation_id
                ))
                .unwrap(),
            EnableRepositoryOutcome::Enabled { .. }
        ));
        let repository = Repository::open(&root).unwrap();
        assert_eq!(commit_count(&repository), 1);
        assert_eq!(repository.head().unwrap().shorthand(), Some("main"));
        assert_eq!(
            registry_row(data.path(), &root).unwrap().1,
            head_configuration_oid(&repository).to_string()
        );
        assert!(service.recovery_inspection(&root).unwrap().is_empty());
    }
}

// ---------------------------------------------------------------------
// Pull-request mode (Wave 06 Cycle 02, design Part E)
// ---------------------------------------------------------------------

/// An SSH-shaped address that is never contacted.
const NEVER_CONTACTED: &str = "ssh://git@example.invalid/team/repo.git";

fn pull_request_input(
    plain: &support::confirmation::Plain,
) -> manyhands::repository::RepoEnableInput {
    manyhands::repository::RepoEnableInput {
        publication_remote: Some("origin".to_owned()),
        integration: Some(canonical::Integration::PullRequest),
        forge: None,
        ..plain.input()
    }
}

/// A pull-request enable with no selected key records its setup, registers
/// the repository with no configuration, and stops, owed: the same request
/// goes on from its record, and nothing is made twice.
#[test]
fn a_pull_request_enable_without_a_key_leaves_a_recorded_setup() {
    use manyhands::{
        repository::{Mutation, RequestState, TicketCreateInput, keys::SessionCredentials},
        results::{Outcome, ResultCode},
    };
    use support::{
        confirmation::{Desk, Plain},
        mutation::{NoPassphrase, REQUEST_1, REQUEST_2, World, execute_with},
    };

    let desk = Desk::new();
    let plain = Plain::new();
    plain
        .fixture
        .repository
        .remote("origin", NEVER_CONTACTED)
        .unwrap();
    let enable = || Mutation::RepoEnable(pull_request_input(&plain));
    let head = plain.head();
    let before = support::repository_and_worktree_snapshot_at(&plain.root);

    // The prepare previews the setup's effects, and contacts nothing.
    let prepared = desk.service.prepare(&enable());
    assert_eq!(prepared.code, ResultCode::Ok, "{}", prepared.message);
    let value = serde_json::to_value(&prepared).unwrap();
    support::schema::check_published("setup_preview.schema.json", &value["data"]).unwrap();
    let effects: Vec<&str> = value["data"]["effects"]
        .as_array()
        .unwrap()
        .iter()
        .map(|effect| effect["effect"].as_str().unwrap())
        .collect();
    assert_eq!(
        effects,
        [
            "worktree_exclusion_written",
            "repository_registered",
            "setup_recorded",
            "setup_branch_committed",
            "setup_branch_published",
        ]
    );
    assert_eq!(value["data"]["details"]["integration"], "pull_request");
    assert_eq!(value["data"]["details"]["primary_branch"], "main");
    assert!(!manyhands::runtime::git_transport_initialized());
    let confirmation = value["data"]["confirmation_id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(
        support::repository_and_worktree_snapshot_at(&plain.root),
        before
    );
    let root = plain.root.to_str().unwrap().to_owned();
    support::mutation_golden::assert_contract_at(
        "repo_enable_setup_preview",
        &root,
        Some("setup_preview.schema.json"),
        &[(confirmation.as_str(), "<confirmation>")],
        &prepared,
    );

    // The confirm: publishing stops, with the request accepted and the setup
    // recorded. This target's process has not initialized the Git transport
    // (that is one call before any thread, which a test harness cannot make),
    // so the transport's first answer is its own `internal_error`; the stop
    // for want of a selected key is the CLI's test, which runs a process that
    // has (`tests/cli/repository.rs`).
    let stopped = desk.execute(REQUEST_1, &confirmation, enable());
    assert_eq!(
        stopped.code,
        ResultCode::InternalError,
        "{}",
        stopped.message
    );
    assert_eq!(stopped.outcome, Outcome::Partial);
    assert_eq!(
        desk.record(REQUEST_1).unwrap().state,
        RequestState::Accepted
    );
    let data = serde_json::to_value(&stopped.data).unwrap();
    assert_eq!(data["type"], "setup");
    assert_eq!(data["state"], "recorded");
    assert_eq!(data["kind"], "enable");
    assert_eq!(data["remote"], "origin");
    assert_eq!(data["integration"], "pull_request");
    assert_eq!(data["request_id"], REQUEST_1);
    support::schema::check_published("setup_mutation.schema.json", &data).unwrap();
    let setup_id = data["id"].as_str().unwrap().to_owned();
    assert_eq!(data["branch"], format!("manyhands/setup/{setup_id}"));

    // `repo inspect` and `repo list` show the setup, recorded.
    let inspected = desk.service.inspect_repository(&plain.root).unwrap();
    let setup = inspected.setup.expect("a setup is shown");
    assert_eq!(
        (
            setup.id.as_str(),
            setup.state.as_str(),
            setup.request_id.as_str()
        ),
        (setup_id.as_str(), "recorded", REQUEST_1)
    );
    let listed = desk.service.list_repositories().unwrap();
    assert_eq!(listed.items.len(), 1);
    assert_eq!(
        listed.items[0]
            .setup
            .as_ref()
            .map(|setup| setup.state.as_str()),
        Some("recorded")
    );

    // `ticket create` waits for the setup; `host observe` reads the setup's
    // remote and stops where publishing did.
    let created = execute_with(
        &desk.service,
        REQUEST_2,
        Mutation::TicketCreate(TicketCreateInput {
            root: plain.root.clone(),
            id: support::items::item_id("01ARZ3NDEKTSV4RRFFQ69G5FE1"),
            draft: World::draft("A ticket", "Body.\n"),
            deps: Vec::new(),
            parent: None,
            initials: None,
            metadata: Default::default(),
            fields: Default::default(),
        }),
    );
    assert_eq!(created.code, ResultCode::SetupPending);
    support::mutation_golden::assert_contract_at(
        "ticket_create_setup_pending",
        &root,
        None,
        &[],
        &created,
    );
    // `repo sync` and `context sync-local` wait for a first-time setup too:
    // the gate answers before either reads anything.
    let synced = execute_with(
        &desk.service,
        "01ARZ3NDEKTSV4RRFFQ69G5FX4",
        Mutation::RepoSync(manyhands::repository::RepoSyncInput {
            root: plain.root.clone(),
        }),
    );
    assert_eq!(synced.code, ResultCode::SetupPending, "{}", synced.message);
    support::mutation_golden::assert_contract_at(
        "repo_sync_setup_pending",
        &root,
        None,
        &[],
        &synced,
    );
    let local = execute_with(
        &desk.service,
        "01ARZ3NDEKTSV4RRFFQ69G5FX5",
        Mutation::LocalContextSync(manyhands::repository::LocalContextSyncInput {
            root: plain.root.clone(),
            kind: manyhands::repository::AuthoringKind::Ticket,
            id: support::items::item_id("01ARZ3NDEKTSV4RRFFQ69G5FE1"),
            observation: String::new(),
        }),
    );
    assert_eq!(local.code, ResultCode::SetupPending, "{}", local.message);
    support::mutation_golden::assert_contract_at(
        "local_sync_setup_pending",
        &root,
        None,
        &[],
        &local,
    );
    // `poll once` takes the setup poll for a first-time setup, and a recorded
    // setup is not on the remote yet: it answers `not_published` without a
    // connection, and the request is finished.
    let polled = execute_with(
        &desk.service,
        "01ARZ3NDEKTSV4RRFFQ69G5FX3",
        Mutation::PollOnce(manyhands::repository::PollOnceInput {
            root: plain.root.clone(),
        }),
    );
    assert_eq!(polled.code, ResultCode::Ok, "{}", polled.message);
    let polled_data = serde_json::to_value(&polled.data).unwrap();
    assert_eq!(polled_data["type"], "setup_poll");
    assert_eq!(polled_data["setup_id"], setup_id);
    assert_eq!(polled_data["outcome"], "not_published");
    assert_eq!(polled_data["integration"], serde_json::Value::Null);
    assert_eq!(polled_data["differs"], false);
    support::schema::check_published("setup_poll.schema.json", &polled_data).unwrap();
    assert_eq!(
        desk.record("01ARZ3NDEKTSV4RRFFQ69G5FX3").unwrap().state,
        RequestState::Finished
    );
    support::mutation_golden::assert_contract_at(
        "poll_once_setup_not_published",
        &root,
        Some("setup_poll.schema.json"),
        &[
            (setup_id.as_str(), "<setup>"),
            (
                &format!("manyhands/setup/{setup_id}"),
                "manyhands/setup/<setup>",
            ),
        ],
        &polled,
    );
    let observed = desk.service.observe_host(
        &plain.root,
        None,
        &mut SessionCredentials::new(NoPassphrase),
    );
    assert_eq!(observed.code, ResultCode::InternalError);

    // The local primary, HEAD and the working tree are as they were.
    assert_eq!(plain.head(), head);
    assert_eq!(plain.configuration(), None);
    // No key was found before anything was fetched, so no setup branch is
    // made: the branch is publishing's, and the enable makes none itself.
    assert!(
        plain
            .fixture
            .repository
            .find_reference(&format!("refs/heads/manyhands/setup/{setup_id}"))
            .is_err()
    );
    assert_eq!(
        support::repository_and_worktree_snapshot_at(&plain.root)
            .root
            .files,
        before.root.files
    );

    // The same request again: the same answer, and nothing is registered or
    // recorded twice.
    let again = desk.execute(REQUEST_1, &confirmation, enable());
    assert_eq!(again.code, ResultCode::InternalError, "{}", again.message);
    assert_eq!(
        desk.record(REQUEST_1).unwrap().state,
        RequestState::Accepted
    );
    assert_eq!(serde_json::to_value(&again.data).unwrap(), data);
    assert_eq!(desk.count("SELECT COUNT(*) FROM repositories"), 1);
    assert_eq!(desk.count("SELECT COUNT(*) FROM repository_setups"), 1);
    assert_eq!(
        desk.count("SELECT COUNT(*) FROM operation_records WHERE action = 'enable'"),
        1
    );
    assert_eq!(desk.accepted_confirmations(), 1);
}

/// A clone, which holds a valid configuration, is enabled as it is
/// configured: a remote, a mode or a forge that is supplied and is not the
/// configuration's is `invalid_input`, and nothing is written (R-10).
#[test]
fn enabling_a_clone_with_other_settings_is_invalid_input() {
    use manyhands::{
        canonical::{ForgeKind, ForgeSetting, Integration},
        repository::{Mutation, RepoEnableInput},
        results::ResultCode,
    };
    use support::confirmation::{Desk, Plain};

    let gitlab = || ForgeSetting {
        kind: Some(ForgeKind::Gitlab),
        web_url: Some("https://git.example.invalid".to_owned()),
        pull_request_url: None,
    };
    let configured = |source: &str| {
        let plain = Plain::new();
        plain
            .fixture
            .repository
            .remote("origin", NEVER_CONTACTED)
            .unwrap();
        plain
            .fixture
            .repository
            .remote("upstream", "ssh://git@example.invalid/other/repo.git")
            .unwrap();
        std::fs::create_dir_all(plain.root.join(".manyhands")).unwrap();
        std::fs::write(plain.root.join(canonical::CONFIG_PATH), source).unwrap();
        let signature =
            git2::Signature::now("Manyhands Test", "manyhands-test@example.invalid").unwrap();
        let mut index = plain.fixture.repository.index().unwrap();
        index
            .add_path(std::path::Path::new(canonical::CONFIG_PATH))
            .unwrap();
        index.write().unwrap();
        let tree = plain
            .fixture
            .repository
            .find_tree(index.write_tree().unwrap())
            .unwrap();
        let parent = plain
            .fixture
            .repository
            .head()
            .unwrap()
            .peel_to_commit()
            .unwrap();
        plain
            .fixture
            .repository
            .commit(
                Some("HEAD"),
                &signature,
                &signature,
                "Existing configuration",
                &tree,
                &[&parent],
            )
            .unwrap();
        drop((tree, parent));
        plain
    };
    let direct = "format_version = 1\nprimary_branch = \"main\"\npublication_remote = \"origin\"\n";
    let pull_request = "format_version = 2\nprimary_branch = \"main\"\npublication_remote = \"origin\"\nintegration = \"pull_request\"\n\n[forge]\nkind = \"gitlab\"\nweb_url = \"https://git.example.invalid\"\n";

    type Supplied = (
        Option<&'static str>,
        Option<Integration>,
        Option<ForgeSetting>,
    );
    // (what the file holds, what the request supplies, whether it is refused)
    let rows: Vec<(&str, &str, Supplied, bool)> = vec![
        (
            "another remote",
            direct,
            (Some("upstream"), None, None),
            true,
        ),
        (
            "pull request, where the file is direct",
            direct,
            (None, Some(Integration::PullRequest), None),
            true,
        ),
        (
            "a forge the file does not hold",
            direct,
            (None, None, Some(gitlab())),
            true,
        ),
        (
            "direct, where the file is pull request",
            pull_request,
            (None, Some(Integration::Direct), None),
            true,
        ),
        (
            "another forge",
            pull_request,
            (
                None,
                None,
                Some(ForgeSetting {
                    kind: Some(ForgeKind::Github),
                    web_url: None,
                    pull_request_url: None,
                }),
            ),
            true,
        ),
        (
            "the file's own remote",
            direct,
            (Some("origin"), Some(Integration::Direct), None),
            false,
        ),
        (
            "the file's own mode and forge",
            pull_request,
            (
                Some("origin"),
                Some(Integration::PullRequest),
                Some(gitlab()),
            ),
            false,
        ),
        ("nothing", direct, (None, None, None), false),
    ];
    for (what, file, (remote, integration, forge), refused) in rows {
        let desk = Desk::new();
        let plain = configured(file);
        let mutation = Mutation::RepoEnable(RepoEnableInput {
            publication_remote: remote.map(str::to_owned),
            integration,
            forge,
            ..plain.input()
        });
        let surroundings = desk.surroundings(&plain.root);

        let answer = desk.prepare(&mutation);

        if refused {
            assert_eq!(answer.code, ResultCode::InvalidInput, "{what}");
            assert!(answer.data.is_none(), "{what}");
            assert_eq!(desk.confirmation_rows(), 0, "{what}");
            assert!(!desk.registered(&plain.root), "{what}");
            assert_eq!(desk.surroundings(&plain.root), surroundings, "{what}");
        } else {
            assert_eq!(answer.code, ResultCode::Ok, "{what}: {}", answer.message);
            assert_eq!(desk.confirmation_rows(), 1, "{what}");
        }
    }
}

/// A direct enable that names a remote, or a forge with direct named,
/// writes them in its initialization commit, and the lost result of its
/// request is found by the same evidence as a plain enable's (R-9).
#[test]
fn a_direct_enable_with_a_remote_writes_it_in_the_initialization_commit() {
    use manyhands::{
        canonical::{ForgeKind, ForgeSetting, Integration},
        repository::{FailurePoint, Mutation, RepoEnableInput},
        results::{Outcome, ResultCode},
    };
    use support::{
        confirmation::{Desk, Plain},
        mutation::REQUEST_1,
    };

    let rows: Vec<(&str, Option<Integration>, Option<ForgeSetting>)> = vec![
        ("a remote, and no mode: direct", None, None),
        (
            "a remote and a forge, with direct named",
            Some(Integration::Direct),
            Some(ForgeSetting {
                kind: Some(ForgeKind::Gitlab),
                web_url: Some("https://git.example.invalid".to_owned()),
                pull_request_url: None,
            }),
        ),
    ];
    for (what, integration, forge) in rows {
        let mut desk = Desk::new();
        let plain = Plain::new();
        plain
            .fixture
            .repository
            .remote("origin", NEVER_CONTACTED)
            .unwrap();
        let input = RepoEnableInput {
            publication_remote: Some("origin".to_owned()),
            integration,
            forge: forge.clone(),
            ..plain.input()
        };
        let enable = || Mutation::RepoEnable(input.clone());
        let (confirmation, preview) = desk.preview(&enable());
        // The direct preview is the one it always was.
        assert_eq!(
            serde_json::to_value(&preview.details).unwrap()["primary_branch"],
            "main",
            "{what}"
        );

        // The result is lost after the commit: another process, the same
        // request.
        desk.fail_once_at(FailurePoint::BeforeRegistryWrite);
        let first = desk.execute(REQUEST_1, &confirmation, enable());
        assert_ne!(first.outcome, Outcome::Success, "{what}");
        let commit = first.effects.commit_oid.clone();
        assert!(commit.is_some(), "{what}: the commit is the request's");
        desk.reopen();
        let again = desk.execute(REQUEST_1, &confirmation, enable());
        assert_eq!(again.code, ResultCode::Ok, "{what}: {}", again.message);
        assert_eq!(again.effects.commit_oid, commit, "{what}");
        assert_eq!(plain.initializations(), 1, "{what}");
        assert_eq!(plain.head().to_string(), commit.clone().unwrap(), "{what}");

        // The file the commit holds names the remote and the forge, in a
        // direct mode.
        let text = plain.configuration().unwrap();
        let config = canonical::parse_repository_config(&text).unwrap();
        assert_eq!(
            config.publication_remote.as_deref(),
            Some("origin"),
            "{what}"
        );
        assert_eq!(config.integration(), Integration::Direct, "{what}");
        assert_eq!(config.forge(), forge, "{what}");
        assert!(text.contains("format_version = 1"), "{what}: {text}");
        let tracked = support::tracked_configuration(&plain.root).unwrap();
        assert_eq!(
            tracked,
            text.as_bytes(),
            "{what}: the file is committed as written"
        );
        assert!(desk.registered(&plain.root), "{what}");

        // The finished request is given again, with the same commit.
        let replayed = desk.execute(REQUEST_1, &confirmation, enable());
        assert_eq!(replayed.code, ResultCode::Ok, "{what}");
        assert_eq!(replayed.effects.commit_oid, commit, "{what}");
        assert_eq!(plain.initializations(), 1, "{what}");
    }
}

/// A selection that turns pull-request mode on records its change and stops,
/// owed, with the primary's configuration as it was; the commands that must
/// wait for it do, the others carry on; the same request goes on from its
/// record, and nothing is made twice (design Parts F and K).
#[test]
fn turning_pull_request_mode_on_without_a_key_records_a_change() {
    use manyhands::{
        canonical::Integration,
        repository::{Mutation, RemoteSelectInput, RequestState, TicketCloseInput},
        results::{Outcome, ResultCode},
    };
    use support::{
        items,
        mutation::{REQUEST_1, REQUEST_2, World, execute_with},
    };

    let world = World::new();
    world
        .fixture
        .repository
        .remote("origin", NEVER_CONTACTED)
        .unwrap();
    let select = || {
        Mutation::RemoteSelect(RemoteSelectInput {
            root: world.root.clone(),
            name: Some("origin".to_owned()),
            integration: Some(Integration::PullRequest),
            forge: None,
        })
    };
    let configuration = || std::fs::read(world.root.join(canonical::CONFIG_PATH)).unwrap();
    let head = world.primary_head();
    let before_configuration = configuration();
    let count = |sql: &str| {
        items::index(world.data.path())
            .query_row(sql, [], |row| row.get::<_, i64>(0))
            .unwrap()
    };

    // The call records its change and stops. This target's process has not
    // initialized the Git transport (that is one call before any thread, which
    // a test harness cannot make), so the transport's first answer is its own
    // `internal_error`; the stop for want of a selected key is the CLI's test,
    // which runs a process that has (`tests/cli/remotes.rs`).
    let stopped = execute_with(&world.service, REQUEST_1, select());
    assert_eq!(
        stopped.code,
        ResultCode::InternalError,
        "{}",
        stopped.message
    );
    assert_eq!(stopped.outcome, Outcome::Partial);
    let record = world.record(REQUEST_1).unwrap();
    assert_eq!(record.state, RequestState::Accepted);
    let data = serde_json::to_value(&stopped.data).unwrap();
    assert_eq!(data["type"], "setup");
    assert_eq!(data["state"], "recorded");
    assert_eq!(data["kind"], "change");
    assert_eq!(data["remote"], "origin");
    assert_eq!(data["integration"], "pull_request");
    assert_eq!(data["request_id"], REQUEST_1);
    support::schema::check_published("setup_mutation.schema.json", &data).unwrap();
    let setup_id = data["id"].as_str().unwrap().to_owned();
    assert_eq!(data["branch"], format!("manyhands/setup/{setup_id}"));

    // `repo inspect` shows the change; the primary's configuration, and
    // HEAD, are as they were: nothing was committed.
    let inspected = world.service.inspect_repository(&world.root).unwrap();
    let setup = inspected.setup.expect("a setup is shown");
    assert_eq!(
        (
            setup.id.as_str(),
            setup.kind.as_str(),
            setup.state.as_str(),
            setup.request_id.as_str()
        ),
        (setup_id.as_str(), "change", "recorded", REQUEST_1)
    );
    assert_eq!(configuration(), before_configuration);
    assert_eq!(world.primary_head(), head);

    // `ticket close --prepare` waits for the setup, as the envelope's own
    // code; `ticket save` carries on in the mode and on the remote it has.
    let prepared = world
        .service
        .prepare(&Mutation::TicketClose(TicketCloseInput {
            root: world.root.clone(),
            id: items::item_id(items::TICKET_A),
        }));
    assert_eq!(
        prepared.code,
        ResultCode::SetupPending,
        "{}",
        prepared.message
    );
    support::mutation_golden::assert_contract_at(
        "ticket_close_setup_pending",
        world.root.to_str().unwrap(),
        None,
        &[],
        &prepared,
    );
    let saved = execute_with(
        &world.service,
        REQUEST_2,
        world.save(items::TICKET_A, &world.token(items::TICKET_A)),
    );
    assert_eq!(saved.code, ResultCode::Ok, "{}", saved.message);
    // A second selection waits for the first, whatever its request.
    let again_selected = execute_with(&world.service, support::mutation::REQUEST_3, select());
    assert_eq!(
        again_selected.code,
        ResultCode::SetupPending,
        "{}",
        again_selected.message
    );
    support::mutation_golden::assert_contract_at(
        "remote_select_setup_pending",
        world.root.to_str().unwrap(),
        None,
        &[],
        &again_selected,
    );

    // The same request again: the same answer, and nothing is recorded twice.
    let again = execute_with(&world.service, REQUEST_1, select());
    assert_eq!(again.code, ResultCode::InternalError, "{}", again.message);
    assert_eq!(
        world.record(REQUEST_1).unwrap().state,
        RequestState::Accepted
    );
    assert_eq!(serde_json::to_value(&again.data).unwrap(), data);
    assert_eq!(count("SELECT COUNT(*) FROM repository_setups"), 1);
    assert_eq!(
        count("SELECT COUNT(*) FROM operation_records WHERE action = 'set_publication_remote'"),
        1
    );
    assert_eq!(configuration(), before_configuration);
}

// ---------------------------------------------------------------------
// Cancelling and removing a pending setup (Wave 06 Cycle 02, design Parts H and K)
// ---------------------------------------------------------------------

/// A recorded first-time setup is cancelled: the preview binds its state, a
/// publish between the preview and the confirm is `external_change`, the
/// cancel unregisters the repository and finishes the enable's own request as
/// `cancelled`, and that request, sent again, answers so and records no
/// second setup (L4).
#[test]
fn cancelling_a_recorded_setup_unregisters_it() {
    use manyhands::{
        repository::{Mutation, RepoSetupCancelInput, RequestState},
        results::{Outcome, ResultCode},
    };
    use support::{
        confirmation::{Desk, Plain},
        mutation::{REQUEST_1, REQUEST_2, REQUEST_3},
    };

    let desk = Desk::new();
    let plain = Plain::new();
    plain
        .fixture
        .repository
        .remote("origin", NEVER_CONTACTED)
        .unwrap();
    let enable = || Mutation::RepoEnable(pull_request_input(&plain));
    let cancel = |root: &std::path::Path| {
        Mutation::RepoSetupCancel(RepoSetupCancelInput {
            root: root.to_owned(),
        })
    };
    let root = plain.root.to_str().unwrap().to_owned();
    let head = plain.head();

    // The setup is recorded, and its enable is owed.
    let prepared = desk.service.prepare(&enable());
    let confirmation = serde_json::to_value(&prepared).unwrap()["data"]["confirmation_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let stopped = desk.execute(REQUEST_1, &confirmation, enable());
    assert_eq!(
        stopped.code,
        ResultCode::InternalError,
        "{}",
        stopped.message
    );
    assert_eq!(
        desk.record(REQUEST_1).unwrap().state,
        RequestState::Accepted
    );
    let setup = serde_json::to_value(&stopped.data).unwrap();
    let setup_id = setup["id"].as_str().unwrap().to_owned();
    let branch = format!("manyhands/setup/{setup_id}");

    // The preview reads local state only: no connection, nothing written.
    let preview = desk.prepare(&cancel(&plain.root));
    assert_eq!(preview.code, ResultCode::Ok, "{}", preview.message);
    let value = serde_json::to_value(&preview).unwrap();
    let effects: Vec<&str> = value["data"]["effects"]
        .as_array()
        .unwrap()
        .iter()
        .map(|effect| effect["effect"].as_str().unwrap())
        .collect();
    assert_eq!(
        effects,
        [
            "setup_branch_deleted",
            "setup_record_removed",
            "repository_unregistered"
        ]
    );
    let details = &value["data"]["details"];
    assert_eq!(details["setup_id"], setup_id.as_str());
    assert_eq!(details["kind"], "enable");
    assert_eq!(details["state"], "recorded");
    assert_eq!(details["branch"], branch.as_str());
    assert!(!manyhands::runtime::git_transport_initialized());
    let confirmation_id = value["data"]["confirmation_id"]
        .as_str()
        .unwrap()
        .to_owned();
    support::mutation_golden::assert_contract_at(
        "repo_setup_cancel_preview",
        &root,
        Some("setup_cancel_preview.schema.json"),
        &[
            (confirmation_id.as_str(), "<confirmation>"),
            (setup_id.as_str(), "<setup>"),
            (branch.as_str(), "manyhands/setup/<setup>"),
        ],
        &preview,
    );

    // The setup is published between the preview and the confirm: what was
    // shown is not what is there.
    let index = || support::items::index(desk.data.path());
    index()
        .execute(
            "UPDATE repository_setups SET base_oid = ?1, commit_oid = ?1, published_oid = ?1",
            [head.to_string()],
        )
        .unwrap();
    let changed = desk.execute(REQUEST_2, &confirmation_id, cancel(&plain.root));
    assert_eq!(
        changed.code,
        ResultCode::ExternalChange,
        "{}",
        changed.message
    );
    assert_eq!(desk.count("SELECT COUNT(*) FROM repository_setups"), 1);
    assert_eq!(
        desk.record(REQUEST_1).unwrap().state,
        RequestState::Accepted
    );
    index()
        .execute(
            "UPDATE repository_setups SET published_oid = NULL, base_oid = NULL, commit_oid = NULL",
            [],
        )
        .unwrap();

    // The confirm of a fresh preview unregisters the repository.
    let (confirmation_id, _) = desk.preview(&cancel(&plain.root));
    let cancelled = desk.execute(REQUEST_3, &confirmation_id, cancel(&plain.root));
    assert_eq!(cancelled.code, ResultCode::Ok, "{}", cancelled.message);
    assert_eq!(cancelled.outcome, Outcome::Success);
    let data = serde_json::to_value(&cancelled.data).unwrap();
    assert_eq!(data["type"], "setup_cancel");
    assert_eq!(data["setup_id"], setup_id.as_str());
    assert_eq!(data["kind"], "enable");
    assert_eq!(data["remote_branch"], "not_published");
    assert_eq!(data["local_branch"], "absent");
    assert_eq!(data["unregistered"], true);
    support::schema::check_published("setup_cancel.schema.json", &data).unwrap();
    support::mutation_golden::assert_contract_at(
        "repo_setup_cancel_recorded",
        &root,
        Some("setup_cancel.schema.json"),
        &[(setup_id.as_str(), "<setup>")],
        &cancelled,
    );
    assert!(!desk.registered(&plain.root));
    assert_eq!(desk.count("SELECT COUNT(*) FROM repository_setups"), 0);
    assert_eq!(desk.count("SELECT COUNT(*) FROM repositories"), 0);
    // No connection was made, and no file or ref of the repository changed.
    assert!(!manyhands::runtime::git_transport_initialized());
    assert_eq!(plain.head(), head);
    assert_eq!(plain.configuration(), None);
    // The cancel's own row is kept, completed; the enable's own row went with
    // the registration's other rows.
    assert_eq!(
        desk.count(
            "SELECT COUNT(*) FROM operation_records
              WHERE action = 'cancel_setup' AND state = 'completed'
                AND completed_step = 'setup_cancel_recorded'"
        ),
        1
    );
    assert_eq!(desk.count("SELECT COUNT(*) FROM operation_records"), 1);

    // The enable's request was finished in the same transaction, as
    // cancelled: sent again, it answers so, and records no second setup.
    let finished = desk.record(REQUEST_1).unwrap();
    assert_eq!(finished.state, RequestState::Finished);
    assert_eq!(
        finished.result.as_ref().unwrap().code,
        ResultCode::Cancelled
    );
    let again = desk.execute(REQUEST_1, &confirmation, enable());
    assert_eq!(again.code, ResultCode::Cancelled, "{}", again.message);
    assert_eq!(again.outcome, Outcome::Cancelled);
    assert_eq!(desk.count("SELECT COUNT(*) FROM repository_setups"), 0);
    assert_eq!(desk.count("SELECT COUNT(*) FROM repositories"), 0);
    // The cancel's own request replays what it answered.
    let replayed = desk.execute(REQUEST_3, &confirmation_id, cancel(&plain.root));
    assert_eq!(replayed, cancelled);

    // A fresh cancel of the repository just unregistered has nothing to
    // cancel either: no setup is the end state, as for `repo remove`.
    let again = desk.prepare(&cancel(&plain.root));
    assert_eq!(again.code, ResultCode::AlreadyApplied, "{}", again.message);
    assert_eq!(again.outcome, Outcome::Noop);
    assert!(again.data.is_none());

    // A repository with no setup has nothing to cancel.
    let direct = Plain::new();
    let (direct_confirmation, _) = desk.preview(&direct.enable());
    let enabled = desk.execute(
        "01ARZ3NDEKTSV4RRFFQ69G5FX4",
        &direct_confirmation,
        direct.enable(),
    );
    assert_eq!(enabled.code, ResultCode::Ok, "{}", enabled.message);
    let nothing = desk.prepare(&cancel(&direct.root));
    assert_eq!(
        nothing.code,
        ResultCode::AlreadyApplied,
        "{}",
        nothing.message
    );
    assert_eq!(nothing.outcome, Outcome::Noop);
    assert!(nothing.data.is_none());
    support::mutation_golden::assert_contract_at(
        "repo_setup_cancel_already_applied",
        direct.root.to_str().unwrap(),
        None,
        &[],
        &nothing,
    );
}

/// `repo remove` always works on a repository whose setup is pending, with its
/// root present or gone (decision 16): the setup's request is finished as
/// `cancelled` in the removal's transaction, whatever its command, both setup
/// branches are left, and that request, sent again, answers so and records no
/// second setup.
#[test]
fn repo_remove_always_removes_a_pending_setup() {
    use manyhands::{
        canonical::Integration,
        repository::{Mutation, RemoteSelectInput, RepoRemoveInput, RequestState},
        results::{Outcome, ResultCode},
    };
    use support::{
        confirmation::{Desk, Plain},
        mutation::{REQUEST_1, REQUEST_2, REQUEST_3, execute_with},
    };

    // (a first-time enable, or a change), and whether the root is gone.
    for (change, gone) in [(false, false), (false, true), (true, false)] {
        let what = format!("change: {change}, root gone: {gone}");
        let desk = Desk::new();
        let plain = Plain::new();
        plain
            .fixture
            .repository
            .remote("origin", NEVER_CONTACTED)
            .unwrap();
        let remove = || {
            Mutation::RepoRemove(RepoRemoveInput {
                root: plain.root.clone(),
            })
        };
        let enable = || Mutation::RepoEnable(pull_request_input(&plain));
        let select = || {
            Mutation::RemoteSelect(RemoteSelectInput {
                root: plain.root.clone(),
                name: Some("origin".to_owned()),
                integration: Some(Integration::PullRequest),
                forge: None,
            })
        };

        // A recorded setup, whose request is owed.
        let (confirmation, stopped) = if change {
            let (direct, _) = desk.preview(&plain.enable());
            let enabled = desk.execute(REQUEST_1, &direct, plain.enable());
            assert_eq!(enabled.code, ResultCode::Ok, "{what}: {}", enabled.message);
            (
                String::new(),
                execute_with(&desk.service, REQUEST_2, select()),
            )
        } else {
            let prepared = desk.service.prepare(&enable());
            let confirmation = serde_json::to_value(&prepared).unwrap()["data"]["confirmation_id"]
                .as_str()
                .unwrap()
                .to_owned();
            let stopped = desk.execute(REQUEST_2, &confirmation, enable());
            (confirmation, stopped)
        };
        assert_eq!(
            stopped.code,
            ResultCode::InternalError,
            "{what}: {}",
            stopped.message
        );
        assert_eq!(
            desk.record(REQUEST_2).unwrap().state,
            RequestState::Accepted,
            "{what}"
        );
        let setup_id = serde_json::to_value(&stopped.data).unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned();
        // Both setup branches exist, as a publication left them: the remote's
        // is out of reach here, so only the local branch and the private ref
        // can be seen to stay.
        let local_branch = format!("refs/heads/manyhands/setup/{setup_id}");
        let private_base = format!("refs/manyhands/setups/{setup_id}/base");
        let head = plain.head();
        plain
            .fixture
            .repository
            .reference(&local_branch, head, false, "a setup branch")
            .unwrap();
        plain
            .fixture
            .repository
            .reference(&private_base, head, false, "a private base")
            .unwrap();
        // The root is moved aside, so that it is gone for the removal and its
        // refs can still be read afterwards.
        let aside = plain.root.with_extension("aside");
        if gone {
            std::fs::rename(&plain.root, &aside).unwrap();
        }

        let (removal, _) = desk.preview(&remove());
        let removed = desk.execute(REQUEST_3, &removal, remove());

        assert_eq!(removed.code, ResultCode::Ok, "{what}: {}", removed.message);
        assert!(!desk.registered(&plain.root), "{what}");
        assert_eq!(
            desk.count("SELECT COUNT(*) FROM repository_setups"),
            0,
            "{what}"
        );
        // The setup's request is finished `cancelled`, in that transaction.
        let finished = desk.record(REQUEST_2).unwrap();
        assert_eq!(finished.state, RequestState::Finished, "{what}");
        assert_eq!(
            finished.result.as_ref().unwrap().code,
            ResultCode::Cancelled,
            "{what}"
        );
        // The root comes back, and both setup refs were left.
        if gone {
            std::fs::rename(&aside, &plain.root).unwrap();
        }
        let repository = git2::Repository::open(&plain.root).unwrap();
        assert!(repository.find_reference(&local_branch).is_ok(), "{what}");
        assert!(repository.find_reference(&private_base).is_ok(), "{what}");
        // No connection was made.
        assert!(!manyhands::runtime::git_transport_initialized(), "{what}");

        // The same request, sent again, answers `cancelled` and records no
        // second setup.
        let again = if change {
            execute_with(&desk.service, REQUEST_2, select())
        } else {
            desk.execute(REQUEST_2, &confirmation, enable())
        };
        assert_eq!(
            again.code,
            ResultCode::Cancelled,
            "{what}: {}",
            again.message
        );
        assert_eq!(again.outcome, Outcome::Cancelled, "{what}");
        assert_eq!(
            desk.count("SELECT COUNT(*) FROM repository_setups"),
            0,
            "{what}"
        );
        assert_eq!(desk.count("SELECT COUNT(*) FROM repositories"), 0, "{what}");
    }
}
