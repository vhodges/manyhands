//! Reading a kept login, what the host keeps of it and its redaction (K-5,
//! R-25, R-31), without a sandbox.

#![cfg(target_os = "linux")]

use std::{
    ffi::CString,
    fs,
    os::unix::{ffi::OsStrExt, fs::symlink},
    path::Path,
    sync::Arc,
};

use tempfile::TempDir;
use zeroize::Zeroizing;

use super::{
    ErrorEvent, Login,
    harness::built_in,
    login::{FILE_BOUND, KeptLogin, ReadProblem, Redactor, TOKEN_BOUND, is_token, read_login},
};

fn make_fifo(path: &Path) {
    let name = CString::new(path.as_os_str().as_bytes()).unwrap();
    // SAFETY: `name` is a NUL-terminated path that lives through the call.
    assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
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
    for (file, usable) in [("[1]", false), ("nope", false), ("{}", true)] {
        keep(directory, "opencode", "auth.json", file.as_bytes());
        assert_eq!(
            KeptLogin::read(directory, &opencode).is_some(),
            usable,
            "{file}"
        );
    }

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
