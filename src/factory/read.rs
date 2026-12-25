//! Reading a definition set from the Git objects of a tip, never from a
//! working tree.

use std::path::Path;

use git2::{ErrorCode, ObjectType, Repository, Tree, TreeEntry};

use super::agent::{AgentEntry, agent_entries};
use super::workflow::{Workflow, parse_workflow};
use super::{DefinitionDigest, DefinitionProblem, DefinitionProblemCode};

/// The directory a repository opts in with.
pub const FACTORY_DIRECTORY: &str = ".manyhands/factory";
/// The workflow's path.
pub const WORKFLOW_PATH: &str = ".manyhands/factory/workflow.toml";
/// The directory of the agent files.
pub const AGENTS_DIRECTORY: &str = ".manyhands/factory/agents";

/// The largest definition file read: 256 KiB.
const SIZE_LIMIT: usize = 256 * 1024;
/// How deep below a definition directory a stray directory is walked.
const MAX_DEPTH: usize = 16;
/// The only mode a definition file may have: a regular, non-executable file.
const REGULAR_FILE: i32 = 0o100644;

/// A definition file at the tip. A file that was not read (it is not
/// regular, too large or not UTF-8; its problem says which) has neither
/// bytes nor digest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DefinitionFile {
    pub path: String,
    pub bytes: Option<Vec<u8>>,
    pub digest: Option<DefinitionDigest>,
}

/// What a tip commits under `.manyhands/factory/`.
///
/// `workflow` is `None` when the tip has no `workflow.toml`, and holds the
/// file's problems when it could not be read or does not parse. `files`
/// lists the definition files (the workflow and each `agents/<name>.md`) by
/// path. `agents` holds one entry for each agent file, by path, with every
/// problem of that file (its read problems included). `problems` hold the
/// set-level problems: paths that are not definitions (`unexpected_path`)
/// and `workflow_missing`; the workflow's own problems are in `workflow`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DefinitionSet {
    pub workflow: Option<Result<Workflow, Vec<DefinitionProblem>>>,
    pub files: Vec<DefinitionFile>,
    pub agents: Vec<AgentEntry>,
    pub problems: Vec<DefinitionProblem>,
}

impl DefinitionSet {
    /// A set is valid when its workflow is: an invalid agent is invalid on
    /// its own and does not stop the others (see [`AgentEntry::is_valid`]).
    /// A set with no workflow, whether or not it has agents, is not valid.
    pub fn is_valid(&self) -> bool {
        matches!(self.workflow, Some(Ok(_)))
            && !self
                .problems
                .iter()
                .any(|problem| problem.code.invalidates())
    }
}

/// Reads the set at `tip`, a commit of `repository`, or `None` when its tree
/// has no `.manyhands/factory` directory.
pub fn read_definition_set(
    repository: &Repository,
    tip: git2::Oid,
) -> Result<Option<DefinitionSet>, git2::Error> {
    read_definition_tree(repository, &repository.find_commit(tip)?.tree()?)
}

/// Reads the set in `root`, the tree of a commit (or a tree built to be one),
/// as [`read_definition_set`] reads it at a tip.
pub fn read_definition_tree(
    repository: &Repository,
    root: &git2::Tree<'_>,
) -> Result<Option<DefinitionSet>, git2::Error> {
    let entry = match root.get_path(Path::new(FACTORY_DIRECTORY)) {
        Ok(entry) => entry,
        Err(error) if error.code() == ErrorCode::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    if entry.kind() != Some(ObjectType::Tree) {
        return Ok(None);
    }
    let factory = repository.find_tree(entry.id())?;

    let mut reader = Reader {
        repository,
        files: Vec::new(),
        problems: Vec::new(),
        workflow: None,
        agent_sources: Vec::new(),
    };
    for entry in factory.iter() {
        let name = entry_name(&entry);
        let path = format!("{FACTORY_DIRECTORY}/{name}");
        match (name.as_str(), entry.kind()) {
            ("workflow.toml", Some(ObjectType::Blob | ObjectType::Commit)) => {
                reader.definition_file(&path, &entry, true)?;
            }
            ("agents", Some(ObjectType::Tree)) => {
                let agents = repository.find_tree(entry.id())?;
                reader.agents(&agents)?;
            }
            _ => reader.unexpected(&path, &entry, 0)?,
        }
    }

    let Reader {
        mut files,
        mut problems,
        workflow,
        agent_sources,
        ..
    } = reader;
    files.sort_by(|a, b| a.path.cmp(&b.path));
    let parsed = match &workflow {
        Some(Ok(workflow)) => Some(workflow),
        _ => None,
    };
    // Agents with nothing to be checked against, and nothing to run under.
    if workflow.is_none() && !agent_sources.is_empty() {
        problems.push(DefinitionProblem {
            path: AGENTS_DIRECTORY.to_owned(),
            code: DefinitionProblemCode::WorkflowMissing,
            key: None,
        });
    }
    let agents = agent_entries(parsed, agent_sources);
    Ok(Some(DefinitionSet {
        workflow,
        files,
        agents,
        problems,
    }))
}

struct Reader<'a> {
    repository: &'a Repository,
    files: Vec<DefinitionFile>,
    problems: Vec<DefinitionProblem>,
    workflow: Option<Result<Workflow, Vec<DefinitionProblem>>>,
    /// Each agent file's path, with its text or the problem that kept it
    /// from being read.
    agent_sources: Vec<(String, Result<String, DefinitionProblem>)>,
}

impl Reader<'_> {
    fn agents(&mut self, agents: &Tree<'_>) -> Result<(), git2::Error> {
        for entry in agents.iter() {
            let name = entry_name(&entry);
            let path = format!("{AGENTS_DIRECTORY}/{name}");
            let is_file = matches!(entry.kind(), Some(ObjectType::Blob | ObjectType::Commit));
            if name.ends_with(".md") && is_file {
                self.definition_file(&path, &entry, false)?;
            } else {
                self.unexpected(&path, &entry, 0)?;
            }
        }
        Ok(())
    }

    /// Reads one definition file, or lists it without content and with the
    /// problem that kept it from being read.
    fn definition_file(
        &mut self,
        path: &str,
        entry: &TreeEntry<'_>,
        workflow: bool,
    ) -> Result<(), git2::Error> {
        let mut file = DefinitionFile {
            path: path.to_owned(),
            bytes: None,
            digest: None,
        };
        let mut parsed = None;
        let refusal = if entry.kind() != Some(ObjectType::Blob) || entry.filemode() != REGULAR_FILE
        {
            Some(DefinitionProblemCode::NotRegular)
        } else if self.repository.odb()?.read_header(entry.id())?.0 > SIZE_LIMIT {
            // The size is in the object's header: a large blob is never loaded.
            Some(DefinitionProblemCode::TooLarge)
        } else {
            let blob = self.repository.find_blob(entry.id())?;
            match std::str::from_utf8(blob.content()) {
                Err(_) => Some(DefinitionProblemCode::NotUtf8),
                Ok(text) => {
                    if workflow {
                        parsed = Some(parse_workflow(path, text));
                    } else {
                        self.agent_sources
                            .push((path.to_owned(), Ok(text.to_owned())));
                    }
                    file.digest = Some(DefinitionDigest::of(blob.content()));
                    file.bytes = Some(blob.content().to_vec());
                    None
                }
            }
        };
        if let Some(code) = refusal {
            let problem = DefinitionProblem {
                path: path.to_owned(),
                code,
                key: None,
            };
            if workflow {
                parsed = Some(Err(vec![problem]));
            } else {
                self.agent_sources.push((path.to_owned(), Err(problem)));
            }
        }
        if workflow {
            self.workflow = parsed;
        }
        self.files.push(file);
        Ok(())
    }

    /// Reports an entry that is not a definition file: one `unexpected_path`
    /// for each non-directory entry at or below it, and for a directory
    /// nested more than `MAX_DEPTH` levels, which is not walked further.
    fn unexpected(
        &mut self,
        path: &str,
        entry: &TreeEntry<'_>,
        depth: usize,
    ) -> Result<(), git2::Error> {
        if entry.kind() != Some(ObjectType::Tree) || depth >= MAX_DEPTH {
            self.problems.push(DefinitionProblem {
                path: path.to_owned(),
                code: DefinitionProblemCode::UnexpectedPath,
                key: None,
            });
            return Ok(());
        }
        let tree = self.repository.find_tree(entry.id())?;
        for child in tree.iter() {
            let child_path = format!("{path}/{}", entry_name(&child));
            self.unexpected(&child_path, &child, depth + 1)?;
        }
        Ok(())
    }
}

fn entry_name(entry: &TreeEntry<'_>) -> String {
    String::from_utf8_lossy(entry.name_bytes()).into_owned()
}
