//! Notices to the operator (K-12).
//!
//! A [`Notice`] is told once per change, by a command the operator named or,
//! without one, as a line in a log. Every value is cleaned first: the hidden
//! characters removed and the value cut to 1,024 bytes. The command runs
//! without a shell, with a small environment, the notice on standard input and
//! its output discarded, and is killed when it outlasts the limit, which is
//! counted in the durations given to the injected sleeper and never read from
//! a clock.

use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use serde::Serialize;

use super::paths::{is_definition_hidden, is_hidden};

/// The variables a notice command inherits from the dispatcher, when set.
pub const NOTICE_ENVIRONMENT: [&str; 8] = [
    "PATH",
    "HOME",
    "LANG",
    "LC_ALL",
    "DISPLAY",
    "WAYLAND_DISPLAY",
    "DBUS_SESSION_BUS_ADDRESS",
    "XDG_RUNTIME_DIR",
];

/// The longest a notice value may be, in bytes.
const VALUE_LIMIT: usize = 1024;

/// How long the notice waits between looks at its command.
const STEP: Duration = Duration::from_millis(100);

/// One thing to tell the operator. The `subject` is what the store remembers
/// the last reason for; it is not part of what is told.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub subject: String,
    pub repository: String,
    pub ticket: String,
    pub slug: String,
    pub title: String,
    pub reason: String,
    pub detail: String,
    pub recipient: String,
}

/// What came of telling the operator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeOutcome {
    /// The command ran and succeeded.
    Sent,
    /// The command ran and failed, with its exit code when it had one.
    Failed(Option<i32>),
    /// The command outlasted the limit and was killed.
    Killed,
    /// The command could not be started.
    SpawnFailed(io::ErrorKind),
    /// There was no command, and the notice was appended to the log.
    Logged,
    /// There was no command, and the log could not be written.
    LogFailed,
}

#[derive(Serialize)]
struct Cleaned<'a> {
    repository: &'a str,
    ticket: &'a str,
    slug: &'a str,
    title: &'a str,
    reason: &'a str,
    detail: &'a str,
    recipient: &'a str,
}

/// `text` without control characters or the characters that hide text (the
/// format characters, the variation selectors and the fillers), cut to at most
/// 1,024 bytes on a character boundary.
pub fn clean_value(text: &str) -> String {
    let mut cleaned = String::new();
    for character in text.chars() {
        if is_hidden(character) || is_definition_hidden(character) {
            continue;
        }
        if cleaned.len() + character.len_utf8() > VALUE_LIMIT {
            break;
        }
        cleaned.push(character);
    }
    cleaned
}

/// Tells the operator about `notice`: through `command` when there is one
/// (`command[0]` with the rest as arguments, no shell), otherwise as one JSON
/// line appended to `log`. A command still running after `limit`, summed from
/// the `sleep` steps, is killed.
pub fn send_notice(
    command: Option<&[String]>,
    notice: &Notice,
    log: &Path,
    limit: Duration,
    sleep: &mut dyn FnMut(Duration),
) -> NoticeOutcome {
    let repository = clean_value(&notice.repository);
    let ticket = clean_value(&notice.ticket);
    let slug = clean_value(&notice.slug);
    let title = clean_value(&notice.title);
    let reason = clean_value(&notice.reason);
    let detail = clean_value(&notice.detail);
    let recipient = clean_value(&notice.recipient);
    let cleaned = Cleaned {
        repository: &repository,
        ticket: &ticket,
        slug: &slug,
        title: &title,
        reason: &reason,
        detail: &detail,
        recipient: &recipient,
    };
    let Ok(mut line) = serde_json::to_string(&cleaned) else {
        return match command {
            Some(_) => NoticeOutcome::SpawnFailed(io::ErrorKind::InvalidData),
            None => NoticeOutcome::LogFailed,
        };
    };
    line.push('\n');

    match command {
        None => append(log, &line),
        Some(command) => run(command, &cleaned, &line, limit, sleep),
    }
}

fn append(log: &Path, line: &str) -> NoticeOutcome {
    let mut options = OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let written = options
        .open(log)
        .and_then(|mut file: File| file.write_all(line.as_bytes()));
    match written {
        Ok(()) => NoticeOutcome::Logged,
        Err(_) => NoticeOutcome::LogFailed,
    }
}

fn run(
    command: &[String],
    cleaned: &Cleaned<'_>,
    line: &str,
    limit: Duration,
    sleep: &mut dyn FnMut(Duration),
) -> NoticeOutcome {
    let Some((program, arguments)) = command.split_first() else {
        return NoticeOutcome::SpawnFailed(io::ErrorKind::InvalidInput);
    };
    let mut process = Command::new(program);
    process.args(arguments).env_clear();
    for name in NOTICE_ENVIRONMENT {
        if let Some(value) = std::env::var_os(name) {
            process.env(name, value);
        }
    }
    process
        .env("MANYHANDS_NOTICE_REPO", cleaned.repository)
        .env("MANYHANDS_NOTICE_TICKET", cleaned.ticket)
        .env("MANYHANDS_NOTICE_SLUG", cleaned.slug)
        .env("MANYHANDS_NOTICE_TITLE", cleaned.title)
        .env("MANYHANDS_NOTICE_REASON", cleaned.reason)
        .env("MANYHANDS_NOTICE_DETAIL", cleaned.detail)
        .env("MANYHANDS_NOTICE_RECIPIENT", cleaned.recipient)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut child = match process.spawn() {
        Ok(child) => child,
        Err(error) => return NoticeOutcome::SpawnFailed(error.kind()),
    };
    if let Some(mut input) = child.stdin.take() {
        // A command that does not read its input is not at fault; the pipe
        // closes when `input` drops.
        let _ = input.write_all(line.as_bytes());
    }

    let mut waited = Duration::ZERO;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                return if status.success() {
                    NoticeOutcome::Sent
                } else {
                    NoticeOutcome::Failed(status.code())
                };
            }
            Ok(None) => {}
            Err(_) => break,
        }
        if waited >= limit {
            break;
        }
        sleep(STEP);
        waited += STEP;
    }
    let _ = child.kill();
    let _ = child.wait();
    NoticeOutcome::Killed
}
