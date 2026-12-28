use std::{error::Error, io, path::PathBuf};

use serde_json::Value;

use super::*;
use crate::{
    repository::{keys::KeyMaterialAction, validation_code_name},
    results::Outcome,
};

const SENTINEL: &str = "SENTINEL-7f3a";

fn serialized(error: &ReadError) -> String {
    serde_json::to_string(&error.to_envelope::<Value>("item show")).unwrap()
}

#[test]
fn repository_error_kinds_map_to_pinned_codes() {
    let cases = [
        (RepositoryErrorKind::InvalidPath, ResultCode::InvalidPath),
        (
            RepositoryErrorKind::InaccessibleRepository,
            ResultCode::RepositoryInaccessible,
        ),
        (
            RepositoryErrorKind::NotRepository,
            ResultCode::NotRepository,
        ),
        (
            RepositoryErrorKind::BareRepository,
            ResultCode::BareRepository,
        ),
        (
            RepositoryErrorKind::RepositoryNotRegistered,
            ResultCode::RepositoryNotRegistered,
        ),
        (
            RepositoryErrorKind::RepositoryNotEnabled,
            ResultCode::RepositoryNotRegistered,
        ),
        (
            RepositoryErrorKind::IndexUnavailable,
            ResultCode::IndexUnavailable,
        ),
        (RepositoryErrorKind::RepositoryBusy, ResultCode::Busy),
        (RepositoryErrorKind::Io, ResultCode::InternalError),
        (RepositoryErrorKind::Sqlite, ResultCode::InternalError),
        (RepositoryErrorKind::Git, ResultCode::InternalError),
        (RepositoryErrorKind::TicketClosed, ResultCode::TicketClosed),
        // Kinds no read produces are internal, never a guess.
        (
            RepositoryErrorKind::DirtyWorktree,
            ResultCode::InternalError,
        ),
        (
            RepositoryErrorKind::SharedKeyRegistryUnavailable,
            ResultCode::InternalError,
        ),
        (
            RepositoryErrorKind::RecoveryRequired,
            ResultCode::InternalError,
        ),
    ];
    for (kind, code) in cases {
        assert_eq!(repository_error_code(kind), code, "{kind:?}");
        let error = ReadError::from(RepositoryError::new(
            RepositoryOperation::Read,
            None,
            kind,
            "unused",
        ));
        assert_eq!(error.code(), code, "{kind:?}");
    }
}

#[test]
fn key_material_error_kinds_map_to_pinned_codes() {
    let cases = [
        (KeyMaterialErrorKind::Busy, ResultCode::Busy),
        (KeyMaterialErrorKind::NotRegistered, ResultCode::KeyNotFound),
        (
            KeyMaterialErrorKind::RegistryUnavailable,
            ResultCode::InternalError,
        ),
        (
            KeyMaterialErrorKind::SourceUnreadable,
            ResultCode::InternalError,
        ),
        (
            KeyMaterialErrorKind::UnlockFailed,
            ResultCode::InternalError,
        ),
    ];
    for (kind, code) in cases {
        assert_eq!(key_material_error_code(kind), code, "{kind:?}");
        let error = ReadError::from(KeyMaterialError {
            operation: KeyMaterialAction::ListRecovery,
            key_id: None,
            operation_id: None,
            kind,
        });
        assert_eq!(error.code(), code, "{kind:?}");
        assert!(error.source().is_some());
    }
}

#[test]
fn ssh_transport_error_kinds_are_internal() {
    for kind in [
        SshTransportErrorKind::ConfigurationInvalid,
        SshTransportErrorKind::NoSelectedKey,
        SshTransportErrorKind::KeyMissing,
        SshTransportErrorKind::HostTrustChanged,
        SshTransportErrorKind::RegistryUnavailable,
        SshTransportErrorKind::RuntimeUninitialized,
        SshTransportErrorKind::RemoteUnavailable,
    ] {
        assert_eq!(
            ssh_transport_error_code(&kind),
            ResultCode::InternalError,
            "{kind:?}"
        );
        let error = ReadError::from(kind);
        assert_eq!(error.code(), ResultCode::InternalError);
        assert!(error.source().is_none());
    }
}

const VALIDATION_CODES: [canonical::ValidationCode; 12] = [
    canonical::ValidationCode::InvalidPath,
    canonical::ValidationCode::MissingFrontMatter,
    canonical::ValidationCode::MalformedFrontMatter,
    canonical::ValidationCode::MalformedConfiguration,
    canonical::ValidationCode::MissingField,
    canonical::ValidationCode::InvalidField,
    canonical::ValidationCode::KindPathMismatch,
    canonical::ValidationCode::DuplicateId,
    canonical::ValidationCode::MissingCommentItem,
    canonical::ValidationCode::MissingParent,
    canonical::ValidationCode::CrossItemParent,
    canonical::ValidationCode::CommentCycle,
];

#[test]
fn caller_input_errors_are_named_constructors_not_a_conversion() {
    assert_eq!(ReadError::invalid_id().code(), ResultCode::InvalidId);
    assert_eq!(ReadError::invalid_path().code(), ResultCode::InvalidPath);
    for error in [ReadError::invalid_id(), ReadError::invalid_path()] {
        assert!(error.source().is_none());
        assert!(error.recovery.is_empty());
        assert_eq!(error.scope, Scope::default());
    }
}

#[test]
fn a_read_error_cannot_carry_the_ok_code() {
    assert_eq!(failure_code(ResultCode::Ok), ResultCode::InternalError);
    for code in ResultCode::ALL {
        if code != ResultCode::Ok {
            assert_eq!(failure_code(code), code);
            assert_eq!(ReadError::new(code).code(), code);
        }
    }
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "a read error cannot carry the ok code")]
fn constructing_a_read_error_with_the_ok_code_is_caught_in_debug_builds() {
    let _ = ReadError::new(ResultCode::Ok);
}

#[test]
fn every_validation_code_is_stored_under_a_string_the_registry_maps_back() {
    for code in VALIDATION_CODES {
        let stored = validation_code_name(code.clone());
        let problem = ProblemCode::from(&code);
        assert_eq!(ProblemCode::from_stored(stored), problem, "{stored}");
        assert_eq!(problem.as_str(), stored.replace('-', "_"));
    }
}

#[test]
fn problems_serialize_guidance_from_the_registry() {
    for code in ProblemCode::ALL {
        let problem = ProblemDto {
            code,
            path: Some("docs/a.md".to_owned()),
            target_id: Some("01ARZ3NDEKTSV4RRFFQ69G5FAV".to_owned()),
            reason: None,
        };
        assert_eq!(
            serde_json::to_value(&problem).unwrap(),
            serde_json::json!({
                "code": code.as_str(),
                "path": "docs/a.md",
                "target_id": "01ARZ3NDEKTSV4RRFFQ69G5FAV",
                "guidance": code.guidance(),
            })
        );
    }
    let stored = ProblemDto {
        code: ProblemCode::from_stored("some-later-code"),
        path: None,
        target_id: None,
        reason: None,
    };
    assert_eq!(
        serde_json::to_value(&stored).unwrap(),
        serde_json::json!({
            "code": "unknown_problem",
            "path": null,
            "target_id": null,
            "guidance": ProblemCode::UnknownProblem.guidance(),
        })
    );
}

#[test]
fn a_read_error_never_shows_what_the_repository_error_carried() {
    let root = PathBuf::from(format!("/work/{SENTINEL}/repository"));
    let with_source = RepositoryError::with_source(
        RepositoryOperation::Read,
        Some(root.clone()),
        RepositoryErrorKind::Io,
        io::Error::other(format!("backend said {SENTINEL}")),
    );
    let with_message = RepositoryError::new(
        RepositoryOperation::Read,
        Some(root),
        RepositoryErrorKind::RepositoryNotRegistered,
        format!("message with {SENTINEL}"),
    );
    // The planted text is really there, so the scan below can fail.
    assert!(with_source.to_string().contains(SENTINEL));
    assert!(with_message.to_string().contains(SENTINEL));

    for (repository_error, code) in [
        (with_source, ResultCode::InternalError),
        (with_message, ResultCode::RepositoryNotRegistered),
    ] {
        let error = ReadError::from(repository_error);

        assert_eq!(error.code(), code);
        assert_eq!(error.to_string(), code.message());
        assert!(!format!("{error:?}").contains(SENTINEL));
        assert!(!serialized(&error).contains(SENTINEL));
        // The source is kept for a front end that logs in process.
        let source = error.source().unwrap();
        assert!(source.to_string().contains(SENTINEL));
    }
}

#[test]
fn a_read_error_becomes_a_failure_envelope_with_its_scope_and_recovery() {
    let scope = Scope {
        repository: Some("/work/repository".to_owned()),
        ..Scope::default()
    };
    let error = ReadError::new(ResultCode::IndexUnavailable).with_scope(scope.clone());
    let envelope = error.to_envelope::<Value>("item list");

    assert_eq!(envelope.command, "item list");
    assert_eq!(envelope.outcome, Outcome::Blocked);
    assert_eq!(envelope.code, ResultCode::IndexUnavailable);
    assert_eq!(envelope.message, ResultCode::IndexUnavailable.message());
    assert_eq!(envelope.scope, scope);
    assert_eq!(envelope.data, None);
    assert_eq!(
        serde_json::to_value(&envelope.recovery).unwrap(),
        serde_json::json!([{"action": "index.rebuild", "operation_id": null, "arguments": {}}])
    );
    assert!(ReadError::new(ResultCode::Busy).recovery.is_empty());
}

#[test]
fn a_sqlite_failure_maps_the_same_way_raw_or_wrapped() {
    let failure = |code| rusqlite::Error::SqliteFailure(rusqlite::ffi::Error::new(code), None);
    for (sqlite, code) in [
        (rusqlite::ffi::SQLITE_BUSY, ResultCode::Busy),
        (rusqlite::ffi::SQLITE_LOCKED, ResultCode::Busy),
        (rusqlite::ffi::SQLITE_NOTADB, ResultCode::IndexUnavailable),
        (rusqlite::ffi::SQLITE_CORRUPT, ResultCode::IndexUnavailable),
        (rusqlite::ffi::SQLITE_CANTOPEN, ResultCode::IndexUnavailable),
        (rusqlite::ffi::SQLITE_READONLY, ResultCode::InternalError),
    ] {
        let raw = ReadError::from(failure(sqlite));
        let wrapped = ReadError::from(RepositoryError::sqlite(failure(sqlite)));

        assert_eq!(raw.code(), code, "{sqlite}");
        assert_eq!(wrapped.code(), code, "{sqlite}");
        assert_eq!(raw.recovery, wrapped.recovery, "{sqlite}");
        assert_eq!(
            raw.recovery.len(),
            usize::from(code == ResultCode::IndexUnavailable)
        );
    }
    // Only the `Sqlite` kind is read through its source.
    let other_kind = RepositoryError::with_source(
        RepositoryOperation::Read,
        None,
        RepositoryErrorKind::Io,
        failure(rusqlite::ffi::SQLITE_NOTADB),
    );
    assert_eq!(
        ReadError::from(other_kind).code(),
        ResultCode::InternalError
    );
    assert_eq!(
        ReadError::from(rusqlite::Error::QueryReturnedNoRows).code(),
        ResultCode::InternalError
    );
}

#[test]
fn every_identity_level_has_its_contract_name() {
    use git2::ConfigLevel;

    let cases = [
        (ConfigLevel::Local, IdentitySource::Repository, "repository"),
        (ConfigLevel::Global, IdentitySource::Global, "global"),
        (ConfigLevel::XDG, IdentitySource::Xdg, "xdg"),
        (ConfigLevel::System, IdentitySource::System, "system"),
        (
            ConfigLevel::ProgramData,
            IdentitySource::ProgramData,
            "program_data",
        ),
        (ConfigLevel::App, IdentitySource::Application, "application"),
    ];
    for (level, source, name) in cases {
        assert_eq!(admin::identity_source(level), Some(source), "{level:?}");
        assert_eq!(source.as_str(), name);
    }
    // Levels identity resolution does not read are never named, and `none`
    // is kept for an identity that was not found.
    assert_eq!(admin::identity_source(ConfigLevel::Worktree), None);
    assert_eq!(admin::identity_source(ConfigLevel::Highest), None);
    assert_eq!(IdentitySource::ALL.len(), cases.len() + 1);
    assert_eq!(IdentitySource::None.as_str(), "none");
}

#[test]
fn a_failure_at_a_root_names_it_in_scope_and_in_the_rebuild_only() {
    let root = Path::new("/work/repository");
    let rebuild = serde_json::json!([{
        "action": "index.rebuild",
        "operation_id": null,
        "arguments": {"root": "/work/repository"},
    }]);

    let unavailable = resolve::at_root(ReadError::new(ResultCode::IndexUnavailable), root);
    assert_eq!(
        unavailable.scope.repository.as_deref(),
        Some("/work/repository")
    );
    assert_eq!(
        serde_json::to_value(&unavailable.recovery).unwrap(),
        rebuild
    );

    for code in ResultCode::ALL {
        if matches!(code, ResultCode::Ok | ResultCode::IndexUnavailable) {
            continue;
        }
        let error = resolve::at_root(ReadError::new(code), root);
        assert_eq!(error.code(), code);
        assert_eq!(error.scope.repository.as_deref(), Some("/work/repository"));
        assert!(error.recovery.is_empty(), "{code:?}");
    }

    // A scope the failure already names is the more exact one.
    let named = ReadError::new(ResultCode::Busy).with_scope(Scope {
        repository: Some("/work/other".to_owned()),
        item_id: Some("01ARZ3NDEKTSV4RRFFQ69G5FAV".to_owned()),
        ..Scope::default()
    });
    let named = resolve::at_root(named, root);
    assert_eq!(named.scope.repository.as_deref(), Some("/work/other"));
    assert_eq!(
        named.scope.item_id.as_deref(),
        Some("01ARZ3NDEKTSV4RRFFQ69G5FAV")
    );
}

#[cfg(unix)]
#[test]
fn a_root_that_is_not_utf8_is_left_out_instead_of_being_converted() {
    use std::os::unix::ffi::OsStrExt;

    let root = Path::new(std::ffi::OsStr::from_bytes(b"/work/\xff"));
    let error = resolve::at_root(ReadError::new(ResultCode::IndexUnavailable), root);

    assert_eq!(error.scope.repository, None);
    assert_eq!(
        serde_json::to_value(&error.recovery).unwrap(),
        serde_json::json!([{"action": "index.rebuild", "operation_id": null, "arguments": {}}])
    );
}

#[test]
fn a_stored_configuration_this_build_cannot_read_is_invalid_not_valid() {
    let unknown = |configuration: ConfigurationDto| {
        assert_eq!(configuration.state, ConfigurationState::Invalid);
        assert_eq!(configuration.primary_branch, None);
        assert_eq!(configuration.publication_remote, None);
        assert_eq!(
            configuration.problems,
            [ProblemDto {
                code: ProblemCode::UnknownProblem,
                path: Some(".manyhands/config.toml".to_owned()),
                target_id: None,
                reason: None,
            }]
        );
    };

    unknown(admin::stored_configuration(
        Some("some-later-state"),
        Some("main".to_owned()),
        Some("origin".to_owned()),
        None,
        admin::StoredMode::default(),
    ));
    // Valid without a primary branch is not a configuration.
    unknown(admin::stored_configuration(
        Some("valid"),
        None,
        Some("origin".to_owned()),
        None,
        admin::StoredMode::default(),
    ));
    unknown(admin::stored_configuration(
        Some("invalid"),
        None,
        None,
        Some("some-later-code"),
        admin::StoredMode::default(),
    ));
    unknown(admin::stored_configuration(
        Some("invalid"),
        None,
        None,
        None,
        admin::StoredMode::default(),
    ));
}

// A valid row's mode and forge read as stored; one stored before the
// columns existed holds a null mode and reads as direct, with no forge.
#[test]
fn a_valid_stored_configuration_reads_its_mode_and_forge() {
    let text = |value: &str| Some(value.to_owned());
    let template = "https://git.example.com/compare?source={source}";
    let cases = [
        (admin::StoredMode::default(), ("direct", None)),
        (
            admin::StoredMode {
                forge_kind: text("github"),
                ..admin::StoredMode::default()
            },
            ("direct", None),
        ),
        (
            admin::StoredMode {
                integration: text("direct"),
                ..admin::StoredMode::default()
            },
            ("direct", None),
        ),
        (
            admin::StoredMode {
                integration: text("pull_request"),
                forge_kind: text("bitbucket-cloud"),
                ..admin::StoredMode::default()
            },
            ("pull_request", Some((text("bitbucket-cloud"), None, None))),
        ),
        (
            admin::StoredMode {
                integration: text("direct"),
                forge_pull_request_url: text(template),
                ..admin::StoredMode::default()
            },
            ("direct", Some((None, None, text(template)))),
        ),
        (
            admin::StoredMode {
                integration: text("pull_request"),
                forge_kind: text("bitbucket-data-center"),
                forge_web_url: text("https://git.example.com"),
                forge_pull_request_url: text(template),
            },
            (
                "pull_request",
                Some((
                    text("bitbucket-data-center"),
                    text("https://git.example.com"),
                    text(template),
                )),
            ),
        ),
    ];

    for (index, (stored, (integration, forge))) in cases.into_iter().enumerate() {
        assert_eq!(
            stored.read(),
            (integration.to_owned(), forge),
            "case {index}"
        );
    }
}

// A mode or forge kind this build does not know, written by a later one,
// reads as null, so the object satisfies the schema's enumerations; the
// forge's other parts are kept in their own places.
#[test]
fn a_stored_mode_or_forge_kind_this_build_does_not_know_reads_as_null() {
    let text = |value: &str| Some(value.to_owned());
    let read = |stored| {
        let configuration =
            admin::stored_configuration(Some("valid"), text("main"), text("origin"), None, stored);
        (configuration.integration, configuration.forge)
    };

    let (integration, forge) = read(admin::StoredMode {
        integration: text("squash_request"),
        forge_kind: text("sourcehut"),
        forge_web_url: text("https://git.example.com"),
        forge_pull_request_url: text("https://git.example.com/pr?source={source}"),
    });
    assert_eq!(integration, None);
    assert_eq!(
        forge,
        Some(ForgeDto {
            kind: None,
            web_url: text("https://git.example.com"),
            pull_request_url: text("https://git.example.com/pr?source={source}"),
        })
    );

    let (integration, forge) = read(admin::StoredMode {
        integration: text("pull_request"),
        forge_kind: text("gitlab"),
        forge_web_url: text("https://git.example.com"),
        forge_pull_request_url: None,
    });
    assert_eq!(integration, text("pull_request"));
    assert_eq!(
        forge,
        Some(ForgeDto {
            kind: text("gitlab"),
            web_url: text("https://git.example.com"),
            pull_request_url: None,
        })
    );
}

use crate::{
    canonical::ItemId,
    repository::{
        CommitIdentity, EnableRepositoryRequest, OperationId, REGISTRY_FILE,
        mutation::RequestId,
        open_registry,
        setup::record::{self, SetupKind, SetupRecord, SetupState},
    },
};
use git2::Oid;

const SETUP: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAV";
const REQUEST: &str = "01BX5ZZKBKACTAV9WEVGEMMVRZ";
const FETCH: &str = "git@github.com:acme/widgets.git";
const CONFIGURATION: &str = "format_version = 2\nprimary_branch = \"main\"\npublication_remote = \"origin\"\nintegration = \"pull_request\"\n\n[forge]\nkind = \"github\"\n";

fn oid_of(digit: char) -> Oid {
    Oid::from_str(&digit.to_string().repeat(40)).unwrap()
}

struct SetupFixture {
    service: RepositoryService,
    data: tempfile::TempDir,
    root: std::path::PathBuf,
    _directory: tempfile::TempDir,
}

impl SetupFixture {
    fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().canonicalize().unwrap();
        let data = tempfile::tempdir().unwrap();
        let service = RepositoryService::open_at(data.path()).unwrap();
        let mut options = git2::RepositoryInitOptions::new();
        options.initial_head("main");
        let git = git2::Repository::init_opts(&root, &options).unwrap();
        git.remote("origin", FETCH).unwrap();
        drop(git);
        service
            .enable(EnableRepositoryRequest {
                root: root.clone(),
                primary_branch: "main".into(),
                identity: Some(CommitIdentity {
                    name: "Setup Test".into(),
                    email: "setup@example.invalid".into(),
                }),
                operation_id: OperationId::new(),
            })
            .unwrap();
        Self {
            service,
            data,
            root,
            _directory: directory,
        }
    }

    fn db(&self) -> Connection {
        open_registry(&self.data.path().join(REGISTRY_FILE), &mut |_| {}).unwrap()
    }

    fn registration(&self) -> i64 {
        self.db()
            .query_row("SELECT id FROM repositories", [], |row| row.get(0))
            .unwrap()
    }

    fn set(&self, kind: SetupKind, published: bool) {
        let oid = |digit: char| Oid::from_str(&digit.to_string().repeat(40)).unwrap();
        let id = self.registration();
        let mut db = self.db();
        let tx = db.transaction().unwrap();
        record::delete(&tx, id).unwrap();
        record::insert(
            &tx,
            id,
            &SetupRecord {
                setup_id: SETUP.parse::<ItemId>().unwrap(),
                kind,
                remote_name: "origin".into(),
                primary_branch: "main".into(),
                endpoint_digest: [7; 32],
                configuration: CONFIGURATION.as_bytes().to_vec(),
                base_configuration_oid: (kind == SetupKind::Change).then(|| oid('a')),
                base_oid: published.then(|| oid('b')),
                commit_oid: published.then(|| oid('c')),
                published_oid: published.then(|| oid('c')),
                request_id: RequestId::parse(REQUEST).unwrap(),
                created_at: 1_700_000_000,
            },
        )
        .unwrap();
        tx.commit().unwrap();
    }

    /// The local primary's configuration blob.
    fn primary_blob(&self) -> Oid {
        let git = git2::Repository::open(&self.root).unwrap();
        let tree = git.revparse_single("refs/heads/main^{tree}").unwrap();
        tree.as_tree()
            .unwrap()
            .get_path(std::path::Path::new(crate::canonical::CONFIG_PATH))
            .unwrap()
            .id()
    }

    /// Moves the local primary to a commit that holds no configuration,
    /// as it is while a setup waits to merge.
    fn unmerge(&self) {
        let git = git2::Repository::open(&self.root).unwrap();
        let empty = git.treebuilder(None).unwrap().write().unwrap();
        let empty = git.find_tree(empty).unwrap();
        let signature = git2::Signature::now("Setup Test", "setup@example.invalid").unwrap();
        let commit = git
            .commit(None, &signature, &signature, "unmerged", &empty, &[])
            .unwrap();
        git.reference("refs/heads/main", commit, true, "unmerge")
            .unwrap();
    }

    /// A change record whose base is `base`.
    fn set_change_base(&self, base: Oid) {
        self.set(SetupKind::Change, false);
        self.db()
            .execute(
                "UPDATE repository_setups SET base_configuration_oid = ?1",
                [base.to_string()],
            )
            .unwrap();
    }

    /// The configuration blob the index holds for the registration, as the
    /// primary's observation (an index refresh) leaves it.
    fn index_shows(&self, blob: Option<Oid>) {
        self.db()
            .execute(
                "UPDATE repositories SET config_blob_oid = ?1",
                [blob.map(|oid| oid.to_string())],
            )
            .unwrap();
    }

    fn setups(&self) -> (Option<RepositorySetupDto>, Option<RepositorySetupDto>) {
        let listed = self.service.list_repositories().unwrap();
        assert_eq!(listed.items.len(), 1);
        let inspected = self.service.inspect_repository(&self.root).unwrap();
        (listed.items[0].setup.clone(), inspected.setup)
    }
}

#[test]
fn inspect_and_list_report_a_pending_setup() {
    let f = SetupFixture::new();
    f.unmerge();
    // The index still shows what it showed before the setup: no
    // configuration for a first-time setup.
    f.index_shows(None);
    assert_eq!(f.setups(), (None, None));
    assert_eq!(
        [SetupKind::Enable, SetupKind::Change].map(SetupKind::as_str),
        ["enable", "change"]
    );

    let branch = format!("manyhands/setup/{SETUP}");
    let expected = |kind: &str, state: &str, url: Option<String>| RepositorySetupDto {
        id: SETUP.into(),
        kind: kind.into(),
        state: state.into(),
        request_id: REQUEST.into(),
        branch: branch.clone(),
        remote: "origin".into(),
        integration: "pull_request".into(),
        pull_request: PullRequestDto {
            source: branch.clone(),
            target: "main".into(),
            forge: Some("github".into()),
            url,
        },
    };
    let link = format!("https://github.com/acme/widgets/compare/main...{branch}?expand=1");

    // `repo list` reads the index and the record only: the forge is
    // named by the configuration, but its address needs the remote's
    // URL, so the link has none. `repo inspect` has the full link.
    f.set(SetupKind::Enable, false);
    assert_eq!(
        f.setups(),
        (
            Some(expected("enable", "recorded", None)),
            Some(expected("enable", "recorded", Some(link.clone()))),
        )
    );
    // A change begins from the blob the index shows.
    f.index_shows(Some(oid_of('a')));
    f.set(SetupKind::Change, true);
    assert_eq!(
        f.setups(),
        (
            Some(expected("change", "published", None)),
            Some(expected("change", "published", Some(link))),
        )
    );
    assert_eq!(
        [SetupState::Recorded, SetupState::Published].map(SetupState::as_str),
        ["recorded", "published"]
    );
}

// A setup the local primary already holds is complete: `repo inspect`, which
// reads the primary, reports none. `repo list` reads the index only: it reads
// a setup as none once the registration's `config_blob_oid` shows it, which
// the primary's observation (an index refresh) writes, and shows it until
// then (design K-16).
#[test]
fn inspect_reads_a_complete_setup_as_none() {
    let f = SetupFixture::new();
    let blob = f.primary_blob();

    // The fixture's primary holds a valid configuration naming `main`.
    f.set(SetupKind::Enable, false);
    f.index_shows(None);
    let (listed, inspected) = f.setups();
    assert_eq!(inspected, None);
    assert!(listed.is_some(), "the list lags until the next refresh");
    // The refresh shows the configuration: the first-time setup is complete.
    f.index_shows(Some(blob));
    let (listed, inspected) = f.setups();
    assert_eq!((listed, inspected), (None, None));

    // A change is complete once the primary's blob is not the base.
    f.set(SetupKind::Change, false);
    f.index_shows(Some(oid_of('a')));
    let (listed, inspected) = f.setups();
    assert_eq!(inspected, None);
    assert!(listed.is_some(), "the index still shows the base blob");
    f.index_shows(Some(blob));
    assert_eq!(f.setups(), (None, None));
    // An index with no blob shows no configuration at all.
    f.index_shows(None);
    assert!(f.setups().0.is_some());

    // A change whose base is still the primary's blob is pending, and so is
    // any setup of a primary that holds no configuration.
    f.set_change_base(blob);
    f.index_shows(Some(blob));
    let (listed, inspected) = f.setups();
    assert!(listed.is_some() && inspected.is_some());
    f.unmerge();
    f.set(SetupKind::Enable, false);
    assert!(f.setups().1.is_some());
}

// A setup the registry holds but this build cannot read does not refuse the
// reads: `repo inspect` answers for the repository whatever is wrong, and
// `repo list` never fails for one repository's content.
#[test]
fn an_unreadable_setup_degrades_the_reads() {
    for (column, value) in [
        // Configuration bytes that are not a configuration.
        ("configuration", rusqlite::types::Value::Blob(vec![0xff])),
        // An ID that is not a ULID (`U` is not in the alphabet).
        ("setup_id", rusqlite::types::Value::Text("U".repeat(26))),
    ] {
        let f = SetupFixture::new();
        f.set(SetupKind::Enable, false);
        f.db()
            .execute(
                &format!("UPDATE repository_setups SET {column} = ?1"),
                [value],
            )
            .unwrap();
        // A second repository, which lists as usual.
        let other = tempfile::tempdir().unwrap();
        let other_root = other.path().canonicalize().unwrap();
        let mut options = git2::RepositoryInitOptions::new();
        options.initial_head("main");
        drop(git2::Repository::init_opts(&other_root, &options).unwrap());
        f.service
            .enable(EnableRepositoryRequest {
                root: other_root.clone(),
                primary_branch: "main".into(),
                identity: Some(CommitIdentity {
                    name: "Setup Test".into(),
                    email: "setup@example.invalid".into(),
                }),
                operation_id: OperationId::new(),
            })
            .unwrap();

        let unreadable = |problems: &[ProblemDto]| {
            problems
                .iter()
                .filter(|problem| problem.code == ProblemCode::SetupUnreadable)
                .count()
        };
        let inspected = f.service.inspect_repository(&f.root).unwrap();
        assert_eq!(inspected.setup, None, "{column}");
        assert_eq!(unreadable(&inspected.configuration.problems), 1, "{column}");

        let listed = f.service.list_repositories().unwrap();
        assert_eq!(listed.items.len(), 2, "{column}");
        for item in &listed.items {
            assert_eq!(item.setup, None, "{column}");
            let broken = Path::new(&item.root) == f.root;
            assert_eq!(
                unreadable(&item.configuration.problems),
                usize::from(broken),
                "{column}: {}",
                item.root
            );
        }
    }
}

/// The rows Table A of the fast-writes design names, through the one rule
/// the reads and the index store's check share.
#[test]
fn presentation_applies_table_a_to_each_kind_of_row() {
    const OWN: &str = "01OWN";
    const OTHER: &str = "01OTHER";
    let contexts = [
        ("primary", None),
        ("active", Some(OWN)),
        ("invalid", Some("01BAD")),
    ];
    let own_ticket = format!(".manyhands/tickets/{OWN}/ticket.md");
    let own_comment = format!(".manyhands/comments/{OWN}/01C.md");
    let other_ticket = format!(".manyhands/tickets/{OTHER}/ticket.md");
    // (name, item contexts presented, kind, in the primary, path, placement)
    let problems = [
        (
            "the primary's, in the item's own worktree",
            true,
            "primary",
            true,
            own_ticket.as_str(),
            ProblemPlacement::Hidden,
        ),
        (
            "the primary's, in the item's comments",
            true,
            "primary",
            true,
            own_comment.as_str(),
            ProblemPlacement::Hidden,
        ),
        (
            "the primary's, in an item that has no worktree",
            true,
            "primary",
            true,
            other_ticket.as_str(),
            ProblemPlacement::Own,
        ),
        (
            "the primary's, about no path",
            true,
            "primary",
            true,
            "",
            ProblemPlacement::Own,
        ),
        (
            "the item context's own",
            true,
            "active",
            false,
            own_ticket.as_str(),
            ProblemPlacement::Own,
        ),
        (
            "an item context's, while none is presented",
            false,
            "active",
            false,
            own_ticket.as_str(),
            ProblemPlacement::Hidden,
        ),
        (
            "the primary's, while no item context is presented",
            false,
            "primary",
            true,
            own_ticket.as_str(),
            ProblemPlacement::Own,
        ),
        (
            "an invalid item worktree's",
            true,
            "invalid",
            false,
            "ticket.md",
            ProblemPlacement::Primary,
        ),
    ];
    for (name, item_contexts, kind, in_primary, path, expected) in problems {
        let presentation = Presentation::new(item_contexts, contexts);
        let path = (!path.is_empty()).then_some(path);
        assert_eq!(
            presentation.place_problem(kind, in_primary, path),
            expected,
            "{name}"
        );
    }

    // Items: a context's presentation, and which of the primary's copies an
    // item context's hides.
    for (item_contexts, own_context, other_context, hides_own) in
        [(true, true, false, true), (false, false, false, false)]
    {
        let presentation = Presentation::new(item_contexts, contexts);
        assert!(presentation.presents_context("primary"));
        assert_eq!(presentation.presents_context("active"), own_context);
        assert_eq!(presentation.presents_context("invalid"), other_context);
        assert_eq!(presentation.hides_primary_item(OWN), hides_own);
        assert!(!presentation.hides_primary_item(OTHER));
    }
}
