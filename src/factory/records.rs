//! The factory's records in its store: the repositories it serves, the
//! commits and comments it has seen, its runs, its ticket state, the stop
//! requests, the notices it has told and the running dispatcher.
//!
//! Every writer is one transaction. Text times are RFC 3339 in UTC with nine
//! fractional digits, so that they sort as text and keep the clock's full
//! precision; stop requests keep integer nanoseconds since the Unix epoch.
//! Times are parameters: nothing here reads the system clock. A store whose
//! `dispatcher` migration is not recorded reads as empty.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use git2::Oid;
use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};

use time::{OffsetDateTime, UtcOffset, format_description::well_known::Rfc3339};

use super::RepositoryUrl;
use super::approval::FactoryRecords;
use super::guard::GuardPass;
use super::store::{
    DISPATCHER_MIGRATION, FactoryStore, FactoryStoreError, HARNESSES_MIGRATION,
    LOGIN_REFUSALS_MIGRATION, RAILS_MIGRATION, RUNS_MIGRATION, migrated,
};
use super::workflow::Action;
use crate::canonical::ItemId;
use crate::repository::{ProcessProbe, RequestId};

/// The role of the operator among a notice's recipients (R-10); a person's is
/// `person:<identity>`.
const OPERATOR: &str = "operator";

/// A repository the factory serves, as setup recorded it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepositoryRecord {
    pub source: RepositoryUrl,
    pub name: String,
    pub root: String,
    pub registered_at: OffsetDateTime,
    /// When setup finished with the repository, and the place in the order
    /// first seen at which it did (K-8's baseline).
    pub set_up_at: Option<OffsetDateTime>,
    pub baseline: Option<i64>,
    pub ci_confirmed_at: Option<OffsetDateTime>,
    pub ci_confirmed_by: Option<String>,
}

/// One run of an agent on a ticket.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunRecord {
    pub id: i64,
    pub source: RepositoryUrl,
    pub ticket: ItemId,
    pub agent: String,
    pub worker: String,
    pub began_at: OffsetDateTime,
    /// The run's own place in the order first seen; later runs have later
    /// places, and events recorded after it have greater ones.
    pub began_sequence: i64,
    pub ended_at: Option<OffsetDateTime>,
    pub result: Option<String>,
}

/// What the factory holds about a ticket besides its runs. Each reason is the
/// text the caller wrote.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TicketStateRecord {
    pub worker: Option<String>,
    pub worker_since: Option<OffsetDateTime>,
    pub flagged: Option<String>,
    pub parked: Option<String>,
    pub stuck: Option<String>,
}

/// How a stop was asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StopKind {
    Stop,
    StopNow,
}

impl StopKind {
    pub const ALL: [Self; 2] = [Self::Stop, Self::StopNow];

    /// The published text: what the store keeps and `factory stop` answers.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Stop => "stop",
            Self::StopNow => "stop_now",
        }
    }
}

/// The kind of a ticket event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TicketEventKind {
    Comment,
    Change,
}

impl TicketEventKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Comment => "comment",
            Self::Change => "change",
        }
    }
}

/// The one dispatcher row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DispatcherStateRecord {
    pub pid: u32,
    pub started_at: OffsetDateTime,
    pub heartbeat_at: OffsetDateTime,
    pub stopped_at: Option<OffsetDateTime>,
    pub stop_reason: Option<String>,
}

/// The kind of a run (K-6): a worker's run on the host, the letting go of a
/// ticket a free worker holds (K-9), which reaches no host, or the clearing of
/// what a ticket's runs left (Cycle 06c, K-10), which has no worker either.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunKind {
    Run,
    Release,
    Clear,
}

impl RunKind {
    pub const ALL: [Self; 3] = [Self::Run, Self::Release, Self::Clear];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Run => "run",
            Self::Release => "release",
            Self::Clear => "clear",
        }
    }

    fn parse(text: &str) -> Result<Self, FactoryStoreError> {
        Self::ALL
            .into_iter()
            .find(|kind| kind.as_str() == text)
            .ok_or_else(|| FactoryStoreError::Corrupt(format!("the run kind {text:?}")))
    }
}

/// How far a run has come, from the closed list of K-6.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunStep {
    Holding,
    Started,
    Running,
    Returned,
    Passed,
    Refused,
    Integrated,
    Parked,
    Published,
    /// The action of the ticket's status is being carried out (Cycle 06c).
    Acting,
    /// A clear run is clearing what its request listed (Cycle 06c).
    Clearing,
    LettingGo,
    Ended,
}

impl RunStep {
    /// Every step; `Ended` is last.
    pub const ALL: [Self; 13] = [
        Self::Holding,
        Self::Started,
        Self::Running,
        Self::Returned,
        Self::Passed,
        Self::Refused,
        Self::Integrated,
        Self::Parked,
        Self::Published,
        Self::Acting,
        Self::Clearing,
        Self::LettingGo,
        Self::Ended,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Holding => "holding",
            Self::Started => "started",
            Self::Running => "running",
            Self::Returned => "returned",
            Self::Passed => "passed",
            Self::Refused => "refused",
            Self::Integrated => "integrated",
            Self::Parked => "parked",
            Self::Published => "published",
            Self::Acting => "acting",
            Self::Clearing => "clearing",
            Self::LettingGo => "letting_go",
            Self::Ended => "ended",
        }
    }

    fn parse(text: &str) -> Result<Self, FactoryStoreError> {
        Self::ALL
            .into_iter()
            .find(|step| step.as_str() == text)
            .ok_or_else(|| FactoryStoreError::Corrupt(format!("the run step {text:?}")))
    }
}

/// How a run ended. `Exited` carries the harness's exit status and `Failed`
/// the host's reason, a code from a closed list. `TimedOut` and `Stopped` are
/// the dispatcher's own ending of the run (Cycle 06c, K-8), and `RateLimited`
/// the host's report that the harness's rate limit ended it, as `LoginRefused`
/// is its report that the provider refused the harness's login.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunEnded {
    Exited(i32),
    Failed(String),
    Interrupted,
    NotStarted,
    TimedOut,
    Stopped,
    RateLimited,
    LoginRefused,
}

impl RunEnded {
    /// The text the store keeps: `exited:<status>`, `failed:<reason>`,
    /// `interrupted`, `not_started`, `timed_out`, `stopped` or `rate_limited`.
    pub fn to_text(&self) -> String {
        match self {
            Self::Exited(status) => format!("exited:{status}"),
            Self::Failed(reason) => format!("failed:{reason}"),
            Self::Interrupted => "interrupted".to_owned(),
            Self::NotStarted => "not_started".to_owned(),
            Self::TimedOut => "timed_out".to_owned(),
            Self::Stopped => "stopped".to_owned(),
            Self::RateLimited => "rate_limited".to_owned(),
            Self::LoginRefused => "login_refused".to_owned(),
        }
    }

    /// Whether a run that ended so reached the host, its harness having run
    /// (K-8, ruling 5-1, R-35): `exited`, `interrupted`, `timed_out`,
    /// `stopped`, `rate_limited` and `failed:pack_failed` (the harness ran and
    /// the host failed to pack its results out). A start that failed,
    /// `not_started`, `failed:prepare_failed`, `failed:not_this_run` and
    /// `failed:harness_failed` did not, and nor does any other failure code:
    /// since Cycle 07 the host ends a run `failed:harness_failed` when its own
    /// setup of the harness's sandbox failed, before the harness ran (the
    /// owner's ruling of 2026-12-11, merging Cycles 06c and 07). Such a run is
    /// a host failure, which backs the worker off after two in a row, and is
    /// counted neither toward `max_runs` nor as a run without a commit.
    pub fn reached_host(&self) -> bool {
        match self {
            Self::Exited(_)
            | Self::Interrupted
            | Self::TimedOut
            | Self::Stopped
            | Self::RateLimited
            | Self::LoginRefused => true,
            Self::Failed(reason) => reason == "pack_failed",
            Self::NotStarted => false,
        }
    }

    /// Whether a run that ended so, having `reached` the host or not, is one
    /// whose host failed to start it (K-8): it did not reach the host and
    /// ended `failed:<reason>` with a reason that is not `not_this_run` (the
    /// clone was never prepared for it) or `cleared` (a clear ended it). The
    /// one definition for the run that ends and for the runs before it.
    pub fn start_failure(&self, reached: bool) -> bool {
        !reached
            && matches!(self, Self::Failed(reason) if reason != "not_this_run" && reason != "cleared")
    }

    fn parse(text: &str) -> Result<Self, FactoryStoreError> {
        let corrupt = || FactoryStoreError::Corrupt(format!("the run end {text:?}"));
        match text {
            "interrupted" => Ok(Self::Interrupted),
            "not_started" => Ok(Self::NotStarted),
            "timed_out" => Ok(Self::TimedOut),
            "stopped" => Ok(Self::Stopped),
            "rate_limited" => Ok(Self::RateLimited),
            "login_refused" => Ok(Self::LoginRefused),
            _ => {
                if let Some(status) = text.strip_prefix("exited:") {
                    status.parse().map(Self::Exited).map_err(|_| corrupt())
                } else if let Some(reason) = text.strip_prefix("failed:") {
                    Ok(Self::Failed(reason.to_owned()))
                } else {
                    Err(corrupt())
                }
            }
        }
    }
}

/// Why the dispatcher is ending a run, recorded before the host is asked to
/// end it (Cycle 06c, K-8): the run's `ended` is then this unless the host
/// reports `RateLimited`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    TimedOut,
    Stopped,
}

impl Ending {
    pub const ALL: [Self; 2] = [Self::TimedOut, Self::Stopped];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::TimedOut => "timed_out",
            Self::Stopped => "stopped",
        }
    }

    fn parse(text: &str) -> Result<Self, FactoryStoreError> {
        Self::ALL
            .into_iter()
            .find(|ending| ending.as_str() == text)
            .ok_or_else(|| FactoryStoreError::Corrupt(format!("the run ending {text:?}")))
    }
}

/// What a run came to, from the closed list of K-6; `runs.result` mirrors it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunOutcome {
    Published,
    NoChange,
    Refused,
    Parked,
    Released,
    /// A clear run that finished (Cycle 06c, K-10).
    Cleared,
}

impl RunOutcome {
    /// Every outcome; the first five are Cycle 06b's, in its order.
    pub const ALL: [Self; 6] = [
        Self::Published,
        Self::NoChange,
        Self::Refused,
        Self::Parked,
        Self::Released,
        Self::Cleared,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Published => "published",
            Self::NoChange => "no_change",
            Self::Refused => "refused",
            Self::Parked => "parked",
            Self::Released => "released",
            Self::Cleared => "cleared",
        }
    }

    fn parse(text: &str) -> Result<Self, FactoryStoreError> {
        Self::ALL
            .into_iter()
            .find(|outcome| outcome.as_str() == text)
            .ok_or_else(|| FactoryStoreError::Corrupt(format!("the run outcome {text:?}")))
    }
}

/// The kind of a write a run owes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OwedKind {
    Sync,
    WorkerRecord,
    BringIn,
    /// The close of a ticket (Cycle 06c, K-13).
    Close,
}

impl OwedKind {
    pub const ALL: [Self; 4] = [Self::Sync, Self::WorkerRecord, Self::BringIn, Self::Close];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Sync => "sync",
            Self::WorkerRecord => "worker_record",
            Self::BringIn => "bring_in",
            Self::Close => "close",
        }
    }

    fn parse(text: &str) -> Result<Self, FactoryStoreError> {
        Self::ALL
            .into_iter()
            .find(|kind| kind.as_str() == text)
            .ok_or_else(|| FactoryStoreError::Corrupt(format!("the owed kind {text:?}")))
    }
}

/// A write a run owes: written before it is sent, marked paid (and kept)
/// after an answer that finishes it. `id` is the request or operation ID it
/// is sent with, and `arguments` what it is sent with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwedWrite {
    pub seq: i64,
    pub kind: OwedKind,
    pub id: String,
    pub arguments: serde_json::Value,
    pub paid_at: Option<OffsetDateTime>,
}

/// How an action after a run came out (Cycle 06c, K-13), a code from a closed
/// list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionResult {
    Notified,
    Closed,
    ClosedElsewhere,
    HandedBack,
    CloseStopped,
}

impl ActionResult {
    pub const ALL: [Self; 5] = [
        Self::Notified,
        Self::Closed,
        Self::ClosedElsewhere,
        Self::HandedBack,
        Self::CloseStopped,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Notified => "notified",
            Self::Closed => "closed",
            Self::ClosedElsewhere => "closed_elsewhere",
            Self::HandedBack => "handed_back",
            Self::CloseStopped => "close_stopped",
        }
    }

    fn parse(text: &str) -> Result<Self, FactoryStoreError> {
        Self::ALL
            .into_iter()
            .find(|result| result.as_str() == text)
            .ok_or_else(|| FactoryStoreError::Corrupt(format!("the action result {text:?}")))
    }
}

/// One part of what `factory clear` can clear (K-10), the order the clear run
/// takes them in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClearPart {
    Flag,
    Park,
    Stuck,
    Run,
}

impl ClearPart {
    pub const ALL: [Self; 4] = [Self::Flag, Self::Park, Self::Stuck, Self::Run];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Flag => "flag",
            Self::Park => "park",
            Self::Stuck => "stuck",
            Self::Run => "run",
        }
    }

    fn parse(text: &str) -> Result<Self, FactoryStoreError> {
        Self::ALL
            .into_iter()
            .find(|part| part.as_str() == text)
            .ok_or_else(|| FactoryStoreError::Corrupt(format!("the clear part {text:?}")))
    }
}

/// What a run is doing at `acting` or `clearing`, kept as JSON in
/// `run_progress.action` (Cycle 06c, Part C).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunAction {
    /// The action of the ticket's status: its `result` once it has one, the
    /// `reason` code of a handback or a stop, and what became of the cleanup.
    Act {
        action: Action,
        result: Option<ActionResult>,
        reason: Option<String>,
        cleanup: Option<String>,
    },
    /// A clear run: the request it serves, each part it has finished (R-23),
    /// and the request's result once it has one.
    Clear {
        request: i64,
        done: Vec<ClearPart>,
        result: Option<String>,
    },
}

impl RunAction {
    /// The JSON the store keeps.
    fn to_text(&self) -> String {
        match self {
            Self::Act {
                action,
                result,
                reason,
                cleanup,
            } => serde_json::json!({
                "action": action.as_str(),
                "result": result.map(ActionResult::as_str),
                "reason": reason,
                "cleanup": cleanup,
            }),
            Self::Clear {
                request,
                done,
                result,
            } => serde_json::json!({
                "action": "clear",
                "request": request,
                "done": done.iter().map(|part| part.as_str()).collect::<Vec<_>>(),
                "result": result,
            }),
        }
        .to_string()
    }

    fn parse(text: &str) -> Result<Self, FactoryStoreError> {
        let value: serde_json::Value =
            serde_json::from_str(text).map_err(|_| corrupt_json("run action"))?;
        let field = |name: &str| value.get(name).ok_or_else(|| corrupt_json("run action"));
        let optional_text = |name: &str| -> Result<Option<String>, FactoryStoreError> {
            let field = field(name)?;
            if field.is_null() {
                return Ok(None);
            }
            Ok(Some(
                field
                    .as_str()
                    .ok_or_else(|| corrupt_json("run action"))?
                    .to_owned(),
            ))
        };
        let kind = field("action")?
            .as_str()
            .ok_or_else(|| corrupt_json("run action"))?;
        if kind == "clear" {
            let done = field("done")?
                .as_array()
                .ok_or_else(|| corrupt_json("run action"))?
                .iter()
                .map(|part| {
                    ClearPart::parse(part.as_str().ok_or_else(|| corrupt_json("run action"))?)
                })
                .collect::<Result<_, _>>()?;
            return Ok(Self::Clear {
                request: field("request")?
                    .as_i64()
                    .ok_or_else(|| corrupt_json("run action"))?,
                done,
                result: optional_text("result")?,
            });
        }
        let action = Action::ALL
            .into_iter()
            .find(|action| action.as_str() == kind)
            .ok_or_else(|| FactoryStoreError::Corrupt(format!("the run action {kind:?}")))?;
        Ok(Self::Act {
            action,
            result: optional_text("result")?
                .as_deref()
                .map(ActionResult::parse)
                .transpose()?,
            reason: optional_text("reason")?,
            cleanup: optional_text("cleanup")?,
        })
    }
}

/// A run's progress (K-6), with the writes it owes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunProgress {
    pub run: i64,
    pub source: RepositoryUrl,
    pub ticket: ItemId,
    pub agent: String,
    pub worker: String,
    pub began_at: OffsetDateTime,
    pub kind: RunKind,
    pub step: RunStep,
    pub ended: Option<RunEnded>,
    pub outcome: Option<RunOutcome>,
    pub window_began: Option<OffsetDateTime>,
    pub window_ended: Option<OffsetDateTime>,
    /// Whether a `pack_out` is owed.
    pub pack_owed: bool,
    /// The refs the run was given, by full name.
    pub given: Option<BTreeMap<String, Oid>>,
    pub pass: Option<GuardPass>,
    pub updated_at: OffsetDateTime,
    /// Every write the run owes, paid or not, by sequence.
    pub owed: Vec<OwedWrite>,
    /// What the run is doing at `acting` or `clearing`, once it has begun.
    pub action: Option<RunAction>,
    /// Why the dispatcher is ending the run, once it is.
    pub ending: Option<Ending>,
    /// Whether the run reached the host (K-8): written with the run's end.
    /// A store not yet migrated to `rails` reads every run as not having.
    pub reached_host: bool,
}

/// The subject of a flag: what the rule that flagged the ticket judged.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FlagSubject {
    Commit(Oid),
    Object(Oid),
    Path(String),
    Ref(String),
}

/// The state of a flagged ticket: the run, the rule (its number, or
/// `exchange`), the reason code and the subject.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TicketFlag {
    pub run: i64,
    pub rule: String,
    pub reason: String,
    pub subject: Option<FlagSubject>,
}

/// The state of a parked ticket: the run, the reason code and the path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TicketPark {
    pub run: i64,
    pub reason: String,
    pub path: Option<String>,
}

/// The state of a stuck ticket (Cycle 06c, K-8): the run that made it so and
/// the reason code, `max_runs` or `no_commits`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TicketStuck {
    pub run: i64,
    pub reason: String,
}

/// One change to a ticket's state; the other fields stay as they were.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TicketChange {
    /// A worker holds the ticket since `since`.
    Hold {
        worker: String,
        since: OffsetDateTime,
    },
    /// No worker holds it.
    Release,
    Flag(TicketFlag),
    Park(TicketPark),
    /// The ticket is stuck.
    Stuck(TicketStuck),
    /// The flag is removed.
    Unflag,
    /// The park is removed.
    Unpark,
    /// The stuck mark is removed, and the ticket's runs are counted from the
    /// run after `counted_after` (K-8, K-10).
    Unstick {
        counted_after: i64,
    },
}

/// Who a notice is for (Cycle 06c, K-7): the operator, the ticket's person, or
/// both.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Audience {
    Operator,
    Person,
    PersonAndOperator,
}

impl Audience {
    pub const ALL: [Self; 3] = [Self::Operator, Self::Person, Self::PersonAndOperator];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Operator => "operator",
            Self::Person => "person",
            Self::PersonAndOperator => "person_and_operator",
        }
    }

    fn parse(text: &str) -> Result<Self, FactoryStoreError> {
        Self::ALL
            .into_iter()
            .find(|audience| audience.as_str() == text)
            .ok_or_else(|| FactoryStoreError::Corrupt(format!("the notice audience {text:?}")))
    }
}

/// A notice owed, written in the transaction of the step that causes it and
/// kept until every recipient has been told (Cycle 06c, Part C). `reason` is a
/// code from a closed list and `detail` the sentence it carries, if any.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwedNotice {
    pub subject: String,
    pub source: RepositoryUrl,
    pub ticket: ItemId,
    pub audience: Audience,
    pub reason: String,
    pub detail: Option<String>,
    pub created_at: OffsetDateTime,
}

/// A worker's backoff (K-8): written once by the step that causes it, from
/// `since` until `until`, and never computed again (R-20). `reason` is
/// `rate_limited` or `host_failed`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Backoff {
    pub worker: String,
    pub reason: String,
    pub since: OffsetDateTime,
    pub until: OffsetDateTime,
}

/// A harness whose login its provider refused: its agents are paused from the
/// run `run` of `worker`, at `since`, until `factory login` or `factory resume`
/// lifts it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RefusedLogin {
    pub harness: String,
    pub worker: String,
    pub run: i64,
    pub since: OffsetDateTime,
}

/// What a ticket's counted runs come to (K-8, decision 5).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TicketCounts {
    /// The counted runs: runs of kind `run` that reached the host and ended,
    /// after the run `counted_after`, whose end is not `rate_limited`.
    pub runs: u32,
    /// How many of the latest counted runs, in a row, made no commit.
    pub no_commit_in_a_row: u32,
    /// The run after which runs are counted: the one the last clearing of a
    /// stuck mark named, 0 when none was cleared.
    pub counted_after: i64,
    /// The outcome of the latest counted run, or its end when it has no
    /// outcome; none when no run was counted.
    pub last_result: Option<String>,
}

/// One repository's part of a clear request: what could be cleared, and the run
/// each part belongs to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedRepository {
    pub repository: RepositoryUrl,
    pub clears: Vec<(ClearPart, i64)>,
}

/// What `factory clear` listed for a ticket (K-10): each repository that holds
/// it, with each part and its run.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClearListing {
    pub repositories: Vec<ListedRepository>,
}

impl ClearListing {
    /// The JSON the store keeps.
    fn to_text(&self) -> String {
        serde_json::json!({
            "repositories": self.repositories.iter().map(|listed| serde_json::json!({
                "repository": listed.repository.as_str(),
                "clears": listed.clears.iter().map(|(part, run)| {
                    serde_json::json!({ "part": part.as_str(), "run": run })
                }).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
        })
        .to_string()
    }

    fn parse(text: &str) -> Result<Self, FactoryStoreError> {
        let value: serde_json::Value =
            serde_json::from_str(text).map_err(|_| corrupt_json("clear listing"))?;
        let items = |value: &serde_json::Value, name: &str| -> Result<Vec<serde_json::Value>, _> {
            value
                .get(name)
                .and_then(serde_json::Value::as_array)
                .cloned()
                .ok_or_else(|| corrupt_json("clear listing"))
        };
        let mut repositories = Vec::new();
        for listed in items(&value, "repositories")? {
            let repository = listed
                .get("repository")
                .and_then(serde_json::Value::as_str)
                .ok_or_else(|| corrupt_json("clear listing"))?;
            let mut clears = Vec::new();
            for clear in items(&listed, "clears")? {
                let part = clear
                    .get("part")
                    .and_then(serde_json::Value::as_str)
                    .ok_or_else(|| corrupt_json("clear listing"))?;
                let run = clear
                    .get("run")
                    .and_then(serde_json::Value::as_i64)
                    .ok_or_else(|| corrupt_json("clear listing"))?;
                clears.push((ClearPart::parse(part)?, run));
            }
            repositories.push(ListedRepository {
                repository: read_source(repository)?,
                clears,
            });
        }
        Ok(Self { repositories })
    }
}

/// A request to clear a ticket, made by `factory clear` (K-10).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClearRequest {
    pub id: i64,
    pub ticket: ItemId,
    pub listed: ClearListing,
    pub requested_at: OffsetDateTime,
    /// When a dispatcher took it; the store has no clock to give it, so this
    /// is the time the request was made (as a stop request's is).
    pub taken_at: Option<OffsetDateTime>,
    /// The request's result code once it is finished.
    pub result: Option<String>,
}

/// What a pass has the store record, in the step's transaction.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PassRecords {
    /// The commits to record as published.
    pub commits: Vec<Oid>,
    /// The status the run began at, for the commits.
    pub began: Option<String>,
    /// The comments to record as published, by the ticket they are on: the
    /// run's ticket and each new ticket (R-13).
    pub comments: Vec<(ItemId, Vec<ItemId>)>,
}

impl PassRecords {
    /// The records of `pass`: its new commits with the status it began at.
    pub fn of(pass: &GuardPass, comments: Vec<(ItemId, Vec<ItemId>)>) -> Self {
        Self {
            commits: pass.new_commits.clone(),
            began: Some(pass.began.clone()),
            comments,
        }
    }
}

/// What a step changes with it, all in one transaction. A field left none
/// leaves what is stored as it was.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StepChange {
    pub ended: Option<RunEnded>,
    pub outcome: Option<RunOutcome>,
    pub window_began: Option<OffsetDateTime>,
    pub window_ended: Option<OffsetDateTime>,
    pub pack_owed: Option<bool>,
    pub given: Option<BTreeMap<String, Oid>>,
    pub pass: Option<GuardPass>,
    /// Changes to the ticket's state, in order.
    pub ticket: Vec<TicketChange>,
    pub records: Option<PassRecords>,
    /// What the run is doing at `acting` or `clearing` (Cycle 06c).
    pub action: Option<RunAction>,
    /// Why the dispatcher is ending the run.
    pub ending: Option<Ending>,
    /// Whether the run reached the host, written with the run's end.
    pub reached_host: Option<bool>,
    /// The notices the step owes, written in its transaction.
    pub notices: Vec<OwedNotice>,
    /// The worker's backoff, written once by the step that causes it.
    pub backoff: Option<Backoff>,
    /// The harness whose login the run's end found refused: kept, once, until
    /// it is lifted.
    pub login_refusal: Option<RefusedLogin>,
    /// The number of an owed write of the run that this step pays, in its
    /// transaction (Cycle 06c, ruling 7-6): the close's answer, its result
    /// and the step after it are one change.
    pub paid: Option<i64>,
}

fn corrupt_json(what: &str) -> FactoryStoreError {
    FactoryStoreError::Corrupt(format!("the {what} JSON"))
}

fn oid_text_map(refs: &BTreeMap<String, Oid>) -> serde_json::Value {
    serde_json::Value::Object(
        refs.iter()
            .map(|(name, oid)| (name.clone(), serde_json::Value::String(oid.to_string())))
            .collect(),
    )
}

fn read_oid_map(value: &serde_json::Value) -> Result<BTreeMap<String, Oid>, FactoryStoreError> {
    let object = value.as_object().ok_or_else(|| corrupt_json("refs"))?;
    object
        .iter()
        .map(|(name, oid)| {
            let text = oid.as_str().ok_or_else(|| corrupt_json("refs"))?;
            Ok((name.clone(), read_oid(text)?))
        })
        .collect()
}

/// The refs a run was given, as the store writes them.
fn given_text(given: &BTreeMap<String, Oid>) -> String {
    oid_text_map(given).to_string()
}

fn read_given(text: &str) -> Result<BTreeMap<String, Oid>, FactoryStoreError> {
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|_| corrupt_json("given refs"))?;
    read_oid_map(&value)
}

/// A pass as the store writes it: written by hand, since `GuardPass` and
/// `Oid` have no serde.
fn pass_text(pass: &GuardPass) -> String {
    serde_json::json!({
        "refs": oid_text_map(&pass.refs),
        "new_commits": pass.new_commits.iter().map(ToString::to_string).collect::<Vec<_>>(),
        "new_tickets": pass.new_tickets.iter().map(ToString::to_string).collect::<Vec<_>>(),
        "began": pass.began,
        "status": pass.status,
    })
    .to_string()
}

fn read_pass(text: &str) -> Result<GuardPass, FactoryStoreError> {
    let value: serde_json::Value = serde_json::from_str(text).map_err(|_| corrupt_json("pass"))?;
    let field = |name: &str| value.get(name).ok_or_else(|| corrupt_json("pass"));
    let strings = |name: &str| -> Result<Vec<&str>, FactoryStoreError> {
        field(name)?
            .as_array()
            .ok_or_else(|| corrupt_json("pass"))?
            .iter()
            .map(|item| item.as_str().ok_or_else(|| corrupt_json("pass")))
            .collect()
    };
    let text_of = |name: &str| -> Result<String, FactoryStoreError> {
        Ok(field(name)?
            .as_str()
            .ok_or_else(|| corrupt_json("pass"))?
            .to_owned())
    };
    Ok(GuardPass {
        refs: read_oid_map(field("refs")?)?,
        new_commits: strings("new_commits")?
            .into_iter()
            .map(read_oid)
            .collect::<Result<_, _>>()?,
        new_tickets: strings("new_tickets")?
            .into_iter()
            .map(read_ticket)
            .collect::<Result<_, _>>()?,
        began: text_of("began")?,
        status: text_of("status")?,
    })
}

impl TicketFlag {
    /// The flag as `ticket_state.flagged` keeps it.
    fn to_text(&self) -> String {
        let subject = match &self.subject {
            None => serde_json::Value::Null,
            Some(FlagSubject::Commit(oid)) => serde_json::json!({ "commit": oid.to_string() }),
            Some(FlagSubject::Object(oid)) => serde_json::json!({ "object": oid.to_string() }),
            Some(FlagSubject::Path(path)) => serde_json::json!({ "path": path }),
            Some(FlagSubject::Ref(name)) => serde_json::json!({ "ref": name }),
        };
        serde_json::json!({
            "run": self.run,
            "rule": self.rule,
            "reason": self.reason,
            "subject": subject,
        })
        .to_string()
    }
}

impl TicketPark {
    /// The park as `ticket_state.parked` keeps it.
    fn to_text(&self) -> String {
        serde_json::json!({ "run": self.run, "reason": self.reason, "path": self.path }).to_string()
    }
}

impl TicketStuck {
    /// The mark as `ticket_state.stuck` keeps it.
    fn to_text(&self) -> String {
        serde_json::json!({ "run": self.run, "reason": self.reason }).to_string()
    }
}

/// The next place in the order first seen, in the caller's transaction: the
/// counter only grows, and a rolled-back transaction gives its number again.
pub fn next_sequence(transaction: &Transaction) -> Result<i64, FactoryStoreError> {
    let changed = transaction.execute(
        "UPDATE factory_sequence SET value = value + 1 WHERE id = 1",
        [],
    )?;
    if changed != 1 {
        return Err(FactoryStoreError::Corrupt("no sequence counter".to_owned()));
    }
    Ok(transaction.query_row(
        "SELECT value FROM factory_sequence WHERE id = 1",
        [],
        |row| row.get(0),
    )?)
}

/// Whether a dispatcher is running by this store's record: it has started,
/// has not recorded a stop, and `probe` finds its process. A store that
/// cannot be read says no, since the machine's lock is what keeps two
/// dispatchers apart (R-22). A reused process ID reads as running until the
/// next start fails or the process ends.
pub fn running(store: &FactoryStore, probe: &dyn ProcessProbe) -> bool {
    match store.dispatcher_state() {
        Ok(Some(state)) => state.stopped_at.is_none() && probe.exists(state.pid),
        Ok(None) | Err(_) => false,
    }
}

/// `at` as the store keeps it: UTC with nine fractional digits.
pub(super) fn stamp(at: OffsetDateTime) -> Result<String, FactoryStoreError> {
    let Some(at) = at.checked_to_offset(UtcOffset::UTC) else {
        return Err(FactoryStoreError::Corrupt(format!(
            "the time {at}, past UTC's range"
        )));
    };
    if !(0..=9999).contains(&at.year()) {
        return Err(FactoryStoreError::Corrupt(format!(
            "the time {at}, outside the years 0 to 9999"
        )));
    }
    Ok(format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:09}Z",
        at.year(),
        u8::from(at.month()),
        at.day(),
        at.hour(),
        at.minute(),
        at.second(),
        at.nanosecond()
    ))
}

fn unstamp(text: &str) -> Result<OffsetDateTime, FactoryStoreError> {
    OffsetDateTime::parse(text, &Rfc3339)
        .ok()
        .and_then(|at| at.checked_to_offset(UtcOffset::UTC))
        .ok_or_else(|| FactoryStoreError::Corrupt(format!("the time {text:?}")))
}

fn unstamp_option(text: Option<String>) -> Result<Option<OffsetDateTime>, FactoryStoreError> {
    text.as_deref().map(unstamp).transpose()
}

fn column_nanos(nanos: i128) -> Result<i64, FactoryStoreError> {
    i64::try_from(nanos).map_err(|_| {
        FactoryStoreError::Corrupt(format!("the time {nanos} ns, past what the store holds"))
    })
}

fn read_source(text: &str) -> Result<RepositoryUrl, FactoryStoreError> {
    RepositoryUrl::from_normalised(text)
        .ok_or_else(|| FactoryStoreError::Corrupt(format!("the source {text:?}")))
}

fn read_ticket(text: &str) -> Result<ItemId, FactoryStoreError> {
    text.parse()
        .map_err(|_| FactoryStoreError::Corrupt(format!("the ticket {text:?}")))
}

/// A commit's ID as the store writes it: exactly 40 hexadecimal digits.
fn read_oid(text: &str) -> Result<Oid, FactoryStoreError> {
    if text.len() == 40
        && text.bytes().all(|byte| byte.is_ascii_hexdigit())
        && let Ok(oid) = Oid::from_str(text)
    {
        return Ok(oid);
    }
    Err(FactoryStoreError::Corrupt(format!(
        "the commit ID {text:?}"
    )))
}

impl FactoryStore {
    /// Whether the `runs` migration is recorded: without it the readers of
    /// its tables answer empty.
    fn has_runs(&self) -> Result<bool, FactoryStoreError> {
        migrated(&self.connection, RUNS_MIGRATION)
    }

    /// Whether the `rails` migration is recorded: without it the readers of
    /// its records answer as a store that holds none (R-36).
    fn has_rails(&self) -> Result<bool, FactoryStoreError> {
        migrated(&self.connection, RAILS_MIGRATION)
    }

    /// Starts a run of `agent` for `worker` on `ticket` (K-6): writes the run,
    /// holds the ticket for the worker (a `release` run holds nothing new: the
    /// worker holds it already) and gives the run its first step, `holding`
    /// for a `run` and `letting_go` for a `release`; one transaction. A worker
    /// that holds the ticket already keeps the time it took it. A `clear` run
    /// begins at `clearing` and holds nothing (K-10, R-24).
    pub fn start_run(
        &self,
        source: &RepositoryUrl,
        ticket: &ItemId,
        agent: &str,
        worker: &str,
        kind: RunKind,
        at: OffsetDateTime,
    ) -> Result<i64, FactoryStoreError> {
        let step = match kind {
            RunKind::Run => RunStep::Holding,
            RunKind::Release => RunStep::LettingGo,
            RunKind::Clear => RunStep::Clearing,
        };
        let stamped = stamp(at)?;
        let transaction = self.write_transaction()?;
        let run = begin_run_in(&transaction, source, ticket, agent, worker, at)?;
        transaction.execute(
            "INSERT INTO run_progress (run, kind, step, updated_at) VALUES (?1, ?2, ?3, ?4)",
            params![run, kind.as_str(), step.as_str(), stamped],
        )?;
        if kind == RunKind::Run {
            let held = ticket_state_in(&transaction, source, ticket)?
                .is_some_and(|state| state.worker.as_deref() == Some(worker));
            if !held {
                change_ticket_state_in(
                    &transaction,
                    source,
                    ticket,
                    &TicketChange::Hold {
                        worker: worker.to_owned(),
                        since: at,
                    },
                )?;
            }
        }
        transaction.commit()?;
        Ok(run)
    }

    /// Moves `run` to `step` at `at` and writes `change` with it, in one
    /// transaction: what it ends, its outcome (which `runs.result` mirrors),
    /// its window, the refs it was given, its pass, the ticket's state and the
    /// records of the pass; when any part fails, none is written. The run
    /// must have been started.
    pub fn advance(
        &self,
        run: i64,
        step: RunStep,
        at: OffsetDateTime,
        change: &StepChange,
    ) -> Result<(), FactoryStoreError> {
        let stamped = stamp(at)?;
        let transaction = self.write_transaction()?;
        let (source, ticket) = run_subject(&transaction, run)?;
        transaction.execute(
            "UPDATE run_progress SET step = ?2, updated_at = ?3 WHERE run = ?1",
            params![run, step.as_str(), stamped],
        )?;
        if let Some(ended) = &change.ended {
            transaction.execute(
                "UPDATE run_progress SET ended = ?2 WHERE run = ?1",
                params![run, ended.to_text()],
            )?;
            transaction.execute(
                "UPDATE runs SET ended_at = ?2 WHERE id = ?1",
                params![run, stamped],
            )?;
        }
        if let Some(outcome) = change.outcome {
            transaction.execute(
                "UPDATE run_progress SET outcome = ?2 WHERE run = ?1",
                params![run, outcome.as_str()],
            )?;
            transaction.execute(
                "UPDATE runs SET result = ?2 WHERE id = ?1",
                params![run, outcome.as_str()],
            )?;
        }
        if let Some(began) = change.window_began {
            transaction.execute(
                "UPDATE run_progress SET window_began = ?2 WHERE run = ?1",
                params![run, stamp(began)?],
            )?;
        }
        if let Some(ended) = change.window_ended {
            transaction.execute(
                "UPDATE run_progress SET window_ended = ?2 WHERE run = ?1",
                params![run, stamp(ended)?],
            )?;
        }
        if let Some(owed) = change.pack_owed {
            transaction.execute(
                "UPDATE run_progress SET pack_owed = ?2 WHERE run = ?1",
                params![run, owed],
            )?;
        }
        if let Some(action) = &change.action {
            transaction.execute(
                "UPDATE run_progress SET action = ?2 WHERE run = ?1",
                params![run, action.to_text()],
            )?;
        }
        if let Some(ending) = change.ending {
            transaction.execute(
                "UPDATE run_progress SET ending = ?2 WHERE run = ?1",
                params![run, ending.as_str()],
            )?;
        }
        if let Some(reached) = change.reached_host {
            transaction.execute(
                "UPDATE run_progress SET reached_host = ?2 WHERE run = ?1",
                params![run, reached],
            )?;
        }
        if let Some(given) = &change.given {
            transaction.execute(
                "UPDATE run_progress SET given = ?2 WHERE run = ?1",
                params![run, given_text(given)],
            )?;
        }
        if let Some(pass) = &change.pass {
            transaction.execute(
                "UPDATE run_progress SET pass = ?2 WHERE run = ?1",
                params![run, pass_text(pass)],
            )?;
        }
        if let Some(seq) = change.paid {
            let changed = transaction.execute(
                "UPDATE run_owed SET paid_at = COALESCE(paid_at, ?3) WHERE run = ?1 AND seq = ?2",
                params![run, seq, stamped],
            )?;
            if changed != 1 {
                return Err(FactoryStoreError::Corrupt(format!(
                    "no owed write {seq} of run {run}"
                )));
            }
        }
        for state in &change.ticket {
            change_ticket_state_in(&transaction, &source, &ticket, state)?;
        }
        if let Some(records) = &change.records {
            record_published_in(
                &transaction,
                &source,
                Some(run),
                &records.commits,
                records.began.as_deref(),
            )?;
            for (on, comments) in &records.comments {
                record_published_comments_in(&transaction, &source, on, Some(run), comments)?;
            }
        }
        for notice in &change.notices {
            // A notice owed again is the one notice: the first write is kept.
            transaction.execute(
                "INSERT OR IGNORE INTO notice_outbox
                    (subject, source, ticket, audience, reason, detail, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    notice.subject,
                    notice.source.as_str(),
                    notice.ticket.to_string(),
                    notice.audience.as_str(),
                    notice.reason,
                    notice.detail,
                    stamp(notice.created_at)?,
                ],
            )?;
        }
        if let Some(backoff) = &change.backoff {
            transaction.execute(
                "INSERT OR REPLACE INTO worker_backoffs (worker, reason, since, until)
                 VALUES (?1, ?2, ?3, ?4)",
                params![
                    backoff.worker,
                    backoff.reason,
                    stamp(backoff.since)?,
                    stamp(backoff.until)?,
                ],
            )?;
        }
        if let Some(refusal) = &change.login_refusal {
            // The first refusal is kept: a run in flight when it was written
            // ends refused too, and is not a second pause.
            transaction.execute(
                "INSERT OR IGNORE INTO login_refusals (harness, worker, run, since)
                 VALUES (?1, ?2, ?3, ?4)",
                params![
                    refusal.harness,
                    refusal.worker,
                    refusal.run,
                    stamp(refusal.since)?,
                ],
            )?;
        }
        transaction.commit()?;
        Ok(())
    }

    /// Writes that `run` owes a write, before it is sent, and gives its
    /// number among the run's (from 1). `id` is the request or operation ID
    /// the write is sent with and `arguments` what it is sent with.
    pub fn owe(
        &self,
        run: i64,
        kind: OwedKind,
        id: &str,
        arguments: &serde_json::Value,
    ) -> Result<i64, FactoryStoreError> {
        let transaction = self.write_transaction()?;
        run_subject(&transaction, run)?;
        let seq: i64 = transaction.query_row(
            "SELECT COALESCE(MAX(seq), 0) + 1 FROM run_owed WHERE run = ?1",
            params![run],
            |row| row.get(0),
        )?;
        transaction.execute(
            "INSERT INTO run_owed (run, seq, kind, id, arguments) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![run, seq, kind.as_str(), id, arguments.to_string()],
        )?;
        transaction.commit()?;
        Ok(seq)
    }

    /// Records, with the write `seq` of `run`, the answer that stopped it (a
    /// closed result code): the write's arguments gain `stopped`. A restart
    /// then finishes the stop by that answer, not by the answer a resend gets
    /// after the cancellation (K-12, R-30).
    pub fn stopped(&self, run: i64, seq: i64, code: &str) -> Result<(), FactoryStoreError> {
        let transaction = self.write_transaction()?;
        let text: String = transaction
            .query_row(
                "SELECT arguments FROM run_owed WHERE run = ?1 AND seq = ?2",
                params![run, seq],
                |row| row.get(0),
            )
            .map_err(|_| FactoryStoreError::Corrupt(format!("no owed write {seq} of run {run}")))?;
        let mut arguments: serde_json::Value = serde_json::from_str(&text)
            .map_err(|_| FactoryStoreError::Corrupt("owed arguments".to_owned()))?;
        arguments["stopped"] = serde_json::Value::String(code.to_owned());
        transaction.execute(
            "UPDATE run_owed SET arguments = ?3 WHERE run = ?1 AND seq = ?2",
            params![run, seq, arguments.to_string()],
        )?;
        transaction.commit()?;
        Ok(())
    }

    /// Marks the write `seq` of `run` paid at `at`; the row stays. A write
    /// paid already keeps the time it was first paid.
    pub fn paid(&self, run: i64, seq: i64, at: OffsetDateTime) -> Result<(), FactoryStoreError> {
        let at = stamp(at)?;
        let transaction = self.write_transaction()?;
        let changed = transaction.execute(
            "UPDATE run_owed SET paid_at = COALESCE(paid_at, ?3) WHERE run = ?1 AND seq = ?2",
            params![run, seq, at],
        )?;
        if changed != 1 {
            return Err(FactoryStoreError::Corrupt(format!(
                "no owed write {seq} of run {run}"
            )));
        }
        transaction.commit()?;
        Ok(())
    }

    /// The progress of `run`, ended or not; none for a run with none (a run
    /// from before the `runs` migration, or one that does not exist).
    pub fn run_progress(&self, run: i64) -> Result<Option<RunProgress>, FactoryStoreError> {
        Ok(self.progress_where("WHERE p.run = ?1", params![run])?.pop())
    }

    /// The runs not ended, in run ID order, with the writes they owe. A run is
    /// not ended until its step is `ended`: its end is set at `returned` (and
    /// `not_started` before a run lets go), while it is still being checked,
    /// integrated, published and let go.
    pub fn unended_runs(&self) -> Result<Vec<RunProgress>, FactoryStoreError> {
        self.progress_where("WHERE p.step <> 'ended'", [])
    }

    fn progress_where(
        &self,
        condition: &str,
        parameters: impl rusqlite::Params,
    ) -> Result<Vec<RunProgress>, FactoryStoreError> {
        self.progress_ordered(condition, "ORDER BY p.run", parameters)
    }

    /// The progress of the runs `condition` selects, in `order` (which may
    /// limit them), with the writes they owe. A store without the `rails`
    /// migration reads each run as without an action or an ending and as not
    /// having reached the host.
    fn progress_ordered(
        &self,
        condition: &str,
        order: &str,
        parameters: impl rusqlite::Params,
    ) -> Result<Vec<RunProgress>, FactoryStoreError> {
        if !self.has_runs()? {
            return Ok(Vec::new());
        }
        let rails = if self.has_rails()? {
            "p.action, p.ending, p.reached_host"
        } else {
            "NULL, NULL, 0"
        };
        let mut statement = self.connection.prepare(&format!(
            "SELECT p.run, r.source, r.ticket, r.agent, r.worker, r.began_at, p.kind, p.step,
                    p.ended, p.outcome, p.window_began, p.window_ended, p.pack_owed, p.given,
                    p.pass, p.updated_at, {rails}
             FROM run_progress p JOIN runs r ON r.id = p.run {condition} {order}"
        ))?;
        let rows: Vec<ProgressRow> = statement
            .query_map(parameters, |row| {
                Ok(ProgressRow {
                    run: row.get(0)?,
                    source: row.get(1)?,
                    ticket: row.get(2)?,
                    agent: row.get(3)?,
                    worker: row.get(4)?,
                    began_at: row.get(5)?,
                    kind: row.get(6)?,
                    step: row.get(7)?,
                    ended: row.get(8)?,
                    outcome: row.get(9)?,
                    window_began: row.get(10)?,
                    window_ended: row.get(11)?,
                    pack_owed: row.get(12)?,
                    given: row.get(13)?,
                    pass: row.get(14)?,
                    updated_at: row.get(15)?,
                    action: row.get(16)?,
                    ending: row.get(17)?,
                    reached_host: row.get(18)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        rows.into_iter()
            .map(|row| {
                let owed = self.owed_of(row.run)?;
                row.into_progress(owed)
            })
            .collect()
    }

    fn owed_of(&self, run: i64) -> Result<Vec<OwedWrite>, FactoryStoreError> {
        let mut statement = self.connection.prepare(
            "SELECT seq, kind, id, arguments, paid_at FROM run_owed WHERE run = ?1 ORDER BY seq",
        )?;
        let rows: Vec<(i64, String, String, String, Option<String>)> = statement
            .query_map(params![run], |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                ))
            })?
            .collect::<Result<_, _>>()?;
        rows.into_iter()
            .map(|(seq, kind, id, arguments, paid_at)| {
                Ok(OwedWrite {
                    seq,
                    kind: OwedKind::parse(&kind)?,
                    id,
                    arguments: serde_json::from_str(&arguments)
                        .map_err(|_| corrupt_json("owed write arguments"))?,
                    paid_at: unstamp_option(paid_at)?,
                })
            })
            .collect()
    }

    /// The tickets a worker holds, across repositories, by source and ticket.
    pub fn held_tickets(
        &self,
        worker: &str,
    ) -> Result<Vec<(RepositoryUrl, ItemId)>, FactoryStoreError> {
        if !self.has_dispatcher()? {
            return Ok(Vec::new());
        }
        let mut statement = self.connection.prepare(
            "SELECT source, ticket FROM ticket_state WHERE worker = ?1 ORDER BY source, ticket",
        )?;
        let rows = statement.query_map(params![worker], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        rows.map(|row| {
            let (source, ticket) = row?;
            Ok((read_source(&source)?, read_ticket(&ticket)?))
        })
        .collect()
    }

    /// Applies `change` to the state of `ticket`, keeping the rest of it, in
    /// one transaction.
    pub fn update_ticket_state(
        &self,
        source: &RepositoryUrl,
        ticket: &ItemId,
        change: &TicketChange,
    ) -> Result<(), FactoryStoreError> {
        let transaction = self.write_transaction()?;
        change_ticket_state_in(&transaction, source, ticket, change)?;
        transaction.commit()?;
        Ok(())
    }

    /// The agent of `worker`'s last run on `ticket`, when it had one.
    pub fn last_agent(
        &self,
        source: &RepositoryUrl,
        ticket: &ItemId,
        worker: &str,
    ) -> Result<Option<String>, FactoryStoreError> {
        if !self.has_dispatcher()? {
            return Ok(None);
        }
        Ok(self
            .connection
            .query_row(
                "SELECT agent FROM runs WHERE source = ?1 AND ticket = ?2 AND worker = ?3
                 ORDER BY id DESC LIMIT 1",
                params![source.as_str(), ticket.to_string(), worker],
                |row| row.get(0),
            )
            .optional()?)
    }

    /// Whether a run of `ticket` is not ended (its step is not `ended`).
    pub fn ticket_has_unended_run(
        &self,
        source: &RepositoryUrl,
        ticket: &ItemId,
    ) -> Result<bool, FactoryStoreError> {
        if !self.has_runs()? {
            return Ok(false);
        }
        Ok(self.connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM run_progress p JOIN runs r ON r.id = p.run
                           WHERE r.source = ?1 AND r.ticket = ?2 AND p.step <> 'ended')",
            params![source.as_str(), ticket.to_string()],
            |row| row.get(0),
        )?)
    }

    /// The tickets whose state holds a flag, a park or a stuck mark, with that
    /// state, by source and ticket (K-14, K-7: every one is told once per
    /// recipient).
    pub fn marked_tickets(
        &self,
    ) -> Result<Vec<(RepositoryUrl, ItemId, TicketStateRecord)>, FactoryStoreError> {
        if !self.has_dispatcher()? {
            return Ok(Vec::new());
        }
        let mut statement = self.connection.prepare(
            "SELECT source, ticket FROM ticket_state
             WHERE flagged IS NOT NULL OR parked IS NOT NULL OR stuck IS NOT NULL
             ORDER BY source, ticket",
        )?;
        let keys: Vec<(String, String)> = statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<Result<_, _>>()?;
        let mut marked = Vec::new();
        for (source, ticket) in keys {
            let (source, ticket) = (read_source(&source)?, read_ticket(&ticket)?);
            if let Some(state) = ticket_state_in(&self.connection, &source, &ticket)? {
                marked.push((source, ticket, state));
            }
        }
        Ok(marked)
    }

    /// Whether a run of `worker` is not ended (its step is not `ended`). A
    /// run of kind `clear` holds no worker (R-24) and does not count.
    pub fn worker_has_unended_run(&self, worker: &str) -> Result<bool, FactoryStoreError> {
        if !self.has_runs()? {
            return Ok(false);
        }
        Ok(self.connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM run_progress p JOIN runs r ON r.id = p.run
                           WHERE r.worker = ?1 AND p.step <> 'ended' AND p.kind <> 'clear')",
            params![worker],
            |row| row.get(0),
        )?)
    }
}

/// The repository and ticket of a started run, in the caller's transaction.
fn run_subject(
    transaction: &Transaction,
    run: i64,
) -> Result<(RepositoryUrl, ItemId), FactoryStoreError> {
    let row: Option<(String, String)> = transaction
        .query_row(
            "SELECT r.source, r.ticket FROM run_progress p JOIN runs r ON r.id = p.run
             WHERE p.run = ?1",
            params![run],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let (source, ticket) =
        row.ok_or_else(|| FactoryStoreError::Corrupt(format!("no started run {run}")))?;
    Ok((read_source(&source)?, read_ticket(&ticket)?))
}

/// A `run_progress` row joined to its run, before its text is checked.
struct ProgressRow {
    run: i64,
    source: String,
    ticket: String,
    agent: String,
    worker: String,
    began_at: String,
    kind: String,
    step: String,
    ended: Option<String>,
    outcome: Option<String>,
    window_began: Option<String>,
    window_ended: Option<String>,
    pack_owed: bool,
    given: Option<String>,
    pass: Option<String>,
    updated_at: String,
    action: Option<String>,
    ending: Option<String>,
    reached_host: bool,
}

impl ProgressRow {
    fn into_progress(self, owed: Vec<OwedWrite>) -> Result<RunProgress, FactoryStoreError> {
        Ok(RunProgress {
            run: self.run,
            source: read_source(&self.source)?,
            ticket: read_ticket(&self.ticket)?,
            agent: self.agent,
            worker: self.worker,
            began_at: unstamp(&self.began_at)?,
            kind: RunKind::parse(&self.kind)?,
            step: RunStep::parse(&self.step)?,
            ended: self.ended.as_deref().map(RunEnded::parse).transpose()?,
            outcome: self.outcome.as_deref().map(RunOutcome::parse).transpose()?,
            window_began: unstamp_option(self.window_began)?,
            window_ended: unstamp_option(self.window_ended)?,
            pack_owed: self.pack_owed,
            given: self.given.as_deref().map(read_given).transpose()?,
            pass: self.pass.as_deref().map(read_pass).transpose()?,
            updated_at: unstamp(&self.updated_at)?,
            owed,
            action: self.action.as_deref().map(RunAction::parse).transpose()?,
            ending: self.ending.as_deref().map(Ending::parse).transpose()?,
            reached_host: self.reached_host,
        })
    }
}

/// A repository row as read, before its text is checked.
type RepositoryRow = (
    String,
    String,
    String,
    String,
    Option<String>,
    Option<i64>,
    Option<String>,
    Option<String>,
);

const REPOSITORY_COLUMNS: &str =
    "source, name, root, registered_at, set_up_at, baseline, ci_confirmed_at, ci_confirmed_by";

fn repository_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<RepositoryRow> {
    Ok((
        row.get(0)?,
        row.get(1)?,
        row.get(2)?,
        row.get(3)?,
        row.get(4)?,
        row.get(5)?,
        row.get(6)?,
        row.get(7)?,
    ))
}

fn repository_record(row: RepositoryRow) -> Result<RepositoryRecord, FactoryStoreError> {
    let (source, name, root, registered_at, set_up_at, baseline, ci_confirmed_at, ci_confirmed_by) =
        row;
    Ok(RepositoryRecord {
        source: read_source(&source)?,
        name,
        root,
        registered_at: unstamp(&registered_at)?,
        set_up_at: unstamp_option(set_up_at)?,
        baseline,
        ci_confirmed_at: unstamp_option(ci_confirmed_at)?,
        ci_confirmed_by,
    })
}

/// [`FactoryStore::record_published`] in the caller's transaction.
fn record_published_in(
    transaction: &Transaction,
    source: &RepositoryUrl,
    run: Option<i64>,
    commits: &[Oid],
    began: Option<&str>,
) -> Result<(), FactoryStoreError> {
    for commit in commits {
        let oid = commit.to_string();
        let held: Option<(Option<String>, bool)> = transaction
            .query_row(
                "SELECT began, began_conflict FROM published_commits
                 WHERE source = ?1 AND oid = ?2",
                params![source.as_str(), oid],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        match held {
            None => {
                transaction.execute(
                    "INSERT INTO published_commits (source, oid, run, began)
                     VALUES (?1, ?2, ?3, ?4)",
                    params![source.as_str(), oid, run, began],
                )?;
            }
            Some((first, false)) if first.as_deref() != began => {
                transaction.execute(
                    "UPDATE published_commits SET began_conflict = 1
                     WHERE source = ?1 AND oid = ?2",
                    params![source.as_str(), oid],
                )?;
            }
            Some(_) => {}
        }
    }
    Ok(())
}

/// [`FactoryStore::record_published_comments`] in the caller's transaction.
fn record_published_comments_in(
    transaction: &Transaction,
    source: &RepositoryUrl,
    ticket: &ItemId,
    run: Option<i64>,
    comments: &[ItemId],
) -> Result<(), FactoryStoreError> {
    for comment in comments {
        transaction.execute(
            "INSERT OR IGNORE INTO published_comments (source, ticket, comment, run)
             VALUES (?1, ?2, ?3, ?4)",
            params![
                source.as_str(),
                ticket.to_string(),
                comment.to_string(),
                run
            ],
        )?;
    }
    Ok(())
}

/// [`FactoryStore::begin_run`] in the caller's transaction.
fn begin_run_in(
    transaction: &Transaction,
    source: &RepositoryUrl,
    ticket: &ItemId,
    agent: &str,
    worker: &str,
    at: OffsetDateTime,
) -> Result<i64, FactoryStoreError> {
    let at = stamp(at)?;
    let sequence = next_sequence(transaction)?;
    transaction.execute(
        "INSERT INTO runs (source, ticket, agent, worker, began_at, began_sequence)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            source.as_str(),
            ticket.to_string(),
            agent,
            worker,
            at,
            sequence
        ],
    )?;
    Ok(transaction.last_insert_rowid())
}

fn ticket_state_in(
    connection: &rusqlite::Connection,
    source: &RepositoryUrl,
    ticket: &ItemId,
) -> Result<Option<TicketStateRecord>, FactoryStoreError> {
    let row = connection
        .query_row(
            "SELECT worker, worker_since, flagged, parked, stuck FROM ticket_state
             WHERE source = ?1 AND ticket = ?2",
            params![source.as_str(), ticket.to_string()],
            |row| {
                Ok((
                    row.get::<_, Option<String>>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, Option<String>>(3)?,
                    row.get::<_, Option<String>>(4)?,
                ))
            },
        )
        .optional()?;
    row.map(|(worker, worker_since, flagged, parked, stuck)| {
        Ok(TicketStateRecord {
            worker,
            worker_since: unstamp_option(worker_since)?,
            flagged,
            parked,
            stuck,
        })
    })
    .transpose()
}

fn set_ticket_state_in(
    transaction: &Transaction,
    source: &RepositoryUrl,
    ticket: &ItemId,
    state: &TicketStateRecord,
) -> Result<(), FactoryStoreError> {
    let worker_since = state.worker_since.map(stamp).transpose()?;
    transaction.execute(
        "INSERT OR REPLACE INTO ticket_state
            (source, ticket, worker, worker_since, flagged, parked, stuck)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            source.as_str(),
            ticket.to_string(),
            state.worker,
            worker_since,
            state.flagged,
            state.parked,
            state.stuck
        ],
    )?;
    Ok(())
}

/// `change` applied to the state of `ticket`, read and written in the
/// caller's transaction; the fields it does not name stay as they were.
fn change_ticket_state_in(
    transaction: &Transaction,
    source: &RepositoryUrl,
    ticket: &ItemId,
    change: &TicketChange,
) -> Result<(), FactoryStoreError> {
    let mut state = ticket_state_in(transaction, source, ticket)?.unwrap_or_default();
    match change {
        TicketChange::Hold { worker, since } => {
            state.worker = Some(worker.clone());
            state.worker_since = Some(*since);
        }
        TicketChange::Release => {
            state.worker = None;
            state.worker_since = None;
        }
        TicketChange::Flag(flag) => state.flagged = Some(flag.to_text()),
        TicketChange::Park(park) => state.parked = Some(park.to_text()),
        TicketChange::Stuck(stuck) => state.stuck = Some(stuck.to_text()),
        TicketChange::Unflag => state.flagged = None,
        TicketChange::Unpark => state.parked = None,
        TicketChange::Unstick { counted_after } => {
            state.stuck = None;
            transaction.execute(
                "INSERT OR REPLACE INTO ticket_counts (source, ticket, counted_after)
                 VALUES (?1, ?2, ?3)",
                params![source.as_str(), ticket.to_string(), counted_after],
            )?;
        }
    }
    set_ticket_state_in(transaction, source, ticket, &state)
}

impl FactoryStore {
    /// Whether the `dispatcher` migration is recorded: without it the
    /// readers of its tables answer empty.
    fn has_dispatcher(&self) -> Result<bool, FactoryStoreError> {
        migrated(&self.connection, DISPATCHER_MIGRATION)
    }

    fn write_transaction(&self) -> Result<Transaction<'_>, FactoryStoreError> {
        Ok(Transaction::new_unchecked(
            &self.connection,
            TransactionBehavior::Immediate,
        )?)
    }

    /// Registers `source` as `name` at `root`. Registering again renames it
    /// and keeps what it recorded, `registered_at` included.
    pub fn register_repository(
        &self,
        source: &RepositoryUrl,
        name: &str,
        root: &str,
        at: OffsetDateTime,
    ) -> Result<(), FactoryStoreError> {
        let at = stamp(at)?;
        let transaction = self.write_transaction()?;
        transaction.execute(
            "INSERT INTO factory_repositories (source, name, root, registered_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (source) DO UPDATE SET name = excluded.name, root = excluded.root",
            params![source.as_str(), name, root, at],
        )?;
        transaction.commit()?;
        Ok(())
    }

    /// Records that `by` confirmed the CI rule of `source`, which must be
    /// registered.
    pub fn confirm_ci(
        &self,
        source: &RepositoryUrl,
        by: &str,
        at: OffsetDateTime,
    ) -> Result<(), FactoryStoreError> {
        let at = stamp(at)?;
        let transaction = self.write_transaction()?;
        let changed = transaction.execute(
            "UPDATE factory_repositories SET ci_confirmed_at = ?2, ci_confirmed_by = ?3
             WHERE source = ?1",
            params![source.as_str(), at, by],
        )?;
        unregistered_unless_one(changed, source)?;
        transaction.commit()?;
        Ok(())
    }

    /// Records that `source` is set up, with its baseline in the order first
    /// seen; it must be registered.
    pub fn set_up(
        &self,
        source: &RepositoryUrl,
        baseline: i64,
        at: OffsetDateTime,
    ) -> Result<(), FactoryStoreError> {
        let at = stamp(at)?;
        let transaction = self.write_transaction()?;
        let changed = transaction.execute(
            "UPDATE factory_repositories SET set_up_at = ?2, baseline = ?3 WHERE source = ?1",
            params![source.as_str(), at, baseline],
        )?;
        unregistered_unless_one(changed, source)?;
        transaction.commit()?;
        Ok(())
    }

    pub fn repository(
        &self,
        source: &RepositoryUrl,
    ) -> Result<Option<RepositoryRecord>, FactoryStoreError> {
        if !self.has_dispatcher()? {
            return Ok(None);
        }
        let row = self
            .connection
            .query_row(
                &format!("SELECT {REPOSITORY_COLUMNS} FROM factory_repositories WHERE source = ?1"),
                params![source.as_str()],
                repository_row,
            )
            .optional()?;
        row.map(repository_record).transpose()
    }

    /// Every registered repository, by source.
    pub fn repositories(&self) -> Result<Vec<RepositoryRecord>, FactoryStoreError> {
        if !self.has_dispatcher()? {
            return Ok(Vec::new());
        }
        let mut statement = self.connection.prepare(&format!(
            "SELECT {REPOSITORY_COLUMNS} FROM factory_repositories ORDER BY source"
        ))?;
        let rows = statement.query_map([], repository_row)?;
        rows.map(|row| repository_record(row?)).collect()
    }

    /// The order's current place: the last number given by [`next_sequence`],
    /// 0 when none was given or the `dispatcher` migration is not recorded.
    /// Nothing recorded so far has a greater place.
    pub fn current_sequence(&self) -> Result<i64, FactoryStoreError> {
        if !self.has_dispatcher()? {
            return Ok(0);
        }
        Ok(self.connection.query_row(
            "SELECT value FROM factory_sequence WHERE id = 1",
            [],
            |row| row.get(0),
        )?)
    }

    /// Records `commits` as published by the factory, by `run` (none for the
    /// dispatcher's own). A commit keeps the first `began` it was recorded
    /// with, and the first run; a different `began` later, a status against
    /// none included, marks the commit as having none, for good (write-once).
    pub fn record_published(
        &self,
        source: &RepositoryUrl,
        run: Option<i64>,
        commits: &[Oid],
        began: Option<&str>,
    ) -> Result<(), FactoryStoreError> {
        let transaction = self.write_transaction()?;
        record_published_in(&transaction, source, run, commits, began)?;
        transaction.commit()?;
        Ok(())
    }

    /// Records `comments` of `ticket` as published by the factory; a comment
    /// recorded before keeps its run.
    pub fn record_published_comments(
        &self,
        source: &RepositoryUrl,
        ticket: &ItemId,
        run: Option<i64>,
        comments: &[ItemId],
    ) -> Result<(), FactoryStoreError> {
        let transaction = self.write_transaction()?;
        record_published_comments_in(&transaction, source, ticket, run, comments)?;
        transaction.commit()?;
        Ok(())
    }

    /// Writes a run that began `at`, at a new place in the order first seen,
    /// and gives its ID.
    pub fn begin_run(
        &self,
        source: &RepositoryUrl,
        ticket: &ItemId,
        agent: &str,
        worker: &str,
        at: OffsetDateTime,
    ) -> Result<i64, FactoryStoreError> {
        let transaction = self.write_transaction()?;
        let id = begin_run_in(&transaction, source, ticket, agent, worker, at)?;
        transaction.commit()?;
        Ok(id)
    }

    /// Writes the end of run `id`, which must exist.
    pub fn end_run(
        &self,
        id: i64,
        at: OffsetDateTime,
        result: &str,
    ) -> Result<(), FactoryStoreError> {
        let at = stamp(at)?;
        let transaction = self.write_transaction()?;
        let changed = transaction.execute(
            "UPDATE runs SET ended_at = ?2, result = ?3 WHERE id = ?1",
            params![id, at, result],
        )?;
        if changed != 1 {
            return Err(FactoryStoreError::Corrupt(format!("no run {id}")));
        }
        transaction.commit()?;
        Ok(())
    }

    /// The latest run of `agent` on `ticket` whose harness ran, by its place
    /// in the order: a run that ended `exited`, `interrupted`, `timed_out`,
    /// `stopped` or `failed:pack_failed`, or one from before the `runs`
    /// migration. A run that ended `not_started`, one that failed to prepare
    /// (`prepare_failed`), to be this run's (`not_this_run`) or to start, one
    /// that ended `failed:harness_failed` and one whose end is not set are not,
    /// so none moves the factory conditions' baseline (K-6, ruling 5-1). Since
    /// Cycle 07 the host ends a run `failed:harness_failed` when its own setup
    /// of the harness's sandbox failed, before the harness ran, so such a run
    /// is a failure of the host to start it, as `prepare_failed` is (merge
    /// item 8, the owner's ruling of 2026-12-11): were it to move the baseline
    /// it would use up the comment or change that triggered it, and the ticket
    /// would not be taken again for that trigger once the host backoff ended.
    /// Nor is a run that ended `rate_limited` (Cycle 06c, ruling 3-2): its
    /// harness ran, but the rate limit ended it before it did what its comments
    /// or changes asked, so the ticket stays the agent's to take when its
    /// worker's backoff is over. A run the dispatcher ended (`timed_out`,
    /// `stopped`) ran as long as it was let, so it moves the baseline as an
    /// `interrupted` one does. The end is read, not the step: a run at
    /// `returned` has reached the host.
    pub fn last_run(
        &self,
        source: &RepositoryUrl,
        ticket: &ItemId,
        agent: &str,
    ) -> Result<Option<RunRecord>, FactoryStoreError> {
        if !self.has_dispatcher()? {
            return Ok(None);
        }
        let row = self
            .connection
            .query_row(
                if self.has_runs()? {
                    "SELECT runs.id, worker, began_at, began_sequence, ended_at, result FROM runs
                     LEFT JOIN run_progress ON run_progress.run = runs.id
                     WHERE source = ?1 AND ticket = ?2 AND agent = ?3
                       AND (run_progress.run IS NULL OR run_progress.ended LIKE 'exited:%'
                            OR run_progress.ended IN ('interrupted', 'timed_out', 'stopped',
                                                      'failed:pack_failed'))
                     ORDER BY began_sequence DESC, runs.id DESC LIMIT 1"
                } else {
                    "SELECT id, worker, began_at, began_sequence, ended_at, result FROM runs
                     WHERE source = ?1 AND ticket = ?2 AND agent = ?3
                     ORDER BY began_sequence DESC, id DESC LIMIT 1"
                },
                params![source.as_str(), ticket.to_string(), agent],
                |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, i64>(3)?,
                        row.get::<_, Option<String>>(4)?,
                        row.get::<_, Option<String>>(5)?,
                    ))
                },
            )
            .optional()?;
        row.map(|(id, worker, began_at, began_sequence, ended_at, result)| {
            Ok(RunRecord {
                id,
                source: source.clone(),
                ticket: ticket.clone(),
                agent: agent.to_owned(),
                worker,
                began_at: unstamp(&began_at)?,
                began_sequence,
                ended_at: unstamp_option(ended_at)?,
                result,
            })
        })
        .transpose()
    }

    pub fn ticket_state(
        &self,
        source: &RepositoryUrl,
        ticket: &ItemId,
    ) -> Result<Option<TicketStateRecord>, FactoryStoreError> {
        if !self.has_dispatcher()? {
            return Ok(None);
        }
        ticket_state_in(&self.connection, source, ticket)
    }

    /// The tickets of `source` that a worker holds, with the worker, by
    /// ticket.
    pub fn held(&self, source: &RepositoryUrl) -> Result<Vec<(ItemId, String)>, FactoryStoreError> {
        if !self.has_dispatcher()? {
            return Ok(Vec::new());
        }
        let mut statement = self.connection.prepare(
            "SELECT ticket, worker FROM ticket_state
             WHERE source = ?1 AND worker IS NOT NULL ORDER BY ticket",
        )?;
        let rows = statement.query_map(params![source.as_str()], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        rows.map(|row| {
            let (ticket, worker) = row?;
            Ok((read_ticket(&ticket)?, worker))
        })
        .collect()
    }

    /// Replaces the state of `ticket` with `state`.
    pub fn set_ticket_state(
        &self,
        source: &RepositoryUrl,
        ticket: &ItemId,
        state: &TicketStateRecord,
    ) -> Result<(), FactoryStoreError> {
        let transaction = self.write_transaction()?;
        set_ticket_state_in(&transaction, source, ticket, state)?;
        transaction.commit()?;
        Ok(())
    }

    /// Whether `ticket` has an event of `kind` at a place in the order
    /// strictly after `sequence`.
    pub fn events_after(
        &self,
        source: &RepositoryUrl,
        ticket: &ItemId,
        kind: TicketEventKind,
        sequence: i64,
    ) -> Result<bool, FactoryStoreError> {
        if !self.has_dispatcher()? {
            return Ok(false);
        }
        Ok(self.connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM ticket_events
                           WHERE source = ?1 AND ticket = ?2 AND kind = ?3 AND sequence > ?4)",
            params![source.as_str(), ticket.to_string(), kind.as_str(), sequence],
            |row| row.get(0),
        )?)
    }

    /// Writes a request to stop made at `at_nanos` nanoseconds since the Unix
    /// epoch.
    pub fn request_stop(&self, kind: StopKind, at_nanos: i128) -> Result<(), FactoryStoreError> {
        let at = column_nanos(at_nanos)?;
        let transaction = self.write_transaction()?;
        transaction.execute(
            "INSERT INTO control_requests (kind, requested_at) VALUES (?1, ?2)",
            params![kind.as_str(), at],
        )?;
        transaction.commit()?;
        Ok(())
    }

    /// Takes every untaken request made at or after `since_nanos`, in the
    /// order they were made, and marks each taken (with its own time, since no
    /// clock is passed); a request made before it is ignored and stays
    /// untaken. Times are compared as integers.
    pub fn take_stop_requests(
        &self,
        since_nanos: i128,
    ) -> Result<Vec<StopKind>, FactoryStoreError> {
        if !self.has_dispatcher()? {
            return Ok(Vec::new());
        }
        let Ok(since) = i64::try_from(since_nanos.max(i128::from(i64::MIN))) else {
            // Past every time the column holds: nothing was made since.
            return Ok(Vec::new());
        };
        let transaction = self.write_transaction()?;
        let rows: Vec<(i64, String)> = {
            let mut statement = transaction.prepare(
                "SELECT id, kind FROM control_requests
                 WHERE taken_at IS NULL AND requested_at >= ?1 ORDER BY id",
            )?;
            statement
                .query_map(params![since], |row| Ok((row.get(0)?, row.get(1)?)))?
                .collect::<Result<_, _>>()?
        };
        let mut kinds = Vec::with_capacity(rows.len());
        for (id, kind) in rows {
            kinds.push(match kind.as_str() {
                "stop" => StopKind::Stop,
                "stop_now" => StopKind::StopNow,
                other => {
                    return Err(FactoryStoreError::Corrupt(format!(
                        "the stop kind {other:?}"
                    )));
                }
            });
            transaction.execute(
                "UPDATE control_requests SET taken_at = requested_at WHERE id = ?1",
                params![id],
            )?;
        }
        transaction.commit()?;
        Ok(kinds)
    }

    /// The reason `subject` was told to the operator with, if it was.
    pub fn told(&self, subject: &str) -> Result<Option<String>, FactoryStoreError> {
        self.told_to(subject, OPERATOR)
    }

    /// The reason `subject` was told to `recipient` with, if it was: the role
    /// `operator`, or `person:<identity>` (R-10). A store not yet migrated to
    /// `rails` holds the operator's notices alone.
    pub fn told_to(
        &self,
        subject: &str,
        recipient: &str,
    ) -> Result<Option<String>, FactoryStoreError> {
        if !self.has_dispatcher()? {
            return Ok(None);
        }
        if !self.has_rails()? {
            if recipient != OPERATOR {
                return Ok(None);
            }
            return Ok(self
                .connection
                .query_row(
                    "SELECT reason FROM notices_told WHERE subject = ?1",
                    params![subject],
                    |row| row.get(0),
                )
                .optional()?);
        }
        Ok(self
            .connection
            .query_row(
                "SELECT reason FROM notices_told WHERE subject = ?1 AND recipient = ?2",
                params![subject, recipient],
                |row| row.get(0),
            )
            .optional()?)
    }

    /// Records that `subject` was told to the operator with `reason`,
    /// replacing an earlier telling.
    pub fn tell(
        &self,
        subject: &str,
        reason: &str,
        at: OffsetDateTime,
    ) -> Result<(), FactoryStoreError> {
        let at = stamp(at)?;
        let transaction = self.write_transaction()?;
        transaction.execute(
            "INSERT OR REPLACE INTO notices_told (subject, recipient, reason, told_at)
             VALUES (?1, ?2, ?3, ?4)",
            params![subject, OPERATOR, reason, at],
        )?;
        transaction.commit()?;
        Ok(())
    }

    /// Forgets that `subject` was told to the operator, and the operator's
    /// attempts to be told it; nothing happens if there were none. A person's
    /// telling stays.
    pub fn untell(&self, subject: &str) -> Result<(), FactoryStoreError> {
        let rails = self.has_rails()?;
        let transaction = self.write_transaction()?;
        transaction.execute(
            "DELETE FROM notices_told WHERE subject = ?1 AND recipient = ?2",
            params![subject, OPERATOR],
        )?;
        if rails {
            transaction.execute(
                "DELETE FROM notice_attempts WHERE subject = ?1 AND recipient = ?2",
                params![subject, OPERATOR],
            )?;
        }
        transaction.commit()?;
        Ok(())
    }

    /// Forgets that `subject` was told, to every recipient, and every attempt
    /// to tell it, so that a subject raised again is a new notice and orders
    /// as one never attempted (R-34); nothing happens if there were none.
    pub fn untell_all(&self, subject: &str) -> Result<(), FactoryStoreError> {
        let rails = self.has_rails()?;
        let transaction = self.write_transaction()?;
        transaction.execute(
            "DELETE FROM notices_told WHERE subject = ?1",
            params![subject],
        )?;
        if rails {
            transaction.execute(
                "DELETE FROM notice_attempts WHERE subject = ?1",
                params![subject],
            )?;
        }
        transaction.commit()?;
        Ok(())
    }

    /// Withdraws the notice `subject` altogether: told to anyone, attempted
    /// or still owed in the outbox, in one transaction. What an operator's
    /// answer to a notice does to it.
    pub fn withdraw_notice(&self, subject: &str) -> Result<(), FactoryStoreError> {
        let rails = self.has_rails()?;
        let transaction = self.write_transaction()?;
        transaction.execute(
            "DELETE FROM notices_told WHERE subject = ?1",
            params![subject],
        )?;
        if rails {
            for table in ["notice_attempts", "notice_outbox"] {
                transaction.execute(
                    &format!("DELETE FROM {table} WHERE subject = ?1"),
                    params![subject],
                )?;
            }
        }
        transaction.commit()?;
        Ok(())
    }

    /// Every subject told to the operator, with its reason, by subject. A
    /// person's tellings are not among them.
    pub fn told_all(&self) -> Result<Vec<(String, String)>, FactoryStoreError> {
        if !self.has_dispatcher()? {
            return Ok(Vec::new());
        }
        let mut statement = self.connection.prepare(if self.has_rails()? {
            "SELECT subject, reason FROM notices_told WHERE recipient = 'operator' ORDER BY subject"
        } else {
            "SELECT subject, reason FROM notices_told ORDER BY subject"
        })?;
        let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Every telling, to every recipient, as subject, recipient and reason, by
    /// subject and recipient (for `factory status`).
    pub fn told_with_recipients(&self) -> Result<Vec<(String, String, String)>, FactoryStoreError> {
        if !self.has_dispatcher()? {
            return Ok(Vec::new());
        }
        let mut statement = self.connection.prepare(if self.has_rails()? {
            "SELECT subject, recipient, reason FROM notices_told ORDER BY subject, recipient"
        } else {
            "SELECT subject, 'operator', reason FROM notices_told ORDER BY subject"
        })?;
        let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Records that `subject` was told to `recipient` with `reason`, replacing
    /// an earlier telling to it; when `finished` (every recipient is told),
    /// the notice leaves the outbox in the same transaction.
    pub fn notice_told(
        &self,
        subject: &str,
        recipient: &str,
        reason: &str,
        at: OffsetDateTime,
        finished: bool,
    ) -> Result<(), FactoryStoreError> {
        let at = stamp(at)?;
        let transaction = self.write_transaction()?;
        transaction.execute(
            "INSERT OR REPLACE INTO notices_told (subject, recipient, reason, told_at)
             VALUES (?1, ?2, ?3, ?4)",
            params![subject, recipient, reason, at],
        )?;
        if finished {
            transaction.execute(
                "DELETE FROM notice_outbox WHERE subject = ?1",
                params![subject],
            )?;
        }
        transaction.commit()?;
        Ok(())
    }

    /// Records an attempt to tell `subject` to `recipient` at `at`, told or
    /// failed, replacing the last attempt.
    pub fn notice_attempted(
        &self,
        subject: &str,
        recipient: &str,
        at: OffsetDateTime,
        failed: bool,
    ) -> Result<(), FactoryStoreError> {
        let at = stamp(at)?;
        let transaction = self.write_transaction()?;
        transaction.execute(
            "INSERT OR REPLACE INTO notice_attempts (subject, recipient, last_attempt_at, failed)
             VALUES (?1, ?2, ?3, ?4)",
            params![subject, recipient, at, failed],
        )?;
        transaction.commit()?;
        Ok(())
    }

    /// `keys` (subject and recipient) in the order they are told (R-34): those
    /// never attempted first, in the order given; then those whose last
    /// attempt told them, the oldest attempt first; then those whose last
    /// attempt failed, the oldest attempt first.
    pub fn notice_order(
        &self,
        keys: &[(String, String)],
    ) -> Result<Vec<(String, String)>, FactoryStoreError> {
        if !self.has_rails()? {
            return Ok(keys.to_vec());
        }
        let mut ranked = Vec::with_capacity(keys.len());
        for (position, key) in keys.iter().enumerate() {
            let attempt: Option<(String, bool)> = self
                .connection
                .query_row(
                    "SELECT last_attempt_at, failed FROM notice_attempts
                     WHERE subject = ?1 AND recipient = ?2",
                    params![key.0, key.1],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()?;
            // Never attempted, told, failed; the stamps sort as text.
            let rank = match attempt {
                None => (0, String::new(), position),
                Some((at, false)) => (1, at, position),
                Some((at, true)) => (2, at, position),
            };
            ranked.push((rank, key.clone()));
        }
        ranked.sort();
        Ok(ranked.into_iter().map(|(_, key)| key).collect())
    }

    /// The notices owed, by when they were owed and by subject.
    pub fn owed_notices(&self) -> Result<Vec<OwedNotice>, FactoryStoreError> {
        if !self.has_rails()? {
            return Ok(Vec::new());
        }
        let mut statement = self.connection.prepare(
            "SELECT subject, source, ticket, audience, reason, detail, created_at
             FROM notice_outbox ORDER BY created_at, subject",
        )?;
        let rows: Vec<OutboxRow> = statement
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
            })?
            .collect::<Result<_, _>>()?;
        rows.into_iter()
            .map(
                |(subject, source, ticket, audience, reason, detail, created_at)| {
                    Ok(OwedNotice {
                        subject,
                        source: read_source(&source)?,
                        ticket: read_ticket(&ticket)?,
                        audience: Audience::parse(&audience)?,
                        reason,
                        detail,
                        created_at: unstamp(&created_at)?,
                    })
                },
            )
            .collect()
    }

    /// Writes a request to clear `ticket`, made at `at` with what the command
    /// `listed`, and gives its ID (K-10).
    pub fn request_clear(
        &self,
        ticket: &ItemId,
        listed: &ClearListing,
        at: OffsetDateTime,
    ) -> Result<i64, FactoryStoreError> {
        let at = stamp(at)?;
        let transaction = self.write_transaction()?;
        transaction.execute(
            "INSERT INTO clear_requests (ticket, listed, requested_at) VALUES (?1, ?2, ?3)",
            params![ticket.to_string(), listed.to_text(), at],
        )?;
        let id = transaction.last_insert_rowid();
        transaction.commit()?;
        Ok(id)
    }

    /// Takes every request not taken yet, whatever its time, in the order
    /// they were made, and marks each taken; its `taken_at` is the time it was
    /// made, since no clock is passed (as a stop request's is). A request
    /// taken is not taken again. The dispatcher does not use this: K-10 leaves
    /// a request untaken while its ticket has a run the request did not list,
    /// so it reads [`FactoryStore::pending_clears`] and takes only the
    /// requests it starts, with [`FactoryStore::start_clears`] (Task 10).
    pub fn take_clear_requests(&self) -> Result<Vec<ClearRequest>, FactoryStoreError> {
        if !self.has_rails()? {
            return Ok(Vec::new());
        }
        let transaction = self.write_transaction()?;
        let rows = clear_rows(&transaction, "WHERE taken_at IS NULL")?;
        transaction.execute(
            "UPDATE clear_requests SET taken_at = requested_at WHERE taken_at IS NULL",
            [],
        )?;
        transaction.commit()?;
        rows.into_iter().map(|row| row.into_request(true)).collect()
    }

    /// The request `id`, finished or not.
    pub fn clear_request(&self, id: i64) -> Result<Option<ClearRequest>, FactoryStoreError> {
        if !self.has_rails()? {
            return Ok(None);
        }
        clear_rows(&self.connection, &format!("WHERE id = {id}"))?
            .into_iter()
            .next()
            .map(|row| row.into_request(false))
            .transpose()
    }

    /// Takes request `request` of `ticket` by starting a run of kind `clear`
    /// at `clearing` for each of `sources`, with no worker and no agent, in one
    /// transaction (K-10, R-24): the request is marked taken when, and only
    /// when, its runs are written. A request that is taken or finished is
    /// refused. The runs' numbers, in the order of `sources`.
    pub fn start_clears(
        &self,
        ticket: &ItemId,
        request: i64,
        sources: &[RepositoryUrl],
        at: OffsetDateTime,
    ) -> Result<Vec<i64>, FactoryStoreError> {
        let stamped = stamp(at)?;
        let transaction = self.write_transaction()?;
        let taken = transaction.execute(
            "UPDATE clear_requests SET taken_at = requested_at
             WHERE id = ?1 AND taken_at IS NULL AND result IS NULL",
            params![request],
        )?;
        if taken != 1 {
            return Err(FactoryStoreError::Corrupt(format!(
                "the clear request {request} is not waiting"
            )));
        }
        let action = RunAction::Clear {
            request,
            done: Vec::new(),
            result: None,
        }
        .to_text();
        let mut runs = Vec::new();
        for source in sources {
            let run = begin_run_in(&transaction, source, ticket, "", "", at)?;
            transaction.execute(
                "INSERT INTO run_progress (run, kind, step, updated_at, action)
                 VALUES (?1, 'clear', 'clearing', ?2, ?3)",
                params![run, stamped, action],
            )?;
            runs.push(run);
        }
        transaction.commit()?;
        Ok(runs)
    }

    /// The tip the operator's resolution of the park of `run` on `ticket` of
    /// `source` recorded, and when.
    pub fn park_resolution(
        &self,
        source: &RepositoryUrl,
        ticket: &ItemId,
        run: i64,
    ) -> Result<Option<(Oid, OffsetDateTime)>, FactoryStoreError> {
        if !self.has_rails()? {
            return Ok(None);
        }
        let row: Option<(String, String)> = self
            .connection
            .query_row(
                "SELECT tip, resolved_at FROM park_resolutions
                 WHERE source = ?1 AND ticket = ?2 AND run = ?3",
                params![source.as_str(), ticket.to_string(), run],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        row.map(|(tip, at)| Ok((read_oid(&tip)?, unstamp(&at)?)))
            .transpose()
    }

    /// Records the result of request `id`, a code from a closed list; the
    /// request must exist, and its listing stays.
    pub fn finish_clear(&self, id: i64, result: &str) -> Result<(), FactoryStoreError> {
        let transaction = self.write_transaction()?;
        let changed = transaction.execute(
            "UPDATE clear_requests SET result = ?2, taken_at = COALESCE(taken_at, requested_at)
             WHERE id = ?1",
            params![id, result],
        )?;
        if changed != 1 {
            return Err(FactoryStoreError::Corrupt(format!("no clear request {id}")));
        }
        transaction.commit()?;
        Ok(())
    }

    /// Every request with no result, taken or not, in the order they were
    /// made.
    pub fn pending_clears(&self) -> Result<Vec<ClearRequest>, FactoryStoreError> {
        if !self.has_rails()? {
            return Ok(Vec::new());
        }
        clear_rows(&self.connection, "WHERE result IS NULL")?
            .into_iter()
            .map(|row| row.into_request(false))
            .collect()
    }

    /// What `ticket`'s counted runs of `source` come to (K-8, decision 5): its
    /// runs of kind `run` that reached the host and ended, after the run its
    /// last clear of a stuck mark named, whose end is not `rate_limited`. A
    /// counted run made no commit when its outcome is `no_change` or its end
    /// is `interrupted`, `timed_out`, `stopped` or `failed:pack_failed`; a run
    /// that did not reach the host (`failed:harness_failed` included), and a
    /// `release`, `clear` or `rate_limited` run, counts for nothing and
    /// breaks no row.
    pub fn counts(
        &self,
        source: &RepositoryUrl,
        ticket: &ItemId,
    ) -> Result<TicketCounts, FactoryStoreError> {
        if !self.has_rails()? {
            return Ok(TicketCounts::default());
        }
        let counted_after: i64 = self
            .connection
            .query_row(
                "SELECT counted_after FROM ticket_counts WHERE source = ?1 AND ticket = ?2",
                params![source.as_str(), ticket.to_string()],
                |row| row.get(0),
            )
            .optional()?
            .unwrap_or(0);
        let mut statement = self.connection.prepare(
            "SELECT p.ended, p.outcome FROM run_progress p JOIN runs r ON r.id = p.run
             WHERE r.source = ?1 AND r.ticket = ?2 AND p.kind = 'run' AND p.reached_host = 1
               AND p.ended IS NOT NULL AND p.ended NOT IN ('rate_limited', 'login_refused') AND p.run > ?3
             ORDER BY p.run",
        )?;
        let rows: Vec<(String, Option<String>)> = statement
            .query_map(
                params![source.as_str(), ticket.to_string(), counted_after],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )?
            .collect::<Result<_, _>>()?;
        let mut counts = TicketCounts {
            counted_after,
            ..TicketCounts::default()
        };
        for (ended, outcome) in rows {
            let end = RunEnded::parse(&ended)?;
            let outcome = outcome.as_deref().map(RunOutcome::parse).transpose()?;
            let no_commit = outcome == Some(RunOutcome::NoChange)
                || matches!(
                    &end,
                    RunEnded::Interrupted | RunEnded::TimedOut | RunEnded::Stopped
                )
                || matches!(&end, RunEnded::Failed(reason) if reason == "pack_failed");
            counts.runs += 1;
            counts.no_commit_in_a_row = if no_commit {
                counts.no_commit_in_a_row + 1
            } else {
                0
            };
            counts.last_result = Some(match outcome {
                Some(outcome) => outcome.as_str().to_owned(),
                None => ended,
            });
        }
        Ok(counts)
    }

    /// The harnesses whose login was refused and not yet lifted, by harness.
    /// A store without the migration holds none.
    pub fn login_refusals(&self) -> Result<Vec<RefusedLogin>, FactoryStoreError> {
        if !migrated(&self.connection, LOGIN_REFUSALS_MIGRATION)? {
            return Ok(Vec::new());
        }
        let mut statement = self
            .connection
            .prepare("SELECT harness, worker, run, since FROM login_refusals ORDER BY harness")?;
        let rows: Vec<(String, String, i64, String)> = statement
            .query_map([], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
            })?
            .collect::<Result<_, _>>()?;
        rows.into_iter()
            .map(|(harness, worker, run, since)| {
                Ok(RefusedLogin {
                    harness,
                    worker,
                    run,
                    since: unstamp(&since)?,
                })
            })
            .collect()
    }

    /// Lifts the pause of `harness`'s refused login, and forgets its notice,
    /// told or owed, so that a later refusal is told again. It answers whether
    /// the harness was paused. One transaction.
    pub fn lift_login_refusal(&self, harness: &str) -> Result<bool, FactoryStoreError> {
        if !migrated(&self.connection, LOGIN_REFUSALS_MIGRATION)? {
            return Ok(false);
        }
        let subject = format!("harness:{harness}");
        let transaction = self.write_transaction()?;
        let lifted = transaction.execute(
            "DELETE FROM login_refusals WHERE harness = ?1",
            params![harness],
        )? > 0;
        if lifted {
            transaction.execute(
                "DELETE FROM notices_told WHERE subject = ?1",
                params![subject],
            )?;
            transaction.execute(
                "DELETE FROM notice_outbox WHERE subject = ?1",
                params![subject],
            )?;
            transaction.execute(
                "DELETE FROM notice_attempts WHERE subject = ?1",
                params![subject],
            )?;
        }
        transaction.commit()?;
        Ok(lifted)
    }

    /// The backoffs in force at `now`: each worker's, as its step wrote it,
    /// whose `until` is after `now`, by worker. Nothing here recomputes one
    /// (R-20).
    pub fn backoffs(&self, now: OffsetDateTime) -> Result<Vec<Backoff>, FactoryStoreError> {
        if !self.has_rails()? {
            return Ok(Vec::new());
        }
        let mut statement = self.connection.prepare(
            "SELECT worker, reason, since, until FROM worker_backoffs
             WHERE until > ?1 ORDER BY worker",
        )?;
        let rows: Vec<(String, String, String, String)> = statement
            .query_map(params![stamp(now)?], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
            })?
            .collect::<Result<_, _>>()?;
        rows.into_iter()
            .map(|(worker, reason, since, until)| {
                Ok(Backoff {
                    worker,
                    reason,
                    since: unstamp(&since)?,
                    until: unstamp(&until)?,
                })
            })
            .collect()
    }

    /// Whether the latest run of kind `run` of `worker` before run `before`,
    /// not counting runs that ended `not_started` (a run that did not begin
    /// neither is nor breaks a row of failures, K-8), ended with its host
    /// failing to start it ([`RunEnded::start_failure`]).
    pub fn host_failed_before(&self, worker: &str, before: i64) -> Result<bool, FactoryStoreError> {
        if !self.has_rails()? {
            return Ok(false);
        }
        let row: Option<(String, bool)> = self
            .connection
            .query_row(
                "SELECT p.ended, p.reached_host FROM run_progress p JOIN runs r ON r.id = p.run
                 WHERE r.worker = ?1 AND p.kind = 'run' AND p.run < ?2
                   AND p.ended IS NOT NULL AND p.ended <> 'not_started'
                 ORDER BY p.run DESC LIMIT 1",
                params![worker, before],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        row.map(|(ended, reached)| RunEnded::parse(&ended).map(|end| end.start_failure(reached)))
            .transpose()
            .map(|failed| failed.unwrap_or(false))
    }

    /// The latest `limit` runs of `ticket` of `source`, of every kind, newest
    /// first, with the writes they owe.
    pub fn ticket_runs(
        &self,
        source: &RepositoryUrl,
        ticket: &ItemId,
        limit: usize,
    ) -> Result<Vec<RunProgress>, FactoryStoreError> {
        self.progress_ordered(
            "WHERE r.source = ?1 AND r.ticket = ?2",
            "ORDER BY p.run DESC LIMIT ?3",
            params![
                source.as_str(),
                ticket.to_string(),
                i64::try_from(limit).unwrap_or(i64::MAX)
            ],
        )
    }

    /// Every repository the store holds a record of `ticket` for, listed in
    /// `factory.toml` or not, by source: a run, its state, an event, a comment
    /// seen or published, a counting mark or a resolved park.
    pub fn find_ticket(&self, ticket: &ItemId) -> Result<Vec<RepositoryUrl>, FactoryStoreError> {
        if !self.has_dispatcher()? {
            return Ok(Vec::new());
        }
        let mut tables = vec![
            "runs",
            "ticket_state",
            "ticket_events",
            "seen_comments",
            "published_comments",
        ];
        if self.has_rails()? {
            tables.extend(["ticket_counts", "park_resolutions"]);
        }
        let sql = format!(
            "{} ORDER BY source",
            tables
                .iter()
                .map(|table| format!("SELECT source FROM {table} WHERE ticket = ?1"))
                .collect::<Vec<_>>()
                .join(" UNION ")
        );
        let mut statement = self.connection.prepare(&sql)?;
        let rows =
            statement.query_map(params![ticket.to_string()], |row| row.get::<_, String>(0))?;
        rows.map(|row| read_source(&row?)).collect()
    }

    /// Records that the operator resolved the park of `run` on `ticket` of
    /// `source` with the branch's tip `tip` (K-10, decision 7). Resolving it
    /// again replaces the tip.
    pub fn resolve_park(
        &self,
        source: &RepositoryUrl,
        ticket: &ItemId,
        run: i64,
        tip: Oid,
        at: OffsetDateTime,
    ) -> Result<(), FactoryStoreError> {
        let at = stamp(at)?;
        let transaction = self.write_transaction()?;
        transaction.execute(
            "INSERT OR REPLACE INTO park_resolutions (source, ticket, run, tip, resolved_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                source.as_str(),
                ticket.to_string(),
                run,
                tip.to_string(),
                at
            ],
        )?;
        transaction.commit()?;
        Ok(())
    }

    /// Writes the dispatcher's row for a process that started `at`,
    /// replacing the last one's, stop included.
    pub fn dispatcher_started(
        &self,
        pid: u32,
        at: OffsetDateTime,
    ) -> Result<(), FactoryStoreError> {
        let at = stamp(at)?;
        let transaction = self.write_transaction()?;
        transaction.execute(
            "INSERT OR REPLACE INTO dispatcher_state
                (id, pid, started_at, heartbeat_at, stopped_at, stop_reason)
             VALUES (1, ?1, ?2, ?2, NULL, NULL)",
            params![i64::from(pid), at],
        )?;
        transaction.commit()?;
        Ok(())
    }

    /// Records the harnesses the dispatcher judged runnable when it started,
    /// replacing the last one's; `None` (nothing was judged) clears the record.
    pub fn record_runnable(
        &self,
        harnesses: Option<&BTreeSet<String>>,
    ) -> Result<(), FactoryStoreError> {
        let transaction = self.write_transaction()?;
        transaction.execute("DELETE FROM dispatcher_harnesses", [])?;
        if let Some(harnesses) = harnesses {
            let names = harnesses.iter().map(String::as_str).collect::<Vec<_>>();
            transaction.execute(
                "INSERT INTO dispatcher_harnesses (id, names) VALUES (1, ?1)",
                params![names.join("\n")],
            )?;
        }
        transaction.commit()?;
        Ok(())
    }

    /// The harnesses the dispatcher recorded as runnable; `None` when it
    /// recorded none (an older store or dispatcher, or nothing was judged).
    pub fn recorded_runnable(&self) -> Result<Option<BTreeSet<String>>, FactoryStoreError> {
        if !migrated(&self.connection, HARNESSES_MIGRATION)? {
            return Ok(None);
        }
        let names: Option<String> = self
            .connection
            .query_row(
                "SELECT names FROM dispatcher_harnesses WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .optional()?;
        Ok(names.map(|names| {
            names
                .lines()
                .filter(|name| !name.is_empty())
                .map(str::to_owned)
                .collect()
        }))
    }

    /// Writes the dispatcher's heartbeat; its row must exist.
    pub fn heartbeat(&self, at: OffsetDateTime) -> Result<(), FactoryStoreError> {
        let at = stamp(at)?;
        let transaction = self.write_transaction()?;
        let changed = transaction.execute(
            "UPDATE dispatcher_state SET heartbeat_at = ?1 WHERE id = 1",
            params![at],
        )?;
        no_dispatcher_unless_one(changed)?;
        transaction.commit()?;
        Ok(())
    }

    /// Writes that the dispatcher stopped `at`, and why; its row must exist.
    pub fn dispatcher_stopped(
        &self,
        at: OffsetDateTime,
        reason: &str,
    ) -> Result<(), FactoryStoreError> {
        let at = stamp(at)?;
        let transaction = self.write_transaction()?;
        let changed = transaction.execute(
            "UPDATE dispatcher_state SET stopped_at = ?1, stop_reason = ?2 WHERE id = 1",
            params![at, reason],
        )?;
        no_dispatcher_unless_one(changed)?;
        transaction.commit()?;
        Ok(())
    }

    pub fn dispatcher_state(&self) -> Result<Option<DispatcherStateRecord>, FactoryStoreError> {
        if !self.has_dispatcher()? {
            return Ok(None);
        }
        let row = self
            .connection
            .query_row(
                "SELECT pid, started_at, heartbeat_at, stopped_at, stop_reason
                 FROM dispatcher_state WHERE id = 1",
                [],
                |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, Option<String>>(3)?,
                        row.get::<_, Option<String>>(4)?,
                    ))
                },
            )
            .optional()?;
        row.map(|(pid, started_at, heartbeat_at, stopped_at, stop_reason)| {
            Ok(DispatcherStateRecord {
                pid: u32::try_from(pid)
                    .map_err(|_| FactoryStoreError::Corrupt(format!("the process ID {pid}")))?,
                started_at: unstamp(&started_at)?,
                heartbeat_at: unstamp(&heartbeat_at)?,
                stopped_at: unstamp_option(stopped_at)?,
                stop_reason,
            })
        })
        .transpose()
    }

    /// Records the answer of the last poll of `source`, replacing the one
    /// before.
    pub fn repository_polled(
        &self,
        source: &RepositoryUrl,
        at: OffsetDateTime,
        code: &str,
    ) -> Result<(), FactoryStoreError> {
        let at = stamp(at)?;
        let transaction = self.write_transaction()?;
        transaction.execute(
            "INSERT OR REPLACE INTO repository_polls (source, polled_at, code) VALUES (?1, ?2, ?3)",
            params![source.as_str(), at, code],
        )?;
        transaction.commit()?;
        Ok(())
    }

    /// Records that a poll of `source` is about to be sent under `request`
    /// (decision 16), replacing a row an earlier poll left.
    pub fn begin_poll(
        &self,
        source: &RepositoryUrl,
        request: RequestId,
        at: OffsetDateTime,
    ) -> Result<(), FactoryStoreError> {
        let at = stamp(at)?;
        let transaction = self.write_transaction()?;
        transaction.execute(
            "INSERT OR REPLACE INTO pending_polls (source, request_id, started_at) VALUES (?1, ?2, ?3)",
            params![source.as_str(), request.to_string(), at],
        )?;
        transaction.commit()?;
        Ok(())
    }

    /// Clears the pending poll of `source`: it answered. Nothing happens when
    /// there is none.
    pub fn end_poll(&self, source: &RepositoryUrl) -> Result<(), FactoryStoreError> {
        let transaction = self.write_transaction()?;
        transaction.execute(
            "DELETE FROM pending_polls WHERE source = ?1",
            params![source.as_str()],
        )?;
        transaction.commit()?;
        Ok(())
    }

    /// Each poll that was begun and never ended, by source: the request it
    /// was sent under and when it began.
    pub fn pending_polls(
        &self,
    ) -> Result<Vec<(RepositoryUrl, RequestId, OffsetDateTime)>, FactoryStoreError> {
        if !self.has_dispatcher()? {
            return Ok(Vec::new());
        }
        let mut statement = self
            .connection
            .prepare("SELECT source, request_id, started_at FROM pending_polls ORDER BY source")?;
        let rows = statement.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })?;
        rows.map(|row| {
            let (source, request, started_at) = row?;
            let request = RequestId::parse(&request)
                .map_err(|_| FactoryStoreError::Corrupt(format!("the request ID {request:?}")))?;
            Ok((read_source(&source)?, request, unstamp(&started_at)?))
        })
        .collect()
    }

    /// The last poll of each repository polled: its time and code, by source.
    pub fn polls(&self) -> Result<Vec<(RepositoryUrl, OffsetDateTime, String)>, FactoryStoreError> {
        if !self.has_dispatcher()? {
            return Ok(Vec::new());
        }
        let mut statement = self
            .connection
            .prepare("SELECT source, polled_at, code FROM repository_polls ORDER BY source")?;
        let rows = statement.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })?;
        rows.map(|row| {
            let (source, polled_at, code) = row?;
            Ok((read_source(&source)?, unstamp(&polled_at)?, code))
        })
        .collect()
    }
}

/// A `notice_outbox` row as read: subject, source, ticket, audience, reason,
/// detail and when it was owed.
type OutboxRow = (
    String,
    String,
    String,
    String,
    String,
    Option<String>,
    String,
);

/// A `clear_requests` row as read, before its text is checked.
struct ClearRow {
    id: i64,
    ticket: String,
    listed: String,
    requested_at: String,
    taken_at: Option<String>,
    result: Option<String>,
}

impl ClearRow {
    /// The request; `taken` says it has been taken now, as the caller has just
    /// marked it.
    fn into_request(self, taken: bool) -> Result<ClearRequest, FactoryStoreError> {
        let requested_at = unstamp(&self.requested_at)?;
        Ok(ClearRequest {
            id: self.id,
            ticket: read_ticket(&self.ticket)?,
            listed: ClearListing::parse(&self.listed)?,
            requested_at,
            taken_at: if taken {
                Some(requested_at)
            } else {
                unstamp_option(self.taken_at)?
            },
            result: self.result,
        })
    }
}

fn clear_rows(
    connection: &rusqlite::Connection,
    condition: &str,
) -> Result<Vec<ClearRow>, FactoryStoreError> {
    let mut statement = connection.prepare(&format!(
        "SELECT id, ticket, listed, requested_at, taken_at, result FROM clear_requests
         {condition} ORDER BY id"
    ))?;
    let rows = statement
        .query_map([], |row| {
            Ok(ClearRow {
                id: row.get(0)?,
                ticket: row.get(1)?,
                listed: row.get(2)?,
                requested_at: row.get(3)?,
                taken_at: row.get(4)?,
                result: row.get(5)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(rows)
}

fn unregistered_unless_one(
    changed: usize,
    source: &RepositoryUrl,
) -> Result<(), FactoryStoreError> {
    if changed == 1 {
        Ok(())
    } else {
        Err(FactoryStoreError::Corrupt(format!(
            "no repository {}, which was never registered",
            source.as_str()
        )))
    }
}

fn no_dispatcher_unless_one(changed: usize) -> Result<(), FactoryStoreError> {
    if changed == 1 {
        Ok(())
    } else {
        Err(FactoryStoreError::Corrupt(
            "no dispatcher row, which never started".to_owned(),
        ))
    }
}

/// What the store knows of one repository's commits, read in one
/// transaction before a check (K-4): it answers [`FactoryRecords`].
pub struct RecordsSnapshot {
    seen: HashSet<Oid>,
    /// Each commit the factory published, with the status its run began at;
    /// none when the row has none or two differed.
    published: HashMap<Oid, Option<String>>,
}

impl RecordsSnapshot {
    /// Reads `source`'s seen and published commits. A row whose commit ID does
    /// not parse is [`FactoryStoreError::Corrupt`], never skipped. A store
    /// without the `dispatcher` migration holds none.
    pub fn load(
        store: &FactoryStore,
        source: &RepositoryUrl,
    ) -> Result<RecordsSnapshot, FactoryStoreError> {
        let mut snapshot = RecordsSnapshot {
            seen: HashSet::new(),
            published: HashMap::new(),
        };
        if !store.has_dispatcher()? {
            return Ok(snapshot);
        }
        let transaction =
            Transaction::new_unchecked(&store.connection, TransactionBehavior::Deferred)?;
        {
            let mut statement =
                transaction.prepare("SELECT oid FROM seen_commits WHERE source = ?1")?;
            let rows =
                statement.query_map(params![source.as_str()], |row| row.get::<_, String>(0))?;
            for row in rows {
                snapshot.seen.insert(read_oid(&row?)?);
            }
        }
        {
            let mut statement = transaction.prepare(
                "SELECT oid, began, began_conflict FROM published_commits WHERE source = ?1",
            )?;
            let rows = statement.query_map(params![source.as_str()], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, bool>(2)?,
                ))
            })?;
            for row in rows {
                let (oid, began, conflict) = row?;
                snapshot
                    .published
                    .insert(read_oid(&oid)?, if conflict { None } else { began });
            }
        }
        transaction.commit()?;
        Ok(snapshot)
    }
}

impl FactoryRecords for RecordsSnapshot {
    fn seen_from_remote(&self, commit: Oid) -> bool {
        self.seen.contains(&commit)
    }

    fn published_by_factory(&self, commit: Oid) -> bool {
        self.published.contains_key(&commit)
    }

    fn run_began_at(&self, commit: Oid) -> Option<String> {
        self.published.get(&commit).cloned().flatten()
    }
}
