//! The path-identity functions on real directories and links.
use super::*;
use std::fs;

struct World {
    _dir: tempfile::TempDir,
    /// The canonical spelling of the temporary directory.
    root: PathBuf,
}

fn world() -> World {
    let dir = tempfile::tempdir().unwrap();
    let root = fs::canonicalize(dir.path()).unwrap();
    World { _dir: dir, root }
}

fn dir(parent: &Path, name: &str) -> PathBuf {
    let path = parent.join(name);
    fs::create_dir_all(&path).unwrap();
    path
}

/// A link to the directory `target`, or `None` where this process may not
/// create one.
fn link(target: &Path, at: &Path) -> Option<PathBuf> {
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(target, at);
    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_dir(target, at);
    match made {
        Ok(()) => Some(at.to_owned()),
        Err(error) => {
            eprintln!("skipped: cannot create a link: {error}");
            None
        }
    }
}

#[test]
fn canonical_resolves_a_link_and_returns_the_error_unchanged() {
    let w = world();
    let real = dir(&w.root, "real");
    assert_eq!(canonical(&real).unwrap(), real);
    if let Some(alias) = link(&real, &w.root.join("alias")) {
        assert_eq!(canonical(&alias).unwrap(), real);
    }
    let missing = w.root.join("missing");
    assert_eq!(
        canonical(&missing).unwrap_err().kind(),
        fs::canonicalize(&missing).unwrap_err().kind()
    );
}

#[test]
fn same_joins_two_reported_spellings_and_never_two_failures() {
    let w = world();
    let a = dir(&w.root, "a");
    let b = dir(&w.root, "b");
    let missing = w.root.join("missing");
    let other_missing = w.root.join("other-missing");
    // (first, second, expected: Some(answer) or None for an error)
    let mut rows: Vec<(PathBuf, PathBuf, Option<bool>)> = vec![
        (a.clone(), a.clone(), Some(true)),
        (a.join("."), a.clone(), Some(true)),
        (a.join("..").join("a"), a.clone(), Some(true)),
        (a.clone(), b.clone(), Some(false)),
        (a.clone(), missing.clone(), None),
        (missing.clone(), a.clone(), None),
        (missing.clone(), other_missing.clone(), None),
        (missing.clone(), missing.clone(), None),
    ];
    if let Some(alias) = link(&a, &w.root.join("alias-a")) {
        rows.push((alias.clone(), a.clone(), Some(true)));
        rows.push((a.clone(), alias.clone(), Some(true)));
        rows.push((alias, b.clone(), Some(false)));
    }
    for (first, second, expected) in rows {
        let got = same(&first, &second);
        match expected {
            Some(answer) => assert_eq!(
                got.unwrap(),
                answer,
                "same({}, {})",
                first.display(),
                second.display()
            ),
            None => assert!(
                got.is_err(),
                "same({}, {}) must be an error, got {got:?}",
                first.display(),
                second.display()
            ),
        }
    }
}

#[test]
fn is_at_compares_the_stored_side_as_stored() {
    let w = world();
    let real = dir(&w.root, "real");
    let other = dir(&w.root, "other");
    let missing = w.root.join("missing");
    assert!(is_at(&real, &real).unwrap());
    assert!(is_at(&real.join("."), &real).unwrap());
    assert!(!is_at(&real, &other).unwrap());
    assert!(!is_at(&real, &missing).unwrap());
    assert!(is_at(&missing, &missing).is_err());
    assert!(is_at(&missing, &real).is_err());
    if let Some(alias) = link(&real, &w.root.join("alias")) {
        // A reported spelling of a stored canonical path.
        assert!(is_at(&alias, &real).unwrap());
        // The stored path is itself a link to the reported one's target: the
        // swapped worktree is not at the stored path.
        assert!(!is_at(&real, &alias).unwrap());
        assert!(!is_at(&alias, &alias).unwrap());
    }
}

#[test]
fn registered_at_refuses_a_recorded_path_with_a_link_among_its_ancestors() {
    let w = world();
    let parent = dir(&w.root, "parent");
    let stored = dir(&parent, "worktree");
    let other = dir(&parent, "other");
    let missing = parent.join("missing");
    assert!(registered_at(&stored, &stored).unwrap());
    assert!(registered_at(&stored.join("."), &stored).unwrap());
    assert!(!registered_at(&stored, &other).unwrap());
    assert!(registered_at(&missing, &stored).is_err());
    if let Some(alias) = link(&parent, &w.root.join("alias")) {
        // Recorded through a linked ancestor: it resolves to the stored path
        // but is not a plain spelling of it.
        assert!(!registered_at(&alias.join("worktree"), &stored).unwrap());
        // The same, with the link as the recorded path itself.
        assert!(!registered_at(&alias, &parent).unwrap());
        // A trailing `.` or separator does not hide the link in the last
        // component.
        assert!(!registered_at(&alias.join("."), &parent).unwrap());
        let mut trailing = alias.clone().into_os_string();
        trailing.push(std::path::MAIN_SEPARATOR_STR);
        assert!(!registered_at(Path::new(&trailing), &parent).unwrap());
        assert!(!plain_spelling(&alias.join(".")).unwrap());
        assert!(plain_spelling(&parent.join(".")).unwrap());
        assert!(plain_spelling(&parent.join("worktree").join(".")).unwrap());
    }
    if let Some(tail) = link(&stored, &parent.join("tail")) {
        assert!(!registered_at(&tail, &stored).unwrap());
    }
}

#[test]
fn a_registered_worktree_path_is_at_the_stored_canonical_path() {
    let w = world();
    let main = dir(&w.root, "main");
    let repository = git2::Repository::init(&main).unwrap();
    let signature = git2::Signature::now("Fixture", "fixture@example.invalid").unwrap();
    let tree = repository
        .find_tree(
            repository
                .index()
                .unwrap()
                .write_tree_to(&repository)
                .unwrap(),
        )
        .unwrap();
    repository
        .commit(Some("HEAD"), &signature, &signature, "first", &tree, &[])
        .unwrap();
    let wanted = w.root.join("linked");
    repository.worktree("linked", &wanted, None).unwrap();
    let registered = repository.find_worktree("linked").unwrap();
    let stored = canonical(&wanted).unwrap();
    assert!(is_at(registered.path(), &stored).unwrap());
    assert!(registered_at(registered.path(), &stored).unwrap());
}

#[test]
fn under_joins_plain_components_and_refuses_every_other_tail() {
    let w = world();
    let base = dir(&w.root, "base");
    // (tail, expected: Some(joined suffix) or None for an InvalidInput error)
    let mut rows: Vec<(PathBuf, Option<PathBuf>)> = vec![
        (PathBuf::from("a"), Some(base.join("a"))),
        (
            Path::new("a").join("b").join("c"),
            Some(base.join("a").join("b").join("c")),
        ),
        (PathBuf::from("a/b"), Some(base.join("a").join("b"))),
        // `Path::components` drops an interior `.`: the result holds none.
        (PathBuf::from("a/./b"), Some(base.join("a").join("b"))),
        (PathBuf::from(""), Some(base.clone())),
        (PathBuf::from(".."), None),
        (Path::new("a").join(".."), None),
        (Path::new("a").join("..").join("b"), None),
        (Path::new("..").join("a"), None),
        (PathBuf::from("."), None),
        (PathBuf::from("./a"), None),
        (w.root.clone(), None),
    ];
    #[cfg(unix)]
    rows.push((PathBuf::from("/a"), None));
    for (tail, expected) in rows {
        let got = under(&base, &tail);
        match expected {
            // An empty tail names `base` itself.
            Some(joined) => assert_eq!(got.unwrap(), joined, "under({})", tail.display()),
            None => assert_eq!(
                got.expect_err(&format!("under({}) must be refused", tail.display()))
                    .kind(),
                io::ErrorKind::InvalidInput,
                "under({})",
                tail.display()
            ),
        }
    }
}

#[test]
fn under_keeps_a_link_in_its_tail_unresolved() {
    let w = world();
    let base = dir(&w.root, "base");
    let target = dir(&w.root, "target");
    let Some(alias) = link(&target, &base.join("alias")) else {
        return;
    };
    let got = under(&base, &Path::new("alias").join("inner")).unwrap();
    assert_eq!(got, alias.join("inner"));
    assert_ne!(got, target.join("inner"));
    // The base is not resolved either: a link as base stays as given.
    let through = under(&alias, Path::new("inner")).unwrap();
    assert_eq!(through, alias.join("inner"));
}

#[cfg(windows)]
#[test]
fn under_refuses_a_windows_prefix_in_its_tail() {
    let w = world();
    let base = dir(&w.root, "base");
    for tail in [
        r"C:foo",
        r"C:\foo",
        r"\\?\C:\foo",
        r"\\server\share\x",
        r"\foo",
    ] {
        assert_eq!(
            under(&base, Path::new(tail)).unwrap_err().kind(),
            io::ErrorKind::InvalidInput,
            "under({tail})"
        );
    }
}

#[cfg(windows)]
mod windows {
    use super::*;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};

    fn plain(canonical: &Path) -> PathBuf {
        PathBuf::from(
            canonical
                .to_str()
                .unwrap()
                .strip_prefix(r"\\?\")
                .expect("a canonical Windows path is verbatim")
                .to_owned(),
        )
    }

    fn short(path: &Path) -> Option<PathBuf> {
        use windows_sys::Win32::Storage::FileSystem::GetShortPathNameW;
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        let mut buffer = vec![0u16; 1024];
        // SAFETY: `wide` is NUL-terminated and `buffer` is as long as it says.
        let written =
            unsafe { GetShortPathNameW(wide.as_ptr(), buffer.as_mut_ptr(), buffer.len() as u32) };
        if written == 0 || written as usize > buffer.len() {
            return None;
        }
        let short = PathBuf::from(std::ffi::OsString::from_wide(&buffer[..written as usize]));
        // Without a short name the call succeeds and returns the long path.
        (short != path).then_some(short)
    }

    #[test]
    fn every_spelling_of_one_directory_is_the_same_and_is_at_the_canonical_form() {
        let w = world();
        let real = dir(&w.root, "Mixed Case Directory");
        assert!(real.to_str().unwrap().starts_with(r"\\?\"));
        let plain = plain(&real);
        let slashed = PathBuf::from(plain.to_str().unwrap().replace('\\', "/"));
        let mut spellings = vec![real.clone(), plain, slashed];
        let flipped = real.to_str().unwrap().to_lowercase();
        spellings.push(PathBuf::from(flipped));
        match short(&real) {
            Some(short) => spellings.push(short),
            None => eprintln!("skipped: the volume has no 8.3 short name"),
        }
        for spelling in &spellings {
            assert!(
                same(spelling, &real).unwrap(),
                "same {}",
                spelling.display()
            );
            assert!(
                is_at(spelling, &real).unwrap(),
                "is_at {}",
                spelling.display()
            );
            for other in &spellings {
                assert!(same(spelling, other).unwrap());
            }
        }
        let different = dir(&w.root, "different");
        assert!(!is_at(&spellings[1], &different).unwrap());
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use super::*;

    #[test]
    fn the_var_spelling_of_the_temporary_directory_names_its_private_var_form() {
        let spelled = std::env::temp_dir();
        let resolved = canonical(&spelled).unwrap();
        assert!(same(&spelled, &resolved).unwrap());
        assert!(is_at(&spelled, &resolved).unwrap());
        if spelled == resolved {
            eprintln!("skipped: the temporary directory is already canonical");
            return;
        }
        // The stored side is not resolved: the unresolved spelling is not
        // where the resolved path is stored.
        assert!(resolved.starts_with("/private"));
        assert!(!is_at(&resolved, &spelled).unwrap());
    }
}
