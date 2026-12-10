use std::path::{Path, PathBuf};

use manyhands::{
    canonical::ItemId,
    factory::{
        BackoffStatus, Candidate, ClearStatus, ConfigProblem, ConfigProblemCode, FactoryStatus,
        FactoryStore, FlagDetail, FlagSubjectStatus, IdleReason, PauseReason, RepositoryState,
        RepositoryStatus, RepositoryUrl, RunDetail, RunEnded, RunKind, RunOutcome, RunStatus,
        RunStep, SkipReason, StepChange, StopKind, TicketChange, TicketCounts, TicketPark,
        TicketStatus, TicketStuck, WorkerStatus,
    },
    repository::ProcessProbe,
};
use serde_json::{Value, json};
use time::OffsetDateTime;

use super::*;
use crate::{catalog, parse};

/// The checker the published schemas are tested with.
#[allow(dead_code)]
#[path = "../../../tests/support/schema.rs"]
mod schema;

/// A probe that finds every process, or none.
struct Probe(bool);

impl ProcessProbe for Probe {
    fn exists(&self, _pid: u32) -> bool {
        self.0
    }
}

const TICKET: &str = "01M4CC0VMTTNKVYS6XWQG4CK2A";

fn matches(args: &[&str]) -> ArgMatches {
    let mut argv = vec!["manyhands-cli", "factory"];
    argv.extend_from_slice(args);
    let parse::Action::Run { args, .. } =
        parse::parse(argv.into_iter().map(Into::into).collect()).action
    else {
        panic!("expected Run for {args:?}")
    };
    args
}

fn session(json: bool) -> Session {
    Session {
        json,
        interactive: false,
        terminal: None,
    }
}

/// The data directory of the CLI and a service in it, with the factory
/// directory `factory` (which the test makes, or not).
fn service_for(own: &Path, factory: &Path) -> RepositoryService {
    RepositoryService::open_at(own)
        .unwrap()
        .with_factory_directory(Some(factory.to_owned()))
}

fn envelope(output: &Output) -> Value {
    assert!(output.stderr.is_empty(), "{:?}", output.stderr);
    assert_eq!(output.stdout.last(), Some(&b'\n'));
    serde_json::from_slice(&output.stdout).unwrap()
}

fn entries(directory: &Path) -> Vec<String> {
    let mut found: Vec<String> = std::fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    found.sort();
    found
}

fn status_of(directory: &Path, lock: &Path, json: bool) -> Output {
    let own = tempfile::tempdir().unwrap();
    factory_status(
        &service_for(own.path(), directory),
        &session(json),
        &matches(&["status"]),
        Some(lock),
        &Probe(false),
    )
}

/// The status of a directory that is there answers `ok` whatever
/// `factory.toml` holds, with its problems; it creates nothing, and reads the
/// lock path it was given (R-15).
#[test]
fn status_of_a_directory_answers_ok_with_the_problems_of_its_configuration() {
    let lock = tempfile::tempdir().unwrap();
    let lock = lock.path().join("absent.lock");
    for (file, key, code) in [
        (None, "factory.toml", "missing_file"),
        (Some("repository = [\n"), "factory.toml", "not_toml"),
        (Some("unknown = 1\n"), "unknown", "unknown_key"),
    ] {
        let directory = tempfile::tempdir().unwrap();
        if let Some(text) = file {
            std::fs::write(directory.path().join("factory.toml"), text).unwrap();
        }
        let before = entries(directory.path());
        let value = envelope(&status_of(directory.path(), &lock, true));
        assert_eq!(value["code"], "ok", "{value}");
        assert_eq!(value["command"], "factory status", "{value}");
        let data = &value["data"];
        assert_eq!(data["set_up"], true, "{value}");
        assert_eq!(data["running"], false, "{value}");
        assert_eq!(data["lock_held_elsewhere"], false, "{value}");
        assert_eq!(data["lock_invalid"], false, "{value}");
        assert_eq!(data["problems"][0]["key"], key, "{value}");
        assert_eq!(data["problems"][0]["code"], code, "{value}");
        assert_eq!(data["repositories"], json!([]), "{value}");
        assert_eq!(entries(directory.path()), before, "status created a file");
        assert!(!lock.exists(), "status created the lock file");

        // The human form says the same, one line each, and quotes its text.
        let human = status_of(directory.path(), &lock, false);
        assert_eq!(human.status, 0);
        let text = String::from_utf8(human.stdout).unwrap();
        assert!(
            text.contains(&format!("problem key=\"{key}\" code={code}\n")),
            "{text}"
        );
    }
}

/// A lock another holds shows as held elsewhere, and a path that is no
/// regular file as invalid (K-11), each of the path the handler was given.
#[cfg(unix)]
#[test]
fn status_reports_the_lock_it_is_given() {
    let directory = tempfile::tempdir().unwrap();
    let folder = tempfile::tempdir().unwrap();
    let value = envelope(&status_of(directory.path(), folder.path(), true));
    assert_eq!(value["data"]["lock_invalid"], true, "{value}");
    assert_eq!(value["data"]["lock_held_elsewhere"], false, "{value}");

    let lock = folder.path().join("held.lock");
    let held = manyhands::factory::FactoryLock::acquire(&lock).unwrap();
    let value = envelope(&status_of(directory.path(), &lock, true));
    assert_eq!(value["data"]["lock_held_elsewhere"], true, "{value}");
    assert_eq!(value["data"]["lock_invalid"], false, "{value}");
    drop(held);
    let value = envelope(&status_of(directory.path(), &lock, true));
    assert_eq!(value["data"]["lock_held_elsewhere"], false, "{value}");
}

fn candidate() -> Candidate {
    Candidate {
        repository: "main".to_owned(),
        ticket: TICKET.parse::<ItemId>().unwrap(),
        slug: Some("mh-vh-k9x2b".to_owned()),
        title: None,
        priority: Some(1),
        alternative: 0,
    }
}

fn built_by_hand() -> FactoryStatus {
    FactoryStatus {
        directory: PathBuf::from("/srv/factory"),
        set_up: true,
        modes_ok: false,
        running: true,
        stopped_cleanly: None,
        started_at: Some("2026-12-08T10:00:00.000000000Z".to_owned()),
        lock_held_elsewhere: false,
        lock_invalid: true,
        problems: vec![ConfigProblem {
            key: "repository[1].url".to_owned(),
            code: ConfigProblemCode::InvalidUrl,
        }],
        repositories: vec![
            RepositoryStatus {
                name: "main".to_owned(),
                url: "ssh://git@example.com/org/main.git".to_owned(),
                state: RepositoryState::Ready,
                skip: None,
                last_poll: Some(("ok".to_owned(), "2026-12-08T10:00:05.000000000Z".to_owned())),
                clone_change: None,
            },
            RepositoryStatus {
                name: "odd \"one\"".to_owned(),
                url: "ssh://git@example.com/org/odd.git".to_owned(),
                state: RepositoryState::CloneMissing,
                skip: Some(SkipReason::CloneMissing),
                last_poll: None,
                clone_change: None,
            },
        ],
        others: vec!["/srv/other\u{1b}[31m".to_owned()],
        workers: vec![
            WorkerStatus {
                name: "builder 1".to_owned(),
                agent: "build".to_owned(),
                holds: Some(TICKET.to_owned()),
                would_take: Some(candidate()),
                idle: None,
            },
            WorkerStatus {
                name: "builder 2".to_owned(),
                agent: "build".to_owned(),
                holds: None,
                would_take: None,
                idle: Some(IdleReason::NothingMatches),
            },
        ],
        paused: vec![(
            "build".to_owned(),
            "main".to_owned(),
            PauseReason::WorkflowWaiting,
        )],
        told: vec![(
            "skip:odd".to_owned(),
            "the clone \\ is \"missing\"\u{202e}".to_owned(),
        )],
        told_to: vec![(
            "skip:odd".to_owned(),
            "operator".to_owned(),
            "the clone \\ is \"missing\"\u{202e}".to_owned(),
        )],
        runs: Vec::new(),
        tickets: Vec::new(),
        backoffs: Vec::new(),
        clears: Vec::new(),
        ticket: None,
    }
}

/// What a `FactoryStatus` becomes in JSON: every member present, each tuple
/// an object, a worker's candidate its own object, and the enumerations by
/// their published text.
#[test]
fn a_status_built_by_hand_is_published_member_by_member() {
    let data = serde_json::to_value(status_data(&built_by_hand())).unwrap();
    assert_eq!(
        data,
        json!({
            "directory": "/srv/factory",
            "set_up": true,
            "modes_ok": false,
            "running": true,
            "stopped_cleanly": null,
            "started_at": "2026-12-08T10:00:00.000000000Z",
            "lock_held_elsewhere": false,
            "lock_invalid": true,
            "problems": [{"key": "repository[1].url", "code": "invalid_url"}],
            "repositories": [
                {
                    "name": "main",
                    "url": "ssh://git@example.com/org/main.git",
                    "state": "ready",
                    "skip": null,
                    "last_poll": {"code": "ok", "at": "2026-12-08T10:00:05.000000000Z"},
                    "clone_change": null
                },
                {
                    "name": "odd \"one\"",
                    "url": "ssh://git@example.com/org/odd.git",
                    "state": "clone_missing",
                    "skip": "clone_missing",
                    "last_poll": null,
                    "clone_change": null
                }
            ],
            "others": ["/srv/other\u{1b}[31m"],
            "workers": [
                {
                    "name": "builder 1",
                    "agent": "build",
                    "holds": TICKET,
                    "would_take": {
                        "repository": "main",
                        "ticket": TICKET,
                        "slug": "mh-vh-k9x2b",
                        "title": null,
                        "priority": 1,
                        "alternative": 0
                    },
                    "idle": null
                },
                {
                    "name": "builder 2",
                    "agent": "build",
                    "holds": null,
                    "would_take": null,
                    "idle": "nothing_matches"
                }
            ],
            "paused": [{"agent": "build", "repository": "main", "reason": "workflow_waiting"}],
            "told": [{
                "subject": "skip:odd",
                "recipient": "operator",
                "reason": "the clone \\ is \"missing\"\u{202e}"
            }],
            "runs": [],
            "tickets": [],
            "backoffs": [],
            "clears": [],
            "ticket": null
        })
    );
}

/// The human form: one line per fact, `name=value` pairs, text quoted with
/// `"` and `\` escaped and every control or hiding character as `\u{..}`,
/// as an event's line is (K-13).
#[test]
fn a_status_built_by_hand_is_rendered_as_escaped_lines() {
    let human = status_text(&built_by_hand());
    assert_eq!(
        human.stdout,
        concat!(
            "factory directory=\"/srv/factory\" set_up=true modes_ok=false\n",
            "dispatcher running=true stopped_cleanly=null started_at=\"2026-12-08T10:00:00.000000000Z\" lock_held_elsewhere=false lock_invalid=true\n",
            "problem key=\"repository[1].url\" code=invalid_url\n",
            "repository name=\"main\" url=\"ssh://git@example.com/org/main.git\" state=ready skip=null clone_change=null last_poll_code=\"ok\" last_poll_at=\"2026-12-08T10:00:05.000000000Z\"\n",
            "repository name=\"odd \\\"one\\\"\" url=\"ssh://git@example.com/org/odd.git\" state=clone_missing skip=clone_missing clone_change=null last_poll=null\n",
            "other root=\"/srv/other\\u{1b}[31m\"\n",
            "worker name=\"builder 1\" agent=\"build\" holds=\"01M4CC0VMTTNKVYS6XWQG4CK2A\" idle=null would_take_repository=\"main\" would_take_ticket=\"01M4CC0VMTTNKVYS6XWQG4CK2A\" would_take_slug=\"mh-vh-k9x2b\" would_take_title=null would_take_priority=1\n",
            "worker name=\"builder 2\" agent=\"build\" holds=null idle=nothing_matches would_take=null\n",
            "paused agent=\"build\" repository=\"main\" reason=workflow_waiting\n",
            "told subject=\"skip:odd\" recipient=\"operator\" reason=\"the clone \\\\ is \\\"missing\\\"\\u{202e}\"\n",
        )
    );
    assert!(human.notes.is_empty(), "{:?}", human.notes);
}

/// A factory that is not set up says so in a note, and prints no other line
/// than the first two.
#[test]
fn a_status_of_nothing_set_up_is_one_note_and_two_lines() {
    let status = FactoryStatus {
        directory: PathBuf::from("/srv/none"),
        set_up: false,
        modes_ok: true,
        running: false,
        stopped_cleanly: None,
        started_at: None,
        lock_held_elsewhere: false,
        lock_invalid: false,
        problems: Vec::new(),
        repositories: Vec::new(),
        others: Vec::new(),
        workers: Vec::new(),
        paused: Vec::new(),
        told: Vec::new(),
        told_to: Vec::new(),
        runs: Vec::new(),
        tickets: Vec::new(),
        backoffs: Vec::new(),
        clears: Vec::new(),
        ticket: None,
    };
    let human = status_text(&status);
    assert_eq!(
        human.stdout,
        "factory directory=\"/srv/none\" set_up=false modes_ok=true\n\
         dispatcher running=false stopped_cleanly=null started_at=null lock_held_elsewhere=false lock_invalid=false\n"
    );
    assert_eq!(
        human.notes,
        ["The factory is not set up. Run factory setup to set it up."]
    );
}

/// A factory directory with a store holding a dispatcher row, in a
/// temporary directory: `(factory directory, its store)`.
fn factory_with_dispatcher(stopped: bool) -> (tempfile::TempDir, FactoryStore) {
    let directory = tempfile::tempdir().unwrap();
    let data = directory.path().join("data");
    std::fs::create_dir(&data).unwrap();
    let store = FactoryStore::open_or_create(directory.path()).unwrap();
    let started = OffsetDateTime::from_unix_timestamp(1_800_000_000).unwrap();
    store.dispatcher_started(4242, started).unwrap();
    if stopped {
        store
            .dispatcher_stopped(started + time::Duration::seconds(5), "request")
            .unwrap();
    }
    (directory, store)
}

fn stop(directory: &Path, flags: &[&str], alive: bool) -> Value {
    let own = tempfile::tempdir().unwrap();
    let mut args = vec!["stop"];
    args.extend_from_slice(flags);
    envelope(&factory_stop(
        &service_for(own.path(), directory),
        &session(true),
        &matches(&args),
        &Probe(alive),
    ))
}

/// What follows the process check (R-15): with a dispatcher running in the
/// store `factory stop` writes one request of the kind asked for, and without
/// one it writes none and answers `already_applied`.
#[test]
fn stop_writes_one_request_only_when_a_dispatcher_runs() {
    struct Case {
        label: &'static str,
        flags: &'static [&'static str],
        stopped_row: bool,
        alive: bool,
        code: &'static str,
        requested: Option<&'static str>,
        written: Vec<StopKind>,
    }
    for case in [
        Case {
            label: "running, a stop",
            flags: &[],
            stopped_row: false,
            alive: true,
            code: "ok",
            requested: Some("stop"),
            written: vec![StopKind::Stop],
        },
        Case {
            label: "running, a stop now",
            flags: &["--now"],
            stopped_row: false,
            alive: true,
            code: "ok",
            requested: Some("stop_now"),
            written: vec![StopKind::StopNow],
        },
        Case {
            label: "a row whose process is gone",
            flags: &[],
            stopped_row: false,
            alive: false,
            code: "already_applied",
            requested: None,
            written: Vec::new(),
        },
        Case {
            label: "a row that recorded its stop",
            flags: &["--now"],
            stopped_row: true,
            alive: true,
            code: "already_applied",
            requested: None,
            written: Vec::new(),
        },
    ] {
        let (directory, store) = factory_with_dispatcher(case.stopped_row);
        let value = stop(directory.path(), case.flags, case.alive);
        assert_eq!(value["code"], case.code, "{}: {value}", case.label);
        assert_eq!(value["command"], "factory stop", "{}", case.label);
        assert_eq!(
            value["data"],
            json!({"running": case.requested.is_some(), "requested": case.requested}),
            "{}: {value}",
            case.label
        );
        assert_eq!(
            store.take_stop_requests(0).unwrap(),
            case.written,
            "{}",
            case.label
        );
    }
}

/// No store, or a store with no dispatcher row, is no dispatcher: nothing is
/// written, and nothing is created.
#[test]
fn stop_without_a_store_or_a_dispatcher_creates_and_writes_nothing() {
    // No factory directory at all.
    let parent = tempfile::tempdir().unwrap();
    let absent = parent.path().join("factory");
    let value = stop(&absent, &["--now"], true);
    assert_eq!(value["code"], "already_applied", "{value}");
    assert!(!absent.exists());

    // A directory with no `data` and one whose `data` holds no store.
    for make_data in [false, true] {
        let directory = tempfile::tempdir().unwrap();
        if make_data {
            std::fs::create_dir(directory.path().join("data")).unwrap();
        }
        let before = (entries(directory.path()), entries_of_data(directory.path()));
        let value = stop(directory.path(), &[], true);
        assert_eq!(value["code"], "already_applied", "{value}");
        assert_eq!(
            (entries(directory.path()), entries_of_data(directory.path())),
            before
        );
    }

    // A store with no dispatcher row: nothing to stop, and nothing written.
    let directory = tempfile::tempdir().unwrap();
    let data = directory.path().join("data");
    std::fs::create_dir(&data).unwrap();
    let store = FactoryStore::open_or_create(directory.path()).unwrap();
    let value = stop(directory.path(), &[], true);
    assert_eq!(value["code"], "already_applied", "{value}");
    store
        .dispatcher_started(
            4242,
            OffsetDateTime::from_unix_timestamp(1_800_000_000).unwrap(),
        )
        .unwrap();
    assert_eq!(store.take_stop_requests(0).unwrap(), Vec::new());
}

/// The request is timed after `running` is read (K-13): a dispatcher that
/// starts between the two would otherwise have a start after the request and
/// ignore it while `factory stop` answered `ok`. A probe and a clock log into
/// one list, and the clock is not read at all when nothing runs.
#[test]
fn stop_times_its_request_after_it_reads_whether_a_dispatcher_runs() {
    use std::sync::Mutex;

    struct Logged<'a>(&'a Mutex<Vec<&'static str>>, bool);
    impl ProcessProbe for Logged<'_> {
        fn exists(&self, _pid: u32) -> bool {
            self.0.lock().unwrap().push("read running");
            self.1
        }
    }
    for (alive, expected) in [
        (true, vec!["read running", "take the time"]),
        (false, vec!["read running"]),
    ] {
        let (directory, _store) = factory_with_dispatcher(false);
        let log = Mutex::new(Vec::new());
        let clock = || {
            log.lock().unwrap().push("take the time");
            OffsetDateTime::from_unix_timestamp(1_800_000_100).unwrap()
        };
        stop_answer(
            Some(directory.path()),
            StopKind::Stop,
            &Logged(&log, alive),
            &clock,
        )
        .unwrap();
        assert_eq!(*log.lock().unwrap(), expected, "alive: {alive}");
    }
}

fn entries_of_data(directory: &Path) -> Vec<String> {
    let data = directory.join("data");
    if data.is_dir() {
        entries(&data)
    } else {
        Vec::new()
    }
}

// --- `--watch` (K-11, R-27) ---

/// A status with a member of each kind of this Cycle's: a run at `step` and
/// `elapsed` seconds old, a flagged ticket, a backoff, a clear and the detail
/// of a ticket.
fn busy_status(step: RunStep, elapsed: i64) -> FactoryStatus {
    let mut status = built_by_hand();
    status.repositories[1].clone_change = Some("invalid_path".to_owned());
    status.runs = vec![RunStatus {
        run: 7,
        repository: "main".to_owned(),
        ticket: TICKET.to_owned(),
        worker: "Ada".to_owned(),
        agent: "build".to_owned(),
        kind: RunKind::Run,
        step,
        began_at: "2026-12-08T10:00:00.000000000Z".to_owned(),
        elapsed_seconds: elapsed,
        counted_runs: 2,
        last_result: Some("published".to_owned()),
    }];
    status.tickets = vec![TicketStatus {
        repository: "main".to_owned(),
        ticket: TICKET.to_owned(),
        flagged: Some(MarkStatus {
            run: 5,
            reason: "forbidden_path".to_owned(),
        }),
        parked: None,
        stuck: Some(MarkStatus {
            run: 6,
            reason: "max_runs".to_owned(),
        }),
        counted_runs: 2,
        last_result: None,
    }];
    status.backoffs = vec![BackoffStatus {
        worker: "Ada".to_owned(),
        reason: "rate_limited".to_owned(),
        until: "2026-12-08T11:00:00.000000000Z".to_owned(),
    }];
    status.clears = vec![ClearStatus {
        request: 4,
        ticket: TICKET.to_owned(),
        requested_at: "2026-12-08T10:30:00.000000000Z".to_owned(),
    }];
    status.ticket = Some(TicketDetail {
        repositories: vec!["main".to_owned()],
        holder: Some("Ada".to_owned()),
        flag: Some(FlagDetail {
            run: 5,
            rule: "3".to_owned(),
            reason: "forbidden_path".to_owned(),
            subject: Some(FlagSubjectStatus {
                kind: "path".to_owned(),
                value: "a/b.txt".to_owned(),
            }),
        }),
        park: Some(TicketPark {
            run: 5,
            reason: "conflict".to_owned(),
            path: Some("docs/x.md".to_owned()),
        }),
        stuck: Some(TicketStuck {
            run: 6,
            reason: "max_runs".to_owned(),
        }),
        counts: TicketCounts {
            runs: 2,
            no_commit_in_a_row: 1,
            counted_after: 0,
            last_result: Some("no_change".to_owned()),
        },
        runs: vec![RunDetail {
            run: 7,
            kind: RunKind::Run,
            agent: "build".to_owned(),
            worker: "Ada".to_owned(),
            step,
            ended: Some("exited:0".to_owned()),
            outcome: Some("published".to_owned()),
            action: Some("notify".to_owned()),
            result: Some("notified".to_owned()),
            reason: None,
            began_at: "2026-12-08T10:00:00.000000000Z".to_owned(),
            ended_at: None,
        }],
    });
    status
}

/// A reading of `factory status` with `busy_status`, as the handler answers
/// it in JSON or in words.
fn reading(json: bool, step: RunStep, elapsed: i64) -> Output {
    let status = busy_status(step, elapsed);
    let envelope = Envelope::read_success("factory status", Scope::default(), status_data(&status));
    envelope_output(json, &envelope, |_| status_text(&status))
}

/// A failed reading: the answer of a status whose factory directory cannot be
/// told.
fn failed_reading(json: bool) -> Output {
    failure_output(
        json,
        &ReadError::new(ResultCode::InvalidPath).to_envelope("factory status"),
        None,
    )
}

/// Four readings, two of which differ only in their elapsed seconds, print
/// three times; Ctrl-C ends the watch with `ok`; each wait is a second, and
/// nothing waits in real time. In JSON each print is one envelope on one line.
#[test]
fn watch_prints_on_change_until_interrupted() {
    for json in [true, false] {
        let steps = [
            (RunStep::Running, 5),
            (RunStep::Running, 6),
            (RunStep::Returned, 7),
            (RunStep::Passed, 8),
        ];
        let mut script = steps
            .iter()
            .map(|(step, elapsed)| reading(json, *step, *elapsed))
            .collect::<Vec<_>>()
            .into_iter();
        let expected: Vec<u8> = [0, 2, 3]
            .into_iter()
            .flat_map(|n| reading(json, steps[n].0, steps[n].1).stdout)
            .collect();
        let reads = Cell::new(0);
        let waits = RefCell::new(Vec::new());
        let mut out = Vec::new();
        let output = watch(
            &mut || {
                reads.set(reads.get() + 1);
                script.next().expect("no reading after the interrupt")
            },
            &mut |wait| waits.borrow_mut().push(wait),
            &|| reads.get() == 4,
            &mut out,
            json,
        );
        assert_eq!(output.status, 0, "json {json}");
        assert!(output.stdout.is_empty() && output.stderr.is_empty());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            String::from_utf8(expected).unwrap(),
            "json {json}"
        );
        assert_eq!(*waits.borrow(), vec![Duration::from_secs(1); 3]);
        if json {
            let lines: Vec<&str> = std::str::from_utf8(&out).unwrap().lines().collect();
            assert_eq!(lines.len(), 3, "{lines:?}");
            for line in lines {
                let value: Value = serde_json::from_str(line).unwrap();
                assert_eq!(value["code"], "ok", "{value}");
                assert_eq!(value["data"]["runs"][0]["run"], 7, "{value}");
            }
        }
    }

    // A press during the wait ends it without another reading.
    let pressed = Cell::new(false);
    let reads = Cell::new(0);
    let mut out = Vec::new();
    let output = watch(
        &mut || {
            reads.set(reads.get() + 1);
            reading(true, RunStep::Running, 1)
        },
        &mut |_| pressed.set(true),
        &|| pressed.get(),
        &mut out,
        true,
    );
    assert_eq!((output.status, reads.get()), (0, 1));
    assert_eq!(out, reading(true, RunStep::Running, 1).stdout);
}

/// A reading that is not `ok` is printed and ends the watch with its code,
/// whatever follows it.
#[test]
fn watch_ends_on_a_failed_reading() {
    for json in [true, false] {
        let mut script = vec![reading(json, RunStep::Running, 5), failed_reading(json)].into_iter();
        let waits = Cell::new(0);
        let mut out = Vec::new();
        let output = watch(
            &mut || script.next().expect("no reading after a failure"),
            &mut |_| waits.set(waits.get() + 1),
            &|| false,
            &mut out,
            json,
        );
        let failure = failed_reading(json);
        assert_ne!(failure.status, 0);
        assert_eq!(output.status, failure.status, "json {json}");
        assert_eq!(waits.get(), 1, "json {json}");
        let mut printed = reading(json, RunStep::Running, 5).stdout;
        printed.extend(&failure.stdout);
        assert_eq!(out, printed, "json {json}");
        // What a failure says on standard error is the watch's own answer.
        assert_eq!(output.stderr, failure.stderr, "json {json}");
        assert!(output.stdout.is_empty());
    }
}

/// A service with no factory directory cannot tell where to read: the first
/// reading is `invalid_path`, printed, and nothing waits.
#[test]
fn watch_of_an_undeterminable_directory_ends_with_invalid_path() {
    let own = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(own.path())
        .unwrap()
        .with_factory_directory(None);
    for json in [true, false] {
        let mut out = Vec::new();
        let output = answer_watch(
            &service,
            json,
            &matches(&["status", "--watch"]),
            None,
            &Probe(false),
            &OffsetDateTime::now_utc,
            &mut WatchEnvironment {
                out: &mut out,
                sleep: &mut |_| panic!("a failed reading waits for nothing"),
                interrupted: &|| false,
            },
        );
        assert_eq!(output.status, 2, "json {json}");
        if json {
            let value: Value = serde_json::from_slice(&out).unwrap();
            assert_eq!(value["code"], "invalid_path", "{value}");
            assert_eq!(value["command"], "factory status", "{value}");
        } else {
            assert!(out.is_empty());
            assert!(!output.stderr.is_empty());
        }
    }
}

/// `--id` answers the ticket's detail from the store, and `item_not_found`
/// for a ticket it does not hold, a directory that is not there included
/// (R-26); the populated answer is valid against the published schema.
#[test]
fn status_id_gives_a_tickets_detail_and_item_not_found_otherwise() {
    let own = tempfile::tempdir().unwrap();
    let directory = tempfile::tempdir().unwrap();
    let lock = directory.path().join("absent.lock");
    let source = RepositoryUrl::parse("ssh://git@example.com/org/main.git").unwrap();
    let store = FactoryStore::open_or_create(directory.path()).unwrap();
    let ticket: ItemId = TICKET.parse().unwrap();
    let at = |seconds: i64| OffsetDateTime::from_unix_timestamp(1_800_000_000 + seconds).unwrap();
    let run = store
        .start_run(&source, &ticket, "build", "Ada", RunKind::Run, at(0))
        .unwrap();
    store
        .advance(
            run,
            RunStep::Ended,
            at(60),
            &StepChange {
                ended: Some(RunEnded::Exited(0)),
                outcome: Some(RunOutcome::NoChange),
                reached_host: Some(true),
                ticket: vec![TicketChange::Stuck(TicketStuck {
                    run,
                    reason: "max_runs".to_owned(),
                })],
                ..StepChange::default()
            },
        )
        .unwrap();
    let ask = |json: bool, directory: &Path, id: &str| {
        factory_status(
            &service_for(own.path(), directory),
            &session(json),
            &matches(&["status", "--id", id]),
            Some(&lock),
            &Probe(false),
        )
    };

    let value = envelope(&ask(true, directory.path(), TICKET));
    assert_eq!(value["code"], "ok", "{value}");
    let detail = &value["data"]["ticket"];
    assert_eq!(detail["repositories"], json!([source.as_str()]), "{value}");
    assert_eq!(detail["holder"], "Ada", "{value}");
    assert_eq!(detail["stuck"], json!({"run": run, "reason": "max_runs"}));
    assert_eq!(detail["counts"]["runs"], 1, "{value}");
    assert_eq!(detail["runs"][0]["run"], run, "{value}");
    assert_eq!(detail["runs"][0]["outcome"], "no_change", "{value}");
    schema::check_published("factory_status.schema.json", &value["data"]).unwrap();
    let human = ask(false, directory.path(), TICKET);
    let text = String::from_utf8(human.stdout).unwrap();
    assert!(
        text.contains("detail_stuck run=1 reason=\"max_runs\"\n"),
        "{text}"
    );
    assert!(text.contains("detail_run run=1 kind=run"), "{text}");

    let other = "01M999J875TP4688RBGRS8NT7W";
    let parent = tempfile::tempdir().unwrap();
    let missing = parent.path().join("absent");
    for (directory, id) in [(directory.path(), other), (missing.as_path(), TICKET)] {
        let output = ask(true, directory, id);
        let value = envelope(&output);
        assert_eq!(value["code"], "item_not_found", "{value}");
        assert_eq!(value["scope"]["item_id"], id, "{value}");
        assert_eq!(value["data"], Value::Null, "{value}");
        assert_eq!(output.status, 2);
    }
    assert!(!missing.exists(), "the directory was created");
    let value = envelope(&ask(true, directory.path(), "not-an-id"));
    assert_eq!(value["code"], "invalid_id", "{value}");
}

/// A populated status in every member is valid against the schema.
#[test]
fn a_populated_status_is_valid_against_the_published_schema() {
    let data = serde_json::to_value(status_data(&busy_status(RunStep::Running, 3))).unwrap();
    schema::check_published("factory_status.schema.json", &data).unwrap();
    assert_eq!(data["runs"][0]["counted_runs"], 2, "{data}");
    assert_eq!(data["backoffs"][0]["reason"], "rate_limited", "{data}");
    assert_eq!(
        data["tickets"][0]["flagged"]["reason"], "forbidden_path",
        "{data}"
    );
    assert_eq!(data["clears"][0]["request"], 4, "{data}");
    assert_eq!(data["ticket"]["flag"]["subject"]["kind"], "path", "{data}");
}

/// The lines of this Cycle's members: a run, a marked ticket, a backoff, a
/// clear and the detail block of `--id`, each a word and `name=value` pairs.
#[test]
fn a_busy_status_is_rendered_as_lines_for_its_new_members() {
    let text = status_text(&busy_status(RunStep::Running, 5)).stdout;
    let lines: Vec<&str> = text.lines().collect();
    let line = |word: &str| -> Vec<&str> {
        lines
            .iter()
            .copied()
            .filter(|line| line.starts_with(&format!("{word} ")))
            .collect()
    };
    assert_eq!(
        line("run"),
        [format!(
            "run run=7 repository=\"main\" ticket=\"{TICKET}\" worker=\"Ada\" agent=\"build\" kind=run step=running began_at=\"2026-12-08T10:00:00.000000000Z\" elapsed_seconds=5 counted_runs=2 last_result=\"published\""
        )]
    );
    assert_eq!(
        line("ticket"),
        [format!(
            "ticket repository=\"main\" ticket=\"{TICKET}\" flagged_run=5 flagged_reason=\"forbidden_path\" parked=null stuck_run=6 stuck_reason=\"max_runs\" counted_runs=2 last_result=null"
        )]
    );
    assert_eq!(
        line("backoff"),
        ["backoff worker=\"Ada\" reason=\"rate_limited\" until=\"2026-12-08T11:00:00.000000000Z\""]
    );
    assert_eq!(
        line("clear"),
        [format!(
            "clear request=4 ticket=\"{TICKET}\" requested_at=\"2026-12-08T10:30:00.000000000Z\""
        )]
    );
    assert_eq!(
        line("detail"),
        [
            "detail holder=\"Ada\" runs=2 no_commit_in_a_row=1 counted_after=0 last_result=\"no_change\""
        ]
    );
    assert_eq!(
        line("detail_flag"),
        [
            "detail_flag run=5 rule=\"3\" reason=\"forbidden_path\" subject_kind=\"path\" subject=\"a/b.txt\""
        ]
    );
    assert_eq!(
        line("detail_park"),
        ["detail_park run=5 reason=\"conflict\" path=\"docs/x.md\""]
    );
    assert_eq!(
        line("detail_stuck"),
        ["detail_stuck run=6 reason=\"max_runs\""]
    );
    assert_eq!(
        line("detail_run"),
        [
            "detail_run run=7 kind=run agent=\"build\" worker=\"Ada\" step=running ended=\"exited:0\" outcome=\"published\" action=\"notify\" result=\"notified\" reason=null began_at=\"2026-12-08T10:00:00.000000000Z\" ended_at=null"
        ]
    );
    assert_eq!(
        line("detail_repository"),
        ["detail_repository name=\"main\""]
    );
}

/// What the four verbs ask for: setup and run take the terminal as an
/// unlocking read does, stop and status are plain reads (decision 11).
#[test]
fn the_dispatcher_verbs_are_catalogued_by_what_they_ask() {
    let kinds: Vec<_> = ["setup", "run", "stop", "status"]
        .map(|verb| catalog::find("factory", verb).unwrap().kind)
        .to_vec();
    assert_eq!(
        kinds,
        [
            catalog::Kind::UnlockingRead,
            catalog::Kind::UnlockingRead,
            catalog::Kind::Read,
            catalog::Kind::Read
        ]
    );
}

// --- the terminal setup ---

/// A terminal the test can look into after `TerminalSetup` owns it.
struct Scripted(std::rc::Rc<std::cell::RefCell<crate::terminal::FakeTerminal>>);

impl Terminal for Scripted {
    fn write(&mut self, text: &str) -> std::io::Result<()> {
        self.0.borrow_mut().write(text)
    }

    fn ask(
        &mut self,
        prompt: &str,
        echo: bool,
    ) -> std::io::Result<Option<zeroize::Zeroizing<String>>> {
        self.0.borrow_mut().ask(prompt, echo)
    }
}

fn scripted(
    answers: &[Option<&str>],
) -> (
    std::rc::Rc<std::cell::RefCell<crate::terminal::FakeTerminal>>,
    TerminalSetup,
) {
    let fake = std::rc::Rc::new(std::cell::RefCell::new(crate::terminal::FakeTerminal {
        answers: answers.iter().map(|line| line.map(str::to_owned)).collect(),
        ..Default::default()
    }));
    let setup = TerminalSetup::new(Some(Box::new(Scripted(fake.clone()))));
    (fake, setup)
}

fn observed() -> manyhands::repository::HostObservationDto {
    manyhands::repository::HostObservationDto {
        host: "git.example.com".to_owned(),
        port: 22,
        fetch: true,
        push: true,
        presented_algorithm: "ssh-ed25519".to_owned(),
        presented_fingerprint: "SHA256:abc".to_owned(),
        pinned_algorithm: None,
        pinned_fingerprint: None,
        reapproval_required: false,
    }
}

fn unlock_request() -> UnlockRequest {
    use manyhands::repository::{
        SharedKeyId,
        keys::{KeySourceToken, UnlockReason},
    };
    let source = tempfile::NamedTempFile::new().unwrap();
    UnlockRequest {
        key_id: SharedKeyId::parse("01M4CC0VMTTNKVYS6XWQG4CK1N").unwrap(),
        label: "work".to_owned(),
        source: KeySourceToken::observe(source.path()).unwrap(),
        reason: UnlockReason::ProtectedKey,
    }
}

const PROCEED: &str = "Proceed? [y/N] ";

/// One object owns the session's terminal: it answers `y` as `Yes` and `n`
/// (or a cancelled answer) as `No`, serves a passphrase request between two
/// consents from the same terminal, and, with no terminal, answers every
/// consent and the passphrase as unavailable (R-12).
#[test]
fn the_terminal_setup_serves_consents_and_a_passphrase_from_one_terminal() {
    let (fake, setup) = scripted(&[Some("y"), Some("hunter2"), Some("n"), None]);
    let host = observed();
    assert_eq!(
        setup.consent_to(ConsentRequest::Host {
            repository: "hub",
            observed: &host
        }),
        SetupConsent::Yes
    );
    let response = setup.provider().request_passphrase(&unlock_request());
    assert!(matches!(response, PassphraseResponse::Supplied(_)));
    let ci = ConsentRequest::Ci {
        repository: "hub",
        url: "git@example.com:org/hub.git",
    };
    assert_eq!(setup.consent_to(ci), SetupConsent::No);
    let ci = ConsentRequest::Ci {
        repository: "hub",
        url: "git@example.com:org/hub.git",
    };
    // A cancelled answer is not a yes.
    assert_eq!(setup.consent_to(ci), SetupConsent::No);

    let terminal = fake.borrow();
    assert_eq!(
        terminal.asks,
        [
            (PROCEED.to_owned(), true),
            ("Passphrase for key \"work\": ".to_owned(), false),
            (PROCEED.to_owned(), true),
            (PROCEED.to_owned(), true),
        ]
    );
    // What the person is asked about is shown, and the passphrase is not.
    for shown in [
        "git.example.com",
        "ssh-ed25519",
        "SHA256:abc",
        "git@example.com:org/hub.git",
    ] {
        assert!(
            terminal.written.contains(shown),
            "{shown}: {}",
            terminal.written
        );
    }
    assert!(!terminal.written.contains("hunter2"));

    let none = TerminalSetup::new(None);
    let host = observed();
    assert_eq!(
        none.consent_to(ConsentRequest::Host {
            repository: "hub",
            observed: &host
        }),
        SetupConsent::Unavailable
    );
    assert_eq!(
        none.consent_to(ConsentRequest::Ci {
            repository: "hub",
            url: "u"
        }),
        SetupConsent::Unavailable
    );
    let response = none.provider().request_passphrase(&unlock_request());
    assert!(matches!(response, PassphraseResponse::Unavailable));
}

// --- the event writer ---

/// A writer that logs each call, so that a flush per event can be seen.
#[derive(Default)]
struct Recorder {
    bytes: Vec<u8>,
    log: Vec<&'static str>,
}

impl std::io::Write for Recorder {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.bytes.extend_from_slice(bytes);
        self.log.push("write");
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.log.push("flush");
        Ok(())
    }
}

/// A writer whose reader has gone.
struct Closed;

impl std::io::Write for Closed {
    fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
        Err(std::io::ErrorKind::BrokenPipe.into())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Err(std::io::ErrorKind::BrokenPipe.into())
    }
}

/// A writer that takes bytes and fails to flush them.
struct FlushFails;

impl std::io::Write for FlushFails {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Err(std::io::ErrorKind::BrokenPipe.into())
    }
}

fn an_event(repository: &str) -> Event {
    Event {
        at: OffsetDateTime::from_unix_timestamp(1_800_000_000).unwrap(),
        kind: manyhands::factory::EventKind::Skipped {
            repository: repository.to_owned(),
            reason: manyhands::factory::SkipReason::ALL[0],
        },
    }
}

/// One event is one line, flushed at once: a JSON object with `--json`, a
/// human line without it; a writer that is closed, or cannot flush, is an
/// error, which stops the run (ruling 7-3).
#[test]
fn the_event_writer_writes_one_flushed_line_for_each_event() {
    let mut out = Recorder::default();
    let first = an_event("hub");
    let second = an_event("a \"quoted\"\nname");
    for (json, event) in [
        (true, &first),
        (true, &second),
        (false, &first),
        (false, &second),
    ] {
        let before = out.bytes.len();
        write_event(&mut out, json, event).unwrap();
        assert_eq!(out.log.last(), Some(&"flush"), "flushed after the line");
        let line = std::str::from_utf8(&out.bytes[before..]).unwrap();
        assert_eq!(line.matches('\n').count(), 1, "{line:?}");
        let line = line.strip_suffix('\n').unwrap();
        if json {
            assert_eq!(line, event.to_json());
            let value: Value = serde_json::from_str(line).unwrap();
            assert_eq!(value["event"], "skipped", "{line}");
        } else {
            assert_eq!(line, event.to_line());
        }
    }
    let flushes = out.log.iter().filter(|call| **call == "flush").count();
    assert_eq!(flushes, 4, "one flush for each event: {:?}", out.log);

    for json in [false, true] {
        assert!(write_event(&mut Closed, json, &first).is_err());
        assert!(write_event(&mut FlushFails, json, &first).is_err());
    }
}

// --- the handlers ---

/// `factory.toml` as setup's operator fills it in: one repository, no agent.
const CONFIGURATION: &str = "\
operator = \"Ada Lovelace <ada@example.com>\"

[[repository]]
name = \"hub\"
url = \"git@example.com:org/hub.git\"
";

/// A factory directory made the way setup makes it, `name` under a parent
/// that holds a space, with `CONFIGURATION` in it.
fn made_factory(parent: &Path) -> PathBuf {
    let directory = parent.join("my factory");
    for path in [
        directory.clone(),
        directory.join("data"),
        directory.join("clones"),
        directory.join("logs"),
    ] {
        std::fs::create_dir(&path).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
        }
    }
    std::fs::write(directory.join("factory.toml"), CONFIGURATION).unwrap();
    directory
}

/// A run that writes its events to `out` and never waits or is interrupted.
fn run_with(
    directory: &Path,
    flags: &[&str],
    json: bool,
    lock: Option<&Path>,
    probe: &dyn ProcessProbe,
    out: &mut dyn std::io::Write,
) -> Output {
    let own = tempfile::tempdir().unwrap();
    let mut args = vec!["run"];
    args.extend_from_slice(flags);
    let mut sleep = |_: std::time::Duration| panic!("a handler under test waited");
    answer_run(
        &service_for(own.path(), directory),
        &mut session(json),
        &matches(&args),
        lock,
        probe,
        &mut RunEnvironment {
            out,
            sleep: &mut sleep,
            window: &|work| work(&|| false),
        },
    )
}

fn lines(bytes: &[u8]) -> Vec<Value> {
    std::str::from_utf8(bytes)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

/// `factory run` refuses before the lock, in the order of K-10 step 1, in one
/// envelope with no event, and creates nothing: not the directory, not its
/// folders, not the lock file.
#[test]
fn run_refuses_before_the_lock_in_order_and_creates_nothing() {
    let parent = tempfile::tempdir().unwrap();
    let lock = parent.path().join("run.lock");
    let absent = parent.path().join("absent");
    let empty = parent.path().join("empty");
    std::fs::create_dir(&empty).unwrap();
    let holder = parent.path().join("holder");
    std::fs::create_dir(&holder).unwrap();
    let missing_folder = made_factory(&holder);
    std::fs::remove_dir(missing_folder.join("logs")).unwrap();

    // Every row: (directory, flags, code, exit status, the human sentence).
    let rows: Vec<(&Path, Vec<&str>, &str, i32, &str)> = vec![
        (
            absent.as_path(),
            vec!["--once"],
            "command_unavailable",
            2,
            "factory run --once arrives with Cycle 07, which gives the factory its worker host.",
        ),
        (
            absent.as_path(),
            vec!["--until-idle"],
            "command_unavailable",
            2,
            "factory run --until-idle arrives with Cycle 07, which gives the factory its worker host.",
        ),
        (
            absent.as_path(),
            vec!["--dry-run", "--once"],
            "usage_error",
            2,
            "at most one",
        ),
        (
            absent.as_path(),
            vec!["--once", "--until-idle"],
            "usage_error",
            2,
            "at most one",
        ),
        (
            absent.as_path(),
            vec![],
            "invalid_configuration",
            3,
            "factory.toml",
        ),
        (
            empty.as_path(),
            vec!["--dry-run"],
            "invalid_configuration",
            3,
            "factory.toml",
        ),
        (missing_folder.as_path(), vec![], "invalid_path", 2, "logs"),
    ];
    for (directory, flags, code, status, sentence) in rows {
        let before = (entries(parent.path()), entries(directory.parent().unwrap()));
        let inside = directory.is_dir().then(|| entries(directory));
        let mut out = Recorder::default();
        let json = run_with(
            directory,
            &flags,
            true,
            Some(&lock),
            &Probe(false),
            &mut out,
        );
        let value = envelope(&json);
        assert_eq!(value["code"], code, "{flags:?}: {value}");
        assert_eq!(value["command"], "factory run", "{value}");
        // The data says what the human form says (K-1, K-2, ruling 10-2).
        let data = &value["data"];
        assert_eq!(data["code"], code, "{flags:?}: {value}");
        match code {
            "invalid_configuration" => {
                assert_eq!(data["problems"][0]["key"], "factory.toml", "{value}");
                assert_eq!(data["problems"][0]["code"], "missing_file", "{value}");
            }
            "invalid_path" => {
                assert!(
                    data["path"]
                        .as_str()
                        .is_some_and(|path| path.ends_with("logs")),
                    "{value}"
                );
                assert!(
                    data["reason"]
                        .as_str()
                        .is_some_and(|reason| reason.contains("missing")),
                    "{value}"
                );
                assert!(
                    data["reason"]
                        .as_str()
                        .is_some_and(|reason| !reason.contains("os error")),
                    "{value}"
                );
            }
            "command_unavailable" | "usage_error" => {
                assert!(
                    data["reason"]
                        .as_str()
                        .is_some_and(|reason| reason.contains(sentence)),
                    "{value}"
                );
            }
            _ => {}
        }
        assert_eq!(json.status, status, "{flags:?}");
        assert!(out.bytes.is_empty(), "an event was written for {flags:?}");
        let human = run_with(
            directory,
            &flags,
            false,
            Some(&lock),
            &Probe(false),
            &mut out,
        );
        assert_eq!(human.status, status, "{flags:?}");
        assert!(human.stdout.is_empty());
        let stderr = String::from_utf8(human.stderr).unwrap();
        assert!(stderr.contains(&format!("code: {code}\n")), "{stderr}");
        assert!(stderr.contains(sentence), "{flags:?}: {stderr}");
        assert!(out.bytes.is_empty());
        assert!(!lock.exists(), "{flags:?} reached the lock");
        assert_eq!(
            (entries(parent.path()), entries(directory.parent().unwrap())),
            before,
            "{flags:?} created something"
        );
        assert_eq!(directory.is_dir().then(|| entries(directory)), inside);
    }
}

/// The directory and each folder must be a private directory and no link
/// (K-1), and a folder that is missing is refused, not made.
#[cfg(unix)]
#[test]
fn run_refuses_a_folder_that_is_a_link_a_file_or_open_to_others() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let parent = tempfile::tempdir().unwrap();
    let lock = parent.path().join("run.lock");
    for (label, wrong) in ["a link", "a file", "open to others", "the directory itself"]
        .into_iter()
        .enumerate()
    {
        let root = parent.path().join(format!("case{label}"));
        std::fs::create_dir(&root).unwrap();
        let directory = made_factory(&root);
        let named = match label {
            0 => {
                let target = root.join("elsewhere");
                std::fs::create_dir(&target).unwrap();
                std::fs::remove_dir(directory.join("clones")).unwrap();
                symlink(&target, directory.join("clones")).unwrap();
                "clones"
            }
            1 => {
                std::fs::remove_dir(directory.join("data")).unwrap();
                std::fs::write(directory.join("data"), "").unwrap();
                "data"
            }
            2 => {
                std::fs::set_permissions(
                    directory.join("logs"),
                    std::fs::Permissions::from_mode(0o750),
                )
                .unwrap();
                "logs"
            }
            _ => {
                std::fs::set_permissions(&directory, std::fs::Permissions::from_mode(0o755))
                    .unwrap();
                "my factory"
            }
        };
        let mut out = Recorder::default();
        let value = envelope(&run_with(
            &directory,
            &["--dry-run"],
            true,
            Some(&lock),
            &Probe(false),
            &mut out,
        ));
        assert_eq!(value["code"], "invalid_path", "{wrong}: {value}");
        assert!(
            value["data"]["path"]
                .as_str()
                .is_some_and(|path| path.contains(named)),
            "{wrong}: {value}"
        );
        let human = run_with(&directory, &[], false, Some(&lock), &Probe(false), &mut out);
        let stderr = String::from_utf8(human.stderr).unwrap();
        assert!(stderr.contains(named), "{wrong}: {stderr}");
        assert!(!lock.exists() && out.bytes.is_empty(), "{wrong}");
    }
}

/// With a lock another process holds, `factory run` answers `factory_running`,
/// and with one that is no regular file, `invalid_path`; neither writes an
/// event, and a store that shows a running dispatcher is `factory_running`
/// too, with the lock released again (K-10 step 1, K-11).
#[cfg(unix)]
#[test]
fn run_answers_factory_running_for_a_held_lock_and_invalid_path_for_a_fifo() {
    let parent = tempfile::tempdir().unwrap();
    let directory = made_factory(parent.path());
    let lock = parent.path().join("held.lock");
    let held = manyhands::factory::FactoryLock::acquire(&lock).unwrap();
    let mut out = Recorder::default();
    let answered = run_with(&directory, &[], true, Some(&lock), &Probe(false), &mut out);
    let value = envelope(&answered);
    assert_eq!(value["code"], "factory_running", "{value}");
    assert_eq!(value["data"]["code"], "factory_running", "{value}");
    assert_eq!(value["data"]["problems"], json!([]), "{value}");
    assert_eq!(answered.status, 3);
    assert!(out.bytes.is_empty());
    drop(held);

    let fifo = parent.path().join("fifo");
    assert!(
        std::process::Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .unwrap()
            .success()
    );
    let answered = run_with(&directory, &[], true, Some(&fifo), &Probe(false), &mut out);
    let value = envelope(&answered);
    assert_eq!(value["code"], "invalid_path", "{value}");
    assert_eq!(answered.status, 2);
    assert!(out.bytes.is_empty());

    // A store that shows a dispatcher running, with its process alive.
    let store = FactoryStore::open_or_create(&directory).unwrap();
    store
        .dispatcher_started(
            4242,
            OffsetDateTime::from_unix_timestamp(1_800_000_000).unwrap(),
        )
        .unwrap();
    let answered = run_with(&directory, &[], true, Some(&lock), &Probe(true), &mut out);
    let value = envelope(&answered);
    assert_eq!(value["code"], "factory_running", "{value}");
    assert!(out.bytes.is_empty());
    drop(manyhands::factory::FactoryLock::acquire(&lock).expect("the lock was released"));
    // The same store with its process gone is no dispatcher: the run goes on.
    let answered = run_with(
        &directory,
        &["--dry-run"],
        true,
        Some(&lock),
        &Probe(false),
        &mut out,
    );
    assert_eq!(answered.status, 0);
    assert!(!out.bytes.is_empty());
}

/// A dry run is one tick: its events are written as the dispatcher makes
/// them, `started` first and `stopped` last with the code that is the exit
/// status, standard output is left empty for the answer, no dispatcher state
/// is written, and the lock is released.
#[cfg(unix)]
#[test]
fn a_dry_run_writes_its_events_and_exits_with_the_stopped_code() {
    let parent = tempfile::tempdir().unwrap();
    let directory = made_factory(parent.path());
    let lock = parent.path().join("run.lock");
    let mut out = Recorder::default();
    let answered = run_with(
        &directory,
        &["--dry-run"],
        true,
        Some(&lock),
        &Probe(false),
        &mut out,
    );
    assert!(answered.stdout.is_empty() && answered.stderr.is_empty());
    assert_eq!(answered.status, 0);
    let events = lines(&out.bytes);
    let names: Vec<_> = events.iter().map(|event| event["event"].clone()).collect();
    assert_eq!(names.first(), Some(&json!("started")), "{events:?}");
    assert_eq!(names.last(), Some(&json!("stopped")), "{events:?}");
    assert_eq!(events[0]["dry_run"], true);
    let stopped = events.last().unwrap();
    assert_eq!(stopped["reason"], "dry_run");
    assert_eq!(stopped["code"], "ok");
    let flushes = out.log.iter().filter(|call| **call == "flush").count();
    assert_eq!(flushes, events.len(), "one flush for each event");

    let store = FactoryStore::open_existing(&directory).unwrap().unwrap();
    assert!(
        store.dispatcher_state().unwrap().is_none(),
        "a dry run writes no state"
    );
    drop(manyhands::factory::FactoryLock::acquire(&lock).expect("the lock was released"));

    // In words, without `--json`: lines, not objects.
    let mut out = Recorder::default();
    let answered = run_with(
        &directory,
        &["--dry-run"],
        false,
        Some(&lock),
        &Probe(false),
        &mut out,
    );
    assert_eq!(answered.status, 0);
    let text = String::from_utf8(out.bytes).unwrap();
    assert!(text.lines().next().unwrap().contains(" started "), "{text}");
    assert!(text.lines().last().unwrap().contains(" stopped "), "{text}");
    assert!(text.lines().all(|line| !line.starts_with('{')), "{text}");

    // An event that cannot be written stops the run, and its status is that of
    // `internal_error` (ruling 7-3); nothing more is written.
    let answered = run_with(
        &directory,
        &["--dry-run"],
        true,
        Some(&lock),
        &Probe(false),
        &mut Closed,
    );
    assert_eq!(answered.status, 1);
    assert!(answered.stdout.is_empty());
    drop(manyhands::factory::FactoryLock::acquire(&lock).expect("the lock was released"));
}

/// Interrupt, lock and sleeper are the handler's parameters: a window that
/// cancels at once stops a run that is not a dry run after its first tick,
/// with a request-free stop that exits 0 and no dispatcher left running.
#[cfg(unix)]
#[test]
fn an_interrupt_stops_a_run_after_its_first_tick() {
    let parent = tempfile::tempdir().unwrap();
    let directory = made_factory(parent.path());
    let lock = parent.path().join("run.lock");
    let own = tempfile::tempdir().unwrap();
    let mut out = Recorder::default();
    let slept = std::cell::Cell::new(0);
    let mut sleep = |_: std::time::Duration| slept.set(slept.get() + 1);
    let answered = answer_run(
        &service_for(own.path(), &directory),
        &mut session(true),
        &matches(&["run"]),
        Some(&lock),
        &Probe(false),
        &mut RunEnvironment {
            out: &mut out,
            sleep: &mut sleep,
            window: &|work| work(&|| true),
        },
    );
    assert_eq!(answered.status, 0);
    let events = lines(&out.bytes);
    let stopped = events.last().unwrap();
    assert_eq!(stopped["event"], "stopped", "{events:?}");
    assert_eq!(stopped["reason"], "interrupt");
    assert_eq!(slept.get(), 1, "one wait step, then the interrupt is seen");
    let store = FactoryStore::open_existing(&directory).unwrap().unwrap();
    let state = store.dispatcher_state().unwrap().unwrap();
    assert!(state.stopped_at.is_some(), "the stop is recorded");
}

fn setup_with(directory: &Path, json: bool, lock: Option<&Path>) -> Output {
    let own = tempfile::tempdir().unwrap();
    answer_setup(
        &service_for(own.path(), directory),
        &mut session(json),
        &matches(&["setup"]),
        lock,
        &Probe(false),
        &|work| work(&CancellationToken::new()),
    )
}

/// `factory setup` runs inside the Ctrl-C window and gives the window's token
/// to its steps, so that a press during the poll stops it at a safe point
/// instead of killing the process mid-request, which would leave the
/// repository `busy` at every later run (C-9, K-5's "safe to run again").
#[test]
fn setup_runs_inside_the_interrupt_window() {
    let parent = tempfile::tempdir().unwrap();
    let directory = made_factory(parent.path());
    let lock = parent.path().join("setup.lock");
    let own = tempfile::tempdir().unwrap();
    let opened = std::cell::Cell::new(0);
    let answered = answer_setup(
        &service_for(own.path(), &directory),
        &mut session(true),
        &matches(&["setup"]),
        Some(&lock),
        &Probe(false),
        &|work| {
            opened.set(opened.get() + 1);
            work(&CancellationToken::new())
        },
    );
    assert_eq!(opened.get(), 1, "one window around the whole of setup");
    let value = envelope(&answered);
    assert_eq!(value["code"], "path_not_found", "{value}");
}

/// The window's token reaches the steps: setup under a token that is already
/// cancelled reaches no repository, and says so (R-21, C-9).
#[test]
fn setup_stops_when_the_window_is_cancelled() {
    let parent = tempfile::tempdir().unwrap();
    let directory = made_factory(parent.path());
    let lock = parent.path().join("setup.lock");
    let own = tempfile::tempdir().unwrap();
    let answered = answer_setup(
        &service_for(own.path(), &directory),
        &mut session(true),
        &matches(&["setup"]),
        Some(&lock),
        &Probe(false),
        &|work| {
            let token = CancellationToken::new();
            token.cancel();
            work(&token)
        },
    );
    let value = envelope(&answered);
    assert_eq!(value["code"], "cancelled", "{value}");
    let repository = &value["data"]["repositories"][0];
    assert_eq!(repository["state"], "waiting", "{value}");
    assert_eq!(repository["code"], "cancelled", "{value}");
    assert_eq!(repository["clone_command"], Value::Null, "{value}");
}

/// A refusal after the lock creates nothing (K-10 step 1): when the data
/// directory's service cannot be opened, the store is not made.
#[cfg(unix)]
#[test]
fn run_makes_no_store_when_the_data_directory_cannot_be_opened() {
    let parent = tempfile::tempdir().unwrap();
    let directory = made_factory(parent.path());
    let lock = parent.path().join("run.lock");
    // A folder where the registry file belongs: it cannot be opened.
    std::fs::create_dir(directory.join("data").join("manyhands.sqlite3")).unwrap();
    let before = entries(&directory);
    let mut out = Recorder::default();
    let answered = run_with(
        &directory,
        &["--dry-run"],
        true,
        Some(&lock),
        &Probe(false),
        &mut out,
    );
    assert_ne!(answered.status, 0);
    assert!(out.bytes.is_empty());
    let after = entries(&directory);
    assert!(
        !after.iter().any(|name| name.starts_with("store.sqlite3")),
        "a store was made: {after:?} after {before:?}"
    );
    drop(manyhands::factory::FactoryLock::acquire(&lock).expect("the lock was released"));
}

/// A set-up directory whose clone is missing: `path_not_found`, with the
/// command that makes the clone quoted for a shell, nothing registered, and
/// the report as the data (K-5).
#[cfg(unix)]
#[test]
fn setup_reports_a_missing_clone_with_its_quoted_command_and_registers_nothing() {
    let parent = tempfile::tempdir().unwrap();
    let directory = made_factory(parent.path());
    let lock = parent.path().join("setup.lock");
    let value = envelope(&setup_with(&directory, true, Some(&lock)));
    assert_eq!(value["code"], "path_not_found", "{value}");
    assert_eq!(value["command"], "factory setup", "{value}");
    let data = &value["data"];
    let reason = data["repositories"][0]["reason"].clone();
    assert!(reason.is_string(), "{value}");
    let expected = format!(
        "git clone git@example.com:org/hub.git '{}'",
        directory.join("clones/hub").display()
    );
    assert_eq!(
        data["repositories"],
        json!([{
            "name": "hub",
            "url": "git@example.com:org/hub.git",
            "state": "clone_missing",
            "code": "path_not_found",
            "reason": reason,
            "clone_command": expected,
        }]),
        "{value}"
    );
    assert_eq!(data["directory"], directory.to_str().unwrap());
    assert_eq!(data["created"], false);
    assert_eq!(data["modes_ok"], true);
    assert_eq!(data["template_written"], false);
    assert_eq!(data["key"], Value::Null);
    assert_eq!(data["stop"], Value::Null);
    assert!(!directory.join("clones/hub").exists());
    let store = FactoryStore::open_existing(&directory).unwrap().unwrap();
    assert!(
        store.repositories().unwrap().is_empty(),
        "nothing is registered"
    );
    drop(manyhands::factory::FactoryLock::acquire(&lock).expect("the lock was released"));

    // In words: the failure on standard error, with the command to run.
    let human = setup_with(&directory, false, Some(&lock));
    assert_eq!(human.status, 2);
    assert!(human.stdout.is_empty());
    let stderr = String::from_utf8(human.stderr).unwrap();
    assert!(stderr.contains("code: path_not_found\n"), "{stderr}");
    assert!(stderr.contains(&expected), "{stderr}");
    assert!(stderr.contains("repository name=\"hub\""), "{stderr}");
}

/// A lock another process holds is `factory_running`, and its answer still
/// carries the report, which says where setup stopped.
#[cfg(unix)]
#[test]
fn setup_answers_factory_running_with_its_report_when_the_lock_is_held() {
    let parent = tempfile::tempdir().unwrap();
    let directory = made_factory(parent.path());
    let lock = parent.path().join("held.lock");
    let held = manyhands::factory::FactoryLock::acquire(&lock).unwrap();
    let answered = setup_with(&directory, true, Some(&lock));
    assert_eq!(answered.status, 3);
    let value = envelope(&answered);
    assert_eq!(value["code"], "factory_running", "{value}");
    assert_eq!(value["data"]["stop"]["code"], "factory_running", "{value}");
    assert_eq!(value["data"]["repositories"], json!([]), "{value}");
    drop(held);

    // The same is a failure on standard error in words, with the report.
    let held = manyhands::factory::FactoryLock::acquire(&lock).unwrap();
    let human = setup_with(&directory, false, Some(&lock));
    assert_eq!(human.status, 3);
    let stderr = String::from_utf8(human.stderr).unwrap();
    assert!(stderr.contains("code: factory_running\n"), "{stderr}");
    assert!(stderr.contains("stop code=factory_running"), "{stderr}");
    drop(held);
}

/// A directory that is not there is made, the template is written, and the
/// answer is `invalid_configuration` with the report and the problems of the
/// template as the data, before any lock.
#[test]
fn setup_makes_the_directory_and_writes_the_template() {
    let parent = tempfile::tempdir().unwrap();
    let directory = parent.path().join("new factory");
    let lock = parent.path().join("never.lock");
    let answered = setup_with(&directory, true, Some(&lock));
    assert_eq!(answered.status, 3);
    let value = envelope(&answered);
    assert_eq!(value["code"], "invalid_configuration", "{value}");
    let data = &value["data"];
    assert_eq!(data["created"], true, "{value}");
    assert_eq!(data["template_written"], true, "{value}");
    assert_eq!(data["stop"]["code"], "invalid_configuration", "{value}");
    assert!(
        data["stop"]["problems"]
            .as_array()
            .is_some_and(|problems| !problems.is_empty()),
        "{value}"
    );
    assert!(directory.join("factory.toml").is_file());
    assert!(!lock.exists(), "the lock comes after the configuration");
}

/// Off Linux both verbs answer `platform_unsupported` and nothing else
/// (R-14); the answer is the same wherever it is built.
#[test]
fn platform_unsupported_is_one_blocked_envelope() {
    for verb in ["factory setup", "factory run"] {
        let output = unsupported(true, verb);
        let value = envelope(&output);
        assert_eq!(value["code"], "platform_unsupported", "{value}");
        assert_eq!(value["command"], verb, "{value}");
        assert_eq!(value["data"], Value::Null, "{value}");
        assert_eq!(output.status, 3);
    }
}

/// A service with no factory directory cannot be asked to clear anything: the
/// answer is `invalid_path`, as `factory status` gives, before the store is
/// looked for. A malformed ID is `invalid_id`, before the directory is looked
/// at. In process, since `MANYHANDS_FACTORY_DIR` empty fails at startup and
/// unset falls back to the account's own directory, which no test may read.
#[test]
fn clear_of_an_undeterminable_directory_is_invalid_path() {
    let own = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(own.path())
        .unwrap()
        .with_factory_directory(None);
    for (id, code) in [(TICKET, "invalid_path"), ("not-a-ulid", "invalid_id")] {
        let output = factory_clear(
            &service,
            &session(true),
            &matches(&["clear", "--id", id]),
            &Probe(true),
        );
        assert_eq!(output.status, 2, "{id}");
        let value = envelope(&output);
        assert_eq!(value["code"], code, "{value}");
        assert_eq!(value["command"], "factory clear", "{value}");
        assert_eq!(value["data"], Value::Null, "{value}");
    }
}
