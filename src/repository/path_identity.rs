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
    path::{Component, Path, PathBuf},
};

/// `fs::canonicalize`, the error returned as it is.
pub(crate) fn canonical(path: &Path) -> io::Result<PathBuf> {
    fs::canonicalize(path)
}

/// The stored spelling of a reported root that may be gone: its canonical
/// form, else its parent's canonical form joined with its last component (a
/// root renamed away has a parent that still resolves, and the registry keys
/// the verbatim `\\?\C:\…` form on Windows), else the path as given.
pub(crate) fn canonical_or_through_parent(path: &Path) -> PathBuf {
    if let Ok(canonical) = canonical(path) {
        return canonical;
    }
    match (path.parent(), path.file_name()) {
        (Some(parent), Some(name)) => match canonical(parent) {
            Ok(parent) => parent.join(name),
            Err(_) => path.to_owned(),
        },
        _ => path.to_owned(),
    }
}

/// Whether the reported path `reported` names the stored canonical path
/// `stored`. The stored side is compared as stored and never resolved. An
/// error when `reported` cannot be resolved.
pub(crate) fn is_at(reported: &Path, stored: &Path) -> io::Result<bool> {
    Ok(canonical(reported)? == stored)
}

/// The reported path `reported` relative to the stored canonical path
/// `stored`, or `None` when it does not lie at or under it. The stored side is
/// never resolved. An error when `reported` cannot be resolved.
pub(crate) fn relative_to_stored(reported: &Path, stored: &Path) -> io::Result<Option<PathBuf>> {
    Ok(canonical(reported)?
        .strip_prefix(stored)
        .ok()
        .map(Path::to_owned))
}

/// Whether two reported paths name one directory. An error when either
/// cannot be resolved, so two missing paths are never "the same".
pub(crate) fn same(a: &Path, b: &Path) -> io::Result<bool> {
    Ok(canonical(a)? == canonical(b)?)
}

/// Whether the path Git recorded for a worktree (`Worktree::path()`, text
/// Git wrote, not a resolved path) names the stored canonical path `stored`
/// and is a plain spelling of it (`plain_spelling`): a representation that
/// merely resolves to ours cannot make an untrusted alias ours. An error when
/// the recorded path cannot be resolved or an ancestor cannot be read. Only a
/// recorded path that names `stored` is walked.
pub(crate) fn registered_at(recorded: &Path, stored: &Path) -> io::Result<bool> {
    if !is_at(recorded, stored)? {
        return Ok(false);
    }
    plain_spelling(recorded)
}

/// `base` joined with `tail`, nothing resolved. `base` is a canonical path,
/// or one joined with plain components; `tail` holds only normal components
/// (an `InvalidInput` error for `..`, `.`, a root or, on Windows, a prefix
/// such as `C:foo`, any of which would let the join leave `base` or replace
/// it). A link in `tail` stays a link: whoever walks the result from `base`
/// sees it. An interior `.` (`a/./b`) is normalized away by
/// `Path::components`, so the result never holds one; a leading `.` is refused.
pub(crate) fn under(base: &Path, tail: &Path) -> io::Result<PathBuf> {
    let mut joined = base.to_owned();
    for part in tail.components() {
        match part {
            Component::Normal(name) => joined.push(name),
            other => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!(
                        "{} is not a plain path below a base: {other:?}",
                        tail.display()
                    ),
                ));
            }
        }
    }
    Ok(joined)
}

/// Whether every component of `path`, as spelled, is a real directory: false
/// when it or any ancestor is a symbolic link or (on Windows) a reparse
/// point, or is not a directory. A trailing `.` or separator is dropped
/// before the walk, so it cannot hide a link in the last component. An error
/// when a component cannot be read.
pub(crate) fn plain_spelling(path: &Path) -> io::Result<bool> {
    let spelled: PathBuf = path.components().collect();
    for ancestor in spelled.ancestors() {
        let metadata = fs::symlink_metadata(ancestor)?;
        if redirected(&metadata) || !metadata.is_dir() {
            return Ok(false);
        }
    }
    Ok(true)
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

/// Test support: where the library's tests make their roots. A root a test
/// hands the library is then the root the library stores, whatever the
/// spelling of the temporary directory (macOS's `/var` link, Windows'
/// `RUNNER~1` short form, a `TMPDIR` that goes through a link).
#[cfg(test)]
pub(crate) mod test_support {
    use std::{fs, path::PathBuf};

    /// `std::env::temp_dir()` canonicalized. On Windows the verbatim prefix
    /// is removed when the rest is a plain drive path (`\\?\C:\...` becomes
    /// `C:\...`), because tests hand roots to Git, which may not accept it;
    /// verbatim UNC and other forms stay as they are.
    pub(crate) fn canonical_temp_dir() -> PathBuf {
        plain_drive(fs::canonicalize(std::env::temp_dir()).unwrap())
    }

    /// A temporary directory under [`canonical_temp_dir`].
    pub(crate) fn canonical_tempdir() -> tempfile::TempDir {
        tempfile::tempdir_in(canonical_temp_dir()).unwrap()
    }

    /// The verbatim-prefix strip has a twin in the integration targets' test
    /// support, `tests/support/canonical_temp.rs` (`without_verbatim_drive_prefix`):
    /// a fix to one reaches the other.
    #[cfg(windows)]
    pub(crate) fn plain_drive(path: PathBuf) -> PathBuf {
        use std::path::{Component, Prefix};

        let drive = match path.components().next() {
            Some(Component::Prefix(prefix)) => match prefix.kind() {
                Prefix::VerbatimDisk(letter) => letter,
                _ => return path,
            },
            _ => return path,
        };
        let mut plain = PathBuf::from(format!("{}:", char::from(drive)));
        plain.extend(path.components().skip(1));
        plain
    }

    /// Off Windows a path has no verbatim prefix to strip.
    #[cfg(not(windows))]
    pub(crate) fn plain_drive(path: PathBuf) -> PathBuf {
        path
    }
}
