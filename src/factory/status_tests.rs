//! `factory status` (K-13, design Part G): a factory that is not there, one
//! with the wrong modes, one with a `factory.toml` that is wrong, and one that
//! is set up; and whether a dispatcher is running, from the store's record and
//! the process's liveness, with the machine's lock as a second witness.
//!
//! The machine's lock is Unix-only, so the whole module is.

#![cfg(unix)]

use std::collections::BTreeSet;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use super::dispatcher_tests::{AGENT, Kind, TestClock, World, agent_path};
use super::table_tests::{Checks, Rows};
use super::{
    Candidate, FactoryLock, FactoryStore, IdleReason, PauseReason, RepositoryState, SkipReason,
    prepare_directory, read_factory_config, running, status, status_with_harnesses,
};
use crate::repository::ProcessProbe;

/// A probe that finds these processes.
struct Pids(Vec<u32>);

impl ProcessProbe for Pids {
    fn exists(&self, pid: u32) -> bool {
        self.0.contains(&pid)
    }
}

const LIVE: u32 = 4242;
const DEAD: u32 = 4243;

/// What a status of a directory with nothing in it creates: nothing.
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

#[test]
fn status_of_a_factory() {
    let mut rows = Rows::new();

    // No directory: not set up, and nothing is created.
    {
        let root = tempfile::tempdir().unwrap();
        let directory = root.path().join("factory");
        let status = status(&directory, None, &Pids(vec![]));
        let mut checks = Checks::new();
        checks.equal("not set up", status.set_up, false);
        checks.equal("not running", status.running, false);
        checks.that("nothing was created", !directory.exists());
        checks.equal("the directory is named", status.directory, directory);
        rows.checked("no directory", checks);
    }

    // A directory anyone can enter: the modes are not ok, and a status
    // creates no folder in it.
    {
        let root = tempfile::tempdir().unwrap();
        let directory = root.path().join("factory");
        fs::create_dir(&directory).unwrap();
        fs::set_permissions(&directory, fs::Permissions::from_mode(0o755)).unwrap();
        let status = status(&directory, None, &Pids(vec![]));
        let mut checks = Checks::new();
        checks.equal("the modes are not ok", status.modes_ok, false);
        checks.equal(
            "the factory path exists, so it is set up",
            status.set_up,
            true,
        );
        checks.equal(
            "nothing was created in it",
            names(&directory),
            Vec::<String>::new(),
        );
        rows.checked("a directory with mode 0755", checks);
    }

    // A `factory.toml` that is wrong: its problems, and no repositories.
    {
        let root = tempfile::tempdir().unwrap();
        let directory = root.path().join("factory");
        prepare_directory(&directory).unwrap();
        fs::write(
            directory.join("factory.toml"),
            "operator = 3\nnmae = \"x\"\n",
        )
        .unwrap();
        let expected = read_factory_config(&directory).unwrap_err();
        let status = status(&directory, None, &Pids(vec![]));
        let mut checks = Checks::new();
        checks.that("it has problems", !expected.is_empty());
        checks.equal("they are the file's", status.problems, expected);
        checks.equal("the modes are ok", status.modes_ok, true);
        checks.equal(
            "the factory path exists, so it is set up",
            status.set_up,
            true,
        );
        checks.equal("no repositories", status.repositories.len(), 0);
        // K-1: neither the store nor the registry is ever created by a status.
        checks.equal(
            "nothing was created in data/",
            names(&directory.join("data")),
            Vec::<String>::new(),
        );
        checks.that(
            "no store was created in the factory directory",
            !names(&directory)
                .iter()
                .any(|name| name.starts_with("store.sqlite3")),
        );
        rows.checked("an invalid factory.toml", checks);
    }

    // K-1's other refusals are reported: a folder inside that others can
    // enter, and a factory path that is a link. Nothing is created through
    // either.
    {
        let root = tempfile::tempdir().unwrap();
        let directory = root.path().join("factory");
        prepare_directory(&directory).unwrap();
        fs::set_permissions(directory.join("data"), fs::Permissions::from_mode(0o755)).unwrap();
        let seen = status(&directory, None, &Pids(vec![]));
        let mut checks = Checks::new();
        checks.equal("data/ at 0755: the modes are not ok", seen.modes_ok, false);
        rows.checked("a folder inside that others can enter", checks);

        let real = root.path().join("real");
        prepare_directory(&real).unwrap();
        let before = names(&real);
        let link = root.path().join("link");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let seen = status(&link, None, &Pids(vec![]));
        let mut checks = Checks::new();
        checks.equal("a link: the modes are not ok", seen.modes_ok, false);
        checks.equal("nothing is created through it", names(&real), before);
        rows.checked("a factory path that is a link", checks);
    }

    // A factory that is set up: one repository ready, one whose clone is
    // missing, a registration `factory.toml` does not list, an agent paused
    // for a changed file, a worker that would take a ticket, a worker that is
    // idle, the last poll and what was told.
    {
        let world = World::build(
            &[("x", Kind::Ready), ("y", Kind::Missing)],
            &[("implementer", &["Ada"]), ("reviewer", &["Grace"])],
            None,
        );
        let unlisted = world.root.path().join("unlisted");
        git2::build::RepoBuilder::new()
            .clone(
                world.root.path().join("upstream-x.git").to_str().unwrap(),
                &unlisted,
            )
            .unwrap()
            .remote_set_url("origin", "ssh://git@example.invalid/unlisted.git")
            .unwrap();
        world.register(&unlisted);
        let unlisted_root = world
            .service
            .list_repositories()
            .unwrap()
            .items
            .iter()
            .map(|item| item.root.clone())
            .find(|root| root.ends_with("unlisted"))
            .expect("the unlisted registration is listed");
        let changed = format!("{AGENT}Take care.\n");
        world.publish("x", &[(&agent_path("reviewer"), changed.as_bytes())]);
        world
            .store
            .tell("skip:y", "clone_missing", TestClock::at(0))
            .unwrap();
        world
            .store
            .repository_polled(&world.url("x"), TestClock::at(0), "ok")
            .unwrap();
        let before = names(&world.directory);

        let seen = status(&world.directory, Some(&world.lock_path()), &Pids(vec![]));
        let mut checks = Checks::new();
        checks.equal(
            "set up",
            (seen.set_up, seen.modes_ok, seen.running),
            (true, true, false),
        );
        checks.equal("no problems", seen.problems.len(), 0);
        checks.equal(
            "the listed repositories, in order",
            seen.repositories
                .iter()
                .map(|r| (r.name.as_str(), r.url.as_str()))
                .collect::<Vec<_>>(),
            vec![
                ("x", "ssh://git@example.invalid/x.git"),
                ("y", "ssh://git@example.invalid/y.git"),
            ],
        );
        checks.equal(
            "x is ready; y's clone is missing",
            seen.repositories
                .iter()
                .map(|r| r.state)
                .collect::<Vec<_>>(),
            vec![RepositoryState::Ready, RepositoryState::CloneMissing],
        );
        checks.equal(
            "x is served; y is skipped for its clone",
            seen.repositories.iter().map(|r| r.skip).collect::<Vec<_>>(),
            vec![None, Some(SkipReason::CloneMissing)],
        );
        checks.equal(
            "the last poll: x has one, y none",
            seen.repositories
                .iter()
                .map(|r| r.last_poll.clone())
                .collect::<Vec<_>>(),
            vec![
                Some(("ok".to_owned(), "2027-01-15T08:00:00.000000000Z".to_owned())),
                None,
            ],
        );
        checks.equal(
            "the registration it does not list",
            seen.others,
            vec![unlisted_root],
        );
        checks.equal(
            "Ada would take the ticket",
            seen.workers.first().map(|w| {
                (
                    w.name.clone(),
                    w.agent.clone(),
                    w.would_take.clone(),
                    w.idle,
                )
            }),
            Some((
                "Ada".to_owned(),
                "implementer".to_owned(),
                Some(Candidate {
                    repository: "x".to_owned(),
                    ticket: world.first_ticket("x").parse().unwrap(),
                    slug: None,
                    title: Some("Build it".to_owned()),
                    priority: None,
                    alternative: 0,
                }),
                None,
            )),
        );
        checks.equal(
            "Grace is idle: her agent is paused",
            seen.workers.get(1).map(|w| {
                (
                    w.name.clone(),
                    w.agent.clone(),
                    w.would_take.clone(),
                    w.idle,
                )
            }),
            Some((
                "Grace".to_owned(),
                "reviewer".to_owned(),
                None,
                Some(IdleReason::Paused),
            )),
        );
        checks.equal("two workers", seen.workers.len(), 2);
        checks.equal(
            "the paused agent and why",
            seen.paused,
            vec![(
                "reviewer".to_owned(),
                "x".to_owned(),
                PauseReason::AgentWaiting,
            )],
        );
        checks.equal(
            "the reasons told",
            seen.told,
            vec![("skip:y".to_owned(), "clone_missing".to_owned())],
        );
        checks.equal("a status creates nothing", names(&world.directory), before);
        rows.checked("a set-up factory", checks);
    }
    rows.finish();
}

/// With the harnesses this machine can run, `status_with_harnesses` shows an
/// agent whose harness is not among them paused, and its worker idle for it;
/// with the harness, or with none given, nothing is paused (K-12).
#[test]
fn status_with_the_harnesses_the_machine_runs() {
    let world = World::build(
        &[("x", Kind::Ready)],
        &[("implementer", &["Ada"]), ("reviewer", &["Grace"])],
        None,
    );
    let probe = Pids(vec![]);
    let lock = world.lock_path();
    let paused = |harnesses: Option<&[&str]>| {
        let set: Option<BTreeSet<String>> =
            harnesses.map(|names| names.iter().map(|name| (*name).to_owned()).collect());
        let seen = status_with_harnesses(&world.directory, Some(&lock), &probe, set.as_ref());
        (
            seen.paused,
            seen.workers
                .iter()
                .map(|worker| worker.idle)
                .collect::<Vec<_>>(),
        )
    };
    let unavailable = |agent: &str| {
        (
            agent.to_owned(),
            "x".to_owned(),
            PauseReason::HarnessUnavailable,
        )
    };
    assert_eq!(
        paused(Some(&["codex"])),
        (
            vec![unavailable("implementer"), unavailable("reviewer")],
            vec![Some(IdleReason::Paused), Some(IdleReason::Paused)]
        ),
        "a set that lacks claude"
    );
    assert!(paused(Some(&["claude"])).0.is_empty(), "a set with claude");
    assert!(paused(None).0.is_empty(), "no set");
}

/// Whether a dispatcher runs is this directory's store (a start, no stop, a
/// live process), with the machine's lock as a second witness that only
/// matters when the store shows none.
#[test]
fn running_or_not() {
    let root = tempfile::tempdir().unwrap();
    let directory = root.path().join("factory");
    prepare_directory(&directory).unwrap();
    let store = FactoryStore::open_or_create(&directory).unwrap();
    let lock_path = root.path().join("lock");
    let probe = Pids(vec![LIVE]);
    let first = "2027-01-15T08:00:00.000000000Z";
    let mut rows = Rows::new();

    let look = |lock: Option<&Path>| status(&directory, lock, &probe);

    let seen = look(None);
    let mut checks = Checks::new();
    checks.equal(
        "never started: not running, no start, no stop to speak of",
        (seen.running, seen.stopped_cleanly, seen.started_at),
        (false, None, None),
    );
    rows.checked("a store that never started a dispatcher", checks);

    store.dispatcher_started(LIVE, TestClock::at(0)).unwrap();
    let seen = look(None);
    let mut checks = Checks::new();
    checks.equal(
        "started, not stopped, a live process: running",
        (seen.running, seen.stopped_cleanly, seen.started_at),
        (true, None, Some(first.to_owned())),
    );
    checks.equal(
        "the library's answer is the same",
        running(&store, &probe),
        true,
    );
    rows.checked("started and alive", checks);

    store.dispatcher_started(DEAD, TestClock::at(0)).unwrap();
    let seen = look(None);
    let mut checks = Checks::new();
    checks.equal(
        "started, not stopped, a dead process: not running, not stopped cleanly",
        (seen.running, seen.stopped_cleanly),
        (false, Some(false)),
    );
    checks.equal(
        "the library's answer is the same",
        running(&store, &probe),
        false,
    );
    rows.checked("started and dead", checks);

    store.dispatcher_started(LIVE, TestClock::at(0)).unwrap();
    store
        .dispatcher_stopped(TestClock::at(5), "request")
        .unwrap();
    let seen = look(None);
    let mut checks = Checks::new();
    checks.equal(
        "stopped: not running, stopped cleanly",
        (seen.running, seen.stopped_cleanly),
        (false, Some(true)),
    );
    rows.checked("stopped", checks);

    // The lock held by the test, which no dispatcher of this store holds.
    let held = FactoryLock::acquire(&lock_path).unwrap();
    let seen = look(Some(&lock_path));
    let mut checks = Checks::new();
    checks.equal(
        "the lock is held and the store shows none running: held elsewhere",
        (seen.running, seen.lock_held_elsewhere),
        (false, true),
    );
    rows.checked("the lock held, no dispatcher in the store", checks);

    store.dispatcher_started(LIVE, TestClock::at(0)).unwrap();
    let seen = look(Some(&lock_path));
    let mut checks = Checks::new();
    checks.equal(
        "the lock is held by the dispatcher the store shows: not elsewhere",
        (seen.running, seen.lock_held_elsewhere),
        (true, false),
    );
    rows.checked("the lock held, a dispatcher in the store", checks);

    drop(held);
    store
        .dispatcher_stopped(TestClock::at(9), "request")
        .unwrap();
    let seen = look(Some(&lock_path));
    let mut checks = Checks::new();
    checks.equal(
        "a lock file nobody holds is not held elsewhere",
        (seen.running, seen.lock_held_elsewhere),
        (false, false),
    );
    rows.checked("the lock free", checks);

    // R-22: a running dispatcher is running whatever the lock file does: free
    // or removed, it does not hide it.
    store.dispatcher_started(LIVE, TestClock::at(0)).unwrap();
    FactoryLock::acquire(&lock_path).unwrap();
    let seen = look(Some(&lock_path));
    let mut checks = Checks::new();
    checks.equal(
        "a free lock file: running",
        (seen.running, seen.lock_held_elsewhere),
        (true, false),
    );
    fs::remove_file(&lock_path).unwrap();
    let seen = look(Some(&lock_path));
    checks.equal(
        "a removed lock file: running",
        (seen.running, seen.lock_held_elsewhere),
        (true, false),
    );
    rows.checked("a running dispatcher with a free or missing lock", checks);

    // K-11: a lock path that cannot be tested is reported, and the store
    // alone decides whether a dispatcher runs.
    fs::create_dir(&lock_path).unwrap();
    let seen = look(Some(&lock_path));
    let mut checks = Checks::new();
    checks.equal(
        "a folder at the lock path: invalid, not held elsewhere, running by the store",
        (seen.lock_invalid, seen.lock_held_elsewhere, seen.running),
        (true, false, true),
    );
    fs::remove_dir(&lock_path).unwrap();
    let seen = look(Some(&lock_path));
    checks.equal(
        "no file at the lock path: not invalid",
        seen.lock_invalid,
        false,
    );
    rows.checked("a lock path that cannot be tested", checks);

    // Where the lock cannot be tested, the store alone decides.
    store.dispatcher_started(LIVE, TestClock::at(0)).unwrap();
    let seen = look(None);
    let mut checks = Checks::new();
    checks.equal(
        "no lock path: the store says running",
        (seen.running, seen.lock_held_elsewhere),
        (true, false),
    );
    store.dispatcher_started(DEAD, TestClock::at(0)).unwrap();
    let seen = look(None);
    checks.equal(
        "no lock path: the store says not",
        (seen.running, seen.lock_held_elsewhere),
        (false, false),
    );
    rows.checked("no lock path", checks);
    rows.finish();
}
