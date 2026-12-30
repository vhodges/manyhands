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
use super::records::stamp;
use super::store::{DISPATCHER_SQL, RUNS_SQL};
use super::table_tests::{Checks, Rows};
use super::{
    Action, ActionResult, Backoff, BackoffStatus, Candidate, ClearListing, ClearPart, ClearStatus,
    FactoryLock, FactoryStore, FlagDetail, FlagSubject, FlagSubjectStatus, HarnessJudge,
    IdleReason, ListedRepository, MarkStatus, PauseReason, RepositoryState, RepositoryUrl,
    RunAction, RunEnded, RunKind, RunOutcome, RunStatus, RunStep, SkipReason, StepChange,
    TicketChange, TicketCounts, TicketFlag, TicketPark, TicketStatus, TicketStuck,
    prepare_directory, read_factory_config, running, status, status_of, status_with_harnesses,
};
use crate::canonical::ItemId;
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

// -- Cycle 06c: runs, marks, backoffs, clears and one ticket's detail (K-11) --

fn ticket_of(index: usize) -> ItemId {
    format!("01ARZ3NDEKTSV4RRFFQ69G5FD{index}").parse().unwrap()
}

/// Starts a run at `began` seconds and ends it at `ended`, with `change`
/// added to the step that ends it.
fn ended_run(
    store: &FactoryStore,
    source: &RepositoryUrl,
    ticket: &ItemId,
    worker: &str,
    (began, ended): (i64, i64),
    change: StepChange,
) -> i64 {
    let run = store
        .start_run(
            source,
            ticket,
            "implementer",
            worker,
            RunKind::Run,
            TestClock::at(began),
        )
        .unwrap();
    store
        .advance(run, RunStep::Ended, TestClock::at(ended), &change)
        .unwrap();
    run
}

fn end_with(
    ended: RunEnded,
    outcome: Option<RunOutcome>,
    reached_host: bool,
    ticket: Vec<TicketChange>,
) -> StepChange {
    StepChange {
        ended: Some(ended),
        outcome,
        reached_host: Some(reached_host),
        ticket,
        ..StepChange::default()
    }
}

/// K-11: each unended run with its elapsed seconds from the given time and its
/// ticket's counted runs and last result; each ticket marked flagged, parked
/// or stuck; each worker in backoff at that time; each pending clear; and
/// what was told, with each recipient.
#[test]
fn status_shows_runs_marks_backoffs_and_clears() {
    let world = World::build(
        &[("x", Kind::Ready)],
        &[("implementer", &["Ada", "Grace", "Katherine"])],
        None,
    );
    let source = world.url("x");
    let store = &world.store;
    let stamped = |seconds: i64| stamp(TestClock::at(seconds)).unwrap();
    let published = || {
        end_with(
            RunEnded::Exited(0),
            Some(RunOutcome::Published),
            true,
            vec![],
        )
    };
    ended_run(store, &source, &ticket_of(1), "Ada", (0, 10), published());
    let flagged = ended_run(
        store,
        &source,
        &ticket_of(2),
        "Ada",
        (20, 30),
        end_with(
            RunEnded::Exited(0),
            Some(RunOutcome::Refused),
            true,
            vec![TicketChange::Flag(TicketFlag {
                run: 2,
                rule: "3".to_owned(),
                reason: "forbidden_path".to_owned(),
                subject: Some(FlagSubject::Path("a/b.txt".to_owned())),
            })],
        ),
    );
    let parked = ended_run(
        store,
        &source,
        &ticket_of(3),
        "Ada",
        (40, 50),
        end_with(
            RunEnded::Exited(0),
            Some(RunOutcome::Parked),
            true,
            vec![TicketChange::Park(TicketPark {
                run: 3,
                reason: "conflict".to_owned(),
                path: Some("docs/x.md".to_owned()),
            })],
        ),
    );
    let stuck = ended_run(
        store,
        &source,
        &ticket_of(4),
        "Ada",
        (60, 70),
        end_with(
            RunEnded::Exited(0),
            Some(RunOutcome::NoChange),
            true,
            vec![TicketChange::Stuck(TicketStuck {
                run: 4,
                reason: "max_runs".to_owned(),
            })],
        ),
    );
    let rate_limited = StepChange {
        backoff: Some(Backoff {
            worker: "Grace".to_owned(),
            reason: "rate_limited".to_owned(),
            since: TestClock::at(90),
            until: TestClock::at(690),
        }),
        ..end_with(RunEnded::RateLimited, None, true, vec![])
    };
    ended_run(
        store,
        &source,
        &ticket_of(5),
        "Grace",
        (80, 90),
        rate_limited,
    );
    let host_failed = StepChange {
        backoff: Some(Backoff {
            worker: "Katherine".to_owned(),
            reason: "host_failed".to_owned(),
            since: TestClock::at(110),
            until: TestClock::at(410),
        }),
        ..end_with(
            RunEnded::Failed("prepare_failed".to_owned()),
            None,
            false,
            vec![],
        )
    };
    ended_run(
        store,
        &source,
        &ticket_of(6),
        "Katherine",
        (100, 110),
        host_failed,
    );
    let running_run = store
        .start_run(
            &source,
            &ticket_of(1),
            "implementer",
            "Ada",
            RunKind::Run,
            TestClock::at(120),
        )
        .unwrap();
    store
        .advance(
            running_run,
            RunStep::Running,
            TestClock::at(130),
            &StepChange::default(),
        )
        .unwrap();
    let request = store
        .request_clear(
            &ticket_of(4),
            &ClearListing {
                repositories: vec![ListedRepository {
                    repository: source.clone(),
                    clears: vec![(ClearPart::Stuck, stuck)],
                }],
            },
            TestClock::at(200),
        )
        .unwrap();
    store
        .tell("skip:y", "clone_missing", TestClock::at(1))
        .unwrap();
    let person = "person:Ada Lovelace <ada@example.com>";
    store
        .notice_told("flag:x:2", "operator", "flagged", TestClock::at(2), false)
        .unwrap();
    store
        .notice_told("flag:x:2", person, "flagged", TestClock::at(3), false)
        .unwrap();
    let before = names(&world.directory);

    let seen = status_of(
        &world.directory,
        None,
        &Pids(vec![]),
        None,
        TestClock::at(300),
        None,
    );
    let mut rows = Rows::new();

    let mut checks = Checks::new();
    checks.equal(
        "the run not ended, with its ticket's counted runs and last result",
        seen.runs,
        vec![RunStatus {
            run: running_run,
            repository: "x".to_owned(),
            ticket: ticket_of(1).to_string(),
            worker: "Ada".to_owned(),
            agent: "implementer".to_owned(),
            kind: RunKind::Run,
            step: RunStep::Running,
            began_at: stamped(120),
            elapsed_seconds: 180,
            counted_runs: 1,
            last_result: Some("published".to_owned()),
        }],
    );
    rows.checked("a run not ended", checks);

    let mut checks = Checks::new();
    let mark = |run: i64, reason: &str| {
        Some(MarkStatus {
            run,
            reason: reason.to_owned(),
        })
    };
    let ticket = |index: usize, flagged, parked, stuck, last: &str| TicketStatus {
        repository: "x".to_owned(),
        ticket: ticket_of(index).to_string(),
        flagged,
        parked,
        stuck,
        counted_runs: 1,
        last_result: Some(last.to_owned()),
    };
    checks.equal(
        "each marked ticket, with its mark's run and reason, by ticket",
        seen.tickets,
        vec![
            ticket(2, mark(flagged, "forbidden_path"), None, None, "refused"),
            ticket(3, None, mark(parked, "conflict"), None, "parked"),
            ticket(4, None, None, mark(stuck, "max_runs"), "no_change"),
        ],
    );
    rows.checked("flagged, parked and stuck tickets", checks);

    let mut checks = Checks::new();
    checks.equal(
        "a rate-limited worker and a host-failed one, with when each ends",
        seen.backoffs,
        vec![
            BackoffStatus {
                worker: "Grace".to_owned(),
                reason: "rate_limited".to_owned(),
                until: stamped(690),
            },
            BackoffStatus {
                worker: "Katherine".to_owned(),
                reason: "host_failed".to_owned(),
                until: stamped(410),
            },
        ],
    );
    let later = status_of(
        &world.directory,
        None,
        &Pids(vec![]),
        None,
        TestClock::at(500),
        None,
    );
    checks.equal(
        "at a later time a backoff that is over is not shown",
        later
            .backoffs
            .iter()
            .map(|backoff| backoff.worker.as_str())
            .collect::<Vec<_>>(),
        vec!["Grace"],
    );
    checks.equal(
        "elapsed seconds follow the given time",
        later
            .runs
            .iter()
            .map(|run| run.elapsed_seconds)
            .collect::<Vec<_>>(),
        vec![380],
    );
    rows.checked("workers in backoff", checks);

    let mut checks = Checks::new();
    checks.equal(
        "the request nobody has finished",
        seen.clears,
        vec![ClearStatus {
            request,
            ticket: ticket_of(4).to_string(),
            requested_at: stamped(200),
        }],
    );
    rows.checked("a pending clear", checks);

    let mut checks = Checks::new();
    checks.equal(
        "every telling with its recipient, the operator's and a person's",
        seen.told_to,
        vec![
            (
                "flag:x:2".to_owned(),
                "operator".to_owned(),
                "flagged".to_owned(),
            ),
            (
                "flag:x:2".to_owned(),
                person.to_owned(),
                "flagged".to_owned(),
            ),
            (
                "skip:y".to_owned(),
                "operator".to_owned(),
                "clone_missing".to_owned(),
            ),
        ],
    );
    checks.equal(
        "the operator's tellings stay as they were",
        seen.told,
        vec![
            ("flag:x:2".to_owned(), "flagged".to_owned()),
            ("skip:y".to_owned(), "clone_missing".to_owned()),
        ],
    );
    rows.checked("told notices", checks);

    let mut checks = Checks::new();
    checks.equal("no detail unless one is asked for", seen.ticket, None);
    checks.equal("a status writes nothing", names(&world.directory), before);
    rows.checked("what a status leaves", checks);
    rows.finish();
}

/// K-14 (3): a clone that fails a check shows the code of the change, the text
/// before the first `": "`; a clone that does not shows none.
#[test]
fn status_names_the_clone_change() {
    let world = World::ready(&["x", "y"]);
    let clone = world.clone_path("x");
    let moved = world.clone_path("x-moved");
    fs::rename(&clone, &moved).unwrap();
    std::os::unix::fs::symlink(&moved, &clone).unwrap();

    let seen = status(&world.directory, None, &Pids(vec![]));
    let mut rows = Rows::new();
    let mut checks = Checks::new();
    checks.equal(
        "x is skipped for its changed clone",
        seen.repositories.iter().map(|r| r.skip).collect::<Vec<_>>(),
        vec![Some(SkipReason::CloneChanged), None],
    );
    checks.equal(
        "x carries the code, and y none",
        seen.repositories
            .iter()
            .map(|r| r.clone_change.clone())
            .collect::<Vec<_>>(),
        vec![Some("invalid_path".to_owned()), None],
    );
    rows.checked("a clone that is a link", checks);
    rows.finish();
}

/// K-11: `--id` adds the ticket's detail: its repositories, holder, flag with
/// its subject, park with its path, stuck mark, counts and its runs, newest
/// first, at most 50, each with its end, outcome, action, result and reason;
/// a ticket the store does not hold has none.
#[test]
fn status_details_a_ticket() {
    let world = World::ready(&["x"]);
    let source = world.url("x");
    let store = &world.store;
    let ticket = ticket_of(0);
    let commit = git2::Oid::from_str("1111111111111111111111111111111111111111").unwrap();
    // The run that marks the ticket is the fourth of the store: the other
    // ticket's first, then this ticket's first three.
    let marked = 4;
    // Another ticket's runs are not this one's.
    ended_run(
        store,
        &source,
        &ticket_of(9),
        "Ada",
        (0, 1),
        end_with(
            RunEnded::Exited(0),
            Some(RunOutcome::Published),
            true,
            vec![],
        ),
    );
    for n in 0..50_i64 {
        let change = if n == 2 {
            end_with(
                RunEnded::Exited(0),
                Some(RunOutcome::Refused),
                true,
                vec![
                    TicketChange::Flag(TicketFlag {
                        run: marked,
                        rule: "exchange".to_owned(),
                        reason: "forbidden_ref".to_owned(),
                        subject: Some(FlagSubject::Commit(commit)),
                    }),
                    TicketChange::Park(TicketPark {
                        run: marked,
                        reason: "conflict".to_owned(),
                        path: Some("docs/a.md".to_owned()),
                    }),
                    TicketChange::Stuck(TicketStuck {
                        run: marked,
                        reason: "no_commits".to_owned(),
                    }),
                ],
            )
        } else {
            end_with(
                RunEnded::Exited(0),
                Some(RunOutcome::NoChange),
                true,
                vec![],
            )
        };
        ended_run(store, &source, &ticket, "Ada", (10 * n, 10 * n + 5), change);
    }
    let limited = ended_run(
        store,
        &source,
        &ticket,
        "Ada",
        (600, 605),
        end_with(RunEnded::RateLimited, None, true, vec![]),
    );
    let last = store
        .start_run(
            &source,
            &ticket,
            "implementer",
            "Ada",
            RunKind::Run,
            TestClock::at(700),
        )
        .unwrap();
    store
        .advance(
            last,
            RunStep::Ended,
            TestClock::at(710),
            &StepChange {
                action: Some(RunAction::Act {
                    action: Action::Notify,
                    result: Some(ActionResult::HandedBack),
                    reason: Some("not_ready".to_owned()),
                    cleanup: None,
                }),
                ..end_with(
                    RunEnded::Exited(0),
                    Some(RunOutcome::Published),
                    true,
                    vec![],
                )
            },
        )
        .unwrap();

    let now = TestClock::at(800);
    let seen = status_of(
        &world.directory,
        None,
        &Pids(vec![]),
        Some(&ticket),
        now,
        None,
    );
    let detail = seen.ticket.expect("the store holds the ticket");
    let mut rows = Rows::new();

    let mut checks = Checks::new();
    checks.equal(
        "where it is, who holds it",
        (detail.repositories.clone(), detail.holder.clone()),
        (vec!["x".to_owned()], Some("Ada".to_owned())),
    );
    checks.equal(
        "the flag with its rule, reason and subject",
        detail.flag.clone(),
        Some(FlagDetail {
            run: marked,
            rule: "exchange".to_owned(),
            reason: "forbidden_ref".to_owned(),
            subject: Some(FlagSubjectStatus {
                kind: "commit".to_owned(),
                value: commit.to_string(),
            }),
        }),
    );
    checks.equal(
        "the park with its path",
        detail.park.clone(),
        Some(TicketPark {
            run: marked,
            reason: "conflict".to_owned(),
            path: Some("docs/a.md".to_owned()),
        }),
    );
    checks.equal(
        "the stuck mark",
        detail.stuck.clone(),
        Some(TicketStuck {
            run: marked,
            reason: "no_commits".to_owned(),
        }),
    );
    checks.equal(
        "the counts: the rate-limited run is not counted",
        detail.counts.clone(),
        TicketCounts {
            runs: 51,
            no_commit_in_a_row: 0,
            counted_after: 0,
            last_result: Some("published".to_owned()),
        },
    );
    rows.checked("the ticket's state", checks);

    let mut checks = Checks::new();
    checks.equal("at most 50 runs", detail.runs.len(), 50);
    checks.equal(
        "newest first, none of another ticket's",
        detail
            .runs
            .iter()
            .take(3)
            .map(|run| run.run)
            .collect::<Vec<_>>(),
        vec![last, limited, limited - 1],
    );
    let newest = &detail.runs[0];
    checks.equal(
        "the newest run: end, outcome, action, result and reason",
        (
            newest.kind,
            newest.agent.as_str(),
            newest.worker.as_str(),
            newest.step,
            newest.ended.as_deref(),
            newest.outcome.as_deref(),
            newest.action.as_deref(),
            newest.result.as_deref(),
            newest.reason.as_deref(),
        ),
        (
            RunKind::Run,
            "implementer",
            "Ada",
            RunStep::Ended,
            Some("exited:0"),
            Some("published"),
            Some("notify"),
            Some("handed_back"),
            Some("not_ready"),
        ),
    );
    checks.equal(
        "its times",
        (newest.began_at.clone(), newest.ended_at.clone()),
        (
            stamp(TestClock::at(700)).unwrap(),
            Some(stamp(TestClock::at(710)).unwrap()),
        ),
    );
    let limited_run = &detail.runs[1];
    checks.equal(
        "the rate-limited run: its end, no outcome, no action",
        (
            limited_run.ended.as_deref(),
            limited_run.outcome.as_deref(),
            limited_run.action.as_deref(),
        ),
        (Some("rate_limited"), None, None),
    );
    rows.checked("the ticket's runs", checks);

    let mut checks = Checks::new();
    checks.equal(
        "a ticket the store does not hold has no detail",
        status_of(
            &world.directory,
            None,
            &Pids(vec![]),
            Some(&ticket_of(7)),
            now,
            None,
        )
        .ticket,
        None,
    );
    rows.checked("a ticket the store does not hold", checks);
    rows.finish();
}

/// R-36: a store at Cycle 06b's migrations reads as holding none of this
/// Cycle's records, and a status writes nothing to it.
#[test]
fn status_of_a_cycle_06b_store_holds_none_of_this_cycles_records() {
    let root = tempfile::tempdir().unwrap();
    let directory = root.path().join("factory");
    prepare_directory(&directory).unwrap();
    let source = RepositoryUrl::parse("ssh://git@example.invalid/x.git").unwrap();
    let ticket = ticket_of(1);
    let stamped = stamp(TestClock::at(0)).unwrap();
    let flag = serde_json::json!({
        "run": 1, "rule": "3", "reason": "forbidden_path", "subject": null
    })
    .to_string();
    {
        let connection = rusqlite::Connection::open(directory.join("store.sqlite3")).unwrap();
        connection
            .execute_batch(
                "CREATE TABLE IF NOT EXISTS store_migrations (name TEXT PRIMARY KEY);
                 CREATE TABLE definition_approvals (
                   source TEXT NOT NULL, path TEXT NOT NULL, digest TEXT NOT NULL,
                   content BLOB NOT NULL, approved_at TEXT NOT NULL,
                   approved_by TEXT NOT NULL CHECK (approved_by IN ('write', 'approve')),
                   removed INTEGER NOT NULL DEFAULT 0 CHECK (removed IN (0, 1)),
                   PRIMARY KEY (source, path));
                 INSERT INTO store_migrations (name) VALUES ('definition_approvals');",
            )
            .unwrap();
        connection.execute_batch(DISPATCHER_SQL).unwrap();
        connection.execute_batch(RUNS_SQL).unwrap();
        connection
            .execute(
                "INSERT INTO runs (id, source, ticket, agent, worker, began_at, began_sequence)
                 VALUES (1, ?1, ?2, 'implementer', 'Ada', ?3, 1)",
                rusqlite::params![source.as_str(), ticket.to_string(), stamped],
            )
            .unwrap();
        connection
            .execute(
                "INSERT INTO run_progress (run, kind, step, pack_owed, updated_at)
                 VALUES (1, 'run', 'running', 0, ?1)",
                rusqlite::params![stamped],
            )
            .unwrap();
        connection
            .execute(
                "INSERT INTO ticket_state (source, ticket, worker, worker_since, flagged)
                 VALUES (?1, ?2, 'Ada', ?3, ?4)",
                rusqlite::params![source.as_str(), ticket.to_string(), stamped, flag],
            )
            .unwrap();
        connection
            .execute(
                "INSERT INTO notices_told (subject, reason, told_at)
                 VALUES ('flag:a', 'flagged', ?1)",
                rusqlite::params![stamped],
            )
            .unwrap();
    }
    let before = names(&directory);

    let seen = status_of(
        &directory,
        None,
        &Pids(vec![]),
        Some(&ticket),
        TestClock::at(60),
        None,
    );
    let mut rows = Rows::new();
    let mut checks = Checks::new();
    checks.equal(
        "the run is there, counted for nothing",
        seen.runs
            .iter()
            .map(|run| {
                (
                    run.run,
                    run.repository.as_str(),
                    run.elapsed_seconds,
                    run.counted_runs,
                    run.last_result.clone(),
                )
            })
            .collect::<Vec<_>>(),
        vec![(1, source.as_str(), 60, 0, None)],
    );
    checks.equal(
        "the flag is there, counted for nothing",
        seen.tickets
            .iter()
            .map(|t| (t.flagged.clone(), t.counted_runs, t.last_result.clone()))
            .collect::<Vec<_>>(),
        vec![(
            Some(MarkStatus {
                run: 1,
                reason: "forbidden_path".to_owned(),
            }),
            0,
            None,
        )],
    );
    checks.equal(
        "no backoffs and no clears",
        (seen.backoffs.len(), seen.clears.len()),
        (0, 0),
    );
    checks.equal(
        "the telling is the operator's",
        seen.told_to,
        vec![(
            "flag:a".to_owned(),
            "operator".to_owned(),
            "flagged".to_owned(),
        )],
    );
    checks.equal(
        "the detail has no counts",
        seen.ticket.map(|detail| detail.counts),
        Some(TicketCounts::default()),
    );
    checks.equal("nothing was written", names(&directory), before);
    rows.checked("a store before the rails migration", checks);
    rows.finish();
}

/// While a dispatcher runs, `status_with_harnesses` judges the agents' harnesses
/// by the set the dispatcher recorded at its start, not by the caller's, and
/// says so; with none running (or none recorded) it judges by the caller's
/// (vh-zjzva).
#[test]
fn status_judges_by_the_running_dispatchers_recorded_harnesses() {
    let world = World::build(&[("x", Kind::Ready)], &[("implementer", &["Ada"])], None);
    let set = |names: &[&str]| -> BTreeSet<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    };
    let store = FactoryStore::open_or_create(&world.directory).unwrap();
    let lock = world.lock_path();
    let probe = Pids(vec![LIVE]);
    let look = |caller: &BTreeSet<String>| {
        let seen = status_with_harnesses(&world.directory, Some(&lock), &probe, Some(caller));
        (seen.harnesses_judged_by, seen.paused.len())
    };
    let lacking = set(&["codex"]);
    let having = set(&["claude"]);

    assert_eq!(store.recorded_runnable().unwrap(), None, "nothing recorded");
    assert_eq!(
        look(&lacking),
        (Some(HarnessJudge::Caller), 1),
        "no dispatcher ever ran: the caller's set decides"
    );

    // The dispatcher judged claude runnable; the caller's PATH lacks it.
    store.record_runnable(Some(&having)).unwrap();
    store.dispatcher_started(LIVE, TestClock::at(0)).unwrap();
    assert_eq!(store.recorded_runnable().unwrap(), Some(having.clone()));
    assert_eq!(
        look(&lacking),
        (Some(HarnessJudge::Dispatcher), 0),
        "running: the dispatcher's set decides over a caller that lacks claude"
    );

    // The reverse: the dispatcher lacked it, the caller has it.
    store.record_runnable(Some(&lacking)).unwrap();
    assert_eq!(
        look(&having),
        (Some(HarnessJudge::Dispatcher), 1),
        "running: the dispatcher's set decides over a caller that has claude"
    );

    // Running, but recorded nothing (an older dispatcher): the caller's.
    store.record_runnable(None).unwrap();
    assert_eq!(look(&lacking), (Some(HarnessJudge::Caller), 1));

    // Not running (stopped, or its process gone): the caller's, whatever was
    // recorded.
    store.record_runnable(Some(&having)).unwrap();
    store
        .dispatcher_stopped(TestClock::at(5), "request")
        .unwrap();
    assert_eq!(look(&lacking), (Some(HarnessJudge::Caller), 1), "stopped");
    store.dispatcher_started(DEAD, TestClock::at(6)).unwrap();
    assert_eq!(look(&lacking), (Some(HarnessJudge::Caller), 1), "dead");

    // No set judged at all (off Linux).
    let seen = status_with_harnesses(&world.directory, Some(&lock), &probe, None);
    assert_eq!(seen.harnesses_judged_by, None);
}
