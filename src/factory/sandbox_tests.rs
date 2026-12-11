//! The sandbox's tools, the test gate, and the builder of its command lines.
#![cfg_attr(not(unix), allow(dead_code, unused_imports))]

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use super::sandbox::{
    ABSENT_VARIABLES, Arch, Blocked, LoginMount, MOUNTED, Mask, MissingTool, Mount, SandboxCommand,
    SandboxSpec, Shape, StageSelector, Tools, WorkerMounts, WorkerProgram, command, masks,
    resolv_target, resolve_through, seccomp_program,
};
use super::sandbox_support::sandbox_gate;

/// Directories on a `PATH`, joined as the platform does.
fn join(directories: &[&std::path::Path]) -> OsString {
    std::env::join_paths(directories).unwrap()
}

/// `Tools::find` over directories holding fake programs. Every row runs and
/// every failing row is reported together.
#[cfg(unix)]
#[test]
fn tools_are_found_in_order() {
    use std::fs;
    use std::os::unix::fs::{PermissionsExt, symlink};
    use std::path::{Path, PathBuf};
    use tempfile::TempDir;

    fn program(directory: &Path, name: &str, mode: u32) -> PathBuf {
        let path = directory.join(name);
        fs::write(&path, "#!/bin/sh\n").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
        path
    }

    // Row: all three in the first entry; a later entry is not looked at.
    let all_first = TempDir::new().unwrap();
    let a = program(all_first.path(), "bwrap", 0o755);
    let b = program(all_first.path(), "pasta", 0o755);
    let c = program(all_first.path(), "ip", 0o755);
    let later = TempDir::new().unwrap();
    program(later.path(), "bwrap", 0o755);
    program(later.path(), "pasta", 0o755);
    program(later.path(), "ip", 0o755);

    // Row: each name is looked up on its own, so the tools may come from
    // different entries, and the first holder of a name wins.
    let bwrap_only = TempDir::new().unwrap();
    let b1 = program(bwrap_only.path(), "bwrap", 0o755);
    let pasta_and_ip = TempDir::new().unwrap();
    let p2 = program(pasta_and_ip.path(), "pasta", 0o755);
    let i2 = program(pasta_and_ip.path(), "ip", 0o755);
    let ip_late = TempDir::new().unwrap();
    program(ip_late.path(), "ip", 0o755);

    // Row: a file that is not executable, a directory and a dangling link are
    // skipped, and the next entry answers.
    let skipping = TempDir::new().unwrap();
    program(skipping.path(), "bwrap", 0o644);
    fs::create_dir(skipping.path().join("pasta")).unwrap();
    symlink(skipping.path().join("nowhere"), skipping.path().join("ip")).unwrap();
    let answering = TempDir::new().unwrap();
    let skipped_b = program(answering.path(), "bwrap", 0o755);
    let skipped_p = program(answering.path(), "pasta", 0o755);
    let skipped_i = program(answering.path(), "ip", 0o755);

    // Row: pasta is a link to passt (as on Nix); the link's path is kept.
    let linked = TempDir::new().unwrap();
    let passt = program(linked.path(), "passt", 0o755);
    let link = linked.path().join("pasta");
    symlink(&passt, &link).unwrap();
    program(linked.path(), "bwrap", 0o755);
    program(linked.path(), "ip", 0o755);

    // Row: a relative entry never counts, though it reaches a directory with
    // the tools; an empty entry is relative too.
    let hidden = TempDir::new().unwrap();
    program(hidden.path(), "bwrap", 0o755);
    program(hidden.path(), "pasta", 0o755);
    program(hidden.path(), "ip", 0o755);
    let cwd = std::env::current_dir().unwrap();
    let mut relative = PathBuf::new();
    for _ in cwd.components().skip(1) {
        relative.push("..");
    }
    relative.push(hidden.path().strip_prefix("/").unwrap());

    // Rows for the missing tool: pasta is looked for before ip.
    let only_bwrap = TempDir::new().unwrap();
    program(only_bwrap.path(), "bwrap", 0o755);
    let bwrap_and_ip = TempDir::new().unwrap();
    program(bwrap_and_ip.path(), "bwrap", 0o755);
    program(bwrap_and_ip.path(), "ip", 0o755);
    let only_ip = TempDir::new().unwrap();
    program(only_ip.path(), "ip", 0o755);

    let found = |bwrap: &Path, pasta: &Path, ip: &Path| {
        Ok(Tools {
            bwrap: bwrap.to_path_buf(),
            pasta: pasta.to_path_buf(),
            ip: ip.to_path_buf(),
        })
    };
    let rows: Vec<(&str, OsString, Result<Tools, MissingTool>)> = vec![
        (
            "all three in the first entry",
            join(&[all_first.path(), later.path()]),
            found(&a, &b, &c),
        ),
        (
            "each name takes its own first holder",
            join(&[bwrap_only.path(), pasta_and_ip.path(), ip_late.path()]),
            found(&b1, &p2, &i2),
        ),
        (
            "unusable candidates are skipped",
            join(&[skipping.path(), answering.path()]),
            found(&skipped_b, &skipped_p, &skipped_i),
        ),
        (
            "a link is kept as found",
            join(&[linked.path()]),
            found(
                &linked.path().join("bwrap"),
                &link,
                &linked.path().join("ip"),
            ),
        ),
        (
            "a relative entry does not count",
            join(&[&relative, Path::new("")]),
            Err(MissingTool::Bwrap),
        ),
        (
            "a relative entry yields to a later absolute one",
            join(&[&relative, only_bwrap.path(), all_first.path()]),
            found(&only_bwrap.path().join("bwrap"), &b, &c),
        ),
        ("an empty path", OsString::new(), Err(MissingTool::Bwrap)),
        (
            "bwrap found, pasta and ip not",
            join(&[only_bwrap.path()]),
            Err(MissingTool::Pasta),
        ),
        (
            "bwrap and ip found, pasta not",
            join(&[bwrap_and_ip.path()]),
            Err(MissingTool::Pasta),
        ),
        (
            "ip found, bwrap not",
            join(&[only_ip.path()]),
            Err(MissingTool::Bwrap),
        ),
    ];

    let mut failures = Vec::new();
    for (name, path, expected) in &rows {
        let actual = Tools::find(path);
        if &actual != expected {
            failures.push(format!("{name}: expected {expected:?}, got {actual:?}"));
        }
    }
    assert!(failures.is_empty(), "rows failed:\n{}", failures.join("\n"));
}

#[test]
fn missing_tools_are_named() {
    let names: Vec<_> = [MissingTool::Bwrap, MissingTool::Pasta, MissingTool::Ip]
        .into_iter()
        .map(MissingTool::name)
        .collect();
    assert_eq!(names, ["bwrap", "pasta", "ip"]);
}

/// The gate with no tools on `PATH`: a skip returns `None`, a required
/// sandbox panics naming the first missing tool.
#[test]
fn the_gate_skips_or_fails_without_tools() {
    assert!(sandbox_gate("some_test", false, &OsString::new()).is_none());
    let failure = std::panic::catch_unwind(|| sandbox_gate("some_test", true, &OsString::new()))
        .expect_err("a required sandbox without tools must panic");
    let message = failure
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| failure.downcast_ref::<&str>().map(|text| text.to_string()))
        .unwrap_or_default();
    assert!(
        message.contains("bwrap") && message.contains("some_test"),
        "the panic should name the test and the tool: {message}"
    );
}

// ---------------------------------------------------------------------------
// The builder: arguments, environment, seccomp program, resolv target, masks.
// ---------------------------------------------------------------------------

fn os(items: &[&str]) -> Vec<OsString> {
    items.iter().map(OsString::from).collect()
}

fn pairs(items: &[(&str, &str)]) -> Vec<(OsString, OsString)> {
    items
        .iter()
        .map(|(name, value)| (OsString::from(name), OsString::from(value)))
        .collect()
}

fn cat(parts: Vec<Vec<OsString>>) -> Vec<OsString> {
    parts.into_iter().flatten().collect()
}

fn fixed_tools() -> Tools {
    Tools {
        bwrap: PathBuf::from("/t/bwrap"),
        pasta: PathBuf::from("/t/pasta"),
        ip: PathBuf::from("/t/ip"),
    }
}

fn production_program() -> WorkerProgram {
    let program = WorkerProgram::production(PathBuf::from("/opt/mh/manyhands-cli"));
    assert_eq!(program.prefix, os(&["--factory-worker"]));
    assert_eq!(program.selector, StageSelector::Arguments);
    program
}

fn mount(source: &str, target: &str) -> Mount {
    Mount {
        source: PathBuf::from(source),
        target: PathBuf::from(target),
    }
}

fn real_mounts() -> WorkerMounts {
    WorkerMounts {
        work: mount("/f/workers/w1", "/f/workers/w1"),
        input: mount("/f/exchange/w1/in", "/f/exchange/w1/in"),
        output: mount("/f/exchange/w1/out", "/f/exchange/w1/out"),
    }
}

/// bwrap's first group of arguments (K-2's flags).
fn head(uid: &str, gid: &str, net: bool) -> Vec<OsString> {
    let mut args = os(&[
        "--die-with-parent",
        "--new-session",
        "--unshare-user",
        "--uid",
        uid,
        "--gid",
        gid,
        "--cap-drop",
        "ALL",
        "--unshare-pid",
        "--unshare-ipc",
        "--unshare-uts",
        "--unshare-cgroup-try",
    ]);
    if net {
        args.push("--unshare-net".into());
    }
    args.extend(os(&["--seccomp", "3", "--info-fd", "4"]));
    args
}

/// `--clearenv` and one `--setenv` per variable.
fn environment(variables: &[(&str, &str)]) -> Vec<OsString> {
    let mut args = os(&["--clearenv"]);
    for (name, value) in variables {
        args.extend(os(&["--setenv", name, value]));
    }
    args
}

/// The system mounts, the runtime folders and the program, up to the
/// shape's own mounts.
fn system(daemon: bool, uid: &str) -> Vec<OsString> {
    let mut args = Vec::new();
    for folder in [
        "/usr",
        "/bin",
        "/sbin",
        "/lib",
        "/lib32",
        "/lib64",
        "/etc",
        "/nix/store",
        "/nix/var/nix/profiles",
    ] {
        args.extend(os(&["--ro-bind-try", folder, folder]));
    }
    if daemon {
        args.extend(os(&[
            "--ro-bind",
            "/nix/var/nix/daemon-socket",
            "/nix/var/nix/daemon-socket",
        ]));
    }
    args.extend(os(&[
        "--proc",
        "/proc",
        "--dev",
        "/dev",
        "--tmpfs",
        "/tmp",
        "--tmpfs",
        "/run",
        "--ro-bind-try",
        "/run/current-system",
        "/run/current-system",
        "--perms",
        "0700",
        "--dir",
    ]));
    args.push(format!("/run/user/{uid}").into());
    args.extend(os(&[
        "--ro-bind",
        "/opt/mh/manyhands-cli",
        "/run/manyhands/bin/manyhands-cli",
    ]));
    args
}

/// K-3's set variables for a work folder `work` and a home.
fn set_variables(work: &str, home: &str, uid: &str) -> Vec<(String, String)> {
    let runtime = format!("/run/user/{uid}");
    [
        ("HOME", home.to_string()),
        ("TMPDIR", "/tmp".to_string()),
        ("XDG_RUNTIME_DIR", runtime),
        ("MANYHANDS_DATA_DIR", format!("{work}/data")),
        ("CARGO_HOME", format!("{work}/cache/cargo")),
        ("CARGO_TARGET_DIR", format!("{work}/build/cargo")),
        ("XDG_CACHE_HOME", format!("{work}/cache/xdg")),
        ("npm_config_cache", format!("{work}/cache/npm")),
        ("NO_COLOR", "1".to_string()),
    ]
    .into_iter()
    .map(|(name, value)| (name.to_string(), value))
    .collect()
}

fn setenvs_with(
    passed: &[(&str, &str)],
    set: &[(String, String)],
    tail: &[(&str, &str)],
) -> Vec<OsString> {
    let all: Vec<(&str, &str)> = passed
        .iter()
        .copied()
        .chain(
            set.iter()
                .map(|(name, value)| (name.as_str(), value.as_str())),
        )
        .chain(tail.iter().copied())
        .collect();
    environment(&all)
}

/// Every row's whole command and environment, from fixed specs. Every row
/// runs and every failing row is reported together.
#[cfg(unix)]
#[test]
fn the_arguments() {
    let tools = fixed_tools();
    let program = production_program();
    let mounts = real_mounts();
    let control = PathBuf::from("/f/exchange/w1");
    let work = PathBuf::from("/f/workers/w1");
    let passed = pairs(&[
        ("PATH", "/usr/bin:/bin"),
        ("LANG", "en_US.UTF-8"),
        ("SSH_AUTH_SOCK", "/run/user/1000/agent"),
    ]);
    let base = SandboxSpec {
        shape: Shape::Prepare,
        tools: &tools,
        program: &program,
        mounts: &mounts,
        control: &control,
        read_only: &[],
        masks: &[],
        nix_daemon: false,
        resolv_target: None,
        blocked: &[],
        chdir: &work,
        uid: 1000,
        gid: 100,
        passed: &passed,
        sources: &[],
        login: None,
        profile: &[],
    };
    let mut failures = Vec::new();
    let mut check =
        |name: &str, spec: &SandboxSpec, inner: &[OsString], expected: SandboxCommand| {
            let actual = command(spec, inner);
            if actual != expected {
                failures.push(format!(
                    "{name}:\n  expected {expected:#?}\n  got      {actual:#?}"
                ));
            }
        };

    // Row: prepare, no daemon, equal mounts: the program's `launch`, the
    // network namespace, the work folder writable, the input read-only.
    check(
        "prepare",
        &base,
        &[],
        SandboxCommand {
            program: PathBuf::from("/opt/mh/manyhands-cli"),
            args: os(&[
                "--factory-worker",
                "launch",
                "prepare",
                "/f/exchange/w1",
                "--",
                "/t/bwrap",
                "--die-with-parent",
                "--new-session",
                "--unshare-user",
                "--uid",
                "1000",
                "--gid",
                "100",
                "--cap-drop",
                "ALL",
                "--unshare-pid",
                "--unshare-ipc",
                "--unshare-uts",
                "--unshare-cgroup-try",
                "--unshare-net",
                "--seccomp",
                "3",
                "--info-fd",
                "4",
                "--clearenv",
                "--setenv",
                "PATH",
                "/run/manyhands/bin:/usr/bin:/bin",
                "--setenv",
                "LANG",
                "en_US.UTF-8",
                "--setenv",
                "HOME",
                "/f/workers/w1/home",
                "--setenv",
                "TMPDIR",
                "/tmp",
                "--setenv",
                "XDG_RUNTIME_DIR",
                "/run/user/1000",
                "--setenv",
                "MANYHANDS_DATA_DIR",
                "/f/workers/w1/data",
                "--setenv",
                "CARGO_HOME",
                "/f/workers/w1/cache/cargo",
                "--setenv",
                "CARGO_TARGET_DIR",
                "/f/workers/w1/build/cargo",
                "--setenv",
                "XDG_CACHE_HOME",
                "/f/workers/w1/cache/xdg",
                "--setenv",
                "npm_config_cache",
                "/f/workers/w1/cache/npm",
                "--setenv",
                "NO_COLOR",
                "1",
                "--ro-bind-try",
                "/usr",
                "/usr",
                "--ro-bind-try",
                "/bin",
                "/bin",
                "--ro-bind-try",
                "/sbin",
                "/sbin",
                "--ro-bind-try",
                "/lib",
                "/lib",
                "--ro-bind-try",
                "/lib32",
                "/lib32",
                "--ro-bind-try",
                "/lib64",
                "/lib64",
                "--ro-bind-try",
                "/etc",
                "/etc",
                "--ro-bind-try",
                "/nix/store",
                "/nix/store",
                "--ro-bind-try",
                "/nix/var/nix/profiles",
                "/nix/var/nix/profiles",
                "--proc",
                "/proc",
                "--dev",
                "/dev",
                "--tmpfs",
                "/tmp",
                "--tmpfs",
                "/run",
                "--ro-bind-try",
                "/run/current-system",
                "/run/current-system",
                "--perms",
                "0700",
                "--dir",
                "/run/user/1000",
                "--ro-bind",
                "/opt/mh/manyhands-cli",
                "/run/manyhands/bin/manyhands-cli",
                "--bind",
                "/f/workers/w1",
                "/f/workers/w1",
                "--ro-bind",
                "/f/exchange/w1/in",
                "/f/exchange/w1/in",
                "--bind",
                "/f/exchange/w1/out",
                "/f/exchange/w1/out",
                "--chdir",
                "/f/workers/w1",
                "--",
                "/run/manyhands/bin/manyhands-cli",
                "--factory-worker",
                "prepare",
            ]),
            env: pairs(&[("PATH", "/usr/bin:/bin"), ("LANG", "en_US.UTF-8")]),
        },
    );

    // Row: prepare with two home sources and an imported login's file: each
    // source `--ro-bind-try` at its number, in order, after the worker's
    // folders, then the file read-only at its own name; `pack` and the harness
    // are not given them.
    let sources = [
        PathBuf::from("/nix/store/aaa-skills"),
        PathBuf::from("/home/o/.claude/CLAUDE.md"),
    ];
    let login = Some(LoginMount::File(PathBuf::from(
        "/f/logins/opencode/auth.json",
    )));
    let plain = command(&base, &[]);
    let at = plain
        .args
        .iter()
        .position(|argument| argument == "--chdir")
        .expect("the working directory");
    let mut with_sources = plain.clone();
    with_sources.args.splice(
        at..at,
        os(&[
            "--ro-bind-try",
            "/nix/store/aaa-skills",
            "/run/manyhands/sources/0",
            "--ro-bind-try",
            "/home/o/.claude/CLAUDE.md",
            "/run/manyhands/sources/1",
            "--ro-bind",
            "/f/logins/opencode/auth.json",
            "/run/manyhands/login/auth.json",
        ]),
    );
    check(
        "prepare with sources and an imported login",
        &SandboxSpec {
            sources: &sources,
            login: login.clone(),
            ..base.clone()
        },
        &[],
        with_sources,
    );
    for shape in [Shape::Pack, Shape::Harness] {
        let bare = SandboxSpec {
            shape,
            ..base.clone()
        };
        check(
            "only prepare is given sources and a login",
            &SandboxSpec {
                sources: &sources,
                login: login.clone(),
                ..bare.clone()
            },
            &[],
            command(&bare, &[]),
        );
    }

    // Row: harness with the daemon, a resolv target under /run, prohibited
    // addresses (one repeating a fixed one), two sandbox_paths with a mask,
    // a host PATH with relative entries, a NIX_REMOTE of the host's own.
    let harness_passed = pairs(&[
        ("PATH", "bin:/usr/bin::/nix/x/bin"),
        ("LANG", "C"),
        ("NIX_REMOTE", "ssh://elsewhere"),
        ("TZ", "UTC"),
        ("GITHUB_TOKEN", "secret"),
    ]);
    let read_only = vec![PathBuf::from("/opt/toolchains"), PathBuf::from("/srv/rust")];
    let mask_list = vec![Mask(PathBuf::from(
        "/opt/toolchains/.cargo/credentials.toml",
    ))];
    let blocked = vec![
        Blocked {
            address: "192.0.2.7".parse().unwrap(),
            prefix: 32,
        },
        Blocked {
            address: "169.254.0.0".parse().unwrap(),
            prefix: 16,
        },
        Blocked {
            address: "fd00:db8::5".parse().unwrap(),
            prefix: 128,
        },
    ];
    let resolv = PathBuf::from("/run/systemd/resolve/stub-resolv.conf");
    let repo = PathBuf::from("/f/workers/w1/repo/ticket");
    let harness = SandboxSpec {
        shape: Shape::Harness,
        read_only: &read_only,
        masks: &mask_list,
        nix_daemon: true,
        resolv_target: Some(&resolv),
        blocked: &blocked,
        chdir: &repo,
        passed: &harness_passed,
        ..base.clone()
    };
    let inner = os(&["claude", "-p", "do the thing"]);
    let harness_bwrap = cat(vec![
        head("1000", "100", false),
        setenvs_with(
            &[
                ("PATH", "/run/manyhands/bin:/usr/bin:/nix/x/bin"),
                ("LANG", "C"),
                ("TZ", "UTC"),
                ("NIX_REMOTE", "daemon"),
            ],
            &set_variables("/f/workers/w1", "/f/workers/w1/home", "1000"),
            &[],
        ),
        system(true, "1000"),
        os(&[
            "--ro-bind",
            "/opt/toolchains",
            "/opt/toolchains",
            "--ro-bind",
            "/srv/rust",
            "/srv/rust",
            "--ro-bind",
            "/dev/null",
            "/opt/toolchains/.cargo/credentials.toml",
        ]),
        os(&[
            "--bind",
            "/f/workers/w1/repo",
            "/f/workers/w1/repo",
            "--bind",
            "/f/workers/w1/data",
            "/f/workers/w1/data",
            "--bind",
            "/f/workers/w1/home",
            "/f/workers/w1/home",
            "--bind",
            "/f/workers/w1/build",
            "/f/workers/w1/build",
            "--bind",
            "/f/workers/w1/cache",
            "/f/workers/w1/cache",
            "--ro-bind",
            "/f/exchange/w1/resolv.conf",
            "/run/systemd/resolve/stub-resolv.conf",
            "--chdir",
            "/f/workers/w1/repo/ticket",
            "--",
            "claude",
            "-p",
            "do the thing",
        ]),
    ]);
    let harness_expected = SandboxCommand {
        program: PathBuf::from("/t/pasta"),
        args: cat(vec![
            os(&[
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
                "198.18.0.53",
                "--",
                "/opt/mh/manyhands-cli",
                "--factory-worker",
                "launch",
                "harness",
                "/f/exchange/w1",
                "/t/ip",
                "169.254.0.0/16",
                "fe80::/10",
                "fd00:ec2::254/128",
                "100.100.100.200/32",
                "192.0.2.7/32",
                "fd00:db8::5/128",
                "--",
                "/t/bwrap",
            ]),
            harness_bwrap,
        ]),
        env: pairs(&[
            ("PATH", "/usr/bin:/nix/x/bin"),
            ("LANG", "C"),
            ("TZ", "UTC"),
        ]),
    };
    check("harness", &harness, &inner, harness_expected.clone());

    // Rows: the harness's login (K-5, R-5, R-6, R-33), as the harness row
    // with what the login adds. A token: `launch` is told its variable and
    // the hand-over file, and `--args` stands right after `--clearenv`, before
    // any `--setenv`, as a placeholder `launch` replaces; the token is in no
    // word. A shared login: its folder bound read-write after the worker's
    // folders. A profile's variables: `--setenv` pairs after the sandbox's
    // own. A login given to another shape is not used.
    let at = |args: &[OsString], word: &str| args.iter().position(|arg| arg == word).unwrap();
    let after_setenvs =
        |args: &[OsString]| args.iter().rposition(|arg| arg == "--setenv").unwrap() + 3;
    let with = |edit: &dyn Fn(&mut Vec<OsString>)| {
        let mut expected = harness_expected.clone();
        edit(&mut expected.args);
        expected
    };
    let token_variable = LoginMount::Variable("CLAUDE_CODE_OAUTH_TOKEN".to_owned());
    check(
        "harness with a token login",
        &SandboxSpec {
            login: Some(token_variable.clone()),
            ..harness.clone()
        },
        &inner,
        with(&|args| {
            let launch = at(args, "harness") + 2;
            args.splice(
                launch..launch,
                os(&[
                    "--secret",
                    "CLAUDE_CODE_OAUTH_TOKEN",
                    "/f/exchange/w1/secret-harness",
                ]),
            );
            let clear = at(args, "--clearenv") + 1;
            args.splice(clear..clear, os(&["--args", "ARGS"]));
        }),
    );
    let shared = PathBuf::from("/f/logins/codex");
    check(
        "harness with a shared login",
        &SandboxSpec {
            login: Some(LoginMount::Folder(shared.clone())),
            ..harness.clone()
        },
        &inner,
        with(&|args| {
            let resolv = args
                .windows(2)
                .position(|pair| pair[0] == "--ro-bind" && pair[1] == "/f/exchange/w1/resolv.conf")
                .unwrap();
            args.splice(
                resolv..resolv,
                os(&["--bind", "/f/logins/codex", "/run/manyhands/login"]),
            );
        }),
    );
    let profile = pairs(&[("X", "--args"), ("CODEX_HOME", "/f/workers/w1/home/.codex")]);
    check(
        "harness with the profile's variables",
        &SandboxSpec {
            profile: &profile,
            ..harness.clone()
        },
        &inner,
        with(&|args| {
            let end = after_setenvs(args);
            args.splice(
                end..end,
                os(&[
                    "--setenv",
                    "X",
                    "--args",
                    "--setenv",
                    "CODEX_HOME",
                    "/f/workers/w1/home/.codex",
                ]),
            );
        }),
    );
    check(
        "harness with a token login and a profile variable whose value is --args",
        &SandboxSpec {
            login: Some(token_variable.clone()),
            profile: &profile[..1],
            ..harness.clone()
        },
        &inner,
        with(&|args| {
            let launch = at(args, "harness") + 2;
            args.splice(
                launch..launch,
                os(&[
                    "--secret",
                    "CLAUDE_CODE_OAUTH_TOKEN",
                    "/f/exchange/w1/secret-harness",
                ]),
            );
            let clear = at(args, "--clearenv") + 1;
            args.splice(clear..clear, os(&["--args", "ARGS"]));
            let end = after_setenvs(args);
            args.splice(end..end, os(&["--setenv", "X", "--args"]));
        }),
    );
    for shape in [Shape::Prepare, Shape::Pack] {
        let plain = SandboxSpec {
            shape,
            ..base.clone()
        };
        check(
            "a token, a shared folder and a profile are the harness's alone",
            &SandboxSpec {
                login: Some(token_variable.clone()),
                profile: &profile,
                ..plain.clone()
            },
            &[],
            command(&plain, &[]),
        );
        check(
            "a shared folder is the harness's alone",
            &SandboxSpec {
                login: Some(LoginMount::Folder(shared.clone())),
                ..plain.clone()
            },
            &[],
            command(&plain, &[]),
        );
    }

    // Row: harness with nothing optional: no resolv bind, no host address,
    // only the four fixed prohibitions, a prefix past its family's width
    // cut to it, and the sandbox shows the network.
    let wide = vec![
        Blocked {
            address: "10.1.2.3".parse().unwrap(),
            prefix: 40,
        },
        Blocked {
            address: "2001:db8::1".parse().unwrap(),
            prefix: 200,
        },
    ];
    let bare_harness = SandboxSpec {
        shape: Shape::Harness,
        blocked: &wide,
        chdir: &repo,
        passed: &[],
        ..base.clone()
    };
    check(
        "harness with nothing optional",
        &bare_harness,
        &os(&["tool"]),
        SandboxCommand {
            program: PathBuf::from("/t/pasta"),
            args: cat(vec![
                os(&[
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
                    "198.18.0.53",
                    "--",
                    "/opt/mh/manyhands-cli",
                    "--factory-worker",
                    "launch",
                    "harness",
                    "/f/exchange/w1",
                    "/t/ip",
                    "169.254.0.0/16",
                    "fe80::/10",
                    "fd00:ec2::254/128",
                    "100.100.100.200/32",
                    "10.1.2.3/32",
                    "2001:db8::1/128",
                    "--",
                    "/t/bwrap",
                ]),
                head("1000", "100", false),
                setenvs_with(
                    &[],
                    &set_variables("/f/workers/w1", "/f/workers/w1/home", "1000"),
                    &[],
                ),
                system(false, "1000"),
                os(&[
                    "--bind",
                    "/f/workers/w1/repo",
                    "/f/workers/w1/repo",
                    "--bind",
                    "/f/workers/w1/data",
                    "/f/workers/w1/data",
                    "--bind",
                    "/f/workers/w1/home",
                    "/f/workers/w1/home",
                    "--bind",
                    "/f/workers/w1/build",
                    "/f/workers/w1/build",
                    "--bind",
                    "/f/workers/w1/cache",
                    "/f/workers/w1/cache",
                    "--chdir",
                    "/f/workers/w1/repo/ticket",
                    "--",
                    "tool",
                ]),
            ]),
            env: Vec::new(),
        },
    );

    // Row: the login (Part E): the harness's isolation, pasta and prohibited
    // addresses, `launch login`, the worker program's `login` stage as the
    // command, the signing-in home (`mounts.work`) as the only folder bound
    // and as `HOME`, `TERM` when the operator's terminal has one, a resolv
    // bind, and none of the work folder's variables or the worker's folders.
    let signing_in = WorkerMounts {
        work: mount(
            "/f/logins/.signing-in/codex/home",
            "/f/logins/.signing-in/codex/home",
        ),
        ..real_mounts()
    };
    let login_control = PathBuf::from("/f/logins/.signing-in/codex/control");
    let login_home = PathBuf::from("/f/logins/.signing-in/codex/home");
    let login_passed = pairs(&[
        ("PATH", "/usr/bin"),
        ("TERM", "xterm-256color"),
        ("GITHUB_TOKEN", "secret"),
    ]);
    let login = SandboxSpec {
        shape: Shape::Login,
        mounts: &signing_in,
        control: &login_control,
        resolv_target: Some(&resolv),
        blocked: &wide,
        chdir: &login_home,
        passed: &login_passed,
        ..base.clone()
    };
    let login_inner = os(&[
        "/f/logins/.signing-in/codex/home/export",
        "2",
        "codex",
        "export",
        "--",
        "codex",
        "login",
    ]);
    check(
        "login",
        &login,
        &login_inner,
        SandboxCommand {
            program: PathBuf::from("/t/pasta"),
            args: cat(vec![
                os(&[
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
                    "198.18.0.53",
                    "--",
                    "/opt/mh/manyhands-cli",
                    "--factory-worker",
                    "launch",
                    "login",
                    "/f/logins/.signing-in/codex/control",
                    "/t/ip",
                    "169.254.0.0/16",
                    "fe80::/10",
                    "fd00:ec2::254/128",
                    "100.100.100.200/32",
                    "10.1.2.3/32",
                    "2001:db8::1/128",
                    "--",
                    "/t/bwrap",
                ]),
                head("1000", "100", false),
                environment(&[
                    ("PATH", "/run/manyhands/bin:/usr/bin"),
                    ("TERM", "xterm-256color"),
                    ("HOME", "/f/logins/.signing-in/codex/home"),
                    ("TMPDIR", "/tmp"),
                    ("XDG_RUNTIME_DIR", "/run/user/1000"),
                ]),
                system(false, "1000"),
                os(&[
                    "--bind",
                    "/f/logins/.signing-in/codex/home",
                    "/f/logins/.signing-in/codex/home",
                    "--ro-bind",
                    "/f/logins/.signing-in/codex/control/resolv.conf",
                    "/run/systemd/resolve/stub-resolv.conf",
                    "--chdir",
                    "/f/logins/.signing-in/codex/home",
                    "--",
                    "/run/manyhands/bin/manyhands-cli",
                    "--factory-worker",
                    "login",
                    "/f/logins/.signing-in/codex/home/export",
                    "2",
                    "codex",
                    "export",
                    "--",
                    "codex",
                    "login",
                ]),
            ]),
            env: pairs(&[("PATH", "/usr/bin")]),
        },
    );

    // Row: pack over a check's scratch mounts (source and target differ),
    // run by the test binary: the stage and its arguments in a JSON
    // variable, outside and inside; the private home; the program's extra.
    let scratch = WorkerMounts {
        work: mount("/tmp/s/work", "/f/workers/.check"),
        input: mount("/tmp/s/in", "/f/exchange/.check/in"),
        output: mount("/tmp/s/out", "/f/exchange/.check/out"),
    };
    let test_program = WorkerProgram {
        path: PathBuf::from("/opt/mh/manyhands-cli"),
        prefix: os(&[
            "--exact",
            "factory::stage_tests::worker_child",
            "--nocapture",
        ]),
        selector: StageSelector::Variable,
        extra: pairs(&[("RUST_BACKTRACE", "1")]),
    };
    let scratch_control = PathBuf::from("/tmp/s");
    let scratch_chdir = PathBuf::from("/f/workers/.check");
    let scratch_passed = pairs(&[("PATH", "/usr/bin")]);
    let pack = SandboxSpec {
        shape: Shape::Pack,
        program: &test_program,
        mounts: &scratch,
        control: &scratch_control,
        chdir: &scratch_chdir,
        passed: &scratch_passed,
        ..base.clone()
    };
    let pack_inner_variable = serde_json::to_string(&["pack"]).unwrap();
    let pack_bwrap = cat(vec![
        head("1000", "100", true),
        setenvs_with(
            &[("PATH", "/run/manyhands/bin:/usr/bin")],
            &set_variables("/f/workers/.check", "/run/manyhands/home", "1000"),
            &[
                ("RUST_BACKTRACE", "1"),
                ("MANYHANDS_TEST_WORKER_ARGS", &pack_inner_variable),
            ],
        ),
        system(false, "1000"),
        os(&[
            "--ro-bind",
            "/tmp/s/work",
            "/f/workers/.check",
            "--ro-bind",
            "/tmp/s/in",
            "/f/exchange/.check/in",
            "--bind",
            "/tmp/s/out",
            "/f/exchange/.check/out",
            "--tmpfs",
            "/run/manyhands/home",
            "--chdir",
            "/f/workers/.check",
            "--",
            "/run/manyhands/bin/manyhands-cli",
            "--exact",
            "factory::stage_tests::worker_child",
            "--nocapture",
        ]),
    ]);
    let launch_words: Vec<String> = ["launch", "pack", "/tmp/s", "--", "/t/bwrap"]
        .iter()
        .map(|word| word.to_string())
        .chain(
            pack_bwrap
                .iter()
                .map(|argument| argument.to_str().unwrap().to_string()),
        )
        .collect();
    check(
        "pack over scratch mounts, run by the test binary",
        &pack,
        &[],
        SandboxCommand {
            program: PathBuf::from("/opt/mh/manyhands-cli"),
            args: os(&[
                "--exact",
                "factory::stage_tests::worker_child",
                "--nocapture",
            ]),
            env: pairs(&[
                ("PATH", "/usr/bin"),
                (
                    "MANYHANDS_TEST_WORKER_ARGS",
                    &serde_json::to_string(&launch_words).unwrap(),
                ),
            ]),
        },
    );

    // Row: the harness under the test binary: `launch` takes its words in
    // the variable, the harness's own command stays an ordinary command.
    let variable_harness = SandboxSpec {
        shape: Shape::Harness,
        program: &test_program,
        passed: &[],
        ..base.clone()
    };
    let variable_bwrap = cat(vec![
        head("1000", "100", false),
        setenvs_with(
            &[],
            &set_variables("/f/workers/w1", "/f/workers/w1/home", "1000"),
            &[("RUST_BACKTRACE", "1")],
        ),
        system(false, "1000"),
        os(&[
            "--bind",
            "/f/workers/w1/repo",
            "/f/workers/w1/repo",
            "--bind",
            "/f/workers/w1/data",
            "/f/workers/w1/data",
            "--bind",
            "/f/workers/w1/home",
            "/f/workers/w1/home",
            "--bind",
            "/f/workers/w1/build",
            "/f/workers/w1/build",
            "--bind",
            "/f/workers/w1/cache",
            "/f/workers/w1/cache",
            "--chdir",
            "/f/workers/w1",
            "--",
            "sh",
            "-c",
            "true",
        ]),
    ]);
    let variable_words: Vec<String> = [
        "launch",
        "harness",
        "/f/exchange/w1",
        "/t/ip",
        "169.254.0.0/16",
        "fe80::/10",
        "fd00:ec2::254/128",
        "100.100.100.200/32",
        "--",
        "/t/bwrap",
    ]
    .iter()
    .map(|word| word.to_string())
    .chain(
        variable_bwrap
            .iter()
            .map(|argument| argument.to_str().unwrap().to_string()),
    )
    .collect();
    check(
        "harness run by the test binary",
        &variable_harness,
        &os(&["sh", "-c", "true"]),
        SandboxCommand {
            program: PathBuf::from("/t/pasta"),
            args: os(&[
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
                "198.18.0.53",
                "--",
                "/opt/mh/manyhands-cli",
                "--exact",
                "factory::stage_tests::worker_child",
                "--nocapture",
            ]),
            env: pairs(&[(
                "MANYHANDS_TEST_WORKER_ARGS",
                &serde_json::to_string(&variable_words).unwrap(),
            )]),
        },
    );

    // Row: every folder `MOUNTED` lists is a read-only mount of every shape
    // (the one list `runnable_harnesses` reads), and no shape lets bwrap
    // keep a variable it did not set.
    for shape in [Shape::Prepare, Shape::Harness, Shape::Pack] {
        let spec = SandboxSpec {
            shape,
            ..base.clone()
        };
        let built = command(&spec, &[]);
        let bwrap_at = built
            .args
            .iter()
            .position(|argument| argument == "/t/bwrap");
        let Some(bwrap_at) = bwrap_at else {
            failures.push(format!("{shape:?}: no bwrap in {:?}", built.args));
            continue;
        };
        let arguments = &built.args[bwrap_at..];
        for folder in MOUNTED {
            let found = arguments.windows(3).any(|window| {
                (window[0] == "--ro-bind-try" || window[0] == "--ro-bind")
                    && window[1] == folder
                    && window[2] == folder
            });
            if !found {
                failures.push(format!("{shape:?}: {folder} is not a read-only mount"));
            }
        }
        if !arguments.iter().any(|argument| argument == "--clearenv") {
            failures.push(format!("{shape:?}: no --clearenv"));
        }
    }
    assert_eq!(MOUNTED.len(), 10);

    assert!(failures.is_empty(), "rows failed:\n{}", failures.join("\n"));
}

/// K-3: the variables the sandbox sets and passes, by shape, with the
/// dispatcher's environment holding everything.
#[cfg(unix)]
#[test]
fn the_environment() {
    let tools = fixed_tools();
    let program = WorkerProgram {
        extra: pairs(&[("EXTRA_TEST_VARIABLE", "kept")]),
        ..production_program()
    };
    let mounts = real_mounts();
    let control = PathBuf::from("/f/exchange/w1");
    let work = PathBuf::from("/f/workers/w1");

    // The dispatcher's whole environment: every name K-3 passes, a name it
    // sets, every name a probe checks absent, and others.
    let mut everything = pairs(&[
        ("PATH", "rel/bin:/usr/bin::/nix/store/x/bin:."),
        ("LANG", "en_US.UTF-8"),
        ("LANGUAGE", "en"),
        ("LC_ALL", "C"),
        ("LC_CTYPE", "C.UTF-8"),
        ("LC_MESSAGES", "fr"),
        ("TZ", "UTC"),
        ("TZDIR", "/usr/share/zoneinfo"),
        ("LOCALE_ARCHIVE", "/usr/lib/locale/locale-archive"),
        ("SSL_CERT_FILE", "/etc/ssl/ca.pem"),
        ("NIX_SSL_CERT_FILE", "/etc/ssl/ca.pem"),
        (
            "NIX_PATH",
            "nixpkgs=/nix/var/nix/profiles/per-user/root/channels",
        ),
        ("USER", "vince"),
        ("LOGNAME", "vince"),
        ("NIX_REMOTE", "ssh-ng://elsewhere"),
        ("HOME", "/home/vince"),
        ("TMPDIR", "/var/tmp"),
        ("XDG_RUNTIME_DIR", "/run/user/1000"),
        ("MANYHANDS_DATA_DIR", "/home/vince/.local/share/manyhands"),
        ("CARGO_HOME", "/home/vince/.cargo"),
        ("CARGO_TARGET_DIR", "/home/vince/target"),
        ("XDG_CACHE_HOME", "/home/vince/.cache"),
        ("npm_config_cache", "/home/vince/.npm"),
        ("NO_COLOR", "0"),
        ("EDITOR", "vim"),
        ("SHELL", "/bin/zsh"),
    ]);
    everything.extend(
        ABSENT_VARIABLES
            .iter()
            .map(|name| (OsString::from(name), OsString::from("operator's value"))),
    );
    // A second PATH and LANG: the first of a name is the one that counts.
    everything.extend(pairs(&[("PATH", "/second"), ("LANG", "second")]));

    let passed_names = [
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
    let set_names = [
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

    /// The sandbox's variables and the outer process's.
    type Variables = (Vec<(String, String)>, Vec<(String, String)>);

    /// The `--setenv` pairs after `--clearenv` in bwrap's arguments.
    fn setenv_pairs(command: &SandboxCommand) -> Vec<(String, String)> {
        let args: Vec<String> = command
            .args
            .iter()
            .map(|argument| argument.to_string_lossy().into_owned())
            .collect();
        let Some(start) = args
            .iter()
            .position(|argument| argument == "--clearenv")
            .map(|at| at + 1)
        else {
            return Vec::new();
        };
        let mut found = Vec::new();
        let mut at = start;
        while args.get(at).is_some_and(|argument| argument == "--setenv") {
            found.push((args[at + 1].clone(), args[at + 2].clone()));
            at += 3;
        }
        found
    }

    let spec_with = |shape: Shape, nix_daemon: bool, passed: &[(OsString, OsString)]| {
        let spec = SandboxSpec {
            shape,
            tools: &tools,
            program: &program,
            mounts: &mounts,
            control: &control,
            read_only: &[],
            masks: &[],
            nix_daemon,
            resolv_target: None,
            blocked: &[],
            chdir: &work,
            uid: 1000,
            gid: 100,
            passed,
            sources: &[],
            login: None,
            profile: &[],
        };
        setenv_and_env(&spec)
    };
    fn setenv_and_env(spec: &SandboxSpec) -> Variables {
        let built = command(spec, &[]);
        let outer = built
            .env
            .iter()
            .map(|(name, value)| {
                (
                    name.to_string_lossy().into_owned(),
                    value.to_string_lossy().into_owned(),
                )
            })
            .collect();
        (setenv_pairs(&built), outer)
    }

    let strings = |items: &[(&str, &str)]| -> Vec<(String, String)> {
        items
            .iter()
            .map(|(name, value)| (name.to_string(), value.to_string()))
            .collect()
    };
    let mut failures = Vec::new();

    // Row: the whole environment, a prepare sandbox, no daemon.
    let expected_passed = [
        ("PATH", "/run/manyhands/bin:/usr/bin:/nix/store/x/bin"),
        ("LANG", "en_US.UTF-8"),
        ("LANGUAGE", "en"),
        ("LC_ALL", "C"),
        ("LC_CTYPE", "C.UTF-8"),
        ("LC_MESSAGES", "fr"),
        ("TZ", "UTC"),
        ("TZDIR", "/usr/share/zoneinfo"),
        ("LOCALE_ARCHIVE", "/usr/lib/locale/locale-archive"),
        ("SSL_CERT_FILE", "/etc/ssl/ca.pem"),
        ("NIX_SSL_CERT_FILE", "/etc/ssl/ca.pem"),
        (
            "NIX_PATH",
            "nixpkgs=/nix/var/nix/profiles/per-user/root/channels",
        ),
        ("USER", "vince"),
        ("LOGNAME", "vince"),
    ];
    let expected_outer = strings(&[
        ("PATH", "/usr/bin:/nix/store/x/bin"),
        ("LANG", "en_US.UTF-8"),
        ("LANGUAGE", "en"),
        ("LC_ALL", "C"),
        ("LC_CTYPE", "C.UTF-8"),
        ("LC_MESSAGES", "fr"),
        ("TZ", "UTC"),
        ("TZDIR", "/usr/share/zoneinfo"),
        ("LOCALE_ARCHIVE", "/usr/lib/locale/locale-archive"),
        ("SSL_CERT_FILE", "/etc/ssl/ca.pem"),
        ("NIX_SSL_CERT_FILE", "/etc/ssl/ca.pem"),
        (
            "NIX_PATH",
            "nixpkgs=/nix/var/nix/profiles/per-user/root/channels",
        ),
        ("USER", "vince"),
        ("LOGNAME", "vince"),
    ]);
    let mut prepare_inner = strings(&expected_passed);
    prepare_inner.extend(set_variables("/f/workers/w1", "/f/workers/w1/home", "1000"));
    prepare_inner.push(("EXTRA_TEST_VARIABLE".into(), "kept".into()));
    let (inner, outer) = spec_with(Shape::Prepare, false, &everything);
    if inner != prepare_inner {
        failures.push(format!(
            "prepare: expected {prepare_inner:#?}, got {inner:#?}"
        ));
    }
    if outer != expected_outer {
        failures.push(format!(
            "prepare outer: expected {expected_outer:#?}, got {outer:#?}"
        ));
    }

    // Row: the daemon adds NIX_REMOTE=daemon after the passed variables and
    // before the set ones; the host's own NIX_REMOTE never passes.
    let mut with_daemon = strings(&expected_passed);
    with_daemon.push(("NIX_REMOTE".into(), "daemon".into()));
    with_daemon.extend(set_variables("/f/workers/w1", "/f/workers/w1/home", "1000"));
    with_daemon.push(("EXTRA_TEST_VARIABLE".into(), "kept".into()));
    let (inner, outer) = spec_with(Shape::Harness, true, &everything);
    if inner != with_daemon {
        failures.push(format!("harness with daemon: got {inner:#?}"));
    }
    if outer != expected_outer {
        failures.push(format!("harness outer: got {outer:#?}"));
    }

    // Row: the login has its own set: the home it is given, `TMPDIR` and
    // `XDG_RUNTIME_DIR`, and none of the work folder's variables (`NO_COLOR`
    // included); `TERM` follows the passed ones when the host has it, and
    // never otherwise.
    let mut login_inner = strings(&expected_passed);
    login_inner.extend(strings(&[
        ("HOME", "/f/workers/w1"),
        ("TMPDIR", "/tmp"),
        ("XDG_RUNTIME_DIR", "/run/user/1000"),
    ]));
    login_inner.push(("EXTRA_TEST_VARIABLE".into(), "kept".into()));
    let (inner, outer) = spec_with(Shape::Login, false, &everything);
    if inner != login_inner {
        failures.push(format!("login: expected {login_inner:#?}, got {inner:#?}"));
    }
    if outer != expected_outer {
        failures.push(format!("login outer: got {outer:#?}"));
    }
    let mut with_term = everything.clone();
    with_term.extend(pairs(&[("TERM", "dumb")]));
    let (inner, outer) = spec_with(Shape::Login, false, &with_term);
    let mut login_term = strings(&expected_passed);
    login_term.push(("TERM".into(), "dumb".into()));
    login_term.extend(strings(&[
        ("HOME", "/f/workers/w1"),
        ("TMPDIR", "/tmp"),
        ("XDG_RUNTIME_DIR", "/run/user/1000"),
    ]));
    login_term.push(("EXTRA_TEST_VARIABLE".into(), "kept".into()));
    if inner != login_term {
        failures.push(format!("login with TERM: got {inner:#?}"));
    }
    if outer != expected_outer {
        failures.push(format!("login with TERM, outer: got {outer:#?}"));
    }

    // Row: pack's home is the sandbox's own temporary folder.
    let mut pack_inner = strings(&expected_passed);
    pack_inner.extend(set_variables(
        "/f/workers/w1",
        "/run/manyhands/home",
        "1000",
    ));
    pack_inner.push(("EXTRA_TEST_VARIABLE".into(), "kept".into()));
    let (inner, _) = spec_with(Shape::Pack, false, &everything);
    if inner != pack_inner {
        failures.push(format!("pack: got {inner:#?}"));
    }

    // Rows: PATH, by what the host has. Relative and empty entries are
    // dropped; a PATH with none left, or an empty one, is the sandbox's
    // folder alone inside and absent outside (an empty PATH searches the
    // working directory); an unset PATH stays unset.
    let path_rows = [
        (
            "relative entries dropped",
            Some("a:/b:./c::/d"),
            Some("/run/manyhands/bin:/b:/d"),
            Some("/b:/d"),
        ),
        (
            "only relative entries",
            Some("a:b"),
            Some("/run/manyhands/bin"),
            None,
        ),
        ("an empty PATH", Some(""), Some("/run/manyhands/bin"), None),
        ("unset", None, None, None),
        (
            "a link-like entry stays",
            Some("/nix/var/nix/profiles/default/bin"),
            Some("/run/manyhands/bin:/nix/var/nix/profiles/default/bin"),
            Some("/nix/var/nix/profiles/default/bin"),
        ),
    ];
    for (name, host, in_sandbox, outside) in path_rows {
        let passed: Vec<(OsString, OsString)> = host
            .map(|value| ("PATH".into(), value.into()))
            .into_iter()
            .collect();
        let (inner, outer) = spec_with(Shape::Prepare, false, &passed);
        let inside = inner
            .iter()
            .find(|(variable, _)| variable == "PATH")
            .map(|(_, value)| value.as_str());
        let around = outer
            .iter()
            .find(|(variable, _)| variable == "PATH")
            .map(|(_, value)| value.as_str());
        if inside != in_sandbox || around != outside {
            failures.push(format!(
                "PATH {name}: inside {inside:?} (wanted {in_sandbox:?}), outside {around:?} (wanted {outside:?})"
            ));
        }
    }

    // Rows: whatever the dispatcher holds, the sandbox's names are K-3's
    // and no name a probe checks absent is among them, in every shape.
    for shape in [Shape::Prepare, Shape::Harness, Shape::Login, Shape::Pack] {
        for nix in [false, true] {
            let (inner, outer) = spec_with(shape, nix, &everything);
            for (name, _) in &inner {
                let known = passed_names.contains(&name.as_str())
                    || set_names.contains(&name.as_str())
                    || name == "NIX_REMOTE" && nix
                    || name == "EXTRA_TEST_VARIABLE";
                if !known {
                    failures.push(format!("{shape:?}/{nix}: {name} is not K-3's"));
                }
                if ABSENT_VARIABLES.contains(&name.as_str()) {
                    failures.push(format!("{shape:?}/{nix}: {name} must be absent"));
                }
            }
            for (name, _) in &outer {
                if !passed_names.contains(&name.as_str()) {
                    failures.push(format!("{shape:?}/{nix}: outside, {name} is not passed"));
                }
            }
        }
    }
    // The names a probe checks absent are the ones the design lists.
    if ABSENT_VARIABLES
        != [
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
        ]
    {
        failures.push(format!("ABSENT_VARIABLES is {ABSENT_VARIABLES:?}"));
    }

    assert!(failures.is_empty(), "rows failed:\n{}", failures.join("\n"));
}

/// What the classic-BPF program answers for a system call, by running
/// exactly the instructions it holds.
fn run_filter(program: &[u8], nr: u32, arch: u32) -> u32 {
    const LD_W_ABS: u16 = 0x20;
    const JEQ_K: u16 = 0x15;
    const JGE_K: u16 = 0x35;
    const RET_K: u16 = 0x06;
    assert!(
        !program.is_empty() && program.len().is_multiple_of(8) && program.len() / 8 <= 4096,
        "a program is whole instructions, at most 4096"
    );
    let instructions: Vec<(u16, u8, u8, u32)> = program
        .chunks(8)
        .map(|bytes| {
            (
                u16::from_ne_bytes([bytes[0], bytes[1]]),
                bytes[2],
                bytes[3],
                u32::from_ne_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]),
            )
        })
        .collect();
    // What the kernel checks first: the last instruction returns and every
    // jump stays inside.
    assert_eq!(instructions.last().unwrap().0, RET_K, "ends in a return");
    for (at, (code, jt, jf, _)) in instructions.iter().enumerate() {
        if *code == JEQ_K || *code == JGE_K {
            assert!(
                at + 1 + (*jt as usize) < instructions.len()
                    && at + 1 + (*jf as usize) < instructions.len(),
                "instruction {at} jumps out of the program"
            );
        }
    }
    // `struct seccomp_data`: nr at offset 0, arch at 4, then the rest.
    let mut data = [0u8; 64];
    data[0..4].copy_from_slice(&nr.to_ne_bytes());
    data[4..8].copy_from_slice(&arch.to_ne_bytes());
    let (mut accumulator, mut at) = (0u32, 0usize);
    loop {
        let (code, jt, jf, k) = instructions[at];
        at += 1;
        match code {
            LD_W_ABS => {
                let offset = k as usize;
                assert!(
                    offset.is_multiple_of(4) && offset + 4 <= data.len(),
                    "load at {k}"
                );
                accumulator = u32::from_ne_bytes(data[offset..offset + 4].try_into().unwrap());
            }
            JEQ_K => at += if accumulator == k { jt } else { jf } as usize,
            JGE_K => at += if accumulator >= k { jt } else { jf } as usize,
            RET_K => return k,
            other => panic!("opcode {other:#x} is not one this interpreter runs"),
        }
    }
}

/// Decision 18: three calls refused with `EPERM`, every other call allowed,
/// the x32 range and every other architecture refused.
#[test]
fn the_seccomp_program() {
    const ALLOW: u32 = 0x7FFF_0000;
    const EPERM: u32 = 0x0005_0000 | 1;
    const X86_64: u32 = 0xC000_003E;
    const AARCH64: u32 = 0xC000_00B7;
    const I386: u32 = 0x4000_0003;
    const X32: u32 = 0x4000_0000;

    // (architecture, system call, what the program answers)
    let rows: Vec<(&str, Arch, u32, u32, u32)> = vec![
        ("x86_64 keyctl", Arch::X86_64, X86_64, 250, EPERM),
        ("x86_64 add_key", Arch::X86_64, X86_64, 248, EPERM),
        ("x86_64 request_key", Arch::X86_64, X86_64, 249, EPERM),
        ("x86_64 read", Arch::X86_64, X86_64, 0, ALLOW),
        ("x86_64 execve", Arch::X86_64, X86_64, 59, ALLOW),
        ("x86_64 getdents64", Arch::X86_64, X86_64, 217, ALLOW),
        ("x86_64 set_tid_address", Arch::X86_64, X86_64, 218, ALLOW),
        ("x86_64 restart_syscall", Arch::X86_64, X86_64, 219, ALLOW),
        (
            "x86_64 a number past the table",
            Arch::X86_64,
            X86_64,
            100_000,
            ALLOW,
        ),
        ("x86_64 x32 read", Arch::X86_64, X86_64, X32, EPERM),
        ("x86_64 x32 keyctl", Arch::X86_64, X86_64, X32 | 250, EPERM),
        ("x86_64 x32 high", Arch::X86_64, X86_64, X32 | 1000, EPERM),
        ("x86_64 all bits", Arch::X86_64, X86_64, u32::MAX, EPERM),
        (
            "x86_64 program, aarch64 call",
            Arch::X86_64,
            AARCH64,
            0,
            EPERM,
        ),
        (
            "x86_64 program, aarch64 keyctl",
            Arch::X86_64,
            AARCH64,
            219,
            EPERM,
        ),
        ("x86_64 program, i386 call", Arch::X86_64, I386, 0, EPERM),
        ("x86_64 program, no architecture", Arch::X86_64, 0, 0, EPERM),
        ("aarch64 keyctl", Arch::Aarch64, AARCH64, 219, EPERM),
        ("aarch64 add_key", Arch::Aarch64, AARCH64, 217, EPERM),
        ("aarch64 request_key", Arch::Aarch64, AARCH64, 218, EPERM),
        ("aarch64 read", Arch::Aarch64, AARCH64, 63, ALLOW),
        ("aarch64 call 0", Arch::Aarch64, AARCH64, 0, ALLOW),
        (
            "aarch64 x86_64's keyctl number",
            Arch::Aarch64,
            AARCH64,
            250,
            ALLOW,
        ),
        (
            "aarch64 x86_64's add_key number",
            Arch::Aarch64,
            AARCH64,
            248,
            ALLOW,
        ),
        (
            "aarch64 x86_64's request_key number",
            Arch::Aarch64,
            AARCH64,
            249,
            ALLOW,
        ),
        (
            "aarch64 program, x86_64 call",
            Arch::Aarch64,
            X86_64,
            0,
            EPERM,
        ),
        (
            "aarch64 program, x86_64 keyctl",
            Arch::Aarch64,
            X86_64,
            250,
            EPERM,
        ),
        ("aarch64 program, i386 call", Arch::Aarch64, I386, 0, EPERM),
        (
            "aarch64 program, no architecture",
            Arch::Aarch64,
            0,
            0,
            EPERM,
        ),
    ];
    let mut failures = Vec::new();
    for (name, arch, audit, nr, expected) in &rows {
        let program = seccomp_program(*arch);
        let answer = std::panic::catch_unwind(|| run_filter(&program, *nr, *audit));
        match answer {
            Ok(actual) if actual == *expected => {}
            Ok(actual) => failures.push(format!("{name}: expected {expected:#x}, got {actual:#x}")),
            Err(_) => failures.push(format!("{name}: the program did not run")),
        }
    }
    // The two programs differ, and each is whole instructions.
    let x86 = seccomp_program(Arch::X86_64);
    let arm = seccomp_program(Arch::Aarch64);
    if x86 == arm {
        failures.push("the two architectures' programs are the same".to_string());
    }
    for (name, program) in [("x86_64", &x86), ("aarch64", &arm)] {
        if program.is_empty() || !program.len().is_multiple_of(8) {
            failures.push(format!("{name}: {} bytes", program.len()));
        }
    }
    assert!(failures.is_empty(), "rows failed:\n{}", failures.join("\n"));
}

/// `/etc/resolv.conf`'s target: links followed through the folders the
/// sandbox mounts, and no further.
#[cfg(unix)]
#[test]
fn the_resolv_target() {
    use std::fs;
    use std::os::unix::fs::symlink;
    use tempfile::TempDir;

    let directory = TempDir::new().unwrap();
    let root = directory.path().to_path_buf();
    for folder in ["etc", "store/abc/etc", "elsewhere"] {
        fs::create_dir_all(root.join(folder)).unwrap();
    }
    let mounted = {
        let root = root.clone();
        move |path: &Path| {
            path.starts_with(root.join("etc")) || path.starts_with(root.join("store"))
        }
    };
    let mut rows: Vec<(&str, PathBuf, PathBuf)> = Vec::new();

    // Row: a regular file stays where it is.
    fs::write(root.join("etc/plain.conf"), "nameserver 1.1.1.1\n").unwrap();
    rows.push((
        "a regular file",
        root.join("etc/plain.conf"),
        root.join("etc/plain.conf"),
    ));

    // Row: a link out of the mounted folders, to a file that need not exist
    // (systemd's), lands under the sandbox's private /run: the link's own
    // target, normalized, however it is spelled.
    symlink("../elsewhere/stub-resolv.conf", root.join("etc/stub.conf")).unwrap();
    rows.push((
        "a relative link out of /etc",
        root.join("etc/stub.conf"),
        root.join("elsewhere/stub-resolv.conf"),
    ));
    symlink(root.join("elsewhere/abs.conf"), root.join("etc/abs.conf")).unwrap();
    rows.push((
        "an absolute link out of /etc",
        root.join("etc/abs.conf"),
        root.join("elsewhere/abs.conf"),
    ));

    // Row: a chain through a folder link into the store: each link in the
    // mounted folders is followed, the file at the end is the target.
    fs::write(
        root.join("store/abc/etc/resolv.real"),
        "nameserver 9.9.9.9\n",
    )
    .unwrap();
    symlink("../store/abc/etc", root.join("etc/static")).unwrap();
    symlink("static/resolv.real", root.join("etc/chain.conf")).unwrap();
    rows.push((
        "a chain through a folder link",
        root.join("etc/chain.conf"),
        root.join("store/abc/etc/resolv.real"),
    ));

    // Row: past the mounted folders a link is not followed, because the
    // sandbox does not have it: the target's own link stays unresolved.
    symlink(root.join("store/abc/etc/hop"), root.join("elsewhere/hop")).unwrap();
    symlink(root.join("elsewhere/hop"), root.join("etc/outer.conf")).unwrap();
    rows.push((
        "a link outside is not followed",
        root.join("etc/outer.conf"),
        root.join("elsewhere/hop"),
    ));

    // Row: `.` and `..` in a link's text are removed.
    symlink("./sub/../plain.conf", root.join("etc/dots.conf")).unwrap();
    rows.push((
        "dots",
        root.join("etc/dots.conf"),
        root.join("etc/plain.conf"),
    ));

    // Row: a link to a mounted file that does not exist is still resolved.
    symlink("missing.conf", root.join("etc/dangling.conf")).unwrap();
    rows.push((
        "dangling",
        root.join("etc/dangling.conf"),
        root.join("etc/missing.conf"),
    ));

    // Row: a loop gives the path back unchanged.
    symlink("loop-b", root.join("etc/loop-a")).unwrap();
    symlink("loop-a", root.join("etc/loop-b")).unwrap();
    rows.push(("a loop", root.join("etc/loop-a"), root.join("etc/loop-a")));

    // Row: a path that does not exist at all is itself.
    rows.push((
        "nothing",
        root.join("etc/none/resolv.conf"),
        root.join("etc/none/resolv.conf"),
    ));

    let mut failures = Vec::new();
    for (name, given, expected) in &rows {
        let actual = resolve_through(given, &mounted);
        if &actual != expected {
            failures.push(format!("{name}: expected {expected:?}, got {actual:?}"));
        }
    }
    // The public call judges by the sandbox's own folders: a path in none of
    // them is its own target.
    let nowhere = PathBuf::from("/definitely/not/mounted/resolv.conf");
    if resolv_target(&nowhere) != nowhere {
        failures.push("a path in no mounted folder is not its own target".to_string());
    }
    assert!(failures.is_empty(), "rows failed:\n{}", failures.join("\n"));
}

/// The credential files of the fixed names, found without a walk, and the
/// names that are not regular files, refused without a path.
#[cfg(unix)]
#[test]
fn the_masks() {
    use std::fs;
    use std::os::unix::fs::symlink;
    use std::os::unix::net::UnixListener;
    use tempfile::TempDir;

    let directory = TempDir::new().unwrap();
    let base = directory.path();
    let entry = |name: &str| {
        let path = base.join(name);
        fs::create_dir_all(&path).unwrap();
        path
    };
    let file = |path: PathBuf| {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "secret\n").unwrap();
        path
    };
    let masked = |paths: &[&PathBuf]| -> Result<Vec<Mask>, ()> {
        Ok(paths.iter().map(|path| Mask((*path).clone())).collect())
    };
    let mut failures = Vec::new();
    let mut reasons = Vec::new();
    let mut expect = |name: &str, entries: &[PathBuf], expected: Result<Vec<Mask>, ()>| {
        let actual = masks(entries);
        let same = match (&actual, &expected) {
            (Ok(actual), Ok(expected)) => actual == expected,
            (Err(_), Err(())) => true,
            _ => false,
        };
        if !same {
            failures.push(format!("{name}: expected {expected:?}, got {actual:?}"));
        }
    };

    // Row: every listed name directly inside the entry and inside its
    // `.cargo`, `.docker/config.json` among them; locations in the order the
    // design lists them, the entry before `.cargo`.
    let full = entry("full");
    let found: Vec<PathBuf> = [
        "credentials",
        "credentials.toml",
        ".npmrc",
        ".pypirc",
        ".netrc",
        ".git-credentials",
        ".docker/config.json",
        ".cargo/credentials",
        ".cargo/credentials.toml",
        ".cargo/.npmrc",
        ".cargo/.pypirc",
        ".cargo/.netrc",
        ".cargo/.git-credentials",
        ".cargo/.docker/config.json",
    ]
    .iter()
    .map(|name| file(full.join(name)))
    .collect();
    expect(
        "every listed name",
        std::slice::from_ref(&full),
        masked(&found.iter().collect::<Vec<_>>()),
    );

    // Row: the two the spec names, alone, and an empty file is a file too.
    let cargo = entry("cargo");
    let credentials = file(cargo.join(".cargo/credentials.toml"));
    let docker = entry("docker");
    fs::create_dir_all(docker.join(".docker")).unwrap();
    fs::write(docker.join(".docker/config.json"), "").unwrap();
    let config = docker.join(".docker/config.json");
    expect(
        ".cargo/credentials.toml and .docker/config.json",
        &[cargo.clone(), docker.clone()],
        masked(&[&credentials, &config]),
    );

    // Row: no walk beyond the fixed places.
    let deep = entry("deep");
    file(deep.join("sub/credentials"));
    file(deep.join("node_modules/.npmrc"));
    file(deep.join(".cargo/registry/credentials.toml"));
    file(deep.join(".config/gh/.netrc"));
    file(deep.join(".cargo/sub/.docker/config.json"));
    fs::write(deep.join("notes.txt"), "not a credential\n").unwrap();
    expect("no walk", std::slice::from_ref(&deep), Ok(Vec::new()));

    // Row: entries with nothing, a missing entry, an entry that is a file.
    let empty = entry("empty");
    let plain_file = file(base.join("an-entry-file"));
    expect(
        "nothing found",
        &[empty, base.join("missing"), plain_file],
        Ok(Vec::new()),
    );

    // Row: overlapping entries list a file once.
    let outer = entry("outer");
    let nested = file(outer.join(".cargo/credentials"));
    expect(
        "overlap",
        &[outer.clone(), outer.join(".cargo")],
        masked(&[&nested]),
    );
    expect("no entries", &[], Ok(Vec::new()));

    // Rows: a name that is anything but a regular file refuses.
    let refusing = |name: &str, make: &dyn Fn(&Path)| {
        let path = entry(name);
        make(&path);
        (name.to_string(), path)
    };
    let cases: Vec<(String, PathBuf)> = vec![
        refusing("a link to a file", &|path| {
            let target = file(path.join("elsewhere"));
            symlink(target, path.join(".npmrc")).unwrap();
        }),
        refusing("a dangling link", &|path| {
            symlink(path.join("nowhere"), path.join("credentials")).unwrap();
        }),
        refusing("a folder", &|path| {
            fs::create_dir_all(path.join(".pypirc")).unwrap();
        }),
        refusing("a socket", &|path| {
            UnixListener::bind(path.join(".netrc")).unwrap();
        }),
        refusing("in .cargo, a link", &|path| {
            let target = file(path.join("elsewhere"));
            fs::create_dir_all(path.join(".cargo")).unwrap();
            symlink(target, path.join(".cargo/credentials.toml")).unwrap();
        }),
        refusing(".docker/config.json a folder", &|path| {
            fs::create_dir_all(path.join(".docker/config.json")).unwrap();
        }),
        refusing(".docker a link", &|path| {
            let target = path.join("real-docker");
            fs::create_dir_all(&target).unwrap();
            fs::write(target.join("config.json"), "x").unwrap();
            symlink(target, path.join(".docker")).unwrap();
        }),
        refusing(".cargo a link", &|path| {
            let target = path.join("real-cargo");
            fs::create_dir_all(&target).unwrap();
            fs::write(target.join("credentials"), "x").unwrap();
            symlink(target, path.join(".cargo")).unwrap();
        }),
    ];
    for (name, path) in &cases {
        expect(name, std::slice::from_ref(path), Err(()));
        // The refusal of one entry refuses the whole list, whatever else
        // is found.
        expect(
            &format!("{name}, among others"),
            &[full.clone(), path.clone()],
            Err(()),
        );
        match masks(std::slice::from_ref(path)) {
            Err(refusal)
                if refusal.reason.is_empty()
                    || refusal.reason.contains(base.to_str().unwrap())
                    || refusal.reason.contains('/') =>
            {
                reasons.push(format!(
                    "{name}: the reason {:?} names a path",
                    refusal.reason
                ));
            }
            Err(_) => {}
            Ok(_) => reasons.push(format!("{name}: no refusal to read the reason of")),
        }
    }
    failures.extend(reasons);
    assert!(failures.is_empty(), "rows failed:\n{}", failures.join("\n"));
}
