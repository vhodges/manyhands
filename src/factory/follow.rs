//! `factory follow` (Wave 07 Cycle 07b, K-10, Part G): the choice of a run to
//! follow, the reading of its log as it grows, and what is shown of it.
//!
//! The log is the host's, which writes `logs/run-<id>.log` append-only with
//! the stages' output cleared of escape sequences and controls on bytes. What
//! is shown here is cleared again on characters, since a decoded string of
//! Claude's stream-json carries what the byte filter never saw, and a
//! character of the categories Cf, Zl and Zp can reorder or hide what a
//! terminal prints (R-21).

use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    time::Duration,
};

use rusqlite::{OptionalExtension, params};
use serde_json::Value;

use super::{
    FactoryStore, FactoryStoreError,
    store::{RUNS_MIGRATION, migrated},
};

/// How often the log and the run's end are read again.
pub const FOLLOW_INTERVAL: Duration = Duration::from_secs(1);

/// How long the log may stay as it is, with no dispatcher running, before the
/// follow gives up on the run (R-30).
pub const FOLLOW_IDLE: Duration = Duration::from_secs(10);

/// The most a read of the log takes.
const READ_LIMIT: u64 = 1 << 20;

/// The run `factory follow` follows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Followed {
    pub run: i64,
    pub worker: String,
    /// The run had ended when it was chosen.
    pub ended: bool,
}

/// The run to follow, among the runs of kind `run`: of `worker`'s, the one in
/// progress, else the latest to have begun; with no worker, the run in
/// progress that began last, else the latest of all (R-21). A store that
/// holds no runs yet has none to follow.
pub fn choose_run(
    store: &FactoryStore,
    worker: Option<&str>,
) -> Result<Option<Followed>, FactoryStoreError> {
    if !migrated(&store.connection, RUNS_MIGRATION)? {
        return Ok(None);
    }
    let row = store
        .connection
        .query_row(
            "SELECT r.id, r.worker, r.ended_at IS NOT NULL FROM runs r
             JOIN run_progress p ON p.run = r.id
             WHERE p.kind = 'run' AND (?1 IS NULL OR r.worker = ?1)
             ORDER BY r.ended_at IS NULL DESC, r.began_at DESC, r.began_sequence DESC, r.id DESC
             LIMIT 1",
            params![worker],
            |row| {
                Ok(Followed {
                    run: row.get(0)?,
                    worker: row.get(1)?,
                    ended: row.get(2)?,
                })
            },
        )
        .optional()?;
    Ok(row)
}

/// Whether the run has ended, by its `ended_at`; a run the store no longer
/// holds has.
fn run_ended(store: &FactoryStore, run: i64) -> Result<bool, FactoryStoreError> {
    Ok(store
        .connection
        .query_row(
            "SELECT ended_at IS NOT NULL FROM runs WHERE id = ?1",
            params![run],
            |row| row.get(0),
        )
        .optional()?
        .unwrap_or(true))
}

/// The characters `factory follow` never prints, as inclusive ranges of code
/// points in order: Unicode's general categories Cc but for the tab, Cf, Zl
/// and Zp. The table is written out so that no dependency judges what a
/// terminal is shown (Unicode 16).
const REMOVED: &[(u32, u32)] = &[
    (0x0000, 0x0008),
    (0x000A, 0x001F),
    (0x007F, 0x009F),
    (0x00AD, 0x00AD),
    (0x0600, 0x0605),
    (0x061C, 0x061C),
    (0x06DD, 0x06DD),
    (0x070F, 0x070F),
    (0x0890, 0x0891),
    (0x08E2, 0x08E2),
    (0x180E, 0x180E),
    (0x200B, 0x200F),
    // The line and paragraph separators and the bidirectional overrides.
    (0x2028, 0x202E),
    (0x2060, 0x2064),
    (0x2066, 0x206F),
    (0xFEFF, 0xFEFF),
    (0xFFF9, 0xFFFB),
    (0x110BD, 0x110BD),
    (0x110CD, 0x110CD),
    (0x13430, 0x1343F),
    (0x1BCA0, 0x1BCA3),
    (0x1D173, 0x1D17A),
    (0xE0001, 0xE0001),
    (0xE0020, 0xE007F),
];

fn removed(character: char) -> bool {
    let code = u32::from(character);
    REMOVED
        .binary_search_by(|&(first, last)| {
            if code < first {
                std::cmp::Ordering::Greater
            } else if code > last {
                std::cmp::Ordering::Less
            } else {
                std::cmp::Ordering::Equal
            }
        })
        .is_ok()
}

/// `line` without the characters of Unicode's general categories Cc (but the
/// tab), Cf, Zl and Zp. Apply it to a line after splitting at line breaks.
pub fn printable(line: &str) -> String {
    line.chars()
        .filter(|character| !removed(*character))
        .collect()
}

/// Adds `text`, a decoded string, to `lines`: its second and later lines
/// indented by two spaces.
fn push_text(lines: &mut Vec<String>, text: &str) {
    if text.is_empty() {
        return;
    }
    for (number, part) in text.split('\n').enumerate() {
        lines.push(if number == 0 {
            part.to_owned()
        } else {
            format!("  {part}")
        });
    }
}

/// `line` as Claude's turns when it is a stream-json object whose `type` is
/// `assistant`, `user`, `system`, `rate_limit_event` or `result`: each text
/// block's text, `tool: <name>` for each tool use, `rate limit: <status>` for a
/// rate-limit event, and for the result `result: <subtype>` and its text. Any
/// other line is as it is. The lines are not cleared of
/// characters: [`printable`] does that.
pub fn render(line: &str) -> Vec<String> {
    let Ok(Value::Object(object)) = serde_json::from_str::<Value>(line) else {
        return vec![line.to_owned()];
    };
    let mut lines = Vec::new();
    match object.get("type").and_then(Value::as_str) {
        Some("assistant" | "user") => match object.get("message").and_then(|m| m.get("content")) {
            Some(Value::String(text)) => push_text(&mut lines, text),
            Some(Value::Array(blocks)) => {
                for block in blocks {
                    match block.get("type").and_then(Value::as_str) {
                        Some("text") => {
                            if let Some(text) = block.get("text").and_then(Value::as_str) {
                                push_text(&mut lines, text);
                            }
                        }
                        Some("tool_use") => {
                            let name = block.get("name").and_then(Value::as_str);
                            lines.push(format!("tool: {}", name.unwrap_or("unknown")));
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        },
        // A system line says nothing of a turn.
        Some("system") => {}
        // Claude's rate-limit event: its status, and nothing of the account's
        // utilization that it carries.
        Some("rate_limit_event") => {
            let status = object
                .get("rate_limit_info")
                .and_then(|info| info.get("status"))
                .and_then(Value::as_str);
            lines.push(format!("rate limit: {}", status.unwrap_or("unknown")));
        }
        Some("result") => {
            let subtype = object.get("subtype").and_then(Value::as_str);
            lines.push(format!("result: {}", subtype.unwrap_or("unknown")));
            if let Some(text) = object.get("result").and_then(Value::as_str) {
                push_text(&mut lines, text);
            }
        }
        _ => return vec![line.to_owned()],
    }
    lines
}

/// What is printed of one log line: rendered, then each line cleared of what
/// [`printable`] removes.
pub fn shown(line: &str) -> Vec<String> {
    render(line).iter().map(|line| printable(line)).collect()
}

/// What a read of the log gave.
#[derive(Debug, Default)]
pub struct LogRead {
    /// What was read of the file, which the line in progress is part of.
    pub bytes: usize,
    /// The lines that were completed, without their line feed.
    pub lines: Vec<Vec<u8>>,
}

/// The reading of one run's log: where it stands and the line it is in the
/// middle of.
pub struct LogTail {
    path: PathBuf,
    offset: u64,
    partial: Vec<u8>,
}

impl LogTail {
    pub fn new(path: &Path) -> Self {
        Self {
            path: path.to_owned(),
            offset: 0,
            partial: Vec::new(),
        }
    }

    /// What the log gained since the last read, at most 1 MiB, as whole lines;
    /// the line in progress is kept for the next read. The log is opened each
    /// time, without following a link on Unix. A log that is not there yet
    /// reads nothing; one that is not a regular file is refused; one that is
    /// shorter than what was read is read from its start.
    pub fn read(&mut self) -> Result<LogRead, FollowFault> {
        let Some(mut file) = open_log(&self.path)? else {
            return Ok(LogRead::default());
        };
        let metadata = file.metadata().map_err(FollowFault::Log)?;
        if !metadata.is_file() {
            return Err(FollowFault::NotRegular);
        }
        let length = metadata.len();
        if length < self.offset {
            self.offset = 0;
            self.partial.clear();
        }
        if length == self.offset {
            return Ok(LogRead::default());
        }
        file.seek(SeekFrom::Start(self.offset))
            .map_err(FollowFault::Log)?;
        let mut added = Vec::new();
        file.take(READ_LIMIT)
            .read_to_end(&mut added)
            .map_err(FollowFault::Log)?;
        self.offset += added.len() as u64;
        let bytes = added.len();
        let mut data = std::mem::take(&mut self.partial);
        data.extend_from_slice(&added);
        let lines = match data.iter().rposition(|byte| *byte == b'\n') {
            Some(last) => {
                self.partial = data.split_off(last + 1);
                data[..last]
                    .split(|byte| *byte == b'\n')
                    .map(<[u8]>::to_vec)
                    .collect()
            }
            None => {
                self.partial = data;
                Vec::new()
            }
        };
        Ok(LogRead { bytes, lines })
    }

    /// The line in progress, which the run's end completes.
    pub fn finish(&mut self) -> Option<Vec<u8>> {
        (!self.partial.is_empty()).then(|| std::mem::take(&mut self.partial))
    }
}

/// Opens the log for reading: what is not a regular file (a link planted in
/// its place, a folder, a FIFO) is refused before the open, and a link is not
/// followed and a FIFO is not waited on if one is swapped in after it. `None`
/// when it is not there.
fn open_log(path: &Path) -> Result<Option<File>, FollowFault> {
    match std::fs::symlink_metadata(path) {
        // A link, a folder, a FIFO: whatever is not a regular file is refused
        // here, as a folder cannot be opened on every platform.
        Ok(metadata) if !metadata.is_file() => return Err(FollowFault::NotRegular),
        Ok(_) => {}
        Err(error) if absent(&error) => return Ok(None),
        Err(error) => return Err(FollowFault::Log(error)),
    }
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    match options.open(path) {
        Ok(file) => Ok(Some(file)),
        Err(error) if absent(&error) => Ok(None),
        #[cfg(unix)]
        Err(error) if error.raw_os_error() == Some(libc::ELOOP) => Err(FollowFault::NotRegular),
        Err(error) => Err(FollowFault::Log(error)),
    }
}

fn absent(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
    )
}

/// One new part of what is followed.
#[derive(Debug, PartialEq, Eq)]
pub struct Part {
    /// The log's bytes of the part, decoded with invalid bytes replaced.
    pub text: String,
    /// What is printed of it: each line rendered, split and cleared.
    pub lines: Vec<String>,
}

/// How a follow ended.
#[derive(Debug, PartialEq, Eq)]
pub enum FollowEnd {
    /// The run ended and its log was read to the end.
    Ended,
    /// No dispatcher runs and the log did not grow for [`FOLLOW_IDLE`]: the
    /// run had not ended.
    Idle,
    /// The operator interrupted it.
    Interrupted,
}

/// Why a follow stopped with a fault.
#[derive(Debug)]
pub enum FollowFault {
    /// The log is a link, a folder, a FIFO or another file that is not a
    /// regular one.
    NotRegular,
    /// The log could not be read.
    Log(io::Error),
    Store(FactoryStoreError),
    /// What the follow prints could not be written.
    Output(io::Error),
}

impl From<FactoryStoreError> for FollowFault {
    fn from(error: FactoryStoreError) -> Self {
        Self::Store(error)
    }
}

/// What a follow is given besides the run: where its parts go, how it waits,
/// and what it asks of the machine.
pub struct FollowSession<'a> {
    pub out: &'a mut dyn FnMut(Part) -> io::Result<()>,
    pub sleep: &'a mut dyn FnMut(Duration),
    pub interrupted: &'a dyn Fn() -> bool,
    /// Whether a dispatcher runs; asked once the log has stood still for
    /// [`FOLLOW_IDLE`].
    pub running: &'a dyn Fn() -> bool,
}

/// Hands `lines` on as one part. Each has its line feed in the part's text
/// but for the last when `last_ends` is false: the line a run's end cut off.
fn emit(
    session: &mut FollowSession<'_>,
    lines: &[Vec<u8>],
    last_ends: bool,
) -> Result<(), FollowFault> {
    if lines.is_empty() {
        return Ok(());
    }
    let mut bytes = Vec::new();
    for (number, line) in lines.iter().enumerate() {
        bytes.extend_from_slice(line);
        if last_ends || number + 1 < lines.len() {
            bytes.push(b'\n');
        }
    }
    let shown = lines
        .iter()
        .flat_map(|line| shown(&String::from_utf8_lossy(line)))
        .collect();
    (session.out)(Part {
        text: String::from_utf8_lossy(&bytes).into_owned(),
        lines: shown,
    })
    .map_err(FollowFault::Output)
}

/// Follows `followed` in the factory at `directory`: reads its log from the
/// start, then what is added, once a second (through `session.sleep`),
/// re-reading the run's end each time. It ends when the run has ended and its
/// log is read to the end, when no dispatcher runs and the log has not grown
/// for ten seconds (R-30), or when the operator interrupts.
pub fn follow(
    directory: &Path,
    store: &FactoryStore,
    followed: &Followed,
    session: &mut FollowSession<'_>,
) -> Result<FollowEnd, FollowFault> {
    let mut tail = LogTail::new(
        &directory
            .join("logs")
            .join(format!("run-{}.log", followed.run)),
    );
    let mut still = Duration::ZERO;
    loop {
        if (session.interrupted)() {
            return Ok(FollowEnd::Interrupted);
        }
        // The end is read before the log, so that what the run wrote before
        // it ended is read after.
        let ended = followed.ended || run_ended(store, followed.run)?;
        let mut grew = false;
        loop {
            let read = tail.read()?;
            if read.bytes == 0 {
                break;
            }
            grew = true;
            emit(session, &read.lines, true)?;
            if (session.interrupted)() {
                return Ok(FollowEnd::Interrupted);
            }
        }
        if ended {
            if let Some(last) = tail.finish() {
                emit(session, &[last], false)?;
            }
            return Ok(FollowEnd::Ended);
        }
        // The log has stood still for the waits since it last grew: ten of
        // them, not the nine and a read that come before the tenth.
        if grew {
            still = Duration::ZERO;
        } else if still >= FOLLOW_IDLE && !(session.running)() {
            return Ok(FollowEnd::Idle);
        }
        (session.sleep)(FOLLOW_INTERVAL);
        still += FOLLOW_INTERVAL;
    }
}
