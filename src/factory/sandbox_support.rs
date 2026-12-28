//! The test gate for real-sandbox tests (K-15).
//!
//! A test that starts a real sandbox begins with [`sandbox_or_skip`]. Where
//! the sandbox cannot start the test is skipped, with the reason printed, or,
//! when `MANYHANDS_REQUIRE_SANDBOX` is `1` (Devenv sets it), fails.
//!
//! Off Linux the gate answers that the sandbox runs on Linux only, so a test
//! that needs one is skipped there (or fails when the variable says so). The
//! parts that start a sandbox are compiled on Linux only.

use std::ffi::OsStr;

use tempfile::TempDir;

use super::sandbox::{Tools, WorkerProgram};

/// What a real-sandbox test is given: the tools found on `PATH`, the worker
/// program (the test binary, R-11) and a scratch folder of the test's own,
/// which is removed with the kit.
// The whole kit is unused off Linux.
#[derive(Debug)]
#[cfg_attr(not(target_os = "linux"), expect(dead_code))]
pub(crate) struct SandboxKit {
    pub tools: Tools,
    pub program: WorkerProgram,
    pub scratch: TempDir,
}

/// The kit for `test`, or `None` after printing why the test is skipped.
/// Panics instead when `MANYHANDS_REQUIRE_SANDBOX` is `1`, naming what failed.
///
/// It finds the tools on the process's `PATH` and has the host start a
/// scratch worker's sandboxes with them ([`sandbox_starts`]), once for the
/// whole test process; every caller is given a scratch folder of its own.
///
/// [`sandbox_starts`]: super::host::sandbox_starts
#[cfg_attr(not(target_os = "linux"), expect(dead_code))]
pub(crate) fn sandbox_or_skip(test: &str) -> Option<SandboxKit> {
    let require = std::env::var_os("MANYHANDS_REQUIRE_SANDBOX").is_some_and(|value| value == "1");
    let path = std::env::var_os("PATH").unwrap_or_default();
    sandbox_gate(test, require, &path)
}

/// [`sandbox_or_skip`] with its inputs given.
pub(super) fn sandbox_gate(test: &str, require: bool, path: &OsStr) -> Option<SandboxKit> {
    match sandbox_problem(path) {
        Ok(kit) => Some(kit),
        Err(reason) if require => {
            panic!("{test}: the sandbox cannot start, and MANYHANDS_REQUIRE_SANDBOX is 1: {reason}")
        }
        Err(reason) => {
            eprintln!("skipped {test}: {reason}");
            None
        }
    }
}

/// The kit once the host has started a scratch worker's sandboxes with the
/// tools on `path`, or what failed.
fn sandbox_problem(path: &OsStr) -> Result<SandboxKit, String> {
    let tools = Tools::find(path).map_err(|missing| format!("{} not found", missing.name()))?;
    #[cfg(not(target_os = "linux"))]
    {
        let _ = tools;
        Err("the sandbox runs on Linux only".to_owned())
    }
    #[cfg(target_os = "linux")]
    {
        linux::kit(tools)
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use std::collections::BTreeMap;
    use std::ffi::OsString;
    use std::os::unix::fs::MetadataExt;
    use std::sync::{Arc, OnceLock};
    use std::time::Duration;

    use super::SandboxKit;
    use crate::factory::{
        NixSetting, SandboxSettings,
        sandbox::{StageSelector, Tools, WorkerProgram},
        sandbox_starts,
    };
    use crate::repository::SystemClock;

    /// The test binary as the worker program (R-11), with the loader's path
    /// when the process has one.
    fn test_program() -> Result<WorkerProgram, String> {
        let mut extra: Vec<(OsString, OsString)> = Vec::new();
        if let Some(value) = std::env::var_os("LD_LIBRARY_PATH") {
            extra.push((OsString::from("LD_LIBRARY_PATH"), value));
        }
        Ok(WorkerProgram {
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
        })
    }

    /// What the start check said in this process. The sandbox's tools do not
    /// change while the tests run, so the check, which starts three scratch
    /// sandboxes, is made once; each caller still has a kit of its own.
    static VERDICT: OnceLock<Result<(), String>> = OnceLock::new();

    pub(super) fn kit(tools: Tools) -> Result<SandboxKit, String> {
        // Under the canonical temporary directory: the checks compare the
        // scratch paths they are given with the resolved ones.
        let scratch = tempfile::tempdir_in(
            crate::repository::path_identity::test_support::canonical_temp_dir(),
        )
        .map_err(|_| "no scratch folder".to_owned())?;
        let own = std::fs::metadata("/proc/self").map_err(|_| "no /proc/self".to_owned())?;
        let program = test_program()?;
        let settings = SandboxSettings {
            directory: scratch.path().join("factory"),
            tools: tools.clone(),
            program: program.clone(),
            harnesses: BTreeMap::new(),
            operator_home: std::path::PathBuf::new(),
            home_sources: BTreeMap::new(),
            read_only: Vec::new(),
            nix: NixSetting::Off,
            uid: own.uid(),
            gid: own.gid(),
            passed: std::env::vars_os().collect(),
            clock: Arc::new(SystemClock),
            sleep: Box::new(std::thread::sleep),
            pack_deadline: Duration::from_secs(600),
        };
        VERDICT
            .get_or_init(|| sandbox_starts(&settings, &scratch.path().join("check")))
            .clone()?;
        Ok(SandboxKit {
            tools,
            program,
            scratch,
        })
    }
}
