//! The dispatcher's loop (K-10 to K-13, design Part G): polling, recording,
//! surveying, events, notices and stop.
//!
//! A [`Dispatcher`] ticks: it takes the stop requests, checks its lock, gathers
//! what the survey reads once, polls and records each repository that is due,
//! surveys, says what changed since the last survey, tells the operator what
//! is new, and writes its heartbeat. [`Dispatcher::run`] repeats that,
//! waiting in steps of one second between ticks, and writes what each tick
//! said to a sink. Everything that needs the network goes through [`Polls`],
//! time through the injected clock and waiting through the injected sleeper.
//!
//! Nothing here depends on GPUI.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use git2::Repository;
use serde_json::{Map, Value};
use time::OffsetDateTime;

use super::clear::name_of;
use super::paths::{is_definition_hidden, is_hidden};
use super::pause::skip_reason;
use super::rails;
use super::recipients::person;
use super::records::stamp;
use super::run;
use super::setup::{CloneFacts, clone_state};
use super::{
    Audience, ClearPart, CloneState, Ending, FactoryConfig, FactoryLock, FactoryStore,
    FactoryStoreError, FetchRecord, GateHandle, IdleReason, Notice, NoticeOutcome, ObserveError,
    PauseInput, PauseReason, RegisteredSet, RepositoryFacts, RepositoryRecord, RepositoryUrl,
    Serving, SkipReason, StopKind, StoreChoiceState, WaitingFile, WorkerChoice, approved_coverage,
    candidates, choose, governance, record_fetch, send_notice, serving, waiting,
};
use super::{Candidate, ChoiceInput};
use super::{RunEnded, RunKind, RunOutcome, RunStep, WorkerHost, WorkerRun, Workflow};
use crate::canonical::ItemId;
use crate::repository::keys::{SessionCredentialProvider, SessionCredentials};
use crate::repository::{
    CancellationToken, Clock, ClosureTips, DefinitionTip, Mutation, MutationCall, NoProgress,
    PollOnceInput, RepositoryService, RequestId, TicketOrder, path_identity,
};
use crate::results::{FailureClass, ResultCode};

/// How long a notice command may run, counted in the sleeper's steps (R-11).
const NOTICE_LIMIT: Duration = Duration::from_secs(30);

/// How much of a tick's time its notice commands may spend, measured by the
/// durations their waits pass to the sleeper (R-34): a command starts only
/// while at least [`NOTICE_LIMIT`] of it remains.
const NOTICE_BUDGET: Duration = Duration::from_secs(60);

/// What the dispatcher sends a notice through: `send_notice` unless a test
/// says otherwise (F-14).
pub(super) type SendNotice =
    fn(Option<&[String]>, &Notice, &Path, Duration, &mut dyn FnMut(Duration)) -> NoticeOutcome;

/// How many recordings in a row fail on Git before the operator is told (K-14).
const RECORD_FAILURES_TOLD: u32 = 2;

/// The wait between looks at the interrupt, the stop requests and the lock.
const STEP: Duration = Duration::from_secs(1);

/// The grace a run's harness is given between `SIGTERM` and `SIGKILL` when
/// the dispatcher ends the run, for the timeout or for `stop --now` (K-8,
/// K-9).
pub const END_GRACE: Duration = Duration::from_secs(60);

/// Polls a repository once, as an ordinary operation, under `request`.
pub trait Polls {
    fn poll(&mut self, root: &Path, request: &RequestId) -> ResultCode;
}

/// The [`Polls`] given to [`Dispatcher::new`] when [`Dispatcher::with_host`]
/// follows: the publisher serves every poll then, so nothing asks this one,
/// and it answers `internal_error` if something does (design R-8).
pub struct Unused;

impl Polls for Unused {
    fn poll(&mut self, _root: &Path, _request: &RequestId) -> ResultCode {
        ResultCode::InternalError
    }
}

/// The real polls: `poll once` through the service's `execute`, with the
/// session's credentials and a token that is never cancelled, so that a tick
/// finishes.
pub struct ServicePolls<'a, P> {
    service: &'a RepositoryService,
    credentials: &'a mut SessionCredentials<P>,
    cancel: CancellationToken,
}

impl<'a, P> ServicePolls<'a, P> {
    pub fn new(service: &'a RepositoryService, credentials: &'a mut SessionCredentials<P>) -> Self {
        Self {
            service,
            credentials,
            cancel: CancellationToken::new(),
        }
    }
}

impl<P: SessionCredentialProvider> Polls for ServicePolls<'_, P> {
    fn poll(&mut self, root: &Path, request: &RequestId) -> ResultCode {
        self.service
            .execute(
                MutationCall {
                    request_id: *request,
                    confirmation: None,
                    mutation: Mutation::PollOnce(PollOnceInput {
                        root: root.to_owned(),
                    }),
                },
                self.credentials,
                &mut NoProgress,
                &self.cancel,
            )
            .code
    }
}

/// What a dispatcher with a host publishes through (design Part G): the
/// polls of [`Polls`], one synchronization of a ticket's branch under a
/// request ID that never merges (K-2), the cancelling of a request and the
/// factory's close of a ticket against expected tips (K-2). One
/// session's credentials serve all of them, so with a host the publisher also
/// polls, in place of the [`Polls`] given to [`Dispatcher::new`].
pub trait Publisher: Polls {
    /// Synchronizes `ticket`'s branch in the clone at `root` under `request`.
    fn sync(&mut self, root: &Path, ticket: &ItemId, request: &RequestId) -> ResultCode;

    /// Asks `request` to stop, so that a further call under it frees the
    /// reservation.
    fn cancel(&mut self, request: &RequestId) -> ResultCode;

    /// Closes `ticket` in the clone at `root` against `tips` under `request`,
    /// as the factory's own close (K-2): no confirmation, the consent is the
    /// operator's standing one.
    fn close(
        &mut self,
        root: &Path,
        ticket: &ItemId,
        tips: ClosureTips,
        request: &RequestId,
    ) -> CloseAnswer;
}

/// What a close answered: its code, and whether the registry holds an
/// unfinished closure operation of the ticket after the answer (K-13, ruling
/// 2-4): a close that stopped for the operator, a transient stop the same
/// request continues, and a close blocked by an operation already in the way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CloseAnswer {
    pub code: ResultCode,
    pub unfinished: bool,
}

impl<P: SessionCredentialProvider> Publisher for ServicePolls<'_, P> {
    fn sync(&mut self, root: &Path, ticket: &ItemId, request: &RequestId) -> ResultCode {
        self.service
            .factory_item_sync(*request, root, ticket, self.credentials)
            .code
    }

    fn cancel(&mut self, request: &RequestId) -> ResultCode {
        self.service.cancel_request(*request).code
    }

    fn close(
        &mut self,
        root: &Path,
        ticket: &ItemId,
        tips: ClosureTips,
        request: &RequestId,
    ) -> CloseAnswer {
        let envelope =
            self.service
                .factory_ticket_close(*request, root, ticket, tips, self.credentials);
        // Read after the answer: the registry's state, not the envelope's.
        CloseAnswer {
            code: envelope.code,
            unfinished: self.service.factory_close_unfinished(root, ticket),
        }
    }
}

/// What a tick knows without polling.
#[derive(Clone, Debug)]
pub struct Survey {
    /// One per repository of `factory.toml`, in its order.
    pub facts: Vec<RepositoryFacts>,
    pub serving: Serving,
    /// By repository name: the workflow of the source that governs it, read
    /// with `serving` and valid and approved wherever an agent serves.
    pub workflows: BTreeMap<String, Workflow>,
    /// One per worker, in `factory.toml`'s order.
    pub choices: Vec<WorkerChoice>,
    /// The roots of the registrations `factory.toml` does not list.
    pub others: Vec<PathBuf>,
}

/// Why the dispatcher could not do what it set out to.
#[derive(Debug)]
pub enum DispatcherError {
    /// A read of the index or of the definitions failed, with its code.
    Read(ResultCode),
    /// The store could not be read or written.
    Store(FactoryStoreError),
    /// Git could not read a clone.
    Git(String),
}

impl DispatcherError {
    /// The result code the failure answers with.
    pub fn code(&self) -> ResultCode {
        match self {
            Self::Read(code) => *code,
            Self::Store(_) | Self::Git(_) => ResultCode::InternalError,
        }
    }
}

impl std::fmt::Display for DispatcherError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Read(code) => write!(formatter, "a read failed: {}", code.as_str()),
            Self::Store(error) => error.fmt(formatter),
            Self::Git(error) => write!(formatter, "git: {error}"),
        }
    }
}

impl std::error::Error for DispatcherError {}

impl From<FactoryStoreError> for DispatcherError {
    fn from(error: FactoryStoreError) -> Self {
        Self::Store(error)
    }
}

fn read_failure(error: crate::repository::ReadError) -> DispatcherError {
    DispatcherError::Read(error.code())
}

/// What a tick reads before it polls: the registrations' definition sets, the
/// clones' state, and the store's records, last polls and pending polls.
struct Gathered {
    sets: Vec<RegisteredSet>,
    /// One per repository of `factory.toml`: what the clone's checks gave.
    clones: Vec<Result<CloneFacts, CloneState>>,
    records: Vec<RepositoryRecord>,
    polls: Vec<(RepositoryUrl, OffsetDateTime, String)>,
    pending: Vec<(RepositoryUrl, RequestId, OffsetDateTime)>,
}

/// What a tick learned while it polled, which the survey takes in.
#[derive(Default)]
struct Overrides {
    /// By repository name: the code of the poll just made.
    last_poll: HashMap<String, String>,
    /// By repository name: a clone that failed a check after its poll.
    changed: HashMap<String, String>,
    /// Repositories whose recording failed on Git: their tickets are left out
    /// of the tick's choices.
    left_out: HashSet<String>,
    /// The recordings the tick made, polls' and runs', in order: a
    /// repository's name and whether Git could read its clone (K-14).
    recordings: Vec<(String, bool)>,
}

fn gather(
    service: &RepositoryService,
    store: &FactoryStore,
    config: &FactoryConfig,
    directory: &Path,
) -> Result<Gathered, DispatcherError> {
    let sets = service
        .definition_sets(DefinitionTip::Published)
        .map_err(read_failure)?;
    let records = store.repositories()?;
    let polls = store.polls()?;
    let pending = store.pending_polls()?;
    let clones = config
        .repositories
        .iter()
        .map(|entry| clone_state(directory, entry, &entry.clone_path(directory)))
        .collect();
    Ok(Gathered {
        sets,
        clones,
        records,
        polls,
        pending,
    })
}

/// One `RepositoryFacts` per listed repository (design Part G, `survey`).
fn build_facts(
    config: &FactoryConfig,
    directory: &Path,
    gathered: &Gathered,
    overrides: &Overrides,
    with_last_poll: bool,
) -> Vec<RepositoryFacts> {
    config
        .repositories
        .iter()
        .enumerate()
        .map(|(index, entry)| {
            let path = entry.clone_path(directory);
            // A registry root is stored: only the clone's path is resolved, and
            // a clone that is not there yet is compared as spelled.
            let registration = gathered.sets.iter().find(|set| {
                set.root == path || path_identity::is_at(&path, &set.root).unwrap_or(false)
            });
            let clone = match overrides.changed.get(&entry.name) {
                Some(reason) => CloneState::Changed(reason.clone()),
                None => match &gathered.clones[index] {
                    Ok(_) => CloneState::Present,
                    Err(state) => state.clone(),
                },
            };
            let last_poll = with_last_poll
                .then(|| {
                    overrides.last_poll.get(&entry.name).cloned().or_else(|| {
                        gathered
                            .polls
                            .iter()
                            .find(|(source, _, _)| *source == entry.url)
                            .map(|(_, _, code)| code.clone())
                    })
                })
                .flatten();
            RepositoryFacts {
                name: entry.name.clone(),
                source: entry.url.clone(),
                root: registration.map_or(path, |set| set.root.clone()),
                clone,
                registered: registration.is_some(),
                record: gathered
                    .records
                    .iter()
                    .find(|record| record.source == entry.url)
                    .cloned(),
                pull_request: registration.is_some_and(|set| set.pull_request),
                last_poll,
            }
        })
        .collect()
}

/// The skips, pauses and choices from what was gathered and what the tick's
/// polls added (K-7, K-9).
#[allow(clippy::too_many_arguments)]
fn assemble(
    service: &RepositoryService,
    store: &FactoryStore,
    config: &FactoryConfig,
    directory: &Path,
    gathered: &Gathered,
    overrides: &Overrides,
    now: OffsetDateTime,
    harnesses: Option<&BTreeSet<String>>,
) -> Result<Survey, DispatcherError> {
    let facts = build_facts(config, directory, gathered, overrides, true);
    let sets: Vec<RegisteredSet> = gathered
        .sets
        .iter()
        .filter(|set| facts.iter().any(|f| f.registered && f.root == set.root))
        .cloned()
        .collect();
    let others: Vec<PathBuf> = gathered
        .sets
        .iter()
        .filter(|set| !facts.iter().any(|f| f.registered && f.root == set.root))
        .map(|set| set.root.clone())
        .collect();
    let coverage = approved_coverage(store)?;
    let governed = governance(&sets, Some(&coverage));
    let mut waits: BTreeMap<RepositoryUrl, Vec<WaitingFile>> = BTreeMap::new();
    for set in &sets {
        if let (Some(url), Ok(Some(definitions))) = (&set.url, &set.set) {
            waits.insert(url.clone(), waiting(Some(store), url, &definitions.files)?);
        }
    }
    let served = serving(&PauseInput {
        config,
        repositories: &facts,
        sets: &sets,
        governance: &governed,
        waiting: &waits,
        harnesses,
        refused: &store
            .login_refusals()?
            .into_iter()
            .map(|refusal| refusal.harness)
            .collect(),
    });
    let mut found: BTreeMap<(String, String), Vec<Candidate>> = BTreeMap::new();
    for agent in &config.agents {
        for (repository, definition) in served.serves.get(&agent.agent).into_iter().flatten() {
            if overrides.left_out.contains(repository) {
                continue;
            }
            let Some(root) = facts
                .iter()
                .find(|facts| facts.name == *repository)
                .map(|facts| facts.root.clone())
            else {
                continue;
            };
            let resolved = service.resolve_repository(&root).map_err(read_failure)?;
            for (index, alternative) in definition.take.iter().enumerate() {
                let list = service
                    .list_tickets_ordered(&resolved, &alternative.filter, TicketOrder::Priority)
                    .map_err(read_failure)?;
                found
                    .entry((agent.agent.clone(), repository.clone()))
                    .or_default()
                    .extend(candidates(&list, index, repository));
            }
        }
    }
    let state = StoreChoiceState::new(store, config);
    let backoff: BTreeSet<String> = store
        .backoffs(now)?
        .into_iter()
        .map(|backoff| backoff.worker)
        .collect();
    let choices = choose(&ChoiceInput {
        config,
        serving: &served,
        candidates: &found,
        state: &state,
        backoff: &backoff,
    });
    if let Some(error) = state.first_error() {
        return Err(DispatcherError::Store(FactoryStoreError::Corrupt(error)));
    }
    let mut workflows = BTreeMap::new();
    for repository in &facts {
        let hub = governed
            .repositories
            .iter()
            .find(|governed| governed.root == repository.root)
            .and_then(|governed| governed.sources.first());
        let workflow = hub
            .and_then(|hub| sets.iter().find(|set| set.root == *hub))
            .and_then(|set| set.set.as_ref().ok())
            .and_then(Option::as_ref)
            .and_then(|set| set.workflow.as_ref())
            .and_then(|workflow| workflow.as_ref().ok());
        if let Some(workflow) = workflow {
            workflows.insert(repository.name.clone(), workflow.clone());
        }
    }
    Ok(Survey {
        facts,
        serving: served,
        workflows,
        choices,
        others,
    })
}

/// Gathers the survey without polling (design Part G). With `harnesses`, the
/// ones this machine can run, an agent whose harness is not among them is
/// paused; without, none is.
pub fn survey(
    service: &RepositoryService,
    store: &FactoryStore,
    config: &FactoryConfig,
    directory: &Path,
    harnesses: Option<&BTreeSet<String>>,
) -> Result<Survey, DispatcherError> {
    survey_at(
        service,
        store,
        config,
        directory,
        OffsetDateTime::now_utc(),
        harnesses,
    )
}

/// [`survey`] with the backoffs read at `now`: a worker is in backoff when
/// its `until` is after it.
pub fn survey_at(
    service: &RepositoryService,
    store: &FactoryStore,
    config: &FactoryConfig,
    directory: &Path,
    now: OffsetDateTime,
    harnesses: Option<&BTreeSet<String>>,
) -> Result<Survey, DispatcherError> {
    let gathered = gather(service, store, config, directory)?;
    assemble(
        service,
        store,
        config,
        directory,
        &gathered,
        &Overrides::default(),
        now,
        harnesses,
    )
}

/// What a dispatcher is given besides its collaborators.
pub struct DispatcherOptions<'a> {
    pub directory: &'a Path,
    pub config: &'a FactoryConfig,
    pub clock: Arc<dyn Clock>,
    /// The time, in nanoseconds since the Unix epoch, noted before the lock
    /// was taken: a stop request made at or after it is this dispatcher's.
    pub started_nanos: i128,
    pub dry_run: bool,
    /// The gate to close after the first tick, when prompts are on (R-13).
    pub prompts: Option<GateHandle>,
}

/// Why `run` ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StopReason {
    /// `factory stop` asked.
    Request,
    /// The first Ctrl-C.
    Interrupt,
    /// A poll answered one of the key codes.
    Key(ResultCode),
    /// The lock path no longer names the file held.
    LockLost,
    /// The store could not be read or written.
    Store,
    /// An event could not be written.
    Output,
    /// A dry run finished its one tick.
    DryRun,
    /// With [`Until::OneRun`]: the run that reached the host has ended.
    Once,
    /// With [`Until::Idle`]: nothing is left to do.
    Idle,
}

/// When `run` stops besides a stop request, an interrupt and the failures
/// that stop it (K-12).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Until {
    /// Only for a cause.
    #[default]
    Stopped,
    /// After one run of kind `run` that reached the host, through its action
    /// and letting go.
    OneRun,
    /// When no worker has a ticket to take and nothing waits on the
    /// dispatcher.
    Idle,
}

impl StopReason {
    /// The text the events and the store carry.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Request => "request",
            Self::Interrupt => "interrupt",
            Self::Key(code) => code.as_str(),
            Self::LockLost => "lock_lost",
            Self::Store => "store",
            Self::Output => "output",
            Self::DryRun => "dry_run",
            Self::Once => "once",
            Self::Idle => "idle",
        }
    }

    /// The result code the stop answers with; the command's exit status comes
    /// from it (ruling 7-3).
    pub fn code(self) -> ResultCode {
        match self {
            Self::Request | Self::Interrupt | Self::DryRun | Self::Once | Self::Idle => {
                ResultCode::Ok
            }
            Self::Key(code) => code,
            Self::LockLost => ResultCode::InvalidPath,
            Self::Store | Self::Output => ResultCode::InternalError,
        }
    }

    /// Whether the operator is told of this stop (K-12): a request, an
    /// interrupt and a dry run are not causes.
    fn is_told(self) -> bool {
        matches!(
            self,
            Self::Key(_) | Self::LockLost | Self::Store | Self::Output
        )
    }
}

/// How a told notice came out, as the `notice` event says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeResult {
    Sent,
    Failed,
    Killed,
    SpawnFailed,
    Logged,
    LogFailed,
    /// A dry run tells nobody.
    NotSent,
}

impl NoticeResult {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Sent => "sent",
            Self::Failed => "failed",
            Self::Killed => "killed",
            Self::SpawnFailed => "spawn_failed",
            Self::Logged => "logged",
            Self::LogFailed => "log_failed",
            Self::NotSent => "not_sent",
        }
    }

    /// Whether the notice counts as told: it was sent or logged.
    pub fn delivered(self) -> bool {
        matches!(self, Self::Sent | Self::Logged)
    }
}

impl From<NoticeOutcome> for NoticeResult {
    fn from(outcome: NoticeOutcome) -> Self {
        match outcome {
            NoticeOutcome::Sent => Self::Sent,
            NoticeOutcome::Failed(_) => Self::Failed,
            NoticeOutcome::Killed => Self::Killed,
            NoticeOutcome::SpawnFailed(_) => Self::SpawnFailed,
            NoticeOutcome::Logged => Self::Logged,
            NoticeOutcome::LogFailed => Self::LogFailed,
        }
    }
}

/// One thing the dispatcher says (K-13).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    pub at: OffsetDateTime,
    pub kind: EventKind,
}

/// The kinds of event and their members (design Part G).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EventKind {
    Started {
        pid: u32,
        directory: String,
        repositories: Vec<String>,
        workers: Vec<String>,
        dry_run: bool,
    },
    Polled {
        repository: String,
        code: ResultCode,
    },
    Recorded {
        repository: String,
        commits: usize,
        comments: usize,
        changes: usize,
    },
    Skipped {
        repository: String,
        reason: SkipReason,
    },
    Unskipped {
        repository: String,
    },
    Paused {
        agent: String,
        repository: String,
        reason: PauseReason,
    },
    Unpaused {
        agent: String,
        repository: String,
    },
    WouldTake {
        worker: String,
        agent: String,
        repository: String,
        ticket: ItemId,
        slug: Option<String>,
        title: Option<String>,
    },
    Idle {
        worker: String,
        agent: String,
        reason: IdleReason,
    },
    Notice {
        subject: String,
        reason: String,
        outcome: NoticeResult,
    },
    Error {
        repository: Option<String>,
        code: ResultCode,
    },
    Stopping {
        reason: StopReason,
    },
    Stopped {
        reason: StopReason,
        code: ResultCode,
    },
    /// A worker's run began on the host (K-14).
    RunStarted {
        worker: String,
        agent: String,
        repository: String,
        ticket: ItemId,
        run: i64,
    },
    /// A run ended, whatever the step it came from (K-14).
    RunEnded {
        worker: String,
        run: i64,
        end: RunEnded,
        outcome: RunOutcome,
    },
    /// A run's commits were published; `commits` is how many.
    Published {
        repository: String,
        ticket: ItemId,
        run: i64,
        commits: usize,
    },
    /// A run's ticket was flagged.
    Flagged {
        repository: String,
        ticket: ItemId,
        run: i64,
        rule: String,
        reason: String,
    },
    /// A run's ticket was parked.
    Parked {
        repository: String,
        ticket: ItemId,
        run: i64,
        reason: String,
    },
    /// A worker let go of a ticket it held.
    LetGo {
        worker: String,
        repository: String,
        ticket: ItemId,
    },
    /// The factory's close closed a ticket (K-13).
    Closed {
        repository: String,
        ticket: ItemId,
        run: i64,
    },
    /// A ticket was handed back to its person (K-6); `reason` is a code.
    HandedBack {
        repository: String,
        ticket: ItemId,
        run: i64,
        reason: String,
    },
    /// The factory's close stopped for the operator (K-13); `code` is the
    /// close's answer.
    CloseStopped {
        repository: String,
        ticket: ItemId,
        run: i64,
        code: String,
    },
    /// A run's ticket was marked stuck (K-8); `reason` is `max_runs` or
    /// `no_commits`.
    Stuck {
        repository: String,
        ticket: ItemId,
        run: i64,
        reason: String,
    },
    /// The dispatcher asked a run's host to end it (K-8, K-9); `cause` is
    /// `timed_out` or `stopped`.
    EndingRun {
        worker: String,
        repository: String,
        ticket: ItemId,
        run: i64,
        cause: Ending,
    },
    /// A worker begins no run until `until` (K-8); `reason` is `rate_limited`
    /// or `host_failed`.
    BackingOff {
        worker: String,
        reason: String,
        until: OffsetDateTime,
    },
    /// A clear run ended (K-10): `result` is its own, a code from the closed
    /// list: `cleared`, `nothing_to_clear`, `park_unresolved`, `conflict` or a
    /// write's answer code.
    Cleared {
        repository: String,
        ticket: ItemId,
        request: i64,
        cleared: Vec<ClearPart>,
        result: String,
    },
}

/// One member of an event, before it is written as JSON or as a line.
enum Member {
    Text(String),
    Number(u64),
    Bool(bool),
    Null,
    List(Vec<String>),
}

fn text(value: &str) -> Member {
    Member::Text(value.to_owned())
}

/// A run's ID, which the store numbers from 1.
fn run_number(run: i64) -> Member {
    Member::Number(u64::try_from(run).unwrap_or_default())
}

fn optional(value: &Option<String>) -> Member {
    value.as_deref().map_or(Member::Null, text)
}

impl EventKind {
    fn name(&self) -> &'static str {
        match self {
            Self::Started { .. } => "started",
            Self::Polled { .. } => "polled",
            Self::Recorded { .. } => "recorded",
            Self::Skipped { .. } => "skipped",
            Self::Unskipped { .. } => "unskipped",
            Self::Paused { .. } => "paused",
            Self::Unpaused { .. } => "unpaused",
            Self::WouldTake { .. } => "would_take",
            Self::Idle { .. } => "idle",
            Self::Notice { .. } => "notice",
            Self::Error { .. } => "error",
            Self::Stopping { .. } => "stopping",
            Self::Stopped { .. } => "stopped",
            Self::RunStarted { .. } => "run_started",
            Self::RunEnded { .. } => "run_ended",
            Self::Published { .. } => "published",
            Self::Flagged { .. } => "flagged",
            Self::Parked { .. } => "parked",
            Self::LetGo { .. } => "let_go",
            Self::Closed { .. } => "closed",
            Self::HandedBack { .. } => "handed_back",
            Self::CloseStopped { .. } => "close_stopped",
            Self::Stuck { .. } => "stuck",
            Self::EndingRun { .. } => "ending_run",
            Self::BackingOff { .. } => "backing_off",
            Self::Cleared { .. } => "cleared",
        }
    }

    fn members(&self) -> Vec<(&'static str, Member)> {
        match self {
            Self::Started {
                pid,
                directory,
                repositories,
                workers,
                dry_run,
            } => vec![
                ("pid", Member::Number(u64::from(*pid))),
                ("directory", text(directory)),
                ("repositories", Member::List(repositories.clone())),
                ("workers", Member::List(workers.clone())),
                ("dry_run", Member::Bool(*dry_run)),
            ],
            Self::Polled { repository, code } => {
                vec![
                    ("repository", text(repository)),
                    ("code", text(code.as_str())),
                ]
            }
            Self::Recorded {
                repository,
                commits,
                comments,
                changes,
            } => vec![
                ("repository", text(repository)),
                ("commits", Member::Number(*commits as u64)),
                ("comments", Member::Number(*comments as u64)),
                ("changes", Member::Number(*changes as u64)),
            ],
            Self::Skipped { repository, reason } => vec![
                ("repository", text(repository)),
                ("reason", text(reason.as_str())),
            ],
            Self::Unskipped { repository } => vec![("repository", text(repository))],
            Self::Paused {
                agent,
                repository,
                reason,
            } => vec![
                ("agent", text(agent)),
                ("repository", text(repository)),
                ("reason", text(reason.as_str())),
            ],
            Self::Unpaused { agent, repository } => {
                vec![("agent", text(agent)), ("repository", text(repository))]
            }
            Self::WouldTake {
                worker,
                agent,
                repository,
                ticket,
                slug,
                title,
            } => vec![
                ("worker", text(worker)),
                ("agent", text(agent)),
                ("repository", text(repository)),
                ("ticket", text(&ticket.to_string())),
                ("slug", optional(slug)),
                ("title", optional(title)),
            ],
            Self::Idle {
                worker,
                agent,
                reason,
            } => vec![
                ("worker", text(worker)),
                ("agent", text(agent)),
                ("reason", text(reason.as_str())),
            ],
            Self::Notice {
                subject,
                reason,
                outcome,
            } => vec![
                ("subject", text(subject)),
                ("reason", text(reason)),
                ("outcome", text(outcome.as_str())),
            ],
            Self::Error { repository, code } => vec![
                ("repository", optional(repository)),
                ("code", text(code.as_str())),
            ],
            Self::Stopping { reason } => vec![("reason", text(reason.as_str()))],
            Self::Stopped { reason, code } => vec![
                ("reason", text(reason.as_str())),
                ("code", text(code.as_str())),
            ],
            Self::RunStarted {
                worker,
                agent,
                repository,
                ticket,
                run,
            } => vec![
                ("worker", text(worker)),
                ("agent", text(agent)),
                ("repository", text(repository)),
                ("ticket", text(&ticket.to_string())),
                ("run", run_number(*run)),
            ],
            Self::RunEnded {
                worker,
                run,
                end,
                outcome,
            } => vec![
                ("worker", text(worker)),
                ("run", run_number(*run)),
                ("end", text(&end.to_text())),
                ("outcome", text(outcome.as_str())),
            ],
            Self::Published {
                repository,
                ticket,
                run,
                commits,
            } => vec![
                ("repository", text(repository)),
                ("ticket", text(&ticket.to_string())),
                ("run", run_number(*run)),
                ("commits", Member::Number(*commits as u64)),
            ],
            Self::Flagged {
                repository,
                ticket,
                run,
                rule,
                reason,
            } => vec![
                ("repository", text(repository)),
                ("ticket", text(&ticket.to_string())),
                ("run", run_number(*run)),
                ("rule", text(rule)),
                ("reason", text(reason)),
            ],
            Self::Parked {
                repository,
                ticket,
                run,
                reason,
            } => vec![
                ("repository", text(repository)),
                ("ticket", text(&ticket.to_string())),
                ("run", run_number(*run)),
                ("reason", text(reason)),
            ],
            Self::LetGo {
                worker,
                repository,
                ticket,
            } => vec![
                ("worker", text(worker)),
                ("repository", text(repository)),
                ("ticket", text(&ticket.to_string())),
            ],
            Self::Closed {
                repository,
                ticket,
                run,
            } => vec![
                ("repository", text(repository)),
                ("ticket", text(&ticket.to_string())),
                ("run", run_number(*run)),
            ],
            Self::HandedBack {
                repository,
                ticket,
                run,
                reason,
            } => vec![
                ("repository", text(repository)),
                ("ticket", text(&ticket.to_string())),
                ("run", run_number(*run)),
                ("reason", text(reason)),
            ],
            Self::CloseStopped {
                repository,
                ticket,
                run,
                code,
            } => vec![
                ("repository", text(repository)),
                ("ticket", text(&ticket.to_string())),
                ("run", run_number(*run)),
                ("code", text(code)),
            ],
            Self::Stuck {
                repository,
                ticket,
                run,
                reason,
            } => vec![
                ("repository", text(repository)),
                ("ticket", text(&ticket.to_string())),
                ("run", run_number(*run)),
                ("reason", text(reason)),
            ],
            Self::EndingRun {
                worker,
                repository,
                ticket,
                run,
                cause,
            } => vec![
                ("worker", text(worker)),
                ("repository", text(repository)),
                ("ticket", text(&ticket.to_string())),
                ("run", run_number(*run)),
                ("cause", text(cause.as_str())),
            ],
            Self::BackingOff {
                worker,
                reason,
                until,
            } => vec![
                ("worker", text(worker)),
                ("reason", text(reason)),
                ("until", text(&at_text(*until))),
            ],
            Self::Cleared {
                repository,
                ticket,
                request,
                cleared,
                result,
            } => vec![
                ("repository", text(repository)),
                ("ticket", text(&ticket.to_string())),
                ("request", run_number(*request)),
                (
                    "cleared",
                    Member::List(
                        cleared
                            .iter()
                            .map(|part| part.as_str().to_owned())
                            .collect(),
                    ),
                ),
                ("result", text(result)),
            ],
        }
    }
}

/// Whether `character` is written as an escape in a line and in JSON: a
/// control character, U+2028 and U+2029, and what hides text (K-13, R-6).
fn hides(character: char) -> bool {
    is_hidden(character) || is_definition_hidden(character)
}

/// `at` as the events say it: UTC, nine fractional digits.
fn at_text(at: OffsetDateTime) -> String {
    stamp(at).unwrap_or_else(|_| at.to_string())
}

/// `text` as an event's line writes a value: in quotes, `"` and `\` escaped by
/// `\`, each hidden character as `\u{..}`. `factory status` writes its text
/// the same way.
pub fn quote_text(text: &str) -> String {
    quoted(text)
}

/// `text` in quotes: `"` and `\` escaped by `\`, each hidden character as
/// `\u{..}`.
fn quoted(text: &str) -> String {
    let mut written = String::with_capacity(text.len() + 2);
    written.push('"');
    for character in text.chars() {
        match character {
            '"' => written.push_str("\\\""),
            '\\' => written.push_str("\\\\"),
            hidden if hides(hidden) => {
                written.push_str(&format!("\\u{{{:x}}}", u32::from(hidden)));
            }
            plain => written.push(plain),
        }
    }
    written.push('"');
    written
}

impl Event {
    /// One JSON object on one line: `event`, `at` and the kind's members,
    /// with every hidden character written as a `\u` escape, a surrogate
    /// pair above U+FFFF.
    pub fn to_json(&self) -> String {
        let mut object = Map::new();
        object.insert("event".to_owned(), Value::from(self.kind.name()));
        object.insert("at".to_owned(), Value::from(at_text(self.at)));
        for (name, member) in self.kind.members() {
            let value = match member {
                Member::Text(text) => Value::from(text),
                Member::Number(number) => Value::from(number),
                Member::Bool(flag) => Value::from(flag),
                Member::Null => Value::Null,
                Member::List(items) => Value::from(items),
            };
            object.insert(name.to_owned(), value);
        }
        let json = Value::Object(object).to_string();
        let mut written = String::with_capacity(json.len());
        for character in json.chars() {
            if hides(character) {
                let mut units = [0u16; 2];
                for unit in character.encode_utf16(&mut units) {
                    written.push_str(&format!("\\u{unit:04x}"));
                }
            } else {
                written.push(character);
            }
        }
        written
    }

    /// `<at> <kind>` then `name=value` pairs: text quoted and escaped,
    /// numbers and booleans bare, none as `null`, a list as `["x","y"]`.
    pub fn to_line(&self) -> String {
        let mut line = format!("{} {}", at_text(self.at), self.kind.name());
        for (name, member) in self.kind.members() {
            let value = match member {
                Member::Text(text) => quoted(&text),
                Member::Number(number) => number.to_string(),
                Member::Bool(flag) => flag.to_string(),
                Member::Null => "null".to_owned(),
                Member::List(items) => format!(
                    "[{}]",
                    items
                        .iter()
                        .map(|item| quoted(item))
                        .collect::<Vec<_>>()
                        .join(",")
                ),
            };
            line.push_str(&format!(" {name}={value}"));
        }
        line
    }
}

/// What a tick did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TickResult {
    pub events: Vec<Event>,
    pub stop: Option<StopReason>,
}

/// Whether a poll's answer stops the dispatcher (K-10 step 4).
pub(super) fn is_key_code(code: ResultCode) -> bool {
    matches!(
        code,
        ResultCode::NoSelectedKey
            | ResultCode::KeyUnavailable
            | ResultCode::UnlockRequired
            | ResultCode::UnlockFailed
            | ResultCode::KeyRejected
    )
}

/// Whether a poll's answer is a failure the operator is told of (K-12): one
/// that neither skips the repository nor stops the dispatcher, other than a
/// transient code, `discovery_pending` and `index_unavailable`.
fn is_told_failure(code: ResultCode) -> bool {
    matches!(code.failure_class(), Some(class) if class != FailureClass::Transient)
        && !is_key_code(code)
        && !matches!(
            code,
            ResultCode::DiscoveryPending
                | ResultCode::IndexUnavailable
                | ResultCode::RecoveryRequired
        )
}

/// What a notice says, before it is cleaned and sent.
struct Telling {
    subject: String,
    repository: String,
    /// The ticket's ID, short code and title as the published index has them;
    /// empty for a notice that is about no ticket.
    ticket: String,
    slug: String,
    title: String,
    reason: String,
    detail: String,
    /// Not a notice: the subject is forgotten (ruling 9-6).
    forget: bool,
    /// Who it is for; resolved into recipients when it is told (R-9).
    audience: Audience,
    /// Owed from the store's outbox: told until every recipient is told, and
    /// then removed from it.
    owed: bool,
}

impl Default for Telling {
    fn default() -> Self {
        Self {
            subject: String::new(),
            repository: String::new(),
            ticket: String::new(),
            slug: String::new(),
            title: String::new(),
            reason: String::new(),
            detail: String::new(),
            forget: false,
            audience: Audience::Operator,
            owed: false,
        }
    }
}

/// One recipient of a notice (K-7): the role its telling is stored under,
/// `operator` or `person:<identity>`, and the identity the command is told.
#[derive(Clone, Debug)]
struct Recipient {
    key: String,
    identity: String,
}

/// What resolving a notice's person needs, from the tick's survey: the
/// repositories as a run's steps see them, and the approved workflows.
struct Context<'c> {
    repos: Vec<run::Repo>,
    workflows: &'c BTreeMap<String, Workflow>,
}

/// Where the telling of a tick stands: the time the notice commands' waits
/// have taken, and the interrupt as it was when the telling began (a Ctrl-C
/// already pressed, as during a drain, ends nothing).
struct Round<'i> {
    spent: Duration,
    interrupted: &'i dyn Fn() -> bool,
    was_interrupted: bool,
}

/// How the telling of a batch of notices ended.
enum Flow {
    /// Every notice that could be told was.
    Done,
    /// The tick's budget for notice commands is spent (R-34).
    Spent,
    /// A stop, a lost lock or a Ctrl-C ends the telling (R-12).
    Stop(StopReason),
}

/// What a call into a run's steps said: its events (at `now`) go on, its
/// notices are queued, and the stop it asks for is answered.
fn absorb(
    report: run::Report,
    now: OffsetDateTime,
    events: &mut Vec<Event>,
    told: &mut Vec<run::Voiced>,
    recordings: &mut Vec<(String, bool)>,
) -> Option<StopReason> {
    events.extend(
        report
            .events
            .into_iter()
            .map(|kind| Event { at: now, kind }),
    );
    told.extend(report.told);
    recordings.extend(report.recordings);
    report.stop
}

/// The repositories a run's steps work in: those of `factory.toml` whose
/// clone passes the checks, with the roots the registrations hold.
fn run_repositories(
    config: &FactoryConfig,
    directory: &Path,
    gathered: &Gathered,
    overrides: &Overrides,
) -> Vec<run::Repo> {
    let roots: Vec<PathBuf> = build_facts(config, directory, gathered, overrides, false)
        .into_iter()
        .map(|facts| facts.root)
        .collect();
    run::Repo::of(config, directory, &roots)
}

/// How polling a repository ended.
enum Polled {
    Went,
    /// A key code: the polling ends, and the dispatcher stops.
    Key(ResultCode),
    /// The store could not be written: the dispatcher stops.
    Store,
}

pub struct Dispatcher<'a> {
    service: &'a RepositoryService,
    store: &'a FactoryStore,
    options: DispatcherOptions<'a>,
    lock: Option<&'a FactoryLock>,
    polls: &'a mut dyn Polls,
    /// With a host, what the dispatcher publishes through; it also polls, in
    /// place of `polls` (R-18).
    publisher: Option<&'a mut dyn Publisher>,
    /// The host runs start on. Runs are on when there is one.
    host: Option<&'a mut dyn WorkerHost>,
    /// The harnesses this machine can run, when the dispatcher was given them:
    /// an agent whose harness is not among them is paused (K-12).
    harnesses: Option<BTreeSet<String>>,
    /// The runs started on the host that have not been handled, by run ID.
    live: Vec<(i64, Box<dyn WorkerRun>)>,
    /// The runs whose end the wait has already ended a wait for (R-10).
    reported: HashSet<i64>,
    /// A stop was taken, or a first Ctrl-C, while runs were in flight: no run
    /// starts, and the dispatcher goes on until none is running (R-25).
    draining: bool,
    sleep: &'a mut dyn FnMut(Duration),
    /// The last survey that was gathered whole.
    survey: Option<Survey>,
    /// No tick has sent a poll yet: the next that does polls every
    /// repository and is the key check.
    first_tick: bool,
    /// The tick in progress has sent a poll.
    sent_poll: bool,
    /// `run` has written its start to the store, so ticks write heartbeats.
    running: bool,
    last_tick: Option<OffsetDateTime>,
    /// How a notice is sent.
    send: SendNotice,
    /// The strongest stop request taken and not yet acted on, `stop_now`
    /// over `stop` (R-12, K-9).
    pending_stop: Option<StopKind>,
    /// The events of what the wait did between ticks (a run ended for its
    /// timeout or for `stop --now`), which `run` writes after the wait.
    held: Vec<Event>,
    /// When `run` stops besides a cause (K-12).
    until: Until,
    /// The runs of kind `run` this dispatcher began, for `Until::OneRun`
    /// (R-28).
    once_runs: Vec<i64>,
    /// The tick's telling left an owed notice unattempted (K-12).
    unattempted: bool,
    /// By repository: how many recordings in a row failed on Git. Kept in
    /// memory: a restart starts over (R-29).
    record_failures: HashMap<String, u32>,
}

impl<'a> Dispatcher<'a> {
    /// Does no I/O.
    pub fn new(
        service: &'a RepositoryService,
        store: &'a FactoryStore,
        options: DispatcherOptions<'a>,
        lock: Option<&'a FactoryLock>,
        polls: &'a mut dyn Polls,
        sleep: &'a mut dyn FnMut(Duration),
    ) -> Result<Dispatcher<'a>, DispatcherError> {
        Ok(Dispatcher {
            service,
            store,
            options,
            lock,
            polls,
            publisher: None,
            host: None,
            harnesses: None,
            live: Vec::new(),
            reported: HashSet::new(),
            draining: false,
            sleep,
            survey: None,
            first_tick: true,
            sent_poll: false,
            running: false,
            last_tick: None,
            send: send_notice,
            pending_stop: None,
            held: Vec::new(),
            until: Until::Stopped,
            once_runs: Vec::new(),
            unattempted: false,
            record_failures: HashMap::new(),
        })
    }

    /// Stops `run` also as `until` says (K-12); the default is only for a
    /// cause.
    pub fn until(mut self, until: Until) -> Self {
        self.until = until;
        self
    }

    /// Sends notices through `send` (F-14).
    #[cfg(all(test, unix))]
    pub(super) fn with_sender(mut self, send: SendNotice) -> Self {
        self.send = send;
        self
    }

    /// The strongest stop request taken and not yet acted on.
    #[cfg(all(test, unix))]
    pub(super) fn pending_stop(&self) -> Option<StopKind> {
        self.pending_stop
    }

    /// Turns runs on (R-18): the dispatcher starts runs on `host`, and
    /// `publisher` serves its polls in place of the [`Polls`] given to
    /// [`Dispatcher::new`], so that one session's credentials serve every
    /// remote call. Without it the dispatcher is Cycle 06's.
    pub fn with_host(
        mut self,
        host: &'a mut dyn WorkerHost,
        publisher: &'a mut dyn Publisher,
    ) -> Self {
        self.host = Some(host);
        self.publisher = Some(publisher);
        self
    }

    /// Gives the dispatcher the harnesses this machine can run: an agent
    /// whose harness is not among them is paused with `harness_unavailable`
    /// (K-12). Without it no agent is paused for its harness.
    pub fn with_harnesses(mut self, harnesses: BTreeSet<String>) -> Self {
        self.harnesses = Some(harnesses);
        self
    }

    /// One tick: the seven steps of design Part G. The prompt gate closes
    /// when the first tick that sent a poll ends (K-10 step 2, R-13): a first
    /// tick that could not gather polls nothing, and the key is still to be
    /// checked.
    pub fn tick(&mut self) -> TickResult {
        self.tick_with(&|| false)
    }

    /// `tick`, told whether the operator has pressed Ctrl-C (R-12).
    pub(super) fn tick_with(&mut self, interrupted: &dyn Fn() -> bool) -> TickResult {
        let first = self.first_tick;
        self.sent_poll = false;
        let result = self.tick_steps(first, interrupted);
        if first && self.sent_poll {
            self.first_tick = false;
            if let Some(gate) = &self.options.prompts {
                gate.close();
            }
        }
        result
    }

    /// Takes the stop requests made since the dispatcher started, keeping the
    /// strongest kind as the pending stop (`stop_now` over `stop`, K-9); says
    /// whether there were any.
    fn take_stop_requests(&mut self) -> Result<bool, FactoryStoreError> {
        let kinds = self.store.take_stop_requests(self.options.started_nanos)?;
        for kind in &kinds {
            self.pending_stop = Some(match (self.pending_stop, kind) {
                (Some(StopKind::StopNow), _) | (_, StopKind::StopNow) => StopKind::StopNow,
                _ => StopKind::Stop,
            });
        }
        Ok(!kinds.is_empty())
    }

    fn event(&self, at: OffsetDateTime, kind: EventKind) -> Event {
        Event { at, kind }
    }

    /// Ends the runs at `running` that are to end (K-8, K-9): all of them with
    /// `stopped` while a `stop --now` is pending, and, with `timeouts`, those
    /// whose window began a timeout ago with `timed_out`. Each is asked of
    /// its host once, and `ending_run` goes to `events`. `Some` when the
    /// store fails.
    fn end_runs(&mut self, timeouts: bool, events: &mut Vec<Event>) -> Option<StopReason> {
        let stop_now = self.pending_stop == Some(StopKind::StopNow);
        if self.host.is_none()
            || self.options.dry_run
            || self.live.is_empty()
            || !(stop_now || timeouts)
        {
            return None;
        }
        // Every ending is a write: the lock is checked before any (K-9), at
        // each of the three places that end runs.
        if self.lock.is_some_and(|lock| !lock.still_held()) {
            return Some(StopReason::LockLost);
        }
        let Ok(runs) = self.store.unended_runs() else {
            return Some(StopReason::Store);
        };
        let now = self.options.clock.now();
        let serving = Serving::default();
        let workflows = BTreeMap::new();
        let mut counts = run::Counts::default();
        let mut report = run::Report::default();
        {
            let mut env = self.run_env(&[], &serving, &workflows, &mut counts);
            rails::end_runs(&mut env, &runs, stop_now, timeouts, &mut report);
        }
        events.extend(
            report
                .events
                .into_iter()
                .map(|kind| Event { at: now, kind }),
        );
        report.stop
    }

    fn tick_steps(&mut self, first: bool, interrupted: &dyn Fn() -> bool) -> TickResult {
        let now = self.options.clock.now();
        self.last_tick = Some(now);
        let config = self.options.config;
        let directory = self.options.directory;
        let mut events: Vec<Event> = Vec::new();
        let mut stop: Option<StopReason> = None;

        // 1. The stop requests.
        match self.take_stop_requests() {
            Ok(true) => stop = Some(StopReason::Request),
            Ok(false) => {}
            Err(_) => {
                return TickResult {
                    events,
                    stop: Some(StopReason::Store),
                };
            }
        }

        // A `stop --now` taken, now or before, ends every run at running (K-9).
        if let Some(reason) = self.end_runs(false, &mut events) {
            return TickResult {
                events,
                stop: Some(reason),
            };
        }

        // 2. The lock.
        if self.lock.is_some_and(|lock| !lock.still_held()) {
            return TickResult {
                events,
                stop: Some(StopReason::LockLost),
            };
        }

        // 3. What the survey reads, once; then each repository that is due.
        // With a host, the writes an unended run owes are sent again first,
        // before any poll (K-9 step 2).
        let hosted = self.host.is_some() && self.publisher.is_some() && !self.options.dry_run;
        let mut answers: Vec<(String, ResultCode)> = Vec::new();
        let mut overrides = Overrides::default();
        let mut gathered = None;
        let mut told: Vec<run::Voiced> = Vec::new();
        let mut counts = run::Counts::default();
        let mut halted = false;
        match gather(self.service, self.store, config, directory) {
            Ok(found) => gathered = Some(found),
            Err(DispatcherError::Store(_)) => {
                return TickResult {
                    events,
                    stop: Some(StopReason::Store),
                };
            }
            Err(error) => events.push(self.event(
                now,
                EventKind::Error {
                    repository: None,
                    code: error.code(),
                },
            )),
        }
        if hosted && let Some(found) = &gathered {
            let repos = run_repositories(config, directory, found, &overrides);
            let serving = Serving::default();
            let workflows = BTreeMap::new();
            let mut report = run::Report::default();
            {
                let mut env = self.run_env(&repos, &serving, &workflows, &mut counts);
                run::pay_owed(&mut env, &mut report);
            }
            if let Some(reason) = absorb(
                report,
                now,
                &mut events,
                &mut told,
                &mut overrides.recordings,
            ) {
                // Nothing more happens in the tick (ruling 8-11).
                return TickResult {
                    events,
                    stop: Some(reason),
                };
            }
        }
        if let Some(found) = &gathered {
            match self.poll_due(found, first, now, &mut events, &mut answers, &mut overrides) {
                Some(Polled::Store) => {
                    return TickResult {
                        events,
                        stop: Some(StopReason::Store),
                    };
                }
                Some(Polled::Key(code)) => {
                    stop = Some(StopReason::Key(code));
                    halted = true;
                }
                Some(Polled::Went) | None => {}
            }
        }
        // What the polls fetched is what the survey reads: the definitions are
        // read again after them (K-3, K-10 step 3). The facts that decided
        // which repositories to poll were gathered before.
        if let Some(found) = gathered.as_mut() {
            match self.service.definition_sets(DefinitionTip::Published) {
                Ok(sets) => found.sets = sets,
                Err(error) => {
                    events.push(self.event(
                        now,
                        EventKind::Error {
                            repository: None,
                            code: error.code(),
                        },
                    ));
                    gathered = None;
                }
            }
        }

        // Every unended run is carried forward, in run ID order, judging
        // whether its agent runs here from the definitions and pauses just
        // read (K-9 step 4).
        if hosted
            && !halted
            && let Some(found) = &gathered
        {
            match assemble(
                self.service,
                self.store,
                config,
                directory,
                found,
                &overrides,
                now,
                self.harnesses.as_ref(),
            ) {
                Ok(read) => {
                    let repos = run_repositories(config, directory, found, &overrides);
                    let mut report = run::Report::default();
                    // A stop starts nothing, a clear included (as `begin`).
                    let taking = stop.is_none() && !self.draining;
                    {
                        let mut env =
                            self.run_env(&repos, &read.serving, &read.workflows, &mut counts);
                        // The clear requests are taken after the owed writes
                        // and the polls and before the runs are carried, so a
                        // clear run started now is carried in this tick
                        // (K-10).
                        if taking {
                            run::clear::take_clears(&mut env, &mut report);
                        }
                        let runs = match env.store.unended_runs() {
                            Ok(runs) => runs,
                            Err(_) => {
                                report.stop = Some(StopReason::Store);
                                Vec::new()
                            }
                        };
                        for run in &runs {
                            if report.stop.is_some() {
                                break;
                            }
                            run::advance(&mut env, run, false, &mut report);
                        }
                    }
                    if let Some(reason) = absorb(
                        report,
                        now,
                        &mut events,
                        &mut told,
                        &mut overrides.recordings,
                    ) {
                        // Nothing more happens in the tick (ruling 8-11).
                        return TickResult {
                            events,
                            stop: Some(reason),
                        };
                    }
                }
                Err(DispatcherError::Store(_)) => {
                    return TickResult {
                        events,
                        stop: Some(StopReason::Store),
                    };
                }
                Err(error) => events.push(self.event(
                    now,
                    EventKind::Error {
                        repository: None,
                        code: error.code(),
                    },
                )),
            }
        }

        // 4 and 5. The survey, and what differs from the last: the choice,
        // made after the runs were carried, for the workers with no run.
        let mut survey = None;
        if let Some(found) = &gathered {
            match assemble(
                self.service,
                self.store,
                config,
                directory,
                found,
                &overrides,
                now,
                self.harnesses.as_ref(),
            ) {
                Ok(assembled) => {
                    for kind in survey_events(self.survey.as_ref(), &assembled) {
                        events.push(self.event(now, kind));
                    }
                    survey = Some(assembled);
                }
                Err(DispatcherError::Store(_)) => {
                    return TickResult {
                        events,
                        stop: Some(StopReason::Store),
                    };
                }
                Err(error) => events.push(self.event(
                    now,
                    EventKind::Error {
                        repository: None,
                        code: error.code(),
                    },
                )),
            }
        }

        // A worker that lets go of the ticket it holds takes nothing in this
        // tick, and a run starts for each other worker whose choice is a
        // ticket, unless a stop has been taken (K-9 steps 6 and 7).
        if hosted
            && !halted
            && let (Some(found), Some(read)) = (&gathered, &survey)
        {
            let repos = run_repositories(config, directory, found, &overrides);
            let mut report = run::Report::default();
            let beginning = stop.is_none() && !self.draining;
            let ended =
                self.letting_go_and_beginning(read, &repos, &mut counts, beginning, &mut report);
            if ended.is_err() {
                return TickResult {
                    events,
                    stop: Some(StopReason::Store),
                };
            }
            if let Some(reason) = absorb(
                report,
                now,
                &mut events,
                &mut told,
                &mut overrides.recordings,
            ) {
                // Nothing more happens in the tick (ruling 8-11).
                return TickResult {
                    events,
                    stop: Some(reason),
                };
            }
        }

        // 6. The notices.
        match self.tell(
            survey.as_ref(),
            &answers,
            &overrides.recordings,
            &told,
            now,
            &mut events,
            interrupted,
        ) {
            Ok(Some(reason)) => {
                stop.get_or_insert(reason);
            }
            Ok(None) => {}
            Err(_) => {
                return TickResult {
                    events,
                    stop: Some(StopReason::Store),
                };
            }
        }

        // The stops `until` asks for (K-12), as a stop request is taken: at
        // the end of the tick, after the notices.
        if stop.is_none() && !self.options.dry_run && !self.draining {
            match self.stop_for_until(survey.as_ref(), now) {
                Ok(reason) => stop = reason,
                Err(_) => stop = Some(StopReason::Store),
            }
        }
        if let Some(survey) = survey {
            self.survey = Some(survey);
        }

        // 7. The heartbeat.
        if self.running && !self.options.dry_run && self.store.heartbeat(now).is_err() {
            stop = Some(StopReason::Store);
        }
        TickResult { events, stop }
    }

    /// The stop `until` asks for at the end of a tick (K-12).
    ///
    /// `OneRun`: a run of kind `run` this dispatcher began has ended, through
    /// its action and letting go, having reached the host (R-28). `Idle`: no
    /// worker chose a ticket, no worker in backoff holds a ticket, no clear
    /// request is untaken, every owed notice was attempted at the tick, and
    /// every run or clear not ended waits on a reason told under `run:` with
    /// its own repository's name (a clear run's waits are told so, too;
    /// `clear:` is the owed end of an ended clear, never a wait).
    fn stop_for_until(
        &self,
        survey: Option<&Survey>,
        now: OffsetDateTime,
    ) -> Result<Option<StopReason>, FactoryStoreError> {
        match self.until {
            Until::Stopped => Ok(None),
            Until::OneRun => {
                Ok(reached_and_ended(self.store, &self.once_runs)?.then_some(StopReason::Once))
            }
            Until::Idle => Ok(self.is_idle(survey, now)?.then_some(StopReason::Idle)),
        }
    }

    /// Whether nothing is left to do at the end of the tick (K-12).
    fn is_idle(
        &self,
        survey: Option<&Survey>,
        now: OffsetDateTime,
    ) -> Result<bool, FactoryStoreError> {
        // Without this tick's survey nobody's choice is known.
        let Some(survey) = survey else {
            return Ok(false);
        };
        if survey
            .choices
            .iter()
            .any(|choice| matches!(choice, WorkerChoice::Take { .. }))
            || self.unattempted
        {
            return Ok(false);
        }
        for backoff in self.store.backoffs(now)? {
            if !self.store.held_tickets(&backoff.worker)?.is_empty() {
                return Ok(false);
            }
        }
        if self
            .store
            .pending_clears()?
            .iter()
            .any(|request| request.taken_at.is_none())
        {
            return Ok(false);
        }
        let told = self.store.told_all()?;
        for run in self.store.unended_runs()? {
            // A run in progress of a listed repository waits on nothing,
            // whatever `run:` subject its ticket still has from a wait that is
            // over (K-12): the drain is for a stop, not a reason to be idle.
            // A run of a repository no longer listed never leaves its step
            // and is excused by its told subject, as before.
            if matches!(run.step, RunStep::Started | RunStep::Running)
                && self
                    .options
                    .config
                    .repositories
                    .iter()
                    .any(|entry| entry.url == run.source)
            {
                return Ok(false);
            }
            // A run's waits are told under `run:` and its own repository's
            // name, whatever its kind (`waits_on`, `not_listed`); a `clear:`
            // notice is the owed end of an ended clear and waits for nothing.
            let names = self.wait_names(&run.source)?;
            let ticket = run.ticket.to_string();
            let waits = told.iter().any(|(subject, _)| {
                names
                    .iter()
                    .any(|name| *subject == format!("run:{name}:{ticket}"))
            });
            if !waits {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// The names a run of `source` tells its waits under (`run:<name>:...`):
    /// the `factory.toml` entry's, the name the repository was registered
    /// under, and the last segment of its URL, which a repository no longer
    /// listed is told by.
    fn wait_names(&self, source: &RepositoryUrl) -> Result<Vec<String>, FactoryStoreError> {
        let mut names = Vec::new();
        if let Some(entry) = self
            .options
            .config
            .repositories
            .iter()
            .find(|entry| entry.url == *source)
        {
            names.push(entry.name.clone());
        }
        if let Some(registered) = self.store.repository(source)? {
            names.push(registered.name);
        }
        names.push(name_of(source));
        Ok(names)
    }

    /// The environment a run's steps work in (R-18), made of the dispatcher's
    /// own parts, which a step borrows one by one.
    fn run_env<'e>(
        &'e mut self,
        repos: &'e [run::Repo],
        serving: &'e Serving,
        workflows: &'e BTreeMap<String, Workflow>,
        counts: &'e mut run::Counts,
    ) -> run::RunEnv<'e> {
        run::RunEnv {
            service: self.service,
            store: self.store,
            config: self.options.config,
            directory: self.options.directory,
            clock: &*self.options.clock,
            host: self.host.as_deref_mut().expect("a host"),
            publisher: self.publisher.as_deref_mut().expect("a publisher"),
            lock: self.lock,
            repos,
            serving,
            workflows,
            live: &mut self.live,
            counts,
        }
    }

    /// Steps 6 and 7 of the tick: the tickets held by a worker that is idle
    /// on nothing matching, or whose choice is another ticket, or that
    /// `factory.toml` no longer lists, are let go through `release` runs; and
    /// a run begins for every other worker whose choice is a ticket.
    fn letting_go_and_beginning(
        &mut self,
        read: &Survey,
        repos: &[run::Repo],
        counts: &mut run::Counts,
        beginning: bool,
        report: &mut run::Report,
    ) -> Result<(), FactoryStoreError> {
        let config = self.options.config;
        let listed = |worker: &str| {
            config
                .agents
                .iter()
                .any(|agent| agent.workers.iter().any(|name| name == worker))
        };
        let mut letting_go: HashSet<String> = HashSet::new();
        let mut releases: Vec<(String, String, RepositoryUrl, ItemId)> = Vec::new();
        let mut begins: Vec<(String, String, Candidate)> = Vec::new();
        for choice in &read.choices {
            let (worker, agent, candidate) = match choice {
                WorkerChoice::Take {
                    worker,
                    agent,
                    candidate,
                } => (worker, agent, Some(candidate)),
                WorkerChoice::Idle {
                    worker,
                    agent,
                    reason,
                } => {
                    if *reason != IdleReason::NothingMatches {
                        continue;
                    }
                    (worker, agent, None)
                }
            };
            for (source, ticket) in self.store.held_tickets(worker)? {
                if candidate.is_none_or(|candidate| candidate.ticket != ticket) {
                    letting_go.insert(worker.clone());
                    releases.push((worker.clone(), agent.clone(), source, ticket));
                }
            }
            if let Some(candidate) = candidate {
                begins.push((worker.clone(), agent.clone(), candidate.clone()));
            }
        }
        for entry in &config.repositories {
            for (ticket, worker) in self.store.held(&entry.url)? {
                if !listed(&worker) {
                    releases.push((worker, String::new(), entry.url.clone(), ticket));
                }
            }
        }
        let serving = read.serving.clone();
        let workflows = read.workflows.clone();
        let one_run = self.until == Until::OneRun;
        let mut once_runs = std::mem::take(&mut self.once_runs);
        let mut env = self.run_env(repos, &serving, &workflows, counts);
        for (worker, agent, source, ticket) in &releases {
            run::release(&mut env, worker, agent, source, ticket, report);
        }
        let mut result = Ok(());
        if beginning {
            for (worker, agent, candidate) in &begins {
                if report.stop.is_some() {
                    break;
                }
                if letting_go.contains(worker) {
                    continue;
                }
                // One run at a time, and none once one reached the host
                // (R-28, R-38): a run that ended without reaching it is
                // replaced by the next.
                if one_run {
                    match one_run_holds(env.store, &once_runs) {
                        Ok(true) => break,
                        Ok(false) => {}
                        Err(error) => {
                            result = Err(error);
                            break;
                        }
                    }
                }
                if let Some(run) = run::begin(&mut env, worker, agent, candidate, report)
                    && one_run
                {
                    once_runs.push(run);
                }
            }
        }
        self.once_runs = once_runs;
        result
    }

    /// Step 3: each repository that is due and is not skipped (a skip for
    /// `recovery_required` apart, which only a poll lifts) is polled, after a
    /// poll a killed dispatcher left pending is sent again (decision 16), and
    /// recorded. A key code ends the polling.
    fn poll_due(
        &mut self,
        gathered: &Gathered,
        first: bool,
        now: OffsetDateTime,
        events: &mut Vec<Event>,
        answers: &mut Vec<(String, ResultCode)>,
        overrides: &mut Overrides,
    ) -> Option<Polled> {
        let config = self.options.config;
        let directory = self.options.directory;
        let everything = first || self.options.dry_run;
        let interval =
            time::Duration::try_from(config.poll_interval).unwrap_or(time::Duration::MAX);
        let before_polls = build_facts(config, directory, gathered, overrides, false);
        let mut outcome = None;
        for (index, entry) in config.repositories.iter().enumerate() {
            let Ok(clone) = &gathered.clones[index] else {
                continue;
            };
            let facts = &before_polls[index];
            if skip_reason(facts).is_some() {
                continue;
            }
            let due = everything
                || gathered
                    .polls
                    .iter()
                    .find(|(source, _, _)| *source == entry.url)
                    .is_none_or(|(_, polled, _)| now - *polled >= interval);
            if !due {
                continue;
            }
            let root = facts.root.clone();
            let pending = gathered
                .pending
                .iter()
                .find(|(source, _, _)| *source == entry.url)
                .map(|(_, request, _)| *request);
            if let Some(request) = pending {
                // A poll a killed dispatcher left: sent again under its own
                // request, answered and cleared like any poll.
                match self.poll_once(
                    &entry.name,
                    &entry.url,
                    &root,
                    &request,
                    clone,
                    now,
                    events,
                    answers,
                    overrides,
                ) {
                    Polled::Went => {}
                    other => {
                        outcome = Some(other);
                        break;
                    }
                }
            }
            let request = RequestId::new();
            if self.store.begin_poll(&entry.url, request, now).is_err() {
                return Some(Polled::Store);
            }
            if let other @ (Polled::Key(_) | Polled::Store) = self.poll_once(
                &entry.name,
                &entry.url,
                &root,
                &request,
                clone,
                now,
                events,
                answers,
                overrides,
            ) {
                outcome = Some(other);
            }
            if outcome.is_some() {
                break;
            }
        }
        outcome
    }

    #[allow(clippy::too_many_arguments)]
    fn poll_once(
        &mut self,
        name: &str,
        source: &RepositoryUrl,
        root: &Path,
        request: &RequestId,
        clone: &CloneFacts,
        now: OffsetDateTime,
        events: &mut Vec<Event>,
        answers: &mut Vec<(String, ResultCode)>,
        overrides: &mut Overrides,
    ) -> Polled {
        self.sent_poll = true;
        let code = match self.publisher.as_deref_mut() {
            Some(publisher) => publisher.poll(root, request),
            None => self.polls.poll(root, request),
        };
        events.push(self.event(
            now,
            EventKind::Polled {
                repository: name.to_owned(),
                code,
            },
        ));
        if self.store.end_poll(source).is_err()
            || self
                .store
                .repository_polled(source, now, code.as_str())
                .is_err()
        {
            return Polled::Store;
        }
        answers.push((name.to_owned(), code));
        overrides
            .last_poll
            .insert(name.to_owned(), code.as_str().to_owned());
        match self.record(root, source, clone) {
            Ok(FetchRecord {
                commits,
                comment_events,
                change_events,
            }) => {
                overrides.recordings.push((name.to_owned(), true));
                if commits + comment_events + change_events > 0 {
                    events.push(self.event(
                        now,
                        EventKind::Recorded {
                            repository: name.to_owned(),
                            commits,
                            comments: comment_events,
                            changes: change_events,
                        },
                    ));
                }
            }
            Err(ObserveError::Repository(problem)) => {
                overrides.changed.insert(name.to_owned(), problem);
            }
            Err(ObserveError::Git(_)) => {
                overrides.recordings.push((name.to_owned(), false));
                events.push(self.event(
                    now,
                    EventKind::Error {
                        repository: Some(name.to_owned()),
                        code: ResultCode::InternalError,
                    },
                ));
                overrides.left_out.insert(name.to_owned());
            }
            Err(ObserveError::Store(_)) => return Polled::Store,
        }
        if is_key_code(code) {
            Polled::Key(code)
        } else {
            Polled::Went
        }
    }

    fn record(
        &self,
        root: &Path,
        source: &RepositoryUrl,
        clone: &CloneFacts,
    ) -> Result<FetchRecord, ObserveError> {
        let repository = Repository::open(root).map_err(ObserveError::Git)?;
        record_fetch(
            self.store,
            &repository,
            source,
            &clone.remote,
            &clone.primary,
        )
    }
}

/// The events for what differs between the last survey and this one (K-13):
/// each skip, pause, choice and idle that is new or changed, and each skip and
/// pause that ended; all of them when there is no last survey.
fn survey_events(last: Option<&Survey>, now: &Survey) -> Vec<EventKind> {
    let mut kinds = Vec::new();
    let empty = Survey {
        facts: Vec::new(),
        serving: Serving::default(),
        workflows: BTreeMap::new(),
        choices: Vec::new(),
        others: Vec::new(),
    };
    let last = last.unwrap_or(&empty);
    for (repository, reason) in &now.serving.skipped {
        if last.serving.skipped.get(repository) != Some(reason) {
            kinds.push(EventKind::Skipped {
                repository: repository.clone(),
                reason: *reason,
            });
        }
    }
    for repository in last.serving.skipped.keys() {
        if !now.serving.skipped.contains_key(repository) {
            kinds.push(EventKind::Unskipped {
                repository: repository.clone(),
            });
        }
    }
    for ((agent, repository), reason) in &now.serving.paused {
        if last
            .serving
            .paused
            .get(&(agent.clone(), repository.clone()))
            != Some(reason)
        {
            kinds.push(EventKind::Paused {
                agent: agent.clone(),
                repository: repository.clone(),
                reason: *reason,
            });
        }
    }
    for (agent, repository) in last.serving.paused.keys() {
        if !now
            .serving
            .paused
            .contains_key(&(agent.clone(), repository.clone()))
        {
            kinds.push(EventKind::Unpaused {
                agent: agent.clone(),
                repository: repository.clone(),
            });
        }
    }
    for choice in &now.choices {
        let worker = match choice {
            WorkerChoice::Take { worker, .. } | WorkerChoice::Idle { worker, .. } => worker,
        };
        let before = last.choices.iter().find(|before| match before {
            WorkerChoice::Take { worker: other, .. } | WorkerChoice::Idle { worker: other, .. } => {
                other == worker
            }
        });
        if before == Some(choice) {
            continue;
        }
        kinds.push(match choice {
            WorkerChoice::Take {
                worker,
                agent,
                candidate,
            } => EventKind::WouldTake {
                worker: worker.clone(),
                agent: agent.clone(),
                repository: candidate.repository.clone(),
                ticket: candidate.ticket.clone(),
                slug: candidate.slug.clone(),
                title: candidate.title.clone(),
            },
            WorkerChoice::Idle {
                worker,
                agent,
                reason,
            } => EventKind::Idle {
                worker: worker.clone(),
                agent: agent.clone(),
                reason: *reason,
            },
        });
    }
    kinds
}

/// Whether `Until::OneRun` allows no run to begin (R-28, R-38): a run of kind
/// `run` is not ended, or one this dispatcher began (`began`) ended having
/// reached the host.
fn one_run_holds(store: &FactoryStore, began: &[i64]) -> Result<bool, FactoryStoreError> {
    if store
        .unended_runs()?
        .iter()
        .any(|run| run.kind == RunKind::Run)
    {
        return Ok(true);
    }
    reached_and_ended(store, began)
}

/// Whether a run of `began` ended, through its action and letting go, having
/// reached the host (R-28).
fn reached_and_ended(store: &FactoryStore, began: &[i64]) -> Result<bool, FactoryStoreError> {
    for run in began {
        if store
            .run_progress(*run)?
            .is_some_and(|progress| progress.step == RunStep::Ended && progress.reached_host)
        {
            return Ok(true);
        }
    }
    Ok(false)
}

impl Dispatcher<'_> {
    /// Step 6 (K-12, K-7): the operator is told of each skip, pause and poll
    /// failure that is new or whose reason changed, a ticket's person and the
    /// operator of each flag, park and stuck ticket, and each recipient of
    /// each notice a step owes, once per reason; a subject whose reason ended
    /// is forgotten. All are told in one order, within the tick's budget, with
    /// a check before each for a stop request, a lost lock and a Ctrl-C (R-12,
    /// R-34): the stop that ends the telling is the `Ok`. A store failure is
    /// the `Err`.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn tell(
        &mut self,
        survey: Option<&Survey>,
        answers: &[(String, ResultCode)],
        recordings: &[(String, bool)],
        runs: &[run::Voiced],
        now: OffsetDateTime,
        events: &mut Vec<Event>,
        interrupted: &dyn Fn() -> bool,
    ) -> Result<Option<StopReason>, FactoryStoreError> {
        let dry = self.options.dry_run;
        self.unattempted = false;
        let mut tellings = Vec::new();
        // The notices a step owes come first: they are the oldest (R-34).
        for owed in self.store.owed_notices()? {
            let entry = self
                .options
                .config
                .repositories
                .iter()
                .find(|entry| entry.url == owed.source);
            // A repository `factory.toml` no longer lists has no clone to read
            // a person from: its notice goes to the operator (R-33).
            let (repository, audience, slug, title) = match entry {
                Some(entry) => {
                    let (slug, title) = self.labels(survey, &entry.name, &owed.ticket);
                    (entry.name.clone(), owed.audience, slug, title)
                }
                None => (
                    String::new(),
                    Audience::Operator,
                    String::new(),
                    String::new(),
                ),
            };
            tellings.push(Telling {
                subject: owed.subject,
                repository,
                ticket: owed.ticket.to_string(),
                slug,
                title,
                reason: owed.reason,
                detail: owed.detail.unwrap_or_default(),
                forget: false,
                audience,
                owed: true,
            });
        }
        if let Some(survey) = survey {
            let mut current = HashSet::new();
            for (repository, reason) in &survey.serving.skipped {
                let subject = format!("skip:{repository}");
                tellings.push(Telling {
                    subject: subject.clone(),
                    repository: repository.clone(),
                    reason: reason.as_str().to_owned(),
                    detail: format!("{repository} is skipped: {}", reason.as_str()),
                    ..Telling::default()
                });
                current.insert(subject);
            }
            for ((agent, repository), reason) in &survey.serving.paused {
                // One notice tells a refused login, owed by the run that met
                // it, not one for each agent and repository it pauses.
                if *reason == PauseReason::LoginRefused {
                    continue;
                }
                let subject = format!("pause:{agent}:{repository}");
                tellings.push(Telling {
                    subject: subject.clone(),
                    repository: repository.clone(),
                    reason: reason.as_str().to_owned(),
                    detail: format!("{agent} is paused for {repository}: {}", reason.as_str()),
                    ..Telling::default()
                });
                current.insert(subject);
            }
            if !dry {
                for (subject, _) in self.store.told_all()? {
                    let ended = (subject.starts_with("skip:") || subject.starts_with("pause:"))
                        && !current.contains(&subject);
                    if ended {
                        self.store.untell(&subject)?;
                    }
                }
            }
        }
        // A repository's recordings that fail on Git two in a row are told
        // once under `record:`; one that succeeds forgets it (K-14, R-29).
        // The tick counts once, by the last recording it made.
        let mut last: Vec<(&str, bool)> = Vec::new();
        for (repository, read) in recordings {
            match last.iter_mut().find(|(name, _)| name == repository) {
                Some(seen) => seen.1 = *read,
                None => last.push((repository, *read)),
            }
        }
        for (repository, read) in last {
            let subject = format!("record:{repository}");
            if read {
                self.record_failures.remove(repository);
                if !dry {
                    self.store.untell_all(&subject)?;
                }
                continue;
            }
            let failures = self
                .record_failures
                .entry(repository.to_owned())
                .or_default();
            *failures += 1;
            if *failures >= RECORD_FAILURES_TOLD {
                tellings.push(Telling {
                    subject,
                    repository: repository.to_owned(),
                    reason: "record_failed".to_owned(),
                    detail: format!("recording {repository} failed on Git"),
                    ..Telling::default()
                });
            }
        }
        for (repository, code) in answers {
            let subject = format!("poll:{repository}");
            if *code == ResultCode::Ok {
                if !dry {
                    self.store.untell(&subject)?;
                }
            } else if is_told_failure(*code) {
                tellings.push(Telling {
                    subject,
                    repository: repository.clone(),
                    reason: code.as_str().to_owned(),
                    detail: format!("polling {repository} answered {}", code.as_str()),
                    ..Telling::default()
                });
            }
        }
        // A run that waits on an answer, once per reason (K-14), and every
        // flag and park the store holds, once each, so that a stop before the
        // telling loses none.
        for voiced in runs {
            let told = match voiced {
                run::Voiced::Tell(told) => told,
                run::Voiced::Forget(subject) => {
                    tellings.push(Telling {
                        subject: subject.clone(),
                        forget: true,
                        ..Telling::default()
                    });
                    continue;
                }
            };
            let (slug, title) = self.labels(survey, &told.repository, &told.ticket);
            tellings.push(Telling {
                subject: told.subject.clone(),
                repository: told.repository.clone(),
                ticket: told.ticket.to_string(),
                slug,
                title,
                reason: told.reason.clone(),
                detail: told.detail.clone(),
                ..Telling::default()
            });
        }
        for (source, ticket, state) in self.store.marked_tickets()? {
            let Some(entry) = self
                .options
                .config
                .repositories
                .iter()
                .find(|entry| entry.url == source)
            else {
                continue;
            };
            for (kind, text) in [
                ("flag", &state.flagged),
                ("park", &state.parked),
                ("stuck", &state.stuck),
            ] {
                let Some(marked) = text
                    .as_deref()
                    .and_then(|text| serde_json::from_str::<Value>(text).ok())
                else {
                    continue;
                };
                let (Some(run), Some(reason)) = (marked["run"].as_i64(), marked["reason"].as_str())
                else {
                    continue;
                };
                let (slug, title) = self.labels(survey, &entry.name, &ticket);
                tellings.push(Telling {
                    subject: format!("{kind}:{}:{ticket}:{run}", entry.name),
                    repository: entry.name.clone(),
                    ticket: ticket.to_string(),
                    slug,
                    title,
                    reason: reason.to_owned(),
                    detail: format!(
                        "{ticket} in {} is {} run {run}: {reason}",
                        entry.name,
                        match kind {
                            "flag" => "flagged by",
                            "park" => "parked by",
                            _ => "stuck at",
                        }
                    ),
                    audience: Audience::PersonAndOperator,
                    ..Telling::default()
                });
            }
        }

        // Every notice of the tick is told in one order (K-7, R-34), whatever
        // is forgotten in it. A subject forgotten before all its notices of
        // this tick, or with one still to come, is forgotten first; one
        // forgotten after its last notice is forgotten after the telling,
        // even a telling cut short.
        let mut batch: Vec<&Telling> = Vec::new();
        let mut hoisted: Vec<&str> = Vec::new();
        let mut forgotten_after: Vec<&str> = Vec::new();
        for (position, telling) in tellings.iter().enumerate() {
            if !telling.forget {
                batch.push(telling);
                continue;
            }
            let told = |others: &[Telling]| {
                others
                    .iter()
                    .any(|other| !other.forget && other.subject == telling.subject)
            };
            if told(&tellings[..position]) && !told(&tellings[position + 1..]) {
                forgotten_after.push(&telling.subject);
            } else {
                hoisted.push(&telling.subject);
            }
        }
        if !dry {
            for subject in hoisted {
                self.store.untell_all(subject)?;
            }
        }

        // The persons are read from the survey's repositories and approved
        // workflows; without a survey nobody's person can be told this tick.
        let context = survey
            .filter(|_| {
                tellings
                    .iter()
                    .any(|telling| telling.audience != Audience::Operator)
            })
            .map(|survey| {
                let roots: Vec<PathBuf> = survey
                    .facts
                    .iter()
                    .map(|facts| facts.root.clone())
                    .collect();
                Context {
                    repos: run::Repo::of(self.options.config, self.options.directory, &roots),
                    workflows: &survey.workflows,
                }
            });
        let mut round = Round {
            spent: Duration::ZERO,
            interrupted,
            was_interrupted: interrupted(),
        };
        let flow = self.deliver_batch(&batch, context.as_ref(), now, events, &mut round)?;
        if !dry {
            for subject in forgotten_after {
                self.store.untell_all(subject)?;
            }
        }
        // The budget spent or a stop ended the telling: an owed notice left
        // may be one that was not attempted (K-12).
        if !matches!(flow, Flow::Done) && !self.store.owed_notices()?.is_empty() {
            self.unattempted = true;
        }
        Ok(match flow {
            Flow::Stop(reason) => Some(reason),
            Flow::Done | Flow::Spent => None,
        })
    }

    /// Tells each notice of `batch` to each of its recipients not yet told
    /// its reason, in one order: those never attempted first, oldest first,
    /// then those whose last attempt failed (R-34). Before each notice it
    /// checks the budget and then for a stop (R-12).
    fn deliver_batch(
        &mut self,
        batch: &[&Telling],
        context: Option<&Context<'_>>,
        now: OffsetDateTime,
        events: &mut Vec<Event>,
        round: &mut Round<'_>,
    ) -> Result<Flow, FactoryStoreError> {
        let dry = self.options.dry_run;
        let mut clones: HashMap<String, Option<Repository>> = HashMap::new();
        let mut resolved: Vec<Vec<Recipient>> = Vec::with_capacity(batch.len());
        let mut keys: Vec<(String, String)> = Vec::new();
        let mut due: Vec<Option<(usize, usize)>> = Vec::new();
        for (index, telling) in batch.iter().enumerate() {
            let recipients = self
                .recipients(telling, context, &mut clones)
                .unwrap_or_default();
            let mut pending = false;
            for (position, recipient) in recipients.iter().enumerate() {
                if !self.is_told(telling, recipient)? {
                    keys.push((telling.subject.clone(), recipient.key.clone()));
                    due.push(Some((index, position)));
                    pending = true;
                }
            }
            // Every recipient was told already: an owed notice that a stop
            // left in the outbox leaves it now.
            if telling.owed
                && !pending
                && !dry
                && let Some(first) = recipients.first()
            {
                self.store
                    .notice_told(&telling.subject, &first.key, &telling.reason, now, true)?;
            }
            // An owed notice with nobody to tell yet waits for a tick that
            // can resolve its person: it was not attempted (K-12).
            if telling.owed && recipients.is_empty() {
                self.unattempted = true;
            }
            resolved.push(recipients);
        }
        for key in self.store.notice_order(&keys)? {
            let Some(slot) =
                (0..keys.len()).find(|slot| keys[*slot] == key && due[*slot].is_some())
            else {
                continue;
            };
            let Some((index, position)) = due[slot].take() else {
                continue;
            };
            let telling = batch[index];
            let recipients = &resolved[index];
            if !dry {
                // The same subject and reason raised twice in a tick is told
                // once: the first telling made the second not due.
                if self.is_told(telling, &recipients[position])? {
                    continue;
                }
                if round.spent + NOTICE_LIMIT > NOTICE_BUDGET {
                    return Ok(Flow::Spent);
                }
                if let Some(reason) = self.between_notices(round, events)? {
                    return Ok(Flow::Stop(reason));
                }
            }
            self.send_to(
                telling,
                &recipients[position],
                recipients,
                now,
                events,
                &mut round.spent,
                false,
            )?;
        }
        Ok(Flow::Done)
    }

    /// Before a notice: whether a stop request was made (taken, and kept with
    /// its kind), the lock was lost, or a Ctrl-C came that was not already
    /// pressed when the telling began (R-12).
    fn between_notices(
        &mut self,
        round: &Round<'_>,
        events: &mut Vec<Event>,
    ) -> Result<Option<StopReason>, FactoryStoreError> {
        if self.take_stop_requests()? {
            // A `stop --now` ends the runs now, not at the next tick (K-9).
            if let Some(reason) = self.end_runs(false, events) {
                return Ok(Some(reason));
            }
            return Ok(Some(StopReason::Request));
        }
        if self.lock.is_some_and(|lock| !lock.still_held()) {
            return Ok(Some(StopReason::LockLost));
        }
        if !round.was_interrupted && (round.interrupted)() {
            return Ok(Some(StopReason::Interrupt));
        }
        Ok(None)
    }

    /// Whether `recipient` was told `telling`'s reason.
    fn is_told(&self, telling: &Telling, recipient: &Recipient) -> Result<bool, FactoryStoreError> {
        Ok(self
            .store
            .told_to(&telling.subject, &recipient.key)?
            .is_some_and(|reason| reason == telling.reason))
    }

    /// Who `telling` is for, resolved now (R-9): the operator, or the
    /// ticket's person (K-7) and the operator, as the audience says; a person
    /// whose identity is the operator's is the operator, once. Without the
    /// survey that gives a person, the operator alone is told of a mark (its
    /// person at the next tick with a survey), and `None` for a notice that
    /// is the person's alone: it waits for the next tick.
    fn recipients(
        &self,
        telling: &Telling,
        context: Option<&Context<'_>>,
        clones: &mut HashMap<String, Option<Repository>>,
    ) -> Option<Vec<Recipient>> {
        let operator = Recipient {
            key: "operator".to_owned(),
            identity: self.options.config.operator.clone(),
        };
        if telling.audience == Audience::Operator {
            return Some(vec![operator]);
        }
        // Without a survey nobody's person is known this tick: the operator is
        // still told of a mark, and the person at the next tick with one.
        let Some(context) = context else {
            return (telling.audience == Audience::PersonAndOperator).then(|| vec![operator]);
        };
        let who = telling
            .ticket
            .parse::<ItemId>()
            .ok()
            .zip(
                context
                    .repos
                    .iter()
                    .find(|repo| repo.name == telling.repository),
            )
            .and_then(|(ticket, repo)| {
                let git = clones
                    .entry(repo.name.clone())
                    .or_insert_with(|| Repository::open(&repo.root).ok())
                    .as_ref()?;
                Some(person(
                    git,
                    repo,
                    &ticket,
                    context.workflows,
                    &operator.identity,
                ))
            })
            .unwrap_or_else(|| operator.identity.clone());
        let person = (who != operator.identity).then(|| Recipient {
            key: format!("person:{who}"),
            identity: who,
        });
        Some(match (telling.audience, person) {
            (Audience::Person, Some(person)) => vec![person],
            (Audience::PersonAndOperator, Some(person)) => vec![person, operator],
            _ => vec![operator],
        })
    }

    /// Tells `recipient` `telling`, or says it would not in a dry run, and
    /// records the attempt and, when it went, the telling; the notice leaves
    /// the outbox in the same transaction as the telling that completes it.
    /// The time its waits take is added to `spent`. With `lenient`, a failing
    /// store is ignored.
    #[allow(clippy::too_many_arguments)]
    fn send_to(
        &mut self,
        telling: &Telling,
        recipient: &Recipient,
        everyone: &[Recipient],
        now: OffsetDateTime,
        events: &mut Vec<Event>,
        spent: &mut Duration,
        lenient: bool,
    ) -> Result<(), FactoryStoreError> {
        let result = if self.options.dry_run {
            NoticeResult::NotSent
        } else {
            let notice = Notice {
                subject: telling.subject.clone(),
                repository: telling.repository.clone(),
                ticket: telling.ticket.clone(),
                slug: telling.slug.clone(),
                title: telling.title.clone(),
                reason: telling.reason.clone(),
                detail: telling.detail.clone(),
                recipient: recipient.identity.clone(),
            };
            let log = self.options.directory.join("logs").join("notices.log");
            let config = self.options.config;
            let send = self.send;
            let sleep = &mut *self.sleep;
            let mut waited = Duration::ZERO;
            let outcome = send(
                config.notify.as_deref(),
                &notice,
                &log,
                NOTICE_LIMIT,
                &mut |step| {
                    waited += step;
                    sleep(step);
                },
            );
            *spent += waited;
            NoticeResult::from(outcome)
        };
        events.push(self.event(
            now,
            EventKind::Notice {
                subject: telling.subject.clone(),
                reason: telling.reason.clone(),
                outcome: result,
            },
        ));
        if self.options.dry_run {
            return Ok(());
        }
        let recorded = self
            .store
            .notice_attempted(&telling.subject, &recipient.key, now, !result.delivered())
            .and_then(|()| {
                if !result.delivered() {
                    return Ok(());
                }
                let mut finished = telling.owed;
                for other in everyone.iter().filter(|other| other.key != recipient.key) {
                    finished &= self.is_told(telling, other)?;
                }
                self.store.notice_told(
                    &telling.subject,
                    &recipient.key,
                    &telling.reason,
                    now,
                    finished,
                )
            });
        match recorded {
            Err(error) if !lenient => Err(error),
            _ => Ok(()),
        }
    }

    /// A ticket's short code and title as the published index has them (K-14),
    /// empty for what the index does not give.
    fn labels(
        &self,
        survey: Option<&Survey>,
        repository: &str,
        ticket: &ItemId,
    ) -> (String, String) {
        let root = survey
            .and_then(|survey| survey.facts.iter().find(|facts| facts.name == repository))
            .map(|facts| facts.root.clone())
            .unwrap_or_else(|| {
                self.options
                    .config
                    .repositories
                    .iter()
                    .find(|entry| entry.name == repository)
                    .map_or_else(
                        || self.options.directory.join("clones").join(repository),
                        |entry| entry.clone_path(self.options.directory),
                    )
            });
        let Ok(resolved) = self.service.resolve_repository(&root) else {
            return (String::new(), String::new());
        };
        self.service
            .show_item(&resolved, ticket)
            .map(|item| {
                (
                    item.slug.unwrap_or_default(),
                    item.title.unwrap_or_default(),
                )
            })
            .unwrap_or_default()
    }

    /// Tells the operator `telling` unless the store has it told with the
    /// same reason: sends it (a dry run only says it would not), and records
    /// it told only when it was sent or logged, so that a failed one is tried
    /// again at the next tick. With `lenient`, a failing store is ignored.
    /// It is the dispatcher's own stop, which is told to the operator alone.
    fn deliver(
        &mut self,
        telling: &Telling,
        now: OffsetDateTime,
        events: &mut Vec<Event>,
        lenient: bool,
    ) -> Result<(), FactoryStoreError> {
        let operator = Recipient {
            key: "operator".to_owned(),
            identity: self.options.config.operator.clone(),
        };
        match self.is_told(telling, &operator) {
            Ok(true) => return Ok(()),
            Ok(false) => {}
            Err(error) if !lenient => return Err(error),
            Err(_) => {}
        }
        let mut spent = Duration::ZERO;
        self.send_to(
            telling,
            &operator,
            std::slice::from_ref(&operator),
            now,
            events,
            &mut spent,
            lenient,
        )
    }

    /// When the next tick is due: the interval after this tick, or earlier
    /// when a repository's own last poll is due sooner (a repository left
    /// unpolled keeps its old poll, which is then not in the future).
    fn next_tick(&self, tick: OffsetDateTime) -> Result<OffsetDateTime, FactoryStoreError> {
        let config = self.options.config;
        let interval =
            time::Duration::try_from(config.poll_interval).unwrap_or(time::Duration::MAX);
        let mut next = tick.saturating_add(interval);
        for (source, polled, _) in self.store.polls()? {
            if config.repositories.iter().any(|entry| entry.url == source) {
                let due = polled.saturating_add(interval);
                if due > tick && due < next {
                    next = due;
                }
            }
        }
        Ok(next)
    }

    /// Between ticks, in steps of one second: the interrupt, the stop
    /// requests and the lock at each. `None` when the next tick is due.
    fn wait(&mut self, interrupted: &dyn Fn() -> bool) -> Option<StopReason> {
        let tick = self.last_tick.unwrap_or_else(|| self.options.clock.now());
        let Ok(next) = self.next_tick(tick) else {
            return Some(StopReason::Store);
        };
        loop {
            (self.sleep)(STEP);
            if interrupted() {
                return Some(StopReason::Interrupt);
            }
            let mut held = std::mem::take(&mut self.held);
            let taken = self.take_stop_requests();
            // A `stop --now` taken now, or while draining, ends the runs now;
            // and a run that has gone on as long as it is let is ended at its
            // step, between ticks (K-8, K-9).
            let ending = self.end_runs(true, &mut held);
            self.held = held;
            match taken {
                Ok(true) => return Some(ending.unwrap_or(StopReason::Request)),
                Ok(false) => {}
                Err(_) => return Some(StopReason::Store),
            }
            if let Some(reason) = ending {
                return Some(reason);
            }
            if self.lock.is_some_and(|lock| !lock.still_held()) {
                return Some(StopReason::LockLost);
            }
            // A run that reports its end ends the wait, once (R-10).
            let mut ended = false;
            for (run, live) in &mut self.live {
                if live.finished().is_some() && self.reported.insert(*run) {
                    ended = true;
                }
            }
            if ended || self.options.clock.now() >= next {
                return None;
            }
        }
    }

    /// Whether a run started on the host is at `running`, in a repository
    /// `factory.toml` lists: a delisted repository's run never leaves its
    /// step, so a drain does not wait for it (R-39).
    fn in_flight(&self) -> bool {
        self.host.is_some()
            && self.store.unended_runs().is_ok_and(|runs| {
                runs.iter().any(|run| {
                    run.step == super::RunStep::Running
                        && self
                            .options
                            .config
                            .repositories
                            .iter()
                            .any(|entry| entry.url == run.source)
                })
            })
    }

    /// Ticks until a stop, writing each event to `sink` (a write error stops
    /// with `Output`); waits in steps of one second between ticks, checking
    /// `interrupted`, the stop requests and the lock at each.
    pub fn run(
        &mut self,
        sink: &mut dyn FnMut(&Event) -> io::Result<()>,
        interrupted: &dyn Fn() -> bool,
    ) -> StopReason {
        let dry = self.options.dry_run;
        let config = self.options.config;
        let mut broken = false;
        let mut write = |event: Event, broken: &mut bool| {
            if !*broken && sink(&event).is_err() {
                *broken = true;
            }
        };
        let mut reason = None;
        if !dry {
            let started = self.options.clock.now();
            // The runnable set goes first, so that a status that finds this
            // dispatcher running finds the set it judged by.
            let began = self
                .store
                .record_runnable(self.harnesses.as_ref())
                .and_then(|()| self.store.dispatcher_started(std::process::id(), started))
                .and_then(|()| self.store.untell("dispatcher"));
            match began {
                Ok(()) => self.running = true,
                Err(_) => reason = Some(StopReason::Store),
            }
        }
        if reason.is_none() {
            write(
                self.event(
                    self.options.clock.now(),
                    EventKind::Started {
                        pid: std::process::id(),
                        directory: self.options.directory.display().to_string(),
                        repositories: config.repositories.iter().map(|r| r.name.clone()).collect(),
                        workers: config
                            .agents
                            .iter()
                            .flat_map(|agent| agent.workers.iter().cloned())
                            .collect(),
                        dry_run: dry,
                    },
                ),
                &mut broken,
            );
            if broken {
                reason = Some(StopReason::Output);
            }
        }
        // A stop request or a first Ctrl-C with runs in flight lets them
        // finish (R-25): no run starts, a later `interrupted()` is the same
        // Ctrl-C, and the dispatcher stops once none is running.
        let mut pending: Option<StopReason> = None;
        while reason.is_none() {
            let tick = self.tick_with(interrupted);
            for event in tick.events {
                write(event, &mut broken);
            }
            reason = tick.stop.or(broken.then_some(StopReason::Output));
            if reason.is_none() && dry {
                reason = Some(StopReason::DryRun);
            }
            // A drain whose last run has ended and been carried forward by
            // this tick stops now, not at the next tick.
            if reason.is_none() && pending.is_some() && !self.in_flight() {
                reason = pending;
            }
            if reason.is_none() {
                reason = if self.draining {
                    self.wait(&|| false)
                } else {
                    self.wait(interrupted)
                };
                for event in std::mem::take(&mut self.held) {
                    write(event, &mut broken);
                }
            }
            match reason {
                Some(
                    taken @ (StopReason::Request
                    | StopReason::Interrupt
                    | StopReason::Once
                    | StopReason::Idle),
                ) => {
                    pending.get_or_insert(taken);
                    if self.in_flight() {
                        self.draining = true;
                        reason = None;
                    }
                }
                None if pending.is_some() && !self.in_flight() => reason = pending,
                _ => {}
            }
        }
        let reason = reason.unwrap_or(StopReason::Request);

        let now = self.options.clock.now();
        if !dry && reason.is_told() {
            let telling = Telling {
                subject: "dispatcher".to_owned(),
                reason: reason.as_str().to_owned(),
                detail: format!("the dispatcher stopped: {}", reason.as_str()),
                ..Telling::default()
            };
            let mut events = Vec::new();
            let _ = self.deliver(&telling, now, &mut events, true);
            for event in events {
                write(event, &mut broken);
            }
        }
        write(self.event(now, EventKind::Stopping { reason }), &mut broken);
        write(
            self.event(
                now,
                EventKind::Stopped {
                    reason,
                    code: reason.code(),
                },
            ),
            &mut broken,
        );
        if !dry {
            let _ = self.store.dispatcher_stopped(now, reason.as_str());
        }
        reason
    }
}
