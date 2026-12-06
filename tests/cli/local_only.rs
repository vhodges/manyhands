//! Acceptance A1 through the real binary: a registration with publication
//! off, enabled in a clone whose committed configuration names `origin`,
//! which the clone lacks, does everything local and nothing remote.

use super::mutation::checked;
use crate::support::{
    self,
    cli::{self, CliEnv},
};
use serde_json::{Value, json};
use std::fs;

const TICKET: &str = "01ARZ3NDEKTSV4RRFFQ69G5FT0";
const DOCUMENT: &str = "01ARZ3NDEKTSV4RRFFQ69G5FDN";
const COMMENT: &str = "01ARZ3NDEKTSV4RRFFQ69G5FM0";
/// A ticket made by Git on a branch, which no item of the primary holds.
const BRANCHED: &str = "01ARZ3NDEKTSV4RRFFQ69G5FCN";
const ALPHABET: &[u8] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// The tables a remote contact writes, and the policy columns it stamps.
const REMOTE_TABLES: [&str; 6] = [
    "SELECT * FROM remote_operation_records",
    "SELECT * FROM remote_observation_batches",
    "SELECT * FROM remote_poll_dispositions",
    "SELECT * FROM remote_poll_materializations",
    "SELECT * FROM remote_context_states",
    "SELECT latest_attempt_at, latest_outcome FROM remote_polling_state",
];

struct Journey {
    env: CliEnv,
    root: std::path::PathBuf,
    data: std::path::PathBuf,
    next_request: usize,
    // Keep the repository's directory alive.
    _repository: support::TestRepository,
    _temp: tempfile::TempDir,
}

impl Journey {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let repository = cli::born_repository_in(temp.path(), "repository");
        // The committed configuration names a publication remote the clone
        // lacks, in the form the library writes it.
        let config = manyhands::canonical::parse_repository_config(&format!(
            "{}publication_remote = \"origin\"\n",
            support::config_source()
        ))
        .unwrap();
        support::commit_tracked_configuration(
            &repository,
            &manyhands::canonical::serialize_repository_config(&config).unwrap(),
        );
        assert!(repository.repository.remotes().unwrap().is_empty());
        let data = temp.path().join("data");
        let env = CliEnv::new(data.clone());
        fs::write(
            env.home.path().join(".gitconfig"),
            "[core]\n autocrlf = false\n",
        )
        .unwrap();
        Self {
            env,
            root: repository.root.clone(),
            data,
            next_request: 0,
            _repository: repository,
            _temp: temp,
        }
    }

    fn request(&mut self) -> String {
        self.next_request += 1;
        let n = self.next_request;
        format!(
            "01M4CC0VMTTNKVYS6XWQG4CK{}{}",
            ALPHABET[n / 32] as char,
            ALPHABET[n % 32] as char
        )
    }

    fn repo(&self) -> &str {
        self.root.to_str().unwrap()
    }

    /// One call, JSON mode, with the envelope checked against its schema.
    fn call(&self, args: &[&str], input: &[u8], status: i32, code: &str) -> Value {
        let mut args = args.to_vec();
        args.push("--json");
        checked(&args, &self.env, input, status, code, None)
    }

    fn enable_args<'a>(&'a self, input: &'a str, extra: &[&'a str]) -> Vec<&'a str> {
        let mut args = vec!["repo", "enable", "--repo", self.repo(), "--input", input];
        args.extend_from_slice(extra);
        args
    }

    fn registry(&self) -> rusqlite::Connection {
        support::items::index(&self.data)
    }

    fn count(&self, table: &str) -> i64 {
        self.registry()
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
                row.get(0)
            })
            .unwrap()
    }

    /// Every row of the tables a remote contact writes, as text.
    fn remote_rows(&self) -> Vec<Vec<String>> {
        let db = self.registry();
        REMOTE_TABLES
            .iter()
            .map(|sql| {
                let Ok(mut statement) = db.prepare(sql) else {
                    return Vec::new();
                };
                let columns = statement.column_count();
                let mut rows: Vec<String> = statement
                    .query_map([], |row| {
                        Ok((0..columns)
                            .map(|column| format!("{:?}", row.get_ref(column).unwrap()))
                            .collect::<Vec<_>>()
                            .join("|"))
                    })
                    .unwrap()
                    .map(Result::unwrap)
                    .collect();
                rows.sort();
                rows
            })
            .collect()
    }

    /// A save or a create, which takes its input on standard input.
    fn authored(&mut self, resource: &str, verb: &str, id: Option<&str>, input: &Value) -> Value {
        let request = self.request();
        let mut args = vec![
            resource,
            verb,
            "--repo",
            self.repo(),
            "--request-id",
            &request,
        ];
        args.extend(["--input", "-"]);
        if let Some(id) = id {
            args.extend(["--id", id]);
        }
        let value = self.call(&args, &serde_json::to_vec(input).unwrap(), 0, "ok");
        assert_eq!(
            value["effects"]["publication"], "not_requested",
            "{resource} {verb}: {value}"
        );
        value
    }

    fn token(&self, resource: &str, id: &str) -> String {
        self.call(
            &[resource, "show", "--repo", self.repo(), "--id", id],
            &[],
            0,
            "ok",
        )["data"]["observation"]
            .as_str()
            .unwrap()
            .to_owned()
    }
}

/// A commit off the primary that adds a conforming ticket on its branch,
/// with no worktree: a ticket made by Git.
fn branch_a_ticket(repository: &git2::Repository, id: &str) {
    let primary = repository.head().unwrap().peel_to_commit().unwrap();
    let source = format!(
        "---\nmanyhands_managed: true\nmanyhands_kind: ticket\nid: {id}\ntitle: Branched ticket\n\
         type: task\nstatus: open\n---\nBody of the branched ticket.\n"
    );
    // Bottom up: the file, its item's directory, `tickets/`, `.manyhands/`.
    let blob = repository.blob(source.as_bytes()).unwrap();
    let primary_tree = primary.tree().unwrap();
    let manyhands = primary_tree
        .get_name(".manyhands")
        .map(|entry| repository.find_tree(entry.id()).unwrap());
    let tickets = manyhands
        .as_ref()
        .and_then(|tree| tree.get_name("tickets"))
        .map(|entry| repository.find_tree(entry.id()).unwrap());
    let with = |base: Option<&git2::Tree>, name: &str, mode: i32, id: git2::Oid| {
        let mut builder = repository.treebuilder(base).unwrap();
        builder.insert(name, id, mode).unwrap();
        builder.write().unwrap()
    };
    let mut file = repository.treebuilder(None).unwrap();
    file.insert("ticket.md", blob, 0o100644).unwrap();
    let item = file.write().unwrap();
    let tickets = with(tickets.as_ref(), id, 0o040000, item);
    let manyhands = with(manyhands.as_ref(), "tickets", 0o040000, tickets);
    let tree = repository
        .find_tree(with(Some(&primary_tree), ".manyhands", 0o040000, manyhands))
        .unwrap();
    let signature = git2::Signature::new(
        "Manyhands Test",
        "manyhands-test@example.invalid",
        &git2::Time::new(0, 0),
    )
    .unwrap();
    repository
        .commit(
            Some(&format!("refs/heads/manyhands/ticket/{id}")),
            &signature,
            &signature,
            "A ticket made by Git",
            &tree,
            &[&primary],
        )
        .unwrap();
}

#[test]
fn the_local_only_journey() {
    let mut j = Journey::new();
    // The configuration is committed already, so the input names no prefix
    // and no identity: the clone's own Git identity serves.
    let input = j.env.home.path().join("enable.json");
    fs::write(&input, br#"{"primary_branch":"main"}"#).unwrap();
    let input = input.to_str().unwrap().to_owned();

    // Without the flag the configuration's missing remote is invalid.
    let args = j.enable_args(&input, &["--prepare"]);
    let refused = j.call(&args, &[], 2, "invalid_remote");
    assert_eq!(refused["outcome"], "error");

    // With it, the registration is made, with publication off.
    let args = j.enable_args(&input, &["--prepare", "--local-only"]);
    let preview = j.call(&args, &[], 0, "ok");
    assert_eq!(preview["data"]["details"]["publication"], "off");
    let confirmation = preview["data"]["confirmation_id"].as_str().unwrap();
    let request = j.request();
    let args = j.enable_args(
        &input,
        &[
            "--local-only",
            "--request-id",
            &request,
            "--confirm",
            confirmation,
        ],
    );
    j.call(&args, &[], 0, "ok");
    let inspected = j.call(&["repo", "inspect", "--repo", j.repo()], &[], 0, "ok");
    assert_eq!(inspected["data"]["publication"], "off", "{inspected}");

    // Local authoring answers `not_requested`.
    let create = json!({"item_id": TICKET, "title": "A ticket", "type": "task",
        "status": "open", "initials": "vh"});
    j.authored("ticket", "create", None, &create);
    let token = j.token("ticket", TICKET);
    j.authored(
        "ticket",
        "save",
        Some(TICKET),
        &json!({"observation": token, "body": "Saved ticket body.\n"}),
    );
    j.authored(
        "document",
        "create",
        None,
        &json!({"item_id": DOCUMENT, "path": "docs/new.md", "title": "A document",
            "body": "A document body.\n"}),
    );
    let token = j.token("document", DOCUMENT);
    j.authored(
        "document",
        "save",
        Some(DOCUMENT),
        &json!({"observation": token, "body": "Saved document body.\n"}),
    );
    let comment = j.authored(
        "comment",
        "add",
        Some(TICKET),
        &json!({"comment_id": COMMENT, "body": "A comment.\n",
            "created_by": "Reviewer <reviewer@example.invalid>"}),
    );
    assert_eq!(comment["data"]["publication"], "not_requested", "{comment}");
    assert!(comment["data"]["pending_reason"].is_null(), "{comment}");

    // Nothing is left unfinished and nothing reached the remote.
    let operations = j.call(&["operation", "list", "--repo", j.repo()], &[], 0, "ok");
    assert_eq!(operations["data"]["items"], json!([]), "{operations}");
    assert_eq!(j.count("remote_operation_records"), 0);

    // Every verb that would reach the remote answers `publication_off`.
    let before = j.remote_rows();
    let approve = include_bytes!("../fixtures/cli_input_v1/host_approve.json");
    let replace = include_bytes!("../fixtures/cli_input_v1/host_replace.json");
    let resolve = include_bytes!("../fixtures/cli_input_v1/conflict_resolve.json");
    let select = include_bytes!("../fixtures/cli_input_v1/remote_select.json");
    let operation = comment["operation_id"].as_str().unwrap().to_owned();
    let repo = j.repo().to_owned();
    // (arguments, standard input, whether the verb is confirmed or a read)
    let verbs: Vec<(Vec<&str>, &[u8], bool)> = vec![
        (vec!["item", "sync", "--id", TICKET], &[], false),
        (vec!["repo", "sync"], &[], false),
        (vec!["poll", "once"], &[], false),
        (vec!["poll", "once", "--retire-completed"], &[], false),
        (vec!["item", "republish", "--id", TICKET], &[], true),
        (
            vec!["item", "resolve-history", "--id", TICKET, "--as", "release"],
            &[],
            true,
        ),
        (
            vec![
                "conflict",
                "resolve",
                "--operation-id",
                &operation,
                "--input",
                "-",
            ],
            resolve,
            false,
        ),
        (vec!["host", "approve", "--input", "-"], approve, true),
        (vec!["host", "replace", "--input", "-"], replace, true),
        (vec!["host", "observe"], &[], true),
        (vec!["remote", "history"], &[], true),
        (
            vec!["context", "retire", "--kind", "ticket", "--id", TICKET],
            &[],
            false,
        ),
        (vec!["context", "cleanup", "--id", TICKET], &[], true),
        (vec!["ticket", "close", "--id", TICKET], &[], true),
        (
            vec!["ticket", "withdraw-closure", "--id", TICKET],
            &[],
            true,
        ),
        (vec!["document", "promote", "--id", DOCUMENT], &[], true),
        (vec!["remote", "select", "--input", "-"], select, false),
        (
            vec!["operation", "resume", "--operation-id", &operation],
            &[],
            false,
        ),
    ];
    for (verb, stdin, prepared) in verbs {
        let request = j.request();
        let mut args = vec![verb[0], verb[1], "--repo", &repo];
        args.extend_from_slice(&verb[2..]);
        let read = matches!(verb[..2], ["host", "observe"] | ["remote", "history"]);
        if read {
            // A read has no request and no confirmation.
        } else if prepared {
            args.push("--prepare");
        } else {
            args.extend(["--request-id", &request]);
        }
        let answer = j.call(&args, stdin, 3, "publication_off");
        assert_eq!(answer["recovery"], json!([]), "{verb:?}: {answer}");
        assert_eq!(j.remote_rows(), before, "{verb:?}");
    }
    assert_eq!(j.count("remote_operation_records"), 0);

    // A branch Git made materializes, and then it is an item like any other.
    let repository = git2::Repository::open(&j.root).unwrap();
    branch_a_ticket(&repository, BRANCHED);
    let request = j.request();
    let materialized = j.call(
        &[
            "context",
            "materialize",
            "--repo",
            &repo,
            "--id",
            BRANCHED,
            "--request-id",
            &request,
        ],
        &[],
        0,
        "ok",
    );
    assert_eq!(materialized["data"]["created"], true, "{materialized}");
    let shown = j.call(
        &["ticket", "show", "--repo", &repo, "--id", BRANCHED],
        &[],
        0,
        "ok",
    );
    assert_eq!(shown["data"]["title"], "Branched ticket", "{shown}");
    let token = j.token("ticket", BRANCHED);
    j.authored(
        "ticket",
        "save",
        Some(BRANCHED),
        &json!({"observation": token, "body": "Saved after materializing.\n"}),
    );
    assert_eq!(j.remote_rows(), before);
    assert_eq!(j.count("remote_operation_records"), 0);
}
