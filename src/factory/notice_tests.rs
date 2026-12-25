#[cfg(unix)]
use std::collections::BTreeMap;
use std::fs;
use std::time::Duration;
#[cfg(unix)]
use std::time::Instant;

#[cfg(unix)]
use super::NOTICE_ENVIRONMENT;
use super::{Notice, NoticeOutcome, clean_value, send_notice};

fn notice() -> Notice {
    Notice {
        subject: "repository:alpha".to_owned(),
        repository: "alpha".to_owned(),
        ticket: String::new(),
        slug: "vh-1\u{1b}[31m".to_owned(),
        title: "Fix\u{202e} the\r\nthing\u{200b}\u{2028}!".to_owned(),
        reason: "skipped".to_owned(),
        detail: "the clone \"is\" away\\".to_owned(),
        recipient: "vince é 漢".to_owned(),
    }
}

#[cfg(unix)]
fn shell(script: &str, arguments: &[&std::path::Path]) -> Vec<String> {
    let mut command = vec!["/bin/sh".to_owned(), "-c".to_owned(), script.to_owned()];
    command.push("sh".to_owned());
    command.extend(arguments.iter().map(|p| p.to_string_lossy().into_owned()));
    command
}

/// A sleeper for a real child: it yields, and panics once `started` is more
/// than a minute old, so that a hung command fails the test instead of
/// hanging it. It waits for nothing; give it a limit that cannot run out.
#[cfg(unix)]
fn yielding(started: Instant) -> impl FnMut(Duration) {
    move |duration| {
        assert_eq!(duration, Duration::from_millis(100));
        assert!(
            started.elapsed() < Duration::from_secs(60),
            "the command never finished"
        );
        std::thread::yield_now();
    }
}

/// A limit that the deadline above is reached long before.
#[cfg(unix)]
const NEVER: Duration = Duration::from_secs(1 << 40);

#[test]
fn values_are_cleaned_and_cut() {
    assert_eq!(
        clean_value("a\u{1b}b\nc\rd\u{202e}e\u{200b}f\u{2028}g\u{fe0f}h\u{3164}i é 漢"),
        "abcdefghi é 漢"
    );
    assert_eq!(clean_value(""), "");

    let long = "x".repeat(5 * 1024);
    assert_eq!(clean_value(&long).len(), 1024);
    let wide = "漢".repeat(2000);
    let cut = clean_value(&wide);
    assert_eq!(cut.len(), 1023);
    assert!(cut.chars().all(|c| c == '漢'));
    // Cleaning comes before cutting: removed characters do not use the room.
    let padded = format!("{}{}", "\u{1b}".repeat(2000), "y".repeat(2000));
    assert_eq!(clean_value(&padded), "y".repeat(1024));
}

#[cfg(unix)]
#[test]
fn the_command_gets_its_environment_and_standard_input() {
    let dir = tempfile::tempdir().unwrap();
    let env_file = dir.path().join("env");
    let input_file = dir.path().join("input");
    let log = dir.path().join("notices.log");
    let command = shell(
        "env > \"$1\"; cat > \"$2\"",
        &[env_file.as_path(), input_file.as_path()],
    );

    let started = Instant::now();
    let outcome = send_notice(
        Some(&command),
        &notice(),
        &log,
        NEVER,
        &mut yielding(started),
    );
    assert_eq!(outcome, NoticeOutcome::Sent);
    assert!(!log.exists(), "a command replaces the log");

    let environment: BTreeMap<String, String> = fs::read_to_string(&env_file)
        .unwrap()
        .lines()
        .filter_map(|line| line.split_once('='))
        .map(|(key, value)| (key.to_owned(), value.to_owned()))
        .collect();
    let mut expected: BTreeMap<String, String> = [
        ("MANYHANDS_NOTICE_REPO", "alpha"),
        ("MANYHANDS_NOTICE_TICKET", ""),
        ("MANYHANDS_NOTICE_SLUG", "vh-1[31m"),
        ("MANYHANDS_NOTICE_TITLE", "Fix thething!"),
        ("MANYHANDS_NOTICE_REASON", "skipped"),
        ("MANYHANDS_NOTICE_DETAIL", "the clone \"is\" away\\"),
        ("MANYHANDS_NOTICE_RECIPIENT", "vince é 漢"),
    ]
    .into_iter()
    .map(|(key, value)| (key.to_owned(), value.to_owned()))
    .collect();
    for name in NOTICE_ENVIRONMENT {
        if let Ok(value) = std::env::var(name)
            && !value.contains('\n')
        {
            expected.insert(name.to_owned(), value);
        }
    }
    assert!(expected.contains_key("PATH"), "PATH is passed through");
    // The shell adds these itself.
    let environment: BTreeMap<String, String> = environment
        .into_iter()
        .filter(|(key, _)| !matches!(key.as_str(), "PWD" | "SHLVL" | "_" | "OLDPWD"))
        .collect();
    assert_eq!(environment, expected);

    let input = fs::read_to_string(&input_file).unwrap();
    assert!(input.ends_with('\n'));
    assert_eq!(input.matches('\n').count(), 1);
    let json: serde_json::Value = serde_json::from_str(&input).unwrap();
    assert_eq!(
        json,
        serde_json::json!({
            "repository": "alpha",
            "ticket": "",
            "slug": "vh-1[31m",
            "title": "Fix thething!",
            "reason": "skipped",
            "detail": "the clone \"is\" away\\",
            "recipient": "vince é 漢",
        })
    );

    let failing = shell("exit 1", &[]);
    assert_eq!(
        send_notice(
            Some(&failing),
            &notice(),
            &log,
            NEVER,
            &mut yielding(started)
        ),
        NoticeOutcome::Failed(Some(1))
    );
    let missing = vec![
        dir.path()
            .join("no-such-command")
            .to_string_lossy()
            .into_owned(),
    ];
    assert_eq!(
        send_notice(
            Some(&missing),
            &notice(),
            &log,
            NEVER,
            &mut yielding(started)
        ),
        NoticeOutcome::SpawnFailed(std::io::ErrorKind::NotFound)
    );
    assert!(!log.exists());
}

#[cfg(unix)]
#[test]
fn a_slow_command_is_killed() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("notices.log");
    let command = shell("exec sleep 30", &[]);
    let mut steps = Vec::new();
    let outcome = send_notice(
        Some(&command),
        &notice(),
        &log,
        Duration::from_secs(1),
        &mut |duration| steps.push(duration),
    );
    assert_eq!(outcome, NoticeOutcome::Killed);
    assert_eq!(steps.iter().sum::<Duration>(), Duration::from_secs(1));
    assert!(steps.iter().all(|step| *step == Duration::from_millis(100)));
}

#[test]
fn without_a_command_the_log_gets_it() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("notices.log");
    let mut sleep = |_: Duration| panic!("a log line waits for nothing");

    let first = send_notice(None, &notice(), &log, Duration::from_secs(30), &mut sleep);
    assert_eq!(first, NoticeOutcome::Logged);
    let mut second = notice();
    second.reason = "paused".to_owned();
    assert_eq!(
        send_notice(None, &second, &log, Duration::from_secs(30), &mut sleep),
        NoticeOutcome::Logged
    );

    let text = fs::read_to_string(&log).unwrap();
    assert!(text.ends_with('\n'));
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 2);
    let json: serde_json::Value = serde_json::from_str(lines[0]).unwrap();
    assert_eq!(json["repository"], "alpha");
    assert_eq!(json["title"], "Fix thething!");
    assert_eq!(json["detail"], "the clone \"is\" away\\");
    assert_eq!(json.as_object().unwrap().len(), 7);
    let json: serde_json::Value = serde_json::from_str(lines[1]).unwrap();
    assert_eq!(json["reason"], "paused");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(&log).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    let missing = dir.path().join("missing").join("notices.log");
    assert_eq!(
        send_notice(
            None,
            &notice(),
            &missing,
            Duration::from_secs(30),
            &mut sleep
        ),
        NoticeOutcome::LogFailed
    );
}
