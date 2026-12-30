//! The returned pack (K-9): the objects a worker returns, the pack that holds
//! them whole, and the scan of every entry.
//!
//! Each table runs every row and reports each failing row together. Bounds
//! are small injected values; the larger objects are a few megabytes at most.

use std::collections::BTreeSet;
use std::io::{Cursor, Write};

use flate2::{Compression, write::ZlibEncoder};
use git2::{IndexEntry, IndexTime, ObjectType, Oid, Repository, Signature, Time};
use sha1::{Digest, Sha1};
use tempfile::TempDir;

use super::pack::{PackError, WorkerFault, objects_to_return, scan_pack, write_pack};
use super::{ExchangeBounds, ExchangeRefusal};

/// A file of a test tree.
enum Entry<'a> {
    File(&'a str),
    /// A gitlink naming a commit that is not in the repository.
    Gitlink,
}

fn repository() -> (TempDir, Repository) {
    let directory = TempDir::new().unwrap();
    let repository = Repository::init(directory.path()).unwrap();
    (directory, repository)
}

/// A commit of `parents` holding `files`, with a fixed author and time.
fn commit(repository: &Repository, parents: &[Oid], files: &[(&str, Entry)]) -> Oid {
    // The repository's own index, emptied and never written.
    let mut index = repository.index().unwrap();
    index.clear().unwrap();
    for (path, entry) in files {
        let (mode, id, content): (u32, Oid, Option<&[u8]>) = match entry {
            Entry::File(content) => (0o100_644, Oid::zero(), Some(content.as_bytes())),
            Entry::Gitlink => (
                0o160_000,
                Oid::from_str("2222222222222222222222222222222222222222").unwrap(),
                None,
            ),
        };
        let entry = IndexEntry {
            ctime: IndexTime::new(0, 0),
            mtime: IndexTime::new(0, 0),
            dev: 0,
            ino: 0,
            mode,
            uid: 0,
            gid: 0,
            file_size: 0,
            id,
            flags: 0,
            flags_extended: 0,
            path: path.as_bytes().to_vec(),
        };
        match content {
            Some(content) => index.add_frombuffer(&entry, content).unwrap(),
            None => index.add(&entry).unwrap(),
        }
    }
    let tree = repository.find_tree(index.write_tree().unwrap()).unwrap();
    let signature = Signature::new("Tess", "tess@example.com", &Time::new(1_000, 0)).unwrap();
    let parents: Vec<_> = parents
        .iter()
        .map(|oid| repository.find_commit(*oid).unwrap())
        .collect();
    let parents: Vec<_> = parents.iter().collect();
    repository
        .commit(None, &signature, &signature, "work", &tree, &parents)
        .unwrap()
}

fn tree_of(repository: &Repository, commit: Oid) -> Oid {
    repository.find_commit(commit).unwrap().tree_id()
}

fn blob_of(repository: &Repository, commit: Oid, path: &str) -> Oid {
    repository
        .find_commit(commit)
        .unwrap()
        .tree()
        .unwrap()
        .get_path(std::path::Path::new(path))
        .unwrap()
        .id()
}

fn name(branch: &str) -> Vec<u8> {
    format!("refs/heads/{branch}").into_bytes()
}

fn set(oids: &[Oid]) -> BTreeSet<Oid> {
    oids.iter().copied().collect()
}

fn bounds() -> ExchangeBounds {
    ExchangeBounds::default()
}

/// A path of `depth` folders and a file.
fn deep_path(depth: usize) -> String {
    let mut path = "d/".repeat(depth);
    path.push('f');
    path
}

#[test]
fn returned_objects() {
    let (_directory, repo) = repository();
    let mut failures = Vec::new();
    fn check<T: std::fmt::Debug + PartialEq>(
        failures: &mut Vec<String>,
        row: &str,
        found: Result<T, WorkerFault>,
        expected: Result<T, WorkerFault>,
    ) {
        if found != expected {
            failures.push(format!("{row}: expected {expected:?}, got {found:?}"));
        }
    }
    // Each object once, as a set.
    let distinct = |found: Result<Vec<Oid>, WorkerFault>| {
        found.map(|oids| {
            let distinct = set(&oids);
            assert_eq!(distinct.len(), oids.len(), "an object twice");
            distinct
        })
    };

    // The given commit: a file, a folder with a file and a folder in it, and a
    // gitlink.
    let given = commit(
        &repo,
        &[],
        &[
            ("a", Entry::File("a")),
            ("dir/b", Entry::File("b")),
            ("dir/sub/c", Entry::File("c")),
            ("mod", Entry::Gitlink),
        ],
    );
    // The given commit's files, with `extra` added or replacing its path.
    let with = |extra: (&'static str, Entry<'static>)| {
        let mut files: Vec<(&'static str, Entry<'static>)> = vec![
            ("a", Entry::File("a")),
            ("dir/b", Entry::File("b")),
            ("dir/sub/c", Entry::File("c")),
            ("mod", Entry::Gitlink),
        ];
        files.retain(|(path, _)| *path != extra.0);
        files.push(extra);
        files
    };

    // A new file: the commit, its root tree and the blob. The folder is the
    // given one, so it is skipped whole, and the gitlink is not asked for.
    let added = commit(&repo, &[given], &with(("new", Entry::File("new"))));
    check(
        &mut failures,
        "a new file",
        distinct(objects_to_return(
            &repo,
            &[(name("w"), added)],
            &[given],
            &bounds(),
        )),
        Ok(set(&[
            added,
            tree_of(&repo, added),
            blob_of(&repo, added, "new"),
        ])),
    );

    // A changed file in a nested folder: the trees on its path, the blob, and
    // not the sibling blob `dir/b` the given tree holds.
    let changed = commit(&repo, &[given], &with(("dir/sub/c", Entry::File("c2"))));
    let dir = repo
        .find_tree(tree_of(&repo, changed))
        .unwrap()
        .get_name("dir")
        .unwrap()
        .id();
    let sub = repo.find_tree(dir).unwrap().get_name("sub").unwrap().id();
    check(
        &mut failures,
        "a skipped subtree",
        distinct(objects_to_return(
            &repo,
            &[(name("w"), changed)],
            &[given],
            &bounds(),
        )),
        Ok(set(&[
            changed,
            tree_of(&repo, changed),
            dir,
            sub,
            blob_of(&repo, changed, "dir/sub/c"),
        ])),
    );

    // A tip that is the given commit adds nothing beside a new one.
    check(
        &mut failures,
        "the given commit itself",
        distinct(objects_to_return(
            &repo,
            &[(name("main"), given), (name("w"), added)],
            &[given],
            &bounds(),
        )),
        Ok(set(&[
            added,
            tree_of(&repo, added),
            blob_of(&repo, added, "new"),
        ])),
    );

    // A blob the given tree does not hold, though an older commit did, is
    // sent again (R-9).
    let old = commit(
        &repo,
        &[],
        &[("keep", Entry::File("k")), ("q", Entry::File("restored"))],
    );
    let latest = commit(&repo, &[old], &[("keep", Entry::File("k"))]);
    let restored = commit(
        &repo,
        &[latest],
        &[("keep", Entry::File("k")), ("q", Entry::File("restored"))],
    );
    check(
        &mut failures,
        "a restored blob",
        distinct(objects_to_return(
            &repo,
            &[(name("w"), restored)],
            &[latest],
            &bounds(),
        )),
        Ok(set(&[
            restored,
            tree_of(&repo, restored),
            blob_of(&repo, restored, "q"),
        ])),
    );

    // Two branches: one set, each object once, though the second reaches the
    // first.
    let second = commit(&repo, &[added], &with(("second", Entry::File("second"))));
    check(
        &mut failures,
        "a second branch",
        distinct(objects_to_return(
            &repo,
            &[(name("w"), added), (name("x"), second)],
            &[given],
            &bounds(),
        )),
        Ok(set(&[
            added,
            tree_of(&repo, added),
            blob_of(&repo, added, "new"),
            second,
            tree_of(&repo, second),
            blob_of(&repo, second, "second"),
        ])),
    );

    // A branch at a blob returns that blob, though the given tree holds it.
    let held = blob_of(&repo, given, "a");
    check(
        &mut failures,
        "a branch at a blob",
        distinct(objects_to_return(
            &repo,
            &[(name("blob"), held)],
            &[given],
            &bounds(),
        )),
        Ok(set(&[held])),
    );

    // A tree past the bound: 128 levels are walked, 129 are a fault.
    let level_128 = commit(&repo, &[], &[(&deep_path(127), Entry::File("x"))]);
    let level_129 = commit(&repo, &[], &[(&deep_path(128), Entry::File("x"))]);
    // The commit, 128 trees and the blob.
    match objects_to_return(&repo, &[(name("w"), level_128)], &[], &bounds()) {
        Ok(oids) if oids.len() == 130 => {}
        other => failures.push(format!("a tree 128 deep: {other:?}")),
    }
    check(
        &mut failures,
        "a tree 129 deep",
        distinct(objects_to_return(
            &repo,
            &[(name("w"), level_129)],
            &[],
            &bounds(),
        )),
        Err(WorkerFault::TreeTooDeep),
    );
    check(
        &mut failures,
        "a given tree 129 deep",
        distinct(objects_to_return(
            &repo,
            &[(name("w"), added)],
            &[level_129],
            &bounds(),
        )),
        Err(WorkerFault::TreeTooDeep),
    );

    // A subtree shared at two depths: T127 is 127 trees tall and the root
    // holds it directly (depth 2, within the bound) and under a chain of 254
    // (depth 129 and more). Whichever the walk meets first, the tree is 255
    // deep. The walk goes in name order, so the two rows put the chain first
    // (the depth cap meets the deep copy) and last (only the stored height of
    // T127, met at depth 129, can refuse it).
    let mut chain = {
        let blob = repo.blob(b"x").unwrap();
        let mut builder = repo.treebuilder(None).unwrap();
        builder.insert("f", blob, 0o100_644).unwrap();
        builder.write().unwrap()
    };
    let mut shared = chain;
    for height in 2..=254 {
        let mut builder = repo.treebuilder(None).unwrap();
        builder.insert("d", chain, 0o040_000).unwrap();
        chain = builder.write().unwrap();
        if height == 127 {
            shared = chain;
        }
    }
    let signature = Signature::new("Tess", "tess@example.com", &Time::new(1_000, 0)).unwrap();
    for (label, chain_name, shared_name) in [
        ("a subtree shared at two depths, the chain first", "a", "z"),
        ("a subtree shared at two depths, the chain last", "z", "a"),
    ] {
        let mut builder = repo.treebuilder(None).unwrap();
        builder.insert(chain_name, chain, 0o040_000).unwrap();
        builder.insert(shared_name, shared, 0o040_000).unwrap();
        let root = builder.write().unwrap();
        let shared_deep = repo
            .commit(
                None,
                &signature,
                &signature,
                label,
                &repo.find_tree(root).unwrap(),
                &[],
            )
            .unwrap();
        check(
            &mut failures,
            label,
            distinct(objects_to_return(
                &repo,
                &[(name("w"), shared_deep)],
                &[],
                &bounds(),
            )),
            Err(WorkerFault::TreeTooDeep),
        );
    }

    // The bounds, on the new-file commit: three objects.
    let sizes: Vec<u64> = [added, tree_of(&repo, added), blob_of(&repo, added, "new")]
        .iter()
        .map(|oid| repo.odb().unwrap().read_header(*oid).unwrap().0 as u64)
        .collect();
    let total: u64 = sizes.iter().sum();
    let tight = |change: &dyn Fn(&mut ExchangeBounds)| {
        let mut bounds = bounds();
        change(&mut bounds);
        objects_to_return(&repo, &[(name("w"), added)], &[given], &bounds)
            .map(|oids| set(&oids).len())
    };
    check(
        &mut failures,
        "three objects",
        tight(&|b| b.pack_objects = 3),
        Ok(3),
    );
    check(
        &mut failures,
        "more objects than the bound",
        tight(&|b| b.pack_objects = 2),
        Err(WorkerFault::TooManyObjects),
    );
    let largest = *sizes.iter().max().unwrap();
    check(
        &mut failures,
        "the largest object",
        tight(&|b| b.object_bytes = largest),
        Ok(3),
    );
    check(
        &mut failures,
        "an object over its bound",
        tight(&|b| b.object_bytes = largest - 1),
        Err(WorkerFault::ObjectTooLarge),
    );
    // The height walk reads a tree after its header: a given tree over the
    // bound is refused, though nothing of it is returned.
    check(
        &mut failures,
        "a given tree over its bound",
        distinct(objects_to_return(&repo, &[], &[given], &{
            let mut bounds = bounds();
            bounds.object_bytes = 1;
            bounds
        })),
        Err(WorkerFault::ObjectTooLarge),
    );
    check(
        &mut failures,
        "the total",
        tight(&|b| b.inflated_bytes = total),
        Ok(3),
    );
    check(
        &mut failures,
        "a total over its bound",
        tight(&|b| b.inflated_bytes = total - 1),
        Err(WorkerFault::InflatedTooLarge),
    );

    // Names that are not valid ref names in UTF-8, and objects that cannot be
    // read.
    let missing = Oid::from_str("1111111111111111111111111111111111111111").unwrap();
    for (row, name, tip, expected) in [
        (
            "an invalid name",
            b"refs/heads/a..b".to_vec(),
            added,
            WorkerFault::BadName,
        ),
        (
            "a name that is not UTF-8",
            b"refs/heads/\xff".to_vec(),
            added,
            WorkerFault::BadName,
        ),
        (
            "a name with a NUL",
            b"refs/heads/a\0b".to_vec(),
            added,
            WorkerFault::BadName,
        ),
        (
            "a tip that is not there",
            self::name("w"),
            missing,
            WorkerFault::Unreadable,
        ),
    ] {
        check(
            &mut failures,
            row,
            distinct(objects_to_return(
                &repo,
                &[(name, tip)],
                &[given],
                &bounds(),
            )),
            Err(expected),
        );
    }
    check(
        &mut failures,
        "a given commit that is not there",
        distinct(objects_to_return(
            &repo,
            &[(name("w"), added)],
            &[missing],
            &bounds(),
        )),
        Err(WorkerFault::Unreadable),
    );

    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

// -- the scan ---------------------------------------------------------------

/// Deflates `data` as zlib does.
fn deflate(data: &[u8]) -> Vec<u8> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(data).unwrap();
    encoder.finish().unwrap()
}

/// An entry header: `kind` and `size` as a pack gives them.
fn entry_header(kind: u8, mut size: u64) -> Vec<u8> {
    let mut first = (kind << 4) | (size & 0x0f) as u8;
    size >>= 4;
    let mut bytes = Vec::new();
    while size > 0 {
        bytes.push(first | 0x80);
        first = (size & 0x7f) as u8;
        size >>= 7;
    }
    bytes.push(first);
    bytes
}

/// A whole entry of `kind` holding `data`, which declares `size`.
fn entry(kind: u8, size: u64, data: &[u8]) -> Vec<u8> {
    let mut bytes = entry_header(kind, size);
    bytes.extend(deflate(data));
    bytes
}

/// A pack that says `count` entries and holds `parts`, with its trailer.
fn pack<P: AsRef<[u8]>>(count: u32, parts: &[P]) -> Vec<u8> {
    let mut bytes = b"PACK".to_vec();
    bytes.extend(2_u32.to_be_bytes());
    bytes.extend(count.to_be_bytes());
    for part in parts {
        bytes.extend(part.as_ref());
    }
    let trailer = Sha1::digest(&bytes);
    bytes.extend(trailer.as_slice());
    bytes
}

/// What `scan_pack` says of `bytes`, read from byte 12.
fn scan(bytes: &[u8], bounds: &ExchangeBounds) -> Result<(), ExchangeRefusal> {
    // A pack too short for a header is scanned as a header of zeros.
    let mut header = [0_u8; 12];
    let kept = bytes.len().min(12);
    header[..kept].copy_from_slice(&bytes[..kept]);
    let body = bytes.get(12..).unwrap_or(&[]);
    scan_pack(&mut Cursor::new(body), bytes.len() as u64, &header, bounds)
}

/// Pseudo-random bytes, which do not compress.
fn noise(length: usize) -> Vec<u8> {
    let mut state = 7_u32;
    (0..length)
        .map(|_| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 24) as u8
        })
        .collect()
}

/// Whether libgit2 indexes `bytes` and then holds exactly `expected`.
fn indexed(bytes: &[u8], expected: &BTreeSet<Oid>) -> Result<(), String> {
    let (_directory, target) = repository();
    let odb = target.odb().unwrap();
    let mut writer = odb.packwriter().map_err(|error| error.to_string())?;
    writer.write_all(bytes).map_err(|error| error.to_string())?;
    writer.commit().map_err(|error| error.to_string())?;
    let mut held = BTreeSet::new();
    odb.foreach(|oid| {
        held.insert(*oid);
        true
    })
    .unwrap();
    if &held == expected {
        Ok(())
    } else {
        Err(format!("holds {held:?}"))
    }
}

/// A row of the scan's table: what it is, the pack, the bounds, the answer.
type ScanRow = (
    &'static str,
    Vec<u8>,
    ExchangeBounds,
    Result<(), ExchangeRefusal>,
);

#[test]
fn the_scan() {
    let mut failures = Vec::new();

    // What the writer writes passes the scan and is indexed: a commit, trees
    // and blobs of every size-header length, an empty blob, one that does
    // not compress and spans buffers, and one that compresses to nothing and
    // inflates over many output buffers.
    let (_directory, repo) = repository();
    let big = String::from_utf8(vec![b'x'; 3 * 1024 * 1024]).unwrap();
    let noisy = noise(300 * 1024);
    let noisy_text: String = noisy
        .iter()
        .map(|byte| char::from(b'a' + byte % 26))
        .collect();
    let work = commit(
        &repo,
        &[],
        &[
            ("empty", Entry::File("")),
            ("short", Entry::File("short")),
            ("fifteen/sixteen", Entry::File("0123456789abcdef")),
            ("noisy", Entry::File(&noisy_text)),
            ("big", Entry::File(&big)),
        ],
    );
    let objects = objects_to_return(&repo, &[(name("w"), work)], &[], &bounds()).unwrap();
    let mut written = Vec::new();
    write_pack(&repo, &objects, &mut written, u64::MAX).unwrap();
    if let Err(refusal) = scan(&written, &bounds()) {
        failures.push(format!("the writer's pack: scan said {refusal:?}"));
    }
    if let Err(problem) = indexed(&written, &set(&objects)) {
        failures.push(format!("the writer's pack: libgit2 {problem}"));
    }
    let empty = pack::<Vec<u8>>(0, &[]);
    if let Err(refusal) = scan(&empty, &bounds()) {
        failures.push(format!("a pack of nothing: scan said {refusal:?}"));
    }

    // The writer's limit: the whole pack fits exactly, a byte less is the
    // worker's fault, and so is a limit that the header and trailer alone pass.
    let mut limited = Vec::new();
    let length = written.len() as u64;
    match write_pack(&repo, &objects, &mut limited, length) {
        Ok(()) if limited == written && !written.is_empty() => {}
        other => failures.push(format!("the limit itself: {other:?}")),
    }
    for limit in [length.saturating_sub(1), 31, 5, 0] {
        let outcome = write_pack(&repo, &objects, &mut Vec::new(), limit);
        if !matches!(outcome, Err(PackError::Fault(WorkerFault::PackTooLarge))) {
            failures.push(format!("limit {limit}: {outcome:?}"));
        }
    }

    // Packs from libgit2 hold deltas: its builder deltifies two blobs that
    // differ by a line, and a scan of what it writes says so.
    let text: String = (0..200)
        .map(|line| format!("line {line} of the file\n"))
        .collect();
    let first = commit(&repo, &[], &[("f", Entry::File(&text))]);
    let changed = text.replace("line 100 ", "LINE 100 ");
    let second = commit(&repo, &[first], &[("f", Entry::File(&changed))]);
    let mut builder = repo.packbuilder().unwrap();
    let mut walk = repo.revwalk().unwrap();
    walk.push(second).unwrap();
    builder.insert_walk(&mut walk).unwrap();
    let mut buffer = git2::Buf::new();
    builder.write_buf(&mut buffer).unwrap();
    let libgit2s = buffer.to_vec();

    // Raw entries.
    let blob = |data: &[u8]| entry(3, data.len() as u64, data);
    let ref_delta = {
        let mut bytes = entry_header(7, 4);
        bytes.extend([0x11; 20]);
        bytes.extend(deflate(b"\x01\x01\x01a"));
        bytes
    };
    let ofs_delta = {
        let mut bytes = entry_header(6, 4);
        bytes.push(0x05);
        bytes.extend(deflate(b"\x01\x01\x01a"));
        bytes
    };
    let sixty = [b'a'; 60];
    let hundred = [b'b'; 100];
    let whole = blob(b"whole");
    let mut cut = blob(&noise(200));
    cut.truncate(cut.len() - 3);
    // A stream of 5 bytes where 6 are declared, and one of 20 where 10 are.
    let shorter = entry(3, 6, b"short");
    let longer = entry(3, 10, &[b'z'; 20]);
    let mut noise_in_stream = entry_header(3, 5);
    noise_in_stream.extend([0xff; 12]);
    let mut huge = vec![0xb0];
    huge.extend([0xff; 8]);
    huge.push(0x7f);
    huge.extend(deflate(b""));
    let mut long_header = vec![0xb0];
    long_header.extend([0x80; 10]);
    long_header.extend(deflate(b""));
    let mut extra = whole.clone();
    extra.extend([0, 0, 0]);

    let small = ExchangeBounds {
        object_bytes: 99,
        inflated_bytes: 100,
        ..bounds()
    };
    let rows: Vec<ScanRow> = {
        use ExchangeRefusal as R;
        vec![
            ("one whole entry", pack(1, &[&whole]), bounds(), Ok(())),
            (
                "libgit2's pack with a delta",
                libgit2s,
                bounds(),
                Err(R::PackDelta),
            ),
            (
                "a REF_DELTA",
                pack(1, &[&ref_delta]),
                bounds(),
                Err(R::PackDelta),
            ),
            (
                "a REF_DELTA after a whole entry",
                pack(2, &[&whole, &ref_delta]),
                bounds(),
                Err(R::PackDelta),
            ),
            (
                "an OFS_DELTA",
                pack(1, &[ofs_delta]),
                bounds(),
                Err(R::PackDelta),
            ),
            (
                "type 0",
                pack(1, &[entry(0, 5, b"short")]),
                bounds(),
                Err(R::PackMalformed),
            ),
            (
                "type 5",
                pack(1, &[entry(5, 5, b"short")]),
                bounds(),
                Err(R::PackMalformed),
            ),
            (
                "a size header of 11 bytes",
                pack(1, &[long_header]),
                bounds(),
                Err(R::PackMalformed),
            ),
            (
                "a size of 2^64 or more",
                pack(1, &[huge]),
                bounds(),
                Err(R::ObjectTooLarge),
            ),
            (
                "an object at its bound",
                pack(1, &[blob(&sixty)]),
                small,
                Ok(()),
            ),
            (
                "an object over its bound",
                pack(1, &[blob(&hundred)]),
                small,
                Err(R::ObjectTooLarge),
            ),
            (
                "a total at its bound",
                pack(2, &[blob(&sixty[..50]), blob(&sixty[..50])]),
                small,
                Ok(()),
            ),
            (
                "a total over its bound",
                pack(2, &[blob(&sixty), blob(&sixty)]),
                small,
                Err(R::InflatedTooLarge),
            ),
            (
                "a stream that stops short",
                pack(1, &[cut]),
                bounds(),
                Err(R::PackMalformed),
            ),
            (
                "a stream shorter than declared",
                pack(1, &[shorter]),
                bounds(),
                Err(R::PackMalformed),
            ),
            (
                "a stream longer than declared",
                pack(1, &[longer]),
                bounds(),
                Err(R::PackMalformed),
            ),
            (
                "a stream that is not zlib",
                pack(1, &[noise_in_stream]),
                bounds(),
                Err(R::PackMalformed),
            ),
            (
                "bytes after the entries",
                pack(1, &[extra]),
                bounds(),
                Err(R::PackMalformed),
            ),
            (
                "an entry more than counted",
                pack(1, &[&whole, &whole]),
                bounds(),
                Err(R::PackMalformed),
            ),
            (
                "an entry fewer than counted",
                pack(2, &[&whole]),
                bounds(),
                Err(R::PackMalformed),
            ),
            (
                "a pack of nothing counting one",
                pack::<Vec<u8>>(1, &[]),
                bounds(),
                Err(R::PackMalformed),
            ),
            (
                "a pack with no trailer",
                pack::<Vec<u8>>(0, &[])[..31].to_vec(),
                bounds(),
                Err(R::PackMalformed),
            ),
        ]
    };
    for (row, bytes, bounds, expected) in rows {
        let found = scan(&bytes, &bounds);
        if found != expected {
            failures.push(format!("{row}: expected {expected:?}, got {found:?}"));
        }
    }

    // A pack whose last entry is cut after the stream, in the checksum.
    let mut trailing = pack(1, &[blob(b"whole")]);
    trailing.truncate(trailing.len() - 1);
    if scan(&trailing, &bounds()) != Err(ExchangeRefusal::PackMalformed) {
        failures.push("a trailer of 19 bytes".to_owned());
    }
    // The checksum itself is libgit2's to check, not the scan's.
    let mut flipped = pack(1, &[blob(b"whole")]);
    *flipped.last_mut().unwrap() ^= 1;
    if scan(&flipped, &bounds()).is_err() {
        failures.push("a flipped checksum byte".to_owned());
    }

    // The object kinds are carried: the writer's pack gives libgit2 the same
    // types it read.
    let tag = repo
        .tag(
            "t",
            &repo.find_object(work, Some(ObjectType::Commit)).unwrap(),
            &Signature::new("Tess", "tess@example.com", &Time::new(1_000, 0)).unwrap(),
            "tagged",
            true,
        )
        .unwrap();
    let mut with_tag = Vec::new();
    write_pack(&repo, &[tag, work], &mut with_tag, u64::MAX).unwrap();
    if scan(&with_tag, &bounds()).is_err() || indexed(&with_tag, &set(&[tag, work])).is_err() {
        failures.push("a tag and a commit".to_owned());
    }

    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
