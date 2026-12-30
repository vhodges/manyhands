//! Pruning of finished request records.
//!
//! A finished record only answers a retry of its request ID, so it is kept
//! for a window and then deleted, with the rows that belong to it. A record
//! goes when it is older than [`RETENTION_SECONDS`] and outside the newest
//! [`FLOOR`] finished records of its scope, so a quiet repository keeps a
//! window and a busy one keeps a floor of recent history.
//!
//! The pass runs inside the transaction that finishes a request, at most
//! once per [`INTERVAL_SECONDS`] for a data directory: the time of the last
//! pass is a row of `request_prune_state`. A record is never pruned while a
//! row of another table names it, or while the confirmation it presented
//! can still be used.

use rusqlite::{Transaction, params};

/// How long a finished record is kept at least: 30 days.
pub(super) const RETENTION_SECONDS: i64 = 30 * 24 * 60 * 60;

/// How many of the newest finished records of a scope are kept whatever
/// their age.
pub(super) const FLOOR: i64 = 1000;

/// The least time between two passes.
pub(super) const INTERVAL_SECONDS: i64 = 60 * 60;

/// Columns that hold a request ID without a foreign key to
/// `request_records`, as (table, column). A table the index does not have
/// yet is skipped.
const VALUE_COLUMNS: [(&str, &str); 7] = [
    ("operation_records", "request_ulid"),
    ("remote_operation_records", "request_ulid"),
    ("local_context_sync_resolutions", "request_ulid"),
    ("remote_resolution_owners", "request_ulid"),
    ("remote_conflict_give_ups", "request_ulid"),
    ("repository_setups", "request_id"),
    ("poll_retirement_targets", "child_request_ulid"),
];

/// Every (table, column) that names a request: the foreign keys into
/// `request_records` that do not cascade, and [`VALUE_COLUMNS`]. Found from
/// the schema, so that a table a later change adds with a foreign key is
/// protected without being listed.
fn naming_columns(transaction: &Transaction<'_>) -> rusqlite::Result<Vec<(String, String)>> {
    let mut columns = transaction
        .prepare(
            "SELECT m.name, f.\"from\"
               FROM sqlite_master m, pragma_foreign_key_list(m.name) f
              WHERE m.type = 'table' AND f.\"table\" = 'request_records'
                AND upper(f.on_delete) != 'CASCADE'
              ORDER BY m.name, f.\"from\"",
        )?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<Vec<(String, String)>>>()?;
    for (table, column) in VALUE_COLUMNS {
        let exists: bool = transaction.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info(?1) WHERE name = ?2)",
            [table, column],
            |row| row.get(0),
        )?;
        let known = columns.iter().any(|(t, c)| t == table && c == column);
        if exists && !known {
            columns.push((table.to_owned(), column.to_owned()));
        }
    }
    Ok(columns)
}

/// The query for the IDs of the records to prune, with `?1` the age cutoff,
/// `?2` the floor and `?3` the current time.
fn prunable_query(transaction: &Transaction<'_>) -> rusqlite::Result<String> {
    let mut query = String::from(
        "SELECT ranked.request_ulid FROM (
            SELECT request_ulid, confirmation_ulid, finished_at,
                   row_number() OVER (
                       PARTITION BY scope_key ORDER BY finished_at DESC, request_ulid DESC
                   ) AS newest
              FROM request_records WHERE state = 'finished'
         ) AS ranked
          WHERE ranked.finished_at < ?1 AND ranked.newest > ?2
            AND NOT EXISTS (
                SELECT 1 FROM confirmation_records c
                 WHERE c.confirmation_ulid = ranked.confirmation_ulid
                   AND (c.expires_at > ?3 OR c.accepted_by_request IS NULL))",
    );
    for (table, column) in naming_columns(transaction)? {
        query.push_str(&format!(
            "\n AND ranked.request_ulid NOT IN (
                SELECT \"{column}\" FROM \"{table}\" WHERE \"{column}\" IS NOT NULL)"
        ));
    }
    Ok(query)
}

/// Deletes the finished records that are older than `retention` seconds at
/// `now` and outside the newest `floor` of their scope, unless something
/// names them, and the confirmations those records accepted. Their
/// operation rows go with them. Returns how many records were deleted.
pub(super) fn prune(
    transaction: &Transaction<'_>,
    now: i64,
    retention: i64,
    floor: i64,
) -> rusqlite::Result<usize> {
    let prunable = prunable_query(transaction)?;
    let arguments = params![now.saturating_sub(retention), floor, now];
    transaction.execute(
        &format!("DELETE FROM confirmation_records WHERE accepted_by_request IN ({prunable})"),
        arguments,
    )?;
    transaction.execute(
        &format!("DELETE FROM request_records WHERE request_ulid IN ({prunable})"),
        arguments,
    )
}

/// Runs [`prune`] with the product's retention when the last pass was at
/// least [`INTERVAL_SECONDS`] ago, and records the pass.
///
/// Housekeeping must not fail a request: the pass is one savepoint, undone
/// when anything in it fails, and the failure is left for the next pass.
pub(super) fn prune_if_due(transaction: &Transaction<'_>, now: i64) {
    let _ = try_prune_if_due(transaction, now, RETENTION_SECONDS, FLOOR);
}

fn try_prune_if_due(
    transaction: &Transaction<'_>,
    now: i64,
    retention: i64,
    floor: i64,
) -> rusqlite::Result<bool> {
    let last: Option<i64> = transaction
        .query_row(
            "SELECT pruned_at FROM request_prune_state WHERE slot = 1",
            [],
            |row| row.get(0),
        )
        .map(Some)
        .or_else(|error| match error {
            rusqlite::Error::QueryReturnedNoRows => Ok(None),
            other => Err(other),
        })?;
    // A clock that went back is not "recent": the pass runs again.
    if last.is_some_and(|last| last <= now && now - last < INTERVAL_SECONDS) {
        return Ok(false);
    }
    transaction.execute_batch("SAVEPOINT request_prune")?;
    let pass = prune(transaction, now, retention, floor).and_then(|_| {
        transaction
            .execute(
                "INSERT INTO request_prune_state (slot, pruned_at) VALUES (1, ?1)
                 ON CONFLICT (slot) DO UPDATE SET pruned_at = excluded.pruned_at",
                [now],
            )
            .map(|_| ())
    });
    match pass {
        Ok(()) => transaction.execute_batch("RELEASE request_prune")?,
        Err(error) => {
            transaction.execute_batch("ROLLBACK TO request_prune; RELEASE request_prune")?;
            return Err(error);
        }
    }
    Ok(true)
}

#[cfg(test)]
#[path = "prune_tests.rs"]
mod tests;
