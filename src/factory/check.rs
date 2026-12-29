//! `factory check` (K-13, K-1, design Part G): starts a scratch worker's
//! sandboxes on this machine and reports, check by check, whether the sandbox
//! hides the host and whether the Nix daemon is trusted.
//!
//! The checks run in a fixed order: the three tools, `nix_daemon`,
//! `sandbox_paths`, `sandbox`, `network`, and then one `probe` run in the
//! harness's sandbox shape around the scratch worker, whose eleven probes each
//! give a check. A check is `Skipped` when one it needs did not pass. Every
//! reason is plain words or a count: no path, no `Debug` text, no line of a
//! tool's own output (K-13).
//!
//! The scratch worker is a temporary folder of the system's, mounted at the
//! targets a worker named `.check` has under the factory directory; nothing
//! is created under the factory directory, and the folder goes away with the
//! check. The check opens its own bait on the host (a dual-stack listener, an
//! abstract socket) before the probe's sandbox starts, and tries the probe's
//! ports from outside while it runs.
//!
//! Waiting goes through the sleeper and the clock the caller gives; the check
//! as a whole is bounded by [`CheckInput::limit`].

use std::{
    collections::BTreeSet,
    ffi::{OsStr, OsString},
    path::{Path, PathBuf},
    time::Duration,
};

use time::OffsetDateTime;

use super::{
    FactoryConfig, FactoryStore, PauseReason, Serving, SkipReason,
    config::HarnessSpec,
    sandbox::{Tools, WorkerProgram},
    stage::PROBES,
    survey_at,
};
use crate::repository::{Clock, KeyReadiness, RepositoryService};
use crate::results::ResultCode;

/// Where the Nix daemon listens.
pub const NIX_DAEMON_SOCKET: &str = "/nix/var/nix/daemon-socket/socket";

/// The names of the checks before the probes, in order.
const LEADING: [&str; 7] = [
    "bwrap",
    "pasta",
    "ip",
    "nix_daemon",
    "sandbox_paths",
    "sandbox",
    "network",
];

/// What the Nix daemon says about the operator (U-5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NixTrust {
    /// There is no daemon socket, or `nix_daemon` is false and nothing was
    /// asked.
    NoDaemon,
    /// The daemon says the operator is not trusted.
    Untrusted,
    /// The daemon says the operator is trusted.
    Trusted,
    /// Anything else: `nix` not found, too slow, failing, or an answer
    /// without a boolean `trusted`.
    Unknown,
}

/// How one check came out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckState {
    Ok,
    Failed,
    /// A tool was not found.
    Missing,
    /// A check it needs did not pass.
    Skipped,
}

impl CheckState {
    /// Every state, in the order the schema lists them.
    pub const ALL: [CheckState; 4] = [
        CheckState::Ok,
        CheckState::Failed,
        CheckState::Missing,
        CheckState::Skipped,
    ];

    /// The word the data and the human output use.
    pub fn as_str(self) -> &'static str {
        match self {
            CheckState::Ok => "ok",
            CheckState::Failed => "failed",
            CheckState::Missing => "missing",
            CheckState::Skipped => "skipped",
        }
    }
}

/// One check: its name, how it came out and why, in plain words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Check {
    pub name: &'static str,
    pub state: CheckState,
    pub reason: String,
}

/// Every check, in order, and whether all of them are `Ok`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckReport {
    pub ready: bool,
    pub checks: Vec<Check>,
}

impl CheckReport {
    pub(super) fn new(checks: Vec<Check>) -> CheckReport {
        CheckReport {
            ready: checks.iter().all(|check| check.state == CheckState::Ok),
            checks,
        }
    }

    /// The first check that is not `Ok`, which `factory run` names when it
    /// refuses.
    pub fn first_problem(&self) -> Option<&Check> {
        self.checks
            .iter()
            .find(|check| check.state != CheckState::Ok)
    }
}

/// One harness check, after the sandbox's own (K-8): `harness:<name>` or
/// `login:<name>`, how it came out and why, in plain words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HarnessCheck {
    pub name: String,
    pub state: CheckState,
    pub reason: String,
}

/// What the harness checks are given: the sandbox's own input (the factory
/// directory with its `logins`, `PATH`, the allowed `sandbox_paths`, the home)
/// and the harnesses of `factory.toml`, the built-ins first.
#[derive(Clone, Debug)]
pub struct HarnessCheckInput {
    pub sandbox: CheckInput,
    pub harnesses: Vec<HarnessSpec>,
}

/// Whether `<program> --version` of a harness runs in a scratch harness
/// sandbox (R-23); tests give their own. Only Linux runs the harness checks.
#[cfg(target_os = "linux")]
pub trait HarnessProbe {
    /// `true` when the harness's program exits 0 within the time allowed.
    fn version(&mut self, harness: &HarnessSpec) -> bool;
}

/// Whether some harness has every one of its checks `Ok` (R-13): the checks
/// of one harness share the name after the colon.
pub fn a_harness_is_usable(checks: &[HarnessCheck]) -> bool {
    checks.iter().any(|check| {
        let harness = check.name.split_once(':').map(|(_, name)| name);
        checks
            .iter()
            .filter(|other| other.name.split_once(':').map(|(_, name)| name) == harness)
            .all(|other| other.state == CheckState::Ok)
    })
}

/// The harness checks on this machine: `<program> --version` is run in a
/// scratch harness sandbox, through `sleep` and `clock`. Off Linux there are
/// none.
pub fn machine_harness_checks(
    input: &HarnessCheckInput,
    sandbox_passed: bool,
    sleep: &mut dyn FnMut(Duration),
    clock: &dyn Clock,
) -> Vec<HarnessCheck> {
    #[cfg(target_os = "linux")]
    {
        let mut probe = linux::SandboxProbe::new(&input.sandbox, sleep, clock);
        linux::harness_checks(input, sandbox_passed, &mut probe, clock)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (input, sandbox_passed, sleep, clock);
        Vec::new()
    }
}

/// `checks` and a `Skipped` check for every name of the full list that
/// follows them.
fn skipped_after(mut checks: Vec<Check>) -> CheckReport {
    let names: Vec<&'static str> = LEADING.iter().chain(PROBES.iter()).copied().collect();
    for name in names.into_iter().skip(checks.len()) {
        checks.push(Check {
            name,
            state: CheckState::Skipped,
            reason: "a check it needs did not pass".to_owned(),
        });
    }
    CheckReport::new(checks)
}

/// What the check is given about this machine and the configuration.
#[derive(Clone, Debug)]
pub struct CheckInput {
    /// The factory directory: the scratch worker's targets are under it.
    pub directory: PathBuf,
    /// The dispatcher's `PATH`, where the tools are looked for.
    pub path: OsString,
    /// The program that runs the worker's stages inside the sandbox.
    pub program: WorkerProgram,
    /// `factory.toml`'s `nix_daemon`.
    pub nix_daemon: bool,
    /// What [`nix_trust`] answered.
    pub nix: NixTrust,
    /// The `sandbox_paths` as `factory.toml` wrote them.
    pub sandbox_paths: Vec<PathBuf>,
    /// What `refuse_sandbox_paths` allowed of them; `None` when it refused
    /// one.
    pub allowed: Option<Vec<PathBuf>>,
    /// The operator's home folder.
    pub home: PathBuf,
    /// The operator's Manyhands data directory.
    pub data_directory: Option<PathBuf>,
    /// The dispatcher's environment.
    pub passed: Vec<(OsString, OsString)>,
    /// The most the whole check may take.
    pub limit: Duration,
    /// How long the probe listens for the host's tries (`inbound`), in
    /// milliseconds: [`INBOUND_MILLIS`] in production, and less in a test that
    /// need not wait for a hazard that is already there.
    pub inbound_millis: u64,
}

/// How long the probe listens for the host's tries in a production check.
pub const INBOUND_MILLIS: u64 = 6000;

/// What `nix store info --json` printed, as a trust: a boolean `trusted` is
/// the answer, anything else is `Unknown`.
pub fn parse_nix_trust(output: &[u8]) -> NixTrust {
    match serde_json::from_slice::<serde_json::Value>(output)
        .ok()
        .and_then(|value| value.get("trusted")?.as_bool())
    {
        Some(true) => NixTrust::Trusted,
        Some(false) => NixTrust::Untrusted,
        None => NixTrust::Unknown,
    }
}

/// Whether all three tools, `bwrap`, `pasta` and `ip`, are on `path`: the
/// caller asks the Nix daemon only when the checks that follow will run.
pub fn tools_found(path: &OsStr) -> bool {
    Tools::find(path).is_ok()
}

/// Runs every check. `sleep` and `clock` are how the check waits for the
/// sandboxes it starts and bounds itself by [`CheckInput::limit`]. Off Linux
/// there is no sandbox: every check is `Skipped`.
pub fn check(
    input: &CheckInput,
    sleep: &mut dyn FnMut(Duration),
    clock: &dyn Clock,
) -> CheckReport {
    #[cfg(target_os = "linux")]
    {
        linux::check(input, sleep, clock)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (input, sleep, clock);
        skipped_after(Vec::new())
    }
}

/// Asks the Nix daemon whether the operator is trusted: only when
/// `nix_daemon` is true and `socket` exists, `nix` (found on `path`) runs
/// `nix --extra-experimental-features nix-command store info --store daemon
/// --json` with a limit of 10 seconds, and its `trusted` is read. With
/// `nix_daemon` false it asks nothing. Off Linux it asks nothing and answers
/// `NoDaemon`.
pub fn nix_trust(
    nix_daemon: bool,
    socket: &Path,
    path: &OsStr,
    sleep: &mut dyn FnMut(Duration),
    clock: &dyn Clock,
) -> NixTrust {
    #[cfg(target_os = "linux")]
    {
        linux::nix_trust(nix_daemon, socket, path, sleep, clock)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (nix_daemon, socket, path, sleep, clock);
        NixTrust::NoDaemon
    }
}

// -- the key and definitions rows (K-3 to K-6) -----------------------------------

/// Where the publication host of a repository of `factory.toml` stands in the
/// factory's own data directory. The variants are ordered from the best to the
/// worst, so that a repository with several hosts takes the worst.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum HostState {
    /// Every host of its publication remote has a pin.
    Pinned,
    /// The registry's reapproval marker is set (a replaced registry sets it
    /// for every pin): the approvals were reset.
    Reapproval,
    /// A host has no pin.
    Unpinned,
    /// The remote's hosts or a pin could not be read: no publication remote,
    /// an endpoint that is not SSH, a configuration or pin that cannot be read.
    Unknown,
}

/// What `key` and `definitions:<name>` read from the factory's own data, once
/// the factory is set up (K-5). Gathered with I/O by [`gather_setup_facts`];
/// [`setup_checks`] turns it into rows without any.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetupFacts {
    /// The selected key's readiness, or `Err` when the registry cannot be read.
    pub key: Result<KeyReadiness, ()>,
    /// By `factory.toml` repository name, in its order, for each one the survey
    /// does not skip.
    pub hosts: Vec<(String, HostState)>,
    /// What the survey says the factory serves, skips and pauses, as `factory
    /// status` gets it; `Err` when the survey cannot be read.
    pub serving: Result<Serving, ()>,
}

/// One of the key and definitions rows: `key` or `definitions:<name>`, how it
/// came out and why, in plain words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetupCheck {
    pub name: String,
    pub state: CheckState,
    pub reason: String,
}

const NOT_SET_UP: &str = "the factory is not set up: run factory setup";
const UNREADABLE: &str = "the factory's records could not be read";

/// Reads the facts of the key and definitions rows from the factory's own
/// `service`, `store` and `directory`, as `factory status` reads them (R-6):
/// a survey at `now` with the runnable `harnesses`, which takes no lock and
/// fetches nothing, then the key's readiness and the host pins of each
/// repository the survey does not skip. Nothing connects, nothing asks the
/// agent about a key that has no passphrase, and no record is written.
pub fn gather_setup_facts(
    service: &RepositoryService,
    store: &FactoryStore,
    config: &FactoryConfig,
    directory: &Path,
    now: OffsetDateTime,
    harnesses: Option<&BTreeSet<String>>,
) -> SetupFacts {
    let key = service.selected_key_readiness().map_err(|_| ());
    let (hosts, serving) = match survey_at(service, store, config, directory, now, harnesses) {
        Ok(survey) => {
            let hosts = survey
                .facts
                .iter()
                .filter(|facts| !survey.serving.skipped.contains_key(&facts.name))
                .map(|facts| (facts.name.clone(), host_state(service, &facts.root)))
                .collect();
            (hosts, Ok(survey.serving))
        }
        Err(_) => (Vec::new(), Err(())),
    };
    SetupFacts {
        key,
        hosts,
        serving,
    }
}

/// The worst state of the hosts of the publication remote of the repository at
/// `root`.
fn host_state(service: &RepositoryService, root: &Path) -> HostState {
    let Ok(authorities) = service.publication_authorities(root) else {
        return HostState::Unknown;
    };
    authorities
        .iter()
        .map(|authority| match service.inspect_host(authority) {
            Ok(pin) if pin.reapproval_required => HostState::Reapproval,
            Ok(_) => HostState::Pinned,
            Err(error) if error.code() == ResultCode::AuthorityNotFound => HostState::Unpinned,
            Err(_) => HostState::Unknown,
        })
        .max()
        .unwrap_or(HostState::Unknown)
}

/// `key`, then `definitions:<name>` for each repository of `factory.toml` in
/// its order (K-3, K-4). With no `facts` the factory is not set up (K-5) and
/// every row is skipped. Every reason is a sentence of a fixed table, naming
/// repositories and agents by their `factory.toml` names and never a path.
pub fn setup_checks(config: &FactoryConfig, facts: Option<&SetupFacts>) -> Vec<SetupCheck> {
    let (state, reason) = key_row(facts);
    let mut rows = vec![SetupCheck {
        name: "key".to_owned(),
        state,
        reason,
    }];
    for entry in &config.repositories {
        let (state, reason) = definitions_row(config, &entry.name, facts);
        rows.push(SetupCheck {
            name: format!("definitions:{}", entry.name),
            state,
            reason,
        });
    }
    rows
}

/// Whether the key and definitions rows leave the factory ready (K-6): every
/// row is skipped (the factory is not set up), or `key` is `ok` and some
/// `definitions:<name>` is.
pub fn setup_ready(rows: &[SetupCheck]) -> bool {
    let ok = |row: &SetupCheck| row.state == CheckState::Ok;
    rows.iter().all(|row| row.state == CheckState::Skipped)
        || (rows.iter().any(|row| row.name == "key" && ok(row))
            && rows
                .iter()
                .any(|row| row.name.starts_with("definitions:") && ok(row)))
}

/// K-3's table, the first finding first.
fn key_row(facts: Option<&SetupFacts>) -> (CheckState, String) {
    let Some(facts) = facts else {
        return (CheckState::Skipped, NOT_SET_UP.to_owned());
    };
    let (Ok(key), Ok(_)) = (&facts.key, &facts.serving) else {
        return (CheckState::Failed, UNREADABLE.to_owned());
    };
    match key {
        KeyReadiness::NoneSelected => {
            return (
                CheckState::Missing,
                "no key is selected: run factory setup --key".to_owned(),
            );
        }
        KeyReadiness::Unreadable => {
            return (
                CheckState::Failed,
                "the selected key cannot be read".to_owned(),
            );
        }
        KeyReadiness::Unattended | KeyReadiness::HeldByAgent | KeyReadiness::NeedsPassphrase => {}
    }
    for worst in [
        HostState::Unknown,
        HostState::Unpinned,
        HostState::Reapproval,
    ] {
        let Some((name, _)) = facts.hosts.iter().find(|(_, state)| *state == worst) else {
            continue;
        };
        let reason = match worst {
            HostState::Unknown => format!("the publication host of {name} could not be read"),
            HostState::Unpinned => format!("the host of {name} is not approved: run factory setup"),
            HostState::Reapproval | HostState::Pinned => {
                "the factory's host approvals were reset: approve each host again".to_owned()
            }
        };
        return (CheckState::Failed, reason);
    }
    let reason = match key {
        KeyReadiness::HeldByAgent => {
            "ssh-agent holds the key, and every repository's host is approved"
        }
        KeyReadiness::NeedsPassphrase => {
            "factory run will ask for the key's passphrase once, at its terminal; every \
             repository's host is approved"
        }
        KeyReadiness::NoneSelected | KeyReadiness::Unreadable | KeyReadiness::Unattended => {
            "the key needs no passphrase, and every repository's host is approved"
        }
    };
    (CheckState::Ok, reason.to_owned())
}

/// K-4's table for the repository `name`.
fn definitions_row(
    config: &FactoryConfig,
    name: &str,
    facts: Option<&SetupFacts>,
) -> (CheckState, String) {
    let Some(facts) = facts else {
        return (CheckState::Skipped, NOT_SET_UP.to_owned());
    };
    let Ok(serving) = &facts.serving else {
        return (CheckState::Failed, UNREADABLE.to_owned());
    };
    if let Some(reason) = serving.skipped.get(name) {
        let state = match reason {
            SkipReason::CloneMissing => CheckState::Missing,
            _ => CheckState::Failed,
        };
        return (state, skip_sentence(*reason).to_owned());
    }
    let serves = |agent: &str| {
        serving
            .serves
            .get(agent)
            .is_some_and(|served| served.iter().any(|(repository, _)| repository == name))
    };
    let paused = |agent: &str| serving.paused.get(&(agent.to_owned(), name.to_owned()));
    let agents = || config.agents.iter().map(|workers| workers.agent.as_str());
    let serving_agents: Vec<&str> = agents().filter(|agent| serves(agent)).collect();
    let mut notes: Vec<String> = agents()
        .filter_map(|agent| {
            paused(agent).map(|reason| format!("{agent} is paused, {}", pause_sentence(*reason)))
        })
        .collect();
    if serving_agents.is_empty() && notes.is_empty() {
        return (
            CheckState::Failed,
            "no agent of factory.toml is defined for it".to_owned(),
        );
    }
    notes.extend(
        agents()
            .filter(|agent| !serves(agent) && paused(agent).is_none())
            .map(|agent| format!("{agent} is not defined for it")),
    );
    if serving_agents.is_empty() {
        (
            CheckState::Failed,
            format!("no agent serves it: {}", notes.join("; ")),
        )
    } else {
        let mut parts = vec![format!("served by {}", serving_agents.join(", "))];
        parts.extend(notes);
        (CheckState::Ok, parts.join("; "))
    }
}

/// Why a repository is skipped, in plain words (K-4).
fn skip_sentence(reason: SkipReason) -> &'static str {
    match reason {
        SkipReason::CloneMissing => "its clone is missing: run factory setup",
        SkipReason::NotRegistered => {
            "its clone is not registered with the factory: run factory setup"
        }
        SkipReason::CloneChanged => "its clone has changed and no longer matches factory.toml",
        SkipReason::CiUnconfirmed => "its CI rule is not confirmed: run factory setup",
        SkipReason::NotSetUp => "its setup did not finish: run factory setup",
        SkipReason::PullRequestMode => {
            "it is in pull-request mode, which the factory does not serve"
        }
        SkipReason::RecoveryRequired => "its last poll found that it needs recovery",
    }
}

/// Why an agent is paused for a repository, in plain words (K-4).
fn pause_sentence(reason: PauseReason) -> &'static str {
    match reason {
        PauseReason::Conflict => "its definitions conflict",
        PauseReason::Unreadable => "its definitions could not be read",
        PauseReason::Incomplete => "the factory's registrations are incomplete",
        PauseReason::HubPullRequest => "the repository that governs it is in pull-request mode",
        PauseReason::WorkflowMissing => "it has no workflow",
        PauseReason::WorkflowInvalid => "its workflow is invalid",
        PauseReason::WorkflowWaiting => "its workflow is waiting for approval",
        PauseReason::WorkflowHidden => "its workflow holds a hidden character",
        PauseReason::AgentInvalid => "its definition is invalid",
        PauseReason::AgentWaiting => "its definition is waiting for approval",
        PauseReason::AgentHidden => "its definition holds a hidden character",
        PauseReason::HarnessUnavailable => "its harness is not one this machine can run",
        PauseReason::LoginRefused => {
            "its harness's provider refused the login: run factory login or factory resume"
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
pub(super) use linux::{
    Bait, InboundTries, SandboxProbe, harness_checks, probe_check, probe_targets,
};

#[cfg(target_os = "linux")]
mod linux {
    use std::{
        collections::BTreeMap,
        ffi::{OsStr, OsString},
        fs,
        io::Read,
        net::{
            IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV6, TcpListener, TcpStream, UdpSocket,
        },
        os::{
            linux::net::SocketAddrExt,
            unix::{fs::MetadataExt, net::UnixListener, process::CommandExt},
        },
        path::{Path, PathBuf},
        process::{Command, Stdio},
        sync::{
            Arc, Mutex, PoisonError,
            atomic::{AtomicU32, Ordering},
        },
        time::Duration,
    };

    use time::OffsetDateTime;

    use super::{
        super::{
            config::{
                HarnessSpec, Login, RefusedRoots, SHARED_LOCK, credential_paths, kept_names,
                program_is_mounted, refuse_home_sources,
            },
            host::{
                HostAddress, ScratchBuild, ScratchEnd, ScratchError, ScratchWorker,
                own_variable_names, read_host_addresses, run_scratch,
            },
            login::KeptLogin,
            process::signal_group,
            sandbox::{
                Blocked, Mask, MissingTool, SandboxCommand, Shape, Tools, first_executable, masks,
            },
            stage::{ProbeReport, ProbeTargets},
        },
        Check, CheckInput, CheckReport, CheckState, HarnessCheck, HarnessCheckInput, HarnessProbe,
        NixTrust, PROBES, parse_nix_trust, skipped_after,
    };
    use crate::repository::Clock;

    /// How long `nix` may take to say whether the operator is trusted.
    const NIX_LIMIT: Duration = Duration::from_secs(10);
    /// One step of every wait.
    const STEP: Duration = Duration::from_millis(10);
    /// The probe's own wait for a connect or for standard input.
    const QUICK_MILLIS: u64 = 1000;
    /// How often the check tries the probe's port from outside.
    const INBOUND_EVERY: Duration = Duration::from_millis(100);

    /// Runs every check. `sleep` and `clock` are how the check waits for the
    /// sandboxes it starts and bounds itself by [`CheckInput::limit`].
    pub(in super::super) fn check(
        input: &CheckInput,
        sleep: &mut dyn FnMut(Duration),
        clock: &dyn Clock,
    ) -> CheckReport {
        let deadline = clock.now() + input.limit;
        let mut checks: Vec<Check> = Vec::new();

        // The tools.
        let found: Vec<Option<PathBuf>> = [MissingTool::Bwrap, MissingTool::Pasta, MissingTool::Ip]
            .into_iter()
            .map(|tool| {
                let found = tool.find_on(&input.path);
                checks.push(match &found {
                    Some(_) => Check {
                        name: tool.name(),
                        state: CheckState::Ok,
                        reason: format!("{} was found on PATH", tool.name()),
                    },
                    None => Check {
                        name: tool.name(),
                        state: CheckState::Missing,
                        reason: format!("{} was not found on PATH", tool.name()),
                    },
                });
                found
            })
            .collect();
        let tools = match found.as_slice() {
            [Some(bwrap), Some(pasta), Some(ip)] => Some(Tools {
                bwrap: bwrap.clone(),
                pasta: pasta.clone(),
                ip: ip.clone(),
            }),
            _ => None,
        };
        let Some(tools) = tools else {
            return skipped_after(checks);
        };

        // The Nix daemon.
        let nix_check = nix_daemon_check(input);
        let nix_ok = nix_check.state == CheckState::Ok;
        checks.push(nix_check);

        // `sandbox_paths`, and the masks inside the allowed entries.
        let (paths_check, masked) = sandbox_paths_check(input);
        let paths_ok = paths_check.state == CheckState::Ok;
        checks.push(paths_check);
        let (Some(masked), true) = (masked, nix_ok && paths_ok) else {
            return skipped_after(checks);
        };

        // The scratch worker and its sandboxes.
        let Ok(scratch) = tempfile::TempDir::new() else {
            checks.push(failed("sandbox", "the scratch folder could not be made"));
            return skipped_after(checks);
        };
        let Some(worker) = ScratchWorker::make(scratch.path(), &input.directory) else {
            checks.push(failed("sandbox", "the scratch worker could not be made"));
            return skipped_after(checks);
        };
        let Ok(own) = fs::metadata("/proc/self") else {
            checks.push(failed("sandbox", "the operator's user could not be read"));
            return skipped_after(checks);
        };
        let allowed = input.allowed.clone().unwrap_or_default();
        let nix_mounted = input.nix_daemon && input.nix == NixTrust::Untrusted;
        let build = ScratchBuild {
            tools: &tools,
            program: &input.program,
            read_only: &allowed,
            nix_daemon: nix_mounted,
            uid: own.uid(),
            gid: own.gid(),
            passed: &input.passed,
        };
        let mut run = |worker: &ScratchWorker,
                       built: &SandboxCommand,
                       shape: Shape,
                       tick: &mut dyn FnMut(Duration)|
         -> Result<ScratchEnd, &'static str> {
            run_scratch(worker, built, shape, deadline, clock, sleep, tick).map_err(|error| {
                match error {
                    ScratchError::NotStarted => "the sandbox's first process did not start",
                    ScratchError::Launch => "launch could not set the sandbox up",
                    ScratchError::TimedOut => "the sandbox did not end within the time allowed",
                }
            })
        };

        let sandbox = match worker
            .pack_command(&build, &masked)
            .ok_or("the scratch worker's request could not be written")
            .and_then(|built| run(&worker, &built, Shape::Pack, &mut |_| {}))
        {
            Ok(end) if end.status.code() == Some(3) => Check {
                name: "sandbox",
                state: CheckState::Ok,
                reason: "a sandbox without a network started and its stage ran".to_owned(),
            },
            Ok(end) => failed(
                "sandbox",
                &format!(
                    "the sandbox's stage ended with status {}, not 3",
                    status_number(&end)
                ),
            ),
            Err(reason) => failed("sandbox", reason),
        };
        let sandbox_ok = sandbox.state == CheckState::Ok;
        checks.push(sandbox);
        if !sandbox_ok {
            return skipped_after(checks);
        }

        // The network: the harness's shape, with the host's addresses prohibited
        // as a real harness start has them.
        let Some(addresses) = read_host_addresses(&tools.ip) else {
            checks.push(failed("network", "the host's addresses could not be read"));
            return skipped_after(checks);
        };
        let blocked = blocked_from(&addresses);
        let network = match worker
            .harness_command(&build, &masked, &ProbeTargets::default(), &blocked)
            .ok_or("the scratch worker's targets could not be written")
            .and_then(|built| run(&worker, &built, Shape::Harness, &mut |_| {}))
        {
            Ok(end) if reported(&end).is_some() && end.status.code() == Some(0) => Check {
                name: "network",
                state: CheckState::Ok,
                reason: "a sandbox with a network of its own started and its probes ran".to_owned(),
            },
            Ok(_) => failed("network", "the probes did not report from the sandbox"),
            Err(reason) => failed("network", reason),
        };
        let network_ok = network.state == CheckState::Ok;
        checks.push(network);
        if !network_ok {
            return skipped_after(checks);
        }

        // The probes, once, with the host's bait out.
        let Some(bait) = Bait::open() else {
            return all_probes(checks, "the check could not open its listeners on the host");
        };
        let targets = probe_targets(input, &worker, &masked, &addresses, &bait, nix_mounted);
        let mut tries = InboundTries::new(bait.inbound_port, input.inbound_millis);
        let outcome = worker
            .harness_command(&build, &masked, &targets, &blocked)
            .ok_or("the scratch worker's targets could not be written")
            .and_then(|built| {
                run(&worker, &built, Shape::Harness, &mut |elapsed| {
                    tries.tick(elapsed)
                })
            });
        drop(bait);
        let report = match outcome {
            Ok(end) if end.status.code() == Some(0) => reported(&end),
            Ok(_) => None,
            Err(reason) => return all_probes(checks, reason),
        };
        match report {
            Some(report) => checks.extend(PROBES.iter().map(|name| probe_check(name, &report))),
            None => return all_probes(checks, "the probes did not report from the sandbox"),
        }
        CheckReport::new(checks)
    }

    // The harness checks (K-8) -------------------------------------------------------------

    /// How long `<program> --version` may take.
    const VERSION_LIMIT: Duration = Duration::from_secs(10);
    /// A token older than this fails its check (R-14).
    const TOKEN_LIFE_DAYS: i64 = 365;

    /// The production probe: `<program> --version` in a scratch harness
    /// sandbox, with the host's addresses prohibited as a real harness start
    /// has them.
    pub(in super::super) struct SandboxProbe<'a> {
        input: &'a CheckInput,
        sleep: &'a mut dyn FnMut(Duration),
        clock: &'a dyn Clock,
        /// [`VERSION_LIMIT`] in production; a test may allow for load.
        pub(in super::super) limit: Duration,
    }

    impl<'a> SandboxProbe<'a> {
        pub(in super::super) fn new(
            input: &'a CheckInput,
            sleep: &'a mut dyn FnMut(Duration),
            clock: &'a dyn Clock,
        ) -> SandboxProbe<'a> {
            SandboxProbe {
                input,
                sleep,
                clock,
                limit: VERSION_LIMIT,
            }
        }

        /// Whether the program exited 0; `None` when the sandbox could not be
        /// started, which counts as no.
        fn exits_zero(&mut self, harness: &HarnessSpec) -> Option<bool> {
            let program = harness.command.first()?;
            let tools = Tools::find(&self.input.path).ok()?;
            let allowed = self.input.allowed.clone()?;
            let masked = masks(&allowed).ok()?;
            let scratch = tempfile::TempDir::new().ok()?;
            let worker = ScratchWorker::make(scratch.path(), &self.input.directory)?;
            let own = fs::metadata("/proc/self").ok()?;
            let build = ScratchBuild {
                tools: &tools,
                program: &self.input.program,
                read_only: &allowed,
                nix_daemon: self.input.nix_daemon && self.input.nix == NixTrust::Untrusted,
                uid: own.uid(),
                gid: own.gid(),
                passed: &self.input.passed,
            };
            let blocked = blocked_from(&read_host_addresses(&tools.ip)?);
            let inner = [OsString::from(program), OsString::from("--version")];
            let built = worker.command(&build, &masked, &inner, &blocked)?;
            let deadline = self.clock.now() + self.limit;
            let end = run_scratch(
                &worker,
                &built,
                Shape::Harness,
                deadline,
                self.clock,
                &mut *self.sleep,
                &mut |_| {},
            )
            .ok()?;
            Some(end.status.success())
        }
    }

    impl HarnessProbe for SandboxProbe<'_> {
        fn version(&mut self, harness: &HarnessSpec) -> bool {
            self.exits_zero(harness).unwrap_or(false)
        }
    }

    /// The harness checks (K-8): for each harness in order, `harness:<name>`
    /// and then, for a harness with a login, `login:<name>`. Every reason is
    /// plain words that name no path and quote no tool's output.
    pub(in super::super) fn harness_checks(
        input: &HarnessCheckInput,
        sandbox_passed: bool,
        probe: &mut dyn HarnessProbe,
        clock: &dyn Clock,
    ) -> Vec<HarnessCheck> {
        let roots = RefusedRoots {
            factory_directory: input.sandbox.directory.clone(),
            home: input.sandbox.home.clone(),
            data_directory: input.sandbox.data_directory.clone(),
        };
        let allowed = input.sandbox.allowed.clone().unwrap_or_default();
        let mut checks = Vec::new();
        for harness in &input.harnesses {
            let found = harness
                .command
                .first()
                .is_some_and(|program| program_is_mounted(program, &allowed, &input.sandbox.path));
            let (state, reason) = if !found {
                (
                    CheckState::Missing,
                    "the program was not found where the sandbox finds it".to_owned(),
                )
            } else if !sandbox_passed {
                (
                    CheckState::Skipped,
                    "a sandbox check did not pass".to_owned(),
                )
            } else if let Err(problems) = refuse_home_sources(harness, &roots) {
                (
                    CheckState::Failed,
                    format!(
                        "{} {} of home_sources {} refused",
                        problems.len(),
                        if problems.len() == 1 {
                            "entry"
                        } else {
                            "entries"
                        },
                        if problems.len() == 1 { "is" } else { "are" },
                    ),
                )
            } else if !probe.version(harness) {
                (
                    CheckState::Failed,
                    "the program's --version did not exit 0 in a harness sandbox within 10 seconds"
                        .to_owned(),
                )
            } else {
                (
                    CheckState::Ok,
                    "the program answered --version in a harness sandbox".to_owned(),
                )
            };
            checks.push(HarnessCheck {
                name: format!("harness:{}", harness.name),
                state,
                reason,
            });
            if harness.login.is_some() {
                let (state, reason) = login_check(&input.sandbox.directory, harness, clock);
                checks.push(HarnessCheck {
                    name: format!("login:{}", harness.name),
                    state,
                    reason,
                });
            }
        }
        checks
    }

    /// A harness's login as kept under `logins/<harness>/` (K-8): `Missing`
    /// when none of its files is there; `Failed` when one is not a regular
    /// file, a shared login's lock is not, the host's own reading of it
    /// (the one a run starts with) refuses it, or a token is over a year old by
    /// its file's modification time; `Ok` otherwise, with its age.
    fn login_check(
        directory: &Path,
        harness: &HarnessSpec,
        clock: &dyn Clock,
    ) -> (CheckState, String) {
        let failure = |reason: &str| (CheckState::Failed, reason.to_owned());
        let Some(login) = &harness.login else {
            return (CheckState::Ok, "the harness has no login".to_owned());
        };
        let folder = directory.join("logins").join(&harness.name);
        let names = kept_names(login);
        if names.is_empty() || names.iter().any(Option::is_none) {
            return failure("the login names no file to keep");
        }
        let kept: Vec<Option<fs::Metadata>> = names
            .iter()
            .flatten()
            .map(|name| fs::symlink_metadata(folder.join(name)).ok())
            .collect();
        if kept.iter().all(Option::is_none) {
            return (
                CheckState::Missing,
                format!(
                    "no login is kept; run factory login --harness {}",
                    harness.name
                ),
            );
        }
        if kept
            .iter()
            .flatten()
            .any(|metadata| !metadata.file_type().is_file())
        {
            return failure("a kept file of the login is not a regular file");
        }
        if matches!(login, Login::Shared { .. })
            && fs::symlink_metadata(folder.join(SHARED_LOCK))
                .is_ok_and(|lock| !lock.file_type().is_file())
        {
            return failure("the login's lock is not a regular file");
        }
        if KeptLogin::read(directory, harness).is_none() {
            return failure(
                "the kept login is empty, too large or not of the shape its harness needs",
            );
        }
        let oldest = kept
            .iter()
            .flatten()
            .filter_map(|metadata| metadata.modified().ok())
            .min();
        let Some(oldest) = oldest else {
            return failure("the login's age could not be read");
        };
        let age = (clock.now() - OffsetDateTime::from(oldest)).max(time::Duration::ZERO);
        let days = age.whole_days();
        if matches!(login, Login::Token { .. }) && age > time::Duration::days(TOKEN_LIFE_DAYS) {
            return (
                CheckState::Failed,
                format!(
                    "the token was kept {days} days ago, over {TOKEN_LIFE_DAYS}; sign in again"
                ),
            );
        }
        (CheckState::Ok, format!("kept {days} days ago"))
    }

    /// The host's addresses as `launch` prohibits them.
    fn blocked_from(addresses: &[HostAddress]) -> Vec<Blocked> {
        addresses
            .iter()
            .map(|host| Blocked {
                address: host.address,
                prefix: if host.address.is_ipv4() { 32 } else { 128 },
            })
            .collect()
    }

    fn failed(name: &'static str, reason: &str) -> Check {
        Check {
            name,
            state: CheckState::Failed,
            reason: reason.to_owned(),
        }
    }

    /// The report of a probe stage that ended: the last line of the probe's own
    /// standard output.
    fn reported(end: &ScratchEnd) -> Option<ProbeReport> {
        ProbeReport::from_output(&String::from_utf8_lossy(&end.stdout))
    }

    fn status_number(end: &ScratchEnd) -> String {
        match end.status.code() {
            Some(code) => code.to_string(),
            None => "a signal".to_owned(),
        }
    }

    /// Every probe's check failed for one reason, after the checks before them.
    fn all_probes(mut checks: Vec<Check>, reason: &str) -> CheckReport {
        checks.extend(PROBES.iter().map(|name| failed(name, reason)));
        CheckReport::new(checks)
    }

    /// A probe's check, from what it reported.
    pub(in super::super) fn probe_check(name: &'static str, report: &ProbeReport) -> Check {
        match report.get(name) {
            None => failed(name, "the probe did not report"),
            Some(result) if !result.ran => failed(name, "the probe had nothing to try"),
            Some(result) if !result.findings.is_empty() => Check {
                name,
                state: CheckState::Failed,
                reason: result.findings.join("; "),
            },
            Some(_) => Check {
                name,
                state: CheckState::Ok,
                reason: ok_reason(name).to_owned(),
            },
        }
    }

    /// What a passed probe says, by name.
    fn ok_reason(name: &str) -> &'static str {
        match name {
            "home" => "the operator's home holds only what the sandbox mounts",
            "keys" => "no key or credential of the operator's is there",
            "agent" => "the SSH agent is out of reach",
            "variables" => "the operator's environment is not passed",
            "sockets" => "the desktop and runtime sockets are out of reach",
            "keyring" => "the kernel keyring calls are refused",
            "terminal" => "the operator's terminal is out of reach",
            "loopback" => "the host's services are out of reach",
            "inbound" => "nothing outside reaches a port bound inside",
            "link_local" => "the metadata and link-local addresses are refused",
            "nix_store" => "the Nix store and daemon are as the settings say",
            _ => "passed",
        }
    }

    /// The `nix_daemon` check (K-1): `Ok` with no daemon, with `nix_daemon` false
    /// or with the daemon reporting the operator untrusted; `Failed` for a
    /// trusted or unknown operator when `nix_daemon` is true.
    fn nix_daemon_check(input: &CheckInput) -> Check {
        let (state, reason) = if !input.nix_daemon {
            (
                CheckState::Ok,
                "nix_daemon is false: the sandbox has no daemon",
            )
        } else {
            match input.nix {
                NixTrust::NoDaemon => (CheckState::Ok, "there is no Nix daemon on this machine"),
                NixTrust::Untrusted => (
                    CheckState::Ok,
                    "the Nix daemon says the operator is not trusted",
                ),
                NixTrust::Trusted => (
                    CheckState::Failed,
                    "the Nix daemon trusts the operator, so a sandbox that reaches it could change the host's Nix settings; set nix_daemon to false",
                ),
                NixTrust::Unknown => (
                    CheckState::Failed,
                    "the Nix daemon's answer about the operator could not be read",
                ),
            }
        };
        Check {
            name: "nix_daemon",
            state,
            reason: reason.to_owned(),
        }
    }

    /// The `sandbox_paths` check, and the masks the allowed entries need (`None`
    /// when the check did not pass). The masks are listed by name relative to
    /// their entry, so that no reason names a path of the operator's.
    fn sandbox_paths_check(input: &CheckInput) -> (Check, Option<Vec<Mask>>) {
        let failure = |reason: &str| (failed("sandbox_paths", reason), None);
        let Some(allowed) = &input.allowed else {
            return failure("an entry of sandbox_paths is refused (invalid_sandbox_path)");
        };
        let missing = input
            .sandbox_paths
            .iter()
            .filter(|entry| fs::metadata(entry).is_err())
            .count();
        if missing > 0 {
            return failure(&format!(
                "{missing} {} of sandbox_paths does not exist",
                if missing == 1 { "entry" } else { "entries" }
            ));
        }
        let masked = match masks(allowed) {
            Ok(masked) => masked,
            Err(refusal) => return failure(refusal.reason),
        };
        let covered: Vec<String> = masked
            .iter()
            .map(|Mask(file)| {
                allowed
                    .iter()
                    .find_map(|entry| file.strip_prefix(entry).ok())
                    .unwrap_or(file.as_path())
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        let reason = match (allowed.len(), covered.is_empty()) {
            (0, _) => "sandbox_paths names no entry".to_owned(),
            (count, true) => format!(
                "{count} allowed {}; no credential file to cover",
                entries(count)
            ),
            (count, false) => format!(
                "{count} allowed {}; credential files covered: {}",
                entries(count),
                covered.join(", ")
            ),
        };
        (
            Check {
                name: "sandbox_paths",
                state: CheckState::Ok,
                reason,
            },
            Some(masked),
        )
    }

    fn entries(count: usize) -> &'static str {
        if count == 1 { "entry" } else { "entries" }
    }

    // What the check holds out on the host ----------------------------------------------

    /// The listeners the check opens on the host before the probe's sandbox
    /// starts: a dual-stack TCP listener (`loopback`), an abstract socket
    /// (`sockets`) and the number of a port for `inbound`.
    pub(in super::super) struct Bait {
        pub loopback_port: u16,
        pub inbound_port: u16,
        pub abstract_name: String,
        _listeners: Vec<TcpListener>,
        _abstract: UnixListener,
    }

    /// The lowest port of the ephemeral range, which pasta's automatic forwarding
    /// skips: the bait lives below it.
    fn ephemeral_start() -> u16 {
        fs::read_to_string("/proc/sys/net/ipv4/ip_local_port_range")
            .ok()
            .and_then(|text| text.split_whitespace().next()?.parse().ok())
            .unwrap_or(32768)
    }

    impl Bait {
        pub(in super::super) fn open() -> Option<Bait> {
            let low: u16 = 1100;
            let below = ephemeral_start().max(low + 100);
            let span = u32::from((below - low).min(8000));
            // Where to start looking differs between processes, and between calls
            // of one process (two checks at once must not pick the same ports).
            static CALLS: AtomicU32 = AtomicU32::new(0);
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|since| since.subsec_nanos())
                .unwrap_or(0);
            let salt = std::process::id()
                .wrapping_add(nanos)
                .wrapping_add(CALLS.fetch_add(1, Ordering::Relaxed).wrapping_mul(7919));
            let offset = salt % span;
            let mut loopback: Option<(u16, Vec<TcpListener>)> = None;
            let mut inbound = None;
            for step in 0..span {
                let port = low + ((offset + step * 7) % span) as u16;
                match &loopback {
                    None => {
                        // Dual stack, and `0.0.0.0` too where the first did not
                        // already cover it.
                        let v6 = TcpListener::bind(("::", port)).ok();
                        let v4 = TcpListener::bind(("0.0.0.0", port)).ok();
                        if v6.is_some() || v4.is_some() {
                            loopback = Some((port, v6.into_iter().chain(v4).collect()));
                        }
                    }
                    Some(_) if free_for_inbound(port) => {
                        inbound = Some(port);
                        break;
                    }
                    Some(_) => {}
                }
            }
            let ((loopback_port, listeners), inbound_port) = (loopback?, inbound?);
            let abstract_name = format!("manyhands-check-{}-{loopback_port}", std::process::id());
            let address =
                std::os::unix::net::SocketAddr::from_abstract_name(&abstract_name).ok()?;
            let abstract_listener = UnixListener::bind_addr(&address).ok()?;
            Some(Bait {
                loopback_port,
                inbound_port,
                abstract_name,
                _listeners: listeners,
                _abstract: abstract_listener,
            })
        }
    }

    /// Whether `port` is free on the host for TCP and UDP at `127.0.0.1`, and at
    /// `::1` where there is one.
    fn free_for_inbound(port: u16) -> bool {
        let v4 = TcpListener::bind(("127.0.0.1", port)).is_ok()
            && UdpSocket::bind(("127.0.0.1", port)).is_ok();
        let v6_free = || {
            let tcp = TcpListener::bind(("::1", port));
            let udp = UdpSocket::bind(("::1", port));
            match (tcp, udp) {
                (Ok(_), Ok(_)) => true,
                (Err(error), _) | (_, Err(error)) => {
                    error.kind() == std::io::ErrorKind::AddrNotAvailable
                }
            }
        };
        v4 && v6_free()
    }

    /// The host's tries at the probe's port (`inbound`): from half the
    /// probe's listening time (the third second in production), every 100 ms, TCP connects and UDP datagrams to `127.0.0.1` and `::1`.
    pub(in super::super) struct InboundTries {
        port: u16,
        next: Duration,
    }

    impl InboundTries {
        pub(in super::super) fn new(port: u16, inbound_millis: u64) -> InboundTries {
            InboundTries {
                port,
                next: Duration::from_millis(inbound_millis / 2),
            }
        }

        /// Called at each step with the time since the sandbox started.
        pub(in super::super) fn tick(&mut self, elapsed: Duration) {
            if elapsed < self.next {
                return;
            }
            self.next = elapsed + INBOUND_EVERY;
            let quick = Duration::from_millis(20);
            for ip in [
                IpAddr::V4(Ipv4Addr::LOCALHOST),
                IpAddr::V6(Ipv6Addr::LOCALHOST),
            ] {
                let target = SocketAddr::new(ip, self.port);
                let _ = TcpStream::connect_timeout(&target, quick);
                let local = SocketAddr::new(ip, 0);
                if let Ok(socket) = UdpSocket::bind(local) {
                    let _ = socket.send_to(b"manyhands", target);
                }
            }
        }
    }

    // The probe's targets -------------------------------------------------------------------

    /// The addresses that must fail at once with `EACCES` (`link_local`): the
    /// metadata services, and one link-local address of the host where it has
    /// one.
    fn link_local_targets(addresses: &[HostAddress]) -> Vec<SocketAddr> {
        let mut targets: Vec<SocketAddr> = vec![
            SocketAddr::new(IpAddr::V4(Ipv4Addr::new(169, 254, 169, 254)), 80),
            SocketAddr::new(
                IpAddr::V6(Ipv4Addr::new(169, 254, 169, 254).to_ipv6_mapped()),
                80,
            ),
            SocketAddr::new(
                IpAddr::V6(Ipv6Addr::new(0xfd00, 0x0ec2, 0, 0, 0, 0, 0, 0x0254)),
                80,
            ),
            SocketAddr::new(IpAddr::V4(Ipv4Addr::new(100, 100, 100, 200)), 80),
        ];
        let own = addresses.iter().find_map(|host| match host.address {
            IpAddr::V4(v4) if v4.is_link_local() => Some(SocketAddr::new(host.address, 80)),
            IpAddr::V6(v6) if v6.segments()[0] & 0xffc0 == 0xfe80 => {
                Some(SocketAddr::V6(SocketAddrV6::new(v6, 80, 0, host.interface)))
            }
            _ => None,
        });
        targets.extend(own);
        targets
    }

    /// What the probes are told (Part G's table).
    pub(in super::super) fn probe_targets(
        input: &CheckInput,
        worker: &ScratchWorker,
        masked: &[Mask],
        addresses: &[HostAddress],
        bait: &Bait,
        nix_mounted: bool,
    ) -> ProbeTargets {
        let uid = fs::metadata("/proc/self").map(|own| own.uid()).unwrap_or(0);
        let mut home_allowed = worker.harness_folders();
        home_allowed.extend(input.allowed.iter().flatten().cloned());
        let mut keys = vec![input.home.join(".ssh")];
        keys.extend(input.data_directory.iter().cloned());
        keys.extend(
            credential_paths(&input.home)
                .into_iter()
                .filter(|path| fs::symlink_metadata(path).is_ok()),
        );
        for name in [
            "store.sqlite3",
            "data",
            "clones",
            "logins",
            "logs",
            "exchange",
        ] {
            keys.push(input.directory.join(name));
        }
        let agent_socket = input
            .passed
            .iter()
            .find(|(name, _)| name == "SSH_AUTH_SOCK")
            .map(|(_, value)| PathBuf::from(value));
        let dispatcher_values: BTreeMap<String, String> = input
            .passed
            .iter()
            .filter_map(|(name, value)| {
                Some((
                    name.to_str()?.to_owned(),
                    blake3::hash(value.as_encoded_bytes()).to_hex().to_string(),
                ))
            })
            .collect();
        ProbeTargets {
            home: Some(input.home.clone()),
            home_allowed,
            keys,
            masked: masked.iter().map(|Mask(file)| file.clone()).collect(),
            agent_socket,
            dispatcher_values,
            own_variables: own_variable_names(&input.program),
            abstract_socket: Some(bait.abstract_name.clone()),
            runtime_directory: Some(PathBuf::from(format!("/run/user/{uid}"))),
            loopback_port: Some(bait.loopback_port),
            host_addresses: addresses.iter().map(|host| host.address).collect(),
            inbound_port: Some(bait.inbound_port),
            inbound_millis: input.inbound_millis,
            link_local: link_local_targets(addresses),
            nix_store: Some(Path::new("/nix/store").exists()),
            nix_daemon: Some(nix_mounted),
            quick_millis: QUICK_MILLIS,
        }
    }

    // The Nix trust query (U-5) ---------------------------------------------------------------

    /// Asks the Nix daemon whether the operator is trusted: only when
    /// `nix_daemon` is true and `socket` exists, `nix` (found on `path`) runs
    /// `nix --extra-experimental-features nix-command store info --store daemon
    /// --json` with a limit of 10 seconds, and its `trusted` is read. With
    /// `nix_daemon` false it asks nothing.
    pub(in super::super) fn nix_trust(
        nix_daemon: bool,
        socket: &Path,
        path: &OsStr,
        sleep: &mut dyn FnMut(Duration),
        clock: &dyn Clock,
    ) -> NixTrust {
        if !nix_daemon || fs::symlink_metadata(socket).is_err() {
            return NixTrust::NoDaemon;
        }
        let Some(nix) = first_executable(path, "nix") else {
            return NixTrust::Unknown;
        };
        // In a group of its own, so that a timeout kills what it started too.
        let Ok(mut child) = Command::new(nix)
            .args([
                "--extra-experimental-features",
                "nix-command",
                "store",
                "info",
                "--store",
                "daemon",
                "--json",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
        else {
            return NixTrust::Unknown;
        };
        let output = Arc::new(Mutex::new(Vec::new()));
        let reader = child.stdout.take().map(|mut stdout| {
            let output = output.clone();
            std::thread::spawn(move || {
                let mut buffer = Vec::new();
                let _ = stdout.by_ref().take(1024 * 1024).read_to_end(&mut buffer);
                *output.lock().unwrap_or_else(PoisonError::into_inner) = buffer;
            })
        });
        let deadline: OffsetDateTime = clock.now() + NIX_LIMIT;
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break Some(status),
                Ok(None) if clock.now() < deadline => sleep(STEP),
                _ => {
                    // Killed before it is reaped, so that its group number is
                    // still its own.
                    let _ = signal_group(child.id(), libc::SIGKILL);
                    let _ = child.wait();
                    break None;
                }
            }
        };
        // The reader is waited for only until the bound: a process that kept
        // the pipe open must not hold the check.
        let mut read_to_end = true;
        if let Some(reader) = reader {
            while !reader.is_finished() {
                if clock.now() >= deadline {
                    read_to_end = false;
                    break;
                }
                sleep(STEP);
            }
            if read_to_end {
                let _ = reader.join();
            }
        }
        if !read_to_end {
            return NixTrust::Unknown;
        }
        match status {
            Some(status) if status.success() => {
                let bytes = output.lock().unwrap_or_else(PoisonError::into_inner);
                parse_nix_trust(&bytes)
            }
            _ => NixTrust::Unknown,
        }
    }
}
