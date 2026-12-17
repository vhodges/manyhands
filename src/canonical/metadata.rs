//! The front-matter keys Manyhands owns, and the patch that sets and removes
//! the other (project-defined) keys of an item.
//!
//! A patch is checked with [`MetadataPatch::check`] and applied with
//! [`MetadataPatch::apply`] to an item's `unknown` mapping, which
//! `canonical::serialize_item` writes before Manyhands' own keys.

use std::collections::HashSet;

use serde_json::Value as Json;
use serde_yaml::{Mapping, Value as Yaml};

/// How deep a list or map may be nested in a metadata value, counting the
/// value itself as 1. The read side flags anything deeper.
pub const MAX_METADATA_DEPTH: usize = 64;

/// The prefix of the keys Manyhands reserves for itself.
const OWNED_PREFIX: &str = "manyhands_";

/// The kind of item a patch is written to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MetadataKind {
    Document,
    Ticket,
    Comment,
}

/// `Create` is a ticket or document create and a comment add.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MetadataVerb {
    Create,
    Save,
}

/// What a patch does to one key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MetadataChange {
    Set(Json),
    Remove,
}

/// Ordered changes to an item's project-defined keys. An empty patch changes
/// nothing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MetadataPatch {
    pub entries: Vec<(String, MetadataChange)>,
}

/// Why an entry was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MetadataRefusal {
    /// The key is empty, holds a control character or holds `=`.
    InvalidKey,
    /// Manyhands owns the key for this kind of item.
    OwnedKey,
    /// An earlier entry names the same key.
    RepeatedKey,
    /// A create or an add removes a key.
    RemoveOnCreate,
    /// A top-level set of `null`; a caller who means to remove sends
    /// `Remove`.
    NullSet,
    /// The value nests a list or map deeper than `MAX_METADATA_DEPTH`.
    TooDeep,
    /// The entry, written as YAML and read again, is not equal to itself.
    DoesNotReadBack,
}

/// The first entry a check refuses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MetadataProblem {
    pub key: String,
    pub refusal: MetadataRefusal,
}

/// Keys the parser takes out of `unknown`, or that belong to the
/// relationship keys, for every kind.
const COMMON_KEYS: [&str; 3] = ["id", "manyhands_managed", "manyhands_kind"];
const DOCUMENT_KEYS: [&str; 1] = ["title"];
/// A ticket's own keys. `slug`, `parent` and `deps` are read from the
/// mapping as relationships, and `queue`, `priority`, `assignee`, `worker`
/// and `worker_since` as fields; the rest the parser takes out.
const TICKET_KEYS: [&str; 15] = [
    "title",
    "type",
    "status",
    "project",
    "team",
    "closed_at",
    "closed_by",
    "slug",
    "parent",
    "deps",
    "queue",
    "priority",
    "assignee",
    "worker",
    "worker_since",
];
const COMMENT_KEYS: [&str; 4] = ["item_id", "parent_id", "created_at", "created_by"];

/// A key Manyhands owns for `kind`: the keys `is_never_unknown` names, a
/// comment's `author` (which conflict resolution keeps fixed) and any key
/// with the `manyhands_` prefix.
pub fn is_owned_key(kind: MetadataKind, key: &str) -> bool {
    is_never_unknown(kind, key)
        || (kind == MetadataKind::Comment && key == "author")
        || key.starts_with(OWNED_PREFIX)
}

/// A key named in the owned-key table, without the prefix rule: the keys an
/// item's `unknown_metadata` never holds (`slug`, `parent` and `deps` are
/// read as relationships, the five field keys as fields).
pub fn is_never_unknown(kind: MetadataKind, key: &str) -> bool {
    let named: &[&str] = match kind {
        MetadataKind::Document => &DOCUMENT_KEYS,
        MetadataKind::Ticket => &TICKET_KEYS,
        MetadataKind::Comment => &COMMENT_KEYS,
    };
    COMMON_KEYS.contains(&key) || named.contains(&key)
}

impl MetadataPatch {
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Goes through the entries in order and answers the first failure.
    pub fn check(&self, kind: MetadataKind, verb: MetadataVerb) -> Result<(), MetadataProblem> {
        let mut seen = HashSet::new();
        for (key, change) in &self.entries {
            let refuse = |refusal| MetadataProblem {
                key: key.clone(),
                refusal,
            };
            if key.is_empty() || key.contains('=') || key.chars().any(char::is_control) {
                return Err(refuse(MetadataRefusal::InvalidKey));
            }
            if is_owned_key(kind, key) {
                return Err(refuse(MetadataRefusal::OwnedKey));
            }
            if !seen.insert(key.as_str()) {
                return Err(refuse(MetadataRefusal::RepeatedKey));
            }
            let value = match change {
                MetadataChange::Remove if verb == MetadataVerb::Create => {
                    return Err(refuse(MetadataRefusal::RemoveOnCreate));
                }
                MetadataChange::Remove => continue,
                MetadataChange::Set(Json::Null) => return Err(refuse(MetadataRefusal::NullSet)),
                MetadataChange::Set(value) => value,
            };
            if exceeds_depth(value, 0) {
                return Err(refuse(MetadataRefusal::TooDeep));
            }
            if !reads_back(key, value) {
                return Err(refuse(MetadataRefusal::DoesNotReadBack));
            }
        }
        Ok(())
    }

    /// Applies a checked patch to an item's unknown keys. A new key follows
    /// the existing ones; a different value replaces the stored one in place;
    /// an equal value leaves the stored one as it is, so a hand-ordered
    /// nested map is not reordered; a remove keeps the order of the keys
    /// after it.
    pub fn apply(&self, unknown: &mut Mapping) {
        for (key, change) in &self.entries {
            let key = Yaml::String(key.clone());
            match change {
                MetadataChange::Set(value) => {
                    let value = to_yaml(value);
                    if unknown.get(&key) != Some(&value) {
                        unknown.insert(key, value);
                    }
                }
                MetadataChange::Remove => {
                    unknown.shift_remove(&key);
                }
            }
        }
    }

    /// `[[key,value-or-null],…]`: the entries in order, a remove as `null`,
    /// nested map keys in byte order, no white space. The same request gives
    /// the same text whatever order the caller's maps keep.
    pub fn digest_text(&self) -> String {
        let mut text = String::from("[");
        for (index, (key, change)) in self.entries.iter().enumerate() {
            if index > 0 {
                text.push(',');
            }
            text.push('[');
            text.push_str(&json_text(&Json::String(key.clone())));
            text.push(',');
            match change {
                MetadataChange::Set(value) => write_canonical_json(&mut text, value),
                MetadataChange::Remove => text.push_str("null"),
            }
            text.push(']');
        }
        text.push(']');
        text
    }
}

/// Whether a list or map in `value` is nested deeper than the limit, where
/// `depth` is how many lists and maps enclose `value`. Stops at the limit, so
/// it never recurses further than that.
fn exceeds_depth(value: &Json, depth: usize) -> bool {
    match value {
        Json::Array(values) => {
            depth + 1 > MAX_METADATA_DEPTH
                || values.iter().any(|value| exceeds_depth(value, depth + 1))
        }
        Json::Object(map) => {
            depth + 1 > MAX_METADATA_DEPTH
                || map.values().any(|value| exceeds_depth(value, depth + 1))
        }
        _ => false,
    }
}

/// Whether `{key: value}`, written as YAML and parsed again, is equal to
/// itself.
fn reads_back(key: &str, value: &Json) -> bool {
    let mut entry = Mapping::new();
    entry.insert(Yaml::String(key.to_owned()), to_yaml(value));
    match serde_yaml::to_string(&entry) {
        Ok(text) => {
            serde_yaml::from_str::<Yaml>(&text).is_ok_and(|read| read == Yaml::Mapping(entry))
        }
        Err(_) => false,
    }
}

/// The YAML value of a JSON value. An integer `serde_json` holds as one stays
/// an integer, any other number is a float, and a map is built with its keys
/// in byte order.
fn to_yaml(value: &Json) -> Yaml {
    match value {
        Json::Null => Yaml::Null,
        Json::Bool(value) => Yaml::Bool(*value),
        Json::Number(number) => {
            if let Some(integer) = number.as_i64() {
                Yaml::Number(integer.into())
            } else if let Some(integer) = number.as_u64() {
                Yaml::Number(integer.into())
            } else {
                // `serde_json` numbers are finite; the fallback keeps the
                // function total.
                Yaml::Number(number.as_f64().unwrap_or(0.0).into())
            }
        }
        Json::String(text) => Yaml::String(text.clone()),
        Json::Array(values) => Yaml::Sequence(values.iter().map(to_yaml).collect()),
        Json::Object(map) => {
            let mut entries: Vec<(&String, &Json)> = map.iter().collect();
            entries.sort_by(|left, right| left.0.cmp(right.0));
            Yaml::Mapping(
                entries
                    .into_iter()
                    .map(|(key, value)| (Yaml::String(key.clone()), to_yaml(value)))
                    .collect(),
            )
        }
    }
}

fn json_text(value: &Json) -> String {
    // A `Json` value always serializes.
    serde_json::to_string(value).unwrap_or_default()
}

/// Compact JSON with every map's keys in byte order, whether or not
/// `serde_json` keeps insertion order.
fn write_canonical_json(text: &mut String, value: &Json) {
    match value {
        Json::Array(values) => {
            text.push('[');
            for (index, value) in values.iter().enumerate() {
                if index > 0 {
                    text.push(',');
                }
                write_canonical_json(text, value);
            }
            text.push(']');
        }
        Json::Object(map) => {
            let mut entries: Vec<(&String, &Json)> = map.iter().collect();
            entries.sort_by(|left, right| left.0.cmp(right.0));
            text.push('{');
            for (index, (key, value)) in entries.into_iter().enumerate() {
                if index > 0 {
                    text.push(',');
                }
                text.push_str(&json_text(&Json::String(key.clone())));
                text.push(':');
                write_canonical_json(text, value);
            }
            text.push('}');
        }
        scalar => text.push_str(&json_text(scalar)),
    }
}

#[cfg(test)]
#[path = "metadata_tests.rs"]
mod tests;
