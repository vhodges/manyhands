use super::unified_diff;

/// A change keeps its context and names both sides; from empty, every line is
/// an addition.
#[test]
fn a_diff_shows_the_change_with_context() {
    let diff = unified_diff("agents/a.md", b"a\nb\nc\n", b"a\nB\nc\n").unwrap();
    for expected in [
        "--- a/agents/a.md",
        "+++ b/agents/a.md",
        "-b",
        "+B",
        " a",
        " c",
    ] {
        assert!(
            diff.lines().any(|line| line == expected),
            "{expected:?} missing from {diff}"
        );
    }

    let added = unified_diff("agents/a.md", b"", b"x\ny\n").unwrap();
    for expected in ["+x", "+y"] {
        assert!(
            added.lines().any(|line| line == expected),
            "{expected:?} missing from {added}"
        );
    }
    assert!(
        !added
            .lines()
            .any(|line| line.starts_with('-') && !line.starts_with("---")),
        "{added}"
    );
}

/// A Git failure is an error, not an empty diff (a path with a NUL byte is
/// one Git cannot name).
#[test]
fn a_git_failure_is_an_error_not_an_empty_diff() {
    assert!(unified_diff("agents/a\0.md", b"a\n", b"b\n").is_err());
}

/// A NUL byte is valid UTF-8, and Git would call a buffer holding one binary:
/// the diff must still show its lines, since an approval is of what it shows.
#[test]
fn a_nul_byte_does_not_hide_the_change() {
    for (label, old, new) in [
        ("new side", &b"a\n"[..], &b"a\0b\n"[..]),
        ("old side", &b"a\0b\n"[..], &b"a\n"[..]),
        ("both sides", &b"a\0b\n"[..], &b"a\0c\n"[..]),
    ] {
        let diff = unified_diff("agents/a.md", old, new).unwrap();
        assert!(!diff.contains("Binary files"), "{label}: {diff}");
        let shown = if new.len() > old.len() {
            "+a\0b"
        } else {
            "-a\0b"
        };
        let shown = if label == "both sides" {
            "+a\0c"
        } else {
            shown
        };
        assert!(
            diff.lines().any(|line| line == shown),
            "{label}: {shown:?} missing from {diff:?}"
        );
    }
}
