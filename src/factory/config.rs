//! The factory's local settings: `factory.toml` in the factory directory.
//!
//! The file is read key by key, in the order the file gives them, so that
//! every fault is a [`ConfigProblem`] with its dotted location
//! (`agents.implementer.count`, `repository[1].nmae`), not only the first,
//! as Cycle 04's definitions report theirs. `toml_edit` reads the text
//! because it keeps the file's order, which `toml::Table` does not.

use std::{
    collections::HashSet,
    fs::{File, OpenOptions},
    io::{self, Read},
    path::Path,
    time::Duration,
};

use toml_edit::{DocumentMut, Item, TableLike, Value};

use super::{DISPATCHER_NAME, RepositoryUrl, agent::is_valid_name, is_factory_address};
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
## One table per repository. The name is the clone's folder: lower case letters, digits and `-`, starting with a letter. The url is an SSH URL.
# [[repository]]
# name = \"hub\"
# url = \"git@example.com:org/hub.git\"
##
## One table per agent that runs here, named as its file in the repository's definitions is. Each worker has a name of its own across all agents: letters, digits, spaces, `.`, `-` and `_`, starting with a letter. `Manyhands Factory` is the dispatcher's.
# [agents.implementer]
# workers = [\"Grace Hopper\", \"Ada\"]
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
}

impl ConfigProblemCode {
    /// Every code, in the order the design lists them.
    pub const ALL: [ConfigProblemCode; 20] = [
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
