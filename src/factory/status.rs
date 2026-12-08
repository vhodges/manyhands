//! `factory status` (K-13, design Part G): what the factory is, from its
//! directory, its store and its data, without a lock and without polling.
//!
//! Stub: Task 7 phase 1. Every answer is fixed and wrong.

use std::path::{Path, PathBuf};

use super::{Candidate, ConfigProblem, IdleReason, PauseReason, RepositoryState, SkipReason};
use crate::repository::ProcessProbe;

/// One repository `factory.toml` lists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepositoryStatus {
    pub name: String,
    /// The URL as `factory.toml` writes it.
    pub url: String,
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
    /// The ticket it holds.
    pub holds: Option<String>,
    pub would_take: Option<Candidate>,
    pub idle: Option<IdleReason>,
}

/// What `factory status` shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FactoryStatus {
    pub directory: PathBuf,
    pub set_up: bool,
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

/// Reads what the factory at `directory` is. `lock` is the machine's lock
/// file (none where it cannot be tested).
pub fn status(directory: &Path, _lock: Option<&Path>, _probe: &dyn ProcessProbe) -> FactoryStatus {
    FactoryStatus {
        directory: directory.to_owned(),
        set_up: true,
        modes_ok: true,
        running: true,
        stopped_cleanly: Some(true),
        started_at: None,
        lock_held_elsewhere: true,
        lock_invalid: false,
        problems: Vec::new(),
        repositories: Vec::new(),
        others: Vec::new(),
        workers: Vec::new(),
        paused: Vec::new(),
        told: Vec::new(),
    }
}
