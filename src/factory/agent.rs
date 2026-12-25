//! Agent definitions: `.manyhands/factory/agents/<name>.md`.
//!
//! The file's front matter is parsed into a `serde_yaml::Mapping` and checked
//! key by key (design R-33), so that every fault is a problem with its dotted
//! location; its body is the prompt template.

use serde_yaml::{Mapping, Value};

use super::take::{TakeAlternative, key_text, parse_alternative};
use super::workflow::{Collector, Workflow};
use super::{DefinitionProblem, DefinitionProblemCode as Code, PromptTemplate};

/// The keys an agent's front matter may have.
const KEYS: [&str; 5] = ["harness", "model", "may_set", "take_status", "take"];
/// The longest agent or harness name.
const NAME_LIMIT: usize = 64;

/// A valid agent, before or after its checks against the workflow.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentDefinition {
    pub name: String,
    pub harness: String,
    pub model: Option<String>,
    /// The statuses the agent may move a ticket to; possibly none.
    pub may_set: Vec<String>,
    /// The status the dispatcher sets, with the worker record, when it takes
    /// a ticket for this agent; `None` leaves the status as it is.
    pub take_status: Option<String>,
    pub take: Vec<TakeAlternative>,
    pub prompt: PromptTemplate,
}

/// One agent file of a set: its name (the file stem), its path, and its
/// definition or every one of its problems, read problems included.
///
/// `checked` is whether the cross-references (`unknown_status`,
/// `reserved_status`, `unknown_agent`) were checked, which they are only
/// when the set's workflow parses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentEntry {
    pub name: String,
    pub path: String,
    pub parsed: Result<AgentDefinition, Vec<DefinitionProblem>>,
    pub checked: bool,
}

impl AgentEntry {
    /// Valid on its own: it parsed and was checked against the workflow.
    pub fn is_valid(&self) -> bool {
        self.parsed.is_ok() && self.checked
    }
}

/// What an agent is checked against: the set's workflow and the names of its
/// agents.
pub(super) struct Cross<'a> {
    pub(super) workflow: &'a Workflow,
    pub(super) agents: &'a [String],
}

/// Parses the agent file at `path` with content `text`, before its
/// cross-references: every fault of the file itself is returned, and none
/// that needs the workflow or the other agents.
pub fn parse_agent(path: &str, text: &str) -> Result<AgentDefinition, Vec<DefinitionProblem>> {
    parse(path, text, None)
}

/// The entries of a set's agent files, by path. Each source is a path with
/// its text, or the problem that kept it from being read. With `workflow`
/// (the set's, when it parses), each agent is also checked against it.
pub(super) fn agent_entries(
    workflow: Option<&Workflow>,
    sources: Vec<(String, Result<String, DefinitionProblem>)>,
) -> Vec<AgentEntry> {
    let names: Vec<String> = sources
        .iter()
        .map(|(path, _)| agent_name(path).to_owned())
        .collect();
    let cross = workflow.map(|workflow| Cross {
        workflow,
        agents: &names,
    });
    let mut entries: Vec<AgentEntry> = sources
        .into_iter()
        .map(|(path, text)| AgentEntry {
            name: agent_name(&path).to_owned(),
            parsed: match text {
                Ok(text) => parse(&path, &text, cross.as_ref()),
                Err(problem) => Err(vec![problem]),
            },
            checked: cross.is_some(),
            path,
        })
        .collect();
    entries.sort_by(|a, b| a.path.cmp(&b.path));
    entries
}

/// The prompt body of the agent file `text`: everything after its front
/// matter's closing line, as the parser reads it. `None` when the text has no
/// front matter to split at.
pub fn agent_body(text: &str) -> Option<&str> {
    split_front_matter(text).ok().map(|(_, body)| body)
}

/// The file stem of an agent file's path.
fn agent_name(path: &str) -> &str {
    let file = path.rsplit('/').next().unwrap_or(path);
    file.strip_suffix(".md").unwrap_or(file)
}

/// `^[a-z][a-z0-9-]{0,63}$`: an agent's name or a harness's (design R-4).
pub(super) fn is_valid_name(text: &str) -> bool {
    let mut characters = text.chars();
    text.len() <= NAME_LIMIT
        && characters.next().is_some_and(|c| c.is_ascii_lowercase())
        && characters.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// Why an agent file has no front matter to read.
pub(super) enum FrontMatterFault {
    Missing,
    Unterminated,
}

/// Splits `source` as `canonical`'s `split_front_matter` does (design R-1):
/// `---` and a newline at byte zero, up to a line that is `---`, with CRLF
/// accepted. A copy, since that one is private and reports item problems.
pub(super) fn split_front_matter(source: &str) -> Result<(&str, &str), FrontMatterFault> {
    let content_start = if source.starts_with("---\n") {
        4
    } else if source.starts_with("---\r\n") {
        5
    } else {
        return Err(FrontMatterFault::Missing);
    };
    let mut line_start = content_start;
    while line_start < source.len() {
        let remaining = &source[line_start..];
        let Some(newline) = remaining.find('\n') else {
            if remaining == "---" {
                return Ok((&source[content_start..line_start], ""));
            }
            break;
        };
        let line_end = line_start + newline;
        let line = source[line_start..line_end]
            .strip_suffix('\r')
            .unwrap_or(&source[line_start..line_end]);
        if line == "---" {
            return Ok((&source[content_start..line_start], &source[line_end + 1..]));
        }
        line_start = line_end + 1;
    }
    Err(FrontMatterFault::Unterminated)
}

fn parse(
    path: &str,
    text: &str,
    cross: Option<&Cross<'_>>,
) -> Result<AgentDefinition, Vec<DefinitionProblem>> {
    let mut found = Collector {
        path,
        problems: Vec::new(),
    };
    let name = agent_name(path);
    if !is_valid_name(name) {
        found.add(Code::InvalidAgentName, None);
    }
    let (front, body) = match split_front_matter(text) {
        Ok(parts) => parts,
        Err(FrontMatterFault::Missing) => {
            found.add(Code::MissingFrontMatter, None);
            return Err(found.problems);
        }
        Err(FrontMatterFault::Unterminated) => {
            found.add(Code::MalformedFrontMatter, None);
            return Err(found.problems);
        }
    };
    let mapping = match serde_yaml::from_str::<Value>(front) {
        Ok(Value::Mapping(mapping)) => Some(mapping),
        _ => {
            found.add(Code::MalformedFrontMatter, None);
            None
        }
    };
    let fields = mapping.map(|mapping| front_matter(&mapping, cross, &mut found));
    let prompt = prompt(body, &mut found);
    match (fields, prompt) {
        (Some(fields), Some(prompt)) if found.problems.is_empty() => Ok(AgentDefinition {
            name: name.to_owned(),
            harness: fields.harness,
            model: fields.model,
            may_set: fields.may_set,
            take_status: fields.take_status,
            take: fields.take,
            prompt,
        }),
        _ => Err(found.problems),
    }
}

/// The body as a template, or `None` with `blank_prompt` or the template's
/// problems (made the file's own) reported.
fn prompt(body: &str, found: &mut Collector<'_>) -> Option<PromptTemplate> {
    if body.trim().is_empty() {
        found.add(Code::BlankPrompt, None);
        return None;
    }
    match PromptTemplate::parse(body) {
        Ok(template) => Some(template),
        Err(problems) => {
            for problem in problems {
                found.add(problem.code, problem.key);
            }
            None
        }
    }
}

/// What the front matter holds, valid only when no problem was reported.
struct Fields {
    harness: String,
    model: Option<String>,
    may_set: Vec<String>,
    take_status: Option<String>,
    take: Vec<TakeAlternative>,
}

fn front_matter(mapping: &Mapping, cross: Option<&Cross<'_>>, found: &mut Collector<'_>) -> Fields {
    for key in mapping.keys() {
        if !key.as_str().is_some_and(|key| KEYS.contains(&key)) {
            found.add(Code::UnknownKey, key_text(key));
        }
    }
    let may_set = may_set(mapping, cross, found);
    Fields {
        harness: harness(mapping, found),
        model: model(mapping, found),
        take_status: take_status(mapping, &may_set, cross, found),
        may_set,
        take: take(mapping, cross, found),
    }
}

fn harness(mapping: &Mapping, found: &mut Collector<'_>) -> String {
    match mapping.get("harness") {
        None => found.add(Code::MissingKey, "harness".to_owned()),
        Some(value) => match value.as_str().filter(|text| is_valid_name(text)) {
            Some(text) => return text.to_owned(),
            None => found.add(Code::InvalidValue, "harness".to_owned()),
        },
    }
    String::new()
}

fn model(mapping: &Mapping, found: &mut Collector<'_>) -> Option<String> {
    let value = mapping.get("model")?;
    let text = value
        .as_str()
        .filter(|text| !text.is_empty() && !text.chars().any(char::is_control));
    if text.is_none() {
        found.add(Code::InvalidValue, "model".to_owned());
    }
    text.map(str::to_owned)
}

fn may_set(mapping: &Mapping, cross: Option<&Cross<'_>>, found: &mut Collector<'_>) -> Vec<String> {
    let mut statuses = Vec::new();
    let Some(value) = mapping.get("may_set") else {
        return statuses;
    };
    let Value::Sequence(items) = value else {
        found.add(Code::InvalidValue, "may_set".to_owned());
        return statuses;
    };
    for (index, item) in items.iter().enumerate() {
        let key = format!("may_set[{index}]");
        let Some(status) = item.as_str() else {
            found.add(Code::InvalidValue, key);
            continue;
        };
        match cross {
            Some(cross) if !cross.workflow.statuses.iter().any(|s| s == status) => {
                found.add(Code::UnknownStatus, key);
            }
            Some(cross) if cross.workflow.is_reserved_status(status) => {
                found.add(Code::ReservedStatus, key);
            }
            _ => statuses.push(status.to_owned()),
        }
    }
    statuses
}

/// The status a take sets. Like a `may_set` entry it must be a status of the
/// workflow and not a reserved one (so never the approval status), and it must
/// be one of the agent's own `may_set`: the dispatcher writes what the agent
/// could have written.
fn take_status(
    mapping: &Mapping,
    may_set: &[String],
    cross: Option<&Cross<'_>>,
    found: &mut Collector<'_>,
) -> Option<String> {
    let key = "take_status";
    let value = mapping.get(key)?;
    let Some(status) = value.as_str() else {
        found.add(Code::InvalidValue, key.to_owned());
        return None;
    };
    match cross {
        Some(cross) if !cross.workflow.statuses.iter().any(|s| s == status) => {
            found.add(Code::UnknownStatus, key.to_owned());
            None
        }
        Some(cross) if cross.workflow.is_reserved_status(status) => {
            found.add(Code::ReservedStatus, key.to_owned());
            None
        }
        _ if !may_set.iter().any(|s| s == status) => {
            found.add(Code::InvalidValue, key.to_owned());
            None
        }
        _ => Some(status.to_owned()),
    }
}

fn take(
    mapping: &Mapping,
    cross: Option<&Cross<'_>>,
    found: &mut Collector<'_>,
) -> Vec<TakeAlternative> {
    let mut alternatives = Vec::new();
    let Some(value) = mapping.get("take") else {
        found.add(Code::MissingKey, "take".to_owned());
        return alternatives;
    };
    let Value::Sequence(items) = value else {
        found.add(Code::InvalidValue, "take".to_owned());
        return alternatives;
    };
    if items.is_empty() {
        found.add(Code::EmptyList, "take".to_owned());
    }
    for (index, item) in items.iter().enumerate() {
        match item {
            Value::Mapping(conditions) if conditions.is_empty() => {
                found.add(Code::EmptyList, format!("take[{index}]"));
            }
            Value::Mapping(conditions) => {
                alternatives.push(parse_alternative(index, conditions, cross, found));
            }
            _ => found.add(Code::InvalidValue, format!("take[{index}]")),
        }
    }
    alternatives
}
