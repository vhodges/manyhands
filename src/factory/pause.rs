//! Which repositories the factory skips, and which agents it pauses for a
//! repository it would serve (K-9): pure functions over what the dispatcher
//! gathers.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use super::paths::is_definition_hidden;
use super::{
    AgentDefinition, DefinitionSet, FactoryConfig, Governance, GovernanceState, RegisteredSet,
    RepositoryRecord, RepositoryUrl, WORKFLOW_PATH, WaitingFile,
};

/// Why a repository is skipped: no agent takes its tickets. The first that
/// applies, in this order, is the one kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SkipReason {
    CloneMissing,
    NotRegistered,
    CloneChanged,
    CiUnconfirmed,
    NotSetUp,
    PullRequestMode,
    RecoveryRequired,
}

impl SkipReason {
    pub const ALL: [Self; 7] = [
        Self::CloneMissing,
        Self::NotRegistered,
        Self::CloneChanged,
        Self::CiUnconfirmed,
        Self::NotSetUp,
        Self::PullRequestMode,
        Self::RecoveryRequired,
    ];

    /// The snake-case text `factory status` and the events show.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CloneMissing => "clone_missing",
            Self::NotRegistered => "not_registered",
            Self::CloneChanged => "clone_changed",
            Self::CiUnconfirmed => "ci_unconfirmed",
            Self::NotSetUp => "not_set_up",
            Self::PullRequestMode => "pull_request_mode",
            Self::RecoveryRequired => "recovery_required",
        }
    }
}

/// Why an agent is paused for a repository it would serve.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PauseReason {
    Conflict,
    Unreadable,
    Incomplete,
    HubPullRequest,
    WorkflowMissing,
    WorkflowInvalid,
    WorkflowWaiting,
    WorkflowHidden,
    AgentInvalid,
    AgentWaiting,
    AgentHidden,
    /// The agent's harness is not one this machine can run.
    HarnessUnavailable,
    /// The provider refused the harness's login in a run: every agent of the
    /// harness is paused until `factory login` or `factory resume` lifts it.
    LoginRefused,
}

impl PauseReason {
    pub const ALL: [Self; 13] = [
        Self::Conflict,
        Self::Unreadable,
        Self::Incomplete,
        Self::HubPullRequest,
        Self::WorkflowMissing,
        Self::WorkflowInvalid,
        Self::WorkflowWaiting,
        Self::WorkflowHidden,
        Self::AgentInvalid,
        Self::AgentWaiting,
        Self::AgentHidden,
        Self::HarnessUnavailable,
        Self::LoginRefused,
    ];

    /// The snake-case text `factory status` and the events show.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Conflict => "conflict",
            Self::Unreadable => "unreadable",
            Self::Incomplete => "incomplete",
            Self::HubPullRequest => "hub_pull_request",
            Self::WorkflowMissing => "workflow_missing",
            Self::WorkflowInvalid => "workflow_invalid",
            Self::WorkflowWaiting => "workflow_waiting",
            Self::WorkflowHidden => "workflow_hidden",
            Self::AgentInvalid => "agent_invalid",
            Self::AgentWaiting => "agent_waiting",
            Self::AgentHidden => "agent_hidden",
            Self::HarnessUnavailable => "harness_unavailable",
            Self::LoginRefused => "login_refused",
        }
    }
}

/// What the clone of a repository is at the tick: the check of K-6 step 1
/// other than cleanliness. Whoever gathers the facts fills it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CloneState {
    Present,
    Missing,
    /// The clone fails a check, with the reason to tell the operator; a URL
    /// that no longer matches `factory.toml` is one.
    Changed(String),
}

/// What is known of one repository `factory.toml` lists, at the tick.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepositoryFacts {
    pub name: String,
    pub source: RepositoryUrl,
    /// The clone's root, as the registration holds it.
    pub root: PathBuf,
    pub clone: CloneState,
    /// Whether `<factory>/data` has a registration for the clone.
    pub registered: bool,
    pub record: Option<RepositoryRecord>,
    /// Whether the registration is in pull-request mode.
    pub pull_request: bool,
    /// The code the repository's last poll answered.
    pub last_poll: Option<String>,
}

pub struct PauseInput<'a> {
    pub config: &'a FactoryConfig,
    /// One per repository of `factory.toml`, in its order.
    pub repositories: &'a [RepositoryFacts],
    /// The listed repositories' registrations only.
    pub sets: &'a [RegisteredSet],
    /// Over those sets, with the store's approved coverage.
    pub governance: &'a Governance,
    pub waiting: &'a BTreeMap<RepositoryUrl, Vec<WaitingFile>>,
    /// The harnesses this machine can run. `None` checks nothing; with a set,
    /// an agent whose harness is not in it is paused.
    pub harnesses: Option<&'a BTreeSet<String>>,
    /// The harnesses whose login the provider refused and nobody lifted: an
    /// agent on one is paused.
    pub refused: &'a BTreeSet<String>,
}

/// What the factory serves.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Serving {
    /// By repository name.
    pub skipped: BTreeMap<String, SkipReason>,
    /// By agent and repository name.
    pub paused: BTreeMap<(String, String), PauseReason>,
    /// By agent: the repositories it serves, in `factory.toml`'s order, each
    /// with the agent's definition there.
    pub serves: BTreeMap<String, Vec<(String, AgentDefinition)>>,
}

/// What the factory serves, skips and pauses (K-9).
///
/// A repository is skipped for the first reason of [`SkipReason`]'s order that
/// applies. For one that is not, its governance decides: governed by no source,
/// no agent serves it; in conflict, unreadable or in incomplete governance,
/// every agent of `factory.toml` is paused for it; governed, the governing
/// source's set decides for the whole repository (a hub in pull-request mode, a
/// missing, invalid, waiting or hidden workflow) and then, agent by agent, the
/// agent's own file and then its harness, when the input names the harnesses
/// this machine can run (`harness_unavailable`) and then its harness's login,
/// when the provider refused it (`login_refused`). An agent of `factory.toml`
/// that the set does not define neither serves the repository nor is paused
/// for it.
pub fn serving(input: &PauseInput<'_>) -> Serving {
    let mut serving = Serving::default();
    for facts in input.repositories {
        if let Some(reason) = skip_reason(facts) {
            serving.skipped.insert(facts.name.clone(), reason);
            continue;
        }
        let Some(governed) = input
            .governance
            .repositories
            .iter()
            .find(|governed| governed.root == facts.root)
        else {
            continue;
        };
        let pause_all = |serving: &mut Serving, reason: PauseReason| {
            for agent in &input.config.agents {
                serving
                    .paused
                    .insert((agent.agent.clone(), facts.name.clone()), reason);
            }
        };
        match governed.state {
            GovernanceState::Conflict => {
                pause_all(&mut serving, PauseReason::Conflict);
                continue;
            }
            GovernanceState::Unreadable => {
                pause_all(&mut serving, PauseReason::Unreadable);
                continue;
            }
            // Incomplete governance pauses whatever the state: an unreadable
            // registration may be the one that would cover this repository.
            _ if !governed.complete => {
                pause_all(&mut serving, PauseReason::Incomplete);
                continue;
            }
            GovernanceState::None => continue,
            GovernanceState::Governed => {}
        }
        let hub = governed.sources.first();
        // A governing repository of the factory whose clone is skipped cannot
        // be trusted to say what governs.
        let hub_clone_skipped = hub
            .and_then(|root| input.repositories.iter().find(|other| other.root == *root))
            .and_then(skip_reason)
            .is_some_and(|reason| {
                matches!(
                    reason,
                    SkipReason::CloneMissing | SkipReason::NotRegistered | SkipReason::CloneChanged
                )
            });
        if hub_clone_skipped {
            pause_all(&mut serving, PauseReason::Unreadable);
            continue;
        }
        let source = hub.and_then(|root| input.sets.iter().find(|set| set.root == *root));
        if source.is_some_and(|source| source.pull_request) {
            pause_all(&mut serving, PauseReason::HubPullRequest);
            continue;
        }
        let set = match source.map(|source| &source.set) {
            Some(Ok(Some(set))) if set.workflow.is_some() => set,
            _ => {
                pause_all(&mut serving, PauseReason::WorkflowMissing);
                continue;
            }
        };
        let source = source.expect("a source with a set");
        let waits = |path: &str| {
            source
                .url
                .as_ref()
                .and_then(|url| input.waiting.get(url))
                .is_some_and(|files| files.iter().any(|file| file.path == path))
        };
        let workflow = if !set.is_valid() {
            Some(PauseReason::WorkflowInvalid)
        } else if waits(WORKFLOW_PATH) {
            Some(PauseReason::WorkflowWaiting)
        } else if hides(set, WORKFLOW_PATH) {
            Some(PauseReason::WorkflowHidden)
        } else {
            None
        };
        if let Some(reason) = workflow {
            pause_all(&mut serving, reason);
            continue;
        }
        for agent in &input.config.agents {
            let Some(entry) = set.agents.iter().find(|entry| entry.name == agent.agent) else {
                continue;
            };
            let key = (agent.agent.clone(), facts.name.clone());
            let definition = match &entry.parsed {
                Ok(definition) if entry.is_valid() => definition,
                _ => {
                    serving.paused.insert(key, PauseReason::AgentInvalid);
                    continue;
                }
            };
            if waits(&entry.path) {
                serving.paused.insert(key, PauseReason::AgentWaiting);
            } else if hides(set, &entry.path) {
                serving.paused.insert(key, PauseReason::AgentHidden);
            } else if input
                .harnesses
                .is_some_and(|runnable| !runnable.contains(&definition.harness))
            {
                serving.paused.insert(key, PauseReason::HarnessUnavailable);
            } else if input.refused.contains(&definition.harness) {
                serving.paused.insert(key, PauseReason::LoginRefused);
            } else {
                serving
                    .serves
                    .entry(agent.agent.clone())
                    .or_default()
                    .push((facts.name.clone(), definition.clone()));
            }
        }
    }
    serving
}

/// The first reason to skip the repository, in [`SkipReason`]'s order. A
/// repository with no record has no confirmed CI rule, which comes before
/// setup.
pub(super) fn skip_reason(facts: &RepositoryFacts) -> Option<SkipReason> {
    let record = facts.record.as_ref();
    if facts.clone == CloneState::Missing {
        Some(SkipReason::CloneMissing)
    } else if !facts.registered {
        Some(SkipReason::NotRegistered)
    } else if matches!(facts.clone, CloneState::Changed(_)) {
        Some(SkipReason::CloneChanged)
    } else if record.is_none_or(|record| record.ci_confirmed_at.is_none()) {
        Some(SkipReason::CiUnconfirmed)
    } else if record.is_none_or(|record| record.set_up_at.is_none()) {
        Some(SkipReason::NotSetUp)
    } else if facts.pull_request {
        Some(SkipReason::PullRequestMode)
    } else if facts.last_poll.as_deref() == Some("recovery_required") {
        Some(SkipReason::RecoveryRequired)
    } else {
        None
    }
}

/// Whether the file at `path` in `set` holds a character that hides text
/// (R-6). A file that was not read has no bytes to hold one.
fn hides(set: &DefinitionSet, path: &str) -> bool {
    set.files
        .iter()
        .filter(|file| file.path == path)
        .filter_map(|file| file.bytes.as_deref())
        .any(|bytes| {
            String::from_utf8_lossy(bytes)
                .chars()
                .any(is_definition_hidden)
        })
}
