//! The factory's dispatcher verbs (Wave 07 Cycle 06, design Part H):
//! `factory setup`, `factory run`, `factory stop` and `factory status`.
//!
//! `factory stop` and `factory status` are catalogued as reads, as
//! `factory approve` is. Neither creates anything: the factory directory's
//! store, `store.sqlite3` in the factory directory, is opened only when its
//! file exists (K-1). Each handler
//! takes what the machine supplies as a parameter, the lock path (`status`)
//! and the process probe (`status` and `stop`), so the unit tests give them
//! temporary paths and a fake probe and no CLI row reaches the machine's lock
//! (R-15).

use std::{
    cell::{Cell, RefCell},
    collections::BTreeSet,
    ffi::{OsStr, OsString},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use clap::ArgMatches;
#[cfg(target_os = "linux")]
use manyhands::factory::{CheckState, NixSetting, SandboxHost, SandboxSettings, Tools};
use manyhands::{
    factory::{
        Candidate, CheckInput, CheckReport, ConfigProblem, ConfigProblemCode,
        Consent as SetupConsent, ConsentRequest, Dispatcher, DispatcherOptions, Event,
        FactoryConfig, FactoryLock, FactoryStatus, FactoryStore, INBOUND_MILLIS, LOCK_PATH,
        LockError, NIX_DAEMON_SOCKET, NixTrust, PromptGate, RefusedRoots, ServicePolls,
        ServiceSteps, SetupOptions, SetupReport, SetupStop, StopKind, StopReason, Unused,
        WorkerHost, WorkerProgram, check, check_directory, nix_trust, quote_text,
        read_factory_config, refuse_sandbox_paths, runnable_harnesses, running, setup,
        status_with_harnesses, tools_found,
    },
    repository::{
        CancellationToken, ProcessProbe, ReadError, RepositoryService, SystemClock,
        keys::{PassphraseResponse, SessionCredentialProvider, SessionCredentials, UnlockRequest},
    },
    results::{Envelope, ResultCode, Scope},
};
use serde::Serialize;
use time::OffsetDateTime;

use crate::{
    interrupt,
    mutate::Session,
    prompt::{self, TerminalProvider},
    render::{self, Human, Output, envelope_output, failure_output},
    terminal::Terminal,
};

/// The machine's lock file where it can be tested (K-11).
pub fn lock_path() -> Option<&'static Path> {
    cfg!(unix).then(|| Path::new(LOCK_PATH))
}

/// `command_unavailable`, with the sentence the human form adds.
fn unavailable(session: &Session, command: &str, sentence: String) -> Output {
    failure_output(
        session.json,
        &Envelope::failure(
            command,
            Scope::default(),
            render::UNAVAILABLE_CODE,
            Vec::new(),
        ),
        Some(sentence),
    )
}

/// A refusal in the ordinary envelope, with the lines the human form adds.
fn refusal(json: bool, command: &str, code: ResultCode, extra: Option<String>) -> Output {
    failure_output(
        json,
        &Envelope::failure(command, Scope::default(), code, Vec::new()),
        extra,
    )
}

/// `platform_unsupported`: the factory runs only on Linux in this release
/// (K-15, R-14).
fn unsupported(json: bool, command: &str) -> Output {
    refusal(json, command, ResultCode::PlatformUnsupported, None)
}

/// An answer of `factory run` before it started, in the ordinary envelope:
/// its data says what the human form says, the code, the path that cannot be
/// used, the sentence, and the problems of `factory.toml` (K-1, K-2).
fn run_refusal(
    json: bool,
    code: ResultCode,
    path: Option<String>,
    reason: Option<String>,
    problems: &[ConfigProblem],
) -> Output {
    refusal_with_data("factory run", json, code, path, reason, problems)
}

/// [`run_refusal`] for `command`: `factory check` answers its refusals with
/// `factory run`'s data too.
fn refusal_with_data(
    command: &str,
    json: bool,
    code: ResultCode,
    path: Option<String>,
    reason: Option<String>,
    problems: &[ConfigProblem],
) -> Output {
    let data = StopDto {
        code: code.as_str(),
        path,
        reason,
        problems: problems.iter().map(problem_dto).collect(),
    };
    let mut extra = match (&data.path, &data.reason) {
        (Some(path), Some(reason)) => format!("{} {reason}\n", render::field(path)),
        (None, Some(reason)) => format!("{reason}\n"),
        _ => String::new(),
    };
    extra.push_str(&problem_lines(problems));
    let envelope =
        Envelope::<serde_json::Value>::failure(command, Scope::default(), code, Vec::new())
            .with_data(serde_json::to_value(&data).unwrap_or(serde_json::Value::Null));
    failure_output(json, &envelope, (!extra.is_empty()).then_some(extra))
}

/// `run_refusal` for a code that needs nothing said.
fn run_plain(json: bool, code: ResultCode) -> Output {
    run_refusal(json, code, None, None, &[])
}

/// The session's terminal, owned in one place: it serves the consents of
/// setup (through `prompt::consent`) and, lent to each prompt in turn, the
/// passphrase of the session's credentials, so that `ServiceSteps` and
/// `SessionCredentials` can share it (R-12). Without a terminal every consent
/// is `Unavailable` and every passphrase request unavailable.
pub struct TerminalSetup {
    terminal: RefCell<Option<Box<dyn Terminal>>>,
    /// Evidence for R-18 that `TerminalProvider` keeps; nothing here reads it.
    supplied: Cell<bool>,
}

impl TerminalSetup {
    pub fn new(terminal: Option<Box<dyn Terminal>>) -> Self {
        Self {
            terminal: RefCell::new(terminal),
            supplied: Cell::new(false),
        }
    }

    /// What `request` asks, in the words the person reads before the
    /// question.
    fn preview(request: &ConsentRequest<'_>) -> String {
        match request {
            ConsentRequest::Host {
                repository,
                observed,
            } => format!(
                "The host {}:{} of repository {} presents this key:\n  algorithm: {}\n  fingerprint: {}\nApproving pins this key for the host in the factory's data directory.\n",
                render::definition_field(&observed.host),
                observed.port,
                render::definition_field(repository),
                render::definition_field(&observed.presented_algorithm),
                render::definition_field(&observed.presented_fingerprint),
            ),
            ConsentRequest::Ci { repository, url } => format!(
                "Repository {}, remote {}.\nThe remote must run no CI with the repository's secrets or a write token on `manyhands/ticket/*` branches. Confirming records that it holds.\n",
                render::definition_field(repository),
                render::definition_field(url),
            ),
        }
    }

    /// The person's answer to `request`; a cancelled answer is a no, and no
    /// terminal is `Unavailable`.
    pub fn consent_to(&self, request: ConsentRequest<'_>) -> SetupConsent {
        let mut terminal = self.terminal.borrow_mut();
        let Some(terminal) = terminal.as_deref_mut() else {
            return SetupConsent::Unavailable;
        };
        match prompt::consent(terminal, &Self::preview(&request)) {
            prompt::Consent::Yes => SetupConsent::Yes,
            prompt::Consent::No => SetupConsent::No,
        }
    }

    /// A passphrase provider that borrows the terminal for each request.
    pub fn provider(&self) -> LentTerminal<'_> {
        LentTerminal(self)
    }
}

/// The passphrase provider of a `TerminalSetup`: each request borrows the
/// terminal, asks, and gives it back.
pub struct LentTerminal<'a>(&'a TerminalSetup);

impl SessionCredentialProvider for LentTerminal<'_> {
    fn request_passphrase(&mut self, request: &UnlockRequest) -> PassphraseResponse {
        let mut terminal = self.0.terminal.borrow_mut();
        let terminal = terminal
            .as_deref_mut()
            .map(|terminal| terminal as &mut dyn Terminal);
        TerminalProvider::new(terminal, &self.0.supplied).request_passphrase(request)
    }
}

/// One event as one line, flushed at once: a JSON object with `--json`, the
/// human line without it. An error means the reader has gone, which stops the
/// run (ruling 7-3).
pub fn write_event(out: &mut dyn Write, json: bool, event: &Event) -> io::Result<()> {
    let mut line = if json {
        event.to_json()
    } else {
        event.to_line()
    };
    line.push('\n');
    out.write_all(line.as_bytes())?;
    out.flush()
}

fn problem_dto(problem: &ConfigProblem) -> ProblemDto {
    ProblemDto {
        key: problem.key.clone(),
        code: problem.code.as_str(),
    }
}

/// The lines of a configuration's problems, for the human form.
fn problem_lines(problems: &[ConfigProblem]) -> String {
    problems
        .iter()
        .map(|problem| {
            format!(
                "problem key={} code={}\n",
                quote_text(&problem.key),
                problem.code.as_str()
            )
        })
        .collect()
}

/// The data of `factory setup`: what the report holds.
#[derive(Debug, Serialize)]
pub struct SetupDto {
    pub directory: String,
    pub created: bool,
    pub modes_ok: bool,
    pub template_written: bool,
    pub key: Option<String>,
    pub repositories: Vec<RepositorySetupDto>,
    pub stop: Option<StopDto>,
}

#[derive(Debug, Serialize)]
pub struct RepositorySetupDto {
    pub name: String,
    pub url: String,
    pub state: &'static str,
    pub code: Option<&'static str>,
    pub reason: Option<String>,
    pub clone_command: Option<String>,
}

/// Why setup went no further than the directory, the file, the lock or the
/// key; and the data of every answer of `factory run` before it started.
#[derive(Debug, Serialize)]
pub struct StopDto {
    pub code: &'static str,
    pub path: Option<String>,
    pub reason: Option<String>,
    pub problems: Vec<ProblemDto>,
}

fn stop_data(stop: &SetupStop) -> StopDto {
    let (code, path, reason, problems) = match stop {
        SetupStop::InvalidPath(refusal) => (
            ResultCode::InvalidPath,
            Some(refusal.path.to_string_lossy().into_owned()),
            Some(refusal.reason.clone()),
            Vec::new(),
        ),
        SetupStop::InvalidConfiguration(problems) => (
            ResultCode::InvalidConfiguration,
            None,
            None,
            problems.iter().map(problem_dto).collect(),
        ),
        SetupStop::FactoryRunning => (ResultCode::FactoryRunning, None, None, Vec::new()),
        SetupStop::Failed { code, reason } => (*code, None, Some(reason.clone()), Vec::new()),
    };
    StopDto {
        code: code.as_str(),
        path,
        reason,
        problems,
    }
}

/// `report` as the answer publishes it.
pub fn setup_data(report: &SetupReport) -> SetupDto {
    SetupDto {
        directory: report.directory.to_string_lossy().into_owned(),
        created: report.created,
        modes_ok: report.modes_ok,
        template_written: report.template_written,
        key: report.key.map(|key| key.to_string()),
        repositories: report
            .repositories
            .iter()
            .map(|repository| RepositorySetupDto {
                name: repository.name.clone(),
                url: repository.url.clone(),
                state: repository.state.as_str(),
                code: repository.code.map(ResultCode::as_str),
                reason: repository.reason.clone(),
                clone_command: repository.clone_command.clone(),
            })
            .collect(),
        stop: report.stop.as_ref().map(stop_data),
    }
}

/// `report` in words, one line for each fact, as `factory status` writes its
/// own: a word and `name=value` pairs, text quoted and escaped, the published
/// enumerations and booleans bare, none as `null`.
pub fn setup_text(report: &SetupReport) -> Human {
    let mut out = format!(
        "factory directory={} created={} modes_ok={} template_written={} key={}\n",
        quote_text(&report.directory.to_string_lossy()),
        report.created,
        report.modes_ok,
        report.template_written,
        quoted_or_null(report.key.map(|key| key.to_string()).as_deref()),
    );
    match &report.stop {
        None => {}
        Some(SetupStop::InvalidPath(refusal)) => out.push_str(&format!(
            "stop code=invalid_path path={} reason={}\n",
            quote_text(&refusal.path.to_string_lossy()),
            quote_text(&refusal.reason)
        )),
        Some(SetupStop::InvalidConfiguration(problems)) => {
            out.push_str("stop code=invalid_configuration\n");
            out.push_str(&problem_lines(problems));
        }
        Some(SetupStop::FactoryRunning) => out.push_str("stop code=factory_running\n"),
        Some(SetupStop::Failed { code, reason }) => out.push_str(&format!(
            "stop code={} reason={}\n",
            code.as_str(),
            quote_text(reason)
        )),
    }
    for repository in &report.repositories {
        out.push_str(&format!(
            "repository name={} url={} state={} code={} reason={} clone_command={}\n",
            quote_text(&repository.name),
            quote_text(&repository.url),
            repository.state.as_str(),
            repository.code.map_or("null", ResultCode::as_str),
            quoted_or_null(repository.reason.as_deref()),
            quoted_or_null(repository.clone_command.as_deref()),
        ));
    }
    let mut notes = Vec::new();
    if report.template_written {
        notes
            .push("factory.toml was written. Fill it in, then run factory setup again.".to_owned());
    }
    Human { stdout: out, notes }
}

/// The answer of `factory setup` for `report`: `ok` when every repository is
/// ready, else the report's code with the report as the data, so that a
/// failure keeps what was done. In words a failure and its report go to
/// standard error.
fn setup_output(json: bool, report: &SetupReport) -> Output {
    let code = report.code();
    let data = setup_data(report);
    let envelope = if code == ResultCode::Ok {
        Envelope::read_success("factory setup", Scope::default(), data)
    } else {
        Envelope::mutation("factory setup", Scope::default(), code.outcome(), code).with_data(data)
    };
    let human = setup_text(report);
    if json || envelope.failure_class().is_none() {
        envelope_output(json, &envelope, |_| human)
    } else {
        let mut extra = human.stdout;
        extra.push_str(&render::note_lines(&human.notes));
        failure_output(
            false,
            &render::refusal_of(&envelope, Vec::new()),
            Some(extra),
        )
    }
}

/// Opens the interrupt window around the whole of setup and hands its token to
/// the steps, so that a press during a poll or a host step stops it at a safe
/// point, as it does every other `poll once` at the CLI (R-21, C-9).
pub type SetupWindow<'a> = dyn Fn(&mut dyn FnMut(&CancellationToken)) + 'a;

/// `factory setup`, past the platform check: sets the factory up with the
/// session's terminal for its consents and its passphrase, at the lock path
/// it is given (K-5).
fn answer_setup(
    service: &RepositoryService,
    session: &mut Session,
    args: &ArgMatches,
    lock: Option<&Path>,
    probe: &dyn ProcessProbe,
    window: &SetupWindow<'_>,
) -> Output {
    let command = "factory setup";
    let (Some(directory), Some(lock)) = (service.factory_directory(), lock) else {
        let code = if lock.is_some() {
            ResultCode::InvalidPath
        } else {
            ResultCode::PlatformUnsupported
        };
        return refusal(session.json, command, code, None);
    };
    let key = args.get_one::<String>("key").map(PathBuf::from);
    let terminal = TerminalSetup::new(session.terminal.take());
    let mut credentials = SessionCredentials::new(terminal.provider());
    let options = SetupOptions {
        directory,
        key: key.as_deref(),
        lock,
        probe,
        clock: Arc::new(SystemClock),
    };
    let mut report = None;
    window(&mut |cancel| {
        let mut steps =
            ServiceSteps::new(&mut credentials, cancel, |request: ConsentRequest<'_>| {
                terminal.consent_to(request)
            });
        report = Some(setup(&options, &mut steps));
    });
    match report {
        Some(report) => setup_output(session.json, &report),
        None => refusal(session.json, command, ResultCode::InternalError, None),
    }
}

/// `factory setup [--key <path>]`: creates the factory directory and its
/// folders, writes the `factory.toml` template, imports the key, and adopts
/// each repository's clone, asking on the terminal device for consent at the
/// host and the CI rule, even with `--json` (decision 11).
pub fn factory_setup(
    service: &RepositoryService,
    session: &mut Session,
    args: &ArgMatches,
    lock: Option<&Path>,
    probe: &dyn ProcessProbe,
) -> Output {
    if !cfg!(target_os = "linux") {
        return unsupported(session.json, "factory setup");
    }
    interrupt::reset();
    answer_setup(service, session, args, lock, probe, &|work| {
        interrupt::during(|token| work(token))
    })
}

/// The dispatcher's run, as the window is given it: it takes the question
/// whether Ctrl-C was pressed, and answers why the run stopped.
pub type Run<'a> = dyn FnMut(&dyn Fn() -> bool) -> StopReason + 'a;

/// What the sandbox check is asked about this machine and this factory
/// (design Part H).
#[cfg(target_os = "linux")]
pub struct SandboxQuery<'a> {
    /// The factory directory, as an absolute path.
    pub directory: &'a Path,
    pub config: &'a FactoryConfig,
    /// The dispatcher's `PATH`, where the tools are looked for.
    pub path: &'a OsStr,
    /// The operator's home; `None` when it cannot be determined.
    pub home: Option<&'a Path>,
    /// The operator's Manyhands data directory.
    pub data_directory: &'a Path,
}

/// Why the sandbox cannot start: the check that failed, and why in plain
/// words. Neither names a path or repeats a probe's finding: both are
/// published (K-13's published-reasons rule).
#[cfg(target_os = "linux")]
#[derive(Debug, PartialEq, Eq)]
pub struct SandboxRefusal {
    pub check: &'static str,
    pub reason: String,
}

/// The sandbox check of `factory run`: the settings of the host when the
/// sandbox can start, else why not.
#[cfg(target_os = "linux")]
pub type SandboxCheck<'a> =
    dyn FnMut(&SandboxQuery<'_>) -> Result<SandboxSettings, SandboxRefusal> + 'a;

/// What `factory run` is given by the machine: where its events go, how it
/// waits, the window in which Ctrl-C is seen, and the check that the sandbox
/// can start, so that its unit tests give it a buffer, no sleep, a window
/// that is shut or open and a sandbox that passes or refuses (R-15, R-20).
pub struct RunEnvironment<'a> {
    /// The locked standard output, in production.
    pub out: &'a mut dyn Write,
    /// The dispatcher's sleeper.
    pub sleep: &'a mut dyn FnMut(Duration),
    /// Opens the interrupt window around the dispatcher's run, and hands the
    /// run the question whether Ctrl-C was pressed.
    pub window: &'a dyn Fn(&mut Run<'_>) -> StopReason,
    /// Whether the sandbox can start, asked before the lock unless the run is
    /// a dry run.
    #[cfg(target_os = "linux")]
    pub sandbox: &'a mut SandboxCheck<'a>,
}

/// What `factory run` needs of a directory it will run in: its
/// `factory.toml` and its folders (K-1, K-10 step 1). Nothing is created.
fn run_directory(directory: &Path, json: bool) -> Result<FactoryConfig, Output> {
    let config = read_factory_config(directory).map_err(|problems| {
        run_refusal(
            json,
            ResultCode::InvalidConfiguration,
            None,
            None,
            &problems,
        )
    })?;
    if let Err(refused) = check_directory(directory) {
        return Err(run_refusal(
            json,
            ResultCode::InvalidPath,
            Some(refused.path.to_string_lossy().into_owned()),
            Some(refused.reason),
            &[],
        ));
    }
    Ok(config)
}

/// The dispatcher's `PATH`, where the sandbox's tools and the harnesses'
/// programs are looked for.
fn machine_path() -> OsString {
    std::env::var_os("PATH").unwrap_or_default()
}

/// The operator's home folder; `None` when it cannot be determined.
fn machine_home() -> Option<PathBuf> {
    directories::BaseDirs::new().map(|dirs| dirs.home_dir().to_owned())
}

/// What `sandbox_paths` may not be, as `refuse_sandbox_paths` judges it; an
/// unknown home is an empty path, which no entry is or holds.
fn refused_roots(directory: &Path, home: Option<&Path>, data_directory: &Path) -> RefusedRoots {
    RefusedRoots {
        factory_directory: directory.to_owned(),
        home: home.map(Path::to_owned).unwrap_or_default(),
        data_directory: Some(data_directory.to_owned()),
    }
}

/// The harnesses this machine can run (K-12), which the dispatcher, a dry run
/// and `factory status` are given: those of `config` whose program the sandbox
/// finds, for the `sandbox_paths` that `refuse_sandbox_paths` allowed (none
/// when it refused the file). Off Linux nothing is run, so nothing is checked.
fn runnable_set(
    config: &FactoryConfig,
    directory: &Path,
    data_directory: &Path,
    home: Option<&Path>,
    path: &OsStr,
) -> Option<BTreeSet<String>> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let roots = refused_roots(directory, home, data_directory);
    let allowed = refuse_sandbox_paths(config, &roots).unwrap_or_default();
    Some(runnable_harnesses(config, &allowed, path))
}

/// Why `check` is the first that did not pass, in plain words that name no
/// path and repeat no finding: a probe's finding can hold a host's address
/// (K-13's published-reasons rule), so only its name is said.
#[cfg(target_os = "linux")]
fn refusal_of(check: &manyhands::factory::Check) -> SandboxRefusal {
    let reason = match check.state {
        CheckState::Missing => format!("{} was not found on PATH", check.name),
        CheckState::Skipped => format!("the {} check was skipped", check.name),
        CheckState::Failed | CheckState::Ok => format!("the {} check failed", check.name),
    };
    SandboxRefusal {
        check: check.name,
        reason,
    }
}

/// The production check that the sandbox can start (design Part H, K-1): the
/// Nix daemon is asked once, only when `nix_daemon` is true and the tools are
/// found (R-25); `start` runs `factory check`'s checks from `bwrap` through
/// `nix_store`, and the first that did not pass is the refusal. Then the
/// host's settings, from the tools found, the allowed `sandbox_paths`, the
/// harnesses of `factory.toml`, the dispatcher's environment and the user it
/// runs as.
#[cfg(target_os = "linux")]
fn sandbox_settings(
    query: &SandboxQuery<'_>,
    program: &Path,
    passed: &[(OsString, OsString)],
    nix: &mut dyn FnMut(bool, &OsStr) -> NixTrust,
    start: &mut dyn FnMut(&CheckInput) -> CheckReport,
) -> Result<SandboxSettings, SandboxRefusal> {
    use std::os::unix::fs::MetadataExt;
    let config = query.config;
    let Some(home) = query.home else {
        return Err(SandboxRefusal {
            check: "sandbox",
            reason: "the operator's home folder could not be found".to_owned(),
        });
    };
    let roots = refused_roots(query.directory, query.home, query.data_directory);
    let allowed = refuse_sandbox_paths(config, &roots).ok();
    let trust = if config.nix_daemon && tools_found(query.path) {
        nix(config.nix_daemon, query.path)
    } else {
        NixTrust::NoDaemon
    };
    let input = CheckInput {
        directory: query.directory.to_owned(),
        path: query.path.to_owned(),
        program: WorkerProgram::production(program.to_owned()),
        nix_daemon: config.nix_daemon,
        nix: trust,
        sandbox_paths: config.sandbox_paths.clone(),
        allowed: allowed.clone(),
        home: home.to_owned(),
        data_directory: Some(query.data_directory.to_owned()),
        passed: passed.to_vec(),
        limit: Duration::from_secs(60),
        inbound_millis: INBOUND_MILLIS,
    };
    let report = start(&input);
    if let Some(problem) = report.first_problem() {
        return Err(refusal_of(problem));
    }
    let tools = Tools::find(query.path).map_err(|missing| SandboxRefusal {
        check: missing.name(),
        reason: format!("{} was not found on PATH", missing.name()),
    })?;
    let own = std::fs::metadata("/proc/self").map_err(|_| SandboxRefusal {
        check: "sandbox",
        reason: "the operator's user could not be read".to_owned(),
    })?;
    Ok(SandboxSettings {
        directory: query.directory.to_owned(),
        tools,
        program: WorkerProgram::production(program.to_owned()),
        harnesses: config
            .harnesses
            .iter()
            .map(|harness| (harness.name.clone(), harness.clone()))
            .collect(),
        read_only: allowed.unwrap_or_default(),
        nix: if config.nix_daemon && trust == NixTrust::Untrusted {
            NixSetting::Untrusted
        } else {
            NixSetting::Off
        },
        uid: own.uid(),
        gid: own.gid(),
        passed: passed.to_vec(),
        clock: Arc::new(SystemClock),
        sleep: Box::new(std::thread::sleep),
        pack_deadline: Duration::from_secs(600),
    })
}

/// The sandbox host of a run that is not a dry run: the machine's check is
/// asked, and a refusal is the answer `sandbox_unavailable`, with the
/// configuration's `invalid_sandbox_path` problems when `sandbox_paths` is the
/// cause. A dry run needs no host and asks nothing.
#[cfg(target_os = "linux")]
fn sandbox_host(
    environment: &mut RunEnvironment<'_>,
    query: &SandboxQuery<'_>,
    dry_run: bool,
    json: bool,
) -> Result<Option<Box<dyn WorkerHost>>, Output> {
    if dry_run {
        return Ok(None);
    }
    match (environment.sandbox)(query) {
        Ok(settings) => Ok(Some(Box::new(SandboxHost::new(settings)))),
        Err(refusal) => {
            let problems = if refusal.check == "sandbox_paths" {
                let roots = refused_roots(query.directory, query.home, query.data_directory);
                refuse_sandbox_paths(query.config, &roots)
                    .err()
                    .unwrap_or_default()
            } else {
                Vec::new()
            };
            Err(run_refusal(
                json,
                ResultCode::SandboxUnavailable,
                None,
                Some(refusal.reason),
                &problems,
            ))
        }
    }
}

/// `factory run`, past the platform check, in the order of K-10 step 1:
/// the flags, `factory.toml` and the directory, the sandbox's start check
/// (unless `--dry-run`), the time, the lock, the store and the data
/// directory; each answer is the ordinary envelope, before any
/// event, and creates nothing. Then the dispatcher runs in one interrupt
/// window and its events go to the environment's output, each one a line,
/// flushed. The answer has no standard output, and the exit status of the
/// code of its `stopped` event (ruling 7-3).
fn answer_run(
    service: &RepositoryService,
    session: &mut Session,
    args: &ArgMatches,
    lock: Option<&Path>,
    probe: &dyn ProcessProbe,
    environment: &mut RunEnvironment<'_>,
) -> Output {
    let command = "factory run";
    let json = session.json;
    let (dry_run, once, until_idle) = (
        args.get_flag("dry-run"),
        args.get_flag("once"),
        args.get_flag("until-idle"),
    );
    if [dry_run, once, until_idle]
        .into_iter()
        .filter(|given| *given)
        .count()
        > 1
    {
        return run_refusal(
            json,
            ResultCode::UsageError,
            None,
            Some("Give at most one of --dry-run, --once and --until-idle.".to_owned()),
            &[],
        );
    }
    for (flag, given) in [("--once", once), ("--until-idle", until_idle)] {
        if given {
            return run_refusal(
                json,
                render::UNAVAILABLE_CODE,
                None,
                Some(format!("factory run {flag} arrives with Cycle 06b.")),
                &[],
            );
        }
    }
    let Some(directory) = service.factory_directory() else {
        return run_plain(json, ResultCode::InvalidPath);
    };
    let config = match run_directory(directory, json) {
        Ok(config) => config,
        Err(output) => return output,
    };
    // Before the lock (K-14, R-12): a sandbox that cannot start is refused
    // while no dispatcher state has been touched, and a dry run asks nothing
    // of it. Both the host and a dry run are given the harnesses this
    // machine can run.
    let absolute = std::path::absolute(directory).unwrap_or_else(|_| directory.to_owned());
    let path = machine_path();
    let home = machine_home();
    let harnesses = runnable_set(
        &config,
        &absolute,
        service.data_directory(),
        home.as_deref(),
        &path,
    );
    #[cfg(target_os = "linux")]
    let mut host = {
        let query = SandboxQuery {
            directory: &absolute,
            config: &config,
            path: &path,
            home: home.as_deref(),
            data_directory: service.data_directory(),
        };
        match sandbox_host(environment, &query, dry_run, json) {
            Ok(host) => host,
            Err(output) => return output,
        }
    };
    #[cfg(not(target_os = "linux"))]
    let mut host: Option<Box<dyn WorkerHost>> = None;
    let Some(lock_file) = lock else {
        return run_plain(json, ResultCode::PlatformUnsupported);
    };
    // Noted before the lock, so that a stop request made from now on is this
    // dispatcher's (K-10 step 1).
    let started_nanos = OffsetDateTime::now_utc().unix_timestamp_nanos();
    let held = match FactoryLock::acquire(lock_file) {
        Ok(held) => held,
        Err(LockError::Held) => return run_plain(json, ResultCode::FactoryRunning),
        Err(LockError::Unsupported) => return run_plain(json, ResultCode::PlatformUnsupported),
        Err(_) => return run_plain(json, ResultCode::InvalidPath),
    };
    let data = directory.join("data");
    let internal = || run_plain(json, ResultCode::InternalError);
    match FactoryStore::open_existing(directory) {
        Ok(Some(store)) if running(&store, probe) => {
            return run_plain(json, ResultCode::FactoryRunning);
        }
        Ok(_) => {}
        Err(_) => return internal(),
    }
    // The service first: a refusal that follows must not leave a new store
    // behind (K-10 step 1).
    let own = match RepositoryService::open_at(&data) {
        Ok(own) => own.with_factory_directory(Some(directory.to_owned())),
        Err(error) => {
            let code = ReadError::from(error)
                .to_envelope::<serde_json::Value>(command)
                .code;
            return run_plain(json, code);
        }
    };
    let Ok(store) = FactoryStore::open_or_create(directory) else {
        return internal();
    };

    let terminal = TerminalSetup::new(session.terminal.take());
    let gate = PromptGate::new(terminal.provider());
    let prompts = gate.handle();
    let mut credentials = SessionCredentials::new(gate);
    let mut polls = ServicePolls::new(&own, &mut credentials);
    let directory = absolute;
    let options = DispatcherOptions {
        directory: &directory,
        config: &config,
        clock: Arc::new(SystemClock),
        started_nanos,
        dry_run,
        prompts: Some(prompts),
    };
    let RunEnvironment {
        out, sleep, window, ..
    } = environment;
    // With a host the publisher polls in place of the dispatcher's own polls,
    // which nothing then asks (design R-8).
    let mut unused = Unused;
    let built = match host.as_deref_mut() {
        Some(host) => Dispatcher::new(
            &own,
            &store,
            options,
            Some(&held),
            &mut unused,
            &mut **sleep,
        )
        .map(|dispatcher| dispatcher.with_host(host, &mut polls)),
        None => Dispatcher::new(&own, &store, options, Some(&held), &mut polls, &mut **sleep),
    };
    let Ok(mut dispatcher) = built else {
        return internal();
    };
    if let Some(harnesses) = harnesses {
        dispatcher = dispatcher.with_harnesses(harnesses);
    }
    let reason = window(&mut |interrupted| {
        dispatcher.run(
            &mut |event| write_event(&mut **out, json, event),
            interrupted,
        )
    });
    Output {
        stdout: Vec::new(),
        stderr: Vec::new(),
        status: render::exit_status(reason.code().failure_class()),
    }
}

/// `factory run [--dry-run]`: runs the dispatcher in the foreground and
/// writes one event per line on standard output until it is stopped. Before
/// the lock, unless `--dry-run`, the sandbox's start check runs, and its
/// failure is the answer `sandbox_unavailable` ([`answer_run`] has the order
/// of the answers). A key's
/// passphrase is asked for at most once, in the first tick, on the terminal
/// device, even with `--json` (decision 11).
pub fn factory_run(
    service: &RepositoryService,
    session: &mut Session,
    args: &ArgMatches,
    lock: Option<&Path>,
    probe: &dyn ProcessProbe,
) -> Output {
    if !cfg!(target_os = "linux") {
        return run_plain(session.json, ResultCode::PlatformUnsupported);
    }
    interrupt::reset();
    let stdout = io::stdout();
    let mut out = stdout.lock();
    let mut sleep = std::thread::sleep;
    // The production check of the sandbox: the tools, `sandbox_paths`, the
    // Nix daemon's trust and the checks of `factory check` (K-1, R-20).
    #[cfg(target_os = "linux")]
    let Ok(program) = std::env::current_exe() else {
        return run_plain(session.json, ResultCode::InternalError);
    };
    #[cfg(target_os = "linux")]
    let passed: Vec<(OsString, OsString)> = std::env::vars_os().collect();
    #[cfg(target_os = "linux")]
    let mut nix = |nix_daemon: bool, path: &OsStr| {
        nix_trust(
            nix_daemon,
            Path::new(NIX_DAEMON_SOCKET),
            path,
            &mut std::thread::sleep,
            &SystemClock,
        )
    };
    #[cfg(target_os = "linux")]
    let mut start = |input: &CheckInput| check(input, &mut std::thread::sleep, &SystemClock);
    #[cfg(target_os = "linux")]
    let mut sandbox =
        |query: &SandboxQuery<'_>| sandbox_settings(query, &program, &passed, &mut nix, &mut start);
    answer_run(
        service,
        session,
        args,
        lock,
        probe,
        &mut RunEnvironment {
            out: &mut out,
            sleep: &mut sleep,
            window: &|work: &mut Run<'_>| interrupt::during(|token| work(&|| token.is_cancelled())),
            #[cfg(target_os = "linux")]
            sandbox: &mut sandbox,
        },
    )
}

/// The data of `factory stop`.
#[derive(Debug, Serialize)]
pub struct FactoryStopDto {
    /// A dispatcher is running by the store's record and its process.
    pub running: bool,
    /// The request this answer wrote; none when it wrote none.
    pub requested: Option<&'static str>,
}

fn internal() -> ReadError {
    ReadError::new(ResultCode::InternalError)
}

/// The answer of `factory stop` for the factory at `directory`: `ok` and one
/// request written when its store shows a dispatcher running, else
/// `already_applied` and nothing written. A store that is not there is not
/// opened or created.
fn stop_answer(
    directory: Option<&Path>,
    kind: StopKind,
    probe: &dyn ProcessProbe,
    now: &dyn Fn() -> OffsetDateTime,
) -> Result<Envelope<FactoryStopDto>, ReadError> {
    let directory = directory.ok_or_else(|| ReadError::new(ResultCode::InvalidPath))?;
    let store = FactoryStore::open_existing(directory).map_err(|_| internal())?;
    let Some(store) = store.filter(|store| running(store, probe)) else {
        return Ok(Envelope::read_answer(
            "factory stop",
            Scope::default(),
            ResultCode::AlreadyApplied,
            FactoryStopDto {
                running: false,
                requested: None,
            },
        ));
    };
    // The time is taken after the read of `running`, so that a dispatcher that
    // started in between, whose start is after the request, does not ignore it
    // while this answers `ok` (K-13).
    store
        .request_stop(kind, now().unix_timestamp_nanos())
        .map_err(|_| internal())?;
    Ok(Envelope::read_success(
        "factory stop",
        Scope::default(),
        FactoryStopDto {
            running: true,
            requested: Some(kind.as_str()),
        },
    ))
}

fn stop_text(data: &FactoryStopDto) -> Human {
    let stdout = match data.requested {
        Some(_) => "Stop requested: the dispatcher stops after its tick.\n",
        None => "No dispatcher is running.\n",
    };
    Human {
        stdout: stdout.to_owned(),
        notes: Vec::new(),
    }
}

/// `factory stop [--now]`: asks the running dispatcher to stop, by one row in
/// its store. It reads whether one runs and nothing else. In this release
/// `--now` stops as `stop` does, after the tick in progress.
pub fn factory_stop(
    service: &RepositoryService,
    session: &Session,
    args: &ArgMatches,
    probe: &dyn ProcessProbe,
) -> Output {
    let kind = if args.get_flag("now") {
        StopKind::StopNow
    } else {
        StopKind::Stop
    };
    match stop_answer(
        service.factory_directory(),
        kind,
        probe,
        &OffsetDateTime::now_utc,
    ) {
        Ok(envelope) => envelope_output(session.json, &envelope, stop_text),
        Err(error) => failure_output(session.json, &error.to_envelope("factory stop"), None),
    }
}

#[derive(Debug, Serialize)]
pub struct ProblemDto {
    pub key: String,
    pub code: &'static str,
}

#[derive(Debug, Serialize)]
pub struct LastPollDto {
    pub code: String,
    pub at: String,
}

#[derive(Debug, Serialize)]
pub struct RepositoryDto {
    pub name: String,
    pub url: String,
    pub state: &'static str,
    pub skip: Option<&'static str>,
    pub last_poll: Option<LastPollDto>,
}

#[derive(Debug, Serialize)]
pub struct CandidateDto {
    pub repository: String,
    pub ticket: String,
    pub slug: Option<String>,
    pub title: Option<String>,
    pub priority: Option<u32>,
    pub alternative: usize,
}

#[derive(Debug, Serialize)]
pub struct WorkerDto {
    pub name: String,
    pub agent: String,
    pub holds: Option<String>,
    pub would_take: Option<CandidateDto>,
    pub idle: Option<&'static str>,
}

#[derive(Debug, Serialize)]
pub struct PausedDto {
    pub agent: String,
    pub repository: String,
    pub reason: &'static str,
}

#[derive(Debug, Serialize)]
pub struct ToldDto {
    pub subject: String,
    pub reason: String,
}

/// The data of `factory status`: what `FactoryStatus` holds, each member
/// present.
#[derive(Debug, Serialize)]
pub struct FactoryStatusDto {
    pub directory: String,
    pub set_up: bool,
    pub modes_ok: bool,
    pub running: bool,
    pub stopped_cleanly: Option<bool>,
    pub started_at: Option<String>,
    pub lock_held_elsewhere: bool,
    pub lock_invalid: bool,
    pub problems: Vec<ProblemDto>,
    pub repositories: Vec<RepositoryDto>,
    pub others: Vec<String>,
    pub workers: Vec<WorkerDto>,
    pub paused: Vec<PausedDto>,
    pub told: Vec<ToldDto>,
}

fn candidate_data(candidate: &Candidate) -> CandidateDto {
    CandidateDto {
        repository: candidate.repository.clone(),
        ticket: candidate.ticket.to_string(),
        slug: candidate.slug.clone(),
        title: candidate.title.clone(),
        priority: candidate.priority,
        alternative: candidate.alternative,
    }
}

/// `status` as the answer publishes it.
pub fn status_data(status: &FactoryStatus) -> FactoryStatusDto {
    FactoryStatusDto {
        directory: status.directory.to_string_lossy().into_owned(),
        set_up: status.set_up,
        modes_ok: status.modes_ok,
        running: status.running,
        stopped_cleanly: status.stopped_cleanly,
        started_at: status.started_at.clone(),
        lock_held_elsewhere: status.lock_held_elsewhere,
        lock_invalid: status.lock_invalid,
        problems: status
            .problems
            .iter()
            .map(|problem| ProblemDto {
                key: problem.key.clone(),
                code: problem.code.as_str(),
            })
            .collect(),
        repositories: status
            .repositories
            .iter()
            .map(|repository| RepositoryDto {
                name: repository.name.clone(),
                url: repository.url.clone(),
                state: repository.state.as_str(),
                skip: repository.skip.map(|skip| skip.as_str()),
                last_poll: repository.last_poll.as_ref().map(|(code, at)| LastPollDto {
                    code: code.clone(),
                    at: at.clone(),
                }),
            })
            .collect(),
        others: status.others.clone(),
        workers: status
            .workers
            .iter()
            .map(|worker| WorkerDto {
                name: worker.name.clone(),
                agent: worker.agent.clone(),
                holds: worker.holds.clone(),
                would_take: worker.would_take.as_ref().map(candidate_data),
                idle: worker.idle.map(|idle| idle.as_str()),
            })
            .collect(),
        paused: status
            .paused
            .iter()
            .map(|(agent, repository, reason)| PausedDto {
                agent: agent.clone(),
                repository: repository.clone(),
                reason: reason.as_str(),
            })
            .collect(),
        told: status
            .told
            .iter()
            .map(|(subject, reason)| ToldDto {
                subject: subject.clone(),
                reason: reason.clone(),
            })
            .collect(),
    }
}

fn quoted_or_null(text: Option<&str>) -> String {
    text.map_or_else(|| "null".to_owned(), quote_text)
}

/// `status` in words, one line for each fact: a word and `name=value` pairs,
/// the way an event's line is written. Text is quoted, with `"` and `\`
/// escaped and every control or hiding character as `\u{..}`; numbers,
/// booleans, and the published enumerations are bare, and none is `null`.
pub fn status_text(status: &FactoryStatus) -> Human {
    let flag = |value: Option<bool>| value.map_or_else(|| "null".to_owned(), |v| v.to_string());
    let mut out = format!(
        "factory directory={} set_up={} modes_ok={}\n",
        quote_text(&status.directory.to_string_lossy()),
        status.set_up,
        status.modes_ok
    );
    out.push_str(&format!(
        "dispatcher running={} stopped_cleanly={} started_at={} lock_held_elsewhere={} lock_invalid={}\n",
        status.running,
        flag(status.stopped_cleanly),
        quoted_or_null(status.started_at.as_deref()),
        status.lock_held_elsewhere,
        status.lock_invalid
    ));
    for problem in &status.problems {
        out.push_str(&format!(
            "problem key={} code={}\n",
            quote_text(&problem.key),
            problem.code.as_str()
        ));
    }
    for repository in &status.repositories {
        let poll = match &repository.last_poll {
            Some((code, at)) => format!(
                "last_poll_code={} last_poll_at={}",
                quote_text(code),
                quote_text(at)
            ),
            None => "last_poll=null".to_owned(),
        };
        out.push_str(&format!(
            "repository name={} url={} state={} skip={} {poll}\n",
            quote_text(&repository.name),
            quote_text(&repository.url),
            repository.state.as_str(),
            repository.skip.map_or("null", |skip| skip.as_str()),
        ));
    }
    for root in &status.others {
        out.push_str(&format!("other root={}\n", quote_text(root)));
    }
    for worker in &status.workers {
        let take = match &worker.would_take {
            Some(candidate) => format!(
                "would_take_repository={} would_take_ticket={} would_take_slug={} would_take_title={} would_take_priority={}",
                quote_text(&candidate.repository),
                quote_text(&candidate.ticket.to_string()),
                quoted_or_null(candidate.slug.as_deref()),
                quoted_or_null(candidate.title.as_deref()),
                candidate
                    .priority
                    .map_or_else(|| "null".to_owned(), |priority| priority.to_string()),
            ),
            None => "would_take=null".to_owned(),
        };
        out.push_str(&format!(
            "worker name={} agent={} holds={} idle={} {take}\n",
            quote_text(&worker.name),
            quote_text(&worker.agent),
            quoted_or_null(worker.holds.as_deref()),
            worker.idle.map_or("null", |idle| idle.as_str()),
        ));
    }
    for (agent, repository, reason) in &status.paused {
        out.push_str(&format!(
            "paused agent={} repository={} reason={}\n",
            quote_text(agent),
            quote_text(repository),
            reason.as_str()
        ));
    }
    for (subject, reason) in &status.told {
        out.push_str(&format!(
            "told subject={} reason={}\n",
            quote_text(subject),
            quote_text(reason)
        ));
    }
    let mut notes = Vec::new();
    if !status.set_up {
        notes.push("The factory is not set up. Run factory setup to set it up.".to_owned());
    }
    Human { stdout: out, notes }
}

/// `factory status`: what the factory is, from its directory, its store and
/// its data, without a lock and without polling. With no factory directory it
/// answers `ok` with nothing set up. `--watch` and `--id` arrive with Cycle
/// 06b.
pub fn factory_status(
    service: &RepositoryService,
    session: &Session,
    args: &ArgMatches,
    lock: Option<&Path>,
    probe: &dyn ProcessProbe,
) -> Output {
    for flag in ["--watch", "--id"] {
        let given = match flag {
            "--watch" => args.get_flag("watch"),
            _ => args.contains_id("id"),
        };
        if given {
            return unavailable(
                session,
                "factory status",
                format!("factory status {flag} arrives with Cycle 06b."),
            );
        }
    }
    let Some(directory) = service.factory_directory() else {
        return failure_output(
            session.json,
            &ReadError::new(ResultCode::InvalidPath).to_envelope("factory status"),
            None,
        );
    };
    // The harnesses this machine can run, from `factory.toml` as it reads
    // (K-12): a file with problems gives none, and its problems are the
    // status's own.
    let harnesses = read_factory_config(directory).ok().and_then(|config| {
        let absolute = std::path::absolute(directory).unwrap_or_else(|_| directory.to_owned());
        runnable_set(
            &config,
            &absolute,
            service.data_directory(),
            machine_home().as_deref(),
            &machine_path(),
        )
    });
    let status = status_with_harnesses(directory, lock, probe, harnesses.as_ref());
    let envelope = Envelope::read_success("factory status", Scope::default(), status_data(&status));
    envelope_output(session.json, &envelope, |_| status_text(&status))
}

/// What `factory check` takes of the machine, so that its unit tests give it
/// their own: the dispatcher's `PATH` and environment, the operator's home,
/// the program that is run as the worker's stages, and the check itself.
pub struct CheckEnvironment<'a> {
    pub path: OsString,
    pub passed: Vec<(OsString, OsString)>,
    /// `None` when the home cannot be determined.
    pub home: Option<PathBuf>,
    pub program: PathBuf,
    /// Asks the Nix daemon whether the operator is trusted, given
    /// `nix_daemon` and `PATH`; asked only when `nix_daemon` is true and the
    /// tools are found, so that no wait comes before a check that is skipped.
    pub nix: &'a mut dyn FnMut(bool, &OsStr) -> NixTrust,
    /// Runs the checks.
    pub run: &'a mut dyn FnMut(&CheckInput) -> CheckReport,
}

/// The data of `factory check`.
#[derive(Debug, Serialize)]
pub struct FactoryCheckDto {
    pub ready: bool,
    pub checks: Vec<CheckDto>,
}

#[derive(Debug, Serialize)]
pub struct CheckDto {
    pub name: &'static str,
    pub state: &'static str,
    pub reason: String,
}

pub fn check_data(report: &CheckReport) -> FactoryCheckDto {
    FactoryCheckDto {
        ready: report.ready,
        checks: report
            .checks
            .iter()
            .map(|check| CheckDto {
                name: check.name,
                state: check.state.as_str(),
                reason: check.reason.clone(),
            })
            .collect(),
    }
}

/// One line per check: its name, its state and why.
pub fn check_text(data: &FactoryCheckDto) -> Human {
    Human {
        stdout: data
            .checks
            .iter()
            .map(|check| format!("{:<14} {:<8} {}\n", check.name, check.state, check.reason))
            .collect(),
        notes: Vec::new(),
    }
}

/// `factory check`, past the platform check: the factory directory and
/// `factory.toml` (a missing file is the defaults), the Nix trust, the
/// `sandbox_paths`, and the checks. Each refusal is the ordinary envelope with
/// `factory run`'s data. Nothing is created under the factory directory.
fn answer_check(
    service: &RepositoryService,
    session: &Session,
    environment: &mut CheckEnvironment<'_>,
) -> Output {
    let command = "factory check";
    let json = session.json;
    let refuse = |code: ResultCode, problems: &[ConfigProblem]| {
        refusal_with_data(command, json, code, None, None, problems)
    };
    let (Some(directory), Some(home)) = (service.factory_directory(), environment.home.clone())
    else {
        return refuse(ResultCode::InvalidPath, &[]);
    };
    let config = match read_factory_config(directory) {
        Ok(config) => config,
        Err(problems)
            if matches!(
                problems.as_slice(),
                [ConfigProblem {
                    code: ConfigProblemCode::MissingFile,
                    ..
                }]
            ) =>
        {
            FactoryConfig::without_file()
        }
        Err(problems) => return refuse(ResultCode::InvalidConfiguration, &problems),
    };
    let directory = std::path::absolute(directory).unwrap_or_else(|_| directory.to_owned());
    let nix = if config.nix_daemon && tools_found(&environment.path) {
        (environment.nix)(config.nix_daemon, &environment.path)
    } else {
        NixTrust::NoDaemon
    };
    let roots = RefusedRoots {
        factory_directory: directory.clone(),
        home: home.clone(),
        data_directory: Some(service.data_directory().to_owned()),
    };
    let input = CheckInput {
        directory,
        path: environment.path.clone(),
        program: WorkerProgram::production(environment.program.clone()),
        nix_daemon: config.nix_daemon,
        nix,
        sandbox_paths: config.sandbox_paths.clone(),
        allowed: refuse_sandbox_paths(&config, &roots).ok(),
        home,
        data_directory: Some(service.data_directory().to_owned()),
        passed: environment.passed.clone(),
        limit: Duration::from_secs(60),
        inbound_millis: INBOUND_MILLIS,
    };
    let report = (environment.run)(&input);
    let envelope = Envelope::read_success(command, Scope::default(), check_data(&report));
    envelope_output(json, &envelope, check_text)
}

/// `factory check`: starts a scratch worker's sandboxes on this machine and
/// reports, check by check, whether the sandbox hides the host and whether the
/// Nix daemon is trusted. A read: it answers `ok` with its findings as data,
/// and creates nothing. Linux only.
pub fn factory_check(service: &RepositoryService, session: &Session) -> Output {
    if !cfg!(target_os = "linux") {
        return refusal_with_data(
            "factory check",
            session.json,
            ResultCode::PlatformUnsupported,
            None,
            None,
            &[],
        );
    }
    let Ok(program) = std::env::current_exe() else {
        return refusal_with_data(
            "factory check",
            session.json,
            ResultCode::InternalError,
            None,
            None,
            &[],
        );
    };
    let mut nix = |nix_daemon: bool, path: &OsStr| {
        nix_trust(
            nix_daemon,
            Path::new(NIX_DAEMON_SOCKET),
            path,
            &mut std::thread::sleep,
            &SystemClock,
        )
    };
    let mut run = |input: &CheckInput| check(input, &mut std::thread::sleep, &SystemClock);
    answer_check(
        service,
        session,
        &mut CheckEnvironment {
            path: std::env::var_os("PATH").unwrap_or_default(),
            passed: std::env::vars_os().collect(),
            home: directories::BaseDirs::new().map(|dirs| dirs.home_dir().to_owned()),
            program,
            nix: &mut nix,
            run: &mut run,
        },
    )
}

#[cfg(test)]
#[path = "dispatcher_tests.rs"]
mod tests;
