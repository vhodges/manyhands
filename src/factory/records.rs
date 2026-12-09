//! The factory's records in its store: the repositories it serves, the
//! commits and comments it has seen, its runs, its ticket state, the stop
//! requests, the notices it has told and the running dispatcher.
//!
//! Every writer is one transaction. Text times are RFC 3339 in UTC with nine
//! fractional digits, so that they sort as text and keep the clock's full
//! precision; stop requests keep integer nanoseconds since the Unix epoch.
//! Times are parameters: nothing here reads the system clock. A store whose
//! `dispatcher` migration is not recorded reads as empty.

use std::collections::{BTreeMap, HashMap, HashSet};

use git2::Oid;
use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};
use time::{OffsetDateTime, UtcOffset, format_description::well_known::Rfc3339};

use super::RepositoryUrl;
use super::approval::FactoryRecords;
use super::guard::GuardPass;
use super::store::{
    DISPATCHER_MIGRATION, FactoryStore, FactoryStoreError, RUNS_MIGRATION, migrated,
};
use crate::canonical::ItemId;
use crate::repository::{ProcessProbe, RequestId};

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

/// The kind of a run (K-6): a worker's run on the host, or the letting go of a
/// ticket a free worker holds (K-9), which reaches no host.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunKind {
    Run,
    Release,
}

impl RunKind {
    pub const ALL: [Self; 2] = [Self::Run, Self::Release];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Run => "run",
            Self::Release => "release",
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
    LettingGo,
    Ended,
}

impl RunStep {
    pub const ALL: [Self; 11] = [
        Self::Holding,
        Self::Started,
        Self::Running,
        Self::Returned,
        Self::Passed,
        Self::Refused,
        Self::Integrated,
        Self::Parked,
        Self::Published,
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
/// the host's reason, a code from a closed list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunEnded {
    Exited(i32),
    Failed(String),
    Interrupted,
    NotStarted,
}

impl RunEnded {
    /// The text the store keeps: `exited:<status>`, `failed:<reason>`,
    /// `interrupted` or `not_started`.
    pub fn to_text(&self) -> String {
        match self {
            Self::Exited(status) => format!("exited:{status}"),
            Self::Failed(reason) => format!("failed:{reason}"),
            Self::Interrupted => "interrupted".to_owned(),
            Self::NotStarted => "not_started".to_owned(),
        }
    }

    fn parse(text: &str) -> Result<Self, FactoryStoreError> {
        let corrupt = || FactoryStoreError::Corrupt(format!("the run end {text:?}"));
        match text {
            "interrupted" => Ok(Self::Interrupted),
            "not_started" => Ok(Self::NotStarted),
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

/// What a run came to, from the closed list of K-6; `runs.result` mirrors it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunOutcome {
    Published,
    NoChange,
    Refused,
    Parked,
    Released,
}

impl RunOutcome {
    pub const ALL: [Self; 5] = [
        Self::Published,
        Self::NoChange,
        Self::Refused,
        Self::Parked,
        Self::Released,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Published => "published",
            Self::NoChange => "no_change",
            Self::Refused => "refused",
            Self::Parked => "parked",
            Self::Released => "released",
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
}

impl OwedKind {
    pub const ALL: [Self; 3] = [Self::Sync, Self::WorkerRecord, Self::BringIn];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Sync => "sync",
            Self::WorkerRecord => "worker_record",
            Self::BringIn => "bring_in",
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

    /// Starts a run of `agent` for `worker` on `ticket` (K-6): writes the run,
    /// holds the ticket for the worker (a `release` run holds nothing new: the
    /// worker holds it already) and gives the run its first step, `holding`
    /// for a `run` and `letting_go` for a `release`; one transaction. A worker
    /// that holds the ticket already keeps the time it took it.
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
        if !self.has_runs()? {
            return Ok(Vec::new());
        }
        let mut statement = self.connection.prepare(&format!(
            "SELECT p.run, r.source, r.ticket, r.agent, r.worker, r.began_at, p.kind, p.step,
                    p.ended, p.outcome, p.window_began, p.window_ended, p.pack_owed, p.given,
                    p.pass, p.updated_at
             FROM run_progress p JOIN runs r ON r.id = p.run {condition} ORDER BY p.run"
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

    /// The tickets whose state holds a flag or a park, with that state, by
    /// source and ticket (K-14: every one is told once).
    pub fn marked_tickets(
        &self,
    ) -> Result<Vec<(RepositoryUrl, ItemId, TicketStateRecord)>, FactoryStoreError> {
        if !self.has_dispatcher()? {
            return Ok(Vec::new());
        }
        let mut statement = self.connection.prepare(
            "SELECT source, ticket FROM ticket_state
             WHERE flagged IS NOT NULL OR parked IS NOT NULL ORDER BY source, ticket",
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

    /// Whether a run of `worker` is not ended (its step is not `ended`).
    pub fn worker_has_unended_run(&self, worker: &str) -> Result<bool, FactoryStoreError> {
        if !self.has_runs()? {
            return Ok(false);
        }
        Ok(self.connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM run_progress p JOIN runs r ON r.id = p.run
                           WHERE r.worker = ?1 AND p.step <> 'ended')",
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
    /// in the order: a run that ended `exited`, `interrupted`,
    /// `failed:harness_failed` or `failed:pack_failed`, or one from before the
    /// `runs` migration. A run that ended `not_started`, one that failed to
    /// prepare (`prepare_failed`), to be this run's (`not_this_run`) or to
    /// start, and one whose end is not set are not, so none moves the
    /// factory conditions' baseline (K-6, ruling 5-1). The end is read, not
    /// the step: a run at `returned` has reached the host.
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
                            OR run_progress.ended IN ('interrupted', 'failed:harness_failed',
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

    /// The reason `subject` was told with, if it was.
    pub fn told(&self, subject: &str) -> Result<Option<String>, FactoryStoreError> {
        if !self.has_dispatcher()? {
            return Ok(None);
        }
        Ok(self
            .connection
            .query_row(
                "SELECT reason FROM notices_told WHERE subject = ?1",
                params![subject],
                |row| row.get(0),
            )
            .optional()?)
    }

    /// Records that `subject` was told with `reason`, replacing an earlier
    /// telling.
    pub fn tell(
        &self,
        subject: &str,
        reason: &str,
        at: OffsetDateTime,
    ) -> Result<(), FactoryStoreError> {
        let at = stamp(at)?;
        let transaction = self.write_transaction()?;
        transaction.execute(
            "INSERT OR REPLACE INTO notices_told (subject, reason, told_at) VALUES (?1, ?2, ?3)",
            params![subject, reason, at],
        )?;
        transaction.commit()?;
        Ok(())
    }

    /// Forgets that `subject` was told; nothing happens if it was not.
    pub fn untell(&self, subject: &str) -> Result<(), FactoryStoreError> {
        let transaction = self.write_transaction()?;
        transaction.execute(
            "DELETE FROM notices_told WHERE subject = ?1",
            params![subject],
        )?;
        transaction.commit()?;
        Ok(())
    }

    /// Every subject told, with its reason, by subject.
    pub fn told_all(&self) -> Result<Vec<(String, String)>, FactoryStoreError> {
        if !self.has_dispatcher()? {
            return Ok(Vec::new());
        }
        let mut statement = self
            .connection
            .prepare("SELECT subject, reason FROM notices_told ORDER BY subject")?;
        let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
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
