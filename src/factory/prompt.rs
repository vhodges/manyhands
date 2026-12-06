//! Prompt templates: the body of an agent file (design R-10).
//!
//! A template reads `{name}` for the seven names, `{{` and `}}` as literal
//! braces; any other `{` or `}` is an `invalid_placeholder` problem with the
//! offending text in its `key`.

use super::{DefinitionProblem, DefinitionProblemCode};

/// A value a template may name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Placeholder {
    Ticket,
    Slug,
    Title,
    Repo,
    Worktree,
    Agent,
    Worker,
}

impl Placeholder {
    fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "ticket" => Self::Ticket,
            "slug" => Self::Slug,
            "title" => Self::Title,
            "repo" => Self::Repo,
            "worktree" => Self::Worktree,
            "agent" => Self::Agent,
            "worker" => Self::Worker,
            _ => return None,
        })
    }

    fn value(self, values: &PromptValues) -> &str {
        match self {
            Self::Ticket => &values.ticket,
            Self::Slug => &values.slug,
            Self::Title => &values.title,
            Self::Repo => &values.repo,
            Self::Worktree => &values.worktree,
            Self::Agent => &values.agent,
            Self::Worker => &values.worker,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Part {
    Text(String),
    Placeholder(Placeholder),
}

/// A parsed prompt: text and the placeholders between it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PromptTemplate {
    parts: Vec<Part>,
}

/// What a prompt's placeholders stand for in one run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PromptValues {
    pub ticket: String,
    pub slug: String,
    pub title: String,
    pub repo: String,
    pub worktree: String,
    pub agent: String,
    pub worker: String,
}

impl PromptTemplate {
    /// Parses `text`. Every fault is a problem, in text order, with an empty
    /// `path` (the caller knows the file) and the offending text in `key`:
    /// `{name}` for an unknown name; for a `{` that never closes, the `{`
    /// and the letters, digits and underscores after it; `}` for a lone `}`.
    pub fn parse(text: &str) -> Result<PromptTemplate, Vec<DefinitionProblem>> {
        let mut parts = Vec::new();
        let mut literal = String::new();
        let mut problems = Vec::new();
        let mut problem = |key: &str| {
            problems.push(DefinitionProblem {
                path: String::new(),
                code: DefinitionProblemCode::InvalidPlaceholder,
                key: Some(key.to_owned()),
            });
        };
        let mut rest = text;
        while let Some(at) = rest.find(['{', '}']) {
            literal.push_str(&rest[..at]);
            let tail = &rest[at..];
            if let Some(after) = tail.strip_prefix("{{").or_else(|| tail.strip_prefix("}}")) {
                literal.push_str(&tail[..1]);
                rest = after;
            } else if let Some(after) = tail.strip_prefix('}') {
                problem("}");
                rest = after;
            } else {
                // A `{` closes at the next `}` unless another `{` comes first.
                let inner = &tail[1..];
                let close = inner
                    .find(['{', '}'])
                    .filter(|&end| inner.as_bytes()[end] == b'}');
                if let Some(end) = close {
                    let whole = &tail[..end + 2];
                    match Placeholder::from_name(&whole[1..whole.len() - 1]) {
                        Some(placeholder) => {
                            if !literal.is_empty() {
                                parts.push(Part::Text(std::mem::take(&mut literal)));
                            }
                            parts.push(Part::Placeholder(placeholder));
                        }
                        None => problem(whole),
                    }
                    rest = &tail[whole.len()..];
                } else {
                    let word = inner
                        .find(|c: char| !(c.is_alphanumeric() || c == '_'))
                        .unwrap_or(inner.len());
                    problem(&tail[..word + 1]);
                    rest = &tail[word + 1..];
                }
            }
        }
        literal.push_str(rest);
        if !problems.is_empty() {
            return Err(problems);
        }
        if !literal.is_empty() {
            parts.push(Part::Text(literal));
        }
        Ok(PromptTemplate { parts })
    }

    /// The template with each placeholder replaced by its value as given;
    /// a value is never read again for placeholders.
    pub fn render(&self, values: &PromptValues) -> String {
        let mut rendered = String::new();
        for part in &self.parts {
            match part {
                Part::Text(text) => rendered.push_str(text),
                Part::Placeholder(placeholder) => rendered.push_str(placeholder.value(values)),
            }
        }
        rendered
    }
}
