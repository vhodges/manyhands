//! `factory status` (K-13, design Part G): what the factory is, from its
//! directory, its store (`store.sqlite3` in that directory) and its data,
//! without a lock and without polling.
//!
//! A status creates nothing: the store is opened only when it exists, and the
//! data directory's registry only when its file exists. What is running is
//! this directory's store with the process's liveness (R-22); the machine's
//! lock is a second witness that only says when another holds it.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use time::OffsetDateTime;

use super::records::stamp;
use super::{
    Candidate, CloneState, ConfigProblem, FactoryStore, IdleReason, LockError, PauseReason,
    RepositoryState, RepositoryUrl, RunAction, RunEnded, RunKind, RunProgress, RunStep, SkipReason,
    TicketCounts, TicketPark, TicketStuck, WorkerChoice, lock_held, read_factory_config, running,
    survey_at,
};
use crate::canonical::ItemId;
use crate::repository::{ProcessProbe, REGISTRY_FILE, RepositoryService};

/// One repository `factory.toml` lists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepositoryStatus {
    pub name: String,
    /// The URL as `factory.toml` writes it.
    pub url: String,
    /// `CloneMissing` when its folder is not there, else `Ready` when setup
    /// finished with it, else `Waiting`; status runs no step that refuses, so
    /// a clone that fails a check shows as the skip `clone_changed`.
    pub state: RepositoryState,
    pub skip: Option<SkipReason>,
    /// The code and time of the last poll.
    pub last_poll: Option<(String, String)>,
    /// For a clone that fails a check (the skip `clone_changed`): the code of
    /// the change, the text before the first `": "` of what the check said
    /// (K-14, carried finding 3).
    pub clone_change: Option<String>,
}

/// One worker of `factory.toml`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkerStatus {
    pub name: String,
    pub agent: String,
    /// The ID of the ticket it holds.
    pub holds: Option<String>,
    pub would_take: Option<Candidate>,
    pub idle: Option<IdleReason>,
}

/// Whose runnable set `factory status` judged the harnesses by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HarnessJudge {
    /// The one the running dispatcher recorded when it started.
    Dispatcher,
    /// The one the caller gave: no dispatcher is running, or the running one
    /// recorded none.
    Caller,
}

impl HarnessJudge {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Dispatcher => "dispatcher",
            Self::Caller => "caller",
        }
    }
}

/// What `factory status` shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FactoryStatus {
    pub directory: PathBuf,
    /// The factory path exists; `modes_ok` and the rest say how far it goes.
    pub set_up: bool,
    /// The directory and its folders are not links and are private (K-1).
    pub modes_ok: bool,
    pub running: bool,
    /// Whose `PATH` the harnesses an agent needs were judged by: the running
    /// dispatcher's, from the set it recorded at its start, or the caller's.
    /// None when no set was judged (off Linux).
    pub harnesses_judged_by: Option<HarnessJudge>,
    /// Whether the last dispatcher stopped cleanly; none when there is none
    /// or one is running.
    pub stopped_cleanly: Option<bool>,
    pub started_at: Option<String>,
    /// The machine's lock is held, and this directory's store shows no
    /// dispatcher running.
    pub lock_held_elsewhere: bool,
    /// The machine's lock path cannot be tested (K-11).
    pub lock_invalid: bool,
    pub problems: Vec<ConfigProblem>,
    pub repositories: Vec<RepositoryStatus>,
    /// The registrations in `<factory>/data` that `factory.toml` does not list.
    pub others: Vec<String>,
    pub workers: Vec<WorkerStatus>,
    /// Agent, repository and reason.
    pub paused: Vec<(String, String, PauseReason)>,
    /// Each subject told to the operator and the reason it was told with.
    pub told: Vec<(String, String)>,
    /// Each telling to each recipient, as subject, recipient (the operator's
    /// role or a person's identity) and reason (K-11).
    pub told_to: Vec<(String, String, String)>,
    /// The runs not ended (K-11), by run.
    pub runs: Vec<RunStatus>,
    /// The tickets the store marks flagged, parked or stuck, by repository
    /// and ticket.
    pub tickets: Vec<TicketStatus>,
    /// The workers in backoff at the status's time, by worker.
    pub backoffs: Vec<BackoffStatus>,
    /// The clear requests with no result yet, in the order they were made.
    pub clears: Vec<ClearStatus>,
    /// The detail of the ticket asked for; none when none was asked for or
    /// the store holds nothing of it.
    pub ticket: Option<TicketDetail>,
}

/// A run not ended, with its ticket's counted runs and last result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunStatus {
    pub run: i64,
    /// The repository's name in `factory.toml`, or its URL when it is not
    /// listed.
    pub repository: String,
    pub ticket: String,
    pub worker: String,
    pub agent: String,
    pub kind: RunKind,
    pub step: RunStep,
    pub began_at: String,
    /// Whole seconds from the beginning to the status's time.
    pub elapsed_seconds: i64,
    pub counted_runs: u32,
    pub last_result: Option<String>,
}

/// A mark of a ticket: the run that made it and the reason code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarkStatus {
    pub run: i64,
    pub reason: String,
}

/// A ticket the store marks flagged, parked or stuck.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TicketStatus {
    pub repository: String,
    pub ticket: String,
    pub flagged: Option<MarkStatus>,
    pub parked: Option<MarkStatus>,
    pub stuck: Option<MarkStatus>,
    pub counted_runs: u32,
    pub last_result: Option<String>,
}

/// A worker in backoff: why, and until when.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackoffStatus {
    pub worker: String,
    pub reason: String,
    pub until: String,
}

/// A clear request nobody has finished.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClearStatus {
    pub request: i64,
    pub ticket: String,
    pub requested_at: String,
}

/// What a flag judged: its kind (`commit`, `object`, `path` or `ref`) and the
/// text of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlagSubjectStatus {
    pub kind: String,
    pub value: String,
}

/// A ticket's flag, in full.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlagDetail {
    pub run: i64,
    pub rule: String,
    pub reason: String,
    pub subject: Option<FlagSubjectStatus>,
}

/// One run of a ticket, newest first in its detail.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunDetail {
    pub run: i64,
    pub kind: RunKind,
    pub agent: String,
    pub worker: String,
    pub step: RunStep,
    /// How the run ended, as the store writes it (`exited:0`, `rate_limited`).
    pub ended: Option<String>,
    pub outcome: Option<String>,
    /// What the run did after it: the action of the ticket's status, or
    /// `clear`.
    pub action: Option<String>,
    /// The action's result code, or a clear request's.
    pub result: Option<String>,
    /// The reason code of a handback or a stop.
    pub reason: Option<String>,
    pub began_at: String,
    /// When the run reached its end step.
    pub ended_at: Option<String>,
}

/// What `--id` adds: what the store holds of one ticket.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TicketDetail {
    /// The repositories the store holds the ticket in: the name in
    /// `factory.toml`, or the URL when it is not listed.
    pub repositories: Vec<String>,
    /// The worker that holds it.
    pub holder: Option<String>,
    pub flag: Option<FlagDetail>,
    pub park: Option<TicketPark>,
    pub stuck: Option<TicketStuck>,
    pub counts: TicketCounts,
    /// At most [`DETAIL_RUNS`] runs, newest first.
    pub runs: Vec<RunDetail>,
}

/// How many runs a ticket's detail lists (K-11).
pub const DETAIL_RUNS: usize = 50;

/// Whether the directory and the folders of it that exist are what setup
/// makes them: not links, folders, and closed to group and others.
fn modes_ok(directory: &Path) -> bool {
    ["", "data", "clones", "logs"].iter().all(|name| {
        let path = if name.is_empty() {
            directory.to_owned()
        } else {
            directory.join(name)
        };
        match fs::symlink_metadata(&path) {
            Ok(metadata) => {
                metadata.file_type().is_dir()
                    && !metadata.file_type().is_symlink()
                    && private(&metadata)
            }
            Err(error) => error.kind() == std::io::ErrorKind::NotFound && !name.is_empty(),
        }
    })
}

#[cfg(unix)]
fn private(metadata: &fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    metadata.permissions().mode() & 0o077 == 0
}

#[cfg(not(unix))]
fn private(_: &fs::Metadata) -> bool {
    true
}

/// Reads what the factory at `directory` is. `lock` is the machine's lock
/// file (none where it cannot be tested).
pub fn status(directory: &Path, lock: Option<&Path>, probe: &dyn ProcessProbe) -> FactoryStatus {
    status_with_harnesses(directory, lock, probe, None)
}

/// [`status`], with the harnesses this machine can run: an agent whose
/// harness is not among them shows as paused with `harness_unavailable`.
/// With `None`, no agent is paused for its harness, unless a running
/// dispatcher's recorded set judges it (see [`status_of`]).
pub fn status_with_harnesses(
    directory: &Path,
    lock: Option<&Path>,
    probe: &dyn ProcessProbe,
    harnesses: Option<&BTreeSet<String>>,
) -> FactoryStatus {
    status_of(
        directory,
        lock,
        probe,
        None,
        OffsetDateTime::now_utc(),
        harnesses,
    )
}

/// Reads what the factory at `directory` is at `now`, with the detail of
/// `ticket` when one is asked for (K-11): the elapsed seconds of its runs and
/// the backoffs in force are read against `now`. A store not yet migrated for
/// this Cycle holds none of its records (R-36). With `harnesses`, the ones
/// this machine can run, an agent whose harness is not among them shows as
/// paused with `harness_unavailable`; with `None`, none does. While a
/// dispatcher is running, the set it recorded at its start stands in for
/// `harnesses`, the caller's: the caller's `PATH` is not the dispatcher's.
pub fn status_of(
    directory: &Path,
    lock: Option<&Path>,
    probe: &dyn ProcessProbe,
    ticket: Option<&ItemId>,
    now: OffsetDateTime,
    harnesses: Option<&BTreeSet<String>>,
) -> FactoryStatus {
    let mut status = FactoryStatus {
        directory: directory.to_owned(),
        set_up: false,
        modes_ok: true,
        running: false,
        harnesses_judged_by: None,
        stopped_cleanly: None,
        started_at: None,
        lock_held_elsewhere: false,
        lock_invalid: false,
        problems: Vec::new(),
        repositories: Vec::new(),
        others: Vec::new(),
        workers: Vec::new(),
        paused: Vec::new(),
        told: Vec::new(),
        told_to: Vec::new(),
        runs: Vec::new(),
        tickets: Vec::new(),
        backoffs: Vec::new(),
        clears: Vec::new(),
        ticket: None,
    };
    if fs::symlink_metadata(directory).is_err() {
        return status;
    }
    status.set_up = true;
    status.modes_ok = modes_ok(directory);

    let data = directory.join("data");
    let config = read_factory_config(directory);
    // The names `factory.toml` gives its repositories, for what the store
    // holds; a repository it does not list shows by its URL.
    let names: Vec<(RepositoryUrl, String)> = config
        .as_ref()
        .map(|config| {
            config
                .repositories
                .iter()
                .map(|entry| (entry.url.clone(), entry.name.clone()))
                .collect()
        })
        .unwrap_or_default();
    let name_of = |source: &RepositoryUrl| {
        names
            .iter()
            .find(|(url, _)| url == source)
            .map_or_else(|| source.as_str().to_owned(), |(_, name)| name.clone())
    };
    let store = FactoryStore::open_existing(directory).ok().flatten();
    if let Some(store) = &store {
        status.running = running(store, probe);
        if let Ok(Some(state)) = store.dispatcher_state() {
            status.started_at = stamp(state.started_at).ok();
            status.stopped_cleanly = (!status.running).then_some(state.stopped_at.is_some());
        }
        status.told = store.told_all().unwrap_or_default();
        status.told_to = store.told_with_recipients().unwrap_or_default();
        read_records(&mut status, store, &name_of, now);
        status.ticket = ticket.and_then(|ticket| ticket_detail(store, &name_of, ticket));
    }
    if let Some(path) = lock {
        match lock_held(path) {
            Ok(held) => status.lock_held_elsewhere = held && !status.running,
            Err(LockError::NotRegular | LockError::Io(_)) => status.lock_invalid = true,
            Err(LockError::Held | LockError::Unsupported) => {}
        }
    }

    let recorded = status
        .running
        .then(|| {
            store
                .as_ref()
                .and_then(|store| store.recorded_runnable().ok().flatten())
        })
        .flatten();
    status.harnesses_judged_by = match (&recorded, harnesses) {
        (Some(_), _) => Some(HarnessJudge::Dispatcher),
        (None, Some(_)) => Some(HarnessJudge::Caller),
        (None, None) => None,
    };
    let harnesses = recorded.as_ref().or(harnesses);

    let config = match config {
        Ok(config) => config,
        Err(problems) => {
            status.problems = problems;
            return status;
        }
    };
    let service = data
        .join(REGISTRY_FILE)
        .is_file()
        .then(|| RepositoryService::open_at(&data).ok())
        .flatten();
    let surveyed = match (&service, &store) {
        (Some(service), Some(store)) => {
            survey_at(service, store, &config, directory, now, harnesses).ok()
        }
        _ => None,
    };
    let polls = store
        .as_ref()
        .and_then(|store| store.polls().ok())
        .unwrap_or_default();
    status.repositories = config
        .repositories
        .iter()
        .map(|entry| {
            let record = store
                .as_ref()
                .and_then(|store| store.repository(&entry.url).ok().flatten());
            let state = if !directory.join("clones").join(&entry.name).exists() {
                RepositoryState::CloneMissing
            } else if record.is_some_and(|record| record.set_up_at.is_some()) {
                RepositoryState::Ready
            } else {
                RepositoryState::Waiting
            };
            RepositoryStatus {
                name: entry.name.clone(),
                url: entry.url_text.clone(),
                state,
                skip: surveyed
                    .as_ref()
                    .and_then(|survey| survey.serving.skipped.get(&entry.name).copied()),
                last_poll: polls
                    .iter()
                    .find(|(source, _, _)| *source == entry.url)
                    .and_then(|(_, at, code)| Some((code.clone(), stamp(*at).ok()?))),
                clone_change: surveyed
                    .as_ref()
                    .and_then(|survey| survey.facts.iter().find(|facts| facts.name == entry.name))
                    .and_then(|facts| match &facts.clone {
                        CloneState::Changed(reason) => Some(change_code(reason)),
                        _ => None,
                    }),
            }
        })
        .collect();
    if let Some(survey) = surveyed {
        status.others = survey
            .others
            .iter()
            .map(|root| root.to_string_lossy().into_owned())
            .collect();
        status.paused = survey
            .serving
            .paused
            .iter()
            .map(|((agent, repository), reason)| (agent.clone(), repository.clone(), *reason))
            .collect();
        status.workers = survey
            .choices
            .iter()
            .map(|choice| {
                let held = |worker: &str| {
                    let store = store.as_ref()?;
                    config.repositories.iter().find_map(|entry| {
                        let held = store.held(&entry.url).ok()?;
                        held.into_iter()
                            .find(|(_, holder)| holder == worker)
                            .map(|(ticket, _)| ticket.to_string())
                    })
                };
                match choice {
                    WorkerChoice::Take {
                        worker,
                        agent,
                        candidate,
                    } => WorkerStatus {
                        name: worker.clone(),
                        agent: agent.clone(),
                        holds: held(worker),
                        would_take: Some(candidate.clone()),
                        idle: None,
                    },
                    WorkerChoice::Idle {
                        worker,
                        agent,
                        reason,
                    } => WorkerStatus {
                        name: worker.clone(),
                        agent: agent.clone(),
                        holds: held(worker),
                        would_take: None,
                        idle: Some(*reason),
                    },
                }
            })
            .collect();
    }
    status
}

/// The code of a clone's change: the text before the first `": "` of what the
/// check said (K-14, carried finding 3).
fn change_code(reason: &str) -> String {
    reason
        .split_once(": ")
        .map_or(reason, |(code, _)| code)
        .to_owned()
}

/// Reads what the store holds of this Cycle's records into `status`: the runs
/// not ended, the marked tickets, the backoffs in force at `now` and the
/// clear requests with no result. A store before the `rails` migration reads
/// each as empty (R-36).
fn read_records(
    status: &mut FactoryStatus,
    store: &FactoryStore,
    name_of: &dyn Fn(&RepositoryUrl) -> String,
    now: OffsetDateTime,
) {
    for run in store.unended_runs().unwrap_or_default() {
        let counts = store.counts(&run.source, &run.ticket).unwrap_or_default();
        status.runs.push(RunStatus {
            run: run.run,
            repository: name_of(&run.source),
            ticket: run.ticket.to_string(),
            worker: run.worker,
            agent: run.agent,
            kind: run.kind,
            step: run.step,
            began_at: stamp(run.began_at).unwrap_or_default(),
            elapsed_seconds: (now - run.began_at).whole_seconds().max(0),
            counted_runs: counts.runs,
            last_result: counts.last_result,
        });
    }
    for (source, ticket, state) in store.marked_tickets().unwrap_or_default() {
        let counts = store.counts(&source, &ticket).unwrap_or_default();
        status.tickets.push(TicketStatus {
            repository: name_of(&source),
            ticket: ticket.to_string(),
            flagged: state.flagged.as_deref().and_then(mark_of),
            parked: state.parked.as_deref().and_then(mark_of),
            stuck: state.stuck.as_deref().and_then(mark_of),
            counted_runs: counts.runs,
            last_result: counts.last_result,
        });
    }
    status.backoffs = store
        .backoffs(now)
        .unwrap_or_default()
        .into_iter()
        .map(|backoff| BackoffStatus {
            worker: backoff.worker,
            reason: backoff.reason,
            until: stamp(backoff.until).unwrap_or_default(),
        })
        .collect();
    status.clears = store
        .pending_clears()
        .unwrap_or_default()
        .into_iter()
        .map(|request| ClearStatus {
            request: request.id,
            ticket: request.ticket.to_string(),
            requested_at: stamp(request.requested_at).unwrap_or_default(),
        })
        .collect();
}

/// The run and reason of a mark the store keeps as JSON.
fn mark_of(text: &str) -> Option<MarkStatus> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    Some(MarkStatus {
        run: value["run"].as_i64()?,
        reason: value["reason"].as_str()?.to_owned(),
    })
}

fn flag_of(text: &str) -> Option<FlagDetail> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    let subject = value["subject"].as_object().and_then(|object| {
        let (kind, text) = object.iter().next()?;
        Some(FlagSubjectStatus {
            kind: kind.clone(),
            value: text.as_str()?.to_owned(),
        })
    });
    Some(FlagDetail {
        run: value["run"].as_i64()?,
        rule: value["rule"].as_str()?.to_owned(),
        reason: value["reason"].as_str()?.to_owned(),
        subject,
    })
}

fn park_of(text: &str) -> Option<TicketPark> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    Some(TicketPark {
        run: value["run"].as_i64()?,
        reason: value["reason"].as_str()?.to_owned(),
        path: value["path"].as_str().map(str::to_owned),
    })
}

fn stuck_of(text: &str) -> Option<TicketStuck> {
    let mark = mark_of(text)?;
    Some(TicketStuck {
        run: mark.run,
        reason: mark.reason,
    })
}

/// A run of a ticket as its detail lists it.
fn run_detail(run: &RunProgress) -> RunDetail {
    let (action, result, reason) = match &run.action {
        Some(RunAction::Act {
            action,
            result,
            reason,
            ..
        }) => (
            Some(action.as_str().to_owned()),
            result.map(|result| result.as_str().to_owned()),
            reason.clone(),
        ),
        Some(RunAction::Clear { result, .. }) => (Some("clear".to_owned()), result.clone(), None),
        None => (None, None, None),
    };
    RunDetail {
        run: run.run,
        kind: run.kind,
        agent: run.agent.clone(),
        worker: run.worker.clone(),
        step: run.step,
        ended: run.ended.as_ref().map(RunEnded::to_text),
        outcome: run.outcome.map(|outcome| outcome.as_str().to_owned()),
        action,
        result,
        reason,
        began_at: stamp(run.began_at).unwrap_or_default(),
        ended_at: (run.step == RunStep::Ended).then(|| stamp(run.updated_at).unwrap_or_default()),
    }
}

/// What the store holds of `ticket`, in every repository it holds it in: the
/// first holder and the first marks found, the counts of the first repository
/// that has any, and its latest [`DETAIL_RUNS`] runs of all of them, newest
/// first. None when the store holds nothing of it (R-26).
fn ticket_detail(
    store: &FactoryStore,
    name_of: &dyn Fn(&RepositoryUrl) -> String,
    ticket: &ItemId,
) -> Option<TicketDetail> {
    let sources = store.find_ticket(ticket).ok()?;
    if sources.is_empty() {
        return None;
    }
    let mut detail = TicketDetail {
        repositories: Vec::new(),
        holder: None,
        flag: None,
        park: None,
        stuck: None,
        counts: TicketCounts::default(),
        runs: Vec::new(),
    };
    let mut runs = Vec::new();
    for source in &sources {
        detail.repositories.push(name_of(source));
        if let Some(state) = store.ticket_state(source, ticket).ok().flatten() {
            detail.holder = detail.holder.or(state.worker);
            detail.flag = detail
                .flag
                .or_else(|| state.flagged.as_deref().and_then(flag_of));
            detail.park = detail
                .park
                .or_else(|| state.parked.as_deref().and_then(park_of));
            detail.stuck = detail
                .stuck
                .or_else(|| state.stuck.as_deref().and_then(stuck_of));
        }
        if detail.counts == TicketCounts::default() {
            detail.counts = store.counts(source, ticket).unwrap_or_default();
        }
        runs.extend(
            store
                .ticket_runs(source, ticket, DETAIL_RUNS)
                .unwrap_or_default(),
        );
    }
    runs.sort_by_key(|run| std::cmp::Reverse(run.run));
    runs.truncate(DETAIL_RUNS);
    detail.runs = runs.iter().map(run_detail).collect();
    Some(detail)
}
