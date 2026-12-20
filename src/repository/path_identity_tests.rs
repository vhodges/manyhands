//! The path-identity functions on real directories and links.
use super::*;
use std::{fs, sync::LazyLock};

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
    let rows: Vec<(PathBuf, Option<PathBuf>)> = vec![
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
    let rows = {
        let mut rows = rows;
        rows.push((PathBuf::from("/a"), None));
        rows
    };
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

// ---------------------------------------------------------------------------
// The source scan (design Part C, R-11)
// ---------------------------------------------------------------------------
//
// Path identity is decided in this module alone. The scan reads the product's
// text, statement by statement, and reports a comparison of a reported path
// that is written by hand: it over-matches rather than misses, and the
// allowlist holds the same-source sites it absorbs, each with its reason.

/// One reported statement.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Finding {
    /// The file, relative to the scanned root, with `/` separators.
    file: String,
    line: usize,
    pattern: u8,
    /// The statement, whitespace collapsed.
    text: String,
}

/// Replaces comments and string and character literals by spaces, keeping
/// every newline and the text's length, so braces and operators inside them do
/// not count.
fn blank_literals(text: &str) -> String {
    blank_source(text, true)
}

/// `blank_literals`, or with `strings` false only the comments blanked (a
/// `#[path = "x.rs"]` stays readable); strings are still skipped over.
fn blank_source(text: &str, strings: bool) -> String {
    let bytes = text.as_bytes();
    let mut out = bytes.to_vec();
    let blank_text = |out: &mut Vec<u8>, from: usize, to: usize| {
        for byte in &mut out[from..to] {
            if *byte != b'\n' {
                *byte = b' ';
            }
        }
    };
    let blank = |out: &mut Vec<u8>, from: usize, to: usize| {
        if strings {
            blank_text(out, from, to)
        }
    };
    let ident = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_';
    let mut at = 0;
    while at < bytes.len() {
        let byte = bytes[at];
        if byte == b'/' && bytes.get(at + 1) == Some(&b'/') {
            let end = bytes[at..]
                .iter()
                .position(|b| *b == b'\n')
                .map_or(bytes.len(), |n| at + n);
            blank_text(&mut out, at, end);
            at = end;
        } else if byte == b'/' && bytes.get(at + 1) == Some(&b'*') {
            let mut depth = 0;
            let mut end = at;
            while end < bytes.len() {
                if bytes[end..].starts_with(b"/*") {
                    depth += 1;
                    end += 2;
                } else if bytes[end..].starts_with(b"*/") {
                    depth -= 1;
                    end += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    end += 1;
                }
            }
            blank_text(&mut out, at, end);
            at = end;
        } else if byte == b'r' && (at == 0 || !ident(bytes[at - 1])) && {
            let hashes = bytes[at + 1..].iter().take_while(|b| **b == b'#').count();
            bytes.get(at + 1 + hashes) == Some(&b'"')
        } {
            let hashes = bytes[at + 1..].iter().take_while(|b| **b == b'#').count();
            let mut closing = vec![b'"'];
            closing.extend(std::iter::repeat_n(b'#', hashes));
            let start = at + 2 + hashes;
            let end = bytes[start..]
                .windows(closing.len())
                .position(|w| w == closing.as_slice())
                .map_or(bytes.len(), |n| start + n + closing.len());
            blank(&mut out, at, end);
            at = end;
        } else if byte == b'"' {
            let mut end = at + 1;
            while end < bytes.len() && bytes[end] != b'"' {
                end += if bytes[end] == b'\\' { 2 } else { 1 };
            }
            let end = (end + 1).min(bytes.len());
            blank(&mut out, at, end);
            at = end;
        } else if byte == b'\'' {
            // A character literal, not a lifetime: `'\…'` or one character
            // and a closing quote.
            let literal_end = if bytes.get(at + 1) == Some(&b'\\') {
                bytes[at + 2..]
                    .iter()
                    .position(|b| *b == b'\'')
                    .map(|n| at + 2 + n + 1)
            } else {
                let width = text[at + 1..].chars().next().map_or(0, char::len_utf8);
                (width > 0 && bytes.get(at + 1 + width) == Some(&b'\'')).then_some(at + 2 + width)
            };
            match literal_end {
                Some(end) => {
                    blank(&mut out, at, end);
                    at = end;
                }
                None => at += 1,
            }
        } else {
            at += 1;
        }
    }
    String::from_utf8(out).expect("blanking keeps UTF-8 valid")
}

/// Blanks every item a `#[cfg(test)]` attribute guards (to its matching brace
/// or semicolon), including the attributes between it and the item.
fn blank_cfg_test_items(blanked: &str) -> String {
    static MARKER: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"#\s*\[\s*cfg\s*\(\s*(?:all\s*\([^\]]*?\btest\b|test\s*\))[^\]]*\]")
            .unwrap()
    });
    let marker = &*MARKER;
    let mut out = blanked.as_bytes().to_vec();
    for found in marker.find_iter(blanked) {
        let bytes = blanked.as_bytes();
        let mut at = found.end();
        // Further attributes on the same item.
        loop {
            let rest = &blanked[at..];
            let trimmed = rest.trim_start();
            if trimmed.starts_with("#[") {
                let start = at + (rest.len() - trimmed.len());
                let mut depth = 0;
                let mut end = start;
                while end < bytes.len() {
                    match bytes[end] {
                        b'[' => depth += 1,
                        b']' => {
                            depth -= 1;
                            if depth == 0 {
                                end += 1;
                                break;
                            }
                        }
                        _ => {}
                    }
                    end += 1;
                }
                at = end;
            } else {
                break;
            }
        }
        let end = guarded_item_end(blanked, at);
        for byte in &mut out[found.start()..end.min(bytes.len())] {
            if *byte != b'\n' {
                *byte = b' ';
            }
        }
    }
    String::from_utf8(out).expect("blanking keeps UTF-8 valid")
}

/// Where the item or member a `#[cfg(test)]` guards ends, starting after its
/// attributes. An item (`fn`, `mod`, `impl`, `struct`, `use`, ...) ends at its
/// first top-level `;` or after its first `{…}`. Anything else is a member of
/// an enclosing container (a struct field, an enum variant, a struct-literal
/// field, a statement) and ends after its top-level `,` or `;`, after a
/// block that ends it, or where the enclosing container closes.
fn guarded_item_end(blanked: &str, at: usize) -> usize {
    static ITEM: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(
            r"^\s*(?:pub\s*(?:\([^)]*\)\s*)?)?(?:fn|mod|impl|struct|enum|trait|use|const|static|type|unsafe|async|extern|union|macro_rules|macro)\b",
        )
        .unwrap()
    });
    let bytes = blanked.as_bytes();
    let item = ITEM.is_match(&blanked[at..]);
    let mut nesting = 0i32;
    let mut end = at;
    while end < bytes.len() {
        match bytes[end] {
            b'(' | b'[' => nesting += 1,
            b'{' if item && nesting == 0 => {
                let mut depth = 0;
                while end < bytes.len() {
                    match bytes[end] {
                        b'{' => depth += 1,
                        b'}' => {
                            depth -= 1;
                            if depth == 0 {
                                return end + 1;
                            }
                        }
                        _ => {}
                    }
                    end += 1;
                }
                return bytes.len();
            }
            b'{' => nesting += 1,
            b')' | b']' | b'}' => {
                nesting -= 1;
                if nesting < 0 {
                    // The enclosing container closes here.
                    return end;
                }
                if !item && nesting == 0 && bytes[end] == b'}' {
                    // A block member ends after its `}`, and its `,` or `;`.
                    let rest = blanked[end + 1..].trim_start();
                    return if rest.starts_with([',', ';']) {
                        end + 1 + (blanked[end + 1..].len() - rest.len()) + 1
                    } else {
                        end + 1
                    };
                }
            }
            b';' if nesting == 0 => return end + 1,
            b',' if nesting == 0 && !item => return end + 1,
            _ => {}
        }
        end += 1;
    }
    bytes.len()
}

/// The statements of blanked text: up to `;`, `{` or `}`, whitespace
/// collapsed, with the line each starts on.
fn statements(blanked: &str) -> Vec<(usize, String)> {
    let mut found = Vec::new();
    let mut line = 1;
    let mut start_line = None;
    let mut current = String::new();
    for character in blanked.chars() {
        match character {
            ';' | '{' | '}' => {
                if let Some(first) = start_line.take() {
                    found.push((
                        first,
                        current.split_whitespace().collect::<Vec<_>>().join(" "),
                    ));
                }
                current.clear();
            }
            other => {
                if !other.is_whitespace() && start_line.is_none() {
                    start_line = Some(line);
                }
                current.push(other);
            }
        }
        if character == '\n' {
            line += 1;
        }
    }
    if let Some(first) = start_line {
        found.push((
            first,
            current.split_whitespace().collect::<Vec<_>>().join(" "),
        ));
    }
    found
}

/// The sides of every `==` and `!=` in a statement, after splitting it at
/// `&&` and `||`.
fn operands(statement: &str) -> Vec<String> {
    let mut sides = Vec::new();
    for part in statement.split("&&").flat_map(|part| part.split("||")) {
        let bytes = part.as_bytes();
        let mut segments = Vec::new();
        let mut from = 0;
        let mut at = 0;
        while at + 1 < bytes.len() {
            let before = if at == 0 { b' ' } else { bytes[at - 1] };
            let after = bytes.get(at + 2).copied().unwrap_or(b' ');
            let equals = bytes[at] == b'=' && bytes[at + 1] == b'=';
            let not_equals = bytes[at] == b'!' && bytes[at + 1] == b'=';
            if (equals && !matches!(before, b'<' | b'>' | b'=' | b'!') && after != b'=')
                || (not_equals && after != b'=')
            {
                segments.push(&part[from..at]);
                from = at + 2;
                at += 2;
            } else {
                at += 1;
            }
        }
        if !segments.is_empty() {
            segments.push(&part[from..]);
            sides.extend(segments.into_iter().map(str::to_owned));
        }
    }
    sides
}

/// Which patterns a statement matches, given the five statements before it
/// in its function (for the worktree's `.path()`).
fn matched_patterns(file: &str, statement: &str, before: &[&str]) -> Vec<u8> {
    static CANONICALIZED: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"canonicalize\s*\(").unwrap());
    static JOINED: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"(\.commondir\(\)|\.path\(\))\s*\.join\(").unwrap());
    let canonicalized = &*CANONICALIZED;
    let mut found = Vec::new();
    let sides = operands(statement);
    if sides
        .iter()
        .any(|side| side.contains(".workdir()") || side.contains(".commondir()"))
    {
        found.push(1);
    }
    if sides
        .iter()
        .any(|side| canonicalized.is_match(side) && (side.contains(".ok()") || side.contains('?')))
    {
        found.push(2);
    }
    let from_worktree =
        |text: &str| text.contains("find_worktree(") || text.contains(".worktrees()");
    if sides.iter().any(|side| side.contains(".path()"))
        && (from_worktree(statement) || before.iter().any(|text| from_worktree(text)))
    {
        found.push(3);
    }
    if file.contains("repository/context_retirement/") && JOINED.is_match(statement) {
        found.push(4);
    }
    found
}

/// The `.rs` files under `root` the scan reads, as paths relative to it:
/// not test files, not files a `#[cfg(test)] mod x;` compiles.
fn scanned_files(root: &Path) -> Vec<PathBuf> {
    fn walk(root: &Path, at: &Path, found: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(at).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_str().unwrap().to_owned();
            if path.is_dir() {
                if !(name.ends_with("_tests") || name == "test_support") {
                    walk(root, &path, found);
                }
            } else if name.ends_with(".rs") && !(name.ends_with("_tests.rs") || name == "tests.rs")
            {
                found.push(path.strip_prefix(root).unwrap().to_owned());
            }
        }
    }
    let mut files = Vec::new();
    walk(root, root, &mut files);
    // Files a `#[cfg(test)] mod x;` declaration compiles, and, from those,
    // the modules they declare.
    let declaration = regex::Regex::new(
        r#"(?s)#\s*\[\s*cfg\s*\(\s*(?:all\s*\([^\]]*?\btest\b|test\s*\))[^\]]*\]((?:\s*#\s*\[[^\]]*\])*)\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+)\s*;"#,
    )
    .unwrap();
    let any_declaration = regex::Regex::new(
        r#"(?s)((?:#\s*\[[^\]]*\]\s*)*)(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+)\s*;"#,
    )
    .unwrap();
    let path_attribute = regex::Regex::new(r#"path\s*=\s*"([^"]*)""#).unwrap();
    let resolve = |from: &Path, attributes: &str, name: &str| -> Option<PathBuf> {
        let directory = from.parent().unwrap_or(Path::new(""));
        if let Some(path) = path_attribute.captures(attributes) {
            return Some(directory.join(&path[1]));
        }
        let own = from.file_stem().unwrap().to_str().unwrap();
        let base = if matches!(own, "mod" | "lib" | "main") {
            directory.to_owned()
        } else {
            directory.join(own)
        };
        [
            base.join(format!("{name}.rs")),
            base.join(name).join("mod.rs"),
        ]
        .into_iter()
        .find(|candidate| root.join(candidate).exists())
    };
    let mut test_only: std::collections::BTreeSet<PathBuf> = std::collections::BTreeSet::new();
    let mut queue: Vec<PathBuf> = Vec::new();
    let all: Vec<PathBuf> = {
        let mut every = Vec::new();
        // Every file, tests included: a declaration may sit in one.
        fn every_file(root: &Path, at: &Path, found: &mut Vec<PathBuf>) {
            for entry in fs::read_dir(at).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    every_file(root, &path, found);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    found.push(path.strip_prefix(root).unwrap().to_owned());
                }
            }
        }
        every_file(root, root, &mut every);
        every
    };
    for file in &all {
        let text = blank_source(&fs::read_to_string(root.join(file)).unwrap(), false);
        for found in declaration.captures_iter(&text) {
            if let Some(target) = resolve(file, &found[1], &found[2])
                && test_only.insert(target.clone())
            {
                queue.push(target);
            }
        }
    }
    while let Some(file) = queue.pop() {
        let Ok(text) = fs::read_to_string(root.join(&file)) else {
            continue;
        };
        let text = blank_source(&text, false);
        for found in any_declaration.captures_iter(&text) {
            if let Some(target) = resolve(&file, &found[1], &found[2])
                && test_only.insert(target.clone())
            {
                queue.push(target);
            }
        }
    }
    files.retain(|file| !test_only.contains(file));
    files.sort();
    files
}

/// The findings under `root` (a `src` directory): a statement outside
/// `path_identity.rs` that compares a path libgit2 reports, or a
/// canonicalization, by hand (design Part C's four patterns).
fn scan(root: &Path) -> Vec<Finding> {
    static FUNCTION: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"\bfn\s+\w+").unwrap());
    let mut found = Vec::new();
    for file in scanned_files(root) {
        let relative = file
            .components()
            .map(|c| c.as_os_str().to_str().unwrap())
            .collect::<Vec<_>>()
            .join("/");
        if relative == "repository/path_identity.rs" || relative == "path_identity.rs" {
            continue;
        }
        let text = fs::read_to_string(root.join(&file)).unwrap();
        let text = blank_cfg_test_items(&blank_literals(&text));
        let all = statements(&text);
        for (index, (line, statement)) in all.iter().enumerate() {
            // The statements before this one, back to the start of its function.
            let mut before: Vec<&str> = Vec::new();
            for (_, earlier) in all[..index].iter().rev().take(5) {
                before.push(earlier);
                if FUNCTION.is_match(earlier) {
                    break;
                }
            }
            for pattern in matched_patterns(&relative, statement, &before) {
                found.push(Finding {
                    file: relative.clone(),
                    line: *line,
                    pattern,
                    text: statement.clone(),
                });
            }
        }
    }
    found
}

/// Writes `files` (path under the root, text) into a new temporary directory
/// and scans it.
fn scan_of(files: &[(&str, &str)]) -> Vec<Finding> {
    let w = world();
    for (path, text) in files {
        let at = w.root.join(path);
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        fs::write(at, text).unwrap();
    }
    scan(&w.root)
}

#[test]
fn the_scan_reports_each_pattern_and_skips_what_is_not_product_code() {
    // (a name, a function body, the patterns it must report)
    let rows: &[(&str, &str, &[u8])] = &[
        (
            "workdir against a stored path",
            "if git.workdir() != Some(row.worktree) { return; }",
            &[1],
        ),
        (
            "commondir after &&",
            "let ok = a == b && git.commondir() != other;",
            &[1],
        ),
        (
            "commondir after ||, on the right of ==",
            "if flag || ours == git.commondir() { return; }",
            &[1],
        ),
        (
            "fs::canonicalize chain rustfmt splits",
            "let same = fs::canonicalize(a)\n        .ok()\n        == Some(b);",
            &[2],
        ),
        (
            "both sides canonicalized",
            "if x.canonicalize().ok() != y.canonicalize().ok() { return; }",
            &[2],
        ),
        (
            "canonicalize with ?",
            "if p.canonicalize()? != q { return; }",
            &[2],
        ),
        (
            "a worktree's path, the lookup in the same statement",
            "let same = repo.find_worktree(\"x\").unwrap().path() == stored;",
            &[3],
        ),
        (
            "a worktree's path, the lookup earlier in the function",
            "let w = repo.find_worktree(\"x\")?;\n    let a = 1;\n    let same = w.path()\n        == stored;",
            &[3],
        ),
        (
            "no pattern: a plain comparison",
            "if a == b { return; }\n    let w = git.workdir();\n    let c = git.commondir().to_owned();",
            &[],
        ),
        (
            "a path from no worktree lookup",
            "let a = 1;\n    if dir.path() == stored { return; }",
            &[],
        ),
        (
            "text in a comment or a string",
            "// if git.workdir() != x { }\n    /* if p.canonicalize()? != q { } */\n    let s = \"git.commondir() == x\";\n    let r = r#\"a.canonicalize().ok() == b\"#;\n    let c = '\\'';",
            &[],
        ),
    ];
    for (name, body, expected) in rows {
        let source = format!("fn site() {{\n    {body}\n}}\n");
        let found: Vec<u8> = scan_of(&[("repository/site.rs", &source)])
            .iter()
            .map(|finding| finding.pattern)
            .collect();
        assert_eq!(&found, expected, "{name}: {source}");
        // The same text where it is not product code: reported nowhere.
        let guarded = format!(
            "#[cfg(test)]\nmod guarded {{\n{source}}}\n#[cfg(test)]\n{source}#[cfg(all(test, unix))]\nmod unix_only {{\n{source}}}\n"
        );
        for (path, text) in [
            ("repository/site_tests.rs", source.as_str()),
            ("repository/tests.rs", source.as_str()),
            ("repository/things_tests/site.rs", source.as_str()),
            ("repository/test_support/site.rs", source.as_str()),
            ("repository/path_identity.rs", source.as_str()),
            ("repository/guarded.rs", guarded.as_str()),
        ] {
            assert!(
                scan_of(&[(path, text)]).is_empty(),
                "{name}: reported in {path}"
            );
        }
        // A file a `#[cfg(test)] mod x;` compiles, by name, by `#[path]`, and
        // one it declares in turn.
        assert!(
            scan_of(&[
                (
                    "repository/world.rs",
                    "#[cfg(test)]\nmod support;\n#[cfg(test)]\n#[path = \"elsewhere/other.rs\"]\nmod other;\n"
                ),
                ("repository/world/support.rs", source.as_str()),
                ("repository/elsewhere/other.rs", "mod nested;\n"),
                ("repository/elsewhere/other/nested.rs", source.as_str()),
            ])
            .is_empty(),
            "{name}: reported in a file a cfg(test) mod compiles"
        );
    }
}

/// A `#[cfg(test)]` on a member (a field, a variant, a struct-literal field)
/// guards that member only: the product code after it is still read.
#[test]
fn a_cfg_test_member_hides_only_itself() {
    let site = "fn site() {\n    if git.workdir() != x {}\n}\n";
    let reported: &[(&str, String)] = &[
        (
            "a struct field",
            format!(
                "struct S {{\n    a: u8,\n    #[cfg(all(test, unix))]\n    workdir: PathBuf,\n}}\n{site}"
            ),
        ),
        (
            "the last field, no comma",
            format!("struct S {{\n    a: u8,\n    #[cfg(test)]\n    w: Vec<(u8, u8)>\n}}\n{site}"),
        ),
        (
            "enum variants",
            format!(
                "enum E {{\n    #[cfg(test)]\n    Fixture {{ a: u8 }},\n    #[cfg(test)]\n    Other(u8),\n    Real,\n}}\n{site}"
            ),
        ),
        (
            "a struct-literal field",
            format!(
                "fn make() -> S {{\n    S {{\n        a: 1,\n        #[cfg(test)]\n        workdir: x,\n        b: 2,\n    }}\n}}\n{site}"
            ),
        ),
        (
            "a guarded statement",
            "fn make() {\n    #[cfg(test)]\n    let a = 1;\n    if git.workdir() != x {}\n}\n"
                .to_owned(),
        ),
    ];
    for (name, source) in reported {
        let found = scan_of(&[("repository/site.rs", source)]);
        assert_eq!(found.len(), 1, "{name}: {found:?}");
        assert_eq!(found[0].pattern, 1, "{name}");
    }
    // An item still hides its body, generics and all.
    let hidden = "#[cfg(test)]\nfn t<A, B>(a: A, b: B) -> (A, B) {\n    if git.workdir() != x {}\n}\n#[cfg(test)]\nimpl<A, B> S<A, B> {\n    fn f(&self) { if git.workdir() != x {} }\n}\n";
    assert!(scan_of(&[("repository/site.rs", hidden)]).is_empty());
}

#[test]
fn the_scan_reports_pattern_four_only_in_context_retirement() {
    let source = "fn site() {\n    let p = git.commondir().join(\"packed-refs\");\n    let q = repo.path().join(\"HEAD\");\n}\n";
    let found = scan_of(&[
        ("repository/context_retirement/site.rs", source),
        ("repository/other.rs", source),
    ]);
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(
        found
            .iter()
            .all(|f| f.pattern == 4 && f.file == "repository/context_retirement/site.rs")
    );
}

/// The sites the scan reports that stay, each a statement of the product
/// that compares two paths read from one source, with the reason. A site
/// that compares a reported path with a stored or another reported one goes
/// through `path_identity` instead (decision 3).
const SAME_SOURCE: &[(&str, &str, &str)] = &[(
    "factory/history.rs",
    "repository.commondir() != repository.path()",
    "both paths are read from one libgit2 repository: the check asks whether it is a \
         linked worktree, not whether two paths name one directory",
)];

#[test]
fn no_path_comparison_is_written_by_hand_outside_the_module() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let found = scan(&src);
    let outside: Vec<String> = found
        .iter()
        .filter(|finding| {
            !SAME_SOURCE
                .iter()
                .any(|(file, text, _)| finding.file == *file && finding.text.contains(text))
        })
        .map(|finding| {
            format!(
                "{}:{} (pattern {}): {}",
                finding.file, finding.line, finding.pattern, finding.text
            )
        })
        .collect();
    assert!(
        outside.is_empty(),
        "a path comparison written by hand outside path_identity; convert it, or list it in \
         SAME_SOURCE with its reason:\n{}",
        outside.join("\n")
    );
}
