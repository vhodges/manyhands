//! The sandbox: where its tools are found (K-1) and the builder of its
//! command lines (K-2 to K-4).
//!
//! Everything here is a function of its inputs. The tools are looked up by
//! name on a `PATH` value given to it, so that a test names its own
//! directories, and the builder makes the argument lists, environments and
//! seccomp program of the three shapes of sandbox without starting anything.
//! The only reads of the machine are [`resolv_target`]'s links and
//! [`masks`]' `lstat`s.
//!
//! The host (`host.rs`, Linux only) builds every sandbox through [`command`];
//! off Linux nothing calls this module outside tests.
#![cfg_attr(all(not(target_os = "linux"), not(test)), expect(dead_code))]

use std::ffi::{OsStr, OsString};
use std::fs;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::path::{Path, PathBuf};

/// The three programs a sandboxed worker needs, each as found on `PATH`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tools {
    /// Bubblewrap, which builds the sandbox.
    pub bwrap: PathBuf,
    /// `pasta`, which gives the sandbox its own network. On Nix it is a link
    /// to `passt` and must be called by the name `pasta`, so the path is kept
    /// as found.
    pub pasta: PathBuf,
    /// `ip`, from iproute2, which reads the host's addresses.
    pub ip: PathBuf,
}

/// The first tool [`Tools::find`] could not find, in the order `bwrap`,
/// `pasta`, `ip`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MissingTool {
    Bwrap,
    Pasta,
    Ip,
}

impl MissingTool {
    /// The program's name, as it is looked up.
    pub fn name(self) -> &'static str {
        match self {
            MissingTool::Bwrap => "bwrap",
            MissingTool::Pasta => "pasta",
            MissingTool::Ip => "ip",
        }
    }

    /// Where this tool is on `path`, as [`Tools::find`] finds it.
    #[cfg(target_os = "linux")]
    pub fn find_on(self, path: &OsStr) -> Option<PathBuf> {
        first_executable(path, self.name())
    }
}

impl Tools {
    /// Finds the three tools on `path`: for each name, in the order `bwrap`,
    /// `pasta`, `ip`, the first absolute entry holding an executable regular
    /// file of that name. Links are followed only to check that; the path is
    /// kept as found.
    pub fn find(path: &OsStr) -> Result<Tools, MissingTool> {
        let find = |missing: MissingTool| first_executable(path, missing.name()).ok_or(missing);
        Ok(Tools {
            bwrap: find(MissingTool::Bwrap)?,
            pasta: find(MissingTool::Pasta)?,
            ip: find(MissingTool::Ip)?,
        })
    }
}

/// The first absolute entry of `path` holding an executable regular file
/// called `name`. Relative and empty entries never count.
pub(super) fn first_executable(path: &OsStr, name: &str) -> Option<PathBuf> {
    std::env::split_paths(path)
        .filter(|directory| directory.is_absolute())
        .map(|directory| directory.join(name))
        .find(|candidate| is_executable_file(candidate))
}

/// Whether `path`, with links followed, is a regular file that someone may
/// execute.
pub(super) fn is_executable_file(path: &Path) -> bool {
    let Ok(metadata) = fs::metadata(path) else {
        return false;
    };
    #[cfg(unix)]
    let executable = {
        use std::os::unix::fs::PermissionsExt;
        metadata.permissions().mode() & 0o111 != 0
    };
    #[cfg(not(unix))]
    let executable = true;
    metadata.is_file() && executable
}

/// The folders the sandbox mounts read-only whatever `sandbox_paths` says
/// (K-2): the system's, the Nix store and profiles, and NixOS's current
/// system. Each is bound only when it exists. [`runnable_harnesses`] reads
/// the same list, so a program it accepts is one the sandbox shows.
///
/// [`runnable_harnesses`]: super::config::runnable_harnesses
pub(super) const MOUNTED: [&str; 10] = [
    "/usr",
    "/bin",
    "/sbin",
    "/lib",
    "/lib32",
    "/lib64",
    "/etc",
    "/nix/store",
    "/nix/var/nix/profiles",
    "/run/current-system",
];

/// The variables of the dispatcher's environment the sandbox passes when they
/// are set (K-3), in the order they are set. `PATH` is passed with the
/// sandbox's own folder first.
pub const PASSED_VARIABLES: [&str; 14] = [
    "PATH",
    "LANG",
    "LANGUAGE",
    "LC_ALL",
    "LC_CTYPE",
    "LC_MESSAGES",
    "TZ",
    "TZDIR",
    "LOCALE_ARCHIVE",
    "SSL_CERT_FILE",
    "NIX_SSL_CERT_FILE",
    "NIX_PATH",
    "USER",
    "LOGNAME",
];

/// The variables a probe checks are absent from the sandbox (K-3): the
/// operator's agent, session, desktop and token variables.
pub const ABSENT_VARIABLES: [&str; 10] = [
    "SSH_AUTH_SOCK",
    "MANYHANDS_FACTORY_DIR",
    "DBUS_SESSION_BUS_ADDRESS",
    "DISPLAY",
    "WAYLAND_DISPLAY",
    "XAUTHORITY",
    "GH_TOKEN",
    "GITHUB_TOKEN",
    "GIT_ASKPASS",
    "SSH_ASKPASS",
];

/// The variables the sandbox sets itself (K-3), besides the ones it passes
/// and `NIX_REMOTE`, which it sets when the daemon is mounted.
pub(super) const SET_VARIABLES: [&str; 10] = [
    "NIX_REMOTE",
    "HOME",
    "TMPDIR",
    "XDG_RUNTIME_DIR",
    "MANYHANDS_DATA_DIR",
    "CARGO_HOME",
    "CARGO_TARGET_DIR",
    "XDG_CACHE_HOME",
    "npm_config_cache",
    "NO_COLOR",
];

/// The variable that carries a test worker program's stage and arguments, as
/// one JSON array (R-11).
#[cfg(test)]
pub const TEST_WORKER_ARGS: &str = "MANYHANDS_TEST_WORKER_ARGS";

/// The folder the sandbox's own mounts are under: the worker program, the
/// harness home's sources and the login.
pub(super) const MOUNTS_IN_SANDBOX: &str = "/run/manyhands";
/// Where `prepare` finds the n-th `home_sources` entry, at `<this>/<n>`.
pub(super) const SOURCES_IN_SANDBOX: &str = "/run/manyhands/sources";
/// Where a login is mounted, as `<this>/<file name>`.
pub(super) const LOGIN_IN_SANDBOX: &str = "/run/manyhands/login";

/// The file in the control folder that carries a token to `launch` (R-32).
pub(super) const HAND_OVER: &str = "secret-harness";
/// What `--args` is given until `launch` replaces it with the descriptor of
/// the pipe: not a number, so that bubblewrap refuses it, never reads a
/// stream that is not the token's, and the harness does not start without it.
pub(super) const ARGS_PLACEHOLDER: &str = "ARGS";

/// The worker program inside every sandbox.
pub(super) const PROGRAM_IN_SANDBOX: &str = "/run/manyhands/bin/manyhands-cli";
/// The folder of it, which `PATH` names first.
const SANDBOX_BIN: &str = "/run/manyhands/bin";
/// `pack`'s empty home, a temporary folder of the sandbox's own `/run`.
const PACK_HOME: &str = "/run/manyhands/home";
/// The nameserver address pasta forwards to the host's resolver (R-10).
const DNS_FORWARD: &str = "198.18.0.53";
/// The harness folders of the work folder that are mounted, one by one.
pub(super) const HARNESS_FOLDERS: [&str; 5] = ["repo", "data", "home", "build", "cache"];
/// The names of credential files `sandbox_paths` entries are searched for
/// (R-26), each directly inside an entry and inside its `.cargo`.
const MASKED_NAMES: [&str; 7] = [
    "credentials",
    "credentials.toml",
    ".npmrc",
    ".pypirc",
    ".netrc",
    ".git-credentials",
    ".docker/config.json",
];

/// Which sandbox a command builds (design Part B).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    not(unix),
    expect(
        dead_code,
        reason = "only the Linux host and the Unix tests make some variants"
    )
)]
pub enum Shape {
    /// Makes the worker's clone and worktree: no network, the work folder
    /// writable.
    Prepare,
    /// Runs the harness: its own network, only the work folder's subfolders.
    Harness,
    /// Packs what the worker made: no network, the work folder read-only.
    Pack,
    /// Signs a harness in (`factory login`, Part E): the harness's isolation,
    /// seccomp program and network, no worker folders, an empty temporary home
    /// as `mounts.work` (bound read-write at its own path, and `HOME`), and
    /// the operator's terminal as its streams. Its inner command is the worker
    /// program's `login` stage.
    Login,
}

impl Shape {
    /// Whether the stage runs under pasta with the harness's network and the
    /// addresses `launch` prohibits: the harness and the login.
    pub fn networked(self) -> bool {
        matches!(self, Shape::Harness | Shape::Login)
    }

    /// The stage's name, which `launch` names its files after
    /// (`info-<stage>`, `launch-failed-<stage>`).
    pub fn stage(self) -> &'static str {
        match self {
            Shape::Prepare => "prepare",
            Shape::Harness => "harness",
            Shape::Pack => "pack",
            Shape::Login => "login",
        }
    }
}

/// A folder as the host has it and as the sandbox shows it. They are equal
/// for a real worker and differ for a check's scratch worker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mount {
    pub source: PathBuf,
    pub target: PathBuf,
}

/// The worker's three folders: `workers/<worker>`, `exchange/<worker>/in`
/// and `exchange/<worker>/out`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkerMounts {
    pub work: Mount,
    pub input: Mount,
    pub output: Mount,
}

/// An address range the harness's sandbox may not reach.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Blocked {
    pub address: IpAddr,
    pub prefix: u8,
}

impl Blocked {
    /// The address and prefix as `launch` is given them: `a.b.c.d/n`, the
    /// prefix cut to the family's width.
    pub fn text(&self) -> String {
        let width = if self.address.is_ipv4() { 32 } else { 128 };
        format!("{}/{}", self.address, self.prefix.min(width))
    }
}

/// The addresses every harness sandbox prohibits (K-4), before the host's
/// own: the link-local ranges and two metadata services.
pub fn always_blocked() -> [Blocked; 4] {
    [
        Blocked {
            address: IpAddr::V4(Ipv4Addr::new(169, 254, 0, 0)),
            prefix: 16,
        },
        Blocked {
            address: IpAddr::V6(Ipv6Addr::new(0xfe80, 0, 0, 0, 0, 0, 0, 0)),
            prefix: 10,
        },
        Blocked {
            address: IpAddr::V6(Ipv6Addr::new(0xfd00, 0x0ec2, 0, 0, 0, 0, 0, 0x0254)),
            prefix: 128,
        },
        Blocked {
            address: IpAddr::V4(Ipv4Addr::new(100, 100, 100, 200)),
            prefix: 32,
        },
    ]
}

/// How the worker program is told its stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StageSelector {
    /// The stage and its arguments follow the prefix on the command line.
    Arguments,
    /// The stage and its arguments are one JSON array in
    /// `MANYHANDS_TEST_WORKER_ARGS`, for a test binary that cannot take them
    /// as arguments (R-11).
    #[cfg(test)]
    Variable,
}

/// The program that runs the worker's stages: `manyhands-cli` in production,
/// the test binary under test.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkerProgram {
    /// The program, as the host has it.
    pub path: PathBuf,
    /// What follows the program on its command line before the stage.
    pub prefix: Vec<OsString>,
    pub selector: StageSelector,
    /// Variables the sandbox sets for it besides K-3's (tests only).
    pub extra: Vec<(OsString, OsString)>,
}

impl WorkerProgram {
    /// The production program: `manyhands-cli` at `path`, run as
    /// `--factory-worker <stage> ...`.
    pub fn production(path: PathBuf) -> Self {
        WorkerProgram {
            path,
            prefix: vec![OsString::from("--factory-worker")],
            selector: StageSelector::Arguments,
            extra: Vec::new(),
        }
    }

    /// What the program's command line and environment hold to run `words`
    /// (a stage and its arguments): the prefix and the words, or, for a test
    /// program, the prefix and one JSON variable.
    pub(super) fn invocation(
        &self,
        words: Vec<OsString>,
    ) -> (Vec<OsString>, Vec<(OsString, OsString)>) {
        match self.selector {
            StageSelector::Arguments => {
                let mut arguments = self.prefix.clone();
                arguments.extend(words);
                (arguments, Vec::new())
            }
            #[cfg(test)]
            StageSelector::Variable => {
                let words: Vec<String> = words
                    .iter()
                    .map(|word| word.to_string_lossy().into_owned())
                    .collect();
                let json = serde_json::to_string(&words).unwrap_or_default();
                (
                    self.prefix.clone(),
                    vec![(OsString::from(TEST_WORKER_ARGS), OsString::from(json))],
                )
            }
        }
    }
}

/// A credential file the sandbox covers with an empty one (decision 19).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mask(pub PathBuf);

/// Why [`masks`] refused: a credential name that is not a regular file. The
/// reason names no path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MaskRefusal {
    pub reason: &'static str,
}

/// Everything one sandbox is built from.
#[derive(Clone, Debug)]
pub struct SandboxSpec<'a> {
    pub shape: Shape,
    pub tools: &'a Tools,
    pub program: &'a WorkerProgram,
    pub mounts: &'a WorkerMounts,
    /// `exchange/<worker>` (or the scratch's): `launch`'s files, never
    /// mounted.
    pub control: &'a Path,
    /// The allowed `sandbox_paths`, canonical.
    pub read_only: &'a [PathBuf],
    /// The credential files inside them, computed before this spawn.
    pub masks: &'a [Mask],
    pub nix_daemon: bool,
    /// `Harness` and `Login`: where `/etc/resolv.conf` resolves to.
    pub resolv_target: Option<&'a Path>,
    /// `Harness` and `Login`: the host's addresses `launch` prohibits.
    pub blocked: &'a [Blocked],
    pub chdir: &'a Path,
    pub uid: u32,
    pub gid: u32,
    /// The dispatcher's environment; only K-3's names are used.
    pub passed: &'a [(OsString, OsString)],
    /// `Prepare`: the harness home's sources, the n-th bound read-only at
    /// `/run/manyhands/sources/<n>` when it exists (R-27), in the order of the
    /// run's home plan.
    pub sources: &'a [PathBuf],
    /// The login a stage is given beside the worker's folders.
    pub login: Option<LoginMount>,
    /// `Harness`: the profile's own variables, set after the sandbox's as
    /// `--setenv` pairs (R-6).
    pub profile: &'a [(OsString, OsString)],
}

/// A login as a sandbox mounts it, at `/run/manyhands/login`.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(
    not(unix),
    expect(
        dead_code,
        reason = "only the Linux host and the Unix tests make some variants"
    )
)]
pub enum LoginMount {
    /// `Prepare`: an imported login's kept file, read-only, at
    /// `/run/manyhands/login/<its file name>` (K-5).
    File(PathBuf),
    /// `Harness`: a shared login's kept folder, read-write, at
    /// `/run/manyhands/login` (R-2).
    Folder(PathBuf),
    /// `Harness`: a token login. Nothing is mounted: the token reaches the
    /// harness as this variable, through `launch` and bubblewrap's
    /// `--args` pipe (R-5), from the file [`HAND_OVER`] in the control
    /// folder.
    Variable(String),
}

/// A process to start: the program, its arguments and its whole environment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SandboxCommand {
    pub program: PathBuf,
    pub args: Vec<OsString>,
    pub env: Vec<(OsString, OsString)>,
}

/// Which architecture [`seccomp_program`] builds for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arch {
    X86_64,
    Aarch64,
}

impl std::fmt::Display for MaskRefusal {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.reason)
    }
}

impl std::error::Error for MaskRefusal {}

/// The command that starts the sandbox of `spec`; `inner` is what runs in it:
/// the harness's expanded command, or a worker stage's arguments (empty for
/// `prepare` and `pack`, which read `in/request`).
///
/// Every sandbox is started through the worker program's `launch` stage:
/// `launch <stage> <control> [<ip> <address>/<prefix> ...] -- <bwrap> <arguments>`
/// (a harness's `launch` is given `ip` and then the prohibited addresses).
/// A harness's is started inside pasta. The environment is K-3's passed
/// variables only (and, for a test program, the variable that carries its
/// words); the sandbox's own environment is the `--setenv` list.
pub fn command(spec: &SandboxSpec, inner: &[OsString]) -> SandboxCommand {
    let stage = spec.shape.stage();
    let inner_command = inner_command(spec, inner);
    let bwrap = bwrap_arguments(spec, inner_command);

    let mut words: Vec<OsString> = vec!["launch".into(), stage.into(), spec.control.into()];
    if let (Shape::Harness, Some(LoginMount::Variable(name))) = (spec.shape, &spec.login) {
        words.extend(["--secret".into(), name.into()]);
        words.push(spec.control.join(HAND_OVER).into_os_string());
    }
    if spec.shape.networked() {
        // `launch` runs `ip` itself, so it is given the program as found.
        words.push(spec.tools.ip.clone().into());
        words.extend(blocked_texts(spec.blocked).into_iter().map(OsString::from));
    }
    words.push("--".into());
    words.push(spec.tools.bwrap.clone().into());
    words.extend(bwrap);

    let (arguments, variables) = spec.program.invocation(words);
    let mut env = passed_environment(spec.passed, false);
    env.extend(variables);
    let (program, args) = match spec.shape {
        Shape::Harness | Shape::Login => {
            let mut args: Vec<OsString> = [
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
                "--no-map-gw",
                "--dns-forward",
                DNS_FORWARD,
                "--",
            ]
            .map(OsString::from)
            .to_vec();
            args.push(spec.program.path.clone().into());
            args.extend(arguments);
            (spec.tools.pasta.clone(), args)
        }
        Shape::Prepare | Shape::Pack => (spec.program.path.clone(), arguments),
    };
    SandboxCommand { program, args, env }
}

/// What runs inside the sandbox, after `--`, and the variables it needs: the
/// harness's command as given, or the worker program running the shape's
/// stage with `inner` as its arguments.
fn inner_command(
    spec: &SandboxSpec,
    inner: &[OsString],
) -> (Vec<OsString>, Vec<(OsString, OsString)>) {
    match spec.shape {
        Shape::Harness => (inner.to_vec(), Vec::new()),
        Shape::Prepare | Shape::Pack | Shape::Login => {
            let mut words: Vec<OsString> = vec![spec.shape.stage().into()];
            words.extend_from_slice(inner);
            let (arguments, variables) = spec.program.invocation(words);
            let mut command: Vec<OsString> = vec![PROGRAM_IN_SANDBOX.into()];
            command.extend(arguments);
            (command, variables)
        }
    }
}

/// The prohibited addresses as `launch` takes them: the fixed ones, then the
/// host's, each once.
fn blocked_texts(host: &[Blocked]) -> Vec<String> {
    let mut texts: Vec<String> = Vec::new();
    for blocked in always_blocked().iter().chain(host) {
        let text = blocked.text();
        if !texts.contains(&text) {
            texts.push(text);
        }
    }
    texts
}

/// `PATH` as the sandbox gets it: the absolute entries, with the sandbox's own
/// folder first when `sandbox_first`. `None` when nothing is left to pass
/// (outside, an empty `PATH` would search the working directory).
fn search_path(value: &OsStr, sandbox_first: bool) -> Option<OsString> {
    let mut entries: Vec<PathBuf> = std::env::split_paths(value)
        .filter(|entry| entry.is_absolute())
        .collect();
    if sandbox_first {
        entries.insert(0, PathBuf::from(SANDBOX_BIN));
    }
    if entries.is_empty() {
        return None;
    }
    std::env::join_paths(entries)
        .ok()
        .or_else(|| sandbox_first.then(|| OsString::from(SANDBOX_BIN)))
}

/// K-3's passed variables, in its order, the first of a name counting: the
/// names of [`PASSED_VARIABLES`] that `host` holds, `PATH` made as
/// [`search_path`] says.
fn passed_environment(
    host: &[(OsString, OsString)],
    sandbox_first: bool,
) -> Vec<(OsString, OsString)> {
    PASSED_VARIABLES
        .iter()
        .filter_map(|name| {
            let (_, value) = host.iter().find(|(held, _)| held == name)?;
            let value = if *name == "PATH" {
                search_path(value, sandbox_first)?
            } else {
                value.clone()
            };
            Some((OsString::from(name), value))
        })
        .collect()
}

/// The sandbox's own environment (K-3): what is passed, `NIX_REMOTE` when the
/// daemon is mounted, what the host sets, and a test program's extras.
fn sandbox_environment(
    spec: &SandboxSpec,
    inner_variables: Vec<(OsString, OsString)>,
) -> Vec<(OsString, OsString)> {
    let work = &spec.mounts.work.target;
    let under = |folder: &str| -> OsString { work.join(folder).into_os_string() };
    let mut variables = passed_environment(spec.passed, true);
    if spec.nix_daemon {
        variables.push(("NIX_REMOTE".into(), "daemon".into()));
    }
    if spec.shape == Shape::Login {
        // The sign-in's own environment: its temporary home (`mounts.work`),
        // the terminal's kind when the operator's has one, and none of the
        // work folder's variables.
        if let Some((_, term)) = spec.passed.iter().find(|(name, _)| name == "TERM") {
            variables.push(("TERM".into(), term.clone()));
        }
        variables.extend([
            ("HOME".into(), work.clone().into_os_string()),
            ("TMPDIR".into(), "/tmp".into()),
            (
                "XDG_RUNTIME_DIR".into(),
                format!("/run/user/{}", spec.uid).into(),
            ),
        ]);
        variables.extend(spec.program.extra.iter().cloned());
        variables.extend(inner_variables);
        return variables;
    }
    let home = if spec.shape == Shape::Pack {
        OsString::from(PACK_HOME)
    } else {
        under("home")
    };
    variables.extend([
        ("HOME".into(), home),
        ("TMPDIR".into(), "/tmp".into()),
        (
            "XDG_RUNTIME_DIR".into(),
            format!("/run/user/{}", spec.uid).into(),
        ),
        ("MANYHANDS_DATA_DIR".into(), under("data")),
        ("CARGO_HOME".into(), under("cache/cargo")),
        ("CARGO_TARGET_DIR".into(), under("build/cargo")),
        ("XDG_CACHE_HOME".into(), under("cache/xdg")),
        ("npm_config_cache".into(), under("cache/npm")),
        ("NO_COLOR".into(), "1".into()),
    ]);
    variables.extend(spec.program.extra.iter().cloned());
    variables.extend(inner_variables);
    variables
}

/// A growing list of arguments.
struct Arguments(Vec<OsString>);

impl Arguments {
    fn push(&mut self, argument: impl AsRef<OsStr>) -> &mut Self {
        self.0.push(argument.as_ref().to_owned());
        self
    }

    /// `flag source target`.
    fn bind(
        &mut self,
        flag: &str,
        source: impl AsRef<OsStr>,
        target: impl AsRef<OsStr>,
    ) -> &mut Self {
        self.push(flag).push(source).push(target)
    }
}

/// bubblewrap's arguments, in the order of design Part B (see there for why
/// each is where it is).
fn bwrap_arguments(
    spec: &SandboxSpec,
    (inner, inner_variables): (Vec<OsString>, Vec<(OsString, OsString)>),
) -> Vec<OsString> {
    let mut args = Arguments(Vec::new());
    // 1. The isolation.
    for flag in ["--die-with-parent", "--new-session", "--unshare-user"] {
        args.push(flag);
    }
    args.push("--uid").push(spec.uid.to_string());
    args.push("--gid").push(spec.gid.to_string());
    for flag in [
        "--cap-drop",
        "ALL",
        "--unshare-pid",
        "--unshare-ipc",
        "--unshare-uts",
        "--unshare-cgroup-try",
    ] {
        args.push(flag);
    }
    if !spec.shape.networked() {
        args.push("--unshare-net");
    }
    for flag in ["--seccomp", "3", "--info-fd", "4"] {
        args.push(flag);
    }
    // 2. The environment.
    args.push("--clearenv");
    // A token's variable comes from `launch`, through a pipe, so that it is
    // on no command line: placed right after `--clearenv`, before any
    // `--setenv`, so that `launch` finds it first whatever a variable's value
    // holds (R-33).
    if spec.shape == Shape::Harness && matches!(spec.login, Some(LoginMount::Variable(_))) {
        args.push("--args").push(ARGS_PLACEHOLDER);
    }
    for (name, value) in sandbox_environment(spec, inner_variables) {
        args.bind("--setenv", name, value);
    }
    if spec.shape == Shape::Harness {
        for (name, value) in spec.profile {
            args.bind("--setenv", name, value);
        }
    }
    // 3. The system, the runtime folders, the program, the allowed folders
    // and their masks. A folder under /run is bound after the tmpfs on it.
    for folder in MOUNTED.iter().filter(|folder| !folder.starts_with("/run")) {
        args.bind("--ro-bind-try", folder, folder);
    }
    if spec.nix_daemon {
        let socket = super::config::NIX_DAEMON_DIRECTORY;
        args.bind("--ro-bind", socket, socket);
    }
    args.push("--proc").push("/proc");
    args.push("--dev").push("/dev");
    args.push("--tmpfs").push("/tmp");
    args.push("--tmpfs").push("/run");
    for folder in MOUNTED.iter().filter(|folder| folder.starts_with("/run")) {
        args.bind("--ro-bind-try", folder, folder);
    }
    args.push("--perms").push("0700");
    args.push("--dir").push(format!("/run/user/{}", spec.uid));
    args.bind("--ro-bind", &spec.program.path, PROGRAM_IN_SANDBOX);
    for path in spec.read_only {
        args.bind("--ro-bind", path, path);
    }
    for Mask(file) in spec.masks {
        args.bind("--ro-bind", "/dev/null", file);
    }
    // 4. The worker's folders, by shape.
    let mounts = spec.mounts;
    match spec.shape {
        Shape::Prepare => {
            args.bind("--bind", &mounts.work.source, &mounts.work.target);
            args.bind("--ro-bind", &mounts.input.source, &mounts.input.target);
            args.bind("--bind", &mounts.output.source, &mounts.output.target);
            for (number, source) in spec.sources.iter().enumerate() {
                args.bind(
                    "--ro-bind-try",
                    source,
                    format!("{SOURCES_IN_SANDBOX}/{number}"),
                );
            }
            if let Some(LoginMount::File(file)) = &spec.login
                && let Some(name) = file.file_name()
            {
                args.bind("--ro-bind", file, Path::new(LOGIN_IN_SANDBOX).join(name));
            }
        }
        Shape::Harness => {
            for folder in HARNESS_FOLDERS {
                args.bind(
                    "--bind",
                    mounts.work.source.join(folder),
                    mounts.work.target.join(folder),
                );
            }
            if let Some(LoginMount::Folder(folder)) = &spec.login {
                args.bind("--bind", folder, LOGIN_IN_SANDBOX);
            }
            if let Some(target) = spec.resolv_target {
                args.bind("--ro-bind", spec.control.join("resolv.conf"), target);
            }
        }
        Shape::Login => {
            // The temporary home is the only folder bound writable, at its
            // own path; the worker's three folders are not mounted at all.
            args.bind("--bind", &mounts.work.source, &mounts.work.target);
            if let Some(target) = spec.resolv_target {
                args.bind("--ro-bind", spec.control.join("resolv.conf"), target);
            }
        }
        Shape::Pack => {
            args.bind("--ro-bind", &mounts.work.source, &mounts.work.target);
            args.bind("--ro-bind", &mounts.input.source, &mounts.input.target);
            args.bind("--bind", &mounts.output.source, &mounts.output.target);
            args.push("--tmpfs").push(PACK_HOME);
        }
    }
    // 5 and 6. The working directory and what runs.
    args.push("--chdir").push(spec.chdir);
    args.push("--");
    args.0.extend(inner);
    args.0
}

/// The seccomp program for `arch` (decision 18), as the bytes the kernel
/// reads: classic BPF `sock_filter` entries (`code: u16, jt: u8, jf: u8,
/// k: u32`) in native byte order. It answers `EPERM` for `keyctl`, `add_key`
/// and `request_key`, for the x32 system-call range on x86_64 and for every
/// system call of another architecture, and allows every other call. On
/// `struct seccomp_data` the call's number is at offset 0 and its
/// architecture at offset 4.
pub fn seccomp_program(arch: Arch) -> Vec<u8> {
    const LOAD_WORD: u16 = 0x20; // BPF_LD | BPF_W | BPF_ABS
    const JUMP_EQUAL: u16 = 0x15; // BPF_JMP | BPF_JEQ | BPF_K
    const JUMP_AT_LEAST: u16 = 0x35; // BPF_JMP | BPF_JGE | BPF_K
    const RETURN: u16 = 0x06; // BPF_RET | BPF_K
    const NUMBER_AT: u32 = 0;
    const ARCHITECTURE_AT: u32 = 4;
    let (audit, refused, x32): (u32, [u32; 3], bool) = match arch {
        // keyctl, add_key, request_key
        Arch::X86_64 => (AUDIT_ARCH_X86_64, [250, 248, 249], true),
        Arch::Aarch64 => (AUDIT_ARCH_AARCH64, [219, 217, 218], false),
    };
    // Instruction 0 loads the architecture, 1 compares it, 2 loads the call's
    // number, then the optional x32 test, one test per refused call, the
    // allowing return and, last, the refusing one every refusal jumps to.
    let count = 3 + usize::from(x32) + refused.len() + 2;
    let refuse_at = count - 1;
    let forward = |at: usize| -> u8 { u8::try_from(refuse_at - (at + 1)).unwrap_or(u8::MAX) };
    let mut instructions: Vec<(u16, u8, u8, u32)> = vec![
        (LOAD_WORD, 0, 0, ARCHITECTURE_AT),
        (JUMP_EQUAL, 0, forward(1), audit),
        (LOAD_WORD, 0, 0, NUMBER_AT),
    ];
    if x32 {
        instructions.push((JUMP_AT_LEAST, forward(3), 0, X32_SYSCALL_BIT));
    }
    for number in refused {
        let at = instructions.len();
        instructions.push((JUMP_EQUAL, forward(at), 0, number));
    }
    instructions.push((RETURN, 0, 0, SECCOMP_RET_ALLOW));
    instructions.push((RETURN, 0, 0, SECCOMP_RET_ERRNO | EPERM));
    debug_assert_eq!(instructions.len(), count);
    instructions
        .into_iter()
        .flat_map(|(code, jt, jf, k)| {
            let mut bytes = [0u8; 8];
            bytes[0..2].copy_from_slice(&code.to_ne_bytes());
            bytes[2] = jt;
            bytes[3] = jf;
            bytes[4..8].copy_from_slice(&k.to_ne_bytes());
            bytes
        })
        .collect()
}

/// `AUDIT_ARCH_X86_64` of `<linux/audit.h>`.
pub const AUDIT_ARCH_X86_64: u32 = 0xC000_003E;
/// `AUDIT_ARCH_AARCH64`.
pub const AUDIT_ARCH_AARCH64: u32 = 0xC000_00B7;
/// `__X32_SYSCALL_BIT`: a call number with it set is an x32 call.
pub const X32_SYSCALL_BIT: u32 = 0x4000_0000;
/// `SECCOMP_RET_ALLOW`.
pub const SECCOMP_RET_ALLOW: u32 = 0x7FFF_0000;
/// `SECCOMP_RET_ERRNO`: the low sixteen bits are the error.
pub const SECCOMP_RET_ERRNO: u32 = 0x0005_0000;
/// `EPERM`.
pub const EPERM: u32 = 1;

/// Where the sandbox's `/etc/resolv.conf` is really bound (F-15 3): bubblewrap
/// cannot mount on a link, so the host's `resolv.conf` is bound at the target
/// the link leads to. Links are followed only inside the folders the sandbox
/// mounts from the host; a path that leaves them (systemd's, under `/run`) is
/// as far as the sandbox sees it, since its own `/run` is empty. A loop leaves
/// the path as given.
pub fn resolv_target(etc_resolv: &Path) -> PathBuf {
    resolve_through(etc_resolv, &|path| {
        MOUNTED.iter().any(|folder| path.starts_with(folder))
    })
}

/// `path` with every link whose own path `mounted` accepts followed, and `.`
/// and `..` removed. A part that does not exist is kept as written.
pub(super) fn resolve_through(path: &Path, mounted: &dyn Fn(&Path) -> bool) -> PathBuf {
    use std::collections::VecDeque;
    /// The most links followed before the path is taken for a loop.
    const LIMIT: usize = 40;
    if !path.is_absolute() {
        return path.to_owned();
    }
    let mut pending: VecDeque<OsString> = plain_parts(path).into();
    let mut resolved = PathBuf::from(std::path::MAIN_SEPARATOR_STR);
    let mut followed = 0;
    while let Some(part) = pending.pop_front() {
        if part == "." {
            continue;
        }
        if part == ".." {
            resolved.pop();
            continue;
        }
        let candidate = resolved.join(&part);
        if mounted(&candidate)
            && let Ok(target) = fs::read_link(&candidate)
        {
            followed += 1;
            if followed > LIMIT {
                return path.to_owned();
            }
            if target.is_absolute() {
                resolved = PathBuf::from(std::path::MAIN_SEPARATOR_STR);
            }
            for part in plain_parts(&target).into_iter().rev() {
                pending.push_front(part);
            }
            continue;
        }
        resolved = candidate;
    }
    resolved
}

/// The parts of `path` after its root, `.` and `..` among them.
fn plain_parts(path: &Path) -> Vec<OsString> {
    use std::path::Component;
    path.components()
        .filter(|part| !matches!(part, Component::RootDir | Component::Prefix(_)))
        .map(|part| part.as_os_str().to_owned())
        .collect()
}

/// The credential files to cover inside `entries` (R-26): each name of
/// [`MASKED_NAMES`] looked for, with no walk, directly inside each entry and
/// inside its `.cargo` folder. A name that exists as anything but a regular
/// file (a link, a folder, a socket), a `.cargo` or `.docker` that is a link,
/// or a name that cannot be inspected refuses, whatever else is found: a spawn
/// never starts on a credential it cannot cover. A missing entry or name is
/// nothing to cover. The masks are listed in the order found, each once.
pub fn masks(entries: &[PathBuf]) -> Result<Vec<Mask>, MaskRefusal> {
    let mut found: Vec<Mask> = Vec::new();
    for entry in entries {
        if !fs::metadata(entry).is_ok_and(|metadata| metadata.is_dir()) {
            continue;
        }
        for folder in [entry.clone(), entry.join(".cargo")] {
            if !is_folder_here(&folder, folder != *entry)? {
                continue;
            }
            for name in MASKED_NAMES {
                let file = match name.split_once('/') {
                    Some((inner_folder, file_name)) => {
                        let inner = folder.join(inner_folder);
                        if !is_folder_here(&inner, true)? {
                            continue;
                        }
                        inner.join(file_name)
                    }
                    None => folder.join(name),
                };
                if is_regular_file_here(&file)? && !found.iter().any(|Mask(known)| *known == file) {
                    found.push(Mask(file));
                }
            }
        }
    }
    Ok(found)
}

/// Whether `folder` exists as a real folder. A link is a refusal when
/// `check_link` (the entry itself may be one); a file or nothing is no folder.
fn is_folder_here(folder: &Path, check_link: bool) -> Result<bool, MaskRefusal> {
    if !check_link {
        return Ok(true);
    }
    match fs::symlink_metadata(folder) {
        Ok(metadata) if metadata.file_type().is_symlink() => Err(MaskRefusal {
            reason: "a folder that holds credentials is a link",
        }),
        Ok(metadata) => Ok(metadata.is_dir()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(_) => Err(MaskRefusal {
            reason: "a folder that holds credentials could not be inspected",
        }),
    }
}

/// Whether `file` exists, and then that it is a regular file.
fn is_regular_file_here(file: &Path) -> Result<bool, MaskRefusal> {
    match fs::symlink_metadata(file) {
        Ok(metadata) if metadata.is_file() => Ok(true),
        Ok(metadata) if metadata.file_type().is_symlink() => Err(MaskRefusal {
            reason: "a credential file name is a link",
        }),
        Ok(_) => Err(MaskRefusal {
            reason: "a credential file name is not a regular file",
        }),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(_) => Err(MaskRefusal {
            reason: "a credential file could not be inspected",
        }),
    }
}
