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
