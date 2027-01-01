//! The factory's dispatcher verbs (Wave 07 Cycle 06, design Part H):
//! `factory setup`, `factory run`, `factory stop`, `factory status` and, from
//! Cycle 06c, `factory clear` and, from Cycle 07b, `factory follow`.
//!
//! `factory stop`, `factory status` and `factory clear` are catalogued as
//! reads, as `factory approve` is. `status` writes nothing; `stop` and `clear`
//! each write one request row to the factory's store (`clear` migrating the
//! store when it writes), which the running dispatcher carries out at a later
//! tick. None creates the factory directory's store, `store.sqlite3`: it is
//! opened only when its file exists (K-1). Each handler takes what the
//! machine supplies as a parameter, the lock path (`status`) and the process
//! probe (`status`, `stop` and `clear`), so the unit tests give them temporary
//! paths and a fake probe and no CLI row reaches the machine's lock (R-15).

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
use manyhands::factory::{
    CheckState, HarnessSpec, Interrupt, LoginRefusal, LoginSettings, NixSetting, SandboxHost,
    SandboxSettings, SignedIn, Tools, check_directory_itself, keep, login_kind, make_directory,
    sign_in,
};
use manyhands::{
    canonical::ItemId,
    factory::{
        AbandonRefusal, Candidate, CheckInput, CheckReport, ClearListing, ClearRefusal,
        CloseAbandoned, ConfigProblem, ConfigProblemCode, Consent as SetupConsent, ConsentRequest,
        Dispatcher, DispatcherOptions, Event, FOLLOW_IDLE, FactoryConfig, FactoryLock,
        FactoryStatus, FactoryStore, FollowEnd, FollowFault, FollowSession, HarnessCheck,
        HarnessCheckInput, HarnessJudge, INBOUND_MILLIS, LOCK_PATH, LockError, MarkStatus,
        NIX_DAEMON_SOCKET, NixTrust, Part, PromptGate, RefusedRoots, ServicePolls, ServiceSteps,
        SetupCheck, SetupFacts, SetupOptions, SetupReport, SetupStop, StopKind, StopReason,
        TicketDetail, Until, Unused, WorkerHost, WorkerProgram, a_harness_is_usable, abandon_close,
        check, check_directory, choose_run, follow, gather_setup_facts, machine_harness_checks,
        nix_trust, quote_text, read_factory_config, refuse_home_sources, refuse_sandbox_paths,
        request_clear, runnable_harnesses, running, setup, setup_checks, setup_ready, status_of,
        tools_found,
    },
    repository::{
        CancellationToken, ProcessProbe, REGISTRY_FILE, ReadError, RepositoryService, SystemClock,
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
    manyhands::repository::keys::user_home()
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
    Some(runnable_harnesses(
        config,
        &allowed,
        path,
        &directory.join("logins"),
        &|harness| refuse_home_sources(harness, &roots).is_ok(),
    ))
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
        operator_home: home.to_owned(),
        home_sources: config
            .harnesses
            .iter()
            .filter_map(|harness| {
                let sources = refuse_home_sources(harness, &roots).ok()?;
                Some((harness.name.clone(), sources))
            })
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

/// When the dispatcher stops besides a stop request, an interrupt and a
/// failure: after one run that reached the host for `--once`, when nothing is
/// left to do for `--until-idle`, and only for a cause otherwise (K-12).
fn until_of(once: bool, until_idle: bool) -> Until {
    if once {
        Until::OneRun
    } else if until_idle {
        Until::Idle
    } else {
        Until::Stopped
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
    let Some(directory) = service.factory_directory() else {
        return run_plain(json, ResultCode::InvalidPath);
    };
    let config = match run_directory(directory, json) {
        Ok(config) => config,
        Err(output) => return output,
    };
    // The JSON form keeps stderr empty (its contract): the warning is for the
    // human form.
    for entry in config
        .repositories
        .iter()
        .filter(|entry| entry.path_defaulted && !json)
    {
        eprintln!(
            "warning: repository {} has no `path` in factory.toml; working in the current directory {}",
            entry.name,
            entry.clone_path(directory).display()
        );
    }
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
    dispatcher = dispatcher.until(until_of(once, until_idle));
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

/// `factory run [--dry-run | --once | --until-idle]`: runs the dispatcher in
/// the foreground and writes one event per line on standard output until it is
/// stopped, after one run that reached the host for `--once`, or when nothing
/// is left to do for `--until-idle` ([`until_of`]). Before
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
/// its store. It reads whether one runs and nothing else. `--now` also ends the
/// runs in progress, each with a grace of 60 seconds (K-9).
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
    pub clone_change: Option<String>,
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
    pub recipient: String,
    pub reason: String,
}

#[derive(Debug, Serialize)]
pub struct StatusRunDto {
    pub run: i64,
    pub repository: String,
    pub ticket: String,
    pub worker: String,
    pub agent: String,
    pub kind: &'static str,
    pub step: &'static str,
    pub began_at: String,
    pub elapsed_seconds: i64,
    pub counted_runs: u32,
    pub last_result: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct MarkDto {
    pub run: i64,
    pub reason: String,
}

#[derive(Debug, Serialize)]
pub struct StatusTicketDto {
    pub repository: String,
    pub ticket: String,
    pub flagged: Option<MarkDto>,
    pub parked: Option<MarkDto>,
    pub stuck: Option<MarkDto>,
    pub counted_runs: u32,
    pub last_result: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct BackoffDto {
    pub worker: String,
    pub reason: String,
    pub until: String,
}

#[derive(Debug, Serialize)]
pub struct StatusClearDto {
    pub request: i64,
    pub ticket: String,
    pub requested_at: String,
}

#[derive(Debug, Serialize)]
pub struct FlagSubjectDto {
    pub kind: String,
    pub value: String,
}

#[derive(Debug, Serialize)]
pub struct FlagDto {
    pub run: i64,
    pub rule: String,
    pub reason: String,
    pub subject: Option<FlagSubjectDto>,
}

#[derive(Debug, Serialize)]
pub struct ParkDto {
    pub run: i64,
    pub reason: String,
    pub path: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct CountsDto {
    pub runs: u32,
    pub no_commit_in_a_row: u32,
    pub counted_after: i64,
    pub last_result: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct RunDetailDto {
    pub run: i64,
    pub kind: &'static str,
    pub agent: String,
    pub worker: String,
    pub step: &'static str,
    pub ended: Option<String>,
    pub outcome: Option<String>,
    pub action: Option<String>,
    pub result: Option<String>,
    pub reason: Option<String>,
    pub began_at: String,
    pub ended_at: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct TicketDetailDto {
    pub repositories: Vec<String>,
    pub holder: Option<String>,
    pub flag: Option<FlagDto>,
    pub park: Option<ParkDto>,
    pub stuck: Option<MarkDto>,
    pub counts: CountsDto,
    pub runs: Vec<RunDetailDto>,
}

/// The data of `factory status`: what `FactoryStatus` holds, each member
/// present.
#[derive(Debug, Serialize)]
pub struct FactoryStatusDto {
    pub directory: String,
    pub set_up: bool,
    pub modes_ok: bool,
    pub running: bool,
    pub harnesses_judged_by: Option<&'static str>,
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
    pub runs: Vec<StatusRunDto>,
    pub tickets: Vec<StatusTicketDto>,
    pub backoffs: Vec<BackoffDto>,
    pub clears: Vec<StatusClearDto>,
    /// The detail `--id` asks for; null without it.
    pub ticket: Option<TicketDetailDto>,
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
        harnesses_judged_by: status.harnesses_judged_by.map(HarnessJudge::as_str),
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
                clone_change: repository.clone_change.clone(),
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
            .told_to
            .iter()
            .map(|(subject, recipient, reason)| ToldDto {
                subject: subject.clone(),
                recipient: recipient.clone(),
                reason: reason.clone(),
            })
            .collect(),
        runs: status
            .runs
            .iter()
            .map(|run| StatusRunDto {
                run: run.run,
                repository: run.repository.clone(),
                ticket: run.ticket.clone(),
                worker: run.worker.clone(),
                agent: run.agent.clone(),
                kind: run.kind.as_str(),
                step: run.step.as_str(),
                began_at: run.began_at.clone(),
                elapsed_seconds: run.elapsed_seconds,
                counted_runs: run.counted_runs,
                last_result: run.last_result.clone(),
            })
            .collect(),
        tickets: status
            .tickets
            .iter()
            .map(|ticket| StatusTicketDto {
                repository: ticket.repository.clone(),
                ticket: ticket.ticket.clone(),
                flagged: ticket.flagged.as_ref().map(mark_data),
                parked: ticket.parked.as_ref().map(mark_data),
                stuck: ticket.stuck.as_ref().map(mark_data),
                counted_runs: ticket.counted_runs,
                last_result: ticket.last_result.clone(),
            })
            .collect(),
        backoffs: status
            .backoffs
            .iter()
            .map(|backoff| BackoffDto {
                worker: backoff.worker.clone(),
                reason: backoff.reason.clone(),
                until: backoff.until.clone(),
            })
            .collect(),
        clears: status
            .clears
            .iter()
            .map(|clear| StatusClearDto {
                request: clear.request,
                ticket: clear.ticket.clone(),
                requested_at: clear.requested_at.clone(),
            })
            .collect(),
        ticket: status.ticket.as_ref().map(detail_data),
    }
}

fn mark_data(mark: &MarkStatus) -> MarkDto {
    MarkDto {
        run: mark.run,
        reason: mark.reason.clone(),
    }
}

/// A ticket's detail as the answer publishes it.
fn detail_data(detail: &TicketDetail) -> TicketDetailDto {
    TicketDetailDto {
        repositories: detail.repositories.clone(),
        holder: detail.holder.clone(),
        flag: detail.flag.as_ref().map(|flag| FlagDto {
            run: flag.run,
            rule: flag.rule.clone(),
            reason: flag.reason.clone(),
            subject: flag.subject.as_ref().map(|subject| FlagSubjectDto {
                kind: subject.kind.clone(),
                value: subject.value.clone(),
            }),
        }),
        park: detail.park.as_ref().map(|park| ParkDto {
            run: park.run,
            reason: park.reason.clone(),
            path: park.path.clone(),
        }),
        stuck: detail.stuck.as_ref().map(|stuck| MarkDto {
            run: stuck.run,
            reason: stuck.reason.clone(),
        }),
        counts: CountsDto {
            runs: detail.counts.runs,
            no_commit_in_a_row: detail.counts.no_commit_in_a_row,
            counted_after: detail.counts.counted_after,
            last_result: detail.counts.last_result.clone(),
        },
        runs: detail
            .runs
            .iter()
            .map(|run| RunDetailDto {
                run: run.run,
                kind: run.kind.as_str(),
                agent: run.agent.clone(),
                worker: run.worker.clone(),
                step: run.step.as_str(),
                ended: run.ended.clone(),
                outcome: run.outcome.clone(),
                action: run.action.clone(),
                result: run.result.clone(),
                reason: run.reason.clone(),
                began_at: run.began_at.clone(),
                ended_at: run.ended_at.clone(),
            })
            .collect(),
    }
}

fn quoted_or_null(text: Option<&str>) -> String {
    text.map_or_else(|| "null".to_owned(), quote_text)
}

/// A mark in words: `<name>=null`, or `<name>_run=<run> <name>_reason=<reason>`.
fn mark_text(name: &str, mark: Option<&MarkStatus>) -> String {
    mark.map_or_else(
        || format!("{name}=null"),
        |mark| {
            format!(
                "{name}_run={} {name}_reason={}",
                mark.run,
                quote_text(&mark.reason)
            )
        },
    )
}

/// A ticket's detail as the lines of a `detail` block.
fn detail_text(detail: &TicketDetail) -> String {
    let mut out = format!(
        "detail holder={} runs={} no_commit_in_a_row={} counted_after={} last_result={}\n",
        quoted_or_null(detail.holder.as_deref()),
        detail.counts.runs,
        detail.counts.no_commit_in_a_row,
        detail.counts.counted_after,
        quoted_or_null(detail.counts.last_result.as_deref()),
    );
    for repository in &detail.repositories {
        out.push_str(&format!(
            "detail_repository name={}\n",
            quote_text(repository)
        ));
    }
    if let Some(flag) = &detail.flag {
        let subject = flag.subject.as_ref().map_or_else(
            || "subject=null".to_owned(),
            |subject| {
                format!(
                    "subject_kind={} subject={}",
                    quote_text(&subject.kind),
                    quote_text(&subject.value)
                )
            },
        );
        out.push_str(&format!(
            "detail_flag run={} rule={} reason={} {subject}\n",
            flag.run,
            quote_text(&flag.rule),
            quote_text(&flag.reason),
        ));
    }
    if let Some(park) = &detail.park {
        out.push_str(&format!(
            "detail_park run={} reason={} path={}\n",
            park.run,
            quote_text(&park.reason),
            quoted_or_null(park.path.as_deref()),
        ));
    }
    if let Some(stuck) = &detail.stuck {
        out.push_str(&format!(
            "detail_stuck run={} reason={}\n",
            stuck.run,
            quote_text(&stuck.reason)
        ));
    }
    for run in &detail.runs {
        out.push_str(&format!(
            "detail_run run={} kind={} agent={} worker={} step={} ended={} outcome={} action={} result={} reason={} began_at={} ended_at={}\n",
            run.run,
            run.kind.as_str(),
            quote_text(&run.agent),
            quote_text(&run.worker),
            run.step.as_str(),
            quoted_or_null(run.ended.as_deref()),
            quoted_or_null(run.outcome.as_deref()),
            quoted_or_null(run.action.as_deref()),
            quoted_or_null(run.result.as_deref()),
            quoted_or_null(run.reason.as_deref()),
            quote_text(&run.began_at),
            quoted_or_null(run.ended_at.as_deref()),
        ));
    }
    out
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
        "dispatcher running={} harnesses_judged_by={} stopped_cleanly={} started_at={} lock_held_elsewhere={} lock_invalid={}\n",
        status.running,
        status
            .harnesses_judged_by
            .map_or_else(|| "null".to_owned(), |judge| judge.as_str().to_owned()),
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
            "repository name={} url={} state={} skip={} clone_change={} {poll}\n",
            quote_text(&repository.name),
            quote_text(&repository.url),
            repository.state.as_str(),
            repository.skip.map_or("null", |skip| skip.as_str()),
            quoted_or_null(repository.clone_change.as_deref()),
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
    for (subject, recipient, reason) in &status.told_to {
        out.push_str(&format!(
            "told subject={} recipient={} reason={}\n",
            quote_text(subject),
            quote_text(recipient),
            quote_text(reason)
        ));
    }
    for run in &status.runs {
        out.push_str(&format!(
            "run run={} repository={} ticket={} worker={} agent={} kind={} step={} began_at={} elapsed_seconds={} counted_runs={} last_result={}\n",
            run.run,
            quote_text(&run.repository),
            quote_text(&run.ticket),
            quote_text(&run.worker),
            quote_text(&run.agent),
            run.kind.as_str(),
            run.step.as_str(),
            quote_text(&run.began_at),
            run.elapsed_seconds,
            run.counted_runs,
            quoted_or_null(run.last_result.as_deref()),
        ));
    }
    for ticket in &status.tickets {
        out.push_str(&format!(
            "ticket repository={} ticket={} {} {} {} counted_runs={} last_result={}\n",
            quote_text(&ticket.repository),
            quote_text(&ticket.ticket),
            mark_text("flagged", ticket.flagged.as_ref()),
            mark_text("parked", ticket.parked.as_ref()),
            mark_text("stuck", ticket.stuck.as_ref()),
            ticket.counted_runs,
            quoted_or_null(ticket.last_result.as_deref()),
        ));
    }
    for backoff in &status.backoffs {
        out.push_str(&format!(
            "backoff worker={} reason={} until={}\n",
            quote_text(&backoff.worker),
            quote_text(&backoff.reason),
            quote_text(&backoff.until)
        ));
    }
    for clear in &status.clears {
        out.push_str(&format!(
            "clear request={} ticket={} requested_at={}\n",
            clear.request,
            quote_text(&clear.ticket),
            quote_text(&clear.requested_at)
        ));
    }
    if let Some(detail) = &status.ticket {
        out.push_str(&detail_text(detail));
    }
    let mut notes = Vec::new();
    if !status.set_up {
        notes.push("The factory is not set up. Run factory setup to set it up.".to_owned());
    }
    Human { stdout: out, notes }
}

/// The harnesses this machine can run, from `factory.toml` as it reads at
/// `directory` (K-12): a file with problems gives none, and its problems are
/// the status's own.
fn status_harnesses(service: &RepositoryService, directory: &Path) -> Option<BTreeSet<String>> {
    read_factory_config(directory).ok().and_then(|config| {
        let absolute = std::path::absolute(directory).unwrap_or_else(|_| directory.to_owned());
        runnable_set(
            &config,
            &absolute,
            service.data_directory(),
            machine_home().as_deref(),
            &machine_path(),
        )
    })
}

/// One reading of `factory status` at `now`: what the factory is, from its
/// directory, its store and its data, without a lock and without polling.
/// With no factory directory to read it answers `invalid_path`; with `--id` it
/// answers the ticket's detail, or `item_not_found` when the store holds
/// nothing of the ticket (K-11, R-26).
fn status_reading(
    service: &RepositoryService,
    json: bool,
    args: &ArgMatches,
    lock: Option<&Path>,
    probe: &dyn ProcessProbe,
    now: OffsetDateTime,
    harnesses: Option<&BTreeSet<String>>,
) -> Output {
    let command = "factory status";
    let ticket = match args.get_one::<String>("id") {
        Some(id) => match id.parse::<ItemId>() {
            Ok(ticket) => Some(ticket),
            Err(_) => {
                return failure_output(json, &ReadError::invalid_id().to_envelope(command), None);
            }
        },
        None => None,
    };
    let scope = || Scope {
        item_id: ticket.as_ref().map(ToString::to_string),
        ..Scope::default()
    };
    let Some(directory) = service.factory_directory() else {
        return failure_output(
            json,
            &ReadError::new(ResultCode::InvalidPath)
                .with_scope(scope())
                .to_envelope(command),
            None,
        );
    };
    let status = status_of(directory, lock, probe, ticket.as_ref(), now, harnesses);
    if ticket.is_some() && status.ticket.is_none() {
        return failure_output(
            json,
            &ReadError::new(ResultCode::ItemNotFound)
                .with_scope(scope())
                .to_envelope(command),
            None,
        );
    }
    let envelope = Envelope::read_success(command, scope(), status_data(&status));
    envelope_output(json, &envelope, |_| status_text(&status))
}

/// What a watch is given besides what it reads: where it prints, how it
/// waits and whether Ctrl-C was pressed.
pub struct WatchEnvironment<'a> {
    pub out: &'a mut dyn Write,
    pub sleep: &'a mut dyn FnMut(Duration),
    pub interrupted: &'a dyn Fn() -> bool,
}

/// How long `--watch` waits between readings (K-11).
const WATCH_INTERVAL: Duration = Duration::from_secs(1);

/// `rendered` with the number after each `elapsed_seconds` left out, so that
/// two readings that differ in nothing else compare equal (R-27).
fn without_elapsed(rendered: &[u8], json: bool) -> String {
    let text = String::from_utf8_lossy(rendered);
    let key = if json {
        "\"elapsed_seconds\":"
    } else {
        "elapsed_seconds="
    };
    let mut kept = String::with_capacity(text.len());
    let mut rest: &str = &text;
    while let Some(at) = rest.find(key) {
        let (before, after) = rest.split_at(at + key.len());
        kept.push_str(before);
        rest = after.trim_start_matches(|c: char| c.is_ascii_digit() || c == '-');
    }
    kept.push_str(rest);
    kept
}

/// `--watch`: prints the first reading, then reads again every second and
/// prints each reading whose rendering, without its elapsed seconds, differs
/// from the last one printed, until Ctrl-C, which ends it with `ok`. A reading
/// that is not `ok` is printed and ends the watch with its code: what it
/// says on standard error is the watch's own answer. A reading that cannot be
/// printed ends it as an internal error (K-11, R-27).
fn watch(
    read: &mut dyn FnMut() -> Output,
    sleep: &mut dyn FnMut(Duration),
    interrupted: &dyn Fn() -> bool,
    out: &mut dyn Write,
    json: bool,
) -> Output {
    let ended = |status: i32, stderr: Vec<u8>| Output {
        stdout: Vec::new(),
        stderr,
        status,
    };
    let print = |out: &mut dyn Write, text: &[u8]| out.write_all(text).and_then(|()| out.flush());
    let mut last: Option<String> = None;
    loop {
        let reading = read();
        if reading.status != 0 {
            let status = if print(out, &reading.stdout).is_ok() {
                reading.status
            } else {
                render::exit_status(ResultCode::InternalError.failure_class())
            };
            return ended(status, reading.stderr);
        }
        let shown = without_elapsed(&reading.stdout, json);
        if last.as_ref() != Some(&shown) {
            if print(out, &reading.stdout).is_err() {
                let status = render::exit_status(ResultCode::InternalError.failure_class());
                return ended(status, Vec::new());
            }
            last = Some(shown);
        }
        if interrupted() {
            return ended(0, Vec::new());
        }
        sleep(WATCH_INTERVAL);
        if interrupted() {
            return ended(0, Vec::new());
        }
    }
}

/// `factory status --watch` over `environment`: the readings are the
/// handler's own, each at the time `now` gives.
fn answer_watch(
    service: &RepositoryService,
    json: bool,
    args: &ArgMatches,
    lock: Option<&Path>,
    probe: &dyn ProcessProbe,
    now: &dyn Fn() -> OffsetDateTime,
    environment: &mut WatchEnvironment<'_>,
) -> Output {
    let WatchEnvironment {
        out,
        sleep,
        interrupted,
    } = environment;
    // The harnesses are read once for the whole watch, not at each reading.
    let harnesses = service
        .factory_directory()
        .and_then(|directory| status_harnesses(service, directory));
    watch(
        &mut || status_reading(service, json, args, lock, probe, now(), harnesses.as_ref()),
        &mut **sleep,
        &**interrupted,
        &mut **out,
        json,
    )
}

/// `factory status [--id <ticket>] [--watch]`: what the factory is, from its
/// directory, its store and its data, without a lock and without polling, and
/// writing nothing. `--id` adds one ticket's detail; `--watch` prints the
/// status again each time it changes, apart from its elapsed seconds, until
/// Ctrl-C (K-11).
pub fn factory_status(
    service: &RepositoryService,
    session: &Session,
    args: &ArgMatches,
    lock: Option<&Path>,
    probe: &dyn ProcessProbe,
) -> Output {
    if !args.get_flag("watch") {
        let harnesses = service
            .factory_directory()
            .and_then(|directory| status_harnesses(service, directory));
        return status_reading(
            service,
            session.json,
            args,
            lock,
            probe,
            OffsetDateTime::now_utc(),
            harnesses.as_ref(),
        );
    }
    interrupt::reset();
    let stdout = io::stdout();
    let mut out = stdout.lock();
    let mut sleep = std::thread::sleep;
    interrupt::during(|token| {
        answer_watch(
            service,
            session.json,
            args,
            lock,
            probe,
            &OffsetDateTime::now_utc,
            &mut WatchEnvironment {
                out: &mut out,
                sleep: &mut sleep,
                interrupted: &|| token.is_cancelled(),
            },
        )
    })
}

/// One part `factory clear` listed, with the run it belongs to.
#[derive(Debug, Serialize)]
pub struct ClearDto {
    pub part: &'static str,
    pub run: i64,
}

/// What `factory clear` listed in one repository.
#[derive(Debug, Serialize)]
pub struct ClearRepositoryDto {
    pub repository: String,
    pub clears: Vec<ClearDto>,
}

/// The data of `factory clear`.
#[derive(Debug, Serialize)]
pub struct FactoryClearDto {
    pub ticket: String,
    pub repositories: Vec<ClearRepositoryDto>,
    /// The request this answer wrote; none when it wrote none.
    pub request: Option<i64>,
    /// A dispatcher is running by the store's record and its process.
    pub dispatcher_running: bool,
}

fn clear_data(
    ticket: &ItemId,
    listing: &ClearListing,
    request: Option<i64>,
    dispatcher_running: bool,
) -> FactoryClearDto {
    FactoryClearDto {
        ticket: ticket.to_string(),
        repositories: listing
            .repositories
            .iter()
            .map(|listed| ClearRepositoryDto {
                repository: listed.repository.as_str().to_owned(),
                clears: listed
                    .clears
                    .iter()
                    .map(|(part, run)| ClearDto {
                        part: part.as_str(),
                        run: *run,
                    })
                    .collect(),
            })
            .collect(),
        request,
        dispatcher_running,
    }
}

/// The answer of `factory clear` for the factory at `directory`: `ok` with the
/// request it recorded, `already_applied` with nothing to clear, or
/// `item_not_found` when the store holds nothing of the ticket (K-10, R-21).
fn clear_answer(
    directory: Option<&Path>,
    id: &str,
    probe: &dyn ProcessProbe,
    now: &dyn Fn() -> OffsetDateTime,
) -> Result<Envelope<FactoryClearDto>, ReadError> {
    let ticket: ItemId = id.parse().map_err(|_| ReadError::invalid_id())?;
    let scope = || Scope {
        item_id: Some(ticket.to_string()),
        ..Scope::default()
    };
    let directory =
        directory.ok_or_else(|| ReadError::new(ResultCode::InvalidPath).with_scope(scope()))?;
    match request_clear(directory, &ticket, now(), probe) {
        Ok(requested) => Ok(Envelope::read_success(
            "factory clear",
            scope(),
            clear_data(
                &ticket,
                &requested.listing,
                Some(requested.request),
                requested.dispatcher_running,
            ),
        )),
        Err(ClearRefusal::AlreadyApplied {
            listing,
            dispatcher_running,
        }) => Ok(Envelope::read_answer(
            "factory clear",
            scope(),
            ResultCode::AlreadyApplied,
            clear_data(&ticket, &listing, None, dispatcher_running),
        )),
        Err(ClearRefusal::ItemNotFound) => {
            Err(ReadError::new(ResultCode::ItemNotFound).with_scope(scope()))
        }
        Err(ClearRefusal::Failed(_)) => {
            Err(ReadError::new(ResultCode::InternalError).with_scope(scope()))
        }
    }
}

/// `factory clear` in words: one line for the request and one for each part,
/// written as `factory status` writes its facts.
fn clear_text(data: &FactoryClearDto) -> Human {
    let request = data
        .request
        .map_or_else(|| "null".to_owned(), |request| request.to_string());
    let mut out = format!(
        "clear ticket={} request={request} dispatcher_running={}\n",
        quote_text(&data.ticket),
        data.dispatcher_running
    );
    let mut notes = Vec::new();
    for repository in &data.repositories {
        for clear in &repository.clears {
            out.push_str(&format!(
                "part repository={} part={} run={}\n",
                quote_text(&repository.repository),
                clear.part,
                clear.run
            ));
        }
    }
    if data.request.is_none() {
        notes.push("Nothing of this ticket can be cleared.".to_owned());
    } else if !data.dispatcher_running {
        notes.push(
            "No dispatcher is running: the request waits for the next factory run.".to_owned(),
        );
    }
    Human { stdout: out, notes }
}

/// `factory clear --id <ticket>`: lists what can be cleared of the ticket in
/// the factory's store, with the run each part belongs to, and records a
/// request for the running dispatcher to carry out (Cycle 06c, K-10). It takes
/// no lock and reads no key; the store is the only thing it writes.
pub fn factory_clear(
    service: &RepositoryService,
    session: &Session,
    args: &ArgMatches,
    probe: &dyn ProcessProbe,
) -> Output {
    let Some(id) = args.get_one::<String>("id") else {
        return failure_output(session.json, &internal().to_envelope("factory clear"), None);
    };
    match clear_answer(
        service.factory_directory(),
        id,
        probe,
        &OffsetDateTime::now_utc,
    ) {
        Ok(envelope) => envelope_output(session.json, &envelope, clear_text),
        Err(error) => failure_output(session.json, &error.to_envelope("factory clear"), None),
    }
}

/// The data of `factory abandon-close`.
#[derive(Debug, Serialize)]
pub struct FactoryAbandonCloseDto {
    pub ticket: String,
    /// The repository's URL as the store keeps it; null when none was found.
    pub repository: Option<String>,
    /// The run whose close stopped.
    pub run: Option<i64>,
    /// The closure operation the close left unfinished.
    pub operation_id: Option<String>,
    /// The step that operation was left at.
    pub step: Option<String>,
    /// The ticket's branch was put back (or would be) to its published tip.
    pub context_reset: bool,
    /// The clone's primary was put back (or would be) to its published tip.
    pub primary_reset: bool,
    /// The close was stopped only at its cleanup, its primary published: the
    /// ticket is closed on the published primary, and nothing was put back.
    pub cleanup_only: bool,
    /// The commits on the published ticket branch, as the clone last saw it,
    /// that the primary does not hold. Nothing deletes them.
    pub kept_commits: Vec<FactoryKeptCommitDto>,
    /// Whether this answer ended the close: false for a preview.
    pub applied: bool,
}

/// A commit on the published ticket branch that the primary does not hold.
#[derive(Debug, Serialize)]
pub struct FactoryKeptCommitDto {
    pub oid: String,
    pub summary: String,
}

fn abandoned_data(ticket: &ItemId, abandoned: Option<&CloseAbandoned>) -> FactoryAbandonCloseDto {
    FactoryAbandonCloseDto {
        ticket: ticket.to_string(),
        repository: abandoned.map(|done| done.repository.as_str().to_owned()),
        run: abandoned.map(|done| done.run),
        operation_id: abandoned.map(|done| done.operation.clone()),
        step: abandoned.map(|done| done.step.to_owned()),
        context_reset: abandoned.is_some_and(|done| done.context_reset),
        primary_reset: abandoned.is_some_and(|done| done.primary_reset),
        cleanup_only: abandoned.is_some_and(|done| done.cleanup_only),
        kept_commits: abandoned
            .map(|done| {
                done.kept
                    .iter()
                    .map(|kept| FactoryKeptCommitDto {
                        oid: kept.oid.to_string(),
                        summary: kept.summary.clone(),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        applied: abandoned.is_some_and(|done| done.applied),
    }
}

/// The answer of `factory abandon-close` for the factory at `directory`: `ok`
/// with what it ended, or would end without `confirm`; `already_applied` when
/// the close is not left unfinished, or reached the published primary;
/// `item_not_found`; `factory_running`; `external_change` when the clone holds
/// what the close did not add; `busy`.
fn abandon_close_answer(
    directory: Option<&Path>,
    lock: Option<&Path>,
    id: &str,
    confirm: bool,
    probe: &dyn ProcessProbe,
) -> Result<Envelope<FactoryAbandonCloseDto>, ReadError> {
    let command = "factory abandon-close";
    let ticket: ItemId = id.parse().map_err(|_| ReadError::invalid_id())?;
    let scope = || Scope {
        item_id: Some(ticket.to_string()),
        ..Scope::default()
    };
    let directory =
        directory.ok_or_else(|| ReadError::new(ResultCode::InvalidPath).with_scope(scope()))?;
    let data = directory.join("data");
    if !data.join(REGISTRY_FILE).is_file() {
        return Err(ReadError::new(ResultCode::ItemNotFound).with_scope(scope()));
    }
    let own = RepositoryService::open_at(&data)
        .map_err(|error| ReadError::from(error).with_scope(scope()))?;
    let refused = |code| Err(ReadError::new(code).with_scope(scope()));
    match abandon_close(directory, lock, &own, &ticket, confirm, probe) {
        Ok(abandoned) => Ok(Envelope::read_success(
            command,
            scope(),
            abandoned_data(&ticket, Some(&abandoned)),
        )),
        Err(AbandonRefusal::NothingToAbandon | AbandonRefusal::Published) => {
            Ok(Envelope::read_answer(
                command,
                scope(),
                ResultCode::AlreadyApplied,
                abandoned_data(&ticket, None),
            ))
        }
        Err(AbandonRefusal::ItemNotFound) => refused(ResultCode::ItemNotFound),
        Err(AbandonRefusal::FactoryRunning) => refused(ResultCode::FactoryRunning),
        Err(AbandonRefusal::PlatformUnsupported) => refused(ResultCode::PlatformUnsupported),
        Err(AbandonRefusal::InvalidPath) => refused(ResultCode::InvalidPath),
        Err(AbandonRefusal::Moved | AbandonRefusal::Foreign) => refused(ResultCode::ExternalChange),
        Err(AbandonRefusal::Busy) => refused(ResultCode::Busy),
        Err(AbandonRefusal::Failed(_)) => refused(ResultCode::InternalError),
    }
}

/// `factory abandon-close` in words: one line for the close, then what comes
/// next.
fn abandon_close_text(data: &FactoryAbandonCloseDto) -> Human {
    let mut out = format!("abandon-close ticket={}", quote_text(&data.ticket));
    let mut notes = Vec::new();
    match (&data.repository, data.run) {
        (Some(repository), Some(run)) => {
            out.push_str(&format!(
                " repository={} run={run} operation={} step={} context_reset={} primary_reset={} applied={}\n",
                quote_text(repository),
                data.operation_id.as_deref().unwrap_or("null"),
                data.step.as_deref().unwrap_or("null"),
                data.context_reset,
                data.primary_reset,
                data.applied
            ));
            for kept in &data.kept_commits {
                out.push_str(&format!(
                    "kept commit={} summary={}\n",
                    kept.oid,
                    quote_text(&kept.summary)
                ));
            }
            if !data.kept_commits.is_empty() {
                notes.push(
                    "The commits listed are on the published ticket branch and not in main (most likely a comment added while the close ran). Nothing deletes them: to bring them in, file a new ticket for what they say, or merge the branch into main by hand."
                        .to_owned(),
                );
            }
            if data.applied && data.cleanup_only {
                notes.push(
                    "The close is ended. Its primary was already published, so the ticket is closed and nothing was put back; the clone's local branch and worktree of the ticket stay, since `context retire` refuses them while the published branch holds a commit they lack: a person removes them in the factory's clone."
                        .to_owned(),
                );
            } else if data.applied {
                notes.push(
                    "The close is ended and the clone is back at its published tips. Set the ticket's status to merge_approved again, on the published branch, to have it closed."
                        .to_owned(),
                );
            } else if data.cleanup_only {
                notes.push(
                    "Nothing was changed. Run it again with --confirm to end the close; its primary is published, so nothing is put back."
                        .to_owned(),
                );
            } else {
                notes.push(
                    "Nothing was changed. Run it again with --confirm to end the close and put the clone back."
                        .to_owned(),
                );
            }
        }
        _ => {
            out.push('\n');
            notes.push("No close of this ticket is left to abandon.".to_owned());
        }
    }
    Human { stdout: out, notes }
}

/// `factory abandon-close --id <ticket> [--confirm]`: ends the close the
/// dispatcher stopped after its checkpoint, without merging what moved, and
/// puts the factory's clone back to the tips that close was prepared against.
/// Without `--confirm` it shows what it would do and changes nothing. It takes
/// the dispatcher's lock, so a running dispatcher refuses it.
pub fn factory_abandon_close(
    service: &RepositoryService,
    session: &Session,
    args: &ArgMatches,
    lock: Option<&Path>,
    probe: &dyn ProcessProbe,
) -> Output {
    let command = "factory abandon-close";
    let Some(id) = args.get_one::<String>("id") else {
        return failure_output(session.json, &internal().to_envelope(command), None);
    };
    match abandon_close_answer(
        service.factory_directory(),
        lock,
        id,
        args.get_flag("confirm"),
        probe,
    ) {
        Ok(envelope) => envelope_output(session.json, &envelope, abandon_close_text),
        Err(error) => failure_output(session.json, &error.to_envelope(command), None),
    }
}

/// The data of `factory resume`: the harness and whether a pause was lifted.
#[derive(Debug, Serialize)]
pub struct FactoryResumeDto {
    pub harness: String,
    pub lifted: bool,
}

/// The answer of `factory resume` for the factory at `directory`: `ok` when it
/// lifted the pause of the harness's refused login, `already_applied` when the
/// harness was not paused for one, which includes a directory with no store.
fn resume_answer(
    directory: Option<&Path>,
    harness: &str,
) -> Result<Envelope<FactoryResumeDto>, ReadError> {
    let directory = directory.ok_or_else(|| ReadError::new(ResultCode::InvalidPath))?;
    let lifted = match FactoryStore::open_existing(directory)
        .map_err(|_| ReadError::new(ResultCode::InternalError))?
    {
        Some(store) => store
            .lift_login_refusal(harness)
            .map_err(|_| ReadError::new(ResultCode::InternalError))?,
        None => false,
    };
    let data = FactoryResumeDto {
        harness: harness.to_owned(),
        lifted,
    };
    Ok(if lifted {
        Envelope::read_success("factory resume", Scope::default(), data)
    } else {
        Envelope::read_answer(
            "factory resume",
            Scope::default(),
            ResultCode::AlreadyApplied,
            data,
        )
    })
}

/// `factory resume` in words: one line, as `factory status` writes its facts.
fn resume_text(data: &FactoryResumeDto) -> Human {
    let notes = if data.lifted {
        vec!["The agents of this harness are served again at the next tick.".to_owned()]
    } else {
        vec!["This harness is not paused for a refused login.".to_owned()]
    };
    Human {
        stdout: format!(
            "resume harness={} lifted={}\n",
            quote_text(&data.harness),
            data.lifted
        ),
        notes,
    }
}

/// `factory resume --harness <name>`: lifts the pause that a refusal of the
/// harness's login by its provider put on its agents, without a new sign-in:
/// for a refusal that was false, or that an outage of the provider caused. It
/// takes no lock and reads no key; the store is the only thing it writes. A
/// pause is also lifted by the next `factory login` of the harness.
pub fn factory_resume(service: &RepositoryService, session: &Session, args: &ArgMatches) -> Output {
    let Some(harness) = args.get_one::<String>("harness") else {
        return failure_output(
            session.json,
            &internal().to_envelope("factory resume"),
            None,
        );
    };
    match resume_answer(service.factory_directory(), harness) {
        Ok(envelope) => envelope_output(session.json, &envelope, resume_text),
        Err(error) => failure_output(session.json, &error.to_envelope("factory resume"), None),
    }
}

/// What `factory follow` takes of the machine, so that its unit tests give it
/// their own: where it prints, how it waits, whether Ctrl-C was pressed and
/// whether a dispatcher runs by the store's record.
pub struct FollowEnvironment<'a> {
    pub out: &'a mut dyn Write,
    pub sleep: &'a mut dyn FnMut(Duration),
    pub interrupted: &'a dyn Fn() -> bool,
    pub running: &'a dyn Fn(&FactoryStore) -> bool,
}

/// The data of `factory follow`: the run followed and its worker, the text of
/// the log this envelope adds, as the log has it, and whether the run had
/// ended when the answer was given.
#[derive(Debug, Serialize)]
pub struct FactoryFollowDto {
    pub run: Option<i64>,
    pub worker: Option<String>,
    pub text: String,
    pub ended: bool,
}

/// The worker `factory.toml` names as `name`, in the file's spelling, or the
/// answer that says it names none (a file that does not read answers with its
/// problems, as the other verbs of the factory do).
fn named_worker(directory: &Path, name: &str, json: bool) -> Result<String, Output> {
    let command = "factory follow";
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
        Err(problems) => {
            return Err(refusal_with_data(
                command,
                json,
                ResultCode::InvalidConfiguration,
                None,
                None,
                &problems,
            ));
        }
    };
    config
        .agents
        .iter()
        .flat_map(|agent| &agent.workers)
        .find(|worker| worker.eq_ignore_ascii_case(name))
        .cloned()
        .ok_or_else(|| {
            refusal(
                json,
                command,
                ResultCode::UsageError,
                Some("factory.toml names no such worker.\n".to_owned()),
            )
        })
}

/// `factory follow` past the choice of the directory: picks the run, prints
/// its log and follows it (K-10, R-21, R-30). A part is the rendered lines in
/// human mode and one `factory_follow` envelope in JSON mode.
fn answer_follow(
    service: &RepositoryService,
    json: bool,
    args: &ArgMatches,
    environment: &mut FollowEnvironment<'_>,
) -> Output {
    let command = "factory follow";
    let scope = Scope::default;
    let Some(directory) = service.factory_directory() else {
        return refusal(json, command, ResultCode::InvalidPath, None);
    };
    let worker = match args.get_one::<String>("worker") {
        Some(name) => match named_worker(directory, name, json) {
            Ok(worker) => Some(worker),
            Err(output) => return output,
        },
        None => None,
    };
    let internal = || refusal(json, command, ResultCode::InternalError, None);
    let followed = match FactoryStore::open_existing(directory) {
        Ok(Some(store)) => match choose_run(&store, worker.as_deref()) {
            Ok(Some(followed)) => Some((store, followed)),
            Ok(None) => None,
            Err(_) => return internal(),
        },
        Ok(None) => None,
        Err(_) => return internal(),
    };
    let Some((store, followed)) = followed else {
        let data = FactoryFollowDto {
            run: None,
            worker: None,
            text: String::new(),
            ended: true,
        };
        let envelope = Envelope::read_success(command, scope(), data);
        return envelope_output(json, &envelope, |_| Human {
            stdout: String::new(),
            notes: vec!["There is no run to follow.".to_owned()],
        });
    };
    let FollowEnvironment {
        out,
        sleep,
        interrupted,
        running,
    } = environment;
    let dto = |text: String, ended: bool| FactoryFollowDto {
        run: Some(followed.run),
        worker: Some(followed.worker.clone()),
        text,
        ended,
    };
    let print_envelope = |out: &mut dyn Write, text: String, ended: bool| {
        let envelope = Envelope::read_success(command, scope(), dto(text, ended));
        let printed = envelope_output(true, &envelope, |_| Human {
            stdout: String::new(),
            notes: Vec::new(),
        });
        out.write_all(&printed.stdout).and_then(|()| out.flush())
    };
    let result = follow(
        directory,
        &store,
        &followed,
        &mut FollowSession {
            out: &mut |part: Part| {
                if json {
                    print_envelope(&mut **out, part.text, false)
                } else {
                    let mut lines = String::new();
                    for line in &part.lines {
                        lines.push_str(line);
                        lines.push('\n');
                    }
                    out.write_all(lines.as_bytes()).and_then(|()| out.flush())
                }
            },
            sleep: &mut **sleep,
            interrupted: &**interrupted,
            running: &|| running(&store),
        },
    );
    let ended = |note: Option<String>| Output {
        stdout: Vec::new(),
        stderr: note
            .map(|note| format!("note: {note}\n").into_bytes())
            .unwrap_or_default(),
        status: 0,
    };
    match result {
        Ok(FollowEnd::Interrupted) => ended(None),
        Ok(FollowEnd::Ended) => {
            if json && print_envelope(&mut **out, String::new(), true).is_err() {
                return internal_output();
            }
            ended(None)
        }
        Ok(FollowEnd::Idle) => {
            if json && print_envelope(&mut **out, String::new(), false).is_err() {
                return internal_output();
            }
            ended((!json).then(|| {
                format!(
                    "No dispatcher is running and the log has not grown for {} seconds: the run had not ended.",
                    FOLLOW_IDLE.as_secs()
                )
            }))
        }
        Err(FollowFault::NotRegular) => refusal(
            json,
            command,
            ResultCode::InvalidPath,
            Some("The run's log is not a regular file.\n".to_owned()),
        ),
        Err(FollowFault::Output(_)) => internal_output(),
        Err(FollowFault::Log(_) | FollowFault::Store(_)) => internal(),
    }
}

/// The end of a follow whose output could not be written: an internal error,
/// with nothing more to print, as a watch's is.
fn internal_output() -> Output {
    Output {
        stdout: Vec::new(),
        stderr: Vec::new(),
        status: render::exit_status(ResultCode::InternalError.failure_class()),
    }
}

/// `factory follow [--worker <name>]`: prints the log of a run and follows it
/// until the run has ended and its log is read to the end, or no dispatcher
/// runs and the log stands still for ten seconds, or Ctrl-C (K-10). It reads
/// the factory's store and the log, and writes nothing.
pub fn factory_follow(
    service: &RepositoryService,
    session: &Session,
    args: &ArgMatches,
    probe: &dyn ProcessProbe,
) -> Output {
    interrupt::reset();
    let stdout = io::stdout();
    let mut out = stdout.lock();
    let mut sleep = std::thread::sleep;
    interrupt::during(|token| {
        answer_follow(
            service,
            session.json,
            args,
            &mut FollowEnvironment {
                out: &mut out,
                sleep: &mut sleep,
                interrupted: &|| token.is_cancelled(),
                running: &|store| running(store, probe),
            },
        )
    })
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
    /// Runs the harness and login checks that follow them (K-8), given
    /// whether every sandbox check passed.
    pub harnesses: &'a mut dyn FnMut(&HarnessCheckInput, bool) -> Vec<HarnessCheck>,
    /// Reads what `key` and the `definitions:<name>` rows are made from
    /// (K-3 to K-5), given the configuration and the absolute factory
    /// directory: `None` while the factory is not set up, when the rows are
    /// `skipped` and nothing has been opened or made.
    pub setup: &'a dyn Fn(&FactoryConfig, &Path) -> Option<SetupFacts>,
}

/// The data of `factory check`.
#[derive(Debug, Serialize)]
pub struct FactoryCheckDto {
    pub ready: bool,
    pub checks: Vec<CheckDto>,
}

#[derive(Debug, Serialize)]
pub struct CheckDto {
    pub name: String,
    pub state: &'static str,
    pub reason: String,
}

/// The sandbox's checks, the harness and login checks, and then the setup
/// checks (`key` and `definitions:<name>`). `ready` is the sandbox's, at least
/// one harness whose every check is `ok` (R-13), and the setup's rule
/// ([`setup_ready`], K-6).
pub fn check_data(
    report: &CheckReport,
    harnesses: &[HarnessCheck],
    setup: &[SetupCheck],
) -> FactoryCheckDto {
    FactoryCheckDto {
        ready: report.ready && a_harness_is_usable(harnesses) && setup_ready(setup),
        checks: report
            .checks
            .iter()
            .map(|check| CheckDto {
                name: check.name.to_owned(),
                state: check.state.as_str(),
                reason: check.reason.clone(),
            })
            .chain(harnesses.iter().map(|check| CheckDto {
                name: check.name.clone(),
                state: check.state.as_str(),
                reason: check.reason.clone(),
            }))
            .chain(setup.iter().map(|check| CheckDto {
                name: check.name.clone(),
                state: check.state.as_str(),
                reason: check.reason.clone(),
            }))
            .collect(),
    }
}

/// One line per check: its name, its state and why.
pub fn check_text(data: &FactoryCheckDto) -> Human {
    Human {
        stdout: data
            .checks
            .iter()
            .map(|check| format!("{:<20} {:<8} {}\n", check.name, check.state, check.reason))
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
    // The setup checks, which follow the harness checks, read the factory's
    // own data once it is set up (K-5) and, like them, never gate `factory
    // run`'s start check (K-8, R-4).
    let facts = (environment.setup)(&config, &input.directory);
    let setup = setup_checks(&config, facts.as_ref());
    // The harness checks follow the sandbox's and never gate `factory run`'s
    // start check (K-8).
    let harnesses = (environment.harnesses)(
        &HarnessCheckInput {
            sandbox: input,
            harnesses: config.harnesses.clone(),
        },
        report.ready,
    );
    let envelope = Envelope::read_success(
        command,
        Scope::default(),
        check_data(&report, &harnesses, &setup),
    );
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
    let mut harnesses = |input: &HarnessCheckInput, passed: bool| {
        machine_harness_checks(input, passed, &mut std::thread::sleep, &SystemClock)
    };
    let path = std::env::var_os("PATH").unwrap_or_default();
    let home = manyhands::repository::keys::user_home();
    let operator_data = service.data_directory().to_owned();
    let setup = |config: &FactoryConfig, directory: &Path| {
        own_setup_facts(
            config,
            directory,
            &operator_data,
            home.as_deref(),
            &path,
            OffsetDateTime::now_utc(),
        )
    };
    answer_check(
        service,
        session,
        &mut CheckEnvironment {
            path: path.clone(),
            passed: std::env::vars_os().collect(),
            home: home.clone(),
            program,
            nix: &mut nix,
            run: &mut run,
            harnesses: &mut harnesses,
            setup: &setup,
        },
    )
}

/// What `key` and the `definitions:<name>` rows are made from, read from the
/// factory's own data as `factory status` reads it (K-5, R-5): `None` unless
/// `<directory>/data/manyhands.sqlite3` and the factory's store are both
/// files, having made nothing; then the registry is opened (which migrates and
/// audits it, as the status's open does), the store, the harnesses this
/// machine can run and [`gather_setup_facts`]. A failure to open either gives
/// facts whose `key` and `serving` say the records could not be read. The
/// operator's own data directory, `operator_data`, only names what
/// `sandbox_paths` may not hold; it is never opened.
fn own_setup_facts(
    config: &FactoryConfig,
    directory: &Path,
    operator_data: &Path,
    home: Option<&Path>,
    path: &OsStr,
    now: OffsetDateTime,
) -> Option<SetupFacts> {
    let data = directory.join("data");
    if !data.join(REGISTRY_FILE).is_file() {
        return None;
    }
    let unreadable = || SetupFacts {
        key: Err(()),
        hosts: Vec::new(),
        serving: Err(()),
    };
    let store = match FactoryStore::open_existing(directory) {
        Ok(Some(store)) => store,
        Ok(None) => return None,
        Err(_) => return Some(unreadable()),
    };
    let Ok(service) = RepositoryService::open_at(&data) else {
        return Some(unreadable());
    };
    let harnesses = runnable_set(config, directory, operator_data, home, path);
    Some(gather_setup_facts(
        &service,
        &store,
        config,
        directory,
        now,
        harnesses.as_ref(),
    ))
}

// factory login ------------------------------------------------------------

#[cfg(target_os = "linux")]
/// The data of `factory login`: the harness, the kind of its login and whether
/// a login was kept.
#[derive(Debug, Serialize)]
pub struct FactoryLoginDto {
    pub harness: String,
    pub kind: &'static str,
    pub kept: bool,
}

/// What the sign-in and the keeping of its login are made from: the machine's
/// tools and the factory directory (design Part E).
#[cfg(target_os = "linux")]
pub struct LoginInput {
    /// The factory directory, absolute.
    pub directory: PathBuf,
    pub tools: Tools,
    /// The program that runs the worker's stages.
    pub program: PathBuf,
    /// The allowed `sandbox_paths`.
    pub read_only: Vec<PathBuf>,
    pub uid: u32,
    pub gid: u32,
    pub passed: Vec<(OsString, OsString)>,
}

/// What a sign-in does inside the login window: it is given what the
/// window's signals have asked so far.
#[cfg(target_os = "linux")]
pub type LoginWork<'a> = dyn FnMut(&dyn Fn() -> Interrupt) -> Result<SignedIn, LoginRefusal> + 'a;

/// The sign-in as the environment gives it: the input, the harness, the
/// terminal device and what the window's signals have asked so far.
#[cfg(target_os = "linux")]
pub type SignInOn<'a> = dyn FnMut(
        &LoginInput,
        &HarnessSpec,
        &std::fs::File,
        &dyn Fn() -> Interrupt,
    ) -> Result<SignedIn, LoginRefusal>
    + 'a;

/// The keeping of a login as the environment gives it: the input, the harness,
/// what the sign-in left and the token the operator pasted.
#[cfg(target_os = "linux")]
pub type KeepOn<'a> =
    dyn FnMut(&LoginInput, &HarnessSpec, &SignedIn, Option<&[u8]>) -> Result<(), LoginRefusal> + 'a;

/// What `factory login` takes of the machine, so that its unit tests give it
/// their own: the environment the tools are looked for in, the terminal
/// device, the window the signals are handled in, the sign-in and the keeping
/// of its login (design Part E).
#[cfg(target_os = "linux")]
pub struct LoginEnvironment<'a> {
    pub path: OsString,
    pub passed: Vec<(OsString, OsString)>,
    /// The operator's home; `None` when it cannot be determined.
    pub home: Option<PathBuf>,
    pub program: PathBuf,
    /// Opens the terminal device, not to become the controlling terminal.
    pub open_terminal: &'a dyn Fn() -> Option<std::fs::File>,
    /// Opens the login window around the sign-in, with the terminal's mode
    /// saved and restored inside it.
    pub window: &'a dyn Fn(&mut LoginWork<'_>) -> Result<SignedIn, LoginRefusal>,
    pub sign_in: &'a mut SignInOn<'a>,
    pub keep: &'a mut KeepOn<'a>,
}

/// What the terminal is left at after a sign-in whose screen may have turned
/// on bracketed paste, the alternate screen or mouse reporting, or hidden the
/// cursor (R-35).
#[cfg(target_os = "linux")]
const TERMINAL_RESET: &[u8] = b"\x1b[?2004l\x1b[?1049l\x1b[?1000l\x1b[?1006l\x1b[?25h";

/// The paste markers that `LineEditor` leaves of a bracketed paste, once it
/// has dropped the escape characters.
#[cfg(target_os = "linux")]
const PASTE_START: &str = "[200~";
#[cfg(target_os = "linux")]
const PASTE_END: &str = "[201~";

#[cfg(target_os = "linux")]
pub fn login_text(data: &FactoryLoginDto) -> Human {
    // A shared login is read in place: a running worker reads the new one at
    // its next read, where the others take effect at the next run.
    let when = if data.kind == "shared" {
        "a running worker reads it at its next read"
    } else {
        "it takes effect at the next run"
    };
    Human {
        stdout: format!(
            "Signed in to {} ({} login kept); {when}.\n",
            data.harness, data.kind
        ),
        notes: Vec::new(),
    }
}

/// What the human form of `factory login` says in place of the registry's
/// message for `unlock_failed` and `busy`, which are about a key and a
/// repository (the JSON keeps the registry's). A run of the harness can hold
/// only a shared login, so only that kind's `busy` names one; a token or an
/// imported login says that the login could not be kept.
#[cfg(target_os = "linux")]
fn login_headline(code: ResultCode, kind: &str) -> Option<&'static str> {
    match (code, kind) {
        (ResultCode::UnlockFailed, _) => Some("The sign-in did not finish."),
        (ResultCode::Busy, "shared") => Some(
            "A sign-in of this harness is in progress, or a run of this harness holds its login.",
        ),
        (ResultCode::Busy, _) => {
            Some("A sign-in of this harness is in progress, or its login could not be kept.")
        }
        _ => None,
    }
}

/// `envelope` of `factory login` as the answer, with the human form's own
/// headline for its code and the login's `kind` where it has one.
#[cfg(target_os = "linux")]
fn login_failure(
    json: bool,
    kind: &str,
    mut envelope: Envelope<serde_json::Value>,
    extra: Option<String>,
) -> Output {
    if !json && let Some(headline) = login_headline(envelope.code, kind) {
        headline.clone_into(&mut envelope.message);
    }
    failure_output(json, &envelope, extra)
}

#[cfg(target_os = "linux")]
/// An answer of `factory login` with `factory_login` data: `kept` false for
/// every refusal that carries it.
fn login_answer(
    json: bool,
    code: ResultCode,
    data: &FactoryLoginDto,
    reason: Option<&str>,
) -> Output {
    let envelope =
        Envelope::<serde_json::Value>::failure("factory login", Scope::default(), code, Vec::new())
            .with_data(serde_json::to_value(data).unwrap_or(serde_json::Value::Null));
    login_failure(
        json,
        data.kind,
        envelope,
        reason.map(|reason| format!("{reason}\n")),
    )
}

/// The answer to a refusal of the sign-in or of the keeping of its login.
#[cfg(target_os = "linux")]
fn login_refusal(json: bool, refusal: LoginRefusal, data: &FactoryLoginDto) -> Output {
    match refusal {
        LoginRefusal::Busy(reason) => login_failure(
            json,
            data.kind,
            Envelope::failure(
                "factory login",
                Scope::default(),
                ResultCode::Busy,
                Vec::new(),
            ),
            Some(format!("{reason}\n")),
        ),
        LoginRefusal::Cancelled => login_answer(json, ResultCode::Cancelled, data, None),
        LoginRefusal::Failed(reason) => {
            login_answer(json, ResultCode::UnlockFailed, data, Some(reason))
        }
    }
}

/// The token the operator pasted, as K-7 has it: surrounding ASCII white
/// space removed, then what a terminal's bracketed paste leaves of its
/// markers, then white space again, which a paste may have left inside them.
#[cfg(target_os = "linux")]
fn pasted_token(answer: &str) -> &str {
    let answer = answer.trim_ascii();
    let answer = answer.strip_prefix(PASTE_START).unwrap_or(answer);
    let answer = answer.strip_suffix(PASTE_END).unwrap_or(answer);
    answer.trim_ascii()
}

/// The terminal's mode as it was before the sign-in, which is put back, and
/// the sequences that reset what the sign-in's screen may have turned on,
/// which are written, when this is dropped: on return and on unwind (R-28).
#[cfg(target_os = "linux")]
struct TerminalRestored<'a> {
    mode: Option<crate::terminal::TerminalMode>,
    device: &'a std::fs::File,
}

#[cfg(target_os = "linux")]
impl Drop for TerminalRestored<'_> {
    fn drop(&mut self) {
        use std::io::Write;
        if let Some(mode) = &self.mode {
            let _ = mode.restore();
        }
        let _ = self.device.write_all(TERMINAL_RESET);
    }
}

/// Runs `work` with the mode of `device` saved before and put back after it,
/// whether it returns or panics.
#[cfg(target_os = "linux")]
fn with_terminal_restored<R>(device: &std::fs::File, work: impl FnOnce() -> R) -> R {
    let _restored = TerminalRestored {
        mode: crate::terminal::TerminalMode::save(device).ok(),
        device,
    };
    work()
}

/// `factory login`, past the platform check, in the order of design Part E.
#[cfg(target_os = "linux")]
fn answer_login(
    service: &RepositoryService,
    session: &mut Session,
    args: &ArgMatches,
    environment: &mut LoginEnvironment<'_>,
) -> Output {
    use std::os::unix::fs::MetadataExt;

    let command = "factory login";
    let json = session.json;
    let Some(directory) = service.factory_directory() else {
        return refusal_with_data(command, json, ResultCode::InvalidPath, None, None, &[]);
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
        Err(problems) => {
            return refusal_with_data(
                command,
                json,
                ResultCode::InvalidConfiguration,
                None,
                None,
                &problems,
            );
        }
    };
    if let Err(refused) = check_directory_itself(directory) {
        return refusal_with_data(
            command,
            json,
            ResultCode::InvalidPath,
            Some(refused.path.to_string_lossy().into_owned()),
            Some(refused.reason),
            &[],
        );
    }
    let name = args
        .get_one::<String>("harness")
        .cloned()
        .unwrap_or_default();
    let Some((harness, login)) = config
        .harnesses
        .iter()
        .find(|harness| harness.name == name)
        .and_then(|harness| Some((harness, harness.login.as_ref()?)))
    else {
        return refusal(
            json,
            command,
            ResultCode::UsageError,
            Some("The harness is not defined, or it has no login.\n".to_owned()),
        );
    };
    let data = |kept: bool| FactoryLoginDto {
        harness: harness.name.clone(),
        kind: login_kind(login),
        kept,
    };
    let tools = match Tools::find(&environment.path) {
        Ok(tools) => tools,
        Err(missing) => {
            return login_answer(
                json,
                ResultCode::SandboxUnavailable,
                &data(false),
                Some(&format!("{} was not found on PATH", missing.name())),
            );
        }
    };
    let (Some(terminal), Some(device)) = (session.terminal.as_mut(), (environment.open_terminal)())
    else {
        return refusal(
            json,
            command,
            ResultCode::UsageError,
            Some(
                "factory login needs a terminal; run it at one, without --non-interactive.\n"
                    .to_owned(),
            ),
        );
    };
    if let Err(refused) = make_directory(directory) {
        return refusal_with_data(
            command,
            json,
            ResultCode::InvalidPath,
            Some(refused.path.to_string_lossy().into_owned()),
            Some(refused.reason),
            &[],
        );
    }
    let Ok(own) = std::fs::metadata("/proc/self") else {
        return refusal_with_data(command, json, ResultCode::InternalError, None, None, &[]);
    };
    let absolute = std::path::absolute(directory).unwrap_or_else(|_| directory.to_owned());
    let roots = refused_roots(
        &absolute,
        environment.home.as_deref(),
        service.data_directory(),
    );
    let input = LoginInput {
        directory: absolute.clone(),
        tools,
        program: environment.program.clone(),
        read_only: refuse_sandbox_paths(&config, &roots).unwrap_or_default(),
        uid: own.uid(),
        gid: own.gid(),
        passed: environment.passed.clone(),
    };

    // The sign-in, on the terminal device, with its mode saved before and put
    // back on every path, and the screen's modes reset after.
    let LoginEnvironment {
        window,
        sign_in,
        keep,
        ..
    } = environment;
    let outcome = window(&mut |interrupt| {
        with_terminal_restored(&device, || sign_in(&input, harness, &device, interrupt))
    });
    let signed_in = match outcome {
        Ok(signed_in) => signed_in,
        Err(refusal) => return login_refusal(json, refusal, &data(false)),
    };

    // A token login: the token is the operator's to paste, with echo off.
    let token = match (&signed_in, login) {
        (SignedIn::Token, manyhands::factory::Login::Token { command: words, .. }) => {
            let prompt = format!(
                "Paste the long-lived token `{}` printed after you signed in (not the code from the sign-in page): ",
                words.join(" ")
            );
            match terminal.ask(&prompt, false) {
                Ok(Some(answer)) if !pasted_token(&answer).is_empty() => Some(answer),
                _ => return login_refusal(json, LoginRefusal::Cancelled, &data(false)),
            }
        }
        _ => None,
    };
    let token_bytes = token.as_ref().map(|answer| pasted_token(answer).as_bytes());
    match keep(&input, harness, &signed_in, token_bytes) {
        Ok(()) => {
            // A new login ends the pause its provider's refusal of the old
            // one began; a store that is absent or unreadable has none to end.
            let _ = FactoryStore::open_existing(directory).and_then(|store| {
                store
                    .map(|store| store.lift_login_refusal(&harness.name))
                    .transpose()
            });
            let envelope = Envelope::read_success(command, Scope::default(), data(true));
            envelope_output(json, &envelope, login_text)
        }
        Err(refusal) => login_refusal(json, refusal, &data(false)),
    }
}

/// The library's settings for `input`: the machine's clock and sleeper and
/// the 10 seconds `keep` waits for a shared login's lock.
#[cfg(target_os = "linux")]
fn login_settings<'a>(
    input: &LoginInput,
    interrupt: &'a dyn Fn() -> Interrupt,
) -> LoginSettings<'a> {
    LoginSettings {
        directory: input.directory.clone(),
        tools: input.tools.clone(),
        program: WorkerProgram::production(input.program.clone()),
        read_only: input.read_only.clone(),
        uid: input.uid,
        gid: input.gid,
        passed: input.passed.clone(),
        clock: Arc::new(SystemClock),
        sleep: Box::new(std::thread::sleep),
        lock_wait: Duration::from_secs(10),
        interrupt,
    }
}

/// `factory login --harness <name>`: signs the harness in, at the operator's
/// terminal, in a login sandbox, and keeps what the sign-in leaves (K-7).
/// Linux only. It prompts, even with `--json`, and with `--non-interactive`
/// answers `usage_error`.
pub fn factory_login(
    service: &RepositoryService,
    session: &mut Session,
    args: &ArgMatches,
) -> Output {
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (service, args);
        refusal_with_data(
            "factory login",
            session.json,
            ResultCode::PlatformUnsupported,
            None,
            None,
            &[],
        )
    }
    #[cfg(target_os = "linux")]
    {
        let Ok(program) = std::env::current_exe() else {
            return refusal_with_data(
                "factory login",
                session.json,
                ResultCode::InternalError,
                None,
                None,
                &[],
            );
        };
        let open_terminal = || {
            use std::os::unix::fs::OpenOptionsExt;
            std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                // Opening it must not make it the CLI's controlling terminal.
                .custom_flags(libc::O_NOCTTY)
                .open("/dev/tty")
                .ok()
        };
        let window = |work: &mut LoginWork<'_>| {
            interrupt::during_login(|state| {
                work(&|| match state() {
                    interrupt::LoginSignal::None => Interrupt::None,
                    interrupt::LoginSignal::End => Interrupt::End,
                    interrupt::LoginSignal::EndNow => Interrupt::EndNow,
                })
            })
        };
        let mut sign_in_on = |input: &LoginInput,
                              harness: &HarnessSpec,
                              device: &std::fs::File,
                              interrupt: &dyn Fn() -> Interrupt| {
            sign_in(&mut login_settings(input, interrupt), harness, device)
        };
        let mut keep_on = |input: &LoginInput,
                           harness: &HarnessSpec,
                           signed_in: &SignedIn,
                           token: Option<&[u8]>| {
            keep(
                &mut login_settings(input, &|| Interrupt::None),
                harness,
                signed_in,
                token,
            )
        };
        answer_login(
            service,
            session,
            args,
            &mut LoginEnvironment {
                path: std::env::var_os("PATH").unwrap_or_default(),
                passed: std::env::vars_os().collect(),
                home: manyhands::repository::keys::user_home(),
                program,
                open_terminal: &open_terminal,
                window: &window,
                sign_in: &mut sign_in_on,
                keep: &mut keep_on,
            },
        )
    }
}

#[cfg(test)]
#[path = "dispatcher_tests.rs"]
mod tests;
