//! A ticket's `queue`, `priority`, `assignee`, `worker` and `worker_since`.

use serde_yaml::Value;
use time::OffsetDateTime;

use super::Ticket;

/// The most a `priority` may be.
pub const PRIORITY_MAX: u32 = 2_147_483_647;

/// The most bytes an identity is written with.
const IDENTITY_LIMIT: usize = 256;

/// A ticket's five field keys, as far as they are valid.
///
/// A value that is not valid is left out of its field and listed in
/// `problems`, at most once per code and in the order queue, priority,
/// assignee, worker; none of them makes the ticket nonconforming.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct TicketFields {
    pub queue: Option<String>,
    pub priority: Option<u32>,
    pub assignee: Option<String>,
    pub worker: Option<WorkerRecord>,
    pub problems: Vec<FieldProblemCode>,
}

/// Who holds a ticket, and since when.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WorkerRecord {
    pub worker: String,
    pub since: OffsetDateTime,
}

/// Why a field value was ignored.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FieldProblemCode {
    /// `queue` is not a non-empty string without a control character.
    InvalidQueue,
    /// `priority` is not an integer from 0 to `PRIORITY_MAX`.
    InvalidPriority,
    /// `assignee` is not an identity.
    InvalidAssignee,
    /// `worker` is not an identity, `worker_since` is not an RFC 3339 UTC
    /// string, or only one of the two is present.
    InvalidWorker,
}

impl FieldProblemCode {
    pub const ALL: [Self; 4] = [
        Self::InvalidQueue,
        Self::InvalidPriority,
        Self::InvalidAssignee,
        Self::InvalidWorker,
    ];
}

/// Reads the field keys from `ticket.unknown`, which is left as it is.
///
/// A key whose value is YAML null is read as an absent key. `priority` is
/// the integer YAML makes of the plain scalar (`+1`, `0x1`, `0o1`, `0b1`
/// and `-0` are integers); a quoted number, a float, a boolean and a
/// negative number are invalid. The worker record needs `worker` and
/// `worker_since` together.
pub fn ticket_fields(ticket: &Ticket) -> TicketFields {
    let mut fields = TicketFields::default();
    let value = |key: &str| ticket.unknown.get(key).filter(|value| !value.is_null());

    if let Some(value) = value("queue") {
        match value.as_str().filter(|text| is_valid_queue(text)) {
            Some(queue) => fields.queue = Some(queue.to_owned()),
            None => fields.problems.push(FieldProblemCode::InvalidQueue),
        }
    }
    if let Some(value) = value("priority") {
        match value
            .as_u64()
            .filter(|priority| is_valid_priority(*priority))
            .and_then(|priority| u32::try_from(priority).ok())
        {
            Some(priority) => fields.priority = Some(priority),
            None => fields.problems.push(FieldProblemCode::InvalidPriority),
        }
    }
    if let Some(value) = value("assignee") {
        match value.as_str().filter(|text| is_valid_identity(text)) {
            Some(assignee) => fields.assignee = Some(assignee.to_owned()),
            None => fields.problems.push(FieldProblemCode::InvalidAssignee),
        }
    }
    match (value("worker"), value("worker_since")) {
        (None, None) => {}
        (Some(worker), Some(since)) => match worker_record(worker, since) {
            Some(record) => fields.worker = Some(record),
            None => fields.problems.push(FieldProblemCode::InvalidWorker),
        },
        _ => fields.problems.push(FieldProblemCode::InvalidWorker),
    }
    fields
}

fn worker_record(worker: &Value, since: &Value) -> Option<WorkerRecord> {
    let worker = worker.as_str().filter(|text| is_valid_identity(text))?;
    let since = super::utc_time(since.as_str()?)?;
    Some(WorkerRecord {
        worker: worker.to_owned(),
        since,
    })
}

/// Whether `text` is a queue name: not empty, no control character.
pub fn is_valid_queue(text: &str) -> bool {
    !text.is_empty() && !text.chars().any(char::is_control)
}

/// Whether `value` is a priority: at most `PRIORITY_MAX`.
pub fn is_valid_priority(value: u64) -> bool {
    value <= u64::from(PRIORITY_MAX)
}

/// Whether `text` is an identity, `name <address>`: at most 256 bytes, split
/// at its first `" <"`, a name and an address that are each not empty and
/// hold no `<`, `>`, control character, or leading or trailing whitespace,
/// and an address that holds exactly one `@`.
pub fn is_valid_identity(text: &str) -> bool {
    if text.len() > IDENTITY_LIMIT {
        return false;
    }
    let Some((name, address)) = text
        .strip_suffix('>')
        .and_then(|rest| rest.split_once(" <"))
    else {
        return false;
    };
    [name, address].into_iter().all(|part| {
        !part.is_empty()
            && !part.contains(['<', '>'])
            && !part.chars().any(char::is_control)
            && part.trim() == part
    }) && address.matches('@').count() == 1
}

#[cfg(test)]
#[path = "fields_tests.rs"]
mod tests;
