//! The definition write step (Cycle 04 K-8, K-10; design Part D): one
//! commit of one path, every refusal, line endings, the required outcomes
//! of a stopped write (W1 to W7, W9, W10; W8 and `operation resume` are the
//! boundary's conformance rows), approval by write, and the index.
//!
//! Tables run every row and report every failing row together, so that a run
//! against a stub shows each row red.

use std::{
    collections::BTreeMap,
    fs,
    panic::{AssertUnwindSafe, catch_unwind},
    path::Path,
    sync::Arc,
};

use git2::{Oid, Repository, Signature, Status, build::TreeUpdateBuilder};
use time::OffsetDateTime;

use super::{
    AbandonOperationOutcome, AbandonOperationRequest, AbandonableOperation, AddRemoteRequest,
    ApprovalByWrite, DefinitionChange, DefinitionWriteOutcome, DefinitionWriteRequest,
    EnableRepositoryRequest, FailurePoint, LifecycleLeasePhase, OperationId, OperationRemains,
    ProcessProbe, RepositoryError, RepositoryErrorKind, RepositoryService,
    SetPublicationRemoteRequest, mutation::Clock, repository_error_code,
};
use crate::{
    factory::{
        AgentFields, AgentPatch, ApprovalEntry, ApprovedBy, DefinitionDigest, DefinitionWrite,
        FactoryStore, PriorState, RepositoryUrl, TakeInput, WriteResult, apply_definition_write,
        definition_path, read_definition_set, waiting,
    },
    results::ResultCode,
};

const REMOTE_URL: &str = "ssh://fixture@127.0.0.1:1/repository";
const SOURCE: &str = "127.0.0.1:1/repository";
const WORKFLOW_PATH: &str = ".manyhands/factory/workflow.toml";
const AGENT_A: &str = ".manyhands/factory/agents/a.md";
const NOW: i64 = 1_800_000_000;

const WORKFLOW: &str = "\
statuses = [\"open\", \"review\"]
approval = \"review\"

[[queue]]
name = \"build\"
owner = \"Alice <a@x.io>\" # keep me
";

struct FixedClock;

/// A clock `.0` seconds past `NOW`.
struct ShiftedClock(i64);

impl Clock for ShiftedClock {
    fn now(&self) -> OffsetDateTime {
        OffsetDateTime::from_unix_timestamp(NOW + self.0).unwrap()
    }
}

impl Clock for FixedClock {
    fn now(&self) -> OffsetDateTime {
        OffsetDateTime::from_unix_timestamp(NOW).unwrap()
    }
}

/// A process probe that finds no process: a row left by a stopped call has
/// no live holder.
struct Gone;

impl ProcessProbe for Gone {
    fn exists(&self, _: u32) -> bool {
        false
    }
}

fn at() -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(NOW).unwrap()
}

fn add_agent(name: &str) -> DefinitionWrite {
    DefinitionWrite::AgentAdd(AgentFields {
        name: name.into(),
        harness: "claude".into(),
        model: None,
        may_set: None,
        take: vec![take("build")],
        body: "Work on it.\n".into(),
    })
}

fn take(queue: &str) -> TakeInput {
    TakeInput {
        queue: Some(vec![queue.into()]),
        ..TakeInput::default()
    }
}

fn save_agent(name: &str, observation: &[u8], patch: AgentPatch) -> DefinitionWrite {
    DefinitionWrite::AgentSave {
        name: name.into(),
        observation: DefinitionDigest::of(observation).to_hex(),
        patch,
    }
}

fn body(text: &str) -> AgentPatch {
    AgentPatch {
        body: Some(text.into()),
        ..AgentPatch::default()
    }
}

fn queue_add(name: &str, owner: &str) -> DefinitionWrite {
    DefinitionWrite::QueueAdd {
        name: name.into(),
        owner: owner.into(),
    }
}

fn queue_save(name: &str, owner: &str) -> DefinitionWrite {
    DefinitionWrite::QueueSave {
        name: name.into(),
        owner: owner.into(),
    }
}

/// The bytes a write makes of `base`.
fn made(base: Option<&[u8]>, write: &DefinitionWrite) -> Vec<u8> {
    match apply_definition_write(base, write).unwrap() {
        WriteResult::Bytes(bytes) => bytes,
        WriteResult::Unchanged => panic!("the write was to change something"),
    }
}

fn digest(bytes: &[u8]) -> DefinitionDigest {
    DefinitionDigest::of(bytes)
}

fn commit_all(repo: &Repository, message: &str) -> Oid {
    let mut index = repo.index().unwrap();
    index
        .add_all(["*"], git2::IndexAddOption::DEFAULT, None)
        .unwrap();
    index.update_all(["*"], None).unwrap();
    index.write().unwrap();
    let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
    let sig = Signature::now("Fixture", "fixture@example.invalid").unwrap();
    let parent = repo.head().ok().and_then(|head| head.peel_to_commit().ok());
    repo.commit(
        Some("HEAD"),
        &sig,
        &sig,
        message,
        &tree,
        &parent.iter().collect::<Vec<_>>(),
    )
    .unwrap()
}

/// What a repository holds that a write must leave alone or change only as
/// the row says: the primary's tip, the index, the working tree and the
/// store.
#[derive(Debug, PartialEq, Eq)]
struct Snapshot {
    head: String,
    tip: Oid,
    index: Vec<(String, Oid, u32)>,
    files: BTreeMap<String, Vec<u8>>,
    store: Vec<StoreRow>,
}

type StoreRow = (String, String, String, Vec<u8>, String, String, bool);

struct Fx {
    root: tempfile::TempDir,
    data: tempfile::TempDir,
    factory: tempfile::TempDir,
    repo: Repository,
    service: RepositoryService,
    factory_set: bool,
    /// The tip a request is accepted at, when a row fixes it before it
    /// moves the primary.
    accepted: std::cell::Cell<Option<Oid>>,
}

impl Fx {
    /// A registered repository with a publication remote URL, a factory
    /// directory and a committed workflow.
    fn new() -> Self {
        Self::with(true, true, Some(WORKFLOW))
    }

    fn with(url: bool, factory: bool, workflow: Option<&str>) -> Self {
        let root = tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap();
        let data = tempfile::tempdir().unwrap();
        let factory_dir = tempfile::tempdir().unwrap();
        let repo = Repository::init(root.path()).unwrap();
        let mut config = repo.config().unwrap();
        config.set_bool("core.autocrlf", false).unwrap();
        config.set_str("user.name", "Fixture").unwrap();
        config
            .set_str("user.email", "fixture@example.invalid")
            .unwrap();
        repo.set_head("refs/heads/main").unwrap();
        fs::write(root.path().join("README.md"), "readme\n").unwrap();
        fs::create_dir_all(root.path().join("src")).unwrap();
        fs::write(root.path().join("src/x"), "x\n").unwrap();
        commit_all(&repo, "fixture");
        let service = Self::service_over(data.path(), factory_dir.path(), factory);
        service
            .enable(EnableRepositoryRequest {
                root: root.path().into(),
                primary_branch: "main".into(),
                identity: None,
                operation_id: OperationId::new(),
            })
            .unwrap();
        commit_all(&repo, "fixture");
        if url {
            service
                .add_remote(AddRemoteRequest {
                    root: root.path().into(),
                    name: "origin".into(),
                    url: REMOTE_URL.into(),
                    operation_id: OperationId::new(),
                })
                .unwrap();
            service
                .set_publication_remote(SetPublicationRemoteRequest {
                    root: root.path().into(),
                    name: Some("origin".into()),
                    operation_id: OperationId::new(),
                })
                .unwrap();
        }
        if let Some(workflow) = workflow {
            fs::create_dir_all(root.path().join(".manyhands/factory")).unwrap();
            fs::write(root.path().join(WORKFLOW_PATH), workflow).unwrap();
            commit_all(&repo, "workflow");
        }
        Self {
            root,
            data,
            factory: factory_dir,
            repo,
            service,
            factory_set: factory,
            accepted: std::cell::Cell::new(None),
        }
    }

    fn service_over(data: &Path, factory: &Path, with_factory: bool) -> RepositoryService {
        RepositoryService::open_at(data)
            .unwrap()
            .with_factory_directory(with_factory.then(|| factory.to_owned()))
            .with_clock_for_testing(Arc::new(FixedClock))
            .with_process_probe_for_testing(Arc::new(Gone))
    }

    /// A service over the same data that stops once at `point`.
    fn failing(&self, point: FailurePoint) -> RepositoryService {
        RepositoryService::open_at_with_failure_point_for_testing(self.data.path(), point)
            .unwrap()
            .with_factory_directory(self.factory_set.then(|| self.factory.path().to_owned()))
            .with_clock_for_testing(Arc::new(FixedClock))
            .with_process_probe_for_testing(Arc::new(Gone))
    }

    /// A fresh service over the same data, as a restarted process has.
    fn again(&self) -> RepositoryService {
        Self::service_over(self.data.path(), self.factory.path(), self.factory_set)
    }

    /// A fresh service whose clock is `seconds` past `NOW`.
    fn again_later(&self, seconds: i64) -> RepositoryService {
        RepositoryService::open_at(self.data.path())
            .unwrap()
            .with_factory_directory(self.factory_set.then(|| self.factory.path().to_owned()))
            .with_clock_for_testing(Arc::new(ShiftedClock(seconds)))
            .with_process_probe_for_testing(Arc::new(Gone))
    }

    fn root(&self) -> &Path {
        self.root.path()
    }

    fn tip(&self) -> Oid {
        self.repo.refname_to_id("refs/heads/main").unwrap()
    }

    /// A request for `write`, accepted at the primary's tip now.
    fn request(&self, write: DefinitionWrite) -> DefinitionWriteRequest {
        DefinitionWriteRequest {
            root: self.root().to_owned(),
            write,
            operation_id: OperationId::new(),
            accepted_at: self.accepted.get().unwrap_or_else(|| self.tip()),
        }
    }

    fn put(&self, path: &str, bytes: &[u8]) {
        let full = self.root().join(path);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(full, bytes).unwrap();
    }

    fn file(&self, path: &str) -> Option<Vec<u8>> {
        fs::read(self.root().join(path)).ok()
    }

    /// Commits `bytes` at `path` as by hand: the files and the index move
    /// with it.
    fn commit_by_hand(&self, path: &str, bytes: &[u8]) -> Oid {
        self.put(path, bytes);
        commit_all(&self.repo, "by hand")
    }

    /// A commit of `edits` on the primary's tip by another writer that
    /// touches neither the index nor the working tree.
    fn foreign_commit(&self, edits: &[(&str, &[u8])], message: &str) -> Oid {
        let parent = self.repo.find_commit(self.tip()).unwrap();
        let mut update = TreeUpdateBuilder::new();
        for (path, bytes) in edits {
            update.upsert(path, self.repo.blob(bytes).unwrap(), git2::FileMode::Blob);
        }
        let tree = update
            .create_updated(&self.repo, &parent.tree().unwrap())
            .unwrap();
        let tree = self.repo.find_tree(tree).unwrap();
        let sig = Signature::now("Other", "other@example.invalid").unwrap();
        self.repo
            .commit(
                Some("refs/heads/main"),
                &sig,
                &sig,
                message,
                &tree,
                &[&parent],
            )
            .unwrap()
    }

    /// Commits `bytes` at `path` with `mode` (an executable, a link) on the
    /// primary, and checks the tree out so that the working tree and the
    /// index are clean.
    fn commit_entry(&self, path: &str, bytes: &[u8], mode: git2::FileMode) {
        let parent = self.repo.find_commit(self.tip()).unwrap();
        let mut update = TreeUpdateBuilder::new();
        update.upsert(path, self.repo.blob(bytes).unwrap(), mode);
        let tree = update
            .create_updated(&self.repo, &parent.tree().unwrap())
            .unwrap();
        let tree = self.repo.find_tree(tree).unwrap();
        let sig = Signature::now("Fixture", "fixture@example.invalid").unwrap();
        self.repo
            .commit(
                Some("refs/heads/main"),
                &sig,
                &sig,
                "entry",
                &tree,
                &[&parent],
            )
            .unwrap();
        self.repo
            .checkout_head(Some(git2::build::CheckoutBuilder::new().force()))
            .unwrap();
    }

    fn blob_at(&self, commit: Oid, path: &str) -> Option<Vec<u8>> {
        let tree = self.repo.find_commit(commit).unwrap().tree().unwrap();
        let entry = tree.get_path(Path::new(path)).ok()?;
        Some(self.repo.find_blob(entry.id()).unwrap().content().to_vec())
    }

    fn index_entry(&self, path: &str) -> Option<(Oid, u32)> {
        let mut index = self.repo.index().unwrap();
        index.read(true).unwrap();
        index
            .get_path(Path::new(path), 0)
            .map(|entry| (entry.id, entry.mode))
    }

    fn snapshot(&self) -> Snapshot {
        let mut index = self.repo.index().unwrap();
        index.read(true).unwrap();
        let index = index
            .iter()
            .map(|entry| (String::from_utf8(entry.path).unwrap(), entry.id, entry.mode))
            .collect();
        let mut files = BTreeMap::new();
        walk(self.root(), self.root(), &mut files);
        Snapshot {
            head: self
                .repo
                .find_reference("HEAD")
                .unwrap()
                .symbolic_target()
                .map_or_else(|| "detached".to_owned(), str::to_owned),
            tip: self.tip(),
            index,
            files,
            store: self.store_rows(),
        }
    }

    fn store_rows(&self) -> Vec<StoreRow> {
        let path = self.factory.path().join("store.sqlite3");
        if !path.is_file() {
            return Vec::new();
        }
        let connection = rusqlite::Connection::open(path).unwrap();
        let has_table: bool = connection
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name = 'definition_approvals')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        if !has_table {
            return Vec::new();
        }
        let mut statement = connection
            .prepare(
                "SELECT source, path, digest, content, approved_at, approved_by, removed
                   FROM definition_approvals ORDER BY source, path",
            )
            .unwrap();
        statement
            .query_map([], |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                    row.get(6)?,
                ))
            })
            .unwrap()
            .map(Result::unwrap)
            .collect()
    }

    fn store(&self) -> FactoryStore {
        FactoryStore::open_or_create(self.factory.path()).unwrap()
    }

    fn source(&self) -> RepositoryUrl {
        RepositoryUrl::parse(REMOTE_URL).unwrap()
    }

    /// Records `bytes` as the approved version of `path`, as `by`.
    fn approve(&self, path: &str, bytes: &[u8], by: ApprovedBy) {
        self.store()
            .approve(
                &self.source(),
                path,
                bytes,
                digest(bytes),
                PriorState::Absent,
                by,
                OffsetDateTime::from_unix_timestamp(NOW - 1000).unwrap(),
            )
            .unwrap();
    }

    /// Begins the operation's row and ends the call, as a process killed
    /// before its intent does: nothing is written, the row has no step.
    fn begin_row_only(&self, request: &DefinitionWriteRequest) {
        let (repository, root) = super::canonical_repository_root(
            self.root(),
            super::RepositoryOperation::WriteDefinition,
        )
        .unwrap();
        drop(
            self.service
                .begin_lifecycle(
                    &repository,
                    &root,
                    super::RepositoryOperation::WriteDefinition,
                    request.operation_id,
                    &definition_path(&request.write).unwrap(),
                )
                .unwrap(),
        );
    }

    fn standing(&self, request: &DefinitionWriteRequest) -> AbandonableOperation {
        self.service
            .abandonable_operation(self.root(), request.operation_id)
            .unwrap()
    }

    fn pending_operations(&self) -> usize {
        self.service.recovery_inspection(self.root()).unwrap().len()
    }

    /// Runs `request` with a service that stops at `point`, and checks it
    /// stopped there.
    fn stop_at(&self, point: FailurePoint, request: &DefinitionWriteRequest) {
        let error = self
            .failing(point)
            .write_definition(request.clone())
            .unwrap_err();
        assert_eq!(error.kind, RepositoryErrorKind::InjectedFailure, "{error}");
        assert!(error.to_string().contains(&format!("{point:?}")), "{error}");
    }

    /// The commits of the primary's first-parent history above `base`, newest
    /// first.
    fn commits_above(&self, base: Oid) -> Vec<Oid> {
        let mut commits = Vec::new();
        let mut at = self.tip();
        while at != base {
            commits.push(at);
            at = self.repo.find_commit(at).unwrap().parent_id(0).unwrap();
        }
        commits
    }

    fn message(&self, commit: Oid) -> String {
        self.repo
            .find_commit(commit)
            .unwrap()
            .message()
            .unwrap()
            .to_owned()
    }

    /// What a first run answers for a write of `bytes` over a base that was
    /// `base`: the fields a retry must give again.
    fn expected_answer(
        &self,
        request: &DefinitionWriteRequest,
        base: Option<&[u8]>,
        approval: ApprovalByWrite,
    ) -> DefinitionWriteOutcome {
        let bytes = made(base, &request.write);
        DefinitionWriteOutcome {
            path: definition_path(&request.write).unwrap(),
            name: name_of(&request.write),
            source: Some(self.source()),
            change: Some(if base.is_some() {
                DefinitionChange::Changed
            } else {
                DefinitionChange::Added
            }),
            digest: digest(&bytes),
            approval: Some(approval),
            commit_oid: None,
            discovery_pending: false,
        }
    }

    /// Checks the end state of a write that finished as a first run does:
    /// one commit made on the accepted tip, the answer, the index entry and
    /// the file at the commit, the operation completed.
    fn assert_finished(
        &self,
        request: &DefinitionWriteRequest,
        outcome: &DefinitionWriteOutcome,
        expected: &DefinitionWriteOutcome,
        label: &str,
    ) {
        let path = &expected.path;
        let commit = outcome.commit_oid.expect(label);
        let mut answer = outcome.clone();
        answer.commit_oid = None;
        assert_eq!(&answer, expected, "{label}");
        let own: Vec<Oid> = self
            .commits_above(request.accepted_at)
            .into_iter()
            .filter(|commit| {
                self.message(*commit)
                    .starts_with(&message_of(&request.write))
            })
            .collect();
        assert_eq!(own, vec![commit], "{label}: one commit of the write");
        assert_eq!(
            self.repo.find_commit(commit).unwrap().parent_id(0).unwrap(),
            request.accepted_at,
            "{label}: made on the accepted tip"
        );
        let blob = self.blob_at(commit, path).expect(label);
        assert_eq!(digest(&blob), expected.digest, "{label}");
        let entry = self.index_entry(path).expect(label);
        assert_eq!(
            self.repo.find_blob(entry.0).unwrap().content(),
            blob.as_slice(),
            "{label}: the index entry holds the commit's blob"
        );
        assert_eq!(self.file(path).as_deref(), Some(blob.as_slice()), "{label}");
        assert_eq!(
            self.standing(request),
            AbandonableOperation::Completed,
            "{label}"
        );
        assert_eq!(self.pending_operations(), 0, "{label}");
    }
}

fn walk(root: &Path, directory: &Path, files: &mut BTreeMap<String, Vec<u8>>) {
    for entry in fs::read_dir(directory).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        if path.file_name().is_some_and(|name| name == ".git") {
            continue;
        }
        let relative = path
            .strip_prefix(root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        let kind = fs::symlink_metadata(&path).unwrap().file_type();
        if kind.is_symlink() {
            let target = fs::read_link(&path).unwrap();
            files.insert(relative, format!("-> {}", target.display()).into_bytes());
        } else if kind.is_dir() {
            walk(root, &path, files);
        } else {
            files.insert(relative, fs::read(&path).unwrap());
        }
    }
}

fn name_of(write: &DefinitionWrite) -> String {
    match write {
        DefinitionWrite::AgentAdd(fields) => fields.name.clone(),
        DefinitionWrite::AgentSave { name, .. }
        | DefinitionWrite::QueueAdd { name, .. }
        | DefinitionWrite::QueueSave { name, .. } => name.clone(),
    }
}

/// The first line of the commit message of a write (R-22).
fn message_of(write: &DefinitionWrite) -> String {
    let name = name_of(write);
    match write {
        DefinitionWrite::AgentAdd(_) => format!("Add agent {name}"),
        DefinitionWrite::AgentSave { .. } => format!("Change agent {name}"),
        DefinitionWrite::QueueAdd { .. } => format!("Add queue {name}"),
        DefinitionWrite::QueueSave { .. } => format!("Change queue {name}"),
    }
}

/// Runs every row, and fails once with every row that failed.
/// A table's rows: a label and the row's whole arrange, act and assert.
type Rows = Vec<(&'static str, Box<dyn FnOnce()>)>;

fn run_rows(rows: Rows) {
    let mut failed = Vec::new();
    for (label, row) in rows {
        if let Err(panic) = catch_unwind(AssertUnwindSafe(row)) {
            let reason = panic
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| panic.downcast_ref::<&str>().map(|text| (*text).to_owned()))
                .unwrap_or_default();
            failed.push(format!("{label}: {reason}"));
        }
    }
    assert!(failed.is_empty(), "rows failed:\n{}", failed.join("\n"));
}

fn code_of(error: &RepositoryError) -> ResultCode {
    repository_error_code(error.kind)
}

/// A commit with an unstaged edit and a staged edit elsewhere, to show a
/// write leaves them be.
fn dirty_elsewhere(fx: &Fx) {
    fx.put("README.md", b"staged edit\n");
    let mut index = fx.repo.index().unwrap();
    index.add_path(Path::new("README.md")).unwrap();
    index.write().unwrap();
    fx.put("src/x", b"unstaged edit\n");
}

#[test]
fn the_commit_holds_only_the_written_path() {
    let fx = Fx::new();
    dirty_elsewhere(&fx);
    let request = fx.request(add_agent("a"));
    let before = fx.snapshot();
    let outcome = fx.service.write_definition(request.clone()).unwrap();
    let commit = outcome.commit_oid.unwrap();
    let parent = fx.repo.find_commit(commit).unwrap().parent(0).unwrap();
    assert_eq!(parent.id(), before.tip);
    assert_eq!(fx.tip(), commit);
    assert!(fx.message(commit).starts_with("Add agent a"));
    let diff = fx
        .repo
        .diff_tree_to_tree(
            Some(&parent.tree().unwrap()),
            Some(&fx.repo.find_commit(commit).unwrap().tree().unwrap()),
            None,
        )
        .unwrap();
    let paths: Vec<_> = diff
        .deltas()
        .map(|delta| {
            (
                delta
                    .new_file()
                    .path()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned(),
                delta.status(),
            )
        })
        .collect();
    assert_eq!(paths, vec![(AGENT_A.to_owned(), git2::Delta::Added)]);
    let bytes = made(None, &request.write);
    assert_eq!(fx.blob_at(commit, AGENT_A), Some(bytes.clone()));
    // The staged edit is still staged, the unstaged one still unstaged.
    assert!(
        fx.repo
            .status_file(Path::new("README.md"))
            .unwrap()
            .contains(Status::INDEX_MODIFIED)
    );
    assert!(
        fx.repo
            .status_file(Path::new("src/x"))
            .unwrap()
            .contains(Status::WT_MODIFIED)
    );
    let after = fx.snapshot();
    // The index differs only in the agent file's entry, which is the blob.
    let mut index = after.index.clone();
    let entry = index
        .iter()
        .position(|(path, _, _)| path == AGENT_A)
        .expect("the agent file is indexed");
    let (_, id, _) = index.remove(entry);
    assert_eq!(fx.repo.find_blob(id).unwrap().content(), bytes.as_slice());
    assert_eq!(index, before.index);
    // The working tree differs only in the new file.
    let mut files = after.files.clone();
    assert_eq!(files.remove(AGENT_A), Some(bytes));
    assert_eq!(files, before.files);
}

/// A configuration that works by pull requests.
const PULL_REQUEST_CONFIGURATION: &[u8] =
    b"format_version = 2\nintegration = \"pull_request\"\nprimary_branch = \"main\"\npublication_remote = \"origin\"\n";

#[test]
fn every_refusal_of_the_write_step() {
    /// What a row ends in.
    enum Ends {
        /// Refused with this code, everything as it was.
        Refused(ResultCode),
        /// The write is made.
        Written,
        /// `already_applied`: an answer with no change, no commit, no row.
        AlreadyApplied,
    }
    struct Row {
        label: &'static str,
        /// Without a committed workflow.
        workflow: bool,
        arrange: fn(&Fx) -> DefinitionWrite,
        ends: Ends,
    }
    let table = vec![
        Row {
            label: "an invalid configuration committed at HEAD",
            workflow: true,
            arrange: |fx| {
                fx.commit_by_hand(
                    ".manyhands/config.toml",
                    b"this is = not [ a configuration\n",
                );
                add_agent("a")
            },
            ends: Ends::Refused(ResultCode::InvalidConfiguration),
        },
        Row {
            label: "an uncommitted edit of the configuration does not refuse",
            workflow: true,
            arrange: |fx| {
                let path = fx.root().join(".manyhands/config.toml");
                let mut text = fs::read_to_string(&path).unwrap();
                text.push_str("# an edit that is not committed\n");
                fs::write(path, text).unwrap();
                add_agent("a")
            },
            ends: Ends::Written,
        },
        Row {
            label: "another branch checked out",
            workflow: true,
            arrange: |fx| {
                let tip = fx.repo.find_commit(fx.tip()).unwrap();
                fx.repo.branch("other", &tip, false).unwrap();
                fx.repo.set_head("refs/heads/other").unwrap();
                add_agent("a")
            },
            ends: Ends::Refused(ResultCode::WrongBranch),
        },
        Row {
            label: "the path staged",
            workflow: true,
            arrange: |fx| {
                fx.put(AGENT_A, b"staged by hand\n");
                let mut index = fx.repo.index().unwrap();
                index.add_path(Path::new(AGENT_A)).unwrap();
                index.write().unwrap();
                add_agent("a")
            },
            ends: Ends::Refused(ResultCode::WorktreeNotClean),
        },
        Row {
            label: "the path changed in the working tree",
            workflow: true,
            arrange: |fx| {
                let base = made(None, &add_agent("a"));
                fx.commit_by_hand(AGENT_A, &base);
                fx.put(AGENT_A, b"edited after the commit\n");
                save_agent("a", &base, body("New.\n"))
            },
            ends: Ends::Refused(ResultCode::WorktreeNotClean),
        },
        Row {
            label: "occupied: an agent that is present",
            workflow: true,
            arrange: |fx| {
                let other = made(None, &save_free_agent());
                fx.commit_by_hand(AGENT_A, &other);
                add_agent("a")
            },
            ends: Ends::Refused(ResultCode::OccupiedPath),
        },
        Row {
            label: "occupied: a queue present with another owner",
            workflow: true,
            arrange: |_| queue_add("build", "Bob <b@x.io>"),
            ends: Ends::Refused(ResultCode::OccupiedPath),
        },
        Row {
            label: "occupied: a parent that is a file at HEAD",
            workflow: true,
            arrange: |fx| {
                fx.commit_by_hand(
                    ".manyhands/factory/agents",
                    b"a file where a directory goes\n",
                );
                add_agent("a")
            },
            ends: Ends::Refused(ResultCode::OccupiedPath),
        },
        Row {
            label: "path_not_found: agent save of an absent agent",
            workflow: true,
            arrange: |_| save_agent("a", b"", body("New.\n")),
            ends: Ends::Refused(ResultCode::PathNotFound),
        },
        Row {
            label: "path_not_found: queue add without a workflow",
            workflow: false,
            arrange: |_| queue_add("test", "Bob <b@x.io>"),
            ends: Ends::Refused(ResultCode::PathNotFound),
        },
        Row {
            label: "path_not_found: queue save without a workflow",
            workflow: false,
            arrange: |_| queue_save("build", "Bob <b@x.io>"),
            ends: Ends::Refused(ResultCode::PathNotFound),
        },
        Row {
            label: "path_not_found: queue save of an absent queue",
            workflow: true,
            arrange: |_| queue_save("nowhere", "Bob <b@x.io>"),
            ends: Ends::Refused(ResultCode::PathNotFound),
        },
        Row {
            label: "an agent base whose front matter does not parse",
            workflow: true,
            arrange: |fx| {
                let base = b"no front matter at all\n";
                fx.commit_by_hand(AGENT_A, base);
                save_agent("a", base, body("New.\n"))
            },
            ends: Ends::Refused(ResultCode::InvalidInput),
        },
        Row {
            label: "a workflow base that does not parse",
            workflow: true,
            arrange: |fx| {
                fx.commit_by_hand(WORKFLOW_PATH, b"statuses = = [\n");
                queue_add("test", "Bob <b@x.io>")
            },
            ends: Ends::Refused(ResultCode::InvalidInput),
        },
        Row {
            label: "a workflow base that writes its queues other than as tables",
            workflow: true,
            arrange: |fx| {
                fx.commit_by_hand(
                    WORKFLOW_PATH,
                    b"statuses = [\"open\", \"review\"]\napproval = \"review\"\nqueue = [{ name = \"build\", owner = \"Alice <a@x.io>\" }]\n",
                );
                queue_add("test", "Bob <b@x.io>")
            },
            ends: Ends::Refused(ResultCode::InvalidInput),
        },
        Row {
            label: "a problem the write introduces: a status the workflow lacks",
            workflow: true,
            arrange: |_| {
                DefinitionWrite::AgentAdd(AgentFields {
                    name: "a".into(),
                    harness: "claude".into(),
                    model: None,
                    may_set: None,
                    take: vec![TakeInput {
                        status: Some(vec!["nowhere".into()]),
                        ..TakeInput::default()
                    }],
                    body: "Work.\n".into(),
                })
            },
            ends: Ends::Refused(ResultCode::InvalidInput),
        },
        Row {
            label: "a problem the base already had does not refuse",
            workflow: true,
            arrange: |fx| {
                // `may_set` names a status the workflow lacks: a problem of
                // the base, which a save of the body leaves as it was.
                let base = b"---\nharness: claude\nmay_set:\n- nowhere\ntake:\n- queue:\n  - build\n---\nOld.\n";
                fx.commit_by_hand(AGENT_A, base);
                save_agent("a", base, body("New.\n"))
            },
            ends: Ends::Written,
        },
        Row {
            label: "a foreign commit on the primary between acceptance and the write",
            workflow: true,
            arrange: |fx| {
                fx.accepted.set(Some(fx.tip()));
                fx.foreign_commit(&[("docs/other.md", b"other\n")], "other work");
                add_agent("a")
            },
            ends: Ends::Refused(ResultCode::ExternalChange),
        },
        Row {
            label: "an invalid configuration committed after acceptance",
            workflow: true,
            arrange: |fx| {
                fx.accepted.set(Some(fx.tip()));
                fx.commit_by_hand(
                    ".manyhands/config.toml",
                    b"this is = not [ a configuration\n",
                );
                add_agent("a")
            },
            ends: Ends::Refused(ResultCode::InvalidConfiguration),
        },
        Row {
            label: "the mode committed as pull_request at HEAD",
            workflow: true,
            arrange: |fx| {
                fx.commit_by_hand(".manyhands/config.toml", PULL_REQUEST_CONFIGURATION);
                add_agent("a")
            },
            ends: Ends::Refused(ResultCode::PullRequestMode),
        },
        Row {
            label: "the mode committed as pull_request after acceptance",
            workflow: true,
            arrange: |fx| {
                fx.accepted.set(Some(fx.tip()));
                fx.commit_by_hand(".manyhands/config.toml", PULL_REQUEST_CONFIGURATION);
                add_agent("a")
            },
            ends: Ends::Refused(ResultCode::PullRequestMode),
        },
        Row {
            label: "occupied: a parent that is a file in the index",
            workflow: true,
            arrange: |fx| {
                fx.put(
                    ".manyhands/factory/agents",
                    b"staged where a directory goes\n",
                );
                let mut index = fx.repo.index().unwrap();
                index
                    .add_path(Path::new(".manyhands/factory/agents"))
                    .unwrap();
                index.write().unwrap();
                fs::remove_file(fx.root().join(".manyhands/factory/agents")).unwrap();
                add_agent("a")
            },
            ends: Ends::Refused(ResultCode::OccupiedPath),
        },
        Row {
            label: "occupied: a parent that is a regular file in the working tree",
            workflow: true,
            arrange: |fx| {
                fx.put(
                    ".manyhands/factory/agents",
                    b"typed where a directory goes\n",
                );
                add_agent("a")
            },
            ends: Ends::Refused(ResultCode::OccupiedPath),
        },
        Row {
            label: "an untracked file at the path of an agent add",
            workflow: true,
            arrange: |fx| {
                fx.put(AGENT_A, b"typed by a person\n");
                add_agent("a")
            },
            ends: Ends::Refused(ResultCode::WorktreeNotClean),
        },
        Row {
            label: "occupied: a committed executable at the path",
            workflow: true,
            arrange: |fx| {
                fx.commit_entry(AGENT_A, b"#!/bin/sh\n", git2::FileMode::BlobExecutable);
                add_agent("a")
            },
            ends: Ends::Refused(ResultCode::OccupiedPath),
        },
        Row {
            label: "occupied: a committed symbolic link at the path",
            workflow: true,
            arrange: |fx| {
                fx.commit_entry(AGENT_A, b"elsewhere", git2::FileMode::Link);
                add_agent("a")
            },
            ends: Ends::Refused(ResultCode::OccupiedPath),
        },
        Row {
            label: "occupied: a tree at the path",
            workflow: true,
            arrange: |fx| {
                fx.commit_by_hand(".manyhands/factory/agents/a.md/inner", b"1\n");
                add_agent("a")
            },
            ends: Ends::Refused(ResultCode::OccupiedPath),
        },
        Row {
            label: "agent save with a stale observation",
            workflow: true,
            arrange: |fx| {
                let base = made(None, &add_agent("a"));
                fx.commit_by_hand(AGENT_A, &base);
                save_agent("a", b"what agent show saw before", body("New.\n"))
            },
            ends: Ends::Refused(ResultCode::ExternalChange),
        },
        Row {
            label: "already_applied: the file is what the write makes it",
            workflow: true,
            arrange: |fx| {
                fx.commit_by_hand(AGENT_A, &made(None, &add_agent("a")));
                add_agent("a")
            },
            ends: Ends::AlreadyApplied,
        },
    ];
    #[cfg(unix)]
    let table = {
        let mut table = table;
        table.push(Row {
            label: "occupied: a parent that is a symbolic link in the working tree",
            workflow: true,
            arrange: |fx| {
                let elsewhere = fx.root().join("elsewhere");
                fs::create_dir_all(&elsewhere).unwrap();
                std::os::unix::fs::symlink(&elsewhere, fx.root().join(".manyhands/factory/agents"))
                    .unwrap();
                add_agent("a")
            },
            ends: Ends::Refused(ResultCode::OccupiedPath),
        });
        table.push(Row {
            label: "the path made executable",
            workflow: true,
            arrange: |fx| {
                use std::os::unix::fs::PermissionsExt;
                let base = made(None, &add_agent("a"));
                fx.commit_by_hand(AGENT_A, &base);
                let path = fx.root().join(AGENT_A);
                fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
                save_agent("a", &base, body("New.\n"))
            },
            ends: Ends::Refused(ResultCode::WorktreeNotClean),
        });
        table
    };
    run_rows(
        table
            .into_iter()
            .map(|row| {
                let label = row.label;
                let run: Box<dyn FnOnce()> = Box::new(move || {
                    let fx = Fx::with(true, true, row.workflow.then_some(WORKFLOW));
                    let write = (row.arrange)(&fx);
                    let request = fx.request(write);
                    let before = fx.snapshot();
                    let result = fx.service.write_definition(request.clone());
                    match row.ends {
                        Ends::Refused(code) => {
                            let error = result.expect_err(row.label);
                            assert_eq!(code_of(&error), code, "{}: {error}", row.label);
                            assert_eq!(fx.snapshot(), before, "{}", row.label);
                            assert_eq!(fx.pending_operations(), 0, "{}", row.label);
                        }
                        Ends::Written => {
                            let outcome = result.expect(row.label);
                            assert!(outcome.commit_oid.is_some(), "{}", row.label);
                            assert_eq!(fx.commits_above(before.tip).len(), 1, "{}", row.label);
                            assert_eq!(fx.pending_operations(), 0, "{}", row.label);
                        }
                        Ends::AlreadyApplied => {
                            let outcome = result.expect(row.label);
                            assert_eq!(outcome.change, None, "{}", row.label);
                            assert_eq!(outcome.approval, None, "{}", row.label);
                            assert_eq!(outcome.commit_oid, None, "{}", row.label);
                            assert_eq!(fx.snapshot(), before, "{}", row.label);
                            assert_eq!(fx.pending_operations(), 0, "{}", row.label);
                        }
                    }
                });
                (label, run)
            })
            .collect(),
    );
}

/// An agent that differs from `add_agent("a")` in its body.
fn save_free_agent() -> DefinitionWrite {
    DefinitionWrite::AgentAdd(AgentFields {
        name: "a".into(),
        harness: "claude".into(),
        model: None,
        may_set: None,
        take: vec![take("build")],
        body: "Another body.\n".into(),
    })
}

#[test]
fn line_ending_conversion_is_not_a_change() {
    let fx = Fx::new();
    fx.repo
        .config()
        .unwrap()
        .set_bool("core.autocrlf", true)
        .unwrap();
    // The workflow is checked out with CRLF, as autocrlf leaves it.
    fx.put(WORKFLOW_PATH, WORKFLOW.replace('\n', "\r\n").as_bytes());
    // What `git add` would stage for the file, on a handle opened after the
    // setting: libgit2's own status reads the file as modified (its size
    // differs), so the premise is asked of the filters directly.
    let staged = |fx: &Fx| {
        let opened = Repository::open(fx.root()).unwrap();
        let mut index = opened.index().unwrap();
        index.add_path(Path::new(WORKFLOW_PATH)).unwrap();
        index.get_path(Path::new(WORKFLOW_PATH), 0).unwrap().id
    };
    assert_eq!(
        Some(staged(&fx)),
        fx.index_entry(WORKFLOW_PATH).map(|entry| entry.0),
        "the filters read the CRLF file as the committed blob"
    );
    let request = fx.request(queue_save("build", "Bob <b@x.io>"));
    let outcome = fx.service.write_definition(request).unwrap();
    let commit = outcome.commit_oid.unwrap();
    let committed = fx.blob_at(commit, WORKFLOW_PATH).unwrap();
    assert!(!committed.contains(&b'\r'), "the committed blob has LF");
    assert_eq!(
        committed,
        made(
            Some(WORKFLOW.as_bytes()),
            &queue_save("build", "Bob <b@x.io>")
        )
    );
    // The file was brought up to the commit through the filters.
    assert_eq!(
        Some(staged(&fx)),
        fx.index_entry(WORKFLOW_PATH).map(|entry| entry.0)
    );
    assert_eq!(
        fx.index_entry(WORKFLOW_PATH).unwrap().0,
        fx.repo.blob(&committed).unwrap()
    );
}

/// The first run's answer, from `expected_answer`, with the approval a
/// base that was absent gets when the store and the URL are there.
fn recorded(fx: &Fx, request: &DefinitionWriteRequest) -> DefinitionWriteOutcome {
    fx.expected_answer(request, None, ApprovalByWrite::Recorded)
}

#[test]
fn every_required_outcome_of_a_stopped_write() {
    let rows: Rows = vec![
        (
            "W1: interrupted before the intent starts again from step 1",
            Box::new(|| {
                let fx = Fx::new();
                let request = fx.request(add_agent("a"));
                fx.begin_row_only(&request);
                let before = fx.snapshot();
                assert_eq!(fx.commits_above(request.accepted_at).len(), 0);
                let outcome = fx.again().write_definition(request.clone()).unwrap();
                fx.assert_finished(&request, &outcome, &recorded(&fx, &request), "W1");
                assert_ne!(fx.snapshot().tip, before.tip);
            }),
        ),
        (
            "W2: intent journalled, no commit, HEAD still the tip: finished without the clean check",
            Box::new(|| {
                let fx = Fx::new();
                let request = fx.request(add_agent("a"));
                fx.stop_at(FailurePoint::AfterDefinitionIntent, &request);
                assert_eq!(fx.tip(), request.accepted_at, "nothing was committed");
                assert!(matches!(
                    fx.standing(&request),
                    AbandonableOperation::Pending(_)
                ));
                // Someone edits the path after the stop: step 3 is not asked
                // again, and the edit is kept (W6's rule).
                fx.put(AGENT_A, b"written by a person meanwhile\n");
                let outcome = fx.again().write_definition(request.clone()).unwrap();
                assert!(outcome.commit_oid.is_some());
                assert_eq!(fx.commits_above(request.accepted_at).len(), 1);
                assert_eq!(
                    fx.file(AGENT_A).unwrap(),
                    b"written by a person meanwhile\n"
                );
                assert_eq!(fx.standing(&request), AbandonableOperation::Completed);
                let mut answer = outcome;
                answer.commit_oid = None;
                assert_eq!(answer, recorded(&fx, &request));
            }),
        ),
        (
            "W3: intent journalled, HEAD moved off, nothing of the write: external_change, ended",
            Box::new(|| {
                let fx = Fx::new();
                let request = fx.request(add_agent("a"));
                fx.stop_at(FailurePoint::AfterDefinitionIntent, &request);
                let moved = fx.foreign_commit(&[("docs/other.md", b"other\n")], "other work");
                let before = fx.snapshot();
                let error = fx.again().write_definition(request.clone()).unwrap_err();
                assert_eq!(error.kind, RepositoryErrorKind::ExternalChange, "{error}");
                assert_eq!(fx.tip(), moved);
                assert_eq!(fx.blob_at(moved, AGENT_A), None);
                assert_eq!(fx.snapshot(), before, "nothing of the write is left");
                assert_eq!(fx.standing(&request), AbandonableOperation::Rejected);
                assert_eq!(fx.pending_operations(), 0);
            }),
        ),
        (
            "W3: another writer's identical commit is not the write's own",
            Box::new(|| {
                let fx = Fx::new();
                let request = fx.request(add_agent("a"));
                fx.stop_at(FailurePoint::AfterDefinitionIntent, &request);
                let bytes = made(None, &request.write);
                let foreign = fx.foreign_commit(&[(AGENT_A, &bytes)], "Add agent a");
                let error = fx.again().write_definition(request.clone()).unwrap_err();
                assert_eq!(error.kind, RepositoryErrorKind::ExternalChange, "{error}");
                assert_eq!(fx.tip(), foreign);
                assert_eq!(fx.standing(&request), AbandonableOperation::Rejected);
                assert_eq!(
                    fx.store_rows(),
                    Vec::new(),
                    "no approval for another's commit"
                );
            }),
        ),
        (
            "W4: the commit made, nothing journalled after it: the retry finds it and finishes",
            Box::new(|| {
                let fx = Fx::new();
                let request = fx.request(add_agent("a"));
                fx.stop_at(FailurePoint::AfterDefinitionCommit, &request);
                let commit = fx.tip();
                assert_ne!(commit, request.accepted_at);
                assert_eq!(fx.store_rows(), Vec::new(), "no approval yet");
                assert_eq!(fx.index_entry(AGENT_A), None, "the index lags the commit");
                let outcome = fx.again().write_definition(request.clone()).unwrap();
                assert_eq!(outcome.commit_oid, Some(commit));
                fx.assert_finished(&request, &outcome, &recorded(&fx, &request), "W4");
                assert_eq!(fx.store_rows().len(), 1);
            }),
        ),
        (
            "W4: the approval recorded, the committed step not: the transaction runs again",
            Box::new(|| {
                let fx = Fx::new();
                let request = fx.request(add_agent("a"));
                fx.stop_at(FailurePoint::AfterDefinitionApproval, &request);
                let commit = fx.tip();
                let stored = fx.store_rows();
                assert_eq!(stored.len(), 1, "the approval was recorded");
                // A later clock: a second write of the row would show in its
                // `approved_at`.
                let outcome = fx
                    .again_later(60)
                    .write_definition(request.clone())
                    .unwrap();
                assert_eq!(outcome.commit_oid, Some(commit));
                fx.assert_finished(&request, &outcome, &recorded(&fx, &request), "W4 approved");
                assert_eq!(fx.store_rows(), stored, "the second run wrote nothing");
            }),
        ),
        (
            "W4: HEAD moved on after the write's commit: the retry finds its own above the tip it was accepted at",
            Box::new(|| {
                let fx = Fx::new();
                let request = fx.request(add_agent("a"));
                fx.stop_at(FailurePoint::AfterDefinitionCommit, &request);
                let commit = fx.tip();
                let moved = fx.foreign_commit(&[("docs/other.md", b"other\n")], "other work");
                let outcome = fx.again().write_definition(request.clone()).unwrap();
                assert_eq!(outcome.commit_oid, Some(commit));
                assert_eq!(fx.tip(), moved, "the retry made no commit");
                let blob = fx.blob_at(commit, AGENT_A).unwrap();
                assert_eq!(fx.file(AGENT_A), Some(blob.clone()));
                assert_eq!(
                    fx.repo
                        .find_blob(fx.index_entry(AGENT_A).unwrap().0)
                        .unwrap()
                        .content(),
                    blob.as_slice()
                );
                assert_eq!(fx.standing(&request), AbandonableOperation::Completed);
                let mut answer = outcome;
                answer.commit_oid = None;
                assert_eq!(answer, recorded(&fx, &request));
            }),
        ),
        (
            "W5: committed journalled, the hand-off stopped: the retry gives the first run's answer",
            Box::new(|| {
                let fx = Fx::new();
                let request = fx.request(add_agent("a"));
                let first = fx
                    .failing(FailurePoint::AfterCheckpointBeforeIndexStep)
                    .write_definition(request.clone())
                    .unwrap();
                assert!(first.discovery_pending, "the hand-off was left pending");
                assert!(matches!(
                    fx.standing(&request),
                    AbandonableOperation::Pending(_)
                ));
                let retried = fx.again().write_definition(request.clone()).unwrap();
                assert!(!retried.discovery_pending);
                assert_eq!(retried.commit_oid, first.commit_oid);
                fx.assert_finished(&request, &retried, &recorded(&fx, &request), "W5");
                let mut again = first;
                again.discovery_pending = false;
                assert_eq!(retried, again, "the same answer, the hand-off done");
            }),
        ),
        (
            "W1: a retry whose primary moved is refused and holds nothing",
            Box::new(|| {
                let fx = Fx::new();
                let request = fx.request(add_agent("a"));
                fx.begin_row_only(&request);
                let moved = fx.foreign_commit(&[("docs/other.md", b"other\n")], "other work");
                let error = fx.again().write_definition(request.clone()).unwrap_err();
                assert_eq!(error.kind, RepositoryErrorKind::ExternalChange, "{error}");
                assert_eq!(fx.tip(), moved);
                assert_eq!(fx.standing(&request), AbandonableOperation::Rejected);
                assert_eq!(fx.pending_operations(), 0);
            }),
        ),
        (
            "W4: the owner approved the base after the write recorded its own: the retry leaves the owner's decision",
            Box::new(|| {
                let fx = Fx::new();
                let base = made(None, &add_agent("a"));
                fx.commit_by_hand(AGENT_A, &base);
                fx.approve(AGENT_A, &base, ApprovedBy::Approve);
                let request = fx.request(save_agent("a", &base, body("New.\n")));
                let new = made(Some(&base), &request.write);
                fx.stop_at(FailurePoint::AfterDefinitionApproval, &request);
                assert_eq!(fx.store_rows()[0].2, digest(&new).to_hex());
                // `factory approve` of the published base, later than the
                // operation began.
                fx.store()
                    .approve(
                        &fx.source(),
                        AGENT_A,
                        &base,
                        digest(&base),
                        PriorState::Approved(digest(&new)),
                        ApprovedBy::Approve,
                        OffsetDateTime::from_unix_timestamp(NOW + 10).unwrap(),
                    )
                    .unwrap();
                let outcome = fx.again().write_definition(request.clone()).unwrap();
                assert_eq!(outcome.approval, Some(ApprovalByWrite::Waiting));
                let rows = fx.store_rows();
                assert_eq!(rows.len(), 1);
                assert_eq!(rows[0].2, digest(&base).to_hex(), "the base stays approved");
                assert_eq!(rows[0].5, "approve");
                assert_eq!(fx.standing(&request), AbandonableOperation::Completed);
            }),
        ),
        (
            "W4: the owner approved the base in the second the operation began: the retry leaves it too",
            Box::new(|| {
                let fx = Fx::new();
                let base = made(None, &add_agent("a"));
                fx.commit_by_hand(AGENT_A, &base);
                fx.approve(AGENT_A, &base, ApprovedBy::Approve);
                let request = fx.request(save_agent("a", &base, body("New.\n")));
                let new = made(Some(&base), &request.write);
                fx.stop_at(FailurePoint::AfterDefinitionApproval, &request);
                assert_eq!(fx.store_rows()[0].2, digest(&new).to_hex());
                // `factory approve` of the published base, later than the
                // operation began.
                fx.store()
                    .approve(
                        &fx.source(),
                        AGENT_A,
                        &base,
                        digest(&base),
                        PriorState::Approved(digest(&new)),
                        ApprovedBy::Approve,
                        OffsetDateTime::from_unix_timestamp(NOW).unwrap(),
                    )
                    .unwrap();
                let outcome = fx.again().write_definition(request.clone()).unwrap();
                assert_eq!(outcome.approval, Some(ApprovalByWrite::Waiting));
                let rows = fx.store_rows();
                assert_eq!(rows.len(), 1);
                assert_eq!(rows[0].2, digest(&base).to_hex(), "the base stays approved");
                assert_eq!(rows[0].5, "approve");
                assert_eq!(fx.standing(&request), AbandonableOperation::Completed);
            }),
        ),
        (
            "an already_applied answer is given again as it was",
            Box::new(|| {
                let fx = Fx::new();
                fx.commit_by_hand(AGENT_A, &made(None, &add_agent("a")));
                let request = fx.request(add_agent("a"));
                let first = fx.service.write_definition(request.clone()).unwrap();
                assert_eq!(first.change, None);
                let again = fx.again().write_definition(request.clone()).unwrap();
                assert_eq!(again, first);
                assert_eq!(fx.pending_operations(), 0);
            }),
        ),
        (
            "a finished write whose commit is gone answers a definite error, naming no operation",
            Box::new(|| {
                let fx = Fx::new();
                let request = fx.request(add_agent("a"));
                fx.service.write_definition(request.clone()).unwrap();
                fx.repo
                    .reference("refs/heads/main", request.accepted_at, true, "reset")
                    .unwrap();
                let error = fx.again().write_definition(request.clone()).unwrap_err();
                assert_eq!(error.kind, RepositoryErrorKind::ExternalChange, "{error}");
                assert!(error.blocker().is_none());
                assert_eq!(fx.pending_operations(), 0);
            }),
        ),
        (
            "W4: a waiting answer is given again, the store unchanged",
            Box::new(|| {
                let fx = Fx::new();
                let base = made(None, &add_agent("a"));
                fx.commit_by_hand(AGENT_A, &base);
                let request = fx.request(save_agent("a", &base, body("New.\n")));
                fx.stop_at(FailurePoint::AfterDefinitionCommit, &request);
                let outcome = fx.again().write_definition(request.clone()).unwrap();
                assert_eq!(outcome.approval, Some(ApprovalByWrite::Waiting));
                assert_eq!(fx.store_rows(), Vec::new());
                assert_eq!(fx.standing(&request), AbandonableOperation::Completed);
            }),
        ),
        (
            "W4: the write's commit as a merge's second parent is not recognised",
            Box::new(|| {
                let fx = Fx::new();
                let request = fx.request(add_agent("a"));
                fx.stop_at(FailurePoint::AfterDefinitionCommit, &request);
                let own = fx.repo.find_commit(fx.tip()).unwrap();
                fx.repo
                    .reference("refs/heads/main", request.accepted_at, true, "reset")
                    .unwrap();
                let foreign = fx.foreign_commit(&[("docs/other.md", b"other\n")], "other work");
                let sig = Signature::now("Other", "other@example.invalid").unwrap();
                fx.repo
                    .commit(
                        Some("refs/heads/main"),
                        &sig,
                        &sig,
                        "merge",
                        &own.tree().unwrap(),
                        &[&fx.repo.find_commit(foreign).unwrap(), &own],
                    )
                    .unwrap();
                let error = fx.again().write_definition(request.clone()).unwrap_err();
                assert_eq!(error.kind, RepositoryErrorKind::RecoveryRequired, "{error}");
                assert_eq!(
                    error.blocker().map(|blocker| blocker.operation_id),
                    Some(request.operation_id)
                );
                assert!(matches!(
                    fx.standing(&request),
                    AbandonableOperation::Pending(_)
                ));
            }),
        ),
        (
            "W4: the write's commit rebased onto a foreign commit is not recognised",
            Box::new(|| {
                let fx = Fx::new();
                let request = fx.request(add_agent("a"));
                fx.stop_at(FailurePoint::AfterDefinitionCommit, &request);
                let message = fx.message(fx.tip());
                fx.repo
                    .reference("refs/heads/main", request.accepted_at, true, "reset")
                    .unwrap();
                fx.foreign_commit(&[("docs/other.md", b"other\n")], "other work");
                let bytes = made(None, &request.write);
                fx.foreign_commit(&[(AGENT_A, &bytes)], &message);
                let error = fx.again().write_definition(request.clone()).unwrap_err();
                assert_eq!(error.kind, RepositoryErrorKind::RecoveryRequired, "{error}");
                assert!(matches!(
                    fx.standing(&request),
                    AbandonableOperation::Pending(_)
                ));
            }),
        ),
        (
            "W5: stopped after the committed step, before the index and the file: the retry finishes",
            Box::new(|| {
                let fx = Fx::new();
                let request = fx.request(add_agent("a"));
                fx.stop_at(FailurePoint::AfterDefinitionCommitted, &request);
                let commit = fx.tip();
                assert_eq!(fx.index_entry(AGENT_A), None);
                assert_eq!(fx.file(AGENT_A), None);
                match fx.standing(&request) {
                    AbandonableOperation::Pending(remains) => assert_eq!(
                        remains.standing.step.as_deref(),
                        Some("definition_committed")
                    ),
                    other => panic!("the write is pending: {other:?}"),
                }
                let outcome = fx.again().write_definition(request.clone()).unwrap();
                assert_eq!(outcome.commit_oid, Some(commit));
                fx.assert_finished(&request, &outcome, &recorded(&fx, &request), "W5 committed");
            }),
        ),
        (
            "W6: HEAD switched to another branch after the check: the index and the file are left",
            Box::new(|| {
                let fx = Fx::new();
                let request = fx.request(add_agent("a"));
                let tip = fx.repo.find_commit(fx.tip()).unwrap();
                fx.repo.branch("other", &tip, false).unwrap();
                let root = fx.root().to_owned();
                fx.service.set_lifecycle_lease_hook_for_testing(
                    LifecycleLeasePhase::DefinitionWriteBeforeCommit,
                    move || {
                        Repository::open(&root)
                            .unwrap()
                            .set_head("refs/heads/other")
                            .unwrap();
                    },
                );
                let outcome = fx.service.write_definition(request.clone()).unwrap();
                assert_eq!(outcome.commit_oid, Some(fx.tip()));
                assert_eq!(fx.index_entry(AGENT_A), None);
                assert_eq!(fx.file(AGENT_A), None);
                assert_eq!(fx.pending_operations(), 0);
            }),
        ),
        (
            "W6: the path edited after the clean check: the commit stands, the edit shows against it",
            Box::new(|| {
                let fx = Fx::new();
                let request = fx.request(add_agent("a"));
                let root = fx.root().to_owned();
                fx.service.set_lifecycle_lease_hook_for_testing(
                    LifecycleLeasePhase::DefinitionWriteBeforeCommit,
                    move || {
                        let path = root.join(AGENT_A);
                        fs::create_dir_all(path.parent().unwrap()).unwrap();
                        fs::write(path, b"typed by a person\n").unwrap();
                    },
                );
                let outcome = fx.service.write_definition(request.clone()).unwrap();
                let commit = outcome.commit_oid.unwrap();
                assert_eq!(outcome.approval, Some(ApprovalByWrite::Recorded));
                assert_eq!(fx.pending_operations(), 0);
                assert_eq!(fx.file(AGENT_A).unwrap(), b"typed by a person\n");
                // The index entry held the base (none) and takes the commit's
                // blob, so the edit is a change against the new commit.
                let blob = fx.blob_at(commit, AGENT_A).unwrap();
                assert_eq!(
                    fx.repo
                        .find_blob(fx.index_entry(AGENT_A).unwrap().0)
                        .unwrap()
                        .content(),
                    blob.as_slice()
                );
                assert!(
                    fx.repo
                        .status_file(Path::new(AGENT_A))
                        .unwrap()
                        .contains(Status::WT_MODIFIED)
                );
            }),
        ),
        (
            "W6: the path staged after the clean check: the entry and the file are left as they are",
            Box::new(|| {
                let fx = Fx::new();
                let request = fx.request(add_agent("a"));
                let root = fx.root().to_owned();
                fx.service.set_lifecycle_lease_hook_for_testing(
                    LifecycleLeasePhase::DefinitionWriteBeforeCommit,
                    move || {
                        let repository = Repository::open(&root).unwrap();
                        let path = root.join(AGENT_A);
                        fs::create_dir_all(path.parent().unwrap()).unwrap();
                        fs::write(&path, b"staged by a person\n").unwrap();
                        let mut index = repository.index().unwrap();
                        index.add_path(Path::new(AGENT_A)).unwrap();
                        index.write().unwrap();
                    },
                );
                let outcome = fx.service.write_definition(request).unwrap();
                assert!(outcome.commit_oid.is_some());
                assert_eq!(outcome.approval, Some(ApprovalByWrite::Recorded));
                assert_eq!(fx.pending_operations(), 0);
                let entry = fx.index_entry(AGENT_A).unwrap();
                assert_eq!(
                    fx.repo.find_blob(entry.0).unwrap().content(),
                    b"staged by a person\n"
                );
                assert_eq!(fx.file(AGENT_A).unwrap(), b"staged by a person\n");
            }),
        ),
        (
            "W7: HEAD moved after the check: external_change, nothing written to the index or the tree",
            Box::new(|| {
                let fx = Fx::new();
                let request = fx.request(add_agent("a"));
                let moved = Arc::new(std::sync::Mutex::new(None));
                {
                    let moved = moved.clone();
                    let root = fx.root().to_owned();
                    fx.service.set_lifecycle_lease_hook_for_testing(
                        LifecycleLeasePhase::DefinitionWriteBeforeCommit,
                        move || {
                            let other = Fx::foreign_on(&root, &[("docs/other.md", b"other\n")]);
                            *moved.lock().unwrap() = Some(other);
                        },
                    );
                }
                let before = fx.snapshot();
                let error = fx.service.write_definition(request.clone()).unwrap_err();
                assert_eq!(error.kind, RepositoryErrorKind::ExternalChange, "{error}");
                let foreign = moved.lock().unwrap().unwrap();
                let mut after = fx.snapshot();
                assert_eq!(after.tip, foreign);
                after.tip = before.tip;
                assert_eq!(
                    after, before,
                    "the index, the tree and the store are as they were"
                );
                assert_eq!(fx.blob_at(foreign, AGENT_A), None);
                assert_eq!(fx.standing(&request), AbandonableOperation::Rejected);
                assert_eq!(fx.pending_operations(), 0);
            }),
        ),
        (
            "W9: abandoned after the intent: nothing is left",
            Box::new(|| {
                let fx = Fx::new();
                let request = fx.request(add_agent("a"));
                fx.stop_at(FailurePoint::AfterDefinitionIntent, &request);
                let before = fx.snapshot();
                let remains = abandon(&fx, &request);
                assert_eq!(remains.action, "write_definition");
                assert_eq!(remains.paths, Vec::<String>::new());
                assert!(remains.paths_complete);
                assert_eq!(fx.snapshot(), before);
                assert_eq!(fx.standing(&request), AbandonableOperation::Abandoned);
                // The hold is lifted.
                fx.service
                    .write_definition(fx.request(add_agent("b")))
                    .unwrap();
            }),
        ),
        (
            "W9: abandoned after the commit: the commit stands, the report names the path, the file waits",
            Box::new(|| {
                let fx = Fx::new();
                let request = fx.request(add_agent("a"));
                fx.stop_at(FailurePoint::AfterDefinitionCommit, &request);
                let commit = fx.tip();
                let remains = abandon(&fx, &request);
                assert_eq!(remains.worktree.as_deref(), Some("."));
                assert_eq!(remains.paths, vec![AGENT_A.to_owned()]);
                assert!(remains.committed);
                assert_eq!(fx.tip(), commit, "the commit stands");
                assert_eq!(
                    fx.store_rows(),
                    Vec::new(),
                    "an approval not recorded is not recorded"
                );
                let set = read_definition_set(&fx.repo, commit).unwrap().unwrap();
                let store = FactoryStore::open_existing(fx.factory.path()).unwrap();
                let waits = waiting(store.as_ref(), &fx.source(), &set.files).unwrap();
                let mut waiting_paths: Vec<_> =
                    waits.iter().map(|file| file.path.as_str()).collect();
                waiting_paths.sort_unstable();
                assert_eq!(
                    waiting_paths,
                    vec![AGENT_A, WORKFLOW_PATH],
                    "the file waits for `factory approve`"
                );
                assert_eq!(fx.standing(&request), AbandonableOperation::Abandoned);
            }),
        ),
        (
            "W9: abandoned after the approval: the approval stands with the commit",
            Box::new(|| {
                let fx = Fx::new();
                let request = fx.request(add_agent("a"));
                fx.stop_at(FailurePoint::AfterDefinitionApproval, &request);
                let remains = abandon(&fx, &request);
                assert_eq!(remains.paths, vec![AGENT_A.to_owned()]);
                assert_eq!(fx.store_rows().len(), 1);
            }),
        ),
        (
            "W10: another branch checked out when the same request re-enters",
            Box::new(|| {
                let fx = Fx::new();
                let request = fx.request(add_agent("a"));
                fx.stop_at(FailurePoint::AfterDefinitionCommit, &request);
                let commit = fx.tip();
                let other = fx.repo.find_commit(commit).unwrap();
                fx.repo.branch("other", &other, false).unwrap();
                fx.repo.set_head("refs/heads/other").unwrap();
                let error = fx.again().write_definition(request.clone()).unwrap_err();
                assert_eq!(code_of(&error), ResultCode::WrongBranch, "{error}");
                assert_eq!(fx.tip(), commit);
                assert_eq!(
                    fx.repo.refname_to_id("refs/heads/other").unwrap(),
                    commit,
                    "nothing was committed onto the other branch"
                );
                assert!(matches!(
                    fx.standing(&request),
                    AbandonableOperation::Pending(_)
                ));
                // Back on the primary, the same request finishes.
                fx.repo.set_head("refs/heads/main").unwrap();
                let outcome = fx.again().write_definition(request.clone()).unwrap();
                assert_eq!(outcome.commit_oid, Some(commit));
            }),
        ),
        (
            "W10: HEAD detached when the same request re-enters",
            Box::new(|| {
                let fx = Fx::new();
                let request = fx.request(add_agent("a"));
                fx.stop_at(FailurePoint::AfterDefinitionIntent, &request);
                fx.repo.set_head_detached(fx.tip()).unwrap();
                let error = fx.again().write_definition(request.clone()).unwrap_err();
                assert_eq!(code_of(&error), ResultCode::WrongBranch, "{error}");
                assert_eq!(fx.tip(), request.accepted_at, "nothing was committed");
            }),
        ),
    ];
    run_rows(rows);
}

impl Fx {
    /// A foreign commit made from a path alone, as the hook of a test that
    /// holds no fixture makes one.
    fn foreign_on(root: &Path, edits: &[(&str, &[u8])]) -> Oid {
        let repo = Repository::open(root).unwrap();
        let parent = repo.head().unwrap().peel_to_commit().unwrap();
        let mut update = TreeUpdateBuilder::new();
        for (path, bytes) in edits {
            update.upsert(path, repo.blob(bytes).unwrap(), git2::FileMode::Blob);
        }
        let tree = update
            .create_updated(&repo, &parent.tree().unwrap())
            .unwrap();
        let tree = repo.find_tree(tree).unwrap();
        let sig = Signature::now("Other", "other@example.invalid").unwrap();
        repo.commit(
            Some("refs/heads/main"),
            &sig,
            &sig,
            "other work",
            &tree,
            &[&parent],
        )
        .unwrap()
    }
}

fn abandon(fx: &Fx, request: &DefinitionWriteRequest) -> OperationRemains {
    match fx
        .service
        .abandon_operation(AbandonOperationRequest {
            root: fx.root().to_owned(),
            operation_id: request.operation_id,
            expected: None,
        })
        .unwrap()
    {
        AbandonOperationOutcome::Abandoned(remains) => remains,
        other => panic!("the operation was to be abandoned: {other:?}"),
    }
}

#[test]
fn a_stopped_write_holds_the_other_writes() {
    let fx = Fx::new();
    let request = fx.request(add_agent("a"));
    fx.stop_at(FailurePoint::AfterDefinitionIntent, &request);
    let error = fx
        .service
        .write_definition(fx.request(add_agent("b")))
        .unwrap_err();
    assert_eq!(error.kind, RepositoryErrorKind::RecoveryRequired, "{error}");
    assert_eq!(
        error.blocker().map(|blocker| blocker.operation_id),
        Some(request.operation_id),
        "the answer names the stopped write"
    );
}

#[test]
fn a_write_over_a_waiting_file_approves_nothing() {
    /// What a row's store holds before the write, and what it ends with.
    enum Store {
        /// Nothing.
        Empty,
        /// The base approved by `ApprovedBy`.
        BaseApproved(ApprovedBy),
        /// Another version approved.
        OtherApproved(ApprovedBy),
        /// The version the write makes, approved by the owner.
        NewApproved,
        /// A directory where `store.sqlite3` should be.
        NotAFile,
        /// The workflow approved, then its removal approved.
        WorkflowRemoved,
        /// A factory directory the service is configured with that is not
        /// on disk.
        DirectoryAbsent,
    }
    struct Row {
        label: &'static str,
        url: bool,
        factory: bool,
        /// The base is committed first (`agent save`), or absent (`add`).
        base: bool,
        /// A `queue save` over the workflow, which is committed.
        queue: bool,
        store: Store,
        approval: ApprovalByWrite,
        /// The store holds the new digest, approved by write, afterwards.
        records: bool,
    }
    let table = vec![
        Row {
            label: "a base absent is recorded",
            url: true,
            factory: true,
            base: false,
            queue: false,
            store: Store::Empty,
            approval: ApprovalByWrite::Recorded,
            records: true,
        },
        Row {
            label: "a base approved by its digest is recorded",
            url: true,
            factory: true,
            base: true,
            queue: false,
            store: Store::BaseApproved(ApprovedBy::Approve),
            approval: ApprovalByWrite::Recorded,
            records: true,
        },
        Row {
            label: "a base with no approval waits and the store is unchanged",
            url: true,
            factory: true,
            base: true,
            queue: false,
            store: Store::Empty,
            approval: ApprovalByWrite::Waiting,
            records: false,
        },
        Row {
            label: "a base with another approved digest waits",
            url: true,
            factory: true,
            base: true,
            queue: false,
            store: Store::OtherApproved(ApprovedBy::Write),
            approval: ApprovalByWrite::Waiting,
            records: false,
        },
        Row {
            label: "a factory approve row of another digest is not overwritten",
            url: true,
            factory: true,
            base: true,
            queue: false,
            store: Store::OtherApproved(ApprovedBy::Approve),
            approval: ApprovalByWrite::Waiting,
            records: false,
        },
        Row {
            label: "the store already holds the new digest: recorded, nothing written",
            url: true,
            factory: true,
            base: true,
            queue: false,
            store: Store::NewApproved,
            approval: ApprovalByWrite::Recorded,
            records: false,
        },
        Row {
            label: "no factory directory is not applicable",
            url: true,
            factory: false,
            base: false,
            queue: false,
            store: Store::Empty,
            approval: ApprovalByWrite::NotApplicable,
            records: false,
        },
        Row {
            label: "no URL is not applicable",
            url: false,
            factory: true,
            base: false,
            queue: false,
            store: Store::Empty,
            approval: ApprovalByWrite::NotApplicable,
            records: false,
        },
        Row {
            label: "a directory where the store should be is unrecorded, the commit standing",
            url: true,
            factory: true,
            base: false,
            queue: false,
            store: Store::NotAFile,
            approval: ApprovalByWrite::Unrecorded,
            records: false,
        },
        Row {
            label: "a configured factory directory that is not on disk is not applicable",
            url: true,
            factory: true,
            base: false,
            queue: false,
            store: Store::DirectoryAbsent,
            approval: ApprovalByWrite::NotApplicable,
            records: false,
        },
        Row {
            label: "a workflow whose removal was approved waits",
            url: true,
            factory: true,
            base: true,
            queue: true,
            store: Store::WorkflowRemoved,
            approval: ApprovalByWrite::Waiting,
            records: false,
        },
    ];
    run_rows(
        table
            .into_iter()
            .map(|row| {
                let label = row.label;
                let run: Box<dyn FnOnce()> = Box::new(move || {
                    let fx = Fx::with(row.url, row.factory, Some(WORKFLOW));
                    let path = if row.queue { WORKFLOW_PATH } else { AGENT_A };
                    let base: Option<Vec<u8>> = row.base.then(|| {
                        if row.queue {
                            WORKFLOW.as_bytes().to_vec()
                        } else {
                            let base = made(None, &add_agent("a"));
                            fx.commit_by_hand(AGENT_A, &base);
                            base
                        }
                    });
                    let write = match (&base, row.queue) {
                        (_, true) => queue_save("build", "Bob <b@x.io>"),
                        (Some(base), false) => save_agent("a", base, body("New body.\n")),
                        (None, false) => add_agent("a"),
                    };
                    let new = made(base.as_deref(), &write);
                    match row.store {
                        Store::Empty => {}
                        Store::BaseApproved(by) => {
                            fx.approve(path, base.as_deref().unwrap(), by);
                        }
                        Store::OtherApproved(by) => fx.approve(path, b"another version\n", by),
                        Store::NewApproved => fx.approve(path, &new, ApprovedBy::Approve),
                        Store::NotAFile => {
                            fs::create_dir(fx.factory.path().join("store.sqlite3")).unwrap();
                        }
                        Store::DirectoryAbsent => {
                            fs::remove_dir_all(fx.factory.path()).unwrap();
                        }
                        Store::WorkflowRemoved => {
                            let base = base.as_deref().unwrap();
                            fx.approve(path, base, ApprovedBy::Approve);
                            let source = fx.source();
                            fx.store()
                                .approve_all(&[ApprovalEntry::removal(
                                    &source,
                                    path,
                                    &digest(base),
                                    ApprovedBy::Approve,
                                    at(),
                                )])
                                .unwrap();
                        }
                    }
                    let stored = fx.store_rows();
                    let request = fx.request(write);
                    let outcome = fx.service.write_definition(request.clone()).unwrap();
                    assert_eq!(outcome.approval, Some(row.approval), "{}", row.label);
                    assert_eq!(
                        outcome.source,
                        row.url.then(|| fx.source()),
                        "{}",
                        row.label
                    );
                    assert!(outcome.commit_oid.is_some(), "{}", row.label);
                    assert_eq!(outcome.digest, digest(&new), "{}", row.label);
                    let rows = fx.store_rows();
                    if row.records {
                        assert_eq!(rows.len(), 1, "{}", row.label);
                        let (source, path, held, content, time, by, removed) = &rows[0];
                        assert_eq!(source, SOURCE);
                        assert_eq!(path, AGENT_A);
                        assert_eq!(held, &digest(&new).to_hex());
                        assert_eq!(content, &new);
                        assert_eq!(
                            time,
                            &at()
                                .format(&time::format_description::well_known::Rfc3339)
                                .unwrap(),
                            "{}",
                            row.label
                        );
                        assert_eq!(by, "write");
                        assert!(!removed);
                    } else {
                        assert_eq!(rows, stored, "{}: the store is as it was", row.label);
                    }
                });
                (label, run)
            })
            .collect(),
    );
}

#[test]
fn the_index_is_current_after_a_write() {
    let fx = Fx::new();
    let repository = fx.service.resolve_repository(fx.root()).unwrap();
    let state = |fx: &Fx| fx.service.index_status(&repository).unwrap();
    assert_eq!(
        state(&fx).state,
        crate::repository::IndexStatusState::Current,
        "the index reads current before the write"
    );
    fx.service
        .write_definition(fx.request(add_agent("a")))
        .unwrap();
    let status = state(&fx);
    assert_eq!(status.state, crate::repository::IndexStatusState::Current);
    assert!(status.pending_operations.is_empty());
}
