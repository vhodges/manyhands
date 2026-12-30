//! Choosing the ticket each of the factory's workers takes (K-7, K-8).

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use super::{
    FactoryConfig, FactoryStore, FactoryStoreError, RepositoryUrl, Serving, TicketEventKind,
};
use crate::canonical::ItemId;
use crate::repository::{ClosureState, ItemDtoKind, ItemListDto, ReadinessState};
use crate::results::ProblemCode;

/// A ticket a take alternative of an agent lists, in a repository.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub repository: String,
    pub ticket: ItemId,
    pub slug: Option<String>,
    pub title: Option<String>,
    pub priority: Option<u32>,
    /// The index of the alternative in the agent's `take`.
    pub alternative: usize,
}

/// The tickets of `list`, an answer of `list_tickets_ordered` for one
/// alternative of an agent in `repository`, that may be taken, in the
/// answer's order.
pub fn candidates(list: &ItemListDto, alternative: usize, repository: &str) -> Vec<Candidate> {
    list.items
        .iter()
        .filter_map(|item| {
            let ticket = item.id.as_deref()?.parse::<ItemId>().ok()?;
            let open = item
                .closure
                .as_ref()
                .is_some_and(|closure| closure.state == ClosureState::Open);
            let ready = item
                .readiness
                .as_ref()
                .is_some_and(|readiness| readiness.state == ReadinessState::Ready);
            let sound = !item
                .problems
                .iter()
                .any(|problem| FIELD_PROBLEMS.contains(&problem.code));
            (item.kind == ItemDtoKind::Ticket
                && open
                && ready
                && sound
                && item.fields.queue.is_some())
            .then(|| Candidate {
                repository: repository.to_owned(),
                ticket,
                slug: item.slug.clone(),
                title: item.title.clone(),
                priority: item.fields.priority,
                alternative,
            })
        })
        .collect()
}

/// The problems of an ignored value of `queue`, `priority`, `assignee` or
/// `worker`: a ticket with one is not taken, whatever `take` says.
const FIELD_PROBLEMS: [ProblemCode; 4] = [
    ProblemCode::InvalidQueue,
    ProblemCode::InvalidPriority,
    ProblemCode::InvalidAssignee,
    ProblemCode::InvalidWorker,
];

/// What the choice reads of the factory's records.
pub trait ChoiceState {
    /// The ticket `worker` holds, with its repository's name.
    fn held_by(&self, worker: &str) -> Option<(String, ItemId)>;
    /// The worker that holds the ticket; none for a worker `factory.toml` does
    /// not list.
    fn holder(&self, repository: &str, ticket: &ItemId) -> Option<String>;
    /// Whether the ticket is flagged, parked or stuck, or has a run not ended
    /// (K-9: a ticket with an unended run is chosen by no worker).
    fn excluded(&self, repository: &str, ticket: &ItemId) -> bool;
    /// Whether the worker has a run not ended: it then makes no choice (K-9).
    /// A state that keeps no runs answers no.
    fn has_unended_run(&self, _worker: &str) -> bool {
        false
    }
    /// Whether a comment event lies after `agent`'s last run on the ticket.
    fn person_commented_since(&self, repository: &str, ticket: &ItemId, agent: &str) -> bool;
    /// Whether a change event lies after `agent`'s last run on the ticket.
    fn changed_since(&self, repository: &str, ticket: &ItemId, agent: &str) -> bool;
}

pub struct ChoiceInput<'a> {
    pub config: &'a FactoryConfig,
    pub serving: &'a Serving,
    /// By agent and repository name: what [`candidates`] gave, alternative by
    /// alternative.
    pub candidates: &'a BTreeMap<(String, String), Vec<Candidate>>,
    pub state: &'a dyn ChoiceState,
    /// The workers in backoff (K-8): each makes no choice, as a worker with a
    /// run not ended makes none, and keeps the ticket it holds.
    pub backoff: &'a BTreeSet<String>,
}

/// Why a worker has nothing to take.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdleReason {
    NoRepository,
    Paused,
    NothingMatches,
}

impl IdleReason {
    pub const ALL: [Self; 3] = [Self::NoRepository, Self::Paused, Self::NothingMatches];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NoRepository => "no_repository",
            Self::Paused => "paused",
            Self::NothingMatches => "nothing_matches",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WorkerChoice {
    Take {
        worker: String,
        agent: String,
        candidate: Candidate,
    },
    Idle {
        worker: String,
        agent: String,
        reason: IdleReason,
    },
}

/// One choice per worker, in `factory.toml`'s order (K-7), except a worker
/// with a run not ended, which makes none (K-9), and a worker in backoff,
/// which makes none either (K-8).
///
/// A worker takes the ticket it holds when that is still a candidate whose
/// alternative's factory conditions hold and that is not excluded (flagged,
/// parked or stuck), and otherwise the first candidate,
/// across the repositories its agent serves, in the order of a priority (none
/// last) and then the ticket's ID, that is not excluded, not held by another
/// worker `factory.toml` lists and not chosen earlier in the pass, whatever the
/// repository.
pub fn choose(input: &ChoiceInput<'_>) -> Vec<WorkerChoice> {
    let listed = |worker: &str| {
        input
            .config
            .agents
            .iter()
            .any(|agent| agent.workers.iter().any(|name| name == worker))
    };
    let mut taken: BTreeSet<ItemId> = BTreeSet::new();
    let mut choices = Vec::new();
    for agent in &input.config.agents {
        let served = input
            .serving
            .serves
            .get(&agent.agent)
            .map_or(&[][..], Vec::as_slice);
        let mut merged: Vec<&Candidate> = served
            .iter()
            .flat_map(|(repository, _)| {
                input
                    .candidates
                    .get(&(agent.agent.clone(), repository.clone()))
                    .into_iter()
                    .flatten()
            })
            .collect();
        merged.sort_by(|left, right| {
            let key = |candidate: &Candidate| (candidate.priority.is_none(), candidate.priority);
            (key(left), &left.ticket).cmp(&(key(right), &right.ticket))
        });
        // Whether the candidate's alternative lists it: the agent's definition in
        // the candidate's repository, and the alternative's factory conditions.
        let matches = |candidate: &Candidate| {
            let Some(alternative) = served
                .iter()
                .find(|(repository, _)| *repository == candidate.repository)
                .and_then(|(_, definition)| definition.take.get(candidate.alternative))
            else {
                return false;
            };
            let (repository, ticket) = (&candidate.repository, &candidate.ticket);
            (!alternative.person_commented_since
                || input
                    .state
                    .person_commented_since(repository, ticket, &agent.agent))
                && alternative
                    .changed_since
                    .as_ref()
                    .is_none_or(|other| input.state.changed_since(repository, ticket, other))
        };
        for worker in &agent.workers {
            if input.backoff.contains(worker) || input.state.has_unended_run(worker) {
                continue;
            }
            let held = input
                .state
                .held_by(worker)
                .and_then(|(repository, ticket)| {
                    merged
                        .iter()
                        .find(|candidate| {
                            candidate.repository == repository
                                && candidate.ticket == ticket
                                && !taken.contains(&ticket)
                                && !input.state.excluded(&repository, &ticket)
                                && matches(candidate)
                        })
                        .copied()
                });
            let chosen = held.or_else(|| {
                merged.iter().copied().find(|candidate| {
                    let (repository, ticket) = (&candidate.repository, &candidate.ticket);
                    !taken.contains(ticket)
                        && !input.state.excluded(repository, ticket)
                        && !input
                            .state
                            .holder(repository, ticket)
                            .is_some_and(|holder| holder != *worker && listed(&holder))
                        && matches(candidate)
                })
            });
            choices.push(match chosen {
                Some(candidate) => {
                    taken.insert(candidate.ticket.clone());
                    WorkerChoice::Take {
                        worker: worker.clone(),
                        agent: agent.agent.clone(),
                        candidate: candidate.clone(),
                    }
                }
                None => WorkerChoice::Idle {
                    worker: worker.clone(),
                    agent: agent.agent.clone(),
                    reason: idle_reason(input, &agent.agent, !served.is_empty()),
                },
            });
        }
    }
    choices
}

/// Why an agent's worker has nothing to take: it serves no repository because
/// every one it would serve is paused, or because it has none, or it serves
/// some and no ticket matches.
fn idle_reason(input: &ChoiceInput<'_>, agent: &str, serves: bool) -> IdleReason {
    if serves {
        IdleReason::NothingMatches
    } else if input
        .serving
        .paused
        .keys()
        .any(|(paused, _)| paused == agent)
    {
        IdleReason::Paused
    } else {
        IdleReason::NoRepository
    }
}

/// The factory's records as the choice's state, over a store.
pub struct StoreChoiceState<'a> {
    store: &'a FactoryStore,
    config: &'a FactoryConfig,
    sources: BTreeMap<String, RepositoryUrl>,
    error: RefCell<Option<String>>,
}

impl<'a> StoreChoiceState<'a> {
    pub fn new(store: &'a FactoryStore, config: &'a FactoryConfig) -> Self {
        let sources = config
            .repositories
            .iter()
            .map(|entry| (entry.name.clone(), entry.url.clone()))
            .collect();
        Self {
            store,
            config,
            sources,
            error: RefCell::new(None),
        }
    }
}

impl StoreChoiceState<'_> {
    /// The first error the store gave while answering, if any: the answers
    /// take it as no (nothing held, nothing commented), and exclude the
    /// ticket, so a store that cannot be read takes no work.
    pub fn first_error(&self) -> Option<String> {
        self.error.borrow().clone()
    }

    fn read<T>(&self, result: Result<T, FactoryStoreError>) -> Option<T> {
        match result {
            Ok(value) => Some(value),
            Err(error) => {
                self.error
                    .borrow_mut()
                    .get_or_insert_with(|| error.to_string());
                None
            }
        }
    }

    /// Whether an event of `kind` lies after `agent`'s latest run on the
    /// ticket, or after the repository's baseline when it never ran (K-8).
    fn event_since(
        &self,
        repository: &str,
        ticket: &ItemId,
        agent: &str,
        kind: TicketEventKind,
    ) -> bool {
        let Some(source) = self.sources.get(repository) else {
            return false;
        };
        let Some(run) = self.read(self.store.last_run(source, ticket, agent)) else {
            return false;
        };
        let after = match run {
            Some(run) => Some(run.began_sequence),
            None => self
                .read(self.store.repository(source))
                .flatten()
                .and_then(|record| record.baseline),
        };
        after.is_some_and(|sequence| {
            self.read(self.store.events_after(source, ticket, kind, sequence))
                .unwrap_or(false)
        })
    }

    fn lists(&self, worker: &str) -> bool {
        self.config
            .agents
            .iter()
            .any(|agent| agent.workers.iter().any(|name| name == worker))
    }
}

impl ChoiceState for StoreChoiceState<'_> {
    fn held_by(&self, worker: &str) -> Option<(String, ItemId)> {
        if !self.lists(worker) {
            return None;
        }
        self.config.repositories.iter().find_map(|entry| {
            let held = self.read(self.store.held(&entry.url))?;
            held.into_iter()
                .find(|(_, holder)| holder == worker)
                .map(|(ticket, _)| (entry.name.clone(), ticket))
        })
    }

    fn holder(&self, repository: &str, ticket: &ItemId) -> Option<String> {
        let source = self.sources.get(repository)?;
        let state = self.read(self.store.ticket_state(source, ticket))??;
        state.worker.filter(|worker| self.lists(worker))
    }

    fn excluded(&self, repository: &str, ticket: &ItemId) -> bool {
        let Some(source) = self.sources.get(repository) else {
            return true;
        };
        let marked = match self.read(self.store.ticket_state(source, ticket)) {
            Some(Some(state)) => {
                state.flagged.is_some() || state.parked.is_some() || state.stuck.is_some()
            }
            Some(None) => false,
            None => return true,
        };
        marked
            || self
                .read(self.store.ticket_has_unended_run(source, ticket))
                .unwrap_or(true)
    }

    fn has_unended_run(&self, worker: &str) -> bool {
        self.read(self.store.worker_has_unended_run(worker))
            .unwrap_or(true)
    }

    fn person_commented_since(&self, repository: &str, ticket: &ItemId, agent: &str) -> bool {
        self.event_since(repository, ticket, agent, TicketEventKind::Comment)
    }

    fn changed_since(&self, repository: &str, ticket: &ItemId, agent: &str) -> bool {
        self.event_since(repository, ticket, agent, TicketEventKind::Change)
    }
}
