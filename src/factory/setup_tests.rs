//! `factory setup` (K-1, K-5, K-6): the directory and its template, a missing
//! clone, the checks of a clone, adoption and what it records, the waits for
//! a key and for consents, and the refusal while a dispatcher runs.
//!
//! Tables run every row and report every failing row together, so that a run
//! against a stub shows each row red. Clones are made from a local bare
//! repository and given an SSH URL that is never contacted: the scripted
//! steps stand in for the network.
//!
//! The machine's lock is Unix-only, so the whole module is.

#![cfg(unix)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use git2::{Oid, Repository, RepositoryInitOptions, Signature, Time, build::RepoBuilder};
use time::OffsetDateTime;

use super::setup::{clone_command, lock_stop};
use super::{
    CONFIG_TEMPLATE, Consent, FactoryLock, FactoryRecords, FactoryStore, LockError,
    RecordsSnapshot, RefusalKind, RepositoryRecord, RepositoryState, RepositoryUrl, SetupOptions,
    SetupRefusal, SetupReport, SetupSteps, SetupStop, check_directory, prepare_directory, running,
    setup,
};
use crate::repository::{
    Clock, HostObservationDto, ProcessProbe, RepositoryService, RequestId, SharedKeyRegistration,
};
use crate::results::ResultCode;

const URL_X: &str = "ssh://git@example.invalid/x.git";
const URL_Y: &str = "ssh://git@example.invalid/y.git";
const OPERATOR: &str = "Olive Operator <olive@example.com>";
const NOW: i64 = 1_800_000_000;
const PRESENTED: (&str, &str) = ("ssh-ed25519", "SHA256:presented");
const OTHER_KEY: (&str, &str) = ("ssh-ed25519", "SHA256:another");

struct FixedClock;

impl Clock for FixedClock {
    fn now(&self) -> OffsetDateTime {
        OffsetDateTime::from_unix_timestamp(NOW).unwrap()
    }
}

/// A probe that finds every process.
struct Alive;

impl ProcessProbe for Alive {
    fn exists(&self, _: u32) -> bool {
        true
    }
}

/// A probe that finds none.
struct Gone;

impl ProcessProbe for Gone {
    fn exists(&self, _: u32) -> bool {
        false
    }
}

fn signature() -> Signature<'static> {
    Signature::new("Fixture", "fixture@example.invalid", &Time::new(NOW, 0)).unwrap()
}

/// A bare repository whose `main` holds a README and a valid Manyhands
/// configuration naming `origin`, and whose `feature` branch is the same commit.
fn upstream(path: &Path) -> Oid {
    let mut options = RepositoryInitOptions::new();
    options.bare(true).initial_head("main");
    let repository = Repository::init_opts(path, &options).unwrap();
    let readme = repository.blob(b"readme\n").unwrap();
    let configuration = repository
        .blob(b"format_version = 1\nprimary_branch = \"main\"\npublication_remote = \"origin\"\n")
        .unwrap();
    let mut inner = repository.treebuilder(None).unwrap();
    inner
        .insert("config.toml", configuration, 0o100644)
        .unwrap();
    let inner = inner.write().unwrap();
    let mut outer = repository.treebuilder(None).unwrap();
    outer.insert("README.md", readme, 0o100644).unwrap();
    outer.insert(".manyhands", inner, 0o040000).unwrap();
    let tree = repository.find_tree(outer.write().unwrap()).unwrap();
    let signature = signature();
    let commit = repository
        .commit(
            Some("refs/heads/main"),
            &signature,
            &signature,
            "initial",
            &tree,
            &[],
        )
        .unwrap();
    repository
        .reference("refs/heads/feature", commit, true, "feature")
        .unwrap();
    commit
}

/// Everything one setup run needs, in temporary directories.
struct World {
    root: tempfile::TempDir,
    directory: PathBuf,
    initial: Oid,
}

impl World {
    /// The factory directory is prepared (so that clones can be put in it)
    /// and holds a `factory.toml` of `repositories`, `(name, url)` each.
    fn new(repositories: &[(&str, &str)]) -> World {
        let root = tempfile::tempdir().unwrap();
        let initial = upstream(&root.path().join("upstream.git"));
        let directory = root.path().join("factory");
        let world = World {
            root,
            directory,
            initial,
        };
        prepare_directory(&world.directory).unwrap();
        world.write_config(repositories);
        world
    }

    fn factory(&self) -> PathBuf {
        self.directory.clone()
    }

    fn data(&self) -> PathBuf {
        self.factory().join("data")
    }

    fn lock(&self) -> PathBuf {
        self.root.path().join("lock")
    }

    fn clone_path(&self, name: &str) -> PathBuf {
        self.factory().join("clones").join(name)
    }

    fn write_config(&self, repositories: &[(&str, &str)]) {
        let mut text = format!("operator = \"{OPERATOR}\"\n");
        for (name, url) in repositories {
            text.push_str(&format!(
                "\n[[repository]]\nname = \"{name}\"\nurl = \"{url}\"\n"
            ));
        }
        fs::write(self.factory().join("factory.toml"), text).unwrap();
    }

    /// The operator's own clone of the upstream, as `name`, whose `origin`
    /// is written as `url`.
    fn clone(&self, name: &str, url: &str) -> PathBuf {
        let path = self.clone_path(name);
        let upstream = self.root.path().join("upstream.git");
        let repository = RepoBuilder::new()
            .clone(upstream.to_str().unwrap(), &path)
            .unwrap();
        repository.remote_set_url("origin", url).unwrap();
        path
    }

    fn key(&self) -> PathBuf {
        let path = self.root.path().join("key");
        fs::write(&path, "not a real key\n").unwrap();
        path
    }

    fn options<'a>(
        &'a self,
        key: Option<&'a Path>,
        lock: &'a Path,
        probe: &'a dyn ProcessProbe,
    ) -> SetupOptions<'a> {
        SetupOptions {
            directory: &self.directory,
            key,
            lock,
            probe,
            clock: Arc::new(FixedClock),
        }
    }

    /// One run of `setup` with the default lock path and no dispatcher.
    fn run(&self, key: Option<&Path>, script: &mut Script) -> SetupReport {
        let lock = self.lock();
        let options = self.options(key, &lock, &Gone);
        setup(&options, script)
    }

    /// One run of `setup` with `lock` as the lock path and no dispatcher.
    fn run_with_lock(&self, lock: &Path) -> SetupReport {
        let options = self.options(None, lock, &Gone);
        setup(&options, &mut Script::new(Host::Unpinned))
    }

    fn store(&self) -> Option<FactoryStore> {
        FactoryStore::open_existing(&self.factory()).ok().flatten()
    }

    /// The repositories the store holds, none when there is no store.
    fn registered(&self) -> usize {
        self.store()
            .map_or(0, |store| store.repositories().unwrap().len())
    }

    fn record(&self, url: &str) -> Option<RepositoryRecord> {
        let source = RepositoryUrl::parse(url).unwrap();
        self.store()?.repository(&source).unwrap()
    }

    fn service(&self) -> RepositoryService {
        RepositoryService::open_at(&self.data()).unwrap()
    }

    fn seen(&self, url: &str, oid: Oid) -> bool {
        let source = RepositoryUrl::parse(url).unwrap();
        self.store().is_some_and(|store| {
            RecordsSnapshot::load(&store, &source)
                .unwrap()
                .seen_from_remote(oid)
        })
    }
}

/// How the scripted host answers an observation.
#[derive(Clone)]
enum Host {
    /// No pin.
    Unpinned,
    /// Pinned to the key the host presents.
    Pinned,
    /// Pinned to another key.
    PinnedOther,
    /// The observation fails.
    Fails(ResultCode),
}

/// The steps, scripted: what the host says, the consents, the poll, and a
/// log of what was asked in order.
struct Script {
    host: Host,
    consent_host: Consent,
    consent_ci: Consent,
    poll: ResultCode,
    /// What `approve` answers.
    approve: Result<(), ResultCode>,
    /// The poll makes a commit on the tracking ref of the primary.
    install: bool,
    /// A lock path the poll tries to take.
    lock: Option<PathBuf>,
    pinned: Option<(String, String)>,
    log: Vec<String>,
    installed: Option<Oid>,
    lock_held_in_poll: Option<bool>,
    /// The request each poll was sent under, in order.
    requests: Vec<RequestId>,
    /// The factory directory whose store each poll reads the pending rows
    /// of, when it is set.
    factory: Option<PathBuf>,
    /// The request IDs the store held pending at each poll's start.
    pending_in_poll: Vec<Vec<RequestId>>,
    /// What the first poll answers instead of `poll`, when it is set.
    first_poll: Option<ResultCode>,
    /// The step after which the person has asked to stop, when it is set.
    cancel_after: Option<&'static str>,
}

impl Script {
    fn new(host: Host) -> Script {
        Script {
            host,
            consent_host: Consent::Yes,
            consent_ci: Consent::Yes,
            poll: ResultCode::Ok,
            approve: Ok(()),
            install: true,
            lock: None,
            pinned: None,
            log: Vec::new(),
            installed: None,
            lock_held_in_poll: None,
            requests: Vec::new(),
            factory: None,
            pending_in_poll: Vec::new(),
            first_poll: None,
            cancel_after: None,
        }
    }

    fn dto(&self) -> HostObservationDto {
        let pin = match &self.host {
            Host::Pinned => Some((PRESENTED.0.to_owned(), PRESENTED.1.to_owned())),
            Host::PinnedOther => Some((OTHER_KEY.0.to_owned(), OTHER_KEY.1.to_owned())),
            Host::Unpinned | Host::Fails(_) => self.pinned.clone(),
        };
        HostObservationDto {
            host: "example.invalid".into(),
            port: 22,
            fetch: true,
            push: true,
            presented_algorithm: PRESENTED.0.into(),
            presented_fingerprint: PRESENTED.1.into(),
            pinned_algorithm: pin.as_ref().map(|pin| pin.0.clone()),
            pinned_fingerprint: pin.map(|pin| pin.1),
            reapproval_required: false,
        }
    }
}

impl SetupSteps for Script {
    fn observe(
        &mut self,
        _service: &RepositoryService,
        _root: &Path,
    ) -> Result<HostObservationDto, ResultCode> {
        self.log.push("observe".into());
        match &self.host {
            Host::Fails(code) => Err(*code),
            _ => Ok(self.dto()),
        }
    }

    fn approve(
        &mut self,
        _service: &RepositoryService,
        _root: &Path,
        observed: &HostObservationDto,
    ) -> Result<(), ResultCode> {
        self.log.push("approve".into());
        self.approve?;
        self.pinned = Some((
            observed.presented_algorithm.clone(),
            observed.presented_fingerprint.clone(),
        ));
        Ok(())
    }

    fn poll(
        &mut self,
        _service: &RepositoryService,
        root: &Path,
        request: &RequestId,
    ) -> ResultCode {
        self.log.push("poll".into());
        self.requests.push(*request);
        if let Some(directory) = &self.factory
            && let Some(store) = FactoryStore::open_existing(directory).ok().flatten()
        {
            self.pending_in_poll.push(
                store
                    .pending_polls()
                    .unwrap()
                    .into_iter()
                    .map(|row| row.1)
                    .collect(),
            );
        }
        if let Some(lock) = &self.lock {
            self.lock_held_in_poll = Some(matches!(
                FactoryLock::acquire(lock).map(|_| ()),
                Err(LockError::Held)
            ));
        }
        if self.install {
            let repository = Repository::open(root).unwrap();
            let tip = repository
                .refname_to_id("refs/remotes/origin/main")
                .unwrap();
            let parent = repository.find_commit(tip).unwrap();
            let signature = signature();
            let oid = repository
                .commit(
                    Some("refs/remotes/origin/main"),
                    &signature,
                    &signature,
                    "published since",
                    &parent.tree().unwrap(),
                    &[&parent],
                )
                .unwrap();
            self.installed = Some(oid);
        }
        match self.first_poll.take() {
            Some(code) if self.requests.len() == 1 => code,
            _ => self.poll,
        }
    }

    fn consent_host(&mut self, _repository: &str, _observed: &HostObservationDto) -> Consent {
        self.log.push("consent_host".into());
        self.consent_host
    }

    fn consent_ci(&mut self, _repository: &str, _url: &str) -> Consent {
        self.log.push("consent_ci".into());
        self.consent_ci
    }

    fn cancelled(&self) -> bool {
        self.cancel_after
            .is_some_and(|step| self.log.iter().any(|done| done == step))
    }
}

#[cfg(unix)]
fn mode(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(path).map_or(0, |metadata| metadata.permissions().mode() & 0o777)
}

/// Whether the factory directory holds a store file or one of SQLite's side
/// files.
fn has_store(directory: &Path) -> bool {
    names(directory)
        .iter()
        .any(|name| name.starts_with("store.sqlite3"))
}

fn names(path: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(path)
        .map(|entries| {
            entries
                .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

fn expect_code(report: &SetupReport, code: ResultCode) -> Option<String> {
    (report.code() != code).then(|| format!("answered {:?}, expected {code:?}", report.code()))
}

fn report_failures(failures: Vec<String>) {
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[cfg(unix)]
#[test]
fn the_directory_and_template() {
    use std::os::unix::fs::{PermissionsExt, symlink};

    let mut failures = Vec::new();

    // A missing directory is made, with its three folders, all private, and
    // the template is written; the lock is never taken and the data folder
    // is never opened.
    {
        let root = tempfile::tempdir().unwrap();
        let factory = root.path().join("factory");
        let lock = root.path().join("lock");
        let mut script = Script::new(Host::Unpinned);
        let options = SetupOptions {
            directory: &factory,
            key: None,
            lock: &lock,
            probe: &Gone,
            clock: Arc::new(FixedClock),
        };
        let report = setup(&options, &mut script);
        for name in ["", "data", "clones", "logs"] {
            let path = factory.join(name);
            if !path.is_dir() || mode(&path) != 0o700 {
                failures.push(format!("{name:?} is not a private folder"));
            }
        }
        if !report.created || !report.modes_ok || !report.template_written {
            failures.push(format!("the report: {report:?}"));
        }
        let template = factory.join("factory.toml");
        if fs::read_to_string(&template).ok().as_deref() != Some(CONFIG_TEMPLATE)
            || mode(&template) != 0o600
        {
            failures.push("the template is not written 0600".into());
        }
        failures.extend(expect_code(&report, ResultCode::InvalidConfiguration));
        if lock.exists() {
            failures.push("the lock file was created".into());
        }
        if !names(&factory.join("data")).is_empty() {
            failures.push("the data folder was opened".into());
        }
        if has_store(&factory) {
            failures.push("the store was created".into());
        }
        if !script.log.is_empty() {
            failures.push(format!("steps were taken: {:?}", script.log));
        }

        // A second run does not write the template again, and an edit of it
        // stays.
        let edited = format!("{CONFIG_TEMPLATE}# edited\n");
        let _ = fs::write(&template, &edited);
        let report = setup(&options, &mut script);
        if report.template_written || report.created {
            failures.push(format!("the second run: {report:?}"));
        }
        if fs::read_to_string(&template).ok().as_deref() != Some(edited.as_str()) {
            failures.push("the second run rewrote the template".into());
        }
        failures.extend(expect_code(&report, ResultCode::InvalidConfiguration));
        if !matches!(&report.stop, Some(SetupStop::InvalidConfiguration(problems)) if !problems.is_empty())
        {
            failures.push(format!("the problems are not reported: {:?}", report.stop));
        }

        // A folder that is missing from a private factory directory is made.
        let _ = fs::remove_dir(factory.join("logs"));
        let state = prepare_directory(&factory).ok();
        if state.is_none_or(|state| state.created) || mode(&factory.join("logs")) != 0o700 {
            failures.push("a missing logs folder was not made".into());
        }
    }

    // What is refused is refused as `invalid_path`, naming the path, and
    // nothing is made inside it.
    type Prepare = fn(&Path, &Path);
    let refusals: Vec<(&str, Prepare, RefusalKind, &str)> = vec![
        (
            "a file at the directory",
            |factory, _| fs::write(factory, "file").unwrap(),
            RefusalKind::NotDirectory,
            "",
        ),
        (
            "a link to a folder",
            |factory, elsewhere| symlink(elsewhere, factory).unwrap(),
            RefusalKind::Link,
            "",
        ),
        (
            "a directory that others can read",
            |factory, _| {
                fs::create_dir(factory).unwrap();
                fs::set_permissions(factory, fs::Permissions::from_mode(0o755)).unwrap();
            },
            RefusalKind::Mode,
            "",
        ),
        (
            "a data folder that others can read",
            |factory, _| {
                prepare_directory(factory).unwrap();
                fs::set_permissions(factory.join("data"), fs::Permissions::from_mode(0o755))
                    .unwrap();
            },
            RefusalKind::Mode,
            "data",
        ),
        (
            "a clones folder that is a link",
            |factory, elsewhere| {
                prepare_directory(factory).unwrap();
                fs::remove_dir(factory.join("clones")).unwrap();
                symlink(elsewhere, factory.join("clones")).unwrap();
            },
            RefusalKind::Link,
            "clones",
        ),
        (
            "a logs folder that is a file",
            |factory, _| {
                prepare_directory(factory).unwrap();
                fs::remove_dir(factory.join("logs")).unwrap();
                fs::write(factory.join("logs"), "file").unwrap();
            },
            RefusalKind::NotDirectory,
            "logs",
        ),
    ];
    for (label, prepare, kind, inner) in refusals {
        let root = tempfile::tempdir().unwrap();
        let factory = root.path().join("factory");
        let elsewhere = root.path().join("elsewhere");
        fs::create_dir(&elsewhere).unwrap();
        prepare(&factory, &elsewhere);
        let lock = root.path().join("lock");
        let before = (
            fs::symlink_metadata(&factory)
                .ok()
                .map(|m| m.file_type().is_dir()),
            names(&elsewhere),
            fs::read_dir(&factory).map(|_| names(&factory)).ok(),
        );
        let mut script = Script::new(Host::Unpinned);
        let options = SetupOptions {
            directory: &factory,
            key: None,
            lock: &lock,
            probe: &Gone,
            clock: Arc::new(FixedClock),
        };
        let report = setup(&options, &mut script);
        let after = (
            fs::symlink_metadata(&factory)
                .ok()
                .map(|m| m.file_type().is_dir()),
            names(&elsewhere),
            fs::read_dir(&factory).map(|_| names(&factory)).ok(),
        );
        failures
            .extend(expect_code(&report, ResultCode::InvalidPath).map(|m| format!("{label}: {m}")));
        match &report.stop {
            Some(SetupStop::InvalidPath(refusal)) => {
                let named = if inner.is_empty() {
                    factory.clone()
                } else {
                    factory.join(inner)
                };
                if refusal.kind != kind || refusal.path != named {
                    failures.push(format!("{label}: refused as {refusal:?}"));
                }
            }
            other => failures.push(format!("{label}: stopped as {other:?}")),
        }
        if report.modes_ok != (kind != RefusalKind::Mode) {
            failures.push(format!("{label}: modes_ok is {}", report.modes_ok));
        }
        if before != after {
            failures.push(format!(
                "{label}: something was made: {before:?} then {after:?}"
            ));
        }
        if lock.exists() || report.template_written {
            failures.push(format!("{label}: went on past the refusal"));
        }
    }
    report_failures(failures);
}

/// `check_directory` is `prepare_directory` that makes nothing: the same
/// refusals with the same plain reasons, a folder that is not there refused
/// where `prepare_directory` would make it, and no operating system text in
/// any reason (ruling 10-5).
#[cfg(unix)]
#[test]
fn check_directory_refuses_as_prepare_does_and_makes_nothing() {
    use std::os::unix::fs::{PermissionsExt, symlink};

    let mut failures = Vec::new();
    type Prepare = fn(&Path, &Path);
    let rows: Vec<(&str, Prepare)> = vec![
        ("a file at the directory", |factory, _| {
            fs::write(factory, "file").unwrap();
        }),
        ("a link to a folder", |factory, elsewhere| {
            symlink(elsewhere, factory).unwrap();
        }),
        ("a directory that others can read", |factory, _| {
            fs::create_dir(factory).unwrap();
            fs::set_permissions(factory, fs::Permissions::from_mode(0o755)).unwrap();
        }),
        ("a data folder that others can read", |factory, _| {
            prepare_directory(factory).unwrap();
            fs::set_permissions(factory.join("data"), fs::Permissions::from_mode(0o755)).unwrap();
        }),
        ("a clones folder that is a link", |factory, elsewhere| {
            prepare_directory(factory).unwrap();
            fs::remove_dir(factory.join("clones")).unwrap();
            symlink(elsewhere, factory.join("clones")).unwrap();
        }),
        ("a logs folder that is a file", |factory, _| {
            prepare_directory(factory).unwrap();
            fs::remove_dir(factory.join("logs")).unwrap();
            fs::write(factory.join("logs"), "file").unwrap();
        }),
    ];
    for (label, prepare) in rows {
        let root = tempfile::tempdir().unwrap();
        let factory = root.path().join("factory");
        let elsewhere = root.path().join("elsewhere");
        fs::create_dir(&elsewhere).unwrap();
        prepare(&factory, &elsewhere);
        let before = (
            names(&elsewhere),
            fs::read_dir(&factory).map(|_| names(&factory)).ok(),
        );
        let checked = check_directory(&factory);
        let after = (
            names(&elsewhere),
            fs::read_dir(&factory).map(|_| names(&factory)).ok(),
        );
        if before != after {
            failures.push(format!("{label}: the check made something"));
        }
        if checked.is_ok() || checked != prepare_directory(&factory).map(|_| ()) {
            failures.push(format!("{label}: checked as {checked:?}"));
        }
    }

    // What is not there is refused, not made; what is there and private is
    // fine.
    let root = tempfile::tempdir().unwrap();
    let factory = root.path().join("factory");
    let missing = |path: PathBuf| {
        Err(SetupRefusal {
            path,
            kind: RefusalKind::Missing,
            reason: "is missing; factory setup makes it".to_owned(),
        })
    };
    if check_directory(&factory) != missing(factory.clone()) || factory.exists() {
        failures.push("an absent directory".into());
    }
    prepare_directory(&factory).unwrap();
    if check_directory(&factory) != Ok(()) {
        failures.push("a prepared directory".into());
    }
    fs::remove_dir(factory.join("logs")).unwrap();
    if check_directory(&factory) != missing(factory.join("logs")) || factory.join("logs").exists() {
        failures.push("an absent logs folder".into());
    }

    // A path that cannot be read: its reason says so in words. (A process
    // that may read anything cannot show it.)
    fs::set_permissions(&factory, fs::Permissions::from_mode(0o000)).unwrap();
    let readable = fs::symlink_metadata(factory.join("data")).is_ok();
    let checked = check_directory(&factory);
    fs::set_permissions(&factory, fs::Permissions::from_mode(0o700)).unwrap();
    if !readable {
        match checked {
            Err(SetupRefusal {
                kind: RefusalKind::Io,
                path,
                reason,
            }) => {
                if path != factory.join("data")
                    || reason != "cannot be read: permission denied"
                    || reason.contains("os error")
                {
                    failures.push(format!("the unreadable path: {path:?} {reason:?}"));
                }
            }
            other => failures.push(format!("an unreadable directory: {other:?}")),
        }
    }
    report_failures(failures);
}

#[test]
fn a_missing_clone_is_reported() {
    let mut failures = Vec::new();
    let world = World::new(&[("alpha", URL_X), ("beta", URL_Y)]);
    world.clone("beta", URL_Y);
    let mut script = Script::new(Host::Unpinned);
    let report = world.run(None, &mut script);
    match &report.repositories[..] {
        [alpha, beta] => {
            if alpha.state != RepositoryState::CloneMissing
                || alpha.code != Some(ResultCode::PathNotFound)
            {
                failures.push(format!("alpha: {alpha:?}"));
            }
            let expected = format!(
                "git clone {URL_X} {}",
                world.clone_path("alpha").to_string_lossy()
            );
            if alpha.clone_command.as_deref() != Some(expected.as_str()) {
                failures.push(format!("the command: {:?}", alpha.clone_command));
            }
            // The second goes on to its own checks and registration, and
            // waits for a key.
            if beta.state != RepositoryState::Waiting
                || beta.code != Some(ResultCode::NoSelectedKey)
            {
                failures.push(format!("beta: {beta:?}"));
            }
        }
        other => failures.push(format!("the repositories: {other:?}")),
    }
    failures.extend(expect_code(&report, ResultCode::PathNotFound));
    if world.registered() != 1 {
        failures.push("only beta is registered".into());
    }

    // Arguments are quoted for a POSIX shell unless they hold only letters,
    // digits and `@%_+=:,./-`.
    let quoting = [
        (
            URL_X,
            "/tmp/f/clones/a",
            format!("git clone {URL_X} /tmp/f/clones/a"),
        ),
        (
            "git@host:org/it's.git",
            "/tmp/my factory/clones/a",
            "git clone 'git@host:org/it'\\''s.git' '/tmp/my factory/clones/a'".to_owned(),
        ),
        (
            "ssh://h/x$(y).git",
            "/a;b",
            "git clone 'ssh://h/x$(y).git' '/a;b'".to_owned(),
        ),
    ];
    for (url, path, expected) in quoting {
        let command = clone_command(url, Path::new(path));
        if command != expected {
            failures.push(format!("quoting {url:?} {path:?}: {command}"));
        }
    }
    report_failures(failures);
}

type Damage = Box<dyn Fn(&World, &Path) -> PathBuf>;

fn local_config(clone: &Path, key: &str, value: &str) {
    Repository::open(clone)
        .unwrap()
        .config()
        .unwrap()
        .set_str(key, value)
        .unwrap();
}

/// The clone's own configuration file: what a refusal must leave as it is.
fn config_of(clone: &Path) -> PathBuf {
    clone.join(".git").join("config")
}

#[cfg(unix)]
#[test]
fn the_clone_checks() {
    use std::os::unix::fs::symlink;

    let rows: Vec<(&str, Damage, ResultCode)> = vec![
        (
            "a non-empty shallow file",
            Box::new(|world, clone| {
                fs::write(clone.join(".git/shallow"), format!("{}\n", world.initial)).unwrap();
                config_of(clone)
            }),
            ResultCode::InvalidPath,
        ),
        (
            "grafts",
            Box::new(|world, clone| {
                fs::create_dir_all(clone.join(".git/info")).unwrap();
                fs::write(
                    clone.join(".git/info/grafts"),
                    format!("{}\n", world.initial),
                )
                .unwrap();
                config_of(clone)
            }),
            ResultCode::InvalidPath,
        ),
        (
            "alternates",
            Box::new(|_, clone| {
                fs::create_dir_all(clone.join(".git/objects/info")).unwrap();
                fs::write(clone.join(".git/objects/info/alternates"), "/nowhere\n").unwrap();
                config_of(clone)
            }),
            ResultCode::InvalidPath,
        ),
        (
            "a commit-graph file",
            Box::new(|_, clone| {
                fs::create_dir_all(clone.join(".git/objects/info")).unwrap();
                fs::write(clone.join(".git/objects/info/commit-graph"), "x").unwrap();
                config_of(clone)
            }),
            ResultCode::InvalidPath,
        ),
        (
            "a partial clone",
            Box::new(|_, clone| {
                local_config(clone, "extensions.partialclone", "origin");
                config_of(clone)
            }),
            ResultCode::InvalidPath,
        ),
        (
            "a promisor remote",
            Box::new(|_, clone| {
                local_config(clone, "remote.origin.promisor", "true");
                config_of(clone)
            }),
            ResultCode::InvalidPath,
        ),
        (
            "a commondir file naming another Git directory",
            Box::new(|world, clone| {
                let other = world.root.path().join("other");
                RepoBuilder::new()
                    .clone(
                        world.root.path().join("upstream.git").to_str().unwrap(),
                        &other,
                    )
                    .unwrap();
                fs::write(
                    clone.join(".git/commondir"),
                    format!("{}\n", other.join(".git").display()),
                )
                .unwrap();
                config_of(clone)
            }),
            ResultCode::InvalidPath,
        ),
        (
            "a .git file pointing elsewhere",
            Box::new(|world, clone| {
                let moved = world.root.path().join("moved-git");
                fs::rename(clone.join(".git"), &moved).unwrap();
                fs::write(clone.join(".git"), format!("gitdir: {}\n", moved.display())).unwrap();
                moved.join("config")
            }),
            ResultCode::InvalidPath,
        ),
        (
            "a linked worktree",
            Box::new(|world, clone| {
                let other = world.root.path().join("other");
                RepoBuilder::new()
                    .clone(
                        world.root.path().join("upstream.git").to_str().unwrap(),
                        &other,
                    )
                    .unwrap();
                fs::remove_dir_all(clone).unwrap();
                Repository::open(&other)
                    .unwrap()
                    .worktree("linked", clone, None)
                    .unwrap();
                other.join(".git/config")
            }),
            ResultCode::InvalidPath,
        ),
        (
            "a clone of another URL",
            Box::new(|_, clone| {
                Repository::open(clone)
                    .unwrap()
                    .remote_set_url("origin", URL_Y)
                    .unwrap();
                config_of(clone)
            }),
            ResultCode::InvalidRemote,
        ),
        (
            "a pushurl of another URL",
            Box::new(|_, clone| {
                Repository::open(clone)
                    .unwrap()
                    .remote_set_pushurl("origin", Some(URL_Y))
                    .unwrap();
                config_of(clone)
            }),
            ResultCode::InvalidRemote,
        ),
        (
            "an insteadOf that rewrites another URL to the factory's",
            Box::new(|_, clone| {
                Repository::open(clone)
                    .unwrap()
                    .remote_set_url("origin", URL_Y)
                    .unwrap();
                local_config(clone, &format!("url.{URL_X}.insteadof"), URL_Y);
                config_of(clone)
            }),
            ResultCode::InvalidRemote,
        ),
        (
            "an insteadOf that rewrites the factory's URL to an equal spelling",
            Box::new(|_, clone| {
                local_config(clone, "url.git@example.invalid:x.git.insteadof", URL_X);
                config_of(clone)
            }),
            ResultCode::InvalidRemote,
        ),
        (
            "a pushInsteadOf",
            Box::new(|_, clone| {
                local_config(clone, &format!("url.{URL_Y}.pushinsteadof"), URL_X);
                config_of(clone)
            }),
            ResultCode::InvalidRemote,
        ),
        (
            "a link at the clone",
            Box::new(|world, clone| {
                let real = world.root.path().join("real-clone");
                fs::rename(clone, &real).unwrap();
                symlink(&real, clone).unwrap();
                config_of(&real)
            }),
            ResultCode::InvalidPath,
        ),
        (
            "a clone on another branch",
            Box::new(|_, clone| {
                let repository = Repository::open(clone).unwrap();
                let head = repository.head().unwrap().peel_to_commit().unwrap();
                repository.branch("topic", &head, false).unwrap();
                repository.set_head("refs/heads/topic").unwrap();
                config_of(clone)
            }),
            ResultCode::WrongBranch,
        ),
        (
            "an untracked file",
            Box::new(|_, clone| {
                fs::write(clone.join("scratch.txt"), "x\n").unwrap();
                config_of(clone)
            }),
            ResultCode::WorktreeNotClean,
        ),
        (
            "no Manyhands configuration",
            Box::new(|_, clone| {
                fs::remove_file(clone.join(".manyhands/config.toml")).unwrap();
                config_of(clone)
            }),
            ResultCode::InvalidConfiguration,
        ),
    ];

    let mut failures = Vec::new();
    for (label, damage, code) in rows {
        let world = World::new(&[("alpha", URL_X)]);
        let clone = world.clone("alpha", URL_X);
        let watched = damage(&world, &clone);
        let before = fs::read(&watched).unwrap();
        let mut script = Script::new(Host::Unpinned);
        let key = world.key();
        let report = world.run(Some(&key), &mut script);
        let state = report.repositories.first().map(|row| (row.state, row.code));
        if state != Some((RepositoryState::Refused, Some(code))) {
            failures.push(format!("{label}: {state:?}, expected refused {code:?}"));
        }
        failures.extend(expect_code(&report, code).map(|m| format!("{label}: {m}")));
        if fs::read(&watched).unwrap() != before {
            failures.push(format!("{label}: the clone's configuration changed"));
        }
        if world.registered() != 0
            || !world
                .service()
                .list_repositories()
                .unwrap()
                .items
                .is_empty()
        {
            failures.push(format!("{label}: something was registered"));
        }
        if !script.log.is_empty() {
            failures.push(format!("{label}: steps were taken: {:?}", script.log));
        }
    }
    report_failures(failures);
}

fn local_value(clone: &Path, key: &str) -> Option<String> {
    let repository = Repository::open(clone).unwrap();
    let local = repository
        .config()
        .unwrap()
        .open_level(git2::ConfigLevel::Local)
        .unwrap();
    local.get_string(key).ok()
}

/// The store is the file Cycle 04's `factory approve` writes, `store.sqlite3`
/// in the factory directory itself, and never part of `data/` (the RFC's
/// layout): setup makes that file, the one `factory approve` opens holds the
/// repository setup recorded, and nothing of the store is in `data/`.
#[test]
fn a_clone_named_by_path_is_adopted_where_it_is() {
    let world = World::new(&[]);
    let elsewhere = world.root.path().join("checkout");
    let upstream = world.root.path().join("upstream.git");
    RepoBuilder::new()
        .clone(upstream.to_str().unwrap(), &elsewhere)
        .unwrap()
        .remote_set_url("origin", URL_X)
        .unwrap();
    fs::write(
        world.factory().join("factory.toml"),
        format!(
            "operator = \"{OPERATOR}\"\n\n[[repository]]\nname = \"alpha\"\nurl = \"{URL_X}\"\npath = \"{}\"\n",
            elsewhere.display()
        ),
    )
    .unwrap();
    // Nothing is in `clones/`, and the path's clone is registered as it is.
    let key = world.key();
    let mut script = Script::new(Host::Unpinned);
    script.lock = Some(world.lock());
    let report = world.run(Some(&key), &mut script);
    assert_eq!(report.repositories.len(), 1, "{report:?}");
    assert_eq!(
        report.repositories[0].state,
        RepositoryState::Ready,
        "{report:?}"
    );
    assert!(!world.clone_path("alpha").exists());
    assert_eq!(world.service().list_repositories().unwrap().items.len(), 1);

    // A link at the path is refused, as one in `clones/` is.
    let link = world.root.path().join("link");
    std::os::unix::fs::symlink(&elsewhere, &link).unwrap();
    let config = fs::read_to_string(world.factory().join("factory.toml")).unwrap();
    fs::write(
        world.factory().join("factory.toml"),
        config.replace(
            &elsewhere.display().to_string(),
            &link.display().to_string(),
        ),
    )
    .unwrap();
    let report = world.run(Some(&key), &mut Script::new(Host::Unpinned));
    assert_eq!(
        report.repositories[0].state,
        RepositoryState::Refused,
        "{report:?}"
    );
}

#[test]
fn setup_keeps_the_store_in_the_factory_directory() {
    let mut failures = Vec::new();
    let world = World::new(&[("alpha", URL_X)]);
    world.clone("alpha", URL_X);
    let key = world.key();
    let mut script = Script::new(Host::Unpinned);
    script.lock = Some(world.lock());
    let report = world.run(Some(&key), &mut script);
    failures.extend(expect_code(&report, ResultCode::Ok));
    if !world.factory().join("store.sqlite3").is_file() {
        failures.push("no store in the factory directory".into());
    }
    if names(&world.data())
        .iter()
        .any(|name| name.starts_with("store.sqlite3"))
    {
        failures.push("a store in data/".into());
    }
    // Opened as `factory approve` opens it.
    match FactoryStore::open_or_create(&world.factory()) {
        Ok(store) => {
            let recorded =
                RepositoryUrl::parse(URL_X).and_then(|url| store.repository(&url).ok().flatten());
            if recorded.is_none_or(|record| record.set_up_at.is_none()) {
                failures.push("the approvals' store lacks the set-up repository".into());
            }
        }
        Err(error) => failures.push(format!("the store: {error:?}")),
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn adoption_registers_and_records() {
    let mut failures = Vec::new();
    let world = World::new(&[("alpha", URL_X)]);
    let clone = world.clone("alpha", URL_X);
    let key = world.key();

    let mut script = Script::new(Host::Unpinned);
    script.lock = Some(world.lock());
    let report = world.run(Some(&key), &mut script);
    failures.extend(expect_code(&report, ResultCode::Ok));
    if report.repositories.len() != 1 || report.repositories[0].state != RepositoryState::Ready {
        failures.push(format!("the repository: {report:?}"));
    }

    // The key is imported once and selected.
    let keys: Vec<SharedKeyRegistration> = world.service().list_shared_keys().unwrap();
    match &keys[..] {
        [one] if one.selected && one.label == "manyhands-factory" => {
            if report.key != Some(one.id) {
                failures.push("the report names another key".into());
            }
        }
        other => failures.push(format!("the keys: {other:?}")),
    }

    // The clone is registered, with the factory's identity and settings.
    if world.service().list_repositories().unwrap().items.len() != 1 {
        failures.push("the clone is not registered".into());
    }
    for (name, value) in [
        ("user.name", "Manyhands Factory"),
        ("user.email", "noreply@manyhands.invalid"),
        ("gc.auto", "0"),
        ("maintenance.auto", "false"),
        ("gc.writecommitgraph", "false"),
        ("fetch.writecommitgraph", "false"),
    ] {
        let held = local_value(&clone, name);
        if held.as_deref() != Some(value) {
            failures.push(format!("{name} is {held:?}"));
        }
    }

    // Tracking refs the poll does not keep are deleted.
    let repository = Repository::open(&clone).unwrap();
    if repository
        .find_reference("refs/remotes/origin/feature")
        .is_ok()
    {
        failures.push("origin/feature was kept".into());
    }
    if repository
        .find_reference("refs/remotes/origin/main")
        .is_err()
    {
        failures.push("origin/main was deleted".into());
    }

    // The host was approved once, the CI rule asked once, the poll made once.
    let expected_log = ["observe", "consent_host", "approve", "consent_ci", "poll"];
    if script.log != expected_log {
        failures.push(format!("the steps: {:?}", script.log));
    }

    // The store holds the confirmation, what was published, and the baseline.
    let sequence = world
        .store()
        .map_or(0, |store| store.current_sequence().unwrap());
    match world.record(URL_X) {
        Some(record) => {
            if record.ci_confirmed_by.as_deref() != Some(OPERATOR)
                || record.ci_confirmed_at.is_none()
            {
                failures.push(format!("the confirmation: {record:?}"));
            }
            if record.set_up_at.is_none()
                || record.baseline != Some(sequence)
                || record.baseline == Some(0)
                || record.name != "alpha"
            {
                failures.push(format!("the set-up record: {record:?}"));
            }
        }
        None => failures.push("the repository is not recorded".into()),
    }
    let installed = script.installed.unwrap_or(world.initial);
    if script.installed.is_none()
        || !world.seen(URL_X, installed)
        || !world.seen(URL_X, world.initial)
    {
        failures.push("the published commits are not recorded as seen".into());
    }
    if script.lock_held_in_poll != Some(true) {
        failures.push(format!(
            "the lock during the poll: {:?}",
            script.lock_held_in_poll
        ));
    }
    if FactoryLock::acquire(&world.lock()).is_err() {
        failures.push("the lock is still held after setup".into());
    }

    // A second run asks nothing, approves nothing, does not look at the
    // working tree, prunes again, and answers the same.
    fs::write(clone.join("scratch.txt"), "work in progress\n").unwrap();
    repository
        .reference("refs/remotes/origin/feature", world.initial, true, "again")
        .unwrap();
    let baseline = world.record(URL_X).and_then(|record| record.baseline);
    let mut again = Script::new(Host::Pinned);
    let second = world.run(Some(&key), &mut again);
    failures.extend(expect_code(&second, ResultCode::Ok));
    if again.log != ["observe"] {
        failures.push(format!("the second run took steps: {:?}", again.log));
    }
    if repository
        .find_reference("refs/remotes/origin/feature")
        .is_ok()
    {
        failures.push("the second run kept origin/feature".into());
    }
    if second.key != report.key || second.repositories != report.repositories {
        failures.push(format!("the second answer differs: {second:?}"));
    }
    if world.record(URL_X).and_then(|record| record.baseline) != baseline {
        failures.push("the second run moved the baseline".into());
    }
    report_failures(failures);
}

/// A setup killed during its first poll leaves its request pending in the
/// store (decision 16): the next setup sends it again under its own ID
/// before the fresh poll, which goes under a new ID, and each is recorded
/// before it goes and cleared once it is answered, whatever the answer.
#[test]
fn setup_resends_a_pending_poll_before_its_own() {
    let mut failures = Vec::new();
    let world = World::new(&[("alpha", URL_X)]);
    world.clone("alpha", URL_X);
    let key = world.key();
    let source = RepositoryUrl::parse(URL_X).unwrap();
    let left = RequestId::new();
    FactoryStore::open_or_create(&world.factory())
        .unwrap()
        .begin_poll(
            &source,
            left,
            OffsetDateTime::from_unix_timestamp(NOW - 60).unwrap(),
        )
        .unwrap();

    // The killed run's poll is still busy when it is sent again; the fresh
    // poll answers `ok`.
    let mut script = Script::new(Host::Unpinned);
    script.factory = Some(world.factory());
    script.first_poll = Some(ResultCode::Busy);
    let report = world.run(Some(&key), &mut script);
    failures.extend(expect_code(&report, ResultCode::Ok));
    match &script.requests[..] {
        [resent, fresh] => {
            if *resent != left {
                failures.push(format!("the first poll went under {resent}, not {left}"));
            }
            if *fresh == left {
                failures.push("the fresh poll reused the recorded ID".into());
            }
            if script.pending_in_poll != [vec![left], vec![*fresh]] {
                failures.push(format!(
                    "pending at each poll: {:?}",
                    script.pending_in_poll
                ));
            }
        }
        other => failures.push(format!("the polls: {other:?}")),
    }
    if !world.store().unwrap().pending_polls().unwrap().is_empty() {
        failures.push("a pending poll is left after both were answered".into());
    }

    // A fresh poll that does not succeed is cleared too, and answered.
    let world = World::new(&[("alpha", URL_X)]);
    world.clone("alpha", URL_X);
    let key = world.key();
    let mut script = Script::new(Host::Unpinned);
    script.factory = Some(world.factory());
    script.poll = ResultCode::Busy;
    let report = world.run(Some(&key), &mut script);
    failures.extend(expect_code(&report, ResultCode::Busy));
    if script.requests.len() != 1 || script.pending_in_poll != [vec![script.requests[0]]] {
        failures.push(format!("the polls: {:?}", script.pending_in_poll));
    }
    if !world.store().unwrap().pending_polls().unwrap().is_empty() {
        failures.push("a refused poll is still pending".into());
    }
    report_failures(failures);
}

/// After the first Ctrl-C setup asks nothing more (R-21): a repository it has
/// not reached is waiting with `cancelled`, and no consent is asked before or
/// between the steps of the one it is in.
#[test]
fn setup_stops_asking_once_cancelled() {
    let mut failures = Vec::new();

    // The first repository is adopted; the person stops before the second,
    // which is neither observed nor asked.
    let world = World::new(&[("alpha", URL_X), ("beta", URL_Y)]);
    world.clone("alpha", URL_X);
    world.clone("beta", URL_Y);
    let key = world.key();
    let mut script = Script::new(Host::Unpinned);
    script.cancel_after = Some("poll");
    let report = world.run(Some(&key), &mut script);
    let states: Vec<_> = report
        .repositories
        .iter()
        .map(|row| (row.state, row.code))
        .collect();
    if states
        != [
            (RepositoryState::Ready, None),
            (RepositoryState::Waiting, Some(ResultCode::Cancelled)),
        ]
    {
        failures.push(format!("the repositories: {states:?}"));
    }
    failures.extend(expect_code(&report, ResultCode::Cancelled));
    let alpha = ["observe", "consent_host", "approve", "consent_ci", "poll"];
    if script.log != alpha {
        failures.push(format!(
            "the steps with the second repository: {:?}",
            script.log
        ));
    }
    if world
        .record(URL_Y)
        .is_some_and(|record| record.set_up_at.is_some())
    {
        failures.push("the second repository was set up".into());
    }

    // The person stops after the host is observed: neither consent is asked,
    // and nothing is pinned or confirmed.
    for (stop, expected) in [
        ("observe", vec!["observe"]),
        ("approve", vec!["observe", "consent_host", "approve"]),
    ] {
        let world = World::new(&[("alpha", URL_X)]);
        world.clone("alpha", URL_X);
        let key = world.key();
        let mut script = Script::new(Host::Unpinned);
        script.cancel_after = Some(stop);
        let report = world.run(Some(&key), &mut script);
        failures.extend(expect_code(&report, ResultCode::Cancelled));
        if script.log != expected {
            failures.push(format!("after {stop}: {:?}", script.log));
        }
        if world
            .record(URL_X)
            .is_some_and(|record| record.ci_confirmed_at.is_some())
        {
            failures.push(format!("after {stop}: the CI rule was confirmed"));
        }
    }
    report_failures(failures);
}

/// A repository already set up has its host checked again, as a new one's is
/// (Cycle 06c, K-14 item 2, R-30): an unpinned host asks for consent, a host
/// that presents another key is refused with the command that replaces the
/// pin in the factory's data, and setup never replaces a pin itself.
#[test]
fn setup_checks_the_host_of_a_set_up_repository() {
    let mut failures = Vec::new();
    let steps_of = |script: &Script| script.log.clone();
    let world = World::new(&[("alpha", URL_X)]);
    world.clone("alpha", URL_X);
    let key = world.key();
    let first = world.run(Some(&key), &mut Script::new(Host::Unpinned));
    failures.extend(expect_code(&first, ResultCode::Ok));
    if world
        .record(URL_X)
        .is_none_or(|record| record.set_up_at.is_none())
    {
        failures.push("the first run did not set the repository up".into());
    }

    // A pin that was removed since asks for consent, and pins the host.
    let mut script = Script::new(Host::Unpinned);
    let report = world.run(Some(&key), &mut script);
    failures.extend(expect_code(&report, ResultCode::Ok));
    if steps_of(&script) != ["observe", "consent_host", "approve"] {
        failures.push(format!("an unpinned host: {:?}", steps_of(&script)));
    }
    if script.pinned.is_none() {
        failures.push("an approved host was not pinned".into());
    }

    // The consent is refused, or cannot be asked: the repository waits.
    for consent in [Consent::No, Consent::Unavailable] {
        let mut script = Script::new(Host::Unpinned);
        script.consent_host = consent;
        let report = world.run(Some(&key), &mut script);
        failures.extend(expect_code(&report, ResultCode::HostApprovalRequired));
        if steps_of(&script) != ["observe", "consent_host"] {
            failures.push(format!("a refused consent: {:?}", steps_of(&script)));
        }
        if report.repositories[0].state != RepositoryState::Waiting {
            failures.push("a refused consent did not leave the repository waiting".into());
        }
    }

    // Ctrl-C before the consent asks nothing.
    let mut script = Script::new(Host::Unpinned);
    script.cancel_after = Some("observe");
    let report = world.run(Some(&key), &mut script);
    failures.extend(expect_code(&report, ResultCode::Cancelled));
    if steps_of(&script) != ["observe"] {
        failures.push(format!(
            "a stop before the consent: {:?}",
            steps_of(&script)
        ));
    }

    // Control: a host pinned to the key it presents asks nothing.
    let mut script = Script::new(Host::Pinned);
    let report = world.run(Some(&key), &mut script);
    failures.extend(expect_code(&report, ResultCode::Ok));
    if steps_of(&script) != ["observe"] {
        failures.push(format!("a pinned host: {:?}", steps_of(&script)));
    }

    // Another key than the pin: refused, naming the command that replaces
    // the pin in the factory's data; nothing is approved or pinned.
    let mut script = Script::new(Host::PinnedOther);
    let report = world.run(Some(&key), &mut script);
    failures.extend(expect_code(&report, ResultCode::HostReplacementRequired));
    let row = &report.repositories[0];
    if row.state != RepositoryState::Refused {
        failures.push(format!("another key: the row is {:?}", row.state));
    }
    let reason = row.reason.clone().unwrap_or_default();
    for wanted in [
        "setup never replaces a pin".to_owned(),
        " manyhands-cli host replace --repo ".to_owned(),
        format!("MANYHANDS_DATA_DIR={}", world.data().display()),
        world.clone_path("alpha").display().to_string(),
    ] {
        if !reason.contains(&wanted) {
            failures.push(format!("the reason lacks {wanted:?}: {reason}"));
        }
    }
    if reason.contains('\n') {
        failures.push(format!("the reason is not one line: {reason}"));
    }
    if steps_of(&script) != ["observe"] || script.pinned.is_some() {
        failures.push(format!(
            "another key: {:?}, pinned {:?}",
            steps_of(&script),
            script.pinned
        ));
    }
    report_failures(failures);
}

/// A poll a killed setup left is not sent again once the person has asked to
/// stop: setup stops before the resend, with the poll's row kept for the next
/// run (Cycle 06c, K-14 item 5).
#[test]
fn setup_stops_before_resending_a_recorded_poll() {
    let mut failures = Vec::new();
    let world = World::new(&[("alpha", URL_X)]);
    world.clone("alpha", URL_X);
    let key = world.key();
    let source = RepositoryUrl::parse(URL_X).unwrap();
    let left = RequestId::new();
    FactoryStore::open_or_create(&world.factory())
        .unwrap()
        .begin_poll(
            &source,
            left,
            OffsetDateTime::from_unix_timestamp(NOW - 60).unwrap(),
        )
        .unwrap();

    // The stop comes after the CI rule's consent, which is the last step
    // before the baseline.
    let mut script = Script::new(Host::Unpinned);
    script.cancel_after = Some("consent_ci");
    let report = world.run(Some(&key), &mut script);
    failures.extend(expect_code(&report, ResultCode::Cancelled));
    if script.log != ["observe", "consent_host", "approve", "consent_ci"] {
        failures.push(format!("the steps: {:?}", script.log));
    }
    if !script.requests.is_empty() {
        failures.push(format!("a poll was sent: {:?}", script.requests));
    }
    let kept: Vec<RequestId> = world
        .store()
        .unwrap()
        .pending_polls()
        .unwrap()
        .into_iter()
        .map(|row| row.1)
        .collect();
    if kept != [left] {
        failures.push(format!("the rows kept: {kept:?}"));
    }
    if world
        .record(URL_X)
        .is_some_and(|record| record.set_up_at.is_some())
    {
        failures.push("the repository was set up".into());
    }

    // The next run sends the kept poll under its own request, then its own.
    let mut script = Script::new(Host::Unpinned);
    let report = world.run(Some(&key), &mut script);
    failures.extend(expect_code(&report, ResultCode::Ok));
    if script.requests.len() != 2 || script.requests[0] != left {
        failures.push(format!("the next run's polls: {:?}", script.requests));
    }
    report_failures(failures);
}

struct Wait {
    label: &'static str,
    key: bool,
    host: Host,
    consent_host: Consent,
    consent_ci: Consent,
    poll: ResultCode,
    approve: Result<(), ResultCode>,
    state: RepositoryState,
    code: ResultCode,
    log: &'static [&'static str],
    /// The host is pinned to the presented key afterwards.
    approved: bool,
    ci: bool,
    set_up: bool,
}

#[test]
fn consents_and_keys_wait() {
    use Consent::{No, Unavailable, Yes};
    use RepositoryState::{Ready, Refused, Waiting};

    let base = |label| Wait {
        label,
        key: true,
        host: Host::Unpinned,
        consent_host: Yes,
        consent_ci: Yes,
        poll: ResultCode::Ok,
        approve: Ok(()),
        state: Waiting,
        code: ResultCode::Ok,
        log: &[],
        approved: false,
        ci: false,
        set_up: false,
    };
    let rows = [
        Wait {
            key: false,
            code: ResultCode::NoSelectedKey,
            ..base("no key")
        },
        Wait {
            consent_host: Unavailable,
            code: ResultCode::HostApprovalRequired,
            log: &["observe", "consent_host"],
            ..base("no terminal for the host")
        },
        Wait {
            consent_host: No,
            code: ResultCode::HostApprovalRequired,
            log: &["observe", "consent_host"],
            ..base("the host refused")
        },
        Wait {
            host: Host::Pinned,
            state: Ready,
            code: ResultCode::Ok,
            log: &["observe", "consent_ci", "poll"],
            ci: true,
            set_up: true,
            ..base("a host pinned to the presented key")
        },
        Wait {
            host: Host::PinnedOther,
            state: Refused,
            code: ResultCode::HostReplacementRequired,
            log: &["observe"],
            ..base("a host pinned to another key")
        },
        Wait {
            approve: Err(ResultCode::HostReplacementRequired),
            state: Refused,
            code: ResultCode::HostReplacementRequired,
            log: &["observe", "consent_host", "approve"],
            ..base("the host is pinned to another key before the approval")
        },
        Wait {
            consent_ci: Unavailable,
            code: ResultCode::ConfirmationRequired,
            log: &["observe", "consent_host", "approve", "consent_ci"],
            approved: true,
            ..base("no terminal for the CI rule")
        },
        Wait {
            consent_ci: No,
            code: ResultCode::ConfirmationRequired,
            log: &["observe", "consent_host", "approve", "consent_ci"],
            approved: true,
            ..base("the CI rule refused")
        },
        Wait {
            host: Host::Fails(ResultCode::TransportUnavailable),
            code: ResultCode::TransportUnavailable,
            log: &["observe"],
            ..base("the observation fails")
        },
        Wait {
            poll: ResultCode::UnlockRequired,
            code: ResultCode::UnlockRequired,
            log: &["observe", "consent_host", "approve", "consent_ci", "poll"],
            approved: true,
            ci: true,
            ..base("the baseline poll needs the key unlocked")
        },
    ];

    let mut failures = Vec::new();
    for row in rows {
        let label = row.label;
        let world = World::new(&[("alpha", URL_X)]);
        world.clone("alpha", URL_X);
        let key = world.key();
        let mut script = Script::new(row.host.clone());
        script.consent_host = row.consent_host;
        script.consent_ci = row.consent_ci;
        script.poll = row.poll;
        script.approve = row.approve;
        let report = world.run(row.key.then_some(key.as_path()), &mut script);
        let got = report.repositories.first().map(|r| (r.state, r.code));
        let want_code = (row.code != ResultCode::Ok).then_some(row.code);
        if got != Some((row.state, want_code)) {
            failures.push(format!("{label}: {got:?}"));
        }
        failures.extend(expect_code(&report, row.code).map(|m| format!("{label}: {m}")));
        if script.log != row.log {
            failures.push(format!("{label}: the steps {:?}", script.log));
        }
        if script.pinned.is_some() != row.approved {
            failures.push(format!("{label}: pinned is {:?}", script.pinned));
        }
        // The repository is registered once it passed its checks, even when
        // it waits.
        let record = world.record(URL_X);
        match record {
            Some(record) => {
                if record.ci_confirmed_at.is_some() != row.ci {
                    failures.push(format!(
                        "{label}: confirmation {:?}",
                        record.ci_confirmed_at
                    ));
                }
                if record.set_up_at.is_some() != row.set_up {
                    failures.push(format!("{label}: set up {:?}", record.set_up_at));
                }
            }
            None => failures.push(format!("{label}: not registered")),
        }
        if !row.set_up && world.seen(URL_X, world.initial) {
            failures.push(format!("{label}: something was recorded as seen"));
        }
        let reason = report
            .repositories
            .first()
            .and_then(|repository| repository.reason.clone());
        if label == "no terminal for the CI rule"
            && !reason
                .as_deref()
                .is_some_and(|reason| reason.contains("factory setup"))
        {
            failures.push(format!("{label}: the reason is {reason:?}"));
        }
    }
    report_failures(failures);
}

#[cfg(unix)]
#[test]
fn setup_refuses_while_a_dispatcher_runs() {
    let mut failures = Vec::new();
    let at = OffsetDateTime::from_unix_timestamp(NOW).unwrap();

    // `running` reads the store's record and the probe.
    {
        let directory = tempfile::tempdir().unwrap();
        let store = FactoryStore::open_or_create(directory.path()).unwrap();
        if running(&store, &Alive) {
            failures.push("running with no record".into());
        }
        store.dispatcher_started(4242, at).unwrap();
        if !running(&store, &Alive) || running(&store, &Gone) {
            failures.push("running does not follow the probe".into());
        }
        store.dispatcher_stopped(at, "stopped").unwrap();
        if running(&store, &Alive) {
            failures.push("running after a stop".into());
        }
    }

    // A lock that is held.
    {
        let world = World::new(&[("alpha", URL_X)]);
        world.clone("alpha", URL_X);
        let held = FactoryLock::acquire(&world.lock()).unwrap();
        let mut script = Script::new(Host::Unpinned);
        let key = world.key();
        let report = world.run(Some(&key), &mut script);
        if report.code() != ResultCode::FactoryRunning
            || !matches!(report.stop, Some(SetupStop::FactoryRunning))
        {
            failures.push(format!("a held lock: {:?}", report.code()));
        }
        if !names(&world.data()).is_empty() || !script.log.is_empty() {
            failures.push("a held lock: something was done".into());
        }
        if has_store(&world.factory()) {
            failures.push("a held lock: the store was created".into());
        }
        drop(held);
    }

    // A dispatcher that the store shows alive, and not one that is gone or
    // stopped.
    for (label, probe, stopped, refused) in [
        ("alive", &Alive as &dyn ProcessProbe, false, true),
        ("gone", &Gone, false, false),
        ("stopped", &Alive, true, false),
    ] {
        let world = World::new(&[("alpha", URL_X)]);
        world.clone("alpha", URL_X);
        {
            let store = FactoryStore::open_or_create(&world.factory()).unwrap();
            store.dispatcher_started(4242, at).unwrap();
            if stopped {
                store.dispatcher_stopped(at, "stopped").unwrap();
            }
        }
        let mut script = Script::new(Host::Unpinned);
        let lock = world.lock();
        let options = world.options(None, &lock, probe);
        let report = setup(&options, &mut script);
        let answered = report.code() == ResultCode::FactoryRunning;
        if answered != refused {
            failures.push(format!("{label}: answered {:?}", report.code()));
        }
        let registered = world.registered() != 0;
        if refused && registered {
            failures.push(format!("{label}: something was registered"));
        }
        if !refused && !registered {
            failures.push(format!("{label}: setup did not go on"));
        }
    }
    report_failures(failures);
}

/// What setup publishes as a reason is a sentence, not the backend's `Debug`
/// text: a lock that is no regular file says so in words, and a history
/// problem is described, never printed as its variant (ruling 10-3).
#[test]
fn reasons_are_plain_words() {
    use super::history::HistoryProblem;
    let world = World::new(&[("alpha", URL_X)]);
    let lock = world.root.path().join("fifo");
    assert!(
        std::process::Command::new("mkfifo")
            .arg(&lock)
            .status()
            .unwrap()
            .success()
    );
    let report = world.run_with_lock(&lock);
    match &report.stop {
        Some(SetupStop::InvalidPath(refusal)) => assert_eq!(
            refusal.reason,
            "cannot be used as the lock: it is not a regular file"
        ),
        other => panic!("stopped as {other:?}"),
    }

    // A clone's configuration that is not TOML: the reason says where, in one
    // line, with none of the parser's snippet of the file or its caret.
    let broken = World::new(&[("alpha", URL_X)]);
    let clone = broken.clone("alpha", URL_X);
    fs::write(
        clone.join(".manyhands/config.toml"),
        "format_version = = 1\nsecret_value = \"kept private\"\n",
    )
    .unwrap();
    let key = broken.key();
    let report = broken.run(Some(&key), &mut Script::new(Host::Unpinned));
    let row = &report.repositories[0];
    assert_eq!(
        (row.state, row.code),
        (
            RepositoryState::Refused,
            Some(ResultCode::InvalidConfiguration)
        )
    );
    let reason = row.reason.as_deref().unwrap();
    assert!(
        reason.contains("TOML parse error at line 1, column 18"),
        "{reason}"
    );
    for forbidden in ["\n", "secret_value", "kept private", "|", "^"] {
        assert!(!reason.contains(forbidden), "{forbidden:?}: {reason}");
    }

    let oid = Oid::from_str("0123456789abcdef0123456789abcdef01234567").unwrap();
    assert_eq!(HistoryProblem::Shallow.describe(), "the clone is shallow");
    for problem in [
        HistoryProblem::Grafts,
        HistoryProblem::Shallow,
        HistoryProblem::ReplaceRefs,
        HistoryProblem::Alternates,
        HistoryProblem::CommitGraph,
        HistoryProblem::MissingObject(oid),
        HistoryProblem::WrongObjectType(oid),
        HistoryProblem::MalformedTree(oid),
        HistoryProblem::GitDirectory(oid),
        HistoryProblem::TooLarge(Some(oid)),
        HistoryProblem::TooLarge(None),
        HistoryProblem::TicketUnreadable,
        HistoryProblem::NoMergeBase(oid, oid),
        HistoryProblem::SeveralMergeBases(oid, oid),
    ] {
        let words = problem.describe();
        assert!(
            !words.contains(&format!("{problem:?}")) && !words.contains("::"),
            "{words}"
        );
    }

    // What the backends say is cut to words: git's message without its class
    // and code, an I/O error as its kind, a store failure as a phrase, and an
    // unreadable history without either suffix (ruling 10-5).
    let plain = |words: &str| {
        for forbidden in ["class=", "code=", "os error", "Io(", "Sqlite(", "Kind"] {
            assert!(!words.contains(forbidden), "{forbidden}: {words}");
        }
    };
    let git = Repository::open(world.root.path().join("nowhere"))
        .err()
        .unwrap();
    assert!(
        git.to_string().contains("class="),
        "the fixture has a suffix"
    );
    let io = fs::read(world.root.path().join("nowhere")).unwrap_err();
    assert!(
        io.to_string().contains("os error"),
        "the fixture has a code"
    );
    let words = super::setup::git_words(&git);
    assert!(words.starts_with("git: "), "{words}");
    plain(&words);
    let words = super::setup::io_words(&io);
    assert_eq!(words, "entity not found");
    plain(&words);
    plain(&HistoryProblem::Unreadable(git.to_string()).describe());
    plain(&HistoryProblem::Unreadable(io.to_string()).describe());
    let store =
        super::FactoryStoreError::Io(fs::read(world.root.path().join("nowhere")).unwrap_err());
    plain(store.describe());
    plain(&super::ObserveError::Git(git).describe());
    plain(&super::ObserveError::Store(store).describe());
}

/// A platform with no factory lock stops setup as `platform_unsupported`, as
/// `factory run` does (decision 15, R-15); every other lock error still names
/// the lock's path as an invalid path.
#[test]
fn a_platform_without_the_lock_stops_setup_as_platform_unsupported() {
    let lock = Path::new("factory.lock");
    match lock_stop(lock, LockError::Unsupported) {
        SetupStop::Failed { code, reason } => {
            assert_eq!(code, ResultCode::PlatformUnsupported);
            assert_eq!(
                reason,
                "the factory cannot run here: this platform has no such lock"
            );
        }
        other => panic!("stopped as {other:?}"),
    }
    for error in [
        LockError::NotRegular,
        LockError::Io(std::io::ErrorKind::PermissionDenied),
    ] {
        match lock_stop(lock, error) {
            SetupStop::InvalidPath(refusal) => {
                assert_eq!(refusal.path, lock);
                assert_eq!(refusal.kind, RefusalKind::Io);
            }
            other => panic!("stopped as {other:?}"),
        }
    }
}
