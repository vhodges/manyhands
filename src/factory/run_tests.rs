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
//! `unlock_required`, a lost lock and a ticket taken out of the queue. A
//! worker is a [`FakeHarness`] that works through the library in its own
//! clone, inside the run's window, so that the guard's comparison of commit
//! times, comments' times and new IDs with the window holds.
//!
//! The first two tables (`the_tick_with_runs`, `before_a_run`) ask only
//! whether `run::let_go` was called where a row's run ends and its ticket is
//! let go; the real `let_go` and `release` keep recording their calls. The
//! other two (`after_a_run_checks`, `letting_go`) read a run's results, the
//! guard's answer and the flags (K-11), and letting go itself.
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
use super::dispatcher_tests::{AGENT as AGENT_TEXT, Kind, TestClock, World, agent_path};
use super::history_fixture::{comment_path, comment_text, item_id};
use super::run::{self, calls};
use super::table_tests::{Checks, Rows};
use super::worker::{FailAt, FakeHarness, HarnessEnd, HarnessInvocation, SlowHost, TestHost};
use super::{
    CloseAnswer, Dispatcher, DispatcherOptions, Event, EventKind, FactoryConfig, FactoryIdentity,
    FactoryLock, GuardPass, OwedKind, Polls, Publisher, RecordsSnapshot, RepositoryUrl, RunEnd,
    RunEnded, RunKind, RunOutcome, RunProgress, RunRequest, RunStep, ServicePolls, StepChange,
    StopKind, StopReason, TickResult, TicketChange, TicketFlag, Until, WorkerHost, WorkerRun,
};
use crate::canonical::ItemId;
use crate::repository::keys::SessionCredentials;
use crate::repository::transport::local_remote::{LocalRemoteGuard, NoPassphrase, redirect};
use crate::repository::{
    AuthoringKind, BringIn, BringInPlan, CancellationToken, Clock, ClosureTips, CommentAddInput,
    Mutation, MutationCall, NoProgress, OperationId, PollOnceInput, RefreshRepositoryRequest,
    RegisterSharedKeyOutcome, RegisterSharedKeyRequest, RelationshipWrite, RepositoryService,
    RequestId, SharedKeyOwnership, SystemClock, TicketCreateInput, TicketDraft, TicketFieldsWrite,
    TicketSaveInput,
};
use crate::results::ResultCode;

const REPOSITORY: &str = "alpha";
pub(super) const AGENT: &str = "implementer";
pub(super) const OTHER_QUEUE: &str = "elsewhere";

// -- the world --------------------------------------------------------------

/// A factory over one repository, `alpha`, whose clone publishes to a bare
/// repository on disk through the seam. The agent `implementer` serves it
/// with the given workers; its `take` lists queue `build`.
pub(super) struct RunWorld {
    /// First: the service drops before the files it holds open are removed.
    pub(super) world: World,
    bare: PathBuf,
    _pretend: Box<dyn std::any::Any>,
    /// Last, so that the seam stays on until everything else is gone.
    _seam: LocalRemoteGuard,
}

impl RunWorld {
    /// The world with each of `workers` in the agent. Its first ticket,
    /// `ticket(0)`, is on the published primary, in queue `build`, with no
    /// branch of its own.
    pub(super) fn new(workers: &[&str]) -> Self {
        Self::with_agent(workers, AGENT_TEXT)
    }

    /// As `new`, with `agent` the text of the agent's file.
    pub(super) fn with_agent(workers: &[&str], agent: &str) -> Self {
        Self::with_agents(&[(AGENT, workers, agent)])
    }

    /// As `with_agent`, with each of `agents` given as its name, its workers
    /// and the text of its file.
    pub(super) fn with_agents(agents: &[(&str, &[&str], &str)]) -> Self {
        let named: Vec<(&str, &[&str])> = agents
            .iter()
            .map(|(name, workers, _)| (*name, *workers))
            .collect();
        let texts: Vec<(&str, &str)> = agents
            .iter()
            .map(|(name, _, text)| (*name, *text))
            .collect();
        let mut world = World::build_with(&[(REPOSITORY, Kind::Ready)], &named, None, &texts);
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

    pub(super) fn source(&self) -> RepositoryUrl {
        self.world.url(REPOSITORY)
    }

    /// The ticket on the published primary at first; `1` is a second one a
    /// person adds with [`Person::adds_ticket`].
    pub(super) fn ticket(&self, index: usize) -> ItemId {
        format!("01ARZ3NDEKTSV4RRFFQ69G5FD{index}").parse().unwrap()
    }

    pub(super) fn person(&self) -> Person {
        Person {
            bare: self.bare.clone(),
            clone: self.world.clone_path(REPOSITORY),
            lock: self.world.lock_path(),
        }
    }

    fn clone(&self) -> Repository {
        self.world.git(REPOSITORY)
    }

    pub(super) fn bare_repository(&self) -> Repository {
        Repository::open_bare(&self.bare).unwrap()
    }

    pub(super) fn bare_tip(&self, reference: &str) -> Option<Oid> {
        self.bare_repository().refname_to_id(reference).ok()
    }

    pub(super) fn local_tip(&self, reference: &str) -> Option<Oid> {
        self.clone().refname_to_id(reference).ok()
    }

    /// One poll of the repository, as the dispatcher sends one: it fetches
    /// what the bare repository holds and materializes a published ticket
    /// branch as a local context.
    pub(super) fn poll(&self) {
        assert_eq!(self.poll_code(), ResultCode::Ok, "the fixture's poll");
    }

    /// What one poll of the repository answers.
    pub(super) fn poll_code(&self) -> ResultCode {
        self.world
            .service
            .execute(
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
            )
            .code
    }

    /// A ticket a person published on its own branch and a poll brought in as
    /// a local context: the fixture most rows start from.
    pub(super) fn with_published_branch(&self, ticket: &ItemId) -> Oid {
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

    /// A ticket a person published on its own branch in `queue`, naming
    /// `worker` when given, and a poll brought in as a local context.
    pub(super) fn with_branch(&self, ticket: &ItemId, queue: &str, worker: Option<&str>) -> Oid {
        let published = self.person().commit(
            &branch_ref(ticket),
            &[(
                ticket_file(ticket),
                ticket_text(ticket, queue, "Body.\n", worker),
            )],
        );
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

    /// `ticket` as `ticket create` leaves it while it is open: on its own
    /// published branch, naming no worker, and not on the published primary.
    pub(super) fn on_its_own_branch(&self, ticket: &ItemId) -> Oid {
        self.person().removes_from_primary(&ticket_file(ticket));
        self.with_branch(ticket, "build", None)
    }

    /// The ticket's flag, as the store keeps it.
    pub(super) fn flagged(&self, ticket: &ItemId) -> Option<serde_json::Value> {
        self.world
            .store
            .ticket_state(&self.source(), ticket)
            .unwrap()
            .and_then(|state| state.flagged)
            .map(|text| serde_json::from_str(&text).unwrap())
    }

    /// The ticket's file on the published branch.
    pub(super) fn published_file(&self, ticket: &ItemId) -> Option<String> {
        file_at(
            &self.bare_repository(),
            &branch_ref(ticket),
            &ticket_file(ticket),
        )
    }

    /// A run of `worker` on `ticket` as a run leaves it for letting go: it
    /// ended `exited:0` with `outcome`, and the ticket is held.
    pub(super) fn seed_letting_go(
        &self,
        worker: &str,
        ticket: &ItemId,
        outcome: RunOutcome,
    ) -> i64 {
        let run = self.seed_run(worker, ticket);
        self.world
            .store
            .advance(
                run,
                RunStep::LettingGo,
                OffsetDateTime::now_utc(),
                &StepChange {
                    ended: Some(RunEnded::Exited(0)),
                    outcome: Some(outcome),
                    ..StepChange::default()
                },
            )
            .unwrap();
        run
    }

    /// The comments the store records as the factory's, as
    /// `(ticket, comment, run)`.
    pub(super) fn recorded_comments(&self) -> Vec<(String, String, i64)> {
        let mut statement = self
            .world
            .store
            .connection
            .prepare("SELECT ticket, comment, run FROM published_comments ORDER BY ticket, comment")
            .unwrap();
        statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    }

    /// The refs the dispatcher's clone holds for `run`'s returned work.
    pub(super) fn run_refs(&self, run: i64) -> Vec<String> {
        self.clone()
            .references_glob(&format!("refs/manyhands-factory/runs/{run}/*"))
            .unwrap()
            .map(|reference| reference.unwrap().name().unwrap().to_owned())
            .collect()
    }

    /// Every run, ended or not, in run ID order.
    pub(super) fn runs(&self) -> Vec<RunProgress> {
        (1..=30)
            .filter_map(|run| self.world.store.run_progress(run).unwrap())
            .collect()
    }

    pub(super) fn run(&self, run: i64) -> RunProgress {
        self.world
            .store
            .run_progress(run)
            .unwrap()
            .unwrap_or_else(|| panic!("run {run} exists"))
    }

    /// A run of `worker` on `ticket`, begun as `begin` does: the ticket held
    /// for the worker, at step `holding`.
    pub(super) fn seed_run(&self, worker: &str, ticket: &ItemId) -> i64 {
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

    pub(super) fn parked(&self, ticket: &ItemId) -> Option<serde_json::Value> {
        self.world
            .store
            .ticket_state(&self.source(), ticket)
            .unwrap()
            .and_then(|state| state.parked)
            .map(|text| serde_json::from_str(&text).unwrap())
    }

    pub(super) fn holder(&self, ticket: &ItemId) -> Option<String> {
        self.world
            .store
            .ticket_state(&self.source(), ticket)
            .unwrap()
            .and_then(|state| state.worker)
    }

    /// The notices written so far whose reason is `reason`.
    pub(super) fn notices_of(&self, reason: &str) -> usize {
        self.world
            .notices()
            .iter()
            .filter(|notice| notice["reason"] == reason)
            .count()
    }

    pub(super) fn told(&self, subject: &str) -> Option<String> {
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

pub(super) fn branch_ref(ticket: &ItemId) -> String {
    format!("refs/heads/manyhands/ticket/{ticket}")
}

pub(super) fn ticket_file(ticket: &ItemId) -> String {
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
pub(super) fn reaches(repository: &Repository, tip: Oid, ancestor: Oid) -> bool {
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
pub(super) struct Person {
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
    pub(super) fn pushes_ticket(
        &self,
        ticket: &ItemId,
        queue: &str,
        body: &str,
        named: bool,
    ) -> Oid {
        self.commit(
            &branch_ref(ticket),
            &[(
                ticket_file(ticket),
                ticket_text(ticket, queue, body, named.then_some("Ada")),
            )],
        )
    }

    /// A new commit on the published primary with `path` holding `text`.
    pub(super) fn moves_primary(&self, path: &str, text: &str) -> Oid {
        self.commit("refs/heads/main", &[(path.to_owned(), text.to_owned())])
    }

    /// Adds a ticket in queue `build` to the published primary.
    pub(super) fn adds_ticket(&self, ticket: &ItemId) -> Oid {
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

    /// A person's commit on the ticket's branch that adds or replaces a file
    /// of its own: an added one the dispatcher's merges take in cleanly, and
    /// a replaced ticket file one that conflicts with a worker's edit of the
    /// same lines.
    pub(super) fn pushes_file(&self, ticket: &ItemId, path: &str, text: &str) -> Oid {
        self.commit(&branch_ref(ticket), &[(path.to_owned(), text.to_owned())])
    }

    /// A commit on the published primary that removes `path`.
    fn removes_from_primary(&self, path: &str) -> Oid {
        let bare = self.bare();
        let parent = bare.refname_to_id("refs/heads/main").unwrap();
        let parent_commit = bare.find_commit(parent).unwrap();
        let mut index = git2::Index::new().unwrap();
        index.read_tree(&parent_commit.tree().unwrap()).unwrap();
        index.remove_path(Path::new(path)).unwrap();
        let tree = bare.find_tree(index.write_tree_to(&bare).unwrap()).unwrap();
        let signature = person_signature();
        bare.commit(
            Some("refs/heads/main"),
            &signature,
            &signature,
            "A person removes a file",
            &tree,
            &[&parent_commit],
        )
        .unwrap()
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
    pub(super) fn takes_the_lock(&self) {
        fs::remove_file(&self.lock).unwrap();
    }
}

// -- the publisher ----------------------------------------------------------

/// A call the dispatcher made through its publisher.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Sent {
    Poll {
        request: RequestId,
    },
    Sync {
        ticket: ItemId,
        request: RequestId,
    },
    Cancel {
        request: RequestId,
    },
    Close {
        ticket: ItemId,
        request: RequestId,
        tips: ClosureTips,
    },
}

/// What a synchronization answers when the test says so.
enum Answer {
    /// This answer, and the call is not made.
    Instead(ResultCode),
    /// The call is made, and this answer is given in place of its own: a
    /// synchronization that published and left an index debt.
    AfterReal(ResultCode),
}

/// What a close answers when the test says so (Cycle 06c, Task 7): the
/// code, and whether the close left its closure operation unfinished.
#[derive(Clone, Copy)]
pub(super) enum CloseScript {
    /// This answer, and the close is not made.
    Instead(ResultCode, bool),
    /// The close is made, and this answer is given in place of its own: a
    /// close whose push landed and whose answer was lost.
    AfterReal(ResultCode, bool),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum When {
    Poll,
    Sync,
    Close,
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
    closes: usize,
    script: VecDeque<Answer>,
    /// The answer of the nth synchronization (counted from 1), which is then
    /// not made.
    sync_answers: Vec<(usize, ResultCode)>,
    close_script: VecDeque<CloseScript>,
    /// The answer of the nth poll (counted from 1), which is then not made.
    poll_answers: Vec<(usize, ResultCode)>,
    /// The answer of every synchronization once the script is used up.
    always: Option<ResultCode>,
    hooks: Vec<Hook>,
}

/// The test's handle on what the dispatcher's publisher does.
#[derive(Clone, Default)]
pub(super) struct WireHandle(Rc<RefCell<WireState>>);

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
    pub(super) fn before_poll(&self, nth: usize, effect: impl FnMut() + 'static) {
        self.0.borrow_mut().hooks.push(Hook {
            on: When::Poll,
            nth,
            effect: Box::new(effect),
        });
    }

    /// `effect` runs just before the `nth` synchronization (counted from 1,
    /// every send of a request counting).
    pub(super) fn before_sync(&self, nth: usize, effect: impl FnMut() + 'static) {
        self.0.borrow_mut().hooks.push(Hook {
            on: When::Sync,
            nth,
            effect: Box::new(effect),
        });
    }

    /// `effect` runs just before the `nth` close (counted from 1, every send
    /// of a request counting).
    pub(super) fn before_close(&self, nth: usize, effect: impl FnMut() + 'static) {
        self.0.borrow_mut().hooks.push(Hook {
            on: When::Close,
            nth,
            effect: Box::new(effect),
        });
    }

    /// The closes answer in turn as `answers` say, and then as they are.
    pub(super) fn answer_close(&self, answers: impl IntoIterator<Item = CloseScript>) {
        self.0.borrow_mut().close_script.extend(answers);
    }

    /// The `nth` synchronization (counted from 1) answers `code`, without
    /// being made.
    pub(super) fn answer_sync(&self, nth: usize, code: ResultCode) {
        self.0.borrow_mut().sync_answers.push((nth, code));
    }

    /// Every close sent, in order: the ticket, the request and the tips.
    pub(super) fn closes(&self) -> Vec<(ItemId, RequestId, ClosureTips)> {
        self.log()
            .into_iter()
            .filter_map(|sent| match sent {
                Sent::Close {
                    ticket,
                    request,
                    tips,
                } => Some((ticket, request, tips)),
                _ => None,
            })
            .collect()
    }

    /// The kind of every call the dispatcher made, in order: `poll`, `sync`,
    /// `cancel` or `close`.
    pub(super) fn order(&self) -> Vec<&'static str> {
        self.log()
            .iter()
            .map(|sent| match sent {
                Sent::Poll { .. } => "poll",
                Sent::Sync { .. } => "sync",
                Sent::Cancel { .. } => "cancel",
                Sent::Close { .. } => "close",
            })
            .collect()
    }

    /// The `nth` poll answers `code`, without being made.
    pub(super) fn answer_poll(&self, nth: usize, code: ResultCode) {
        self.0.borrow_mut().poll_answers.push((nth, code));
    }

    fn log(&self) -> Vec<Sent> {
        self.0.borrow().log.clone()
    }

    pub(super) fn syncs(&self) -> Vec<(ItemId, RequestId)> {
        self.log()
            .into_iter()
            .filter_map(|sent| match sent {
                Sent::Sync { ticket, request } => Some((ticket, request)),
                _ => None,
            })
            .collect()
    }

    /// The distinct requests the synchronizations were sent under, in order.
    pub(super) fn sync_requests(&self) -> Vec<RequestId> {
        let mut seen = Vec::new();
        for (_, request) in self.syncs() {
            if !seen.contains(&request) {
                seen.push(request);
            }
        }
        seen
    }

    pub(super) fn cancels(&self) -> usize {
        self.log()
            .iter()
            .filter(|sent| matches!(sent, Sent::Cancel { .. }))
            .count()
    }

    pub(super) fn polls(&self) -> usize {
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
            let nth = state.syncs;
            let answer = state
                .sync_answers
                .iter()
                .position(|(at, _)| *at == nth)
                .map(|at| Answer::Instead(state.sync_answers.remove(at).1))
                .or_else(|| state.script.pop_front())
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

    fn close(
        &mut self,
        root: &Path,
        ticket: &ItemId,
        tips: ClosureTips,
        request: &RequestId,
    ) -> CloseAnswer {
        let (count, scripted) = {
            let mut state = self.state.0.borrow_mut();
            state.closes += 1;
            state.log.push(Sent::Close {
                ticket: ticket.clone(),
                request: *request,
                tips,
            });
            (state.closes, state.close_script.pop_front())
        };
        self.run_hooks(When::Close, count);
        match scripted {
            Some(CloseScript::Instead(code, unfinished)) => CloseAnswer { code, unfinished },
            Some(CloseScript::AfterReal(code, unfinished)) => {
                self.real.close(root, ticket, tips, request);
                CloseAnswer { code, unfinished }
            }
            None => self.real.close(root, ticket, tips, request),
        }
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
pub(super) enum HostKind {
    /// The run finishes when first asked.
    Instant,
    /// `start` fails.
    Refusing,
    /// The run finishes at the second asking, as a run whose host failed to
    /// prepare it: it has no `out/run`, so no guard is run for it.
    SlowFailing,
    /// The run never reports an end.
    Endless,
    /// The run reports a failure to prepare at its first asking, as a host
    /// that never made the worker's clone does.
    PrepareFails,
    /// The run is prepared, run and packed out as `Instant`'s is, then
    /// reports no end until it is asked to end, and then `Exited(143)`.
    PatientRun,
    /// As `PatientRun`, but once asked to end the run reports `RateLimited`:
    /// the harness's rate limit ended it as the dispatcher asked.
    PatientRateLimited,
    /// The run is prepared, run and packed out as `Instant`'s is, and ends
    /// `RateLimited`.
    RateLimited,
    /// The run is prepared, run and packed out as `Instant`'s is, and ends
    /// `LoginRefused`.
    LoginRefused,
    /// As `LoginRefused`, but the host names another harness than the run's.
    LoginRefusedByOpencode,
    /// The run is still being prepared, as under Cycle 07's host: it reports
    /// no end until it is asked to end, and then `Failed(PrepareFailed)`,
    /// holding nothing of the run (`pack_out` answers `NotThisRun`).
    PatientPrepare,
    /// The first run reports a failure to prepare, as `PrepareFails`' does,
    /// and every run after is `Instant`'s (Cycle 06c, Task 12).
    FirstFails,
}

/// The host of `HostKind::FirstFails`.
struct FirstFails {
    first: TestHost,
    rest: TestHost,
    started: usize,
}

impl WorkerHost for FirstFails {
    fn start(&mut self, run: &RunRequest) -> Result<Box<dyn WorkerRun>, super::HostFailure> {
        self.started += 1;
        if self.started == 1 {
            self.first.start(run)
        } else {
            self.rest.start(run)
        }
    }

    fn pack_out(&mut self, run: &RunRequest) -> Result<(), super::HostFailure> {
        self.rest.pack_out(run)
    }
}

/// A run that never reports an end.
struct NeverEnds;

impl WorkerRun for NeverEnds {
    fn finished(&mut self) -> Option<RunEnd> {
        None
    }

    fn end(&mut self, _: Duration) {}
}

/// A host whose runs are prepared, run and packed out as [`TestHost`]'s are,
/// and then report no end until they are asked to end (`PatientRun`). It
/// never sleeps: the test decides when the run ends.
///
/// The end the inner host works out for its run (a failure at `failing_at`, a
/// rate limit) is dropped, so a `PatientHost` is never built over a failing
/// one.
pub(super) struct PatientHost(pub(super) TestHost);

impl WorkerHost for PatientHost {
    fn start(&mut self, run: &RunRequest) -> Result<Box<dyn WorkerRun>, super::HostFailure> {
        // The harness has run and the results are packed out, as after any
        // run, before the run reports anything.
        self.0.start(run)?;
        Ok(Box::new(PatientRun {
            ended: false,
            limited: false,
        }))
    }

    fn pack_out(&mut self, run: &RunRequest) -> Result<(), super::HostFailure> {
        self.0.pack_out(run)
    }
}

/// As [`PatientHost`], with runs that report `RateLimited` once asked to end.
struct PatientLimitedHost(PatientHost);

impl WorkerHost for PatientLimitedHost {
    fn start(&mut self, run: &RunRequest) -> Result<Box<dyn WorkerRun>, super::HostFailure> {
        self.0.0.start(run)?;
        Ok(Box::new(PatientRun {
            ended: false,
            limited: true,
        }))
    }

    fn pack_out(&mut self, run: &RunRequest) -> Result<(), super::HostFailure> {
        self.0.pack_out(run)
    }
}

thread_local! {
    /// The graces the runs of this thread were asked to end with, in order.
    static GRACES: RefCell<Vec<Duration>> = const { RefCell::new(Vec::new()) };
}

/// The graces `PatientRun`s were asked to end with on this thread since the
/// last [`forget_graces`].
pub(super) fn graces() -> Vec<Duration> {
    GRACES.with(|graces| graces.borrow().clone())
}

pub(super) fn forget_graces() {
    GRACES.with(|graces| graces.borrow_mut().clear());
}

/// The run of a [`PatientHost`].
pub(super) struct PatientRun {
    /// Whether the run was asked to end.
    ended: bool,
    /// Whether it then reports the rate limit.
    limited: bool,
}

impl WorkerRun for PatientRun {
    fn finished(&mut self) -> Option<RunEnd> {
        self.ended.then_some(if self.limited {
            RunEnd::RateLimited
        } else {
            RunEnd::Exited(143)
        })
    }

    fn end(&mut self, grace: Duration) {
        GRACES.with(|graces| graces.borrow_mut().push(grace));
        self.ended = true;
    }
}

/// A host whose runs are still being prepared until they are asked to end
/// (`PatientPrepare`): then they report `Failed(PrepareFailed)`, as Cycle 07's
/// `SandboxRun` does for an `end` during `prepare` (R-24).
struct UnpreparedHost;

impl WorkerHost for UnpreparedHost {
    fn start(&mut self, _: &RunRequest) -> Result<Box<dyn WorkerRun>, super::HostFailure> {
        Ok(Box::new(UnpreparedRun(false)))
    }

    fn pack_out(&mut self, _: &RunRequest) -> Result<(), super::HostFailure> {
        Err(super::HostFailure::NotThisRun)
    }
}

/// The run of an [`UnpreparedHost`]: whether it was asked to end.
struct UnpreparedRun(bool);

impl WorkerRun for UnpreparedRun {
    fn finished(&mut self) -> Option<RunEnd> {
        self.0
            .then_some(RunEnd::Failed(super::HostFailure::PrepareFailed))
    }

    fn end(&mut self, grace: Duration) {
        GRACES.with(|graces| graces.borrow_mut().push(grace));
        self.0 = true;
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

/// A run that does something when it reports its end: the world changes
/// between the tick's checks and the reading of the run's results.
struct HookedRun {
    inner: Box<dyn WorkerRun>,
    hook: Option<Box<dyn FnOnce()>>,
}

impl WorkerRun for HookedRun {
    fn finished(&mut self) -> Option<RunEnd> {
        let end = self.inner.finished();
        if end.is_some()
            && let Some(hook) = self.hook.take()
        {
            hook();
        }
        end
    }

    fn refused_harness(&self) -> Option<String> {
        self.inner.refused_harness()
    }

    fn end(&mut self, grace: Duration) {
        self.inner.end(grace);
    }
}

/// What a test does to the files of a run just after its host ran it.
type Tamper = Box<dyn FnMut(&RunRequest)>;

/// Logs the requests a host is started with and the packs out it is asked
/// for, fails the first `pack_failures` of them, and lets a test change the
/// files a run returned.
struct SpyHost {
    inner: Box<dyn WorkerHost>,
    /// Runs once, when the first run it starts reports its end.
    at_the_end: Option<Box<dyn FnOnce()>>,
    starts: Rc<RefCell<Vec<RunRequest>>>,
    packs: Rc<Cell<usize>>,
    pack_failures: usize,
    tamper: Option<Tamper>,
}

impl WorkerHost for SpyHost {
    fn start(&mut self, run: &RunRequest) -> Result<Box<dyn WorkerRun>, super::HostFailure> {
        self.starts.borrow_mut().push(run.clone());
        let started = self.inner.start(run);
        if let Some(tamper) = self.tamper.as_mut() {
            tamper(run);
        }
        match (started, self.at_the_end.take()) {
            (Ok(inner), Some(hook)) => Ok(Box::new(HookedRun {
                inner,
                hook: Some(hook),
            })),
            (started, _) => started,
        }
    }

    fn pack_out(&mut self, run: &RunRequest) -> Result<(), super::HostFailure> {
        self.packs.set(self.packs.get() + 1);
        if self.pack_failures > 0 {
            self.pack_failures -= 1;
            return Err(super::HostFailure::PackFailed);
        }
        self.inner.pack_out(run)
    }
}

// -- driving ----------------------------------------------------------------

/// What a driven dispatcher is given besides the world.
pub(super) struct Opts {
    host: HostKind,
    dry_run: bool,
    /// The world's `TestClock` instead of the wall clock (only the wait's row).
    test_clock: bool,
    wire: WireHandle,
    starts: Rc<RefCell<Vec<RunRequest>>>,
    /// Runs at each call of the sleeper, counted from 1.
    sleeper: Option<Box<dyn FnMut(usize)>>,
    /// What the harness does, when it is not nothing.
    script: Option<Script>,
    /// How many times the host was asked to pack out.
    packs: Rc<Cell<usize>>,
    /// How many of the first asks to pack out fail.
    pack_failures: usize,
    tamper: Option<Tamper>,
    at_the_end: Option<Box<dyn FnOnce()>>,
    /// The `factory.toml` the dispatcher reads, when it is not the world's.
    config: Option<FactoryConfig>,
    /// The wall clock moved forward by what the sleeper skips, so that a wait
    /// takes no time and the library's commit times still fall inside a run's
    /// window.
    skewed: bool,
    /// The skewed clock a test moves itself between ticks, instead of the
    /// one the sleeper moves.
    skew: Option<Arc<SkewClock>>,
    /// When `run` stops besides a cause (Cycle 06c, K-12).
    until: Until,
    /// A host of the test's own making, in place of `host`'s test host (the
    /// end-to-end test's sandbox host).
    own_host: Option<Box<dyn WorkerHost>>,
}

/// What a harness does in the worker's clone.
pub(super) type Script = Box<dyn FnMut(&HarnessInvocation, &RepositoryService) -> HarnessEnd>;

impl Opts {
    pub(super) fn new() -> Self {
        Self {
            host: HostKind::Instant,
            dry_run: false,
            test_clock: false,
            wire: WireHandle::default(),
            starts: Rc::default(),
            sleeper: None,
            script: None,
            packs: Rc::default(),
            pack_failures: 0,
            tamper: None,
            at_the_end: None,
            config: None,
            skewed: false,
            skew: None,
            until: Until::Stopped,
            own_host: None,
        }
    }

    /// `run` stops also as `until` says.
    pub(super) fn until(mut self, until: Until) -> Self {
        self.until = until;
        self
    }

    /// The dispatcher's host is `host`, not a test host.
    #[cfg(target_os = "linux")]
    pub(super) fn own_host(mut self, host: impl WorkerHost + 'static) -> Self {
        self.own_host = Some(Box::new(host));
        self
    }

    /// The dispatcher reads `config` instead of the world's `factory.toml`.
    pub(super) fn config(mut self, config: FactoryConfig) -> Self {
        self.config = Some(config);
        self
    }

    /// The clock is the wall clock plus what the sleeper skipped.
    pub(super) fn skewed(mut self) -> Self {
        self.skewed = true;
        self
    }

    /// The clock is the wall clock plus what the sleeper skipped and what the
    /// test skips itself through `skew`, which it keeps.
    pub(super) fn skew(mut self, skew: &Arc<SkewClock>) -> Self {
        self.skewed = true;
        self.skew = Some(skew.clone());
        self
    }

    /// `hook` runs at each call of the sleeper, counted from 1.
    pub(super) fn sleeping(mut self, hook: impl FnMut(usize) + 'static) -> Self {
        self.sleeper = Some(Box::new(hook));
        self
    }

    /// `hook` runs when the first run reports its end, which is after the
    /// tick checked its repositories and before it reads the run's results.
    pub(super) fn at_the_end(mut self, hook: impl FnOnce() + 'static) -> Self {
        self.at_the_end = Some(Box::new(hook));
        self
    }

    /// The harness runs `script`.
    pub(super) fn harness(mut self, script: Script) -> Self {
        self.script = Some(script);
        self
    }

    pub(super) fn packs(mut self, packs: &Rc<Cell<usize>>) -> Self {
        self.packs = packs.clone();
        self
    }

    /// The first `count` asks to pack out fail.
    pub(super) fn failing_packs(mut self, count: usize) -> Self {
        self.pack_failures = count;
        self
    }

    /// `tamper` changes a run's files just after the host ran it.
    fn tampering(mut self, tamper: impl FnMut(&RunRequest) + 'static) -> Self {
        self.tamper = Some(Box::new(tamper));
        self
    }

    pub(super) fn host(mut self, host: HostKind) -> Self {
        self.host = host;
        self
    }

    fn dry(mut self) -> Self {
        self.dry_run = true;
        self
    }

    pub(super) fn wire(mut self, wire: &WireHandle) -> Self {
        self.wire = wire.clone();
        self
    }

    pub(super) fn starts(mut self, starts: &Rc<RefCell<Vec<RunRequest>>>) -> Self {
        self.starts = starts.clone();
        self
    }
}

fn harness() -> FakeHarness {
    FakeHarness::new(|_, _| HarnessEnd::Exited(0))
}

/// The harness of `opts`: its script, or one that changes nothing.
fn harness_of(script: Option<Script>) -> FakeHarness {
    match script {
        Some(script) => FakeHarness::new(script),
        None => harness(),
    }
}

/// Builds a dispatcher with a host over `rw` and runs `body` with it. The lock
/// is the world's, held for the whole call.
pub(super) fn drive<R>(
    rw: &RunWorld,
    opts: Opts,
    body: impl FnOnce(&mut Dispatcher<'_>) -> R,
) -> R {
    let world = &rw.world;
    let lock = FactoryLock::acquire(&world.lock_path()).unwrap();
    let mut credentials = SessionCredentials::new(NoPassphrase);
    let mut wire = Wire {
        real: ServicePolls::new(&world.service, &mut credentials),
        state: opts.wire.clone(),
    };
    let inner: Box<dyn WorkerHost> = match opts.own_host {
        Some(own) => own,
        None => match opts.host {
            HostKind::Instant => Box::new(TestHost::new(harness_of(opts.script))),
            HostKind::Refusing => Box::new(RefusingHost),
            HostKind::SlowFailing => Box::new(SlowHost::new(harness()).failing_at(FailAt::Prepare)),
            HostKind::Endless => Box::new(EndlessHost),
            HostKind::PrepareFails => {
                Box::new(TestHost::new(harness()).failing_at(FailAt::Prepare))
            }
            HostKind::PatientRun => Box::new(PatientHost(TestHost::new(harness_of(opts.script)))),
            HostKind::PatientRateLimited => Box::new(PatientLimitedHost(PatientHost(
                TestHost::new(harness_of(opts.script)),
            ))),
            HostKind::RateLimited => {
                Box::new(TestHost::new(harness_of(opts.script)).rate_limited())
            }
            HostKind::LoginRefused => {
                Box::new(TestHost::new(harness_of(opts.script)).login_refused())
            }
            HostKind::LoginRefusedByOpencode => {
                Box::new(TestHost::new(harness_of(opts.script)).login_refused_by("opencode"))
            }
            HostKind::PatientPrepare => Box::new(UnpreparedHost),
            HostKind::FirstFails => Box::new(FirstFails {
                first: TestHost::new(harness()).failing_at(FailAt::Prepare),
                rest: TestHost::new(harness_of(opts.script)),
                started: 0,
            }),
        },
    };
    let mut host = SpyHost {
        inner,
        starts: opts.starts.clone(),
        packs: opts.packs.clone(),
        pack_failures: opts.pack_failures,
        tamper: opts.tamper,
        at_the_end: opts.at_the_end,
    };
    let mut never = NeverPolls;
    let counted = Cell::new(0usize);
    let elapsed = Cell::new(0i64);
    let mut hook = opts.sleeper;
    let test_clock = opts.test_clock;
    let moved = world.clock.clone();
    let skew = opts.skew.clone().unwrap_or_default();
    let skipped = skew.clone();
    let mut sleep = move |duration: Duration| {
        counted.set(counted.get() + 1);
        skipped.skip(i64::try_from(duration.as_secs()).unwrap());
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
    } else if opts.skewed {
        skew
    } else {
        Arc::new(SystemClock)
    };
    let config = opts.config.as_ref().unwrap_or(&world.config);
    let mut dispatcher = Dispatcher::new(
        &world.service,
        &world.store,
        DispatcherOptions {
            directory: &world.directory,
            config,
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
    .with_host(&mut host, &mut wire)
    .until(opts.until);
    body(&mut dispatcher)
}

/// The wall clock, moved forward by what the sleeper skipped: no wait takes
/// time, and commit times made through the library still fall inside a run's
/// window.
#[derive(Default)]
pub(super) struct SkewClock(std::sync::atomic::AtomicI64);

impl SkewClock {
    pub(super) fn skip(&self, seconds: i64) {
        self.0
            .fetch_add(seconds, std::sync::atomic::Ordering::Relaxed);
    }
}

impl Clock for SkewClock {
    fn now(&self) -> OffsetDateTime {
        OffsetDateTime::now_utc()
            + time::Duration::seconds(self.0.load(std::sync::atomic::Ordering::Relaxed))
    }
}

/// Whether some event of `events` satisfies `matches`.
fn any_event(events: &[Event], matches: impl Fn(&EventKind) -> bool) -> bool {
    events.iter().any(|event| matches(&event.kind))
}

pub(super) fn events_of(ticks: &[TickResult]) -> Vec<Event> {
    ticks.iter().flat_map(|tick| tick.events.clone()).collect()
}

/// A row of a table: it checks a world it builds itself.
pub(super) type Row = fn(&mut Checks);

/// Runs a table's rows, each in its own world, naming every red row at the
/// end; a row that panics is red with its message.
pub(super) fn table(rows: &[(&str, Row)]) {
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
            "a take writes the record and the agent's take status in one commit, and with no take status leaves the status",
            a_take_writes_its_status_with_the_record,
        ),
        (
            "a run at holding whose own take already published the take status still starts",
            a_published_take_does_not_unseat_its_run,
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
            "a stop with a run in flight ends the dispatcher once the run's end is carried, not at the next tick",
            a_stop_ends_with_the_last_run,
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
pub(super) fn seeded() -> (RunWorld, ItemId, i64, Oid) {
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
            &run::worker_record_arguments(&ticket, Some(("Ada", since)), None),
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

/// What the take's commit gave the ticket: its status and its tip's parents.
fn taken_with(agent: &str) -> (String, usize, bool) {
    let rw = RunWorld::with_agent(&["Ada"], agent);
    let ticket = rw.ticket(0);
    let published = rw.with_published_branch(&ticket);
    rw.seed_run("Ada", &ticket);
    drive(&rw, Opts::new(), |dispatcher| {
        dispatcher.tick();
    });
    let file = rw.person().local_file(&ticket);
    let status = file
        .lines()
        .find_map(|line| line.strip_prefix("status: "))
        .unwrap_or_default()
        .to_owned();
    // The dispatcher's own commits since the published tip: the record and
    // the status are one.
    let git = Repository::open(rw.world.clone_path(REPOSITORY)).unwrap();
    let tip = git.refname_to_id(&branch_ref(&ticket)).unwrap();
    let mut walk = git.revwalk().unwrap();
    walk.push(tip).unwrap();
    walk.hide(published).unwrap();
    (
        status,
        walk.count(),
        file.contains("worker: Ada <noreply@manyhands.invalid>"),
    )
}

fn a_take_writes_its_status_with_the_record(checks: &mut Checks) {
    let taking = AGENT_TAKING_OPEN.replace(
        "may_set: [review_ready]\n",
        "may_set: [review_ready]\ntake_status: review_ready\n",
    );
    checks.equal(
        "one commit holds the record and the take status",
        taken_with(&taking),
        ("review_ready".to_owned(), 1, true),
    );
    checks.equal(
        "an agent with no take status leaves the status",
        taken_with(AGENT_TAKING_OPEN),
        ("open".to_owned(), 1, true),
    );
}

/// The take status is the agent's unless the ticket is at it, or at the
/// approval status or another reserved one, which only a person moves it off.
#[test]
fn a_take_never_moves_a_ticket_off_a_reserved_status() {
    let workflow = super::parse_workflow(
        ".manyhands/factory/workflow.toml",
        "statuses = [\"open\", \"implementing\", \"hold\", \"merge_approved\"]\n\
         approval = \"merge_approved\"\nreserved_statuses = [\"hold\"]\n",
    )
    .expect("a valid workflow");
    let agent = |extra: &str| {
        super::parse_agent(
            ".manyhands/factory/agents/a.md",
            &format!(
                "---\nharness: claude\nmay_set: [implementing]\n{extra}take:\n  - queue: [q]\n---\nWork.\n"
            ),
        )
        .expect("a valid agent")
    };
    let naming = agent("take_status: implementing\n");
    let none = agent("");
    let taken = |agent, current| run::take_status(agent, &workflow, current);
    assert_eq!(taken(&naming, "open").as_deref(), Some("implementing"));
    assert_eq!(taken(&naming, "implementing"), None);
    assert_eq!(taken(&naming, "merge_approved"), None);
    assert_eq!(taken(&naming, "hold"), None);
    assert_eq!(taken(&none, "open"), None);
}

/// The take moved the status the agent's `take` filter reads (`open` to
/// `review_ready`) and published it: a run carried on from there, after an
/// interruption or an owed replay, is still the ticket's candidate.
fn a_published_take_does_not_unseat_its_run(checks: &mut Checks) {
    let taking = AGENT_TAKING_OPEN.replace(
        "may_set: [review_ready]\n",
        "may_set: [review_ready]\ntake_status: review_ready\n",
    );
    // The ticket as the run's own take left it, then a person's change.
    let starts_with = |queue: &str| {
        let rw = RunWorld::with_agent(&["Ada"], &taking);
        let ticket = rw.ticket(0);
        rw.with_branch(&ticket, "build", Some("Ada"));
        let text = ticket_text(&ticket, queue, "Body.\n", Some("Ada"))
            .replace("status: open", "status: review_ready");
        rw.person()
            .commit(&branch_ref(&ticket), &[(ticket_file(&ticket), text)]);
        rw.poll();
        let run = rw.seed_run("Ada", &ticket);
        let starts = Rc::default();
        drive(&rw, Opts::new().starts(&starts), |dispatcher| {
            dispatcher.tick();
        });
        let started = starts.borrow().len();
        (started, rw.run(run).step != RunStep::Ended)
    };
    let (started, went_on) = starts_with("build");
    checks.equal("the own take: the host was started", started, 1);
    checks.that("the own take: the run went on", went_on);
    let (started, _) = starts_with("elsewhere");
    checks.equal(
        "a person's move of the queue after the take: no host started",
        started,
        0,
    );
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
            &run::worker_record_arguments(
                &second,
                Some(("Grace", OffsetDateTime::now_utc())),
                None,
            ),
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
        let wire = WireHandle::default();
        drive(&rw, Opts::new().wire(&wire), |dispatcher| {
            dispatcher.tick();
        });
        checks.that(
            "an idle worker lets go of the ticket it holds",
            calls::made().contains(&calls::Call::Release {
                worker: "Ada".to_owned(),
                ticket: ticket.clone(),
            }),
        );
        // Ruling 9-10: the release is a run now, and the only one.
        checks.equal(
            "and takes nothing: the only run is the release run, ended not_started with the outcome released",
            rw.runs()
                .iter()
                .map(|run| (run.kind, run.ended.clone(), run.outcome))
                .collect::<Vec<_>>(),
            vec![(
                RunKind::Release,
                Some(RunEnded::NotStarted),
                Some(RunOutcome::Released),
            )],
        );
        // The ticket has no branch of its own, so there is no record to
        // remove and nothing to publish (ruling 9-12).
        checks.equal("nothing was synchronized", wire.syncs().len(), 0);
        checks.equal("its hold is released", rw.holder(&ticket), None);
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
    // The run's end is taken at the second step, and the ticket still matches
    // its agent, so its worker chooses it again in that tick (rulings 9-2 and
    // 8-10): the host is asked for a second run.
    checks.equal(
        "the host was started for the run and for the run the next choice made",
        starts.borrow().len(),
        2,
    );
    checks.equal(
        "the run is over: its end was taken",
        rw.run(run).step,
        RunStep::Ended,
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

fn a_stop_ends_with_the_last_run(checks: &mut Checks) {
    let (rw, _, run, _) = seeded();
    let steps = Rc::new(Cell::new(0usize));
    let mut opts = Opts::new().host(HostKind::SlowFailing);
    opts.test_clock = true;
    {
        let steps = steps.clone();
        let directory = rw.world.directory.clone();
        let person = rw.person();
        opts.sleeper = Some(Box::new(move |count| {
            steps.set(count);
            if count == 1 {
                open_store(&directory)
                    .request_stop(StopKind::Stop, TestClock::at(0).unix_timestamp_nanos())
                    .unwrap();
            }
            if count == 700 {
                // Ends the dispatcher if it waited for the next tick.
                person.takes_the_lock();
            }
        }));
    }
    let stop = drive(&rw, opts, |dispatcher| {
        dispatcher.run(&mut |_| Ok(()), &|| false)
    });
    checks.equal(
        "the dispatcher stops for the request",
        stop,
        StopReason::Request,
    );
    checks.equal(
        "the run's end was carried",
        rw.run(run).step,
        RunStep::Ended,
    );
    checks.that("it did not wait for the next tick", steps.get() < 10);
}

/// The store of the factory directory, opened again for a hook that cannot
/// borrow the world's.
pub(super) fn open_store(directory: &Path) -> super::FactoryStore {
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
                Sent::Close { request, .. } => ("close", request),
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
        checks.equal(
            "and the agent's harness",
            request.harness.clone(),
            "claude".to_owned(),
        );
        checks.equal(
            "and no model, as the agent names none",
            request.model.clone(),
            None,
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
    checks.equal("and the run is over", progress.step, RunStep::Ended);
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
        "the hold was released as a closed ticket's is",
        calls::made().contains(&calls::Call::ReleasedClosed { run }),
    );
    checks.equal("the hold is released", rw.holder(&ticket), None);
    checks.that(
        "let_go is printed",
        any_event(&events_of(&ticks), |kind| {
            matches!(kind, EventKind::LetGo { .. })
        }),
    );
    checks.equal("the run is over", progress.step, RunStep::Ended);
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
    let (ended, held, ticks, asked, second) = drive(
        &rw,
        Opts::new().host(HostKind::Refusing).starts(&starts),
        |dispatcher| {
            let first = dispatcher.tick();
            let ended = rw.run(run);
            let held = rw.holder(&ticket);
            let asked = starts.borrow().len();
            // Letting go ended the run in tick 1: the ticket still matches its
            // agent, so its worker keeps the hold and chooses the ticket again
            // in the same tick (rulings 9-2 and 8-10); that run fails too.
            dispatcher.tick();
            (ended, held, vec![first], asked, rw.runs().len())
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
        "and went through letting go to its end",
        ended.step,
        RunStep::Ended,
    );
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
    checks.equal(
        "the host was asked to start the run, and the run the choice made in the same tick",
        asked,
        2,
    );
    checks.equal(
        "the operator is told once under run:, with the host's code",
        rw.told(&rw.run_subject(&ticket)),
        Some("prepare_failed".to_owned()),
    );
    checks.equal(
        "the second failure in a row put Ada in backoff: two runs after two ticks",
        second,
        2,
    );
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
    // The ticket is open in the published files, so its worker chooses it
    // again in the same tick (ruling 9-2), and that run's publication is
    // answered `ticket_closed` too.
    wire.answer([
        Answer::Instead(ResultCode::TicketClosed),
        Answer::Instead(ResultCode::Cancelled),
        Answer::Instead(ResultCode::TicketClosed),
        Answer::Instead(ResultCode::Cancelled),
    ]);
    let ticks = drive(&rw, Opts::new().wire(&wire).starts(&starts), |dispatcher| {
        vec![dispatcher.tick()]
    });
    checks.equal(
        "sent, cancelled, sent once more, for each of the two runs",
        sends(&wire),
        vec![
            ("sync", 1),
            ("cancel", 1),
            ("sync", 1),
            ("sync", 2),
            ("cancel", 2),
            ("sync", 2),
        ],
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
        "its ticket's hold was released as a closed ticket's is",
        calls::made().contains(&calls::Call::ReleasedClosed { run }),
    );
    checks.equal("the hold is released", rw.holder(&ticket), None);
    checks.equal("the run is over", progress.step, RunStep::Ended);
    checks.that(
        "let_go is printed",
        any_event(&events_of(&ticks), |kind| {
            matches!(kind, EventKind::LetGo { .. })
        }),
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

// -- what a worker does -----------------------------------------------------

/// What a worker made in its clone, by item.
#[derive(Default)]
pub(super) struct Made {
    /// `(item, comment)`, in the order made.
    pub(super) comments: Vec<(ItemId, ItemId)>,
    pub(super) tickets: Vec<ItemId>,
}

pub(super) type MadeHandle = Rc<RefCell<Made>>;

/// One call of a worker's service, for a worker that is never asked to unlock
/// a key.
fn work(service: &RepositoryService, mutation: Mutation) -> ResultCode {
    service
        .execute(
            MutationCall {
                request_id: RequestId::new(),
                confirmation: None,
                mutation,
            },
            &mut SessionCredentials::new(NoPassphrase),
            &mut NoProgress,
            &CancellationToken::new(),
        )
        .code
}

/// A comment on `item`, made through the library in the worker's clone, so
/// that its ID and time fall inside the run's window.
pub(super) fn comment_on(
    service: &RepositoryService,
    invocation: &HarnessInvocation,
    item: &ItemId,
    made: &MadeHandle,
) {
    let comment = ItemId::generate();
    let code = work(
        service,
        Mutation::CommentAdd(CommentAddInput {
            root: invocation.root.clone(),
            kind: AuthoringKind::Ticket,
            id: item.clone(),
            comment_id: comment.clone(),
            parent_id: None,
            body: "The worker's words.\n".to_owned(),
            created_by: None,
            metadata: Default::default(),
        }),
    );
    assert_eq!(code, ResultCode::Ok, "the worker's comment (fixture)");
    made.borrow_mut().comments.push((item.clone(), comment));
}

/// A worker that comments on its ticket and ends as `end` says.
pub(super) fn comments(ticket: &ItemId, made: &MadeHandle, end: HarnessEnd) -> Script {
    let (ticket, made) = (ticket.clone(), made.clone());
    Box::new(move |invocation, service| {
        comment_on(service, invocation, &ticket, &made);
        end
    })
}

/// A ticket made through the library in the worker's clone, with a comment of
/// its own.
fn make_a_ticket(service: &RepositoryService, invocation: &HarnessInvocation, made: &MadeHandle) {
    let new = ItemId::generate();
    let code = work(
        service,
        Mutation::TicketCreate(TicketCreateInput {
            root: invocation.root.clone(),
            id: new.clone(),
            draft: TicketDraft {
                title: "A ticket the worker found".to_owned(),
                ticket_type: "task".to_owned(),
                status: "open".to_owned(),
                project: None,
                team: None,
                body: "Body.\n".to_owned(),
            },
            deps: Vec::new(),
            parent: None,
            initials: None,
            metadata: Default::default(),
            fields: Default::default(),
        }),
    );
    assert_eq!(code, ResultCode::Ok, "the worker's new ticket (fixture)");
    made.borrow_mut().tickets.push(new.clone());
    comment_on(service, invocation, &new, made);
}

/// A worker that comments on its ticket, makes a ticket of its own and
/// comments on that.
pub(super) fn comments_and_makes_a_ticket(ticket: &ItemId, made: &MadeHandle) -> Script {
    let (ticket, made) = (ticket.clone(), made.clone());
    Box::new(move |invocation, service| {
        comment_on(service, invocation, &ticket, &made);
        make_a_ticket(service, invocation, &made);
        HarnessEnd::Exited(0)
    })
}

/// A worker that makes a ticket of its own and comments on that.
fn makes_a_ticket(made: &MadeHandle) -> Script {
    let made = made.clone();
    Box::new(move |invocation, service| {
        make_a_ticket(service, invocation, &made);
        HarnessEnd::Exited(0)
    })
}

/// A worker that saves its ticket with `status` and `body`.
fn saves(ticket: &ItemId, status: &'static str, body: &'static str) -> Script {
    let ticket = ticket.clone();
    Box::new(move |invocation, service| {
        let repository = service.resolve_repository(&invocation.root).unwrap();
        let observation = service
            .show_item(&repository, &ticket)
            .unwrap()
            .observation
            .unwrap();
        let code = work(
            service,
            Mutation::TicketSave(TicketSaveInput {
                root: invocation.root.clone(),
                id: ticket.clone(),
                draft: TicketDraft {
                    title: "Build it".to_owned(),
                    ticket_type: "task".to_owned(),
                    status: status.to_owned(),
                    project: None,
                    team: None,
                    body: body.to_owned(),
                },
                deps: RelationshipWrite::Unchanged,
                parent: RelationshipWrite::Unchanged,
                observation,
                metadata: Default::default(),
                fields: TicketFieldsWrite::default(),
            }),
        );
        assert_eq!(code, ResultCode::Ok, "the worker's save (fixture)");
        HarnessEnd::Exited(0)
    })
}

/// A worker that changes its ticket's body.
pub(super) fn edits_the_body(ticket: &ItemId, body: &'static str) -> Script {
    saves(ticket, "open", body)
}

/// A worker that leaves its ticket at `status`.
pub(super) fn sets_the_status(ticket: &ItemId, status: &'static str) -> Script {
    saves(ticket, status, "Body.\n")
}

/// `first`, then `second`, which ends the run.
pub(super) fn then(mut first: Script, mut second: Script) -> Script {
    Box::new(move |invocation, service| {
        first(invocation, service);
        second(invocation, service)
    })
}

/// `script` the first time the worker runs, and a worker that changes nothing
/// at every run after: the ticket still matches its agent when the run ends,
/// so its worker chooses it again in the same tick (ruling 9-2).
pub(super) fn once(mut script: Script) -> Script {
    let mut done = false;
    Box::new(move |invocation, service| {
        if done {
            return HarnessEnd::Exited(0);
        }
        done = true;
        script(invocation, service)
    })
}

/// A worker that makes a commit with plain Git in its ticket's worktree,
/// authored by `author`, at the time it runs.
pub(super) fn commits_as(author: FactoryIdentity) -> Script {
    Box::new(move |invocation, _| {
        let worktree = Repository::open(&invocation.worktree).unwrap();
        fs::write(
            invocation.worktree.join("notes.txt"),
            "the worker's notes\n",
        )
        .unwrap();
        let mut index = worktree.index().unwrap();
        index.add_path(Path::new("notes.txt")).unwrap();
        index.write().unwrap();
        let tree = worktree.find_tree(index.write_tree().unwrap()).unwrap();
        let parent = worktree.head().unwrap().peel_to_commit().unwrap();
        let signature = Signature::new(
            &author.name,
            &author.email,
            &Time::new(OffsetDateTime::now_utc().unix_timestamp(), 0),
        )
        .unwrap();
        worktree
            .commit(
                Some("HEAD"),
                &signature,
                &signature,
                "Notes",
                &tree,
                &[&parent],
            )
            .unwrap();
        HarnessEnd::Exited(0)
    })
}

/// A worker that makes a commit whose header has a NUL in a line it does not
/// know, written straight into its clone's object store (the guard's
/// `guard_tests` build it the same way), authored as `author`.
fn commits_with_a_nul_in_a_header(author: FactoryIdentity) -> Script {
    Box::new(move |invocation, _| {
        let worktree = Repository::open(&invocation.worktree).unwrap();
        fs::write(
            invocation.worktree.join("notes.txt"),
            "the worker's notes\n",
        )
        .unwrap();
        let mut index = worktree.index().unwrap();
        index.add_path(Path::new("notes.txt")).unwrap();
        index.write().unwrap();
        let tree = worktree.find_tree(index.write_tree().unwrap()).unwrap();
        let parent = worktree.head().unwrap().peel_to_commit().unwrap();
        let signature = Signature::new(
            &author.name,
            &author.email,
            &Time::new(OffsetDateTime::now_utc().unix_timestamp(), 0),
        )
        .unwrap();
        let buffer = worktree
            .commit_create_buffer(&signature, &signature, "Notes", &tree, &[&parent])
            .unwrap();
        let mut bytes = buffer.to_vec();
        let at = bytes
            .windows(2)
            .position(|pair| pair == b"\n\n")
            .expect("a header ends");
        bytes.splice(at..at + 2, b"\nx-note a\0b\n\n".iter().copied());
        let commit = worktree
            .odb()
            .unwrap()
            .write(git2::ObjectType::Commit, &bytes)
            .unwrap();
        worktree
            .head()
            .unwrap()
            .set_target(commit, "a commit with a NUL in a header")
            .unwrap();
        HarnessEnd::Exited(0)
    })
}

/// The worker returns a ref list that is not one.
fn corrupts_the_refs(request: &RunRequest) {
    fs::write(request.folders.output.join("refs"), "not a list of refs\n").unwrap();
}

/// The worker returns a pack that holds its ticket's tip commit and none of
/// the objects the commit reaches.
fn loses_the_tree(request: &RunRequest) {
    let clone = Repository::open(request.clone_root()).unwrap();
    let tip = clone.refname_to_id(&branch_ref(&request.ticket)).unwrap();
    let mut pack = Vec::new();
    super::pack::write_pack(&clone, &[tip], &mut pack, u64::MAX).unwrap();
    fs::write(request.folders.output.join("pack"), &pack).unwrap();
}

// -- after a run: reading, the guard, flags ---------------------------------

/// Whether `ticks` printed a `kind` event.
fn printed(ticks: &[TickResult], matches: impl Fn(&EventKind) -> bool) -> bool {
    any_event(&events_of(ticks), matches)
}

/// The place of the first event of `ticks` that satisfies `matches`.
fn first_at(ticks: &[TickResult], matches: impl Fn(&EventKind) -> bool) -> Option<usize> {
    events_of(ticks)
        .iter()
        .position(|event| matches(&event.kind))
}

/// The published repository holds no branch but the primary and `ticket`'s.
pub(super) fn only_the_ticket_is_published(checks: &mut Checks, rw: &RunWorld, ticket: &ItemId) {
    let bare = rw.bare_repository();
    let mut names: Vec<String> = bare
        .references_glob("refs/heads/*")
        .unwrap()
        .map(|reference| reference.unwrap().name().unwrap().to_owned())
        .collect();
    names.sort();
    let mut expected = vec!["refs/heads/main".to_owned(), branch_ref(ticket)];
    expected.sort();
    checks.equal(
        "the published repository holds only the primary and the ticket's branch",
        names,
        expected,
    );
}

/// The published ticket branch does not reach the tip the run returned for it,
/// which the dispatcher's clone keeps under the run's refs.
pub(super) fn the_run_tip_is_not_published(
    checks: &mut Checks,
    rw: &RunWorld,
    ticket: &ItemId,
    run: i64,
) {
    let clone = rw.clone();
    let name = format!("refs/manyhands-factory/runs/{run}/{}", branch_ref(ticket));
    let Ok(returned) = clone.refname_to_id(&name) else {
        return;
    };
    // A worker that changed nothing returns the tip it was given.
    if rw
        .run(run)
        .given
        .is_some_and(|given| given.get(&branch_ref(ticket)) == Some(&returned))
    {
        return;
    }
    checks.that(
        "the published ticket branch does not reach what the run returned for it",
        rw.bare_tip(&branch_ref(ticket)).is_none_or(|published| {
            published != returned
                && !clone
                    .graph_descendant_of(published, returned)
                    .unwrap_or(false)
        }),
    );
}

/// Every commit the published ticket branch holds beyond `base` and the
/// published primary that is authored as the dispatcher is recorded as the
/// factory's (R-27), whatever published it.
fn dispatcher_commits_are_recorded(checks: &mut Checks, rw: &RunWorld, ticket: &ItemId, base: Oid) {
    let bare = rw.bare_repository();
    let Some(tip) = rw.bare_tip(&branch_ref(ticket)) else {
        return;
    };
    let mut walk = bare.revwalk().unwrap();
    walk.push(tip).unwrap();
    walk.hide(base).unwrap();
    if let Some(main) = rw.bare_tip("refs/heads/main") {
        walk.hide(main).unwrap();
    }
    let snapshot = RecordsSnapshot::load(&rw.world.store, &rw.source()).unwrap();
    let unrecorded: Vec<Oid> = walk
        .map(|oid| oid.unwrap())
        .filter(|oid| {
            bare.find_commit(*oid).unwrap().author().name() == Some(super::DISPATCHER_NAME)
                && !snapshot.published_by_factory(*oid)
        })
        .collect();
    checks.equal(
        "every commit the dispatcher published is recorded as the factory's",
        unrecorded,
        Vec::new(),
    );
}

/// What a run that was refused has left behind: the flag told once, the
/// ticket let go (its record removed and published, its hold released) and
/// the run ended `refused`, each printed in its order; nothing of the run is
/// published. `base` is the published ticket branch before the run.
pub(super) fn refused_and_let_go(
    checks: &mut Checks,
    rw: &RunWorld,
    ticket: &ItemId,
    run: i64,
    ticks: &[TickResult],
    flag: (&str, &str),
    base: Oid,
) {
    let progress = rw.run(run);
    checks.equal(
        "the run ended with the outcome refused",
        (progress.step, progress.outcome),
        (RunStep::Ended, Some(RunOutcome::Refused)),
    );
    checks.equal(
        "the ticket is flagged by this run, for the rule and the reason",
        rw.flagged(ticket).map(|state| {
            (
                state["run"].clone(),
                state["rule"].clone(),
                state["reason"].clone(),
            )
        }),
        Some((
            serde_json::json!(run),
            serde_json::json!(flag.0),
            serde_json::json!(flag.1),
        )),
    );
    checks.equal("its hold is released", rw.holder(ticket), None);
    checks.that(
        "its record is gone from the published branch",
        rw.published_file(ticket)
            .is_some_and(|text| !text.contains("worker:")),
    );
    checks.equal(
        "and the clone's branch is the published one",
        rw.local_tip(&branch_ref(ticket)),
        rw.bare_tip(&branch_ref(ticket)),
    );
    checks.that("the ticket was let go", {
        calls::made().contains(&calls::Call::LetGo { run })
    });
    let flagged = first_at(ticks, |kind| {
        matches!(kind, EventKind::Flagged { repository, ticket: id, run: number, rule, reason }
            if repository == REPOSITORY && id == ticket && *number == run
                && rule == flag.0 && reason == flag.1)
    });
    let let_go = first_at(ticks, |kind| {
        matches!(kind, EventKind::LetGo { worker, repository, ticket: id }
            if worker == "Ada" && repository == REPOSITORY && id == ticket)
    });
    let ended = first_at(ticks, |kind| {
        matches!(kind, EventKind::RunEnded { worker, run: number, outcome, .. }
            if worker == "Ada" && *number == run && *outcome == RunOutcome::Refused)
    });
    checks.that(
        "flagged, let_go and run_ended are printed, in that order",
        matches!((flagged, let_go, ended), (Some(a), Some(b), Some(c)) if a < b && b < c),
    );
    checks.equal(
        "one flag notice, for the run, with the reason",
        rw.world
            .told()
            .into_iter()
            .filter(|(subject, _)| subject.starts_with("flag:"))
            .collect::<Vec<_>>(),
        vec![(
            format!("flag:{REPOSITORY}:{ticket}:{run}"),
            flag.1.to_owned(),
        )],
    );
    only_the_ticket_is_published(checks, rw, ticket);
    the_run_tip_is_not_published(checks, rw, ticket, run);
    dispatcher_commits_are_recorded(checks, rw, ticket, base);
}

#[test]
fn after_a_run_checks() {
    table(&[
        (
            "an exchange refusal: flagged with the rule exchange and its reason, let go, one flag notice, outcome refused; the guard is not asked",
            an_exchange_refusal,
        ),
        (
            "a guard refusal: flagged with its rule and reason, the run's refs kept, let go, outcome refused",
            a_guard_refusal,
        ),
        (
            "a pass: step passed, the pass, its comment IDs (for the ticket and the new ticket) and its commits written together, the old comment left out",
            a_pass,
        ),
        (
            "a pass whose commits, or whose comments, cannot be written leaves nothing of it; the next tick checks again and writes all of it",
            a_pass_whose_records_fail,
        ),
        (
            "Known Limit of Cycle 06b (decision 6): an assigned ticket on the published primary and a run that makes a new ticket is flagged reserved_field_changed, on the new ticket's commit",
            the_known_limit,
        ),
        (
            "a host that fails: pack_out is called, the work is checked, the end is failed",
            a_host_that_fails,
        ),
        (
            "a host that fails before it prepared the clone: pack_out answers not_this_run, end failed, outcome no_change, the guard not asked",
            a_host_that_never_prepared,
        ),
        (
            "an agent no longer defined when the results come: flagged agent_gone, let go",
            an_agent_no_longer_defined,
        ),
        (
            "a pack with a missing object: the repository rule with an object subject, flagged, not waiting",
            a_pack_with_a_missing_object,
        ),
        (
            "a host that fails and whose pack_out fails: waits at returned, one run: notice, pack_out asked again at the next tick, then checked",
            a_pack_out_that_fails,
        ),
        (
            "a refusal by the repository rule for the dispatcher's clone (a commit-graph): waits at returned, one run: notice, nothing flagged",
            a_clone_that_cannot_be_judged,
        ),
        (
            "a failure of the exchange on the dispatcher's side: waits at returned, one run: notice, nothing flagged",
            an_exchange_that_fails_here,
        ),
        (
            "an agent paused when the results come: waits at returned for two ticks without reading the exchange, and is read and checked once when it runs again",
            an_agent_paused,
        ),
        (
            "an unapproved workflow fetched by an earlier run's poll in the same tick does not judge a later run: the approved read does",
            a_workflow_fetched_in_the_tick,
        ),
        (
            "a failed write of the step keeps the host's end: the next tick reads the results",
            a_failed_write_keeps_the_hosts_end,
        ),
        (
            "Known Limit: an I/O error reading the dispatcher's clone is the repository rule's unreadable, which flags like any refusal that is not one of R-26's five",
            a_clone_that_cannot_be_read,
        ),
        (
            "a new commit with a NUL in a header line is flagged repository/unreadable at once, on the commit, and does not wait",
            a_nul_in_a_header,
        ),
        (
            "known_ids holds another run's persisted, unpublished pass's new ticket, and not a published one's",
            known_ids,
        ),
    ]);
}

fn an_exchange_refusal(checks: &mut Checks) {
    let (rw, ticket, run, base) = seeded();
    let ticks = drive(
        &rw,
        Opts::new().tampering(corrupts_the_refs),
        |dispatcher| vec![dispatcher.tick(), dispatcher.tick()],
    );
    refused_and_let_go(
        checks,
        &rw,
        &ticket,
        run,
        &ticks,
        ("exchange", "refs_malformed"),
        base,
    );
    checks.that(
        "the flag has no subject",
        rw.flagged(&ticket)
            .is_some_and(|state| state["subject"].is_null()),
    );
    checks.equal(
        "the run's end is what the host reported",
        rw.run(run).ended,
        Some(RunEnded::Exited(0)),
    );
    checks.equal("the guard was not asked", calls::guards(), 0);
    checks.that(
        "no ref of the run is kept: nothing was indexed",
        rw.run_refs(run).is_empty(),
    );
}

fn a_guard_refusal(checks: &mut Checks) {
    let (rw, ticket, run, base) = seeded();
    let script = commits_as(FactoryIdentity::worker("Mallory"));
    let ticks = drive(&rw, Opts::new().harness(script), |dispatcher| {
        vec![dispatcher.tick(), dispatcher.tick()]
    });
    refused_and_let_go(
        checks,
        &rw,
        &ticket,
        run,
        &ticks,
        ("1", "author_not_worker"),
        base,
    );
    checks.equal("the guard was asked once", calls::guards(), 1);
    checks.that(
        "the flag names the commit",
        rw.flagged(&ticket)
            .is_some_and(|state| state["subject"]["commit"].is_string()),
    );
    checks.that(
        "the run's refs are kept for a person to look at",
        !rw.run_refs(run).is_empty(),
    );
    checks.equal("no pass is stored", rw.run(run).pass, None);
}

/// A world whose ticket has a person's comment on its published branch, and
/// a run of Ada's at `holding` on it. With `own_branch_only` the ticket is as
/// `ticket create` leaves it, on its own published branch and not on the
/// primary (decision 6: the guard passes a run that makes a new ticket only
/// then); otherwise it is on both.
fn seeded_with_a_comment(own_branch_only: bool) -> (RunWorld, ItemId, i64, ItemId) {
    let rw = RunWorld::new(&["Ada"]);
    let ticket = rw.ticket(0);
    if own_branch_only {
        rw.on_its_own_branch(&ticket);
    } else {
        rw.with_published_branch(&ticket);
    }
    let old = item_id(1_700_000_000, 5);
    rw.person().pushes_file(
        &ticket,
        &comment_path(&ticket, &old),
        &comment_text(
            &old,
            &ticket,
            None,
            1_700_000_000,
            "A Person <person@example.invalid>",
        ),
    );
    rw.poll();
    let run = rw.seed_run("Ada", &ticket);
    (rw, ticket, run, old)
}

fn a_pass(checks: &mut Checks) {
    let (rw, ticket, run, old) = seeded_with_a_comment(true);
    let made = MadeHandle::default();
    let script = once(comments_and_makes_a_ticket(&ticket, &made));
    drive(&rw, Opts::new().harness(script), |dispatcher| {
        dispatcher.tick();
        checks.equal(
            "the first tick leaves the run running",
            rw.run(run).step,
            RunStep::Running,
        );
        dispatcher.tick();
    });
    let progress = rw.run(run);
    checks.equal(
        "the run passed and, with its work published, is over (Task 10)",
        (progress.step, progress.ended.clone(), progress.outcome),
        (
            RunStep::Ended,
            Some(RunEnded::Exited(0)),
            Some(RunOutcome::Published),
        ),
    );
    checks.equal("the guard was asked once", calls::guards(), 1);
    checks.that(
        "the window is kept in the store, its end not before its start",
        matches!((progress.window_began, progress.window_ended), (Some(began), Some(ended)) if ended >= began),
    );
    let made = made.borrow();
    let pass: Option<GuardPass> = progress.pass.clone();
    checks.equal(
        "the pass names the worker's new ticket",
        pass.as_ref().map(|pass| pass.new_tickets.clone()),
        Some(made.tickets.clone()),
    );
    checks.that(
        "and the commits it made",
        pass.as_ref()
            .is_some_and(|pass| pass.new_commits.len() >= 3),
    );
    checks.equal(
        "the status it began at and the one it left",
        pass.as_ref()
            .map(|pass| (pass.began.clone(), pass.status.clone())),
        Some(("open".to_owned(), "open".to_owned())),
    );
    let mut expected: Vec<(String, String, i64)> = made
        .comments
        .iter()
        .map(|(item, comment)| (item.to_string(), comment.to_string(), run))
        .collect();
    expected.sort();
    checks.equal(
        "the comments the run added are recorded as the factory's, for the ticket and for the new ticket, and the person's is not",
        rw.recorded_comments(),
        expected,
    );
    checks.that(
        "the person's comment is not among them",
        rw.recorded_comments()
            .iter()
            .all(|(_, comment, _)| *comment != old.to_string()),
    );
    let snapshot = RecordsSnapshot::load(&rw.world.store, &rw.source()).unwrap();
    checks.that(
        "every commit of the pass is recorded as the factory's, with the status the run began at",
        pass.as_ref().is_some_and(|pass| {
            pass.new_commits.iter().all(|commit| {
                snapshot.published_by_factory(*commit)
                    && snapshot.run_began_at(*commit) == Some("open".to_owned())
            })
        }),
    );
    checks.that(
        "the run's refs are deleted once its work is published",
        rw.run_refs(run).is_empty(),
    );
    checks.equal(
        "Ada still holds the ticket",
        rw.holder(&ticket),
        Some("Ada".to_owned()),
    );
}

fn a_pass_whose_records_fail(checks: &mut Checks) {
    // The pass, its comments of each ticket and its commits are one
    // transaction: a failing part of either kind leaves none of it.
    for table in ["published_commits", "published_comments"] {
        one_failing_write(checks, table);
    }
}

/// The recorded commits of runs (not the dispatcher's own, which have no run).
fn run_commits(rw: &RunWorld) -> i64 {
    rw.world
        .store
        .connection
        .query_row(
            "SELECT COUNT(*) FROM published_commits WHERE run IS NOT NULL",
            [],
            |row| row.get(0),
        )
        .unwrap()
}

fn one_failing_write(checks: &mut Checks, table: &str) {
    calls::forget();
    let (rw, ticket, run, _) = seeded_with_a_comment(true);
    let made = MadeHandle::default();
    let script = once(comments_and_makes_a_ticket(&ticket, &made));
    let connection = &rw.world.store.connection;
    let (failed, stopped, passed) = drive(&rw, Opts::new().harness(script), |dispatcher| {
        dispatcher.tick();
        connection
            .execute_batch(&format!(
                "CREATE TRIGGER failing BEFORE INSERT ON {table}
                 BEGIN SELECT RAISE(ABORT, 'no'); END;"
            ))
            .unwrap();
        let second = dispatcher.tick();
        let failed = (rw.run(run), rw.recorded_comments(), run_commits(&rw));
        connection.execute_batch("DROP TRIGGER failing").unwrap();
        dispatcher.tick();
        (
            failed,
            second.stop,
            (rw.run(run), rw.recorded_comments(), run_commits(&rw)),
        )
    });
    let when = format!("(failing in {table})");
    checks.equal(
        &format!("a failed write leaves the run at returned {when}"),
        failed.0.step,
        RunStep::Returned,
    );
    checks.equal(&format!("with no pass {when}"), failed.0.pass.clone(), None);
    checks.equal(
        &format!("no comment of either ticket and no commit of the pass recorded {when}"),
        (failed.1.len(), failed.2),
        (0, 0),
    );
    checks.equal(
        &format!("the tick stops for the store {when}"),
        stopped,
        Some(StopReason::Store),
    );
    checks.equal(
        &format!("nothing is flagged {when}"),
        rw.flagged(&ticket),
        None,
    );
    checks.equal(
        &format!("the next tick writes the pass and goes on to the end {when}"),
        (passed.0.step, passed.0.pass.is_some()),
        (RunStep::Ended, true),
    );
    checks.equal(
        &format!("with the comments of both tickets and every commit {when}"),
        (passed.1.len(), passed.2 as usize),
        (
            2,
            passed
                .0
                .pass
                .as_ref()
                .map_or(0, |pass| pass.new_commits.len()),
        ),
    );
    checks.equal(
        &format!("after checking the work again, as it was never persisted {when}"),
        calls::guards(),
        2,
    );
}

fn the_known_limit(checks: &mut Checks) {
    // `ticket(0)` is on the published primary and on its own branch, with no
    // record; tick 1's `holding` writes and publishes Ada's.
    let (rw, ticket, run, base) = seeded();
    let made = MadeHandle::default();
    let script = comments_and_makes_a_ticket(&ticket, &made);
    let ticks = drive(&rw, Opts::new().harness(script), |dispatcher| {
        vec![dispatcher.tick(), dispatcher.tick()]
    });
    refused_and_let_go(
        checks,
        &rw,
        &ticket,
        run,
        &ticks,
        ("1", "reserved_field_changed"),
        base,
    );
    checks.equal("the guard was asked once", calls::guards(), 1);
    checks.equal("no pass is stored", rw.run(run).pass, None);
    checks.that("the run's refs are kept", !rw.run_refs(run).is_empty());
    // The commit is the new ticket's, not the assigned ticket's: it is the
    // primary's older copy of the assigned ticket's file that is refused.
    let clone = rw.clone();
    let subject = rw
        .flagged(&ticket)
        .and_then(|state| state["subject"]["commit"].as_str().map(str::to_owned))
        .and_then(|text| Oid::from_str(&text).ok());
    let tip = |ticket: &ItemId| {
        clone
            .refname_to_id(&format!(
                "refs/manyhands-factory/runs/{run}/{}",
                branch_ref(ticket)
            ))
            .ok()
    };
    let new = made.borrow().tickets.first().cloned();
    checks.that(
        "the flag's commit is reached from the new ticket's returned ref and not from the assigned ticket's",
        matches!(
            (subject, new.as_ref().and_then(tip), tip(&ticket)),
            (Some(subject), Some(new_tip), Some(assigned_tip))
                if reaches(&clone, new_tip, subject) && !reaches(&clone, assigned_tip, subject)
        ),
    );
}

/// The comment the failing harness writes first is a test artefact: under
/// Cycle 07's host a `failed:harness_failed` run never ran its harness, so it
/// has no work to publish (R-17); the row pins what the dispatcher does with
/// work that is there.
fn a_host_that_fails(checks: &mut Checks) {
    let (rw, ticket, run, _) = seeded_with_a_comment(false);
    let (made, packs) = (MadeHandle::default(), Rc::default());
    let script = once(comments(&ticket, &made, HarnessEnd::Failed));
    drive(
        &rw,
        Opts::new().harness(script).packs(&packs),
        |dispatcher| {
            dispatcher.tick();
            dispatcher.tick();
        },
    );
    let progress = rw.run(run);
    checks.equal(
        "the end is what the host reported",
        progress.ended.clone(),
        Some(RunEnded::Failed("harness_failed".to_owned())),
    );
    checks.equal("pack_out was asked once", packs.get(), 1);
    checks.equal("and no longer owed", progress.pack_owed, false);
    checks.equal("the work was checked", calls::guards(), 1);
    checks.equal(
        "and passed and was published, with the comment the worker made before it failed",
        (
            progress.step,
            progress.outcome,
            rw.recorded_comments().len(),
        ),
        (RunStep::Ended, Some(RunOutcome::Published), 1),
    );
}

fn a_host_that_never_prepared(checks: &mut Checks) {
    let (rw, ticket, run, _) = seeded();
    let packs = Rc::default();
    let ticks = drive(
        &rw,
        Opts::new().host(HostKind::PrepareFails).packs(&packs),
        |dispatcher| vec![dispatcher.tick(), dispatcher.tick()],
    );
    let progress = rw.run(run);
    checks.equal(
        "the end is the host's failure",
        progress.ended.clone(),
        Some(RunEnded::Failed("prepare_failed".to_owned())),
    );
    checks.equal(
        "with no change, and the run is over",
        (progress.outcome, progress.step),
        (Some(RunOutcome::NoChange), RunStep::Ended),
    );
    checks.equal("pack_out was asked once", packs.get(), 1);
    checks.equal("the guard was not asked", calls::guards(), 0);
    checks.equal("nothing is flagged", rw.flagged(&ticket), None);
    checks.equal(
        "nothing is told under run:",
        rw.told(&rw.run_subject(&ticket)),
        None,
    );
    checks.that(
        "run_ended is printed with the end and the outcome",
        printed(&ticks, |kind| {
            matches!(kind, EventKind::RunEnded { run: number, end, outcome, .. }
                if *number == run && *end == RunEnded::Failed("prepare_failed".to_owned())
                    && *outcome == RunOutcome::NoChange)
        }),
    );
    checks.that(
        "letting go was asked for the run",
        calls::made().contains(&calls::Call::LetGo { run }),
    );
}

fn an_agent_no_longer_defined(checks: &mut Checks) {
    let (rw, ticket, run, base) = seeded();
    let ticks = drive(&rw, Opts::new(), |dispatcher| {
        let first = dispatcher.tick();
        rw.person().removes_from_primary(&agent_path(AGENT));
        rw.poll();
        vec![first, dispatcher.tick()]
    });
    refused_and_let_go(
        checks,
        &rw,
        &ticket,
        run,
        &ticks,
        ("agent", "agent_gone"),
        base,
    );
    checks.that(
        "the flag has no subject",
        rw.flagged(&ticket)
            .is_some_and(|state| state["subject"].is_null()),
    );
    checks.equal("the guard was not asked", calls::guards(), 0);
}

fn a_pack_with_a_missing_object(checks: &mut Checks) {
    let (rw, ticket, run, base) = seeded();
    let script = commits_as(FactoryIdentity::worker("Ada"));
    let ticks = drive(
        &rw,
        Opts::new().harness(script).tampering(loses_the_tree),
        |dispatcher| vec![dispatcher.tick(), dispatcher.tick()],
    );
    refused_and_let_go(
        checks,
        &rw,
        &ticket,
        run,
        &ticks,
        ("repository", "missing_object"),
        base,
    );
    checks.that(
        "the flag's subject is an object",
        rw.flagged(&ticket)
            .is_some_and(|state| state["subject"]["object"].is_string()),
    );
    checks.that("the run's refs are kept", !rw.run_refs(run).is_empty());
    checks.equal(
        "the run does not wait: the operator is told nothing under run:",
        rw.told(&rw.run_subject(&ticket)),
        None,
    );
}

/// As `a_host_that_fails`: the harness's failing end after a comment is a test
/// artefact (R-17); the row pins the pack-out's failing and the wait.
fn a_pack_out_that_fails(checks: &mut Checks) {
    let (rw, ticket, run, _) = seeded_with_a_comment(false);
    let (made, packs) = (MadeHandle::default(), Rc::default());
    let script = once(comments(&ticket, &made, HarnessEnd::Failed));
    let (waiting, passed) = drive(
        &rw,
        Opts::new().harness(script).packs(&packs).failing_packs(1),
        |dispatcher| {
            dispatcher.tick();
            dispatcher.tick();
            let waiting = (
                rw.run(run),
                packs.get(),
                calls::guards(),
                rw.told(&rw.run_subject(&ticket)),
                rw.holder(&ticket),
            );
            dispatcher.tick();
            (waiting, (rw.run(run), packs.get(), calls::guards()))
        },
    );
    checks.equal(
        "the run waits at returned, with a pack_out owed",
        (waiting.0.step, waiting.0.pack_owed),
        (RunStep::Returned, true),
    );
    checks.equal(
        "its end is the host's",
        waiting.0.ended.clone(),
        Some(RunEnded::Failed("harness_failed".to_owned())),
    );
    checks.equal("the guard was not asked yet", waiting.2, 0);
    checks.equal(
        "the operator is told once under run:, with the host's code",
        waiting.3,
        Some("pack_failed".to_owned()),
    );
    checks.equal("nothing is flagged", rw.flagged(&ticket), None);
    checks.equal(
        "Ada keeps the ticket while the run waits",
        waiting.4,
        Some("Ada".to_owned()),
    );
    checks.equal("pack_out was asked once so far", waiting.1, 1);
    checks.equal(
        "the next tick asks again, and the run is then checked",
        (passed.1, passed.2),
        (2, 1),
    );
    checks.equal(
        "and passes and ends, with nothing owed",
        (passed.0.step, passed.0.pack_owed),
        (RunStep::Ended, false),
    );
    checks.equal("still one notice", rw.notices_of("pack_failed"), 1);
}

fn a_clone_that_cannot_be_judged(checks: &mut Checks) {
    let (rw, ticket, run, _) = seeded_with_a_comment(false);
    let made = MadeHandle::default();
    let script = once(comments(&ticket, &made, HarnessEnd::Exited(0)));
    let chain = rw
        .clone()
        .path()
        .join("objects/info/commit-graphs/commit-graph-chain");
    // A commit-graph in the dispatcher's clone makes the tick skip the whole
    // repository, so it has to appear between the tick's checks and the
    // guard: when the run reports its end.
    let planted = chain.clone();
    let opts = Opts::new().harness(script).at_the_end(move || {
        fs::create_dir_all(planted.parent().unwrap()).unwrap();
        fs::write(&planted, b"").unwrap();
    });
    let (waiting, passed) = drive(&rw, opts, |dispatcher| {
        dispatcher.tick();
        dispatcher.tick();
        let waiting = (
            rw.run(run),
            calls::guards(),
            rw.told(&rw.run_subject(&ticket)),
            rw.holder(&ticket),
        );
        fs::remove_dir_all(chain.parent().unwrap()).unwrap();
        dispatcher.tick();
        (waiting, (rw.run(run), calls::guards()))
    });
    checks.equal(
        "the run waits at returned",
        waiting.0.step,
        RunStep::Returned,
    );
    checks.equal("the guard was asked and refused", waiting.1, 1);
    checks.equal(
        "the operator is told once under run:, with the guard's reason",
        waiting.2,
        Some("commit_graph".to_owned()),
    );
    checks.equal("nothing is flagged", rw.flagged(&ticket), None);
    checks.equal("nothing is persisted", waiting.0.pass.clone(), None);
    checks.equal(
        "Ada keeps the ticket while the run waits",
        waiting.3,
        Some("Ada".to_owned()),
    );
    checks.equal(
        "when the clone is put right the run is checked again, passes and ends",
        (passed.0.step, passed.1),
        (RunStep::Ended, 2),
    );
    checks.equal("still one notice", rw.notices_of("commit_graph"), 1);
}

fn an_exchange_that_fails_here(checks: &mut Checks) {
    let (rw, ticket, run, _) = seeded_with_a_comment(false);
    let made = MadeHandle::default();
    let script = once(comments(&ticket, &made, HarnessEnd::Exited(0)));
    // A lock a crashed Git left on the ref the run's work is kept under: the
    // dispatcher's own clone cannot take it in.
    let lock = rw.clone().path().join(format!(
        "refs/manyhands-factory/runs/{run}/refs/heads/main.lock"
    ));
    let (waiting, passed, notices) = drive(&rw, Opts::new().harness(script), |dispatcher| {
        dispatcher.tick();
        fs::create_dir_all(lock.parent().unwrap()).unwrap();
        fs::write(&lock, b"").unwrap();
        dispatcher.tick();
        let waiting = (
            rw.run(run),
            calls::guards(),
            rw.world
                .told()
                .into_iter()
                .filter(|(subject, _)| *subject == rw.run_subject(&ticket))
                .collect::<Vec<_>>(),
            rw.holder(&ticket),
        );
        fs::remove_file(&lock).unwrap();
        dispatcher.tick();
        (waiting, rw.run(run), rw.notices_of("exchange_unavailable"))
    });
    checks.equal(
        "the run waits at returned",
        waiting.0.step,
        RunStep::Returned,
    );
    checks.equal("the guard was not asked", waiting.1, 0);
    checks.equal(
        "one notice under run:, with the reason exchange_unavailable",
        waiting.2,
        vec![(rw.run_subject(&ticket), "exchange_unavailable".to_owned())],
    );
    checks.equal("nothing is flagged", rw.flagged(&ticket), None);
    checks.equal(
        "Ada keeps the ticket while the run waits",
        waiting.3,
        Some("Ada".to_owned()),
    );
    checks.equal(
        "the next tick, with the lock gone, goes on to a pass and the end",
        passed.step,
        RunStep::Ended,
    );
    checks.equal("and there is still one notice", notices, 1);
}

fn an_agent_paused(checks: &mut Checks) {
    let (rw, ticket, run, _) = seeded_with_a_comment(false);
    let made = MadeHandle::default();
    let script = once(comments(&ticket, &made, HarnessEnd::Exited(0)));
    let (waiting, passed) = drive(&rw, Opts::new().harness(script), |dispatcher| {
        dispatcher.tick();
        // A person changes the agent's file; the change is not approved.
        rw.person().moves_primary(&agent_path(AGENT), AGENT_CHANGED);
        rw.poll();
        dispatcher.tick();
        dispatcher.tick();
        let waiting = (
            rw.run(run),
            calls::guards(),
            rw.told(&rw.run_subject(&ticket)),
            rw.holder(&ticket),
            exchange_reads(),
        );
        // The person puts the file back as it was approved.
        rw.person().moves_primary(&agent_path(AGENT), AGENT_TEXT);
        rw.poll();
        dispatcher.tick();
        (waiting, (rw.run(run), calls::guards(), exchange_reads()))
    });
    checks.equal(
        "the run waits at returned",
        waiting.0.step,
        RunStep::Returned,
    );
    checks.equal("the guard was not asked", waiting.1, 0);
    checks.equal(
        "the exchange was not read while the run waited (F-1)",
        waiting.4,
        0,
    );
    checks.equal("nothing is flagged", rw.flagged(&ticket), None);
    checks.equal(
        "nothing is told under run: (Cycle 06's pause: notice tells the operator)",
        waiting.2,
        None,
    );
    checks.equal(
        "Ada keeps the ticket while the run waits",
        waiting.3,
        Some("Ada".to_owned()),
    );
    checks.equal(
        "when the agent runs again the run is checked, passes and ends",
        (passed.0.step, passed.1),
        (RunStep::Ended, 1),
    );
    checks.equal("and the exchange was read once", passed.2, 1);
}

/// How many times the returned exchange was read on this thread since the
/// table's last [`calls::forget`].
fn exchange_reads() -> usize {
    calls::made()
        .iter()
        .filter(|call| matches!(call, calls::Call::ExchangeRead))
        .count()
}

/// A run that makes a new ticket, beside another run (Grace's) at `step`
/// whose pass names that very ticket. What came of the first: its step, its
/// flag and how many runs there were after the first tick.
fn a_run_beside_another(step: RunStep) -> (RunStep, Option<serde_json::Value>, usize, bool) {
    let rw = RunWorld::new(&["Ada", "Grace"]);
    let (first, second) = (rw.ticket(0), rw.ticket(1));
    // Ada's ticket is as `ticket create` leaves it (decision 6); Grace has
    // nothing to take, so that her run in this world is the one seeded.
    rw.on_its_own_branch(&first);
    rw.person().moves_primary(
        &ticket_file(&second),
        &ticket_text(&second, OTHER_QUEUE, "Body.\n", None),
    );
    rw.poll();
    let run = rw.seed_run("Ada", &first);
    let made = MadeHandle::default();
    let script = once(comments_and_makes_a_ticket(&first, &made));
    let after_first = drive(&rw, Opts::new().harness(script), |dispatcher| {
        dispatcher.tick();
        let after_first = rw.runs().len();
        // Grace's run, at `step`, with a pass that names the ticket Ada's
        // worker just made.
        let new = made
            .borrow()
            .tickets
            .first()
            .cloned()
            .expect("a new ticket");
        let other = rw.seed_run("Grace", &second);
        rw.world
            .store
            .advance(
                other,
                step,
                OffsetDateTime::now_utc(),
                &StepChange {
                    ended: Some(RunEnded::Exited(0)),
                    pass: Some(GuardPass {
                        refs: Default::default(),
                        new_commits: Vec::new(),
                        new_tickets: vec![new],
                        began: "open".to_owned(),
                        status: "open".to_owned(),
                    }),
                    ..StepChange::default()
                },
            )
            .unwrap();
        dispatcher.tick();
        after_first
    });
    (
        rw.run(run).step,
        rw.flagged(&first),
        after_first,
        rw.run(run).pass.is_some(),
    )
}

fn known_ids(checks: &mut Checks) {
    let (step, flag, runs, _) = a_run_beside_another(RunStep::Passed);
    checks.equal("Ada's run is the only run after tick 1", runs, 1);
    checks.equal(
        "another run's persisted pass names the new ticket: the run is refused",
        (step, flag.as_ref().map(|state| state["reason"].clone())),
        (RunStep::Ended, Some(serde_json::json!("known_id"))),
    );
    let (_, flag, runs, pass_stored) = a_run_beside_another(RunStep::Published);
    checks.equal("Ada's run is the only run after tick 1", runs, 1);
    checks.equal(
        "a pass that is published is the index's to say: the run passes, whatever it does next",
        (pass_stored, flag),
        (true, None),
    );
}

// -- letting go -------------------------------------------------------------

fn at_letting_go(queue: &str, outcome: RunOutcome) -> (RunWorld, ItemId, i64, Oid) {
    let rw = RunWorld::new(&["Ada"]);
    let ticket = rw.ticket(0);
    let base = rw.with_branch(&ticket, queue, Some("Ada"));
    let run = rw.seed_letting_go("Ada", &ticket, outcome);
    (rw, ticket, run, base)
}

fn record_removed(
    checks: &mut Checks,
    rw: &RunWorld,
    ticket: &ItemId,
    run: i64,
    wire: &WireHandle,
    ticks: &[TickResult],
    base: Oid,
) {
    let progress = rw.run(run);
    checks.equal("the run ended", progress.step, RunStep::Ended);
    checks.equal("its hold is released", rw.holder(ticket), None);
    checks.that(
        "the record is gone from the published branch",
        rw.published_file(ticket)
            .is_some_and(|text| !text.contains("worker:")),
    );
    checks.equal(
        "and from the clone's branch, which is the published one",
        rw.local_tip(&branch_ref(ticket)),
        rw.bare_tip(&branch_ref(ticket)),
    );
    let removals: Vec<&super::OwedWrite> = progress
        .owed
        .iter()
        .filter(|owed| owed.kind == OwedKind::WorkerRecord)
        .collect();
    checks.equal("one record write was owed", removals.len(), 1);
    checks.that(
        "it was a removal, and paid",
        removals
            .first()
            .is_some_and(|owed| owed.arguments["record"].is_null() && owed.paid_at.is_some()),
    );
    checks.equal(
        "the publication was one request",
        wire.sync_requests().len(),
        1,
    );
    checks.equal(
        "and nothing is owed",
        progress
            .owed
            .iter()
            .filter(|owed| owed.paid_at.is_none())
            .count(),
        0,
    );
    let let_go = first_at(ticks, |kind| {
        matches!(kind, EventKind::LetGo { worker, repository, ticket: id }
            if worker == "Ada" && repository == REPOSITORY && id == ticket)
    });
    let ended = first_at(
        ticks,
        |kind| matches!(kind, EventKind::RunEnded { run: number, .. } if *number == run),
    );
    checks.that(
        "let_go is printed, and before run_ended",
        matches!((let_go, ended), (Some(a), Some(b)) if a < b),
    );
    checks.that("the letting go was called", {
        calls::made().contains(&calls::Call::LetGo { run })
    });
    dispatcher_commits_are_recorded(checks, rw, ticket, base);
}

pub(super) fn closed_text(ticket: &ItemId, worker: Option<&str>) -> String {
    ticket_text(ticket, "build", "Body.\n", worker).replacen(
        "\n---\n",
        "\nclosed_at: 2026-10-02T12:34:56Z\nclosed_by: Fixture <fixture@example.invalid>\n---\n",
        1,
    )
}

fn blocked_text(ticket: &ItemId, worker: Option<&str>, on: &ItemId) -> String {
    ticket_text(ticket, "build", "Body.\n", worker).replacen(
        "\n---\n",
        &format!("\ndeps: [{on}]\n---\n"),
        1,
    )
}

#[test]
fn letting_go() {
    table(&[
        (
            "a ticket closed as ticket close leaves it (the primary holds the closure, the branch is open): the hold is released, no record write, nothing published, no other run",
            a_closed_ticket,
        ),
        (
            "a flagged ticket: the record is removed and published, the hold released, let_go printed",
            a_flagged_ticket,
        ),
        (
            "a ticket whose file at the published tip matches no take alternative: let go",
            a_ticket_that_matches_nothing,
        ),
        (
            "a ticket that is no longer ready, by the index: let go",
            a_ticket_that_is_not_ready,
        ),
        (
            "a ticket that still matches is kept: nothing written, the hold stays",
            a_ticket_that_still_matches,
        ),
        (
            "a free worker whose choice is another ticket lets go of the one it holds through a release run, and takes nothing in that tick",
            a_choice_of_another_ticket,
        ),
        (
            "a worker idle because nothing matches lets go through a release run; one idle because its agent is paused or its repository skipped keeps its hold",
            an_idle_worker,
        ),
        (
            "a ticket held by a worker factory.toml no longer lists is let go through a release run, once",
            an_unlisted_worker,
        ),
        (
            "and not while that worker's run is unended",
            an_unlisted_worker_with_a_run,
        ),
        (
            "a conflict bringing in before the removal: the record is left, the hold released",
            a_conflict_before_the_removal,
        ),
        (
            "ticket_closed from the removal's publication: the request is cancelled and sent once more, the hold released",
            closed_by_the_removal,
        ),
        (
            "an owed removal of the record is sent again before the polls",
            an_owed_removal,
        ),
        (
            "a run that did not start lets go of its ticket whatever the published tip matches",
            a_run_that_did_not_start,
        ),
        (
            "a run: subject is forgotten when a run of the ticket publishes or the ticket is let go, in the order they happened, so a later wait is told and one let go after its telling is not",
            a_later_run_is_told,
        ),
        (
            "a lost lock before the removal's publication: the tick stops, nothing is sent, the run stays at letting_go and the hold is kept",
            a_lost_lock_at_letting_go,
        ),
        (
            "a busy answer to the removal's publication: it stays owed, the hold is kept, and the next tick sends it again before its polls, then releases the hold",
            a_busy_removal,
        ),
    ]);
}

fn a_closed_ticket(checks: &mut Checks) {
    let rw = RunWorld::new(&["Ada"]);
    let ticket = rw.ticket(0);
    // As `ticket close` leaves it: the closure is on the published primary,
    // and the published branch is at its open tip, naming the worker.
    let branch = rw.with_branch(&ticket, "build", Some("Ada"));
    rw.person()
        .moves_primary(&ticket_file(&ticket), &closed_text(&ticket, None));
    rw.poll();
    let run = rw.seed_letting_go("Ada", &ticket, RunOutcome::Published);
    let wire = WireHandle::default();
    let ticks = drive(&rw, Opts::new().wire(&wire), |dispatcher| {
        vec![dispatcher.tick()]
    });
    let progress = rw.run(run);
    checks.equal("the run ended", progress.step, RunStep::Ended);
    checks.equal("the hold is released", rw.holder(&ticket), None);
    checks.equal(
        "no record write was owed",
        progress
            .owed
            .iter()
            .filter(|owed| owed.kind == OwedKind::WorkerRecord)
            .count(),
        0,
    );
    checks.equal("nothing was synchronized", wire.syncs().len(), 0);
    checks.equal(
        "the published branch is as it was",
        rw.bare_tip(&branch_ref(&ticket)),
        Some(branch),
    );
    checks.equal("no release run and no other run began", rw.runs().len(), 1);
    checks.that(
        "let_go is printed",
        printed(&ticks, |kind| matches!(kind, EventKind::LetGo { .. })),
    );
}

fn a_flagged_ticket(checks: &mut Checks) {
    let (rw, ticket, run, base) = at_letting_go("build", RunOutcome::Refused);
    rw.world
        .store
        .update_ticket_state(
            &rw.source(),
            &ticket,
            &TicketChange::Flag(TicketFlag {
                run,
                rule: "1".to_owned(),
                reason: "author_not_worker".to_owned(),
                subject: None,
            }),
        )
        .unwrap();
    let wire = WireHandle::default();
    let ticks = drive(&rw, Opts::new().wire(&wire), |dispatcher| {
        vec![dispatcher.tick()]
    });
    record_removed(checks, &rw, &ticket, run, &wire, &ticks, base);
    checks.that(
        "the flag stays for a person to clear",
        rw.flagged(&ticket).is_some(),
    );
}

fn a_ticket_that_matches_nothing(checks: &mut Checks) {
    let (rw, ticket, run, base) = at_letting_go(OTHER_QUEUE, RunOutcome::Published);
    let wire = WireHandle::default();
    let ticks = drive(&rw, Opts::new().wire(&wire), |dispatcher| {
        vec![dispatcher.tick()]
    });
    record_removed(checks, &rw, &ticket, run, &wire, &ticks, base);
}

fn a_ticket_that_is_not_ready(checks: &mut Checks) {
    let rw = RunWorld::new(&["Ada"]);
    let (ticket, blocker) = (rw.ticket(0), rw.ticket(1));
    // The blocker is open, in another queue: it blocks, and Ada's choice is
    // not it.
    rw.person().moves_primary(
        &ticket_file(&blocker),
        &ticket_text(&blocker, OTHER_QUEUE, "Body.\n", None),
    );
    rw.person().moves_primary(
        &ticket_file(&ticket),
        &blocked_text(&ticket, None, &blocker),
    );
    let base = rw.person().commit(
        &branch_ref(&ticket),
        &[(
            ticket_file(&ticket),
            blocked_text(&ticket, Some("Ada"), &blocker),
        )],
    );
    rw.poll();
    let run = rw.seed_letting_go("Ada", &ticket, RunOutcome::Published);
    let wire = WireHandle::default();
    let ticks = drive(&rw, Opts::new().wire(&wire), |dispatcher| {
        vec![dispatcher.tick()]
    });
    record_removed(checks, &rw, &ticket, run, &wire, &ticks, base);
}

fn a_ticket_that_still_matches(checks: &mut Checks) {
    let (rw, ticket, run, _base) = at_letting_go("build", RunOutcome::Published);
    let published = rw.bare_tip(&branch_ref(&ticket));
    let wire = WireHandle::default();
    let ticks = drive(&rw, Opts::new().wire(&wire), |dispatcher| {
        vec![dispatcher.tick()]
    });
    let progress = rw.run(run);
    checks.equal("the run ended", progress.step, RunStep::Ended);
    checks.that(
        "with run_ended printed",
        printed(&ticks, |kind| {
            matches!(kind, EventKind::RunEnded { run: number, outcome, .. }
                if *number == run && *outcome == RunOutcome::Published)
        }),
    );
    checks.equal(
        "Ada still holds the ticket",
        rw.holder(&ticket),
        Some("Ada".to_owned()),
    );
    checks.that(
        "no record write was owed",
        !progress
            .owed
            .iter()
            .any(|owed| owed.kind == OwedKind::WorkerRecord),
    );
    checks.equal(
        "the published branch is as it was",
        rw.bare_tip(&branch_ref(&ticket)),
        published,
    );
    checks.that(
        "nothing was let go",
        !printed(&ticks, |kind| matches!(kind, EventKind::LetGo { .. })),
    );
}

pub(super) fn released(
    checks: &mut Checks,
    rw: &RunWorld,
    (worker, agent): (&str, &str),
    ticket: &ItemId,
    ticks: &[TickResult],
    base: Oid,
) {
    let runs: Vec<RunProgress> = rw
        .runs()
        .into_iter()
        .filter(|run| run.kind == RunKind::Release)
        .collect();
    checks.equal("one release run", runs.len(), 1);
    let Some(run) = runs.first() else { return };
    checks.equal(
        "of this worker and ticket, with the agent of the worker's last run on it",
        (run.worker.clone(), run.ticket.clone(), run.agent.clone()),
        (worker.to_owned(), ticket.clone(), agent.to_owned()),
    );
    checks.equal(
        "it ended not_started, with the outcome released",
        (run.step, run.ended.clone(), run.outcome),
        (
            RunStep::Ended,
            Some(RunEnded::NotStarted),
            Some(RunOutcome::Released),
        ),
    );
    checks.that(
        "the hold is released (another worker may have taken the ticket since, in the same tick)",
        rw.holder(ticket).as_deref() != Some(worker),
    );
    checks.that(
        "the record is gone from the published branch",
        rw.published_file(ticket)
            .is_some_and(|text| !text.contains(&format!("worker: {worker}"))),
    );
    let let_go = first_at(ticks, |kind| {
        matches!(kind, EventKind::LetGo { worker: who, ticket: id, .. }
            if who == worker && id == ticket)
    });
    let ended = first_at(ticks, |kind| {
        matches!(kind, EventKind::RunEnded { run: number, outcome, .. }
            if *number == run.run && *outcome == RunOutcome::Released)
    });
    checks.that(
        "let_go and run_ended are printed, in that order",
        matches!((let_go, ended), (Some(a), Some(b)) if a < b),
    );
    dispatcher_commits_are_recorded(checks, rw, ticket, base);
}

fn a_choice_of_another_ticket(checks: &mut Checks) {
    let rw = RunWorld::new(&["Ada"]);
    let (first, second) = (rw.ticket(0), rw.ticket(1));
    let base = rw.with_branch(&first, OTHER_QUEUE, Some("Ada"));
    rw.person().adds_ticket(&second);
    rw.world
        .store
        .update_ticket_state(
            &rw.source(),
            &first,
            &TicketChange::Hold {
                worker: "Ada".to_owned(),
                since: OffsetDateTime::now_utc(),
            },
        )
        .unwrap();
    let (ticks, after_first, after_second) = drive(&rw, Opts::new(), |dispatcher| {
        let one = dispatcher.tick();
        let after_first = (rw.runs().len(), rw.holder(&second));
        let two = dispatcher.tick();
        (
            vec![one, two],
            after_first,
            (rw.runs().len(), rw.holder(&second)),
        )
    });
    released(checks, &rw, ("Ada", AGENT), &first, &ticks, base);
    checks.equal(
        "Ada took nothing in the tick that let go: no run but the release, no hold on the other ticket",
        after_first,
        (1, None),
    );
    checks.equal(
        "she takes the other ticket at the next tick",
        after_second,
        (2, Some("Ada".to_owned())),
    );
}

fn an_idle_worker(checks: &mut Checks) {
    // Nothing matches: the ticket she holds left the queue, and no other
    // ticket is there.
    {
        let rw = RunWorld::new(&["Ada"]);
        let ticket = rw.ticket(0);
        let base = rw.with_branch(&ticket, OTHER_QUEUE, Some("Ada"));
        rw.world
            .store
            .update_ticket_state(
                &rw.source(),
                &ticket,
                &TicketChange::Hold {
                    worker: "Ada".to_owned(),
                    since: OffsetDateTime::now_utc(),
                },
            )
            .unwrap();
        let ticks = drive(&rw, Opts::new(), |dispatcher| vec![dispatcher.tick()]);
        released(checks, &rw, ("Ada", AGENT), &ticket, &ticks, base);
        checks.equal(
            "she took nothing: the release is the only run",
            rw.runs().len(),
            1,
        );
    }
    // Paused: the agent's file waits for approval, and the hold is kept.
    {
        let rw = RunWorld::new(&["Ada"]);
        let ticket = rw.ticket(0);
        rw.with_branch(&ticket, "build", Some("Ada"));
        rw.world
            .store
            .update_ticket_state(
                &rw.source(),
                &ticket,
                &TicketChange::Hold {
                    worker: "Ada".to_owned(),
                    since: OffsetDateTime::now_utc(),
                },
            )
            .unwrap();
        rw.person().moves_primary(&agent_path(AGENT), AGENT_CHANGED);
        rw.poll();
        let wire = WireHandle::default();
        drive(&rw, Opts::new().wire(&wire), |dispatcher| {
            dispatcher.tick();
        });
        checks.equal(
            "a worker whose agent is paused keeps her hold, and no run begins",
            (rw.holder(&ticket), rw.runs().len(), wire.syncs().len()),
            (Some("Ada".to_owned()), 0, 0),
        );
    }
    // Skipped: the clone's remote is no longer the one `factory.toml` lists.
    {
        let rw = RunWorld::new(&["Ada"]);
        let ticket = rw.ticket(0);
        rw.with_branch(&ticket, "build", Some("Ada"));
        rw.world
            .store
            .update_ticket_state(
                &rw.source(),
                &ticket,
                &TicketChange::Hold {
                    worker: "Ada".to_owned(),
                    since: OffsetDateTime::now_utc(),
                },
            )
            .unwrap();
        rw.clone()
            .remote_set_url("origin", "ssh://git@example.invalid/changed.git")
            .unwrap();
        let wire = WireHandle::default();
        drive(&rw, Opts::new().wire(&wire), |dispatcher| {
            dispatcher.tick();
        });
        checks.equal(
            "a worker whose repository is skipped keeps her hold, and no run begins",
            (rw.holder(&ticket), rw.runs().len(), wire.syncs().len()),
            (Some("Ada".to_owned()), 0, 0),
        );
    }
}

fn an_unlisted_worker(checks: &mut Checks) {
    // A ticket Zed holds that matches nothing, and Zed has no run on it: the
    // release run's agent is the empty name.
    {
        let rw = RunWorld::new(&["Ada"]);
        let ticket = rw.ticket(0);
        let base = rw.with_branch(&ticket, OTHER_QUEUE, Some("Zed"));
        rw.world
            .store
            .update_ticket_state(
                &rw.source(),
                &ticket,
                &TicketChange::Hold {
                    worker: "Zed".to_owned(),
                    since: OffsetDateTime::now_utc(),
                },
            )
            .unwrap();
        let ticks = drive(&rw, Opts::new(), |dispatcher| {
            vec![dispatcher.tick(), dispatcher.tick(), dispatcher.tick()]
        });
        released(checks, &rw, ("Zed", ""), &ticket, &ticks, base);
        checks.equal("only once: no other run ever began", rw.runs().len(), 1);
    }
    // A ticket Zed holds that still matches the agent of his last run on it:
    // a release run lets go always.
    {
        let rw = RunWorld::new(&["Ada"]);
        let ticket = rw.ticket(0);
        let base = rw.with_branch(&ticket, "build", Some("Zed"));
        let last = rw.seed_run("Zed", &ticket);
        rw.world
            .store
            .advance(
                last,
                RunStep::Ended,
                OffsetDateTime::now_utc(),
                &StepChange {
                    ended: Some(RunEnded::Exited(0)),
                    outcome: Some(RunOutcome::Published),
                    ..StepChange::default()
                },
            )
            .unwrap();
        let ticks = drive(&rw, Opts::new(), |dispatcher| vec![dispatcher.tick()]);
        released(checks, &rw, ("Zed", AGENT), &ticket, &ticks, base);
    }
}

fn an_unlisted_worker_with_a_run(checks: &mut Checks) {
    let rw = RunWorld::new(&["Ada"]);
    let ticket = rw.ticket(0);
    rw.with_published_branch(&ticket);
    let run = rw.seed_run("Zed", &ticket);
    drive(&rw, Opts::new(), |dispatcher| {
        dispatcher.tick();
    });
    checks.equal(
        "the run is carried on, though its worker is not listed",
        rw.run(run).step,
        RunStep::Running,
    );
    checks.that(
        "no release run was asked for while it is unended",
        !calls::made()
            .iter()
            .any(|call| matches!(call, calls::Call::Release { .. })),
    );
    checks.equal("and none began", rw.runs().len(), 1);
    checks.equal(
        "Zed still holds the ticket",
        rw.holder(&ticket),
        Some("Zed".to_owned()),
    );
}

fn a_conflict_before_the_removal(checks: &mut Checks) {
    let (rw, ticket, run, _base) = at_letting_go("build", RunOutcome::Refused);
    rw.world
        .store
        .update_ticket_state(
            &rw.source(),
            &ticket,
            &TicketChange::Flag(TicketFlag {
                run,
                rule: "1".to_owned(),
                reason: "author_not_worker".to_owned(),
                subject: None,
            }),
        )
        .unwrap();
    let person = rw.person();
    person.commits_locally(
        &ticket,
        &ticket_text(&ticket, "build", "Words of the clone's.\n", Some("Ada")),
    );
    let published = person.commit(
        &branch_ref(&ticket),
        &[(
            ticket_file(&ticket),
            ticket_text(&ticket, "build", "Words of the remote's.\n", Some("Ada")),
        )],
    );
    let (wire, local_before) = (WireHandle::default(), rw.local_tip(&branch_ref(&ticket)));
    let ticks = drive(&rw, Opts::new().wire(&wire), |dispatcher| {
        vec![dispatcher.tick()]
    });
    let progress = rw.run(run);
    checks.equal("the run ended", progress.step, RunStep::Ended);
    checks.equal("the hold is released", rw.holder(&ticket), None);
    checks.that(
        "the record is left on the published branch",
        rw.published_file(&ticket)
            .is_some_and(|text| text.contains("worker:")),
    );
    checks.equal(
        "which is as the person left it",
        rw.bare_tip(&branch_ref(&ticket)),
        Some(published),
    );
    checks.equal("nothing was synchronized", wire.syncs().len(), 0);
    checks.equal(
        "no conflict was written to the clone's branch",
        rw.local_tip(&branch_ref(&ticket)),
        local_before,
    );
    checks.equal("the ticket is not parked by it", rw.parked(&ticket), None);
    checks.that(
        "let_go is printed: the hold is released",
        printed(&ticks, |kind| matches!(kind, EventKind::LetGo { .. })),
    );
}

fn closed_by_the_removal(checks: &mut Checks) {
    let (rw, ticket, run, _base) = at_letting_go("build", RunOutcome::Refused);
    rw.world
        .store
        .update_ticket_state(
            &rw.source(),
            &ticket,
            &TicketChange::Flag(TicketFlag {
                run,
                rule: "1".to_owned(),
                reason: "author_not_worker".to_owned(),
                subject: None,
            }),
        )
        .unwrap();
    let wire = WireHandle::default();
    wire.answer([
        Answer::Instead(ResultCode::TicketClosed),
        Answer::Instead(ResultCode::Cancelled),
    ]);
    let ticks = drive(&rw, Opts::new().wire(&wire), |dispatcher| {
        vec![dispatcher.tick()]
    });
    checks.equal(
        "sent, cancelled, sent once more",
        sends(&wire),
        vec![("sync", 1), ("cancel", 1), ("sync", 1)],
    );
    let progress = rw.run(run);
    checks.equal(
        "the synchronization is paid, and nothing is owed",
        progress
            .owed
            .iter()
            .filter(|owed| owed.paid_at.is_none())
            .count(),
        0,
    );
    checks.equal("the run ended", progress.step, RunStep::Ended);
    checks.equal("the hold is released", rw.holder(&ticket), None);
    checks.equal(
        "the operator is told nothing under run:",
        rw.told(&rw.run_subject(&ticket)),
        None,
    );
    checks.that(
        "let_go is printed",
        printed(&ticks, |kind| matches!(kind, EventKind::LetGo { .. })),
    );
}

fn an_owed_removal(checks: &mut Checks) {
    let (rw, ticket, run, _) = at_letting_go("build", RunOutcome::Refused);
    rw.world
        .store
        .update_ticket_state(
            &rw.source(),
            &ticket,
            &TicketChange::Flag(TicketFlag {
                run,
                rule: "1".to_owned(),
                reason: "author_not_worker".to_owned(),
                subject: None,
            }),
        )
        .unwrap();
    let seq = rw
        .world
        .store
        .owe(
            run,
            OwedKind::WorkerRecord,
            &OperationId::new().to_string(),
            &run::worker_record_arguments(&ticket, None, None),
        )
        .unwrap();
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
                .map(|progress| {
                    progress
                        .owed
                        .iter()
                        .any(|owed| owed.seq == seq && owed.paid_at.is_some())
                });
            *seen.borrow_mut() = Some((person.local_file(&ticket), paid));
        });
    }
    drive(&rw, Opts::new().wire(&wire), |dispatcher| {
        dispatcher.tick();
    });
    let (file, paid) = seen.borrow().clone().expect("a poll was sent");
    checks.that(
        "the record is out of the ticket's file before the first poll",
        !file.contains("worker:"),
    );
    checks.equal("and the write is paid", paid, Some(true));
    // The removal `pay_owed` made is still published, in one request, once
    // the file no longer names Ada.
    checks.that(
        "the removal is published at the end of the tick",
        rw.published_file(&ticket)
            .is_some_and(|text| !text.contains("worker:")),
    );
    checks.equal("in one request", wire.sync_requests().len(), 1);
    checks.equal(
        "the hold is released and the run ended",
        (rw.holder(&ticket), rw.run(run).step),
        (None, RunStep::Ended),
    );
    checks.equal(
        "and no second removal was written",
        rw.run(run)
            .owed
            .iter()
            .filter(|owed| owed.kind == OwedKind::WorkerRecord)
            .count(),
        1,
    );
}

fn a_lost_lock_at_letting_go(checks: &mut Checks) {
    let (rw, ticket, run, base) = at_letting_go("build", RunOutcome::Refused);
    rw.world
        .store
        .update_ticket_state(
            &rw.source(),
            &ticket,
            &TicketChange::Flag(TicketFlag {
                run,
                rule: "1".to_owned(),
                reason: "author_not_worker".to_owned(),
                subject: None,
            }),
        )
        .unwrap();
    let wire = WireHandle::default();
    // The tick's polls are two: its own, and the letting go's.
    {
        let person = rw.person();
        wire.before_poll(2, move || person.takes_the_lock());
    }
    let ticks = drive(&rw, Opts::new().wire(&wire), |dispatcher| {
        vec![dispatcher.tick()]
    });
    checks.equal(
        "the tick stops: the lock is lost",
        ticks.first().and_then(|tick| tick.stop),
        Some(StopReason::LockLost),
    );
    checks.equal("no synchronization is sent", wire.syncs().len(), 0);
    checks.equal(
        "the run stays at letting_go",
        rw.run(run).step,
        RunStep::LettingGo,
    );
    checks.equal(
        "Ada still holds the ticket",
        rw.holder(&ticket),
        Some("Ada".to_owned()),
    );
    checks.equal(
        "the published branch is as it was",
        rw.bare_tip(&branch_ref(&ticket)),
        Some(base),
    );
}

fn a_busy_removal(checks: &mut Checks) {
    let (rw, ticket, run, _) = at_letting_go("build", RunOutcome::Refused);
    rw.world
        .store
        .update_ticket_state(
            &rw.source(),
            &ticket,
            &TicketChange::Flag(TicketFlag {
                run,
                rule: "1".to_owned(),
                reason: "author_not_worker".to_owned(),
                subject: None,
            }),
        )
        .unwrap();
    let wire = WireHandle::default();
    wire.answer([Answer::Instead(ResultCode::Busy)]);
    let (waiting, mark) = drive(&rw, Opts::new().wire(&wire), |dispatcher| {
        dispatcher.tick();
        let waiting = (
            rw.run(run).step,
            rw.holder(&ticket),
            unpaid(&rw.run(run), OwedKind::Sync),
        );
        let mark = wire.log().len();
        dispatcher.tick();
        (waiting, mark)
    });
    checks.equal(
        "after a busy answer the run waits at letting_go with the synchronization owed and the hold kept",
        waiting,
        (RunStep::LettingGo, Some("Ada".to_owned()), 1),
    );
    let log = wire.log();
    checks.that(
        "the next tick sends the same request again before any poll",
        matches!(log.get(mark), Some(Sent::Sync { .. })),
    );
    checks.equal("under one request", wire.sync_requests().len(), 1);
    checks.equal(
        "then the run ends and the hold is released",
        (rw.run(run).step, rw.holder(&ticket)),
        (RunStep::Ended, None),
    );
    checks.that(
        "with the record gone from the published branch",
        rw.published_file(&ticket)
            .is_some_and(|text| !text.contains("worker:")),
    );
}

fn a_run_that_did_not_start(checks: &mut Checks) {
    let (rw, ticket, run, _) = seeded();
    rw.person().moves_primary(&agent_path(AGENT), AGENT_CHANGED);
    rw.poll();
    let (starts, wire) = (Rc::default(), WireHandle::default());
    let before = rw.local_tip(&branch_ref(&ticket));
    let ticks = drive(&rw, Opts::new().starts(&starts).wire(&wire), |dispatcher| {
        vec![dispatcher.tick()]
    });
    let progress = rw.run(run);
    checks.equal(
        "the run ended not_started, with no change",
        (progress.step, progress.ended.clone(), progress.outcome),
        (
            RunStep::Ended,
            Some(RunEnded::NotStarted),
            Some(RunOutcome::NoChange),
        ),
    );
    checks.equal(
        "the ticket's file may still match, but the hold is released",
        rw.holder(&ticket),
        None,
    );
    checks.that(
        "let_go is printed",
        printed(&ticks, |kind| matches!(kind, EventKind::LetGo { .. })),
    );
    checks.equal("no host was started", starts.borrow().len(), 0);
    // There was no record to remove, and the branch holds nothing its
    // published copy lacks: letting go only releases the hold (ruling 9-12).
    checks.equal("nothing was synchronized", wire.syncs().len(), 0);
    checks.equal(
        "and the clone's branch is unchanged",
        rw.local_tip(&branch_ref(&ticket)),
        before,
    );
}

fn a_later_run_is_told(checks: &mut Checks) {
    // (a) A run of the ticket publishes, and a later run's wait for the same
    // reason is told again.
    {
        let (rw, ticket, _, _) = seeded();
        let skew = Arc::new(SkewClock::default());
        let opts = Opts::new().host(HostKind::Refusing).skew(&skew);
        let counts = drive(&rw, opts, |dispatcher| {
            dispatcher.tick();
            let first = rw.notices_of("prepare_failed");
            // A person removes Ada's record on the published branch: the next
            // run writes and publishes it again, then fails to start.
            rw.person()
                .pushes_ticket(&ticket, "build", "Body.\n", false);
            // The two failures in a row put Ada in backoff for 30 minutes
            // (K-8): the clock passes it before the second tick.
            skew.skip(1805);
            dispatcher.tick();
            (first, rw.notices_of("prepare_failed"))
        });
        checks.equal(
            "a wait told once; after a run of the ticket publishes, the same wait is told again",
            counts,
            (1, 2),
        );
    }
    // (b) The order inside one tick: the run's wait is told, then its ticket
    // is let go, which forgets the subject: one notice, and nothing is
    // remembered as told.
    {
        let (rw, ticket, _, _) = seeded();
        let wire = WireHandle::default();
        {
            // The tick's polls: its own, the run's at `holding`, and the
            // letting go's: a person takes the ticket out of the queue just
            // before the last.
            let person = rw.person();
            let ticket = ticket.clone();
            wire.before_poll(3, move || {
                person.pushes_ticket(&ticket, OTHER_QUEUE, "Body.\n", false);
            });
        }
        drive(
            &rw,
            Opts::new().host(HostKind::Refusing).wire(&wire),
            |dispatcher| {
                dispatcher.tick();
            },
        );
        checks.equal("the wait was told once", rw.notices_of("prepare_failed"), 1);
        checks.equal(
            "and the subject is forgotten after it, as the ticket was let go after the telling",
            rw.told(&rw.run_subject(&ticket)),
            None,
        );
        checks.equal("the hold is released", rw.holder(&ticket), None);
    }
}

/// A workflow that reserves `priority`, which the approved one does not.
const WORKFLOW_RESERVING_PRIORITY: &str = "statuses = [\"open\", \"review_ready\", \"merge_approved\"]\napproval = \"merge_approved\"\nreserved_fields = [\"priority\"]\nserves = [\"ssh://git@example.invalid/alpha.git\"]\n";

/// A worker that sets its ticket's priority, which only a workflow that
/// reserves the field forbids.
fn sets_a_priority(ticket: &ItemId) -> Script {
    let ticket = ticket.clone();
    Box::new(move |invocation, service| {
        let repository = service.resolve_repository(&invocation.root).unwrap();
        let observation = service
            .show_item(&repository, &ticket)
            .unwrap()
            .observation
            .unwrap();
        let code = work(
            service,
            Mutation::TicketSave(TicketSaveInput {
                root: invocation.root.clone(),
                id: ticket.clone(),
                draft: TicketDraft {
                    title: "Build it".to_owned(),
                    ticket_type: "task".to_owned(),
                    status: "open".to_owned(),
                    project: None,
                    team: None,
                    body: "Body.\n".to_owned(),
                },
                deps: RelationshipWrite::Unchanged,
                parent: RelationshipWrite::Unchanged,
                observation,
                metadata: Default::default(),
                fields: TicketFieldsWrite {
                    priority: RelationshipWrite::Set(2),
                    ..TicketFieldsWrite::default()
                },
            }),
        );
        assert_eq!(code, ResultCode::Ok, "the worker's save (fixture)");
        HarnessEnd::Exited(0)
    })
}

fn a_workflow_fetched_in_the_tick(checks: &mut Checks) {
    let rw = RunWorld::new(&["Ada", "Grace"]);
    let (first, second) = (rw.ticket(0), rw.ticket(1));
    rw.with_published_branch(&first);
    rw.person().adds_ticket(&second);
    rw.poll();
    // Ada's run has the lower ID and waits at `holding` in tick 1, so that it
    // polls again in tick 2, before Grace's run is read.
    let _ada = rw.seed_run("Ada", &first);
    let grace = rw.seed_run("Grace", &second);
    let wire = WireHandle::default();
    wire.answer([
        Answer::Instead(ResultCode::RecoveryRequired),
        Answer::Instead(ResultCode::Cancelled),
    ]);
    let script = once(sets_a_priority(&second));
    drive(&rw, Opts::new().harness(script).wire(&wire), |dispatcher| {
        dispatcher.tick();
        checks.equal(
            "Grace's run is running after tick 1",
            rw.run(grace).step,
            RunStep::Running,
        );
        // A person changes the workflow, which nobody approved; Ada's poll
        // in tick 2 fetches it, after the tick read the definitions.
        let person = rw.person();
        wire.before_poll(wire.polls() + 1, move || {
            person.moves_primary(super::WORKFLOW_PATH, WORKFLOW_RESERVING_PRIORITY);
        });
        dispatcher.tick();
    });
    checks.that(
        "the unapproved workflow was fetched in tick 2 (fixture)",
        file_at(
            &rw.clone(),
            "refs/remotes/origin/main",
            super::WORKFLOW_PATH,
        )
        .is_some_and(|text| text.contains("reserved_fields")),
    );
    checks.equal(
        "Grace's run is judged by the approved workflow, which does not reserve priority: it passes and ends",
        (rw.run(grace).step, rw.flagged(&second)),
        (RunStep::Ended, None),
    );
    checks.equal("the guard was asked once", calls::guards(), 1);
}

fn a_failed_write_keeps_the_hosts_end(checks: &mut Checks) {
    let (rw, ticket, run, _) = seeded_with_a_comment(false);
    let made = MadeHandle::default();
    let script = once(comments(&ticket, &made, HarnessEnd::Exited(0)));
    let connection = &rw.world.store.connection;
    let (failed, passed) = drive(&rw, Opts::new().harness(script), |dispatcher| {
        dispatcher.tick();
        connection
            .execute_batch(
                "CREATE TRIGGER no_return BEFORE UPDATE ON run_progress
                 WHEN NEW.step = 'returned' BEGIN SELECT RAISE(ABORT, 'no'); END;",
            )
            .unwrap();
        let second = dispatcher.tick();
        let failed = (rw.run(run).step, second.stop);
        connection.execute_batch("DROP TRIGGER no_return").unwrap();
        dispatcher.tick();
        (failed, rw.run(run))
    });
    checks.equal(
        "a failed write leaves the run running, and the tick stops for the store",
        failed,
        (RunStep::Running, Some(StopReason::Store)),
    );
    checks.equal(
        "the next tick still has the host's end, reads the results and goes on to the end",
        (passed.step, passed.ended),
        (RunStep::Ended, Some(RunEnded::Exited(0))),
    );
}

/// Known Limit of Cycle 06b: an I/O error reading the dispatcher's own clone
/// (here `objects/info` cannot be searched) is the guard's repository rule
/// `unreadable`, which R-26 does not count among the clone-state reasons, so
/// it flags the ticket like any other refusal; a person clears the flag.
fn a_clone_that_cannot_be_read(checks: &mut Checks) {
    use std::os::unix::fs::PermissionsExt;
    let (rw, ticket, run, _) = seeded_with_a_comment(false);
    let base = rw.bare_tip(&branch_ref(&ticket)).unwrap();
    let made = MadeHandle::default();
    let script = comments(&ticket, &made, HarnessEnd::Exited(0));
    let folder = rw.clone().path().join("objects/info");
    let planted = folder.clone();
    let opts = Opts::new().harness(script).at_the_end(move || {
        fs::set_permissions(&planted, fs::Permissions::from_mode(0o000)).unwrap();
    });
    let ticks = drive(&rw, opts, |dispatcher| {
        let first = dispatcher.tick();
        let second = dispatcher.tick();
        // The folder is readable again, so that letting go of the flagged
        // ticket can finish if the unreadable one stopped it.
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
        vec![first, second, dispatcher.tick()]
    });
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
    // The flag, the let-go, the one flag notice and nothing of the run
    // published, as for every refusal.
    refused_and_let_go(
        checks,
        &rw,
        &ticket,
        run,
        &ticks,
        ("repository", "unreadable"),
        base,
    );
    checks.equal("the guard was asked once", calls::guards(), 1);
    checks.equal("no pass is stored", rw.run(run).pass, None);
    checks.equal(
        "the run did not wait: nothing is told under run:",
        rw.told(&rw.run_subject(&ticket)),
        None,
    );
}

fn a_nul_in_a_header(checks: &mut Checks) {
    let (rw, ticket, run, base) = seeded();
    let script = commits_with_a_nul_in_a_header(FactoryIdentity::worker("Ada"));
    let ticks = drive(&rw, Opts::new().harness(script), |dispatcher| {
        vec![dispatcher.tick(), dispatcher.tick()]
    });
    refused_and_let_go(
        checks,
        &rw,
        &ticket,
        run,
        &ticks,
        ("repository", "unreadable"),
        base,
    );
    checks.that(
        "the flag names the commit",
        rw.flagged(&ticket)
            .is_some_and(|state| state["subject"]["commit"].is_string()),
    );
    checks.equal("the guard was asked once", calls::guards(), 1);
    checks.equal("no pass is stored", rw.run(run).pass, None);
    checks.that("the run's refs are kept", !rw.run_refs(run).is_empty());
    checks.equal(
        "the run does not wait: nothing is told under run:",
        rw.told(&rw.run_subject(&ticket)),
        None,
    );
}

// -- after a run: adoption, bringing in, publishing and parks ---------------

/// The agent that takes tickets in queue `build` that are `open` only, and may
/// set `review_ready`.
pub(super) const AGENT_TAKING_OPEN: &str = "---\nharness: claude\nmay_set: [review_ready]\ntake:\n  - queue: [build]\n    status: [open]\n---\nWork on {ticket}.\n";

/// A world whose ticket is published on its own branch naming `worker`, so
/// that the run's first tick writes and publishes nothing, with a run of the
/// worker's at `holding`. With `own_branch_only` the ticket is as `ticket
/// create` leaves it, on its own published branch and not on the published
/// primary (decision 6: the guard passes a run that makes a new ticket only
/// then); otherwise it is on both.
fn assigned_in(rw: RunWorld, worker: &str, own_branch_only: bool) -> (RunWorld, ItemId, i64, Oid) {
    let ticket = rw.ticket(0);
    if own_branch_only {
        rw.person().removes_from_primary(&ticket_file(&ticket));
    }
    let base = rw.with_branch(&ticket, "build", Some(worker));
    let run = rw.seed_run(worker, &ticket);
    (rw, ticket, run, base)
}

pub(super) fn assigned(own_branch_only: bool) -> (RunWorld, ItemId, i64, Oid) {
    assigned_in(RunWorld::new(&["Ada"]), "Ada", own_branch_only)
}

/// The run's step, end and outcome.
pub(super) fn ended_as(
    checks: &mut Checks,
    rw: &RunWorld,
    run: i64,
    end: RunEnded,
    outcome: RunOutcome,
) {
    let progress = rw.run(run);
    checks.equal(
        "the run is over, with the host's end and the outcome",
        (progress.step, progress.ended, progress.outcome),
        (RunStep::Ended, Some(end), Some(outcome)),
    );
}

/// No write of the run is owed.
pub(super) fn nothing_owed(checks: &mut Checks, rw: &RunWorld, run: i64) {
    checks.equal(
        "no write is owed",
        rw.run(run)
            .owed
            .iter()
            .filter(|owed| owed.paid_at.is_none())
            .count(),
        0,
    );
}

/// The run's refs are kept for a person to look at, or deleted.
pub(super) fn refs_are(checks: &mut Checks, rw: &RunWorld, run: i64, kept: bool) {
    checks.equal(
        if kept {
            "the run's refs are kept"
        } else {
            "the run's refs are deleted"
        },
        !rw.run_refs(run).is_empty(),
        kept,
    );
}

/// The notices written so far, by reason.
pub(super) fn notice_reasons(rw: &RunWorld) -> Vec<String> {
    rw.world
        .notices()
        .iter()
        .map(|notice| notice["reason"].as_str().unwrap_or_default().to_owned())
        .collect()
}

/// What the store holds as told under a `flag:`, `park:` or `run:` subject.
pub(super) fn told_runs(rw: &RunWorld) -> Vec<(String, String)> {
    rw.world
        .told()
        .into_iter()
        .filter(|(subject, _)| {
            ["flag:", "park:", "run:"]
                .iter()
                .any(|prefix| subject.starts_with(prefix))
        })
        .collect()
}

/// What `events` print about `run` and its ticket, as a word each, in order.
pub(super) fn run_events(events: &[Event], run: i64, ticket: &ItemId) -> Vec<&'static str> {
    events
        .iter()
        .filter_map(|event| match &event.kind {
            EventKind::RunStarted { run: number, .. } if *number == run => Some("run_started"),
            EventKind::Published { run: number, .. } if *number == run => Some("published"),
            EventKind::RunEnded { run: number, .. } if *number == run => Some("run_ended"),
            EventKind::Parked { run: number, .. } if *number == run => Some("parked"),
            EventKind::Flagged { run: number, .. } if *number == run => Some("flagged"),
            EventKind::LetGo { ticket: id, .. } if id == ticket => Some("let_go"),
            _ => None,
        })
        .collect()
}

/// The `commits` of the `published` event of `run`.
fn published_commits(events: &[Event], run: i64) -> Option<usize> {
    events.iter().find_map(|event| match &event.kind {
        EventKind::Published {
            run: number,
            commits,
            ..
        } if *number == run => Some(*commits),
        _ => None,
    })
}

/// The repository and ticket of the `published` event of `run`.
fn published_subject(events: &[Event], run: i64) -> Option<(String, ItemId)> {
    events.iter().find_map(|event| match &event.kind {
        EventKind::Published {
            run: number,
            repository,
            ticket,
            ..
        } if *number == run => Some((repository.clone(), ticket.clone())),
        _ => None,
    })
}

/// Whether a poll came between the last sending of `earlier` and the first of
/// `later`, two requests of the synchronizations.
pub(super) fn polled_between(wire: &WireHandle, earlier: RequestId, later: RequestId) -> bool {
    let log = wire.log();
    let last = log
        .iter()
        .rposition(|sent| matches!(sent, Sent::Sync { request, .. } if *request == earlier));
    let first = log
        .iter()
        .position(|sent| matches!(sent, Sent::Sync { request, .. } if *request == later));
    matches!((last, first), (Some(last), Some(first)) if last < first
        && log[last..first].iter().any(|sent| matches!(sent, Sent::Poll { .. })))
}

/// The `parked` event of `run`'s reason.
fn parked_reason(events: &[Event], run: i64) -> Option<String> {
    events.iter().find_map(|event| match &event.kind {
        EventKind::Parked {
            run: number,
            reason,
            ..
        } if *number == run => Some(reason.clone()),
        _ => None,
    })
}

/// The published branch holds what the run returned for the ticket, and the
/// clone's branch is the published one.
pub(super) fn branch_holds_the_run(
    checks: &mut Checks,
    rw: &RunWorld,
    ticket: &ItemId,
    pass: &GuardPass,
) {
    let bare = rw.bare_repository();
    let tip = rw.bare_tip(&branch_ref(ticket));
    checks.that(
        "the published branch holds the tip the run returned for the ticket",
        tip.is_some_and(|tip| {
            pass.refs
                .get(&branch_ref(ticket))
                .is_some_and(|returned| reaches(&bare, tip, *returned))
        }),
    );
    checks.equal(
        "and the clone's branch is the published one",
        rw.local_tip(&branch_ref(ticket)),
        tip,
    );
}

/// The published branch holds a merge the dispatcher made with `message`,
/// beyond `since`, with two parents and the dispatcher as its author.
fn merge_made(rw: &RunWorld, ticket: &ItemId, since: Oid, message: &str) -> Option<Oid> {
    let bare = rw.bare_repository();
    let tip = rw.bare_tip(&branch_ref(ticket))?;
    commits_beyond(&bare, tip, since)
        .into_iter()
        .find(|commit| {
            commit.message() == Some(message)
                && commit.parent_count() == 2
                && commit.author().name() == Some(super::DISPATCHER_NAME)
        })
        .map(|commit| commit.id())
}

/// Whether the store records `commit` as the factory's.
fn is_recorded(rw: &RunWorld, commit: Oid) -> bool {
    RecordsSnapshot::load(&rw.world.store, &rw.source())
        .unwrap()
        .published_by_factory(commit)
}

/// The comments the store records as the factory's, as `(ticket, comment)`
/// for `run`, sorted.
pub(super) fn comments_of(made: &MadeHandle, run: i64) -> Vec<(String, String, i64)> {
    let mut expected: Vec<(String, String, i64)> = made
        .borrow()
        .comments
        .iter()
        .map(|(item, comment)| (item.to_string(), comment.to_string(), run))
        .collect();
    expected.sort();
    expected
}

/// What a run that parked left behind, for the reason and the path: the park
/// in the store, the hold released, the park told once, the run ended with the
/// host's end and outcome `parked`, and the events in their order.
#[allow(clippy::too_many_arguments)]
pub(super) fn parked_run(
    checks: &mut Checks,
    rw: &RunWorld,
    ticket: &ItemId,
    run: i64,
    events: &[Event],
    reason: &str,
    path: Option<&str>,
) {
    ended_as(checks, rw, run, RunEnded::Exited(0), RunOutcome::Parked);
    checks.equal(
        "the ticket is parked by this run, for the reason and the path",
        rw.parked(ticket).map(|parked| {
            (
                parked["run"].clone(),
                parked["reason"].clone(),
                parked["path"].clone(),
            )
        }),
        Some((
            serde_json::json!(run),
            serde_json::json!(reason),
            path.map_or(serde_json::Value::Null, |path| serde_json::json!(path)),
        )),
    );
    checks.equal("its hold is released", rw.holder(ticket), None);
    checks.equal(
        "parked and run_ended are printed, after run_started and nothing else of the run",
        run_events(events, run, ticket),
        vec!["run_started", "parked", "run_ended"],
    );
    checks.equal(
        "the parked event has the reason",
        parked_reason(events, run),
        Some(reason.to_owned()),
    );
    checks.equal(
        "the operator is told once, under park:, with the reason, and nothing else",
        (told_runs(rw), notice_reasons(rw)),
        (
            vec![(
                format!("park:{REPOSITORY}:{ticket}:{run}"),
                reason.to_owned(),
            )],
            vec![reason.to_owned()],
        ),
    );
    checks.equal(
        "the pass stays in the store",
        rw.run(run).pass.is_some(),
        true,
    );
    refs_are(checks, rw, run, true);
    nothing_owed(checks, rw, run);
    checks.equal(
        "the ticket is parked: no other run begins",
        rw.runs().len(),
        1,
    );
    checks.equal(
        "the clone's branch holds no conflict",
        file_at(&rw.clone(), &branch_ref(ticket), &ticket_file(ticket))
            .is_none_or(|text| !text.contains("<<<<<<<") && !text.contains(">>>>>>>")),
        true,
    );
}

#[test]
fn after_a_run_publishes() {
    table(&[
        (
            "the ticket's branch unmoved: the run's tip fast-forwards the clone's branch, published under one request, the refs deleted, step published then ended with outcome published, the hold kept",
            a_branch_that_did_not_move,
        ),
        (
            "a pass with a new ticket, the primary having moved: the new ticket adopted, the primary brought into both, each branch published under its own request, the refs deleted",
            a_pass_with_a_new_ticket,
        ),
        (
            "a person's clean edit on the published branch during the run: merged with the run's work, published under one request",
            a_clean_edit_by_a_person,
        ),
        (
            "a person's own commit in the clone's branch during the run: the worker's tip merged as Merge factory run, the person's commit published and not recorded as the factory's",
            a_local_commit_by_a_person,
        ),
        (
            "a person's conflicting edit during the run: parked with the conflict and its path, nothing of the ticket written or published, the refs kept, the record kept, the hold released, one park: notice, outcome parked",
            a_conflicting_edit,
        ),
        (
            "a parked run with a new ticket: the new ticket is brought in and published, the ticket's own work is not",
            a_parked_run_with_a_new_ticket,
        ),
        (
            "the primary moved during the run: brought into the ticket's branch as a merge of the dispatcher's, recorded as the factory's, then published",
            the_primary_moved_during_the_run,
        ),
        (
            "merge_required once: cancelled, sent again, polled, brought in again, published under a new request",
            merge_required_at_publication,
        ),
        (
            "merge_required four times: four requests and four cancellations, the run waits at integrated with nothing owed, the next tick publishes",
            merge_required_four_times_at_publication,
        ),
        (
            "push_rejected: the same loop as merge_required",
            push_rejected_at_publication,
        ),
        (
            "discovery_pending once: the same request is sent again, with no cancellation, then ok",
            discovery_pending_at_publication,
        ),
        (
            "discovery_pending at every answer: four sendings a tick, the run waits at integrated, told once under run: at the next tick",
            discovery_pending_every_time_at_publication,
        ),
        (
            "ticket_closed from the publication: cancelled and sent once more, paid, parked with that reason, the work at the run's refs",
            closed_at_publication,
        ),
        (
            "remote_branch_deleted from the publication: cancelled and sent once more, paid, parked with that reason, the work at the run's refs",
            deleted_at_publication,
        ),
        (
            "cancelled as the first answer (an operator's request cancel): paid, the run waits, told once, published with a new request at the next tick",
            cancelled_at_publication,
        ),
        (
            "a conflict met when bringing in again after merge_required: parked, nothing of the ticket published",
            a_conflict_after_merge_required,
        ),
        (
            "an owed bring_in whose branch a person's poll moved: paid, and the step brings in again",
            an_owed_bring_in_the_branch_moved_under,
        ),
        (
            "a pass with no new commit: nothing published, the refs deleted, outcome no_change, the hold kept",
            a_pass_with_no_new_commit,
        ),
        (
            "a stop request taken while a run is running: the run is finished and published, then the dispatcher stops",
            a_stop_while_a_run_is_running,
        ),
        (
            "a run whose repository factory.toml no longer lists waits at its step, and the operator is told once",
            a_repository_no_longer_listed,
        ),
        (
            "a run that ends with a status its agent does not take: published, the ticket let go, and that tick does not start a run again",
            a_status_the_agent_does_not_take,
        ),
        (
            "a run whose worker factory.toml no longer lists is carried to its end and its ticket let go",
            a_worker_no_longer_listed,
        ),
        (
            "a run with a persisted pass never reaches the guard again, however many ticks it waits",
            a_persisted_pass_is_never_checked_again,
        ),
        (
            "busy at a new ticket's publication: the write stays owed under the new ticket, the ticket's branch waits, and the next tick's pay_owed sends the same request again for the new ticket before the ticket is published",
            busy_at_a_new_tickets_publication,
        ),
        (
            "merge_required at a new ticket's publication: the new ticket follows K-12 like any branch, and the ticket's own branch takes its own turn, both reaching the moved primary",
            merge_required_at_a_new_tickets_publication,
        ),
        (
            "two new tickets: published in ID order, then the ticket's branch, one published event whose commits count every branch",
            two_new_tickets,
        ),
        (
            "a pass that names only a new ticket: nothing is brought into or published for the ticket's own branch",
            a_pass_that_names_only_a_new_ticket,
        ),
        (
            "a run that owes a write when its repository leaves factory.toml: waits, told once with repository_not_listed, nothing sent",
            a_delisted_repository_with_an_owed_write,
        ),
        (
            "an owed synchronization whose resend answers merge_required: cancelled, sent once more, then polled, brought in again and published under a new request, with no stopped second request",
            an_owed_resend_answers_merge_required,
        ),
        (
            "owed arguments that name no ticket fail closed: nothing sent, the run waits, told once with owed_write_unreadable",
            owed_arguments_with_no_ticket,
        ),
        (
            "owed writes whose operation ID, request ID, record or bring-in IDs cannot be read, or whose recorded stop is no known code, wait and tell owed_write_unreadable once, never the stored text",
            owed_arguments_that_cannot_be_read,
        ),
        (
            "a lost lock between a new ticket's publication and the ticket's: nothing more is sent that tick, and the next goes on without publishing the new ticket twice",
            a_lost_lock_between_two_branches,
        ),
        (
            "a person's local commit and a person's published commit during the run: both merges, the worker's tip as Merge factory run and the published branch as Merge published ticket branch",
            a_local_and_a_published_commit,
        ),
        (
            "a new ticket whose branch was adopted but whose worktree is missing (an adoption interrupted between the two) is adopted again, and the run publishes",
            a_new_ticket_without_its_worktree,
        ),
        (
            "a park forgets the run: subject of a wait the run told earlier, so that a later wait is told again",
            a_park_forgets_the_run_subject,
        ),
    ]);
}

fn a_branch_that_did_not_move(checks: &mut Checks) {
    let (rw, ticket, run, _) = seeded();
    let (made, wire) = (MadeHandle::default(), WireHandle::default());
    let script = once(comments(&ticket, &made, HarnessEnd::Exited(0)));
    let main = rw.bare_tip("refs/heads/main");
    let (after_first, ticks) = drive(&rw, Opts::new().harness(script).wire(&wire), |dispatcher| {
        let first = dispatcher.tick();
        let after_first = rw.bare_tip(&branch_ref(&ticket));
        (after_first, vec![first, dispatcher.tick()])
    });
    let events = events_of(&ticks);
    ended_as(checks, &rw, run, RunEnded::Exited(0), RunOutcome::Published);
    let Some(pass) = rw.run(run).pass else {
        checks.that("a pass is stored", false);
        return;
    };
    let bare = rw.bare_repository();
    let tip = rw.bare_tip(&branch_ref(&ticket));
    branch_holds_the_run(checks, &rw, &ticket, &pass);
    let mut beyond: Vec<Oid> = tip.map_or_else(Vec::new, |tip| {
        commits_beyond(&bare, tip, after_first.unwrap())
            .into_iter()
            .map(|commit| commit.id())
            .collect()
    });
    beyond.sort();
    let mut expected = pass.new_commits.clone();
    expected.sort();
    checks.equal(
        "a fast-forward: the published branch is the tip the record was published at plus the run's commits, no merge of the dispatcher's among them",
        beyond,
        expected,
    );
    checks.equal(
        "the primary is as it was",
        rw.bare_tip("refs/heads/main"),
        main,
    );
    checks.equal(
        "one request for the record, one for the run's work, no cancellation",
        sends(&wire),
        vec![("sync", 1), ("sync", 2)],
    );
    nothing_owed(checks, &rw, run);
    refs_are(checks, &rw, run, false);
    checks.equal(
        "run_started, published and run_ended are printed, in that order",
        run_events(&events, run, &ticket),
        vec!["run_started", "published", "run_ended"],
    );
    checks.equal(
        "the published event counts the pass's commits",
        published_commits(&events, run),
        Some(pass.new_commits.len()),
    );
    checks.equal(
        "the comment the run added is recorded as the factory's",
        rw.recorded_comments(),
        comments_of(&made, run),
    );
    checks.equal(
        "Ada keeps the ticket, which still matches her agent",
        rw.holder(&ticket),
        Some("Ada".to_owned()),
    );
    checks.equal(
        "nobody is told anything",
        (told_runs(&rw), notice_reasons(&rw)),
        (Vec::new(), Vec::<String>::new()),
    );
    checks.that(
        "every commit of the pass is recorded as the factory's, once",
        pass.new_commits
            .iter()
            .all(|commit| is_recorded(&rw, *commit)),
    );
    dispatcher_commits_are_recorded(checks, &rw, &ticket, after_first.unwrap());
}

fn a_pass_with_a_new_ticket(checks: &mut Checks) {
    let (rw, ticket, run, base) = assigned(true);
    let (made, wire) = (MadeHandle::default(), WireHandle::default());
    let script = once(comments_and_makes_a_ticket(&ticket, &made));
    let person = rw.person();
    let moved = Rc::new(Cell::new(None));
    let opts = {
        let moved = moved.clone();
        Opts::new()
            .harness(script)
            .wire(&wire)
            .at_the_end(move || moved.set(Some(person.moves_primary("other.txt", "other\n"))))
    };
    let (ticks, mark) = drive(&rw, opts, |dispatcher| {
        let first = dispatcher.tick();
        let mark = wire.log().len();
        (vec![first, dispatcher.tick()], mark)
    });
    let events = events_of(&ticks);
    let before_the_first_request = wire.log()[mark..]
        .iter()
        .take_while(|sent| !matches!(sent, Sent::Sync { .. }))
        .filter(|sent| matches!(sent, Sent::Poll { .. }))
        .count();
    checks.equal(
        "one poll, the passed row's, before the first request: a first publication is not preceded by another (10-17)",
        before_the_first_request,
        1,
    );
    ended_as(checks, &rw, run, RunEnded::Exited(0), RunOutcome::Published);
    let (Some(pass), Some(moved)) = (rw.run(run).pass, moved.get()) else {
        checks.that("a pass is stored and the primary moved", false);
        return;
    };
    let Some(new) = made.borrow().tickets.first().cloned() else {
        checks.that("the worker made a ticket", false);
        return;
    };
    let bare = rw.bare_repository();
    checks.equal(
        "the pass names the new ticket",
        pass.new_tickets.clone(),
        vec![new.clone()],
    );
    branch_holds_the_run(checks, &rw, &ticket, &pass);
    branch_holds_the_run(checks, &rw, &new, &pass);
    for item in [&ticket, &new] {
        checks.that(
            "the primary is brought into the branch, which holds its newest commit",
            rw.bare_tip(&branch_ref(item))
                .is_some_and(|tip| reaches(&bare, tip, moved)),
        );
        checks.that(
            "as a merge of the dispatcher's, recorded as the factory's",
            merge_made(
                &rw,
                item,
                base,
                &format!("Merge primary into ticket {item}"),
            )
            .is_some_and(|merge| is_recorded(&rw, merge)),
        );
    }
    checks.equal(
        "the primary is as the person left it",
        rw.bare_tip("refs/heads/main"),
        Some(moved),
    );
    let synced: Vec<ItemId> = wire.syncs().into_iter().map(|(id, _)| id).collect();
    checks.equal(
        "each branch is published once, under a request of its own, with no cancellation, the new ticket first and the ticket's own branch after it (10-2)",
        (synced, wire.sync_requests().len(), wire.cancels()),
        (vec![new.clone(), ticket.clone()], 2, 0),
    );
    checks.equal(
        "one published event, for the run's ticket and not the new one",
        published_subject(&events, run),
        Some((REPOSITORY.to_owned(), ticket.clone())),
    );
    checks.equal("nobody holds the new ticket", rw.holder(&new), None);
    nothing_owed(checks, &rw, run);
    refs_are(checks, &rw, run, false);
    checks.equal(
        "run_started, published and run_ended, once each for the run",
        run_events(&events, run, &ticket),
        vec!["run_started", "published", "run_ended"],
    );
    checks.equal(
        "the published event counts every commit of the pass",
        published_commits(&events, run),
        Some(pass.new_commits.len()),
    );
    checks.equal(
        "the comments of both tickets are recorded as the factory's",
        rw.recorded_comments(),
        comments_of(&made, run),
    );
    checks.equal(
        "nobody is told anything",
        (told_runs(&rw), notice_reasons(&rw)),
        (Vec::new(), Vec::<String>::new()),
    );
}

fn a_clean_edit_by_a_person(checks: &mut Checks) {
    let (rw, ticket, run, base) = assigned(false);
    let (made, wire) = (MadeHandle::default(), WireHandle::default());
    let script = once(comments(&ticket, &made, HarnessEnd::Exited(0)));
    let person = rw.person();
    let late = Rc::new(Cell::new(None));
    let opts = {
        let (late, ticket) = (late.clone(), ticket.clone());
        Opts::new().harness(script).wire(&wire).at_the_end(move || {
            late.set(Some(person.pushes_file(
                &ticket,
                "person.txt",
                "A person's word.\n",
            )));
        })
    };
    let ticks = drive(&rw, opts, |dispatcher| {
        vec![dispatcher.tick(), dispatcher.tick()]
    });
    let events = events_of(&ticks);
    ended_as(checks, &rw, run, RunEnded::Exited(0), RunOutcome::Published);
    let (Some(pass), Some(late)) = (rw.run(run).pass, late.get()) else {
        checks.that("a pass is stored and the person pushed", false);
        return;
    };
    let bare = rw.bare_repository();
    branch_holds_the_run(checks, &rw, &ticket, &pass);
    checks.that(
        "the published branch holds the person's commit",
        rw.bare_tip(&branch_ref(&ticket))
            .is_some_and(|tip| reaches(&bare, tip, late)),
    );
    // The poll that brought the person's commit in moved the clone's branch
    // to it, so the worker's tip is what is merged in.
    checks.that(
        "joined to the run's work by a merge of the dispatcher's, Merge factory run, recorded as the factory's",
        merge_made(
            &rw,
            &ticket,
            base,
            &format!("Merge factory run {run} into ticket {ticket}"),
        )
        .is_some_and(|merge| is_recorded(&rw, merge)),
    );
    checks.equal(
        "the person's commit is not recorded as the factory's",
        is_recorded(&rw, late),
        false,
    );
    checks.equal(
        "one request, with no cancellation",
        (wire.sync_requests().len(), wire.cancels()),
        (1, 0),
    );
    nothing_owed(checks, &rw, run);
    refs_are(checks, &rw, run, false);
    checks.equal(
        "run_started, published and run_ended are printed, in that order",
        run_events(&events, run, &ticket),
        vec!["run_started", "published", "run_ended"],
    );
    checks.equal(
        "nobody is told anything",
        (told_runs(&rw), notice_reasons(&rw)),
        (Vec::new(), Vec::<String>::new()),
    );
}

fn a_local_commit_by_a_person(checks: &mut Checks) {
    let (rw, ticket, run, base) = assigned(false);
    let (made, wire) = (MadeHandle::default(), WireHandle::default());
    let script = once(comments(&ticket, &made, HarnessEnd::Exited(0)));
    let person = rw.person();
    let local = Rc::new(Cell::new(None));
    let opts = {
        let (local, ticket) = (local.clone(), ticket.clone());
        Opts::new().harness(script).wire(&wire).at_the_end(move || {
            local.set(Some(person.commits_locally(
                &ticket,
                &ticket_text(&ticket, "build", "Body.\nA local word.\n", Some("Ada")),
            )));
        })
    };
    let ticks = drive(&rw, opts, |dispatcher| {
        vec![dispatcher.tick(), dispatcher.tick()]
    });
    let events = events_of(&ticks);
    ended_as(checks, &rw, run, RunEnded::Exited(0), RunOutcome::Published);
    let (Some(pass), Some(local)) = (rw.run(run).pass, local.get()) else {
        checks.that("a pass is stored and the person committed", false);
        return;
    };
    let bare = rw.bare_repository();
    branch_holds_the_run(checks, &rw, &ticket, &pass);
    checks.that(
        "the published branch holds the person's commit",
        rw.bare_tip(&branch_ref(&ticket))
            .is_some_and(|tip| reaches(&bare, tip, local)),
    );
    checks.that(
        "the worker's tip is merged by the dispatcher as Merge factory run, recorded as the factory's",
        merge_made(
            &rw,
            &ticket,
            base,
            &format!("Merge factory run {run} into ticket {ticket}"),
        )
        .is_some_and(|merge| is_recorded(&rw, merge)),
    );
    checks.equal(
        "the person's own commit is published and not recorded as the factory's",
        is_recorded(&rw, local),
        false,
    );
    checks.equal(
        "one request, with no cancellation",
        (wire.sync_requests().len(), wire.cancels()),
        (1, 0),
    );
    nothing_owed(checks, &rw, run);
    refs_are(checks, &rw, run, false);
    checks.equal(
        "run_started, published and run_ended are printed, in that order",
        run_events(&events, run, &ticket),
        vec!["run_started", "published", "run_ended"],
    );
}

/// The ticket's file as the worker leaves it and a person's conflicting edit
/// leaves it.
pub(super) const WORKER_BODY: &str = "Words of the worker's.\n";
pub(super) const PERSON_BODY: &str = "Words of the person's.\n";

fn a_conflicting_edit(checks: &mut Checks) {
    let (rw, ticket, run, _) = assigned(false);
    let wire = WireHandle::default();
    let script = once(edits_the_body(&ticket, WORKER_BODY));
    let person = rw.person();
    let theirs = Rc::new(Cell::new(None));
    let opts = {
        let (theirs, ticket) = (theirs.clone(), ticket.clone());
        Opts::new().harness(script).wire(&wire).at_the_end(move || {
            theirs.set(Some(person.pushes_ticket(
                &ticket,
                "build",
                PERSON_BODY,
                true,
            )));
        })
    };
    let ticks = drive(&rw, opts, |dispatcher| {
        vec![dispatcher.tick(), dispatcher.tick()]
    });
    let events = events_of(&ticks);
    parked_run(
        checks,
        &rw,
        &ticket,
        run,
        &events,
        "conflict",
        Some(&ticket_file(&ticket)),
    );
    checks.equal(
        "nothing of the ticket is published: its branch is the person's",
        rw.bare_tip(&branch_ref(&ticket)),
        theirs.get(),
    );
    checks.that(
        "and still names the worker: the record stays",
        rw.published_file(&ticket)
            .is_some_and(|text| text.contains("worker: Ada <noreply@manyhands.invalid>")),
    );
    checks.equal("nothing was sent", wire.syncs().len(), 0);
}

fn a_parked_run_with_a_new_ticket(checks: &mut Checks) {
    let (rw, ticket, run, _) = assigned(true);
    let (made, wire) = (MadeHandle::default(), WireHandle::default());
    let script = once(then(
        edits_the_body(&ticket, WORKER_BODY),
        makes_a_ticket(&made),
    ));
    let person = rw.person();
    let theirs = Rc::new(Cell::new(None));
    let opts = {
        let (theirs, ticket) = (theirs.clone(), ticket.clone());
        Opts::new().harness(script).wire(&wire).at_the_end(move || {
            theirs.set(Some(person.pushes_ticket(
                &ticket,
                "build",
                PERSON_BODY,
                true,
            )));
        })
    };
    let ticks = drive(&rw, opts, |dispatcher| {
        vec![dispatcher.tick(), dispatcher.tick()]
    });
    let events = events_of(&ticks);
    parked_run(
        checks,
        &rw,
        &ticket,
        run,
        &events,
        "conflict",
        Some(&ticket_file(&ticket)),
    );
    checks.equal(
        "nothing of the ticket is published: its branch is the person's",
        rw.bare_tip(&branch_ref(&ticket)),
        theirs.get(),
    );
    let (Some(pass), Some(new)) = (rw.run(run).pass, made.borrow().tickets.first().cloned()) else {
        checks.that("a pass is stored and the worker made a ticket", false);
        return;
    };
    branch_holds_the_run(checks, &rw, &new, &pass);
    checks.equal(
        "the new ticket alone is published, under one request",
        (
            wire.syncs()
                .into_iter()
                .map(|(id, _)| id)
                .collect::<Vec<_>>(),
            wire.cancels(),
        ),
        (vec![new.clone()], 0),
    );
    checks.equal("nobody holds the new ticket", rw.holder(&new), None);
    checks.equal(
        "the comment on the new ticket is recorded as the factory's",
        rw.recorded_comments(),
        comments_of(&made, run),
    );
}

fn the_primary_moved_during_the_run(checks: &mut Checks) {
    let (rw, ticket, run, base) = assigned(false);
    let (made, wire) = (MadeHandle::default(), WireHandle::default());
    let script = once(comments(&ticket, &made, HarnessEnd::Exited(0)));
    let person = rw.person();
    let moved = Rc::new(Cell::new(None));
    let opts = {
        let moved = moved.clone();
        Opts::new()
            .harness(script)
            .wire(&wire)
            .at_the_end(move || moved.set(Some(person.moves_primary("other.txt", "other\n"))))
    };
    let ticks = drive(&rw, opts, |dispatcher| {
        vec![dispatcher.tick(), dispatcher.tick()]
    });
    let events = events_of(&ticks);
    ended_as(checks, &rw, run, RunEnded::Exited(0), RunOutcome::Published);
    let (Some(pass), Some(moved)) = (rw.run(run).pass, moved.get()) else {
        checks.that("a pass is stored and the primary moved", false);
        return;
    };
    let bare = rw.bare_repository();
    branch_holds_the_run(checks, &rw, &ticket, &pass);
    checks.that(
        "the published branch holds the new primary",
        rw.bare_tip(&branch_ref(&ticket))
            .is_some_and(|tip| reaches(&bare, tip, moved)),
    );
    checks.that(
        "through a merge of the dispatcher's, recorded as the factory's",
        merge_made(
            &rw,
            &ticket,
            base,
            &format!("Merge primary into ticket {ticket}"),
        )
        .is_some_and(|merge| is_recorded(&rw, merge)),
    );
    checks.equal(
        "the primary is as the person left it",
        rw.bare_tip("refs/heads/main"),
        Some(moved),
    );
    checks.equal(
        "one request, with no cancellation",
        (wire.sync_requests().len(), wire.cancels()),
        (1, 0),
    );
    nothing_owed(checks, &rw, run);
    refs_are(checks, &rw, run, false);
    checks.equal(
        "run_started, published and run_ended are printed, in that order",
        run_events(&events, run, &ticket),
        vec!["run_started", "published", "run_ended"],
    );
}

/// What a run that published after the stops of its first requests left
/// behind: ended published, its branch published and its refs deleted.
fn published_after(
    checks: &mut Checks,
    rw: &RunWorld,
    ticket: &ItemId,
    run: i64,
    events: &[Event],
) -> Option<GuardPass> {
    ended_as(checks, rw, run, RunEnded::Exited(0), RunOutcome::Published);
    nothing_owed(checks, rw, run);
    refs_are(checks, rw, run, false);
    checks.equal(
        "run_started, published and run_ended are printed, in that order",
        run_events(events, run, ticket),
        vec!["run_started", "published", "run_ended"],
    );
    let pass = rw.run(run).pass;
    if let Some(pass) = &pass {
        if pass.refs.contains_key(&branch_ref(ticket)) {
            branch_holds_the_run(checks, rw, ticket, pass);
        }
    } else {
        checks.that("a pass is stored", false);
    }
    pass
}

/// Whether a poll came between the resend of the first request and the next
/// request.
fn polled_before_the_new_request(wire: &WireHandle) -> bool {
    let log = wire.log();
    log.iter()
        .rposition(|sent| matches!(sent, Sent::Sync { .. }))
        .is_some_and(|last| {
            log[..last]
                .iter()
                .rposition(|sent| matches!(sent, Sent::Sync { .. }))
                .is_some_and(|before| {
                    log[before..last]
                        .iter()
                        .any(|sent| matches!(sent, Sent::Poll { .. }))
                })
        })
}

fn merge_required_at_publication(checks: &mut Checks) {
    let (rw, ticket, run, _) = assigned(false);
    let (made, wire) = (MadeHandle::default(), WireHandle::default());
    let script = once(comments(&ticket, &made, HarnessEnd::Exited(0)));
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
    // When the second request is sent, everything the branch holds that no
    // published ref reaches is recorded (R-27).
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
    let ticks = drive(&rw, Opts::new().harness(script).wire(&wire), |dispatcher| {
        vec![dispatcher.tick(), dispatcher.tick()]
    });
    let events = events_of(&ticks);
    published_after(checks, &rw, &ticket, run, &events);
    checks.equal(
        "sent, cancelled, sent again under the same request, then a new request",
        sends(&wire),
        vec![("sync", 1), ("cancel", 1), ("sync", 1), ("sync", 2)],
    );
    checks.equal(
        "a poll came between the resend and the new request",
        polled_before_the_new_request(&wire),
        true,
    );
    let seen = seen.borrow().clone();
    checks.that(
        "when the new request is sent, the merge of the late commit is the dispatcher's and everything the branch holds beyond the published refs is recorded",
        seen.iter().any(|(factory, _)| *factory) && seen.iter().all(|(_, recorded)| *recorded),
    );
    let bare = rw.bare_repository();
    checks.that(
        "the published branch holds the late commit",
        rw.bare_tip(&branch_ref(&ticket))
            .is_some_and(|tip| late.get().is_some_and(|late| reaches(&bare, tip, late))),
    );
    checks.equal(
        "nobody is told anything: a stop of this kind is not told",
        (told_runs(&rw), notice_reasons(&rw)),
        (Vec::new(), Vec::<String>::new()),
    );
}

fn merge_required_four_times_at_publication(checks: &mut Checks) {
    let (rw, ticket, run, _) = assigned(false);
    let (made, wire) = (MadeHandle::default(), WireHandle::default());
    let script = once(comments(&ticket, &made, HarnessEnd::Exited(0)));
    // Each request's first sending finds the branch diverged from a commit a
    // person published just before: calls 1, 3, 5 and 7.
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
    let (after_second, ticks) = drive(&rw, Opts::new().harness(script).wire(&wire), |dispatcher| {
        let first = dispatcher.tick();
        let second = dispatcher.tick();
        let after_second = (
            wire.sync_requests().len(),
            wire.cancels(),
            rw.run(run).step,
            rw.run(run)
                .owed
                .iter()
                .filter(|o| o.paid_at.is_none())
                .count(),
            rw.run_refs(run).is_empty(),
        );
        the_run_tip_is_not_published(checks, &rw, &ticket, run);
        let log = wire.log();
        let polled_in_tick_2 = log
            .iter()
            .rposition(|sent| matches!(sent, Sent::Sync { .. }))
            .is_some_and(|last| {
                log[last..]
                    .iter()
                    .any(|sent| matches!(sent, Sent::Poll { .. }))
            });
        let third = dispatcher.tick();
        ((after_second, polled_in_tick_2), vec![first, second, third])
    });
    let (after_second, polled_in_tick_2) = after_second;
    checks.equal(
        "the poll before the fifth request was the run's own, made in tick 2 after the fourth request's resend, not one of tick 3's",
        polled_in_tick_2,
        true,
    );
    checks.equal(
        "four requests, four cancellations, the run waiting at integrated with nothing owed and its refs kept",
        after_second,
        (4, 4, RunStep::Integrated, 0, false),
    );
    let events = events_of(&ticks);
    published_after(checks, &rw, &ticket, run, &events);
    checks.equal(
        "the next tick publishes under a fifth request, the reservation free",
        (wire.sync_requests().len(), wire.cancels()),
        (5, 4),
    );
    checks.equal(
        "a poll came between the fourth request's resend and the fifth request (10-11)",
        polled_before_the_new_request(&wire),
        true,
    );
    let bare = rw.bare_repository();
    checks.that(
        "and the published branch holds every late commit",
        ["late-1.txt", "late-2.txt", "late-3.txt", "late-4.txt"]
            .iter()
            .all(|name| file_at(&bare, &branch_ref(&ticket), name).is_some()),
    );
    checks.equal(
        "nobody is told anything",
        (told_runs(&rw), notice_reasons(&rw)),
        (Vec::new(), Vec::<String>::new()),
    );
}

fn push_rejected_at_publication(checks: &mut Checks) {
    let (rw, ticket, run, _) = assigned(false);
    let (made, wire) = (MadeHandle::default(), WireHandle::default());
    let script = once(comments(&ticket, &made, HarnessEnd::Exited(0)));
    wire.answer([
        Answer::Instead(ResultCode::PushRejected),
        Answer::Instead(ResultCode::Cancelled),
    ]);
    let ticks = drive(&rw, Opts::new().harness(script).wire(&wire), |dispatcher| {
        vec![dispatcher.tick(), dispatcher.tick()]
    });
    let events = events_of(&ticks);
    published_after(checks, &rw, &ticket, run, &events);
    checks.equal(
        "sent, cancelled, sent again, then a new request",
        sends(&wire),
        vec![("sync", 1), ("cancel", 1), ("sync", 1), ("sync", 2)],
    );
    checks.equal(
        "a poll came between the resend and the new request",
        polled_before_the_new_request(&wire),
        true,
    );
    checks.equal(
        "nobody is told anything",
        (told_runs(&rw), notice_reasons(&rw)),
        (Vec::new(), Vec::<String>::new()),
    );
}

fn discovery_pending_at_publication(checks: &mut Checks) {
    let (rw, ticket, run, _) = assigned(false);
    let (made, wire) = (MadeHandle::default(), WireHandle::default());
    let script = once(comments(&ticket, &made, HarnessEnd::Exited(0)));
    wire.answer([Answer::AfterReal(ResultCode::DiscoveryPending)]);
    let ticks = drive(&rw, Opts::new().harness(script).wire(&wire), |dispatcher| {
        vec![dispatcher.tick(), dispatcher.tick()]
    });
    let events = events_of(&ticks);
    published_after(checks, &rw, &ticket, run, &events);
    checks.equal(
        "the same request is sent again, with no cancellation",
        sends(&wire),
        vec![("sync", 1), ("sync", 1)],
    );
    checks.equal(
        "nobody is told anything",
        (told_runs(&rw), notice_reasons(&rw)),
        (Vec::new(), Vec::<String>::new()),
    );
}

fn discovery_pending_every_time_at_publication(checks: &mut Checks) {
    let (rw, ticket, run, _) = assigned(false);
    let (made, wire) = (MadeHandle::default(), WireHandle::default());
    let script = once(comments(&ticket, &made, HarnessEnd::Exited(0)));
    wire.always_after_real(ResultCode::DiscoveryPending);
    let (seen, ticks) = drive(&rw, Opts::new().harness(script).wire(&wire), |dispatcher| {
        let mut seen = Vec::new();
        let mut ticks = Vec::new();
        for _ in 0..4 {
            let before = wire.syncs().len();
            ticks.push(dispatcher.tick());
            seen.push((
                wire.syncs().len() - before,
                rw.run(run).step,
                rw.notices_of("discovery_pending"),
            ));
        }
        (seen, ticks)
    });
    checks.equal(
        "tick 1 carries the run to running and sends nothing",
        seen[0],
        (0, RunStep::Running, 0),
    );
    checks.equal(
        "tick 2: four sendings of one request, the run waits at integrated, nobody is told",
        seen[1],
        (4, RunStep::Integrated, 0),
    );
    checks.equal(
        "tick 3: the owed request is sent four times, still waiting, told once under run:",
        seen[2],
        (4, RunStep::Integrated, 1),
    );
    checks.equal(
        "tick 4: four sendings, still waiting, not told again",
        seen[3],
        (4, RunStep::Integrated, 1),
    );
    checks.equal(
        "one request throughout, and no cancellation",
        (wire.sync_requests().len(), wire.cancels()),
        (1, 0),
    );
    checks.equal(
        "told under run:, with the answer's code",
        rw.told(&rw.run_subject(&ticket)),
        Some("discovery_pending".to_owned()),
    );
    let events = events_of(&ticks);
    checks.equal(
        "the run neither published nor ended in the event stream",
        run_events(&events, run, &ticket),
        vec!["run_started"],
    );
    if let Some(pass) = rw.run(run).pass {
        branch_holds_the_run(checks, &rw, &ticket, &pass);
    } else {
        checks.that("a pass is stored", false);
    }
    refs_are(checks, &rw, run, true);
}

fn closed_at_publication(checks: &mut Checks) {
    let (rw, ticket, run, base) = assigned(false);
    let (made, wire) = (MadeHandle::default(), WireHandle::default());
    let script = once(comments(&ticket, &made, HarnessEnd::Exited(0)));
    // The finished request's answer is replayed at the second sending.
    wire.answer([
        Answer::Instead(ResultCode::TicketClosed),
        Answer::Instead(ResultCode::TicketClosed),
    ]);
    let ticks = drive(&rw, Opts::new().harness(script).wire(&wire), |dispatcher| {
        vec![dispatcher.tick(), dispatcher.tick()]
    });
    let events = events_of(&ticks);
    parked_run(checks, &rw, &ticket, run, &events, "ticket_closed", None);
    checks.equal(
        "sent, cancelled, sent once more, and no new request",
        sends(&wire),
        vec![("sync", 1), ("cancel", 1), ("sync", 1)],
    );
    checks.equal(
        "nothing of the run is published",
        rw.bare_tip(&branch_ref(&ticket)),
        Some(base),
    );
    checks.equal(
        "the comments the pass recorded stay recorded (10-7)",
        rw.recorded_comments(),
        comments_of(&made, run),
    );
}

fn deleted_at_publication(checks: &mut Checks) {
    let (rw, ticket, run, _) = assigned(false);
    let (made, wire) = (MadeHandle::default(), WireHandle::default());
    let script = once(comments(&ticket, &made, HarnessEnd::Exited(0)));
    {
        let (person, ticket) = (rw.person(), ticket.clone());
        wire.before_sync(1, move || person.deletes_ticket_branch(&ticket));
    }
    let ticks = drive(&rw, Opts::new().harness(script).wire(&wire), |dispatcher| {
        vec![dispatcher.tick(), dispatcher.tick()]
    });
    let events = events_of(&ticks);
    parked_run(
        checks,
        &rw,
        &ticket,
        run,
        &events,
        "remote_branch_deleted",
        None,
    );
    checks.equal(
        "sent, cancelled, sent once more (the finished request's answer replayed), and no new request",
        sends(&wire),
        vec![("sync", 1), ("cancel", 1), ("sync", 1)],
    );
    checks.equal(
        "the published branch is gone and the run did not make it again",
        rw.bare_tip(&branch_ref(&ticket)),
        None,
    );
    checks.equal(
        "the comments the pass recorded stay recorded though nothing was published (10-7)",
        rw.recorded_comments(),
        comments_of(&made, run),
    );
    checks.equal(
        "the reservation is free: a poll of the repository answers ok",
        rw.poll_code(),
        ResultCode::Ok,
    );
}

fn cancelled_at_publication(checks: &mut Checks) {
    let (rw, ticket, run, _) = assigned(false);
    let (made, wire) = (MadeHandle::default(), WireHandle::default());
    let script = once(comments(&ticket, &made, HarnessEnd::Exited(0)));
    // An operator's `request cancel` marks the request; both the first
    // sending and the resend after the cancellation answer `cancelled`.
    wire.answer([
        Answer::Instead(ResultCode::Cancelled),
        Answer::Instead(ResultCode::Cancelled),
    ]);
    let (after_second, ticks) = drive(&rw, Opts::new().harness(script).wire(&wire), |dispatcher| {
        let first = dispatcher.tick();
        let second = dispatcher.tick();
        let after_second = (
            sends(&wire),
            rw.run(run).step,
            rw.run(run)
                .owed
                .iter()
                .filter(|o| o.paid_at.is_none())
                .count(),
            rw.told(&rw.run_subject(&ticket)),
            rw.holder(&ticket),
        );
        let third = dispatcher.tick();
        (after_second, vec![first, second, third])
    });
    checks.equal(
        "tick 2: sent, cancelled, sent once more; paid; the run waits at integrated; told once under run: with the answer's code; the hold kept",
        after_second,
        (
            vec![("sync", 1), ("cancel", 1), ("sync", 1)],
            RunStep::Integrated,
            0,
            Some("cancelled".to_owned()),
            Some("Ada".to_owned()),
        ),
    );
    let events = events_of(&ticks);
    published_after(checks, &rw, &ticket, run, &events);
    checks.equal(
        "tick 3 publishes under a new request",
        sends(&wire),
        vec![("sync", 1), ("cancel", 1), ("sync", 1), ("sync", 2)],
    );
    checks.equal(
        "the operator was told once, and not again, and the subject is forgotten once the run published (9-6)",
        (notice_reasons(&rw), rw.told(&rw.run_subject(&ticket))),
        (vec!["cancelled".to_owned()], None),
    );
}

fn a_conflict_after_merge_required(checks: &mut Checks) {
    let (rw, ticket, run, _) = assigned(false);
    let wire = WireHandle::default();
    let script = once(edits_the_body(&ticket, WORKER_BODY));
    let theirs = Rc::new(Cell::new(None));
    {
        let (person, ticket, theirs) = (rw.person(), ticket.clone(), theirs.clone());
        wire.before_sync(1, move || {
            theirs.set(Some(person.pushes_ticket(
                &ticket,
                "build",
                PERSON_BODY,
                true,
            )));
        });
    }
    let ticks = drive(&rw, Opts::new().harness(script).wire(&wire), |dispatcher| {
        vec![dispatcher.tick(), dispatcher.tick()]
    });
    let events = events_of(&ticks);
    parked_run(
        checks,
        &rw,
        &ticket,
        run,
        &events,
        "conflict",
        Some(&ticket_file(&ticket)),
    );
    checks.equal(
        "sent, cancelled, sent once more, and nothing after",
        sends(&wire),
        vec![("sync", 1), ("cancel", 1), ("sync", 1)],
    );
    checks.equal(
        "nothing of the ticket is published: its branch is the person's",
        rw.bare_tip(&branch_ref(&ticket)),
        theirs.get(),
    );
    checks.that(
        "and still names the worker: the record stays",
        rw.published_file(&ticket)
            .is_some_and(|text| text.contains("worker: Ada <noreply@manyhands.invalid>")),
    );
}

fn an_owed_bring_in_the_branch_moved_under(checks: &mut Checks) {
    let (rw, ticket, run, _) = assigned(false);
    let (made, wire) = (MadeHandle::default(), WireHandle::default());
    let script = once(comments(&ticket, &made, HarnessEnd::Exited(0)));
    let person = rw.person();
    // The dispatcher's clone has lost the identity it commits under when the
    // run's results are read, so that the run waits at `passed` with its pass
    // stored and a bring-in not yet made.
    let opts = {
        let person = person.clone();
        Opts::new()
            .harness(script)
            .wire(&wire)
            .at_the_end(move || person.changes_identity(false))
    };
    let late = Rc::new(Cell::new(None));
    let ticks = drive(&rw, opts, |dispatcher| {
        let first = dispatcher.tick();
        let second = dispatcher.tick();
        checks.equal(
            "fixture: the run waits at passed, with its pass stored",
            (rw.run(run).step, rw.run(run).pass.is_some()),
            (RunStep::Passed, true),
        );
        person.changes_identity(true);
        // What bringing the worker's tip in would do, owed and not done.
        let service = &rw.world.service;
        let root = rw.world.clone_path(REPOSITORY);
        let Some(pass) = rw.run(run).pass else {
            return vec![first, second];
        };
        let worker_tip = pass.refs[&branch_ref(&ticket)];
        let primary = rw.local_tip("refs/remotes/origin/main").unwrap();
        let plan = service
            .prepare_bring_in(BringIn {
                root,
                ticket: ticket.clone(),
                commits: vec![
                    (
                        worker_tip,
                        format!("Merge factory run {run} into ticket {ticket}"),
                    ),
                    (primary, format!("Merge primary into ticket {ticket}")),
                ],
            })
            .unwrap();
        let BringInPlan::Ready { from, to, merges } = plan else {
            checks.that("fixture: a bring-in is planned", false);
            return vec![first, second];
        };
        rw.world
            .store
            .owe(
                run,
                OwedKind::BringIn,
                &OperationId::new().to_string(),
                &serde_json::json!({
                    "ticket": ticket.to_string(),
                    "from": from.to_string(),
                    "to": to.to_string(),
                    "merges": merges.iter().map(ToString::to_string).collect::<Vec<_>>(),
                }),
            )
            .unwrap();
        // A person publishes, and a poll brings it in: the branch is at
        // neither commit of the owed bring-in.
        late.set(Some(person.pushes_file(
            &ticket,
            "late.txt",
            "A late word.\n",
        )));
        rw.poll();
        checks.that(
            "fixture: the clone's branch is at neither commit of the owed bring-in",
            rw.local_tip(&branch_ref(&ticket))
                .is_some_and(|tip| tip != from && tip != to),
        );
        vec![first, second, dispatcher.tick()]
    });
    let events = events_of(&ticks);
    let progress = rw.run(run);
    let bring_ins: Vec<&super::OwedWrite> = progress
        .owed
        .iter()
        .filter(|owed| owed.kind == OwedKind::BringIn)
        .collect();
    checks.that(
        "the owed bring-in is paid and the step brought in again: a second one was owed, and every write is paid",
        bring_ins.len() >= 2 && bring_ins.iter().all(|owed| owed.paid_at.is_some()),
    );
    let mut ids: Vec<&str> = bring_ins.iter().map(|owed| owed.id.as_str()).collect();
    ids.sort_unstable();
    ids.dedup();
    checks.equal(
        "the bring-in that starts again is a new write, under a new operation ID (10-10)",
        ids.len(),
        bring_ins.len(),
    );
    ended_as(checks, &rw, run, RunEnded::Exited(0), RunOutcome::Published);
    refs_are(checks, &rw, run, false);
    nothing_owed(checks, &rw, run);
    let bare = rw.bare_repository();
    if let Some(pass) = &progress.pass {
        branch_holds_the_run(checks, &rw, &ticket, pass);
    }
    checks.that(
        "the published branch holds the person's commit, which the poll brought in",
        rw.bare_tip(&branch_ref(&ticket))
            .is_some_and(|tip| late.get().is_some_and(|late| reaches(&bare, tip, late))),
    );
    checks.equal(
        "the run's work is published once, under one request",
        (wire.sync_requests().len(), wire.cancels()),
        (1, 0),
    );
    checks.equal(
        "run_started, published and run_ended are printed, in that order",
        run_events(&events, run, &ticket),
        vec!["run_started", "published", "run_ended"],
    );
}

fn a_pass_with_no_new_commit(checks: &mut Checks) {
    let (rw, ticket, run, _) = seeded();
    let (packs, wire) = (Rc::default(), WireHandle::default());
    let (after_first, ticks) = drive(&rw, Opts::new().packs(&packs).wire(&wire), |dispatcher| {
        let first = dispatcher.tick();
        let after_first = rw.bare_tip(&branch_ref(&ticket));
        (after_first, vec![first, dispatcher.tick()])
    });
    let events = events_of(&ticks);
    ended_as(checks, &rw, run, RunEnded::Exited(0), RunOutcome::NoChange);
    checks.equal(
        "the pass is empty: no commit, no ticket, no ref, the status as it was",
        rw.run(run).pass,
        Some(GuardPass {
            refs: Default::default(),
            new_commits: Vec::new(),
            new_tickets: Vec::new(),
            began: "open".to_owned(),
            status: "open".to_owned(),
        }),
    );
    checks.equal("the guard was asked once", calls::guards(), 1);
    checks.equal("nothing is flagged", rw.flagged(&ticket), None);
    refs_are(checks, &rw, run, false);
    checks.equal(
        "nothing is published: the one request is the record's, in tick 1",
        (sends(&wire), rw.bare_tip(&branch_ref(&ticket))),
        (vec![("sync", 1)], after_first),
    );
    checks.equal(
        "run_started and run_ended are printed, and not published",
        run_events(&events, run, &ticket),
        vec!["run_started", "run_ended"],
    );
    checks.equal(
        "the run's outcome is no_change in run_ended",
        events.iter().any(|event| {
            matches!(&event.kind, EventKind::RunEnded { run: number, outcome, .. }
                if *number == run && *outcome == RunOutcome::NoChange)
        }),
        true,
    );
    nothing_owed(checks, &rw, run);
    checks.equal(
        "no comment and no commit of the run is recorded",
        (rw.recorded_comments().len(), run_commits(&rw)),
        (0, 0),
    );
    checks.equal("pack_out was not asked", packs.get(), 0);
    checks.equal(
        "Ada keeps the ticket, which still matches her agent",
        rw.holder(&ticket),
        Some("Ada".to_owned()),
    );
    checks.equal(
        "nobody is told anything",
        (told_runs(&rw), notice_reasons(&rw)),
        (Vec::new(), Vec::<String>::new()),
    );
}

fn a_stop_while_a_run_is_running(checks: &mut Checks) {
    let (rw, ticket, run, _) = assigned(false);
    let (made, wire) = (MadeHandle::default(), WireHandle::default());
    let script = once(comments(&ticket, &made, HarnessEnd::Exited(0)));
    let mut opts = Opts::new().harness(script).wire(&wire).skewed();
    let at_the_stop = Rc::new(RefCell::new(None));
    {
        // The stop is requested at the first step of the wait, after tick 1
        // left the run at running.
        let directory = rw.world.directory.clone();
        let at_the_stop = at_the_stop.clone();
        opts.sleeper = Some(Box::new(move |count| {
            if count == 1 {
                // The precondition of the skewed clock (10-12): the run is at
                // running with its window begun, before any time is skipped.
                let progress = open_store(&directory).run_progress(run).unwrap();
                *at_the_stop.borrow_mut() =
                    progress.map(|progress| (progress.step, progress.window_began.is_some()));
                open_store(&directory)
                    .request_stop(StopKind::Stop, TestClock::at(0).unix_timestamp_nanos())
                    .unwrap();
            }
        }));
    }
    let (stop, events) = drive(&rw, opts, |dispatcher| {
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
        "the dispatcher stops for the request",
        stop,
        StopReason::Request,
    );
    checks.equal(
        "fixture: at the stop the run was at running with its window begun",
        *at_the_stop.borrow(),
        Some((RunStep::Running, true)),
    );
    checks.equal("nothing is flagged", rw.flagged(&ticket), None);
    published_after(checks, &rw, &ticket, run, &events);
    let stopping = events
        .iter()
        .position(|event| matches!(event.kind, EventKind::Stopping { .. }));
    let ended = events.iter().position(
        |event| matches!(&event.kind, EventKind::RunEnded { run: number, .. } if *number == run),
    );
    checks.that(
        "the run was published and ended before the dispatcher said it stops",
        matches!((ended, stopping), (Some(ended), Some(stopping)) if ended < stopping),
    );
    checks.equal("no run began after the stop", rw.runs().len(), 1);
    checks.equal(
        "one request, with no cancellation",
        (wire.sync_requests().len(), wire.cancels()),
        (1, 0),
    );
}

fn a_repository_no_longer_listed(checks: &mut Checks) {
    let (rw, ticket, run, _) = seeded();
    let (starts, wire) = (Rc::default(), WireHandle::default());
    let mut config = rw.world.config.clone();
    config.repositories.clear();
    drive(
        &rw,
        Opts::new().config(config).starts(&starts).wire(&wire),
        |dispatcher| {
            dispatcher.tick();
            dispatcher.tick();
        },
    );
    checks.equal(
        "the run waits at its step",
        rw.run(run).step,
        RunStep::Holding,
    );
    checks.equal(
        "nothing was sent and no host was started",
        (wire.syncs().len(), starts.borrow().len()),
        (0, 0),
    );
    checks.equal(
        "Ada keeps the ticket and nothing is flagged",
        (rw.holder(&ticket), rw.flagged(&ticket)),
        (Some("Ada".to_owned()), None),
    );
    checks.equal(
        "the operator is told once, in two ticks, under run:<name of the source>:<ticket>, with the reason repository_not_listed (10-5)",
        (told_runs(&rw), notice_reasons(&rw)),
        (
            vec![(rw.run_subject(&ticket), "repository_not_listed".to_owned())],
            vec!["repository_not_listed".to_owned()],
        ),
    );
    checks.equal(
        "about the ticket",
        rw.world
            .notices()
            .iter()
            .map(|notice| notice["ticket"].as_str().unwrap_or_default().to_owned())
            .collect::<Vec<_>>(),
        vec![ticket.to_string()],
    );
}

fn a_status_the_agent_does_not_take(checks: &mut Checks) {
    let (rw, ticket, run, base) = assigned_in(
        RunWorld::with_agent(&["Ada"], AGENT_TAKING_OPEN),
        "Ada",
        false,
    );
    let (wire, starts) = (WireHandle::default(), Rc::default());
    let script = once(sets_the_status(&ticket, "review_ready"));
    let ticks = drive(
        &rw,
        Opts::new().harness(script).wire(&wire).starts(&starts),
        |dispatcher| vec![dispatcher.tick(), dispatcher.tick()],
    );
    let events = events_of(&ticks);
    ended_as(checks, &rw, run, RunEnded::Exited(0), RunOutcome::Published);
    nothing_owed(checks, &rw, run);
    refs_are(checks, &rw, run, false);
    checks.equal(
        "run_started, published, let_go and run_ended are printed, in that order",
        run_events(&events, run, &ticket),
        vec!["run_started", "published", "let_go", "run_ended"],
    );
    checks.equal(
        "the published ticket is at the status the run left, and the record is gone",
        rw.published_file(&ticket).map(|text| {
            (
                text.contains("status: review_ready"),
                text.contains("worker:"),
            )
        }),
        Some((true, false)),
    );
    checks.equal(
        "the clone's branch is the published one",
        rw.local_tip(&branch_ref(&ticket)),
        rw.bare_tip(&branch_ref(&ticket)),
    );
    checks.equal("its hold is released", rw.holder(&ticket), None);
    checks.equal(
        "that tick starts no run again: the host was started once, and no run was made",
        (starts.borrow().len(), rw.runs().len()),
        (1, 1),
    );
    checks.equal(
        "one request for the run's work and one for the removal of the record",
        (wire.sync_requests().len(), wire.cancels()),
        (2, 0),
    );
    dispatcher_commits_are_recorded(checks, &rw, &ticket, base);
    checks.equal(
        "nobody is told anything",
        (told_runs(&rw), notice_reasons(&rw)),
        (Vec::new(), Vec::<String>::new()),
    );
}

fn a_worker_no_longer_listed(checks: &mut Checks) {
    let (rw, ticket, run, base) = assigned_in(RunWorld::new(&["Zed"]), "Zed", false);
    let (made, wire) = (MadeHandle::default(), WireHandle::default());
    let script = once(comments(&ticket, &made, HarnessEnd::Exited(0)));
    // `factory.toml` lists no worker now: nobody chooses, and Zed's run is
    // carried to its end.
    let mut config = rw.world.config.clone();
    for agent in &mut config.agents {
        agent.workers.clear();
    }
    let ticks = drive(
        &rw,
        Opts::new().config(config).harness(script).wire(&wire),
        |dispatcher| vec![dispatcher.tick(), dispatcher.tick()],
    );
    let events = events_of(&ticks);
    ended_as(checks, &rw, run, RunEnded::Exited(0), RunOutcome::Published);
    nothing_owed(checks, &rw, run);
    refs_are(checks, &rw, run, false);
    checks.equal(
        "run_started, published, let_go and run_ended are printed, in that order",
        run_events(&events, run, &ticket),
        vec!["run_started", "published", "let_go", "run_ended"],
    );
    checks.equal(
        "the work is published and the record is gone from the published branch",
        rw.published_file(&ticket)
            .map(|text| text.contains("worker:")),
        Some(false),
    );
    if let Some(pass) = rw.run(run).pass {
        branch_holds_the_run(checks, &rw, &ticket, &pass);
    } else {
        checks.that("a pass is stored", false);
    }
    checks.equal("its hold is released", rw.holder(&ticket), None);
    checks.equal(
        "two requests: the run's work and the removal of the record; no release run began",
        (wire.sync_requests().len(), rw.runs().len()),
        (2, 1),
    );
    dispatcher_commits_are_recorded(checks, &rw, &ticket, base);
}

fn a_persisted_pass_is_never_checked_again(checks: &mut Checks) {
    let (rw, ticket, run, _) = assigned(false);
    let (made, wire) = (MadeHandle::default(), WireHandle::default());
    let script = once(comments(&ticket, &made, HarnessEnd::Exited(0)));
    let person = rw.person();
    // As above: the identity is gone when the results are read, so the run
    // waits at `passed` with its pass stored.
    let opts = {
        let person = person.clone();
        Opts::new()
            .harness(script)
            .wire(&wire)
            .at_the_end(move || person.changes_identity(false))
    };
    let (waiting, guards, ticks) = drive(&rw, opts, |dispatcher| {
        let first = dispatcher.tick();
        let second = dispatcher.tick();
        let third = dispatcher.tick();
        let waiting = (rw.run(run).step, rw.run(run).pass.is_some());
        let guards = calls::guards();
        person.changes_identity(true);
        let fourth = dispatcher.tick();
        (waiting, guards, vec![first, second, third, fourth])
    });
    let events = events_of(&ticks);
    checks.equal(
        "fixture: two ticks after the results, the run still waits at passed with its pass",
        waiting,
        (RunStep::Passed, true),
    );
    checks.equal(
        "the guard was asked once, by the tick that read the results",
        guards,
        1,
    );
    checks.equal(
        "and still once when the run went on to its end",
        calls::guards(),
        1,
    );
    ended_as(checks, &rw, run, RunEnded::Exited(0), RunOutcome::Published);
    checks.equal(
        "run_started, published and run_ended are printed, in that order",
        run_events(&events, run, &ticket),
        vec!["run_started", "published", "run_ended"],
    );
    checks.equal(
        "the wait was told once under run:, with the answer's code, and forgotten when the run published",
        (notice_reasons(&rw), told_runs(&rw)),
        (vec!["identity_required".to_owned()], Vec::new()),
    );
}

fn busy_at_a_new_tickets_publication(checks: &mut Checks) {
    let (rw, ticket, run, base) = assigned(true);
    let (made, wire) = (MadeHandle::default(), WireHandle::default());
    let script = once(comments_and_makes_a_ticket(&ticket, &made));
    // The first synchronization of the run is the new ticket's (10-2).
    wire.answer([Answer::Instead(ResultCode::Busy)]);
    let (after_second, ticks) = drive(&rw, Opts::new().harness(script).wire(&wire), |dispatcher| {
        let first = dispatcher.tick();
        let second = dispatcher.tick();
        let after_second = (
            rw.run(run).step,
            unpaid(&rw.run(run), OwedKind::Sync),
            rw.bare_tip(&branch_ref(&ticket)),
            wire.syncs().len(),
            told_runs(&rw),
            notice_reasons(&rw),
        );
        let third = dispatcher.tick();
        (after_second, vec![first, second, third])
    });
    checks.equal(
        "tick 2: the run waits at integrated, the new ticket's synchronization owed, the ticket's branch neither sent nor published, nobody told",
        after_second,
        (
            RunStep::Integrated,
            1,
            Some(base),
            1,
            Vec::new(),
            Vec::new(),
        ),
    );
    let events = events_of(&ticks);
    let Some(new) = made.borrow().tickets.first().cloned() else {
        checks.that("the worker made a ticket", false);
        return;
    };
    let pass = published_after(checks, &rw, &ticket, run, &events);
    let syncs = wire.syncs();
    checks.equal(
        "tick 3: the owed request is sent again for the new ticket, then the ticket's branch is published under another; the new ticket is not sent again (8-7)",
        syncs.iter().map(|(id, _)| id.clone()).collect::<Vec<_>>(),
        vec![new.clone(), new.clone(), ticket.clone()],
    );
    checks.that(
        "the resend is under the same request, the ticket's under a new one, and nothing was cancelled",
        syncs.len() == 3 && syncs[0].1 == syncs[1].1 && syncs[1].1 != syncs[2].1 && wire.cancels() == 0,
    );
    if let Some(pass) = pass {
        branch_holds_the_run(checks, &rw, &new, &pass);
    }
    checks.equal(
        "nobody is told anything: busy is not told",
        (told_runs(&rw), notice_reasons(&rw)),
        (Vec::new(), Vec::<String>::new()),
    );
}

fn merge_required_at_a_new_tickets_publication(checks: &mut Checks) {
    let (rw, ticket, run, base) = assigned(true);
    let (made, wire) = (MadeHandle::default(), WireHandle::default());
    let script = once(comments_and_makes_a_ticket(&ticket, &made));
    // A person moves the published primary just before the new ticket's first
    // request, which finds a branch that lacks it.
    let moved = Rc::new(Cell::new(None));
    {
        let (person, moved) = (rw.person(), moved.clone());
        wire.before_sync(1, move || {
            moved.set(Some(person.moves_primary("other.txt", "other\n")));
        });
    }
    let ticks = drive(&rw, Opts::new().harness(script).wire(&wire), |dispatcher| {
        vec![dispatcher.tick(), dispatcher.tick()]
    });
    let events = events_of(&ticks);
    let Some(new) = made.borrow().tickets.first().cloned() else {
        checks.that("the worker made a ticket", false);
        return;
    };
    let moved = moved.get();
    published_after(checks, &rw, &ticket, run, &events);
    checks.equal(
        "each branch takes K-12's turn: sent, cancelled, sent again, then a new request",
        sends(&wire),
        vec![
            ("sync", 1),
            ("cancel", 1),
            ("sync", 1),
            ("sync", 2),
            ("sync", 3),
            ("cancel", 3),
            ("sync", 3),
            ("sync", 4),
        ],
    );
    checks.equal(
        "the first three sendings are the new ticket's, the last three the ticket's",
        wire.syncs()
            .into_iter()
            .map(|(id, _)| id)
            .collect::<Vec<_>>(),
        vec![
            new.clone(),
            new.clone(),
            new.clone(),
            ticket.clone(),
            ticket.clone(),
            ticket.clone(),
        ],
    );
    let requests = wire.sync_requests();
    checks.that(
        "a poll came before each new request",
        requests.len() == 4
            && polled_between(&wire, requests[0], requests[1])
            && polled_between(&wire, requests[2], requests[3]),
    );
    let bare = rw.bare_repository();
    for item in [&ticket, &new] {
        checks.that(
            "the branch holds the moved primary, through a merge of the dispatcher's recorded as the factory's",
            rw.bare_tip(&branch_ref(item))
                .is_some_and(|tip| moved.is_some_and(|moved| reaches(&bare, tip, moved)))
                && merge_made(&rw, item, base, &format!("Merge primary into ticket {item}"))
                    .is_some_and(|merge| is_recorded(&rw, merge)),
        );
    }
    checks.equal(
        "nobody is told anything",
        (told_runs(&rw), notice_reasons(&rw)),
        (Vec::new(), Vec::<String>::new()),
    );
}

fn two_new_tickets(checks: &mut Checks) {
    let (rw, ticket, run, _) = assigned(true);
    let (made, wire) = (MadeHandle::default(), WireHandle::default());
    let script = once(then(
        comments_and_makes_a_ticket(&ticket, &made),
        makes_a_ticket(&made),
    ));
    let ticks = drive(&rw, Opts::new().harness(script).wire(&wire), |dispatcher| {
        vec![dispatcher.tick(), dispatcher.tick()]
    });
    let events = events_of(&ticks);
    let mut news = made.borrow().tickets.clone();
    news.sort();
    let pass = published_after(checks, &rw, &ticket, run, &events);
    let mut expected = news.clone();
    expected.push(ticket.clone());
    checks.equal(
        "the new tickets are published in ID order, then the ticket's branch, each under a request of its own",
        (
            wire.syncs().into_iter().map(|(id, _)| id).collect::<Vec<_>>(),
            wire.sync_requests().len(),
        ),
        (expected, 3),
    );
    if let Some(pass) = pass {
        checks.equal(
            "the pass names both tickets, and each branch holds what the run returned",
            pass.new_tickets.clone(),
            news.clone(),
        );
        for new in &news {
            branch_holds_the_run(checks, &rw, new, &pass);
        }
        checks.equal(
            "one published event for the ticket, counting every commit of the pass",
            (
                published_subject(&events, run),
                published_commits(&events, run),
            ),
            (
                Some((REPOSITORY.to_owned(), ticket.clone())),
                Some(pass.new_commits.len()),
            ),
        );
    }
    checks.equal(
        "the comments of all three tickets are recorded as the factory's",
        rw.recorded_comments(),
        comments_of(&made, run),
    );
}

fn a_pass_that_names_only_a_new_ticket(checks: &mut Checks) {
    let (rw, ticket, run, base) = assigned(true);
    let (made, wire) = (MadeHandle::default(), WireHandle::default());
    let script = once(makes_a_ticket(&made));
    let ticks = drive(&rw, Opts::new().harness(script).wire(&wire), |dispatcher| {
        vec![dispatcher.tick(), dispatcher.tick()]
    });
    let events = events_of(&ticks);
    let Some(new) = made.borrow().tickets.first().cloned() else {
        checks.that("the worker made a ticket", false);
        return;
    };
    let pass = published_after(checks, &rw, &ticket, run, &events);
    checks.equal(
        "the pass names the new ticket's branch and not the ticket's",
        pass.as_ref()
            .map(|pass| pass.refs.keys().cloned().collect::<Vec<_>>()),
        Some(vec![branch_ref(&new)]),
    );
    checks.equal(
        "one request, for the new ticket; the ticket's own branch is not sent",
        wire.syncs()
            .into_iter()
            .map(|(id, _)| id)
            .collect::<Vec<_>>(),
        vec![new.clone()],
    );
    checks.equal(
        "the ticket's published branch is as it was",
        rw.bare_tip(&branch_ref(&ticket)),
        Some(base),
    );
    if let Some(pass) = pass {
        branch_holds_the_run(checks, &rw, &new, &pass);
    }
    checks.equal(
        "the new ticket's comment is recorded as the factory's",
        rw.recorded_comments(),
        comments_of(&made, run),
    );
}

fn a_delisted_repository_with_an_owed_write(checks: &mut Checks) {
    let (rw, ticket, run, _) = seeded();
    let (starts, wire) = (Rc::default(), WireHandle::default());
    rw.world
        .store
        .owe(
            run,
            OwedKind::Sync,
            &RequestId::new().to_string(),
            &serde_json::json!({ "ticket": ticket.to_string() }),
        )
        .unwrap();
    let mut config = rw.world.config.clone();
    config.repositories.clear();
    drive(
        &rw,
        Opts::new().config(config).starts(&starts).wire(&wire),
        |dispatcher| {
            dispatcher.tick();
            dispatcher.tick();
        },
    );
    checks.equal(
        "the run waits at its step with its write still owed",
        (rw.run(run).step, unpaid(&rw.run(run), OwedKind::Sync)),
        (RunStep::Holding, 1),
    );
    checks.equal(
        "nothing was sent and no host was started",
        (wire.syncs().len(), starts.borrow().len()),
        (0, 0),
    );
    checks.equal(
        "the operator is told once, in two ticks, with repository_not_listed",
        (told_runs(&rw), notice_reasons(&rw)),
        (
            vec![(rw.run_subject(&ticket), "repository_not_listed".to_owned())],
            vec!["repository_not_listed".to_owned()],
        ),
    );
}

fn owed_arguments_with_no_ticket(checks: &mut Checks) {
    let (rw, ticket, run, _) = seeded();
    let wire = WireHandle::default();
    rw.world
        .store
        .owe(
            run,
            OwedKind::Sync,
            &RequestId::new().to_string(),
            &serde_json::json!({}),
        )
        .unwrap();
    drive(&rw, Opts::new().wire(&wire), |dispatcher| {
        dispatcher.tick();
        dispatcher.tick();
    });
    checks.equal(
        "nothing is sent, and the run waits at its step with the write owed",
        (
            wire.syncs().len(),
            rw.run(run).step,
            unpaid(&rw.run(run), OwedKind::Sync),
        ),
        (0, RunStep::Holding, 1),
    );
    checks.equal(
        "the operator is told once, in two ticks, with owed_write_unreadable",
        (told_runs(&rw), notice_reasons(&rw)),
        (
            vec![(rw.run_subject(&ticket), "owed_write_unreadable".to_owned())],
            vec!["owed_write_unreadable".to_owned()],
        ),
    );
}

fn owed_arguments_that_cannot_be_read(checks: &mut Checks) {
    // Each case is one write a hand-edited store can hold (Minor 5), in a
    // world of its own: what it owes, under which ID and with which arguments.
    type Case = (
        &'static str,
        OwedKind,
        fn(&ItemId) -> (String, serde_json::Value),
    );
    let cases: [Case; 5] = [
        ("a request ID", OwedKind::Sync, |ticket| {
            (
                "not-a-request-id".to_owned(),
                serde_json::json!({ "ticket": ticket.to_string() }),
            )
        }),
        ("an operation ID", OwedKind::WorkerRecord, |_| {
            (
                "not-an-operation-id".to_owned(),
                serde_json::json!({ "record": null }),
            )
        }),
        ("a record", OwedKind::WorkerRecord, |_| {
            (
                OperationId::new().to_string(),
                serde_json::json!({ "record": { "worker": "Ada" } }),
            )
        }),
        ("a bring-in's IDs", OwedKind::BringIn, |ticket| {
            (
                "1".to_owned(),
                serde_json::json!({ "ticket": ticket.to_string(), "from": "x", "to": "y" }),
            )
        }),
        ("a recorded stop", OwedKind::Sync, |ticket| {
            (
                RequestId::new().to_string(),
                serde_json::json!({ "ticket": ticket.to_string(), "stopped": "made_up_code" }),
            )
        }),
    ];
    for (what, kind, owes) in cases {
        let (rw, ticket, run, _) = seeded();
        let (id, arguments) = owes(&ticket);
        rw.world.store.owe(run, kind, &id, &arguments).unwrap();
        let wire = WireHandle::default();
        drive(&rw, Opts::new().wire(&wire), |dispatcher| {
            dispatcher.tick();
            dispatcher.tick();
        });
        checks.equal(
            &format!(
                "{what} that cannot be read: the operator is told once, with owed_write_unreadable"
            ),
            notice_reasons(&rw),
            vec!["owed_write_unreadable".to_owned()],
        );
        // A recorded stop is finished by the resend, so the run goes on and
        // forgets what it waited for; the others stay waiting and told.
        if what != "a recorded stop" {
            checks.equal(
                &format!("{what}: the store holds it as told under run:"),
                told_runs(&rw),
                vec![(rw.run_subject(&ticket), "owed_write_unreadable".to_owned())],
            );
        }
    }
}

fn an_owed_resend_answers_merge_required(checks: &mut Checks) {
    let (rw, ticket, run, _) = assigned(false);
    let (made, wire) = (MadeHandle::default(), WireHandle::default());
    let script = once(comments(&ticket, &made, HarnessEnd::Exited(0)));
    // The first request answers busy and stays owed; before its resend in
    // tick 3 a person publishes, so the resend finds the branch diverged.
    wire.answer([Answer::Instead(ResultCode::Busy)]);
    let late = Rc::new(Cell::new(None));
    {
        let (person, ticket, late) = (rw.person(), ticket.clone(), late.clone());
        wire.before_sync(2, move || {
            late.set(Some(person.pushes_file(
                &ticket,
                "late-1.txt",
                "A late word.\n",
            )));
        });
    }
    let ticks = drive(&rw, Opts::new().harness(script).wire(&wire), |dispatcher| {
        vec![dispatcher.tick(), dispatcher.tick(), dispatcher.tick()]
    });
    let events = events_of(&ticks);
    published_after(checks, &rw, &ticket, run, &events);
    checks.equal(
        "tick 2 sent the first request (busy); tick 3 sent it again, cancelled it, sent it once more, and then sent one new request: no request of the step went out before the poll and the bring-in",
        sends(&wire),
        vec![
            ("sync", 1),
            ("sync", 1),
            ("cancel", 1),
            ("sync", 1),
            ("sync", 2),
        ],
    );
    let requests = wire.sync_requests();
    checks.that(
        "a poll came between the resend and the new request",
        requests.len() == 2 && polled_between(&wire, requests[0], requests[1]),
    );
    let bare = rw.bare_repository();
    checks.that(
        "the published branch holds the late commit",
        rw.bare_tip(&branch_ref(&ticket))
            .is_some_and(|tip| late.get().is_some_and(|late| reaches(&bare, tip, late))),
    );
}

fn a_lost_lock_between_two_branches(checks: &mut Checks) {
    let (rw, ticket, run, _) = assigned(true);
    let (made, wire) = (MadeHandle::default(), WireHandle::default());
    let script = once(comments_and_makes_a_ticket(&ticket, &made));
    // The lock is taken during the new ticket's request, which is made: the
    // ticket's own request is not sent.
    {
        let person = rw.person();
        wire.before_sync(1, move || person.takes_the_lock());
    }
    let (stopped, after_stop) = drive(&rw, Opts::new().harness(script).wire(&wire), |dispatcher| {
        dispatcher.tick();
        let second = dispatcher.tick();
        (second.stop, (rw.run(run).step, wire.syncs().len()))
    });
    checks.equal(
        "the dispatcher stops for the lock, the run stays at integrated, and only the new ticket was sent",
        (stopped, after_stop),
        (Some(StopReason::LockLost), (RunStep::Integrated, 1)),
    );
    // A new dispatcher takes the lock again and goes on.
    let ticks = drive(&rw, Opts::new().wire(&wire), |dispatcher| {
        vec![dispatcher.tick()]
    });
    let events = events_of(&ticks);
    let Some(new) = made.borrow().tickets.first().cloned() else {
        checks.that("the worker made a ticket", false);
        return;
    };
    checks.equal(
        "the next tick publishes the ticket only: the new ticket is not sent twice",
        wire.syncs()
            .into_iter()
            .map(|(id, _)| id)
            .collect::<Vec<_>>(),
        vec![new.clone(), ticket.clone()],
    );
    ended_as(checks, &rw, run, RunEnded::Exited(0), RunOutcome::Published);
    nothing_owed(checks, &rw, run);
    refs_are(checks, &rw, run, false);
    checks.equal(
        "published and run_ended are printed by the tick that finished it",
        run_events(&events, run, &ticket),
        vec!["published", "run_ended"],
    );
    if let Some(pass) = rw.run(run).pass {
        branch_holds_the_run(checks, &rw, &new, &pass);
        branch_holds_the_run(checks, &rw, &ticket, &pass);
    }
}

fn a_local_and_a_published_commit(checks: &mut Checks) {
    let (rw, ticket, run, base) = assigned(false);
    let (made, wire) = (MadeHandle::default(), WireHandle::default());
    let script = once(comments(&ticket, &made, HarnessEnd::Exited(0)));
    let person = rw.person();
    let theirs = Rc::new(Cell::new(None));
    let local = Rc::new(Cell::new(None));
    let opts = {
        let (theirs, local, ticket) = (theirs.clone(), local.clone(), ticket.clone());
        Opts::new().harness(script).wire(&wire).at_the_end(move || {
            // The clone's own commit keeps a poll from moving its branch to
            // the published one, so both merges are the dispatcher's.
            local.set(Some(person.commits_locally(
                &ticket,
                &ticket_text(&ticket, "build", "Body.\nA local word.\n", Some("Ada")),
            )));
            theirs.set(Some(person.pushes_file(
                &ticket,
                "person.txt",
                "A person's word.\n",
            )));
        })
    };
    let ticks = drive(&rw, opts, |dispatcher| {
        vec![dispatcher.tick(), dispatcher.tick()]
    });
    let events = events_of(&ticks);
    ended_as(checks, &rw, run, RunEnded::Exited(0), RunOutcome::Published);
    let (Some(pass), Some(local), Some(theirs)) = (rw.run(run).pass, local.get(), theirs.get())
    else {
        checks.that("a pass is stored and the person committed twice", false);
        return;
    };
    let bare = rw.bare_repository();
    branch_holds_the_run(checks, &rw, &ticket, &pass);
    checks.that(
        "the published branch holds both of the person's commits",
        rw.bare_tip(&branch_ref(&ticket))
            .is_some_and(|tip| reaches(&bare, tip, local) && reaches(&bare, tip, theirs)),
    );
    for message in [
        format!("Merge factory run {run} into ticket {ticket}"),
        format!("Merge published ticket branch into ticket {ticket}"),
    ] {
        checks.that(
            "a merge of the dispatcher's with this message is published, recorded as the factory's",
            merge_made(&rw, &ticket, base, &message).is_some_and(|merge| is_recorded(&rw, merge)),
        );
    }
    checks.equal(
        "one request, with no cancellation",
        (wire.sync_requests().len(), wire.cancels()),
        (1, 0),
    );
    checks.equal(
        "run_started, published and run_ended are printed, in that order",
        run_events(&events, run, &ticket),
        vec!["run_started", "published", "run_ended"],
    );
}

fn a_park_forgets_the_run_subject(checks: &mut Checks) {
    let (rw, ticket, run, _) = assigned(false);
    let wire = WireHandle::default();
    let script = once(edits_the_body(&ticket, WORKER_BODY));
    let person = rw.person();
    // When the results are read the clone has lost its identity, so the run
    // waits at `passed` and tells identity_required; a person's conflicting
    // edit has landed too, so that with the identity back the run parks.
    let opts = {
        let (person, ticket) = (person.clone(), ticket.clone());
        Opts::new().harness(script).wire(&wire).at_the_end(move || {
            person.changes_identity(false);
            person.pushes_ticket(&ticket, "build", PERSON_BODY, true);
        })
    };
    let (told_while_waiting, ticks) = drive(&rw, opts, |dispatcher| {
        let first = dispatcher.tick();
        let second = dispatcher.tick();
        let told = rw.told(&rw.run_subject(&ticket));
        person.changes_identity(true);
        (told, vec![first, second, dispatcher.tick()])
    });
    let events = events_of(&ticks);
    checks.equal(
        "fixture: the run told identity_required while it waited at passed",
        told_while_waiting,
        Some("identity_required".to_owned()),
    );
    ended_as(checks, &rw, run, RunEnded::Exited(0), RunOutcome::Parked);
    checks.equal(
        "the ticket is parked for the conflict and its hold released",
        (
            rw.parked(&ticket).map(|parked| parked["reason"].clone()),
            rw.holder(&ticket),
        ),
        (Some(serde_json::json!("conflict")), None),
    );
    checks.equal(
        "the run: subject is forgotten with the hold (10-16): only the park is held as told; both notices were written, once each",
        (told_runs(&rw), notice_reasons(&rw)),
        (
            vec![(
                format!("park:{REPOSITORY}:{ticket}:{run}"),
                "conflict".to_owned(),
            )],
            vec!["identity_required".to_owned(), "conflict".to_owned()],
        ),
    );
    checks.equal(
        "parked and run_ended are printed",
        run_events(&events, run, &ticket),
        vec!["run_started", "parked", "run_ended"],
    );
}

fn a_new_ticket_without_its_worktree(checks: &mut Checks) {
    let (rw, ticket, run, _) = assigned(true);
    let (made, wire) = (MadeHandle::default(), WireHandle::default());
    let script = once(comments_and_makes_a_ticket(&ticket, &made));
    let person = rw.person();
    // The clone has lost its identity when the results are read: the new
    // ticket is adopted, then the run waits at `passed` for the bring-in.
    let opts = {
        let person = person.clone();
        Opts::new()
            .harness(script)
            .wire(&wire)
            .at_the_end(move || person.changes_identity(false))
    };
    let ticks = drive(&rw, opts, |dispatcher| {
        let first = dispatcher.tick();
        let second = dispatcher.tick();
        let Some(new) = made.borrow().tickets.first().cloned() else {
            checks.that("the worker made a ticket", false);
            return vec![first, second];
        };
        // What an adoption interrupted between its branch and its worktree
        // leaves: the branch, and no worktree, folder or registration.
        let clone = rw.clone();
        let folder = rw
            .world
            .clone_path(REPOSITORY)
            .join(".manyhands/worktrees")
            .join(new.to_string());
        checks.equal(
            "fixture: the new ticket was adopted whole, and the run waits at passed",
            (
                rw.local_tip(&branch_ref(&new)).is_some(),
                folder.is_dir(),
                rw.run(run).step,
            ),
            (true, true, RunStep::Passed),
        );
        fs::remove_dir_all(&folder).unwrap();
        fs::remove_dir_all(clone.path().join("worktrees").join(new.to_string())).unwrap();
        person.changes_identity(true);
        vec![first, second, dispatcher.tick()]
    });
    let events = events_of(&ticks);
    let Some(new) = made.borrow().tickets.first().cloned() else {
        return;
    };
    ended_as(checks, &rw, run, RunEnded::Exited(0), RunOutcome::Published);
    nothing_owed(checks, &rw, run);
    refs_are(checks, &rw, run, false);
    if let Some(pass) = rw.run(run).pass {
        branch_holds_the_run(checks, &rw, &new, &pass);
        branch_holds_the_run(checks, &rw, &ticket, &pass);
    }
    checks.equal(
        "the new ticket was adopted again: its worktree is back",
        rw.world
            .clone_path(REPOSITORY)
            .join(".manyhands/worktrees")
            .join(new.to_string())
            .is_dir(),
        true,
    );
    checks.equal(
        "run_started, published and run_ended are printed, in that order",
        run_events(&events, run, &ticket),
        vec!["run_started", "published", "run_ended"],
    );
}
