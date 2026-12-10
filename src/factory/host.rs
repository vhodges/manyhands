//! The sandbox host (K-7, K-8, K-10): runs a worker's stages, `prepare`, the
//! harness and `pack`, each in a sandbox of its own (design Part D).
//!
//! This is the stub of Task 6a, Step 1. It has the settings, the host and the
//! run of design Part D, and none of their behavior: no run starts, so every
//! row of `host_tests::a_run_and_its_stages` is red. Step 3 replaces the
//! bodies and removes the `expect` below.
#![expect(dead_code)]

use std::{collections::BTreeMap, ffi::OsString, path::PathBuf, sync::Arc, time::Duration};

use super::{
    HarnessSpec, HostFailure, RunEnd, RunRequest, WorkerHost, WorkerRun,
    sandbox::{Tools, WorkerProgram},
};
use crate::repository::Clock;

/// Whether the sandbox may reach the Nix daemon (decisions 10 and 17): decided
/// when `factory run` starts and kept for the host's life.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NixSetting {
    /// No daemon.
    Off,
    /// The daemon is mounted: the operator is untrusted there.
    Untrusted,
}

/// What a [`SandboxHost`] is built from.
pub struct SandboxSettings {
    /// The factory directory: the worker folders and the run logs are under it.
    pub directory: PathBuf,
    /// The sandbox's tools.
    pub tools: Tools,
    /// The program that runs the worker's stages.
    pub program: WorkerProgram,
    /// The `[harness.<name>]` tables, by name.
    pub harnesses: BTreeMap<String, HarnessSpec>,
    /// The allowed `sandbox_paths`; the masks are computed from them before
    /// each spawn.
    pub read_only: Vec<PathBuf>,
    pub nix: NixSetting,
    /// The operator's user and group.
    pub uid: u32,
    pub gid: u32,
    /// The dispatcher's environment; only K-3's names reach a sandbox.
    pub passed: Vec<(OsString, OsString)>,
    /// What deadlines are read from.
    pub clock: Arc<dyn Clock>,
    /// How the host waits.
    pub sleep: Box<dyn FnMut(Duration)>,
    /// How long a `pack` stage may run (10 minutes).
    pub pack_deadline: Duration,
}

/// Runs workers' stages in sandboxes.
pub struct SandboxHost {
    settings: SandboxSettings,
}

impl SandboxHost {
    pub fn new(settings: SandboxSettings) -> Self {
        Self { settings }
    }
}

/// A run in progress.
pub struct SandboxRun {
    _stub: (),
}

impl WorkerHost for SandboxHost {
    /// The stub starts nothing. `NotThisRun` is an answer that no row of the
    /// table expects from `start`, so each row ends red at once.
    fn start(&mut self, _run: &RunRequest) -> Result<Box<dyn WorkerRun>, HostFailure> {
        Err(HostFailure::NotThisRun)
    }

    fn pack_out(&mut self, _run: &RunRequest) -> Result<(), HostFailure> {
        Err(HostFailure::NotThisRun)
    }
}

impl WorkerRun for SandboxRun {
    fn finished(&mut self) -> Option<RunEnd> {
        None
    }
}
