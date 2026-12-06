//! `definition_sets` over repositories registered as the closure fixture
//! registers them (`closure/test_support.rs`): `open_at`, `enable`,
//! `add_remote`, `set_publication_remote` and a hand-written tracking ref,
//! with no connection.

use std::{collections::BTreeMap, fs, path::PathBuf};

use git2::{Oid, Repository};

use super::DefinitionTip;
use crate::{
    canonical::{CONFIG_PATH, ItemId},
    factory::{RegisteredSet, WORKFLOW_PATH},
    repository::{
        AddRemoteRequest, EnableRepositoryRequest, OperationId, REGISTRY_FILE, RepositoryService,
        SetPublicationRemoteRequest,
        mutation::RequestId,
        open_registry,
        setup::record::{self, SetupKind, SetupRecord},
    },
    results::ResultCode,
};

const REMOTE: &str = "ssh://fixture@127.0.0.1:1/repository";
const PULL_REQUEST_CONFIGURATION: &str = "format_version = 2\nprimary_branch = \"main\"\npublication_remote = \"origin\"\nintegration = \"pull_request\"\n";

fn workflow(serves: &str) -> Vec<u8> {
    format!("statuses = [\"open\"]\napproval = \"open\"\nserves = [\"{serves}\"]\n").into_bytes()
}

struct World {
    data: tempfile::TempDir,
    service: RepositoryService,
    /// Each registration by name: its root directory and its repository.
    registered: BTreeMap<&'static str, (tempfile::TempDir, Repository)>,
}

impl World {
    fn new() -> Self {
        let data = tempfile::tempdir().unwrap();
        let service = RepositoryService::open_at(data.path()).unwrap();
        Self {
            data,
            service,
            registered: BTreeMap::new(),
        }
    }

    /// Registers a repository named `name` whose publication remote
    /// `origin` fetches from `remote`, when there is one, and which commits
    /// `workflow` on its primary.
    fn register(&mut self, name: &'static str, remote: Option<&str>, local: Option<Vec<u8>>) {
        let directory = tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap();
        let root = directory.path().to_owned();
        let repository = Repository::init(&root).unwrap();
        let mut config = repository.config().unwrap();
        config.set_bool("core.autocrlf", false).unwrap();
        config.set_str("user.name", "Fixture").unwrap();
        config
            .set_str("user.email", "fixture@example.invalid")
            .unwrap();
        repository.set_head("refs/heads/main").unwrap();
        write(&repository, "ordinary.txt", b"original\n");
        commit(&repository);
        self.service
            .enable(EnableRepositoryRequest {
                root: root.clone(),
                primary_branch: "main".into(),
                identity: None,
                operation_id: OperationId::new(),
            })
            .unwrap();
        commit(&repository);
        if let Some(url) = remote {
            self.service
                .add_remote(AddRemoteRequest {
                    root: root.clone(),
                    name: "origin".into(),
                    url: url.into(),
                    operation_id: OperationId::new(),
                })
                .unwrap();
            self.service
                .set_publication_remote(SetPublicationRemoteRequest {
                    root: root.clone(),
                    name: Some("origin".into()),
                    operation_id: OperationId::new(),
                })
                .unwrap();
        }
        if let Some(bytes) = local {
            write(&repository, WORKFLOW_PATH, &bytes);
            commit(&repository);
        }
        self.registered.insert(name, (directory, repository));
    }

    fn repository(&self, name: &str) -> &Repository {
        &self.registered[name].1
    }

    fn root(&self, name: &str) -> PathBuf {
        self.registered[name].0.path().to_owned()
    }

    /// Writes `refs/remotes/origin/main` as a commit on the primary's tip
    /// with `edits` (a path and its new bytes).
    fn publish(&self, name: &str, edits: &[(&str, &[u8])]) {
        let repository = self.repository(name);
        let parent = repository.refname_to_id("refs/heads/main").unwrap();
        let mut index = git2::Index::new().unwrap();
        index
            .read_tree(&repository.find_commit(parent).unwrap().tree().unwrap())
            .unwrap();
        for (path, bytes) in edits {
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
                    id: repository.blob(bytes).unwrap(),
                    flags: 0,
                    flags_extended: 0,
                    path: path.as_bytes().to_vec(),
                })
                .unwrap();
        }
        let tree = repository
            .find_tree(index.write_tree_to(repository).unwrap())
            .unwrap();
        let signature = git2::Signature::now("Fixture", "fixture@example.invalid").unwrap();
        let published = repository
            .commit(
                None,
                &signature,
                &signature,
                "published",
                &tree,
                &[&repository.find_commit(parent).unwrap()],
            )
            .unwrap();
        repository
            .reference("refs/remotes/origin/main", published, true, "fixture")
            .unwrap();
    }

    /// Records a pending setup of `kind` for `name`, which the index shows
    /// as pending (it holds no configuration blob).
    fn set_pending(&self, name: &str, kind: SetupKind) {
        let root = self.root(name);
        let mut db = open_registry(&self.data.path().join(REGISTRY_FILE), &mut |_| {}).unwrap();
        let id: i64 = db
            .query_row(
                "SELECT id FROM repositories WHERE root_path = ?1",
                [root.to_str().unwrap()],
                |row| row.get(0),
            )
            .unwrap();
        db.execute(
            "UPDATE repositories SET config_blob_oid = NULL WHERE id = ?1",
            [id],
        )
        .unwrap();
        let tx = db.transaction().unwrap();
        record::insert(
            &tx,
            id,
            &SetupRecord {
                setup_id: ItemId::generate(),
                kind,
                remote_name: "origin".into(),
                primary_branch: "main".into(),
                endpoint_digest: [7; 32],
                configuration: PULL_REQUEST_CONFIGURATION.as_bytes().to_vec(),
                base_configuration_oid: (kind == SetupKind::Change)
                    .then(|| Oid::from_str(&"a".repeat(40)).unwrap()),
                base_oid: None,
                commit_oid: None,
                published_oid: None,
                request_id: RequestId::new(),
                created_at: 1_700_000_000,
            },
        )
        .unwrap();
        tx.commit().unwrap();
    }

    /// The kind of the setup `repo list` shows for `name`, if any.
    fn listed_setup_kind(&self, name: &str) -> Option<String> {
        let root = self.root(name);
        let listed = self.service.list_repositories().unwrap();
        let item = listed
            .items
            .iter()
            .find(|item| item.root == root.to_str().unwrap())
            .unwrap();
        item.setup.as_ref().map(|setup| setup.kind.clone())
    }

    /// Each registration by name, as `definition_sets` reads it at `tip`.
    fn read(&self, tip: DefinitionTip) -> BTreeMap<&'static str, Read> {
        let sets = self.service.definition_sets(tip).unwrap();
        assert_eq!(sets.len(), self.registered.len());
        self.registered
            .keys()
            .map(|name| {
                let root = self.root(name);
                let registered = sets
                    .iter()
                    .find(|registered| registered.root == root)
                    .unwrap();
                (*name, Read::of(registered))
            })
            .collect()
    }
}

/// What a registration reads as: its URL text, its mode, whether its tip
/// existed, and its set as the
/// `serves` of its workflow (`Some` when it has a set).
#[derive(Debug, PartialEq, Eq)]
struct Read {
    url: Option<String>,
    pull_request: bool,
    tip_exists: bool,
    set: Result<Option<Vec<String>>, ResultCode>,
}

impl Read {
    fn of(registered: &RegisteredSet) -> Self {
        Self {
            url: registered.url.as_ref().map(|url| url.as_str().to_owned()),
            pull_request: registered.pull_request,
            tip_exists: registered.tip_exists,
            set: registered.set.clone().map(|set| {
                set.map(|set| match set.workflow {
                    Some(Ok(workflow)) => workflow.serves,
                    other => panic!("a workflow that parses was committed: {other:?}"),
                })
            }),
        }
    }
}

fn read(
    url: Option<&str>,
    pull_request: bool,
    tip_exists: bool,
    set: Result<Option<&str>, ResultCode>,
) -> Read {
    Read {
        url: url.map(String::from),
        pull_request,
        tip_exists,
        set: set.map(|set| set.map(|serves| vec![serves.to_owned()])),
    }
}

fn write(repository: &Repository, path: &str, bytes: &[u8]) {
    let path = repository.workdir().unwrap().join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

fn commit(repository: &Repository) -> Oid {
    let mut index = repository.index().unwrap();
    index
        .add_all(["*"], git2::IndexAddOption::DEFAULT, None)
        .unwrap();
    index.update_all(["*"], None).unwrap();
    index.write().unwrap();
    let tree = repository.find_tree(index.write_tree().unwrap()).unwrap();
    let signature = git2::Signature::now("Fixture", "fixture@example.invalid").unwrap();
    let parent = repository
        .head()
        .ok()
        .and_then(|head| head.peel_to_commit().ok());
    repository
        .commit(
            Some("HEAD"),
            &signature,
            &signature,
            "fixture",
            &tree,
            &parent.iter().collect::<Vec<_>>(),
        )
        .unwrap()
}

#[test]
fn definition_sets_read_each_registration_at_its_tip() {
    let mut world = World::new();
    let remote = Some(REMOTE);
    // A set on the primary and a different one at the tracking ref; the URL
    // is the remote's, normalised.
    world.register(
        "both",
        Some("ssh://git@Example.com:22/org/one.git"),
        Some(workflow("h:local")),
    );
    world.publish("both", &[(WORKFLOW_PATH, &workflow("h:published"))]);
    // No tracking ref: no set under `Published`, and the URL still read.
    world.register("unpublished", remote, Some(workflow("h:local")));
    // A configuration naming a remote the clone lacks, and a remote URL that
    // does not parse, give no URL.
    world.register("lacking", remote, Some(workflow("h:local")));
    world.repository("lacking").remote_delete("origin").unwrap();
    world.register("unparsable", remote, Some(workflow("h:local")));
    world
        .repository("unparsable")
        .remote_set_url("origin", "https://example.com/org/x")
        .unwrap();
    // A root removed after registration; a configuration at the local tip
    // that does not parse; one at the published tip that does not.
    world.register("gone", remote, Some(workflow("h:local")));
    fs::remove_dir_all(world.root("gone")).unwrap();
    world.register("bad_local", remote, Some(workflow("h:local")));
    write(world.repository("bad_local"), CONFIG_PATH, b"not = [toml\n");
    commit(world.repository("bad_local"));
    world.register("bad_published", remote, Some(workflow("h:local")));
    world.publish(
        "bad_published",
        &[
            (CONFIG_PATH, b"not = [toml\n"),
            (WORKFLOW_PATH, &workflow("h:published")),
        ],
    );
    // A published tip in pull-request mode.
    world.register("pull_request", remote, Some(workflow("h:local")));
    world.publish(
        "pull_request",
        &[
            (CONFIG_PATH, PULL_REQUEST_CONFIGURATION.as_bytes()),
            (WORKFLOW_PATH, &workflow("h:published")),
        ],
    );
    // A pending enable setup has no set; a pending change setup keeps it.
    world.register("enable_pending", remote, Some(workflow("h:local")));
    world.set_pending("enable_pending", SetupKind::Enable);
    world.register("change_pending", remote, Some(workflow("h:local")));
    world.set_pending("change_pending", SetupKind::Change);
    // A registration without a set at all, never published.
    world.register("empty", remote, None);
    // A published tip that holds no factory directory: the tip exists.
    world.register("published_empty", remote, None);
    world.publish("published_empty", &[("other.txt", b"x\n")]);
    // A published configuration in pull-request mode that names a remote
    // the clone lacks: the URL is still the local configuration's remote's.
    world.register("pull_request_lacking", remote, Some(workflow("h:local")));
    world.publish(
        "pull_request_lacking",
        &[
            (
                CONFIG_PATH,
                PULL_REQUEST_CONFIGURATION
                    .replace("origin", "upstream")
                    .as_bytes(),
            ),
            (WORKFLOW_PATH, &workflow("h:published")),
        ],
    );
    // A configuration at the local primary that names another primary than
    // the index holds.
    world.register("mismatch", remote, Some(workflow("h:local")));
    write(
        world.repository("mismatch"),
        CONFIG_PATH,
        b"format_version = 1\nprimary_branch = \"release\"\n",
    );
    commit(world.repository("mismatch"));
    assert_eq!(
        world.listed_setup_kind("enable_pending").as_deref(),
        Some("enable")
    );
    assert_eq!(
        world.listed_setup_kind("change_pending").as_deref(),
        Some("change")
    );
    assert_eq!(world.listed_setup_kind("both"), None);

    let inaccessible = ResultCode::RepositoryInaccessible;
    let invalid = ResultCode::InvalidConfiguration;
    let fixture = Some("127.0.0.1:1/repository");
    let one = Some("example.com/org/one");
    let expected_local: BTreeMap<&str, Read> = BTreeMap::from([
        ("both", read(one, false, true, Ok(Some("h:local")))),
        (
            "unpublished",
            read(fixture, false, true, Ok(Some("h:local"))),
        ),
        ("lacking", read(None, false, true, Ok(Some("h:local")))),
        ("unparsable", read(None, false, true, Ok(Some("h:local")))),
        ("gone", read(None, false, false, Err(inaccessible))),
        ("bad_local", read(None, false, false, Err(invalid))),
        (
            "bad_published",
            read(fixture, false, true, Ok(Some("h:local"))),
        ),
        (
            "pull_request",
            read(fixture, false, true, Ok(Some("h:local"))),
        ),
        ("enable_pending", read(None, false, false, Ok(None))),
        (
            "change_pending",
            read(fixture, false, true, Ok(Some("h:local"))),
        ),
        ("empty", read(fixture, false, true, Ok(None))),
        ("published_empty", read(fixture, false, true, Ok(None))),
        (
            "pull_request_lacking",
            read(fixture, false, true, Ok(Some("h:local"))),
        ),
        ("mismatch", read(None, false, false, Err(invalid))),
    ]);
    let expected_published: BTreeMap<&str, Read> = BTreeMap::from([
        ("both", read(one, false, true, Ok(Some("h:published")))),
        ("unpublished", read(fixture, false, false, Ok(None))),
        ("lacking", read(None, false, false, Ok(None))),
        ("unparsable", read(None, false, false, Ok(None))),
        ("gone", read(None, false, false, Err(inaccessible))),
        ("bad_local", read(None, false, false, Err(invalid))),
        ("bad_published", read(None, false, false, Err(invalid))),
        (
            "pull_request",
            read(fixture, true, true, Ok(Some("h:published"))),
        ),
        ("enable_pending", read(None, false, false, Ok(None))),
        ("change_pending", read(fixture, false, false, Ok(None))),
        ("empty", read(fixture, false, false, Ok(None))),
        ("published_empty", read(fixture, false, true, Ok(None))),
        (
            "pull_request_lacking",
            read(fixture, true, true, Ok(Some("h:published"))),
        ),
        ("mismatch", read(None, false, false, Err(invalid))),
    ]);
    assert_eq!(world.read(DefinitionTip::Local), expected_local);
    assert_eq!(world.read(DefinitionTip::Published), expected_published);
    // Only a pending enable setup has no configuration.
    for tip in [DefinitionTip::Local, DefinitionTip::Published] {
        for registered in world.service.definition_sets(tip).unwrap() {
            let pending = registered.root == world.root("enable_pending");
            assert_eq!(registered.has_configuration, !pending, "{registered:?}");
        }
    }
}
