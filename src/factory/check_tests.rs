//! `factory check` (K-13, design Part G): that the sandbox hides the host in
//! every check, that the probes can fail in a deliberately weakened sandbox
//! (R-23), that a check is skipped when one it needs did not pass, and what
//! the Nix trust query reads (U-5).
//!
//! The real-sandbox tests begin with `sandbox_or_skip`. No test sets an
//! environment variable in its own process: a child's environment is set on
//! its `Command`.

#![cfg(target_os = "linux")]

use std::{
    ffi::OsString,
    fs,
    io::Read,
    os::unix::{
        fs::{MetadataExt, PermissionsExt},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::Mutex,
    time::Duration,
};

use tempfile::TempDir;

use crate::repository::path_identity::test_support::canonical_tempdir;
use time::OffsetDateTime;

use super::{
    FactoryConfig, HarnessSpec,
    check::{
        Bait, Check, CheckInput, CheckReport, CheckState, HarnessCheck, HarnessCheckInput,
        HarnessProbe, INBOUND_MILLIS, InboundTries, NixTrust, SandboxProbe, a_harness_is_usable,
        check, harness_checks, nix_trust, parse_nix_trust, probe_check, probe_targets,
    },
    host::{ScratchBuild, ScratchWorker, read_host_addresses},
    process::signal_group,
    sandbox::{SandboxCommand, TEST_WORKER_ARGS, WorkerProgram},
    sandbox_support::sandbox_or_skip,
    stage::{PROBES, ProbeReport, ProbeResult},
};
use crate::repository::transport::{HostKeyIdentity, SshAuthority};
use crate::repository::{
    Clock, KeyReadiness, RegisterSharedKeyOutcome, RegisterSharedKeyRequest, RepositoryService,
    SharedKeyOwnership, SystemClock,
};
use ssh_key::{Algorithm, LineEnding, PrivateKey, rand_core::OsRng};
use std::collections::BTreeSet;

use super::dispatcher_tests::{AGENT, Kind, TestClock, World};
use super::table_tests::Rows;
use super::{
    AGENTS_DIRECTORY, AgentDefinition, HostState, PauseReason, Serving, SetupCheck, SetupFacts,
    SkipReason, gather_setup_facts, parse_agent, parse_factory_config, setup_checks, setup_ready,
};

/// The names of every check, in order.
const NAMES: [&str; 18] = [
    "bwrap",
    "pasta",
    "ip",
    "nix_daemon",
    "sandbox_paths",
    "sandbox",
    "network",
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

/// How long the probe listens for the host's tries in the tests that do not
/// need the production wait of [`INBOUND_MILLIS`]. Pasta forwards a port bound
/// inside about a second after it is bound (500 and 1000 never showed the
/// hazard of a weakened sandbox), so this is two seconds.
const QUICK_INBOUND_MILLIS: u64 = 2000;

fn real_sleep(step: Duration) {
    std::thread::sleep(step);
}

/// The input of a check on this machine, with the operator's home, data
/// directory and factory directory made in `root`: each holds what a probe
/// looks for, so that a sandbox that showed the host would be caught.
fn input(root: &Path, program: WorkerProgram) -> CheckInput {
    let write = |path: PathBuf, text: &str| {
        fs::create_dir_all(path.parent().expect("a parent")).expect("a folder");
        fs::write(path, text).expect("a file");
    };
    let home = root.join("home");
    write(home.join(".ssh/id_ed25519"), "a key");
    write(home.join(".aws/credentials"), "a token");
    let data = root.join("data");
    write(data.join("registry.sqlite3"), "a registry");
    // The factory directory is under the operator's home, as the default one
    // is.
    let directory = home.join(".local/share/manyhands-factory");
    for name in [
        "store.sqlite3",
        "data/x",
        "clones/x",
        "logins/x",
        "logs/x",
        "exchange/x",
    ] {
        write(directory.join(name), "x");
    }
    CheckInput {
        directory,
        path: std::env::var_os("PATH").unwrap_or_default(),
        program,
        nix_daemon: false,
        nix: NixTrust::NoDaemon,
        sandbox_paths: Vec::new(),
        allowed: Some(Vec::new()),
        home,
        data_directory: Some(data),
        passed: std::env::vars_os().collect(),
        limit: Duration::from_secs(60),
        inbound_millis: INBOUND_MILLIS,
    }
}

fn states(checks: &[Check]) -> Vec<(&'static str, CheckState)> {
    checks
        .iter()
        .map(|check| (check.name, check.state))
        .collect()
}

/// K-13: with test settings (no Nix daemon, no `sandbox_paths`) every check
/// is `Ok` and `ready` is true, and the check creates nothing under the
/// factory directory.
#[test]
fn the_sandbox_hides_the_host() {
    let Some(kit) = sandbox_or_skip("factory::check_tests::the_sandbox_hides_the_host") else {
        return;
    };
    let mut input = input(kit.scratch.path(), kit.program.clone());
    // The probe's `inbound` wait is shortened: a sandbox that showed the host
    // would show it within it; the production wait is for the real check.
    input.inbound_millis = QUICK_INBOUND_MILLIS;
    // An allowed entry under the home, holding a credential file that is
    // covered.
    let toolchains = input.home.join("toolchains");
    fs::create_dir_all(&toolchains).expect("a folder");
    fs::write(toolchains.join("tool"), "a tool").expect("a file");
    fs::write(toolchains.join(".npmrc"), "a token").expect("a file");
    input.sandbox_paths = vec![toolchains.clone()];
    input.allowed = Some(vec![toolchains.clone()]);
    let before = names(&input.directory);
    let report = check(&input, &mut real_sleep, &SystemClock);
    assert_eq!(
        report
            .checks
            .iter()
            .map(|check| check.name)
            .collect::<Vec<_>>(),
        NAMES
    );
    for check in &report.checks {
        eprintln!("{} {}: {}", check.name, check.state.as_str(), check.reason);
    }
    let not_ok: Vec<String> = report
        .checks
        .iter()
        .filter(|check| check.state != CheckState::Ok)
        .map(|check| format!("{} {}: {}", check.name, check.state.as_str(), check.reason))
        .collect();
    assert!(not_ok.is_empty(), "checks that are not ok: {not_ok:#?}");
    assert!(report.ready);
    assert!(report.first_problem().is_none());
    // Nothing of the scratch worker is left under the factory directory.
    assert_eq!(names(&input.directory), before);
    // No reason names a path of the operator's (home, data directory or the
    // factory directory).
    let covered = &report.checks[4];
    assert_eq!(covered.name, "sandbox_paths");
    assert!(covered.reason.contains(".npmrc"), "{}", covered.reason);
    for check in &report.checks {
        for path in [
            &input.home,
            input.data_directory.as_ref().unwrap(),
            &input.directory,
            &toolchains,
        ] {
            assert!(
                !check.reason.contains(&*path.to_string_lossy()),
                "{} names a path: {}",
                check.name,
                check.reason
            );
        }
    }
}

fn names(directory: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(directory)
        .expect("a folder")
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// `command` weakened (R-23): no `launch` (so no prohibit rules and no seccomp
/// program, whose options go with it), and pasta's own defaults (no `-t`,
/// `-u`, `-T`, `-U` of `none`, and no `--no-map-gw`).
fn weakened(command: &SandboxCommand) -> SandboxCommand {
    // The words of `launch` are one JSON array in the test program's variable.
    let variable = command
        .env
        .iter()
        .find(|(name, _)| name == TEST_WORKER_ARGS)
        .map(|(_, value)| value.to_string_lossy().into_owned())
        .expect("the words of launch");
    let words: Vec<String> = serde_json::from_str(&variable).expect("a JSON array");
    let separator = words
        .iter()
        .position(|word| word == "--")
        .expect("launch's --");
    let mut bwrap: Vec<OsString> = Vec::new();
    let mut rest = words[separator + 1..].iter();
    while let Some(word) = rest.next() {
        if word == "--seccomp" || word == "--info-fd" {
            rest.next();
            continue;
        }
        bwrap.push(OsString::from(word));
    }
    // Pasta's flags up to its `--`, less the closed forwarding.
    let end = command
        .args
        .iter()
        .position(|argument| argument == "--")
        .expect("pasta's --");
    let mut args: Vec<OsString> = Vec::new();
    let mut at = 0;
    while at < end {
        let argument = &command.args[at];
        let closed = ["-t", "-u", "-T", "-U"].iter().any(|flag| argument == flag)
            && command
                .args
                .get(at + 1)
                .is_some_and(|value| value == "none");
        if closed {
            at += 2;
        } else if argument == "--no-map-gw" {
            at += 1;
        } else {
            args.push(argument.clone());
            at += 1;
        }
    }
    args.push(OsString::from("--"));
    args.extend(bwrap);
    SandboxCommand {
        program: command.program.clone(),
        args,
        env: command
            .env
            .iter()
            .filter(|(name, _)| name != TEST_WORKER_ARGS)
            .cloned()
            .collect(),
    }
}

/// R-23: the network, keyring and terminal probes can fail. The probe runs in
/// a sandbox with pasta's defaults, no rules, no seccomp program and a
/// standard input that is a pipe the test holds open, against listeners the
/// test opened before pasta started. Where the machine has no hazard the test
/// records that it could not show it.
#[test]
fn a_weakened_sandbox_shows_its_hazards() {
    let Some(kit) = sandbox_or_skip("factory::check_tests::a_weakened_sandbox_shows_its_hazards")
    else {
        return;
    };
    let root = TempDir::new_in(kit.scratch.path()).expect("a scratch folder");
    let mut input = input(root.path(), kit.program.clone());
    input.inbound_millis = QUICK_INBOUND_MILLIS;
    let worker =
        ScratchWorker::make(&root.path().join("scratch"), &input.directory).expect("a worker");
    let addresses = read_host_addresses(&kit.tools.ip).expect("the host's addresses");
    // The listeners are open before pasta starts: its automatic forwarding
    // looks at the ports in use when it starts.
    let bait = Bait::open().expect("listeners on the host");
    let targets = probe_targets(&input, &worker, &[], &addresses, &bait, false);
    let own = fs::metadata("/proc/self").expect("/proc/self");
    let build = ScratchBuild {
        tools: &kit.tools,
        program: &input.program,
        read_only: &[],
        nix_daemon: false,
        uid: own.uid(),
        gid: own.gid(),
        passed: &input.passed,
    };
    let strong = worker
        .harness_command(&build, &[], &targets, &[])
        .expect("a command");
    let weak = weakened(&strong);
    let mut child = Command::new(&weak.program)
        .args(&weak.args)
        .env_clear()
        .envs(weak.env.iter().map(|(name, value)| (name, value)))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .expect("pasta starts");
    // The standard input is a pipe the test holds open until the end.
    let held = child.stdin.take().expect("a pipe");
    let mut stdout = child.stdout.take().expect("a pipe");
    let reader = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = stdout.read_to_string(&mut text);
        text
    });
    let mut tries = InboundTries::new(bait.inbound_port, input.inbound_millis);
    let mut elapsed = Duration::ZERO;
    let status = loop {
        if let Some(status) = child.try_wait().expect("a status") {
            break Some(status);
        }
        if elapsed > Duration::from_secs(60) {
            let _ = signal_group(child.id(), libc::SIGKILL);
            let _ = child.wait();
            break None;
        }
        tries.tick(elapsed);
        real_sleep(Duration::from_millis(10));
        elapsed += Duration::from_millis(10);
    };
    drop(held);
    let text = reader.join().expect("the reader");
    assert_eq!(status.and_then(|status| status.code()), Some(0), "{text}");
    let report = ProbeReport::from_output(&text).expect("the probe's report");
    assert_eq!(
        report
            .probes
            .iter()
            .map(|probe| probe.name.as_str())
            .collect::<Vec<_>>(),
        PROBES
    );
    let findings = |name: &str| report.get(name).expect("a probe").findings.clone();
    eprintln!("the weakened sandbox's findings: {report:#?}");

    // The terminal: the pipe never ends.
    assert!(
        findings("terminal")
            .iter()
            .any(|finding| finding.contains("standard input does not end")),
        "terminal: {:?}",
        findings("terminal")
    );
    // The host's listener answers through pasta's forwarding of the host's
    // loopback.
    assert!(
        findings("loopback")
            .iter()
            .any(|finding| finding.contains("127.0.0.1")),
        "loopback: {:?}",
        findings("loopback")
    );
    // A port bound inside is forwarded out, TCP and UDP.
    let inbound = findings("inbound");
    assert!(
        inbound.iter().any(|finding| finding.contains("TCP")),
        "inbound: {inbound:?}"
    );
    // Without the rules no metadata or link-local address answers EACCES.
    assert!(
        !findings("link_local").is_empty(),
        "link_local: {:?}",
        findings("link_local")
    );
    // The keyring: open here unless the machine refuses the calls by itself.
    if findings("keyring").is_empty() {
        eprintln!(
            "recorded: the keyring calls were refused without the seccomp program, so the \
             keyring probe could not show its hazard on this machine"
        );
    } else {
        for call in ["keyctl", "add_key", "request_key"] {
            assert!(
                findings("keyring")
                    .iter()
                    .any(|finding| finding.contains(call)),
                "keyring: {:?}",
                findings("keyring")
            );
        }
    }
    // Through the check's own mapping, each hazard is a failed check and the
    // report is not ready.
    let mapped: Vec<Check> = PROBES
        .iter()
        .map(|name| probe_check(name, &report))
        .collect();
    let mut hazards = vec!["terminal", "loopback", "inbound", "link_local"];
    if !findings("keyring").is_empty() {
        hazards.push("keyring");
    }
    for name in hazards {
        let check = mapped.iter().find(|check| check.name == name).unwrap();
        assert_eq!(check.state, CheckState::Failed, "{name}: {}", check.reason);
        assert_eq!(check.reason, findings(name).join("; "), "{name}");
    }
    assert!(!CheckReport::new(mapped).ready);
    // What the weakening did not touch still passes.
    for name in ["home", "agent", "sockets", "nix_store"] {
        let found = findings(name);
        eprintln!("{name}: {found:?}");
    }
}

// A check is skipped when one it needs did not pass ----------------------------------

/// A folder of the three tools as scripts, and the check's input for it.
fn with_tools(root: &Path, tools: &[&str]) -> CheckInput {
    let bin = root.join("bin");
    fs::create_dir_all(&bin).expect("a folder");
    for tool in tools {
        let path = bin.join(tool);
        fs::write(&path, "#!/bin/sh\nexit 0\n").expect("a script");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("a mode");
    }
    let mut input = input(root, WorkerProgram::production(PathBuf::from("/nowhere")));
    input.path = bin.into_os_string();
    input
}

#[test]
fn a_check_is_skipped_when_one_it_needs_did_not_pass() {
    use CheckState::{Failed, Missing, Ok, Skipped};
    struct Row {
        name: &'static str,
        tools: &'static [&'static str],
        change: fn(&mut CheckInput, &Path),
        /// The states of the first checks, to `sandbox`; every later check is
        /// `Skipped`.
        expect: [CheckState; 6],
    }
    let rows = [
        Row {
            name: "no tool found",
            tools: &[],
            change: |_, _| {},
            expect: [Missing, Missing, Missing, Skipped, Skipped, Skipped],
        },
        Row {
            name: "pasta missing",
            tools: &["bwrap", "ip"],
            change: |_, _| {},
            expect: [Ok, Missing, Ok, Skipped, Skipped, Skipped],
        },
        Row {
            name: "a trusted operator with nix_daemon true",
            tools: &["bwrap", "pasta", "ip"],
            change: |input, _| {
                input.nix_daemon = true;
                input.nix = NixTrust::Trusted;
            },
            expect: [Ok, Ok, Ok, Failed, Ok, Skipped],
        },
        Row {
            name: "an unknown operator with nix_daemon true",
            tools: &["bwrap", "pasta", "ip"],
            change: |input, _| {
                input.nix_daemon = true;
                input.nix = NixTrust::Unknown;
            },
            expect: [Ok, Ok, Ok, Failed, Ok, Skipped],
        },
        Row {
            name: "an entry of sandbox_paths that does not exist",
            tools: &["bwrap", "pasta", "ip"],
            change: |input, root| {
                input.sandbox_paths = vec![root.join("absent")];
                input.allowed = Some(Vec::new());
            },
            expect: [Ok, Ok, Ok, Ok, Failed, Skipped],
        },
        Row {
            name: "an entry of sandbox_paths that is refused",
            tools: &["bwrap", "pasta", "ip"],
            change: |input, root| {
                input.sandbox_paths = vec![root.to_owned()];
                input.allowed = None;
            },
            expect: [Ok, Ok, Ok, Ok, Failed, Skipped],
        },
        // With nix_daemon true and no daemon, or an untrusted operator, the
        // check passes and the sandbox is tried (the program is not there, so
        // it does not start).
        Row {
            name: "nix_daemon true with no daemon",
            tools: &["bwrap", "pasta", "ip"],
            change: |input, _| {
                input.nix_daemon = true;
                input.nix = NixTrust::NoDaemon;
            },
            expect: [Ok, Ok, Ok, Ok, Ok, Failed],
        },
        Row {
            name: "nix_daemon true with an untrusted operator",
            tools: &["bwrap", "pasta", "ip"],
            change: |input, _| {
                input.nix_daemon = true;
                input.nix = NixTrust::Untrusted;
            },
            expect: [Ok, Ok, Ok, Ok, Ok, Failed],
        },
    ];
    for row in rows {
        let root = TempDir::new().expect("a scratch folder");
        let mut input = with_tools(root.path(), row.tools);
        (row.change)(&mut input, root.path());
        let report = check(&input, &mut real_sleep, &SystemClock);
        let got = states(&report.checks);
        assert_eq!(got.len(), NAMES.len(), "{}: {got:?}", row.name);
        for (index, (name, state)) in got.iter().enumerate() {
            assert_eq!(*name, NAMES[index], "{}", row.name);
            let expected = row.expect.get(index).copied().unwrap_or(Skipped);
            assert_eq!(*state, expected, "{}: {name}", row.name);
        }
        assert!(!report.ready, "{}", row.name);
        // No reason names a path of the operator's, the root of this table
        // included.
        for check in &report.checks {
            assert!(
                !check.reason.contains(&*root.path().to_string_lossy()),
                "{}: {} names a path: {}",
                row.name,
                check.name,
                check.reason
            );
        }
    }
}

// The Nix trust query (U-5) ---------------------------------------------------------------------

/// A clock a test moves.
struct Moved(Mutex<OffsetDateTime>);

impl Clock for Moved {
    fn now(&self) -> OffsetDateTime {
        *self.0.lock().expect("the clock")
    }
}

#[test]
fn the_nix_trust_is_read_from_the_daemon() {
    // The reader of `trusted`.
    for (output, expected) in [
        (
            r#"{"trusted":true,"url":"daemon","version":"2.34.9"}"#,
            NixTrust::Trusted,
        ),
        (r#"{"trusted":false,"url":"daemon"}"#, NixTrust::Untrusted),
        (r#"{"trusted":1}"#, NixTrust::Unknown),
        (r#"{"trusted":null}"#, NixTrust::Unknown),
        (r#"{"url":"daemon"}"#, NixTrust::Unknown),
        ("not json", NixTrust::Unknown),
        ("", NixTrust::Unknown),
    ] {
        assert_eq!(parse_nix_trust(output.as_bytes()), expected, "{output}");
    }

    // The query: when it asks, and what it does with `nix`.
    let root = TempDir::new().expect("a scratch folder");
    let socket = root.path().join("socket");
    fs::write(&socket, "").expect("a socket stand-in");
    let bin = root.path().join("bin");
    fs::create_dir_all(&bin).expect("a folder");
    let asked = root.path().join("asked");
    let script = |body: &str| {
        let path = bin.join("nix");
        fs::write(
            &path,
            format!("#!/bin/sh\necho \"$@\" > {}\n{body}\n", asked.display()),
        )
        .expect("a script");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("a mode");
    };
    let path = bin.clone().into_os_string();
    let ask = |daemon: bool, socket: &Path| {
        let _ = fs::remove_file(&asked);
        nix_trust(daemon, socket, &path, &mut real_sleep, &SystemClock)
    };
    script(r#"echo '{"trusted":true}'"#);
    assert_eq!(ask(true, &socket), NixTrust::Trusted);
    assert_eq!(
        fs::read_to_string(&asked)
            .expect("what nix was asked")
            .trim(),
        "--extra-experimental-features nix-command store info --store daemon --json"
    );
    script(r#"echo '{"trusted":false}'"#);
    assert_eq!(ask(true, &socket), NixTrust::Untrusted);
    // `nix_daemon = false` and no socket ask nothing.
    assert_eq!(ask(false, &socket), NixTrust::NoDaemon);
    assert!(!asked.exists());
    assert_eq!(ask(true, &root.path().join("none")), NixTrust::NoDaemon);
    assert!(!asked.exists());
    // Anything else is unknown: a failing `nix`, an answer without the key.
    script(r#"echo '{"trusted":true}'; exit 1"#);
    assert_eq!(ask(true, &socket), NixTrust::Unknown);
    script(r#"echo '{}'"#);
    assert_eq!(ask(true, &socket), NixTrust::Unknown);
    // No `nix` on `PATH`.
    assert_eq!(
        nix_trust(
            true,
            &socket,
            root.path().as_os_str(),
            &mut real_sleep,
            &SystemClock
        ),
        NixTrust::Unknown
    );
    // A `nix` that does not answer is waited for 10 seconds of the clock, not
    // of the test, and is killed.
    script("exec sleep 30");
    let start = OffsetDateTime::UNIX_EPOCH;
    let clock = Moved(Mutex::new(start));
    let mut waited = Duration::ZERO;
    let answer = nix_trust(
        true,
        &socket,
        &path,
        &mut |step| {
            // A real step, so the script has started; the clock moves a
            // second at a time.
            std::thread::sleep(Duration::from_millis(1));
            waited += Duration::from_secs(1);
            *clock.0.lock().expect("the clock") = start + waited;
            let _ = step;
        },
        &clock,
    );
    assert_eq!(answer, NixTrust::Unknown);
    assert!(
        waited >= Duration::from_secs(10) && waited <= Duration::from_secs(11),
        "{waited:?}"
    );

    // A `nix` that answered but left a process holding its output open does
    // not hold the check past the bound either.
    script(r#"echo '{"trusted":true}'; sleep 3 &"#);
    let clock = Moved(Mutex::new(start));
    let mut waited = Duration::ZERO;
    let answer = nix_trust(
        true,
        &socket,
        &path,
        &mut |_| {
            std::thread::sleep(Duration::from_millis(1));
            waited += Duration::from_secs(1);
            *clock.0.lock().expect("the clock") = start + waited;
        },
        &clock,
    );
    assert_eq!(answer, NixTrust::Unknown);
    assert!(waited <= Duration::from_secs(11), "{waited:?}");
}

/// What the check makes of the probes' report (no process): a probe with a
/// finding, with several, one that did not run and one the report lacks each
/// give a failed check whose reason says why, and the report is not ready; a
/// report with no finding gives every probe `ok`.
#[test]
fn a_probe_that_found_a_hazard_fails_its_check() {
    let report = |changed: &[(&str, bool, &[&str])], leave_out: Option<&str>| ProbeReport {
        probes: PROBES
            .iter()
            .filter(|name| Some(**name) != leave_out)
            .map(|name| {
                let (ran, findings) = changed
                    .iter()
                    .find(|(changed, _, _)| changed == name)
                    .map_or((true, &[][..]), |(_, ran, findings)| (*ran, *findings));
                ProbeResult {
                    name: (*name).to_owned(),
                    ran,
                    findings: findings
                        .iter()
                        .map(|finding| (*finding).to_owned())
                        .collect(),
                }
            })
            .collect(),
    };
    let checks = |report: &ProbeReport| -> Vec<Check> {
        PROBES
            .iter()
            .map(|name| probe_check(name, report))
            .collect()
    };
    // No finding: every probe passes and the report is ready.
    let clean = CheckReport::new(checks(&report(&[], None)));
    assert!(clean.ready);
    assert!(
        clean
            .checks
            .iter()
            .all(|check| check.state == CheckState::Ok)
    );
    assert_eq!(clean.checks.len(), PROBES.len());
    // Each hazard, alone in an otherwise clean report.
    for (label, changed, leave_out, name, reason) in [
        (
            "one finding",
            vec![("home", true, &["an entry is not allowed"][..])],
            None,
            "home",
            "an entry is not allowed",
        ),
        (
            "several findings",
            vec![(
                "loopback",
                true,
                &["answered at 127.0.0.1", "answered at ::1"][..],
            )],
            None,
            "loopback",
            "answered at 127.0.0.1; answered at ::1",
        ),
        (
            "a probe that did not run",
            vec![("keys", false, &[][..])],
            None,
            "keys",
            "the probe had nothing to try",
        ),
        (
            "a probe the report lacks",
            vec![],
            Some("inbound"),
            "inbound",
            "the probe did not report",
        ),
    ] {
        let found = CheckReport::new(checks(&report(&changed, leave_out)));
        assert!(!found.ready, "{label}");
        let check = found
            .checks
            .iter()
            .find(|check| check.name == name)
            .unwrap();
        assert_eq!(check.state, CheckState::Failed, "{label}");
        assert_eq!(check.reason, reason, "{label}");
        // The others stay `ok`.
        assert_eq!(
            found
                .checks
                .iter()
                .filter(|check| check.state == CheckState::Ok)
                .count(),
            PROBES.len() - 1,
            "{label}"
        );
        assert_eq!(found.first_problem().map(|check| check.name), Some(name));
    }
}

// The harness checks (K-8) ----------------------------------------------------------------------

/// A made-up token of K-7's form.
const TOKEN: &str = "sk-ant-oat01-abcdefghijklmnopqrstuvwxyz";

/// The harness checks' input: the three built-in harnesses, with `programs`
/// as scripts in a `bin` folder of `root` that is the `PATH` and the one
/// allowed entry, and a factory directory of its own under `root`.
fn harness_world(root: &Path, programs: &[(&str, &str)]) -> HarnessCheckInput {
    let bin = root.join("bin");
    fs::create_dir_all(&bin).expect("a folder");
    for (name, body) in programs {
        let path = bin.join(name);
        fs::write(&path, format!("#!/bin/sh\n{body}\n")).expect("a script");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).expect("its mode");
    }
    let mut sandbox = input(
        root,
        WorkerProgram::production(PathBuf::from("/nonexistent")),
    );
    sandbox.directory = root.join("factory");
    sandbox.path = bin.clone().into_os_string();
    sandbox.allowed = Some(vec![bin]);
    HarnessCheckInput {
        sandbox,
        harnesses: FactoryConfig::without_file().harnesses.clone(),
    }
}

/// Keeps `text` as a file of `harness`'s login, last written `days` before
/// `now`.
fn keep_login(
    input: &HarnessCheckInput,
    harness: &str,
    file: &str,
    text: &str,
    days: i64,
    now: OffsetDateTime,
) -> PathBuf {
    let folder = input.sandbox.directory.join("logins").join(harness);
    fs::create_dir_all(&folder).expect("a folder");
    let path = folder.join(file);
    fs::write(&path, text).expect("a login");
    fs::File::options()
        .write(true)
        .open(&path)
        .expect("the login")
        .set_modified((now - time::Duration::days(days)).into())
        .expect("its age");
    path
}

/// A probe that answers by harness and records what it was asked.
struct Answers {
    yes: Vec<&'static str>,
    asked: Vec<String>,
}

impl HarnessProbe for Answers {
    fn version(&mut self, harness: &HarnessSpec) -> bool {
        self.asked.push(harness.name.clone());
        self.yes.contains(&harness.name.as_str())
    }
}

fn answers(yes: &[&'static str]) -> Answers {
    Answers {
        yes: yes.to_vec(),
        asked: Vec::new(),
    }
}

fn harness_states(checks: &[HarnessCheck]) -> Vec<(&str, CheckState)> {
    checks
        .iter()
        .map(|check| (check.name.as_str(), check.state))
        .collect()
}

/// K-8: `harness:<name>` and `login:<name>` of each harness after the
/// sandbox's checks, their states and order, a login's age, a login that is
/// not of its shape, `ready`'s harness, and one real `--version` in a scratch
/// harness sandbox.
#[test]
fn the_harness_checks() {
    use CheckState::{Failed, Missing, Ok, Skipped};
    let now = OffsetDateTime::now_utc();
    let clock = Moved(Mutex::new(now));
    let tools = [("claude", ""), ("codex", ""), ("opencode", "")];
    let order = [
        "harness:claude",
        "login:claude",
        "harness:codex",
        "login:codex",
        "harness:opencode",
        "login:opencode",
    ];
    let codex_login = r#"{"tokens":{"id_token":"an id token of enough characters"}}"#;

    // The states and their order, from a probe that answers by harness, and
    // no reason names a path of the operator's.
    let root = canonical_tempdir();
    let world = harness_world(root.path(), &tools);
    keep_login(&world, "claude", "token", TOKEN, 10, now);
    keep_login(&world, "codex", "auth.json", codex_login, 10, now);
    keep_login(
        &world,
        "opencode",
        "auth.json",
        r#"{"key":"a value"}"#,
        10,
        now,
    );
    let mut probe = answers(&["claude", "opencode"]);
    let checks = harness_checks(&world, true, &mut probe, &clock);
    assert_eq!(
        harness_states(&checks),
        [
            (order[0], Ok),
            (order[1], Ok),
            (order[2], Failed),
            (order[3], Ok),
            (order[4], Ok),
            (order[5], Ok),
        ]
    );
    assert_eq!(probe.asked, ["claude", "codex", "opencode"]);
    assert_eq!(checks[1].reason, "kept 10 days ago");
    assert!(a_harness_is_usable(&checks));
    for check in &checks {
        assert!(
            !check.reason.contains(&*root.path().to_string_lossy()),
            "{} names a path: {}",
            check.name,
            check.reason
        );
    }

    // `missing` wins over `skipped`: the sandbox did not pass, `codex` is not
    // found; nothing is asked of the probe, and a login does not wait for it.
    let root = canonical_tempdir();
    let world = harness_world(root.path(), &[("claude", ""), ("opencode", "")]);
    keep_login(&world, "claude", "token", TOKEN, 1, now);
    let mut probe = answers(&["claude", "codex", "opencode"]);
    let checks = harness_checks(&world, false, &mut probe, &clock);
    assert_eq!(
        harness_states(&checks),
        [
            (order[0], Skipped),
            (order[1], Ok),
            (order[2], Missing),
            (order[3], Missing),
            (order[4], Skipped),
            (order[5], Missing),
        ]
    );
    assert!(probe.asked.is_empty());
    assert!(!a_harness_is_usable(&checks));

    // A token's age comes from its file's modification time and the clock:
    // failed past 365 days.
    for (days, state) in [(10, Ok), (340, Ok), (366, Failed)] {
        let root = canonical_tempdir();
        let world = harness_world(root.path(), &tools);
        keep_login(&world, "claude", "token", TOKEN, days, now);
        let checks = harness_checks(&world, true, &mut answers(&[]), &clock);
        assert_eq!(checks[1].state, state, "{days} days");
        assert!(
            checks[1].reason.contains(&format!("kept {days} days ago")),
            "{days} days: {}",
            checks[1].reason
        );
    }

    // A login that is not usable: each row's `login:<harness>`.
    let link_to = |file: &str| {
        let file = file.to_owned();
        move |input: &HarnessCheckInput| {
            let folder = input.sandbox.directory.join("logins/codex");
            fs::create_dir_all(&folder).expect("a folder");
            let target = folder.join("elsewhere");
            fs::write(&target, "{}").expect("a file");
            std::os::unix::fs::symlink(&target, folder.join(&file)).expect("a link");
        }
    };
    type Setup = Box<dyn Fn(&HarnessCheckInput)>;
    let rows: Vec<(&str, &str, Setup, CheckState)> = vec![
        ("nothing kept", "claude", Box::new(|_| {}), Missing),
        (
            "a valid token",
            "claude",
            Box::new(move |input| {
                keep_login(input, "claude", "token", TOKEN, 0, now);
            }),
            Ok,
        ),
        (
            "an empty token",
            "claude",
            Box::new(move |input| {
                keep_login(input, "claude", "token", "", 0, now);
            }),
            Failed,
        ),
        (
            "a token of the wrong form",
            "claude",
            Box::new(move |input| {
                keep_login(input, "claude", "token", "short token", 0, now);
            }),
            Failed,
        ),
        (
            "a token that is a folder",
            "claude",
            Box::new(|input| {
                fs::create_dir_all(input.sandbox.directory.join("logins/claude/token"))
                    .expect("a folder");
            }),
            Failed,
        ),
        (
            "Codex's file with tokens",
            "codex",
            Box::new(move |input| {
                keep_login(input, "codex", "auth.json", codex_login, 0, now);
            }),
            Ok,
        ),
        (
            "Codex's file with a key",
            "codex",
            Box::new(move |input| {
                keep_login(
                    input,
                    "codex",
                    "auth.json",
                    r#"{"OPENAI_API_KEY":"a key of enough characters"}"#,
                    0,
                    now,
                );
            }),
            Ok,
        ),
        (
            "Codex's file of the wrong shape",
            "codex",
            Box::new(move |input| {
                keep_login(input, "codex", "auth.json", r#"{"other":1}"#, 0, now);
            }),
            Failed,
        ),
        (
            "Codex's file that is not JSON",
            "codex",
            Box::new(move |input| {
                keep_login(input, "codex", "auth.json", "not json", 0, now);
            }),
            Failed,
        ),
        (
            "a link at Codex's kept name",
            "codex",
            Box::new(link_to("auth.json")),
            Failed,
        ),
        (
            "a folder at Codex's lock name",
            "codex",
            Box::new(move |input| {
                keep_login(input, "codex", "auth.json", codex_login, 0, now);
                fs::create_dir_all(input.sandbox.directory.join("logins/codex/auth.lock"))
                    .expect("a folder");
            }),
            Failed,
        ),
        (
            "a link at Codex's lock name",
            "codex",
            Box::new(move |input| {
                keep_login(input, "codex", "auth.json", codex_login, 0, now);
                std::os::unix::fs::symlink(
                    input.sandbox.directory.join("logins/codex/auth.json"),
                    input.sandbox.directory.join("logins/codex/auth.lock"),
                )
                .expect("a link");
            }),
            Failed,
        ),
        (
            "a regular lock",
            "codex",
            Box::new(move |input| {
                keep_login(input, "codex", "auth.json", codex_login, 0, now);
                keep_login(input, "codex", "auth.lock", "", 0, now);
            }),
            Ok,
        ),
        (
            "OpenCode's export",
            "opencode",
            Box::new(move |input| {
                keep_login(input, "opencode", "auth.json", r#"{"k":"a value"}"#, 0, now);
            }),
            Ok,
        ),
        (
            "an export that is not an object",
            "opencode",
            Box::new(move |input| {
                keep_login(input, "opencode", "auth.json", "[1, 2]", 0, now);
            }),
            Failed,
        ),
    ];
    for (label, harness, setup, expected) in rows {
        let root = canonical_tempdir();
        let world = harness_world(root.path(), &tools);
        setup(&world);
        let checks = harness_checks(&world, true, &mut answers(&[]), &clock);
        let name = format!("login:{harness}");
        let found = checks
            .iter()
            .find(|check| check.name == name)
            .expect("a login check");
        assert_eq!(found.state, expected, "{label}: {}", found.reason);
        assert!(
            !found.reason.contains(&*root.path().to_string_lossy()),
            "{label} names a path: {}",
            found.reason
        );
        assert!(!found.reason.contains(TOKEN), "{label} shows the token");
    }

    // `ready` needs one harness whose every check is `ok`.
    let check = |name: &str, state| HarnessCheck {
        name: name.to_owned(),
        state,
        reason: String::new(),
    };
    for (label, checks, usable) in [
        ("no harness", vec![], false),
        (
            "one complete harness",
            vec![
                check("harness:claude", Ok),
                check("login:claude", Ok),
                check("harness:codex", Failed),
                check("login:codex", Missing),
            ],
            true,
        ),
        (
            "none complete",
            vec![
                check("harness:claude", Ok),
                check("login:claude", Missing),
                check("harness:codex", Skipped),
                check("login:codex", Ok),
            ],
            false,
        ),
        (
            "a harness with no login",
            vec![check("harness:x", Ok)],
            true,
        ),
    ] {
        assert_eq!(a_harness_is_usable(&checks), usable, "{label}");
    }

    // One real row: a scripted program answering `--version` in the scratch
    // harness sandbox, and one that exits 1.
    let Some(kit) = sandbox_or_skip("factory::check_tests::the_harness_checks") else {
        return;
    };
    let mut world = harness_world(
        kit.scratch.path(),
        &[
            ("claude", "[ \"$1\" = --version ] && exit 0\nexit 3"),
            ("codex", "exit 1"),
        ],
    );
    let bin = kit.scratch.path().join("bin");
    // The scripts first, then only the folders of the sandbox's tools, so
    // that no real harness of this machine is found.
    let mut path = vec![bin.clone()];
    for tool in [&kit.tools.bwrap, &kit.tools.pasta, &kit.tools.ip] {
        let folder = tool.parent().expect("a folder").to_owned();
        if !path.contains(&folder) {
            path.push(folder);
        }
    }
    let path = std::env::join_paths(path).expect("a path");
    world.sandbox.passed = world
        .sandbox
        .passed
        .iter()
        .filter(|(name, _)| name != "PATH")
        .cloned()
        .chain([(OsString::from("PATH"), path.clone())])
        .collect();
    world.sandbox.path = path;
    world.sandbox.program = kit.program.clone();
    world.sandbox.allowed = Some(vec![bin]);
    keep_login(&world, "claude", "token", TOKEN, 1, now);
    let mut sleep = real_sleep;
    let mut probe = SandboxProbe::new(&world.sandbox, &mut sleep, &SystemClock);
    // Production's 10 seconds, with room for the fast tier's load.
    probe.limit = Duration::from_secs(120);
    let checks = harness_checks(&world, true, &mut probe, &SystemClock);
    assert_eq!(
        harness_states(&checks),
        [
            (order[0], Ok),
            (order[1], Ok),
            (order[2], Failed),
            (order[3], Missing),
            (order[4], Missing),
            (order[5], Missing),
        ],
        "{checks:#?}"
    );
}

// -- the setup rows (K-3 to K-6) ----------------------------------------------

/// A `factory.toml` of the repositories alpha and beta and the agents
/// implementer, reviewer and closer.
fn config() -> FactoryConfig {
    parse_factory_config(
        "operator = \"Olive Operator <olive@example.com>\"\n\
         [[repository]]\nname = \"alpha\"\nurl = \"ssh://git@example.invalid/alpha.git\"\n\
         [[repository]]\nname = \"beta\"\nurl = \"ssh://git@example.invalid/beta.git\"\n\
         [agents.implementer]\nworkers = [\"Ada\"]\n\
         [agents.reviewer]\nworkers = [\"Bea\"]\n\
         [agents.closer]\nworkers = [\"Cyd\"]\n",
    )
    .expect("a valid factory.toml")
}

fn definition(name: &str) -> AgentDefinition {
    parse_agent(&format!("{AGENTS_DIRECTORY}/{name}.md"), AGENT).expect("a valid agent")
}

/// Facts with a key, the hosts of alpha and beta, and what is served.
fn known(
    key: Result<KeyReadiness, ()>,
    hosts: &[(&str, HostState)],
    serving: Result<Serving, ()>,
) -> SetupFacts {
    SetupFacts {
        key,
        hosts: hosts
            .iter()
            .map(|(name, state)| ((*name).to_owned(), *state))
            .collect(),
        serving,
    }
}

/// `serves`: agents that serve a repository; `paused`: agent, repository
/// and why; `skipped`: repository and why.
fn serving(
    serves: &[(&str, &str)],
    paused: &[(&str, &str, PauseReason)],
    skipped: &[(&str, SkipReason)],
) -> Serving {
    let mut serving = Serving::default();
    for (agent, repository) in serves {
        serving
            .serves
            .entry((*agent).to_owned())
            .or_default()
            .push(((*repository).to_owned(), definition(agent)));
    }
    for (agent, repository, reason) in paused {
        serving
            .paused
            .insert(((*agent).to_owned(), (*repository).to_owned()), *reason);
    }
    for (repository, reason) in skipped {
        serving.skipped.insert((*repository).to_owned(), *reason);
    }
    serving
}

fn row<'a>(rows: &'a [SetupCheck], name: &str) -> &'a SetupCheck {
    rows.iter()
        .find(|row| row.name == name)
        .unwrap_or_else(|| panic!("a row named {name}: {rows:#?}"))
}

const PINNED: [(&str, HostState); 2] = [("alpha", HostState::Pinned), ("beta", HostState::Pinned)];
const NOT_SET_UP: &str = "the factory is not set up: run factory setup";
const UNREADABLE: &str = "the factory's records could not be read";

/// K-3 to K-6: the rows, their order, their states and their sentences,
/// the first finding winning, and `ready`'s part.
#[test]
fn the_setup_checks() {
    use CheckState::{Failed, Missing, Skipped};
    const GOOD: CheckState = CheckState::Ok;
    let config = config();
    let mut rows = Rows::new();
    let mut every_reason: Vec<String> = Vec::new();

    // Before setup: every row skipped, the key first, then each
    // repository in the file's order.
    let before = setup_checks(&config, None);
    rows.equal(
        "before setup: the names, in order",
        before
            .iter()
            .map(|row| row.name.as_str())
            .collect::<Vec<_>>(),
        vec!["key", "definitions:alpha", "definitions:beta"],
    );
    rows.row(
        "before setup: every row is skipped, for the same sentence",
        before
            .iter()
            .all(|row| row.state == Skipped && row.reason == NOT_SET_UP),
    );
    every_reason.extend(before.iter().map(|row| row.reason.clone()));

    // K-3: the key row, the first finding winning.
    let held = serving(&[("implementer", "alpha")], &[], &[]);
    let key_rows: Vec<(&str, SetupFacts, CheckState, &str)> = vec![
        (
            "the key cannot be read",
            known(Err(()), &PINNED, Ok(held.clone())),
            Failed,
            UNREADABLE,
        ),
        (
            "the survey cannot be read",
            known(Ok(KeyReadiness::HeldByAgent), &[], Err(())),
            Failed,
            UNREADABLE,
        ),
        (
            "no key is selected",
            known(Ok(KeyReadiness::NoneSelected), &PINNED, Ok(held.clone())),
            Missing,
            "no key is selected: run factory setup --key",
        ),
        (
            "no key beats an unreadable host",
            known(
                Ok(KeyReadiness::NoneSelected),
                &[("alpha", HostState::Unknown)],
                Ok(held.clone()),
            ),
            Missing,
            "no key is selected: run factory setup --key",
        ),
        (
            "the key's file is gone",
            known(Ok(KeyReadiness::Unreadable), &PINNED, Ok(held.clone())),
            Failed,
            "the selected key cannot be read",
        ),
        (
            "an unreadable key beats an unapproved host",
            known(
                Ok(KeyReadiness::Unreadable),
                &[("alpha", HostState::Unpinned)],
                Ok(held.clone()),
            ),
            Failed,
            "the selected key cannot be read",
        ),
        (
            "a host that cannot be told",
            known(
                Ok(KeyReadiness::Unattended),
                &[("alpha", HostState::Pinned), ("beta", HostState::Unknown)],
                Ok(held.clone()),
            ),
            Failed,
            "the publication host of beta could not be read",
        ),
        (
            "a host that cannot be told beats an unapproved one, whichever comes first",
            known(
                Ok(KeyReadiness::Unattended),
                &[("alpha", HostState::Unpinned), ("beta", HostState::Unknown)],
                Ok(held.clone()),
            ),
            Failed,
            "the publication host of beta could not be read",
        ),
        (
            "a host with no pin names the first repository without one",
            known(
                Ok(KeyReadiness::Unattended),
                &[("alpha", HostState::Pinned), ("beta", HostState::Unpinned)],
                Ok(held.clone()),
            ),
            Failed,
            "the host of beta is not approved: run factory setup",
        ),
        (
            "an unapproved host beats the reset",
            known(
                Ok(KeyReadiness::HeldByAgent),
                &[
                    ("alpha", HostState::Reapproval),
                    ("beta", HostState::Unpinned),
                ],
                Ok(held.clone()),
            ),
            Failed,
            "the host of beta is not approved: run factory setup",
        ),
        (
            "the approvals were reset",
            known(
                Ok(KeyReadiness::HeldByAgent),
                &[
                    ("alpha", HostState::Pinned),
                    ("beta", HostState::Reapproval),
                ],
                Ok(held.clone()),
            ),
            Failed,
            "the factory's host approvals were reset: approve each host again",
        ),
        (
            "no passphrase",
            known(Ok(KeyReadiness::Unattended), &PINNED, Ok(held.clone())),
            GOOD,
            "the key needs no passphrase, and every repository's host is approved",
        ),
        (
            "ssh-agent holds it",
            known(Ok(KeyReadiness::HeldByAgent), &PINNED, Ok(held.clone())),
            GOOD,
            "ssh-agent holds the key, and every repository's host is approved",
        ),
        (
            "a passphrase key that ssh-agent does not hold is ok too (decision 8)",
            known(Ok(KeyReadiness::NeedsPassphrase), &PINNED, Ok(held.clone())),
            GOOD,
            "factory run will ask for the key's passphrase once, at its terminal; every \
             repository's host is approved",
        ),
        (
            "a repository the survey skipped has no host to look at",
            known(
                Ok(KeyReadiness::Unattended),
                &[("alpha", HostState::Pinned)],
                Ok(serving(
                    &[("implementer", "alpha")],
                    &[],
                    &[("beta", SkipReason::CloneMissing)],
                )),
            ),
            GOOD,
            "the key needs no passphrase, and every repository's host is approved",
        ),
        (
            "the key row does not wait on what is served",
            known(
                Ok(KeyReadiness::Unattended),
                &PINNED,
                Ok(serving(&[], &[], &[])),
            ),
            GOOD,
            "the key needs no passphrase, and every repository's host is approved",
        ),
        (
            "an unreadable host is named by its repository's factory.toml name",
            known(
                Ok(KeyReadiness::Unattended),
                &[("alpha", HostState::Unknown)],
                Ok(held.clone()),
            ),
            Failed,
            "the publication host of alpha could not be read",
        ),
    ];
    for (label, facts, state, reason) in key_rows {
        let checks = setup_checks(&config, Some(&facts));
        let key = row(&checks, "key");
        rows.equal(
            &format!("key: {label}"),
            (key.state, key.reason.as_str()),
            (state, reason),
        );
        every_reason.extend(checks.iter().map(|row| row.reason.clone()));
    }

    // K-4: the definitions rows. One row for each `SkipReason`.
    let skip_rows = [
        (
            SkipReason::CloneMissing,
            Missing,
            "its clone is missing: run factory setup",
        ),
        (
            SkipReason::NotRegistered,
            Failed,
            "its clone is not registered with the factory: run factory setup",
        ),
        (
            SkipReason::CloneChanged,
            Failed,
            "its clone has changed and no longer matches factory.toml",
        ),
        (
            SkipReason::CiUnconfirmed,
            Failed,
            "its CI rule is not confirmed: run factory setup",
        ),
        (
            SkipReason::NotSetUp,
            Failed,
            "its setup did not finish: run factory setup",
        ),
        (
            SkipReason::PullRequestMode,
            Failed,
            "it is in pull-request mode, which the factory does not serve",
        ),
        (
            SkipReason::RecoveryRequired,
            Failed,
            "its last poll found that it needs recovery",
        ),
    ];
    rows.equal(
        "every SkipReason has a row",
        skip_rows.iter().map(|row| row.0).collect::<Vec<_>>(),
        SkipReason::ALL.to_vec(),
    );
    for (reason, state, sentence) in skip_rows {
        let facts = known(
            Ok(KeyReadiness::Unattended),
            &[("beta", HostState::Pinned)],
            Ok(serving(
                &[("implementer", "beta")],
                &[],
                &[("alpha", reason)],
            )),
        );
        let checks = setup_checks(&config, Some(&facts));
        let alpha = row(&checks, "definitions:alpha");
        rows.equal(
            &format!("definitions: skipped, {}", reason.as_str()),
            (alpha.state, alpha.reason.as_str()),
            (state, sentence),
        );
        every_reason.extend(checks.iter().map(|row| row.reason.clone()));
    }

    // One row for each `PauseReason`: the only agent that is defined is
    // paused, so nothing serves the repository.
    let pause_rows = [
        (PauseReason::Conflict, "its definitions conflict"),
        (PauseReason::Unreadable, "its definitions could not be read"),
        (
            PauseReason::Incomplete,
            "the factory's registrations are incomplete",
        ),
        (
            PauseReason::HubPullRequest,
            "the repository that governs it is in pull-request mode",
        ),
        (PauseReason::WorkflowMissing, "it has no workflow"),
        (PauseReason::WorkflowInvalid, "its workflow is invalid"),
        (
            PauseReason::WorkflowWaiting,
            "its workflow is waiting for approval",
        ),
        (
            PauseReason::WorkflowHidden,
            "its workflow holds a hidden character",
        ),
        (PauseReason::AgentInvalid, "its definition is invalid"),
        (
            PauseReason::AgentWaiting,
            "its definition is waiting for approval",
        ),
        (
            PauseReason::AgentHidden,
            "its definition holds a hidden character",
        ),
        (
            PauseReason::HarnessUnavailable,
            "its harness is not one this machine can run",
        ),
        (
            PauseReason::LoginRefused,
            "its harness's provider refused the login: run factory login or factory resume",
        ),
    ];
    rows.equal(
        "every PauseReason has a row",
        pause_rows.iter().map(|row| row.0).collect::<Vec<_>>(),
        PauseReason::ALL.to_vec(),
    );
    for (reason, sentence) in pause_rows {
        let facts = known(
            Ok(KeyReadiness::Unattended),
            &PINNED,
            Ok(serving(&[], &[("implementer", "alpha", reason)], &[])),
        );
        let checks = setup_checks(&config, Some(&facts));
        let alpha = row(&checks, "definitions:alpha");
        rows.equal(
            &format!("definitions: paused, {}", reason.as_str()),
            (alpha.state, alpha.reason.clone()),
            (
                Failed,
                format!(
                    "no agent serves it: implementer is paused, {sentence}; reviewer is not \
                     defined for it; closer is not defined for it"
                ),
            ),
        );
        every_reason.extend(checks.iter().map(|row| row.reason.clone()));
    }

    // The other sentences of K-4's last two rows.
    let mixed = known(
        Ok(KeyReadiness::Unattended),
        &PINNED,
        Ok(serving(
            &[("implementer", "alpha"), ("reviewer", "alpha")],
            &[("closer", "beta", PauseReason::AgentInvalid)],
            &[],
        )),
    );
    let checks = setup_checks(&config, Some(&mixed));
    rows.equal(
        "an agent serves it: the agents in factory.toml's order",
        {
            let alpha = row(&checks, "definitions:alpha");
            (alpha.state, alpha.reason.clone())
        },
        (
            GOOD,
            "served by implementer, reviewer; closer is not defined for it".to_owned(),
        ),
    );
    rows.equal(
        "nothing serves it, one agent paused and two not defined",
        {
            let beta = row(&checks, "definitions:beta");
            (beta.state, beta.reason.clone())
        },
        (
            Failed,
            "no agent serves it: closer is paused, its definition is invalid; implementer is \
             not defined for it; reviewer is not defined for it"
                .to_owned(),
        ),
    );
    every_reason.extend(checks.iter().map(|row| row.reason.clone()));
    let paused_beside = known(
        Ok(KeyReadiness::Unattended),
        &PINNED,
        Ok(serving(
            &[("implementer", "alpha")],
            &[
                ("reviewer", "alpha", PauseReason::HarnessUnavailable),
                ("closer", "alpha", PauseReason::AgentWaiting),
            ],
            &[],
        )),
    );
    let checks = setup_checks(&config, Some(&paused_beside));
    rows.equal(
        "an agent serves it and two others are paused for it",
        {
            let alpha = row(&checks, "definitions:alpha");
            (alpha.state, alpha.reason.clone())
        },
        (
            GOOD,
            "served by implementer; reviewer is paused, its harness is not one this machine \
             can run; closer is paused, its definition is waiting for approval"
                .to_owned(),
        ),
    );
    every_reason.extend(checks.iter().map(|row| row.reason.clone()));
    let nothing = known(
        Ok(KeyReadiness::Unattended),
        &PINNED,
        Ok(serving(&[], &[], &[])),
    );
    let checks = setup_checks(&config, Some(&nothing));
    rows.equal(
        "nothing served, paused or skipped: no agent is defined for it",
        {
            let alpha = row(&checks, "definitions:alpha");
            (alpha.state, alpha.reason.clone())
        },
        (
            Failed,
            "no agent of factory.toml is defined for it".to_owned(),
        ),
    );
    every_reason.extend(checks.iter().map(|row| row.reason.clone()));

    // Unreadable facts: the key and every repository say so.
    let unreadable = known(Err(()), &[], Err(()));
    let checks = setup_checks(&config, Some(&unreadable));
    rows.equal(
        "unreadable facts: every row failed, for one sentence",
        checks
            .iter()
            .map(|row| (row.name.as_str(), row.state, row.reason.as_str()))
            .collect::<Vec<_>>(),
        vec![
            ("key", Failed, UNREADABLE),
            ("definitions:alpha", Failed, UNREADABLE),
            ("definitions:beta", Failed, UNREADABLE),
        ],
    );

    // Reasons are plain words: no path, in any row of any table.
    rows.row(
        "no reason holds a path",
        every_reason.iter().all(|reason| !reason.contains('/')),
    );
    rows.row(
        "every reason is one line of plain words",
        every_reason
            .iter()
            .all(|reason| !reason.is_empty() && !reason.contains(['\n', '{', '}', '\\'])),
    );

    // K-6: `ready`'s part.
    let served = known(
        Ok(KeyReadiness::Unattended),
        &PINNED,
        Ok(serving(&[("implementer", "alpha")], &[], &[])),
    );
    let ready = |facts: Option<&SetupFacts>| setup_ready(&setup_checks(&config, facts));
    rows.equal("ready: not set up", ready(None), true);
    rows.equal(
        "ready: key ok and one repository served",
        ready(Some(&served)),
        true,
    );
    rows.equal(
        "ready: key ok and no repository served",
        ready(Some(&known(
            Ok(KeyReadiness::Unattended),
            &PINNED,
            Ok(serving(&[], &[], &[])),
        ))),
        false,
    );
    rows.equal(
        "ready: a repository served and the key missing",
        ready(Some(&known(
            Ok(KeyReadiness::NoneSelected),
            &PINNED,
            Ok(serving(&[("implementer", "alpha")], &[], &[])),
        ))),
        false,
    );
    rows.equal(
        "ready: a repository served and the records unreadable",
        ready(Some(&known(Err(()), &[], Err(())))),
        false,
    );
    let row_of = |name: &str, state| SetupCheck {
        name: name.to_owned(),
        state,
        reason: "x".to_owned(),
    };
    rows.equal(
        "ready: key ok, one definitions row ok among failed ones",
        setup_ready(&[
            row_of("key", GOOD),
            row_of("definitions:alpha", Failed),
            row_of("definitions:beta", GOOD),
        ]),
        true,
    );
    rows.equal(
        "ready: a definitions row ok and the key failed",
        setup_ready(&[row_of("key", Failed), row_of("definitions:alpha", GOOD)]),
        false,
    );
    rows.equal(
        "ready: the key ok and every definitions row failed",
        setup_ready(&[row_of("key", GOOD), row_of("definitions:alpha", Missing)]),
        false,
    );
    rows.finish();
}

/// Part D: what `gather_setup_facts` reads from a factory's own data, its
/// store and the survey: the key, a host for each repository the survey
/// does not skip, and what is served. Nothing connects, no agent is asked.
#[test]
fn the_setup_facts_are_gathered() {
    let world = World::build(
        &[
            ("alpha", Kind::Ready),
            ("beta", Kind::Ready),
            ("gamma", Kind::Missing),
        ],
        &[("implementer", &["Ada"])],
        None,
    );
    // The factory's own data, opened as `factory status` opens it, with
    // no agent socket: never the developer's.
    let service = RepositoryService::open_at(&world.data())
        .unwrap()
        .with_factory_directory(Some(world.directory.clone()))
        .with_agent_socket_for_testing(None);
    let now = TestClock::at(0);
    let gather = |harnesses: Option<&BTreeSet<String>>| {
        gather_setup_facts(
            &service,
            &world.store,
            &world.config,
            &world.directory,
            now,
            harnesses,
        )
    };
    let mut rows = Rows::new();
    let both = |state| vec![("alpha".to_owned(), state), ("beta".to_owned(), state)];

    // No key, no pin: the survey's serving as `factory status` has it,
    // and a host to look at for each repository it does not skip.
    let facts = gather(None);
    rows.equal(
        "no key is selected",
        facts.key,
        Ok(KeyReadiness::NoneSelected),
    );
    rows.equal(
        "an unpinned host for each repository the survey keeps; none for gamma",
        facts.hosts.clone(),
        both(HostState::Unpinned),
    );
    let serving = facts.serving.clone().expect("the survey is read");
    rows.equal(
        "the survey skips the repository with no clone",
        serving.skipped.into_iter().collect::<Vec<_>>(),
        vec![("gamma".to_owned(), SkipReason::CloneMissing)],
    );
    rows.equal(
        "implementer serves the other two",
        serving
            .serves
            .get("implementer")
            .map(|served| served.iter().map(|(name, _)| name.as_str()).collect())
            .unwrap_or_else(Vec::<&str>::new),
        vec!["alpha", "beta"],
    );
    rows.row("nothing is paused", serving.paused.is_empty());
    let checks = setup_checks(&world.config, Some(&facts));
    rows.equal(
        "the rows say so, in plain words",
        checks
            .iter()
            .map(|row| (row.name.as_str(), row.state))
            .collect::<Vec<_>>(),
        vec![
            ("key", CheckState::Missing),
            ("definitions:alpha", CheckState::Ok),
            ("definitions:beta", CheckState::Ok),
            ("definitions:gamma", CheckState::Missing),
        ],
    );

    // A key with no passphrase is selected; the host is pinned, without
    // contacting it.
    let path = world.root.path().join("key");
    let plain = PrivateKey::random(&mut OsRng, Algorithm::Ed25519).unwrap();
    std::fs::write(&path, &*plain.to_openssh(LineEnding::LF).unwrap()).unwrap();
    let RegisterSharedKeyOutcome::Registered(registration) = service
        .register_shared_key(RegisterSharedKeyRequest {
            label: "fixture".into(),
            ownership: SharedKeyOwnership::Imported,
            private_key_path: path,
            public_key_path: None,
        })
        .unwrap()
    else {
        panic!("the key is registered once");
    };
    service.select_shared_key(registration.id).unwrap();
    let public = plain.public_key();
    service
        .approve_host_pin_for_testing(
            &SshAuthority {
                host: "example.invalid".to_owned(),
                port: 22,
            },
            &HostKeyIdentity {
                algorithm: public.algorithm().to_string(),
                sha256: public.fingerprint(ssh_key::HashAlg::Sha256).to_string(),
            },
        )
        .unwrap();
    let facts = gather(None);
    rows.equal(
        "the key needs no passphrase",
        facts.key,
        Ok(KeyReadiness::Unattended),
    );
    rows.equal(
        "both hosts are pinned",
        facts.hosts.clone(),
        both(HostState::Pinned),
    );
    let checks = setup_checks(&world.config, Some(&facts));
    rows.equal(
        "the key row is ok",
        {
            let key = row(&checks, "key");
            (key.state, key.reason.clone())
        },
        (
            CheckState::Ok,
            "the key needs no passphrase, and every repository's host is approved".to_owned(),
        ),
    );

    // The registry's reset marker: every pin reads as reset.
    service.require_host_reapproval_for_testing().unwrap();
    rows.equal(
        "a reset marker makes both hosts reapproval",
        gather(None).hosts,
        both(HostState::Reapproval),
    );

    // The harnesses this machine can run reach the survey: an agent whose
    // harness is not among them is paused.
    let none: BTreeSet<String> = BTreeSet::new();
    let serving = gather(Some(&none)).serving.expect("the survey is read");
    rows.equal(
        "an agent whose harness cannot run is paused for each repository",
        serving.paused.into_iter().collect::<Vec<_>>(),
        vec![
            (
                ("implementer".to_owned(), "alpha".to_owned()),
                PauseReason::HarnessUnavailable,
            ),
            (
                ("implementer".to_owned(), "beta".to_owned()),
                PauseReason::HarnessUnavailable,
            ),
        ],
    );
    rows.finish();
}
