//! The definition writes through the real binary: `agent add`, `agent save`,
//! `queue add` and `queue save` (Wave 07 Cycle 04, K-8 and K-9).

use std::fs;

use serde_json::{Value, json};

use super::mutation::{Fixture, checked};
use crate::support::{self, cli::CliEnv, items};

const WORKFLOW: &str = "\
# The factory's workflow.
statuses = [\"open\", \"review\"] # what a ticket can be
approval = \"review\"

# Who owns what.
[[queue]]
name = \"build\"
owner = \"Alice <a@x.io>\" # the builder
";
const WORKFLOW_PATH: &str = ".manyhands/factory/workflow.toml";
const AGENT_PATH: &str = ".manyhands/factory/agents/reviewer.md";
const REQUESTS: [&str; 4] = [
    "01M4CC0VMTTNKVYS6XWQG4CK2A",
    "01M4CC0VMTTNKVYS6XWQG4CK2B",
    "01M4CC0VMTTNKVYS6XWQG4CK2C",
    "01M4CC0VMTTNKVYS6XWQG4CK2D",
];
const PULL_REQUEST_CONFIGURATION: &str = "format_version = 2\nintegration = \"pull_request\"\nprimary_branch = \"main\"\npublication_remote = \"origin\"\n";

fn agent(body: &str) -> Value {
    json!({
        "name": "reviewer",
        "harness": "claude",
        "take": [{"queue": ["build"], "metadata": [{"key": "wave", "value": "07"}]}],
        "body": body,
    })
}

/// A repository with a committed workflow and a CLI environment over it.
struct World {
    fixture: Fixture,
}

impl World {
    fn new() -> Self {
        let fixture = Fixture::new();
        items::write(&fixture.repo.root, WORKFLOW_PATH, WORKFLOW);
        items::commit(&fixture.repo, &[WORKFLOW_PATH], items::COMMITTED_AT);
        Self { fixture }
    }

    fn root(&self) -> &str {
        self.fixture.repo.root.to_str().unwrap()
    }

    fn head(&self) -> git2::Oid {
        self.fixture
            .repo
            .repository
            .head()
            .unwrap()
            .target()
            .unwrap()
    }

    /// One write, JSON mode, its input on standard input.
    fn write(
        &self,
        verb: (&str, &str),
        request: &str,
        input: &Value,
        status: i32,
        code: &str,
    ) -> Value {
        checked(
            &[
                verb.0,
                verb.1,
                "--repo",
                self.root(),
                "--input",
                "-",
                "--request-id",
                request,
                "--json",
            ],
            &self.fixture.env,
            &serde_json::to_vec(input).unwrap(),
            status,
            code,
            // A refusal carries no data.
            (status == 0).then_some("definition_write.schema.json"),
        )
    }

    fn requests(&self) -> i64 {
        items::index(self.fixture.data.path())
            .query_row("SELECT COUNT(*) FROM request_records", [], |row| row.get(0))
            .unwrap()
    }

    fn committed(&self, commit: git2::Oid, path: &str) -> Option<Vec<u8>> {
        let repository = &self.fixture.repo.repository;
        let tree = repository.find_commit(commit).unwrap().tree().unwrap();
        let entry = tree.get_path(std::path::Path::new(path)).ok()?;
        Some(repository.find_blob(entry.id()).unwrap().content().to_vec())
    }
}

#[test]
fn agent_add_commits_one_file_and_publishes_nothing() {
    let world = World::new();
    let repository = &world.fixture.repo.repository;
    let old = world.head();
    // What the publication remote holds: it must be as it was.
    repository
        .reference("refs/remotes/origin/main", old, true, "fixture")
        .unwrap();

    let written = world.write(
        ("agent", "add"),
        REQUESTS[0],
        &agent("Review it.\n"),
        0,
        "ok",
    );
    assert_eq!(written["data"]["type"], "definition_write", "{written}");
    assert_eq!(written["data"]["change"], "added", "{written}");
    assert_eq!(written["data"]["path"], AGENT_PATH, "{written}");
    assert_eq!(
        written["effects"]["publication"], "not_requested",
        "{written}"
    );
    assert_eq!(written["effects"]["write"], "written", "{written}");

    let new = world.head();
    let commit = repository.find_commit(new).unwrap();
    assert_eq!(commit.parent_count(), 1);
    assert_eq!(commit.parent_id(0).unwrap(), old);
    assert_eq!(
        commit.message().unwrap().lines().next(),
        Some("Add agent reviewer")
    );
    assert_eq!(written["effects"]["commit_oid"], new.to_string());
    // The one file, in the commit and in the working tree.
    let committed = world
        .committed(new, AGENT_PATH)
        .expect("the file is committed");
    assert_eq!(
        fs::read(world.fixture.repo.root.join(AGENT_PATH)).unwrap(),
        committed
    );
    let diff = repository
        .diff_tree_to_tree(
            Some(&repository.find_commit(old).unwrap().tree().unwrap()),
            Some(&commit.tree().unwrap()),
            None,
        )
        .unwrap();
    assert_eq!(diff.deltas().len(), 1);
    // Nothing is left to commit, and nothing reached the remote.
    assert!(repository.statuses(None).unwrap().is_empty());
    assert_eq!(
        repository
            .refname_to_id("refs/remotes/origin/main")
            .unwrap(),
        old
    );
}

#[test]
fn every_write_refusal_answers_its_code() {
    /// What a row ends in: the code, the exit, and whether the request was
    /// accepted (a refusal before acceptance leaves no record).
    struct Row {
        label: &'static str,
        arrange: fn(&World),
        verb: (&'static str, &'static str),
        input: fn() -> Value,
        exit: i32,
        code: &'static str,
        recorded: bool,
    }
    let rows = [
        Row {
            label: "a repository that works by pull requests",
            arrange: |world| {
                support::commit_tracked_configuration(
                    &world.fixture.repo,
                    PULL_REQUEST_CONFIGURATION,
                );
            },
            verb: ("agent", "add"),
            input: || agent("Review it.\n"),
            exit: 3,
            code: "pull_request_mode",
            recorded: false,
        },
        Row {
            label: "the primary is not checked out",
            arrange: |world| {
                let repository = &world.fixture.repo.repository;
                let head = repository.head().unwrap().peel_to_commit().unwrap();
                repository.branch("other", &head, false).unwrap();
                repository.set_head("refs/heads/other").unwrap();
            },
            verb: ("agent", "add"),
            input: || agent("Review it.\n"),
            exit: 3,
            code: "wrong_branch",
            recorded: true,
        },
        Row {
            label: "a take with a member no condition is",
            arrange: |_| {},
            verb: ("agent", "add"),
            input: || {
                json!({"name": "reviewer", "harness": "claude",
                    "take": [{"queue": ["build"], "colour": "red"}], "body": "Review it.\n"})
            },
            exit: 2,
            code: "invalid_input",
            recorded: false,
        },
        Row {
            label: "an agent file that is there with other content",
            arrange: |world| {
                items::write(&world.fixture.repo.root, AGENT_PATH, "something else\n");
                items::commit(&world.fixture.repo, &[AGENT_PATH], items::COMMITTED_AT + 1);
            },
            verb: ("agent", "add"),
            input: || agent("Review it.\n"),
            exit: 2,
            code: "occupied_path",
            recorded: true,
        },
        Row {
            label: "an agent that is not there",
            arrange: |_| {},
            verb: ("agent", "save"),
            input: || json!({"name": "reviewer", "observation": "x", "body": "Again.\n"}),
            exit: 2,
            code: "path_not_found",
            recorded: true,
        },
        Row {
            label: "a queue the workflow has, with its owner",
            arrange: |_| {},
            verb: ("queue", "save"),
            input: || json!({"name": "build", "owner": "Alice <a@x.io>"}),
            exit: 0,
            code: "already_applied",
            recorded: true,
        },
    ];
    for row in rows {
        let world = World::new();
        (row.arrange)(&world);
        let head = world.head();
        let answered = world.write(row.verb, REQUESTS[0], &(row.input)(), row.exit, row.code);
        let applied = row.code == "already_applied";
        assert_eq!(
            answered["effects"]["write"],
            if applied {
                "unchanged"
            } else {
                "not_requested"
            },
            "{}: {answered}",
            row.label
        );
        assert_eq!(answered["data"].is_null(), !applied, "{}", row.label);
        assert_eq!(world.head(), head, "{}: nothing was committed", row.label);
        assert_eq!(
            world.requests(),
            i64::from(row.recorded),
            "{}: the request record",
            row.label
        );
        // A record that is kept answers the same request again as it was.
        if row.recorded {
            let again = world.write(row.verb, REQUESTS[0], &(row.input)(), row.exit, row.code);
            assert_eq!(again, answered, "{}: the answer again", row.label);
        }
    }
}

#[test]
fn a_write_without_an_identity_answers_identity_required() {
    let world = World::new();
    // No identity at any level: the repository's own configuration holds
    // none, and neither does the global file the child reads.
    let mut config =
        git2::Config::open(&world.fixture.repo.repository.path().join("config")).unwrap();
    config.remove("user.name").unwrap();
    config.remove("user.email").unwrap();
    fs::write(
        world.fixture.env.home.path().join(".gitconfig"),
        "[core]\n\tautocrlf = false\n",
    )
    .unwrap();
    let head = world.head();
    let refused = world.write(
        ("agent", "add"),
        REQUESTS[0],
        &agent("Review it.\n"),
        3,
        "identity_required",
    );
    assert_eq!(refused["outcome"], "blocked", "{refused}");
    assert_eq!(world.head(), head);
    // The request was accepted, and its refusal is kept (K-8).
    assert_eq!(world.requests(), 1);
}

/// A registration enabled with `--local-only` publishes nothing, so a write,
/// which publishes nothing either, is not refused for it.
#[test]
fn publication_off_does_not_refuse_a_write() {
    let temp = tempfile::tempdir().unwrap();
    let repository = support::cli::born_repository_in(temp.path(), "repository");
    // The committed configuration names a remote the clone lacks.
    support::commit_tracked_configuration(
        &repository,
        &format!(
            "{}publication_remote = \"origin\"\n",
            support::config_source()
        ),
    );
    items::write(&repository.root, WORKFLOW_PATH, WORKFLOW);
    items::commit(&repository, &[WORKFLOW_PATH], items::COMMITTED_AT);
    let env = CliEnv::new(temp.path().join("data"));
    fs::write(
        env.home.path().join(".gitconfig"),
        "[core]\n autocrlf = false\n",
    )
    .unwrap();
    let root = repository.root.to_str().unwrap().to_owned();
    let input = env.home.path().join("enable.json");
    fs::write(&input, br#"{"primary_branch":"main"}"#).unwrap();
    let input = input.to_str().unwrap();

    let preview = checked(
        &[
            "repo",
            "enable",
            "--repo",
            &root,
            "--input",
            input,
            "--prepare",
            "--local-only",
            "--json",
        ],
        &env,
        &[],
        0,
        "ok",
        None,
    );
    let confirmation = preview["data"]["confirmation_id"]
        .as_str()
        .unwrap()
        .to_owned();
    checked(
        &[
            "repo",
            "enable",
            "--repo",
            &root,
            "--input",
            input,
            "--local-only",
            "--request-id",
            REQUESTS[1],
            "--confirm",
            &confirmation,
            "--json",
        ],
        &env,
        &[],
        0,
        "ok",
        None,
    );
    let inspected = checked(
        &["repo", "inspect", "--repo", &root, "--json"],
        &env,
        &[],
        0,
        "ok",
        None,
    );
    assert_eq!(inspected["data"]["publication"], "off", "{inspected}");

    let written = checked(
        &[
            "queue",
            "add",
            "--repo",
            &root,
            "--input",
            "-",
            "--request-id",
            REQUESTS[2],
            "--json",
        ],
        &env,
        br#"{"name":"docs","owner":"Bob <b@x.io>"}"#,
        0,
        "ok",
        Some("definition_write.schema.json"),
    );
    assert_eq!(
        written["effects"]["publication"], "not_requested",
        "{written}"
    );
}

#[test]
fn queue_add_keeps_the_workflow_s_comments() {
    let world = World::new();
    let old = world.head();
    let written = world.write(
        ("queue", "add"),
        REQUESTS[0],
        &json!({"name": "docs", "owner": "Bob <b@x.io>"}),
        0,
        "ok",
    );
    assert_eq!(written["data"]["path"], WORKFLOW_PATH, "{written}");
    let new = world.head();
    let before = world.committed(old, WORKFLOW_PATH).unwrap();
    let after = world.committed(new, WORKFLOW_PATH).unwrap();
    // Every byte the workflow had is still there, comments and layout
    // included, and the new queue's table follows the last one.
    assert!(
        after.starts_with(&before),
        "{}",
        String::from_utf8_lossy(&after)
    );
    let added = String::from_utf8(after[before.len()..].to_vec()).unwrap();
    assert!(added.contains("name = \"docs\""), "{added}");
    assert!(added.contains("owner = \"Bob <b@x.io>\""), "{added}");
    assert_eq!(
        fs::read(world.fixture.repo.root.join(WORKFLOW_PATH)).unwrap(),
        after
    );
    // And the owner of one queue changes without touching the rest.
    let saved = world.write(
        ("queue", "save"),
        REQUESTS[1],
        &json!({"name": "build", "owner": "Carol <c@x.io>"}),
        0,
        "ok",
    );
    assert_eq!(saved["data"]["change"], "changed", "{saved}");
    let latest = String::from_utf8(world.committed(world.head(), WORKFLOW_PATH).unwrap()).unwrap();
    assert!(latest.contains("# The factory's workflow.\n"), "{latest}");
    assert!(latest.contains("# what a ticket can be\n"), "{latest}");
    assert!(latest.contains("owner = \"Carol <c@x.io>\""), "{latest}");
    assert!(!latest.contains("Alice"), "{latest}");
}
