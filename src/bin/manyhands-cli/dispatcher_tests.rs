use std::path::{Path, PathBuf};

use manyhands::{
    canonical::ItemId,
    factory::{
        Candidate, ConfigProblem, ConfigProblemCode, FactoryStatus, FactoryStore, IdleReason,
        PauseReason, RepositoryState, RepositoryStatus, SkipReason, StopKind, WorkerStatus,
    },
    repository::ProcessProbe,
};
use serde_json::{Value, json};
use time::OffsetDateTime;

use super::*;
use crate::{catalog, parse};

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
            },
            RepositoryStatus {
                name: "odd \"one\"".to_owned(),
                url: "ssh://git@example.com/org/odd.git".to_owned(),
                state: RepositoryState::CloneMissing,
                skip: Some(SkipReason::CloneMissing),
                last_poll: None,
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
                    "last_poll": {"code": "ok", "at": "2026-12-08T10:00:05.000000000Z"}
                },
                {
                    "name": "odd \"one\"",
                    "url": "ssh://git@example.com/org/odd.git",
                    "state": "clone_missing",
                    "skip": "clone_missing",
                    "last_poll": null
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
                "reason": "the clone \\ is \"missing\"\u{202e}"
            }]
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
            "repository name=\"main\" url=\"ssh://git@example.com/org/main.git\" state=ready skip=null last_poll_code=\"ok\" last_poll_at=\"2026-12-08T10:00:05.000000000Z\"\n",
            "repository name=\"odd \\\"one\\\"\" url=\"ssh://git@example.com/org/odd.git\" state=clone_missing skip=clone_missing last_poll=null\n",
            "other root=\"/srv/other\\u{1b}[31m\"\n",
            "worker name=\"builder 1\" agent=\"build\" holds=\"01M4CC0VMTTNKVYS6XWQG4CK2A\" idle=null would_take_repository=\"main\" would_take_ticket=\"01M4CC0VMTTNKVYS6XWQG4CK2A\" would_take_slug=\"mh-vh-k9x2b\" would_take_title=null would_take_priority=1\n",
            "worker name=\"builder 2\" agent=\"build\" holds=null idle=nothing_matches would_take=null\n",
            "paused agent=\"build\" repository=\"main\" reason=workflow_waiting\n",
            "told subject=\"skip:odd\" reason=\"the clone \\\\ is \\\"missing\\\"\\u{202e}\"\n",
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
    let store = FactoryStore::open_or_create(&data).unwrap();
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
    let store = FactoryStore::open_or_create(&data).unwrap();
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

/// `--watch` and `--id` of `factory status` are catalogued and answer
/// `command_unavailable` before the directory is read, whatever it holds.
#[test]
fn status_watch_and_id_answer_command_unavailable_before_reading() {
    let own = tempfile::tempdir().unwrap();
    let parent = tempfile::tempdir().unwrap();
    let directory = parent.path().join("factory");
    for flags in [vec!["--watch"], vec!["--id", TICKET]] {
        let mut args = vec!["status"];
        args.extend(flags);
        let output = factory_status(
            &service_for(own.path(), &directory),
            &session(true),
            &matches(&args),
            None,
            &Probe(false),
        );
        let value = envelope(&output);
        assert_eq!(value["code"], "command_unavailable", "{value}");
        assert_eq!(value["command"], "factory status", "{value}");
        assert_eq!(output.status, 2);
    }
    let human = factory_status(
        &service_for(own.path(), &directory),
        &session(false),
        &matches(&["status", "--watch"]),
        None,
        &Probe(false),
    );
    assert!(
        String::from_utf8(human.stderr)
            .unwrap()
            .contains("factory status --watch arrives with Cycle 06b"),
    );
}

/// The two verbs whose handlers have not landed answer `command_unavailable`.
#[test]
fn setup_and_run_answer_command_unavailable_until_its_handler_lands() {
    for (verb, output) in [
        ("factory setup", factory_setup(&session(true))),
        ("factory run", factory_run(&session(true))),
    ] {
        let value = envelope(&output);
        assert_eq!(value["code"], "command_unavailable", "{value}");
        assert_eq!(value["command"], verb);
    }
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
