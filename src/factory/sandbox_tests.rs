//! The sandbox's tools and the test gate.

use std::ffi::OsString;

use super::sandbox::{MissingTool, Tools};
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
