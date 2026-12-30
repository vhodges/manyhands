//! `factory setup`: the factory directory, its `factory.toml` and the
//! adoption of the operator's own clone of each repository (K-1, K-5, K-6).
//!
//! [`setup`] takes its steps in the order of the Cycle document and the
//! design's Part F. The directory comes first ([`prepare_directory`]), then
//! `factory.toml` (the template is written when it is absent), then the
//! machine's lock, held until `setup` returns, and only then the store and the
//! data directory. Each repository is adopted in the order of K-6, each step
//! done once and skipped when it is already done; nothing is written to the
//! clone before its checks have passed. Everything that needs the network or a
//! person goes through [`SetupSteps`], so that the caller owns the terminal
//! and the session's credentials.
//!
//! Nothing here depends on GPUI.

use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use git2::{ConfigLevel, Repository, StatusOptions};
use time::OffsetDateTime;

use super::{
    ConfigProblem, DISPATCHER_NAME, FACTORY_EMAIL, FactoryConfig, FactoryLock, FactoryStore,
    FactoryStoreError, LockError, ObserveError, RepositoryEntry, RepositoryUrl,
    read_factory_config, record_fetch, running,
};
use crate::canonical::{self, ItemId};
use crate::repository::{
    CancellationToken, Clock, CommitIdentity, ConfirmationId, EnableRepositoryOutcome,
    EnableRepositoryRequest, HostApproveInput, HostObservationDto, InitialsChange, Mutation,
    MutationCall, NoProgress, OperationId, PollOnceInput, ProcessProbe, RegisterSharedKeyOutcome,
    RegisterSharedKeyRequest, RepositoryError, RepositoryService, RequestId,
    SetLocalIdentityRequest, SharedKeyId, SharedKeyOwnership,
    keys::{SessionCredentialProvider, SessionCredentials},
    repository_error_code,
    transport::SshAuthority,
};
use crate::results::{FailureClass, ResultCode};

/// The most a clone's `.manyhands/config.toml` may hold, as `factory.toml` does.
const CONFIG_BYTES: u64 = 64 * 1024;

/// The label of the key that `--key` imports.
const KEY_LABEL: &str = "manyhands-factory";

/// A person's answer to a question setup asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Consent {
    Yes,
    No,
    /// Nobody can be asked (no terminal): a refusal that is not the person's.
    Unavailable,
}

/// What setup asks of its caller: the network steps, which hold the session's
/// credentials, and the two consents. One object holds both, so that the
/// caller's terminal is lent to each prompt in turn (R-12).
pub trait SetupSteps {
    /// What the publication remote's host presents now, and the pin it has.
    /// Pins nothing.
    fn observe(
        &mut self,
        service: &RepositoryService,
        root: &Path,
    ) -> Result<HostObservationDto, ResultCode>;

    /// Pins the key `observed` presented, after the person consented.
    fn approve(
        &mut self,
        service: &RepositoryService,
        root: &Path,
        observed: &HostObservationDto,
    ) -> Result<(), ResultCode>;

    /// Polls the repository once, as an ordinary operation under `request`,
    /// and answers its code.
    fn poll(&mut self, service: &RepositoryService, root: &Path, request: &RequestId)
    -> ResultCode;

    /// Asks whether `observed`, the key of the host of `repository`, may be
    /// pinned.
    fn consent_host(&mut self, repository: &str, observed: &HostObservationDto) -> Consent;

    /// Asks whether the CI rule holds for the remote at `url`.
    fn consent_ci(&mut self, repository: &str, url: &str) -> Consent;

    /// Whether the person asked to stop (the first Ctrl-C). Setup looks
    /// before each repository and before each consent, and asks nothing more
    /// once it is true.
    fn cancelled(&self) -> bool;
}

/// What a caller gives [`setup`].
pub struct SetupOptions<'a> {
    /// The factory directory.
    pub directory: &'a Path,
    /// The key to import and select, as given.
    pub key: Option<&'a Path>,
    /// The machine's lock file (K-11).
    pub lock: &'a Path,
    /// Asks whether the process of a dispatcher the store shows is alive.
    pub probe: &'a dyn ProcessProbe,
    /// The time of every record setup makes.
    pub clock: Arc<dyn Clock>,
}

/// What [`prepare_directory`] found or made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DirectoryState {
    /// The factory directory itself was made by this call.
    pub created: bool,
}

/// Why a path of the factory directory is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefusalKind {
    /// A symbolic link.
    Link,
    /// Something that is not a directory.
    NotDirectory,
    /// A directory its group or others can access.
    Mode,
    /// A path that cannot be read or made.
    Io,
    /// A path that is not there, where [`check_directory`] looks and does not
    /// make it.
    Missing,
}

/// A path that cannot be used, and why: `invalid_path`, naming the path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetupRefusal {
    pub path: PathBuf,
    pub kind: RefusalKind,
    pub reason: String,
}

/// Why setup stopped before it adopted any repository.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SetupStop {
    /// The factory directory, one of its folders or the lock cannot be used.
    InvalidPath(SetupRefusal),
    /// `factory.toml` is absent (the template was written), or has these
    /// problems.
    InvalidConfiguration(Vec<ConfigProblem>),
    /// The lock is held, or the store shows a dispatcher running.
    FactoryRunning,
    /// Something else failed before any repository: the code and its text.
    Failed { code: ResultCode, reason: String },
}

/// Where a repository stands after setup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RepositoryState {
    Ready,
    CloneMissing,
    Refused,
    Waiting,
}

impl RepositoryState {
    pub const ALL: [Self; 4] = [
        Self::Ready,
        Self::CloneMissing,
        Self::Refused,
        Self::Waiting,
    ];

    /// The published snake-case text.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::CloneMissing => "clone_missing",
            Self::Refused => "refused",
            Self::Waiting => "waiting",
        }
    }
}

/// One repository's result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepositorySetup {
    pub name: String,
    /// The URL as `factory.toml` writes it.
    pub url: String,
    pub state: RepositoryState,
    /// Why it is not ready; none when it is.
    pub code: Option<ResultCode>,
    pub reason: Option<String>,
    /// For a missing clone, the command that makes it.
    pub clone_command: Option<String>,
}

/// What [`setup`] did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetupReport {
    pub directory: PathBuf,
    /// The factory directory was made by this run.
    pub created: bool,
    /// The directory and its folders are private; false when a mode refused
    /// them.
    pub modes_ok: bool,
    /// `factory.toml` was absent and the template was written.
    pub template_written: bool,
    /// The key `--key` imported and selected.
    pub key: Option<SharedKeyId>,
    pub repositories: Vec<RepositorySetup>,
    /// Why setup went no further than the directory, the file, the lock or
    /// the key, when it did not.
    pub stop: Option<SetupStop>,
}

impl SetupReport {
    /// The answer's code (K-5 step 5): that of what stopped setup; else
    /// `ok` when every repository is ready; else that of the first one that
    /// is not: `path_not_found` for a missing clone, the refusal's or the
    /// wait's code.
    pub fn code(&self) -> ResultCode {
        match &self.stop {
            Some(SetupStop::InvalidPath(_)) => ResultCode::InvalidPath,
            Some(SetupStop::InvalidConfiguration(_)) => ResultCode::InvalidConfiguration,
            Some(SetupStop::FactoryRunning) => ResultCode::FactoryRunning,
            Some(SetupStop::Failed { code, .. }) => *code,
            None => self
                .repositories
                .iter()
                .find(|repository| repository.state != RepositoryState::Ready)
                .map_or(ResultCode::Ok, |repository| match repository.state {
                    RepositoryState::CloneMissing => ResultCode::PathNotFound,
                    _ => repository.code.unwrap_or(ResultCode::InternalError),
                }),
        }
    }
}

/// The factory directory and the folders it holds, in the order they are
/// looked at.
fn directory_paths(directory: &Path) -> Vec<PathBuf> {
    std::iter::once(directory.to_owned())
        .chain(["data", "clones", "logs"].map(|name| directory.join(name)))
        .collect()
}

/// What looking at one path of the factory directory found.
pub(super) enum Inspected {
    /// A private directory, not a link.
    Fine,
    /// Nothing is there.
    Missing,
}

/// Looks at `path` without making anything: a path that is there must be a
/// directory and not a link, and neither its group nor others may access it.
pub(super) fn inspect(path: &Path) -> Result<Inspected, SetupRefusal> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() => {
            Err(refusal(path, RefusalKind::Link, "is a symbolic link"))
        }
        Ok(metadata) if !metadata.file_type().is_dir() => Err(refusal(
            path,
            RefusalKind::NotDirectory,
            "is not a directory",
        )),
        Ok(metadata) if others_can_access(&metadata) => Err(refusal(
            path,
            RefusalKind::Mode,
            "can be accessed by its group or others; it must be private (mode 0700)",
        )),
        Ok(_) => Ok(Inspected::Fine),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Inspected::Missing),
        Err(error) => Err(refusal(
            path,
            RefusalKind::Io,
            &format!("cannot be read: {}", io_words(&error)),
        )),
    }
}

/// What `factory login` needs of the factory directory itself, and nothing
/// of its folders: it must be a directory and not a link, and neither its
/// group nor others may access it; a directory that is not there is fine, for
/// [`make_directory`] makes it.
pub fn check_directory_itself(directory: &Path) -> Result<(), SetupRefusal> {
    inspect(directory).map(|_| ())
}

/// Makes the factory directory itself, private, when it is missing; nothing
/// else (`factory login` may run before `factory setup`, R-11).
pub fn make_directory(directory: &Path) -> Result<(), SetupRefusal> {
    match inspect(directory)? {
        Inspected::Fine => Ok(()),
        Inspected::Missing => make_private_directory(directory).map_err(|error| {
            refusal(
                directory,
                RefusalKind::Io,
                &format!("cannot be made: {}", io_words(&error)),
            )
        }),
    }
}

/// What [`prepare_directory`] checks, and nothing more: the factory directory
/// and its `data/`, `clones/` and `logs/` must all be there and pass the same
/// checks. Nothing is made; the first path that is missing or refused is the
/// answer, with the reasons [`prepare_directory`] gives.
pub fn check_directory(directory: &Path) -> Result<(), SetupRefusal> {
    for path in directory_paths(directory) {
        if let Inspected::Missing = inspect(&path)? {
            return Err(refusal(
                &path,
                RefusalKind::Missing,
                "is missing; factory setup makes it",
            ));
        }
    }
    Ok(())
}

/// Makes or checks the factory directory and its `data/`, `clones/` and
/// `logs/` (K-1). Each that exists must be a directory and not a link, and
/// neither its group nor others may access it; nothing is made unless all
/// that exist pass. Each that is missing is made with mode 0700.
pub fn prepare_directory(directory: &Path) -> Result<DirectoryState, SetupRefusal> {
    let paths = directory_paths(directory);
    let mut missing = Vec::new();
    for path in &paths {
        if let Inspected::Missing = inspect(path)? {
            missing.push(path);
        }
    }
    let created = missing.first().is_some_and(|path| **path == *directory);
    for path in missing {
        make_private_directory(path).map_err(|error| {
            refusal(
                path,
                RefusalKind::Io,
                &format!("cannot be made: {}", io_words(&error)),
            )
        })?;
    }
    Ok(DirectoryState { created })
}

fn refusal(path: &Path, kind: RefusalKind, reason: &str) -> SetupRefusal {
    SetupRefusal {
        path: path.to_owned(),
        kind,
        reason: reason.to_owned(),
    }
}

#[cfg(unix)]
fn others_can_access(metadata: &fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    metadata.permissions().mode() & 0o077 != 0
}

#[cfg(not(unix))]
fn others_can_access(_: &fs::Metadata) -> bool {
    false
}

/// Makes `path` and the folders above it that are missing, each 0700.
pub(super) fn make_private_directory(path: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        builder.mode(0o700);
        builder.create(path)?;
        // The process's umask may have cleared owner bits.
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))
    }
    #[cfg(not(unix))]
    {
        builder.create(path)
    }
}

/// Writes the template, 0600, when `factory.toml` is absent: `true` when it
/// was written, `false` when the file is there (or appeared meanwhile).
fn write_template(path: &Path) -> Result<bool, SetupRefusal> {
    match fs::symlink_metadata(path) {
        Ok(_) => return Ok(false),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        // An unreadable path is for the reading of the file to name.
        Err(_) => return Ok(false),
    }
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600).custom_flags(libc::O_NOFOLLOW);
    }
    match options.open(path) {
        Ok(mut file) => {
            io::Write::write_all(&mut file, super::CONFIG_TEMPLATE.as_bytes()).map_err(
                |error| {
                    refusal(
                        path,
                        RefusalKind::Io,
                        &format!("cannot be written: {}", io_words(&error)),
                    )
                },
            )?;
            Ok(true)
        }
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(false),
        Err(error) => Err(refusal(
            path,
            RefusalKind::Io,
            &format!("cannot be written: {}", io_words(&error)),
        )),
    }
}

/// Sets the factory up, in the order of K-5 and K-6, and reports what it
/// did. It is safe to run again.
pub fn setup(options: &SetupOptions<'_>, steps: &mut dyn SetupSteps) -> SetupReport {
    let directory =
        std::path::absolute(options.directory).unwrap_or_else(|_| options.directory.to_owned());
    let mut report = SetupReport {
        directory: directory.clone(),
        created: false,
        modes_ok: true,
        template_written: false,
        key: None,
        repositories: Vec::new(),
        stop: None,
    };

    // 1. The directory.
    match prepare_directory(&directory) {
        Ok(state) => report.created = state.created,
        Err(refused) => {
            report.modes_ok = refused.kind != RefusalKind::Mode;
            report.stop = Some(SetupStop::InvalidPath(refused));
            return report;
        }
    }

    // 2. `factory.toml`, the template first when it is absent.
    match write_template(&directory.join(super::CONFIG_FILE)) {
        Ok(written) => report.template_written = written,
        Err(refused) => {
            report.stop = Some(SetupStop::InvalidPath(refused));
            return report;
        }
    }
    let config = match read_factory_config(&directory) {
        Ok(config) => config,
        Err(problems) => {
            report.stop = Some(SetupStop::InvalidConfiguration(problems));
            return report;
        }
    };

    // 3. The lock, held until this function returns (R-23).
    let _lock = match FactoryLock::acquire(options.lock) {
        Ok(lock) => lock,
        Err(LockError::Held) => {
            report.stop = Some(SetupStop::FactoryRunning);
            return report;
        }
        Err(error) => {
            report.stop = Some(lock_stop(options.lock, error));
            return report;
        }
    };

    // 4. Only now the store and the data directory. The store is the file
    // `store.sqlite3` in the factory directory itself, as Cycle 04's
    // approvals are, never part of the data directory. A store that shows a
    // dispatcher running is looked at without creating anything.
    let data = directory.join("data");
    match FactoryStore::open_existing(&directory) {
        Ok(Some(store)) if running(&store, options.probe) => {
            report.stop = Some(SetupStop::FactoryRunning);
            return report;
        }
        Ok(_) => {}
        Err(error) => {
            return failed(
                report,
                ResultCode::InternalError,
                error.describe().to_owned(),
            );
        }
    }
    let store = match FactoryStore::open_or_create(&directory) {
        Ok(store) => store,
        Err(error) => {
            return failed(
                report,
                ResultCode::InternalError,
                error.describe().to_owned(),
            );
        }
    };
    let service = match RepositoryService::open_at(&data) {
        Ok(service) => service.with_factory_directory(Some(directory.clone())),
        Err(error) => {
            return failed(report, repository_error_code(error.kind), reason_of(&error));
        }
    };

    // 5. The key.
    if let Some(path) = options.key {
        match import_key(&service, path) {
            Ok(id) => report.key = Some(id),
            Err(error) => {
                return failed(report, repository_error_code(error.kind), reason_of(&error));
            }
        }
    }

    // 6. Each repository, in order.
    let adopter = Adopter {
        directory: &directory,
        config: &config,
        store: &store,
        service: &service,
        clock: options.clock.as_ref(),
    };
    report.repositories = config
        .repositories
        .iter()
        .map(|entry| adopter.adopt(entry, steps))
        .collect();
    report
}

/// What a service error says to the operator: its code's own sentence, not
/// the backend's text, which names operations and kinds.
fn reason_of(error: &RepositoryError) -> String {
    repository_error_code(error.kind).message().to_owned()
}

/// An I/O failure in words: its kind, with no operating system code.
pub(super) fn io_words(error: &io::Error) -> String {
    error.kind().to_string()
}

/// A git failure: git's own message, without its class and code.
pub(super) fn git_words(error: &git2::Error) -> String {
    format!("git: {}", error.message())
}

/// The stop for a lock that cannot be taken, other than one that is held. A
/// platform with no such lock is `platform_unsupported` (decision 15, R-15);
/// any other error names the lock's path.
pub(super) fn lock_stop(path: &Path, error: LockError) -> SetupStop {
    match error {
        LockError::Unsupported => SetupStop::Failed {
            code: ResultCode::PlatformUnsupported,
            reason: format!("the factory cannot run here: {}", lock_words(error)),
        },
        error => SetupStop::InvalidPath(refusal(
            path,
            RefusalKind::Io,
            &format!("cannot be used as the lock: {}", lock_words(error)),
        )),
    }
}

/// Why the lock cannot be used, in words.
fn lock_words(error: LockError) -> String {
    match error {
        LockError::Held => "another process holds it".to_owned(),
        LockError::NotRegular => "it is not a regular file".to_owned(),
        LockError::Io(kind) => format!("it cannot be opened or locked ({kind})"),
        LockError::Unsupported => "this platform has no such lock".to_owned(),
    }
}

fn failed(mut report: SetupReport, code: ResultCode, reason: String) -> SetupReport {
    report.stop = Some(SetupStop::Failed { code, reason });
    report
}

/// Imports the key at `path` and selects it; a key already imported is
/// selected again.
fn import_key(service: &RepositoryService, path: &Path) -> Result<SharedKeyId, RepositoryError> {
    let private_key_path = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
    let id = match service.register_shared_key(RegisterSharedKeyRequest {
        label: KEY_LABEL.to_owned(),
        ownership: SharedKeyOwnership::Imported,
        private_key_path,
        public_key_path: None,
    })? {
        RegisterSharedKeyOutcome::Registered(registration) => registration.id,
        RegisterSharedKeyOutcome::SourceAlreadyRegistered { existing } => existing,
    };
    service.select_shared_key(id)?;
    Ok(id)
}

/// Where adopting a repository stopped.
enum Halt {
    /// The clone is not there.
    Missing,
    /// The clone or a setting is refused: the person must change something.
    Refused(ResultCode, String),
    /// Setup can go no further now, and goes on at the next run.
    Waiting(ResultCode, String),
}

/// A repository setup did not reach, or a consent it did not ask, because
/// the person asked to stop.
fn interrupted() -> Halt {
    Halt::Waiting(
        ResultCode::Cancelled,
        "setup was stopped; run `factory setup` again to go on".to_owned(),
    )
}

fn refuse(code: ResultCode, reason: impl Into<String>) -> Halt {
    Halt::Refused(code, reason.into())
}

/// A halt for a code that came from the service: transient and incomplete
/// answers wait, the others refuse.
fn halt_for(code: ResultCode, reason: String) -> Halt {
    if matches!(
        code.failure_class(),
        Some(FailureClass::Transient | FailureClass::Incomplete)
    ) {
        Halt::Waiting(code, reason)
    } else {
        Halt::Refused(code, reason)
    }
}

fn halt_for_error(error: &RepositoryError) -> Halt {
    halt_for(repository_error_code(error.kind), reason_of(error))
}

fn waiting_on_store(error: FactoryStoreError) -> Halt {
    Halt::Waiting(ResultCode::InternalError, error.describe().to_owned())
}

fn waiting_on_observe(error: ObserveError) -> Halt {
    Halt::Waiting(ResultCode::InternalError, error.describe())
}

/// What step 1 found out about a clone.
struct Facts {
    root: PathBuf,
    remote: String,
    primary: String,
}

struct Adopter<'a> {
    directory: &'a Path,
    config: &'a FactoryConfig,
    store: &'a FactoryStore,
    service: &'a RepositoryService,
    clock: &'a dyn Clock,
}

impl Adopter<'_> {
    fn adopt(&self, entry: &RepositoryEntry, steps: &mut dyn SetupSteps) -> RepositorySetup {
        let clone = entry.clone_path(self.directory);
        let mut row = RepositorySetup {
            name: entry.name.clone(),
            url: entry.url_text.clone(),
            state: RepositoryState::Ready,
            code: None,
            reason: None,
            clone_command: None,
        };
        let adopted = if steps.cancelled() {
            Err(interrupted())
        } else {
            self.adopt_clone(entry, &clone, steps)
        };
        match adopted {
            Ok(()) => {}
            Err(Halt::Missing) => {
                row.state = RepositoryState::CloneMissing;
                row.code = Some(ResultCode::PathNotFound);
                row.reason = Some(format!("there is no clone at {}", clone.display()));
                row.clone_command = Some(clone_command(&entry.url_text, &clone));
            }
            Err(Halt::Refused(code, reason)) => {
                row.state = RepositoryState::Refused;
                row.code = Some(code);
                row.reason = Some(reason);
            }
            Err(Halt::Waiting(code, reason)) => {
                row.state = RepositoryState::Waiting;
                row.code = Some(code);
                row.reason = Some(reason);
            }
        }
        row
    }

    fn now(&self) -> OffsetDateTime {
        self.clock.now()
    }

    fn adopt_clone(
        &self,
        entry: &RepositoryEntry,
        clone: &Path,
        steps: &mut dyn SetupSteps,
    ) -> Result<(), Halt> {
        let source = &entry.url;
        let record = self.store.repository(source).map_err(waiting_on_store)?;
        let set_up = record
            .as_ref()
            .is_some_and(|record| record.set_up_at.is_some());

        // Step 1: the clone's checks. Nothing is written before they pass.
        let facts = check_clone(self.directory, entry, clone, set_up)?;
        let root = facts.root.as_path();

        // Step 2: registration, unless the data directory holds it already.
        let registered = set_up && self.service.resolve_repository(root).is_ok();
        let mut pending = None;
        if !registered {
            let enabled = self
                .service
                .enable(EnableRepositoryRequest {
                    root: root.to_owned(),
                    primary_branch: facts.primary.clone(),
                    identity: Some(CommitIdentity {
                        name: DISPATCHER_NAME.to_owned(),
                        email: FACTORY_EMAIL.to_owned(),
                    }),
                    operation_id: OperationId::new(),
                })
                .map_err(|error| halt_for_error(&error))?;
            match enabled {
                EnableRepositoryOutcome::Enabled { .. }
                | EnableRepositoryOutcome::AlreadyEnabled => {}
                EnableRepositoryOutcome::IndexPending(_) => {
                    pending = Some((
                        ResultCode::DiscoveryPending,
                        "the repository is registered; its index is not updated yet".to_owned(),
                    ));
                }
                EnableRepositoryOutcome::RegistrationPending { .. } => {
                    pending = Some((
                        ResultCode::RegistrationPending,
                        "the repository's registration is not complete".to_owned(),
                    ));
                }
                EnableRepositoryOutcome::IdentityRequired => {
                    return Err(refuse(
                        ResultCode::IdentityRequired,
                        "the repository asked for an identity",
                    ));
                }
            }
        }
        self.store
            .register_repository(source, &entry.name, &root.to_string_lossy(), self.now())
            .map_err(waiting_on_store)?;
        if let Some((code, reason)) = pending {
            return Err(Halt::Waiting(code, reason));
        }

        // Step 3: the clone's local configuration.
        self.configure(root)?;

        // Step 4: the host, for a repository set up as for a new one (R-30).
        self.check_host(entry, root, steps)?;

        if set_up {
            // The baseline stands; the dispatcher works in this clone.
            // Only the refs a person's `git fetch` added are pruned again.
            return prune(root, &facts.remote, &facts.primary);
        }

        // Step 5: the CI rule.
        let confirmed = record
            .as_ref()
            .is_some_and(|record| record.ci_confirmed_at.is_some());
        if !confirmed {
            if steps.cancelled() {
                return Err(interrupted());
            }
            match steps.consent_ci(&entry.name, &entry.url_text) {
                Consent::Yes => self
                    .store
                    .confirm_ci(source, &self.config.operator, self.now())
                    .map_err(waiting_on_store)?,
                Consent::No | Consent::Unavailable => {
                    return Err(Halt::Waiting(
                        ResultCode::ConfirmationRequired,
                        format!(
                            "the CI rule of {} is not confirmed: the remote must run no CI with the repository's secrets or a write token on `manyhands/ticket/*` branches. Run `factory setup` at a terminal to confirm the CI rule",
                            entry.url_text
                        ),
                    ));
                }
            }
        }

        // Step 6: the baseline.
        prune(root, &facts.remote, &facts.primary)?;
        // A poll a killed setup left pending (decision 16) is sent again under
        // its own request, so that its operation does not leave the
        // repository busy; any answer clears it, and the baseline goes on.
        let left = self
            .store
            .pending_polls()
            .map_err(waiting_on_store)?
            .into_iter()
            .find(|(pending, _, _)| pending == source)
            .map(|(_, request, _)| request);
        if let Some(request) = left {
            // The person asked to stop: the row stays for the next run.
            if steps.cancelled() {
                return Err(interrupted());
            }
            steps.poll(self.service, root, &request);
            self.store.end_poll(source).map_err(waiting_on_store)?;
        }
        let request = RequestId::new();
        self.store
            .begin_poll(source, request, self.now())
            .map_err(waiting_on_store)?;
        let code = steps.poll(self.service, root, &request);
        self.store.end_poll(source).map_err(waiting_on_store)?;
        if code != ResultCode::Ok {
            return Err(Halt::Waiting(
                code,
                "the first poll did not succeed".to_owned(),
            ));
        }
        let repository = Repository::open(root)
            .map_err(|error| refuse(ResultCode::InvalidPath, git_words(&error)))?;
        record_fetch(
            self.store,
            &repository,
            source,
            &facts.remote,
            &facts.primary,
        )
        .map_err(|error| match error {
            ObserveError::Repository(problem) => refuse(
                ResultCode::InvalidPath,
                format!("the clone cannot be read: {problem}"),
            ),
            other => waiting_on_observe(other),
        })?;
        let baseline = self.store.current_sequence().map_err(waiting_on_store)?;
        self.store
            .set_up(source, baseline, self.now())
            .map_err(waiting_on_store)?;
        Ok(())
    }

    /// Step 4: the host. A pin to the key the host presents asks nothing; no
    /// pin asks for consent and pins the host as `host approve` does; a pin to
    /// another key refuses, naming the command that replaces it, and setup
    /// never replaces a pin itself.
    fn check_host(
        &self,
        entry: &RepositoryEntry,
        root: &Path,
        steps: &mut dyn SetupSteps,
    ) -> Result<(), Halt> {
        let keys = self
            .service
            .list_shared_keys()
            .map_err(|error| halt_for_error(&error))?;
        if !keys.iter().any(|key| key.selected) {
            return Err(Halt::Waiting(
                ResultCode::NoSelectedKey,
                "no key is selected; run `factory setup --key <path>`".to_owned(),
            ));
        }
        let observed = steps
            .observe(self.service, root)
            .map_err(|code| Halt::Waiting(code, "the host could not be observed".to_owned()))?;
        let presented = (
            &observed.presented_algorithm,
            &observed.presented_fingerprint,
        );
        let pinned = observed
            .pinned_algorithm
            .as_ref()
            .zip(observed.pinned_fingerprint.as_ref());
        match pinned {
            Some(pin) if pin == presented => {}
            Some(_) => {
                return Err(refuse(
                    ResultCode::HostReplacementRequired,
                    format!(
                        "the host {} presents another key than the one it is pinned to; setup never replaces a pin. To replace it in the factory's data, run `MANYHANDS_DATA_DIR={} manyhands-cli host replace --repo {} --input <file>` (`host observe` with the same variable and repository shows both keys)",
                        observed.host,
                        quote(&self.directory.join("data").to_string_lossy()),
                        quote(&root.to_string_lossy()),
                    ),
                ));
            }
            None => {
                if steps.cancelled() {
                    return Err(interrupted());
                }
                match steps.consent_host(&entry.name, &observed) {
                    Consent::Yes => {}
                    Consent::No | Consent::Unavailable => {
                        return Err(Halt::Waiting(
                            ResultCode::HostApprovalRequired,
                            format!(
                                "the host {} is not approved; run `factory setup` at a terminal to approve it",
                                observed.host
                            ),
                        ));
                    }
                }
                steps
                    .approve(self.service, root, &observed)
                    .map_err(|code| {
                        let reason = "the host could not be approved".to_owned();
                        if code == ResultCode::HostReplacementRequired {
                            // It was pinned to another key since it was observed.
                            Halt::Refused(code, reason)
                        } else {
                            Halt::Waiting(code, reason)
                        }
                    })?;
            }
        }
        Ok(())
    }

    /// Step 3: the dispatcher's identity and the four settings that keep
    /// Git from collecting or writing a commit-graph in the clone.
    fn configure(&self, root: &Path) -> Result<(), Halt> {
        self.service
            .set_local_identity(SetLocalIdentityRequest {
                root: root.to_owned(),
                name: DISPATCHER_NAME.to_owned(),
                email: FACTORY_EMAIL.to_owned(),
                initials: InitialsChange::Unchanged,
                expected: None,
            })
            .map_err(|error| halt_for_error(&error))?;
        let git = |error: git2::Error| refuse(ResultCode::InvalidPath, git_words(&error));
        let repository = Repository::open(root).map_err(git)?;
        let mut local = repository
            .config()
            .and_then(|config| config.open_level(ConfigLevel::Local))
            .map_err(git)?;
        keep_git_from_the_commit_graph(&mut local).map_err(git)
    }
}

/// The four settings that keep Git from collecting or writing a commit-graph
/// in a clone (the pack refuses one): `gc.auto` 0, and `maintenance.auto`,
/// `gc.writeCommitGraph` and `fetch.writeCommitGraph` false, in `local`, the
/// clone's own configuration level. A setting already so is left unwritten.
/// Shared by `factory setup` and the worker's clone (K-12).
pub(super) fn keep_git_from_the_commit_graph(local: &mut git2::Config) -> Result<(), git2::Error> {
    if local.get_i64("gc.auto").ok() != Some(0) {
        local.set_i64("gc.auto", 0)?;
    }
    for key in [
        "maintenance.auto",
        "gc.writeCommitGraph",
        "fetch.writeCommitGraph",
    ] {
        if local.get_bool(key).ok() != Some(false) {
            local.set_bool(key, false)?;
        }
    }
    Ok(())
}

/// What the dispatcher needs of a clone that passes step 1's checks.
pub(super) struct CloneFacts {
    /// The publication remote's name.
    pub(super) remote: String,
    /// The primary branch.
    pub(super) primary: String,
}

/// Step 1's checks other than cleanliness, at a tick (K-9): the clone, or why
/// it is missing or changed.
pub(super) fn clone_state(
    directory: &Path,
    entry: &RepositoryEntry,
    clone: &Path,
) -> Result<CloneFacts, super::CloneState> {
    match check_clone(directory, entry, clone, true) {
        Ok(facts) => Ok(CloneFacts {
            remote: facts.remote,
            primary: facts.primary,
        }),
        Err(Halt::Missing) => Err(super::CloneState::Missing),
        Err(Halt::Refused(code, reason) | Halt::Waiting(code, reason)) => Err(
            super::CloneState::Changed(format!("{}: {reason}", code.as_str())),
        ),
    }
}

/// Step 1 (K-6): whether `clone` is a clone the factory may work in, and what
/// the dispatcher needs to know of it. Writes nothing.
fn check_clone(
    directory: &Path,
    entry: &RepositoryEntry,
    clone: &Path,
    set_up: bool,
) -> Result<Facts, Halt> {
    let invalid = |reason: String| refuse(ResultCode::InvalidPath, reason);

    // Neither `clones/` (when the clone lies there) nor the clone is a link,
    // and the clone is a folder.
    let clones = directory.join("clones");
    let checked: &[&Path] = if entry.path.is_some() {
        &[clone]
    } else {
        &[clones.as_path(), clone]
    };
    for &path in checked {
        match fs::symlink_metadata(path) {
            Ok(metadata) if metadata.file_type().is_symlink() => {
                return Err(invalid(format!("{} is a symbolic link", path.display())));
            }
            Ok(metadata) if !metadata.file_type().is_dir() => {
                return Err(invalid(format!("{} is not a directory", path.display())));
            }
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Err(Halt::Missing),
            Err(error) => {
                return Err(invalid(format!(
                    "{} cannot be read: {}",
                    path.display(),
                    io_words(&error)
                )));
            }
        }
    }

    // A working directory with a Git directory of its own.
    let git_directory = clone.join(".git");
    match fs::symlink_metadata(&git_directory) {
        Ok(metadata) if metadata.file_type().is_dir() => {}
        Ok(metadata) if metadata.file_type().is_file() => {
            return Err(invalid(format!(
                "{} is a file that names another Git directory (a linked worktree or a separate Git directory); adopt a clone with its own",
                git_directory.display()
            )));
        }
        Ok(_) => {
            return Err(invalid(format!(
                "{} is not a Git directory",
                git_directory.display()
            )));
        }
        Err(_) => {
            return Err(invalid(format!(
                "{} is not a Git working directory",
                clone.display()
            )));
        }
    }
    let git = |error: git2::Error| invalid(git_words(&error));
    let repository = Repository::open(clone).map_err(git)?;
    if repository.is_bare() {
        return Err(invalid(format!("{} is a bare repository", clone.display())));
    }
    if repository.is_worktree() {
        return Err(invalid(format!("{} is a linked worktree", clone.display())));
    }
    // Two failures are not "the same" (R-2).
    let same = |left: Option<&Path>, right: &Path| {
        left.is_some_and(|left| {
            crate::repository::path_identity::same(left, right).unwrap_or(false)
        })
    };
    if !same(repository.workdir(), clone) || !same(Some(repository.path()), &git_directory) {
        return Err(invalid(format!(
            "{} does not hold its own working tree and Git directory",
            clone.display()
        )));
    }
    // No `commondir` shares another repository's objects and configuration.
    if fs::symlink_metadata(git_directory.join("commondir")).is_ok()
        || !same(Some(repository.commondir()), repository.path())
    {
        return Err(invalid(format!(
            "{} shares its Git directory with another repository (a commondir)",
            clone.display()
        )));
    }

    // Cycle 05's repository checks, and not a partial clone.
    super::history::check_repository(&repository)
        .map_err(|problem| invalid(format!("the clone cannot be read: {}", problem.describe())))?;
    let config = repository.config().map_err(git)?;
    if config.get_string("extensions.partialclone").is_ok() {
        return Err(invalid(
            "the clone is a partial clone (extensions.partialClone)".to_owned(),
        ));
    }
    let mut promisors = config
        .entries(Some(r"^remote\..*\.(promisor|partialclonefilter)$"))
        .map_err(git)?;
    if promisors.next().is_some() {
        return Err(invalid(
            "the clone is a partial clone (a promisor remote)".to_owned(),
        ));
    }

    // The working tree's configuration, and its publication remote.
    let manyhands = read_manyhands_config(&clone.join(canonical::CONFIG_PATH))
        .map_err(|reason| refuse(ResultCode::InvalidConfiguration, reason))?;
    let remote = manyhands.publication_remote.clone().ok_or_else(|| {
        refuse(
            ResultCode::InvalidConfiguration,
            "the configuration names no publication remote",
        )
    })?;
    let primary = manyhands.primary_branch;
    let invalid_remote = |reason: String| refuse(ResultCode::InvalidRemote, reason);
    let url = written(&config, &format!("remote.{remote}.url"))?
        .ok_or_else(|| invalid_remote(format!("the clone has no remote `{remote}` with a url")))?;
    let push_url = written(&config, &format!("remote.{remote}.pushurl"))?;
    for (label, text) in [
        Some(("url", &url)),
        push_url.as_ref().map(|text| ("pushurl", text)),
    ]
    .into_iter()
    .flatten()
    {
        if RepositoryUrl::parse(text).as_ref() != Some(&entry.url) {
            return Err(invalid_remote(format!(
                "the remote `{remote}` {label} is {text}, not {}",
                entry.url_text
            )));
        }
    }
    // What libgit2 uses must be what is written: no `insteadOf` or
    // `pushInsteadOf` at any level rewrote either.
    let found = repository
        .find_remote(&remote)
        .map_err(|error| invalid_remote(format!("the remote `{remote}`: {}", error.message())))?;
    if found.url() != Some(url.as_str()) || found.pushurl() != push_url.as_deref() {
        return Err(invalid_remote(format!(
            "the remote `{remote}` is rewritten by an insteadOf or pushInsteadOf setting; setup adopts a clone whose URLs are used as written"
        )));
    }

    // The primary branch is checked out.
    let primary_ref = format!("refs/heads/{primary}");
    let head = repository.find_reference("HEAD").map_err(git)?;
    if head.symbolic_target() != Some(primary_ref.as_str()) {
        return Err(Halt::Refused(
            ResultCode::WrongBranch,
            format!("the clone does not have {primary} checked out"),
        ));
    }

    // The working tree is clean, untracked files included; a repository
    // already set up is worked in by the dispatcher and is not asked.
    if !set_up {
        let mut options = StatusOptions::new();
        options.include_untracked(true).recurse_untracked_dirs(true);
        let statuses = repository.statuses(Some(&mut options)).map_err(git)?;
        if !statuses.is_empty() {
            return Err(Halt::Refused(
                ResultCode::WorktreeNotClean,
                "the working tree has changes or untracked files".to_owned(),
            ));
        }
    }
    Ok(Facts {
        root: clone.to_owned(),
        remote,
        primary,
    })
}

/// The one value of `key` as the configuration writes it, none when it is
/// not set; a key set more than once is refused.
fn written(config: &git2::Config, key: &str) -> Result<Option<String>, Halt> {
    let git = |error: git2::Error| refuse(ResultCode::InvalidRemote, git_words(&error));
    let mut entries = config.multivar(key, None).map_err(git)?;
    let mut values = Vec::new();
    while let Some(entry) = entries.next() {
        let entry = entry.map_err(git)?;
        values.push(entry.value().map(str::to_owned));
    }
    match &values[..] {
        [] => Ok(None),
        [Some(value)] => Ok(Some(value.clone())),
        _ => Err(refuse(
            ResultCode::InvalidRemote,
            format!("{key} is set more than once or is not text"),
        )),
    }
}

/// The working tree's `.manyhands/config.toml`, read without following a link
/// and without blocking, at most 64 KiB.
fn read_manyhands_config(path: &Path) -> Result<canonical::RepositoryConfig, String> {
    let metadata = fs::symlink_metadata(path)
        .map_err(|error| format!("{} cannot be read: {}", path.display(), io_words(&error)))?;
    if !metadata.file_type().is_file() {
        return Err(format!("{} is not a regular file", path.display()));
    }
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let file = options
        .open(path)
        .map_err(|error| format!("{} cannot be read: {}", path.display(), io_words(&error)))?;
    let mut bytes = Vec::new();
    file.take(CONFIG_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("{} cannot be read: {}", path.display(), io_words(&error)))?;
    if bytes.len() as u64 > CONFIG_BYTES {
        return Err(format!("{} is too large", path.display()));
    }
    let text = String::from_utf8(bytes).map_err(|_| format!("{} is not UTF-8", path.display()))?;
    // The first line of the problem only: for a file that is not TOML the
    // parser's message goes on with a snippet of the file and a caret.
    canonical::parse_repository_config(&text).map_err(|problem| {
        format!(
            "the configuration is not valid: {}",
            problem.message.lines().next().unwrap_or_default()
        )
    })
}

/// Step 6's first half: deletes the refs under `refs/remotes/<remote>/` that
/// `poll once` does not keep (R-18): any but the primary and the ticket and
/// document branches, `HEAD` included.
fn prune(root: &Path, remote: &str, primary: &str) -> Result<(), Halt> {
    let git = |error: git2::Error| refuse(ResultCode::InvalidPath, git_words(&error));
    let repository = Repository::open(root).map_err(git)?;
    let prefix = format!("refs/remotes/{remote}/");
    let primary = format!("{prefix}{primary}");
    let mut doomed = Vec::new();
    for reference in repository.references().map_err(git)? {
        let reference = reference.map_err(git)?;
        let Some(name) = reference.name() else {
            continue;
        };
        if let Some(rest) = name.strip_prefix(&prefix)
            && name != primary
            && !is_item_branch(rest)
        {
            doomed.push(name.to_owned());
        }
    }
    for name in doomed {
        repository
            .find_reference(&name)
            .and_then(|mut reference| reference.delete())
            .map_err(git)?;
    }
    Ok(())
}

/// Whether `rest` is `manyhands/ticket/<ID>` or `manyhands/document/<ID>`.
fn is_item_branch(rest: &str) -> bool {
    ["manyhands/ticket/", "manyhands/document/"]
        .iter()
        .filter_map(|kind| rest.strip_prefix(kind))
        .any(|id| {
            id.parse::<ItemId>()
                .is_ok_and(|parsed| parsed.to_string() == id)
        })
}

/// `git clone <url> <path>`, each argument quoted for a POSIX shell when it
/// holds anything but letters, digits and `@%_+=:,./-`.
pub(super) fn clone_command(url: &str, path: &Path) -> String {
    format!(
        "git clone {} {}",
        quote(url),
        quote(&path.to_string_lossy())
    )
}

fn quote(argument: &str) -> String {
    let plain = !argument.is_empty()
        && argument
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "@%_+=:,./-".contains(c));
    if plain {
        argument.to_owned()
    } else {
        format!("'{}'", argument.replace('\'', "'\\''"))
    }
}

/// What [`ServiceSteps`] asks its caller's consent for.
pub enum ConsentRequest<'a> {
    /// May the key `observed`, which the host of `repository` presents, be
    /// pinned?
    Host {
        repository: &'a str,
        observed: &'a HostObservationDto,
    },
    /// Does the CI rule hold for the remote at `url` of `repository`?
    Ci { repository: &'a str, url: &'a str },
}

/// The real [`SetupSteps`] over the service: `observe` is `host observe`,
/// `approve` is `host approve` prepared and executed with its confirmation
/// and a new request ID (an end state that already holds counts as done), and
/// `poll` is `poll once` under the request ID it is given. The two consents go to the
/// caller's closure. The network steps are proved by the SSH case.
pub struct ServiceSteps<'a, P, C> {
    credentials: &'a mut SessionCredentials<P>,
    cancel: &'a CancellationToken,
    consent: C,
}

impl<'a, P, C> ServiceSteps<'a, P, C> {
    pub fn new(
        credentials: &'a mut SessionCredentials<P>,
        cancel: &'a CancellationToken,
        consent: C,
    ) -> Self {
        Self {
            credentials,
            cancel,
            consent,
        }
    }
}

impl<P: SessionCredentialProvider, C: FnMut(ConsentRequest<'_>) -> Consent> SetupSteps
    for ServiceSteps<'_, P, C>
{
    fn observe(
        &mut self,
        service: &RepositoryService,
        root: &Path,
    ) -> Result<HostObservationDto, ResultCode> {
        let envelope = service.observe_host(root, None, self.credentials);
        match envelope.data {
            Some(observed) if envelope.code == ResultCode::Ok => Ok(observed),
            _ => Err(envelope.code),
        }
    }

    fn approve(
        &mut self,
        service: &RepositoryService,
        root: &Path,
        observed: &HostObservationDto,
    ) -> Result<(), ResultCode> {
        let mutation = || {
            Mutation::HostApprove(HostApproveInput {
                root: root.to_owned(),
                authority: SshAuthority {
                    host: observed.host.clone(),
                    port: observed.port,
                },
                algorithm: observed.presented_algorithm.clone(),
                fingerprint: observed.presented_fingerprint.clone(),
            })
        };
        let prepared = service.prepare(&mutation());
        let confirmation = match prepared.data.and_then(|data| data.into_preview()) {
            Some(preview) => ConfirmationId::parse(&preview.confirmation_id)
                .map_err(|_| ResultCode::InternalError)?,
            None if prepared.code == ResultCode::AlreadyApplied => return Ok(()),
            None => return Err(prepared.code),
        };
        let executed = service.execute(
            MutationCall {
                request_id: RequestId::new(),
                confirmation: Some(confirmation),
                mutation: mutation(),
            },
            self.credentials,
            &mut NoProgress,
            self.cancel,
        );
        match executed.code {
            ResultCode::Ok | ResultCode::AlreadyApplied => Ok(()),
            code => Err(code),
        }
    }

    fn poll(
        &mut self,
        service: &RepositoryService,
        root: &Path,
        request: &RequestId,
    ) -> ResultCode {
        service
            .execute(
                MutationCall {
                    request_id: *request,
                    confirmation: None,
                    mutation: Mutation::PollOnce(PollOnceInput {
                        root: root.to_owned(),
                    }),
                },
                self.credentials,
                &mut NoProgress,
                self.cancel,
            )
            .code
    }

    fn consent_host(&mut self, repository: &str, observed: &HostObservationDto) -> Consent {
        (self.consent)(ConsentRequest::Host {
            repository,
            observed,
        })
    }

    fn consent_ci(&mut self, repository: &str, url: &str) -> Consent {
        (self.consent)(ConsentRequest::Ci { repository, url })
    }

    fn cancelled(&self) -> bool {
        self.cancel.is_cancelled()
    }
}
