//! The pure half of a definition write (design Part D steps 4 and 5): the new
//! bytes of one file from its current bytes, or a refusal.
//!
//! Nothing here reads or writes a disk or a repository. The caller (Task 6)
//! supplies the file's bytes at the commit it writes onto, commits what is
//! returned, and checks the produced file against Part A's rules; this
//! function does not validate the values it is given, only that it can edit
//! the file it is given (design R-36).

use serde_yaml::{Mapping, Value};
use toml_edit::{ImDocument, Item, Table};

use super::agent::{is_valid_name, split_front_matter};
use super::read::{AGENTS_DIRECTORY, WORKFLOW_PATH};
use crate::canonical::{is_valid_identity, is_valid_queue};
use crate::results::ResultCode;

/// One of the four definition writes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DefinitionWrite {
    AgentAdd(AgentFields),
    /// `observation` is the digest `agent show` reported; the caller checks it
    /// against the base (`external_change`), this function does not.
    AgentSave {
        name: String,
        observation: String,
        patch: AgentPatch,
    },
    QueueAdd {
        name: String,
        owner: String,
    },
    QueueSave {
        name: String,
        owner: String,
    },
}

/// A whole agent, as `agent add` is given it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentFields {
    pub name: String,
    pub harness: String,
    pub model: Option<String>,
    pub may_set: Option<Vec<String>>,
    pub take: Vec<TakeInput>,
    pub body: String,
}

/// What `agent save` changes; `None` leaves a member as the file has it. For
/// `model` and `may_set`, `Some(None)` is `null` in the input: the key is
/// removed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AgentPatch {
    pub harness: Option<String>,
    pub model: Option<Option<String>>,
    pub may_set: Option<Option<Vec<String>>>,
    pub take: Option<Vec<TakeInput>>,
    pub body: Option<String>,
}

/// A metadata condition's value: a string, an integer or a boolean.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MetadataValue {
    Text(String),
    Integer(i64),
    Boolean(bool),
}

/// One `{key, value}` pair of a `metadata` condition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MetadataPair {
    pub key: String,
    pub value: MetadataValue,
}

/// One `take` alternative as the JSON input carries it: each condition is
/// given or not, and nothing is validated here (ruling 0-4). `priority` is
/// signed so that an out-of-range value reaches the check that refuses it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TakeInput {
    pub queue: Option<Vec<String>>,
    pub status: Option<Vec<String>>,
    pub ticket_type: Option<Vec<String>>,
    pub project: Option<Vec<String>>,
    pub team: Option<Vec<String>>,
    pub assignee: Option<Vec<String>>,
    pub no_assignee: Option<bool>,
    pub priority: Option<Vec<i64>>,
    pub readiness: Option<String>,
    pub metadata: Option<Vec<MetadataPair>>,
    pub person_commented_since: Option<bool>,
    pub changed_since: Option<String>,
}

/// What a write comes to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WriteResult {
    /// The file already is what the write would make it.
    Unchanged,
    Bytes(Vec<u8>),
}

/// Why a write cannot be made: a result code (`occupied_path`,
/// `path_not_found` or `invalid_input`) and a short reason.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DefinitionWriteRefusal {
    pub code: ResultCode,
    pub reason: &'static str,
}

fn refuse<T>(code: ResultCode, reason: &'static str) -> Result<T, DefinitionWriteRefusal> {
    Err(DefinitionWriteRefusal { code, reason })
}

/// The repository path of the file `write` edits; `invalid_input` for an
/// agent whose name is not a valid agent name (it would name another path).
pub fn definition_path(write: &DefinitionWrite) -> Result<String, DefinitionWriteRefusal> {
    match write {
        DefinitionWrite::AgentAdd(AgentFields { name, .. })
        | DefinitionWrite::AgentSave { name, .. } => {
            if is_valid_name(name) {
                Ok(format!("{AGENTS_DIRECTORY}/{name}.md"))
            } else {
                refuse(ResultCode::InvalidInput, "the agent's name is not valid")
            }
        }
        DefinitionWrite::QueueAdd { .. } | DefinitionWrite::QueueSave { .. } => {
            Ok(WORKFLOW_PATH.to_owned())
        }
    }
}

/// The checks of the write's own form, before any base is looked at: the
/// names and the owner are valid, and no `metadata` condition names a key
/// twice (a mapping would keep one of them silently).
fn check_form(write: &DefinitionWrite) -> Result<(), DefinitionWriteRefusal> {
    definition_path(write)?;
    let take = match write {
        DefinitionWrite::AgentAdd(fields) => Some(fields.take.as_slice()),
        DefinitionWrite::AgentSave { patch, .. } => patch.take.as_deref(),
        DefinitionWrite::QueueAdd { name, owner } | DefinitionWrite::QueueSave { name, owner } => {
            if !is_valid_queue(name) {
                return refuse(ResultCode::InvalidInput, "the queue's name is not valid");
            }
            if !is_valid_identity(owner) {
                return refuse(ResultCode::InvalidInput, "the owner is not an identity");
            }
            None
        }
    };
    for alternative in take.unwrap_or_default() {
        let mut keys = std::collections::BTreeSet::new();
        for pair in alternative.metadata.iter().flatten() {
            if !keys.insert(pair.key.as_str()) {
                return refuse(
                    ResultCode::InvalidInput,
                    "a metadata condition names a key twice",
                );
            }
        }
    }
    Ok(())
}

/// The checks of `write`'s own form, which need no base: the names and the
/// owner are valid, and no `metadata` condition names a key twice. A refusal
/// is `invalid_input`. Made before a request is accepted.
pub fn check_definition_form(write: &DefinitionWrite) -> Result<(), DefinitionWriteRefusal> {
    check_form(write)
}

/// The new bytes of the file `write` edits, from its current bytes `base`
/// (`None` when it is absent).
///
/// `Unchanged` when the bytes would not change. Refusals: `occupied_path`
/// (an add of something that is there, differently), `path_not_found` (a
/// save of something that is not there) and `invalid_input` (a write that
/// is not well formed, or a base this function cannot edit).
pub fn apply_definition_write(
    base: Option<&[u8]>,
    write: &DefinitionWrite,
) -> Result<WriteResult, DefinitionWriteRefusal> {
    check_form(write)?;
    match write {
        DefinitionWrite::AgentAdd(fields) => {
            let bytes = agent_file(
                Value::String(fields.harness.clone()),
                fields.model.clone().map(Value::String),
                fields.may_set.as_deref().map(strings),
                Some(takes(&fields.take)),
                &fields.body,
            );
            match base {
                None => Ok(WriteResult::Bytes(bytes)),
                Some(base) if base == bytes => Ok(WriteResult::Unchanged),
                Some(_) => refuse(ResultCode::OccupiedPath, "the agent file is there"),
            }
        }
        DefinitionWrite::AgentSave { patch, .. } => {
            let Some(base) = base else {
                return refuse(ResultCode::PathNotFound, "the agent file is not there");
            };
            let bytes = save_agent(base, patch)?;
            Ok(changed(base, bytes))
        }
        DefinitionWrite::QueueAdd { name, owner } => {
            let text = workflow_text(base)?;
            let document = parse_workflow(text)?;
            let queues = queue_tables(&document)?;
            match position(&queues, name) {
                Some(index) if owner_of(queues[index]) == Some(owner) => Ok(WriteResult::Unchanged),
                Some(_) => refuse(ResultCode::OccupiedPath, "the queue is there"),
                None => Ok(WriteResult::Bytes(
                    append_queue(text, queues.last().is_some(), &document, name, owner)
                        .into_bytes(),
                )),
            }
        }
        DefinitionWrite::QueueSave { name, owner } => {
            let text = workflow_text(base)?;
            let document = parse_workflow(text)?;
            let queues = queue_tables(&document)?;
            let Some(index) = position(&queues, name) else {
                return refuse(ResultCode::PathNotFound, "the queue is not there");
            };
            let bytes = set_owner(text, queues[index], owner).into_bytes();
            Ok(changed(text.as_bytes(), bytes))
        }
    }
}

/// `Unchanged` when `bytes` is `base`.
fn changed(base: &[u8], bytes: Vec<u8>) -> WriteResult {
    if bytes == base {
        WriteResult::Unchanged
    } else {
        WriteResult::Bytes(bytes)
    }
}

// ---- agents -------------------------------------------------------------

/// The keys of an agent's front matter, in the order they are written.
const AGENT_KEYS: [&str; 5] = ["harness", "model", "may_set", "take_status", "take"];

/// Applies `patch` to the agent file `base`, in canonical form. The members
/// the patch leaves alone keep what the file has, as written; a file with a
/// key other than these is refused, since a save would drop it (comments
/// are the one thing a save loses, design R-24). `take_status` is kept as the
/// file has it: a patch does not set it.
fn save_agent(base: &[u8], patch: &AgentPatch) -> Result<Vec<u8>, DefinitionWriteRefusal> {
    let invalid = |reason| refuse(ResultCode::InvalidInput, reason);
    let Ok(text) = std::str::from_utf8(base) else {
        return invalid("the agent file is not UTF-8");
    };
    let Ok((front, body)) = split_front_matter(text) else {
        return invalid("the agent file has no front matter");
    };
    let Ok(Value::Mapping(mapping)) = serde_yaml::from_str::<Value>(front) else {
        return invalid("the agent file's front matter is not a mapping");
    };
    if mapping
        .keys()
        .any(|key| !key.as_str().is_some_and(|key| AGENT_KEYS.contains(&key)))
    {
        return invalid("the agent file's front matter has a key a save would drop");
    }
    let harness = match &patch.harness {
        Some(harness) => Some(Value::String(harness.clone())),
        None => mapping.get("harness").cloned(),
    };
    let model = match &patch.model {
        Some(model) => model.clone().map(Value::String),
        None => mapping.get("model").cloned(),
    };
    let may_set = match &patch.may_set {
        Some(may_set) => may_set.as_deref().map(strings),
        None => mapping.get("may_set").cloned(),
    };
    let take = match &patch.take {
        Some(take) => Some(takes(take)),
        None => mapping.get("take").cloned(),
    };
    let take_status = mapping.get("take_status").cloned();
    Ok(canonical(
        harness,
        model,
        may_set,
        take_status,
        take,
        patch.body.as_deref().unwrap_or(body),
    ))
}

/// A canonical agent file (design R-24).
fn agent_file(
    harness: Value,
    model: Option<Value>,
    may_set: Option<Value>,
    take: Option<Value>,
    body: &str,
) -> Vec<u8> {
    canonical(Some(harness), model, may_set, None, take, body)
}

/// The front matter in the order `harness`, `model`, `may_set`, `take_status`, `take` (a
/// member that is absent is left out), `---`, then `body` as given.
fn canonical(
    harness: Option<Value>,
    model: Option<Value>,
    may_set: Option<Value>,
    take_status: Option<Value>,
    take: Option<Value>,
    body: &str,
) -> Vec<u8> {
    let mut front = Mapping::new();
    for (key, value) in [
        ("harness", harness),
        ("model", model),
        ("may_set", may_set),
        ("take_status", take_status),
        ("take", take),
    ] {
        if let Some(value) = value {
            front.insert(Value::String(key.to_owned()), value);
        }
    }
    let mut text = String::from("---\n");
    if !front.is_empty() {
        text.push_str(&serde_yaml::to_string(&front).expect("a mapping of plain values"));
    }
    text.push_str("---\n");
    text.push_str(body);
    text.into_bytes()
}

fn strings(items: &[String]) -> Value {
    Value::Sequence(items.iter().cloned().map(Value::String).collect())
}

fn takes(alternatives: &[TakeInput]) -> Value {
    Value::Sequence(alternatives.iter().map(alternative).collect())
}

/// One alternative as the YAML mapping of Part A, its conditions in the order
/// of the design's table; `metadata` is a mapping.
fn alternative(input: &TakeInput) -> Value {
    let mut conditions = Mapping::new();
    let mut put = |key: &str, value: Option<Value>| {
        if let Some(value) = value {
            conditions.insert(Value::String(key.to_owned()), value);
        }
    };
    put("queue", input.queue.as_deref().map(strings));
    put("status", input.status.as_deref().map(strings));
    put("type", input.ticket_type.as_deref().map(strings));
    put("project", input.project.as_deref().map(strings));
    put("team", input.team.as_deref().map(strings));
    put("assignee", input.assignee.as_deref().map(strings));
    put("no_assignee", input.no_assignee.map(Value::Bool));
    put(
        "priority",
        input.priority.as_ref().map(|priorities| {
            Value::Sequence(
                priorities
                    .iter()
                    .map(|p| Value::Number((*p).into()))
                    .collect(),
            )
        }),
    );
    put("readiness", input.readiness.clone().map(Value::String));
    put(
        "metadata",
        input.metadata.as_ref().map(|pairs| {
            let mut entries = Mapping::new();
            for pair in pairs {
                let value = match &pair.value {
                    MetadataValue::Text(text) => Value::String(text.clone()),
                    MetadataValue::Integer(number) => Value::Number((*number).into()),
                    MetadataValue::Boolean(boolean) => Value::Bool(*boolean),
                };
                entries.insert(Value::String(pair.key.clone()), value);
            }
            Value::Mapping(entries)
        }),
    );
    put(
        "person_commented_since",
        input.person_commented_since.map(Value::Bool),
    );
    put(
        "changed_since",
        input.changed_since.clone().map(Value::String),
    );
    Value::Mapping(conditions)
}

// ---- queues -------------------------------------------------------------
//
// The workflow is edited as text, at the byte offsets `toml_edit` reports for
// what it parsed, so that every other byte of the file stays as it was:
// comments, layout and line endings included (design R-24).

/// The workflow's text; `path_not_found` when it is absent and
/// `invalid_input` when it is not UTF-8.
fn workflow_text(base: Option<&[u8]>) -> Result<&str, DefinitionWriteRefusal> {
    let Some(base) = base else {
        return refuse(ResultCode::PathNotFound, "the workflow is not there");
    };
    match std::str::from_utf8(base) {
        Ok(text) => Ok(text),
        Err(_) => refuse(ResultCode::InvalidInput, "the workflow is not UTF-8"),
    }
}

fn parse_workflow(text: &str) -> Result<ImDocument<&str>, DefinitionWriteRefusal> {
    match ImDocument::parse(text) {
        Ok(document) => Ok(document),
        Err(_) => refuse(ResultCode::InvalidInput, "the workflow is not TOML"),
    }
}

/// The `[[queue]]` tables (none when the workflow has no `queue`);
/// `invalid_input` when its queues are written any other way.
fn queue_tables<'a>(
    document: &'a ImDocument<&str>,
) -> Result<Vec<&'a Table>, DefinitionWriteRefusal> {
    match document.get("queue") {
        None => Ok(Vec::new()),
        Some(Item::ArrayOfTables(tables)) => {
            let plain = tables.iter().all(|table| {
                table.get("name").is_some_and(Item::is_str)
                    && table
                        .iter()
                        .all(|(key, item)| matches!(key, "name" | "owner") && item.is_value())
            });
            if plain {
                Ok(tables.iter().collect())
            } else {
                refuse(
                    ResultCode::InvalidInput,
                    "a [[queue]] table has no name, or has more than a name and an owner",
                )
            }
        }
        Some(_) => refuse(
            ResultCode::InvalidInput,
            "the workflow's queues are not [[queue]] tables",
        ),
    }
}

fn position(queues: &[&Table], name: &str) -> Option<usize> {
    queues
        .iter()
        .position(|table| table.get("name").and_then(Item::as_str) == Some(name))
}

fn owner_of(table: &Table) -> Option<&str> {
    table.get("owner").and_then(Item::as_str)
}

/// `text` as a TOML string, quoted and escaped.
fn quoted(text: &str) -> String {
    toml_edit::Value::from(text).to_string()
}

/// The line ending the file uses: CRLF when it has any, else LF.
fn line_ending(text: &str) -> &'static str {
    if text.contains("\r\n") { "\r\n" } else { "\n" }
}

/// The offset after the line that holds `offset`, its terminator included
/// (the text's end when the line has none).
fn after_line(text: &str, offset: usize) -> usize {
    text[offset..]
        .find('\n')
        .map_or(text.len(), |newline| offset + newline + 1)
}

/// The text with the lines `lines` (each ended by the file's line ending)
/// inserted after the line that holds `offset`; a missing final line ending
/// is supplied first.
fn insert_after_line(text: &str, offset: usize, lines: &[String]) -> String {
    let eol = line_ending(text);
    let at = after_line(text, offset);
    let mut out = String::from(&text[..at]);
    if !out.is_empty() && !out.ends_with('\n') {
        out.push_str(eol);
    }
    for line in lines {
        out.push_str(line);
        out.push_str(eol);
    }
    out.push_str(&text[at..]);
    out
}

/// `text` with a `[[queue]]` table for `name` and `owner` after the last one,
/// set off by a blank line; at the end of the file when it has none.
fn append_queue(
    text: &str,
    has_queues: bool,
    document: &ImDocument<&str>,
    name: &str,
    owner: &str,
) -> String {
    let separator = if text.is_empty() {
        None
    } else {
        Some(String::new())
    };
    let lines: Vec<String> = separator
        .into_iter()
        .chain([
            "[[queue]]".to_owned(),
            format!("name = {}", quoted(name)),
            format!("owner = {}", quoted(owner)),
        ])
        .collect();
    let end = if has_queues {
        document
            .get("queue")
            .and_then(Item::as_array_of_tables)
            .and_then(|tables| tables.span())
            .map_or(text.len(), |span| span.end.saturating_sub(1))
    } else {
        text.len().saturating_sub(1)
    };
    insert_after_line(text, end, &lines)
}

/// `text` with the `owner` of `table` set; its trailing comment and every
/// other byte stay. An `owner` the table lacks is added after its last line.
fn set_owner(text: &str, table: &Table, owner: &str) -> String {
    let repr = quoted(owner);
    if let Some(span) = table.get("owner").and_then(Item::span) {
        return format!("{}{repr}{}", &text[..span.start], &text[span.end..]);
    }
    let last = table
        .iter()
        .filter_map(|(_, item)| item.span())
        .map(|span| span.end)
        .max()
        .unwrap_or(0);
    insert_after_line(text, last.saturating_sub(1), &[format!("owner = {repr}")])
}
