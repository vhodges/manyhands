//! The `take` alternatives of an agent (design Part A, K-4, R-7 to R-9).
//!
//! An alternative is a mapping of conditions, checked key by key so that
//! every fault is a problem at `take[i].<condition>`. It becomes a Cycle 01
//! [`TicketFilter`] plus the two conditions the dispatcher evaluates.

use serde_yaml::{Mapping, Value};

use super::DefinitionProblemCode as Code;
use super::agent::Cross;
use super::workflow::Collector;
use crate::canonical::metadata::{MetadataKind, is_owned_key};
use crate::canonical::{is_valid_identity, is_valid_priority, is_valid_queue};
use crate::repository::{
    ClosureFilter, MetadataMatch, PresenceFilter, ReadinessFilter, TicketFilter,
};

/// One way a ticket may be taken: a ticket matches an agent when it matches
/// any alternative, and an alternative when every condition in it holds.
///
/// `filter` always has `readiness: Some(Ready)` and `closure: Open` (which
/// includes closing tickets; excluding those is the dispatcher's), whether
/// or not the file says `readiness: ready`. `person_commented_since` and
/// `changed_since` are the dispatcher's own conditions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TakeAlternative {
    pub filter: TicketFilter,
    pub person_commented_since: bool,
    pub changed_since: Option<String>,
}

/// The text of a mapping key that is not a string, for a problem's location.
pub(super) fn key_text(key: &Value) -> String {
    match key {
        Value::String(text) => text.clone(),
        other => serde_yaml::to_string(other)
            .map(|text| text.trim().to_owned())
            .unwrap_or_default(),
    }
}

/// `Some(items)` for a non-empty list; otherwise the problem is `key`'s.
fn non_empty_list<'a>(
    value: &'a Value,
    key: &str,
    found: &mut Collector<'_>,
) -> Option<&'a [Value]> {
    match value {
        Value::Sequence(items) if items.is_empty() => {
            found.add(Code::EmptyList, key.to_owned());
            None
        }
        Value::Sequence(items) => Some(items),
        _ => {
            found.add(Code::InvalidValue, key.to_owned());
            None
        }
    }
}

/// The texts of a non-empty list of text; `refuse` names the problem an
/// entry that is text but not acceptable has.
fn texts(
    value: &Value,
    key: &str,
    found: &mut Collector<'_>,
    refuse: impl Fn(&str) -> Option<Code>,
) -> Vec<String> {
    let mut texts = Vec::new();
    let Some(items) = non_empty_list(value, key, found) else {
        return texts;
    };
    for (index, item) in items.iter().enumerate() {
        let at = format!("{key}[{index}]");
        match item.as_str() {
            None => found.add(Code::InvalidValue, at),
            Some(text) => match refuse(text) {
                Some(code) => found.add(code, at),
                None => texts.push(text.to_owned()),
            },
        }
    }
    texts
}

fn priorities(value: &Value, key: &str, found: &mut Collector<'_>) -> Vec<u32> {
    let mut priorities = Vec::new();
    let Some(items) = non_empty_list(value, key, found) else {
        return priorities;
    };
    for (index, item) in items.iter().enumerate() {
        let at = format!("{key}[{index}]");
        let Value::Number(number) = item else {
            found.add(Code::InvalidValue, at);
            continue;
        };
        if let Some(priority) = number.as_u64().filter(|p| is_valid_priority(*p)) {
            priorities.push(u32::try_from(priority).unwrap_or(u32::MAX));
        } else if number.is_i64() || number.is_u64() {
            found.add(Code::InvalidPriority, at);
        } else {
            found.add(Code::InvalidValue, at);
        }
    }
    priorities
}

/// Whether `value` is the boolean `true`; anything else is `invalid_value`.
fn only_true(value: &Value, key: &str, found: &mut Collector<'_>) -> bool {
    let holds = value.as_bool() == Some(true);
    if !holds {
        found.add(Code::InvalidValue, key.to_owned());
    }
    holds
}

fn metadata(value: &Value, key: &str, found: &mut Collector<'_>) -> Vec<MetadataMatch> {
    let mut matches = Vec::new();
    let Value::Mapping(entries) = value else {
        found.add(Code::InvalidValue, key.to_owned());
        return matches;
    };
    if entries.is_empty() {
        found.add(Code::EmptyList, key.to_owned());
    }
    for (name, wanted) in entries {
        let name = key_text(name);
        let at = format!("{key}.{name}");
        if is_owned_key(MetadataKind::Ticket, &name) {
            found.add(Code::OwnedKey, at.clone());
        }
        let text = match wanted {
            Value::String(text) => Some(text.clone()),
            Value::Bool(boolean) => Some(boolean.to_string()),
            Value::Number(number) if number.is_i64() || number.is_u64() => Some(number.to_string()),
            _ => None,
        };
        match text {
            Some(text) => matches.push(MetadataMatch {
                key: name,
                value: Some(text),
            }),
            None => found.add(Code::InvalidValue, at),
        }
    }
    matches
}

/// Reads the alternative `index` of `take`, reporting every fault. The
/// returned alternative is meaningful only when nothing was reported.
pub(super) fn parse_alternative(
    index: usize,
    conditions: &Mapping,
    cross: Option<&Cross<'_>>,
    found: &mut Collector<'_>,
) -> TakeAlternative {
    let mut alternative = TakeAlternative {
        filter: TicketFilter {
            readiness: Some(ReadinessFilter::Ready),
            closure: ClosureFilter::Open,
            ..TicketFilter::default()
        },
        person_commented_since: false,
        changed_since: None,
    };
    let prefix = format!("take[{index}]");
    let mut assignee = false;
    let mut no_assignee = false;
    for (name, value) in conditions {
        let condition = key_text(name);
        let key = format!("{prefix}.{condition}");
        let filter = &mut alternative.filter;
        match name.as_str() {
            Some("queue") => {
                let queues = texts(value, &key, found, |text| {
                    (!is_valid_queue(text)).then_some(Code::InvalidQueue)
                });
                filter.queue = PresenceFilter::AnyOf(queues);
            }
            Some("status") => {
                filter.status = texts(value, &key, found, |text| {
                    cross
                        .is_some_and(|cross| !cross.workflow.statuses.iter().any(|s| s == text))
                        .then_some(Code::UnknownStatus)
                });
            }
            Some("type") => filter.ticket_type = texts(value, &key, found, non_empty),
            Some("project") => filter.project = texts(value, &key, found, non_empty),
            Some("team") => filter.team = texts(value, &key, found, non_empty),
            Some("assignee") => {
                assignee = true;
                let identities = texts(value, &key, found, |text| {
                    (!is_valid_identity(text)).then_some(Code::InvalidIdentity)
                });
                filter.assignee = PresenceFilter::AnyOf(identities);
            }
            Some("no_assignee") => {
                no_assignee = only_true(value, &key, found);
                if no_assignee {
                    filter.assignee = PresenceFilter::Absent;
                }
            }
            Some("priority") => filter.priority = priorities(value, &key, found),
            Some("readiness") => {
                // Every alternative is ready; `blocked` is not a condition.
                if value.as_str() != Some("ready") {
                    found.add(Code::InvalidValue, key);
                }
            }
            Some("metadata") => filter.metadata = metadata(value, &key, found),
            Some("person_commented_since") => {
                alternative.person_commented_since = only_true(value, &key, found);
            }
            Some("changed_since") => match value.as_str() {
                None => found.add(Code::InvalidValue, key),
                Some(agent) => {
                    if cross.is_some_and(|cross| !cross.agents.iter().any(|a| a == agent)) {
                        found.add(Code::UnknownAgent, key);
                    }
                    alternative.changed_since = Some(agent.to_owned());
                }
            },
            _ => found.add(Code::UnknownKey, key),
        }
    }
    if assignee && no_assignee {
        found.add(Code::ConflictingConditions, format!("{prefix}.no_assignee"));
    }
    alternative
}

/// A text that is not empty.
fn non_empty(text: &str) -> Option<Code> {
    text.is_empty().then_some(Code::InvalidValue)
}
