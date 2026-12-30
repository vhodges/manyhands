//! The exchange (K-7): the folders, the pack written in, the defensive read of
//! what a worker returns, and the quarantine refs it is indexed under.
//!
//! The reading table runs every row and reports each failing row together, so
//! that a run against a stub shows them all. Bounds are small injected values:
//! no test writes a large file. The module is Unix-only, since the exchange
//! refuses elsewhere (R-28).

#![cfg(unix)]

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;

use git2::{Oid, Repository, Signature, Time};
use tempfile::TempDir;

use super::pack::{objects_to_return, write_pack};
use super::{
    ExchangeBounds, ExchangeError, ExchangeFailure, ExchangeRefusal, WorkerFolders,
    delete_run_refs, index_returned, prepare_folders, read_returned, write_pack_in,
};

const PRIMARY: &str = "refs/heads/main";
const TICKET: &str = "refs/heads/manyhands/ticket/T1";

/// A commit with one file `f` holding `content`, with fixed author and time.
fn commit(repository: &Repository, parents: &[Oid], content: &str) -> Oid {
    let blob = repository.blob(content.as_bytes()).unwrap();
    let mut builder = repository.treebuilder(None).unwrap();
    builder.insert("f", blob, 0o100644).unwrap();
    let tree = repository.find_tree(builder.write().unwrap()).unwrap();
    let signature = Signature::new("Tess", "tess@example.com", &Time::new(1_000, 0)).unwrap();
    let parents: Vec<_> = parents
        .iter()
        .map(|oid| repository.find_commit(*oid).unwrap())
        .collect();
    let parents: Vec<_> = parents.iter().collect();
    repository
        .commit(None, &signature, &signature, content, &tree, &parents)
        .unwrap()
}

/// A pack of everything `include` reaches except what `hide` holds, of whole
/// objects only, as the worker's side writes it.
fn pack_of(repository: &Repository, include: &[Oid], hide: &[Oid]) -> Vec<u8> {
    let tips: Vec<(Vec<u8>, Oid)> = include
        .iter()
        .enumerate()
        .map(|(index, oid)| (format!("refs/heads/t{index}").into_bytes(), *oid))
        .collect();
    let objects = objects_to_return(repository, &tips, hide, &ExchangeBounds::default()).unwrap();
    pack_objects(repository, &objects)
}

/// A pack of `objects`, whole.
fn pack_objects(repository: &Repository, objects: &[Oid]) -> Vec<u8> {
    let mut bytes = Vec::new();
    write_pack(repository, objects, &mut bytes, u64::MAX).unwrap();
    bytes
}

/// Indexes `pack` into `repository`.
fn index_into(repository: &Repository, pack: &[u8]) {
    let odb = repository.odb().unwrap();
    let mut writer = odb.packwriter().unwrap();
    writer.write_all(pack).unwrap();
    writer.commit().unwrap();
}

fn repository() -> (TempDir, Repository) {
    let directory = TempDir::new().unwrap();
    let repository = Repository::init_bare(directory.path()).unwrap();
    (directory, repository)
}

fn mkfifo(path: &Path) {
    let status = std::process::Command::new("mkfifo")
        .arg(path)
        .status()
        .expect("mkfifo runs");
    assert!(status.success());
}

fn folders_in(directory: &Path) -> WorkerFolders {
    let folders = WorkerFolders {
        input: directory.join("in"),
        output: directory.join("out"),
        work: directory.join("work"),
    };
    fs::create_dir_all(&folders.output).unwrap();
    folders
}

fn refs_text(lines: &[(&str, &str)]) -> String {
    lines
        .iter()
        .map(|(id, name)| format!("{id} {name}\n"))
        .collect()
}

#[test]
fn the_pack_in_holds_the_given_refs() {
    let (_source_directory, source) = repository();
    let base = commit(&source, &[], "base");
    let main = commit(&source, &[base], "main work");
    let ticket = commit(&source, &[base], "ticket work");
    let given = BTreeMap::from([(PRIMARY.to_owned(), main), (TICKET.to_owned(), ticket)]);

    let factory = TempDir::new().unwrap();
    let folders = prepare_folders(factory.path(), "worker one").unwrap();
    write_pack_in(&source, &given, &folders).unwrap();

    let list = fs::read_to_string(folders.input.join("refs")).unwrap();
    assert_eq!(
        list,
        format!("{main} {PRIMARY}\n{ticket} {TICKET}\n"),
        "one line per ref, in name order"
    );

    // A repository made from the pack and the list holds both histories.
    let (_directory, made) = repository();
    index_into(&made, &fs::read(folders.input.join("pack")).unwrap());
    for line in list.lines() {
        let (id, name) = line.split_once(' ').unwrap();
        made.reference(name, Oid::from_str(id).unwrap(), false, "test")
            .unwrap();
    }
    for (name, history) in [
        (PRIMARY, vec!["main work", "base"]),
        (TICKET, vec!["ticket work", "base"]),
    ] {
        let mut walk = made.revwalk().unwrap();
        walk.push_ref(name).unwrap();
        let messages: Vec<String> = walk
            .map(|oid| {
                let commit = made.find_commit(oid.unwrap()).unwrap();
                let blob = commit
                    .tree()
                    .unwrap()
                    .get_name("f")
                    .unwrap()
                    .to_object(&made)
                    .unwrap()
                    .into_blob()
                    .unwrap();
                assert_eq!(blob.content(), commit.message().unwrap().as_bytes());
                commit.message().unwrap().to_owned()
            })
            .collect();
        assert_eq!(messages, history, "the history of {name}");
    }
}

/// What a row of the reading table starts from.
struct Good {
    refs: String,
    pack: Vec<u8>,
}

fn good() -> Good {
    let (_directory, worker) = repository();
    let commit = commit(&worker, &[], "returned");
    Good {
        refs: refs_text(&[(&commit.to_string(), "refs/heads/work")]),
        pack: pack_of(&worker, &[commit], &[]),
    }
}

const ONES: &str = "1111111111111111111111111111111111111111";

fn header(version: u32, count: u32) -> Vec<u8> {
    let mut bytes = b"PACK".to_vec();
    bytes.extend(version.to_be_bytes());
    bytes.extend(count.to_be_bytes());
    bytes
}

const BOUNDS: ExchangeBounds = ExchangeBounds {
    ref_bytes: 256,
    ref_lines: 3,
    pack_bytes: 4096,
    pack_objects: 100,
    object_bytes: 4096,
    inflated_bytes: 16384,
};

type Arrange = Box<dyn Fn(&Path, &Good)>;

fn row(name: &'static str, expected: ExchangeRefusal, arrange: Arrange) -> Row {
    Row {
        name,
        expected,
        arrange,
    }
}

struct Row {
    name: &'static str,
    expected: ExchangeRefusal,
    arrange: Arrange,
}

fn refs_row(name: &'static str, expected: ExchangeRefusal, text: String) -> Row {
    row(
        name,
        expected,
        Box::new(move |directory, _| fs::write(directory.join("refs"), &text).unwrap()),
    )
}

fn pack_row(name: &'static str, expected: ExchangeRefusal, bytes: Vec<u8>) -> Row {
    row(
        name,
        expected,
        Box::new(move |directory, _| fs::write(directory.join("pack"), &bytes).unwrap()),
    )
}

/// Replaces `file` by `make`'s product, after keeping the good file at `real`.
fn replace_file(name: &'static str, expected: ExchangeRefusal, file: &'static str) -> [Row; 3] {
    [
        row(
            name,
            expected,
            Box::new(move |directory, _| {
                let target = directory.join(file);
                let real = directory.join(format!("{file}.real"));
                fs::rename(&target, &real).unwrap();
                symlink(&real, &target).unwrap();
            }),
        ),
        row(
            "a FIFO",
            expected,
            Box::new(move |directory, _| {
                let target = directory.join(file);
                fs::remove_file(&target).unwrap();
                mkfifo(&target);
            }),
        ),
        row(
            "a folder",
            expected,
            Box::new(move |directory, _| {
                let target = directory.join(file);
                fs::remove_file(&target).unwrap();
                fs::create_dir(&target).unwrap();
            }),
        ),
    ]
}

/// A pack of one whole blob of each of `sizes`, each different.
fn blobs_pack(sizes: &[usize]) -> Vec<u8> {
    let (_directory, worker) = repository();
    let blobs: Vec<Oid> = sizes
        .iter()
        .enumerate()
        .map(|(index, size)| {
            let mut content = vec![b'a'; *size];
            content[0] = b'0' + index as u8;
            worker.blob(&content).unwrap()
        })
        .collect();
    pack_objects(&worker, &blobs)
}

fn refusal_rows() -> Vec<(String, Row)> {
    use ExchangeRefusal as R;
    let mut rows: Vec<(String, Row)> = Vec::new();
    let mut add = |prefix: &str, row: Row| rows.push((prefix.to_owned(), row));

    for row in replace_file("a symbolic link", R::NotRegular, "refs") {
        add("refs", row);
    }
    for row in replace_file("a symbolic link", R::NotRegular, "pack") {
        add("pack", row);
    }
    add(
        "refs",
        row(
            "missing",
            R::Missing,
            Box::new(|directory, _| fs::remove_file(directory.join("refs")).unwrap()),
        ),
    );
    add(
        "pack",
        row(
            "missing",
            R::Missing,
            Box::new(|directory, _| fs::remove_file(directory.join("pack")).unwrap()),
        ),
    );

    // Sizes and line counts: 256 bytes, 3 lines, 4096 bytes, 100 objects.
    add(
        "refs",
        refs_row("a byte over the size bound", R::TooLarge, "a".repeat(257)),
    );
    add(
        "refs",
        refs_row(
            "a line over the line bound",
            R::TooLarge,
            refs_text(&[
                (ONES, "refs/heads/a"),
                (ONES, "refs/heads/b"),
                (ONES, "refs/heads/c"),
                (ONES, "refs/heads/d"),
            ]),
        ),
    );
    let mut long = header(2, 1);
    long.resize(4097, 0);
    add(
        "pack",
        pack_row("a byte over the size bound", R::TooLarge, long),
    );
    add(
        "pack",
        pack_row("101 objects", R::TooManyObjects, header(2, 101)),
    );

    // Lines that are not `<id> <name>`.
    let malformed = [
        ("a short ID", format!("{} refs/heads/a\n", &ONES[..39])),
        (
            "an upper-case ID",
            format!("{} refs/heads/a\n", "A".repeat(40)),
        ),
        ("two spaces", format!("{ONES}  refs/heads/a\n")),
        ("no name", format!("{ONES}\n")),
        ("no space", format!("{ONES}refs/heads/a\n")),
        ("a blank line", format!("{ONES} refs/heads/a\n\n")),
        ("a carriage return", format!("{ONES} refs/heads/a\r\n")),
        (
            "a remote-tracking name",
            format!("{ONES} refs/remotes/origin/a\n"),
        ),
        ("a tag", format!("{ONES} refs/tags/a\n")),
        ("no branch name", format!("{ONES} refs/heads/\n")),
        ("an invalid name", format!("{ONES} refs/heads/a..b\n")),
        ("a name with a space", format!("{ONES} refs/heads/a b\n")),
        (
            "a name twice",
            refs_text(&[(ONES, "refs/heads/a"), (ONES, "refs/heads/a")]),
        ),
        (
            "a name and a folder of it, the folder first",
            refs_text(&[(ONES, "refs/heads/a"), (ONES, "refs/heads/a/b")]),
        ),
        (
            "a name and a folder of it, the folder last",
            refs_text(&[(ONES, "refs/heads/a/b"), (ONES, "refs/heads/a")]),
        ),
    ];
    for (name, text) in malformed {
        add("refs", refs_row(name, R::RefsMalformed, text));
    }
    add(
        "refs",
        row(
            "not UTF-8",
            R::RefsMalformed,
            Box::new(|directory, _| {
                let mut bytes = format!("{ONES} refs/heads/").into_bytes();
                bytes.extend([0xff, 0xfe, b'\n']);
                fs::write(directory.join("refs"), bytes).unwrap();
            }),
        ),
    );

    // Packs.
    let mut wrong_magic = header(2, 1);
    wrong_magic[..4].copy_from_slice(b"JUNK");
    add("pack", pack_row("not PACK", R::PackMalformed, wrong_magic));
    add(
        "pack",
        pack_row("version 3", R::PackMalformed, header(3, 1)),
    );
    add(
        "pack",
        pack_row(
            "eleven bytes",
            R::PackMalformed,
            header(2, 1)[..11].to_vec(),
        ),
    );
    add("pack", pack_row("empty", R::PackMalformed, Vec::new()));
    let mut garbage = header(2, 1);
    garbage.extend([0xff; 64]);
    add("pack", pack_row("a corrupt body", R::PackDelta, garbage));

    // What the scan refuses before libgit2 sees the pack: 4096 bytes an
    // object and 16384 in all.
    let mut delta = header(2, 1);
    delta.push(0x74);
    delta.extend([0; 40]);
    add("pack", pack_row("a delta", R::PackDelta, delta));
    add(
        "pack",
        pack_row(
            "an object over its bound",
            R::ObjectTooLarge,
            blobs_pack(&[4097]),
        ),
    );
    add(
        "pack",
        pack_row(
            "objects over their total",
            R::InflatedTooLarge,
            blobs_pack(&[4000; 5]),
        ),
    );
    add(
        "pack",
        row(
            "a flipped checksum byte",
            R::PackRefused,
            Box::new(|directory, good| {
                let mut bytes = good.pack.clone();
                *bytes.last_mut().unwrap() ^= 1;
                fs::write(directory.join("pack"), bytes).unwrap();
            }),
        ),
    );
    add(
        "pack",
        row(
            "a truncated pack",
            R::PackMalformed,
            Box::new(|directory, good| {
                let bytes = &good.pack[..good.pack.len() - 30];
                fs::write(directory.join("pack"), bytes).unwrap();
            }),
        ),
    );
    rows
}

#[test]
fn the_reading_refuses() {
    let mut failures = Vec::new();
    for (file, row) in refusal_rows() {
        let good = good();
        let directory = TempDir::new().unwrap();
        let folders = folders_in(directory.path());
        fs::write(folders.output.join("refs"), &good.refs).unwrap();
        fs::write(folders.output.join("pack"), &good.pack).unwrap();
        (row.arrange)(&folders.output, &good);

        let (_clone_directory, clone) = repository();
        let outcome = read_returned(&folders, BOUNDS)
            .and_then(|returned| index_returned(&clone, &returned, 1).map(|_| ()));
        if !matches!(&outcome, Err(ExchangeFailure::Refused(found)) if *found == row.expected) {
            failures.push(format!(
                "{file}: {}: expected Refused({:?}), got {outcome:?}",
                row.name, row.expected
            ));
        }
    }

    // What the bounds allow is read: the size and line limits themselves, and
    // a list with no final newline or no line at all.
    let allowed = [
        (
            "three lines",
            refs_text(&[
                (ONES, "refs/heads/a"),
                (ONES, "refs/heads/b"),
                (ONES, "refs/heads/c/d"),
            ]),
        ),
        ("no final newline", format!("{ONES} refs/heads/a")),
        ("no lines", String::new()),
        (
            "the size bound",
            format!("{ONES} refs/heads/{}", "a".repeat(256 - 52)),
        ),
    ];
    for (name, text) in allowed {
        let good = good();
        let directory = TempDir::new().unwrap();
        let folders = folders_in(directory.path());
        fs::write(folders.output.join("refs"), &text).unwrap();
        fs::write(folders.output.join("pack"), &good.pack).unwrap();
        match read_returned(&folders, BOUNDS) {
            Ok(returned) if returned.refs.len() == text.lines().count() => {}
            other => failures.push(format!("allowed {name}: got {other:?}")),
        }
    }

    // The header that was checked is the header that is indexed: a file
    // rewritten in place after the check, with a valid pack that counts more
    // objects than the bound, is not indexed as that pack.
    let bound = ExchangeBounds {
        pack_objects: 3,
        pack_bytes: 1 << 20,
        ..BOUNDS
    };
    let (_worker_directory, worker) = repository();
    let (_clone_directory, clone) = repository();
    let base = commit(&worker, &[], "base");
    index_into(&clone, &pack_of(&worker, &[base], &[]));
    // A commit, its tree and a blob of bytes that do not compress: three
    // objects and a long file.
    let mut noise = Vec::new();
    let mut state = 1_u32;
    for _ in 0..4096 {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        noise.push((state >> 24) as u8);
    }
    let long = {
        let blob = worker.blob(&noise).unwrap();
        let mut tree = worker.treebuilder(None).unwrap();
        tree.insert("f", blob, 0o100644).unwrap();
        let tree = worker.find_tree(tree.write().unwrap()).unwrap();
        let signature = Signature::new("Tess", "tess@example.com", &Time::new(1_000, 0)).unwrap();
        worker
            .commit(None, &signature, &signature, "long", &tree, &[])
            .unwrap()
    };
    // Six small objects: two commits, each with a tree and a blob.
    let first = commit(&worker, &[], "one");
    let many = commit(&worker, &[first], "two");
    let long_pack = pack_of(&worker, &[long], &[]);
    let many_pack = pack_of(&worker, &[many], &[]);
    let counted = u32::from_be_bytes(many_pack[8..12].try_into().unwrap());
    if counted <= bound.pack_objects || many_pack.len() >= long_pack.len() {
        failures.push(format!(
            "rewrite fixture: {counted} objects, {} bytes against {}",
            many_pack.len(),
            long_pack.len()
        ));
    }
    let directory = TempDir::new().unwrap();
    let folders = folders_in(directory.path());
    fs::write(
        folders.output.join("refs"),
        refs_text(&[(&base.to_string(), "refs/heads/main")]),
    )
    .unwrap();
    fs::write(folders.output.join("pack"), &long_pack).unwrap();
    match read_returned(&folders, bound) {
        Err(error) => failures.push(format!("the long pack: {error:?}")),
        Ok(returned) => {
            // The same inode, shorter than it was measured.
            let mut file = fs::OpenOptions::new()
                .write(true)
                .truncate(true)
                .open(folders.output.join("pack"))
                .unwrap();
            file.write_all(&many_pack).unwrap();
            let outcome = index_returned(&clone, &returned, 1);
            if !matches!(
                outcome,
                Err(ExchangeFailure::Refused(ExchangeRefusal::PackRefused))
            ) {
                failures.push(format!("a rewritten pack: {outcome:?}"));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn missing_objects_refuse_and_refs_are_quarantined() {
    let (_worker_directory, worker) = repository();
    let base = commit(&worker, &[], "base");
    let work = commit(&worker, &[base], "work");

    // The dispatcher's clone holds the base; the worker returns the work with
    // the base hidden.
    let (_directory, clone) = repository();
    index_into(&clone, &pack_of(&worker, &[base], &[]));
    let directory = TempDir::new().unwrap();
    let folders = folders_in(directory.path());
    let list = refs_text(&[
        (&work.to_string(), "refs/heads/work"),
        (&base.to_string(), "refs/heads/main"),
    ]);
    let runs = |run: i64| format!("refs/manyhands-factory/runs/{run}/");
    let held = |clone: &Repository, prefix: &str| -> Vec<String> {
        clone
            .references()
            .unwrap()
            .map(|reference| reference.unwrap().name().unwrap().to_owned())
            .filter(|name| name.starts_with(prefix))
            .collect()
    };

    // A listed ref whose object is not in the pack: refused, nothing written.
    fs::write(folders.output.join("refs"), &list).unwrap();
    fs::write(folders.output.join("pack"), pack_of(&worker, &[base], &[])).unwrap();
    let returned = read_returned(&folders, BOUNDS).unwrap();
    assert!(matches!(
        index_returned(&clone, &returned, 7),
        Err(ExchangeFailure::Refused(ExchangeRefusal::ObjectMissing))
    ));
    assert!(held(&clone, "refs/manyhands-factory/").is_empty());

    // A good return writes each ref under the run and gives the list back.
    fs::write(
        folders.output.join("pack"),
        pack_of(&worker, &[work], &[base]),
    )
    .unwrap();
    let returned = read_returned(&folders, BOUNDS).unwrap();
    let expected = vec![
        ("refs/heads/work".to_owned(), work),
        ("refs/heads/main".to_owned(), base),
    ];
    assert_eq!(index_returned(&clone, &returned, 7).unwrap(), expected);
    let target = |clone: &Repository, name: &str| clone.refname_to_id(name).unwrap();
    assert_eq!(
        held(&clone, &runs(7)),
        vec![
            format!("{}refs/heads/main", runs(7)),
            format!("{}refs/heads/work", runs(7)),
        ]
    );
    assert_eq!(target(&clone, &format!("{}refs/heads/work", runs(7))), work);

    // Reading the same files again writes the same refs.
    let again = read_returned(&folders, BOUNDS).unwrap();
    assert_eq!(index_returned(&clone, &again, 7).unwrap(), expected);
    assert_eq!(held(&clone, &runs(7)).len(), 2);
    assert_eq!(target(&clone, &format!("{}refs/heads/work", runs(7))), work);

    // Deleting the run's refs leaves another run's.
    index_returned(&clone, &again, 70).unwrap();
    delete_run_refs(&clone, 7).unwrap();
    assert!(held(&clone, &runs(7)).is_empty());
    assert_eq!(held(&clone, &runs(70)).len(), 2);

    // A stale lock on a quarantine ref is the dispatcher's own trouble, not
    // the worker's: a local failure, not a refusal. Once the lock is gone the
    // same return indexes.
    let lock = clone
        .path()
        .join(format!("{}refs/heads/work.lock", runs(9)));
    fs::create_dir_all(lock.parent().unwrap()).unwrap();
    fs::write(&lock, b"").unwrap();
    let outcome = index_returned(&clone, &again, 9);
    assert!(
        matches!(outcome, Err(ExchangeFailure::Local(_))),
        "a stale lock: {outcome:?}"
    );
    fs::remove_file(&lock).unwrap();
    assert_eq!(index_returned(&clone, &again, 9).unwrap(), expected);
}

#[test]
fn the_folders() {
    let folders_of = |factory: &Path| {
        let exchange = factory.join("exchange/worker one");
        WorkerFolders {
            input: exchange.join("in"),
            output: exchange.join("out"),
            work: factory.join("workers/worker one"),
        }
    };
    let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;

    // Made with mode 0700, whatever the umask.
    let factory = TempDir::new().unwrap();
    let folders = prepare_folders(factory.path(), "worker one").unwrap();
    assert_eq!(folders, folders_of(factory.path()));
    for path in [
        factory.path().join("exchange"),
        factory.path().join("workers"),
        factory.path().join("exchange/worker one"),
        folders.input.clone(),
        folders.output.clone(),
        folders.work.clone(),
    ] {
        assert!(path.is_dir(), "{path:?}");
        assert_eq!(mode(&path), 0o700, "{path:?}");
    }

    // `in` and `out` are emptied each time, whatever they hold; the work
    // folder is not.
    fs::write(folders.input.join("pack"), b"old").unwrap();
    fs::create_dir_all(folders.output.join("nested/deeper")).unwrap();
    fs::write(folders.output.join("nested/deeper/file"), b"old").unwrap();
    symlink("/nonexistent", folders.output.join("link")).unwrap();
    fs::write(folders.work.join("kept"), b"kept").unwrap();
    let again = prepare_folders(factory.path(), "worker one").unwrap();
    assert_eq!(again, folders);
    assert_eq!(fs::read_dir(&folders.input).unwrap().count(), 0);
    assert_eq!(fs::read_dir(&folders.output).unwrap().count(), 0);
    assert!(folders.work.join("kept").exists());

    // A link, a file, or a folder others can reach is refused at each level.
    let levels = [
        "exchange",
        "workers",
        "exchange/worker one",
        "exchange/worker one/in",
        "exchange/worker one/out",
        "workers/worker one",
    ];
    let mut failures = Vec::new();
    for level in levels {
        for case in ["link", "file", "group", "others"] {
            let factory = TempDir::new().unwrap();
            prepare_folders(factory.path(), "worker one").unwrap();
            let path = factory.path().join(level);
            let elsewhere = factory.path().join("elsewhere");
            fs::create_dir(&elsewhere).unwrap();
            fs::set_permissions(&elsewhere, fs::Permissions::from_mode(0o700)).unwrap();
            match case {
                "link" => {
                    fs::remove_dir_all(&path).unwrap();
                    symlink(&elsewhere, &path).unwrap();
                }
                "file" => {
                    fs::remove_dir_all(&path).unwrap();
                    fs::write(&path, b"").unwrap();
                }
                "group" => fs::set_permissions(&path, fs::Permissions::from_mode(0o750)).unwrap(),
                _ => fs::set_permissions(&path, fs::Permissions::from_mode(0o705)).unwrap(),
            }
            let outcome = prepare_folders(factory.path(), "worker one");
            let right = match (case, &outcome) {
                ("link", Err(ExchangeError::Link(found))) => *found == path,
                ("file", Err(ExchangeError::NotDirectory(found))) => *found == path,
                ("group" | "others", Err(ExchangeError::NotPrivate(found))) => *found == path,
                _ => false,
            };
            if !right {
                failures.push(format!("{level}, {case}: {outcome:?}"));
            }
        }
    }

    // A name that is not one worker's.
    let factory = TempDir::new().unwrap();
    for name in ["", "../x", "a/b", ".."] {
        if !matches!(
            prepare_folders(factory.path(), name),
            Err(ExchangeError::InvalidWorker)
        ) {
            failures.push(format!("worker name {name:?}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
