use std::{fmt, time::Duration};

use git2::Oid;
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use std::path::Path;
use time::OffsetDateTime;

use super::{
    RemoteRefClassification, RemoteRefPlan, RemoteRefTarget,
    merge::{ConfirmedCommitIdentity, IntegrationStage},
};
use crate::repository::{
    ReadError, RepositoryError, RepositoryErrorKind, RepositoryOperation,
    discovery::ContextKey,
    mark_registered_contexts_dirty,
    recovery::{FinalKind, JournalRow, PendingOperation},
};
use crate::results::ResultCode;
use crate::{canonical::ItemId, repository::AuthoringKind};

pub(in super::super) fn recovery_required() -> RepositoryError {
    RepositoryError::new(
        RepositoryOperation::RepositorySnapshot,
        None,
        RepositoryErrorKind::RecoveryRequired,
        "remote state requires recovery",
    )
}

pub(in super::super) fn migrate(transaction: &Transaction<'_>) -> Result<(), RepositoryError> {
    let table_count: i64 = transaction.query_row("SELECT count(*) FROM sqlite_master WHERE type='table' AND name IN ('remote_polling_state','remote_observation_batches','remote_ref_observations','remote_context_states','remote_operation_records')",[],|row|row.get(0)).map_err(|_| recovery_required())?;
    if table_count != 0 && table_count != 5 {
        return Err(recovery_required());
    }
    if table_count == 5 {
        let missing_policy: bool = transaction.query_row("SELECT EXISTS(SELECT 1 FROM repositories LEFT JOIN remote_polling_state ON repositories.id=remote_polling_state.repository_id WHERE remote_polling_state.repository_id IS NULL)",[],|row|row.get(0)).map_err(|_| recovery_required())?;
        if missing_policy {
            return Err(recovery_required());
        }
    }
    let history_unknown = transaction
        .path()
        .filter(|path| !path.is_empty())
        .and_then(|path| Path::new(path).parent())
        .map(crate::repository::recovery::remote_history_lost)
        .transpose()
        .map_err(|_| recovery_required())?
        .unwrap_or(false);
    transaction.execute_batch(&format!("
        CREATE TABLE IF NOT EXISTS remote_polling_state (
            repository_id INTEGER PRIMARY KEY REFERENCES repositories(id) ON DELETE CASCADE,
            enabled INTEGER NOT NULL DEFAULT 1 CHECK(enabled IN (0,1)),
            paused INTEGER NOT NULL DEFAULT 0 CHECK(paused IN (0,1)),
            interval_seconds INTEGER NOT NULL DEFAULT 300 CHECK(interval_seconds BETWEEN 60 AND 3600),
            automatic_backoff_seconds INTEGER CHECK(automatic_backoff_seconds BETWEEN 60 AND 900),
            recovery_suspended INTEGER NOT NULL DEFAULT {history} CHECK(recovery_suspended IN (0,1)),
            history_unknown INTEGER NOT NULL DEFAULT {history} CHECK(history_unknown IN (0,1)),
            configuration_generation INTEGER NOT NULL DEFAULT 0 CHECK(configuration_generation >= 0),
            endpoint_digest BLOB CHECK(endpoint_digest IS NULL OR (typeof(endpoint_digest)='blob' AND length(endpoint_digest)=32)),
            remote_name TEXT, primary_branch TEXT,
            latest_outcome TEXT CHECK(latest_outcome IN ('completed','configuration_required','selected_key_unavailable','unlock_required','host_approval_required','transport_unavailable','protocol_rejected','cancelled','repository_unavailable')),
            latest_attempt_at INTEGER CHECK(latest_attempt_at IS NULL OR (typeof(latest_attempt_at)='integer' AND latest_attempt_at BETWEEN 0 AND 253402300799)),
            next_eligible_at INTEGER CHECK(next_eligible_at IS NULL OR (typeof(next_eligible_at)='integer' AND next_eligible_at BETWEEN 0 AND 253402300799)),
            CHECK ((remote_name IS NULL) = (primary_branch IS NULL))
        );
        CREATE TRIGGER IF NOT EXISTS remote_policy_on_registration AFTER INSERT ON repositories BEGIN
            INSERT INTO remote_polling_state(repository_id) VALUES (NEW.id);
        END;
        CREATE TABLE IF NOT EXISTS remote_observation_batches (
            id INTEGER PRIMARY KEY,
            repository_id INTEGER NOT NULL REFERENCES repositories(id) ON DELETE CASCADE,
            remote_name TEXT NOT NULL, primary_branch TEXT NOT NULL,
            configuration_generation INTEGER NOT NULL CHECK(configuration_generation >= 0),
            observed_at INTEGER NOT NULL CHECK(observed_at >= 0),
            is_current INTEGER NOT NULL CHECK(is_current IN (0,1)),
            UNIQUE(repository_id,id)
        );
        CREATE UNIQUE INDEX IF NOT EXISTS remote_current_batch ON remote_observation_batches(repository_id) WHERE is_current=1;
        CREATE INDEX IF NOT EXISTS remote_batches_repository ON remote_observation_batches(repository_id,observed_at);
        CREATE TABLE IF NOT EXISTS remote_ref_observations (
            batch_id INTEGER NOT NULL REFERENCES remote_observation_batches(id) ON DELETE CASCADE,
            ordinal INTEGER NOT NULL CHECK(ordinal >= 0),
            remote_ref TEXT, tracking_ref TEXT,
            classification TEXT NOT NULL CHECK(classification IN ('primary','context','malformed')),
            advertised_oid TEXT NOT NULL CHECK(length(advertised_oid)=40 AND advertised_oid NOT GLOB '*[^0-9a-f]*'),
            tracking_oid TEXT CHECK(length(tracking_oid)=40 AND tracking_oid NOT GLOB '*[^0-9a-f]*'),
            PRIMARY KEY(batch_id,ordinal), UNIQUE(batch_id,remote_ref),
            CHECK ((remote_ref IS NULL) = (tracking_ref IS NULL)),
            CHECK (classification='malformed' OR remote_ref IS NOT NULL)
        );
        CREATE TABLE IF NOT EXISTS remote_context_states (
            repository_id INTEGER NOT NULL REFERENCES repositories(id) ON DELETE CASCADE,
            remote_ref TEXT NOT NULL, tracking_ref TEXT NOT NULL,
            kind TEXT NOT NULL CHECK(kind IN ('document','ticket')), item_id TEXT NOT NULL,
            last_advertised_oid TEXT CHECK(length(last_advertised_oid)=40 AND last_advertised_oid NOT GLOB '*[^0-9a-f]*'),
            tracking_oid TEXT CHECK(length(tracking_oid)=40 AND tracking_oid NOT GLOB '*[^0-9a-f]*'),
            publication_evidence TEXT NOT NULL CHECK(publication_evidence IN ('never_published','observed_published','history_unknown')),
            state TEXT NOT NULL CHECK(state IN ('observed','unmaterialized','malformed','remotely_deleted','history_unknown')),
            observed_at INTEGER NOT NULL CHECK(observed_at >= 0),
            PRIMARY KEY(repository_id,remote_ref)
        );
        CREATE INDEX IF NOT EXISTS remote_context_item ON remote_context_states(repository_id,kind,item_id);
    ", history=i32::from(history_unknown))).map_err(|_| recovery_required())?;
    transaction
        .execute_batch(REMOTE_OPERATION_SCHEMA)
        .map_err(|_| recovery_required())?;
    if table_count == 0 {
        transaction
            .execute(
                "INSERT INTO remote_polling_state(repository_id) SELECT id FROM repositories",
                [],
            )
            .map_err(|_| recovery_required())?;
    }
    // Additive upgrade from the immutable Task 2 audit envelope.
    let columns = transaction
        .prepare("PRAGMA table_info(remote_operation_records)")
        .and_then(|mut query| {
            query
                .query_map([], |row| row.get::<_, String>(1))?
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(|_| recovery_required())?;
    let reservation_columns = ["yield_requested", "cancel_requested", "owner_epoch"];
    let existing_reservation_columns = reservation_columns
        .iter()
        .filter(|name| columns.iter().any(|column| column == **name))
        .count();
    if existing_reservation_columns != 0
        && existing_reservation_columns != reservation_columns.len()
    {
        return Err(recovery_required());
    }
    for (name, definition) in [
        (
            "yield_requested",
            "INTEGER NOT NULL DEFAULT 0 CHECK(yield_requested IN (0,1))",
        ),
        (
            "cancel_requested",
            "INTEGER NOT NULL DEFAULT 0 CHECK(cancel_requested IN (0,1))",
        ),
        (
            "owner_epoch",
            "INTEGER NOT NULL DEFAULT 0 CHECK(owner_epoch >= 0)",
        ),
    ] {
        if !columns.iter().any(|column| column == name) {
            transaction
                .execute_batch(&format!(
                    "ALTER TABLE remote_operation_records ADD COLUMN {name} {definition}"
                ))
                .map_err(|_| recovery_required())?;
        }
    }
    migrate_synchronization(transaction)?;
    migrate_merge_evidence(transaction)?;
    transaction
        .execute_batch(FAILURE_DETAIL_SCHEMA)
        .map_err(|_| recovery_required())?;
    // Legacy poll envelopes have no kind. Null remains readable as observe for
    // old writers; service-created polls always store an explicit kind.
    let has_poll_kind = transaction
        .prepare("PRAGMA table_info(remote_operation_records)")
        .and_then(|mut query| {
            query
                .query_map([], |row| row.get::<_, String>(1))?
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(|_| recovery_required())?
        .iter()
        .any(|name| name == "poll_kind");
    if !has_poll_kind {
        transaction.execute_batch("ALTER TABLE remote_operation_records ADD COLUMN poll_kind TEXT CHECK((action='poll' AND poll_kind IN ('observe','update')) OR (action!='poll' AND poll_kind IS NULL)); UPDATE remote_operation_records SET poll_kind='observe' WHERE action='poll';")
            .map_err(|_| recovery_required())?;
    }
    transaction.execute_batch("CREATE TRIGGER IF NOT EXISTS remote_poll_kind_immutable BEFORE UPDATE OF poll_kind ON remote_operation_records BEGIN SELECT RAISE(ABORT,'immutable poll kind'); END;")
        .map_err(|_| recovery_required())?;
    transaction
        .execute_batch(REMOTE_OPERATION_INDEXES)
        .map_err(|_| recovery_required())?;
    let has_digest = table_count == 0
        || transaction
            .prepare("PRAGMA table_info(remote_polling_state)")
            .and_then(|mut query| {
                query
                    .query_map([], |row| row.get::<_, String>(1))?
                    .collect::<Result<Vec<_>, _>>()
            })
            .map_err(|_| recovery_required())?
            .iter()
            .any(|name| name == "endpoint_digest");
    if !has_digest {
        transaction.execute_batch("ALTER TABLE remote_polling_state ADD COLUMN endpoint_digest BLOB CHECK(endpoint_digest IS NULL OR (typeof(endpoint_digest)='blob' AND length(endpoint_digest)=32))")
            .map_err(|_| recovery_required())?;
    }
    let known_columns = transaction
        .prepare("PRAGMA table_info(remote_polling_state)")
        .and_then(|mut query| {
            query
                .query_map([], |row| row.get::<_, String>(1))?
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(|_| recovery_required())?;
    for (name, definition) in [
        ("known_remote_name", "TEXT"),
        ("known_primary_branch", "TEXT"),
        (
            "known_endpoint_digest",
            "BLOB CHECK(known_endpoint_digest IS NULL OR (typeof(known_endpoint_digest)='blob' AND length(known_endpoint_digest)=32))",
        ),
    ] {
        if !known_columns.iter().any(|column| column == name) {
            transaction
                .execute_batch(&format!(
                    "ALTER TABLE remote_polling_state ADD COLUMN {name} {definition}"
                ))
                .map_err(|_| recovery_required())?;
        }
    }
    migrate_poll_attempt_times(transaction)?;
    migrate_polling_defaults(transaction, history_unknown)?;
    migrate_poll_materializations(transaction)?;
    migrate_poll_dispositions(transaction)?;
    migrate_retired_contexts(transaction)?;
    migrate_context_publication_index(transaction)?;
    migrate_resolution_owners(transaction)?;
    migrate_conflict_give_ups(transaction)?;
    migrate_carried_generations(transaction)?;
    migrate_history_per_context(transaction, history_unknown)?;
    Ok(())
}

/// A registry created while the cache-loss marker was on disk baked `DEFAULT 1`
/// for `history_unknown` and `recovery_suspended` into `remote_polling_state`,
/// so every repository registered after the marker was retired would start
/// flagged and suspended. With the marker gone, the table is rebuilt from its
/// own stored text with both defaults 0: every row, column, CHECK and the
/// registration trigger are carried over exactly. The state (marker absent,
/// defaults 1) is its own gate, so no migration marker is recorded.
fn migrate_polling_defaults(tx: &Transaction<'_>, cache_lost: bool) -> Result<(), RepositoryError> {
    if cache_lost {
        return Ok(());
    }
    let stale: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM pragma_table_info('remote_polling_state') WHERE name IN ('history_unknown','recovery_suspended') AND dflt_value!='0')",[],|r|r.get(0)).map_err(|_|recovery_required())?;
    if !stale {
        return Ok(());
    }
    let sql_of = |kind: &str, name: &str| -> Result<String, RepositoryError> {
        tx.query_row(
            "SELECT sql FROM sqlite_master WHERE type=?1 AND name=?2",
            [kind, name],
            |r| r.get(0),
        )
        .map_err(|_| recovery_required())
    };
    let table = sql_of("table", "remote_polling_state")?;
    let trigger = sql_of("trigger", "remote_policy_on_registration")?;
    let rebuilt = table
        .replace(
            "recovery_suspended INTEGER NOT NULL DEFAULT 1",
            "recovery_suspended INTEGER NOT NULL DEFAULT 0",
        )
        .replace(
            "history_unknown INTEGER NOT NULL DEFAULT 1",
            "history_unknown INTEGER NOT NULL DEFAULT 0",
        );
    if rebuilt == table {
        return Err(recovery_required());
    }
    let columns = tx
        .prepare("SELECT name FROM pragma_table_info('remote_polling_state') ORDER BY cid")
        .and_then(|mut q| {
            q.query_map([], |r| r.get::<_, String>(0))?
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(|_| recovery_required())?
        .join(",");
    // The trigger goes first so that dropping the table cannot touch it; the
    // rows wait in a copy.
    tx.execute_batch(&format!("DROP TRIGGER remote_policy_on_registration; CREATE TABLE remote_polling_state_before_defaults AS SELECT {columns} FROM remote_polling_state; DROP TABLE remote_polling_state; {rebuilt}; INSERT INTO remote_polling_state({columns}) SELECT {columns} FROM remote_polling_state_before_defaults; DROP TABLE remote_polling_state_before_defaults; {trigger};"))
        .map_err(|_| recovery_required())
}

/// A registry stuck on the repository-wide `history_unknown` flag gains an
/// unknown row per active context, and the flag clears; one whose cache loss
/// is still marked on disk keeps the flag. Every registry initializes the
/// known identity from the configured one.
fn migrate_history_per_context(
    tx: &Transaction<'_>,
    cache_lost: bool,
) -> Result<(), RepositoryError> {
    tx.execute_batch("CREATE TABLE IF NOT EXISTS registry_migrations (name TEXT PRIMARY KEY);")
        .map_err(|_| recovery_required())?;
    let marked:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM registry_migrations WHERE name='remote_history_per_context_v1')",[],|r|r.get(0)).map_err(|_|recovery_required())?;
    if marked {
        return Ok(());
    }
    if !cache_lost {
        let stuck = tx.prepare("SELECT repository_id,remote_name,primary_branch FROM remote_polling_state WHERE history_unknown=1")
            .and_then(|mut query| query.query_map([],|row| Ok((row.get::<_,i64>(0)?,row.get::<_,Option<String>>(1)?,row.get::<_,Option<String>>(2)?)))?.collect::<Result<Vec<_>,_>>()).map_err(|_| recovery_required())?;
        for (id, name, branch) in stuck {
            // With no configured remote there is no plan to write rows under:
            // the flag stays set, which reads fail-closed.
            let (Some(name), Some(branch)) = (name, branch) else {
                continue;
            };
            let plan = RemoteRefPlan::from_configuration(&name, &branch)
                .map_err(|_| recovery_required())?;
            insert_unknown_context_rows(tx, id, &plan)?;
            tx.execute(
                "UPDATE remote_polling_state SET history_unknown=0 WHERE repository_id=?1",
                [id],
            )
            .map_err(|_| recovery_required())?;
        }
    }
    tx.execute_batch("UPDATE remote_polling_state SET known_remote_name=remote_name WHERE known_remote_name IS NULL AND remote_name IS NOT NULL; UPDATE remote_polling_state SET known_primary_branch=primary_branch WHERE known_primary_branch IS NULL AND primary_branch IS NOT NULL; UPDATE remote_polling_state SET known_endpoint_digest=endpoint_digest WHERE known_endpoint_digest IS NULL AND endpoint_digest IS NOT NULL;")
        .map_err(|_| recovery_required())?;
    tx.execute(
        "INSERT INTO registry_migrations(name) VALUES('remote_history_per_context_v1')",
        [],
    )
    .map_err(|_| recovery_required())?;
    Ok(())
}

/// Which request each resolution attempt of `conflict resolve` belongs to,
/// and the digest of the input that request presented (R-35, R-41). The
/// three are values, with no foreign key into the tables a resolution
/// attempt is recorded in: the binding's transactions keep a row's
/// lifecycle, and nothing the merge evidence's audits read changes (fact
/// 75). The name holds no `request`, as no table outside the request
/// tables does (fact 81).
const RESOLUTION_OWNERS_SCHEMA: &str = "CREATE TABLE IF NOT EXISTS remote_resolution_owners (
            attempt_ulid TEXT PRIMARY KEY NOT NULL,
            request_ulid TEXT NOT NULL,
            input_digest BLOB NOT NULL CHECK(typeof(input_digest)='blob' AND length(input_digest)=32)
        )";

/// Which conflict steps their person gave up (`conflict abandon`), and by which
/// request and when. The step keeps its `conflict_pending` phase: its phases are
/// a CHECK constraint of a table an older build validates exactly, so the
/// give-up is a row of a table of its own, keyed by the operation, window and
/// step ordinal the step is addressed by, with no foreign key, as the
/// resolution owners above. A step that has a row here reads as
/// `IntegrationStepPhase::GivenUp`, and the repository-wide queries leave it out.
const CONFLICT_GIVE_UPS_SCHEMA: &str = "CREATE TABLE IF NOT EXISTS remote_conflict_give_ups (
            operation_ulid TEXT NOT NULL,
            window_number INTEGER NOT NULL CHECK(window_number BETWEEN 0 AND 4294967295),
            ordinal INTEGER NOT NULL CHECK(ordinal BETWEEN 0 AND 1),
            request_ulid TEXT NOT NULL,
            given_up_at INTEGER NOT NULL,
            PRIMARY KEY(operation_ulid, window_number, ordinal)
        );
        CREATE TABLE IF NOT EXISTS remote_conflict_written_paths (
            operation_ulid TEXT NOT NULL,
            window_number INTEGER NOT NULL CHECK(window_number BETWEEN 0 AND 4294967295),
            ordinal INTEGER NOT NULL CHECK(ordinal BETWEEN 0 AND 1),
            path_digest BLOB NOT NULL CHECK(typeof(path_digest)='blob' AND length(path_digest)=32),
            worktree_digest BLOB NOT NULL CHECK(typeof(worktree_digest)='blob' AND length(worktree_digest)=32),
            PRIMARY KEY(operation_ulid, window_number, ordinal, path_digest)
        )";

/// The give-up table's own migration step: a registry made before it gains
/// the table, empty, on open, and one that has it is left as it is.
fn migrate_conflict_give_ups(tx: &Transaction<'_>) -> Result<(), RepositoryError> {
    tx.execute_batch(CONFLICT_GIVE_UPS_SCHEMA)
        .map_err(|_| recovery_required())
}

/// The generations this build advanced with the evidence carried (a fence of
/// the key or of an unreadable configuration: nothing about the remote
/// changed). A conflict row of an older generation is carried into the current
/// one only when every generation after its own is here. A fence that forgot
/// (a change of the remote's name, the primary branch or an endpoint) writes
/// no row, and neither does a build that does not know this table, so a gap
/// reads as "the remote may have changed" and fails closed. A table of its
/// own, as the give-ups above, so that no table an older build validates
/// changes.
const CARRIED_GENERATIONS_SCHEMA: &str = "CREATE TABLE IF NOT EXISTS remote_carried_generations (
            repository_id INTEGER NOT NULL REFERENCES repositories(id) ON DELETE CASCADE,
            generation INTEGER NOT NULL CHECK(generation >= 0),
            PRIMARY KEY(repository_id, generation)
        )";

/// The carried-generations table's own migration step. A registry made before
/// it has no record of its earlier fences, so it starts empty: a conflict
/// pending then can be given up and not carried.
fn migrate_carried_generations(tx: &Transaction<'_>) -> Result<(), RepositoryError> {
    tx.execute_batch(CARRIED_GENERATIONS_SCHEMA)
        .map_err(|_| recovery_required())
}

fn record_carried_generation(
    tx: &Transaction<'_>,
    repository_id: i64,
    generation: i64,
) -> Result<(), RepositoryError> {
    tx.execute(
        "INSERT OR IGNORE INTO remote_carried_generations(repository_id,generation) VALUES(?1,?2)",
        params![repository_id, generation],
    )
    .map_err(|_| recovery_required())?;
    Ok(())
}

/// Whether a conflict row of generation `row_generation` is accepted under the
/// repository's current one: it is the current one, or every fence since
/// carried the evidence (each later generation is recorded), so that the row's
/// target is the configured one. Only the guards of a person's resolve or
/// resume of a conflict ask this; every other reader of a generation keeps its
/// equality.
pub(in super::super) fn conflict_generation_accepted(
    connection: &Connection,
    repository_id: i64,
    row_generation: i64,
) -> Result<bool, RepositoryError> {
    let current = generation(connection, repository_id)?;
    if row_generation == current {
        return Ok(true);
    }
    if row_generation > current {
        return Ok(false);
    }
    let recorded: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM remote_carried_generations WHERE repository_id=?1 AND generation>?2 AND generation<=?3",
            params![repository_id, row_generation, current],
            |row| row.get(0),
        )
        .map_err(|_| recovery_required())?;
    Ok(recorded == current - row_generation)
}

/// Whether the conflict of the operation `operation_ulid` is under a
/// generation that is not carried: a fence since forgot the remote it was
/// fetched from, so that only `conflict abandon` takes it up. False for a
/// row that is not found.
pub(in super::super) fn conflict_not_carried(
    connection: &Connection,
    repository_id: i64,
    operation_ulid: &str,
) -> Result<bool, RepositoryError> {
    let row: Option<i64> = connection
        .query_row(
            "SELECT configuration_generation FROM remote_operation_records WHERE repository_id=?1 AND operation_ulid=?2",
            params![repository_id, operation_ulid],
            |row| row.get(0),
        )
        .optional()
        .map_err(|_| recovery_required())?;
    match row {
        Some(generation) => Ok(!conflict_generation_accepted(
            connection,
            repository_id,
            generation,
        )?),
        None => Ok(false),
    }
}

/// Whether the operation row `record_id` ever held a conflict.
pub(in super::super) fn has_conflict_history(
    connection: &Connection,
    record_id: i64,
) -> Result<bool, RepositoryError> {
    connection
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM remote_integration_steps WHERE operation_record_id=?1 AND conflict_digest IS NOT NULL)",
            [record_id],
            |row| row.get(0),
        )
        .map_err(|_| recovery_required())
}

/// Whether the step `ordinal` of window `window_number` of the operation
/// `operation_ulid` was given up.
pub(in super::super) fn step_given_up(
    connection: &Connection,
    operation_ulid: &str,
    window_number: u32,
    ordinal: u8,
) -> Result<bool, RepositoryError> {
    connection
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM remote_conflict_give_ups WHERE operation_ulid=?1 AND window_number=?2 AND ordinal=?3)",
            params![operation_ulid, i64::from(window_number), i64::from(ordinal)],
            |row| row.get(0),
        )
        .map_err(|_| recovery_required())
}

/// The recorded worktree digests, by the digest of each path.
pub(super) type WrittenDigests = Vec<([u8; 32], [u8; 32])>;

/// The digest of a conflicted path's worktree file, by the path's bytes.
pub(super) type WrittenPaths = Vec<(Vec<u8>, [u8; 32])>;

/// Records the digest of each conflicted path's worktree file as the install
/// of the merge wrote it, so that a give-up can prove the file is untouched.
/// One record per step: a step that has one keeps it.
pub(super) fn record_conflict_written_paths(
    tx: &Transaction<'_>,
    record: &StoredRemoteOperation,
    window_number: u32,
    ordinal: u8,
    paths: &[(Vec<u8>, [u8; 32])],
) -> Result<(), RepositoryError> {
    let step = integration_step_in_window(tx, record.id, window_number, ordinal)?
        .ok_or_else(recovery_required)?;
    if step.phase != IntegrationStepPhase::Applying {
        return Err(recovery_required());
    }
    let operation = record.operation_id.to_string();
    for (path, digest) in paths {
        tx.execute(
            "INSERT OR IGNORE INTO remote_conflict_written_paths(operation_ulid,window_number,ordinal,path_digest,worktree_digest) VALUES(?1,?2,?3,?4,?5)",
            params![operation, i64::from(window_number), i64::from(ordinal), blake3::hash(path).as_bytes().as_slice(), digest.as_slice()],
        )
        .map_err(|_| recovery_required())?;
    }
    Ok(())
}

/// The worktree digests the install recorded of a step's conflicted paths,
/// by the digest of the path; empty for a conflict installed before they were recorded.
pub(super) fn conflict_written_paths(
    connection: &Connection,
    operation_ulid: &str,
    window_number: u32,
    ordinal: u8,
) -> Result<WrittenDigests, RepositoryError> {
    connection
        .prepare("SELECT path_digest,worktree_digest FROM remote_conflict_written_paths WHERE operation_ulid=?1 AND window_number=?2 AND ordinal=?3 ORDER BY path_digest")
        .and_then(|mut statement| {
            statement
                .query_map(
                    params![operation_ulid, i64::from(window_number), i64::from(ordinal)],
                    |row| Ok((row.get::<_, Vec<u8>>(0)?, row.get::<_, Vec<u8>>(1)?)),
                )?
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(|_| recovery_required())?
        .into_iter()
        .map(|(path, digest)| Ok((
                path.try_into().map_err(|_| recovery_required())?,
                digest.try_into().map_err(|_| recovery_required())?,
            )))
        .collect()
}

/// The step's recorded merge metadata is retired: its members were removed
/// by the give-up, each with the digest the operation recorded of it.
pub(super) fn retire_integration_merge_metadata(
    tx: &Transaction<'_>,
    operation_ulid: &str,
    window_number: u32,
    ordinal: u8,
) -> Result<(), RepositoryError> {
    tx.execute(
        "UPDATE remote_integration_merge_metadata SET phase='retired' WHERE phase!='retired' AND integration_step_id=(SELECT step.id FROM remote_integration_steps step JOIN remote_operation_records operation ON operation.id=step.operation_record_id WHERE operation.operation_ulid=?1 AND step.window_number=?2 AND step.ordinal=?3)",
        params![operation_ulid, i64::from(window_number), i64::from(ordinal)],
    )
    .map_err(|_| recovery_required())?;
    Ok(())
}

/// Records that the conflict step was given up by `request_ulid` at `at`.
/// Idempotent: a step already given up keeps its first record.
pub(in super::super) fn record_conflict_give_up(
    tx: &Transaction<'_>,
    operation_ulid: &str,
    window_number: u32,
    ordinal: u8,
    request_ulid: &str,
    at: i64,
) -> Result<(), RepositoryError> {
    tx.execute(
        "INSERT OR IGNORE INTO remote_conflict_give_ups(operation_ulid,window_number,ordinal,request_ulid,given_up_at) VALUES(?1,?2,?3,?4,?5)",
        params![operation_ulid, i64::from(window_number), i64::from(ordinal), request_ulid, at],
    )
    .map_err(|_| recovery_required())?;
    Ok(())
}

/// The association's own migration step: a registry made before it gains
/// the table, empty, on open, and one that has it is left as it is.
fn migrate_resolution_owners(tx: &Transaction<'_>) -> Result<(), RepositoryError> {
    tx.execute_batch(RESOLUTION_OWNERS_SCHEMA)
        .map_err(|_| recovery_required())
}

const RETIRED_CONTEXT_SCHEMA: &str = "CREATE TABLE retired_contexts (
    repository_id INTEGER NOT NULL REFERENCES repositories(id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK(kind IN ('document','ticket')),
    item_id TEXT NOT NULL CHECK(length(item_id)=26),
    operation_id TEXT NOT NULL CHECK(length(operation_id)=26),
    retired_oid TEXT NOT NULL CHECK(length(retired_oid)=40 AND retired_oid NOT GLOB '*[^0-9a-f]*' AND retired_oid!='0000000000000000000000000000000000000000'),
    PRIMARY KEY(repository_id,kind,item_id)
)";

const CONTEXT_PUBLICATION_INDEX: &str = "CREATE INDEX remote_context_publication_evidence ON remote_operation_records(repository_id,configuration_generation,kind,item_id,id DESC) WHERE action='synchronize_context'";
fn migrate_context_publication_index(tx: &Transaction<'_>) -> Result<(), RepositoryError> {
    let marked:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM registry_migrations WHERE name='cycle_09_context_publication_evidence')",[],|r|r.get(0)).map_err(|_|recovery_required())?;
    if !marked {
        let exists:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name='remote_context_publication_evidence')",[],|r|r.get(0)).map_err(|_|recovery_required())?;
        if exists {
            return Err(recovery_required());
        }
        tx.execute_batch(CONTEXT_PUBLICATION_INDEX)
            .map_err(|_| recovery_required())?;
        tx.execute(
            "INSERT INTO registry_migrations(name) VALUES('cycle_09_context_publication_evidence')",
            [],
        )
        .map_err(|_| recovery_required())?;
    }
    validate_schema_object(
        tx,
        "INDEX",
        "remote_context_publication_evidence",
        CONTEXT_PUBLICATION_INDEX,
    )
}

fn migrate_retired_contexts(tx: &Transaction<'_>) -> Result<(), RepositoryError> {
    tx.execute_batch("CREATE TABLE IF NOT EXISTS registry_migrations (name TEXT PRIMARY KEY);")
        .map_err(|_| recovery_required())?;
    let migrated:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM registry_migrations WHERE name='cycle_09_retired_contexts')",[],|r|r.get(0)).map_err(|_|recovery_required())?;
    let exists: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name='retired_contexts')",
            [],
            |r| r.get(0),
        )
        .map_err(|_| recovery_required())?;
    if !exists {
        if migrated {
            return Err(recovery_required());
        }
        tx.execute_batch(RETIRED_CONTEXT_SCHEMA)
            .map_err(|_| recovery_required())?;
    }
    validate_schema_object(tx, "TABLE", "retired_contexts", RETIRED_CONTEXT_SCHEMA)?;
    if !migrated {
        tx.execute(
            "INSERT INTO registry_migrations(name) VALUES('cycle_09_retired_contexts')",
            [],
        )
        .map_err(|_| recovery_required())?;
    }
    Ok(())
}

fn read_retired_contexts(
    db: &Connection,
    repository_id: i64,
) -> Result<Vec<(AuthoringKind, ItemId)>, RepositoryError> {
    let rows=db.prepare("SELECT kind,item_id,operation_id,retired_oid FROM retired_contexts WHERE repository_id=?1 ORDER BY kind,item_id")
        .and_then(|mut q|q.query_map([repository_id],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,String>(3)?)))?.collect::<Result<Vec<_>,_>>()).map_err(|_|recovery_required())?;
    rows.into_iter()
        .map(|(kind, item, operation, retired)| {
            let kind = match kind.as_str() {
                "document" => AuthoringKind::Document,
                "ticket" => AuthoringKind::Ticket,
                _ => return Err(recovery_required()),
            };
            let item_id: ItemId = item.parse().map_err(|_| recovery_required())?;
            let operation_id = crate::repository::OperationId::parse(&operation)
                .map_err(|_| recovery_required())?;
            let retired_oid = oid(Some(retired))?.ok_or_else(recovery_required)?;
            if item_id.to_string() != item
                || operation_id.to_string() != operation
                || retired_oid.is_zero()
            {
                return Err(recovery_required());
            }
            Ok((kind, item_id))
        })
        .collect()
}

// These historical catalogs have the same frozen table/owner shape. Keep each
// source enum literal independent of the current enum: an upgrade must never
// legitimize a row its actual source CHECK forbade.
macro_rules! poll_disposition_catalog {
    ($values:literal) => { concat!(r#"
    CREATE TABLE remote_poll_dispositions (
        repository_id INTEGER NOT NULL REFERENCES repositories(id) ON DELETE CASCADE,
        operation_ulid TEXT NOT NULL,
        ordinal INTEGER NOT NULL CHECK(ordinal >= 0),
        classification TEXT NOT NULL CHECK(classification IN ('primary','context','malformed')),
        remote_ref TEXT,
        kind TEXT CHECK(kind IN ('document','ticket')),
        item_id TEXT,
        disposition TEXT NOT NULL CHECK(disposition IN ("#, $values, r#")),
        before_oid TEXT CHECK(length(before_oid)=40 AND before_oid NOT GLOB '*[^0-9a-f]*'),
        after_oid TEXT CHECK(length(after_oid)=40 AND after_oid NOT GLOB '*[^0-9a-f]*'),
        observed_at INTEGER NOT NULL CHECK(typeof(observed_at)='integer' AND observed_at BETWEEN 0 AND 253402300799),
        PRIMARY KEY(repository_id,ordinal), UNIQUE(repository_id,remote_ref),
        FOREIGN KEY(repository_id,operation_ulid) REFERENCES remote_operation_records(repository_id,operation_ulid) ON DELETE CASCADE,
        CHECK((classification='context')=(kind IS NOT NULL)),
        CHECK((kind IS NULL)=(item_id IS NULL)),
        CHECK((classification='malformed')=(remote_ref IS NULL))
    );
    CREATE TRIGGER remote_poll_disposition_owner_immutable BEFORE UPDATE OF repository_id,operation_ulid,action,poll_kind ON remote_operation_records WHEN EXISTS(SELECT 1 FROM remote_poll_dispositions WHERE repository_id=OLD.repository_id AND operation_ulid=OLD.operation_ulid) BEGIN SELECT RAISE(ABORT,'immutable disposition owner'); END;
"#) };
}
const POLL_DISPOSITION_SCHEMA_15: &str = poll_disposition_catalog!(
    "'current','fast_forwarded','local_ahead','diverged','dirty','conflicted','inaccessible','materialized','nonconforming','blocked_by_local_state','materialization_incomplete','malformed','remotely_deleted','history_unknown','not_reached'"
);
const POLL_DISPOSITION_SCHEMA_16: &str = poll_disposition_catalog!(
    "'current','fast_forwarded','local_ahead','diverged','dirty','conflicted','inaccessible','materialized','nonconforming','blocked_by_local_state','materialization_incomplete','malformed','remotely_deleted','history_unknown','unpublished','not_reached'"
);
const POLL_DISPOSITION_SCHEMA_17: &str = poll_disposition_catalog!(
    "'current','fast_forwarded','local_ahead','diverged','dirty','conflicted','inaccessible','materialized','nonconforming','blocked_by_local_state','materialization_incomplete','malformed','remotely_deleted','closed','promoted','history_unknown','not_reached'"
);
const POLL_DISPOSITION_SCHEMA_18: &str = poll_disposition_catalog!(
    "'current','fast_forwarded','local_ahead','diverged','dirty','conflicted','inaccessible','materialized','nonconforming','blocked_by_local_state','materialization_incomplete','malformed','remotely_deleted','closed','promoted','history_unknown','unpublished','not_reached'"
);
const POLL_DISPOSITION_SCHEMA: &str = poll_disposition_catalog!(
    "'current','fast_forwarded','local_ahead','diverged','dirty','conflicted','inaccessible','materialized','nonconforming','blocked_by_local_state','materialization_incomplete','malformed','remotely_deleted','closed','promoted','history_unknown','unpublished','not_reached','merged','unheld'"
);
const POLL_DISPOSITION_UNPUBLISHED_MARKER: &str = "remote_poll_dispositions_unpublished_v1";
const POLL_DISPOSITION_MERGED_MARKER: &str = "wave_06_poll_dispositions_merged_v1";
const POLL_DISPOSITION_OBJECTS: &[(&str, &str)] = &[
    ("TABLE", "remote_poll_dispositions"),
    ("TRIGGER", "remote_poll_disposition_owner_immutable"),
];
fn validate_poll_disposition_schema(db: &Connection) -> Result<(), RepositoryError> {
    validate_poll_disposition_envelope(db, POLL_DISPOSITION_SCHEMA)
}
fn validate_poll_disposition_envelope(
    db: &Connection,
    schema: &str,
) -> Result<(), RepositoryError> {
    for &(kind, name) in POLL_DISPOSITION_OBJECTS {
        let actual: String = db
            .query_row(
                "SELECT sql FROM sqlite_master WHERE type=?1 AND name=?2",
                params![kind.to_ascii_lowercase(), name],
                |r| r.get(0),
            )
            .map_err(|_| recovery_required())?;
        let expected = schema_object_sql(schema, kind, name).ok_or_else(recovery_required)?;
        if normalized_poll_schema_sql(&actual)
            != normalized_poll_schema_sql(expected.trim_end_matches(';'))
        {
            return Err(recovery_required());
        }
    }
    validate_poll_disposition_dependencies(db)
}

fn validate_poll_disposition_dependencies(db: &Connection) -> Result<(), RepositoryError> {
    const TABLE: &str = "remote_poll_dispositions";
    let mut query = db
        .prepare("SELECT type,name,tbl_name,sql FROM sqlite_master")
        .map_err(|_| recovery_required())?;
    let objects = query
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, Option<String>>(3)?,
            ))
        })
        .map_err(|_| recovery_required())?;
    for object in objects {
        let (kind, name, table, sql) = object.map_err(|_| recovery_required())?;
        // The exact table DDL above accounts for its two implicit constraint
        // indexes. The only supported external reference is the exact immutable
        // owner trigger, also checked above; never silently discard attachments.
        let implicit = kind == "index"
            && sql.is_none()
            && matches!(
                name.as_str(),
                "sqlite_autoindex_remote_poll_dispositions_1"
                    | "sqlite_autoindex_remote_poll_dispositions_2"
            );
        let owner = kind == "trigger" && name == "remote_poll_disposition_owner_immutable";
        if !implicit
            && !owner
            && ((matches!(kind.as_str(), "index" | "trigger")
                && table.eq_ignore_ascii_case(TABLE))
                // Conservative reference detection handles SQLite's ASCII case
                // and all identifier quoting without interpreting unknown SQL.
                || (matches!(kind.as_str(), "trigger" | "view")
                    && sql.is_some_and(|sql| sql.to_ascii_lowercase().contains(TABLE))))
        {
            return Err(recovery_required());
        }
    }
    // Scan definitions, not child rows: even an empty incoming FK would be
    // retargeted by RENAME. A populated CASCADE could lose evidence on DROP.
    let incoming: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master m JOIN pragma_foreign_key_list(m.name) fk WHERE m.type='table' AND fk.\"table\"=?1 COLLATE NOCASE)",
        [TABLE], |row| row.get(0),
    ).map_err(|_| recovery_required())?;
    if incoming {
        return Err(recovery_required());
    }
    Ok(())
}

fn normalized_poll_schema_sql(sql: &str) -> String {
    // SQL keywords/spacing may vary, but CHECK/trigger string literals must
    // match exactly. Folding literal case would accept a different enum.
    let mut quoted = false;
    sql.chars()
        .filter_map(|character| {
            if character == '\'' {
                quoted = !quoted;
            }
            if quoted || character == '\'' {
                Some(character)
            } else if character.is_whitespace() {
                None
            } else {
                Some(character.to_ascii_lowercase())
            }
        })
        .collect()
}
fn migrate_poll_dispositions(tx: &Transaction<'_>) -> Result<(), RepositoryError> {
    let objects:i64=tx.query_row("SELECT count(*) FROM sqlite_master WHERE name IN ('remote_poll_dispositions','remote_poll_disposition_owner_immutable')",[],|r|r.get(0)).map_err(|_|recovery_required())?;
    let cols = tx
        .prepare("PRAGMA table_info(remote_operation_records)")
        .and_then(|mut q| {
            q.query_map([], |r| r.get::<_, String>(1))?
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(|_| recovery_required())?;
    let names = ["poll_completed_at", "poll_next_eligible_at"];
    let columns = names
        .iter()
        .filter(|name| cols.iter().any(|c| c == **name))
        .count();
    // Objects and replay columns are one recognizable envelope. Either missing
    // pair is evidence loss, not an older registry eligible for empty recreation.
    if !((objects == 0 && columns == 0) || (objects == 2 && columns == 2)) {
        return Err(recovery_required());
    }
    let has_markers = super::super::recovery::has_table(tx, "registry_migrations")
        .map_err(|_| recovery_required())?;
    let marker = |name: &str| -> Result<bool, RepositoryError> {
        if !has_markers {
            return Ok(false);
        }
        tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM registry_migrations WHERE name=?1)",
            [name],
            |r| r.get::<_, bool>(0),
        )
        .map_err(|_| recovery_required())
    };
    let marked = marker(POLL_DISPOSITION_UNPUBLISHED_MARKER)?;
    let merged_marked = marker(POLL_DISPOSITION_MERGED_MARKER)?;
    if objects == 0 {
        if marked || merged_marked {
            return Err(recovery_required());
        }
        validate_poll_disposition_dependencies(tx)?;
        tx.execute_batch(POLL_DISPOSITION_SCHEMA)
            .map_err(|_| recovery_required())?;
        for name in names {
            tx.execute_batch(&format!("ALTER TABLE remote_operation_records ADD COLUMN {name} INTEGER CHECK({name} IS NULL OR (typeof({name})='integer' AND {name} BETWEEN 0 AND 253402300799))")).map_err(|_|recovery_required())?;
        }
        // Only a genuine pre-envelope row may use the historical updated_at
        // completion fallback. Freeze it once during migration; its original
        // retry deadline is unknown and remains NULL. New rows never infer it.
        tx.execute("UPDATE remote_operation_records SET poll_completed_at=updated_at WHERE action='poll' AND poll_kind='update' AND phase IN ('completed','cancelled','failed','interrupted')",[]).map_err(|_|recovery_required())?;
    } else {
        validate_poll_time_columns(tx)?;
        // Each frozen catalog with the pair of markers it carries: the
        // `unpublished` marker came with 16 and 18, the `merged` marker only
        // with the current catalog.
        let (source, source_marked, source_merged) = [
            (POLL_DISPOSITION_SCHEMA, true, true),
            (POLL_DISPOSITION_SCHEMA_18, true, false),
            (POLL_DISPOSITION_SCHEMA_15, false, false),
            (POLL_DISPOSITION_SCHEMA_16, true, false),
            (POLL_DISPOSITION_SCHEMA_17, false, false),
        ]
        .into_iter()
        .find(|(schema, _, _)| validate_poll_disposition_envelope(tx, schema).is_ok())
        .ok_or_else(recovery_required)?;
        if marked != source_marked || merged_marked != source_merged {
            return Err(recovery_required());
        }
        // Only trusted frozen catalog text supplies this IN list. Match source
        // membership before any DDL, including marked upstream16 -> combined18.
        let values = source
            .split_once("disposition IN (")
            .and_then(|(_, rest)| rest.split_once("))").map(|(values, _)| values))
            .ok_or_else(recovery_required)?;
        let invalid: bool = tx.query_row(&format!("SELECT EXISTS(SELECT 1 FROM remote_poll_dispositions WHERE disposition IS NULL OR disposition NOT IN ({values}))"), [], |r| r.get(0)).map_err(|_| recovery_required())?;
        if invalid {
            return Err(recovery_required());
        }
        if source != POLL_DISPOSITION_SCHEMA {
            tx.execute_batch("DROP TRIGGER remote_poll_disposition_owner_immutable; ALTER TABLE remote_poll_dispositions RENAME TO remote_poll_dispositions_old;").map_err(|_|recovery_required())?;
            tx.execute_batch(POLL_DISPOSITION_SCHEMA)
                .map_err(|_| recovery_required())?;
            tx.execute_batch("INSERT INTO remote_poll_dispositions SELECT * FROM remote_poll_dispositions_old; DROP TABLE remote_poll_dispositions_old;").map_err(|_|recovery_required())?;
        }
    }
    tx.execute_batch("CREATE TABLE IF NOT EXISTS registry_migrations (name TEXT PRIMARY KEY);")
        .map_err(|_| recovery_required())?;
    for (name, present) in [
        (POLL_DISPOSITION_UNPUBLISHED_MARKER, marked),
        (POLL_DISPOSITION_MERGED_MARKER, merged_marked),
    ] {
        if !present {
            tx.execute("INSERT INTO registry_migrations(name) VALUES(?1)", [name])
                .map_err(|_| recovery_required())?;
        }
    }
    validate_poll_disposition_schema(tx)?;
    Ok(())
}

fn validate_poll_time_columns(db: &Connection) -> Result<(), RepositoryError> {
    let sql: String = db
        .query_row(
            "SELECT sql FROM sqlite_master WHERE type='table' AND name='remote_operation_records'",
            [],
            |r| r.get(0),
        )
        .map_err(|_| recovery_required())?;
    let sql = normalized_poll_schema_sql(&sql);
    let definitions = sql
        .split_once('(')
        .and_then(|(_, body)| body.strip_suffix(')'))
        .ok_or_else(recovery_required)?;
    // Split only top-level column definitions, respecting SQL string literals
    // and nested CHECK expressions. A name alone is not the paired envelope.
    let mut depth = 0;
    let mut quoted = false;
    let mut start = 0;
    let mut columns = Vec::new();
    for (at, byte) in definitions.bytes().enumerate() {
        match byte {
            b'\'' => quoted = !quoted,
            b'(' if !quoted => depth += 1,
            b')' if !quoted => depth -= 1,
            b',' if !quoted && depth == 0 => {
                columns.push(&definitions[start..at]);
                start = at + 1;
            }
            _ => {}
        }
    }
    columns.push(&definitions[start..]);
    for name in ["poll_completed_at", "poll_next_eligible_at"] {
        let expected = format!(
            "{name}integercheck({name}isnullor(typeof({name})='integer'and{name}between0and253402300799))"
        );
        if !columns.contains(&expected.as_str()) {
            return Err(recovery_required());
        }
    }
    Ok(())
}

pub(super) fn record_poll_completion(
    tx: &Transaction<'_>,
    id: i64,
    op: crate::repository::OperationId,
    at: i64,
) -> Result<(), RepositoryError> {
    poll_time(Some(at))?;
    tx.execute("UPDATE remote_operation_records SET poll_completed_at=?3,poll_next_eligible_at=(SELECT next_eligible_at FROM remote_polling_state WHERE repository_id=?1) WHERE repository_id=?1 AND operation_ulid=?2 AND poll_kind='update'",params![id,op.to_string(),at]).map_err(|_|recovery_required())?;
    Ok(())
}
#[cfg(test)]
type DispositionInsertHook = Box<dyn FnOnce(&Transaction<'_>, i64) -> Result<(), RepositoryError>>;
#[cfg(test)]
thread_local! {
    static DISPOSITION_INSERT_HOOKS: std::cell::RefCell<std::collections::BTreeMap<(String, usize), DispositionInsertHook>> = const { std::cell::RefCell::new(std::collections::BTreeMap::new()) };
}
#[cfg(test)]
pub(super) fn set_disposition_insert_hook(
    operation: crate::repository::OperationId,
    ordinal: usize,
    hook: impl FnOnce(&Transaction<'_>, i64) -> Result<(), RepositoryError> + 'static,
) {
    assert!(
        DISPOSITION_INSERT_HOOKS
            .with(|hooks| hooks
                .borrow_mut()
                .insert((operation.to_string(), ordinal), Box::new(hook)))
            .is_none()
    );
}
#[cfg(test)]
pub(super) fn disposition_insert_hook_pending(
    operation: crate::repository::OperationId,
    ordinal: usize,
) -> bool {
    DISPOSITION_INSERT_HOOKS.with(|hooks| {
        hooks
            .borrow()
            .contains_key(&(operation.to_string(), ordinal))
    })
}

#[cfg_attr(not(test), allow(dead_code))]
pub(super) fn replace_poll_dispositions(
    tx: &Transaction<'_>,
    id: i64,
    op: crate::repository::OperationId,
    rows: &[super::poll::PollTargetReport],
    at: i64,
) -> Result<(), RepositoryError> {
    replace_poll_dispositions_with_insert_check(tx, id, op, rows, at, || Ok(()))
}

pub(super) fn replace_poll_dispositions_with_insert_check(
    tx: &Transaction<'_>,
    id: i64,
    op: crate::repository::OperationId,
    rows: &[super::poll::PollTargetReport],
    at: i64,
    mut before_first_insert: impl FnMut() -> Result<(), RepositoryError>,
) -> Result<(), RepositoryError> {
    tx.execute(
        "DELETE FROM remote_poll_dispositions WHERE repository_id=?1",
        [id],
    )
    .map_err(|_| recovery_required())?;
    for (ordinal, row) in rows.iter().enumerate() {
        let classification = if row.kind.is_some() {
            "context"
        } else if row.target.is_some() {
            "primary"
        } else {
            "malformed"
        };
        #[cfg(test)]
        if let Some(hook) = DISPOSITION_INSERT_HOOKS
            .with(|hooks| hooks.borrow_mut().remove(&(op.to_string(), ordinal)))
        {
            hook(tx, id)?;
        }
        if ordinal == 0 {
            before_first_insert()?;
        }
        tx.execute("INSERT INTO remote_poll_dispositions(repository_id,operation_ulid,ordinal,classification,remote_ref,kind,item_id,disposition,before_oid,after_oid,observed_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",params![id,op.to_string(),ordinal as i64,classification,row.target.as_ref().map(RemoteRefTarget::remote_ref),row.kind.map(|k|crate::repository::authoring_kind_segment(&k)),row.item_id.as_ref().map(ToString::to_string),disposition_name(row.disposition),row.before_oid.map(|o|o.to_string()),row.after_oid.map(|o|o.to_string()),at]).map_err(|_|recovery_required())?;
    }
    Ok(())
}
pub(super) fn update_poll_disposition(
    tx: &Transaction<'_>,
    id: i64,
    op: crate::repository::OperationId,
    ordinal: usize,
    row: &super::poll::PollTargetReport,
) -> Result<(), RepositoryError> {
    if tx.execute("UPDATE remote_poll_dispositions SET disposition=?4,before_oid=?5,after_oid=?6 WHERE repository_id=?1 AND operation_ulid=?2 AND ordinal=?3",params![id,op.to_string(),ordinal as i64,disposition_name(row.disposition),row.before_oid.map(|o|o.to_string()),row.after_oid.map(|o|o.to_string())]).map_err(|_|recovery_required())?!=1 { return Err(recovery_required()); }
    Ok(())
}
fn disposition_name(d: super::poll::PollDisposition) -> &'static str {
    use super::poll::PollDisposition::*;
    match d {
        Current => "current",
        FastForwarded => "fast_forwarded",
        LocalAhead => "local_ahead",
        Diverged => "diverged",
        Dirty => "dirty",
        Conflicted => "conflicted",
        Inaccessible => "inaccessible",
        Materialized => "materialized",
        Nonconforming => "nonconforming",
        BlockedByLocalState => "blocked_by_local_state",
        MaterializationIncomplete => "materialization_incomplete",
        Malformed => "malformed",
        RemotelyDeleted => "remotely_deleted",
        Closed => "closed",
        Promoted => "promoted",
        HistoryUnknown => "history_unknown",
        Unpublished => "unpublished",
        NotReached => "not_reached",
        Merged => "merged",
        Unheld => "unheld",
    }
}
fn disposition(value: &str) -> Result<super::poll::PollDisposition, RepositoryError> {
    use super::poll::PollDisposition::*;
    Ok(match value {
        "current" => Current,
        "fast_forwarded" => FastForwarded,
        "local_ahead" => LocalAhead,
        "diverged" => Diverged,
        "dirty" => Dirty,
        "conflicted" => Conflicted,
        "inaccessible" => Inaccessible,
        "materialized" => Materialized,
        "nonconforming" => Nonconforming,
        "blocked_by_local_state" => BlockedByLocalState,
        "materialization_incomplete" => MaterializationIncomplete,
        "malformed" => Malformed,
        "remotely_deleted" => RemotelyDeleted,
        "closed" => Closed,
        "promoted" => Promoted,
        "history_unknown" => HistoryUnknown,
        "unpublished" => Unpublished,
        "not_reached" => NotReached,
        "merged" => Merged,
        "unheld" => Unheld,
        _ => return Err(recovery_required()),
    })
}
pub(super) fn read_poll_dispositions(
    db: &Connection,
    id: i64,
) -> Result<Vec<super::poll::PollTargetReport>, RepositoryError> {
    let rows=db.prepare("SELECT d.operation_ulid,d.ordinal,d.classification,d.remote_ref,d.kind,d.item_id,d.disposition,d.before_oid,d.after_oid,d.observed_at,o.remote_name,o.primary_branch,o.action,o.poll_kind FROM remote_poll_dispositions d LEFT JOIN remote_operation_records o ON o.repository_id=d.repository_id AND o.operation_ulid=d.operation_ulid WHERE d.repository_id=?1 ORDER BY d.ordinal")
        .and_then(|mut q|q.query_map([id],|r|Ok((r.get::<_,String>(0)?,r.get::<_,i64>(1)?,r.get::<_,String>(2)?,r.get::<_,Option<String>>(3)?,r.get::<_,Option<String>>(4)?,r.get::<_,Option<String>>(5)?,r.get::<_,String>(6)?,r.get::<_,Option<String>>(7)?,r.get::<_,Option<String>>(8)?,r.get::<_,i64>(9)?,r.get::<_,String>(10)?,r.get::<_,String>(11)?,r.get::<_,String>(12)?,r.get::<_,Option<String>>(13)?)))?.collect::<Result<Vec<_>,_>>()).map_err(|_|recovery_required())?;
    let mut result = Vec::new();
    let mut operation = None;
    for (
        op,
        ordinal,
        class,
        reference,
        kind,
        item,
        d,
        before,
        after,
        at,
        remote,
        primary,
        action,
        poll_kind,
    ) in rows
    {
        crate::repository::OperationId::parse(&op).map_err(|_| recovery_required())?;
        if ordinal != result.len() as i64
            || operation.as_ref().is_some_and(|old| old != &op)
            || action != "poll"
            || poll_kind.as_deref() != Some("update")
        {
            return Err(recovery_required());
        }
        operation = Some(op);
        poll_time(Some(at))?;
        let plan = RemoteRefPlan::from_configuration(&remote, &primary)
            .map_err(|_| recovery_required())?;
        let (target, kind, item_id) = match (class.as_str(), reference, kind, item) {
            ("primary", Some(r), None, None) if r == plan.primary().remote_ref() => {
                (Some(plan.primary().clone()), None, None)
            }
            ("context", Some(r), Some(k), Some(i)) => {
                let kind = match k.as_str() {
                    "document" => AuthoringKind::Document,
                    "ticket" => AuthoringKind::Ticket,
                    _ => return Err(recovery_required()),
                };
                let item = i.parse::<ItemId>().map_err(|_| recovery_required())?;
                let target = plan.context(kind, &item);
                if target.remote_ref() != r {
                    return Err(recovery_required());
                }
                (Some(target), Some(kind), Some(item))
            }
            ("malformed", None, None, None) => (None, None, None),
            _ => return Err(recovery_required()),
        };
        result.push(super::poll::PollTargetReport {
            target,
            kind,
            item_id,
            disposition: disposition(&d)?,
            before_oid: oid(before)?,
            after_oid: oid(after)?,
        });
    }
    Ok(result)
}
pub(super) fn poll_completion_metadata(
    db: &Connection,
    id: i64,
    op: crate::repository::OperationId,
) -> Result<(OffsetDateTime, Option<OffsetDateTime>, bool), RepositoryError> {
    let (at,next,latest):(Option<i64>,Option<i64>,bool)=db.query_row("SELECT poll_completed_at,poll_next_eligible_at,EXISTS(SELECT 1 FROM remote_poll_dispositions WHERE repository_id=?1 AND operation_ulid=?2) FROM remote_operation_records WHERE repository_id=?1 AND operation_ulid=?2",params![id,op.to_string()],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).map_err(|_|recovery_required())?;
    Ok((
        poll_time(at)?.ok_or_else(recovery_required)?,
        poll_time(next)?,
        latest,
    ))
}

const POLL_MATERIALIZATION_SCHEMA: &str = r#"
    CREATE TABLE remote_poll_materializations (
        repository_id INTEGER NOT NULL REFERENCES repositories(id) ON DELETE CASCADE,
        kind TEXT NOT NULL CHECK(kind IN ('document','ticket')),
        item_id TEXT NOT NULL CHECK(length(item_id)=26 AND substr(item_id,1,1) BETWEEN '0' AND '7' AND item_id NOT GLOB '*[^0123456789ABCDEFGHJKMNPQRSTVWXYZ]*'),
        operation_ulid TEXT NOT NULL CHECK(length(operation_ulid)=26 AND substr(operation_ulid,1,1) BETWEEN '0' AND '7' AND operation_ulid NOT GLOB '*[^0123456789ABCDEFGHJKMNPQRSTVWXYZ]*'),
        target_oid TEXT NOT NULL CHECK(length(target_oid)=40 AND target_oid NOT GLOB '*[^0-9a-f]*'),
        step TEXT NOT NULL CHECK(step IN ('intended','branch_created','complete')),
        PRIMARY KEY(repository_id,kind,item_id),
        FOREIGN KEY(repository_id,operation_ulid) REFERENCES remote_operation_records(repository_id,operation_ulid) ON DELETE CASCADE
    );
    CREATE TRIGGER remote_poll_materialization_immutable BEFORE UPDATE OF repository_id,kind,item_id,operation_ulid,target_oid ON remote_poll_materializations BEGIN SELECT RAISE(ABORT,'immutable materialization intent'); END;
    CREATE TRIGGER remote_poll_materialization_forward BEFORE UPDATE OF step ON remote_poll_materializations WHEN NEW.step!='intended' AND (CASE OLD.step WHEN 'intended' THEN 0 WHEN 'branch_created' THEN 1 ELSE 2 END) > (CASE NEW.step WHEN 'intended' THEN 0 WHEN 'branch_created' THEN 1 ELSE 2 END) BEGIN SELECT RAISE(ABORT,'materialization step requires restart'); END;
    CREATE TRIGGER remote_poll_materialization_owner_immutable BEFORE UPDATE OF repository_id,operation_ulid,action,poll_kind ON remote_operation_records WHEN EXISTS(SELECT 1 FROM remote_poll_materializations WHERE repository_id=OLD.repository_id AND operation_ulid=OLD.operation_ulid) BEGIN SELECT RAISE(ABORT,'immutable materialization owner'); END;
"#;
const POLL_MATERIALIZATION_OBJECTS: &[(&str, &str)] = &[
    ("TABLE", "remote_poll_materializations"),
    ("TRIGGER", "remote_poll_materialization_immutable"),
    ("TRIGGER", "remote_poll_materialization_forward"),
    ("TRIGGER", "remote_poll_materialization_owner_immutable"),
];

fn validate_poll_materialization_schema(connection: &Connection) -> Result<(), RepositoryError> {
    for &(kind, name) in POLL_MATERIALIZATION_OBJECTS {
        validate_schema_object(
            connection,
            kind,
            name,
            schema_object_sql(POLL_MATERIALIZATION_SCHEMA, kind, name)
                .ok_or_else(recovery_required)?,
        )?;
    }
    Ok(())
}

fn migrate_poll_materializations(tx: &Transaction<'_>) -> Result<(), RepositoryError> {
    let present: i64 = tx.query_row("SELECT count(*) FROM sqlite_master WHERE name IN ('remote_poll_materializations','remote_poll_materialization_immutable','remote_poll_materialization_forward','remote_poll_materialization_owner_immutable')", [], |row| row.get(0)).map_err(|_| recovery_required())?;
    if present == 0 {
        tx.execute_batch(POLL_MATERIALIZATION_SCHEMA)
            .map_err(|_| recovery_required())?;
    } else if present != POLL_MATERIALIZATION_OBJECTS.len() as i64 {
        return Err(recovery_required());
    }
    validate_poll_materialization_schema(tx)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in super::super) enum MaterializationStep {
    Intended,
    BranchCreated,
    Complete,
}

impl MaterializationStep {
    fn name(self) -> &'static str {
        match self {
            Self::Intended => "intended",
            Self::BranchCreated => "branch_created",
            Self::Complete => "complete",
        }
    }
}

pub(in super::super) struct MaterializationIntent {
    pub kind: AuthoringKind,
    pub item_id: ItemId,
    pub operation_id: crate::repository::OperationId,
    pub oid: Oid,
    pub step: MaterializationStep,
}

fn parse_materialization(
    kind: String,
    item: String,
    operation: String,
    target: String,
    step: String,
) -> Result<MaterializationIntent, RepositoryError> {
    let kind = match kind.as_str() {
        "document" => AuthoringKind::Document,
        "ticket" => AuthoringKind::Ticket,
        _ => return Err(recovery_required()),
    };
    let item_id = item.parse::<ItemId>().map_err(|_| recovery_required())?;
    let operation_id =
        crate::repository::OperationId::parse(&operation).map_err(|_| recovery_required())?;
    let oid = oid(Some(target))?.ok_or_else(recovery_required)?;
    let step = match step.as_str() {
        "intended" => MaterializationStep::Intended,
        "branch_created" => MaterializationStep::BranchCreated,
        "complete" => MaterializationStep::Complete,
        _ => return Err(recovery_required()),
    };
    Ok(MaterializationIntent {
        kind,
        item_id,
        operation_id,
        oid,
        step,
    })
}

pub(in super::super) fn materialization_intents(
    connection: &Connection,
    repository_id: i64,
    item_id: &ItemId,
) -> Result<Vec<MaterializationIntent>, RepositoryError> {
    let rows = connection.prepare("SELECT kind,item_id,operation_ulid,target_oid,step FROM remote_poll_materializations WHERE repository_id=?1 AND item_id=?2")
        .and_then(|mut q| q.query_map(params![repository_id, item_id.to_string()], |r| Ok((r.get::<_, String>(0)?,r.get::<_, String>(1)?,r.get::<_, String>(2)?,r.get::<_, String>(3)?,r.get::<_, String>(4)?)))?.collect::<Result<Vec<_>, _>>()).map_err(|_| recovery_required())?;
    rows.into_iter()
        .map(|(k, i, o, t, s)| parse_materialization(k, i, o, t, s))
        .collect()
}

#[allow(dead_code)]
pub(super) fn insert_materialization(
    tx: &Transaction<'_>,
    repository_id: i64,
    kind: AuthoringKind,
    item_id: &ItemId,
    operation_id: crate::repository::OperationId,
    target: Oid,
) -> Result<(), RepositoryError> {
    let owner: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM remote_operation_records WHERE repository_id=?1 AND operation_ulid=?2 AND action='poll' AND poll_kind='update')", params![repository_id,operation_id.to_string()], |r| r.get(0)).map_err(|_| recovery_required())?;
    if !owner {
        return Err(recovery_required());
    }
    tx.execute("INSERT INTO remote_poll_materializations(repository_id,kind,item_id,operation_ulid,target_oid,step) VALUES(?1,?2,?3,?4,?5,'intended')", params![repository_id,crate::repository::authoring_kind_segment(&kind),item_id.to_string(),operation_id.to_string(),target.to_string()]).map_err(|_| recovery_required())?;
    Ok(())
}

#[allow(dead_code)]
pub(super) fn advance_materialization(
    tx: &Transaction<'_>,
    repository_id: i64,
    intent: &MaterializationIntent,
    step: MaterializationStep,
) -> Result<(), RepositoryError> {
    if tx.execute("UPDATE remote_poll_materializations SET step=?6 WHERE repository_id=?1 AND kind=?2 AND item_id=?3 AND operation_ulid=?4 AND target_oid=?5", params![repository_id,crate::repository::authoring_kind_segment(&intent.kind),intent.item_id.to_string(),intent.operation_id.to_string(),intent.oid.to_string(),step.name()]).map_err(|_| recovery_required())? != 1 { return Err(recovery_required()); }
    Ok(())
}

fn audit_poll_materializations(connection: &Connection) -> Result<(), RepositoryError> {
    validate_poll_materialization_schema(connection)?;
    let rows = connection.prepare("SELECT m.kind,m.item_id,m.operation_ulid,m.target_oid,m.step,o.action,o.poll_kind FROM remote_poll_materializations m LEFT JOIN remote_operation_records o ON m.repository_id=o.repository_id AND m.operation_ulid=o.operation_ulid")
        .and_then(|mut q| q.query_map([], |r| Ok((r.get::<_, String>(0)?,r.get::<_, String>(1)?,r.get::<_, String>(2)?,r.get::<_, String>(3)?,r.get::<_, String>(4)?,r.get::<_, Option<String>>(5)?,r.get::<_, Option<String>>(6)?)))?.collect::<Result<Vec<_>, _>>()).map_err(|_| recovery_required())?;
    for (k, i, o, t, s, action, kind) in rows {
        parse_materialization(k, i, o, t, s)?;
        if action.as_deref() != Some("poll") || kind.as_deref() != Some("update") {
            return Err(recovery_required());
        }
    }
    Ok(())
}

fn migrate_poll_attempt_times(transaction: &Transaction<'_>) -> Result<(), RepositoryError> {
    let columns = transaction
        .prepare("PRAGMA table_info(remote_polling_state)")
        .and_then(|mut query| {
            query
                .query_map([], |row| row.get::<_, String>(1))?
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(|_| recovery_required())?;
    let names = ["latest_attempt_at", "next_eligible_at"];
    let present = names
        .iter()
        .filter(|name| columns.iter().any(|column| column == **name))
        .count();
    if present == 1 {
        return Err(recovery_required());
    }
    if present == 0 {
        for name in names {
            transaction.execute_batch(&format!(
                "ALTER TABLE remote_polling_state ADD COLUMN {name} INTEGER CHECK({name} IS NULL OR (typeof({name})='integer' AND {name} BETWEEN 0 AND 253402300799))"
            )).map_err(|_| recovery_required())?;
        }
    }
    Ok(())
}

/// UTC seconds that can also be rendered by the existing RFC 3339 read contract.
fn poll_time(seconds: Option<i64>) -> Result<Option<OffsetDateTime>, RepositoryError> {
    seconds
        .map(|seconds| {
            if !(0..=253402300799).contains(&seconds) {
                return Err(recovery_required());
            }
            OffsetDateTime::from_unix_timestamp(seconds).map_err(|_| recovery_required())
        })
        .transpose()
}

const REMOTE_OPERATION_SCHEMA: &str = r#"        CREATE TABLE IF NOT EXISTS remote_operation_records (
            id INTEGER PRIMARY KEY,
            repository_id INTEGER NOT NULL REFERENCES repositories(id) ON DELETE CASCADE,
            operation_ulid TEXT NOT NULL, configuration_generation INTEGER NOT NULL CHECK(configuration_generation >= 0),
            remote_name TEXT NOT NULL, primary_branch TEXT NOT NULL,
            primary_ref TEXT NOT NULL, primary_tracking_ref TEXT NOT NULL,
            context_ref TEXT, context_tracking_ref TEXT, kind TEXT CHECK(kind IN ('document','ticket')),
            item_id TEXT, local_branch TEXT,
            action TEXT NOT NULL CHECK(action IN ('poll','synchronize_context','synchronize_primary','promote','close')),
            priority TEXT NOT NULL CHECK(priority IN ('poll','manual')),
            phase TEXT NOT NULL CHECK(phase IN ('reserved','advertising','persisting','fetch_prepared','fetch_observed','local_prepared','local_fast_forwarded','push_prepared','push_returned','push_verified','reconciling','completed','interrupted','cancelled','failed')),
            completed_step TEXT CHECK(completed_step IN ('before_transport','after_advertisement','between_observations','before_batch_commit','after_batch_commit','before_local_mutation','before_fetch','after_fetch','before_local_update','after_local_update','before_push','after_push_return','after_push_verification','before_discovery')),
            local_oid TEXT CHECK(length(local_oid)=40 AND local_oid NOT GLOB '*[^0-9a-f]*'),
            tracking_oid TEXT CHECK(length(tracking_oid)=40 AND tracking_oid NOT GLOB '*[^0-9a-f]*'),
            advertised_oid TEXT CHECK(length(advertised_oid)=40 AND advertised_oid NOT GLOB '*[^0-9a-f]*'),
            created_at INTEGER NOT NULL CHECK(created_at >= 0), updated_at INTEGER NOT NULL CHECK(updated_at >= created_at),
            outcome TEXT CHECK(outcome IN ('completed','configuration_required','selected_key_unavailable','unlock_required','host_approval_required','transport_unavailable','protocol_rejected','cancelled','repository_unavailable')),
            sync_checkpoint TEXT CHECK(sync_checkpoint IN ('fetch_prepared','fetch_observed','local_prepared','local_fast_forwarded','push_prepared','push_returned','push_verified','discovery_pending')),
            expected_oid TEXT CHECK(length(expected_oid)=40 AND expected_oid NOT GLOB '*[^0-9a-f]*'),
            primary_tracking_oid TEXT CHECK(length(primary_tracking_oid)=40 AND primary_tracking_oid NOT GLOB '*[^0-9a-f]*'),
            push_oid TEXT CHECK(length(push_oid)=40 AND push_oid NOT GLOB '*[^0-9a-f]*'),
            push_advertised_oid TEXT CHECK(length(push_advertised_oid)=40 AND push_advertised_oid NOT GLOB '*[^0-9a-f]*'),
            authoritative_kind TEXT CHECK(authoritative_kind IN ('published','already_current')),
            authoritative_oid TEXT CHECK(length(authoritative_oid)=40 AND authoritative_oid NOT GLOB '*[^0-9a-f]*'),
            index_pending INTEGER NOT NULL DEFAULT 0 CHECK(index_pending IN (0,1)),
            reconciliation_required INTEGER NOT NULL DEFAULT 0 CHECK(reconciliation_required IN (0,1)),
            CHECK((authoritative_kind IS NULL)=(authoritative_oid IS NULL)),
            CHECK(index_pending=0 OR authoritative_kind IS NOT NULL),
            UNIQUE(repository_id,operation_ulid),
            CHECK((context_ref IS NULL)=(context_tracking_ref IS NULL)),
            CHECK((context_ref IS NULL)=(kind IS NULL)), CHECK((kind IS NULL)=(item_id IS NULL)),
            CHECK((action IN ('poll','synchronize_primary'))=(context_ref IS NULL)),
            CHECK((action='poll')=(local_branch IS NULL))
        );
"#;
/// What a synchronization that stopped on an error that repeats says to
/// fix, kept beside its row so that the row's own envelope is unchanged.
/// It goes with the row, and is dropped when the operation is taken up
/// again.
const FAILURE_DETAIL_SCHEMA: &str = r#"        CREATE TABLE IF NOT EXISTS remote_operation_failure_details (
            repository_id INTEGER NOT NULL,
            operation_ulid TEXT NOT NULL,
            detail TEXT NOT NULL CHECK(length(detail) BETWEEN 1 AND 1024),
            PRIMARY KEY(repository_id,operation_ulid),
            FOREIGN KEY(repository_id,operation_ulid) REFERENCES remote_operation_records(repository_id,operation_ulid) ON DELETE CASCADE
        );
"#;
const REMOTE_OPERATION_INDEXES: &str = r#"        CREATE INDEX IF NOT EXISTS remote_operations_repository ON remote_operation_records(repository_id,phase,created_at);
        CREATE TRIGGER IF NOT EXISTS remote_operation_target_immutable BEFORE UPDATE OF
            repository_id,operation_ulid,configuration_generation,remote_name,primary_branch,primary_ref,primary_tracking_ref,context_ref,context_tracking_ref,kind,item_id,local_branch,action,priority,created_at
            ON remote_operation_records BEGIN SELECT RAISE(ABORT,'immutable remote operation target'); END;
        CREATE UNIQUE INDEX IF NOT EXISTS remote_active_reservation ON remote_operation_records(repository_id) WHERE phase IN ('reserved','advertising','persisting','fetch_prepared','fetch_observed','local_prepared','local_fast_forwarded','push_prepared','push_returned','push_verified','reconciling');
"#;

// A pinned pass cannot be deleted independently of its window. The deferred
// batch FK still permits the complete explicit repository-registration cascade.
const MERGE_EVIDENCE_SCHEMA: &str = r#"
        CREATE TABLE remote_integration_windows (
            operation_record_id INTEGER NOT NULL REFERENCES remote_operation_records(id) ON DELETE CASCADE,
            number INTEGER NOT NULL CHECK(number BETWEEN 0 AND 4294967295),
            configuration_generation INTEGER NOT NULL CHECK(configuration_generation >= 0),
            owner_epoch INTEGER NOT NULL CHECK(owner_epoch >= 0),
            kind TEXT NOT NULL CHECK(kind IN ('legacy','pinned')),
            observation_batch_id INTEGER REFERENCES remote_observation_batches(id) ON DELETE NO ACTION DEFERRABLE INITIALLY DEFERRED,
            local_oid TEXT CHECK(length(local_oid)=40 AND local_oid NOT GLOB '*[^0-9a-f]*'),
            primary_oid TEXT CHECK(length(primary_oid)=40 AND primary_oid NOT GLOB '*[^0-9a-f]*'),
            context_oid TEXT CHECK(length(context_oid)=40 AND context_oid NOT GLOB '*[^0-9a-f]*'),
            PRIMARY KEY(operation_record_id,number),
            CHECK((number=0 AND kind='legacy' AND observation_batch_id IS NULL AND local_oid IS NULL AND primary_oid IS NULL AND context_oid IS NULL) OR (number>0 AND kind='pinned' AND observation_batch_id IS NOT NULL AND local_oid IS NOT NULL AND primary_oid IS NOT NULL))
        );
        CREATE INDEX remote_integration_windows_batch ON remote_integration_windows(observation_batch_id);
        CREATE TABLE remote_integration_steps (
            id INTEGER PRIMARY KEY,
            operation_record_id INTEGER NOT NULL REFERENCES remote_operation_records(id) ON DELETE CASCADE,
            configuration_generation INTEGER NOT NULL CHECK(configuration_generation >= 0),
            owner_epoch INTEGER NOT NULL CHECK(owner_epoch >= 0),
            ordinal INTEGER NOT NULL CHECK(ordinal BETWEEN 0 AND 1),
            stage TEXT NOT NULL CHECK(stage IN ('context','primary')),
            local_oid TEXT NOT NULL CHECK(length(local_oid)=40 AND local_oid NOT GLOB '*[^0-9a-f]*'),
            incoming_oid TEXT NOT NULL CHECK(length(incoming_oid)=40 AND incoming_oid NOT GLOB '*[^0-9a-f]*'),
            baseline_tree_oid TEXT NOT NULL CHECK(length(baseline_tree_oid)=40 AND baseline_tree_oid NOT GLOB '*[^0-9a-f]*'),
            baseline_index_digest BLOB NOT NULL CHECK(typeof(baseline_index_digest)='blob' AND length(baseline_index_digest)=32),
            candidate_oid TEXT CHECK(length(candidate_oid)=40 AND candidate_oid NOT GLOB '*[^0-9a-f]*'),
            result_oid TEXT CHECK(length(result_oid)=40 AND result_oid NOT GLOB '*[^0-9a-f]*'),
            observed_tree_oid TEXT CHECK(length(observed_tree_oid)=40 AND observed_tree_oid NOT GLOB '*[^0-9a-f]*'),
            conflict_digest BLOB CHECK(conflict_digest IS NULL OR (typeof(conflict_digest)='blob' AND length(conflict_digest)=32)),
            phase TEXT NOT NULL CHECK(phase IN ('prepared','applying','conflict_pending','resolution_prepared','commit_prepared','applied','recovery_required')),
            window_number INTEGER NOT NULL DEFAULT 0 CHECK(window_number BETWEEN 0 AND 4294967295),
            FOREIGN KEY(operation_record_id,window_number) REFERENCES remote_integration_windows(operation_record_id,number) ON DELETE CASCADE,
            UNIQUE(operation_record_id,window_number,ordinal), UNIQUE(operation_record_id,window_number,stage),
            CHECK(phase!='conflict_pending' OR conflict_digest IS NOT NULL),
            CHECK(phase!='commit_prepared' OR candidate_oid IS NOT NULL),
            CHECK(phase!='applied' OR (result_oid IS NOT NULL AND observed_tree_oid IS NOT NULL))
        );
        CREATE INDEX remote_integration_steps_operation ON remote_integration_steps(operation_record_id,window_number,ordinal);
        CREATE INDEX remote_integration_steps_pending ON remote_integration_steps(operation_record_id) WHERE phase='conflict_pending';
        CREATE TABLE remote_identity_confirmations (
            id INTEGER PRIMARY KEY,
            confirmation_ulid TEXT NOT NULL UNIQUE,
            operation_record_id INTEGER NOT NULL REFERENCES remote_operation_records(id) ON DELETE CASCADE,
            configuration_generation INTEGER NOT NULL CHECK(configuration_generation >= 0),
            owner_epoch INTEGER NOT NULL CHECK(owner_epoch >= 0),
            input_digest BLOB NOT NULL CHECK(typeof(input_digest)='blob' AND length(input_digest)=32),
            configuration_digest BLOB NOT NULL CHECK(typeof(configuration_digest)='blob' AND length(configuration_digest)=32),
            phase TEXT NOT NULL CHECK(phase IN ('prepared','applying','applied','recovery_required')),
            applied_configuration_digest BLOB CHECK(applied_configuration_digest IS NULL OR (typeof(applied_configuration_digest)='blob' AND length(applied_configuration_digest)=32)),
            CHECK(phase!='applied' OR applied_configuration_digest IS NOT NULL)
        );
        CREATE INDEX remote_identity_confirmations_operation ON remote_identity_confirmations(operation_record_id);
        CREATE TABLE remote_resolution_attempts (
            id INTEGER PRIMARY KEY,
            attempt_ulid TEXT NOT NULL UNIQUE,
            operation_record_id INTEGER NOT NULL REFERENCES remote_operation_records(id) ON DELETE CASCADE,
            integration_step_id INTEGER NOT NULL REFERENCES remote_integration_steps(id) ON DELETE CASCADE,
            configuration_generation INTEGER NOT NULL CHECK(configuration_generation >= 0),
            owner_epoch INTEGER NOT NULL CHECK(owner_epoch >= 0),
            observation_digest BLOB NOT NULL CHECK(typeof(observation_digest)='blob' AND length(observation_digest)=32),
            input_digest BLOB NOT NULL CHECK(typeof(input_digest)='blob' AND length(input_digest)=32),
            preflight_digest BLOB NOT NULL CHECK(typeof(preflight_digest)='blob' AND length(preflight_digest)=32),
            identity_confirmation_id INTEGER REFERENCES remote_identity_confirmations(id) ON DELETE RESTRICT,
            candidate_oid TEXT CHECK(length(candidate_oid)=40 AND candidate_oid NOT GLOB '*[^0-9a-f]*'),
            checkpoint_oid TEXT CHECK(length(checkpoint_oid)=40 AND checkpoint_oid NOT GLOB '*[^0-9a-f]*'),
            phase TEXT NOT NULL CHECK(phase IN ('prepared','paths_applying','candidate_prepared','applied','recovery_required')),
            commit_time INTEGER NOT NULL CHECK(typeof(commit_time)='integer' AND commit_time > 0),
            commit_offset_minutes INTEGER NOT NULL CHECK(typeof(commit_offset_minutes)='integer' AND commit_offset_minutes BETWEEN -1439 AND 1439),
            CHECK(phase NOT IN ('candidate_prepared','applied') OR candidate_oid IS NOT NULL),
            CHECK(phase!='applied' OR checkpoint_oid IS NOT NULL)
        );
        CREATE INDEX remote_resolution_attempts_operation ON remote_resolution_attempts(operation_record_id,integration_step_id);
        CREATE TABLE remote_resolution_paths (
            attempt_id INTEGER NOT NULL REFERENCES remote_resolution_attempts(id) ON DELETE CASCADE,
            ordinal INTEGER NOT NULL CHECK(ordinal >= 0),
            path_digest BLOB NOT NULL CHECK(typeof(path_digest)='blob' AND length(path_digest)=32),
            expected_digest BLOB NOT NULL CHECK(typeof(expected_digest)='blob' AND length(expected_digest)=32),
            result_digest BLOB NOT NULL CHECK(typeof(result_digest)='blob' AND length(result_digest)=32),
            prewrite_digest BLOB NOT NULL CHECK(typeof(prewrite_digest)='blob' AND length(prewrite_digest)=32),
            base_blob_oid TEXT CHECK(length(base_blob_oid)=40 AND base_blob_oid NOT GLOB '*[^0-9a-f]*'),
            local_blob_oid TEXT CHECK(length(local_blob_oid)=40 AND local_blob_oid NOT GLOB '*[^0-9a-f]*'),
            incoming_blob_oid TEXT CHECK(length(incoming_blob_oid)=40 AND incoming_blob_oid NOT GLOB '*[^0-9a-f]*'),
            mode INTEGER NOT NULL CHECK(mode IN (33188,33261)),
            applied INTEGER NOT NULL DEFAULT 0 CHECK(applied IN (0,1)),
            PRIMARY KEY(attempt_id,ordinal), UNIQUE(attempt_id,path_digest)
        );
        CREATE TABLE remote_resolution_index_artifacts (
            attempt_id INTEGER PRIMARY KEY REFERENCES remote_resolution_attempts(id) ON DELETE CASCADE,
            device INTEGER NOT NULL CHECK(device >= 0),
            inode INTEGER NOT NULL CHECK(inode > 0),
            sentinel_digest BLOB NOT NULL CHECK(typeof(sentinel_digest)='blob' AND length(sentinel_digest)=32),
            baseline_digest BLOB NOT NULL CHECK(typeof(baseline_digest)='blob' AND length(baseline_digest)=32),
            baseline_device INTEGER NOT NULL CHECK(baseline_device >= 0),
            baseline_inode INTEGER NOT NULL CHECK(baseline_inode > 0),
            merge_head_digest BLOB CHECK(merge_head_digest IS NULL OR (typeof(merge_head_digest)='blob' AND length(merge_head_digest)=32)),
            merge_msg_digest BLOB CHECK(merge_msg_digest IS NULL OR (typeof(merge_msg_digest)='blob' AND length(merge_msg_digest)=32)),
            merge_mode_digest BLOB CHECK(merge_mode_digest IS NULL OR (typeof(merge_mode_digest)='blob' AND length(merge_mode_digest)=32)),
            ref_phase TEXT NOT NULL DEFAULT 'not_started' CHECK(ref_phase IN ('not_started','intent','observed')),
            output_device INTEGER CHECK(output_device >= 0),
            output_inode INTEGER CHECK(output_inode > 0),
            output_digest BLOB CHECK(output_digest IS NULL OR (typeof(output_digest)='blob' AND length(output_digest)=32)),
            phase TEXT NOT NULL CHECK(phase IN ('intent','published','release_intent','released')),
            CHECK((output_device IS NULL AND output_inode IS NULL AND output_digest IS NULL) OR (output_device IS NOT NULL AND output_inode IS NOT NULL AND output_digest IS NOT NULL)),
            CHECK(phase!='intent' OR (output_digest IS NULL AND ref_phase='not_started')),
            CHECK(ref_phase='not_started' OR output_digest IS NOT NULL),
            CHECK(phase NOT IN ('release_intent','released') OR (output_digest IS NOT NULL AND ref_phase='observed'))
        );
        CREATE TABLE remote_resolution_ref_log_artifacts (
            attempt_id INTEGER NOT NULL REFERENCES remote_resolution_index_artifacts(attempt_id) ON DELETE CASCADE,
            role TEXT NOT NULL CHECK(role IN ('baseline','transition')),
            device INTEGER NOT NULL CHECK(device >= 0),
            inode INTEGER NOT NULL CHECK(inode > 0),
            digest BLOB NOT NULL CHECK(typeof(digest)='blob' AND length(digest)=32),
            PRIMARY KEY(attempt_id,role)
        );
        CREATE TRIGGER remote_resolution_ref_log_artifact_immutable BEFORE UPDATE ON remote_resolution_ref_log_artifacts BEGIN SELECT RAISE(ABORT,'immutable ref log evidence'); END;
        CREATE TRIGGER remote_resolution_index_output_immutable BEFORE UPDATE OF output_device,output_inode,output_digest ON remote_resolution_index_artifacts WHEN OLD.output_digest IS NOT NULL BEGIN SELECT RAISE(ABORT,'immutable index output'); END;
        CREATE TRIGGER remote_resolution_index_artifact_immutable BEFORE UPDATE OF attempt_id,device,inode,sentinel_digest,baseline_digest,baseline_device,baseline_inode,merge_head_digest,merge_msg_digest,merge_mode_digest ON remote_resolution_index_artifacts BEGIN SELECT RAISE(ABORT,'immutable index ownership'); END;
        CREATE TRIGGER remote_integration_window_immutable BEFORE UPDATE ON remote_integration_windows BEGIN SELECT RAISE(ABORT,'immutable integration window'); END;
        CREATE TRIGGER remote_integration_step_immutable BEFORE UPDATE OF operation_record_id,configuration_generation,owner_epoch,window_number,ordinal,stage,local_oid,incoming_oid,baseline_tree_oid,baseline_index_digest ON remote_integration_steps BEGIN SELECT RAISE(ABORT,'immutable integration evidence'); END;
        CREATE TRIGGER remote_identity_confirmation_immutable BEFORE UPDATE OF confirmation_ulid,operation_record_id,configuration_generation,owner_epoch,input_digest,configuration_digest ON remote_identity_confirmations BEGIN SELECT RAISE(ABORT,'immutable identity evidence'); END;
        CREATE TRIGGER remote_resolution_attempt_immutable BEFORE UPDATE OF attempt_ulid,operation_record_id,integration_step_id,configuration_generation,owner_epoch,observation_digest,input_digest,preflight_digest,identity_confirmation_id,commit_time,commit_offset_minutes ON remote_resolution_attempts BEGIN SELECT RAISE(ABORT,'immutable resolution evidence'); END;
        CREATE TRIGGER remote_resolution_path_immutable BEFORE UPDATE OF attempt_id,ordinal,path_digest,expected_digest,result_digest,prewrite_digest,base_blob_oid,local_blob_oid,incoming_blob_oid,mode ON remote_resolution_paths BEGIN SELECT RAISE(ABORT,'immutable resolution path evidence'); END;
"#;

// Additive Task 5 evidence. A publication attempt is one immutable push intent
// that follows an earlier, already reconciled intent; the legacy envelope's
// push columns are never rewritten for it. Merge metadata digests are captured
// under the lease directly after this operation's own conflicted merge and are
// the only authority to retire a matching remnant after external repair.
const PUBLICATION_SCHEMA: &str = r#"
        CREATE TABLE remote_publication_attempts (
            operation_record_id INTEGER NOT NULL REFERENCES remote_operation_records(id) ON DELETE CASCADE,
            number INTEGER NOT NULL CHECK(number BETWEEN 1 AND 4294967295),
            configuration_generation INTEGER NOT NULL CHECK(configuration_generation >= 0),
            owner_epoch INTEGER NOT NULL CHECK(owner_epoch >= 0),
            previous_oid TEXT NOT NULL CHECK(length(previous_oid)=40 AND previous_oid NOT GLOB '*[^0-9a-f]*'),
            previous_advertised_oid TEXT CHECK(length(previous_advertised_oid)=40 AND previous_advertised_oid NOT GLOB '*[^0-9a-f]*'),
            previous_disposition TEXT NOT NULL CHECK(previous_disposition IN ('accepted','not_accepted','contained','displaced')),
            local_oid TEXT NOT NULL CHECK(length(local_oid)=40 AND local_oid NOT GLOB '*[^0-9a-f]*'),
            window_number INTEGER CHECK(window_number BETWEEN 1 AND 4294967295),
            candidate_oid TEXT CHECK(length(candidate_oid)=40 AND candidate_oid NOT GLOB '*[^0-9a-f]*'),
            advertised_oid TEXT CHECK(length(advertised_oid)=40 AND advertised_oid NOT GLOB '*[^0-9a-f]*'),
            phase TEXT NOT NULL CHECK(phase IN ('open','prepared','returned','verified')),
            intent_recorded INTEGER NOT NULL DEFAULT 0 CHECK(intent_recorded IN (0,1)),
            PRIMARY KEY(operation_record_id,number),
            FOREIGN KEY(operation_record_id,window_number) REFERENCES remote_integration_windows(operation_record_id,number) ON DELETE CASCADE,
            CHECK((phase='open')=(candidate_oid IS NULL)),
            CHECK((candidate_oid IS NULL)=(window_number IS NULL)),
            CHECK(phase!='open' OR advertised_oid IS NULL),
            CHECK(phase!='verified' OR (advertised_oid IS NOT NULL AND advertised_oid=candidate_oid)),
            CHECK(phase NOT IN ('prepared','returned') OR advertised_oid IS NULL OR advertised_oid!=candidate_oid),
            CHECK(phase!='open' OR intent_recorded=0),
            CHECK(phase NOT IN ('prepared','returned') OR intent_recorded=1)
        );
        CREATE TABLE remote_integration_merge_metadata (
            integration_step_id INTEGER PRIMARY KEY REFERENCES remote_integration_steps(id) ON DELETE CASCADE,
            merge_head_digest BLOB NOT NULL CHECK(typeof(merge_head_digest)='blob' AND length(merge_head_digest)=32),
            merge_msg_digest BLOB CHECK(merge_msg_digest IS NULL OR (typeof(merge_msg_digest)='blob' AND length(merge_msg_digest)=32)),
            merge_mode_digest BLOB CHECK(merge_mode_digest IS NULL OR (typeof(merge_mode_digest)='blob' AND length(merge_mode_digest)=32)),
            phase TEXT NOT NULL CHECK(phase IN ('recorded','retire_intent','retired'))
        );
        CREATE TRIGGER remote_publication_attempt_immutable BEFORE UPDATE OF operation_record_id,number,configuration_generation,owner_epoch,previous_oid,previous_advertised_oid,previous_disposition,local_oid ON remote_publication_attempts BEGIN SELECT RAISE(ABORT,'immutable publication evidence'); END;
        CREATE TRIGGER remote_publication_candidate_immutable BEFORE UPDATE OF window_number,candidate_oid,intent_recorded ON remote_publication_attempts WHEN OLD.candidate_oid IS NOT NULL BEGIN SELECT RAISE(ABORT,'immutable publication intent'); END;
        CREATE TRIGGER remote_publication_phase_forward BEFORE UPDATE OF phase ON remote_publication_attempts WHEN (CASE OLD.phase WHEN 'open' THEN 0 WHEN 'prepared' THEN 1 WHEN 'returned' THEN 2 ELSE 3 END) > (CASE NEW.phase WHEN 'open' THEN 0 WHEN 'prepared' THEN 1 WHEN 'returned' THEN 2 ELSE 3 END) BEGIN SELECT RAISE(ABORT,'publication phase is append-only'); END;
        CREATE TRIGGER remote_integration_merge_metadata_immutable BEFORE UPDATE OF integration_step_id,merge_head_digest,merge_msg_digest,merge_mode_digest ON remote_integration_merge_metadata BEGIN SELECT RAISE(ABORT,'immutable merge metadata evidence'); END;
        CREATE TRIGGER remote_integration_merge_metadata_phase_forward BEFORE UPDATE OF phase ON remote_integration_merge_metadata WHEN (CASE OLD.phase WHEN 'recorded' THEN 0 WHEN 'retire_intent' THEN 1 ELSE 2 END) > (CASE NEW.phase WHEN 'recorded' THEN 0 WHEN 'retire_intent' THEN 1 ELSE 2 END) BEGIN SELECT RAISE(ABORT,'merge metadata phase is forward-only'); END;
"#;

const PUBLICATION_SCHEMA_OBJECTS: &[(&str, &str)] = &[
    ("TABLE", "remote_publication_attempts"),
    ("TABLE", "remote_integration_merge_metadata"),
    ("TRIGGER", "remote_publication_attempt_immutable"),
    ("TRIGGER", "remote_publication_candidate_immutable"),
    ("TRIGGER", "remote_publication_phase_forward"),
    ("TRIGGER", "remote_integration_merge_metadata_immutable"),
    ("TRIGGER", "remote_integration_merge_metadata_phase_forward"),
];

/// Purely additive and all-or-nothing inside the migration transaction: an
/// older envelope gains two empty tables and no inferred intent, disposition
/// or metadata ownership. A partial set is evidence loss, never recreated.
fn migrate_publication(tx: &Transaction<'_>) -> Result<(), RepositoryError> {
    let present: i64 = tx
        .query_row(
            "SELECT count(*) FROM sqlite_master WHERE name IN ('remote_publication_attempts','remote_integration_merge_metadata','remote_publication_attempt_immutable','remote_publication_candidate_immutable','remote_publication_phase_forward','remote_integration_merge_metadata_immutable','remote_integration_merge_metadata_phase_forward')",
            [],
            |row| row.get(0),
        )
        .map_err(|_| recovery_required())?;
    if present == 0 {
        tx.execute_batch(PUBLICATION_SCHEMA)
            .map_err(|_| recovery_required())?;
    }
    Ok(())
}

fn migrate_merge_evidence(tx: &Transaction<'_>) -> Result<(), RepositoryError> {
    let tables = [
        "remote_integration_steps",
        "remote_identity_confirmations",
        "remote_resolution_attempts",
        "remote_resolution_paths",
    ];
    let present = tables
        .iter()
        .map(|table| {
            tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1)",
                [*table],
                |row| row.get::<_, bool>(0),
            )
            .map_err(|_| recovery_required())
        })
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .filter(|present| *present)
        .count();
    if present != 0 && present != tables.len() {
        return Err(recovery_required());
    }
    if present == 0 {
        tx.execute_batch(MERGE_EVIDENCE_SCHEMA)
            .map_err(|_| recovery_required())?;
        tx.execute_batch("INSERT INTO remote_integration_windows(operation_record_id,number,configuration_generation,owner_epoch,kind) SELECT id,0,configuration_generation,0,'legacy' FROM remote_operation_records WHERE action IN ('synchronize_primary','synchronize_context');")
            .map_err(|_| recovery_required())?;
    } else {
        // The preflight digest was added after the initial Task 4 envelope.
        // An old in-flight attempt cannot honestly gain evidence that was never
        // observed, so fail closed rather than inventing a digest. Empty legacy
        // attempt tables are safely upgraded in place.
        let attempt_columns = tx
            .prepare("PRAGMA table_info(remote_resolution_attempts)")
            .and_then(|mut statement| {
                statement
                    .query_map([], |row| row.get::<_, String>(1))?
                    .collect::<Result<Vec<_>, _>>()
            })
            .map_err(|_| recovery_required())?;
        // The recorded commit time was added later still, under the same rule.
        if ["preflight_digest", "commit_time"]
            .iter()
            .any(|required| !attempt_columns.iter().any(|column| column == required))
        {
            let has_attempts: bool = tx
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM remote_resolution_attempts)",
                    [],
                    |row| row.get(0),
                )
                .map_err(|_| recovery_required())?;
            if has_attempts {
                return Err(recovery_required());
            }
            tx.execute_batch(
                "DROP TABLE remote_resolution_paths; DROP TABLE remote_resolution_attempts;",
            )
            .map_err(|_| recovery_required())?;
            for (kind, name) in [
                ("TABLE", "remote_resolution_attempts"),
                ("INDEX", "remote_resolution_attempts_operation"),
                ("TABLE", "remote_resolution_paths"),
                ("TRIGGER", "remote_resolution_attempt_immutable"),
                ("TRIGGER", "remote_resolution_path_immutable"),
            ] {
                let sql = merge_schema_object_sql(kind, name).ok_or_else(recovery_required)?;
                tx.execute_batch(sql).map_err(|_| recovery_required())?;
            }
        }
        // Per-path pre-write evidence is required to resume a partially
        // applied attempt without overwriting an external replacement.
        let path_columns = tx
            .prepare("PRAGMA table_info(remote_resolution_paths)")
            .and_then(|mut statement| {
                statement
                    .query_map([], |row| row.get::<_, String>(1))?
                    .collect::<Result<Vec<_>, _>>()
            })
            .map_err(|_| recovery_required())?;
        if !path_columns
            .iter()
            .any(|column| column == "prewrite_digest")
        {
            let has_attempts: bool = tx
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM remote_resolution_attempts)",
                    [],
                    |row| row.get(0),
                )
                .map_err(|_| recovery_required())?;
            if has_attempts {
                return Err(recovery_required());
            }
            tx.execute_batch("DROP TABLE remote_resolution_paths;")
                .map_err(|_| recovery_required())?;
            for (kind, name) in [
                ("TABLE", "remote_resolution_paths"),
                ("TRIGGER", "remote_resolution_path_immutable"),
            ] {
                let sql = merge_schema_object_sql(kind, name).ok_or_else(recovery_required)?;
                tx.execute_batch(sql).map_err(|_| recovery_required())?;
            }
        }
    }
    let artifact_present: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='remote_resolution_index_artifacts')", [], |row| row.get(0)).map_err(|_| recovery_required())?;
    if !artifact_present {
        // Legacy attempts retain their evidence but gain no inferred live-lock ownership.
        for (kind, name) in [
            ("TABLE", "remote_resolution_index_artifacts"),
            ("TRIGGER", "remote_resolution_index_artifact_immutable"),
            ("TRIGGER", "remote_resolution_index_output_immutable"),
        ] {
            tx.execute_batch(merge_schema_object_sql(kind, name).ok_or_else(recovery_required)?)
                .map_err(|_| recovery_required())?;
        }
    }
    let ref_log_present: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='remote_resolution_ref_log_artifacts')", [], |row| row.get(0)).map_err(|_| recovery_required())?;
    if !ref_log_present {
        // Additive: legacy candidates acquire no inferred log proof.
        for (kind, name) in [
            ("TABLE", "remote_resolution_ref_log_artifacts"),
            ("TRIGGER", "remote_resolution_ref_log_artifact_immutable"),
        ] {
            tx.execute_batch(merge_schema_object_sql(kind, name).ok_or_else(recovery_required)?)
                .map_err(|_| recovery_required())?;
        }
    }
    migrate_integration_windows(tx)?;
    migrate_publication(tx)?;
    validate_merge_evidence_schema(tx)
}

/// Validate the complete old envelope before rewriting its UNIQUE constraints.
/// Child tables are copied in dependency order with their original integer IDs;
/// foreign keys stay enabled throughout. No candidate, lock or effect proof is
/// synthesized. The temporary copies contain only the existing redacted evidence.
fn migrate_integration_windows(tx: &Transaction<'_>) -> Result<(), RepositoryError> {
    let columns = tx
        .prepare("PRAGMA table_info(remote_integration_steps)")
        .and_then(|mut query| {
            query
                .query_map([], |row| row.get::<_, String>(1))?
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(|_| recovery_required())?;
    if columns.iter().any(|column| column == "window_number") {
        // A missing window table in the new schema is evidence loss, not an
        // invitation to recreate legacy rows on a later startup.
        return Ok(());
    }
    let window_present: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name='remote_integration_windows')",
            [],
            |row| row.get(0),
        )
        .map_err(|_| recovery_required())?;
    if window_present {
        return Err(recovery_required());
    }
    for &(kind, name) in MERGE_SCHEMA_OBJECTS {
        if let Some(expected) = legacy_merge_schema_object_sql(kind, name) {
            validate_schema_object(tx, kind, name, &expected)?;
        }
    }
    let copied = [
        "remote_integration_steps",
        "remote_resolution_attempts",
        "remote_resolution_paths",
        "remote_resolution_index_artifacts",
        "remote_resolution_ref_log_artifacts",
    ];
    for table in copied {
        if tx
            .prepare(&format!("PRAGMA foreign_key_check({table})"))
            .and_then(|mut query| query.exists([]))
            .map_err(|_| recovery_required())?
        {
            return Err(recovery_required());
        }
        tx.execute_batch(&format!(
            "CREATE TEMP TABLE {table}_window_upgrade AS SELECT * FROM {table};"
        ))
        .map_err(|_| recovery_required())?;
    }
    for table in copied.into_iter().rev() {
        tx.execute_batch(&format!("DROP TABLE {table};"))
            .map_err(|_| recovery_required())?;
    }
    for &(kind, name) in MERGE_SCHEMA_OBJECTS {
        if (kind == "TABLE" && name == "remote_integration_windows")
            || copied.contains(&name)
            || matches!(
                name,
                "remote_integration_steps_operation"
                    | "remote_integration_steps_pending"
                    | "remote_resolution_attempts_operation"
                    | "remote_integration_windows_batch"
                    | "remote_integration_window_immutable"
                    | "remote_integration_step_immutable"
                    | "remote_resolution_attempt_immutable"
                    | "remote_resolution_path_immutable"
                    | "remote_resolution_index_artifact_immutable"
                    | "remote_resolution_index_output_immutable"
                    | "remote_resolution_ref_log_artifact_immutable"
            )
        {
            tx.execute_batch(merge_schema_object_sql(kind, name).ok_or_else(recovery_required)?)
                .map_err(|_| recovery_required())?;
        }
    }
    tx.execute_batch("INSERT INTO remote_integration_windows(operation_record_id,number,configuration_generation,owner_epoch,kind) SELECT id,0,configuration_generation,0,'legacy' FROM remote_operation_records WHERE action IN ('synchronize_primary','synchronize_context');")
        .map_err(|_| recovery_required())?;
    for table in copied {
        let columns = tx
            .prepare(&format!("PRAGMA temp.table_info({table}_window_upgrade)"))
            .and_then(|mut query| {
                query
                    .query_map([], |row| row.get::<_, String>(1))?
                    .collect::<Result<Vec<_>, _>>()
            })
            .map_err(|_| recovery_required())?
            .join(",");
        tx.execute_batch(&format!(
            "INSERT INTO {table}({columns}) SELECT {columns} FROM temp.{table}_window_upgrade; DROP TABLE temp.{table}_window_upgrade;"
        ))
        .map_err(|_| recovery_required())?;
    }
    Ok(())
}

fn legacy_merge_schema_object_sql(kind: &str, name: &str) -> Option<String> {
    if matches!(
        name,
        "remote_integration_windows"
            | "remote_integration_windows_batch"
            | "remote_integration_window_immutable"
    ) {
        return None;
    }
    Some(
        merge_schema_object_sql(kind, name)?
            .replace("            window_number INTEGER NOT NULL DEFAULT 0 CHECK(window_number BETWEEN 0 AND 4294967295),\n", "")
            .replace("            FOREIGN KEY(operation_record_id,window_number) REFERENCES remote_integration_windows(operation_record_id,number) ON DELETE CASCADE,\n", "")
            .replace("UNIQUE(operation_record_id,window_number,ordinal), UNIQUE(operation_record_id,window_number,stage)", "UNIQUE(operation_record_id,ordinal), UNIQUE(operation_record_id,stage)")
            .replace("remote_integration_steps(operation_record_id,window_number,ordinal)", "remote_integration_steps(operation_record_id,ordinal)")
            .replace("owner_epoch,window_number,ordinal", "owner_epoch,ordinal"),
    )
}

fn merge_schema_object_sql(kind: &str, name: &str) -> Option<&'static str> {
    schema_object_sql(MERGE_EVIDENCE_SCHEMA, kind, name)
}

fn schema_object_sql<'a>(schema: &'a str, kind: &str, name: &str) -> Option<&'a str> {
    let prefix = format!("CREATE {kind} {name}");
    let start = schema.find(&prefix)?;
    let statement = &schema[start..];
    let end = if kind == "TRIGGER" {
        statement.find(" END;")? + " END;".len()
    } else {
        statement.find(';')? + 1
    };
    Some(&statement[..end])
}

fn normalized_schema_sql(sql: &str) -> String {
    sql.chars()
        .filter(|character| !character.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect()
}

pub(in super::super) fn validate_schema_object(
    connection: &Connection,
    kind: &str,
    name: &str,
    expected: &str,
) -> Result<(), RepositoryError> {
    let actual = connection
        .query_row(
            "SELECT sql FROM sqlite_master WHERE type=?1 AND name=?2",
            params![kind.to_ascii_lowercase(), name],
            |row| row.get::<_, Option<String>>(0),
        )
        .optional()
        .map_err(|_| recovery_required())?
        .flatten()
        .map(|sql| normalized_schema_sql(&sql));
    if actual != Some(normalized_schema_sql(expected.trim_end_matches(';'))) {
        return Err(recovery_required());
    }
    Ok(())
}

const MERGE_SCHEMA_OBJECTS: &[(&str, &str)] = &[
    ("TABLE", "remote_integration_windows"),
    ("TABLE", "remote_integration_steps"),
    ("TABLE", "remote_identity_confirmations"),
    ("TABLE", "remote_resolution_attempts"),
    ("TABLE", "remote_resolution_paths"),
    ("TABLE", "remote_resolution_index_artifacts"),
    ("TABLE", "remote_resolution_ref_log_artifacts"),
    ("INDEX", "remote_integration_windows_batch"),
    ("INDEX", "remote_integration_steps_operation"),
    ("INDEX", "remote_integration_steps_pending"),
    ("INDEX", "remote_identity_confirmations_operation"),
    ("INDEX", "remote_resolution_attempts_operation"),
    ("TRIGGER", "remote_integration_window_immutable"),
    ("TRIGGER", "remote_integration_step_immutable"),
    ("TRIGGER", "remote_identity_confirmation_immutable"),
    ("TRIGGER", "remote_resolution_attempt_immutable"),
    ("TRIGGER", "remote_resolution_path_immutable"),
    ("TRIGGER", "remote_resolution_index_artifact_immutable"),
    ("TRIGGER", "remote_resolution_index_output_immutable"),
    ("TRIGGER", "remote_resolution_ref_log_artifact_immutable"),
];

fn validate_merge_evidence_schema(connection: &Connection) -> Result<(), RepositoryError> {
    for (table, required) in [
        (
            "remote_integration_steps",
            &[
                "id",
                "operation_record_id",
                "configuration_generation",
                "owner_epoch",
                "ordinal",
                "stage",
                "local_oid",
                "incoming_oid",
                "baseline_tree_oid",
                "baseline_index_digest",
                "candidate_oid",
                "result_oid",
                "observed_tree_oid",
                "conflict_digest",
                "phase",
                "window_number",
            ] as &[_],
        ),
        (
            "remote_identity_confirmations",
            &[
                "id",
                "confirmation_ulid",
                "operation_record_id",
                "configuration_generation",
                "owner_epoch",
                "input_digest",
                "configuration_digest",
                "phase",
                "applied_configuration_digest",
            ],
        ),
        (
            "remote_resolution_attempts",
            &[
                "id",
                "attempt_ulid",
                "operation_record_id",
                "integration_step_id",
                "configuration_generation",
                "owner_epoch",
                "observation_digest",
                "input_digest",
                "preflight_digest",
                "identity_confirmation_id",
                "candidate_oid",
                "checkpoint_oid",
                "phase",
                "commit_time",
                "commit_offset_minutes",
            ],
        ),
        (
            "remote_resolution_paths",
            &[
                "attempt_id",
                "ordinal",
                "path_digest",
                "expected_digest",
                "result_digest",
                "prewrite_digest",
                "base_blob_oid",
                "local_blob_oid",
                "incoming_blob_oid",
                "mode",
                "applied",
            ],
        ),
    ] {
        let columns = connection
            .prepare(&format!("PRAGMA table_info({table})"))
            .and_then(|mut statement| {
                statement
                    .query_map([], |row| row.get::<_, String>(1))?
                    .collect::<Result<Vec<_>, _>>()
            })
            .map_err(|_| recovery_required())?;
        if columns != required {
            return Err(recovery_required());
        }
    }
    for &(kind, name) in MERGE_SCHEMA_OBJECTS {
        validate_schema_object(
            connection,
            kind,
            name,
            merge_schema_object_sql(kind, name).ok_or_else(recovery_required)?,
        )?;
    }
    for &(kind, name) in PUBLICATION_SCHEMA_OBJECTS {
        validate_schema_object(
            connection,
            kind,
            name,
            schema_object_sql(PUBLICATION_SCHEMA, kind, name).ok_or_else(recovery_required)?,
        )?;
    }
    Ok(())
}

fn migrate_synchronization(tx: &Transaction<'_>) -> Result<(), RepositoryError> {
    let columns = tx
        .prepare("PRAGMA table_info(remote_operation_records)")
        .and_then(|mut q| {
            q.query_map([], |row| row.get::<_, String>(1))?
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(|_| recovery_required())?;
    let sync_columns = [
        "sync_checkpoint",
        "expected_oid",
        "primary_tracking_oid",
        "push_oid",
        "push_advertised_oid",
        "authoritative_kind",
        "authoritative_oid",
        "index_pending",
        "reconciliation_required",
    ];
    let count = sync_columns
        .iter()
        .filter(|name| columns.iter().any(|column| column == **name))
        .count();
    if count == sync_columns.len() {
        return Ok(());
    }
    if count != 0 {
        return Err(recovery_required());
    }
    // New retirement authority cannot legitimately predate this remote schema.
    // Do not cascade or reconstruct it if an obsolete parent was substituted.
    for table in [
        "context_retirement_records",
        "context_retirement_attempts",
        "retirement_advertisement_provenance",
    ] {
        if super::super::recovery::has_table(tx, table).map_err(|_| recovery_required())?
            && tx
                .query_row(&format!("SELECT EXISTS(SELECT 1 FROM {table})"), [], |r| {
                    r.get::<_, bool>(0)
                })
                .map_err(|_| recovery_required())?
        {
            return Err(recovery_required());
        }
    }
    // Rebuild without RENAMING THE OLD PARENT: SQLite would rewrite the FKs
    // of the empty additive retirement envelope to the old temporary name.
    // Copy into the replacement first, drop the old parent, then name the new
    // parent. Genuine old registries keep all rows/IDs and no inferred authority.
    let partial: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name='remote_operation_records_cycle04_upgrade')", [], |r| r.get(0)).map_err(|_| recovery_required())?;
    if partial {
        return Err(recovery_required());
    }
    tx.execute_batch("DROP TRIGGER IF EXISTS remote_operation_target_immutable; DROP INDEX IF EXISTS remote_active_reservation; DROP INDEX IF EXISTS remote_operations_repository;")
        .map_err(|_| recovery_required())?;
    tx.execute_batch(&REMOTE_OPERATION_SCHEMA.replacen(
        "CREATE TABLE IF NOT EXISTS remote_operation_records",
        "CREATE TABLE remote_operation_records_cycle04_upgrade",
        1,
    ))
    .map_err(|_| recovery_required())?;
    for (name, definition) in [
        (
            "yield_requested",
            "INTEGER NOT NULL DEFAULT 0 CHECK(yield_requested IN (0,1))",
        ),
        (
            "cancel_requested",
            "INTEGER NOT NULL DEFAULT 0 CHECK(cancel_requested IN (0,1))",
        ),
        (
            "owner_epoch",
            "INTEGER NOT NULL DEFAULT 0 CHECK(owner_epoch >= 0)",
        ),
    ] {
        tx.execute_batch(&format!(
            "ALTER TABLE remote_operation_records_cycle04_upgrade ADD COLUMN {name} {definition}"
        ))
        .map_err(|_| recovery_required())?;
    }
    let list = columns.join(",");
    tx.execute_batch(&format!("INSERT INTO remote_operation_records_cycle04_upgrade({list}) SELECT {list} FROM remote_operation_records; DROP TABLE remote_operation_records; ALTER TABLE remote_operation_records_cycle04_upgrade RENAME TO remote_operation_records;"))
        .map_err(|_| recovery_required())?;
    Ok(())
}

const DEFAULT_POLL_INTERVAL_SECONDS: u64 = 300;
const MINIMUM_POLL_INTERVAL_SECONDS: u64 = 60;
const MAXIMUM_POLL_INTERVAL_SECONDS: u64 = 3_600;
const MINIMUM_AUTOMATIC_BACKOFF_SECONDS: u64 = 60;
const MAXIMUM_AUTOMATIC_BACKOFF_SECONDS: u64 = 900;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PollingInterval(Duration);

impl PollingInterval {
    pub fn from_seconds(seconds: u64) -> Result<Self, RemotePollingValueError> {
        if !(MINIMUM_POLL_INTERVAL_SECONDS..=MAXIMUM_POLL_INTERVAL_SECONDS).contains(&seconds) {
            return Err(RemotePollingValueError::IntervalOutOfRange);
        }
        Ok(Self(Duration::from_secs(seconds)))
    }

    pub fn duration(self) -> Duration {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AutomaticBackoff(Duration);

impl AutomaticBackoff {
    pub fn from_seconds(seconds: u64) -> Result<Self, RemotePollingValueError> {
        if !(MINIMUM_AUTOMATIC_BACKOFF_SECONDS..=MAXIMUM_AUTOMATIC_BACKOFF_SECONDS)
            .contains(&seconds)
        {
            return Err(RemotePollingValueError::BackoffOutOfRange);
        }
        Ok(Self(Duration::from_secs(seconds)))
    }

    pub fn duration(self) -> Duration {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemotePollingValueError {
    IntervalOutOfRange,
    BackoffOutOfRange,
}

impl fmt::Display for RemotePollingValueError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::IntervalOutOfRange => "poll interval must be between 60 and 3600 seconds",
            Self::BackoffOutOfRange => "automatic backoff must be between 60 and 900 seconds",
        })
    }
}

impl std::error::Error for RemotePollingValueError {}

#[cfg(test)]
#[path = "state_tests.rs"]
mod persistence_tests;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemotePollingConfiguration {
    enabled: bool,
    paused: bool,
    interval: PollingInterval,
    automatic_backoff: Option<AutomaticBackoff>,
    recovery_suspended: bool,
}

impl RemotePollingConfiguration {
    pub fn new(
        enabled: bool,
        paused: bool,
        interval: PollingInterval,
        automatic_backoff: Option<AutomaticBackoff>,
        recovery_suspended: bool,
    ) -> Self {
        Self {
            enabled,
            paused,
            interval,
            automatic_backoff,
            recovery_suspended,
        }
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub fn paused(&self) -> bool {
        self.paused
    }

    pub fn interval(&self) -> Duration {
        self.interval.duration()
    }

    pub fn automatic_backoff(&self) -> Option<Duration> {
        self.automatic_backoff.map(AutomaticBackoff::duration)
    }

    pub fn recovery_suspended(&self) -> bool {
        self.recovery_suspended
    }

    pub fn with_automatic_backoff(mut self, backoff: AutomaticBackoff) -> Self {
        self.automatic_backoff = Some(backoff);
        self
    }

    pub fn delay_for(&self, invocation: RemotePollInvocation) -> Option<Duration> {
        match invocation {
            RemotePollInvocation::Automatic => self.automatic_backoff(),
            RemotePollInvocation::Explicit => None,
        }
    }
}

impl Default for RemotePollingConfiguration {
    fn default() -> Self {
        Self {
            enabled: true,
            paused: false,
            interval: PollingInterval(Duration::from_secs(DEFAULT_POLL_INTERVAL_SECONDS)),
            automatic_backoff: None,
            recovery_suspended: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemotePollInvocation {
    Automatic,
    Explicit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoteOperationAction {
    Poll,
    SynchronizeContext,
    SynchronizePrimary,
    Promote,
    Close,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoteOperationPriority {
    Poll,
    Manual,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoteOperationPhase {
    Reserved,
    Advertising,
    Persisting,
    Completed,
    Interrupted,
    Cancelled,
    Failed,
    FetchPrepared,
    FetchObserved,
    LocalPrepared,
    LocalFastForwarded,
    PushPrepared,
    PushReturned,
    PushVerified,
    Reconciling,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoteOperationSafePoint {
    BeforeTransport,
    AfterAdvertisement,
    BetweenObservations,
    BeforeBatchCommit,
    AfterBatchCommit,
    BeforeLocalMutation,
    BeforeFetch,
    AfterFetch,
    BeforeLocalUpdate,
    AfterLocalUpdate,
    BeforePush,
    AfterPushReturn,
    AfterPushVerification,
    BeforeDiscovery,
}

/// Action checkpoint survives interruption; terminal phase never erases effect evidence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SynchronizationCheckpoint {
    FetchPrepared,
    FetchObserved,
    LocalPrepared,
    LocalFastForwarded,
    PushPrepared,
    PushReturned,
    PushVerified,
    DiscoveryPending,
}
impl SynchronizationCheckpoint {
    pub(in super::super) fn name(self) -> &'static str {
        match self {
            Self::FetchPrepared => "fetch_prepared",
            Self::FetchObserved => "fetch_observed",
            Self::LocalPrepared => "local_prepared",
            Self::LocalFastForwarded => "local_fast_forwarded",
            Self::PushPrepared => "push_prepared",
            Self::PushReturned => "push_returned",
            Self::PushVerified => "push_verified",
            Self::DiscoveryPending => "discovery_pending",
        }
    }
    fn parse(value: &str) -> Result<Self, RepositoryError> {
        Ok(match value {
            "fetch_prepared" => Self::FetchPrepared,
            "fetch_observed" => Self::FetchObserved,
            "local_prepared" => Self::LocalPrepared,
            "local_fast_forwarded" => Self::LocalFastForwarded,
            "push_prepared" => Self::PushPrepared,
            "push_returned" => Self::PushReturned,
            "push_verified" => Self::PushVerified,
            "discovery_pending" => Self::DiscoveryPending,
            _ => return Err(recovery_required()),
        })
    }
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct SynchronizationEvidence {
    pub expected_oid: Option<Oid>,
    pub local_oid: Option<Oid>,
    pub tracking_oid: Option<Oid>,
    pub primary_tracking_oid: Option<Oid>,
    pub push_oid: Option<Oid>,
    pub push_advertised_oid: Option<Oid>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SynchronizationAuthority {
    Published(Oid),
    AlreadyCurrent(Oid),
}
impl SynchronizationAuthority {
    pub(in super::super) fn oid(self) -> Oid {
        match self {
            Self::Published(oid) | Self::AlreadyCurrent(oid) => oid,
        }
    }
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Published(_) => "published",
            Self::AlreadyCurrent(_) => "already_current",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SynchronizationTarget {
    Primary,
    Context {
        kind: AuthoringKind,
        item_id: ItemId,
    },
}

impl SynchronizationTarget {
    pub fn operation_target(&self, plan: &RemoteRefPlan) -> RemoteOperationTarget {
        match self {
            Self::Primary => RemoteOperationTarget::for_primary_synchronization(plan),
            Self::Context { kind, item_id } => RemoteOperationTarget::for_context(
                plan,
                RemoteOperationAction::SynchronizeContext,
                *kind,
                item_id.clone(),
            )
            .expect("synchronization contexts always have a context action"),
        }
    }
}

#[derive(Clone, Debug)]
pub struct SynchronizeRemoteRequest {
    pub root: std::path::PathBuf,
    pub operation_id: crate::repository::OperationId,
    pub target: SynchronizationTarget,
    pub approval: Option<crate::repository::transport::HostApproval>,
    /// Optional confirmation for the missing-effective-identity commit boundary.
    /// It has no effect on no-op or fast-forward synchronization.
    pub confirmed_identity: Option<ConfirmedCommitIdentity>,
    /// Explicitly resume the same interrupted or publication-ambiguous action;
    /// ordinary duplicate calls never steal ownership.
    pub restart: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteOperationTarget {
    action: RemoteOperationAction,
    remote_name: String,
    primary_ref: RemoteRefTarget,
    context_ref: Option<RemoteRefTarget>,
    item: Option<(AuthoringKind, ItemId)>,
    local_branch: Option<String>,
}

/// What a remote operation synchronizes, when it is a synchronization:
/// primary, or an item's editing branch. `None` for a poll, a promotion or
/// a closure, and for a context synchronization that names no item.
pub(in super::super) fn synchronization_target(
    target: &RemoteOperationTarget,
) -> Option<SynchronizationTarget> {
    match target.action() {
        RemoteOperationAction::SynchronizePrimary => Some(SynchronizationTarget::Primary),
        RemoteOperationAction::SynchronizeContext => {
            let (kind, item_id) = target.item()?;
            Some(SynchronizationTarget::Context {
                kind,
                item_id: item_id.clone(),
            })
        }
        RemoteOperationAction::Poll
        | RemoteOperationAction::Promote
        | RemoteOperationAction::Close => None,
    }
}

impl RemoteOperationTarget {
    pub fn for_poll(plan: &RemoteRefPlan) -> Self {
        Self {
            action: RemoteOperationAction::Poll,
            remote_name: plan.remote_name().to_owned(),
            primary_ref: plan.primary().clone(),
            context_ref: None,
            item: None,
            local_branch: None,
        }
    }

    pub fn for_primary_synchronization(plan: &RemoteRefPlan) -> Self {
        Self {
            action: RemoteOperationAction::SynchronizePrimary,
            remote_name: plan.remote_name().to_owned(),
            primary_ref: plan.primary().clone(),
            context_ref: None,
            item: None,
            local_branch: Some(plan.primary_branch().to_owned()),
        }
    }

    pub fn for_context(
        plan: &RemoteRefPlan,
        action: RemoteOperationAction,
        kind: AuthoringKind,
        item_id: ItemId,
    ) -> Result<Self, RemoteOperationTargetError> {
        if !matches!(
            action,
            RemoteOperationAction::SynchronizeContext
                | RemoteOperationAction::Promote
                | RemoteOperationAction::Close
        ) {
            return Err(RemoteOperationTargetError::ContextNotApplicable);
        }
        let context_ref = plan.context(kind, &item_id);
        let local_branch = context_ref
            .remote_ref()
            .strip_prefix("refs/heads/")
            .expect("derived context refs are always local heads")
            .to_owned();
        Ok(Self {
            action,
            remote_name: plan.remote_name().to_owned(),
            primary_ref: plan.primary().clone(),
            context_ref: Some(context_ref),
            item: Some((kind, item_id)),
            local_branch: Some(local_branch),
        })
    }

    pub fn action(&self) -> RemoteOperationAction {
        self.action
    }

    pub fn remote_name(&self) -> &str {
        &self.remote_name
    }

    pub fn primary_ref(&self) -> &RemoteRefTarget {
        &self.primary_ref
    }

    pub fn context_ref(&self) -> Option<&RemoteRefTarget> {
        self.context_ref.as_ref()
    }

    pub fn item(&self) -> Option<(AuthoringKind, &ItemId)> {
        self.item.as_ref().map(|(kind, item_id)| (*kind, item_id))
    }

    pub fn local_branch(&self) -> Option<&str> {
        self.local_branch.as_deref()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoteOperationTargetError {
    ContextNotApplicable,
}

impl fmt::Display for RemoteOperationTargetError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("remote operation action does not accept a context target")
    }
}

impl std::error::Error for RemoteOperationTargetError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoteOutcomeCategory {
    Completed,
    ConfigurationRequired,
    SelectedKeyUnavailable,
    UnlockRequired,
    HostApprovalRequired,
    TransportUnavailable,
    ProtocolRejected,
    Cancelled,
    RepositoryUnavailable,
}

impl fmt::Display for RemoteOutcomeCategory {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Completed => "completed",
            Self::ConfigurationRequired => "configuration required",
            Self::SelectedKeyUnavailable => "selected key unavailable",
            Self::UnlockRequired => "unlock required",
            Self::HostApprovalRequired => "host approval required",
            Self::TransportUnavailable => "transport unavailable",
            Self::ProtocolRejected => "protocol rejected",
            Self::Cancelled => "cancelled",
            Self::RepositoryUnavailable => "repository unavailable",
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteRefObservation {
    target: Option<RemoteRefTarget>,
    advertised_oid: Oid,
    tracking_oid: Option<Oid>,
    classification: RemoteRefClassification,
}

impl RemoteRefObservation {
    #[allow(dead_code)]
    pub(crate) fn from_advertisement(
        plan: &RemoteRefPlan,
        remote_ref: &str,
        advertised_oid: Oid,
        tracking_oid: Option<Oid>,
    ) -> Option<Self> {
        let classification = plan.classify_advertised_ref(remote_ref)?;
        let target = plan.target_for_advertised_ref(remote_ref);
        Some(Self {
            target,
            advertised_oid,
            tracking_oid,
            classification,
        })
    }

    pub fn target(&self) -> Option<&RemoteRefTarget> {
        self.target.as_ref()
    }

    pub fn remote_ref(&self) -> Option<&str> {
        self.target.as_ref().map(RemoteRefTarget::remote_ref)
    }

    pub fn tracking_ref(&self) -> Option<&str> {
        self.target.as_ref().map(RemoteRefTarget::tracking_ref)
    }

    pub fn advertised_oid(&self) -> Oid {
        self.advertised_oid
    }

    pub fn tracking_oid(&self) -> Option<Oid> {
        self.tracking_oid
    }

    pub fn classification(&self) -> &RemoteRefClassification {
        &self.classification
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemotePublicationEvidence {
    NeverPublished,
    ObservedPublished,
    HistoryUnknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoteContextState {
    Observed,
    Unmaterialized,
    Malformed,
    RemotelyDeleted,
    HistoryUnknown,
}

impl fmt::Display for RemoteContextState {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Observed => "observed",
            Self::Unmaterialized => "unmaterialized",
            Self::Malformed => "malformed",
            Self::RemotelyDeleted => "remotely deleted",
            Self::HistoryUnknown => "history unknown",
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteContextSnapshot {
    target: Option<RemoteRefTarget>,
    kind: Option<AuthoringKind>,
    item_id: Option<ItemId>,
    advertised_oid: Option<Oid>,
    tracking_oid: Option<Oid>,
    publication_evidence: RemotePublicationEvidence,
    state: RemoteContextState,
    latest_disposition: Option<super::poll::PollDisposition>,
}

impl RemoteContextSnapshot {
    #[allow(dead_code)]
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        target: Option<RemoteRefTarget>,
        kind: Option<AuthoringKind>,
        item_id: Option<ItemId>,
        advertised_oid: Option<Oid>,
        tracking_oid: Option<Oid>,
        publication_evidence: RemotePublicationEvidence,
        state: RemoteContextState,
    ) -> Self {
        Self {
            target,
            kind,
            item_id,
            advertised_oid,
            tracking_oid,
            publication_evidence,
            state,
            latest_disposition: None,
        }
    }

    pub fn target(&self) -> Option<&RemoteRefTarget> {
        self.target.as_ref()
    }

    pub fn remote_ref(&self) -> Option<&str> {
        self.target.as_ref().map(RemoteRefTarget::remote_ref)
    }

    pub fn tracking_ref(&self) -> Option<&str> {
        self.target.as_ref().map(RemoteRefTarget::tracking_ref)
    }

    pub fn kind(&self) -> Option<AuthoringKind> {
        self.kind
    }

    pub fn item_id(&self) -> Option<&ItemId> {
        self.item_id.as_ref()
    }

    pub fn advertised_oid(&self) -> Option<Oid> {
        self.advertised_oid
    }

    pub fn tracking_oid(&self) -> Option<Oid> {
        self.tracking_oid
    }

    pub fn publication_evidence(&self) -> RemotePublicationEvidence {
        self.publication_evidence
    }

    pub fn state(&self) -> RemoteContextState {
        self.state
    }
    pub fn latest_disposition(&self) -> Option<super::poll::PollDisposition> {
        self.latest_disposition
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct RemoteSnapshotPolicy {
    configuration: RemotePollingConfiguration,
    dispositions: Vec<super::poll::PollTargetReport>,
    retired_contexts: Vec<(AuthoringKind, ItemId)>,
    verified_publications: Vec<(AuthoringKind, ItemId)>,
    fetch_evidence: Option<Vec<(AuthoringKind, ItemId, RemotePublicationEvidence)>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RemoteSnapshot {
    // Keep the snapshot compact inside public result enums as attempt state grows.
    polling: Box<RemoteSnapshotPolicy>,
    latest_outcome: Option<RemoteOutcomeCategory>,
    latest_attempt_at: Option<OffsetDateTime>,
    next_eligible_at: Option<OffsetDateTime>,
    observations: Vec<RemoteRefObservation>,
    contexts: Vec<RemoteContextSnapshot>,
    history_unknown: bool,
    /// Whether a current batch at the current generation was read (an empty
    /// batch counts: it advertises nothing).
    has_current_batch: bool,
}

impl RemoteSnapshot {
    #[allow(dead_code)]
    pub(crate) fn new(
        polling: RemotePollingConfiguration,
        latest_outcome: Option<RemoteOutcomeCategory>,
        observations: Vec<RemoteRefObservation>,
        contexts: Vec<RemoteContextSnapshot>,
    ) -> Self {
        Self {
            polling: Box::new(RemoteSnapshotPolicy {
                configuration: polling,
                dispositions: Vec::new(),
                retired_contexts: Vec::new(),
                verified_publications: Vec::new(),
                fetch_evidence: None,
            }),
            latest_outcome,
            latest_attempt_at: None,
            next_eligible_at: None,
            observations,
            contexts,
            history_unknown: false,
            has_current_batch: false,
        }
    }

    pub fn polling(&self) -> &RemotePollingConfiguration {
        &self.polling.configuration
    }

    pub fn latest_outcome(&self) -> Option<RemoteOutcomeCategory> {
        self.latest_outcome
    }

    pub fn latest_attempt_at(&self) -> Option<OffsetDateTime> {
        self.latest_attempt_at
    }

    pub fn next_eligible_at(&self) -> Option<OffsetDateTime> {
        self.next_eligible_at
    }
    pub fn poll_dispositions(&self) -> &[super::poll::PollTargetReport] {
        &self.polling.dispositions
    }
    pub fn primary_disposition(&self) -> Option<super::poll::PollDisposition> {
        self.polling
            .dispositions
            .iter()
            .find(|r| r.target.is_some() && r.kind.is_none())
            .map(|r| r.disposition)
    }

    pub fn observations(&self) -> &[RemoteRefObservation] {
        &self.observations
    }

    pub fn contexts(&self) -> &[RemoteContextSnapshot] {
        &self.contexts
    }

    /// The repository-wide cache-loss flag.
    pub(in super::super) fn history_unknown(&self) -> bool {
        self.history_unknown
    }

    /// Whether the snapshot holds a current batch to read absence from.
    pub(in super::super) fn has_current_batch(&self) -> bool {
        self.has_current_batch
    }

    /// Missing rows never prove a deletion. After cache loss, they cannot prove
    /// first-publication eligibility either, except for an explicitly retired
    /// item (R1). A present state row always takes precedence over retirement.
    pub fn publication_evidence_for(
        &self,
        kind: AuthoringKind,
        id: &ItemId,
    ) -> RemotePublicationEvidence {
        let fetched = self.fetch_publication_evidence_for(kind, id);
        if !self
            .polling
            .retired_contexts
            .iter()
            .any(|(k, item)| *k == kind && item == id)
            && self
                .polling
                .verified_publications
                .iter()
                .any(|(k, item)| *k == kind && item == id)
        {
            RemotePublicationEvidence::ObservedPublished
        } else {
            fetched
        }
    }

    /// Whether a fetch has observed the context of `kind` and `id` absent from
    /// the remote after it was published: its stored state is
    /// `remotely_deleted`. A push proves publication, never deletion, and an
    /// absent tracking ref proves neither (decision 35).
    pub(in super::super) fn context_deletion_observed(
        &self,
        kind: AuthoringKind,
        id: &ItemId,
    ) -> bool {
        self.contexts.iter().any(|context| {
            context.kind == Some(kind)
                && context.item_id.as_ref() == Some(id)
                && context.state == RemoteContextState::RemotelyDeleted
        })
    }

    /// Fetch planning must not reinterpret a qualified Push proof as a fetched
    /// ref/absence. The public projection also reports verified Push history.
    pub(in super::super) fn fetch_publication_evidence_for(
        &self,
        kind: AuthoringKind,
        id: &ItemId,
    ) -> RemotePublicationEvidence {
        let explicit = match &self.polling.fetch_evidence {
            Some(rows) => rows
                .iter()
                .find(|(k, item, _)| *k == kind && item == id)
                .map(|(_, _, e)| *e),
            None => self
                .contexts
                .iter()
                .find(|context| context.kind == Some(kind) && context.item_id.as_ref() == Some(id))
                .map(|context| context.publication_evidence),
        };
        explicit.unwrap_or(
            if self.history_unknown
                && !self
                    .polling
                    .retired_contexts
                    .iter()
                    .any(|(k, item)| *k == kind && item == id)
            {
                RemotePublicationEvidence::HistoryUnknown
            } else {
                RemotePublicationEvidence::NeverPublished
            },
        )
    }
}

fn flag(value: i64) -> Result<bool, RepositoryError> {
    match value {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(recovery_required()),
    }
}

fn outcome(value: &str) -> Result<RemoteOutcomeCategory, RepositoryError> {
    Ok(match value {
        "completed" => RemoteOutcomeCategory::Completed,
        "configuration_required" => RemoteOutcomeCategory::ConfigurationRequired,
        "selected_key_unavailable" => RemoteOutcomeCategory::SelectedKeyUnavailable,
        "unlock_required" => RemoteOutcomeCategory::UnlockRequired,
        "host_approval_required" => RemoteOutcomeCategory::HostApprovalRequired,
        "transport_unavailable" => RemoteOutcomeCategory::TransportUnavailable,
        "protocol_rejected" => RemoteOutcomeCategory::ProtocolRejected,
        "cancelled" => RemoteOutcomeCategory::Cancelled,
        "repository_unavailable" => RemoteOutcomeCategory::RepositoryUnavailable,
        _ => return Err(recovery_required()),
    })
}

pub(super) fn outcome_name(value: RemoteOutcomeCategory) -> &'static str {
    match value {
        RemoteOutcomeCategory::Completed => "completed",
        RemoteOutcomeCategory::ConfigurationRequired => "configuration_required",
        RemoteOutcomeCategory::SelectedKeyUnavailable => "selected_key_unavailable",
        RemoteOutcomeCategory::UnlockRequired => "unlock_required",
        RemoteOutcomeCategory::HostApprovalRequired => "host_approval_required",
        RemoteOutcomeCategory::TransportUnavailable => "transport_unavailable",
        RemoteOutcomeCategory::ProtocolRejected => "protocol_rejected",
        RemoteOutcomeCategory::Cancelled => "cancelled",
        RemoteOutcomeCategory::RepositoryUnavailable => "repository_unavailable",
    }
}

/// Why a configuration fence is taken. Every reason bumps the generation and
/// interrupts active operations. A fence that forgets nothing carries the
/// current observation batch and the context rows into the new generation;
/// only a differing identity drops them and forgets the evidence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) enum ConfigurationChange {
    /// Key selection or credentials changed: always fences, forgets nothing.
    Credentials,
    /// The configured remote is unavailable (`plan` is `None`): fences when a
    /// plan was set and keeps the known identity, so the same remote
    /// returning forgets nothing.
    Unavailable,
    /// A validated plan was supplied: fences when it differs from the current
    /// plan, and forgets when it differs from the known identity.
    Plan,
}

/// Configuration preflight supplies only a validated plan and the reason for
/// the fence. No endpoint, key ID, path, or secret-derived fingerprint is
/// stored beyond the endpoint digest.
pub(in super::super) fn configure(
    transaction: &Transaction<'_>,
    repository_id: i64,
    plan: Option<&RemoteRefPlan>,
    change: ConfigurationChange,
) -> Result<i64, RepositoryError> {
    configure_known(transaction, repository_id, plan, change, None)
}

/// The single forget decision. The identity differs from what was last known,
/// so the evidence is about another remote. A first plan (nothing known) forgets
/// nothing.
fn forgets(
    change: ConfigurationChange,
    plan: Option<&RemoteRefPlan>,
    (known_name, known_branch, known_digest): &KnownIdentity,
    current: Option<&RemoteRefPlan>,
    digest: Option<&[u8; 32]>,
) -> bool {
    // NULL known columns (a registry from before they existed) fall back to
    // the plan in force before this change.
    let known_name = known_name
        .as_deref()
        .or_else(|| current.map(RemoteRefPlan::remote_name));
    let known_branch = known_branch
        .as_deref()
        .or_else(|| current.map(RemoteRefPlan::primary_branch));
    (change == ConfigurationChange::Plan
        && plan.is_some_and(|plan| {
            known_name.is_some_and(|name| name != plan.remote_name())
                || known_branch.is_some_and(|branch| branch != plan.primary_branch())
        }))
        || digest.is_some_and(|digest| known_digest.as_ref().is_some_and(|known| known != digest))
}

/// Whether every kept context row carries the refs `plan` gives it; with no
/// plan the rows stay dormant, so they match.
fn kept_rows_match(
    transaction: &Transaction<'_>,
    repository_id: i64,
    plan: Option<&RemoteRefPlan>,
) -> Result<bool, RepositoryError> {
    let Some(plan) = plan else {
        return Ok(true);
    };
    let rows = transaction.prepare("SELECT kind,item_id,remote_ref,tracking_ref FROM remote_context_states WHERE repository_id=?1")
        .and_then(|mut statement| statement.query_map([repository_id],|row| Ok((row.get::<_,String>(0)?,row.get::<_,String>(1)?,row.get::<_,String>(2)?,row.get::<_,String>(3)?)))?.collect::<Result<Vec<_>,_>>()).map_err(|_| recovery_required())?;
    for (kind, id, remote_ref, tracking_ref) in rows {
        let kind = match kind.as_str() {
            "document" => AuthoringKind::Document,
            "ticket" => AuthoringKind::Ticket,
            _ => return Err(recovery_required()),
        };
        let id: ItemId = id.parse().map_err(|_| recovery_required())?;
        let target = plan.context(kind, &id);
        if target.remote_ref() != remote_ref || target.tracking_ref() != tracking_ref {
            return Ok(false);
        }
    }
    Ok(true)
}

/// An `('history_unknown','history_unknown')` row, under `plan`'s refs, for
/// each active context that has no row yet and is not retired: the history
/// of a retired item was consumed (R1), so its new context reads as never
/// published, as it did before the fence.
fn insert_unknown_context_rows(
    transaction: &Transaction<'_>,
    repository_id: i64,
    plan: &RemoteRefPlan,
) -> Result<(), RepositoryError> {
    let active = transaction.prepare("SELECT branch,item_id FROM contexts WHERE repository_id=?1 AND kind='active' ORDER BY branch")
        .and_then(|mut statement| statement.query_map([repository_id],|row| Ok((row.get::<_,String>(0)?,row.get::<_,String>(1)?)))?.collect::<Result<Vec<_>,_>>()).map_err(|_| recovery_required())?;
    let now = OffsetDateTime::now_utc().unix_timestamp().max(0);
    for (branch, id) in active {
        let (kind, item_id) =
            crate::repository::stored_authoring_branch(&branch).ok_or_else(recovery_required)?;
        if item_id.to_string() != id {
            return Err(recovery_required());
        }
        let segment = crate::repository::authoring_kind_segment(&kind);
        let present: bool = transaction.query_row("SELECT EXISTS(SELECT 1 FROM remote_context_states WHERE repository_id=?1 AND kind=?2 AND item_id=?3) OR EXISTS(SELECT 1 FROM retired_contexts WHERE repository_id=?1 AND kind=?2 AND item_id=?3)",params![repository_id,segment,id],|row|row.get(0)).map_err(|_| recovery_required())?;
        if present {
            continue;
        }
        let target = plan.context(kind, &item_id);
        transaction.execute("INSERT INTO remote_context_states(repository_id,remote_ref,tracking_ref,kind,item_id,publication_evidence,state,observed_at) VALUES(?1,?2,?3,?4,?5,'history_unknown','history_unknown',?6)",
            params![repository_id,target.remote_ref(),target.tracking_ref(),segment,id,now]).map_err(|_| recovery_required())?;
    }
    Ok(())
}

/// The owner's resolution of one context (`item resolve-history`): its row
/// becomes `('never_published','history_unknown')` under `plan`'s refs. An
/// explicit `never_published` row is a creation or owner resolution and is
/// safe while the cache-loss flag is set; contexts with no row stay unknown
/// under the flag. The registry's plan must be `plan`.
pub(in super::super) fn record_context_resolved(
    transaction: &Transaction<'_>,
    repository_id: i64,
    plan: &RemoteRefPlan,
    kind: AuthoringKind,
    item_id: &ItemId,
) -> Result<(), RepositoryError> {
    if read_policy(transaction, repository_id)?.plan.as_ref() != Some(plan) {
        return Err(recovery_required());
    }
    let target = plan.context(kind, item_id);
    let now = OffsetDateTime::now_utc().unix_timestamp().max(0);
    transaction.execute("INSERT INTO remote_context_states(repository_id,remote_ref,tracking_ref,kind,item_id,publication_evidence,state,observed_at) VALUES(?1,?2,?3,?4,?5,'never_published','history_unknown',?6) ON CONFLICT(repository_id,remote_ref) DO UPDATE SET publication_evidence='never_published',state='history_unknown',last_advertised_oid=NULL,tracking_oid=NULL,observed_at=excluded.observed_at",
        params![repository_id,target.remote_ref(),target.tracking_ref(),crate::repository::authoring_kind_segment(&kind),item_id.to_string(),now]).map_err(|_| recovery_required())?;
    Ok(())
}

/// The kind and item of each active context of the repository. A row for any
/// other context is a ghost: its context was released or removed by hand.
pub(in super::super) fn active_contexts(
    connection: &Connection,
    repository_id: i64,
) -> Result<Vec<(AuthoringKind, ItemId)>, RepositoryError> {
    let branches = connection
        .prepare("SELECT branch FROM contexts WHERE repository_id=?1 AND kind='active'")
        .and_then(|mut statement| {
            statement
                .query_map([repository_id], |row| row.get::<_, String>(0))?
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(|_| recovery_required())?;
    branches
        .iter()
        .map(|branch| {
            crate::repository::stored_authoring_branch(branch).ok_or_else(recovery_required)
        })
        .collect()
}

/// The active contexts that still read unknown: rows that say so and, while
/// the cache-loss flag is set, active contexts with no row (which
/// `read_snapshot` lists with the evidence `fetch_publication_evidence_for`
/// gives them). A row whose context is no longer active is neither listed nor
/// blocking. With the flag clear, contexts with no row read as never
/// published, so only rows that say unknown are listed.
pub(in super::super) fn unresolved_contexts(
    transaction: &Transaction<'_>,
    repository_id: i64,
) -> Result<(bool, Vec<(AuthoringKind, ItemId)>), RepositoryError> {
    let snapshot = read_snapshot(transaction, repository_id)?;
    let active = active_contexts(transaction, repository_id)?;
    let mut unknown: Vec<(AuthoringKind, ItemId)> = snapshot
        .contexts
        .iter()
        .filter(|context| context.publication_evidence == RemotePublicationEvidence::HistoryUnknown)
        .filter_map(|context| Some((context.kind?, context.item_id.clone()?)))
        .filter(|context| active.contains(context))
        .collect();
    unknown.sort_by_key(|(kind, id)| (authoring_kind_sort(*kind), id.to_string()));
    Ok((snapshot.history_unknown, unknown))
}

fn authoring_kind_sort(kind: AuthoringKind) -> u8 {
    match kind {
        AuthoringKind::Document => 0,
        AuthoringKind::Ticket => 1,
    }
}

/// Clears the cache-loss flag when no context still reads unknown: no row
/// says so, and no active context without a row is unknown under the flag.
/// Returns whether the flag was set and is now clear.
pub(in super::super) fn clear_cache_loss_when_resolved(
    transaction: &Transaction<'_>,
    repository_id: i64,
) -> Result<bool, RepositoryError> {
    let (flag, unknown) = unresolved_contexts(transaction, repository_id)?;
    if !flag || !unknown.is_empty() {
        return Ok(false);
    }
    clear_cache_loss_flag(transaction, repository_id)?;
    Ok(true)
}

/// Clears the flag; the caller has read that it is set and nothing is unknown.
pub(in super::super) fn clear_cache_loss_flag(
    transaction: &Transaction<'_>,
    repository_id: i64,
) -> Result<(), RepositoryError> {
    transaction
        .execute(
            "UPDATE remote_polling_state SET history_unknown=0 WHERE repository_id=?1",
            [repository_id],
        )
        .map(drop)
        .map_err(|_| recovery_required())
}

/// Whether any repository of the registry still has the cache-loss flag set.
/// The marker file is registry-wide, so it outlives a repair that leaves one.
pub(in super::super) fn cache_loss_remains(
    transaction: &Transaction<'_>,
) -> Result<bool, RepositoryError> {
    transaction
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM remote_polling_state WHERE history_unknown=1)",
            [],
            |row| row.get(0),
        )
        .map_err(|_| recovery_required())
}

fn configure_known(
    transaction: &Transaction<'_>,
    repository_id: i64,
    plan: Option<&RemoteRefPlan>,
    change: ConfigurationChange,
    digest: Option<&[u8; 32]>,
) -> Result<i64, RepositoryError> {
    read_snapshot(transaction, repository_id)?;
    let policy = read_policy(transaction, repository_id)?;
    if change != ConfigurationChange::Credentials && policy.plan.as_ref() == plan {
        return Ok(policy.generation);
    }
    let known = read_known_identity(transaction, repository_id)?;
    let forgets = forgets(change, plan, &known, policy.plan.as_ref(), digest);
    let generation = policy
        .generation
        .checked_add(1)
        .ok_or_else(recovery_required)?;
    // Configuration fencing terminates an update executor just like an explicit
    // interruption. Preserve its actual completion/deadline in the same fence TX.
    transaction.execute("UPDATE remote_operation_records SET poll_completed_at=?2,poll_next_eligible_at=(SELECT next_eligible_at FROM remote_polling_state WHERE repository_id=?1) WHERE repository_id=?1 AND poll_kind='update' AND phase IN ('reserved','advertising','persisting','local_prepared')",params![repository_id,OffsetDateTime::now_utc().unix_timestamp().max(0)]).map_err(|_|recovery_required())?;
    transaction.execute("UPDATE remote_operation_records SET phase='interrupted',outcome='configuration_required' WHERE repository_id=?1 AND phase IN ('reserved','advertising','persisting','fetch_prepared','fetch_observed','local_prepared','local_fast_forwarded','push_prepared','push_returned','push_verified','reconciling')",[repository_id]).map_err(|_| recovery_required())?;
    // The mutable current snapshot is invalidated, but a pass referenced by an
    // immutable window or retirement pin is retained as historical intent. It is never made
    // current again: a fence that forgets nothing carries a copy of the
    // current batch to the new generation (below), and that copy is
    // re-validated on every read like any other batch.
    let previous: Option<(i64, String, String)> = transaction.query_row("SELECT id,remote_name,primary_branch FROM remote_observation_batches WHERE repository_id=?1 AND is_current=1", [repository_id], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?))).optional().map_err(|_| recovery_required())?;
    transaction.execute("UPDATE remote_observation_batches SET is_current=0 WHERE repository_id=?1 AND is_current=1", [repository_id]).map_err(|_| recovery_required())?;
    // A fence that forgets nothing carries the evidence into the new
    // generation: the batch and its observations are copied (a batch is only
    // carried to the plan it was observed under; an unavailable plan carries
    // it dormant) and the context rows are kept.
    // Rows kept under refs of another plan (a registry with no known identity
    // and no plan) would make every read fail, so they are forgotten instead.
    let carry = !forgets
        && previous.as_ref().is_none_or(|(_, name, branch)| {
            plan.is_none_or(|plan| plan.remote_name() == name && plan.primary_branch() == branch)
        })
        && kept_rows_match(transaction, repository_id, plan)?;
    let mut carried = None;
    if carry && let Some((old, _, _)) = previous {
        transaction.execute("INSERT INTO remote_observation_batches(repository_id,remote_name,primary_branch,configuration_generation,observed_at,is_current) SELECT repository_id,remote_name,primary_branch,?2,observed_at,1 FROM remote_observation_batches WHERE id=?1",params![old,generation]).map_err(|_| recovery_required())?;
        let new = transaction.last_insert_rowid();
        transaction.execute("INSERT INTO remote_ref_observations(batch_id,ordinal,remote_ref,tracking_ref,classification,advertised_oid,tracking_oid) SELECT ?2,ordinal,remote_ref,tracking_ref,classification,advertised_oid,tracking_oid FROM remote_ref_observations WHERE batch_id=?1",params![old,new]).map_err(|_| recovery_required())?;
        carried = Some(new);
    }
    // Older remote-only migrations may precede the retirement envelope. Once
    // installed, use the same exact holders for parent AND child collection.
    let retirement_hold = if super::super::recovery::has_table(
        transaction,
        "retirement_observation_pins",
    )
    .map_err(|_| recovery_required())?
    {
        " AND NOT EXISTS(SELECT 1 FROM retirement_observation_pins pin WHERE pin.repository_id=batch.repository_id AND pin.observation_batch_id=batch.id)"
    } else {
        ""
    };
    transaction.execute(&format!("DELETE FROM remote_ref_observations WHERE batch_id IN (SELECT batch.id FROM remote_observation_batches batch WHERE batch.repository_id=?1 AND batch.id IS NOT ?2 AND NOT EXISTS(SELECT 1 FROM remote_integration_windows window_pass WHERE window_pass.observation_batch_id=batch.id){retirement_hold})"),params![repository_id,carried]).map_err(|_| recovery_required())?;
    transaction
        .execute(
            &format!("DELETE FROM remote_observation_batches AS batch WHERE repository_id=?1 AND id IS NOT ?2 AND NOT EXISTS(SELECT 1 FROM remote_integration_windows window_pass WHERE window_pass.observation_batch_id=batch.id){retirement_hold}"),
            params![repository_id, carried],
        )
        .map_err(|_| recovery_required())?;
    // Dropped rows are replaced by an unknown row per active context under the
    // new plan, so a context registered afterwards reads as never published.
    if !carry {
        transaction
            .execute(
                "DELETE FROM remote_context_states WHERE repository_id=?1",
                [repository_id],
            )
            .map_err(|_| recovery_required())?;
        // A forgetting fence is always given a plan; the arms of `forgets` that
        // fire without one are unreachable here, so this is fail-closed only.
        let plan = plan.ok_or_else(recovery_required)?;
        insert_unknown_context_rows(transaction, repository_id, plan)?;
    }
    // A fence that carried the evidence says so: a conflict of the
    // generations before it is still about the configured remote.
    if carry {
        record_carried_generation(transaction, repository_id, generation)?;
    }
    transaction.execute("UPDATE remote_polling_state SET configuration_generation=?2,remote_name=?3,primary_branch=?4,automatic_backoff_seconds=NULL,latest_outcome=NULL WHERE repository_id=?1",
        params![repository_id,generation,plan.map(RemoteRefPlan::remote_name),plan.map(RemoteRefPlan::primary_branch)]).map_err(|_| recovery_required())?;
    // The endpoint digests belong to the remote forgotten here. Leaving them
    // would make the next endpoint registration under the new remote read as
    // a digest change and forget again; NULL is "not recorded" and never
    // forgets.
    if forgets {
        transaction.execute("UPDATE remote_polling_state SET endpoint_digest=NULL,known_endpoint_digest=NULL WHERE repository_id=?1", [repository_id]).map_err(|_| recovery_required())?;
    }
    if change == ConfigurationChange::Plan
        && let Some(plan) = plan
    {
        transaction.execute("UPDATE remote_polling_state SET known_remote_name=?2,known_primary_branch=?3 WHERE repository_id=?1",
            params![repository_id,plan.remote_name(),plan.primary_branch()]).map_err(|_| recovery_required())?;
    }
    Ok(generation)
}

/// Selection is global to this registry. Fence every configured repository in
/// the same transaction as the selection edit; a failed fence rolls back both.
pub(in super::super) fn invalidate_key_selection(
    transaction: &Transaction<'_>,
) -> Result<(), RepositoryError> {
    let ids = transaction
        .prepare("SELECT repository_id FROM remote_polling_state WHERE remote_name IS NOT NULL")
        .and_then(|mut statement| {
            statement
                .query_map([], |row| row.get::<_, i64>(0))?
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(|_| recovery_required())?;
    for id in ids {
        let policy = read_policy(transaction, id)?;
        configure(
            transaction,
            id,
            policy.plan.as_ref(),
            ConfigurationChange::Credentials,
        )?;
    }
    Ok(())
}

/// Bind the generation to both validated SSH directions across service/process
/// restarts without persisting locator text or any key/credential identity.
pub(in super::super) fn configure_endpoints(
    tx: &Transaction<'_>,
    id: i64,
    plan: &RemoteRefPlan,
    digest: &[u8; 32],
) -> Result<i64, RepositoryError> {
    let previous = read_endpoint_digest(tx, id)?;
    let has_history: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM remote_observation_batches WHERE repository_id=?1 AND is_current=1) OR EXISTS(SELECT 1 FROM remote_operation_records WHERE repository_id=?1 AND phase IN ('reserved','advertising','persisting','fetch_prepared','fetch_observed','local_prepared','local_fast_forwarded','push_prepared','push_returned','push_verified','reconciling'))", [id], |row| row.get(0))
        .map_err(|_| recovery_required())?;
    let changed = previous
        .as_ref()
        .map_or(has_history, |previous| previous != digest);
    // A digest change under an unchanged plan still fences, like a credentials
    // change; a changed plan fences through `Plan`.
    let plan_changed = read_policy(tx, id)?.plan.as_ref() != Some(plan);
    // `Credentials` for a digest-only change still forgets: `configure_known`
    // compares the digest with the known one.
    let change = if changed && !plan_changed {
        ConfigurationChange::Credentials
    } else {
        ConfigurationChange::Plan
    };
    let generation = configure_known(tx, id, Some(plan), change, Some(digest))?;
    tx.execute(
        "UPDATE remote_polling_state SET endpoint_digest=?2,known_endpoint_digest=?2 WHERE repository_id=?1",
        params![id, digest.as_slice()],
    )
    .map_err(|_| recovery_required())?;
    Ok(generation)
}

/// Full update polling retains retry policy across its own configuration fence.
/// The unchanged advertisement observer still uses configure_endpoints directly.
pub(super) fn configure_poll_endpoints(
    tx: &Transaction<'_>,
    id: i64,
    plan: &RemoteRefPlan,
    digest: &[u8; 32],
) -> Result<i64, RepositoryError> {
    let backoff = read_snapshot(tx, id)?
        .polling()
        .automatic_backoff()
        .map(|value| value.as_secs());
    let generation = configure_endpoints(tx, id, plan, digest)?;
    // Restore only retry metadata, in the same fenced transaction. The actual
    // completion writer decides clear/double/retain from its outcome/invocation.
    tx.execute(
        "UPDATE remote_polling_state SET automatic_backoff_seconds=?2 WHERE repository_id=?1",
        params![id, backoff],
    )
    .map_err(|_| recovery_required())?;
    Ok(generation)
}

type KnownIdentity = (Option<String>, Option<String>, Option<[u8; 32]>);

fn read_known_identity(connection: &Connection, id: i64) -> Result<KnownIdentity, RepositoryError> {
    let (name, branch, digest): (Option<String>, Option<String>, Option<Vec<u8>>) = connection
        .query_row(
            "SELECT known_remote_name,known_primary_branch,known_endpoint_digest FROM remote_polling_state WHERE repository_id=?1",
            [id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .map_err(|_| recovery_required())?;
    let digest = digest
        .map(|value| value.try_into().map_err(|_| recovery_required()))
        .transpose()?;
    Ok((name, branch, digest))
}

fn read_endpoint_digest(
    connection: &Connection,
    id: i64,
) -> Result<Option<[u8; 32]>, RepositoryError> {
    let value: Option<Vec<u8>> = connection
        .query_row(
            "SELECT endpoint_digest FROM remote_polling_state WHERE repository_id=?1",
            [id],
            |row| row.get(0),
        )
        .map_err(|_| recovery_required())?;
    value
        .map(|value| value.try_into().map_err(|_| recovery_required()))
        .transpose()
}

#[allow(dead_code)]
pub(in super::super) fn record_outcome(
    transaction: &Transaction<'_>,
    repository_id: i64,
    category: RemoteOutcomeCategory,
    backoff: Option<AutomaticBackoff>,
) -> Result<(), RepositoryError> {
    read_snapshot(transaction, repository_id)?;
    transaction.execute("UPDATE remote_polling_state SET latest_outcome=?2,automatic_backoff_seconds=?3 WHERE repository_id=?1",
        params![repository_id,outcome_name(category),backoff.map(|value| value.duration().as_secs())]).map_err(|_| recovery_required())?;
    Ok(())
}

/// Called alongside the outcome/phase writes inside the finishing transaction.
/// `None` preserves the existing deadline (explicit failure or cancellation).
/// Retry backoff remains owned by reservation finish, not this timestamp writer.
pub(super) fn record_poll_attempt(
    transaction: &Transaction<'_>,
    repository_id: i64,
    completed_at: OffsetDateTime,
    next_eligible_at: Option<OffsetDateTime>,
) -> Result<(), RepositoryError> {
    let completed_at = completed_at.unix_timestamp();
    let next = next_eligible_at.map(OffsetDateTime::unix_timestamp);
    poll_time(Some(completed_at))?;
    poll_time(next)?;
    let changed = transaction.execute(
        "UPDATE remote_polling_state SET latest_attempt_at=?2,next_eligible_at=coalesce(?3,next_eligible_at) WHERE repository_id=?1",
        params![repository_id, completed_at, next],
    ).map_err(|_| recovery_required())?;
    if changed != 1 {
        return Err(recovery_required());
    }
    Ok(())
}

/// Records the attempt of a first-time setup's poll where the desktop reads
/// it (design Part G): the outcome (`Completed` for any answered
/// advertisement, `stopped_by` the transport's stop otherwise), the attempt's
/// time and the next eligible time, as an ordinary poll's finish writes them.
/// No remote row is reserved, so the rows of the poll are not touched.
pub(in super::super) fn record_setup_poll_attempt(
    transaction: &Transaction<'_>,
    repository_id: i64,
    stopped_by: Option<&crate::repository::transport::SshTransportErrorKind>,
    invocation: super::RemotePollInvocation,
    now: OffsetDateTime,
) -> Result<(), RepositoryError> {
    let category = stopped_by.map_or(
        RemoteOutcomeCategory::Completed,
        super::observation::transport_category,
    );
    let policy = read_snapshot(transaction, repository_id)?.polling().clone();
    let next = super::poll::next_eligible(category, invocation, now, &policy);
    // The backoff grows for an automatic stop the network may cure, is
    // cleared by an answered advertisement and is kept otherwise.
    let backoff = match category {
        RemoteOutcomeCategory::Completed => None,
        RemoteOutcomeCategory::TransportUnavailable | RemoteOutcomeCategory::ProtocolRejected
            if invocation == super::RemotePollInvocation::Automatic =>
        {
            next.and_then(|at| u64::try_from((at - now).whole_seconds()).ok())
                .and_then(|seconds| AutomaticBackoff::from_seconds(seconds).ok())
        }
        _ => policy
            .automatic_backoff()
            .and_then(|current| AutomaticBackoff::from_seconds(current.as_secs()).ok()),
    };
    record_outcome(transaction, repository_id, category, backoff)?;
    record_poll_attempt(transaction, repository_id, now, next)
}

/// Invoke only with the complete result of a successful advertisement. Failed,
/// partial, or cancelled calls use record_outcome and leave the current batch.
/// The caller wraps this in with_transaction; a stale configuration is rejected
/// before writes. No guard or transaction spans transport work.
#[allow(dead_code)]
pub(in super::super) fn complete_batch(
    transaction: &Transaction<'_>,
    repository_id: i64,
    plan: &RemoteRefPlan,
    generation: i64,
    observations: &[RemoteRefObservation],
    observed_at: i64,
) -> Result<i64, RepositoryError> {
    let batch = persist_complete_advertisement(
        transaction,
        repository_id,
        plan,
        generation,
        observations,
        observed_at,
    )?;
    record_outcome(
        transaction,
        repository_id,
        RemoteOutcomeCategory::Completed,
        None,
    )?;
    Ok(batch)
}

/// Shared complete-advertisement model, independent of polling retry policy.
pub(in super::super) fn persist_complete_advertisement(
    transaction: &Transaction<'_>,
    repository_id: i64,
    plan: &RemoteRefPlan,
    generation: i64,
    observations: &[RemoteRefObservation],
    observed_at: i64,
) -> Result<i64, RepositoryError> {
    read_snapshot(transaction, repository_id)?;
    let policy = read_policy(transaction, repository_id)?;
    if observed_at < 0 || policy.generation != generation || policy.plan.as_ref() != Some(plan) {
        return Err(recovery_required());
    }
    let mut seen = std::collections::HashSet::new();
    for observation in observations {
        if observation.classification == RemoteRefClassification::MalformedContext {
            continue;
        }
        let target = observation.target.as_ref().ok_or_else(recovery_required)?;
        if plan.target_for_advertised_ref(target.remote_ref()).as_ref() != Some(target)
            || plan.classify_advertised_ref(target.remote_ref()).as_ref()
                != Some(&observation.classification)
            || !seen.insert(target.remote_ref())
        {
            return Err(recovery_required());
        }
    }
    transaction.execute("UPDATE remote_observation_batches SET is_current=0 WHERE repository_id=?1 AND is_current=1",[repository_id]).map_err(|_| recovery_required())?;
    transaction.execute("INSERT INTO remote_observation_batches(repository_id,remote_name,primary_branch,configuration_generation,observed_at,is_current) VALUES(?1,?2,?3,?4,?5,1)",
        params![repository_id,plan.remote_name(),plan.primary_branch(),generation,observed_at]).map_err(|_| recovery_required())?;
    let batch = transaction.last_insert_rowid();
    // Last successful OIDs survive an absent advertisement. Unknown history
    // cannot turn into a deletion merely because an empty batch completed.
    transaction.execute("UPDATE remote_context_states SET state='remotely_deleted',observed_at=?2 WHERE repository_id=?1 AND publication_evidence='observed_published'",params![repository_id,observed_at]).map_err(|_| recovery_required())?;
    for (ordinal, observation) in observations.iter().enumerate() {
        let (target, classification) = match observation.classification {
            RemoteRefClassification::Primary => (observation.target.as_ref(), "primary"),
            RemoteRefClassification::RecognizedContext { .. } => {
                (observation.target.as_ref(), "context")
            }
            RemoteRefClassification::MalformedContext => (None, "malformed"),
        };
        transaction.execute("INSERT INTO remote_ref_observations(batch_id,ordinal,remote_ref,tracking_ref,classification,advertised_oid,tracking_oid) VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![batch,ordinal as i64,target.map(RemoteRefTarget::remote_ref),target.map(RemoteRefTarget::tracking_ref),classification,observation.advertised_oid.to_string(),observation.tracking_oid.map(|value|value.to_string())]).map_err(|_| recovery_required())?;
        if let RemoteRefClassification::RecognizedContext { kind, ref item_id } =
            observation.classification
        {
            let target = plan.context(kind, item_id);
            let kind = match kind {
                AuthoringKind::Document => "document",
                AuthoringKind::Ticket => "ticket",
            };
            transaction.execute("INSERT INTO remote_context_states(repository_id,remote_ref,tracking_ref,kind,item_id,last_advertised_oid,tracking_oid,publication_evidence,state,observed_at) VALUES(?1,?2,?3,?4,?5,?6,?7,'observed_published','unmaterialized',?8) ON CONFLICT(repository_id,remote_ref) DO UPDATE SET last_advertised_oid=excluded.last_advertised_oid,tracking_oid=excluded.tracking_oid,publication_evidence='observed_published',state='unmaterialized',observed_at=excluded.observed_at",
                params![repository_id,target.remote_ref(),target.tracking_ref(),kind,item_id.to_string(),observation.advertised_oid.to_string(),observation.tracking_oid.map(|value|value.to_string()),observed_at]).map_err(|_| recovery_required())?;
            transaction.execute("DELETE FROM retired_contexts WHERE repository_id=?1 AND kind=?2 AND item_id=?3",params![repository_id,kind,item_id.to_string()]).map_err(|_|recovery_required())?;
        }
    }
    Ok(batch)
}

fn oid(value: Option<String>) -> Result<Option<Oid>, RepositoryError> {
    value
        .map(|value| {
            let parsed = Oid::from_str(&value).map_err(|_| recovery_required())?;
            if parsed.to_string() != value {
                return Err(recovery_required());
            }
            Ok(parsed)
        })
        .transpose()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct IntegrationWindowIntent {
    pub observation_batch_id: i64,
    pub local_oid: Oid,
    pub primary_oid: Oid,
    /// None records an absent context slot; primary remains ordinal one.
    pub context_oid: Option<Oid>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct IntegrationWindowEvidence {
    pub number: u32,
    /// Window zero is the legacy envelope and has no invented pass proof.
    pub intent: Option<IntegrationWindowIntent>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct IntegrationStepIntent {
    pub ordinal: u8,
    pub stage: IntegrationStage,
    pub local_oid: Oid,
    pub incoming_oid: Oid,
    pub baseline_tree_oid: Oid,
    pub baseline_index_digest: [u8; 32],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct IdentityConfirmationIntent {
    pub confirmation_id: crate::repository::OperationId,
    pub input_digest: [u8; 32],
    pub configuration_digest: [u8; 32],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ResolutionAttemptIntent {
    pub attempt_id: crate::repository::OperationId,
    pub step_ordinal: u8,
    pub observation_digest: [u8; 32],
    pub input_digest: [u8; 32],
    /// Immutable observation of every mutable local input before resolution.
    pub preflight_digest: [u8; 32],
    pub identity_confirmation_id: Option<crate::repository::OperationId>,
    /// Time of the resolution commit, in seconds since the epoch and minutes
    /// east of UTC. Recorded once when the attempt is first prepared; an
    /// identical retry keeps the recorded value, so it is not replay input.
    pub commit_time: (i64, i32),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ResolutionPathIntent {
    pub ordinal: u32,
    pub path_digest: [u8; 32],
    pub expected_digest: [u8; 32],
    pub result_digest: [u8; 32],
    /// Exact descriptor-read worktree state before any owned replacement.
    pub prewrite_digest: [u8; 32],
    pub base_blob_oid: Option<Oid>,
    pub local_blob_oid: Option<Oid>,
    pub incoming_blob_oid: Option<Oid>,
    pub mode: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum IntegrationStepPhase {
    Prepared,
    Applying,
    ConflictPending,
    ResolutionPrepared,
    CommitPrepared,
    Applied,
    RecoveryRequired,
    /// A step its person gave up (stored `applying` with its installed conflict
    /// unrecorded, `conflict_pending`, `resolution_prepared` or `commit_prepared`): the stored phase is
    /// unchanged and `remote_conflict_give_ups` holds the record. Only the
    /// readers of a step produce it, and nothing writes it.
    GivenUp,
}

impl IntegrationStepPhase {
    fn parse(value: &str) -> Result<Self, RepositoryError> {
        Ok(match value {
            "prepared" => Self::Prepared,
            "applying" => Self::Applying,
            "conflict_pending" => Self::ConflictPending,
            "resolution_prepared" => Self::ResolutionPrepared,
            "commit_prepared" => Self::CommitPrepared,
            "applied" => Self::Applied,
            "recovery_required" => Self::RecoveryRequired,
            _ => return Err(recovery_required()),
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct IntegrationStepEvidence {
    pub window_number: u32,
    pub intent: IntegrationStepIntent,
    pub phase: IntegrationStepPhase,
    pub candidate_oid: Option<Oid>,
    pub result_oid: Option<Oid>,
    pub observed_tree_oid: Option<Oid>,
    pub conflict_digest: Option<[u8; 32]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) enum PollKind {
    Observe,
    Update,
}

#[allow(dead_code)] // Mirrors the whole envelope row; some columns are read only by tests.
#[derive(Clone, Debug)]
pub(in super::super) struct StoredRemoteOperation {
    pub id: i64,
    pub operation_id: crate::repository::OperationId,
    pub generation: i64,
    pub target: RemoteOperationTarget,
    pub priority: RemoteOperationPriority,
    pub poll_kind: Option<PollKind>,
    pub phase: RemoteOperationPhase,
    pub completed_step: Option<RemoteOperationSafePoint>,
    pub local_oid: Option<Oid>,
    pub tracking_oid: Option<Oid>,
    pub advertised_oid: Option<Oid>,
    pub created_at: i64,
    pub updated_at: i64,
    pub outcome: Option<RemoteOutcomeCategory>,
    pub yield_requested: bool,
    pub cancel_requested: bool,
    pub owner_epoch: i64,
    pub sync_checkpoint: Option<SynchronizationCheckpoint>,
    pub sync_evidence: SynchronizationEvidence,
    pub authority: Option<SynchronizationAuthority>,
    pub index_pending: bool,
    pub reconciliation_required: bool,
}

/// Every decoded envelope also sees whether an append-only publication journal
/// exists and which OID its newest attempt verified. An authoritative outcome
/// after a superseded legacy Push intent is proved by that row alone; the
/// immutable legacy push columns keep describing the old intent.
macro_rules! operation_select {
    () => {
        "SELECT *,(SELECT count(*) FROM remote_publication_attempts attempt WHERE attempt.operation_record_id=remote_operation_records.id) AS publication_count,(SELECT CASE WHEN attempt.phase='verified' THEN attempt.candidate_oid END FROM remote_publication_attempts attempt WHERE attempt.operation_record_id=remote_operation_records.id ORDER BY attempt.number DESC LIMIT 1) AS published_oid FROM remote_operation_records"
    };
}

fn operation_from_row(row: &rusqlite::Row<'_>) -> Result<StoredRemoteOperation, RepositoryError> {
    let text = |name| row.get::<_, String>(name).map_err(|_| recovery_required());
    let optional = |name| {
        row.get::<_, Option<String>>(name)
            .map_err(|_| recovery_required())
    };
    let number = |name| row.get::<_, i64>(name).map_err(|_| recovery_required());
    let plan = RemoteRefPlan::from_configuration(&text("remote_name")?, &text("primary_branch")?)
        .map_err(|_| recovery_required())?;
    let target = match text("action")?.as_str() {
        "poll" => RemoteOperationTarget::for_poll(&plan),
        "synchronize_primary" => RemoteOperationTarget::for_primary_synchronization(&plan),
        action @ ("synchronize_context" | "promote" | "close") => {
            let action = match action {
                "synchronize_context" => RemoteOperationAction::SynchronizeContext,
                "promote" => RemoteOperationAction::Promote,
                _ => RemoteOperationAction::Close,
            };
            let kind = match optional("kind")?.as_deref() {
                Some("document") => AuthoringKind::Document,
                Some("ticket") => AuthoringKind::Ticket,
                _ => return Err(recovery_required()),
            };
            let id = optional("item_id")?
                .ok_or_else(recovery_required)?
                .parse()
                .map_err(|_| recovery_required())?;
            RemoteOperationTarget::for_context(&plan, action, kind, id)
                .map_err(|_| recovery_required())?
        }
        _ => return Err(recovery_required()),
    };
    if target.primary_ref.remote_ref() != text("primary_ref")?
        || target.primary_ref.tracking_ref() != text("primary_tracking_ref")?
        || target.context_ref().map(RemoteRefTarget::remote_ref)
            != optional("context_ref")?.as_deref()
        || target.context_ref().map(RemoteRefTarget::tracking_ref)
            != optional("context_tracking_ref")?.as_deref()
        || target.local_branch() != optional("local_branch")?.as_deref()
        || (target.item().is_none()
            && (optional("kind")?.is_some() || optional("item_id")?.is_some()))
    {
        return Err(recovery_required());
    }
    let phase = stored_phase(&text("phase")?).ok_or_else(recovery_required)?;
    let poll_kind = match (target.action(), optional("poll_kind")?.as_deref()) {
        (RemoteOperationAction::Poll, None | Some("observe")) => Some(PollKind::Observe),
        (RemoteOperationAction::Poll, Some("update")) => Some(PollKind::Update),
        (_, None) => None,
        _ => return Err(recovery_required()),
    };
    let priority = match text("priority")?.as_str() {
        "poll" => RemoteOperationPriority::Poll,
        "manual" => RemoteOperationPriority::Manual,
        _ => return Err(recovery_required()),
    };
    let completed_step = optional("completed_step")?
        .map(|step| {
            Ok(match step.as_str() {
                "before_transport" => RemoteOperationSafePoint::BeforeTransport,
                "after_advertisement" => RemoteOperationSafePoint::AfterAdvertisement,
                "between_observations" => RemoteOperationSafePoint::BetweenObservations,
                "before_batch_commit" => RemoteOperationSafePoint::BeforeBatchCommit,
                "after_batch_commit" => RemoteOperationSafePoint::AfterBatchCommit,
                "before_local_mutation" => RemoteOperationSafePoint::BeforeLocalMutation,
                "before_fetch" => RemoteOperationSafePoint::BeforeFetch,
                "after_fetch" => RemoteOperationSafePoint::AfterFetch,
                "before_local_update" => RemoteOperationSafePoint::BeforeLocalUpdate,
                "after_local_update" => RemoteOperationSafePoint::AfterLocalUpdate,
                "before_push" => RemoteOperationSafePoint::BeforePush,
                "after_push_return" => RemoteOperationSafePoint::AfterPushReturn,
                "after_push_verification" => RemoteOperationSafePoint::AfterPushVerification,
                "before_discovery" => RemoteOperationSafePoint::BeforeDiscovery,
                _ => return Err(recovery_required()),
            })
        })
        .transpose()?;
    let created_at = number("created_at")?;
    let updated_at = number("updated_at")?;
    let generation = number("configuration_generation")?;
    let local_oid = oid(optional("local_oid")?)?;
    let owner_epoch = number("owner_epoch")?;
    if created_at < 0
        || updated_at < created_at
        || generation < 0
        || owner_epoch < 0
        || (priority == RemoteOperationPriority::Poll
            && target.action() != RemoteOperationAction::Poll)
        || (target.action() == RemoteOperationAction::Poll && local_oid.is_some())
    {
        return Err(recovery_required());
    }
    let sync_checkpoint = optional("sync_checkpoint")?
        .as_deref()
        .map(SynchronizationCheckpoint::parse)
        .transpose()?;
    let sync_evidence = SynchronizationEvidence {
        expected_oid: oid(optional("expected_oid")?)?,
        local_oid,
        tracking_oid: oid(optional("tracking_oid")?)?,
        primary_tracking_oid: oid(optional("primary_tracking_oid")?)?,
        push_oid: oid(optional("push_oid")?)?,
        push_advertised_oid: oid(optional("push_advertised_oid")?)?,
    };
    let authority = match (
        optional("authoritative_kind")?.as_deref(),
        oid(optional("authoritative_oid")?)?,
    ) {
        (None, None) => None,
        (Some("published"), Some(oid)) => Some(SynchronizationAuthority::Published(oid)),
        (Some("already_current"), Some(oid)) => Some(SynchronizationAuthority::AlreadyCurrent(oid)),
        _ => return Err(recovery_required()),
    };
    let index_pending = flag(number("index_pending")?)?;
    let reconciliation_required = flag(number("reconciliation_required")?)?;
    let publication_count = number("publication_count")?;
    let published_oid = oid(optional("published_oid")?)?;
    let is_sync = matches!(
        target.action(),
        RemoteOperationAction::SynchronizePrimary | RemoteOperationAction::SynchronizeContext
    );
    let poll_local_phase =
        poll_kind == Some(PollKind::Update) && phase == RemoteOperationPhase::LocalPrepared;
    if poll_local_phase
        && !matches!(
            completed_step,
            Some(
                RemoteOperationSafePoint::BeforeLocalMutation
                    | RemoteOperationSafePoint::BeforeDiscovery
            )
        )
    {
        return Err(recovery_required());
    }
    let sync_phase = !poll_local_phase
        && matches!(
            phase,
            RemoteOperationPhase::FetchPrepared
                | RemoteOperationPhase::FetchObserved
                | RemoteOperationPhase::LocalPrepared
                | RemoteOperationPhase::LocalFastForwarded
                | RemoteOperationPhase::PushPrepared
                | RemoteOperationPhase::PushReturned
                | RemoteOperationPhase::PushVerified
                | RemoteOperationPhase::Reconciling
        );
    let checkpoint_phase = sync_checkpoint.map(|checkpoint| match checkpoint {
        SynchronizationCheckpoint::FetchPrepared => RemoteOperationPhase::FetchPrepared,
        SynchronizationCheckpoint::FetchObserved => RemoteOperationPhase::FetchObserved,
        SynchronizationCheckpoint::LocalPrepared => RemoteOperationPhase::LocalPrepared,
        SynchronizationCheckpoint::LocalFastForwarded => RemoteOperationPhase::LocalFastForwarded,
        SynchronizationCheckpoint::PushPrepared => RemoteOperationPhase::PushPrepared,
        SynchronizationCheckpoint::PushReturned => RemoteOperationPhase::PushReturned,
        SynchronizationCheckpoint::PushVerified => RemoteOperationPhase::PushVerified,
        SynchronizationCheckpoint::DiscoveryPending => RemoteOperationPhase::Completed,
    });
    // The first publication of a primary the remote does not have yet has
    // no fetched primary: its push checkpoints hold none.
    let first_primary_publication = target.action() == RemoteOperationAction::SynchronizePrimary
        && matches!(
            sync_checkpoint,
            Some(
                SynchronizationCheckpoint::PushPrepared
                    | SynchronizationCheckpoint::PushReturned
                    | SynchronizationCheckpoint::PushVerified
                    | SynchronizationCheckpoint::DiscoveryPending
            )
        );
    let effect_prepared = matches!(
        sync_checkpoint,
        Some(
            SynchronizationCheckpoint::LocalPrepared
                | SynchronizationCheckpoint::LocalFastForwarded
                | SynchronizationCheckpoint::PushPrepared
                | SynchronizationCheckpoint::PushReturned
                | SynchronizationCheckpoint::PushVerified
                | SynchronizationCheckpoint::DiscoveryPending
        )
    );
    let push_prepared = matches!(
        sync_checkpoint,
        Some(
            SynchronizationCheckpoint::PushPrepared
                | SynchronizationCheckpoint::PushReturned
                | SynchronizationCheckpoint::PushVerified
                | SynchronizationCheckpoint::DiscoveryPending
        )
    );
    if (sync_phase && phase != RemoteOperationPhase::Reconciling && checkpoint_phase != Some(phase))
        || (phase == RemoteOperationPhase::Reconciling && !reconciliation_required)
        || (effect_prepared
            && (sync_evidence.expected_oid.is_none()
                || sync_evidence.local_oid.is_none()
                || (sync_evidence.primary_tracking_oid.is_none() && !first_primary_publication)))
        || (push_prepared
            && (sync_evidence.push_oid.is_none()
                || sync_evidence.local_oid != sync_evidence.push_oid))
        || (sync_checkpoint == Some(SynchronizationCheckpoint::PushVerified)
            && sync_evidence.push_advertised_oid != sync_evidence.push_oid)
        || (sync_checkpoint == Some(SynchronizationCheckpoint::DiscoveryPending)
            && authority.is_none())
        || (!is_sync
            && (sync_phase
                || sync_checkpoint.is_some()
                || authority.is_some()
                || index_pending
                || reconciliation_required
                || sync_evidence.expected_oid.is_some()
                || sync_evidence.push_oid.is_some()
                || sync_evidence.primary_tracking_oid.is_some()
                || sync_evidence.push_advertised_oid.is_some()))
        || (index_pending && authority.is_none())
        || authority.is_some_and(|value| {
            sync_checkpoint != Some(SynchronizationCheckpoint::DiscoveryPending)
                || phase != RemoteOperationPhase::Completed
                || reconciliation_required
                || if publication_count == 0 {
                    sync_evidence.local_oid != Some(value.oid())
                        || sync_evidence.push_oid != Some(value.oid())
                        || sync_evidence.push_advertised_oid != Some(value.oid())
                } else {
                    published_oid != Some(value.oid())
                }
        })
        || (publication_count != 0 && (!is_sync || sync_evidence.push_oid.is_none()))
    {
        return Err(recovery_required());
    }
    Ok(StoredRemoteOperation {
        id: number("id")?,
        operation_id: crate::repository::OperationId::parse(&text("operation_ulid")?)
            .map_err(|_| recovery_required())?,
        generation,
        target,
        priority,
        poll_kind,
        phase,
        completed_step,
        local_oid,
        tracking_oid: oid(optional("tracking_oid")?)?,
        advertised_oid: oid(optional("advertised_oid")?)?,
        created_at,
        updated_at,
        outcome: optional("outcome")?.as_deref().map(outcome).transpose()?,
        yield_requested: flag(number("yield_requested")?)?,
        cancel_requested: flag(number("cancel_requested")?)?,
        owner_epoch,
        sync_checkpoint,
        sync_evidence,
        authority,
        index_pending,
        reconciliation_required,
    })
}

pub(in super::super) fn read_operations(
    connection: &Connection,
    repository_id: i64,
) -> Result<Vec<StoredRemoteOperation>, RepositoryError> {
    let records = read_operation_rows(connection, repository_id, false)?;
    for record in &records {
        audit_merge_evidence(connection, record)?;
    }
    Ok(records)
}

pub(super) fn read_operation_rows(
    connection: &Connection,
    repository_id: i64,
    active_only: bool,
) -> Result<Vec<StoredRemoteOperation>, RepositoryError> {
    let query = if active_only {
        concat!(
            operation_select!(),
            " WHERE repository_id=?1 AND phase IN ('reserved','advertising','persisting','fetch_prepared','fetch_observed','local_prepared','local_fast_forwarded','push_prepared','push_returned','push_verified','reconciling') ORDER BY id"
        )
    } else {
        concat!(operation_select!(), " WHERE repository_id=?1 ORDER BY id")
    };
    let records = connection
        .prepare(query)
        .and_then(|mut statement| {
            statement
                .query_map([repository_id], |row| Ok(operation_from_row(row)))?
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(|_| recovery_required())?
        .into_iter()
        .collect::<Result<Vec<_>, _>>()?;
    for record in &records {
        audit_merge_evidence(connection, record)?;
    }
    Ok(records)
}

pub(in super::super) fn read_operation(
    connection: &Connection,
    repository_id: i64,
    operation_id: crate::repository::OperationId,
) -> Result<Option<StoredRemoteOperation>, RepositoryError> {
    let record = connection
        .query_row(
            concat!(
                operation_select!(),
                " WHERE repository_id=?1 AND operation_ulid=?2"
            ),
            params![repository_id, operation_id.to_string()],
            |row| Ok(operation_from_row(row)),
        )
        .optional()
        .map_err(|_| recovery_required())?
        .transpose()?;
    if let Some(record) = &record {
        audit_merge_evidence(connection, record)?;
    }
    Ok(record)
}

/// The phase a remote operation record names, or `None` for a name no
/// phase has.
fn stored_phase(stored: &str) -> Option<RemoteOperationPhase> {
    Some(match stored {
        "reserved" => RemoteOperationPhase::Reserved,
        "advertising" => RemoteOperationPhase::Advertising,
        "persisting" => RemoteOperationPhase::Persisting,
        "completed" => RemoteOperationPhase::Completed,
        "interrupted" => RemoteOperationPhase::Interrupted,
        "cancelled" => RemoteOperationPhase::Cancelled,
        "failed" => RemoteOperationPhase::Failed,
        "fetch_prepared" => RemoteOperationPhase::FetchPrepared,
        "fetch_observed" => RemoteOperationPhase::FetchObserved,
        "local_prepared" => RemoteOperationPhase::LocalPrepared,
        "local_fast_forwarded" => RemoteOperationPhase::LocalFastForwarded,
        "push_prepared" => RemoteOperationPhase::PushPrepared,
        "push_returned" => RemoteOperationPhase::PushReturned,
        "push_verified" => RemoteOperationPhase::PushVerified,
        "reconciling" => RemoteOperationPhase::Reconciling,
        _ => return None,
    })
}

/// Where the remote operation `operation_id` of the registration at
/// `root_path` stands, for the mutation boundary's settling.
///
/// This reads the row's own columns and nothing else: it needs no
/// repository on disk, and it does not audit the row as `read_operation`
/// does. A root with no registration has no remote operations.
///
/// An operation is pending in a phase that holds the registration's
/// reservation, and when it was interrupted or it failed: it then stopped
/// with work that only a call under its ID takes up again, a pending
/// merge conflict among it. A completed or a cancelled operation is
/// final, and owes work while its index hand-off is pending or its
/// reconciliation is recorded as required, because Git may hold what it
/// started.
#[allow(clippy::result_large_err)] // `ReadError` carries its scope by value.
pub(in super::super) fn lookup_operation(
    connection: &Connection,
    root_path: &str,
    operation_id: crate::repository::OperationId,
) -> Result<JournalRow, ReadError> {
    let row: Option<(String, bool, bool)> = connection
        .query_row(
            "SELECT operation.phase, operation.index_pending,
                    operation.reconciliation_required
               FROM remote_operation_records operation
               JOIN repositories repository ON repository.id = operation.repository_id
              WHERE repository.root_path = ?1 AND operation.operation_ulid = ?2",
            params![root_path, operation_id.to_string()],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    let Some((stored, index_pending, reconciliation_required)) = row else {
        return Ok(JournalRow::Absent);
    };
    let phase = stored_phase(&stored).ok_or_else(|| ReadError::new(ResultCode::InternalError))?;
    let owes_work = index_pending || reconciliation_required;
    Ok(match phase {
        RemoteOperationPhase::Reserved
        | RemoteOperationPhase::Advertising
        | RemoteOperationPhase::Persisting
        | RemoteOperationPhase::FetchPrepared
        | RemoteOperationPhase::FetchObserved
        | RemoteOperationPhase::LocalPrepared
        | RemoteOperationPhase::LocalFastForwarded
        | RemoteOperationPhase::PushPrepared
        | RemoteOperationPhase::PushReturned
        | RemoteOperationPhase::PushVerified
        | RemoteOperationPhase::Reconciling
        | RemoteOperationPhase::Interrupted
        | RemoteOperationPhase::Failed => JournalRow::Pending(PendingOperation::Remote { phase }),
        RemoteOperationPhase::Completed => JournalRow::Final {
            kind: FinalKind::Completed,
            owes_work,
            checkpointed: true,
        },
        RemoteOperationPhase::Cancelled => JournalRow::Final {
            kind: FinalKind::Cancelled,
            owes_work,
            checkpointed: true,
        },
    })
}

/// Whether the remote operation `operation_id` of the registration at
/// `root_path` was begun under another configuration generation than
/// the registration is at now. A change of the remote's endpoints or of
/// the selected key raises the generation and interrupts every operation
/// that held the reservation; nothing takes such an operation up again,
/// since a restart refuses a row of another generation. `false` for no
/// row.
///
/// The generation is what the domain itself tests. An operation that
/// ran to its end keeps the generation it ran under and is not fenced
/// by this: its caller asks only of a row that has not ended.
#[allow(clippy::result_large_err)] // `ReadError` carries its scope by value.
pub(in super::super) fn lookup_fenced(
    connection: &Connection,
    root_path: &str,
    operation_id: crate::repository::OperationId,
) -> Result<bool, ReadError> {
    let row: Option<(i64, i64, i64)> = connection
        .query_row(
            "SELECT operation.id, operation.repository_id, operation.configuration_generation
               FROM remote_operation_records operation
               JOIN repositories repository ON repository.id = operation.repository_id
              WHERE repository.root_path = ?1 AND operation.operation_ulid = ?2",
            params![root_path, operation_id.to_string()],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    let Some((record_id, repository_id, row_generation)) = row else {
        return Ok(false);
    };
    // A conflict carried into the newer generation is not fenced: its own
    // remote is still the configured one.
    let carried = has_conflict_history(connection, record_id)
        .and_then(|history| {
            Ok(history && conflict_generation_accepted(connection, repository_id, row_generation)?)
        })
        .map_err(|_| rusqlite::Error::InvalidQuery)?;
    Ok(!carried
        && row_generation
            != generation(connection, repository_id).map_err(|_| rusqlite::Error::InvalidQuery)?)
}

/// A closure record that is a branch record (Part D, R-3): any but the direct
/// close, whose second child slot is the primary's. The one test every read
/// of the slot that tells the two apart makes.
const BRANCH_RECORD: &str = "NOT (integration_mode = 'direct' AND action = 'close')";

/// The child that the promotion or closure `operation_id` of the repository
/// `repository_id` holds now (decision 34): the outer `None` when
/// `operation_id` is no lifecycle parent of it, the inner one when the parent
/// has no child yet. A plain read of the parent's own row, as `conflict show`
/// and `conflict resolve` map a parent's ID to its child.
///
/// A promotion's or a direct close's child is its context child. A branch
/// record has two slots: once its publication child exists (`primary_attempt`
/// above 0) every call of the record goes straight to it and the context
/// child is done with, so the publication child is the current one; before
/// that, the context child (a new branch never has one: its first slot stays
/// empty). A stored ID that isn't one is `recovery_required`, never "no
/// child".
#[allow(clippy::result_large_err)] // `ReadError` carries its scope by value.
pub(in super::super) fn lifecycle_context_child(
    connection: &Connection,
    repository_id: i64,
    operation_id: crate::repository::OperationId,
) -> Result<Option<Option<crate::repository::OperationId>>, ReadError> {
    let row: Option<Option<String>> = connection
        .query_row(
            &format!(
                "SELECT context_sync_id FROM document_promotions
                  WHERE repository_id = ?1 AND operation_id = ?2
                 UNION ALL
                 SELECT CASE WHEN {BRANCH_RECORD}
                             THEN COALESCE(primary_sync_id, context_sync_id)
                             ELSE context_sync_id END
                   FROM ticket_closures
                  WHERE repository_id = ?1 AND operation_id = ?2
                 LIMIT 1"
            ),
            params![repository_id, operation_id.to_string()],
            |row| row.get(0),
        )
        .optional()?;
    row.map(|child| child.as_deref().map(stored_operation_id).transpose())
        .transpose()
}

/// An operation ID a parent's row stores: one that isn't is
/// `recovery_required`.
#[allow(clippy::result_large_err)] // `ReadError` carries its scope by value.
fn stored_operation_id(text: &str) -> Result<crate::repository::OperationId, ReadError> {
    crate::repository::OperationId::parse(text).map_err(|_| recovery_required().into())
}

/// The promotion or closure of the repository `repository_id` whose child is
/// `child` now, if one is (decision 34): a promotion's or a closure's context
/// child, and a branch record's publication child (a direct close's primary
/// child is no one's to map). A stored ID that isn't one is
/// `recovery_required`.
#[allow(clippy::result_large_err)] // `ReadError` carries its scope by value.
pub(in super::super) fn lifecycle_parent_of(
    connection: &Connection,
    repository_id: i64,
    child: crate::repository::OperationId,
) -> Result<Option<crate::repository::OperationId>, ReadError> {
    let row: Option<String> = connection
        .query_row(
            &format!(
                "SELECT operation_id FROM document_promotions
                  WHERE repository_id = ?1 AND context_sync_id = ?2
                 UNION ALL
                 SELECT operation_id FROM ticket_closures
                  WHERE repository_id = ?1
                    AND (context_sync_id = ?2 OR (primary_sync_id = ?2 AND {BRANCH_RECORD}))
                 LIMIT 1"
            ),
            params![repository_id, child.to_string()],
            |row| row.get(0),
        )
        .optional()?;
    row.as_deref().map(stored_operation_id).transpose()
}

/// What the remote operation `operation_id` of the registration at
/// `root_path` synchronizes: the target a call that takes it up again
/// is made with. The outer `None` is no row; the inner one a row that
/// is no synchronization's: a poll, a promotion or a closure, which
/// nothing takes up again under its ID.
///
/// As `lookup_operation`, this reads the row's own columns and nothing
/// else. Whether the row can be taken up is the domain's to decide, when
/// it is called with the target: it validates the whole row then.
#[allow(clippy::result_large_err)] // `ReadError` carries its scope by value.
pub(in super::super) fn lookup_synchronization_target(
    connection: &Connection,
    root_path: &str,
    operation_id: crate::repository::OperationId,
) -> Result<Option<Option<SynchronizationTarget>>, ReadError> {
    let row: Option<(String, Option<String>, Option<String>)> = connection
        .query_row(
            "SELECT operation.action, operation.kind, operation.item_id
               FROM remote_operation_records operation
               JOIN repositories repository ON repository.id = operation.repository_id
              WHERE repository.root_path = ?1 AND operation.operation_ulid = ?2",
            params![root_path, operation_id.to_string()],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    let Some((action, kind, item_id)) = row else {
        return Ok(None);
    };
    let unreadable = || ReadError::new(ResultCode::InternalError);
    Ok(Some(match action.as_str() {
        "synchronize_primary" => Some(SynchronizationTarget::Primary),
        "synchronize_context" => {
            let kind = match kind.as_deref() {
                Some("document") => AuthoringKind::Document,
                Some("ticket") => AuthoringKind::Ticket,
                Some(_) | None => return Err(unreadable()),
            };
            let item_id = item_id
                .and_then(|item_id| item_id.parse().ok())
                .ok_or_else(unreadable)?;
            Some(SynchronizationTarget::Context { kind, item_id })
        }
        "poll" | "promote" | "close" => None,
        _ => return Err(unreadable()),
    }))
}

/// The columns `lookup_push` reads: the checkpoint, the commit the push
/// was of, and the kind and the commit of the outcome.
type PushColumns = (
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
);

/// What a synchronization's row holds of its push.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct StoredPush {
    /// The commit the operation set out to push, or published.
    pub(crate) commit: Oid,
    /// Whether the row alone says the remote accepted it.
    pub(crate) accepted: bool,
}

/// What the synchronization `operation_id` of the registration at
/// `root_path` recorded of its push. `None` for no row, and for a row
/// that had not got as far as a push.
///
/// This is the stored checkpoint, which `lookup_operation` does not
/// carry. The row says the remote holds the commit when the transport
/// call that pushed it returned, `push_returned`, when the remote was
/// then asked and advertised it, `push_verified`, or when the operation
/// ended as `published`. It does not say so at `push_prepared`, which
/// is the intent recorded before the call: a call that failed there may
/// or may not have been taken by the remote, and only asking the remote
/// can tell. An operation that ended as already current pushed nothing.
///
/// `push_verified` without an outcome is also what a remote that was
/// already current is recorded as, so there the row says the remote
/// holds the commit and not that this operation put it there. The call
/// that verified it knows which, and is told by
/// `SynchronizationObserver::verified`; a later call that has only the
/// row reads it as the synchronization itself does on a restart, as
/// published, so that a push is never understated.
///
/// The publication attempts a merging synchronization appends are not
/// read: the boundary's synchronizations never merge and have none.
#[allow(clippy::result_large_err)] // `ReadError` carries its scope by value.
pub(in super::super) fn lookup_push(
    connection: &Connection,
    root_path: &str,
    operation_id: crate::repository::OperationId,
) -> Result<Option<StoredPush>, ReadError> {
    let row: Option<PushColumns> = connection
        .query_row(
            "SELECT operation.sync_checkpoint, operation.push_oid,
                    operation.authoritative_kind, operation.authoritative_oid
               FROM remote_operation_records operation
               JOIN repositories repository ON repository.id = operation.repository_id
              WHERE repository.root_path = ?1 AND operation.operation_ulid = ?2",
            params![root_path, operation_id.to_string()],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .optional()?;
    let Some((checkpoint, push, authority, authoritative)) = row else {
        return Ok(None);
    };
    let (commit, accepted) = match authority.as_deref() {
        Some("published") => (authoritative, true),
        Some(_) => (None, false),
        None => (
            push,
            matches!(
                checkpoint.as_deref(),
                Some("push_returned" | "push_verified")
            ),
        ),
    };
    commit
        .map(|oid| {
            Oid::from_str(&oid)
                .map(|commit| StoredPush { commit, accepted })
                .map_err(|_| ReadError::new(ResultCode::InternalError))
        })
        .transpose()
}

/// The remote operations the status reads look at: the one with this ID,
/// or every one that is not known to be finished. Those are the rows in a
/// phase that holds the reservation, the synchronizations that stopped
/// short of an authoritative outcome, and the rows with index or
/// reconciliation work recorded as outstanding; a poll that ended is never
/// among them, so the result does not grow with the number of polls.
///
/// Nothing is written, and a SQLite failure is returned as it is, so that
/// a read can tell a busy or unreadable index from a row that is there and
/// invalid. Each row is checked as `read_operation` checks it.
pub(in super::super) fn select_status_operations(
    connection: &Connection,
    repository_id: i64,
    operation_id: Option<&str>,
) -> rusqlite::Result<Vec<Result<StoredRemoteOperation, RepositoryError>>> {
    // This read never migrates. A registry last written before publication
    // attempts existed has none, so its rows decode exactly as they did then.
    let journal: bool = connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='remote_publication_attempts')",
        [],
        |row| row.get(0),
    )?;
    let select = if journal {
        operation_select!()
    } else {
        "SELECT *,0 AS publication_count,NULL AS published_oid FROM remote_operation_records"
    };
    let mut statement = connection.prepare(&format!(
        "{select}
          WHERE repository_id=?1
            AND (operation_ulid=?2
                 OR (?2 IS NULL
                     AND (phase NOT IN ('completed','interrupted','cancelled','failed')
                          OR (action IN ('synchronize_context','synchronize_primary')
                              AND phase IN ('interrupted','failed'))
                          OR index_pending=1
                          OR reconciliation_required=1)))
          ORDER BY id"
    ))?;
    statement
        .query_map(params![repository_id, operation_id], |row| {
            Ok(operation_from_row(row))
        })?
        .collect()
}

/// The stored polling policy and the outcome of the latest attempt, for
/// the status read: `None` when the registration has no policy row.
///
/// Only these columns are read and checked. A SQLite failure is returned
/// as it is; the inner error is a value that is there and invalid.
#[allow(clippy::type_complexity)]
pub(in super::super) fn select_polling_status(
    connection: &Connection,
    repository_id: i64,
) -> rusqlite::Result<
    Option<
        Result<
            (
                RemotePollingConfiguration,
                Option<RemoteOutcomeCategory>,
                Option<OffsetDateTime>,
            ),
            RepositoryError,
        >,
    >,
> {
    let values = connection
        .query_row(
            "SELECT enabled,paused,interval_seconds,automatic_backoff_seconds,
                    recovery_suspended,latest_outcome,next_eligible_at
               FROM remote_polling_state WHERE repository_id=?1",
            [repository_id],
            |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, Option<i64>>(3)?,
                    row.get::<_, i64>(4)?,
                    row.get::<_, Option<String>>(5)?,
                    row.get::<_, Option<i64>>(6)?,
                ))
            },
        )
        .optional()?;
    Ok(values.map(
        |(enabled, paused, interval, backoff, suspended, latest, next)| {
            let seconds = |value: i64| u64::try_from(value).map_err(|_| recovery_required());
            Ok((
                RemotePollingConfiguration::new(
                    flag(enabled)?,
                    flag(paused)?,
                    PollingInterval::from_seconds(seconds(interval)?)
                        .map_err(|_| recovery_required())?,
                    backoff
                        .map(|backoff| {
                            AutomaticBackoff::from_seconds(seconds(backoff)?)
                                .map_err(|_| recovery_required())
                        })
                        .transpose()?,
                    flag(suspended)?,
                ),
                latest.as_deref().map(outcome).transpose()?,
                poll_time(next)?,
            ))
        },
    ))
}

pub(in super::super) fn generation(
    connection: &Connection,
    repository_id: i64,
) -> Result<i64, RepositoryError> {
    Ok(read_policy(connection, repository_id)?.generation)
}

fn stage_name(stage: IntegrationStage) -> &'static str {
    match stage {
        IntegrationStage::Context => "context",
        IntegrationStage::Primary => "primary",
    }
}

fn digest(value: Option<Vec<u8>>) -> Result<Option<[u8; 32]>, RepositoryError> {
    value
        .map(|value| value.try_into().map_err(|_| recovery_required()))
        .transpose()
}

fn synchronization_record(record: &StoredRemoteOperation) -> Result<(), RepositoryError> {
    if !matches!(
        record.target.action(),
        RemoteOperationAction::SynchronizePrimary | RemoteOperationAction::SynchronizeContext
    ) {
        return Err(recovery_required());
    }
    Ok(())
}

pub(super) fn integration_window(
    connection: &Connection,
    record: &StoredRemoteOperation,
    number: u32,
) -> Result<Option<IntegrationWindowEvidence>, RepositoryError> {
    let row = connection.query_row(
        "SELECT configuration_generation,owner_epoch,kind,observation_batch_id,local_oid,primary_oid,context_oid FROM remote_integration_windows WHERE operation_record_id=?1 AND number=?2",
        params![record.id, i64::from(number)],
        |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?, row.get::<_, String>(2)?, row.get::<_, Option<i64>>(3)?, row.get::<_, Option<String>>(4)?, row.get::<_, Option<String>>(5)?, row.get::<_, Option<String>>(6)?)),
    ).optional().map_err(|_| recovery_required())?;
    let Some((generation, epoch, kind, batch, local, primary, context)) = row else {
        return Ok(None);
    };
    synchronization_record(record)?;
    if generation != record.generation || epoch < 0 || epoch > record.owner_epoch {
        return Err(recovery_required());
    }
    let intent = match (
        number,
        kind.as_str(),
        batch,
        oid(local)?,
        oid(primary)?,
        oid(context)?,
    ) {
        (0, "legacy", None, None, None, None) => None,
        (
            1..,
            "pinned",
            Some(observation_batch_id),
            Some(local_oid),
            Some(primary_oid),
            context_oid,
        ) => {
            let intent = IntegrationWindowIntent {
                observation_batch_id,
                local_oid,
                primary_oid,
                context_oid,
            };
            validate_window_observation(connection, record, &intent, false)?;
            Some(intent)
        }
        _ => return Err(recovery_required()),
    };
    Ok(Some(IntegrationWindowEvidence { number, intent }))
}

/// The primary side the integration validators check a ticket's closure
/// against (R-12): the fetched primary a ticket context's pinned window
/// froze. In its Context stage that is the window's `primary_oid`, and in its
/// Primary stage the step's incoming commit, which is the same commit. A
/// primary-target synchronization and window zero (the legacy envelope, which
/// has no `primary_oid`) have none, and so keep the strict rule.
pub(super) fn window_primary_side(
    connection: &Connection,
    record: &StoredRemoteOperation,
    window_number: u32,
) -> Result<Option<Oid>, RepositoryError> {
    if !record
        .target
        .item()
        .is_some_and(|(kind, _)| kind == AuthoringKind::Ticket)
    {
        return Ok(None);
    }
    Ok(integration_window(connection, record, window_number)?
        .and_then(|window| window.intent)
        .map(|intent| intent.primary_oid))
}

/// Active orchestration reads only the newest pass and its two fixed slots.
/// Historical compatibility lookups remain explicitly bound to window zero.
pub(super) fn latest_integration_window(
    connection: &Connection,
    record: &StoredRemoteOperation,
) -> Result<IntegrationWindowEvidence, RepositoryError> {
    let number: i64 = connection
        .query_row(
            "SELECT max(number) FROM remote_integration_windows WHERE operation_record_id=?1",
            [record.id],
            |row| row.get(0),
        )
        .map_err(|_| recovery_required())?;
    integration_window(
        connection,
        record,
        number.try_into().map_err(|_| recovery_required())?,
    )?
    .ok_or_else(recovery_required)
}

pub(super) fn integration_resolution_released(
    connection: &Connection,
    record: &StoredRemoteOperation,
    step: &IntegrationStepEvidence,
) -> Result<bool, RepositoryError> {
    connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM remote_resolution_attempts attempt JOIN remote_resolution_index_artifacts artifact ON artifact.attempt_id=attempt.id JOIN remote_integration_steps step ON step.id=attempt.integration_step_id WHERE attempt.operation_record_id=?1 AND step.window_number=?2 AND step.ordinal=?3 AND attempt.phase='applied' AND artifact.phase='released' AND artifact.ref_phase='observed' AND attempt.candidate_oid=step.result_oid)",
        params![record.id, i64::from(step.window_number), step.intent.ordinal],
        |row| row.get(0),
    ).map_err(|_| recovery_required())
}

pub(super) fn integration_has_resolution_attempt(
    connection: &Connection,
    record: &StoredRemoteOperation,
    step: &IntegrationStepEvidence,
) -> Result<bool, RepositoryError> {
    connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM remote_resolution_attempts attempt JOIN remote_integration_steps step ON step.id=attempt.integration_step_id WHERE attempt.operation_record_id=?1 AND step.window_number=?2 AND step.ordinal=?3)",
        params![record.id, i64::from(step.window_number), step.intent.ordinal],
        |row| row.get(0),
    ).map_err(|_| recovery_required())
}

/// The caller has proved a clean external merge with the exact ordered parents.
/// An owned resolution attempt has its own protocol and must never be adopted
/// by this observation-only route, including an unfinished native ref effect.
pub(super) fn observe_external_integration(
    tx: &Transaction<'_>,
    record: &StoredRemoteOperation,
    window_number: u32,
    ordinal: u8,
    candidate: Oid,
    tree: Oid,
) -> Result<(), RepositoryError> {
    let step = integration_step_in_window(tx, record.id, window_number, ordinal)?
        .ok_or_else(recovery_required)?;
    let attempted = integration_has_resolution_attempt(tx, record, &step)?;
    if step.phase != IntegrationStepPhase::ConflictPending
        || step.candidate_oid.is_some()
        || attempted
        || latest_integration_window(tx, record)?.number != window_number
    {
        return Err(recovery_required());
    }
    tx.execute(
        "UPDATE remote_integration_steps SET phase='applied',candidate_oid=?2,result_oid=?2,observed_tree_oid=?3 WHERE operation_record_id=?1 AND window_number=?4 AND ordinal=?5",
        params![record.id, candidate.to_string(), tree.to_string(), i64::from(window_number), ordinal],
    ).map_err(|_| recovery_required())?;
    Ok(())
}

fn validate_window_observation(
    connection: &Connection,
    record: &StoredRemoteOperation,
    intent: &IntegrationWindowIntent,
    require_current: bool,
) -> Result<(), RepositoryError> {
    let valid_batch: bool = connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM remote_observation_batches batch JOIN remote_operation_records operation ON operation.repository_id=batch.repository_id WHERE batch.id=?1 AND operation.id=?2 AND batch.configuration_generation=?3 AND batch.remote_name=?4 AND batch.primary_branch=?5 AND (?6=0 OR batch.is_current=1))",
        params![intent.observation_batch_id, record.id, record.generation, record.target.remote_name(), record.target.primary_ref().remote_ref().strip_prefix("refs/heads/").ok_or_else(recovery_required)?, require_current],
        |row| row.get(0),
    ).map_err(|_| recovery_required())?;
    if !valid_batch {
        return Err(recovery_required());
    }
    let observed = |target: &RemoteRefTarget| -> Result<Option<Oid>, RepositoryError> {
        let values = connection.query_row(
            "SELECT advertised_oid,tracking_oid,tracking_ref,classification FROM remote_ref_observations WHERE batch_id=?1 AND remote_ref=?2",
            params![intent.observation_batch_id, target.remote_ref()],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?, row.get::<_, Option<String>>(2)?, row.get::<_, String>(3)?)),
        ).optional().map_err(|_| recovery_required())?;
        let Some((advertised, tracking, tracking_ref, classification)) = values else {
            return Ok(None);
        };
        if tracking.as_deref() != Some(advertised.as_str())
            || tracking_ref.as_deref() != Some(target.tracking_ref())
            || classification
                != if target == record.target.primary_ref() {
                    "primary"
                } else {
                    "context"
                }
        {
            return Err(recovery_required());
        }
        oid(Some(advertised))
    };
    let context = record
        .target
        .context_ref()
        .map(observed)
        .transpose()?
        .flatten();
    if observed(record.target.primary_ref())? != Some(intent.primary_oid)
        || context != intent.context_oid
    {
        return Err(recovery_required());
    }
    Ok(())
}

/// Append a frozen pass only after all earlier local stages are durable. This
/// journal API does not prove Git effects: the controller supplies freshly
/// observed head/refs outside its lease. An unresolved legacy push is deliberately
/// blocked until publication composition supplies its separate window binding.
pub(super) fn prepare_integration_window(
    tx: &Transaction<'_>,
    record: &StoredRemoteOperation,
    number: u32,
    intent: &IntegrationWindowIntent,
) -> Result<IntegrationWindowEvidence, RepositoryError> {
    synchronization_record(record)?;
    if let Some(existing) = integration_window(tx, record, number)? {
        return if existing.intent.as_ref() == Some(intent) {
            Ok(existing)
        } else {
            Err(recovery_required())
        };
    }
    // An old Push intent blocks a new pass until fresh Push-direction evidence
    // reconciled it into an open append-only publication attempt.
    let publication_open = latest_publication_attempt(tx, record)?
        .is_some_and(|attempt| attempt.phase == PublicationPhase::Open);
    if number == 0
        || record.authority.is_some()
        || (record.sync_evidence.push_oid.is_some() && !publication_open)
    {
        return Err(recovery_required());
    }
    let previous = number.checked_sub(1).ok_or_else(recovery_required)?;
    let window = integration_window(tx, record, previous)?.ok_or_else(recovery_required)?;
    let latest: i64 = tx
        .query_row(
            "SELECT max(number) FROM remote_integration_windows WHERE operation_record_id=?1",
            [record.id],
            |row| row.get(0),
        )
        .map_err(|_| recovery_required())?;
    let unfinished: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM remote_integration_steps WHERE operation_record_id=?1 AND phase!='applied')", [record.id], |row| row.get(0)).map_err(|_| recovery_required())?;
    let unfinished_resolution: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM remote_resolution_attempts attempt LEFT JOIN remote_resolution_index_artifacts artifact ON artifact.attempt_id=attempt.id WHERE attempt.operation_record_id=?1 AND (attempt.phase!='applied' OR artifact.phase IS NULL OR artifact.phase!='released' OR artifact.ref_phase!='observed'))", [record.id], |row| row.get(0)).map_err(|_| recovery_required())?;
    if latest != i64::from(window.number)
        || unfinished
        || unfinished_resolution
        || window.intent.as_ref().is_some_and(|old| {
            old.local_oid == intent.local_oid
                && old.primary_oid == intent.primary_oid
                && old.context_oid == intent.context_oid
        })
    {
        return Err(recovery_required());
    }
    let has_steps: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM remote_integration_steps WHERE operation_record_id=?1 AND window_number=?2)", params![record.id, i64::from(previous)], |row| row.get(0)).map_err(|_| recovery_required())?;
    if window.intent.is_some() || has_steps {
        // An empty or context-only previous pass is unfinished, even though it
        // has no unapplied row. Absent context is represented by its window.
        let primary_ordinal = if record.target.context_ref().is_some() {
            1
        } else {
            0
        };
        if integration_step_in_window(tx, record.id, previous, primary_ordinal)?.is_none() {
            return Err(recovery_required());
        }
    }
    validate_window_observation(tx, record, intent, true)?;
    tx.execute("INSERT INTO remote_integration_windows(operation_record_id,number,configuration_generation,owner_epoch,kind,observation_batch_id,local_oid,primary_oid,context_oid) VALUES(?1,?2,?3,?4,'pinned',?5,?6,?7,?8)", params![record.id, i64::from(number), record.generation, record.owner_epoch, intent.observation_batch_id, intent.local_oid.to_string(), intent.primary_oid.to_string(), intent.context_oid.map(|oid| oid.to_string())]).map_err(|_| recovery_required())?;
    integration_window(tx, record, number)?.ok_or_else(recovery_required)
}

pub(super) fn prepare_integration_step(
    tx: &Transaction<'_>,
    record: &StoredRemoteOperation,
    intent: &IntegrationStepIntent,
) -> Result<IntegrationStepEvidence, RepositoryError> {
    prepare_integration_step_in_window(tx, record, 0, intent)
}

pub(super) fn prepare_integration_step_in_window(
    tx: &Transaction<'_>,
    record: &StoredRemoteOperation,
    window_number: u32,
    intent: &IntegrationStepIntent,
) -> Result<IntegrationStepEvidence, RepositoryError> {
    synchronization_record(record)?;
    let window = integration_window(tx, record, window_number)?.ok_or_else(recovery_required)?;
    if intent.ordinal > 1
        || (record.target.action() == RemoteOperationAction::SynchronizePrimary
            && (intent.ordinal != 0 || intent.stage != IntegrationStage::Primary))
        || (record.target.action() == RemoteOperationAction::SynchronizeContext
            && ((intent.ordinal == 0 && intent.stage != IntegrationStage::Context)
                || (intent.ordinal == 1 && intent.stage != IntegrationStage::Primary)))
    {
        return Err(recovery_required());
    }
    if let Some(existing) =
        integration_step_in_window(tx, record.id, window_number, intent.ordinal)?
    {
        if existing.intent != *intent || existing.phase != IntegrationStepPhase::Prepared {
            return Err(recovery_required());
        }
        return Ok(existing);
    }
    let latest: i64 = tx
        .query_row(
            "SELECT max(number) FROM remote_integration_windows WHERE operation_record_id=?1",
            [record.id],
            |row| row.get(0),
        )
        .map_err(|_| recovery_required())?;
    if latest != i64::from(window_number) {
        return Err(recovery_required());
    }
    let expected_ordinal: i64 = tx
        .query_row(
            "SELECT count(*) FROM remote_integration_steps WHERE operation_record_id=?1 AND window_number=?2",
            params![record.id, i64::from(window_number)],
            |row| row.get(0),
        )
        .map_err(|_| recovery_required())?;
    let absent_context = record.target.context_ref().is_some()
        && window
            .intent
            .as_ref()
            .is_some_and(|pass| pass.context_oid.is_none());
    let first_ordinal = i64::from(absent_context);
    if expected_ordinal + first_ordinal != i64::from(intent.ordinal) {
        return Err(recovery_required());
    }
    if let Some(pass) = &window.intent {
        let incoming = match intent.stage {
            IntegrationStage::Context => pass.context_oid,
            IntegrationStage::Primary => Some(pass.primary_oid),
        };
        let expected_local = if expected_ordinal == 0 {
            pass.local_oid
        } else {
            integration_step_in_window(tx, record.id, window_number, 0)?
                .filter(|step| step.phase == IntegrationStepPhase::Applied)
                .and_then(|step| step.result_oid)
                .ok_or_else(recovery_required)?
        };
        if incoming != Some(intent.incoming_oid) || expected_local != intent.local_oid {
            return Err(recovery_required());
        }
    }
    tx.execute(
        "INSERT INTO remote_integration_steps(operation_record_id,configuration_generation,owner_epoch,ordinal,stage,local_oid,incoming_oid,baseline_tree_oid,baseline_index_digest,phase,window_number) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,'prepared',?10)",
        params![record.id,record.generation,record.owner_epoch,i64::from(intent.ordinal),stage_name(intent.stage),intent.local_oid.to_string(),intent.incoming_oid.to_string(),intent.baseline_tree_oid.to_string(),intent.baseline_index_digest.as_slice(),i64::from(window_number)],
    ).map_err(|_| recovery_required())?;
    integration_step_in_window(tx, record.id, window_number, intent.ordinal)?
        .ok_or_else(recovery_required)
}

/// The state a child that stopped mid-integration leaves, as its own
/// reservation layer writes it: the first integration step of the child
/// `operation` prepared and not applied, which the parent's child state reads
/// as retained. For the parents' record tests.
#[cfg(test)]
pub(in super::super) fn prepare_step_for_test(
    tx: &Transaction<'_>,
    id: i64,
    operation: crate::repository::OperationId,
    oid: Oid,
) -> Result<(), RepositoryError> {
    let record = read_operation(tx, id, operation)?.ok_or_else(recovery_required)?;
    prepare_integration_step(
        tx,
        &record,
        &IntegrationStepIntent {
            ordinal: 0,
            stage: IntegrationStage::Context,
            local_oid: oid,
            incoming_oid: oid,
            baseline_tree_oid: oid,
            baseline_index_digest: [4; 32],
        },
    )?;
    Ok(())
}

/// An integration step of the synchronization `operation`, applied: from the
/// head `from` it began at to the head `to` it left, as the layer's own
/// functions record it (the step is prepared, begun and observed). Ordinal 0 is
/// the context stage, ordinal 1 the primary stage. For the parents' tests.
#[cfg(test)]
pub(in super::super) fn applied_step_for_test(
    tx: &Transaction<'_>,
    id: i64,
    operation: crate::repository::OperationId,
    ordinal: u8,
    from: Oid,
    to: Oid,
) -> Result<(), RepositoryError> {
    let record = read_operation(tx, id, operation)?.ok_or_else(recovery_required)?;
    prepare_integration_step(
        tx,
        &record,
        &IntegrationStepIntent {
            ordinal,
            stage: if ordinal == 0 {
                IntegrationStage::Context
            } else {
                IntegrationStage::Primary
            },
            local_oid: from,
            incoming_oid: to,
            baseline_tree_oid: from,
            baseline_index_digest: [4; 32],
        },
    )?;
    begin_integration_effect(tx, &record, ordinal, Some(to))?;
    observe_integration_effect(tx, &record, ordinal, to, to)
}

pub(super) fn begin_integration_effect(
    tx: &Transaction<'_>,
    record: &StoredRemoteOperation,
    ordinal: u8,
    candidate_oid: Option<Oid>,
) -> Result<(), RepositoryError> {
    begin_integration_effect_in_window(tx, record, 0, ordinal, candidate_oid)
}

pub(super) fn begin_integration_effect_in_window(
    tx: &Transaction<'_>,
    record: &StoredRemoteOperation,
    window_number: u32,
    ordinal: u8,
    candidate_oid: Option<Oid>,
) -> Result<(), RepositoryError> {
    let step = integration_step_in_window(tx, record.id, window_number, ordinal)?
        .ok_or_else(recovery_required)?;
    if step.phase != IntegrationStepPhase::Prepared {
        return Err(recovery_required());
    }
    tx.execute(
        "UPDATE remote_integration_steps SET phase='applying',candidate_oid=?2 WHERE operation_record_id=?1 AND ordinal=?3 AND window_number=?4",
        params![record.id,candidate_oid.map(|oid| oid.to_string()),i64::from(ordinal),i64::from(window_number)],
    ).map_err(|_| recovery_required())?;
    Ok(())
}

pub(super) fn observe_integration_effect(
    tx: &Transaction<'_>,
    record: &StoredRemoteOperation,
    ordinal: u8,
    result_oid: Oid,
    observed_tree_oid: Oid,
) -> Result<(), RepositoryError> {
    observe_integration_effect_in_window(tx, record, 0, ordinal, result_oid, observed_tree_oid)
}

pub(super) fn observe_integration_effect_in_window(
    tx: &Transaction<'_>,
    record: &StoredRemoteOperation,
    window_number: u32,
    ordinal: u8,
    result_oid: Oid,
    observed_tree_oid: Oid,
) -> Result<(), RepositoryError> {
    let step = integration_step_in_window(tx, record.id, window_number, ordinal)?
        .ok_or_else(recovery_required)?;
    if step.phase != IntegrationStepPhase::Applying {
        return Err(recovery_required());
    }
    tx.execute(
        "UPDATE remote_integration_steps SET phase='applied',result_oid=?2,observed_tree_oid=?3 WHERE operation_record_id=?1 AND ordinal=?4 AND window_number=?5",
        params![record.id,result_oid.to_string(),observed_tree_oid.to_string(),i64::from(ordinal),i64::from(window_number)],
    ).map_err(|_| recovery_required())?;
    Ok(())
}

pub(super) fn record_integration_conflict(
    tx: &Transaction<'_>,
    record: &StoredRemoteOperation,
    ordinal: u8,
    conflict_digest: [u8; 32],
) -> Result<(), RepositoryError> {
    record_integration_conflict_in_window(tx, record, 0, ordinal, conflict_digest)
}

pub(super) fn record_integration_conflict_in_window(
    tx: &Transaction<'_>,
    record: &StoredRemoteOperation,
    window_number: u32,
    ordinal: u8,
    conflict_digest: [u8; 32],
) -> Result<(), RepositoryError> {
    let step = integration_step_in_window(tx, record.id, window_number, ordinal)?
        .ok_or_else(recovery_required)?;
    if step.phase != IntegrationStepPhase::Applying {
        return Err(recovery_required());
    }
    tx.execute(
        "UPDATE remote_integration_steps SET phase='conflict_pending',conflict_digest=?2 WHERE operation_record_id=?1 AND ordinal=?3 AND window_number=?4",
        params![record.id,conflict_digest.as_slice(),i64::from(ordinal),i64::from(window_number)],
    ).map_err(|_| recovery_required())?;
    Ok(())
}

/// What fresh, independent Push-direction evidence proved about the immutable
/// intent that a later publication attempt follows. Fixed categories only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PublicationDisposition {
    /// The Push endpoint advertised exactly the earlier intent.
    Accepted,
    /// The endpoint is still strictly behind the earlier intent, or absent
    /// with no advertisement ever recorded for this operation.
    NotAccepted,
    /// The endpoint advertises a strict descendant of the earlier intent.
    Contained,
    /// The endpoint advertises history that does not contain the intent.
    Displaced,
}

impl PublicationDisposition {
    fn name(self) -> &'static str {
        match self {
            Self::Accepted => "accepted",
            Self::NotAccepted => "not_accepted",
            Self::Contained => "contained",
            Self::Displaced => "displaced",
        }
    }
    fn parse(value: &str) -> Result<Self, RepositoryError> {
        Ok(match value {
            "accepted" => Self::Accepted,
            "not_accepted" => Self::NotAccepted,
            "contained" => Self::Contained,
            "displaced" => Self::Displaced,
            _ => return Err(recovery_required()),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PublicationPhase {
    /// The earlier intent is reconciled; no new push intent exists yet.
    Open,
    Prepared,
    Returned,
    Verified,
}

impl PublicationPhase {
    fn name(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Prepared => "prepared",
            Self::Returned => "returned",
            Self::Verified => "verified",
        }
    }
    fn parse(value: &str) -> Result<Self, RepositoryError> {
        Ok(match value {
            "open" => Self::Open,
            "prepared" => Self::Prepared,
            "returned" => Self::Returned,
            "verified" => Self::Verified,
            _ => return Err(recovery_required()),
        })
    }
}

/// One append-only publication attempt. Rows after the legacy Push intent are
/// never renumbered, deleted or rebound; only `phase` moves forward and the
/// candidate/advertisement are filled exactly once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PublicationAttemptEvidence {
    pub number: u32,
    pub previous_oid: Oid,
    pub previous_advertised_oid: Option<Oid>,
    pub previous_disposition: PublicationDisposition,
    pub local_oid: Oid,
    pub window_number: Option<u32>,
    pub candidate_oid: Option<Oid>,
    pub advertised_oid: Option<Oid>,
    pub phase: PublicationPhase,
    /// A durable push intent for this candidate was written before any push.
    /// False for an attempt whose candidate the endpoint already advertised.
    pub intent_recorded: bool,
}

pub(super) fn publication_attempt(
    connection: &Connection,
    record: &StoredRemoteOperation,
    number: u32,
) -> Result<Option<PublicationAttemptEvidence>, RepositoryError> {
    type Row = (
        i64,
        i64,
        String,
        Option<String>,
        String,
        String,
        Option<i64>,
        Option<String>,
        Option<String>,
        String,
        i64,
    );
    let row: Option<Row> = connection
        .query_row(
            "SELECT configuration_generation,owner_epoch,previous_oid,previous_advertised_oid,previous_disposition,local_oid,window_number,candidate_oid,advertised_oid,phase,intent_recorded FROM remote_publication_attempts WHERE operation_record_id=?1 AND number=?2",
            params![record.id, i64::from(number)],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                    row.get(6)?,
                    row.get(7)?,
                    row.get(8)?,
                    row.get(9)?,
                    row.get(10)?,
                ))
            },
        )
        .optional()
        .map_err(|_| recovery_required())?;
    let Some((
        generation,
        epoch,
        previous,
        previous_advertised,
        disposition,
        local,
        window,
        candidate,
        advertised,
        phase,
        intent_recorded,
    )) = row
    else {
        return Ok(None);
    };
    synchronization_record(record)?;
    let phase = PublicationPhase::parse(&phase)?;
    let candidate_oid = oid(candidate)?;
    let advertised_oid = oid(advertised)?;
    let window_number = window
        .map(u32::try_from)
        .transpose()
        .map_err(|_| recovery_required())?;
    if generation != record.generation
        || epoch < 0
        || epoch > record.owner_epoch
        || number == 0
        || (phase == PublicationPhase::Open) != candidate_oid.is_none()
        || candidate_oid.is_none() != window_number.is_none()
        || (phase == PublicationPhase::Open && advertised_oid.is_some())
        || (phase == PublicationPhase::Verified
            && (advertised_oid.is_none() || advertised_oid != candidate_oid))
        || (matches!(
            phase,
            PublicationPhase::Prepared | PublicationPhase::Returned
        ) && advertised_oid.is_some()
            && advertised_oid == candidate_oid)
        || (phase == PublicationPhase::Open && intent_recorded != 0)
        || (matches!(
            phase,
            PublicationPhase::Prepared | PublicationPhase::Returned
        ) && intent_recorded != 1)
    {
        return Err(recovery_required());
    }
    Ok(Some(PublicationAttemptEvidence {
        number,
        previous_oid: oid(Some(previous))?.ok_or_else(recovery_required)?,
        previous_advertised_oid: oid(previous_advertised)?,
        previous_disposition: PublicationDisposition::parse(&disposition)?,
        local_oid: oid(Some(local))?.ok_or_else(recovery_required)?,
        window_number,
        candidate_oid,
        advertised_oid,
        phase,
        intent_recorded: flag(intent_recorded)?,
    }))
}

pub(super) fn latest_publication_attempt(
    connection: &Connection,
    record: &StoredRemoteOperation,
) -> Result<Option<PublicationAttemptEvidence>, RepositoryError> {
    let number: Option<i64> = connection
        .query_row(
            "SELECT max(number) FROM remote_publication_attempts WHERE operation_record_id=?1",
            [record.id],
            |row| row.get(0),
        )
        .map_err(|_| recovery_required())?;
    let Some(number) = number else {
        return Ok(None);
    };
    publication_attempt(
        connection,
        record,
        number.try_into().map_err(|_| recovery_required())?,
    )?
    .ok_or_else(recovery_required)
    .map(Some)
}

/// True once any Push-direction advertisement was durably recorded for this
/// operation. Absence after that is remote deletion, never "not yet created".
pub(super) fn publication_advertisement_recorded(
    connection: &Connection,
    record: &StoredRemoteOperation,
) -> Result<bool, RepositoryError> {
    if record.sync_evidence.push_advertised_oid.is_some() {
        return Ok(true);
    }
    connection
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM remote_publication_attempts WHERE operation_record_id=?1 AND (previous_advertised_oid IS NOT NULL OR advertised_oid IS NOT NULL))",
            [record.id],
            |row| row.get(0),
        )
        .map_err(|_| recovery_required())
}

/// Whether this operation itself already recorded a push intent for `candidate`.
pub(super) fn publication_previously_intended(
    connection: &Connection,
    record: &StoredRemoteOperation,
    candidate: Oid,
) -> Result<bool, RepositoryError> {
    if record.sync_evidence.push_oid == Some(candidate) {
        return Ok(true);
    }
    connection
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM remote_publication_attempts WHERE operation_record_id=?1 AND previous_oid=?2)",
            params![record.id, candidate.to_string()],
            |row| row.get(0),
        )
        .map_err(|_| recovery_required())
}

/// The authority a verified newest attempt proves. It is `Published` only when
/// this operation durably recorded a push intent for that exact OID — in this
/// attempt, an earlier one or the legacy envelope — and `AlreadyCurrent`
/// otherwise. Derived from stored evidence alone, so an interruption between
/// verification and classification cannot change the reported outcome.
pub(super) fn publication_authority(
    connection: &Connection,
    record: &StoredRemoteOperation,
) -> Result<SynchronizationAuthority, RepositoryError> {
    let attempt = latest_publication_attempt(connection, record)?.ok_or_else(recovery_required)?;
    let (PublicationPhase::Verified, Some(candidate)) = (attempt.phase, attempt.candidate_oid)
    else {
        return Err(recovery_required());
    };
    Ok(
        if attempt.intent_recorded
            || publication_previously_intended(connection, record, candidate)?
        {
            SynchronizationAuthority::Published(candidate)
        } else {
            SynchronizationAuthority::AlreadyCurrent(candidate)
        },
    )
}

/// Append the reconciliation of the newest immutable push intent. The caller
/// proved `previous_advertised_oid`/`disposition` from a fresh receive-pack
/// advertisement and actual ancestry; this only fences and persists it. The
/// legacy envelope's push columns and every earlier attempt stay untouched.
pub(super) fn open_publication_attempt(
    tx: &Transaction<'_>,
    record: &StoredRemoteOperation,
    previous_oid: Oid,
    previous_advertised_oid: Option<Oid>,
    disposition: PublicationDisposition,
    local_oid: Oid,
) -> Result<PublicationAttemptEvidence, RepositoryError> {
    synchronization_record(record)?;
    let latest = latest_publication_attempt(tx, record)?;
    let expected = match &latest {
        Some(attempt)
            if matches!(
                attempt.phase,
                PublicationPhase::Prepared | PublicationPhase::Returned
            ) =>
        {
            attempt.candidate_oid
        }
        Some(_) => None,
        None if matches!(
            record.sync_checkpoint,
            Some(SynchronizationCheckpoint::PushPrepared | SynchronizationCheckpoint::PushReturned)
        ) =>
        {
            record.sync_evidence.push_oid
        }
        None => None,
    };
    if record.authority.is_some()
        || expected != Some(previous_oid)
        || (disposition == PublicationDisposition::Accepted
            && previous_advertised_oid != Some(previous_oid))
        || (disposition != PublicationDisposition::Accepted
            && previous_advertised_oid == Some(previous_oid))
        || (matches!(
            disposition,
            PublicationDisposition::Contained | PublicationDisposition::Displaced
        ) && previous_advertised_oid.is_none())
    {
        return Err(recovery_required());
    }
    let number = latest
        .map_or(Some(1), |attempt| attempt.number.checked_add(1))
        .ok_or_else(recovery_required)?;
    tx.execute(
        "INSERT INTO remote_publication_attempts(operation_record_id,number,configuration_generation,owner_epoch,previous_oid,previous_advertised_oid,previous_disposition,local_oid,phase) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,'open')",
        params![record.id, i64::from(number), record.generation, record.owner_epoch, previous_oid.to_string(), previous_advertised_oid.map(|oid| oid.to_string()), disposition.name(), local_oid.to_string()],
    ).map_err(|_| recovery_required())?;
    publication_attempt(tx, record, number)?.ok_or_else(recovery_required)
}

/// Bind the one new push intent of an open attempt to the newest completed
/// integration window. `verified` records that the fresh Push advertisement
/// already equals the candidate, so no push effect is needed.
pub(super) fn bind_publication_candidate(
    tx: &Transaction<'_>,
    record: &StoredRemoteOperation,
    candidate: Oid,
    advertised_oid: Option<Oid>,
    verified: bool,
) -> Result<PublicationAttemptEvidence, RepositoryError> {
    let attempt = latest_publication_attempt(tx, record)?.ok_or_else(recovery_required)?;
    let window = latest_integration_window(tx, record)?;
    let ordinal = u8::from(record.target.context_ref().is_some());
    let completed =
        integration_step_in_window(tx, record.id, window.number, ordinal)?.is_some_and(|step| {
            step.phase == IntegrationStepPhase::Applied && step.result_oid == Some(candidate)
        });
    if attempt.phase != PublicationPhase::Open
        || record.authority.is_some()
        || window.number == 0
        || !completed
        || verified != (advertised_oid == Some(candidate))
    {
        return Err(recovery_required());
    }
    tx.execute(
        "UPDATE remote_publication_attempts SET window_number=?3,candidate_oid=?4,advertised_oid=?5,phase=?6,intent_recorded=?7 WHERE operation_record_id=?1 AND number=?2",
        params![record.id, i64::from(attempt.number), i64::from(window.number), candidate.to_string(), advertised_oid.map(|oid| oid.to_string()), if verified { PublicationPhase::Verified } else { PublicationPhase::Prepared }.name(), i64::from(!verified)],
    ).map_err(|_| recovery_required())?;
    if verified {
        consume_retirement_on_publication(tx, record)?;
    }
    publication_attempt(tx, record, attempt.number)?.ok_or_else(recovery_required)
}

pub(super) fn advance_publication_attempt(
    tx: &Transaction<'_>,
    record: &StoredRemoteOperation,
    phase: PublicationPhase,
    advertised_oid: Option<Oid>,
) -> Result<PublicationAttemptEvidence, RepositoryError> {
    let attempt = latest_publication_attempt(tx, record)?.ok_or_else(recovery_required)?;
    let valid = match phase {
        PublicationPhase::Returned => attempt.phase == PublicationPhase::Prepared,
        PublicationPhase::Verified => {
            matches!(
                attempt.phase,
                PublicationPhase::Prepared | PublicationPhase::Returned
            ) && advertised_oid.is_some()
                && advertised_oid == attempt.candidate_oid
        }
        PublicationPhase::Open | PublicationPhase::Prepared => false,
    };
    if !valid || record.authority.is_some() {
        return Err(recovery_required());
    }
    if phase == PublicationPhase::Verified {
        tx.execute(
            "UPDATE remote_publication_attempts SET phase='verified',advertised_oid=?3 WHERE operation_record_id=?1 AND number=?2",
            params![record.id, i64::from(attempt.number), advertised_oid.map(|oid| oid.to_string())],
        )
    } else {
        tx.execute(
            "UPDATE remote_publication_attempts SET phase='returned' WHERE operation_record_id=?1 AND number=?2",
            params![record.id, i64::from(attempt.number)],
        )
    }
    .map_err(|_| recovery_required())?;
    if phase == PublicationPhase::Verified {
        consume_retirement_on_publication(tx, record)?;
    }
    publication_attempt(tx, record, attempt.number)?.ok_or_else(recovery_required)
}

/// Consume R1 in the exact transaction recording a verified context publication.
/// Binding to the envelope ID derives repository/kind/item from immutable journal
/// identity, never from an independently supplied caller scope.
pub(super) fn consume_retirement_on_publication(
    tx: &Transaction<'_>,
    record: &StoredRemoteOperation,
) -> Result<(), RepositoryError> {
    if record.target.action() == RemoteOperationAction::SynchronizeContext {
        tx.execute("DELETE FROM retired_contexts WHERE EXISTS(SELECT 1 FROM remote_operation_records operation WHERE operation.id=?1 AND operation.repository_id=retired_contexts.repository_id AND operation.kind=retired_contexts.kind AND operation.item_id=retired_contexts.item_id AND operation.action='synchronize_context')",[record.id])
            .map_err(|_|recovery_required())?;
    }
    Ok(())
}

/// Fixed member order: MERGE_HEAD, MERGE_MSG, MERGE_MODE.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct MergeMetadataEvidence {
    pub digests: [Option<[u8; 32]>; 3],
    pub phase: String,
}

pub(super) fn integration_merge_metadata(
    connection: &Connection,
    record: &StoredRemoteOperation,
    window_number: u32,
    ordinal: u8,
) -> Result<Option<MergeMetadataEvidence>, RepositoryError> {
    type Row = (Vec<u8>, Option<Vec<u8>>, Option<Vec<u8>>, String);
    let row: Option<Row> = connection
        .query_row(
            "SELECT metadata.merge_head_digest,metadata.merge_msg_digest,metadata.merge_mode_digest,metadata.phase FROM remote_integration_merge_metadata metadata JOIN remote_integration_steps step ON step.id=metadata.integration_step_id WHERE step.operation_record_id=?1 AND step.window_number=?2 AND step.ordinal=?3",
            params![record.id, i64::from(window_number), i64::from(ordinal)],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .optional()
        .map_err(|_| recovery_required())?;
    row.map(|(head, message, mode, phase)| {
        if !matches!(phase.as_str(), "recorded" | "retire_intent" | "retired") {
            return Err(recovery_required());
        }
        Ok(MergeMetadataEvidence {
            digests: [digest(Some(head))?, digest(message)?, digest(mode)?],
            phase,
        })
    })
    .transpose()
}

/// Captured under the lease directly after this operation's own conflicted
/// merge, while the step is still `applying`. Later observation never infers
/// ownership of metadata that was not recorded here.
pub(super) fn record_integration_merge_metadata(
    tx: &Transaction<'_>,
    record: &StoredRemoteOperation,
    window_number: u32,
    ordinal: u8,
    digests: [Option<[u8; 32]>; 3],
) -> Result<(), RepositoryError> {
    let step = integration_step_in_window(tx, record.id, window_number, ordinal)?
        .ok_or_else(recovery_required)?;
    let Some(head) = digests[0] else {
        return Err(recovery_required());
    };
    if step.phase != IntegrationStepPhase::Applying
        || step.candidate_oid.is_some()
        || integration_merge_metadata(tx, record, window_number, ordinal)?.is_some()
    {
        return Err(recovery_required());
    }
    tx.execute(
        "INSERT INTO remote_integration_merge_metadata(integration_step_id,merge_head_digest,merge_msg_digest,merge_mode_digest,phase) SELECT id,?4,?5,?6,'recorded' FROM remote_integration_steps WHERE operation_record_id=?1 AND window_number=?2 AND ordinal=?3",
        params![record.id, i64::from(window_number), i64::from(ordinal), head.as_slice(), digests[1].as_ref().map(|value| value.as_slice()), digests[2].as_ref().map(|value| value.as_slice())],
    ).map_err(|_| recovery_required())?;
    Ok(())
}

/// `retire_intent` precedes the first unlink and is idempotent for a resumed
/// partial retirement; `retired` records that no recorded member remains.
pub(super) fn advance_integration_merge_metadata(
    tx: &Transaction<'_>,
    record: &StoredRemoteOperation,
    window_number: u32,
    ordinal: u8,
    phase: &str,
) -> Result<(), RepositoryError> {
    let step = integration_step_in_window(tx, record.id, window_number, ordinal)?
        .ok_or_else(recovery_required)?;
    let metadata = integration_merge_metadata(tx, record, window_number, ordinal)?
        .ok_or_else(recovery_required)?;
    let valid = match phase {
        "retire_intent" => matches!(metadata.phase.as_str(), "recorded" | "retire_intent"),
        "retired" => metadata.phase == "retire_intent",
        _ => false,
    };
    if !valid
        || step.phase != IntegrationStepPhase::ConflictPending
        || step.candidate_oid.is_some()
        || integration_has_resolution_attempt(tx, record, &step)?
        || latest_integration_window(tx, record)?.number != window_number
    {
        return Err(recovery_required());
    }
    tx.execute(
        "UPDATE remote_integration_merge_metadata SET phase=?4 WHERE integration_step_id=(SELECT id FROM remote_integration_steps WHERE operation_record_id=?1 AND window_number=?2 AND ordinal=?3)",
        params![record.id, i64::from(window_number), i64::from(ordinal), phase],
    ).map_err(|_| recovery_required())?;
    Ok(())
}

#[cfg(test)] // Window-zero form retained for legacy-evidence tests.
pub(super) fn integration_step(
    connection: &Connection,
    operation_record_id: i64,
    ordinal: u8,
) -> Result<Option<IntegrationStepEvidence>, RepositoryError> {
    // Compatibility lookup is deliberately window zero, never "latest". Old
    // opaque observations and replay calls must retain their original binding.
    integration_step_in_window(connection, operation_record_id, 0, ordinal)
}

pub(super) fn integration_step_in_window(
    connection: &Connection,
    operation_record_id: i64,
    window_number: u32,
    ordinal: u8,
) -> Result<Option<IntegrationStepEvidence>, RepositoryError> {
    let operation_ulid: String = connection
        .query_row(
            "SELECT operation_ulid FROM remote_operation_records WHERE id=?1",
            [operation_record_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(|_| recovery_required())?
        .unwrap_or_default();
    connection.query_row(
        "SELECT ordinal,stage,local_oid,incoming_oid,baseline_tree_oid,baseline_index_digest,phase,candidate_oid,result_oid,observed_tree_oid,conflict_digest FROM remote_integration_steps WHERE operation_record_id=?1 AND ordinal=?2 AND window_number=?3",
        params![operation_record_id,i64::from(ordinal),i64::from(window_number)],
        |row| {
            let stage = match row.get::<_, String>(1)?.as_str() {
                "context" => IntegrationStage::Context,
                "primary" => IntegrationStage::Primary,
                _ => return Err(rusqlite::Error::InvalidQuery),
            };
            let phase = row.get::<_, String>(6)?;
            Ok((
                IntegrationStepIntent {
                    ordinal: row.get::<_, i64>(0)?.try_into().map_err(|_| rusqlite::Error::InvalidQuery)?,
                    stage,
                    local_oid: Oid::from_str(&row.get::<_, String>(2)?).map_err(|_| rusqlite::Error::InvalidQuery)?,
                    incoming_oid: Oid::from_str(&row.get::<_, String>(3)?).map_err(|_| rusqlite::Error::InvalidQuery)?,
                    baseline_tree_oid: Oid::from_str(&row.get::<_, String>(4)?).map_err(|_| rusqlite::Error::InvalidQuery)?,
                    baseline_index_digest: row.get::<_, Vec<u8>>(5)?.try_into().map_err(|_| rusqlite::Error::InvalidQuery)?,
                },
                phase,
                row.get::<_, Option<String>>(7)?,
                row.get::<_, Option<String>>(8)?,
                row.get::<_, Option<String>>(9)?,
                row.get::<_, Option<Vec<u8>>>(10)?,
            ))
        },
    ).optional().map_err(|_| recovery_required())?.map(|(intent, phase, candidate, result, tree, conflict)| {
        let mut phase = IntegrationStepPhase::parse(&phase)?;
        if matches!(
            phase,
            IntegrationStepPhase::Applying
                | IntegrationStepPhase::ConflictPending
                | IntegrationStepPhase::ResolutionPrepared
                | IntegrationStepPhase::CommitPrepared
        ) && step_given_up(connection, &operation_ulid, window_number, ordinal)?
        {
            phase = IntegrationStepPhase::GivenUp;
        }
        let candidate_oid = oid(candidate)?;
        let result_oid = oid(result)?;
        let observed_tree_oid = oid(tree)?;
        let conflict_digest = digest(conflict)?;
        if (phase == IntegrationStepPhase::ConflictPending && conflict_digest.is_none())
            || (phase == IntegrationStepPhase::CommitPrepared && candidate_oid.is_none())
            || (phase == IntegrationStepPhase::Applied
                && (result_oid.is_none() || observed_tree_oid.is_none()))
        {
            return Err(recovery_required());
        }
        Ok(IntegrationStepEvidence { window_number, intent, phase, candidate_oid, result_oid, observed_tree_oid, conflict_digest })
    }).transpose()
}

fn audit_merge_evidence(
    connection: &Connection,
    record: &StoredRemoteOperation,
) -> Result<(), RepositoryError> {
    let windows = connection.prepare("SELECT number FROM remote_integration_windows WHERE operation_record_id=?1 ORDER BY number")
        .and_then(|mut statement| statement.query_map([record.id], |row| row.get::<_, i64>(0))?.collect::<Result<Vec<_>, _>>())
        .map_err(|_| recovery_required())?;
    // Every synchronization acquires its legacy marker at insertion/migration.
    // Its absence may mean DELETE cascaded away all child effect evidence; an
    // empty, FK-valid envelope must never be accepted or reconstructed as fresh.
    if matches!(
        record.target.action(),
        RemoteOperationAction::SynchronizePrimary | RemoteOperationAction::SynchronizeContext
    ) && windows.first() != Some(&0)
    {
        return Err(recovery_required());
    }
    for (expected, number) in windows.into_iter().enumerate() {
        if number != expected as i64 {
            return Err(recovery_required());
        }
        let number = number.try_into().map_err(|_| recovery_required())?;
        let window =
            integration_window(connection, record, number)?.ok_or_else(recovery_required)?;
        let first = i64::from(
            record.target.context_ref().is_some()
                && window
                    .intent
                    .as_ref()
                    .is_some_and(|pass| pass.context_oid.is_none()),
        );
        let steps = connection.prepare("SELECT ordinal,configuration_generation,owner_epoch FROM remote_integration_steps WHERE operation_record_id=?1 AND window_number=?2 ORDER BY ordinal")
            .and_then(|mut statement| statement.query_map(params![record.id, i64::from(number)], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?, row.get::<_, i64>(2)?)))?.collect::<Result<Vec<_>, _>>())
            .map_err(|_| recovery_required())?;
        for (expected, (ordinal, generation, epoch)) in steps.into_iter().enumerate() {
            if ordinal != expected as i64 + first
                || !(0..=1).contains(&ordinal)
                || generation != record.generation
                || epoch < 0
                || epoch > record.owner_epoch
            {
                return Err(recovery_required());
            }
            let step = integration_step_in_window(connection, record.id, number, ordinal as u8)?
                .ok_or_else(recovery_required)?;
            if (record.target.action() == RemoteOperationAction::SynchronizePrimary
                && (ordinal != 0 || step.intent.stage != IntegrationStage::Primary))
                || (record.target.action() == RemoteOperationAction::SynchronizeContext
                    && ((ordinal == 0 && step.intent.stage != IntegrationStage::Context)
                        || (ordinal == 1 && step.intent.stage != IntegrationStage::Primary)))
            {
                return Err(recovery_required());
            }
            if let Some(pass) = &window.intent {
                let incoming = match step.intent.stage {
                    IntegrationStage::Context => pass.context_oid,
                    IntegrationStage::Primary => Some(pass.primary_oid),
                };
                let local = if expected == 0 {
                    Some(pass.local_oid)
                } else {
                    integration_step_in_window(connection, record.id, number, 0)?
                        .filter(|step| step.phase == IntegrationStepPhase::Applied)
                        .and_then(|step| step.result_oid)
                };
                if incoming != Some(step.intent.incoming_oid)
                    || local != Some(step.intent.local_oid)
                {
                    return Err(recovery_required());
                }
            }
        }
    }
    let orphan_step: bool = connection.query_row("SELECT EXISTS(SELECT 1 FROM remote_integration_steps step LEFT JOIN remote_integration_windows pass ON pass.operation_record_id=step.operation_record_id AND pass.number=step.window_number WHERE step.operation_record_id=?1 AND pass.number IS NULL)", [record.id], |row| row.get(0)).map_err(|_| recovery_required())?;
    if orphan_step {
        return Err(recovery_required());
    }
    // Publication attempts form one contiguous chain behind the immutable
    // legacy Push intent; only the newest may be open or verified.
    let attempts = connection
        .prepare("SELECT number FROM remote_publication_attempts WHERE operation_record_id=?1 ORDER BY number")
        .and_then(|mut statement| {
            statement
                .query_map([record.id], |row| row.get::<_, i64>(0))?
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(|_| recovery_required())?;
    let newest = attempts.len();
    let mut previous = record.sync_evidence.push_oid;
    for (index, number) in attempts.into_iter().enumerate() {
        if number != index as i64 + 1 {
            return Err(recovery_required());
        }
        let attempt = publication_attempt(
            connection,
            record,
            number.try_into().map_err(|_| recovery_required())?,
        )?
        .ok_or_else(recovery_required)?;
        if previous != Some(attempt.previous_oid)
            || (index + 1 != newest
                && !matches!(
                    attempt.phase,
                    PublicationPhase::Prepared | PublicationPhase::Returned
                ))
        {
            return Err(recovery_required());
        }
        previous = attempt.candidate_oid;
    }
    let invalid_attempt: bool = connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM remote_resolution_attempts attempt LEFT JOIN remote_integration_steps step ON step.id=attempt.integration_step_id WHERE attempt.operation_record_id=?1 AND (step.operation_record_id!=attempt.operation_record_id OR step.configuration_generation!=attempt.configuration_generation OR attempt.configuration_generation!=?2 OR attempt.owner_epoch<0 OR length(attempt.observation_digest)!=32 OR length(attempt.input_digest)!=32 OR length(attempt.preflight_digest)!=32))",
        params![record.id,record.generation],
        |row| row.get(0),
    ).map_err(|_| recovery_required())?;
    let invalid_confirmation: bool = connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM remote_identity_confirmations WHERE operation_record_id=?1 AND (configuration_generation!=?2 OR owner_epoch<0 OR length(input_digest)!=32 OR length(configuration_digest)!=32 OR (phase='applied' AND applied_configuration_digest IS NULL)))",
        params![record.id,record.generation],
        |row| row.get(0),
    ).map_err(|_| recovery_required())?;
    let invalid_paths: bool = connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM remote_resolution_paths path JOIN remote_resolution_attempts attempt ON attempt.id=path.attempt_id WHERE attempt.operation_record_id=?1 AND (length(path.path_digest)!=32 OR length(path.expected_digest)!=32 OR length(path.result_digest)!=32 OR length(path.prewrite_digest)!=32 OR path.mode NOT IN (33188,33261)))",
        [record.id],
        |row| row.get(0),
    ).map_err(|_| recovery_required())?;
    let artifact_attempts = connection.prepare("SELECT attempt.attempt_ulid FROM remote_resolution_attempts attempt JOIN remote_resolution_index_artifacts artifact ON artifact.attempt_id=attempt.id WHERE attempt.operation_record_id=?1")
        .and_then(|mut statement| statement.query_map([record.id], |row| row.get::<_,String>(0))?.collect::<Result<Vec<_>,_>>()).map_err(|_| recovery_required())?;
    for attempt in artifact_attempts {
        let attempt =
            crate::repository::OperationId::parse(&attempt).map_err(|_| recovery_required())?;
        resolution_index_artifact(connection, record, attempt)?.ok_or_else(recovery_required)?;
        for role in ["baseline", "transition"] {
            resolution_ref_log_artifact(connection, record, attempt, role)?;
        }
    }
    if invalid_attempt || invalid_confirmation || invalid_paths {
        return Err(recovery_required());
    }
    Ok(())
}

/// Whether the operation `operation_ulid` stands at a conflict that is
/// pending and not given up: the row `operation list` shows as a conflict.
pub(in super::super) fn operation_has_pending_conflict(
    connection: &Connection,
    operation_ulid: &str,
) -> Result<bool, RepositoryError> {
    connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM remote_integration_steps step JOIN remote_operation_records operation ON operation.id=step.operation_record_id WHERE operation.operation_ulid=?1 AND step.phase='conflict_pending' AND NOT EXISTS(SELECT 1 FROM remote_conflict_give_ups given_up WHERE given_up.operation_ulid=operation.operation_ulid AND given_up.window_number=step.window_number AND given_up.ordinal=step.ordinal))",
        [operation_ulid],
        |row| row.get(0),
    ).map_err(|_| recovery_required())
}

pub(in super::super) fn has_pending_conflict(
    connection: &Connection,
    repository_id: i64,
) -> Result<bool, RepositoryError> {
    connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM remote_integration_steps step JOIN remote_operation_records operation ON operation.id=step.operation_record_id WHERE operation.repository_id=?1 AND step.phase='conflict_pending' AND NOT EXISTS(SELECT 1 FROM remote_conflict_give_ups given_up WHERE given_up.operation_ulid=operation.operation_ulid AND given_up.window_number=step.window_number AND given_up.ordinal=step.ordinal))",
        [repository_id],
        |row| row.get(0),
    ).map_err(|_| recovery_required())
}

/// Normal authoring remains available in unrelated contexts, but it must not
/// manufacture a one-parent checkpoint from the worktree that holds this
/// synchronization's unresolved merge.
pub(in super::super) fn has_pending_context_conflict(
    connection: &Connection,
    repository_id: i64,
    kind: &str,
    item_id: &str,
) -> Result<bool, RepositoryError> {
    connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM remote_integration_steps step JOIN remote_operation_records operation ON operation.id=step.operation_record_id WHERE operation.repository_id=?1 AND operation.action='synchronize_context' AND operation.kind=?2 AND operation.item_id=?3 AND step.phase IN ('conflict_pending','resolution_prepared','commit_prepared') AND NOT EXISTS(SELECT 1 FROM remote_conflict_give_ups given_up WHERE given_up.operation_ulid=operation.operation_ulid AND given_up.window_number=step.window_number AND given_up.ordinal=step.ordinal))",
        rusqlite::params![repository_id, kind, item_id],
        |row| row.get(0),
    ).map_err(|_| recovery_required())
}

pub(in super::super) fn validate_child_id(
    tx: &Transaction<'_>,
    operation_id: crate::repository::OperationId,
) -> Result<(), RepositoryError> {
    crate::repository::local_sync::record::require_foreign_id_available(tx, operation_id)?;
    let id = operation_id.to_string();
    let collision: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM operation_records WHERE operation_ulid=?1) OR EXISTS(SELECT 1 FROM remote_operation_records WHERE operation_ulid=?1) OR EXISTS(SELECT 1 FROM remote_identity_confirmations WHERE confirmation_ulid=?1) OR EXISTS(SELECT 1 FROM remote_resolution_attempts WHERE attempt_ulid=?1)",
        [&id],
        |row| row.get(0),
    ).map_err(|_| recovery_required())?;
    if collision {
        Err(recovery_required())
    } else {
        Ok(())
    }
}

pub(super) fn prepare_identity_confirmation(
    tx: &Transaction<'_>,
    record: &StoredRemoteOperation,
    intent: &IdentityConfirmationIntent,
) -> Result<(), RepositoryError> {
    synchronization_record(record)?;
    let id = intent.confirmation_id.to_string();
    let existing = tx.query_row(
        "SELECT operation_record_id,configuration_generation,owner_epoch,input_digest,configuration_digest FROM remote_identity_confirmations WHERE confirmation_ulid=?1",
        [&id],
        |row| Ok((row.get::<_,i64>(0)?,row.get::<_,i64>(1)?,row.get::<_,i64>(2)?,row.get::<_,Vec<u8>>(3)?,row.get::<_,Vec<u8>>(4)?)),
    ).optional().map_err(|_| recovery_required())?;
    if let Some((parent, generation, epoch, input, configuration)) = existing {
        if parent == record.id
            && generation == record.generation
            && epoch >= 0
            && input.as_slice() == intent.input_digest
            && configuration.as_slice() == intent.configuration_digest
        {
            return Ok(());
        }
        return Err(recovery_required());
    }
    validate_child_id(tx, intent.confirmation_id)?;
    tx.execute("INSERT INTO remote_identity_confirmations(confirmation_ulid,operation_record_id,configuration_generation,owner_epoch,input_digest,configuration_digest,phase) VALUES(?1,?2,?3,?4,?5,?6,'prepared')",params![id,record.id,record.generation,record.owner_epoch,intent.input_digest.as_slice(),intent.configuration_digest.as_slice()]).map_err(|_| recovery_required())?;
    Ok(())
}

#[cfg(test)] // Window-zero form retained for legacy-evidence tests.
pub(super) fn prepare_resolution_attempt(
    tx: &Transaction<'_>,
    record: &StoredRemoteOperation,
    intent: &ResolutionAttemptIntent,
    paths: &[ResolutionPathIntent],
) -> Result<(), RepositoryError> {
    prepare_resolution_attempt_in_window(tx, record, 0, intent, paths).map(|_| ())
}

/// Returns the attempt's recorded commit time: the intent's own on first
/// preparation, the originally recorded one on an identical retry.
pub(super) fn prepare_resolution_attempt_in_window(
    tx: &Transaction<'_>,
    record: &StoredRemoteOperation,
    window_number: u32,
    intent: &ResolutionAttemptIntent,
    paths: &[ResolutionPathIntent],
) -> Result<(i64, i32), RepositoryError> {
    synchronization_record(record)?;
    if paths.is_empty()
        || paths.iter().enumerate().any(|(index, path)| {
            path.ordinal as usize != index || !matches!(path.mode, 33188 | 33261)
        })
    {
        return Err(recovery_required());
    }
    let step = integration_step_in_window(tx, record.id, window_number, intent.step_ordinal)?
        .ok_or_else(recovery_required)?;
    if !matches!(
        step.phase,
        IntegrationStepPhase::ConflictPending
            | IntegrationStepPhase::ResolutionPrepared
            | IntegrationStepPhase::CommitPrepared
            | IntegrationStepPhase::Applied
    ) || step.conflict_digest != Some(intent.observation_digest)
    {
        return Err(recovery_required());
    }
    let identity_id = intent
        .identity_confirmation_id
        .map(|confirmation| {
            tx.query_row(
                "SELECT id FROM remote_identity_confirmations WHERE confirmation_ulid=?1 AND operation_record_id=?2",
                params![confirmation.to_string(), record.id],
                |row| row.get::<_, i64>(0),
            )
            .map_err(|_| recovery_required())
        })
        .transpose()?;
    let attempt = intent.attempt_id.to_string();
    let existing = tx.query_row("SELECT operation_record_id,integration_step_id,configuration_generation,owner_epoch,observation_digest,input_digest,preflight_digest,identity_confirmation_id FROM remote_resolution_attempts WHERE attempt_ulid=?1",[&attempt],|row| Ok((row.get::<_,i64>(0)?,row.get::<_,i64>(1)?,row.get::<_,i64>(2)?,row.get::<_,i64>(3)?,row.get::<_,Vec<u8>>(4)?,row.get::<_,Vec<u8>>(5)?,row.get::<_,Vec<u8>>(6)?,row.get::<_,Option<i64>>(7)?))).optional().map_err(|_| recovery_required())?;
    if let Some((
        parent,
        step_id,
        generation,
        epoch,
        observation,
        input,
        preflight,
        confirmation_id,
    )) = existing
    {
        let expected_step: i64 = tx.query_row("SELECT id FROM remote_integration_steps WHERE operation_record_id=?1 AND ordinal=?2 AND window_number=?3",params![record.id,i64::from(intent.step_ordinal),i64::from(window_number)],|row| row.get(0)).map_err(|_| recovery_required())?;
        if parent == record.id
            && step_id == expected_step
            && generation == record.generation
            // The original owner epoch is immutable attempt evidence. A later
            // fenced reacquisition may resume only this identical attempt.
            && epoch >= 0
            && observation.as_slice() == intent.observation_digest
            && input.as_slice() == intent.input_digest
            // A partially-applied owned attempt necessarily changes its own
            // preflight image. The original digest remains immutable audit
            // evidence; result/path input still has to match exactly.
            && preflight.len() == 32
            && confirmation_id == identity_id
        {
            return tx
                .query_row(
                    "SELECT commit_time,commit_offset_minutes FROM remote_resolution_attempts WHERE attempt_ulid=?1",
                    [&attempt],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .map_err(|_| recovery_required());
        }
        return Err(recovery_required());
    }
    validate_child_id(tx, intent.attempt_id)?;
    let step_id: i64 = tx
        .query_row(
            "SELECT id FROM remote_integration_steps WHERE operation_record_id=?1 AND ordinal=?2 AND window_number=?3",
            params![record.id, i64::from(intent.step_ordinal), i64::from(window_number)],
            |row| row.get(0),
        )
        .map_err(|_| recovery_required())?;
    tx.execute("INSERT INTO remote_resolution_attempts(attempt_ulid,operation_record_id,integration_step_id,configuration_generation,owner_epoch,observation_digest,input_digest,preflight_digest,identity_confirmation_id,phase,commit_time,commit_offset_minutes) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,'prepared',?10,?11)",params![attempt,record.id,step_id,record.generation,record.owner_epoch,intent.observation_digest.as_slice(),intent.input_digest.as_slice(),intent.preflight_digest.as_slice(),identity_id,intent.commit_time.0,intent.commit_time.1]).map_err(|_| recovery_required())?;
    let attempt_id = tx.last_insert_rowid();
    for path in paths {
        tx.execute("INSERT INTO remote_resolution_paths(attempt_id,ordinal,path_digest,expected_digest,result_digest,prewrite_digest,base_blob_oid,local_blob_oid,incoming_blob_oid,mode) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",params![attempt_id,i64::from(path.ordinal),path.path_digest.as_slice(),path.expected_digest.as_slice(),path.result_digest.as_slice(),path.prewrite_digest.as_slice(),path.base_blob_oid.map(|oid|oid.to_string()),path.local_blob_oid.map(|oid|oid.to_string()),path.incoming_blob_oid.map(|oid|oid.to_string()),i64::from(path.mode)]).map_err(|_| recovery_required())?;
    }
    Ok(intent.commit_time)
}

type ResolutionCandidateAttempt = (
    IntegrationStepEvidence,
    Oid,
    String,
    [u8; 32],
    bool,
    Vec<(u32, [u8; 32], [u8; 32], [u8; 32])>,
);

pub(super) fn resolution_candidate_for_attempt(
    connection: &Connection,
    record: &StoredRemoteOperation,
    attempt: crate::repository::OperationId,
) -> Result<Option<ResolutionCandidateAttempt>, RepositoryError> {
    // The attempt's foreign key is authoritative; never infer a resolution
    // step from ordinal zero when a context synchronization has two stages.
    let candidate = connection.query_row(
        "SELECT attempt.candidate_oid,attempt.phase,step.ordinal,attempt.input_digest,attempt.identity_confirmation_id,step.window_number FROM remote_resolution_attempts attempt JOIN remote_integration_steps step ON step.id=attempt.integration_step_id WHERE attempt.attempt_ulid=?1 AND attempt.operation_record_id=?2 AND attempt.configuration_generation=?3 AND step.operation_record_id=attempt.operation_record_id",
        params![attempt.to_string(), record.id, record.generation],
        |row| Ok((row.get::<_, Option<String>>(0)?, row.get::<_, String>(1)?, row.get::<_, i64>(2)?, row.get::<_, Vec<u8>>(3)?, row.get::<_, Option<i64>>(4)?, row.get::<_, i64>(5)?)),
    ).optional().map_err(|_| recovery_required())?;
    let Some((candidate, phase, ordinal, input_digest, identity_confirmation_id, window_number)) =
        candidate
    else {
        return Ok(None);
    };
    let step = integration_step_in_window(
        connection,
        record.id,
        window_number.try_into().map_err(|_| recovery_required())?,
        ordinal.try_into().map_err(|_| recovery_required())?,
    )?
    .ok_or_else(recovery_required)?;
    if !matches!(
        step.phase,
        IntegrationStepPhase::CommitPrepared | IntegrationStepPhase::Applied
    ) {
        return Ok(None);
    }
    let candidate = candidate.ok_or_else(recovery_required)?;
    let candidate = Oid::from_str(&candidate).map_err(|_| recovery_required())?;
    if step.candidate_oid != Some(candidate)
        || !matches!(phase.as_str(), "candidate_prepared" | "applied")
    {
        return Err(recovery_required());
    }
    let paths = connection
        .prepare("SELECT ordinal,path_digest,expected_digest,result_digest FROM remote_resolution_paths WHERE attempt_id=(SELECT id FROM remote_resolution_attempts WHERE attempt_ulid=?1) ORDER BY ordinal")
        .and_then(|mut statement| {
            statement
                .query_map([attempt.to_string()], |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, Vec<u8>>(1)?,
                        row.get::<_, Vec<u8>>(2)?,
                        row.get::<_, Vec<u8>>(3)?,
                    ))
                })?
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(|_| recovery_required())?
        .into_iter()
        .map(|(ordinal, path, expected, result)| {
            Ok((
                ordinal.try_into().map_err(|_| recovery_required())?,
                path.try_into().map_err(|_| recovery_required())?,
                expected.try_into().map_err(|_| recovery_required())?,
                result.try_into().map_err(|_| recovery_required())?,
            ))
        })
        .collect::<Result<Vec<_>, RepositoryError>>()?;
    if paths.is_empty() {
        return Err(recovery_required());
    }
    Ok(Some((
        step,
        candidate,
        phase,
        input_digest.try_into().map_err(|_| recovery_required())?,
        identity_confirmation_id.is_some(),
        paths,
    )))
}

#[derive(Clone, Debug)]
pub(super) struct ResolutionPathEvidence {
    pub ordinal: u32,
    pub applied: bool,
    pub prewrite_digest: [u8; 32],
    pub result_digest: [u8; 32],
}

pub(super) fn resolution_paths_for_attempt(
    connection: &Connection,
    record: &StoredRemoteOperation,
    attempt: crate::repository::OperationId,
) -> Result<Vec<ResolutionPathEvidence>, RepositoryError> {
    let paths = connection
        .prepare("SELECT path.ordinal,path.applied,path.prewrite_digest,path.result_digest FROM remote_resolution_paths path JOIN remote_resolution_attempts attempt ON attempt.id=path.attempt_id WHERE attempt.attempt_ulid=?1 AND attempt.operation_record_id=?2 AND attempt.configuration_generation=?3 ORDER BY path.ordinal")
        .and_then(|mut statement| {
            statement
                .query_map(params![attempt.to_string(), record.id, record.generation], |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, bool>(1)?,
                        row.get::<_, Vec<u8>>(2)?,
                        row.get::<_, Vec<u8>>(3)?,
                    ))
                })?
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(|_| recovery_required())?
        .into_iter()
        .map(|(ordinal, applied, prewrite, result)| {
            Ok(ResolutionPathEvidence {
                ordinal: ordinal.try_into().map_err(|_| recovery_required())?,
                applied,
                prewrite_digest: prewrite.try_into().map_err(|_| recovery_required())?,
                result_digest: result.try_into().map_err(|_| recovery_required())?,
            })
        })
        .collect::<Result<Vec<_>, RepositoryError>>()?;
    if paths.is_empty()
        || paths
            .iter()
            .enumerate()
            .any(|(index, path)| path.ordinal as usize != index)
    {
        return Err(recovery_required());
    }
    Ok(paths)
}

fn resolution_attempt_id(
    connection: &Connection,
    record: &StoredRemoteOperation,
    attempt: crate::repository::OperationId,
) -> Result<(i64, String), RepositoryError> {
    connection.query_row(
        "SELECT id,phase FROM remote_resolution_attempts WHERE attempt_ulid=?1 AND operation_record_id=?2 AND configuration_generation=?3",
        params![attempt.to_string(),record.id,record.generation],
        |row| Ok((row.get(0)?,row.get(1)?)),
    ).optional().map_err(|_| recovery_required())?.ok_or_else(recovery_required)
}

/// The request a resolution attempt of `conflict resolve` belongs to
/// (R-35): an ID, and no source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in super::super) struct ResolutionOwner {
    pub request_id: String,
}

/// Where a step that met a conflict stands, as `conflict resolve` reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) enum ConflictStepState {
    /// The conflict is pending, with no attempt's path written.
    Pending,
    /// An attempt has written paths; the index's stages are intact.
    PathsWritten,
    /// An attempt's resolution commit is prepared, and the branch may have
    /// been moved to it.
    CommitPrepared,
    /// The conflict is resolved or repaired, and its result applied.
    Applied,
    /// Any other phase: the step needs recovery.
    Other,
}

/// How far a resolution attempt got, by its own phase.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) enum ResolutionAttemptPhase {
    /// Recorded, with no path written.
    Prepared,
    /// Writing its paths: no candidate commit yet.
    PathsApplying,
    /// Its candidate commit is prepared.
    CandidatePrepared,
    /// Its commit is the step's result.
    Applied,
    /// Recorded as needing recovery.
    RecoveryRequired,
}

/// A step of a synchronization that met a conflict.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) struct ResolutionConflictStep {
    pub window_number: u32,
    pub ordinal: u8,
    pub state: ConflictStepState,
}

/// One resolution attempt of a synchronization's conflict.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in super::super) struct ResolutionAttemptView {
    pub attempt: crate::repository::OperationId,
    pub window_number: u32,
    pub ordinal: u8,
    pub phase: ResolutionAttemptPhase,
    pub candidate: Option<Oid>,
    /// Applied, with its native index sentinel released: the attempt has
    /// nothing left to do.
    pub released: bool,
    /// The request it belongs to, when `conflict resolve` made it.
    pub owner: Option<ResolutionOwner>,
}

/// What `conflict resolve` reads of a synchronization's resolution in one
/// read (R-14, R-35): each step that met a conflict, newest first, and
/// every resolution attempt, oldest first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in super::super) struct ResolutionView {
    pub steps: Vec<ResolutionConflictStep>,
    pub attempts: Vec<ResolutionAttemptView>,
}

impl ResolutionView {
    /// The step whose conflict is live: pending, or with an attempt's paths
    /// written.
    pub(in super::super) fn live_step(&self) -> Option<ResolutionConflictStep> {
        self.steps.iter().copied().find(|step| {
            matches!(
                step.state,
                ConflictStepState::Pending | ConflictStepState::PathsWritten
            )
        })
    }

    /// The step of `attempt`.
    fn step_of(&self, attempt: &ResolutionAttemptView) -> Option<ResolutionConflictStep> {
        self.steps.iter().copied().find(|step| {
            step.window_number == attempt.window_number && step.ordinal == attempt.ordinal
        })
    }

    /// The attempt that is unfinished (fact 71): it has written paths that
    /// no commit holds yet, or its commit is prepared, or applied with its
    /// native artifacts not yet released. At most one is, because a new
    /// attempt is begun only once the one before is closed.
    pub(in super::super) fn unfinished(&self) -> Option<&ResolutionAttemptView> {
        self.attempts
            .iter()
            .rev()
            .find(|attempt| self.is_unfinished(attempt))
    }

    /// Whether an attempt other than `attempt` is unfinished: what a new
    /// attempt is never begun beside (fact 71).
    pub(super) fn unfinished_besides(&self, attempt: crate::repository::OperationId) -> bool {
        self.attempts
            .iter()
            .any(|other| other.attempt != attempt && self.is_unfinished(other))
    }

    fn is_unfinished(&self, attempt: &ResolutionAttemptView) -> bool {
        let step = self.step_of(attempt).map(|step| step.state);
        match attempt.phase {
            ResolutionAttemptPhase::PathsApplying => step == Some(ConflictStepState::PathsWritten),
            ResolutionAttemptPhase::CandidatePrepared => {
                step == Some(ConflictStepState::CommitPrepared)
            }
            ResolutionAttemptPhase::Applied => !attempt.released,
            ResolutionAttemptPhase::Prepared | ResolutionAttemptPhase::RecoveryRequired => false,
        }
    }

    /// Whether `attempt` has written paths that no commit holds yet: the one
    /// state a new request may supersede it in (decision 18).
    pub(in super::super) fn has_written_paths_only(&self, attempt: &ResolutionAttemptView) -> bool {
        attempt.phase == ResolutionAttemptPhase::PathsApplying
            && self.step_of(attempt).map(|step| step.state) == Some(ConflictStepState::PathsWritten)
    }
}

fn conflict_step_state(phase: IntegrationStepPhase) -> ConflictStepState {
    match phase {
        IntegrationStepPhase::ConflictPending => ConflictStepState::Pending,
        IntegrationStepPhase::ResolutionPrepared => ConflictStepState::PathsWritten,
        IntegrationStepPhase::CommitPrepared => ConflictStepState::CommitPrepared,
        IntegrationStepPhase::Applied => ConflictStepState::Applied,
        IntegrationStepPhase::Prepared
        | IntegrationStepPhase::Applying
        | IntegrationStepPhase::RecoveryRequired
        | IntegrationStepPhase::GivenUp => ConflictStepState::Other,
    }
}

/// The phase a resolution attempt's row stores, by its stored name: the one
/// vocabulary of attempt phases.
pub(in super::super) fn resolution_attempt_phase(
    phase: &str,
) -> Result<ResolutionAttemptPhase, RepositoryError> {
    Ok(match phase {
        "prepared" => ResolutionAttemptPhase::Prepared,
        "paths_applying" => ResolutionAttemptPhase::PathsApplying,
        "candidate_prepared" => ResolutionAttemptPhase::CandidatePrepared,
        "applied" => ResolutionAttemptPhase::Applied,
        "recovery_required" => ResolutionAttemptPhase::RecoveryRequired,
        _ => return Err(recovery_required()),
    })
}

/// What `conflict resolve` reads of the synchronization `operation_id` of
/// the repository `repository_id`. `None` for an ID no remote operation of
/// the repository has; `Some` with no steps for a synchronization that met
/// no conflict. An operation that is no synchronization is an error the
/// caller tells apart beforehand.
pub(in super::super) fn resolution_view(
    connection: &Connection,
    repository_id: i64,
    operation_id: crate::repository::OperationId,
) -> Result<Option<ResolutionView>, RepositoryError> {
    let Some(record) = read_operation(connection, repository_id, operation_id)? else {
        return Ok(None);
    };
    if synchronization_target(&record.target).is_none() {
        return Err(recovery_required());
    }
    let steps = connection
        .prepare(
            "SELECT window_number,ordinal FROM remote_integration_steps
              WHERE operation_record_id=?1 AND conflict_digest IS NOT NULL
              ORDER BY window_number DESC, ordinal DESC",
        )
        .and_then(|mut statement| {
            statement
                .query_map([record.id], |row| {
                    Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?))
                })?
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(|_| recovery_required())?
        .into_iter()
        .map(|(window, ordinal)| {
            let window = u32::try_from(window).map_err(|_| recovery_required())?;
            let ordinal = u8::try_from(ordinal).map_err(|_| recovery_required())?;
            let step = integration_step_in_window(connection, record.id, window, ordinal)?
                .ok_or_else(recovery_required)?;
            Ok(ResolutionConflictStep {
                window_number: window,
                ordinal,
                state: conflict_step_state(step.phase),
            })
        })
        .collect::<Result<Vec<_>, RepositoryError>>()?;
    type AttemptRow = (
        String,
        i64,
        i64,
        String,
        Option<String>,
        bool,
        Option<String>,
    );
    let attempts = connection
        .prepare(
            "SELECT attempt.attempt_ulid, step.window_number, step.ordinal, attempt.phase,
                    attempt.candidate_oid,
                    attempt.phase='applied' AND attempt.candidate_oid=step.result_oid
                      AND EXISTS(SELECT 1 FROM remote_resolution_index_artifacts artifact
                                  WHERE artifact.attempt_id=attempt.id AND artifact.phase='released'
                                    AND artifact.ref_phase='observed'),
                    owner.request_ulid
               FROM remote_resolution_attempts attempt
               JOIN remote_integration_steps step ON step.id=attempt.integration_step_id
               LEFT JOIN remote_resolution_owners owner ON owner.attempt_ulid=attempt.attempt_ulid
              WHERE attempt.operation_record_id=?1
              ORDER BY attempt.id",
        )
        .and_then(|mut statement| {
            statement
                .query_map([record.id], |row| -> rusqlite::Result<AttemptRow> {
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
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(|_| recovery_required())?
        .into_iter()
        .map(
            |(attempt, window, ordinal, phase, candidate, released, request)| {
                Ok(ResolutionAttemptView {
                    attempt: crate::repository::OperationId::parse(&attempt)
                        .map_err(|_| recovery_required())?,
                    window_number: u32::try_from(window).map_err(|_| recovery_required())?,
                    ordinal: u8::try_from(ordinal).map_err(|_| recovery_required())?,
                    phase: resolution_attempt_phase(&phase)?,
                    candidate: oid(candidate)?,
                    released,
                    owner: request.map(|request_id| ResolutionOwner { request_id }),
                })
            },
        )
        .collect::<Result<Vec<_>, RepositoryError>>()?;
    Ok(Some(ResolutionView { steps, attempts }))
}

/// The attempts `request` is recorded as the owner of, each with the
/// digest of the input it presented.
pub(in super::super) fn resolution_owned_by(
    connection: &Connection,
    request: &str,
) -> Result<Vec<(crate::repository::OperationId, [u8; 32])>, RepositoryError> {
    connection
        .prepare(
            "SELECT attempt_ulid, input_digest FROM remote_resolution_owners
              WHERE request_ulid=?1 ORDER BY attempt_ulid",
        )
        .and_then(|mut statement| {
            statement
                .query_map([request], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, Vec<u8>>(1)?))
                })?
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(|_| recovery_required())?
        .into_iter()
        .map(|(attempt, digest)| {
            Ok((
                crate::repository::OperationId::parse(&attempt).map_err(|_| recovery_required())?,
                digest.try_into().map_err(|_| recovery_required())?,
            ))
        })
        .collect()
}

/// Records that the attempt `attempt` is the request `request`'s, made
/// with the input whose digest is `input_digest`. A row that already says
/// exactly that is left as it is; one that says anything else is an error,
/// because an attempt's ID is derived from its request.
pub(in super::super) fn record_resolution_owner(
    tx: &Transaction<'_>,
    attempt: crate::repository::OperationId,
    request: &str,
    input_digest: [u8; 32],
) -> Result<(), RepositoryError> {
    tx.execute(
        "INSERT OR IGNORE INTO remote_resolution_owners(attempt_ulid,request_ulid,input_digest) VALUES(?1,?2,?3)",
        params![attempt.to_string(), request, input_digest.as_slice()],
    )
    .map_err(|_| recovery_required())?;
    let recorded: (String, Vec<u8>) = tx
        .query_row(
            "SELECT request_ulid,input_digest FROM remote_resolution_owners WHERE attempt_ulid=?1",
            [attempt.to_string()],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(|_| recovery_required())?;
    if recorded.0 != request || recorded.1.as_slice() != input_digest {
        return Err(recovery_required());
    }
    Ok(())
}

/// Removes the record of who owns the attempt `attempt`, for an attempt the
/// domain never recorded: the request that presented it was refused before
/// anything was written, and may present another input. `Ok(false)`, with
/// the row kept, when the attempt is recorded: it is then the request's
/// durable state.
pub(in super::super) fn release_resolution_owner(
    tx: &Transaction<'_>,
    attempt: crate::repository::OperationId,
) -> Result<bool, RepositoryError> {
    let recorded: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM remote_resolution_attempts WHERE attempt_ulid=?1)",
            [attempt.to_string()],
            |row| row.get(0),
        )
        .map_err(|_| recovery_required())?;
    if recorded {
        return Ok(false);
    }
    tx.execute(
        "DELETE FROM remote_resolution_owners WHERE attempt_ulid=?1",
        [attempt.to_string()],
    )
    .map_err(|_| recovery_required())?;
    Ok(true)
}

/// The request whose resolution attempt of `step`'s conflict is
/// unfinished, for the conflict read (R-35): the owner of the attempt that
/// has written paths or prepared a commit. `None` when no such attempt is
/// recorded as `conflict resolve`'s.
pub(super) fn unfinished_resolution_request(
    connection: &Connection,
    record: &StoredRemoteOperation,
    step: &IntegrationStepEvidence,
) -> Result<Option<String>, RepositoryError> {
    connection
        .query_row(
            "SELECT owner.request_ulid
               FROM remote_resolution_attempts attempt
               JOIN remote_integration_steps step ON step.id=attempt.integration_step_id
               JOIN remote_resolution_owners owner ON owner.attempt_ulid=attempt.attempt_ulid
              WHERE attempt.operation_record_id=?1 AND step.window_number=?2 AND step.ordinal=?3
                AND ((step.phase='resolution_prepared' AND attempt.phase='paths_applying')
                  OR (step.phase='commit_prepared' AND attempt.phase='candidate_prepared'
                      AND attempt.candidate_oid=step.candidate_oid))
              ORDER BY attempt.id DESC LIMIT 1",
            params![
                record.id,
                i64::from(step.window_number),
                step.intent.ordinal
            ],
            |row| row.get(0),
        )
        .optional()
        .map_err(|_| recovery_required())
}

/// One path of a resolution attempt, as its durable row records it: the
/// digest of its path, of the result written there and of what the path held
/// before (its pre-write image), whether the write was observed, and the
/// three sides' blobs of the conflict it resolves.
#[derive(Clone, Debug)]
pub(super) struct ResolutionPathRecord {
    pub ordinal: u32,
    pub path_digest: [u8; 32],
    pub result_digest: [u8; 32],
    pub prewrite_digest: [u8; 32],
    pub applied: bool,
    pub sides: [Option<Oid>; 3],
}

pub(super) fn resolution_path_records(
    connection: &Connection,
    record: &StoredRemoteOperation,
    attempt: crate::repository::OperationId,
) -> Result<Vec<ResolutionPathRecord>, RepositoryError> {
    type PathRow = (
        i64,
        Vec<u8>,
        Vec<u8>,
        Vec<u8>,
        bool,
        Option<String>,
        Option<String>,
        Option<String>,
    );
    let paths = connection
        .prepare("SELECT path.ordinal,path.path_digest,path.result_digest,path.prewrite_digest,path.applied,path.base_blob_oid,path.local_blob_oid,path.incoming_blob_oid FROM remote_resolution_paths path JOIN remote_resolution_attempts attempt ON attempt.id=path.attempt_id WHERE attempt.attempt_ulid=?1 AND attempt.operation_record_id=?2 AND attempt.configuration_generation=?3 ORDER BY path.ordinal")
        .and_then(|mut statement| {
            statement
                .query_map(
                    params![attempt.to_string(), record.id, record.generation],
                    |row| -> rusqlite::Result<PathRow> {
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
                    },
                )?
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(|_| recovery_required())?
        .into_iter()
        .map(|(ordinal, path, result, prewrite, applied, base, local, incoming)| {
            Ok(ResolutionPathRecord {
                ordinal: ordinal.try_into().map_err(|_| recovery_required())?,
                path_digest: path.try_into().map_err(|_| recovery_required())?,
                result_digest: result.try_into().map_err(|_| recovery_required())?,
                prewrite_digest: prewrite.try_into().map_err(|_| recovery_required())?,
                applied,
                sides: [oid(base)?, oid(local)?, oid(incoming)?],
            })
        })
        .collect::<Result<Vec<_>, RepositoryError>>()?;
    if paths.is_empty()
        || paths
            .iter()
            .enumerate()
            .any(|(index, path)| path.ordinal as usize != index)
    {
        return Err(recovery_required());
    }
    Ok(paths)
}

/// Closes the attempt `attempt`, which has written paths and no candidate,
/// for a new request that supersedes it (decision 18): see
/// `delete_resolution_attempt`. The caller has released its native index
/// sentinel and proved its written paths unchanged under the repository's
/// lease, while holding the reservation.
pub(super) fn close_superseded_resolution_attempt(
    tx: &Transaction<'_>,
    record: &StoredRemoteOperation,
    attempt: crate::repository::OperationId,
) -> Result<(), RepositoryError> {
    let (id, phase) = resolution_attempt_id(tx, record, attempt)?;
    let step_phase: String = tx
        .query_row(
            "SELECT step.phase FROM remote_integration_steps step JOIN remote_resolution_attempts attempt ON attempt.integration_step_id=step.id WHERE attempt.id=?1",
            [id],
            |row| row.get(0),
        )
        .map_err(|_| recovery_required())?;
    if phase != "paths_applying" || step_phase != "resolution_prepared" {
        return Err(recovery_required());
    }
    delete_resolution_attempt(tx, id, attempt)
}

/// Closes the attempt `attempt` when its rows show that it wrote nothing:
/// recorded, or with its paths begun and none observed, and no native index
/// or ref-log artifact retained or bound. `Ok(false)`, with nothing changed,
/// otherwise. The caller has proved, under the repository's lease and while
/// holding the reservation, that every path still holds its recorded
/// pre-write image.
pub(super) fn close_unwritten_resolution_attempt(
    tx: &Transaction<'_>,
    record: &StoredRemoteOperation,
    attempt: crate::repository::OperationId,
) -> Result<bool, RepositoryError> {
    let (id, phase) = resolution_attempt_id(tx, record, attempt)?;
    if !matches!(phase.as_str(), "prepared" | "paths_applying") {
        return Ok(false);
    }
    let held: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM remote_resolution_index_artifacts WHERE attempt_id=?1)
                 OR EXISTS(SELECT 1 FROM remote_resolution_ref_log_artifacts WHERE attempt_id=?1)
                 OR EXISTS(SELECT 1 FROM remote_resolution_paths WHERE attempt_id=?1 AND applied)",
            [id],
            |row| row.get(0),
        )
        .map_err(|_| recovery_required())?;
    if held {
        return Ok(false);
    }
    delete_resolution_attempt(tx, id, attempt)?;
    Ok(true)
}

/// Deletes the attempt whose row is `id` and whose ULID is `attempt`: its
/// rows and the record of its owner, in the caller's transaction. Its step,
/// when the attempt had begun its paths, is put back to `conflict_pending`,
/// so the conflict reads as one no attempt has begun to resolve, and
/// outside repair is accepted again (Cycle decision 18). The step holds
/// nothing else of the attempt: beginning its paths set only its phase.
fn delete_resolution_attempt(
    tx: &Transaction<'_>,
    id: i64,
    attempt: crate::repository::OperationId,
) -> Result<(), RepositoryError> {
    tx.execute(
        "UPDATE remote_integration_steps SET phase='conflict_pending'
          WHERE id=(SELECT integration_step_id FROM remote_resolution_attempts
                     WHERE id=?1 AND phase='paths_applying')
            AND phase='resolution_prepared'",
        [id],
    )
    .map_err(|_| recovery_required())?;
    for statement in [
        "DELETE FROM remote_resolution_ref_log_artifacts WHERE attempt_id=?1",
        "DELETE FROM remote_resolution_index_artifacts WHERE attempt_id=?1",
        "DELETE FROM remote_resolution_paths WHERE attempt_id=?1",
        "DELETE FROM remote_resolution_attempts WHERE id=?1",
    ] {
        tx.execute(statement, [id])
            .map_err(|_| recovery_required())?;
    }
    tx.execute(
        "DELETE FROM remote_resolution_owners WHERE attempt_ulid=?1",
        [attempt.to_string()],
    )
    .map_err(|_| recovery_required())?;
    Ok(())
}

/// Fixed-role manifest provenance. Images and signer authority are bound by the
/// private anchored manifest; signer bytes are derived from immutable candidate ODB.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ResolutionRefLogArtifact {
    pub device: u64,
    pub inode: u64,
    pub digest: [u8; 32],
}

pub(super) fn resolution_ref_log_artifact(
    connection: &Connection,
    record: &StoredRemoteOperation,
    attempt: crate::repository::OperationId,
    role: &str,
) -> Result<Option<ResolutionRefLogArtifact>, RepositoryError> {
    if !matches!(role, "baseline" | "transition") {
        return Err(recovery_required());
    }
    let (id, phase) = resolution_attempt_id(connection, record, attempt)?;
    let row = connection.query_row("SELECT device,inode,digest FROM remote_resolution_ref_log_artifacts WHERE attempt_id=?1 AND role=?2", params![id, role], |row| Ok((row.get::<_,i64>(0)?,row.get::<_,i64>(1)?,row.get::<_,Vec<u8>>(2)?))).optional().map_err(|_| recovery_required())?;
    row.map(|(device, inode, digest)| {
        if inode <= 0
            || !matches!(
                phase.as_str(),
                "paths_applying" | "candidate_prepared" | "applied"
            )
        {
            return Err(recovery_required());
        }
        let index = resolution_index_artifact(connection, record, attempt)?
            .ok_or_else(recovery_required)?;
        if role == "transition"
            && (resolution_candidate_for_attempt(connection, record, attempt)?.is_none()
                || resolution_ref_log_artifact(connection, record, attempt, "baseline")?.is_none()
                || index.phase == "intent")
        {
            return Err(recovery_required());
        }
        Ok(ResolutionRefLogArtifact {
            device: device.try_into().map_err(|_| recovery_required())?,
            inode: inode.try_into().map_err(|_| recovery_required())?,
            digest: digest.try_into().map_err(|_| recovery_required())?,
        })
    })
    .transpose()
}

pub(super) fn prepare_resolution_ref_log_artifact(
    tx: &Transaction<'_>,
    record: &StoredRemoteOperation,
    attempt: crate::repository::OperationId,
    role: &str,
    artifact: &ResolutionRefLogArtifact,
) -> Result<(), RepositoryError> {
    if let Some(existing) = resolution_ref_log_artifact(tx, record, attempt, role)? {
        return (existing == *artifact)
            .then_some(())
            .ok_or_else(recovery_required);
    }
    let (id, phase) = resolution_attempt_id(tx, record, attempt)?;
    let index = resolution_index_artifact(tx, record, attempt)?.ok_or_else(recovery_required)?;
    if index.ref_phase != "not_started"
        || index.phase != "published"
        || (role == "baseline" && phase != "paths_applying")
        || (role == "transition"
            && (phase != "candidate_prepared"
                || resolution_ref_log_artifact(tx, record, attempt, "baseline")?.is_none()))
        || !matches!(role, "baseline" | "transition")
    {
        return Err(recovery_required());
    }
    tx.execute("INSERT INTO remote_resolution_ref_log_artifacts(attempt_id,role,device,inode,digest) VALUES(?1,?2,?3,?4,?5)", params![id,role,i64::try_from(artifact.device).map_err(|_| recovery_required())?,i64::try_from(artifact.inode).map_err(|_| recovery_required())?,artifact.digest.as_slice()]).map_err(|_| recovery_required())?;
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ResolutionIndexArtifact {
    pub device: u64,
    pub inode: u64,
    pub sentinel_digest: [u8; 32],
    pub baseline_digest: [u8; 32],
    pub baseline_identity: (u64, u64),
    pub metadata: [Option<[u8; 32]>; 3],
    pub output: Option<(u64, u64, [u8; 32])>,
    pub ref_phase: String,
    pub phase: String,
}

pub(super) fn resolution_index_artifact(
    connection: &Connection,
    record: &StoredRemoteOperation,
    attempt: crate::repository::OperationId,
) -> Result<Option<ResolutionIndexArtifact>, RepositoryError> {
    let (id, attempt_phase) = resolution_attempt_id(connection, record, attempt)?;
    let row = connection.query_row("SELECT device,inode,sentinel_digest,baseline_digest,merge_head_digest,merge_msg_digest,merge_mode_digest,phase,output_device,output_inode,output_digest,baseline_device,baseline_inode,ref_phase FROM remote_resolution_index_artifacts WHERE attempt_id=?1", [id], |row| Ok((row.get::<_,i64>(0)?,row.get::<_,i64>(1)?,row.get::<_,Vec<u8>>(2)?,row.get::<_,Vec<u8>>(3)?,row.get::<_,Option<Vec<u8>>>(4)?,row.get::<_,Option<Vec<u8>>>(5)?,row.get::<_,Option<Vec<u8>>>(6)?,row.get::<_,String>(7)?,row.get::<_,Option<i64>>(8)?,row.get::<_,Option<i64>>(9)?,row.get::<_,Option<Vec<u8>>>(10)?,row.get::<_,i64>(11)?,row.get::<_,i64>(12)?,row.get::<_,String>(13)?))).optional().map_err(|_| recovery_required())?;
    row.map(
        |(
            device,
            inode,
            sentinel,
            baseline,
            head,
            msg,
            mode,
            phase,
            output_device,
            output_inode,
            output_digest,
            baseline_device,
            baseline_inode,
            ref_phase,
        )| {
            if !matches!(ref_phase.as_str(), "not_started" | "intent" | "observed") {
                return Err(recovery_required());
            }
            if (attempt_phase == "applied" && ref_phase != "observed")
                || (matches!(phase.as_str(), "release_intent" | "released")
                    && (attempt_phase != "applied"
                        || output_digest.is_none()
                        || ref_phase != "observed"))
            {
                return Err(recovery_required());
            }
            if inode <= 0
                || baseline_inode <= 0
                || !matches!(
                    phase.as_str(),
                    "intent" | "published" | "release_intent" | "released"
                )
            {
                return Err(recovery_required());
            }
            Ok(ResolutionIndexArtifact {
                device: device.try_into().map_err(|_| recovery_required())?,
                inode: inode.try_into().map_err(|_| recovery_required())?,
                sentinel_digest: sentinel.try_into().map_err(|_| recovery_required())?,
                baseline_digest: baseline.try_into().map_err(|_| recovery_required())?,
                baseline_identity: (
                    baseline_device
                        .try_into()
                        .map_err(|_| recovery_required())?,
                    baseline_inode.try_into().map_err(|_| recovery_required())?,
                ),
                metadata: [head, msg, mode]
                    .into_iter()
                    .map(|digest| {
                        digest
                            .map(|digest| digest.try_into().map_err(|_| recovery_required()))
                            .transpose()
                    })
                    .collect::<Result<Vec<_>, _>>()?
                    .try_into()
                    .map_err(|_| recovery_required())?,
                output: match (output_device, output_inode, output_digest) {
                    (None, None, None) => None,
                    (Some(device), Some(inode), Some(digest)) if inode > 0 => Some((
                        device.try_into().map_err(|_| recovery_required())?,
                        inode.try_into().map_err(|_| recovery_required())?,
                        digest.try_into().map_err(|_| recovery_required())?,
                    )),
                    _ => return Err(recovery_required()),
                },
                ref_phase,
                phase,
            })
        },
    )
    .transpose()
}

pub(super) fn prepare_resolution_index_artifact(
    tx: &Transaction<'_>,
    record: &StoredRemoteOperation,
    attempt: crate::repository::OperationId,
    artifact: &ResolutionIndexArtifact,
) -> Result<(), RepositoryError> {
    let (id, phase) = resolution_attempt_id(tx, record, attempt)?;
    if let Some(existing) = resolution_index_artifact(tx, record, attempt)? {
        let mut intended = artifact.clone();
        intended.phase = existing.phase.clone();
        intended.output = existing.output;
        intended.ref_phase = existing.ref_phase.clone();
        return (existing == intended)
            .then_some(())
            .ok_or_else(recovery_required);
    }
    if phase != "paths_applying"
        || artifact.phase != "intent"
        || artifact.ref_phase != "not_started"
    {
        return Err(recovery_required());
    }
    tx.execute("INSERT INTO remote_resolution_index_artifacts(attempt_id,device,inode,sentinel_digest,baseline_digest,baseline_device,baseline_inode,merge_head_digest,merge_msg_digest,merge_mode_digest,phase) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,'intent')", params![id,i64::try_from(artifact.device).map_err(|_| recovery_required())?,i64::try_from(artifact.inode).map_err(|_| recovery_required())?,artifact.sentinel_digest.as_slice(),artifact.baseline_digest.as_slice(),i64::try_from(artifact.baseline_identity.0).map_err(|_| recovery_required())?,i64::try_from(artifact.baseline_identity.1).map_err(|_| recovery_required())?,artifact.metadata[0].as_ref().map(|digest|digest.as_slice()),artifact.metadata[1].as_ref().map(|digest|digest.as_slice()),artifact.metadata[2].as_ref().map(|digest|digest.as_slice())]).map_err(|_| recovery_required())?;
    Ok(())
}

pub(super) fn prepare_resolution_index_output(
    tx: &Transaction<'_>,
    record: &StoredRemoteOperation,
    attempt: crate::repository::OperationId,
    output: (u64, u64, [u8; 32]),
) -> Result<(), RepositoryError> {
    let (id, phase) = resolution_attempt_id(tx, record, attempt)?;
    let artifact = resolution_index_artifact(tx, record, attempt)?.ok_or_else(recovery_required)?;
    if let Some(existing) = artifact.output {
        return (existing == output)
            .then_some(())
            .ok_or_else(recovery_required);
    }
    if phase != "candidate_prepared" || artifact.phase != "published" {
        return Err(recovery_required());
    }
    tx.execute("UPDATE remote_resolution_index_artifacts SET output_device=?2,output_inode=?3,output_digest=?4 WHERE attempt_id=?1", params![id,i64::try_from(output.0).map_err(|_| recovery_required())?,i64::try_from(output.1).map_err(|_| recovery_required())?,output.2.as_slice()]).map_err(|_| recovery_required())?;
    Ok(())
}

pub(super) fn advance_resolution_ref_effect(
    tx: &Transaction<'_>,
    record: &StoredRemoteOperation,
    attempt: crate::repository::OperationId,
    next: &str,
) -> Result<(), RepositoryError> {
    let (id, phase) = resolution_attempt_id(tx, record, attempt)?;
    let artifact = resolution_index_artifact(tx, record, attempt)?.ok_or_else(recovery_required)?;
    resolution_ref_log_artifact(tx, record, attempt, "transition")?
        .ok_or_else(recovery_required)?;
    if artifact.ref_phase == "observed" && next == "observed" {
        return Ok(());
    }
    if phase != "candidate_prepared"
        || artifact.phase != "published"
        || artifact.output.is_none()
        || !matches!(
            (artifact.ref_phase.as_str(), next),
            ("not_started", "intent")
                | ("intent", "intent")
                | ("intent", "observed")
                | ("not_started", "observed")
        )
    {
        return Err(recovery_required());
    }
    tx.execute(
        "UPDATE remote_resolution_index_artifacts SET ref_phase=?2 WHERE attempt_id=?1",
        params![id, next],
    )
    .map_err(|_| recovery_required())?;
    Ok(())
}

pub(super) fn advance_resolution_index_artifact(
    tx: &Transaction<'_>,
    record: &StoredRemoteOperation,
    attempt: crate::repository::OperationId,
    next: &str,
) -> Result<(), RepositoryError> {
    let (id, phase) = resolution_attempt_id(tx, record, attempt)?;
    let artifact = resolution_index_artifact(tx, record, attempt)?.ok_or_else(recovery_required)?;
    if matches!(next, "release_intent" | "released")
        && (phase != "applied" || artifact.output.is_none() || artifact.ref_phase != "observed")
    {
        return Err(recovery_required());
    }
    if artifact.phase == next {
        return Ok(());
    }
    if !matches!(
        (artifact.phase.as_str(), next),
        ("intent", "published") | ("published", "release_intent") | ("release_intent", "released")
    ) {
        return Err(recovery_required());
    }
    tx.execute(
        "UPDATE remote_resolution_index_artifacts SET phase=?2 WHERE attempt_id=?1",
        params![id, next],
    )
    .map_err(|_| recovery_required())?;
    Ok(())
}

pub(super) fn begin_resolution_path_effects(
    tx: &Transaction<'_>,
    record: &StoredRemoteOperation,
    attempt: crate::repository::OperationId,
) -> Result<(), RepositoryError> {
    let (attempt_id, phase) = resolution_attempt_id(tx, record, attempt)?;
    if phase == "prepared" {
        tx.execute(
            "UPDATE remote_resolution_attempts SET phase='paths_applying' WHERE id=?1",
            [attempt_id],
        )
        .map_err(|_| recovery_required())?;
        tx.execute("UPDATE remote_integration_steps SET phase='resolution_prepared' WHERE id=(SELECT integration_step_id FROM remote_resolution_attempts WHERE id=?1) AND phase='conflict_pending'", [attempt_id]).map_err(|_| recovery_required())?;
    } else if !matches!(
        phase.as_str(),
        "paths_applying" | "candidate_prepared" | "applied"
    ) {
        return Err(recovery_required());
    }
    Ok(())
}

pub(super) fn observe_resolution_path_effect(
    tx: &Transaction<'_>,
    record: &StoredRemoteOperation,
    attempt: crate::repository::OperationId,
    ordinal: u32,
) -> Result<(), RepositoryError> {
    let (attempt_id, phase) = resolution_attempt_id(tx, record, attempt)?;
    if matches!(phase.as_str(), "candidate_prepared" | "applied") {
        let applied: bool = tx
            .query_row(
                "SELECT applied FROM remote_resolution_paths WHERE attempt_id=?1 AND ordinal=?2",
                params![attempt_id, i64::from(ordinal)],
                |row| row.get(0),
            )
            .map_err(|_| recovery_required())?;
        return applied.then_some(()).ok_or_else(recovery_required);
    }
    if phase != "paths_applying" {
        return Err(recovery_required());
    }
    let changed = tx.execute("UPDATE remote_resolution_paths SET applied=1 WHERE attempt_id=?1 AND ordinal=?2 AND applied=0",params![attempt_id,i64::from(ordinal)]).map_err(|_| recovery_required())?;
    if changed == 0 {
        let applied: bool = tx
            .query_row(
                "SELECT applied FROM remote_resolution_paths WHERE attempt_id=?1 AND ordinal=?2",
                params![attempt_id, i64::from(ordinal)],
                |row| row.get(0),
            )
            .map_err(|_| recovery_required())?;
        if !applied {
            return Err(recovery_required());
        }
    }
    Ok(())
}

pub(super) fn prepare_resolution_candidate(
    tx: &Transaction<'_>,
    record: &StoredRemoteOperation,
    attempt: crate::repository::OperationId,
    candidate_oid: Oid,
) -> Result<(), RepositoryError> {
    let (attempt_id, phase) = resolution_attempt_id(tx, record, attempt)?;
    if phase == "candidate_prepared" {
        let existing: String = tx
            .query_row(
                "SELECT candidate_oid FROM remote_resolution_attempts WHERE id=?1",
                [attempt_id],
                |row| row.get(0),
            )
            .map_err(|_| recovery_required())?;
        return (Oid::from_str(&existing).map_err(|_| recovery_required())? == candidate_oid)
            .then_some(())
            .ok_or_else(recovery_required);
    }
    if phase != "paths_applying" {
        return Err(recovery_required());
    }
    let incomplete: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM remote_resolution_paths WHERE attempt_id=?1 AND applied=0)",[attempt_id],|row|row.get(0)).map_err(|_| recovery_required())?;
    if incomplete {
        return Err(recovery_required());
    }
    tx.execute("UPDATE remote_resolution_attempts SET phase='candidate_prepared',candidate_oid=?2 WHERE id=?1",params![attempt_id,candidate_oid.to_string()]).map_err(|_| recovery_required())?;
    tx.execute("UPDATE remote_integration_steps SET phase='commit_prepared',candidate_oid=?2 WHERE id=(SELECT integration_step_id FROM remote_resolution_attempts WHERE id=?1) AND phase='resolution_prepared'",params![attempt_id,candidate_oid.to_string()]).map_err(|_| recovery_required())?;
    Ok(())
}

pub(super) fn observe_resolution_checkpoint(
    tx: &Transaction<'_>,
    record: &StoredRemoteOperation,
    attempt: crate::repository::OperationId,
    checkpoint_oid: Oid,
    observed_tree_oid: Oid,
) -> Result<(), RepositoryError> {
    let (attempt_id, phase) = resolution_attempt_id(tx, record, attempt)?;
    if phase == "applied" {
        let checkpoint: String = tx
            .query_row(
                "SELECT checkpoint_oid FROM remote_resolution_attempts WHERE id=?1",
                [attempt_id],
                |row| row.get(0),
            )
            .map_err(|_| recovery_required())?;
        return (Oid::from_str(&checkpoint).map_err(|_| recovery_required())? == checkpoint_oid)
            .then_some(())
            .ok_or_else(recovery_required);
    }
    if phase != "candidate_prepared" {
        return Err(recovery_required());
    }
    let candidate: String = tx
        .query_row(
            "SELECT candidate_oid FROM remote_resolution_attempts WHERE id=?1",
            [attempt_id],
            |row| row.get(0),
        )
        .map_err(|_| recovery_required())?;
    if Oid::from_str(&candidate).map_err(|_| recovery_required())? != checkpoint_oid {
        return Err(recovery_required());
    }
    tx.execute(
        "UPDATE remote_resolution_attempts SET phase='applied',checkpoint_oid=?2 WHERE id=?1",
        params![attempt_id, checkpoint_oid.to_string()],
    )
    .map_err(|_| recovery_required())?;
    tx.execute("UPDATE remote_integration_steps SET phase='applied',result_oid=?2,observed_tree_oid=?3 WHERE id=(SELECT integration_step_id FROM remote_resolution_attempts WHERE id=?1) AND phase='commit_prepared'",params![attempt_id,checkpoint_oid.to_string(),observed_tree_oid.to_string()]).map_err(|_| recovery_required())?;
    // The checkpoint is in the context the synchronization resolved: an
    // item's, or the primary's.
    let repository_id: i64 = tx
        .query_row(
            "SELECT repository_id FROM remote_operation_records WHERE id=?1",
            [record.id],
            |row| row.get(0),
        )
        .map_err(|_| recovery_required())?;
    let resolved = match record.target.item() {
        Some((_, item_id)) => ContextKey::Item(item_id.clone()),
        None => ContextKey::Primary,
    };
    mark_registered_contexts_dirty(tx, repository_id, &[resolved])
        .map_err(|_| recovery_required())?;
    Ok(())
}

pub(super) fn begin_identity_confirmation_effect(
    tx: &Transaction<'_>,
    record: &StoredRemoteOperation,
    confirmation: crate::repository::OperationId,
) -> Result<(), RepositoryError> {
    let changed = tx.execute("UPDATE remote_identity_confirmations SET phase='applying' WHERE confirmation_ulid=?1 AND operation_record_id=?2 AND configuration_generation=?3 AND phase='prepared'",params![confirmation.to_string(),record.id,record.generation]).map_err(|_| recovery_required())?;
    if changed == 1 {
        return Ok(());
    }
    let phase: String = tx.query_row("SELECT phase FROM remote_identity_confirmations WHERE confirmation_ulid=?1 AND operation_record_id=?2",params![confirmation.to_string(),record.id],|row| row.get(0)).map_err(|_| recovery_required())?;
    if matches!(phase.as_str(), "applying" | "applied") {
        Ok(())
    } else {
        Err(recovery_required())
    }
}

pub(super) fn observe_identity_confirmation_effect(
    tx: &Transaction<'_>,
    record: &StoredRemoteOperation,
    confirmation: crate::repository::OperationId,
    applied_configuration_digest: [u8; 32],
) -> Result<(), RepositoryError> {
    let changed = tx.execute("UPDATE remote_identity_confirmations SET phase='applied',applied_configuration_digest=?4 WHERE confirmation_ulid=?1 AND operation_record_id=?2 AND configuration_generation=?3 AND phase='applying'",params![confirmation.to_string(),record.id,record.generation,applied_configuration_digest.as_slice()]).map_err(|_| recovery_required())?;
    if changed == 1 {
        return Ok(());
    }
    let phase: String = tx.query_row("SELECT phase FROM remote_identity_confirmations WHERE confirmation_ulid=?1 AND operation_record_id=?2",params![confirmation.to_string(),record.id],|row| row.get(0)).map_err(|_| recovery_required())?;
    if phase == "applied" {
        Ok(())
    } else {
        Err(recovery_required())
    }
}

/// Inserts a validated immutable audit envelope. Arbitration and transitions
/// belong to the controller; this helper does not acquire a Git mutation lock.
#[allow(dead_code)]
pub(in super::super) fn insert_operation(
    transaction: &Transaction<'_>,
    repository_id: i64,
    operation_id: crate::repository::OperationId,
    target: &RemoteOperationTarget,
    priority: RemoteOperationPriority,
    created_at: i64,
) -> Result<i64, RepositoryError> {
    insert_operation_with_kind(
        transaction,
        repository_id,
        operation_id,
        target,
        priority,
        (target.action() == RemoteOperationAction::Poll).then_some(PollKind::Observe),
        false,
        created_at,
    )
}

/// `insert_operation`, with the row's poll kind and its mode: `pull_only`
/// is stored here, in the INSERT, and a trigger refuses any later change
/// (R-11).
#[allow(clippy::too_many_arguments)]
pub(super) fn insert_operation_with_kind(
    transaction: &Transaction<'_>,
    repository_id: i64,
    operation_id: crate::repository::OperationId,
    target: &RemoteOperationTarget,
    priority: RemoteOperationPriority,
    poll_kind: Option<PollKind>,
    pull_only: bool,
    created_at: i64,
) -> Result<i64, RepositoryError> {
    read_snapshot(transaction, repository_id)?;
    let policy = read_policy(transaction, repository_id)?;
    let plan = policy.plan.as_ref().ok_or_else(recovery_required)?;
    if created_at < 0
        || target.remote_name() != plan.remote_name()
        || target.primary_ref() != plan.primary()
    {
        return Err(recovery_required());
    }
    let action = match target.action() {
        RemoteOperationAction::Poll => "poll",
        RemoteOperationAction::SynchronizeContext => "synchronize_context",
        RemoteOperationAction::SynchronizePrimary => "synchronize_primary",
        RemoteOperationAction::Promote => "promote",
        RemoteOperationAction::Close => "close",
    };
    let priority = match priority {
        RemoteOperationPriority::Poll => "poll",
        RemoteOperationPriority::Manual => "manual",
    };
    let poll_kind = poll_kind.map(|kind| match kind {
        PollKind::Observe => "observe",
        PollKind::Update => "update",
    });
    transaction.execute("INSERT INTO remote_operation_records(repository_id,operation_ulid,configuration_generation,remote_name,primary_branch,primary_ref,primary_tracking_ref,context_ref,context_tracking_ref,kind,item_id,local_branch,action,priority,phase,created_at,updated_at,poll_kind,pull_only) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,'reserved',?15,?15,?16,?17)",params![repository_id,operation_id.to_string(),policy.generation,target.remote_name(),plan.primary_branch(),target.primary_ref().remote_ref(),target.primary_ref().tracking_ref(),target.context_ref().map(RemoteRefTarget::remote_ref),target.context_ref().map(RemoteRefTarget::tracking_ref),target.item().map(|(kind,_)|match kind {AuthoringKind::Document=>"document",AuthoringKind::Ticket=>"ticket"}),target.item().map(|(_,id)|id.to_string()),target.local_branch(),action,priority,created_at,poll_kind,i64::from(pull_only)]).map_err(|_| recovery_required())?;
    let record_id = transaction.last_insert_rowid();
    if matches!(
        target.action(),
        RemoteOperationAction::SynchronizePrimary | RemoteOperationAction::SynchronizeContext
    ) {
        transaction.execute("INSERT INTO remote_integration_windows(operation_record_id,number,configuration_generation,owner_epoch,kind) VALUES(?1,0,?2,0,'legacy')", params![record_id, policy.generation]).map_err(|_| recovery_required())?;
    }
    Ok(record_id)
}

/// Whether the row `record_id` is pull-only, as its INSERT stored it.
pub(super) fn read_pull_only(
    connection: &Connection,
    record_id: i64,
) -> Result<bool, RepositoryError> {
    match connection
        .query_row(
            "SELECT pull_only FROM remote_operation_records WHERE id=?1",
            [record_id],
            |row| row.get::<_, i64>(0),
        )
        .map_err(|_| recovery_required())?
    {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(recovery_required()),
    }
}

struct StoredPolicy {
    polling: RemotePollingConfiguration,
    history_unknown: bool,
    generation: i64,
    plan: Option<RemoteRefPlan>,
    latest_outcome: Option<RemoteOutcomeCategory>,
    latest_attempt_at: Option<OffsetDateTime>,
    next_eligible_at: Option<OffsetDateTime>,
}

fn read_policy(
    connection: &Connection,
    repository_id: i64,
) -> Result<StoredPolicy, RepositoryError> {
    let values = connection.query_row("SELECT enabled,paused,interval_seconds,automatic_backoff_seconds,recovery_suspended,history_unknown,configuration_generation,remote_name,primary_branch,latest_outcome,endpoint_digest,latest_attempt_at,next_eligible_at FROM remote_polling_state WHERE repository_id=?1", [repository_id], |row| {
        Ok((row.get::<_,i64>(0)?,row.get::<_,i64>(1)?,row.get::<_,i64>(2)?,row.get::<_,Option<i64>>(3)?,row.get::<_,i64>(4)?,row.get::<_,i64>(5)?,row.get::<_,i64>(6)?,row.get::<_,Option<String>>(7)?,row.get::<_,Option<String>>(8)?,row.get::<_,Option<String>>(9)?,row.get::<_,Option<Vec<u8>>>(10)?,row.get::<_,Option<i64>>(11)?,row.get::<_,Option<i64>>(12)?))
    }).map_err(|_| recovery_required())?;
    let (
        enabled,
        paused,
        interval,
        backoff,
        suspended,
        unknown,
        generation,
        remote,
        primary,
        latest,
        endpoint_digest,
        latest_attempt,
        next,
    ) = values;
    if generation < 0
        || endpoint_digest
            .as_ref()
            .is_some_and(|digest| digest.len() != 32)
    {
        return Err(recovery_required());
    }
    let plan = match (remote, primary) {
        (None, None) => None,
        (Some(remote), Some(primary)) => Some(
            RemoteRefPlan::from_configuration(&remote, &primary)
                .map_err(|_| recovery_required())?,
        ),
        _ => return Err(recovery_required()),
    };
    Ok(StoredPolicy {
        polling: RemotePollingConfiguration::new(
            flag(enabled)?,
            flag(paused)?,
            PollingInterval::from_seconds(interval.try_into().map_err(|_| recovery_required())?)
                .map_err(|_| recovery_required())?,
            backoff
                .map(|seconds| {
                    AutomaticBackoff::from_seconds(
                        seconds.try_into().map_err(|_| recovery_required())?,
                    )
                    .map_err(|_| recovery_required())
                })
                .transpose()?,
            flag(suspended)?,
        ),
        history_unknown: flag(unknown)?,
        generation,
        plan,
        latest_outcome: latest.as_deref().map(outcome).transpose()?,
        latest_attempt_at: poll_time(latest_attempt)?,
        next_eligible_at: poll_time(next)?,
    })
}

/// Exhaustive integrity audit at service initialization, after migration has
/// committed. Retained history is checked in a read transaction, never in an
/// ordinary state transition's immediate write transaction.
pub(in super::super) fn audit_registry(connection: &mut Connection) -> Result<(), RepositoryError> {
    let transaction = connection
        .transaction_with_behavior(rusqlite::TransactionBehavior::Deferred)
        .map_err(|_| recovery_required())?;
    validate_merge_evidence_schema(&transaction)?;
    crate::repository::promotion::record::audit(&transaction)?;
    crate::repository::closure::record::audit(&transaction)?;
    audit_poll_materializations(&transaction)?;
    validate_poll_disposition_schema(&transaction)?;
    validate_poll_time_columns(&transaction)?;
    validate_schema_object(
        &transaction,
        "TABLE",
        "retired_contexts",
        RETIRED_CONTEXT_SCHEMA,
    )?;
    let times=transaction.prepare("SELECT poll_completed_at,poll_next_eligible_at,action,poll_kind,phase,EXISTS(SELECT 1 FROM remote_poll_dispositions d WHERE d.repository_id=o.repository_id AND d.operation_ulid=o.operation_ulid) FROM remote_operation_records o").and_then(|mut q|q.query_map([],|r|Ok((r.get::<_,Option<i64>>(0)?,r.get::<_,Option<i64>>(1)?,r.get::<_,String>(2)?,r.get::<_,Option<String>>(3)?,r.get::<_,String>(4)?,r.get::<_,bool>(5)?)))?.collect::<Result<Vec<_>,_>>()).map_err(|_|recovery_required())?;
    for (at, next, action, kind, phase, latest) in times {
        poll_time(at)?;
        poll_time(next)?;
        if (at.is_some() || next.is_some())
            && (action != "poll" || kind.as_deref() != Some("update"))
        {
            return Err(recovery_required());
        }
        if kind.as_deref() == Some("update")
            && at.is_none()
            && (matches!(phase.as_str(), "completed" | "cancelled" | "failed")
                || phase == "interrupted" && latest)
        {
            return Err(recovery_required());
        }
    }
    for table in [
        "remote_resolution_ref_log_artifacts",
        "remote_resolution_index_artifacts",
        "remote_polling_state",
        "remote_observation_batches",
        "remote_ref_observations",
        "remote_context_states",
        "retired_contexts",
        "remote_operation_records",
        "remote_poll_materializations",
        "remote_poll_dispositions",
        "remote_integration_steps",
        "remote_integration_windows",
        "remote_identity_confirmations",
        "remote_resolution_attempts",
        "remote_resolution_paths",
        "remote_publication_attempts",
        "remote_integration_merge_metadata",
    ] {
        if transaction
            .prepare(&format!("PRAGMA foreign_key_check({table})"))
            .and_then(|mut statement| statement.exists([]))
            .map_err(|_| recovery_required())?
        {
            return Err(recovery_required());
        }
    }
    let repository_ids = transaction
        .prepare("SELECT id FROM repositories ORDER BY id")
        .and_then(|mut statement| {
            statement
                .query_map([], |row| row.get::<_, i64>(0))?
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(|_| recovery_required())?;
    for repository_id in repository_ids {
        read_snapshot_rows(&transaction, repository_id, true)?;
    }
    transaction.rollback().map_err(|_| recovery_required())
}

/// Routine reconstruction is bounded by current refs, context evidence and
/// active operations, independent of the number of completed poll attempts.
pub(in super::super) fn read_snapshot(
    connection: &Connection,
    repository_id: i64,
) -> Result<RemoteSnapshot, RepositoryError> {
    read_snapshot_rows(connection, repository_id, false)
}

fn read_snapshot_rows(
    connection: &Connection,
    repository_id: i64,
    audit_history: bool,
) -> Result<RemoteSnapshot, RepositoryError> {
    let policy = read_policy(connection, repository_id)?;
    if audit_history {
        read_operations(connection, repository_id)?;
    } else {
        read_operation_rows(connection, repository_id, true)?;
    }
    let mut snapshot = RemoteSnapshot::new(
        policy.polling,
        policy.latest_outcome,
        Vec::new(),
        Vec::new(),
    );
    snapshot.history_unknown = policy.history_unknown;
    snapshot.polling.retired_contexts = read_retired_contexts(connection, repository_id)?;
    snapshot.latest_attempt_at = policy.latest_attempt_at;
    snapshot.next_eligible_at = policy.next_eligible_at;
    snapshot.polling.dispositions = read_poll_dispositions(connection, repository_id)?;
    let query = if audit_history {
        "SELECT id,remote_name,primary_branch,configuration_generation,observed_at,is_current FROM remote_observation_batches WHERE repository_id=?1 ORDER BY id"
    } else {
        "SELECT id,remote_name,primary_branch,configuration_generation,observed_at,is_current FROM remote_observation_batches WHERE repository_id=?1 AND is_current=1 ORDER BY id"
    };
    let batches = connection
        .prepare(query)
        .and_then(|mut statement| {
            statement
                .query_map([repository_id], |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, i64>(3)?,
                        row.get::<_, i64>(4)?,
                        row.get::<_, i64>(5)?,
                    ))
                })?
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(|_| recovery_required())?;
    let mut current_count = 0;
    for (batch_id, remote, primary, generation, observed_at, current) in batches {
        let plan = RemoteRefPlan::from_configuration(&remote, &primary)
            .map_err(|_| recovery_required())?;
        if observed_at < 0 {
            return Err(recovery_required());
        }
        let current = flag(current)?;
        // While the plan is unavailable, a current batch carried by the fence
        // is dormant: validated, but not exposed until a plan returns.
        let dormant = current && policy.plan.is_none() && generation == policy.generation;
        if !dormant && (generation != policy.generation || policy.plan.as_ref() != Some(&plan)) {
            // Only an exact window-bound historical pass may outlive the
            // configuration that selected it. The ordinary snapshot never
            // selects these rows; startup still audits their complete contents.
            let historical_pass: bool = if audit_history && !current {
                connection.query_row(
                    "SELECT EXISTS(SELECT 1 FROM remote_integration_windows window_pass JOIN remote_operation_records operation ON operation.id=window_pass.operation_record_id WHERE window_pass.observation_batch_id=?1 AND window_pass.kind='pinned' AND window_pass.configuration_generation=?2 AND operation.configuration_generation=?2 AND operation.repository_id=?3 AND operation.remote_name=?4 AND operation.primary_branch=?5)",
                    params![batch_id, generation, repository_id, plan.remote_name(), plan.primary_branch()],
                    |row| row.get(0),
                ).map_err(|_| recovery_required())?
            } else {
                false
            };
            let retirement_pass = audit_history && !current
                && super::super::recovery::has_table(connection, "retirement_observation_pins").map_err(|_| recovery_required())?
                && connection.query_row("SELECT EXISTS(SELECT 1 FROM retirement_observation_pins pin JOIN retirement_advertisement_provenance p ON p.id=pin.provenance_id
                  WHERE pin.repository_id=?1 AND pin.observation_batch_id=?2 AND p.repository_id=?1 AND p.observation_batch_id=?2
                    AND p.configuration_generation=?3 AND p.remote_name=?4 AND p.primary_branch=?5 AND p.observed_at=?6)",
                  params![repository_id,batch_id,generation,remote,primary,observed_at], |r| r.get::<_, bool>(0)).map_err(|_| recovery_required())?;
            if !historical_pass && !retirement_pass {
                return Err(recovery_required());
            }
        }
        current_count += usize::from(current);
        if current_count > 1 {
            return Err(recovery_required());
        }
        snapshot.has_current_batch |= current && !dormant;
        let rows = connection.prepare("SELECT ordinal,remote_ref,tracking_ref,classification,advertised_oid,tracking_oid FROM remote_ref_observations WHERE batch_id=?1 ORDER BY ordinal")
            .and_then(|mut statement| statement.query_map([batch_id],|row| Ok((row.get::<_,i64>(0)?,row.get::<_,Option<String>>(1)?,row.get::<_,Option<String>>(2)?,row.get::<_,String>(3)?,row.get::<_,String>(4)?,row.get::<_,Option<String>>(5)?)))?.collect::<Result<Vec<_>,_>>()).map_err(|_| recovery_required())?;
        for (ordinal, remote_ref, tracking_ref, classification, advertised, tracking) in rows {
            if ordinal < 0 {
                return Err(recovery_required());
            }
            let advertised_oid = oid(Some(advertised))?.ok_or_else(recovery_required)?;
            let tracking_oid = oid(tracking)?;
            let observation = match (remote_ref, tracking_ref, classification.as_str()) {
                (None, None, "malformed") => RemoteRefObservation {
                    target: None,
                    advertised_oid,
                    tracking_oid,
                    classification: RemoteRefClassification::MalformedContext,
                },
                (Some(remote_ref), Some(tracking_ref), classification) => {
                    let observation = RemoteRefObservation::from_advertisement(
                        &plan,
                        &remote_ref,
                        advertised_oid,
                        tracking_oid,
                    )
                    .ok_or_else(recovery_required)?;
                    let expected_class = match observation.classification {
                        RemoteRefClassification::Primary => "primary",
                        RemoteRefClassification::RecognizedContext { .. } => "context",
                        // Malformed names are never persisted: only their fixed classification and OIDs.
                        RemoteRefClassification::MalformedContext => {
                            return Err(recovery_required());
                        }
                    };
                    if expected_class != classification
                        || observation.tracking_ref() != Some(tracking_ref.as_str())
                    {
                        return Err(recovery_required());
                    }
                    observation
                }
                _ => return Err(recovery_required()),
            };
            if current && !dormant {
                if observation.classification == RemoteRefClassification::MalformedContext {
                    snapshot.contexts.push(RemoteContextSnapshot::new(
                        None,
                        None,
                        None,
                        Some(advertised_oid),
                        tracking_oid,
                        RemotePublicationEvidence::HistoryUnknown,
                        RemoteContextState::Malformed,
                    ));
                }
                snapshot.observations.push(observation);
            }
        }
    }
    let mut current_contexts: std::collections::HashMap<_, _> = snapshot
        .observations
        .iter()
        .filter(|observation| {
            matches!(
                observation.classification,
                RemoteRefClassification::RecognizedContext { .. }
            )
        })
        .map(|observation| {
            (
                observation.remote_ref().expect("validated context target"),
                observation,
            )
        })
        .collect();
    let contexts = connection.prepare("SELECT remote_ref,tracking_ref,kind,item_id,last_advertised_oid,tracking_oid,publication_evidence,state,observed_at FROM remote_context_states WHERE repository_id=?1 ORDER BY remote_ref")
        .and_then(|mut statement| statement.query_map([repository_id],|row| Ok((row.get::<_,String>(0)?,row.get::<_,String>(1)?,row.get::<_,String>(2)?,row.get::<_,String>(3)?,row.get::<_,Option<String>>(4)?,row.get::<_,Option<String>>(5)?,row.get::<_,String>(6)?,row.get::<_,String>(7)?,row.get::<_,i64>(8)?)))?.collect::<Result<Vec<_>,_>>()).map_err(|_| recovery_required())?;
    for (remote_ref, tracking_ref, kind, id, advertised, tracking, evidence, state, observed_at) in
        contexts
    {
        let kind = match kind.as_str() {
            "document" => AuthoringKind::Document,
            "ticket" => AuthoringKind::Ticket,
            _ => return Err(recovery_required()),
        };
        let id: ItemId = id.parse().map_err(|_| recovery_required())?;
        if observed_at < 0 {
            return Err(recovery_required());
        }
        // Rows kept across an unavailable plan stay dormant until it returns:
        // parsed and checked below, but not compared against refs or batches.
        let target = policy.plan.as_ref().map(|plan| plan.context(kind, &id));
        if target.as_ref().is_some_and(|target| {
            target.remote_ref() != remote_ref || target.tracking_ref() != tracking_ref
        }) {
            return Err(recovery_required());
        }
        let evidence = match evidence.as_str() {
            "never_published" => RemotePublicationEvidence::NeverPublished,
            "observed_published" => RemotePublicationEvidence::ObservedPublished,
            "history_unknown" => RemotePublicationEvidence::HistoryUnknown,
            _ => return Err(recovery_required()),
        };
        let state = match state.as_str() {
            "observed" => RemoteContextState::Observed,
            "unmaterialized" => RemoteContextState::Unmaterialized,
            "malformed" => RemoteContextState::Malformed,
            "remotely_deleted" => RemoteContextState::RemotelyDeleted,
            "history_unknown" => RemoteContextState::HistoryUnknown,
            _ => return Err(recovery_required()),
        };
        let advertised = oid(advertised)?;
        if (state != RemoteContextState::HistoryUnknown)
            != (evidence == RemotePublicationEvidence::ObservedPublished)
            || (evidence == RemotePublicationEvidence::ObservedPublished) != advertised.is_some()
        {
            return Err(recovery_required());
        }
        let tracking = oid(tracking)?;
        let Some(target) = target else {
            continue;
        };
        match current_contexts.remove(remote_ref.as_str()) {
            Some(observation)
                if matches!(
                    state,
                    RemoteContextState::Observed
                        | RemoteContextState::Unmaterialized
                        | RemoteContextState::Malformed
                ) && evidence == RemotePublicationEvidence::ObservedPublished
                    && advertised == Some(observation.advertised_oid)
                    && tracking == observation.tracking_oid => {}
            None if matches!(
                state,
                RemoteContextState::RemotelyDeleted | RemoteContextState::HistoryUnknown
            ) => {}
            _ => return Err(recovery_required()),
        }
        snapshot.contexts.push(RemoteContextSnapshot::new(
            Some(target),
            Some(kind),
            Some(id),
            advertised,
            tracking,
            evidence,
            state,
        ));
    }
    if !current_contexts.is_empty() {
        return Err(recovery_required());
    }
    // Local discovery has its own validation and recovery contract. Startup's
    // remote audit must not reinterpret unrelated local-cache corruption.
    if audit_history {
        attach_verified_publications(
            connection,
            repository_id,
            policy.plan.as_ref(),
            policy.generation,
            &mut snapshot,
        )?;
        attach_context_dispositions(&mut snapshot);
        return Ok(snapshot);
    }
    let local_contexts = connection.prepare("SELECT branch,item_id FROM contexts WHERE repository_id=?1 AND kind='active' ORDER BY branch")
        .and_then(|mut statement| statement.query_map([repository_id],|row| Ok((row.get::<_,String>(0)?,row.get::<_,String>(1)?)))?.collect::<Result<Vec<_>,_>>()).map_err(|_| recovery_required())?;
    for (branch, id) in local_contexts {
        let (kind, item_id) =
            crate::repository::stored_authoring_branch(&branch).ok_or_else(recovery_required)?;
        if item_id.to_string() != id {
            return Err(recovery_required());
        }
        if let Some(context) = snapshot.contexts.iter_mut().find(|context| {
            context.kind == Some(kind) && context.item_id.as_ref() == Some(&item_id)
        }) {
            if context.state == RemoteContextState::Unmaterialized {
                context.state = RemoteContextState::Observed;
            }
            continue;
        }
        let target = policy
            .plan
            .as_ref()
            .map(|plan| plan.context(kind, &item_id));
        let evidence = snapshot.fetch_publication_evidence_for(kind, &item_id);
        snapshot.contexts.push(RemoteContextSnapshot::new(
            target,
            Some(kind),
            Some(item_id),
            None,
            None,
            evidence,
            RemoteContextState::HistoryUnknown,
        ));
    }
    attach_verified_publications(
        connection,
        repository_id,
        policy.plan.as_ref(),
        policy.generation,
        &mut snapshot,
    )?;
    attach_context_dispositions(&mut snapshot);
    Ok(snapshot)
}

/// Qualified immutable Push journals can prove publication even while a distinct
/// Fetch endpoint has never advertised the context. No Fetch row/ref is invented.
/// Decode/audit only the newest proof per identity, using the context-only index
/// so completed poll history is never traversed for this projection.
fn attach_verified_publications(
    db: &Connection,
    id: i64,
    plan: Option<&RemoteRefPlan>,
    generation: i64,
    snapshot: &mut RemoteSnapshot,
) -> Result<(), RepositoryError> {
    let Some(plan) = plan else {
        return Ok(());
    };
    let mut proven = Vec::new();
    for context in &snapshot.contexts {
        let (Some(kind), Some(item)) = (context.kind, context.item_id.as_ref()) else {
            continue;
        };
        if context.publication_evidence == RemotePublicationEvidence::ObservedPublished
            || snapshot
                .polling
                .retired_contexts
                .iter()
                .any(|(k, i)| *k == kind && i == item)
        {
            continue;
        }
        // Only identities already visible in current Fetch/local projections
        // need a Push overlay. Never audit unrelated completed history on read.
        let operation:Option<String>=db.query_row("SELECT operation_ulid FROM remote_operation_records operation WHERE operation.repository_id=?1 AND operation.configuration_generation=?2 AND operation.action='synchronize_context' AND operation.kind=?3 AND operation.item_id=?4 AND operation.remote_name=?5 AND operation.primary_branch=?6 AND (operation.authoritative_kind IS NOT NULL OR (operation.sync_checkpoint='push_verified' AND operation.push_oid IS NOT NULL AND operation.push_oid=operation.push_advertised_oid) OR (SELECT phase FROM remote_publication_attempts attempt WHERE attempt.operation_record_id=operation.id ORDER BY number DESC LIMIT 1)='verified') ORDER BY operation.id DESC LIMIT 1",
            params![id,generation,crate::repository::authoring_kind_segment(&kind),item.to_string(),plan.remote_name(),plan.primary_branch()],|r|r.get(0)).optional().map_err(|_|recovery_required())?;
        let Some(operation) = operation else {
            continue;
        };
        let op =
            crate::repository::OperationId::parse(&operation).map_err(|_| recovery_required())?;
        let record = read_operation(db, id, op)?.ok_or_else(recovery_required)?;
        let Some((kind, item)) = record.target.item() else {
            return Err(recovery_required());
        };
        let expected = RemoteOperationTarget::for_context(
            plan,
            RemoteOperationAction::SynchronizeContext,
            kind,
            item.clone(),
        )
        .map_err(|_| recovery_required())?;
        let attempt = latest_publication_attempt(db, &record)?;
        let verified = record.authority.is_some()
            || (record.sync_checkpoint == Some(SynchronizationCheckpoint::PushVerified)
                && record.sync_evidence.push_oid.is_some()
                && record.sync_evidence.push_oid == record.sync_evidence.push_advertised_oid)
            || attempt.is_some_and(|a| a.phase == PublicationPhase::Verified);
        if record.generation != generation || record.target != expected || !verified {
            return Err(recovery_required());
        }
        proven.push((kind, item.clone()));
    }
    if !proven.is_empty() {
        snapshot.polling.fetch_evidence = Some(
            snapshot
                .contexts
                .iter()
                .filter_map(|c| Some((c.kind?, c.item_id.clone()?, c.publication_evidence)))
                .collect(),
        );
        for context in &mut snapshot.contexts {
            if proven
                .iter()
                .any(|(k, item)| context.kind == Some(*k) && context.item_id.as_ref() == Some(item))
            {
                context.publication_evidence = RemotePublicationEvidence::ObservedPublished;
            }
        }
        snapshot.polling.verified_publications = proven;
    }
    Ok(())
}

fn attach_context_dispositions(snapshot: &mut RemoteSnapshot) {
    for context in &mut snapshot.contexts {
        context.latest_disposition = snapshot
            .polling
            .dispositions
            .iter()
            .find(|row| {
                row.target == context.target
                    && (row.target.is_some()
                        || row.disposition == super::poll::PollDisposition::Malformed)
            })
            .map(|row| row.disposition);
    }
}

impl crate::repository::RepositoryService {
    /// Explicitly release cache-recovery suspension. Durable pause, polling
    /// policy and unknown publication history remain independent.
    pub fn resume_remote_polling_after_recovery(&self, root: &Path) -> Result<(), RepositoryError> {
        with_transaction(self, root, |transaction, id| {
            read_snapshot(transaction, id)?;
            transaction
                .execute(
                    "UPDATE remote_polling_state SET recovery_suspended=0 WHERE repository_id=?1",
                    [id],
                )
                .map_err(|_| recovery_required())?;
            Ok(())
        })
    }

    pub fn remote_snapshot(&self, root: &Path) -> Result<RemoteSnapshot, RepositoryError> {
        self.repository_snapshot(root)
            .map(|snapshot| snapshot.remote)
    }

    /// Writes all three fields, whatever was read of them and whenever. Only
    /// tests call this: a policy verb goes through `update_remote_polling`.
    pub fn set_remote_polling(
        &self,
        root: &Path,
        enabled: bool,
        paused: bool,
        interval: PollingInterval,
    ) -> Result<(), RepositoryError> {
        with_transaction(self, root, |transaction, id| {
            read_snapshot(transaction, id)?;
            transaction.execute("UPDATE remote_polling_state SET enabled=?2,paused=?3,interval_seconds=?4 WHERE repository_id=?1",
                params![id,enabled,paused,interval.duration().as_secs()]).map_err(|_| recovery_required())?;
            Ok(())
        })
    }
}

/// What a polling policy verb changes. Each names only what it writes, so a
/// verb can't overwrite a field another caller changed since it last read one.
#[derive(Clone, Copy, Debug)]
pub(crate) enum PollingChange {
    /// The interval, and not the stored due time.
    Interval(PollingInterval),
    /// The pause.
    Pause,
    /// The pause and the stored deadline, so an eligible poll is due. The
    /// suspension, `enabled` and the backoff value stay.
    Resume,
}

/// The policy as an `update_remote_polling` left it.
#[derive(Clone, Debug)]
pub(crate) struct PollingUpdate {
    /// False when the policy was already so, and nothing was written.
    pub(crate) changed: bool,
    pub(crate) polling: RemotePollingConfiguration,
    pub(crate) next_eligible_at: Option<OffsetDateTime>,
}

/// Applies `change` to the policy of the registration whose root is
/// `root_path`, in the caller's transaction, so the request's record commits
/// with it or not at all. Whether it is already so is read in the
/// same transaction. Unlike `set_remote_polling`, it writes no other field.
pub(in super::super) fn update_remote_polling(
    transaction: &Transaction<'_>,
    root_path: &str,
    change: PollingChange,
) -> Result<PollingUpdate, RepositoryError> {
    let id: i64 = transaction
        .query_row(
            "SELECT id FROM repositories WHERE root_path=?1",
            [root_path],
            |row| row.get(0),
        )
        .optional()
        .map_err(|_| recovery_required())?
        .ok_or_else(|| {
            RepositoryError::new(
                RepositoryOperation::RepositorySnapshot,
                None,
                RepositoryErrorKind::RepositoryNotRegistered,
                "the repository is not registered",
            )
        })?;
    let before = read_policy(transaction, id)?.polling;
    let written = match change {
        PollingChange::Interval(interval) if before.interval() != interval.duration() => {
            transaction.execute(
                "UPDATE remote_polling_state SET interval_seconds=?2 WHERE repository_id=?1",
                params![id, interval.duration().as_secs()],
            )
        }
        PollingChange::Pause if !before.paused() => transaction.execute(
            "UPDATE remote_polling_state SET paused=1 WHERE repository_id=?1",
            [id],
        ),
        PollingChange::Resume if before.paused() => transaction.execute(
            "UPDATE remote_polling_state SET paused=0,next_eligible_at=NULL WHERE repository_id=?1",
            [id],
        ),
        PollingChange::Interval(_) | PollingChange::Pause | PollingChange::Resume => Ok(0),
    }
    .map_err(|_| recovery_required())?;
    let after = read_policy(transaction, id)?;
    Ok(PollingUpdate {
        changed: written != 0,
        polling: after.polling,
        next_eligible_at: after.next_eligible_at,
    })
}

#[cfg(test)]
thread_local! {
    /// The roots whose registry cache lock a test holds for this thread's
    /// transactions (`hold_registry_for_testing`).
    static HELD_REGISTRIES: std::cell::RefCell<std::collections::BTreeSet<std::path::PathBuf>> =
        const { std::cell::RefCell::new(std::collections::BTreeSet::new()) };
}

/// Holds (`held`) or lets go of the registry cache lock of `root` for this
/// thread's `with_transaction` calls: while held, each answers as
/// `cache_read_guard` does once its wait for a writer that holds the lock is
/// spent, `RepositoryBusy` naming no operation. Reads that are not
/// transactions of a remote operation, as a waiting call's look at who is at
/// work, are not held.
#[cfg(test)]
pub(in super::super) fn hold_registry_for_testing(root: &Path, held: bool) {
    let root = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_owned());
    HELD_REGISTRIES.with(|roots| {
        if held {
            roots.borrow_mut().insert(root);
        } else {
            roots.borrow_mut().remove(&root);
        }
    });
}

/// Lets go of every registry cache lock this thread's test holds.
#[cfg(test)]
pub(in super::super) fn release_registries_for_testing() {
    HELD_REGISTRIES.with(|roots| roots.borrow_mut().clear());
}

/// A short cache-recovery-guarded transaction, never held across Git or network
/// work. The registry is an observation cache, not a repository mutation lock.
pub(in super::super) fn with_transaction<T>(
    service: &crate::repository::RepositoryService,
    root: &Path,
    update: impl FnOnce(&Transaction<'_>, i64) -> Result<T, RepositoryError>,
) -> Result<T, RepositoryError> {
    use crate::repository::{cache_read_guard, open_registry, registry_root_key};
    let operation = RepositoryOperation::RepositorySnapshot;
    service.require_index_available(operation, Some(root))?;
    let root = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_owned());
    #[cfg(test)]
    if HELD_REGISTRIES.with(|roots| roots.borrow().contains(&root)) {
        return Err(RepositoryError::new(
            operation,
            Some(root),
            RepositoryErrorKind::RepositoryBusy,
            "another repository operation is in progress",
        ));
    }
    let _guard = cache_read_guard(&service.registry_path, &root, operation)?;
    let mut connection =
        open_registry(&service.registry_path, &mut |_| {}).map_err(|_| recovery_required())?;
    let transaction = connection
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(|_| recovery_required())?;
    let id = transaction
        .query_row(
            "SELECT id FROM repositories WHERE root_path=?1",
            [registry_root_key(&root, operation)?],
            |row| row.get(0),
        )
        .optional()
        .map_err(|_| recovery_required())?
        .ok_or_else(|| {
            RepositoryError::new(
                operation,
                None,
                RepositoryErrorKind::RepositoryNotRegistered,
                "the repository is not registered",
            )
        })?;
    let result = update(&transaction, id)?;
    transaction.commit().map_err(|_| recovery_required())?;
    Ok(result)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteObservationOutcome {
    category: RemoteOutcomeCategory,
    snapshot: RemoteSnapshot,
}

impl RemoteObservationOutcome {
    #[allow(dead_code)]
    pub(crate) fn new(category: RemoteOutcomeCategory, snapshot: RemoteSnapshot) -> Self {
        Self { category, snapshot }
    }

    pub fn category(&self) -> RemoteOutcomeCategory {
        self.category
    }

    pub fn snapshot(&self) -> &RemoteSnapshot {
        &self.snapshot
    }
}

/// What a registration holds of polling, as the preview of a remote's
/// removal reads it: the policy, and the remote polling observes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PollingPolicy {
    pub(crate) enabled: bool,
    pub(crate) paused: bool,
    pub(crate) interval_seconds: i64,
    /// The remote the polling state names, which is the publication
    /// remote as the index last saw the configuration. `None` when it
    /// names none.
    pub(crate) remote_name: Option<String>,
}

/// The polling policy of the registration whose root is `root_path`.
/// `None` when no registration has that root, or it has no polling row.
/// Only these four values are read.
pub(in super::super) fn select_polling_policy(
    connection: &Connection,
    root_path: &str,
) -> rusqlite::Result<Option<PollingPolicy>> {
    connection
        .query_row(
            "SELECT polling.enabled,polling.paused,polling.interval_seconds,polling.remote_name
               FROM remote_polling_state AS polling
               JOIN repositories ON repositories.id=polling.repository_id
              WHERE repositories.root_path=?1",
            [root_path],
            |row| {
                Ok(PollingPolicy {
                    enabled: row.get(0)?,
                    paused: row.get(1)?,
                    interval_seconds: row.get(2)?,
                    remote_name: row.get(3)?,
                })
            },
        )
        .optional()
}
