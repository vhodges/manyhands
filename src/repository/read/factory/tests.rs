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
        AddRemoteRequest, EnableRepositoryRequest, OperationId, Publication, REGISTRY_FILE,
        RepositoryService, SetPublicationRemoteRequest,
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
        Some(workflow("hub:local")),
    );
    world.publish("both", &[(WORKFLOW_PATH, &workflow("hub:published"))]);
    // No tracking ref: no set under `Published`, and the URL still read.
    world.register("unpublished", remote, Some(workflow("hub:local")));
    // A configuration naming a remote the clone lacks, and a remote URL that
    // does not parse, give no URL.
    world.register("lacking", remote, Some(workflow("hub:local")));
    world.repository("lacking").remote_delete("origin").unwrap();
    world.register("unparsable", remote, Some(workflow("hub:local")));
    world
        .repository("unparsable")
        .remote_set_url("origin", "https://example.com/org/x")
        .unwrap();
    // A root removed after registration; a configuration at the local tip
    // that does not parse; one at the published tip that does not.
    world.register("gone", remote, Some(workflow("hub:local")));
    fs::remove_dir_all(world.root("gone")).unwrap();
    world.register("bad_local", remote, Some(workflow("hub:local")));
    write(world.repository("bad_local"), CONFIG_PATH, b"not = [toml\n");
    commit(world.repository("bad_local"));
    world.register("bad_published", remote, Some(workflow("hub:local")));
    world.publish(
        "bad_published",
        &[
            (CONFIG_PATH, b"not = [toml\n"),
            (WORKFLOW_PATH, &workflow("hub:published")),
        ],
    );
    // A published tip in pull-request mode.
    world.register("pull_request", remote, Some(workflow("hub:local")));
    world.publish(
        "pull_request",
        &[
            (CONFIG_PATH, PULL_REQUEST_CONFIGURATION.as_bytes()),
            (WORKFLOW_PATH, &workflow("hub:published")),
        ],
    );
    // A pending enable setup has no set; a pending change setup keeps it.
    world.register("enable_pending", remote, Some(workflow("hub:local")));
    world.set_pending("enable_pending", SetupKind::Enable);
    world.register("change_pending", remote, Some(workflow("hub:local")));
    world.set_pending("change_pending", SetupKind::Change);
    // A registration without a set at all, never published.
    world.register("empty", remote, None);
    // A published tip that holds no factory directory: the tip exists.
    world.register("published_empty", remote, None);
    world.publish("published_empty", &[("other.txt", b"x\n")]);
    // A published configuration in pull-request mode that names a remote
    // the clone lacks: the URL is still the local configuration's remote's.
    world.register("pull_request_lacking", remote, Some(workflow("hub:local")));
    world.publish(
        "pull_request_lacking",
        &[
            (
                CONFIG_PATH,
                PULL_REQUEST_CONFIGURATION
                    .replace("origin", "upstream")
                    .as_bytes(),
            ),
            (WORKFLOW_PATH, &workflow("hub:published")),
        ],
    );
    // A configuration at the local primary that names another primary than
    // the index holds.
    world.register("mismatch", remote, Some(workflow("hub:local")));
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
        ("both", read(one, false, true, Ok(Some("hub:local")))),
        (
            "unpublished",
            read(fixture, false, true, Ok(Some("hub:local"))),
        ),
        ("lacking", read(None, false, true, Ok(Some("hub:local")))),
        ("unparsable", read(None, false, true, Ok(Some("hub:local")))),
        ("gone", read(None, false, false, Err(inaccessible))),
        ("bad_local", read(None, false, false, Err(invalid))),
        (
            "bad_published",
            read(fixture, false, true, Ok(Some("hub:local"))),
        ),
        (
            "pull_request",
            read(fixture, false, true, Ok(Some("hub:local"))),
        ),
        ("enable_pending", read(None, false, false, Ok(None))),
        (
            "change_pending",
            read(fixture, false, true, Ok(Some("hub:local"))),
        ),
        ("empty", read(fixture, false, true, Ok(None))),
        ("published_empty", read(fixture, false, true, Ok(None))),
        (
            "pull_request_lacking",
            read(fixture, false, true, Ok(Some("hub:local"))),
        ),
        ("mismatch", read(None, false, false, Err(invalid))),
    ]);
    let expected_published: BTreeMap<&str, Read> = BTreeMap::from([
        ("both", read(one, false, true, Ok(Some("hub:published")))),
        ("unpublished", read(fixture, false, false, Ok(None))),
        ("lacking", read(None, false, false, Ok(None))),
        ("unparsable", read(None, false, false, Ok(None))),
        ("gone", read(None, false, false, Err(inaccessible))),
        ("bad_local", read(None, false, false, Err(invalid))),
        ("bad_published", read(None, false, false, Err(invalid))),
        (
            "pull_request",
            read(fixture, true, true, Ok(Some("hub:published"))),
        ),
        ("enable_pending", read(None, false, false, Ok(None))),
        ("change_pending", read(fixture, false, false, Ok(None))),
        ("empty", read(fixture, false, false, Ok(None))),
        ("published_empty", read(fixture, false, true, Ok(None))),
        (
            "pull_request_lacking",
            read(fixture, true, true, Ok(Some("hub:published"))),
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

fn agent_file(body: &str) -> Vec<u8> {
    format!("---\nharness: claude\ntake:\n  - queue: [build]\n---\n{body}").into_bytes()
}

fn resolved(world: &World, name: &str) -> super::ResolvedRepository {
    world.service.resolve_repository(&world.root(name)).unwrap()
}

fn text(world: &World, name: &str) -> String {
    world.root(name).to_str().unwrap().to_owned()
}

const AGENT_PATH: &str = ".manyhands/factory/agents/a.md";

/// Each file's `published` as `published_blob` marks it: the same blob as at
/// the published primary is true; a changed blob and one that is not there
/// are false; publication off, no publication remote and a remote never
/// fetched give none (decision 3, K-11).
#[test]
fn published_blob_marks_a_file_by_the_published_primary() {
    let mut world = World::new();
    let remote = Some(REMOTE);
    world.register("equal", remote, Some(workflow("hub:one")));
    let tip = world.repository("equal").refname_to_id("refs/heads/main");
    world
        .repository("equal")
        .reference("refs/remotes/origin/main", tip.unwrap(), true, "fixture")
        .unwrap();
    world.register("changed", remote, Some(workflow("hub:one")));
    world.publish("changed", &[(WORKFLOW_PATH, &workflow("hub:two"))]);
    // The published primary is the commit before the workflow was added.
    world.register("absent", remote, Some(workflow("hub:one")));
    let tip = world.repository("absent").refname_to_id("refs/heads/main");
    let before = world
        .repository("absent")
        .find_commit(tip.unwrap())
        .unwrap()
        .parent_id(0)
        .unwrap();
    world
        .repository("absent")
        .reference("refs/remotes/origin/main", before, true, "fixture")
        .unwrap();
    world.register("never_fetched", remote, Some(workflow("hub:one")));
    world.register("no_remote", None, Some(workflow("hub:one")));
    // A tracking ref that is there for a remote the configuration does not
    // name is not the published primary.
    world.publish("no_remote", &[(WORKFLOW_PATH, &workflow("hub:one"))]);

    let rows = [
        ("equal", Publication::On, Some(true)),
        ("equal", Publication::Off, None),
        ("changed", Publication::On, Some(false)),
        ("absent", Publication::On, Some(false)),
        ("never_fetched", Publication::On, None),
        ("no_remote", Publication::On, None),
    ];
    for (name, publication, expected) in rows {
        let repository = world.repository(name);
        let local = repository.refname_to_id("refs/heads/main").unwrap();
        let configuration = super::configuration_at(repository, local).unwrap();
        assert_eq!(
            super::published_blob(repository, &configuration, publication, WORKFLOW_PATH),
            expected,
            "{name} with publication {publication:?}"
        );
    }
}

/// The reads over several registrations: `covers` names the registrations
/// the root's set governs or contests, every member of a source that another
/// root names; an unmatched `serves` URL is the root's own problem; an
/// unreadable registration makes every judgement incomplete; and a set that
/// is invalid is still an `ok` answer.
#[test]
fn the_agent_reads_give_covers_governance_and_every_problem() {
    let mut world = World::new();
    let target = "ssh://git@example.com/org/target.git";
    let nowhere = "ssh://git@example.com/org/nowhere.git";
    world.register("target", Some(target), None);
    // Two clones of one hub with the same files are one source; a second
    // hub with other files serves the target too.
    let hub_url = "ssh://git@example.com/org/hub.git";
    let hub = format!(
        "statuses = [\"open\"]\napproval = \"open\"\nserves = [\"{target}\", \"{nowhere}\"]\n"
    )
    .into_bytes();
    world.register("hub_b", Some(hub_url), Some(hub.clone()));
    world.register("hub_a", Some(hub_url), Some(hub));
    world.register(
        "rival",
        Some("ssh://git@example.com/org/rival.git"),
        Some(workflow(target)),
    );
    write(
        world.repository("hub_a"),
        AGENT_PATH,
        &agent_file("Work.\n"),
    );
    commit(world.repository("hub_a"));
    write(
        world.repository("hub_b"),
        AGENT_PATH,
        &agent_file("Work.\n"),
    );
    commit(world.repository("hub_b"));

    // The hubs' source is named by the first of their roots in byte order
    // (the temporary names are random), and holds both: both are covered by
    // it, and so is the target, which the rival contests.
    let first = text(&world, "hub_a").min(text(&world, "hub_b"));
    let listed = world
        .service
        .agent_list(&resolved(&world, "hub_b"))
        .unwrap();
    let covers: Vec<_> = listed
        .covers
        .iter()
        .map(|covered| (covered.root.clone(), covered.state))
        .collect();
    let mut expected = vec![
        (text(&world, "hub_a"), "governed"),
        (text(&world, "hub_b"), "governed"),
        (text(&world, "target"), "conflict"),
    ];
    expected.sort();
    let mut covers = covers;
    covers.sort();
    assert_eq!(covers, expected);
    assert_eq!(listed.governance.root, text(&world, "hub_b"));
    assert_eq!(listed.governance.state, "governed");
    assert_eq!(listed.governance.sources, [first]);
    assert!(listed.governance.complete);
    assert!(listed.governance.unreadable.is_empty());

    // The rival covers its own repository and contests the target.
    let rival = world
        .service
        .agent_list(&resolved(&world, "rival"))
        .unwrap();
    let mut covers: Vec<_> = rival
        .covers
        .iter()
        .map(|covered| (covered.root.clone(), covered.state))
        .collect();
    covers.sort();
    let mut expected = vec![
        (text(&world, "rival"), "governed"),
        (text(&world, "target"), "conflict"),
    ];
    expected.sort();
    assert_eq!(covers, expected);

    // A registration with no set covers nothing.
    let target_list = world
        .service
        .agent_list(&resolved(&world, "target"))
        .unwrap();
    assert!(target_list.files.is_empty() && target_list.covers.is_empty());
    assert!(target_list.workflow.is_none() && target_list.agents.is_empty());
    assert_eq!(target_list.governance.state, "conflict");

    // The unmatched URL is the hub's problem, in `agent check`.
    let checked = world
        .service
        .agent_check(&resolved(&world, "hub_a"))
        .unwrap();
    assert!(checked.valid);
    let problems: Vec<_> = checked
        .problems
        .iter()
        .map(|problem| (problem.path.as_str(), problem.code, problem.key.as_deref()))
        .collect();
    assert_eq!(
        problems,
        [(WORKFLOW_PATH, "unmatched_url", Some("serves[1]"))]
    );
    // And not the rival's, whose source is another.
    let rival = world
        .service
        .agent_check(&resolved(&world, "rival"))
        .unwrap();
    assert!(rival.valid && rival.problems.is_empty());

    // An invalid agent is a problem of its file and does not make the set
    // invalid; an invalid workflow does.
    write(
        world.repository("rival"),
        AGENT_PATH,
        b"---\nharness: claude\n---\nWork.\n",
    );
    commit(world.repository("rival"));
    let rival = world
        .service
        .agent_check(&resolved(&world, "rival"))
        .unwrap();
    let problems: Vec<_> = rival
        .problems
        .iter()
        .map(|problem| (problem.path.as_str(), problem.code, problem.key.as_deref()))
        .collect();
    assert_eq!(problems, [(AGENT_PATH, "missing_key", Some("take"))]);
    assert!(rival.valid);
    write(world.repository("rival"), WORKFLOW_PATH, b"not = [toml\n");
    commit(world.repository("rival"));
    let rival = world
        .service
        .agent_check(&resolved(&world, "rival"))
        .unwrap();
    assert!(!rival.valid);
    let list = world
        .service
        .agent_list(&resolved(&world, "rival"))
        .unwrap();
    assert!(list.workflow.is_none());
    let files: Vec<_> = list
        .files
        .iter()
        .map(|file| {
            (
                file.path.as_str(),
                file.problems.iter().map(|p| p.code).collect::<Vec<_>>(),
            )
        })
        .collect();
    assert_eq!(
        files,
        [
            (AGENT_PATH, vec!["missing_key"]),
            (WORKFLOW_PATH, vec!["malformed_toml"])
        ]
    );

    // One registration that cannot be read makes every judgement incomplete,
    // and answers its own `agent show` with its code and the others' `ok`.
    world.register("gone", Some(REMOTE), Some(workflow(target)));
    let gone = world
        .service
        .resolve_repository(&world.root("gone"))
        .unwrap();
    fs::remove_dir_all(world.root("gone")).unwrap();
    let checked = world
        .service
        .agent_check(&resolved(&world, "hub_a"))
        .unwrap();
    assert!(!checked.governance.complete);
    assert_eq!(checked.governance.unreadable, [text(&world, "gone")]);
    let own = world.service.agent_check(&gone).unwrap();
    assert!(!own.valid);
    assert_eq!(own.governance.state, "unreadable");
    assert_eq!(
        own.governance.code,
        Some(ResultCode::RepositoryInaccessible)
    );
    assert_eq!(
        world.service.agent_show(&gone, "a").err().map(|e| e.code()),
        Some(ResultCode::RepositoryInaccessible)
    );
}

/// A workflow that declares `queues` (each `name` with its owner) and serves
/// `serves`.
fn workflow_with_queues(serves: &[&str], queues: &[(&str, &str)]) -> Vec<u8> {
    let serves: Vec<String> = serves.iter().map(|url| format!("\"{url}\"")).collect();
    let mut text = format!(
        "statuses = [\"open\"]\napproval = \"open\"\nserves = [{}]\n",
        serves.join(", ")
    );
    for (name, owner) in queues {
        text.push_str(&format!(
            "\n[[queue]]\nname = \"{name}\"\nowner = \"{owner}\"\n"
        ));
    }
    text.into_bytes()
}

/// The queue names a repository's governing workflows declare: its own, a
/// hub's that serves it, both in a conflict (their union), and none.
#[test]
fn declared_queue_names_come_from_the_governing_workflows() {
    let mut world = World::new();
    let own = "ssh://git@example.com/org/own.git";
    let served = "ssh://git@example.com/org/served.git";
    let both = "ssh://git@example.com/org/both.git";
    let alone = "ssh://git@example.com/org/alone.git";
    let hub = "ssh://git@example.com/org/hub.git";
    // A repository's own workflow governs it.
    world.register(
        "own",
        Some(own),
        Some(workflow_with_queues(
            &[],
            &[("zeta", "Ann <a@x.io>"), ("alpha", "Ann <a@x.io>")],
        )),
    );
    // A hub's governs the repositories it serves.
    world.register(
        "hub",
        Some(hub),
        Some(workflow_with_queues(
            &[served, both],
            &[("shared", "Hub <h@x.io>"), ("hubbed", "Hub <h@x.io>")],
        )),
    );
    world.register("served", Some(served), None);
    // Both its own workflow and the hub's cover this one: a conflict, whose
    // names are the union without the duplicate.
    world.register(
        "both",
        Some(both),
        Some(workflow_with_queues(
            &[],
            &[("mine", "Bo <b@x.io>"), ("shared", "Bo <b@x.io>")],
        )),
    );
    // No workflow covers this one.
    world.register("alone", Some(alone), None);
    let names = |name: &str| {
        world
            .service
            .declared_queue_names(&resolved(&world, name))
            .unwrap()
    };
    assert_eq!(names("own"), ["alpha", "zeta"]);
    assert_eq!(names("served"), ["hubbed", "shared"]);
    assert_eq!(names("both"), ["hubbed", "mine", "shared"]);
    // The hub's own workflow covers the hub too.
    assert_eq!(names("hub"), ["hubbed", "shared"]);
    assert_eq!(names("alone"), Vec::<String>::new());

    // A root that is not registered is its own failure.
    let error = world
        .service
        .declared_queue_names(&super::ResolvedRepository::registered(
            i64::MAX,
            world.root("alone").join("nowhere"),
        ))
        .err()
        .map(|error| error.code());
    assert_eq!(error, Some(ResultCode::RepositoryNotRegistered));
}
