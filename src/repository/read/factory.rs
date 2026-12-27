//! Every registration's definition set, read at a tip (design Part B).

use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

use git2::{ErrorCode, Oid, Repository};

use super::{
    AgentCheckDto, AgentListDto, AgentShowDto, AgentSummaryDto, ClosureFilter, ClosureState,
    CoveredRegistrationDto, DefinitionFileDto, DefinitionGovernanceDto, DefinitionProblemDto,
    ItemContextKind, ItemDto, ItemDtoKind, MetadataConditionDto, PresenceFilter, QueueListDto, QueueRepositoryDto,
    QueueShowDto, QueueSummaryDto, QueueTicketDto, ReadError, ReadinessState, RepositorySummaryDto,
    ResolvedRepository, TakeAlternativeDto, TicketFilter, TicketOrder, UnreadableRegistrationDto,
    WorkflowActionDto, WorkflowQueueDto, WorkflowSummaryDto,
};
use crate::{
    canonical::{self, Integration, RepositoryConfig},
    factory::{
        AgentEntry, DefinitionProblem, DefinitionSet, Governance, GovernanceState, RegisteredSet,
        RepositoryUrl, TakeAlternative, WORKFLOW_PATH, agent_body, governance, read_definition_set,
    },
    repository::{Publication, RepositoryService, remote::RemoteRefPlan, setup::record::SetupKind},
    results::ResultCode,
};

/// Which tip of a registration's primary branch is read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DefinitionTip {
    /// The local primary, `refs/heads/<primary>`.
    Local,
    /// The published primary, the tracking ref `refs/remotes/<remote>/<primary>`.
    Published,
}

impl RepositoryService {
    /// Every registration's URL, mode and definition set at `tip`, in the
    /// order `list_repositories` gives (by root).
    ///
    /// The tip is named by the configuration committed at the registration's
    /// local primary, and so is the URL, the fetch URL of the remote that
    /// configuration names, for either tip; for `Published`, the
    /// configuration at the published tip gives only the mode. A registration with no published tip
    /// has no set under `Published`. A registration with a pending enable
    /// setup (no configuration yet) has no set; one with a pending change
    /// setup keeps its set. A root that is gone, a configuration at the tip
    /// that is missing or invalid, or a Git error gives `Err(code)` for that
    /// registration only.
    pub fn definition_sets(&self, tip: DefinitionTip) -> Result<Vec<RegisteredSet>, ReadError> {
        let listed = self.list_repositories()?;
        Ok(listed
            .items
            .iter()
            .map(|registration| registered_set(registration, tip))
            .collect())
    }
}

impl RepositoryService {
    /// The definition set at the root's local primary, each file marked
    /// published or not, with the repository's governance in the data
    /// directory in use and the registrations the set governs or contests
    /// (design Part E).
    ///
    /// It reads refs, so it needs neither the primary checked out nor a clean
    /// working tree, and it refuses in no mode (decision 10).
    pub fn agent_list(&self, repo: &ResolvedRepository) -> Result<AgentListDto, ReadError> {
        let read = self.root_definitions(repo)?;
        let set = read.set();
        Ok(AgentListDto {
            files: set.map_or_else(Vec::new, |set| {
                set.files
                    .iter()
                    .map(|file| DefinitionFileDto {
                        path: file.path.clone(),
                        digest: file.digest.map(|digest| digest.to_hex()),
                        published: read.published(&file.path),
                        problems: problems_of_file(set, &file.path)
                            .iter()
                            .map(problem_dto)
                            .collect(),
                    })
                    .collect()
            }),
            workflow: set
                .and_then(|set| set.workflow.as_ref())
                .and_then(|workflow| workflow.as_ref().ok())
                .map(|workflow| WorkflowSummaryDto {
                    statuses: workflow.statuses.clone(),
                    approval: workflow.approval.clone(),
                    reserved_statuses: workflow.reserved_statuses.clone(),
                    reserved_fields: workflow.reserved_fields.clone(),
                    serves: workflow
                        .serves
                        .iter()
                        .map(|text| {
                            RepositoryUrl::parse(text)
                                .map_or_else(|| text.clone(), |url| url.as_str().to_owned())
                        })
                        .collect(),
                    queues: workflow
                        .queues
                        .iter()
                        .map(|queue| WorkflowQueueDto {
                            name: queue.name.clone(),
                            owner: queue.owner.clone(),
                        })
                        .collect(),
                    actions: workflow
                        .actions
                        .iter()
                        .map(|(status, action)| WorkflowActionDto {
                            status: status.clone(),
                            action: action.as_str(),
                        })
                        .collect(),
                }),
            agents: set.map_or_else(Vec::new, |set| {
                set.agents
                    .iter()
                    .map(|entry| AgentSummaryDto {
                        name: entry.name.clone(),
                        harness: entry.parsed.as_ref().ok().map(|a| a.harness.clone()),
                        model: entry.parsed.as_ref().ok().and_then(|a| a.model.clone()),
                        valid: entry.is_valid(),
                    })
                    .collect()
            }),
            governance: read.governance_dto(),
            covers: read.covers(),
        })
    }

    /// One agent: its parsed definition, its body and the observation
    /// `agent save` takes. An agent the set does not have is
    /// `path_not_found`; a root that could not be read gives its own code.
    pub fn agent_show(
        &self,
        repo: &ResolvedRepository,
        name: &str,
    ) -> Result<AgentShowDto, ReadError> {
        let read = self.root_definitions(repo)?;
        let set = match &read.sets[read.index].set {
            Err(code) => return Err(repo.failure(ReadError::new(*code))),
            Ok(set) => set.as_ref(),
        };
        let (set, entry) = set
            .and_then(|set| Some((set, set.agents.iter().find(|entry| entry.name == name)?)))
            .ok_or_else(|| repo.failure(ReadError::new(ResultCode::PathNotFound)))?;
        let file = set.files.iter().find(|file| file.path == entry.path);
        let parsed = entry.parsed.as_ref().ok();
        let digest = file
            .and_then(|file| file.digest)
            .map(|digest| digest.to_hex());
        Ok(AgentShowDto {
            name: entry.name.clone(),
            harness: parsed.map(|agent| agent.harness.clone()),
            model: parsed.and_then(|agent| agent.model.clone()),
            may_set: parsed.map(|agent| agent.may_set.clone()),
            take: parsed.map(|agent| agent.take.iter().map(take_dto).collect()),
            body: file
                .and_then(|file| file.bytes.as_deref())
                .and_then(|bytes| std::str::from_utf8(bytes).ok())
                .and_then(agent_body)
                .map(str::to_owned),
            observation: digest.clone(),
            digest,
            published: read.published(&entry.path),
            valid: entry.is_valid(),
            problems: problems_of_file(set, &entry.path)
                .iter()
                .map(problem_dto)
                .collect(),
        })
    }

    /// Every problem of the set at the root's local primary, whether the set
    /// is valid, and the root's governance. It answers whatever the set
    /// holds.
    pub fn agent_check(&self, repo: &ResolvedRepository) -> Result<AgentCheckDto, ReadError> {
        let read = self.root_definitions(repo)?;
        let set = read.set();
        // The problems come from the set read at the tip even when it holds
        // no definition file: a directory of stray paths is no set to be
        // invalid, yet each stray path is still an `unexpected_path`.
        let mut problems: Vec<DefinitionProblem> = match &read.sets[read.index].set {
            Ok(Some(held)) => set_problems(held),
            _ => Vec::new(),
        };
        // A `serves` URL no registration has belongs to the workflow of the
        // source the root is in.
        if let Some(source) = read.source() {
            problems.extend(
                read.governance
                    .problems
                    .iter()
                    .filter(|(name, _)| *name == source.name)
                    .map(|(_, problem)| problem.clone()),
            );
        }
        Ok(AgentCheckDto {
            // A set with no definition file is nothing to be invalid; a root
            // that could not be read is not valid.
            valid: match &read.sets[read.index].set {
                Err(_) => false,
                Ok(_) => set.is_none_or(DefinitionSet::is_valid),
            },
            problems: problems.iter().map(problem_dto).collect(),
            governance: read.governance_dto(),
        })
    }

    /// The queue names the workflows covering the root declare, in the data
    /// directory in use at the local primaries' tips: sorted, without
    /// duplicates, and empty when no workflow covers the root (design Part E,
    /// "The desktop's read"). It reads Git objects and the registry only, so
    /// the desktop can call it off the UI thread.
    ///
    /// A root that could not be read gives its own code.
    pub fn declared_queue_names(
        &self,
        repo: &ResolvedRepository,
    ) -> Result<Vec<String>, ReadError> {
        let listed = self.list_repositories().map_err(|e| repo.failure(e))?;
        let index = listed
            .items
            .iter()
            .position(|item| Path::new(&item.root) == repo.root())
            .ok_or_else(|| repo.failure(ReadError::new(ResultCode::RepositoryNotRegistered)))?;
        let declarations = Declarations::of(&listed.items);
        if let Some(code) = declarations.unreadable(index) {
            return Err(repo.failure(ReadError::new(code)));
        }
        // A map's keys come sorted and once each.
        Ok(declarations.owners(index).into_keys().collect())
    }

    /// Every queue a governing workflow declares or an open ticket names,
    /// over every registration of the data directory in use (design Part E,
    /// K-12): per repository its owners (from each covering workflow that
    /// declares the queue), whether it is declared, and its count of open
    /// tickets. A registration that cannot be read is listed with its code
    /// and the others are still given.
    pub fn queue_list(&self) -> Result<QueueListDto, ReadError> {
        let read = self.read_queues(None)?;
        let mut queues: BTreeMap<String, Vec<QueueRepositoryDto>> = BTreeMap::new();
        for registration in &read.registrations {
            // The queues this repository declares or has open tickets in.
            let mut open: BTreeMap<&str, u64> = BTreeMap::new();
            for ticket in &registration.tickets {
                if let Some(queue) = ticket.fields.queue.as_deref() {
                    *open.entry(queue).or_default() += 1;
                }
            }
            let names: BTreeSet<&str> = registration
                .owners
                .keys()
                .map(String::as_str)
                .chain(open.keys().copied())
                .collect();
            for name in names {
                queues
                    .entry(name.to_owned())
                    .or_default()
                    .push(registration.repository(name, open.get(name).copied().unwrap_or(0)));
            }
        }
        Ok(QueueListDto {
            queues: queues
                .into_iter()
                .map(|(name, repositories)| QueueSummaryDto { name, repositories })
                .collect(),
            unreadable: read.unreadable,
        })
    }

    /// The open tickets of the queue `name` from every registration, merged
    /// in ready order (no priority last, then priority, then ID), with the
    /// owners each repository gives the queue. A name that is no queue name
    /// is `invalid_input`. A registration that cannot be read is listed with
    /// its code and the others are still given.
    pub fn queue_show(&self, name: &str) -> Result<QueueShowDto, ReadError> {
        if !canonical::is_valid_queue(name) {
            return Err(ReadError::new(ResultCode::InvalidInput));
        }
        let read = self.read_queues(Some(name))?;
        let mut tickets = Vec::new();
        let mut repositories = Vec::new();
        for registration in &read.registrations {
            let open = registration.tickets.len() as u64;
            if open > 0 || registration.owners.contains_key(name) {
                repositories.push(registration.repository(name, open));
            }
            for ticket in &registration.tickets {
                tickets.push(QueueTicketDto {
                    root: registration.root.clone(),
                    id: ticket.id.clone().unwrap_or_default(),
                    slug: ticket.slug.clone(),
                    title: ticket.title.clone(),
                    status: ticket.status.clone(),
                    readiness: ticket
                        .readiness
                        .as_ref()
                        .map_or(ReadinessState::Ready, |readiness| readiness.state),
                    priority: ticket.fields.priority,
                    assignee: ticket.fields.assignee.clone(),
                    worker: ticket.fields.worker.clone(),
                    closing: ticket
                        .closure
                        .as_ref()
                        .is_some_and(|closure| closure.state == ClosureState::Closing),
                });
            }
        }
        // The ready order of one repository (F-14), applied across them.
        tickets.sort_by(|left, right| {
            let key = |ticket: &QueueTicketDto| (ticket.priority.is_none(), ticket.priority);
            (key(left), &left.id, &left.root).cmp(&(key(right), &right.id, &right.root))
        });
        Ok(QueueShowDto {
            name: name.to_owned(),
            tickets,
            repositories,
            unreadable: read.unreadable,
        })
    }

    /// Every registration of the data directory in use: what its covering
    /// workflows declare (`DefinitionTip::Local`, no approvals) and its open
    /// tickets in ready order (those in `queue` only, when one is given).
    /// A registration that cannot be read is put aside with its code.
    fn read_queues(&self, queue: Option<&str>) -> Result<QueueRead, ReadError> {
        let listed = self.list_repositories()?;
        let declarations = Declarations::of(&listed.items);
        let filter = TicketFilter {
            closure: ClosureFilter::Open,
            queue: queue.map_or(PresenceFilter::Any, |queue| {
                PresenceFilter::AnyOf(vec![queue.to_owned()])
            }),
            ..TicketFilter::default()
        };
        let mut registrations = Vec::new();
        let mut unreadable = Vec::new();
        for (index, item) in listed.items.iter().enumerate() {
            let tickets = match declarations.unreadable(index).map_or_else(
                || {
                    self.resolve_repository(Path::new(&item.root))
                        .and_then(|repo| {
                            self.list_tickets_ordered(&repo, &filter, TicketOrder::Priority)
                        })
                        .map_err(|error| error.code())
                },
                Err,
            ) {
                Ok(list) => list.items,
                Err(code) => {
                    unreadable.push(UnreadableRegistrationDto {
                        root: item.root.clone(),
                        code,
                    });
                    continue;
                }
            };
            registrations.push(QueueRegistration {
                root: item.root.clone(),
                owners: declarations.owners(index),
                // A nonconforming entry has no ID and no queue, and nor has
                // one whose worktree is not a valid context: it is in no
                // queue and is never ready.
                tickets: tickets
                    .into_iter()
                    .filter(|ticket| {
                        ticket.kind == ItemDtoKind::Ticket
                            && ticket.id.is_some()
                            && ticket.context.kind != ItemContextKind::Invalid
                    })
                    .collect(),
            });
        }
        Ok(QueueRead {
            registrations,
            unreadable,
        })
    }

    /// The root's registration among every registration of the data
    /// directory, its set at the local primary, which of its files are
    /// published, and the governance judged from the tips.
    fn root_definitions(&self, repo: &ResolvedRepository) -> Result<RootDefinitions, ReadError> {
        let listed = self.list_repositories().map_err(|e| repo.failure(e))?;
        let index = listed
            .items
            .iter()
            .position(|item| Path::new(&item.root) == repo.root())
            .ok_or_else(|| repo.failure(ReadError::new(ResultCode::RepositoryNotRegistered)))?;
        let sets: Vec<RegisteredSet> = listed
            .items
            .iter()
            .map(|registration| registered_set(registration, DefinitionTip::Local))
            .collect();
        let governance = governance(&sets, None);
        let mut published = BTreeMap::new();
        if let Ok(Some(set)) = &sets[index].set {
            let repository = repo.open()?;
            let primary = listed.items[index]
                .configuration
                .primary_branch
                .as_deref()
                .ok_or_else(|| repo.failure(ReadError::new(ResultCode::InvalidConfiguration)))?;
            let local = commit_at(&repository, &format!("refs/heads/{primary}"))
                .and_then(|commit| commit.ok_or(ResultCode::InvalidConfiguration))
                .map_err(|code| repo.failure(ReadError::new(code)))?;
            let configuration = configuration_at(&repository, local)
                .map_err(|code| repo.failure(ReadError::new(code)))?;
            for file in &set.files {
                published.insert(
                    file.path.clone(),
                    published_blob(
                        &repository,
                        &configuration,
                        listed.items[index].publication,
                        &file.path,
                    ),
                );
            }
        }
        Ok(RootDefinitions {
            sets,
            index,
            governance,
            published,
        })
    }
}

/// What the queue reads give of the registrations they could read.
struct QueueRead {
    registrations: Vec<QueueRegistration>,
    unreadable: Vec<UnreadableRegistrationDto>,
}

/// One registration's declared queues and open tickets.
struct QueueRegistration {
    root: String,
    /// The owners each covering workflow gives a queue it declares, by name.
    owners: BTreeMap<String, Vec<String>>,
    /// Its open tickets, in ready order.
    tickets: Vec<ItemDto>,
}

impl QueueRegistration {
    /// The queue `name` here, with `open` tickets.
    fn repository(&self, name: &str, open: u64) -> QueueRepositoryDto {
        let owners = self.owners.get(name).cloned().unwrap_or_default();
        QueueRepositoryDto {
            root: self.root.clone(),
            declared: !owners.is_empty(),
            owners,
            open,
        }
    }
}

/// Which workflows govern each registration of the data directory, judged
/// from the local primaries' tips alone, and so which queues each declares.
struct Declarations {
    /// Every registration, in the order given.
    sets: Vec<RegisteredSet>,
    governance: Governance,
}

impl Declarations {
    fn of(registrations: &[RepositorySummaryDto]) -> Self {
        let sets: Vec<RegisteredSet> = registrations
            .iter()
            .map(|registration| registered_set(registration, DefinitionTip::Local))
            .collect();
        let governance = governance(&sets, None);
        Self { sets, governance }
    }

    /// The code a registration could not be read with.
    fn unreadable(&self, index: usize) -> Option<ResultCode> {
        match &self.sets[index].set {
            Err(code) => Some(*code),
            Ok(_) => None,
        }
    }

    /// The owners of each queue the workflows covering registration `index`
    /// declare, by queue name: the owner each covering workflow gives it,
    /// sorted, each once. A workflow that does not parse declares nothing.
    fn owners(&self, index: usize) -> BTreeMap<String, Vec<String>> {
        let mut owners: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for name in &self.governance.repositories[index].sources {
            let workflow = self
                .governance
                .sources
                .iter()
                .find(|source| &source.name == name)
                .and_then(|source| source.members.first())
                .and_then(|root| self.sets.iter().find(|set| &set.root == root))
                .and_then(|registered| match &registered.set {
                    Ok(Some(set)) => set.workflow.as_ref()?.as_ref().ok(),
                    _ => None,
                });
            for queue in workflow.map_or(&[][..], |workflow| workflow.queues.as_slice()) {
                let list = owners.entry(queue.name.clone()).or_default();
                if !list.contains(&queue.owner) {
                    list.push(queue.owner.clone());
                }
            }
        }
        // The order of the sources is the order of their roots' names, which
        // says nothing; the owners are sorted.
        for list in owners.values_mut() {
            list.sort();
        }
        owners
    }
}

/// What the definition reads share about the root they read.
struct RootDefinitions {
    /// Every registration of the data directory, by root.
    sets: Vec<RegisteredSet>,
    /// The root's place in `sets`.
    index: usize,
    governance: Governance,
    /// Whether each of the root's files is published, by path.
    published: BTreeMap<String, Option<bool>>,
}

impl RootDefinitions {
    /// The root's set, when it has one: a tip with no definition file is none.
    fn set(&self) -> Option<&DefinitionSet> {
        match &self.sets[self.index].set {
            Ok(Some(set)) if !set.files.is_empty() => Some(set),
            _ => None,
        }
    }

    fn published(&self, path: &str) -> Option<bool> {
        self.published.get(path).copied().flatten()
    }

    /// The source the root belongs to, when it is in one.
    fn source(&self) -> Option<&crate::factory::GovernanceSource> {
        let root = &self.sets[self.index].root;
        self.governance
            .sources
            .iter()
            .find(|source| source.members.contains(root))
    }

    fn governance_dto(&self) -> DefinitionGovernanceDto {
        let own = &self.governance.repositories[self.index];
        DefinitionGovernanceDto {
            root: path_text(&own.root),
            state: own.state.as_str(),
            sources: own.sources.iter().map(|root| path_text(root)).collect(),
            code: own.code,
            complete: own.complete,
            unreadable: self
                .governance
                .unreadable
                .iter()
                .map(|root| path_text(root))
                .collect(),
        }
    }

    /// The registrations the root's source covers, in the registry's order:
    /// those it alone covers are governed, those another source covers too
    /// are contested.
    fn covers(&self) -> Vec<CoveredRegistrationDto> {
        let Some(source) = self.source() else {
            return Vec::new();
        };
        self.governance
            .repositories
            .iter()
            .filter(|covered| {
                matches!(
                    covered.state,
                    GovernanceState::Governed | GovernanceState::Conflict
                ) && covered.sources.contains(&source.name)
            })
            .map(|covered| CoveredRegistrationDto {
                root: path_text(&covered.root),
                state: covered.state.as_str(),
            })
            .collect()
    }
}

fn path_text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn problem_dto(problem: &DefinitionProblem) -> DefinitionProblemDto {
    DefinitionProblemDto {
        path: problem.path.clone(),
        code: problem.code.as_str(),
        key: problem.key.clone(),
    }
}

/// The problems of the file at `path`: the workflow's, or the agent's.
fn problems_of_file(set: &DefinitionSet, path: &str) -> Vec<DefinitionProblem> {
    if path == WORKFLOW_PATH {
        return match &set.workflow {
            Some(Err(problems)) => problems.clone(),
            _ => Vec::new(),
        };
    }
    set.agents
        .iter()
        .find(|entry| entry.path == path)
        .map_or_else(Vec::new, agent_problems)
}

fn agent_problems(entry: &AgentEntry) -> Vec<DefinitionProblem> {
    entry.parsed.as_ref().err().cloned().unwrap_or_default()
}

/// Every problem of the set: the workflow's, each agent's in path order, and
/// the set's own.
fn set_problems(set: &DefinitionSet) -> Vec<DefinitionProblem> {
    let mut problems = problems_of_file(set, WORKFLOW_PATH);
    for entry in &set.agents {
        problems.extend(agent_problems(entry));
    }
    problems.extend(set.problems.iter().cloned());
    problems
}

/// One alternative as the input of `agent add` spells it. A condition the
/// alternative does not state is `null`; the readiness every alternative has
/// is not a member.
fn take_dto(alternative: &TakeAlternative) -> TakeAlternativeDto {
    let filter = &alternative.filter;
    let list = |values: &[String]| (!values.is_empty()).then(|| values.to_vec());
    let present = |presence: &PresenceFilter| match presence {
        PresenceFilter::AnyOf(values) => Some(values.clone()),
        PresenceFilter::Any | PresenceFilter::Absent => None,
    };
    TakeAlternativeDto {
        queue: present(&filter.queue),
        status: list(&filter.status),
        ticket_type: list(&filter.ticket_type),
        project: list(&filter.project),
        team: list(&filter.team),
        assignee: present(&filter.assignee),
        no_assignee: matches!(filter.assignee, PresenceFilter::Absent).then_some(true),
        priority: (!filter.priority.is_empty()).then(|| filter.priority.clone()),
        metadata: (!filter.metadata.is_empty()).then(|| {
            filter
                .metadata
                .iter()
                .map(|pair| MetadataConditionDto {
                    key: pair.key.clone(),
                    value: pair.value.clone().unwrap_or_default(),
                })
                .collect()
        }),
        person_commented_since: alternative.person_commented_since.then_some(true),
        changed_since: alternative.changed_since.clone(),
    }
}

/// Whether the blob of `path` at the local primary is the blob of `path` at
/// the published primary, the tracking ref of the configuration's publication
/// remote (decision 3, K-11): `Some(true)` when they are the same,
/// `Some(false)` when they differ or the published primary has no such file,
/// and `None` when the registration has publication off, there is no
/// publication remote, the tracking ref was never fetched, or the local
/// primary has no such file.
pub(crate) fn published_blob(
    repository: &Repository,
    config: &RepositoryConfig,
    publication: Publication,
    path: &str,
) -> Option<bool> {
    if publication == Publication::Off {
        return None;
    }
    let remote = config.publication_remote.as_deref()?;
    let plan = RemoteRefPlan::from_configuration(remote, &config.primary_branch).ok()?;
    let published = commit_at(repository, plan.primary().tracking_ref()).ok()??;
    let local = commit_at(repository, &format!("refs/heads/{}", config.primary_branch)).ok()??;
    let local = blob_at(repository, local, path)?;
    Some(blob_at(repository, published, path) == Some(local))
}

/// The object `path` names in the tree of `commit`.
fn blob_at(repository: &Repository, commit: Oid, path: &str) -> Option<Oid> {
    let tree = repository.find_commit(commit).ok()?.tree().ok()?;
    Some(tree.get_path(Path::new(path)).ok()?.id())
}

/// What one registration's tip holds.
struct TipRead {
    url: Option<RepositoryUrl>,
    pull_request: bool,
    tip_exists: bool,
    set: Option<DefinitionSet>,
}

fn registered_set(registration: &RepositorySummaryDto, tip: DefinitionTip) -> RegisteredSet {
    let root = PathBuf::from(&registration.root);
    let pending_enable = registration
        .setup
        .as_ref()
        .is_some_and(|setup| setup.kind == SetupKind::Enable.as_str());
    if pending_enable {
        return RegisteredSet {
            root,
            url: None,
            pull_request: false,
            tip_exists: false,
            has_configuration: false,
            set: Ok(None),
        };
    }
    match read_tip(
        &root,
        registration.configuration.primary_branch.as_deref(),
        tip,
    ) {
        Ok(read) => RegisteredSet {
            root,
            url: read.url,
            pull_request: read.pull_request,
            tip_exists: read.tip_exists,
            has_configuration: true,
            set: Ok(read.set),
        },
        Err(code) => RegisteredSet {
            root,
            url: None,
            pull_request: false,
            tip_exists: false,
            has_configuration: true,
            set: Err(code),
        },
    }
}

fn read_tip(root: &Path, primary: Option<&str>, tip: DefinitionTip) -> Result<TipRead, ResultCode> {
    let repository = Repository::open(root).map_err(|_| ResultCode::RepositoryInaccessible)?;
    // The index has no primary for a registration whose configuration it
    // has seen missing or invalid.
    let primary = primary.ok_or(ResultCode::InvalidConfiguration)?;
    let local = commit_at(&repository, &format!("refs/heads/{primary}"))?
        .ok_or(ResultCode::InvalidConfiguration)?;
    let local_configuration = configuration_at(&repository, local)?;
    // The index's primary must be the one the configuration committed there
    // names.
    if local_configuration.primary_branch != primary {
        return Err(ResultCode::InvalidConfiguration);
    }
    // The URL is the fetch URL of the remote the local primary's
    // configuration names, for either tip; the tip's configuration gives only
    // the mode.
    let url = remote_url(&repository, &local_configuration);
    let (commit, configuration) = match tip {
        DefinitionTip::Local => (local, local_configuration),
        DefinitionTip::Published => {
            let published = match &local_configuration.publication_remote {
                None => None,
                Some(remote) => {
                    let plan = RemoteRefPlan::from_configuration(
                        remote,
                        &local_configuration.primary_branch,
                    )
                    .map_err(|_| ResultCode::InvalidConfiguration)?;
                    commit_at(&repository, plan.primary().tracking_ref())?
                }
            };
            match published {
                Some(commit) => (commit, configuration_at(&repository, commit)?),
                // Nothing published: no tip and no set, and the local
                // configuration's mode is the best known.
                None => {
                    return Ok(TipRead {
                        url,
                        pull_request: local_configuration.integration() == Integration::PullRequest,
                        tip_exists: false,
                        set: None,
                    });
                }
            }
        }
    };
    let set = read_definition_set(&repository, commit).map_err(|_| ResultCode::InternalError)?;
    Ok(TipRead {
        url,
        pull_request: configuration.integration() == Integration::PullRequest,
        tip_exists: true,
        set,
    })
}

/// The commit `name` points at, or `None` when there is no such ref.
fn commit_at(repository: &Repository, name: &str) -> Result<Option<Oid>, ResultCode> {
    match repository
        .find_reference(name)
        .and_then(|reference| reference.peel_to_commit())
    {
        Ok(commit) => Ok(Some(commit.id())),
        Err(error) if error.code() == ErrorCode::NotFound => Ok(None),
        Err(_) => Err(ResultCode::InternalError),
    }
}

/// The configuration committed at `commit`; missing or invalid is
/// `invalid_configuration`.
fn configuration_at(repository: &Repository, commit: Oid) -> Result<RepositoryConfig, ResultCode> {
    let tree = repository
        .find_commit(commit)
        .and_then(|commit| commit.tree())
        .map_err(|_| ResultCode::InternalError)?;
    let entry = match tree.get_path(Path::new(canonical::CONFIG_PATH)) {
        Ok(entry) => entry,
        Err(error) if error.code() == ErrorCode::NotFound => {
            return Err(ResultCode::InvalidConfiguration);
        }
        Err(_) => return Err(ResultCode::InternalError),
    };
    let blob = repository
        .find_blob(entry.id())
        .map_err(|_| ResultCode::InvalidConfiguration)?;
    std::str::from_utf8(blob.content())
        .ok()
        .and_then(|text| canonical::parse_repository_config(text).ok())
        .ok_or(ResultCode::InvalidConfiguration)
}

/// The publication remote's fetch URL in the clone, normalised. No remote
/// named, a remote the clone lacks or a URL that does not parse gives none.
fn remote_url(repository: &Repository, configuration: &RepositoryConfig) -> Option<RepositoryUrl> {
    let remote = repository
        .find_remote(configuration.publication_remote.as_deref()?)
        .ok()?;
    RepositoryUrl::parse(remote.url()?)
}

#[cfg(test)]
mod tests;
