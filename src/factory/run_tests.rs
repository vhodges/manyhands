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

use super::FactoryRecords;
use super::dispatcher_tests::{Kind, TestClock, World, agent_path};
use super::run::{self, calls};
use super::table_tests::{Checks, Rows};
use super::worker::{FailAt, FakeHarness, HarnessEnd, SlowHost, TestHost};
use super::{
    Dispatcher, DispatcherOptions, Event, EventKind, FactoryIdentity, FactoryLock, Polls,
    Publisher, RecordsSnapshot, RepositoryUrl, RunEnd, RunEnded, RunKind, RunOutcome, RunProgress,
    RunRequest, RunStep, ServicePolls, StopKind, StopReason, TickResult, WorkerHost, WorkerRun,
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

    /// A person's commit on the ticket's branch that adds a file of its own,
    /// which the dispatcher's merges take in cleanly.
    fn pushes_file(&self, ticket: &ItemId, path: &str, text: &str) -> Oid {
        self.commit(&branch_ref(ticket), &[(path.to_owned(), text.to_owned())])
    }

    /// The ticket's published branch is deleted.
    fn deletes_ticket_branch(&self, ticket: &ItemId) {
        self.bare()
            .find_reference(&branch_ref(ticket))
            .unwrap()
            .delete()
            .unwrap();
    }

    /// The clone's own configuration loses the identity it commits under, or
    /// has it again.
    fn changes_identity(&self, present: bool) {
        let mut config = Repository::open(&self.clone).unwrap().config().unwrap();
        if present {
            config.set_str("user.name", super::DISPATCHER_NAME).unwrap();
            config.set_str("user.email", super::FACTORY_EMAIL).unwrap();
        } else {
            config.remove("user.name").unwrap();
            config.remove("user.email").unwrap();
        }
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
    /// The answer of the nth poll (counted from 1), which is then not made.
    poll_answers: Vec<(usize, ResultCode)>,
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

    /// The `nth` poll answers `code`, without being made.
    fn answer_poll(&self, nth: usize, code: ResultCode) {
        self.0.borrow_mut().poll_answers.push((nth, code));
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
        let answered = {
            let mut state = self.state.0.borrow_mut();
            let at = state.poll_answers.iter().position(|(nth, _)| *nth == count);
            at.map(|at| state.poll_answers.remove(at).1)
        };
        answered.unwrap_or_else(|| self.real.poll(root, request))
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
    /// `start` fails.
    Refusing,
    /// The run finishes at the second asking, as a run whose host failed to
    /// prepare it: it has no `out/run`, so no guard is run for it.
    SlowFailing,
    /// The run never reports an end.
    Endless,
}

/// A run that never reports an end.
struct NeverEnds;

impl WorkerRun for NeverEnds {
    fn finished(&mut self) -> Option<RunEnd> {
        None
    }
}

/// A host whose runs never end.
struct EndlessHost;

impl WorkerHost for EndlessHost {
    fn start(&mut self, _: &RunRequest) -> Result<Box<dyn WorkerRun>, super::HostFailure> {
        Ok(Box::new(NeverEnds))
    }

    fn pack_out(&mut self, _: &RunRequest) -> Result<(), super::HostFailure> {
        Err(super::HostFailure::NotThisRun)
    }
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
        HostKind::Refusing => Box::new(RefusingHost),
        HostKind::SlowFailing => Box::new(SlowHost::new(harness()).failing_at(FailAt::Prepare)),
        HostKind::Endless => Box::new(EndlessHost),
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
        (
            "the owed library writes of every run are sent before any run's owed synchronization",
            writes_before_syncs,
        ),
        (
            "a worker idle on nothing matching lets go of its ticket, and a worker whose agent is paused keeps it",
            letting_go_is_wired,
        ),
        (
            "after a taken stop request, runs in flight finish: the dispatcher goes on, and starts nothing",
            a_stop_waits_for_runs,
        ),
        (
            "a flag the store holds is told once, in words",
            a_flag_is_told_in_words,
        ),
        (
            "after a first Ctrl-C, runs in flight finish: a later interrupted() changes nothing",
            an_interrupt_waits_for_runs,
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
    let seq = rw
        .world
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
    checks.that(
        "the owed write itself is paid",
        rw.run(run)
            .owed
            .iter()
            .any(|owed| owed.seq == seq && owed.paid_at.is_some()),
    );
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
    let request = RequestId::new();
    rw.world
        .store
        .owe(
            ada,
            super::OwedKind::Sync,
            &request.to_string(),
            &run::sync_arguments(&first),
        )
        .unwrap();
    let branch_before = rw.local_tip(&branch_ref(&first));
    let (wire, starts) = (WireHandle::default(), Rc::default());
    drive(
        &rw,
        Opts::new().dry().wire(&wire).starts(&starts),
        |dispatcher| {
            dispatcher.tick();
        },
    );
    checks.equal(
        "a dry tick leaves Ada's run at holding",
        rw.run(ada).step,
        RunStep::Holding,
    );
    checks.equal("and begins no run", rw.runs().len(), 1);
    checks.equal("and starts no host", starts.borrow().len(), 0);
    checks.that(
        "sends nothing through the publisher but polls",
        wire.log()
            .iter()
            .all(|sent| matches!(sent, Sent::Poll { .. })),
    );
    checks.equal(
        "pays nothing and owes nothing new",
        (
            rw.run(ada).owed.len(),
            unpaid(&rw.run(ada), super::OwedKind::Sync),
        ),
        (1, 1),
    );
    checks.equal(
        "and leaves the clone's ticket branch as it was",
        rw.local_tip(&branch_ref(&first)),
        branch_before,
    );
    // What a real tick then does shows that the dry one did none of it.
    let again = WireHandle::default();
    drive(
        &rw,
        Opts::new().wire(&again).starts(&starts),
        |dispatcher| {
            dispatcher.tick();
        },
    );
    checks.equal(
        "a real tick sends the owed synchronization first",
        again.log().first().cloned(),
        Some(Sent::Sync {
            ticket: first.clone(),
            request,
        }),
    );
    checks.equal("then carries Ada's run", rw.run(ada).step, RunStep::Running);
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

fn writes_before_syncs(checks: &mut Checks) {
    let rw = RunWorld::new(&["Ada", "Grace"]);
    let (first, second) = (rw.ticket(0), rw.ticket(1));
    rw.with_published_branch(&first);
    rw.with_published_branch(&second);
    let ada = rw.seed_run("Ada", &first);
    let grace = rw.seed_run("Grace", &second);
    let request = RequestId::new();
    rw.world
        .store
        .owe(
            ada,
            super::OwedKind::Sync,
            &request.to_string(),
            &run::sync_arguments(&first),
        )
        .unwrap();
    rw.world
        .store
        .owe(
            grace,
            super::OwedKind::WorkerRecord,
            &OperationId::new().to_string(),
            &run::worker_record_arguments(&second, Some(("Grace", OffsetDateTime::now_utc()))),
        )
        .unwrap();
    let seen = Rc::new(RefCell::new(None));
    let wire = WireHandle::default();
    {
        let (directory, seen) = (rw.world.directory.clone(), seen.clone());
        wire.before_sync(1, move || {
            *seen.borrow_mut() = open_store(&directory)
                .run_progress(grace)
                .unwrap()
                .map(|progress| progress.owed.iter().all(|owed| owed.paid_at.is_some()));
        });
    }
    drive(&rw, Opts::new().wire(&wire), |dispatcher| {
        dispatcher.tick();
    });
    checks.equal(
        "Grace's record is paid when Ada's synchronization is sent",
        *seen.borrow(),
        Some(true),
    );
}

fn letting_go_is_wired(checks: &mut Checks) {
    // Nothing matches: the worker holds a ticket that left the queue, and
    // lets go of it, taking nothing.
    {
        let rw = RunWorld::new(&["Ada"]);
        let ticket = rw.ticket(0);
        rw.world
            .store
            .update_ticket_state(
                &rw.source(),
                &ticket,
                &super::TicketChange::Hold {
                    worker: "Ada".to_owned(),
                    since: OffsetDateTime::now_utc(),
                },
            )
            .unwrap();
        rw.person().takes_off_the_queue_on_primary(&ticket);
        drive(&rw, Opts::new(), |dispatcher| {
            dispatcher.tick();
        });
        checks.that(
            "an idle worker lets go of the ticket it holds",
            calls::made().contains(&calls::Call::Release {
                worker: "Ada".to_owned(),
                ticket: ticket.clone(),
            }),
        );
        checks.equal("and takes nothing", rw.runs().len(), 0);
    }
    // Paused: the agent's file waits for approval; the hold is kept.
    {
        calls::forget();
        let rw = RunWorld::new(&["Ada"]);
        let ticket = rw.ticket(0);
        rw.world
            .store
            .update_ticket_state(
                &rw.source(),
                &ticket,
                &super::TicketChange::Hold {
                    worker: "Ada".to_owned(),
                    since: OffsetDateTime::now_utc(),
                },
            )
            .unwrap();
        rw.person().moves_primary(&agent_path(AGENT), AGENT_CHANGED);
        drive(&rw, Opts::new(), |dispatcher| {
            dispatcher.tick();
        });
        checks.equal(
            "a worker whose agent is paused lets go of nothing",
            calls::made(),
            Vec::new(),
        );
    }
}

/// An agent's file as a person changes it, which the factory has not
/// approved: its agent is paused for the repository.
const AGENT_CHANGED: &str =
    "---\nharness: claude\ntake:\n  - queue: [build]\n---\nWork differently on {ticket}.\n";

/// Ada's run is carried to `running` at the first tick on a host whose runs
/// never end, and `arrange` makes the stop (a stop request, or a Ctrl-C) at
/// the first step of the wait, where a person also adds a ticket Grace would
/// take. The dispatcher is driven by `run` and ended at the 700th step by a
/// lost lock. What the row sees: `run` went on past the stop (the heartbeat
/// of a tick after it), Ada's run is still at `running`, and Grace never
/// began.
fn drained(
    checks: &mut Checks,
    arrange: impl FnOnce(&RunWorld) -> (Box<dyn FnMut(usize)>, Box<dyn Fn() -> bool>),
) {
    let rw = RunWorld::new(&["Ada", "Grace"]);
    let (first, second) = (rw.ticket(0), rw.ticket(1));
    rw.with_published_branch(&first);
    let ada = rw.seed_run("Ada", &first);
    let beats = Rc::new(RefCell::new(Vec::new()));
    let mut opts = Opts::new().host(HostKind::Endless);
    opts.test_clock = true;
    let (mut staged, interrupted) = arrange(&rw);
    {
        let (beats, directory, person) = (beats.clone(), rw.world.directory.clone(), rw.person());
        opts.sleeper = Some(Box::new(move |count| {
            staged(count);
            if count == 1 {
                // A ticket Grace would take, for the tick that follows.
                person.adds_ticket(&second);
            }
            let beat = open_store(&directory)
                .dispatcher_state()
                .unwrap()
                .map(|state| state.heartbeat_at);
            beats.borrow_mut().push(beat);
            if count == 700 {
                person.takes_the_lock();
            }
        }));
    }
    let stop = drive(&rw, opts, |dispatcher| {
        dispatcher.run(&mut |_| Ok(()), &*interrupted)
    });
    checks.equal(
        "the dispatcher did not stop for the stop, with a run in flight",
        stop,
        StopReason::LockLost,
    );
    checks.equal(
        "Ada's run is still running",
        rw.run(ada).step,
        RunStep::Running,
    );
    checks.equal("Grace's run never began", rw.runs().len(), 1);
    let last = beats.borrow().last().cloned().flatten();
    checks.that(
        "a tick came after the stop",
        last.is_some_and(|beat| beat > TestClock::at(1)),
    );
}

fn a_stop_waits_for_runs(checks: &mut Checks) {
    drained(checks, |rw| {
        let directory = rw.world.directory.clone();
        (
            Box::new(move |count| {
                if count == 1 {
                    open_store(&directory)
                        .request_stop(StopKind::Stop, TestClock::at(0).unix_timestamp_nanos())
                        .unwrap();
                }
            }),
            Box::new(|| false),
        )
    });
}

fn an_interrupt_waits_for_runs(checks: &mut Checks) {
    // The first Ctrl-C is there from the first step, and stays raised.
    drained(checks, |_| (Box::new(|_| {}), Box::new(|| true)));
}

fn the_wait_ends_when_a_run_does(checks: &mut Checks) {
    let (rw, _, run, _) = seeded();
    let heartbeats = Rc::new(RefCell::new(Vec::new()));
    let starts = Rc::default();
    // The run fails to prepare, so it has no results to check: no guard runs
    // for it when a later tick takes its end.
    let mut opts = Opts::new().host(HostKind::SlowFailing).starts(&starts);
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
    checks.equal("the host was started once", starts.borrow().len(), 1);
    checks.that(
        "the run is past holding",
        rw.run(run).step != RunStep::Holding,
    );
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
            "a host that fails to start: failed, no_change, letting go, one run notice, the next choice may take the ticket again",
            a_host_that_fails_to_start,
        ),
        (
            "the lock lost during a resend: no second request, nothing owed, the dispatcher stops",
            the_lock_is_lost_between_requests,
        ),
        (
            "push_rejected: the same loop as merge_required",
            push_rejected_loops,
        ),
        (
            "ticket_closed from the publication: ended not_started, let go, no notice",
            closed_by_the_publication,
        ),
        (
            "remote_branch_deleted from the publication: parked, the hold released, one park notice",
            deleted_by_the_publication,
        ),
        (
            "the agent no longer runs here: ended not_started, let go",
            the_agent_no_longer_runs_here,
        ),
        (
            "a bring-in left by an interruption waits for a person: owed, told once, nothing new owed",
            a_bring_in_waits_for_a_person,
        ),
        (
            "the lock lost before a discovery_pending resend: the request is not sent again",
            the_lock_is_lost_before_a_resend,
        ),
        (
            "a key stop in a run's step ends the tick: nothing queued before it is told",
            a_key_stop_tells_nothing_more,
        ),
        (
            "a request is sent at most four times in a tick, the cancel's resend counted",
            a_request_is_sent_four_times_at_most,
        ),
        (
            "a failing poll at begin: nothing starts, told once under run: with the poll's code",
            a_failing_begin_poll_is_told,
        ),
        (
            "an identity required for the clone's writes: the run waits, one run notice, and runs once it is back",
            an_identity_is_required,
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
        vec![dispatcher.tick()]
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
    let person = rw.person();
    // A person's own commit in the clone: published with the rest, and not
    // recorded as the dispatcher's.
    let local = person.commits_locally(
        &ticket,
        &ticket_text(&ticket, "build", "Body.\nA local word.\n", None),
    );
    let moved = person.moves_primary("other.txt", "other\n");
    // What is recorded as the dispatcher's when the first request is sent
    // (R-27): each commit the branch holds beyond the published refs, and
    // whether it is the dispatcher's and whether it is recorded.
    let seen = Rc::new(RefCell::new(Vec::new()));
    let wire = WireHandle::default();
    {
        let (directory, clone, source, seen) = (
            rw.world.directory.clone(),
            rw.world.clone_path(REPOSITORY),
            rw.source(),
            seen.clone(),
        );
        let branch = branch_ref(&ticket);
        wire.before_sync(1, move || {
            *seen.borrow_mut() = recorded_beyond(&directory, &clone, &source, &branch);
        });
    }
    drive(&rw, Opts::new().wire(&wire), |dispatcher| {
        dispatcher.tick();
    });
    let bare = rw.bare_repository();
    let tip = rw.bare_tip(&branch_ref(&ticket));
    checks.that(
        "the published branch holds the new primary, the person's commit and its own history",
        tip.is_some_and(|tip| {
            reaches(&bare, tip, moved)
                && reaches(&bare, tip, local)
                && reaches(&bare, tip, published)
        }),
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
                .filter(|commit| commit.id() != moved && commit.id() != local)
                .collect();
            !made.is_empty()
                && made
                    .iter()
                    .all(|commit| commit.author().name() == Some(super::DISPATCHER_NAME))
        }),
    );
    let seen = seen.borrow().clone();
    checks.that(
        "before the request the dispatcher's commits are recorded as its own",
        seen.iter().any(|(factory, _)| *factory)
            && seen
                .iter()
                .filter(|(factory, _)| *factory)
                .all(|(_, recorded)| *recorded),
    );
    checks.that(
        "and the person's commit is not",
        seen.iter().any(|(factory, _)| !*factory)
            && seen
                .iter()
                .filter(|(factory, _)| !*factory)
                .all(|(_, recorded)| !*recorded),
    );
    checks.equal("the run is running", rw.run(run).step, RunStep::Running);
}

/// The commits the clone's ticket branch holds that no remote-tracking ref
/// reaches, each as whether the dispatcher authored it and whether the
/// store records it as the dispatcher's.
fn recorded_beyond(
    directory: &Path,
    clone: &Path,
    source: &RepositoryUrl,
    branch: &str,
) -> Vec<(bool, bool)> {
    let git = Repository::open(clone).unwrap();
    let mut walk = git.revwalk().unwrap();
    walk.push(git.refname_to_id(branch).unwrap()).unwrap();
    for reference in git
        .references_glob("refs/remotes/origin/*")
        .unwrap()
        .flatten()
    {
        walk.hide(reference.resolve().unwrap().target().unwrap())
            .unwrap();
    }
    let snapshot = RecordsSnapshot::load(&open_store(directory), source).unwrap();
    walk.map(|oid| {
        let oid = oid.unwrap();
        let commit = git.find_commit(oid).unwrap();
        (
            commit.author().name() == Some(super::DISPATCHER_NAME),
            snapshot.published_by_factory(oid),
        )
    })
    .collect()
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
    let ticks = drive(&rw, Opts::new(), |dispatcher| vec![dispatcher.tick()]);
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
    // Tick 1 leaves the run waiting at holding (a stopped publication); a
    // person then takes the ticket out of the queue on its branch, and tick
    // 2, on the same dispatcher, finds the repository not due: only the run's
    // own poll can show it.
    wire.answer([
        Answer::Instead(ResultCode::RecoveryRequired),
        Answer::Instead(ResultCode::Cancelled),
    ]);
    let (waiting, mark, tip_before, ticks) =
        drive(&rw, Opts::new().wire(&wire).starts(&starts), |dispatcher| {
            let first = dispatcher.tick();
            let waiting = rw.run(run).step;
            let mark = wire.log().len();
            let tip_before = rw.local_tip(&branch_ref(&ticket));
            rw.person()
                .pushes_ticket(&ticket, OTHER_QUEUE, "Body.\n", false);
            let second = dispatcher.tick();
            (waiting, mark, tip_before, vec![first, second])
        });
    checks.equal(
        "tick 1 leaves the run at holding",
        waiting,
        RunStep::Holding,
    );
    let log = wire.log();
    checks.that(
        "tick 2 polls before anything else of the run",
        matches!(log.get(mark), Some(Sent::Poll { .. })),
    );
    checks.that(
        "and sends nothing",
        !log[mark..]
            .iter()
            .any(|sent| !matches!(sent, Sent::Poll { .. })),
    );
    let progress = rw.run(run);
    checks.equal(
        "the run ended not_started",
        progress.ended,
        Some(RunEnded::NotStarted),
    );
    checks.equal(
        "with no change",
        progress.outcome,
        Some(RunOutcome::NoChange),
    );
    checks.that(
        "and goes on to letting go",
        matches!(progress.step, RunStep::LettingGo | RunStep::Ended),
    );
    checks.that(
        "its ticket was let go",
        calls::made().contains(&calls::Call::LetGo { run }),
    );
    checks.equal("no host was started", starts.borrow().len(), 0);
    checks.equal(
        "tick 2 committed nothing on the clone's ticket branch",
        rw.local_tip(&branch_ref(&ticket)),
        tip_before,
    );
    checks.that(
        "and run_started is not printed",
        !any_event(&events_of(&ticks), |kind| {
            matches!(kind, EventKind::RunStarted { .. })
        }),
    );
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
        progress.ended.clone(),
        Some(RunEnded::NotStarted),
    );
    checks.equal(
        "with outcome parked",
        progress.outcome,
        Some(RunOutcome::Parked),
    );
    checks.equal("at step ended", progress.step, RunStep::Ended);
    checks.equal(
        "no worker record was owed: the bring-in comes first",
        progress
            .owed
            .iter()
            .filter(|owed| owed.kind == super::OwedKind::WorkerRecord)
            .count(),
        0,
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
    checks.equal("its hold is released", rw.holder(&ticket), None);
    let events = events_of(&ticks);
    checks.that(
        "parked is printed",
        any_event(&events, |kind| {
            matches!(
                kind,
                EventKind::Parked { repository, ticket: id, run: number, reason }
                    if repository == REPOSITORY && *id == ticket && *number == run && reason == "conflict"
            )
        }),
    );
    checks.that(
        "and run_ended, with the end and the outcome",
        any_event(&events, |kind| {
            matches!(
                kind,
                EventKind::RunEnded { worker, run: number, end, outcome }
                    if worker == "Ada" && *number == run && *end == RunEnded::NotStarted
                        && *outcome == RunOutcome::Parked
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
            late.set(Some(person.pushes_file(
                &ticket,
                "late-1.txt",
                "A late word.\n",
            )));
        });
    }
    // When the second request is sent, the merge that brought the late commit
    // in is recorded as the dispatcher's (R-27).
    let seen = Rc::new(RefCell::new(Vec::new()));
    {
        let (directory, clone, source, seen) = (
            rw.world.directory.clone(),
            rw.world.clone_path(REPOSITORY),
            rw.source(),
            seen.clone(),
        );
        let branch = branch_ref(&ticket);
        wire.before_sync(3, move || {
            *seen.borrow_mut() = recorded_beyond(&directory, &clone, &source, &branch);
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
    let log = wire.log();
    let again = log
        .iter()
        .rposition(|sent| matches!(sent, Sent::Sync { .. }))
        .map(|last| {
            log[..last]
                .iter()
                .rposition(|sent| matches!(sent, Sent::Sync { .. }))
                .is_some_and(|before| {
                    log[before..last]
                        .iter()
                        .any(|sent| matches!(sent, Sent::Poll { .. }))
                })
        });
    checks.equal(
        "a poll came between the resend and the new request",
        again,
        Some(true),
    );
    let seen = seen.borrow().clone();
    checks.that(
        "the dispatcher's commits, the merge among them, are recorded before it",
        seen.len() >= 2 && seen.iter().all(|(factory, recorded)| *factory && *recorded),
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
            person.pushes_file(
                &ticket,
                &format!("late-{}.txt", position + 1),
                "A late word.\n",
            );
        });
    }
    let (after_first, mark) = drive(&rw, Opts::new().wire(&wire), |dispatcher| {
        dispatcher.tick();
        let first = (
            wire.sync_requests().len(),
            wire.cancels(),
            rw.run(run).step,
            unpaid(&rw.run(run), super::OwedKind::Sync),
        );
        let mark = wire.log().len();
        dispatcher.tick();
        (first, mark)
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
    let log = wire.log();
    let first_sync = log[mark..]
        .iter()
        .position(|sent| matches!(sent, Sent::Sync { .. }));
    checks.that(
        "and a poll came before the fifth request",
        first_sync.is_some_and(|at| {
            log[mark..mark + at]
                .iter()
                .any(|sent| matches!(sent, Sent::Poll { .. }))
        }),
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
    let seen = drive(&rw, Opts::new().wire(&wire), |dispatcher| {
        let mut seen = Vec::new();
        for _ in 0..3 {
            let before = wire.syncs().len();
            dispatcher.tick();
            seen.push((
                wire.syncs().len() - before,
                rw.run(run).step,
                rw.told(&rw.run_subject(&ticket)),
                rw.notices_of("discovery_pending"),
            ));
        }
        seen
    });
    // Ruling 8-8: a request is sent at most four times in a tick, the resend
    // of an owed one included.
    checks.equal(
        "tick 1: four sendings, the run waits, nobody is told",
        seen[0].clone(),
        (4, RunStep::Holding, None, 0),
    );
    checks.equal(
        "tick 2: four sendings, still waiting, told once under run:",
        seen[1].clone(),
        (4, RunStep::Holding, Some("discovery_pending".to_owned()), 1),
    );
    checks.equal(
        "tick 3: four sendings, still waiting, not told again",
        seen[2].clone(),
        (4, RunStep::Holding, Some("discovery_pending".to_owned()), 1),
    );
    checks.equal("one request throughout", wire.sync_requests().len(), 1);
}

fn busy_waits(checks: &mut Checks) {
    let (rw, ticket, run, _) = seeded();
    let wire = WireHandle::default();
    wire.answer([Answer::Instead(ResultCode::Busy)]);
    let (after_first, mark) = drive(&rw, Opts::new().wire(&wire), |dispatcher| {
        dispatcher.tick();
        let first = (
            rw.run(run).step,
            unpaid(&rw.run(run), super::OwedKind::Sync),
            wire.cancels(),
            rw.told(&rw.run_subject(&ticket)),
        );
        let mark = wire.log().len();
        dispatcher.tick();
        (first, mark)
    });
    checks.equal(
        "the run waits at holding with its synchronization owed, nothing cancelled or told",
        after_first,
        (RunStep::Holding, 1, 0, None),
    );
    checks.equal(
        "the next tick sends the same request again and nothing more: the branch holds nothing new (ruling 8-7)",
        sends(&wire),
        vec![("sync", 1), ("sync", 1)],
    );
    let log = wire.log();
    checks.that(
        "and the resend is the first call of the tick, before any poll",
        matches!(
            (log.get(mark), !log.is_empty()),
            (Some(Sent::Sync { .. }), true)
        ),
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
    checks.that(
        "with the ticket's ID and title as the index has them",
        rw.world.notices().iter().any(|notice| {
            notice["reason"] == "recovery_required"
                && notice["ticket"] == ticket.to_string()
                && notice["title"] == "Build it"
        }),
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
    let rw = RunWorld::new(&["Ada", "Grace"]);
    let (first, second) = (rw.ticket(0), rw.ticket(1));
    rw.with_published_branch(&first);
    rw.person().adds_ticket(&second);
    let run = rw.seed_run("Ada", &first);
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
    checks.equal(
        "no run begins after the stop (ruling 8-11)",
        rw.runs().len(),
        1,
    );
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
    let ticks = drive(&rw, Opts::new().wire(&wire).starts(&starts), |dispatcher| {
        vec![dispatcher.tick()]
    });
    let progress = rw.run(run);
    checks.equal(
        "the run ended not_started",
        progress.ended.clone(),
        Some(RunEnded::NotStarted),
    );
    checks.equal(
        "with no change",
        progress.outcome,
        Some(RunOutcome::NoChange),
    );
    checks.that(
        "and goes on to letting go",
        matches!(progress.step, RunStep::LettingGo | RunStep::Ended),
    );
    checks.that(
        "the owed record is paid",
        progress
            .owed
            .iter()
            .filter(|owed| owed.kind == super::OwedKind::WorkerRecord)
            .count()
            == 1
            && unpaid(&progress, super::OwedKind::WorkerRecord) == 0,
    );
    checks.that(
        "the hold was let go",
        calls::made().contains(&calls::Call::LetGo { run }),
    );
    checks.equal(
        "the operator is told nothing",
        rw.told(&rw.run_subject(&ticket)),
        None,
    );
    checks.equal(
        "nothing was published",
        rw.bare_tip(&branch_ref(&ticket)),
        Some(published),
    );
    checks.equal("no host was started", starts.borrow().len(), 0);
    checks.that(
        "and run_started is not printed",
        !any_event(&events_of(&ticks), |kind| {
            matches!(kind, EventKind::RunStarted { .. })
        }),
    );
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
    let (ended, held, ticks, second, asked) = drive(
        &rw,
        Opts::new().host(HostKind::Refusing).starts(&starts),
        |dispatcher| {
            let first = dispatcher.tick();
            let ended = rw.run(run);
            let held = rw.holder(&ticket);
            let asked = starts.borrow().len();
            // What Task 9's letting go does to a run that ended before it
            // started: the run is over. The ticket still matches its agent,
            // so its worker keeps the hold, and its next choice is the ticket.
            rw.world
                .store
                .advance(
                    run,
                    RunStep::Ended,
                    OffsetDateTime::now_utc(),
                    &super::StepChange::default(),
                )
                .unwrap();
            dispatcher.tick();
            (ended, held, vec![first], rw.runs().len(), asked)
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
    checks.equal("and went on to letting go", ended.step, RunStep::LettingGo);
    checks.that(
        "which was called",
        calls::made().contains(&calls::Call::LetGo { run }),
    );
    checks.equal("Ada still holds the ticket", held, Some("Ada".to_owned()));
    checks.that(
        "run_started is not printed for it",
        !any_event(&events_of(&ticks), |kind| {
            matches!(kind, EventKind::RunStarted { .. })
        }),
    );
    checks.equal("the host was asked to start it once", asked, 1);
    checks.equal(
        "the operator is told once under run:, with the host's code",
        rw.told(&rw.run_subject(&ticket)),
        Some("prepare_failed".to_owned()),
    );
    checks.equal("the next tick's choice takes the ticket again", second, 2);
    checks.equal("telling nothing new", rw.notices_of("prepare_failed"), 1);
}

fn the_lock_is_lost_between_requests(checks: &mut Checks) {
    let (rw, ticket, run, _) = seeded();
    let wire = WireHandle::default();
    let late = Rc::new(Cell::new(None));
    {
        let (person, ticket, late) = (rw.person(), ticket.clone(), late.clone());
        wire.before_sync(1, move || {
            late.set(Some(person.pushes_file(
                &ticket,
                "late-1.txt",
                "A late word.\n",
            )));
        });
    }
    // The resend of the first request, after the cancellation, is the second
    // call: the lock is taken while it is made.
    {
        let person = rw.person();
        wire.before_sync(2, move || person.takes_the_lock());
    }
    let starts = Rc::default();
    let ticks = drive(&rw, Opts::new().wire(&wire).starts(&starts), |dispatcher| {
        vec![dispatcher.tick()]
    });
    checks.equal(
        "the dispatcher stops",
        ticks[0].stop,
        Some(StopReason::LockLost),
    );
    checks.equal(
        "no second request is sent",
        sends(&wire),
        vec![("sync", 1), ("cancel", 1), ("sync", 1)],
    );
    let progress = rw.run(run);
    checks.equal(
        "nothing is owed",
        unpaid(&progress, super::OwedKind::Sync),
        0,
    );
    let bare = rw.bare_repository();
    checks.that(
        "the published branch holds the late commit and not the record",
        rw.bare_tip(&branch_ref(&ticket))
            .is_some_and(|tip| late.get().is_some_and(|late| reaches(&bare, tip, late)))
            && !file_at(&bare, &branch_ref(&ticket), &ticket_file(&ticket))
                .is_some_and(|text| text.contains("worker:")),
    );
    checks.equal("the run stays at holding", progress.step, RunStep::Holding);
    checks.equal("no host was started", starts.borrow().len(), 0);
}

fn push_rejected_loops(checks: &mut Checks) {
    let (rw, ticket, run, _) = seeded();
    let wire = WireHandle::default();
    wire.answer([
        Answer::Instead(ResultCode::PushRejected),
        Answer::Instead(ResultCode::Cancelled),
    ]);
    drive(&rw, Opts::new().wire(&wire), |dispatcher| {
        dispatcher.tick();
    });
    checks.equal(
        "sent, cancelled, sent again, then a new request",
        sends(&wire),
        vec![("sync", 1), ("cancel", 1), ("sync", 1), ("sync", 2)],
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
}

fn closed_by_the_publication(checks: &mut Checks) {
    let (rw, ticket, run, _) = seeded();
    let (wire, starts) = (WireHandle::default(), Rc::default());
    wire.answer([
        Answer::Instead(ResultCode::TicketClosed),
        Answer::Instead(ResultCode::Cancelled),
    ]);
    drive(&rw, Opts::new().wire(&wire).starts(&starts), |dispatcher| {
        dispatcher.tick();
    });
    checks.equal(
        "sent, cancelled, sent once more",
        sends(&wire),
        vec![("sync", 1), ("cancel", 1), ("sync", 1)],
    );
    let progress = rw.run(run);
    checks.equal(
        "the synchronization is paid",
        unpaid(&progress, super::OwedKind::Sync),
        0,
    );
    checks.equal(
        "the run ended not_started",
        progress.ended.clone(),
        Some(RunEnded::NotStarted),
    );
    checks.equal(
        "with no change",
        progress.outcome,
        Some(RunOutcome::NoChange),
    );
    checks.that(
        "its ticket was let go",
        calls::made().contains(&calls::Call::LetGo { run }),
    );
    checks.equal(
        "the operator is told nothing",
        rw.told(&rw.run_subject(&ticket)),
        None,
    );
    checks.equal("no host was started", starts.borrow().len(), 0);
}

fn deleted_by_the_publication(checks: &mut Checks) {
    let (rw, ticket, run, _) = seeded();
    let (wire, starts) = (WireHandle::default(), Rc::default());
    {
        let (person, ticket) = (rw.person(), ticket.clone());
        wire.before_sync(1, move || person.deletes_ticket_branch(&ticket));
    }
    let ticks = drive(&rw, Opts::new().wire(&wire).starts(&starts), |dispatcher| {
        vec![dispatcher.tick()]
    });
    checks.equal(
        "sent, cancelled, sent once more",
        sends(&wire),
        vec![("sync", 1), ("cancel", 1), ("sync", 1)],
    );
    let progress = rw.run(run);
    checks.equal(
        "the synchronization is paid",
        unpaid(&progress, super::OwedKind::Sync),
        0,
    );
    checks.equal(
        "the run ended not_started",
        progress.ended.clone(),
        Some(RunEnded::NotStarted),
    );
    checks.equal(
        "with outcome parked",
        progress.outcome,
        Some(RunOutcome::Parked),
    );
    checks.equal(
        "the ticket is parked for the deleted branch",
        rw.parked(&ticket).map(|parked| parked["reason"].clone()),
        Some(serde_json::json!("remote_branch_deleted")),
    );
    checks.equal("its hold is released", rw.holder(&ticket), None);
    let events = events_of(&ticks);
    checks.that(
        "parked and run_ended are printed",
        any_event(&events, |kind| matches!(kind, EventKind::Parked { reason, .. } if reason == "remote_branch_deleted"))
            && any_event(&events, |kind| matches!(kind, EventKind::RunEnded { outcome, .. } if *outcome == RunOutcome::Parked)),
    );
    checks.equal(
        "one park notice",
        rw.world
            .told()
            .into_iter()
            .filter(|(subject, _)| subject.starts_with("park:"))
            .count(),
        1,
    );
    checks.equal("no host was started", starts.borrow().len(), 0);
}

fn the_agent_no_longer_runs_here(checks: &mut Checks) {
    let (rw, ticket, run, _) = seeded();
    rw.person().moves_primary(&agent_path(AGENT), AGENT_CHANGED);
    let (wire, starts) = (WireHandle::default(), Rc::default());
    let before = rw.local_tip(&branch_ref(&ticket));
    drive(&rw, Opts::new().wire(&wire).starts(&starts), |dispatcher| {
        dispatcher.tick();
    });
    let progress = rw.run(run);
    checks.equal(
        "the run ended not_started",
        progress.ended.clone(),
        Some(RunEnded::NotStarted),
    );
    checks.equal(
        "with no change",
        progress.outcome,
        Some(RunOutcome::NoChange),
    );
    checks.that(
        "its ticket was let go",
        calls::made().contains(&calls::Call::LetGo { run }),
    );
    checks.equal(
        "the clone's branch is unchanged",
        rw.local_tip(&branch_ref(&ticket)),
        before,
    );
    checks.equal("nothing was synchronized", wire.syncs().len(), 0);
    checks.equal("no host was started", starts.borrow().len(), 0);
}

fn an_identity_is_required(checks: &mut Checks) {
    let (rw, ticket, run, _) = seeded();
    rw.person().changes_identity(false);
    let wire = WireHandle::default();
    let (waiting, syncs, told) = drive(&rw, Opts::new().wire(&wire), |dispatcher| {
        dispatcher.tick();
        let waiting = rw.run(run).step;
        let syncs = wire.syncs().len();
        let told = rw.told(&rw.run_subject(&ticket));
        // The identity is back: the same run goes on.
        rw.person().changes_identity(true);
        dispatcher.tick();
        (waiting, syncs, told)
    });
    checks.equal("the run waits at holding", waiting, RunStep::Holding);
    checks.equal("nothing was synchronized", syncs, 0);
    checks.equal(
        "the operator is told once under run:",
        told,
        Some("identity_required".to_owned()),
    );
    checks.equal(
        "with the identity back the run runs",
        rw.run(run).step,
        RunStep::Running,
    );
    checks.equal(
        "and is not told again",
        rw.notices_of("identity_required"),
        1,
    );
}

fn a_bring_in_waits_for_a_person(checks: &mut Checks) {
    let (rw, ticket, run, _) = seeded();
    let git = rw.clone();
    let from = git.refname_to_id(&branch_ref(&ticket)).unwrap();
    let to = git.refname_to_id("refs/remotes/origin/main").unwrap();
    // A lock file on the branch's ref, as an interrupted move leaves it: the
    // write is owed and waits for a person, it is not "a branch at neither".
    fs::write(
        git.commondir()
            .join(format!("{}.lock", branch_ref(&ticket))),
        "",
    )
    .unwrap();
    rw.world
        .store
        .owe(
            run,
            super::OwedKind::BringIn,
            &OperationId::new().to_string(),
            &serde_json::json!({
                "ticket": ticket.to_string(),
                "from": from.to_string(),
                "to": to.to_string(),
                "merges": Vec::<String>::new(),
            }),
        )
        .unwrap();
    drive(&rw, Opts::new(), |dispatcher| {
        dispatcher.tick();
        dispatcher.tick();
    });
    let progress = rw.run(run);
    checks.equal(
        "the write stays owed, and nothing new is owed",
        (
            progress.owed.len(),
            unpaid(&progress, super::OwedKind::BringIn),
        ),
        (1, 1),
    );
    checks.equal(
        "the operator is told once under run:, with the answer's code",
        (
            rw.told(&rw.run_subject(&ticket)),
            rw.notices_of("recovery_required"),
        ),
        (Some("recovery_required".to_owned()), 1),
    );
    checks.equal("the run waits at holding", progress.step, RunStep::Holding);
}

fn the_lock_is_lost_before_a_resend(checks: &mut Checks) {
    let (rw, _, run, _) = seeded();
    let wire = WireHandle::default();
    wire.answer([Answer::AfterReal(ResultCode::DiscoveryPending)]);
    {
        let person = rw.person();
        wire.before_sync(1, move || person.takes_the_lock());
    }
    let ticks = drive(&rw, Opts::new().wire(&wire), |dispatcher| {
        vec![dispatcher.tick()]
    });
    checks.equal(
        "the dispatcher stops",
        ticks[0].stop,
        Some(StopReason::LockLost),
    );
    checks.equal(
        "the request is not sent again",
        sends(&wire),
        vec![("sync", 1)],
    );
    checks.equal(
        "and stays owed",
        unpaid(&rw.run(run), super::OwedKind::Sync),
        1,
    );
}

fn a_key_stop_tells_nothing_more(checks: &mut Checks) {
    let rw = RunWorld::new(&["Ada", "Grace"]);
    let (first, second) = (rw.ticket(0), rw.ticket(1));
    rw.with_published_branch(&first);
    rw.with_published_branch(&second);
    rw.seed_run("Ada", &first);
    let grace = rw.seed_run("Grace", &second);
    let wire = WireHandle::default();
    // Ada's run waits on `recovery_required` (the operator is to be told);
    // Grace's meets a key code, and the tick ends there.
    wire.answer([
        Answer::Instead(ResultCode::RecoveryRequired),
        Answer::Instead(ResultCode::Cancelled),
        Answer::Instead(ResultCode::UnlockRequired),
    ]);
    let ticks = drive(&rw, Opts::new().wire(&wire), |dispatcher| {
        vec![dispatcher.tick()]
    });
    checks.equal(
        "the dispatcher stops for the key",
        ticks[0].stop,
        Some(StopReason::Key(ResultCode::UnlockRequired)),
    );
    checks.equal(
        "Grace's write stays owed",
        unpaid(&rw.run(grace), super::OwedKind::Sync),
        1,
    );
    checks.equal(
        "nothing queued before the stop is told",
        rw.told(&rw.run_subject(&first)),
        None,
    );
}

fn a_request_is_sent_four_times_at_most(checks: &mut Checks) {
    let (rw, _, run, _) = seeded();
    let wire = WireHandle::default();
    // Three `discovery_pending`, then a fourth answer of another code: the
    // cancel's resend would be a fifth sending.
    wire.answer([
        Answer::AfterReal(ResultCode::DiscoveryPending),
        Answer::AfterReal(ResultCode::DiscoveryPending),
        Answer::AfterReal(ResultCode::DiscoveryPending),
        Answer::Instead(ResultCode::RecoveryRequired),
    ]);
    let after_first = drive(&rw, Opts::new().wire(&wire), |dispatcher| {
        dispatcher.tick();
        let first = (
            wire.syncs().len(),
            wire.cancels(),
            unpaid(&rw.run(run), super::OwedKind::Sync),
        );
        dispatcher.tick();
        first
    });
    checks.equal(
        "four sendings, no cancellation, the request stays owed",
        after_first,
        (4, 0, 1),
    );
    checks.equal(
        "the next tick's resend acknowledges it and the run runs",
        (
            unpaid(&rw.run(run), super::OwedKind::Sync),
            rw.run(run).step,
        ),
        (0, RunStep::Running),
    );
}

fn a_failing_begin_poll_is_told(checks: &mut Checks) {
    // The tick's own poll is the first; the poll that begins a run is the
    // second, and it fails.
    {
        let rw = RunWorld::new(&["Ada"]);
        let ticket = rw.ticket(0);
        let wire = WireHandle::default();
        wire.answer_poll(2, ResultCode::RecoveryRequired);
        drive(&rw, Opts::new().wire(&wire), |dispatcher| {
            dispatcher.tick();
        });
        checks.equal("no run began", rw.runs().len(), 0);
        checks.equal(
            "the operator is told once under run:, with the poll's code",
            rw.told(&rw.run_subject(&ticket)),
            Some("recovery_required".to_owned()),
        );
    }
    // A transient answer waits in silence: it is tried again at the next tick.
    {
        let rw = RunWorld::new(&["Ada"]);
        let ticket = rw.ticket(0);
        let wire = WireHandle::default();
        wire.answer_poll(2, ResultCode::RemoteUnavailable);
        drive(&rw, Opts::new().wire(&wire), |dispatcher| {
            dispatcher.tick();
        });
        checks.equal("a transient answer begins no run", rw.runs().len(), 0);
        checks.equal("and tells nobody", rw.told(&rw.run_subject(&ticket)), None);
    }
}

fn a_flag_is_told_in_words(checks: &mut Checks) {
    let rw = RunWorld::new(&["Ada"]);
    let ticket = rw.ticket(0);
    rw.world
        .store
        .update_ticket_state(
            &rw.source(),
            &ticket,
            &super::TicketChange::Flag(super::TicketFlag {
                run: 1,
                rule: "3".to_owned(),
                reason: "unknown_id".to_owned(),
                subject: None,
            }),
        )
        .unwrap();
    drive(&rw, Opts::new(), |dispatcher| {
        dispatcher.tick();
        dispatcher.tick();
    });
    let notices = rw.world.notices();
    let told: Vec<_> = notices
        .iter()
        .filter(|notice| notice["reason"] == "unknown_id")
        .collect();
    checks.equal("told once", told.len(), 1);
    checks.that(
        "in words",
        told.first().is_some_and(|notice| {
            notice["detail"]
                .as_str()
                .is_some_and(|text| text.contains("is flagged by run 1"))
        }),
    );
}
