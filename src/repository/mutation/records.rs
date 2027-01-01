//! The three request tables: their definitions and every read and write
//! of them.
//!
//! A request record links a request ID to its command, target, input
//! digest, operations and, once finished, its result. A confirmation
//! record is a preview a later request may present as its consent. None of
//! them holds content: a digest, identifiers, states and the finished
//! envelope's data, never a Markdown body, a source, a passphrase, a key
//! or text a server sent.
//!
//! Each function here is one short transaction under the index lock, which
//! it releases before it returns: a domain call takes the same lock itself.
//! A failure is returned as a `ReadError`, whose code says whether the
//! index was busy, unavailable or held something unreadable.

use std::path::Path;

use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};

use super::{
    bind::Answer,
    command::Command,
    dto::RequestState,
    identity::{ConfirmationId, IntentDigest, RequestId, ScopeKey, stored_digest},
};
use crate::{
    repository::{
        ExpectedPathObservation, FailurePoint, OperationFamily, OperationId, ReadError,
        RepositoryError, RepositoryErrorKind, RepositoryOperation, RepositoryService, Waited,
        cache_write_guard_waiting, recovery::LocalStep,
    },
    results::{
        CheckpointEffect, CleanupEffect, DiscoveryEffect, Effects, IntegrationEffect, Outcome,
        PublicationEffect, ResultCode, WriteEffect,
    },
};

/// The request tables, each by its name and the statement that creates it,
/// in an order in which they can be created.
///
/// `scope_key` is a path string and no reference to `repositories`: a
/// request to create a repository precedes its registration, and a request
/// to remove one outlives it. Times are seconds since the epoch, read from
/// the service's clock. A request record holds its result exactly when it
/// is `finished`.
const REQUEST_TABLES: [(&str, &str); 4] = [
    (
        "request_records",
        "CREATE TABLE request_records (
            request_ulid TEXT PRIMARY KEY NOT NULL,
            attempt INTEGER NOT NULL CHECK (attempt >= 1),
            scope_key TEXT NOT NULL,
            command TEXT NOT NULL,
            target TEXT NOT NULL,
            intent_digest TEXT NOT NULL CHECK (
                length(intent_digest) = 64 AND intent_digest NOT GLOB '*[^0-9a-f]*'
            ),
            confirmation_ulid TEXT,
            base_ref TEXT,
            base_oid TEXT CHECK (
                base_oid IS NULL
                OR (length(base_oid) = 40 AND base_oid NOT GLOB '*[^0-9a-f]*')
            ),
            expected_digest TEXT CHECK (
                expected_digest IS NULL
                OR expected_digest = 'missing'
                OR (length(expected_digest) = 64 AND expected_digest NOT GLOB '*[^0-9a-f]*')
            ),
            cancel_requested INTEGER NOT NULL DEFAULT 0 CHECK (cancel_requested IN (0, 1)),
            state TEXT NOT NULL CHECK (state IN ('accepted', 'finished')),
            outcome TEXT,
            code TEXT,
            effect_write TEXT,
            effect_checkpoint TEXT,
            effect_discovery TEXT,
            effect_publication TEXT,
            effect_integration TEXT,
            effect_cleanup TEXT,
            commit_oid TEXT CHECK (
                commit_oid IS NULL
                OR (length(commit_oid) = 40 AND commit_oid NOT GLOB '*[^0-9a-f]*')
            ),
            result_data TEXT CHECK (result_data IS NULL OR json_valid(result_data)),
            accepted_at INTEGER NOT NULL,
            finished_at INTEGER,
            CHECK (
                (state = 'finished'
                    AND outcome IS NOT NULL AND code IS NOT NULL
                    AND effect_write IS NOT NULL AND effect_checkpoint IS NOT NULL
                    AND effect_discovery IS NOT NULL AND effect_publication IS NOT NULL
                    AND effect_integration IS NOT NULL AND effect_cleanup IS NOT NULL
                    AND finished_at IS NOT NULL)
                OR (state = 'accepted'
                    AND outcome IS NULL AND code IS NULL
                    AND effect_write IS NULL AND effect_checkpoint IS NULL
                    AND effect_discovery IS NULL AND effect_publication IS NULL
                    AND effect_integration IS NULL AND effect_cleanup IS NULL
                    AND commit_oid IS NULL AND result_data IS NULL
                    AND finished_at IS NULL)
            )
        )",
    ),
    (
        "request_operations",
        "CREATE TABLE request_operations (
            request_ulid TEXT NOT NULL
                REFERENCES request_records(request_ulid) ON DELETE CASCADE,
            ordinal INTEGER NOT NULL CHECK (ordinal >= 0),
            family TEXT NOT NULL CHECK (family IN ('local', 'remote', 'key_material')),
            operation_ulid TEXT NOT NULL,
            PRIMARY KEY (request_ulid, ordinal)
        )",
    ),
    (
        "confirmation_records",
        "CREATE TABLE confirmation_records (
            confirmation_ulid TEXT PRIMARY KEY NOT NULL,
            scope_key TEXT NOT NULL,
            command TEXT NOT NULL,
            target TEXT NOT NULL,
            intent_digest TEXT NOT NULL CHECK (
                length(intent_digest) = 64 AND intent_digest NOT GLOB '*[^0-9a-f]*'
            ),
            observation_digest TEXT CHECK (
                observation_digest IS NULL
                OR (length(observation_digest) = 64
                    AND observation_digest NOT GLOB '*[^0-9a-f]*')
            ),
            created_at INTEGER NOT NULL,
            expires_at INTEGER NOT NULL,
            accepted_by_request TEXT,
            accepted_at INTEGER,
            CHECK ((accepted_by_request IS NULL) = (accepted_at IS NULL))
        )",
    ),
    (
        "request_prune_state",
        "CREATE TABLE request_prune_state (
            slot INTEGER PRIMARY KEY NOT NULL CHECK (slot = 1),
            pruned_at INTEGER NOT NULL
        )",
    ),
];

fn missing_request_tables(connection: &Connection) -> Result<Vec<&'static str>, RepositoryError> {
    let mut missing = Vec::new();
    for (name, definition) in REQUEST_TABLES {
        let exists: bool = connection
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1)",
                [name],
                |row| row.get(0),
            )
            .map_err(RepositoryError::sqlite)?;
        if !exists {
            missing.push(definition);
        }
    }
    Ok(missing)
}

/// Adds the request tables to an index that lacks them, and touches
/// nothing else.
///
/// An index that has them all is only read, so opening it takes no write
/// lock. One that lacks any is migrated in a transaction that takes the
/// write lock before it looks again: of two processes that open an old
/// index at once, the second waits for the first and then adds nothing.
pub(in super::super) fn migrate(connection: &mut Connection) -> Result<(), RepositoryError> {
    if missing_request_tables(connection)?.is_empty()
        && super::local_control::schema_current(connection)?
    {
        return Ok(());
    }
    let transaction = connection
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(RepositoryError::sqlite)?;
    for definition in missing_request_tables(&transaction)? {
        transaction
            .execute_batch(definition)
            .map_err(RepositoryError::sqlite)?;
    }
    super::local_control::migrate(&transaction)?;
    transaction.commit().map_err(RepositoryError::sqlite)
}

/// A domain operation a request began, and the journal that holds it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RequestOperation {
    pub family: OperationFamily,
    pub operation_id: OperationId,
}

/// A request as it is accepted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewRequest {
    pub request_id: RequestId,
    pub scope: ScopeKey,
    pub command: String,
    pub target: String,
    pub intent_digest: IntentDigest,
    /// The confirmation the request presents, which accepting it marks as
    /// accepted.
    pub confirmation: Option<ConfirmationId>,
    /// The branch the request will commit to, and where it stood.
    pub base_ref: Option<String>,
    pub base_oid: Option<git2::Oid>,
    /// What the domain is told to expect at the request's path.
    pub expected_digest: Option<ExpectedPathObservation>,
    /// The request's operations, in the order it runs them.
    pub operations: Vec<RequestOperation>,
}

/// What a finished request returned: the parts of its envelope that are
/// not derived from the request itself. `data` is the envelope's `data`,
/// which no binding fills with a body or a source.
#[derive(Clone, Debug, PartialEq)]
pub struct RequestResult {
    pub outcome: Outcome,
    pub code: ResultCode,
    pub effects: Effects,
    pub data: Option<serde_json::Value>,
}

/// A request record as it is stored.
#[derive(Clone, Debug, PartialEq)]
pub struct RequestRecord {
    pub request_id: RequestId,
    /// Raised by each call that enters the request. A call changes the
    /// record only while this is still the number it entered with.
    pub attempt: u64,
    pub scope: ScopeKey,
    pub command: String,
    pub target: String,
    pub intent_digest: IntentDigest,
    pub confirmation: Option<ConfirmationId>,
    pub base_ref: Option<String>,
    pub base_oid: Option<git2::Oid>,
    pub expected_digest: Option<ExpectedPathObservation>,
    pub cancel_requested: bool,
    pub state: RequestState,
    /// Set exactly when the record is `finished`.
    pub result: Option<RequestResult>,
    pub accepted_at: i64,
    pub finished_at: Option<i64>,
    pub operations: Vec<RequestOperation>,
}

/// What became of an attempt to accept a request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InsertRequestOutcome {
    /// The record was written as `accepted` with attempt 1, and the
    /// confirmation it presents, if any, is marked as accepted by it.
    Inserted,
    /// A record already holds the request ID. Nothing was written.
    RequestExists,
    /// The confirmation the request presents is not recorded, or another
    /// request has accepted it. Nothing was written.
    ConfirmationUnavailable,
}

/// A preview as it is recorded. Its creation time is the clock's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewConfirmation {
    pub confirmation_id: ConfirmationId,
    pub scope: ScopeKey,
    pub command: String,
    pub target: String,
    pub intent_digest: IntentDigest,
    /// The digest of what the preview observed: 64 lowercase hexadecimal
    /// digits.
    pub observation_digest: Option<String>,
    pub expires_at: i64,
}

/// A confirmation record as it is stored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfirmationRecord {
    pub confirmation_id: ConfirmationId,
    pub scope: ScopeKey,
    pub command: String,
    pub target: String,
    pub intent_digest: IntentDigest,
    pub observation_digest: Option<String>,
    pub created_at: i64,
    pub expires_at: i64,
    /// The request that accepted it, and when; both or neither.
    pub accepted_by: Option<RequestId>,
    pub accepted_at: Option<i64>,
}

/// What a request table holds that no function here wrote.
fn invalid_stored_data() -> ReadError {
    ReadError::new(ResultCode::InternalError)
}

/// The value of a contract enumeration that a record holds by its name.
fn stored<T: Copy, const N: usize>(
    all: [T; N],
    name: fn(T) -> &'static str,
    text: &str,
) -> Result<T, ReadError> {
    all.into_iter()
        .find(|value| name(*value) == text)
        .ok_or_else(invalid_stored_data)
}

fn expected_digest_text(expected: &ExpectedPathObservation) -> String {
    match expected {
        ExpectedPathObservation::Missing => "missing".to_owned(),
        ExpectedPathObservation::Blake3(bytes) => {
            blake3::Hash::from_bytes(*bytes).to_hex().to_string()
        }
    }
}

fn stored_expected_digest(text: &str) -> Result<ExpectedPathObservation, ReadError> {
    if text == "missing" {
        return Ok(ExpectedPathObservation::Missing);
    }
    stored_digest(text)
        .map(ExpectedPathObservation::Blake3)
        .ok_or_else(invalid_stored_data)
}

fn attempt_number(attempt: u64) -> Result<i64, ReadError> {
    i64::try_from(attempt).map_err(|_| invalid_stored_data())
}

fn request_operations(
    connection: &Connection,
    request_id: &str,
) -> Result<Vec<RequestOperation>, ReadError> {
    let mut statement = connection.prepare(
        "SELECT family, operation_ulid FROM request_operations
          WHERE request_ulid = ?1 ORDER BY ordinal ASC",
    )?;
    let mut rows = statement.query([request_id])?;
    let mut operations = Vec::new();
    while let Some(row) = rows.next()? {
        let family: String = row.get(0)?;
        let operation_id: String = row.get(1)?;
        operations.push(RequestOperation {
            family: stored(OperationFamily::ALL, OperationFamily::as_str, &family)?,
            operation_id: OperationId::parse(&operation_id).map_err(|_| invalid_stored_data())?,
        });
    }
    Ok(operations)
}

/// Every operation the request began, in the order it began them: the ones
/// its record links and the ones whose rows name the request. A call links
/// the rows it creates itself, but a synchronization that publishes a
/// comment, and the rows a restart or a hand-off to the index add, are
/// created under the request without a link; their rows name the request.
///
/// An operation ID is listed once, under the family the request linked it
/// in, else the remote one: a synchronization and the refresh that hands it
/// to the index share their ID, and the synchronization is the operation. They are ordered by the time the row records
/// the request began them, then by their place in the record's own list,
/// then by ID. A row that records no time, as one from before operations
/// were attributed, comes first; a request's operations that none of its
/// rows name keep the order the record gives them.
pub(super) fn started_operations(
    connection: &Connection,
    request_id: &str,
    linked: &[RequestOperation],
) -> Result<Vec<RequestOperation>, ReadError> {
    let named = |table: &str, family: OperationFamily| -> Result<_, ReadError> {
        let mut statement = connection.prepare(&format!(
            "SELECT operation_ulid, started_at FROM {table}
              WHERE request_ulid = ?1 AND operation_ulid IS NOT NULL
              ORDER BY id ASC"
        ))?;
        let mut rows = statement.query([request_id])?;
        let mut named = Vec::new();
        while let Some(row) = rows.next()? {
            let operation_id: String = row.get(0)?;
            named.push((
                RequestOperation {
                    family,
                    operation_id: OperationId::parse(&operation_id)
                        .map_err(|_| invalid_stored_data())?,
                },
                row.get::<_, Option<i64>>(1)?,
            ));
        }
        Ok(named)
    };
    let local = named("operation_records", OperationFamily::Local)?;
    let remote = named("remote_operation_records", OperationFamily::Remote)?;
    let started = |operation: &RequestOperation| {
        let rows = match operation.family {
            OperationFamily::Local => &local,
            OperationFamily::Remote => &remote,
            OperationFamily::KeyMaterial => return None,
        };
        rows.iter()
            .find(|(row, _)| row == operation)
            .and_then(|(_, started_at)| *started_at)
    };
    let mut listed: Vec<(Option<i64>, usize, String, RequestOperation)> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let unlinked = remote.iter().chain(&local).map(|(row, _)| row);
    for (ordinal, operation) in linked
        .iter()
        .enumerate()
        .chain(unlinked.map(|operation| (usize::MAX, operation)))
    {
        if seen.insert(operation.operation_id.to_string()) {
            listed.push((
                started(operation),
                ordinal,
                operation.operation_id.to_string(),
                *operation,
            ));
        }
    }
    listed.sort_by(|left, right| (left.0, left.1, &left.2).cmp(&(right.0, right.1, &right.2)));
    Ok(listed
        .into_iter()
        .map(|(.., operation)| operation)
        .collect())
}

/// The stored result of a finished record, from the columns that hold it.
struct StoredResult {
    outcome: String,
    code: String,
    effects: [String; 6],
    commit_oid: Option<String>,
    data: Option<String>,
}

impl StoredResult {
    fn read(self) -> Result<RequestResult, ReadError> {
        let [
            write,
            checkpoint,
            discovery,
            publication,
            integration,
            cleanup,
        ] = self.effects;
        Ok(RequestResult {
            outcome: stored(Outcome::ALL, Outcome::as_str, &self.outcome)?,
            code: stored(ResultCode::ALL, ResultCode::as_str, &self.code)?,
            effects: Effects {
                write: stored(WriteEffect::ALL, WriteEffect::as_str, &write)?,
                checkpoint: stored(CheckpointEffect::ALL, CheckpointEffect::as_str, &checkpoint)?,
                discovery: stored(DiscoveryEffect::ALL, DiscoveryEffect::as_str, &discovery)?,
                publication: stored(
                    PublicationEffect::ALL,
                    PublicationEffect::as_str,
                    &publication,
                )?,
                integration: stored(
                    IntegrationEffect::ALL,
                    IntegrationEffect::as_str,
                    &integration,
                )?,
                cleanup: stored(CleanupEffect::ALL, CleanupEffect::as_str, &cleanup)?,
                commit_oid: self.commit_oid,
            },
            data: self
                .data
                .map(|data| serde_json::from_str(&data).map_err(|_| invalid_stored_data()))
                .transpose()?,
        })
    }
}

fn read_request(
    connection: &Connection,
    request_id: RequestId,
) -> Result<Option<RequestRecord>, ReadError> {
    let id = request_id.to_string();
    let row = connection
        .query_row(
            "SELECT attempt, scope_key, command, target, intent_digest, confirmation_ulid,
                    base_ref, base_oid, expected_digest, cancel_requested, state, outcome,
                    code, effect_write, effect_checkpoint, effect_discovery,
                    effect_publication, effect_integration, effect_cleanup, commit_oid,
                    result_data, accepted_at, finished_at
               FROM request_records WHERE request_ulid = ?1",
            [&id],
            |row| {
                Ok((
                    (
                        row.get::<_, i64>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                        row.get::<_, Option<String>>(5)?,
                        row.get::<_, Option<String>>(6)?,
                        row.get::<_, Option<String>>(7)?,
                        row.get::<_, Option<String>>(8)?,
                        row.get::<_, bool>(9)?,
                        row.get::<_, String>(10)?,
                    ),
                    (
                        row.get::<_, Option<String>>(11)?,
                        row.get::<_, Option<String>>(12)?,
                        (13..19)
                            .map(|column| row.get::<_, Option<String>>(column))
                            .collect::<Result<Vec<_>, _>>()?,
                        row.get::<_, Option<String>>(19)?,
                        row.get::<_, Option<String>>(20)?,
                    ),
                    row.get::<_, i64>(21)?,
                    row.get::<_, Option<i64>>(22)?,
                ))
            },
        )
        .optional()?;
    let Some((accepted, result, accepted_at, finished_at)) = row else {
        return Ok(None);
    };
    let (
        attempt,
        scope_key,
        command,
        target,
        intent_digest,
        confirmation,
        base_ref,
        base_oid,
        expected_digest,
        cancel_requested,
        state,
    ) = accepted;
    let state = stored(RequestState::ALL, RequestState::as_str, &state)?;
    let (outcome, code, effects, commit_oid, data) = result;
    let result = match state {
        RequestState::Accepted => None,
        RequestState::Finished => {
            let effects: Option<Vec<String>> = effects.into_iter().collect();
            let effects: [String; 6] = effects
                .and_then(|effects| effects.try_into().ok())
                .ok_or_else(invalid_stored_data)?;
            Some(
                StoredResult {
                    outcome: outcome.ok_or_else(invalid_stored_data)?,
                    code: code.ok_or_else(invalid_stored_data)?,
                    effects,
                    commit_oid,
                    data,
                }
                .read()?,
            )
        }
    };
    Ok(Some(RequestRecord {
        request_id,
        attempt: u64::try_from(attempt).map_err(|_| invalid_stored_data())?,
        scope: ScopeKey::from_stored(&scope_key),
        command,
        target,
        intent_digest: IntentDigest::from_stored(&intent_digest).ok_or_else(invalid_stored_data)?,
        confirmation: confirmation
            .map(|id| ConfirmationId::parse(&id).map_err(|_| invalid_stored_data()))
            .transpose()?,
        base_ref,
        base_oid: base_oid
            .map(|oid| git2::Oid::from_str(&oid).map_err(|_| invalid_stored_data()))
            .transpose()?,
        expected_digest: expected_digest
            .as_deref()
            .map(stored_expected_digest)
            .transpose()?,
        cancel_requested,
        state,
        result,
        accepted_at,
        finished_at,
        operations: request_operations(connection, &id)?,
    }))
}

fn read_confirmation(
    connection: &Connection,
    confirmation_id: ConfirmationId,
) -> Result<Option<ConfirmationRecord>, ReadError> {
    let row = connection
        .query_row(
            "SELECT scope_key, command, target, intent_digest, observation_digest,
                    created_at, expires_at, accepted_by_request, accepted_at
               FROM confirmation_records WHERE confirmation_ulid = ?1",
            [confirmation_id.to_string()],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, Option<String>>(4)?,
                    row.get::<_, i64>(5)?,
                    row.get::<_, i64>(6)?,
                    row.get::<_, Option<String>>(7)?,
                    row.get::<_, Option<i64>>(8)?,
                ))
            },
        )
        .optional()?;
    let Some((
        scope_key,
        command,
        target,
        intent_digest,
        observation_digest,
        created_at,
        expires_at,
        accepted_by,
        accepted_at,
    )) = row
    else {
        return Ok(None);
    };
    Ok(Some(ConfirmationRecord {
        confirmation_id,
        scope: ScopeKey::from_stored(&scope_key),
        command,
        target,
        intent_digest: IntentDigest::from_stored(&intent_digest).ok_or_else(invalid_stored_data)?,
        observation_digest,
        created_at,
        expires_at,
        accepted_by: accepted_by
            .map(|id| RequestId::parse(&id).map_err(|_| invalid_stored_data()))
            .transpose()?,
        accepted_at,
    }))
}

fn insert_request(
    transaction: &Transaction<'_>,
    request: &NewRequest,
    now: i64,
    fails_after_confirmation: bool,
) -> Result<InsertRequestOutcome, ReadError> {
    let id = request.request_id.to_string();
    let exists: bool = transaction.query_row(
        "SELECT EXISTS(SELECT 1 FROM request_records WHERE request_ulid = ?1)",
        [&id],
        |row| row.get(0),
    )?;
    if exists {
        return Ok(InsertRequestOutcome::RequestExists);
    }
    let confirmation = request.confirmation.map(|id| id.to_string());
    if let Some(confirmation) = &confirmation {
        // Conditional on its not having been accepted meanwhile.
        let accepted = transaction.execute(
            "UPDATE confirmation_records SET accepted_by_request = ?2, accepted_at = ?3
              WHERE confirmation_ulid = ?1 AND accepted_by_request IS NULL",
            params![confirmation, id, now],
        )?;
        if accepted == 0 {
            return Ok(InsertRequestOutcome::ConfirmationUnavailable);
        }
        // A test's failure between the two writes. The transaction is
        // not committed, so neither stands.
        if fails_after_confirmation {
            return Err(ReadError::new(ResultCode::InternalError));
        }
    }
    transaction.execute(
        "INSERT INTO request_records (
            request_ulid, attempt, scope_key, command, target, intent_digest,
            confirmation_ulid, base_ref, base_oid, expected_digest, state, accepted_at
         ) VALUES (?1, 1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 'accepted', ?10)",
        params![
            id,
            request.scope.as_str(),
            request.command,
            request.target,
            request.intent_digest.to_string(),
            confirmation,
            request.base_ref,
            request.base_oid.map(|oid| oid.to_string()),
            request.expected_digest.as_ref().map(expected_digest_text),
            now
        ],
    )?;
    for (ordinal, operation) in request.operations.iter().enumerate() {
        transaction.execute(
            "INSERT INTO request_operations (request_ulid, ordinal, family, operation_ulid)
             VALUES (?1, ?2, ?3, ?4)",
            params![
                id,
                i64::try_from(ordinal).map_err(|_| invalid_stored_data())?,
                operation.family.as_str(),
                operation.operation_id.to_string()
            ],
        )?;
    }
    super::local_control::accept(transaction, request)?;
    Ok(InsertRequestOutcome::Inserted)
}

pub(super) fn finish_request(
    transaction: &Transaction<'_>,
    request_id: RequestId,
    attempt: u64,
    result: &RequestResult,
    now: i64,
) -> Result<bool, ReadError> {
    if !super::local_control::may_settle(transaction, request_id, attempt, false)? {
        return Ok(false);
    }
    let data = result
        .data
        .as_ref()
        .map(serde_json::to_string)
        .transpose()
        .map_err(|_| invalid_stored_data())?;
    let effects = &result.effects;
    let finished = transaction.execute(
        "UPDATE request_records
            SET state = 'finished', outcome = ?3, code = ?4, effect_write = ?5,
                effect_checkpoint = ?6, effect_discovery = ?7, effect_publication = ?8,
                effect_integration = ?9, effect_cleanup = ?10, commit_oid = ?11,
                result_data = ?12, finished_at = ?13
          WHERE request_ulid = ?1 AND state = 'accepted' AND attempt = ?2",
        params![
            request_id.to_string(),
            attempt_number(attempt)?,
            result.outcome.as_str(),
            result.code.as_str(),
            effects.write.as_str(),
            effects.checkpoint.as_str(),
            effects.discovery.as_str(),
            effects.publication.as_str(),
            effects.integration.as_str(),
            effects.cleanup.as_str(),
            effects.commit_oid,
            data,
            now
        ],
    )?;
    if finished == 1 {
        super::prune::prune_if_due(transaction, now);
    }
    Ok(finished == 1)
}

/// Finishes the request `request_id` of a pending setup, in the caller's
/// transaction, with `answer` (design K4): the one writer a domain call that
/// removes a setup record uses, so that no crash leaves the request accepted
/// with its setup gone.
///
/// It finishes only a request that is `accepted`, whose command is `repo
/// enable` or `remote select`, whose scope is the root of the repository
/// `repository_id`, and whose own local operation row completed at
/// `setup_recorded`; it finishes it at its current attempt, since the setup
/// ending is final whichever call of the request reads it. Any other request
/// is left as it is: `false`. What is stored is `stored_result(answer)`.
pub(in super::super) fn finish_accepted(
    transaction: &Transaction<'_>,
    repository_id: i64,
    request_id: RequestId,
    answer: &Answer,
    now: i64,
) -> Result<bool, ReadError> {
    let Some(result) = super::settle::stored_result(answer) else {
        return Ok(false);
    };
    let attempt: Option<i64> = transaction
        .query_row(
            "SELECT r.attempt FROM request_records r
              WHERE r.request_ulid = ?1 AND r.state = 'accepted'
                AND r.command IN (?2, ?3)
                AND r.scope_key = (SELECT root_path FROM repositories WHERE id = ?4)
                AND EXISTS (
                    SELECT 1 FROM request_operations o
                      JOIN operation_records p
                        ON p.operation_ulid = o.operation_ulid AND p.root_path = r.scope_key
                     WHERE o.request_ulid = r.request_ulid AND o.family = ?5
                       AND p.state = 'completed' AND p.completed_step = ?6)",
            params![
                request_id.to_string(),
                Command::RepoEnable.name(),
                Command::RemoteSelect.name(),
                repository_id,
                OperationFamily::Local.as_str(),
                LocalStep::SetupRecorded.as_str(),
            ],
            |row| row.get(0),
        )
        .optional()?;
    let Some(attempt) = attempt else {
        return Ok(false);
    };
    let attempt = u64::try_from(attempt).map_err(|_| invalid_stored_data())?;
    finish_request(transaction, request_id, attempt, &result, now)
}

/// Finishes the accepted request `request_id` of `repo setup-cancel`, in the
/// caller's transaction, with `answer` (design Part H): the cancel's own
/// request, whose own local row completed at `setup_cancel_recorded`. It is
/// finished at its current attempt. Any other request is left as it is:
/// `false`.
pub(in super::super) fn finish_own_cancel(
    transaction: &Transaction<'_>,
    request_id: RequestId,
    answer: &Answer,
    now: i64,
) -> Result<bool, ReadError> {
    let Some(result) = super::settle::stored_result(answer) else {
        return Ok(false);
    };
    let attempt: Option<i64> = transaction
        .query_row(
            "SELECT r.attempt FROM request_records r
              WHERE r.request_ulid = ?1 AND r.state = 'accepted' AND r.command = ?2
                AND EXISTS (
                    SELECT 1 FROM request_operations o
                      JOIN operation_records p
                        ON p.operation_ulid = o.operation_ulid AND p.root_path = r.scope_key
                     WHERE o.request_ulid = r.request_ulid AND o.family = ?3
                       AND p.state = 'completed' AND p.completed_step = ?4)",
            params![
                request_id.to_string(),
                Command::RepoSetupCancel.name(),
                OperationFamily::Local.as_str(),
                LocalStep::SetupCancelRecorded.as_str(),
            ],
            |row| row.get(0),
        )
        .optional()?;
    let Some(attempt) = attempt else {
        return Ok(false);
    };
    let attempt = u64::try_from(attempt).map_err(|_| invalid_stored_data())?;
    finish_request(transaction, request_id, attempt, &result, now)
}

/// Finishes, in the caller's transaction, the accepted request of `context
/// cleanup` that holds the remote operation `operation_id` of `scope_key`, with
/// `answer`, at its current attempt, and returns that request. The request is
/// finished and not released (R-36): its record stays, with the answer stored,
/// so the same request sent again replays it and no setting change is refused
/// by it. `None` when no such request is unfinished.
pub(in super::super) fn finish_cleanup_request(
    transaction: &Transaction<'_>,
    scope_key: &str,
    operation_id: OperationId,
    answer: &Answer,
    now: i64,
) -> Result<Option<String>, ReadError> {
    let Some(result) = super::settle::stored_result(answer) else {
        return Ok(None);
    };
    let held: Option<(String, i64)> = transaction
        .query_row(
            "SELECT r.request_ulid, r.attempt
               FROM request_operations o
               JOIN request_records r USING (request_ulid)
              WHERE o.family = ?1 AND o.operation_ulid = ?2 AND r.scope_key = ?3
                AND r.state = 'accepted' AND r.command = ?4
              ORDER BY r.request_ulid LIMIT 1",
            params![
                OperationFamily::Remote.as_str(),
                operation_id.to_string(),
                scope_key,
                Command::ContextCleanup.name()
            ],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let Some((request, attempt)) = held else {
        return Ok(None);
    };
    let request_id = RequestId::parse(&request).map_err(|_| invalid_stored_data())?;
    let attempt = u64::try_from(attempt).map_err(|_| invalid_stored_data())?;
    Ok(finish_request(transaction, request_id, attempt, &result, now)?.then_some(request))
}

/// The requests a removal of the registration finishes (design K5, decision
/// 16), as a condition on `request_records r`: a request of `repo enable` or
/// `remote select` that the repository's setup record names or whose own local
/// row completed at `setup_recorded`, and a request of `repo setup-cancel`
/// whose own local row completed at `setup_cancel_recorded`. It reads the
/// record's request ID by the scope's root, so it holds whether or not the
/// record can be decoded.
pub(in super::super) fn finished_by_removal() -> String {
    format!(
        "((r.command IN ('{enable}', '{select}')
           AND (r.request_ulid IS (SELECT s.request_id FROM repository_setups s
                                     JOIN repositories p ON p.id = s.repository_id
                                    WHERE p.root_path = r.scope_key)
                OR {recorded}))
          OR (r.command = '{cancel}' AND {cancelled}))",
        enable = Command::RepoEnable.name(),
        select = Command::RemoteSelect.name(),
        cancel = Command::RepoSetupCancel.name(),
        recorded = own_row_completed_at(LocalStep::SetupRecorded),
        cancelled = own_row_completed_at(LocalStep::SetupCancelRecorded),
    )
}

fn own_row_completed_at(step: LocalStep) -> String {
    format!(
        "EXISTS (SELECT 1 FROM request_operations o
                   JOIN operation_records p
                     ON p.operation_ulid = o.operation_ulid AND p.root_path = r.scope_key
                  WHERE o.request_ulid = r.request_ulid AND o.family = '{family}'
                    AND p.state = 'completed' AND p.completed_step = '{step}')",
        family = OperationFamily::Local.as_str(),
        step = step.as_str(),
    )
}

/// Finishes, in the caller's removal transaction, every accepted request of
/// the scope `scope_key` that `finished_by_removal` names: a setup request as
/// `cancelled` with `setup`, and a cancel's as `already_applied`, each at its
/// current attempt (design K5). It reads the requests' own rows, so it runs
/// before the removal deletes them.
pub(in super::super) fn finish_for_removal(
    transaction: &Transaction<'_>,
    scope_key: &str,
    setup: &Answer,
    cancel: &Answer,
    now: i64,
) -> Result<usize, ReadError> {
    let found: Vec<(String, i64, String)> = {
        let mut statement = transaction.prepare(&format!(
            "SELECT r.request_ulid, r.attempt, r.command FROM request_records r
              WHERE r.scope_key = ?1 AND r.state = 'accepted' AND {}",
            finished_by_removal()
        ))?;
        statement
            .query_map([scope_key], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })?
            .collect::<Result<_, _>>()?
    };
    let mut finished = 0;
    for (id, attempt, command) in found {
        let answer = if command == Command::RepoSetupCancel.name() {
            cancel
        } else {
            setup
        };
        let Some(result) = super::settle::stored_result(answer) else {
            continue;
        };
        let request_id = RequestId::parse(&id).map_err(|_| invalid_stored_data())?;
        let attempt = u64::try_from(attempt).map_err(|_| invalid_stored_data())?;
        if finish_request(transaction, request_id, attempt, &result, now)? {
            finished += 1;
        }
    }
    Ok(finished)
}

fn delete_request(
    transaction: &Transaction<'_>,
    request_id: RequestId,
    attempt: u64,
) -> Result<bool, ReadError> {
    if !super::local_control::may_settle(transaction, request_id, attempt, true)? {
        return Ok(false);
    }
    let id = request_id.to_string();
    let attempt = attempt_number(attempt)?;
    let current: bool = transaction.query_row(
        "SELECT EXISTS(SELECT 1 FROM request_records
          WHERE request_ulid = ?1 AND state = 'accepted' AND attempt = ?2)",
        params![id, attempt],
        |row| row.get(0),
    )?;
    if !current {
        return Ok(false);
    }
    // The confirmation is free to be accepted again. Its expiry is left
    // alone: it still runs from the confirmation's creation.
    transaction.execute(
        "UPDATE confirmation_records SET accepted_by_request = NULL, accepted_at = NULL
          WHERE accepted_by_request = ?1
            AND confirmation_ulid = (SELECT confirmation_ulid FROM request_records
                                      WHERE request_ulid = ?1)",
        [&id],
    )?;
    transaction.execute(
        "DELETE FROM request_operations WHERE request_ulid = ?1",
        [&id],
    )?;
    transaction.execute(
        "DELETE FROM request_records
          WHERE request_ulid = ?1 AND state = 'accepted' AND attempt = ?2",
        params![id, attempt],
    )?;
    Ok(true)
}

/// The request whose record holds the local operation `operation_id` of
/// `scope_key` and is not finished: the one that owns the operation's
/// pending row. A finished record is no owner: its result is stored, and
/// it is answered from that whatever becomes of the row.
pub(in super::super) fn operation_owner(
    connection: &Connection,
    scope_key: &str,
    operation_id: OperationId,
) -> rusqlite::Result<Option<String>> {
    operation_holder(
        connection,
        OperationFamily::Local,
        scope_key,
        operation_id,
        None,
    )
}

/// `operation_owner`, for an operation of any journal: the request
/// whose record holds the operation `operation_id` of `family` in
/// `scope_key` and is not finished. That request, sent again, is what
/// takes the operation up with the input it was begun with. With
/// `command`, only a request of that command is named: `None` when the
/// one that holds the operation is of another.
pub(in super::super) fn operation_holder(
    connection: &Connection,
    family: OperationFamily,
    scope_key: &str,
    operation_id: OperationId,
    command: Option<&str>,
) -> rusqlite::Result<Option<String>> {
    connection
        .query_row(
            "SELECT request_records.request_ulid
               FROM request_operations
               JOIN request_records USING (request_ulid)
              WHERE request_operations.family = ?3
                AND request_operations.operation_ulid = ?2
                AND request_records.scope_key = ?1
                AND request_records.state = 'accepted'
                AND (?4 IS NULL OR request_records.command = ?4)
              ORDER BY request_records.request_ulid LIMIT 1",
            params![
                scope_key,
                operation_id.to_string(),
                family.as_str(),
                command
            ],
            |row| row.get(0),
        )
        .optional()
}

/// `operation_holder` of the remote operation `operation_id` of
/// `scope_key`, or, when no record holds it and it is the context child of
/// a lifecycle of the repository `repository_id`, of that parent: no
/// record holds a lifecycle's child, and the request whose record holds its
/// parent does (decision 34). An operation that is no lifecycle's child
/// reads as `operation_holder` does.
#[allow(clippy::result_large_err)] // `ReadError` carries its scope by value.
pub(super) fn operation_or_parent_holder(
    connection: &Connection,
    scope_key: &str,
    repository_id: i64,
    operation_id: OperationId,
) -> Result<Option<String>, ReadError> {
    let family = OperationFamily::Remote;
    if let Some(holder) = operation_holder(connection, family, scope_key, operation_id, None)? {
        return Ok(Some(holder));
    }
    let Some(parent) = crate::repository::remote::state::lifecycle_parent_of(
        connection,
        repository_id,
        operation_id,
    )?
    else {
        return Ok(None);
    };
    Ok(operation_holder(
        connection, family, scope_key, parent, None,
    )?)
}

/// Deletes the record `operation_owner` finds, and releases the
/// confirmation it accepted, as settling does for a request that ended
/// with nothing in flight: the request ID is free, and its next use is a
/// new request with a new operation ID. This is whatever attempt the
/// record is at: a call that is still running under it settles nothing,
/// since its record is gone. Returns the request that was released.
pub(in super::super) fn release_operation_owner(
    transaction: &Transaction<'_>,
    scope_key: &str,
    operation_id: OperationId,
) -> rusqlite::Result<Option<String>> {
    release_operation_holder(transaction, OperationFamily::Local, scope_key, operation_id)
}

/// `release_operation_owner`, for an operation of any journal: the record
/// of the unfinished request that holds the operation `operation_id` of
/// `family` is deleted, and its confirmation released.
pub(in super::super) fn release_operation_holder(
    transaction: &Transaction<'_>,
    family: OperationFamily,
    scope_key: &str,
    operation_id: OperationId,
) -> rusqlite::Result<Option<String>> {
    let Some(owner) = operation_holder(transaction, family, scope_key, operation_id, None)? else {
        return Ok(None);
    };
    transaction.execute(
        "UPDATE confirmation_records SET accepted_by_request = NULL, accepted_at = NULL
          WHERE accepted_by_request = ?1",
        [&owner],
    )?;
    transaction.execute(
        "DELETE FROM request_operations WHERE request_ulid = ?1",
        [&owner],
    )?;
    transaction.execute(
        "DELETE FROM request_records WHERE request_ulid = ?1 AND state = 'accepted'",
        [&owner],
    )?;
    Ok(Some(owner))
}

impl RepositoryService {
    /// The time records are timed by, in seconds: the clock's.
    pub(super) fn record_time(&self) -> i64 {
        self.clock.now().unix_timestamp()
    }

    /// Runs `write` in one transaction on the index, under the exclusive
    /// index lock, and commits what it wrote unless it fails. The lock and
    /// the connection are gone when this returns.
    fn write_records<T>(
        &self,
        write: impl FnOnce(&Transaction<'_>) -> Result<T, ReadError>,
    ) -> Result<T, ReadError> {
        self.write_records_waiting(None, write)
    }

    /// `write_records`. With `root`, the repository the call is for, a call
    /// that cannot take the index's lock in time waits for a live operation
    /// of that repository as a writer that cannot take the repository's
    /// lease does (`RepositoryService::waited`), and is refused `busy`
    /// naming it, or saying that the index's lock was in the way when none
    /// is at work. Nothing is held while it waits: the lock is taken
    /// before anything is read or written.
    fn write_records_waiting<T>(
        &self,
        root: Option<&Path>,
        write: impl FnOnce(&Transaction<'_>) -> Result<T, ReadError>,
    ) -> Result<T, ReadError> {
        let operation = RepositoryOperation::OpenRegistry;
        let data_directory = self
            .registry_path
            .parent()
            .unwrap_or_else(|| Path::new("."));
        let mut wait = self.start_wait();
        let _cache_guard = loop {
            match cache_write_guard_waiting(
                &self.registry_path,
                data_directory,
                operation,
                self.index_lock_wait,
            ) {
                Ok(guard) => break guard,
                Err(error) => match root {
                    Some(root) if error.kind == RepositoryErrorKind::RepositoryBusy => {
                        match self.waited(root, &mut wait, error) {
                            Waited::Again => {}
                            Waited::Refused(error) => return Err(error.into()),
                        }
                    }
                    _ => return Err(error.into()),
                },
            }
        };
        self.require_index_available(operation, None)?;
        let mut connection = self.open_migrated_registry(operation)?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let value = write(&transaction)?;
        transaction.commit()?;
        Ok(value)
    }

    /// Accepts a request: writes its record as `accepted` with attempt 1
    /// and, in the same transaction, marks the confirmation it presents as
    /// accepted by it. Refused, with nothing written, for a request ID a
    /// record already holds and for a confirmation that is not there to
    /// accept.
    #[doc(hidden)]
    pub fn insert_request(&self, request: &NewRequest) -> Result<InsertRequestOutcome, ReadError> {
        self.insert_request_admitted(None, request, |tx| {
            super::super::context_retirement::pass::require_unreserved(tx, request.request_id)
                .map_err(|_| ReadError::new(ResultCode::RecoveryRequired))
        })
    }

    /// The ordinary acceptance transaction, with a private association hook.
    /// Confirmation acceptance/fault rollback is identical for every binding.
    pub(super) fn insert_request_admitted(
        &self,
        root: Option<&Path>,
        request: &NewRequest,
        admit: impl FnOnce(&Transaction<'_>) -> Result<(), ReadError>,
    ) -> Result<InsertRequestOutcome, ReadError> {
        let now = self.record_time();
        let fails_after_confirmation = request.confirmation.is_some()
            && self
                .should_inject(
                    FailurePoint::AfterConfirmationAcceptance,
                    RepositoryOperation::OpenRegistry,
                    Path::new(request.scope.as_str()),
                )
                .unwrap_or(false);
        self.write_records_waiting(root, |tx| {
            let inserted = insert_request(tx, request, now, fails_after_confirmation)?;
            if inserted == InsertRequestOutcome::Inserted {
                admit(tx)?;
            }
            Ok(inserted)
        })
    }

    /// Accepts a request and finishes it in one transaction with what `write`
    /// wrote, under the exclusive index lock, so the request is absent or
    /// finished and never accepted. `write` gives the result to store and what
    /// the caller answers with. `None`, with nothing written, for a request ID
    /// a record already holds. An `Err` leaves neither the record nor the write.
    pub(super) fn finish_in_one_transaction<T>(
        &self,
        root: Option<&Path>,
        request: &NewRequest,
        write: impl FnOnce(&Transaction<'_>) -> Result<(RequestResult, T), ReadError>,
    ) -> Result<Option<T>, ReadError> {
        let now = self.record_time();
        self.write_records_waiting(root, |transaction| {
            super::super::context_retirement::pass::require_unreserved(
                transaction,
                request.request_id,
            )
            .map_err(|_| ReadError::new(ResultCode::RecoveryRequired))?;
            match insert_request(transaction, request, now, false)? {
                InsertRequestOutcome::Inserted => {}
                InsertRequestOutcome::RequestExists => return Ok(None),
                // A request of this path presents no confirmation.
                InsertRequestOutcome::ConfirmationUnavailable => {
                    return Err(ReadError::new(ResultCode::InternalError));
                }
            }
            let (result, value) = write(transaction)?;
            if !finish_request(transaction, request.request_id, 1, &result, now)? {
                return Err(ReadError::new(ResultCode::InternalError));
            }
            Ok(Some(value))
        })
    }

    /// The record of a request, or `None` when no record holds its ID.
    #[doc(hidden)]
    pub fn request_record(
        &self,
        request_id: RequestId,
    ) -> Result<Option<RequestRecord>, ReadError> {
        self.read_session(RepositoryOperation::Read, |connection| {
            let mut record = read_request(connection, request_id)?;
            if let Some(record) = record.as_mut()
                && let Some((issued, ack)) = super::local_control::counters(connection, request_id)?
            {
                record.cancel_requested = issued > ack;
            }
            Ok(record)
        })
    }

    /// Enters an `accepted` request again: raises its attempt number and
    /// returns the new one, which the caller settles the record with.
    /// `None`, with nothing changed, when no record holds the ID or the
    /// record is `finished`.
    #[doc(hidden)]
    pub fn enter_request(&self, request_id: RequestId) -> Result<Option<u64>, ReadError> {
        self.enter_request_waiting(None, request_id)
    }

    /// `enter_request`, for a request of the repository at `root`: see
    /// `write_records_waiting`.
    pub(super) fn enter_request_waiting(
        &self,
        root: Option<&Path>,
        request_id: RequestId,
    ) -> Result<Option<u64>, ReadError> {
        self.write_records_waiting(root, |transaction| {
            let attempt: Option<i64> = transaction
                .query_row(
                    "UPDATE request_records SET attempt = attempt + 1
                      WHERE request_ulid = ?1 AND state = 'accepted'
                  RETURNING attempt",
                    [request_id.to_string()],
                    |row| row.get(0),
                )
                .optional()?;
            if let Some(attempt) = attempt {
                super::local_control::enter(transaction, &request_id.to_string(), attempt)?;
            }
            attempt
                .map(|attempt| u64::try_from(attempt).map_err(|_| invalid_stored_data()))
                .transpose()
        })
    }

    /// Stores `result` and marks the record `finished`, if the record is
    /// still `accepted` with `attempt`. Returns whether it was; a call
    /// whose attempt another call has since raised changes nothing.
    #[doc(hidden)]
    pub fn finish_request(
        &self,
        request_id: RequestId,
        attempt: u64,
        result: &RequestResult,
    ) -> Result<bool, ReadError> {
        self.settlement_write_fails()?;
        let now = self.record_time();
        self.write_records(|transaction| {
            finish_request(transaction, request_id, attempt, result, now)
        })
    }

    /// Whether a test has this settlement fail before it writes.
    fn settlement_write_fails(&self) -> Result<(), ReadError> {
        if self
            .should_inject(
                FailurePoint::BeforeRequestSettlementWrite,
                RepositoryOperation::Read,
                Path::new(""),
            )
            .unwrap_or(false)
        {
            return Err(ReadError::new(ResultCode::IndexUnavailable));
        }
        Ok(())
    }

    /// Deletes the record, if it is still `accepted` with `attempt`, and
    /// in the same transaction releases the confirmation it accepted.
    /// Returns whether it was; the request ID is then free again.
    #[doc(hidden)]
    pub fn delete_request(&self, request_id: RequestId, attempt: u64) -> Result<bool, ReadError> {
        self.settlement_write_fails()?;
        self.write_records(|transaction| delete_request(transaction, request_id, attempt))
    }

    /// Sets the record's cancellation flag, if the record is still
    /// `accepted`. Returns whether it was. The flag asks and settles
    /// nothing: the request's own call reads it at a safe point.
    pub(super) fn request_cancellation(&self, request_id: RequestId) -> Result<bool, ReadError> {
        self.write_records(|transaction| {
            if super::local_control::counters(transaction,request_id)?.is_some(){
                return Ok(transaction.execute("UPDATE local_context_sync_request_control SET cancel_issued=cancel_issued+1 WHERE request_ulid=?1 AND role IN ('start','resolve') AND EXISTS(SELECT 1 FROM request_records r WHERE r.request_ulid=?1 AND r.state='accepted')",[request_id.to_string()])?==1);
            }
            let asked = transaction.execute(
                "UPDATE request_records SET cancel_requested = 1
                  WHERE request_ulid = ?1 AND state = 'accepted'",
                [request_id.to_string()],
            )?;
            Ok(asked == 1)
        })
    }

    /// Whether the record's cancellation flag is set. Nothing is
    /// changed: a cancellation that is held, and not yet passed on,
    /// stays where a later call finds it.
    pub(in super::super) fn cancellation_requested(
        &self,
        request_id: RequestId,
    ) -> Result<bool, ReadError> {
        if self
            .should_inject(
                FailurePoint::BeforeRequestCancellationRead,
                RepositoryOperation::Read,
                Path::new(""),
            )
            .unwrap_or(false)
        {
            return Err(ReadError::new(ResultCode::IndexUnavailable));
        }
        self.read_session(RepositoryOperation::Read, |connection| {
            if let Some((issued, ack)) = super::local_control::counters(connection, request_id)? {
                return Ok(issued > ack);
            }
            Ok(connection
                .query_row(
                    "SELECT cancel_requested FROM request_records WHERE request_ulid = ?1",
                    [request_id.to_string()],
                    |row| row.get::<_, bool>(0),
                )
                .optional()?
                .unwrap_or(false))
        })
    }

    /// Whether the record's cancellation flag is set, and clears it: the
    /// caller is the request's own call, at a safe point, and passes the
    /// cancellation on to its operation. Nothing is written for a flag
    /// that is not set, which is every safe point of a request nobody
    /// asked to stop.
    pub(super) fn take_cancellation(&self, request_id: RequestId) -> Result<bool, ReadError> {
        let id = request_id.to_string();
        let asked = self.cancellation_requested(request_id)?;
        if !asked {
            return Ok(false);
        }
        self.write_records(|transaction| {
            let taken = transaction.execute(
                "UPDATE request_records SET cancel_requested = 0
                  WHERE request_ulid = ?1 AND cancel_requested = 1",
                [&id],
            )?;
            Ok(taken == 1)
        })
    }

    /// Records a preview. Returns `false`, with nothing written, when a
    /// record already holds the confirmation ID.
    #[doc(hidden)]
    pub fn insert_confirmation(&self, confirmation: &NewConfirmation) -> Result<bool, ReadError> {
        let now = self.record_time();
        self.write_records(|transaction| {
            let inserted = transaction.execute(
                "INSERT INTO confirmation_records (
                    confirmation_ulid, scope_key, command, target, intent_digest,
                    observation_digest, created_at, expires_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT (confirmation_ulid) DO NOTHING",
                params![
                    confirmation.confirmation_id.to_string(),
                    confirmation.scope.as_str(),
                    confirmation.command,
                    confirmation.target,
                    confirmation.intent_digest.to_string(),
                    confirmation.observation_digest,
                    now,
                    confirmation.expires_at
                ],
            )?;
            Ok(inserted == 1)
        })
    }

    /// The record of a confirmation, or `None` when no record holds its
    /// ID.
    #[doc(hidden)]
    pub fn confirmation_record(
        &self,
        confirmation_id: ConfirmationId,
    ) -> Result<Option<ConfirmationRecord>, ReadError> {
        self.read_session(RepositoryOperation::Read, |connection| {
            read_confirmation(connection, confirmation_id)
        })
    }
}

#[cfg(test)]
#[path = "records_tests.rs"]
mod tests;
