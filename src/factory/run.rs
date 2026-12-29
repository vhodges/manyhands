//! A run's steps in the dispatcher's tick (K-9 to K-14, design Parts G and H).
//!
//! The tick calls into this module at the places Part G's step table names:
//! [`pay_owed`] sends every write an unended run owes again, before any poll;
//! [`advance`] carries one unended run forward from its step as far as it can
//! go; [`begin`] starts a run for a free worker whose choice is a ticket;
//! [`release`] starts the `release` run of a worker that lets go of a ticket
//! it holds; and [`let_go`] is a run's `letting_go` step. Each step's work is
//! done in order, and every call's answer has the effect K-12 gives it.
//!
//! Part H (restart, K-13): every owed write is sent again under its recorded ID
//! by [`pay_owed`] and each run goes on from its step; a run at `started` or
//! `running` with no live handle was ended with the dispatcher that started it,
//! and the host is asked to pack out ([`after::interrupted`]), never to start
//! again.
//!
//! Task 8 builds the rows `(begin)`, `holding`, `started` and `parked` (for a
//! run with no pass). Task 9 builds, in the `after` submodule, the rows
//! `running`, `returned`, `refused` and `letting_go` ([`release`], [`let_go`])
//! and the guard's one call, `after::check`. Task 10 builds, in the `passed`
//! submodule, a pass's own rows: `passed`, `integrated`, `parked` (with the new
//! tickets of a pass) and `published`.
//!
//! Nothing here depends on GPUI.

/// Ends the process at a fail point of the restart tests, returning `$ret`
/// (or nothing) from the function it is in. A fail point is only there under
/// test.
macro_rules! crash {
    ($report:ident . $hook:ident ( $($arg:expr),* )) => {
        #[cfg(test)]
        {
            if $report.$hook($($arg),*) {
                return;
            }
        }
    };
    ($report:ident . $hook:ident ( $($arg:expr),* ), $ret:expr) => {
        #[cfg(test)]
        {
            if $report.$hook($($arg),*) {
                return $ret;
            }
        }
    };
}

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use git2::{Oid, Repository};
use time::OffsetDateTime;

use super::dispatcher::{EventKind, Publisher, StopReason, is_key_code};
use super::rails;
use super::records::stamp;
use super::setup::CloneFacts;
use super::{AgentDefinition, WorkerFolders, Workflow, setup::clone_state};
use super::{
    Candidate, ChoiceState, DISPATCHER_NAME, FACTORY_EMAIL, FactoryConfig, FactoryIdentity,
    FactoryLock, FactoryStore, HomePlan, ObserveError, OwedKind, PromptValues, RepositoryUrl,
    RunEnded, RunKind, RunOutcome, RunProgress, RunRequest, RunStep, Serving, StepChange,
    StoreChoiceState, TakeAlternative, TicketChange, TicketPark, WorkerHost, WorkerRun,
    prepare_folders, record_fetch, write_pack_in,
};
use crate::canonical::{
    self, CanonicalItem, FIELD_KEYS, ItemId, RELATIONSHIP_KEYS, Ticket,
    fields::{TicketFields, ticket_fields},
};
use crate::repository::{
    BringIn, BringInApplied, BringInPlan, Clock, ClosureFilter, ClosureTips, OperationId,
    PresenceFilter, ReadinessState, RepositoryErrorKind, RepositoryService, RequestId,
    TicketFilter, TicketOrder, WorkerRecordOutcome, WorkerRecordRequest, WorkerRecordValue,
    repository_error_code,
};
use crate::results::{FailureClass, ResultCode};

/// A repository `factory.toml` lists, as a run's steps need it.
pub(super) struct Repo {
    pub name: String,
    pub source: RepositoryUrl,
    /// The clone's root, as the registration holds it.
    pub root: PathBuf,
    pub remote: String,
    pub primary: String,
}

impl Repo {
    /// The repositories of `config` whose clone passed the tick's checks.
    pub(super) fn of(config: &FactoryConfig, directory: &Path, roots: &[PathBuf]) -> Vec<Repo> {
        config
            .repositories
            .iter()
            .zip(roots)
            .filter_map(|(entry, root)| {
                let path = directory.join("clones").join(&entry.name);
                let CloneFacts { remote, primary } = clone_state(directory, entry, &path).ok()?;
                Some(Repo {
                    name: entry.name.clone(),
                    source: entry.url.clone(),
                    root: root.clone(),
                    remote,
                    primary,
                })
            })
            .collect()
    }

    fn branch(ticket: &ItemId) -> String {
        format!("refs/heads/manyhands/ticket/{ticket}")
    }

    pub(super) fn published_branch(&self, ticket: &ItemId) -> String {
        format!("refs/remotes/{}/manyhands/ticket/{ticket}", self.remote)
    }

    pub(super) fn published_primary(&self) -> String {
        format!("refs/remotes/{}/{}", self.remote, self.primary)
    }

    fn primary_ref(&self) -> String {
        format!("refs/heads/{}", self.primary)
    }
}

/// How many times a request is sent in one tick: the first sending and at
/// most three more (R-14, ruling 8-8).
const SENDINGS: usize = 4;

/// What counts per tick: how many times each request was sent and how many
/// requests each run published under.
#[derive(Default)]
pub(super) struct Counts {
    sendings: HashMap<String, usize>,
    /// How many requests each branch's publication sent, by run and ticket
    /// (ruling 10-15).
    publications: HashMap<(i64, String), usize>,
    /// What a synchronization `pay_owed` sent again was stopped by, by run and
    /// ticket, for the run's step to carry out (K-12): `merge_required` and
    /// `push_rejected` poll, record and bring in again before a new request;
    /// `ticket_closed` and `remote_branch_deleted` park (or end the run before
    /// it) without a second request.
    stopped: HashMap<(i64, String), Synced>,
}

/// What a run's steps read and write: the library, the store, the host that
/// runs start on, and the publisher that polls and synchronizes (R-18).
pub(super) struct RunEnv<'e> {
    pub service: &'e RepositoryService,
    pub store: &'e FactoryStore,
    pub config: &'e FactoryConfig,
    pub directory: &'e Path,
    pub clock: &'e dyn Clock,
    pub host: &'e mut dyn WorkerHost,
    pub publisher: &'e mut dyn Publisher,
    pub lock: Option<&'e FactoryLock>,
    pub repos: &'e [Repo],
    /// What the definitions and pauses read at the tick's polls say runs
    /// where.
    pub serving: &'e Serving,
    /// By repository name: the workflow of the source that governs it, from
    /// the same read as `serving` (an agent's definition and the workflow it
    /// is judged by are one approved read).
    pub workflows: &'e BTreeMap<String, Workflow>,
    /// The runs started on the host, by run ID, until their end is taken.
    pub live: &'e mut Vec<(i64, Box<dyn WorkerRun>)>,
    pub counts: &'e mut Counts,
}

/// What something of the operator is to be told (K-14), before it is cleaned
/// and sent. Reasons are closed codes; nothing here is a path, a ref name, a
/// commit ID or an OS or libgit2 message.
pub(super) struct Told {
    /// `run:<repository>:<ticket>`.
    pub subject: String,
    pub repository: String,
    pub ticket: ItemId,
    pub reason: String,
    pub detail: String,
}

/// What the operator is told, or no longer remembered to have been told
/// (ruling 9-6): the notices of a tick are applied in the order they
/// happened in.
pub(super) enum Voiced {
    Tell(Told),
    /// The subject is forgotten: a later wait for the same reason is told.
    Forget(String),
}

/// What a call into this module says: the events to print, the notices to
/// tell, and a stop the dispatcher must take (a key code, a lost lock, the
/// store). After a stop, nothing more of the tick's runs happens (ruling
/// 8-11).
#[derive(Default)]
pub(super) struct Report {
    pub events: Vec<EventKind>,
    pub told: Vec<Voiced>,
    pub stop: Option<StopReason>,
    /// The recordings made, in order: a repository's name and whether Git
    /// could read its clone (K-14, carried finding 1). A clone that fails
    /// Cycle 05's checks is neither.
    pub recordings: Vec<(String, bool)>,
}

/// Where a step stands after a piece of its work.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Flow {
    /// Go on to the next piece.
    Go,
    /// The run waits at its step for the next tick.
    Wait,
    /// The run ended, or parked: nothing more of its steps.
    Over,
}

/// The arguments an owed `worker_record` is journaled with: the ticket and
/// the record's value (the worker's identity and `since` as the store stamps
/// it), or `null` to clear it. Written once, here, so that what a step owes
/// and what a restart sends again are the same.
pub(super) fn worker_record_arguments(
    ticket: &ItemId,
    record: Option<(&str, OffsetDateTime)>,
    status: Option<&str>,
) -> serde_json::Value {
    let record = record.map(|(worker, since)| {
        serde_json::json!({
            "worker": FactoryIdentity::worker(worker).text(),
            "since": stamp(since).unwrap_or_default(),
        })
    });
    serde_json::json!({ "ticket": ticket.to_string(), "record": record, "status": status })
}

/// The arguments an owed `sync` is journaled with: the ticket.
pub(super) fn sync_arguments(ticket: &ItemId) -> serde_json::Value {
    serde_json::json!({ "ticket": ticket.to_string() })
}

fn bring_in_arguments(ticket: &ItemId, from: Oid, to: Oid, merges: &[Oid]) -> serde_json::Value {
    serde_json::json!({
        "ticket": ticket.to_string(),
        "from": from.to_string(),
        "to": to.to_string(),
        "merges": merges.iter().map(ToString::to_string).collect::<Vec<_>>(),
    })
}

fn repo_of<'e>(env: &RunEnv<'e>, source: &RepositoryUrl) -> Option<&'e Repo> {
    let repos: &'e [Repo] = env.repos;
    repos.iter().find(|repo| repo.source == *source)
}

fn store_failed<T, E>(report: &mut Report, result: Result<T, E>) -> Option<T> {
    match result {
        Ok(value) => Some(value),
        Err(_) => {
            report.stop = Some(StopReason::Store);
            None
        }
    }
}

/// The operator is told, once per reason, that `ticket`'s run waits.
fn waits_on(report: &mut Report, repo: &Repo, ticket: &ItemId, reason: &str) {
    report.told.push(Voiced::Tell(Told {
        subject: run_subject(repo, ticket),
        repository: repo.name.clone(),
        ticket: ticket.clone(),
        reason: reason.to_owned(),
        detail: format!("a run on {ticket} in {} waits: {reason}", repo.name),
    }));
}

fn run_subject(repo: &Repo, ticket: &ItemId) -> String {
    format!("run:{}:{ticket}", repo.name)
}

/// A run of `ticket` published something, or the ticket was let go: what it
/// waited for is over, so a later wait for the same reason is told again
/// (ruling 9-6).
fn forgets_the_waits(report: &mut Report, repo: &Repo, ticket: &ItemId) {
    report.told.push(Voiced::Forget(run_subject(repo, ticket)));
}

fn lock_lost(env: &RunEnv<'_>) -> bool {
    env.lock.is_some_and(|lock| !lock.still_held())
}

// -- polling ----------------------------------------------------------------

/// Polls `repo` and records what the poll brought, as the tick's polls do
/// (K-10). Whether it went: a key answer stops the dispatcher, and any answer
/// but `ok` leaves the run waiting.
fn poll(env: &mut RunEnv<'_>, repo: &Repo, report: &mut Report) -> bool {
    let now = env.clock.now();
    let request = RequestId::new();
    if store_failed(report, env.store.begin_poll(&repo.source, request, now)).is_none() {
        return false;
    }
    let code = env.publisher.poll(&repo.root, &request);
    report.events.push(EventKind::Polled {
        repository: repo.name.clone(),
        code,
    });
    let finished = env.store.end_poll(&repo.source).and_then(|()| {
        env.store
            .repository_polled(&repo.source, now, code.as_str())
    });
    if store_failed(report, finished).is_none() {
        return false;
    }
    recorded(env, repo, report);
    if is_key_code(code) {
        report.stop = Some(StopReason::Key(code));
        return false;
    }
    code == ResultCode::Ok && report.stop.is_none()
}

/// A poll in a run's step: when the repository answers anything but `ok` the
/// run waits. A key code stops the dispatcher; a transient answer (`busy`, a
/// transport failure) waits in silence and is tried again at the next tick;
/// any other answer is told once under `run:` with its code (K-12).
fn poll_run(env: &mut RunEnv<'_>, repo: &Repo, ticket: &ItemId, report: &mut Report) -> bool {
    let before = report.events.len();
    if poll(env, repo, report) {
        return true;
    }
    if report.stop.is_none()
        && let Some(EventKind::Polled { code, .. }) = report.events.get(before)
        && code.failure_class() != Some(FailureClass::Transient)
    {
        let code = *code;
        waits_on(report, repo, ticket, code.as_str());
    }
    false
}

/// Records what a fetch brought into `repo`'s clone.
fn recorded(env: &RunEnv<'_>, repo: &Repo, report: &mut Report) {
    let result = Repository::open(&repo.root)
        .map_err(ObserveError::Git)
        .and_then(|git| record_fetch(env.store, &git, &repo.source, &repo.remote, &repo.primary));
    match result {
        Ok(found) => {
            report.recordings.push((repo.name.clone(), true));
            if found.commits + found.comment_events + found.change_events > 0 {
                report.events.push(EventKind::Recorded {
                    repository: repo.name.clone(),
                    commits: found.commits,
                    comments: found.comment_events,
                    changes: found.change_events,
                });
            }
        }
        Err(ObserveError::Store(_)) => report.stop = Some(StopReason::Store),
        Err(ObserveError::Git(_)) => report.recordings.push((repo.name.clone(), false)),
        Err(ObserveError::Repository(_)) => {}
    }
}

// -- is the ticket still the worker's candidate ----------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum Candidacy {
    Yes,
    No,
    /// It could not be read: the run waits.
    Unknown,
}

/// The text of `path` at `reference`, when both exist.
pub(super) fn file_at(git: &Repository, reference: &str, path: &str) -> Option<String> {
    let tip = git.refname_to_id(reference).ok()?;
    let tree = git.find_commit(tip).ok()?.tree().ok()?;
    let entry = tree.get_path(Path::new(path)).ok()?;
    let blob = git.find_blob(entry.id()).ok()?;
    String::from_utf8(blob.content().to_vec()).ok()
}

pub(super) fn ticket_path(ticket: &ItemId) -> String {
    format!(".manyhands/tickets/{ticket}/ticket.md")
}

pub(super) fn parse_ticket(ticket: &ItemId, text: &str) -> Option<Ticket> {
    match canonical::parse_item(Path::new(&ticket_path(ticket)), text) {
        Ok(CanonicalItem::Ticket(file)) => Some(file),
        _ => None,
    }
}

/// Whether one `take` alternative lists the ticket as `TicketFilter::matches`
/// lists an index item (`src/repository/read/items.rs`): its status, type,
/// project, team, queue, assignee, priority and metadata from the parsed file,
/// its closure from `closed_at`, its readiness from the index (`ready`), and
/// the alternative's own factory conditions through `conditions`.
pub(super) fn matches_take(
    file: &Ticket,
    ready: bool,
    conditions: &dyn Fn(&TakeAlternative) -> bool,
    alternative: &TakeAlternative,
) -> bool {
    let fields = ticket_fields(file);
    let filter = &alternative.filter;
    let any_of = |wanted: &[String], stored: Option<&String>| {
        wanted.is_empty() || stored.is_some_and(|stored| wanted.contains(stored))
    };
    let presence = |wanted: &PresenceFilter, stored: Option<&String>| match wanted {
        PresenceFilter::Any => true,
        PresenceFilter::AnyOf(list) => list.is_empty() || stored.is_some_and(|s| list.contains(s)),
        PresenceFilter::Absent => stored.is_none(),
    };
    let open = file.closed_at.is_none();
    let closure = match filter.closure {
        ClosureFilter::Open => open,
        ClosureFilter::Closed => !open,
        ClosureFilter::Closing => false,
        ClosureFilter::All => true,
    };
    closure
        && any_of(&filter.status, Some(&file.status))
        && any_of(&filter.ticket_type, Some(&file.ticket_type))
        && any_of(&filter.project, file.project.as_ref())
        && any_of(&filter.team, file.team.as_ref())
        && presence(&filter.queue, fields.queue.as_ref())
        && presence(&filter.assignee, fields.assignee.as_ref())
        && (filter.priority.is_empty()
            || fields
                .priority
                .is_some_and(|priority| filter.priority.contains(&priority)))
        && metadata_holds(file, &filter.metadata)
        && (filter.readiness.is_none() || ready)
        && conditions(alternative)
}

/// The metadata conditions as the index reads them: a key of the file that is
/// not a relationship or field key, whose scalar (or an element of whose list)
/// is the text.
fn metadata_holds(file: &Ticket, wanted: &[crate::repository::MetadataMatch]) -> bool {
    fn scalar_is(value: &serde_yaml::Value, text: &str) -> bool {
        match value {
            serde_yaml::Value::String(string) => string == text,
            serde_yaml::Value::Number(number) => number.to_string() == text,
            serde_yaml::Value::Bool(boolean) => (if *boolean { "true" } else { "false" }) == text,
            _ => false,
        }
    }
    wanted.iter().all(|wanted| {
        if RELATIONSHIP_KEYS.contains(&wanted.key.as_str())
            || FIELD_KEYS.contains(&wanted.key.as_str())
        {
            return false;
        }
        file.unknown.get(wanted.key.as_str()).is_some_and(|value| {
            wanted.value.as_ref().is_none_or(|text| match value {
                serde_yaml::Value::Sequence(items) => {
                    items.iter().any(|item| scalar_is(item, text))
                }
                scalar => scalar_is(scalar, text),
            })
        })
    })
}

/// Whether `ticket` is still `agent`'s to take in `repo` (K-10): the agent
/// runs here, and some alternative of its `take` lists the ticket as its file
/// at the published tip (the published ticket branch's, else the published
/// primary's) has it, with its readiness from the index and the factory
/// conditions from the store, a run of its own not counted.
///
/// `holder` is the worker of a run already holding the ticket: a ticket that
/// names it and is at the agent's `take_status` is the run's own take, which
/// moved the status the `take` filter reads, so it stays a candidate.
fn candidacy(
    env: &RunEnv<'_>,
    agent: &str,
    ticket: &ItemId,
    repo: &Repo,
    holder: Option<&str>,
) -> Candidacy {
    let Some(definition) = env
        .serving
        .serves
        .get(agent)
        .and_then(|served| served.iter().find(|(name, _)| *name == repo.name))
        .map(|(_, definition)| definition)
    else {
        return Candidacy::No;
    };
    let Ok(git) = Repository::open(&repo.root) else {
        return Candidacy::Unknown;
    };
    let text = file_at(&git, &repo.published_branch(ticket), &ticket_path(ticket))
        .or_else(|| file_at(&git, &repo.published_primary(), &ticket_path(ticket)));
    let Some(file) = text.and_then(|text| parse_ticket(ticket, &text)) else {
        return Candidacy::No;
    };
    let fields: TicketFields = ticket_fields(&file);
    if !fields.problems.is_empty() || fields.queue.is_none() || file.closed_at.is_some() {
        return Candidacy::No;
    }
    // `ticket close` leaves the closure on the published primary and the
    // ticket's own branch open: the ticket is closed all the same.
    if file_at(&git, &repo.published_primary(), &ticket_path(ticket))
        .and_then(|text| parse_ticket(ticket, &text))
        .is_some_and(|primary| primary.closed_at.is_some())
    {
        return Candidacy::No;
    }
    let Ok(resolved) = env.service.resolve_repository(&repo.root) else {
        return Candidacy::Unknown;
    };
    // Readiness is the index's: its dependencies' state. A ticket the clone
    // closed but has not published reads as it does open.
    let ready = match env.service.list_tickets_ordered(
        &resolved,
        &TicketFilter {
            closure: ClosureFilter::All,
            ..TicketFilter::default()
        },
        TicketOrder::Priority,
    ) {
        Ok(list) => list.items.iter().any(|item| {
            item.id.as_deref() == Some(&ticket.to_string())
                && item
                    .readiness
                    .as_ref()
                    .is_some_and(|readiness| readiness.state == ReadinessState::Ready)
        }),
        Err(_) => return Candidacy::Unknown,
    };
    let own_take = holder.is_some_and(|holder| {
        fields
            .worker
            .as_ref()
            .is_some_and(|record| record.worker == FactoryIdentity::worker(holder).text())
            && definition.take_status.as_deref() == Some(file.status.as_str())
    });
    let state = StoreChoiceState::new(env.store, env.config);
    let conditions = |alternative: &TakeAlternative| {
        (!alternative.person_commented_since
            || state.person_commented_since(&repo.name, ticket, agent))
            && alternative
                .changed_since
                .as_ref()
                .is_none_or(|other| state.changed_since(&repo.name, ticket, other))
    };
    // The run's own take moved only the status: every other predicate still
    // holds, so a person's later change to the queue, assignee or readiness
    // still unseats the run.
    if definition.take.iter().any(|alternative| {
        if own_take {
            let mut unstatused = alternative.clone();
            unstatused.filter.status.clear();
            matches_take(&file, ready, &conditions, &unstatused)
        } else {
            matches_take(&file, ready, &conditions, alternative)
        }
    }) {
        Candidacy::Yes
    } else {
        Candidacy::No
    }
}

// -- the library's writes ---------------------------------------------------

/// What came of bringing the published branch and primary into a ticket's
/// branch.
enum Brought {
    Done,
    Conflict(String),
    Waits,
}

/// "Bring in" (Part G): `prepare_bring_in`, `owe(bring_in)`, `apply_bring_in`,
/// `paid`, into `ticket`'s branch: `first` (a run's tip) when there is one,
/// the published ticket branch (when there is one) and then the published
/// primary. A bring-in that starts again after a stale owed one is a new
/// write, owed under a new operation ID (ruling 10-10).
fn bring_in(
    env: &RunEnv<'_>,
    run: &RunProgress,
    repo: &Repo,
    ticket: &ItemId,
    first: Option<(Oid, String)>,
    report: &mut Report,
) -> Brought {
    let Ok(git) = Repository::open(&repo.root) else {
        waits_on(report, repo, &run.ticket, "repository_unreadable");
        return Brought::Waits;
    };
    let mut commits: Vec<(Oid, String)> = first.into_iter().collect();
    if let Ok(published) = git.refname_to_id(&repo.published_branch(ticket)) {
        commits.push((
            published,
            format!("Merge published ticket branch into ticket {ticket}"),
        ));
    }
    let Ok(primary) = git.refname_to_id(&repo.published_primary()) else {
        waits_on(report, repo, &run.ticket, "primary_missing");
        return Brought::Waits;
    };
    commits.push((primary, format!("Merge primary into ticket {ticket}")));
    for _ in 0..3 {
        let plan = env.service.prepare_bring_in(BringIn {
            root: repo.root.clone(),
            ticket: ticket.clone(),
            commits: commits.clone(),
        });
        match plan {
            Ok(BringInPlan::Contained) => return Brought::Done,
            Ok(BringInPlan::Conflict { path, .. }) => return Brought::Conflict(path),
            Ok(BringInPlan::IdentityRequired) => {
                waits_on(report, repo, &run.ticket, "identity_required");
                return Brought::Waits;
            }
            Err(error) => {
                waits_on(
                    report,
                    repo,
                    &run.ticket,
                    repository_error_code(error.kind).as_str(),
                );
                return Brought::Waits;
            }
            Ok(BringInPlan::Ready { from, to, merges }) => {
                let Some(seq) = store_failed(
                    report,
                    env.store.owe(
                        run.run,
                        OwedKind::BringIn,
                        &OperationId::new().to_string(),
                        &bring_in_arguments(ticket, from, to, &merges),
                    ),
                ) else {
                    return Brought::Waits;
                };
                crash!(report.before_call(OwedKind::BringIn), Brought::Waits);
                match apply_owed_bring_in(env, run, repo, ticket, seq, from, to, report) {
                    Some(true) => return Brought::Done,
                    // The branch was at neither commit: paid, and the step
                    // brings in again.
                    Some(false) => {}
                    None => return Brought::Waits,
                }
            }
        }
    }
    waits_on(report, repo, &run.ticket, "bring_in_retries");
    Brought::Waits
}

/// Sends an owed `bring_in` (`apply_bring_in`) and pays it when its answer
/// finishes it. `Some(true)` it is done, `Some(false)` the branch was at
/// neither commit (paid: the step starts again), `None` it waits.
#[allow(clippy::too_many_arguments)]
fn apply_owed_bring_in(
    env: &RunEnv<'_>,
    run: &RunProgress,
    repo: &Repo,
    ticket: &ItemId,
    seq: i64,
    from: Oid,
    to: Oid,
    report: &mut Report,
) -> Option<bool> {
    let applied = env.service.apply_bring_in(&repo.root, ticket, from, to);
    let paid = |report: &mut Report| {
        store_failed(report, env.store.paid(run.run, seq, env.clock.now())).is_some()
    };
    match applied {
        Ok(BringInApplied::Moved | BringInApplied::AlreadyThere) => {
            crash!(report.before_paid(OwedKind::BringIn), None);
            paid(report).then_some(true)
        }
        Ok(BringInApplied::IdentityRequired) => {
            waits_on(report, repo, &run.ticket, "identity_required");
            None
        }
        // Only a branch at neither commit is K-12's "paid; the step starts
        // again". A lock file left on the ref and a checkout that stopped
        // part way (the same kind) wait for a person: owed, and told.
        Err(error) if error.kind == RepositoryErrorKind::MismatchedAuthoringContext => {
            let tip = Repository::open(&repo.root)
                .ok()
                .and_then(|git| git.refname_to_id(&Repo::branch(ticket)).ok());
            if tip.is_some_and(|tip| tip != from && tip != to) {
                paid(report).then_some(false)
            } else {
                waits_on(
                    report,
                    repo,
                    &run.ticket,
                    repository_error_code(error.kind).as_str(),
                );
                None
            }
        }
        Err(error) => {
            waits_on(
                report,
                repo,
                &run.ticket,
                repository_error_code(error.kind).as_str(),
            );
            None
        }
    }
}

enum Recorded {
    Done,
    Closed,
    Waits,
}

/// The worker record (K-3): unless the ticket's file at the branch's tip
/// already names the worker, `owe(worker_record)` and write it.
fn write_record(env: &RunEnv<'_>, run: &RunProgress, repo: &Repo, report: &mut Report) -> Recorded {
    let Ok(git) = Repository::open(&repo.root) else {
        waits_on(report, repo, &run.ticket, "repository_unreadable");
        return Recorded::Waits;
    };
    let identity = FactoryIdentity::worker(&run.worker).text();
    let file = file_at(&git, &Repo::branch(&run.ticket), &ticket_path(&run.ticket))
        .and_then(|text| parse_ticket(&run.ticket, &text));
    let names_worker = file.as_ref().is_some_and(|file| {
        ticket_fields(file)
            .worker
            .is_some_and(|record| record.worker == identity)
    });
    if names_worker {
        return Recorded::Done;
    }
    let status = file.as_ref().and_then(|file| {
        let definition = env
            .serving
            .serves
            .get(&run.agent)
            .and_then(|served| served.iter().find(|(name, _)| *name == repo.name))
            .map(|(_, definition)| definition)?;
        let workflow = env.workflows.get(&repo.name)?;
        take_status(definition, workflow, &file.status)
    });
    let since = env.clock.now();
    let operation = OperationId::new();
    let Some(seq) = store_failed(
        report,
        env.store.owe(
            run.run,
            OwedKind::WorkerRecord,
            &operation.to_string(),
            &worker_record_arguments(&run.ticket, Some((&run.worker, since)), status.as_deref()),
        ),
    ) else {
        return Recorded::Waits;
    };
    crash!(report.before_call(OwedKind::WorkerRecord), Recorded::Waits);
    send_record(
        env,
        run,
        repo,
        seq,
        operation,
        Some((identity, since)),
        status,
        report,
    )
}

/// The status a take gives a ticket at `current`, with the worker record: the
/// agent's `take_status`, unless the ticket is at it already or at a status
/// only a person moves it off. The approval status is one of those, since
/// leaving it revokes the approval.
pub(super) fn take_status(
    definition: &AgentDefinition,
    workflow: &Workflow,
    current: &str,
) -> Option<String> {
    definition
        .take_status
        .as_deref()
        .filter(|status| *status != current && !workflow.is_reserved_status(current))
        .map(str::to_owned)
}

/// Sends an owed `worker_record` with its record, or with none to remove it.
#[allow(clippy::too_many_arguments)] // The record and the take's status travel together.
fn send_record(
    env: &RunEnv<'_>,
    run: &RunProgress,
    repo: &Repo,
    seq: i64,
    operation: OperationId,
    record: Option<(String, OffsetDateTime)>,
    status: Option<String>,
    report: &mut Report,
) -> Recorded {
    let written = env.service.write_worker_record(WorkerRecordRequest {
        root: repo.root.clone(),
        ticket: run.ticket.clone(),
        operation_id: operation,
        record: record.map(|(worker, since)| WorkerRecordValue { worker, since }),
        status,
    });
    let paid = |report: &mut Report| {
        store_failed(report, env.store.paid(run.run, seq, env.clock.now())).is_some()
    };
    match written {
        Ok(WorkerRecordOutcome::Written(_) | WorkerRecordOutcome::AlreadySo) => {
            crash!(report.before_paid(OwedKind::WorkerRecord), Recorded::Waits);
            if paid(report) {
                Recorded::Done
            } else {
                Recorded::Waits
            }
        }
        // The index hand-off is still owed: the same ID is sent again at the
        // next tick, and the save's recovery finishes it.
        Ok(WorkerRecordOutcome::IndexPending) => Recorded::Waits,
        Ok(WorkerRecordOutcome::IdentityRequired) => {
            waits_on(report, repo, &run.ticket, "identity_required");
            Recorded::Waits
        }
        Err(error) if error.kind == RepositoryErrorKind::TicketClosed => {
            if paid(report) {
                Recorded::Closed
            } else {
                Recorded::Waits
            }
        }
        Err(error) => {
            waits_on(
                report,
                repo,
                &run.ticket,
                repository_error_code(error.kind).as_str(),
            );
            Recorded::Waits
        }
    }
}

// -- publishing -------------------------------------------------------------

/// Records as the dispatcher's every commit the branch holds that no
/// published ref reaches and that is authored exactly as the dispatcher (R-27).
fn record_dispatcher_commits(
    env: &RunEnv<'_>,
    run: &RunProgress,
    repo: &Repo,
    ticket: &ItemId,
    report: &mut Report,
) -> bool {
    let Ok(git) = Repository::open(&repo.root) else {
        waits_on(report, repo, &run.ticket, "repository_unreadable");
        return false;
    };
    let Ok(tip) = git.refname_to_id(&Repo::branch(ticket)) else {
        waits_on(report, repo, &run.ticket, "branch_missing");
        return false;
    };
    let Ok(mut walk) = git.revwalk() else {
        return false;
    };
    if walk.push(tip).is_err() {
        return false;
    }
    if let Ok(references) = git.references_glob(&format!("refs/remotes/{}/*", repo.remote)) {
        for reference in references.flatten() {
            if let Some(target) = reference
                .resolve()
                .ok()
                .and_then(|resolved| resolved.target())
            {
                let _ = walk.hide(target);
            }
        }
    }
    let commits: Vec<Oid> = walk
        .flatten()
        .filter(|oid| {
            git.find_commit(*oid).is_ok_and(|commit| {
                let author = commit.author();
                author.name() == Some(DISPATCHER_NAME) && author.email() == Some(FACTORY_EMAIL)
            })
        })
        .collect();
    if commits.is_empty() {
        return true;
    }
    store_failed(
        report,
        env.store
            .record_published(&repo.source, None, &commits, None),
    )
    .is_some()
}

/// Whether the branch holds nothing its published copy lacks (ruling 8-7).
fn nothing_to_publish(git: &Repository, repo: &Repo, ticket: &ItemId) -> bool {
    let (Ok(local), Ok(published)) = (
        git.refname_to_id(&Repo::branch(ticket)),
        git.refname_to_id(&repo.published_branch(ticket)),
    ) else {
        return false;
    };
    local == published || git.graph_descendant_of(published, local).unwrap_or(false)
}

/// How a synchronization ended, once K-12's effect of its answers is done.
#[derive(Clone, Copy)]
enum Synced {
    /// Published (or already so), paid.
    Done,
    /// Stopped by `merge_required` or `push_rejected`; cancelled, sent once
    /// more, paid: the branches are brought in again and a new request sent.
    Retry,
    /// `ticket_closed`; cancelled, sent once more, paid.
    Closed,
    /// `remote_branch_deleted`; cancelled, sent once more, paid.
    Deleted,
    /// The run waits; the write stays owed or is paid, as the answer made it.
    Waits,
}

/// Sends `request` for `ticket`'s branch, for `run`, and gives each answer
/// K-12's effect. `carried`: the request was owed from an earlier tick (sent
/// again by `pay_owed`), so a `discovery_pending` that still stands after its
/// sendings is told.
#[allow(clippy::too_many_arguments)]
fn send_sync(
    env: &mut RunEnv<'_>,
    run: &RunProgress,
    repo: &Repo,
    ticket: &ItemId,
    seq: i64,
    request: RequestId,
    carried: bool,
    report: &mut Report,
) -> Synced {
    let key = request.to_string();
    let mut pending = false;
    loop {
        let sent = env.counts.sendings.entry(key.clone()).or_default();
        if *sent >= SENDINGS {
            if pending && carried {
                waits_on(
                    report,
                    repo,
                    &run.ticket,
                    ResultCode::DiscoveryPending.as_str(),
                );
            }
            return Synced::Waits;
        }
        *sent += 1;
        if lock_lost(env) {
            report.stop = Some(StopReason::LockLost);
            return Synced::Waits;
        }
        let code = env.publisher.sync(&repo.root, ticket, &request);
        match code {
            ResultCode::Ok | ResultCode::AlreadyApplied => {
                if code == ResultCode::Ok {
                    // Something was published: what a run waited for is over.
                    forgets_the_waits(report, repo, &run.ticket);
                }
                recorded(env, repo, report);
                crash!(report.before_paid(OwedKind::Sync), Synced::Waits);
                return if store_failed(report, env.store.paid(run.run, seq, env.clock.now()))
                    .is_some()
                {
                    Synced::Done
                } else {
                    Synced::Waits
                };
            }
            ResultCode::DiscoveryPending => {
                // Published: the same request is sent again. A request sent
                // again after an earlier tick published at its first sending.
                if !carried {
                    forgets_the_waits(report, repo, &run.ticket);
                }
                recorded(env, repo, report);
                pending = true;
            }
            code if is_key_code(code) => {
                report.stop = Some(StopReason::Key(code));
                return Synced::Waits;
            }
            code if code.failure_class() == Some(FailureClass::Transient)
                && code != ResultCode::PollYielding =>
            {
                return Synced::Waits;
            }
            code => {
                // Any other answer: it is recorded with the owed write, so a
                // restart finishes the stop by it (K-12, R-30), and then the
                // request is cancelled and sent once more.
                if store_failed(report, env.store.stopped(run.run, seq, code.as_str())).is_none() {
                    return Synced::Waits;
                }
                crash!(report.at(crash::Where::AfterStopRecorded), Synced::Waits);
                return finish_stopped(env, run, repo, ticket, seq, request, code.as_str(), report);
            }
        }
    }
}

/// K-12's "any other answer" of a synchronization, `code` being the first
/// answer, which the owed write holds: `cancel_request`, then the same request
/// once more; whatever that answers, the write is paid and the reservation is
/// free. Then, by the first answer, the step goes on. The resend counts toward
/// the request's four sendings (ruling 8-8): at the limit the request stays
/// owed and nothing more is sent in this tick; the next tick's `pay_owed`
/// finishes it, as it does after a restart.
#[allow(clippy::too_many_arguments)]
fn finish_stopped(
    env: &mut RunEnv<'_>,
    run: &RunProgress,
    repo: &Repo,
    ticket: &ItemId,
    seq: i64,
    request: RequestId,
    code: &str,
    report: &mut Report,
) -> Synced {
    let sent = env.counts.sendings.entry(request.to_string()).or_default();
    if *sent >= SENDINGS {
        return Synced::Waits;
    }
    *sent += 1;
    if lock_lost(env) {
        report.stop = Some(StopReason::LockLost);
        return Synced::Waits;
    }
    env.publisher.cancel(&request);
    env.publisher.sync(&repo.root, ticket, &request);
    crash!(report.at(crash::Where::BeforeStoppedPaid), Synced::Waits);
    if store_failed(report, env.store.paid(run.run, seq, env.clock.now())).is_none() {
        return Synced::Waits;
    }
    match code {
        "merge_required" | "push_rejected" => Synced::Retry,
        "ticket_closed" => Synced::Closed,
        "remote_branch_deleted" => Synced::Deleted,
        other => {
            // A recorded code that is none of the library's is a store
            // somebody changed: it fails closed, and the stored text is never
            // told.
            let known = ResultCode::ALL
                .iter()
                .find(|known| known.as_str() == other)
                .map_or(OWED_UNREADABLE, |known| known.as_str());
            waits_on(report, repo, &run.ticket, known);
            Synced::Waits
        }
    }
}

/// What publishing a ticket's branch came to.
#[derive(PartialEq, Eq)]
enum Published {
    Done,
    Closed,
    Deleted,
    Conflict(String),
    Waits,
}

/// Whether `run` has already sent `ticket`'s branch a synchronization request.
fn sent_before(run: &RunProgress, ticket: &ItemId) -> bool {
    run.owed.iter().any(|owed| {
        owed.kind == OwedKind::Sync
            && owed.arguments["ticket"].as_str() == Some(&ticket.to_string())
    })
}

/// "Publish" (Part G) `ticket`'s branch: record the dispatcher's commits,
/// check the lock, `owe(sync)`, send, and give each answer its effect. A
/// request that stops at `merge_required` is followed by a poll, a bring-in
/// and a new request, at most four requests in a tick for the branch (ruling
/// 10-15). A new ticket's branch, which the clone has no tracking ref for
/// until a fetch, is polled for first, so that a request an earlier tick sent
/// and a poll never brought in is not sent again (ruling 8-7).
fn publish(
    env: &mut RunEnv<'_>,
    run: &RunProgress,
    repo: &Repo,
    ticket: &ItemId,
    report: &mut Report,
) -> Published {
    // A branch the clone has no tracking ref for is polled for only when this
    // run already sent it a request, so that what an earlier tick sent and no
    // poll brought in is not sent again (ruling 10-17).
    let mut looked = *ticket == run.ticket || !sent_before(run, ticket);
    // What a resend of this branch's owed request was stopped by (K-12).
    if let Some(stopped) = env.counts.stopped.remove(&(run.run, ticket.to_string())) {
        match stopped {
            Synced::Closed | Synced::Deleted => {
                let code = if matches!(stopped, Synced::Closed) {
                    ResultCode::TicketClosed
                } else {
                    ResultCode::RemoteBranchDeleted
                };
                if *ticket != run.ticket {
                    waits_on(report, repo, &run.ticket, code.as_str());
                    return Published::Waits;
                }
                return if matches!(stopped, Synced::Closed) {
                    Published::Closed
                } else {
                    Published::Deleted
                };
            }
            _ => {
                if !poll_run(env, repo, &run.ticket, report) {
                    return Published::Waits;
                }
                // That poll is the one the loop would make.
                looked = true;
                match bring_in(env, run, repo, ticket, None, report) {
                    Brought::Done => {}
                    Brought::Conflict(path) => return Published::Conflict(path),
                    Brought::Waits => return Published::Waits,
                }
            }
        }
    }
    loop {
        if !record_dispatcher_commits(env, run, repo, ticket, report) {
            return Published::Waits;
        }
        let Ok(git) = Repository::open(&repo.root) else {
            waits_on(report, repo, &run.ticket, "repository_unreadable");
            return Published::Waits;
        };
        if !looked {
            looked = true;
            if git.refname_to_id(&repo.published_branch(ticket)).is_err() {
                drop(git);
                if !poll_run(env, repo, &run.ticket, report) {
                    return Published::Waits;
                }
                continue;
            }
        }
        if nothing_to_publish(&git, repo, ticket) {
            return Published::Done;
        }
        let tries = env
            .counts
            .publications
            .entry((run.run, ticket.to_string()))
            .or_default();
        if *tries >= SENDINGS {
            return Published::Waits;
        }
        *tries += 1;
        if lock_lost(env) {
            report.stop = Some(StopReason::LockLost);
            return Published::Waits;
        }
        let request = RequestId::new();
        let Some(seq) = store_failed(
            report,
            env.store.owe(
                run.run,
                OwedKind::Sync,
                &request.to_string(),
                &sync_arguments(ticket),
            ),
        ) else {
            return Published::Waits;
        };
        crash!(report.before_call(OwedKind::Sync), Published::Waits);
        match send_sync(env, run, repo, ticket, seq, request, false, report) {
            Synced::Done => return Published::Done,
            // A new ticket cannot be closed or have its branch deleted by
            // anyone (no one can close what the remote never had): K-12's
            // "any other" for that branch, the run waits and is told.
            Synced::Closed if *ticket != run.ticket => {
                waits_on(report, repo, &run.ticket, ResultCode::TicketClosed.as_str());
                return Published::Waits;
            }
            Synced::Deleted if *ticket != run.ticket => {
                waits_on(
                    report,
                    repo,
                    &run.ticket,
                    ResultCode::RemoteBranchDeleted.as_str(),
                );
                return Published::Waits;
            }
            Synced::Closed => return Published::Closed,
            Synced::Deleted => return Published::Deleted,
            Synced::Waits => return Published::Waits,
            Synced::Retry => {
                if !poll_run(env, repo, &run.ticket, report) {
                    return Published::Waits;
                }
                match bring_in(env, run, repo, ticket, None, report) {
                    Brought::Done => {}
                    Brought::Conflict(path) => return Published::Conflict(path),
                    Brought::Waits => return Published::Waits,
                }
            }
        }
    }
}

// -- the tick's calls -------------------------------------------------------

/// The ticket an owed write was owed for: the one its arguments name, which is
/// a new ticket's for a write of a new ticket's branch. Arguments that name no
/// readable ticket fail closed (ruling 10-19): nothing is sent, and the run
/// waits and tells `owed_write_unreadable`.
fn owed_ticket(
    arguments: &serde_json::Value,
    repo: &Repo,
    run: &RunProgress,
    report: &mut Report,
) -> Option<ItemId> {
    let ticket = arguments["ticket"]
        .as_str()
        .and_then(|text| text.parse().ok());
    if ticket.is_none() {
        waits_on(report, repo, &run.ticket, OWED_UNREADABLE);
    }
    ticket
}

/// The reason a run waits under when an owed write's arguments cannot be read
/// (ruling 10-19), or when a stopped synchronization's recorded first answer
/// is not a code it knows: the write is not sent (or, for the stopped one,
/// not sent again), and the operator is told once.
const OWED_UNREADABLE: &str = "owed_write_unreadable";

/// Tick step 2: every write an unended run owes is sent again under its ID
/// with its arguments, the library writes first and then the synchronizations,
/// before any poll (K-9, Part H). A write the answer finishes is paid.
pub(super) fn pay_owed(env: &mut RunEnv<'_>, report: &mut Report) {
    #[cfg(test)]
    report.no_step();
    let Some(runs) = store_failed(report, env.store.unended_runs()) else {
        return;
    };
    for run in &runs {
        let Some(repo) = repo_of(env, &run.source) else {
            continue;
        };
        for owed in run.owed.iter().filter(|owed| owed.paid_at.is_none()) {
            if report.stop.is_some() {
                return;
            }
            let arguments = &owed.arguments;
            match owed.kind {
                OwedKind::WorkerRecord => {
                    let Ok(operation) = OperationId::parse(&owed.id) else {
                        waits_on(report, repo, &run.ticket, OWED_UNREADABLE);
                        continue;
                    };
                    // A removal of the record is journaled with a null record.
                    let record = arguments.get("record").filter(|record| !record.is_null());
                    let record = match record {
                        None => None,
                        Some(record) => {
                            let (Some(worker), Some(since)) = (
                                record["worker"].as_str(),
                                record["since"].as_str().and_then(|text| {
                                    OffsetDateTime::parse(
                                        text,
                                        &time::format_description::well_known::Rfc3339,
                                    )
                                    .ok()
                                }),
                            ) else {
                                waits_on(report, repo, &run.ticket, OWED_UNREADABLE);
                                continue;
                            };
                            Some((worker.to_owned(), since))
                        }
                    };
                    // The status a take gave, journaled with the record.
                    let status = arguments["status"].as_str().map(str::to_owned);
                    send_record(env, run, repo, owed.seq, operation, record, status, report);
                }
                OwedKind::BringIn => {
                    let oid =
                        |name: &str| arguments[name].as_str().and_then(|t| Oid::from_str(t).ok());
                    let (Some(from), Some(to)) = (oid("from"), oid("to")) else {
                        waits_on(report, repo, &run.ticket, OWED_UNREADABLE);
                        continue;
                    };
                    if let Some(ticket) = owed_ticket(arguments, repo, run, report) {
                        apply_owed_bring_in(env, run, repo, &ticket, owed.seq, from, to, report);
                    }
                }
                // The synchronizations are sent after the library's writes, and
                // the close after them, which polls (K-13).
                OwedKind::Sync | OwedKind::Close => {}
            }
        }
    }
    for run in &runs {
        let Some(repo) = repo_of(env, &run.source) else {
            continue;
        };
        for owed in run
            .owed
            .iter()
            .filter(|owed| owed.paid_at.is_none() && owed.kind == OwedKind::Sync)
        {
            if report.stop.is_some() {
                return;
            }
            let Ok(request) = RequestId::parse(&owed.id) else {
                waits_on(report, repo, &run.ticket, OWED_UNREADABLE);
                continue;
            };
            let Some(ticket) = owed_ticket(&owed.arguments, repo, run, report) else {
                continue;
            };
            // The resend is a sending of the branch's publication in this
            // tick (ruling 10-15), and what stopped it is carried into the
            // run's step (K-12).
            *env.counts
                .publications
                .entry((run.run, ticket.to_string()))
                .or_default() += 1;
            // A write whose first answer stopped it is finished by that answer
            // (K-12), not sent as if it had not been sent.
            let sent = match owed.arguments["stopped"].as_str() {
                Some(code) => {
                    finish_stopped(env, run, repo, &ticket, owed.seq, request, code, report)
                }
                None => send_sync(env, run, repo, &ticket, owed.seq, request, true, report),
            };
            if matches!(sent, Synced::Retry | Synced::Closed | Synced::Deleted) {
                env.counts
                    .stopped
                    .insert((run.run, ticket.to_string()), sent);
            }
        }
    }
    // The owed closes last: sending one polls the repository after its
    // answer, and every other owed write is sent before any poll. A close the
    // answer pays leaves its run at letting go, for the tick's `advance`.
    for run in &runs {
        let Some(repo) = repo_of(env, &run.source) else {
            continue;
        };
        for owed in run
            .owed
            .iter()
            .filter(|owed| owed.paid_at.is_none() && owed.kind == OwedKind::Close)
        {
            if report.stop.is_some() {
                return;
            }
            let oid = |name: &str| {
                owed.arguments[name]
                    .as_str()
                    .and_then(|text| Oid::from_str(text).ok())
            };
            let (Ok(request), Some(context), Some(published_primary)) = (
                RequestId::parse(&owed.id),
                oid("context"),
                oid("published_primary"),
            ) else {
                waits_on(report, repo, &run.ticket, OWED_UNREADABLE);
                continue;
            };
            if owed_ticket(&owed.arguments, repo, run, report).is_none() {
                continue;
            }
            send_close(
                env,
                run,
                repo,
                owed.seq,
                request,
                ClosureTips {
                    context,
                    published_primary,
                },
                owed.arguments["stopped"].as_str(),
                report,
            );
        }
    }
}

/// Tick step 4: carries `run`, which is not ended, forward from its step as
/// far as it can go (K-10, K-11). A run whose owed write is unpaid waits at
/// its step. `polled`: the repository was just polled for this run (by
/// `begin`), so `holding` does not poll again (ruling 8-6).
pub(super) fn advance(env: &mut RunEnv<'_>, run: &RunProgress, polled: bool, report: &mut Report) {
    if report.stop.is_some() {
        return;
    }
    // A clear run works in the repository it names, listed or not (K-10).
    if run.kind == RunKind::Clear {
        clear::clearing(env, run, report);
        return;
    }
    let Some(repo) = repo_of(env, &run.source) else {
        // A repository `factory.toml` still lists but the tick skips is Cycle
        // 06's to tell (`skip:`); one it no longer lists is this run's (10-5),
        // whether or not the run owes a write.
        if !env
            .config
            .repositories
            .iter()
            .any(|entry| entry.url == run.source)
        {
            not_listed(report, run);
        }
        return;
    };
    if run.owed.iter().any(|owed| owed.paid_at.is_none()) {
        return;
    }
    if run.kind == RunKind::Release {
        let_go(env, run, report);
        return;
    }
    match run.step {
        RunStep::Holding => {
            if holding(env, run, repo, polled, report) == Flow::Go {
                started(env, run, repo, report);
            }
        }
        // A run at `started` or `running` with no live handle was ended with
        // the dispatcher that started it: the host is asked to pack out, never
        // to start again (K-13, ruling 11-2).
        RunStep::Started if !env.live.iter().any(|(id, _)| *id == run.run) => {
            interrupted(env, run, repo, report);
        }
        RunStep::Started | RunStep::Running => running(env, run, repo, report),
        RunStep::Returned => returned(env, run, repo, report),
        RunStep::Refused => refused(env, run, repo, report),
        RunStep::Parked => parked(env, run, repo, None, report),
        RunStep::Passed => passed(env, run, repo, report),
        RunStep::Integrated => integrated(env, run, repo, report),
        RunStep::Published => finish_published(env, run, repo, report),
        RunStep::LettingGo => let_go(env, run, report),
        RunStep::Acting => act(env, run, report),
        // A clear run is carried before this match (`clear::clearing`).
        RunStep::Clearing | RunStep::Ended => {}
    }
}

/// A run whose repository `factory.toml` no longer lists waits at its step, and
/// the operator is told once under `run:<name>:<ticket>`, the name being the
/// last path segment of the source (never the URL, which may hold a path,
/// K-14), with the reason `repository_not_listed` (ruling 10-5).
fn not_listed(report: &mut Report, run: &RunProgress) {
    let name = run
        .source
        .as_str()
        .rsplit('/')
        .next()
        .unwrap_or_default()
        .trim_end_matches(".git")
        .to_owned();
    report.told.push(Voiced::Tell(Told {
        subject: format!("run:{name}:{}", run.ticket),
        repository: name.clone(),
        ticket: run.ticket.clone(),
        reason: "repository_not_listed".to_owned(),
        detail: format!(
            "a run on {} waits: its repository is not listed in factory.toml",
            run.ticket
        ),
    }));
}

/// The `holding` row (K-10) up to the start of the host.
fn holding(
    env: &mut RunEnv<'_>,
    run: &RunProgress,
    repo: &Repo,
    polled: bool,
    report: &mut Report,
) -> Flow {
    crash!(report.step(RunStep::Holding), Flow::Wait);
    if !polled && !poll_run(env, repo, &run.ticket, report) {
        return Flow::Wait;
    }
    match candidacy(env, &run.agent, &run.ticket, repo, Some(&run.worker)) {
        Candidacy::Yes => {}
        Candidacy::No => return not_started(env, run, report),
        Candidacy::Unknown => return Flow::Wait,
    }
    if !has_branch(env, run, repo, report) {
        return Flow::Wait;
    }
    match bring_in(env, run, repo, &run.ticket, None, report) {
        Brought::Done => {}
        Brought::Conflict(path) => return park(env, run, "conflict", Some(path), report),
        Brought::Waits => return Flow::Wait,
    }
    match write_record(env, run, repo, report) {
        Recorded::Done => {}
        Recorded::Closed => return closed_before_a_run(env, run, report),
        Recorded::Waits => return Flow::Wait,
    }
    match publish(env, run, repo, &run.ticket, report) {
        Published::Done => {}
        Published::Closed => return closed_before_a_run(env, run, report),
        Published::Deleted => return park(env, run, "remote_branch_deleted", None, report),
        Published::Conflict(path) => return park(env, run, "conflict", Some(path), report),
        Published::Waits => return Flow::Wait,
    }
    let now = env.clock.now();
    let (Ok(git), Some(definition)) = (
        Repository::open(&repo.root),
        env.serving
            .serves
            .get(&run.agent)
            .and_then(|served| served.iter().find(|(name, _)| *name == repo.name)),
    ) else {
        return Flow::Wait;
    };
    // A branch published for the first time has no tracking ref until a
    // fetch: the poll that brings it in is the dispatcher's.
    if git
        .refname_to_id(&repo.published_branch(&run.ticket))
        .is_err()
        && !poll_run(env, repo, &run.ticket, report)
    {
        return Flow::Wait;
    }
    let (Ok(primary), Ok(branch)) = (
        git.refname_to_id(&repo.published_primary()),
        git.refname_to_id(&repo.published_branch(&run.ticket)),
    ) else {
        return Flow::Wait;
    };
    let given: BTreeMap<String, Oid> = [
        (repo.primary_ref(), primary),
        (Repo::branch(&run.ticket), branch),
    ]
    .into_iter()
    .collect();
    let folders = match prepare_folders(env.directory, &run.worker) {
        Ok(folders) => folders,
        Err(_) => {
            waits_on(report, repo, &run.ticket, "prepare_failed");
            return Flow::Wait;
        }
    };
    if write_pack_in(&git, &given, &folders).is_err() {
        waits_on(report, repo, &run.ticket, "pack_failed");
        return Flow::Wait;
    }
    drop((definition, git));
    let advanced = env.store.advance(
        run.run,
        RunStep::Started,
        now,
        &StepChange {
            given: Some(given),
            window_began: Some(now),
            ..StepChange::default()
        },
    );
    if store_failed(report, advanced).is_none() {
        return Flow::Wait;
    }
    Flow::Go
}

/// A ticket with no local branch gets one first, at the published ticket
/// branch's tip, else the published primary's (ruling 8-1).
fn has_branch(env: &RunEnv<'_>, run: &RunProgress, repo: &Repo, report: &mut Report) -> bool {
    let Ok(git) = Repository::open(&repo.root) else {
        return false;
    };
    if git.refname_to_id(&Repo::branch(&run.ticket)).is_ok() {
        return true;
    }
    let tip = git
        .refname_to_id(&repo.published_branch(&run.ticket))
        .or_else(|_| git.refname_to_id(&repo.published_primary()));
    let Ok(tip) = tip else { return false };
    match env.service.adopt_context(&repo.root, &run.ticket, tip) {
        Ok(_) => true,
        Err(error) => {
            waits_on(
                report,
                repo,
                &run.ticket,
                repository_error_code(error.kind).as_str(),
            );
            false
        }
    }
}

/// The `started` row: what the host is given, `WorkerHost::start`, and
/// `run_started`; a host that fails to start ends the run `failed` with
/// outcome `no_change` and sends it to letting go (ruling 8-10).
fn started(env: &mut RunEnv<'_>, run: &RunProgress, repo: &Repo, report: &mut Report) {
    crash!(report.step(RunStep::Started));
    // Read again: `holding` has written what this row needs.
    let Some(Some(run)) = store_failed(report, env.store.run_progress(run.run)) else {
        return;
    };
    let Some(given) = run.given.clone() else {
        return;
    };
    let Some(definition) = env
        .serving
        .serves
        .get(&run.agent)
        .and_then(|served| served.iter().find(|(name, _)| *name == repo.name))
        .map(|(_, definition)| definition)
    else {
        return;
    };
    let Ok(git) = Repository::open(&repo.root) else {
        waits_on(report, repo, &run.ticket, "repository_unreadable");
        return;
    };
    let file = file_at(&git, &Repo::branch(&run.ticket), &ticket_path(&run.ticket))
        .and_then(|text| parse_ticket(&run.ticket, &text));
    let folders = WorkerFolders {
        input: env.directory.join("exchange").join(&run.worker).join("in"),
        output: env.directory.join("exchange").join(&run.worker).join("out"),
        work: env.directory.join("workers").join(&run.worker),
    };
    let mut request = RunRequest {
        run: run.run,
        worker: run.worker.clone(),
        identity: FactoryIdentity::worker(&run.worker),
        folders,
        ticket: run.ticket.clone(),
        primary: repo.primary.clone(),
        prompt: String::new(),
        harness: definition.harness.clone(),
        model: definition.model.clone(),
        home: HomePlan::default(),
    };
    let slug = file
        .as_ref()
        .and_then(|file| file.unknown.get("slug"))
        .and_then(|slug| slug.as_str())
        .unwrap_or_default()
        .to_owned();
    request.prompt = definition.prompt.render(&PromptValues {
        ticket: run.ticket.to_string(),
        slug,
        title: file.map(|file| file.title).unwrap_or_default(),
        repo: repo.name.clone(),
        worktree: request.worktree().display().to_string(),
        agent: run.agent.clone(),
        worker: run.worker.clone(),
    });
    let _ = given;
    let now = env.clock.now();
    match env.host.start(&request) {
        Ok(live) => {
            env.live.push((run.run, live));
            crash!(report.at(crash::Where::AfterStart));
            let advanced =
                env.store
                    .advance(run.run, RunStep::Running, now, &StepChange::default());
            if store_failed(report, advanced).is_some() {
                report.events.push(EventKind::RunStarted {
                    worker: run.worker.clone(),
                    agent: run.agent.clone(),
                    repository: repo.name.clone(),
                    ticket: run.ticket.clone(),
                    run: run.run,
                });
            }
        }
        // The run did not reach the host, whatever the code: its end is
        // written so, and a second failure in a row puts the worker in
        // backoff (K-8).
        Err(failure) => {
            let end = RunEnded::Failed(failure.code().to_owned());
            let Some(written) = store_failed(report, rails::ends(env, &run, end, true, None, now))
            else {
                return;
            };
            let advanced = env.store.advance(
                run.run,
                RunStep::LettingGo,
                now,
                &StepChange {
                    outcome: Some(RunOutcome::NoChange),
                    ..written.change.clone()
                },
            );
            if store_failed(report, advanced).is_none() {
                return;
            }
            written.said(report);
            waits_on(report, repo, &run.ticket, failure.code());
            letting_go(env, run.run, report);
        }
    }
}

/// The run ends `not_started` with outcome `no_change`, and its ticket is let
/// go (K-10, K-12).
fn not_started(env: &mut RunEnv<'_>, run: &RunProgress, report: &mut Report) -> Flow {
    let advanced = env.store.advance(
        run.run,
        RunStep::LettingGo,
        env.clock.now(),
        &StepChange {
            outcome: Some(RunOutcome::NoChange),
            ..rails::ended_as(RunEnded::NotStarted)
        },
    );
    if store_failed(report, advanced).is_some() {
        letting_go(env, run.run, report);
    }
    Flow::Over
}

/// Calls the letting go of a run at `letting_go`.
fn letting_go(env: &mut RunEnv<'_>, run: i64, report: &mut Report) {
    if let Some(Some(progress)) = store_failed(report, env.store.run_progress(run)) {
        let_go(env, &progress, report);
    }
}

/// A ticket parks (K-11): step `parked` with the run, the reason and the path;
/// the run ended `not_started` (the host's end when it has a pass), with
/// outcome `parked`.
fn park(
    env: &mut RunEnv<'_>,
    run: &RunProgress,
    reason: &str,
    path: Option<String>,
    report: &mut Report,
) -> Flow {
    // A run with a pass keeps the host's end (ruling 10-13); one that never
    // started has none.
    let advanced = env.store.advance(
        run.run,
        RunStep::Parked,
        env.clock.now(),
        &StepChange {
            ended: run.pass.is_none().then_some(RunEnded::NotStarted),
            reached_host: run.pass.is_none().then_some(false),
            outcome: Some(RunOutcome::Parked),
            ticket: vec![TicketChange::Park(TicketPark {
                run: run.run,
                reason: reason.to_owned(),
                path,
            })],
            ..StepChange::default()
        },
    );
    if store_failed(report, advanced).is_some()
        && let Some(repo) = repo_of(env, &run.source)
    {
        parked(env, run, repo, Some(reason.to_owned()), report);
    }
    Flow::Over
}

/// The `parked` row: each new ticket of the run's pass is brought in and
/// published (K-11: the new tickets are still published), the park's state is
/// written, so the hold is released, `parked` is printed, and the run ends with
/// `run_ended`. A park releases the hold as part of the park: it prints no
/// `let_go` (ruling 10-6).
fn parked(
    env: &mut RunEnv<'_>,
    run: &RunProgress,
    repo: &Repo,
    reason: Option<String>,
    report: &mut Report,
) {
    crash!(report.step(RunStep::Parked));
    if !publish_new_tickets(env, run, repo, report) {
        return;
    }
    // A park read back after a restart; a park that cannot be read prints no
    // event, since its reason would not be a closed code.
    let reason = reason.or_else(|| {
        env.store
            .ticket_state(&run.source, &run.ticket)
            .ok()
            .flatten()
            .and_then(|state| state.parked)
            .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
            .and_then(|park| park["reason"].as_str().map(str::to_owned))
    });
    let advanced = env.store.advance(
        run.run,
        RunStep::Ended,
        env.clock.now(),
        &StepChange {
            ticket: vec![TicketChange::Release],
            ..StepChange::default()
        },
    );
    if store_failed(report, advanced).is_none() {
        return;
    }
    // A park releases the hold: what the run waited for is over (ruling 10-16).
    forgets_the_waits(report, repo, &run.ticket);
    if let Some(reason) = reason {
        report.events.push(EventKind::Parked {
            repository: repo.name.clone(),
            ticket: run.ticket.clone(),
            run: run.run,
            reason,
        });
    }
    ended(env, run.run, report);
}

/// `run_ended` is printed at every `ended`, whatever step it came from.
fn ended(env: &RunEnv<'_>, run: i64, report: &mut Report) {
    if let Some(Some(progress)) = store_failed(report, env.store.run_progress(run))
        && let (Some(end), Some(outcome)) = (progress.ended, progress.outcome)
    {
        report.events.push(EventKind::RunEnded {
            worker: progress.worker,
            run: progress.run,
            end,
            outcome,
        });
    }
}

/// Tick step 7, the `(begin)` row: polls the ticket's repository and records
/// it, reads the ticket, and when it is still `worker`'s candidate starts the
/// run (`start_run`, kind `run`) at `holding` and carries it as far as
/// `running` (ruling 8-2). The run's ID when one was started.
pub(super) fn begin(
    env: &mut RunEnv<'_>,
    worker: &str,
    agent: &str,
    candidate: &Candidate,
    report: &mut Report,
) -> Option<i64> {
    if report.stop.is_some() {
        return None;
    }
    let repo = env
        .repos
        .iter()
        .find(|repo| repo.name == candidate.repository)?;
    if !poll_run(env, repo, &candidate.ticket, report) {
        return None;
    }
    if candidacy(env, agent, &candidate.ticket, repo, None) != Candidacy::Yes {
        return None;
    }
    let started = env.store.start_run(
        &repo.source,
        &candidate.ticket,
        agent,
        worker,
        RunKind::Run,
        env.clock.now(),
    );
    let run = store_failed(report, started)?;
    if let Some(Some(progress)) = store_failed(report, env.store.run_progress(run)) {
        advance(env, &progress, true, report);
    }
    Some(run)
}

mod act;
mod after;
pub(super) mod clear;
mod passed;

use act::{act, send_close};
pub(super) use after::release;
use after::{closed_before_a_run, interrupted, let_go, refused, returned, running};
use passed::{finish_published, integrated, passed, publish_new_tickets};

#[cfg(all(test, unix))]
pub(super) use crash::stop_at;

/// The calls the run's steps record for the tables (`let_go`, `release`,
/// `closed_before_a_run`, the exchange's reads and the guard's calls), so a
/// table can ask whether letting go was called (and for whom), and how many
/// times the exchange was read and the guard was asked.
#[cfg(test)]
pub(super) mod calls {
    use std::cell::RefCell;

    use crate::canonical::ItemId;

    #[derive(Clone, Debug, PartialEq, Eq)]
    pub(in super::super) enum Call {
        /// [`release`](super::release) started a `release` run for `worker`.
        Release { worker: String, ticket: ItemId },
        /// [`let_go`](super::let_go) was asked to let go of run `run`'s
        /// ticket.
        LetGo { run: i64 },
        /// [`closed_before_a_run`](super::after::closed_before_a_run) released
        /// run `run`'s hold without calling `let_go` (a closed ticket only
        /// has its hold released, K-11).
        ReleasedClosed { run: i64 },
        /// The returned exchange was read for a run at `returned`.
        ExchangeRead,
        /// A clear run (`run`) judged whether a park's worktree is ready.
        ParkReady { run: i64 },
    }

    thread_local! {
        static CALLS: RefCell<Vec<Call>> = const { RefCell::new(Vec::new()) };
        static GUARDS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    /// The guard was called ([`check`](super::check)).
    pub(super) fn record_guard() {
        GUARDS.with(|guards| guards.set(guards.get() + 1));
    }

    /// How many times the guard was called on this thread since the last
    /// [`forget`].
    #[cfg(all(test, unix))]
    pub(in super::super) fn guards() -> usize {
        GUARDS.with(std::cell::Cell::get)
    }

    pub(super) fn record(call: Call) {
        CALLS.with(|calls| calls.borrow_mut().push(call));
    }

    /// The calls made on this thread since the last [`forget`].
    #[cfg(all(test, unix))]
    pub(in super::super) fn made() -> Vec<Call> {
        CALLS.with(|calls| calls.borrow().clone())
    }

    #[cfg(all(test, unix))]
    pub(in super::super) fn forget() {
        CALLS.with(|calls| calls.borrow_mut().clear());
        GUARDS.with(|guards| guards.set(0));
    }
}

/// The fail points of the restart tests (R-20): a test arms one with
/// [`stop_at`], and the run's steps then return, at that place, as if the
/// process had ended: the tick stops there (the same stop a lost store gives)
/// and nothing more of it is done. A new dispatcher over the same store,
/// folders and clone then finishes the run (K-13, Part H).
#[cfg(test)]
pub(super) mod crash {
    use std::cell::{Cell, RefCell};

    use super::super::{OwedKind, RunStep};
    use super::{Report, StopReason};

    /// Where the process ends.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(in super::super) enum Where {
        /// At the start of a step's work.
        Step(RunStep),
        /// After a write is owed and before its call, in a step.
        BeforeCall(RunStep, OwedKind),
        /// After a write's call answered and before it is paid, in a step.
        BeforePaid(RunStep, OwedKind),
        /// After the host started the run and before step `running` is
        /// written.
        AfterStart,
        /// After the guard answered and before its pass or refusal is
        /// persisted.
        AfterGuard,
        /// After a synchronization's stopping answer is recorded with the
        /// owed write and before `cancel_request` (K-12).
        AfterStopRecorded,
        /// After a stopped synchronization's cancellation and resend and
        /// before the write is paid.
        BeforeStoppedPaid,
        /// After step `published` is written and before `published` is
        /// printed (ruling 11-3).
        AfterPublishedWrite,
    }

    /// A place, and which time the process gets there (counted from 1).
    #[derive(Clone, Copy, Debug)]
    pub(in super::super) struct Point {
        pub at: Where,
        pub nth: usize,
    }

    impl Point {
        #[cfg(all(test, unix))]
        pub(in super::super) fn new(at: Where) -> Self {
            Self { at, nth: 1 }
        }

        /// The `nth` time the process gets there.
        #[cfg(all(test, unix))]
        pub(in super::super) fn nth(mut self, nth: usize) -> Self {
            self.nth = nth;
            self
        }
    }

    thread_local! {
        static ARMED: RefCell<Option<(Point, usize)>> = const { RefCell::new(None) };
        static FIRED: Cell<bool> = const { Cell::new(false) };
        static STEP: Cell<Option<RunStep>> = const { Cell::new(None) };
    }

    /// The process ends at `point`, once.
    #[cfg(all(test, unix))]
    pub(in super::super) fn stop_at(point: Point) {
        FIRED.with(|fired| fired.set(false));
        ARMED.with(|armed| *armed.borrow_mut() = Some((point, 0)));
    }

    /// Whether the process ended at the armed point.
    #[cfg(all(test, unix))]
    pub(in super::super) fn fired() -> bool {
        FIRED.with(Cell::get)
    }

    /// Nothing is armed, and nothing has fired.
    #[cfg(all(test, unix))]
    pub(in super::super) fn forget() {
        FIRED.with(|fired| fired.set(false));
        ARMED.with(|armed| *armed.borrow_mut() = None);
        STEP.with(|step| step.set(None));
    }

    fn hit(at: Where) -> bool {
        ARMED.with(|armed| {
            let mut armed = armed.borrow_mut();
            let Some((point, seen)) = armed.as_mut() else {
                return false;
            };
            if point.at != at {
                return false;
            }
            *seen += 1;
            if *seen < point.nth {
                return false;
            }
            *armed = None;
            FIRED.with(|fired| fired.set(true));
            true
        })
    }

    impl Report {
        fn crashed(&mut self, at: Where) -> bool {
            let hit = hit(at);
            if hit {
                self.stop = Some(StopReason::Store);
            }
            hit
        }

        /// A step's work starts.
        pub(in super::super) fn step(&mut self, step: RunStep) -> bool {
            STEP.with(|current| current.set(Some(step)));
            self.crashed(Where::Step(step))
        }

        /// No step is working: the tick's owed writes are sent again.
        pub(in super::super) fn no_step(&mut self) {
            STEP.with(|current| current.set(None));
        }

        pub(in super::super) fn before_call(&mut self, kind: OwedKind) -> bool {
            STEP.with(Cell::get)
                .is_some_and(|step| self.crashed(Where::BeforeCall(step, kind)))
        }

        pub(in super::super) fn before_paid(&mut self, kind: OwedKind) -> bool {
            STEP.with(Cell::get)
                .is_some_and(|step| self.crashed(Where::BeforePaid(step, kind)))
        }

        pub(in super::super) fn at(&mut self, at: Where) -> bool {
            self.crashed(at)
        }
    }
}
