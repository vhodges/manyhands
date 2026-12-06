//! The workflow: `.manyhands/factory/workflow.toml`.
//!
//! The file is parsed into a `toml::Table` and checked key by key (design
//! R-33), so that every fault is a problem with its dotted location
//! (`queue[0].owner`, `actions.review_ready`), not only the first.

use std::collections::{BTreeMap, BTreeSet};

use toml::{Table, Value};

use super::{DefinitionProblem, DefinitionProblemCode as Code};
use crate::canonical::{is_valid_identity, is_valid_queue};

/// The keys a workflow may have at its top level.
const KEYS: [&str; 7] = [
    "statuses",
    "approval",
    "reserved_statuses",
    "reserved_fields",
    "serves",
    "queue",
    "actions",
];
/// The ticket fields that are reserved whatever `reserved_fields` says.
const ALWAYS_RESERVED_FIELDS: [&str; 4] = ["queue", "assignee", "worker", "worker_since"];

/// What a status's action does when a ticket reaches it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Close,
    Notify,
}

impl Action {
    fn parse(text: &str) -> Option<Self> {
        match text {
            "close" => Some(Self::Close),
            "notify" => Some(Self::Notify),
            _ => None,
        }
    }
}

/// A `[[queue]]` table: a queue's name and its owner's identity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueueDefinition {
    pub name: String,
    pub owner: String,
}

/// A parsed, valid workflow. `serves` is as written; governance normalises
/// the URLs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Workflow {
    pub statuses: Vec<String>,
    pub approval: String,
    pub reserved_statuses: Vec<String>,
    pub reserved_fields: Vec<String>,
    pub serves: Vec<String>,
    pub queues: Vec<QueueDefinition>,
    pub actions: BTreeMap<String, Action>,
}

impl Workflow {
    /// The approval status and `reserved_statuses`.
    pub fn is_reserved_status(&self, status: &str) -> bool {
        status == self.approval || self.reserved_statuses.iter().any(|s| s == status)
    }

    /// `queue`, `assignee`, `worker`, `worker_since` and `reserved_fields`.
    pub fn is_reserved_field(&self, field: &str) -> bool {
        ALWAYS_RESERVED_FIELDS.contains(&field) || self.reserved_fields.iter().any(|f| f == field)
    }

    pub fn action_for(&self, status: &str) -> Option<Action> {
        self.actions.get(status).copied()
    }

    /// The one status `close` is attached to.
    pub fn close_status(&self) -> Option<&str> {
        self.actions
            .iter()
            .find(|(_, action)| **action == Action::Close)
            .map(|(status, _)| status.as_str())
    }
}

/// The problems of one file, as they are found.
pub(super) struct Collector<'a> {
    pub(super) path: &'a str,
    pub(super) problems: Vec<DefinitionProblem>,
}

impl Collector<'_> {
    pub(super) fn add(&mut self, code: Code, key: impl Into<Option<String>>) {
        self.problems.push(DefinitionProblem {
            path: self.path.to_owned(),
            code,
            key: key.into(),
        });
    }
}

/// Parses `text`, the content of the workflow at `path`. Every fault is
/// returned, in the order of the keys checked: unknown keys, `statuses`,
/// `approval`, `reserved_statuses`, `reserved_fields`, `serves`, `queue`,
/// `actions`.
pub fn parse_workflow(path: &str, text: &str) -> Result<Workflow, Vec<DefinitionProblem>> {
    let mut found = Collector {
        path,
        problems: Vec::new(),
    };
    let Ok(table) = text.parse::<Table>() else {
        found.add(Code::MalformedToml, None);
        return Err(found.problems);
    };
    for key in table.keys().filter(|key| !KEYS.contains(&key.as_str())) {
        found.add(Code::UnknownKey, key.clone());
    }
    let statuses = statuses(&table, &mut found);
    // Membership checks have a list to check against only when `statuses`
    // gave at least one valid status; otherwise its own problem is enough.
    let known = !statuses.is_empty();
    let approval = approval(&table, &statuses, known, &mut found);
    let reserved_statuses = reserved_statuses(&table, &statuses, known, &mut found);
    let reserved_fields = reserved_fields(&table, &mut found);
    let serves = serves(&table, &mut found);
    let queues = queues(&table, &mut found);
    let actions = actions(
        &table,
        &statuses,
        known,
        |status| {
            approval.as_deref() == Some(status) || reserved_statuses.iter().any(|s| s == status)
        },
        &mut found,
    );
    if !found.problems.is_empty() {
        return Err(found.problems);
    }
    Ok(Workflow {
        statuses,
        approval: approval.unwrap_or_default(),
        reserved_statuses,
        reserved_fields,
        serves,
        queues,
        actions,
    })
}

/// A status, a field or a queue's text: not empty, no control character.
fn is_plain_text(text: &str) -> bool {
    !text.is_empty() && !text.chars().any(char::is_control)
}

/// `Some(items)` when `value` is a list; otherwise the problem is `key`'s.
fn list<'a>(value: &'a Value, key: &str, found: &mut Collector<'_>) -> Option<&'a [Value]> {
    match value {
        Value::Array(items) => Some(items),
        _ => {
            found.add(Code::InvalidValue, key.to_owned());
            None
        }
    }
}

fn statuses(table: &Table, found: &mut Collector<'_>) -> Vec<String> {
    let mut statuses: Vec<String> = Vec::new();
    match table.get("statuses") {
        None => found.add(Code::MissingKey, "statuses".to_owned()),
        Some(value) => {
            let Some(items) = list(value, "statuses", found) else {
                return statuses;
            };
            if items.is_empty() {
                found.add(Code::EmptyList, "statuses".to_owned());
            }
            for (index, item) in items.iter().enumerate() {
                let key = format!("statuses[{index}]");
                match item.as_str().filter(|text| is_plain_text(text)) {
                    None => found.add(Code::InvalidValue, key),
                    Some(text) if statuses.iter().any(|status| status == text) => {
                        found.add(Code::DuplicateValue, key);
                    }
                    Some(text) => statuses.push(text.to_owned()),
                }
            }
        }
    }
    statuses
}

fn approval(
    table: &Table,
    statuses: &[String],
    known: bool,
    found: &mut Collector<'_>,
) -> Option<String> {
    let Some(value) = table.get("approval") else {
        found.add(Code::MissingKey, "approval".to_owned());
        return None;
    };
    let Some(text) = value.as_str().filter(|text| is_plain_text(text)) else {
        found.add(Code::InvalidValue, "approval".to_owned());
        return None;
    };
    if known && !statuses.iter().any(|status| status == text) {
        found.add(Code::UnknownStatus, "approval".to_owned());
    }
    Some(text.to_owned())
}

fn reserved_statuses(
    table: &Table,
    statuses: &[String],
    known: bool,
    found: &mut Collector<'_>,
) -> Vec<String> {
    let mut reserved = Vec::new();
    let Some(items) = table
        .get("reserved_statuses")
        .and_then(|value| list(value, "reserved_statuses", found))
    else {
        return reserved;
    };
    for (index, item) in items.iter().enumerate() {
        let key = format!("reserved_statuses[{index}]");
        match item.as_str() {
            None => found.add(Code::InvalidValue, key),
            Some(text) if known && !statuses.iter().any(|status| status == text) => {
                found.add(Code::UnknownStatus, key);
            }
            Some(text) => reserved.push(text.to_owned()),
        }
    }
    reserved
}

fn reserved_fields(table: &Table, found: &mut Collector<'_>) -> Vec<String> {
    let mut fields = Vec::new();
    let Some(items) = table
        .get("reserved_fields")
        .and_then(|value| list(value, "reserved_fields", found))
    else {
        return fields;
    };
    for (index, item) in items.iter().enumerate() {
        match item
            .as_str()
            .filter(|text| is_plain_text(text) && !text.contains('='))
        {
            Some(text) => fields.push(text.to_owned()),
            None => found.add(Code::InvalidValue, format!("reserved_fields[{index}]")),
        }
    }
    fields
}

/// The text `host[:port]/path` two `serves` URLs are compared by: the form
/// governance gives a URL (the user dropped, the host lowercased, port 22
/// dropped, slashes and one `.git` trimmed, the path's case kept).
fn comparable_url(text: &str) -> Option<String> {
    if text.chars().any(char::is_control) {
        return None;
    }
    let location = crate::forge::parse(text)?;
    Some(match location.port.filter(|port| *port != 22) {
        Some(port) => format!("{}:{port}/{}", location.host, location.path),
        None => format!("{}/{}", location.host, location.path),
    })
}

fn serves(table: &Table, found: &mut Collector<'_>) -> Vec<String> {
    let mut serves = Vec::new();
    let Some(items) = table
        .get("serves")
        .and_then(|value| list(value, "serves", found))
    else {
        return serves;
    };
    let mut seen = BTreeSet::new();
    for (index, item) in items.iter().enumerate() {
        let key = format!("serves[{index}]");
        let Some(text) = item.as_str() else {
            found.add(Code::InvalidValue, key);
            continue;
        };
        match comparable_url(text) {
            None => found.add(Code::InvalidUrl, key),
            Some(url) => {
                if seen.insert(url) {
                    serves.push(text.to_owned());
                } else {
                    found.add(Code::DuplicateValue, key);
                }
            }
        }
    }
    serves
}

fn queues(table: &Table, found: &mut Collector<'_>) -> Vec<QueueDefinition> {
    let mut queues: Vec<QueueDefinition> = Vec::new();
    // Every valid name seen, whether or not its table is otherwise valid.
    let mut names: BTreeSet<&str> = BTreeSet::new();
    let Some(items) = table
        .get("queue")
        .and_then(|value| list(value, "queue", found))
    else {
        return queues;
    };
    for (index, item) in items.iter().enumerate() {
        let Value::Table(queue) = item else {
            found.add(Code::InvalidValue, format!("queue[{index}]"));
            continue;
        };
        for key in queue
            .keys()
            .filter(|key| !["name", "owner"].contains(&key.as_str()))
        {
            found.add(Code::UnknownKey, format!("queue[{index}].{key}"));
        }
        let name_key = format!("queue[{index}].name");
        let name = match queue.get("name") {
            None => {
                found.add(Code::MissingKey, name_key);
                None
            }
            Some(value) => match value.as_str().filter(|text| is_valid_queue(text)) {
                None => {
                    found.add(Code::InvalidQueue, name_key);
                    None
                }
                Some(text) if !names.insert(text) => {
                    found.add(Code::DuplicateValue, name_key);
                    None
                }
                Some(text) => Some(text.to_owned()),
            },
        };
        let owner_key = format!("queue[{index}].owner");
        let owner = match queue.get("owner") {
            None => {
                found.add(Code::MissingKey, owner_key);
                None
            }
            Some(value) => match value.as_str().filter(|text| is_valid_identity(text)) {
                None => {
                    found.add(Code::InvalidIdentity, owner_key);
                    None
                }
                Some(text) => Some(text.to_owned()),
            },
        };
        if let (Some(name), Some(owner)) = (name, owner) {
            queues.push(QueueDefinition { name, owner });
        }
    }
    queues
}

fn actions(
    table: &Table,
    statuses: &[String],
    known: bool,
    is_reserved: impl Fn(&str) -> bool,
    found: &mut Collector<'_>,
) -> BTreeMap<String, Action> {
    let mut actions = BTreeMap::new();
    let Some(value) = table.get("actions") else {
        return actions;
    };
    let Value::Table(entries) = value else {
        found.add(Code::InvalidValue, "actions".to_owned());
        return actions;
    };
    let mut closes = false;
    for (status, value) in entries {
        let key = format!("actions.{status}");
        let listed = statuses.iter().any(|s| s == status);
        if known && !listed {
            found.add(Code::UnknownStatus, key.clone());
        }
        let Some(action) = value.as_str().and_then(Action::parse) else {
            found.add(Code::InvalidValue, key);
            continue;
        };
        if action == Action::Close && (!known || listed) {
            if is_reserved(status) {
                // A refused `close` is not the one `close`.
                found.add(Code::CloseOnReserved, key);
                continue;
            }
            if closes {
                found.add(Code::DuplicateClose, key);
                continue;
            }
            closes = true;
        }
        actions.insert(status.clone(), action);
    }
    actions
}
