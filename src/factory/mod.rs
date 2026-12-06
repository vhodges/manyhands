//! Factory definitions: the workflow and the agents a repository commits under
//! `.manyhands/factory/`, read from Git objects at a branch tip and validated.
//!
//! Nothing here depends on GPUI. Every fault in a file is a
//! [`DefinitionProblem`] with its dotted location, not only the first.

mod agent;
mod digest;
mod governance;
mod problems;
mod prompt;
mod read;
mod take;
mod url;
mod workflow;

pub use agent::{AgentDefinition, AgentEntry, parse_agent};
pub use digest::DefinitionDigest;
pub use governance::{
    ApprovedCoverage, Governance, GovernanceState, RegisteredSet, RepositoryGovernance, governance,
};
pub use problems::{DefinitionProblem, DefinitionProblemCode};
pub use prompt::{PromptTemplate, PromptValues};
pub use read::{
    AGENTS_DIRECTORY, DefinitionFile, DefinitionSet, FACTORY_DIRECTORY, WORKFLOW_PATH,
    read_definition_set,
};
pub use take::TakeAlternative;
pub use url::RepositoryUrl;
pub use workflow::{Action, QueueDefinition, Workflow, parse_workflow};

#[cfg(test)]
mod agent_tests;
#[cfg(test)]
mod governance_tests;
#[cfg(test)]
mod problems_tests;
#[cfg(test)]
mod prompt_tests;
#[cfg(test)]
mod read_tests;
#[cfg(test)]
mod url_tests;
#[cfg(test)]
mod workflow_tests;
