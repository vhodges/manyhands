//! Factory definitions: the workflow and the agents a repository commits under
//! `.manyhands/factory/`, read from Git objects at a branch tip and validated.
//!
//! Nothing here depends on GPUI. Every fault in a file is a
//! [`DefinitionProblem`] with its dotted location, not only the first.

mod digest;
mod problems;
mod read;
mod workflow;

pub use digest::DefinitionDigest;
pub use problems::{DefinitionProblem, DefinitionProblemCode};
pub use read::{
    AGENTS_DIRECTORY, DefinitionFile, DefinitionSet, FACTORY_DIRECTORY, WORKFLOW_PATH,
    read_definition_set,
};
pub use workflow::{Action, QueueDefinition, Workflow, parse_workflow};

#[cfg(test)]
mod problems_tests;
#[cfg(test)]
mod read_tests;
#[cfg(test)]
mod workflow_tests;
