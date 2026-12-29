//! The sandbox host (K-7, K-8, K-10): runs a worker's stages, `prepare`, the
//! harness and `pack`, each in a sandbox of its own (design Part D, as the
//! Task 6a checkpoint amended it).
//!
//! [`SandboxHost::start`] writes the run's request, opens its log and spawns
//! `prepare`, and returns at once. The run it returns is asked with
//! [`WorkerRun::finished`], which never blocks: each asking looks at the
//! stage that runs and starts the next one when it is complete.
//!
//! **A stage is complete** only when nothing of it remains:
//!
//! 1. while its outermost process (pasta for the harness; `launch`, and then
//!    bubblewrap, for `prepare` and `pack`) runs, nothing is complete; its
//!    state is read from `/proc` so that it is not reaped yet;
//! 2. when it is a zombie, its process group is sent SIGKILL and the stage is
//!    not complete while any other process is in that group (for the
//!    harness, pasta's command stays in pasta's group until the kernel has
//!    emptied pasta's process namespace, so an empty group means that the
//!    sandbox is gone);
//! 3. then the outermost process is reaped, its status is the stage's, and
//!    for `prepare` and `pack` bubblewrap's process 1 (`child-pid` of the
//!    stage's `info` file, a host process there) must be gone too; and the
//!    log's pumps must have read their pipes to the end.
//!
//! Standard input is `/dev/null` for every stage; its standard output and
//! error are pipes that two pumps per stage copy into `logs/run-<run>.log`
//! with the escapes taken out (K-10, R-15).
//!
//! [`SandboxRun::end`] and `pack_out`'s handling of a live run are K-8's:
//! see their documentation.

use std::{
    cell::RefCell,
    collections::{BTreeMap, VecDeque},
    ffi::OsString,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    net::IpAddr,
    os::unix::{fs::OpenOptionsExt, process::ExitStatusExt},
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus, Stdio},
    rc::{Rc, Weak},
    sync::{Arc, Mutex, PoisonError},
    thread::JoinHandle,
    time::Duration,
};

use time::OffsetDateTime;
use zeroize::Zeroizing;

use super::{
    ExchangeBounds, FactoryIdentity, HarnessSpec, HomeBounds, HomePlan, HomeSource, HostFailure,
    Login, RunEnd, RunRequest, WorkerFolders, WorkerHost, WorkerRun,
    harness::RateLimit,
    login::{KeptLogin, Redactor},
    process::{self, signal_group, signal_process},
    sandbox::{
        Blocked, HAND_OVER, HARNESS_FOLDERS, LoginMount, Mask, Mount, PASSED_VARIABLES,
        PROGRAM_IN_SANDBOX, SET_VARIABLES, SandboxCommand, SandboxSpec, Shape, Tools, WorkerMounts,
        WorkerProgram, command, masks, resolv_target,
    },
    stage::{ProbeReport, ProbeTargets, write_worker_request},
};
use crate::{canonical::ItemId, repository::Clock};

/// The most bytes of the run's log (R-15).
const LOG_LIMIT: u64 = 64 * 1024 * 1024;
/// The line that ends a log that reached [`LOG_LIMIT`].
pub(super) const LOG_CUT_NOTICE: &str = "the run's log reached 64 MiB and stops here\n";
/// How long the host waits between two askings of a stage it waits for.
const POLL_STEP: Duration = Duration::from_millis(10);
/// The most steps the host waits for a stage it ended to complete (15 s):
/// `pack_out` then fails without packing, and `Drop` gives up on the run.
const COMPLETE_STEPS: u32 = 1_500;
/// The most a scratch sandbox of [`sandbox_starts`] may take.
const SCRATCH_LIMIT: Duration = Duration::from_secs(30);
/// What the sandbox's `resolv.conf` says (R-10).
pub(super) const RESOLV_CONF: &str = "nameserver 198.18.0.53\n";

/// Whether the sandbox may reach the Nix daemon (decisions 10 and 17): decided
/// when `factory run` starts and kept for the host's life.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NixSetting {
    /// No daemon.
    Off,
    /// The daemon is mounted: the operator is untrusted there.
    Untrusted,
}

/// What a [`SandboxHost`] is built from.
pub struct SandboxSettings {
    /// The factory directory: the worker folders and the run logs are under it.
    pub directory: PathBuf,
    /// The sandbox's tools.
    pub tools: Tools,
    /// The program that runs the worker's stages.
    pub program: WorkerProgram,
    /// The `[harness.<name>]` tables, by name.
    pub harnesses: BTreeMap<String, HarnessSpec>,
    /// The operator's home folder: where a harness's `home_sources` are, and
    /// the path a run's files are rewritten away from.
    pub operator_home: PathBuf,
    /// The allowed `home_sources` of each harness, by name; a harness whose
    /// sources were refused has none here, and is not runnable.
    pub home_sources: BTreeMap<String, Vec<HomeSource>>,
    /// The allowed `sandbox_paths`; the masks are computed from them before
    /// each spawn.
    pub read_only: Vec<PathBuf>,
    pub nix: NixSetting,
    /// The operator's user and group.
    pub uid: u32,
    pub gid: u32,
    /// The dispatcher's environment; only K-3's names reach a sandbox.
    pub passed: Vec<(OsString, OsString)>,
    /// What deadlines are read from.
    pub clock: Arc<dyn Clock>,
    /// How the host waits.
    pub sleep: Box<dyn FnMut(Duration)>,
    /// How long a `pack` stage may run (10 minutes).
    pub pack_deadline: Duration,
}

/// The settings without the sleeper, which only `pack_out` needs, mutably.
struct Config {
    directory: PathBuf,
    tools: Tools,
    program: WorkerProgram,
    harnesses: BTreeMap<String, HarnessSpec>,
    /// Each harness's rate-limit rule (K-6), built when the host is. A
    /// harness whose patterns do not compile has none (the reader refuses
    /// such a file, so only a hand-made setting reaches that), and is never
    /// judged rate-limited.
    rate_limits: BTreeMap<String, RateLimit>,
    /// Each harness's rule for a refused login, built and kept as
    /// `rate_limits` is.
    login_refusals: BTreeMap<String, RateLimit>,
    operator_home: PathBuf,
    home_sources: BTreeMap<String, Vec<HomeSource>>,
    read_only: Vec<PathBuf>,
    nix: NixSetting,
    uid: u32,
    gid: u32,
    passed: Vec<(OsString, OsString)>,
    clock: Arc<dyn Clock>,
    pack_deadline: Duration,
}

/// What a host's runs share.
struct Shared {
    config: Config,
    sleep: RefCell<Box<dyn FnMut(Duration)>>,
    /// The runs the host started and that still exist, so that `pack_out` and
    /// `Drop` can end the live ones. Only the host and its runs, all on the
    /// dispatcher's thread, touch it (U-4).
    runs: RefCell<Vec<Weak<RefCell<RunState>>>>,
}

impl Shared {
    /// Waits one step through the settings' sleeper (a plain sleep when that
    /// is in use further up the stack).
    fn wait(&self) {
        match self.sleep.try_borrow_mut() {
            Ok(mut sleep) => sleep(POLL_STEP),
            Err(_) => std::thread::sleep(POLL_STEP),
        }
    }
}

/// Runs workers' stages in sandboxes.
pub struct SandboxHost {
    shared: Rc<Shared>,
}

impl SandboxHost {
    pub fn new(settings: SandboxSettings) -> Self {
        let SandboxSettings {
            directory,
            tools,
            program,
            harnesses,
            operator_home,
            home_sources,
            read_only,
            nix,
            uid,
            gid,
            passed,
            clock,
            sleep,
            pack_deadline,
        } = settings;
        let rate_limits = harnesses
            .iter()
            .filter_map(|(name, spec)| Some((name.clone(), RateLimit::new(spec).ok()?)))
            .collect();
        let login_refusals = harnesses
            .iter()
            .filter_map(|(name, spec)| Some((name.clone(), RateLimit::login_refused(spec).ok()?)))
            .collect();
        Self {
            shared: Rc::new(Shared {
                config: Config {
                    directory,
                    tools,
                    program,
                    harnesses,
                    rate_limits,
                    login_refusals,
                    operator_home,
                    home_sources,
                    read_only,
                    nix,
                    uid,
                    gid,
                    passed,
                    clock,
                    pack_deadline,
                },
                sleep: RefCell::new(sleep),
                runs: RefCell::new(Vec::new()),
            }),
        }
    }
}

// The log -------------------------------------------------------------------

/// The run's log file and what has gone into it.
struct Sink {
    file: File,
    written: u64,
    cut: bool,
    at_line_start: bool,
}

/// The run's log, which every pump of the run writes through.
#[derive(Clone)]
struct Log(Arc<Mutex<Sink>>);

impl Log {
    /// Opens `path` for appending, made private if new; a link at it is
    /// refused. What an earlier stage of the same run wrote counts toward the
    /// limit.
    fn open(path: &Path) -> io::Result<Log> {
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW)
            .open(path)?;
        let written = file.metadata()?.len();
        Ok(Log(Arc::new(Mutex::new(Sink {
            file,
            written,
            cut: written >= LOG_LIMIT,
            at_line_start: true,
        }))))
    }

    fn write(&self, bytes: &[u8]) {
        let mut sink = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if sink.cut || bytes.is_empty() {
            return;
        }
        let room = usize::try_from(LOG_LIMIT - sink.written).unwrap_or(usize::MAX);
        let (kept, cut) = if bytes.len() > room {
            (&bytes[..room], true)
        } else {
            (bytes, false)
        };
        let _ = sink.file.write_all(kept);
        sink.written += kept.len() as u64;
        if let Some(last) = kept.last() {
            sink.at_line_start = *last == b'\n';
        }
        if cut {
            sink.cut = true;
            let lead: &[u8] = if sink.at_line_start { b"" } else { b"\n" };
            let _ = sink.file.write_all(lead);
            let _ = sink.file.write_all(LOG_CUT_NOTICE.as_bytes());
        }
    }

    /// One line of the host's own: the reason a stage did not start, in plain
    /// words that name no path.
    fn note(&self, stage: &str, reason: &str) {
        let at_line_start = self
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .at_line_start;
        let lead = if at_line_start { "" } else { "\n" };
        self.write(format!("{lead}{stage}: {reason}\n").as_bytes());
    }
}

/// How a byte stream is cleaned of terminal escapes (K-10): `ESC`-introduced
/// sequences, C1 controls (`U+0080` to `U+009F`) and C0 controls other than
/// newline and tab are dropped. A sequence ends at its final byte, at a
/// newline, or when it has swallowed more than a bound, so that an
/// unterminated one cannot hide the rest of the log.
#[derive(Default)]
struct Filter {
    state: FilterState,
    swallowed: usize,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum FilterState {
    #[default]
    Normal,
    /// After `ESC`.
    Escape,
    /// After `ESC` and an intermediate byte.
    EscapeIntermediate,
    /// After `ESC [`.
    Csi,
    /// After `ESC ]`, `ESC P`, `ESC X`, `ESC ^` or `ESC _`.
    Text,
    /// In a text sequence, after `ESC`.
    TextEscape,
    /// After the byte 0xC2, which may begin a C1 control.
    MaybeC1,
}

/// The most bytes a control sequence may swallow.
const SEQUENCE_BOUND: usize = 4096;

impl Filter {
    fn feed(&mut self, input: &[u8]) -> Vec<u8> {
        let mut output = Vec::with_capacity(input.len());
        for byte in input {
            self.step(*byte, &mut output);
        }
        output
    }

    /// What the stream's end leaves: a lone 0xC2 that began nothing.
    fn finish(&mut self) -> Vec<u8> {
        if self.state == FilterState::MaybeC1 {
            self.state = FilterState::Normal;
            return vec![0xc2];
        }
        Vec::new()
    }

    fn start(&mut self, state: FilterState) {
        self.state = state;
        self.swallowed = 0;
    }

    fn step(&mut self, byte: u8, output: &mut Vec<u8>) {
        use FilterState::{Csi, Escape, EscapeIntermediate, MaybeC1, Normal, Text, TextEscape};
        match self.state {
            Normal => match byte {
                0x1b => self.start(Escape),
                0xc2 => self.start(MaybeC1),
                b'\n' | b'\t' => output.push(byte),
                0x00..=0x1f | 0x7f => {}
                _ => output.push(byte),
            },
            MaybeC1 => {
                self.state = Normal;
                if !(0x80..=0x9f).contains(&byte) {
                    output.push(0xc2);
                    self.step(byte, output);
                }
            }
            Escape => match byte {
                b'[' => self.start(Csi),
                b']' | b'P' | b'X' | b'^' | b'_' => self.start(Text),
                0x20..=0x2f => self.start(EscapeIntermediate),
                0x30..=0x7e => self.state = Normal,
                _ => {
                    self.state = Normal;
                    self.step(byte, output);
                }
            },
            EscapeIntermediate => {
                self.swallowed += 1;
                match byte {
                    0x20..=0x2f if self.swallowed < SEQUENCE_BOUND => {}
                    0x30..=0x7e => self.state = Normal,
                    _ => {
                        self.state = Normal;
                        self.step(byte, output);
                    }
                }
            }
            Csi => {
                self.swallowed += 1;
                match byte {
                    0x20..=0x3f if self.swallowed < SEQUENCE_BOUND => {}
                    0x40..=0x7e => self.state = Normal,
                    _ => {
                        self.state = Normal;
                        self.step(byte, output);
                    }
                }
            }
            Text => {
                self.swallowed += 1;
                match byte {
                    0x07 => self.state = Normal,
                    0x1b => self.state = TextEscape,
                    b'\n' => {
                        self.state = Normal;
                        self.step(byte, output);
                    }
                    _ if self.swallowed >= SEQUENCE_BOUND => self.state = Normal,
                    _ => {}
                }
            }
            TextEscape => {
                if byte == b'\\' {
                    self.state = Normal;
                } else {
                    self.start(Escape);
                    self.step(byte, output);
                }
            }
        }
    }
}

/// The most complete lines a [`Tail`] keeps.
const TAIL_LINES: usize = 40;
/// The longest line of a harness's standard output a [`Tail`] keeps: Claude's
/// `result` event can be long.
const STDOUT_LINE_BOUND: usize = 64 * 1024;
/// The longest line of a harness's standard error a [`Tail`] keeps.
const STDERR_LINE_BOUND: usize = 4 * 1024;

/// The last [`TAIL_LINES`] complete lines of one stream of a harness stage,
/// each cut to a bound, and the line in progress (K-6, R-26). It is fed the
/// filtered bytes before redaction and before the log's cut, is read after
/// the stage's pumps are joined, and is never written anywhere.
struct Tail {
    lines: VecDeque<Vec<u8>>,
    current: Vec<u8>,
    bound: usize,
}

impl Tail {
    fn new(bound: usize) -> Self {
        Self {
            lines: VecDeque::new(),
            current: Vec::new(),
            bound,
        }
    }

    fn feed(&mut self, input: &[u8]) {
        for &byte in input {
            if byte == b'\n' {
                if self.lines.len() == TAIL_LINES {
                    self.lines.pop_front();
                }
                self.lines.push_back(std::mem::take(&mut self.current));
            } else if self.current.len() < self.bound {
                self.current.push(byte);
            }
        }
    }

    /// The kept lines, oldest first, then the line in progress when there is
    /// one.
    fn lines(&self) -> Vec<String> {
        self.lines
            .iter()
            .chain((!self.current.is_empty()).then_some(&self.current))
            .map(|line| String::from_utf8_lossy(line).into_owned())
            .collect()
    }
}

/// A harness stage's two tails, which its pumps feed.
#[derive(Clone)]
struct Tails {
    stdout: Arc<Mutex<Tail>>,
    stderr: Arc<Mutex<Tail>>,
}

impl Tails {
    fn new() -> Self {
        Self {
            stdout: Arc::new(Mutex::new(Tail::new(STDOUT_LINE_BOUND))),
            stderr: Arc::new(Mutex::new(Tail::new(STDERR_LINE_BOUND))),
        }
    }

    /// Whether the harness's rule `rate_limit` finds a rate limit in them.
    fn limited(&self, rate_limit: &RateLimit) -> bool {
        let lines =
            |tail: &Mutex<Tail>| tail.lock().unwrap_or_else(PoisonError::into_inner).lines();
        rate_limit.limited(&lines(&self.stdout), &lines(&self.stderr))
    }
}

/// Copies `pipe` into `log` until it closes, cleaned and then redacted of
/// the run's login by a state of this pump's own (R-25). A harness stage's
/// pump also feeds its `tail` the cleaned bytes first.
fn pump(
    mut pipe: impl Read + Send + 'static,
    log: Log,
    mut redactor: Redactor,
    tail: Option<Arc<Mutex<Tail>>>,
) -> JoinHandle<()> {
    std::thread::spawn(move || {
        let mut filter = Filter::default();
        let mut buffer = [0u8; 8192];
        let pass = |clean: Vec<u8>, redactor: &mut Redactor| {
            if let Some(tail) = &tail {
                tail.lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .feed(&clean);
            }
            log.write(&redactor.feed(&clean));
        };
        loop {
            match pipe.read(&mut buffer) {
                Ok(0) => break,
                Ok(read) => pass(filter.feed(&buffer[..read]), &mut redactor),
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => break,
            }
        }
        pass(filter.finish(), &mut redactor);
        log.write(&redactor.finish());
    })
}

// A stage ---------------------------------------------------------------------

/// One stage's processes while it runs.
pub(super) struct Stage {
    shape: Shape,
    /// The `exchange/<worker>` folder holding `launch`'s files.
    control: PathBuf,
    pid: u32,
    /// The outermost process, until it has been reaped.
    child: Option<Child>,
    status: Option<ExitStatus>,
    pumps: Vec<JoinHandle<()>>,
    /// The tails of a harness stage's two streams, which its pumps fed
    /// (K-6); other stages have none.
    tails: Option<Tails>,
    /// When the stage is ended for running too long.
    deadline: Option<OffsetDateTime>,
    deadline_hit: bool,
    /// When the sandbox of a harness that `end` sent SIGTERM is killed.
    kill_at: Option<OffsetDateTime>,
    /// The host has sent SIGKILL to the stage's group for `kill_at`, or at
    /// once.
    killed: bool,
    /// The host sent the stage a signal while its outermost process ran
    /// (`end`, or ending the run for `pack_out` or `Drop`), so its end is not
    /// the worker's fault (R-24).
    host_ended: bool,
    /// Bubblewrap's process 1 of a `prepare` or `pack` stage, with the time
    /// it started, as first seen: only that process is ever waited for or
    /// signalled as the stage's own.
    process_one: Option<(u32, u64)>,
    /// The file that carried a token to `launch` (R-32), which the stage
    /// owns: it is removed when the stage is complete, when it is dropped and
    /// when it could not be started, so it outlives no stage however the
    /// stage ends.
    hand_over: Option<PathBuf>,
}

/// The fields of `/proc/<pid>/stat` after the process's name.
struct Stat {
    state: char,
    group: u32,
    /// Field 22: when the process started, in clock ticks after boot.
    start: u64,
}

/// `pid`'s [`Stat`], or `None` when it cannot be read or parsed.
fn proc_stat(pid: u32) -> Option<Stat> {
    let text = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let mut fields = text.rsplit_once(')')?.1.split_whitespace();
    let state = fields.next()?.chars().next()?;
    let group = fields.nth(1)?.parse().ok()?;
    // Fields 4 to 21 lie between the group (field 5) and the start time.
    let start = fields.nth(16)?.parse().ok()?;
    Some(Stat {
        state,
        group,
        start,
    })
}

/// Whether some process other than `except` is in process group `group`.
fn group_has_others(group: u32, except: u32) -> bool {
    let Ok(entries) = fs::read_dir("/proc") else {
        // Cannot look: say that something remains, never that nothing does.
        return true;
    };
    entries.flatten().any(|entry| {
        entry
            .file_name()
            .to_str()
            .and_then(|name| name.parse::<u32>().ok())
            .filter(|pid| *pid != except)
            .and_then(proc_stat)
            .is_some_and(|stat| stat.group == group)
    })
}

/// When `pid` started, if it is process 1 of a namespace of its own that is
/// still alive: not a zombie, and numbered `pid` here and 1 in its innermost
/// namespace.
fn process_one_start(pid: u32) -> Option<u64> {
    let stat = proc_stat(pid)?;
    let alive = stat.state != 'Z';
    let numbers: Vec<u32> = fs::read_to_string(format!("/proc/{pid}/status"))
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
        .unwrap_or_default();
    (alive && numbers.len() >= 2 && numbers.first() == Some(&pid) && numbers.last() == Some(&1))
        .then_some(stat.start)
}

/// Whether the process 1 recorded as `(pid, start)` is still that process
/// and still alive. A process that cannot be read is not.
fn process_one_alive((pid, start): (u32, u64)) -> bool {
    proc_stat(pid).is_some_and(|stat| stat.start == start && stat.state != 'Z')
}

/// Records the stage's process 1 when it is first seen (from `info-<stage>`,
/// a host process ID for `prepare` and `pack`). A harness's and a login's is
/// a number of pasta's namespace, so neither is tracked (R-34).
fn track_process_one(stage: &mut Stage) {
    if stage.shape.networked() || stage.process_one.is_some() {
        return;
    }
    if let Some(pid) = info_child(&stage.control.join(info_name(stage.shape)))
        && let Some(start) = process_one_start(pid)
    {
        stage.process_one = Some((pid, start));
    }
}

/// What `info-<stage>` holds of `child-pid`: `None` for a file that is not
/// there, is not a file, or holds none.
fn info_child(path: &Path) -> Option<u32> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(4096).read_to_end(&mut bytes).ok()?;
    let value: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    u32::try_from(value["child-pid"].as_u64()?).ok()
}

/// Asks `stage` whether it is complete, and its status when it is. Never
/// blocks.
pub(super) fn poll_stage(stage: &mut Stage, clock: &dyn Clock) -> Option<ExitStatus> {
    track_process_one(stage);
    if let Some(child) = stage.child.as_mut() {
        if !stage.deadline_hit
            && !stage.host_ended
            && stage
                .deadline
                .is_some_and(|deadline| clock.now() >= deadline)
        {
            stage.deadline_hit = true;
            let _ = signal_group(stage.pid, libc::SIGKILL);
        }
        // The first asking at or after the grace of an `end` kills the whole
        // sandbox. Pasta's group gets SIGKILL only, never a signal it can
        // catch.
        if !stage.killed && stage.kill_at.is_some_and(|at| clock.now() >= at) {
            stage.killed = true;
            let _ = signal_group(stage.pid, libc::SIGKILL);
        }
        // Not `try_wait`: that would reap the process, and with it let its
        // process group's number be reused before the group is empty.
        // A state that cannot be read is not complete, and no signal is sent
        // on it: only a zombie is killed around.
        if !proc_stat(stage.pid).is_some_and(|stat| stat.state == 'Z') {
            return None;
        }
        let _ = signal_group(stage.pid, libc::SIGKILL);
        if group_has_others(stage.pid, stage.pid) {
            return None;
        }
        let status = child.wait().ok()?;
        stage.status = Some(status);
        stage.child = None;
    }
    if let Some(process_one) = stage.process_one
        && process_one_alive(process_one)
    {
        // It ends with the outermost process; make sure that it does. It is
        // signalled only as the very process seen at the start.
        let _ = signal_process(process_one.0, libc::SIGKILL);
        return None;
    }
    if stage.pumps.iter().any(|pump| !pump.is_finished()) {
        return None;
    }
    for pump in stage.pumps.drain(..) {
        let _ = pump.join();
    }
    if stage.status.is_some() {
        remove_hand_over(stage);
    }
    stage.status
}

/// Removes the stage's hand-over file, whatever it has become.
fn remove_hand_over(stage: &mut Stage) {
    if let Some(path) = stage.hand_over.take() {
        let _ = fs::remove_file(path);
    }
}

/// Writes `token` as a new private file `HAND_OVER` in `control`, which no
/// sandbox mounts, and returns its path. A file an earlier run left, a link
/// included, is removed first and never followed.
fn write_hand_over(control: &Path, token: &[u8]) -> io::Result<PathBuf> {
    let path = control.join(HAND_OVER);
    remove_leftover(control);
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(&path)?;
    if let Err(error) = file.write_all(token).and_then(|()| file.flush()) {
        drop(file);
        let _ = fs::remove_file(&path);
        return Err(error);
    }
    Ok(path)
}

/// Removes a hand-over file that an earlier run left (the dispatcher was
/// killed between the write and `launch`'s read), as what it is.
fn remove_leftover(control: &Path) {
    let _ = fs::remove_file(control.join(HAND_OVER));
}

fn info_name(shape: Shape) -> String {
    format!("info-{}", shape.stage())
}

fn marker_name(shape: Shape) -> String {
    format!("launch-failed-{}", shape.stage())
}

impl Drop for Stage {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = signal_group(self.pid, libc::SIGKILL);
            let _ = child.wait();
        }
        track_process_one(self);
        if let Some(process_one) = self.process_one
            && process_one_alive(process_one)
        {
            let _ = signal_process(process_one.0, libc::SIGKILL);
        }
        remove_hand_over(self);
    }
}

/// The status as a harness reports it: its code, or 128 plus the signal.
fn status_code(status: ExitStatus) -> i32 {
    status
        .code()
        .unwrap_or_else(|| 128 + status.signal().unwrap_or(0))
}

/// One of the host's non-loopback addresses, with the index of the
/// interface that holds it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct HostAddress {
    pub address: IpAddr,
    pub interface: u32,
}

/// The host's non-loopback addresses, read on the host with `ip -j addr show`
/// (F-15 10); `None` when they cannot be read, or when any address in the
/// answer does not parse.
pub(super) fn read_host_addresses(ip: &Path) -> Option<Vec<HostAddress>> {
    let output = Command::new(ip)
        .args(["-j", "addr", "show"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let interfaces: serde_json::Value = serde_json::from_slice(&output.stdout).ok()?;
    let mut found = Vec::new();
    for interface in interfaces.as_array()? {
        let index = interface["ifindex"]
            .as_u64()
            .and_then(|index| u32::try_from(index).ok())
            .unwrap_or(0);
        for info in interface["addr_info"].as_array()? {
            // A value that does not parse fails the whole read: the address
            // would go unprohibited.
            let address = info["local"].as_str()?.parse::<IpAddr>().ok()?;
            if !address.is_loopback() {
                found.push(HostAddress {
                    address,
                    interface: index,
                });
            }
        }
    }
    Some(found)
}

/// The addresses of [`read_host_addresses`], each as a range of one address.
pub(super) fn host_addresses(ip: &Path) -> Option<Vec<Blocked>> {
    Some(
        read_host_addresses(ip)?
            .into_iter()
            .map(|host| Blocked {
                address: host.address,
                prefix: if host.address.is_ipv4() { 32 } else { 128 },
            })
            .collect(),
    )
}

/// The folders of one worker as a sandbox mounts them, and where its control
/// folder is: for a real worker the host's and the sandbox's paths are the
/// same.
struct Folders {
    mounts: WorkerMounts,
    control: PathBuf,
    /// Where the sandbox sees `in/request`.
    request: PathBuf,
}

impl Folders {
    fn of(request: &RunRequest) -> Option<Folders> {
        let folders = &request.folders;
        let mount = |path: &Path| Mount {
            source: path.to_owned(),
            target: path.to_owned(),
        };
        Some(Folders {
            mounts: WorkerMounts {
                work: mount(&folders.work),
                input: mount(&folders.input),
                output: mount(&folders.output),
            },
            control: folders.input.parent()?.to_owned(),
            request: folders.input.join("request"),
        })
    }
}

/// What `prepare`'s sandbox mounts for the run's home: the sources that exist
/// when the run starts, in the order of its home plan's targets, and the
/// imported login's file.
#[derive(Default)]
struct HomeMounts {
    sources: Vec<PathBuf>,
    login: Option<LoginMount>,
}

/// What a run's stages are started with, as read when the run started.
#[derive(Clone, Copy)]
struct Kept<'a> {
    home: &'a HomeMounts,
    login: &'a RunLogin,
}

/// What the host keeps of a run's login, read when the run starts (K-5): how
/// the harness's sandbox is given it, the token, and the values every stage's
/// output is redacted of.
#[derive(Default)]
struct RunLogin {
    /// The harness's: a shared login's folder, or a token's variable.
    mount: Option<LoginMount>,
    token: Option<Zeroizing<Vec<u8>>>,
    values: Arc<Vec<Zeroizing<Vec<u8>>>>,
}

impl Config {
    /// The login of `spec` as the host keeps it for a run, read once, or
    /// `None` when it cannot be used (R-12, R-31).
    fn run_login(&self, spec: &HarnessSpec) -> Option<RunLogin> {
        let kept = KeptLogin::read(&self.directory, spec)?;
        let mount = match &spec.login {
            Some(Login::Token { variable, .. }) => Some(LoginMount::Variable(variable.clone())),
            Some(Login::Shared { .. }) => Some(LoginMount::Folder(
                self.directory.join("logins").join(&spec.name),
            )),
            Some(Login::Imported { .. }) | None => None,
        };
        Some(RunLogin {
            mount,
            token: kept.token,
            values: Arc::new(kept.values),
        })
    }

    /// The home plan of a run of `spec` (K-4), and what its `prepare`
    /// mounts to carry it out: the harness's allowed `home_sources` that
    /// exist now (a source gone since the host started is left out, so its
    /// target and mount are too), its `rewrite`, a shared login's links, its
    /// cleared caches and an imported login's import command.
    fn home_of(&self, spec: &HarnessSpec) -> (HomePlan, HomeMounts) {
        let existing: Vec<&HomeSource> = self
            .home_sources
            .get(&spec.name)
            .into_iter()
            .flatten()
            .filter(|source| source.source.exists())
            .collect();
        let (links, import, login) = match &spec.login {
            Some(Login::Shared { links, .. }) => (links.clone(), None, None),
            Some(Login::Imported { import, .. }) => (
                Vec::new(),
                Some(import.clone()),
                Some(LoginMount::File(
                    self.directory
                        .join("logins")
                        .join(&spec.name)
                        .join("auth.json"),
                )),
            ),
            Some(Login::Token { .. }) | None => (Vec::new(), None, None),
        };
        let plan = HomePlan {
            operator_home: self.operator_home.clone(),
            targets: existing
                .iter()
                .map(|source| source.target.clone())
                .collect(),
            rewrite: spec.rewrite.clone(),
            links,
            cleared_caches: spec.cleared_caches.clone(),
            import,
            bounds: HomeBounds::default(),
        };
        let mounts = HomeMounts {
            sources: existing
                .iter()
                .map(|source| source.source.clone())
                .collect(),
            login,
        };
        (plan, mounts)
    }

    /// Spawns one stage of `request`'s worker. `Err` is the reason it was
    /// not started, in plain words that name no path; the stage never ran.
    fn spawn_stage(
        &self,
        request: &RunRequest,
        shape: Shape,
        log: &Log,
        deadline: Option<OffsetDateTime>,
        addresses: Option<&[Blocked]>,
        kept: Kept,
    ) -> Result<Stage, &'static str> {
        let Kept { home, login } = kept;
        let folders = Folders::of(request).ok_or("the worker's folders are not usable")?;
        // The files of an earlier stage, as files only: a folder left there
        // is `launch`'s to fail on.
        let _ = fs::remove_file(folders.control.join(info_name(shape)));
        let _ = fs::remove_file(folders.control.join(marker_name(shape)));
        let masked = masks(&self.read_only).map_err(|refusal| refusal.reason)?;
        let worktree = request.worktree();
        let mut profile: Vec<(OsString, OsString)> = Vec::new();
        let (inner, chdir, blocked, resolv): (Vec<OsString>, &Path, Vec<Blocked>, Option<PathBuf>) =
            match shape {
                Shape::Harness => {
                    let spec = self
                        .harnesses
                        .get(&request.harness)
                        .ok_or("the harness is not defined")?;
                    // Read when the run started.
                    let blocked = addresses
                        .ok_or("the host's addresses could not be read")?
                        .to_vec();
                    let conf = folders.control.join("resolv.conf");
                    fs::write(&conf, RESOLV_CONF)
                        .map_err(|_| "the sandbox's resolv.conf could not be written")?;
                    profile = spec.environment_for(&folders.mounts.work.target.join("home"));
                    (
                        spec.expand(&request.prompt, &worktree, request.model.as_deref()),
                        &worktree,
                        blocked,
                        Some(resolv_target(Path::new("/etc/resolv.conf"))),
                    )
                }
                Shape::Prepare | Shape::Pack => (
                    vec![folders.request.clone().into_os_string()],
                    &request.folders.work,
                    Vec::new(),
                    None,
                ),
                // A sign-in is started by `start_login`, never as a run's stage.
                Shape::Login => return Err("a run does not sign in"),
            };
        let spec = SandboxSpec {
            shape,
            tools: &self.tools,
            program: &self.program,
            mounts: &folders.mounts,
            control: &folders.control,
            read_only: &self.read_only,
            masks: &masked,
            nix_daemon: self.nix == NixSetting::Untrusted,
            resolv_target: resolv.as_deref(),
            blocked: &blocked,
            chdir,
            uid: self.uid,
            gid: self.gid,
            passed: &self.passed,
            // What the home needs is `prepare`'s alone.
            sources: if shape == Shape::Prepare {
                &home.sources
            } else {
                &[]
            },
            login: match shape {
                Shape::Prepare => home.login.clone(),
                Shape::Harness => login.mount.clone(),
                Shape::Pack | Shape::Login => None,
            },
            profile: &profile,
        };
        let built = command(&spec, &inner);
        // The token's file is written last, just before the spawn, from what
        // the host read when the run started; the stage owns it from here.
        let hand_over = match (shape, &login.mount, &login.token) {
            (Shape::Harness, Some(LoginMount::Variable(_)), Some(token)) => Some(
                write_hand_over(&folders.control, token)
                    .map_err(|_| "the token could not be handed over")?,
            ),
            _ => None,
        };
        match start_process(
            &built,
            shape,
            folders.control.clone(),
            log,
            deadline,
            &login.values,
        ) {
            Ok(mut stage) => {
                stage.hand_over = hand_over;
                Ok(stage)
            }
            Err(_) => {
                if let Some(path) = hand_over {
                    let _ = fs::remove_file(path);
                }
                Err("the stage's first process could not be started")
            }
        }
    }
}

/// Spawns `built` with its pumps.
fn start_process(
    built: &SandboxCommand,
    shape: Shape,
    control: PathBuf,
    log: &Log,
    deadline: Option<OffsetDateTime>,
    values: &Arc<Vec<Zeroizing<Vec<u8>>>>,
) -> io::Result<Stage> {
    start_captured(built, shape, control, log, deadline, None, values)
}

/// The most bytes of a captured standard output: a probe's report is a line.
const CAPTURE_LIMIT: usize = 1024 * 1024;

/// Copies `pipe` into `into` until it closes, keeping at most
/// [`CAPTURE_LIMIT`] bytes.
fn capture(mut pipe: impl Read + Send + 'static, into: Arc<Mutex<Vec<u8>>>) -> JoinHandle<()> {
    std::thread::spawn(move || {
        let mut buffer = [0u8; 8192];
        loop {
            match pipe.read(&mut buffer) {
                Ok(0) => break,
                Ok(read) => {
                    let mut kept = into.lock().unwrap_or_else(PoisonError::into_inner);
                    let room = CAPTURE_LIMIT.saturating_sub(kept.len());
                    kept.extend_from_slice(&buffer[..read.min(room)]);
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => break,
            }
        }
    })
}

/// [`start_process`], with the standard output kept in `captured` instead of
/// going to the log, when that is given (the probe's report: the host reads
/// it itself, part D).
fn start_captured(
    built: &SandboxCommand,
    shape: Shape,
    control: PathBuf,
    log: &Log,
    deadline: Option<OffsetDateTime>,
    captured: Option<Arc<Mutex<Vec<u8>>>>,
    values: &Arc<Vec<Zeroizing<Vec<u8>>>>,
) -> io::Result<Stage> {
    let mut process = Command::new(&built.program);
    process
        .args(&built.args)
        .env_clear()
        .envs(built.env.iter().map(|(name, value)| (name, value)));
    let mut child = process::spawn(&mut process)?;
    let mut pumps = Vec::new();
    // Only a harness stage that goes to the log has tails (K-6): not
    // `prepare`, `pack` or a scratch stage's captured output.
    let tails = (shape == Shape::Harness && captured.is_none()).then(Tails::new);
    if let Some(stdout) = child.stdout.take() {
        match captured {
            Some(into) => pumps.push(capture(stdout, into)),
            None => pumps.push(pump(
                stdout,
                log.clone(),
                Redactor::new(values.clone()),
                tails.as_ref().map(|tails| tails.stdout.clone()),
            )),
        }
    }
    if let Some(stderr) = child.stderr.take() {
        pumps.push(pump(
            stderr,
            log.clone(),
            Redactor::new(values.clone()),
            tails.as_ref().map(|tails| tails.stderr.clone()),
        ));
    }
    Ok(Stage {
        shape,
        control,
        pid: child.id(),
        child: Some(child),
        status: None,
        pumps,
        tails,
        deadline,
        deadline_hit: false,
        kill_at: None,
        killed: false,
        host_ended: false,
        process_one: None,
        hand_over: None,
    })
}

/// Starts `built` as a sign-in (`factory login`, Part E): `process::spawn_on`
/// gives it `terminal` as its three streams, so it has no pumps, no tails and
/// no deadline, and it is tracked and ended as a harness is (R-34). `control`
/// is the folder `launch` writes its files in.
pub(super) fn start_on_terminal(
    built: &SandboxCommand,
    control: PathBuf,
    terminal: &File,
) -> io::Result<Stage> {
    let mut process = Command::new(&built.program);
    process
        .args(&built.args)
        .env_clear()
        .envs(built.env.iter().map(|(name, value)| (name, value)));
    let child = process::spawn_on(&mut process, terminal)?;
    Ok(Stage {
        shape: Shape::Login,
        control,
        pid: child.id(),
        child: Some(child),
        status: None,
        pumps: Vec::new(),
        tails: None,
        deadline: None,
        deadline_hit: false,
        kill_at: None,
        killed: false,
        host_ended: false,
        process_one: None,
        hand_over: None,
    })
}

// The run -------------------------------------------------------------------------

/// How a `pack` stage came out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Packed {
    Done,
    NotThisRun,
    Failed,
    /// The worker's fault (decision 16): an empty pack goes out.
    Fault,
}

/// K-7's `pack` statuses: 0 succeeded, 3 `not_this_run`, 4 and bubblewrap's
/// 1 and `launch`'s 125 (with its marker or without it) `pack_failed`;
/// everything else, a signal the host did not send, the deadline, a panic's
/// 101 included, is the worker's fault.
fn packed(stage: &Stage, status: ExitStatus) -> Packed {
    if fs::symlink_metadata(stage.control.join(marker_name(Shape::Pack))).is_ok() {
        return Packed::Failed;
    }
    // A signal the host sent is never the worker's fault (R-24).
    if stage.host_ended {
        return Packed::Failed;
    }
    if stage.deadline_hit {
        return Packed::Fault;
    }
    match status.code() {
        Some(0) => Packed::Done,
        Some(3) => Packed::NotThisRun,
        Some(1 | 4 | 125) => Packed::Failed,
        _ => Packed::Fault,
    }
}

/// The harness's end: its status (pasta's), or `None` when the harness never
/// ran because `launch` or pasta failed (R-17 as K-7 row 7 refines it).
fn harness_status(stage: &Stage, status: ExitStatus) -> Option<i32> {
    if fs::symlink_metadata(stage.control.join(marker_name(Shape::Harness))).is_ok() {
        return None;
    }
    // A harness the host ended is `exited` with pasta's status, whether or
    // not it got as far as writing its info file (K-8).
    if stage.host_ended {
        return Some(status_code(status));
    }
    let info = stage.control.join(info_name(Shape::Harness));
    if fs::symlink_metadata(&info).is_err() {
        return None;
    }
    if status.code() == Some(125) && info_child(&info).is_none() {
        return None;
    }
    Some(status_code(status))
}

/// Makes `out/` hold an empty pack and an empty list and the run file only:
/// what the dispatcher refuses and flags (decision 16).
fn empty_pack(output: &Path) -> io::Result<()> {
    for entry in fs::read_dir(output)? {
        let entry = entry?;
        if entry.file_name() == "run" {
            continue;
        }
        if entry.file_type()?.is_dir() {
            fs::remove_dir_all(entry.path())?;
        } else {
            fs::remove_file(entry.path())?;
        }
    }
    for name in ["pack", "refs"] {
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW)
            .open(output.join(name))?;
    }
    Ok(())
}

/// A run's state, which the run and its host share: the host reaches it to
/// end a live run for `pack_out` and in `Drop`.
struct RunState {
    request: RunRequest,
    log: Option<Log>,
    stage: Option<Stage>,
    /// The host's addresses as read when the run started; `None` when they
    /// could not be read (the harness then does not start).
    addresses: Option<Vec<Blocked>>,
    /// The harness's status, once it has ended.
    harness: Option<i32>,
    /// The harness failed on its own with a rate limit's error (K-6); the run
    /// then ends `RateLimited` if `pack` packs.
    rate_limited: bool,
    /// The harness failed on its own with a refused login's error; the run
    /// then ends `LoginRefused` if `pack` packs, unless it was rate limited.
    login_refused: bool,
    /// What `prepare` mounts for the home, as read when the run started.
    home: HomeMounts,
    /// The run's login as read when the run started.
    login: RunLogin,
    /// `end` was asked: the harness no longer follows `prepare`.
    ending: bool,
    end: Option<RunEnd>,
}

/// A run in progress.
pub struct SandboxRun {
    shared: Rc<Shared>,
    state: Rc<RefCell<RunState>>,
}

impl RunState {
    /// Starts `shape`, or ends the run with `failure` and says why in the log.
    fn begin(&mut self, config: &Config, shape: Shape, failure: HostFailure) {
        let deadline = if shape == Shape::Pack {
            later(config.clock.now(), config.pack_deadline)
        } else {
            None
        };
        let Some(log) = self.log.clone() else {
            self.end = Some(RunEnd::Failed(failure));
            return;
        };
        match config.spawn_stage(
            &self.request,
            shape,
            &log,
            deadline,
            self.addresses.as_deref(),
            Kept {
                home: &self.home,
                login: &self.login,
            },
        ) {
            Ok(stage) => self.stage = Some(stage),
            Err(reason) => {
                log.note(shape.stage(), reason);
                self.end = Some(RunEnd::Failed(failure));
            }
        }
    }

    /// What follows the stage that has just ended with `status`.
    fn advance(&mut self, config: &Config, stage: &Stage, status: ExitStatus) {
        match stage.shape {
            Shape::Prepare if self.ending => {
                // `end` stopped the step from `prepare` to the harness.
                self.end = Some(RunEnd::Failed(HostFailure::PrepareFailed));
            }
            Shape::Prepare if status.success() => {
                self.begin(config, Shape::Harness, HostFailure::HarnessFailed);
            }
            Shape::Prepare => self.end = Some(RunEnd::Failed(HostFailure::PrepareFailed)),
            Shape::Harness => match harness_status(stage, status) {
                Some(code) => {
                    self.harness = Some(code);
                    // A harness the host ended is never rate-limited (R-8);
                    // the tails are complete, for the pumps are joined.
                    self.rate_limited = code != 0
                        && !stage.host_ended
                        && config
                            .rate_limits
                            .get(&self.request.harness)
                            .zip(stage.tails.as_ref())
                            .is_some_and(|(rule, tails)| tails.limited(rule));
                    self.login_refused = code != 0
                        && !self.rate_limited
                        && !stage.host_ended
                        && config
                            .login_refusals
                            .get(&self.request.harness)
                            .zip(stage.tails.as_ref())
                            .is_some_and(|(rule, tails)| tails.limited(rule));
                    self.begin(config, Shape::Pack, HostFailure::PackFailed);
                }
                None => self.end = Some(RunEnd::Failed(HostFailure::HarnessFailed)),
            },
            // A run starts no sign-in; its end is a failure if one ever came.
            Shape::Login => self.end = Some(RunEnd::Failed(HostFailure::HarnessFailed)),
            Shape::Pack => {
                let code = self.harness.unwrap_or(0);
                self.end = Some(match packed(stage, status) {
                    Packed::Done if self.rate_limited => RunEnd::RateLimited,
                    Packed::Done if self.login_refused => RunEnd::LoginRefused,
                    Packed::Done => RunEnd::Exited(code),
                    Packed::NotThisRun => RunEnd::Failed(HostFailure::NotThisRun),
                    Packed::Failed => RunEnd::Failed(HostFailure::PackFailed),
                    Packed::Fault => match empty_pack(&self.request.folders.output) {
                        Ok(()) => RunEnd::Exited(code),
                        Err(_) => RunEnd::Failed(HostFailure::PackFailed),
                    },
                });
            }
        }
    }

    fn finished(&mut self, config: &Config) -> Option<RunEnd> {
        loop {
            if let Some(end) = self.end {
                return Some(end);
            }
            let stage = self.stage.as_mut()?;
            let status = poll_stage(stage, &*config.clock)?;
            let stage = self.stage.take()?;
            self.advance(config, &stage, status);
        }
    }

    /// [`SandboxRun::end`]. Nothing here waits.
    fn end(&mut self, config: &Config, grace: Duration) {
        if self.end.is_some() || self.ending {
            return;
        }
        self.ending = true;
        let Some(stage) = self.stage.as_mut() else {
            return;
        };
        end_stage(stage, &*config.clock, grace);
    }

    /// Ends the run for `pack_out` or `Drop` (ruling 6b-1): its live stage is
    /// killed at once, never with a signal a process can catch, and
    /// completed before this returns `true`. The run then answers
    /// `failed:prepare_failed` if it was in `prepare` and `failed:pack_failed`
    /// otherwise, starts no stage and writes no empty pack. The wait for the
    /// stage is bounded ([`COMPLETE_STEPS`]), so that a process that cannot be
    /// killed (uninterruptible sleep) cannot hang the dispatcher: when the
    /// bound runs out this returns `false`, the stage stays with the run, and
    /// the run has no end yet.
    fn host_end(&mut self, shared: &Shared) -> bool {
        if self.end.is_some() {
            return true;
        }
        self.ending = true;
        let verdict = match self.stage.as_ref().map(|stage| stage.shape) {
            Some(Shape::Prepare) => HostFailure::PrepareFailed,
            _ => HostFailure::PackFailed,
        };
        if let Some(stage) = self.stage.as_mut() {
            if stage.child.is_some() {
                stage.host_ended = true;
                let _ = signal_group(stage.pid, libc::SIGKILL);
            }
            let mut complete = false;
            for _ in 0..COMPLETE_STEPS {
                if poll_stage(stage, &*shared.config.clock).is_some() {
                    complete = true;
                    break;
                }
                shared.wait();
            }
            if !complete {
                return false;
            }
        }
        // The stage, complete, is dropped here.
        self.stage = None;
        self.end = Some(RunEnd::Failed(verdict));
        true
    }
}

/// Ends `stage` the host's way (K-8), never waiting: a `prepare` or `pack`
/// is killed (R-24: the stage ends as one that failed, not the worker's
/// fault); a harness's or a login's processes get SIGTERM and, once `grace`
/// has passed on `clock`, the whole sandbox is killed at the first asking of
/// [`poll_stage`]; when bubblewrap's process 1 is not there yet the sandbox is
/// killed at once. A stage whose outermost process has already exited is left
/// to end as it would have: nothing is sent and nothing is marked.
pub(super) fn end_stage(stage: &mut Stage, clock: &dyn Clock, grace: Duration) {
    let running =
        stage.child.is_some() && proc_stat(stage.pid).is_some_and(|stat| stat.state != 'Z');
    if !running {
        return;
    }
    stage.host_ended = true;
    match stage.shape {
        Shape::Prepare | Shape::Pack => {
            let _ = signal_group(stage.pid, libc::SIGKILL);
        }
        Shape::Harness | Shape::Login => match bwrap_process_one(stage.pid) {
            Some(one) => {
                // Only the group of bubblewrap's process 1 gets a signal
                // a process can catch: pasta itself exits 0 on SIGTERM
                // without the harness having seen it.
                // A grace too long to add to the time is never.
                stage.kill_at = later(clock.now(), grace);
                // The one signal sent to a group whose leader the host did
                // not spawn. Its number was read from `/proc` a moment
                // before, and a process 1 that has gone in that time would
                // have to be replaced by a process that leads a group of
                // the same number within microseconds: reuse is theoretical.
                let _ = signal_group(one, libc::SIGTERM);
            }
            None => {
                stage.killed = true;
                let _ = signal_group(stage.pid, libc::SIGKILL);
            }
        },
    }
}

/// `now` plus `by`, or `None` ("never") when that is past what a time can be.
fn later(now: OffsetDateTime, by: Duration) -> Option<OffsetDateTime> {
    time::Duration::try_from(by)
        .ok()
        .and_then(|by| now.checked_add(by))
}

/// Bubblewrap's process 1 under pasta (U-7 as Task 6a's checkpoint has it):
/// the child of pasta's child that leads a process group of its own. Until
/// `launch` executes bubblewrap, pasta's child's children lead none, and for a
/// moment after bubblewrap clones, process 1 is still in pasta's group.
fn bwrap_process_one(pasta: u32) -> Option<u32> {
    let children = |pid: u32| -> Vec<u32> {
        fs::read_to_string(format!("/proc/{pid}/task/{pid}/children"))
            .map(|text| {
                text.split_whitespace()
                    .filter_map(|word| word.parse().ok())
                    .collect()
            })
            .unwrap_or_default()
    };
    children(pasta)
        .into_iter()
        .flat_map(children)
        .find(|candidate| proc_stat(*candidate).is_some_and(|stat| stat.group == *candidate))
}

impl SandboxRun {
    fn ended(shared: Rc<Shared>, request: &RunRequest, end: RunEnd) -> SandboxRun {
        SandboxRun {
            shared,
            state: Rc::new(RefCell::new(RunState {
                request: request.clone(),
                log: None,
                stage: None,
                addresses: None,
                harness: None,
                rate_limited: false,
                login_refused: false,
                home: HomeMounts::default(),
                login: RunLogin::default(),
                ending: false,
                end: Some(end),
            })),
        }
    }

    /// Ends the run (K-8). It never blocks: `prepare` and `pack` are killed;
    /// the harness's processes get SIGTERM and, once `grace` has passed on the
    /// settings' clock, the whole sandbox is killed at the first asking; when
    /// bubblewrap's process 1 is not there yet the sandbox is killed at once.
    /// A signal the host sends is never the worker's fault (R-24): `prepare`
    /// then ends the run `failed:prepare_failed` and `pack`
    /// `failed:pack_failed`; after a harness that `end` stopped, `pack` runs
    /// and the run ends `exited` with pasta's status. Ending a run that has
    /// ended, or a second time, does nothing.
    pub fn end(&mut self, grace: Duration) {
        self.state.borrow_mut().end(&self.shared.config, grace);
    }
}

#[cfg(test)]
impl SandboxRun {
    /// Runs `during` with the run's state borrowed, as it is while a call
    /// into the run is in progress.
    pub(super) fn while_borrowed<T>(&self, during: impl FnOnce() -> T) -> T {
        let _held = self.state.borrow_mut();
        during()
    }
}

impl WorkerRun for SandboxRun {
    fn finished(&mut self) -> Option<RunEnd> {
        self.state.borrow_mut().finished(&self.shared.config)
    }

    fn refused_harness(&self) -> Option<String> {
        let state = self.state.borrow();
        (state.end == Some(RunEnd::LoginRefused)).then(|| state.request.harness.clone())
    }

    /// [`SandboxRun::end`], whose doc says what each stage's end is.
    fn end(&mut self, grace: Duration) {
        SandboxRun::end(self, grace);
    }
}

impl SandboxHost {
    fn log_path(&self, request: &RunRequest) -> PathBuf {
        self.shared
            .config
            .directory
            .join("logs")
            .join(format!("run-{}.log", request.run))
    }

    /// The request as the stages read it, `in/request`.
    fn write_request(request: &RunRequest) -> io::Result<()> {
        write_worker_request(
            request,
            &ExchangeBounds::default(),
            &request.folders.input.join("request"),
        )
    }

    /// Ends every live run of `worker` (every worker when `None`), each as
    /// [`RunState::host_end`] says. `false` when a run's stage did not
    /// complete within the bound.
    fn end_live_runs(&self, worker: Option<&str>) -> bool {
        let live: Vec<Weak<RefCell<RunState>>> = {
            let mut runs = self.shared.runs.borrow_mut();
            runs.retain(|run| run.strong_count() > 0);
            runs.clone()
        };
        let mut all = true;
        for run in live {
            let Some(state) = run.upgrade() else {
                continue;
            };
            // A run that cannot be borrowed cannot be shown to have ended.
            let Ok(mut state) = state.try_borrow_mut() else {
                all = false;
                continue;
            };
            if worker.is_none_or(|worker| state.request.worker == worker) {
                all &= state.host_end(&self.shared);
            }
        }
        all
    }

    /// [`WorkerHost::start`], with the run as the concrete [`SandboxRun`]
    /// rather than a boxed [`WorkerRun`], which the host's own tests need to
    /// reach the run's state and to end it through [`SandboxRun::end`].
    pub fn start_run(&mut self, run: &RunRequest) -> Result<SandboxRun, HostFailure> {
        if let Some(folders) = Folders::of(run) {
            // An earlier run's leftover, if the dispatcher was killed: removed
            // before the harness or its login is looked at, so that a start
            // refused for either leaves no token behind.
            remove_leftover(&folders.control);
        }
        let Some(spec) = self.shared.config.harnesses.get(&run.harness) else {
            return Err(HostFailure::HarnessFailed);
        };
        // The login is looked at before anything starts, and read once: what
        // the run hands over and redacts is what it read here (R-12, R-32).
        let Some(login) = self.shared.config.run_login(spec) else {
            return Err(HostFailure::HarnessFailed);
        };
        // The plan is the host's, whatever the request carried.
        let (home, mounts) = self.shared.config.home_of(spec);
        let mut filled = run.clone();
        filled.home = home;
        let run = &filled;
        let ended = |shared: &Rc<Shared>| -> Result<SandboxRun, HostFailure> {
            Ok(SandboxRun::ended(
                Rc::clone(shared),
                run,
                RunEnd::Failed(HostFailure::PrepareFailed),
            ))
        };
        if Self::write_request(run).is_err() {
            return ended(&self.shared);
        }
        let Ok(log) = Log::open(&self.log_path(run)) else {
            return ended(&self.shared);
        };
        let mut state = RunState {
            request: run.clone(),
            log: Some(log),
            stage: None,
            // Read when the run starts (design Part B), not when the harness
            // does: `finished` never waits on `ip`.
            addresses: host_addresses(&self.shared.config.tools.ip),
            harness: None,
            rate_limited: false,
            login_refused: false,
            home: mounts,
            login,
            ending: false,
            end: None,
        };
        state.begin(
            &self.shared.config,
            Shape::Prepare,
            HostFailure::PrepareFailed,
        );
        let state = Rc::new(RefCell::new(state));
        {
            let mut runs = self.shared.runs.borrow_mut();
            runs.retain(|run| run.strong_count() > 0);
            runs.push(Rc::downgrade(&state));
        }
        Ok(SandboxRun {
            shared: Rc::clone(&self.shared),
            state,
        })
    }
}

impl Drop for SandboxHost {
    /// Every live sandbox is killed and reaped (K-8). The runs that outlive
    /// the host answer as ruling 6b-1 has it.
    fn drop(&mut self) {
        // A run whose stage is not complete after the bound is given up on:
        // its own `Drop` kills and reaps what is left when the run goes.
        let _ = self.end_live_runs(None);
    }
}

impl WorkerHost for SandboxHost {
    fn start(&mut self, run: &RunRequest) -> Result<Box<dyn WorkerRun>, HostFailure> {
        Ok(Box::new(self.start_run(run)?))
    }

    /// Runs `pack` for a run that failed, and waits for it through the
    /// settings' sleeper. A live run of the worker is ended first, without
    /// its own `pack`, and its processes are all gone before `pack` starts.
    /// `pack` that has not finished by its deadline (on the settings' clock)
    /// is killed and is the worker's fault (decision 16): an empty pack goes
    /// out and the answer is success.
    fn pack_out(&mut self, run: &RunRequest) -> Result<(), HostFailure> {
        let failure = HostFailure::PackFailed;
        if !self.end_live_runs(Some(&run.worker)) {
            // Never pack over processes that are still there: nothing is
            // written to `in/` and no `pack` runs.
            if let Ok(log) = Log::open(&self.log_path(run)) {
                log.note("pack", "the run's processes did not end");
            }
            return Err(failure);
        }
        // A hand-over file the dispatcher's death left is removed here, the
        // recovery path of such a run.
        if let Some(folders) = Folders::of(run) {
            remove_leftover(&folders.control);
        }
        Self::write_request(run).map_err(|_| failure)?;
        let log = Log::open(&self.log_path(run)).map_err(|_| failure)?;
        let config = &self.shared.config;
        let deadline = later(config.clock.now(), config.pack_deadline);
        // What the run's login is, if it can still be read, is redacted from
        // `pack`'s output too.
        let login = config
            .harnesses
            .get(&run.harness)
            .and_then(|spec| config.run_login(spec))
            .unwrap_or_default();
        let mut stage = match config.spawn_stage(
            run,
            Shape::Pack,
            &log,
            deadline,
            None,
            Kept {
                home: &HomeMounts::default(),
                login: &login,
            },
        ) {
            Ok(stage) => stage,
            Err(reason) => {
                log.note("pack", reason);
                return Err(failure);
            }
        };
        // The wait after the deadline's SIGKILL is bounded, as `host_end`'s
        // is: a `pack` that cannot be killed (uninterruptible sleep) cannot
        // hang the dispatcher. The stage is dropped, which kills and reaps
        // what it can.
        let mut killed_steps = 0;
        let status = loop {
            if let Some(status) = poll_stage(&mut stage, &*config.clock) {
                break status;
            }
            if stage.deadline_hit {
                killed_steps += 1;
                if killed_steps > COMPLETE_STEPS {
                    log.note("pack", "pack did not end after it was killed");
                    return Err(failure);
                }
            }
            self.shared.wait();
        };
        match packed(&stage, status) {
            Packed::Done => Ok(()),
            Packed::NotThisRun => Err(HostFailure::NotThisRun),
            Packed::Failed => Err(failure),
            Packed::Fault => empty_pack(&run.folders.output).map_err(|_| failure),
        }
    }
}

// The scratch worker --------------------------------------------------------------

/// What a scratch sandbox is built from, borrowed: a host's settings, or what
/// `factory check` is given.
pub(super) struct ScratchBuild<'a> {
    pub tools: &'a Tools,
    pub program: &'a WorkerProgram,
    pub read_only: &'a [PathBuf],
    pub nix_daemon: bool,
    pub uid: u32,
    pub gid: u32,
    pub passed: &'a [(OsString, OsString)],
}

/// The names of the variables a sandbox of `program` passes or sets itself
/// (K-3): the probe does not count them as the dispatcher's.
pub(super) fn own_variable_names(program: &WorkerProgram) -> Vec<String> {
    let mut names: Vec<String> = PASSED_VARIABLES
        .iter()
        .chain(SET_VARIABLES.iter())
        .map(|name| (*name).to_owned())
        .collect();
    let (_, carried) = program.invocation(Vec::new());
    names.extend(
        program
            .extra
            .iter()
            .chain(carried.iter())
            .filter_map(|(name, _)| name.to_str().map(str::to_owned)),
    );
    names
}

/// What one scratch sandbox differs in.
struct Shaped<'a> {
    shape: Shape,
    program: &'a WorkerProgram,
    chdir: &'a Path,
    blocked: &'a [Blocked],
    resolv: Option<&'a Path>,
}

/// A scratch worker (design Part G): folders in a temporary folder, mounted
/// at the targets a worker named `.check` has under the factory directory;
/// nothing is created under the factory directory.
pub(super) struct ScratchWorker {
    pub(super) mounts: WorkerMounts,
    control: PathBuf,
    log: PathBuf,
    request: RunRequest,
}

impl ScratchWorker {
    /// Makes the worker's folders under `scratch`, whose targets are under
    /// `directory`. `None` when a folder or the request could not be made.
    pub(super) fn make(scratch: &Path, directory: &Path) -> Option<ScratchWorker> {
        let source = |name: &str| scratch.join(name);
        for folder in [
            "work/repo",
            "work/data",
            "work/home",
            "work/build",
            "work/cache",
            "in",
            "out",
            "control",
        ] {
            fs::create_dir_all(source(folder)).ok()?;
        }
        let work = directory.join("workers/.check");
        let exchange = directory.join("exchange/.check");
        let mounts = WorkerMounts {
            work: Mount {
                source: source("work"),
                target: work.clone(),
            },
            input: Mount {
                source: source("in"),
                target: exchange.join("in"),
            },
            output: Mount {
                source: source("out"),
                target: exchange.join("out"),
            },
        };
        let request = RunRequest {
            run: 0,
            worker: ".check".to_owned(),
            identity: FactoryIdentity::worker("check"),
            folders: WorkerFolders {
                input: mounts.input.target.clone(),
                output: mounts.output.target.clone(),
                work,
            },
            ticket: "01ARZ3NDEKTSV4RRFFQ69G5FD0".parse::<ItemId>().ok()?,
            primary: "main".to_owned(),
            prompt: String::new(),
            harness: String::new(),
            model: None,
            home: HomePlan::default(),
        };
        Some(ScratchWorker {
            mounts,
            control: source("control"),
            log: source("log"),
            request,
        })
    }

    /// The folders the harness's sandbox mounts, as the sandbox sees them.
    pub(super) fn harness_folders(&self) -> Vec<PathBuf> {
        HARNESS_FOLDERS
            .iter()
            .map(|folder| self.mounts.work.target.join(folder))
            .collect()
    }

    fn spec<'a>(
        &'a self,
        build: &'a ScratchBuild<'a>,
        masks: &'a [Mask],
        shaped: Shaped<'a>,
    ) -> SandboxSpec<'a> {
        SandboxSpec {
            shape: shaped.shape,
            tools: build.tools,
            program: shaped.program,
            mounts: &self.mounts,
            control: &self.control,
            read_only: build.read_only,
            masks,
            nix_daemon: build.nix_daemon,
            resolv_target: shaped.resolv,
            blocked: shaped.blocked,
            chdir: shaped.chdir,
            uid: build.uid,
            gid: build.gid,
            passed: build.passed,
            sources: &[],
            login: None,
            profile: &[],
        }
    }

    /// A `Pack`-shaped sandbox whose stage reads the request, finds `out/run`
    /// absent and answers 3. `None` when the request could not be written.
    pub(super) fn pack_command(
        &self,
        build: &ScratchBuild,
        masks: &[Mask],
    ) -> Option<SandboxCommand> {
        write_worker_request(
            &self.request,
            &ExchangeBounds::default(),
            &self.mounts.input.source.join("request"),
        )
        .ok()?;
        let inner = vec![self.mounts.input.target.join("request").into_os_string()];
        Some(command(
            &self.spec(
                build,
                masks,
                Shaped {
                    shape: Shape::Pack,
                    program: build.program,
                    chdir: &self.mounts.work.target,
                    blocked: &[],
                    resolv: None,
                },
            ),
            &inner,
        ))
    }

    /// A `Harness`-shaped sandbox, inside pasta, whose program is the worker
    /// program's `probe` stage reading `targets`, with `blocked` prohibited.
    /// `None` when a file of the scratch worker could not be written.
    pub(super) fn harness_command(
        &self,
        build: &ScratchBuild,
        masks: &[Mask],
        targets: &ProbeTargets,
        blocked: &[Blocked],
    ) -> Option<SandboxCommand> {
        // In `data`, not `home`: the probe finds `HOME` empty.
        fs::write(
            self.mounts.work.source.join("data/targets.json"),
            serde_json::to_vec(targets).ok()?,
        )
        .ok()?;
        fs::write(self.control.join("resolv.conf"), RESOLV_CONF).ok()?;
        let file = self.mounts.work.target.join("data/targets.json");
        let (arguments, variables) = build
            .program
            .invocation(vec![OsString::from("probe"), file.into_os_string()]);
        let mut program = build.program.clone();
        program.extra.extend(variables);
        let mut inner: Vec<OsString> = vec![OsString::from(PROGRAM_IN_SANDBOX)];
        inner.extend(arguments);
        Some(self.harness_sandbox(build, masks, &program, blocked, &inner))
    }

    /// A `Harness`-shaped sandbox, inside pasta, whose command is `inner`: a
    /// harness's program and arguments, as `factory check`'s `--version` runs
    /// it (K-8). `None` when the sandbox's `resolv.conf` could not be written.
    pub(super) fn command(
        &self,
        build: &ScratchBuild,
        masks: &[Mask],
        inner: &[OsString],
        blocked: &[Blocked],
    ) -> Option<SandboxCommand> {
        fs::write(self.control.join("resolv.conf"), RESOLV_CONF).ok()?;
        Some(self.harness_sandbox(build, masks, build.program, blocked, inner))
    }

    /// The command that starts a `Harness`-shaped sandbox of `program`'s
    /// worker stages around `inner`.
    fn harness_sandbox(
        &self,
        build: &ScratchBuild,
        masks: &[Mask],
        program: &WorkerProgram,
        blocked: &[Blocked],
        inner: &[OsString],
    ) -> SandboxCommand {
        let resolv = resolv_target(Path::new("/etc/resolv.conf"));
        let chdir = self.mounts.work.target.join("repo");
        command(
            &self.spec(
                build,
                masks,
                Shaped {
                    shape: Shape::Harness,
                    program,
                    chdir: &chdir,
                    blocked,
                    resolv: Some(&resolv),
                },
            ),
            inner,
        )
    }
}

/// Why a scratch sandbox's stage did not run to an end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ScratchError {
    /// Its first process could not be started.
    NotStarted,
    /// `launch` could not set the sandbox up (its marker).
    Launch,
    /// It did not end before the deadline.
    TimedOut,
}

/// A scratch sandbox's stage that ended.
pub(super) struct ScratchEnd {
    pub status: ExitStatus,
    /// What the stage wrote to its standard output, read by the host itself.
    pub stdout: Vec<u8>,
    /// What went to the log: the stage's standard error.
    pub text: String,
}

/// Runs `built` as `shape`'s stage of `worker` until it is complete or
/// `deadline` passes on `clock`, asking it every 10 ms through `sleep`. Each
/// step also calls `tick` with the time since the start, so that the caller
/// may act on the host's side meanwhile. The standard output is kept for the
/// caller, the standard error goes to the scratch worker's log, which is read
/// back and removed.
pub(super) fn run_scratch(
    worker: &ScratchWorker,
    built: &SandboxCommand,
    shape: Shape,
    deadline: OffsetDateTime,
    clock: &dyn Clock,
    sleep: &mut dyn FnMut(Duration),
    tick: &mut dyn FnMut(Duration),
) -> Result<ScratchEnd, ScratchError> {
    let log = Log::open(&worker.log).map_err(|_| ScratchError::NotStarted)?;
    let captured = Arc::new(Mutex::new(Vec::new()));
    let mut stage = start_captured(
        built,
        shape,
        worker.control.clone(),
        &log,
        None,
        Some(captured.clone()),
        &Arc::new(Vec::new()),
    )
    .map_err(|_| ScratchError::NotStarted)?;
    let started = clock.now();
    loop {
        if let Some(status) = poll_stage(&mut stage, clock) {
            let text = fs::read_to_string(&worker.log).unwrap_or_default();
            let _ = fs::remove_file(&worker.log);
            if fs::symlink_metadata(worker.control.join(marker_name(shape))).is_ok() {
                return Err(ScratchError::Launch);
            }
            let stdout = captured
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone();
            return Ok(ScratchEnd {
                status,
                stdout,
                text,
            });
        }
        let now = clock.now();
        if now >= deadline {
            // Dropping the stage kills its group.
            let _ = fs::remove_file(&worker.log);
            return Err(ScratchError::TimedOut);
        }
        tick(Duration::try_from(now - started).unwrap_or_default());
        sleep(POLL_STEP);
    }
}

// The start check -------------------------------------------------------------------

/// Starts a scratch worker's sandboxes and shows that they run (K-1's
/// `sandbox` and `network` checks, reduced to what the host needs to start a
/// run): a `Pack`-shaped sandbox whose stage answers 3 (`out/run` names no
/// run), and a `Harness`-shaped one, inside pasta with the host's addresses
/// prohibited as a real harness start has them, whose program is the `probe`
/// stage with no targets and whose report the host reads from the probe's own
/// standard output. `scratch` is a folder of the caller's, which this fills
/// and leaves; nothing is created under the factory directory. `Err` says in
/// plain words which sandbox did not start.
///
/// Each sandbox is waited for for at most 30 seconds in real 10 ms steps: the
/// settings' sleeper cannot be used through a shared reference.
pub fn sandbox_starts(settings: &SandboxSettings, scratch: &Path) -> Result<(), String> {
    let io_error = |what: &str| format!("the scratch worker's {what} could not be made");
    let worker =
        ScratchWorker::make(scratch, &settings.directory).ok_or_else(|| io_error("folders"))?;
    let masked = masks(&settings.read_only).map_err(|refusal| refusal.reason.to_owned())?;
    let build = ScratchBuild {
        tools: &settings.tools,
        program: &settings.program,
        read_only: &settings.read_only,
        nix_daemon: settings.nix == NixSetting::Untrusted,
        uid: settings.uid,
        gid: settings.gid,
        passed: &settings.passed,
    };
    let clock = &*settings.clock;
    let mut sleep = |step: Duration| std::thread::sleep(step);
    let mut wait = |shape: Shape, built: &SandboxCommand| -> Result<ScratchEnd, String> {
        run_scratch(
            &worker,
            built,
            shape,
            clock.now() + SCRATCH_LIMIT,
            clock,
            &mut sleep,
            &mut |_| {},
        )
        .map_err(|error| match error {
            ScratchError::NotStarted => format!(
                "the {}-shaped sandbox's first process did not start",
                shape.stage()
            ),
            ScratchError::Launch => {
                format!(
                    "launch could not start the {}-shaped sandbox",
                    shape.stage()
                )
            }
            ScratchError::TimedOut => format!(
                "the {}-shaped sandbox did not end within 30 seconds",
                shape.stage()
            ),
        })
    };
    // The test gate's own message keeps the stage's last line of standard
    // error, which may hold a path: it is not a published reason.
    let reason = |shape: Shape, status: ExitStatus, text: &str| -> String {
        let line = text
            .lines()
            .rev()
            .find(|line| !line.trim().is_empty())
            .unwrap_or("no output");
        let line: String = line.chars().take(160).collect();
        format!(
            "the {}-shaped sandbox ended with status {} ({line})",
            shape.stage(),
            status_code(status)
        )
    };

    let pack = worker
        .pack_command(&build, &masked)
        .ok_or_else(|| io_error("request"))?;
    let end = wait(Shape::Pack, &pack)?;
    if end.status.code() != Some(3) {
        return Err(reason(Shape::Pack, end.status, &end.text));
    }

    let addresses = host_addresses(&settings.tools.ip)
        .ok_or_else(|| "the host's addresses could not be read".to_owned())?;
    let harness = worker
        .harness_command(&build, &masked, &ProbeTargets::default(), &addresses)
        .ok_or_else(|| io_error("targets"))?;
    let end = wait(Shape::Harness, &harness)?;
    if end.status.code() != Some(0)
        || ProbeReport::from_output(&String::from_utf8_lossy(&end.stdout)).is_none()
    {
        return Err(reason(Shape::Harness, end.status, &end.text));
    }
    Ok(())
}
