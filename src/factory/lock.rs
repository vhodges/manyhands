//! The dispatcher's machine-wide lock (K-11).
//!
//! One file, [`LOCK_PATH`], opened read-only without following a link and
//! without blocking, held with an exclusive `flock` for the dispatcher's life.
//! The operating system releases the lock when the process ends, however it
//! ends. The path must name a regular file; a link, a FIFO or a folder is
//! refused. [`FactoryLock::still_held`] says whether the path still names the
//! file that is held, so that a dispatcher whose lock file was removed or
//! replaced stops instead of running beside another.
//!
//! The lock is Unix-only. Elsewhere every function answers
//! [`LockError::Unsupported`].

use std::io;
use std::path::{Path, PathBuf};

/// Where the dispatcher's lock lives (K-11).
pub const LOCK_PATH: &str = "/tmp/manyhands-factory.lock";

/// The dispatcher's lock, held until this value is dropped.
#[derive(Debug)]
#[cfg_attr(not(unix), allow(dead_code))]
pub struct FactoryLock {
    #[cfg(unix)]
    _file: std::fs::File,
    path: PathBuf,
    #[cfg(unix)]
    device: u64,
    #[cfg(unix)]
    inode: u64,
}

/// Why the lock could not be taken or asked about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LockError {
    /// Another open file description holds the lock.
    Held,
    /// The path is not a regular file.
    NotRegular,
    /// The path could not be opened or locked.
    Io(io::ErrorKind),
    /// This platform has no such lock.
    Unsupported,
}

impl FactoryLock {
    /// Opens `path` (creating it read-only for everyone when absent) and takes
    /// the exclusive lock without blocking.
    pub fn acquire(path: &Path) -> Result<FactoryLock, LockError> {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;

            let file = unix::open(path, true)?.ok_or(LockError::Io(io::ErrorKind::NotFound))?;
            unix::require_regular(&file)?;
            match fs4::fs_std::FileExt::try_lock_exclusive(&file) {
                Ok(true) => {}
                Ok(false) => return Err(LockError::Held),
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    return Err(LockError::Held);
                }
                Err(error) => return Err(LockError::Io(error.kind())),
            }
            let metadata = file.metadata().map_err(|e| LockError::Io(e.kind()))?;
            Ok(FactoryLock {
                device: metadata.dev(),
                inode: metadata.ino(),
                _file: file,
                path: path.to_owned(),
            })
        }
        #[cfg(not(unix))]
        {
            let _ = path;
            Err(LockError::Unsupported)
        }
    }

    /// Whether the path still names the file this lock holds (same device and
    /// inode). A path that cannot be tested is not held.
    pub fn still_held(&self) -> bool {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;

            std::fs::symlink_metadata(&self.path).is_ok_and(|metadata| {
                metadata.is_file() && metadata.dev() == self.device && metadata.ino() == self.inode
            })
        }
        #[cfg(not(unix))]
        {
            let _ = &self.path;
            false
        }
    }
}

/// Whether another holder has the lock at `path` now. Never creates the file:
/// an absent path is `false`. The shared lock taken to find out is released at
/// once.
pub fn lock_held(path: &Path) -> Result<bool, LockError> {
    #[cfg(unix)]
    {
        let Some(file) = unix::open(path, false)? else {
            return Ok(false);
        };
        unix::require_regular(&file)?;
        match fs4::fs_std::FileExt::try_lock_shared(&file) {
            Ok(true) => {
                // Dropping the file releases the lock.
                Ok(false)
            }
            Ok(false) => Ok(true),
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => Ok(true),
            Err(error) => Err(LockError::Io(error.kind())),
        }
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        Err(LockError::Unsupported)
    }
}

#[cfg(unix)]
mod unix {
    use std::fs::{File, OpenOptions};
    use std::io;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    use std::path::Path;

    use super::LockError;

    const OPEN_FLAGS: i32 = libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC;

    /// Opens `path` read-only without following a link and without blocking.
    /// With `create`, an absent path is first made read-only for everyone
    /// (exclusively, so that nothing already there is changed); `None` is an
    /// absent path that is not to be created.
    pub(super) fn open(path: &Path, create: bool) -> Result<Option<File>, LockError> {
        match open_existing(path) {
            Ok(file) => return Ok(Some(file)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                if !create {
                    return Ok(None);
                }
            }
            Err(error) => return Err(LockError::Io(error.kind())),
        }
        match OpenOptions::new()
            .read(true)
            .mode(0o444)
            .custom_flags(OPEN_FLAGS | libc::O_CREAT | libc::O_EXCL)
            .open(path)
        {
            // The umask may have removed read bits: make it exactly 0444.
            Ok(file) => file
                .set_permissions(std::fs::Permissions::from_mode(0o444))
                .map(|()| Some(file))
                .map_err(|e| LockError::Io(e.kind())),
            // Another process made it between the two opens: open it once more.
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => open_existing(path)
                .map(Some)
                .map_err(|e| LockError::Io(e.kind())),
            Err(error) => Err(LockError::Io(error.kind())),
        }
    }

    fn open_existing(path: &Path) -> io::Result<File> {
        OpenOptions::new()
            .read(true)
            .custom_flags(OPEN_FLAGS)
            .open(path)
    }

    pub(super) fn require_regular(file: &File) -> Result<(), LockError> {
        match file.metadata() {
            Ok(metadata) if metadata.is_file() => Ok(()),
            Ok(_) => Err(LockError::NotRegular),
            Err(error) => Err(LockError::Io(error.kind())),
        }
    }
}
