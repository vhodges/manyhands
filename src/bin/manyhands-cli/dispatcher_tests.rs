use std::path::{Path, PathBuf};

use manyhands::{
    canonical::ItemId,
    factory::{
        BackoffStatus, Candidate, ClearStatus, ConfigProblem, ConfigProblemCode, FactoryStatus,
        FactoryStore, FlagDetail, FlagSubjectStatus, HostState, IdleReason, NixTrust, PauseReason,
        RepositoryState, RepositoryStatus, RepositoryUrl, RunDetail, RunEnded, RunKind, RunOutcome,
        RunStatus, RunStep, Serving, SkipReason, StepChange, StopKind, TicketChange, TicketCounts,
        TicketPark, TicketStatus, TicketStuck, WorkerStatus,
    },
    repository::{KeyReadiness, ProcessProbe},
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
        harnesses_judged_by: None,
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
            "harnesses_judged_by": null,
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
            "dispatcher running=true harnesses_judged_by=null stopped_cleanly=null started_at=\"2026-12-08T10:00:00.000000000Z\" lock_held_elsewhere=false lock_invalid=true\n",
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
        harnesses_judged_by: None,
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
         dispatcher running=false harnesses_judged_by=null stopped_cleanly=null started_at=null lock_held_elsewhere=false lock_invalid=false\n"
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
    let kinds: Vec<_> = ["setup", "run", "stop", "status", "check", "login", "follow"]
        .map(|verb| catalog::find("factory", verb).unwrap().kind)
        .to_vec();
    assert_eq!(
        kinds,
        [
            catalog::Kind::UnlockingRead,
            catalog::Kind::UnlockingRead,
            catalog::Kind::Read,
            catalog::Kind::Read,
            catalog::Kind::Read,
            catalog::Kind::UnlockingRead,
            catalog::Kind::Read,
        ]
    );
    // `factory login` prompts, so it is given the terminal; `factory follow`
    // only reads.
    assert!(catalog::find("factory", "login").unwrap().prompts());
    assert!(!catalog::find("factory", "follow").unwrap().prompts());
}

// --- factory check ---

/// `factory check` as the handler answers it, with a stand-in for the checks
/// that records what it was given: the answer, and how often and with what the
/// checks were run.
fn check_of(
    service: &RepositoryService,
    json: bool,
    home: Option<PathBuf>,
) -> (Output, Vec<CheckInput>) {
    let (output, given, _) = check_with(service, json, home, "/tools".into(), NixTrust::Unknown);
    (output, given)
}

/// [`check_of`] with the `PATH` the check is given and the answer the Nix
/// daemon gives, and how often it was asked. The factory is not set up: the
/// setup closure answers `None`.
fn check_with(
    service: &RepositoryService,
    json: bool,
    home: Option<PathBuf>,
    path: OsString,
    answer: NixTrust,
) -> (Output, Vec<CheckInput>, usize) {
    check_setting_up(service, json, home, path, answer, &|_, _| None)
}

/// [`check_with`] with the facts the setup rows are made from, as the closure
/// answers them for the configuration and the factory directory.
fn check_setting_up(
    service: &RepositoryService,
    json: bool,
    home: Option<PathBuf>,
    path: OsString,
    answer: NixTrust,
    setup: &dyn Fn(&FactoryConfig, &Path) -> Option<SetupFacts>,
) -> (Output, Vec<CheckInput>, usize) {
    use manyhands::factory::{Check, CheckState, HarnessCheck, HarnessCheckInput};
    let given = std::cell::RefCell::new(Vec::new());
    let asked = std::cell::Cell::new(0);
    let mut run = |input: &CheckInput| {
        given.borrow_mut().push(input.clone());
        CheckReport {
            ready: false,
            checks: vec![
                Check {
                    name: "bwrap",
                    state: CheckState::Ok,
                    reason: "bwrap was found on PATH".to_owned(),
                },
                Check {
                    name: "pasta",
                    state: CheckState::Missing,
                    reason: "pasta was not found on PATH".to_owned(),
                },
            ],
        }
    };
    // What the harness checks were given is in their reasons.
    let mut harnesses = |input: &HarnessCheckInput, passed: bool| {
        let names: Vec<&str> = input
            .harnesses
            .iter()
            .map(|spec| spec.name.as_str())
            .collect();
        vec![HarnessCheck {
            name: "harness:claude".to_owned(),
            state: CheckState::Skipped,
            reason: format!("passed {passed}, harnesses {}", names.join(",")),
        }]
    };
    let mut nix = |_: bool, _: &OsStr| {
        asked.set(asked.get() + 1);
        answer
    };
    let output = answer_check(
        service,
        &session(json),
        &mut CheckEnvironment {
            path,
            passed: vec![(OsString::from("A"), OsString::from("1"))],
            home,
            program: PathBuf::from("/bin/the-program"),
            nix: &mut nix,
            run: &mut run,
            harnesses: &mut harnesses,
            setup,
        },
    );
    (output, given.into_inner(), asked.get())
}

/// `factory check` refuses before it runs a check when no factory directory
/// or home can be determined, or `factory.toml` has a problem other than a
/// missing file, each with `factory run`'s data; otherwise it answers `ok`
/// with the report as data, one line a check in the human form, and creates
/// nothing in the directory.
#[test]
fn check_answers_before_it_runs_and_reports_what_the_checks_found() {
    let own = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let home = Some(home.path().to_owned());

    // No factory directory, and no home: `invalid_path`, nothing run.
    let no_directory = RepositoryService::open_at(own.path())
        .unwrap()
        .with_factory_directory(None);
    let there = tempfile::tempdir().unwrap();
    let service = service_for(own.path(), there.path());
    for (service, home, label) in [
        (&no_directory, home.clone(), "no factory directory"),
        (&service, None, "no home"),
    ] {
        let (output, given) = check_of(service, true, home);
        let value = envelope(&output);
        assert_eq!(output.status, 2, "{label}: {value}");
        assert_eq!(value["code"], "invalid_path", "{label}: {value}");
        assert_eq!(value["command"], "factory check", "{label}: {value}");
        assert_eq!(value["data"]["code"], "invalid_path", "{label}: {value}");
        assert_eq!(value["data"]["path"], Value::Null, "{label}: {value}");
        assert_eq!(value["data"]["problems"], json!([]), "{label}: {value}");
        assert!(given.is_empty(), "{label}: the checks ran");
    }

    // A `factory.toml` with a problem: `invalid_configuration`, nothing run.
    std::fs::write(there.path().join("factory.toml"), "repository = [\n").unwrap();
    let (output, given) = check_of(&service, true, home.clone());
    let value = envelope(&output);
    assert_eq!(output.status, 3, "{value}");
    assert_eq!(value["code"], "invalid_configuration", "{value}");
    assert_eq!(value["data"]["code"], "invalid_configuration", "{value}");
    assert_eq!(
        value["data"]["problems"],
        json!([{"key": "factory.toml", "code": "not_toml"}]),
        "{value}"
    );
    assert!(given.is_empty());
    std::fs::remove_file(there.path().join("factory.toml")).unwrap();

    // No `factory.toml` is the defaults, in a directory that is there or not.
    let absent = there.path().join("absent");
    for directory in [there.path().to_owned(), absent.clone()] {
        let service = service_for(own.path(), &directory);
        let before = entries(there.path());
        let (output, given) = check_of(&service, true, home.clone());
        let value = envelope(&output);
        assert_eq!(output.status, 0, "{value}");
        assert_eq!(value["code"], "ok", "{value}");
        assert_eq!(value["command"], "factory check", "{value}");
        assert_eq!(
            value["data"],
            json!({
                "ready": false,
                "checks": [
                    {"name": "bwrap", "state": "ok", "reason": "bwrap was found on PATH"},
                    {"name": "pasta", "state": "missing", "reason": "pasta was not found on PATH"},
                    {
                        "name": "harness:claude",
                        "state": "skipped",
                        "reason": "passed false, harnesses claude,codex,opencode",
                    },
                    {
                        "name": "key",
                        "state": "skipped",
                        "reason": "the factory is not set up: run factory setup",
                    },
                ],
            }),
            "{value}"
        );
        let [input] = given.as_slice() else {
            panic!("the checks ran once: {}", given.len());
        };
        assert!(!input.nix_daemon);
        assert_eq!(input.nix, manyhands::factory::NixTrust::NoDaemon);
        assert!(input.sandbox_paths.is_empty());
        assert_eq!(input.allowed, Some(Vec::new()));
        assert_eq!(input.directory, directory);
        assert_eq!(input.path, OsString::from("/tools"));
        assert_eq!(input.passed, [(OsString::from("A"), OsString::from("1"))]);
        assert_eq!(input.home, home.clone().unwrap());
        assert_eq!(input.data_directory.as_deref(), Some(own.path()));
        assert_eq!(input.limit, Duration::from_secs(60));
        assert_eq!(entries(there.path()), before, "a check created a file");
        assert!(!absent.exists(), "the factory directory was made");

        // The human form is one line a check.
        let (output, _) = check_of(&service, false, home.clone());
        assert_eq!(output.status, 0);
        let text = String::from_utf8(output.stdout).unwrap();
        assert_eq!(
            text.lines().collect::<Vec<_>>(),
            [
                "bwrap                ok       bwrap was found on PATH",
                "pasta                missing  pasta was not found on PATH",
                "harness:claude       skipped  passed false, harnesses claude,codex,opencode",
                "key                  skipped  the factory is not set up: run factory setup",
            ]
        );
    }
}

/// `ready` is the sandbox's checks all passing and at least one harness whose
/// every check is `ok` (R-13); the harness checks follow the sandbox's.
#[test]
fn check_is_ready_when_the_sandbox_and_one_harness_pass() {
    use manyhands::factory::{Check, CheckState, HarnessCheck};
    let sandbox = |ready: bool| CheckReport {
        ready,
        checks: vec![Check {
            name: "bwrap",
            state: if ready {
                CheckState::Ok
            } else {
                CheckState::Failed
            },
            reason: String::new(),
        }],
    };
    let check = |name: &str, state| HarnessCheck {
        name: name.to_owned(),
        state,
        reason: String::new(),
    };
    let usable = vec![
        check("harness:claude", CheckState::Ok),
        check("login:claude", CheckState::Ok),
        check("harness:codex", CheckState::Failed),
    ];
    let unusable = vec![
        check("harness:claude", CheckState::Ok),
        check("login:claude", CheckState::Missing),
    ];
    for (label, report, harnesses, ready) in [
        ("both", sandbox(true), &usable, true),
        ("no harness is complete", sandbox(true), &unusable, false),
        ("no harness at all", sandbox(true), &Vec::new(), false),
        ("the sandbox failed", sandbox(false), &usable, false),
    ] {
        // Before setup: `key` alone, `skipped`, which leaves `ready` as it was.
        let setup = setup_checks(&FactoryConfig::without_file(), None);
        let data = check_data(&report, harnesses, &setup);
        assert_eq!(data.ready, ready, "{label}");
        assert_eq!(data.checks.len(), 2 + harnesses.len(), "{label}");
        assert_eq!(data.checks[0].name, "bwrap", "{label}");
    }
}

/// A `factory.toml` of two repositories, for the setup rows.
const TWO_REPOSITORIES: &str = "operator = \"Ada Lovelace <ada@example.com>\"\n\
    [[repository]]\nname = \"alpha\"\nurl = \"git@example.com:org/alpha.git\"\n\
    [[repository]]\nname = \"beta\"\nurl = \"git@example.com:org/beta.git\"\n\
    [agents.implementer]\nworkers = [\"Ada\"]\n";

/// Facts for alpha and beta: `key`, alpha's host pinned, and what is served.
fn facts_of(key: KeyReadiness, serving: Serving) -> SetupFacts {
    SetupFacts {
        key: Ok(key),
        hosts: vec![("alpha".to_owned(), HostState::Pinned)],
        serving: Ok(serving),
    }
}

/// Alpha is served by `implementer`; beta's clone is missing.
fn alpha_served() -> Serving {
    let agent = "---\nharness: claude\ntake:\n  - queue: [build]\n---\nWork on {ticket}.\n";
    let definition = manyhands::factory::parse_agent(
        &format!("{}/implementer.md", manyhands::factory::AGENTS_DIRECTORY),
        agent,
    )
    .unwrap();
    let mut serving = Serving::default();
    serving.serves.insert(
        "implementer".to_owned(),
        vec![("alpha".to_owned(), definition)],
    );
    serving
        .skipped
        .insert("beta".to_owned(), SkipReason::CloneMissing);
    serving
}

/// Once the factory is set up, `factory check` appends `key` and a
/// `definitions:<name>` row for each repository of `factory.toml` after the
/// harness rows, from the facts its setup closure gives, and `ready` also
/// wants `key` `ok` and a repository served (K-5, K-6). Before setup the
/// rows are `skipped` and `ready` is what it was.
#[test]
fn check_reports_the_setup_checks_once_set_up() {
    use manyhands::factory::{Check, CheckState, HarnessCheck, HarnessCheckInput};
    let own = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(directory.path().join("factory.toml"), TWO_REPOSITORIES).unwrap();
    let service = service_for(own.path(), directory.path());
    let config = read_factory_config(directory.path()).unwrap();
    let plain = |facts: &SetupFacts| setup_checks(&config, Some(facts));

    let answer = |sandbox_ready: bool,
                  harness_ok: bool,
                  facts: Option<SetupFacts>|
     -> (Value, Vec<(String, String)>) {
        let asked = std::cell::RefCell::new(Vec::new());
        let mut run = |_: &CheckInput| CheckReport {
            ready: sandbox_ready,
            checks: vec![Check {
                name: "bwrap",
                state: CheckState::Ok,
                reason: String::new(),
            }],
        };
        let mut harnesses = |_: &HarnessCheckInput, _: bool| {
            vec![HarnessCheck {
                name: "harness:claude".to_owned(),
                state: if harness_ok {
                    CheckState::Ok
                } else {
                    CheckState::Missing
                },
                reason: String::new(),
            }]
        };
        let mut nix = |_: bool, _: &OsStr| NixTrust::NoDaemon;
        let output = answer_check(
            &service,
            &session(true),
            &mut CheckEnvironment {
                path: "/tools".into(),
                passed: Vec::new(),
                home: Some(home.path().to_owned()),
                program: PathBuf::from("/bin/the-program"),
                nix: &mut nix,
                run: &mut run,
                harnesses: &mut harnesses,
                setup: &|config, given| {
                    asked.borrow_mut().push((
                        config.repositories.len().to_string(),
                        given.display().to_string(),
                    ));
                    facts.clone()
                },
            },
        );
        (envelope(&output), asked.into_inner())
    };
    let rows = |value: &Value| -> Vec<(String, String)> {
        value["data"]["checks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| {
                (
                    row["name"].as_str().unwrap().to_owned(),
                    row["state"].as_str().unwrap().to_owned(),
                )
            })
            .collect()
    };
    let names = |expected: &[(&str, &str)]| -> Vec<(String, String)> {
        expected
            .iter()
            .map(|(name, state)| ((*name).to_owned(), (*state).to_owned()))
            .collect()
    };

    // Set up, with a key and alpha served: the rows follow the harness's, in
    // `factory.toml`'s order, each as `setup_checks` words it; `ready`.
    let good = facts_of(KeyReadiness::Unattended, alpha_served());
    let (value, asked) = answer(true, true, Some(good.clone()));
    assert_eq!(
        rows(&value),
        names(&[
            ("bwrap", "ok"),
            ("harness:claude", "ok"),
            ("key", "ok"),
            ("definitions:alpha", "ok"),
            ("definitions:beta", "missing"),
        ]),
        "{value}"
    );
    assert_eq!(value["data"]["ready"], true, "{value}");
    let reasons: Vec<&str> = value["data"]["checks"]
        .as_array()
        .unwrap()
        .iter()
        .skip(2)
        .map(|row| row["reason"].as_str().unwrap())
        .collect();
    let expected = plain(&good);
    assert_eq!(
        reasons,
        expected
            .iter()
            .map(|row| row.reason.as_str())
            .collect::<Vec<_>>()
    );
    // The closure is asked once, with the configuration and the directory.
    assert_eq!(
        asked,
        [(
            "2".to_owned(),
            std::path::absolute(directory.path())
                .unwrap()
                .display()
                .to_string()
        )]
    );

    // Not ready: no key, nothing served, a sandbox or harness that failed,
    // facts that could not be read.
    let unserved = {
        let mut serving = alpha_served();
        serving.serves.clear();
        serving
    };
    for (label, sandbox, harness, facts) in [
        (
            "no key is selected",
            true,
            true,
            facts_of(KeyReadiness::NoneSelected, alpha_served()),
        ),
        (
            "nothing is served",
            true,
            true,
            facts_of(KeyReadiness::Unattended, unserved),
        ),
        ("the sandbox failed", false, true, good.clone()),
        ("no harness is usable", true, false, good.clone()),
        (
            "the records could not be read",
            true,
            true,
            SetupFacts {
                key: Err(()),
                hosts: Vec::new(),
                serving: Err(()),
            },
        ),
    ] {
        let (value, _) = answer(sandbox, harness, Some(facts));
        assert_eq!(value["data"]["ready"], false, "{label}: {value}");
    }
    // A key that needs its passphrase at the terminal still reads `ok`.
    let (value, _) = answer(
        true,
        true,
        Some(facts_of(KeyReadiness::NeedsPassphrase, alpha_served())),
    );
    assert_eq!(value["data"]["ready"], true, "{value}");

    // Not set up: every setup row `skipped`, `ready` as the sandbox and the
    // harnesses leave it.
    let (value, _) = answer(true, true, None);
    assert_eq!(
        rows(&value),
        names(&[
            ("bwrap", "ok"),
            ("harness:claude", "ok"),
            ("key", "skipped"),
            ("definitions:alpha", "skipped"),
            ("definitions:beta", "skipped"),
        ]),
        "{value}"
    );
    assert_eq!(value["data"]["ready"], true, "{value}");
}

/// The binary's own setup closure: nothing before the factory is set up (its
/// registry and its store both files), and then the facts of the factory's
/// own data, never the operator's. A store it cannot open gives facts that
/// say so. The factory here selects no key, so no agent is asked.
#[test]
fn the_setup_rows_read_the_factory_s_own_data() {
    let operator = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let path = OsString::from("/tools");
    let now = OffsetDateTime::from_unix_timestamp(1_800_000_000).unwrap();
    let facts = |directory: &Path| {
        let config = {
            std::fs::write(directory.join("factory.toml"), TWO_REPOSITORIES).unwrap();
            read_factory_config(directory).unwrap()
        };
        own_setup_facts(
            &config,
            directory,
            operator.path(),
            Some(home.path()),
            &path,
            now,
        )
    };

    // Neither file, only the store, only the registry: `None`, nothing made.
    for (label, store, registry) in [
        ("neither", false, false),
        ("only the store", true, false),
        ("only the registry", false, true),
    ] {
        let directory = tempfile::tempdir().unwrap();
        std::fs::write(directory.path().join("factory.toml"), TWO_REPOSITORIES).unwrap();
        if store {
            FactoryStore::open_or_create(directory.path()).unwrap();
        }
        if registry {
            std::fs::create_dir(directory.path().join("data")).unwrap();
            RepositoryService::open_at(&directory.path().join("data")).unwrap();
        }
        let before = tree(directory.path());
        assert!(facts(directory.path()).is_none(), "{label}");
        assert_eq!(
            tree(directory.path()),
            before,
            "{label}: something was made"
        );
    }

    // Both: the facts of `<factory>/data`, and the operator's directory is
    // not opened.
    let directory = tempfile::tempdir().unwrap();
    FactoryStore::open_or_create(directory.path()).unwrap();
    std::fs::create_dir(directory.path().join("data")).unwrap();
    RepositoryService::open_at(&directory.path().join("data")).unwrap();
    let found = facts(directory.path()).expect("the factory is set up");
    assert_eq!(found.key, Ok(KeyReadiness::NoneSelected));
    let serving = found.serving.expect("the survey is read");
    assert_eq!(
        serving
            .skipped
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        ["alpha", "beta"]
    );
    assert!(found.hosts.is_empty(), "{:?}", found.hosts);
    assert!(
        entries(operator.path()).is_empty(),
        "the operator's data directory was opened: {:?}",
        entries(operator.path())
    );

    // A store that holds no records: the survey cannot be read.
    let broken = tempfile::tempdir().unwrap();
    std::fs::create_dir(broken.path().join("data")).unwrap();
    RepositoryService::open_at(&broken.path().join("data")).unwrap();
    std::fs::write(broken.path().join("store.sqlite3"), "not a database").unwrap();
    let found = facts(broken.path()).expect("both files are there");
    assert_eq!(found.serving, Err(()));
    assert!(found.hosts.is_empty());
}

/// Every file under `directory`, relative, sorted.
fn tree(directory: &Path) -> Vec<String> {
    fn walk(base: &Path, at: &Path, found: &mut Vec<String>) {
        for entry in std::fs::read_dir(at).unwrap() {
            let path = entry.unwrap().path();
            found.push(path.strip_prefix(base).unwrap().display().to_string());
            if path.is_dir() {
                walk(base, &path, found);
            }
        }
    }
    let mut found = Vec::new();
    walk(directory, directory, &mut found);
    found.sort();
    found
}

/// The Nix daemon is asked only when `nix_daemon` is true and the three tools
/// are found, so that no wait comes before a check that is skipped; its answer
/// reaches the checks.
#[cfg(unix)]
#[test]
fn check_asks_the_nix_daemon_only_when_the_checks_will_run() {
    use std::os::unix::fs::PermissionsExt;
    let own = tempfile::tempdir().unwrap();
    let home = Some(tempfile::tempdir().unwrap().path().to_owned());
    let tools = tempfile::tempdir().unwrap();
    for tool in ["bwrap", "pasta", "ip"] {
        let path = tools.path().join(tool);
        std::fs::write(&path, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let none = tempfile::tempdir().unwrap();
    let directory = tempfile::tempdir().unwrap();
    let service = service_for(own.path(), directory.path());
    let configuration = |nix_daemon: bool| {
        format!(
            "operator = \"Ada Lovelace <ada@example.com>\"\nnix_daemon = {nix_daemon}\n\
             [[repository]]\nname = \"hub\"\nurl = \"git@example.com:org/hub.git\"\n"
        )
    };
    for (daemon, path, answer, asks, expected) in [
        // No tool: nothing is asked, the check will be skipped.
        (true, none.path(), NixTrust::Trusted, 0, NixTrust::NoDaemon),
        // The tools are there: one question, its answer reaches the checks.
        (
            true,
            tools.path(),
            NixTrust::Untrusted,
            1,
            NixTrust::Untrusted,
        ),
        (true, tools.path(), NixTrust::Trusted, 1, NixTrust::Trusted),
        (true, tools.path(), NixTrust::Unknown, 1, NixTrust::Unknown),
        // `nix_daemon = false` asks nothing.
        (
            false,
            tools.path(),
            NixTrust::Trusted,
            0,
            NixTrust::NoDaemon,
        ),
    ] {
        std::fs::write(directory.path().join("factory.toml"), configuration(daemon)).unwrap();
        let (output, given, asked) = check_with(
            &service,
            true,
            home.clone(),
            path.as_os_str().to_owned(),
            answer,
        );
        assert_eq!(output.status, 0, "{daemon} {path:?}");
        let [input] = given.as_slice() else {
            panic!("the checks ran once");
        };
        assert_eq!(asked, asks, "{daemon} {path:?} {answer:?}");
        assert_eq!(input.nix, expected, "{daemon} {path:?} {answer:?}");
        assert_eq!(input.nix_daemon, daemon);
    }
}

/// What the configuration says reaches the checks: `sandbox_paths` as written,
/// the entries `refuse_sandbox_paths` allows, none when it refuses one.
#[cfg(unix)]
#[test]
fn check_is_given_the_sandbox_paths_the_configuration_names() {
    let own = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let home = Some(home.path().to_owned());
    // Not under `/tmp`, which no entry may lie in: a folder of the build's
    // own, which is ignored by Git.
    let here = Path::new(env!("CARGO_MANIFEST_DIR")).join("target");
    std::fs::create_dir_all(&here).unwrap();
    let toolchains = tempfile::tempdir_in(&here).unwrap();
    let toolchains = std::fs::canonicalize(toolchains.path()).unwrap();
    let directory = tempfile::tempdir_in(&here).unwrap();
    std::fs::create_dir(directory.path().join("clones")).unwrap();
    let service = service_for(own.path(), directory.path());
    let configuration = |entry: &Path| {
        format!(
            "operator = \"Ada Lovelace <ada@example.com>\"\nsandbox_paths = [{:?}]\n\
             [[repository]]\nname = \"hub\"\nurl = \"git@example.com:org/hub.git\"\n",
            entry.to_str().unwrap()
        )
    };
    for (entry, allowed) in [
        (toolchains.clone(), Some(vec![toolchains.clone()])),
        // Inside the factory directory: refused.
        (directory.path().join("clones"), None),
        // Not there: left out, for the check to fail on.
        (toolchains.join("absent"), Some(Vec::new())),
    ] {
        std::fs::write(directory.path().join("factory.toml"), configuration(&entry)).unwrap();
        let (output, given) = check_of(&service, true, home.clone());
        assert_eq!(output.status, 0, "{entry:?}");
        let [input] = given.as_slice() else {
            panic!("the checks ran once");
        };
        assert_eq!(
            input.sandbox_paths,
            std::slice::from_ref(&entry),
            "{entry:?}"
        );
        assert_eq!(input.allowed, allowed, "{entry:?}");
    }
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

/// A sandbox that can start (E-12): settings for a host that these tests
/// never ask to start a run, so no tool is run.
#[cfg(target_os = "linux")]
fn passing_sandbox(query: &SandboxQuery<'_>) -> Result<SandboxSettings, SandboxRefusal> {
    Ok(SandboxSettings {
        directory: query.directory.to_owned(),
        tools: manyhands::factory::Tools {
            bwrap: PathBuf::from("/nonexistent/bwrap"),
            pasta: PathBuf::from("/nonexistent/pasta"),
            ip: PathBuf::from("/nonexistent/ip"),
        },
        program: manyhands::factory::WorkerProgram::production(PathBuf::from(
            "/nonexistent/manyhands-cli",
        )),
        harnesses: std::collections::BTreeMap::new(),
        operator_home: PathBuf::new(),
        home_sources: std::collections::BTreeMap::new(),
        read_only: Vec::new(),
        nix: manyhands::factory::NixSetting::Off,
        uid: 0,
        gid: 0,
        passed: Vec::new(),
        clock: Arc::new(manyhands::repository::SystemClock),
        sleep: Box::new(|_| {}),
        pack_deadline: std::time::Duration::from_secs(600),
    })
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
            #[cfg(target_os = "linux")]
            sandbox: &mut passing_sandbox,
        },
    )
}

#[cfg(unix)]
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
            "usage_error" => {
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

/// `--once` and `--until-idle` are not refused (merge item 5): each reaches
/// the library's `until` with its own value (the `--once` half of the run
/// below stops at its interrupt whatever `Until` it is given, so it cannot tell
/// `OneRun` from `Stopped` at this layer: that needs a run that reaches the
/// host, and `until_of` pins the value), and a run given `--until-idle`
/// over a factory with nothing to do stops after its first tick for `idle`,
/// with the code `ok`, without ever waiting (the sleeper panics). The
/// library's own loop is tested by Cycle 06c's `until_tests`.
#[cfg(unix)]
#[test]
fn once_and_until_idle_reach_the_librarys_until_and_are_not_refused() {
    for (flags, once, until_idle, until) in [
        (vec![], false, false, Until::Stopped),
        (vec!["--once"], true, false, Until::OneRun),
        (vec!["--until-idle"], false, true, Until::Idle),
    ] {
        let given = matches(&[&["run"][..], &flags[..]].concat());
        assert_eq!(
            until_of(given.get_flag("once"), given.get_flag("until-idle")),
            until,
            "{flags:?}"
        );
        assert_eq!(
            (given.get_flag("once"), given.get_flag("until-idle")),
            (once, until_idle)
        );
    }
    let parent = tempfile::tempdir().unwrap();
    let directory = made_factory(parent.path());
    let lock = parent.path().join("run.lock");
    let mut out = Recorder::default();
    let answered = run_with(
        &directory,
        &["--until-idle"],
        true,
        Some(&lock),
        &Probe(false),
        &mut out,
    );
    assert!(answered.stdout.is_empty() && answered.stderr.is_empty());
    assert_eq!(answered.status, 0);
    let events = lines(&out.bytes);
    assert_eq!(events[0]["event"], "started", "{events:?}");
    let stopped = events.last().unwrap();
    assert_eq!(stopped["event"], "stopped", "{events:?}");
    assert_eq!(stopped["reason"], "idle", "{events:?}");
    assert_eq!(stopped["code"], "ok", "{events:?}");
    drop(manyhands::factory::FactoryLock::acquire(&lock).expect("the lock was released"));

    // `--once` is no refusal either: it starts and, with no run to wait for,
    // goes on until an interrupt.
    let own = tempfile::tempdir().unwrap();
    let mut out = Recorder::default();
    let mut sleep = |_: std::time::Duration| {};
    let answered = answer_run(
        &service_for(own.path(), &directory),
        &mut session(true),
        &matches(&["run", "--once"]),
        Some(&lock),
        &Probe(false),
        &mut RunEnvironment {
            out: &mut out,
            sleep: &mut sleep,
            window: &|work| work(&|| true),
            #[cfg(target_os = "linux")]
            sandbox: &mut passing_sandbox,
        },
    );
    assert_eq!(answered.status, 0);
    let events = lines(&out.bytes);
    assert_eq!(events[0]["event"], "started", "{events:?}");
    assert_eq!(events.last().unwrap()["reason"], "interrupt", "{events:?}");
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
            #[cfg(target_os = "linux")]
            sandbox: &mut passing_sandbox,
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
    // Where the platform has no lock, setup stops at the lock as
    // `platform_unsupported` (decision 15, E-19); elsewhere it goes on to the
    // repository whose clone is missing.
    let expected = if cfg!(unix) {
        "path_not_found"
    } else {
        "platform_unsupported"
    };
    assert_eq!(value["code"], expected, "{value}");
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
    if !cfg!(unix) {
        // No lock on this platform: setup stops there, before any repository
        // sees the token (decision 15, E-19).
        assert_eq!(value["code"], "platform_unsupported", "{value}");
        return;
    }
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

// --- factory follow (Wave 07 Cycle 07b, K-10, design Part G) ---

const FOLLOW_CONFIGURATION: &str = "operator = \"Olive Operator <olive@example.com>\"\n\n[[repository]]\nname = \"x\"\nurl = \"ssh://git@example.invalid/x.git\"\n\n[agents.implementer]\nworkers = [\"Ada\"]\n";

/// A factory directory with a store that holds one run of `Ada`, begun but
/// not ended, and its `logs` folder.
fn follow_world() -> (tempfile::TempDir, FactoryStore, i64) {
    follow_world_of(RunKind::Run)
}

/// [`follow_world`] with a run of `kind`.
fn follow_world_of(kind: RunKind) -> (tempfile::TempDir, FactoryStore, i64) {
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(directory.path().join("factory.toml"), FOLLOW_CONFIGURATION).unwrap();
    std::fs::create_dir(directory.path().join("logs")).unwrap();
    let store = FactoryStore::open_or_create(directory.path()).unwrap();
    let run = store
        .start_run(
            &RepositoryUrl::parse("ssh://git@example.invalid/x.git").unwrap(),
            &TICKET.parse::<ItemId>().unwrap(),
            "implementer",
            "Ada",
            kind,
            OffsetDateTime::from_unix_timestamp(1_800_000_000).unwrap(),
        )
        .unwrap();
    (directory, store, run)
}

fn end_run(store: &FactoryStore, run: i64) {
    store
        .advance(
            run,
            RunStep::Ended,
            OffsetDateTime::from_unix_timestamp(1_800_000_060).unwrap(),
            &StepChange {
                ended: Some(RunEnded::Exited(0)),
                ..StepChange::default()
            },
        )
        .unwrap();
}

/// What `factory follow` printed, the answer it ended with and how often it
/// waited.
struct Followed {
    printed: Vec<u8>,
    output: Output,
    sleeps: usize,
}

/// `factory follow` over `directory`, with `on_sleep(n)` called at the n-th
/// wait, a dispatcher that runs or not, and Ctrl-C pressed once `interrupt`
/// waits have passed.
fn follow_with(
    directory: &Path,
    json: bool,
    extra: &[&str],
    dispatcher_runs: bool,
    interrupt: usize,
    on_sleep: &mut dyn FnMut(usize),
) -> Followed {
    let own = tempfile::tempdir().unwrap();
    let service = service_for(own.path(), directory);
    let mut printed = Vec::new();
    let sleeps = Cell::new(0);
    let output = answer_follow(
        &service,
        json,
        &matches(&[&["follow"], extra].concat()),
        &mut FollowEnvironment {
            out: &mut printed,
            sleep: &mut |duration| {
                assert_eq!(duration, Duration::from_secs(1));
                sleeps.set(sleeps.get() + 1);
                on_sleep(sleeps.get());
            },
            interrupted: &|| sleeps.get() >= interrupt,
            running: &|_| dispatcher_runs,
        },
    );
    Followed {
        printed,
        output,
        sleeps: sleeps.get(),
    }
}

fn envelopes_of(printed: &[u8]) -> Vec<Value> {
    String::from_utf8(printed.to_vec())
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

/// With no store or no run `factory follow` answers `ok` with no run, in one
/// envelope in JSON mode and a note in human mode, and creates nothing; a
/// store of runs of other kinds has none to follow either.
#[test]
fn follow_without_a_run_answers_ok_with_none() {
    let absent = tempfile::tempdir().unwrap();
    let absent = absent.path().join("absent");
    let empty = tempfile::tempdir().unwrap();
    // A store whose only run is a clear run: none to follow.
    let (cleared, _store, _run) = follow_world_of(RunKind::Clear);
    for directory in [absent.as_path(), empty.path(), cleared.path()] {
        for json in [true, false] {
            let followed = follow_with(directory, json, &[], false, usize::MAX, &mut |_| {
                panic!("waited")
            });
            assert_eq!(followed.output.status, 0);
            assert!(followed.printed.is_empty());
            if json {
                let value = envelope(&followed.output);
                assert_eq!(value["code"], "ok", "{value}");
                assert_eq!(value["command"], "factory follow", "{value}");
                assert_eq!(
                    value["data"],
                    json!({"run": null, "worker": null, "text": "", "ended": true}),
                    "{value}"
                );
                schema::check_published("factory_follow.schema.json", &value["data"]).unwrap();
            } else {
                assert!(followed.output.stdout.is_empty());
                assert_eq!(
                    String::from_utf8_lossy(&followed.output.stderr),
                    "note: There is no run to follow.\n"
                );
            }
        }
    }
    assert!(!absent.exists());
    assert!(entries(empty.path()).is_empty());
}

/// `--worker` must be named by `factory.toml` (any spelling of its case, the
/// file's used); a file that does not read answers with its problems.
#[test]
fn follow_takes_only_a_worker_the_file_names() {
    let (directory, store, run) = follow_world();
    end_run(&store, run);
    std::fs::write(
        directory.path().join("logs").join(format!("run-{run}.log")),
        "x\n",
    )
    .unwrap();
    for (name, code) in [("ada", "ok"), ("Ada", "ok"), ("Grace", "usage_error")] {
        let followed = follow_with(
            directory.path(),
            true,
            &["--worker", name],
            false,
            usize::MAX,
            &mut |_| panic!("waited"),
        );
        if code == "ok" {
            let value = envelopes_of(&followed.printed);
            assert_eq!(value[0]["data"]["worker"], "Ada", "{name}");
        } else {
            let value = envelope(&followed.output);
            assert_eq!(value["code"], code, "{name}: {value}");
            assert_eq!(followed.output.status, 2);
            assert!(followed.printed.is_empty());
        }
    }
    // No file: the worker is not named. A file that is wrong: its problems.
    let bare = tempfile::tempdir().unwrap();
    let followed = follow_with(
        bare.path(),
        true,
        &["--worker", "Ada"],
        false,
        0,
        &mut |_| {},
    );
    assert_eq!(envelope(&followed.output)["code"], "usage_error");
    std::fs::write(bare.path().join("factory.toml"), "unknown = 1\n").unwrap();
    let followed = follow_with(
        bare.path(),
        true,
        &["--worker", "Ada"],
        false,
        0,
        &mut |_| {},
    );
    let value = envelope(&followed.output);
    assert_eq!(value["code"], "invalid_configuration", "{value}");
    assert_eq!(
        value["data"]["problems"][0]["code"], "unknown_key",
        "{value}"
    );
    // The file is not read without `--worker`.
    let followed = follow_with(bare.path(), true, &[], false, 0, &mut |_| {});
    assert_eq!(envelope(&followed.output)["code"], "ok");
}

/// A run that has ended: human output is the lines, rendered and cleared of
/// what a terminal acts on; JSON is the log's text and then the end. Nothing
/// is waited for.
#[test]
fn follow_prints_the_log_of_an_ended_run() {
    let (directory, store, run) = follow_world();
    let log = "plain\n\u{202e}rev\u{1b}[2Jersed\u{200b}\n{\"type\":\"assistant\",\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"a\\u001b]52;c;AA\\nb\"},{\"type\":\"tool_use\",\"name\":\"Bash\"}]}}\n{\"type\":\"result\",\"subtype\":\"success\",\"result\":\"done\"}";
    std::fs::write(
        directory.path().join("logs").join(format!("run-{run}.log")),
        log,
    )
    .unwrap();
    end_run(&store, run);

    let followed = follow_with(directory.path(), false, &[], false, usize::MAX, &mut |_| {
        panic!("waited")
    });
    assert_eq!(followed.output.status, 0);
    assert!(followed.output.stderr.is_empty());
    assert_eq!(
        String::from_utf8(followed.printed).unwrap(),
        "plain\nrev[2Jersed\na]52;c;AA\n  b\ntool: Bash\nresult: success\ndone\n"
    );

    let followed = follow_with(
        directory.path(),
        true,
        &["--worker", "Ada"],
        false,
        usize::MAX,
        &mut |_| panic!("waited"),
    );
    assert_eq!(followed.output.status, 0);
    let value = envelopes_of(&followed.printed);
    assert_eq!(value.len(), 3, "{value:?}");
    // The text as the log has it, the unfinished last line as it is; one
    // envelope for the whole lines and one for the line the end cut off.
    assert_eq!(
        value[0]["data"]["text"],
        log.rsplit_once('\n').unwrap().0.to_owned() + "\n"
    );
    assert_eq!(value[1]["data"]["text"], log.rsplit_once('\n').unwrap().1);
    assert_eq!(
        value[2]["data"],
        json!({"run": run, "worker": "Ada", "text": "", "ended": true})
    );
    for each in &value {
        assert_eq!(each["command"], "factory follow");
        schema::check_published("envelope.schema.json", each).unwrap();
        schema::check_published("factory_follow.schema.json", &each["data"]).unwrap();
    }
    assert_eq!(value[0]["data"]["ended"], false);
}

/// A run in progress is followed as its log grows and ends with it; with no
/// dispatcher and a log that stands still it is given up on after ten waits,
/// with `ended` false; Ctrl-C ends it with `ok` (R-30).
#[test]
fn follow_ends_with_the_run_gives_up_or_is_interrupted() {
    let (directory, store, run) = follow_world();
    let log = directory.path().join("logs").join(format!("run-{run}.log"));
    std::fs::write(&log, "one\n").unwrap();
    let append = |text: &str| {
        use std::io::Write;
        std::fs::OpenOptions::new()
            .append(true)
            .open(&log)
            .unwrap()
            .write_all(text.as_bytes())
            .unwrap();
    };

    // It grows, and the run ends at the third wait.
    let followed = follow_with(
        directory.path(),
        false,
        &[],
        true,
        usize::MAX,
        &mut |n| match n {
            1 => append("two\n"),
            2 => append("three\n"),
            _ => end_run(&store, run),
        },
    );
    assert_eq!(
        String::from_utf8_lossy(&followed.printed),
        "one\ntwo\nthree\n"
    );
    assert_eq!((followed.sleeps, followed.output.status), (3, 0));
    assert!(followed.output.stderr.is_empty());

    // Not ended, no dispatcher, and the log stands still.
    let (directory, _store, run) = follow_world();
    std::fs::write(
        directory.path().join("logs").join(format!("run-{run}.log")),
        "one\n",
    )
    .unwrap();
    let followed = follow_with(directory.path(), false, &[], false, usize::MAX, &mut |_| {});
    assert_eq!(String::from_utf8_lossy(&followed.printed), "one\n");
    assert_eq!((followed.sleeps, followed.output.status), (10, 0));
    assert_eq!(
        String::from_utf8_lossy(&followed.output.stderr),
        "note: No dispatcher is running and the log has not grown for 10 seconds: the run had not ended.\n"
    );
    let followed = follow_with(directory.path(), true, &[], false, usize::MAX, &mut |_| {});
    let value = envelopes_of(&followed.printed);
    assert_eq!(value.len(), 2, "{value:?}");
    assert_eq!(value[0]["data"]["text"], "one\n");
    assert_eq!(
        value[1]["data"],
        json!({"run": run, "worker": "Ada", "text": "", "ended": false})
    );
    assert_eq!(followed.output.status, 0);
    assert!(followed.output.stderr.is_empty());

    // Ctrl-C: `ok`, and nothing more printed.
    for json in [false, true] {
        let followed = follow_with(directory.path(), json, &[], true, 2, &mut |_| {});
        assert_eq!((followed.sleeps, followed.output.status), (2, 0));
        assert!(followed.output.stdout.is_empty() && followed.output.stderr.is_empty());
        assert!(!followed.printed.is_empty());
    }
}

/// A log that is a link planted in its place is not read: `invalid_path`,
/// with what it pointed at never printed; output that cannot be written ends
/// as an internal error.
#[cfg(unix)]
#[test]
fn follow_refuses_a_planted_log_and_a_failing_output() {
    let (directory, _store, run) = follow_world();
    let secret = directory.path().join("secret");
    std::fs::write(&secret, "secret\n").unwrap();
    std::os::unix::fs::symlink(
        &secret,
        directory.path().join("logs").join(format!("run-{run}.log")),
    )
    .unwrap();
    for json in [true, false] {
        let followed = follow_with(directory.path(), json, &[], true, usize::MAX, &mut |_| {
            panic!("waited")
        });
        assert_eq!(followed.output.status, 2, "json {json}");
        assert!(followed.printed.is_empty());
        let shown = if json {
            let value = envelope(&followed.output);
            assert_eq!(value["code"], "invalid_path", "{value}");
            value.to_string()
        } else {
            let text = String::from_utf8_lossy(&followed.output.stderr).into_owned();
            assert!(text.contains("code: invalid_path"), "{text}");
            text
        };
        assert!(!shown.contains("secret"), "{shown}");
    }

    // A writer that fails.
    struct Broken;
    impl Write for Broken {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::ErrorKind::BrokenPipe.into())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let (directory, _store, run) = follow_world();
    std::fs::write(
        directory.path().join("logs").join(format!("run-{run}.log")),
        "x\n",
    )
    .unwrap();
    let own = tempfile::tempdir().unwrap();
    let output = answer_follow(
        &service_for(own.path(), directory.path()),
        false,
        &matches(&["follow"]),
        &mut FollowEnvironment {
            out: &mut Broken,
            sleep: &mut |_| panic!("waited"),
            interrupted: &|| false,
            running: &|_| true,
        },
    );
    assert_eq!(output.status, 1);
    assert!(output.stdout.is_empty() && output.stderr.is_empty());
}

/// A service with no factory directory cannot be followed: `invalid_path`.
#[test]
fn follow_of_an_undeterminable_directory_is_invalid_path() {
    let own = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(own.path())
        .unwrap()
        .with_factory_directory(None);
    let output = answer_follow(
        &service,
        true,
        &matches(&["follow"]),
        &mut FollowEnvironment {
            out: &mut Vec::new(),
            sleep: &mut |_| panic!("waited"),
            interrupted: &|| false,
            running: &|_| false,
        },
    );
    assert_eq!(output.status, 2);
    assert_eq!(envelope(&output)["code"], "invalid_path");
}

// --- factory run given its host (Wave 07 Cycle 07, K-14, design Part H) ---

/// `factory run` with `sandbox` as the machine's check, its events in `out`.
#[cfg(target_os = "linux")]
fn run_with_sandbox(
    directory: &Path,
    flags: &[&str],
    json: bool,
    lock: &Path,
    out: &mut dyn std::io::Write,
    interrupted: bool,
    sandbox: &mut SandboxCheck<'_>,
) -> Output {
    let own = tempfile::tempdir().unwrap();
    let mut args = vec!["run"];
    args.extend_from_slice(flags);
    let mut sleep = |_: std::time::Duration| {};
    answer_run(
        &service_for(own.path(), directory),
        &mut session(json),
        &matches(&args),
        Some(lock),
        &Probe(false),
        &mut RunEnvironment {
            out,
            sleep: &mut sleep,
            window: &|work| work(&|| interrupted),
            sandbox,
        },
    )
}

/// A refusing sandbox check, and how often it was asked.
#[cfg(target_os = "linux")]
fn refusing(
    asked: &std::cell::Cell<usize>,
    check: &'static str,
    reason: &'static str,
) -> impl FnMut(&SandboxQuery<'_>) -> Result<SandboxSettings, SandboxRefusal> {
    move |_| {
        asked.set(asked.get() + 1);
        Err(SandboxRefusal {
            check,
            reason: reason.to_owned(),
        })
    }
}

/// A refusing stand-in answers `sandbox_unavailable` before the lock (R-12):
/// with a lock another holds, in one envelope of `factory_run`'s data, `path`
/// null, `reason` naming the check and no path, `problems` the
/// `invalid_sandbox_path` ones when `sandbox_paths` is the cause; no event, no
/// store, nothing created. It is asked after the directory and its folders and
/// the file, never before, and once, with what the machine gives it.
#[cfg(target_os = "linux")]
#[test]
fn a_refusing_sandbox_answers_sandbox_unavailable_before_the_lock() {
    let parent = tempfile::tempdir().unwrap();
    let lock = parent.path().join("run.lock");
    let held = manyhands::factory::FactoryLock::acquire(&lock).unwrap();
    let holder = parent.path().join("holder");
    std::fs::create_dir(&holder).unwrap();
    let directory = made_factory(&holder);
    let refused_paths = parent.path().join("refused paths");
    std::fs::create_dir(&refused_paths).unwrap();
    let with_paths = made_factory(&refused_paths);
    std::fs::write(
        with_paths.join("factory.toml"),
        format!("sandbox_paths = [\"/proc\"]\n{CONFIGURATION}"),
    )
    .unwrap();

    // Every row: (directory, the check and its reason, the problems).
    let proc_problem = json!([{"key": "sandbox_paths[0]", "code": "invalid_sandbox_path"}]);
    let rows = [
        (
            &directory,
            "bwrap",
            "bwrap was not found on PATH",
            json!([]),
        ),
        (&directory, "sandbox", "the sandbox check failed", json!([])),
        (
            &with_paths,
            "sandbox_paths",
            "the sandbox_paths check failed",
            proc_problem,
        ),
    ];
    for (directory, check, reason, problems) in rows {
        let before = (entries(parent.path()), entries(directory));
        let asked = std::cell::Cell::new(0);
        let mut out = Recorder::default();
        let answered = run_with_sandbox(
            directory,
            &[],
            true,
            &lock,
            &mut out,
            false,
            &mut refusing(&asked, check, reason),
        );
        let value = envelope(&answered);
        assert_eq!(value["code"], "sandbox_unavailable", "{check}: {value}");
        assert_eq!(value["command"], "factory run", "{value}");
        assert_eq!(value["data"]["code"], "sandbox_unavailable", "{value}");
        assert_eq!(value["data"]["path"], Value::Null, "{value}");
        assert_eq!(value["data"]["reason"], reason, "{value}");
        assert_eq!(value["data"]["problems"], problems, "{check}: {value}");
        assert_eq!(answered.status, 3, "{check}");
        assert_eq!(asked.get(), 1, "{check}: asked once");
        assert!(out.bytes.is_empty(), "an event was written for {check}");

        let human = run_with_sandbox(
            directory,
            &[],
            false,
            &lock,
            &mut out,
            false,
            &mut refusing(&asked, check, reason),
        );
        assert_eq!(human.status, 3, "{check}");
        assert!(human.stdout.is_empty());
        let stderr = String::from_utf8(human.stderr).unwrap();
        assert!(stderr.contains("code: sandbox_unavailable\n"), "{stderr}");
        assert!(stderr.contains(reason), "{stderr}");
        assert_eq!((entries(parent.path()), entries(directory)), before);
    }
    // `--once` and `--until-idle` run the same path, so they are refused in the
    // same way and at the same place (merge item 5, review M-8).
    for flag in ["--once", "--until-idle"] {
        let before = (entries(parent.path()), entries(&directory));
        let asked = std::cell::Cell::new(0);
        let mut out = Recorder::default();
        let answered = run_with_sandbox(
            &directory,
            &[flag],
            true,
            &lock,
            &mut out,
            false,
            &mut refusing(&asked, "bwrap", "bwrap was not found on PATH"),
        );
        let value = envelope(&answered);
        assert_eq!(value["code"], "sandbox_unavailable", "{flag}: {value}");
        assert_eq!(answered.status, 3, "{flag}");
        assert_eq!(asked.get(), 1, "{flag}: asked once");
        assert!(out.bytes.is_empty(), "an event was written for {flag}");
        assert_eq!(
            (entries(parent.path()), entries(&directory)),
            before,
            "{flag} created something"
        );
    }
    // The lock is still held: the answer came before it was asked for.
    assert!(manyhands::factory::FactoryLock::acquire(&lock).is_err());
    drop(held);

    // What comes before the sandbox is answered without asking it.
    let empty = parent.path().join("empty");
    std::fs::create_dir(&empty).unwrap();
    let broken = parent.path().join("broken");
    std::fs::create_dir(&broken).unwrap();
    let no_logs = made_factory(&broken);
    std::fs::remove_dir(no_logs.join("logs")).unwrap();
    for (directory, code) in [
        (&empty, "invalid_configuration"),
        (&no_logs, "invalid_path"),
    ] {
        let asked = std::cell::Cell::new(0);
        let mut out = Recorder::default();
        let answered = run_with_sandbox(
            directory,
            &[],
            true,
            &lock,
            &mut out,
            false,
            &mut refusing(&asked, "bwrap", "never"),
        );
        assert_eq!(envelope(&answered)["code"], code);
        assert_eq!(asked.get(), 0, "{code}: the sandbox was asked");
    }

    // A sandbox that passes is given the directory, the configuration and
    // the operator's data directory, and the run goes on to the lock.
    let seen = std::cell::RefCell::new(None);
    let mut out = Recorder::default();
    let mut passing = |query: &SandboxQuery<'_>| {
        *seen.borrow_mut() = Some((
            query.directory.to_owned(),
            query.config.operator.clone(),
            query.data_directory.to_owned(),
        ));
        passing_sandbox(query)
    };
    let answered = run_with_sandbox(&directory, &[], true, &lock, &mut out, true, &mut passing);
    assert_eq!(answered.status, 0);
    let (given, operator, data) = seen.borrow().clone().expect("the sandbox was asked");
    assert_eq!(given, std::path::absolute(&directory).unwrap());
    assert_eq!(operator, "Ada Lovelace <ada@example.com>");
    assert!(
        data.is_absolute() && data != directory.join("data"),
        "{data:?}"
    );
    let events = lines(&out.bytes);
    assert_eq!(events.last().unwrap()["reason"], "interrupt", "{events:?}");
}

/// `--dry-run` asks nothing of the sandbox: a check that refuses is never
/// asked, and the dry run's events are written as without one.
#[cfg(target_os = "linux")]
#[test]
fn a_dry_run_never_asks_the_sandbox() {
    let parent = tempfile::tempdir().unwrap();
    let directory = made_factory(parent.path());
    let lock = parent.path().join("run.lock");
    let asked = std::cell::Cell::new(0);
    let mut out = Recorder::default();
    let answered = run_with_sandbox(
        &directory,
        &["--dry-run"],
        true,
        &lock,
        &mut out,
        false,
        &mut refusing(&asked, "bwrap", "bwrap was not found on PATH"),
    );
    assert_eq!(answered.status, 0, "{:?}", answered.stdout);
    assert_eq!(asked.get(), 0, "a dry run asked the sandbox");
    let events = lines(&out.bytes);
    assert_eq!(events.last().unwrap()["reason"], "dry_run", "{events:?}");
}

/// A set-up factory with one repository, `x`, serving one agent,
/// `implementer`, whose harness is `claude`, and its worker `Ada`;
/// `harness_tables` follows the agents in `factory.toml`. The repository is a
/// clone of a local upstream whose remote is an SSH URL nothing contacts.
#[cfg(target_os = "linux")]
fn factory_with_an_agent(parent: &Path, harness_tables: &str) -> PathBuf {
    use manyhands::{
        factory::{
            AGENTS_DIRECTORY, ApprovedBy, DefinitionDigest, PriorState, RepositoryUrl,
            WORKFLOW_PATH, prepare_directory, record_fetch,
        },
        repository::{
            CommitIdentity, EnableRepositoryOutcome, EnableRepositoryRequest, OperationId,
            RefreshRepositoryRequest,
        },
    };
    let directory = parent.join("factory");
    prepare_directory(&directory).unwrap();
    let url = "ssh://git@example.invalid/x.git";
    let operator = "Olive Operator <olive@example.com>";
    std::fs::write(
        directory.join("factory.toml"),
        format!(
            "operator = \"{operator}\"\n\n[[repository]]\nname = \"x\"\nurl = \"{url}\"\n\n[agents.implementer]\nworkers = [\"Ada\"]\n{harness_tables}"
        ),
    )
    .unwrap();

    let workflow = format!(
        "statuses = [\"open\", \"review_ready\", \"merge_approved\"]\napproval = \"merge_approved\"\nserves = [{url:?}]\n"
    );
    let agent = "---\nharness: claude\ntake:\n  - queue: [build]\n---\nWork on {ticket}.\n";
    let ticket = "01ARZ3NDEKTSV4RRFFQ69G5FD0";
    let ticket_text = format!(
        "---\nmanyhands_managed: true\nmanyhands_kind: ticket\nid: {ticket}\ntitle: Build it\ntype: task\nstatus: open\nqueue: build\n---\nBody.\n"
    );
    let agent_path = format!("{AGENTS_DIRECTORY}/implementer.md");
    let ticket_path = format!(".manyhands/tickets/{ticket}/ticket.md");
    let files = [
        (
            ".manyhands/config.toml".to_owned(),
            "format_version = 1\nprimary_branch = \"main\"\npublication_remote = \"origin\"\n"
                .to_owned(),
        ),
        (WORKFLOW_PATH.to_owned(), workflow.clone()),
        (agent_path.clone(), agent.to_owned()),
        (ticket_path, ticket_text),
    ];
    let upstream = parent.join("upstream.git");
    let mut options = git2::RepositoryInitOptions::new();
    options.bare(true).initial_head("main");
    let bare = git2::Repository::init_opts(&upstream, &options).unwrap();
    let mut index = git2::Index::new().unwrap();
    for (path, text) in &files {
        index
            .add(&git2::IndexEntry {
                ctime: git2::IndexTime::new(0, 0),
                mtime: git2::IndexTime::new(0, 0),
                dev: 0,
                ino: 0,
                mode: 0o100644,
                uid: 0,
                gid: 0,
                file_size: text.len() as u32,
                id: bare.blob(text.as_bytes()).unwrap(),
                flags: 0,
                flags_extended: 0,
                path: path.as_bytes().to_vec(),
            })
            .unwrap();
    }
    let tree = bare.find_tree(index.write_tree_to(&bare).unwrap()).unwrap();
    let signature = git2::Signature::new(
        "Fixture",
        "fixture@example.invalid",
        &git2::Time::new(1_700_000_000, 0),
    )
    .unwrap();
    bare.commit(
        Some("refs/heads/main"),
        &signature,
        &signature,
        "fixture",
        &tree,
        &[],
    )
    .unwrap();
    let clone = directory.join("clones").join("x");
    let repository = git2::build::RepoBuilder::new()
        .clone(upstream.to_str().unwrap(), &clone)
        .unwrap();
    repository.remote_set_url("origin", url).unwrap();

    let service = RepositoryService::open_at(&directory.join("data")).unwrap();
    let enabled = service
        .enable(EnableRepositoryRequest {
            root: clone.clone(),
            primary_branch: "main".to_owned(),
            identity: Some(CommitIdentity {
                name: "Manyhands Factory".to_owned(),
                email: "noreply@manyhands.invalid".to_owned(),
            }),
            operation_id: OperationId::new(),
        })
        .unwrap();
    assert!(
        matches!(
            enabled,
            EnableRepositoryOutcome::Enabled { .. }
                | EnableRepositoryOutcome::AlreadyEnabled
                | EnableRepositoryOutcome::IndexPending(_)
        ),
        "the clone registers: {enabled:?}"
    );
    service
        .refresh_repository(RefreshRepositoryRequest {
            root: clone.clone(),
            operation_id: OperationId::new(),
        })
        .unwrap();
    let store = FactoryStore::open_or_create(&directory).unwrap();
    let source = RepositoryUrl::parse(url).unwrap();
    let now = OffsetDateTime::from_unix_timestamp(1_800_000_000).unwrap();
    store
        .register_repository(&source, "x", &clone.to_string_lossy(), now)
        .unwrap();
    store.confirm_ci(&source, operator, now).unwrap();
    for (path, text) in [(WORKFLOW_PATH, workflow.as_str()), (&agent_path, agent)] {
        store
            .approve(
                &source,
                path,
                text.as_bytes(),
                DefinitionDigest::of(text.as_bytes()),
                PriorState::Absent,
                ApprovedBy::Approve,
                now,
            )
            .unwrap();
    }
    record_fetch(&store, &repository, &source, "origin", "main").unwrap();
    let baseline = store.current_sequence().unwrap();
    store.set_up(&source, baseline, now).unwrap();
    directory
}

/// The agents the status and a dry run show as paused for `harness_unavailable`.
#[cfg(target_os = "linux")]
fn harness_pauses(value: &Value) -> Vec<(String, String)> {
    value
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| entry["reason"] == "harness_unavailable")
        .map(|entry| {
            (
                entry["agent"].as_str().unwrap().to_owned(),
                entry["repository"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

/// `factory status` and `factory run --dry-run` give the dispatcher the
/// harnesses this machine can run (K-12, K-9): `claude` is a built-in, so an
/// agent of it with no harness table is paused with `harness_unavailable` for
/// its missing login (and, where `claude` is not on `PATH`, its missing
/// program); one whose table names a program the sandbox finds, with a login
/// kept, is not; and one with a program that is nowhere is.
#[cfg(target_os = "linux")]
#[test]
fn status_and_a_dry_run_show_harness_unavailable_for_a_harness_the_file_does_not_name() {
    let unavailable = vec![("implementer".to_owned(), "x".to_owned())];
    let runnable = "\n[harness.claude]\ncommand = [\"/bin/sh\", \"-c\", \"{prompt}\"]\n";
    let missing = "\n[harness.claude]\ncommand = [\"/nonexistent/claude\", \"{prompt}\"]\n";
    for (tables, paused, label) in [
        ("", unavailable.clone(), "no harness table"),
        (missing, unavailable, "a program that is nowhere"),
        (runnable, Vec::new(), "a program the sandbox finds"),
    ] {
        let parent = tempfile::tempdir().unwrap();
        let parent = std::fs::canonicalize(parent.path()).unwrap();
        let directory = factory_with_an_agent(&parent, tables);
        let lock = parent.join("run.lock");
        if tables == runnable {
            // A made-up token, kept as `factory login` keeps it, makes the
            // built-in's login present.
            std::fs::create_dir_all(directory.join("logins/claude")).unwrap();
            std::fs::write(directory.join("logins/claude/token"), "made-up-token").unwrap();
        }

        let status = envelope(&status_of(&directory, &lock, true));
        assert_eq!(status["code"], "ok", "{label}: {status}");
        assert_eq!(status["data"]["problems"], json!([]), "{label}: {status}");
        assert_eq!(
            harness_pauses(&status["data"]["paused"]),
            paused,
            "{label}: {status}"
        );
        let human = String::from_utf8(status_of(&directory, &lock, false).stdout).unwrap();
        assert_eq!(
            human.contains(
                "paused agent=\"implementer\" repository=\"x\" reason=harness_unavailable\n"
            ),
            !paused.is_empty(),
            "{label}: {human}"
        );

        // `--watch` is given the same harness set (merge item 4): its first
        // reading, before the interrupt it is given, shows the same pauses.
        let own = tempfile::tempdir().unwrap();
        let mut watched = Vec::new();
        let ended = answer_watch(
            &service_for(own.path(), &directory),
            true,
            &matches(&["status", "--watch"]),
            Some(&lock),
            &Probe(false),
            &OffsetDateTime::now_utc,
            &mut WatchEnvironment {
                out: &mut watched,
                sleep: &mut |_| panic!("an interrupted watch waits for nothing"),
                interrupted: &|| true,
            },
        );
        assert_eq!(ended.status, 0, "{label}");
        let reading: Value = serde_json::from_slice(&watched).unwrap();
        assert_eq!(
            harness_pauses(&reading["data"]["paused"]),
            paused,
            "{label}: {reading}"
        );

        let asked = std::cell::Cell::new(0);
        let mut out = Recorder::default();
        let answered = run_with_sandbox(
            &directory,
            &["--dry-run"],
            true,
            &lock,
            &mut out,
            false,
            &mut refusing(&asked, "bwrap", "never"),
        );
        assert_eq!(answered.status, 0, "{label}");
        let events = lines(&out.bytes);
        let events_paused: Vec<(String, String)> = events
            .iter()
            .filter(|event| event["event"] == "paused" && event["reason"] == "harness_unavailable")
            .map(|event| {
                (
                    event["agent"].as_str().unwrap().to_owned(),
                    event["repository"].as_str().unwrap().to_owned(),
                )
            })
            .collect();
        assert_eq!(events_paused, paused, "{label}: {events:?}");
    }
}

/// A `PATH` of one folder holding `bwrap`, `pasta` and `ip`, as empty
/// executable files (the settings only name them; nothing here runs one).
#[cfg(target_os = "linux")]
fn path_with_fake_tools(folder: &Path) -> std::ffi::OsString {
    use std::os::unix::fs::PermissionsExt;
    for tool in ["bwrap", "pasta", "ip"] {
        let file = folder.join(tool);
        std::fs::write(&file, "").unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    folder.as_os_str().to_owned()
}

/// A report whose checks are `names` with their `states`, and a reason each
/// that a probe's finding would make: it holds an address and a path.
#[cfg(target_os = "linux")]
fn report_of(states: &[(&'static str, manyhands::factory::CheckState)]) -> CheckReport {
    let checks: Vec<manyhands::factory::Check> = states
        .iter()
        .map(|(name, state)| manyhands::factory::Check {
            name,
            state: *state,
            reason: "reached 192.168.1.7 and /home/ada/.ssh".to_owned(),
        })
        .collect();
    CheckReport {
        ready: checks
            .iter()
            .all(|check| check.state == manyhands::factory::CheckState::Ok),
        checks,
    }
}

/// The production check's part that is not a process (R-20, R-25): it asks
/// the Nix daemon only when `nix_daemon` is true and the tools are found,
/// gives the start check what `factory check` gives its own, names only the
/// failed check in its refusal (a probe's finding can hold a host address),
/// and builds the host's settings when the check passes.
#[cfg(target_os = "linux")]
#[test]
fn the_production_sandbox_check_names_only_the_check_that_failed() {
    use manyhands::factory::{
        CheckState::{Failed, Ok as Passed},
        NixSetting,
    };
    let parent = tempfile::tempdir().unwrap();
    let directory = parent.path().join("factory");
    let home = parent.path().join("home");
    let data = parent.path().join("data");
    let tools = parent.path().join("tools");
    let empty = parent.path().join("empty");
    for folder in [&home, &data, &tools, &empty] {
        std::fs::create_dir(folder).unwrap();
    }
    let with_tools = path_with_fake_tools(&tools);
    let program = Path::new("/the/worker");
    let configured = |nix_daemon: bool, harness: Option<&str>| {
        let mut config = FactoryConfig::without_file();
        config.nix_daemon = nix_daemon;
        config.harnesses = harness
            .map(|name| manyhands::factory::HarnessSpec {
                name: name.to_owned(),
                command: vec!["/bin/sh".to_owned(), "{prompt}".to_owned()],
                model_args: Vec::new(),
                model_after: 1,
                environment: Vec::new(),
                login: None,
                rate_limit_patterns: Vec::new(),
                login_refused_patterns: Vec::new(),
                error_event: None,
                home_sources: Vec::new(),
                rewrite: Vec::new(),
                own_folders: Vec::new(),
                credential_files: Vec::new(),
                cleared_caches: Vec::new(),
            })
            .into_iter()
            .collect();
        config
    };
    let all_ok: Vec<_> = [
        "bwrap",
        "pasta",
        "ip",
        "nix_daemon",
        "sandbox_paths",
        "sandbox",
    ]
    .into_iter()
    .map(|name| (name, Passed))
    .collect();

    // Every row: (PATH, nix_daemon, what the nix query answers, the report's
    // states, the refusal's check and reason or None for settings).
    type Row = (
        std::ffi::OsString,
        bool,
        NixTrust,
        Vec<(&'static str, manyhands::factory::CheckState)>,
        Option<(&'static str, &'static str)>,
    );
    let rows: Vec<(&str, Row)> = vec![
        (
            "no tool: the real check, nothing asked of nix",
            (
                empty.as_os_str().to_owned(),
                true,
                NixTrust::Trusted,
                Vec::new(),
                Some(("bwrap", "bwrap was not found on PATH")),
            ),
        ),
        (
            "the daemon trusts the operator",
            (
                with_tools.clone(),
                true,
                NixTrust::Trusted,
                vec![
                    ("bwrap", Passed),
                    ("pasta", Passed),
                    ("ip", Passed),
                    ("nix_daemon", Failed),
                ],
                Some(("nix_daemon", "the nix_daemon check failed")),
            ),
        ),
        (
            "a probe's finding is not published",
            (
                with_tools.clone(),
                false,
                NixTrust::NoDaemon,
                [all_ok.clone(), vec![("loopback", Failed)]].concat(),
                Some(("loopback", "the loopback check failed")),
            ),
        ),
        (
            "the sandbox did not start",
            (
                with_tools.clone(),
                false,
                NixTrust::NoDaemon,
                vec![
                    ("bwrap", Passed),
                    ("pasta", Passed),
                    ("ip", Passed),
                    ("nix_daemon", Passed),
                    ("sandbox_paths", Passed),
                    ("sandbox", Failed),
                ],
                Some(("sandbox", "the sandbox check failed")),
            ),
        ),
        (
            "passes with no daemon",
            (
                with_tools.clone(),
                false,
                NixTrust::NoDaemon,
                all_ok.clone(),
                None,
            ),
        ),
        (
            "passes with an untrusted daemon",
            (
                with_tools.clone(),
                true,
                NixTrust::Untrusted,
                all_ok.clone(),
                None,
            ),
        ),
    ];
    for (label, (path, nix_daemon, trust, states, refusal)) in rows {
        let config = configured(nix_daemon, Some("claude"));
        let asked_nix = std::cell::Cell::new(0);
        let started = std::cell::RefCell::new(None);
        let mut nix = |daemon: bool, _: &OsStr| {
            asked_nix.set(asked_nix.get() + 1);
            assert!(daemon, "nix is asked only for nix_daemon");
            trust
        };
        let mut start = |input: &CheckInput| {
            *started.borrow_mut() = Some((input.nix, input.nix_daemon, input.directory.clone()));
            report_of(&states)
        };
        let mut real_start = |input: &CheckInput| {
            manyhands::factory::check(input, &mut |_| {}, &manyhands::repository::SystemClock)
        };
        let query = SandboxQuery {
            directory: &directory,
            config: &config,
            path: &path,
            home: Some(&home),
            data_directory: &data,
        };
        let no_tools = states.is_empty();
        let answer = sandbox_settings(
            &query,
            program,
            &[],
            &mut nix,
            if no_tools {
                &mut real_start
            } else {
                &mut start
            },
        );
        match (answer, refusal) {
            (Err(refused), Some((check, reason))) => {
                assert_eq!(
                    refused,
                    SandboxRefusal {
                        check,
                        reason: reason.to_owned()
                    },
                    "{label}"
                );
                for text in [&refused.check.to_owned(), &refused.reason] {
                    assert!(
                        !text.contains("192.168") && !text.contains('/'),
                        "{label}: {text}"
                    );
                }
            }
            (Ok(settings), None) => {
                assert_eq!(settings.directory, directory, "{label}");
                assert_eq!(
                    settings.nix,
                    if trust == NixTrust::Untrusted {
                        NixSetting::Untrusted
                    } else {
                        NixSetting::Off
                    },
                    "{label}"
                );
                assert_eq!(settings.tools.bwrap, tools.join("bwrap"), "{label}");
                assert_eq!(settings.tools.pasta, tools.join("pasta"), "{label}");
                assert_eq!(settings.tools.ip, tools.join("ip"), "{label}");
                assert_eq!(
                    settings.harnesses.keys().collect::<Vec<_>>(),
                    ["claude"],
                    "{label}"
                );
                assert!(settings.read_only.is_empty(), "{label}");
                let seen = started.borrow().clone().expect("the start check ran");
                assert_eq!(seen.0, trust, "{label}: the trust it was given");
                assert_eq!(seen.1, nix_daemon, "{label}");
            }
            (answer, refusal) => panic!(
                "{label}: {} against {refusal:?}",
                if answer.is_ok() {
                    "settings"
                } else {
                    "a refusal"
                }
            ),
        }
        let expected_asked = usize::from(nix_daemon && !no_tools);
        assert_eq!(asked_nix.get(), expected_asked, "{label}: asks of nix");
    }
}

// --- factory login ---

/// What `factory login` was given by its fake environment, and what it did.
#[cfg(target_os = "linux")]
#[derive(Default)]
struct LoginSeen {
    /// The harnesses signed in, with the interrupt state each saw.
    signed: Vec<(String, Interrupt)>,
    /// The tokens kept, as the keeping was given them.
    kept: Vec<Option<Vec<u8>>>,
    /// The inputs the sign-in was given.
    inputs: Vec<(PathBuf, Vec<(OsString, OsString)>)>,
    /// What was asked at the terminal, with echo.
    asked: Vec<(String, bool)>,
}

/// A terminal that is typed at: what it is asked is recorded, and the typed
/// bytes go through a real `LineEditor`, as the device's do.
#[cfg(target_os = "linux")]
struct Typed {
    bytes: Vec<u8>,
    asked: std::rc::Rc<RefCell<Vec<(String, bool)>>>,
}

#[cfg(target_os = "linux")]
impl Terminal for Typed {
    fn write(&mut self, _: &str) -> io::Result<()> {
        Ok(())
    }

    fn ask(&mut self, prompt: &str, echo: bool) -> io::Result<Option<zeroize::Zeroizing<String>>> {
        use crate::terminal::{LineEditor, Step};
        self.asked.borrow_mut().push((prompt.to_owned(), echo));
        let mut editor = LineEditor::new(echo);
        for byte in std::mem::take(&mut self.bytes) {
            match editor.feed(byte) {
                Step::Pending(_) => {}
                Step::Done => return Ok(editor.finish()),
                Step::Cancel => return Ok(None),
            }
        }
        Ok(None)
    }
}

/// What a row of `factory login` varies.
#[cfg(target_os = "linux")]
struct LoginRow {
    json: bool,
    harness: &'static str,
    /// `None`: no terminal in the session.
    typed: Option<Vec<u8>>,
    /// Whether the device can be opened.
    device: bool,
    path: OsString,
    signs_in: Option<Result<SignedIn, LoginRefusal>>,
    /// `Some`: the keeping answers this; `None`: the library keeps it.
    keeps: Option<Result<(), LoginRefusal>>,
    interrupt: Interrupt,
}

#[cfg(target_os = "linux")]
fn login_row(path: OsString) -> LoginRow {
    LoginRow {
        json: true,
        harness: "claude",
        typed: Some(b"made-up-token-0123456789\r".to_vec()),
        device: true,
        path,
        signs_in: Some(Ok(SignedIn::Token)),
        keeps: None,
        interrupt: Interrupt::None,
    }
}

/// `factory login` over `service`, answered with fake sign-in and terminal.
/// The device is a file of the row's own, which receives what the CLI writes
/// to the terminal after the sign-in.
#[cfg(target_os = "linux")]
fn login_of(
    service: &RepositoryService,
    row: LoginRow,
    device_file: &Path,
) -> (Output, LoginSeen, Vec<u8>) {
    let seen = RefCell::new(LoginSeen::default());
    let asked = std::rc::Rc::new(RefCell::new(Vec::new()));
    let mut session = Session {
        json: row.json,
        interactive: row.typed.is_some(),
        terminal: row.typed.map(|bytes| {
            Box::new(Typed {
                bytes,
                asked: asked.clone(),
            }) as Box<dyn Terminal>
        }),
    };
    let open_terminal = || {
        row.device
            .then(|| {
                std::fs::OpenOptions::new()
                    .read(true)
                    .write(true)
                    .create(true)
                    .truncate(true)
                    .open(device_file)
                    .ok()
            })
            .flatten()
    };
    let interrupt = row.interrupt;
    let window = |work: &mut LoginWork<'_>| work(&|| interrupt);
    let mut signs_in = row.signs_in;
    let mut sign_in_fake = |input: &LoginInput,
                            harness: &HarnessSpec,
                            _: &std::fs::File,
                            now: &dyn Fn() -> Interrupt| {
        let mut seen = seen.borrow_mut();
        seen.signed.push((harness.name.clone(), now()));
        seen.inputs
            .push((input.directory.clone(), input.passed.clone()));
        match now() {
            Interrupt::None => signs_in.take().expect("one sign-in"),
            _ => Err(LoginRefusal::Cancelled),
        }
    };
    let keeps = row.keeps;
    let mut keep_fake =
        |input: &LoginInput, harness: &HarnessSpec, signed_in: &SignedIn, token: Option<&[u8]>| {
            seen.borrow_mut().kept.push(token.map(<[u8]>::to_vec));
            match keeps {
                Some(answer) => answer,
                None => keep(
                    &mut login_settings(input, &|| Interrupt::None),
                    harness,
                    signed_in,
                    token,
                ),
            }
        };
    let home = tempfile::tempdir().unwrap();
    let output = answer_login(
        service,
        &mut session,
        &matches(&["login", "--harness", row.harness]),
        &mut LoginEnvironment {
            path: row.path,
            passed: vec![(OsString::from("TERM"), OsString::from("xterm"))],
            home: Some(home.path().to_owned()),
            program: PathBuf::from("/the/worker"),
            open_terminal: &open_terminal,
            window: &window,
            sign_in: &mut sign_in_fake,
            keep: &mut keep_fake,
        },
    );
    let mut seen = seen.into_inner();
    seen.asked = asked.borrow().clone();
    let written = std::fs::read(device_file).unwrap_or_default();
    (output, seen, written)
}

/// The screen's reset is written after a sign-in that returns and after one
/// that panics, which leaves the terminal as it would otherwise have been.
#[cfg(target_os = "linux")]
#[test]
fn the_terminal_is_reset_when_the_sign_in_returns_or_panics() {
    let folder = tempfile::tempdir().unwrap();
    let reset = b"\x1b[?2004l\x1b[?1049l\x1b[?1000l\x1b[?1006l\x1b[?25h";
    for panics in [false, true] {
        let path = folder.path().join(format!("device-{panics}"));
        let device = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&path)
            .unwrap();
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            with_terminal_restored(&device, || {
                assert_eq!(std::fs::read(&path).unwrap(), b"", "nothing before");
                if panics {
                    panic!("the sign-in panicked");
                }
                7
            })
        }));
        assert_eq!(outcome.is_err(), panics);
        assert_eq!(std::fs::read(&path).unwrap(), reset, "panics: {panics}");
    }
}

/// A login kept lifts the pause its provider's refusal of the old one began;
/// a sign-in that was cancelled leaves it.
#[cfg(target_os = "linux")]
#[test]
fn a_kept_login_lifts_the_pause_of_a_refused_login() {
    use manyhands::factory::{RefusedLogin, RunEnded, RunKind, RunStep, StepChange};
    use std::os::unix::fs::PermissionsExt;
    let own = tempfile::tempdir().unwrap();
    let parent = tempfile::tempdir().unwrap();
    let tools = parent.path().join("tools");
    std::fs::create_dir(&tools).unwrap();
    let directory = parent.path().join("factory");
    std::fs::create_dir(&directory).unwrap();
    std::fs::set_permissions(&directory, std::fs::Permissions::from_mode(0o700)).unwrap();
    let service = service_for(own.path(), &directory);
    let store = FactoryStore::open_or_create(&directory).unwrap();
    let at = OffsetDateTime::from_unix_timestamp(1_800_000_000).unwrap();
    let run = store
        .start_run(
            &manyhands::factory::RepositoryUrl::parse("git@example.com:org/hub.git").unwrap(),
            &"01M4CC0VMTTNKVYS6XWQG4CK2A".parse().unwrap(),
            "agent",
            "Ada",
            RunKind::Run,
            at,
        )
        .unwrap();
    store
        .advance(
            run,
            RunStep::Ended,
            at,
            &StepChange {
                ended: Some(RunEnded::LoginRefused),
                login_refusal: Some(RefusedLogin {
                    harness: "claude".to_owned(),
                    worker: "Ada".to_owned(),
                    run,
                    since: at,
                }),
                ..StepChange::default()
            },
        )
        .unwrap();
    let paused = || store.login_refusals().unwrap().len();
    let device = parent.path().join("device");
    let with_tools = path_with_fake_tools(&tools);

    let mut cancelled = login_row(with_tools.clone());
    cancelled.signs_in = Some(Err(LoginRefusal::Cancelled));
    let (output, ..) = login_of(&service, cancelled, &device);
    assert_ne!(output.status, 0);
    assert_eq!(paused(), 1, "a login that was not kept lifts nothing");

    let mut kept = login_row(with_tools);
    kept.keeps = Some(Ok(()));
    let (output, ..) = login_of(&service, kept, &device);
    assert_eq!(output.status, 0, "{}", envelope(&output));
    assert_eq!(paused(), 0, "a kept login lifts the pause");
}

/// `factory login`'s answers, in the order of design Part E, each with its
/// data (K-7, decision 13).
#[cfg(target_os = "linux")]
#[test]
fn login_answers_each_case_of_its_design() {
    use std::os::unix::fs::PermissionsExt;
    let own = tempfile::tempdir().unwrap();
    let parent = tempfile::tempdir().unwrap();
    let tools = parent.path().join("tools");
    let empty = parent.path().join("empty");
    let device = parent.path().join("device");
    for folder in [&tools, &empty] {
        std::fs::create_dir(folder).unwrap();
    }
    let with_tools = path_with_fake_tools(&tools);
    let directory = parent.path().join("factory");
    let service = service_for(own.path(), &directory);
    let data = |harness: &str, kind: &str, kept: bool| json!({"harness": harness, "kind": kind, "kept": kept});

    // No factory directory is possible: `invalid_path`, with `factory run`'s data.
    let nowhere = RepositoryService::open_at(own.path())
        .unwrap()
        .with_factory_directory(None);
    let (output, seen, _) = login_of(&nowhere, login_row(with_tools.clone()), &device);
    let value = envelope(&output);
    assert_eq!(
        (output.status, &value["code"]),
        (2, &json!("invalid_path")),
        "{value}"
    );
    assert_eq!(value["command"], "factory login", "{value}");
    assert_eq!(value["data"]["code"], "invalid_path", "{value}");
    assert!(seen.signed.is_empty());

    // A `factory.toml` with a problem: `invalid_configuration`.
    std::fs::create_dir(&directory).unwrap();
    std::fs::set_permissions(&directory, std::fs::Permissions::from_mode(0o700)).unwrap();
    std::fs::write(directory.join("factory.toml"), "repository = [\n").unwrap();
    let (output, seen, _) = login_of(&service, login_row(with_tools.clone()), &device);
    let value = envelope(&output);
    assert_eq!(value["code"], "invalid_configuration", "{value}");
    assert_eq!(
        value["data"]["problems"],
        json!([{"key": "factory.toml", "code": "not_toml"}]),
        "{value}"
    );
    assert!(seen.signed.is_empty());
    std::fs::remove_file(directory.join("factory.toml")).unwrap();

    // A directory open to others: `invalid_path`, naming it, with the reason.
    std::fs::set_permissions(&directory, std::fs::Permissions::from_mode(0o755)).unwrap();
    let (output, seen, _) = login_of(&service, login_row(with_tools.clone()), &device);
    let value = envelope(&output);
    assert_eq!(value["code"], "invalid_path", "{value}");
    assert!(
        value["data"]["path"].is_string() && value["data"]["reason"].is_string(),
        "{value}"
    );
    assert!(seen.signed.is_empty());
    std::fs::set_permissions(&directory, std::fs::Permissions::from_mode(0o700)).unwrap();

    // An unknown harness, or one with no login: `usage_error`, no data.
    std::fs::write(
        directory.join("factory.toml"),
        "operator = \"Ada Lovelace <ada@example.com>\"\n\n[[repository]]\nname = \"hub\"\nurl = \"git@example.com:org/hub.git\"\n\n[harness.plain]\ncommand = [\"/bin/true\", \"{prompt}\"]\n",
    )
    .unwrap();
    for name in ["nonesuch", "plain"] {
        let mut row = login_row(with_tools.clone());
        row.harness = name;
        let (output, seen, _) = login_of(&service, row, &device);
        let value = envelope(&output);
        assert_eq!(
            (output.status, &value["code"]),
            (2, &json!("usage_error")),
            "{name}: {value}"
        );
        assert_eq!(value["data"], Value::Null, "{name}: {value}");
        assert!(seen.signed.is_empty());
    }

    // The tools missing: `sandbox_unavailable` with `factory_login` data.
    let (output, seen, _) = login_of(&service, login_row(empty.as_os_str().to_owned()), &device);
    let value = envelope(&output);
    assert_eq!(
        (output.status, &value["code"]),
        (3, &json!("sandbox_unavailable")),
        "{value}"
    );
    assert_eq!(value["data"], data("claude", "token", false), "{value}");
    schema::check_published("factory_login.schema.json", &value["data"]).unwrap();
    assert!(seen.signed.is_empty());
    let (output, _, _) = login_of(
        &service,
        LoginRow {
            json: false,
            ..login_row(empty.as_os_str().to_owned())
        },
        &device,
    );
    let text = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(
        text.contains("code: sandbox_unavailable\n")
            && text.contains("bwrap was not found on PATH"),
        "{text}"
    );

    // No terminal (none in the session, or no device): `usage_error`, no data.
    for (typed, device_opens) in [(None, true), (Some(Vec::new()), false)] {
        let row = LoginRow {
            typed,
            device: device_opens,
            ..login_row(with_tools.clone())
        };
        let (output, seen, _) = login_of(&service, row, &device);
        let value = envelope(&output);
        assert_eq!(
            (output.status, &value["code"]),
            (2, &json!("usage_error")),
            "{value}"
        );
        assert_eq!(value["data"], Value::Null, "{value}");
        assert!(seen.signed.is_empty());
    }

    // The directory is made when missing, with nothing else in it but what the
    // sign-in makes; a token sign-in is kept, with the markers a bracketed
    // paste leaves removed, and the terminal is reset after it.
    std::fs::remove_dir_all(&directory).unwrap();
    let mut row = login_row(with_tools.clone());
    row.typed = Some(b"\x1b[200~made-up-token-0123456789\x1b[201~\r".to_vec());
    let (output, seen, written) = login_of(&service, row, &device);
    let value = envelope(&output);
    assert_eq!(
        (output.status, &value["code"]),
        (0, &json!("ok")),
        "{value}"
    );
    assert_eq!(value["data"], data("claude", "token", true), "{value}");
    schema::check_published("factory_login.schema.json", &value["data"]).unwrap();
    assert_eq!(seen.kept, [Some(b"made-up-token-0123456789".to_vec())]);
    assert_eq!(seen.signed, [("claude".to_owned(), Interrupt::None)]);
    assert_eq!(
        seen.asked,
        [(
            "Paste the long-lived token `claude setup-token` printed after you signed in (not the code from the sign-in page): ".to_owned(),
            false
        )]
    );
    assert_eq!(
        written,
        b"\x1b[?2004l\x1b[?1049l\x1b[?1000l\x1b[?1006l\x1b[?25h"
    );
    assert_eq!(seen.inputs[0].0, directory);
    assert_eq!(
        std::fs::read(directory.join("logins/claude/token")).unwrap(),
        b"made-up-token-0123456789"
    );
    assert_eq!(
        std::fs::metadata(&directory).unwrap().permissions().mode() & 0o777,
        0o700
    );

    // A malformed token, or one the paste left nothing of: nothing is kept.
    // The keeping is the library's own, which refuses a token not of K-7's
    // form with `unlock_failed`; an empty answer or the end of input is
    // `cancelled`. Both carry `factory_login` data with `kept` false.
    std::fs::remove_dir_all(directory.join("logins/claude")).unwrap();
    for (typed, code, status) in [
        (&b"short\r"[..], "unlock_failed", 3),
        (&b"has a space in it 0123456789\r"[..], "unlock_failed", 3),
        (&b"\x1b[200~\x1b[201~\r"[..], "cancelled", 130),
        (&b"\r"[..], "cancelled", 130),
        (&b""[..], "cancelled", 130),
    ] {
        let row = LoginRow {
            typed: Some(typed.to_vec()),
            ..login_row(with_tools.clone())
        };
        let (output, _, _) = login_of(&service, row, &device);
        let value = envelope(&output);
        assert_eq!(
            (output.status, &value["code"]),
            (status, &json!(code)),
            "{typed:?}: {value}"
        );
        assert_eq!(
            value["data"],
            data("claude", "token", false),
            "{typed:?}: {value}"
        );
        assert!(!directory.join("logins/claude/token").exists(), "{typed:?}");
    }

    // White space around a pasted token, with or without the paste markers
    // and on either side of them, is not part of it: the kept token is what
    // is between.
    for (typed, kept) in [
        (
            &b"  made-up-token-0123456789  \r"[..],
            "made-up-token-0123456789",
        ),
        (
            &b"\x1b[200~ made-up-token-0123456789 \x1b[201~\r"[..],
            "made-up-token-0123456789",
        ),
        (
            &b" \x1b[200~made-up-token-0123456789\x1b[201~ \r"[..],
            "made-up-token-0123456789",
        ),
    ] {
        std::fs::remove_dir_all(directory.join("logins/claude")).ok();
        let row = LoginRow {
            typed: Some(typed.to_vec()),
            ..login_row(with_tools.clone())
        };
        let (output, seen, _) = login_of(&service, row, &device);
        let value = envelope(&output);
        assert_eq!(value["code"], "ok", "{typed:?}: {value}");
        assert_eq!(seen.kept, [Some(kept.as_bytes().to_vec())], "{typed:?}");
        assert_eq!(
            std::fs::read(directory.join("logins/claude/token")).unwrap(),
            kept.as_bytes(),
            "{typed:?}"
        );
    }
    for (answer, trimmed) in [
        ("  tok  ", "tok"),
        ("[200~tok[201~", "tok"),
        (" [200~ tok [201~ ", "tok"),
        ("[200~[201~", ""),
        ("   ", ""),
        ("a b", "a b"),
    ] {
        assert_eq!(pasted_token(answer), trimmed, "{answer:?}");
    }

    // A malformed answer says what it is, in the human form, in words that
    // do not repeat it; the sign-in page's code is one.
    std::fs::remove_dir_all(directory.join("logins/claude")).ok();
    let row = LoginRow {
        typed: Some(b"4bC9x-Lq#Zm81QWE0aBcDeFgH\r".to_vec()),
        json: false,
        ..login_row(with_tools.clone())
    };
    let (output, _, _) = login_of(&service, row, &device);
    let text = String::from_utf8_lossy(&output.stderr).into_owned();
    assert_eq!(output.status, 3, "{text}");
    assert!(
        text.contains("code: unlock_failed\n")
            && text.contains("that is not a token")
            && text.contains("the code on the sign-in page is not one"),
        "{text}"
    );
    assert!(!text.contains("4bC9x-Lq#Zm81QWE0aBcDeFgH"), "{text}");
    assert!(!directory.join("logins/claude/token").exists());

    // In the human form `factory login` heads `unlock_failed` and `busy` with
    // words about the sign-in, not the key's or the repository's; the JSON
    // keeps the registry's message per code.
    // The `busy` headline names a run holding the login only for a shared
    // login (Codex's); a token or imported login says that a sign-in is in
    // progress or the login could not be kept.
    let in_progress =
        "error: A sign-in of this harness is in progress, or its login could not be kept.\n";
    let held = "error: A sign-in of this harness is in progress, or a run of this harness holds its login.\n";
    for (refusal, code, headlines, registry) in [
        (
            LoginRefusal::Failed("the sign-in did not complete"),
            "unlock_failed",
            [
                ("claude", "error: The sign-in did not finish.\n"),
                ("codex", "error: The sign-in did not finish.\n"),
                ("opencode", "error: The sign-in did not finish.\n"),
            ],
            "The key could not be unlocked.",
        ),
        (
            LoginRefusal::Busy("another sign-in of this harness is in progress"),
            "busy",
            [
                ("claude", in_progress),
                ("codex", held),
                ("opencode", in_progress),
            ],
            "The repository is busy; try again.",
        ),
    ] {
        for (harness, headline) in headlines {
            for (via_sign_in, json) in [(true, false), (false, false), (true, true), (false, true)]
            {
                let mut row = login_row(with_tools.clone());
                row.harness = harness;
                row.json = json;
                if via_sign_in {
                    row.signs_in = Some(Err(refusal));
                } else {
                    row.keeps = Some(Err(refusal));
                }
                let (output, _, _) = login_of(&service, row, &device);
                if json {
                    let value = envelope(&output);
                    assert_eq!(value["code"], code, "{value}");
                    assert_eq!(value["message"], registry, "{value}");
                } else {
                    let text = String::from_utf8_lossy(&output.stderr).into_owned();
                    assert!(
                        text.starts_with(headline) && text.contains(&format!("code: {code}\n")),
                        "{harness}: {text}"
                    );
                    assert!(!text.contains(registry), "{text}");
                }
            }
        }
    }

    // The sign-in's refusals: a program that exited non-zero is
    // `unlock_failed`, an operator who ended it `cancelled`, a login in
    // progress or held by a Codex run `busy` (no data); each keeps nothing and
    // asks for no token.
    for (refusal, code, status, has_data) in [
        (
            LoginRefusal::Failed("the sign-in did not complete"),
            "unlock_failed",
            3,
            true,
        ),
        (LoginRefusal::Cancelled, "cancelled", 130, true),
        (
            LoginRefusal::Busy("another sign-in of this harness is in progress"),
            "busy",
            5,
            false,
        ),
    ] {
        let row = LoginRow {
            signs_in: Some(Err(refusal)),
            ..login_row(with_tools.clone())
        };
        let (output, seen, _) = login_of(&service, row, &device);
        let value = envelope(&output);
        assert_eq!(
            (output.status, &value["code"]),
            (status, &json!(code)),
            "{value}"
        );
        assert_eq!(
            value["data"],
            if has_data {
                data("claude", "token", false)
            } else {
                Value::Null
            },
            "{value}"
        );
        assert!(seen.kept.is_empty() && seen.asked.is_empty(), "{code}");
    }
    let row = LoginRow {
        signs_in: Some(Err(LoginRefusal::Busy(
            "a Codex run may hold the login; stop Codex runs first and try again",
        ))),
        json: false,
        ..login_row(with_tools.clone())
    };
    let (output, _, _) = login_of(&service, row, &device);
    let text = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(
        text.contains("code: busy\n") && text.contains("a Codex run may hold the login"),
        "{text}"
    );

    // A keeping that is `busy` (a lock not had in time, a rename that failed).
    let row = LoginRow {
        keeps: Some(Err(LoginRefusal::Busy(
            "a Codex run may hold the login; stop Codex runs first and try again",
        ))),
        ..login_row(with_tools.clone())
    };
    let (output, _, _) = login_of(&service, row, &device);
    let value = envelope(&output);
    assert_eq!(
        (output.status, &value["code"]),
        (5, &json!("busy")),
        "{value}"
    );

    // The window's state reaches the sign-in; an interrupt is `cancelled`.
    for interrupt in [Interrupt::End, Interrupt::EndNow] {
        let row = LoginRow {
            interrupt,
            ..login_row(with_tools.clone())
        };
        let (output, seen, _) = login_of(&service, row, &device);
        let value = envelope(&output);
        assert_eq!(value["code"], "cancelled", "{interrupt:?}: {value}");
        assert_eq!(seen.signed[0].1, interrupt);
        assert!(seen.kept.is_empty());
    }

    // A shared login is kept as the files the sign-in left, with no question
    // asked; an imported one as its export.
    let shared = SignedIn::Shared(vec![(
        "auth.json".to_owned(),
        zeroize::Zeroizing::new(b"{\"tokens\":{}}".to_vec()),
    )]);
    let row = LoginRow {
        harness: "codex",
        signs_in: Some(Ok(shared)),
        ..login_row(with_tools.clone())
    };
    let (output, seen, _) = login_of(&service, row, &device);
    let value = envelope(&output);
    assert_eq!(value["data"], data("codex", "shared", true), "{value}");
    assert!(seen.asked.is_empty());
    assert_eq!(
        std::fs::read(directory.join("logins/codex/auth.json")).unwrap(),
        b"{\"tokens\":{}}"
    );
    let imported = SignedIn::Imported(zeroize::Zeroizing::new(b"{\"made\":\"up\"}".to_vec()));
    let row = LoginRow {
        harness: "opencode",
        signs_in: Some(Ok(imported)),
        json: false,
        ..login_row(with_tools.clone())
    };
    let (output, _, _) = login_of(&service, row, &device);
    assert_eq!(output.status, 0);
    let text = String::from_utf8(output.stdout).unwrap();
    assert_eq!(
        text,
        "Signed in to opencode (imported login kept); it takes effect at the next run.\n"
    );
    assert_eq!(
        std::fs::read(directory.join("logins/opencode/auth.json")).unwrap(),
        b"{\"made\":\"up\"}"
    );
}

/// A cleanup-only abandon says the leftover local branch and worktree stay and
/// that a person removes them, as `context retire` refuses them.
#[test]
fn abandon_close_guidance_for_a_cleanup_only_stop_says_the_leftovers_stay() {
    let data = FactoryAbandonCloseDto {
        ticket: TICKET.to_owned(),
        repository: Some("example.com/org/hub".to_owned()),
        run: Some(3),
        operation_id: Some("01M9GN6FHPJM8SAGQN6RN7WCYN".to_owned()),
        step: Some("published".to_owned()),
        context_reset: false,
        primary_reset: false,
        cleanup_only: true,
        kept_commits: Vec::new(),
        applied: true,
    };
    let human = abandon_close_text(&data);
    let note = human.notes.join("\n");
    assert!(
        note.contains("a person removes them in the factory's clone"),
        "{note}"
    );
    assert!(note.contains("`context retire` refuses them"), "{note}");
    assert!(!note.contains("until `context retire` removes"), "{note}");
}
