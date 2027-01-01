//! The factory's own store: one approved version per definition file.

use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;
use std::time::Duration;

use rusqlite::{
    Connection, OpenFlags, OptionalExtension, Transaction, TransactionBehavior, params,
};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

use super::{
    ApprovedCoverage, DefinitionDigest, DefinitionFile, RepositoryUrl, WORKFLOW_PATH,
    parse_workflow, unified_diff,
};

/// The file in the factory directory that holds the store.
const STORE_FILE: &str = "store.sqlite3";

/// How long a connection waits for another process's lock, as the registry's.
const BUSY_TIMEOUT: Duration = Duration::from_secs(5);

/// The migration that creates `definition_approvals`.
const APPROVALS_MIGRATION: &str = "definition_approvals";

/// The migration that creates the dispatcher's tables.
pub(super) const DISPATCHER_MIGRATION: &str = "dispatcher";

/// The migration that creates the runs' progress and owed writes (Cycle 06b).
pub(super) const RUNS_MIGRATION: &str = "runs";

/// The migration that adds the rails, the notices per recipient and the clear
/// requests (Cycle 06c).
pub(super) const RAILS_MIGRATION: &str = "rails";

/// The migration that adds the runnable set the dispatcher recorded at its
/// start.
pub(super) const HARNESSES_MIGRATION: &str = "harnesses";

/// The migration that adds the harnesses whose login their provider refused.
pub(super) const LOGIN_REFUSALS_MIGRATION: &str = "login_refusals";

/// What can go wrong with the store.
#[derive(Debug)]
pub enum FactoryStoreError {
    Io(std::io::Error),
    Sqlite(rusqlite::Error),
    /// A row holds a value the store never writes.
    Corrupt(String),
    /// Git could not make the diff of a waiting file.
    Diff(git2::Error),
    /// A row no longer holds what an approval expected; nothing was written.
    Conflict {
        path: String,
    },
}

impl FactoryStoreError {
    /// What could not be done, in a phrase an operator reads: no database or
    /// file system text.
    pub(crate) fn describe(&self) -> &'static str {
        match self {
            Self::Io(_) => "the factory's store file cannot be read or written",
            Self::Sqlite(_) => "the factory's store cannot be read or written",
            Self::Corrupt(_) => "the factory's store holds something it cannot read",
            Self::Diff(_) => "the change of a waiting file cannot be worked out",
            Self::Conflict { .. } => "a file changed in the factory's store since it was read",
        }
    }
}

impl fmt::Display for FactoryStoreError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(formatter, "factory store file: {error}"),
            Self::Sqlite(error) => write!(formatter, "factory store: {error}"),
            Self::Corrupt(what) => write!(formatter, "factory store holds {what}"),
            Self::Diff(error) => write!(formatter, "factory store: diff: {error}"),
            Self::Conflict { path } => {
                write!(formatter, "factory store: {path} changed since it was read")
            }
        }
    }
}

impl std::error::Error for FactoryStoreError {}

impl From<std::io::Error> for FactoryStoreError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<git2::Error> for FactoryStoreError {
    fn from(error: git2::Error) -> Self {
        Self::Diff(error)
    }
}

impl From<rusqlite::Error> for FactoryStoreError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Sqlite(error)
    }
}

/// How an approval came about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApprovedBy {
    /// The factory's own write approved it.
    Write,
    /// The owner approved it.
    Approve,
}

impl ApprovedBy {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Write => "write",
            Self::Approve => "approve",
        }
    }
}

/// The approved version of one file of one source, or an approved removal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Approval {
    pub digest: DefinitionDigest,
    pub content: Vec<u8>,
    pub at: OffsetDateTime,
    pub by: ApprovedBy,
    /// Whether the approval is of the file's removal: `digest` is then the
    /// removal's token and `content` is empty.
    pub removed: bool,
}

/// What an approval expects the file's row to hold when it is written, so
/// that an approval reviewed against one stored version cannot overwrite a
/// concurrent change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PriorState {
    /// No row.
    Absent,
    /// A row of an approved file with this digest.
    Approved(DefinitionDigest),
    /// A row of an approved removal with this token.
    Removed(DefinitionDigest),
}

/// One approval to write: the file's approved version, or its removal. Each
/// carries the row it expects to replace ([`PriorState`]).
#[derive(Clone, Debug)]
pub struct ApprovalEntry<'a> {
    source: &'a RepositoryUrl,
    path: &'a str,
    digest: DefinitionDigest,
    content: &'a [u8],
    reviewed: DefinitionDigest,
    by: ApprovedBy,
    at: OffsetDateTime,
    removed: bool,
    expected: PriorState,
}

impl<'a> ApprovalEntry<'a> {
    /// The approval of `content`; its digest is the BLAKE3 hash of it, and
    /// `reviewed` is the digest of the content that was reviewed: the approval
    /// is a conflict when `content` is not that.
    pub fn file(
        source: &'a RepositoryUrl,
        path: &'a str,
        content: &'a [u8],
        reviewed: DefinitionDigest,
        expected: PriorState,
        by: ApprovedBy,
        at: OffsetDateTime,
    ) -> Self {
        Self {
            source,
            path,
            digest: DefinitionDigest::of(content),
            content,
            reviewed,
            by,
            at,
            removed: false,
            expected,
        }
    }

    /// The approval of the removal of a file whose approved digest is
    /// `approved`: the removal's token as digest, no content. It expects the
    /// row to still hold that approved digest.
    pub fn removal(
        source: &'a RepositoryUrl,
        path: &'a str,
        approved: &DefinitionDigest,
        by: ApprovedBy,
        at: OffsetDateTime,
    ) -> Self {
        Self {
            source,
            path,
            digest: DefinitionDigest::removal(source, path, approved),
            content: &[],
            reviewed: DefinitionDigest::removal(source, path, approved),
            by,
            at,
            removed: true,
            expected: PriorState::Approved(*approved),
        }
    }
}

/// How a waiting file differs from its approval.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WaitingChange {
    /// The file has no approved version (or its removal is approved).
    Added,
    /// The file differs from its approved version.
    Changed,
    /// The approved `workflow.toml` is absent at the tip.
    Removed,
}

impl WaitingChange {
    /// The published snake-case text.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Added => "added",
            Self::Changed => "changed",
            Self::Removed => "removed",
        }
    }
}

/// Why `factory approve` did not read a registration's published tip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnreadReason {
    /// It has no published primary, or no tracking ref for it.
    NoPublishedPrimary,
    /// It has no URL to key approvals by.
    NoUrl,
    /// Its setup is still pending, so it has no configuration.
    SetupPending,
    /// Its set or configuration could not be read.
    Unreadable,
}

impl UnreadReason {
    /// Every reason, in the order the contract lists them.
    pub const ALL: [UnreadReason; 4] = [
        Self::NoPublishedPrimary,
        Self::NoUrl,
        Self::SetupPending,
        Self::Unreadable,
    ];

    /// The published snake-case text.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NoPublishedPrimary => "no_published_primary",
            Self::NoUrl => "no_url",
            Self::SetupPending => "setup_pending",
            Self::Unreadable => "unreadable",
        }
    }
}

/// One file waiting for approval at a tip. For a removal, `digest` is the
/// removal's token and `diff` runs to empty.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WaitingFile {
    pub source: RepositoryUrl,
    pub path: String,
    pub digest: DefinitionDigest,
    pub approved: Option<DefinitionDigest>,
    pub change: WaitingChange,
    pub diff: String,
    /// The row the file was read against, which approving it expects to
    /// replace.
    pub prior: PriorState,
}

/// The factory's store over `<dir>/store.sqlite3`.
pub struct FactoryStore {
    pub(super) connection: Connection,
}

impl FactoryStore {
    /// The store of `dir`, or `None` when the directory or its
    /// `store.sqlite3` is absent. Creates nothing and migrates nothing: a
    /// store without the approvals table holds no approvals.
    pub fn open_existing(dir: &Path) -> Result<Option<FactoryStore>, FactoryStoreError> {
        let path = dir.join(STORE_FILE);
        match std::fs::metadata(&path) {
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            // A parent that is a file, say: the store is not there.
            Err(error) if error.kind() == std::io::ErrorKind::NotADirectory => return Ok(None),
            Err(error) => return Err(error.into()),
        }
        let connection = Connection::open_with_flags(
            &path,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        connection.busy_timeout(BUSY_TIMEOUT)?;
        Ok(Some(FactoryStore { connection }))
    }

    /// The store of `dir`, created with mode 0600 when absent and migrated.
    /// Fails when the directory does not exist.
    pub fn open_or_create(dir: &Path) -> Result<FactoryStore, FactoryStoreError> {
        if !dir.is_dir() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                format!("{} is not a directory", dir.display()),
            )
            .into());
        }
        let path = dir.join(STORE_FILE);
        // The file exists, private, before SQLite opens it: its `-wal` and
        // `-shm` files copy the mode (R-35). An existing file is accepted as
        // it is.
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        match options.open(&path) {
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error.into()),
        }
        let mut connection = Connection::open(&path)?;
        connection.busy_timeout(BUSY_TIMEOUT)?;
        connection.pragma_update(None, "journal_mode", "WAL")?;
        migrate(&mut connection)?;
        Ok(FactoryStore { connection })
    }

    /// The approved version of `path` of `source`, if any.
    pub fn approved(
        &self,
        source: &RepositoryUrl,
        path: &str,
    ) -> Result<Option<Approval>, FactoryStoreError> {
        if !self.has_approvals()? {
            return Ok(None);
        }
        let row = self
            .connection
            .query_row(
                "SELECT digest, content, approved_at, approved_by, removed
                 FROM definition_approvals WHERE source = ?1 AND path = ?2",
                params![source.as_str(), path],
                |row| Row::read(row, 0),
            )
            .optional()?;
        row.map(Row::into_approval).transpose()
    }

    /// Approves `content` as the one version of `path` of `source`, replacing
    /// its row when the row holds `expected`; its digest is that of `content`,
    /// which must be the `reviewed` digest.
    #[allow(clippy::too_many_arguments)]
    pub fn approve(
        &self,
        source: &RepositoryUrl,
        path: &str,
        content: &[u8],
        reviewed: DefinitionDigest,
        expected: PriorState,
        by: ApprovedBy,
        at: OffsetDateTime,
    ) -> Result<(), FactoryStoreError> {
        self.approve_all(&[ApprovalEntry::file(
            source, path, content, reviewed, expected, by, at,
        )])
    }

    /// Approves every entry in one transaction: all are written or none.
    /// Each entry's expected row is checked inside the transaction, in order,
    /// against the rows as the earlier entries leave them; a mismatch is
    /// [`FactoryStoreError::Conflict`] and writes nothing. A store without
    /// the approvals table has none to write to and fails.
    pub fn approve_all(&self, entries: &[ApprovalEntry<'_>]) -> Result<(), FactoryStoreError> {
        let transaction =
            Transaction::new_unchecked(&self.connection, TransactionBehavior::Immediate)?;
        for entry in entries {
            // The bytes are not the ones that were reviewed: the file moved
            // after the review.
            if !entry.removed && entry.digest != entry.reviewed {
                return Err(FactoryStoreError::Conflict {
                    path: entry.path.to_owned(),
                });
            }
            let held = transaction
                .query_row(
                    "SELECT digest, removed FROM definition_approvals
                     WHERE source = ?1 AND path = ?2",
                    params![entry.source.as_str(), entry.path],
                    |row| Ok((row.get::<_, String>(0)?, row.get::<_, bool>(1)?)),
                )
                .optional()?;
            let matches = match (entry.expected, &held) {
                (PriorState::Absent, None) => true,
                (PriorState::Approved(digest), Some((text, false)))
                | (PriorState::Removed(digest), Some((text, true))) => *text == digest.to_hex(),
                _ => false,
            };
            if !matches {
                // Dropping the transaction rolls every earlier entry back.
                return Err(FactoryStoreError::Conflict {
                    path: entry.path.to_owned(),
                });
            }
            transaction.execute(
                "INSERT OR REPLACE INTO definition_approvals
                    (source, path, digest, content, approved_at, approved_by, removed)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    entry.source.as_str(),
                    entry.path,
                    entry.digest.to_hex(),
                    entry.content,
                    entry
                        .at
                        .format(&Rfc3339)
                        .map_err(|error| FactoryStoreError::Corrupt(error.to_string()))?,
                    entry.by.as_str(),
                    entry.removed,
                ],
            )?;
        }
        transaction.commit()?;
        Ok(())
    }

    /// Whether any row, of any source and path, holds `digest`: an approved
    /// file's digest or an approved removal's token.
    pub fn holds_digest(&self, digest: &DefinitionDigest) -> Result<bool, FactoryStoreError> {
        if !self.has_approvals()? {
            return Ok(false);
        }
        Ok(self.connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM definition_approvals WHERE digest = ?1)",
            params![digest.to_hex()],
            |row| row.get(0),
        )?)
    }

    fn has_approvals(&self) -> Result<bool, FactoryStoreError> {
        Ok(self.connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master
                           WHERE type = 'table' AND name = 'definition_approvals')",
            [],
            |row| row.get(0),
        )?)
    }

    /// Every approval of `source`, by path.
    fn rows_of(
        &self,
        source: &RepositoryUrl,
    ) -> Result<BTreeMap<String, Approval>, FactoryStoreError> {
        let mut rows = BTreeMap::new();
        if !self.has_approvals()? {
            return Ok(rows);
        }
        let mut statement = self.connection.prepare(
            "SELECT path, digest, content, approved_at, approved_by, removed
             FROM definition_approvals WHERE source = ?1",
        )?;
        let found = statement.query_map(params![source.as_str()], |row| {
            Ok((row.get::<_, String>(0)?, Row::read(row, 1)?))
        })?;
        for row in found {
            let (path, row) = row?;
            rows.insert(path, row.into_approval()?);
        }
        Ok(rows)
    }
}

/// One `definition_approvals` row as read, before its text is checked.
struct Row {
    digest: String,
    content: Vec<u8>,
    at: String,
    by: String,
    removed: bool,
}

impl Row {
    fn read(row: &rusqlite::Row<'_>, first: usize) -> rusqlite::Result<Row> {
        Ok(Row {
            digest: row.get(first)?,
            content: row.get(first + 1)?,
            at: row.get(first + 2)?,
            by: row.get(first + 3)?,
            removed: row.get(first + 4)?,
        })
    }

    fn into_approval(self) -> Result<Approval, FactoryStoreError> {
        let digest = DefinitionDigest::from_hex(&self.digest)
            .ok_or_else(|| FactoryStoreError::Corrupt(format!("the digest {:?}", self.digest)))?;
        if !self.removed && DefinitionDigest::of(&self.content) != digest {
            return Err(FactoryStoreError::Corrupt(format!(
                "the digest {:?}, which is not that of its content",
                self.digest
            )));
        }
        let at = OffsetDateTime::parse(&self.at, &Rfc3339)
            .map_err(|_| FactoryStoreError::Corrupt(format!("the time {:?}", self.at)))?;
        let by = match self.by.as_str() {
            "write" => ApprovedBy::Write,
            "approve" => ApprovedBy::Approve,
            other => {
                return Err(FactoryStoreError::Corrupt(format!(
                    "the approver {other:?}"
                )));
            }
        };
        Ok(Approval {
            digest,
            content: self.content,
            at,
            by,
            removed: self.removed,
        })
    }
}

/// Whether the migration `name` is recorded.
pub(super) fn migrated(connection: &Connection, name: &str) -> Result<bool, FactoryStoreError> {
    let table: bool = connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master
                       WHERE type = 'table' AND name = 'store_migrations')",
        [],
        |row| row.get(0),
    )?;
    if !table {
        return Ok(false);
    }
    Ok(connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM store_migrations WHERE name = ?1)",
        params![name],
        |row| row.get(0),
    )?)
}

/// The SQL of the `definition_approvals` migration, with its own record.
const APPROVALS_SQL: &str = "CREATE TABLE IF NOT EXISTS store_migrations (name TEXT PRIMARY KEY);
             CREATE TABLE definition_approvals (
               source TEXT NOT NULL,
               path TEXT NOT NULL,
               digest TEXT NOT NULL,
               content BLOB NOT NULL,
               approved_at TEXT NOT NULL,
               approved_by TEXT NOT NULL CHECK (approved_by IN ('write', 'approve')),
               removed INTEGER NOT NULL DEFAULT 0 CHECK (removed IN (0, 1)),
               PRIMARY KEY (source, path)
             );
             INSERT INTO store_migrations (name) VALUES ('definition_approvals');";

/// The SQL of the `dispatcher` migration (Cycle 06), with its own record.
pub(super) const DISPATCHER_SQL: &str = "CREATE TABLE factory_sequence (id INTEGER PRIMARY KEY CHECK (id = 1), value INTEGER NOT NULL);
             INSERT INTO factory_sequence (id, value) VALUES (1, 0);
             CREATE TABLE factory_repositories (
               source TEXT PRIMARY KEY, name TEXT NOT NULL, root TEXT NOT NULL,
               registered_at TEXT NOT NULL, set_up_at TEXT, baseline INTEGER,
               ci_confirmed_at TEXT, ci_confirmed_by TEXT);
             CREATE TABLE seen_commits (source TEXT NOT NULL, oid TEXT NOT NULL, sequence INTEGER NOT NULL,
               PRIMARY KEY (source, oid));
             CREATE TABLE seen_tips (source TEXT NOT NULL, ref TEXT NOT NULL, oid TEXT NOT NULL,
               PRIMARY KEY (source, ref));
             CREATE TABLE seen_comments (source TEXT NOT NULL, ticket TEXT NOT NULL, comment TEXT NOT NULL,
               sequence INTEGER NOT NULL, PRIMARY KEY (source, ticket, comment));
             CREATE TABLE ticket_events (id INTEGER PRIMARY KEY, source TEXT NOT NULL, ticket TEXT NOT NULL,
               kind TEXT NOT NULL CHECK (kind IN ('comment', 'change')), subject TEXT NOT NULL,
               sequence INTEGER NOT NULL);
             CREATE TABLE runs (id INTEGER PRIMARY KEY, source TEXT NOT NULL, ticket TEXT NOT NULL,
               agent TEXT NOT NULL, worker TEXT NOT NULL, began_at TEXT NOT NULL, began_sequence INTEGER NOT NULL,
               ended_at TEXT, result TEXT);
             CREATE TABLE published_commits (source TEXT NOT NULL, oid TEXT NOT NULL, run INTEGER,
               began TEXT, began_conflict INTEGER NOT NULL DEFAULT 0 CHECK (began_conflict IN (0, 1)),
               PRIMARY KEY (source, oid));
             CREATE TABLE published_comments (source TEXT NOT NULL, ticket TEXT NOT NULL, comment TEXT NOT NULL,
               run INTEGER, PRIMARY KEY (source, ticket, comment));
             CREATE TABLE ticket_state (source TEXT NOT NULL, ticket TEXT NOT NULL, worker TEXT,
               worker_since TEXT, flagged TEXT, parked TEXT, stuck TEXT, PRIMARY KEY (source, ticket));
             CREATE TABLE control_requests (id INTEGER PRIMARY KEY,
               kind TEXT NOT NULL CHECK (kind IN ('stop', 'stop_now')), requested_at INTEGER NOT NULL, taken_at INTEGER);
             CREATE TABLE notices_told (subject TEXT PRIMARY KEY, reason TEXT NOT NULL, told_at TEXT NOT NULL);
             CREATE TABLE dispatcher_state (id INTEGER PRIMARY KEY CHECK (id = 1), pid INTEGER NOT NULL,
               started_at TEXT NOT NULL, heartbeat_at TEXT NOT NULL, stopped_at TEXT, stop_reason TEXT);
             CREATE TABLE repository_polls (source TEXT PRIMARY KEY, polled_at TEXT NOT NULL, code TEXT NOT NULL);
             CREATE TABLE pending_polls (source TEXT PRIMARY KEY, request_id TEXT NOT NULL, started_at TEXT NOT NULL);
             INSERT INTO store_migrations (name) VALUES ('dispatcher');";

/// The SQL of the `runs` migration (Cycle 06b, R-6): a run's progress and the
/// writes it owes, in tables of their own so that Cycle 06's rows stay as they
/// were. `ended` is `exited:<status>`, `failed:<reason>`, `interrupted` or
/// `not_started`; `given` is a JSON object of full ref name to object ID and
/// `pass` the persisted guard pass; an owed write's `arguments` are JSON.
pub(super) const RUNS_SQL: &str = "CREATE TABLE run_progress (
               run INTEGER PRIMARY KEY,
               kind TEXT NOT NULL CHECK (kind IN ('run', 'release')),
               step TEXT NOT NULL CHECK (step IN ('holding', 'started', 'running', 'returned', 'passed',
                 'refused', 'integrated', 'parked', 'published', 'letting_go', 'ended')),
               ended TEXT,
               outcome TEXT CHECK (outcome IS NULL OR outcome IN
                 ('published', 'no_change', 'refused', 'parked', 'released')),
               window_began TEXT,
               pack_owed INTEGER NOT NULL DEFAULT 0 CHECK (pack_owed IN (0, 1)),
               window_ended TEXT,
               given TEXT,
               pass TEXT,
               updated_at TEXT NOT NULL);
             CREATE TABLE run_owed (
               run INTEGER NOT NULL,
               seq INTEGER NOT NULL,
               kind TEXT NOT NULL CHECK (kind IN ('sync', 'worker_record', 'bring_in')),
               id TEXT NOT NULL,
               arguments TEXT NOT NULL,
               paid_at TEXT,
               PRIMARY KEY (run, seq));
             INSERT INTO store_migrations (name) VALUES ('runs');";

/// The SQL of the `rails` migration (Cycle 06c, K-3), in its one transaction.
/// It rebuilds the three tables whose CHECKs or keys change, copying every row
/// (the store has no foreign keys): `run_progress` gains the run kind `clear`,
/// the steps `acting` and `clearing`, the outcome `cleared` and the columns
/// `action`, `ending` and `reached_host`, which is 1 for an ended run whose end
/// reached the host as `RunEnded::reached_host` counts it (so not for
/// `failed:harness_failed`, which Cycle 06b's ruling 5-1 counted, since the
/// owner's ruling of 2026-12-11) and for an unended run at `running` or a later
/// step (R-35); `run_owed` gains the kind `close`; and
/// `notices_told` gains the recipient, which every old row has as `operator`.
/// It adds the notice outbox and attempts, the workers' backoffs, the clear
/// requests, the ticket's counting mark and the operator's resolutions of parks.
const RAILS_SQL: &str = "CREATE TABLE run_progress_rails (
               run INTEGER PRIMARY KEY,
               kind TEXT NOT NULL CHECK (kind IN ('run', 'release', 'clear')),
               step TEXT NOT NULL CHECK (step IN ('holding', 'started', 'running', 'returned', 'passed',
                 'refused', 'integrated', 'parked', 'published', 'acting', 'clearing', 'letting_go', 'ended')),
               ended TEXT,
               outcome TEXT CHECK (outcome IS NULL OR outcome IN
                 ('published', 'no_change', 'refused', 'parked', 'released', 'cleared')),
               window_began TEXT,
               pack_owed INTEGER NOT NULL DEFAULT 0 CHECK (pack_owed IN (0, 1)),
               window_ended TEXT,
               given TEXT,
               pass TEXT,
               updated_at TEXT NOT NULL,
               action TEXT,
               ending TEXT CHECK (ending IS NULL OR ending IN ('timed_out', 'stopped')),
               reached_host INTEGER NOT NULL DEFAULT 0 CHECK (reached_host IN (0, 1)));
             INSERT INTO run_progress_rails
               (run, kind, step, ended, outcome, window_began, pack_owed, window_ended, given, pass,
                updated_at, action, ending, reached_host)
             SELECT run, kind, step, ended, outcome, window_began, pack_owed, window_ended, given, pass,
                    updated_at, NULL, NULL,
                    CASE
                      WHEN ended LIKE 'exited:%'
                        OR ended IN ('interrupted', 'failed:pack_failed') THEN 1
                      WHEN ended IS NULL
                        AND step IN ('running', 'returned', 'passed', 'refused', 'integrated', 'parked',
                                     'published', 'letting_go', 'ended') THEN 1
                      ELSE 0
                    END
             FROM run_progress;
             DROP TABLE run_progress;
             ALTER TABLE run_progress_rails RENAME TO run_progress;
             CREATE TABLE run_owed_rails (
               run INTEGER NOT NULL,
               seq INTEGER NOT NULL,
               kind TEXT NOT NULL CHECK (kind IN ('sync', 'worker_record', 'bring_in', 'close')),
               id TEXT NOT NULL,
               arguments TEXT NOT NULL,
               paid_at TEXT,
               PRIMARY KEY (run, seq));
             INSERT INTO run_owed_rails (run, seq, kind, id, arguments, paid_at)
               SELECT run, seq, kind, id, arguments, paid_at FROM run_owed;
             DROP TABLE run_owed;
             ALTER TABLE run_owed_rails RENAME TO run_owed;
             CREATE TABLE notices_told_rails (
               subject TEXT NOT NULL,
               recipient TEXT NOT NULL DEFAULT 'operator',
               reason TEXT NOT NULL,
               told_at TEXT NOT NULL,
               PRIMARY KEY (subject, recipient));
             INSERT INTO notices_told_rails (subject, recipient, reason, told_at)
               SELECT subject, 'operator', reason, told_at FROM notices_told;
             DROP TABLE notices_told;
             ALTER TABLE notices_told_rails RENAME TO notices_told;
             CREATE TABLE notice_outbox (
               subject TEXT PRIMARY KEY,
               source TEXT NOT NULL,
               ticket TEXT NOT NULL,
               audience TEXT NOT NULL CHECK (audience IN ('operator', 'person', 'person_and_operator')),
               reason TEXT NOT NULL,
               detail TEXT,
               created_at TEXT NOT NULL);
             CREATE TABLE notice_attempts (
               subject TEXT NOT NULL,
               recipient TEXT NOT NULL,
               last_attempt_at TEXT NOT NULL,
               failed INTEGER NOT NULL CHECK (failed IN (0, 1)),
               PRIMARY KEY (subject, recipient));
             CREATE TABLE worker_backoffs (
               worker TEXT PRIMARY KEY,
               reason TEXT NOT NULL,
               since TEXT NOT NULL,
               until TEXT NOT NULL);
             CREATE TABLE clear_requests (
               id INTEGER PRIMARY KEY,
               ticket TEXT NOT NULL,
               listed TEXT NOT NULL,
               requested_at TEXT NOT NULL,
               taken_at TEXT,
               result TEXT);
             CREATE TABLE ticket_counts (
               source TEXT NOT NULL,
               ticket TEXT NOT NULL,
               counted_after INTEGER NOT NULL,
               PRIMARY KEY (source, ticket));
             CREATE TABLE park_resolutions (
               source TEXT NOT NULL,
               ticket TEXT NOT NULL,
               run INTEGER NOT NULL,
               tip TEXT NOT NULL,
               resolved_at TEXT NOT NULL,
               PRIMARY KEY (source, ticket, run));
             INSERT INTO store_migrations (name) VALUES ('rails');";

/// The SQL of the `harnesses` migration: the harnesses the running dispatcher
/// judged runnable, one row of names joined by newlines. No row means none was
/// recorded.
const HARNESSES_SQL: &str = "CREATE TABLE dispatcher_harnesses (
               id INTEGER PRIMARY KEY CHECK (id = 1),
               names TEXT NOT NULL);
             INSERT INTO store_migrations (name) VALUES ('harnesses');";

/// The SQL of the `login_refusals` migration: a harness is in the table from
/// the run whose end its provider's refusal of the login was, until
/// `factory login` or `factory resume` lifts it.
const LOGIN_REFUSALS_SQL: &str = "CREATE TABLE login_refusals (
               harness TEXT PRIMARY KEY,
               worker TEXT NOT NULL,
               run INTEGER NOT NULL,
               since TEXT NOT NULL);
             INSERT INTO store_migrations (name) VALUES ('login_refusals');";

/// The migrations in the order they apply (R-2). Each one's SQL records it.
const MIGRATIONS: [(&str, &str); 6] = [
    (APPROVALS_MIGRATION, APPROVALS_SQL),
    (DISPATCHER_MIGRATION, DISPATCHER_SQL),
    (RUNS_MIGRATION, RUNS_SQL),
    (RAILS_MIGRATION, RAILS_SQL),
    (HARNESSES_MIGRATION, HARNESSES_SQL),
    (LOGIN_REFUSALS_MIGRATION, LOGIN_REFUSALS_SQL),
];

/// Creates what is missing, one migration at a time: check, then take the
/// write lock, check again, create, as the registry does.
fn migrate(connection: &mut Connection) -> Result<(), FactoryStoreError> {
    for (name, sql) in MIGRATIONS {
        if migrated(connection, name)? {
            continue;
        }
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if !migrated(&transaction, name)? {
            transaction.execute_batch(sql)?;
        }
        transaction.commit()?;
    }
    Ok(())
}

/// The files of `source` that wait for approval at a tip holding `files`: each
/// present file whose digest differs from its approval or that has none, in the
/// order of `files`, then the approved `workflow.toml` the tip no longer holds,
/// as a removal (decision 13). An absent agent file never waits; an approved
/// removal keeps an absent file from waiting, and the file present again waits
/// as added. A file with no digest (one that could not be read) cannot be
/// approved and is not listed. No store means every present file waits.
pub fn waiting(
    store: Option<&FactoryStore>,
    source: &RepositoryUrl,
    files: &[DefinitionFile],
) -> Result<Vec<WaitingFile>, FactoryStoreError> {
    let approvals = match store {
        Some(store) => store.rows_of(source)?,
        None => BTreeMap::new(),
    };
    let mut waiting = Vec::new();
    for file in files {
        let (Some(bytes), Some(digest)) = (&file.bytes, file.digest) else {
            continue;
        };
        let (change, approved, old, prior): (_, _, &[u8], _) = match approvals.get(&file.path) {
            Some(approval) if !approval.removed && approval.digest == digest => continue,
            Some(approval) if !approval.removed => (
                WaitingChange::Changed,
                Some(approval.digest),
                &approval.content,
                PriorState::Approved(approval.digest),
            ),
            Some(approval) => (
                WaitingChange::Added,
                None,
                &[],
                PriorState::Removed(approval.digest),
            ),
            None => (WaitingChange::Added, None, &[], PriorState::Absent),
        };
        waiting.push(WaitingFile {
            source: source.clone(),
            path: file.path.clone(),
            digest,
            approved,
            change,
            diff: unified_diff(&file.path, old, bytes)?,
            prior,
        });
    }
    if let Some(approval) = approvals
        .get(WORKFLOW_PATH)
        .filter(|approval| !approval.removed)
        && !files.iter().any(|file| file.path == WORKFLOW_PATH)
    {
        waiting.push(WaitingFile {
            source: source.clone(),
            path: WORKFLOW_PATH.to_owned(),
            digest: DefinitionDigest::removal(source, WORKFLOW_PATH, &approval.digest),
            approved: Some(approval.digest),
            change: WaitingChange::Removed,
            diff: unified_diff(WORKFLOW_PATH, &approval.content, &[])?,
            prior: PriorState::Approved(approval.digest),
        });
    }
    Ok(waiting)
}

/// For each source whose approved `workflow.toml` is in the store (a removal
/// is not one), the `serves` of that workflow, normalised. A URL with agent
/// approvals alone is not in it.
pub fn approved_coverage(store: &FactoryStore) -> Result<ApprovedCoverage, FactoryStoreError> {
    let mut coverage = ApprovedCoverage::new();
    if !store.has_approvals()? {
        return Ok(coverage);
    }
    let mut statement = store.connection.prepare(
        "SELECT source, digest, content FROM definition_approvals
         WHERE path = ?1 AND removed = 0 ORDER BY source",
    )?;
    let rows = statement.query_map(params![WORKFLOW_PATH], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, Vec<u8>>(2)?,
        ))
    })?;
    for row in rows {
        let (source, digest, content) = row?;
        if DefinitionDigest::from_hex(&digest) != Some(DefinitionDigest::of(&content)) {
            return Err(FactoryStoreError::Corrupt(format!(
                "the digest {digest:?}, which is not that of its content"
            )));
        }
        let url = RepositoryUrl::from_normalised(&source)
            .ok_or_else(|| FactoryStoreError::Corrupt(format!("the source {source:?}")))?;
        coverage.insert(url, serves(&content));
    }
    Ok(coverage)
}

/// The `serves` URLs of an approved workflow's text that normalise: those of
/// the parsed workflow, or, when it is TOML but not valid (R-15), those of
/// its `serves` array; none when it is not UTF-8 or not TOML.
fn serves(content: &[u8]) -> Vec<RepositoryUrl> {
    let Ok(text) = std::str::from_utf8(content) else {
        return Vec::new();
    };
    let texts: Vec<String> = match parse_workflow(WORKFLOW_PATH, text) {
        Ok(workflow) => workflow.serves,
        Err(_) => match text.parse::<toml::Table>() {
            Ok(table) => match table.get("serves") {
                Some(toml::Value::Array(items)) => items
                    .iter()
                    .filter_map(|item| item.as_str().map(str::to_owned))
                    .collect(),
                _ => Vec::new(),
            },
            Err(_) => Vec::new(),
        },
    };
    texts
        .iter()
        .filter_map(|text| RepositoryUrl::parse(text))
        .collect()
}
