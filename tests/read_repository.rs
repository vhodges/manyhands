//! Target resolution and the repository, identity and remote reads.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use git2::{Config, ConfigLevel, Repository, RepositoryInitOptions, Signature, Time};
use manyhands::{
    repository::{
        Accessibility, ConfigurationState, IdentityAvailability, IdentitySource, IndexState,
        InitialsSource, ProblemDto, ReadError, RepositoryErrorKind, RepositoryService,
    },
    results::{ProblemCode, ResultCode},
};
use serde_json::{Value, json};

mod support;

const SENTINEL: &str = "SENTINEL-41c9";

/// No read test may initialize the Git transport; every test ends with this.
fn assert_git_transport_uninitialized() {
    assert!(!manyhands::runtime::git_transport_initialized());
}

fn canonical(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap()
}

fn path_string(path: &Path) -> String {
    canonical(path).to_str().unwrap().to_owned()
}

fn linked_worktree(fixture: &support::TestRepository, name: &str, path: &Path) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fixture.repository.worktree(name, path, None).unwrap();
}

fn recovery(error: &ReadError) -> Value {
    serde_json::to_value(&error.to_envelope::<Value>("item list").recovery).unwrap()
}

fn isolated_config(level: ConfigLevel, source: &str) -> (tempfile::TempDir, Config) {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("gitconfig");
    fs::write(&path, source).unwrap();
    let mut config = Config::new().unwrap();
    config.add_file(&path, level, false).unwrap();
    (directory, config)
}

#[test]
fn a_root_a_linked_worktree_and_an_item_worktree_resolve_to_one_registration() {
    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    let outside = tempfile::tempdir().unwrap();
    let linked = outside.path().join("linked");
    linked_worktree(&fixture, "linked", &linked);
    let item = fixture
        .root
        .join(".manyhands/worktrees/01ARZ3NDEKTSV4RRFFQ69G5FAV");
    linked_worktree(&fixture, "01ARZ3NDEKTSV4RRFFQ69G5FAV", &item);

    let root = enabled.service.resolve_repository(&fixture.root).unwrap();
    let from_linked = enabled.service.resolve_repository(&linked).unwrap();
    let from_item = enabled.service.resolve_repository(&item).unwrap();

    assert_eq!(root.root(), canonical(&fixture.root));
    assert_eq!(from_linked, root);
    assert_eq!(from_item, root);
    assert_eq!(
        root.scope().repository,
        Some(path_string(&fixture.root)),
        "the scope of a resolved repository is its root"
    );
    assert_eq!(root.scope().worktree, None);
    assert_git_transport_uninitialized();
}

#[test]
fn a_path_inside_a_repository_is_not_its_root_and_the_recovery_names_the_root() {
    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    let subdirectory = fixture.root.join("nested/deeper");
    fs::create_dir_all(&subdirectory).unwrap();
    let outside = tempfile::tempdir().unwrap();
    let linked = outside.path().join("linked");
    linked_worktree(&fixture, "linked", &linked);
    let linked_subdirectory = linked.join("nested");
    fs::create_dir_all(&linked_subdirectory).unwrap();

    for (path, root) in [
        (subdirectory, path_string(&fixture.root)),
        // The Git directory can be opened, and is still not the root.
        (fixture.root.join(".git"), path_string(&fixture.root)),
        (fixture.root.join("fixture.txt"), path_string(&fixture.root)),
        // The root to use is the worktree the path lies in.
        (linked_subdirectory, path_string(&linked)),
    ] {
        let error = enabled.service.resolve_repository(&path).unwrap_err();

        assert_eq!(error.code(), ResultCode::NotRepositoryRoot, "{path:?}");
        assert_eq!(error.scope.repository.as_deref(), Some(root.as_str()));
        assert_eq!(
            recovery(&error),
            json!([{
                "action": "repo.inspect",
                "operation_id": null,
                "arguments": {"root": root},
            }]),
            "{path:?}"
        );
    }
    assert_git_transport_uninitialized();
}

#[test]
fn an_unregistered_repository_is_not_registered() {
    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    let other = support::born_repository();

    let error = enabled.service.resolve_repository(&other.root).unwrap_err();

    assert_eq!(error.code(), ResultCode::RepositoryNotRegistered);
    assert_eq!(error.scope.repository, Some(path_string(&other.root)));
    assert_eq!(recovery(&error), json!([]));
    // A linked worktree of it is no more registered than it is.
    let outside = tempfile::tempdir().unwrap();
    let linked = outside.path().join("linked");
    linked_worktree(&other, "linked", &linked);
    let error = enabled.service.resolve_repository(&linked).unwrap_err();
    assert_eq!(error.code(), ResultCode::RepositoryNotRegistered);
    assert_eq!(error.scope.repository, Some(path_string(&other.root)));
    assert_git_transport_uninitialized();
}

#[test]
fn a_bare_repository_a_non_repository_and_a_missing_path_each_have_their_code() {
    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    let bare = support::bare_repository();
    let plain = tempfile::tempdir().unwrap();
    let missing = plain.path().join("missing");

    let error = enabled.service.resolve_repository(&bare.root).unwrap_err();
    assert_eq!(error.code(), ResultCode::BareRepository);
    assert_eq!(error.scope.repository, Some(path_string(&bare.root)));
    assert_eq!(recovery(&error), json!([]));

    let error = enabled
        .service
        .resolve_repository(&bare.root.join("objects"))
        .unwrap_err();
    assert_eq!(error.code(), ResultCode::BareRepository);
    assert_eq!(error.scope.repository, Some(path_string(&bare.root)));

    let error = enabled
        .service
        .resolve_repository(plain.path())
        .unwrap_err();
    assert_eq!(error.code(), ResultCode::NotRepository);
    assert_eq!(error.scope.repository, None);
    assert_eq!(recovery(&error), json!([]));

    let error = enabled.service.resolve_repository(&missing).unwrap_err();
    assert_eq!(error.code(), ResultCode::InvalidPath);
    assert_eq!(error.scope.repository, None);
    assert_eq!(recovery(&error), json!([]));
    assert_git_transport_uninitialized();
}

#[test]
fn a_degraded_index_names_the_root_to_rebuild() {
    let fixture = support::born_repository();
    let data = tempfile::tempdir().unwrap();
    fs::write(data.path().join("manyhands.sqlite3"), b"not sqlite").unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let root = path_string(&fixture.root);
    let rebuild = json!([{
        "action": "index.rebuild",
        "operation_id": null,
        "arguments": {"root": root},
    }]);

    let error = service.resolve_repository(&fixture.root).unwrap_err();
    assert_eq!(error.code(), ResultCode::IndexUnavailable);
    assert_eq!(error.scope.repository.as_deref(), Some(root.as_str()));
    assert_eq!(recovery(&error), rebuild);

    let error = service.inspect_repository(&fixture.root).unwrap_err();
    assert_eq!(error.code(), ResultCode::IndexUnavailable);
    assert_eq!(error.scope.repository.as_deref(), Some(root.as_str()));
    assert_eq!(recovery(&error), rebuild);

    // No repository is in question, so there is no root to name.
    let error = service.list_repositories().unwrap_err();
    assert_eq!(error.code(), ResultCode::IndexUnavailable);
    assert_eq!(error.scope.repository, None);
    assert_eq!(
        recovery(&error),
        json!([{"action": "index.rebuild", "operation_id": null, "arguments": {}}])
    );
    assert_git_transport_uninitialized();
}

#[test]
fn list_repositories_reports_every_registration_in_root_order_from_the_index_alone() {
    let fixtures = [
        support::born_repository(),
        support::born_repository(),
        support::born_repository(),
    ];
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    for fixture in &fixtures {
        service
            .enable(support::enable_request(&fixture.root))
            .unwrap();
    }
    let mut roots: Vec<_> = fixtures
        .iter()
        .map(|fixture| path_string(&fixture.root))
        .collect();
    roots.sort();
    // One root is removed from disk after it was registered.
    let [removed, kept, _] = fixtures;
    let removed_root = path_string(&removed.root);
    drop(removed);
    assert!(!Path::new(&removed_root).exists());
    // One registration is waiting for a refresh.
    let stale_root = path_string(&kept.root);
    rusqlite::Connection::open(data.path().join("manyhands.sqlite3"))
        .unwrap()
        .execute(
            "UPDATE repositories SET refresh_required = 1 WHERE root_path = ?1",
            [&stale_root],
        )
        .unwrap();

    let list = service.list_repositories().unwrap();

    assert!(list.complete);
    assert_eq!(
        list.items
            .iter()
            .map(|item| item.root.clone())
            .collect::<Vec<_>>(),
        roots
    );
    for item in &list.items {
        // What the index last stored, not what the disk now holds.
        assert_eq!(item.accessibility, Accessibility::Accessible, "{item:?}");
        assert!(item.enabled_at.is_some());
        assert_eq!(item.configuration.state, ConfigurationState::Valid);
        assert_eq!(item.configuration.primary_branch.as_deref(), Some("main"));
        assert_eq!(item.configuration.publication_remote, None);
        assert!(item.configuration.problems.is_empty());
        assert_eq!(
            item.index.state,
            if item.root == stale_root {
                IndexState::Stale
            } else {
                IndexState::Current
            }
        );
        // Enabling completed a refresh of each of them.
        assert!(item.index.refreshed_at.is_some());
        assert_eq!(item.problem_count, 0);
    }
    assert!(list.items.iter().any(|item| item.root == removed_root));
    assert!(!Path::new(&removed_root).exists());
    assert_git_transport_uninitialized();
}

#[test]
fn list_repositories_reports_never_refreshed_until_a_refresh_completes() {
    let never = support::items::never_refreshed_repository();

    let before = never.service.list_repositories().unwrap();
    assert!(matches!(
        support::items::refresh_as(&never.service, &never.fixture.root, never.operation_id),
        manyhands::repository::RefreshOutcome::Refreshed { .. }
    ));
    let after = never.service.list_repositories().unwrap();

    assert_eq!(before.items.len(), 1);
    assert_eq!(before.items[0].index.state, IndexState::NeverRefreshed);
    assert_eq!(before.items[0].index.refreshed_at, None);
    assert_eq!(after.items[0].index.state, IndexState::Current);
    let refreshed_at = after.items[0].index.refreshed_at.as_deref().unwrap();
    // RFC 3339 in UTC with second precision.
    assert_eq!(refreshed_at.len(), "2026-10-07T00:00:00Z".len());
    assert!(refreshed_at.ends_with('Z'));
    assert_git_transport_uninitialized();
}

#[test]
fn list_repositories_reports_stored_configuration_states_and_problem_counts() {
    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    let index = rusqlite::Connection::open(enabled.data_directory.path().join("manyhands.sqlite3"))
        .unwrap();
    let set_configuration = |statement: &str| {
        index
            .execute("DELETE FROM configuration_observations", [])
            .unwrap();
        if !statement.is_empty() {
            index.execute(statement, []).unwrap();
        }
    };
    let configuration = || {
        enabled
            .service
            .list_repositories()
            .unwrap()
            .items
            .remove(0)
            .configuration
    };

    set_configuration(
        "INSERT INTO configuration_observations
             (repository_id, state, primary_branch, publication_remote)
         SELECT id, 'valid', 'trunk', 'publish' FROM repositories",
    );
    let valid = configuration();
    assert_eq!(valid.state, ConfigurationState::Valid);
    assert_eq!(valid.primary_branch.as_deref(), Some("trunk"));
    assert_eq!(valid.publication_remote.as_deref(), Some("publish"));
    assert!(valid.problems.is_empty());

    set_configuration(&format!(
        "INSERT INTO configuration_observations (repository_id, state, invalid_code, guidance)
         SELECT id, 'invalid', 'malformed-configuration', '{SENTINEL}' FROM repositories"
    ));
    let invalid = configuration();
    assert_eq!(invalid.state, ConfigurationState::Invalid);
    assert_eq!(invalid.primary_branch, None);
    assert_eq!(invalid.publication_remote, None);
    assert_eq!(invalid.problems.len(), 1);
    assert_eq!(
        invalid.problems[0].code,
        ProblemCode::MalformedConfiguration
    );
    assert_eq!(
        invalid.problems[0].path.as_deref(),
        Some(".manyhands/config.toml")
    );
    // Stored guidance is never published.
    assert!(!serde_json::to_string(&invalid).unwrap().contains(SENTINEL));

    set_configuration(
        "INSERT INTO configuration_observations (repository_id, state)
         SELECT id, 'missing' FROM repositories",
    );
    assert_eq!(configuration().state, ConfigurationState::Missing);
    // Never observed is reported as the snapshot reports it.
    set_configuration("");
    let unobserved = configuration();
    assert_eq!(unobserved.state, ConfigurationState::Missing);
    assert!(unobserved.problems.is_empty());

    index
        .execute_batch(
            "INSERT INTO problems (repository_id, path, code, guidance, observed_at)
             SELECT id, 'docs/a.md', 'missing-field', 'unused', 0 FROM repositories;
             INSERT INTO problems (repository_id, path, code, guidance, observed_at)
             SELECT id, NULL, 'branch', 'unused', 0 FROM repositories;",
        )
        .unwrap();
    assert_eq!(
        enabled.service.list_repositories().unwrap().items[0].problem_count,
        2
    );
    assert_git_transport_uninitialized();
}

#[test]
fn inspect_repository_reports_an_unregistered_repository_without_enabling_it() {
    let fixture = support::born_repository();
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let before = support::repository_and_worktree_snapshot(&fixture);

    let inspection = service.inspect_repository(&fixture.root).unwrap();

    assert_eq!(inspection.root, path_string(&fixture.root));
    assert_eq!(inspection.selected_path, inspection.root);
    assert!(!inspection.registered);
    assert!(inspection.pull_requests.is_empty());
    assert_eq!(inspection.head_branch.as_deref(), Some("main"));
    assert_eq!(inspection.local_branches, ["main"]);
    assert_eq!(inspection.configuration.state, ConfigurationState::Missing);
    assert_eq!(inspection.identity_state, IdentityAvailability::Available);
    assert!(inspection.remotes.is_empty());
    assert!(service.list_repositories().unwrap().items.is_empty());
    assert!(before == support::repository_and_worktree_snapshot(&fixture));
    assert_git_transport_uninitialized();
}

/// `repo list` and `repo inspect` give each registration's publication
/// setting, and `null` for a root that is not registered.
#[test]
fn repo_inspect_and_list_give_the_publication() {
    let on = support::born_repository();
    let off = support::born_repository();
    let unregistered = support::born_repository();
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    for fixture in [&on, &off] {
        service
            .enable(support::enable_request(&fixture.root))
            .unwrap();
    }
    // The registration made `--local-only` stores `off`; the library's
    // enable path for it is tested with the verb itself.
    rusqlite::Connection::open(data.path().join("manyhands.sqlite3"))
        .unwrap()
        .execute(
            "UPDATE repositories SET publication = 'off' WHERE root_path = ?1",
            [path_string(&off.root)],
        )
        .unwrap();

    let inspected = |fixture: &support::TestRepository| {
        let inspection = service.inspect_repository(&fixture.root).unwrap();
        serde_json::to_value(&inspection).unwrap()["publication"].clone()
    };
    assert_eq!(inspected(&on), json!("on"));
    assert_eq!(inspected(&off), json!("off"));
    assert_eq!(inspected(&unregistered), Value::Null);

    let listed: BTreeMap<String, Value> = service
        .list_repositories()
        .unwrap()
        .items
        .iter()
        .map(|item| {
            (
                item.root.clone(),
                serde_json::to_value(item).unwrap()["publication"].clone(),
            )
        })
        .collect();
    assert_eq!(
        listed,
        BTreeMap::from([
            (path_string(&on.root), json!("on")),
            (path_string(&off.root), json!("off")),
        ])
    );
}

/// `repo inspect` names the unfinished operations of the root it inspects,
/// each as `operation list` does, so a person told to inspect a repository
/// sees who holds it and whether that holder still works.
///
/// The probe knows one pid and the clock is fixed: the poll that holds the
/// reservation for that pid is live, the local save of a pid the probe does
/// not know is not. A completed row is no part of the list, and a repository
/// that has no unfinished operation lists none.
#[test]
fn repo_inspect_lists_unfinished_operations_with_attribution() {
    use support::{items, operations};
    const LIVE_PID: i64 = 4242;
    const DEAD_PID: i64 = 4243;
    const REQUEST_ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FR1";

    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    let service = enabled
        .service
        .with_clock_for_testing(support::mutation::TestClock::at(operations::STORED_AT + 1))
        .with_process_probe_for_testing(std::sync::Arc::new(operations::ProcessTable(vec![
            u32::try_from(LIVE_PID).unwrap(),
        ])));
    let data = enabled.data_directory.path();

    // Nothing is unfinished yet.
    assert!(
        service
            .inspect_repository(&fixture.root)
            .unwrap()
            .operations
            .is_empty()
    );

    let host = manyhands::repository::this_host();
    operations::configure_remote(data);
    operations::insert_local(
        data,
        Some(operations::OPERATION_C),
        "save_document",
        "authoring_destination_observed",
        Some("authoring_destination_observed"),
    );
    items::index(data)
        .execute(
            "UPDATE operation_records SET item_id = ?1, context_path = root_path
              WHERE operation_ulid = ?2",
            [items::DOCUMENT_A, operations::OPERATION_C],
        )
        .unwrap();
    operations::attribute_local(
        data,
        operations::OPERATION_C,
        &operations::Attribution {
            request: Some(REQUEST_ID),
            command: Some("document save"),
            author: Some("Ada Lovelace <ada@example.invalid>"),
            host: Some(&host),
            pid: Some(DEAD_PID),
            started_at: Some(operations::STORED_AT - 50),
        },
        None,
    );
    operations::insert_remote_poll(data, operations::OPERATION_B, "reserved", None, None);
    operations::attribute_remote(
        data,
        operations::OPERATION_B,
        &operations::Attribution {
            request: Some(REQUEST_ID),
            command: Some("poll once"),
            author: None,
            host: Some(&host),
            pid: Some(LIVE_PID),
            started_at: Some(operations::STORED_AT - 30),
        },
    );
    // Finished work is not listed, and neither is a poll that ended.
    operations::insert_local(
        data,
        Some(operations::OPERATION_A),
        "refresh",
        "completed",
        None,
    );

    let inspection = service.inspect_repository(&fixture.root).unwrap();
    let repo = service.resolve_repository(&fixture.root).unwrap();
    let listed = service.list_operations(&repo).unwrap().items;

    assert_eq!(inspection.operations, listed);
    let attribution: Vec<_> = inspection
        .operations
        .iter()
        .map(|operation| {
            let a = &operation.attribution;
            (
                operation.operation_id.clone().unwrap(),
                a.request_id.clone(),
                a.command.clone(),
                a.author.clone(),
                a.host.clone(),
                a.pid,
                a.started_at.clone(),
                a.live,
            )
        })
        .collect();
    assert_eq!(
        attribution,
        [
            (
                operations::OPERATION_B.to_owned(),
                Some(REQUEST_ID.to_owned()),
                Some("poll once".to_owned()),
                None,
                Some(host.clone()),
                Some(LIVE_PID),
                Some("2023-11-14T22:12:50Z".to_owned()),
                Some(true),
            ),
            (
                operations::OPERATION_C.to_owned(),
                Some(REQUEST_ID.to_owned()),
                Some("document save".to_owned()),
                Some("Ada Lovelace <ada@example.invalid>".to_owned()),
                Some(host),
                Some(DEAD_PID),
                Some("2023-11-14T22:12:30Z".to_owned()),
                Some(false),
            ),
        ]
    );
    let json = serde_json::to_value(&inspection).unwrap();
    assert_eq!(json["operations"].as_array().unwrap().len(), 2);
    assert_git_transport_uninitialized();
}

/// `repo inspect` is where every `recovery_required` points, so it answers
/// when the operations cannot be read: an empty list and a problem that says
/// so, which a person does not mistake for nothing being unfinished.
/// `operation list` refuses the same registry.
///
/// Named edit E-84 (vh-f3wts, the final review fixes): a read audits the
/// records it uses, and registry open audits the schema and its markers
/// (design decision 9), so the registry that fails the audit is now an
/// unfinished local synchronization whose record is gone, which the read's
/// own audit refuses. A migration marker deleted under a service that has
/// opened the registry is not audited again by that service's reads, which
/// read the operations as they are; it is refused when a registry open
/// audits it, as every new process does before it reads anything.
#[test]
fn repo_inspect_answers_with_a_problem_when_the_operations_cannot_be_read() {
    use support::{items, operations};
    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    let service = &enabled.service;
    let data = enabled.data_directory.path();
    let repo = service.resolve_repository(&fixture.root).unwrap();
    let healthy = service.inspect_repository(&fixture.root).unwrap();
    assert!(healthy.configuration.problems.is_empty());

    type Damage<'a> = (&'a str, &'a dyn Fn(&rusqlite::Connection), ResultCode);
    let damaged: [Damage; 2] = [
        (
            "a row that cannot be valid",
            &|index| {
                operations::insert_local_into(
                    index,
                    Some(operations::OPERATION_A),
                    "other",
                    "created",
                    None,
                )
            },
            ResultCode::InternalError,
        ),
        (
            "a registry that fails the audit",
            &|index| {
                operations::insert_local_into(
                    index,
                    Some(operations::OPERATION_A),
                    "context_sync_local",
                    "created",
                    None,
                )
            },
            ResultCode::RecoveryRequired,
        ),
    ];
    for (case, damage, refused) in damaged {
        let index = items::index(data);
        damage(&index);
        drop(index);

        assert_eq!(
            service.list_operations(&repo).map(drop).unwrap_err().code(),
            refused,
            "{case}"
        );
        let inspection = service.inspect_repository(&fixture.root).unwrap();
        assert!(inspection.operations.is_empty(), "{case}");
        assert_eq!(
            inspection.configuration.problems,
            [ProblemDto {
                code: ProblemCode::OperationsUnreadable,
                path: None,
                target_id: None,
                reason: None,
            }],
            "{case}"
        );
        // Everything else the inspection says is unchanged.
        assert_eq!(inspection.registered, healthy.registered, "{case}");
        assert_eq!(inspection.local_branches, healthy.local_branches, "{case}");
        assert_eq!(inspection.remotes, healthy.remotes, "{case}");

        // Restore for the next case.
        let index = items::index(data);
        index.execute("DELETE FROM operation_records", []).unwrap();
    }
    // A migration marker gone: the registry open of a new process refuses it.
    items::index(data)
        .execute(
            "DELETE FROM registry_migrations
              WHERE name = 'local_context_sync_child_cascade_v2'",
            [],
        )
        .unwrap();
    assert_eq!(
        RepositoryService::open_at(data).map(drop).unwrap_err().kind,
        RepositoryErrorKind::RecoveryRequired
    );
    assert_git_transport_uninitialized();
}

#[test]
fn inspect_repository_reports_registration_configuration_and_redacted_remotes() {
    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    fixture
        .repository
        .remote(
            "origin",
            &format!("https://user:{SENTINEL}@example.invalid/team/repo.git"),
        )
        .unwrap();
    let outside = tempfile::tempdir().unwrap();
    let linked = outside.path().join("linked");
    linked_worktree(&fixture, "linked", &linked);

    let inspection = enabled.service.inspect_repository(&fixture.root).unwrap();

    assert!(inspection.registered);
    assert!(inspection.pull_requests.is_empty());
    assert_eq!(inspection.configuration.state, ConfigurationState::Valid);
    assert_eq!(
        inspection.configuration.primary_branch.as_deref(),
        Some("main")
    );
    assert_eq!(inspection.local_branches, ["linked", "main"]);
    assert_eq!(inspection.remotes.len(), 1);
    assert_eq!(
        inspection.remotes[0].fetch_location,
        "https://example.invalid/team/repo.git"
    );
    assert!(
        !serde_json::to_string(&inspection)
            .unwrap()
            .contains(SENTINEL)
    );
    // A linked worktree is inspected as the repository that owns it.
    let mut from_linked = enabled.service.inspect_repository(&linked).unwrap();
    assert_eq!(from_linked.selected_path, path_string(&linked));
    assert_eq!(from_linked.root, path_string(&fixture.root));
    from_linked.selected_path = inspection.selected_path.clone();
    assert_eq!(from_linked, inspection);

    fs::write(
        fixture.root.join(".manyhands/config.toml"),
        "format_version = 2\n",
    )
    .unwrap();
    let invalid = enabled
        .service
        .inspect_repository(&fixture.root)
        .unwrap()
        .configuration;
    assert_eq!(invalid.state, ConfigurationState::Invalid);
    assert_eq!(invalid.primary_branch, None);
    assert_eq!(invalid.problems.len(), 1);
    assert_eq!(
        invalid.problems[0].path.as_deref(),
        Some(".manyhands/config.toml")
    );
    assert_git_transport_uninitialized();
}

#[test]
fn inspect_repository_refuses_what_resolution_refuses() {
    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    let subdirectory = fixture.root.join("nested");
    fs::create_dir_all(&subdirectory).unwrap();
    let bare = support::bare_repository();
    let plain = tempfile::tempdir().unwrap();

    let code = |path: &Path| enabled.service.inspect_repository(path).unwrap_err().code();

    assert_eq!(code(&subdirectory), ResultCode::NotRepositoryRoot);
    assert_eq!(code(&bare.root), ResultCode::BareRepository);
    assert_eq!(code(plain.path()), ResultCode::NotRepository);
    assert_eq!(code(&plain.path().join("missing")), ResultCode::InvalidPath);
    assert_git_transport_uninitialized();
}

#[test]
fn identity_reports_the_configuration_level_it_came_from() {
    let local = support::born_repository();
    let local_enabled = support::enabled_repository(&local);
    let local_repo = local_enabled
        .service
        .resolve_repository(&local.root)
        .unwrap();
    // Enabling needs an identity, so the local one is removed afterwards.
    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    let mut config = Config::open(&fixture.repository.path().join("config")).unwrap();
    config.remove("user.name").unwrap();
    config.remove("user.email").unwrap();
    drop(config);
    let repo = enabled.service.resolve_repository(&fixture.root).unwrap();
    let complete = "[user]\nname = Other Name\nemail = other@example.invalid\n";
    let identity = |config: &mut Config| {
        enabled
            .service
            .repository_identity_with_config_for_testing(&repo, config)
            .unwrap()
    };

    let from_repository = local_enabled
        .service
        .repository_identity(&local_repo)
        .unwrap();
    assert_eq!(from_repository.source, IdentitySource::Repository);
    assert_eq!(from_repository.name.as_deref(), Some("Manyhands Test"));
    assert_eq!(
        from_repository.email.as_deref(),
        Some("manyhands-test@example.invalid")
    );

    let (_global_directory, mut global) = isolated_config(ConfigLevel::Global, complete);
    let from_global = identity(&mut global);
    assert_eq!(from_global.source, IdentitySource::Global);
    assert_eq!(from_global.name.as_deref(), Some("Other Name"));
    assert_eq!(from_global.email.as_deref(), Some("other@example.invalid"));

    let (_xdg_directory, mut xdg) = isolated_config(ConfigLevel::XDG, complete);
    assert_eq!(identity(&mut xdg).source, IdentitySource::Xdg);

    let none = identity(&mut Config::new().unwrap());
    assert_eq!(none.source, IdentitySource::None);
    assert_eq!((none.name, none.email), (None, None));

    // A name alone is not an identity, and is not reported as one.
    let (_partial_directory, mut partial) =
        isolated_config(ConfigLevel::Global, "[user]\nname = Other Name\n");
    let incomplete = identity(&mut partial);
    assert_eq!(incomplete.source, IdentitySource::None);
    assert_eq!(
        serde_json::to_value(&incomplete).unwrap(),
        json!({
            "name": null,
            "email": null,
            "source": "none",
            "initials": null,
            "initials_source": "none"
        })
    );

    // Nor is one Git cannot commit as.
    let (_bracketed_directory, mut bracketed) = isolated_config(
        ConfigLevel::Global,
        "[user]\nname = \"Other <other@example.invalid>\"\nemail = other@example.invalid\n",
    );
    let unusable = identity(&mut bracketed);
    assert_eq!(unusable.source, IdentitySource::None);
    assert_eq!((unusable.name, unusable.email), (None, None));
    assert_git_transport_uninitialized();
}

/// The initials a short code would be composed with, and where they come
/// from: the repository's own `manyhands.initials`, or the name of the
/// identity a commit would carry.
#[test]
fn identity_reports_initials_and_where_they_come_from() {
    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    let repo = enabled.service.resolve_repository(&fixture.root).unwrap();
    let local = || Config::open(&fixture.repository.path().join("config")).unwrap();
    let read = || enabled.service.repository_identity(&repo).unwrap();
    let initials = |identity: &manyhands::repository::IdentityDto| {
        (identity.initials.clone(), identity.initials_source)
    };

    // Derived from the local name, "Manyhands Test".
    assert_eq!(
        initials(&read()),
        (Some("mt".to_owned()), InitialsSource::Derived)
    );

    // The repository's own setting comes first, in lower case.
    local().set_str("manyhands.initials", "QA7").unwrap();
    let configured = read();
    assert_eq!(
        initials(&configured),
        (Some("qa7".to_owned()), InitialsSource::Repository)
    );
    assert_eq!(configured.source, IdentitySource::Repository);
    assert_eq!(
        serde_json::to_value(&configured).unwrap(),
        json!({
            "name": "Manyhands Test",
            "email": "manyhands-test@example.invalid",
            "source": "repository",
            "initials": "qa7",
            "initials_source": "repository"
        })
    );

    // A setting that is no initials is not used, and nothing is derived
    // in its place: a short code would be refused for it.
    local().set_str("manyhands.initials", "toolong").unwrap();
    assert_eq!(initials(&read()), (None, InitialsSource::None));
    local().remove("manyhands.initials").unwrap();

    // A name initials cannot be derived from: it begins with a letter
    // that is not ASCII.
    local().set_str("user.name", "Élodie Example").unwrap();
    let underivable = read();
    assert_eq!(initials(&underivable), (None, InitialsSource::None));
    assert_eq!(underivable.source, IdentitySource::Repository);

    // A one-word name gives its first two characters.
    local().set_str("user.name", "Ada").unwrap();
    assert_eq!(
        initials(&read()),
        (Some("ad".to_owned()), InitialsSource::Derived)
    );

    // Derived from an identity found outside the repository, and set in
    // the repository with no identity at all.
    local().remove("user.name").unwrap();
    local().remove("user.email").unwrap();
    let with = |config: &mut Config| {
        enabled
            .service
            .repository_identity_with_config_for_testing(&repo, config)
            .unwrap()
    };
    let (_global_directory, mut global) = isolated_config(
        ConfigLevel::Global,
        "[user]\nname = Other Name\nemail = other@example.invalid\n[manyhands]\ninitials = zz\n",
    );
    let from_global = with(&mut global);
    assert_eq!(from_global.source, IdentitySource::Global);
    // `manyhands.initials` outside the repository is not this
    // repository's.
    assert_eq!(
        initials(&from_global),
        (Some("on".to_owned()), InitialsSource::Derived)
    );
    let nobody = with(&mut Config::new().unwrap());
    assert_eq!(nobody.source, IdentitySource::None);
    assert_eq!(initials(&nobody), (None, InitialsSource::None));
    local().set_str("manyhands.initials", "ab").unwrap();
    let only_initials = with(&mut Config::new().unwrap());
    assert_eq!(only_initials.source, IdentitySource::None);
    assert_eq!(
        initials(&only_initials),
        (Some("ab".to_owned()), InitialsSource::Repository)
    );
    assert_git_transport_uninitialized();
}

#[test]
fn remotes_are_listed_by_name_redacted_with_the_publication_selection() {
    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    let repo = enabled.service.resolve_repository(&fixture.root).unwrap();
    assert_eq!(
        serde_json::to_value(enabled.service.list_remotes_redacted(&repo).unwrap()).unwrap(),
        json!({"items": [], "complete": true})
    );
    fixture
        .repository
        .remote("publish", "ssh://git@example.invalid/team/repo.git")
        .unwrap();
    fixture
        .repository
        .remote(
            "origin",
            &format!("https://user:{SENTINEL}@example.invalid/team/repo.git"),
        )
        .unwrap();
    fixture
        .repository
        .remote_set_pushurl(
            "origin",
            Some(&format!(
                "https://example.invalid/team/repo.git?token={SENTINEL}"
            )),
        )
        .unwrap();
    fs::write(
        fixture.root.join(".manyhands/config.toml"),
        "format_version = 1\nprimary_branch = \"main\"\npublication_remote = \"publish\"\n",
    )
    .unwrap();

    let remotes = enabled.service.list_remotes_redacted(&repo).unwrap();

    assert!(
        !serde_json::to_string(&remotes).unwrap().contains(SENTINEL),
        "an embedded credential must not be published"
    );
    assert_eq!(
        serde_json::to_value(&remotes).unwrap(),
        json!({
            "items": [
                {
                    "name": "origin",
                    "fetch_location": "https://example.invalid/team/repo.git",
                    "push_location": "https://example.invalid/team/repo.git",
                    "publication_eligible": false,
                    "selected_for_publication": false,
                },
                {
                    "name": "publish",
                    "fetch_location": "ssh://git@example.invalid/team/repo.git",
                    "push_location": "ssh://git@example.invalid/team/repo.git",
                    "publication_eligible": true,
                    "selected_for_publication": true,
                },
            ],
            "complete": true,
        })
    );
    assert_git_transport_uninitialized();
}

#[test]
fn a_registered_root_removed_from_disk_is_inaccessible_to_the_reads_that_open_it() {
    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    let repo = enabled.service.resolve_repository(&fixture.root).unwrap();
    let root = path_string(&fixture.root);
    drop(fixture);

    let error = enabled.service.repository_identity(&repo).unwrap_err();
    assert_eq!(error.code(), ResultCode::RepositoryInaccessible);
    assert_eq!(error.scope.repository.as_deref(), Some(root.as_str()));

    let error = enabled.service.list_remotes_redacted(&repo).unwrap_err();
    assert_eq!(error.code(), ResultCode::RepositoryInaccessible);
    assert_eq!(error.scope.repository.as_deref(), Some(root.as_str()));
    assert_git_transport_uninitialized();
}

fn commit_empty_tree(repository: &Repository) {
    let signature = Signature::new(
        "Manyhands Test",
        "manyhands-test@example.invalid",
        &Time::new(0, 0),
    )
    .unwrap();
    let tree = repository
        .find_tree(repository.treebuilder(None).unwrap().write().unwrap())
        .unwrap();
    repository
        .commit(Some("HEAD"), &signature, &signature, "Initial", &tree, &[])
        .unwrap();
}

/// A repository whose Git directory is `git_directory` and whose working
/// directory is elsewhere, with one commit.
fn separate_git_directory_repository(git_directory: &Path, working_directory: &Path) -> Repository {
    fs::create_dir_all(working_directory).unwrap();
    let mut options = RepositoryInitOptions::new();
    options
        .no_dotgit_dir(true)
        .workdir_path(working_directory)
        .initial_head("main");
    let repository = Repository::init_opts(git_directory, &options).unwrap();
    commit_empty_tree(&repository);
    repository
}

/// Removes `core.worktree`, as `git init --separate-git-dir` leaves it: the
/// Git directory then no longer says where its working directory is.
fn forget_working_directory(git_directory: &Path) {
    Config::open(&git_directory.join("config"))
        .unwrap()
        .remove("core.worktree")
        .unwrap();
}

// Without `core.worktree`, Git takes the parent of a Git directory to be its
// working directory. That parent is not thereby the owner of its worktrees.
#[test]
fn a_linked_worktree_never_resolves_to_a_repository_that_does_not_own_it() {
    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    fixture
        .repository
        .remote("origin", "ssh://git@example.invalid/registered.git")
        .unwrap();
    let outside = tempfile::tempdir().unwrap();

    // An unrelated repository keeps its Git directory inside the registered
    // root and does not record where its own working directory is.
    let other_git = fixture.root.join("other.git");
    let other = separate_git_directory_repository(&other_git, &outside.path().join("other"));
    let other_worktree = outside.path().join("other-worktree");
    other
        .worktree("other-worktree", &other_worktree, None)
        .unwrap();
    forget_working_directory(&other_git);

    // A bare repository inside the registered root, marked as not bare.
    let not_bare_git = fixture.root.join("nb.git");
    let not_bare = Repository::init_bare(&not_bare_git).unwrap();
    commit_empty_tree(&not_bare);
    let not_bare_worktree = outside.path().join("nb-worktree");
    not_bare
        .worktree("nb-worktree", &not_bare_worktree, None)
        .unwrap();
    Config::open(&not_bare_git.join("config"))
        .unwrap()
        .set_bool("core.bare", false)
        .unwrap();

    for worktree in [&other_worktree, &not_bare_worktree] {
        let error = enabled.service.resolve_repository(worktree).unwrap_err();
        assert_eq!(error.code(), ResultCode::NotRepository, "{worktree:?}");
        assert_eq!(error.scope.repository, Some(path_string(worktree)));
        assert_eq!(recovery(&error), json!([]));
        assert_eq!(
            enabled
                .service
                .inspect_repository(worktree)
                .unwrap_err()
                .code(),
            ResultCode::NotRepository
        );
    }
    // The registered repository still resolves, and its own worktrees do.
    let linked = outside.path().join("linked");
    linked_worktree(&fixture, "linked", &linked);
    let root = enabled.service.resolve_repository(&fixture.root).unwrap();
    assert_eq!(enabled.service.resolve_repository(&linked).unwrap(), root);
    assert_git_transport_uninitialized();
}

#[test]
fn a_linked_worktree_whose_owner_cannot_be_verified_names_no_directory_that_is_not_a_repository() {
    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    let plain = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let git_directory = plain.path().join("other.git");
    let other = separate_git_directory_repository(&git_directory, &outside.path().join("other"));
    let worktree = outside.path().join("worktree");
    other.worktree("worktree", &worktree, None).unwrap();
    forget_working_directory(&git_directory);

    let error = enabled.service.resolve_repository(&worktree).unwrap_err();

    // Not `repository_not_registered` for the parent of the Git directory.
    assert_eq!(error.code(), ResultCode::NotRepository);
    assert_eq!(error.scope.repository, Some(path_string(&worktree)));
    assert_ne!(error.scope.repository, Some(path_string(plain.path())));
    assert_git_transport_uninitialized();
}

#[test]
fn a_linked_worktree_of_a_repository_with_a_separate_git_directory_resolves_to_its_owner() {
    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    let outside = tempfile::tempdir().unwrap();
    let working_directory = outside.path().join("owner");
    let owner =
        separate_git_directory_repository(&outside.path().join("owner.git"), &working_directory);
    let worktree = outside.path().join("worktree");
    owner.worktree("worktree", &worktree, None).unwrap();

    // The owner is found and verified; it is simply not registered.
    for path in [&working_directory, &worktree] {
        let error = enabled.service.resolve_repository(path).unwrap_err();
        assert_eq!(
            error.code(),
            ResultCode::RepositoryNotRegistered,
            "{path:?}"
        );
        assert_eq!(
            error.scope.repository,
            Some(path_string(&working_directory))
        );
    }
    assert_git_transport_uninitialized();
}

#[test]
fn a_linked_worktree_whose_owner_has_lost_its_working_directory_is_inaccessible() {
    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    let outside = tempfile::tempdir().unwrap();
    let working_directory = outside.path().join("owner");
    let owner =
        separate_git_directory_repository(&outside.path().join("owner.git"), &working_directory);
    let worktree = outside.path().join("worktree");
    owner.worktree("worktree", &worktree, None).unwrap();
    fs::remove_dir_all(&working_directory).unwrap();

    let error = enabled.service.resolve_repository(&worktree).unwrap_err();

    assert_eq!(error.code(), ResultCode::RepositoryInaccessible);
    assert_eq!(error.scope.repository, Some(path_string(&worktree)));
    assert_git_transport_uninitialized();
}

#[test]
fn a_repository_git_cannot_open_is_inaccessible_not_absent() {
    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    let repo = enabled.service.resolve_repository(&fixture.root).unwrap();
    let subdirectory = fixture.root.join("nested");
    fs::create_dir_all(&subdirectory).unwrap();
    // A repository format this build of Git does not support.
    Config::open(&fixture.repository.path().join("config"))
        .unwrap()
        .set_i32("core.repositoryformatversion", 99)
        .unwrap();

    for path in [&fixture.root, &subdirectory] {
        for error in [
            enabled.service.resolve_repository(path).unwrap_err(),
            enabled.service.inspect_repository(path).unwrap_err(),
        ] {
            assert_eq!(error.code(), ResultCode::RepositoryInaccessible, "{path:?}");
            assert_eq!(error.scope.repository, Some(path_string(path)));
            assert_eq!(recovery(&error), json!([]));
        }
    }
    // Already resolved, it is inaccessible to the reads that open it too.
    assert_eq!(
        enabled
            .service
            .repository_identity(&repo)
            .unwrap_err()
            .code(),
        ResultCode::RepositoryInaccessible
    );
    assert_git_transport_uninitialized();
}

#[test]
fn a_path_through_a_file_is_an_invalid_path() {
    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);

    let error = enabled
        .service
        .resolve_repository(&fixture.root.join("fixture.txt/below"))
        .unwrap_err();

    assert_eq!(error.code(), ResultCode::InvalidPath);
    assert_eq!(error.scope.repository, None);
    assert_git_transport_uninitialized();
}

#[test]
fn a_repository_with_a_detached_head_is_read_like_any_other() {
    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    fixture
        .repository
        .remote("origin", "ssh://git@example.invalid/team/repo.git")
        .unwrap();
    let head = fixture.repository.head().unwrap().target().unwrap();
    fixture.repository.set_head_detached(head).unwrap();
    let before = support::repository_and_worktree_snapshot(&fixture);

    let repo = enabled.service.resolve_repository(&fixture.root).unwrap();
    let inspection = enabled.service.inspect_repository(&fixture.root).unwrap();

    assert_eq!(inspection.head_branch, None);
    assert!(inspection.registered);
    assert_eq!(inspection.local_branches, ["main"]);
    assert_eq!(inspection.configuration.state, ConfigurationState::Valid);
    assert_eq!(inspection.remotes.len(), 1);
    assert_eq!(
        serde_json::to_value(&inspection).unwrap()["head_branch"],
        Value::Null
    );
    assert_eq!(
        enabled.service.repository_identity(&repo).unwrap().source,
        IdentitySource::Repository
    );
    assert_eq!(
        enabled
            .service
            .list_remotes_redacted(&repo)
            .unwrap()
            .items
            .len(),
        1
    );
    // The existing inspection still refuses a detached HEAD.
    assert!(enabled.service.inspect(&fixture.root).is_err());
    assert!(before == support::repository_and_worktree_snapshot(&fixture));
    assert_git_transport_uninitialized();
}

/// Part F (R-16, R-17): `repo inspect` says when the root checkout is not
/// where a poll can move the primary, for a repository whose registry knows a
/// publication remote or which has a pending setup, and not otherwise. The
/// primary is the registry's or the setup's, never the working tree's file.
#[test]
fn repo_inspect_warns_when_the_root_is_off_the_primary() {
    use support::items;

    enum Known {
        Nothing,
        /// The registry's known remote and primary.
        Remote(&'static str),
        /// A pending change of the configuration, whose record names `main`.
        PendingSetup,
        /// A change the primary already holds: complete, so no setup.
        CompleteSetup,
    }
    type Arrange = fn(&support::TestRepository);
    fn another_branch(fixture: &support::TestRepository) {
        let head = fixture.repository.head().unwrap().peel_to_commit().unwrap();
        fixture
            .repository
            .branch("elsewhere", &head, false)
            .unwrap();
        fixture.repository.set_head("refs/heads/elsewhere").unwrap();
    }
    fn another_branch_without_configuration(fixture: &support::TestRepository) {
        let repository = &fixture.repository;
        let empty = repository.treebuilder(None).unwrap().write().unwrap();
        let signature = Signature::now("Manyhands Test", "manyhands-test@example.invalid").unwrap();
        repository
            .commit(
                Some("refs/heads/bare"),
                &signature,
                &signature,
                "bare",
                &repository.find_tree(empty).unwrap(),
                &[],
            )
            .unwrap();
        repository.set_head("refs/heads/bare").unwrap();
        repository
            .checkout_head(Some(git2::build::CheckoutBuilder::new().force()))
            .unwrap();
        assert!(!fixture.root.join(".manyhands/config.toml").exists());
    }
    fn detached(fixture: &support::TestRepository) {
        let head = fixture.repository.head().unwrap().target().unwrap();
        fixture.repository.set_head_detached(head).unwrap();
    }
    fn untracked(fixture: &support::TestRepository) {
        fs::write(fixture.root.join("untracked.txt"), "untracked\n").unwrap();
    }
    fn modified(fixture: &support::TestRepository) {
        fs::write(fixture.root.join("fixture.txt"), "changed\n").unwrap();
    }
    fn operation_in_progress(fixture: &support::TestRepository) {
        let head = fixture.repository.head().unwrap().target().unwrap();
        fs::write(
            fixture.repository.path().join("CHERRY_PICK_HEAD"),
            format!("{head}\n"),
        )
        .unwrap();
    }
    fn on_the_primary(_: &support::TestRepository) {}

    let new_codes = [ProblemCode::PrimaryNotCheckedOut, ProblemCode::PrimaryDirty];
    let cases: [(&str, Known, Arrange, &[ProblemCode]); 16] = [
        (
            "remote, on the primary and clean",
            Known::Remote("main"),
            on_the_primary,
            &[],
        ),
        (
            "remote, another branch",
            Known::Remote("main"),
            another_branch,
            &[ProblemCode::PrimaryNotCheckedOut],
        ),
        (
            "remote, another branch with no configuration file",
            Known::Remote("main"),
            another_branch_without_configuration,
            &[ProblemCode::PrimaryNotCheckedOut],
        ),
        (
            "remote, detached",
            Known::Remote("main"),
            detached,
            &[ProblemCode::PrimaryNotCheckedOut],
        ),
        (
            "remote, an untracked file",
            Known::Remote("main"),
            untracked,
            &[ProblemCode::PrimaryDirty],
        ),
        (
            "remote, a modified file",
            Known::Remote("main"),
            modified,
            &[ProblemCode::PrimaryDirty],
        ),
        (
            "remote, an operation in progress",
            Known::Remote("main"),
            operation_in_progress,
            &[ProblemCode::PrimaryDirty],
        ),
        // The registry's primary, not the file's, names the branch.
        (
            "remote whose primary is not the file's",
            Known::Remote("trunk"),
            on_the_primary,
            &[ProblemCode::PrimaryNotCheckedOut],
        ),
        (
            "pending setup, on the primary and clean",
            Known::PendingSetup,
            on_the_primary,
            &[],
        ),
        (
            "pending setup, another branch",
            Known::PendingSetup,
            another_branch,
            &[ProblemCode::PrimaryNotCheckedOut],
        ),
        (
            "pending setup, another branch with no configuration file",
            Known::PendingSetup,
            another_branch_without_configuration,
            &[ProblemCode::PrimaryNotCheckedOut],
        ),
        (
            "pending setup, an untracked file",
            Known::PendingSetup,
            untracked,
            &[ProblemCode::PrimaryDirty],
        ),
        // No publication remote and no setup: no poll runs, nothing to say.
        (
            "no remote, another branch",
            Known::Nothing,
            another_branch,
            &[],
        ),
        (
            "no remote, an untracked file",
            Known::Nothing,
            untracked,
            &[],
        ),
        ("no remote, detached", Known::Nothing, detached, &[]),
        (
            "a complete setup is no setup, another branch",
            Known::CompleteSetup,
            another_branch,
            &[],
        ),
    ];

    let mut wrong = Vec::new();
    for (case, known, arrange, expected) in cases {
        let fixture = support::born_repository();
        let enabled = support::enabled_repository(&fixture);
        let index = items::index(enabled.data_directory.path());
        match known {
            Known::Nothing => {}
            Known::Remote(primary) => {
                index
                    .execute(
                        "UPDATE remote_polling_state
                            SET known_remote_name = 'origin', known_primary_branch = ?1",
                        [primary],
                    )
                    .unwrap();
            }
            Known::PendingSetup | Known::CompleteSetup => {
                let blob = fixture
                    .repository
                    .revparse_single("refs/heads/main:.manyhands/config.toml")
                    .unwrap()
                    .id();
                // A change begun from the primary's own blob is pending; one
                // begun from another blob is held by the primary.
                let base = if matches!(known, Known::PendingSetup) {
                    blob.to_string()
                } else {
                    "a".repeat(40)
                };
                index
                    .execute(
                        "INSERT INTO repository_setups(
                             repository_id, setup_id, kind, remote_name, primary_branch,
                             endpoint_digest, configuration, base_configuration_oid,
                             request_id, created_at)
                         SELECT id, ?1, 'change', 'origin', 'main', zeroblob(32), ?2, ?3, ?4, 1
                           FROM repositories",
                        rusqlite::params![
                            "01M8G1CXKNG56HZ4NFMKNAE3G7",
                            b"format_version = 1\nprimary_branch = \"main\"\npublication_remote = \"origin\"\n".to_vec(),
                            base,
                            "01M8G1CXKNG56HZ4NFMKNAE3G8",
                        ],
                    )
                    .unwrap();
            }
        }
        drop(index);
        arrange(&fixture);

        let inspection = enabled.service.inspect_repository(&fixture.root).unwrap();
        let problems = &inspection.configuration.problems;
        let found: Vec<_> = problems
            .iter()
            .filter(|problem| new_codes.contains(&problem.code))
            .collect();
        if found.iter().map(|problem| problem.code).collect::<Vec<_>>() != expected {
            wrong.push(format!("{case}: {problems:?}, expected {expected:?}"));
        }
        if found
            .iter()
            .any(|problem| problem.path.is_some() || problem.target_id.is_some())
        {
            wrong.push(format!("{case}: a checkout problem names a path"));
        }
        if expected.is_empty() && !matches!(known, Known::Nothing) && !problems.is_empty() {
            wrong.push(format!("{case}: unexpected {problems:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert_git_transport_uninitialized();
}

/// The configuration both reads report, after putting `arrange`'s file where
/// the configuration is, and what the index stores for it after a refresh.
fn configuration_reads(
    arrange: impl FnOnce(&Path),
) -> (
    manyhands::repository::ConfigurationDto,
    manyhands::repository::RemoteListDto,
    manyhands::repository::ConfigurationDto,
) {
    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    fixture
        .repository
        .remote("publish", "ssh://git@example.invalid/team/repo.git")
        .unwrap();
    let repo = enabled.service.resolve_repository(&fixture.root).unwrap();
    let config = fixture.root.join(".manyhands/config.toml");
    fs::remove_file(&config).unwrap();
    arrange(&config);

    let inspected = enabled
        .service
        .inspect_repository(&fixture.root)
        .unwrap()
        .configuration;
    let remotes = enabled.service.list_remotes_redacted(&repo).unwrap();
    support::items::refresh(&enabled.service, &fixture.root);
    let listed = enabled
        .service
        .list_repositories()
        .unwrap()
        .items
        .remove(0)
        .configuration;
    assert_git_transport_uninitialized();
    (inspected, remotes, listed)
}

/// A configuration that would select `publish` if it were read.
const SELECTING_CONFIGURATION: &str =
    "format_version = 1\nprimary_branch = \"main\"\npublication_remote = \"publish\"\n";

fn assert_invalid_configuration(
    (inspected, remotes, listed): &(
        manyhands::repository::ConfigurationDto,
        manyhands::repository::RemoteListDto,
        manyhands::repository::ConfigurationDto,
    ),
) {
    assert_eq!(inspected.state, ConfigurationState::Invalid);
    assert_eq!(inspected.primary_branch, None);
    assert_eq!(inspected.publication_remote, None);
    assert_eq!(inspected.problems.len(), 1);
    assert_eq!(
        inspected.problems[0].code,
        ProblemCode::MalformedConfiguration
    );
    assert_eq!(
        inspected.problems[0].path.as_deref(),
        Some(".manyhands/config.toml")
    );
    assert_eq!(remotes.items.len(), 1);
    assert!(
        !remotes.items[0].selected_for_publication,
        "a configuration that is not read selects nothing"
    );
    assert!(!serde_json::to_string(inspected).unwrap().contains(SENTINEL));
    assert_eq!(
        inspected, listed,
        "the read and the indexer report the same configuration"
    );
}

#[cfg(unix)]
#[test]
fn a_linked_configuration_is_invalid_and_is_not_followed() {
    let outside = tempfile::tempdir().unwrap();
    let target = outside.path().join("config.toml");
    fs::write(&target, SELECTING_CONFIGURATION).unwrap();

    let reads = configuration_reads(|config| {
        std::os::unix::fs::symlink(&target, config).unwrap();
    });

    assert_invalid_configuration(&reads);
}

#[cfg(unix)]
#[test]
fn a_configuration_directory_that_is_a_link_is_invalid_and_is_not_followed() {
    let outside = tempfile::tempdir().unwrap();
    fs::write(outside.path().join("config.toml"), SELECTING_CONFIGURATION).unwrap();

    let reads = configuration_reads(|config| {
        let directory = config.parent().unwrap();
        fs::remove_dir_all(directory).unwrap();
        std::os::unix::fs::symlink(outside.path(), directory).unwrap();
    });

    assert_invalid_configuration(&reads);
}

#[test]
fn a_configuration_that_is_a_directory_is_invalid() {
    let reads = configuration_reads(|config| fs::create_dir(config).unwrap());

    assert_invalid_configuration(&reads);
}

#[test]
fn a_configuration_that_is_not_text_is_invalid() {
    let reads = configuration_reads(|config| fs::write(config, [0xff, 0xfe, b'\n']).unwrap());

    assert_invalid_configuration(&reads);
}

/// A FIFO with no writer would hold an unguarded read for ever. The indexer
/// is not asked: its own observation of the configuration is not the reads'.
#[cfg(unix)]
#[test]
fn a_configuration_that_is_a_fifo_is_invalid_and_is_never_waited_on() {
    use std::os::unix::ffi::OsStrExt;

    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    let repo = enabled.service.resolve_repository(&fixture.root).unwrap();
    let config = fixture.root.join(".manyhands/config.toml");
    fs::remove_file(&config).unwrap();
    let name = std::ffi::CString::new(config.as_os_str().as_bytes()).unwrap();
    assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);

    let inspected = enabled
        .service
        .inspect_repository(&fixture.root)
        .unwrap()
        .configuration;
    let remotes = enabled.service.list_remotes_redacted(&repo).unwrap();

    assert_eq!(inspected.state, ConfigurationState::Invalid);
    assert_eq!(inspected.problems.len(), 1);
    assert_eq!(
        inspected.problems[0].code,
        ProblemCode::MalformedConfiguration
    );
    assert!(remotes.items.is_empty());
    assert_git_transport_uninitialized();
}

/// The reads take at most 64 KiB of configuration. The indexer has no such
/// bound, so only the two reads are compared here.
#[test]
fn a_configuration_larger_than_the_bound_is_invalid_for_the_reads() {
    const BOUND: usize = 64 * 1024;
    let padded = |length: usize| {
        let mut source = SELECTING_CONFIGURATION.to_owned();
        source.push('#');
        while source.len() < length {
            source.push('x');
        }
        source
    };

    let (at_the_bound, remotes, _) =
        configuration_reads(|config| fs::write(config, padded(BOUND)).unwrap());
    assert_eq!(at_the_bound.state, ConfigurationState::Valid);
    assert!(remotes.items[0].selected_for_publication);

    let (over, remotes, _) =
        configuration_reads(|config| fs::write(config, padded(BOUND + 1)).unwrap());
    assert_eq!(over.state, ConfigurationState::Invalid);
    assert_eq!(over.problems.len(), 1);
    assert_eq!(over.problems[0].code, ProblemCode::MalformedConfiguration);
    assert!(!remotes.items[0].selected_for_publication);
}

/// What `integration` and `forge` hold in a configuration object, as JSON.
fn mode_and_forge(configuration: &manyhands::repository::ConfigurationDto) -> Value {
    let value = serde_json::to_value(configuration).unwrap();
    json!({"integration": value["integration"], "forge": value["forge"]})
}

#[test]
fn inspect_and_list_report_mode_and_forge() {
    let forge_cases = [
        (
            "format_version = 2\nprimary_branch = \"main\"\npublication_remote = \"publish\"\nintegration = \"pull_request\"\n[forge]\nkind = \"bitbucket-cloud\"\n",
            json!({
                "integration": "pull_request",
                "forge": {"kind": "bitbucket-cloud", "web_url": null, "pull_request_url": null},
            }),
        ),
        // Three distinct values: a transposed column shows.
        (
            "format_version = 2\nprimary_branch = \"main\"\npublication_remote = \"publish\"\n[forge]\nkind = \"bitbucket-data-center\"\nweb_url = \"https://git.example.com/bitbucket\"\npull_request_url = \"https://git.example.com/compare?source={source}\"\n",
            json!({
                "integration": "direct",
                "forge": {
                    "kind": "bitbucket-data-center",
                    "web_url": "https://git.example.com/bitbucket",
                    "pull_request_url": "https://git.example.com/compare?source={source}",
                },
            }),
        ),
        (
            SELECTING_CONFIGURATION,
            json!({"integration": "direct", "forge": null}),
        ),
    ];
    for (text, expected) in forge_cases {
        let (inspected, _, listed) = configuration_reads(|config| fs::write(config, text).unwrap());
        assert_eq!(inspected.state, ConfigurationState::Valid, "{text}");
        assert_eq!(mode_and_forge(&inspected), expected, "inspect: {text}");
        assert_eq!(mode_and_forge(&listed), expected, "list: {text}");
    }

    // A configuration that is not valid reports neither.
    let (inspected, _, listed) =
        configuration_reads(|config| fs::write(config, "not = [valid").unwrap());
    let none = json!({"integration": null, "forge": null});
    assert_eq!(mode_and_forge(&inspected), none);
    assert_eq!(mode_and_forge(&listed), none);

    // A valid row stored before the columns existed reads as direct.
    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    let index = rusqlite::Connection::open(enabled.data_directory.path().join("manyhands.sqlite3"))
        .unwrap();
    index
        .execute_batch(
            "DELETE FROM configuration_observations;
             INSERT INTO configuration_observations
                 (repository_id, state, primary_branch, publication_remote)
             SELECT id, 'valid', 'trunk', 'publish' FROM repositories",
        )
        .unwrap();
    let listed = enabled
        .service
        .list_repositories()
        .unwrap()
        .items
        .remove(0)
        .configuration;
    assert_eq!(
        mode_and_forge(&listed),
        json!({"integration": "direct", "forge": null})
    );
    assert_git_transport_uninitialized();
}

#[test]
fn a_missing_configuration_is_missing_for_the_reads() {
    let (inspected, remotes, listed) = configuration_reads(|_| {});

    assert_eq!(inspected.state, ConfigurationState::Missing);
    assert!(inspected.problems.is_empty());
    assert!(!remotes.items[0].selected_for_publication);
    assert_eq!(inspected, listed);
}

#[cfg(unix)]
#[test]
fn a_configuration_that_cannot_be_opened_is_inaccessible() {
    use std::os::unix::fs::PermissionsExt;

    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    let repo = enabled.service.resolve_repository(&fixture.root).unwrap();
    let config = fixture.root.join(".manyhands/config.toml");
    fs::set_permissions(&config, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::read(&config).is_ok() {
        // This user opens what its mode forbids, so nothing can be shown.
        return;
    }

    let error = enabled
        .service
        .inspect_repository(&fixture.root)
        .unwrap_err();
    assert_eq!(error.code(), ResultCode::RepositoryInaccessible);
    assert_eq!(
        error.scope.repository,
        Some(path_string(&fixture.root)),
        "the failure names the repository"
    );
    let error = enabled.service.list_remotes_redacted(&repo).unwrap_err();
    assert_eq!(error.code(), ResultCode::RepositoryInaccessible);
    assert_git_transport_uninitialized();
}

/// Git metadata uses forward slashes on Windows; native path display does
/// not. Preserve UNC roots and leave literal Unix backslashes untouched.
fn git_metadata_path_text(path: &str, windows: bool) -> String {
    if !windows {
        return path.to_owned();
    }
    let path = if let Some(unc) = path.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{unc}")
    } else {
        path.strip_prefix(r"\\?\").unwrap_or(path).to_owned()
    };
    path.replace('\\', "/")
}

#[test]
fn manual_git_metadata_paths_name_the_intended_worktree() {
    let fixture = support::born_repository();
    let outside = tempfile::tempdir().unwrap();
    let linked = outside.path().join("linked");
    linked_worktree(&fixture, "linked", &linked);
    let metadata = fixture.repository.path().join("worktrees/linked/gitdir");
    assert_eq!(git_metadata_path_text(r"\\?\C:\.git", true), "C:/.git");
    assert_eq!(
        git_metadata_path_text(r"\\?\UNC\server\share\.git", true),
        "//server/share/.git"
    );

    // Exercise Git's actual dirname parser on every runner, even when the
    // synthetic Windows paths cannot be opened on the host filesystem.
    for (input, expected) in [
        (r"C:\fixture\fabricated\.git", "C:/fixture/fabricated"),
        (r"C:\fixture/fabricated\.git", "C:/fixture/fabricated"),
        (r"\\?\C:\fixture\fabricated\.git", "C:/fixture/fabricated"),
        (
            r"\\server\share\fabricated\.git",
            "//server/share/fabricated",
        ),
        (
            r"\\?\UNC\server\share\fabricated\.git",
            "//server/share/fabricated",
        ),
        (r"\\?\UNC\server\share\.git", "//server/share/"),
    ] {
        fs::write(
            &metadata,
            format!("{}\n", git_metadata_path_text(input, true)),
        )
        .unwrap();
        assert_eq!(
            fixture.repository.find_worktree("linked").unwrap().path(),
            Path::new(expected),
            "Git must identify the intended directory for {input:?}"
        );
    }
    #[cfg(unix)]
    {
        let literal = outside.path().join(r"literal\backslash");
        fs::create_dir(&literal).unwrap();
        fs::write(
            &metadata,
            format!(
                "{}\n",
                git_metadata_path_text(literal.join(".git").to_str().unwrap(), false)
            ),
        )
        .unwrap();
        assert_eq!(
            canonical(fixture.repository.find_worktree("linked").unwrap().path()),
            canonical(&literal),
            "Unix backslashes must remain literal filename characters"
        );
    }
    assert_git_transport_uninitialized();
}

// A directory can claim a registered repository's Git directory as its
// common directory without that repository ever having made it a worktree.
#[test]
fn a_directory_the_owner_does_not_list_as_a_worktree_is_not_a_repository() {
    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    let outside = tempfile::tempdir().unwrap();
    let fabricated = outside.path().join("fabricated");
    let administrative = outside.path().join("administrative");
    fs::create_dir_all(&fabricated).unwrap();
    fs::create_dir_all(&administrative).unwrap();
    let owner_git = canonical(&fixture.root.join(".git"));
    fs::write(administrative.join("HEAD"), "ref: refs/heads/main\n").unwrap();
    fs::write(
        administrative.join("commondir"),
        format!(
            "{}\n",
            git_metadata_path_text(owner_git.to_str().unwrap(), cfg!(windows))
        ),
    )
    .unwrap();
    fs::write(
        administrative.join("gitdir"),
        format!(
            "{}\n",
            git_metadata_path_text(fabricated.join(".git").to_str().unwrap(), cfg!(windows))
        ),
    )
    .unwrap();
    fs::write(
        fabricated.join(".git"),
        format!(
            "gitdir: {}\n",
            git_metadata_path_text(administrative.to_str().unwrap(), cfg!(windows))
        ),
    )
    .unwrap();
    // Git itself takes the directory for a worktree of the registered
    // repository.
    let opened = Repository::open(&fabricated).unwrap();
    assert!(opened.is_worktree());
    assert_eq!(canonical(opened.commondir()), owner_git);
    assert_eq!(canonical(opened.path()), canonical(&administrative));
    assert_eq!(
        canonical(opened.workdir().unwrap()),
        canonical(&fabricated),
        "Git must identify the intended physical ghost before resolution is tested"
    );
    assert_ne!(canonical(&fabricated), canonical(&fixture.root));

    let linked = outside.path().join("linked");
    linked_worktree(&fixture, "linked", &linked);
    let listed = fixture.repository.worktrees().unwrap();
    assert!(listed.iter().flatten().all(|name| {
        canonical(fixture.repository.find_worktree(name).unwrap().path()) != canonical(&fabricated)
    }));
    let subdirectory = fixture.root.join("nested");
    fs::create_dir(&subdirectory).unwrap();
    let before = support::repository_and_worktree_snapshot(&fixture);
    let git_before = support::repository_git_file_bytes(&fixture);
    let ghost_snapshot = || {
        [&fabricated, &administrative].map(|directory| {
            fs::read_dir(directory)
                .unwrap()
                .map(|entry| {
                    let entry = entry.unwrap();
                    (entry.file_name(), fs::read(entry.path()).unwrap())
                })
                .collect::<BTreeMap<_, _>>()
        })
    };
    let ghost_before = ghost_snapshot();

    let error = enabled.service.resolve_repository(&fabricated).unwrap_err();

    assert_eq!(error.code(), ResultCode::NotRepository);
    assert_eq!(error.scope.repository, Some(path_string(&fabricated)));
    assert_eq!(recovery(&error), json!([]));
    let inspected = enabled.service.inspect_repository(&fabricated).unwrap_err();
    assert_eq!(inspected.code(), ResultCode::NotRepository);
    assert_eq!(inspected.scope.repository, Some(path_string(&fabricated)));
    assert_eq!(recovery(&inspected), json!([]));
    // A worktree the owner made still resolves to it.
    assert_eq!(
        enabled.service.resolve_repository(&linked).unwrap(),
        enabled.service.resolve_repository(&fixture.root).unwrap()
    );
    assert_eq!(
        enabled.service.inspect_repository(&linked).unwrap().root,
        path_string(&fixture.root)
    );
    for error in [
        enabled
            .service
            .resolve_repository(&subdirectory)
            .unwrap_err(),
        enabled
            .service
            .inspect_repository(&subdirectory)
            .unwrap_err(),
    ] {
        assert_eq!(error.code(), ResultCode::NotRepositoryRoot);
        assert_eq!(error.scope.repository, Some(path_string(&fixture.root)));
        assert_eq!(
            recovery(&error),
            json!([{
                "action": "repo.inspect",
                "operation_id": null,
                "arguments": {"root": path_string(&fixture.root)},
            }])
        );
    }
    assert_eq!(support::repository_and_worktree_snapshot(&fixture), before);
    assert_eq!(support::repository_git_file_bytes(&fixture), git_before);
    assert_eq!(ghost_snapshot(), ghost_before);
    assert_git_transport_uninitialized();
}

// With `remote.<name>.vcs` set, Git hands the remote's locations to the
// helper `git-remote-<vcs>` whatever they look like.
#[test]
fn the_locations_of_a_remote_with_a_helper_configured_are_redacted_whole() {
    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    let repo = enabled.service.resolve_repository(&fixture.root).unwrap();
    for name in ["helped", "plain"] {
        fixture
            .repository
            .remote(name, "https://example.invalid/team/repo.git")
            .unwrap();
    }
    fixture
        .repository
        .remote_set_pushurl("helped", Some("/srv/git/push.git"))
        .unwrap();
    fixture
        .repository
        .config()
        .unwrap()
        .set_str("remote.helped.vcs", "foo")
        .unwrap();

    let listed = enabled.service.list_remotes_redacted(&repo).unwrap().items;
    let inspected = enabled
        .service
        .inspect_repository(&fixture.root)
        .unwrap()
        .remotes;

    assert_eq!(listed, inspected);
    assert_eq!(listed.len(), 2);
    assert_eq!(listed[0].name, "helped");
    assert_eq!(listed[0].fetch_location, "[redacted]");
    assert_eq!(listed[0].push_location, "[redacted]");
    assert_eq!(listed[1].name, "plain");
    assert_eq!(
        listed[1].fetch_location,
        "https://example.invalid/team/repo.git"
    );
    assert_eq!(listed[1].push_location, listed[1].fetch_location);
    assert_git_transport_uninitialized();
}
