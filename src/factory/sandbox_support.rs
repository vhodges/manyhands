//! The test gate for real-sandbox tests (K-15).
//!
//! A test that starts a real sandbox begins with [`sandbox_or_skip`]. Where
//! the sandbox cannot start the test is skipped, with the reason printed, or,
//! when `MANYHANDS_REQUIRE_SANDBOX` is `1` (Devenv sets it), fails.

use std::ffi::OsStr;
use std::process::{Command, Stdio};

use super::sandbox::Tools;

/// The tools and a started sandbox for `test`, or `None` after printing why
/// the test is skipped. Panics instead when `MANYHANDS_REQUIRE_SANDBOX` is
/// `1`, naming what failed.
///
/// Until Task 6a this checks only the tools on the process's `PATH` and a
/// bare `bwrap --unshare-all --ro-bind / / true`.
#[expect(dead_code)]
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

/// The tools on `path` once a bare sandbox has started with them, or what
/// failed.
fn sandbox_problem(path: &OsStr) -> Result<Tools, String> {
    let tools = Tools::find(path).map_err(|missing| format!("{} not found", missing.name()))?;
    let output = Command::new(&tools.bwrap)
        .args(["--unshare-all", "--ro-bind", "/", "/", "true"])
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("bwrap could not be run: {}", error.kind()))?;
    if output.status.success() {
        Ok(tools)
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let first_line = stderr.lines().next().unwrap_or("no output");
        Err(format!("bwrap could not start a sandbox: {first_line}"))
    }
}
