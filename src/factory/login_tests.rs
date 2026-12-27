//! Reading a kept login, what the host keeps of it and its redaction (K-5,
//! R-25, R-31), without a sandbox.

#![cfg(target_os = "linux")]

use std::{
    ffi::{OsStr, OsString},
    fs,
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, symlink},
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use tempfile::TempDir;
use zeroize::Zeroizing;

use super::{
    ErrorEvent, Login,
    harness::built_in,
    host::{RESOLV_CONF, host_addresses, poll_stage, start_on_terminal},
    login::{
        FILE_BOUND, Interrupt, KeptLogin, LoginRefusal, LoginSettings, ReadProblem, Redactor,
        SignedIn, TOKEN_BOUND, is_token, keep as keep_login, read_login, sign_in,
    },
    process::open_pty,
    sandbox::{MOUNTED, Mount, SandboxSpec, Shape, WorkerMounts, command, masks, resolv_target},
    sandbox_support::sandbox_or_skip,
};
use time::OffsetDateTime;

use crate::repository::{Clock, SystemClock};

fn make_fifo(path: &Path) {
    assert!(Command::new("mkfifo").arg(path).status().unwrap().success());
}

/// `read_login`'s refusals and what it reads, by kind of file.
#[test]
fn a_login_is_read_without_following_or_blocking() {
    let temp = TempDir::new().unwrap();
    let path = |name: &str| temp.path().join(name);
    fs::write(path("regular"), "kept").unwrap();
    fs::write(path("empty"), "").unwrap();
    fs::write(path("exact"), "x".repeat(10)).unwrap();
    fs::write(path("over"), "x".repeat(11)).unwrap();
    symlink(path("regular"), path("link")).unwrap();
    make_fifo(&path("fifo"));
    fs::create_dir(path("folder")).unwrap();

    let rows: [(&str, Result<&[u8], ReadProblem>); 8] = [
        ("regular", Ok(b"kept")),
        ("exact", Ok(b"xxxxxxxxxx")),
        ("missing", Err(ReadProblem::Unreadable)),
        ("link", Err(ReadProblem::Unreadable)),
        // A FIFO with no writer would block a plain read, and so would a plain
        // open: it is refused, at once.
        ("fifo", Err(ReadProblem::NotRegular)),
        ("folder", Err(ReadProblem::NotRegular)),
        ("empty", Err(ReadProblem::Empty)),
        ("over", Err(ReadProblem::TooLarge)),
    ];
    for (name, wanted) in rows {
        let read = read_login(&path(name), 10);
        let read = read
            .as_ref()
            .map(|bytes| bytes.as_slice())
            .map_err(|problem| *problem);
        assert_eq!(read, wanted, "{name}");
    }
    assert_eq!(TOKEN_BOUND, 16 * 1024);
    assert_eq!(FILE_BOUND, 1024 * 1024);
}

/// K-7's token form.
#[test]
fn a_token_is_of_k_7s_form() {
    let long = "a".repeat(4096);
    for (token, wanted) in [
        ("abcdefghij0123456789", true),
        ("a-b_c.d-e_f.g-h_i.j0", true),
        (long.as_str(), true),
        ("abcdefghij012345678", false),
        (&format!("{long}a"), false),
        ("abcdefghij 123456789", false),
        ("abcdefghij0123456789\n", false),
        ("abcdefghij012345678'", false),
        ("abcdefghij012345678é", false),
        ("", false),
    ] {
        assert_eq!(is_token(token.as_bytes()), wanted, "{token:?}");
    }
}

fn redacted(values: &[&str], pieces: &[&str]) -> String {
    let values: Vec<Zeroizing<Vec<u8>>> = values
        .iter()
        .map(|value| Zeroizing::new(value.as_bytes().to_vec()))
        .collect();
    let mut redactor = Redactor::new(Arc::new(values));
    let mut output = Vec::new();
    for piece in pieces {
        output.extend(redactor.feed(piece.as_bytes()));
    }
    output.extend(redactor.finish());
    String::from_utf8(output).unwrap()
}

/// The redactor over streams fed in pieces.
#[test]
fn the_redactor_replaces_values_in_pieces() {
    let secret = "secret-value-0123456789";
    for (name, values, pieces, wanted) in [
        (
            "none",
            vec![],
            vec!["a secret-value here"],
            "a secret-value here",
        ),
        (
            "whole",
            vec![secret],
            vec!["a secret-value-0123456789 b"],
            "a [login] b",
        ),
        (
            "twice",
            vec![secret],
            vec!["secret-value-0123456789 and secret-value-0123456789"],
            "[login] and [login]",
        ),
        (
            "split in two",
            vec![secret],
            vec!["x secret-val", "ue-0123456789 y"],
            "x [login] y",
        ),
        (
            "split byte by byte",
            vec![secret],
            secret.split("").collect(),
            "[login]",
        ),
        (
            "a prefix at the end",
            vec![secret],
            vec!["end secret-val"],
            "end secret-val",
        ),
        (
            "a prefix that is not it",
            vec![secret],
            vec!["x secret-val", "ue-nope y"],
            "x secret-value-nope y",
        ),
        (
            "an earlier longer value wins over a later shorter one",
            vec!["abcdef", "cd"],
            vec!["xabcd", "ef"],
            "x[login]",
        ),
        (
            "a shorter value inside a held prefix is found at the end",
            vec!["abcdef", "cd"],
            vec!["xabcd"],
            "xab[login]",
        ),
        (
            "the longest of two at one place",
            vec!["abc", "abcdef"],
            vec!["abcdef!"],
            "[login]!",
        ),
        (
            "overlapping values",
            vec!["abab"],
            vec!["xababab"],
            "x[login]ab",
        ),
        ("an empty value is ignored", vec![""], vec!["abc"], "abc"),
        (
            "text after a replaced value is kept",
            vec![secret],
            vec![secret, " tail"],
            "[login] tail",
        ),
    ] {
        assert_eq!(redacted(&values, &pieces), wanted, "{name}");
    }

    // What is held back is bounded by the longest value less one byte.
    let mut redactor = Redactor::new(Arc::new(vec![Zeroizing::new(b"abcdef".to_vec())]));
    assert_eq!(redactor.feed(b"xxxxxxxxxxabcde"), b"xxxxxxxxxx");
    assert_eq!(redactor.feed(b"f"), b"[login]");
    assert_eq!(redactor.finish(), b"");
}

fn keep(directory: &Path, harness: &str, file: &str, bytes: &[u8]) {
    let folder = directory.join("logins").join(harness);
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join(file), bytes).unwrap();
}

fn values_of(kept: &KeptLogin) -> Vec<String> {
    kept.values
        .iter()
        .map(|value| String::from_utf8_lossy(value).into_owned())
        .collect()
}

/// What the host keeps of each kind of login: the token, the values to
/// redact (their kinds, minimum length, caps and bound) and when it refuses.
#[test]
fn the_host_keeps_what_it_redacts() {
    let temp = TempDir::new().unwrap();
    let directory = temp.path();
    let long = |letter: char, count: usize| letter.to_string().repeat(count);

    // A token: one trailing line break dropped; it is the value redacted.
    let claude = built_in("claude").unwrap();
    keep(directory, "claude", "token", b"abcdefghij0123456789\n");
    let kept = KeptLogin::read(directory, &claude).unwrap();
    assert_eq!(
        kept.token.as_deref().map(Vec::as_slice),
        Some(&b"abcdefghij0123456789"[..])
    );
    assert_eq!(values_of(&kept), ["abcdefghij0123456789"]);
    keep(directory, "claude", "token", b"abcdefghij0123456789\n\n");
    assert!(KeptLogin::read(directory, &claude).is_none());

    // Codex: the key and tokens' three fields, when strings of 16 characters;
    // nothing else of the file.
    let codex = built_in("codex").unwrap();
    let file = format!(
        "{{\"OPENAI_API_KEY\":\"{}\",\"tokens\":{{\"id_token\":\"{}\",\"access_token\":\"{}\",\
         \"refresh_token\":\"{}\",\"short\":\"{}\",\"account_id\":\"{}\"}},\"other\":\"{}\"}}",
        long('k', 20),
        long('i', 16),
        long('a', 15),
        long('r', 5000),
        long('s', 20),
        long('c', 20),
        long('o', 20)
    );
    keep(directory, "codex", "auth.json", file.as_bytes());
    let values = values_of(&KeptLogin::read(directory, &codex).unwrap());
    assert_eq!(
        values.iter().map(String::len).collect::<Vec<_>>(),
        [20, 16, 4096],
        "the key, the id token, the refresh token cut to 4 KiB; the access token is short"
    );
    assert_eq!(values[0], long('k', 20));
    for (file, usable) in [
        ("{}", false),
        ("[]", false),
        ("not json", false),
        ("{\"tokens\":\"x\"}", false),
        ("{\"tokens\":[]}", false),
        ("{\"OPENAI_API_KEY\":null}", false),
        ("{\"OPENAI_API_KEY\":7}", false),
        ("{\"tokens\":{}}", true),
        ("{\"OPENAI_API_KEY\":\"short\"}", true),
    ] {
        keep(directory, "codex", "auth.json", file.as_bytes());
        assert_eq!(
            KeptLogin::read(directory, &codex).is_some(),
            usable,
            "{file}"
        );
    }

    // OpenCode: an object; every string of 16 characters, at most 64.
    let opencode = built_in("opencode").unwrap();
    let many: Vec<String> = (0..70)
        .map(|n| format!("\"k{n:02}\":\"{}\"", long('v', 16 + n % 3)))
        .collect();
    keep(
        directory,
        "opencode",
        "auth.json",
        format!(
            "{{\"nested\":{{{}}},\"short\":\"abc\",\"list\":[\"{}\"]}}",
            many.join(","),
            long('l', 20)
        )
        .as_bytes(),
    );
    let values = values_of(&KeptLogin::read(directory, &opencode).unwrap());
    assert_eq!(values.len(), 64);
    assert!(values.iter().all(|value| value.len() >= 16));
    for (file, usable) in [
        ("[1]", false),
        ("nope", false),
        ("{}", true),
        ("[]", false),
        ("[{\"id\":\"a\"},2]", false),
        ("[{\"id\":\"a\",\"value\":{\"type\":\"oauth\"}}]", true),
    ] {
        keep(directory, "opencode", "auth.json", file.as_bytes());
        assert_eq!(
            KeptLogin::read(directory, &opencode).is_some(),
            usable,
            "{file}"
        );
    }
    // OpenCode 2's export is a list of credential records: their long strings
    // are what is redacted.
    keep(
        directory,
        "opencode",
        "auth.json",
        format!(
            "[{{\"id\":\"cred\",\"integrationID\":\"openai\",\"active\":true,\
             \"value\":{{\"type\":\"oauth\",\"access\":\"{}\",\"refresh\":\"{}\",\"expires\":1}}}}]",
            long('a', 20),
            long('r', 18)
        )
        .as_bytes(),
    );
    let values = values_of(&KeptLogin::read(directory, &opencode).unwrap());
    assert!(values.contains(&long('a', 20)), "{values:?}");
    assert!(values.contains(&long('r', 18)), "{values:?}");

    // A custom shared login: every string of 16 characters of each file that
    // parses, at most 8 in all; a file that does not parse is kept as it is
    // and redacts nothing.
    let mut custom = built_in("codex").unwrap();
    custom.name = "tool".to_owned();
    custom.error_event = None;
    custom.login = Some(Login::Shared {
        command: vec!["signin".to_owned()],
        files: vec!["a.json".into(), "b.txt".into(), "sub/c.json".into()],
        links: Vec::new(),
    });
    let nine: Vec<String> = (0..5)
        .map(|n| format!("\"k{n}\":\"{}\"", long('x', 16)))
        .collect();
    keep(
        directory,
        "tool",
        "a.json",
        format!("{{{}}}", nine.join(",")).as_bytes(),
    );
    keep(directory, "tool", "b.txt", long('t', 40).as_bytes());
    keep(
        directory,
        "tool",
        "c.json",
        format!("{{{}}}", nine.join(",")).as_bytes(),
    );
    let kept = KeptLogin::read(directory, &custom).unwrap();
    assert_eq!(kept.values.len(), 8);
    assert!(kept.token.is_none());
    fs::remove_file(directory.join("logins/tool/b.txt")).unwrap();
    assert!(
        KeptLogin::read(directory, &custom).is_none(),
        "a missing shared file"
    );

    // No login: nothing to keep.
    let mut none = built_in("claude").unwrap();
    none.login = None;
    let kept = KeptLogin::read(directory, &none).unwrap();
    assert!(kept.token.is_none() && kept.values.is_empty());
    assert_eq!(codex.error_event, Some(ErrorEvent::Codex));
}

// Signing in and keeping (K-7) ---------------------------------------------

/// The clock `sign_in` and `keep` read: the test's sleeper moves it.
struct Moving(Mutex<OffsetDateTime>);

impl Moving {
    fn new() -> Arc<Moving> {
        Arc::new(Moving(Mutex::new(
            OffsetDateTime::from_unix_timestamp(1_800_000_000).unwrap(),
        )))
    }

    fn advance(&self, by: Duration) {
        *self.0.lock().unwrap() += by;
    }
}

impl Clock for Moving {
    fn now(&self) -> OffsetDateTime {
        *self.0.lock().unwrap()
    }
}

/// How long a row may take on a loaded machine before it is a failure.
const ROW_BOUND: Duration = Duration::from_secs(300);

/// A pseudo-terminal whose slave is the sign-in's terminal. The master is kept
/// open so that the sign-in's writes do not fail.
struct Terminal {
    _master: fs::File,
    slave: fs::File,
}

impl Terminal {
    fn open() -> Terminal {
        let (master, slave) = open_pty().expect("a pseudo-terminal can be made");
        Terminal {
            _master: master,
            slave,
        }
    }
}

/// An executable `#!/bin/sh` file in `folder`.
fn script(folder: &Path, name: &str, body: &str) -> String {
    let path = folder.join(name);
    fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
    path.to_string_lossy().into_owned()
}

/// The processes whose command line holds `needle`.
fn running_with(needle: &str) -> Vec<u32> {
    fs::read_dir("/proc")
        .unwrap()
        .flatten()
        .filter_map(|entry| {
            let pid: u32 = entry.file_name().to_str()?.parse().ok()?;
            let line = fs::read(entry.path().join("cmdline")).ok()?;
            String::from_utf8_lossy(&line)
                .contains(needle)
                .then_some(pid)
        })
        .collect()
}

/// A factory directory of the row's own, the settings over it and the sleeper
/// that moves the clock (and waits a moment, for the processes it waits for).
struct Row<'a> {
    directory: PathBuf,
    clock: Arc<Moving>,
    interrupt: &'a dyn Fn() -> Interrupt,
    tools: super::sandbox::Tools,
    program: super::sandbox::WorkerProgram,
    read_only: Vec<PathBuf>,
    waited: Instant,
}

impl<'a> Row<'a> {
    fn settings(&self, real_waits: bool) -> LoginSettings<'a> {
        use std::os::unix::fs::MetadataExt;
        let own = fs::metadata("/proc/self").unwrap();
        let clock = self.clock.clone();
        let started = self.waited;
        LoginSettings {
            directory: self.directory.clone(),
            tools: self.tools.clone(),
            program: self.program.clone(),
            read_only: self.read_only.clone(),
            uid: own.uid(),
            gid: own.gid(),
            passed: std::env::vars_os().collect(),
            clock: self.clock.clone(),
            sleep: Box::new(move |by| {
                assert!(started.elapsed() < ROW_BOUND, "the row took too long");
                clock.advance(by);
                if real_waits {
                    std::thread::sleep(Duration::from_millis(5));
                }
            }),
            lock_wait: Duration::from_secs(10),
            interrupt: self.interrupt,
        }
    }

    fn folder(&self, harness: &str) -> PathBuf {
        self.directory.join("logins").join(harness)
    }

    fn signing(&self, harness: &str) -> PathBuf {
        self.directory.join("logins/.signing-in").join(harness)
    }
}

/// Every kind of sign-in with a scripted program on a pseudo-terminal, a
/// failing one, the folder removed, the interrupts, the lock of a second
/// sign-in; and what `keep` does with a login, and with a folder a worker
/// spoiled (K-7, R-22, R-34, R-36).
#[test]
fn the_login_is_kept() {
    let Some(kit) = sandbox_or_skip("factory::login_tests::the_login_is_kept") else {
        return;
    };
    let tools_folder = kit.scratch.path().join("tools");
    fs::create_dir(&tools_folder).unwrap();
    let directory = kit.scratch.path().join("factory");
    let terminal = Terminal::open();
    let none: &dyn Fn() -> Interrupt = &|| Interrupt::None;
    let row = |interrupt: &'static dyn Fn() -> Interrupt| Row {
        directory: directory.clone(),
        clock: Moving::new(),
        interrupt,
        tools: kit.tools.clone(),
        program: kit.program.clone(),
        read_only: vec![tools_folder.clone()],
        waited: Instant::now(),
    };
    // The scripts run in the sandbox with the terminal on their three streams.
    let on_a_terminal = "[ -t 0 ] && [ -t 1 ] && [ -t 2 ] || exit 7";

    // A shared login: the program leaves `.codex/auth.json`; it is read from
    // the login's home, and the folder is removed afterwards.
    let mut codex = built_in("codex").unwrap();
    codex.login = Some(Login::Shared {
        command: vec![script(
            &tools_folder,
            "codex-login",
            &format!(
                "{on_a_terminal}\nmkdir -p \"$HOME/.codex\" && printf '%s' '{{\"tokens\":{{\"id_token\":\"made-up-id-token-value\"}}}}' > \"$HOME/.codex/auth.json\""
            ),
        )],
        files: vec![PathBuf::from(".codex/auth.json")],
        links: vec![PathBuf::from(".codex/auth.json")],
    });
    fn plain<'a>(row: &Row<'a>) -> LoginSettings<'a> {
        row.settings(true)
    }
    {
        let one = row(&|| Interrupt::None);
        // A Codex worker runs as the operator and can open the shared folder to
        // others; `sign_in` leaves that to `keep` to repair (K-7).
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(one.folder("codex"))
            .unwrap();
        fs::set_permissions(
            one.folder("codex"),
            std::os::unix::fs::PermissionsExt::from_mode(0o755),
        )
        .unwrap();
        let signed = sign_in(&mut plain(&one), &codex, &terminal.slave).unwrap();
        let SignedIn::Shared(files) = &signed else {
            panic!("a shared login signs in as files: {signed:?}");
        };
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].0, "auth.json");
        assert_eq!(
            String::from_utf8_lossy(&files[0].1),
            "{\"tokens\":{\"id_token\":\"made-up-id-token-value\"}}"
        );
        assert!(!one.signing("codex").exists(), "the folder is removed");
        assert!(one.folder("codex").is_dir(), "the shared folder is made");
        assert_eq!(
            fs::read_dir(one.folder("codex")).unwrap().count(),
            0,
            "a sign-in keeps nothing: `keep` does"
        );
        // And kept, the login is what the host reads.
        let mut settings = plain(&one);
        keep_login(&mut settings, &codex, &signed, None).unwrap();
        assert_eq!(
            fs::metadata(one.folder("codex")).unwrap().mode() & 0o777,
            0o700,
            "keep repaired the folder"
        );
        let kept = KeptLogin::read(&one.directory, &codex).expect("the host accepts it");
        assert_eq!(kept.values.len(), 1);
    }

    // A token login: the program exits 0 and nothing is read; the token is
    // the CLI's, and `keep` writes it with no line break.
    let mut claude = built_in("claude").unwrap();
    claude.login = Some(Login::Token {
        command: vec![script(&tools_folder, "claude-login", on_a_terminal)],
        variable: "CLAUDE_CODE_OAUTH_TOKEN".to_owned(),
    });
    {
        let one = row(&|| Interrupt::None);
        let signed = sign_in(&mut plain(&one), &claude, &terminal.slave).unwrap();
        assert!(matches!(signed, SignedIn::Token), "{signed:?}");
        assert!(!one.signing("claude").exists());
        let token = b"made-up-token-0123456789";
        keep_login(&mut plain(&one), &claude, &signed, Some(token)).unwrap();
        let file = one.folder("claude").join("token");
        assert_eq!(fs::read(&file).unwrap(), token);
        assert_eq!(fs::metadata(&file).unwrap().mode() & 0o777, 0o600);
        assert_eq!(
            fs::metadata(one.folder("claude")).unwrap().mode() & 0o777,
            0o700
        );
        // A second token replaces the first by a new file.
        keep_login(
            &mut plain(&one),
            &claude,
            &signed,
            Some(b"another-made-up-token-9876"),
        )
        .unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"another-made-up-token-9876");
        assert_eq!(fs::read_dir(one.folder("claude")).unwrap().count(), 1);
        // A token that is not of K-7's form, or none, is refused and keeps
        // nothing new.
        for bad in [
            Some(&b"short"[..]),
            Some(&b"has a space in it 0123456789"[..]),
            None,
        ] {
            let refused = keep_login(&mut plain(&one), &claude, &signed, bad);
            assert!(
                matches!(refused, Err(LoginRefusal::Failed(_))),
                "{refused:?}"
            );
        }
        assert_eq!(fs::read(&file).unwrap(), b"another-made-up-token-9876");
    }

    // An imported login: the command exits 0, then the export's output is
    // the login; an export that fails, or prints neither a JSON object nor a
    // non-empty list of objects, is a failed sign-in.
    let export_ok = script(
        &tools_folder,
        "export-ok",
        "printf '%s' '{\"made_up\":\"value\"}'",
    );
    let export_bad = script(
        &tools_folder,
        "export-bad",
        "printf '%s' 'not json'; exit 0",
    );
    let export_fails = script(&tools_folder, "export-fails", "echo half; exit 3");
    // OpenCode 2 prints a list of credential records, and `[]` when the
    // sign-in stored none.
    let export_list = script(
        &tools_folder,
        "export-list",
        "printf '%s' '[{\"id\":\"made-up\",\"value\":{\"type\":\"oauth\"}}]'",
    );
    let export_empty = script(&tools_folder, "export-empty", "printf '%s' '[]'");
    let mut opencode = built_in("opencode").unwrap();
    let signed_in_by = |export: &str| Login::Imported {
        command: vec![script(&tools_folder, "opencode-login", on_a_terminal)],
        export: vec![export.to_owned()],
        import: vec!["true".to_owned()],
    };
    {
        let one = row(&|| Interrupt::None);
        opencode.login = Some(signed_in_by(&export_ok));
        let signed = sign_in(&mut plain(&one), &opencode, &terminal.slave).unwrap();
        let SignedIn::Imported(bytes) = &signed else {
            panic!("an imported login signs in as an export: {signed:?}");
        };
        assert_eq!(&bytes[..], b"{\"made_up\":\"value\"}");
        assert!(!one.signing("opencode").exists());
        keep_login(&mut plain(&one), &opencode, &signed, None).unwrap();
        assert_eq!(
            fs::read(one.folder("opencode").join("auth.json")).unwrap(),
            &bytes[..]
        );
        for (name, export) in [
            ("not json", &export_bad),
            ("a failing export", &export_fails),
        ] {
            opencode.login = Some(signed_in_by(export));
            let refused = sign_in(&mut plain(&one), &opencode, &terminal.slave);
            assert!(
                matches!(refused, Err(LoginRefusal::Failed(_))),
                "{name}: {refused:?}"
            );
            assert!(!one.signing("opencode").exists(), "{name}");
        }
        opencode.login = Some(signed_in_by(&export_list));
        let signed = sign_in(&mut plain(&one), &opencode, &terminal.slave).unwrap();
        let SignedIn::Imported(bytes) = &signed else {
            panic!("a list of credential records signs in as an export: {signed:?}");
        };
        assert_eq!(
            &bytes[..],
            b"[{\"id\":\"made-up\",\"value\":{\"type\":\"oauth\"}}]"
        );
        opencode.login = Some(signed_in_by(&export_empty));
        let refused = sign_in(&mut plain(&one), &opencode, &terminal.slave);
        assert!(
            matches!(
                refused,
                Err(LoginRefusal::Failed("the sign-in stored no credential"))
            ),
            "an empty list: {refused:?}"
        );
        assert!(!one.signing("opencode").exists(), "an empty list");
    }

    // A program that exits 1 keeps nothing, and a program that never saw a
    // terminal would have exited 7: both are a failed sign-in.
    {
        let mut failing = claude.clone();
        failing.login = Some(Login::Token {
            command: vec![script(&tools_folder, "fails", "exit 1")],
            variable: "CLAUDE_CODE_OAUTH_TOKEN".to_owned(),
        });
        let one = row(&|| Interrupt::None);
        let refused = sign_in(&mut plain(&one), &failing, &terminal.slave);
        assert!(
            matches!(refused, Err(LoginRefusal::Failed(_))),
            "{refused:?}"
        );
        assert!(!one.signing("claude").exists());
    }

    // The interrupts: each ends the stage with nothing of it left running,
    // and the answer is `Cancelled`. The program ignores SIGTERM, so that the
    // first is ended by the grace on the injected clock, and the second at
    // once.
    for (name, interrupt, marker) in [
        ("End", Interrupt::End, "91001"),
        ("EndNow", Interrupt::EndNow, "91002"),
    ] {
        let mut waiting = claude.clone();
        waiting.login = Some(Login::Token {
            command: vec![script(
                &tools_folder,
                &format!("waits-{name}"),
                &format!("trap '' TERM\n: > \"$HOME/ready\"\nsleep {marker} &\nwait"),
            )],
            variable: "CLAUDE_CODE_OAUTH_TOKEN".to_owned(),
        });
        let ready = directory.join("logins/.signing-in/claude/home/ready");
        let ask = Box::leak(Box::new(move || {
            if ready.exists() {
                interrupt
            } else {
                Interrupt::None
            }
        }));
        let one = row(ask);
        let refused = sign_in(&mut plain(&one), &waiting, &terminal.slave);
        assert_eq!(refused.unwrap_err(), LoginRefusal::Cancelled, "{name}");
        assert_eq!(
            running_with(&format!("sleep\0{marker}")),
            Vec::<u32>::new(),
            "{name}"
        );
        assert!(!one.signing("claude").exists(), "{name}");
    }

    // Another sign-in of the harness holds its lock: `Busy`, and nothing is
    // started. A FIFO at the lock's name is `Busy` too, not a block.
    {
        let one = row(&|| Interrupt::None);
        let signing = directory.join("logins/.signing-in");
        let lock = signing.join("claude.lock");
        let held = fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&lock)
            .unwrap();
        assert!(fs4::fs_std::FileExt::try_lock_exclusive(&held).unwrap());
        let refused = sign_in(&mut plain(&one), &claude, &terminal.slave);
        assert!(matches!(refused, Err(LoginRefusal::Busy(_))), "{refused:?}");
        assert!(!one.signing("claude").exists());
        drop(held);
        fs::remove_file(&lock).unwrap();
        make_fifo(&lock);
        let refused = sign_in(&mut plain(&one), &claude, &terminal.slave);
        assert!(matches!(refused, Err(LoginRefusal::Busy(_))), "{refused:?}");
        fs::remove_file(&lock).unwrap();
        symlink(directory.join("elsewhere"), &lock).unwrap();
        let refused = sign_in(&mut plain(&one), &claude, &terminal.slave);
        assert!(matches!(refused, Err(LoginRefusal::Busy(_))), "{refused:?}");
        assert!(
            !directory.join("elsewhere").exists(),
            "the link was not followed"
        );
        fs::remove_file(&lock).unwrap();
    }

    // `keep` over a spoiled shared folder, which it repairs: a link, a FIFO and
    // a folder at the kept name, and the lock's name too; a folder open to
    // others. The link's target is not written, and what is kept is the new
    // file, private.
    let signed = SignedIn::Shared(vec![(
        "auth.json".to_owned(),
        Zeroizing::new(b"{\"kept\":1}".to_vec()),
    )]);
    let elsewhere = directory.join("target-of-a-link");
    for (name, plant) in [
        (
            "a link",
            (|path: &Path, target: &Path| symlink(target, path).unwrap()) as fn(&Path, &Path),
        ),
        ("a FIFO", |path, _| make_fifo(path)),
        ("a folder", |path, _| {
            fs::create_dir_all(path.join("inside")).unwrap()
        }),
    ] {
        for planted in ["auth.json", "auth.lock"] {
            let one = row(&|| Interrupt::None);
            let folder = one.folder("codex");
            let _ = fs::remove_dir_all(&folder);
            fs::create_dir_all(&folder).unwrap();
            fs::set_permissions(&folder, std::os::unix::fs::PermissionsExt::from_mode(0o755))
                .unwrap();
            plant(&folder.join(planted), &elsewhere);
            keep_login(&mut plain(&one), &codex, &signed, None)
                .unwrap_or_else(|refusal| panic!("{name} at {planted}: {refusal:?}"));
            assert_eq!(
                fs::read(folder.join("auth.json")).unwrap(),
                b"{\"kept\":1}",
                "{name} at {planted}"
            );
            for file in ["auth.json", "auth.lock"] {
                let kind = fs::symlink_metadata(folder.join(file)).unwrap();
                assert!(
                    kind.is_file(),
                    "{name} at {planted}: {file} is a regular file"
                );
            }
            assert_eq!(
                fs::metadata(folder.join("auth.json")).unwrap().mode() & 0o777,
                0o600
            );
            assert_eq!(
                fs::metadata(&folder).unwrap().mode() & 0o777,
                0o700,
                "{name} at {planted}"
            );
            assert!(
                !elsewhere.exists(),
                "{name} at {planted}: the link's target was written"
            );
            let names: Vec<_> = fs::read_dir(&folder)
                .unwrap()
                .flatten()
                .map(|entry| entry.file_name())
                .collect();
            assert_eq!(
                names.len(),
                2,
                "{name} at {planted}: no leftover: {names:?}"
            );
        }
    }

    // The lock of a shared login held past the wait: `Busy`, and the kept
    // file is as it was. The wait is the injected clock's.
    {
        let one = row(&|| Interrupt::None);
        let folder = one.folder("codex");
        fs::write(folder.join("auth.json"), b"{\"old\":1}").unwrap();
        let held = fs::OpenOptions::new()
            .write(true)
            .open(folder.join("auth.lock"))
            .unwrap();
        assert!(fs4::fs_std::FileExt::try_lock_exclusive(&held).unwrap());
        let began = one.clock.now();
        let refused = keep_login(&mut plain(&one), &codex, &signed, None);
        assert!(matches!(refused, Err(LoginRefusal::Busy(_))), "{refused:?}");
        assert!(
            one.clock.now() - began >= Duration::from_secs(10),
            "the wait was the injected one"
        );
        assert_eq!(fs::read(folder.join("auth.json")).unwrap(), b"{\"old\":1}");
        // Let go, and the same call keeps it.
        drop(held);
        keep_login(&mut plain(&one), &codex, &signed, None).unwrap();
        assert_eq!(fs::read(folder.join("auth.json")).unwrap(), b"{\"kept\":1}");
    }

    // A rename that fails for a token login is `Busy` too, and its reason does
    // not blame a Codex run, which a token login has none of.
    {
        let one = row(&|| Interrupt::None);
        let token = Some(&b"made-up-token-0123456789"[..]);
        keep_login(&mut plain(&one), &claude, &SignedIn::Token, token).unwrap();
        let kept = one.folder("claude").join("token");
        fs::remove_file(&kept).unwrap();
        fs::create_dir(&kept).unwrap();
        fs::write(kept.join("inside"), b"x").unwrap();
        let refused = keep_login(&mut plain(&one), &claude, &SignedIn::Token, token);
        let Err(LoginRefusal::Busy(reason)) = refused else {
            panic!("a rename that fails is busy: {refused:?}");
        };
        assert!(!reason.contains("Codex"), "{reason}");
    }
    let _ = none;
}

// By hand (U-1) -------------------------------------------------------------

/// The variable that carries the command `sign_in_by_hand` runs, split on
/// spaces: a word is what the program is given, with the quotes it holds.
const SIGN_IN_COMMAND: &str = "MANYHANDS_SIGN_IN_BY_HAND";
/// The variable that names more folders for the sign-in's sandbox to show
/// read-only, separated as `PATH` is, when the program's own folders are not
/// enough (an interpreter's packages, say).
const SIGN_IN_MOUNTS: &str = "MANYHANDS_SIGN_IN_MOUNTS";

/// Where `program` is on `path`, as a command line finds it.
fn found_on(program: &str, path: &OsStr) -> Option<PathBuf> {
    if program.contains('/') {
        return Some(PathBuf::from(program));
    }
    std::env::split_paths(path)
        .filter(|directory| directory.is_absolute())
        .map(|directory| directory.join(program))
        .find(|candidate| candidate.is_file())
}

/// The folders the sandbox is to show for `program`: the one it was found in
/// and the one its link leads to, where the sandbox does not show them
/// already.
fn program_folders(program: &Path) -> Vec<PathBuf> {
    let mut folders: Vec<PathBuf> = Vec::new();
    let resolved = fs::canonicalize(program).ok();
    for path in [Some(program.to_owned()), resolved].into_iter().flatten() {
        if let Some(folder) = path.parent()
            && !MOUNTED.iter().any(|mounted| folder.starts_with(mounted))
            && !folders.iter().any(|known| known == folder)
        {
            folders.push(folder.to_owned());
        }
    }
    folders
}

/// Runs the command that `MANYHANDS_SIGN_IN_BY_HAND` holds (a program and its
/// arguments, split on spaces) in the login shape (Part E), on the terminal
/// device of the process that runs this test, and waits for it to end. The
/// owner runs it at their own terminal (U-1) to see what each sign-in
/// program does there; nothing is signed in unless the operator finishes the
/// sign-in, and nothing of it is kept: the home is a temporary folder that
/// goes with the test.
///
/// It prints that it started and how it ended, and never what the program
/// wrote or read. Ctrl-C at a program that does not read it as input ends this
/// test, and the sandbox goes with it; a program that leaves its terminal in
/// a mode of its own may need `reset` afterwards.
#[test]
#[ignore = "run by hand at a terminal, with MANYHANDS_SIGN_IN_BY_HAND naming the command"]
fn sign_in_by_hand() {
    let words: Vec<String> = std::env::var(SIGN_IN_COMMAND)
        .unwrap_or_default()
        .split(' ')
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect();
    assert!(
        !words.is_empty(),
        "{SIGN_IN_COMMAND} names the command to run, its words separated by spaces"
    );
    let terminal = fs::OpenOptions::new()
        .read(true)
        .write(true)
        // Opening it must not make it this process's controlling terminal.
        .custom_flags(libc::O_NOCTTY)
        .open("/dev/tty")
        .expect("this test runs at a terminal: /dev/tty cannot be opened");
    let kit = sandbox_or_skip("sign_in_by_hand")
        .expect("the sandbox's tools (bubblewrap, pasta, ip) are on PATH and start");

    let path = std::env::var_os("PATH").unwrap_or_default();
    let found =
        found_on(&words[0], &path).unwrap_or_else(|| panic!("`{}` is not on PATH", words[0]));
    let mut read_only = program_folders(&found);
    for extra in std::env::split_paths(&std::env::var_os(SIGN_IN_MOUNTS).unwrap_or_default()) {
        if extra.is_absolute() && !read_only.contains(&extra) {
            read_only.push(extra);
        }
    }

    // The login folder as `factory login` makes it: a home and a control
    // folder, private.
    let login = tempfile::TempDir::new().unwrap();
    let make = |name: &str| {
        let folder = login.path().join(name);
        fs::DirBuilder::new().mode(0o700).create(&folder).unwrap();
        folder
    };
    let (home, control) = (make("home"), make("control"));
    fs::write(control.join("resolv.conf"), RESOLV_CONF).unwrap();
    let blocked = host_addresses(&kit.tools.ip).expect("the host's addresses can be read");
    let masked = masks(&read_only).expect("the program's folders hold no credential name");
    let resolv = resolv_target(Path::new("/etc/resolv.conf"));
    let own = fs::metadata("/proc/self").unwrap();
    let passed: Vec<(OsString, OsString)> = std::env::vars_os().collect();
    let here = Mount {
        source: home.clone(),
        target: home.clone(),
    };
    // The login shape mounts only the home; the other two are unused.
    let mounts = WorkerMounts {
        work: here.clone(),
        input: here.clone(),
        output: here,
    };
    let spec = SandboxSpec {
        shape: Shape::Login,
        tools: &kit.tools,
        program: &kit.program,
        mounts: &mounts,
        control: &control,
        read_only: &read_only,
        masks: &masked,
        nix_daemon: false,
        resolv_target: Some(&resolv),
        blocked: &blocked,
        chdir: &home,
        uid: own.uid(),
        gid: own.gid(),
        passed: &passed,
        sources: &[],
        login: None,
        profile: &[],
    };
    // No export: the count is 0.
    let mut inner: Vec<OsString> = vec![
        home.join("export").into_os_string(),
        "0".into(),
        "--".into(),
    ];
    inner.extend(words.iter().map(OsString::from));
    let built = command(&spec, &inner);

    println!("sign-in started: the command runs in the login sandbox on this terminal");
    let mut stage =
        start_on_terminal(&built, control.clone(), &terminal).expect("the sign-in sandbox starts");
    let status = loop {
        if let Some(status) = poll_stage(&mut stage, &SystemClock) {
            break status;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    println!("\nsign-in ended: {status}");
}
