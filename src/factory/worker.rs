//! The worker's side of a run (K-8): the host and the harness a run goes
//! through, and the two library calls a host makes in the worker's folders.
//!
//! A [`WorkerHost`] starts a run without blocking the dispatcher and reports
//! its end, the same end at every asking once it has one. A [`Harness`] runs a
//! filled prompt in a worktree. Outside tests the one host is Cycle 07's
//! `SandboxHost` (Linux), which runs the harness as a program in a sandbox, so
//! nothing outside tests implements [`Harness`]; the host has [`prepare_worker`]
//! and [`pack_worker`] as its two calls on the worker's side.
//!
//! [`prepare_worker`] makes `workers/<worker>/repo`, a local-only clone of
//! the pack the dispatcher wrote in, with the ticket's worktree open and the
//! worker's identity in its own configuration, and last writes
//! `exchange/<worker>/out/run`. [`pack_worker`] writes `out/pack` and
//! `out/refs` from the clone's branches, in the form the exchange's reader
//! takes, and refuses unless `out/run` names the run.
//!
//! The module compiles on every platform: nothing in it needs Unix, and the
//! folders it works in come from the exchange, which refuses elsewhere (R-28).

use std::{
    collections::BTreeMap,
    fmt,
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};

use git2::{BranchType, ConfigLevel, Oid, Repository};

use super::{
    ExchangeBounds, FactoryIdentity, WorkerFolders,
    home::{HomePlan, fill_home},
    pack::{PackError, check_clone, objects_to_return, write_pack},
    sandbox::MOUNTS_IN_SANDBOX,
    setup::keep_git_from_the_commit_graph,
};
use crate::{
    canonical::ItemId,
    repository::{
        AuthoringKind, AuthoringTarget, ContextIntent, EnableRepositoryOutcome,
        EnableRepositoryRequest, InitialsChange, OperationId, Publication, RepositoryService,
        SetLocalIdentityRequest,
    },
};

/// The folders of a worker's work kept from one run to the next (R-22).
const KEPT: [&str; 2] = ["build", "cache"];

/// The most bytes of `out/run` that are read: a run's ID is a number.
const RUN_FILE_BYTES: u64 = 64;

/// Everything a host needs to run one worker once.
#[derive(Clone, Debug)]
pub struct RunRequest {
    /// The run's ID, as the store gives it.
    pub run: i64,
    /// The worker's name.
    pub worker: String,
    /// The identity the worker commits under: [`FactoryIdentity::worker`].
    pub identity: FactoryIdentity,
    /// The worker's folders, from [`prepare_folders`](super::prepare_folders).
    pub folders: WorkerFolders,
    /// The ticket the run works on.
    pub ticket: ItemId,
    /// The primary branch's short name, such as `main`.
    pub primary: String,
    /// The filled prompt.
    pub prompt: String,
    /// The harness the agent's definition names; empty for a request that
    /// only packs out and whose agent is no longer defined.
    pub harness: String,
    /// The model the agent's definition names, when it names one.
    pub model: Option<String>,
    /// What `prepare` fills the harness's home with (K-4); the default plan
    /// fills nothing.
    pub home: HomePlan,
}

impl RunRequest {
    /// The worker's clone: `workers/<worker>/repo`.
    pub fn clone_root(&self) -> PathBuf {
        self.folders.work.join("repo")
    }

    /// The worker's data directory: `workers/<worker>/data`.
    pub fn data_directory(&self) -> PathBuf {
        self.folders.work.join("data")
    }

    /// The ticket's worktree in the worker's clone.
    pub fn worktree(&self) -> PathBuf {
        self.clone_root()
            .join(".manyhands/worktrees")
            .join(self.ticket.to_string())
    }

    /// What a harness is given once [`prepare_worker`] has run.
    pub fn invocation(&self) -> HarnessInvocation {
        HarnessInvocation {
            root: self.clone_root(),
            worktree: self.worktree(),
            data: self.data_directory(),
            prompt: self.prompt.clone(),
            identity: self.identity.clone(),
        }
    }

    fn run_file(&self) -> PathBuf {
        self.folders.output.join("run")
    }
}

/// What a harness is given.
#[derive(Clone, Debug)]
pub struct HarnessInvocation {
    /// The worker clone's root.
    pub root: PathBuf,
    /// The ticket's worktree: where the harness works.
    pub worktree: PathBuf,
    /// The worker's data directory: where its registry is.
    pub data: PathBuf,
    /// The filled prompt.
    pub prompt: String,
    /// The identity the worker commits under.
    pub identity: FactoryIdentity,
}

/// How a harness ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HarnessEnd {
    /// It exited with this status.
    Exited(i32),
    /// It could not run, or did not end by exiting. In the test hosts this is
    /// also the harness's own failure after it has run; Cycle 07's sandbox host
    /// never reports it so, since it ends a run `failed:harness_failed` only
    /// when the harness never ran (R-17).
    Failed,
}

/// Runs a filled prompt in a worktree.
pub trait Harness {
    /// Runs the invocation to its end.
    fn run(&mut self, invocation: &HarnessInvocation) -> HarnessEnd;
}

/// Why the worker's side failed: a closed list, in snake case. The dispatcher
/// reads it as the result `failed:<code>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostFailure {
    /// [`prepare_worker`] did not finish.
    PrepareFailed,
    /// The harness could not run.
    HarnessFailed,
    /// [`pack_worker`] did not finish.
    PackFailed,
    /// `out/run` does not name the run.
    NotThisRun,
}

impl HostFailure {
    /// The failure's code.
    pub fn code(self) -> &'static str {
        match self {
            Self::PrepareFailed => "prepare_failed",
            Self::HarnessFailed => "harness_failed",
            Self::PackFailed => "pack_failed",
            Self::NotThisRun => "not_this_run",
        }
    }
}

impl fmt::Display for HostFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.code())
    }
}

impl std::error::Error for HostFailure {}

/// How a run ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunEnd {
    /// The harness exited with this status, after the host packed the
    /// results out.
    Exited(i32),
    /// The host failed, with this reason. The dispatcher then calls
    /// [`WorkerHost::pack_out`].
    Failed(HostFailure),
    /// The harness's rate limit ended the run; the host packed out.
    RateLimited,
    /// The harness's provider refused its login; the host packed out.
    LoginRefused,
}

/// A run in progress.
pub trait WorkerRun {
    /// The run's end, or `None` while it goes on. Once there is an end, every
    /// asking answers the same one.
    fn finished(&mut self) -> Option<RunEnd>;

    /// The harness the run was started with, once `finished` has answered
    /// `LoginRefused`: the one whose login the provider refused, whatever
    /// definitions serve the agent by the time the dispatcher reads the end.
    fn refused_harness(&self) -> Option<String> {
        None
    }

    /// Ask the host to end the run's harness now: `SIGTERM`, then `SIGKILL`
    /// once `grace` has passed. Never blocks; the host then packs out as after
    /// any run, and `finished` reports the end. Ending a run that has ended
    /// does nothing.
    ///
    /// Two stages are exceptions (Cycle 07, R-24): a signal the host sends is
    /// never the worker's fault, so an `end` during `prepare` gives
    /// `failed:prepare_failed`, with no pack, and an `end` during `pack` gives
    /// `failed:pack_failed`.
    fn end(&mut self, grace: Duration);
}

/// Starts runs.
pub trait WorkerHost {
    /// Starts the run without blocking. An error means the run did not start.
    fn start(&mut self, run: &RunRequest) -> Result<Box<dyn WorkerRun>, HostFailure>;

    /// Packs the worker's results out after a failed run.
    fn pack_out(&mut self, run: &RunRequest) -> Result<(), HostFailure>;
}

/// Makes the worker's clone from the pack and refs the dispatcher wrote in,
/// and last writes `out/run` (K-8, R-22).
///
/// In order: `out/run` is removed; `workers/<worker>/` is emptied apart from
/// `build/` and `cache/`; the home is filled as the request's
/// [`HomePlan`] says ([`fill_home`], K-4: the profile's cleared caches
/// removed, the sources copied, their paths rewritten, a shared login's links
/// made and an imported login's import run); `repo` is initialised with its `HEAD` set to the
/// primary explicitly (a global `init.defaultBranch` would otherwise name
/// it); `in/pack` is indexed into it and each ref of `in/refs` set; the
/// primary is checked out; the worker's identity and the four settings that
/// keep Git from writing a commit-graph (K-12) are written to the clone's own
/// configuration; the clone is registered in `data` with publication off; the
/// ticket's worktree is opened; and `out/run` is written with the run's ID.
/// A call that stops before its end leaves no `out/run`.
pub fn prepare_worker(request: &RunRequest) -> Result<(), HostFailure> {
    let failure = HostFailure::PrepareFailed;
    match fs::remove_file(request.run_file()) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(_) => return Err(failure),
    }
    prepare_work(&request.folders.work).map_err(failed(failure))?;
    fill_home(
        &request.home,
        &request.folders.work,
        Path::new(MOUNTS_IN_SANDBOX),
    )
    .map_err(failed(failure))?;

    let root = request.clone_root();
    let clone = Repository::init(&root).map_err(failed(failure))?;
    let primary = format!("refs/heads/{}", request.primary);
    clone.set_head(&primary).map_err(failed(failure))?;
    index_pack(&clone, &request.folders.input.join("pack")).map_err(failed(failure))?;
    let given = read_refs_in(&request.folders.input.join("refs")).map_err(failed(failure))?;
    if !given.iter().any(|(name, _)| *name == primary) {
        return Err(failure);
    }
    for (name, oid) in &given {
        clone
            .reference(name, *oid, true, "manyhands factory: given")
            .map_err(failed(failure))?;
    }
    clone
        .checkout_head(Some(git2::build::CheckoutBuilder::new().force()))
        .map_err(failed(failure))?;
    drop(clone);

    let data = request.data_directory();
    let service = RepositoryService::open_at(&data).map_err(failed(failure))?;
    service
        .set_local_identity(SetLocalIdentityRequest {
            root: root.clone(),
            name: request.identity.name.clone(),
            email: request.identity.email.clone(),
            initials: InitialsChange::Unchanged,
            expected: None,
        })
        .map_err(failed(failure))?;
    // Git writes no commit-graph in the clone on its own (K-12): the pack
    // refuses one. The settings are plain keys, not configuration includes.
    Repository::open(&root)
        .and_then(|repository| repository.config())
        .and_then(|config| config.open_level(ConfigLevel::Local))
        .and_then(|mut local| keep_git_from_the_commit_graph(&mut local))
        .map_err(failed(failure))?;
    let enabled = service
        .enable_direct_with(
            EnableRepositoryRequest {
                root: root.clone(),
                primary_branch: request.primary.clone(),
                identity: None,
                operation_id: OperationId::new(),
            },
            None,
            None,
            None,
            Publication::Off,
        )
        .map_err(failed(failure))?;
    if !matches!(
        enabled,
        EnableRepositoryOutcome::Enabled { .. } | EnableRepositoryOutcome::AlreadyEnabled
    ) {
        return Err(failure);
    }
    service
        .prepare_context(AuthoringTarget {
            root,
            kind: AuthoringKind::Ticket,
            item_id: request.ticket.clone(),
            intent: ContextIntent::Materialize,
            operation_id: OperationId::new(),
        })
        .map_err(failed(failure))?;

    fs::write(request.run_file(), request.run.to_string()).map_err(failed(failure))
}

/// Writes `out/pack` and `out/refs` from the worker's clone (K-8, K-9): one
/// ref line `<id> <ref>` per branch of `repo`, in name order, each with its
/// direct target, and a pack of whole objects (no deltas) holding the objects
/// those branches reach that the refs in do not. A worker's fault in packing
/// gives an empty `out/pack` and an empty `out/refs` and is `Ok`. Refuses with
/// [`HostFailure::NotThisRun`], writing nothing, unless `out/run` names the
/// run.
pub fn pack_worker(request: &RunRequest) -> Result<(), HostFailure> {
    pack_worker_within(request, &ExchangeBounds::default())
}

/// [`pack_worker`] within `bounds`, which the `pack` stage reads from the
/// run's request instead of assuming the defaults. Before anything of the
/// clone is read by Git, the clone's `.git` is walked without following
/// links ([`check_clone`]): what it finds is the worker's fault.
pub(super) fn pack_worker_within(
    request: &RunRequest,
    bounds: &ExchangeBounds,
) -> Result<(), HostFailure> {
    let failure = HostFailure::PackFailed;
    let named = match File::open(request.run_file()) {
        Ok(file) => {
            let mut text = String::new();
            match file.take(RUN_FILE_BYTES).read_to_string(&mut text) {
                Ok(_) => text,
                Err(error) if error.kind() == io::ErrorKind::InvalidData => String::new(),
                Err(_) => return Err(failure),
            }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
        Err(_) => return Err(failure),
    };
    if named.trim() != request.run.to_string() {
        return Err(HostFailure::NotThisRun);
    }

    let given = read_refs_in(&request.folders.input.join("refs")).map_err(failed(failure))?;
    let given: Vec<Oid> = given.into_iter().map(|(_, oid)| oid).collect();

    // A worker's fault is an empty pack and no refs, which the dispatcher
    // refuses and flags (R-18); `out/run` stays to name the run.
    let packed = match check_clone(&request.clone_root(), bounds) {
        Ok(()) => pack_returns(request, &given, bounds)?,
        Err(_) => Packed::Fault,
    };
    if let Packed::Fault = packed {
        let output = &request.folders.output;
        empty_output(output).map_err(failed(failure))?;
        create_fresh(&output.join("pack")).map_err(failed(failure))?;
        create_fresh(&output.join("refs")).map_err(failed(failure))?;
    }
    Ok(())
}

/// What packing the clone's branches came to.
enum Packed {
    /// `out/pack` and `out/refs` are written.
    Written,
    /// The worker's clone, or its objects, are what the bounds and Git refuse.
    Fault,
}

/// Lists the clone's local branches, each with its direct target and its name
/// as bytes, in name order, and writes `out/pack` and then `out/refs`. A
/// clone that does not open, a branch that cannot be read, a pack over the
/// limit and everything [`objects_to_return`] refuses are the worker's fault;
/// failing to write `out/` is [`HostFailure::PackFailed`].
fn pack_returns(
    request: &RunRequest,
    given: &[Oid],
    bounds: &ExchangeBounds,
) -> Result<Packed, HostFailure> {
    let failure = HostFailure::PackFailed;
    let Ok(clone) = Repository::open(request.clone_root()) else {
        return Ok(Packed::Fault);
    };
    let Ok(tips) = branch_tips(&clone) else {
        return Ok(Packed::Fault);
    };
    let Ok(objects) = objects_to_return(&clone, &tips, given, bounds) else {
        return Ok(Packed::Fault);
    };

    let mut pack = create_fresh(&request.folders.output.join("pack")).map_err(failed(failure))?;
    match write_pack(&clone, &objects, &mut pack, bounds.pack_bytes) {
        Ok(()) => {}
        Err(PackError::Fault(_)) => return Ok(Packed::Fault),
        Err(PackError::Io(_)) => return Err(failure),
    }
    pack.flush().map_err(failed(failure))?;

    let mut list = String::new();
    for (name, oid) in &tips {
        // `objects_to_return` checked each name as UTF-8.
        let name = std::str::from_utf8(name).map_err(failed(failure))?;
        list.push_str(&format!("{oid} {name}\n"));
    }
    create_fresh(&request.folders.output.join("refs"))
        .and_then(|mut refs| refs.write_all(list.as_bytes()))
        .map_err(failed(failure))?;
    Ok(Packed::Written)
}

/// Every local branch of `clone` with its full name as bytes and its direct
/// target, in name order.
fn branch_tips(clone: &Repository) -> Result<Vec<(Vec<u8>, Oid)>, git2::Error> {
    let mut tips = BTreeMap::new();
    for branch in clone.branches(Some(BranchType::Local))? {
        let (branch, _) = branch?;
        let Some(target) = branch.get().resolve()?.target() else {
            return Err(git2::Error::from_str("a branch has no target"));
        };
        tips.insert(branch.get().name_bytes().to_vec(), target);
    }
    Ok(tips.into_iter().collect())
}

/// Removes everything in `out` but the run file.
fn empty_output(out: &Path) -> io::Result<()> {
    for entry in fs::read_dir(out)? {
        let entry = entry?;
        if entry.file_name() == "run" {
            continue;
        }
        if entry.file_type()?.is_dir() {
            fs::remove_dir_all(entry.path())?;
        } else {
            fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

/// The conversion of any error into `failure`.
fn failed<E>(failure: HostFailure) -> impl FnOnce(E) -> HostFailure {
    move |_| failure
}

/// The folders under `work` that survive a worker's runs and the folders the
/// sandbox mounts inside them (K-6): `build/cargo` is `CARGO_TARGET_DIR`,
/// `cache/cargo`, `cache/xdg` and `cache/npm` its caches.
const CACHE_FOLDERS: [&str; 6] = [
    "build",
    "cache",
    "build/cargo",
    "cache/cargo",
    "cache/xdg",
    "cache/npm",
];

/// The configuration files a worker may have left in a cache that would steer
/// the next run's tools (decision 5): in `cache/cargo`, and in `cache/npm`.
const CACHE_CONFIGURATION: [(&str, &[&str]); 2] = [
    (
        "cache/cargo",
        &["config", "config.toml", "credentials", "credentials.toml"],
    ),
    ("cache/npm", &[".npmrc"]),
];

/// Makes `work` ready for a run (K-6): every folder under it is given
/// `u+rwx`; each of the cache folders that is not a real folder is removed
/// and made one; the cache configuration is removed, each as what it is;
/// everything else but `build` and `cache` is removed; and `home` is made
/// empty. Nothing follows a link, and no descriptor is held per level of a
/// tree, so a deep one cannot exhaust them (a tree too deep for a path fails
/// the step instead).
pub(super) fn prepare_work(work: &Path) -> io::Result<()> {
    fs::create_dir_all(work)?;
    open_folders(work)?;
    for folder in CACHE_FOLDERS {
        let path = work.join(folder);
        match fs::symlink_metadata(&path) {
            Ok(metadata) if metadata.file_type().is_dir() => continue,
            Ok(_) => remove_as_it_is(&path)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        make_folder(&path)?;
    }
    for (folder, names) in CACHE_CONFIGURATION {
        for name in names {
            remove_if_present(&work.join(folder).join(name))?;
        }
    }
    for entry in fs::read_dir(work)? {
        let entry = entry?;
        if KEPT.iter().any(|kept| entry.file_name() == *kept) {
            continue;
        }
        remove_as_it_is(&entry.path())?;
    }
    make_folder(&work.join("home"))
}

/// Gives every folder of the tree at `root`, `root` included and links not
/// followed, `u+rwx`. Only a folder that lacks a bit is changed.
fn open_folders(root: &Path) -> io::Result<()> {
    let mut pending = vec![root.to_owned()];
    while let Some(folder) = pending.pop() {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::symlink_metadata(&folder)?.permissions().mode();
            if mode & 0o700 != 0o700 {
                fs::set_permissions(&folder, fs::Permissions::from_mode(mode | 0o700))?;
            }
        }
        for entry in fs::read_dir(&folder)? {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                pending.push(entry.path());
            }
        }
    }
    Ok(())
}

/// Removes `path` as what it is: a folder with all of its content, a link as
/// a link, anything else as a file. No descriptor is held beyond the folder
/// being listed.
fn remove_as_it_is(path: &Path) -> io::Result<()> {
    if !fs::symlink_metadata(path)?.file_type().is_dir() {
        return fs::remove_file(path);
    }
    // Folders are listed breadth-first with their files removed on the way;
    // the folders themselves go last, the deepest first.
    let mut folders = vec![path.to_owned()];
    let mut next = 0;
    while let Some(folder) = folders.get(next).cloned() {
        next += 1;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::symlink_metadata(&folder)?.permissions().mode();
            if mode & 0o700 != 0o700 {
                fs::set_permissions(&folder, fs::Permissions::from_mode(mode | 0o700))?;
            }
        }
        for entry in fs::read_dir(&folder)? {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                folders.push(entry.path());
            } else {
                fs::remove_file(entry.path())?;
            }
        }
    }
    for folder in folders.iter().rev() {
        fs::remove_dir(folder)?;
    }
    Ok(())
}

/// [`remove_as_it_is`] for something that may not be there.
pub(super) fn remove_if_present(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(_) => remove_as_it_is(path),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

/// Makes the folder `path`, private to its owner where the platform has such.
fn make_folder(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new().mode(0o700).create(path)
    }
    #[cfg(not(unix))]
    {
        fs::create_dir(path)
    }
}

/// Streams the pack file `pack` into the clone's object database.
fn index_pack(clone: &Repository, pack: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let odb = clone.odb()?;
    let mut writer = odb.packwriter()?;
    io::copy(&mut File::open(pack)?, &mut writer)?;
    writer.commit()?;
    Ok(())
}

/// Reads a ref list the dispatcher wrote: one line `<id> <ref>` each.
fn read_refs_in(path: &Path) -> Result<Vec<(String, Oid)>, Box<dyn std::error::Error>> {
    fs::read_to_string(path)?
        .lines()
        .map(|line| {
            let (id, name) = line.split_once(' ').ok_or("a ref line has no name")?;
            Ok((name.to_owned(), Oid::from_str(id)?))
        })
        .collect()
}

/// A file at `path`, made new: one left by an earlier call is removed first.
fn create_fresh(path: &Path) -> io::Result<File> {
    match fs::remove_file(path) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
}

/// A run whose end is known: it answers `None` until it has been asked
/// `after` times.
#[cfg(test)]
struct ScriptedRun {
    end: RunEnd,
    refused_by: Option<String>,
    after: u32,
    asked: u32,
    /// Whether the end has been reported: a run that has ended is not ended
    /// again.
    reported: bool,
}

#[cfg(test)]
impl WorkerRun for ScriptedRun {
    fn finished(&mut self) -> Option<RunEnd> {
        self.asked = self.asked.saturating_add(1);
        let end = (self.asked >= self.after).then_some(self.end);
        self.reported |= end.is_some();
        end
    }

    fn refused_harness(&self) -> Option<String> {
        self.refused_by.clone()
    }

    /// The run ends as a harness does that was sent `SIGTERM`: `Exited(143)`
    /// at the next asking.
    fn end(&mut self, _: Duration) {
        if !self.reported {
            self.end = RunEnd::Exited(143);
            self.after = 1;
        }
    }
}

/// Where a test host fails.
#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailAt {
    Prepare,
    Harness,
    Pack,
}

/// A host that runs the worker's side within `start`, in the test: the run it
/// returns finishes when first asked.
#[cfg(test)]
pub struct TestHost {
    harness: Box<dyn Harness>,
    fail_at: Option<FailAt>,
    after: u32,
    rate_limited: bool,
    login_refused: bool,
    refused_as: Option<String>,
}

#[cfg(test)]
impl TestHost {
    pub fn new(harness: impl Harness + 'static) -> Self {
        Self {
            harness: Box::new(harness),
            fail_at: None,
            after: 1,
            rate_limited: false,
            login_refused: false,
            refused_as: None,
        }
    }

    /// Fails at `point`.
    pub fn failing_at(mut self, point: FailAt) -> Self {
        self.fail_at = Some(point);
        self
    }

    /// Ends its runs `RateLimited`, after the harness and the pack out.
    pub fn rate_limited(mut self) -> Self {
        self.rate_limited = true;
        self
    }

    /// Ends its runs `LoginRefused`, after the harness and the pack out.
    pub fn login_refused(mut self) -> Self {
        self.login_refused = true;
        self
    }

    /// As `login_refused`, but the refusal names `harness`, not the run's own
    /// (as a run started under a definition that has since changed would).
    pub fn login_refused_by(mut self, harness: &str) -> Self {
        self.login_refused = true;
        self.refused_as = Some(harness.to_owned());
        self
    }

    /// The end of the run `request`: prepare, harness, pack.
    fn end_of(&mut self, request: &RunRequest) -> RunEnd {
        let failed = |failure| RunEnd::Failed(failure);
        if self.fail_at == Some(FailAt::Prepare) {
            return failed(HostFailure::PrepareFailed);
        }
        if let Err(failure) = prepare_worker(request) {
            return failed(failure);
        }
        if self.fail_at == Some(FailAt::Harness) {
            return failed(HostFailure::HarnessFailed);
        }
        let status = match self.harness.run(&request.invocation()) {
            HarnessEnd::Exited(status) => status,
            HarnessEnd::Failed => return failed(HostFailure::HarnessFailed),
        };
        match self.pack_out(request) {
            Ok(()) if self.rate_limited => RunEnd::RateLimited,
            Ok(()) if self.login_refused => RunEnd::LoginRefused,
            Ok(()) => RunEnd::Exited(status),
            Err(failure) => failed(failure),
        }
    }
}

#[cfg(test)]
impl WorkerHost for TestHost {
    fn start(&mut self, run: &RunRequest) -> Result<Box<dyn WorkerRun>, HostFailure> {
        let end = self.end_of(run);
        let refused_by = (end == RunEnd::LoginRefused).then(|| {
            self.refused_as
                .clone()
                .unwrap_or_else(|| run.harness.clone())
        });
        Ok(Box::new(ScriptedRun {
            end,
            refused_by,
            after: self.after,
            asked: 0,
            reported: false,
        }))
    }

    fn pack_out(&mut self, run: &RunRequest) -> Result<(), HostFailure> {
        if self.fail_at == Some(FailAt::Pack) {
            return Err(HostFailure::PackFailed);
        }
        pack_worker(run)
    }
}

/// A [`TestHost`] whose run finishes at the second asking, for the wait.
#[cfg(test)]
pub struct SlowHost(TestHost);

#[cfg(test)]
impl SlowHost {
    pub fn new(harness: impl Harness + 'static) -> Self {
        let mut host = TestHost::new(harness);
        host.after = 2;
        Self(host)
    }

    /// Fails at `point`.
    pub fn failing_at(mut self, point: FailAt) -> Self {
        self.0 = self.0.failing_at(point);
        self
    }
}

#[cfg(test)]
impl WorkerHost for SlowHost {
    fn start(&mut self, run: &RunRequest) -> Result<Box<dyn WorkerRun>, HostFailure> {
        self.0.start(run)
    }

    fn pack_out(&mut self, run: &RunRequest) -> Result<(), HostFailure> {
        self.0.pack_out(run)
    }
}

/// What a [`FakeHarness`] runs.
#[cfg(test)]
type Script = Box<dyn FnMut(&HarnessInvocation, &RepositoryService) -> HarnessEnd>;

/// A harness that makes scripted library calls in the worker's clone: its
/// closure gets the invocation and a service opened at the worker's data
/// directory.
#[cfg(test)]
pub struct FakeHarness {
    script: Script,
}

#[cfg(test)]
impl FakeHarness {
    pub fn new(
        script: impl FnMut(&HarnessInvocation, &RepositoryService) -> HarnessEnd + 'static,
    ) -> Self {
        Self {
            script: Box::new(script),
        }
    }
}

#[cfg(test)]
impl Harness for FakeHarness {
    fn run(&mut self, invocation: &HarnessInvocation) -> HarnessEnd {
        match RepositoryService::open_at(&invocation.data) {
            Ok(service) => (self.script)(invocation, &service.with_agent_socket_for_testing(None)),
            Err(_) => HarnessEnd::Failed,
        }
    }
}
