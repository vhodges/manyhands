//! `factory follow`'s library (Wave 07 Cycle 07b, K-10, Part G): the choice of
//! the run, the reading of its log as it grows and what is shown of it. No test
//! waits: the sleeps are the tests' own, and they are what grows the log.

use std::{
    cell::{Cell, RefCell},
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use time::OffsetDateTime;

use super::follow::shown;
use super::{
    FactoryStore, FollowEnd, FollowFault, FollowSession, Followed, LogTail, Part, RepositoryUrl,
    RunEnded, RunKind, RunStep, StepChange, choose_run, follow, printable, render,
};
use crate::canonical::ItemId;

const TICKET: &str = "01M91AM8JV71BNVYGNJHXTCAPR";

fn at(seconds: i128) -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp_nanos(1_800_000_000_123_456_789 + seconds * 1_000_000_000)
        .unwrap()
}

/// A factory directory with its `logs` folder and its store.
fn world() -> (tempfile::TempDir, FactoryStore) {
    let directory = tempfile::tempdir().unwrap();
    fs::create_dir(directory.path().join("logs")).unwrap();
    let store = FactoryStore::open_or_create(directory.path()).unwrap();
    (directory, store)
}

fn start(store: &FactoryStore, worker: &str, kind: RunKind, seconds: i128) -> i64 {
    store
        .start_run(
            &RepositoryUrl::from_normalised("example.com/org/hub").unwrap(),
            &TICKET.parse::<ItemId>().unwrap(),
            "agent",
            worker,
            kind,
            at(seconds),
        )
        .unwrap()
}

fn end(store: &FactoryStore, run: i64, seconds: i128) {
    store
        .advance(
            run,
            RunStep::Ended,
            at(seconds),
            &StepChange {
                ended: Some(RunEnded::Exited(0)),
                ..StepChange::default()
            },
        )
        .unwrap();
}

fn log_of(directory: &Path, run: i64) -> PathBuf {
    directory.join("logs").join(format!("run-{run}.log"))
}

fn append(path: &Path, bytes: &[u8]) {
    use std::io::Write;
    fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .unwrap()
        .write_all(bytes)
        .unwrap();
}

fn chosen(store: &FactoryStore, worker: Option<&str>) -> Option<(i64, bool)> {
    choose_run(store, worker)
        .unwrap()
        .map(|followed| (followed.run, followed.ended))
}

#[test]
fn which_run() {
    // Nothing in a store of no runs; a store that holds no runs table at all.
    let (directory, store) = world();
    assert_eq!(chosen(&store, None), None);
    assert_eq!(chosen(&store, Some("Ada")), None);
    let bare = tempfile::tempdir().unwrap();
    rusqlite::Connection::open(bare.path().join("store.sqlite3")).unwrap();
    let bare = FactoryStore::open_existing(bare.path()).unwrap().unwrap();
    assert_eq!(chosen(&bare, None), None);

    // Only a release and a clear run: none to follow.
    let release = start(&store, "Ada", RunKind::Release, 1);
    let clear = start(&store, "Ada", RunKind::Clear, 2);
    assert_eq!(chosen(&store, None), None);
    assert_eq!(chosen(&store, Some("Ada")), None);

    // Ada's earlier run ended, her later one ended; Grace's is in progress.
    let first = start(&store, "Ada", RunKind::Run, 3);
    end(&store, first, 4);
    let grace = start(&store, "Grace", RunKind::Run, 5);
    let second = start(&store, "Ada", RunKind::Run, 6);
    end(&store, second, 7);
    // A release and a clear run in progress after them are passed over.
    let _late_release = start(&store, "Ada", RunKind::Release, 8);
    let _late_clear = start(&store, "Grace", RunKind::Clear, 9);
    let _ = (release, clear);

    // A worker: the run in progress, else its latest.
    assert_eq!(chosen(&store, Some("Grace")), Some((grace, false)));
    assert_eq!(chosen(&store, Some("Ada")), Some((second, true)));
    // A worker that never ran.
    assert_eq!(chosen(&store, Some("Nobody")), None);
    // No worker: the run in progress that began last.
    let followed = choose_run(&store, None).unwrap().unwrap();
    assert_eq!(
        followed,
        Followed {
            run: grace,
            worker: "Grace".to_owned(),
            ended: false
        }
    );

    // Two in progress: the one that began last; the end of the later one
    // leaves the earlier.
    let third = start(&store, "Ada", RunKind::Run, 10);
    assert_eq!(chosen(&store, None), Some((third, false)));
    assert_eq!(chosen(&store, Some("Ada")), Some((third, false)));
    end(&store, third, 11);
    assert_eq!(chosen(&store, None), Some((grace, false)));
    // None in progress: the latest of all, whichever worker.
    end(&store, grace, 12);
    assert_eq!(chosen(&store, None), Some((third, true)));
    assert_eq!(chosen(&store, Some("Grace")), Some((grace, true)));
    drop(directory);
}

/// What a follow printed and how it went.
struct Outcome {
    end: Result<FollowEnd, FollowFault>,
    texts: Vec<String>,
    lines: Vec<String>,
    sleeps: usize,
}

/// Follows `followed`, calling `on_sleep(n)` at the n-th sleep, counted from
/// one, before the follow reads again; `running` and `interrupted` are the
/// tests' own, given the number of sleeps so far.
fn run_follow(
    directory: &Path,
    store: &FactoryStore,
    followed: &Followed,
    running: &dyn Fn(usize) -> bool,
    interrupted: &dyn Fn(usize) -> bool,
    on_sleep: &mut dyn FnMut(usize),
) -> Outcome {
    let texts = RefCell::new(Vec::new());
    let lines = RefCell::new(Vec::new());
    let sleeps = Cell::new(0usize);
    let on_sleep = RefCell::new(on_sleep);
    let end = follow(
        directory,
        store,
        followed,
        &mut FollowSession {
            out: &mut |part: Part| {
                texts.borrow_mut().push(part.text);
                lines.borrow_mut().extend(part.lines);
                Ok(())
            },
            sleep: &mut |duration| {
                assert_eq!(duration, Duration::from_secs(1));
                sleeps.set(sleeps.get() + 1);
                (on_sleep.borrow_mut())(sleeps.get());
            },
            interrupted: &|| interrupted(sleeps.get()),
            running: &|| running(sleeps.get()),
        },
    );
    Outcome {
        end,
        texts: texts.into_inner(),
        lines: lines.into_inner(),
        sleeps: sleeps.get(),
    }
}

fn by_run(store: &FactoryStore, run: i64) -> Followed {
    Followed {
        run,
        worker: "Ada".to_owned(),
        ended: store
            .connection
            .query_row(
                "SELECT ended_at IS NOT NULL FROM runs WHERE id = ?1",
                [run],
                |row| row.get(0),
            )
            .unwrap(),
    }
}

#[test]
fn following() {
    // A log that grows between sleeps, a line and a character split across
    // reads, until the run ends: what the end leaves unread is read first.
    let (directory, store) = world();
    let run = start(&store, "Ada", RunKind::Run, 1);
    let log = log_of(directory.path(), run);
    append(&log, b"one\ntwo\n");
    let result = run_follow(
        directory.path(),
        &store,
        &by_run(&store, run),
        &|_| false,
        &|_| false,
        &mut |n| match n {
            1 => append(&log, b"three\nfour\nfi"),
            2 => append(&log, b"ve\ncaf\xC3"),
            3 => append(&log, b"\xA9\nsix"),
            4 => {
                append(&log, b"\n");
                end(&store, run, 5);
            }
            _ => panic!("slept again"),
        },
    );
    assert!(
        matches!(result.end, Ok(FollowEnd::Ended)),
        "{:?}",
        result.end
    );
    assert_eq!(
        result.lines,
        ["one", "two", "three", "four", "five", "caf\u{e9}", "six"]
    );
    assert_eq!(
        result.texts.concat(),
        "one\ntwo\nthree\nfour\nfive\ncaf\u{e9}\nsix\n"
    );
    assert_eq!(result.sleeps, 4);

    // A run that ended without its last line's break: that line is shown.
    let run = start(&store, "Ada", RunKind::Run, 20);
    append(&log_of(directory.path(), run), b"whole\npartial");
    end(&store, run, 21);
    let result = run_follow(
        directory.path(),
        &store,
        &by_run(&store, run),
        &|_| false,
        &|_| false,
        &mut |_| panic!("slept"),
    );
    assert!(matches!(result.end, Ok(FollowEnd::Ended)));
    assert_eq!(result.lines, ["whole", "partial"]);
    assert_eq!(result.texts.concat(), "whole\npartial");
    assert_eq!(result.sleeps, 0);

    // A log that does not exist yet is waited for; a run that ended with no
    // log is at its end.
    let run = start(&store, "Ada", RunKind::Run, 30);
    let log = log_of(directory.path(), run);
    let result = run_follow(
        directory.path(),
        &store,
        &by_run(&store, run),
        &|_| false,
        &|_| false,
        &mut |n| match n {
            1 | 2 => {}
            3 => append(&log, b"late\n"),
            4 => end(&store, run, 31),
            _ => panic!("slept again"),
        },
    );
    assert!(matches!(result.end, Ok(FollowEnd::Ended)));
    assert_eq!(result.lines, ["late"]);
    let run = start(&store, "Ada", RunKind::Run, 40);
    end(&store, run, 41);
    let result = run_follow(
        directory.path(),
        &store,
        &by_run(&store, run),
        &|_| false,
        &|_| false,
        &mut |_| panic!("slept"),
    );
    assert!(matches!(result.end, Ok(FollowEnd::Ended)));
    assert!(result.lines.is_empty() && result.texts.is_empty());

    // No dispatcher and a log that does not grow for ten seconds: the end,
    // with the run not ended; growth begins the ten seconds again; a
    // dispatcher that runs is waited for however long the log is still.
    let run = start(&store, "Ada", RunKind::Run, 50);
    let log = log_of(directory.path(), run);
    append(&log, b"a\n");
    let result = run_follow(
        directory.path(),
        &store,
        &by_run(&store, run),
        &|_| false,
        &|_| false,
        &mut |_| {},
    );
    assert!(matches!(result.end, Ok(FollowEnd::Idle)));
    assert_eq!((result.sleeps, result.lines), (10, vec!["a".to_owned()]));
    let result = run_follow(
        directory.path(),
        &store,
        &by_run(&store, run),
        &|_| false,
        &|_| false,
        &mut |n| {
            if n == 5 {
                append(&log, b"b\n");
            }
        },
    );
    assert!(matches!(result.end, Ok(FollowEnd::Idle)));
    assert_eq!(
        (result.sleeps, result.lines),
        (15, vec!["a".to_owned(), "b".to_owned()])
    );
    // The boundary, for a log that never grew (none yet) and for one that
    // grew at the first read: the dispatcher is not asked, and the follow does
    // not end, at nine waits; it is asked, and the follow ends, at ten.
    let never = start(&store, "Ada", RunKind::Run, 55);
    for run in [never, run] {
        let asked = RefCell::new(Vec::new());
        let result = run_follow(
            directory.path(),
            &store,
            &by_run(&store, run),
            &|slept| {
                asked.borrow_mut().push(slept);
                false
            },
            &|_| false,
            &mut |_| {},
        );
        assert!(matches!(result.end, Ok(FollowEnd::Idle)));
        assert_eq!(result.sleeps, 10, "run {run}");
        assert_eq!(*asked.borrow(), [10], "run {run}");
    }
    // The dispatcher is checked once the ten seconds are over: it runs, and
    // the run's end is what the follow waits for.
    let result = run_follow(
        directory.path(),
        &store,
        &by_run(&store, run),
        &|_| true,
        &|_| false,
        &mut |n| {
            if n == 40 {
                end(&store, run, 51);
            }
        },
    );
    assert!(matches!(result.end, Ok(FollowEnd::Ended)));
    assert_eq!(result.sleeps, 40);
    // The dispatcher stops running at the thirtieth second of stillness.
    let run = start(&store, "Ada", RunKind::Run, 60);
    let result = run_follow(
        directory.path(),
        &store,
        &by_run(&store, run),
        &|slept| slept < 30,
        &|_| false,
        &mut |_| {},
    );
    assert!(matches!(result.end, Ok(FollowEnd::Idle)));
    assert_eq!(result.sleeps, 30);

    // An interrupt ends it, after what was read is out.
    let run = start(&store, "Ada", RunKind::Run, 70);
    append(&log_of(directory.path(), run), b"x\n");
    let result = run_follow(
        directory.path(),
        &store,
        &by_run(&store, run),
        &|_| true,
        &|slept| slept >= 2,
        &mut |_| {},
    );
    assert!(matches!(result.end, Ok(FollowEnd::Interrupted)));
    assert_eq!((result.sleeps, result.lines), (2, vec!["x".to_owned()]));
    let result = run_follow(
        directory.path(),
        &store,
        &by_run(&store, run),
        &|_| true,
        &|_| true,
        &mut |_| panic!("slept"),
    );
    assert!(matches!(result.end, Ok(FollowEnd::Interrupted)));
    assert!(result.lines.is_empty());

    // A sink that fails ends it with that fault.
    let run = start(&store, "Ada", RunKind::Run, 80);
    append(&log_of(directory.path(), run), b"x\n");
    let result = follow(
        directory.path(),
        &store,
        &by_run(&store, run),
        &mut FollowSession {
            out: &mut |_| Err(std::io::ErrorKind::BrokenPipe.into()),
            sleep: &mut |_| panic!("slept"),
            interrupted: &|| false,
            running: &|| true,
        },
    );
    assert!(matches!(result, Err(FollowFault::Output(_))), "{result:?}");
}

#[cfg(unix)]
#[test]
fn a_log_that_is_not_a_regular_file_is_refused() {
    use std::os::unix::fs::symlink;
    let (directory, store) = world();
    let secret = directory.path().join("secret");
    fs::write(&secret, "secret\n").unwrap();
    for plant in ["link", "dangling", "folder", "pipe"] {
        let run = start(&store, "Ada", RunKind::Run, 1);
        let log = log_of(directory.path(), run);
        match plant {
            "link" => symlink(&secret, &log).unwrap(),
            "dangling" => symlink(directory.path().join("nothing"), &log).unwrap(),
            "folder" => fs::create_dir(&log).unwrap(),
            _ => {
                let status = std::process::Command::new("mkfifo")
                    .arg(&log)
                    .status()
                    .expect("mkfifo runs");
                assert!(status.success());
            }
        }
        let result = run_follow(
            directory.path(),
            &store,
            &by_run(&store, run),
            &|_| true,
            &|_| false,
            &mut |_| panic!("slept"),
        );
        assert!(
            matches!(result.end, Err(FollowFault::NotRegular)),
            "{plant}: {:?}",
            result.end
        );
        assert!(result.lines.is_empty(), "{plant}: {:?}", result.lines);
    }
}

#[test]
fn a_tail_reads_at_most_a_mebibyte_and_follows_a_log_that_shrinks() {
    let (directory, _store) = world();
    let path = directory.path().join("logs").join("run-1.log");
    let mut tail = LogTail::new(&path);
    // Nothing yet.
    assert_eq!(tail.read().unwrap().bytes, 0);
    let content = "yy\n".repeat(500_000);
    fs::write(&path, &content).unwrap();
    let first = tail.read().unwrap();
    assert_eq!(first.bytes, 1 << 20);
    let second = tail.read().unwrap();
    assert_eq!(first.bytes + second.bytes, content.len());
    assert_eq!(first.lines.len() + second.lines.len(), 500_000);
    assert_eq!(tail.read().unwrap().bytes, 0);
    assert_eq!(tail.finish(), None);
    // A log that is shorter than what was read is read again from its start.
    fs::write(&path, "new\nhalf").unwrap();
    let again = tail.read().unwrap();
    assert_eq!(again.lines, [b"new".to_vec()]);
    assert_eq!(tail.finish(), Some(b"half".to_vec()));
}

#[test]
fn rendering() {
    let assistant =
        |blocks: &str| format!(r#"{{"type":"assistant","message":{{"content":[{blocks}]}}}}"#);
    let table: Vec<(String, Vec<&str>)> = vec![
        // A text block: an escape sequence, a control, a bidirectional control
        // and a newline in the decoded string; the later lines indented.
        (
            assistant(r#"{"type":"text","text":"hi\u001b]52;c;Zm9v\u0007 there\nsecond\u202e line\u009b31m\n\nfourth"}"#),
            vec!["hi]52;c;Zm9v there", "  second line31m", "  ", "  fourth"],
        ),
        // Several blocks: each text, a tool by name, a thinking block left out.
        (
            assistant(
                r#"{"type":"text","text":"one"},{"type":"thinking","thinking":"hmm"},{"type":"tool_use","name":"Ba\u001b[2Jsh\u2066","input":{"command":"ls"}},{"type":"text","text":"two\nthree"}"#,
            ),
            vec!["one", "tool: Ba[2Jsh", "two", "  three"],
        ),
        // A user turn: a string, and blocks.
        (
            r#"{"type":"user","message":{"content":"question\nmore"}}"#.to_owned(),
            vec!["question", "  more"],
        ),
        (
            r#"{"type":"user","message":{"content":[{"type":"tool_result","content":"out"},{"type":"text","text":"note"}]}}"#
                .to_owned(),
            vec!["note"],
        ),
        // The result: its subtype and its text.
        (
            r#"{"type":"result","subtype":"success","is_error":false,"result":"done\nall good"}"#.to_owned(),
            vec!["result: success", "done", "  all good"],
        ),
        (r#"{"type":"result"}"#.to_owned(), vec!["result: unknown"]),
        // Claude's rate-limit event: one line, its status.
        (
            r#"{"type":"rate_limit_event","rate_limit_info":{"status":"allowed_warning","resetsAt":1700000000,"rateLimitType":"five_hour"},"uuid":"u","session_id":"s"}"#.to_owned(),
            vec!["rate limit: allowed_warning"],
        ),
        (
            r#"{"type":"rate_limit_event","rate_limit_info":{"status":"re\u001bjected"}}"#.to_owned(),
            vec!["rate limit: rejected"],
        ),
        (r#"{"type":"rate_limit_event"}"#.to_owned(), vec!["rate limit: unknown"]),
        (
            r#"{"type":"rate_limit_event","rate_limit_info":{"status":4}}"#.to_owned(),
            vec!["rate limit: unknown"],
        ),
        // A system line has no turn to show.
        (r#"{"type":"system","subtype":"init"}"#.to_owned(), vec![]),
        // Any other line as it is: another type, no type, not an object, a
        // line cut short, an array, plain text.
        (
            r#"{"type":"stream_event","x":"a\u001bb"}"#.to_owned(),
            vec![r#"{"type":"stream_event","x":"a\u001bb"}"#],
        ),
        (r#"{"x":1}"#.to_owned(), vec![r#"{"x":1}"#]),
        (r#"{"type":"assistant","mess"#.to_owned(), vec![r#"{"type":"assistant","mess"#]),
        ("[1,2]".to_owned(), vec!["[1,2]"]),
        ("plain text".to_owned(), vec!["plain text"]),
        (String::new(), vec![""]),
    ];
    for (raw, expected) in &table {
        assert_eq!(&shown(raw), expected, "{raw}");
    }

    // The filter on raw lines: C0 (but tab), DEL, C1, escape, soft hyphen,
    // Arabic letter mark, left-to-right mark, the overrides and isolates, the
    // line and paragraph separators, the zero-width characters, the byte order
    // mark and a tag character; what is not one of the categories stays.
    for removed in [
        '\u{0}',
        '\u{1}',
        '\u{7}',
        '\u{8}',
        '\u{a}',
        '\u{d}',
        '\u{1b}',
        '\u{1f}',
        '\u{7f}',
        '\u{80}',
        '\u{85}',
        '\u{9b}',
        '\u{9f}',
        '\u{ad}',
        '\u{600}',
        '\u{61c}',
        '\u{6dd}',
        '\u{180e}',
        '\u{200b}',
        '\u{200c}',
        '\u{200d}',
        '\u{200e}',
        '\u{200f}',
        '\u{2028}',
        '\u{2029}',
        '\u{202a}',
        '\u{202e}',
        '\u{2060}',
        '\u{2066}',
        '\u{2069}',
        '\u{206f}',
        '\u{feff}',
        '\u{fff9}',
        '\u{fffb}',
        '\u{110bd}',
        '\u{1d173}',
        '\u{e0001}',
        '\u{e0041}',
        '\u{e007f}',
    ] {
        assert_eq!(
            printable(&format!("a{removed}b")),
            "ab",
            "U+{:04X}",
            u32::from(removed)
        );
        assert_eq!(
            shown(&format!("a{removed}b")),
            ["ab"],
            "U+{:04X}",
            u32::from(removed)
        );
    }
    for kept in [
        '\t',
        ' ',
        'z',
        '~',
        '\u{a0}',
        '\u{a1}',
        '\u{ae}',
        '\u{e9}',
        '\u{3b1}',
        '\u{2010}',
        '\u{2027}',
        '\u{202f}',
        '\u{205f}',
        '\u{3000}',
        '\u{fe0f}',
        '\u{fffc}',
        '\u{fffd}',
        '\u{1f600}',
        '\u{e0100}',
        '\u{4e2d}',
    ] {
        let text = format!("a{kept}b");
        assert_eq!(printable(&text), text, "U+{:04X}", u32::from(kept));
    }
    // Render does not filter; what it returns is split at its line breaks.
    assert_eq!(render("plain\u{1b}"), ["plain\u{1b}"]);
}
