//! The sandbox's tools (K-1): where `bwrap`, `pasta` and `ip` are found.
//!
//! The lookup is by name on a `PATH` value given to it, so that a test names
//! its own directories. It never runs anything.

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

/// The three programs a sandboxed worker needs, each as found on `PATH`.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(not(test), expect(dead_code))]
pub struct Tools {
    /// Bubblewrap, which builds the sandbox.
    pub bwrap: PathBuf,
    /// `pasta`, which gives the sandbox its own network. On Nix it is a link
    /// to `passt` and must be called by the name `pasta`, so the path is kept
    /// as found.
    pub pasta: PathBuf,
    /// `ip`, from iproute2, which reads the host's addresses.
    pub ip: PathBuf,
}

/// The first tool [`Tools::find`] could not find, in the order `bwrap`,
/// `pasta`, `ip`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(test), expect(dead_code))]
pub enum MissingTool {
    Bwrap,
    Pasta,
    Ip,
}

impl MissingTool {
    /// The program's name, as it is looked up.
    #[cfg_attr(not(test), expect(dead_code))]
    pub fn name(self) -> &'static str {
        match self {
            MissingTool::Bwrap => "bwrap",
            MissingTool::Pasta => "pasta",
            MissingTool::Ip => "ip",
        }
    }
}

impl Tools {
    /// Finds the three tools on `path`: for each name, in the order `bwrap`,
    /// `pasta`, `ip`, the first absolute entry holding an executable regular
    /// file of that name. Links are followed only to check that; the path is
    /// kept as found.
    #[cfg_attr(not(test), expect(dead_code))]
    pub fn find(path: &OsStr) -> Result<Tools, MissingTool> {
        let find = |missing: MissingTool| first_executable(path, missing.name()).ok_or(missing);
        Ok(Tools {
            bwrap: find(MissingTool::Bwrap)?,
            pasta: find(MissingTool::Pasta)?,
            ip: find(MissingTool::Ip)?,
        })
    }
}

/// The first absolute entry of `path` holding an executable regular file
/// called `name`. Relative and empty entries never count.
pub(super) fn first_executable(path: &OsStr, name: &str) -> Option<PathBuf> {
    std::env::split_paths(path)
        .filter(|directory| directory.is_absolute())
        .map(|directory| directory.join(name))
        .find(|candidate| is_executable_file(candidate))
}

/// Whether `path`, with links followed, is a regular file that someone may
/// execute.
pub(super) fn is_executable_file(path: &Path) -> bool {
    let Ok(metadata) = fs::metadata(path) else {
        return false;
    };
    #[cfg(unix)]
    let executable = {
        use std::os::unix::fs::PermissionsExt;
        metadata.permissions().mode() & 0o111 != 0
    };
    #[cfg(not(unix))]
    let executable = true;
    metadata.is_file() && executable
}
