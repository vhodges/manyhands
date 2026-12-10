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
//! What a row left to the checkpoint needs the internet or a machine without
//! a route (K-4's DNS and outbound connections, U-6); see the report of
//! Task 6a. A row of this table needs neither.

#![cfg(target_os = "linux")]

use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs::{self, File, OpenOptions},
    io::Write,
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt, symlink},
    panic::AssertUnwindSafe,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Arc, Mutex},
    time::Duration,
};

use tempfile::TempDir;
use time::OffsetDateTime;

use super::{
    HarnessSpec, HostFailure, RunEnd, RunRequest, WorkerFolders, WorkerHost, WorkerRun,
    host::{NixSetting, SandboxHost, SandboxSettings},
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
/// `panic`, or `hang:<file>` (write the file, then wait to be killed).
const PACK_HOOK: &str = "MANYHANDS_HOST_TEST_PACK";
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
    if stage == "pack"
        && let Ok(hook) = std::env::var(PACK_HOOK)
    {
        match hook.split_once(':') {
            Some(("hang", file)) => {
                let _ = fs::write(file, "");
                // Bounded: the host kills this stage long before.
                for _ in 0..600 {
                    std::thread::sleep(Duration::from_secs(1));
                }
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
                },
            )]),
            read_only: options.read_only,
            nix: NixSetting::Off,
            uid: own.uid(),
            gid: own.gid(),
            passed: std::env::vars_os().collect(),
            clock: self.clock.clone(),
            sleep: Box::new(sleeper),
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
    for _ in 0..WAIT_STEPS {
        if let Some(end) = run.finished() {
            return Ok(end);
        }
        tick()?;
        sleeper(STEP);
    }
    Err("the run had not ended after 60 s".to_owned())
}

/// Starts the run and asks it until it ends.
fn run_to_end(host: &mut SandboxHost, request: &RunRequest) -> Result<RunEnd, String> {
    let mut run = begin(host, request)?;
    drive(run.as_mut(), &mut || Ok(()))
}

fn ends_with(end: RunEnd, wanted: RunEnd) -> Result<(), String> {
    ensure!(end == wanted, "the run ended {end:?}, not {wanted:?}");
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

/// The process this test started that runs the `pack` stage's `launch`:
/// a child of this process whose words name it.
fn outermost_pack_process() -> Option<u32> {
    let own = std::process::id();
    processes().into_iter().find_map(|(pid, path)| {
        let stat = fs::read_to_string(path.join("stat")).ok()?;
        let after_name = stat.rsplit_once(')')?.1;
        let parent: u32 = after_name.split_whitespace().nth(1)?.parse().ok()?;
        let environment = fs::read(path.join("environ")).ok()?;
        (parent == own && contains(&environment, b"[\"launch\",\"pack\",")).then_some(pid)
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
    match host.start(&fixture.request("nonesuch")) {
        Err(HostFailure::HarnessFailed) => {}
        Err(other) => return Err(format!("start answered {other}, not harness_failed")),
        Ok(_) => return Err("start returned a run".to_owned()),
    }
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
    ensure!(fixture.packed(), "pack did not run after the harness");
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
    ensure!(fixture.packed(), "pack did not run after the harness");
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
    match host.start(&fixture.request(HARNESS)) {
        // `prepare` is the only stage `start` spawns.
        Err(failure) if stage == "prepare" => {
            ensure!(failure == wanted, "start answered {failure}");
        }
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
    ensure!(fixture.packed(), "pack did not run after the harness");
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
    ensure!(fixture.packed(), "pack did not write a pack");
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
                if let Some(pid) = outermost_pack_process() {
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

/// The stage's `info` and marker files of an earlier run are removed before
/// each spawn: a stale marker is not a failure, and a stale `info` naming a
/// process that never ends is not waited for.
fn stale_files_are_removed(tools: &Tools) -> Result<(), String> {
    let fixture = Fixture::new(tools);
    for stage in ["prepare", "harness", "pack"] {
        fs::write(
            fixture.control().join(format!("info-{stage}")),
            "{\n    \"child-pid\": 1\n}\n",
        )
        .expect("an info file");
        fs::write(fixture.control().join(format!("launch-failed-{stage}")), "").expect("a marker");
    }
    let mut host = fixture.host(scripted("exit 0"));
    let end = run_to_end(&mut host, &fixture.request(HARNESS))?;
    ends_with(end, RunEnd::Exited(0))?;
    ensure!(fixture.packed(), "pack did not run");
    Ok(())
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
        lines
            .iter()
            .any(|line| line.ends_with('c') && !line.contains("evil")),
        "the title sequence's text is in the log: {lines:?}"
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
    let size = fs::metadata(fixture.log()).map_or(0, |metadata| metadata.len());
    ensure!(
        size.abs_diff(LOG_BOUND) <= 4096,
        "the log is {size} bytes, not about 64 MiB"
    );
    let text = fixture.log_text();
    let last = text.lines().next_back().unwrap_or_default();
    ensure!(
        !last.is_empty() && last != "xxxxxxxx" && last.len() < 200,
        "the log's last line is not a notice: {last:?}"
    );
    ensure!(
        text.matches(last).count() == 1,
        "the notice is not one line"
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
    let Some(tools) = sandbox_or_skip("factory::host_tests::standard_input_child") else {
        return;
    };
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
    let Some(tools) = sandbox_or_skip("factory::host_tests::a_run_and_its_stages") else {
        return;
    };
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
