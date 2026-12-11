//! The dispatcher's loop (K-10 to K-13, design Part G): a tick that polls,
//! records and chooses through the real service; the interval, the stop
//! request and the lock; the key check at the first tick; what each failure
//! stops or tells; events that change only when state does; a dry run; and a
//! poll that a killed dispatcher left pending (decision 16).
//!
//! Every table runs all its rows and fails at the end naming each row that did
//! not hold, so that a run against a stub shows each one red (R-16). Time is
//! injected: the clock is the test's, and the sleeper moves it. Repositories
//! are clones of local bare repositories whose remote is written as an SSH URL
//! that nothing contacts: a scripted [`Polls`] stands in for the network, and
//! the one test of [`ServicePolls`] installs the fetch through the poll's
//! `synthetic_fetch` seam (R-7).
//!
//! The machine's lock is Unix-only, so the whole module is.

#![cfg(unix)]

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use git2::{Oid, Repository, RepositoryInitOptions, Signature, Time, build::RepoBuilder};
use serde_json::{Value, json};
use time::OffsetDateTime;

use super::FactoryRecords;
use super::history_fixture::{comment_path, comment_text, item_id};
use super::run_tests::{
    HostKind, Opts as RunOpts, RunWorld, SkewClock, WireHandle, drive as drive_run,
};
use super::table_tests::{Checks, Rows};
use super::{
    AGENTS_DIRECTORY, ApprovedBy, DefinitionDigest, Dispatcher, DispatcherOptions, Event,
    EventKind, FactoryConfig, FactoryLock, FactoryStore, GateHandle, IdleReason, NoticeOutcome,
    NoticeResult, ObserveError, PauseReason, Polls, PriorState, PromptGate, RecordsSnapshot,
    RepositoryUrl, RunEnded, RunOutcome, ServicePolls, SkipReason, StopReason, WORKFLOW_PATH,
    parse_factory_config, prepare_directory, record_fetch,
};
use crate::canonical::ItemId;
use crate::repository::keys::{
    PassphraseResponse, SessionCredentialProvider, SessionCredentials, UnlockRequest,
};
use crate::repository::{
    Clock, CommitIdentity, EnableRepositoryOutcome, EnableRepositoryRequest, OperationId,
    RefreshRepositoryRequest, RepositoryService, RequestId,
};
use crate::results::{FailureClass, ResultCode};

const OPERATOR: &str = "Olive Operator <olive@example.com>";
const T0: i64 = 1_800_000_000;
const SIGNED_AT: i64 = 1_700_000_000;
const WORKFLOW: &str =
    "statuses = [\"open\", \"review_ready\", \"merge_approved\"]\napproval = \"merge_approved\"\n";
pub(super) const AGENT: &str =
    "---\nharness: claude\ntake:\n  - queue: [build]\n---\nWork on {ticket}.\n";
const CONFIGURATION: &str =
    "format_version = 1\nprimary_branch = \"main\"\npublication_remote = \"origin\"\n";

// -- time -------------------------------------------------------------------

/// The dispatcher's clock and the sleeper's: the test sets it, the sleeper
/// moves it.
pub(super) struct TestClock(Mutex<OffsetDateTime>);

impl TestClock {
    fn new() -> Arc<Self> {
        Arc::new(Self(Mutex::new(
            OffsetDateTime::from_unix_timestamp(T0).unwrap(),
        )))
    }

    /// Seconds after the first tick's time.
    pub(super) fn set(&self, seconds: i64) {
        *self.0.lock().unwrap() = OffsetDateTime::from_unix_timestamp(T0 + seconds).unwrap();
    }

    fn advance(&self, by: Duration) {
        *self.0.lock().unwrap() += by;
    }

    pub(super) fn at(seconds: i64) -> OffsetDateTime {
        OffsetDateTime::from_unix_timestamp(T0 + seconds).unwrap()
    }
}

impl Clock for TestClock {
    fn now(&self) -> OffsetDateTime {
        *self.0.lock().unwrap()
    }
}

fn t0_nanos() -> i128 {
    i128::from(T0) * 1_000_000_000
}

/// The sleeper: nothing waits, each call is recorded and moves the clock, and
/// a hook may act at the n-th call (counted from 1). More than 2,000 calls
/// is a loop that does not end.
struct Sleeper {
    clock: Arc<TestClock>,
    calls: Rc<RefCell<Vec<Duration>>>,
    hook: Option<Box<dyn FnMut(usize)>>,
}

impl Sleeper {
    fn new(world: &World) -> Self {
        Self {
            clock: world.clock.clone(),
            calls: Rc::new(RefCell::new(Vec::new())),
            hook: None,
        }
    }

    fn calls(&self) -> Rc<RefCell<Vec<Duration>>> {
        self.calls.clone()
    }

    fn hook(mut self, hook: impl FnMut(usize) + 'static) -> Self {
        self.hook = Some(Box::new(hook));
        self
    }

    fn into_fn(mut self) -> impl FnMut(Duration) {
        move |duration| {
            let count = {
                let mut calls = self.calls.borrow_mut();
                calls.push(duration);
                calls.len()
            };
            assert!(count <= 2_000, "the dispatcher never stopped");
            self.clock.advance(duration);
            if let Some(hook) = self.hook.as_mut() {
                hook(count);
            }
        }
    }
}

// -- the scripted polls -----------------------------------------------------

struct ScriptState {
    data: PathBuf,
    queued: HashMap<String, VecDeque<ResultCode>>,
    fallback: HashMap<String, ResultCode>,
    /// Each poll made: the repository's folder name and the request.
    log: Vec<(String, RequestId)>,
    gate: Option<GateHandle>,
    /// Whether the gate was open at each poll.
    gate_open: Vec<bool>,
    /// The pending rows the store showed at each poll, as source and request.
    pending: Vec<Vec<(String, RequestId)>>,
    effects: HashMap<String, Box<dyn FnMut()>>,
}

/// A `Polls` that answers what the test queued (or `ok`), logs every poll and
/// looks at the store while it is polled. Clones share the script.
#[derive(Clone)]
struct Script(Rc<RefCell<ScriptState>>);

impl Script {
    fn new(world: &World) -> Self {
        Self(Rc::new(RefCell::new(ScriptState {
            data: world.directory.clone(),
            queued: HashMap::new(),
            fallback: HashMap::new(),
            log: Vec::new(),
            gate: None,
            gate_open: Vec::new(),
            pending: Vec::new(),
            effects: HashMap::new(),
        })))
    }

    /// The next polls of `name` answer these, then the fallback.
    fn queue(&self, name: &str, codes: &[ResultCode]) {
        self.0
            .borrow_mut()
            .queued
            .entry(name.to_owned())
            .or_default()
            .extend(codes.iter().copied());
    }

    /// Every poll of `name` answers `code` once the queue is empty.
    fn set(&self, name: &str, code: ResultCode) {
        self.0.borrow_mut().fallback.insert(name.to_owned(), code);
    }

    fn watch_gate(&self, gate: GateHandle) {
        self.0.borrow_mut().gate = Some(gate);
    }

    /// Runs `effect` at each poll of `name`, before it answers.
    fn on_poll(&self, name: &str, effect: impl FnMut() + 'static) {
        self.0
            .borrow_mut()
            .effects
            .insert(name.to_owned(), Box::new(effect));
    }

    /// The folders polled, in order.
    fn polled(&self) -> Vec<String> {
        self.0
            .borrow()
            .log
            .iter()
            .map(|(name, _)| name.clone())
            .collect()
    }

    fn requests(&self) -> Vec<RequestId> {
        self.0.borrow().log.iter().map(|(_, id)| *id).collect()
    }
}

impl Polls for Script {
    fn poll(&mut self, root: &Path, request: &RequestId) -> ResultCode {
        let name = root.file_name().unwrap().to_string_lossy().into_owned();
        let data = self.0.borrow().data.clone();
        let pending = FactoryStore::open_existing(&data)
            .ok()
            .flatten()
            .and_then(|store| store.pending_polls().ok())
            .unwrap_or_default()
            .into_iter()
            .map(|(source, id, _)| (source.as_str().to_owned(), id))
            .collect();
        // An effect may touch the world; it runs with the script unborrowed.
        let mut effect = self.0.borrow_mut().effects.remove(&name);
        if let Some(effect) = effect.as_mut() {
            effect();
        }
        let mut state = self.0.borrow_mut();
        if let Some(effect) = effect {
            state.effects.insert(name.clone(), effect);
        }
        let open = state.gate.as_ref().map(GateHandle::is_open);
        if let Some(open) = open {
            state.gate_open.push(open);
        }
        state.pending.push(pending);
        state.log.push((name.clone(), *request));
        if let Some(code) = state.queued.get_mut(&name).and_then(VecDeque::pop_front) {
            return code;
        }
        state.fallback.get(&name).copied().unwrap_or(ResultCode::Ok)
    }
}

/// A `Polls` that logs the request of each poll and hands it on.
struct Logging<P> {
    inner: P,
    seen: Rc<RefCell<Vec<RequestId>>>,
}

impl<P: Polls> Polls for Logging<P> {
    fn poll(&mut self, root: &Path, request: &RequestId) -> ResultCode {
        self.seen.borrow_mut().push(*request);
        self.inner.poll(root, request)
    }
}

/// An effect for a poll: a new commit on `clone`'s published primary, as a
/// fetch brings one.
fn install_commit(clone: PathBuf) -> impl FnMut() + 'static {
    move || {
        let repository = Repository::open(&clone).unwrap();
        let tip = repository
            .refname_to_id("refs/remotes/origin/main")
            .unwrap();
        commit_files(
            &repository,
            Some(tip),
            Some("refs/remotes/origin/main"),
            &[("late.txt", b"late\n")],
        );
    }
}

/// A passphrase provider nobody answers.
struct Nobody;

impl SessionCredentialProvider for Nobody {
    fn request_passphrase(&mut self, _: &UnlockRequest) -> PassphraseResponse {
        PassphraseResponse::Unavailable
    }
}

/// A closable gate over nobody, for the dispatcher's options.
fn gate() -> GateHandle {
    PromptGate::new(Nobody).handle()
}

// -- git --------------------------------------------------------------------

fn signature() -> Signature<'static> {
    Signature::new(
        "Fixture",
        "fixture@example.invalid",
        &Time::new(SIGNED_AT, 0),
    )
    .unwrap()
}

/// A commit on `parent` (none for a root) with `edits` (path and bytes)
/// applied to its tree; moves `reference` to it when given.
fn commit_files(
    repository: &Repository,
    parent: Option<Oid>,
    reference: Option<&str>,
    edits: &[(&str, &[u8])],
) -> Oid {
    let mut index = git2::Index::new().unwrap();
    let parent_commit = parent.map(|oid| repository.find_commit(oid).unwrap());
    if let Some(parent) = &parent_commit {
        index.read_tree(&parent.tree().unwrap()).unwrap();
    }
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
    let signature = signature();
    let parents: Vec<&git2::Commit<'_>> = parent_commit.iter().collect();
    repository
        .commit(
            reference, &signature, &signature, "fixture", &tree, &parents,
        )
        .unwrap()
}

pub(super) fn agent_path(name: &str) -> String {
    format!("{AGENTS_DIRECTORY}/{name}.md")
}

fn ticket_path(id: &str) -> String {
    format!(".manyhands/tickets/{id}/ticket.md")
}

fn ticket_text(id: &str) -> String {
    format!(
        "---\nmanyhands_managed: true\nmanyhands_kind: ticket\nid: {id}\ntitle: Build it\n\
         type: task\nstatus: open\nqueue: build\n---\nBody.\n"
    )
}

/// The ticket ID of the repository at `index` of a world.
fn ticket_id(index: usize) -> String {
    format!("01ARZ3NDEKTSV4RRFFQ69G5FD{index}")
}

fn url_text(name: &str) -> String {
    format!("ssh://git@example.invalid/{name}.git")
}

fn source(name: &str) -> RepositoryUrl {
    RepositoryUrl::parse(&url_text(name)).unwrap()
}

// -- the world --------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    /// Cloned, registered, CI confirmed, recorded and set up.
    Ready,
    /// Listed in `factory.toml` and nothing more.
    Missing,
    /// Cloned, registered and CI confirmed, but setup did not finish: no
    /// baseline, no `set_up`.
    NotSetUp,
}

/// A factory in a temporary directory: its `factory.toml`, its repositories as
/// `Kind` says, a store and a data directory with a service over it.
pub(super) struct World {
    pub(super) root: tempfile::TempDir,
    pub(super) directory: PathBuf,
    pub(super) service: RepositoryService,
    pub(super) store: FactoryStore,
    pub(super) config: FactoryConfig,
    pub(super) clock: Arc<TestClock>,
    pub(super) repositories: Vec<(String, Kind)>,
    config_text: String,
    /// The text of an agent's file when it is not `AGENT`.
    agent_texts: HashMap<String, String>,
}

impl World {
    /// Every named repository ready, and the agent `implementer` with the
    /// worker `Ada`.
    pub(super) fn ready(names: &[&str]) -> World {
        let repositories: Vec<(&str, Kind)> =
            names.iter().map(|name| (*name, Kind::Ready)).collect();
        World::build(&repositories, &[("implementer", &["Ada"])], None)
    }

    pub(super) fn build(
        repositories: &[(&str, Kind)],
        agents: &[(&str, &[&str])],
        notify: Option<&str>,
    ) -> World {
        World::build_with(repositories, agents, notify, &[])
    }

    /// As `build`, with the file text of some agents given.
    pub(super) fn build_with(
        repositories: &[(&str, Kind)],
        agents: &[(&str, &[&str])],
        notify: Option<&str>,
        agent_texts: &[(&str, &str)],
    ) -> World {
        let root = tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap();
        let directory = root.path().join("factory");
        prepare_directory(&directory).unwrap();
        let mut text = format!("operator = \"{OPERATOR}\"\n");
        if let Some(command) = notify {
            text.push_str(&format!("notify = [{command:?}]\n"));
        }
        for (name, _) in repositories {
            text.push_str(&format!(
                "\n[[repository]]\nname = \"{name}\"\nurl = \"{}\"\n",
                url_text(name)
            ));
        }
        for (agent, workers) in agents {
            let workers: Vec<String> = workers.iter().map(|worker| format!("{worker:?}")).collect();
            text.push_str(&format!(
                "\n[agents.{agent}]\nworkers = [{}]\n",
                workers.join(", ")
            ));
        }
        fs::write(directory.join("factory.toml"), &text).unwrap();
        let config = parse_factory_config(&text).expect("a valid factory.toml");
        let data = directory.join("data");
        let clock = TestClock::new();
        let world = World {
            service: RepositoryService::open_at(&data)
                .unwrap()
                .with_factory_directory(Some(directory.clone())),
            store: FactoryStore::open_or_create(&directory).unwrap(),
            root,
            directory,
            config,
            clock,
            repositories: repositories
                .iter()
                .map(|(name, kind)| ((*name).to_owned(), *kind))
                .collect(),
            config_text: text,
            agent_texts: agent_texts
                .iter()
                .map(|(agent, text)| ((*agent).to_owned(), (*text).to_owned()))
                .collect(),
        };
        for (index, (name, kind)) in repositories.iter().enumerate() {
            if *kind != Kind::Missing {
                let agent_names: Vec<&str> = agents.iter().map(|(agent, _)| *agent).collect();
                world.make_ready(name, index, &agent_names, *kind == Kind::Ready);
            }
        }
        world
    }

    pub(super) fn data(&self) -> PathBuf {
        self.directory.join("data")
    }

    pub(super) fn lock_path(&self) -> PathBuf {
        self.root.path().join("lock")
    }

    pub(super) fn clone_path(&self, name: &str) -> PathBuf {
        self.directory.join("clones").join(name)
    }

    pub(super) fn url(&self, name: &str) -> RepositoryUrl {
        source(name)
    }

    pub(super) fn git(&self, name: &str) -> Repository {
        Repository::open(self.clone_path(name)).unwrap()
    }

    pub(super) fn first_ticket(&self, name: &str) -> String {
        let index = self
            .repositories
            .iter()
            .position(|(other, _)| other == name)
            .unwrap();
        ticket_id(index)
    }

    fn agent_text(&self, agent: &str) -> &str {
        self.agent_texts.get(agent).map_or(AGENT, String::as_str)
    }

    /// The same `factory.toml` with no `notify`.
    fn config_without_notify(&self) -> FactoryConfig {
        let text: String = self
            .config_text
            .lines()
            .filter(|line| !line.starts_with("notify"))
            .map(|line| format!("{line}\n"))
            .collect();
        parse_factory_config(&text).unwrap()
    }

    /// A bare upstream whose `main` holds the configuration, a workflow
    /// serving `name`, every agent in `agents` and one ready ticket.
    fn upstream(&self, name: &str, index: usize, agents: &[&str]) -> PathBuf {
        let path = self.root.path().join(format!("upstream-{name}.git"));
        let mut options = RepositoryInitOptions::new();
        options.bare(true).initial_head("main");
        let repository = Repository::init_opts(&path, &options).unwrap();
        let workflow = format!("{WORKFLOW}serves = [{:?}]\n", url_text(name));
        let ticket = ticket_text(&ticket_id(index));
        let mut edits: Vec<(String, Vec<u8>)> = vec![
            (".manyhands/config.toml".to_owned(), CONFIGURATION.into()),
            (WORKFLOW_PATH.to_owned(), workflow.into_bytes()),
            (ticket_path(&ticket_id(index)), ticket.into_bytes()),
        ];
        for agent in agents {
            edits.push((
                agent_path(agent),
                self.agent_text(agent).as_bytes().to_vec(),
            ));
        }
        let edits: Vec<(&str, &[u8])> = edits
            .iter()
            .map(|(path, bytes)| (path.as_str(), bytes.as_slice()))
            .collect();
        commit_files(&repository, None, Some("refs/heads/main"), &edits);
        path
    }

    /// The operator's clone of `name`, registered and set up.
    fn make_ready(&self, name: &str, index: usize, agents: &[&str], set_up: bool) {
        let upstream = self.upstream(name, index, agents);
        let clone = self.clone_path(name);
        let repository = RepoBuilder::new()
            .clone(upstream.to_str().unwrap(), &clone)
            .unwrap();
        repository
            .remote_set_url("origin", &url_text(name))
            .unwrap();
        self.register(&clone);
        let source = self.url(name);
        let now = self.clock.now();
        self.store
            .register_repository(&source, name, &clone.to_string_lossy(), now)
            .unwrap();
        self.store.confirm_ci(&source, OPERATOR, now).unwrap();
        let mut files: Vec<(String, Vec<u8>)> = vec![(
            WORKFLOW_PATH.to_owned(),
            format!("{WORKFLOW}serves = [{:?}]\n", url_text(name)).into_bytes(),
        )];
        for agent in agents {
            files.push((
                agent_path(agent),
                self.agent_text(agent).as_bytes().to_vec(),
            ));
        }
        for (path, bytes) in &files {
            self.store
                .approve(
                    &source,
                    path,
                    bytes,
                    DefinitionDigest::of(bytes),
                    PriorState::Absent,
                    ApprovedBy::Approve,
                    now,
                )
                .unwrap();
        }
        if set_up {
            record_fetch(&self.store, &repository, &source, "origin", "main").unwrap();
            let baseline = self.store.current_sequence().unwrap();
            self.store.set_up(&source, baseline, now).unwrap();
        }
        self.check_fixture(name, index);
    }

    /// Registers the clone at `clone` in the data directory and indexes it.
    pub(super) fn register(&self, clone: &Path) {
        let enabled = self
            .service
            .enable(EnableRepositoryRequest {
                root: clone.to_owned(),
                primary_branch: "main".to_owned(),
                identity: Some(CommitIdentity {
                    name: "Manyhands Factory".to_owned(),
                    email: "noreply@manyhands.invalid".to_owned(),
                }),
                operation_id: OperationId::new(),
            })
            .unwrap();
        assert!(
            matches!(
                enabled,
                EnableRepositoryOutcome::Enabled { .. }
                    | EnableRepositoryOutcome::AlreadyEnabled
                    | EnableRepositoryOutcome::IndexPending(_)
            ),
            "the clone registers: {enabled:?}"
        );
        self.service
            .refresh_repository(RefreshRepositoryRequest {
                root: clone.to_owned(),
                operation_id: OperationId::new(),
            })
            .unwrap();
    }

    /// The fixture is what the tables assume, so that a row is red for the
    /// dispatcher and not for a fixture that does not work: the registration
    /// is read, the published definitions are valid, and the agent's `take`
    /// lists the ticket.
    fn check_fixture(&self, name: &str, index: usize) {
        let root = self.clone_path(name);
        let resolved = self.service.resolve_repository(&root).unwrap();
        let sets = self
            .service
            .definition_sets(crate::repository::DefinitionTip::Published)
            .unwrap();
        let set = sets
            .iter()
            .find(|set| set.root == root)
            .unwrap_or_else(|| panic!("{name} is registered"));
        assert!(set.tip_exists, "{name} has a published tip");
        let set = set.set.as_ref().unwrap().as_ref().expect("a set");
        assert!(set.is_valid(), "{name}'s published definitions are valid");
        let take = set
            .agents
            .first()
            .and_then(|entry| entry.parsed.as_ref().ok())
            .map(|agent| agent.take[0].filter.clone())
            .expect("an agent");
        let listed = self
            .service
            .list_tickets_ordered(&resolved, &take, crate::repository::TicketOrder::Priority)
            .unwrap();
        let ids: Vec<Option<String>> = listed.items.iter().map(|item| item.id.clone()).collect();
        assert_eq!(ids, [Some(ticket_id(index))], "{name}'s ready ticket");
    }

    /// A commit on `name`'s published primary with `edits`; the tracking ref
    /// moves to it, as a poll's fetch would.
    pub(super) fn publish(&self, name: &str, edits: &[(&str, &[u8])]) -> Oid {
        let repository = self.git(name);
        let tip = repository
            .refname_to_id("refs/remotes/origin/main")
            .unwrap();
        commit_files(
            &repository,
            Some(tip),
            Some("refs/remotes/origin/main"),
            edits,
        )
    }

    /// Approves `bytes` as `path` of `name`, replacing what is approved.
    pub(super) fn approve(&self, name: &str, path: &str, bytes: &[u8]) {
        let source = self.url(name);
        let prior = match self.store.approved(&source, path).unwrap() {
            Some(held) => PriorState::Approved(held.digest),
            None => PriorState::Absent,
        };
        self.store
            .approve(
                &source,
                path,
                bytes,
                DefinitionDigest::of(bytes),
                prior,
                ApprovedBy::Approve,
                self.clock.now(),
            )
            .unwrap();
    }

    /// The notices written to `logs/notices.log`, one object each.
    pub(super) fn notices(&self) -> Vec<Value> {
        fs::read_to_string(self.directory.join("logs/notices.log"))
            .unwrap_or_default()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    pub(super) fn told(&self) -> Vec<(String, String)> {
        self.store.told_all().unwrap()
    }

    pub(super) fn polls_of(&self, name: &str) -> Option<(OffsetDateTime, String)> {
        let source = self.url(name);
        self.store
            .polls()
            .unwrap()
            .into_iter()
            .find(|(polled, _, _)| *polled == source)
            .map(|(_, at, code)| (at, code))
    }
}

// -- driving ----------------------------------------------------------------

#[derive(Default)]
struct Options {
    dry_run: bool,
    prompts: Option<GateHandle>,
    /// Whether the dispatcher holds the machine's lock (it does unless a row
    /// says otherwise).
    no_lock: bool,
}

/// Builds a dispatcher over `world` and runs `body` with it. The lock, when
/// held, is at `world.lock_path()`.
fn drive<R>(
    world: &World,
    config: &FactoryConfig,
    options: Options,
    script: &Script,
    sleeper: Sleeper,
    body: impl FnOnce(&mut Dispatcher<'_>) -> R,
) -> R {
    let lock = (!options.no_lock).then(|| FactoryLock::acquire(&world.lock_path()).unwrap());
    let mut polls = script.clone();
    let mut sleep = sleeper.into_fn();
    let mut dispatcher = Dispatcher::new(
        &world.service,
        &world.store,
        DispatcherOptions {
            directory: &world.directory,
            config,
            clock: world.clock.clone(),
            started_nanos: t0_nanos(),
            dry_run: options.dry_run,
            prompts: options.prompts,
        },
        lock.as_ref(),
        &mut polls,
        &mut sleep,
    )
    .unwrap();
    body(&mut dispatcher)
}

/// `run` with its events collected, and `interrupted` as given.
fn run(
    dispatcher: &mut Dispatcher<'_>,
    interrupted: &dyn Fn() -> bool,
) -> (StopReason, Vec<Event>) {
    let events = RefCell::new(Vec::new());
    let stop = dispatcher.run(
        &mut |event| {
            events.borrow_mut().push(event.clone());
            Ok(())
        },
        interrupted,
    );
    (stop, events.into_inner())
}

fn never() -> bool {
    false
}

/// An event as one line of text, for comparing what happened.
fn brief_one(event: &Event) -> String {
    match &event.kind {
        EventKind::Started { dry_run, .. } => format!("started dry_run={dry_run}"),
        EventKind::Polled { repository, code } => format!("polled {repository} {}", code.as_str()),
        EventKind::Recorded {
            repository,
            commits,
            comments,
            changes,
        } => format!("recorded {repository} {commits} {comments} {changes}"),
        EventKind::Skipped { repository, reason } => {
            format!("skipped {repository} {}", reason.as_str())
        }
        EventKind::Unskipped { repository } => format!("unskipped {repository}"),
        EventKind::Paused {
            agent,
            repository,
            reason,
        } => format!("paused {agent} {repository} {}", reason.as_str()),
        EventKind::Unpaused { agent, repository } => format!("unpaused {agent} {repository}"),
        EventKind::WouldTake {
            worker,
            agent,
            repository,
            ticket,
            title,
            ..
        } => format!(
            "would_take {worker} {agent} {repository} {ticket} {}",
            title.as_deref().unwrap_or("-")
        ),
        EventKind::Idle {
            worker,
            agent,
            reason,
        } => format!("idle {worker} {agent} {}", reason.as_str()),
        EventKind::Notice {
            subject,
            reason,
            outcome,
        } => format!("notice {subject} {reason} {}", outcome.as_str()),
        EventKind::Error { repository, code } => format!(
            "error {} {}",
            repository.as_deref().unwrap_or("-"),
            code.as_str()
        ),
        EventKind::Stopping { reason } => format!("stopping {}", reason.as_str()),
        EventKind::Stopped { reason, code } => {
            format!("stopped {} {}", reason.as_str(), code.as_str())
        }
        EventKind::RunStarted {
            worker,
            agent,
            repository,
            ticket,
            run,
        } => format!("run_started {worker} {agent} {repository} {ticket} {run}"),
        EventKind::RunEnded {
            worker,
            run,
            end,
            outcome,
        } => format!(
            "run_ended {worker} {run} {} {}",
            end.to_text(),
            outcome.as_str()
        ),
        EventKind::Published {
            repository,
            ticket,
            run,
            commits,
        } => format!("published {repository} {ticket} {run} {commits}"),
        EventKind::Flagged {
            repository,
            ticket,
            run,
            rule,
            reason,
        } => format!("flagged {repository} {ticket} {run} {rule} {reason}"),
        EventKind::Parked {
            repository,
            ticket,
            run,
            reason,
        } => format!("parked {repository} {ticket} {run} {reason}"),
        EventKind::LetGo {
            worker,
            repository,
            ticket,
        } => format!("let_go {worker} {repository} {ticket}"),
        EventKind::Closed {
            repository,
            ticket,
            run,
        } => format!("closed {repository} {ticket} {run}"),
        EventKind::HandedBack {
            repository,
            ticket,
            run,
            reason,
        } => format!("handed_back {repository} {ticket} {run} {reason}"),
        EventKind::CloseStopped {
            repository,
            ticket,
            run,
            code,
        } => format!("close_stopped {repository} {ticket} {run} {code}"),
        EventKind::Stuck {
            repository,
            ticket,
            run,
            reason,
        } => format!("stuck {repository} {ticket} {run} {reason}"),
        EventKind::EndingRun {
            worker,
            repository,
            ticket,
            run,
            cause,
        } => format!(
            "ending_run {worker} {repository} {ticket} {run} {}",
            cause.as_str()
        ),
        EventKind::BackingOff {
            worker,
            reason,
            until,
        } => format!("backing_off {worker} {reason} {until}"),
        EventKind::Cleared {
            ticket,
            request,
            result,
            ..
        } => format!("cleared {ticket} {request} {result}"),
    }
}

fn brief(events: &[Event]) -> Vec<String> {
    events.iter().map(brief_one).collect()
}

/// The events of a tick as text, in a fixed order, since the order between
/// kinds is not part of the contract.
fn sorted(events: &[Event]) -> Vec<String> {
    let mut lines = brief(events);
    lines.sort();
    lines
}

/// Whether the last two events are `stopping` and `stopped`, both for `reason`.
fn ends_with_stop(events: &[Event], reason: &str, code: &str) -> bool {
    let lines = brief(events);
    let [.., stopping, stopped] = &lines[..] else {
        return false;
    };
    *stopping == format!("stopping {reason}") && *stopped == format!("stopped {reason} {code}")
}

fn strings(lines: &[&str]) -> Vec<String> {
    lines.iter().map(|line| (*line).to_owned()).collect()
}

fn would_take(world: &World, worker: &str, agent: &str, name: &str) -> String {
    format!(
        "would_take {worker} {agent} {name} {} Build it",
        world.first_ticket(name)
    )
}

// -- Step 1 -----------------------------------------------------------------

/// A dispatcher given the harnesses the machine can run pauses the agent whose
/// harness is not among them and chooses nothing for its worker (K-12).
#[test]
fn a_dispatcher_pauses_an_agent_for_its_harness() {
    let world = World::ready(&["x"]);
    let incoming = world.publish("x", &[("incoming.txt", b"incoming\n")]);
    crate::repository::synthetic_fetch(vec![("refs/heads/main".to_owned(), incoming)]);
    let mut credentials = SessionCredentials::new(PromptGate::new(Nobody));
    let mut polls = ServicePolls::new(&world.service, &mut credentials);
    let mut sleep = Sleeper::new(&world).into_fn();
    let lock = FactoryLock::acquire(&world.lock_path()).unwrap();
    let mut dispatcher = Dispatcher::new(
        &world.service,
        &world.store,
        DispatcherOptions {
            directory: &world.directory,
            config: &world.config,
            clock: world.clock.clone(),
            started_nanos: t0_nanos(),
            dry_run: true,
            prompts: None,
        },
        Some(&lock),
        &mut polls,
        &mut sleep,
    )
    .unwrap()
    .with_harnesses(["codex".to_owned()].into());
    let events = brief(&dispatcher.tick().events);
    let pauses: Vec<&String> = events
        .iter()
        .filter(|line| line.starts_with("paused "))
        .collect();
    assert_eq!(pauses, ["paused implementer x harness_unavailable"]);
    assert!(
        !events.iter().any(|line| line.starts_with("would_take ")),
        "{events:?}"
    );
}

/// One repository set up in a temporary factory, a published primary with a
/// workflow and one agent approved in the store, and a ready ticket in the
/// agent's queue. The test installs a new commit and its tracking ref and the
/// poll's fetch (R-7); one `tick` with `ServicePolls` polls through the real
/// service, records the commit, and chooses the ticket for the worker.
#[test]
fn a_tick_polls_records_and_chooses() {
    let world = World::ready(&["x"]);
    let incoming = world.publish("x", &[("incoming.txt", b"incoming\n")]);
    crate::repository::synthetic_fetch(vec![("refs/heads/main".to_owned(), incoming)]);

    let mut credentials = SessionCredentials::new(PromptGate::new(Nobody));
    let logged = Rc::new(RefCell::new(Vec::new()));
    let mut polls = Logging {
        inner: ServicePolls::new(&world.service, &mut credentials),
        seen: logged.clone(),
    };
    let mut sleep = Sleeper::new(&world).into_fn();
    let lock = FactoryLock::acquire(&world.lock_path()).unwrap();
    let mut dispatcher = Dispatcher::new(
        &world.service,
        &world.store,
        DispatcherOptions {
            directory: &world.directory,
            config: &world.config,
            clock: world.clock.clone(),
            started_nanos: t0_nanos(),
            dry_run: false,
            prompts: None,
        },
        Some(&lock),
        &mut polls,
        &mut sleep,
    )
    .unwrap();
    let result = dispatcher.tick();

    let mut rows = Rows::new();
    rows.equal("the first tick's events", sorted(&result.events), {
        let mut expected = vec![
            "polled x ok".to_owned(),
            "recorded x 1 0 0".to_owned(),
            would_take(&world, "Ada", "implementer", "x"),
        ];
        expected.sort();
        expected
    });
    rows.equal(
        "no stop, and the repository was polled",
        (result.stop, world.polls_of("x").is_some()),
        (None, true),
    );
    rows.equal(
        "the poll is held in repository_polls",
        world.polls_of("x"),
        Some((TestClock::at(0), "ok".to_owned())),
    );
    let snapshot = RecordsSnapshot::load(&world.store, &world.url("x")).unwrap();
    rows.row(
        "the commit the poll fetched is recorded as seen",
        snapshot.seen_from_remote(incoming),
    );
    rows.equal(
        "the poll went through the service: the primary moved to the fetch",
        world.git("x").refname_to_id("refs/heads/main").unwrap(),
        incoming,
    );
    rows.equal(
        "the poll's request is cleared once it answers",
        (
            world.polls_of("x").is_some(),
            world.store.pending_polls().unwrap().len(),
        ),
        (true, 0),
    );
    // The request the dispatcher gives is the one `execute` runs under, so a
    // resend (decision 16) reaches the same operation.
    let shown = logged
        .borrow()
        .first()
        .map(|request| world.service.show_request(*request));
    rows.equal(
        "ServicePolls polls under the request it is given",
        shown.map(|shown| (shown.code, shown.data.map(|data| data.command))),
        Some((ResultCode::Ok, Some("poll once".to_owned()))),
    );
    let would_take = result.events.iter().find_map(|event| match &event.kind {
        EventKind::WouldTake { ticket, title, .. } => Some((ticket.to_string(), title.clone())),
        _ => None,
    });
    rows.equal(
        "the choice names the ticket and its title, and nothing is told",
        (would_take, world.told()),
        (
            Some((world.first_ticket("x"), Some("Build it".to_owned()))),
            vec![],
        ),
    );

    // What a poll fetched is recorded before anything reads the records
    // (K-3, K-10 step 3): a person's comment that arrives with the poll wakes
    // an agent that takes on one, in the same tick.
    {
        let responder = "---\nharness: claude\ntake:\n  - queue: [build]\n    person_commented_since: true\n---\nWork on {ticket}.\n";
        let world = World::build_with(
            &[("x", Kind::Ready)],
            &[("responder", &["Rae"])],
            None,
            &[("responder", responder)],
        );
        let script = Script::new(&world);
        let ticket: ItemId = world.first_ticket("x").parse().unwrap();
        let clone = world.clone_path("x");
        let polls_made = Rc::new(std::cell::Cell::new(0));
        script.on_poll("x", {
            let ticket = ticket.clone();
            move || {
                polls_made.set(polls_made.get() + 1);
                if polls_made.get() < 2 {
                    return;
                }
                let repository = Repository::open(&clone).unwrap();
                let tip = repository
                    .refname_to_id("refs/remotes/origin/main")
                    .unwrap();
                let comment = item_id(1_800_000_100, 1);
                let path = comment_path(&ticket, &comment);
                let text = comment_text(
                    &comment,
                    &ticket,
                    None,
                    1_800_000_100,
                    "Pat <pat@example.com>",
                );
                commit_files(
                    &repository,
                    Some(tip),
                    Some(&format!("refs/remotes/origin/manyhands/ticket/{ticket}")),
                    &[(&path, text.as_bytes())],
                );
            }
        });
        let (first, second) = drive(
            &world,
            &world.config,
            Options::default(),
            &script,
            Sleeper::new(&world),
            |d| {
                let first = brief(&d.tick().events);
                world.clock.set(300);
                (first, sorted(&d.tick().events))
            },
        );
        rows.equal(
            "a first tick with nothing to answer: the worker is idle",
            first.contains(&"idle Rae responder nothing_matches".to_owned()),
            true,
        );
        rows.equal(
            "a comment the poll fetched wakes its agent in the same tick",
            second,
            vec![
                "polled x ok".to_owned(),
                "recorded x 1 1 0".to_owned(),
                format!("would_take Rae responder x {ticket} Build it"),
            ],
        );
    }
    rows.finish();
}

// -- Step 2 -----------------------------------------------------------------

/// The interval (300 s), the first tick polling every repository, the stop
/// request at the noted time, an interrupt and the lock between ticks, with a
/// scripted `Polls`, an injected clock and a sleeper that waits for nothing.
#[test]
fn the_interval_and_the_stop_request() {
    let mut rows = Rows::new();

    // Ticks: the first polls every set-up repository; one 299 s later polls
    // none; one at 300 s polls again, under new requests.
    {
        let world = World::ready(&["x", "y"]);
        let script = Script::new(&world);
        drive(
            &world,
            &world.config,
            Options::default(),
            &script,
            Sleeper::new(&world),
            |d| {
                d.tick();
                rows.equal(
                    "the first tick polls every repository",
                    script.polled(),
                    strings(&["x", "y"]),
                );
                world.clock.set(299);
                d.tick();
                rows.equal("299 s later it polls none", script.polled().len(), 2);
                world.clock.set(300);
                d.tick();
                rows.equal(
                    "at 300 s it polls again",
                    script.polled(),
                    strings(&["x", "y", "x", "y"]),
                );
            },
        );
        let requests = script.requests();
        let mut distinct = requests.clone();
        distinct.sort_by_key(|id| id.to_string());
        distinct.dedup();
        rows.equal(
            "every poll has a request of its own",
            (distinct.len(), requests.len()),
            (4, 4),
        );
        rows.equal(
            "the last poll is recorded at the tick's time",
            world.polls_of("y"),
            Some((TestClock::at(300), "ok".to_owned())),
        );
    }

    // A poll recorded a moment ago does not spare the first tick, and a last
    // poll that answered `recovery_required` does not either: only a poll
    // lifts that skip (K-9).
    {
        let world = World::ready(&["x", "y"]);
        world
            .store
            .repository_polled(&world.url("x"), TestClock::at(-10), "recovery_required")
            .unwrap();
        let script = Script::new(&world);
        drive(
            &world,
            &world.config,
            Options::default(),
            &script,
            Sleeper::new(&world),
            |d| {
                d.tick();
            },
        );
        rows.equal(
            "the first tick polls a repository polled 10 s ago",
            script.polled(),
            strings(&["x", "y"]),
        );
    }

    // `run`: the second tick comes after 300 one-second steps, nothing waits,
    // the heartbeat is the last tick's, and the store holds the start and the
    // stop.
    {
        let world = World::ready(&["x", "y"]);
        let script = Script::new(&world);
        let sleeper = Sleeper::new(&world);
        let calls = sleeper.calls();
        let clock = world.clock.clone();
        let (stop, events) = drive(
            &world,
            &world.config,
            Options::default(),
            &script,
            sleeper,
            |d| run(d, &|| clock.now() >= TestClock::at(301)),
        );
        let mut checks = Checks::new();
        checks.equal("it stops on the interrupt", stop, StopReason::Interrupt);
        checks.equal("two ticks of two polls", script.polled().len(), 4);
        checks.that(
            "every wait is one second",
            !calls.borrow().is_empty()
                && calls.borrow().iter().all(|d| *d == Duration::from_secs(1)),
        );
        checks.equal(
            "the events end with stopping and stopped",
            brief(&events)
                .into_iter()
                .rev()
                .take(2)
                .rev()
                .collect::<Vec<_>>(),
            strings(&["stopping interrupt", "stopped interrupt ok"]),
        );
        checks.equal(
            "the first event is started, with its members",
            events.first().map(|event| event.kind.clone()),
            Some(EventKind::Started {
                pid: std::process::id(),
                directory: world.directory.display().to_string(),
                repositories: vec!["x".to_owned(), "y".to_owned()],
                workers: vec!["Ada".to_owned()],
                dry_run: false,
            }),
        );
        let stamped: Vec<(String, OffsetDateTime)> = events
            .iter()
            .map(|event| (brief_one(event), event.at))
            .collect();
        let at_of = |prefix: &str| {
            stamped
                .iter()
                .filter(|(line, _)| line.starts_with(prefix))
                .map(|(_, at)| *at)
                .collect::<Vec<_>>()
        };
        checks.equal(
            "every event is stamped by the clock: started and the first tick at T0",
            (at_of("started"), at_of("polled x ok").first().copied()),
            (vec![TestClock::at(0)], Some(TestClock::at(0))),
        );
        checks.equal(
            "the second tick's poll at T0+300",
            at_of("polled y ok").get(1).copied(),
            Some(TestClock::at(300)),
        );
        checks.equal(
            "stopping and stopped at T0+301",
            (at_of("stopping"), at_of("stopped")),
            (vec![TestClock::at(301)], vec![TestClock::at(301)]),
        );
        let state = world.store.dispatcher_state().unwrap();
        checks.equal(
            "the store has the start, the last tick's heartbeat and the stop",
            state.map(|state| {
                (
                    state.pid == std::process::id(),
                    state.started_at,
                    state.heartbeat_at,
                    state.stopped_at,
                    state.stop_reason,
                )
            }),
            Some((
                true,
                TestClock::at(0),
                TestClock::at(300),
                Some(TestClock::at(301)),
                Some("interrupt".to_owned()),
            )),
        );
        rows.checked("run: ticks 300 s apart, steps of one second", checks);
    }

    // A lock file removed between ticks stops `run` at the next step, long
    // before the next poll is due.
    {
        let world = World::ready(&["x", "y"]);
        let script = Script::new(&world);
        let lock = world.lock_path();
        let sleeper = Sleeper::new(&world).hook(move |count| {
            if count == 2 {
                fs::remove_file(&lock).unwrap();
            }
        });
        let calls = sleeper.calls();
        let (stop, events) = drive(
            &world,
            &world.config,
            Options::default(),
            &script,
            sleeper,
            |d| run(d, &never),
        );
        let mut checks = Checks::new();
        checks.equal("it stops with LockLost", stop, StopReason::LockLost);
        checks.equal("no second poll", script.polled().len(), 2);
        checks.equal("at the step after the removal", calls.borrow().len(), 2);
        checks.equal(
            "the events end with stopping and stopped, with the code of a lock that cannot be used",
            ends_with_stop(&events, "lock_lost", "invalid_path"),
            true,
        );
        checks.equal(
            "the store has the reason",
            world
                .store
                .dispatcher_state()
                .unwrap()
                .and_then(|state| state.stop_reason),
            Some("lock_lost".to_owned()),
        );
        checks.equal(
            "told once under the dispatcher, with one line in the log",
            (world.told(), world.notices().len()),
            (vec![("dispatcher".to_owned(), "lock_lost".to_owned())], 1),
        );
        rows.checked("run: a lock removed between ticks", checks);
    }

    // A stop request made at the noted start time stops `run` after its tick;
    // one made a nanosecond before is ignored and left untaken.
    {
        let world = World::ready(&["x", "y"]);
        world
            .store
            .request_stop(super::StopKind::Stop, t0_nanos())
            .unwrap();
        let script = Script::new(&world);
        let sleeper = Sleeper::new(&world);
        let calls = sleeper.calls();
        let (stop, events) = drive(
            &world,
            &world.config,
            Options::default(),
            &script,
            sleeper,
            |d| run(d, &never),
        );
        let mut checks = Checks::new();
        checks.equal("it stops with Request", stop, StopReason::Request);
        checks.equal(
            "after its tick: both polled",
            script.polled(),
            strings(&["x", "y"]),
        );
        checks.equal("and nothing waited", calls.borrow().len(), 0);
        checks.equal(
            "the events end with stopping and stopped",
            brief(&events)
                .into_iter()
                .rev()
                .take(2)
                .rev()
                .collect::<Vec<_>>(),
            strings(&["stopping request", "stopped request ok"]),
        );
        checks.equal(
            "the store has the reason",
            world
                .store
                .dispatcher_state()
                .unwrap()
                .and_then(|state| state.stop_reason),
            Some("request".to_owned()),
        );
        checks.equal(
            "no notice for a request",
            (world.notices().len(), world.told()),
            (0, vec![]),
        );
        rows.checked("run: a stop request at the noted time", checks);
    }
    {
        let world = World::ready(&["x", "y"]);
        world
            .store
            .request_stop(super::StopKind::Stop, t0_nanos() - 1)
            .unwrap();
        let script = Script::new(&world);
        let sleeper = Sleeper::new(&world);
        let calls = sleeper.calls();
        let seen = calls.clone();
        let (stop, _) = drive(
            &world,
            &world.config,
            Options::default(),
            &script,
            sleeper,
            |d| run(d, &|| seen.borrow().len() >= 3),
        );
        let mut checks = Checks::new();
        checks.equal(
            "the request a nanosecond before is ignored: it ran on",
            stop,
            StopReason::Interrupt,
        );
        checks.that("it waited", calls.borrow().len() >= 3);
        checks.equal(
            "the request is left untaken",
            world.store.take_stop_requests(t0_nanos() - 1).unwrap(),
            vec![super::StopKind::Stop],
        );
        rows.checked(
            "run: a stop request a nanosecond before the noted time",
            checks,
        );
    }

    // `interrupted` returning true stops it the same way.
    {
        let world = World::ready(&["x", "y"]);
        let script = Script::new(&world);
        let sleeper = Sleeper::new(&world);
        let calls = sleeper.calls();
        let (stop, events) = drive(
            &world,
            &world.config,
            Options::default(),
            &script,
            sleeper,
            |d| run(d, &|| true),
        );
        let mut checks = Checks::new();
        checks.equal("it stops with Interrupt", stop, StopReason::Interrupt);
        checks.equal("after its tick", script.polled(), strings(&["x", "y"]));
        checks.that("with at most one step", calls.borrow().len() <= 1);
        checks.equal(
            "the events end with stopping and stopped",
            brief(&events)
                .into_iter()
                .rev()
                .take(2)
                .rev()
                .collect::<Vec<_>>(),
            strings(&["stopping interrupt", "stopped interrupt ok"]),
        );
        checks.equal(
            "no notice for an interrupt",
            (world.notices().len(), world.told()),
            (0, vec![]),
        );
        rows.checked("run: an interrupt", checks);
    }

    // A stop request made while it waits stops it at that step (K-10 step 3);
    // `--now` is the same as `stop` in this Cycle.
    {
        let world = World::ready(&["x", "y"]);
        let script = Script::new(&world);
        let data = world.directory.clone();
        let clock = world.clock.clone();
        let sleeper = Sleeper::new(&world).hook(move |count| {
            if count == 5 {
                let store = FactoryStore::open_existing(&data).unwrap().unwrap();
                let nanos = clock.now().unix_timestamp_nanos();
                store.request_stop(super::StopKind::StopNow, nanos).unwrap();
            }
        });
        let calls = sleeper.calls();
        let (stop, events) = drive(
            &world,
            &world.config,
            Options::default(),
            &script,
            sleeper,
            |d| run(d, &never),
        );
        let mut checks = Checks::new();
        checks.equal("it stops with Request", stop, StopReason::Request);
        checks.equal(
            "at the step of the request, after the first tick's polls",
            (calls.borrow().len(), script.polled().len()),
            (5, 2),
        );
        checks.equal(
            "the events end with stopping and stopped",
            brief(&events)
                .into_iter()
                .rev()
                .take(2)
                .rev()
                .collect::<Vec<_>>(),
            strings(&["stopping request", "stopped request ok"]),
        );
        checks.equal(
            "no notice, and the request is taken",
            (
                world.notices().len(),
                world.store.take_stop_requests(t0_nanos()).unwrap(),
            ),
            (0, vec![]),
        );
        rows.checked("run: a stop request made while it waits", checks);
    }
    rows.finish();
}

// -- Step 3 -----------------------------------------------------------------

/// With `prompts` set: the gate is open while the first tick polls and closed
/// after it; a poll that answers `unlock_required` at the second tick stops
/// `run` with `Key(unlock_required)`, after one notice.
#[test]
fn the_first_tick_is_the_key_check() {
    let mut rows = Rows::new();

    {
        let world = World::ready(&["x", "y"]);
        let script = Script::new(&world);
        let handle = gate();
        script.watch_gate(handle.clone());
        let options = Options {
            prompts: Some(handle.clone()),
            ..Options::default()
        };
        drive(
            &world,
            &world.config,
            options,
            &script,
            Sleeper::new(&world),
            |d| {
                rows.row("the gate starts open", handle.is_open());
                d.tick();
                rows.equal(
                    "the gate is open for every poll of the first tick",
                    script.0.borrow().gate_open.clone(),
                    vec![true, true],
                );
                rows.equal(
                    "the gate is closed after the first tick, which polled",
                    (script.polled().len(), handle.is_open()),
                    (2, false),
                );
                world.clock.set(300);
                d.tick();
                rows.equal(
                    "the gate is closed for the second tick's polls",
                    script.0.borrow().gate_open.clone(),
                    vec![true, true, false, false],
                );
            },
        );
    }

    // The first tick that polls is the key check (K-10 step 2): a first tick
    // that could not gather sends no poll, so the gate stays open for the
    // tick that does.
    {
        let world = World::ready(&["x", "y"]);
        let script = Script::new(&world);
        let handle = gate();
        script.watch_gate(handle.clone());
        let options = Options {
            prompts: Some(handle.clone()),
            ..Options::default()
        };
        let registry = world.data().join(crate::repository::REGISTRY_FILE);
        let away = world.data().join("registry.away");
        drive(
            &world,
            &world.config,
            options,
            &script,
            Sleeper::new(&world),
            |d| {
                fs::rename(&registry, &away).unwrap();
                let failed = brief(&d.tick().events);
                rows.equal(
                    "a first tick that cannot gather sends no poll and leaves the gate open",
                    (
                        failed.len(),
                        count_of(&failed, "error "),
                        script.polled().len(),
                        handle.is_open(),
                    ),
                    (1, 1, 0, true),
                );
                fs::rename(&away, &registry).unwrap();
                world.clock.set(1);
                d.tick();
                rows.equal(
                    "the next tick polls every repository, with the gate open, and closes it",
                    (
                        script.polled(),
                        script.0.borrow().gate_open.clone(),
                        handle.is_open(),
                    ),
                    (strings(&["x", "y"]), vec![true, true], false),
                );
            },
        );
    }

    {
        let world = World::ready(&["x"]);
        let script = Script::new(&world);
        script.queue("x", &[ResultCode::Ok, ResultCode::UnlockRequired]);
        let handle = gate();
        script.watch_gate(handle.clone());
        let options = Options {
            prompts: Some(handle.clone()),
            ..Options::default()
        };
        let sleeper = Sleeper::new(&world);
        let (stop, events) = drive(&world, &world.config, options, &script, sleeper, |d| {
            run(d, &never)
        });
        let mut checks = Checks::new();
        checks.equal(
            "it stops with the key code",
            stop,
            StopReason::Key(ResultCode::UnlockRequired),
        );
        checks.equal("it polled twice", script.polled().len(), 2);
        checks.equal(
            "the second poll found the gate closed",
            script.0.borrow().gate_open.clone(),
            vec![true, false],
        );
        let lines = brief(&events);
        checks.that(
            "the poll's answer is an event",
            lines.contains(&"polled x unlock_required".to_owned()),
        );
        checks.equal(
            "one notice, under the dispatcher",
            lines
                .iter()
                .filter(|line| line.starts_with("notice "))
                .cloned()
                .collect::<Vec<_>>(),
            strings(&["notice dispatcher unlock_required logged"]),
        );
        checks.equal("one line in the log", world.notices().len(), 1);
        checks.equal(
            "it is told once",
            world.told(),
            vec![("dispatcher".to_owned(), "unlock_required".to_owned())],
        );
        checks.that(
            "the events end with stopping and stopped",
            ends_with_stop(&events, "unlock_required", "unlock_required"),
        );
        rows.checked("a key code at the second tick stops run", checks);
    }
    rows.finish();
}

// -- Step 4 -----------------------------------------------------------------

/// A second connection to the world's store, to plant what a failure needs.
fn store_connection(world: &World) -> rusqlite::Connection {
    store_connection_at(&world.directory)
}

fn store_connection_at(data: &Path) -> rusqlite::Connection {
    rusqlite::Connection::open(data.join("store.sqlite3")).unwrap()
}

fn has(lines: &[String], line: &str) -> bool {
    lines.iter().any(|seen| seen == line)
}

fn count_of(lines: &[String], prefix: &str) -> usize {
    lines.iter().filter(|line| line.starts_with(prefix)).count()
}

/// Each failure and what it stops, tells or skips. One world a row, or one
/// world for rows that follow each other in time.
#[test]
fn failures_and_what_they_stop() {
    let mut rows = Rows::new();

    // A key code stops `run` with it, after one notice under the dispatcher's
    // own subject: the poll's code is not told as well, the earlier run's
    // telling was cleared at the start, the repositories after the failing one
    // are not polled, and the notice names no path.
    for code in [
        ResultCode::NoSelectedKey,
        ResultCode::KeyUnavailable,
        ResultCode::UnlockFailed,
        ResultCode::KeyRejected,
    ] {
        let world = World::ready(&["x", "y"]);
        world
            .store
            .tell("dispatcher", code.as_str(), TestClock::at(-100))
            .unwrap();
        let script = Script::new(&world);
        script.set("x", code);
        // What the poll fetched is recorded whatever it answered, a key code
        // included, before the polling ends.
        script.on_poll("x", install_commit(world.clone_path("x")));
        let (stop, events) = drive(
            &world,
            &world.config,
            Options::default(),
            &script,
            Sleeper::new(&world),
            |d| run(d, &never),
        );
        let lines = brief(&events);
        let mut checks = Checks::new();
        checks.equal("it stops with the code", stop, StopReason::Key(code));
        checks.equal(
            "the second repository is not polled",
            script.polled(),
            strings(&["x"]),
        );
        checks.that(
            "the answer is an event",
            has(&lines, &format!("polled x {}", code.as_str())),
        );
        checks.that(
            "and what it fetched is recorded",
            has(&lines, "recorded x 1 0 0"),
        );
        checks.equal(
            "the poll is held with its answer",
            world.polls_of("x"),
            Some((TestClock::at(0), code.as_str().to_owned())),
        );
        checks.equal(
            "one notice, the stop's",
            lines
                .iter()
                .filter(|line| line.starts_with("notice "))
                .cloned()
                .collect::<Vec<_>>(),
            vec![format!("notice dispatcher {} logged", code.as_str())],
        );
        let notices = world.notices();
        checks.equal("one line in the log", notices.len(), 1);
        checks.equal(
            "its reason and recipient",
            notices
                .first()
                .map(|notice| (notice["reason"].clone(), notice["recipient"].clone())),
            Some((json!(code.as_str()), json!(OPERATOR))),
        );
        checks.that(
            "its text names no path",
            !serde_json::to_string(&notices)
                .unwrap()
                .contains(world.root.path().to_str().unwrap()),
        );
        checks.equal(
            "told once",
            world.told(),
            vec![("dispatcher".to_owned(), code.as_str().to_owned())],
        );
        checks.that(
            "it ends with stopping and stopped",
            ends_with_stop(&events, code.as_str(), code.as_str()),
        );
        checks.equal(
            "the store has the reason",
            world
                .store
                .dispatcher_state()
                .unwrap()
                .and_then(|state| state.stop_reason),
            Some(code.as_str().to_owned()),
        );
        rows.checked(&format!("key code {}", code.as_str()), checks);
    }

    // The transient answers are events, and told nothing; the repository is
    // polled again at its next interval. The failures that are told are told
    // once under the poll's subject, until the reason ends or changes.
    {
        let world = World::ready(&["x", "y"]);
        let script = Script::new(&world);
        // Every code of the transient class, and the two that K-12 names.
        let transient: Vec<ResultCode> = ResultCode::ALL
            .iter()
            .copied()
            .filter(|code| code.failure_class() == Some(FailureClass::Transient))
            .chain([ResultCode::DiscoveryPending, ResultCode::IndexUnavailable])
            .collect();
        assert!(transient.len() >= 6, "{transient:?}");
        script.queue("x", &transient);
        // (the answer, the notice it gives, what is told after, lines in the log)
        type Told = Vec<(&'static str, &'static str)>;
        let told_steps: Vec<(ResultCode, Option<&str>, Told, usize)> = vec![
            (
                ResultCode::HostReplacementRequired,
                Some("notice poll:x host_replacement_required logged"),
                vec![("poll:x", "host_replacement_required")],
                1,
            ),
            // A transient answer neither tells nor ends the telling.
            (
                ResultCode::TransportUnavailable,
                None,
                vec![("poll:x", "host_replacement_required")],
                1,
            ),
            (
                ResultCode::HostReplacementRequired,
                None,
                vec![("poll:x", "host_replacement_required")],
                1,
            ),
            (ResultCode::Ok, None, vec![], 1),
            (
                ResultCode::HostMismatch,
                Some("notice poll:x host_mismatch logged"),
                vec![("poll:x", "host_mismatch")],
                2,
            ),
            (
                ResultCode::HostReplacementRequired,
                Some("notice poll:x host_replacement_required logged"),
                vec![("poll:x", "host_replacement_required")],
                3,
            ),
            // Every failure that neither skips nor stops is told, not only a
            // host's.
            (
                ResultCode::RemotePrimaryMissing,
                Some("notice poll:x remote_primary_missing logged"),
                vec![("poll:x", "remote_primary_missing")],
                4,
            ),
        ];
        script.queue(
            "x",
            &told_steps.iter().map(|step| step.0).collect::<Vec<_>>(),
        );
        drive(
            &world,
            &world.config,
            Options::default(),
            &script,
            Sleeper::new(&world),
            |d| {
                for (index, code) in transient.iter().enumerate() {
                    world.clock.set(300 * index as i64);
                    let tick = d.tick();
                    let lines = brief(&tick.events);
                    let mut checks = Checks::new();
                    checks.equal("no stop", tick.stop, None);
                    checks.that(
                        "the answer is an event",
                        has(&lines, &format!("polled x {}", code.as_str())),
                    );
                    checks.equal(
                        "no notice and no skip",
                        count_of(&lines, "notice ") + count_of(&lines, "skipped "),
                        0,
                    );
                    checks.equal("nothing told", world.told(), vec![]);
                    checks.equal(
                        "polled again at each interval",
                        script.polled().iter().filter(|name| *name == "x").count(),
                        index + 1,
                    );
                    rows.checked(&format!("transient answer {}", code.as_str()), checks);
                }
                for (index, (code, notice, told, log)) in told_steps.iter().enumerate() {
                    world.clock.set(300 * (transient.len() + index) as i64);
                    let tick = d.tick();
                    let lines = brief(&tick.events);
                    let mut checks = Checks::new();
                    checks.equal("no stop", tick.stop, None);
                    checks.that(
                        "the answer is an event",
                        has(&lines, &format!("polled x {}", code.as_str())),
                    );
                    checks.equal(
                        "the notice, when there is one",
                        lines
                            .iter()
                            .filter(|line| line.starts_with("notice "))
                            .cloned()
                            .collect::<Vec<_>>(),
                        notice
                            .iter()
                            .map(|line| (*line).to_owned())
                            .collect::<Vec<_>>(),
                    );
                    checks.equal("not skipped", count_of(&lines, "skipped "), 0);
                    checks.equal(
                        "what is told",
                        world.told(),
                        told.iter()
                            .map(|(subject, reason)| ((*subject).to_owned(), (*reason).to_owned()))
                            .collect(),
                    );
                    checks.equal("lines in the log", world.notices().len(), *log);
                    rows.checked(&format!("told answer {index}: {}", code.as_str()), checks);
                }
            },
        );
    }

    // Recording follows the poll whatever it answered.
    {
        let world = World::ready(&["x", "y"]);
        let script = Script::new(&world);
        script.queue("x", &[ResultCode::TransportUnavailable]);
        let clone = world.clone_path("x");
        script.on_poll("x", move || {
            let repository = Repository::open(&clone).unwrap();
            let tip = repository
                .refname_to_id("refs/remotes/origin/main")
                .unwrap();
            commit_files(
                &repository,
                Some(tip),
                Some("refs/remotes/origin/main"),
                &[("late.txt", b"late\n")],
            );
        });
        let lines = drive(
            &world,
            &world.config,
            Options::default(),
            &script,
            Sleeper::new(&world),
            |d| brief(&d.tick().events),
        );
        let mut checks = Checks::new();
        checks.that(
            "the poll failed",
            has(&lines, "polled x transport_unavailable"),
        );
        checks.that(
            "and what it had fetched is recorded",
            has(&lines, "recorded x 1 0 0"),
        );
        rows.checked("recording after a poll that failed", checks);
    }

    // `recovery_required` skips the repository, told once under the skip and
    // not as a poll, until a later `ok` poll lifts it; the skipped repository
    // is still polled at its interval.
    {
        let world = World::ready(&["x", "y"]);
        let script = Script::new(&world);
        script.queue(
            "x",
            &[
                ResultCode::RecoveryRequired,
                ResultCode::RecoveryRequired,
                ResultCode::Ok,
            ],
        );
        drive(
            &world,
            &world.config,
            Options::default(),
            &script,
            Sleeper::new(&world),
            |d| {
                let first = brief(&d.tick().events);
                let mut checks = Checks::new();
                checks.that(
                    "the answer is an event",
                    has(&first, "polled x recovery_required"),
                );
                checks.that(
                    "the repository is skipped",
                    has(&first, "skipped x recovery_required"),
                );
                checks.equal(
                    "one notice, the skip's",
                    first
                        .iter()
                        .filter(|line| line.starts_with("notice "))
                        .cloned()
                        .collect::<Vec<_>>(),
                    strings(&["notice skip:x recovery_required logged"]),
                );
                checks.equal(
                    "told under the skip",
                    world.told(),
                    vec![("skip:x".to_owned(), "recovery_required".to_owned())],
                );
                rows.checked("recovery_required: skipped and told once", checks);

                world.clock.set(10);
                rows.equal(
                    "nothing changes before the interval",
                    (brief(&d.tick().events), world.told().len()),
                    (vec![], 1),
                );

                world.clock.set(300);
                let again = brief(&d.tick().events);
                let mut checks = Checks::new();
                checks.that(
                    "a skipped repository is polled at its interval",
                    has(&again, "polled x recovery_required"),
                );
                checks.equal(
                    "and nothing more is said",
                    count_of(&again, "notice ") + count_of(&again, "skipped "),
                    0,
                );
                checks.equal("one line in the log", world.notices().len(), 1);
                rows.checked("recovery_required: polled again, told once", checks);

                world.clock.set(600);
                let lifted = brief(&d.tick().events);
                let mut checks = Checks::new();
                checks.that("an ok poll", has(&lifted, "polled x ok"));
                checks.that("lifts the skip", has(&lifted, "unskipped x"));
                checks.equal("and the telling", world.told(), vec![]);
                rows.checked("recovery_required: lifted by an ok poll", checks);
            },
        );
    }

    // A notice command that fails is not told, and the next tick sends it
    // again; the same notice told some other way is told.
    {
        let world = World::build(
            &[("x", Kind::Ready), ("y", Kind::Missing)],
            &[("implementer", &["Ada"])],
            Some("/nonexistent/notify"),
        );
        let script = Script::new(&world);
        let mut checks = Checks::new();
        drive(
            &world,
            &world.config,
            Options::default(),
            &script,
            Sleeper::new(&world),
            |d| {
                for second in [0, 1] {
                    world.clock.set(second);
                    let lines = brief(&d.tick().events);
                    checks.that(
                        &format!("tick {second}: the command could not start"),
                        has(&lines, "notice skip:y clone_missing spawn_failed"),
                    );
                    checks.equal(
                        &format!("tick {second}: nothing told"),
                        world.told(),
                        vec![],
                    );
                }
            },
        );
        let without = world.config_without_notify();
        drive(
            &world,
            &without,
            Options::default(),
            &script,
            Sleeper::new(&world),
            |d| {
                world.clock.set(2);
                let lines = brief(&d.tick().events);
                checks.that(
                    "logged instead",
                    has(&lines, "notice skip:y clone_missing logged"),
                );
                checks.equal(
                    "told once it is logged",
                    world.told(),
                    vec![("skip:y".to_owned(), "clone_missing".to_owned())],
                );
                world.clock.set(3);
                checks.equal(
                    "and not again",
                    count_of(&brief(&d.tick().events), "notice "),
                    0,
                );
            },
        );
        checks.equal("one line in the log", world.notices().len(), 1);
        rows.checked(
            "a failed notice is sent again, and told after it is sent",
            checks,
        );
    }

    // A lock whose path is removed stops `run`, before any poll: the tick ends
    // at the lock, so no survey is said, and a poll that a killed dispatcher
    // left pending is not sent again (the resend is part of the poll step).
    {
        let world = World::ready(&["x", "y"]);
        let left = RequestId::parse("01M91AM8JV71BNVYGNJHXTCAPR").unwrap();
        world
            .store
            .begin_poll(&world.url("x"), left, TestClock::at(-5))
            .unwrap();
        let script = Script::new(&world);
        let lock = world.lock_path();
        let (stop, events) = drive(
            &world,
            &world.config,
            Options::default(),
            &script,
            Sleeper::new(&world),
            |d| {
                fs::remove_file(&lock).unwrap();
                run(d, &never)
            },
        );
        let mut checks = Checks::new();
        checks.equal("it stops with LockLost", stop, StopReason::LockLost);
        checks.equal("nothing is polled", script.polled(), Vec::<String>::new());
        checks.equal(
            "the events are the start, the stop's notice and the stop",
            brief(&events),
            strings(&[
                "started dry_run=false",
                "notice dispatcher lock_lost logged",
                "stopping lock_lost",
                "stopped lock_lost invalid_path",
            ]),
        );
        checks.equal(
            "told once under the dispatcher",
            world.told(),
            vec![("dispatcher".to_owned(), "lock_lost".to_owned())],
        );
        checks.equal(
            "the pending poll is still there",
            world.store.pending_polls().unwrap(),
            vec![(world.url("x"), left, TestClock::at(-5))],
        );
        rows.checked("a lock removed before the first tick", checks);
    }

    // A store that cannot be written stops `run`; the poll that came first was
    // made, and the rest are not. A trigger refuses the write after a poll and
    // leaves every read working, so the row does not depend on when the
    // dispatcher reads.
    {
        let world = World::ready(&["x", "y"]);
        let script = Script::new(&world);
        store_connection(&world)
            .execute(
                "CREATE TRIGGER planted BEFORE INSERT ON repository_polls \
                 BEGIN SELECT RAISE(ABORT, 'planted'); END",
                [],
            )
            .unwrap();
        let (stop, events) = drive(
            &world,
            &world.config,
            Options::default(),
            &script,
            Sleeper::new(&world),
            |d| run(d, &never),
        );
        let mut checks = Checks::new();
        checks.equal("it stops with Store", stop, StopReason::Store);
        checks.equal(
            "the repositories after it are not polled",
            script.polled(),
            strings(&["x"]),
        );
        checks.that(
            "it ends with stopping and stopped",
            ends_with_stop(&events, "store", "internal_error"),
        );
        checks.equal(
            "the store, whose other tables work, has the reason",
            world
                .store
                .dispatcher_state()
                .unwrap()
                .and_then(|state| state.stop_reason),
            Some("store".to_owned()),
        );
        checks.equal(
            "told once, with one line in the log",
            (world.told(), world.notices().len()),
            (vec![("dispatcher".to_owned(), "store".to_owned())], 1),
        );
        rows.checked("a store that cannot be written", checks);
    }

    // A sink that answers an error stops `run` after its tick.
    {
        let world = World::ready(&["x", "y"]);
        let script = Script::new(&world);
        let sleeper = Sleeper::new(&world);
        let calls = sleeper.calls();
        let written = RefCell::new(0);
        let stop = drive(
            &world,
            &world.config,
            Options::default(),
            &script,
            sleeper,
            |d| {
                d.run(
                    &mut |_| {
                        *written.borrow_mut() += 1;
                        if *written.borrow() >= 2 {
                            Err(std::io::Error::other("closed"))
                        } else {
                            Ok(())
                        }
                    },
                    &never,
                )
            },
        );
        let mut checks = Checks::new();
        checks.equal("it stops with Output", stop, StopReason::Output);
        checks.equal(
            "the tick's polls were made",
            script.polled(),
            strings(&["x", "y"]),
        );
        checks.equal("no second tick, nothing waited", calls.borrow().len(), 0);
        checks.equal("the sink is not asked again", *written.borrow(), 2);
        let notices = world.notices();
        checks.equal(
            "the stop is told, though its event is not written: one line, told once",
            (
                notices.first().map(|notice| notice["reason"].clone()),
                notices.len(),
                world.told(),
            ),
            (
                Some(json!("output")),
                1,
                vec![("dispatcher".to_owned(), "output".to_owned())],
            ),
        );
        checks.equal(
            "the store has the reason",
            world
                .store
                .dispatcher_state()
                .unwrap()
                .and_then(|state| state.stop_reason),
            Some("output".to_owned()),
        );
        rows.checked("a sink that fails", checks);
    }

    // A failed `list_repositories` is an `error` event with the read's code,
    // and the tick's choices stand: nothing is said again, and when the read
    // works again nothing is said either.
    {
        let world = World::ready(&["x"]);
        let script = Script::new(&world);
        let registry = world.data().join(crate::repository::REGISTRY_FILE);
        let away = world.data().join("registry.away");
        drive(
            &world,
            &world.config,
            Options::default(),
            &script,
            Sleeper::new(&world),
            |d| {
                let first = brief(&d.tick().events);
                rows.row(
                    "the first tick chooses",
                    has(&first, &would_take(&world, "Ada", "implementer", "x")),
                );
                fs::rename(&registry, &away).unwrap();
                let code = world
                    .service
                    .list_repositories()
                    .expect_err("the registry is away")
                    .code();
                world.clock.set(1);
                let tick = d.tick();
                let mut checks = Checks::new();
                checks.equal(
                    "one event, the error with the read's code",
                    brief(&tick.events),
                    vec![format!("error - {}", code.as_str())],
                );
                checks.equal("no stop", tick.stop, None);
                rows.checked("a failed list_repositories", checks);
                fs::rename(&away, &registry).unwrap();
                world.clock.set(2);
                rows.equal(
                    "the choices stood, so nothing is said when it recovers",
                    (brief(&d.tick().events), script.polled().len()),
                    (vec![], 1),
                );
            },
        );
    }

    // A clone given grafts between two ticks is skipped before it is polled,
    // and so is one whose `url` is edited; nothing is recorded. Repaired, both
    // are lifted and polled at once, and the commit that came meanwhile is
    // recorded then.
    {
        let world = World::ready(&["x", "y"]);
        let script = Script::new(&world);
        let mut incoming = None;
        drive(
            &world,
            &world.config,
            Options::default(),
            &script,
            Sleeper::new(&world),
            |d| {
                d.tick();
                incoming = Some(world.publish("x", &[("incoming.txt", b"incoming\n")]));
                let grafts = world.clone_path("x").join(".git/info/grafts");
                fs::create_dir_all(grafts.parent().unwrap()).unwrap();
                fs::write(&grafts, format!("{}\n", incoming.unwrap())).unwrap();
                world
                    .git("y")
                    .remote_set_url("origin", "ssh://git@example.invalid/z.git")
                    .unwrap();
                world.clock.set(300);
                let lines = sorted(&d.tick().events);
                let mut checks = Checks::new();
                checks.that("x is skipped", has(&lines, "skipped x clone_changed"));
                checks.that("y is skipped", has(&lines, "skipped y clone_changed"));
                checks.equal("neither is polled", script.polled().len(), 2);
                checks.equal("nothing is recorded", count_of(&lines, "recorded "), 0);
                checks.that(
                    "the new commit is not seen",
                    !RecordsSnapshot::load(&world.store, &world.url("x"))
                        .unwrap()
                        .seen_from_remote(incoming.unwrap()),
                );
                checks.equal(
                    "each is told once",
                    world.told(),
                    vec![
                        ("skip:x".to_owned(), "clone_changed".to_owned()),
                        ("skip:y".to_owned(), "clone_changed".to_owned()),
                    ],
                );
                rows.checked("grafts and an edited url skip a clone", checks);

                fs::remove_file(&grafts).unwrap();
                world
                    .git("y")
                    .remote_set_url("origin", &url_text("y"))
                    .unwrap();
                world.clock.set(301);
                let lines = sorted(&d.tick().events);
                let mut checks = Checks::new();
                checks.that("x is lifted", has(&lines, "unskipped x"));
                checks.that("y is lifted", has(&lines, "unskipped y"));
                checks.equal("both are polled now", script.polled().len(), 4);
                checks.that("the commit is recorded", has(&lines, "recorded x 1 0 0"));
                checks.equal("the tellings end", world.told(), vec![]);
                rows.checked("a repaired clone is lifted and polled", checks);
            },
        );
    }

    // A Git error in recording is an `error` event, each time the repository
    // is polled, and the next repository is still polled and recorded.
    {
        let world = World::ready(&["x", "y"]);
        let planted = world
            .clone_path("x")
            .join(".git/refs/remotes/origin/planted");
        fs::create_dir_all(planted.parent().unwrap()).unwrap();
        fs::write(&planted, format!("{}\n", "1".repeat(40))).unwrap();
        assert!(
            matches!(
                record_fetch(
                    &world.store,
                    &world.git("x"),
                    &world.url("x"),
                    "origin",
                    "main"
                ),
                Err(ObserveError::Git(_))
            ),
            "the planted ref makes recording fail on Git"
        );
        let script = Script::new(&world);
        world.publish("y", &[("incoming.txt", b"incoming\n")]);
        drive(
            &world,
            &world.config,
            Options::default(),
            &script,
            Sleeper::new(&world),
            |d| {
                for (index, second) in [0, 300].into_iter().enumerate() {
                    world.clock.set(second);
                    let tick = d.tick();
                    let lines = brief(&tick.events);
                    let mut checks = Checks::new();
                    checks.equal("no stop", tick.stop, None);
                    checks.that("x was polled", has(&lines, "polled x ok"));
                    checks.that(
                        "its recording failed: an error event",
                        has(&lines, "error x internal_error"),
                    );
                    checks.equal("x records nothing", count_of(&lines, "recorded x "), 0);
                    checks.that("y was still polled", has(&lines, "polled y ok"));
                    if index == 0 {
                        checks.that("and recorded", has(&lines, "recorded y 1 0 0"));
                        // K-10 step 3: x is skipped for the tick, so its
                        // ticket is not chosen, and nothing is said of a skip.
                        checks.that(
                            "x's ticket is left out of the choices: y's is chosen",
                            has(&lines, &would_take(&world, "Ada", "implementer", "y")),
                        );
                        checks.that(
                            "and x's is not",
                            !has(&lines, &would_take(&world, "Ada", "implementer", "x")),
                        );
                    } else {
                        checks.equal(
                            "the choice is unchanged, so nothing is said of it",
                            count_of(&lines, "would_take ") + count_of(&lines, "idle "),
                            0,
                        );
                    }
                    checks.equal(
                        "no skip event; told only at the second poll (E-19)",
                        (count_of(&lines, "skipped "), world.told()),
                        (
                            0,
                            if index == 0 {
                                vec![]
                            } else {
                                vec![("record:x".to_owned(), "record_failed".to_owned())]
                            },
                        ),
                    );
                    rows.checked(
                        &format!("a Git error in recording, poll {}", index + 1),
                        checks,
                    );
                }
            },
        );
    }

    // A store that cannot be read while `run` works out when the next tick is
    // due stops it with `Store`, as every other store failure does (K-10 step
    // 4). A poll's answer corrupts an earlier poll's row after the tick has
    // read the polls and before `run` reads them again.
    {
        let world = World::ready(&["x", "y"]);
        let script = Script::new(&world);
        let data = world.directory.clone();
        let x = world.url("x");
        script.on_poll("y", move || {
            store_connection_at(&data)
                .execute(
                    "UPDATE repository_polls SET polled_at = 'garbage' WHERE source = ?1",
                    [x.as_str()],
                )
                .unwrap();
        });
        let sleeper = Sleeper::new(&world);
        let calls = sleeper.calls();
        let (stop, events) = drive(
            &world,
            &world.config,
            Options::default(),
            &script,
            sleeper,
            |d| run(d, &never),
        );
        let mut checks = Checks::new();
        checks.equal("it stops with Store", stop, StopReason::Store);
        checks.equal(
            "after the tick, before any wait",
            (script.polled(), calls.borrow().len()),
            (strings(&["x", "y"]), 0),
        );
        checks.that(
            "it ends with stopping and stopped",
            ends_with_stop(&events, "store", "internal_error"),
        );
        checks.equal(
            "told once",
            world.told(),
            vec![("dispatcher".to_owned(), "store".to_owned())],
        );
        rows.checked("a store that cannot be read between ticks", checks);
    }

    // How each outcome of telling the operator is said, and whether it counts
    // as told (K-12): only a notice that was sent or logged is. A pure table:
    // no dispatcher row runs a real notice command (ruling 7-6).
    for (outcome, text, told) in [
        (NoticeOutcome::Sent, "sent", true),
        (NoticeOutcome::Failed(Some(1)), "failed", false),
        (NoticeOutcome::Killed, "killed", false),
        (
            NoticeOutcome::SpawnFailed(std::io::ErrorKind::NotFound),
            "spawn_failed",
            false,
        ),
        (NoticeOutcome::Logged, "logged", true),
        (NoticeOutcome::LogFailed, "log_failed", false),
    ] {
        let result = NoticeResult::from(outcome);
        rows.equal(
            &format!("notice outcome {text}"),
            (result.as_str(), result.delivered()),
            (text, told),
        );
    }
    rows.equal(
        "a notice a dry run does not send",
        (
            NoticeResult::NotSent.as_str(),
            NoticeResult::NotSent.delivered(),
        ),
        ("not_sent", false),
    );

    // `ObserveError::Store` is a store failure (R-20), not a Git error: a
    // store that refuses what recording writes stops the dispatcher.
    {
        let world = World::ready(&["x", "y"]);
        let script = Script::new(&world);
        world.publish("x", &[("incoming.txt", b"incoming\n")]);
        store_connection(&world)
            .execute(
                "CREATE TRIGGER planted BEFORE INSERT ON seen_commits \
                 BEGIN SELECT RAISE(ABORT, 'planted'); END",
                [],
            )
            .unwrap();
        let (stop, events) = drive(
            &world,
            &world.config,
            Options::default(),
            &script,
            Sleeper::new(&world),
            |d| run(d, &never),
        );
        let lines = brief(&events);
        let mut checks = Checks::new();
        checks.equal("it stops with Store", stop, StopReason::Store);
        checks.equal("after x's poll", script.polled(), strings(&["x"]));
        checks.equal("it is not an error event", count_of(&lines, "error "), 0);
        checks.equal(
            "told once",
            world.told(),
            vec![("dispatcher".to_owned(), "store".to_owned())],
        );
        checks.that(
            "it ends with stopping and stopped",
            ends_with_stop(&events, "store", "internal_error"),
        );
        rows.checked("a store failure in recording stops with Store", checks);
    }

    // A store failure in the survey stops the dispatcher; the polls came
    // first (K-10 step 3), and the failed pass says nothing.
    {
        let world = World::ready(&["x", "y"]);
        let script = Script::new(&world);
        store_connection(&world)
            .execute(
                "UPDATE definition_approvals SET content = x'00' WHERE path = ?1",
                [WORKFLOW_PATH],
            )
            .unwrap();
        let (stop, events) = drive(
            &world,
            &world.config,
            Options::default(),
            &script,
            Sleeper::new(&world),
            |d| run(d, &never),
        );
        let lines = brief(&events);
        let mut checks = Checks::new();
        checks.equal("it stops with Store", stop, StopReason::Store);
        checks.equal("after both polls", script.polled(), strings(&["x", "y"]));
        checks.equal(
            "no skip, pause or choice is said",
            ["skipped ", "paused ", "would_take ", "idle "]
                .iter()
                .map(|prefix| count_of(&lines, prefix))
                .sum::<usize>(),
            0,
        );
        checks.equal(
            "told once",
            world.told(),
            vec![("dispatcher".to_owned(), "store".to_owned())],
        );
        rows.checked("a store failure in the survey stops with Store", checks);
    }

    // A store error inside the choice (`first_error`, ruling 4-2) stops the
    // dispatcher, and its pass is discarded.
    {
        let world = World::ready(&["x", "y"]);
        let script = Script::new(&world);
        store_connection(&world)
            .execute("DROP TABLE ticket_state", [])
            .unwrap();
        let (stop, events) = drive(
            &world,
            &world.config,
            Options::default(),
            &script,
            Sleeper::new(&world),
            |d| run(d, &never),
        );
        let lines = brief(&events);
        let mut checks = Checks::new();
        checks.equal("it stops with Store", stop, StopReason::Store);
        checks.equal("after both polls", script.polled(), strings(&["x", "y"]));
        checks.equal(
            "no choice is said",
            count_of(&lines, "would_take ") + count_of(&lines, "idle "),
            0,
        );
        checks.equal(
            "told once",
            world.told(),
            vec![("dispatcher".to_owned(), "store".to_owned())],
        );
        rows.checked("a store error in the choice stops with Store", checks);
    }
    rows.finish();
}

// -- Step 5 -----------------------------------------------------------------

const AT_TEXT: &str = "2027-01-15T08:00:00.123456789Z";

fn at_nanos() -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp_nanos(1_800_000_000_123_456_789).unwrap()
}

fn event(kind: EventKind) -> Event {
    Event {
        at: at_nanos(),
        kind,
    }
}

/// One event of each kind, and the members design Part G gives it besides
/// `event` and `at`.
fn samples() -> Vec<(&'static str, EventKind, Value)> {
    let ticket: ItemId = "01ARZ3NDEKTSV4RRFFQ69G5FD0".parse().unwrap();
    vec![
        (
            "started",
            EventKind::Started {
                pid: 4242,
                directory: "/factory".to_owned(),
                repositories: vec!["x".to_owned(), "y".to_owned()],
                workers: vec!["Ada".to_owned()],
                dry_run: false,
            },
            json!({"pid": 4242, "directory": "/factory", "repositories": ["x", "y"], "workers": ["Ada"], "dry_run": false}),
        ),
        (
            "polled",
            EventKind::Polled {
                repository: "x".to_owned(),
                code: ResultCode::Ok,
            },
            json!({"repository": "x", "code": "ok"}),
        ),
        (
            "recorded",
            EventKind::Recorded {
                repository: "x".to_owned(),
                commits: 2,
                comments: 1,
                changes: 0,
            },
            json!({"repository": "x", "commits": 2, "comments": 1, "changes": 0}),
        ),
        (
            "skipped",
            EventKind::Skipped {
                repository: "y".to_owned(),
                reason: SkipReason::CloneMissing,
            },
            json!({"repository": "y", "reason": "clone_missing"}),
        ),
        (
            "unskipped",
            EventKind::Unskipped {
                repository: "y".to_owned(),
            },
            json!({"repository": "y"}),
        ),
        (
            "paused",
            EventKind::Paused {
                agent: "reviewer".to_owned(),
                repository: "x".to_owned(),
                reason: PauseReason::AgentWaiting,
            },
            json!({"agent": "reviewer", "repository": "x", "reason": "agent_waiting"}),
        ),
        (
            "unpaused",
            EventKind::Unpaused {
                agent: "reviewer".to_owned(),
                repository: "x".to_owned(),
            },
            json!({"agent": "reviewer", "repository": "x"}),
        ),
        (
            "would_take",
            EventKind::WouldTake {
                worker: "Ada".to_owned(),
                agent: "implementer".to_owned(),
                repository: "x".to_owned(),
                ticket: ticket.clone(),
                slug: None,
                title: Some("Build it".to_owned()),
            },
            json!({"worker": "Ada", "agent": "implementer", "repository": "x", "ticket": "01ARZ3NDEKTSV4RRFFQ69G5FD0", "slug": null, "title": "Build it"}),
        ),
        (
            "idle",
            EventKind::Idle {
                worker: "Grace".to_owned(),
                agent: "reviewer".to_owned(),
                reason: IdleReason::Paused,
            },
            json!({"worker": "Grace", "agent": "reviewer", "reason": "paused"}),
        ),
        (
            "notice",
            EventKind::Notice {
                subject: "skip:y".to_owned(),
                reason: "clone_missing".to_owned(),
                outcome: NoticeResult::NotSent,
            },
            json!({"subject": "skip:y", "reason": "clone_missing", "outcome": "not_sent"}),
        ),
        (
            "error",
            EventKind::Error {
                repository: None,
                code: ResultCode::IndexUnavailable,
            },
            json!({"repository": null, "code": "index_unavailable"}),
        ),
        (
            "stopping",
            EventKind::Stopping {
                reason: StopReason::Request,
            },
            json!({"reason": "request"}),
        ),
        (
            "stopped",
            EventKind::Stopped {
                reason: StopReason::Key(ResultCode::UnlockRequired),
                code: ResultCode::UnlockRequired,
            },
            json!({"reason": "unlock_required", "code": "unlock_required"}),
        ),
        (
            "run_started",
            EventKind::RunStarted {
                worker: "Ada".to_owned(),
                agent: "implementer".to_owned(),
                repository: "x".to_owned(),
                ticket: ticket.clone(),
                run: 7,
            },
            json!({"worker": "Ada", "agent": "implementer", "repository": "x", "ticket": "01ARZ3NDEKTSV4RRFFQ69G5FD0", "run": 7}),
        ),
        (
            "run_ended",
            EventKind::RunEnded {
                worker: "Ada".to_owned(),
                run: 7,
                end: RunEnded::Exited(0),
                outcome: RunOutcome::Published,
            },
            json!({"worker": "Ada", "run": 7, "end": "exited:0", "outcome": "published"}),
        ),
        (
            "published",
            EventKind::Published {
                repository: "x".to_owned(),
                ticket: ticket.clone(),
                run: 7,
                commits: 3,
            },
            json!({"repository": "x", "ticket": "01ARZ3NDEKTSV4RRFFQ69G5FD0", "run": 7, "commits": 3}),
        ),
        (
            "flagged",
            EventKind::Flagged {
                repository: "x".to_owned(),
                ticket: ticket.clone(),
                run: 7,
                rule: "3".to_owned(),
                reason: "unknown_id".to_owned(),
            },
            json!({"repository": "x", "ticket": "01ARZ3NDEKTSV4RRFFQ69G5FD0", "run": 7, "rule": "3", "reason": "unknown_id"}),
        ),
        (
            "parked",
            EventKind::Parked {
                repository: "x".to_owned(),
                ticket: ticket.clone(),
                run: 7,
                reason: "conflict".to_owned(),
            },
            json!({"repository": "x", "ticket": "01ARZ3NDEKTSV4RRFFQ69G5FD0", "run": 7, "reason": "conflict"}),
        ),
        (
            "let_go",
            EventKind::LetGo {
                worker: "Ada".to_owned(),
                repository: "x".to_owned(),
                ticket,
            },
            json!({"worker": "Ada", "repository": "x", "ticket": "01ARZ3NDEKTSV4RRFFQ69G5FD0"}),
        ),
    ]
}

/// Reads `<at> <kind> name=value ...` back: the pairs in order, a quoted value
/// unescaped. `None` when the line is not of that form.
/// A line read back: its time, its kind and its pairs.
type ParsedLine = (String, String, Vec<(String, String)>);

fn parse_line(line: &str) -> Option<ParsedLine> {
    let mut parts = line.splitn(3, ' ');
    let at = parts.next()?.to_owned();
    let kind = parts.next()?.to_owned();
    let mut rest = parts.next().unwrap_or("").chars().peekable();
    let mut pairs = Vec::new();
    while rest.peek().is_some() {
        let mut name = String::new();
        loop {
            match rest.next()? {
                '=' => break,
                character => name.push(character),
            }
        }
        let mut value = String::new();
        if rest.peek() == Some(&'"') {
            rest.next();
            loop {
                match rest.next()? {
                    '"' => break,
                    '\\' => match rest.next()? {
                        'u' => {
                            if rest.next()? != '{' {
                                return None;
                            }
                            let mut digits = String::new();
                            loop {
                                match rest.next()? {
                                    '}' => break,
                                    digit => digits.push(digit),
                                }
                            }
                            value.push(char::from_u32(u32::from_str_radix(&digits, 16).ok()?)?);
                        }
                        escaped @ ('"' | '\\') => value.push(escaped),
                        _ => return None,
                    },
                    character => value.push(character),
                }
            }
        } else {
            while let Some(&character) = rest.peek() {
                if character == ' ' {
                    break;
                }
                value.push(character);
                rest.next();
            }
        }
        pairs.push((name, value));
        match rest.next() {
            None | Some(' ') => {}
            Some(_) => return None,
        }
    }
    Some((at, kind, pairs))
}

/// Events say something when state changes and not otherwise: the first tick
/// gives every skip, pause and choice; a second with nothing changed gives
/// none; a definition file changed at the published primary without approval
/// pauses its agent with one notice, a third tick adds nothing, and its
/// approval lifts the pause. Then what an event looks like: its JSON, its
/// line, and what is escaped in each.
#[test]
fn events_change_only_when_state_changes() {
    let mut rows = Rows::new();

    {
        let world = World::build(
            &[("x", Kind::Ready), ("y", Kind::Missing)],
            &[("implementer", &["Ada"]), ("reviewer", &["Grace"])],
            None,
        );
        let script = Script::new(&world);
        drive(
            &world,
            &world.config,
            Options::default(),
            &script,
            Sleeper::new(&world),
            |d| {
                let first = d.tick();
                let mut expected = vec![
                    "polled x ok".to_owned(),
                    "skipped y clone_missing".to_owned(),
                    would_take(&world, "Ada", "implementer", "x"),
                    "idle Grace reviewer nothing_matches".to_owned(),
                    "notice skip:y clone_missing logged".to_owned(),
                ];
                expected.sort();
                rows.equal(
                    "the first tick gives every skip and choice",
                    sorted(&first.events),
                    expected,
                );
                let notices_at = first
                    .events
                    .iter()
                    .position(|event| matches!(event.kind, EventKind::Notice { .. }));
                let skip_at = first
                    .events
                    .iter()
                    .position(|event| matches!(event.kind, EventKind::Skipped { .. }));
                rows.row(
                    "a notice comes after the skip it tells",
                    matches!((skip_at, notices_at), (Some(skip), Some(notice)) if skip < notice),
                );

                world.clock.set(1);
                rows.equal(
                    "a second tick, nothing changed, gives none",
                    (brief(&d.tick().events), world.told().len()),
                    (vec![], 1),
                );

                // The reviewer's file changes at the published primary and waits.
                let changed = format!("{AGENT}Take care.\n");
                world.publish("x", &[(&agent_path("reviewer"), changed.as_bytes())]);
                // (an earlier poll of the world's own recorded it)
                record_fetch(
                    &world.store,
                    &world.git("x"),
                    &world.url("x"),
                    "origin",
                    "main",
                )
                .unwrap();
                world.clock.set(2);
                let paused = d.tick();
                let mut expected = vec![
                    "paused reviewer x agent_waiting".to_owned(),
                    "idle Grace reviewer paused".to_owned(),
                    "notice pause:reviewer:x agent_waiting logged".to_owned(),
                ];
                expected.sort();
                rows.equal(
                    "a changed, unapproved agent file pauses it",
                    sorted(&paused.events),
                    expected,
                );
                rows.equal(
                    "and tells the operator once",
                    world.told(),
                    vec![
                        ("pause:reviewer:x".to_owned(), "agent_waiting".to_owned()),
                        ("skip:y".to_owned(), "clone_missing".to_owned()),
                    ],
                );

                world.clock.set(3);
                rows.equal(
                    "a third tick says nothing more, and the log has the two notices",
                    (brief(&d.tick().events), world.notices().len()),
                    (vec![], 2),
                );

                world.approve("x", &agent_path("reviewer"), changed.as_bytes());
                world.clock.set(4);
                let lifted = d.tick();
                let mut expected = vec![
                    "unpaused reviewer x".to_owned(),
                    "idle Grace reviewer nothing_matches".to_owned(),
                ];
                expected.sort();
                rows.equal(
                    "its approval lifts the pause",
                    sorted(&lifted.events),
                    expected,
                );
                rows.equal(
                    "and the telling ends",
                    world.told(),
                    vec![("skip:y".to_owned(), "clone_missing".to_owned())],
                );

                // A tick that polls and finds nothing new says only its poll.
                world.clock.set(300);
                rows.equal(
                    "a polling tick with nothing changed gives only its poll",
                    brief(&d.tick().events),
                    strings(&["polled x ok"]),
                );

                // A skip whose reason changes is one event, and is told again.
                fs::create_dir(world.clone_path("y")).unwrap();
                world.clock.set(301);
                rows.equal(
                    "a skip whose reason changes is one event and one notice",
                    sorted(&d.tick().events),
                    strings(&[
                        "notice skip:y not_registered logged",
                        "skipped y not_registered",
                    ]),
                );
                rows.equal(
                    "told again with the new reason, the log has three lines",
                    (world.told(), world.notices().len()),
                    (vec![("skip:y".to_owned(), "not_registered".to_owned())], 3),
                );
            },
        );

        // A second dispatcher over the same store gives every event again and
        // tells what was not told (K-12: the telling lasts across runs).
        drive(
            &world,
            &world.config,
            Options::default(),
            &script,
            Sleeper::new(&world),
            |d| {
                world.clock.set(302);
                let mut expected = vec![
                    "polled x ok".to_owned(),
                    "skipped y not_registered".to_owned(),
                    would_take(&world, "Ada", "implementer", "x"),
                    "idle Grace reviewer nothing_matches".to_owned(),
                ];
                expected.sort();
                rows.equal(
                    "a second dispatcher tells nothing already told",
                    (sorted(&d.tick().events), world.notices().len()),
                    (expected, 3),
                );
            },
        );
    }

    // What a poll fetched is what the survey reads: a changed, unapproved
    // agent file that arrives with the poll pauses its agent in the same tick.
    {
        let world = World::build(
            &[("x", Kind::Ready)],
            &[("implementer", &["Ada"]), ("reviewer", &["Grace"])],
            None,
        );
        let script = Script::new(&world);
        let clone = world.clone_path("x");
        let calls = Rc::new(std::cell::Cell::new(0));
        script.on_poll("x", move || {
            calls.set(calls.get() + 1);
            if calls.get() < 2 {
                return;
            }
            let repository = Repository::open(&clone).unwrap();
            let tip = repository
                .refname_to_id("refs/remotes/origin/main")
                .unwrap();
            let changed = format!("{AGENT}Take care.\n");
            commit_files(
                &repository,
                Some(tip),
                Some("refs/remotes/origin/main"),
                &[(&agent_path("reviewer"), changed.as_bytes())],
            );
        });
        let second = drive(
            &world,
            &world.config,
            Options::default(),
            &script,
            Sleeper::new(&world),
            |d| {
                d.tick();
                world.clock.set(300);
                sorted(&d.tick().events)
            },
        );
        let mut expected = vec![
            "polled x ok".to_owned(),
            "recorded x 1 0 0".to_owned(),
            "paused reviewer x agent_waiting".to_owned(),
            "idle Grace reviewer paused".to_owned(),
            "notice pause:reviewer:x agent_waiting logged".to_owned(),
        ];
        expected.sort();
        rows.equal(
            "an agent file the poll fetched pauses its agent in the same tick",
            second,
            expected,
        );
    }

    // `Event::to_json`: the members of Part G, one object on one line.
    for (name, kind, members) in samples() {
        let json = event(kind).to_json();
        let mut expected = members.clone();
        expected["event"] = json!(name);
        expected["at"] = json!(AT_TEXT);
        let parsed: Option<Value> = serde_json::from_str(&json).ok();
        let mut checks = Checks::new();
        checks.equal("the object", parsed, Some(expected));
        checks.that("on one line", !json.contains('\n'));
        rows.checked(&format!("to_json: {name}"), checks);
    }
    {
        let title =
            "a\u{202e}b\u{e0001}c\u{1b}d\u{2028}e\u{200b}f\u{fe0f}g\u{3164}h\u{2029}i".to_owned();
        let json = event(EventKind::WouldTake {
            worker: "Ada".to_owned(),
            agent: "implementer".to_owned(),
            repository: "x".to_owned(),
            ticket: "01ARZ3NDEKTSV4RRFFQ69G5FD0".parse().unwrap(),
            slug: None,
            title: Some(title.clone()),
        })
        .to_json();
        let mut checks = Checks::new();
        checks.that("U+202E is written \\u202e", json.contains("\\u202e"));
        checks.that(
            "U+E0001 as a surrogate pair",
            json.contains("\\udb40\\udc01"),
        );
        checks.that("ESC as \\u001b", json.contains("\\u001b"));
        checks.that("U+2028 as \\u2028", json.contains("\\u2028"));
        checks.that("U+200B as \\u200b", json.contains("\\u200b"));
        checks.that("a variation selector as \\ufe0f", json.contains("\\ufe0f"));
        checks.that("a Hangul filler as \\u3164", json.contains("\\u3164"));
        checks.that("U+2029 as \\u2029", json.contains("\\u2029"));
        checks.that(
            "no hidden character is left in it",
            !json.chars().any(|c| {
                matches!(
                    c,
                    '\u{202e}'
                        | '\u{e0001}'
                        | '\u{1b}'
                        | '\u{2028}'
                        | '\u{200b}'
                        | '\u{fe0f}'
                        | '\u{3164}'
                        | '\u{2029}'
                )
            }),
        );
        checks.equal(
            "it reads back as the title",
            serde_json::from_str::<Value>(&json)
                .ok()
                .map(|value| value["title"].clone()),
            Some(json!(title)),
        );
        rows.checked("to_json: hidden characters", checks);
    }

    // `Event::to_line`: every text value quoted and escaped, numbers bare.
    {
        let mut checks = Checks::new();
        checks.equal(
            "polled",
            event(EventKind::Polled {
                repository: "x".to_owned(),
                code: ResultCode::Ok,
            })
            .to_line(),
            format!("{AT_TEXT} polled repository=\"x\" code=\"ok\""),
        );
        checks.equal(
            "recorded: counts are not text",
            event(EventKind::Recorded {
                repository: "x".to_owned(),
                commits: 2,
                comments: 1,
                changes: 0,
            })
            .to_line(),
            format!("{AT_TEXT} recorded repository=\"x\" commits=2 comments=1 changes=0"),
        );
        checks.equal(
            "idle",
            event(EventKind::Idle {
                worker: "Ada".to_owned(),
                agent: "implementer".to_owned(),
                reason: IdleReason::Paused,
            })
            .to_line(),
            format!("{AT_TEXT} idle worker=\"Ada\" agent=\"implementer\" reason=\"paused\""),
        );
        checks.equal(
            "a quote, a backslash, ESC and U+202E are escaped",
            event(EventKind::Skipped {
                repository: "a\"b\\c\u{1b}d\u{202e}e".to_owned(),
                reason: SkipReason::CloneMissing,
            })
            .to_line(),
            format!(
                "{AT_TEXT} skipped repository=\"a\\\"b\\\\c\\u{{1b}}d\\u{{202e}}e\" reason=\"clone_missing\""
            ),
        );
        rows.checked("to_line: quoting and escapes", checks);
    }
    {
        let ticket = "01ARZ3NDEKTSV4RRFFQ69G5FD0";
        let line = event(EventKind::WouldTake {
            worker: "Ada".to_owned(),
            agent: "implementer".to_owned(),
            repository: "x".to_owned(),
            ticket: ticket.parse().unwrap(),
            slug: Some("vh-1".to_owned()),
            title: Some("x\" ticket=\"y".to_owned()),
        })
        .to_line();
        let parsed = parse_line(&line);
        let mut checks = Checks::new();
        checks.that("on one line", !line.contains('\n'));
        checks.equal(
            "the title stays inside one quoted value",
            parsed.as_ref().map(|(_, _, pairs)| {
                pairs
                    .iter()
                    .map(|(name, _)| name.as_str())
                    .collect::<Vec<_>>()
            }),
            Some(vec![
                "worker",
                "agent",
                "repository",
                "ticket",
                "slug",
                "title",
            ]),
        );
        checks.equal(
            "and reads back whole",
            parsed
                .as_ref()
                .and_then(|(_, _, pairs)| pairs.last().cloned()),
            Some(("title".to_owned(), "x\" ticket=\"y".to_owned())),
        );
        checks.equal(
            "the ticket is the real one",
            parsed
                .as_ref()
                .and_then(|(_, _, pairs)| pairs.iter().find(|pair| pair.0 == "ticket").cloned()),
            Some(("ticket".to_owned(), ticket.to_owned())),
        );
        checks.equal(
            "the time and the kind come first",
            parsed.map(|(at, kind, _)| (at, kind)),
            Some((AT_TEXT.to_owned(), "would_take".to_owned())),
        );
        rows.checked("to_line: a title cannot add a pair", checks);
    }
    {
        let line = event(EventKind::WouldTake {
            worker: "Ada".to_owned(),
            agent: "implementer".to_owned(),
            repository: "x".to_owned(),
            ticket: "01ARZ3NDEKTSV4RRFFQ69G5FD0".parse().unwrap(),
            slug: None,
            title: Some("one\ntwo\r\u{2028}three\u{e0001}\u{fe0f}\u{3164}".to_owned()),
        })
        .to_line();
        let mut checks = Checks::new();
        checks.that(
            "no line break or hidden character is left",
            !line.chars().any(|c| {
                matches!(
                    c,
                    '\n' | '\r' | '\u{2028}' | '\u{e0001}' | '\u{fe0f}' | '\u{3164}'
                )
            }),
        );
        checks.equal(
            "they read back as the title",
            parse_line(&line)
                .and_then(|(_, _, pairs)| pairs.into_iter().find(|pair| pair.0 == "title")),
            Some((
                "title".to_owned(),
                "one\ntwo\r\u{2028}three\u{e0001}\u{fe0f}\u{3164}".to_owned(),
            )),
        );
        rows.checked("to_line: breaks and hidden characters", checks);
    }

    // `to_line` writes none as bare `null` and a list as quoted items.
    {
        let mut checks = Checks::new();
        checks.equal(
            "a repository that is none",
            event(EventKind::Error {
                repository: None,
                code: ResultCode::IndexUnavailable,
            })
            .to_line(),
            format!("{AT_TEXT} error repository=null code=\"index_unavailable\""),
        );
        checks.equal(
            "a slug that is none",
            event(EventKind::WouldTake {
                worker: "Ada".to_owned(),
                agent: "implementer".to_owned(),
                repository: "x".to_owned(),
                ticket: "01ARZ3NDEKTSV4RRFFQ69G5FD0".parse().unwrap(),
                slug: None,
                title: Some("Build it".to_owned()),
            })
            .to_line(),
            format!(
                "{AT_TEXT} would_take worker=\"Ada\" agent=\"implementer\" repository=\"x\" ticket=\"01ARZ3NDEKTSV4RRFFQ69G5FD0\" slug=null title=\"Build it\""
            ),
        );
        checks.equal(
            "started: a number, text, lists and a boolean",
            event(EventKind::Started {
                pid: 4242,
                directory: "/factory".to_owned(),
                repositories: vec!["x".to_owned(), "y".to_owned()],
                workers: vec!["Ada".to_owned()],
                dry_run: false,
            })
            .to_line(),
            format!(
                "{AT_TEXT} started pid=4242 directory=\"/factory\" repositories=[\"x\",\"y\"] workers=[\"Ada\"] dry_run=false"
            ),
        );
        rows.checked("to_line: none and lists", checks);
    }

    // What each stop is called, and the code it answers with, from which the
    // command's exit status comes (ruling 7-3).
    for (reason, text, code) in [
        (StopReason::Request, "request", "ok"),
        (StopReason::Interrupt, "interrupt", "ok"),
        (
            StopReason::Key(ResultCode::UnlockRequired),
            "unlock_required",
            "unlock_required",
        ),
        (StopReason::LockLost, "lock_lost", "invalid_path"),
        (StopReason::Store, "store", "internal_error"),
        (StopReason::Output, "output", "internal_error"),
        (StopReason::DryRun, "dry_run", "ok"),
    ] {
        rows.equal(
            &format!("stop reason {text}"),
            (reason.as_str(), reason.code().as_str()),
            (text, code),
        );
    }
    rows.finish();
}

// -- Step 6 -----------------------------------------------------------------

/// A dry run polls every repository that is set up once, says what it would
/// do, tells nobody and writes no dispatcher state, and stops.
#[test]
fn a_dry_run_tells_nobody() {
    let world = World::build(
        &[
            ("x", Kind::Ready),
            ("y", Kind::Missing),
            ("z", Kind::NotSetUp),
        ],
        &[("implementer", &["Ada"])],
        None,
    );
    // Tellings an earlier run left: a dry run neither clears nor adds to them,
    // and does not tell again what is told with the same reason.
    world
        .store
        .tell("dispatcher", "unlock_required", TestClock::at(-100))
        .unwrap();
    world
        .store
        .tell("skip:y", "clone_missing", TestClock::at(-100))
        .unwrap();
    let told_before = world.told();
    // A commit its poll will have fetched.
    let fetched = world.publish("x", &[("incoming.txt", b"incoming\n")]);
    let script = Script::new(&world);
    let sleeper = Sleeper::new(&world);
    let calls = sleeper.calls();
    let options = Options {
        dry_run: true,
        ..Options::default()
    };
    let (stop, events) = drive(&world, &world.config, options, &script, sleeper, |d| {
        run(d, &never)
    });
    let lines = brief(&events);
    let mut rows = Rows::new();
    rows.equal("it stops with DryRun", stop, StopReason::DryRun);
    rows.equal(
        "it polls the repository set up, once",
        script.polled(),
        strings(&["x"]),
    );
    rows.equal(
        "and waits for nothing",
        (script.polled(), calls.borrow().len()),
        (strings(&["x"]), 0),
    );
    rows.equal(
        "it starts as a dry run",
        lines.first().cloned(),
        Some("started dry_run=true".to_owned()),
    );
    rows.row("it says what it polled", has(&lines, "polled x ok"));
    rows.row(
        "and what it skips: a missing clone and a repository not set up",
        has(&lines, "skipped y clone_missing") && has(&lines, "skipped z not_set_up"),
    );
    rows.row(
        "and what it would take",
        has(&lines, &would_take(&world, "Ada", "implementer", "x")),
    );
    rows.equal(
        "the notice it would send is an event, not sent",
        lines
            .iter()
            .filter(|line| line.starts_with("notice "))
            .cloned()
            .collect::<Vec<_>>(),
        strings(&["notice skip:z not_set_up not_sent"]),
    );
    rows.row(
        "it ends with stopping and stopped",
        ends_with_stop(&events, "dry_run", "ok"),
    );
    rows.equal(
        "it tells nobody, clears nothing, writes no notice and no dispatcher state",
        (
            has(&lines, "notice skip:z not_set_up not_sent"),
            world.told() == told_before,
            world.store.dispatcher_state().unwrap(),
            world.notices().len(),
        ),
        (true, true, None, 0),
    );
    rows.equal(
        "it records what its poll fetched",
        (
            has(&lines, "recorded x 1 0 0"),
            RecordsSnapshot::load(&world.store, &world.url("x"))
                .unwrap()
                .seen_from_remote(fetched),
            world.polls_of("x"),
            world.store.pending_polls().unwrap().len(),
        ),
        (true, true, Some((TestClock::at(0), "ok".to_owned())), 0),
    );
    rows.finish();
}

// -- Decision 16 ------------------------------------------------------------

/// A poll is recorded before it is sent and cleared once it answers (any
/// answer); a pending row left in the store is polled first, with its own
/// request ID, and then cleared; a row of a repository `factory.toml` no
/// longer lists is cleared without a poll.
#[test]
fn a_killed_poll_is_resent_at_start() {
    let world = World::ready(&["x", "y"]);
    let left = RequestId::parse("01M91AM8JV71BNVYGNJHXTCAPR").unwrap();
    let gone = RequestId::parse("01M999J875TP4688RBGRS8NT7W").unwrap();
    world
        .store
        .begin_poll(&world.url("x"), left, TestClock::at(-5))
        .unwrap();
    world
        .store
        .begin_poll(&source("gone"), gone, TestClock::at(-5))
        .unwrap();
    let script = Script::new(&world);
    script.queue("y", &[ResultCode::TransportUnavailable]);
    let (stop, _) = drive(
        &world,
        &world.config,
        Options::default(),
        &script,
        Sleeper::new(&world),
        |d| run(d, &|| true),
    );
    let requests = script.requests();
    let pending = script.0.borrow().pending.clone();
    let mut rows = Rows::new();
    rows.equal("it stops on the interrupt", stop, StopReason::Interrupt);
    rows.equal(
        "the resend comes first, then the first tick's polls",
        script.polled(),
        strings(&["x", "x", "y"]),
    );
    rows.equal(
        "the resend carries its recorded request",
        requests.first().copied(),
        Some(left),
    );
    rows.row(
        "the tick's polls have requests of their own",
        requests.len() == 3
            && requests[1] != left
            && requests[2] != left
            && requests[1] != requests[2],
    );
    rows.row(
        "the resend was pending while it was polled",
        pending
            .first()
            .is_some_and(|rows| rows.contains(&(world.url("x").as_str().to_owned(), left))),
    );
    rows.row(
        "and was cleared before the tick polled",
        pending
            .get(1)
            .is_some_and(|rows| rows.iter().all(|row| row.1 != left)),
    );
    rows.row(
        "each of the tick's polls was recorded before it was sent",
        pending
            .get(1)
            .is_some_and(|rows| rows.iter().any(|row| row.1 == requests[1]))
            && pending
                .get(2)
                .is_some_and(|rows| rows.iter().any(|row| row.1 == requests[2])),
    );
    rows.equal(
        "the listed rows are cleared, whatever the answer; the unlisted one is left",
        world
            .store
            .pending_polls()
            .unwrap()
            .into_iter()
            .map(|(source, request, _)| (source, request))
            .collect::<Vec<_>>(),
        vec![(source("gone"), gone)],
    );

    // A resend that answers a key code stops `run`: it is a poll (K-10 step
    // 4); no fresh poll follows, and the row is cleared all the same.
    {
        let world = World::ready(&["x", "y"]);
        world
            .store
            .begin_poll(&world.url("x"), left, TestClock::at(-5))
            .unwrap();
        let script = Script::new(&world);
        script.queue("x", &[ResultCode::UnlockRequired]);
        let (stop, events) = drive(
            &world,
            &world.config,
            Options::default(),
            &script,
            Sleeper::new(&world),
            |d| run(d, &never),
        );
        let mut checks = Checks::new();
        checks.equal(
            "it stops with the key code",
            stop,
            StopReason::Key(ResultCode::UnlockRequired),
        );
        checks.equal(
            "x was polled once, under the recorded request; y not at all",
            (script.polled(), script.requests()),
            (strings(&["x"]), vec![left]),
        );
        checks.equal(
            "the row is cleared",
            world.store.pending_polls().unwrap().len(),
            0,
        );
        checks.equal(
            "told once under the dispatcher",
            world.told(),
            vec![("dispatcher".to_owned(), "unlock_required".to_owned())],
        );
        checks.that(
            "it ends with stopping and stopped",
            ends_with_stop(&events, "unlock_required", "unlock_required"),
        );
        rows.checked("a resend that answers a key code stops run", checks);
    }
    rows.finish();
}

/// Plants a ref that makes recording the clone fail on Git, and says so.
fn plant_bad_ref(clone: &Path) {
    let planted = clone.join(".git/refs/remotes/origin/planted");
    fs::create_dir_all(planted.parent().unwrap()).unwrap();
    fs::write(&planted, format!("{}\n", "1".repeat(40))).unwrap();
}

fn unplant_bad_ref(clone: &Path) {
    fs::remove_file(clone.join(".git/refs/remotes/origin/planted")).unwrap();
}

/// The `record:` tellings the store holds.
fn record_told(world: &World) -> Vec<(String, String)> {
    world
        .told()
        .into_iter()
        .filter(|(subject, _)| subject.starts_with("record:"))
        .collect()
}

/// A repository whose recording fails on Git at two recordings in a row, at
/// the tick's or a run's, is told to the operator once under
/// `record:<repository>` with `record_failed`; a recording that succeeds
/// forgets it, and the count starts over (Cycle 06c, K-14 item 1, R-29).
#[test]
fn a_recording_that_fails_twice_is_told() {
    let mut rows = Rows::new();

    // The tick's own recording.
    {
        let world = World::ready(&["x", "y"]);
        let clone = world.clone_path("x");
        plant_bad_ref(&clone);
        let script = Script::new(&world);
        drive(
            &world,
            &world.config,
            Options::default(),
            &script,
            Sleeper::new(&world),
            |d| {
                // (tick at second, what to do first, `record:` tellings after,
                // the log's lines about `record:` after)
                type Row = (i64, Option<bool>, Vec<(&'static str, &'static str)>, usize);
                let table: [Row; 6] = [
                    (0, None, vec![], 0),
                    (300, None, vec![("record:x", "record_failed")], 1),
                    // Told once: a third failure says nothing more.
                    (600, None, vec![("record:x", "record_failed")], 1),
                    // A recording that succeeds forgets it.
                    (900, Some(false), vec![], 1),
                    // The count starts over: one failure is not told.
                    (1200, Some(true), vec![], 1),
                    (1500, None, vec![("record:x", "record_failed")], 2),
                ];
                for (index, (second, plant, told, logged)) in table.iter().enumerate() {
                    match plant {
                        Some(true) => plant_bad_ref(&clone),
                        Some(false) => unplant_bad_ref(&clone),
                        None => {}
                    }
                    world.clock.set(*second);
                    let tick = d.tick();
                    let mut checks = Checks::new();
                    checks.equal("no stop", tick.stop, None);
                    checks.equal(
                        "what is told under record:",
                        record_told(&world),
                        told.iter()
                            .map(|(subject, reason)| ((*subject).to_owned(), (*reason).to_owned()))
                            .collect::<Vec<_>>(),
                    );
                    checks.equal(
                        "notices logged for record_failed",
                        world
                            .notices()
                            .iter()
                            .filter(|notice| notice["reason"] == "record_failed")
                            .count(),
                        *logged,
                    );
                    checks.equal(
                        "y, whose recording is fine, is never told",
                        world
                            .told()
                            .iter()
                            .filter(|(subject, _)| subject == "record:y")
                            .count(),
                        0,
                    );
                    rows.checked(&format!("tick recording, tick {}", index + 1), checks);
                }
            },
        );
    }

    // A run's recording counts too: the tick's own poll recorded fine and the
    // run's poll, the second one, does not; the tick after, whose poll
    // fails as well, is the second in a row.
    {
        let rw = RunWorld::new(&["Ada"]);
        let clone = rw.world.clone_path("alpha");
        let wire = WireHandle::default();
        {
            let clone = clone.clone();
            wire.before_poll(2, move || plant_bad_ref(&clone));
        }
        let skew = Arc::new(SkewClock::default());
        drive_run(
            &rw,
            RunOpts::new()
                .host(HostKind::Instant)
                .wire(&wire)
                .skew(&skew),
            |d| {
                let first = d.tick();
                let mut checks = Checks::new();
                checks.equal("no stop", first.stop, None);
                checks.that("the run's poll was the second", wire.polls() >= 2);
                checks.equal("one failure is not told", record_told(&rw.world), vec![]);
                rows.checked("a run's recording, the first tick", checks);
                skew.skip(301);
                let second = d.tick();
                let mut checks = Checks::new();
                checks.equal("no stop", second.stop, None);
                checks.equal(
                    "the run's failure counted: the second is told",
                    record_told(&rw.world),
                    vec![("record:alpha".to_owned(), "record_failed".to_owned())],
                );
                rows.checked("a run's recording, the second tick", checks);
            },
        );
    }
    rows.finish();
}

/// The polls given to `Dispatcher::new` when `with_host` follows are never
/// asked, because the publisher polls; should anything ask, the answer is
/// `internal_error` and nothing is polled (design R-8).
#[test]
fn unused_polls_answer_internal_error() {
    let request = RequestId::parse("01M91AM8JV71BNVYGNJHXTCAPR").unwrap();
    assert_eq!(
        super::Unused.poll(Path::new("/nowhere"), &request),
        ResultCode::InternalError
    );
}
