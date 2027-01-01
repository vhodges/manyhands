//! A real main must bootstrap before this runner creates any threads.
#![allow(dead_code)]
#[path = "ssh_signals.rs"]
pub(crate) mod signals;
use super::ssh_remote::{FixtureError, fixed};
use std::{
    io::Read,
    process::{Command, ExitStatus, Stdio},
    time::{Duration, Instant},
};
/// The watchdog's bound for one case's child, in seconds (the parent prints it
/// when the watchdog stops a case). A hang bound, not a speed check: it was
/// 100 s, which Windows' free runners outran under the regression profile's
/// load (the slowest passing case there took 89.8 s; ticket vh-qvz7e). The
/// profile stops a test at 600 s, so nextest still bounds it.
const WATCHDOG_SECONDS: u64 = 300;
/// A panic message longer than this, once escaped, is withheld, not printed.
const MESSAGE_LIMIT: usize = 2_000;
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
    let args: Vec<_> = std::env::args().skip(1).collect();
    // Only a case's child (`--ssh-case`) writes the panic's location and
    // message for the parent to check and print; the parent's own panics print
    // nothing new (vh-qvz7e, decision 11).
    let case_child = args.first().is_some_and(|arg| arg == "--ssh-case");
    std::panic::set_hook(Box::new(move |info| {
        eprintln!("SSH fixture assertion failed");
        if let Some(location) = info.location() {
            observation(&[location.line() as u128]);
            if case_child {
                println!("SSH_PANIC_AT {}:{}", location.file(), location.line());
            }
        }
        if case_child {
            let payload = info.payload();
            let text = payload
                .downcast_ref::<&str>()
                .map(|text| (*text).to_string())
                .or_else(|| payload.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "<non-string payload>".to_string());
            let escaped = escape_message(&text);
            if escaped.len() <= MESSAGE_LIMIT {
                println!("SSH_PANIC_MESSAGE {escaped}");
            } else {
                println!("SSH_PANIC_WITHHELD {}", escaped.len());
            }
        }
    }));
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
    let prefix = if short {
        "i"
    } else {
        "manyhands isolated SSH "
    };
    let isolation = fixed(tempfile::Builder::new().prefix(prefix).tempdir())?;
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
    // Raw diagnostics and probes are never copied into parent failures. What a
    // failed case prints is chosen, not copied (vh-qvz7e, decision 11): numbers
    // (observations, the exit code, the watchdog's bound); a panic's source
    // location, once validated as a path in `tests` or `src`; and, in the
    // targets with output privacy only, its message, after the scan passed and
    // only if no probe of the case appears in it (see `failure_lines`).
    let out = std::thread::spawn(move || drain(stdout));
    let err = std::thread::spawn(move || drain(stderr));
    let deadline = Instant::now() + Duration::from_secs(WATCHDOG_SECONDS);
    let (result, status, stopped) = loop {
        match child.try_wait() {
            Ok(Some(exited)) => {
                let result = if exited.success() {
                    Ok(())
                } else {
                    Err(FixtureError)
                };
                break (result, Some(exited), false);
            }
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(20)),
            other => {
                let _ = child.kill();
                let status = child.wait().ok();
                break (Err(FixtureError), status, matches!(other, Ok(None)));
            }
        }
    };
    let output = out.join();
    let errors = err.join();
    let drained = fixed(output)
        .and_then(|output| output)
        .and_then(|output| Ok((output, fixed(errors)??)));
    let (output, errors) = match drained {
        Ok(drained) => drained,
        Err(_) => {
            // A capture that overflowed fails the case: print its numbers.
            print_stop(case, status, stopped);
            return Err(IsolationFailure::Fixture);
        }
    };
    let scanned = if output_privacy || case == "transport_privacy" {
        match super::ssh_privacy::load(&probes) {
            Err(_) => Err(IsolationFailure::ProbeInventory),
            Ok(loaded) => {
                let output_scan = super::ssh_privacy::clean(&output, &loaded);
                let error_scan = super::ssh_privacy::clean(&errors, &loaded);
                if output_scan.is_err() || error_scan.is_err() {
                    Err(IsolationFailure::OutputPrivacy)
                } else {
                    Ok(loaded)
                }
            }
        }
    } else {
        Ok(Vec::new())
    };
    if result.is_err() || scanned.is_err() {
        print_stop(case, status, stopped);
        // Messages only in the targets with output privacy, and only once the
        // scan passed: then the case's probes, and its isolation directory's
        // random name, are the probes a message is checked against.
        let mut known = match (&scanned, output_privacy) {
            (Ok(loaded), true) => loaded.clone(),
            _ => Vec::new(),
        };
        let random = isolation
            .path()
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(|name| name.strip_prefix(prefix));
        if let Some(random) = random.filter(|random| !random.is_empty() && !known.is_empty()) {
            known.push(random.as_bytes().to_vec());
        }
        for line in failure_lines(case, &output, &known) {
            println!("{line}");
        }
    }
    scanned?;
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
/// Prints a failed case's exit code and the watchdog's stop, as numbers only.
fn print_stop(case: &str, status: Option<ExitStatus>, stopped: bool) {
    if let Some(status) = status {
        let [has_code, code] = exit_values(status);
        println!("{case} exit: {has_code} {code}");
    }
    if stopped {
        println!("{case} watchdog: {WATCHDOG_SECONDS}");
    }
}
/// An exit status as two numbers for an observation: 1 and the exit code as a
/// `u32` (two's complement, as Windows' negative codes need), or 0 and 0 when
/// there is none (a signal).
pub fn exit_values(status: ExitStatus) -> [u128; 2] {
    exit_code_values(status.code())
}
fn exit_code_values(code: Option<i32>) -> [u128; 2] {
    code.map_or([0, 0], |code| [1, u128::from(code as u32)])
}
/// A panic message on one line: `\`, newlines and carriage returns escaped.
fn escape_message(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
}
/// The reverse, left to right; `None` for any other escape.
fn unescape_message(text: &str) -> Option<String> {
    let mut unescaped = String::new();
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            unescaped.push(ch);
            continue;
        }
        unescaped.push(match chars.next()? {
            '\\' => '\\',
            'n' => '\n',
            'r' => '\r',
            _ => return None,
        });
    }
    Some(unescaped)
}
/// A panic location from the case child, `<file>:<line>`: printed as a path
/// with `/`, only when it is relative, starts in `tests` or `src` (a leading
/// `tests/../src` is `src`), holds no other `..` and only `[A-Za-z0-9_.-]`
/// in its components, and ends in a decimal line.
fn panic_location(location: &str) -> Option<String> {
    let (path, line) = location.rsplit_once(':')?;
    if line.is_empty() || !line.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let components: Vec<&str> = path.split(['/', '\\']).collect();
    let components = match components.as_slice() {
        ["tests", "..", "src", rest @ ..] => [&["src"][..], rest].concat(),
        other => other.to_vec(),
    };
    let allowed = |component: &&str| {
        !component.is_empty()
            && *component != "."
            && *component != ".."
            && component
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'-'))
    };
    if components.len() < 2
        || !matches!(components[0], "tests" | "src")
        || !components.iter().all(allowed)
    {
        return None;
    }
    Some(format!("{}:{line}", components.join("/")))
}
fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty()
        && haystack
            .windows(needle.len())
            .any(|window| window == needle)
}
/// A probe as it can appear in a message: raw; `escape_debug`; `escape_default`;
/// a `str`'s `{:?}` without its quotes; and a byte slice's `{:?}` without its
/// brackets.
fn probe_forms(probe: &[u8]) -> Vec<Vec<u8>> {
    let mut forms = vec![probe.to_vec()];
    if let Ok(text) = std::str::from_utf8(probe) {
        forms.push(text.escape_debug().to_string().into_bytes());
        forms.push(text.escape_default().to_string().into_bytes());
        let debug = format!("{text:?}");
        forms.push(debug.as_bytes()[1..debug.len() - 1].to_vec());
    }
    let debug = format!("{probe:?}");
    forms.push(debug.as_bytes()[1..debug.len() - 1].to_vec());
    forms
}
/// What the parent prints for one panic message line (its text still
/// escaped): the text, or why it is withheld.
fn message_line(escaped: &str, probes: &[Vec<u8>]) -> String {
    if escaped.len() > MESSAGE_LIMIT {
        return format!("withheld ({} bytes)", escaped.len());
    }
    let Some(unescaped) = unescape_message(escaped) else {
        return "withheld (escape)".to_string();
    };
    let found = probes
        .iter()
        .flat_map(|probe| probe_forms(probe))
        .any(|form| contains(escaped.as_bytes(), &form) || contains(unescaped.as_bytes(), &form));
    if found {
        return "withheld (probe)".to_string();
    }
    // The text is one line already; keep any other control character (an
    // escape sequence, say) from reaching a log as itself.
    escaped
        .chars()
        .flat_map(|ch| {
            if ch.is_control() {
                ch.escape_unicode().collect::<Vec<_>>()
            } else {
                vec![ch]
            }
        })
        .collect()
}
/// The lines the parent prints after a case's child failed, from the child's
/// stdout: each valid panic location, and, when `probes` is not empty, each
/// message that holds none of them. Observations are printed elsewhere, as for
/// every case. It never changes how a case fails.
fn failure_lines(case: &str, stdout: &[u8], probes: &[Vec<u8>]) -> Vec<String> {
    let mut lines = Vec::new();
    for line in String::from_utf8_lossy(stdout).lines() {
        if let Some(location) = line.strip_prefix("SSH_PANIC_AT ") {
            if let Some(location) = panic_location(location) {
                lines.push(format!("{case} panic at: {location}"));
            }
        } else if probes.is_empty() {
            continue;
        } else if let Some(text) = line.strip_prefix("SSH_PANIC_MESSAGE ") {
            lines.push(format!("{case} panic: {}", message_line(text, probes)));
        } else if let Some(length) = line.strip_prefix("SSH_PANIC_WITHHELD ")
            && length.parse::<u64>().is_ok()
        {
            lines.push(format!("{case} panic: withheld ({length} bytes)"));
        }
    }
    lines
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
    failure_lines_regression();
    Ok(())
}

/// The table over `failure_lines` (vh-qvz7e, design Part G): what the parent
/// prints for a failed case, from the child's stdout and the case's probes.
fn failure_lines_regression() {
    const CASE: &str = "c";
    let at = |path: &str| format!("SSH_PANIC_AT {path}\n");
    let message = |text: &str| format!("SSH_PANIC_MESSAGE {}\n", escape_message(text));
    let lines = |stdout: &str, probes: &[Vec<u8>]| failure_lines(CASE, stdout.as_bytes(), probes);
    let located = |path: &str| format!("{CASE} panic at: {path}");
    let withheld = |reason: &str| format!("{CASE} panic: withheld ({reason})");
    let probe = |text: &str| vec![text.as_bytes().to_vec()];

    // Locations: kept, normalized to `/`, and a leading `tests/../src` as `src`.
    for (given, printed) in [
        ("tests/support/cli.rs:207", "tests/support/cli.rs:207"),
        ("tests\\support\\cli.rs:207", "tests/support/cli.rs:207"),
        (
            "tests\\support/ssh_harness.rs:75",
            "tests/support/ssh_harness.rs:75",
        ),
        ("src/lib.rs:10", "src/lib.rs:10"),
        ("tests/../src/lib.rs:10", "src/lib.rs:10"),
        (
            "tests\\..\\src\\repository\\x.rs:1",
            "src/repository/x.rs:1",
        ),
        ("tests\\../src\\repository\\x.rs:1", "src/repository/x.rs:1"),
    ] {
        assert_eq!(lines(&at(given), &[]), [located(printed)], "{given}");
    }
    for rejected in [
        "/home/u/tests/x.rs:1",
        "C:\\work\\tests\\x.rs:1",
        "\\\\?\\C:\\work\\tests\\x.rs:1",
        "tests/../../etc/passwd:1",
        "tests/../tests/x.rs:1",
        "src/../x.rs:1",
        "tests/..:1",
        "build/x.rs:1",
        "target/debug/x.rs:1",
        "tests//x.rs:1",
        "tests/x y.rs:1",
        "tests/x.rs",
        "tests/x.rs:",
        "tests/x.rs:1a",
        "tests/x.rs:-1",
    ] {
        assert!(lines(&at(rejected), &[]).is_empty(), "{rejected}");
    }

    // Messages: printed only with probes, and withheld when one appears.
    let secret = "pr\"iv\\ate";
    let key = "-----BEGIN KEY-----\nabc\ndef\n-----END KEY-----\n";
    let located_first = |printed: &str, message: &str| [located(printed), message.to_string()];
    for (name, text, probes) in [
        ("raw", format!("saw {secret} here"), probe(secret)),
        (
            "escape_debug",
            format!("saw {} here", secret.escape_debug()),
            probe(secret),
        ),
        (
            "escape_default",
            format!("saw {} here", secret.escape_default()),
            probe(secret),
        ),
        ("str Debug", format!("saw {secret:?} here"), probe(secret)),
        (
            "bytes Debug",
            format!("saw {:?} here", secret.as_bytes()),
            probe(secret),
        ),
        ("private key", format!("key {key}"), probe(key)),
        ("private key Debug", format!("key {key:?}"), probe(key)),
        (
            "long path",
            "C:\\Users\\runneradmin\\AppData\\Local\\Temp\\manyhands isolated SSH Ab3dE9\\home\\x"
                .into(),
            probe("Ab3dE9"),
        ),
        (
            "short ancestors",
            "C:\\Users\\RUNNER~1\\AppData\\Local\\Temp\\manyhands isolated SSH Ab3dE9\\home\\x"
                .into(),
            probe("Ab3dE9"),
        ),
        (
            "verbatim",
            "\\\\?\\C:\\Users\\RUNNER~1\\Temp\\iAb3dE9\\h\\x".into(),
            probe("Ab3dE9"),
        ),
        (
            "slashes",
            "C:/Users/RUNNER~1/AppData/Local/Temp/iAb3dE9/h/x".into(),
            probe("Ab3dE9"),
        ),
        // `\n` in the escaped text is a backslash and an `n`, not a newline.
        (
            "windows path",
            "at C:\\new\\probe".into(),
            probe("C:\\new\\probe"),
        ),
    ] {
        assert_eq!(
            lines(&(at("tests/x.rs:7") + &message(&text)), &probes),
            located_first("tests/x.rs:7", &withheld("probe")),
            "{name}"
        );
    }
    // A Windows path's escaped form holds `\\n` as two characters: unescaped
    // left to right it is a backslash and an `n`, not a newline.
    assert_eq!(
        unescape_message("C:\\\\new\\\\probe\\n").as_deref(),
        Some("C:\\new\\probe\n")
    );
    assert_eq!(unescape_message("\\\\n").as_deref(), Some("\\n"));
    assert_eq!(
        lines(&(at("tests/x.rs:7") + &message("a\\nb")), &probe("xyz")),
        [located("tests/x.rs:7"), format!("{CASE} panic: a\\\\nb")],
        "a backslash and an n print escaped on one line"
    );
    assert_eq!(
        lines(
            &(at("tests/x.rs:7") + &message("left != right\nnext")),
            &probe("secret")
        ),
        [
            located("tests/x.rs:7"),
            format!("{CASE} panic: left != right\\nnext")
        ],
        "an unrelated message is printed, escaped on one line"
    );
    // An invalid escape and an over-long message are withheld, not printed.
    for stdout in [
        "SSH_PANIC_MESSAGE bad \\q escape\n",
        "SSH_PANIC_MESSAGE trailing \\\n",
    ] {
        assert_eq!(lines(stdout, &probe("secret")), [withheld("escape")]);
    }
    assert_eq!(
        lines("SSH_PANIC_WITHHELD 5000\n", &probe("secret")),
        [withheld("5000 bytes")]
    );
    assert_eq!(
        lines(
            &format!("SSH_PANIC_MESSAGE {}\n", "x".repeat(2_001)),
            &probe("secret")
        ),
        [withheld("2001 bytes")]
    );
    // No probes (not a privacy target, or the probes cannot be loaded): the
    // location only.
    assert_eq!(
        lines(
            &(at("tests/x.rs:7") + &message("anything") + "SSH_PANIC_WITHHELD 9\n"),
            &[]
        ),
        [located("tests/x.rs:7")]
    );
    // Observations and other output are not the function's to print.
    assert!(
        lines(
            "SSH_OBSERVATION 1 2\nsome output\nSSH_PANIC_ATX tests/x.rs:1\n",
            &probe("secret")
        )
        .is_empty()
    );
    // The exit status as numbers: has a code, the code as a u32 (Windows'
    // negative codes), or neither (a signal).
    assert_eq!(exit_code_values(Some(3)), [1, 3]);
    assert_eq!(exit_code_values(Some(-1)), [1, u128::from(u32::MAX)]);
    assert_eq!(exit_code_values(None), [0, 0]);
}

pub fn capture_limit_regression() -> Result<(), FixtureError> {
    assert!(
        drain(std::io::repeat(b'x').take((CAPTURE_LIMIT + 1) as u64)).is_err(),
        "capture overflow must fail closed"
    );
    Ok(())
}
