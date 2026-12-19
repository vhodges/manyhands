//! The temporary directory in the form the library stores, for test support.
//!
//! Tests make their roots under it so that a root they hand the library is
//! the root the library stores: macOS's `/var` is a link to `/private/var`,
//! Windows' `TEMP` is the 8.3 short form `C:\Users\RUNNER~1\...`, and a
//! `TMPDIR` may go through a link on Linux.
//!
//! The verbatim-prefix strip below has a twin in the library's own test support,
//! `src/repository/path_identity.rs` (`test_support::plain_drive`): a fix to one
//! reaches the other.

use std::{
    fs,
    path::{Path, PathBuf},
};

/// `std::env::temp_dir()` in its canonical form (see [`canonical_path`]).
pub fn canonical_temp_dir() -> PathBuf {
    canonical_path(&std::env::temp_dir())
}

/// A temporary directory under [`canonical_temp_dir`].
pub fn canonical_tempdir() -> tempfile::TempDir {
    tempfile::tempdir_in(canonical_temp_dir()).unwrap()
}

/// `fs::canonicalize` of an existing path. On Windows the verbatim prefix is
/// removed when the rest is a plain drive path (`\\?\C:\...` becomes
/// `C:\...`), because test support hands roots to Git and OpenSSH, which may
/// not accept it. Verbatim UNC and other forms stay as they are.
pub fn canonical_path(path: &Path) -> PathBuf {
    without_verbatim_drive_prefix(fs::canonicalize(path).unwrap())
}

#[cfg(windows)]
fn without_verbatim_drive_prefix(path: PathBuf) -> PathBuf {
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

#[cfg(not(windows))]
fn without_verbatim_drive_prefix(path: PathBuf) -> PathBuf {
    path
}
