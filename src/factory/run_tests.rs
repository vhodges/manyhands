//! Runs in the dispatcher's tick, and the steps before a run (K-9, K-10,
//! K-12, K-14, design Part G): `the_tick_with_runs` and `before_a_run`.
//!
//! The world is Cycle 06's [`World`] with the publication seam on: the
//! repository's SSH URL is redirected to the bare repository its clone was
//! made from, so a poll and a synchronization of the dispatcher's go through
//! the ordinary transport code and nothing reaches a network (K-1). A person
//! is a commit made straight in that bare repository, or in the clone's own
//! ticket worktree. The publisher is the real [`ServicePolls`] behind a
//! [`Wire`] that logs every call and may answer a synchronization for the
//! test, or change the world just before a call, which is how a row provokes
//! `merge_required`, `discovery_pending`, `busy`, `recovery_required`,
//! `unlock_required`, a lost lock and a ticket taken out of the queue.
//!
//! Letting go is Task 9's: where a row's run ends and its ticket is let go,
//! the row asks only whether `run::let_go` was called (the stub records it).
//! A test that checks a run's work uses the wall clock and drives `tick`
//! directly, never sleeping; only the wait's row uses a `TestClock` (R-29).
//!
//! Every table runs all its rows and fails at the end naming each row that did
//! not hold, a row that panics included, so that a run against the stubs shows
//! every row red (R-16).
//!
//! The module is Unix-only: the exchange's folders are (R-28).

#![cfg(unix)]

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use git2::{Oid, Repository, Signature, Time};
use time::OffsetDateTime;

use super::dispatcher_tests::{Kind, TestClock, World};
use super::run::{self, calls};
use super::table_tests::{Checks, Rows};
use super::worker::{FakeHarness, HarnessEnd, SlowHost, TestHost};
use super::{
    Dispatcher, DispatcherOptions, Event, EventKind, FactoryIdentity, FactoryLock, Polls,
    Publisher, RepositoryUrl, RunEnded, RunKind, RunOutcome, RunProgress, RunRequest, RunStep,
    ServicePolls, StopKind, StopReason, TickResult, WorkerHost, WorkerRun,
};
use crate::canonical::ItemId;
use crate::repository::keys::SessionCredentials;
use crate::repository::transport::local_remote::{LocalRemoteGuard, NoPassphrase, redirect};
use crate::repository::{
    CancellationToken, Clock, Mutation, MutationCall, NoProgress, OperationId, PollOnceInput,
    RefreshRepositoryRequest, RegisterSharedKeyOutcome, RegisterSharedKeyRequest, RequestId,
    SharedKeyOwnership, SystemClock,
};
use crate::results::ResultCode;

const REPOSITORY: &str = "alpha";
const AGENT: &str = "implementer";
const OTHER_QUEUE: &str = "elsewhere";

// -- the world --------------------------------------------------------------

/// A factory over one repository, `alpha`, whose clone publishes to a bare
/// repository on disk through the seam. The agent `implementer` serves it
/// with the given workers; its `take` lists queue `build`.
struct RunWorld {
    /// First: the service drops before the files it holds open are removed.
    world: World,
    bare: PathBuf,
    _pretend: Box<dyn std::any::Any>,
    /// Last, so that the seam stays on until everything else is gone.
    _seam: LocalRemoteGuard,
}

impl RunWorld {
    /// The world with each of `workers` in the agent. Its first ticket,
    /// `ticket(0)`, is on the published primary, in queue `build`, with no
    /// branch of its own.
    fn new(workers: &[&str]) -> Self {
        let mut world = World::build(&[(REPOSITORY, Kind::Ready)], &[(AGENT, workers)], None);
        // Every service of a test is told there is no agent to ask for keys.
        let throwaway =
            crate::repository::RepositoryService::open_at(&world.root.path().join("throwaway"))
                .unwrap();
        let service = std::mem::replace(&mut world.service, throwaway);
        world.service = service.with_agent_socket_for_testing(None);

        let key = world.data().join("selected-key");
        fs::write(&key, b"fixture source identity only").unwrap();
        let id = match world
            .service
            .register_shared_key(RegisterSharedKeyRequest {
                label: "fixture".into(),
                ownership: SharedKeyOwnership::Imported,
                private_key_path: key,
                public_key_path: None,
            })
            .unwrap()
        {
            RegisterSharedKeyOutcome::Registered(registration) => registration.id,
            other => panic!("the fixture's key registers: {other:?}"),
        };
        world.service.select_shared_key(id).unwrap();
        let clone = world.clone_path(REPOSITORY);
        world
            .service
            .refresh_repository(RefreshRepositoryRequest {
                root: clone.clone(),
                operation_id: OperationId::new(),
            })
            .unwrap();

        // The clone commits as the dispatcher, in its own configuration.
        let repository = Repository::open(&clone).unwrap();
        let mut config = repository.config().unwrap();
        config.set_str("user.name", super::DISPATCHER_NAME).unwrap();
        config.set_str("user.email", super::FACTORY_EMAIL).unwrap();
        config.set_bool("core.autocrlf", false).unwrap();

        let bare = world.root.path().join(format!("upstream-{REPOSITORY}.git"));
        let seam = redirect(
            &format!("ssh://git@example.invalid/{REPOSITORY}.git"),
            &bare,
        );
        Self {
            world,
            bare,
            _pretend: Box::new(crate::runtime::pretend_initialized_for_preparation()),
            _seam: seam,
        }
    }

    fn source(&self) -> RepositoryUrl {
        self.world.url(REPOSITORY)
    }

    /// The ticket on the published primary at first; `1` is a second one a
    /// person adds with [`Person::adds_ticket`].
    fn ticket(&self, index: usize) -> ItemId {
        format!("01ARZ3NDEKTSV4RRFFQ69G5FD{index}").parse().unwrap()
    }

    fn person(&self) -> Person {
        Person {
            bare: self.bare.clone(),
            clone: self.world.clone_path(REPOSITORY),
            lock: self.world.lock_path(),
        }
    }

    fn clone(&self) -> Repository {
        self.world.git(REPOSITORY)
    }

    fn bare_repository(&self) -> Repository {
        Repository::open_bare(&self.bare).unwrap()
    }

    fn bare_tip(&self, reference: &str) -> Option<Oid> {
        self.bare_repository().refname_to_id(reference).ok()
    }

    fn local_tip(&self, reference: &str) -> Option<Oid> {
        self.clone().refname_to_id(reference).ok()
    }

    /// One poll of the repository, as the dispatcher sends one: it fetches
    /// what the bare repository holds and materializes a published ticket
    /// branch as a local context.
    fn poll(&self) {
        let answer = self.world.service.execute(
            MutationCall {
                request_id: RequestId::new(),
                confirmation: None,
                mutation: Mutation::PollOnce(PollOnceInput {
                    root: self.world.clone_path(REPOSITORY),
                }),
            },
            &mut SessionCredentials::new(NoPassphrase),
            &mut NoProgress,
            &CancellationToken::new(),
        );
        assert_eq!(
            answer.code,
            ResultCode::Ok,
            "the fixture's poll: {answer:?}"
        );
    }

    /// A ticket a person published on its own branch and a poll brought in as
    /// a local context: the fixture most rows start from.
    fn with_published_branch(&self, ticket: &ItemId) -> Oid {
        let published = self
            .person()
            .pushes_ticket(ticket, "build", "Body.\n", false);
        self.poll();
        let local = self
            .local_tip(&branch_ref(ticket))
            .expect("the poll materialized the ticket's branch (fixture)");
        assert_eq!(
            local, published,
            "the local branch is the published one (fixture)"
        );
        published
    }

    /// Every run, ended or not, in run ID order.
    fn runs(&self) -> Vec<RunProgress> {
        (1..=30)
            .filter_map(|run| self.world.store.run_progress(run).unwrap())
            .collect()
    }

    fn run(&self, run: i64) -> RunProgress {
        self.world
            .store
            .run_progress(run)
            .unwrap()
            .unwrap_or_else(|| panic!("run {run} exists"))
    }

    /// A run of `worker` on `ticket`, begun as `begin` does: the ticket held
    /// for the worker, at step `holding`.
    fn seed_run(&self, worker: &str, ticket: &ItemId) -> i64 {
        self.world
            .store
            .start_run(
                &self.source(),
                ticket,
                AGENT,
                worker,
                RunKind::Run,
                OffsetDateTime::now_utc(),
            )
            .unwrap()
    }

    fn parked(&self, ticket: &ItemId) -> Option<serde_json::Value> {
        self.world
            .store
            .ticket_state(&self.source(), ticket)
            .unwrap()
            .and_then(|state| state.parked)
            .map(|text| serde_json::from_str(&text).unwrap())
    }

    fn holder(&self, ticket: &ItemId) -> Option<String> {
        self.world
            .store
            .ticket_state(&self.source(), ticket)
            .unwrap()
            .and_then(|state| state.worker)
    }

    /// The notices written so far whose reason is `reason`.
    fn notices_of(&self, reason: &str) -> usize {
        self.world
            .notices()
            .iter()
            .filter(|notice| notice["reason"] == reason)
            .count()
    }

    fn told(&self, subject: &str) -> Option<String> {
        self.world
            .told()
            .into_iter()
            .find(|(told, _)| told == subject)
            .map(|(_, reason)| reason)
    }

    /// The `run:` subject of `ticket`'s notices (K-14).
    fn run_subject(&self, ticket: &ItemId) -> String {
        format!("run:{REPOSITORY}:{ticket}")
    }
}

fn branch_ref(ticket: &ItemId) -> String {
    format!("refs/heads/manyhands/ticket/{ticket}")
}

fn ticket_file(ticket: &ItemId) -> String {
    format!(".manyhands/tickets/{ticket}/ticket.md")
}

/// A ticket's file as the fixture writes it.
fn ticket_text(ticket: &ItemId, queue: &str, body: &str, worker: Option<&str>) -> String {
    let worker = worker.map_or_else(String::new, |worker| {
        format!(
            "worker: {}\nworker_since: 2026-12-08T10:00:00Z\n",
            FactoryIdentity::worker(worker).text()
        )
    });
    format!(
        "---\nmanyhands_managed: true\nmanyhands_kind: ticket\nid: {ticket}\ntitle: Build it\n\
         type: task\nstatus: open\nqueue: {queue}\n{worker}---\n{body}"
    )
}

fn person_signature() -> Signature<'static> {
    Signature::new(
        "A Person",
        "person@example.invalid",
        &Time::new(1_700_000_200, 0),
    )
    .unwrap()
}

/// A commit on `parent` with `edits` (path and text) applied to its tree;
/// moves `reference` to it.
fn commit_on(
    repository: &Repository,
    parent: Oid,
    reference: &str,
    edits: &[(String, String)],
) -> Oid {
    let parent_commit = repository.find_commit(parent).unwrap();
    let mut index = git2::Index::new().unwrap();
    index.read_tree(&parent_commit.tree().unwrap()).unwrap();
    for (path, text) in edits {
        index
            .add(&git2::IndexEntry {
                ctime: git2::IndexTime::new(0, 0),
                mtime: git2::IndexTime::new(0, 0),
                dev: 0,
                ino: 0,
                mode: 0o100644,
                uid: 0,
                gid: 0,
                file_size: text.len() as u32,
                id: repository.blob(text.as_bytes()).unwrap(),
                flags: 0,
                flags_extended: 0,
                path: path.as_bytes().to_vec(),
            })
            .unwrap();
    }
    let tree = repository
        .find_tree(index.write_tree_to(repository).unwrap())
        .unwrap();
    let signature = person_signature();
    repository
        .commit(
            Some(reference),
            &signature,
            &signature,
            "A person's commit",
            &tree,
            &[&parent_commit],
        )
        .unwrap()
}

/// The text of `path` at `reference`, when both exist.
fn file_at(repository: &Repository, reference: &str, path: &str) -> Option<String> {
    let tip = repository.refname_to_id(reference).ok()?;
    let tree = repository.find_commit(tip).ok()?.tree().ok()?;
    let entry = tree.get_path(Path::new(path)).ok()?;
    let blob = repository.find_blob(entry.id()).ok()?;
    Some(String::from_utf8_lossy(blob.content()).into_owned())
}

/// Whether `tip` holds `ancestor` among its ancestors, itself included.
fn reaches(repository: &Repository, tip: Oid, ancestor: Oid) -> bool {
    tip == ancestor
        || repository
            .graph_descendant_of(tip, ancestor)
            .unwrap_or(false)
}

/// The commits `tip` reaches that `hidden` does not, newest first.
fn commits_beyond(repository: &Repository, tip: Oid, hidden: Oid) -> Vec<git2::Commit<'_>> {
    let mut walk = repository.revwalk().unwrap();
    walk.push(tip).unwrap();
    walk.hide(hidden).unwrap();
    walk.map(|oid| repository.find_commit(oid.unwrap()).unwrap())
        .collect()
}

/// What a person does: commits made in the bare repository the clone
/// publishes to, or in the clone's ticket worktree.
#[derive(Clone)]
struct Person {
    bare: PathBuf,
    clone: PathBuf,
    lock: PathBuf,
}

impl Person {
    fn bare(&self) -> Repository {
        Repository::open_bare(&self.bare).unwrap()
    }

    /// A commit with `edits` on `reference`'s tip, or on `main`'s when there
    /// is none.
    fn commit(&self, reference: &str, edits: &[(String, String)]) -> Oid {
        let bare = self.bare();
        let parent = bare
            .refname_to_id(reference)
            .or_else(|_| bare.refname_to_id("refs/heads/main"))
            .unwrap();
        commit_on(&bare, parent, reference, edits)
    }

    /// Publishes `ticket` on its own branch with `queue`, `body` and, when
    /// `named` is set, the worker record of `Ada`.
    fn pushes_ticket(&self, ticket: &ItemId, queue: &str, body: &str, named: bool) -> Oid {
        self.commit(
            &branch_ref(ticket),
            &[(
                ticket_file(ticket),
                ticket_text(ticket, queue, body, named.then_some("Ada")),
            )],
        )
    }

    /// A new commit on the published primary with `path` holding `text`.
    fn moves_primary(&self, path: &str, text: &str) -> Oid {
        self.commit("refs/heads/main", &[(path.to_owned(), text.to_owned())])
    }

    /// Adds a ticket in queue `build` to the published primary.
    fn adds_ticket(&self, ticket: &ItemId) -> Oid {
        self.moves_primary(
            &ticket_file(ticket),
            &ticket_text(ticket, "build", "Body.\n", None),
        )
    }

    /// Changes `ticket`'s queue on the published primary, where it has no
    /// branch of its own.
    fn takes_off_the_queue_on_primary(&self, ticket: &ItemId) -> Oid {
        self.moves_primary(
            &ticket_file(ticket),
            &ticket_text(ticket, OTHER_QUEUE, "Body.\n", None),
        )
    }

    /// A commit in the clone's own worktree of `ticket`, which the
    /// dispatcher's branch then holds beyond its published copy.
    fn commits_locally(&self, ticket: &ItemId, text: &str) -> Oid {
        let worktree = self
            .clone
            .join(".manyhands/worktrees")
            .join(ticket.to_string());
        let repository = Repository::open(&worktree).unwrap();
        fs::write(worktree.join(ticket_file(ticket)), text).unwrap();
        let mut index = repository.index().unwrap();
        index.add_path(Path::new(&ticket_file(ticket))).unwrap();
        index.write().unwrap();
        let tree = repository.find_tree(index.write_tree().unwrap()).unwrap();
        let parent = repository.head().unwrap().peel_to_commit().unwrap();
        let signature = person_signature();
        repository
            .commit(
                Some("HEAD"),
                &signature,
                &signature,
                "A person's local commit",
                &tree,
                &[&parent],
            )
            .unwrap()
    }

    /// The text of `ticket`'s file in the clone's own worktree.
    fn local_file(&self, ticket: &ItemId) -> String {
        let worktree = self
            .clone
            .join(".manyhands/worktrees")
            .join(ticket.to_string());
        fs::read_to_string(worktree.join(ticket_file(ticket))).unwrap_or_default()
    }

    /// The dispatcher's lock file is taken from under it.
    fn takes_the_lock(&self) {
        fs::remove_file(&self.lock).unwrap();
    }
}

// -- the publisher ----------------------------------------------------------

/// A call the dispatcher made through its publisher.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Sent {
    Poll { request: RequestId },
    Sync { ticket: ItemId, request: RequestId },
    Cancel { request: RequestId },
}

/// What a synchronization answers when the test says so.
enum Answer {
    /// This answer, and the call is not made.
    Instead(ResultCode),
    /// The call is made, and this answer is given in place of its own: a
    /// synchronization that published and left an index debt.
    AfterReal(ResultCode),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum When {
    Poll,
    Sync,
}

struct Hook {
    on: When,
    /// The call it comes before, counted from 1 over every call of its kind.
    nth: usize,
    effect: Box<dyn FnMut()>,
}

#[derive(Default)]
struct WireState {
    log: Vec<Sent>,
    polls: usize,
    syncs: usize,
    script: VecDeque<Answer>,
    /// The answer of every synchronization once the script is used up.
    always: Option<ResultCode>,
    hooks: Vec<Hook>,
}

/// The test's handle on what the dispatcher's publisher does.
#[derive(Clone, Default)]
struct WireHandle(Rc<RefCell<WireState>>);

impl WireHandle {
    fn answer(&self, answers: impl IntoIterator<Item = Answer>) {
        self.0.borrow_mut().script.extend(answers);
    }

    /// Every synchronization after the script is used up answers `code`,
    /// after being made.
    fn always_after_real(&self, code: ResultCode) {
        self.0.borrow_mut().always = Some(code);
    }

    /// `effect` runs just before the `nth` poll (counted from 1).
    fn before_poll(&self, nth: usize, effect: impl FnMut() + 'static) {
        self.0.borrow_mut().hooks.push(Hook {
            on: When::Poll,
            nth,
            effect: Box::new(effect),
        });
    }

    /// `effect` runs just before the `nth` synchronization (counted from 1,
    /// every send of a request counting).
    fn before_sync(&self, nth: usize, effect: impl FnMut() + 'static) {
        self.0.borrow_mut().hooks.push(Hook {
            on: When::Sync,
            nth,
            effect: Box::new(effect),
        });
    }

    fn log(&self) -> Vec<Sent> {
        self.0.borrow().log.clone()
    }

    fn syncs(&self) -> Vec<(ItemId, RequestId)> {
        self.log()
            .into_iter()
            .filter_map(|sent| match sent {
                Sent::Sync { ticket, request } => Some((ticket, request)),
                _ => None,
            })
            .collect()
    }

    /// The distinct requests the synchronizations were sent under, in order.
    fn sync_requests(&self) -> Vec<RequestId> {
        let mut seen = Vec::new();
        for (_, request) in self.syncs() {
            if !seen.contains(&request) {
                seen.push(request);
            }
        }
        seen
    }

    fn cancels(&self) -> usize {
        self.log()
            .iter()
            .filter(|sent| matches!(sent, Sent::Cancel { .. }))
            .count()
    }

    fn polls(&self) -> usize {
        self.0.borrow().polls
    }
}

/// The dispatcher's publisher: the real one, logged, scripted and hooked.
struct Wire<'a> {
    real: ServicePolls<'a, NoPassphrase>,
    state: WireHandle,
}

impl Wire<'_> {
    fn run_hooks(&self, on: When, count: usize) {
        let mut due = Vec::new();
        {
            let mut state = self.state.0.borrow_mut();
            let mut index = 0;
            while index < state.hooks.len() {
                if state.hooks[index].on == on && state.hooks[index].nth == count {
                    due.push(state.hooks.remove(index));
                } else {
                    index += 1;
                }
            }
        }
        for mut hook in due {
            (hook.effect)();
        }
    }
}

impl Polls for Wire<'_> {
    fn poll(&mut self, root: &Path, request: &RequestId) -> ResultCode {
        let count = {
            let mut state = self.state.0.borrow_mut();
            state.polls += 1;
            state.log.push(Sent::Poll { request: *request });
            state.polls
        };
        self.run_hooks(When::Poll, count);
        self.real.poll(root, request)
    }
}

impl Publisher for Wire<'_> {
    fn sync(&mut self, root: &Path, ticket: &ItemId, request: &RequestId) -> ResultCode {
        let (count, answer) = {
            let mut state = self.state.0.borrow_mut();
            state.syncs += 1;
            state.log.push(Sent::Sync {
                ticket: ticket.clone(),
                request: *request,
            });
            let answer = state
                .script
                .pop_front()
                .or_else(|| state.always.map(Answer::AfterReal));
            (state.syncs, answer)
        };
        self.run_hooks(When::Sync, count);
        match answer {
            Some(Answer::Instead(code)) => code,
            Some(Answer::AfterReal(code)) => {
                self.real.sync(root, ticket, request);
                code
            }
            None => self.real.sync(root, ticket, request),
        }
    }

    fn cancel(&mut self, request: &RequestId) -> ResultCode {
        self.state
            .0
            .borrow_mut()
            .log
            .push(Sent::Cancel { request: *request });
        self.real.cancel(request)
    }
}

/// The polls of a dispatcher that has a host: never asked, since the
/// publisher polls in their place (R-18).
struct NeverPolls;

impl Polls for NeverPolls {
    fn poll(&mut self, _: &Path, _: &RequestId) -> ResultCode {
        panic!("with a host, the publisher polls, not the Polls given to new")
    }
}

// -- the host ---------------------------------------------------------------

#[derive(Clone, Copy)]
enum HostKind {
    /// The run finishes when first asked.
    Instant,
    /// The run finishes at the second asking, for the wait.
    Slow,
    /// `start` fails.
    Refusing,
}

/// A host that fails to start, which the test hosts never do.
struct RefusingHost;

impl WorkerHost for RefusingHost {
    fn start(&mut self, _: &RunRequest) -> Result<Box<dyn WorkerRun>, super::HostFailure> {
        Err(super::HostFailure::PrepareFailed)
    }

    fn pack_out(&mut self, _: &RunRequest) -> Result<(), super::HostFailure> {
        Err(super::HostFailure::NotThisRun)
    }
}

/// Logs the requests a host is started with.
struct SpyHost {
    inner: Box<dyn WorkerHost>,
    starts: Rc<RefCell<Vec<RunRequest>>>,
}

impl WorkerHost for SpyHost {
    fn start(&mut self, run: &RunRequest) -> Result<Box<dyn WorkerRun>, super::HostFailure> {
        self.starts.borrow_mut().push(run.clone());
        self.inner.start(run)
    }

    fn pack_out(&mut self, run: &RunRequest) -> Result<(), super::HostFailure> {
        self.inner.pack_out(run)
    }
}

// -- driving ----------------------------------------------------------------

/// What a driven dispatcher is given besides the world.
struct Opts {
    host: HostKind,
    dry_run: bool,
    /// The world's `TestClock` instead of the wall clock (only the wait's row).
    test_clock: bool,
    wire: WireHandle,
    starts: Rc<RefCell<Vec<RunRequest>>>,
    /// Runs at each call of the sleeper, counted from 1.
    sleeper: Option<Box<dyn FnMut(usize)>>,
}

impl Opts {
    fn new() -> Self {
        Self {
            host: HostKind::Instant,
            dry_run: false,
            test_clock: false,
            wire: WireHandle::default(),
            starts: Rc::default(),
            sleeper: None,
        }
    }

    fn host(mut self, host: HostKind) -> Self {
        self.host = host;
        self
    }

    fn dry(mut self) -> Self {
        self.dry_run = true;
        self
    }

    fn wire(mut self, wire: &WireHandle) -> Self {
        self.wire = wire.clone();
        self
    }

    fn starts(mut self, starts: &Rc<RefCell<Vec<RunRequest>>>) -> Self {
        self.starts = starts.clone();
        self
    }
}

fn harness() -> FakeHarness {
    FakeHarness::new(|_, _| HarnessEnd::Exited(0))
}

/// Builds a dispatcher with a host over `rw` and runs `body` with it. The lock
/// is the world's, held for the whole call.
fn drive<R>(rw: &RunWorld, opts: Opts, body: impl FnOnce(&mut Dispatcher<'_>) -> R) -> R {
    let world = &rw.world;
    let lock = FactoryLock::acquire(&world.lock_path()).unwrap();
    let mut credentials = SessionCredentials::new(NoPassphrase);
    let mut wire = Wire {
        real: ServicePolls::new(&world.service, &mut credentials),
        state: opts.wire.clone(),
    };
    let inner: Box<dyn WorkerHost> = match opts.host {
        HostKind::Instant => Box::new(TestHost::new(harness())),
        HostKind::Slow => Box::new(SlowHost::new(harness())),
        HostKind::Refusing => Box::new(RefusingHost),
    };
    let mut host = SpyHost {
        inner,
        starts: opts.starts.clone(),
    };
    let mut never = NeverPolls;
    let counted = Cell::new(0usize);
    let elapsed = Cell::new(0i64);
    let mut hook = opts.sleeper;
    let test_clock = opts.test_clock;
    let moved = world.clock.clone();
    let mut sleep = move |duration: Duration| {
        counted.set(counted.get() + 1);
        if test_clock {
            elapsed.set(elapsed.get() + i64::try_from(duration.as_secs()).unwrap());
            moved.set(elapsed.get());
        }
        if let Some(hook) = hook.as_mut() {
            hook(counted.get());
        }
    };
    let clock: Arc<dyn Clock> = if opts.test_clock {
        world.clock.clone()
    } else {
        Arc::new(SystemClock)
    };
    let mut dispatcher = Dispatcher::new(
        &world.service,
        &world.store,
        DispatcherOptions {
            directory: &world.directory,
            config: &world.config,
            clock,
            started_nanos: TestClock::at(0).unix_timestamp_nanos(),
            dry_run: opts.dry_run,
            prompts: None,
        },
        Some(&lock),
        &mut never,
        &mut sleep,
    )
    .unwrap()
    .with_host(&mut host, &mut wire);
    body(&mut dispatcher)
}

/// Whether some event of `events` satisfies `matches`.
fn any_event(events: &[Event], matches: impl Fn(&EventKind) -> bool) -> bool {
    events.iter().any(|event| matches(&event.kind))
}

fn events_of(ticks: &[TickResult]) -> Vec<Event> {
    ticks.iter().flat_map(|tick| tick.events.clone()).collect()
}

/// A row of a table: it checks a world it builds itself.
type Row = fn(&mut Checks);

/// Runs a table's rows, each in its own world, naming every red row at the
/// end; a row that panics is red with its message.
fn table(rows: &[(&str, Row)]) {
    let mut report = Rows::new();
    for (label, row) in rows {
        calls::forget();
        let mut checks = Checks::new();
        if let Err(panic) = catch_unwind(AssertUnwindSafe(|| row(&mut checks))) {
            let message = panic
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| panic.downcast_ref::<&str>().map(|text| (*text).to_owned()))
                .unwrap_or_default();
            checks.that(&format!("panicked: {message}"), false);
        }
        report.checked(label, checks);
    }
    report.finish();
}

// -- the tick with runs -----------------------------------------------------

#[test]
fn the_tick_with_runs() {
    table(&[
        (
            "an owed worker_record of a run at holding is sent again before the tick's polls",
            owed_record_before_the_polls,
        ),
        (
            "an owed synchronization of a run at holding is sent again, under its request, before the tick's polls",
            owed_sync_before_the_polls,
        ),
        (
            "a run at holding is carried to running before the choice",
            a_run_at_holding_is_carried,
        ),
        (
            "a worker with an unended run makes no choice, and its ticket is chosen by no other worker, which takes the next",
            a_busy_worker_makes_no_choice,
        ),
        (
            "a dry run starts and carries nothing",
            a_dry_run_starts_nothing,
        ),
        (
            "after a taken stop request no run starts, and the unended run is still carried",
            a_stop_starts_nothing,
        ),
        (
            "with SlowHost, the wait ends at the next step after the run reports its end",
            the_wait_ends_when_a_run_does,
        ),
    ]);
}

/// A world whose ticket has a published branch, a local context, and a run of
/// Ada's at `holding` on it.
fn seeded() -> (RunWorld, ItemId, i64, Oid) {
    let rw = RunWorld::new(&["Ada"]);
    let ticket = rw.ticket(0);
    let published = rw.with_published_branch(&ticket);
    let run = rw.seed_run("Ada", &ticket);
    (rw, ticket, run, published)
}

fn owed_record_before_the_polls(checks: &mut Checks) {
    let (rw, ticket, run, _) = seeded();
    let since = OffsetDateTime::now_utc();
    rw.world
        .store
        .owe(
            run,
            super::OwedKind::WorkerRecord,
            &OperationId::new().to_string(),
            &run::worker_record_arguments(&ticket, Some(("Ada", since))),
        )
        .unwrap();
    // What the dispatcher's clone holds, and what the store says, at the
    // tick's first poll.
    let seen = Rc::new(RefCell::new(None));
    let wire = WireHandle::default();
    {
        let (person, directory, seen, ticket) = (
            rw.person(),
            rw.world.directory.clone(),
            seen.clone(),
            ticket.clone(),
        );
        wire.before_poll(1, move || {
            let paid = open_store(&directory)
                .run_progress(run)
                .unwrap()
                .map(|progress| progress.owed.iter().all(|owed| owed.paid_at.is_some()));
            *seen.borrow_mut() = Some((person.local_file(&ticket), paid));
        });
    }
    drive(&rw, Opts::new().wire(&wire), |dispatcher| {
        dispatcher.tick();
    });
    let (file, paid) = seen.borrow().clone().expect("a poll was sent");
    checks.that(
        "the record is in the ticket's file before the first poll",
        file.contains("worker: Ada <noreply@manyhands.invalid>"),
    );
    checks.equal("the write is paid before the first poll", paid, Some(true));
}

fn owed_sync_before_the_polls(checks: &mut Checks) {
    let (rw, ticket, run, _) = seeded();
    let request = RequestId::new();
    rw.world
        .store
        .owe(
            run,
            super::OwedKind::Sync,
            &request.to_string(),
            &run::sync_arguments(&ticket),
        )
        .unwrap();
    let wire = WireHandle::default();
    drive(&rw, Opts::new().wire(&wire), |dispatcher| {
        dispatcher.tick();
    });
    let log = wire.log();
    checks.equal(
        "the first call is the owed synchronization, under its own request",
        log.first().cloned(),
        Some(Sent::Sync {
            ticket: ticket.clone(),
            request,
        }),
    );
    checks.that(
        "no poll came before it",
        !matches!(log.first(), Some(Sent::Poll { .. })),
    );
    let paid = rw.run(run).owed.iter().all(|owed| owed.paid_at.is_some());
    checks.that("the synchronization is paid", paid);
}

fn a_run_at_holding_is_carried(checks: &mut Checks) {
    let (rw, ticket, run, _) = seeded();
    let starts = Rc::default();
    let ticks = drive(&rw, Opts::new().starts(&starts), |dispatcher| {
        vec![dispatcher.tick()]
    });
    checks.equal("the run's step", rw.run(run).step, RunStep::Running);
    checks.equal("the host was started once", starts.borrow().len(), 1);
    checks.equal("no other run began", rw.runs().len(), 1);
    checks.that(
        "run_started is printed",
        any_event(&events_of(&ticks), |kind| {
            matches!(kind, EventKind::RunStarted { worker, run: id, .. } if worker == "Ada" && *id == run)
        }),
    );
    checks.equal(
        "the worker holds the ticket",
        rw.holder(&ticket),
        Some("Ada".to_owned()),
    );
}

fn a_busy_worker_makes_no_choice(checks: &mut Checks) {
    let rw = RunWorld::new(&["Ada", "Grace"]);
    let (first, second) = (rw.ticket(0), rw.ticket(1));
    rw.with_published_branch(&first);
    rw.person().adds_ticket(&second);
    let ada = rw.seed_run("Ada", &first);
    drive(&rw, Opts::new(), |dispatcher| {
        dispatcher.tick();
    });
    let runs = rw.runs();
    let summary: Vec<(String, ItemId)> = runs
        .iter()
        .map(|run| (run.worker.clone(), run.ticket.clone()))
        .collect();
    checks.equal(
        "Ada's run is the first and Grace's, on the next ticket, the second",
        summary,
        vec![
            ("Ada".to_owned(), first),
            ("Grace".to_owned(), second.clone()),
        ],
    );
    checks.equal(
        "Ada's run is still hers",
        runs.first().map(|run| run.run),
        Some(ada),
    );
    checks.equal(
        "Grace holds the next ticket",
        rw.holder(&second),
        Some("Grace".to_owned()),
    );
}

fn a_dry_run_starts_nothing(checks: &mut Checks) {
    let rw = RunWorld::new(&["Ada", "Grace"]);
    let (first, second) = (rw.ticket(0), rw.ticket(1));
    rw.with_published_branch(&first);
    rw.person().adds_ticket(&second);
    let ada = rw.seed_run("Ada", &first);
    let starts = Rc::default();
    drive(&rw, Opts::new().dry().starts(&starts), |dispatcher| {
        dispatcher.tick();
    });
    checks.equal(
        "a dry tick leaves Ada's run at holding",
        rw.run(ada).step,
        RunStep::Holding,
    );
    checks.equal("and begins no run", rw.runs().len(), 1);
    checks.equal("and starts no host", starts.borrow().len(), 0);
    // What a real tick then does shows that the dry one did none of it.
    drive(&rw, Opts::new().starts(&starts), |dispatcher| {
        dispatcher.tick();
    });
    checks.equal(
        "a real tick carries Ada's run",
        rw.run(ada).step,
        RunStep::Running,
    );
    checks.equal("and begins Grace's", rw.runs().len(), 2);
}

fn a_stop_starts_nothing(checks: &mut Checks) {
    let rw = RunWorld::new(&["Ada", "Grace"]);
    let (first, second) = (rw.ticket(0), rw.ticket(1));
    rw.with_published_branch(&first);
    rw.person().adds_ticket(&second);
    let ada = rw.seed_run("Ada", &first);
    rw.world
        .store
        .request_stop(StopKind::Stop, TestClock::at(0).unix_timestamp_nanos())
        .unwrap();
    let ticks = drive(&rw, Opts::new(), |dispatcher| vec![dispatcher.tick()]);
    checks.equal(
        "the stop is taken",
        ticks[0].stop,
        Some(StopReason::Request),
    );
    checks.equal(
        "the unended run is still carried",
        rw.run(ada).step,
        RunStep::Running,
    );
    checks.equal("no run began for the free worker", rw.runs().len(), 1);
}

fn the_wait_ends_when_a_run_does(checks: &mut Checks) {
    let (rw, _, run, _) = seeded();
    let heartbeats = Rc::new(RefCell::new(Vec::new()));
    let mut opts = Opts::new().host(HostKind::Slow);
    opts.test_clock = true;
    {
        let heartbeats = heartbeats.clone();
        let directory = rw.world.directory.clone();
        let person = rw.person();
        opts.sleeper = Some(Box::new(move |count| {
            let beat = open_store(&directory)
                .dispatcher_state()
                .unwrap()
                .map(|state| state.heartbeat_at);
            heartbeats.borrow_mut().push(beat);
            if count == 3 {
                // Ends the dispatcher, so that the row finishes.
                person.takes_the_lock();
            }
        }));
    }
    let (stop, _) = drive(&rw, opts, |dispatcher| {
        let mut events = Vec::new();
        let stop = dispatcher.run(
            &mut |event| {
                events.push(event.clone());
                Ok(())
            },
            &|| false,
        );
        (stop, events)
    });
    checks.equal(
        "the dispatcher ends with the lost lock",
        stop,
        StopReason::LockLost,
    );
    checks.equal("the run started", rw.run(run).step, RunStep::Running);
    let beats = heartbeats.borrow().clone();
    // The second tick, at the second step, is the heartbeat the third step
    // finds; the first tick's heartbeat is what the first two find.
    checks.equal(
        "the next tick came at the second one-second step",
        beats.get(2).cloned().flatten(),
        Some(TestClock::at(2)),
    );
}

/// The store of the factory directory, opened again for a hook that cannot
/// borrow the world's.
fn open_store(directory: &Path) -> super::FactoryStore {
    super::FactoryStore::open_existing(directory)
        .unwrap()
        .expect("the store exists")
}

// -- before a run -----------------------------------------------------------

#[test]
fn before_a_run() {
    table(&[
        (
            "a ticket taken: the published branch and primary brought in, the record published, the refs given, the pack in, the prompt filled, run_started",
            a_ticket_taken,
        ),
        (
            "the primary moved since the branch last took it in: brought in, then published",
            the_primary_moved,
        ),
        (
            "a ticket whose file at the tip already names the worker: no record commit",
            the_file_already_names_the_worker,
        ),
        (
            "a ticket with no branch yet: taken, with a branch made for the record",
            a_ticket_with_no_branch,
        ),
        (
            "a ticket no longer a candidate after the begin poll: nothing started",
            no_longer_a_candidate_at_begin,
        ),
        (
            "a run at holding whose ticket a person took out of the queue: ended not_started, let go",
            taken_out_of_the_queue,
        ),
        (
            "a conflict bringing in: parked with reason conflict, not_started, one park notice",
            a_conflict_parks,
        ),
        (
            "merge_required once: cancelled, sent again, polled, brought in, published under a new request",
            merge_required_once,
        ),
        (
            "merge_required four times: the run waits at holding, the reservation free",
            merge_required_four_times,
        ),
        (
            "discovery_pending once: the same request is sent again, then ok",
            discovery_pending_once,
        ),
        (
            "discovery_pending at every answer: sent again within the tick, the run waits, told once at the next",
            discovery_pending_every_time,
        ),
        (
            "busy: owed, the run waits, the same request is sent again at the next tick",
            busy_waits,
        ),
        (
            "recovery_required: cancelled and sent once more, paid, the run waits, one run notice, a new request next tick",
            recovery_required_waits,
        ),
        (
            "unlock_required: the dispatcher stops, the write stays owed",
            unlock_required_stops,
        ),
        (
            "ticket_closed from the record's write: ended not_started, let go",
            the_ticket_is_closed,
        ),
        (
            "a lost lock before the publication: nothing published, the dispatcher stops",
            a_lost_lock_stops,
        ),
        (
            "a host that fails to start: failed, no_change, one run notice, the next choice may take the ticket again",
            a_host_that_fails_to_start,
        ),
    ]);
}

/// The calls through the publisher that are not polls, as a word each and the
/// number of the request it went under, counted from 1 in order of first use.
fn sends(wire: &WireHandle) -> Vec<(&'static str, usize)> {
    let requests = wire.sync_requests();
    let mut seen = requests.clone();
    wire.log()
        .into_iter()
        .filter_map(|sent| {
            let (word, request) = match sent {
                Sent::Poll { .. } => return None,
                Sent::Sync { request, .. } => ("sync", request),
                Sent::Cancel { request } => ("cancel", request),
            };
            if !seen.contains(&request) {
                seen.push(request);
            }
            Some((
                word,
                seen.iter().position(|seen| *seen == request).unwrap() + 1,
            ))
        })
        .collect()
}

fn unpaid(run: &RunProgress, kind: super::OwedKind) -> usize {
    run.owed
        .iter()
        .filter(|owed| owed.kind == kind && owed.paid_at.is_none())
        .count()
}

fn a_ticket_taken(checks: &mut Checks) {
    let rw = RunWorld::new(&["Ada"]);
    let ticket = rw.ticket(0);
    let person = rw.person();
    rw.with_published_branch(&ticket);
    // The branch was published ahead of the clone's copy, and the primary
    // moved: both are brought in.
    let ahead = person.commit(
        &branch_ref(&ticket),
        &[(
            ticket_file(&ticket),
            ticket_text(&ticket, "build", "Body.\nPublished later.\n", None),
        )],
    );
    let moved = person.moves_primary("other.txt", "other\n");
    let (wire, starts) = (WireHandle::default(), Rc::default());
    let ticks = drive(&rw, Opts::new().wire(&wire).starts(&starts), |dispatcher| {
        (0..3).map(|_| dispatcher.tick()).collect::<Vec<_>>()
    });
    let runs = rw.runs();
    checks.equal("one run", runs.len(), 1);
    let Some(run) = runs.first() else { return };
    checks.equal("it is running", run.step, RunStep::Running);
    let bare = rw.bare_repository();
    let tip = rw.bare_tip(&branch_ref(&ticket));
    checks.that(
        "the published branch holds the earlier publication and the primary",
        tip.is_some_and(|tip| reaches(&bare, tip, ahead) && reaches(&bare, tip, moved)),
    );
    checks.that(
        "and the worker record",
        file_at(&bare, &branch_ref(&ticket), &ticket_file(&ticket))
            .is_some_and(|text| text.contains("worker: Ada <noreply@manyhands.invalid>")),
    );
    checks.equal(
        "the local branch is the published one",
        rw.local_tip(&branch_ref(&ticket)),
        tip,
    );
    let given: Vec<(String, Oid)> = run.given.clone().unwrap_or_default().into_iter().collect();
    checks.equal(
        "the refs given are the published primary and branch",
        given,
        vec![
            ("refs/heads/main".to_owned(), moved),
            (branch_ref(&ticket), tip.unwrap_or_else(Oid::zero)),
        ],
    );
    let folders = rw.world.directory.join("exchange/Ada/in");
    checks.that(
        "the pack is in",
        fs::metadata(folders.join("pack")).is_ok_and(|pack| pack.len() > 0),
    );
    checks.that(
        "and the refs list the given ones",
        fs::read_to_string(folders.join("refs")).is_ok_and(|refs| {
            refs.contains(&moved.to_string()) && refs.contains(&branch_ref(&ticket))
        }),
    );
    let requests = starts.borrow().clone();
    checks.equal("the host was started once", requests.len(), 1);
    if let Some(request) = requests.first() {
        checks.equal("with the run's ID", request.run, run.run);
        checks.equal("and the worker", request.worker.clone(), "Ada".to_owned());
        checks.equal("and the ticket", request.ticket.clone(), ticket.clone());
        checks.equal(
            "and the primary's short name",
            request.primary.clone(),
            "main".to_owned(),
        );
        checks.that(
            "and the prompt filled with the ticket",
            request.prompt.contains(&ticket.to_string()) && !request.prompt.contains("{ticket}"),
        );
    }
    checks.that(
        "run_started is printed",
        any_event(&events_of(&ticks), |kind| {
            matches!(
                kind,
                EventKind::RunStarted { worker, agent, repository, ticket: id, run: number }
                    if worker == "Ada" && agent == AGENT && repository == REPOSITORY
                        && *id == ticket && *number == run.run
            )
        }),
    );
    checks.equal(
        "Ada holds the ticket",
        rw.holder(&ticket),
        Some("Ada".to_owned()),
    );
}

fn the_primary_moved(checks: &mut Checks) {
    let (rw, ticket, run, published) = seeded();
    let moved = rw.person().moves_primary("other.txt", "other\n");
    drive(&rw, Opts::new(), |dispatcher| {
        dispatcher.tick();
    });
    let bare = rw.bare_repository();
    let tip = rw.bare_tip(&branch_ref(&ticket));
    checks.that(
        "the published branch holds the new primary and its own history",
        tip.is_some_and(|tip| reaches(&bare, tip, moved) && reaches(&bare, tip, published)),
    );
    checks.equal(
        "the local branch is the published one",
        rw.local_tip(&branch_ref(&ticket)),
        tip,
    );
    checks.that(
        "every commit the dispatcher made is authored as the dispatcher",
        tip.is_some_and(|tip| {
            let made: Vec<_> = commits_beyond(&bare, tip, published)
                .into_iter()
                .filter(|commit| commit.id() != moved)
                .collect();
            !made.is_empty()
                && made
                    .iter()
                    .all(|commit| commit.author().name() == Some(super::DISPATCHER_NAME))
        }),
    );
    checks.equal("the run is running", rw.run(run).step, RunStep::Running);
}

fn the_file_already_names_the_worker(checks: &mut Checks) {
    let rw = RunWorld::new(&["Ada"]);
    let ticket = rw.ticket(0);
    let published = rw.person().pushes_ticket(&ticket, "build", "Body.\n", true);
    rw.poll();
    assert_eq!(
        rw.local_tip(&branch_ref(&ticket)),
        Some(published),
        "fixture"
    );
    let run = rw.seed_run("Ada", &ticket);
    drive(&rw, Opts::new(), |dispatcher| {
        dispatcher.tick();
    });
    checks.equal(
        "the published branch is as the person left it",
        rw.bare_tip(&branch_ref(&ticket)),
        Some(published),
    );
    checks.equal(
        "the local branch too",
        rw.local_tip(&branch_ref(&ticket)),
        Some(published),
    );
    checks.equal(
        "no worker record was owed",
        rw.run(run)
            .owed
            .iter()
            .filter(|owed| owed.kind == super::OwedKind::WorkerRecord)
            .count(),
        0,
    );
    checks.equal("the run is running", rw.run(run).step, RunStep::Running);
}

fn a_ticket_with_no_branch(checks: &mut Checks) {
    let rw = RunWorld::new(&["Ada"]);
    let ticket = rw.ticket(0);
    checks.equal(
        "the ticket has no branch to begin with",
        rw.bare_tip(&branch_ref(&ticket)),
        None,
    );
    let ticks = drive(&rw, Opts::new(), |dispatcher| {
        (0..3).map(|_| dispatcher.tick()).collect::<Vec<_>>()
    });
    let runs = rw.runs();
    checks.equal("one run", runs.len(), 1);
    checks.equal(
        "it is running",
        runs.first().map(|run| run.step),
        Some(RunStep::Running),
    );
    let bare = rw.bare_repository();
    checks.that(
        "the ticket has a local branch and a published one, with the record",
        rw.local_tip(&branch_ref(&ticket)).is_some()
            && rw.bare_tip(&branch_ref(&ticket)) == rw.local_tip(&branch_ref(&ticket))
            && file_at(&bare, &branch_ref(&ticket), &ticket_file(&ticket))
                .is_some_and(|text| text.contains("worker: Ada <noreply@manyhands.invalid>")),
    );
    checks.that(
        "run_started is printed",
        any_event(&events_of(&ticks), |kind| {
            matches!(kind, EventKind::RunStarted { .. })
        }),
    );
}

fn no_longer_a_candidate_at_begin(checks: &mut Checks) {
    let rw = RunWorld::new(&["Ada"]);
    let ticket = rw.ticket(0);
    let (wire, starts) = (WireHandle::default(), Rc::default());
    // The tick's own poll is the first; the poll that begins a run is the
    // second, and a person has taken the ticket out of the queue by then.
    {
        let person = rw.person();
        let ticket = ticket.clone();
        wire.before_poll(2, move || {
            person.takes_off_the_queue_on_primary(&ticket);
        });
    }
    drive(&rw, Opts::new().wire(&wire).starts(&starts), |dispatcher| {
        dispatcher.tick();
    });
    checks.that("the run's own poll was sent", wire.polls() >= 2);
    checks.equal("no run began", rw.runs().len(), 0);
    checks.equal("nobody holds the ticket", rw.holder(&ticket), None);
    checks.equal("no host was started", starts.borrow().len(), 0);
    checks.equal("nothing was synchronized", wire.syncs().len(), 0);
}

fn taken_out_of_the_queue(checks: &mut Checks) {
    let (rw, ticket, run, _) = seeded();
    let (wire, starts) = (WireHandle::default(), Rc::default());
    {
        let person = rw.person();
        let ticket = ticket.clone();
        wire.before_poll(1, move || {
            person.pushes_ticket(&ticket, OTHER_QUEUE, "Body.\n", false);
        });
    }
    drive(&rw, Opts::new().wire(&wire).starts(&starts), |dispatcher| {
        dispatcher.tick();
    });
    let progress = rw.run(run);
    checks.equal(
        "the run ended not_started",
        progress.ended,
        Some(RunEnded::NotStarted),
    );
    checks.that(
        "its ticket was let go",
        calls::made().contains(&calls::Call::LetGo { run }),
    );
    checks.equal("no host was started", starts.borrow().len(), 0);
    checks.equal("nothing was synchronized", wire.syncs().len(), 0);
}

fn a_conflict_parks(checks: &mut Checks) {
    let (rw, ticket, run, _) = seeded();
    let person = rw.person();
    person.commits_locally(
        &ticket,
        &ticket_text(&ticket, "build", "Words of the clone's.\n", None),
    );
    person.pushes_ticket(&ticket, "build", "Words of the remote's.\n", false);
    let (wire, starts) = (WireHandle::default(), Rc::default());
    let ticks = drive(&rw, Opts::new().wire(&wire).starts(&starts), |dispatcher| {
        vec![dispatcher.tick()]
    });
    let progress = rw.run(run);
    checks.equal(
        "the run ended not_started",
        progress.ended,
        Some(RunEnded::NotStarted),
    );
    let parked = rw.parked(&ticket);
    checks.equal(
        "the ticket is parked for the conflict",
        parked.as_ref().map(|parked| parked["reason"].clone()),
        Some(serde_json::json!("conflict")),
    );
    checks.equal(
        "by this run, at the ticket's file",
        parked
            .as_ref()
            .map(|parked| (parked["run"].clone(), parked["path"].clone())),
        Some((
            serde_json::json!(run),
            serde_json::json!(ticket_file(&ticket)),
        )),
    );
    checks.that(
        "parked is printed",
        any_event(&events_of(&ticks), |kind| {
            matches!(
                kind,
                EventKind::Parked { repository, ticket: id, run: number, reason }
                    if repository == REPOSITORY && *id == ticket && *number == run && reason == "conflict"
            )
        }),
    );
    checks.equal(
        "one park notice, for the run",
        rw.world
            .told()
            .into_iter()
            .filter(|(subject, _)| subject.starts_with("park:"))
            .collect::<Vec<_>>(),
        vec![(
            format!("park:{REPOSITORY}:{ticket}:{run}"),
            "conflict".to_owned(),
        )],
    );
    let notices = rw.world.notices();
    checks.that(
        "told with the ticket's ID and title as the index has them",
        notices.iter().any(|notice| {
            notice["reason"] == "conflict"
                && notice["ticket"] == ticket.to_string()
                && notice["title"] == "Build it"
        }),
    );
    checks.equal("nothing was published", wire.syncs().len(), 0);
    checks.equal("no host was started", starts.borrow().len(), 0);
}

fn merge_required_once(checks: &mut Checks) {
    let (rw, ticket, run, _) = seeded();
    let wire = WireHandle::default();
    let late = Rc::new(Cell::new(None));
    {
        let (person, ticket, late) = (rw.person(), ticket.clone(), late.clone());
        wire.before_sync(1, move || {
            late.set(Some(person.pushes_ticket(
                &ticket,
                "build",
                "Body.\nA late word.\n",
                false,
            )));
        });
    }
    drive(&rw, Opts::new().wire(&wire), |dispatcher| {
        dispatcher.tick();
    });
    checks.equal(
        "sent, cancelled, sent again under the same request, then a new request",
        sends(&wire),
        vec![("sync", 1), ("cancel", 1), ("sync", 1), ("sync", 2)],
    );
    let bare = rw.bare_repository();
    let tip = rw.bare_tip(&branch_ref(&ticket));
    checks.that(
        "the published branch holds the late commit and the record",
        tip.is_some_and(|tip| late.get().is_some_and(|late| reaches(&bare, tip, late)))
            && file_at(&bare, &branch_ref(&ticket), &ticket_file(&ticket))
                .is_some_and(|text| text.contains("worker: Ada <noreply@manyhands.invalid>")),
    );
    let progress = rw.run(run);
    checks.equal(
        "no synchronization is owed",
        unpaid(&progress, super::OwedKind::Sync),
        0,
    );
    checks.equal("the run is running", progress.step, RunStep::Running);
}

fn merge_required_four_times(checks: &mut Checks) {
    let (rw, ticket, run, _) = seeded();
    let wire = WireHandle::default();
    // Each request's first sending is a call that finds the branch diverged
    // from a commit a person published just before: calls 1, 3, 5 and 7.
    for (position, nth) in [1, 3, 5, 7].into_iter().enumerate() {
        let (person, ticket) = (rw.person(), ticket.clone());
        wire.before_sync(nth, move || {
            person.pushes_ticket(
                &ticket,
                "build",
                &format!("Body.\nLate word {}.\n", position + 1),
                false,
            );
        });
    }
    let after_first = drive(&rw, Opts::new().wire(&wire), |dispatcher| {
        dispatcher.tick();
        let first = (
            wire.sync_requests().len(),
            wire.cancels(),
            rw.run(run).step,
            unpaid(&rw.run(run), super::OwedKind::Sync),
        );
        dispatcher.tick();
        first
    });
    checks.equal(
        "four requests, four cancellations, the run still at holding and nothing owed",
        after_first,
        (4, 4, RunStep::Holding, 0),
    );
    checks.equal(
        "the next tick publishes under a fifth request, the reservation free",
        (wire.sync_requests().len(), rw.run(run).step),
        (5, RunStep::Running),
    );
}

fn discovery_pending_once(checks: &mut Checks) {
    let (rw, ticket, run, _) = seeded();
    let wire = WireHandle::default();
    wire.answer([Answer::AfterReal(ResultCode::DiscoveryPending)]);
    drive(&rw, Opts::new().wire(&wire), |dispatcher| {
        dispatcher.tick();
    });
    checks.equal(
        "the same request is sent again, with no cancellation",
        sends(&wire),
        vec![("sync", 1), ("sync", 1)],
    );
    checks.that(
        "the branch is published with the record",
        file_at(
            &rw.bare_repository(),
            &branch_ref(&ticket),
            &ticket_file(&ticket),
        )
        .is_some_and(|text| text.contains("worker: Ada <noreply@manyhands.invalid>")),
    );
    checks.equal("the run is running", rw.run(run).step, RunStep::Running);
    checks.equal(
        "the operator is told nothing",
        rw.told(&rw.run_subject(&ticket)),
        None,
    );
}

fn discovery_pending_every_time(checks: &mut Checks) {
    let (rw, ticket, run, _) = seeded();
    let wire = WireHandle::default();
    wire.always_after_real(ResultCode::DiscoveryPending);
    let (after_first, after_second, after_third) =
        drive(&rw, Opts::new().wire(&wire), |dispatcher| {
            dispatcher.tick();
            let first = (
                wire.syncs().len(),
                rw.run(run).step,
                rw.told(&rw.run_subject(&ticket)),
            );
            dispatcher.tick();
            let second = rw.told(&rw.run_subject(&ticket));
            dispatcher.tick();
            (first, second, rw.notices_of("discovery_pending"))
        });
    checks.that(
        "the request is sent more than once and at most four times in the tick",
        (2..=4).contains(&after_first.0),
    );
    checks.equal("the run waits at holding", after_first.1, RunStep::Holding);
    checks.equal("the operator is not told at once", after_first.2, None);
    checks.equal(
        "still so at the next tick: told once under run:",
        after_second,
        Some("discovery_pending".to_owned()),
    );
    checks.equal("and not told again at the one after", after_third, 1);
    checks.equal("one request throughout", wire.sync_requests().len(), 1);
}

fn busy_waits(checks: &mut Checks) {
    let (rw, ticket, run, _) = seeded();
    let wire = WireHandle::default();
    wire.answer([Answer::Instead(ResultCode::Busy)]);
    let after_first = drive(&rw, Opts::new().wire(&wire), |dispatcher| {
        dispatcher.tick();
        let first = (
            rw.run(run).step,
            unpaid(&rw.run(run), super::OwedKind::Sync),
            wire.cancels(),
            rw.told(&rw.run_subject(&ticket)),
        );
        dispatcher.tick();
        first
    });
    checks.equal(
        "the run waits at holding with its synchronization owed, nothing cancelled or told",
        after_first,
        (RunStep::Holding, 1, 0, None),
    );
    checks.equal(
        "the next tick sends the same request again, before it publishes",
        sends(&wire),
        vec![("sync", 1), ("sync", 1)],
    );
    checks.equal("then the run runs", rw.run(run).step, RunStep::Running);
    checks.equal(
        "nothing is owed",
        unpaid(&rw.run(run), super::OwedKind::Sync),
        0,
    );
}

fn recovery_required_waits(checks: &mut Checks) {
    let (rw, ticket, run, _) = seeded();
    let wire = WireHandle::default();
    wire.answer([
        Answer::Instead(ResultCode::RecoveryRequired),
        Answer::Instead(ResultCode::Cancelled),
    ]);
    let after_first = drive(&rw, Opts::new().wire(&wire), |dispatcher| {
        dispatcher.tick();
        let first = (
            sends(&wire),
            unpaid(&rw.run(run), super::OwedKind::Sync),
            rw.run(run).step,
            rw.told(&rw.run_subject(&ticket)),
        );
        dispatcher.tick();
        first
    });
    checks.equal(
        "sent, cancelled, sent once more, and paid",
        (after_first.0, after_first.1),
        (vec![("sync", 1), ("cancel", 1), ("sync", 1)], 0),
    );
    checks.equal("the run waits at holding", after_first.2, RunStep::Holding);
    checks.equal(
        "the operator is told once under run:, with the answer's code",
        after_first.3,
        Some("recovery_required".to_owned()),
    );
    checks.equal(
        "a new request is sent at the next tick",
        wire.sync_requests().len(),
        2,
    );
    checks.equal("and the run runs", rw.run(run).step, RunStep::Running);
    checks.equal("still told once", rw.notices_of("recovery_required"), 1);
}

fn unlock_required_stops(checks: &mut Checks) {
    let (rw, _, run, _) = seeded();
    let wire = WireHandle::default();
    wire.answer([Answer::Instead(ResultCode::UnlockRequired)]);
    let ticks = drive(&rw, Opts::new().wire(&wire), |dispatcher| {
        vec![dispatcher.tick()]
    });
    checks.equal(
        "the dispatcher stops, as for a poll",
        ticks[0].stop,
        Some(StopReason::Key(ResultCode::UnlockRequired)),
    );
    let progress = rw.run(run);
    checks.equal(
        "the synchronization stays owed",
        unpaid(&progress, super::OwedKind::Sync),
        1,
    );
    checks.equal("the run stays at holding", progress.step, RunStep::Holding);
    checks.equal("nothing is cancelled", wire.cancels(), 0);
}

fn the_ticket_is_closed(checks: &mut Checks) {
    let (rw, ticket, run, published) = seeded();
    let (wire, starts) = (WireHandle::default(), Rc::default());
    // Closed in the clone's own worktree and not published: the published
    // file still matches, so only the record's write finds it closed.
    let person = rw.person();
    let closed = person.local_file(&ticket).replacen(
        "\n---\n",
        "\nclosed_at: 2026-10-02T12:34:56Z\nclosed_by: Fixture <fixture@example.invalid>\n---\n",
        1,
    );
    person.commits_locally(&ticket, &closed);
    drive(&rw, Opts::new().wire(&wire).starts(&starts), |dispatcher| {
        dispatcher.tick();
    });
    let progress = rw.run(run);
    checks.equal(
        "the run ended not_started",
        progress.ended,
        Some(RunEnded::NotStarted),
    );
    checks.that(
        "the hold was let go",
        calls::made().contains(&calls::Call::LetGo { run }),
    );
    checks.equal(
        "nothing was published",
        rw.bare_tip(&branch_ref(&ticket)),
        Some(published),
    );
    checks.equal("no host was started", starts.borrow().len(), 0);
}

fn a_lost_lock_stops(checks: &mut Checks) {
    let (rw, ticket, run, published) = seeded();
    let wire = WireHandle::default();
    {
        let person = rw.person();
        wire.before_poll(1, move || person.takes_the_lock());
    }
    let ticks = drive(&rw, Opts::new().wire(&wire), |dispatcher| {
        vec![dispatcher.tick()]
    });
    checks.equal(
        "the dispatcher stops",
        ticks[0].stop,
        Some(StopReason::LockLost),
    );
    checks.equal("nothing was synchronized", wire.syncs().len(), 0);
    checks.equal(
        "nothing was published",
        rw.bare_tip(&branch_ref(&ticket)),
        Some(published),
    );
    checks.equal(
        "the run stays at holding",
        rw.run(run).step,
        RunStep::Holding,
    );
}

fn a_host_that_fails_to_start(checks: &mut Checks) {
    let (rw, ticket, run, _) = seeded();
    let starts = Rc::default();
    let (ended, second) = drive(
        &rw,
        Opts::new().host(HostKind::Refusing).starts(&starts),
        |dispatcher| {
            dispatcher.tick();
            let ended = rw.run(run);
            // What Task 9's letting go does to a run that ended before it
            // started: the run is over and the hold released.
            rw.world
                .store
                .advance(
                    run,
                    RunStep::Ended,
                    OffsetDateTime::now_utc(),
                    &super::StepChange::default(),
                )
                .unwrap();
            rw.world
                .store
                .update_ticket_state(&rw.source(), &ticket, &super::TicketChange::Release)
                .unwrap();
            dispatcher.tick();
            (ended, rw.runs().len())
        },
    );
    checks.equal(
        "the run failed to start, with no change",
        (ended.ended.clone(), ended.outcome),
        (
            Some(RunEnded::Failed("prepare_failed".to_owned())),
            Some(RunOutcome::NoChange),
        ),
    );
    checks.equal(
        "the host was asked to start it once",
        starts.borrow().len(),
        1,
    );
    checks.equal(
        "the operator is told once under run:, with the host's code",
        rw.told(&rw.run_subject(&ticket)),
        Some("prepare_failed".to_owned()),
    );
    checks.equal("the next tick's choice takes the ticket again", second, 2);
    checks.equal("telling nothing new", rw.notices_of("prepare_failed"), 1);
}
