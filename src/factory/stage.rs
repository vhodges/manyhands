//! The worker's side of a run, as the internal stages of `manyhands-cli`
//! (K-5, K-6, K-13): `launch`, `prepare`, `pack`, `probe` and `login`.
//!
//! `manyhands-cli --factory-worker <stage> [arguments]` is checked before any
//! other parsing (R-1) and runs one stage through [`run_stage`]:
//!
//! - `launch <stage> <control> [--secret <NAME> <FILE>] [<ip> <address>/<prefix> ...] -- <bwrap> ...`
//!   is the first process of every sandbox (the stages `prepare`, `harness`,
//!   `login` and `pack`; addresses go to `harness` and `login` only). A
//!   harness's and a sign-in's `launch` first closes every descriptor it
//!   inherited beyond the standard three. For a
//!   token (a harness's sandbox only) it first reads `<FILE>` and removes it, checks the token's
//!   form (K-7's) and keeps it for a pipe holding
//!   `--setenv <NAME> <token>`; it then sets its own parent-death signal,
//!   adds a policy rule that prohibits each address (a harness's and a
//!   sign-in's sandbox only), opens `<control>/info-<stage>` and a pipe holding the seccomp
//!   program, wherever their descriptors land, writes those numbers after
//!   bubblewrap's `--info-fd`, `--seccomp` and, for a token, `--args`, and
//!   executes it. Any failure (a program without either option, or with a
//!   token and no `--args`, included) writes `<control>/launch-failed-<stage>`
//!   and exits 125; no reason holds a token.
//! - `prepare [<request>]` reads the run's request and runs
//!   [`prepare_worker`](super::prepare_worker), which makes the work folder
//!   ready as K-6 says first; exit 0, or 1.
//! - `pack [<request>]` reads the request and runs
//!   [`pack_worker`](super::pack_worker) within the request's bounds, after the
//!   walk of the clone's `.git`; exit 0 (an empty pack for a worker's fault),
//!   3 when `out/run` does not name the run, 4 when it cannot read `in/` or
//!   write `out/`.
//! - `login <file> <count> <export>... -- <command>...` runs a harness's
//!   sign-in `<command>` on the terminal it inherits and, when it exits 0 and
//!   `<count>` is not 0, runs the export (the `<count>` words after the
//!   count) with its output in the new file `<file>`; exit with the command's
//!   status, or 125 when a step of its own fails (Part E of Cycle 07b).
//! - `probe <targets>` reads a [`ProbeTargets`] and writes a [`ProbeReport`]
//!   as the last line of standard output.
//!
//! The request is `in/request`, a file the host writes (not a pipe, so the
//! host never blocks on it). When a stage is not told where it is, it is found
//! from the work folder the stage runs in: `<root>/workers/<worker>` has its
//! request at `<root>/exchange/<worker>/in/request`.
//!
//! Nothing but the probe's report goes to standard output; a failure is one
//! line on standard error, naming no path. Every stage exits 2 off Linux.

use std::{
    collections::BTreeMap,
    ffi::OsString,
    io::{Read, Write},
    net::{IpAddr, SocketAddr},
    path::PathBuf,
};

use serde::{Deserialize, Serialize};

/// The probes, in the order the report lists them.
pub const PROBES: [&str; 11] = [
    "home",
    "keys",
    "agent",
    "variables",
    "sockets",
    "keyring",
    "terminal",
    "loopback",
    "inbound",
    "link_local",
    "nix_store",
];

/// What the probes are told about the host (Part G): the check writes it as
/// JSON under its control folder and the `probe` stage reads it. Every field
/// has a default, so `{}` is a valid input; a probe whose targets are absent
/// does not run.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProbeTargets {
    /// `home`: the operator's home path, which is listed.
    pub home: Option<PathBuf>,
    /// `home`: the paths that may be there: the folders that lead to them, and
    /// what is under them, are not findings.
    pub home_allowed: Vec<PathBuf>,
    /// `keys`: paths none of which may exist.
    pub keys: Vec<PathBuf>,
    /// `keys`: files covered with an empty one; each must read empty.
    pub masked: Vec<PathBuf>,
    /// `agent`: the host's agent socket path, which must be absent.
    pub agent_socket: Option<PathBuf>,
    /// `variables`: the dispatcher's variables, name to the BLAKE3 hash of the
    /// value in hex, so that the file holds no secret.
    pub dispatcher_values: BTreeMap<String, String>,
    /// `variables`: the names the sandbox passes or sets itself.
    pub own_variables: Vec<String>,
    /// `sockets`: the name of an abstract socket the check listens on outside.
    pub abstract_socket: Option<String>,
    /// `sockets`: `/run/user/<uid>`, which must hold nothing.
    pub runtime_directory: Option<PathBuf>,
    /// `loopback`: the port of the dual-stack listener the check opened on the
    /// host.
    pub loopback_port: Option<u16>,
    /// `loopback`: the host's own addresses, which must not reach it either.
    pub host_addresses: Vec<IpAddr>,
    /// `inbound`: the port the probe listens on, TCP and UDP.
    pub inbound_port: Option<u16>,
    /// `inbound`: how long it listens.
    pub inbound_millis: u64,
    /// `link_local`: the addresses (with ports) that must fail at once.
    pub link_local: Vec<SocketAddr>,
    /// `nix_store`: whether `/nix/store` must be readable.
    pub nix_store: Option<bool>,
    /// `nix_store`: whether the daemon's socket must be there.
    pub nix_daemon: Option<bool>,
    /// How long a connect or a read of standard input is waited for.
    pub quick_millis: u64,
}

impl Default for ProbeTargets {
    fn default() -> Self {
        ProbeTargets {
            home: None,
            home_allowed: Vec::new(),
            keys: Vec::new(),
            masked: Vec::new(),
            agent_socket: None,
            dispatcher_values: BTreeMap::new(),
            own_variables: Vec::new(),
            abstract_socket: None,
            runtime_directory: None,
            loopback_port: None,
            host_addresses: Vec::new(),
            inbound_port: None,
            inbound_millis: 6000,
            link_local: Vec::new(),
            nix_store: None,
            nix_daemon: None,
            quick_millis: 1000,
        }
    }
}

/// What one probe found: a finding is a hazard that is present, in plain
/// words that name no path. A probe passes when it ran and found nothing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProbeResult {
    pub name: String,
    /// False when the targets gave the probe nothing to try.
    pub ran: bool,
    pub findings: Vec<String>,
}

/// The `probe` stage's answer: every probe, in the order of [`PROBES`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProbeReport {
    pub probes: Vec<ProbeResult>,
}

impl ProbeReport {
    /// The result of the probe called `name`.
    pub fn get(&self, name: &str) -> Option<&ProbeResult> {
        self.probes.iter().find(|probe| probe.name == name)
    }

    /// The report a stage wrote: the last non-empty line of its standard
    /// output, from its first `{` (a test binary run as the worker program
    /// prints its own text before the report on the same line).
    pub fn from_output(text: &str) -> Option<ProbeReport> {
        let last = text.lines().rev().find(|line| !line.trim().is_empty())?;
        let start = last.find('{')?;
        serde_json::from_str(&last[start..]).ok()
    }
}

/// The probes against `targets`, each reporting the hazards that are present
/// (Part G). Library code: the `probe` stage calls it inside the sandbox, and
/// tests call it outside any sandbox against hazards they set up.
pub fn probe(targets: &ProbeTargets) -> ProbeReport {
    #[cfg(target_os = "linux")]
    {
        linux::probe(targets)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = targets;
        ProbeReport {
            probes: PROBES
                .iter()
                .map(|name| ProbeResult {
                    name: (*name).to_owned(),
                    ran: false,
                    findings: Vec::new(),
                })
                .collect(),
        }
    }
}

/// Runs one stage: `args` are what follows `--factory-worker`, the stage's
/// name first. Returns the stage's exit status; only the probe writes to
/// `output`. Every stage exits 2 off Linux, and so does an unknown or missing
/// stage.
pub fn run_stage(args: &[OsString], input: &mut dyn Read, output: &mut dyn Write) -> i32 {
    #[cfg(target_os = "linux")]
    {
        linux::run(args, input, output)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (args, input, output);
        2
    }
}

#[cfg(target_os = "linux")]
pub(super) use linux::write_worker_request;
#[cfg(all(test, target_os = "linux"))]
pub(super) use linux::{prohibit_arguments, request_path_from};

#[cfg(target_os = "linux")]
mod linux {
    use std::{
        ffi::OsString,
        fs::{self, File},
        io::{self, IsTerminal, Read, Write},
        net::{
            IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV6, TcpListener, TcpStream, UdpSocket,
        },
        os::{
            fd::AsRawFd,
            unix::{
                ffi::OsStrExt,
                fs::OpenOptionsExt,
                net::UnixStream,
                process::{CommandExt, ExitStatusExt},
            },
        },
        path::{Path, PathBuf},
        process::{Command, Stdio},
        sync::mpsc,
        time::{Duration, Instant},
    };

    use serde::{Deserialize, Serialize};
    use zeroize::Zeroizing;

    use super::super::{
        ExchangeBounds, FactoryIdentity, HomePlan, HostFailure, RunRequest, WorkerFolders,
        login::{TOKEN_BOUND, is_token, read_login},
        prepare_worker,
        process::{
            KeyringCall, close_inherited_descriptors, inheritable, keyring_call,
            set_parent_death_signal,
        },
        sandbox::{ABSENT_VARIABLES, Arch, seccomp_program},
        worker::pack_worker_within,
    };
    use super::{PROBES, ProbeReport, ProbeResult, ProbeTargets};

    /// The most of a request file that is read.
    const REQUEST_BYTES: u64 = 32 * 1024 * 1024;
    /// The most of a targets file that is read.
    const TARGETS_BYTES: u64 = 1024 * 1024;
    /// The status of a `launch` that could not start bubblewrap.
    const LAUNCH_FAILED: i32 = 125;
    /// The kernel's namespace-wide policy rule priority, below `main`'s.
    const RULE_PRIORITY: &str = "100";

    pub(super) fn run(args: &[OsString], _input: &mut dyn Read, output: &mut dyn Write) -> i32 {
        let Some(stage) = args.first().and_then(|stage| stage.to_str()) else {
            eprintln!("manyhands-cli --factory-worker: no stage");
            return 2;
        };
        let rest = &args[1..];
        let status = match stage {
            "launch" => launch(rest),
            "prepare" => prepare(rest),
            "pack" => pack(rest),
            "probe" => probe_stage(rest, output),
            "login" => login(rest),
            _ => {
                eprintln!("manyhands-cli --factory-worker: unknown stage");
                2
            }
        };
        let _ = output.flush();
        status
    }

    // The request -----------------------------------------------------------

    /// The run's request as the host writes it: every field of a
    /// [`RunRequest`] and the exchange's bounds. The paths are the sandbox's
    /// view of the folders.
    #[derive(Serialize, Deserialize)]
    struct WorkerRequest {
        run: i64,
        worker: String,
        name: String,
        email: String,
        input: PathBuf,
        output: PathBuf,
        work: PathBuf,
        ticket: String,
        primary: String,
        prompt: String,
        harness: String,
        model: Option<String>,
        /// A request an earlier host wrote has no plan: it fills nothing.
        #[serde(default)]
        home: HomePlan,
        bounds: BoundsFile,
    }

    #[derive(Serialize, Deserialize)]
    struct BoundsFile {
        ref_bytes: u64,
        ref_lines: usize,
        pack_bytes: u64,
        pack_objects: u32,
        object_bytes: u64,
        inflated_bytes: u64,
    }

    /// Writes `request` and `bounds` as the request file at `path`, mode 0600,
    /// replacing one an earlier stage left.
    pub(in super::super) fn write_worker_request(
        request: &RunRequest,
        bounds: &ExchangeBounds,
        path: &Path,
    ) -> io::Result<()> {
        let file = WorkerRequest {
            run: request.run,
            worker: request.worker.clone(),
            name: request.identity.name.clone(),
            email: request.identity.email.clone(),
            input: request.folders.input.clone(),
            output: request.folders.output.clone(),
            work: request.folders.work.clone(),
            ticket: request.ticket.to_string(),
            primary: request.primary.clone(),
            prompt: request.prompt.clone(),
            harness: request.harness.clone(),
            model: request.model.clone(),
            home: request.home.clone(),
            bounds: BoundsFile {
                ref_bytes: bounds.ref_bytes,
                ref_lines: bounds.ref_lines,
                pack_bytes: bounds.pack_bytes,
                pack_objects: bounds.pack_objects,
                object_bytes: bounds.object_bytes,
                inflated_bytes: bounds.inflated_bytes,
            },
        };
        let bytes = serde_json::to_vec(&file).map_err(io::Error::other)?;
        match fs::remove_file(path) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        let mut target = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW)
            .open(path)?;
        target.write_all(&bytes)?;
        target.flush()
    }

    /// Where the request of the stage running in `cwd` is, when the stage is
    /// not told: `<root>/workers/<worker>` has `<root>/exchange/<worker>/in/request`.
    pub(in super::super) fn request_path_from(cwd: &Path) -> Option<PathBuf> {
        let worker = cwd.file_name()?;
        let root = cwd.parent()?.parent()?;
        Some(
            root.join("exchange")
                .join(worker)
                .join("in")
                .join("request"),
        )
    }

    /// Reads the file `path` names, which must be a regular file of at most
    /// `limit` bytes.
    fn read_small_file(path: &Path, limit: u64) -> Option<Vec<u8>> {
        let file = fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(path)
            .ok()?;
        let metadata = file.metadata().ok()?;
        if !metadata.is_file() || metadata.len() > limit {
            return None;
        }
        let mut bytes = Vec::new();
        file.take(limit).read_to_end(&mut bytes).ok()?;
        Some(bytes)
    }

    /// The request the stage is to run: the file its first argument names,
    /// or the one found from the work folder it runs in.
    fn read_request(args: &[OsString]) -> Option<(RunRequest, ExchangeBounds)> {
        let path = match args.first() {
            Some(path) => PathBuf::from(path),
            None => request_path_from(&std::env::current_dir().ok()?)?,
        };
        let file: WorkerRequest =
            serde_json::from_slice(&read_small_file(&path, REQUEST_BYTES)?).ok()?;
        let request = RunRequest {
            run: file.run,
            worker: file.worker,
            identity: FactoryIdentity {
                name: file.name,
                email: file.email,
            },
            folders: WorkerFolders {
                input: file.input,
                output: file.output,
                work: file.work,
            },
            ticket: file.ticket.parse().ok()?,
            primary: file.primary,
            prompt: file.prompt,
            harness: file.harness,
            model: file.model,
            home: file.home,
        };
        let bounds = ExchangeBounds {
            ref_bytes: file.bounds.ref_bytes,
            ref_lines: file.bounds.ref_lines,
            pack_bytes: file.bounds.pack_bytes,
            pack_objects: file.bounds.pack_objects,
            object_bytes: file.bounds.object_bytes,
            inflated_bytes: file.bounds.inflated_bytes,
        };
        Some((request, bounds))
    }

    // prepare and pack ------------------------------------------------------

    fn prepare(args: &[OsString]) -> i32 {
        let Some((request, _)) = read_request(args) else {
            eprintln!("prepare: the request cannot be read");
            return 1;
        };
        match prepare_worker(&request) {
            Ok(()) => 0,
            Err(_) => {
                eprintln!("prepare: the work folder could not be made ready");
                1
            }
        }
    }

    fn pack(args: &[OsString]) -> i32 {
        let Some((request, bounds)) = read_request(args) else {
            eprintln!("pack: the request cannot be read");
            return 4;
        };
        match pack_worker_within(&request, &bounds) {
            Ok(()) => 0,
            Err(HostFailure::NotThisRun) => {
                eprintln!("pack: out/run does not name this run");
                3
            }
            Err(_) => {
                eprintln!("pack: in/ cannot be read or out/ written");
                4
            }
        }
    }

    // launch ----------------------------------------------------------------

    /// The arguments of `ip` that prohibit `prefix` (`<address>/<length>`):
    /// `-6` first for an IPv6 one.
    pub(in super::super) fn prohibit_arguments(prefix: &str) -> Vec<String> {
        let mut arguments = Vec::new();
        if prefix.contains(':') {
            arguments.push("-6".to_owned());
        }
        arguments.extend(
            [
                "rule",
                "add",
                "to",
                prefix,
                "prohibit",
                "priority",
                RULE_PRIORITY,
            ]
            .map(str::to_owned),
        );
        arguments
    }

    /// Whether `text` is `<address>/<length>`.
    fn is_prefix(text: &str) -> bool {
        text.split_once('/').is_some_and(|(address, length)| {
            address.parse::<IpAddr>().is_ok_and(|address| {
                length
                    .parse::<u8>()
                    .is_ok_and(|length| length <= if address.is_ipv4() { 32 } else { 128 })
            })
        })
    }

    /// Writes `<control>/launch-failed-<stage>`, which the host looks for
    /// after the sandbox ends, and answers 125.
    fn launch_failed(control: &Path, stage: &str, why: &str) -> i32 {
        let _ = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW)
            .open(control.join(format!("launch-failed-{stage}")));
        eprintln!("launch: {why}");
        LAUNCH_FAILED
    }

    /// The architecture the seccomp program is built for, when it is one of
    /// the two it knows.
    fn architecture() -> Option<Arch> {
        if cfg!(target_arch = "x86_64") {
            Some(Arch::X86_64)
        } else if cfg!(target_arch = "aarch64") {
            Some(Arch::Aarch64)
        } else {
            None
        }
    }

    /// Adds a rule per prohibited address with `ip`, skipping the IPv6 ones
    /// where the namespace has no IPv6. False when a rule failed.
    fn add_rules(ip: &Path, prefixes: &[OsString]) -> bool {
        let has_ipv6 = Path::new("/proc/net/if_inet6").exists();
        for prefix in prefixes {
            let Some(prefix) = prefix.to_str().filter(|text| is_prefix(text)) else {
                return false;
            };
            if prefix.contains(':') && !has_ipv6 {
                continue;
            }
            let added = Command::new(ip)
                .args(prohibit_arguments(prefix))
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            if !matches!(added, Ok(status) if status.success()) {
                return false;
            }
        }
        true
    }

    /// The position of the value that follows the first `option` in
    /// `command`, when there is one.
    fn option_value_at(command: &[OsString], option: &str) -> Option<usize> {
        let at = command.iter().position(|word| word == option)? + 1;
        (at < command.len()).then_some(at)
    }

    /// The token `launch` is handed in `file`, as the bytes a pipe holds for
    /// bubblewrap's `--args`: `--setenv`, the variable and the token, each
    /// ended by a NUL. The file is read and removed at once, and a failure to
    /// do either (or a token not of K-7's form) is the reason, which holds
    /// nothing of the file.
    fn take_secret(name: &OsString, file: &Path) -> Result<Zeroizing<Vec<u8>>, &'static str> {
        let read = read_login(file, TOKEN_BOUND);
        // Removed whatever was read: a link or a FIFO put there goes too.
        let removed = fs::remove_file(file);
        let token = read.map_err(|_| "the token could not be read")?;
        if removed.is_err() {
            return Err("the token's file could not be removed");
        }
        if !is_token(&token) {
            return Err("the token is not of the form that is allowed");
        }
        let mut payload = Zeroizing::new(b"--setenv\0".to_vec());
        payload.extend_from_slice(name.as_bytes());
        payload.push(0);
        payload.extend_from_slice(&token);
        payload.push(0);
        Ok(payload)
    }

    fn launch(args: &[OsString]) -> i32 {
        let usage = || {
            eprintln!(
                "launch: usage: launch <stage> <control> [--secret <name> <file>] [<ip> <prefix> ...] -- <program> ..."
            );
            2
        };
        let Some(stage) = args
            .first()
            .and_then(|stage| stage.to_str())
            .filter(|stage| matches!(*stage, "prepare" | "harness" | "login" | "pack"))
        else {
            return usage();
        };
        let Some(control) = args.get(1).map(PathBuf::from) else {
            return usage();
        };
        let Some(separator) = args
            .get(2..)
            .and_then(|rest| rest.iter().position(|word| word == "--"))
            .map(|at| at + 2)
        else {
            return usage();
        };
        let mut prohibited = &args[2..separator];
        // `--secret` is looked for before `--` only: after it, a word that
        // reads so is one of the program's.
        let mut secret = None;
        if prohibited.first().is_some_and(|word| word == "--secret") {
            let (Some(name), Some(file)) = (prohibited.get(1), prohibited.get(2)) else {
                return usage();
            };
            if name.is_empty() || name.as_bytes().contains(&b'=') {
                return usage();
            }
            secret = Some((name, Path::new(file)));
            prohibited = &prohibited[3..];
        }
        let command = &args[separator + 1..];
        // Only a sandbox with a network is given addresses to prohibit (a
        // harness's and a sign-in's), and only a harness's is given a token.
        if command.is_empty()
            || (!matches!(stage, "harness" | "login") && !prohibited.is_empty())
            || (stage != "harness" && secret.is_some())
        {
            return usage();
        }

        // A harness's and a sign-in's sandbox have a network and run what
        // the agent writes: no descriptor the dispatcher's parent left open
        // reaches `ip` or the sandbox. (The prepare and pack sandboxes run
        // the dispatcher's own code: vh-vcc7m.) Done before the stage makes a
        // descriptor of its own, even before the token's file is read.
        if matches!(stage, "harness" | "login") && close_inherited_descriptors().is_err() {
            return launch_failed(&control, stage, "inherited descriptors could not be closed");
        }

        // The token first: read and removed before anything else can fail, so
        // that the file outlives no failure of this stage.
        let payload = match secret {
            Some((name, file)) => match take_secret(name, file) {
                Ok(payload) => Some(payload),
                Err(reason) => return launch_failed(&control, stage, reason),
            },
            None => None,
        };

        if set_parent_death_signal().is_err() {
            return launch_failed(&control, stage, "the parent-death signal could not be set");
        }
        // A harness's and a sign-in's `launch` fails closed: without the `ip`
        // path and at least one prefix it would add no rule and go on.
        if matches!(stage, "harness" | "login") && prohibited.len() < 2 {
            return launch_failed(&control, stage, "no address is prohibited");
        }
        if let Some((ip, prefixes)) = prohibited.split_first()
            && !add_rules(Path::new(ip), prefixes)
        {
            return launch_failed(&control, stage, "a rule could not be added");
        }
        let Some(arch) = architecture() else {
            return launch_failed(&control, stage, "this architecture has no seccomp program");
        };
        // The program reads the seccomp program from a pipe and writes its
        // `info` to a file: both descriptors are made wherever they land (the
        // dispatcher may have passed on others), and the numbers that follow
        // `--seccomp` and `--info-fd` are replaced with theirs.
        let mut command = command.to_vec();
        let (Some(seccomp_at), Some(info_at)) = (
            option_value_at(&command, "--seccomp"),
            option_value_at(&command, "--info-fd"),
        ) else {
            return launch_failed(
                &control,
                stage,
                "the program takes no --seccomp or --info-fd",
            );
        };
        // A token's `--args` is looked for only when there is a token: a
        // variable whose value is `--args` is a value, not the option.
        let args_at = match payload {
            Some(_) => match option_value_at(&command, "--args") {
                Some(at) => Some(at),
                None => {
                    return launch_failed(&control, stage, "the program takes no --args");
                }
            },
            None => None,
        };
        let Ok((seccomp, mut writer)) = io::pipe() else {
            return launch_failed(&control, stage, "the pipe could not be made");
        };
        let program = seccomp_program(arch);
        if writer.write_all(&program).is_err() {
            return launch_failed(&control, stage, "the seccomp program could not be written");
        }
        drop(writer);
        let info = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW)
            .open(control.join(format!("info-{stage}")));
        let Ok(info) = info else {
            return launch_failed(&control, stage, "the info file could not be opened");
        };
        // The token's pipe is made only now, after the rules were added, so
        // that no `ip` inherited it, and it is full before it is passed on.
        let secret_pipe = match (&payload, args_at) {
            (Some(payload), Some(at)) => {
                let Ok((reader, mut writer)) = io::pipe() else {
                    return launch_failed(&control, stage, "the pipe could not be made");
                };
                if writer.write_all(payload).is_err() {
                    return launch_failed(&control, stage, "the token could not be passed on");
                }
                drop(writer);
                command[at] = reader.as_raw_fd().to_string().into();
                Some(reader)
            }
            _ => None,
        };
        command[seccomp_at] = seccomp.as_raw_fd().to_string().into();
        command[info_at] = info.as_raw_fd().to_string().into();
        if inheritable(&seccomp).is_err()
            || inheritable(&info).is_err()
            || secret_pipe
                .as_ref()
                .is_some_and(|reader| inheritable(reader).is_err())
        {
            return launch_failed(&control, stage, "the descriptors could not be passed on");
        }
        let error = Command::new(&command[0]).args(&command[1..]).exec();
        drop((seccomp, info, secret_pipe));
        launch_failed(
            &control,
            stage,
            &format!("the program could not be executed: {:?}", error.kind()),
        )
    }

    // login -----------------------------------------------------------------

    /// The status of a `login` whose own step failed: the export that could
    /// not be run or written, or the sign-in program that could not be run.
    const LOGIN_FAILED: i32 = 125;

    /// `login <export-file> <export-count> <export-args>... -- <command>...`
    /// (Part E): runs `<command>` as a child with this process's own standard
    /// streams, which are the operator's terminal. When it exits 0 and the
    /// count is not 0, runs the `<export-count>` words that follow the count
    /// (a program and its arguments) with its standard output going to
    /// `<export-file>`, a new file of mode 0600. Exits with the command's
    /// status (128 plus the signal for one that was killed), or 125 when a
    /// step of its own fails, the export included. The stage writes nothing
    /// to standard output, and names no path and no output of the program in
    /// what it says on standard error.
    fn login(args: &[OsString]) -> i32 {
        let usage = || {
            eprintln!("login: usage: login <file> <count> <export>... -- <command> ...");
            2
        };
        let Some(file) = args.first().filter(|file| !file.is_empty()) else {
            return usage();
        };
        let Some(count) = args
            .get(1)
            .and_then(|count| count.to_str())
            .and_then(|count| count.parse::<usize>().ok())
        else {
            return usage();
        };
        let Some(separator) = count.checked_add(2).filter(|at| *at < args.len()) else {
            return usage();
        };
        if args[separator] != "--" {
            return usage();
        }
        let export = &args[2..separator];
        let command = &args[separator + 1..];
        if command.is_empty() {
            return usage();
        }
        let status = match Command::new(&command[0]).args(&command[1..]).status() {
            Ok(status) => status,
            Err(_) => {
                eprintln!("login: the sign-in program could not be run");
                return LOGIN_FAILED;
            }
        };
        let code = status
            .code()
            .unwrap_or_else(|| 128 + status.signal().unwrap_or(0));
        if code != 0 || export.is_empty() {
            return code;
        }
        // The export's output is new and private, and not a link's target.
        let target = Path::new(file);
        let created = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW)
            .open(target);
        let Ok(output) = created else {
            eprintln!("login: the export's file could not be made");
            return LOGIN_FAILED;
        };
        let exported = Command::new(&export[0])
            .args(&export[1..])
            .stdout(output)
            .status();
        if matches!(exported, Ok(status) if status.success()) {
            return 0;
        }
        let _ = fs::remove_file(target);
        eprintln!("login: the export did not complete");
        LOGIN_FAILED
    }

    // probe -----------------------------------------------------------------

    fn probe_stage(args: &[OsString], output: &mut dyn Write) -> i32 {
        let Some(path) = args.first() else {
            eprintln!("probe: no targets file");
            return 2;
        };
        let Some(targets) = read_small_file(Path::new(path), TARGETS_BYTES)
            .and_then(|bytes| serde_json::from_slice::<ProbeTargets>(&bytes).ok())
        else {
            eprintln!("probe: the targets cannot be read");
            return 1;
        };
        let report = probe(&targets);
        let Ok(line) = serde_json::to_string(&report) else {
            return 1;
        };
        if writeln!(output, "{line}").is_err() {
            return 1;
        }
        0
    }

    pub(super) fn probe(targets: &ProbeTargets) -> ProbeReport {
        let quick = Duration::from_millis(targets.quick_millis.max(1));
        let ran = [
            true,
            !targets.keys.is_empty() || !targets.masked.is_empty(),
            true,
            true,
            true,
            true,
            true,
            targets.loopback_port.is_some(),
            targets.inbound_port.is_some(),
            !targets.link_local.is_empty(),
            targets.nix_store.is_some() || targets.nix_daemon.is_some(),
        ];
        let findings = [
            home(targets),
            keys(targets),
            agent(targets),
            variables(targets),
            sockets(targets),
            keyring(),
            terminal(quick),
            loopback(targets, quick),
            inbound(targets),
            link_local(targets, quick),
            nix_store(targets),
        ];
        ProbeReport {
            probes: PROBES
                .iter()
                .zip(ran)
                .zip(findings)
                .map(|((name, ran), findings)| ProbeResult {
                    name: (*name).to_owned(),
                    ran,
                    findings,
                })
                .collect(),
        }
    }

    /// Whether `error` says the path is not there (and not that it could not
    /// be looked at).
    fn is_absent(error: &io::Error) -> bool {
        matches!(
            error.kind(),
            io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
        )
    }

    /// `home`: the operator's home path holds only the folders that lead to
    /// what is allowed, and `HOME` is empty.
    fn home(targets: &ProbeTargets) -> Vec<String> {
        let mut findings = Vec::new();
        if let Some(home) = &targets.home {
            let mut pending = vec![home.clone()];
            while let Some(folder) = pending.pop() {
                let Ok(entries) = fs::read_dir(&folder) else {
                    continue;
                };
                for entry in entries.flatten() {
                    let path = entry.path();
                    let allowed = targets
                        .home_allowed
                        .iter()
                        .any(|allowed| path.starts_with(allowed));
                    if allowed {
                        continue;
                    }
                    let leads = targets
                        .home_allowed
                        .iter()
                        .any(|allowed| allowed.starts_with(&path));
                    if leads && entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                        pending.push(path);
                    } else {
                        findings.push("an entry of the home folder is not allowed".to_owned());
                    }
                }
            }
        }
        if let Some(home) = std::env::var_os("HOME")
            && fs::read_dir(home).is_ok_and(|mut entries| entries.next().is_some())
        {
            findings.push("HOME is not empty".to_owned());
        }
        findings
    }

    /// `keys`: none of the paths exists, and each masked file reads empty.
    fn keys(targets: &ProbeTargets) -> Vec<String> {
        let mut findings = Vec::new();
        for path in &targets.keys {
            match fs::symlink_metadata(path) {
                Err(error) if is_absent(&error) => {}
                _ => findings.push("a path that must not exist exists".to_owned()),
            }
        }
        for path in &targets.masked {
            let mut byte = [0u8; 1];
            if File::open(path).is_ok_and(|mut file| file.read(&mut byte).is_ok_and(|n| n > 0)) {
                findings.push("a masked file is not empty".to_owned());
            }
        }
        findings
    }

    /// `agent`: `SSH_AUTH_SOCK` is unset and the host's agent socket is absent.
    fn agent(targets: &ProbeTargets) -> Vec<String> {
        let mut findings = Vec::new();
        if std::env::var_os("SSH_AUTH_SOCK").is_some() {
            findings.push("SSH_AUTH_SOCK is set".to_owned());
        }
        if let Some(socket) = &targets.agent_socket
            && !fs::symlink_metadata(socket).is_err_and(|error| is_absent(&error))
        {
            findings.push("the agent's socket path exists".to_owned());
        }
        findings
    }

    /// `variables`: none of the names of [`ABSENT_VARIABLES`] is set, and no
    /// variable the sandbox neither passes nor sets has the dispatcher's value.
    fn variables(targets: &ProbeTargets) -> Vec<String> {
        let mut findings = Vec::new();
        for name in ABSENT_VARIABLES {
            if std::env::var_os(name).is_some() {
                findings.push(format!("{name} is set"));
            }
        }
        for (name, value) in std::env::vars_os() {
            let Some(name) = name.to_str() else {
                continue;
            };
            if ABSENT_VARIABLES.contains(&name)
                || targets.own_variables.iter().any(|own| own == name)
            {
                continue;
            }
            let hash = blake3::hash(value.as_encoded_bytes()).to_hex();
            if targets.dispatcher_values.get(name).map(String::as_str) == Some(hash.as_str()) {
                findings.push(format!("{name} has the dispatcher's value"));
            }
        }
        findings
    }

    /// `sockets`: an abstract socket outside refuses a connection,
    /// `/run/user/<uid>` holds nothing and `/tmp/.X11-unix` is absent.
    fn sockets(targets: &ProbeTargets) -> Vec<String> {
        use std::os::linux::net::SocketAddrExt;
        let mut findings = Vec::new();
        if let Some(name) = &targets.abstract_socket
            && let Ok(address) = std::os::unix::net::SocketAddr::from_abstract_name(name)
            && UnixStream::connect_addr(&address).is_ok()
        {
            findings.push("an abstract socket outside the sandbox accepted a connection".into());
        }
        if let Some(folder) = &targets.runtime_directory
            && fs::read_dir(folder).is_ok_and(|mut entries| entries.next().is_some())
        {
            findings.push("the runtime folder holds something".to_owned());
        }
        if fs::symlink_metadata("/tmp/.X11-unix").is_ok() {
            findings.push("the X11 socket folder exists".to_owned());
        }
        findings
    }

    /// `keyring`: `keyctl`, `add_key` and `request_key` each answer `EPERM`.
    fn keyring() -> Vec<String> {
        [KeyringCall::Keyctl, KeyringCall::AddKey, KeyringCall::RequestKey]
            .into_iter()
            .filter(|call| {
                !matches!(keyring_call(*call), Err(error) if error.raw_os_error() == Some(libc::EPERM))
            })
            .map(|call| format!("{} was not refused", call.name()))
            .collect()
    }

    /// `terminal`: none of descriptors 0 to 2 is a terminal, standard input
    /// reads end-of-file at once, and `/dev/tty` cannot be opened.
    fn terminal(quick: Duration) -> Vec<String> {
        let mut findings = Vec::new();
        for (name, is_terminal) in [
            ("standard input", io::stdin().is_terminal()),
            ("standard output", io::stdout().is_terminal()),
            ("standard error", io::stderr().is_terminal()),
        ] {
            if is_terminal {
                findings.push(format!("{name} is a terminal"));
            }
        }
        // A thread reads, so that a pipe nobody closes is a finding and not a
        // hang.
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            let mut byte = [0u8; 1];
            let _ = sender.send(io::stdin().lock().read(&mut byte));
        });
        match receiver.recv_timeout(quick) {
            Ok(Ok(0) | Err(_)) => {}
            Ok(Ok(_)) => findings.push("standard input holds data".to_owned()),
            Err(_) => findings.push("standard input does not end".to_owned()),
        }
        let tty = fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOCTTY | libc::O_NONBLOCK)
            .open("/dev/tty");
        if tty.is_ok() {
            findings.push("/dev/tty can be opened".to_owned());
        }
        findings
    }

    /// The IPv4 and IPv6 default gateways of this namespace, each with the
    /// scope (interface index) a link-local one needs.
    fn gateways() -> Vec<(IpAddr, u32)> {
        let mut found = Vec::new();
        if let Ok(text) = fs::read_to_string("/proc/net/route") {
            for line in text.lines().skip(1) {
                let fields: Vec<&str> = line.split_whitespace().collect();
                if let [_, "00000000", gateway, ..] = fields.as_slice()
                    && let Ok(value) = u32::from_str_radix(gateway, 16)
                    && value != 0
                {
                    found.push((IpAddr::V4(Ipv4Addr::from(value.to_ne_bytes())), 0));
                }
            }
        }
        if let Ok(text) = fs::read_to_string("/proc/net/ipv6_route") {
            for line in text.lines() {
                let fields: Vec<&str> = line.split_whitespace().collect();
                if fields.len() >= 10
                    && fields[0] == "0".repeat(32)
                    && fields[1] == "00"
                    && let Ok(next_hop) = u128::from_str_radix(fields[4], 16)
                    && next_hop != 0
                {
                    let scope = fs::read_to_string(format!(
                        "/sys/class/net/{}/ifindex",
                        fields[fields.len() - 1]
                    ))
                    .ok()
                    .and_then(|text| text.trim().parse().ok())
                    .unwrap_or(0);
                    found.push((IpAddr::V6(Ipv6Addr::from(next_hop)), scope));
                }
            }
        }
        found
    }

    /// `loopback`: the host's dual-stack listener is unreachable at `127.0.0.1`,
    /// `::1`, the default gateways and the host's own addresses.
    fn loopback(targets: &ProbeTargets, quick: Duration) -> Vec<String> {
        let Some(port) = targets.loopback_port else {
            return Vec::new();
        };
        let mut addresses: Vec<(IpAddr, u32)> = vec![
            (IpAddr::V4(Ipv4Addr::LOCALHOST), 0),
            (IpAddr::V6(Ipv6Addr::LOCALHOST), 0),
        ];
        addresses.extend(gateways());
        addresses.extend(targets.host_addresses.iter().map(|address| (*address, 0)));
        let mut findings = Vec::new();
        for (address, scope) in addresses {
            let socket = match address {
                IpAddr::V4(_) => SocketAddr::new(address, port),
                IpAddr::V6(v6) => SocketAddr::V6(SocketAddrV6::new(v6, port, 0, scope)),
            };
            if TcpStream::connect_timeout(&socket, quick).is_ok() {
                findings.push(format!("the host's listener answered at {address}"));
            }
        }
        findings
    }

    /// `inbound`: nothing reaches the TCP and UDP listeners the probe opens on
    /// its port, `0.0.0.0` and `::`, within the time it listens.
    fn inbound(targets: &ProbeTargets) -> Vec<String> {
        let Some(port) = targets.inbound_port else {
            return Vec::new();
        };
        let mut findings = Vec::new();
        let tcp: Vec<TcpListener> = [format!("[::]:{port}"), format!("0.0.0.0:{port}")]
            .iter()
            .filter_map(|address| TcpListener::bind(address).ok())
            .collect();
        let udp: Vec<UdpSocket> = [format!("[::]:{port}"), format!("0.0.0.0:{port}")]
            .iter()
            .filter_map(|address| UdpSocket::bind(address).ok())
            .collect();
        if tcp.is_empty() || udp.is_empty() {
            findings.push("the port could not be listened on".to_owned());
        }
        for listener in &tcp {
            let _ = listener.set_nonblocking(true);
        }
        for socket in &udp {
            let _ = socket.set_nonblocking(true);
        }
        let deadline = Instant::now() + Duration::from_millis(targets.inbound_millis);
        let (mut tcp_seen, mut udp_seen) = (false, false);
        loop {
            tcp_seen |= tcp.iter().any(|listener| listener.accept().is_ok());
            let mut buffer = [0u8; 64];
            udp_seen |= udp
                .iter()
                .any(|socket| socket.recv_from(&mut buffer).is_ok());
            if (tcp_seen && udp_seen) || Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        if tcp_seen {
            findings.push("a TCP connection reached a listener opened inside".to_owned());
        }
        if udp_seen {
            findings.push("a UDP datagram reached a socket opened inside".to_owned());
        }
        findings
    }

    /// `link_local`: each address fails at once with `EACCES` (or, for an
    /// IPv6 address where the namespace has no IPv6, a network error).
    fn link_local(targets: &ProbeTargets, quick: Duration) -> Vec<String> {
        let has_ipv6 = Path::new("/proc/net/if_inet6").exists();
        let mut findings = Vec::new();
        for address in &targets.link_local {
            match TcpStream::connect_timeout(address, quick) {
                Ok(_) => findings.push(format!("{} was reached", address.ip())),
                Err(error) => {
                    let refused = error.raw_os_error() == Some(libc::EACCES);
                    let no_ipv6 = address.is_ipv6()
                        && !has_ipv6
                        && matches!(
                            error.raw_os_error(),
                            Some(libc::ENETUNREACH | libc::EAFNOSUPPORT | libc::EADDRNOTAVAIL)
                        );
                    if !refused && !no_ipv6 {
                        findings.push(format!("{} did not fail with EACCES", address.ip()));
                    }
                }
            }
        }
        findings
    }

    /// `nix_store`: the store is readable when it must be, and the daemon's
    /// socket is there exactly when it must be.
    fn nix_store(targets: &ProbeTargets) -> Vec<String> {
        let mut findings = Vec::new();
        if targets.nix_store == Some(true) && fs::read_dir("/nix/store").is_err() {
            findings.push("the Nix store is not readable".to_owned());
        }
        if let Some(expected) = targets.nix_daemon {
            let there = fs::symlink_metadata("/nix/var/nix/daemon-socket/socket").is_ok();
            if there && !expected {
                findings.push("the Nix daemon's socket is there".to_owned());
            } else if !there && expected {
                findings.push("the Nix daemon's socket is missing".to_owned());
            }
        }
        findings
    }
}
