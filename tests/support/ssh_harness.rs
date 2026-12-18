//! A real main must bootstrap before this runner creates any threads.
#![allow(dead_code)]
#[path = "ssh_signals.rs"]
pub(crate) mod signals;
use super::ssh_remote::{FixtureError, fixed};
use std::{
    io::Read,
    process::{Command, Stdio},
    time::{Duration, Instant},
};
static SHORT_PATHS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// The target's case names, set in each case child before its case runs, so
/// `runner_options_regression` can compare the runner's list with them.
static CASES: std::sync::OnceLock<Vec<&'static str>> = std::sync::OnceLock::new();
/// Set on every runner `runner_options_regression` starts. Such a runner
/// lists and parses but never runs a case, so a broken filter cannot make the
/// check start itself again, and again: the watchdog stops only its own child.
const RUNNER_CHECK: &str = "MANYHANDS_SSH_RUNNER_CHECK";

/// Call only from the real main before creating threads, including test workers.
///
/// # Safety
/// The caller owns the same pre-thread contract as the production initializer.
pub unsafe fn initialize() -> Result<(), FixtureError> {
    // SAFETY: delegated by this function's caller, before any thread exists.
    unsafe {
        fixed(crate::runtime::initialize_git_transport_before_threads())?;
        assert!(crate::runtime::git_transport_initialized());
        assert_eq!(
            fixed(git2::opts::get_server_connect_timeout_in_milliseconds())?,
            10_000
        );
        assert_eq!(
            fixed(git2::opts::get_server_timeout_in_milliseconds())?,
            30_000
        );
        fixed(crate::runtime::initialize_git_transport_before_threads())?;
        if let Some(home) = std::env::var_os("MANYHANDS_SSH_TEST_HOME") {
            for level in [
                git2::ConfigLevel::System,
                git2::ConfigLevel::Global,
                git2::ConfigLevel::XDG,
                git2::ConfigLevel::ProgramData,
            ] {
                fixed(git2::opts::set_search_path(
                    level,
                    std::path::Path::new(&home),
                ))?;
            }
        }
    }
    Ok(())
}

pub type Case = (&'static str, fn() -> Result<(), FixtureError>);

pub fn run(cases: &[Case]) {
    run_mode(cases, &[], false);
}

/// Controls are child-only negative probes, never ordinary passing cases.
pub fn run_with_output_privacy(cases: &[Case], controls: &[Case]) {
    run_mode(cases, controls, true);
}

/// Context worktrees contain another full canonical path beneath a ULID.
/// Select short runner-owned paths for this target and its isolated controls.
pub fn run_with_short_output_privacy(cases: &[Case], controls: &[Case]) {
    SHORT_PATHS.store(true, std::sync::atomic::Ordering::SeqCst);
    run_mode(cases, controls, true);
}

fn run_mode(cases: &[Case], controls: &[Case], output_privacy: bool) {
    std::panic::set_hook(Box::new(|info| {
        eprintln!("SSH fixture assertion failed");
        if let Some(location) = info.location() {
            observation(&[location.line() as u128]);
        }
    }));
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|arg| arg == "--ssh-case") {
        let Some((_, case)) = cases
            .iter()
            .chain(controls)
            .find(|(name, _)| Some(*name) == args.get(1).map(String::as_str))
        else {
            std::process::exit(2)
        };
        let _ = CASES.set(cases.iter().map(|(name, _)| *name).collect());
        let ok = std::panic::catch_unwind(|| signals::run_case(*case))
            .is_ok_and(|result| result.is_ok());
        if !ok {
            eprintln!("SSH fixture case failed");
            std::process::exit(1);
        }
        return;
    }
    let options = match parse_options(&args) {
        Ok(options) => options,
        Err(_) => {
            eprintln!("unsupported SSH runner options");
            std::process::exit(2);
        }
    };
    let filter = options.filter.as_ref();
    let selected: Vec<_> = cases
        .iter()
        .map(|(name, _)| *name)
        .filter(|name| {
            filter.is_none_or(|filter| {
                if options.exact {
                    name == filter
                } else {
                    name.contains(filter.as_str())
                }
            })
        })
        .collect();
    // nextest's custom-harness protocol: the list is `<case>: test` lines
    // only, and no case is ignored, so `--ignored` lists and runs none.
    if options.list {
        if !options.ignored {
            for name in &selected {
                println!("{name}: test");
            }
        }
        return;
    }
    if options.ignored {
        println!("0 SSH cases passed");
        return;
    }
    // Cargo passes one filter to every binary, so outside nextest a name this
    // target lacks matches nothing and passes, as in libtest. nextest asks
    // for one listed case by its exact name: a miss must not pass.
    if selected.is_empty() && options.exact && std::env::var_os("NEXTEST").is_some() {
        eprintln!("no SSH case is named {}", filter.map_or("", String::as_str));
        std::process::exit(1);
    }
    if !selected.is_empty() && std::env::var_os(RUNNER_CHECK).is_some() {
        eprintln!("a checked SSH runner runs no case");
        std::process::exit(3);
    }
    let mut count = 0;
    let mut failed = 0;
    for name in selected {
        let result = if output_privacy {
            run_isolated_with_output_privacy(name).map_err(|_| FixtureError)
        } else {
            run_isolated(name)
        };
        // Each case runs in its own child and temporary root, so one failure
        // cannot contaminate later cases; run them all, then fail the target.
        if result.is_err() {
            eprintln!("test {name} ... FAILED (isolated child or watchdog failure)");
            failed += 1;
            continue;
        }
        println!("test {name} ... ok");
        count += 1;
    }
    println!("{count} SSH cases passed");
    if failed > 0 {
        eprintln!("{failed} SSH cases failed");
        std::process::exit(1);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IsolationFailure {
    Fixture,
    Child,
    ProbeInventory,
    OutputPrivacy,
}
impl From<FixtureError> for IsolationFailure {
    fn from(_: FixtureError) -> Self {
        Self::Fixture
    }
}
pub fn run_isolated(case: &str) -> Result<(), FixtureError> {
    capture_isolated(case, false).map_err(|_| FixtureError)
}
pub fn run_isolated_with_output_privacy(case: &str) -> Result<(), IsolationFailure> {
    capture_isolated(case, true)
}
fn capture_isolated(case: &str, output_privacy: bool) -> Result<(), IsolationFailure> {
    let short = SHORT_PATHS.load(std::sync::atomic::Ordering::SeqCst);
    let isolation = fixed(
        tempfile::Builder::new()
            .prefix(if short {
                "i"
            } else {
                "manyhands isolated SSH "
            })
            .tempdir(),
    )?;
    let home = isolation.path().join(if short { "h" } else { "home" });
    let data = isolation
        .path()
        .join(if short { "d" } else { "application data" });
    let temporary = isolation.path().join(if short { "t" } else { "fixtures" });
    for directory in [&home, &data, &temporary] {
        fixed(std::fs::create_dir(directory))?;
    }
    fixed(std::fs::write(
        home.join(".gitconfig"),
        "[credential]\n\thelper = !exit 97\n",
    ))?;
    fixed(std::fs::create_dir(home.join(".ssh")))?;
    fixed(std::fs::write(
        home.join(".ssh/config"),
        "Host *\n  ProxyCommand exit 98\n",
    ))?;
    fixed(std::fs::write(home.join(".ssh/known_hosts"), b""))?;
    let default_key = super::ssh_remote::generate_key()?;
    fixed(std::fs::write(
        home.join(".ssh/id_ed25519"),
        fixed(default_key.to_openssh(russh::keys::ssh_key::LineEnding::LF))?.as_bytes(),
    ))?;
    let probes = isolation
        .path()
        .join(if short { "p" } else { "private probes" });
    fixed(std::fs::create_dir(&probes))?;
    let mut command = Command::new(fixed(std::env::current_exe())?);
    command.env(super::ssh_privacy::PROBES, &probes);
    command
        .args(["--ssh-case", case])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (key, _) in std::env::vars_os() {
        let name = key.to_string_lossy().to_ascii_uppercase();
        if name.starts_with("GIT_")
            || name.starts_with("SSH_")
            || name.starts_with("GCM_")
            || name == "MANYHANDS_SSH_TEST_HOME"
        {
            command.env_remove(key);
        }
    }
    for key in [
        "HOME",
        "USERPROFILE",
        "XDG_CONFIG_HOME",
        "MANYHANDS_SSH_TEST_HOME",
    ] {
        command.env(key, &home);
    }
    for key in ["XDG_DATA_HOME", "XDG_STATE_HOME", "APPDATA", "LOCALAPPDATA"] {
        command.env(key, &data);
    }
    // Parent ownership also removes fixture keys/repositories if the watchdog
    // must terminate a child before its TempDir destructors can run.
    for key in ["TMPDIR", "TMP", "TEMP"] {
        command.env(key, &temporary);
    }
    command
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", home.join(".gitconfig"))
        .env("SSH_AUTH_SOCK", home.join("unavailable-agent"))
        .env("GIT_TERMINAL_PROMPT", "0");
    let mut child = fixed(command.spawn())?;
    let stdout = child.stdout.take().ok_or(FixtureError)?;
    let stderr = child.stderr.take().ok_or(FixtureError)?;
    // Drain all raw output into bounded buffers; overflow is a failure. Wait for
    // child completion before loading its probes, then scan before filtering.
    // Neither raw diagnostics nor probes are ever copied into parent failures.
    let out = std::thread::spawn(move || drain(stdout));
    let err = std::thread::spawn(move || drain(stderr));
    let deadline = Instant::now() + Duration::from_secs(100);
    let result = loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                break if status.success() {
                    Ok(())
                } else {
                    Err(FixtureError)
                };
            }
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break Err(FixtureError);
            }
        }
    };
    let output = out.join();
    let errors = err.join();
    let output = fixed(output)??;
    let errors = fixed(errors)??;
    if output_privacy || case == "transport_privacy" {
        let probes =
            super::ssh_privacy::load(&probes).map_err(|_| IsolationFailure::ProbeInventory)?;
        let output_scan = super::ssh_privacy::clean(&output, &probes);
        let error_scan = super::ssh_privacy::clean(&errors, &probes);
        output_scan.map_err(|_| IsolationFailure::OutputPrivacy)?;
        error_scan.map_err(|_| IsolationFailure::OutputPrivacy)?;
    }
    {
        for line in String::from_utf8_lossy(&output).lines() {
            if let Some(numbers) = line.strip_prefix("SSH_OBSERVATION ")
                && numbers
                    .split_whitespace()
                    .all(|part| part.parse::<u128>().is_ok())
            {
                println!("{case} observation: {numbers}");
            }
        }
    }
    result.map_err(|_| IsolationFailure::Child)
}
pub fn observation(values: &[u128]) {
    println!(
        "SSH_OBSERVATION {}",
        values
            .iter()
            .map(u128::to_string)
            .collect::<Vec<_>>()
            .join(" ")
    );
}
const CAPTURE_LIMIT: usize = 8 * 1024 * 1024;
fn drain(mut stream: impl Read) -> Result<Vec<u8>, FixtureError> {
    let mut buffer = [0; 4096];
    let mut retained = Vec::new();
    let mut overflow = false;
    loop {
        let count = fixed(stream.read(&mut buffer))?;
        if count == 0 {
            break;
        }
        if retained.len() + count <= CAPTURE_LIMIT && !overflow {
            retained.extend_from_slice(&buffer[..count]);
        } else {
            overflow = true;
        }
    }
    if overflow {
        Err(FixtureError)
    } else {
        Ok(retained)
    }
}
struct Options {
    filter: Option<String>,
    exact: bool,
    list: bool,
    ignored: bool,
}
fn parse_options(args: &[String]) -> Result<Options, FixtureError> {
    let mut options = Options {
        filter: None,
        exact: false,
        list: false,
        ignored: false,
    };
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--test-threads" => {
                let value = args.next().ok_or(FixtureError)?;
                if value.parse::<usize>().ok().filter(|n| *n > 0).is_none() {
                    return Err(FixtureError);
                }
            }
            "--exact" => options.exact = true,
            "--list" => options.list = true,
            "--ignored" => options.ignored = true,
            // nextest lists with `--format terse`; no other format is offered.
            "--format" => {
                if args.next().map(String::as_str) != Some("terse") {
                    return Err(FixtureError);
                }
            }
            _ if arg.starts_with("--format=") => {
                if arg != "--format=terse" {
                    return Err(FixtureError);
                }
            }
            "--nocapture" | "--show-output" | "--quiet" => {}
            _ if arg.starts_with("--test-threads=") => {
                if arg[15..].parse::<usize>().ok().filter(|n| *n > 0).is_none() {
                    return Err(FixtureError);
                }
            }
            _ if !arg.starts_with('-') && options.filter.is_none() => {
                options.filter = Some(arg.clone())
            }
            _ => return Err(FixtureError),
        }
    }
    Ok(options)
}
pub fn runner_options_regression() -> Result<(), FixtureError> {
    let current = fixed(std::env::current_exe())?;
    let runner = || {
        let mut command = Command::new(&current);
        command.env(RUNNER_CHECK, "1");
        command
    };
    let output = fixed(runner().args(["--list", "--test-threads", "1"]).output())?;
    assert!(
        output.status.success(),
        "supported runner options must succeed"
    );
    assert!(
        output.stdout.windows(6).any(|w| w == b": test"),
        "runner options must not become a filter"
    );
    assert!(parse_options(&["--test-threads".into(), "0".into()]).is_err());
    assert!(parse_options(&["--unsupported".into()]).is_err());
    // nextest's custom-harness protocol: a list of only `<case>: test` lines,
    // every case once, and an empty list of ignored cases.
    let listed = fixed(runner().args(["--list", "--format", "terse"]).output())?;
    assert!(listed.status.success(), "nextest's list must succeed");
    let listed = fixed(String::from_utf8(listed.stdout))?;
    let mut names = listed
        .lines()
        .map(|line| line.strip_suffix(": test"))
        .collect::<Option<Vec<_>>>()
        .expect("every listed line must be a test");
    names.sort_unstable();
    let count = names.len();
    names.dedup();
    assert_eq!(names.len(), count, "listed cases must be distinct");
    let mut cases = CASES
        .get()
        .expect("the case child records its cases")
        .clone();
    cases.sort_unstable();
    assert_eq!(names, cases, "every case must be listed");
    let ignored = fixed(
        runner()
            .args(["--list", "--format", "terse", "--ignored"])
            .output(),
    )?;
    assert!(
        ignored.status.success() && ignored.stdout.is_empty(),
        "no case is ignored"
    );
    let ignored = fixed(runner().arg("--ignored").output())?;
    assert!(
        ignored.status.success() && ignored.stdout == b"0 SSH cases passed\n",
        "--ignored runs no case"
    );
    // The guard, aimed at a cheap case other than this one: if it broke, that
    // case runs once and this fails, without starting this check again.
    let guarded = fixed(
        runner()
            .args(["--exact", "capture_limit_regression"])
            .output(),
    )?;
    assert_eq!(
        guarded.status.code(),
        Some(3),
        "a checked runner runs no case"
    );
    assert!(parse_options(&["--format".into(), "terse".into()]).is_ok());
    assert!(parse_options(&["--format=terse".into()]).is_ok());
    assert!(parse_options(&["--format".into()]).is_err());
    assert!(parse_options(&["--format".into(), "json".into()]).is_err());
    assert!(parse_options(&["--format=json".into()]).is_err());
    // A name no case has fails under nextest and matches nothing elsewhere.
    let missing = |nextest: bool| {
        let mut command = runner();
        command.args(["--exact", "no_such_ssh_case", "--nocapture"]);
        if nextest {
            command.env("NEXTEST", "1");
        } else {
            command.env_remove("NEXTEST");
        }
        fixed(command.output())
    };
    assert_eq!(
        missing(true)?.status.code(),
        Some(1),
        "nextest must not pass a missing case"
    );
    assert!(
        missing(false)?.status.success(),
        "a filter that matches nothing passes outside nextest"
    );
    Ok(())
}
pub fn raw_output_regression() -> Result<(), FixtureError> {
    let mut bytes = vec![b'x'; 20_478];
    bytes.extend_from_slice(b"private-stream-probe");
    let captured = drain(&bytes[..])?;
    let probes = vec![b"private-stream-probe".to_vec()];
    assert!(
        super::ssh_privacy::clean(&captured, &probes).is_err(),
        "raw output scanner must detect beyond-prefix and read-boundary leaks"
    );
    assert!(
        super::ssh_privacy::clean(b"clean", &[]).is_err(),
        "missing probes must fail closed"
    );
    assert!(
        super::ssh_privacy::clean(b"clean", &[vec![]]).is_err(),
        "empty probes must fail closed"
    );
    super::ssh_privacy::clean(b"clean", &probes)?;
    Ok(())
}

pub fn capture_limit_regression() -> Result<(), FixtureError> {
    assert!(
        drain(std::io::repeat(b'x').take((CAPTURE_LIMIT + 1) as u64)).is_err(),
        "capture overflow must fail closed"
    );
    Ok(())
}
