//! The test seam for publication: a bare repository on disk stands in for an
//! SSH remote, and the ordinary transport code fetches from it and pushes to
//! it. Everything the transport checks of a configured SSH remote still runs;
//! only the six places that need a real SSH server answer for themselves
//! (R-1), and they consult the thread-local map below. The map is empty
//! unless a test turns the seam on, and while it is not empty a URL it does
//! not hold panics, so no test reaches a network by mistake.
//!
//! The map belongs to the thread that made it: a call that spawns a thread
//! would not see it, and none of the calls under test does.
use std::{
    cell::RefCell,
    collections::BTreeMap,
    path::{Path, PathBuf},
};

thread_local! {
    static REDIRECTS: RefCell<BTreeMap<String, PathBuf>> = const { RefCell::new(BTreeMap::new()) };
}

/// The map's key for `url`: the normalized endpoint `connect_ssh` opens, so
/// that a spelling of the configured URL finds the same entry. A URL that is
/// no SSH endpoint keys as itself and so matches nothing the transport opens.
fn key_of(url: &str) -> String {
    super::endpoint::parse_ssh_endpoint(url)
        .map(|endpoint| endpoint.connection_url)
        .unwrap_or_else(|_| url.to_owned())
}

/// Turns the seam on for `url` until the guard drops. Redirecting a URL that
/// is already redirected on this thread panics.
pub(crate) fn redirect(url: &str, bare: &Path) -> LocalRemoteGuard {
    let key = key_of(url);
    let taken = REDIRECTS.with(|map| {
        let mut map = map.borrow_mut();
        let taken = map.contains_key(&key);
        if !taken {
            map.insert(key.clone(), bare.to_owned());
        }
        taken
    });
    assert!(!taken, "the seam already redirects {key}");
    LocalRemoteGuard { key }
}

/// The bare repository standing in for `url`, while the seam is on. While it
/// is on for any URL, a URL it does not hold panics: a test that meant to
/// stay off the network has reached a remote it did not redirect.
pub(crate) fn redirected(url: &str) -> Option<PathBuf> {
    let key = key_of(url);
    let answer = REDIRECTS.with(|map| {
        let map = map.borrow();
        (!map.is_empty()).then(|| map.get(&key).cloned())
    });
    match answer {
        None => None,
        Some(Some(bare)) => Some(bare),
        Some(None) => panic!("the seam does not redirect {key}, and would reach the network"),
    }
}

/// The URL a first connection opens for `connection_url`, the prepared
/// endpoint's: the bare repository's path while the seam redirects it, and
/// whether it does.
pub(super) fn open_url(connection_url: &str) -> (String, bool) {
    match redirected(connection_url) {
        Some(bare) => (
            bare.to_str()
                .expect("the bare repository's path is UTF-8")
                .to_owned(),
            true,
        ),
        None => (connection_url.to_owned(), false),
    }
}

/// The host a redirected connection observes: fixed, and never pinned.
pub(super) fn synthetic_host() -> super::HostKeyIdentity {
    super::HostKeyIdentity {
        algorithm: "ssh-ed25519".to_owned(),
        sha256: format!("SHA256:{}", "A".repeat(43)),
    }
}

/// Keeps the seam on for one URL; dropping it turns the seam off again.
#[must_use = "the seam is on only while the guard is held"]
pub(crate) struct LocalRemoteGuard {
    key: String,
}

impl Drop for LocalRemoteGuard {
    fn drop(&mut self) {
        let _ = REDIRECTS.try_with(|map| map.borrow_mut().remove(&self.key));
    }
}

use crate::{
    canonical,
    repository::{
        EnableRepositoryRequest, NoProgress, OperationId, RefreshRepositoryRequest,
        RegisterSharedKeyOutcome, RegisterSharedKeyRequest, RepositoryService, SharedKeyOwnership,
        keys::{PassphraseResponse, SessionCredentialProvider, SessionCredentials, UnlockRequest},
        mutation::{
            CancellationToken, ConfirmationId, Mutation, MutationCall, MutationDataDto, RequestId,
        },
    },
    results::Envelope,
};
use std::fs;

/// The URL the world's clone is configured with, as a person would configure
/// a publication remote. It is never contacted: the seam answers for it.
pub(crate) const WORLD_URL: &str = "ssh://fixture@example.invalid/fixture.git";

/// The fixed time of every commit the world makes itself.
const WORLD_TIME: i64 = 1_700_000_000;

/// Refuses a passphrase request: nothing in the seam's world asks for one.
pub(crate) struct NoPassphrase;

impl SessionCredentialProvider for NoPassphrase {
    fn request_passphrase(&mut self, _: &UnlockRequest) -> PassphraseResponse {
        panic!("a call through the seam asks for no passphrase")
    }
}

/// Answers each request for a passphrase with the next of its responses.
pub(crate) struct Passphrases(pub(crate) std::collections::VecDeque<PassphraseResponse>);

impl SessionCredentialProvider for Passphrases {
    fn request_passphrase(&mut self, _: &UnlockRequest) -> PassphraseResponse {
        self.0.pop_front().expect("a response for each request")
    }
}

/// A publication remote, a registered clone of it and a peer's clone, with
/// the seam on. It belongs to the thread that made it.
pub(crate) struct RemoteWorld {
    /// First: fields drop in declaration order, and the service must drop
    /// before the files it holds open are removed.
    pub(crate) service: RepositoryService,
    _pretend: Box<dyn std::any::Any>,
    _directory: tempfile::TempDir,
    /// The bare repository the clone's publication remote stands for.
    pub(crate) bare: PathBuf,
    /// The registered, enabled clone, with `origin` at `WORLD_URL`.
    pub(crate) root: PathBuf,
    /// A person's clone of the bare repository, which pushes to it directly.
    pub(crate) peer: PathBuf,
    /// The seam, last so that it stays on until everything else is gone.
    _guard: LocalRemoteGuard,
}

fn signature() -> git2::Signature<'static> {
    git2::Signature::new(
        "Manyhands Factory",
        "noreply@manyhands.invalid",
        &git2::Time::new(WORLD_TIME, 0),
    )
    .unwrap()
}

/// Commits `path` as it is on disk, on the checked-out branch.
fn commit_path(repository: &git2::Repository, path: &str, message: &str) -> git2::Oid {
    let mut index = repository.index().unwrap();
    index.add_path(Path::new(path)).unwrap();
    index.write().unwrap();
    let tree = repository.find_tree(index.write_tree().unwrap()).unwrap();
    let signature = signature();
    let parent = repository
        .head()
        .ok()
        .and_then(|head| head.peel_to_commit().ok());
    repository
        .commit(
            Some("HEAD"),
            &signature,
            &signature,
            message,
            &tree,
            &parent.iter().collect::<Vec<_>>(),
        )
        .unwrap()
}

fn set_identity(repository: &git2::Repository) {
    let mut config = repository.config().unwrap();
    config.set_str("user.name", "Manyhands Factory").unwrap();
    config
        .set_str("user.email", "noreply@manyhands.invalid")
        .unwrap();
    config.set_bool("core.autocrlf", false).unwrap();
}

impl RemoteWorld {
    pub(crate) fn new() -> Self {
        Self::with_key(None)
    }

    /// A world whose selected key is an OpenSSH Ed25519 key protected by
    /// `passphrase`.
    pub(crate) fn protected(passphrase: &str) -> Self {
        Self::with_key(Some(passphrase))
    }

    fn with_key(passphrase: Option<&str>) -> Self {
        let directory = tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap();
        let base = directory.path().to_owned();
        let bare = base.join("remote.git");
        let root = base.join("clone");
        let peer = base.join("peer");
        let data = base.join("data");
        let bare_text = bare.to_str().unwrap().to_owned();

        let remote = git2::Repository::init_bare(&bare).unwrap();
        remote.set_head("refs/heads/main").unwrap();

        // The clone: an initial commit on its primary, its own identity, the
        // repository enabled, and the publication remote written into its
        // configuration, as the fixtures of the transport's tests write it.
        let repository = git2::Repository::init(&root).unwrap();
        repository.set_head("refs/heads/main").unwrap();
        set_identity(&repository);
        fs::write(root.join("fixture.txt"), "fixture\n").unwrap();
        commit_path(&repository, "fixture.txt", "Initial commit");
        let service = RepositoryService::open_at(&data)
            .unwrap()
            .with_agent_socket_for_testing(None);
        service
            .enable(EnableRepositoryRequest {
                root: root.clone(),
                primary_branch: "main".into(),
                identity: None,
                operation_id: OperationId::new(),
            })
            .unwrap();
        let configuration = root.join(canonical::CONFIG_PATH);
        let text =
            fs::read_to_string(&configuration).unwrap() + "publication_remote = \"origin\"\n";
        fs::write(&configuration, text).unwrap();
        commit_path(&repository, canonical::CONFIG_PATH, "Enable Manyhands");
        repository.remote("origin", WORLD_URL).unwrap();
        repository
            .remote_anonymous(&bare_text)
            .unwrap()
            .push(&["refs/heads/main:refs/heads/main"], None)
            .unwrap();

        // A selected key file, as the transport's registry tests make one.
        // The seam never submits it, but its selection and file are checked.
        let key = data.join("selected-key");
        match passphrase {
            None => fs::write(&key, b"fixture source identity only").unwrap(),
            Some(passphrase) => {
                let generated = ssh_key::PrivateKey::random(
                    &mut ssh_key::rand_core::OsRng,
                    ssh_key::Algorithm::Ed25519,
                )
                .unwrap()
                .encrypt(&mut ssh_key::rand_core::OsRng, passphrase)
                .unwrap();
                fs::write(
                    &key,
                    generated
                        .to_openssh(ssh_key::LineEnding::LF)
                        .unwrap()
                        .as_bytes(),
                )
                .unwrap();
            }
        }
        let id = match service
            .register_shared_key(RegisterSharedKeyRequest {
                label: "fixture".into(),
                ownership: SharedKeyOwnership::Imported,
                private_key_path: key,
                public_key_path: None,
            })
            .unwrap()
        {
            RegisterSharedKeyOutcome::Registered(registration) => registration.id,
            other => panic!("{other:?}"),
        };
        service.select_shared_key(id).unwrap();
        service
            .refresh_repository(RefreshRepositoryRequest {
                root: root.clone(),
                operation_id: OperationId::new(),
            })
            .unwrap();

        let peer_repository = git2::Repository::clone(&bare_text, &peer).unwrap();
        set_identity(&peer_repository);

        Self {
            _guard: redirect(WORLD_URL, &bare),
            _pretend: Box::new(crate::runtime::pretend_initialized_for_preparation()),
            _directory: directory,
            bare,
            root,
            peer,
            service,
        }
    }

    /// One call of the service, for a person who is never asked to unlock a key.
    pub(crate) fn execute(&self, mutation: Mutation) -> Envelope<MutationDataDto> {
        self.execute_as(RequestId::new(), mutation)
    }

    /// `execute`, as the request `request_id`: a second call with the same
    /// ID is the retry of the first.
    pub(crate) fn execute_as(
        &self,
        request_id: RequestId,
        mutation: Mutation,
    ) -> Envelope<MutationDataDto> {
        self.service.execute(
            MutationCall {
                request_id,
                confirmation: None,
                mutation,
            },
            &mut SessionCredentials::new(NoPassphrase),
            &mut NoProgress,
            &CancellationToken::new(),
        )
    }

    /// `execute` for a person who answers each request to unlock the key
    /// from `responses`, in turn.
    pub(crate) fn execute_unlocking(
        &self,
        mutation: Mutation,
        responses: Vec<PassphraseResponse>,
    ) -> Envelope<MutationDataDto> {
        // A call that asks for a confirmation is prepared first.
        let confirmation = self
            .service
            .prepare(&mutation)
            .data
            .and_then(|data| data.into_preview())
            .and_then(|preview| ConfirmationId::parse(&preview.confirmation_id).ok());
        self.service.execute(
            MutationCall {
                request_id: RequestId::new(),
                confirmation,
                mutation,
            },
            &mut SessionCredentials::new(Passphrases(responses.into())),
            &mut NoProgress,
            &CancellationToken::new(),
        )
    }

    /// The peer commits `path` with `text` on its primary and pushes it to
    /// the bare repository. Answers the new commit.
    pub(crate) fn peer_pushes(&self, path: &str, text: &str) -> git2::Oid {
        let repository = git2::Repository::open(&self.peer).unwrap();
        fs::write(self.peer.join(path), text).unwrap();
        let oid = commit_path(&repository, path, "A peer's commit");
        repository
            .find_remote("origin")
            .unwrap()
            .push(&["refs/heads/main:refs/heads/main"], None)
            .unwrap();
        oid
    }

    /// The commit `reference` is at in the bare repository.
    pub(crate) fn bare_tip(&self, reference: &str) -> Option<git2::Oid> {
        git2::Repository::open_bare(&self.bare)
            .unwrap()
            .refname_to_id(reference)
            .ok()
    }

    /// What the registry holds of the world's host: no pin, since the seam
    /// never finalizes trust.
    pub(in super::super) fn host_trust(&self) -> super::trust::HostTrustSnapshot {
        let authority = super::endpoint::parse_ssh_endpoint(WORLD_URL)
            .unwrap()
            .authority;
        self.service.read_host_trust(&authority).unwrap()
    }

    /// The commit `reference` is at in the clone.
    pub(crate) fn clone_tip(&self, reference: &str) -> Option<git2::Oid> {
        git2::Repository::open(&self.root)
            .unwrap()
            .refname_to_id(reference)
            .ok()
    }
}
