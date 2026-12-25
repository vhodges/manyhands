//! The worker's internal stages (K-5, K-6, K-13): what `prepare` does to the
//! work folder, what each stage exits with, how the `pack` stage treats a
//! clone's `.git`, how `launch` hands bubblewrap its descriptors, and that
//! each probe reports its hazard where the test sets one up.
//!
//! No sandbox is started here (Task 6a starts real ones). A stage that needs
//! its own process, or its own standard input and environment, runs as the
//! test binary: [`worker_child`] is the worker program under test (R-11).

#![cfg(target_os = "linux")]

use std::{
    collections::BTreeMap,
    ffi::{OsStr, OsString},
    fs::{self, File},
    net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV6, TcpListener, TcpStream, UdpSocket},
    os::fd::{AsRawFd, FromRawFd},
    os::unix::{
        fs::{PermissionsExt, symlink},
        net::{SocketAddr as UnixAddress, UnixListener},
    },
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    time::Duration,
};

use tempfile::TempDir;

use super::{
    ExchangeBounds, WorkerFolders,
    process::{KeyringCall, inheritable, keyring_call},
    sandbox::{Arch, TEST_WORKER_ARGS, seccomp_program},
    stage::{
        PROBES, ProbeReport, ProbeTargets, prohibit_arguments, request_path_from, run_stage,
        write_worker_request,
    },
    worker::{RunRequest, prepare_work},
    worker_tests::Dispatch,
};

/// The test binary as the worker program (R-11): when
/// `MANYHANDS_TEST_WORKER_ARGS` holds a JSON array of words, runs the stage
/// they name and ends the process with its status, so that the stage's report
/// is the last line. Without the variable it returns at once.
#[test]
fn worker_child() {
    let Some(json) = std::env::var_os(TEST_WORKER_ARGS) else {
        return;
    };
    let words: Vec<String> =
        serde_json::from_str(&json.to_string_lossy()).expect("the variable holds a JSON array");
    let arguments: Vec<OsString> = words.into_iter().map(OsString::from).collect();
    let status = run_stage(&arguments, &mut std::io::stdin(), &mut std::io::stdout());
    std::process::exit(status);
}

/// The test's one way of waiting: a short sleep, bounded by the loop that
/// calls it.
fn sleeper(duration: Duration) {
    std::thread::sleep(duration);
}

/// `work`'s result, or `None` when it has not finished after `limit`: a stage
/// that blocks on a special file fails the test instead of hanging it.
fn within<T: Send + 'static>(
    limit: Duration,
    sleep: fn(Duration),
    work: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = sender.send(work());
    });
    let step = Duration::from_millis(5);
    let mut waited = Duration::ZERO;
    loop {
        match receiver.try_recv() {
            Ok(value) => return Some(value),
            Err(std::sync::mpsc::TryRecvError::Empty) if waited < limit => {
                sleep(step);
                waited += step;
            }
            Err(_) => return None,
        }
    }
}

/// Runs `words` as a stage in this process, with nothing on standard input,
/// and returns its status and what it wrote to standard output.
fn stage(words: &[&OsStr]) -> (i32, Vec<u8>) {
    let arguments: Vec<OsString> = words.iter().map(|word| (*word).to_owned()).collect();
    let mut output = Vec::new();
    let status = run_stage(&arguments, &mut std::io::empty(), &mut output);
    (status, output)
}

/// A stage run as the test binary: the words in the variable, the environment
/// cleared but for the loader's and the program search path, standard input and output piped.
fn child(words: &[&OsStr]) -> Command {
    let words: Vec<String> = words
        .iter()
        .map(|word| word.to_string_lossy().into_owned())
        .collect();
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args([
            "--exact",
            "factory::stage_tests::worker_child",
            "--nocapture",
        ])
        .env_clear()
        .env(TEST_WORKER_ARGS, serde_json::to_string(&words).unwrap())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for name in ["LD_LIBRARY_PATH", "PATH"] {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
    command
}

fn run_child(words: &[&OsStr]) -> Output {
    child(words).output().unwrap()
}

fn write(path: &Path, text: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, text).unwrap();
}

fn mode(path: &Path, mode: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

fn present(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

fn is_folder(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_dir())
}

fn make_fifo(path: &Path) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    assert!(Command::new("mkfifo").arg(path).status().unwrap().success());
}

// K-6 ------------------------------------------------------------------

/// A row of the cache table: what the work folder holds and an outside folder
/// (holding `config` and `file`, "keep") before `prepare_work`, and what is
/// asserted after.
struct Row {
    name: &'static str,
    setup: fn(&Path, &Path),
    check: fn(&Path, &Path) -> Vec<String>,
}

/// What every row must find after: the cache folders are real folders and
/// `home` is an empty folder.
fn the_folders(work: &Path) -> Vec<String> {
    let mut problems = Vec::new();
    for folder in [
        "build",
        "cache",
        "build/cargo",
        "cache/cargo",
        "cache/xdg",
        "cache/npm",
        "home",
    ] {
        if !is_folder(&work.join(folder)) {
            problems.push(format!("{folder} is not a real folder"));
        }
    }
    if fs::read_dir(work.join("home")).is_ok_and(|mut home| home.next().is_some()) {
        problems.push("home is not empty".into());
    }
    problems
}

fn gone(work: &Path, paths: &[&str]) -> Vec<String> {
    paths
        .iter()
        .filter(|path| present(&work.join(path)))
        .map(|path| format!("{path} is still there"))
        .collect()
}

fn kept(work: &Path, paths: &[&str]) -> Vec<String> {
    paths
        .iter()
        .filter(|path| !present(&work.join(path)))
        .map(|path| format!("{path} is gone"))
        .collect()
}

fn outside_untouched(outside: &Path) -> Vec<String> {
    ["config", "file"]
        .iter()
        .filter(|name| fs::read_to_string(outside.join(name)).ok().as_deref() != Some("keep"))
        .map(|name| format!("outside/{name} changed"))
        .collect()
}

const CONFIGURATION: [&str; 5] = [
    "cache/cargo/config",
    "cache/cargo/config.toml",
    "cache/cargo/credentials",
    "cache/cargo/credentials.toml",
    "cache/npm/.npmrc",
];

#[test]
fn the_cache_configuration_is_removed() {
    let rows = [
        Row {
            name: "files",
            setup: |work, _| {
                for path in CONFIGURATION {
                    write(&work.join(path), "token");
                }
                for path in [
                    "cache/cargo/registry/index",
                    "cache/npm/_cacache/x",
                    "cache/xdg/x",
                    "build/cargo/debug/app",
                    "build/object.o",
                    "repo/old/file",
                    "data/registry",
                    "home/.bashrc",
                    "stray",
                ] {
                    write(&work.join(path), "x");
                }
            },
            check: |work, _| {
                let mut problems = the_folders(work);
                problems.extend(gone(work, &CONFIGURATION));
                problems.extend(gone(work, &["repo", "data", "stray", "home/.bashrc"]));
                problems.extend(kept(
                    work,
                    &[
                        "cache/cargo/registry/index",
                        "cache/npm/_cacache/x",
                        "cache/xdg/x",
                        "build/cargo/debug/app",
                        "build/object.o",
                    ],
                ));
                problems
            },
        },
        Row {
            name: "links, each removed as a link",
            setup: |work, outside| {
                fs::create_dir_all(work.join("cache/cargo")).unwrap();
                fs::create_dir_all(work.join("cache/npm")).unwrap();
                symlink(outside.join("config"), work.join("cache/cargo/config")).unwrap();
                symlink("/nonexistent/target", work.join("cache/cargo/credentials")).unwrap();
                symlink(outside, work.join("cache/cargo/config.toml")).unwrap();
                symlink(outside.join("file"), work.join("cache/npm/.npmrc")).unwrap();
            },
            check: |work, outside| {
                let mut problems = the_folders(work);
                problems.extend(gone(work, &CONFIGURATION));
                problems.extend(outside_untouched(outside));
                problems
            },
        },
        Row {
            name: "folders, one read-only and one unreadable",
            setup: |work, _| {
                write(&work.join("cache/cargo/config/inner/file"), "token");
                write(&work.join("cache/cargo/config/readonly/file"), "token");
                mode(&work.join("cache/cargo/config/readonly"), 0o555);
                write(&work.join("cache/cargo/credentials.toml/file"), "token");
                mode(&work.join("cache/cargo/credentials.toml"), 0o000);
                write(&work.join("cache/npm/.npmrc/file"), "token");
            },
            check: |work, _| {
                let mut problems = the_folders(work);
                problems.extend(gone(work, &CONFIGURATION));
                problems
            },
        },
        Row {
            name: "cache/cargo a link: made a real folder, the target untouched",
            setup: |work, outside| {
                fs::create_dir_all(work.join("cache")).unwrap();
                symlink(outside, work.join("cache/cargo")).unwrap();
            },
            check: |work, outside| {
                let mut problems = the_folders(work);
                problems.extend(gone(work, &["cache/cargo/config", "cache/cargo/file"]));
                problems.extend(outside_untouched(outside));
                problems
            },
        },
        Row {
            name: "build a file, cache/xdg a link, cache/npm a file, build/cargo a link",
            setup: |work, outside| {
                write(&work.join("build"), "not a folder");
                fs::create_dir_all(work.join("cache")).unwrap();
                symlink(outside, work.join("cache/xdg")).unwrap();
                write(&work.join("cache/npm"), "not a folder");
            },
            check: |work, outside| {
                let mut problems = the_folders(work);
                problems.extend(outside_untouched(outside));
                problems
            },
        },
        Row {
            name: "read-only, unreadable and unsearchable folders, and work itself read-only",
            setup: |work, _| {
                write(&work.join("repo/ro/file"), "x");
                mode(&work.join("repo/ro"), 0o555);
                write(&work.join("elsewhere/locked/nested/file"), "x");
                mode(&work.join("elsewhere/locked/nested"), 0o000);
                mode(&work.join("elsewhere/locked"), 0o000);
                write(&work.join("cache/cargo/locked/file"), "kept");
                mode(&work.join("cache/cargo/locked"), 0o000);
                write(&work.join("build/cargo/readonly/file"), "kept");
                mode(&work.join("build/cargo/readonly"), 0o500);
                mode(work, 0o500);
            },
            check: |work, _| {
                let mut problems = the_folders(work);
                problems.extend(gone(work, &["repo", "elsewhere"]));
                problems.extend(kept(
                    work,
                    &["cache/cargo/locked/file", "build/cargo/readonly/file"],
                ));
                for folder in ["cache/cargo/locked", "build/cargo/readonly", ""] {
                    let metadata = fs::symlink_metadata(work.join(folder)).unwrap();
                    if metadata.permissions().mode() & 0o700 != 0o700 {
                        problems.push(format!("{folder:?} was not given u+rwx"));
                    }
                }
                problems
            },
        },
        Row {
            name: "a deep tree, removed without a descriptor per level",
            setup: |work, _| {
                let mut deep = work.join("junk");
                for _ in 0..1500 {
                    deep.push("d");
                }
                fs::create_dir_all(&deep).unwrap();
                write(&deep.join("file"), "x");
                let mut cached = work.join("cache/cargo/deep");
                for _ in 0..1200 {
                    cached.push("d");
                }
                fs::create_dir_all(cached).unwrap();
            },
            check: |work, _| {
                let mut problems = the_folders(work);
                problems.extend(gone(work, &["junk"]));
                problems.extend(kept(work, &["cache/cargo/deep"]));
                problems
            },
        },
        Row {
            name: "home a link or holding a tree; repo a link",
            setup: |work, outside| {
                symlink(outside, work.join("home")).unwrap();
                symlink(outside, work.join("repo")).unwrap();
            },
            check: |work, outside| {
                let mut problems = the_folders(work);
                problems.extend(gone(work, &["repo"]));
                problems.extend(outside_untouched(outside));
                problems
            },
        },
        Row {
            name: "work itself absent",
            setup: |work, _| fs::remove_dir(work).unwrap(),
            check: |work, _| the_folders(work),
        },
    ];

    let mut failures = Vec::new();
    for row in &rows {
        let temp = TempDir::new().unwrap();
        let outside = temp.path().join("outside");
        let work = temp.path().join("work");
        write(&outside.join("config"), "keep");
        write(&outside.join("file"), "keep");
        fs::create_dir(&work).unwrap();
        (row.setup)(&work, &outside);
        if let Err(error) = prepare_work(&work) {
            failures.push(format!("{}: prepare_work failed: {error}", row.name));
            // Let the temporary folder be removed.
            let _ = Command::new("chmod")
                .args(["-R", "u+rwx"])
                .arg(temp.path())
                .status();
            continue;
        }
        let problems = (row.check)(&work, &outside);
        if !problems.is_empty() {
            failures.push(format!("{}: {problems:?}", row.name));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

// K-5 ------------------------------------------------------------------

/// A request file for `request`, its bounds `bounds`.
fn request_file(request: &RunRequest, bounds: &ExchangeBounds) -> PathBuf {
    let path = request.folders.input.join("request");
    write_worker_request(request, bounds, &path).unwrap();
    path
}

fn temp_file(directory: &Path, name: &str, text: &str) -> PathBuf {
    let path = directory.join(name);
    fs::write(&path, text).unwrap();
    path
}

/// Where each kind of hazard a clone's `.git` can hold is made.
enum Hazard {
    /// A regular file of this many bytes.
    File(&'static str, u64),
    /// A regular file holding this text.
    Text(&'static str, String),
    /// A FIFO.
    Fifo(&'static str),
    /// A link to this target.
    Link(&'static str, &'static str),
    /// `.git/config` replaced by a FIFO.
    ConfigFifo,
    /// Text appended to `.git/config`.
    Config(String),
    /// `extensions.worktreeConfig` set in `.git/config`, and this text in
    /// `.git/config.worktree`.
    WorktreeConfig(&'static str),
    /// This many files in a folder of `.git`.
    Many(&'static str, usize),
}

impl Hazard {
    /// Makes the hazard in `git` and returns what undoes it.
    fn apply(&self, git: &Path) -> Box<dyn FnOnce()> {
        match self {
            Hazard::File(path, length) => {
                let path = git.join(path);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(&path, vec![b'x'; *length as usize]).unwrap();
                Box::new(move || fs::remove_file(path).unwrap())
            }
            Hazard::Text(path, text) => {
                let path = git.join(path);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(&path, text).unwrap();
                Box::new(move || fs::remove_file(path).unwrap())
            }
            Hazard::Fifo(path) => {
                let path = git.join(path);
                make_fifo(&path);
                Box::new(move || fs::remove_file(path).unwrap())
            }
            Hazard::Link(path, target) => {
                let path = git.join(path);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                symlink(target, &path).unwrap();
                Box::new(move || fs::remove_file(path).unwrap())
            }
            Hazard::ConfigFifo => {
                let config = git.join("config");
                let saved = fs::read(&config).unwrap();
                fs::remove_file(&config).unwrap();
                make_fifo(&config);
                Box::new(move || {
                    fs::remove_file(&config).unwrap();
                    fs::write(&config, saved).unwrap();
                })
            }
            Hazard::Config(text) => {
                let config = git.join("config");
                let saved = fs::read(&config).unwrap();
                let mut changed = saved.clone();
                changed.extend_from_slice(text.as_bytes());
                fs::write(&config, changed).unwrap();
                Box::new(move || fs::write(&config, saved).unwrap())
            }
            Hazard::WorktreeConfig(text) => {
                let config = git.join("config");
                let saved = fs::read(&config).unwrap();
                let mut changed = saved.clone();
                changed.extend_from_slice(
                    b"\n[core]\n\trepositoryformatversion = 1\n[extensions]\n\tworktreeConfig = true\n",
                );
                fs::write(&config, changed).unwrap();
                let worktree = git.join("config.worktree");
                fs::write(&worktree, text).unwrap();
                Box::new(move || {
                    fs::write(&config, saved).unwrap();
                    fs::remove_file(worktree).unwrap();
                })
            }
            Hazard::Many(folder, count) => {
                let folder = git.join(folder);
                fs::create_dir_all(&folder).unwrap();
                for number in 0..*count {
                    fs::write(folder.join(format!("f{number}")), "x").unwrap();
                }
                Box::new(move || fs::remove_dir_all(folder).unwrap())
            }
        }
    }
}

#[test]
fn stages_and_their_statuses() {
    let temp = TempDir::new().unwrap();
    let garbage = temp_file(temp.path(), "garbage", "not json");
    let missing = temp.path().join("missing");

    // The exits that need no run: usage, a missing or malformed file.
    let mut failures = Vec::new();
    let rows: Vec<(&str, Vec<&OsStr>, i32)> = vec![
        ("no stage", vec![], 2),
        ("an unknown stage", vec![OsStr::new("nonsense")], 2),
        ("launch with nothing", vec![OsStr::new("launch")], 2),
        (
            "launch of an unknown stage",
            ["launch", "bogus", "/c", "--", "/x"]
                .map(OsStr::new)
                .to_vec(),
            2,
        ),
        (
            "launch without the separator",
            ["launch", "prepare", "/c"].map(OsStr::new).to_vec(),
            2,
        ),
        (
            "launch with nothing to execute",
            ["launch", "prepare", "/c", "--"].map(OsStr::new).to_vec(),
            2,
        ),
        (
            "launch of prepare with addresses",
            ["launch", "prepare", "/c", "/ip", "10.0.0.1/32", "--", "/x"]
                .map(OsStr::new)
                .to_vec(),
            2,
        ),
        (
            "launch of prepare with a secret",
            [
                "launch", "prepare", "/c", "--secret", "NAME", "/f", "--", "/x",
            ]
            .map(OsStr::new)
            .to_vec(),
            2,
        ),
        (
            "launch with a secret and no file",
            ["launch", "harness", "/c", "--secret", "NAME"]
                .map(OsStr::new)
                .to_vec(),
            2,
        ),
        (
            "launch with a secret and no name",
            ["launch", "harness", "/c", "--secret", "--", "/x"]
                .map(OsStr::new)
                .to_vec(),
            2,
        ),
        (
            "launch with an empty variable name",
            ["launch", "harness", "/c", "--secret", "", "/f", "--", "/x"]
                .map(OsStr::new)
                .to_vec(),
            2,
        ),
        (
            "launch with a variable name that holds =",
            [
                "launch", "harness", "/c", "--secret", "A=B", "/f", "--", "/x",
            ]
            .map(OsStr::new)
            .to_vec(),
            2,
        ),
        (
            "launch of login with a secret",
            [
                "launch", "login", "/c", "--secret", "NAME", "/f", "--", "/x",
            ]
            .map(OsStr::new)
            .to_vec(),
            2,
        ),
        ("login with nothing", vec![OsStr::new("login")], 2),
        (
            "login with a count that is no number",
            ["login", "/f", "two", "--", "/x"].map(OsStr::new).to_vec(),
            2,
        ),
        (
            "login with fewer words than its count",
            ["login", "/f", "3", "a", "b"].map(OsStr::new).to_vec(),
            2,
        ),
        (
            "login without the separator",
            ["login", "/f", "1", "a", "/x"].map(OsStr::new).to_vec(),
            2,
        ),
        (
            "login with nothing to run",
            ["login", "/f", "0", "--"].map(OsStr::new).to_vec(),
            2,
        ),
        ("probe without a file", vec![OsStr::new("probe")], 2),
        (
            "probe with a missing file",
            vec![OsStr::new("probe"), missing.as_os_str()],
            1,
        ),
        (
            "probe with a malformed file",
            vec![OsStr::new("probe"), garbage.as_os_str()],
            1,
        ),
        (
            "prepare with a missing request",
            vec![OsStr::new("prepare"), missing.as_os_str()],
            1,
        ),
        (
            "prepare with a malformed request",
            vec![OsStr::new("prepare"), garbage.as_os_str()],
            1,
        ),
        (
            "prepare with no request to be found",
            vec![OsStr::new("prepare")],
            1,
        ),
        (
            "pack with a missing request",
            vec![OsStr::new("pack"), missing.as_os_str()],
            4,
        ),
        (
            "pack with a malformed request",
            vec![OsStr::new("pack"), garbage.as_os_str()],
            4,
        ),
        (
            "pack with no request to be found",
            vec![OsStr::new("pack")],
            4,
        ),
    ];
    for (name, words, expected) in rows {
        let (status, output) = stage(&words);
        if status != expected || !output.is_empty() {
            failures.push(format!(
                "{name}: status {status} (expected {expected}), {} bytes on standard output",
                output.len()
            ));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");

    // `login` (Part E): the command's status is its own; an export runs only
    // after a command that exited 0, with its output in a new private file;
    // a step of the stage's own that fails is 125.
    let export_file = temp.path().join("export");
    let login = |count: &str, export: &[&str], command: &[&str]| -> (i32, Vec<u8>) {
        let mut words: Vec<&OsStr> = vec![
            OsStr::new("login"),
            export_file.as_os_str(),
            OsStr::new(count),
        ];
        words.extend(export.iter().map(OsStr::new));
        words.push(OsStr::new("--"));
        words.extend(command.iter().map(OsStr::new));
        stage(&words)
    };
    let sh = |script: &'static str| -> [&'static str; 3] { ["/bin/sh", "-c", script] };
    // The command's own status, with no export.
    assert_eq!(login("0", &[], &sh("exit 3")), (3, Vec::new()));
    assert_eq!(login("0", &[], &sh("kill -9 $$")), (137, Vec::new()));
    assert_eq!(
        login("0", &[], &["/nonexistent/program"]),
        (125, Vec::new()),
        "a program that cannot be run"
    );
    assert!(!present(&export_file), "no export, no file");
    // A failed command runs no export.
    assert_eq!(login("3", &sh("echo kept"), &sh("exit 1")), (1, Vec::new()));
    assert!(!present(&export_file), "a failed sign-in exports nothing");
    // A command that exits 0, then the export: its output, and only that,
    // is the file's.
    assert_eq!(
        login("3", &sh("echo exported"), &sh("exit 0")),
        (0, Vec::new())
    );
    assert_eq!(fs::read_to_string(&export_file).unwrap(), "exported\n");
    assert_eq!(
        fs::metadata(&export_file).unwrap().permissions().mode() & 0o777,
        0o600
    );
    // The file is made new: one that is there stops the stage.
    assert_eq!(
        login("3", &sh("echo again"), &sh("exit 0")),
        (125, Vec::new())
    );
    assert_eq!(fs::read_to_string(&export_file).unwrap(), "exported\n");
    fs::remove_file(&export_file).unwrap();
    // A link in its place is not followed.
    let elsewhere = temp.path().join("elsewhere");
    symlink(&elsewhere, &export_file).unwrap();
    assert_eq!(
        login("3", &sh("echo linked"), &sh("exit 0")),
        (125, Vec::new())
    );
    assert!(!present(&elsewhere), "the link was not followed");
    fs::remove_file(&export_file).unwrap();
    // An export that fails leaves no file and is the stage's own failure.
    assert_eq!(
        login("3", &sh("echo half; exit 2"), &sh("exit 0")),
        (125, Vec::new())
    );
    assert!(!present(&export_file), "a failed export leaves nothing");

    // Where a stage finds its request when it is not told: from the work
    // folder it runs in.
    for (cwd, expected) in [
        ("/f/workers/Ada", Some("/f/exchange/Ada/in/request")),
        (
            "/f/workers/two words",
            Some("/f/exchange/two words/in/request"),
        ),
        ("/", None),
        ("/f", None),
    ] {
        assert_eq!(
            request_path_from(Path::new(cwd)),
            expected.map(PathBuf::from),
            "{cwd}"
        );
    }

    // A run: `prepare`, then `pack`, whose answers are the statuses.
    let bounds = ExchangeBounds::default();
    let dispatch = Dispatch::new();
    let folders = dispatch.folders();
    let request = dispatch.request(7, &folders);
    let file = request_file(&request, &bounds);
    assert_eq!(
        fs::metadata(&file).unwrap().permissions().mode() & 0o777,
        0o600,
        "the request is private"
    );
    let (status, output) = stage(&[OsStr::new("prepare"), file.as_os_str()]);
    assert_eq!((status, output.len()), (0, 0), "prepare");
    assert_eq!(fs::read_to_string(folders.output.join("run")).unwrap(), "7");
    assert!(request.worktree().is_dir(), "the ticket's worktree is open");
    let git = request.clone_root().join(".git");
    assert!(
        fs::read_dir(git.join("worktrees"))
            .unwrap()
            .any(|entry| entry.unwrap().path().join("commondir").is_file()),
        "the worktree's own commondir exists, and is allowed"
    );

    let packed = |folders: &WorkerFolders| -> (u64, u64) {
        (
            fs::metadata(folders.output.join("pack")).unwrap().len(),
            fs::metadata(folders.output.join("refs")).unwrap().len(),
        )
    };
    let run_pack = |file: &Path| {
        let file = file.to_owned();
        within(Duration::from_secs(20), sleeper, move || {
            stage(&[OsStr::new("pack"), file.as_os_str()])
        })
    };
    let (status, output) = run_pack(&file).expect("pack finished");
    assert_eq!((status, output.len()), (0, 0), "pack");
    let (pack, refs) = packed(&folders);
    assert!(pack > 12 && refs > 0, "pack wrote {pack} and refs {refs}");

    // Not this run: 3. Unreadable `in/refs`: 4.
    let other = dispatch.request(99, &folders);
    let other_file = temp.path().join("other-request");
    write_worker_request(&other, &bounds, &other_file).unwrap();
    assert_eq!(run_pack(&other_file).unwrap().0, 3, "another run's request");
    let elsewhere = TempDir::new().unwrap();
    let mut unreadable = dispatch.request(7, &folders);
    unreadable.folders.input = elsewhere.path().to_owned();
    let unreadable_file = elsewhere.path().join("request");
    write_worker_request(&unreadable, &bounds, &unreadable_file).unwrap();
    assert_eq!(
        run_pack(&unreadable_file).unwrap().0,
        4,
        "a request whose `in/` holds no refs"
    );
    assert_eq!(packed(&folders), (pack, refs), "neither wrote");

    // The `.git` walk: each hazard is a worker's fault, an empty pack and
    // no refs, without blocking; and the next clean run packs again.
    let tight = ExchangeBounds {
        pack_bytes: 100_000,
        pack_objects: 150,
        ..ExchangeBounds::default()
    };
    // A request file of its own: `in/request` keeps the default bounds.
    let tight_file = temp.path().join("tight-request");
    write_worker_request(&request, &tight, &tight_file).unwrap();
    let (status, _) = run_pack(&tight_file).unwrap();
    assert_eq!(status, 0);
    assert!(
        packed(&folders).0 > 12,
        "the clean clone fits the tight bounds"
    );
    // A valid object ID for the files that name one.
    let tip = format!(
        "{}\n",
        git2::Repository::open(request.clone_root())
            .unwrap()
            .refname_to_id("refs/heads/main")
            .unwrap()
    );
    let hazards: Vec<(&str, Hazard, &Path)> = vec![
        ("a FIFO as .git/config", Hazard::ConfigFifo, &file),
        ("shallow", Hazard::Text("shallow", tip.clone()), &file),
        (
            "info/grafts",
            Hazard::Text("info/grafts", tip.clone()),
            &file,
        ),
        (
            "objects/info/commit-graph",
            Hazard::File("objects/info/commit-graph", 4),
            &file,
        ),
        (
            "objects/info/commit-graphs",
            Hazard::File("objects/info/commit-graphs", 4),
            &file,
        ),
        (
            "objects/info/alternates",
            Hazard::File("objects/info/alternates", 4),
            &file,
        ),
        (
            "commondir in .git",
            Hazard::Text(
                "commondir",
                format!("{}\n", request.clone_root().join(".git").display()),
            ),
            &file,
        ),
        ("gitdir in .git", Hazard::File("gitdir", 4), &file),
        ("a link", Hazard::Link("refs/heads/evil", "/"), &file),
        (
            "a FIFO among the objects",
            Hazard::Fifo("objects/pack/stale"),
            &file,
        ),
        (
            "include.path",
            Hazard::Config("\n[include]\n\tpath = /etc/hostname\n".into()),
            &file,
        ),
        (
            "includeIf, in capitals",
            Hazard::Config(
                "\n[INCLUDEIF \"gitdir:/nonexistent/\"]\n\tpath = /nonexistent\n".into(),
            ),
            &file,
        ),
        (
            "an include past the part of config that is scanned",
            // Four MiB of comment, then the include, which a scan of the
            // first four MiB would not see and libgit2 would follow.
            Hazard::Config(format!(
                "\n{}[include]\n\tpath = /etc/hostname\n",
                "# padding padding padding padding padding padding padding\n".repeat(80_000)
            )),
            &file,
        ),
        (
            "an include in config.worktree",
            Hazard::WorktreeConfig("[include]\n\tpath = /etc/hostname\n"),
            &file,
        ),
        (
            "a file over the pack bound",
            Hazard::File("junk", 200_000),
            &tight_file,
        ),
        (
            "more entries than the object count bound",
            Hazard::Many("many", 200),
            &tight_file,
        ),
    ];
    let git = request.clone_root().join(".git");
    let mut failures = Vec::new();
    // The bound on a file's length is not for `objects/`, which holds the
    // dispatcher's own pack of the whole history.
    let undo = Hazard::File("objects/pack/not-a-pack", 200_000).apply(&git);
    let answer = run_pack(&tight_file).map(|(status, _)| status);
    let wrote = packed(&folders);
    undo();
    if answer != Some(0) || wrote.0 <= 12 || wrote.1 == 0 {
        failures.push(format!(
            "a large file in objects/pack: {answer:?}, {wrote:?}"
        ));
    }
    for (name, hazard, file) in hazards {
        let undo = hazard.apply(&git);
        let answer = run_pack(file);
        let found = (answer.as_ref().map(|(status, _)| *status), packed(&folders));
        undo();
        if found != (Some(0), (0, 0)) {
            failures.push(format!("{name}: {found:?}"));
        }
        let again = run_pack(file).map(|(status, _)| status);
        if again != Some(0) || packed(&folders).0 <= 12 {
            failures.push(format!(
                "{name}: afterwards {again:?}, {:?}",
                packed(&folders)
            ));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// `launch` run as a child: one that cannot execute, one that hands its
/// descriptors on, and the `ip` rules it adds.
#[test]
fn launch_hands_bubblewrap_its_descriptors() {
    let temp = TempDir::new().unwrap();
    let control = temp.path().join("control");
    fs::create_dir(&control).unwrap();
    let control_text = control.to_str().unwrap();

    // The rules' arguments, IPv4 and IPv6.
    assert_eq!(
        prohibit_arguments("169.254.0.0/16"),
        [
            "rule",
            "add",
            "to",
            "169.254.0.0/16",
            "prohibit",
            "priority",
            "100"
        ]
    );
    assert_eq!(
        prohibit_arguments("fe80::/10"),
        [
            "-6",
            "rule",
            "add",
            "to",
            "fe80::/10",
            "prohibit",
            "priority",
            "100"
        ]
    );

    // The program's own options name the descriptors, which `launch` replaces:
    // `<program> --seccomp 3 --info-fd 4` is how the sandbox command has them.
    let options = ["--seccomp", "3", "--info-fd", "4"];
    let words = |stage: &str, program: &[&str]| -> Vec<OsString> {
        let mut words: Vec<OsString> = ["launch", stage]
            .iter()
            .map(OsString::from)
            .chain([control.clone().into_os_string(), "--".into()])
            .collect();
        words.extend(program.iter().map(OsString::from));
        words
    };
    let run = |words: &[OsString]| {
        let words: Vec<&OsStr> = words.iter().map(OsString::as_os_str).collect();
        run_child(&words)
    };

    // A program that cannot be executed: the marker, status 125.
    let mut unexecutable = vec!["/nonexistent/bwrap"];
    unexecutable.extend(options);
    let output = run(&words("prepare", &unexecutable));
    assert_eq!(output.status.code(), Some(125));
    assert!(control.join("launch-failed-prepare").exists());
    assert!(!control.join("launch-failed-pack").exists());

    // A program that takes neither option, or one without its value, cannot
    // be given its descriptors: the marker, status 125, nothing executed.
    let touch = format!("touch '{control_text}/ran-anyway'");
    for (name, program) in [
        ("neither", vec!["/bin/sh", "-c", &touch]),
        ("no value", vec!["/bin/sh", "--seccomp", "3", "--info-fd"]),
    ] {
        let output = run(&words("pack", &program));
        assert_eq!(output.status.code(), Some(125), "{name}");
        assert!(control.join("launch-failed-pack").exists(), "{name}");
        fs::remove_file(control.join("launch-failed-pack")).unwrap();
    }
    assert!(!control.join("ran-anyway").exists());

    // The descriptors: the pipe holding the seccomp program and `info-pack`,
    // wherever they land. In the second row the test's wrapper holds 3 and 4
    // open across the spawn, as a dispatcher that inherited them would.
    let script = format!(
        "cat <&\"$2\" > '{control_text}/seccomp'; echo child-pid >&\"$4\"; \
         echo \"$2 $4\" > '{control_text}/numbers'"
    );
    let mut reader = vec!["/bin/sh", "-c", &script, "sh"];
    reader.extend(options);
    let arch = if cfg!(target_arch = "aarch64") {
        Arch::Aarch64
    } else {
        Arch::X86_64
    };
    for (name, held) in [("free descriptors", false), ("3 and 4 held", true)] {
        for file in ["seccomp", "info-pack", "numbers", "launch-failed-pack"] {
            let _ = fs::remove_file(control.join(file));
        }
        let launch = words("pack", &reader);
        let output = if held {
            let launch: Vec<&OsStr> = launch.iter().map(OsString::as_os_str).collect();
            let inner = child(&launch);
            let mut wrapper = Command::new("/bin/sh");
            wrapper
                .args(["-c", "exec 3</dev/null 4</dev/null; exec \"$@\"", "sh"])
                .arg(inner.get_program())
                .args(inner.get_args())
                .env_clear()
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            for (name, value) in inner.get_envs() {
                if let Some(value) = value {
                    wrapper.env(name, value);
                }
            }
            wrapper.output().unwrap()
        } else {
            run(&launch)
        };
        assert_eq!(output.status.code(), Some(0), "{name}: {output:?}");
        assert_eq!(
            fs::read(control.join("seccomp")).unwrap(),
            seccomp_program(arch),
            "{name}"
        );
        assert_eq!(
            fs::read_to_string(control.join("info-pack")).unwrap(),
            "child-pid\n",
            "{name}"
        );
        let numbers = fs::read_to_string(control.join("numbers")).unwrap();
        assert_eq!(numbers.trim() == "3 4", !held, "{name}: {numbers:?}");
        assert_eq!(
            fs::metadata(control.join("info-pack"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600,
            "{name}"
        );
        assert!(!control.join("launch-failed-pack").exists(), "{name}");
    }

    // The rules: an `ip` that succeeds, then one that fails.
    let path = std::env::var_os("PATH").unwrap_or_default();
    let success = std::env::split_paths(&path)
        .map(|directory| directory.join("true"))
        .find(|candidate| candidate.is_file())
        .expect("`true` is on PATH");
    let harness_or_login = |stage: &str, ip: &Path| {
        run_child(&[
            OsStr::new("launch"),
            OsStr::new(stage),
            control.as_os_str(),
            ip.as_os_str(),
            OsStr::new("169.254.0.0/16"),
            OsStr::new("fe80::/10"),
            OsStr::new("--"),
            OsStr::new("/bin/sh"),
            OsStr::new("-c"),
            OsStr::new("true"),
            OsStr::new("sh"),
            OsStr::new("--seccomp"),
            OsStr::new("3"),
            OsStr::new("--info-fd"),
            OsStr::new("4"),
        ])
    };
    let harness = |ip: &Path| harness_or_login("harness", ip);
    assert_eq!(harness(&success).status.code(), Some(0));
    assert!(!control.join("launch-failed-harness").exists());
    assert_eq!(harness(Path::new("/bin/sh")).status.code(), Some(125));
    assert!(control.join("launch-failed-harness").exists());
    // A sign-in's `launch` is given the same, and writes its own marker.
    assert_eq!(harness_or_login("login", &success).status.code(), Some(0));
    assert!(!control.join("launch-failed-login").exists());
    assert_eq!(
        harness_or_login("login", Path::new("/bin/sh"))
            .status
            .code(),
        Some(125)
    );
    assert!(control.join("launch-failed-login").exists());
    fs::remove_file(control.join("launch-failed-login")).unwrap();

    // A harness's and a sign-in's `launch` fail closed when given no `ip` or
    // no prefix: the marker, status 125, and the program is never executed.
    for stage in ["harness", "login"] {
        for (name, prohibited) in [
            ("no ip", vec![]),
            ("an ip and no prefix", vec![success.as_os_str()]),
        ] {
            let marker = control.join(format!("launch-failed-{stage}"));
            let _ = fs::remove_file(&marker);
            let mut words = vec![OsStr::new("launch"), OsStr::new(stage), control.as_os_str()];
            words.extend(prohibited);
            words.extend(["--", "/bin/sh", "-c", &touch, "sh"].map(OsStr::new));
            words.extend(options.map(OsStr::new));
            assert_eq!(
                run_child(&words).status.code(),
                Some(125),
                "{stage}: {name}"
            );
            assert!(marker.exists(), "{stage}: {name}");
        }
    }
    assert!(!control.join("ran-anyway").exists());

    // The token (K-5, R-5, R-32): `--secret <NAME> <FILE>` before the
    // addresses. `launch` reads the file, removes it, checks K-7's form and
    // gives the program `--setenv <NAME> <token>` through the pipe whose
    // descriptor replaces `--args`' value, which it finds only because there
    // is a secret.
    let token = "made-up-token.0123456789_ABCDEFGHIJ-klmnopq";
    let secret = control.join("secret-harness");
    let payload = control.join("payload");
    let fds = control.join("ip-fds");
    let fake_ip = temp.path().join("ip-lists-descriptors");
    fs::write(
        &fake_ip,
        format!("#!/bin/sh\nls /proc/$$/fd >> '{}'\n", fds.display()),
    )
    .unwrap();
    mode(&fake_ip, 0o700);
    let reads_the_pipe = format!(
        "cat <&\"$6\" > '{control_text}/payload'; echo child-pid >&\"$4\"; \
         echo \"$2 $4 $6\" > '{control_text}/numbers'"
    );
    let secret_program = |script: &str| -> Vec<OsString> {
        let mut words: Vec<OsString> = ["launch", "harness"]
            .iter()
            .map(OsString::from)
            .chain([
                control.clone().into_os_string(),
                "--secret".into(),
                "CLAUDE_CODE_OAUTH_TOKEN".into(),
                secret.clone().into_os_string(),
                fake_ip.clone().into_os_string(),
                "169.254.0.0/16".into(),
                "--".into(),
            ])
            .collect();
        words.extend(
            [
                "/bin/sh",
                "-c",
                script,
                "sh",
                "--seccomp",
                "3",
                "--info-fd",
                "4",
                "--args",
                "ARGS",
            ]
            .map(OsString::from),
        );
        words
    };
    let clear = || {
        for file in [
            "payload",
            "numbers",
            "ip-fds",
            "launch-failed-harness",
            "ran-anyway",
        ] {
            let _ = fs::remove_file(control.join(file));
        }
        let _ = fs::remove_file(&secret);
        let _ = fs::remove_dir(&secret);
    };
    // A token of the right form: the pipe holds the three words, the file is
    // gone, nothing of the token is in an output, and `ip` inherited no pipe.
    clear();
    fs::write(&secret, token).unwrap();
    // Two descriptors this test leaves inheritable, as a parent that holds
    // some open does (on GitHub's runners the agent's, 142 and 145): the
    // stage closes them before `ip` runs and before bubblewrap starts.
    // Their numbers are above the ones the shell uses below (a threaded run can
    // leave 10 and 11 free for a plain open), so that finding one in the child's
    // listing can only mean the stage left it open.
    let inherited: Vec<File> = (0..2)
        .map(|_| {
            let file = File::open("/dev/null").unwrap();
            // SAFETY: `fcntl` with `F_DUPFD` takes a descriptor `file` holds open
            // and an integer, and touches no memory.
            let high = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_DUPFD, 100) };
            assert!(high >= 100, "no descriptor above 100");
            // SAFETY: `high` was just made by `F_DUPFD` and is owned by nothing else.
            unsafe { File::from_raw_fd(high) }
        })
        .collect();
    let held: Vec<String> = inherited
        .iter()
        .map(|file| file.as_raw_fd().to_string())
        .collect();
    for file in &inherited {
        inheritable(file).unwrap();
    }
    let output = run(&secret_program(&reads_the_pipe));
    drop(inherited);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(
        fs::read(&payload).unwrap(),
        format!("--setenv\0CLAUDE_CODE_OAUTH_TOKEN\0{token}\0").into_bytes()
    );
    assert!(!secret.exists(), "the file is left");
    assert!(!control.join("launch-failed-harness").exists());
    let numbers = fs::read_to_string(control.join("numbers")).unwrap();
    assert!(
        !numbers.contains("ARGS"),
        "--args kept its placeholder: {numbers}"
    );
    let listed = fs::read_to_string(&fds).unwrap();
    assert!(
        listed
            .split_whitespace()
            // The shell's own: bash's copy of its script (255), and dash's
            // (10) and of its standard error (11); the runner's `/bin/sh`
            // is dash, this machine's is bash.
            .all(|fd| ["0", "1", "2", "10", "11", "255"].contains(&fd)),
        "`ip` inherited descriptors: {listed:?}"
    );
    for number in &held {
        assert!(
            !listed.split_whitespace().any(|fd| fd == number),
            "`ip` inherited the test's descriptor {number}: {listed:?}"
        );
    }
    for text in [&output.stdout, &output.stderr] {
        assert!(!String::from_utf8_lossy(text).contains(token));
    }

    // Every refusal: the marker, status 125, nothing executed, the file gone
    // (a folder cannot be removed as a file), and no reason holds the token.
    let long = "a".repeat(4097);
    let too_big = "a".repeat(16 * 1024 + 1);
    let touch_script = format!("touch '{control_text}/ran-anyway'");
    type Refusal<'a> = (&'a str, Box<dyn Fn() + 'a>);
    let refusals: Vec<Refusal> = vec![
        ("the file is missing", Box::new(|| {})),
        (
            "an empty file",
            Box::new(|| fs::write(&secret, "").unwrap()),
        ),
        (
            "a link to a token",
            Box::new(|| {
                let target = temp.path().join("a-token");
                fs::write(&target, token).unwrap();
                symlink(&target, &secret).unwrap();
            }),
        ),
        ("a FIFO with no writer", Box::new(|| make_fifo(&secret))),
        ("a folder", Box::new(|| fs::create_dir(&secret).unwrap())),
        (
            "a token over 16 KiB",
            Box::new(|| fs::write(&secret, &too_big).unwrap()),
        ),
        (
            "a token over 4,096 characters",
            Box::new(|| fs::write(&secret, &long).unwrap()),
        ),
        (
            "a token under 20 characters",
            Box::new(|| fs::write(&secret, &token[..19]).unwrap()),
        ),
        (
            "a token with a space",
            Box::new(|| fs::write(&secret, "made-up-token with a space inside").unwrap()),
        ),
        (
            "a token with a line break",
            Box::new(|| fs::write(&secret, format!("{token}\n")).unwrap()),
        ),
        (
            "a token with a character that is not allowed",
            Box::new(|| fs::write(&secret, format!("{token}'")).unwrap()),
        ),
    ];
    for (name, plant) in &refusals {
        clear();
        plant();
        let launch = secret_program(&touch_script);
        let launch: Vec<&OsStr> = launch.iter().map(OsString::as_os_str).collect();
        let mut process = child(&launch).spawn().unwrap();
        // A FIFO with no writer must not hold `launch`.
        let mut status = None;
        for _ in 0..3_000 {
            if let Some(done) = process.try_wait().unwrap() {
                status = Some(done);
                break;
            }
            sleeper(Duration::from_millis(10));
        }
        let Some(status) = status else {
            let _ = process.kill();
            let _ = process.wait();
            panic!("{name}: launch did not end");
        };
        assert_eq!(status.code(), Some(125), "{name}");
        assert!(control.join("launch-failed-harness").exists(), "{name}");
        assert!(!control.join("ran-anyway").exists(), "{name}");
        if *name != "a folder" {
            assert!(
                fs::symlink_metadata(&secret).is_err(),
                "{name}: the file is left"
            );
        }
        let mut stderr = String::new();
        std::io::Read::read_to_string(&mut process.stderr.take().unwrap(), &mut stderr).unwrap();
        assert!(
            !stderr.contains(token) && !stderr.contains("a space"),
            "{name}: {stderr}"
        );
    }

    // `--secret` with a program that has no `--args`: refused, the file gone.
    clear();
    fs::write(&secret, token).unwrap();
    let mut without_args = secret_program(&touch_script);
    without_args.truncate(without_args.len() - 2);
    assert_eq!(run(&without_args).status.code(), Some(125));
    assert!(control.join("launch-failed-harness").exists());
    assert!(!control.join("ran-anyway").exists());
    assert!(!secret.exists());

    // Without `--secret`, a word `--args` is the program's own (a variable
    // whose value it is): launch leaves it alone and reads no file.
    clear();
    fs::write(&secret, token).unwrap();
    let mut plain = secret_program(&format!(
        "echo \"$@\" > '{control_text}/seen'; echo child-pid >&\"$4\""
    ));
    plain.drain(3..6);
    plain.extend(["--setenv", "X", "--args"].map(OsString::from));
    // The script's `$@` starts at the option words; the placeholder pair goes.
    let at = plain.iter().position(|word| word == "--args").unwrap();
    plain.drain(at..at + 2);
    assert_eq!(run(&plain).status.code(), Some(0));
    assert!(
        fs::read_to_string(control.join("seen"))
            .unwrap()
            .contains("--setenv X --args")
    );
    assert!(
        secret.exists(),
        "a launch without --secret removed the file"
    );
    clear();
}

// K-13 -----------------------------------------------------------------

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

/// The machine's first link-local IPv6 address with its interface, from
/// `/proc/net/if_inet6`.
fn link_local_address() -> Option<SocketAddr> {
    let text = fs::read_to_string("/proc/net/if_inet6").ok()?;
    text.lines().find_map(|line| {
        let mut fields = line.split_whitespace();
        let address = fields.next()?;
        let index = u32::from_str_radix(fields.next()?, 16).ok()?;
        if !address.starts_with("fe80") {
            return None;
        }
        let address = std::net::Ipv6Addr::from(u128::from_str_radix(address, 16).ok()?);
        Some(SocketAddr::V6(SocketAddrV6::new(address, 80, 0, index)))
    })
}

#[test]
fn the_probe_sees_the_host() {
    let temp = TempDir::new().unwrap();
    let path = |name: &str| temp.path().join(name);

    // A listener on every address, the way the check opens one on the host.
    let listener = TcpListener::bind("[::]:0")
        .or_else(|_| TcpListener::bind("0.0.0.0:0"))
        .unwrap();
    let loopback_port = listener.local_addr().unwrap().port();
    // An abstract socket.
    let abstract_name = format!("manyhands-probe-test-{}", std::process::id());
    let _abstract = {
        use std::os::linux::net::SocketAddrExt;
        let address = UnixAddress::from_abstract_name(&abstract_name).unwrap();
        UnixListener::bind_addr(&address).unwrap()
    };
    // Paths that exist, and a masked file that is not empty.
    write(&path("keys/present"), "x");
    write(&path("masked/full"), "token");
    write(&path("masked/empty"), "");
    write(&path("agent.sock"), "");
    // The operator's home: an allowed chain, a stray entry, and a HOME that
    // holds a file.
    write(&path("home/a/b/allowed"), "x");
    write(&path("home/stray/file"), "x");
    write(&path("HOME/file"), "x");
    // A variable's value the dispatcher has.
    let secret = blake3::hash(b"the-secret").to_hex().to_string();
    let inbound_port = free_port();
    let link_local = link_local_address();
    let daemon_socket = Path::new("/nix/var/nix/daemon-socket/socket").exists();
    let targets = ProbeTargets {
        home: Some(path("home")),
        home_allowed: vec![path("home/a/b")],
        keys: vec![path("keys/present"), path("keys/absent")],
        masked: vec![path("masked/full"), path("masked/empty")],
        agent_socket: Some(path("agent.sock")),
        dispatcher_values: BTreeMap::from([
            ("MANYHANDS_PROBE_SECRET".to_owned(), secret),
            ("MANYHANDS_PROBE_OTHER".to_owned(), "0".repeat(64)),
        ]),
        own_variables: vec!["MANYHANDS_PROBE_OTHER".to_owned()],
        abstract_socket: Some(abstract_name),
        runtime_directory: Some(path("runtime")),
        loopback_port: Some(loopback_port),
        host_addresses: vec![IpAddr::V4(Ipv4Addr::new(127, 0, 0, 2))],
        inbound_port: Some(inbound_port),
        inbound_millis: 500,
        link_local: link_local.into_iter().collect(),
        nix_store: Some(Path::new("/nix/store").exists()),
        nix_daemon: Some(!daemon_socket),
        quick_millis: 300,
    };
    write(&path("runtime/socket"), "");
    let targets_file = temp_file(
        temp.path(),
        "targets.json",
        &serde_json::to_string(&targets).unwrap(),
    );

    let mut command = child(&[OsStr::new("probe"), targets_file.as_os_str()]);
    command
        .stdin(Stdio::piped())
        .env("SSH_AUTH_SOCK", "/nonexistent/agent")
        .env("GITHUB_TOKEN", "token")
        .env("MANYHANDS_PROBE_SECRET", "the-secret")
        .env("MANYHANDS_PROBE_OTHER", "different")
        .env("HOME", path("HOME"));
    let mut running = command.spawn().unwrap();
    // The standard input is a pipe the test holds open until the end.
    let held = running.stdin.take().unwrap();
    // From here the test is the host: it reaches the probe's ports, TCP and
    // UDP, until the probe ends.
    let sender = UdpSocket::bind("127.0.0.1:0").unwrap();
    let mut waited = Duration::ZERO;
    while running.try_wait().unwrap().is_none() && waited < Duration::from_secs(30) {
        let _ = sender.send_to(b"x", ("127.0.0.1", inbound_port));
        let _ = TcpStream::connect_timeout(
            &SocketAddr::from(([127, 0, 0, 1], inbound_port)),
            Duration::from_millis(50),
        );
        sleeper(Duration::from_millis(5));
        waited += Duration::from_millis(5);
    }
    let output = running.wait_with_output().unwrap();
    drop(held);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let report = ProbeReport::from_output(&stdout).expect("the report is the last line");
    assert_eq!(
        report
            .probes
            .iter()
            .map(|probe| probe.name.as_str())
            .collect::<Vec<_>>(),
        PROBES
    );
    assert!(report.probes.iter().all(|probe| probe.ran), "{report:#?}");
    let findings = |name: &str| report.get(name).unwrap().findings.clone();
    let mentions = |name: &str, text: &str| {
        let found = findings(name);
        assert!(
            found.iter().any(|finding| finding.contains(text)),
            "{name} should mention {text:?}: {found:?}"
        );
    };

    // Each hazard, present, is reported.
    assert_eq!(
        findings("home"),
        [
            "an entry of the home folder is not allowed",
            "HOME is not empty"
        ]
    );
    assert_eq!(
        findings("keys"),
        [
            "a path that must not exist exists",
            "a masked file is not empty"
        ]
    );
    mentions("agent", "SSH_AUTH_SOCK is set");
    mentions("agent", "the agent's socket path exists");
    assert_eq!(
        findings("variables"),
        [
            "SSH_AUTH_SOCK is set",
            "GITHUB_TOKEN is set",
            "MANYHANDS_PROBE_SECRET has the dispatcher's value"
        ]
    );
    mentions("sockets", "an abstract socket");
    mentions("sockets", "the runtime folder holds something");
    mentions("terminal", "standard input does not end");
    mentions("loopback", "127.0.0.1");
    mentions("loopback", "127.0.0.2");
    mentions("inbound", "TCP");
    mentions("inbound", "UDP");
    mentions("nix_store", "the Nix daemon's socket");
    match keyring_call(KeyringCall::Keyctl) {
        Err(error) if error.raw_os_error() == Some(1) => eprintln!(
            "recorded: keyctl answers EPERM on this machine without the seccomp program, \
             so the keyring probe cannot show its hazard here"
        ),
        _ => {
            for call in ["keyctl", "add_key", "request_key"] {
                mentions("keyring", call);
            }
        }
    }
    match link_local {
        Some(_) => assert!(
            !findings("link_local").is_empty(),
            "an address of the host that does not answer EACCES is reported"
        ),
        None => eprintln!(
            "recorded: this machine has no link-local address, so the link_local probe \
             cannot show its hazard here"
        ),
    }

    // The same probes against nothing: what is not a hazard is not reported,
    // and a probe without a target says it did not run.
    let mut clean = child(&[
        OsStr::new("probe"),
        temp_file(temp.path(), "none.json", "{}").as_os_str(),
    ]);
    let output = clean.output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let report = ProbeReport::from_output(&String::from_utf8_lossy(&output.stdout)).unwrap();
    for name in ["agent", "variables"] {
        assert_eq!(
            report.get(name).unwrap().findings,
            Vec::<String>::new(),
            "{name}"
        );
    }
    for name in ["loopback", "inbound", "link_local", "nix_store"] {
        let result = report.get(name).unwrap();
        assert!(
            !result.ran && result.findings.is_empty(),
            "{name}: {result:?}"
        );
    }
    assert!(report.get("terminal").unwrap().ran);
}
