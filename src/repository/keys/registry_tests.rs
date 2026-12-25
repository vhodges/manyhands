//! What the key verbs open: a registry this service migrated already is
//! opened as it is, and one whose file or schema changed is migrated again.
use std::fs;

use crate::repository::{
    KeyReadiness, REGISTRY_FILE, RepositoryService, discovery::migrations_for_testing,
};

#[test]
fn key_listing_after_open_runs_no_migration() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    // Registry open's own migration ran before this count begins.
    let before = migrations_for_testing();
    for _ in 0..3 {
        assert!(service.list_shared_keys().unwrap().is_empty());
    }
    assert_eq!(migrations_for_testing() - before, 0);
}

#[test]
fn a_replaced_registry_file_migrates_again() {
    for change in ["replaced file", "changed schema"] {
        let data = tempfile::tempdir().unwrap();
        let registry = data.path().join(REGISTRY_FILE);
        let service = RepositoryService::open_at(data.path()).unwrap();
        service.list_shared_keys().unwrap();
        let before = migrations_for_testing();
        match change {
            // The same contents under a new file: its identity differs.
            "replaced file" => {
                let copy = data.path().join("replacement.sqlite3");
                rusqlite::Connection::open(&registry)
                    .unwrap()
                    .execute("VACUUM INTO ?1", [copy.to_str().unwrap()])
                    .unwrap();
                for suffix in ["-wal", "-shm"] {
                    let _ = fs::remove_file(data.path().join(format!("{REGISTRY_FILE}{suffix}")));
                }
                fs::rename(&copy, &registry).unwrap();
            }
            // The same file with a schema another connection changed.
            _ => rusqlite::Connection::open(&registry)
                .unwrap()
                .execute_batch("CREATE TABLE unrelated_fixture(value)")
                .unwrap(),
        }
        assert!(service.list_shared_keys().unwrap().is_empty(), "{change}");
        assert_eq!(migrations_for_testing() - before, 1, "{change}");
        service.list_shared_keys().unwrap();
        assert_eq!(migrations_for_testing() - before, 1, "{change}");
    }
}

/// The open's memo is of the schema its migration left, taken before its
/// audits: a change of the schema committed by another build while they
/// run is not read as one this service migrated, and the next call that
/// opens the registry migrates it, once.
#[test]
fn a_schema_changed_during_the_open_s_audits_migrates_again() {
    let data = tempfile::tempdir().unwrap();
    let registry = data.path().join(REGISTRY_FILE);
    // A first open makes the registry.
    RepositoryService::open_at(data.path()).unwrap();
    crate::repository::set_registry_open_hook_for_testing(move |path| {
        assert_eq!(path, registry);
        rusqlite::Connection::open(path)
            .unwrap()
            .execute_batch("CREATE TABLE unrelated_fixture(value)")
            .unwrap();
    });
    let service = RepositoryService::open_at(data.path()).unwrap();
    let before = migrations_for_testing();
    assert!(service.list_shared_keys().unwrap().is_empty());
    assert_eq!(migrations_for_testing() - before, 1);
    service.list_shared_keys().unwrap();
    assert_eq!(migrations_for_testing() - before, 1);
}

mod readiness {
    use std::path::{Path, PathBuf};

    use ssh_key::{Algorithm, LineEnding, PrivateKey, rand_core::OsRng};

    use crate::repository::{
        KeyReadiness, RegisterSharedKeyOutcome, RegisterSharedKeyRequest, RepositoryService,
        SharedKeyOwnership,
    };

    pub(super) enum Key {
        /// No key is registered.
        NoneRegistered,
        /// A key is registered and none is selected.
        NotSelected,
        /// An unencrypted key, selected, whose file is removed afterwards.
        RemovedAfterRegistration,
        /// Selected while its file was missing; the file exists by the check.
        WrittenAfterRegistration,
        Unencrypted,
        Encrypted,
    }

    pub(super) fn selected_readiness(
        key: &Key,
        agent_socket: impl FnOnce(&PrivateKey) -> Option<PathBuf>,
    ) -> KeyReadiness {
        let data = tempfile::tempdir().unwrap();
        let service = RepositoryService::open_at(data.path()).unwrap();
        let plain = PrivateKey::random(&mut OsRng, Algorithm::Ed25519).unwrap();
        let text = |key: &PrivateKey| key.to_openssh(LineEnding::LF).unwrap().to_string();
        let path = data.path().join("key");
        let service = match key {
            Key::NoneRegistered => service,
            Key::NotSelected | Key::Unencrypted | Key::RemovedAfterRegistration => {
                std::fs::write(&path, text(&plain)).unwrap();
                register(&service, &path, !matches!(key, Key::NotSelected));
                service
            }
            Key::WrittenAfterRegistration => {
                register(&service, &path, true);
                std::fs::write(&path, text(&plain)).unwrap();
                service
            }
            Key::Encrypted => {
                let encrypted = plain.encrypt(&mut OsRng, "secret").unwrap();
                std::fs::write(&path, text(&encrypted)).unwrap();
                register(&service, &path, true);
                service
            }
        };
        if matches!(key, Key::RemovedAfterRegistration) {
            std::fs::remove_file(&path).unwrap();
        }
        // The agent answers for the key the file holds: the identity the
        // fake agent is given is the file's own key.
        let socket = agent_socket(&plain);
        service
            .with_agent_socket_for_testing(socket)
            .selected_key_readiness()
            .unwrap()
    }

    fn register(service: &RepositoryService, path: &Path, select: bool) {
        let RegisterSharedKeyOutcome::Registered(registration) = service
            .register_shared_key(RegisterSharedKeyRequest {
                label: "fixture".into(),
                ownership: SharedKeyOwnership::Imported,
                private_key_path: path.to_owned(),
                public_key_path: None,
            })
            .unwrap()
        else {
            panic!("the key is registered once");
        };
        if select {
            service.select_shared_key(registration.id).unwrap();
        }
    }
}

/// What the selected key needs before an unattended session can use it
/// (design Part C): its file is judged now, not as it was at registration,
/// and an agent is asked only about a key that may have a passphrase.
#[test]
fn the_selected_key_readiness() {
    use readiness::{Key, selected_readiness};

    // Nothing here has an agent: the socket is none, never SSH_AUTH_SOCK.
    let rows = [
        (
            "none registered",
            Key::NoneRegistered,
            KeyReadiness::NoneSelected,
        ),
        (
            "none selected",
            Key::NotSelected,
            KeyReadiness::NoneSelected,
        ),
        (
            "file removed after its registration",
            Key::RemovedAfterRegistration,
            KeyReadiness::Unreadable,
        ),
        (
            "registered while missing, its file exists now",
            Key::WrittenAfterRegistration,
            KeyReadiness::Unattended,
        ),
        ("unencrypted", Key::Unencrypted, KeyReadiness::Unattended),
        (
            "encrypted, no agent",
            Key::Encrypted,
            KeyReadiness::NeedsPassphrase,
        ),
    ];
    for (name, key, expected) in rows {
        assert_eq!(selected_readiness(&key, |_| None), expected, "{name}");
    }

    // An unencrypted key is never put to an agent: a socket that does not
    // exist changes nothing.
    assert_eq!(
        selected_readiness(&Key::Unencrypted, |_| Some("/nonexistent/agent".into())),
        KeyReadiness::Unattended,
        "unencrypted, an agent that cannot be reached",
    );
    assert_eq!(
        selected_readiness(&Key::Encrypted, |_| Some("/nonexistent/agent".into())),
        KeyReadiness::NeedsPassphrase,
        "encrypted, an agent that cannot be reached",
    );

    #[cfg(unix)]
    {
        use crate::repository::transport::fake_agent::FakeAgent;

        let other = ssh_key::PrivateKey::random(
            &mut ssh_key::rand_core::OsRng,
            ssh_key::Algorithm::Ed25519,
        )
        .unwrap();
        let lacking = FakeAgent::start(vec![other]).unwrap();
        assert_eq!(
            selected_readiness(&Key::Encrypted, |_| Some(lacking.socket().to_owned())),
            KeyReadiness::NeedsPassphrase,
            "encrypted, an agent that lacks it",
        );
        let holder = std::cell::RefCell::new(None);
        assert_eq!(
            selected_readiness(&Key::Encrypted, |key| {
                let agent = FakeAgent::start(vec![key.clone()]).unwrap();
                let socket = agent.socket().to_owned();
                *holder.borrow_mut() = Some(agent);
                Some(socket)
            }),
            KeyReadiness::HeldByAgent,
            "encrypted, an agent that holds it",
        );
    }
    // Off Unix no agent is asked: the agent answers unsupported, so an
    // encrypted key is NeedsPassphrase whatever the socket (the rows above).
}
