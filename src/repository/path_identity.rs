//! Path identity: whether two spellings name one directory, decided in one
//! place. One directory has several spellings: on Windows `fs::canonicalize`
//! gives the verbatim `\\?\C:\…` form where libgit2 reports `C:/…`, and a
//! runner's temporary directory may be an 8.3 short name; on macOS `/var` is
//! a link to `/private/var`. `Path` equality compares components as spelled
//! and SQL `=` compares text, so a check written as `==` between a reported
//! path and a stored one fails there.
//!
//! "Reported" paths are the ones libgit2 and the file system hand back;
//! "stored" paths are the ones Manyhands wrote (the registry's roots, a
//! context's worktree). A stored path is never resolved here, so a link
//! planted at it cannot make a reported path match.
use std::{
    fs, io,
    path::{Path, PathBuf},
};

/// `fs::canonicalize`, the error returned as it is.
pub(crate) fn canonical(path: &Path) -> io::Result<PathBuf> {
    fs::canonicalize(path)
}

/// Whether the reported path `reported` names the stored canonical path
/// `stored`. The stored side is compared as stored and never resolved. An
/// error when `reported` cannot be resolved.
pub(crate) fn is_at(reported: &Path, stored: &Path) -> io::Result<bool> {
    Ok(canonical(reported)? == stored)
}

/// Whether two reported paths name one directory. An error when either
/// cannot be resolved, so two missing paths are never "the same".
pub(crate) fn same(a: &Path, b: &Path) -> io::Result<bool> {
    Ok(canonical(a)? == canonical(b)?)
}

/// Whether the path Git recorded for a worktree (`Worktree::path()`, text
/// Git wrote, not a resolved path) names the stored canonical path `stored`.
/// False when any ancestor of the recorded spelling is a link or reparse
/// point: a representation that merely resolves to ours cannot make an
/// untrusted alias ours. An error when the recorded path or an ancestor
/// cannot be read.
pub(crate) fn registered_at(recorded: &Path, stored: &Path) -> io::Result<bool> {
    for ancestor in recorded.ancestors() {
        let metadata = fs::symlink_metadata(ancestor)?;
        if redirected(&metadata) || !metadata.is_dir() {
            return Ok(false);
        }
    }
    is_at(recorded, stored)
}

fn redirected(metadata: &fs::Metadata) -> bool {
    let redirected = metadata.file_type().is_symlink();
    #[cfg(windows)]
    let redirected = {
        use std::os::windows::fs::MetadataExt;
        redirected || metadata.file_attributes() & 0x400 != 0
    };
    redirected
}

#[cfg(test)]
#[path = "path_identity_tests.rs"]
mod tests;
