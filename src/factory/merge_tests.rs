use git2::{ObjectType, Oid};

use super::{
    history::{Bounds, Reader, Snapshot, Version},
    history_fixture::World,
    merge::{MergeProblem, file_merge, merge_snapshots},
};

const REGULAR: u32 = 0o100644;
const EXECUTABLE: u32 = 0o100755;
const LINK: u32 = 0o120000;
const MEBIBYTE: usize = 1024 * 1024;

type Content = &'static [u8];

/// A label, the base, ours and theirs, and the content a clean merge gives.
type FileRow = (&'static str, Content, Content, Content, Option<Content>);

/// libgit2's text merge, by its own answers (design Part D, F-10, F-18, F-25).
///
/// This test runs alone in its first red and first green runs, so that the
/// first row's `file_merge` is the first libgit2 call in the process: the
/// function initialises libgit2 itself, and no row makes another `git2` call
/// before it.
#[test]
fn the_file_merge() {
    let seven: Content = b"1\n2\n3\n4\n5\n6\n7\n";
    let rows: Vec<FileRow> = vec![
        // Ours equals the base and theirs is empty: libgit2 leaves the
        // result's pointer null (F-25), and the content is empty (F-18).
        (
            "theirs empties the file",
            b"x\ny\n",
            b"x\ny\n",
            b"",
            Some(b""),
        ),
        (
            "ours empties the file",
            b"x\ny\n",
            b"",
            b"x\ny\n",
            Some(b""),
        ),
        ("both empty the file", b"x\ny\n", b"", b"", Some(b"")),
        (
            "two disjoint changes",
            seven,
            b"one\n2\n3\n4\n5\n6\n7\n",
            b"1\n2\n3\n4\n5\n6\nseven\n",
            Some(b"one\n2\n3\n4\n5\n6\nseven\n"),
        ),
        (
            "one line changed both ways",
            seven,
            b"1\n2\nthree\n4\n5\n6\n7\n",
            b"1\n2\nIII\n4\n5\n6\n7\n",
            None,
        ),
        (
            "a NUL byte on both sides",
            b"a\0\n",
            b"a\0b\n",
            b"a\0c\n",
            None,
        ),
        (
            "a NUL byte on one side only",
            b"a\n",
            b"a\nb\n",
            b"a\0\n",
            None,
        ),
    ];
    let mut wrong = Vec::new();
    for (label, base, ours, theirs, expected) in rows {
        let actual = file_merge(base, ours, theirs);
        let expected = Ok(expected.map(<[u8]>::to_vec));
        if actual != expected {
            wrong.push(format!("{label}: {actual:?}, expected {expected:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// A file of a snapshot a row describes.
struct File {
    path: &'static str,
    content: Vec<u8>,
    mode: u32,
}

fn file(path: &'static str, content: impl Into<Vec<u8>>, mode: u32) -> File {
    File {
        path,
        content: content.into(),
        mode,
    }
}

fn regular(path: &'static str, content: impl Into<Vec<u8>>) -> File {
    file(path, content, REGULAR)
}

/// What a row expects.
enum Expected {
    /// The merged snapshot: each path, its content (hashed as a blob) and its
    /// mode.
    Merged(Vec<File>),
    /// A conflict at the path.
    Conflict(&'static str),
}

struct Case {
    base: Vec<File>,
    ours: Vec<File>,
    theirs: Vec<File>,
    expected: Expected,
}

fn case(base: Vec<File>, ours: Vec<File>, theirs: Vec<File>, expected: Expected) -> Case {
    Case {
        base,
        ours,
        theirs,
        expected,
    }
}

/// The snapshot of `files`, their blobs written to the clone.
fn written(world: &World, files: &[File]) -> Snapshot {
    let mut snapshot = Snapshot::default();
    for file in files {
        let id = world.repository.blob(&file.content).unwrap();
        snapshot.paths.insert(
            file.path.as_bytes().to_vec(),
            Version {
                id,
                mode: file.mode,
            },
        );
    }
    snapshot
}

/// The snapshot `files` give when nothing is written: each blob's ID is its
/// hash.
fn hashed(files: &[File]) -> Snapshot {
    let mut snapshot = Snapshot::default();
    for file in files {
        snapshot.paths.insert(
            file.path.as_bytes().to_vec(),
            Version {
                id: Oid::hash_object(ObjectType::Blob, &file.content).unwrap(),
                mode: file.mode,
            },
        );
    }
    snapshot
}

/// The objects of the clone's database.
fn objects(world: &World) -> usize {
    let mut count = 0;
    world
        .repository
        .odb()
        .unwrap()
        .foreach(|_| {
            count += 1;
            true
        })
        .unwrap();
    count
}

/// Sixteen lines of a mebibyte: the first byte of the first line is `first`
/// and of the last `last`, so that two changes are far apart; `extra` bytes
/// more are added to the last line. With `extra` 0 the file is 16 MiB.
fn big(first: u8, last: u8, extra: usize) -> Vec<u8> {
    let mut content = Vec::with_capacity(16 * MEBIBYTE + extra);
    for line in 0..16 {
        let mark = match line {
            0 => first,
            15 => last,
            _ => b'.',
        };
        content.push(mark);
        let length = MEBIBYTE - 2 + if line == 15 { extra } else { 0 };
        content.extend(std::iter::repeat_n(b'.', length));
        content.push(b'\n');
    }
    content
}

/// `count` numbered lines, the first and the last replaced by `first` and
/// `last` when given.
fn numbered(count: usize, first: Option<&str>, last: Option<&str>) -> Vec<u8> {
    let mut content = String::new();
    for line in 0..count {
        match (line, first, last) {
            (0, Some(first), _) => content.push_str(first),
            (line, _, Some(last)) if line == count - 1 => content.push_str(last),
            _ => content.push_str(&line.to_string()),
        }
        content.push('\n');
    }
    content.into_bytes()
}

type Row = (&'static str, fn() -> Case);

/// The file-by-file merge of three snapshots (design Part D, K-19).
#[test]
fn the_file_by_file_merge() {
    const SEVEN: &str = "1\n2\n3\n4\n5\n6\n7\n";
    let rows: Vec<Row> = vec![
        ("one side changed", || {
            case(
                vec![regular("a", "x\n"), regular("keep", "k\n")],
                vec![regular("a", "y\n"), regular("keep", "k\n")],
                vec![regular("a", "x\n"), regular("keep", "k\n")],
                Expected::Merged(vec![regular("a", "y\n"), regular("keep", "k\n")]),
            )
        }),
        ("the other side changed", || {
            case(
                vec![regular("a", "x\n")],
                vec![regular("a", "x\n")],
                vec![regular("a", "y\n")],
                Expected::Merged(vec![regular("a", "y\n")]),
            )
        }),
        ("both sides the same", || {
            case(
                vec![regular("a", "x\n")],
                vec![regular("a", "y\n")],
                vec![regular("a", "y\n")],
                Expected::Merged(vec![regular("a", "y\n")]),
            )
        }),
        ("one side added a file, the other removed another", || {
            case(
                vec![regular("old", "o\n")],
                vec![regular("old", "o\n"), regular("new", "n\n")],
                vec![],
                Expected::Merged(vec![regular("new", "n\n")]),
            )
        }),
        ("one side emptied a file", || {
            case(
                vec![regular("a", "x\ny\n")],
                vec![regular("a", "x\ny\n")],
                vec![regular("a", "")],
                Expected::Merged(vec![regular("a", "")]),
            )
        }),
        ("different lines of a text file", || {
            case(
                vec![regular("a", SEVEN)],
                vec![regular("a", "one\n2\n3\n4\n5\n6\n7\n")],
                vec![regular("a", "1\n2\n3\n4\n5\n6\nseven\n")],
                Expected::Merged(vec![regular("a", "one\n2\n3\n4\n5\n6\nseven\n")]),
            )
        }),
        ("one line changed both ways", || {
            case(
                vec![regular("a", SEVEN)],
                vec![regular("a", "1\n2\nthree\n4\n5\n6\n7\n")],
                vec![regular("a", "1\n2\nIII\n4\n5\n6\n7\n")],
                Expected::Conflict("a"),
            )
        }),
        ("added on both sides with different content", || {
            case(
                vec![],
                vec![regular("a", "x\n")],
                vec![regular("a", "y\n")],
                Expected::Conflict("a"),
            )
        }),
        ("added on both sides with the same content", || {
            case(
                vec![],
                vec![regular("a", "x\n")],
                vec![regular("a", "x\n")],
                Expected::Merged(vec![regular("a", "x\n")]),
            )
        }),
        ("changed here, removed there", || {
            case(
                vec![regular("a", "x\n")],
                vec![regular("a", "y\n")],
                vec![],
                Expected::Conflict("a"),
            )
        }),
        ("removed here, changed there", || {
            case(
                vec![regular("a", "x\n")],
                vec![],
                vec![regular("a", "y\n")],
                Expected::Conflict("a"),
            )
        }),
        ("a binary file changed on both sides", || {
            case(
                vec![regular("a", b"a\0\n".to_vec())],
                vec![regular("a", b"a\0b\n".to_vec())],
                vec![regular("a", b"a\0c\n".to_vec())],
                Expected::Conflict("a"),
            )
        }),
        ("a file of 16 MiB changed in two places merges", || {
            case(
                vec![regular("big", big(b'0', b'0', 0))],
                vec![regular("big", big(b'1', b'0', 0))],
                vec![regular("big", big(b'0', b'1', 0))],
                Expected::Merged(vec![regular("big", big(b'1', b'1', 0))]),
            )
        }),
        ("a file over 16 MiB changed on both sides", || {
            case(
                vec![regular("big", big(b'0', b'0', 1))],
                vec![regular("big", big(b'1', b'0', 1))],
                vec![regular("big", big(b'0', b'1', 1))],
                Expected::Conflict("big"),
            )
        }),
        (
            "a file of 1,000,000 lines changed on both sides in different lines merges",
            || {
                case(
                    vec![regular("many", numbered(1_000_000, None, None))],
                    vec![regular("many", numbered(1_000_000, Some("ours"), None))],
                    vec![regular("many", numbered(1_000_000, None, Some("theirs")))],
                    Expected::Merged(vec![regular(
                        "many",
                        numbered(1_000_000, Some("ours"), Some("theirs")),
                    )]),
                )
            },
        ),
        (
            // Decision 15, one side only and by its last line alone: the base
            // and ours hold 1,000,000 lines, theirs adds a line with no
            // newline, so a count of one side, or a count of newlines, merges
            // this cleanly.
            "a file of which one side has 1,000,001 lines, the last with no newline, changed on both sides in different lines (decision 15)",
            || {
                let mut theirs = numbered(1_000_000, None, None);
                theirs.extend_from_slice(b"end");
                case(
                    vec![regular("many", numbered(1_000_000, None, None))],
                    vec![regular("many", numbered(1_000_000, Some("ours"), None))],
                    vec![regular("many", theirs)],
                    Expected::Conflict("many"),
                )
            },
        ),
        ("a file against a folder", || {
            case(
                vec![],
                vec![regular("a", "x\n")],
                vec![regular("a/b", "y\n")],
                Expected::Conflict("a"),
            )
        }),
        ("a folder against a file", || {
            case(
                vec![],
                vec![regular("a/b", "y\n")],
                vec![regular("a", "x\n")],
                Expected::Conflict("a"),
            )
        }),
        ("a file against a folder, unchanged in the base", || {
            case(
                vec![regular("a", "x\n")],
                vec![regular("a", "x\n")],
                vec![regular("a/b", "y\n")],
                Expected::Conflict("a"),
            )
        }),
        ("a mode change on one side and content on the other", || {
            case(
                vec![regular("a", "x\n")],
                vec![file("a", "x\n", EXECUTABLE)],
                vec![regular("a", "y\n")],
                Expected::Merged(vec![file("a", "y\n", EXECUTABLE)]),
            )
        }),
        ("a mode change and a disjoint text change", || {
            case(
                vec![regular("a", SEVEN)],
                vec![file("a", "one\n2\n3\n4\n5\n6\n7\n", EXECUTABLE)],
                vec![regular("a", "1\n2\n3\n4\n5\n6\nseven\n")],
                Expected::Merged(vec![file("a", "one\n2\n3\n4\n5\n6\nseven\n", EXECUTABLE)]),
            )
        }),
        ("a mode clash", || {
            case(
                vec![regular("a", "x\n")],
                vec![file("a", "y\n", EXECUTABLE)],
                vec![file("a", "x\n", LINK)],
                Expected::Conflict("a"),
            )
        }),
        ("a symbolic link changed on both sides", || {
            case(
                vec![file("l", "a", LINK)],
                vec![file("l", "b", LINK)],
                vec![file("l", "c", LINK)],
                Expected::Conflict("l"),
            )
        }),
        ("a symbolic link changed on one side", || {
            case(
                vec![file("l", "a", LINK)],
                vec![file("l", "b", LINK)],
                vec![file("l", "a", LINK)],
                Expected::Merged(vec![file("l", "b", LINK)]),
            )
        }),
        ("the first conflict in byte order is named", || {
            case(
                vec![regular("m", "x\n"), regular("z", "x\n")],
                vec![regular("m", "y\n"), regular("z", "y\n")],
                vec![regular("m", "w\n"), regular("z", "w\n")],
                Expected::Conflict("m"),
            )
        }),
    ];
    let mut wrong = Vec::new();
    for (label, build) in rows {
        let world = World::new();
        let case = build();
        let base = written(&world, &case.base);
        let ours = written(&world, &case.ours);
        let theirs = written(&world, &case.theirs);
        let before = objects(&world);
        let reader = Reader::new(&world.repository, Bounds::DEFAULT);
        let actual = merge_snapshots(&reader, &base, &ours, &theirs);
        let after = objects(&world);
        if before != after {
            wrong.push(format!("{label}: {before} objects before, {after} after"));
        }
        let expected = match case.expected {
            Expected::Merged(files) => Ok(hashed(&files)),
            Expected::Conflict(path) => Err(MergeProblem::Conflict(path.as_bytes().to_vec())),
        };
        if actual != expected {
            wrong.push(format!("{label}: {actual:?}, expected {expected:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
