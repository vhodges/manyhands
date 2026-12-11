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

use super::records::stamp;
use super::{
    Candidate, ConfigProblem, FactoryStore, IdleReason, LockError, PauseReason, RepositoryState,
    SkipReason, WorkerChoice, lock_held, read_factory_config, running, survey,
};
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

/// What `factory status` shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FactoryStatus {
    pub directory: PathBuf,
    /// The factory path exists; `modes_ok` and the rest say how far it goes.
    pub set_up: bool,
    /// The directory and its folders are not links and are private (K-1).
    pub modes_ok: bool,
    pub running: bool,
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
    /// Each subject told and the reason it was told with.
    pub told: Vec<(String, String)>,
}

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
/// With `None`, no agent is paused for its harness.
pub fn status_with_harnesses(
    directory: &Path,
    lock: Option<&Path>,
    probe: &dyn ProcessProbe,
    harnesses: Option<&BTreeSet<String>>,
) -> FactoryStatus {
    let mut status = FactoryStatus {
        directory: directory.to_owned(),
        set_up: false,
        modes_ok: true,
        running: false,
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
    };
    if fs::symlink_metadata(directory).is_err() {
        return status;
    }
    status.set_up = true;
    status.modes_ok = modes_ok(directory);

    let data = directory.join("data");
    let store = FactoryStore::open_existing(directory).ok().flatten();
    if let Some(store) = &store {
        status.running = running(store, probe);
        if let Ok(Some(state)) = store.dispatcher_state() {
            status.started_at = stamp(state.started_at).ok();
            status.stopped_cleanly = (!status.running).then_some(state.stopped_at.is_some());
        }
        status.told = store.told_all().unwrap_or_default();
    }
    if let Some(path) = lock {
        match lock_held(path) {
            Ok(held) => status.lock_held_elsewhere = held && !status.running,
            Err(LockError::NotRegular | LockError::Io(_)) => status.lock_invalid = true,
            Err(LockError::Held | LockError::Unsupported) => {}
        }
    }

    let config = match read_factory_config(directory) {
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
        (Some(service), Some(store)) => survey(service, store, &config, directory, harnesses).ok(),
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
