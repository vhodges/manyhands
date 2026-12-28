//! The login in a run (K-5): reading a kept login, the token's form, what the
//! host keeps of a login when a run starts, and the redaction of that login
//! from the run's log (decision 12, R-25, R-31).
//!
//! Every read under `logins/` goes through [`read_login`], which opens
//! without following links or blocking and judges the descriptor it opened,
//! since workers can put a link or a FIFO where Codex's files are and the
//! host reads on the dispatcher's only thread. Linux's.

use std::{
    ffi::OsString,
    fs::{self, DirBuilder, File, OpenOptions},
    io::{Read, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
    path::{Component, Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use serde_json::Value;
use ulid::Ulid;
use zeroize::Zeroizing;

use super::{
    ErrorEvent, HarnessSpec, Login, WorkerProgram,
    config::SHARED_LOCK,
    host::{RESOLV_CONF, Stage, end_stage, host_addresses, poll_stage, start_on_terminal},
    sandbox::{Mount, SandboxSpec, Shape, Tools, WorkerMounts, command, masks, resolv_target},
    setup::{Inspected, inspect, make_private_directory},
};
use crate::repository::Clock;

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
    let length = metadata.len();
    if length > bound {
        return Err(ReadProblem::TooLarge);
    }
    // Room for the whole file and one byte more, and no read of more than
    // that, so that the buffer is never reallocated, which would leave a copy
    // of the login behind. A file that grew after `fstat` reads one byte
    // over its length: it changed under the read, and is refused as too large.
    let room = length + 1;
    let mut bytes = Zeroizing::new(Vec::with_capacity(
        usize::try_from(room).unwrap_or(usize::MAX),
    ));
    file.take(room)
        .read_to_end(&mut bytes)
        .map_err(|_| ReadProblem::Unreadable)?;
    if bytes.len() as u64 > length {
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
                if !imported_login(&json) {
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

/// Whether an imported login (OpenCode's `auth export`) can be kept: a JSON
/// object, or a non-empty list whose entries are all objects, which is what
/// OpenCode 2 prints, one record for each stored credential.
fn imported_login(json: &Value) -> bool {
    match json {
        Value::Object(_) => true,
        Value::Array(entries) => !entries.is_empty() && entries.iter().all(Value::is_object),
        _ => false,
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

// Signing in (K-7, Part E) -------------------------------------------------

/// What the CLI's interrupt state asks of a sign-in that runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interrupt {
    /// Nothing.
    None,
    /// The first interrupt: end the sign-in the host's way, with its grace.
    End,
    /// A second interrupt, a termination or a hang-up: end it at once.
    EndNow,
}

/// Why a sign-in or the keeping of its login did not complete. Every reason is
/// plain words that name no path and repeat nothing a program wrote.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoginRefusal {
    /// Another sign-in of the harness is in progress, or a Codex run holds
    /// its login.
    Busy(&'static str),
    /// The operator ended the sign-in.
    Cancelled,
    /// The sign-in did not complete, or its login could not be kept.
    Failed(&'static str),
}

impl LoginRefusal {
    /// The sentence the human form adds.
    pub fn reason(&self) -> &'static str {
        match self {
            LoginRefusal::Busy(reason) | LoginRefusal::Failed(reason) => reason,
            LoginRefusal::Cancelled => "the sign-in was cancelled",
        }
    }
}

/// What a sign-in hands back, by kind of login: what was read from the login's
/// home, held in zeroizing storage. Nothing of it is on disk any more.
pub enum SignedIn {
    /// A token login: the CLI asks the operator for the token.
    Token,
    /// A shared login: each kept file's name and bytes.
    Shared(Vec<(String, Zeroizing<Vec<u8>>)>),
    /// An imported login: the export's output.
    Imported(Zeroizing<Vec<u8>>),
}

/// What a sign-in is made from: what `SandboxSettings` holds for a stage, the
/// injected wait for a lock, and the CLI's interrupt state.
pub struct LoginSettings<'a> {
    /// The factory directory, absolute.
    pub directory: PathBuf,
    pub tools: Tools,
    pub program: WorkerProgram,
    /// The allowed `sandbox_paths`, which the sign-in program may need.
    pub read_only: Vec<PathBuf>,
    pub uid: u32,
    pub gid: u32,
    /// The dispatcher's environment; only K-3's names and `TERM` reach the
    /// sign-in.
    pub passed: Vec<(OsString, OsString)>,
    pub clock: Arc<dyn Clock>,
    pub sleep: Box<dyn FnMut(Duration) + 'a>,
    /// How long `keep` waits for a shared login's lock (10 seconds).
    pub lock_wait: Duration,
    pub interrupt: &'a dyn Fn() -> Interrupt,
}

/// The grace a first interrupt gives the sign-in before the sandbox is killed.
const END_GRACE: Duration = Duration::from_secs(10);
/// How long `sign_in` and `keep` wait between two askings.
const STEP: Duration = Duration::from_millis(50);
/// The file in the login's home that an imported login's export is written to.
const EXPORT_FILE: &str = ".manyhands-export";
/// What a Codex run in progress may cause (R-36).
const HELD_BY_A_RUN: &str = "a Codex run may hold the login; stop Codex runs first and try again";
/// What a failed rename of a token or imported login may be: the kept file
/// could not be replaced, which a run of the harness holding it or something
/// standing at its name may cause, so no promise that a retry helps.
const RENAME_FAILED: &str = "the kept login file could not be replaced; a run of this harness may hold it, or something stands at its name";

/// The kind a harness's login is, as `factory_login` data names it.
pub fn login_kind(login: &Login) -> &'static str {
    match login {
        Login::Token { .. } => "token",
        Login::Shared { .. } => "shared",
        Login::Imported { .. } => "imported",
    }
}

/// The folder of the login store.
fn store(directory: &Path) -> PathBuf {
    directory.join("logins")
}

/// A name that is one plain file name, as a harness's is.
fn plain_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

/// Makes `path` private when it is missing; refuses (in plain words) one that
/// is a link, is not a folder or is open to others.
fn private_folder(path: &Path) -> Result<(), LoginRefusal> {
    match inspect(path) {
        Ok(Inspected::Fine) => Ok(()),
        Ok(Inspected::Missing) => make_private_directory(path)
            .map_err(|_| LoginRefusal::Failed("a folder of the login store cannot be made")),
        Err(_) => Err(LoginRefusal::Failed(
            "a folder of the login store is a link, is not a folder or is open to others",
        )),
    }
}

/// Opens (creating it private when missing) the lock file `path`, without
/// following a link or blocking, and checks that what was opened is a regular
/// file. A link or a FIFO there is [`LoginRefusal::Busy`].
fn open_lock(path: &Path, held: &'static str) -> Result<File, LoginRefusal> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(path)
        .map_err(|error| match error.raw_os_error() {
            Some(libc::ELOOP) => LoginRefusal::Busy(held),
            _ => LoginRefusal::Failed("a lock of the login store cannot be opened"),
        })?;
    let metadata = file
        .metadata()
        .map_err(|_| LoginRefusal::Failed("a lock of the login store cannot be read"))?;
    if metadata.is_file() {
        Ok(file)
    } else {
        Err(LoginRefusal::Busy(held))
    }
}

/// Takes the lock without waiting; `Ok(false)` when another holds it.
fn try_lock(file: &File) -> Result<bool, LoginRefusal> {
    match fs4::fs_std::FileExt::try_lock_exclusive(file) {
        Ok(taken) => Ok(taken),
        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => Ok(false),
        Err(_) => Err(LoginRefusal::Failed(
            "a lock of the login store cannot be taken",
        )),
    }
}

/// Removes what is at `path` as it is, without following a link: a folder
/// with what is in it, anything else by itself.
fn remove_as_it_is(path: &Path) -> std::io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

/// `relative` read from the login's `home` for [`read_login`], where no
/// folder on the way may be a link (the sign-in program could have made one).
fn read_in_home(
    home: &Path,
    relative: &Path,
    bound: u64,
) -> Result<Zeroizing<Vec<u8>>, ReadProblem> {
    let mut at = home.to_owned();
    let mut parts = relative.components().peekable();
    while let Some(part) = parts.next() {
        let Component::Normal(name) = part else {
            return Err(ReadProblem::Unreadable);
        };
        at.push(name);
        if parts.peek().is_some() {
            let kind = fs::symlink_metadata(&at).map_err(|_| ReadProblem::Unreadable)?;
            if !kind.file_type().is_dir() {
                return Err(ReadProblem::Unreadable);
            }
        }
    }
    read_login(&at, bound)
}

/// A scrap of the shared store that `sign_in` removes whatever happened: the
/// harness's folder under `logins/.signing-in/`, and the lock that is held
/// for as long as the folder is.
struct Signing {
    folder: PathBuf,
    // Held until this is dropped, after the folder is gone.
    _lock: File,
}

impl Drop for Signing {
    fn drop(&mut self) {
        let _ = remove_as_it_is(&self.folder);
    }
}

/// Signs `harness` in on `terminal` (Part E, steps 1 to 5): the login
/// sandbox runs the harness's login command on the operator's terminal, and
/// when it exits 0 what it left is read from its temporary home, which is
/// removed whatever happened.
pub fn sign_in(
    settings: &mut LoginSettings<'_>,
    harness: &HarnessSpec,
    terminal: &File,
) -> Result<SignedIn, LoginRefusal> {
    let Some(login) = harness.login.as_ref() else {
        return Err(LoginRefusal::Failed("the harness has no login"));
    };
    if !plain_name(&harness.name) {
        return Err(LoginRefusal::Failed(
            "the harness's name cannot be a folder's",
        ));
    }
    // 1. The folders, and the lock of this harness's sign-in.
    let logins = store(&settings.directory);
    let signing = logins.join(".signing-in");
    private_folder(&logins)?;
    private_folder(&signing)?;
    if matches!(login, Login::Shared { .. }) {
        // Made when missing; one that is there is left to `keep`, which
        // repairs it (a worker can open it to others, and a link there is
        // `keep`'s refusal).
        let shared = logins.join(&harness.name);
        if fs::symlink_metadata(&shared).is_err() {
            make_private_directory(&shared)
                .map_err(|_| LoginRefusal::Failed("a folder of the login store cannot be made"))?;
        }
    }
    let lock = open_lock(
        &signing.join(format!("{}.lock", harness.name)),
        "another sign-in of this harness is in progress",
    )?;
    if !try_lock(&lock)? {
        return Err(LoginRefusal::Busy(
            "another sign-in of this harness is in progress",
        ));
    }
    // 2. A fresh folder, an earlier one left by a killed sign-in removed as
    // it is.
    let folder = signing.join(&harness.name);
    remove_as_it_is(&folder)
        .map_err(|_| LoginRefusal::Failed("an earlier sign-in's folder cannot be removed"))?;
    let signing = Signing {
        folder,
        _lock: lock,
    };
    let made = |path: &Path| {
        DirBuilder::new()
            .mode(0o700)
            .create(path)
            .map_err(|_| LoginRefusal::Failed("the sign-in's folder cannot be made"))
    };
    let (home, control) = (signing.folder.join("home"), signing.folder.join("control"));
    made(&signing.folder)?;
    made(&home)?;
    made(&control)?;

    // 3. The stage, on the terminal.
    let (words, export) = match login {
        Login::Token { command, .. } | Login::Shared { command, .. } => (command, &[][..]),
        Login::Imported {
            command, export, ..
        } => (command, export.as_slice()),
    };
    let mut inner: Vec<OsString> = vec![
        home.join(EXPORT_FILE).into_os_string(),
        export.len().to_string().into(),
    ];
    inner.extend(export.iter().map(OsString::from));
    inner.push("--".into());
    inner.extend(words.iter().map(OsString::from));
    let mut stage = start_login_stage(settings, &home, &control, &inner, terminal)?;
    let mut asked = Interrupt::None;
    let status = loop {
        if let Some(status) = poll_stage(&mut stage, &*settings.clock) {
            break status;
        }
        let now = (settings.interrupt)();
        if now != asked && (asked == Interrupt::None || now == Interrupt::EndNow) {
            asked = now;
            let grace = if now == Interrupt::EndNow {
                Duration::ZERO
            } else {
                END_GRACE
            };
            end_stage(&mut stage, &*settings.clock, grace);
        }
        (settings.sleep)(STEP);
    };
    drop(stage);
    if asked != Interrupt::None {
        return Err(LoginRefusal::Cancelled);
    }
    if !status.success() {
        return Err(LoginRefusal::Failed("the sign-in did not complete"));
    }

    // 4. What the sign-in left.
    let unreadable = LoginRefusal::Failed("the sign-in left no login that can be kept");
    match login {
        Login::Token { .. } => Ok(SignedIn::Token),
        Login::Shared { files, .. } => {
            let mut kept = Vec::new();
            for file in files {
                let name = file
                    .file_name()
                    .and_then(|name| name.to_str())
                    .ok_or(unreadable)?;
                let bytes = read_in_home(&home, file, FILE_BOUND).map_err(|_| unreadable)?;
                kept.push((name.to_owned(), bytes));
            }
            Ok(SignedIn::Shared(kept))
        }
        Login::Imported { .. } => {
            let bytes =
                read_in_home(&home, Path::new(EXPORT_FILE), FILE_BOUND).map_err(|_| unreadable)?;
            match serde_json::from_slice::<Value>(&bytes).ok() {
                Some(Value::Array(entries)) if entries.is_empty() => {
                    Err(LoginRefusal::Failed("the sign-in stored no credential"))
                }
                Some(json) if imported_login(&json) => Ok(SignedIn::Imported(bytes)),
                _ => Err(unreadable),
            }
        }
    }
    // 5. `signing` goes out of scope: the folder is removed, then the lock let
    // go.
}

/// Builds the login sandbox of `inner` over `home` and starts it on
/// `terminal`.
fn start_login_stage(
    settings: &LoginSettings<'_>,
    home: &Path,
    control: &Path,
    inner: &[OsString],
    terminal: &File,
) -> Result<Stage, LoginRefusal> {
    let blocked = host_addresses(&settings.tools.ip).ok_or(LoginRefusal::Failed(
        "the host's addresses could not be read",
    ))?;
    let masked = masks(&settings.read_only)
        .map_err(|_| LoginRefusal::Failed("a folder of sandbox_paths holds a refused name"))?;
    fs::write(control.join("resolv.conf"), RESOLV_CONF)
        .map_err(|_| LoginRefusal::Failed("the sandbox's resolv.conf could not be written"))?;
    let resolv = resolv_target(Path::new("/etc/resolv.conf"));
    // The login shape mounts only the signing-in home, as `mounts.work`.
    let here = Mount {
        source: home.to_owned(),
        target: home.to_owned(),
    };
    let mounts = WorkerMounts {
        work: here.clone(),
        input: here.clone(),
        output: here,
    };
    let spec = SandboxSpec {
        shape: Shape::Login,
        tools: &settings.tools,
        program: &settings.program,
        mounts: &mounts,
        control,
        read_only: &settings.read_only,
        masks: &masked,
        nix_daemon: false,
        resolv_target: Some(&resolv),
        blocked: &blocked,
        chdir: home,
        uid: settings.uid,
        gid: settings.gid,
        passed: &settings.passed,
        sources: &[],
        login: None,
        profile: &[],
    };
    start_on_terminal(&command(&spec, inner), control.to_owned(), terminal)
        .map_err(|_| LoginRefusal::Failed("the sign-in's sandbox could not be started"))
}

/// Keeps `signed_in` as `harness`'s login under `logins/<harness>/` (Part E,
/// R-22): each file is written as a new file of a random name and renamed over
/// the kept name, and the folder is synced. A shared login's folder is
/// repaired first and its lock is held while the files are renamed. `token` is
/// a token login's token, of K-7's form, kept with no line break.
pub fn keep(
    settings: &mut LoginSettings<'_>,
    harness: &HarnessSpec,
    signed_in: &SignedIn,
    token: Option<&[u8]>,
) -> Result<(), LoginRefusal> {
    if !plain_name(&harness.name) {
        return Err(LoginRefusal::Failed(
            "the harness's name cannot be a folder's",
        ));
    }
    let files: Vec<(&str, &[u8])> = match (signed_in, token) {
        (SignedIn::Token, Some(token)) if is_token(token) => vec![("token", token)],
        (SignedIn::Token, _) => {
            return Err(LoginRefusal::Failed(
                "that is not a token: a token is 20 to 4,096 letters, digits, dashes, underscores or dots, and the code on the sign-in page is not one",
            ));
        }
        (SignedIn::Shared(files), _) => files
            .iter()
            .map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
            .collect(),
        (SignedIn::Imported(bytes), _) => vec![("auth.json", bytes.as_slice())],
    };
    if files.iter().any(|(name, _)| !plain_name_with_dots(name)) {
        return Err(LoginRefusal::Failed(
            "a kept file's name is not a plain one",
        ));
    }
    let logins = store(&settings.directory);
    private_folder(&logins)?;
    let folder_path = logins.join(&harness.name);
    if fs::symlink_metadata(&folder_path).is_err() {
        make_private_directory(&folder_path)
            .map_err(|_| LoginRefusal::Failed("the login's folder cannot be made"))?;
    }
    // The folder as it is, not through a link; made private.
    let folder = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(&folder_path)
        .map_err(|_| LoginRefusal::Failed("the login's folder is a link or is not a folder"))?;
    folder
        .set_permissions(fs::Permissions::from_mode(0o700))
        .map_err(|_| LoginRefusal::Failed("the login's folder cannot be made private"))?;

    // A shared login's folder is repaired, and its lock held (R-2, R-36).
    let mut _held: Option<File> = None;
    if matches!(signed_in, SignedIn::Shared(_)) {
        for name in files.iter().map(|(name, _)| *name).chain([SHARED_LOCK]) {
            let path = folder_path.join(name);
            if !fs::symlink_metadata(&path).is_ok_and(|kind| kind.file_type().is_file()) {
                remove_as_it_is(&path)
                    .map_err(|_| LoginRefusal::Failed("the login's folder cannot be repaired"))?;
            }
        }
        let lock = open_lock(&folder_path.join(SHARED_LOCK), HELD_BY_A_RUN)?;
        let began = settings.clock.now();
        while !try_lock(&lock)? {
            if settings.clock.now() - began >= settings.lock_wait {
                return Err(LoginRefusal::Busy(HELD_BY_A_RUN));
            }
            (settings.sleep)(STEP);
        }
        _held = Some(lock);
    }

    for (name, bytes) in files {
        let fresh = folder_path.join(format!(".{name}.{}", Ulid::new()));
        let written = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
            .open(&fresh)
            .and_then(|mut file| {
                file.write_all(bytes)?;
                file.sync_all()
            });
        if written.is_err() {
            let _ = fs::remove_file(&fresh);
            return Err(LoginRefusal::Failed("the login could not be written"));
        }
        if fs::rename(&fresh, folder_path.join(name)).is_err() {
            let _ = remove_as_it_is(&fresh);
            return Err(LoginRefusal::Busy(
                if matches!(signed_in, SignedIn::Shared(_)) {
                    HELD_BY_A_RUN
                } else {
                    RENAME_FAILED
                },
            ));
        }
    }
    folder
        .sync_all()
        .map_err(|_| LoginRefusal::Failed("the login's folder could not be synced"))?;
    Ok(())
}

/// A kept file's name: one plain file name, which may have a dot inside it.
fn plain_name_with_dots(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

impl std::fmt::Debug for SignedIn {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never what was read: only the kind and the counts.
        match self {
            SignedIn::Token => formatter.write_str("Token"),
            SignedIn::Shared(files) => write!(formatter, "Shared({} files)", files.len()),
            SignedIn::Imported(bytes) => write!(formatter, "Imported({} bytes)", bytes.len()),
        }
    }
}
