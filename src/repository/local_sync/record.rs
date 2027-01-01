//! Same-database companion authority. Creation is indivisible with the local
//! envelope and is serialized under the common-Git lease. No fallback journal.
use crate::results::ResultCode;
use crate::{canonical::ItemId, repository::*};
use rusqlite::TransactionBehavior;
use rusqlite::{Connection, OptionalExtension, params};
use std::path::PathBuf;

const MARKER: &str = "local_context_sync_v1";
const CASCADE_MARKER: &str = "local_context_sync_child_cascade_v2";
const EXECUTION_MARKER: &str = "local_context_sync_execution_v3";
const EXECUTION_AUTHORITY_MARKER: &str = "local_context_sync_execution_authority_v4";
const CHECKOUT_IMAGE_MARKER: &str = "local_context_sync_checkout_image_v5";
const EXECUTION: &str = "CREATE TABLE local_context_sync_execution (
 operation_ulid TEXT PRIMARY KEY NOT NULL REFERENCES local_context_sync_records(operation_ulid) ON DELETE CASCADE,
 format_version INTEGER NOT NULL CHECK(format_version=1),
 disposition TEXT NOT NULL CHECK(disposition IN ('noop','fast_forward','merge')),
 routing_digest BLOB NOT NULL CHECK(typeof(routing_digest)='blob' AND length(routing_digest)=32),
 baseline_index BLOB NOT NULL CHECK(typeof(baseline_index)='blob' AND length(baseline_index)=32),
 baseline_log BLOB NOT NULL CHECK(typeof(baseline_log)='blob' AND length(baseline_log)=32),
 baseline_head_log BLOB NOT NULL CHECK(typeof(baseline_head_log)='blob' AND length(baseline_head_log)=32),
 ref_time INTEGER NOT NULL CHECK(typeof(ref_time)='integer'),
 commit_name TEXT,
 commit_email TEXT,
 commit_time INTEGER CHECK(commit_time IS NULL OR typeof(commit_time)='integer'),
 commit_offset INTEGER CHECK(commit_offset IS NULL OR (typeof(commit_offset)='integer' AND commit_offset BETWEEN -1439 AND 1439)),
 checkout_started INTEGER NOT NULL DEFAULT 0 CHECK(checkout_started IN (0,1)),
 checkout_observed INTEGER NOT NULL DEFAULT 0 CHECK(checkout_observed IN (0,1) AND checkout_observed<=checkout_started),
 ref_started INTEGER NOT NULL DEFAULT 0 CHECK(ref_started IN (0,1)),
 ref_observed INTEGER NOT NULL DEFAULT 0 CHECK(ref_observed IN (0,1) AND ref_observed<=ref_started),
 baseline_worktree BLOB CHECK(baseline_worktree IS NULL OR (typeof(baseline_worktree)='blob' AND length(baseline_worktree)=32)),
 CHECK((commit_name IS NULL)=(commit_email IS NULL) AND (commit_name IS NULL)=(commit_time IS NULL) AND (commit_name IS NULL)=(commit_offset IS NULL))
)";
const RECORD: &str = "CREATE TABLE local_context_sync_records (
 operation_ulid TEXT PRIMARY KEY NOT NULL,
 local_record_id INTEGER NOT NULL UNIQUE REFERENCES operation_records(id) ON DELETE CASCADE,
 repository_id INTEGER NOT NULL REFERENCES repositories(id),
 format_version INTEGER NOT NULL CHECK(format_version=1),
 kind TEXT NOT NULL CHECK(kind IN ('document','ticket')),
 item_id TEXT NOT NULL,
 context_worktree TEXT NOT NULL,
 context_ref TEXT NOT NULL,
 primary_ref TEXT NOT NULL,
 observation TEXT NOT NULL,
 context_parent TEXT NOT NULL CHECK(length(context_parent)=40 AND context_parent NOT GLOB '*[^0-9a-f]*'),
 primary_parent TEXT NOT NULL CHECK(length(primary_parent)=40 AND primary_parent NOT GLOB '*[^0-9a-f]*'),
 state TEXT NOT NULL CHECK(state IN ('prepared','applying','conflict_pending','resolution_prepared','commit_prepared','integrated','index_pending','complete','recovery_required','cancelled','abandoned')),
 owner_epoch INTEGER NOT NULL CHECK(owner_epoch>0),
 semantic_revision INTEGER NOT NULL CHECK(semantic_revision>0),
 generation INTEGER NOT NULL CHECK(generation>0),
 closure_operation TEXT,
 closure_checkpoint TEXT,
 candidate_oid TEXT,
 result_oid TEXT,
 active_resolution TEXT,
 cancel_issued INTEGER NOT NULL DEFAULT 0 CHECK(cancel_issued>=0),
 cancel_acknowledged INTEGER NOT NULL DEFAULT 0 CHECK(cancel_acknowledged>=0 AND cancel_acknowledged<=cancel_issued),
 integration_proven INTEGER NOT NULL DEFAULT 0 CHECK(integration_proven IN (0,1)),
 artifacts_released INTEGER NOT NULL DEFAULT 0 CHECK(artifacts_released IN (0,1)),
 index_complete INTEGER NOT NULL DEFAULT 0 CHECK(index_complete IN (0,1)),
 execution_required INTEGER NOT NULL DEFAULT 0 CHECK(execution_required IN (0,1)),
 CHECK((closure_operation IS NULL)=(closure_checkpoint IS NULL)),
 CHECK(index_complete=0 OR (integration_proven=1 AND artifacts_released=1))
)";
const STEPS: &str = "CREATE TABLE local_context_sync_steps (
 operation_ulid TEXT NOT NULL REFERENCES local_context_sync_records(operation_ulid) ON DELETE CASCADE,
 ordinal INTEGER NOT NULL CHECK(ordinal>=0),
 generation INTEGER NOT NULL CHECK(generation>0),
 owner_epoch INTEGER NOT NULL CHECK(owner_epoch>0),
 kind TEXT NOT NULL CHECK(kind IN ('checkout','conflict_install','objects','path','index','reference','metadata_release')),
 phase TEXT NOT NULL CHECK(phase IN ('prepared','observed')),
 baseline_index_digest BLOB NOT NULL CHECK(typeof(baseline_index_digest)='blob' AND length(baseline_index_digest)=32),
 expected_index_digest BLOB CHECK(expected_index_digest IS NULL OR (typeof(expected_index_digest)='blob' AND length(expected_index_digest)=32)),
 baseline_metadata_digest BLOB NOT NULL CHECK(typeof(baseline_metadata_digest)='blob' AND length(baseline_metadata_digest)=32),
 expected_metadata_digest BLOB CHECK(expected_metadata_digest IS NULL OR (typeof(expected_metadata_digest)='blob' AND length(expected_metadata_digest)=32)),
 expected_old_oid TEXT,
 expected_new_oid TEXT,
 PRIMARY KEY(operation_ulid,ordinal)
)";
const RESOLUTIONS: &str = "CREATE TABLE local_context_sync_resolutions (
 attempt_ulid TEXT PRIMARY KEY NOT NULL,
 operation_ulid TEXT NOT NULL REFERENCES local_context_sync_records(operation_ulid) ON DELETE CASCADE,
 request_ulid TEXT NOT NULL UNIQUE,
 generation INTEGER NOT NULL CHECK(generation>0),
 owner_epoch INTEGER NOT NULL CHECK(owner_epoch>0),
 observation TEXT NOT NULL,
 input_digest BLOB NOT NULL CHECK(typeof(input_digest)='blob' AND length(input_digest)=32),
 candidate_oid TEXT,
 state TEXT NOT NULL CHECK(state IN ('prepared','applying','commit_prepared','integrated','complete','abandoned'))
)";

fn failure() -> RepositoryError {
    RepositoryError::new(
        RepositoryOperation::Read,
        None,
        RepositoryErrorKind::RecoveryRequired,
        "local synchronization authority is unavailable",
    )
}
fn recovery_error(_: impl std::fmt::Debug) -> ReadError {
    ReadError::new(ResultCode::RecoveryRequired)
}
fn sql_error(error: rusqlite::Error) -> ReadError {
    ReadError::new(match error.sqlite_error_code() {
        Some(rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked) => {
            ResultCode::Busy
        }
        _ => ResultCode::IndexUnavailable,
    })
}

fn schemas(cascade: bool, execution_required: bool) -> [(&'static str, String); 3] {
    let child = |sql: &str| {
        if cascade {
            sql.to_owned()
        } else {
            sql.replace(" ON DELETE CASCADE", "")
        }
    };
    [
        (
            "local_context_sync_records",
            if execution_required {
                RECORD.to_owned()
            } else {
                RECORD.replace(" execution_required INTEGER NOT NULL DEFAULT 0 CHECK(execution_required IN (0,1)),\n","")
            },
        ),
        ("local_context_sync_steps", child(STEPS)),
        ("local_context_sync_resolutions", child(RESOLUTIONS)),
    ]
}
fn execution_schema(checkout_image: bool) -> String {
    if checkout_image {
        EXECUTION.to_owned()
    } else {
        EXECUTION.replace(" baseline_worktree BLOB CHECK(baseline_worktree IS NULL OR (typeof(baseline_worktree)='blob' AND length(baseline_worktree)=32)),\n","")
    }
}
fn checkout_image_marked(db: &Connection) -> Result<bool, RepositoryError> {
    db.query_row(
        "SELECT EXISTS(SELECT 1 FROM registry_migrations WHERE name=?1)",
        [CHECKOUT_IMAGE_MARKER],
        |r| r.get(0),
    )
    .map_err(|_| failure())
}

// Called within recovery::migrate_operation_records' transaction. Upgrading
// the two child FKs and recording the marker either commit together or roll
// back together; existing v1 authority is audited before any table is rebuilt.
pub(in super::super) fn migrate(db: &Connection) -> Result<(), RepositoryError> {
    let authority_marked = execution_authority_marked(db)?;
    let migrated: bool = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM registry_migrations WHERE name=?1)",
            [MARKER],
            |r| r.get(0),
        )
        .map_err(|_| failure())?;
    let cascaded: bool = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM registry_migrations WHERE name=?1)",
            [CASCADE_MARKER],
            |r| r.get(0),
        )
        .map_err(|_| failure())?;
    if cascaded && !migrated {
        return Err(failure());
    }
    if !migrated {
        let partial:bool=db.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name IN ('local_context_sync_records','local_context_sync_steps','local_context_sync_resolutions'))",[],|r|r.get(0)).map_err(|_|failure())?;
        if partial {
            return Err(failure());
        }
    }
    for (name, sql) in schemas(cascaded || !migrated, authority_marked) {
        let actual: Option<String> = db
            .query_row(
                "SELECT sql FROM sqlite_master WHERE type='table' AND name=?1",
                [name],
                |r| r.get(0),
            )
            .optional()
            .map_err(|_| failure())?;
        match actual {
            None if !migrated => {
                db.execute_batch(&sql).map_err(|_| failure())?;
            }
            Some(actual) if compact(&actual) == compact(&sql) => {}
            _ => return Err(failure()),
        }
    }
    if !migrated {
        db.execute("INSERT INTO registry_migrations(name) VALUES(?1)", [MARKER])
            .map_err(|_| failure())?;
    }
    if !cascaded {
        if migrated {
            audit_with_schema(db, false)?;
            for (name, sql) in schemas(true, authority_marked).into_iter().skip(1) {
                // Both audited layouts have identical columns/order; only the
                // parent FK delete action changes. No authority is synthesized.
                db.execute_batch(&format!("ALTER TABLE {name} RENAME TO {name}_before_cascade; {sql}; INSERT INTO {name} SELECT * FROM {name}_before_cascade; DROP TABLE {name}_before_cascade;")).map_err(|_|failure())?;
            }
        }
        db.execute(
            "INSERT INTO registry_migrations(name) VALUES(?1)",
            [CASCADE_MARKER],
        )
        .map_err(|_| failure())?;
    }
    let execution_marked: bool = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM registry_migrations WHERE name=?1)",
            [EXECUTION_MARKER],
            |r| r.get(0),
        )
        .map_err(|_| failure())?;
    if !execution_marked {
        if recovery::has_table(db, "local_context_sync_execution").map_err(|_| failure())? {
            return Err(failure());
        }
        db.execute_batch(&execution_schema(false))
            .map_err(|_| failure())?;
        db.execute(
            "INSERT INTO registry_migrations(name) VALUES(?1)",
            [EXECUTION_MARKER],
        )
        .map_err(|_| failure())?;
    }
    if !authority_marked {
        audit_with_schema(db, true)?;
        audit_execution(db, false)?;
        db.execute_batch("ALTER TABLE local_context_sync_records ADD COLUMN execution_required INTEGER NOT NULL DEFAULT 0 CHECK(execution_required IN (0,1))").map_err(|_|failure())?;
        // Existing executor rows remain executable. Proven legacy progress with
        // missing execution evidence is tagged too, then REFUSED by the audit;
        // it is never downgraded into a store-only record to grant a handoff.
        db.execute("UPDATE local_context_sync_records SET execution_required=1 WHERE EXISTS(SELECT 1 FROM local_context_sync_execution e WHERE e.operation_ulid=local_context_sync_records.operation_ulid) OR candidate_oid IS NOT NULL OR result_oid IS NOT NULL OR integration_proven=1 OR state IN ('applying','commit_prepared','integrated','index_pending','complete')",[]).map_err(|_|failure())?;
        db.execute(
            "INSERT INTO registry_migrations(name) VALUES(?1)",
            [EXECUTION_AUTHORITY_MARKER],
        )
        .map_err(|_| failure())?;
    }
    super::conflict_record::migrate(db)?;
    super::image_proof::migrate(db)?;
    if !checkout_image_marked(db)? {
        audit(db)?;
        // Old records retain NULL: no pre-checkout filesystem image may be
        // manufactured during migration. Existing full-image proof still applies.
        db.execute_batch("ALTER TABLE local_context_sync_execution ADD COLUMN baseline_worktree BLOB CHECK(baseline_worktree IS NULL OR (typeof(baseline_worktree)='blob' AND length(baseline_worktree)=32))").map_err(|_|failure())?;
        db.execute(
            "INSERT INTO registry_migrations(name) VALUES(?1)",
            [CHECKOUT_IMAGE_MARKER],
        )
        .map_err(|_| failure())?;
    }
    // Registry open: the schema and the unfinished records (decision 9).
    audit_schema(db)?;
    audit_unfinished(db)
}
fn execution_authority_marked(db: &Connection) -> Result<bool, RepositoryError> {
    db.query_row(
        "SELECT EXISTS(SELECT 1 FROM registry_migrations WHERE name=?1)",
        [EXECUTION_AUTHORITY_MARKER],
        |r| r.get(0),
    )
    .map_err(|_| failure())
}
fn compact(sql: &str) -> String {
    sql.split_whitespace().collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LocalSyncState {
    Prepared,
    Applying,
    ConflictPending,
    ResolutionPrepared,
    CommitPrepared,
    Integrated,
    IndexPending,
    Complete,
    RecoveryRequired,
    Cancelled,
    Abandoned,
}
impl LocalSyncState {
    fn parse(state: &str) -> Option<Self> {
        Some(match state {
            "prepared" => Self::Prepared,
            "applying" => Self::Applying,
            "conflict_pending" => Self::ConflictPending,
            "resolution_prepared" => Self::ResolutionPrepared,
            "commit_prepared" => Self::CommitPrepared,
            "integrated" => Self::Integrated,
            "index_pending" => Self::IndexPending,
            "complete" => Self::Complete,
            "recovery_required" => Self::RecoveryRequired,
            "cancelled" => Self::Cancelled,
            "abandoned" => Self::Abandoned,
            _ => return None,
        })
    }
    #[cfg(test)]
    fn ended(self) -> bool {
        matches!(self, Self::Complete | Self::Cancelled | Self::Abandoned)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in super::super) struct LocalContextSyncRecord {
    pub(crate) execution_required: bool,
    pub(crate) operation_id: OperationId,
    pub(crate) local_record_id: i64,
    pub(crate) repository_id: i64,
    pub(crate) kind: AuthoringKind,
    pub(crate) item_id: ItemId,
    pub(crate) worktree: PathBuf,
    pub(crate) context_ref: String,
    pub(crate) primary_ref: String,
    pub(crate) observation: String,
    pub(crate) context_parent: git2::Oid,
    pub(crate) primary_parent: git2::Oid,
    pub(crate) state: LocalSyncState,
    pub(crate) owner_epoch: i64,
    pub(crate) semantic_revision: i64,
    pub(crate) generation: i64,
    pub(crate) closure_operation: Option<OperationId>,
    pub(crate) closure_checkpoint: Option<git2::Oid>,
    pub(crate) candidate: Option<git2::Oid>,
    pub(crate) result: Option<git2::Oid>,
    pub(crate) active_resolution: Option<OperationId>,
    pub(crate) cancel_issued: i64,
    pub(crate) cancel_acknowledged: i64,
    pub(crate) integration_proven: bool,
    pub(crate) artifacts_released: bool,
    pub(crate) index_complete: bool,
}

fn strict_oid(text: &str) -> rusqlite::Result<git2::Oid> {
    let oid = git2::Oid::from_str(text).map_err(|_| rusqlite::Error::InvalidQuery)?;
    if oid.is_zero() || oid.to_string() != text {
        return Err(rusqlite::Error::InvalidQuery);
    }
    Ok(oid)
}

pub(in super::super) fn decode(r: &rusqlite::Row<'_>) -> rusqlite::Result<LocalContextSyncRecord> {
    let invalid = || rusqlite::Error::InvalidQuery;
    let operation_id =
        OperationId::parse(&r.get::<_, String>("operation_ulid")?).map_err(|_| invalid())?;
    let kind = match r.get::<_, String>("kind")?.as_str() {
        "document" => AuthoringKind::Document,
        "ticket" => AuthoringKind::Ticket,
        _ => return Err(invalid()),
    };
    let state = LocalSyncState::parse(&r.get::<_, String>("state")?).ok_or_else(invalid)?;
    if r.get::<_, i64>("format_version")? != 1 {
        return Err(invalid());
    }
    let oid = |column| -> rusqlite::Result<Option<git2::Oid>> {
        r.get::<_, Option<String>>(column)?
            .map(|s| strict_oid(&s))
            .transpose()
    };
    let flag = |column| -> rusqlite::Result<bool> {
        match r.get::<_, i64>(column)? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(invalid()),
        }
    };
    let result = LocalContextSyncRecord {
        // Only exact audited pre-v4 schemas may omit this column during upgrade.
        execution_required: if r.as_ref().column_index("execution_required").is_ok() {
            flag("execution_required")?
        } else {
            false
        },
        candidate: oid("candidate_oid")?,
        result: oid("result_oid")?,
        active_resolution: r
            .get::<_, Option<String>>("active_resolution")?
            .map(|s| OperationId::parse(&s).map_err(|_| invalid()))
            .transpose()?,
        cancel_issued: r.get("cancel_issued")?,
        cancel_acknowledged: r.get("cancel_acknowledged")?,
        integration_proven: flag("integration_proven")?,
        artifacts_released: flag("artifacts_released")?,
        index_complete: flag("index_complete")?,
        operation_id,
        kind,
        state,
        local_record_id: r.get("local_record_id")?,
        repository_id: r.get("repository_id")?,
        item_id: r
            .get::<_, String>("item_id")?
            .parse()
            .map_err(|_| invalid())?,
        worktree: PathBuf::from(r.get::<_, String>("context_worktree")?),
        context_ref: r.get("context_ref")?,
        primary_ref: r.get("primary_ref")?,
        observation: r.get("observation")?,
        context_parent: strict_oid(&r.get::<_, String>("context_parent")?)?,
        primary_parent: strict_oid(&r.get::<_, String>("primary_parent")?)?,
        owner_epoch: r.get("owner_epoch")?,
        semantic_revision: r.get("semantic_revision")?,
        generation: r.get("generation")?,
        closure_operation: r
            .get::<_, Option<String>>("closure_operation")?
            .map(|s| OperationId::parse(&s).map_err(|_| invalid()))
            .transpose()?,
        closure_checkpoint: oid("closure_checkpoint")?,
    };
    if result.cancel_issued < 0
        || result.cancel_acknowledged < 0
        || result.cancel_acknowledged > result.cancel_issued
        || result.artifacts_released && !result.integration_proven
        || result.index_complete && !(result.integration_proven && result.artifacts_released)
        || matches!(
            result.state,
            LocalSyncState::Integrated | LocalSyncState::IndexPending | LocalSyncState::Complete
        ) && !result.integration_proven
        || result.state == LocalSyncState::Complete && !result.index_complete
    {
        return Err(invalid());
    }
    if result.owner_epoch <= 0
        || result.semantic_revision <= 0
        || result.generation <= 0
        || result.context_parent.is_zero()
        || result.primary_parent.is_zero()
        || result.closure_operation.is_some() != result.closure_checkpoint.is_some()
        || result.context_ref
            != format!(
                "refs/heads/manyhands/{}/{}",
                authoring_kind_segment(&result.kind),
                result.item_id
            )
        || !git2::Reference::is_valid_name(&result.primary_ref)
        || !result.worktree.is_absolute()
        || !valid_observation(&result.observation)
    {
        return Err(invalid());
    }
    Ok(result)
}
pub(super) fn valid_observation(s: &str) -> bool {
    s.strip_prefix("local-sync-v1:").is_some_and(|s| {
        s.len() == 64
            && s.bytes()
                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
    })
}

// rusqlite's i64 decoder requires SQLite INTEGER storage, not merely numeric
// affinity. A REAL or TEXT that passes SQLite comparisons is not an epoch.
fn validate_child_authority(row: &rusqlite::Row<'_>) -> rusqlite::Result<()> {
    let generation: i64 = row.get("generation")?;
    let epoch: i64 = row.get("owner_epoch")?;
    let parent_generation: i64 = row.get("parent_generation")?;
    let parent_epoch: i64 = row.get("parent_epoch")?;
    if generation <= 0 || epoch <= 0 || generation != parent_generation || epoch > parent_epoch {
        return Err(rusqlite::Error::InvalidQuery);
    }
    Ok(())
}

/// Which local synchronization records an audit reads, each with what
/// belongs to it (its envelope, steps, resolution attempts, execution
/// evidence, image proof and conflict evidence): every record, the
/// unfinished ones, or the one of an operation ID.
///
/// A record is unfinished unless its state is `complete`, `cancelled` or
/// `abandoned`, so a state that is none of the known ones is read too.
#[derive(Clone, Copy)]
pub(super) enum Rows<'a> {
    All,
    Unfinished,
    One(&'a str),
}

impl<'a> Rows<'a> {
    /// The condition that selects these records, on the record alias `p`.
    /// It names `?1`, which `bound` binds.
    pub(super) fn records(self) -> &'static str {
        match self {
            Self::All => "?1 IS NULL",
            Self::Unfinished => {
                "?1 IS NULL AND p.state NOT IN ('complete','cancelled','abandoned')"
            }
            Self::One(_) => "p.operation_ulid=?1",
        }
    }

    /// The condition that selects the envelopes of these records, on the
    /// envelope alias `o`, also where the record itself is missing: an
    /// envelope is unfinished unless it is `completed`.
    fn envelopes(self) -> &'static str {
        match self {
            Self::All => "?1 IS NULL",
            Self::Unfinished => "?1 IS NULL AND o.state!='completed'",
            Self::One(_) => "o.operation_ulid=?1",
        }
    }

    /// The parameter the conditions name: the operation ID of `One`, and
    /// NULL otherwise.
    pub(super) fn bound(self) -> [Option<&'a str>; 1] {
        [match self {
            Self::One(id) => Some(id),
            Self::All | Self::Unfinished => None,
        }]
    }
}

/// The markers, each table's schema, its foreign keys and its integrity,
/// which re-evaluates its CHECK constraints over every stored row. A
/// migration ends with it, so registry open audits the schema once for
/// each registry file and schema it migrates (design decision 9), and a
/// call after it does not.
pub(in super::super) fn audit_schema(db: &Connection) -> Result<(), RepositoryError> {
    if !marked(db, CASCADE_MARKER)? {
        return Err(failure());
    }
    records_schema(db, true)?;
    if !execution_authority_marked(db)? {
        return Err(failure());
    }
    execution_table_schema(db)?;
    super::image_proof::audit_schema(db)?;
    super::conflict_record::audit_schema(db)
}

/// Audits every unfinished record, of every repository and item, with what
/// belongs to it. Every guard calls it before it concludes from the records
/// it scans: an unfinished record of another item can hold the guard's
/// call too, and no malformed one may be taken for absence (R-5).
pub(in super::super) fn audit_unfinished(db: &Connection) -> Result<(), RepositoryError> {
    audit_rows(db, Rows::Unfinished)
}

/// Audits the record of operation `id`, finished or not, with what belongs
/// to it: what a read that uses a completed record calls, since neither
/// registry open nor a guard audits completed records. Nothing is refused
/// for an `id` that no record or envelope holds.
pub(in super::super) fn audit_record(db: &Connection, id: &str) -> Result<(), RepositoryError> {
    audit_rows(db, Rows::One(id))
}

/// The schema and every record, finished or not: what the local
/// synchronization journal's own transactions audit (its executor,
/// takeover, cancellation, observation and record reads), whose check
/// after a change covers the record that change just finished, and what a
/// migration audits before it alters a table that holds the records. No
/// guard calls it.
pub(in super::super) fn audit(db: &Connection) -> Result<(), RepositoryError> {
    audit_schema(db)?;
    audit_rows(db, Rows::All)
}

fn audit_rows(db: &Connection, rows: Rows<'_>) -> Result<(), RepositoryError> {
    records_rows(db, rows)?;
    execution_rows(db, rows, true)?;
    super::image_proof::audit_rows(db, rows)?;
    super::conflict_record::audit_rows(db, rows)
}

fn marked(db: &Connection, marker: &str) -> Result<bool, RepositoryError> {
    db.query_row(
        "SELECT EXISTS(SELECT 1 FROM registry_migrations WHERE name=?1)",
        [marker],
        |r| r.get(0),
    )
    .map_err(|_| failure())
}

/// Whether the statement, which names `?1`, finds anything for `rows`.
fn exists(db: &Connection, sql: &str, rows: Rows<'_>) -> Result<bool, RepositoryError> {
    db.query_row(sql, rows.bound(), |r| r.get(0))
        .map_err(|_| failure())
}

/// The execution table in a migration, before its evidence may be required:
/// its schema and every row.
fn audit_execution(db: &Connection, required: bool) -> Result<(), RepositoryError> {
    execution_table_schema(db)?;
    execution_rows(db, Rows::All, required)
}

fn execution_table_schema(db: &Connection) -> Result<(), RepositoryError> {
    let sql: String = db
        .query_row(
            "SELECT sql FROM sqlite_master WHERE name='local_context_sync_execution'",
            [],
            |r| r.get(0),
        )
        .map_err(|_| failure())?;
    if !marked(db, EXECUTION_MARKER)?
        || compact(&sql) != compact(&execution_schema(checkout_image_marked(db)?))
    {
        return Err(failure());
    }
    let integrity: String = db
        .query_row(
            "PRAGMA integrity_check(local_context_sync_execution)",
            [],
            |r| r.get(0),
        )
        .map_err(|_| failure())?;
    if integrity != "ok"
        || db
            .prepare("PRAGMA foreign_key_check(local_context_sync_execution)")
            .and_then(|mut s| s.exists([]))
            .map_err(|_| failure())?
    {
        return Err(failure());
    }
    Ok(())
}

fn execution_rows(db: &Connection, rows: Rows<'_>, required: bool) -> Result<(), RepositoryError> {
    let records = rows.records();
    let broken = exists(
        db,
        &format!(
            "SELECT EXISTS(SELECT 1 FROM local_context_sync_execution e JOIN local_context_sync_records p ON p.operation_ulid=e.operation_ulid WHERE ({records}) AND ((e.commit_name IS NOT NULL)!=(e.disposition='merge' AND p.candidate_oid IS NOT NULL) OR (e.disposition='noop' AND (p.candidate_oid IS NOT NULL OR p.result_oid IS NOT NULL OR e.checkout_started!=0 OR e.ref_started!=0)) OR (e.disposition='fast_forward' AND p.candidate_oid IS NOT NULL AND p.candidate_oid!=p.primary_parent) OR (e.disposition='merge' AND p.candidate_oid IS NOT NULL AND NOT EXISTS(SELECT 1 FROM local_context_sync_steps s WHERE s.operation_ulid=p.operation_ulid AND s.ordinal=0 AND s.kind='objects' AND s.expected_old_oid=p.context_parent AND s.expected_new_oid=p.candidate_oid))))"
        ),
        rows,
    )?;
    if broken {
        return Err(failure());
    }
    if required {
        let missing = exists(
            db,
            &format!(
                "SELECT EXISTS(SELECT 1 FROM local_context_sync_records p WHERE ({records}) AND (p.execution_required != EXISTS(SELECT 1 FROM local_context_sync_execution e WHERE e.operation_ulid=p.operation_ulid) OR (p.execution_required=0 AND (p.candidate_oid IS NOT NULL OR p.result_oid IS NOT NULL OR p.integration_proven=1 OR p.state IN ('applying','commit_prepared','integrated','index_pending','complete')))))"
            ),
            rows,
        )?;
        if missing {
            return Err(failure());
        }
    }
    Ok(())
}

/// The three record tables in a migration: their schema and every row.
fn audit_with_schema(db: &Connection, cascade: bool) -> Result<(), RepositoryError> {
    records_schema(db, cascade)?;
    records_rows(db, Rows::All)
}

fn records_schema(db: &Connection, cascade: bool) -> Result<(), RepositoryError> {
    if !marked(db, MARKER)? {
        return Err(failure());
    }
    for (name, sql) in schemas(cascade, execution_authority_marked(db)?) {
        let actual: String = db
            .query_row(
                "SELECT sql FROM sqlite_master WHERE type='table' AND name=?1",
                [name],
                |r| r.get(0),
            )
            .map_err(|_| failure())?;
        if compact(&actual) != compact(&sql) {
            return Err(failure());
        }
        if db
            .prepare(&format!("PRAGMA foreign_key_check({name})"))
            .and_then(|mut s| s.exists([]))
            .map_err(|_| failure())?
        {
            return Err(failure());
        }
        // Re-evaluate the audited CHECK constraints too: a connection that
        // disabled them must not turn malformed stored bytes into authority.
        let checks = db
            .prepare(&format!("PRAGMA integrity_check({name})"))
            .and_then(|mut s| {
                s.query_map([], |r| r.get::<_, String>(0))?
                    .collect::<Result<Vec<_>, _>>()
            })
            .map_err(|_| failure())?;
        if checks != ["ok"] {
            return Err(failure());
        }
    }
    Ok(())
}

fn records_rows(db: &Connection, rows: Rows<'_>) -> Result<(), RepositoryError> {
    let (records, envelopes) = (rows.records(), rows.envelopes());
    // An envelope without its companion, and a companion that does not
    // match its envelope, where either of the two is selected.
    let broken = exists(
        db,
        &format!(
            "SELECT EXISTS(SELECT 1 FROM operation_records o LEFT JOIN local_context_sync_records s ON s.local_record_id=o.id WHERE o.action='context_sync_local' AND s.operation_ulid IS NULL AND ({envelopes})) OR EXISTS(SELECT 1 FROM local_context_sync_records p LEFT JOIN operation_records o ON o.id=p.local_record_id LEFT JOIN repositories r ON r.id=p.repository_id WHERE (({records}) OR ({envelopes})) AND (o.id IS NULL OR r.id IS NULL OR o.operation_ulid IS NOT p.operation_ulid OR o.repository_id IS NOT p.repository_id OR o.action!='context_sync_local' OR o.root_path IS NOT r.root_path OR o.item_id IS NOT p.item_id OR o.context_path IS NOT p.context_worktree OR o.target IS NOT p.observation OR (o.state='completed')!=(p.state IN ('complete','cancelled','abandoned')) OR (p.active_resolution IS NOT NULL AND NOT EXISTS(SELECT 1 FROM local_context_sync_resolutions a WHERE a.attempt_ulid=p.active_resolution AND a.operation_ulid=p.operation_ulid AND a.generation=p.generation))))"
        ),
        rows,
    )?;
    if broken {
        return Err(failure());
    }
    let decoded = db
        .prepare(&format!(
            "SELECT p.* FROM local_context_sync_records p WHERE {records}"
        ))
        .and_then(|mut s| {
            s.query_map(rows.bound(), decode)?
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(|_| failure())?;
    // Parent and active-R candidate intent are written atomically. Their binding
    // is authority even after the objects step was observed, not a one-time
    // recovery check. Every reader/owner transaction (including S's error-path
    // object observer) must reject loss or substitution of either side.
    let candidate_mismatch = exists(
        db,
        &format!(
            "SELECT EXISTS(SELECT 1 FROM local_context_sync_records p JOIN local_context_sync_resolutions a ON a.attempt_ulid=p.active_resolution WHERE ({records}) AND a.candidate_oid IS NOT p.candidate_oid)"
        ),
        rows,
    )?;
    if candidate_mismatch {
        return Err(failure());
    }
    for row in decoded {
        if foreign_id_collision(db,&row.operation_id.to_string(),Some(row.local_record_id))?
            || db.query_row("SELECT EXISTS(SELECT 1 FROM local_context_sync_resolutions WHERE attempt_ulid=?1)",[row.operation_id.to_string()],|r|r.get::<_,bool>(0)).map_err(|_|failure())? {
            return Err(failure());
        }
    }
    let mut steps = db
        .prepare(&format!("SELECT s.kind,s.expected_old_oid,s.expected_new_oid,s.ordinal,s.generation,s.owner_epoch,p.generation AS parent_generation,p.owner_epoch AS parent_epoch FROM local_context_sync_steps s JOIN local_context_sync_records p ON p.operation_ulid=s.operation_ulid WHERE {records}"))
        .map_err(|_| failure())?;
    let mut steps = steps.query(rows.bound()).map_err(|_| failure())?;
    while let Some(row) = steps.next().map_err(|_| failure())? {
        validate_child_authority(row).map_err(|_| failure())?;
        if row.get::<_, i64>("ordinal").map_err(|_| failure())? < 0 {
            return Err(failure());
        }
        let kind: String = row.get(0).map_err(|_| failure())?;
        let parse = |column| -> Result<Option<git2::Oid>, RepositoryError> {
            row.get::<_, Option<String>>(column)
                .map_err(|_| failure())?
                .map(|text| strict_oid(&text).map_err(|_| failure()))
                .transpose()
        };
        let (old, new) = (parse(1)?, parse(2)?);
        // A ref CAS intent needs both exact endpoints, even before its effect.
        // Other effect kinds may have no ref transition; any stored OID must
        // still decode canonically. This audit grants no execution authority.
        if kind == "reference" && (old.is_none() || new.is_none()) {
            return Err(failure());
        }
    }
    let mut attempts=db.prepare(&format!("SELECT a.attempt_ulid,a.operation_ulid,a.request_ulid,a.observation,a.candidate_oid,a.generation,a.owner_epoch,p.generation AS parent_generation,p.owner_epoch AS parent_epoch FROM local_context_sync_resolutions a JOIN local_context_sync_records p ON p.operation_ulid=a.operation_ulid WHERE {records}")).map_err(|_|failure())?;
    let mut attempts = attempts.query(rows.bound()).map_err(|_| failure())?;
    while let Some(row) = attempts.next().map_err(|_| failure())? {
        validate_child_authority(row).map_err(|_| failure())?;
        for column in 0..3 {
            OperationId::parse(&row.get::<_, String>(column).map_err(|_| failure())?)
                .map_err(|_| failure())?;
        }
        if foreign_id_collision(db, &row.get::<_, String>(0).map_err(|_| failure())?, None)? {
            return Err(failure());
        }
        if !valid_observation(&row.get::<_, String>(3).map_err(|_| failure())?) {
            return Err(failure());
        }
        if let Some(oid) = row.get::<_, Option<String>>(4).map_err(|_| failure())? {
            strict_oid(&oid).map_err(|_| failure())?;
        }
    }
    Ok(())
}

#[cfg(test)]
thread_local! { pub(super) static WRITE_FAULT: std::cell::Cell<Option<std::io::ErrorKind>>=const {std::cell::Cell::new(None)}; }

#[cfg(test)]
thread_local! {
    // Persistent typed access loss at the owned journal read/write boundaries.
    pub(super) static ACCESS_FAULT: std::cell::Cell<Option<std::io::ErrorKind>>=const {std::cell::Cell::new(None)};
    pub(super) static ACCESS_FAILURES: std::cell::Cell<(usize,usize)>=const {std::cell::Cell::new((0,0))};
}
#[cfg(test)]
pub(super) fn store_access(read: bool) -> Result<(), ReadError> {
    if let Some(kind) = ACCESS_FAULT.with(|f| f.get()) {
        ACCESS_FAILURES.with(|counts| {
            let (reads, writes) = counts.get();
            counts.set((reads + usize::from(read), writes + usize::from(!read)));
        });
        return Err(journal_io(std::io::Error::from(kind)));
    }
    Ok(())
}

#[cfg(not(test))]
pub(super) fn store_access(_: bool) -> Result<(), ReadError> {
    Ok(())
}

pub(super) fn open_for_write(service: &RepositoryService) -> Result<Connection, ReadError> {
    store_access(false)?;
    // Typed failures are injected at the actual registry-opening boundary,
    // before either identity row can be inserted (and before any Git effect).
    let access: std::io::Result<()> = {
        #[cfg(test)]
        if let Some(kind) = WRITE_FAULT.with(|f| f.take()) {
            return Err(journal_io(std::io::Error::from(kind)));
        }
        // Asked without opening the registry outside SQLite: on Unix, its
        // close would drop this process's SQLite locks on it.
        super::super::coordination::may_read_and_write(&service.registry_path)
    };
    access.map_err(journal_io)?;
    open_registry(&service.registry_path, &mut |_| {}).map_err(|error| match error.kind {
        RepositoryErrorKind::RepositoryBusy => ReadError::new(ResultCode::Busy),
        RepositoryErrorKind::RecoveryRequired => ReadError::new(ResultCode::RecoveryRequired),
        _ => ReadError::new(ResultCode::IndexUnavailable),
    })
}
fn journal_io(_: std::io::Error) -> ReadError {
    ReadError::new(ResultCode::IndexUnavailable)
}

// Internal store seams. Production execution supplies F2 request authority;
// standalone claim/takeover wrappers remain fixture-only and are never public.
impl RepositoryService {
    /// Claim a retained journal without substituting its frozen observation or
    /// parents. This only transfers domain ownership; it performs no Git work.
    #[cfg(test)]
    pub(in super::super) fn take_over_local_context_sync(
        &self,
        repo: &ResolvedRepository,
        expected: &LocalContextSyncRecord,
    ) -> Result<LocalContextSyncRecord, ReadError> {
        let git = git2::Repository::open(repo.root())
            .map_err(|_| ReadError::new(ResultCode::RepositoryInaccessible))?;
        let lease = repository_lease(&git, repo.root(), RepositoryOperation::ContextSyncLocal)?;
        let _cache = cache_write_guard(
            &self.registry_path,
            repo.root(),
            RepositoryOperation::ContextSyncLocal,
        )?;
        let mut db = open_for_write(self)?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(sql_error)?;
        audit(&tx).map_err(recovery_error)?;
        if !lease
            .still_names(&git)
            .map_err(|_| ReadError::new(ResultCode::RepositoryInaccessible))?
        {
            return Err(ReadError::new(ResultCode::ExternalChange));
        }
        let mut current=tx.query_row("SELECT s.* FROM local_context_sync_records s JOIN repositories r ON r.id=s.repository_id WHERE s.operation_ulid=?1 AND r.root_path=?2",params![expected.operation_id.to_string(),repo.root().to_str()],decode).map_err(recovery_error)?;
        if &current != expected || current.state.ended() {
            return Err(ReadError::new(ResultCode::ExternalChange));
        }
        require_remote_released(&tx, current.repository_id)?;
        current.owner_epoch = current
            .owner_epoch
            .checked_add(1)
            .ok_or_else(|| ReadError::new(ResultCode::RecoveryRequired))?;
        let changed=tx.execute("UPDATE local_context_sync_records SET owner_epoch=?2 WHERE operation_ulid=?1 AND owner_epoch=?3 AND generation=?4",params![current.operation_id.to_string(),current.owner_epoch,expected.owner_epoch,expected.generation]).map_err(sql_error)?;
        if changed != 1 {
            return Err(ReadError::new(ResultCode::RecoveryRequired));
        }
        hold_envelope(&tx, current.operation_id).map_err(sql_error)?;
        tx.commit().map_err(sql_error)?;
        Ok(current)
    }
    /// The domain journal boundary: bind a frozen, observed pair without Git
    /// effects. Request acceptance/linkage is a separate mutation-boundary duty.
    /// This is not a synchronization executor.
    #[cfg(test)]
    pub(in super::super) fn begin_local_context_sync(
        &self,
        repo: &ResolvedRepository,
        operation: OperationId,
        kind: AuthoringKind,
        item: &ItemId,
        observation: &str,
    ) -> Result<LocalContextSyncRecord, ReadError> {
        self.begin_local_context_sync_with(repo, operation, kind, item, observation, || {})
    }

    #[cfg(test)]
    pub(super) fn begin_local_context_sync_with(
        &self,
        repo: &ResolvedRepository,
        operation: OperationId,
        kind: AuthoringKind,
        item: &ItemId,
        observation: &str,
        between: impl FnOnce(),
    ) -> Result<LocalContextSyncRecord, ReadError> {
        self.begin_local_context_sync_prepared(
            repo,
            (operation, kind, item, observation),
            |_, _| {
                between();
                Ok(None)
            },
        )
    }

    #[cfg(test)]
    pub(super) fn begin_local_context_sync_prepared(
        &self,
        repo: &ResolvedRepository,
        input: (OperationId, AuthoringKind, &ItemId, &str),
        prepare: impl FnOnce(
            &git2::Repository,
            &LocalContextSyncObservationDto,
        ) -> Result<Option<super::recover::Execution>, ReadError>,
    ) -> Result<LocalContextSyncRecord, ReadError> {
        self.begin_local_context_sync_with_request(repo, input, None, prepare)
    }

    pub(super) fn begin_local_context_sync_with_request(
        &self,
        repo: &ResolvedRepository,
        input: (OperationId, AuthoringKind, &ItemId, &str),
        request: Option<super::Fence<'_>>,
        prepare: impl FnOnce(
            &git2::Repository,
            &LocalContextSyncObservationDto,
        ) -> Result<Option<super::recover::Execution>, ReadError>,
    ) -> Result<LocalContextSyncRecord, ReadError> {
        let (operation, kind, item, observation) = input;
        if !std::fs::symlink_metadata(&self.registry_path)
            .map_err(journal_io)?
            .is_file()
        {
            return Err(ReadError::new(ResultCode::IndexUnavailable));
        }
        if !valid_observation(observation) {
            return Err(ReadError::new(ResultCode::InvalidInput));
        }
        let git = git2::Repository::open(repo.root())
            .map_err(|_| ReadError::new(ResultCode::RepositoryInaccessible))?;
        let lease = repository_lease(&git, repo.root(), RepositoryOperation::ContextSyncLocal)?;
        if !lease
            .still_names(&git)
            .map_err(|_| ReadError::new(ResultCode::RepositoryInaccessible))?
        {
            return Err(ReadError::new(ResultCode::ExternalChange));
        }
        let existing = self.read_session(RepositoryOperation::Read, |db| {
            audit(db).map_err(recovery_error)?;
            db.query_row(
                "SELECT s.* FROM local_context_sync_records s JOIN repositories r ON r.id=s.repository_id WHERE s.operation_ulid=?1 AND r.root_path=?2",
                params![operation.to_string(),repo.root().to_str()],
                decode,
            )
            .optional()
            .map_err(recovery_error)
        })?;
        if let Some(existing) = existing {
            if existing.repository_id != repo.registration_id()
                || existing.kind != kind
                || existing.item_id != *item
                || existing.observation != observation
            {
                return Err(ReadError::new(ResultCode::RequestMismatch));
            }
            return Ok(existing);
        }
        let current = self.observe_local_context_sync(repo, kind, item)?;
        if current.observation != observation {
            return Err(ReadError::new(ResultCode::ExternalChange));
        }
        let execution = prepare(&git, &current)?;
        // Whose the row is, read before the registry's write lock is taken.
        let origin = recovery::RowOrigin::here(repo.root(), self.clock.now().unix_timestamp());
        let _cache =
            cache_write_guard(&self.registry_path, repo.root(), RepositoryOperation::Read)?;
        // Open only after taking the cache guard: never keep a writable
        // connection to a database that a rebuild could have replaced.
        let mut db = open_for_write(self)?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(sql_error)?;
        let facts = super::observe::facts(&tx, repo, kind, item)?;
        if let Some(request) = request {
            request.verify(&tx, repo.root(), operation)?;
        }
        if super::observe::from_facts(repo, &facts, kind, item)?.observation != observation {
            return Err(ReadError::new(ResultCode::ExternalChange));
        }
        let id = operation.to_string();
        if operation_collision(&tx, &id)? {
            return Err(ReadError::new(ResultCode::RequestMismatch));
        }
        let admitted = admit(&tx, facts.repository_id, kind, item, &git, &current)?;
        tx.execute("INSERT INTO operation_records(repository_id,root_path,operation_ulid,action,target,item_id,context_path,state,completed_step,observed_at) VALUES(?1,?2,?3,'context_sync_local',?4,?5,?6,'created','local_sync_prepared',?7)",params![facts.repository_id,repo.root().to_str(),id,observation,item.to_string(),current.context_worktree,time::OffsetDateTime::now_utc().unix_timestamp()]).map_err(sql_error)?;
        let envelope = tx.last_insert_rowid();
        recovery::attribute_local_row(&tx, envelope, &origin).map_err(sql_error)?;
        tx.execute("INSERT INTO local_context_sync_records(operation_ulid,local_record_id,repository_id,format_version,kind,item_id,context_worktree,context_ref,primary_ref,observation,context_parent,primary_parent,state,owner_epoch,semantic_revision,generation,closure_operation,closure_checkpoint) VALUES(?1,?2,?3,1,?4,?5,?6,?7,?8,?9,?10,?11,'prepared',1,1,1,?12,?13)",params![id,envelope,facts.repository_id,authoring_kind_segment(&kind),item.to_string(),current.context_worktree,current.context_ref,current.primary_ref,observation,current.context_head,current.primary_head,admitted.as_ref().map(|(op,_)|op.to_string()),admitted.as_ref().map(|(_,oid)|oid.to_string())]).map_err(sql_error)?;
        if let Some(execution) = execution {
            execution.insert(&tx, operation)?;
            if tx.execute("UPDATE local_context_sync_records SET execution_required=1 WHERE operation_ulid=?1",[operation.to_string()]).map_err(sql_error)?!=1 {return Err(ReadError::new(ResultCode::RecoveryRequired));}
        }
        let row = tx
            .query_row(
                "SELECT * FROM local_context_sync_records WHERE operation_ulid=?1",
                [id],
                decode,
            )
            .map_err(recovery_error)?;
        if let Some(request) = request {
            request.attach(&tx, &row)?;
        }
        tx.commit().map_err(sql_error)?;
        Ok(row)
    }
    pub(in super::super) fn read_local_context_sync_record(
        &self,
        repo: &ResolvedRepository,
        id: OperationId,
    ) -> Result<LocalContextSyncRecord, ReadError> {
        self.read_session(RepositoryOperation::Read,|db| {
            audit(db).map_err(recovery_error)?;
            let row=db.query_row("SELECT s.* FROM local_context_sync_records s JOIN repositories r ON r.id=s.repository_id WHERE s.operation_ulid=?1 AND r.root_path=?2",params![id.to_string(),repo.root().to_str()],decode).optional().map_err(recovery_error)?;
            row.ok_or_else(||ReadError::new(ResultCode::RecoveryRequired))
        })
    }
}

fn operation_collision(db: &Connection, id: &str) -> Result<bool, ReadError> {
    Ok(foreign_id_collision(db, id, None).map_err(recovery_error)?
        || owned_identity(db, id).map_err(recovery_error)?)
}

/// Records that this process holds the envelope row of the local
/// synchronization `operation`, as a call that takes over its ownership
/// does: the row names the process at work on it. Nothing else changes.
pub(super) fn hold_envelope(db: &Connection, operation: OperationId) -> rusqlite::Result<()> {
    let holder = recovery::Holder::this_process();
    db.execute(
        "UPDATE operation_records SET host=?2, pid=?3, installation=(SELECT id FROM registry_installation),
                pid_started=?4
          WHERE id=(SELECT local_record_id FROM local_context_sync_records WHERE operation_ulid=?1)",
        params![operation.to_string(), holder.host, holder.pid, holder.pid_started],
    )?;
    Ok(())
}

// Only local-sync identities are excluded here. Old remote/local index handoffs
// and lifecycle child bindings retain their existing cross-journal rules.
const FOREIGN_IDENTITIES: &[(&str, &str)] = &[
    ("remote_operation_records", "operation_ulid"),
    ("key_material_operations", "operation_id"),
    ("key_registry_changes", "operation_id"),
    ("document_promotions", "operation_id"),
    ("document_promotions", "context_sync_id"),
    ("document_promotions", "primary_sync_id"),
    ("ticket_closures", "operation_id"),
    ("ticket_closures", "context_sync_id"),
    ("ticket_closures", "primary_sync_id"),
    ("comment_publication_bindings", "operation_ulid"),
    ("comment_publication_bindings", "synchronization_ulid"),
    ("remote_resolution_attempts", "attempt_ulid"),
    ("remote_identity_confirmations", "confirmation_ulid"),
];

pub(in super::super) fn foreign_id_collision(
    db: &Connection,
    id: &str,
    own_envelope: Option<i64>,
) -> Result<bool, RepositoryError> {
    let local:bool=db.query_row("SELECT EXISTS(SELECT 1 FROM operation_records WHERE operation_ulid=?1 AND (?2 IS NULL OR id!=?2))",params![id,own_envelope],|r|r.get(0)).map_err(|_|failure())?;
    if local {
        return Ok(true);
    }
    for (table, column) in FOREIGN_IDENTITIES {
        if recovery::has_table(db, table).map_err(|_| failure())?
            && db
                .query_row(
                    &format!("SELECT EXISTS(SELECT 1 FROM {table} WHERE {column}=?1)"),
                    [id],
                    |r| r.get::<_, bool>(0),
                )
                .map_err(|_| failure())?
        {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(in super::super) fn owned_identity(db: &Connection, id: &str) -> Result<bool, RepositoryError> {
    // The envelope alone still reserves its ID after companion loss.
    for (table, column, predicate) in [
        (
            "operation_records",
            "operation_ulid",
            " AND action='context_sync_local'",
        ),
        ("local_context_sync_records", "operation_ulid", ""),
        ("local_context_sync_resolutions", "attempt_ulid", ""),
    ] {
        if recovery::has_table(db, table).map_err(|_| failure())?
            && db
                .query_row(
                    &format!("SELECT EXISTS(SELECT 1 FROM {table} WHERE {column}=?1{predicate})"),
                    [id],
                    |r| r.get::<_, bool>(0),
                )
                .map_err(|_| failure())?
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Call inside the foreign journal's insertion transaction, before effects.
/// Preflight/replay reads may also call this, but cannot replace that check.
pub(in super::super) fn require_foreign_id_available(
    db: &Connection,
    id: OperationId,
) -> Result<(), RepositoryError> {
    super::super::context_retirement::record::require_foreign_id_available(db, id)?;
    if owned_identity(db, &id.to_string())? {
        Err(RepositoryError::new(
            RepositoryOperation::Read,
            None,
            RepositoryErrorKind::OperationMismatch,
            "the operation ID belongs to local synchronization",
        ))
    } else {
        Ok(())
    }
}

fn admit(
    db: &Connection,
    repository_id: i64,
    kind: AuthoringKind,
    item: &ItemId,
    git: &git2::Repository,
    observation: &LocalContextSyncObservationDto,
) -> Result<Option<(OperationId, git2::Oid)>, ReadError> {
    // Admission is intentionally one transaction with envelope creation. A
    // local synchronization of the item rewrites the index for the whole
    // repository (decision 14), so it is held by a row of its item, by any
    // row mid-write, and by the rows of the whole repository (`holds`).
    //
    // A branch record that holds the item's ticket (R-17) refuses first,
    // naming the record, so that its own live child does not hide it. A
    // direct record keeps the exception below (K-10).
    if let Some(holder) =
        closure::record::branch_hold(db, repository_id, item).map_err(recovery_error)?
    {
        return Err(
            ReadError::new(ResultCode::RecoveryRequired).with_recovery(vec![
                crate::results::RecoveryAction::for_operation(
                    crate::results::RecoveryActionKind::OperationShow,
                    holder.to_string(),
                    [],
                ),
            ]),
        );
    }
    let holds = recovery::holds_sql(&recovery::CallScope::item(item).and_the_repository(), "");
    let pending:bool=db.query_row(&format!("SELECT EXISTS(SELECT 1 FROM operation_records WHERE root_path=(SELECT root_path FROM repositories WHERE id=?1) AND {holds}) OR EXISTS(SELECT 1 FROM document_promotions WHERE repository_id=?1 AND step NOT IN ('complete','abandoned','superseded'))"),[repository_id],|r|r.get(0))?;
    if pending {
        return Err(ReadError::new(ResultCode::RecoveryRequired));
    }
    require_remote_released(db, repository_id)?;
    let ids=db.prepare("SELECT operation_id FROM ticket_closures WHERE repository_id=?1 AND step NOT IN ('complete','abandoned','superseded')")?.query_map([repository_id],|r|r.get::<_,String>(0))?.collect::<Result<Vec<_>,_>>()?;
    let mut admitted = None;
    for id in ids {
        let operation = OperationId::parse(&id).map_err(recovery_error)?;
        let r = closure::record::read_record(db, repository_id, operation)
            .map_err(recovery_error)?
            .ok_or_else(|| ReadError::new(ResultCode::RecoveryRequired))?;
        if kind != AuthoringKind::Ticket
            || r.item_id != *item
            || r.step != closure::record::ClosureStep::Closing
            || r.closure_kind != Some(closure::record::ClosureKind::Record)
            || admitted.is_some()
        {
            return Err(ReadError::new(ResultCode::RecoveryRequired));
        }
        let checkpoint = r
            .closure_oid
            .ok_or_else(|| ReadError::new(ResultCode::RecoveryRequired))?;
        closure::checkpoint::checkpoint_authority(git, item, checkpoint).map_err(recovery_error)?;
        let head = git2::Oid::from_str(&observation.context_head).map_err(recovery_error)?;
        if head != checkpoint && !git.graph_descendant_of(head, checkpoint).unwrap_or(false) {
            return Err(ReadError::new(ResultCode::RecoveryRequired));
        }
        let path = PathBuf::from(format!(".manyhands/tickets/{item}/ticket.md"));
        let closed = |oid| -> Result<crate::canonical::Ticket, ReadError> {
            let commit = git.find_commit(oid).map_err(recovery_error)?;
            let entry = commit
                .tree()
                .map_err(recovery_error)?
                .get_path(&path)
                .map_err(recovery_error)?;
            if entry.filemode() != 0o100644 {
                return Err(ReadError::new(ResultCode::RecoveryRequired));
            }
            let blob = git.find_blob(entry.id()).map_err(recovery_error)?;
            match crate::canonical::parse_item(
                &path,
                std::str::from_utf8(blob.content()).map_err(recovery_error)?,
            ) {
                Ok(crate::canonical::CanonicalItem::Ticket(ticket)) if ticket.id == *item => {
                    Ok(ticket)
                }
                _ => Err(ReadError::new(ResultCode::RecoveryRequired)),
            }
        };
        let original = closed(checkpoint)?;
        let current = closed(head)?;
        if original.closed_at != r.closed_at
            || original.closed_at.is_none()
            || original.closed_by.is_none()
            || original.closed_at != current.closed_at
            || original.closed_by != current.closed_by
        {
            return Err(ReadError::new(ResultCode::RecoveryRequired));
        }
        admitted = Some((operation, checkpoint));
    }
    Ok(admitted)
}

fn require_remote_released(db: &Connection, id: i64) -> Result<(), ReadError> {
    let retained:bool=db.query_row("SELECT EXISTS(SELECT 1 FROM remote_operation_records r WHERE r.repository_id=?1 AND (r.phase NOT IN ('completed','interrupted','cancelled','failed') OR r.index_pending!=0 OR r.reconciliation_required!=0 OR EXISTS(SELECT 1 FROM remote_integration_steps s WHERE s.operation_record_id=r.id AND s.phase!='applied') OR EXISTS(SELECT 1 FROM remote_resolution_attempts t WHERE t.operation_record_id=r.id AND (t.phase!='applied' OR NOT EXISTS(SELECT 1 FROM remote_resolution_index_artifacts a WHERE a.attempt_id=t.id AND a.phase='released'))) OR EXISTS(SELECT 1 FROM remote_integration_merge_metadata m JOIN remote_integration_steps s ON s.id=m.integration_step_id WHERE s.operation_record_id=r.id AND m.phase!='retired')))",[id],|r|r.get(0))?;
    if retained {
        Err(ReadError::new(ResultCode::RecoveryRequired))
    } else {
        Ok(())
    }
}

pub(in super::super) fn unfinished_context(
    db: &Connection,
    id: i64,
    item: &ItemId,
) -> Result<bool, RepositoryError> {
    audit_unfinished(db)?;
    db.query_row("SELECT EXISTS(SELECT 1 FROM local_context_sync_records WHERE repository_id=?1 AND item_id=?2 AND state NOT IN ('complete','cancelled','abandoned'))",params![id,item.to_string()],|r|r.get(0)).map_err(|_|failure())
}

pub(in super::super) fn require_no_pending(
    db: &Connection,
    id: i64,
) -> Result<(), RepositoryError> {
    audit_unfinished(db)?;
    let pending:bool=db.query_row("SELECT EXISTS(SELECT 1 FROM local_context_sync_records WHERE repository_id=?1 AND state NOT IN ('complete','cancelled','abandoned'))",[id],|r|r.get(0)).map_err(|_|failure())?;
    if pending { Err(failure()) } else { Ok(()) }
}

pub(in super::super) fn refresh_allowed(
    db: &Connection,
    operation: &str,
    root: &std::path::Path,
) -> Result<bool, RepositoryError> {
    // Absence grants ordinary refresh permission only after proving there is
    // no local-sync envelope whose companion authority was lost. The record
    // of the operation is used whatever its state, so it is audited too.
    audit_unfinished(db)?;
    audit_record(db, operation)?;
    let row:Option<(bool,bool,String,bool)>=db.query_row("SELECT integration_proven,artifacts_released,state,execution_required FROM local_context_sync_records WHERE operation_ulid=?1",[operation],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).optional().map_err(|_|failure())?;
    match row {
        None => Ok(!owned_identity(db, operation)?),
        Some((integrated, released, state, execution_required)) => {
            // The real executor settles discovery and BOTH local identities in
            // one transaction. Generic refresh only knows the envelope and may
            // not split this handoff, even though Git artifacts are released.
            if execution_required && state != "complete" {
                return Ok(false);
            }
            let matches_root:bool=db.query_row("SELECT EXISTS(SELECT 1 FROM local_context_sync_records s JOIN repositories r ON r.id=s.repository_id WHERE s.operation_ulid=?1 AND r.root_path=?2)",params![operation,root.to_str()],|r|r.get(0)).map_err(|_|failure())?;
            Ok(integrated
                && released
                && matches_root
                && matches!(state.as_str(), "integrated" | "index_pending" | "complete"))
        }
    }
}
