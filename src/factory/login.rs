//! The login in a run (K-5): reading a kept login, the token's form, what the
//! host keeps of a login when a run starts, and the redaction of that login
//! from the run's log (decision 12, R-25, R-31).
//!
//! Every read under `logins/` goes through [`read_login`], which opens
//! without following links or blocking and judges the descriptor it opened,
//! since workers can put a link or a FIFO where Codex's files are and the
//! host reads on the dispatcher's only thread. Linux's.

use std::{fs::OpenOptions, io::Read, os::unix::fs::OpenOptionsExt, path::Path, sync::Arc};

use serde_json::Value;
use zeroize::Zeroizing;

use super::{ErrorEvent, HarnessSpec, Login};

/// The most a kept token's file may hold.
pub(super) const TOKEN_BOUND: u64 = 16 * 1024;
/// The most any other kept login file may hold.
pub(super) const FILE_BOUND: u64 = 1024 * 1024;
/// What takes the place of a redacted value.
pub(super) const REDACTED: &[u8] = b"[login]";
/// The longest value kept for redaction.
const VALUE_BOUND: usize = 4096;
/// The fewest characters a JSON string must have to be redacted.
const VALUE_MINIMUM: usize = 16;
/// The most values kept, by kind of login (R-25).
const CODEX_VALUES: usize = 4;
const OPENCODE_VALUES: usize = 64;
const SHARED_VALUES: usize = 8;

/// Why a kept login could not be read. None of these holds a path or text of
/// the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ReadProblem {
    /// The file is not there, or could not be opened: a link at the name
    /// included.
    Unreadable,
    /// What was opened is not a regular file (a FIFO, a folder).
    NotRegular,
    /// The file is empty.
    Empty,
    /// The file is over its bound.
    TooLarge,
}

/// Reads the login file at `path`: opened `O_RDONLY | O_NOFOLLOW |
/// O_NONBLOCK | O_CLOEXEC`, judged by `fstat` (regular, non-empty, within
/// `bound`) and read from that descriptor.
pub(super) fn read_login(path: &Path, bound: u64) -> Result<Zeroizing<Vec<u8>>, ReadProblem> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(path)
        .map_err(|_| ReadProblem::Unreadable)?;
    let metadata = file.metadata().map_err(|_| ReadProblem::Unreadable)?;
    if !metadata.is_file() {
        return Err(ReadProblem::NotRegular);
    }
    if metadata.len() == 0 {
        return Err(ReadProblem::Empty);
    }
    if metadata.len() > bound {
        return Err(ReadProblem::TooLarge);
    }
    // Room for the whole file and one byte more, so that the buffer is never
    // reallocated, which would leave a copy of the login behind.
    let room = usize::try_from(bound.min(metadata.len()) + 1).unwrap_or(usize::MAX);
    let mut bytes = Zeroizing::new(Vec::with_capacity(room));
    file.take(bound + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| ReadProblem::Unreadable)?;
    if bytes.len() as u64 > bound {
        return Err(ReadProblem::TooLarge);
    }
    if bytes.is_empty() {
        return Err(ReadProblem::Empty);
    }
    Ok(bytes)
}

/// Whether `token` is of K-7's form: 20 to 4,096 characters, each a letter, a
/// digit, `-`, `_` or `.`.
pub(super) fn is_token(token: &[u8]) -> bool {
    (20..=4096).contains(&token.len())
        && token
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

/// What the host keeps of a run's login (K-5): the token, for a token login,
/// and the values redacted from every stage's output.
#[derive(Default)]
pub(super) struct KeptLogin {
    pub token: Option<Zeroizing<Vec<u8>>>,
    pub values: Vec<Zeroizing<Vec<u8>>>,
}

impl KeptLogin {
    /// The login of `spec` as kept under `directory`'s `logins/<name>/`, or
    /// `None` when it cannot be used: a run must not start with it.
    pub(super) fn read(directory: &Path, spec: &HarnessSpec) -> Option<KeptLogin> {
        let folder = directory.join("logins").join(&spec.name);
        match spec.login.as_ref() {
            None => Some(KeptLogin::default()),
            Some(Login::Token { .. }) => {
                let mut bytes = read_login(&folder.join("token"), TOKEN_BOUND).ok()?;
                // One trailing line break, as an editor leaves.
                if bytes.last() == Some(&b'\n') {
                    bytes.pop();
                }
                if !is_token(&bytes) {
                    return None;
                }
                Some(KeptLogin {
                    values: vec![Zeroizing::new(bytes.to_vec())],
                    token: Some(bytes),
                })
            }
            Some(Login::Shared { files, .. }) => {
                let codex = spec.error_event == Some(ErrorEvent::Codex);
                let mut values = Vec::new();
                for file in files {
                    let bytes = read_login(&folder.join(file.file_name()?), FILE_BOUND).ok()?;
                    let json: Option<Value> = serde_json::from_slice(&bytes).ok();
                    if codex {
                        values.extend(codex_values(json.as_ref()?)?);
                    } else if let Some(json) = &json {
                        collect_strings(json, SHARED_VALUES, &mut values);
                    }
                }
                values.truncate(if codex { CODEX_VALUES } else { SHARED_VALUES });
                Some(KeptLogin {
                    token: None,
                    values: values.into_iter().map(kept_value).collect(),
                })
            }
            Some(Login::Imported { .. }) => {
                let bytes = read_login(&folder.join("auth.json"), FILE_BOUND).ok()?;
                let json: Value = serde_json::from_slice(&bytes).ok()?;
                if !json.is_object() {
                    return None;
                }
                let mut values = Vec::new();
                collect_strings(&json, OPENCODE_VALUES, &mut values);
                Some(KeptLogin {
                    token: None,
                    values: values.into_iter().map(kept_value).collect(),
                })
            }
        }
    }
}

/// A value as kept: at most [`VALUE_BOUND`] bytes of it.
fn kept_value(value: String) -> Zeroizing<Vec<u8>> {
    let mut bytes = Zeroizing::new(value.into_bytes());
    bytes.truncate(VALUE_BOUND);
    bytes
}

/// Codex's `auth.json`: `None` when it is not a JSON object holding an
/// object `tokens` or a string `OPENAI_API_KEY`; otherwise the key and
/// `tokens`' `id_token`, `access_token` and `refresh_token` that are strings
/// of enough characters.
fn codex_values(json: &Value) -> Option<Vec<String>> {
    let object = json.as_object()?;
    let tokens = object.get("tokens").filter(|tokens| tokens.is_object());
    let key = object.get("OPENAI_API_KEY").and_then(Value::as_str);
    if tokens.is_none() && key.is_none() {
        return None;
    }
    let mut values = Vec::new();
    values.extend(key.map(str::to_owned));
    for name in ["id_token", "access_token", "refresh_token"] {
        values.extend(
            tokens
                .and_then(|tokens| tokens.get(name))
                .and_then(Value::as_str)
                .map(str::to_owned),
        );
    }
    values.retain(|value| value.chars().count() >= VALUE_MINIMUM);
    Some(values)
}

/// Every JSON string of `json` of enough characters, in document order, up to
/// `limit` of them in all.
fn collect_strings(json: &Value, limit: usize, into: &mut Vec<String>) {
    if into.len() >= limit {
        return;
    }
    match json {
        Value::String(text) if text.chars().count() >= VALUE_MINIMUM => into.push(text.clone()),
        Value::Array(items) => {
            for item in items {
                collect_strings(item, limit, into);
            }
        }
        Value::Object(map) => {
            for item in map.values() {
                collect_strings(item, limit, into);
            }
        }
        _ => {}
    }
}

// Redaction ------------------------------------------------------------------

/// Replaces every exact occurrence of the values it is given by `[login]` in a
/// stream it is fed in pieces: each pump of each stage has one. What could be
/// the start of a value is held back across pieces, up to the longest value's
/// length less one byte, and [`Redactor::finish`] says what is left at the
/// end of the stream.
pub(super) struct Redactor {
    values: Arc<Vec<Zeroizing<Vec<u8>>>>,
    longest: usize,
    pending: Zeroizing<Vec<u8>>,
}

impl Redactor {
    /// A redactor of `values`; empty values are not redacted.
    pub(super) fn new(values: Arc<Vec<Zeroizing<Vec<u8>>>>) -> Self {
        let longest = values.iter().map(|value| value.len()).max().unwrap_or(0);
        Self {
            values,
            longest,
            pending: Zeroizing::new(Vec::new()),
        }
    }

    /// `input` after what came before it, redacted, without what might yet
    /// become a value.
    pub(super) fn feed(&mut self, input: &[u8]) -> Vec<u8> {
        if self.longest == 0 {
            return input.to_vec();
        }
        self.pending.extend_from_slice(input);
        self.process(false)
    }

    /// What the stream's end leaves.
    pub(super) fn finish(&mut self) -> Vec<u8> {
        if self.longest == 0 {
            return Vec::new();
        }
        self.process(true)
    }

    fn process(&mut self, last: bool) -> Vec<u8> {
        let mut output = Vec::new();
        let mut at = 0;
        loop {
            let length = self.pending.len();
            // The earliest place from which the rest could still become a
            // value: nothing before it is held back, and a match starting
            // there or later waits for the next piece.
            let hold = if last {
                length
            } else {
                let from = length.saturating_sub(self.longest - 1).max(at);
                (from..length)
                    .find(|start| {
                        self.values.iter().any(|value| {
                            value.len() > length - start
                                && value.starts_with(&self.pending[*start..])
                        })
                    })
                    .unwrap_or(length)
            };
            let found = (at..hold).find_map(|start| {
                self.values
                    .iter()
                    .filter(|value| !value.is_empty() && self.pending[start..].starts_with(value))
                    .map(|value| value.len())
                    .max()
                    .map(|matched| (start, matched))
            });
            match found {
                Some((start, matched)) => {
                    output.extend_from_slice(&self.pending[at..start]);
                    output.extend_from_slice(REDACTED);
                    at = start + matched;
                }
                None => {
                    output.extend_from_slice(&self.pending[at..hold]);
                    self.pending.drain(..hold);
                    return output;
                }
            }
        }
    }
}
