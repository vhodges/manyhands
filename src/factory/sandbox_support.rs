//! The test gate for real-sandbox tests (K-15).
//!
//! A test that starts a real sandbox begins with [`sandbox_or_skip`]. Where
//! the sandbox cannot start the test is skipped, with the reason printed, or,
//! when `MANYHANDS_REQUIRE_SANDBOX` is `1` (Devenv sets it), fails.

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::os::unix::fs::MetadataExt;
use std::sync::Arc;
use std::time::Duration;

use super::host::{NixSetting, SandboxSettings, sandbox_starts};
use super::sandbox::{StageSelector, Tools, WorkerProgram};
use crate::repository::SystemClock;

/// The tools and a started sandbox for `test`, or `None` after printing why
/// the test is skipped. Panics instead when `MANYHANDS_REQUIRE_SANDBOX` is
/// `1`, naming what failed.
///
/// It finds the tools on the process's `PATH` and has the host start a
/// scratch worker's sandboxes with them ([`sandbox_starts`]).
pub(crate) fn sandbox_or_skip(test: &str) -> Option<Tools> {
    let require = std::env::var_os("MANYHANDS_REQUIRE_SANDBOX").is_some_and(|value| value == "1");
    let path = std::env::var_os("PATH").unwrap_or_default();
    sandbox_gate(test, require, &path)
}

/// [`sandbox_or_skip`] with its inputs given.
pub(super) fn sandbox_gate(test: &str, require: bool, path: &OsStr) -> Option<Tools> {
    match sandbox_problem(path) {
        Ok(tools) => Some(tools),
        Err(reason) if require => {
            panic!("{test}: the sandbox cannot start, and MANYHANDS_REQUIRE_SANDBOX is 1: {reason}")
        }
        Err(reason) => {
            eprintln!("skipped {test}: {reason}");
            None
        }
    }
}

/// The tools on `path` once the host has started a scratch worker's sandboxes
/// with them ([`sandbox_starts`]), or what failed.
fn sandbox_problem(path: &OsStr) -> Result<Tools, String> {
    let tools = Tools::find(path).map_err(|missing| format!("{} not found", missing.name()))?;
    let scratch = tempfile::TempDir::new().map_err(|_| "no scratch folder".to_owned())?;
    let own = std::fs::metadata("/proc/self").map_err(|_| "no /proc/self".to_owned())?;
    let mut extra: Vec<(OsString, OsString)> = Vec::new();
    if let Some(value) = std::env::var_os("LD_LIBRARY_PATH") {
        extra.push((OsString::from("LD_LIBRARY_PATH"), value));
    }
    let settings = SandboxSettings {
        directory: scratch.path().join("factory"),
        tools: tools.clone(),
        program: WorkerProgram {
            path: std::env::current_exe().map_err(|_| "no test binary".to_owned())?,
            prefix: [
                "--exact",
                "factory::stage_tests::worker_child",
                "--nocapture",
            ]
            .map(OsString::from)
            .to_vec(),
            selector: StageSelector::Variable,
            extra,
        },
        harnesses: BTreeMap::new(),
        read_only: Vec::new(),
        nix: NixSetting::Off,
        uid: own.uid(),
        gid: own.gid(),
        passed: std::env::vars_os().collect(),
        clock: Arc::new(SystemClock),
        sleep: Box::new(std::thread::sleep),
        pack_deadline: Duration::from_secs(600),
    };
    sandbox_starts(&settings, &scratch.path().join("check"))?;
    Ok(tools)
}
