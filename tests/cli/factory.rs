//! The definition writes and reads through the real binary: `agent add`,
//! `agent save`, `queue add` and `queue save` (Wave 07 Cycle 04, K-8 and K-9),
//! and `agent list`, `agent show` and `agent check` (K-11).

use std::{collections::BTreeMap, fs};

use manyhands::factory::{ApprovedBy, DefinitionDigest, FactoryStore, RepositoryUrl};
use serde_json::{Value, json};

use super::mutation::{Fixture, checked, golden, run};
use crate::support::{
    self,
    cli::{self, CliEnv},
    items,
};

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

const PUBLISHING_CONFIGURATION: &str =
    "format_version = 1\nprimary_branch = \"main\"\npublication_remote = \"origin\"\n";
const URL: &str = "ssh://git@example.com/org/root.git";

fn agent_file(take: &str, body: &str) -> String {
    format!("---\nharness: claude\n{take}---\n{body}")
}

fn agent_path(name: &str) -> String {
    format!(".manyhands/factory/agents/{name}.md")
}

impl World {
    /// A world whose committed configuration names the publication remote
    /// `origin`, which the clone has, so that a tracking ref can be written.
    fn publishing() -> Self {
        let world = Self::new();
        support::commit_tracked_configuration(&world.fixture.repo, PUBLISHING_CONFIGURATION);
        world.fixture.repo.repository.remote("origin", URL).unwrap();
        world
    }

    /// Commits each of `files` (a path and its text) to the checked-out
    /// primary, `at` seconds after the epoch the fixtures use.
    fn commit_files(&self, files: &[(String, &str)], at: i64) {
        for (path, text) in files {
            items::write(&self.fixture.repo.root, path, text);
        }
        let paths: Vec<&str> = files.iter().map(|(path, _)| path.as_str()).collect();
        items::commit(&self.fixture.repo, &paths, items::COMMITTED_AT + at);
    }

    /// `refs/remotes/origin/main` at the primary's tip.
    fn publish_tip(&self) {
        self.fixture
            .repo
            .repository
            .reference("refs/remotes/origin/main", self.head(), true, "fixture")
            .unwrap();
    }

    /// One read, JSON mode, `ok`, its data checked against `schema`.
    fn read(&self, verb: &str, extra: &[&str], schema: &str) -> Value {
        let mut args = vec!["agent", verb, "--repo", self.root()];
        args.extend_from_slice(extra);
        args.push("--json");
        checked(&args, &self.fixture.env, &[], 0, "ok", Some(schema))
    }

    fn list(&self) -> Value {
        self.read("list", &[], "agent_list.schema.json")
    }

    /// What `agent list` says of each file's `published`, by path.
    fn published(&self) -> BTreeMap<String, Value> {
        self.list()["data"]["files"]
            .as_array()
            .unwrap()
            .iter()
            .map(|file| {
                (
                    file["path"].as_str().unwrap().to_owned(),
                    file["published"].clone(),
                )
            })
            .collect()
    }
}

fn published(rows: &[(&str, Value)]) -> BTreeMap<String, Value> {
    rows.iter()
        .map(|(path, value)| ((*path).to_owned(), value.clone()))
        .collect()
}

/// Each file's `published` (decision 3, K-11): true while its blob is the
/// published primary's, false once it changed or when it is not there, and
/// null when there is nothing to compare with: no tracking ref, publication
/// off, or no publication remote.
#[test]
fn agent_list_marks_each_file_published() {
    let world = World::publishing();
    let a = agent_path("a");
    let b = agent_path("b");
    let c = agent_path("c");
    let d = agent_path("d");
    let take = "take:\n  - queue: [build]\n";
    // The workflow has actions, which the list gives as pairs.
    world.commit_files(
        &[(
            WORKFLOW_PATH.to_owned(),
            &format!("{WORKFLOW}\n[actions]\nopen = \"close\"\nreview = \"notify\"\n"),
        )],
        1,
    );
    world.commit_files(
        &[
            (a.clone(), &agent_file(take, "Work.\n")),
            (b.clone(), &agent_file(take, "Work.\n")),
        ],
        1,
    );

    // A remote never fetched: nothing to compare with.
    let nothing = published(&[
        (WORKFLOW_PATH, Value::Null),
        (&a, Value::Null),
        (&b, Value::Null),
    ]);
    assert_eq!(world.published(), nothing);

    // Every file as published.
    world.publish_tip();
    let all = published(&[
        (WORKFLOW_PATH, json!(true)),
        (&a, json!(true)),
        (&b, json!(true)),
    ]);
    assert_eq!(world.published(), all);

    // `b` changed after the ref was written; `c` is not there; `d` is
    // invalid and not there either.
    world.commit_files(&[(b.clone(), &agent_file(take, "Work harder.\n"))], 2);
    world.commit_files(
        &[
            (c.clone(), &agent_file(take, "More.\n")),
            (d.clone(), &agent_file("", "Broken.\n")),
        ],
        3,
    );
    let mixed = published(&[
        (WORKFLOW_PATH, json!(true)),
        (&a, json!(true)),
        (&b, json!(false)),
        (&c, json!(false)),
        (&d, json!(false)),
    ]);
    assert_eq!(world.published(), mixed);

    // The golden of the list, JSON and human, in this state.
    let list = world.list();
    assert_eq!(
        list["data"]["workflow"]["actions"],
        json!([{"status": "open", "action": "close"}, {"status": "review", "action": "notify"}]),
        "{list}"
    );
    let files = list["data"]["files"].as_array().unwrap();
    let broken = files
        .iter()
        .find(|file| file["path"] == d.as_str())
        .unwrap();
    assert_eq!(broken["problems"][0]["code"], "missing_key", "{list}");
    assert_eq!(broken["problems"][0]["key"], "take", "{list}");
    assert!(broken["digest"].is_string());
    let root = world.fixture.repo.root.clone();
    golden("agent_list", &list, &root);
    let human = run(
        &["agent", "list", "--repo", world.root()],
        &world.fixture.env,
        &[],
    );
    assert_eq!(human.status, 0);
    cli::assert_cli_text_golden(
        "agent_list_text",
        &cli::run_text(&human),
        &[(
            fs::canonicalize(&root).unwrap().to_str().unwrap(),
            "<repository>",
        )],
    );

    // Publication off: the setting of the registration, not the file's.
    world.publish_tip();
    items::index(world.fixture.data.path())
        .execute("UPDATE repositories SET publication = 'off'", [])
        .unwrap();
    assert_eq!(world.published(), nothing_in(&mixed));

    // A repository with no publication remote at all.
    let local = World::new();
    local.commit_files(&[(a.clone(), &agent_file(take, "Work.\n"))], 1);
    assert_eq!(
        local.published(),
        published(&[(WORKFLOW_PATH, Value::Null), (&a, Value::Null)])
    );
}

/// `rows` with every value null.
fn nothing_in(rows: &BTreeMap<String, Value>) -> BTreeMap<String, Value> {
    rows.keys()
        .map(|path| (path.clone(), Value::Null))
        .collect()
}

/// What a repository holds, as a read could change it: its refs, its status
/// and the text of its definition files in the working tree.
/// Its refs, its status entries and the text of its definition files.
type State = (Vec<(String, git2::Oid)>, Vec<(String, u32)>, Vec<String>);

fn state_of(world: &World) -> State {
    let repository = &world.fixture.repo.repository;
    let refs = repository
        .references()
        .unwrap()
        .map(|reference| {
            let reference = reference.unwrap();
            (
                reference.name().unwrap().to_owned(),
                reference.target().unwrap_or_else(git2::Oid::zero),
            )
        })
        .collect();
    let statuses = repository
        .statuses(None)
        .unwrap()
        .iter()
        .map(|entry| (entry.path().unwrap().to_owned(), entry.status().bits()))
        .collect();
    let files = [WORKFLOW_PATH, AGENT_PATH]
        .iter()
        .map(|path| fs::read_to_string(world.fixture.repo.root.join(path)).unwrap_or_default())
        .collect();
    (refs, statuses, files)
}

/// Decision 10: the reads need no checkout, a clean tree or any mode. Each
/// row reads the primary branch as it is committed, and changes nothing.
#[test]
fn the_agent_reads_need_no_checkout_and_work_in_any_mode() {
    struct Row {
        label: &'static str,
        arrange: fn(&World),
        /// The agents the primary branch holds once arranged.
        agents: &'static [&'static str],
    }
    let rows = [
        Row {
            label: "the root is on another branch, and the primary has moved on",
            arrange: |world| {
                let repository = &world.fixture.repo.repository;
                // The branch `other` is where the primary was before the
                // agent `late` was committed to it.
                let before = repository.head().unwrap().peel_to_commit().unwrap();
                repository.branch("other", &before, false).unwrap();
                world.commit_files(
                    &[(
                        agent_path("late"),
                        &agent_file("take:\n  - queue: [x]\n", "Late.\n"),
                    )],
                    5,
                );
                repository.set_head("refs/heads/other").unwrap();
            },
            agents: &["late", "reviewer"],
        },
        Row {
            label: "the working tree is dirty",
            arrange: |world| {
                let root = &world.fixture.repo.root;
                items::write(root, WORKFLOW_PATH, "this is not a workflow");
                items::write(root, AGENT_PATH, "---\nnot an agent\n");
                items::write(root, "untracked.txt", "x\n");
            },
            agents: &["reviewer"],
        },
        Row {
            label: "the repository works by pull requests",
            arrange: |world| {
                support::commit_tracked_configuration(
                    &world.fixture.repo,
                    PULL_REQUEST_CONFIGURATION,
                );
            },
            agents: &["reviewer"],
        },
    ];
    for row in rows {
        let world = World::new();
        world.commit_files(
            &[(
                AGENT_PATH.to_owned(),
                &agent_file("take:\n  - queue: [build]\n", "Review it.\n"),
            )],
            1,
        );
        (row.arrange)(&world);
        let before = state_of(&world);

        let list = world.list();
        let names: Vec<_> = list["data"]["agents"]
            .as_array()
            .unwrap()
            .iter()
            .map(|agent| agent["name"].as_str().unwrap().to_owned())
            .collect();
        assert_eq!(names, row.agents, "{}: {list}", row.label);
        assert_eq!(
            list["data"]["workflow"]["approval"], "review",
            "{}",
            row.label
        );
        let shown = world.read("show", &["--name", "reviewer"], "agent_show.schema.json");
        assert_eq!(shown["data"]["valid"], true, "{}: {shown}", row.label);
        let checked = world.read("check", &[], "agent_check.schema.json");
        assert_eq!(checked["data"]["valid"], true, "{}: {checked}", row.label);

        assert_eq!(
            state_of(&world),
            before,
            "{}: the reads changed nothing",
            row.label
        );
    }
}

/// `agent show` gives the file as it is committed, and its observation is
/// what `agent save` accepts: the save lands, and the show after it says the
/// new file.
#[test]
fn agent_show_gives_an_observation_agent_save_accepts() {
    let world = World::new();
    world.write(
        ("agent", "add"),
        REQUESTS[0],
        &json!({
            "name": "reviewer",
            "harness": "claude",
            "model": "opus",
            "may_set": ["open"],
            "take": [
                {"queue": ["build"], "metadata": [{"key": "wave", "value": "07"}], "priority": [1, 2]},
                {"status": ["open"], "no_assignee": true, "person_commented_since": true, "changed_since": "reviewer"}
            ],
            "body": "Review {ticket}.\nSecond line.\n",
        }),
        0,
        "ok",
    );
    let shown = world.read("show", &["--name", "reviewer"], "agent_show.schema.json");
    let data = &shown["data"];
    assert_eq!(data["harness"], "claude", "{shown}");
    assert_eq!(data["model"], "opus", "{shown}");
    assert_eq!(data["may_set"], json!(["open"]), "{shown}");
    assert_eq!(data["body"], "Review {ticket}.\nSecond line.\n", "{shown}");
    assert_eq!(data["published"], Value::Null, "{shown}");
    assert_eq!(data["valid"], true, "{shown}");
    assert_eq!(data["problems"], json!([]), "{shown}");
    assert_eq!(
        data["take"][0],
        json!({
            "queue": ["build"], "status": null, "type": null, "project": null,
            "team": null, "assignee": null, "no_assignee": null, "priority": [1, 2],
            "metadata": [{"key": "wave", "value": "07"}],
            "person_commented_since": null, "changed_since": null
        }),
        "{shown}"
    );
    assert_eq!(data["take"][1]["no_assignee"], true, "{shown}");
    assert_eq!(data["take"][1]["changed_since"], "reviewer", "{shown}");
    // The digest is the file's: what the write reported, and the observation
    // is its text.
    let digest = data["digest"].as_str().unwrap().to_owned();
    assert_eq!(data["observation"], digest.as_str(), "{shown}");
    let committed = world.committed(world.head(), AGENT_PATH).unwrap();
    assert_eq!(digest, blake3::hash(&committed).to_hex().to_string());
    golden("agent_show", &shown, &world.fixture.repo.root);

    let saved = world.write(
        ("agent", "save"),
        REQUESTS[1],
        &json!({"name": "reviewer", "observation": digest, "body": "Again.\n"}),
        0,
        "ok",
    );
    assert_eq!(saved["data"]["change"], "changed", "{saved}");
    let again = world.read("show", &["--name", "reviewer"], "agent_show.schema.json");
    assert_eq!(again["data"]["body"], "Again.\n", "{again}");
    assert_ne!(again["data"]["digest"], digest.as_str(), "{again}");
    // The old observation is not accepted any more.
    let refused = world.write(
        ("agent", "save"),
        REQUESTS[2],
        &json!({"name": "reviewer", "observation": digest, "body": "Once more.\n"}),
        3,
        "external_change",
    );
    assert!(refused["data"].is_null(), "{refused}");
    // An agent the set does not have is path_not_found.
    let missing = checked(
        &[
            "agent",
            "show",
            "--repo",
            world.root(),
            "--name",
            "nobody",
            "--json",
        ],
        &world.fixture.env,
        &[],
        2,
        "path_not_found",
        None,
    );
    assert!(missing["data"].is_null(), "{missing}");
}

/// `agent check` answers `ok` whatever the set holds, names every problem,
/// and says what governs the root: here a second registration of the data
/// directory serves the root's URL, so the root is contested.
#[test]
fn agent_check_names_every_problem_and_answers_ok() {
    let world = World::publishing();
    // An invalid workflow (its approval is no status) and two agents that
    // are invalid in themselves, one by a missing key and one by an
    // unknown status.
    world.commit_files(
        &[
            (
                WORKFLOW_PATH.to_owned(),
                "statuses = [\"open\"]\napproval = \"gone\"\nserves = [\"ssh://git@example.com/org/nowhere.git\"]\n",
            ),
            (agent_path("one"), &agent_file("", "One.\n")),
            (
                agent_path("two"),
                &agent_file("take:\n  - status: [nope]\n", "Two.\n"),
            ),
            (".manyhands/factory/notes.txt".to_owned(), "x\n"),
        ],
        1,
    );
    let checked = world.read("check", &[], "agent_check.schema.json");
    let data = &checked["data"];
    assert_eq!(data["valid"], false, "{checked}");
    let problems: Vec<(String, String, Value)> = data["problems"]
        .as_array()
        .unwrap()
        .iter()
        .map(|problem| {
            (
                problem["path"].as_str().unwrap().to_owned(),
                problem["code"].as_str().unwrap().to_owned(),
                problem["key"].clone(),
            )
        })
        .collect();
    assert_eq!(
        problems,
        [
            (
                WORKFLOW_PATH.into(),
                "unknown_status".into(),
                json!("approval")
            ),
            (agent_path("one"), "missing_key".into(), json!("take")),
            // The workflow does not parse, so `two` is not checked against it.
            (
                ".manyhands/factory/notes.txt".into(),
                "unexpected_path".into(),
                Value::Null
            ),
            // The workflow still serves what it names, and nothing is there.
            (
                WORKFLOW_PATH.into(),
                "unmatched_url".into(),
                json!("serves[0]")
            ),
        ],
        "{checked}"
    );
    assert_eq!(data["governance"]["state"], "governed", "{checked}");

    // A hub of the same data directory serving this URL contests the root.
    let hub = support::born_repository();
    support::commit_tracked_configuration(&hub, PUBLISHING_CONFIGURATION);
    hub.repository
        .remote("origin", "ssh://git@example.com/org/hub.git")
        .unwrap();
    items::write(
        &hub.root,
        WORKFLOW_PATH,
        &format!("statuses = [\"open\"]\napproval = \"open\"\nserves = [\"{URL}\"]\n"),
    );
    items::commit(&hub, &[WORKFLOW_PATH], items::COMMITTED_AT);
    manyhands::repository::RepositoryService::open_at(world.fixture.data.path())
        .unwrap()
        .enable(manyhands::repository::EnableRepositoryRequest {
            root: hub.root.clone(),
            primary_branch: "main".to_owned(),
            identity: None,
            operation_id: manyhands::repository::OperationId::new(),
        })
        .unwrap();
    let contested = world.read("check", &[], "agent_check.schema.json");
    let governance = &contested["data"]["governance"];
    assert_eq!(governance["state"], "conflict", "{contested}");
    assert_eq!(governance["complete"], true, "{contested}");
    let mut sources: Vec<String> = governance["sources"]
        .as_array()
        .unwrap()
        .iter()
        .map(|source| source.as_str().unwrap().to_owned())
        .collect();
    sources.sort();
    let mut both = vec![
        fs::canonicalize(&world.fixture.repo.root)
            .unwrap()
            .to_str()
            .unwrap()
            .to_owned(),
        fs::canonicalize(&hub.root)
            .unwrap()
            .to_str()
            .unwrap()
            .to_owned(),
    ];
    both.sort();
    assert_eq!(sources, both, "{contested}");
    golden_with_hub(
        "agent_check",
        &contested,
        &world.fixture.repo.root,
        &hub.root,
    );
    // The root's list says what it contests: itself, with the hub.
    let list = world.list();
    assert_eq!(list["data"]["covers"][0]["state"], "conflict", "{list}");
}

/// The golden of a read that names a second repository: both roots are
/// placeholders, in the order of their paths so that the temporary
/// directories' names do not decide it.
fn golden_with_hub(name: &str, value: &Value, root: &std::path::Path, hub: &std::path::Path) {
    let mut text = serde_json::to_value(value).unwrap();
    let root = fs::canonicalize(root).unwrap().to_str().unwrap().to_owned();
    let hub = fs::canonicalize(hub).unwrap().to_str().unwrap().to_owned();
    if let Some(sources) = text["data"]["governance"]["sources"].as_array_mut() {
        sources.sort_by_key(|source| source == hub.as_str());
    }
    cli::assert_cli_golden(
        name,
        &text,
        &[(root.as_str(), "<repository>"), (hub.as_str(), "<hub>")],
    );
}

#[test]
fn a_repository_without_definitions_lists_nothing() {
    // A registered repository whose primary commits a configuration and no
    // factory directory.
    let bare = Fixture::new();
    support::commit_tracked_configuration(&bare.repo, &support::config_source());
    let root = bare.repo.root.to_str().unwrap();
    let read = |verb: &str, extra: &[&str], status, code, schema| {
        let mut args = vec!["agent", verb, "--repo", root];
        args.extend_from_slice(extra);
        args.push("--json");
        checked(&args, &bare.env, &[], status, code, schema)
    };
    let list = read("list", &[], 0, "ok", Some("agent_list.schema.json"));
    let data = &list["data"];
    assert_eq!(data["files"], json!([]), "{list}");
    assert_eq!(data["workflow"], Value::Null, "{list}");
    assert_eq!(data["agents"], json!([]), "{list}");
    assert_eq!(data["covers"], json!([]), "{list}");
    assert_eq!(data["governance"]["state"], "none", "{list}");
    assert_eq!(data["governance"]["complete"], true, "{list}");
    let check = read("check", &[], 0, "ok", Some("agent_check.schema.json"));
    assert_eq!(check["data"]["valid"], true, "{check}");
    assert_eq!(check["data"]["problems"], json!([]), "{check}");
    read("show", &["--name", "any"], 2, "path_not_found", None);

    // A factory directory holding only a stray path is no set, yet `agent
    // check` still lists the path's `unexpected_path` and the root stays
    // valid, since that problem invalidates nothing.
    let stray = Fixture::new();
    support::commit_tracked_configuration(&stray.repo, &support::config_source());
    let readme = ".manyhands/factory/README.md";
    items::write(&stray.repo.root, readme, "Notes.\n");
    items::commit(&stray.repo, &[readme], items::COMMITTED_AT);
    let stray_root = stray.repo.root.to_str().unwrap();
    let check = checked(
        &["agent", "check", "--repo", stray_root, "--json"],
        &stray.env,
        &[],
        0,
        "ok",
        Some("agent_check.schema.json"),
    );
    assert_eq!(check["data"]["valid"], true, "{check}");
    assert_eq!(
        check["data"]["problems"],
        json!([{ "path": readme, "code": "unexpected_path", "key": null }]),
        "{check}"
    );
}

/// Human output prints a prompt's control characters escaped, line by line:
/// an escape sequence in a body never reaches the terminal.
#[test]
fn a_prompt_s_control_characters_are_escaped() {
    let world = World::new();
    world.commit_files(
        &[(
            AGENT_PATH.to_owned(),
            &agent_file(
                "take:\n  - queue: [build]\n",
                "Be \x1b[31mred\x1b[0m.\r\nSecond\tline \u{7}.\n",
            ),
        )],
        1,
    );
    let shown = run(
        &[
            "agent",
            "show",
            "--repo",
            world.root(),
            "--name",
            "reviewer",
        ],
        &world.fixture.env,
        &[],
    );
    assert_eq!(shown.status, 0);
    let text = cli::stdout(&shown);
    assert!(!text.contains('\x1b'), "{text:?}");
    assert!(!text.contains('\u{7}') && !text.contains('\r') && !text.contains('\t'));
    assert!(text.contains("Be \\u{1b}[31mred\\u{1b}[0m.\\r"), "{text}");
    assert!(text.contains("Second\\tline \\u{7}."), "{text}");
    // Line by line: the body's two lines are two lines of output.
    let body: Vec<&str> = text
        .lines()
        .skip_while(|line| *line != "Body:")
        .skip(1)
        .collect();
    assert_eq!(body.len(), 2, "{text}");
    // The JSON keeps the bytes, escaped as JSON escapes them.
    let json = world.read("show", &["--name", "reviewer"], "agent_show.schema.json");
    assert_eq!(
        json["data"]["body"],
        "Be \u{1b}[31mred\u{1b}[0m.\r\nSecond\tline \u{7}.\n"
    );
}

// ---- `queue list` and `queue show` (K-12) ----

const TICKET_D: &str = "01ARZ3NDEKTSV4RRFFQ69G5FC3";

impl World {
    fn service(&self) -> manyhands::repository::RepositoryService {
        manyhands::repository::RepositoryService::open_at(self.fixture.data.path()).unwrap()
    }

    /// Registers `repository` in this world's data directory.
    fn register(&self, repository: &support::TestRepository) {
        self.service()
            .enable(manyhands::repository::EnableRepositoryRequest {
                root: repository.root.clone(),
                primary_branch: "main".to_owned(),
                identity: None,
                operation_id: manyhands::repository::OperationId::new(),
            })
            .unwrap();
    }

    /// A second repository, registered, with `workflow` committed when given.
    fn second(&self, workflow: Option<&str>) -> support::TestRepository {
        let repository = support::born_repository();
        support::commit_tracked_configuration(&repository, PUBLISHING_CONFIGURATION);
        repository
            .repository
            .remote("origin", "ssh://git@example.com/org/hub.git")
            .unwrap();
        if let Some(workflow) = workflow {
            items::write(&repository.root, WORKFLOW_PATH, workflow);
            items::commit(&repository, &[WORKFLOW_PATH], items::COMMITTED_AT);
        }
        self.register(&repository);
        repository
    }

    /// Commits tickets (an ID, a title and more front matter) to a
    /// registered repository's primary and refreshes its index.
    fn tickets(&self, repository: &support::TestRepository, tickets: &[(&str, &str, &str)]) {
        let paths: Vec<String> = tickets
            .iter()
            .map(|(id, title, extra)| {
                let path = items::ticket_path(id);
                items::write(
                    &repository.root,
                    &path,
                    &items::ticket_source(id, title, extra),
                );
                path
            })
            .collect();
        let paths: Vec<&str> = paths.iter().map(String::as_str).collect();
        items::commit(repository, &paths, items::COMMITTED_AT + 5);
        items::refresh_completely(&self.service(), &repository.root);
    }

    fn queue(&self, args: &[&str], status: i32, code: &str, schema: Option<&str>) -> Value {
        let mut all = vec!["queue"];
        all.extend_from_slice(args);
        all.push("--json");
        checked(&all, &self.fixture.env, &[], status, code, schema)
    }
}

fn canonical(path: &std::path::Path) -> String {
    fs::canonicalize(path).unwrap().to_str().unwrap().to_owned()
}

/// A golden of a read over registered roots: each root a placeholder, and
/// the repositories of each queue in the order of the placeholders, so that
/// the temporary directories' names do not decide it.
fn golden_over_roots(name: &str, value: &Value, roots: &[(String, &str)]) {
    let mut value = value.clone();
    let label = |root: &Value| {
        roots
            .iter()
            .find(|(path, _)| root.as_str() == Some(path))
            .map_or("", |(_, label)| *label)
    };
    let sort = |list: Option<&mut Value>| {
        if let Some(list) = list.and_then(Value::as_array_mut) {
            list.sort_by_key(|entry| label(&entry["root"]));
        }
    };
    let data = &mut value["data"];
    sort(data.get_mut("repositories"));
    sort(data.get_mut("unreadable"));
    if let Some(queues) = data.get_mut("queues").and_then(Value::as_array_mut) {
        for queue in queues {
            sort(queue.get_mut("repositories"));
        }
    }
    let placeholders: Vec<(&str, &str)> = roots
        .iter()
        .map(|(path, label)| (path.as_str(), *label))
        .collect();
    cli::assert_cli_golden(name, &value, &placeholders);
}

/// Two registrations' open tickets of one queue are one list in ready order:
/// the priority-1 tickets first, by ID across the repositories, then
/// priority 2, then the ticket with none. A closed ticket and a ticket of
/// another queue are not in it.
#[test]
fn queue_show_merges_two_repositories_in_ready_order() {
    let world = World::new();
    let second = world.second(None);
    // Priorities 2, none, 1 here and 1 there: an ID order within each
    // repository's list would put FC3 before FC1.
    world.tickets(
        &world.fixture.repo,
        &[
            (items::TICKET_A, "None", "queue: build\n"),
            (items::TICKET_C, "Two", "queue: build\npriority: 2\n"),
            (TICKET_D, "One here", "queue: build\npriority: 1\n"),
            (
                "01ARZ3NDEKTSV4RRFFQ69G5FC4",
                "Elsewhere",
                "queue: docs\npriority: 0\n",
            ),
            (
                "01ARZ3NDEKTSV4RRFFQ69G5FC5",
                "Done",
                &format!("queue: build\npriority: 0\n{}", items::CLOSURE),
            ),
        ],
    );
    world.tickets(
        &second,
        &[(
            items::TICKET_B,
            "\"One there \\u001b[31m\"",
            "queue: build\npriority: 1\n",
        )],
    );

    let shown = world.queue(
        &["show", "--name", "build"],
        0,
        "ok",
        Some("queue_show.schema.json"),
    );
    let data = &shown["data"];
    assert_eq!(data["name"], "build", "{shown}");
    let tickets: Vec<(&str, Option<u64>, &str)> = data["tickets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|ticket| {
            (
                ticket["id"].as_str().unwrap(),
                ticket["priority"].as_u64(),
                ticket["readiness"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        tickets,
        [
            (items::TICKET_B, Some(1), "ready"),
            (TICKET_D, Some(1), "ready"),
            (items::TICKET_C, Some(2), "ready"),
            (items::TICKET_A, None, "ready"),
        ],
        "{shown}"
    );
    assert_eq!(
        data["tickets"][0]["root"],
        canonical(&second.root),
        "{shown}"
    );
    assert_eq!(
        data["tickets"][1]["root"],
        canonical(&world.fixture.repo.root),
        "{shown}"
    );
    assert_eq!(data["tickets"][1]["closing"], false, "{shown}");
    assert_eq!(data["tickets"][1]["status"], "open", "{shown}");
    assert_eq!(data["unreadable"], json!([]), "{shown}");
    // Each repository the queue is declared in or has tickets in.
    let counts: BTreeMap<&str, u64> = data["repositories"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| {
            (
                entry["root"].as_str().unwrap(),
                entry["open"].as_u64().unwrap(),
            )
        })
        .collect();
    let here = canonical(&world.fixture.repo.root);
    let there = canonical(&second.root);
    assert_eq!(
        counts,
        BTreeMap::from([(here.as_str(), 3), (there.as_str(), 1)]),
        "{shown}"
    );
    golden_over_roots(
        "queue_show",
        &shown,
        &[(here.clone(), "<repository>"), (there.clone(), "<other>")],
    );

    // Human output prints each ticket on a line, with no control character
    // of a title reaching the terminal.
    let human = run(
        &["queue", "show", "--name", "build"],
        &world.fixture.env,
        &[],
    );
    assert_eq!(human.status, 0);
    let text = cli::stdout(&human);
    assert!(text.contains(items::TICKET_B), "{text}");
    assert!(!text.contains('\u{1b}'), "{text:?}");
    assert!(text.contains("\\u{1b}[31m"), "{text}");
}

/// The human `queue show` row of a ticket is pinned whole, so that a change
/// to its text fails here and is made here with it.
#[test]
fn queue_show_human_ticket_row_is_pinned() {
    let world = World::new();
    world.tickets(
        &world.fixture.repo,
        &[(
            items::TICKET_A,
            "Pinned",
            "queue: build\npriority: 3\nassignee: Ada Lovelace <ada@example.invalid>\nworker: Hopper <noreply@manyhands.invalid>\nworker_since: 2026-12-14T00:31:35Z\n",
        )],
    );
    let human = run(
        &["queue", "show", "--name", "build"],
        &world.fixture.env,
        &[],
    );
    assert_eq!(human.status, 0);
    let text = cli::stdout(&human);
    let row = text
        .lines()
        .find(|line| line.starts_with("ticket  "))
        .unwrap_or_else(|| panic!("no ticket row in {text}"));
    let root = canonical(&world.fixture.repo.root);
    assert_eq!(
        row,
        format!(
            "ticket  {}  -  open  ready  priority=3  assignee=Ada Lovelace <ada@example.invalid>  worker=Hopper <noreply@manyhands.invalid>  {root}  Pinned",
            items::TICKET_A
        ),
        "{text}"
    );
}

/// Each queue appears once with, per repository, the owners the covering
/// workflows give it (several in a conflict, none when nothing declares it)
/// and its count of open tickets.
#[test]
fn queue_list_gives_owners_and_marks_undeclared_queues() {
    let world = World::publishing();
    // The hub's workflow serves the root, whose own workflow declares
    // `build` too: the root is in conflict, and `build` has both owners.
    let hub = world.second(Some(&format!(
        "statuses = [\"open\"]\napproval = \"open\"\nserves = [\"{URL}\"]\n\n[[queue]]\nname = \"build\"\nowner = \"Hub <h@x.io>\"\n\n[[queue]]\nname = \"hubonly\"\nowner = \"Hub <h@x.io>\"\n"
    )));
    world.tickets(
        &world.fixture.repo,
        &[
            (items::TICKET_A, "Build", "queue: build\n"),
            (items::TICKET_B, "Ghost", "queue: ghost\n"),
            (items::TICKET_C, "Ghost too", "queue: ghost\n"),
            (TICKET_D, "No queue", ""),
        ],
    );
    let listed = world.queue(&["list"], 0, "ok", Some("queue_list.schema.json"));
    let here = canonical(&world.fixture.repo.root);
    let there = canonical(&hub.root);
    let rows: BTreeMap<(String, String), (Vec<String>, bool, u64)> = listed["data"]["queues"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|queue| {
            queue["repositories"]
                .as_array()
                .unwrap()
                .iter()
                .map(move |entry| {
                    (
                        (
                            queue["name"].as_str().unwrap().to_owned(),
                            entry["root"].as_str().unwrap().to_owned(),
                        ),
                        (
                            entry["owners"]
                                .as_array()
                                .unwrap()
                                .iter()
                                .map(|owner| owner.as_str().unwrap().to_owned())
                                .collect(),
                            entry["declared"].as_bool().unwrap(),
                            entry["open"].as_u64().unwrap(),
                        ),
                    )
                })
        })
        .collect();
    let alice = "Alice <a@x.io>".to_owned();
    let hub_owner = "Hub <h@x.io>".to_owned();
    let expected = BTreeMap::from([
        // The conflict: the root's own owner and the hub's, sorted.
        (
            ("build".to_owned(), here.clone()),
            (vec![alice.clone(), hub_owner.clone()], true, 1),
        ),
        (
            ("build".to_owned(), there.clone()),
            (vec![hub_owner.clone()], true, 0),
        ),
        // Open tickets and no workflow that declares the queue.
        (("ghost".to_owned(), here.clone()), (vec![], false, 2)),
        // Declared and empty, where the hub covers.
        (
            ("hubonly".to_owned(), here.clone()),
            (vec![hub_owner.clone()], true, 0),
        ),
        (
            ("hubonly".to_owned(), there.clone()),
            (vec![hub_owner], true, 0),
        ),
    ]);
    assert_eq!(rows, expected, "{listed}");
    let names: Vec<&str> = listed["data"]["queues"]
        .as_array()
        .unwrap()
        .iter()
        .map(|queue| queue["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["build", "ghost", "hubonly"], "{listed}");
    assert_eq!(listed["data"]["unreadable"], json!([]), "{listed}");
    golden_over_roots(
        "queue_list",
        &listed,
        &[(here, "<repository>"), (there, "<hub>")],
    );
}

/// A registration whose root is gone is listed with its code, and the other
/// registrations are still given, by both reads.
#[test]
fn an_unreadable_repository_is_listed_and_the_rest_given() {
    let world = World::new();
    world.tickets(
        &world.fixture.repo,
        &[(items::TICKET_A, "Build", "queue: build\n")],
    );
    let gone = world.second(None);
    let gone_root = canonical(&gone.root);
    fs::remove_dir_all(&gone.root).unwrap();
    let here = canonical(&world.fixture.repo.root);

    let listed = world.queue(&["list"], 0, "ok", Some("queue_list.schema.json"));
    assert_eq!(
        listed["data"]["unreadable"],
        json!([{"root": gone_root, "code": "repository_inaccessible"}]),
        "{listed}"
    );
    assert_eq!(listed["data"]["queues"][0]["name"], "build", "{listed}");
    assert_eq!(
        listed["data"]["queues"][0]["repositories"][0]["root"], here,
        "{listed}"
    );
    let shown = world.queue(
        &["show", "--name", "build"],
        0,
        "ok",
        Some("queue_show.schema.json"),
    );
    assert_eq!(
        shown["data"]["unreadable"],
        json!([{"root": gone_root, "code": "repository_inaccessible"}]),
        "{shown}"
    );
    assert_eq!(
        shown["data"]["tickets"][0]["id"],
        items::TICKET_A,
        "{shown}"
    );
}

/// A name that is no queue name is refused, whatever the registrations hold.
#[test]
fn queue_show_refuses_an_invalid_name() {
    let world = World::new();
    world.queue(
        &["show", "--name", "bad\u{7}name"],
        2,
        "invalid_input",
        None,
    );
    world.queue(&["show", "--name", ""], 2, "invalid_input", None);
    // `--repo` is refused by both verbs: they read every registration.
    for args in [
        &["queue", "list", "--repo", world.root(), "--json"][..],
        &[
            "queue",
            "show",
            "--name",
            "build",
            "--repo",
            world.root(),
            "--json",
        ][..],
    ] {
        let refused = run(args, &world.fixture.env, &[]);
        assert_eq!(refused.status, 2);
        assert_eq!(cli::json(&refused)["code"], "usage_error");
    }
}

// ---- `factory approve` (K-14) ----

/// Registers `repository` in the registry of the data directory `data`.
fn register_in(data: &std::path::Path, repository: &support::TestRepository) {
    manyhands::repository::RepositoryService::open_at(data)
        .unwrap()
        .enable(manyhands::repository::EnableRepositoryRequest {
            root: repository.root.clone(),
            primary_branch: "main".to_owned(),
            identity: None,
            operation_id: manyhands::repository::OperationId::new(),
        })
        .unwrap();
}

/// Commits `put` (a path and its text) and removes `remove`, on the primary
/// of `repository`, `at` seconds after the epoch the fixtures use; the
/// publication remote's tracking ref follows when `track` is set.
fn commit_changes(
    repository: &support::TestRepository,
    put: &[(&str, &str)],
    remove: &[&str],
    at: i64,
    track: bool,
) {
    for (path, text) in put {
        items::write(&repository.root, path, text);
    }
    let mut index = repository.repository.index().unwrap();
    index.read(true).unwrap();
    for (path, _) in put {
        index.add_path(std::path::Path::new(path)).unwrap();
    }
    for path in remove {
        index.remove_path(std::path::Path::new(path)).unwrap();
        fs::remove_file(repository.root.join(path)).unwrap();
    }
    index.write().unwrap();
    let tree = repository
        .repository
        .find_tree(index.write_tree().unwrap())
        .unwrap();
    let parent = repository
        .repository
        .head()
        .unwrap()
        .peel_to_commit()
        .unwrap();
    let signature = git2::Signature::new(
        "Manyhands Test",
        "manyhands-test@example.invalid",
        &git2::Time::new(items::COMMITTED_AT + at, 0),
    )
    .unwrap();
    let commit = repository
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
    if track {
        repository
            .repository
            .reference("refs/remotes/origin/main", commit, true, "fixture")
            .unwrap();
    }
}

fn factory_args<'a>(extra: &[&'a str]) -> Vec<&'a str> {
    let mut args = vec!["factory", "approve"];
    args.extend_from_slice(extra);
    args.push("--json");
    args
}

/// `factory approve` in JSON mode, with the data checked against its schema
/// when the answer carries any.
fn factory_run(env: &CliEnv, extra: &[&str], status: i32, code: &str) -> Value {
    checked(
        &factory_args(extra),
        env,
        &[],
        status,
        code,
        (status == 0).then_some("factory_approve.schema.json"),
    )
}

fn entry<'a>(list: &'a [Value], path: &str) -> &'a Value {
    list.iter()
        .find(|entry| entry["path"] == path)
        .unwrap_or_else(|| panic!("no entry for {path} in {list:?}"))
}

/// A factory directory with a registry of its own, holding one registered
/// clone, its publication remote's tracking ref at a hand-written tip that
/// commits a workflow and an agent. The CLI's own data directory is another.
struct Approvals {
    factory: tempfile::TempDir,
    hub: support::TestRepository,
    env: CliEnv,
    _own: tempfile::TempDir,
}

const APPROVED_AGENT: &str =
    "---\nharness: claude\ntake:\n  - queue: [build]\n---\nBe \x1b[31mred\x1b[0m.\0 after a NUL.\n";

impl Approvals {
    fn new() -> Self {
        let hub = support::born_repository();
        support::commit_tracked_configuration(&hub, PUBLISHING_CONFIGURATION);
        hub.repository.remote("origin", URL).unwrap();
        let factory = tempfile::tempdir().unwrap();
        register_in(&factory.path().join("data"), &hub);
        commit_changes(
            &hub,
            &[(WORKFLOW_PATH, WORKFLOW), (AGENT_PATH, APPROVED_AGENT)],
            &[],
            1,
            true,
        );
        let own = tempfile::tempdir().unwrap();
        let env = CliEnv::new(own.path().to_owned())
            .with_factory_dir(fs::canonicalize(factory.path()).unwrap());
        Self {
            factory,
            hub,
            env,
            _own: own,
        }
    }

    fn source(&self) -> RepositoryUrl {
        RepositoryUrl::parse(URL).unwrap()
    }

    fn list(&self) -> Value {
        factory_run(&self.env, &[], 0, "ok")
    }

    fn approve(&self, digest: &str, status: i32, code: &str) -> Value {
        factory_run(&self.env, &["--digest", digest], status, code)
    }

    /// What the store holds for `path`.
    fn row(&self, path: &str) -> Option<manyhands::factory::Approval> {
        FactoryStore::open_existing(self.factory.path())
            .unwrap()?
            .approved(&self.source(), path)
            .unwrap()
    }

    /// A golden with the factory directory and the clone as placeholders.
    fn golden(&self, name: &str, value: &Value) {
        let factory = fs::canonicalize(self.factory.path()).unwrap();
        let hub = fs::canonicalize(&self.hub.root).unwrap();
        cli::assert_cli_golden(
            name,
            value,
            &[
                (factory.to_str().unwrap(), "<factory>"),
                (hub.to_str().unwrap(), "<hub>"),
            ],
        );
    }
}

fn waiting_of(value: &Value) -> Vec<Value> {
    value["data"]["waiting"].as_array().unwrap().clone()
}

/// Each file waiting at the published tip is listed once, with its change
/// and a diff from empty; a clone with no published primary is `unread` and
/// its approvals are not offered as removals; the diff's control characters
/// are escaped in human output (ruling 0-2).
#[test]
fn factory_approve_lists_each_waiting_file_with_its_diff() {
    let a = Approvals::new();
    // A second clone, with a different source whose workflow is approved,
    // and no published primary.
    let unpublished = support::born_repository();
    support::commit_tracked_configuration(&unpublished, PUBLISHING_CONFIGURATION);
    unpublished
        .repository
        .remote("origin", "ssh://git@example.com/org/unpublished.git")
        .unwrap();
    register_in(&a.factory.path().join("data"), &unpublished);
    let other = RepositoryUrl::parse("ssh://git@example.com/org/unpublished.git").unwrap();
    FactoryStore::open_or_create(a.factory.path())
        .unwrap()
        .approve(
            &other,
            WORKFLOW_PATH,
            WORKFLOW.as_bytes(),
            DefinitionDigest::of(WORKFLOW.as_bytes()),
            manyhands::factory::PriorState::Absent,
            ApprovedBy::Write,
            time::OffsetDateTime::from_unix_timestamp(1_800_000_000).unwrap(),
        )
        .unwrap();

    let json = a.list();
    let waiting = waiting_of(&json);
    assert_eq!(waiting.len(), 2, "{json}");
    for (path, text) in [(WORKFLOW_PATH, WORKFLOW), (AGENT_PATH, APPROVED_AGENT)] {
        let found = entry(&waiting, path);
        assert_eq!(found["change"], "added", "{json}");
        assert_eq!(found["approved_digest"], Value::Null, "{json}");
        assert_eq!(found["source"], a.source().as_str(), "{json}");
        assert_eq!(
            found["digest"],
            DefinitionDigest::of(text.as_bytes()).to_hex(),
            "{json}"
        );
        assert_eq!(found["roots"], json!([canonical(&a.hub.root)]), "{json}");
        let diff = found["diff"].as_str().unwrap();
        assert!(diff.contains(&format!("+++ b/{path}\n")), "{diff}");
        // From empty: every content line is an addition, none a removal.
        for line in text.lines() {
            assert!(
                diff.lines().any(|added| added == format!("+{line}")),
                "{diff}"
            );
        }
        assert!(
            !diff
                .lines()
                .any(|line| line.starts_with('-') && !line.starts_with("---")),
            "{diff}"
        );
    }
    // A NUL byte in the file does not hide its lines behind "Binary files".
    let diff = entry(&waiting, AGENT_PATH)["diff"].as_str().unwrap();
    assert!(!diff.contains("Binary files"), "{diff:?}");
    assert!(
        diff.lines()
            .any(|line| line == "+Be \u{1b}[31mred\u{1b}[0m.\0 after a NUL."),
        "{diff:?}"
    );
    // The unpublished clone is unread, and its approved workflow is not a
    // removal.
    assert_eq!(
        json["data"]["unread"],
        json!([{
            "root": canonical(&unpublished.root),
            "reason": "no_published_primary",
            "code": null,
        }]),
        "{json}"
    );
    assert_eq!(
        json["data"]["factory_directory"],
        json!({"path": canonical(a.factory.path()), "exists": true}),
        "{json}"
    );
    assert_eq!(json["data"]["approved"], json!([]), "{json}");
    // The golden has its roots in a fixed order.
    let mut golden = json.clone();
    golden["data"]["unread"][0]["root"] = json!("<unpublished>");
    let factory = canonical(a.factory.path());
    let hub = canonical(&a.hub.root);
    cli::assert_cli_golden(
        "factory_approve_list",
        &golden,
        &[(factory.as_str(), "<factory>"), (hub.as_str(), "<hub>")],
    );

    // Human output: each diff line on its line, escaped.
    let shown = run(&["factory", "approve"], &a.env, &[]);
    assert_eq!(shown.status, 0, "{}", cli::stderr(&shown));
    let text = cli::stdout(&shown);
    assert!(!text.contains('\x1b') && !text.contains('\0'), "{text:?}");
    assert!(!text.contains("Binary files"), "{text}");
    assert!(
        text.contains("+Be \\u{1b}[31mred\\u{1b}[0m.\\u{0} after a NUL."),
        "{text}"
    );
    assert!(
        text.lines()
            .any(|line| line.contains("+++ b/") && line.contains(AGENT_PATH)),
        "{text}"
    );
    let unpublished_root = canonical(&unpublished.root);
    cli::assert_cli_text_golden(
        "factory_approve_list_text",
        text,
        &[
            (factory.as_str(), "<factory>"),
            (hub.as_str(), "<hub>"),
            (unpublished_root.as_str(), "<unpublished>"),
        ],
    );
}

/// Approving a digest approves what waits under it and nothing else; the
/// same digest again is `already_applied`, also once the tracking ref moved;
/// a digest nothing holds, or that is not 64 lowercase hexadecimal
/// characters, is `invalid_input`; an approved workflow the tip no longer
/// holds, its whole factory directory deleted, is listed as a removal that
/// its own token approves and a retry of it is `already_applied`.
#[test]
fn factory_approve_by_digest_and_its_refusals() {
    let a = Approvals::new();
    let listed = waiting_of(&a.list());
    let workflow = entry(&listed, WORKFLOW_PATH)["digest"]
        .as_str()
        .unwrap()
        .to_owned();
    let agent = entry(&listed, AGENT_PATH)["digest"]
        .as_str()
        .unwrap()
        .to_owned();

    let approved = a.approve(&workflow, 0, "ok");
    assert_eq!(approved["outcome"], "success", "{approved}");
    let done = approved["data"]["approved"].as_array().unwrap();
    assert_eq!(done.len(), 1, "{approved}");
    assert_eq!(done[0]["path"], WORKFLOW_PATH, "{approved}");
    assert_eq!(done[0]["digest"], workflow.as_str(), "{approved}");
    let remaining = waiting_of(&approved);
    assert_eq!(remaining.len(), 1, "{approved}");
    assert_eq!(remaining[0]["path"], AGENT_PATH, "{approved}");
    a.golden("factory_approve", &approved);
    // The store holds the approved content, as approved by the owner.
    let row = a.row(WORKFLOW_PATH).expect("the workflow is approved");
    assert_eq!(row.digest.to_hex(), workflow);
    assert_eq!(row.content, WORKFLOW.as_bytes());
    assert_eq!(row.by, ApprovedBy::Approve);
    assert!(!row.removed);
    assert!(a.row(AGENT_PATH).is_none(), "the agent still waits");
    let listed = waiting_of(&a.list());
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0]["path"], AGENT_PATH);

    // Again: nothing to do, and said so.
    let again = a.approve(&workflow, 0, "already_applied");
    assert_eq!(again["outcome"], "noop", "{again}");
    assert_eq!(again["data"]["approved"], json!([]), "{again}");
    // The tracking ref moves to a newer workflow: the old digest is still
    // applied, and the newer version waits as a change from the approved one.
    let newer = format!("{WORKFLOW}\n[[queue]]\nname = \"test\"\nowner = \"Bob <b@x.io>\"\n");
    commit_changes(&a.hub, &[(WORKFLOW_PATH, &newer)], &[], 2, true);
    a.approve(&workflow, 0, "already_applied");
    let listed = waiting_of(&a.list());
    let changed = entry(&listed, WORKFLOW_PATH);
    assert_eq!(changed["change"], "changed", "{listed:?}");
    assert_eq!(changed["approved_digest"], workflow.as_str(), "{listed:?}");
    assert!(
        changed["diff"]
            .as_str()
            .unwrap()
            .contains("+name = \"test\"\n"),
        "{listed:?}"
    );

    // Refusals: a digest nothing holds, and every malformed one.
    for bad in [
        "a".repeat(64),
        agent.to_uppercase(),
        agent[..63].to_owned(),
        format!("{agent}0"),
        "xyz".to_owned(),
        String::new(),
    ] {
        let refused = a.approve(&bad, 2, "invalid_input");
        assert_eq!(refused["data"], Value::Null, "{bad}: {refused}");
    }
    assert!(a.row(AGENT_PATH).is_none(), "a refusal approves nothing");

    // Approve the newer workflow, then delete the whole factory directory at
    // the tip: the approved workflow is listed as a removal.
    let newer_digest = changed["digest"].as_str().unwrap().to_owned();
    a.approve(&newer_digest, 0, "ok");
    commit_changes(&a.hub, &[], &[WORKFLOW_PATH, AGENT_PATH], 3, true);
    let listed = waiting_of(&a.list());
    assert_eq!(listed.len(), 1, "{listed:?}");
    let removed = &listed[0];
    let token = DefinitionDigest::removal(
        &a.source(),
        WORKFLOW_PATH,
        &DefinitionDigest::from_hex(&newer_digest).unwrap(),
    )
    .to_hex();
    assert_eq!(removed["change"], "removed", "{listed:?}");
    assert_eq!(removed["digest"], token.as_str(), "{listed:?}");
    assert_eq!(
        removed["approved_digest"],
        newer_digest.as_str(),
        "{listed:?}"
    );
    assert!(
        removed["diff"]
            .as_str()
            .unwrap()
            .contains("-name = \"test\"\n"),
        "{listed:?}"
    );
    // The token approves the removal: a row that is kept.
    let done = a.approve(&token, 0, "ok");
    assert_eq!(done["data"]["approved"][0]["change"], "removed", "{done}");
    let row = a.row(WORKFLOW_PATH).expect("the removal is a row");
    assert!(row.removed);
    assert_eq!(row.digest.to_hex(), token);
    assert!(row.content.is_empty());
    assert_eq!(waiting_of(&a.list()), Vec::<Value>::new());
    a.approve(&token, 0, "already_applied");
}

/// With no factory directory the listing answers `ok` with `exists` false
/// and `--digest` answers `path_not_found`; neither creates the directory or
/// its `data`; a directory that is there with no registry is not filled in.
#[test]
fn factory_approve_without_a_factory_directory_creates_nothing() {
    let own = tempfile::tempdir().unwrap();
    let env = CliEnv::new(own.path().to_owned());
    let absent = env.home.path().join("no-factory-directory");
    let listed = factory_run(&env, &[], 0, "ok");
    assert_eq!(
        listed["data"]["factory_directory"],
        json!({"path": absent.to_str().unwrap(), "exists": false}),
        "{listed}"
    );
    assert_eq!(listed["data"]["waiting"], json!([]));
    assert_eq!(listed["data"]["unread"], json!([]));
    let refused = factory_run(&env, &["--digest", &"a".repeat(64)], 2, "path_not_found");
    assert_eq!(refused["data"], Value::Null, "{refused}");
    assert!(!absent.exists(), "the directory was created");
    assert!(!absent.join("data").exists());

    // The directory exists and is empty: nothing is created in it either.
    fs::create_dir(&absent).unwrap();
    let listed = factory_run(&env, &[], 0, "ok");
    assert_eq!(
        listed["data"]["factory_directory"]["exists"], true,
        "{listed}"
    );
    assert_eq!(listed["data"]["waiting"], json!([]));
    factory_run(&env, &["--digest", &"a".repeat(64)], 2, "invalid_input");
    assert_eq!(fs::read_dir(&absent).unwrap().count(), 0);
}

/// A definition write through the binary approves what it wrote when the
/// file it replaced was the approved version or absent; the next listing
/// does not show it. A hand commit that changes the file, then a save, is
/// `waiting`: the file is listed as changed.
#[test]
fn a_write_approves_what_it_wrote() {
    let factory = tempfile::tempdir().unwrap();
    let mut world = World::publishing();
    world.fixture.env = CliEnv::new(world.fixture.env.data.clone())
        .with_factory_dir(fs::canonicalize(factory.path()).unwrap());
    register_in(&factory.path().join("data"), &world.fixture.repo);
    world.publish_tip();

    let added = world.write(
        ("agent", "add"),
        REQUESTS[0],
        &agent("Review it.\n"),
        0,
        "ok",
    );
    assert_eq!(added["data"]["approval"], "recorded", "{added}");
    world.publish_tip();
    let listed = factory_run(&world.fixture.env, &[], 0, "ok");
    let paths: Vec<Value> = waiting_of(&listed)
        .iter()
        .map(|entry| entry["path"].clone())
        .collect();
    assert_eq!(paths, vec![json!(WORKFLOW_PATH)], "{listed}");

    // A hand commit changes the agent file, then a save changes it again.
    let by_hand = agent_file("take:\n  - queue: [build]\n", "By hand.\n");
    world.commit_files(&[(AGENT_PATH.to_owned(), &by_hand)], 2);
    let observation = DefinitionDigest::of(by_hand.as_bytes()).to_hex();
    let saved = world.write(
        ("agent", "save"),
        REQUESTS[1],
        &json!({"name": "reviewer", "observation": observation, "body": "Saved.\n"}),
        0,
        "ok",
    );
    assert_eq!(saved["data"]["approval"], "waiting", "{saved}");
    world.publish_tip();
    let listed = waiting_of(&factory_run(&world.fixture.env, &[], 0, "ok"));
    let changed = entry(&listed, AGENT_PATH);
    assert_eq!(changed["change"], "changed", "{listed:?}");
    let diff = changed["diff"].as_str().unwrap();
    // From the approved version, the write's: the hand commit between is in
    // the change, not in the diff's old side.
    assert!(
        diff.contains("-Review it.\n") && diff.contains("+Saved.\n"),
        "{diff}"
    );
}

/// Every file under `directory` by its path, with its bytes; a directory
/// that is not there holds none. `skip` names a top-level entry to leave out.
fn tree_bytes(directory: &std::path::Path, skip: &str) -> BTreeMap<String, Vec<u8>> {
    fn walk(
        base: &std::path::Path,
        at: &std::path::Path,
        skip: &str,
        out: &mut BTreeMap<String, Vec<u8>>,
    ) {
        let Ok(entries) = fs::read_dir(at) else {
            return;
        };
        for found in entries {
            let found = found.unwrap();
            let path = found.path();
            // Joined with `/` on every platform: the callers name `data/...`.
            let name = path
                .strip_prefix(base)
                .unwrap()
                .components()
                .map(|part| part.as_os_str().to_str().unwrap())
                .collect::<Vec<_>>()
                .join("/");
            if name == skip {
                continue;
            }
            if path.is_dir() {
                walk(base, &path, skip, out);
            } else {
                out.insert(name, fs::read(&path).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(directory, directory, skip, &mut out);
    out
}

/// What a repository holds that a read must not change: its references, its
/// index and its working tree.
type RepositoryState = (BTreeMap<String, String>, Vec<u8>, BTreeMap<String, Vec<u8>>);

fn repository_state(repository: &support::TestRepository) -> RepositoryState {
    let references = repository
        .repository
        .references()
        .unwrap()
        .map(|reference| {
            let reference = reference.unwrap();
            let target = reference
                .target()
                .map(|oid| oid.to_string())
                .or_else(|| reference.symbolic_target().map(str::to_owned))
                .unwrap();
            (reference.name().unwrap().to_owned(), target)
        })
        .collect();
    (
        references,
        fs::read(repository.repository.path().join("index")).unwrap(),
        tree_bytes(&repository.root, ".git"),
    )
}

/// The six reads of the definitions (R-27) leave the registry, the
/// repository's references, index and working tree, and the factory
/// directory byte for byte as they were.
#[test]
fn the_reads_change_nothing() {
    let factory = tempfile::tempdir().unwrap();
    let mut world = World::publishing();
    world.fixture.env = CliEnv::new(world.fixture.env.data.clone())
        .with_factory_dir(fs::canonicalize(factory.path()).unwrap());
    register_in(&factory.path().join("data"), &world.fixture.repo);
    // An agent, approved by its write, and a tracking ref: the factory
    // directory holds a registry and a store.
    world.write(
        ("agent", "add"),
        REQUESTS[0],
        &agent("Review it.\n"),
        0,
        "ok",
    );
    world.publish_tip();
    let reads: [Vec<&str>; 6] = [
        vec!["agent", "list", "--repo", world.root()],
        vec![
            "agent",
            "show",
            "--repo",
            world.root(),
            "--name",
            "reviewer",
        ],
        vec!["agent", "check", "--repo", world.root()],
        vec!["queue", "list"],
        vec!["queue", "show", "--name", "build"],
        vec!["factory", "approve"],
    ];
    // A read-only SQLite connection leaves the write-ahead log's index
    // (`-shm`) and an empty log (`-wal`) behind when it closes: neither holds
    // data, so they are left out, and every other file, a log with content
    // included, is compared byte for byte.
    let without_sidecars = |mut files: BTreeMap<String, Vec<u8>>| {
        files.retain(|path, bytes| {
            !(path.ends_with("-shm") || (path.ends_with("-wal") && bytes.is_empty()))
        });
        files
    };
    let state = |world: &World| {
        (
            without_sidecars(tree_bytes(world.fixture.data.path(), "")),
            without_sidecars(tree_bytes(factory.path(), "")),
            repository_state(&world.fixture.repo),
        )
    };
    let run_all = |world: &World| {
        for args in &reads {
            let mut args = args.clone();
            args.push("--json");
            let answered = run(&args, &world.fixture.env, &[]);
            assert_eq!(answered.status, 0, "{args:?}: {}", cli::stdout(&answered));
        }
    };
    // The factory directory's registry and store exist by now: nothing is
    // left for a first read to create, so both runs are compared with the
    // state before the first.
    let before = state(&world);
    assert!(
        before.1.contains_key("data/manyhands.sqlite3") && before.1.contains_key("store.sqlite3"),
        "the factory directory holds its registry and store: {:?}",
        before.1.keys()
    );
    run_all(&world);
    run_all(&world);
    let after = state(&world);
    for (label, was, is) in [
        ("data", &before.0, &after.0),
        ("factory", &before.1, &after.1),
    ] {
        for path in was.keys().chain(is.keys()) {
            assert_eq!(was.get(path), is.get(path), "{label}: {path} changed");
        }
    }
    assert!(after == before, "a read changed what it must not");
}

/// One of the dispatcher's verbs in JSON mode, with the data checked against
/// its schema when the answer succeeds.
fn factory_verb_cli(
    env: &CliEnv,
    verb: &str,
    extra: &[&str],
    status: i32,
    code: &str,
    schema: &str,
) -> Value {
    let mut args = vec!["factory", verb];
    args.extend_from_slice(extra);
    args.push("--json");
    checked(
        &args,
        env,
        &[],
        status,
        code,
        (status == 0).then_some(schema),
    )
}

/// `factory stop` in JSON mode.
fn factory_stop_cli(env: &CliEnv, extra: &[&str], status: i32, code: &str) -> Value {
    factory_verb_cli(env, "stop", extra, status, code, "factory_stop.schema.json")
}

/// `factory status` in JSON mode.
fn factory_status_cli(env: &CliEnv, extra: &[&str], status: i32, code: &str) -> Value {
    factory_verb_cli(
        env,
        "status",
        extra,
        status,
        code,
        "factory_status.schema.json",
    )
}

/// With no factory directory `factory status` answers `ok` with nothing set
/// up and one JSON line, and creates nothing (K-1). It stops before the
/// machine's lock, which a directory that is there would reach (R-15).
#[test]
fn factory_status_without_a_directory() {
    let own = tempfile::tempdir().unwrap();
    let env = CliEnv::new(own.path().to_owned());
    let absent = env.home.path().join("no-factory-directory");
    let answered = factory_status_cli(&env, &[], 0, "ok");
    let data = &answered["data"];
    assert_eq!(data["directory"], absent.to_str().unwrap(), "{answered}");
    assert_eq!(data["set_up"], false, "{answered}");
    assert_eq!(data["running"], false, "{answered}");
    assert_eq!(data["stopped_cleanly"], Value::Null, "{answered}");
    for list in [
        "problems",
        "repositories",
        "others",
        "workers",
        "paused",
        "told",
    ] {
        assert_eq!(data[list], json!([]), "{list}: {answered}");
    }
    assert!(!absent.exists(), "the directory was created");
    cli::assert_cli_golden(
        "factory_status",
        &answered,
        &[(absent.to_str().unwrap(), "<factory>")],
    );
}

/// `factory status --id` of a ticket the store does not hold, here with no
/// factory directory at all, answers `item_not_found` for that ticket and
/// creates nothing (K-11, R-26).
#[test]
fn factory_status_id_answers_item_not_found() {
    let own = tempfile::tempdir().unwrap();
    let env = CliEnv::new(own.path().to_owned());
    let absent = env.home.path().join("no-factory-directory");
    let ticket = "01M4CC0VMTTNKVYS6XWQG4CK2A";
    let refused = factory_status_cli(&env, &["--id", ticket], 2, "item_not_found");
    assert_eq!(refused["command"], "factory status", "{refused}");
    assert_eq!(refused["data"], Value::Null, "{refused}");
    assert_eq!(refused["scope"]["item_id"], ticket, "{refused}");
    assert!(!absent.exists(), "the directory was created");
}

/// With no factory directory there is no dispatcher to stop: `factory stop`
/// answers `already_applied` and writes nothing.
#[test]
fn factory_stop_without_a_directory() {
    let own = tempfile::tempdir().unwrap();
    let env = CliEnv::new(own.path().to_owned());
    let absent = env.home.path().join("no-factory-directory");
    for extra in [&[][..], &["--now"]] {
        let answered = factory_stop_cli(&env, extra, 0, "already_applied");
        assert_eq!(
            answered["data"],
            json!({"running": false, "requested": null}),
            "{answered}"
        );
        assert!(!absent.exists(), "the directory was created");
    }
    let answered = factory_stop_cli(&env, &[], 0, "already_applied");
    cli::assert_cli_golden("factory_stop", &answered, &[]);
}

/// The factory's verbs read the factory directory and no repository:
/// `--repo` on each is a usage error, with nothing run.
#[test]
fn factory_verbs_refuse_repo() {
    let own = tempfile::tempdir().unwrap();
    let env = CliEnv::new(own.path().to_owned());
    let repository = env.home.path().join("repository");
    let repository = repository.to_str().unwrap();
    for verb in ["setup", "run", "stop", "status", "check", "login", "follow"] {
        let refused = factory_verb_cli(
            &env,
            verb,
            &["--repo", repository],
            2,
            "usage_error",
            "factory_stop.schema.json",
        );
        assert_eq!(refused["command"], format!("factory {verb}"), "{refused}");
    }
    assert!(!env.home.path().join("no-factory-directory").exists());
}

/// What `factory run` and `factory setup` leave when they refuse before the
/// lock: the factory directory as it was.
#[cfg(target_os = "linux")]
fn listing(directory: &std::path::Path) -> Vec<String> {
    let mut found: Vec<String> = match fs::read_dir(directory) {
        Ok(entries) => entries
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect(),
        Err(_) => return Vec::new(),
    };
    found.sort();
    found
}

/// `factory setup` in a directory that is not there makes it and its three
/// folders, private, writes the template with mode 0600, and answers
/// `invalid_configuration` with the report as the data (K-1, K-5, C-13); a
/// second run answers the same without writing the template again. Both
/// stop before the machine's lock (R-15). This answer is the golden that
/// carries the schema's root.
#[cfg(target_os = "linux")]
#[test]
fn factory_setup_writes_the_template() {
    use std::os::unix::fs::PermissionsExt;
    let own = tempfile::tempdir().unwrap();
    let parent = tempfile::tempdir().unwrap();
    let directory = fs::canonicalize(parent.path()).unwrap().join("factory");
    let env = CliEnv::new(own.path().to_owned()).with_factory_dir(directory.clone());
    let answered = checked(
        &["factory", "setup", "--json"],
        &env,
        &[],
        3,
        "invalid_configuration",
        Some("factory_setup.schema.json"),
    );
    let data = &answered["data"];
    assert_eq!(data["directory"], directory.to_str().unwrap(), "{answered}");
    assert_eq!(data["created"], true, "{answered}");
    assert_eq!(data["modes_ok"], true, "{answered}");
    assert_eq!(data["template_written"], true, "{answered}");
    assert_eq!(data["key"], Value::Null, "{answered}");
    assert_eq!(data["repositories"], json!([]), "{answered}");
    assert_eq!(data["stop"]["code"], "invalid_configuration", "{answered}");
    assert!(
        !data["stop"]["problems"].as_array().unwrap().is_empty(),
        "{answered}"
    );
    let mode = |path: &std::path::Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
    for folder in ["", "data", "clones", "logs"] {
        assert_eq!(mode(&directory.join(folder)), 0o700, "{folder}");
    }
    let template = directory.join("factory.toml");
    assert_eq!(mode(&template), 0o600);
    assert_eq!(
        fs::read_to_string(&template).unwrap(),
        manyhands::factory::CONFIG_TEMPLATE
    );
    cli::assert_cli_golden(
        "factory_setup",
        &answered,
        &[(directory.to_str().unwrap(), "<factory>")],
    );

    let again = checked(
        &["factory", "setup", "--json"],
        &env,
        &[],
        3,
        "invalid_configuration",
        Some("factory_setup.schema.json"),
    );
    assert_eq!(again["data"]["created"], false, "{again}");
    assert_eq!(again["data"]["template_written"], false, "{again}");

    // In words, the failure and the report are on standard error.
    let text = run(&["factory", "setup"], &env, &[]);
    assert_eq!(text.status, 3);
    assert!(text.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&text.stderr);
    assert!(stderr.contains("code: invalid_configuration\n"), "{stderr}");
    assert!(stderr.contains("problem key="), "{stderr}");
}

/// With no `factory.toml`, `factory run` answers `invalid_configuration` in
/// one envelope: no event is written, and nothing is created, in a directory
/// that is there or one that is not. It stops before the lock.
#[cfg(target_os = "linux")]
#[test]
fn factory_run_without_a_configuration() {
    let own = tempfile::tempdir().unwrap();
    let parent = tempfile::tempdir().unwrap();
    let parent = fs::canonicalize(parent.path()).unwrap();
    let there = parent.join("there");
    fs::create_dir(&there).unwrap();
    let absent = parent.join("absent");
    for directory in [&there, &absent] {
        let env = CliEnv::new(own.path().to_owned()).with_factory_dir(directory.clone());
        let before = listing(&parent);
        let out = run(&["factory", "run", "--json"], &env, &[]);
        let answered = cli::json(&out);
        assert_eq!(out.status, 3, "{answered}");
        assert_eq!(answered["code"], "invalid_configuration", "{answered}");
        assert_eq!(answered["command"], "factory run", "{answered}");
        support::schema::check_published("factory_run.schema.json", &answered["data"]).unwrap();
        assert_eq!(
            answered["data"]["code"], "invalid_configuration",
            "{answered}"
        );
        assert_eq!(
            answered["data"]["problems"],
            json!([{"key": "factory.toml", "code": "missing_file"}]),
            "{answered}"
        );
        if directory == &absent {
            cli::assert_cli_golden("factory_run", &answered, &[]);
        }
        assert_eq!(out.stdout.iter().filter(|b| **b == b'\n').count(), 1);
        assert!(listing(directory).is_empty());
        assert_eq!(listing(&parent), before);
        let text = run(&["factory", "run", "--dry-run"], &env, &[]);
        assert_eq!(text.status, 3);
        assert!(text.stdout.is_empty());
        assert!(String::from_utf8_lossy(&text.stderr).contains("code: invalid_configuration\n"));
    }
}

/// `factory run` with a `PATH` that holds no sandbox tool (Wave 07 Cycle 07,
/// K-14) answers `sandbox_unavailable` in one envelope of `factory_run`'s
/// data, naming the check and no path, before the lock: no event is written
/// and nothing is created. The answer is the golden of the code. (A dry run is
/// not tried here: it would reach the machine's lock.)
#[cfg(target_os = "linux")]
#[test]
fn factory_run_without_the_sandbox_tools() {
    let own = tempfile::tempdir().unwrap();
    let parent = tempfile::tempdir().unwrap();
    let parent = fs::canonicalize(parent.path()).unwrap();
    let directory = parent.join("factory");
    manyhands::factory::prepare_directory(&directory).unwrap();
    fs::write(
        directory.join("factory.toml"),
        "operator = \"Ada Lovelace <ada@example.com>\"\n\n[[repository]]\nname = \"hub\"\nurl = \"git@example.com:org/hub.git\"\n",
    )
    .unwrap();
    let env = CliEnv::new(own.path().to_owned()).with_factory_dir(directory.clone());
    let empty = env.home.path().join("no-tools");
    fs::create_dir(&empty).unwrap();
    let before = listing(&directory);
    let command = |json: bool| {
        let mut arguments = vec![std::ffi::OsStr::new("factory"), std::ffi::OsStr::new("run")];
        if json {
            arguments.push(std::ffi::OsStr::new("--json"));
        }
        let mut command = cli::cli_command(&arguments, &env);
        command.env("PATH", &empty);
        cli::collect_cli(command.spawn().unwrap())
    };
    let out = command(true);
    let answered = cli::json(&out);
    assert_eq!(out.status, 3, "{answered}");
    assert_eq!(answered["code"], "sandbox_unavailable", "{answered}");
    assert_eq!(answered["command"], "factory run", "{answered}");
    assert_eq!(answered["outcome"], "blocked", "{answered}");
    support::schema::check_published("envelope.schema.json", &answered).unwrap();
    support::schema::check_published("factory_run.schema.json", &answered["data"]).unwrap();
    assert_eq!(
        answered["data"],
        json!({
            "code": "sandbox_unavailable",
            "path": null,
            "reason": "bwrap was not found on PATH",
            "problems": [],
        }),
        "{answered}"
    );
    assert_eq!(out.stdout.iter().filter(|b| **b == b'\n').count(), 1);
    assert_eq!(listing(&directory), before, "the run created something");
    cli::assert_cli_golden("factory_run_sandbox_unavailable", &answered, &[]);

    let text = command(false);
    assert_eq!(text.status, 3);
    assert!(text.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&text.stderr);
    assert!(stderr.contains("code: sandbox_unavailable\n"), "{stderr}");
    assert!(stderr.contains("bwrap was not found on PATH"), "{stderr}");
    assert!(
        stderr.contains("repository hub has no `path`") && stderr.contains("current directory"),
        "{stderr}"
    );
    assert!(
        !String::from_utf8_lossy(&out.stderr).contains("warning"),
        "--json keeps stderr empty"
    );
    assert_eq!(listing(&directory), before, "the run created something");

    // A repository with a `path` of its own draws no warning.
    fs::write(
        directory.join("factory.toml"),
        "operator = \"Ada Lovelace <ada@example.com>\"\n\n[[repository]]\nname = \"hub\"\nurl = \"git@example.com:org/hub.git\"\npath = \"/srv/hub\"\n",
    )
    .unwrap();
    let named = command(false);
    let stderr = String::from_utf8_lossy(&named.stderr);
    assert!(stderr.contains("code: sandbox_unavailable\n"), "{stderr}");
    assert!(!stderr.contains("warning"), "{stderr}");
}

/// `factory login` with a `PATH` that holds no sandbox tool answers
/// `sandbox_unavailable` in one envelope of `factory_login`'s data (the
/// harness, the kind of its login and `kept` false), before a terminal is
/// asked for and with nothing created (K-7, decision 13). The answer is the
/// golden of the verb.
#[cfg(target_os = "linux")]
#[test]
fn factory_login_without_the_sandbox_tools() {
    let own = tempfile::tempdir().unwrap();
    let parent = tempfile::tempdir().unwrap();
    let parent = fs::canonicalize(parent.path()).unwrap();
    let directory = parent.join("factory");
    manyhands::factory::prepare_directory(&directory).unwrap();
    let env = CliEnv::new(own.path().to_owned()).with_factory_dir(directory.clone());
    let empty = env.home.path().join("no-tools");
    fs::create_dir(&empty).unwrap();
    let before = listing(&directory);
    let command = |json: bool| {
        let mut arguments = vec![
            std::ffi::OsStr::new("factory"),
            std::ffi::OsStr::new("login"),
            std::ffi::OsStr::new("--harness"),
            std::ffi::OsStr::new("claude"),
        ];
        if json {
            arguments.push(std::ffi::OsStr::new("--json"));
        }
        let mut command = cli::cli_command(&arguments, &env);
        command.env("PATH", &empty);
        cli::collect_cli(command.spawn().unwrap())
    };
    let out = command(true);
    let answered = cli::json(&out);
    assert_eq!(out.status, 3, "{answered}");
    assert_eq!(answered["code"], "sandbox_unavailable", "{answered}");
    assert_eq!(answered["command"], "factory login", "{answered}");
    assert_eq!(answered["outcome"], "blocked", "{answered}");
    support::schema::check_published("envelope.schema.json", &answered).unwrap();
    support::schema::check_published("factory_login.schema.json", &answered["data"]).unwrap();
    assert_eq!(
        answered["data"],
        json!({"harness": "claude", "kind": "token", "kept": false}),
        "{answered}"
    );
    assert_eq!(out.stdout.iter().filter(|b| **b == b'\n').count(), 1);
    assert_eq!(listing(&directory), before, "the login created something");
    cli::assert_cli_golden("factory_login", &answered, &[]);

    let text = command(false);
    assert_eq!(text.status, 3);
    assert!(text.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&text.stderr);
    assert!(stderr.contains("code: sandbox_unavailable\n"), "{stderr}");
    assert!(stderr.contains("bwrap was not found on PATH"), "{stderr}");
    assert_eq!(listing(&directory), before, "the login created something");
}

/// `factory login --non-interactive` at a terminal, with the three sandbox
/// tools on `PATH` (as empty executables: nothing is started), answers
/// `usage_error` and asks for nothing: the terminal is not opened, no sign-in
/// starts and the factory directory is not made (K-7).
#[cfg(target_os = "linux")]
#[test]
fn factory_login_without_a_terminal_to_ask_at_is_a_usage_error() {
    use std::os::unix::fs::PermissionsExt;
    let own = tempfile::tempdir().unwrap();
    let parent = tempfile::tempdir().unwrap();
    let parent = fs::canonicalize(parent.path()).unwrap();
    let tools = parent.join("tools");
    fs::create_dir(&tools).unwrap();
    for tool in ["bwrap", "pasta", "ip"] {
        let file = tools.join(tool);
        fs::write(&file, "").unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let directory = parent.join("factory");
    let env = CliEnv::new(own.path().to_owned())
        .with_factory_dir(directory.clone())
        .with_path(tools.into_os_string());
    for json in [false, true] {
        let mut args = vec![
            "factory",
            "login",
            "--harness",
            "claude",
            "--non-interactive",
        ];
        if json {
            args.push("--json");
        }
        let terminal = support::pty::PtyCli::spawn(
            &args.iter().map(std::ffi::OsStr::new).collect::<Vec<_>>(),
            &env,
            b"",
        );
        let (out, transcript) = terminal.finish();
        assert_eq!(
            out.status,
            2,
            "json {json}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        if json {
            let answered = cli::json(&out);
            assert_eq!(answered["code"], "usage_error", "{answered}");
            assert_eq!(answered["command"], "factory login", "{answered}");
            assert_eq!(answered["data"], Value::Null, "{answered}");
        } else {
            let stderr = String::from_utf8_lossy(&out.stderr);
            assert!(stderr.contains("code: usage_error\n"), "{stderr}");
            assert!(stderr.contains("needs a terminal"), "{stderr}");
        }
        assert!(
            transcript.is_empty(),
            "the CLI asked for something: {transcript:?}"
        );
        assert!(!directory.exists(), "the factory directory was made");
    }
}

/// Off Linux both verbs answer `platform_unsupported` before anything else,
/// and create nothing.
#[cfg(not(target_os = "linux"))]
#[test]
fn factory_setup_and_run_off_linux() {
    let own = tempfile::tempdir().unwrap();
    let env = CliEnv::new(own.path().to_owned());
    let absent = env.home.path().join("no-factory-directory");
    for (verb, extra) in [
        ("setup", &[][..]),
        ("run", &[][..]),
        ("run", &["--once"][..]),
        ("check", &[][..]),
    ] {
        let refused = factory_verb_cli(&env, verb, extra, 3, "platform_unsupported", "");
        assert_eq!(refused["command"], format!("factory {verb}"), "{refused}");
        if verb == "run" || verb == "check" {
            support::schema::check_published("factory_run.schema.json", &refused["data"]).unwrap();
            assert_eq!(refused["data"]["code"], "platform_unsupported", "{refused}");
        } else {
            assert_eq!(refused["data"], Value::Null, "{refused}");
        }
    }
    assert!(!absent.exists(), "the factory directory was made");
}

// -- factory clear ------------------------------------------------------------

use manyhands::{
    canonical::ItemId,
    factory::{
        ClearPart, RefusedLogin, RunEnded, RunKind, RunOutcome, RunStep, StepChange, TicketChange,
        TicketStuck,
    },
};

const CLEAR_TICKET: &str = "01M91AM8JV71BNVYGNJHXTCAPR";
const CLEAR_CONFIGURATION: &str = "\
operator = \"Ada Lovelace <ada@example.com>\"

[[repository]]
name = \"hub\"
url = \"git@example.com:org/hub.git\"
";

/// `factory clear` in JSON mode.
fn factory_clear_cli(env: &CliEnv, extra: &[&str], status: i32, code: &str) -> Value {
    factory_verb_cli(
        env,
        "clear",
        extra,
        status,
        code,
        "factory_clear.schema.json",
    )
}

/// A factory directory of its own and a CLI environment over it.
fn clear_world() -> (tempfile::TempDir, tempfile::TempDir, CliEnv) {
    let factory = tempfile::tempdir().unwrap();
    let own = tempfile::tempdir().unwrap();
    let env = CliEnv::new(own.path().to_owned())
        .with_factory_dir(fs::canonicalize(factory.path()).unwrap());
    (factory, own, env)
}

/// A run of `url` for `ticket` that ended after making the ticket stuck, so
/// that the store holds the ticket and a mark to clear.
fn stuck_run(store: &FactoryStore, url: &str, ticket: &str) -> i64 {
    let run = store
        .start_run(
            &RepositoryUrl::parse(url).unwrap(),
            &ticket.parse::<ItemId>().unwrap(),
            "agent",
            "Ada",
            RunKind::Run,
            time::OffsetDateTime::from_unix_timestamp(1_800_000_000).unwrap(),
        )
        .unwrap();
    store
        .advance(
            run,
            RunStep::Ended,
            time::OffsetDateTime::from_unix_timestamp(1_800_000_060).unwrap(),
            &StepChange {
                ended: Some(RunEnded::Exited(0)),
                outcome: Some(RunOutcome::NoChange),
                ticket: vec![
                    TicketChange::Stuck(TicketStuck {
                        run,
                        reason: "max_runs".to_owned(),
                    }),
                    TicketChange::Release,
                ],
                ..StepChange::default()
            },
        )
        .unwrap();
    run
}

/// `factory clear` reads the factory directory and no repository: `--repo` is
/// a usage error, with nothing run. (A control: the catalog refuses it before
/// the verb is reached.)
#[test]
fn factory_clear_refuses_repo() {
    let (_factory, _own, env) = clear_world();
    let repository = env.home.path().join("repository");
    let refused = factory_clear_cli(
        &env,
        &["--id", CLEAR_TICKET, "--repo", repository.to_str().unwrap()],
        2,
        "usage_error",
    );
    assert_eq!(refused["command"], "factory clear", "{refused}");
}

/// With no factory directory, an empty one or a store that holds no such
/// ticket, the ticket is not found, and nothing is created.
#[test]
fn factory_clear_without_a_store_is_item_not_found() {
    let own = tempfile::tempdir().unwrap();
    let env = CliEnv::new(own.path().to_owned());
    let absent = env.home.path().join("no-factory-directory");
    let refused = factory_clear_cli(&env, &["--id", CLEAR_TICKET], 2, "item_not_found");
    assert_eq!(refused["data"], Value::Null, "{refused}");
    assert_eq!(refused["scope"]["item_id"], CLEAR_TICKET, "{refused}");
    assert!(!absent.exists(), "the directory was created");

    let (factory, _own, env) = clear_world();
    factory_clear_cli(&env, &["--id", CLEAR_TICKET], 2, "item_not_found");
    assert!(fs::read_dir(factory.path()).unwrap().next().is_none());
}

/// A store that holds other tickets, and none of this one, does not find it.
#[test]
fn factory_clear_of_an_unknown_ticket_is_item_not_found() {
    let (factory, _own, env) = clear_world();
    let store = FactoryStore::open_or_create(factory.path()).unwrap();
    stuck_run(
        &store,
        "git@example.com:org/hub.git",
        "01M999J875TP4688RBGRS8NT7W",
    );
    factory_clear_cli(&env, &["--id", CLEAR_TICKET], 2, "item_not_found");
    assert!(store.pending_clears().unwrap().is_empty());
}

/// A ticket the store holds with nothing to clear answers `already_applied`
/// with the repositories it found and no request (R-21).
#[test]
fn factory_clear_of_a_clear_ticket_is_already_applied() {
    let (factory, _own, env) = clear_world();
    let store = FactoryStore::open_or_create(factory.path()).unwrap();
    let run = store
        .start_run(
            &RepositoryUrl::parse("git@example.com:org/hub.git").unwrap(),
            &CLEAR_TICKET.parse::<ItemId>().unwrap(),
            "agent",
            "Ada",
            RunKind::Run,
            time::OffsetDateTime::from_unix_timestamp(1_800_000_000).unwrap(),
        )
        .unwrap();
    store
        .advance(
            run,
            RunStep::Ended,
            time::OffsetDateTime::from_unix_timestamp(1_800_000_060).unwrap(),
            &StepChange {
                ended: Some(RunEnded::Exited(0)),
                outcome: Some(RunOutcome::NoChange),
                ticket: vec![TicketChange::Release],
                ..StepChange::default()
            },
        )
        .unwrap();
    let answered = factory_clear_cli(&env, &["--id", CLEAR_TICKET], 0, "already_applied");
    assert_eq!(
        answered["data"],
        json!({
            "ticket": CLEAR_TICKET,
            "repositories": [{"repository": "example.com/org/hub", "clears": []}],
            "request": null,
            "dispatcher_running": false,
        }),
        "{answered}"
    );
    assert!(store.pending_clears().unwrap().is_empty());
}

/// A ticket with a stuck mark in a listed repository and a waiting run in one
/// `factory.toml` no longer lists answers `ok` and records one request with
/// what it listed, each repository's parts with their runs, the way the
/// dispatcher will read it; a second asking records a second request. The
/// human form says the same in words. The answer is the golden.
#[test]
fn factory_clear_records_a_request() {
    let (factory, _own, env) = clear_world();
    fs::write(factory.path().join("factory.toml"), CLEAR_CONFIGURATION).unwrap();
    let store = FactoryStore::open_or_create(factory.path()).unwrap();
    let stuck = stuck_run(&store, "git@example.com:org/hub.git", CLEAR_TICKET);
    let gone = store
        .start_run(
            &RepositoryUrl::parse("git@example.com:org/gone.git").unwrap(),
            &CLEAR_TICKET.parse::<ItemId>().unwrap(),
            "agent",
            "Ada",
            RunKind::Run,
            time::OffsetDateTime::from_unix_timestamp(1_800_000_100).unwrap(),
        )
        .unwrap();

    let answered = factory_clear_cli(&env, &["--id", CLEAR_TICKET], 0, "ok");
    assert_eq!(
        answered["data"],
        json!({
            "ticket": CLEAR_TICKET,
            "repositories": [
                {"repository": "example.com/org/gone", "clears": [{"part": "run", "run": gone}]},
                {"repository": "example.com/org/hub", "clears": [{"part": "stuck", "run": stuck}]},
            ],
            "request": 1,
            "dispatcher_running": false,
        }),
        "{answered}"
    );
    cli::assert_cli_golden("factory_clear", &answered, &[]);

    let pending = store.pending_clears().unwrap();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].id, 1);
    assert_eq!(pending[0].ticket.to_string(), CLEAR_TICKET);
    assert_eq!(pending[0].taken_at, None);
    assert_eq!(
        pending[0]
            .listed
            .repositories
            .iter()
            .map(|listed| (listed.repository.as_str(), listed.clears.clone()))
            .collect::<Vec<_>>(),
        vec![
            ("example.com/org/gone", vec![(ClearPart::Run, gone)]),
            ("example.com/org/hub", vec![(ClearPart::Stuck, stuck)]),
        ]
    );

    let text = run(&["factory", "clear", "--id", CLEAR_TICKET], &env, &[]);
    assert_eq!(text.status, 0, "{}", String::from_utf8_lossy(&text.stderr));
    let stdout = String::from_utf8(text.stdout).unwrap();
    assert!(
        stdout.starts_with(&format!(
            "clear ticket=\"{CLEAR_TICKET}\" request=2 dispatcher_running=false\n"
        )),
        "{stdout}"
    );
    assert!(
        stdout.contains(&format!(
            "part repository=\"example.com/org/hub\" part=stuck run={stuck}\n"
        )),
        "{stdout}"
    );
    assert_eq!(store.pending_clears().unwrap().len(), 2);
}

/// `factory check` with a `PATH` that holds no tool (Wave 07 Cycle 07, K-13):
/// it answers `ok` and `ready` false, the three tools `missing` and every
/// check after them `skipped` (the harness rows `missing`), the setup rows
/// `skipped` as the factory is not set up, and creates nothing, in a factory directory
/// that is not there. The answer is the golden that carries the schema's root.
#[cfg(target_os = "linux")]
#[test]
fn factory_check_without_the_tools() {
    let own = tempfile::tempdir().unwrap();
    let env = CliEnv::new(own.path().to_owned());
    let absent = env.home.path().join("no-factory-directory");
    let empty = env.home.path().join("no-tools");
    fs::create_dir(&empty).unwrap();
    let mut command = cli::cli_command(
        &[
            std::ffi::OsStr::new("factory"),
            std::ffi::OsStr::new("check"),
            std::ffi::OsStr::new("--json"),
        ],
        &env,
    );
    command.env("PATH", &empty);
    let out = cli::collect_cli(command.spawn().unwrap());
    let answered = cli::json(&out);
    assert_eq!(out.status, 0, "{answered}");
    assert_eq!(answered["code"], "ok", "{answered}");
    assert_eq!(answered["command"], "factory check", "{answered}");
    support::schema::check_published("envelope.schema.json", &answered).unwrap();
    support::schema::check_published("factory_check.schema.json", &answered["data"]).unwrap();
    assert_eq!(answered["data"]["ready"], false, "{answered}");
    let checks = answered["data"]["checks"].as_array().unwrap();
    let names: Vec<&str> = checks
        .iter()
        .map(|check| check["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "bwrap",
            "pasta",
            "ip",
            "nix_daemon",
            "sandbox_paths",
            "sandbox",
            "network",
            "home",
            "keys",
            "agent",
            "variables",
            "sockets",
            "keyring",
            "terminal",
            "loopback",
            "inbound",
            "link_local",
            "nix_store",
            "harness:claude",
            "login:claude",
            "harness:codex",
            "login:codex",
            "harness:opencode",
            "login:opencode",
            "key"
        ]
    );
    for (index, check) in checks.iter().enumerate() {
        // With no tools on `PATH` no program is found either, and no login is
        // kept in a factory directory that is not there. `key` follows the
        // harness rows and, with the factory not set up, is `skipped`.
        let expected = match index {
            0..3 | 18..24 => "missing",
            _ => "skipped",
        };
        assert_eq!(check["state"], expected, "{}: {answered}", check["name"]);
        // No reason names a path.
        let reason = check["reason"].as_str().unwrap();
        assert!(!reason.contains('/'), "{reason}");
    }
    assert!(!absent.exists(), "the factory directory was made");
    cli::assert_cli_golden("factory_check", &answered, &[]);

    // The human form is one line for each check.
    let mut command = cli::cli_command(
        &[
            std::ffi::OsStr::new("factory"),
            std::ffi::OsStr::new("check"),
        ],
        &env,
    );
    command.env("PATH", &empty);
    let text = cli::collect_cli(command.spawn().unwrap());
    assert_eq!(text.status, 0);
    assert!(text.stderr.is_empty());
    let stdout = String::from_utf8(text.stdout).unwrap();
    assert_eq!(stdout.lines().count(), checks.len(), "{stdout}");
    assert!(stdout.starts_with("bwrap"), "{stdout}");
    assert!(!absent.exists(), "the factory directory was made");
}

/// The worker's internal entry (Wave 07 Cycle 07, K-5): `--factory-worker
/// probe <file>` with no targets runs every probe that has something to try
/// and writes the report as the last line of standard output, nothing else on
/// it.
#[cfg(target_os = "linux")]
#[test]
fn factory_worker_probe_reports_as_its_last_line() {
    let own = tempfile::tempdir().unwrap();
    let env = CliEnv::new(own.path().to_owned());
    let targets = own.path().join("targets.json");
    fs::write(&targets, "{}").unwrap();
    let run = cli::run_cli(
        &[
            std::ffi::OsStr::new("--factory-worker"),
            std::ffi::OsStr::new("probe"),
            targets.as_os_str(),
        ],
        &env,
    );
    assert_eq!(run.status, 0, "{}", String::from_utf8_lossy(&run.stderr));
    let stdout = String::from_utf8(run.stdout).unwrap();
    assert_eq!(stdout.lines().count(), 1, "only the report: {stdout:?}");
    let report = manyhands::factory::ProbeReport::from_output(&stdout)
        .unwrap_or_else(|| panic!("the last line is a report: {stdout:?}"));
    let names: Vec<&str> = report
        .probes
        .iter()
        .map(|probe| probe.name.as_str())
        .collect();
    assert_eq!(
        names,
        [
            "home",
            "keys",
            "agent",
            "variables",
            "sockets",
            "keyring",
            "terminal",
            "loopback",
            "inbound",
            "link_local",
            "nix_store"
        ]
    );
    // Standard input was /dev/null, the process has no controlling terminal
    // and the environment holds no agent: those probes found nothing. The
    // probes that need a target say they did not run.
    for name in ["agent", "terminal"] {
        let probe = report.get(name).unwrap();
        assert!(probe.ran && probe.findings.is_empty(), "{name}: {probe:?}");
    }
    assert!(report.get("variables").unwrap().ran);
    assert!(!report.get("loopback").unwrap().ran);
}

/// An unknown or missing stage exits 2 with the stage's own one-line message
/// and nothing on standard output: the CLI's own parsing is never reached.
#[cfg(target_os = "linux")]
#[test]
fn factory_worker_nonsense_exits_2() {
    let own = tempfile::tempdir().unwrap();
    let env = CliEnv::new(own.path().to_owned());
    for (words, message) in [
        (&["--factory-worker", "nonsense"][..], "unknown stage"),
        (&["--factory-worker"][..], "no stage"),
    ] {
        let words: Vec<&std::ffi::OsStr> = words.iter().map(std::ffi::OsStr::new).collect();
        let run = cli::run_cli(&words, &env);
        let stderr = String::from_utf8_lossy(&run.stderr);
        assert_eq!(run.status, 2, "{words:?}: {stderr}");
        assert!(run.stdout.is_empty(), "{words:?}");
        assert_eq!(
            stderr.trim_end(),
            format!("manyhands-cli --factory-worker: {message}"),
            "{words:?}"
        );
    }
}

// -- factory abandon-close ----------------------------------------------------

/// `factory abandon-close` in JSON mode.
fn factory_abandon_cli(env: &CliEnv, extra: &[&str], status: i32, code: &str) -> Value {
    factory_verb_cli(
        env,
        "abandon-close",
        extra,
        status,
        code,
        "factory_abandon_close.schema.json",
    )
}

/// The command reads the factory directory and no repository: `--repo` is a
/// usage error, and a ticket the store does not hold is not found, with
/// nothing created. Neither reaches the machine's lock.
#[test]
fn factory_abandon_close_refuses_repo_and_finds_no_ticket() {
    let (factory, _own, env) = clear_world();
    let repository = env.home.path().join("repository");
    let refused = factory_abandon_cli(
        &env,
        &["--id", CLEAR_TICKET, "--repo", repository.to_str().unwrap()],
        2,
        "usage_error",
    );
    assert_eq!(refused["command"], "factory abandon-close", "{refused}");

    let refused = factory_abandon_cli(&env, &["--id", CLEAR_TICKET], 2, "item_not_found");
    assert_eq!(refused["data"], Value::Null, "{refused}");
    assert_eq!(refused["scope"]["item_id"], CLEAR_TICKET, "{refused}");
    assert!(fs::read_dir(factory.path()).unwrap().next().is_none());
}

/// A ticket the store holds whose runs show no close that stopped has nothing
/// to abandon: `already_applied`, with the ticket and nothing else, and the
/// store is left as it was. The answer is the golden.
#[test]
fn factory_abandon_close_of_a_ticket_with_no_stopped_close_is_already_applied() {
    let (factory, _own, env) = clear_world();
    fs::write(factory.path().join("factory.toml"), CLEAR_CONFIGURATION).unwrap();
    let store = FactoryStore::open_or_create(factory.path()).unwrap();
    stuck_run(&store, "git@example.com:org/hub.git", CLEAR_TICKET);
    // The registry the command opens is there, as a set-up factory's is.
    fs::create_dir_all(factory.path().join("data")).unwrap();
    manyhands::repository::RepositoryService::open_at(&factory.path().join("data")).unwrap();
    let answered = factory_abandon_cli(&env, &["--id", CLEAR_TICKET], 0, "already_applied");
    assert_eq!(
        answered["data"],
        json!({
            "ticket": CLEAR_TICKET,
            "repository": null,
            "run": null,
            "operation_id": null,
            "step": null,
            "context_reset": false,
            "primary_reset": false,
            "cleanup_only": false,
            "kept_commits": [],
            "applied": false,
        }),
        "{answered}"
    );
    cli::assert_cli_golden("factory_abandon_close", &answered, &[]);
}

// -- factory follow -----------------------------------------------------------

/// `factory follow` with no factory directory, or one with no store, answers
/// `ok` with no run and creates nothing; a `--worker` that `factory.toml` does
/// not name is a `usage_error` (K-10). The answer is the golden of the verb.
#[test]
fn factory_follow_without_a_run() {
    let own = tempfile::tempdir().unwrap();
    let env = CliEnv::new(own.path().to_owned());
    let absent = env.home.path().join("no-factory-directory");
    let answered = factory_verb_cli(&env, "follow", &[], 0, "ok", "factory_follow.schema.json");
    assert_eq!(
        answered["data"],
        json!({"run": null, "worker": null, "text": "", "ended": true}),
        "{answered}"
    );
    assert!(!absent.exists(), "the directory was created");
    cli::assert_cli_golden("factory_follow", &answered, &[]);

    let refused = factory_verb_cli(
        &env,
        "follow",
        &["--worker", "Ada"],
        2,
        "usage_error",
        "factory_follow.schema.json",
    );
    assert_eq!(refused["command"], "factory follow", "{refused}");
    assert!(!absent.exists(), "the directory was created");

    // A directory with no store: the same answer, and no store made.
    let (factory, _own, env) = clear_world();
    factory_verb_cli(&env, "follow", &[], 0, "ok", "factory_follow.schema.json");
    assert!(fs::read_dir(factory.path()).unwrap().next().is_none());
}

/// A run that has ended: its log is printed, with the characters a terminal
/// would act on removed in human output and kept in the JSON's `text`, and the
/// last envelope says the run ended. Nothing waits.
#[test]
fn factory_follow_prints_an_ended_runs_log() {
    let (factory, _own, env) = clear_world();
    let store = FactoryStore::open_or_create(factory.path()).unwrap();
    let run = store
        .start_run(
            &RepositoryUrl::parse("git@example.com:org/hub.git").unwrap(),
            &CLEAR_TICKET.parse::<ItemId>().unwrap(),
            "agent",
            "Ada",
            RunKind::Run,
            time::OffsetDateTime::from_unix_timestamp(1_800_000_000).unwrap(),
        )
        .unwrap();
    store
        .advance(
            run,
            RunStep::Ended,
            time::OffsetDateTime::from_unix_timestamp(1_800_000_060).unwrap(),
            &StepChange {
                ended: Some(RunEnded::Exited(0)),
                ..StepChange::default()
            },
        )
        .unwrap();
    fs::create_dir(factory.path().join("logs")).unwrap();
    let log = "plain\n\u{202e}reversed\u{200b}\n{\"type\":\"result\",\"subtype\":\"success\",\"result\":\"done\\nall good\"}\n";
    fs::write(
        factory.path().join("logs").join(format!("run-{run}.log")),
        log,
    )
    .unwrap();

    let out = run_cli(&env, &["factory", "follow", "--json"]);
    assert_eq!(out.status, 0, "{}", String::from_utf8_lossy(&out.stderr));
    let envelopes: Vec<Value> = String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(envelopes.len(), 2, "{envelopes:?}");
    for envelope in &envelopes {
        support::schema::check_published("envelope.schema.json", envelope).unwrap();
        support::schema::check_published("factory_follow.schema.json", &envelope["data"]).unwrap();
    }
    assert_eq!(
        envelopes[0]["data"],
        json!({"run": run, "worker": "Ada", "text": log, "ended": false}),
    );
    assert_eq!(
        envelopes[1]["data"],
        json!({"run": run, "worker": "Ada", "text": "", "ended": true}),
    );

    let out = run_cli(&env, &["factory", "follow"]);
    assert_eq!(out.status, 0);
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "plain\nreversed\nresult: success\ndone\n  all good\n"
    );
}

fn run_cli(env: &CliEnv, args: &[&str]) -> cli::CliRun {
    run(args, env, b"")
}

// -- factory resume -----------------------------------------------------------

/// `factory resume` lifts the pause of a harness whose login its provider
/// refused, once: a second one, and one with no store, answer
/// `already_applied`. The store's other harnesses stay paused.
#[test]
fn factory_resume_lifts_a_refused_logins_pause() {
    let (factory, _own, env) = clear_world();
    let absent = factory_verb_cli(
        &env,
        "resume",
        &["--harness", "claude"],
        0,
        "already_applied",
        "factory_resume.schema.json",
    );
    assert_eq!(
        absent["data"],
        json!({"harness": "claude", "lifted": false}),
        "{absent}"
    );
    cli::assert_cli_golden("factory_resume", &absent, &[]);
    assert!(fs::read_dir(factory.path()).unwrap().next().is_none());

    let store = FactoryStore::open_or_create(factory.path()).unwrap();
    let at = time::OffsetDateTime::from_unix_timestamp(1_800_000_000).unwrap();
    let run = store
        .start_run(
            &RepositoryUrl::parse("git@example.com:org/hub.git").unwrap(),
            &CLEAR_TICKET.parse::<ItemId>().unwrap(),
            "agent",
            "Ada",
            RunKind::Run,
            at,
        )
        .unwrap();
    store
        .advance(
            run,
            RunStep::Ended,
            at,
            &StepChange {
                ended: Some(RunEnded::LoginRefused),
                login_refusal: Some(RefusedLogin {
                    harness: "claude".to_owned(),
                    worker: "Ada".to_owned(),
                    run,
                    since: at,
                }),
                ..StepChange::default()
            },
        )
        .unwrap();
    assert_eq!(store.login_refusals().unwrap().len(), 1);
    drop(store);

    let other = factory_verb_cli(
        &env,
        "resume",
        &["--harness", "codex"],
        0,
        "already_applied",
        "factory_resume.schema.json",
    );
    assert_eq!(other["data"]["lifted"], false, "{other}");
    let lifted = factory_verb_cli(
        &env,
        "resume",
        &["--harness", "claude"],
        0,
        "ok",
        "factory_resume.schema.json",
    );
    assert_eq!(
        lifted["data"],
        json!({"harness": "claude", "lifted": true}),
        "{lifted}"
    );
    let store = FactoryStore::open_or_create(factory.path()).unwrap();
    assert!(store.login_refusals().unwrap().is_empty());
    let again = factory_verb_cli(
        &env,
        "resume",
        &["--harness", "claude"],
        0,
        "already_applied",
        "factory_resume.schema.json",
    );
    assert_eq!(again["data"]["lifted"], false, "{again}");
}
