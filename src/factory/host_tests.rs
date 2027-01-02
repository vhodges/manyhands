//! A run and its stages, in real sandboxes (K-7, K-8's standard-input row,
//! K-10; Task 6a).
//!
//! [`a_run_and_its_stages`] is one table: a row per line of K-7, and rows for
//! the run's log and for the standard input. Each row builds its own factory
//! folders with [`Dispatch`], gives a [`SandboxHost`] a scripted harness (a
//! `/bin/sh -c` script) and drives the run through the injected sleeper, to
//! an end or to a deadline of [`WAIT_STEPS`] steps, so that a row that never
//! sees an end fails instead of hanging.
//!
//! The worker program is the test binary: [`stage_child`] runs the stage the
//! sandbox names in `MANYHANDS_TEST_WORKER_ARGS` (R-11), and, where a row
//! asks through a variable of the sandbox's `extra` list, plants a hazard
//! after `prepare`, fails `pack` in a chosen way, or records what a stage's
//! standard input held. A child's environment is set on its `Command`; no
//! test sets a variable in its own process.
//!
//! [`nothing_outlives_a_run`] (Task 6b) is the second table, K-8's: ending a
//! run, `pack_out` and what outlives a run, with the same fixture, scripted
//! harnesses and hooks.
//!
//! What a row left to the checkpoint needs the internet or a machine without
//! a route (K-4's DNS and outbound connections, U-6); see the report of
//! Task 6a. A row of this table needs neither.

#![cfg(target_os = "linux")]

use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    ffi::OsString,
    fs::{self, File, OpenOptions},
    io::Write,
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt, symlink},
    panic::AssertUnwindSafe,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    rc::Rc,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use tempfile::TempDir;
use time::OffsetDateTime;

use super::{
    ErrorEvent, HarnessSpec, HomeSource, HostFailure, Login, RunEnd, RunRequest, WorkerFolders,
    WorkerHost, WorkerRun,
    host::{LOG_CUT_NOTICE, NixSetting, SandboxHost, SandboxRun, SandboxSettings},
    sandbox::{StageSelector, TEST_WORKER_ARGS, Tools, WorkerProgram, masks},
    sandbox_support::sandbox_or_skip,
    stage::run_stage,
    worker_tests::Dispatch,
};
use crate::repository::Clock;

/// The run's ID in every row.
const RUN: i64 = 41;
/// The harness every row's agent names.
const HARNESS: &str = "scripted";
/// How long the sleeper sleeps between two askings.
const STEP: Duration = Duration::from_millis(10);
/// The most askings of a run before a row gives up on it: 60 s.
const WAIT_STEPS: u32 = 6_000;
/// The pack stage's deadline in rows that do not move it (10 minutes).
const PACK_DEADLINE: Duration = Duration::from_secs(600);
/// The log's bound (R-15).
const LOG_BOUND: u64 = 64 * 1024 * 1024;

/// A variable of a worker child's sandbox that makes its `pack` stage `abort`,
/// `panic`, `hang:<file>` (write the file, then wait to be killed),
/// `hang-once:<file>` (the same, but only when the file is not there yet, so
/// that a second `pack` goes on) or `fifo:<fifo>` (write `<fifo>.started`,
/// then open the FIFO for reading, which no one ever writes).
const PACK_HOOK: &str = "MANYHANDS_HOST_TEST_PACK";
/// A variable of a worker child's sandbox that makes its `prepare` stage
/// `hang:<file>` (write the file, then wait to be killed).
const PREPARE_HOOK: &str = "MANYHANDS_HOST_TEST_PREPARE";
/// A variable of a worker child's sandbox whose value its `prepare` stage
/// prints to its standard output and its standard error before it runs.
const PREPARE_PRINT_HOOK: &str = "MANYHANDS_HOST_TEST_PREPARE_PRINT";
/// A variable that names a file each `pack` stage appends a line to when it
/// starts, before any other hook acts.
const PACK_COUNT_HOOK: &str = "MANYHANDS_HOST_TEST_PACK_COUNT";
/// A variable that names a link `prepare` makes after it succeeded.
const PLANT_HOOK: &str = "MANYHANDS_HOST_TEST_PLANT";
/// The variables that name the file a stage writes the line it read from its
/// standard input to.
const STDIN_PREPARE_HOOK: &str = "MANYHANDS_HOST_TEST_STDIN_PREPARE";
const STDIN_PACK_HOOK: &str = "MANYHANDS_HOST_TEST_STDIN_PACK";
/// The variable that makes [`standard_input_child`] run, and names the file it
/// writes its verdict to.
const STDIN_CHILD: &str = "MANYHANDS_HOST_TEST_STDIN_CHILD";

macro_rules! ensure {
    ($condition:expr, $($message:tt)+) => {
        if !$condition {
            return Err(format!($($message)+));
        }
    };
}

fn sleeper(duration: Duration) {
    std::thread::sleep(duration);
}

// The worker program ------------------------------------------------------

/// The test binary as the worker program (R-11): runs the stage named in
/// `MANYHANDS_TEST_WORKER_ARGS` and ends the process with its status. Without
/// the variable it returns at once. The hooks of the sandbox's `extra`
/// variables act only on `prepare` and `pack`; `launch`, which runs outside,
/// never sees them.
#[test]
fn stage_child() {
    let Some(json) = std::env::var_os(TEST_WORKER_ARGS) else {
        return;
    };
    let words: Vec<String> =
        serde_json::from_str(&json.to_string_lossy()).expect("the variable holds a JSON array");
    let stage = words.first().cloned().unwrap_or_default();

    let stdin_hook = match stage.as_str() {
        "prepare" => std::env::var_os(STDIN_PREPARE_HOOK),
        "pack" => std::env::var_os(STDIN_PACK_HOOK),
        _ => None,
    };
    if let Some(file) = stdin_hook {
        let mut line = String::new();
        let _ = std::io::stdin().read_line(&mut line);
        let _ = fs::write(file, format!("[{}]", line.trim_end()));
    }
    if stage == "prepare"
        && let Ok(hook) = std::env::var(PREPARE_HOOK)
        && let Some(("hang", file)) = hook.split_once(':')
    {
        let _ = fs::write(file, "");
        hang();
    }
    if stage == "prepare"
        && let Ok(text) = std::env::var(PREPARE_PRINT_HOOK)
    {
        println!("{text}");
        eprintln!("{text}");
        let _ = std::io::stdout().flush();
    }
    if stage == "pack"
        && let Some(file) = std::env::var_os(PACK_COUNT_HOOK)
        && let Ok(mut counted) = OpenOptions::new().create(true).append(true).open(file)
    {
        let _ = counted.write_all(b"pack\n");
    }
    if stage == "pack"
        && let Ok(hook) = std::env::var(PACK_HOOK)
    {
        match hook.split_once(':') {
            Some(("hang", file)) => {
                let _ = fs::write(file, "");
                hang();
            }
            Some(("hang-once", file)) => {
                if !Path::new(file).exists() {
                    let _ = fs::write(file, "");
                    hang();
                }
            }
            Some(("fifo", fifo)) => {
                let _ = fs::write(format!("{fifo}.started"), "");
                // Blocks in the kernel until a signal ends it: no one writes.
                let _ = File::open(fifo);
            }
            _ if hook == "abort" => std::process::abort(),
            _ if hook == "panic" => panic!("a pack stage that panics"),
            _ => {}
        }
    }

    let arguments: Vec<OsString> = words.into_iter().map(OsString::from).collect();
    let status = run_stage(&arguments, &mut std::io::stdin(), &mut std::io::stdout());
    if stage == "prepare"
        && status == 0
        && let Ok(link) = std::env::var(PLANT_HOOK)
    {
        let _ = symlink("/nonexistent", link);
    }
    std::process::exit(status);
}

/// Waits to be killed. Bounded: the host kills the stage long before.
fn hang() {
    for _ in 0..600 {
        std::thread::sleep(Duration::from_secs(1));
    }
}

// The fixture -------------------------------------------------------------

/// The clock the host reads deadlines from: the test moves it.
struct MovingClock(Mutex<OffsetDateTime>);

impl MovingClock {
    fn advance(&self, by: Duration) {
        *self.0.lock().unwrap() += by;
    }
}

impl Clock for MovingClock {
    fn now(&self) -> OffsetDateTime {
        *self.0.lock().unwrap()
    }
}

/// What a row changes in the host's settings.
struct Options {
    /// The harness's command (program and arguments).
    command: Vec<String>,
    tools: Option<Tools>,
    read_only: Vec<PathBuf>,
    /// Variables of the worker child's sandbox.
    hooks: Vec<(&'static str, String)>,
    pack_deadline: Duration,
    /// How the host waits, when a row watches or moves time while it does.
    sleep: Option<Box<dyn FnMut(Duration)>>,
}

/// A harness that is `/bin/sh -c <script>`; its `$0` is the prompt.
fn sh(script: &str) -> Vec<String> {
    ["/bin/sh", "-c", script, "{prompt}"]
        .map(str::to_owned)
        .to_vec()
}

fn scripted(script: &str) -> Options {
    with_command(sh(script))
}

fn with_command(command: Vec<String>) -> Options {
    Options {
        command,
        tools: None,
        read_only: Vec::new(),
        hooks: Vec::new(),
        pack_deadline: PACK_DEADLINE,
        sleep: None,
    }
}

/// A worker's folders under a factory directory, a log folder, a clock and
/// the tools of a started sandbox.
struct Fixture {
    dispatch: Dispatch,
    folders: WorkerFolders,
    factory: PathBuf,
    scratch: TempDir,
    tools: Tools,
    clock: Arc<MovingClock>,
}

impl Fixture {
    fn new(tools: &Tools) -> Self {
        let dispatch = Dispatch::new();
        let folders = dispatch.folders();
        // factory/exchange/<worker>/in
        let factory = folders
            .input
            .ancestors()
            .nth(3)
            .expect("the factory directory")
            .to_owned();
        fs::DirBuilder::new()
            .mode(0o700)
            .create(factory.join("logs"))
            .expect("the logs folder");
        LATEST_LOG.with(|latest| {
            *latest.borrow_mut() = Some(factory.join("logs").join(format!("run-{RUN}.log")));
        });
        Self {
            dispatch,
            folders,
            factory,
            scratch: TempDir::new().expect("a scratch folder"),
            tools: tools.clone(),
            clock: Arc::new(MovingClock(Mutex::new(
                OffsetDateTime::from_unix_timestamp(1_800_000_000).unwrap(),
            ))),
        }
    }

    /// `exchange/<worker>`: where `launch` writes its files.
    fn control(&self) -> &Path {
        self.folders.input.parent().expect("the exchange folder")
    }

    fn work(&self) -> &Path {
        &self.folders.work
    }

    fn out(&self) -> &Path {
        &self.folders.output
    }

    fn home(&self) -> PathBuf {
        self.work().join("home")
    }

    fn request(&self, harness: &str) -> RunRequest {
        let mut request = self.dispatch.request(RUN, &self.folders);
        request.harness = harness.to_owned();
        request
    }

    fn log(&self) -> PathBuf {
        self.factory.join("logs").join(format!("run-{RUN}.log"))
    }

    fn log_bytes(&self) -> Vec<u8> {
        fs::read(self.log()).unwrap_or_default()
    }

    fn log_text(&self) -> String {
        String::from_utf8_lossy(&self.log_bytes()).into_owned()
    }

    fn settings(&self, options: Options) -> SandboxSettings {
        let mut extra: Vec<(OsString, OsString)> = options
            .hooks
            .into_iter()
            .map(|(name, value)| (OsString::from(name), OsString::from(value)))
            .collect();
        if let Some(value) = std::env::var_os("LD_LIBRARY_PATH") {
            extra.push((OsString::from("LD_LIBRARY_PATH"), value));
        }
        let own = fs::metadata("/proc/self").expect("/proc/self");
        SandboxSettings {
            directory: self.factory.clone(),
            tools: options.tools.unwrap_or_else(|| self.tools.clone()),
            program: WorkerProgram {
                path: std::env::current_exe().expect("the test binary"),
                prefix: ["--exact", "factory::host_tests::stage_child", "--nocapture"]
                    .map(OsString::from)
                    .to_vec(),
                selector: StageSelector::Variable,
                extra,
            },
            harnesses: BTreeMap::from([(
                HARNESS.to_owned(),
                HarnessSpec {
                    name: HARNESS.to_owned(),
                    command: options.command,
                    model_args: Vec::new(),
                    model_after: 1,
                    environment: Vec::new(),
                    login: None,
                    rate_limit_patterns: Vec::new(),
                    login_refused_patterns: Vec::new(),
                    error_event: None,
                    home_sources: Vec::new(),
                    rewrite: Vec::new(),
                    own_folders: Vec::new(),
                    credential_files: Vec::new(),
                    cleared_caches: Vec::new(),
                },
            )]),
            operator_home: PathBuf::new(),
            home_sources: BTreeMap::new(),
            read_only: options.read_only,
            nix: NixSetting::Off,
            uid: own.uid(),
            gid: own.gid(),
            passed: std::env::vars_os().collect(),
            clock: self.clock.clone(),
            sleep: options.sleep.unwrap_or_else(|| Box::new(sleeper)),
            pack_deadline: options.pack_deadline,
        }
    }

    fn host(&self, options: Options) -> SandboxHost {
        SandboxHost::new(self.settings(options))
    }

    /// An executable script made in the scratch folder.
    fn tool_script(&self, name: &str, body: &str) -> PathBuf {
        let path = self.scratch.path().join(name);
        fs::write(&path, format!("#!/bin/sh\n{body}\n")).expect("a script");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).expect("its mode");
        path
    }

    /// The pack the run wrote out: more than an empty pack's header.
    fn packed(&self) -> bool {
        fs::metadata(self.out().join("pack")).is_ok_and(|pack| pack.len() > 12)
    }

    /// Fails with `what` and the run's log when the pack did not run, so a
    /// start that failed under load shows why.
    fn ensure_packed(&self, what: &str) -> Result<(), String> {
        ensure!(self.packed(), "{what}; the run's log:\n{}", self.log_text());
        Ok(())
    }
}

/// `start`'s run, or what it answered instead.
fn begin(host: &mut SandboxHost, request: &RunRequest) -> Result<Box<dyn WorkerRun>, String> {
    host.start(request)
        .map_err(|failure| format!("start answered {failure}, not a run"))
}

/// Asks `run` until it ends, calling `tick` between askings, for at most
/// [`WAIT_STEPS`] steps of the sleeper.
fn drive(
    run: &mut dyn WorkerRun,
    tick: &mut dyn FnMut() -> Result<(), String>,
) -> Result<RunEnd, String> {
    drive_within(WAIT_STEPS, run, tick)
}

/// [`drive`] with its own number of askings.
fn drive_within(
    steps: u32,
    run: &mut dyn WorkerRun,
    tick: &mut dyn FnMut() -> Result<(), String>,
) -> Result<RunEnd, String> {
    for _ in 0..steps {
        if let Some(end) = run.finished() {
            return Ok(end);
        }
        tick()?;
        sleeper(STEP);
    }
    Err(format!("the run had not ended after {} steps", steps))
}

/// Starts the run and asks it until it ends.
fn run_to_end(host: &mut SandboxHost, request: &RunRequest) -> Result<RunEnd, String> {
    let mut run = begin(host, request)?;
    drive(run.as_mut(), &mut || Ok(()))
}

thread_local! {
    /// The log of the latest fixture this thread made, for `ends_with`.
    static LATEST_LOG: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

/// Fails when the run ended otherwise, with the log of the thread's latest
/// fixture (redacted, as every run log is) so that a start that failed under
/// load shows why it failed.
fn ends_with(end: RunEnd, wanted: RunEnd) -> Result<(), String> {
    if end != wanted {
        return Err(format!(
            "the run ended {end:?}, not {wanted:?}; the run's log:\n{}",
            latest_log_text()
        ));
    }
    Ok(())
}

/// The log of the thread's latest fixture, or nothing when it has none.
fn latest_log_text() -> String {
    LATEST_LOG
        .with(|latest| latest.borrow().clone())
        .and_then(|path| fs::read(path).ok())
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .unwrap_or_default()
}

/// `ends_with`, and when the run ended otherwise the run's log (redacted)
/// in the message, so the failure shows why.
fn ends_with_logged(end: RunEnd, wanted: RunEnd, fixture: &Fixture) -> Result<(), String> {
    ensure!(
        end == wanted,
        "the run ended {end:?}, not {wanted:?}; the run's log:\n{}",
        fixture.log_text()
    );
    Ok(())
}

fn present(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

/// The names in `folder`, in order.
fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(folder)
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

fn read_text(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_default()
}

// A harness that waits for the test ---------------------------------------

/// A harness that stops at a gate so that a row can change the world between
/// two stages: it writes `home/ready`, waits for a line on the FIFO
/// `build/gate` (which `prepare` keeps) and exits with a status. No child
/// sleeps: it reads.
struct Gate {
    ready: PathBuf,
    fifo: PathBuf,
}

impl Gate {
    fn new(fixture: &Fixture) -> Gate {
        let build = fixture.work().join("build");
        fs::create_dir_all(&build).expect("the build folder");
        let fifo = build.join("gate");
        assert!(
            Command::new("mkfifo")
                .arg(&fifo)
                .status()
                .expect("mkfifo")
                .success()
        );
        Gate {
            ready: fixture.home().join("ready"),
            fifo,
        }
    }

    fn script(&self, status: i32) -> String {
        format!(
            ": > \"$HOME/ready\"\nread -r _gate < '{}'\nexit {status}\n",
            self.fifo.display()
        )
    }

    /// One try at writing to the gate; false while the harness has not opened
    /// it for reading yet.
    fn release(&self) -> Result<bool, String> {
        let opened = OpenOptions::new()
            .write(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(&self.fifo);
        match opened {
            Ok(mut fifo) => {
                fifo.write_all(b"go\n")
                    .map_err(|error| format!("the gate could not be written: {}", error.kind()))?;
                Ok(true)
            }
            Err(error) if error.raw_os_error() == Some(libc::ENXIO) => Ok(false),
            Err(error) => Err(format!("the gate could not be opened: {}", error.kind())),
        }
    }
}

/// Runs to the gate, calls `before_release` once the harness is there, opens
/// the gate and asks the run until it ends.
fn run_gated(
    host: &mut SandboxHost,
    request: &RunRequest,
    gate: &Gate,
    mut before_release: impl FnMut() -> Result<(), String>,
) -> Result<RunEnd, String> {
    let mut run = begin(host, request)?;
    let mut prepared = false;
    let mut released = false;
    drive(run.as_mut(), &mut || {
        if released {
            return Ok(());
        }
        if !prepared {
            if !gate.ready.exists() {
                return Ok(());
            }
            before_release()?;
            prepared = true;
        }
        released = gate.release()?;
        Ok(())
    })
}

// Processes ----------------------------------------------------------------

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty()
        && haystack
            .windows(needle.len())
            .any(|window| window == needle)
}

fn processes() -> Vec<(u32, PathBuf)> {
    fs::read_dir("/proc")
        .map(|entries| {
            entries
                .flatten()
                .filter_map(|entry| {
                    let pid = entry.file_name().to_str()?.parse::<u32>().ok()?;
                    Some((pid, entry.path()))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The processes whose command line or environment holds `marker`: a scripted
/// harness puts its marker in both (it exports it, and its script holds it).
fn marked(marker: &str) -> Vec<u32> {
    let own = std::process::id();
    processes()
        .into_iter()
        .filter(|(pid, _)| *pid != own)
        .filter(|(_, path)| {
            ["cmdline", "environ"].iter().any(|name| {
                fs::read(path.join(name)).is_ok_and(|bytes| contains(&bytes, marker.as_bytes()))
            })
        })
        .map(|(pid, _)| pid)
        .collect()
}

/// The process this test started that runs the `pack` stage's `launch` for
/// the worker whose control folder is `control`: a child of this process whose
/// environment names that folder in its `launch` words. Other tests' sandboxes
/// run beside this one, and their `launch` words name their own folders.
fn outermost_pack_process(control: &Path) -> Option<u32> {
    let own = std::process::id();
    let needle = format!("[\"launch\",\"pack\",\"{}\"", control.display());
    processes().into_iter().find_map(|(pid, path)| {
        let stat = fs::read_to_string(path.join("stat")).ok()?;
        let after_name = stat.rsplit_once(')')?.1;
        let parent: u32 = after_name.split_whitespace().nth(1)?.parse().ok()?;
        let environment = fs::read(path.join("environ")).ok()?;
        (parent == own && contains(&environment, needle.as_bytes())).then_some(pid)
    })
}

/// SIGKILLs `pid` from outside, as a signal the host did not send.
fn kill(pid: u32) -> Result<(), String> {
    let status = Command::new("/bin/sh")
        .args(["-c", "kill -KILL \"$0\"", &pid.to_string()])
        .status()
        .map_err(|error| format!("kill could not run: {}", error.kind()))?;
    ensure!(status.success(), "kill {pid} failed");
    Ok(())
}

// K-7's rows ---------------------------------------------------------------

/// `start` with a harness the host does not know: `failed:harness_failed`,
/// nothing started.
fn an_unknown_harness(tools: &Tools) -> Result<(), String> {
    let fixture = Fixture::new(tools);
    let mut host = fixture.host(scripted("exit 0"));
    // An earlier run's hand-over file, left by a dispatcher that was killed:
    // a start refused for its harness removes it too.
    fs::write(hand_over_file(&fixture), b"an earlier run's token").expect("a leftover file");
    match host.start(&fixture.request("nonesuch")) {
        Err(HostFailure::HarnessFailed) => {}
        Err(other) => return Err(format!("start answered {other}, not harness_failed")),
        Ok(_) => return Err("start returned a run".to_owned()),
    }
    ensure!(
        !present(&hand_over_file(&fixture)),
        "an earlier run's hand-over file is left"
    );
    ensure!(
        !present(&fixture.folders.input.join("request")),
        "a request was written"
    );
    ensure!(!present(&fixture.log()), "a log was opened");
    ensure!(
        !present(&fixture.control().join("info-prepare")),
        "prepare was started"
    );
    ensure!(
        !present(&fixture.out().join("run")),
        "prepare ran and wrote out/run"
    );
    Ok(())
}

/// `start` returns at once, having written the request, opened the log and
/// started `prepare`; `prepare` exiting 0 starts the harness once it is
/// complete, in the ticket's worktree, with K-3's variables; the harness's
/// exit ends the run `exited:0` after `pack`.
fn start_and_the_harness_after_prepare(tools: &Tools) -> Result<(), String> {
    let fixture = Fixture::new(tools);
    let script = "pwd -P > \"$HOME/pwd\"\necho \"$NO_COLOR\" > \"$HOME/no_color\"\n\
                  echo \"$HOME\" > \"$HOME/home\"\nexit 0\n";
    let mut host = fixture.host(scripted(script));
    let request = fixture.request(HARNESS);
    let mut run = begin(&mut host, &request)?;

    // Nothing waited for `prepare`: it has not written out/run, and the run
    // has no end.
    ensure!(
        !present(&fixture.out().join("run")),
        "start returned only after prepare had finished"
    );
    ensure!(run.finished().is_none(), "the run ended at its start");
    let written = fs::read(fixture.folders.input.join("request"))
        .map_err(|error| format!("no in/request: {}", error.kind()))?;
    let value: serde_json::Value = serde_json::from_slice(&written)
        .map_err(|_| "in/request is not the worker's request".to_owned())?;
    ensure!(value["run"] == RUN, "in/request names another run");
    let log = fs::metadata(fixture.log()).map_err(|error| format!("no log: {}", error.kind()))?;
    ensure!(
        log.is_file() && log.mode() & 0o777 == 0o600,
        "the log is not a private file"
    );

    let end = drive(run.as_mut(), &mut || Ok(()))?;
    ends_with(end, RunEnd::Exited(0))?;
    ensure!(
        read_text(&fixture.home().join("pwd")).trim() == request.worktree().to_string_lossy(),
        "the harness's working directory is not the ticket's worktree"
    );
    ensure!(
        read_text(&fixture.home().join("no_color")).trim() == "1",
        "the harness has no NO_COLOR=1"
    );
    ensure!(
        read_text(&fixture.home().join("home")).trim() == fixture.home().to_string_lossy(),
        "the harness's HOME is not the work folder's home"
    );
    fixture.ensure_packed("pack did not run after the harness")?;
    Ok(())
}

/// A stage's outermost process exits: every process of the stage is gone
/// before the end is reported, and every later asking answers the same end.
fn leftovers_are_gone_before_the_end(tools: &Tools) -> Result<(), String> {
    let fixture = Fixture::new(tools);
    let marker = format!("mh-leftover-{}", std::process::id());
    let script = format!("export MH_MARK='{marker}'\nsleep 300 &\nsleep 300 &\nexit 3\n");
    let mut host = fixture.host(scripted(&script));
    let request = fixture.request(HARNESS);
    let mut run = begin(&mut host, &request)?;
    let end = drive(run.as_mut(), &mut || Ok(()))?;
    let remaining = marked(&marker);
    ensure!(
        remaining.is_empty(),
        "the end was reported while processes {remaining:?} of the stage remained"
    );
    ends_with(end, RunEnd::Exited(3))?;
    for _ in 0..3 {
        ensure!(
            run.finished() == Some(end),
            "a later asking answered another end"
        );
    }
    fixture.ensure_packed("pack did not run after the harness")?;
    Ok(())
}

/// `prepare` exits otherwise: `failed:prepare_failed`; no later stage starts;
/// the stage's standard error is in the log.
fn prepare_fails(tools: &Tools) -> Result<(), String> {
    let fixture = Fixture::new(tools);
    fs::remove_file(fixture.folders.input.join("pack")).expect("the pack in");
    let mut host = fixture.host(scripted(": > \"$HOME/ran\""));
    let end = run_to_end(&mut host, &fixture.request(HARNESS))?;
    ends_with(end, RunEnd::Failed(HostFailure::PrepareFailed))?;
    ensure!(!present(&fixture.home().join("ran")), "the harness ran");
    ensure!(!present(&fixture.out().join("pack")), "pack ran");
    let log = fixture.log_text();
    ensure!(
        log.lines()
            .any(|line| line == "prepare: the work folder could not be made ready"),
        "the log does not hold prepare's message: {log:?}"
    );
    Ok(())
}

/// The harness cannot start: `failed:harness_failed`, and it never ran.
fn the_harness_cannot_start(tools: &Tools, how: &str) -> Result<(), String> {
    let fixture = Fixture::new(tools);
    let real_ip = fixture.tools.ip.display().to_string();
    let mut options = scripted(": > \"$HOME/ran\"");
    match how {
        "pasta cannot be started" => {
            options.tools = Some(Tools {
                pasta: PathBuf::from("/nonexistent/pasta"),
                ..fixture.tools.clone()
            });
        }
        "the host's addresses cannot be read" => {
            options.tools = Some(Tools {
                ip: fixture.tool_script("ip-reads-nothing", "exit 1"),
                ..fixture.tools.clone()
            });
        }
        "launch cannot add a rule" => {
            let body = format!(
                "for argument in \"$@\"; do\n  if [ \"$argument\" = rule ]; then exit 1; fi\ndone\n\
                 exec '{real_ip}' \"$@\""
            );
            options.tools = Some(Tools {
                ip: fixture.tool_script("ip-refuses-rules", &body),
                ..fixture.tools.clone()
            });
        }
        "pasta starts but cannot set itself up" => {
            // It never runs its command: no `launch`, no marker, no info.
            options.tools = Some(Tools {
                pasta: fixture.tool_script("pasta-fails", "echo 'pasta: no namespace' >&2\nexit 1"),
                ..fixture.tools.clone()
            });
        }
        "launch cannot open its info file" => {
            // The folder cannot be removed as a file and cannot be opened as
            // one, so `launch` fails its descriptors and writes its marker.
            fs::create_dir(fixture.control().join("info-harness")).expect("a folder");
        }
        other => return Err(format!("no such case: {other}")),
    }
    let mut host = fixture.host(options);
    let end = run_to_end(&mut host, &fixture.request(HARNESS))?;
    ends_with(end, RunEnd::Failed(HostFailure::HarnessFailed))?;
    ensure!(!present(&fixture.home().join("ran")), "the harness ran");
    if how == "launch cannot open its info file" {
        ensure!(
            present(&fixture.control().join("launch-failed-harness")),
            "launch did not fail on its info file (no marker)"
        );
    }
    Ok(())
}

/// The `launch` of `prepare` or `pack` fails its descriptors (its `info` file
/// cannot be opened, so the stage's process 1 never appears): that stage
/// fails, and the run still ends.
fn a_stage_whose_launch_fails(tools: &Tools, stage: &str) -> Result<(), String> {
    let fixture = Fixture::new(tools);
    fs::create_dir(fixture.control().join(format!("info-{stage}"))).expect("a folder");
    let mut host = fixture.host(scripted(": > \"$HOME/ran\""));
    let end = run_to_end(&mut host, &fixture.request(HARNESS))?;
    // The folder was left for `launch`, which failed on it and wrote its
    // marker: the row reaches `launch`'s own failure.
    ensure!(
        present(&fixture.control().join(format!("launch-failed-{stage}"))),
        "launch did not fail on its info file (no marker)"
    );
    match stage {
        "prepare" => {
            ends_with(end, RunEnd::Failed(HostFailure::PrepareFailed))?;
            ensure!(!present(&fixture.out().join("run")), "prepare ran");
            ensure!(!present(&fixture.home().join("ran")), "the harness ran");
        }
        _ => {
            ends_with(end, RunEnd::Failed(HostFailure::PackFailed))?;
            ensure!(
                present(&fixture.home().join("ran")),
                "the harness did not run"
            );
            ensure!(!fixture.packed(), "pack ran");
        }
    }
    Ok(())
}

/// A mask (K-11) refuses a stage before it is spawned: that stage fails as if
/// it had failed itself, and the log names the reason without a path.
fn a_mask_refuses_a_stage(tools: &Tools, stage: &str) -> Result<(), String> {
    let fixture = Fixture::new(tools);
    let mut options = scripted(": > \"$HOME/ran\"");
    let (entry, wanted) = match stage {
        // Bad from the start.
        "prepare" => {
            let entry = fixture.scratch.path().join("tools");
            fs::create_dir(&entry).expect("an entry");
            symlink("/nonexistent", entry.join(".netrc")).expect("a link");
            (entry, HostFailure::PrepareFailed)
        }
        // `prepare` makes it bad: the worker child plants a link in an entry
        // under the work folder's `cache`, which `prepare` keeps.
        "harness" => {
            let entry = fixture.work().join("cache/tools");
            fs::create_dir_all(&entry).expect("an entry");
            options
                .hooks
                .push((PLANT_HOOK, entry.join(".netrc").display().to_string()));
            (entry, HostFailure::HarnessFailed)
        }
        // The harness makes it bad, in its own writable `cache`.
        _ => {
            let entry = fixture.work().join("cache");
            fs::create_dir_all(&entry).expect("an entry");
            options.command = sh(&format!(
                ": > \"$HOME/ran\"\nln -s /nonexistent '{}'\n",
                entry.join(".netrc").display()
            ));
            (entry, HostFailure::PackFailed)
        }
    };
    options.read_only.push(entry.clone());
    let mut host = fixture.host(options);
    // "As if it had failed itself" (K-7): `start` returns a run, whose end is
    // the stage's failure; `start`'s own refusal is the unknown harness's only.
    match host.start(&fixture.request(HARNESS)) {
        Err(failure) => return Err(format!("start answered {failure}")),
        Ok(mut run) => {
            let end = drive(run.as_mut(), &mut || Ok(()))?;
            ends_with(end, RunEnd::Failed(wanted))?;
        }
    }
    ensure!(
        !present(&fixture.control().join(format!("info-{stage}"))),
        "the refused stage was spawned"
    );
    let reason = masks(std::slice::from_ref(&entry))
        .err()
        .ok_or_else(|| "the entry holds no refused name".to_owned())?
        .reason;
    let log = fixture.log_text();
    ensure!(
        log.contains(reason),
        "the log does not name the reason: {log:?}"
    );
    for path in [
        fixture.factory.display().to_string(),
        entry.display().to_string(),
    ] {
        ensure!(!log.contains(&path), "the log names a path");
    }
    match stage {
        "prepare" | "harness" => {
            ensure!(!present(&fixture.home().join("ran")), "the harness ran");
        }
        _ => ensure!(!fixture.packed(), "pack ran"),
    }
    Ok(())
}

/// The harness's sandbox exits with status `s`: `pack` runs and the run ends
/// `exited:s`. The statuses are the harness's own, 128 plus a signal's number
/// and bubblewrap's own.
fn the_harness_exits_with(tools: &Tools, command: Vec<String>, status: i32) -> Result<(), String> {
    let fixture = Fixture::new(tools);
    let mut host = fixture.host(with_command(command));
    let end = run_to_end(&mut host, &fixture.request(HARNESS))?;
    ends_with(end, RunEnd::Exited(status))?;
    fixture.ensure_packed("pack did not run after the harness")?;
    Ok(())
}

/// `pack` exits 3: `failed:not_this_run`.
fn pack_is_not_this_run(tools: &Tools) -> Result<(), String> {
    let fixture = Fixture::new(tools);
    let gate = Gate::new(&fixture);
    let mut host = fixture.host(scripted(&gate.script(0)));
    let end = run_gated(&mut host, &fixture.request(HARNESS), &gate, || {
        fs::remove_file(fixture.out().join("run")).map_err(|error| error.kind().to_string())
    })?;
    ends_with(end, RunEnd::Failed(HostFailure::NotThisRun))
}

/// `pack` cannot write `out/`: `failed:pack_failed`.
fn pack_cannot_write(tools: &Tools) -> Result<(), String> {
    let fixture = Fixture::new(tools);
    let gate = Gate::new(&fixture);
    let mut host = fixture.host(scripted(&gate.script(0)));
    let ended = run_gated(&mut host, &fixture.request(HARNESS), &gate, || {
        fs::set_permissions(fixture.out(), fs::Permissions::from_mode(0o500))
            .map_err(|error| error.kind().to_string())
    });
    let _ = fs::set_permissions(fixture.out(), fs::Permissions::from_mode(0o700));
    ends_with(ended?, RunEnd::Failed(HostFailure::PackFailed))
}

/// The `launch` of `pack` can write neither its info file nor its marker (the
/// control folder is read-only): its 125 alone is `failed:pack_failed`, not
/// the worker's fault (design checkpoint ruling).
fn pack_launch_without_a_marker(tools: &Tools) -> Result<(), String> {
    let fixture = Fixture::new(tools);
    let gate = Gate::new(&fixture);
    let mut host = fixture.host(scripted(&gate.script(0)));
    let control = fixture.control().to_owned();
    let ended = run_gated(&mut host, &fixture.request(HARNESS), &gate, || {
        fs::set_permissions(&control, fs::Permissions::from_mode(0o500))
            .map_err(|error| error.kind().to_string())
    });
    let _ = fs::set_permissions(&control, fs::Permissions::from_mode(0o700));
    ends_with(ended?, RunEnd::Failed(HostFailure::PackFailed))?;
    ensure!(
        !present(&control.join("launch-failed-pack")),
        "launch wrote its marker"
    );
    Ok(())
}

/// `pack`'s home is private and on the sandbox's own temporary folder: a work
/// folder with no `home` in it does not stop it.
fn pack_needs_no_home_in_the_work_folder(tools: &Tools) -> Result<(), String> {
    let fixture = Fixture::new(tools);
    let gate = Gate::new(&fixture);
    let mut host = fixture.host(scripted(&gate.script(0)));
    let end = run_gated(&mut host, &fixture.request(HARNESS), &gate, || {
        fs::remove_dir_all(fixture.home())
            .map_err(|error| format!("home could not be removed: {}", error.kind()))
    })?;
    ends_with(end, RunEnd::Exited(0))?;
    fixture.ensure_packed("pack did not write a pack")?;
    Ok(())
}

/// What a worker's fault leaves in `out/`: an empty pack and an empty list,
/// and the run file.
fn an_empty_pack(fixture: &Fixture) -> Result<(), String> {
    let left = names(fixture.out());
    ensure!(left == ["pack", "refs", "run"], "out/ holds {left:?}");
    for name in ["pack", "refs"] {
        let length = fs::metadata(fixture.out().join(name)).map_or(1, |metadata| metadata.len());
        ensure!(length == 0, "out/{name} is not empty");
    }
    Ok(())
}

/// `pack` is ended by a signal the host did not send, by a panic or by its
/// deadline: the worker's fault, an empty pack in `out/`, and the run ends as
/// if `pack` had succeeded.
fn pack_is_the_workers_fault(tools: &Tools, how: &str) -> Result<(), String> {
    let fixture = Fixture::new(tools);
    let hang = fixture.out().join("hang-started");
    let hook = match how {
        "it aborts" => "abort".to_owned(),
        "it panics" => "panic".to_owned(),
        _ => format!("hang:{}", hang.display()),
    };
    let mut options = scripted("exit 0");
    options.hooks.push((PACK_HOOK, hook));
    let mut host = fixture.host(options);
    let mut run = begin(&mut host, &fixture.request(HARNESS))?;
    let mut acted = false;
    let end = drive(run.as_mut(), &mut || {
        if acted || !hang.exists() {
            return Ok(());
        }
        match how {
            "a signal from outside" => {
                if let Some(pid) = outermost_pack_process(fixture.control()) {
                    kill(pid)?;
                    acted = true;
                }
            }
            _ => {
                fixture
                    .clock
                    .advance(PACK_DEADLINE + Duration::from_secs(1));
                acted = true;
            }
        }
        Ok(())
    })?;
    ends_with(end, RunEnd::Exited(0))?;
    an_empty_pack(&fixture)
}

/// A live process 1 of a namespace of its own, which a stale `info` file
/// can name as a stage's: a bubblewrap sandbox running `sleep`. Its child and
/// the process 1's number; the caller kills it.
fn a_process_one(tools: &Tools) -> Result<(std::process::Child, u32), String> {
    use std::io::{BufRead, BufReader};
    let mut child = Command::new(&tools.bwrap)
        .args([
            "--unshare-user",
            "--unshare-pid",
            "--die-with-parent",
            "--ro-bind",
            "/",
            "/",
            "--info-fd",
            "1",
            "sleep",
            "300",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("bwrap could not start: {}", error.kind()))?;
    let reader = BufReader::new(child.stdout.take().expect("bwrap's standard output"));
    let pid = reader.lines().map_while(Result::ok).find_map(|line| {
        line.split_once("\"child-pid\":")?
            .1
            .trim()
            .trim_end_matches(',')
            .parse()
            .ok()
    });
    let Some(pid) = pid else {
        let _ = child.kill();
        let _ = child.wait();
        return Err("bwrap did not name its process 1".to_owned());
    };
    let numbers = namespace_pids(pid);
    if numbers.first() != Some(&pid) || numbers.last() != Some(&1) {
        let _ = child.kill();
        let _ = child.wait();
        return Err(format!("{pid} is not a process 1: {numbers:?}"));
    }
    Ok((child, pid))
}

/// The stage's `info` and marker files of an earlier run are removed before
/// each spawn. Each file planted is one that the host would act on if it were
/// left: a stale `info-prepare` and `info-pack` name a live process 1 (it
/// would be waited for and signalled, and must survive), a stale
/// `launch-failed-harness` would end the run `harness_failed` and a stale
/// `launch-failed-pack` `pack_failed`. `launch-failed-prepare` and
/// `info-harness` are not planted: the host never reads the first, and
/// `launch` overwrites the second before the host reads it, so no row could
/// tell them apart.
fn stale_files_are_removed(tools: &Tools) -> Result<(), String> {
    let fixture = Fixture::new(tools);
    let (mut bystander, pid) = a_process_one(tools)?;
    let outcome = (|| {
        for stage in ["prepare", "pack"] {
            fs::write(
                fixture.control().join(format!("info-{stage}")),
                format!("{{\n    \"child-pid\": {pid}\n}}\n"),
            )
            .expect("an info file");
        }
        for stage in ["harness", "pack"] {
            fs::write(fixture.control().join(format!("launch-failed-{stage}")), "")
                .expect("a marker");
        }
        let mut host = fixture.host(scripted("exit 0"));
        let end = run_to_end(&mut host, &fixture.request(HARNESS))?;
        ends_with(end, RunEnd::Exited(0))?;
        fixture.ensure_packed("pack did not run")?;
        ensure!(
            proc_stat(pid).is_some_and(|stat| stat.state != 'Z'),
            "the process a stale info file named was signalled"
        );
        Ok(())
    })();
    let _ = bystander.kill();
    let _ = bystander.wait();
    outcome
}

/// A stage's outermost process leaves a marked process in its process group
/// (a tool that is a script): the group is killed and scanned, so that nothing
/// marked remains when the end is first reported, and the end is K-7's.
fn a_process_left_in_the_group(tools: &Tools, how: &str) -> Result<(), String> {
    let fixture = Fixture::new(tools);
    let marker = format!("mh-group-{}-{how}", std::process::id());
    let leave = format!("export MH_MARK='{marker}'\nsleep 300 </dev/null >/dev/null 2>&1 &\n");
    let mut options = scripted("exit 0");
    let wanted = match how {
        "pasta" => {
            let real = fixture.tools.pasta.display().to_string();
            options.tools = Some(Tools {
                pasta: fixture.tool_script("pasta-leaves", &format!("{leave}exec '{real}' \"$@\"")),
                ..fixture.tools.clone()
            });
            RunEnd::Exited(0)
        }
        _ => {
            options.tools = Some(Tools {
                bwrap: fixture.tool_script("bwrap-leaves", &format!("{leave}exit 1")),
                ..fixture.tools.clone()
            });
            RunEnd::Failed(HostFailure::PrepareFailed)
        }
    };
    let mut host = fixture.host(options);
    let mut run = begin(&mut host, &fixture.request(HARNESS))?;
    let end = drive(run.as_mut(), &mut || Ok(()))?;
    let remaining = marked(&marker);
    ensure!(
        remaining.is_empty(),
        "the end was reported while processes {remaining:?} of the stage's group remained"
    );
    ends_with(end, wanted)
}

// The log (K-10) -----------------------------------------------------------

/// The harness's standard output and error are in the run's log, line by
/// line, in a private file.
fn the_log_holds_the_harness_output(tools: &Tools) -> Result<(), String> {
    let fixture = Fixture::new(tools);
    let mut host = fixture.host(scripted("echo out-line\necho err-line >&2\nexit 0\n"));
    let end = run_to_end(&mut host, &fixture.request(HARNESS))?;
    ends_with(end, RunEnd::Exited(0))?;
    let log = fixture.log_text();
    for line in ["out-line", "err-line"] {
        ensure!(
            log.lines().any(|held| held == line),
            "the log has no line {line:?}: {log:?}"
        );
    }
    let mode = fs::metadata(fixture.log()).map_or(0, |metadata| metadata.mode() & 0o777);
    ensure!(mode == 0o600, "the log's mode is {mode:o}");
    Ok(())
}

/// Escape sequences, C1 controls and C0 controls other than newline and tab
/// are removed from the log.
fn the_log_has_no_escapes(tools: &Tools) -> Result<(), String> {
    let fixture = Fixture::new(tools);
    let script = "printf 'a\\033[31mred\\033[0mb\\n'\n\
                  printf '\\033]0;evil title\\007c\\n'\n\
                  printf 'd\\007e\\n'\n\
                  printf 'f\\302\\233g\\n'\n\
                  printf 'h\\ti\\n'\n\
                  printf 'j\\rk\\n'\n\
                  exit 0\n";
    let mut host = fixture.host(scripted(script));
    let end = run_to_end(&mut host, &fixture.request(HARNESS))?;
    ends_with(end, RunEnd::Exited(0))?;
    let bytes = fixture.log_bytes();
    ensure!(
        !bytes
            .iter()
            .any(|byte| *byte == 0x1b || (*byte < 0x20 && *byte != b'\n' && *byte != b'\t')),
        "the log holds a control character"
    );
    let text = String::from_utf8_lossy(&bytes).into_owned();
    ensure!(
        !text
            .chars()
            .any(|character| ('\u{80}'..='\u{9f}').contains(&character)),
        "the log holds a C1 control"
    );
    let lines: Vec<&str> = text.lines().collect();
    for wanted in ["aredb", "de", "fg", "h\ti", "jk"] {
        ensure!(
            lines.contains(&wanted),
            "the log has no line {wanted:?}: {lines:?}"
        );
    }
    ensure!(
        lines.contains(&"c"),
        "the title sequence is not removed whole: {lines:?}"
    );
    Ok(())
}

/// The log stops at 64 MiB with one line saying so, and the harness, which
/// goes on writing, is not blocked by it.
fn the_log_is_cut(tools: &Tools) -> Result<(), String> {
    let fixture = Fixture::new(tools);
    let mut host = fixture.host(scripted("yes xxxxxxxx | head -c 70000000\nexit 0\n"));
    let end = run_to_end(&mut host, &fixture.request(HARNESS))?;
    ends_with(end, RunEnd::Exited(0))?;
    let text = fixture.log_text();
    ensure!(
        text.ends_with(LOG_CUT_NOTICE),
        "the log does not end with the notice: {:?}",
        text.lines().next_back()
    );
    ensure!(
        text.matches(LOG_CUT_NOTICE).count() == 1,
        "the notice is not there once"
    );
    // At most 64 MiB before the notice, which is on a line of its own.
    let before = (text.len() - LOG_CUT_NOTICE.len()) as u64;
    ensure!(
        before == LOG_BOUND || before == LOG_BOUND + 1,
        "{before} bytes precede the notice, not 64 MiB"
    );
    Ok(())
}

// Standard input (K-8) -----------------------------------------------------

/// No stage reads the dispatcher's standard input, and what the harness writes
/// does not reach the dispatcher's terminal: a re-executed test child, whose
/// standard input is a pipe this test holds open and has typed into, runs a
/// run in which each stage reads a line (see [`standard_input_child`]).
fn standard_input_is_not_the_dispatchers(_tools: &Tools) -> Result<(), String> {
    let scratch = TempDir::new().expect("a scratch folder");
    let verdict = scratch.path().join("verdict");
    let out_path = scratch.path().join("stdout");
    let err_path = scratch.path().join("stderr");
    let mut child = Command::new(std::env::current_exe().expect("the test binary"))
        .args([
            "--exact",
            "factory::host_tests::standard_input_child",
            "--nocapture",
        ])
        .env(STDIN_CHILD, &verdict)
        .stdin(Stdio::piped())
        .stdout(Stdio::from(File::create(&out_path).expect("a file")))
        .stderr(Stdio::from(File::create(&err_path).expect("a file")))
        .spawn()
        .map_err(|error| format!("the child could not start: {}", error.kind()))?;
    let mut held = child.stdin.take().expect("the child's standard input");
    held.write_all(b"typed at the terminal\n")
        .map_err(|error| format!("the child's input could not be written: {}", error.kind()))?;
    let mut status = None;
    for _ in 0..WAIT_STEPS * 2 {
        if let Some(done) = child.try_wait().map_err(|error| error.kind().to_string())? {
            status = Some(done);
            break;
        }
        sleeper(STEP);
    }
    let Some(status) = status else {
        let _ = child.kill();
        let _ = child.wait();
        return Err("the child had not ended after 120 s".to_owned());
    };
    drop(held);
    let (out, err) = (read_text(&out_path), read_text(&err_path));
    ensure!(status.success(), "the child failed:\n{out}\n{err}");
    ensure!(out.contains("1 passed"), "the child ran no test:\n{out}");
    ensure!(
        fs::read_to_string(&verdict).is_ok_and(|text| text == "ok"),
        "the child left no verdict"
    );
    for text in [&out, &err] {
        ensure!(
            !text.contains("harness-says-hello") && !text.contains("harness-complains"),
            "the harness's output reached the child's own output"
        );
    }
    Ok(())
}

/// The run of the standard-input row, in a child process whose standard input
/// is a pipe held open by its parent with a line in it. The harness and the
/// `prepare` and `pack` stages each read a line: from `/dev/null` it is empty.
#[test]
fn standard_input_child() {
    let Some(verdict) = std::env::var_os(STDIN_CHILD) else {
        return;
    };
    let Some(kit) = sandbox_or_skip("factory::host_tests::standard_input_child") else {
        return;
    };
    let tools = kit.tools.clone();
    let fixture = Fixture::new(&tools);
    let seen_prepare = fixture.work().join("build/stdin-prepare");
    let seen_pack = fixture.out().join("stdin-pack");
    fs::create_dir_all(fixture.work().join("build")).expect("the build folder");
    let script = "IFS= read -r line\nprintf '[%s]' \"$line\" > \"$HOME/stdin\"\n\
                  echo harness-says-hello\necho harness-complains >&2\nexit 0\n";
    let mut options = scripted(script);
    options
        .hooks
        .push((STDIN_PREPARE_HOOK, seen_prepare.display().to_string()));
    options
        .hooks
        .push((STDIN_PACK_HOOK, seen_pack.display().to_string()));
    let mut host = fixture.host(options);
    let end = run_to_end(&mut host, &fixture.request(HARNESS)).expect("the run ends");
    assert_eq!(end, RunEnd::Exited(0));
    for (what, path) in [
        ("the harness", fixture.home().join("stdin")),
        ("prepare", seen_prepare),
        ("pack", seen_pack),
    ] {
        assert_eq!(
            fs::read_to_string(&path).ok().as_deref(),
            Some("[]"),
            "{what} read something from the dispatcher's standard input"
        );
    }
    fs::write(verdict, "ok").expect("the verdict");
}

// The table ------------------------------------------------------------------

type Row = (&'static str, Box<dyn Fn(&Tools) -> Result<(), String>>);

fn rows() -> Vec<Row> {
    fn row(name: &'static str, run: impl Fn(&Tools) -> Result<(), String> + 'static) -> Row {
        (name, Box::new(run))
    }
    let mut rows = vec![
        row(
            "K-7 start with a harness the host does not know",
            an_unknown_harness,
        ),
        row(
            "K-7 start returns at once; prepare exits 0 and the harness starts",
            start_and_the_harness_after_prepare,
        ),
        row(
            "K-7 a stage's outermost process exits: its processes are gone before the end",
            leftovers_are_gone_before_the_end,
        ),
        row("K-7 prepare exits otherwise", prepare_fails),
    ];
    for how in [
        "pasta cannot be started",
        "pasta starts but cannot set itself up",
        "the host's addresses cannot be read",
        "launch cannot add a rule",
        "launch cannot open its info file",
    ] {
        rows.push(row(
            match how {
                "pasta cannot be started" => "K-7 the harness: pasta cannot be started",
                "the host's addresses cannot be read" => {
                    "K-7 the harness: the host's addresses cannot be read"
                }
                "launch cannot add a rule" => "K-7 the harness: launch cannot add a rule",
                "pasta starts but cannot set itself up" => {
                    "K-7 the harness: pasta starts but cannot set itself up"
                }
                _ => "K-7 the harness: launch cannot open its info file",
            },
            move |tools| the_harness_cannot_start(tools, how),
        ));
    }
    rows.push(row(
        "K-7 the launch of prepare fails its descriptors",
        |tools| a_stage_whose_launch_fails(tools, "prepare"),
    ));
    rows.push(row(
        "K-7 the launch of pack fails its descriptors",
        |tools| a_stage_whose_launch_fails(tools, "pack"),
    ));
    rows.push(row("K-7 a mask refuses prepare", |tools| {
        a_mask_refuses_a_stage(tools, "prepare")
    }));
    rows.push(row("K-7 a mask refuses the harness", |tools| {
        a_mask_refuses_a_stage(tools, "harness")
    }));
    rows.push(row("K-7 a mask refuses pack", |tools| {
        a_mask_refuses_a_stage(tools, "pack")
    }));
    let statuses: [(&'static str, Vec<String>, i32); 4] = [
        ("K-7 the harness exits 0", sh("exit 0"), 0),
        ("K-7 the harness exits 7", sh("exit 7"), 7),
        (
            "K-7 the harness is killed (128 plus the signal)",
            sh("kill -KILL $$"),
            137,
        ),
        (
            "K-7 bubblewrap cannot run the harness's program",
            ["/nonexistent/harness-program", "{prompt}"]
                .map(str::to_owned)
                .to_vec(),
            1,
        ),
    ];
    for (name, command, status) in statuses {
        rows.push(row(name, move |tools| {
            the_harness_exits_with(tools, command.clone(), status)
        }));
    }
    rows.push(row("K-7 pack exits 3", pack_is_not_this_run));
    rows.push(row("K-7 pack cannot write out/", pack_cannot_write));
    rows.push(row(
        "K-7 the launch of pack can write neither its info file nor its marker",
        pack_launch_without_a_marker,
    ));
    rows.push(row(
        "K-7 pack's home is private: no home folder in the work folder",
        pack_needs_no_home_in_the_work_folder,
    ));
    for (name, how) in [
        ("K-7 pack aborts", "it aborts"),
        ("K-7 pack panics", "it panics"),
        (
            "K-7 pack is ended by a signal from outside",
            "a signal from outside",
        ),
        ("K-7 pack passes its deadline", "its deadline passes"),
    ] {
        rows.push(row(name, move |tools| {
            pack_is_the_workers_fault(tools, how)
        }));
    }
    rows.push(row(
        "K-7 info and marker files of an earlier run are removed before each spawn",
        stale_files_are_removed,
    ));
    for (name, how) in [
        ("K-7 pasta leaves a process in its group", "pasta"),
        (
            "K-7 the launch of prepare leaves a process in its group",
            "bwrap",
        ),
    ] {
        rows.push(row(name, move |tools| {
            a_process_left_in_the_group(tools, how)
        }));
    }
    rows.push(row(
        "K-10 the log holds the harness's output",
        the_log_holds_the_harness_output,
    ));
    rows.push(row("K-10 the log has no escapes", the_log_has_no_escapes));
    rows.push(row("K-10 the log is cut at 64 MiB", the_log_is_cut));
    rows.push(row(
        "K-8 no stage reads the dispatcher's standard input; none writes to its terminal",
        standard_input_is_not_the_dispatchers,
    ));
    rows
}

#[test]
fn a_run_and_its_stages() {
    let Some(kit) = sandbox_or_skip("factory::host_tests::a_run_and_its_stages") else {
        return;
    };
    let tools = kit.tools.clone();
    let mut failures = Vec::new();
    for (name, row) in rows() {
        match std::panic::catch_unwind(AssertUnwindSafe(|| row(&tools))) {
            Ok(Ok(())) => {}
            Ok(Err(reason)) => failures.push(format!("{name}: {reason}")),
            Err(_) => failures.push(format!("{name}: the row panicked")),
        }
    }
    assert!(failures.is_empty(), "rows failed:\n{}", failures.join("\n"));
}

// Ending a run and what outlives it (Task 6b) ---------------------------------
//
// K-8's table, in real sandboxes, through [`SandboxRun::end`], which
// `WorkerRun::end` delegates to. Each helper process a row starts is marked
// with a marker only that row uses, in its command line or its environment,
// so that a row can tell that nothing of it is left; every wait is a count of
// askings through the sleeper, so that a row that never sees what it waits for
// fails after 20 s instead of hanging.

/// The most askings a row gives a run, a wait or `pack_out`: 20 s.
const END_STEPS: u32 = 2_000;
/// The grace a row gives `end` when the clock is moved by hand.
const GRACE: Duration = Duration::from_secs(30);
/// The longest `end` may take to return: it never waits for anything.
const AT_ONCE: Duration = Duration::from_secs(1);
/// The variable that makes [`parent_killed_child`] run, and names the folder
/// it and its parent share.
const PARENT_CHILD: &str = "MANYHANDS_HOST_TEST_PARENT_CHILD";

/// A marker that only the row `row` uses: no row's name is the start of
/// another's.
fn marker_for(row: &str) -> String {
    format!("mh6b-{}-{row}", std::process::id())
}

fn start_run(host: &mut SandboxHost, request: &RunRequest) -> Result<SandboxRun, String> {
    host.start_run(request)
        .map_err(|failure| format!("start answered {failure}, not a run"))
}

/// Asks `run` until `file` is there. The run must not end first.
fn until_there(run: &mut SandboxRun, file: &Path) -> Result<(), String> {
    let name = file
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    for _ in 0..END_STEPS {
        if present(file) {
            return Ok(());
        }
        if let Some(end) = run.finished() {
            return Err(format!(
                "the run ended {end:?} before {name} appeared; the run's log:\n{}",
                latest_log_text()
            ));
        }
        sleeper(STEP);
    }
    Err(format!("{name} had not appeared after 20 s"))
}

/// Ends `run` and checks that the call returned at once.
fn end_at_once(run: &mut SandboxRun, grace: Duration) -> Result<(), String> {
    let began = Instant::now();
    run.end(grace);
    let took = began.elapsed();
    ensure!(took < AT_ONCE, "end took {took:?}");
    Ok(())
}

/// Asks `run` until it ends, for at most 20 s.
fn settle(run: &mut SandboxRun) -> Result<RunEnd, String> {
    drive_within(END_STEPS, run, &mut || Ok(()))
}

/// Nothing marked `marker` is left.
fn nothing_marked(marker: &str) -> Result<(), String> {
    let left = marked(marker);
    ensure!(left.is_empty(), "processes {left:?} of the run remain");
    Ok(())
}

fn lines(path: &Path) -> usize {
    read_text(path).lines().count()
}

/// A harness that marks its processes, says that it runs and waits, for at
/// most two minutes; `trap` is a line of its own for what it does with
/// signals.
fn waiting_harness(marker: &str, trap: &str) -> String {
    format!(
        "export MH_MARK='{marker}'\n{trap}\n: > \"$HOME/ready\"\nn=0\n\
         while [ $n -lt 120 ]; do sleep 1; n=$((n+1)); done\n"
    )
}

/// A harness that notes each SIGTERM and goes on.
const NOTES_TERM: &str = "trap 'echo term >> \"$HOME/terms\"' TERM";

/// A sleeper that gives the host 20 s of askings, and then ends the row's
/// `pack_out` by panicking (see [`bounded_pack_out`]); `each` is called at
/// every step.
fn budgeted(mut each: impl FnMut() + 'static) -> Option<Box<dyn FnMut(Duration)>> {
    let mut steps = 0;
    Some(Box::new(move |duration| {
        sleeper(duration);
        steps += 1;
        assert!(steps <= END_STEPS, "the host's wait had no end");
        each();
    }))
}

/// `pack_out`, which a row's own sleeper cuts off after 20 s.
fn bounded_pack_out(
    host: &mut SandboxHost,
    request: &RunRequest,
) -> Result<Result<(), HostFailure>, String> {
    std::panic::catch_unwind(AssertUnwindSafe(|| host.pack_out(request)))
        .map_err(|_| "pack_out had not returned after 20 s".to_owned())
}

/// `end` during `prepare`: it is killed, no later stage starts, the run ends
/// `failed:prepare_failed`, and the dispatcher's `pack_out` finds no `out/run`
/// and answers `not_this_run`.
fn end_during_prepare(tools: &Tools) -> Result<(), String> {
    let fixture = Fixture::new(tools);
    let marker = marker_for("prepare");
    let started = fixture.out().join("prepare-started");
    let mut options = scripted(": > \"$HOME/ran\"");
    options
        .hooks
        .push((PREPARE_HOOK, format!("hang:{}", started.display())));
    options.hooks.push(("MH_MARK", marker.clone()));
    let mut host = fixture.host(options);
    let request = fixture.request(HARNESS);
    let mut run = start_run(&mut host, &request)?;
    until_there(&mut run, &started)?;
    ensure!(
        !marked(&marker).is_empty(),
        "prepare's processes are not there to be ended"
    );
    end_at_once(&mut run, GRACE)?;
    let end = settle(&mut run)?;
    ends_with(end, RunEnd::Failed(HostFailure::PrepareFailed))?;
    nothing_marked(&marker)?;
    ensure!(
        !present(&fixture.control().join("info-harness")),
        "the harness was started"
    );
    ensure!(!present(&fixture.home().join("ran")), "the harness ran");
    ensure!(!present(&fixture.out().join("run")), "out/run was written");
    match bounded_pack_out(&mut host, &request)? {
        Err(HostFailure::NotThisRun) => Ok(()),
        other => Err(format!("pack_out answered {other:?}, not not_this_run")),
    }
}

/// `end` during `pack`: it is killed, the run ends `failed:pack_failed`, no
/// empty pack is written (a signal the host sent is not the worker's fault,
/// R-24), and the dispatcher's `pack_out` packs again.
fn end_during_pack(tools: &Tools) -> Result<(), String> {
    let fixture = Fixture::new(tools);
    let marker = marker_for("pack");
    let started = fixture.out().join("pack-started");
    let count = fixture.out().join("pack-count");
    let mut options = scripted("exit 0");
    options
        .hooks
        .push((PACK_HOOK, format!("hang-once:{}", started.display())));
    options
        .hooks
        .push((PACK_COUNT_HOOK, count.display().to_string()));
    options.hooks.push(("MH_MARK", marker.clone()));
    let mut host = fixture.host(options);
    let request = fixture.request(HARNESS);
    let mut run = start_run(&mut host, &request)?;
    until_there(&mut run, &started)?;
    ensure!(
        !marked(&marker).is_empty(),
        "pack's processes are not there to be ended"
    );
    end_at_once(&mut run, GRACE)?;
    let end = settle(&mut run)?;
    ends_with(end, RunEnd::Failed(HostFailure::PackFailed))?;
    nothing_marked(&marker)?;
    let left = names(fixture.out());
    ensure!(
        !left.iter().any(|name| name == "pack" || name == "refs"),
        "the ended pack left {left:?}: an empty pack is the worker's fault"
    );
    match bounded_pack_out(&mut host, &request)? {
        Ok(()) => {}
        other => return Err(format!("pack_out answered {other:?}, not success")),
    }
    fixture.ensure_packed("pack_out did not pack")?;
    ensure!(
        lines(&count) == 2,
        "pack ran {} times, not twice",
        lines(&count)
    );
    Ok(())
}

/// `end` after `prepare` exited 0 but before the run was asked (its outermost
/// process is a zombie that nobody has reaped): no later stage starts, and
/// the run ends `failed:prepare_failed` (K-8, `end` during `prepare`).
fn end_after_prepare_exited(tools: &Tools) -> Result<(), String> {
    let fixture = Fixture::new(tools);
    let mut host = fixture.host(scripted(": > \"$HOME/ran\""));
    let mut run = start_run(&mut host, &fixture.request(HARNESS))?;
    // `prepare`'s outermost process is the one child this thread has forked
    // and not reaped.
    let children = read_text(Path::new("/proc/thread-self/children"));
    let [prepare] = children
        .split_whitespace()
        .filter_map(|word| word.parse::<u32>().ok())
        .collect::<Vec<_>>()[..]
    else {
        return Err(format!("this thread has children {children:?}, not one"));
    };
    // Without asking the run, which would reap it and start the harness.
    ensure!(
        until(END_STEPS, || proc_stat(prepare)
            .is_some_and(|stat| stat.state == 'Z')),
        "prepare ({prepare}) had not exited after 20 s"
    );
    end_at_once(&mut run, GRACE)?;
    let end = settle(&mut run)?;
    ends_with(end, RunEnd::Failed(HostFailure::PrepareFailed))?;
    ensure!(
        !present(&fixture.control().join("info-harness")),
        "the harness was started"
    );
    ensure!(!present(&fixture.home().join("ran")), "the harness ran");
    Ok(())
}

/// `end` after pasta exited without running its command (it failed to set
/// itself up) and before the run was asked: the host sent nothing, so the
/// harness is not host-ended and K-7's row decides: `failed:harness_failed`.
fn end_after_pasta_failed(tools: &Tools) -> Result<(), String> {
    let fixture = Fixture::new(tools);
    let pid_file = fixture.scratch.path().join("pasta-pid");
    let go = fixture.scratch.path().join("pasta-go");
    let mut options = scripted(": > \"$HOME/ran\"");
    options.tools = Some(Tools {
        pasta: fixture.tool_script(
            "pasta-fails-late",
            &format!(
                "echo $$ > '{}'\nn=0\nwhile [ ! -e '{}' ] && [ $n -lt 600 ]; do\n  \
                 sleep 0.1\n  n=$((n+1))\ndone\nexit 1",
                pid_file.display(),
                go.display()
            ),
        ),
        ..fixture.tools.clone()
    });
    let mut host = fixture.host(options);
    let mut run = start_run(&mut host, &fixture.request(HARNESS))?;
    until_there(&mut run, &pid_file)?;
    // The run is not asked from here on, until pasta is a zombie.
    ensure!(
        until(END_STEPS, || read_text(&pid_file)
            .trim()
            .parse::<u32>()
            .is_ok()),
        "pasta wrote no process ID"
    );
    let pasta: u32 = read_text(&pid_file).trim().parse().map_err(|_| "no pid")?;
    fs::write(&go, "").map_err(|error| error.kind().to_string())?;
    ensure!(
        until(END_STEPS, || proc_stat(pasta)
            .is_some_and(|stat| stat.state == 'Z')),
        "pasta ({pasta}) had not exited after 20 s"
    );
    end_at_once(&mut run, GRACE)?;
    let end = settle(&mut run)?;
    ends_with(end, RunEnd::Failed(HostFailure::HarnessFailed))?;
    ensure!(!present(&fixture.home().join("ran")), "the harness ran");
    Ok(())
}

/// A host that ends a run in `prepare` for `pack_out` (with the run live) or
/// by being dropped: the run answers `failed:prepare_failed` (ruling 6b-1), at
/// every asking, with no later stage started.
fn a_host_ends_a_run_in_prepare(tools: &Tools, how: &str) -> Result<(), String> {
    let fixture = Fixture::new(tools);
    let marker = marker_for(how);
    let started = fixture.out().join("prepare-started");
    let mut options = scripted(": > \"$HOME/ran\"");
    options
        .hooks
        .push((PREPARE_HOOK, format!("hang:{}", started.display())));
    options.hooks.push(("MH_MARK", marker.clone()));
    options.sleep = budgeted(|| ());
    let mut host = fixture.host(options);
    let request = fixture.request(HARNESS);
    let mut run = start_run(&mut host, &request)?;
    until_there(&mut run, &started)?;
    if how == "prepout" {
        let answer = bounded_pack_out(&mut host, &request)?;
        // No `out/run`: `pack` answers `not_this_run`.
        ensure!(
            answer == Err(HostFailure::NotThisRun),
            "pack_out answered {answer:?}, not not_this_run"
        );
    } else {
        drop(host);
    }
    for _ in 0..20 {
        ensure!(
            run.finished() == Some(RunEnd::Failed(HostFailure::PrepareFailed)),
            "the run did not answer failed:prepare_failed"
        );
        sleeper(STEP);
    }
    nothing_marked(&marker)?;
    ensure!(
        !present(&fixture.control().join("info-harness")),
        "the harness was started"
    );
    ensure!(!present(&fixture.home().join("ran")), "the harness ran");
    Ok(())
}

/// `end` while the harness runs, one that does not hold SIGTERM off: the
/// harness's processes get SIGTERM and, with its processes gone, `pack` runs
/// as after any harness and the run ends `exited` with pasta's status (143).
fn end_during_the_harness(tools: &Tools) -> Result<(), String> {
    let fixture = Fixture::new(tools);
    let marker = marker_for("term");
    let count = fixture.out().join("pack-count");
    let mut options = scripted(&waiting_harness(&marker, ""));
    options
        .hooks
        .push((PACK_COUNT_HOOK, count.display().to_string()));
    let mut host = fixture.host(options);
    let mut run = start_run(&mut host, &fixture.request(HARNESS))?;
    until_there(&mut run, &fixture.home().join("ready"))?;
    ensure!(
        !marked(&marker).is_empty(),
        "the harness's processes are not there to be ended"
    );
    end_at_once(&mut run, GRACE)?;
    let end = settle(&mut run)?;
    ends_with(end, RunEnd::Exited(143))?;
    nothing_marked(&marker)?;
    fixture.ensure_packed("pack did not run after the harness")?;
    ensure!(lines(&count) == 1, "pack ran {} times", lines(&count));
    Ok(())
}

/// `end` while the harness runs and holds SIGTERM off (it notes it and goes
/// on): the processes get SIGTERM once; while the clock has not reached the
/// grace the run goes on; at the first asking after it the whole sandbox is
/// killed, `pack` runs, and the run ends `exited` with pasta's status (137).
fn end_after_the_grace(tools: &Tools) -> Result<(), String> {
    let fixture = Fixture::new(tools);
    let marker = marker_for("grace");
    let terms = fixture.home().join("terms");
    let count = fixture.out().join("pack-count");
    let mut options = scripted(&waiting_harness(&marker, NOTES_TERM));
    options
        .hooks
        .push((PACK_COUNT_HOOK, count.display().to_string()));
    let mut host = fixture.host(options);
    let mut run = start_run(&mut host, &fixture.request(HARNESS))?;
    until_there(&mut run, &fixture.home().join("ready"))?;
    end_at_once(&mut run, GRACE)?;
    until_there(&mut run, &terms)?;
    for _ in 0..20 {
        ensure!(
            run.finished().is_none(),
            "the run ended before the grace had passed"
        );
    }
    ensure!(
        !marked(&marker).is_empty(),
        "the harness was killed before the grace had passed"
    );
    fixture.clock.advance(GRACE + Duration::from_secs(1));
    let end = settle(&mut run)?;
    ends_with(end, RunEnd::Exited(137))?;
    nothing_marked(&marker)?;
    fixture.ensure_packed("pack did not run after the harness")?;
    ensure!(lines(&count) == 1, "pack ran {} times", lines(&count));
    ensure!(
        lines(&terms) == 1,
        "the harness got SIGTERM {} times",
        lines(&terms)
    );
    Ok(())
}

/// A second `end` changes nothing: no second SIGTERM, and a grace that is
/// shorter does not bring the kill forward.
fn a_second_end_changes_nothing(tools: &Tools) -> Result<(), String> {
    let fixture = Fixture::new(tools);
    let marker = marker_for("second");
    let terms = fixture.home().join("terms");
    let mut host = fixture.host(scripted(&waiting_harness(&marker, NOTES_TERM)));
    let mut run = start_run(&mut host, &fixture.request(HARNESS))?;
    until_there(&mut run, &fixture.home().join("ready"))?;
    end_at_once(&mut run, GRACE)?;
    until_there(&mut run, &terms)?;
    end_at_once(&mut run, Duration::ZERO)?;
    for _ in 0..100 {
        ensure!(
            run.finished().is_none(),
            "a second end ended the run before the first one's grace"
        );
        sleeper(STEP);
    }
    ensure!(
        lines(&terms) == 1,
        "the harness got SIGTERM {} times",
        lines(&terms)
    );
    ensure!(
        !marked(&marker).is_empty(),
        "the harness was killed before the first end's grace had passed"
    );
    fixture.clock.advance(GRACE + Duration::from_secs(1));
    let end = settle(&mut run)?;
    ends_with(end, RunEnd::Exited(137))?;
    nothing_marked(&marker)
}

/// An `end` after the run has ended changes nothing: the same end, no new
/// stage, `pack` run once.
fn an_end_after_the_end(tools: &Tools) -> Result<(), String> {
    let fixture = Fixture::new(tools);
    let marker = marker_for("after");
    let count = fixture.out().join("pack-count");
    let mut options = scripted(&waiting_harness(&marker, ""));
    options
        .hooks
        .push((PACK_COUNT_HOOK, count.display().to_string()));
    let mut host = fixture.host(options);
    let mut run = start_run(&mut host, &fixture.request(HARNESS))?;
    until_there(&mut run, &fixture.home().join("ready"))?;
    end_at_once(&mut run, GRACE)?;
    let end = settle(&mut run)?;
    ends_with(end, RunEnd::Exited(143))?;
    for grace in [Duration::ZERO, GRACE] {
        end_at_once(&mut run, grace)?;
        for _ in 0..20 {
            ensure!(
                run.finished() == Some(end),
                "an end after the end changed the run's end"
            );
            sleeper(STEP);
        }
    }
    ensure!(lines(&count) == 1, "pack ran {} times", lines(&count));
    ensure!(
        outermost_pack_process(fixture.control()).is_none(),
        "a stage was started after the end"
    );
    nothing_marked(&marker)
}

/// `end` before the harness's processes exist (pasta is a script that has not
/// started its command): the sandbox is killed at once, without the grace,
/// then `pack` runs and the run ends `exited` with pasta's status (137).
fn end_before_the_harness_exists(tools: &Tools) -> Result<(), String> {
    let fixture = Fixture::new(tools);
    let marker = marker_for("early");
    let started = fixture.scratch.path().join("pasta-started");
    let count = fixture.out().join("pack-count");
    let mut options = scripted(": > \"$HOME/ran\"");
    options.tools = Some(Tools {
        pasta: fixture.tool_script(
            "pasta-early",
            &format!(
                "export MH_MARK='{marker}'\n: > '{}'\nsleep 120\n",
                started.display()
            ),
        ),
        ..fixture.tools.clone()
    });
    options
        .hooks
        .push((PACK_COUNT_HOOK, count.display().to_string()));
    let mut host = fixture.host(options);
    let mut run = start_run(&mut host, &fixture.request(HARNESS))?;
    until_there(&mut run, &started)?;
    ensure!(
        !marked(&marker).is_empty(),
        "pasta's processes are not there to be ended"
    );
    end_at_once(&mut run, GRACE)?;
    // The clock stays where it is: the grace does not apply.
    let end = settle(&mut run)?;
    ends_with(end, RunEnd::Exited(137))?;
    nothing_marked(&marker)?;
    ensure!(!present(&fixture.home().join("ran")), "the harness ran");
    fixture.ensure_packed("pack did not run after the harness")?;
    ensure!(lines(&count) == 1, "pack ran {} times", lines(&count));
    Ok(())
}

/// `pack_out` with a run of the worker still live: that run is ended without
/// its own `pack` stage, its processes (here ones that hold SIGTERM off) are
/// all gone before `pack_out`'s one `pack` starts, and `pack_out` packs; the
/// ended run answers `failed:pack_failed` (the checkpoint's ruling 6b-b).
fn pack_out_with_a_live_run(tools: &Tools) -> Result<(), String> {
    let fixture = Fixture::new(tools);
    let marker = marker_for("live");
    let count = fixture.out().join("pack-count");
    let beside = Rc::new(RefCell::new(Vec::new()));
    let mut options = scripted(&waiting_harness(&marker, "trap '' TERM"));
    options
        .hooks
        .push((PACK_COUNT_HOOK, count.display().to_string()));
    options.sleep = budgeted({
        let (beside, marker, count) = (Rc::clone(&beside), marker.clone(), count.clone());
        move || {
            if present(&count) {
                let left = marked(&marker);
                if !left.is_empty() {
                    beside.borrow_mut().push(left);
                }
            }
        }
    });
    let mut host = fixture.host(options);
    let request = fixture.request(HARNESS);
    let mut run = start_run(&mut host, &request)?;
    until_there(&mut run, &fixture.home().join("ready"))?;
    let answer = bounded_pack_out(&mut host, &request)?;
    ensure!(answer == Ok(()), "pack_out answered {answer:?}");
    ensure!(
        beside.borrow().is_empty(),
        "the live run's processes {:?} were there while pack ran",
        beside.borrow()
    );
    nothing_marked(&marker)?;
    ensure!(
        lines(&count) == 1,
        "pack ran {} times, not once: the live run packed too",
        lines(&count)
    );
    fixture.ensure_packed("pack_out did not pack")?;
    // The checkpoint's ruling 6b-b: a run the host ended without its own pack
    // answers `failed:pack_failed` (the harness's stage), at once and at every
    // asking, and starts no stage.
    for _ in 0..20 {
        let end = run.finished();
        ensure!(
            end == Some(RunEnd::Failed(HostFailure::PackFailed)),
            "the live run answered {end:?}, not failed:pack_failed"
        );
        sleeper(STEP);
    }
    ensure!(
        lines(&count) == 1 && outermost_pack_process(fixture.control()).is_none(),
        "asking the ended run started its own pack"
    );
    Ok(())
}

/// `pack_out` while a live run of the worker cannot be borrowed (a call into
/// it is in progress): the run cannot be shown to have ended, so `pack_out`
/// answers `pack_failed` and runs no `pack`, and the run goes on.
fn pack_out_over_a_run_it_cannot_end(tools: &Tools) -> Result<(), String> {
    let fixture = Fixture::new(tools);
    let marker = marker_for("borrowed");
    let count = fixture.out().join("pack-count");
    let mut options = scripted(&waiting_harness(&marker, ""));
    options
        .hooks
        .push((PACK_COUNT_HOOK, count.display().to_string()));
    options.sleep = budgeted(|| ());
    let mut host = fixture.host(options);
    let request = fixture.request(HARNESS);
    let mut run = start_run(&mut host, &request)?;
    until_there(&mut run, &fixture.home().join("ready"))?;
    let answer = run.while_borrowed(|| bounded_pack_out(&mut host, &request))?;
    ensure!(
        answer == Err(HostFailure::PackFailed),
        "pack_out answered {answer:?}, not pack_failed"
    );
    ensure!(!present(&count), "pack ran over a run that was not ended");
    ensure!(
        !marked(&marker).is_empty(),
        "the run's processes were ended by a pack_out that gave up"
    );
    Ok(())
}

/// `pack_out` answers as K-7 has them: success, `pack_failed` when `out/`
/// cannot be written, `not_this_run` when `out/run` names no run.
fn pack_out_answers(tools: &Tools) -> Result<(), String> {
    let fixture = Fixture::new(tools);
    let mut options = scripted("exit 0");
    options.sleep = budgeted(|| ());
    let mut host = fixture.host(options);
    let request = fixture.request(HARNESS);
    ends_with(run_to_end(&mut host, &request)?, RunEnd::Exited(0))?;
    fs::remove_file(fixture.out().join("pack")).map_err(|error| error.kind().to_string())?;
    let answer = bounded_pack_out(&mut host, &request)?;
    ensure!(
        answer == Ok(()),
        "pack_out answered {answer:?}, not success"
    );
    fixture.ensure_packed("pack_out did not pack")?;

    fs::set_permissions(fixture.out(), fs::Permissions::from_mode(0o500))
        .map_err(|error| error.kind().to_string())?;
    let answer = bounded_pack_out(&mut host, &request);
    let _ = fs::set_permissions(fixture.out(), fs::Permissions::from_mode(0o700));
    ensure!(
        answer? == Err(HostFailure::PackFailed),
        "pack_out did not answer pack_failed for an out/ it cannot write"
    );

    fs::remove_file(fixture.out().join("run")).map_err(|error| error.kind().to_string())?;
    let answer = bounded_pack_out(&mut host, &request)?;
    ensure!(
        answer == Err(HostFailure::NotThisRun),
        "pack_out answered {answer:?}, not not_this_run"
    );
    Ok(())
}

/// A `pack` that hangs on a FIFO (nothing ever writes to it) is ended by
/// `pack_out`'s deadline, shortened here to 30 s of the injected clock, which
/// the row moves only once `pack` hangs: the worker's fault, so an empty pack
/// goes out and the answer is success.
fn pack_out_has_a_deadline(tools: &Tools) -> Result<(), String> {
    let fixture = Fixture::new(tools);
    let marker = marker_for("fifo");
    let request = fixture.request(HARNESS);
    // A run first, so that `out/run` names it.
    let mut first = fixture.host(scripted("exit 0"));
    ends_with(run_to_end(&mut first, &request)?, RunEnd::Exited(0))?;
    drop(first);

    let fifo = fixture.out().join("hang-fifo");
    let made = Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .map_err(|error| format!("mkfifo could not run: {}", error.kind()))?;
    ensure!(made.success(), "mkfifo failed");
    let started = fixture.out().join("hang-fifo.started");
    let deadline = Duration::from_secs(30);
    let advanced = Rc::new(Cell::new(Duration::ZERO));
    let mut options = scripted("exit 0");
    options.pack_deadline = deadline;
    options
        .hooks
        .push((PACK_HOOK, format!("fifo:{}", fifo.display())));
    options.hooks.push(("MH_MARK", marker.clone()));
    // One second a step, and only while the hung `pack` is still there, so
    // that what is advanced is the time `pack_out` took to end it.
    options.sleep = budgeted({
        let (clock, advanced) = (Arc::clone(&fixture.clock), Rc::clone(&advanced));
        let marker = marker.clone();
        move || {
            if present(&started) && !marked(&marker).is_empty() {
                clock.advance(Duration::from_secs(1));
                advanced.set(advanced.get() + Duration::from_secs(1));
            }
        }
    });
    let mut host = fixture.host(options);
    let answer = bounded_pack_out(&mut host, &request)?;
    ensure!(
        answer == Ok(()),
        "pack_out answered {answer:?}, not success"
    );
    ensure!(
        advanced.get() >= deadline,
        "pack was ended after {:?}, before its deadline of {deadline:?}",
        advanced.get()
    );
    // And within a few steps of it: a host that ignored the settings'
    // deadline would take far longer.
    ensure!(
        advanced.get() <= deadline + Duration::from_secs(10),
        "pack was ended after {:?}, long after its deadline of {deadline:?}",
        advanced.get()
    );
    nothing_marked(&marker)?;
    an_empty_pack(&fixture)
}

/// The host is dropped while a run of it lives: every live sandbox is killed
/// and reaped (pasta's process entry is gone, not a zombie), nothing of the
/// sandbox remains, and the run answers `failed:pack_failed` without starting
/// a stage (the checkpoint's ruling 6b-b).
fn the_host_is_dropped(tools: &Tools) -> Result<(), String> {
    let fixture = Fixture::new(tools);
    let marker = marker_for("dropped");
    let pid_file = fixture.scratch.path().join("pasta-pid");
    let real = fixture.tools.pasta.display().to_string();
    let count = fixture.out().join("pack-count");
    let mut options = scripted(&waiting_harness(&marker, ""));
    options.tools = Some(Tools {
        pasta: fixture.tool_script(
            "pasta-pid",
            &format!("echo $$ > '{}'\nexec '{real}' \"$@\"", pid_file.display()),
        ),
        ..fixture.tools.clone()
    });
    options
        .hooks
        .push((PACK_COUNT_HOOK, count.display().to_string()));
    let mut host = fixture.host(options);
    let mut run = start_run(&mut host, &fixture.request(HARNESS))?;
    until_there(&mut run, &fixture.home().join("ready"))?;
    let pasta: u32 = read_text(&pid_file)
        .trim()
        .parse()
        .map_err(|_| "pasta's process ID was not written".to_owned())?;
    ensure!(
        !marked(&marker).is_empty(),
        "the sandbox's processes are not there to be killed"
    );
    drop(host);
    ensure!(
        proc_stat(pasta).is_none(),
        "pasta ({pasta}) was not killed and reaped by the dropped host"
    );
    ensure!(
        until(500, || marked(&marker).is_empty()),
        "processes {:?} of the dropped host's sandbox remain",
        marked(&marker)
    );
    // The checkpoint's ruling 6b-b: the run whose host was dropped answers
    // `failed:pack_failed` (it was in its harness's stage) at once and at
    // every asking, and starts no stage of a host that is gone.
    for _ in 0..20 {
        let end = run.finished();
        ensure!(
            end == Some(RunEnd::Failed(HostFailure::PackFailed)),
            "the dropped host's run answered {end:?}, not failed:pack_failed"
        );
        sleeper(STEP);
    }
    ensure!(
        !present(&count) && outermost_pack_process(fixture.control()).is_none(),
        "the dropped host's run started its pack"
    );
    drop(run);
    Ok(())
}

/// A pasta that is killed from outside while `launch` still runs (here blocked
/// in an `ip` that waits): `launch` ends by itself, without the host asked,
/// and when the host is asked the run ends with nothing of it left and the
/// harness never having run.
fn pasta_is_killed_while_launch_runs(tools: &Tools) -> Result<(), String> {
    let fixture = Fixture::new(tools);
    let marker = marker_for("launch");
    let blocked = fixture.scratch.path().join("ip-blocked");
    let pid_file = fixture.scratch.path().join("pasta-pid");
    let real_ip = fixture.tools.ip.display().to_string();
    let real_pasta = fixture.tools.pasta.display().to_string();
    let mut options = scripted(": > \"$HOME/ran\"");
    options.tools = Some(Tools {
        ip: fixture.tool_script(
            "ip-blocks",
            &format!(
                "for argument in \"$@\"; do\n  if [ \"$argument\" = rule ]; then\n    \
                 export MH_MARK='{marker}'\n    : > '{}'\n    sleep 120\n    exit 1\n  fi\n\
                 done\nexec '{real_ip}' \"$@\"",
                blocked.display()
            ),
        ),
        pasta: fixture.tool_script(
            "pasta-pid",
            &format!(
                "echo $$ > '{}'\nexec '{real_pasta}' \"$@\"",
                pid_file.display()
            ),
        ),
        ..fixture.tools.clone()
    });
    let mut host = fixture.host(options);
    let mut run = start_run(&mut host, &fixture.request(HARNESS))?;
    until_there(&mut run, &blocked)?;
    let pasta: u32 = read_text(&pid_file)
        .trim()
        .parse()
        .map_err(|_| "pasta's process ID was not written".to_owned())?;
    let launch = launch_of(fixture.control(), "harness", pasta)
        .ok_or_else(|| "no launch runs under pasta".to_owned())?;
    kill(pasta)?;
    // The host is not asked: `launch` must end because its parent did.
    ensure!(
        until(500, || !alive(launch)),
        "launch ({launch}) outlived its pasta"
    );
    settle(&mut run)?;
    nothing_marked(&marker)?;
    ensure!(!present(&fixture.home().join("ran")), "the harness ran");
    Ok(())
}

/// Whether `pid` runs (a zombie does not).
fn alive(pid: u32) -> bool {
    proc_stat(pid).is_some_and(|stat| stat.state != 'Z')
}

/// The `launch` of `stage` that is a child of `parent`: the process whose
/// environment holds `launch`'s words for the worker whose control folder is
/// `control`.
fn launch_of(control: &Path, stage: &str, parent: u32) -> Option<u32> {
    let needle = format!("[\"launch\",\"{stage}\",\"{}\"", control.display());
    processes().into_iter().find_map(|(pid, path)| {
        let environment = fs::read(path.join("environ")).ok()?;
        (proc_stat(pid)?.parent == parent && contains(&environment, needle.as_bytes()))
            .then_some(pid)
    })
}

/// The process group, session and terminal of `pid`.
fn terminal_ties(pid: u32) -> Option<(u32, u32, i64)> {
    let text = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let fields: Vec<&str> = text.rsplit_once(')')?.1.split_whitespace().collect();
    Some((
        fields.get(2)?.parse().ok()?,
        fields.get(3)?.parse().ok()?,
        fields.get(4)?.parse().ok()?,
    ))
}

/// The terminal's Ctrl-C reaches no sandbox. It is sent to the foreground
/// process group of the dispatcher's terminal, so a stage must be outside the
/// dispatcher's group, and the harness, which bubblewrap puts in a session of
/// its own, must have no terminal either.
fn ctrl_c_reaches_no_sandbox(tools: &Tools) -> Result<(), String> {
    let fixture = Fixture::new(tools);
    let marker = marker_for("tty");
    let pid_file = fixture.scratch.path().join("pasta-pid");
    let real = fixture.tools.pasta.display().to_string();
    let mut options = scripted(&waiting_harness(&marker, ""));
    options.tools = Some(Tools {
        pasta: fixture.tool_script(
            "pasta-pid",
            &format!("echo $$ > '{}'\nexec '{real}' \"$@\"", pid_file.display()),
        ),
        ..fixture.tools.clone()
    });
    let mut host = fixture.host(options);
    let mut run = start_run(&mut host, &fixture.request(HARNESS))?;
    until_there(&mut run, &fixture.home().join("ready"))?;
    let (own_group, own_session, _) =
        terminal_ties(std::process::id()).ok_or_else(|| "no stat for this process".to_owned())?;
    let pasta: u32 = read_text(&pid_file)
        .trim()
        .parse()
        .map_err(|_| "pasta's process ID was not written".to_owned())?;
    let (group, _, _) = terminal_ties(pasta).ok_or_else(|| "pasta is gone".to_owned())?;
    ensure!(
        group != own_group,
        "pasta is in the dispatcher's process group"
    );
    // The harness's own processes (they exported the marker), not pasta's or
    // bubblewrap's, whose words only quote the script.
    let harness = exported(&marker);
    ensure!(!harness.is_empty(), "the harness's processes are not there");
    for pid in harness {
        // A process of the loop may end between the two looks.
        let Some((group, session, terminal)) = terminal_ties(pid) else {
            continue;
        };
        ensure!(
            group != own_group && session != own_session && terminal == 0,
            "harness process {pid} is in group {group}, session {session}, terminal {terminal}: \
             the dispatcher's are {own_group} and {own_session}"
        );
    }
    Ok(())
}

/// The dispatcher is killed (SIGKILL, as a crash is) while its sandbox runs:
/// no process of the worker remains. The dispatcher is a re-executed test
/// child, [`parent_killed_child`], which starts a run, writes pasta's process
/// ID and says that the harness runs; this row kills it and waits, through the
/// sleeper, up to 5 s for pasta and everything marked to go.
fn the_dispatcher_is_killed(_tools: &Tools) -> Result<(), String> {
    let scratch = TempDir::new().expect("a scratch folder");
    let dir = scratch.path().join("shared");
    fs::create_dir(&dir).expect("the shared folder");
    let marker = marker_for("parent");
    fs::write(dir.join("marker"), &marker).expect("the marker");
    let out_path = dir.join("stdout");
    let err_path = dir.join("stderr");
    let mut child = Command::new(std::env::current_exe().expect("the test binary"))
        .args([
            "--exact",
            "factory::host_tests::parent_killed_child",
            "--nocapture",
        ])
        .env(PARENT_CHILD, &dir)
        // The child's folders are under the scratch folder, and go with it.
        .env("TMPDIR", scratch.path())
        .stdin(Stdio::null())
        .stdout(Stdio::from(File::create(&out_path).expect("a file")))
        .stderr(Stdio::from(File::create(&err_path).expect("a file")))
        .spawn()
        .map_err(|error| format!("the child could not start: {}", error.kind()))?;
    let outcome = (|| {
        let ready = dir.join("ready");
        let mut running = false;
        for _ in 0..WAIT_STEPS {
            if present(&ready) {
                running = true;
                break;
            }
            if let Some(status) = child.try_wait().map_err(|error| error.kind().to_string())? {
                return Err(format!(
                    "the child ended ({status}) before its harness ran:\n{}\n{}",
                    read_text(&out_path),
                    read_text(&err_path)
                ));
            }
            sleeper(STEP);
        }
        ensure!(running, "the child's harness did not run within 60 s");
        let pasta: u32 = read_text(&dir.join("pasta-pid"))
            .trim()
            .parse()
            .map_err(|_| "the child wrote no pasta process ID".to_owned())?;
        ensure!(
            !marked(&marker).is_empty(),
            "the child's sandbox is not there to outlive it"
        );
        child
            .kill()
            .map_err(|error| format!("the child could not be killed: {}", error.kind()))?;
        child
            .wait()
            .map_err(|error| format!("the child could not be reaped: {}", error.kind()))?;
        ensure!(
            until(500, || !alive(pasta) && marked(&marker).is_empty()),
            "after the dispatcher was killed, pasta ({pasta}) runs: {}; processes {:?} remain",
            alive(pasta),
            marked(&marker)
        );
        Ok(())
    })();
    let _ = child.kill();
    let _ = child.wait();
    outcome
}

/// The dispatcher of [`the_dispatcher_is_killed`]: starts a run whose harness
/// waits, and keeps asking it until it is killed (or 60 s have passed).
#[test]
fn parent_killed_child() {
    let Some(dir) = std::env::var_os(PARENT_CHILD) else {
        return;
    };
    let dir = PathBuf::from(dir);
    let Some(kit) = sandbox_or_skip("factory::host_tests::parent_killed_child") else {
        return;
    };
    let marker = fs::read_to_string(dir.join("marker")).expect("the marker");
    let fixture = Fixture::new(&kit.tools);
    let real = kit.tools.pasta.display().to_string();
    let mut options = scripted(&waiting_harness(&marker, ""));
    options.tools = Some(Tools {
        pasta: fixture.tool_script(
            "pasta-pid",
            &format!(
                "echo $$ > '{}'\nexec '{real}' \"$@\"",
                dir.join("pasta-pid").display()
            ),
        ),
        ..kit.tools.clone()
    });
    let mut host = fixture.host(options);
    let mut run = start_run(&mut host, &fixture.request(HARNESS)).expect("a run");
    let ready = fixture.home().join("ready");
    let mut told = false;
    for _ in 0..WAIT_STEPS {
        let _ = run.finished();
        if !told && present(&ready) {
            fs::write(dir.join("ready"), "").expect("the readiness file");
            told = true;
        }
        sleeper(STEP);
    }
}

fn end_rows() -> Vec<Row> {
    fn row(name: &'static str, run: impl Fn(&Tools) -> Result<(), String> + 'static) -> Row {
        (name, Box::new(run))
    }
    vec![
        row("K-8 end during prepare", end_during_prepare),
        row("K-8 end during pack", end_during_pack),
        row(
            "K-8 end after prepare exited, before the run was asked",
            end_after_prepare_exited,
        ),
        row(
            "K-8 end after pasta failed to set itself up leaves harness_failed",
            end_after_pasta_failed,
        ),
        row(
            "K-8 pack_out with a live run in prepare: prepare_failed",
            |tools| a_host_ends_a_run_in_prepare(tools, "prepout"),
        ),
        row(
            "K-8 the host dropped with a run in prepare: prepare_failed",
            |tools| a_host_ends_a_run_in_prepare(tools, "prepdrop"),
        ),
        row(
            "K-8 end while the harness runs: SIGTERM, then pack",
            end_during_the_harness,
        ),
        row(
            "K-8 end while the harness holds SIGTERM off: killed after the grace",
            end_after_the_grace,
        ),
        row(
            "K-8 end before the harness's processes exist",
            end_before_the_harness_exists,
        ),
        row(
            "K-8 a second end changes nothing",
            a_second_end_changes_nothing,
        ),
        row(
            "K-8 an end after the end changes nothing",
            an_end_after_the_end,
        ),
        row(
            "K-8 pack_out with a live run ends it and packs once",
            pack_out_with_a_live_run,
        ),
        row(
            "K-8 pack_out over a run it cannot borrow answers pack_failed",
            pack_out_over_a_run_it_cannot_end,
        ),
        row(
            "K-8 pack_out answers success, pack_failed and not_this_run",
            pack_out_answers,
        ),
        row(
            "K-8 pack_out's deadline ends a pack stuck on a FIFO",
            pack_out_has_a_deadline,
        ),
        row(
            "K-8 the dispatcher is killed: no process of the worker remains",
            the_dispatcher_is_killed,
        ),
        row(
            "K-8 pasta is killed while launch runs",
            pasta_is_killed_while_launch_runs,
        ),
        row(
            "K-8 the terminal's Ctrl-C reaches no sandbox",
            ctrl_c_reaches_no_sandbox,
        ),
        row(
            "K-8 the host is dropped: every live sandbox is killed and reaped",
            the_host_is_dropped,
        ),
    ]
}

#[test]
fn nothing_outlives_a_run() {
    let Some(kit) = sandbox_or_skip("factory::host_tests::nothing_outlives_a_run") else {
        return;
    };
    let tools = kit.tools.clone();
    let mut failures = Vec::new();
    for (name, row) in end_rows() {
        match std::panic::catch_unwind(AssertUnwindSafe(|| row(&tools))) {
            Ok(Ok(())) => {}
            Ok(Err(reason)) => failures.push(format!("{name}: {reason}")),
            Err(_) => failures.push(format!("{name}: the row panicked")),
        }
    }
    assert!(failures.is_empty(), "rows failed:\n{}", failures.join("\n"));
}

// The design checkpoint (Task 6a, Step 2) ------------------------------------
//
// Design F-15's experiments 1 to 3 and 6 to 10, U-6 and U-7, repeated in real
// sandboxes built by `sandbox::command` and started here, without the host:
// each row shows the fact a mechanism of design Part D or Part B rests on.
// Where a row's claim could be untrue on another machine, a control variant
// shows that the row can fail. DNS and outbound connections need the
// internet and are records of the Task 6a report, not rows (R-21).

/// The variable that makes [`experiment_child`] run: a JSON object with the
/// `action`, the `result` file and the action's own fields.
const EXPERIMENT: &str = "MANYHANDS_HOST_TEST_EXPERIMENT";
/// The worker program inside every sandbox.
const PROGRAM_INSIDE: &str = "/run/manyhands/bin/manyhands-cli";

/// What a harness-shaped sandbox's experiment runs inside: the test binary,
/// read-only at the program's path (F-15 8), doing what [`EXPERIMENT`] says.
#[test]
fn experiment_child() {
    let Some(json) = std::env::var_os(EXPERIMENT) else {
        return;
    };
    let asked: serde_json::Value =
        serde_json::from_str(&json.to_string_lossy()).expect("the experiment is JSON");
    let result = PathBuf::from(asked["result"].as_str().expect("a result file"));
    let text = |key: &str| asked[key].as_str().unwrap_or_default().to_owned();
    match asked["action"].as_str().unwrap_or_default() {
        "connect" => {
            let mut lines = String::new();
            for target in asked["targets"].as_array().cloned().unwrap_or_default() {
                let target = target.as_str().unwrap_or_default().to_owned();
                let outcome = match inside_address(&target) {
                    Some(address) => connect_outcome(std::net::TcpStream::connect_timeout(
                        &address,
                        Duration::from_secs(1),
                    )),
                    None => "no-address".to_owned(),
                };
                lines.push_str(&format!("{target} {outcome}\n"));
            }
            let _ = fs::write(&result, lines);
        }
        "listen" => {
            let port: u16 = text("port").parse().unwrap_or(0);
            let listener = std::net::TcpListener::bind(("::", port))
                .or_else(|_| std::net::TcpListener::bind(("0.0.0.0", port)));
            let Ok(listener) = listener else {
                let _ = fs::write(&result, "no-listener\n");
                std::process::exit(0);
            };
            let _ = listener.set_nonblocking(true);
            let _ = fs::write(&result, "listening\n");
            for _ in 0..500 {
                if listener.accept().is_ok() {
                    let _ = fs::write(&result, "listening\naccepted\n");
                }
                std::thread::sleep(STEP);
            }
        }
        "keyring" => {
            use super::process::{KeyringCall, keyring_call};
            let mut lines = String::new();
            for call in [
                KeyringCall::Keyctl,
                KeyringCall::AddKey,
                KeyringCall::RequestKey,
            ] {
                let answer = match keyring_call(call) {
                    Ok(()) => "ok".to_owned(),
                    Err(error) if error.raw_os_error() == Some(libc::EPERM) => "eperm".to_owned(),
                    Err(error) => format!("errno-{}", error.raw_os_error().unwrap_or(0)),
                };
                lines.push_str(&format!("{} {answer}\n", call.name()));
            }
            let _ = fs::write(&result, lines);
        }
        "git" => {
            let _ = fs::write(&result, "opening\n");
            let opened = git2::Repository::open(text("repository"))
                .and_then(|repository| repository.config().map(|_| ()));
            let _ = fs::write(&result, format!("opening\nreturned {}\n", opened.is_ok()));
        }
        other => {
            let _ = fs::write(&result, format!("no such action {other}\n"));
        }
    }
    std::process::exit(0);
}

/// `target` as an address inside the sandbox: `gateway:<port>` is the
/// namespace's default IPv4 gateway, and an IPv6 address written with `%` is
/// given the first interface that is not loopback as its scope.
fn inside_address(target: &str) -> Option<std::net::SocketAddr> {
    use std::net::{Ipv4Addr, SocketAddr, SocketAddrV6};
    if let Some(port) = target.strip_prefix("gateway:") {
        let routes = fs::read_to_string("/proc/net/route").ok()?;
        let gateway = routes.lines().skip(1).find_map(|line| {
            let fields: Vec<&str> = line.split_whitespace().collect();
            (fields.get(1) == Some(&"00000000"))
                .then(|| u32::from_str_radix(fields.get(2)?, 16).ok())
                .flatten()
        })?;
        return Some(SocketAddr::from((
            Ipv4Addr::from(gateway.swap_bytes()),
            port.parse().ok()?,
        )));
    }
    if let Some((address, port)) = target
        .strip_prefix('[')
        .and_then(|rest| rest.split_once("%]:"))
    {
        let interfaces = fs::read_to_string("/proc/net/if_inet6").ok()?;
        let scope = interfaces.lines().find_map(|line| {
            let fields: Vec<&str> = line.split_whitespace().collect();
            (fields.get(5) != Some(&"lo"))
                .then(|| u32::from_str_radix(fields.get(1)?, 16).ok())
                .flatten()
        })?;
        return Some(SocketAddr::V6(SocketAddrV6::new(
            address.parse().ok()?,
            port.parse().ok()?,
            0,
            scope,
        )));
    }
    target.parse().ok()
}

fn connect_outcome(connected: std::io::Result<std::net::TcpStream>) -> String {
    match connected {
        Ok(_) => "ok".to_owned(),
        Err(error) => match error.raw_os_error() {
            Some(libc::EACCES) => "eacces".to_owned(),
            Some(libc::ECONNREFUSED) => "refused".to_owned(),
            Some(libc::ENETUNREACH | libc::EHOSTUNREACH) => "unreachable".to_owned(),
            _ if error.kind() == std::io::ErrorKind::TimedOut => "timeout".to_owned(),
            Some(code) => format!("errno-{code}"),
            None => format!("{:?}", error.kind()),
        },
    }
}

/// A worker's folders, its control folder and the tools, for sandboxes this
/// test starts itself.
struct Lab {
    root: TempDir,
    tools: Tools,
    work: PathBuf,
    control: PathBuf,
    mounts: super::sandbox::WorkerMounts,
}

/// What one sandbox of a row differs in.
#[derive(Default)]
struct Sandboxed {
    blocked: Vec<super::sandbox::Blocked>,
    read_only: Vec<PathBuf>,
    resolv: Option<PathBuf>,
    extra: Vec<(OsString, OsString)>,
}

impl Lab {
    fn new(tools: &Tools) -> Lab {
        use super::sandbox::{Mount, WorkerMounts};
        let root = TempDir::new().expect("a scratch folder");
        let work = root.path().join("workers/w");
        for folder in ["repo", "data", "home", "build", "cache"] {
            fs::create_dir_all(work.join(folder)).expect("a work folder");
        }
        let control = root.path().join("exchange/w");
        for folder in ["in", "out"] {
            fs::create_dir_all(control.join(folder)).expect("an exchange folder");
        }
        fs::write(control.join("resolv.conf"), "nameserver 198.18.0.53\n").expect("resolv.conf");
        let mount = |path: PathBuf| Mount {
            source: path.clone(),
            target: path,
        };
        let mounts = WorkerMounts {
            work: mount(work.clone()),
            input: mount(control.join("in")),
            output: mount(control.join("out")),
        };
        Lab {
            root,
            tools: tools.clone(),
            work,
            control,
            mounts,
        }
    }

    fn home(&self) -> PathBuf {
        self.work.join("home")
    }

    fn out(&self) -> PathBuf {
        self.control.join("out")
    }

    /// The canonical `ip`, which the sandbox sees in the Nix store.
    fn ip(&self) -> PathBuf {
        fs::canonicalize(&self.tools.ip).unwrap_or_else(|_| self.tools.ip.clone())
    }

    fn command(
        &self,
        shape: super::sandbox::Shape,
        inner: &[OsString],
        how: &Sandboxed,
    ) -> super::sandbox::SandboxCommand {
        use super::sandbox::{SandboxSpec, Shape, command};
        let mut extra = how.extra.clone();
        if let Some(value) = std::env::var_os("LD_LIBRARY_PATH") {
            extra.push((OsString::from("LD_LIBRARY_PATH"), value));
        }
        let program = WorkerProgram {
            path: std::env::current_exe().expect("the test binary"),
            prefix: ["--exact", "factory::host_tests::stage_child", "--nocapture"]
                .map(OsString::from)
                .to_vec(),
            selector: StageSelector::Variable,
            extra,
        };
        let own = fs::metadata("/proc/self").expect("/proc/self");
        let passed: Vec<(OsString, OsString)> = std::env::vars_os().collect();
        let masks = masks(&how.read_only).expect("no refused name");
        let chdir = match shape {
            Shape::Harness => self.work.join("repo"),
            Shape::Prepare | Shape::Pack | Shape::Login => self.work.clone(),
        };
        let spec = SandboxSpec {
            shape,
            tools: &self.tools,
            program: &program,
            mounts: &self.mounts,
            control: &self.control,
            read_only: &how.read_only,
            masks: &masks,
            nix_daemon: false,
            resolv_target: how.resolv.as_deref(),
            blocked: &how.blocked,
            chdir: &chdir,
            uid: own.uid(),
            gid: own.gid(),
            passed: &passed,
            sources: &[],
            login: None,
            profile: &[],
        };
        command(&spec, inner)
    }

    /// A harness-shaped sandbox running `inner`, with the host's addresses
    /// prohibited and `resolv.conf` bound where `/etc/resolv.conf` leads.
    fn harness(&self, inner: &[OsString], extra: Vec<(OsString, OsString)>) -> Started {
        let how = Sandboxed {
            blocked: host_blocked(&self.tools.ip),
            resolv: Some(super::sandbox::resolv_target(Path::new("/etc/resolv.conf"))),
            extra,
            ..Sandboxed::default()
        };
        self.start(&self.command(super::sandbox::Shape::Harness, inner, &how))
    }

    /// Starts `command` as the host would: its own process group, standard
    /// input `/dev/null`, its output into `<root>/output-<n>`.
    fn start(&self, command: &super::sandbox::SandboxCommand) -> Started {
        use std::os::unix::process::CommandExt;
        let output = self
            .root
            .path()
            .join(format!("output-{}", names(self.root.path()).len()));
        let file = File::create(&output).expect("an output file");
        let child = Command::new(&command.program)
            .args(&command.args)
            .env_clear()
            .envs(command.env.iter().map(|(name, value)| (name, value)))
            .stdin(Stdio::null())
            .stdout(Stdio::from(file.try_clone().expect("the file again")))
            .stderr(Stdio::from(file))
            .process_group(0)
            .spawn()
            .expect("the sandbox's first process starts");
        Started { child, output }
    }

    /// A harness running the experiment child with `asked` (to which the
    /// result file is added), until it ends; the result's text.
    fn experiment(&self, mut asked: serde_json::Value) -> Result<String, String> {
        let result = self.home().join("result");
        asked["result"] = serde_json::Value::from(result.display().to_string());
        let mut started = self.harness(
            &experiment_inner(),
            vec![(
                OsString::from(EXPERIMENT),
                OsString::from(asked.to_string()),
            )],
        );
        let status = started.wait()?;
        ensure!(
            status.code() == Some(0),
            "the experiment's sandbox ended {status:?}: {}",
            started.output_text()
        );
        Ok(read_text(&result))
    }
}

fn experiment_inner() -> Vec<OsString> {
    [
        PROGRAM_INSIDE,
        "--exact",
        "factory::host_tests::experiment_child",
        "--nocapture",
    ]
    .map(OsString::from)
    .to_vec()
}

fn sh_inner(script: &str) -> Vec<OsString> {
    ["/bin/sh", "-c", script].map(OsString::from).to_vec()
}

/// A sandbox's first process (pasta, or `launch`) as the test started it.
struct Started {
    child: std::process::Child,
    output: PathBuf,
}

impl Started {
    fn pid(&self) -> u32 {
        self.child.id()
    }

    fn output_text(&self) -> String {
        read_text(&self.output)
    }

    /// Reaps the first process, within 30 s, or kills its group.
    fn wait(&mut self) -> Result<std::process::ExitStatus, String> {
        for _ in 0..3_000 {
            if let Some(status) = self.child.try_wait().map_err(|error| error.to_string())? {
                return Ok(status);
            }
            sleeper(STEP);
        }
        let _ = signal_group(self.pid(), "KILL");
        let _ = self.child.wait();
        Err("the sandbox had not ended after 30 s".to_owned())
    }

    /// Ends the sandbox: SIGKILL to the first process's group, then reaps it.
    fn kill(&mut self) {
        let _ = signal_group(self.pid(), "KILL");
        let _ = self.child.wait();
    }
}

impl Drop for Started {
    fn drop(&mut self) {
        if matches!(self.child.try_wait(), Ok(None)) {
            self.kill();
        }
    }
}

/// Waits through the sleeper, at most `steps` steps, for `condition`.
fn until(steps: u32, mut condition: impl FnMut() -> bool) -> bool {
    for _ in 0..steps {
        if condition() {
            return true;
        }
        sleeper(STEP);
    }
    condition()
}

/// Sends `signal` to process group `group`, from a `kill` child.
fn signal_group(group: u32, signal: &str) -> Result<(), String> {
    let status = Command::new("/bin/sh")
        .args([
            "-c",
            "kill -s \"$0\" -- \"-$1\"",
            signal,
            &group.to_string(),
        ])
        .stderr(Stdio::null())
        .status()
        .map_err(|error| format!("kill could not run: {}", error.kind()))?;
    ensure!(status.success(), "kill -{signal} -{group} failed");
    Ok(())
}

/// Fields of `/proc/<pid>/stat`, read after the last `)`.
#[derive(Clone, Copy, Debug)]
struct ProcStat {
    state: char,
    parent: u32,
    group: u32,
    start: u64,
}

fn proc_stat(pid: u32) -> Option<ProcStat> {
    let text = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let fields: Vec<&str> = text.rsplit_once(')')?.1.split_whitespace().collect();
    Some(ProcStat {
        state: fields.first()?.chars().next()?,
        parent: fields.get(1)?.parse().ok()?,
        group: fields.get(2)?.parse().ok()?,
        start: fields.get(19)?.parse().ok()?,
    })
}

/// The children of `pid`, from the host's `/proc/<pid>/task/<pid>/children`.
fn children_of(pid: u32) -> Vec<u32> {
    fs::read_to_string(format!("/proc/{pid}/task/{pid}/children"))
        .map(|text| {
            text.split_whitespace()
                .filter_map(|word| word.parse().ok())
                .collect()
        })
        .unwrap_or_default()
}

/// The children of every thread of `pid`. A thread's `children` lists only
/// what that thread forked; the test binary's `launch` runs on libtest's
/// thread, so its `ip` children are not under `task/<pid>`.
fn children_of_every_thread(pid: u32) -> Vec<u32> {
    fs::read_dir(format!("/proc/{pid}/task"))
        .map(|tasks| {
            tasks
                .flatten()
                .flat_map(|task| {
                    fs::read_to_string(task.path().join("children"))
                        .unwrap_or_default()
                        .split_whitespace()
                        .filter_map(|word| word.parse().ok())
                        .collect::<Vec<u32>>()
                })
                .collect()
        })
        .unwrap_or_default()
}

/// `pid`'s numbers in each of its process namespaces, the host's first.
fn namespace_pids(pid: u32) -> Vec<u32> {
    fs::read_to_string(format!("/proc/{pid}/status"))
        .ok()
        .and_then(|status| {
            status.lines().find_map(|line| {
                line.strip_prefix("NSpid:").map(|numbers| {
                    numbers
                        .split_whitespace()
                        .filter_map(|word| word.parse().ok())
                        .collect()
                })
            })
        })
        .unwrap_or_default()
}

fn command_name(pid: u32) -> String {
    read_text(Path::new(&format!("/proc/{pid}/comm")))
        .trim()
        .to_owned()
}

/// The processes of process group `group` other than `except`.
fn group_members(group: u32, except: u32) -> Vec<u32> {
    processes()
        .into_iter()
        .map(|(pid, _)| pid)
        .filter(|pid| *pid != except)
        .filter(|pid| proc_stat(*pid).is_some_and(|stat| stat.group == group))
        .collect()
}

/// Whether the process `pid` that started at `start` still runs (a zombie
/// does not).
fn still_running(pid: u32, start: u64) -> bool {
    proc_stat(pid).is_some_and(|stat| stat.start == start && stat.state != 'Z')
}

/// The processes whose environment holds `MH_MARK=<marker>`: a scripted
/// harness's processes after it exported it (not pasta or bubblewrap, whose
/// words only quote the script).
fn exported(marker: &str) -> Vec<u32> {
    let wanted = format!("MH_MARK={marker}\0");
    processes()
        .into_iter()
        .filter(|(_, path)| {
            fs::read(path.join("environ")).is_ok_and(|bytes| contains(&bytes, wanted.as_bytes()))
        })
        .map(|(pid, _)| pid)
        .collect()
}

/// The host's own addresses, read on the host (F-15 10), but loopback: the
/// interface and the address.
fn host_addresses(ip: &Path) -> Vec<(String, std::net::IpAddr)> {
    let Ok(output) = Command::new(ip).args(["-j", "addr", "show"]).output() else {
        return Vec::new();
    };
    let interfaces: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap_or_default();
    let mut found = Vec::new();
    for interface in interfaces.as_array().cloned().unwrap_or_default() {
        let name = interface["ifname"].as_str().unwrap_or_default().to_owned();
        for info in interface["addr_info"]
            .as_array()
            .cloned()
            .unwrap_or_default()
        {
            if let Some(address) = info["local"]
                .as_str()
                .and_then(|text| text.parse::<std::net::IpAddr>().ok())
                .filter(|address| !address.is_loopback())
            {
                found.push((name.clone(), address));
            }
        }
    }
    found
}

/// The host's addresses as prohibited ranges of one address each.
fn host_blocked(ip: &Path) -> Vec<super::sandbox::Blocked> {
    host_addresses(ip)
        .into_iter()
        .map(|(_, address)| super::sandbox::Blocked {
            address,
            prefix: if address.is_ipv4() { 32 } else { 128 },
        })
        .collect()
}

fn is_link_local(address: &std::net::IpAddr) -> bool {
    match address {
        std::net::IpAddr::V4(v4) => v4.is_link_local(),
        std::net::IpAddr::V6(v6) => v6.segments()[0] & 0xffc0 == 0xfe80,
    }
}

/// `address:port` as a connect target of [`experiment_child`].
fn target(address: &std::net::IpAddr, port: u16) -> String {
    match address {
        std::net::IpAddr::V4(v4) => format!("{v4}:{port}"),
        std::net::IpAddr::V6(v6) if is_link_local(address) => format!("[{v6}%]:{port}"),
        std::net::IpAddr::V6(v6) => format!("[{v6}]:{port}"),
    }
}

/// The result lines of a connect experiment, by target.
fn outcomes(text: &str) -> BTreeMap<String, String> {
    text.lines()
        .filter_map(|line| line.split_once(' '))
        .map(|(target, outcome)| (target.to_owned(), outcome.to_owned()))
        .collect()
}

/// `command` with pasta's defaults: no `-t/-u/-T/-U none`, no `--no-map-gw`
/// (the control variant of F-15 1).
fn with_pasta_defaults(command: &super::sandbox::SandboxCommand) -> super::sandbox::SandboxCommand {
    let end = command
        .args
        .iter()
        .position(|argument| argument == "--")
        .unwrap_or(0);
    let mut args = Vec::new();
    let mut at = 0;
    while at < command.args.len() {
        let argument = &command.args[at];
        if at < end
            && ["-t", "-u", "-T", "-U"].iter().any(|flag| argument == flag)
            && command
                .args
                .get(at + 1)
                .is_some_and(|value| value == "none")
        {
            at += 2;
            continue;
        }
        if at < end && argument == "--no-map-gw" {
            at += 1;
            continue;
        }
        args.push(argument.clone());
        at += 1;
    }
    super::sandbox::SandboxCommand {
        program: command.program.clone(),
        args,
        env: command.env.clone(),
    }
}

/// A port below the ephemeral range that nothing on the host holds.
fn free_low_port() -> u16 {
    let offset = (std::process::id() % 4000) as u16;
    (0..400)
        .map(|step| 21_000 + (offset + step * 7) % 8_000)
        .find(|port| {
            std::net::TcpListener::bind(("127.0.0.1", *port)).is_ok()
                && std::net::TcpListener::bind(("::1", *port)).is_ok()
        })
        .expect("a free port")
}

// F-15 1 ---------------------------------------------------------------------

/// pasta forwards no host loopback port in and the gateway is not the host;
/// with pasta's defaults both reach the host (the control).
fn no_host_port_is_forwarded_in(tools: &Tools) -> Result<(), String> {
    let lab = Lab::new(tools);
    // Below the ephemeral range, which pasta's `auto` forwarding skips.
    let port = free_low_port();
    let listener = std::net::TcpListener::bind(("127.0.0.1", port)).map_err(|e| e.to_string())?;
    let _v6 = std::net::TcpListener::bind(("::1", port));
    let targets = [
        format!("127.0.0.1:{port}"),
        format!("[::1]:{port}"),
        format!("gateway:{port}"),
    ];
    let asked = serde_json::json!({ "action": "connect", "targets": targets });
    let closed = outcomes(&lab.experiment(asked.clone())?);
    for target in &targets {
        let outcome = closed.get(target).map(String::as_str).unwrap_or("missing");
        ensure!(
            outcome != "ok" && outcome != "missing",
            "{target} answered inside: {outcome}"
        );
    }
    // The control: pasta's defaults.
    let result = lab.home().join("result");
    let mut asked = asked;
    asked["result"] = serde_json::Value::from(result.display().to_string());
    let how = Sandboxed {
        resolv: Some(super::sandbox::resolv_target(Path::new("/etc/resolv.conf"))),
        extra: vec![(
            OsString::from(EXPERIMENT),
            OsString::from(asked.to_string()),
        )],
        ..Sandboxed::default()
    };
    let command = lab.command(super::sandbox::Shape::Harness, &experiment_inner(), &how);
    let mut started = lab.start(&with_pasta_defaults(&command));
    started.wait()?;
    let open = outcomes(&read_text(&result));
    eprintln!("F-15 1 closed: {closed:?}; with pasta's defaults: {open:?}");
    ensure!(
        open.get(&targets[0]).is_some_and(|outcome| outcome == "ok")
            && open.get(&targets[2]).is_some_and(|outcome| outcome == "ok"),
        "with pasta's defaults the host's loopback and the gateway did not answer: {open:?}"
    );
    drop(listener);
    Ok(())
}

/// A port a harness listens on is not bound on the host; with pasta's
/// defaults it is (the control).
fn no_port_is_forwarded_out(tools: &Tools) -> Result<(), String> {
    let lab = Lab::new(tools);
    for defaults in [false, true] {
        let port = free_low_port();
        let result = lab.home().join("result");
        let _ = fs::remove_file(&result);
        let asked = serde_json::json!({
            "action": "listen", "port": port.to_string(),
            "result": result.display().to_string(),
        });
        let how = Sandboxed {
            blocked: host_blocked(&lab.tools.ip),
            resolv: Some(super::sandbox::resolv_target(Path::new("/etc/resolv.conf"))),
            extra: vec![(
                OsString::from(EXPERIMENT),
                OsString::from(asked.to_string()),
            )],
            ..Sandboxed::default()
        };
        let command = lab.command(super::sandbox::Shape::Harness, &experiment_inner(), &how);
        let command = if defaults {
            with_pasta_defaults(&command)
        } else {
            command
        };
        let mut started = lab.start(&command);
        ensure!(
            until(1_000, || read_text(&result).starts_with("listening")),
            "the listener inside did not start: {}",
            started.output_text()
        );
        let reached = until(350, || {
            ["127.0.0.1", "::1"].iter().any(|host| {
                std::net::TcpStream::connect_timeout(
                    &std::net::SocketAddr::new(host.parse().unwrap(), port),
                    Duration::from_millis(100),
                )
                .is_ok()
            })
        });
        started.wait()?;
        eprintln!("F-15 1 inbound, pasta's defaults {defaults}: reached {reached}");
        ensure!(
            reached == defaults,
            "with pasta's defaults {defaults}, the host reached the listener inside: {reached}"
        );
    }
    Ok(())
}

// F-15 2 ---------------------------------------------------------------------

/// The host's other addresses, the metadata addresses and link-local fail at
/// once with EACCES under `launch`'s rules; without the host's own rules a
/// host address absent from the namespace answers (the control).
fn the_rules_refuse_the_host_and_the_metadata(tools: &Tools) -> Result<(), String> {
    let lab = Lab::new(tools);
    let listener = std::net::TcpListener::bind(("::", 0)).map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let host = host_addresses(&lab.tools.ip);
    let mut targets: Vec<String> = host.iter().map(|(_, a)| target(a, port)).collect();
    let fixed = [
        "169.254.169.254:80".to_owned(),
        "100.100.100.200:80".to_owned(),
        "[fd00:ec2::254]:80".to_owned(),
    ];
    targets.extend(fixed.iter().cloned());
    let asked = serde_json::json!({ "action": "connect", "targets": targets });
    let closed = outcomes(&lab.experiment(asked.clone())?);
    eprintln!("F-15 2 with the rules: {closed:?}");
    for target in &targets {
        let outcome = closed.get(target).map(String::as_str).unwrap_or("missing");
        ensure!(outcome != "ok", "{target} answered inside");
    }
    ensure!(
        fixed[..2].iter().all(|target| closed[target] == "eacces"),
        "a metadata address did not fail with EACCES: {closed:?}"
    );
    let v6 = Path::new("/proc/net/if_inet6").exists();
    ensure!(
        ["eacces", "unreachable"].contains(&closed[&fixed[2]].as_str()),
        "fd00:ec2::254 did not fail at once: {closed:?}"
    );
    for (_, address) in host.iter().filter(|(_, a)| is_link_local(a) && v6) {
        let outcome = &closed[&target(address, port)];
        ensure!(
            outcome == "eacces",
            "link-local {address} answered {outcome}"
        );
    }
    // The control: no rule for the host's own addresses.
    let result = lab.home().join("result");
    let mut asked = asked;
    asked["result"] = serde_json::Value::from(result.display().to_string());
    let how = Sandboxed {
        resolv: Some(super::sandbox::resolv_target(Path::new("/etc/resolv.conf"))),
        extra: vec![(
            OsString::from(EXPERIMENT),
            OsString::from(asked.to_string()),
        )],
        ..Sandboxed::default()
    };
    let mut started =
        lab.start(&lab.command(super::sandbox::Shape::Harness, &experiment_inner(), &how));
    started.wait()?;
    let open = outcomes(&read_text(&result));
    eprintln!("F-15 2 without the host's rules: {open:?}");
    let interfaces: std::collections::BTreeSet<&String> =
        host.iter().map(|(name, _)| name).collect();
    if interfaces.len() > 1 {
        ensure!(
            open.values().any(|outcome| outcome == "ok"),
            "without the rules no host address answered: {open:?}"
        );
    }
    drop(listener);
    Ok(())
}

/// The rules are in place before the harness starts, only `local` precedes
/// them, and the harness cannot remove one; its `resolv.conf` names the
/// forwarder.
fn the_harness_cannot_remove_a_rule(tools: &Tools) -> Result<(), String> {
    let lab = Lab::new(tools);
    let ip = lab.ip().display().to_string();
    let script = format!(
        "'{ip}' rule list > \"$HOME/before\"\n\
         '{ip}' rule del priority 100 2> /dev/null; echo $? > \"$HOME/deleted\"\n\
         '{ip}' rule list > \"$HOME/after\"\n\
         cat /etc/resolv.conf > \"$HOME/resolv\"\n"
    );
    let mut started = lab.harness(&sh_inner(&script), Vec::new());
    started.wait()?;
    let before = read_text(&lab.home().join("before"));
    eprintln!("F-15 2 rules inside:\n{before}");
    ensure!(
        before.lines().any(|line| line.starts_with("100:")
            && line.contains("169.254.0.0/16")
            && line.contains("prohibit")),
        "no prohibit rule at 100: {before:?}"
    );
    for line in before.lines() {
        let priority: u32 = line
            .split(':')
            .next()
            .and_then(|p| p.trim().parse().ok())
            .unwrap_or(0);
        ensure!(
            priority >= 100 || line.ends_with("lookup local"),
            "a rule precedes the prohibit rules: {line:?}"
        );
    }
    ensure!(
        read_text(&lab.home().join("deleted")).trim() != "0",
        "the harness removed a rule"
    );
    ensure!(
        read_text(&lab.home().join("after")) == before,
        "the rules changed"
    );
    ensure!(
        read_text(&lab.home().join("resolv")) == "nameserver 198.18.0.53\n",
        "the harness's resolv.conf is not the forwarder's"
    );
    Ok(())
}

// F-15 3 ---------------------------------------------------------------------

/// `resolv.conf` bound at a link's target under the sandbox's `/run` and
/// under `/var/run` (which the sandbox does not mount) is read through the
/// link; the bind is made at the link's target, because versions of bubblewrap
/// differ over a link at a bind target (0.9 follows it, 0.12 refuses).
fn resolv_conf_through_links(tools: &Tools) -> Result<(), String> {
    let lab = Lab::new(tools);
    let links = lab.root.path().join("links");
    fs::create_dir(&links).map_err(|e| e.to_string())?;
    let cases = [
        ("run-link", "/run/mh-resolv/resolv.conf"),
        ("var-link", "/var/run/mh-resolv/resolv.conf"),
    ];
    for (name, at) in cases {
        symlink(at, links.join(name)).map_err(|e| e.to_string())?;
    }
    eprintln!(
        "F-15 3 this host's resolv target: {}",
        super::sandbox::resolv_target(Path::new("/etc/resolv.conf")).display()
    );
    for (name, at) in cases {
        let how = Sandboxed {
            read_only: vec![links.clone()],
            resolv: Some(PathBuf::from(at)),
            ..Sandboxed::default()
        };
        let script = format!("cat '{}' > \"$HOME/seen\"\n", links.join(name).display());
        let command = lab.command(super::sandbox::Shape::Harness, &sh_inner(&script), &how);
        let mut started = lab.start(&command);
        let status = started.wait()?;
        let seen = read_text(&lab.home().join("seen"));
        ensure!(
            status.code() == Some(0) && seen == "nameserver 198.18.0.53\n",
            "{name}: {status:?}, read {seen:?}: {}",
            started.output_text()
        );
    }
    let how = Sandboxed {
        read_only: vec![links.clone()],
        resolv: Some(links.join("run-link")),
        ..Sandboxed::default()
    };
    let command = lab.command(super::sandbox::Shape::Harness, &sh_inner("exit 0"), &how);
    let mut started = lab.start(&command);
    let status = started.wait()?;
    let output = started.output_text();
    // Bubblewrap's wording differs by version: 0.12 says "Can't mount on
    // symlink destination <link>", Ubuntu's 0.9 follows the link to a folder
    // the sandbox lacks and says "Can't create file at <link>: No such file
    // or directory". Either way it fails, naming the link.
    let link = links.join("run-link").display().to_string();
    ensure!(
        status.code() == Some(1)
            && output
                .lines()
                .any(|line| line.starts_with("bwrap:") && line.contains(&link)),
        "a bind onto a link: {status:?}: {output}"
    );
    Ok(())
}

// F-15 6 ---------------------------------------------------------------------

/// No descriptor inherited beyond the standard three reaches a harness's
/// sandbox. Devenv's pasta closes them (recorded, not required: Ubuntu's
/// 2024-02-20 pasta, which GitHub's runners have, does not), and without pasta
/// the same descriptor is inherited (the control); what the factory relies on
/// is `launch`, which closes them whichever pasta runs it, so the descriptor
/// is looked for inside a sandbox started the way the host starts one.
fn pasta_closes_inherited_descriptors(tools: &Tools) -> Result<(), String> {
    let lab = Lab::new(tools);
    let file = File::create(lab.root.path().join("inherited")).map_err(|e| e.to_string())?;
    super::process::inheritable(&file).map_err(|e| e.to_string())?;
    let fd = std::os::fd::AsRawFd::as_raw_fd(&file);
    let script = format!("[ -e /proc/$$/fd/{fd} ] && echo open || echo closed");
    let seen = |program: &Path, before: &[&str]| -> Result<String, String> {
        let output = Command::new(program)
            .args(before)
            .args(["/bin/sh", "-c", &script])
            .stdin(Stdio::null())
            .output()
            .map_err(|e| e.to_string())?;
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
    };
    let through_pasta = seen(
        &lab.tools.pasta,
        &[
            "--config-net",
            "--quiet",
            "-t",
            "none",
            "-u",
            "none",
            "-T",
            "none",
            "-U",
            "none",
            "--",
        ],
    )?;
    let direct = seen(Path::new("/usr/bin/env"), &[])?;
    // Through pasta, `launch`, `ip` and bubblewrap, to a script inside.
    let inside = format!(
        "if [ -e /proc/$$/fd/{fd} ]; then echo open; else echo closed; fi > \"$HOME/seen\"\n"
    );
    let mut started = lab.harness(&sh_inner(&inside), Vec::new());
    let status = started.wait()?;
    let through_the_chain = read_text(&lab.home().join("seen")).trim().to_owned();
    drop(file);
    eprintln!(
        "F-15 6 descriptor {fd}: through pasta {through_pasta}, directly {direct}, \
         through a harness's sandbox {through_the_chain}"
    );
    ensure!(
        direct == "open",
        "the control: directly {direct:?}, through pasta {through_pasta:?}"
    );
    ensure!(
        status.code() == Some(0) && through_the_chain == "closed",
        "inside a harness's sandbox {through_the_chain:?}, ended {status:?}: {}",
        started.output_text()
    );
    Ok(())
}

/// For a moment after pasta starts, the only child of its command can be
/// `ip`, in pasta's process group; bubblewrap's process 1 leads a group of
/// its own, which tells them apart.
fn ip_before_bwrap_and_how_to_tell_them_apart(tools: &Tools) -> Result<(), String> {
    let lab = Lab::new(tools);
    let mut started = lab.harness(&sh_inner(": > \"$HOME/ready\"; exec sleep 30"), Vec::new());
    let pasta = started.pid();
    let mut seen_ip = 0;
    let mut in_pastas_group: Vec<String> = Vec::new();
    let mut wrong = Vec::new();
    let mut process_1 = None;
    let begun = std::time::Instant::now();
    while begun.elapsed() < Duration::from_secs(10) {
        for command in children_of(pasta) {
            for grandchild in children_of_every_thread(command) {
                let (Some(stat), name) = (proc_stat(grandchild), command_name(grandchild)) else {
                    continue;
                };
                if stat.group == grandchild {
                    // A leader of its own group: only bubblewrap's process 1,
                    // after its `--new-session`.
                    if name == "bwrap" {
                        process_1 = Some(grandchild);
                    } else {
                        wrong.push(format!("{name} leads its own group"));
                    }
                } else if stat.group == pasta {
                    // `ip`, a child between its fork and its exec, or process 1
                    // before its `setsid`: none leads a group.
                    if name == "ip" {
                        seen_ip += 1;
                    } else {
                        in_pastas_group.push(name);
                    }
                } else {
                    wrong.push(format!("{name} in group {}", stat.group));
                }
            }
        }
        if process_1.is_some() {
            break;
        }
    }
    started.kill();
    in_pastas_group.sort();
    in_pastas_group.dedup();
    eprintln!(
        "F-15 6 ip seen as the grandchild {seen_ip} times; others in pasta's group {in_pastas_group:?}; bwrap's process 1 {process_1:?}"
    );
    ensure!(wrong.is_empty(), "other grandchildren: {wrong:?}");
    ensure!(
        process_1.is_some(),
        "bubblewrap's process 1 was never found"
    );
    Ok(())
}

// U-7 ------------------------------------------------------------------------

/// How the harness's processes are found under pasta: pasta's command is
/// process 1 of a process namespace of pasta's own and in pasta's group;
/// bubblewrap's process 1, a child of it, leads the group that holds the
/// harness, and `info-harness` does not hold its host process ID. SIGTERM to
/// that group reaches the harness; pasta then exits by itself with 143, and
/// at that moment nothing of the sandbox remains.
fn the_harness_is_found_through_pasta(tools: &Tools) -> Result<(), String> {
    let lab = Lab::new(tools);
    let marker = format!("mh-u7-term-{}", std::process::id());
    let script = format!(
        "export MH_MARK='{marker}'\nsleep 300 &\nsleep 300 &\n: > \"$HOME/ready\"\nexec sleep 301\n"
    );
    let mut started = lab.harness(&sh_inner(&script), Vec::new());
    ensure!(
        until(1_000, || lab.home().join("ready").exists()),
        "the harness did not start: {}",
        started.output_text()
    );
    let pasta = started.pid();
    let commands = children_of(pasta);
    ensure!(commands.len() == 1, "pasta's children: {commands:?}");
    let command = commands[0];
    let command_stat = proc_stat(command).ok_or("pasta's child vanished")?;
    ensure!(
        namespace_pids(command).last() == Some(&1),
        "pasta's child is not process 1 of a namespace: {:?}",
        namespace_pids(command)
    );
    ensure!(
        command_stat.group == pasta,
        "pasta's child left pasta's group"
    );
    ensure!(
        command_name(command) == "bwrap",
        "pasta's child is {}",
        command_name(command)
    );
    let leaders: Vec<u32> = children_of(command)
        .into_iter()
        .filter(|pid| proc_stat(*pid).is_some_and(|stat| stat.group == *pid))
        .collect();
    ensure!(leaders.len() == 1, "bubblewrap's process 1: {leaders:?}");
    let process_1 = leaders[0];
    let info = read_text(&lab.control.join("info-harness"));
    let info: serde_json::Value = serde_json::from_str(&info).unwrap_or_default();
    let recorded = info["child-pid"].as_u64().unwrap_or(0);
    ensure!(
        recorded != u64::from(process_1)
            && namespace_pids(process_1).get(1).map(|n| u64::from(*n)) == Some(recorded),
        "info-harness names {recorded}; process 1 is {:?} in its namespaces",
        namespace_pids(process_1)
    );
    let harness = exported(&marker);
    ensure!(harness.len() >= 3, "the harness's processes: {harness:?}");
    for pid in &harness {
        ensure!(
            proc_stat(*pid).is_some_and(|stat| stat.group == process_1),
            "harness process {pid} is not in process 1's group"
        );
    }
    signal_group(process_1, "TERM")?;
    let status = started.wait()?;
    let left = exported(&marker);
    eprintln!("U-7 SIGTERM to process 1's group: pasta {status:?}, left at once {left:?}");
    ensure!(status.code() == Some(143), "pasta ended {status:?}");
    ensure!(
        left.is_empty(),
        "processes {left:?} remained when pasta was reaped"
    );
    ensure!(
        proc_stat(command).is_none(),
        "pasta's child remained when pasta was reaped"
    );
    Ok(())
}

/// SIGKILL to pasta's group: pasta can become a zombie while its namespace
/// is still being torn down, so pasta's end alone does not show the sandbox
/// gone. Kept unreaped, pasta's zombie holds its group's number; the sandbox
/// is gone once no other process is in pasta's group.
fn after_a_kill_the_sandbox_is_gone_when_pastas_group_is_empty(
    tools: &Tools,
) -> Result<(), String> {
    let lab = Lab::new(tools);
    let mut windows = Vec::new();
    for round in 0..3 {
        let marker = format!("mh-u7-kill-{}-{round}", std::process::id());
        let ready = lab.home().join(format!("ready-{round}"));
        let script = format!(
            "export MH_MARK='{marker}'\nsleep 300 &\nsleep 300 &\n: > '{}'\nexec sleep 301\n",
            ready.display()
        );
        let mut started = lab.harness(&sh_inner(&script), Vec::new());
        ensure!(
            until(1_000, || ready.exists()),
            "the harness did not start: {}",
            started.output_text()
        );
        let pasta = started.pid();
        let command = *children_of(pasta).first().ok_or("pasta has no child")?;
        signal_group(pasta, "KILL")?;
        ensure!(
            until(1_000, || proc_stat(pasta)
                .is_some_and(|stat| stat.state == 'Z')),
            "pasta did not become a zombie"
        );
        // What "pasta reaped" would have reported at this moment.
        let command_left = proc_stat(command).map(|stat| stat.state);
        let harness_left = exported(&marker).len();
        let emptied = until(1_000, || group_members(pasta, pasta).is_empty());
        let left = exported(&marker);
        let status = started.wait()?;
        windows.push(format!(
            "round {round}: pasta's child {command_left:?}, {harness_left} harness processes when pasta was first seen a zombie; pasta {status:?}"
        ));
        ensure!(emptied, "pasta's group did not empty");
        ensure!(
            left.is_empty(),
            "processes {left:?} remained once pasta's group was empty"
        );
        ensure!(proc_stat(command).is_none(), "pasta's child remained");
    }
    eprintln!("U-7 SIGKILL to pasta's group:\n{}", windows.join("\n"));
    Ok(())
}

// F-15 7 and 8 ---------------------------------------------------------------

/// The keyring calls answer EPERM inside (the seccomp program); outside they
/// do not (the control). The experiment child is the test binary, in a root
/// holding only the system folders, the Nix store and the binary (F-15 8).
fn the_keyring_is_closed(tools: &Tools) -> Result<(), String> {
    let lab = Lab::new(tools);
    let inside = lab.experiment(serde_json::json!({ "action": "keyring" }))?;
    let outside = super::process::keyring_call(super::process::KeyringCall::Keyctl);
    eprintln!("F-15 7 inside: {inside:?}; keyctl outside: {outside:?}");
    ensure!(
        inside == "keyctl eperm\nadd_key eperm\nrequest_key eperm\n",
        "the keyring calls inside: {inside:?}"
    );
    ensure!(
        !outside.is_err_and(|error| error.raw_os_error() == Some(libc::EPERM)),
        "keyctl answers EPERM outside too"
    );
    Ok(())
}

/// A harness can make a nested user namespace (decision 11) and take every
/// permission from the root of a folder it has bound, which `prepare` must
/// give back (K-6).
fn nested_namespaces_and_the_work_roots_mode(tools: &Tools) -> Result<(), String> {
    let lab = Lab::new(tools);
    let cache = lab.work.join("cache");
    let script = format!(
        "unshare -U true; echo $? > \"$HOME/nested\"\nchmod 000 '{}'; echo $? > \"$HOME/chmod\"\n",
        cache.display()
    );
    let mut started = lab.harness(&sh_inner(&script), Vec::new());
    started.wait()?;
    let mode = fs::metadata(&cache).map_or(0o777, |metadata| metadata.mode() & 0o777);
    let _ = fs::set_permissions(&cache, fs::Permissions::from_mode(0o700));
    let nested = read_text(&lab.home().join("nested"));
    eprintln!("F-15 7 nested user namespace: {nested:?}; cache's mode after: {mode:o}");
    ensure!(
        nested.trim() == "0",
        "no nested user namespace: {nested:?}: {}",
        started.output_text()
    );
    ensure!(
        mode == 0,
        "the harness could not chmod its cache's root: {mode:o}"
    );
    Ok(())
}

// F-15 9 ---------------------------------------------------------------------

/// A FIFO in place of a clone's `.git/config` holds libgit2 inside the
/// sandbox until it is killed (why `pack` walks `.git` first).
fn a_fifo_config_holds_libgit2(tools: &Tools) -> Result<(), String> {
    let lab = Lab::new(tools);
    let clone = lab.work.join("repo/clone");
    git2::Repository::init(&clone).map_err(|e| e.to_string())?;
    let config = clone.join(".git/config");
    fs::remove_file(&config).map_err(|e| e.to_string())?;
    ensure!(
        Command::new("mkfifo")
            .arg(&config)
            .status()
            .is_ok_and(|s| s.success()),
        "mkfifo failed"
    );
    let result = lab.home().join("result");
    let asked = serde_json::json!({
        "action": "git", "repository": clone.display().to_string(),
        "result": result.display().to_string(),
    });
    let mut started = lab.harness(
        &experiment_inner(),
        vec![(
            OsString::from(EXPERIMENT),
            OsString::from(asked.to_string()),
        )],
    );
    ensure!(
        until(1_000, || read_text(&result).starts_with("opening")),
        "the child did not start: {}",
        started.output_text()
    );
    let ended = until(100, || matches!(started.child.try_wait(), Ok(Some(_))));
    started.kill();
    let text = read_text(&result);
    eprintln!("F-15 9 libgit2 on a FIFO config: ended by itself {ended}; {text:?}");
    ensure!(!ended && text == "opening\n", "libgit2 returned: {text:?}");
    Ok(())
}

// F-15 10 --------------------------------------------------------------------

/// A bubblewrap that fails after cloning its child (an info descriptor it
/// cannot write) exits 1 and leaves the child blocked in the stage's process
/// group; SIGKILL to the group removes it.
fn a_bwrap_that_fails_after_cloning(tools: &Tools) -> Result<(), String> {
    use std::os::unix::process::CommandExt;
    let script = "exec 4< /dev/null; exec \"$0\" --die-with-parent --new-session --unshare-user \
                  --unshare-pid --info-fd 4 --ro-bind / / -- /bin/sh -c 'exit 0'";
    let mut child = Command::new("/bin/sh")
        .args(["-c", script])
        .arg(&tools.bwrap)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .map_err(|e| e.to_string())?;
    let group = child.id();
    let status = child.wait().map_err(|e| e.to_string())?;
    let left = group_members(group, group);
    let names: Vec<String> = left.iter().map(|pid| command_name(*pid)).collect();
    eprintln!("F-15 10 bwrap failing after its clone: {status:?}, left in its group {names:?}");
    if !left.is_empty() {
        signal_group(group, "KILL")?;
    }
    let emptied = until(500, || group_members(group, group).is_empty());
    ensure!(status.code() == Some(1), "bwrap ended {status:?}");
    ensure!(!left.is_empty(), "nothing was left in the stage's group");
    ensure!(emptied, "the group's SIGKILL left processes");
    Ok(())
}

/// Some of the host's addresses are absent inside pasta's namespace, so they
/// must be read on the host.
fn the_hosts_addresses_are_read_on_the_host(tools: &Tools) -> Result<(), String> {
    let lab = Lab::new(tools);
    let ip = lab.ip().display().to_string();
    let script = format!("'{ip}' -j addr show > \"$HOME/addresses\"\n");
    let mut started = lab.harness(&sh_inner(&script), Vec::new());
    started.wait()?;
    let inside: serde_json::Value =
        serde_json::from_str(&read_text(&lab.home().join("addresses"))).unwrap_or_default();
    let inside: Vec<String> = inside
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .flat_map(|interface| {
            interface["addr_info"]
                .as_array()
                .cloned()
                .unwrap_or_default()
        })
        .filter_map(|info| info["local"].as_str().map(str::to_owned))
        .collect();
    let host = host_addresses(&lab.tools.ip);
    let absent: Vec<String> = host
        .iter()
        .filter(|(_, address)| !inside.contains(&address.to_string()))
        .map(|(name, address)| format!("{name} {address}"))
        .collect();
    eprintln!("F-15 10 host addresses absent inside: {absent:?}");
    let interfaces: std::collections::BTreeSet<&String> =
        host.iter().map(|(name, _)| name).collect();
    ensure!(
        !inside.is_empty(),
        "no address read inside: {}",
        started.output_text()
    );
    if interfaces.len() > 1 {
        ensure!(
            !absent.is_empty(),
            "every host address is inside pasta's namespace"
        );
    }
    Ok(())
}

/// Part D for `prepare` and `pack`: `info-<stage>`'s `child-pid` is a host
/// process ID, process 1 of the stage's namespace, outside the outermost
/// process's group; after SIGKILL to that group the stage is complete once
/// process 1 is gone or a zombie, judged by its start time.
fn a_pack_stages_process_1_is_a_host_process(tools: &Tools) -> Result<(), String> {
    let lab = Lab::new(tools);
    let hang = lab.out().join("hang-started");
    let how = Sandboxed {
        extra: vec![(
            OsString::from(PACK_HOOK),
            OsString::from(format!("hang:{}", hang.display())),
        )],
        ..Sandboxed::default()
    };
    let command = lab.command(super::sandbox::Shape::Pack, &[], &how);
    let mut started = lab.start(&command);
    ensure!(
        until(1_000, || hang.exists()),
        "pack did not start: {}",
        started.output_text()
    );
    let outermost = started.pid();
    let info: serde_json::Value =
        serde_json::from_str(&read_text(&lab.control.join("info-pack"))).unwrap_or_default();
    let process_1 = info["child-pid"].as_u64().unwrap_or(0) as u32;
    let stat = proc_stat(process_1).ok_or("info-pack names no process")?;
    ensure!(
        namespace_pids(process_1) == [process_1, 1],
        "info-pack's process is not process 1 of a namespace: {:?}",
        namespace_pids(process_1)
    );
    ensure!(
        stat.parent == outermost,
        "process 1's parent is {}",
        stat.parent
    );
    ensure!(
        stat.group != outermost,
        "process 1 is in the outermost's group"
    );
    let marker = hang.display().to_string();
    signal_group(outermost, "KILL")?;
    let _ = started.child.wait();
    let at_reap = still_running(process_1, stat.start);
    let gone = until(1_000, || !still_running(process_1, stat.start));
    let left = until(100, || marked(&marker).is_empty());
    eprintln!("Part D pack: process 1 still running when the outermost was reaped: {at_reap}");
    ensure!(gone, "process 1 outlived the stage");
    ensure!(
        left,
        "processes of the stage remained: {:?}",
        marked(&marker)
    );
    Ok(())
}

// The design checkpoint (Task 6b, Step 2) ------------------------------------
//
// Design F-15's experiments 4 and 5 and U-4: where SIGTERM and SIGKILL reach
// a harness under pasta and what pasta answers, what a killed parent or a
// killed pasta leaves running, and on which thread the host spawns. Each
// hazard row has a control variant beside it, so that a row whose fact no
// longer holds fails.

/// `name` on this process's `PATH`, or in `/usr/bin` or `/bin`.
fn on_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .chain([PathBuf::from("/usr/bin"), PathBuf::from("/bin")])
        .map(|folder| folder.join(name))
        .find(|candidate| candidate.is_file())
}

/// Sends `signal` to process `pid` alone, from a `kill` child.
fn signal_pid(pid: u32, signal: &str) -> Result<(), String> {
    let status = Command::new("/bin/sh")
        .args(["-c", "kill -s \"$0\" \"$1\"", signal, &pid.to_string()])
        .stderr(Stdio::null())
        .status()
        .map_err(|error| format!("kill could not run: {}", error.kind()))?;
    ensure!(status.success(), "kill -{signal} {pid} failed");
    Ok(())
}

/// A harness script that exports `marker`, keeps two background processes,
/// writes `ready` and waits, for at most two minutes; `trap` is a line of its
/// own for what it does with signals.
fn marked_waiting(marker: &str, ready: &Path, trap: &str) -> String {
    format!(
        "export MH_MARK='{marker}'\n{trap}\nsleep 120 &\nsleep 120 &\n: > '{}'\nn=0\n\
         while [ $n -lt 120 ]; do sleep 1; n=$((n+1)); done\n",
        ready.display()
    )
}

/// Whether `pid` has a handler for `signal`: its bit in `SigCgt` of
/// `/proc/<pid>/status`.
fn catches(pid: u32, signal: libc::c_int) -> Option<bool> {
    let status = fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    let mask = status
        .lines()
        .find_map(|line| line.strip_prefix("SigCgt:"))?
        .trim();
    let mask = u64::from_str_radix(mask, 16).ok()?;
    Some(mask & (1 << (signal - 1)) != 0)
}

/// F-15 4: SIGTERM reaches the harness only through the process group of
/// bubblewrap's process 1. Sent to pasta's command (process 1 of pasta's
/// namespace, with no handler) it is dropped; sent to pasta, pasta exits 0 by
/// itself and the sandbox goes by SIGKILL, the harness never seeing SIGTERM
/// (so the host never sends SIGTERM to pasta or its group: the harness would
/// read as `exited:0`); sent to process 1's group, the harness gets it once.
/// pasta then killed, as the host kills it at the grace, ends by signal 9,
/// which the host reports as 137.
fn sigterm_reaches_the_harness_only_through_process_1(tools: &Tools) -> Result<(), String> {
    use std::os::unix::process::ExitStatusExt;
    let lab = Lab::new(tools);
    let terms = lab.home().join("terms");
    let trap = format!("trap 'echo term >> \"{}\"' TERM", terms.display());

    let marker = format!("mh-f154-group-{}", std::process::id());
    let ready = lab.home().join("ready-group");
    let mut started = lab.harness(
        &sh_inner(&marked_waiting(&marker, &ready, &trap)),
        Vec::new(),
    );
    ensure!(
        until(1_000, || ready.exists()),
        "the harness did not start: {}",
        started.output_text()
    );
    let pasta = started.pid();
    let command = *children_of(pasta).first().ok_or("pasta has no child")?;
    let command_start = proc_stat(command).ok_or("pasta's child vanished")?.start;
    let process_1 = children_of(command)
        .into_iter()
        .find(|pid| proc_stat(*pid).is_some_and(|stat| stat.group == *pid))
        .ok_or("bubblewrap's process 1 was not found")?;
    let handler = catches(command, libc::SIGTERM);
    signal_pid(command, "TERM")?;
    // A namespace's process 1 with no handler drops it as it is sent.
    let command_runs = still_running(command, command_start);
    let reached_early = terms.exists();
    signal_group(process_1, "TERM")?;
    let noted = until(1_000, || lines(&terms) >= 1);
    let goes_on = !exported(&marker).is_empty();
    signal_group(pasta, "KILL")?;
    let killed = started.wait()?;
    let emptied = until(500, || exported(&marker).is_empty());
    let seen = lines(&terms);
    eprintln!(
        "F-15 4 pasta's command: SIGTERM handler {handler:?}, runs after SIGTERM {command_runs}; \
         SIGTERM to process 1's group seen {seen} time(s); then SIGKILL to pasta's group: pasta {killed:?}"
    );
    ensure!(
        handler == Some(false),
        "pasta's command has a SIGTERM handler: {handler:?}"
    );
    ensure!(command_runs, "SIGTERM to pasta's command ended it");
    ensure!(
        !reached_early,
        "SIGTERM to pasta's command reached the harness"
    );
    ensure!(
        noted,
        "SIGTERM to process 1's group did not reach the harness"
    );
    ensure!(goes_on, "the harness that holds SIGTERM off ended");
    ensure!(seen == 1, "the harness saw SIGTERM {seen} times");
    ensure!(
        killed.signal() == Some(libc::SIGKILL),
        "pasta ended {killed:?}, not by SIGKILL"
    );
    ensure!(emptied, "processes {:?} remained", exported(&marker));

    let _ = fs::remove_file(&terms);
    let marker = format!("mh-f154-pasta-{}", std::process::id());
    let ready = lab.home().join("ready-pasta");
    let mut started = lab.harness(
        &sh_inner(&marked_waiting(&marker, &ready, &trap)),
        Vec::new(),
    );
    ensure!(
        until(1_000, || ready.exists()),
        "the harness did not start: {}",
        started.output_text()
    );
    let pasta = started.pid();
    signal_pid(pasta, "TERM")?;
    let status = started.wait()?;
    let emptied = until(500, || {
        group_members(pasta, pasta).is_empty() && exported(&marker).is_empty()
    });
    eprintln!(
        "F-15 4 SIGTERM to pasta: pasta {status:?}; the harness saw SIGTERM {} time(s)",
        lines(&terms)
    );
    if !emptied {
        let _ = signal_group(pasta, "KILL");
    }
    ensure!(emptied, "the sandbox outlived a pasta ended by SIGTERM");
    ensure!(!terms.exists(), "SIGTERM to pasta reached the harness");
    ensure!(
        status.code() == Some(0),
        "pasta ended {status:?} after SIGTERM, not 0"
    );
    Ok(())
}

/// F-15 4: pasta exits with its command's status: 137 for a harness killed
/// by SIGKILL, 125 passed through, 1 for a bubblewrap that cannot start its
/// command. (143 for SIGTERM is the U-7 row's.)
fn pasta_exits_with_its_commands_status(tools: &Tools) -> Result<(), String> {
    let lab = Lab::new(tools);
    let marker = format!("mh-f154-status-{}", std::process::id());
    let ready = lab.home().join("ready-status");
    let mut started = lab.harness(
        &sh_inner(&format!(
            "export MH_MARK='{marker}'\n: > '{}'\nexec sleep 120\n",
            ready.display()
        )),
        Vec::new(),
    );
    ensure!(
        until(1_000, || ready.exists()),
        "the harness did not start: {}",
        started.output_text()
    );
    let harness = exported(&marker);
    ensure!(harness.len() == 1, "the harness's processes: {harness:?}");
    signal_pid(harness[0], "KILL")?;
    let killed = started.wait()?;
    let passed = lab.harness(&sh_inner("exit 125"), Vec::new()).wait()?;
    let missing = lab
        .harness(
            &[OsString::from("/nonexistent/manyhands-no-program")],
            Vec::new(),
        )
        .wait()?;
    eprintln!(
        "F-15 4 pasta's status: harness SIGKILLed {killed:?}; exit 125 {passed:?}; \
         command missing {missing:?}"
    );
    ensure!(killed.code() == Some(137), "a killed harness: {killed:?}");
    ensure!(passed.code() == Some(125), "a harness's 125: {passed:?}");
    ensure!(
        missing.code() == Some(1),
        "a command bwrap cannot start: {missing:?}"
    );
    Ok(())
}

/// F-15 4: SIGKILL to pasta alone ends the sandbox shortly after pasta is
/// reaped: pasta's command has a parent-death signal (bubblewrap's
/// `--die-with-parent`, and `launch`'s before it). How long after the reaping
/// the namespace goes is printed; the row asserts that it goes within 5 s,
/// which it would not without that signal.
fn a_killed_pasta_takes_its_sandbox(tools: &Tools) -> Result<(), String> {
    use std::os::unix::process::ExitStatusExt;
    let lab = Lab::new(tools);
    let marker = format!("mh-f154-kill-{}", std::process::id());
    let ready = lab.home().join("ready-kill");
    let mut started = lab.harness(&sh_inner(&marked_waiting(&marker, &ready, "")), Vec::new());
    ensure!(
        until(1_000, || ready.exists()),
        "the harness did not start: {}",
        started.output_text()
    );
    let pasta = started.pid();
    let command = *children_of(pasta).first().ok_or("pasta has no child")?;
    let start = proc_stat(command).ok_or("pasta's child vanished")?.start;
    signal_pid(pasta, "KILL")?;
    let status = started
        .child
        .wait()
        .map_err(|error| format!("pasta could not be reaped: {}", error.kind()))?;
    let reaped = Instant::now();
    let at_reaping = (still_running(command, start), exported(&marker).len());
    // Through the sleeper, for at most 5 s.
    let gone = until(500, || {
        !still_running(command, start) && exported(&marker).is_empty()
    });
    let gone_after = gone.then(|| reaped.elapsed());
    eprintln!(
        "F-15 4 SIGKILL to pasta alone: pasta {status:?}; when it was reaped its command ran: {}, \
         harness processes: {}; all gone {gone_after:?} after the reaping",
        at_reaping.0, at_reaping.1
    );
    if gone_after.is_none() {
        let _ = signal_group(pasta, "KILL");
    }
    ensure!(
        status.signal() == Some(libc::SIGKILL),
        "pasta ended {status:?}"
    );
    ensure!(
        gone_after.is_some(),
        "the sandbox outlived its pasta by 5 s: {:?}",
        exported(&marker)
    );
    Ok(())
}

/// F-15 5: a killed parent leaves pasta running unless pasta has a
/// parent-death signal. Two parents (`/bin/sh`, each leading a group of its
/// own) start a harness sandbox each, one pasta as it is and one through
/// `setpriv --pdeathsig KILL`; each parent alone is SIGKILLed. The second pasta
/// and its sandbox go; the first runs on (hence `spawn`'s parent-death signal).
fn a_killed_parent_leaves_pasta(tools: &Tools) -> Result<(), String> {
    use std::os::unix::process::CommandExt;
    let setpriv = on_path("setpriv").ok_or("setpriv (util-linux) is not on PATH")?;
    struct Parent {
        _lab: Lab,
        marker: String,
        ready: PathBuf,
        shell: std::process::Child,
    }
    let mut parents = Vec::new();
    for (name, signalled) in [("plain", false), ("signalled", true)] {
        let lab = Lab::new(tools);
        let marker = format!("mh-f155-parent-{name}-{}", std::process::id());
        let ready = lab.home().join("ready");
        let command = lab.command(
            super::sandbox::Shape::Harness,
            &sh_inner(&marked_waiting(&marker, &ready, "")),
            &Sandboxed::default(),
        );
        let mut words: Vec<OsString> = Vec::new();
        if signalled {
            words.push(setpriv.clone().into_os_string());
            words.extend(["--pdeathsig", "KILL", "--"].map(OsString::from));
        }
        words.push(command.program.clone().into_os_string());
        words.extend(command.args.iter().cloned());
        let shell = Command::new("/bin/sh")
            .args(["-c", "\"$@\" & wait", "sh"])
            .args(&words)
            .env_clear()
            .envs(command.env.iter().map(|(name, value)| (name, value)))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
            .map_err(|error| format!("the parent could not start: {}", error.kind()))?;
        parents.push(Parent {
            _lab: lab,
            marker,
            ready,
            shell,
        });
    }
    let outcome = (|| {
        for parent in &parents {
            ensure!(
                until(1_000, || parent.ready.exists()),
                "a parent's harness did not start"
            );
        }
        let mut pastas = Vec::new();
        for parent in &parents {
            let pasta = *children_of(parent.shell.id())
                .first()
                .ok_or("a parent has no pasta")?;
            let start = proc_stat(pasta).ok_or("a pasta vanished")?.start;
            pastas.push((pasta, start));
        }
        for parent in &mut parents {
            parent
                .shell
                .kill()
                .map_err(|error| format!("a parent could not be killed: {}", error.kind()))?;
            let _ = parent.shell.wait();
        }
        let ((plain, plain_start), (signalled, signalled_start)) = (pastas[0], pastas[1]);
        let gone = until(500, || {
            !still_running(signalled, signalled_start) && exported(&parents[1].marker).is_empty()
        });
        let plain_runs = still_running(plain, plain_start);
        let plain_sandbox = exported(&parents[0].marker).len();
        eprintln!(
            "F-15 5 parents killed: pasta with a parent-death signal gone {gone}; pasta without \
             one runs {plain_runs} (parent {:?}), its sandbox's processes {plain_sandbox}",
            proc_stat(plain).map(|stat| stat.parent)
        );
        ensure!(
            gone,
            "pasta with a parent-death signal, or its sandbox, outlived its killed parent"
        );
        ensure!(
            plain_runs && plain_sandbox > 0,
            "pasta without a parent-death signal ended with its parent"
        );
        Ok(())
    })();
    for parent in &mut parents {
        let _ = signal_group(parent.shell.id(), "KILL");
        let _ = parent.shell.kill();
        let _ = parent.shell.wait();
    }
    let emptied = until(500, || {
        parents
            .iter()
            .all(|parent| exported(&parent.marker).is_empty())
    });
    outcome?;
    ensure!(emptied, "the plain pasta's sandbox outlived the row");
    Ok(())
}

/// F-15 5: a pasta killed while its command has not yet executed bubblewrap
/// leaves that command running, and then the sandbox it starts (pasta's
/// command waits here for a file before it executes `launch`). With a
/// parent-death signal set first (`setpriv`, as `launch` sets its own), the
/// command goes with pasta. A pasta so killed ends by signal 9 (the host's 137).
fn a_pasta_killed_before_bwrap_leaves_its_command(tools: &Tools) -> Result<(), String> {
    use std::os::unix::process::ExitStatusExt;
    let setpriv = on_path("setpriv").ok_or("setpriv (util-linux) is not on PATH")?;
    let sleep = on_path("sleep").ok_or("sleep is not on PATH")?;
    let mut seen = Vec::new();
    for (name, signalled) in [("plain", false), ("signalled", true)] {
        let lab = Lab::new(tools);
        let marker = format!("mh-f155-early-{name}-{}", std::process::id());
        let ready = lab.home().join("ready");
        let go = lab.root.path().join("go");
        let mut command = lab.command(
            super::sandbox::Shape::Harness,
            &sh_inner(&marked_waiting(&marker, &ready, "")),
            &Sandboxed::default(),
        );
        let at = command
            .args
            .iter()
            .position(|word| word == "--")
            .ok_or("pasta's arguments have no --")?
            + 1;
        let mut wrapper: Vec<OsString> = Vec::new();
        if signalled {
            wrapper.push(setpriv.clone().into_os_string());
            wrapper.extend(["--pdeathsig", "KILL", "--"].map(OsString::from));
        }
        wrapper.extend(
            [
                "/bin/sh".to_owned(),
                "-c".to_owned(),
                format!(
                    "n=0; while [ ! -e \"$0\" ] && [ $n -lt 6000 ]; do '{}' 0.01; n=$((n+1)); \
                     done; exec \"$@\"",
                    sleep.display()
                ),
            ]
            .map(OsString::from),
        );
        wrapper.push(go.clone().into_os_string());
        command.args.splice(at..at, wrapper);
        let mut started = lab.start(&command);
        let pasta = started.pid();
        let mut waiting = None;
        ensure!(
            until(1_000, || {
                waiting = children_of(pasta)
                    .first()
                    .copied()
                    .filter(|pid| command_name(*pid) == "sh");
                waiting.is_some()
            }),
            "pasta's command did not start: {}",
            started.output_text()
        );
        let waiting = waiting.ok_or("pasta's command vanished")?;
        let start = proc_stat(waiting).ok_or("pasta's command vanished")?.start;
        signal_pid(pasta, "KILL")?;
        let status = started
            .child
            .wait()
            .map_err(|error| format!("pasta could not be reaped: {}", error.kind()))?;
        let (command_runs, sandbox_ran) = if signalled {
            let gone = until(500, || !still_running(waiting, start));
            fs::write(&go, "").map_err(|error| error.kind().to_string())?;
            (!gone, ready.exists() || !exported(&marker).is_empty())
        } else {
            let runs = still_running(waiting, start);
            fs::write(&go, "").map_err(|error| error.kind().to_string())?;
            let ran = until(1_000, || ready.exists() && !exported(&marker).is_empty());
            (runs, ran)
        };
        let _ = signal_group(pasta, "KILL");
        let emptied = until(500, || {
            exported(&marker).is_empty() && group_members(pasta, pasta).is_empty()
        });
        eprintln!(
            "F-15 5 pasta killed before bwrap ({name}): pasta {status:?}; its command runs \
             {command_runs}; the sandbox ran {sandbox_ran}"
        );
        seen.push((signalled, status, command_runs, sandbox_ran, emptied));
    }
    for (signalled, status, command_runs, sandbox_ran, emptied) in seen {
        let name = if signalled { "with" } else { "without" };
        ensure!(
            status.signal() == Some(libc::SIGKILL),
            "pasta ({name} the signal) ended {status:?}"
        );
        ensure!(
            command_runs != signalled && sandbox_ran != signalled,
            "a command {name} a parent-death signal: runs {command_runs}, its sandbox ran \
             {sandbox_ran} after its pasta was killed"
        );
        ensure!(
            emptied,
            "the row's sandbox remained after its group's SIGKILL"
        );
    }
    Ok(())
}

/// U-4: the parent-death signal follows the thread that spawned the child,
/// not the process: a child that `process::spawn` started on a thread that
/// has since ended is killed, while one it started on this thread runs on.
fn the_parent_death_signal_follows_the_spawning_thread(_tools: &Tools) -> Result<(), String> {
    use std::os::unix::process::ExitStatusExt;
    fn spawned(sleep: &Path) -> Result<std::process::Child, String> {
        let mut command = Command::new(sleep);
        command.arg("60");
        super::process::spawn(&mut command)
            .map_err(|error| format!("spawn failed: {}", error.kind()))
    }
    let sleep = on_path("sleep").ok_or("sleep is not on PATH")?;
    let mut here = spawned(&sleep)?;
    let there = std::thread::scope(|scope| scope.spawn(|| spawned(&sleep)).join())
        .unwrap_or_else(|_| Err("the spawning thread panicked".to_owned()));
    // The spawning thread has ended: its child gets the parent-death signal.
    let outcome = there.map(|mut child| {
        let mut status = None;
        until(500, || {
            status = child.try_wait().ok().flatten();
            status.is_some()
        });
        let _ = child.kill();
        let _ = child.wait();
        status
    });
    let here_runs = matches!(here.try_wait(), Ok(None));
    let _ = here.kill();
    let _ = here.wait();
    let status = outcome?;
    eprintln!(
        "U-4 a child spawned on a thread that ended: {status:?}; one spawned on this thread \
         runs: {here_runs}"
    );
    ensure!(
        status.is_some_and(|status| status.signal() == Some(libc::SIGKILL)),
        "the child of the ended thread was not killed: {status:?}"
    );
    ensure!(here_runs, "the child of this thread was killed");
    Ok(())
}

/// The children that the calling thread forked.
fn thread_children() -> Vec<u32> {
    fs::read_to_string("/proc/thread-self/children")
        .map(|text| {
            text.split_whitespace()
                .filter_map(|word| word.parse().ok())
                .collect()
        })
        .unwrap_or_default()
}

/// This process's children that are a stage's first process for the worker
/// whose control folder is `control`, with their stage: `launch` (then
/// bubblewrap), whose environment holds `launch`'s words, or pasta, whose
/// process ID its script wrote to `pasta_pid` (pasta makes itself not
/// dumpable, so its environment cannot be read).
fn stage_processes(control: &Path, pasta_pid: &Path) -> Vec<(String, u32)> {
    let own = std::process::id();
    let pasta: Option<u32> = read_text(pasta_pid).trim().parse().ok();
    let mut found: Vec<(String, u32)> = processes()
        .into_iter()
        .filter(|(pid, _)| proc_stat(*pid).is_some_and(|stat| stat.parent == own))
        .filter_map(|(pid, path)| {
            if Some(pid) == pasta {
                return Some(("harness".to_owned(), pid));
            }
            let environment = fs::read(path.join("environ")).ok()?;
            ["prepare", "harness", "pack"]
                .into_iter()
                .find(|stage| {
                    let needle = format!("[\"launch\",\"{stage}\",\"{}\"", control.display());
                    contains(&environment, needle.as_bytes())
                })
                .map(|stage| (stage.to_owned(), pid))
        })
        .collect();
    found.dedup();
    found
}

/// U-4: the host spawns every stage's first process on the thread that asks
/// it (`start_run`, `finished`), so each stage is a child of that thread, which
/// is the dispatcher's thread and lives as long as its runs. A host that
/// spawned from another thread (a pump, a helper) fails the row.
fn the_host_spawns_on_the_calling_thread(tools: &Tools) -> Result<(), String> {
    let fixture = Fixture::new(tools);
    let go = fixture.home().join("go");
    let pid_file = fixture.scratch.path().join("pasta-pid");
    let real = fixture.tools.pasta.display().to_string();
    let mut options = scripted(
        "n=0\nwhile [ ! -e \"$HOME/go\" ] && [ $n -lt 6000 ]; do sleep 0.01; n=$((n+1)); done\n",
    );
    options.tools = Some(Tools {
        pasta: fixture.tool_script(
            "pasta-pid",
            &format!("echo $$ > '{}'\nexec '{real}' \"$@\"", pid_file.display()),
        ),
        ..fixture.tools.clone()
    });
    let mut host = fixture.host(options);
    let mut run = start_run(&mut host, &fixture.request(HARNESS))?;
    let mut seen: BTreeMap<String, Vec<(u32, bool)>> = BTreeMap::new();
    // Looked at right after each call that may have spawned a stage, so that
    // a short stage is seen before it can end.
    let look = |seen: &mut BTreeMap<String, Vec<(u32, bool)>>| {
        let mine = thread_children();
        for (stage, pid) in stage_processes(fixture.control(), &pid_file) {
            seen.entry(stage)
                .or_default()
                .push((pid, mine.contains(&pid)));
        }
    };
    look(&mut seen);
    let mut end = None;
    for _ in 0..END_STEPS {
        end = run.finished();
        look(&mut seen);
        if end.is_some() {
            break;
        }
        if seen.contains_key("harness") && !go.exists() {
            fs::write(&go, "").map_err(|error| error.kind().to_string())?;
        }
        sleeper(STEP);
    }
    let summary: Vec<String> = seen
        .iter()
        .map(|(stage, samples)| {
            let off = samples.iter().filter(|(_, mine)| !mine).count();
            format!(
                "{stage}: {} samples, {off} not this thread's",
                samples.len()
            )
        })
        .collect();
    eprintln!("U-4 the host's stages: {summary:?}; the run ended {end:?}");
    let end = end.ok_or("the run had not ended after 20 s")?;
    ends_with(end, RunEnd::Exited(0))?;
    for stage in ["prepare", "harness", "pack"] {
        let samples = seen
            .get(stage)
            .ok_or_else(|| format!("{stage}'s first process was never seen"))?;
        ensure!(
            samples.iter().all(|(_, mine)| *mine),
            "{stage}'s first process was not a child of the thread that asked the host: {samples:?}"
        );
    }
    Ok(())
}

/// U-4 by construction: the host and its runs are not `Send`, so they stay on
/// the thread that made them, and every stage is spawned there. (If either
/// were `Send`, the probe below would be ambiguous and this would not build.)
trait SendProbe<A> {
    fn probe() {}
}
impl<T: ?Sized> SendProbe<()> for T {}
impl<T: ?Sized + Send> SendProbe<u8> for T {}
const _: fn() = || {
    let _ = <SandboxHost as SendProbe<_>>::probe;
    let _ = <SandboxRun as SendProbe<_>>::probe;
};

type Experiment = (&'static str, fn(&Tools) -> Result<(), String>);

#[test]
fn the_design_checkpoint() {
    let Some(kit) = sandbox_or_skip("factory::host_tests::the_design_checkpoint") else {
        return;
    };
    let tools = kit.tools.clone();
    let experiments: [Experiment; 22] = [
        (
            "F-15 1 no host port is forwarded in; the gateway is not the host",
            no_host_port_is_forwarded_in,
        ),
        (
            "F-15 1 no port listened on inside is bound on the host",
            no_port_is_forwarded_out,
        ),
        (
            "F-15 2 the rules refuse the host's addresses and the metadata",
            the_rules_refuse_the_host_and_the_metadata,
        ),
        (
            "F-15 2 the harness cannot remove a rule",
            the_harness_cannot_remove_a_rule,
        ),
        (
            "F-15 3 resolv.conf through links",
            resolv_conf_through_links,
        ),
        (
            "F-15 6 pasta closes inherited descriptors",
            pasta_closes_inherited_descriptors,
        ),
        (
            "F-15 6 ip before bwrap, told apart by group",
            ip_before_bwrap_and_how_to_tell_them_apart,
        ),
        (
            "U-7 the harness is found through pasta",
            the_harness_is_found_through_pasta,
        ),
        (
            "U-7 after a kill, the sandbox is gone when pasta's group is empty",
            after_a_kill_the_sandbox_is_gone_when_pastas_group_is_empty,
        ),
        ("F-15 7 the keyring is closed", the_keyring_is_closed),
        (
            "F-15 7 nested namespaces and the work root's mode",
            nested_namespaces_and_the_work_roots_mode,
        ),
        (
            "F-15 9 a FIFO config holds libgit2",
            a_fifo_config_holds_libgit2,
        ),
        (
            "F-15 10 a bwrap that fails after cloning",
            a_bwrap_that_fails_after_cloning,
        ),
        (
            "F-15 10 the host's addresses are read on the host",
            the_hosts_addresses_are_read_on_the_host,
        ),
        (
            "Part D a pack stage's process 1 is a host process",
            a_pack_stages_process_1_is_a_host_process,
        ),
        (
            "F-15 4 SIGTERM reaches the harness only through process 1's group",
            sigterm_reaches_the_harness_only_through_process_1,
        ),
        (
            "F-15 4 pasta exits with its command's status",
            pasta_exits_with_its_commands_status,
        ),
        (
            "F-15 4 a killed pasta takes its sandbox",
            a_killed_pasta_takes_its_sandbox,
        ),
        (
            "F-15 5 a killed parent leaves pasta without a parent-death signal",
            a_killed_parent_leaves_pasta,
        ),
        (
            "F-15 5 a pasta killed before bwrap leaves its command",
            a_pasta_killed_before_bwrap_leaves_its_command,
        ),
        (
            "U-4 the parent-death signal follows the spawning thread",
            the_parent_death_signal_follows_the_spawning_thread,
        ),
        (
            "U-4 the host spawns every stage on the calling thread",
            the_host_spawns_on_the_calling_thread,
        ),
    ];
    let mut failures = Vec::new();
    for (name, experiment) in experiments {
        match std::panic::catch_unwind(AssertUnwindSafe(|| experiment(&tools))) {
            Ok(Ok(())) => eprintln!("passed: {name}"),
            Ok(Err(reason)) => failures.push(format!("{name}: {reason}")),
            Err(_) => failures.push(format!("{name}: the row panicked")),
        }
    }
    assert!(
        failures.is_empty(),
        "experiments failed:\n{}",
        failures.join("\n")
    );
}

// The harness home (K-4) -----------------------------------------------------

/// Every entry under `root`, links not followed, as `d <path>`, `f <path>` or
/// `l <path> -> <target>`, in order.
fn tree(root: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut pending = vec![root.to_owned()];
    while let Some(folder) = pending.pop() {
        for entry in fs::read_dir(&folder).into_iter().flatten().flatten() {
            let path = entry.path();
            let name = path.strip_prefix(root).unwrap().display().to_string();
            let kind = fs::symlink_metadata(&path).unwrap().file_type();
            if kind.is_symlink() {
                let target = fs::read_link(&path).unwrap();
                found.push(format!("l {name} -> {}", target.display()));
            } else if kind.is_dir() {
                found.push(format!("d {name}"));
                pending.push(path);
            } else {
                found.push(format!("f {name}"));
            }
        }
    }
    found.sort();
    found
}

/// A first run's scripted harness leaves files in the home; a second run, with
/// two sources (a folder with a link inside, and a file whose text holds the
/// operator's home), a third that is gone by the time the run starts, and a
/// `rewrite` file, finds the home holding exactly the copies and the rewritten
/// text, and nothing of the first run.
#[test]
fn the_home_is_rebuilt() {
    let Some(kit) = sandbox_or_skip("factory::host_tests::the_home_is_rebuilt") else {
        return;
    };
    if let Err(reason) = the_home_is_rebuilt_in(&kit.tools) {
        panic!("{reason}");
    }
}

fn the_home_is_rebuilt_in(tools: &Tools) -> Result<(), String> {
    let fixture = Fixture::new(tools);
    let leave = "echo first > \"$HOME/first-run.txt\"\nmkdir -p \"$HOME/.claude/skills\"\n\
                 echo stale > \"$HOME/.claude/skills/stale\"\nexit 0\n";
    let mut host = fixture.host(scripted(leave));
    ends_with(
        run_to_end(&mut host, &fixture.request(HARNESS))?,
        RunEnd::Exited(0),
    )?;
    drop(host);
    ensure!(
        present(&fixture.home().join("first-run.txt")),
        "the first run left nothing in the home"
    );

    let sources = fixture.scratch.path().join("sources");
    let folder = sources.join("skills");
    fs::create_dir_all(folder.join("inner")).expect("a source folder");
    fs::write(folder.join("a.txt"), "a").expect("a file");
    fs::write(folder.join("inner/b.txt"), "b").expect("a file");
    symlink("a.txt", folder.join("ln")).expect("a link");
    symlink("/nonexistent", folder.join("dangling")).expect("a link");
    let operator = fixture.scratch.path().join("operator");
    let file = sources.join("cfg.json");
    fs::write(
        &file,
        format!("{{\"dir\":\"{}/.claude\"}}", operator.display()),
    )
    .expect("a file");
    let gone = sources.join("gone.txt");
    fs::write(&gone, "gone").expect("a file");

    let mut settings = fixture.settings(scripted("exit 0"));
    settings.operator_home = operator;
    settings
        .harnesses
        .get_mut(HARNESS)
        .expect("the harness")
        .rewrite = vec![PathBuf::from(".claude/cfg.json")];
    settings.home_sources.insert(
        HARNESS.to_owned(),
        [
            (&folder, ".claude/skills"),
            (&file, ".claude/cfg.json"),
            (&gone, ".gone.txt"),
        ]
        .map(|(source, target)| HomeSource {
            source: source.clone(),
            target: PathBuf::from(target),
        })
        .to_vec(),
    );
    let mut host = SandboxHost::new(settings);
    // Gone after the host started, before the run did.
    fs::remove_file(&gone).expect("the source goes");
    ends_with(
        run_to_end(&mut host, &fixture.request(HARNESS))?,
        RunEnd::Exited(0),
    )?;
    let wanted = [
        "d .claude",
        "d .claude/skills",
        "d .claude/skills/inner",
        "f .claude/cfg.json",
        "f .claude/skills/a.txt",
        "f .claude/skills/inner/b.txt",
        "l .claude/skills/dangling -> /nonexistent",
        "l .claude/skills/ln -> a.txt",
    ]
    .map(str::to_owned)
    .to_vec();
    let found = tree(&fixture.home());
    ensure!(
        found == wanted,
        "the home holds {found:#?}, not {wanted:#?}"
    );
    let text = read_text(&fixture.home().join(".claude/cfg.json"));
    ensure!(
        text == format!("{{\"dir\":\"{}/.claude\"}}", fixture.home().display()),
        "the rewritten file reads {text:?}"
    );
    fixture.ensure_packed("pack did not run after the harness")?;

    // An imported login's file is in `prepare`'s sandbox alone, at its own
    // name, and the import runs there with its caches in the sandbox's /tmp
    // after the home is filled; a failing import fails `prepare`.
    let logins = fixture.factory.join("logins").join(HARNESS);
    fs::create_dir_all(&logins).expect("the login's folder");
    fs::write(logins.join("auth.json"), "{\"kept\":true}").expect("the login");
    let import = |script: &str| {
        let mut settings = fixture.settings(scripted("exit 0"));
        let spec = settings.harnesses.get_mut(HARNESS).expect("the harness");
        spec.login = Some(Login::Imported {
            command: vec!["signin".to_owned()],
            export: vec!["export".to_owned()],
            import: ["/bin/sh", "-c", script, "import"]
                .map(str::to_owned)
                .to_vec(),
        });
        SandboxHost::new(settings)
    };
    let mut host =
        import("cat \"$1\" > \"$HOME/imported\"\necho \"$XDG_CACHE_HOME\" > \"$HOME/xdg\"");
    ends_with(
        run_to_end(&mut host, &fixture.request(HARNESS))?,
        RunEnd::Exited(0),
    )?;
    ensure!(
        tree(&fixture.home()) == ["f imported", "f xdg"],
        "the home holds {:?}",
        tree(&fixture.home())
    );
    ensure!(
        read_text(&fixture.home().join("imported")) == "{\"kept\":true}",
        "the import did not read the login's file"
    );
    ensure!(
        read_text(&fixture.home().join("xdg")).starts_with("/tmp/"),
        "the import's cache is not in /tmp"
    );
    let mut host = import("exit 5");
    ends_with(
        run_to_end(&mut host, &fixture.request(HARNESS))?,
        RunEnd::Failed(HostFailure::PrepareFailed),
    )?;
    Ok(())
}

// The login in a run (K-5) ---------------------------------------------------

/// A made-up token of K-7's form.
const TOKEN: &str = "made-up-token.0123456789_ABCDEFGHIJ-klmnopq";
/// Another, which `factory login` leaves in its place.
const NEW_TOKEN: &str = "replaced-token.9876543210_ZYXWVUTSRQ-ponmlkj";
/// The variable a token login sets.
const TOKEN_VARIABLE: &str = "CLAUDE_CODE_OAUTH_TOKEN";

fn token_login() -> Login {
    Login::Token {
        command: vec!["signin".to_owned()],
        variable: TOKEN_VARIABLE.to_owned(),
    }
}

fn shared_login(files: &[&str], links: &[&str]) -> Login {
    Login::Shared {
        command: vec!["signin".to_owned()],
        files: files.iter().map(PathBuf::from).collect(),
        links: links.iter().map(PathBuf::from).collect(),
    }
}

fn imported_login(import: &str) -> Login {
    Login::Imported {
        command: vec!["signin".to_owned()],
        export: vec!["export".to_owned()],
        import: ["/bin/sh", "-c", import, "import"]
            .map(str::to_owned)
            .to_vec(),
    }
}

/// `logins/<name>` under the factory directory, made private.
fn logins_folder(fixture: &Fixture, name: &str) -> PathBuf {
    let logins = fixture.factory.join("logins");
    let folder = logins.join(name);
    fs::create_dir_all(&folder).expect("the login's folder");
    for path in [&logins, &folder] {
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).expect("its mode");
    }
    folder
}

/// Keeps `bytes` as `logins/<name>/<file>`, private, in place of what was.
fn keep(fixture: &Fixture, name: &str, file: &str, bytes: &[u8]) -> PathBuf {
    let path = logins_folder(fixture, name).join(file);
    let _ = fs::remove_file(&path);
    let mut kept = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)
        .expect("the kept login");
    kept.write_all(bytes).expect("the login's bytes");
    path
}

/// A host whose one harness is called `name`, runs `script` and has `login`
/// (and whatever `adjust` changes of its profile).
fn login_host(
    fixture: &Fixture,
    name: &str,
    script: &str,
    login: Login,
    adjust: impl FnOnce(&mut HarnessSpec),
) -> SandboxHost {
    let mut settings = fixture.settings(scripted(script));
    let mut spec = settings.harnesses.remove(HARNESS).expect("the harness");
    spec.name = name.to_owned();
    spec.login = Some(login);
    if name == "codex" {
        // As the built-in has it: Codex's rules judge the login.
        spec.error_event = Some(ErrorEvent::Codex);
    }
    adjust(&mut spec);
    settings.harnesses.insert(name.to_owned(), spec);
    SandboxHost::new(settings)
}

/// Where a scripted harness writes what it saw: its working directory, the
/// ticket's worktree.
fn worktree_file(fixture: &Fixture, name: &str) -> PathBuf {
    fixture.request(HARNESS).worktree().join(name)
}

/// The processes whose command line holds `needle`.
fn on_a_command_line(needle: &[u8]) -> Vec<u32> {
    processes()
        .into_iter()
        .filter(|(_, path)| {
            fs::read(path.join("cmdline")).is_ok_and(|bytes| contains(&bytes, needle))
        })
        .map(|(pid, _)| pid)
        .collect()
}

/// The files of the factory directory, `logins/` apart, that hold `needle`.
fn files_holding(fixture: &Fixture, needle: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut pending = vec![fixture.factory.clone()];
    while let Some(folder) = pending.pop() {
        if folder == fixture.factory.join("logins") {
            continue;
        }
        for entry in fs::read_dir(&folder).into_iter().flatten().flatten() {
            let path = entry.path();
            let kind = fs::symlink_metadata(&path).unwrap().file_type();
            if kind.is_dir() {
                pending.push(path);
            } else if kind.is_file()
                && fs::read(&path).is_ok_and(|bytes| contains(&bytes, needle.as_bytes()))
            {
                found.push(path);
            }
        }
    }
    found
}

/// What a start the host refused leaves: `failed:harness_failed`, before
/// anything started.
fn refused_before_anything(
    fixture: &Fixture,
    host: &mut SandboxHost,
    harness: &str,
) -> Result<(), String> {
    // An earlier run's hand-over file, left by a dispatcher that was killed:
    // a start that is refused for its login removes it too.
    fs::write(hand_over_file(fixture), b"an earlier run's token").expect("a leftover file");
    match host.start(&fixture.request(harness)) {
        Err(HostFailure::HarnessFailed) => {}
        Err(other) => return Err(format!("start answered {other}, not harness_failed")),
        Ok(_) => return Err("start returned a run".to_owned()),
    }
    ensure!(
        !present(&hand_over_file(fixture)),
        "an earlier run's hand-over file is left"
    );
    ensure!(
        !present(&fixture.folders.input.join("request")),
        "a request was written"
    );
    ensure!(!present(&fixture.log()), "a log was opened");
    ensure!(
        !present(&fixture.control().join("info-prepare")),
        "prepare was started"
    );
    Ok(())
}

/// The hand-over file of the token (design Part C).
fn hand_over_file(fixture: &Fixture) -> PathBuf {
    fixture.control().join("secret-harness")
}

/// The parent of `pid`, from its `stat`.
fn parent_of(pid: u32) -> Option<u32> {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    stat.rsplit_once(')')?
        .1
        .split_whitespace()
        .nth(1)?
        .parse()
        .ok()
}

/// The harness stage's processes: its first process (pasta, which this
/// test's host started), and everything under it. Pasta's own environment is
/// not readable (it makes itself non-dumpable), so it is found from a
/// process under it whose environment names the worker's control folder in
/// `launch`'s words: the first of its ancestors that this test started.
fn harness_stage_tree(control: &Path) -> Result<Vec<u32>, String> {
    let own = std::process::id();
    let needle = format!("[\"launch\",\"harness\",\"{}\"", control.display());
    let under = processes()
        .into_iter()
        .find_map(|(pid, path)| {
            let environment = fs::read(path.join("environ")).ok()?;
            contains(&environment, needle.as_bytes()).then_some(pid)
        })
        .ok_or("no process of the harness stage names its worker")?;
    let mut first = under;
    while let Some(parent) = parent_of(first) {
        if parent == own {
            break;
        }
        if parent <= 1 {
            return Err("the harness stage's first process is not this test's child".to_owned());
        }
        first = parent;
    }
    let mut tree = vec![first];
    let mut at = 0;
    while at < tree.len() {
        for child in children_of_every_thread(tree[at]) {
            if !tree.contains(&child) {
                tree.push(child);
            }
        }
        at += 1;
    }
    Ok(tree)
}

/// The names (`comm`) of the processes of `tree` whose environment holds
/// `needle`. A process that has gone is passed over, and so is pasta, whose
/// environment nobody can read; any other whose environment cannot be read
/// is a failure, never a pass.
fn environment_holders(tree: &[u32], needle: &str) -> Result<Vec<String>, String> {
    let mut holders = Vec::new();
    for pid in tree {
        let comm = fs::read_to_string(format!("/proc/{pid}/comm"))
            .unwrap_or_default()
            .trim()
            .to_owned();
        match fs::read(format!("/proc/{pid}/environ")) {
            Ok(bytes) if contains(&bytes, needle.as_bytes()) => holders.push(comm),
            Ok(_) => {}
            Err(error)
                if error.kind() == std::io::ErrorKind::NotFound
                    || error.raw_os_error() == Some(libc::ESRCH) => {}
            Err(_) if comm.starts_with("pasta") || comm.starts_with("passt") => {}
            Err(error) => {
                return Err(format!(
                    "the environment of process {pid} ({comm}) cannot be read: {:?}",
                    error.kind()
                ));
            }
        }
    }
    Ok(holders)
}

/// A token login's harness that prints its token and writes what it saw,
/// then waits at the gate; the token is in no command line meanwhile, the
/// hand-over file is gone and only the harness's own process holds the token
/// in its environment (K-5's token table, rows 1, 3 and 4).
fn the_token_reaches_the_harness(tools: &Tools) -> Result<(), String> {
    let fixture = Fixture::new(tools);
    keep(&fixture, HARNESS, "token", format!("{TOKEN}\n").as_bytes());
    let gate = Gate::new(&fixture);
    let script = format!(
        "echo \"$CLAUDE_CODE_OAUTH_TOKEN\" > seen-token\n\
         echo \"the token is $CLAUDE_CODE_OAUTH_TOKEN\"\n\
         echo \"and again $CLAUDE_CODE_OAUTH_TOKEN\" >&2\n{}",
        gate.script(0)
    );
    let mut host = login_host(&fixture, HARNESS, &script, token_login(), |_| {});
    let end = run_gated(&mut host, &fixture.request(HARNESS), &gate, || {
        let on_lines: Vec<u32> = on_a_command_line(TOKEN.as_bytes());
        ensure!(
            on_lines.is_empty(),
            "the token is on the command line of processes {on_lines:?}"
        );
        ensure!(
            !present(&hand_over_file(&fixture)),
            "the hand-over file is there while the harness runs"
        );
        let tree = harness_stage_tree(fixture.control())?;
        let holders = environment_holders(&tree, TOKEN)?;
        ensure!(
            !holders.is_empty(),
            "no process of the run holds the token in its environment"
        );
        ensure!(
            holders.iter().all(|comm| comm == "sh"),
            "a process other than the harness holds the token in its environment: {holders:?}"
        );
        Ok(())
    })?;
    ends_with(end, RunEnd::Exited(0))?;
    let seen = read_text(&worktree_file(&fixture, "seen-token"));
    ensure!(
        seen.trim_end() == TOKEN,
        "the harness's environment holds {seen:?}"
    );
    fs::remove_file(worktree_file(&fixture, "seen-token")).expect("the harness's own file");
    let log = fixture.log_text();
    ensure!(
        log.contains("the token is [login]\n") && log.contains("and again [login]\n"),
        "the log does not hold [login] where the token was printed: {log:?}"
    );
    ensure!(!log.contains(TOKEN), "the log holds the token");
    let holding = files_holding(&fixture, TOKEN);
    ensure!(
        holding.is_empty(),
        "the token is in the run's files {holding:?}"
    );
    ensure!(
        !present(&hand_over_file(&fixture)),
        "the hand-over file is left after the run"
    );
    Ok(())
}

/// K-5's token table: the token replaced between the run's start and the
/// harness stage (the harness gets, and the redaction knows, the first); a
/// profile variable whose value is `--args`; a token as long as K-7 allows.
fn the_token_is_the_one_read_at_the_start(tools: &Tools) -> Result<(), String> {
    let fixture = Fixture::new(tools);
    let long: String = "aB1_-.".repeat(683)[..4096].to_owned();
    ensure!(long.len() == 4096, "the long token is {}", long.len());
    let token = keep(&fixture, HARNESS, "token", long.as_bytes());
    let script = "echo \"$CLAUDE_CODE_OAUTH_TOKEN\" > seen-token\n\
                  echo \"$X\" > seen-x\necho \"$Y\" > seen-y\necho \"$Z\" > seen-z\n\
                  echo \"printed $CLAUDE_CODE_OAUTH_TOKEN\"\nexit 0";
    let mut host = login_host(&fixture, HARNESS, script, token_login(), |spec| {
        spec.environment = vec![
            ("X".to_owned(), "--args".to_owned()),
            ("Y".to_owned(), "{home}/y".to_owned()),
            ("Z".to_owned(), "--secret".to_owned()),
        ];
    });
    let mut run = begin(&mut host, &fixture.request(HARNESS))?;
    // `factory login` leaves another token behind the host's back.
    fs::remove_file(&token).expect("the old token");
    keep(&fixture, HARNESS, "token", NEW_TOKEN.as_bytes());
    let end = drive(run.as_mut(), &mut || Ok(()))?;
    ends_with(end, RunEnd::Exited(0))?;
    let seen = read_text(&worktree_file(&fixture, "seen-token"));
    ensure!(
        seen.trim_end() == long,
        "the harness did not get the token read at the start"
    );
    ensure!(
        read_text(&worktree_file(&fixture, "seen-x")).trim_end() == "--args",
        "a variable whose value is --args did not reach the harness as it is"
    );
    ensure!(
        read_text(&worktree_file(&fixture, "seen-y")).trim_end()
            == format!("{}/y", fixture.home().display()),
        "{{home}} was not filled in"
    );
    ensure!(
        read_text(&worktree_file(&fixture, "seen-z")).trim_end() == "--secret",
        "a variable whose value is --secret did not reach the harness as it is"
    );
    for name in ["seen-token", "seen-x", "seen-y", "seen-z"] {
        fs::remove_file(worktree_file(&fixture, name)).expect("the harness's own file");
    }
    let log = fixture.log_text();
    ensure!(
        log.contains("printed [login]\n") && !log.contains(&long) && !log.contains(NEW_TOKEN),
        "the log is not redacted of the token read at the start: {log:?}"
    );
    ensure!(
        files_holding(&fixture, &long[..64]).is_empty(),
        "the token is in the run's files"
    );
    Ok(())
}

/// K-5's token table, the file that carried the token: a file an earlier run
/// left (a link, here) is gone after a run that ended before the harness
/// stage, and after one whose harness stage could not start or was never
/// reached by `launch`.
fn the_hand_over_file_does_not_outlive_the_run(tools: &Tools) -> Result<(), String> {
    for how in [
        "prepare fails",
        "pasta cannot be started",
        "pasta starts but cannot set itself up",
    ] {
        let fixture = Fixture::new(tools);
        keep(&fixture, HARNESS, "token", TOKEN.as_bytes());
        let mut options = scripted(": > \"$HOME/ran\"");
        match how {
            "prepare fails" => {
                fs::remove_file(fixture.folders.input.join("pack")).expect("the pack in");
            }
            "pasta cannot be started" => {
                options.tools = Some(Tools {
                    pasta: PathBuf::from("/nonexistent/pasta"),
                    ..fixture.tools.clone()
                });
            }
            _ => {
                options.tools = Some(Tools {
                    pasta: fixture
                        .tool_script("pasta-fails", "echo 'pasta: no namespace' >&2\nexit 1"),
                    ..fixture.tools.clone()
                });
            }
        }
        let mut settings = fixture.settings(options);
        settings
            .harnesses
            .get_mut(HARNESS)
            .expect("the harness")
            .login = Some(token_login());
        let mut host = SandboxHost::new(settings);
        symlink("/nonexistent", hand_over_file(&fixture)).expect("an earlier run's file");
        let end = run_to_end(&mut host, &fixture.request(HARNESS))?;
        let wanted = if how == "prepare fails" {
            HostFailure::PrepareFailed
        } else {
            HostFailure::HarnessFailed
        };
        ends_with(end, RunEnd::Failed(wanted)).map_err(|reason| format!("{how}: {reason}"))?;
        ensure!(
            !present(&hand_over_file(&fixture)),
            "{how}: the hand-over file is left after the run"
        );
        ensure!(
            !present(&fixture.home().join("ran")),
            "{how}: the harness ran"
        );
        let holding = files_holding(&fixture, TOKEN);
        ensure!(
            holding.is_empty(),
            "{how}: the token is in the run's files {holding:?}"
        );
    }
    Ok(())
}

/// A start the host refuses (R-12): `failed:harness_failed` before anything
/// starts, whatever is wrong with the kept login; none of them blocks.
fn an_unusable_login_stops_the_run(tools: &Tools) -> Result<(), String> {
    fn codex() -> Login {
        shared_login(&[".codex/auth.json"], &[".codex/auth.json"])
    }
    fn custom() -> Login {
        shared_login(&["auth.json"], &["auth.json"])
    }
    fn imported() -> Login {
        imported_login("exit 0")
    }
    fn token() -> Login {
        token_login()
    }
    let over_a_mebibyte = format!(
        "{{\"tokens\":{{}},\"pad\":\"{}\"}}",
        "a".repeat(1024 * 1024)
    );
    let long_valid = "a".repeat(4097);
    let too_big = "a".repeat(16 * 1024 + 1);
    let cases: Vec<(String, &'static str, Login, &'static str, Vec<u8>)> = vec![
        (
            "an empty token".into(),
            HARNESS,
            token(),
            "token",
            Vec::new(),
        ),
        (
            "a line break only".into(),
            HARNESS,
            token(),
            "token",
            b"\n".to_vec(),
        ),
        (
            "a token too short".into(),
            HARNESS,
            token(),
            "token",
            b"abcdefghij0123456789"[..19].to_vec(),
        ),
        (
            "a token too long".into(),
            HARNESS,
            token(),
            "token",
            long_valid.into_bytes(),
        ),
        (
            "a token over the bound".into(),
            HARNESS,
            token(),
            "token",
            too_big.into_bytes(),
        ),
        (
            "a token with a space".into(),
            HARNESS,
            token(),
            "token",
            b"made-up-token with-a-space-in-it".to_vec(),
        ),
        (
            "a token with a line break inside".into(),
            HARNESS,
            token(),
            "token",
            b"made-up-token-0123456789\nand-another-line".to_vec(),
        ),
        (
            "a token with a carriage return".into(),
            HARNESS,
            token(),
            "token",
            b"made-up-token-0123456789-ab\r\n".to_vec(),
        ),
        (
            "a token with a quote".into(),
            HARNESS,
            token(),
            "token",
            b"made-up-token-0123456789-'ab".to_vec(),
        ),
        (
            "a Codex file that is not JSON".into(),
            "codex",
            codex(),
            "auth.json",
            b"not json".to_vec(),
        ),
        (
            "a Codex file that is not an object".into(),
            "codex",
            codex(),
            "auth.json",
            b"[]".to_vec(),
        ),
        (
            "a Codex file with neither tokens nor a key".into(),
            "codex",
            codex(),
            "auth.json",
            b"{}".to_vec(),
        ),
        (
            "a Codex file whose tokens are not an object".into(),
            "codex",
            codex(),
            "auth.json",
            b"{\"tokens\":\"x\"}".to_vec(),
        ),
        (
            "a Codex file whose key is not a string".into(),
            "codex",
            codex(),
            "auth.json",
            b"{\"OPENAI_API_KEY\":null}".to_vec(),
        ),
        (
            "a Codex file over 1 MiB".into(),
            "codex",
            codex(),
            "auth.json",
            over_a_mebibyte.clone().into_bytes(),
        ),
        (
            "an OpenCode export over 1 MiB".into(),
            "opencode",
            imported(),
            "auth.json",
            over_a_mebibyte.into_bytes(),
        ),
        (
            "an empty Codex file".into(),
            "codex",
            codex(),
            "auth.json",
            Vec::new(),
        ),
        (
            "an OpenCode export that is not JSON".into(),
            "opencode",
            imported(),
            "auth.json",
            b"nope".to_vec(),
        ),
        (
            "an OpenCode export that is not an object".into(),
            "opencode",
            imported(),
            "auth.json",
            b"[1]".to_vec(),
        ),
        (
            "an empty OpenCode export".into(),
            "opencode",
            imported(),
            "auth.json",
            Vec::new(),
        ),
        (
            "a custom shared file that is empty".into(),
            HARNESS,
            custom(),
            "auth.json",
            Vec::new(),
        ),
    ];
    let mut failures = Vec::new();
    for (name, harness, login, file, bytes) in cases {
        let fixture = Fixture::new(tools);
        keep(&fixture, harness, file, &bytes);
        let mut host = login_host(&fixture, harness, "exit 0", login, |_| {});
        if let Err(reason) = refused_before_anything(&fixture, &mut host, harness) {
            failures.push(format!("{name}: {reason}"));
        }
    }
    // Nothing kept, a link, a folder and a FIFO at the kept name.
    for (name, harness, login) in [
        ("no token", HARNESS, token()),
        ("no Codex file", "codex", codex()),
        ("no OpenCode export", "opencode", imported()),
        ("no custom shared file", HARNESS, custom()),
    ] {
        let fixture = Fixture::new(tools);
        logins_folder(&fixture, harness);
        let mut host = login_host(&fixture, harness, "exit 0", login, |_| {});
        if let Err(reason) = refused_before_anything(&fixture, &mut host, harness) {
            failures.push(format!("{name}: {reason}"));
        }
    }
    for (name, harness, login, file) in [
        ("a token that is a link", HARNESS, token(), "token"),
        ("a Codex file that is a link", "codex", codex(), "auth.json"),
        (
            "an export that is a link",
            "opencode",
            imported(),
            "auth.json",
        ),
    ] {
        let fixture = Fixture::new(tools);
        let elsewhere = fixture.scratch.path().join("elsewhere");
        fs::write(
            &elsewhere,
            if harness == HARNESS {
                TOKEN.as_bytes()
            } else {
                b"{\"tokens\":{}}"
            },
        )
        .expect("a file to link to");
        let folder = logins_folder(&fixture, harness);
        symlink(&elsewhere, folder.join(file)).expect("the link");
        let mut host = login_host(&fixture, harness, "exit 0", login, |_| {});
        if let Err(reason) = refused_before_anything(&fixture, &mut host, harness) {
            failures.push(format!("{name}: {reason}"));
        }
    }
    {
        let fixture = Fixture::new(tools);
        let folder = logins_folder(&fixture, HARNESS);
        fs::create_dir(folder.join("token")).expect("a folder at the name");
        let mut host = login_host(&fixture, HARNESS, "exit 0", token_login(), |_| {});
        if let Err(reason) = refused_before_anything(&fixture, &mut host, HARNESS) {
            failures.push(format!("a folder at the token's name: {reason}"));
        }
    }
    // A FIFO, swapped in after the run's own settings are made and with no
    // writer: a host that blocks on it is let go by a watchdog, and fails.
    for (name, harness, login, file) in [
        ("a FIFO token", HARNESS, token(), "token"),
        ("a FIFO Codex file", "codex", codex(), "auth.json"),
        ("a FIFO export", "opencode", imported(), "auth.json"),
    ] {
        let fixture = Fixture::new(tools);
        let kept = keep(&fixture, harness, file, TOKEN.as_bytes());
        let mut host = login_host(&fixture, harness, "exit 0", login, |_| {});
        fs::remove_file(&kept).expect("the kept file goes");
        assert!(
            Command::new("mkfifo")
                .arg(&kept)
                .status()
                .expect("mkfifo")
                .success()
        );
        let (done, waiting) = std::sync::mpsc::channel::<()>();
        let fifo = kept.clone();
        let watchdog = std::thread::spawn(move || {
            let timed_out = waiting
                .recv_timeout(Duration::from_secs(60))
                .is_err_and(|error| error == std::sync::mpsc::RecvTimeoutError::Timeout);
            if timed_out {
                // Gives a reader that waits for a writer its end of file.
                let _ = OpenOptions::new().write(true).open(&fifo);
            }
            timed_out
        });
        let refused = refused_before_anything(&fixture, &mut host, harness);
        let _ = done.send(());
        let blocked = watchdog.join().unwrap_or(true);
        if blocked {
            failures.push(format!("{name}: the host blocked on the FIFO"));
        } else if let Err(reason) = refused {
            failures.push(format!("{name}: {reason}"));
        }
    }
    ensure!(failures.is_empty(), "{}", failures.join("\n"));
    Ok(())
}

/// What a login of each kind that is usable does start: Codex's file with a
/// key or an object `tokens`, an OpenCode export that is an object.
fn a_usable_login_starts_the_run(tools: &Tools) -> Result<(), String> {
    for (name, harness, login, file, bytes) in [
        (
            "a Codex key",
            "codex",
            shared_login(&[".codex/auth.json"], &[".codex/auth.json"]),
            "auth.json",
            &b"{\"OPENAI_API_KEY\":\"sk-made-up-key-0123456789\"}"[..],
        ),
        (
            "Codex's tokens",
            "codex",
            shared_login(&[".codex/auth.json"], &[".codex/auth.json"]),
            "auth.json",
            &b"{\"tokens\":{}}"[..],
        ),
        (
            "an OpenCode export",
            "opencode",
            imported_login("exit 0"),
            "auth.json",
            &b"{}"[..],
        ),
        (
            "the shortest token",
            HARNESS,
            token_login(),
            "token",
            &b"abcdefghij0123456789"[..],
        ),
    ] {
        let fixture = Fixture::new(tools);
        keep(&fixture, harness, file, bytes);
        let mut host = login_host(&fixture, harness, "exit 0", login, |_| {});
        let end = run_to_end(&mut host, &fixture.request(harness))?;
        ends_with(end, RunEnd::Exited(0)).map_err(|reason| format!("{name}: {reason}"))?;
    }
    Ok(())
}

/// A shared login's folder is in the harness's sandbox, read-write, and the
/// home's link leads into it: a renewal by a temporary file and a rename
/// there shows through the link and in `logins/<harness>/` afterwards; the
/// values the login held are redacted from the log, a short one and the
/// other keys are not.
fn a_shared_login_is_written_through(tools: &Tools) -> Result<(), String> {
    let fixture = Fixture::new(tools);
    let first = "first-secret-value-0123456789abcdef";
    let second = "second-secret-value-fedcba9876543210";
    keep(
        &fixture,
        HARNESS,
        "auth.json",
        format!("{{\"access_token\":\"{first}\",\"other\":\"{second}\",\"note\":\"short\"}}")
            .as_bytes(),
    );
    let renewed = "{\"access_token\":\"renewed-value\",\"note\":\"renewed\"}";
    let script = format!(
        "cat \"$HOME/.codex/auth.json\"; echo\n\
         printf '%s' '{renewed}' > /run/manyhands/login/auth.json.tmp\n\
         mv /run/manyhands/login/auth.json.tmp /run/manyhands/login/auth.json\n\
         cat \"$HOME/.codex/auth.json\" > seen-after\nexit 0"
    );
    let mut host = login_host(
        &fixture,
        HARNESS,
        &script,
        shared_login(&["auth.json"], &[".codex/auth.json"]),
        |_| {},
    );
    ends_with(
        run_to_end(&mut host, &fixture.request(HARNESS))?,
        RunEnd::Exited(0),
    )?;
    ensure!(
        read_text(&worktree_file(&fixture, "seen-after")) == renewed,
        "the link did not lead to the renewed file"
    );
    ensure!(
        read_text(
            &fixture
                .factory
                .join("logins")
                .join(HARNESS)
                .join("auth.json")
        ) == renewed,
        "the renewal is not in logins/<harness>/ after the run"
    );
    let log = fixture.log_text();
    ensure!(
        !log.contains(first) && !log.contains(second),
        "the log holds a value of the login: {log:?}"
    );
    ensure!(
        log.contains("\"access_token\":\"[login]\"")
            && log.contains("\"other\":\"[login]\"")
            && log.contains("\"note\":\"short\""),
        "the log does not show the values redacted and the short one kept: {log:?}"
    );
    Ok(())
}

/// Codex's redaction takes its own token fields only: `OPENAI_API_KEY` and
/// `tokens`' three, not another long value of the file, which workers could
/// have written there.
fn codex_redaction_takes_its_token_fields(tools: &Tools) -> Result<(), String> {
    let fixture = Fixture::new(tools);
    let [id, access, refresh, account, other] = [
        "id-token-value-0123456789abcdefghij",
        "access-token-value-0123456789abcdefghij",
        "refresh-token-value-0123456789abcdefghij",
        "account-identifier-0123456789abcdefghij",
        "some-other-long-value-0123456789abcdefghijklmnop",
    ];
    keep(
        &fixture,
        "codex",
        "auth.json",
        format!(
            "{{\"OPENAI_API_KEY\":null,\"tokens\":{{\"id_token\":\"{id}\",\
             \"access_token\":\"{access}\",\"refresh_token\":\"{refresh}\",\
             \"account_id\":\"{account}\"}},\"other\":\"{other}\"}}"
        )
        .as_bytes(),
    );
    let mut host = login_host(
        &fixture,
        "codex",
        "cat \"$HOME/.codex/auth.json\"; echo\nexit 0",
        shared_login(
            &[".codex/auth.json"],
            &[".codex/auth.json", ".codex/auth.lock"],
        ),
        |_| {},
    );
    ends_with(
        run_to_end(&mut host, &fixture.request("codex"))?,
        RunEnd::Exited(0),
    )?;
    let log = fixture.log_text();
    ensure!(
        log.contains("\"account_id\""),
        "the harness did not print the login's file: {log:?}"
    );
    ensure!(
        !log.contains(id) && !log.contains(access) && !log.contains(refresh),
        "the log holds a token field: {log:?}"
    );
    ensure!(
        log.contains(account) && log.contains(other),
        "a value that is not a token field was redacted: {log:?}"
    );
    // A key is redacted too. (One fixture at a time: the seam is the process's.)
    drop(host);
    drop(fixture);
    let fixture = Fixture::new(tools);
    let key = "sk-made-up-api-key-0123456789abcdefghij";
    keep(
        &fixture,
        "codex",
        "auth.json",
        format!("{{\"OPENAI_API_KEY\":\"{key}\"}}").as_bytes(),
    );
    let mut host = login_host(
        &fixture,
        "codex",
        "cat \"$HOME/.codex/auth.json\"; echo\nexit 0",
        shared_login(&[".codex/auth.json"], &[".codex/auth.json"]),
        |_| {},
    );
    ends_with(
        run_to_end(&mut host, &fixture.request("codex"))?,
        RunEnd::Exited(0),
    )?;
    ensure!(
        !fixture.log_text().contains(key) && fixture.log_text().contains("[login]"),
        "the key is not redacted: {:?}",
        fixture.log_text()
    );
    Ok(())
}

/// An imported login is imported in `prepare` (its output is the run's log
/// too, redacted), the harness's sandbox has nothing of it, and a failing
/// import fails `prepare`.
fn an_imported_login_is_imported_in_prepare(tools: &Tools) -> Result<(), String> {
    let fixture = Fixture::new(tools);
    let long = "opencode-secret-value-0123456789abcdef";
    keep(
        &fixture,
        "opencode",
        "auth.json",
        format!(
            "{{\"openai\":{{\"key\":\"{long}\",\"kind\":\"api\",\"short\":\"0123456789abcde\"}}}}"
        )
        .as_bytes(),
    );
    let mut host = login_host(
        &fixture,
        "opencode",
        "cat \"$HOME/imported\"; echo\n\
         ls /run/manyhands/login > seen-login 2>&1\nexit 0",
        imported_login(
            "cat \"$1\" > \"$HOME/imported\"; cat \"$1\"; echo\n\
             if (echo more >> \"$1\") 2>/dev/null; then : > \"$HOME/writable\"; fi",
        ),
        |_| {},
    );
    ends_with_logged(
        run_to_end(&mut host, &fixture.request("opencode"))?,
        RunEnd::Exited(0),
        &fixture,
    )?;
    ensure!(
        read_text(&fixture.home().join("imported")).contains(long),
        "the import did not read the login"
    );
    ensure!(
        !present(&fixture.home().join("writable")),
        "the imported login's file is writable in prepare"
    );
    ensure!(
        read_text(&worktree_file(&fixture, "seen-login")).trim_end() != "auth.json",
        "the harness's sandbox holds the imported login"
    );
    let log = fixture.log_text();
    ensure!(!log.contains(long), "the log holds a value of the export");
    ensure!(
        log.matches("\"key\":\"[login]\"").count() == 2
            && log.contains("\"kind\":\"api\"")
            && log.contains("\"short\":\"0123456789abcde\""),
        "the log does not show prepare's and the harness's output redacted: {log:?}"
    );
    // A failing import fails `prepare`: never counted.
    drop(host);
    drop(fixture);
    let fixture = Fixture::new(tools);
    keep(&fixture, "opencode", "auth.json", b"{\"kept\":true}");
    let mut host = login_host(
        &fixture,
        "opencode",
        "exit 0",
        imported_login("exit 5"),
        |_| {},
    );
    ends_with_logged(
        run_to_end(&mut host, &fixture.request("opencode"))?,
        RunEnd::Failed(HostFailure::PrepareFailed),
        &fixture,
    )
}

/// A token login's host with `pasta` replaced by a script that runs `before`
/// and then `rest`; the harness's script is `: > $HOME/ran`.
fn token_host_with_pasta(fixture: &Fixture, before: &str, rest: &str) -> SandboxHost {
    let mut options = scripted(": > \"$HOME/ran\"");
    options.tools = Some(Tools {
        pasta: fixture.tool_script("pasta", &format!("{before}\n{rest}")),
        ..fixture.tools.clone()
    });
    let mut settings = fixture.settings(options);
    settings
        .harnesses
        .get_mut(HARNESS)
        .expect("the harness")
        .login = Some(token_login());
    SandboxHost::new(settings)
}

/// K-5's token table, row 5: `launch` cannot get the token, or gets one not
/// of K-7's form, and the run ends `failed:harness_failed` with `launch`'s
/// marker, the harness never run, nothing hanging and the file gone. A pasta
/// of the test's own changes the hand-over file and then runs the real one.
fn a_launch_that_cannot_get_the_token(tools: &Tools) -> Result<(), String> {
    for how in [
        "the file is gone",
        "the file holds a token that is not of K-7's form",
        "the file is a FIFO with no writer",
        "the file is a link to a token",
    ] {
        let fixture = Fixture::new(tools);
        keep(&fixture, HARNESS, "token", TOKEN.as_bytes());
        let file = hand_over_file(&fixture);
        let file = file.display();
        let elsewhere = fixture.scratch.path().join("elsewhere");
        fs::write(&elsewhere, TOKEN).expect("a file to link to");
        let change = match how {
            "the file is gone" => format!("rm -f '{file}'"),
            "the file holds a token that is not of K-7's form" => {
                format!("printf 'a token with a space' > '{file}'")
            }
            "the file is a FIFO with no writer" => format!("rm -f '{file}'; mkfifo '{file}'"),
            _ => format!("rm -f '{file}'; ln -s '{}' '{file}'", elsewhere.display()),
        };
        let real = fixture.tools.pasta.display().to_string();
        let mut host = token_host_with_pasta(&fixture, &change, &format!("exec '{real}' \"$@\""));
        let end = run_to_end(&mut host, &fixture.request(HARNESS))?;
        ends_with(end, RunEnd::Failed(HostFailure::HarnessFailed))
            .map_err(|reason| format!("{how}: {reason}"))?;
        ensure!(
            present(&fixture.control().join("launch-failed-harness")),
            "{how}: launch wrote no marker"
        );
        ensure!(
            !present(&fixture.home().join("ran")),
            "{how}: the harness ran"
        );
        ensure!(
            !present(&hand_over_file(&fixture)),
            "{how}: the hand-over file is left"
        );
        let holding = files_holding(&fixture, TOKEN);
        ensure!(
            holding.is_empty(),
            "{how}: the token is in the run's files {holding:?}"
        );
    }
    Ok(())
}

/// K-5's token table, the file's end: a run that the host ends (`end`,
/// `pack_out`, dropping the host) while pasta has not yet reached `launch`
/// leaves no hand-over file once it has ended. A pasta of the test's own
/// says that it started and waits at a FIFO, never running `launch`.
fn the_host_ending_a_run_removes_the_hand_over_file(tools: &Tools) -> Result<(), String> {
    for how in ["end", "pack_out", "the host is dropped"] {
        let fixture = Fixture::new(tools);
        keep(&fixture, HARNESS, "token", TOKEN.as_bytes());
        let started = fixture.scratch.path().join("pasta-started");
        let gate = fixture.scratch.path().join("pasta-gate");
        assert!(
            Command::new("mkfifo")
                .arg(&gate)
                .status()
                .expect("mkfifo")
                .success()
        );
        let rest = format!(
            ": > '{}'\nread -r _ < '{}'\nexit 1",
            started.display(),
            gate.display()
        );
        let mut host = token_host_with_pasta(&fixture, "", &rest);
        let request = fixture.request(HARNESS);
        let mut run = start_run(&mut host, &request)?;
        until_there(&mut run, &started)?;
        ensure!(
            present(&hand_over_file(&fixture)),
            "{how}: the hand-over file is not there while pasta waits"
        );
        match how {
            "end" => {
                end_at_once(&mut run, Duration::from_secs(1))?;
                settle(&mut run)?;
            }
            "pack_out" => {
                let _ = host.pack_out(&request);
            }
            _ => drop(host),
        }
        ensure!(
            !present(&hand_over_file(&fixture)),
            "{how}: the hand-over file is left once the run has ended"
        );
    }
    Ok(())
}

type LoginRow = (&'static str, fn(&Tools) -> Result<(), String>);

/// K-5, in real sandboxes: how each kind of login reaches the harness, the
/// host's look before a run, the redaction, and the token's hand-over row by
/// row. Each row has factory folders of its own.
#[test]
fn the_login_reaches_the_harness() {
    let Some(kit) = sandbox_or_skip("factory::host_tests::the_login_reaches_the_harness") else {
        return;
    };
    let rows: [LoginRow; 10] = [
        (
            "the token reaches the harness and nothing else, redacted",
            the_token_reaches_the_harness,
        ),
        (
            "the token read at the start, a variable --args, the longest token",
            the_token_is_the_one_read_at_the_start,
        ),
        (
            "the hand-over file does not outlive the run",
            the_hand_over_file_does_not_outlive_the_run,
        ),
        (
            "a launch that cannot get the token fails the run",
            a_launch_that_cannot_get_the_token,
        ),
        (
            "a host that ends a run removes the hand-over file",
            the_host_ending_a_run_removes_the_hand_over_file,
        ),
        (
            "an unusable login stops the run before it starts",
            an_unusable_login_stops_the_run,
        ),
        (
            "a usable login starts the run",
            a_usable_login_starts_the_run,
        ),
        (
            "a shared login is written through",
            a_shared_login_is_written_through,
        ),
        (
            "Codex's redaction takes its token fields",
            codex_redaction_takes_its_token_fields,
        ),
        (
            "an imported login is imported in prepare",
            an_imported_login_is_imported_in_prepare,
        ),
    ];
    let mut failures = Vec::new();
    for (name, row) in rows {
        match std::panic::catch_unwind(AssertUnwindSafe(|| row(&kit.tools))) {
            Ok(Ok(())) => eprintln!("passed: {name}"),
            Ok(Err(reason)) => failures.push(format!("{name}: {reason}")),
            Err(_) => failures.push(format!("{name}: the row panicked")),
        }
    }
    assert!(failures.is_empty(), "rows failed:\n{}", failures.join("\n"));
}

// Rate limits (K-6) -----------------------------------------------------------

/// A Claude `result` event that is an error and carries a limit's message
/// (K-2's error event; one of the built-in's patterns matches the message).
const LIMIT_EVENT: &str = r#"{"type":"result","subtype":"success","is_error":true,"result":"Claude AI usage limit reached|1700000000"}"#;
/// An error event of a refused login.
const REFUSED_EVENT: &str = r#"{"type":"result","subtype":"success","is_error":true,"result":"Invalid API key · Please run /login"}"#;
/// The same event with a message no pattern matches.
const OTHER_EVENT: &str =
    r#"{"type":"result","subtype":"success","is_error":true,"result":"The request failed"}"#;

/// The script that prints `line` to the harness's standard output.
fn prints(line: &str) -> String {
    format!("printf '%s\\n' '{line}'\n")
}

/// A script that prints `count` ordinary lines to a stream (`>&2` for the
/// standard error).
fn filler(count: usize, stream: &str) -> String {
    format!("n=0\nwhile [ $n -lt {count} ]; do echo \"line $n\"{stream}; n=$((n+1)); done\n")
}

/// A host whose one harness has the built-in Claude's rules (its error event
/// and its patterns) and runs `script`; `hooks` are the worker child's.
fn claude_host(
    fixture: &Fixture,
    script: &str,
    hooks: Vec<(&'static str, String)>,
    adjust: impl FnOnce(&mut HarnessSpec),
) -> SandboxHost {
    let mut options = scripted(script);
    options.hooks = hooks;
    let mut settings = fixture.settings(options);
    let spec = settings.harnesses.get_mut(HARNESS).expect("the harness");
    let claude = super::harness::built_in("claude").expect("the built-in");
    spec.rate_limit_patterns = claude.rate_limit_patterns;
    spec.login_refused_patterns = claude.login_refused_patterns;
    spec.error_event = claude.error_event;
    adjust(spec);
    SandboxHost::new(settings)
}

/// A run of the Claude-shaped harness `script` ends `wanted`.
fn claude_run_ends(tools: &Tools, script: &str, wanted: RunEnd) -> Result<(), String> {
    let fixture = Fixture::new(tools);
    let mut host = claude_host(&fixture, script, Vec::new(), |_| {});
    ends_with(run_to_end(&mut host, &fixture.request(HARNESS))?, wanted)?;
    fixture.ensure_packed("pack did not run after the harness")?;
    Ok(())
}

/// A tool's output carries the limit message, as a line of its own that is
/// not the harness's error event and as a field of another event.
fn a_limit_message_in_a_tools_output(tools: &Tools) -> Result<(), String> {
    let script = format!(
        "{}{}echo 'usage limit reached'\nexit 1\n",
        prints(
            r#"{"type":"user","message":{"content":[{"type":"tool_result","content":"Claude AI usage limit reached|1700000000"}]}}"#
        ),
        prints(
            r#"{"type":"result","subtype":"success","is_error":false,"result":"usage limit reached"}"#
        ),
    );
    claude_run_ends(tools, &script, RunEnd::Exited(1))
}

/// The event is on standard output; the same words on standard error are no
/// event, for a harness that has one.
fn the_words_on_standard_error(tools: &Tools) -> Result<(), String> {
    claude_run_ends(
        tools,
        "echo 'Claude AI usage limit reached|1700000000' >&2\nexit 1\n",
        RunEnd::Exited(1),
    )
}

/// The event and the host's `end`: the harness waits until it is ended, so
/// the run ends as `end_during_the_harness` has it, never `RateLimited`.
fn the_host_ends_the_harness(tools: &Tools) -> Result<(), String> {
    let fixture = Fixture::new(tools);
    let marker = marker_for("rate-limit");
    let script = format!("{}{}", prints(LIMIT_EVENT), waiting_harness(&marker, ""));
    let mut host = claude_host(&fixture, &script, Vec::new(), |_| {});
    let mut run = start_run(&mut host, &fixture.request(HARNESS))?;
    until_there(&mut run, &fixture.home().join("ready"))?;
    end_at_once(&mut run, GRACE)?;
    let end = settle(&mut run)?;
    ends_with(end, RunEnd::Exited(143))?;
    nothing_marked(&marker)?;
    fixture.ensure_packed("pack did not run after the harness")?;
    Ok(())
}

/// The event and a `pack` that is the worker's fault: the run ends as the
/// fault does, an empty pack in `out/`.
fn the_pack_is_the_workers_fault(tools: &Tools) -> Result<(), String> {
    let fixture = Fixture::new(tools);
    let script = format!("{}exit 1\n", prints(LIMIT_EVENT));
    let mut host = claude_host(
        &fixture,
        &script,
        vec![(PACK_HOOK, "abort".to_owned())],
        |_| {},
    );
    ends_with(
        run_to_end(&mut host, &fixture.request(HARNESS))?,
        RunEnd::Exited(1),
    )?;
    an_empty_pack(&fixture)
}

/// A `result` event past 4 KiB (a `modelUsage` section makes it long) is
/// held whole on standard output, whose lines are kept to 64 KiB.
fn a_long_event(tools: &Tools) -> Result<(), String> {
    let padding = "m".repeat(20_000);
    let event = format!(
        r#"{{"type":"result","subtype":"success","is_error":true,"result":"Claude AI usage limit reached|1700000000","modelUsage":{{"model":"{padding}"}}}}"#
    );
    ensure!(event.len() > 4096, "the event is {} bytes", event.len());
    claude_run_ends(
        tools,
        &format!("{}exit 1\n", prints(&event)),
        RunEnd::RateLimited,
    )
}

/// The event's message holds a value of the run's login: the log shows
/// `[login]` there, and the tail, which sees the bytes before redaction, still
/// matches.
fn a_redacted_value_in_the_event(tools: &Tools) -> Result<(), String> {
    let fixture = Fixture::new(tools);
    keep(&fixture, HARNESS, "token", format!("{TOKEN}\n").as_bytes());
    let script = "echo \"{\\\"type\\\":\\\"result\\\",\\\"is_error\\\":true,\\\"result\\\":\\\"usage limit reached for $CLAUDE_CODE_OAUTH_TOKEN\\\"}\"\nexit 1\n";
    let mut host = login_host(&fixture, HARNESS, script, token_login(), |spec| {
        // Only the bytes before redaction hold the pattern's words.
        spec.rate_limit_patterns = vec!["limit reached for made-up-token".to_owned()];
        spec.error_event = Some(ErrorEvent::Claude);
    });
    ends_with(
        run_to_end(&mut host, &fixture.request(HARNESS))?,
        RunEnd::RateLimited,
    )?;
    let log = fixture.log_text();
    ensure!(
        log.contains("usage limit reached for [login]") && !log.contains(TOKEN),
        "the log is not redacted where the event printed the token: {log:?}"
    );
    Ok(())
}

/// What `prepare` prints is never matched: the event comes from `prepare`'s
/// own output, and the harness only exits 1.
fn the_message_comes_from_prepare(tools: &Tools) -> Result<(), String> {
    let fixture = Fixture::new(tools);
    let mut host = claude_host(
        &fixture,
        "exit 1\n",
        vec![(PREPARE_PRINT_HOOK, LIMIT_EVENT.to_owned())],
        |_| {},
    );
    ends_with(
        run_to_end(&mut host, &fixture.request(HARNESS))?,
        RunEnd::Exited(1),
    )?;
    ensure!(
        fixture.log_text().contains("usage limit reached"),
        "prepare's output is not in the log, so the row proves nothing"
    );
    Ok(())
}

/// A custom harness (no error event) with a raw-line pattern: a line of
/// either stream that the pattern matches.
fn a_custom_harness(tools: &Tools) -> Result<(), String> {
    for stream in [" >&2", ""] {
        let fixture = Fixture::new(tools);
        let script = format!("echo 'please Slow   Down now'{stream}\nexit 1\n");
        let mut settings = fixture.settings(scripted(&script));
        let spec = settings.harnesses.get_mut(HARNESS).expect("the harness");
        spec.rate_limit_patterns = vec!["slow\\s+down".to_owned()];
        let mut host = SandboxHost::new(settings);
        let end = run_to_end(&mut host, &fixture.request(HARNESS))?;
        ends_with(end, RunEnd::RateLimited)
            .map_err(|reason| format!("on the stream {stream:?}: {reason}"))?;
    }
    Ok(())
}

type RateRow = (&'static str, fn(&Tools) -> Result<(), String>);

/// K-6, in real sandboxes: a run whose harness exits with a status other than
/// 0 on its own and whose error event (or, for a custom harness, a line) is a
/// rate limit ends `RateLimited`, after `pack` has packed; every other run
/// ends as before.
#[test]
fn a_rate_limit_ends_the_run() {
    let Some(kit) = sandbox_or_skip("factory::host_tests::a_rate_limit_ends_the_run") else {
        return;
    };
    let rows: [RateRow; 18] = [
        (
            "a refused login's event and exit 1 end LoginRefused",
            |tools| {
                claude_run_ends(
                    tools,
                    &format!("{}exit 1\n", prints(REFUSED_EVENT)),
                    RunEnd::LoginRefused,
                )
            },
        ),
        (
            "a refused login's event and exit 0 end Exited(0)",
            |tools| {
                claude_run_ends(
                    tools,
                    &format!("{}exit 0\n", prints(REFUSED_EVENT)),
                    RunEnd::Exited(0),
                )
            },
        ),
        ("the event and exit 1 end RateLimited", |tools| {
            claude_run_ends(
                tools,
                &format!("{}exit 1\n", prints(LIMIT_EVENT)),
                RunEnd::RateLimited,
            )
        }),
        ("the event and exit 0 end Exited(0)", |tools| {
            claude_run_ends(
                tools,
                &format!("{}exit 0\n", prints(LIMIT_EVENT)),
                RunEnd::Exited(0),
            )
        }),
        ("another error event and exit 1 end Exited(1)", |tools| {
            claude_run_ends(
                tools,
                &format!("{}exit 1\n", prints(OTHER_EVENT)),
                RunEnd::Exited(1),
            )
        }),
        (
            "the message only in a tool's output ends Exited(1)",
            a_limit_message_in_a_tools_output,
        ),
        (
            "the message only on standard error ends Exited(1)",
            the_words_on_standard_error,
        ),
        (
            "the event and 40 more lines on its stream end Exited(1)",
            |tools| {
                claude_run_ends(
                    tools,
                    &format!("{}{}exit 1\n", prints(LIMIT_EVENT), filler(40, "")),
                    RunEnd::Exited(1),
                )
            },
        ),
        (
            "the event and 39 more lines, 40 kept, end RateLimited",
            |tools| {
                claude_run_ends(
                    tools,
                    &format!("{}{}exit 1\n", prints(LIMIT_EVENT), filler(39, "")),
                    RunEnd::RateLimited,
                )
            },
        ),
        (
            "the event and 100 lines on standard error end RateLimited",
            |tools| {
                claude_run_ends(
                    tools,
                    &format!("{}{}exit 1\n", prints(LIMIT_EVENT), filler(100, " >&2")),
                    RunEnd::RateLimited,
                )
            },
        ),
        (
            "the event and a signal the harness sends itself end RateLimited",
            |tools| {
                claude_run_ends(
                    tools,
                    &format!("{}kill -KILL $$\n", prints(LIMIT_EVENT)),
                    RunEnd::RateLimited,
                )
            },
        ),
        (
            "the event and the host's end end as today",
            the_host_ends_the_harness,
        ),
        (
            "the event and a pack fault end as the fault does",
            the_pack_is_the_workers_fault,
        ),
        ("an event over 4 KiB ends RateLimited", a_long_event),
        (
            "an event whose message holds a redacted value ends RateLimited",
            a_redacted_value_in_the_event,
        ),
        (
            "the message printed by prepare ends Exited(1)",
            the_message_comes_from_prepare,
        ),
        (
            "a custom harness's raw-line pattern ends RateLimited",
            a_custom_harness,
        ),
        (
            "the event in a line in progress when the harness exits ends RateLimited",
            |tools| {
                claude_run_ends(
                    tools,
                    &format!("printf '%s' '{LIMIT_EVENT}'\nexit 1\n"),
                    RunEnd::RateLimited,
                )
            },
        ),
    ];
    let mut failures = Vec::new();
    for (name, row) in rows {
        match std::panic::catch_unwind(AssertUnwindSafe(|| row(&kit.tools))) {
            Ok(Ok(())) => eprintln!("passed: {name}"),
            Ok(Err(reason)) => failures.push(format!("{name}: {reason}")),
            Err(_) => failures.push(format!("{name}: the row panicked")),
        }
    }
    assert!(failures.is_empty(), "rows failed:\n{}", failures.join("\n"));
}
