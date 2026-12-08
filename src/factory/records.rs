//! The factory's records in its store: the repositories it serves, the
//! commits and comments it has seen, its runs, its ticket state, the stop
//! requests, the notices it has told and the running dispatcher.
//!
//! Every writer is one transaction. Text times are RFC 3339 in UTC with nine
//! fractional digits, so that they sort as text and keep the clock's full
//! precision; stop requests keep integer nanoseconds since the Unix epoch.
//! Times are parameters: nothing here reads the system clock. A store whose
//! `dispatcher` migration is not recorded reads as empty.

use std::collections::{HashMap, HashSet};

use git2::Oid;
use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};
use time::{OffsetDateTime, UtcOffset, format_description::well_known::Rfc3339};

use super::RepositoryUrl;
use super::approval::FactoryRecords;
use super::store::{DISPATCHER_MIGRATION, FactoryStore, FactoryStoreError, migrated};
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
        let at = stamp(at)?;
        let transaction = self.write_transaction()?;
        let sequence = next_sequence(&transaction)?;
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
        let id = transaction.last_insert_rowid();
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

    /// The latest run of `agent` on `ticket`, by its place in the order.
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
                "SELECT id, worker, began_at, began_sequence, ended_at, result FROM runs
                 WHERE source = ?1 AND ticket = ?2 AND agent = ?3
                 ORDER BY began_sequence DESC, id DESC LIMIT 1",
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
        let row = self
            .connection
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
        let worker_since = state.worker_since.map(stamp).transpose()?;
        let transaction = self.write_transaction()?;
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
