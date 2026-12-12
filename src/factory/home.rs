//! The harness home's fill (K-4, R-17, R-37): what the `prepare` stage puts
//! in a run's home, from the sources the sandbox mounts read-only, after
//! [`prepare_work`](super::worker) has emptied it.
//!
//! A [`HomePlan`] is made by the host from the run's harness and travels in
//! the run's request; [`fill_home`] carries it out inside the `prepare`
//! sandbox. In order it removes the profile's cleared caches, copies each
//! source whose mount exists, rewrites the paths in the files `rewrite` names,
//! makes a shared login's links and, for an imported login, runs its import.
//! Nothing follows a link: sources are walked as `prepare_work` walks, one
//! folder listed at a time, and a link is copied as the text of its target.
//!
//! The fill is Linux's (the sandbox is); elsewhere it does nothing for an
//! empty plan and refuses any other.

use std::{
    io,
    path::{Path, PathBuf},
    time::Duration,
};

use serde::{Deserialize, Serialize};

/// What a run's home is filled with, as a `prepare` stage is told it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HomePlan {
    /// The operator's home: the path `rewrite`'s files are rewritten away
    /// from.
    pub operator_home: PathBuf,
    /// In mount order: the n-th is at `<mounts>/sources/<n>` in `prepare`,
    /// and its target is where in the home it is copied to.
    pub targets: Vec<PathBuf>,
    /// Relative to the home: files whose paths are rewritten.
    pub rewrite: Vec<PathBuf>,
    /// A shared login's links: each path in the home becomes a link to
    /// `<mounts>/login/<file name>`.
    pub links: Vec<PathBuf>,
    /// Relative to the worker's folder.
    pub cleared_caches: Vec<PathBuf>,
    /// An imported login's import command; the file, `<mounts>/login/auth.json`,
    /// is appended to it.
    pub import: Option<Vec<String>>,
    pub bounds: HomeBounds,
}

/// How much of a fill is allowed (R-17), carried in the plan so that a test
/// can make them small.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HomeBounds {
    /// The bytes of the regular files copied, in all.
    pub bytes: u64,
    /// The entries (folders, files, links and the rest) visited, in all.
    pub entries: u64,
    /// The bytes of a file that is rewritten.
    pub rewrite: u64,
    /// How long the import may run.
    pub import: Duration,
}

impl Default for HomeBounds {
    fn default() -> Self {
        HomeBounds {
            bytes: 1 << 30,
            entries: 200_000,
            rewrite: 8 << 20,
            import: Duration::from_secs(60),
        }
    }
}

/// Fills the home of the worker folder `work` as `plan` says, the sources and
/// the login being under `mounts` (`/run/manyhands` in the sandbox).
#[cfg(target_os = "linux")]
pub(super) fn fill_home(plan: &HomePlan, work: &Path, mounts: &Path) -> io::Result<()> {
    fill::run(plan, work, mounts)
}

/// Off Linux there is no sandbox and nothing to fill.
#[cfg(not(target_os = "linux"))]
pub(super) fn fill_home(plan: &HomePlan, _work: &Path, _mounts: &Path) -> io::Result<()> {
    if *plan == HomePlan::default() {
        Ok(())
    } else {
        Err(io::Error::from(io::ErrorKind::Unsupported))
    }
}

#[cfg(target_os = "linux")]
mod fill {
    use std::{
        collections::BTreeSet,
        ffi::OsString,
        fs::{self, OpenOptions},
        io::{self, Read, Write},
        os::unix::{
            ffi::OsStrExt,
            fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt, symlink},
            process::CommandExt,
        },
        path::{Component, Path, PathBuf},
        process::{Command, Stdio},
        time::{Duration, Instant},
    };

    use super::{HomeBounds, HomePlan};
    use crate::factory::process::signal_group;

    /// How often a running import is looked at.
    const IMPORT_STEP: Duration = Duration::from_millis(5);

    fn refused(reason: &str) -> io::Error {
        io::Error::new(io::ErrorKind::InvalidInput, reason.to_owned())
    }

    /// `path` as a list of normal components, which is all a path of the plan
    /// may be: relative, with no `.` and no `..`.
    fn parts(path: &Path) -> io::Result<Vec<&std::ffi::OsStr>> {
        let mut parts = Vec::new();
        for component in path.components() {
            match component {
                Component::Normal(part) => parts.push(part),
                _ => return Err(refused("a path of the home plan leaves its folder")),
            }
        }
        if parts.is_empty() {
            return Err(refused("a path of the home plan is empty"));
        }
        Ok(parts)
    }

    pub(super) fn run(plan: &HomePlan, work: &Path, mounts: &Path) -> io::Result<()> {
        let home = work.join("home");
        clear_caches(plan, work)?;
        let copied = copy_sources(plan, &home, mounts)?;
        rewrite_files(plan, &home, &copied)?;
        make_links(plan, &home, mounts)?;
        if let Some(import) = &plan.import {
            run_import(import, mounts, plan.bounds.import)?;
        }
        Ok(())
    }

    // The cleared caches -----------------------------------------------------

    /// Removes each cleared cache as it is: a link as a link, a folder with
    /// its content. The path is walked from `work` without following a link:
    /// one that passes through a link, or a file, names nothing here.
    fn clear_caches(plan: &HomePlan, work: &Path) -> io::Result<()> {
        for cache in &plan.cleared_caches {
            let parts = parts(cache)?;
            let mut path = work.to_owned();
            let mut reachable = true;
            for (at, part) in parts.iter().enumerate() {
                path.push(part);
                if at + 1 == parts.len() {
                    break;
                }
                match fs::symlink_metadata(&path) {
                    Ok(metadata) if metadata.file_type().is_dir() => {}
                    Ok(_) => {
                        reachable = false;
                        break;
                    }
                    Err(error) if error.kind() == io::ErrorKind::NotFound => {
                        reachable = false;
                        break;
                    }
                    Err(error) => return Err(error),
                }
            }
            if reachable {
                super::super::worker::remove_if_present(&path)?;
            }
        }
        Ok(())
    }

    // The copy ----------------------------------------------------------------

    /// Makes the folders of `relative` under `home`, each a real folder
    /// (`0700` when made here), and answers the path of `relative` itself.
    fn make_parents(home: &Path, relative: &Path) -> io::Result<PathBuf> {
        let parts = parts(relative)?;
        let mut path = home.to_owned();
        for part in &parts[..parts.len() - 1] {
            path.push(part);
            match fs::symlink_metadata(&path) {
                Ok(metadata) if metadata.file_type().is_dir() => {}
                Ok(_) => return Err(refused("a folder of the home is not a folder")),
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    fs::DirBuilder::new().mode(0o700).create(&path)?;
                }
                Err(error) => return Err(error),
            }
        }
        path.push(parts[parts.len() - 1]);
        Ok(path)
    }

    /// What the copy has used of its bounds.
    struct Used<'a> {
        bounds: &'a HomeBounds,
        bytes: u64,
        entries: u64,
    }

    impl Used<'_> {
        fn entry(&mut self) -> io::Result<()> {
            self.entries += 1;
            if self.entries > self.bounds.entries {
                return Err(refused("the sources hold too many entries"));
            }
            Ok(())
        }
    }

    /// Copies each target's source that is mounted. The regular files copied,
    /// by their path in the home, are the answer.
    fn copy_sources(plan: &HomePlan, home: &Path, mounts: &Path) -> io::Result<BTreeSet<PathBuf>> {
        let mut used = Used {
            bounds: &plan.bounds,
            bytes: 0,
            entries: 0,
        };
        let mut copied = BTreeSet::new();
        for (number, target) in plan.targets.iter().enumerate() {
            let source = mounts.join("sources").join(number.to_string());
            if fs::symlink_metadata(&source).is_err() {
                // `--ro-bind-try` made no mount: the source went away after
                // the run started (R-27).
                continue;
            }
            let destination = make_parents(home, target)?;
            copy_tree(&source, &destination, &mut used, &mut |copy| {
                if let Ok(relative) = copy.strip_prefix(home) {
                    copied.insert(relative.to_owned());
                }
            })?;
        }
        Ok(copied)
    }

    /// Copies `source` to `destination`, folder by folder, listing one folder
    /// at a time and holding no descriptor between them.
    fn copy_tree(
        source: &Path,
        destination: &Path,
        used: &mut Used,
        regular: &mut dyn FnMut(&Path),
    ) -> io::Result<()> {
        let mut pending = vec![(source.to_owned(), destination.to_owned())];
        while let Some((from, to)) = pending.pop() {
            used.entry()?;
            let metadata = fs::symlink_metadata(&from)?;
            let kind = metadata.file_type();
            let mode = metadata.permissions().mode() & 0o777;
            if kind.is_dir() {
                match fs::symlink_metadata(&to) {
                    Ok(existing) if existing.file_type().is_dir() => {}
                    Ok(_) => return Err(refused("a copy's folder is taken")),
                    Err(error) if error.kind() == io::ErrorKind::NotFound => {
                        fs::DirBuilder::new().mode(0o700).create(&to)?;
                    }
                    Err(error) => return Err(error),
                }
                fs::set_permissions(&to, fs::Permissions::from_mode(mode | 0o700))?;
                let mut names = Vec::new();
                for entry in fs::read_dir(&from)? {
                    names.push(entry?.file_name());
                }
                for name in names {
                    pending.push((from.join(&name), to.join(&name)));
                }
            } else if kind.is_file() {
                copy_file(&from, &to, mode | 0o600, used)?;
                regular(&to);
            } else if kind.is_symlink() {
                symlink(fs::read_link(&from)?, &to)?;
            }
            // Anything else (a FIFO, a socket, a device) is passed over.
        }
        Ok(())
    }

    /// Copies the regular file `from` to the new file `to` with `mode`,
    /// within what is left of the byte bound. `from` is opened without
    /// following a link or waiting for a writer, and checked once open.
    fn copy_file(from: &Path, to: &Path, mode: u32, used: &mut Used) -> io::Result<()> {
        let mut input = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(from)?;
        if !input.metadata()?.file_type().is_file() {
            return Ok(());
        }
        let mut output = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW)
            .open(to)?;
        let room = used.bounds.bytes.saturating_sub(used.bytes);
        let copied = io::copy(&mut (&mut input).take(room.saturating_add(1)), &mut output)?;
        used.bytes += copied;
        if copied > room {
            return Err(refused("the sources hold too many bytes"));
        }
        output.flush()?;
        output.set_permissions(fs::Permissions::from_mode(mode))
    }

    // The rewrite -------------------------------------------------------------

    /// `path`'s bytes with trailing `/` taken off and one put on.
    fn with_one_slash(path: &Path) -> Vec<u8> {
        let mut bytes = path.as_os_str().as_bytes().to_vec();
        while bytes.last() == Some(&b'/') {
            bytes.pop();
        }
        bytes.push(b'/');
        bytes
    }

    /// Replaces every `from` in `bytes` with `to`.
    fn replaced(bytes: &[u8], from: &[u8], to: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(bytes.len());
        let mut at = 0;
        while at < bytes.len() {
            if bytes[at..].starts_with(from) {
                out.extend_from_slice(to);
                at += from.len();
            } else {
                out.push(bytes[at]);
                at += 1;
            }
        }
        out
    }

    /// In each copied regular file the plan names, the operator's home
    /// followed by `/` becomes the run's home followed by `/`. A path that
    /// was not copied as a regular file (a link, or nothing) is left alone.
    fn rewrite_files(plan: &HomePlan, home: &Path, copied: &BTreeSet<PathBuf>) -> io::Result<()> {
        let operator = with_one_slash(&plan.operator_home);
        if operator.len() < 2 {
            return Ok(());
        }
        let run = with_one_slash(home);
        for relative in &plan.rewrite {
            parts(relative)?;
            if !copied.contains(relative) {
                continue;
            }
            let path = home.join(relative);
            let mut file = OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
                .open(&path)?;
            if !file.metadata()?.file_type().is_file() {
                continue;
            }
            let mut text = Vec::new();
            (&mut file)
                .take(plan.bounds.rewrite.saturating_add(1))
                .read_to_end(&mut text)?;
            if text.len() as u64 > plan.bounds.rewrite {
                return Err(refused("a file to rewrite is too large"));
            }
            let changed = replaced(&text, &operator, &run);
            if changed != text {
                let mut file = OpenOptions::new()
                    .write(true)
                    .truncate(true)
                    .custom_flags(libc::O_NOFOLLOW)
                    .open(&path)?;
                file.write_all(&changed)?;
            }
        }
        Ok(())
    }

    // The login's links --------------------------------------------------------

    /// Each link path becomes a link to `<mounts>/login/<its file name>`.
    fn make_links(plan: &HomePlan, home: &Path, mounts: &Path) -> io::Result<()> {
        for link in &plan.links {
            let name = parts(link)?.last().copied().map(OsString::from);
            let Some(name) = name else { continue };
            let path = make_parents(home, link)?;
            symlink(mounts.join("login").join(name), path)?;
        }
        Ok(())
    }

    // The import ----------------------------------------------------------------

    /// Runs `command` with the imported login's file appended, standard input
    /// `/dev/null` and its output `prepare`'s own, with its caches in folders
    /// of the sandbox's `/tmp` (R-37), in a process group of its own, and
    /// kills the group once `bound` has passed.
    fn run_import(command: &[String], mounts: &Path, bound: Duration) -> io::Result<()> {
        let Some((program, arguments)) = command.split_first() else {
            return Err(refused("the import command is empty"));
        };
        let caches = tempfile::Builder::new()
            .prefix("manyhands-import-")
            .tempdir_in("/tmp")?;
        let mut import = Command::new(program);
        import
            .args(arguments)
            .arg(mounts.join("login/auth.json"))
            .env("XDG_CACHE_HOME", caches.path().join("xdg"))
            .env("npm_config_cache", caches.path().join("npm"))
            .stdin(Stdio::null())
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit())
            .process_group(0);
        let mut child = import.spawn()?;
        let began = Instant::now();
        let status = loop {
            if let Some(status) = child.try_wait()? {
                break status;
            }
            if began.elapsed() >= bound {
                let _ = signal_group(child.id(), libc::SIGKILL);
                let _ = child.kill();
                let _ = child.wait();
                return Err(io::Error::from(io::ErrorKind::TimedOut));
            }
            std::thread::sleep(IMPORT_STEP);
        };
        if status.success() {
            Ok(())
        } else {
            Err(io::Error::other("the import command failed"))
        }
    }
}
