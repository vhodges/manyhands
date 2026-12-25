//! What every journey shares: one person's checkout, driven through the
//! `manyhands-cli` binary, and a reader of what the server holds.
#![allow(dead_code)]

use std::{ffi::OsStr, path::PathBuf};

use manyhands::canonical::ItemId;
use serde_json::{Value, json};

use crate::{
    repository::RequestId,
    ssh_remote::SshRemoteFixture,
    support::cli::{self, CliEnv},
};

/// One person on one machine: a Git working copy and the CLI's home and data
/// directory for it.
pub struct Checkout {
    pub env: CliEnv,
    pub root: PathBuf,
    _dir: tempfile::TempDir,
}

pub fn new_id() -> String {
    ItemId::generate().to_string()
}

pub fn new_request() -> String {
    RequestId::new().to_string()
}

/// The commit identity every journey gives a checkout.
pub fn identity() -> Value {
    json!({"name": "Journey Person", "email": "journey@example.invalid"})
}

fn string(value: &Value) -> &str {
    value
        .as_str()
        .unwrap_or_else(|| panic!("not a string: {value}"))
}

impl Checkout {
    fn make(name: &str) -> (Self, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join(name);
        let env = CliEnv::new(dir.path().join("data"));
        // Line endings as a person's clone writes them, on every platform.
        std::fs::write(
            env.home.path().join(".gitconfig"),
            "[core]\n\tautocrlf = false\n",
        )
        .unwrap();
        (
            Self {
                env,
                root: root.clone(),
                _dir: dir,
            },
            root,
        )
    }

    /// A clone of the server's repository, made by path (no SSH in the test
    /// process), whose `origin` is the server's SSH URL.
    pub fn git(server: &SshRemoteFixture, name: &str) -> Self {
        let (checkout, root) = Self::make(name);
        let repository =
            git2::Repository::clone(server.repository_path().to_str().unwrap(), &root).unwrap();
        repository.remote_set_url("origin", &server.url()).unwrap();
        checkout
    }

    /// An empty directory, for `repo create`.
    pub fn empty(name: &str) -> Self {
        let (checkout, root) = Self::make(name);
        std::fs::create_dir(&root).unwrap();
        checkout
    }

    pub fn repo(&self) -> &str {
        self.root.to_str().unwrap()
    }

    pub fn git_repository(&self) -> git2::Repository {
        git2::Repository::open(&self.root).unwrap()
    }

    /// The commit a local branch names, when it exists.
    pub fn branch(&self, name: &str) -> Option<git2::Oid> {
        self.git_repository()
            .refname_to_id(&format!("refs/heads/{name}"))
            .ok()
    }

    /// The worktree of an item's editing context.
    pub fn worktree(&self, id: &str) -> PathBuf {
        self.root.join(".manyhands/worktrees").join(id)
    }

    /// One `manyhands-cli --json --non-interactive` run. The exit status, an
    /// empty stderr and the answer's `code` are checked first, and a
    /// difference panics with the whole call.
    pub fn call(&self, args: &[&str], input: Option<&Value>, code: &str, status: i32) -> Value {
        let mut full: Vec<&str> = args.to_vec();
        if args[0] != "key" {
            full.extend(["--repo", self.repo()]);
        }
        full.extend(["--json", "--non-interactive"]);
        let stdin = input.map(|value| serde_json::to_vec(value).unwrap());
        if stdin.is_some() {
            full.extend(["--input", "-"]);
        }
        let os: Vec<&OsStr> = full.iter().map(OsStr::new).collect();
        let run = match &stdin {
            Some(bytes) => cli::run_cli_with_stdin(&os, &self.env, bytes),
            None => cli::run_cli(&os, &self.env),
        };
        let shown = || {
            format!(
                "args: {full:?}\ninput: {input:?}\nstatus: {}\nstdout: {}\nstderr: {}",
                run.status,
                String::from_utf8_lossy(&run.stdout),
                String::from_utf8_lossy(&run.stderr),
            )
        };
        assert!(run.stderr.is_empty(), "stderr is not empty\n{}", shown());
        let answer: Value = serde_json::from_slice(&run.stdout)
            .unwrap_or_else(|error| panic!("stdout is not JSON ({error})\n{}", shown()));
        assert_eq!(answer["code"], code, "wrong code\n{}", shown());
        assert_eq!(run.status, status, "wrong exit status\n{}", shown());
        cli::json(&run)
    }

    /// `call` with a new request ID.
    pub fn mutate(&self, args: &[&str], input: Option<&Value>, code: &str, status: i32) -> Value {
        self.mutate_as(&new_request(), args, input, code, status)
    }

    /// `call` with the given request ID, for a request sent again.
    pub fn mutate_as(
        &self,
        request: &str,
        args: &[&str],
        input: Option<&Value>,
        code: &str,
        status: i32,
    ) -> Value {
        let mut full = args.to_vec();
        full.extend(["--request-id", request]);
        self.call(&full, input, code, status)
    }

    /// The prepare of a confirmed verb.
    pub fn prepared(&self, args: &[&str], input: Option<&Value>) -> Value {
        let mut full = args.to_vec();
        full.push("--prepare");
        self.call(&full, input, "ok", 0)
    }

    /// A confirmed verb: its prepare, then its confirmation. Returns the
    /// confirmation's answer.
    pub fn confirmed(&self, args: &[&str], input: Option<&Value>) -> Value {
        let preview = self.prepared(args, input);
        let confirmation = string(&preview["data"]["confirmation_id"]).to_owned();
        let mut full = args.to_vec();
        full.extend(["--confirm", &confirmation]);
        self.mutate(&full, input, "ok", 0)
    }

    /// Imports the one key file the server allows, and selects it.
    pub fn select_key(&self, server: &SshRemoteFixture) -> Value {
        let key = self.mutate(
            &["key", "import"],
            Some(&json!({
                "label": "Journey key",
                "private_key_path": server.client_key_path(),
            })),
            "ok",
            0,
        );
        let id = string(&key["data"]["id"]).to_owned();
        self.mutate(&["key", "select", "--key-id", &id], None, "ok", 0);
        key
    }

    /// `host observe`, then `host approve` of what it presented.
    pub fn approve_host(&self, server: &SshRemoteFixture) {
        let observed = self.call(&["host", "observe"], None, "ok", 0);
        assert!(
            observed["data"]["pinned_fingerprint"].is_null(),
            "{observed}"
        );
        assert_eq!(
            observed["data"]["presented_fingerprint"],
            server.host_identity().sha256
        );
        self.confirmed(&["host", "approve"], Some(&presented(&observed)));
    }

    /// `poll once`.
    pub fn poll(&self) -> Value {
        self.mutate(&["poll", "once"], None, "ok", 0)
    }

    /// `repo sync`, whose answer must say it published.
    pub fn sync(&self) -> Value {
        let synced = self.mutate(&["repo", "sync"], None, "ok", 0);
        assert_eq!(synced["effects"]["publication"], "published", "{synced}");
        synced
    }

    /// A checkout of a clone whose main has no Manyhands configuration:
    /// a key, enablement, the remote, host trust, a poll and `repo sync`.
    /// Returns the poll's answer.
    pub fn onboard_fresh(&self, server: &SshRemoteFixture) -> Value {
        self.select_key(server);
        self.confirmed(
            &["repo", "enable"],
            Some(&json!({"primary_branch": "main", "identity": identity()})),
        );
        let inspected = self.call(&["repo", "inspect"], None, "ok", 0);
        assert_eq!(
            inspected["data"]["identity_state"], "available",
            "{inspected}"
        );
        self.mutate(
            &["remote", "select"],
            Some(&json!({"name": "origin"})),
            "ok",
            0,
        );
        self.approve_host(server);
        let polled = self.poll();
        assert_eq!(
            disposition(&polled, "refs/heads/main").as_deref(),
            Some("local_ahead"),
            "{polled}"
        );
        self.sync();
        assert_eq!(
            Remote(server).branch("main"),
            self.branch("main"),
            "the server holds the checkout's main"
        );
        polled
    }

    /// A checkout of a clone whose main already holds a configuration that
    /// selects `origin`. Returns the poll's answer.
    pub fn onboard_clone(&self, server: &SshRemoteFixture) -> Value {
        self.select_key(server);
        self.confirmed(
            &["repo", "enable"],
            Some(&json!({"primary_branch": "main", "identity": identity()})),
        );
        let inspected = self.call(&["repo", "inspect"], None, "ok", 0);
        assert_eq!(
            inspected["data"]["identity_state"], "required",
            "{inspected}"
        );
        self.confirmed(&["repo", "identity-set"], Some(&identity()));
        self.mutate(
            &["remote", "select"],
            Some(&json!({"name": "origin"})),
            "already_applied",
            0,
        );
        self.approve_host(server);
        let polled = self.poll();
        assert_eq!(
            disposition(&polled, "refs/heads/main").as_deref(),
            Some("current"),
            "{polled}"
        );
        polled
    }
}

/// The `host approve` input for what `host observe` presented.
pub fn presented(observed: &Value) -> Value {
    let data = &observed["data"];
    json!({
        "authority": format!("{}:{}", string(&data["host"]), data["port"]),
        "algorithm": data["presented_algorithm"],
        "fingerprint": data["presented_fingerprint"],
    })
}

/// The disposition `poll once` reports for a target ref.
pub fn disposition(polled: &Value, target: &str) -> Option<String> {
    polled["data"]["targets"]
        .as_array()?
        .iter()
        .find(|entry| entry["target"] == target)
        .and_then(|entry| entry["disposition"].as_str().map(str::to_owned))
}

/// What the server holds, read from its bare repository by path.
pub struct Remote<'a>(pub &'a SshRemoteFixture);

impl Remote<'_> {
    fn repository(&self) -> git2::Repository {
        git2::Repository::open_bare(self.0.repository_path()).unwrap()
    }

    pub fn branch(&self, name: &str) -> Option<git2::Oid> {
        self.repository()
            .refname_to_id(&format!("refs/heads/{name}"))
            .ok()
    }

    /// A file's text at a branch's tip.
    pub fn file(&self, branch: &str, path: &str) -> Option<String> {
        let repository = self.repository();
        let tip = repository
            .refname_to_id(&format!("refs/heads/{branch}"))
            .ok()?;
        let tree = repository.find_commit(tip).ok()?.tree().ok()?;
        let entry = tree.get_path(std::path::Path::new(path)).ok()?;
        let blob = repository.find_blob(entry.id()).ok()?;
        Some(String::from_utf8_lossy(blob.content()).into_owned())
    }
}

/// The IDs of a list answer's items, in order.
pub fn listed(answer: &Value) -> Vec<String> {
    answer["data"]["items"]
        .as_array()
        .unwrap_or_else(|| panic!("no items: {answer}"))
        .iter()
        .map(|item| string(&item["id"]).to_owned())
        .collect()
}
