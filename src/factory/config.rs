//! The factory's local settings: `factory.toml` in the factory directory.
//!
//! The file is read key by key, in the order the file gives them, so that
//! every fault is a [`ConfigProblem`] with its dotted location
//! (`agents.implementer.count`, `repository[1].nmae`), not only the first,
//! as Cycle 04's definitions report theirs. `toml_edit` reads the text
//! because it keeps the file's order, which `toml::Table` does not.

use std::{
    collections::{BTreeSet, HashSet},
    ffi::{OsStr, OsString},
    fs::{self, File, OpenOptions},
    io::{self, Read},
    path::{Path, PathBuf},
    time::Duration,
};

use toml_edit::{DocumentMut, Item, TableLike, Value};

use super::{
    DISPATCHER_NAME, RepositoryUrl,
    agent::is_valid_name,
    is_factory_address,
    sandbox::{MOUNTED, is_executable_file},
};
use crate::canonical::is_valid_identity;

/// The settings file's name in the factory directory.
pub const CONFIG_FILE: &str = "factory.toml";

/// The most `factory.toml` may hold, in bytes.
const SIZE_LIMIT: u64 = 64 * 1024;
/// The longest a worker's name may be, in bytes.
const WORKER_NAME_LIMIT: usize = 64;
/// The poll interval, in seconds, when the file gives none.
const DEFAULT_INTERVAL: u64 = 300;
/// The shortest and longest poll interval, in seconds.
const INTERVAL_RANGE: std::ops::RangeInclusive<i64> = 60..=86_400;
/// The shortest and longest run timeout and backoff, in minutes.
const MINUTES_RANGE: std::ops::RangeInclusive<i64> = 1..=1440;
/// The fewest and most runs a ticket may be given.
const RUNS_RANGE: std::ops::RangeInclusive<i64> = 1..=1000;
/// The run timeout, in minutes, when the file gives none.
const DEFAULT_RUN_TIMEOUT_MINUTES: u64 = 180;
/// The most counted runs of a ticket when the file gives none.
const DEFAULT_MAX_RUNS: u32 = 15;
/// The rate-limit backoff, in minutes, when the file gives none.
const DEFAULT_BACKOFF_MINUTES: u64 = 30;

/// The template `factory setup` writes when there is no file: every line a
/// comment. A line of prose starts with `##`; an example starts with a
/// single `#` and a space, and is a line of the file once that is removed.
pub const CONFIG_TEMPLATE: &str = "\
## The factory's local settings. Remove the `# ` from the example lines you want, then fill them in. Lines that start with `##` are notes.
##
## The person the factory's notices and questions are for, as `Name <address>`. The address may not be at manyhands.invalid.
# operator = \"Ada Lovelace <ada@example.com>\"
##
## The command that is run for a notice, as a program and its arguments. Without it, notices go to logs/notices.log and the events.
# notify = [\"notify-send\", \"Manyhands\"]
##
## Seconds between polls, from 60 to 86400. The default is 300.
# poll_interval_seconds = 300
##
## Minutes a run may go on before it is ended, from 1 to 1440. The default is 180.
# run_timeout_minutes = 180
##
## Runs a ticket may have, counting those that made no commit, before it is marked stuck, from 1 to 1000. The default is 15.
# max_runs = 15
##
## Minutes a worker begins no run after a rate limit or two failures to start a run, from 1 to 1440. The default is 30.
# rate_limit_backoff_minutes = 30
##
## Folders besides the system's that a worker's sandbox may read, as absolute paths: a toolchain, say. Not the factory directory, the Manyhands data directory, your home folder or a folder with credentials in it; a folder under your home is fine. A folder that holds the Nix daemon's socket (`/nix`, `/nix/var`) is refused unless `nix_daemon` is true: it holds the Nix daemon's socket, so set `nix_daemon = true` to share it. A file in one named like a credential file (`.npmrc`, `credentials`, ...) is hidden from the worker.
# sandbox_paths = [\"/opt/toolchains\"]
##
## Whether a worker's sandbox may reach the Nix daemon, so that a harness can run `nix build`. A user the daemon trusts is as powerful as root over Nix builds, so leave it off unless you need it. The default is false.
# nix_daemon = false
##
## One table per repository. The name is the clone's folder: lower case letters, digits and `-`, starting with a letter. The url is an SSH URL.
# [[repository]]
# name = \"hub\"
# url = \"git@example.com:org/hub.git\"
##
## One table per agent that runs here, named as its file in the repository's definitions is. Each worker has a name of its own across all agents: letters, digits, spaces, `.`, `-` and `_`, starting with a letter. `Manyhands Factory` is the dispatcher's.
# [agents.implementer]
# workers = [\"Grace Hopper\", \"Ada\"]
##
## One table per harness an agent's `harness` may name. `command` is the program and its arguments, run with no shell: one argument holds `{prompt}`, any may hold `{worktree}`. `model_args` are put right after the program when the agent names a model; `{model}` stands for it. Without `model_args` the model is not passed.
# [harness.my-tool]
# command = [\"my-tool\", \"--dir\", \"{worktree}\", \"{prompt}\"]
# model_args = [\"--model\", \"{model}\"]
";

/// A parsed, valid `factory.toml`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FactoryConfig {
    /// The operator, `Name <address>`.
    pub operator: String,
    /// The notice command's argument list, when the file gives one.
    pub notify: Option<Vec<String>>,
    /// Between polls: 300 s when the file does not say.
    pub poll_interval: Duration,
    /// The repositories, in file order; at least one.
    pub repositories: Vec<RepositoryEntry>,
    /// The agents that run here and their workers, in file order.
    pub agents: Vec<AgentWorkers>,
    /// The limits on a ticket's runs.
    pub rails: Rails,
    /// The `[harness.<name>]` tables, in file order.
    pub harnesses: Vec<HarnessSpec>,
    /// The `sandbox_paths`, as the file wrote them (absolute, no `.` or `..`
    /// component): [`refuse_sandbox_paths`] judges them against the machine.
    pub sandbox_paths: Vec<PathBuf>,
    /// Whether the sandbox may reach the Nix daemon; false when the file does
    /// not say.
    pub nix_daemon: bool,
}

impl FactoryConfig {
    /// What a factory with no `factory.toml` runs on, for `factory check`,
    /// which needs no `factory setup`: no repository, agent, harness or
    /// `sandbox_paths`, and no Nix daemon.
    pub fn without_file() -> FactoryConfig {
        FactoryConfig {
            operator: String::new(),
            notify: None,
            poll_interval: Duration::from_secs(DEFAULT_INTERVAL),
            repositories: Vec::new(),
            agents: Vec::new(),
            harnesses: Vec::new(),
            sandbox_paths: Vec::new(),
            nix_daemon: false,
            rails: Rails::default(),
        }
    }
}

/// The rails (K-8): how long a run may take, how many runs a ticket may
/// count, and how long a worker rests after a rate limit or two host
/// failures. The defaults are 180 minutes, 15 runs and 30 minutes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rails {
    /// The longest a run may go on before it is ended.
    pub run_timeout: Duration,
    /// The most counted runs a ticket may have before it is stuck.
    pub max_runs: u32,
    /// How long a worker begins no run after its backoff starts.
    pub rate_limit_backoff: Duration,
}

impl Default for Rails {
    fn default() -> Self {
        Self {
            run_timeout: Duration::from_secs(DEFAULT_RUN_TIMEOUT_MINUTES * 60),
            max_runs: DEFAULT_MAX_RUNS,
            rate_limit_backoff: Duration::from_secs(DEFAULT_BACKOFF_MINUTES * 60),
        }
    }
}

/// One `[harness.<name>]` table: how the factory runs an agent's harness.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HarnessSpec {
    /// The name an agent's `harness` key gives.
    pub name: String,
    /// The program and its arguments; one holds `{prompt}`, any may hold
    /// `{worktree}`.
    pub command: Vec<String>,
    /// What goes after the program when the agent names a model, each argument
    /// possibly holding `{model}`; empty when the table has none.
    pub model_args: Vec<String>,
}

impl HarnessSpec {
    /// The command to run, with no shell: `command` with `{prompt}` and
    /// `{worktree}` replaced in every argument and, when the agent names a
    /// `model` and the table has `model_args`, those with `{model}` replaced
    /// put right after the program (R-7). Each replaced text is put in once,
    /// as it is: a prompt that holds `{worktree}` keeps it.
    pub fn expand(&self, prompt: &str, worktree: &Path, model: Option<&str>) -> Vec<OsString> {
        let values: [(&str, &OsStr); 2] = [
            ("prompt", OsStr::new(prompt)),
            ("worktree", worktree.as_os_str()),
        ];
        let mut command = self.command.iter().map(|argument| fill(argument, &values));
        let mut expanded: Vec<OsString> = command.next().into_iter().collect();
        if let Some(model) = model {
            let values = [("model", OsStr::new(model))];
            expanded.extend(
                self.model_args
                    .iter()
                    .map(|argument| fill(argument, &values)),
            );
        }
        expanded.extend(command);
        expanded
    }
}

/// `template` with each `{name}` of `values` replaced, in one pass.
fn fill(template: &str, values: &[(&str, &OsStr)]) -> OsString {
    let mut filled = OsString::new();
    let mut rest = template;
    while let Some(at) = rest.find('{') {
        filled.push(&rest[..at]);
        let tail = &rest[at + 1..];
        let known = values.iter().find(|(name, _)| {
            tail.strip_prefix(name)
                .is_some_and(|after| after.starts_with('}'))
        });
        match known {
            Some((name, value)) => {
                filled.push(value);
                rest = &tail[name.len() + 1..];
            }
            None => {
                filled.push("{");
                rest = tail;
            }
        }
    }
    filled.push(rest);
    filled
}

/// Whether `argument` may be in a harness command: not empty, no control
/// character, and no brace but those of the `allowed` placeholders.
fn valid_argument(argument: &str, allowed: &[&str]) -> bool {
    if argument.is_empty() || argument.chars().any(char::is_control) {
        return false;
    }
    let mut rest = argument;
    while let Some(at) = rest.find(['{', '}']) {
        let tail = &rest[at..];
        let name = allowed.iter().find(|name| {
            tail.strip_prefix('{')
                .and_then(|inner| inner.strip_prefix(**name))
                .is_some_and(|after| after.starts_with('}'))
        });
        match name {
            Some(name) => rest = &tail[name.len() + 2..],
            None => return false,
        }
    }
    true
}

/// Whether `text` may be a `sandbox_paths` entry as far as the text goes:
/// absolute (a leading `/`, whatever the platform), with no `.` or `..`
/// component and no control character. The machine decides the rest, in
/// [`refuse_sandbox_paths`].
fn valid_sandbox_path(text: &str) -> bool {
    text.starts_with('/')
        && !text.chars().any(char::is_control)
        && !text.split('/').any(|part| part == "." || part == "..")
}

/// The folders on this machine a `sandbox_paths` entry must not be, hold or
/// lie in: the ones the operator's own tools give.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RefusedRoots {
    /// The factory directory.
    pub factory_directory: PathBuf,
    /// The operator's home folder: an entry may not be or hold it, but may lie
    /// under it.
    pub home: PathBuf,
    /// The operator's Manyhands data directory, when there is one.
    pub data_directory: Option<PathBuf>,
}

/// The folder the sandbox mounts, when `nix_daemon` is true, to reach the Nix
/// daemon's socket.
pub(super) const NIX_DAEMON_DIRECTORY: &str = "/nix/var/nix/daemon-socket";

/// The folders no entry may be, hold or lie in, whatever else is said.
const SYSTEM_REFUSED: [&str; 5] = ["/proc", "/sys", "/dev", "/run", "/tmp"];

/// What is refused under the home: the credentials and logins of the tools an
/// operator uses.
const CREDENTIAL_PATHS: [&str; 22] = [
    ".ssh",
    ".gnupg",
    ".config/gh",
    ".git-credentials",
    ".netrc",
    ".aws",
    ".config/gcloud",
    ".kube",
    ".docker",
    ".password-store",
    ".local/share/keyrings",
    ".mozilla",
    ".config/chromium",
    ".config/google-chrome",
    ".config/herdr",
    ".claude",
    ".claude.json",
    ".codex",
    ".local/share/opencode",
    ".config/opencode",
    ".cache/opencode",
    ".local/state/opencode",
];

/// The credential and login paths under `home` that `sandbox_paths` may not
/// reach, as `factory check` shows that the sandbox hides each that exists.
#[cfg(target_os = "linux")]
pub(super) fn credential_paths(home: &Path) -> Vec<PathBuf> {
    CREDENTIAL_PATHS
        .iter()
        .map(|name| home.join(name))
        .collect()
}

/// The `sandbox_paths` entries of `config` the sandbox may mount (K-11): each
/// existing entry with its links resolved, in the file's order. An entry that
/// does not exist is left out, not a problem here: the start check fails on
/// it (R-6). One that is, holds or lies in the factory directory, the data
/// directory, a credential path under the home or `/proc`, `/sys`, `/dev`,
/// `/run` or `/tmp`, or that is or holds the home, or, when `nix_daemon` is
/// false, that is, holds or lies in the Nix daemon's socket folder (`/nix` or
/// `/nix/var` would mount it whatever `nix_daemon` says), is refused with
/// `invalid_sandbox_path` at `sandbox_paths[<index>]`; an entry under the home
/// is allowed. Every folder of `roots` is resolved here, so a caller may give
/// it as a link; one that cannot be resolved is compared as it is given.
pub fn refuse_sandbox_paths(
    config: &FactoryConfig,
    roots: &RefusedRoots,
) -> Result<Vec<PathBuf>, Vec<ConfigProblem>> {
    refuse_with(
        config,
        roots,
        &SYSTEM_REFUSED,
        Path::new(NIX_DAEMON_DIRECTORY),
    )
}

/// [`refuse_sandbox_paths`] with the system folders and the Nix daemon's
/// socket folder given, so that a test may keep its folders in `/tmp`.
pub(super) fn refuse_with(
    config: &FactoryConfig,
    roots: &RefusedRoots,
    system: &[&str],
    nix_daemon_directory: &Path,
) -> Result<Vec<PathBuf>, Vec<ConfigProblem>> {
    let home = fs::canonicalize(&roots.home).unwrap_or_else(|_| roots.home.clone());
    let mut refused = given_and_resolved(&roots.factory_directory);
    refused.extend(
        roots
            .data_directory
            .iter()
            .flat_map(|path| given_and_resolved(path)),
    );
    for name in CREDENTIAL_PATHS {
        refused.extend(given_and_resolved(&home.join(name)));
    }
    for folder in system {
        refused.extend(given_and_resolved(Path::new(folder)));
    }
    // Without `nix_daemon` the socket stays out of the sandbox, which an
    // entry that holds it (judged by components) would mount.
    let nix_daemon = if config.nix_daemon {
        Vec::new()
    } else {
        given_and_resolved(nix_daemon_directory)
    };
    let mut allowed = Vec::new();
    let mut problems = Vec::new();
    for (index, entry) in config.sandbox_paths.iter().enumerate() {
        let resolved = match fs::canonicalize(entry) {
            Ok(resolved) => resolved,
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
                ) =>
            {
                continue;
            }
            Err(_) => {
                problems.push(sandbox_path_problem(index));
                continue;
            }
        };
        let related = |other: &PathBuf| resolved.starts_with(other) || other.starts_with(&resolved);
        if refused.iter().any(related)
            || nix_daemon.iter().any(related)
            || resolved == home
            || home.starts_with(&resolved)
        {
            problems.push(sandbox_path_problem(index));
        } else {
            allowed.push(resolved);
        }
    }
    if problems.is_empty() {
        Ok(allowed)
    } else {
        Err(problems)
    }
}

fn sandbox_path_problem(index: usize) -> ConfigProblem {
    ConfigProblem {
        key: format!("sandbox_paths[{index}]"),
        code: ConfigProblemCode::InvalidSandboxPath,
    }
}

/// `path` as given and, when it resolves to another, as resolved.
fn given_and_resolved(path: &Path) -> Vec<PathBuf> {
    let mut paths = vec![path.to_owned()];
    if let Ok(resolved) = fs::canonicalize(path)
        && resolved != path
    {
        paths.push(resolved);
    }
    paths
}

/// The harnesses of `config` this machine can run (K-12): those whose program
/// (the first argument of `command`) is a regular executable file, as an
/// absolute path or found on the absolute entries of `path`, both where it is
/// found and with its links resolved lying in a folder the sandbox mounts or
/// in one of the `allowed` entries (as [`refuse_sandbox_paths`] answers them).
pub fn runnable_harnesses(
    config: &FactoryConfig,
    allowed: &[PathBuf],
    path: &OsStr,
) -> BTreeSet<String> {
    config
        .harnesses
        .iter()
        .filter(|harness| {
            harness
                .command
                .first()
                .is_some_and(|program| program_is_mounted(program, allowed, path))
        })
        .map(|harness| harness.name.clone())
        .collect()
}

/// Whether the sandbox finds `program` running: the first candidate it can
/// see is an executable regular file. Inside the sandbox a program is found
/// through the sandbox's own folders, so a candidate counts only when the path
/// it is found at lies, by its components, in a mounted folder or an allowed
/// entry, and its fully resolved path lies in one too. A candidate the sandbox
/// cannot see, such as one in `~/.local/bin`, is passed over for a later one
/// that it can.
fn program_is_mounted(program: &str, allowed: &[PathBuf], path: &OsStr) -> bool {
    let named = Path::new(program);
    let seen = |candidate: &Path| {
        is_executable_file(candidate)
            && lies_in_mounted(candidate, allowed)
            && fs::canonicalize(candidate).is_ok_and(|resolved| lies_in_mounted(&resolved, allowed))
    };
    if named.is_absolute() {
        seen(named)
    } else if program.contains('/') {
        false
    } else {
        std::env::split_paths(path)
            .filter(|directory| directory.is_absolute())
            .any(|directory| seen(&directory.join(program)))
    }
}

/// Whether `path`, as written, lies in a folder the sandbox mounts or in an
/// allowed entry. A `..` component makes the written path say nothing.
fn lies_in_mounted(path: &Path, allowed: &[PathBuf]) -> bool {
    !path
        .components()
        .any(|part| part == std::path::Component::ParentDir)
        && (MOUNTED.iter().any(|folder| path.starts_with(folder))
            || allowed.iter().any(|entry| path.starts_with(entry)))
}

/// One `[[repository]]` table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepositoryEntry {
    /// The name, which is also the clone's folder.
    pub name: String,
    /// The URL as governance compares it.
    pub url: RepositoryUrl,
    /// The URL as the file wrote it.
    pub url_text: String,
}

/// One `[agents.<agent>]` table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentWorkers {
    pub agent: String,
    pub workers: Vec<String>,
}

/// What is wrong with the settings, by code. The set is closed and
/// published; a new problem is a new value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ConfigProblemCode {
    /// There is no `factory.toml`.
    MissingFile,
    /// `factory.toml` is not a regular file (or cannot be opened as one).
    NotRegular,
    /// `factory.toml` is over 64 KiB.
    TooLarge,
    /// `factory.toml` is not valid UTF-8.
    NotUtf8,
    /// The text is not TOML.
    NotToml,
    /// A key the file does not allow.
    UnknownKey,
    /// A required key that is absent.
    MissingKey,
    /// A value of the wrong TOML type.
    WrongType,
    /// An operator that is not `Name <address>`.
    InvalidOperator,
    /// An operator at a factory address.
    FactoryIdentity,
    /// A `notify` with no command.
    InvalidCommand,
    /// A number outside its range.
    OutOfRange,
    /// A repository's or an agent's name that is not valid.
    InvalidName,
    /// A URL that is not an SSH URL.
    InvalidUrl,
    /// Two repositories of one name.
    DuplicateName,
    /// Two repositories of one URL.
    DuplicateUrl,
    /// A list that must not be empty.
    EmptyList,
    /// A worker's name that is not valid.
    InvalidWorkerName,
    /// A worker named as the dispatcher is.
    DispatcherName,
    /// A worker's name used twice.
    DuplicateWorker,
    /// A `sandbox_paths` entry the sandbox may not mount.
    InvalidSandboxPath,
}

impl ConfigProblemCode {
    /// Every code, in the order the design lists them.
    pub const ALL: [ConfigProblemCode; 21] = [
        Self::MissingFile,
        Self::NotRegular,
        Self::TooLarge,
        Self::NotUtf8,
        Self::NotToml,
        Self::UnknownKey,
        Self::MissingKey,
        Self::WrongType,
        Self::InvalidOperator,
        Self::FactoryIdentity,
        Self::InvalidCommand,
        Self::OutOfRange,
        Self::InvalidName,
        Self::InvalidUrl,
        Self::DuplicateName,
        Self::DuplicateUrl,
        Self::EmptyList,
        Self::InvalidWorkerName,
        Self::DispatcherName,
        Self::DuplicateWorker,
        Self::InvalidSandboxPath,
    ];

    /// The published snake-case text.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::MissingFile => "missing_file",
            Self::NotRegular => "not_regular",
            Self::TooLarge => "too_large",
            Self::NotUtf8 => "not_utf8",
            Self::NotToml => "not_toml",
            Self::UnknownKey => "unknown_key",
            Self::MissingKey => "missing_key",
            Self::WrongType => "wrong_type",
            Self::InvalidOperator => "invalid_operator",
            Self::FactoryIdentity => "factory_identity",
            Self::InvalidCommand => "invalid_command",
            Self::OutOfRange => "out_of_range",
            Self::InvalidName => "invalid_name",
            Self::InvalidUrl => "invalid_url",
            Self::DuplicateName => "duplicate_name",
            Self::DuplicateUrl => "duplicate_url",
            Self::EmptyList => "empty_list",
            Self::InvalidWorkerName => "invalid_worker_name",
            Self::DispatcherName => "dispatcher_name",
            Self::DuplicateWorker => "duplicate_worker",
            Self::InvalidSandboxPath => "invalid_sandbox_path",
        }
    }
}

/// One fault: the dotted location in the file (`repository[1].url`), or
/// `factory.toml` for the whole file, and the code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigProblem {
    pub key: String,
    pub code: ConfigProblemCode,
}

/// Whether `name` may name a worker: it starts with an ASCII letter, holds
/// only ASCII letters, digits, spaces, `.`, `-` and `_`, is at most 64 bytes
/// and does not end with a space or `.`. The dispatcher's name is checked
/// where the settings are, not here.
pub fn valid_worker_name(name: &str) -> bool {
    name.len() <= WORKER_NAME_LIMIT
        && name
            .chars()
            .next()
            .is_some_and(|first| first.is_ascii_alphabetic())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '.' | '-' | '_'))
        && !name.ends_with([' ', '.'])
}

/// Reads and parses `factory.toml` in `directory`. A file that is absent,
/// not regular, too large or not UTF-8 is one problem keyed `factory.toml`.
/// The path is checked without following a link, and opened with
/// `O_NOFOLLOW | O_NONBLOCK` and checked again, so that neither a link nor a
/// FIFO is ever read or waited on.
pub fn read_factory_config(directory: &Path) -> Result<FactoryConfig, Vec<ConfigProblem>> {
    let text = read_text(&directory.join(CONFIG_FILE)).map_err(|code| vec![file_problem(code)])?;
    parse_factory_config(&text)
}

fn file_problem(code: ConfigProblemCode) -> ConfigProblem {
    ConfigProblem {
        key: CONFIG_FILE.to_owned(),
        code,
    }
}

fn read_text(path: &Path) -> Result<String, ConfigProblemCode> {
    use ConfigProblemCode as Code;
    let metadata = std::fs::symlink_metadata(path).map_err(|error| match error.kind() {
        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory => Code::MissingFile,
        _ => Code::NotRegular,
    })?;
    if !metadata.file_type().is_file() {
        return Err(Code::NotRegular);
    }
    let file = open_no_follow(path).map_err(|_| Code::NotRegular)?;
    let opened = file.metadata().map_err(|_| Code::NotRegular)?;
    if !opened.file_type().is_file() {
        return Err(Code::NotRegular);
    }
    let mut bytes = Vec::new();
    file.take(SIZE_LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| Code::NotRegular)?;
    if bytes.len() as u64 > SIZE_LIMIT {
        return Err(Code::TooLarge);
    }
    String::from_utf8(bytes).map_err(|_| Code::NotUtf8)
}

#[cfg(unix)]
fn open_no_follow(path: &Path) -> io::Result<File> {
    use std::os::unix::fs::OpenOptionsExt;
    OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
}

#[cfg(not(unix))]
fn open_no_follow(path: &Path) -> io::Result<File> {
    OpenOptions::new().read(true).open(path)
}

/// Parses the text of a `factory.toml`. Every fault is returned, in the
/// order of the file's keys; a key that is absent is reported after them.
pub fn parse_factory_config(text: &str) -> Result<FactoryConfig, Vec<ConfigProblem>> {
    let Ok(document) = text.parse::<DocumentMut>() else {
        return Err(vec![file_problem(ConfigProblemCode::NotToml)]);
    };
    let mut reader = Reader::default();
    let mut operator = None;
    let mut notify = None;
    let mut interval = None;
    let mut rails = Rails::default();
    let mut repositories = None;
    let mut agents = Vec::new();
    let mut harnesses = Vec::new();
    let mut sandbox_paths = Vec::new();
    let mut nix_daemon = false;
    for (key, item) in document.iter() {
        match key {
            "operator" => operator = reader.operator(item),
            "notify" => notify = reader.notify(item),
            "poll_interval_seconds" => interval = reader.interval(item),
            "run_timeout_minutes" => {
                if let Some(minutes) = reader.bounded(key, item, &MINUTES_RANGE) {
                    rails.run_timeout = Duration::from_secs(minutes * 60);
                }
            }
            "max_runs" => {
                if let Some(runs) = reader.bounded(key, item, &RUNS_RANGE) {
                    rails.max_runs = u32::try_from(runs).unwrap_or(DEFAULT_MAX_RUNS);
                }
            }
            "rate_limit_backoff_minutes" => {
                if let Some(minutes) = reader.bounded(key, item, &MINUTES_RANGE) {
                    rails.rate_limit_backoff = Duration::from_secs(minutes * 60);
                }
            }
            "repository" => repositories = Some(reader.repositories(item)),
            "agents" => agents = reader.agents(item),
            "harness" => harnesses = reader.harnesses(item),
            "sandbox_paths" => sandbox_paths = reader.sandbox_paths(item),
            "nix_daemon" => nix_daemon = reader.nix_daemon(item).unwrap_or(false),
            other => reader.add(other, ConfigProblemCode::UnknownKey),
        }
    }
    let operator_seen = document.contains_key("operator");
    if !operator_seen {
        reader.add("operator", ConfigProblemCode::MissingKey);
    }
    if repositories.is_none() {
        reader.add("repository", ConfigProblemCode::MissingKey);
    }
    if !reader.problems.is_empty() {
        return Err(reader.problems);
    }
    match (operator, repositories) {
        (Some(operator), Some(repositories)) => Ok(FactoryConfig {
            operator,
            notify,
            poll_interval: Duration::from_secs(interval.unwrap_or(DEFAULT_INTERVAL)),
            repositories,
            agents,
            rails,
            harnesses,
            sandbox_paths,
            nix_daemon,
        }),
        _ => unreachable!("a key that is absent or wrong is a problem"),
    }
}

/// The names and URLs the repository tables so far have, valid ones only,
/// whatever else is wrong with their tables.
#[derive(Default)]
struct Seen {
    names: Vec<String>,
    urls: Vec<RepositoryUrl>,
}

/// The problems found so far, and what the agents' workers have used.
#[derive(Default)]
struct Reader {
    problems: Vec<ConfigProblem>,
    /// The workers named so far, lower-cased in ASCII.
    workers: HashSet<String>,
}

impl Reader {
    fn add(&mut self, key: impl Into<String>, code: ConfigProblemCode) {
        self.problems.push(ConfigProblem {
            key: key.into(),
            code,
        });
    }

    /// The string a value holds, or a `wrong_type` at `key`.
    fn string(&mut self, key: &str, item: &Item) -> Option<String> {
        let text = item.as_value().and_then(Value::as_str).map(str::to_owned);
        if text.is_none() {
            self.add(key, ConfigProblemCode::WrongType);
        }
        text
    }

    fn operator(&mut self, item: &Item) -> Option<String> {
        let text = self.string("operator", item)?;
        let Some(address) = text
            .strip_suffix('>')
            .and_then(|rest| rest.split_once(" <"))
            .map(|(_, address)| address)
            .filter(|_| is_valid_identity(&text))
        else {
            self.add("operator", ConfigProblemCode::InvalidOperator);
            return None;
        };
        if is_factory_address(address) {
            self.add("operator", ConfigProblemCode::FactoryIdentity);
            return None;
        }
        Some(text)
    }

    fn notify(&mut self, item: &Item) -> Option<Vec<String>> {
        let Some(array) = item.as_value().and_then(Value::as_array) else {
            self.add("notify", ConfigProblemCode::WrongType);
            return None;
        };
        let mut command = Vec::new();
        let mut typed = true;
        for (index, value) in array.iter().enumerate() {
            match value.as_str() {
                Some(argument) => command.push(argument.to_owned()),
                None => {
                    self.add(format!("notify[{index}]"), ConfigProblemCode::WrongType);
                    typed = false;
                }
            }
        }
        if !typed {
            return None;
        }
        if command.first().is_none_or(String::is_empty) {
            self.add("notify", ConfigProblemCode::InvalidCommand);
            return None;
        }
        Some(command)
    }

    fn interval(&mut self, item: &Item) -> Option<u64> {
        self.bounded("poll_interval_seconds", item, &INTERVAL_RANGE)
    }

    /// The integer a value holds when it is within `range` (`wrong_type`
    /// when it is not an integer, `out_of_range` when it is outside).
    fn bounded(
        &mut self,
        key: &str,
        item: &Item,
        range: &std::ops::RangeInclusive<i64>,
    ) -> Option<u64> {
        let Some(number) = item.as_value().and_then(Value::as_integer) else {
            self.add(key, ConfigProblemCode::WrongType);
            return None;
        };
        if !range.contains(&number) {
            self.add(key, ConfigProblemCode::OutOfRange);
            return None;
        }
        u64::try_from(number).ok()
    }

    /// Every `[[repository]]` table, or the problems of those that are not
    /// valid; the list is only used when there are no problems.
    fn repositories(&mut self, item: &Item) -> Vec<RepositoryEntry> {
        let mut tables: Vec<Option<&dyn TableLike>> = Vec::new();
        match item {
            Item::ArrayOfTables(array) => {
                tables.extend(array.iter().map(|table| Some(table as &dyn TableLike)));
            }
            Item::Value(Value::Array(array)) => {
                tables.extend(
                    array
                        .iter()
                        .map(|value| value.as_inline_table().map(|table| table as &dyn TableLike)),
                );
            }
            _ => {
                self.add("repository", ConfigProblemCode::WrongType);
                return Vec::new();
            }
        }
        if tables.is_empty() {
            self.add("repository", ConfigProblemCode::EmptyList);
        }
        let mut entries: Vec<RepositoryEntry> = Vec::new();
        let mut seen = Seen::default();
        for (index, table) in tables.into_iter().enumerate() {
            let Some(table) = table else {
                self.add(format!("repository[{index}]"), ConfigProblemCode::WrongType);
                continue;
            };
            if let Some(entry) = self.repository(index, table, &mut seen) {
                entries.push(entry);
            }
        }
        entries
    }

    /// One repository, checked against the names and URLs of the tables
    /// before it, whatever else is wrong with those, which it then joins.
    fn repository(
        &mut self,
        index: usize,
        table: &dyn TableLike,
        seen: &mut Seen,
    ) -> Option<RepositoryEntry> {
        let location = format!("repository[{index}]");
        let mut name = None;
        let mut url = None;
        let mut own_name = None;
        let mut own_url = None;
        let mut failed = false;
        for (key, item) in table.iter() {
            let at = format!("{location}.{key}");
            match key {
                "name" => match self.string(&at, item) {
                    Some(text) if !is_valid_name(&text) => {
                        self.add(at, ConfigProblemCode::InvalidName);
                        failed = true;
                    }
                    Some(text) => {
                        own_name = Some(text.clone());
                        if seen.names.contains(&text) {
                            self.add(at, ConfigProblemCode::DuplicateName);
                            failed = true;
                        } else {
                            name = Some(text);
                        }
                    }
                    None => failed = true,
                },
                "url" => match self.string(&at, item) {
                    Some(text) => match RepositoryUrl::parse(&text) {
                        None => {
                            self.add(at, ConfigProblemCode::InvalidUrl);
                            failed = true;
                        }
                        Some(parsed) => {
                            own_url = Some(parsed.clone());
                            if seen.urls.contains(&parsed) {
                                self.add(at, ConfigProblemCode::DuplicateUrl);
                                failed = true;
                            } else {
                                url = Some((parsed, text));
                            }
                        }
                    },
                    None => failed = true,
                },
                _ => {
                    self.add(at, ConfigProblemCode::UnknownKey);
                    failed = true;
                }
            }
        }
        for (key, absent) in [
            ("name", !table.contains_key("name")),
            ("url", !table.contains_key("url")),
        ] {
            if absent {
                self.add(format!("{location}.{key}"), ConfigProblemCode::MissingKey);
                failed = true;
            }
        }
        seen.names.extend(own_name);
        seen.urls.extend(own_url);
        if failed {
            return None;
        }
        let (url, url_text) = url?;
        Some(RepositoryEntry {
            name: name?,
            url,
            url_text,
        })
    }

    /// Every `[agents.<agent>]` table, in file order.
    fn agents(&mut self, item: &Item) -> Vec<AgentWorkers> {
        let Some(table) = item.as_table_like() else {
            self.add("agents", ConfigProblemCode::WrongType);
            return Vec::new();
        };
        let mut agents = Vec::new();
        for (name, item) in table.iter() {
            let location = format!("agents.{name}");
            let valid = is_valid_name(name);
            if !valid {
                self.add(location.as_str(), ConfigProblemCode::InvalidName);
            }
            let Some(table) = item.as_table_like() else {
                self.add(location, ConfigProblemCode::WrongType);
                continue;
            };
            if let Some(workers) = self.agent(&location, table)
                && valid
            {
                agents.push(AgentWorkers {
                    agent: name.to_owned(),
                    workers,
                });
            }
        }
        agents
    }

    fn agent(&mut self, location: &str, table: &dyn TableLike) -> Option<Vec<String>> {
        let mut workers = None;
        for (key, item) in table.iter() {
            let at = format!("{location}.{key}");
            if key == "workers" {
                workers = self.workers(&at, item);
            } else {
                self.add(at, ConfigProblemCode::UnknownKey);
            }
        }
        if !table.contains_key("workers") {
            self.add(format!("{location}.workers"), ConfigProblemCode::MissingKey);
        }
        workers
    }

    /// Every `[harness.<name>]` table, in file order.
    fn harnesses(&mut self, item: &Item) -> Vec<HarnessSpec> {
        let Some(table) = item.as_table_like() else {
            self.add("harness", ConfigProblemCode::WrongType);
            return Vec::new();
        };
        let mut harnesses = Vec::new();
        for (name, item) in table.iter() {
            let location = format!("harness.{name}");
            let valid = is_valid_name(name);
            if !valid {
                self.add(location.as_str(), ConfigProblemCode::InvalidName);
            }
            let Some(table) = item.as_table_like() else {
                self.add(location, ConfigProblemCode::WrongType);
                continue;
            };
            if let Some(harness) = self.harness(&location, name, table)
                && valid
            {
                harnesses.push(harness);
            }
        }
        harnesses
    }

    /// One harness, when the table has no problem.
    fn harness(
        &mut self,
        location: &str,
        name: &str,
        table: &dyn TableLike,
    ) -> Option<HarnessSpec> {
        let before = self.problems.len();
        let mut command = None;
        let mut model_args = Vec::new();
        for (key, item) in table.iter() {
            let at = format!("{location}.{key}");
            match key {
                "command" => command = self.arguments(&at, item, &["prompt", "worktree"]),
                "model_args" => {
                    model_args = self.arguments(&at, item, &["model"]).unwrap_or_default();
                }
                _ => self.add(at, ConfigProblemCode::UnknownKey),
            }
        }
        if !table.contains_key("command") {
            self.add(format!("{location}.command"), ConfigProblemCode::MissingKey);
        }
        if self.problems.len() != before {
            return None;
        }
        Some(HarnessSpec {
            name: name.to_owned(),
            command: command?,
            model_args,
        })
    }

    /// The arguments of a `command` (placeholders `{prompt}` and
    /// `{worktree}`, one of them `{prompt}`, and not empty) or of `model_args`
    /// (`{model}`), or the problems of the list.
    fn arguments(&mut self, at: &str, item: &Item, allowed: &[&str]) -> Option<Vec<String>> {
        let Some(array) = item.as_value().and_then(Value::as_array) else {
            self.add(at, ConfigProblemCode::WrongType);
            return None;
        };
        let is_command = allowed.contains(&"prompt");
        if is_command && array.is_empty() {
            self.add(at, ConfigProblemCode::EmptyList);
            return None;
        }
        let mut arguments = Vec::new();
        let mut valid = true;
        for (index, value) in array.iter().enumerate() {
            let place = format!("{at}[{index}]");
            let Some(argument) = value.as_str() else {
                self.add(place, ConfigProblemCode::WrongType);
                valid = false;
                continue;
            };
            if !valid_argument(argument, allowed) {
                self.add(place, ConfigProblemCode::InvalidCommand);
                valid = false;
            }
            arguments.push(argument.to_owned());
        }
        if is_command
            && arguments.len() == array.len()
            && !arguments
                .iter()
                .any(|argument| argument.contains("{prompt}"))
        {
            self.add(at, ConfigProblemCode::InvalidCommand);
            valid = false;
        }
        valid.then_some(arguments)
    }

    fn sandbox_paths(&mut self, item: &Item) -> Vec<PathBuf> {
        let Some(array) = item.as_value().and_then(Value::as_array) else {
            self.add("sandbox_paths", ConfigProblemCode::WrongType);
            return Vec::new();
        };
        let mut paths = Vec::new();
        for (index, value) in array.iter().enumerate() {
            let at = format!("sandbox_paths[{index}]");
            match value.as_str() {
                None => self.add(at, ConfigProblemCode::WrongType),
                Some(text) if valid_sandbox_path(text) => paths.push(PathBuf::from(text)),
                Some(_) => self.add(at, ConfigProblemCode::InvalidSandboxPath),
            }
        }
        paths
    }

    fn nix_daemon(&mut self, item: &Item) -> Option<bool> {
        let value = item.as_value().and_then(Value::as_bool);
        if value.is_none() {
            self.add("nix_daemon", ConfigProblemCode::WrongType);
        }
        value
    }

    fn workers(&mut self, location: &str, item: &Item) -> Option<Vec<String>> {
        use ConfigProblemCode as Code;
        let Some(array) = item.as_value().and_then(Value::as_array) else {
            self.add(location, Code::WrongType);
            return None;
        };
        if array.is_empty() {
            self.add(location, Code::EmptyList);
            return None;
        }
        let mut names = Vec::new();
        let mut valid = true;
        for (index, value) in array.iter().enumerate() {
            let at = format!("{location}[{index}]");
            let Some(name) = value.as_str() else {
                self.add(at, Code::WrongType);
                valid = false;
                continue;
            };
            if name.eq_ignore_ascii_case(DISPATCHER_NAME) {
                self.add(at, Code::DispatcherName);
                valid = false;
            } else if !valid_worker_name(name) {
                self.add(at, Code::InvalidWorkerName);
                valid = false;
            } else if !self.workers.insert(name.to_ascii_lowercase()) {
                self.add(at, Code::DuplicateWorker);
                valid = false;
            } else {
                names.push(name.to_owned());
            }
        }
        valid.then_some(names)
    }
}
