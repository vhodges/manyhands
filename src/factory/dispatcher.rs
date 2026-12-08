//! The dispatcher's loop (K-10 to K-13, design Part G): polling, recording,
//! surveying, events, notices and stop.
//!
//! Stub: Task 7 phase 1. Every answer is fixed and wrong; the tables of
//! `dispatcher_tests` run red against it.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use time::OffsetDateTime;

use super::RepositoryFacts;
use super::{
    FactoryConfig, FactoryLock, FactoryStore, FactoryStoreError, GateHandle, IdleReason,
    NoticeOutcome, PauseReason, Serving, SkipReason, WorkerChoice,
};
use crate::canonical::ItemId;
use crate::repository::keys::{SessionCredentialProvider, SessionCredentials};
use crate::repository::{CancellationToken, Clock, RepositoryService, RequestId};
use crate::results::ResultCode;

/// Polls a repository once, as an ordinary operation, under `request`.
pub trait Polls {
    fn poll(&mut self, root: &Path, request: &RequestId) -> ResultCode;
}

/// The real polls: `poll once` through the service's `execute`, with the
/// session's credentials and a token that is never cancelled.
pub struct ServicePolls<'a, P> {
    #[allow(dead_code)]
    service: &'a RepositoryService,
    #[allow(dead_code)]
    credentials: &'a mut SessionCredentials<P>,
    #[allow(dead_code)]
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
    fn poll(&mut self, _root: &Path, _request: &RequestId) -> ResultCode {
        ResultCode::InternalError
    }
}

/// What a tick knows without polling.
#[derive(Clone, Debug)]
pub struct Survey {
    /// One per repository of `factory.toml`, in its order.
    pub facts: Vec<RepositoryFacts>,
    pub serving: Serving,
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

/// Gathers the survey without polling (design Part G).
pub fn survey(
    _service: &RepositoryService,
    _store: &FactoryStore,
    _config: &FactoryConfig,
    _directory: &Path,
) -> Result<Survey, DispatcherError> {
    Ok(Survey {
        facts: Vec::new(),
        serving: Serving::default(),
        choices: Vec::new(),
        others: Vec::new(),
    })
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
}

impl StopReason {
    /// The text the events and the store carry.
    pub fn as_str(self) -> &'static str {
        "stub"
    }

    /// The result code the stop answers with; the command's exit status comes
    /// from it.
    pub fn code(self) -> ResultCode {
        ResultCode::InternalError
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
        "stub"
    }

    /// Whether the notice counts as told: it was sent or logged.
    pub fn delivered(self) -> bool {
        true
    }
}

impl From<NoticeOutcome> for NoticeResult {
    fn from(_: NoticeOutcome) -> Self {
        Self::NotSent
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
}

impl Event {
    /// One JSON object on one line: `event`, `at` and the kind's members,
    /// with every hidden character written as a `\u` escape, a surrogate
    /// pair above U+FFFF.
    pub fn to_json(&self) -> String {
        String::new()
    }

    /// `<at> <kind>` then `name=value` pairs, every text value quoted and
    /// escaped.
    pub fn to_line(&self) -> String {
        String::new()
    }
}

/// What a tick did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TickResult {
    pub events: Vec<Event>,
    pub stop: Option<StopReason>,
}

#[allow(dead_code)]
pub struct Dispatcher<'a> {
    service: &'a RepositoryService,
    store: &'a FactoryStore,
    options: DispatcherOptions<'a>,
    lock: Option<&'a FactoryLock>,
    polls: &'a mut dyn Polls,
    sleep: &'a mut dyn FnMut(Duration),
}

impl<'a> Dispatcher<'a> {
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
            sleep,
        })
    }

    /// One tick: the seven steps of design Part G.
    pub fn tick(&mut self) -> TickResult {
        TickResult::default()
    }

    /// Ticks until a stop, writing each event to `sink` (a write error stops
    /// with `Output`); waits in steps of one second between ticks, checking
    /// `interrupted`, the stop requests and the lock at each.
    pub fn run(
        &mut self,
        _sink: &mut dyn FnMut(&Event) -> io::Result<()>,
        _interrupted: &dyn Fn() -> bool,
    ) -> StopReason {
        StopReason::Request
    }
}
