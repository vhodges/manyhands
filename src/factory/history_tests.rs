use std::{collections::BTreeSet, fmt::Debug};

use git2::{ObjectType, Oid};

use super::{
    history::{
        Bounds, HistoryProblem, Reader, Version, check_repository, lookup, merge_base, reachable,
        snapshot, status_of, ticket_front_matter,
    },
    history_fixture::{CommitSpec, REGULAR, World, item_id, ticket_path, ticket_text},
};

const EXECUTABLE: u32 = 0o100755;
const FOLDER: u32 = 0o040000;
const LINK: u32 = 0o120000;
const SUBMODULE: u32 = 0o160000;

/// A commit that is the child of each of `parents`, distinct by its message.
fn commit(world: &World, parents: &[Oid], message: &str) -> Oid {
    world.commit(&CommitSpec {
        parents,
        message: message.as_bytes(),
        ..CommitSpec::default()
    })
}

/// A chain of `length` commits, the root first.
fn chain(world: &World, length: usize) -> Vec<Oid> {
    let mut commits: Vec<Oid> = Vec::new();
    for number in 0..length {
        let parents: Vec<Oid> = commits.last().copied().into_iter().collect();
        commits.push(commit(world, &parents, &format!("commit {number}")));
    }
    commits
}

type Reached = Result<(Vec<Oid>, Vec<Oid>), HistoryProblem>;

/// A walk's answer with its lists in ID order, which the walk does not
/// promise.
fn sorted(reached: Reached) -> Reached {
    reached.map(|(mut commits, mut stops)| {
        commits.sort();
        stops.sort();
        (commits, stops)
    })
}

fn ids(oids: &[Oid]) -> Vec<Oid> {
    let mut oids = oids.to_vec();
    oids.sort();
    oids
}

fn expect<T: PartialEq + Debug>(wrong: &mut Vec<String>, label: &str, actual: T, expected: T) {
    if actual != expected {
        wrong.push(format!("{label}: {actual:?}, expected {expected:?}"));
    }
}

/// What the repository checks refuse: a file or a ref that changes what the
/// history reads as, each looked for in the Git directory.
#[test]
fn the_repository_checks() {
    type Row = (&'static str, fn(&World), Result<(), HistoryProblem>);
    let rows: Vec<Row> = vec![
        ("a clean repository", |_| {}, Ok(())),
        (
            "a grafts file",
            |world| {
                // A line libgit2 can parse: the main commit, grafted to no
                // parents.
                let main = commit(world, &[], "main");
                world.plant("info/grafts", format!("{main}\n").as_bytes());
            },
            Err(HistoryProblem::Grafts),
        ),
        (
            "a shallow file with a commit",
            |world| world.plant("shallow", b"1111111111111111111111111111111111111111\n"),
            Err(HistoryProblem::Shallow),
        ),
        (
            "an empty shallow file",
            |world| world.plant("shallow", b""),
            Ok(()),
        ),
        (
            "a replace ref",
            |world| {
                let original = commit(world, &[], "original");
                let other = commit(world, &[], "other");
                world.set_ref(&format!("refs/replace/{original}"), other);
            },
            Err(HistoryProblem::ReplaceRefs),
        ),
        (
            "an alternates file",
            |world| world.plant("objects/info/alternates", b"/elsewhere/objects\n"),
            Err(HistoryProblem::Alternates),
        ),
        (
            "a commit-graph file",
            |world| world.plant("objects/info/commit-graph", b"CGPH"),
            Err(HistoryProblem::CommitGraph),
        ),
        (
            "a commit-graphs folder",
            |world| world.plant("objects/info/commit-graphs/commit-graph-chain", b""),
            Err(HistoryProblem::CommitGraph),
        ),
    ];
    let mut wrong = Vec::new();
    for (label, setup, expected) in rows {
        let world = World::new();
        let main = commit(&world, &[], "main");
        world.set_ref("refs/heads/main", main);
        setup(&world);
        expect(
            &mut wrong,
            label,
            check_repository(&world.reopen()),
            expected,
        );
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// What a walk over commits returns, stops at and refuses: the commits
/// reachable from the tips short of the stop set, the stops it reached, a
/// missing object or one of the wrong type named, a size bound read from the
/// header, and a limit on the commits read.
#[test]
fn reachable_and_missing_commits() {
    let mut wrong = Vec::new();
    let none = BTreeSet::new();

    {
        let world = World::new();
        let c = chain(&world, 4);
        let reader = Reader::new(&world.repository, Bounds::DEFAULT);
        let stop = BTreeSet::from([c[1]]);
        expect(
            &mut wrong,
            "a walk stops at the stop set",
            sorted(reachable(&reader, &[c[3]], &stop, None)),
            Ok((ids(&[c[2], c[3]]), vec![c[1]])),
        );
        expect(
            &mut wrong,
            "a tip in the stop set is a stop and nothing more",
            reachable(&reader, &[c[1]], &stop, None),
            Ok((vec![], vec![c[1]])),
        );
    }
    {
        let world = World::new();
        let root = commit(&world, &[], "root");
        let a = commit(&world, &[root], "a");
        let b = commit(&world, &[root], "b");
        let merge = commit(&world, &[a, b], "merge");
        let reader = Reader::new(&world.repository, Bounds::DEFAULT);
        let stop = BTreeSet::from([root]);
        expect(
            &mut wrong,
            "a commit reached twice counts once",
            sorted(reachable(&reader, &[merge], &stop, None)),
            Ok((ids(&[a, b, merge]), vec![root])),
        );
    }
    {
        let world = World::new();
        let c = chain(&world, 3);
        world.remove_object(c[1]);
        let repository = world.reopen();
        let reader = Reader::new(&repository, Bounds::DEFAULT);
        expect(
            &mut wrong,
            "a parent whose object is gone names itself",
            reachable(&reader, &[c[2]], &none, None),
            Err(HistoryProblem::MissingObject(c[1])),
        );
    }
    {
        let world = World::new();
        let blob = world.repository.blob(b"not a commit").unwrap();
        let reader = Reader::new(&world.repository, Bounds::DEFAULT);
        expect(
            &mut wrong,
            "a blob where a commit is expected",
            reachable(&reader, &[blob], &none, None),
            Err(HistoryProblem::WrongObjectType(blob)),
        );
    }
    {
        let world = World::new();
        let bounds = Bounds {
            commit_bytes: 300,
            ..Bounds::DEFAULT
        };
        let reader = Reader::new(&world.repository, bounds);
        // A commit of exactly the bound: the padding in its message.
        let bare = commit(&world, &[], "");
        let (bare_size, _) = reader.header(bare).unwrap();
        let padded = commit(&world, &[], &"x".repeat(300 - bare_size));
        expect(
            &mut wrong,
            "the size of the padded commit",
            reader.header(padded).unwrap().0,
            300,
        );
        expect(
            &mut wrong,
            "a commit at the size bound",
            reachable(&reader, &[padded], &none, None),
            Ok((vec![padded], vec![])),
        );
        // One byte over, and not a commit that parses: only the header can
        // have refused it.
        let over = world
            .repository
            .odb()
            .unwrap()
            .write(ObjectType::Commit, &[b'x'; 301])
            .unwrap();
        expect(
            &mut wrong,
            "a commit one byte over the size bound",
            reachable(&reader, &[over], &none, None),
            Err(HistoryProblem::TooLarge(Some(over))),
        );
    }
    {
        let world = World::new();
        let c = chain(&world, 11);
        let reader = Reader::new(&world.repository, Bounds::DEFAULT);
        expect(
            &mut wrong,
            "a chain of 11 past a limit of 10",
            reachable(&reader, &[c[10]], &none, Some(10)),
            Err(HistoryProblem::TooLarge(None)),
        );
    }
    {
        let world = World::new();
        let c = chain(&world, 12);
        world.remove_object(c[0]);
        let repository = world.reopen();
        let reader = Reader::new(&repository, Bounds::DEFAULT);
        expect(
            &mut wrong,
            "a chain of 12 past a limit of 10 stops before the missing oldest",
            reachable(&reader, &[c[11]], &none, Some(10)),
            Err(HistoryProblem::TooLarge(None)),
        );
    }
    {
        // More distinct parents than the limit, none of them readable: the
        // walk refuses on the count before it reads one.
        let world = World::new();
        let parents: Vec<Oid> = (0..11)
            .map(|number| commit(&world, &[], &format!("parent {number}")))
            .collect();
        let tip = commit(&world, &parents, "tip");
        for parent in &parents {
            world.remove_object(*parent);
        }
        let repository = world.reopen();
        let reader = Reader::new(&repository, Bounds::DEFAULT);
        expect(
            &mut wrong,
            "a commit listing 11 distinct missing parents past a limit of 10",
            reachable(&reader, &[tip], &none, Some(10)),
            Err(HistoryProblem::TooLarge(None)),
        );
    }
    {
        // A stop listed twice is reached once, and repeats do not count.
        let world = World::new();
        let root = commit(&world, &[], "root");
        let tip = commit(&world, &[root, root, root], "tip");
        let reader = Reader::new(&world.repository, Bounds::DEFAULT);
        let stop = BTreeSet::from([root]);
        expect(
            &mut wrong,
            "a stop named by three parents of a commit",
            reachable(&reader, &[tip], &stop, Some(1)),
            Ok((vec![tip], vec![root])),
        );
    }
    {
        let world = World::new();
        let c = chain(&world, 10);
        let reader = Reader::new(&world.repository, Bounds::DEFAULT);
        expect(
            &mut wrong,
            "a chain of 10 within a limit of 10",
            sorted(reachable(&reader, &[c[9]], &none, Some(10))),
            Ok((ids(&c), vec![])),
        );
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// A blob of `text`.
fn file(world: &World, text: &str) -> Oid {
    world.repository.blob(text.as_bytes()).unwrap()
}

/// A tree object that no parser reads: its header says tree, its content is
/// `size` bytes of `x`, so that only a refusal made from the header can
/// answer with a size.
fn unparseable_tree(world: &World, size: usize) -> Oid {
    world
        .repository
        .odb()
        .unwrap()
        .write(ObjectType::Tree, &vec![b'x'; size])
        .unwrap()
}

/// `levels` nested trees, the root first, each holding the next under `name`;
/// the last holds `bottom`'s entries as the folder `bottom`, or when `bottom`
/// is none a file `f`.
fn nested(world: &World, levels: usize, name: &[u8], bottom: Option<Oid>) -> Vec<Oid> {
    let mut inner = match bottom {
        Some(bottom) => bottom,
        None => world.raw_tree(&[(b"f", REGULAR, file(world, "leaf"))], true),
    };
    let mut trees = vec![inner];
    for _ in 1..levels {
        inner = world.raw_tree(&[(name, FOLDER, inner)], true);
        trees.push(inner);
    }
    trees.reverse();
    trees
}

/// One entry of a tree as its bytes are written, the mode as given text.
fn raw_entry(mode: &str, name: &[u8], oid: Oid) -> Vec<u8> {
    let mut bytes = format!("{mode} ").into_bytes();
    bytes.extend_from_slice(name);
    bytes.push(0);
    bytes.extend_from_slice(oid.as_bytes());
    bytes
}

type TreeRow = (
    String,
    Box<dyn Fn(&World) -> (Oid, Result<(), HistoryProblem>)>,
);

fn tree_row(
    label: impl Into<String>,
    setup: impl Fn(&World) -> (Oid, Result<(), HistoryProblem>) + 'static,
) -> TreeRow {
    (label.into(), Box::new(setup))
}

/// What `Reader::tree` refuses (K-2): a name, a mode, an order or a repeat
/// that Git does not write, an entry of the wrong type, an entry Git's file
/// systems read as `.git`, and an object that is gone. Each row writes the
/// tree it is about with `Odb::write`, which checks nothing, and reads it on
/// a handle that has not cached anything.
#[test]
fn trees_and_their_validation() {
    let mut rows: Vec<TreeRow> = Vec::new();

    // Names.
    for name in ["..", ".", "", "a/b", "a\\b", "/", "\\"] {
        rows.push(tree_row(format!("the name {name:?}"), move |world| {
            let tree = world.raw_tree(&[(name.as_bytes(), REGULAR, file(world, "x"))], false);
            (tree, Err(HistoryProblem::MalformedTree(tree)))
        }));
    }
    for name in [
        ".git",
        ".GIT.",
        ".Git ",
        ".g\u{200c}it",
        ".git::$INDEX_ALLOCATION",
        "GIT~1",
    ] {
        rows.push(tree_row(format!("the file {name:?}"), move |world| {
            let tree = world.raw_tree(&[(name.as_bytes(), REGULAR, file(world, "x"))], false);
            (tree, Err(HistoryProblem::GitDirectory(tree)))
        }));
    }
    rows.push(tree_row("the folder .git", |world| {
        let empty = world.raw_tree(&[], true);
        let tree = world.raw_tree(&[(b".git", FOLDER, empty)], true);
        (tree, Err(HistoryProblem::GitDirectory(tree)))
    }));
    for name in [
        ".gitignore",
        ".github",
        ".gitmodules",
        ".gitattributes",
        ".manyhands",
        "git",
    ] {
        rows.push(tree_row(
            format!("the name {name:?} passes"),
            move |world| {
                let tree = world.raw_tree(&[(name.as_bytes(), REGULAR, file(world, "x"))], false);
                (tree, Ok(()))
            },
        ));
    }

    // Modes.
    for mode in [0o100664, 0o170000] {
        rows.push(tree_row(format!("the raw mode {mode:o}"), move |world| {
            let tree = world.raw_tree(&[(b"a", mode, file(world, "x"))], false);
            (tree, Err(HistoryProblem::MalformedTree(tree)))
        }));
    }

    // A mode written as Git does not write it: libgit2 reads both as 100644,
    // C Git reads neither.
    for mode in ["+100644", "0100644"] {
        rows.push(tree_row(format!("the mode written {mode}"), move |world| {
            let blob = file(world, "x");
            let tree = world.write_tree_bytes(&raw_entry(mode, b"a", blob));
            (tree, Err(HistoryProblem::MalformedTree(tree)))
        }));
    }
    rows.push(tree_row("the folder mode written 040000", |world| {
        let empty = world.raw_tree(&[], true);
        let tree = world.write_tree_bytes(&raw_entry("040000", b"a", empty));
        (tree, Err(HistoryProblem::MalformedTree(tree)))
    }));
    rows.push(tree_row(
        "the canonical modes written as Git writes them",
        |world| {
            let blob = file(world, "x");
            let empty = world.raw_tree(&[], true);
            let mut bytes = raw_entry("100644", b"a", blob);
            bytes.extend(raw_entry("40000", b"b", empty));
            let tree = world.write_tree_bytes(&bytes);
            (tree, Ok(()))
        },
    ));

    // Order and repeats.
    rows.push(tree_row("entries out of order", |world| {
        let blob = file(world, "x");
        let tree = world.raw_tree(&[(b"b", REGULAR, blob), (b"a", REGULAR, blob)], false);
        (tree, Err(HistoryProblem::MalformedTree(tree)))
    }));
    rows.push(tree_row("a name twice", |world| {
        let blob = file(world, "x");
        let tree = world.raw_tree(&[(b"a", REGULAR, blob), (b"a", REGULAR, blob)], false);
        (tree, Err(HistoryProblem::MalformedTree(tree)))
    }));
    rows.push(tree_row(
        "a file and a folder of one name, with an entry between them",
        |world| {
            let blob = file(world, "x");
            let empty = world.raw_tree(&[], true);
            // In Git's order `x`, `x-y` and `x/` rise, and `x` is there twice.
            let tree = world.raw_tree(
                &[
                    (b"x", REGULAR, blob),
                    (b"x-y", REGULAR, blob),
                    (b"x", FOLDER, empty),
                ],
                true,
            );
            (tree, Err(HistoryProblem::MalformedTree(tree)))
        },
    ));
    rows.push(tree_row("a folder before a longer file name", |world| {
        let blob = file(world, "x");
        let empty = world.raw_tree(&[], true);
        // A folder `a` sorts as `a/`, after `a.b`.
        let tree = world.raw_tree(&[(b"a", FOLDER, empty), (b"a.b", REGULAR, blob)], false);
        (tree, Err(HistoryProblem::MalformedTree(tree)))
    }));
    rows.push(tree_row("a folder after a longer file name", |world| {
        let blob = file(world, "x");
        let empty = world.raw_tree(&[], true);
        let tree = world.raw_tree(&[(b"a", FOLDER, empty), (b"a.b", REGULAR, blob)], true);
        (tree, Ok(()))
    }));
    rows.push(tree_row("an empty tree", |world| {
        (world.raw_tree(&[], true), Ok(()))
    }));

    // Types.
    rows.push(tree_row("a folder entry naming a blob", |world| {
        let blob = file(world, "x");
        let tree = world.raw_tree(&[(b"a", FOLDER, blob)], true);
        (tree, Err(HistoryProblem::WrongObjectType(blob)))
    }));
    rows.push(tree_row("a file entry naming a tree", |world| {
        let empty = world.raw_tree(&[], true);
        let tree = world.raw_tree(&[(b"a", REGULAR, empty)], true);
        (tree, Err(HistoryProblem::WrongObjectType(empty)))
    }));
    rows.push(tree_row("a link naming a tree", |world| {
        let empty = world.raw_tree(&[], true);
        let tree = world.raw_tree(&[(b"a", LINK, empty)], true);
        (tree, Err(HistoryProblem::WrongObjectType(empty)))
    }));

    // Objects that are gone.
    rows.push(tree_row("a blob that was removed", |world| {
        let blob = file(world, "gone");
        let tree = world.raw_tree(&[(b"a", REGULAR, blob)], true);
        world.remove_object(blob);
        (tree, Err(HistoryProblem::MissingObject(blob)))
    }));
    rows.push(tree_row("a subtree that was removed", |world| {
        let sub = world.raw_tree(&[(b"f", REGULAR, file(world, "x"))], true);
        let tree = world.raw_tree(&[(b"sub", FOLDER, sub)], true);
        world.remove_object(sub);
        (tree, Err(HistoryProblem::MissingObject(sub)))
    }));

    // A tree Git writes: links and submodules are entries, and a submodule
    // names a commit outside the clone, which is not read.
    rows.push(tree_row(
        "a well-formed tree with a link and a submodule",
        |world| {
            let blob = file(world, "x");
            let empty = world.raw_tree(&[], true);
            let elsewhere = Oid::from_str("1111111111111111111111111111111111111111").unwrap();
            let tree = world.raw_tree(
                &[
                    (b"file", REGULAR, blob),
                    (b"run", EXECUTABLE, blob),
                    (b"link", LINK, blob),
                    (b"dir", FOLDER, empty),
                    (b"sub", SUBMODULE, elsewhere),
                ],
                true,
            );
            (tree, Ok(()))
        },
    ));

    let mut wrong = Vec::new();
    for (label, setup) in rows {
        let world = World::new();
        let (tree, expected) = setup(&world);
        let repository = world.reopen();
        let reader = Reader::new(&repository, Bounds::DEFAULT);
        expect(&mut wrong, &label, reader.tree(tree).map(|_| ()), expected);
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// What a row of the bounds does to its reader.
enum Step {
    /// `Reader::check_trees` from a root tree.
    Walk(Oid),
    /// `Reader::tree` on one tree.
    Read(Oid),
}

/// What a row expects.
enum Want {
    Is(Result<(), HistoryProblem>),
    /// A `TooLarge`, whichever tree it names.
    SomeTooLarge,
}

type BoundRow = (String, Box<dyn Fn(&World) -> (Bounds, Vec<Step>, Want)>);

fn bound_row(
    label: impl Into<String>,
    setup: impl Fn(&World) -> (Bounds, Vec<Step>, Want) + 'static,
) -> BoundRow {
    (label.into(), Box::new(setup))
}

fn too_large(oid: Oid) -> Want {
    Want::Is(Err(HistoryProblem::TooLarge(Some(oid))))
}

fn passes() -> Want {
    Want::Is(Ok(()))
}

/// The size of the object `oid`, as its header gives it.
fn size_of(world: &World, oid: Oid) -> usize {
    Reader::new(&world.repository, Bounds::DEFAULT)
        .header(oid)
        .unwrap()
        .0
}

/// `root = {a: X, b: V, c: C}` with `Y = {f}`, `X = {y: Y}`, `V = {x: X}` and
/// `C = {v: V}`: X is walked first, V holds it, and C holds V, so `c/v/x/y/f`
/// is 5 levels. Returns the root and C.
fn known_holder(world: &World) -> (Oid, Oid) {
    let y = world.raw_tree(&[(b"f", REGULAR, file(world, "leaf"))], true);
    let x = world.raw_tree(&[(b"y", FOLDER, y)], true);
    let v = world.raw_tree(&[(b"x", FOLDER, x)], true);
    let c = world.raw_tree(&[(b"v", FOLDER, v)], true);
    let root = world.raw_tree(
        &[(b"a", FOLDER, x), (b"b", FOLDER, v), (b"c", FOLDER, c)],
        true,
    );
    (root, c)
}

/// `root = {a: W, bbbbb: X}` with `X = {f}` and `W = {x: X}`: both are new
/// when the root lists them; X is walked under W (`a/x/f`, 5 bytes), and the
/// root's own route to it, `bbbbb/f`, is 7.
fn listed_before_known(world: &World) -> Oid {
    let x = world.raw_tree(&[(b"f", REGULAR, file(world, "leaf"))], true);
    let w = world.raw_tree(&[(b"x", FOLDER, x)], true);
    world.raw_tree(&[(b"a", FOLDER, w), (b"bbbbb", FOLDER, x)], true)
}

/// Each bound of a tree check at a small limit, with a row at the bound
/// passing and one past it refusing with `TooLarge` (design R-35), and the
/// hostile shapes of the adversarial rounds: a deep chain, a long name
/// chain ending in a wide tree, a tree reused at a greater depth, ten
/// commits with distinct wide trees, a 40-level tree of `{a: T, b: T}` that
/// holds a trillion paths and 41 trees. Where a row shows that a walk stops
/// before it reads, the tree it must not read is not a tree that parses.
#[test]
fn the_bounds() {
    use Step::{Read, Walk};

    let mut rows: Vec<BoundRow> = Vec::new();

    // One tree's size, from its header.
    rows.push(bound_row("a tree of exactly the size bound", |world| {
        let tree = world.wide_tree("s", 3);
        let bounds = Bounds {
            tree_bytes: size_of(world, tree),
            ..Bounds::DEFAULT
        };
        (bounds, vec![Walk(tree)], passes())
    }));
    rows.push(bound_row("a tree one byte over the size bound", |world| {
        let tree = world.wide_tree("s", 3);
        let bounds = Bounds {
            tree_bytes: size_of(world, tree) - 1,
            ..Bounds::DEFAULT
        };
        (bounds, vec![Walk(tree)], too_large(tree))
    }));
    rows.push(bound_row(
        "a tree object one byte over 16 MiB, which is not a tree that parses",
        |world| {
            let tree = unparseable_tree(world, 16 * 1024 * 1024 + 1);
            (Bounds::DEFAULT, vec![Walk(tree)], too_large(tree))
        },
    ));

    rows.push(bound_row(
        "a packed tree object one byte over 16 MiB, which is not a tree that parses",
        |world| {
            let tree = unparseable_tree(world, 16 * 1024 * 1024 + 1);
            world.pack(&[tree]);
            (Bounds::DEFAULT, vec![Walk(tree)], too_large(tree))
        },
    ));

    // Depth, in levels of trees, the root the first.
    rows.push(bound_row("4 levels within a depth of 4", |world| {
        let trees = nested(world, 4, b"d", None);
        let bounds = Bounds {
            depth: 4,
            ..Bounds::DEFAULT
        };
        (bounds, vec![Walk(trees[0])], passes())
    }));
    rows.push(bound_row("5 levels past a depth of 4", |world| {
        let trees = nested(world, 5, b"d", None);
        let bounds = Bounds {
            depth: 4,
            ..Bounds::DEFAULT
        };
        // The fourth tree holds the folder that would be the fifth level.
        (bounds, vec![Walk(trees[0])], too_large(trees[3]))
    }));
    rows.push(bound_row("128 levels within the default depth", |world| {
        let trees = nested(world, 128, b"d", None);
        (Bounds::DEFAULT, vec![Walk(trees[0])], passes())
    }));
    rows.push(bound_row("a 129-level chain", |world| {
        let trees = nested(world, 129, b"d", None);
        (Bounds::DEFAULT, vec![Walk(trees[0])], too_large(trees[127]))
    }));

    // A path's length: `aaaa/f` is 6 bytes.
    rows.push(bound_row(
        "a path of 6 bytes within a limit of 6",
        |world| {
            let trees = nested(world, 2, b"aaaa", None);
            let bounds = Bounds {
                path_bytes: 6,
                ..Bounds::DEFAULT
            };
            (bounds, vec![Walk(trees[0])], passes())
        },
    ));
    rows.push(bound_row("a path of 6 bytes past a limit of 5", |world| {
        let trees = nested(world, 2, b"aaaa", None);
        let bounds = Bounds {
            path_bytes: 5,
            ..Bounds::DEFAULT
        };
        // The inner tree holds the entry `f` whose path is too long.
        (bounds, vec![Walk(trees[0])], too_large(trees[1]))
    }));

    // A tree met again deeper than it was first walked. The root holds `a`
    // and `b`: X is the folder `a`, three levels (X, Y, Z) with the file at
    // `a/y/z/f`, 4 levels and 7 bytes; W holds X as `x`, so the same file is
    // `b/x/y/z/f`, 5 levels and 9 bytes. `a` comes first, so X is walked
    // first, at the shallower place.
    fn reused(world: &World) -> (Oid, Oid) {
        let z = world.raw_tree(&[(b"f", REGULAR, file(world, "leaf"))], true);
        let y = world.raw_tree(&[(b"z", FOLDER, z)], true);
        let x = world.raw_tree(&[(b"y", FOLDER, y)], true);
        let w = world.raw_tree(&[(b"x", FOLDER, x)], true);
        let root = world.raw_tree(&[(b"a", FOLDER, x), (b"b", FOLDER, w)], true);
        (root, w)
    }
    rows.push(bound_row(
        "a reused tree, 5 levels within a depth of 5",
        |world| {
            let (root, _) = reused(world);
            let bounds = Bounds {
                depth: 5,
                ..Bounds::DEFAULT
            };
            (bounds, vec![Walk(root)], passes())
        },
    ));
    rows.push(bound_row(
        "a reused tree, 5 levels past a depth of 4",
        |world| {
            let (root, w) = reused(world);
            let bounds = Bounds {
                depth: 4,
                ..Bounds::DEFAULT
            };
            (bounds, vec![Walk(root)], too_large(w))
        },
    ));
    rows.push(bound_row(
        "a reused tree, 9 bytes within a limit of 9",
        |world| {
            let (root, _) = reused(world);
            let bounds = Bounds {
                path_bytes: 9,
                ..Bounds::DEFAULT
            };
            (bounds, vec![Walk(root)], passes())
        },
    ));
    rows.push(bound_row(
        "a reused tree, 9 bytes past a limit of 8",
        |world| {
            let (root, w) = reused(world);
            let bounds = Bounds {
                path_bytes: 8,
                ..Bounds::DEFAULT
            };
            (bounds, vec![Walk(root)], too_large(w))
        },
    ));

    // A deep chain of long names that ends in a wide tree both of two chains
    // reuse: the path or the entries bound answers, at the default limits.
    rows.push(bound_row(
        "two chains of long names ending in one wide tree",
        |world| {
            let wide = world.wide_tree("w", 100);
            let a = nested(world, 20, &[b'a'; 255], Some(wide));
            let b = nested(world, 20, &[b'b'; 255], Some(wide));
            let root = world.raw_tree(&[(b"a", FOLDER, a[0]), (b"b", FOLDER, b[0])], true);
            (Bounds::DEFAULT, vec![Walk(root)], Want::SomeTooLarge)
        },
    ));

    // A subtree that is known only by a later route, or only after its
    // parent listed it, is judged on every route.
    rows.push(bound_row(
        "a known subtree makes its holder deep: depth 5 passes",
        |world| {
            let (root, _) = known_holder(world);
            let bounds = Bounds {
                depth: 5,
                ..Bounds::DEFAULT
            };
            (bounds, vec![Walk(root)], passes())
        },
    ));
    rows.push(bound_row(
        "a known subtree makes its holder deep: depth 4 refuses at C",
        |world| {
            let (root, c) = known_holder(world);
            let bounds = Bounds {
                depth: 4,
                ..Bounds::DEFAULT
            };
            (bounds, vec![Walk(root)], too_large(c))
        },
    ));
    rows.push(bound_row(
        "a child known only after its parent listed it: path 7 passes",
        |world| {
            let root = listed_before_known(world);
            let bounds = Bounds {
                path_bytes: 7,
                ..Bounds::DEFAULT
            };
            (bounds, vec![Walk(root)], passes())
        },
    ));
    rows.push(bound_row(
        "a child known only after its parent listed it: path 6 refuses at the root",
        |world| {
            let root = listed_before_known(world);
            let bounds = Bounds {
                path_bytes: 6,
                ..Bounds::DEFAULT
            };
            (bounds, vec![Walk(root)], too_large(root))
        },
    ));

    // Distinct trees. Three: a root and two subtrees.
    rows.push(bound_row(
        "three distinct trees within a limit of 3",
        |world| {
            let (a, b) = (world.wide_tree("a", 1), world.wide_tree("b", 1));
            let root = world.raw_tree(&[(b"a", FOLDER, a), (b"b", FOLDER, b)], true);
            let bounds = Bounds {
                distinct_trees: 3,
                ..Bounds::DEFAULT
            };
            (bounds, vec![Walk(root)], passes())
        },
    ));
    rows.push(bound_row(
        "a subtree named twice counts once (three trees, limit 3)",
        |world| {
            let (a, b) = (world.wide_tree("a", 1), world.wide_tree("b", 1));
            let root = world.raw_tree(
                &[(b"a", FOLDER, a), (b"b", FOLDER, a), (b"c", FOLDER, b)],
                true,
            );
            let bounds = Bounds {
                distinct_trees: 3,
                ..Bounds::DEFAULT
            };
            (bounds, vec![Walk(root)], passes())
        },
    ));
    rows.push(bound_row(
        "a root listing three distinct subtrees past a limit of 3, none of them read",
        |world| {
            let subtrees: Vec<Oid> = (1..=3).map(|size| unparseable_tree(world, size)).collect();
            let root = world.raw_tree(
                &[
                    (b"a", FOLDER, subtrees[0]),
                    (b"b", FOLDER, subtrees[1]),
                    (b"c", FOLDER, subtrees[2]),
                ],
                true,
            );
            let bounds = Bounds {
                distinct_trees: 3,
                ..Bounds::DEFAULT
            };
            (bounds, vec![Walk(root)], too_large(root))
        },
    ));
    rows.push(bound_row(
        "a subtree queued by two trees on the stack counts once (limit 3)",
        |world| {
            let x = world.raw_tree(&[(b"f", REGULAR, file(world, "leaf"))], true);
            let w = world.raw_tree(&[(b"x", FOLDER, x)], true);
            let root = world.raw_tree(&[(b"a", FOLDER, w), (b"b", FOLDER, x)], true);
            let bounds = Bounds {
                distinct_trees: 3,
                ..Bounds::DEFAULT
            };
            (bounds, vec![Walk(root)], passes())
        },
    ));
    rows.push(bound_row(
        "a chain of 3 trees within a limit of 3",
        |world| {
            let trees = nested(world, 3, b"d", None);
            let bounds = Bounds {
                distinct_trees: 3,
                ..Bounds::DEFAULT
            };
            (bounds, vec![Walk(trees[0])], passes())
        },
    ));
    rows.push(bound_row(
        "a chain whose fourth tree is not read past a limit of 3",
        |world| {
            let fourth = unparseable_tree(world, 5);
            // The root, two folders and the fourth tree: the third tree is
            // the last that parses, and it lists the fourth.
            let trees = nested(world, 4, b"d", Some(fourth));
            let bounds = Bounds {
                distinct_trees: 3,
                ..Bounds::DEFAULT
            };
            (bounds, vec![Walk(trees[0])], too_large(trees[2]))
        },
    ));
    rows.push(bound_row(
        "the same trees read twice count once (limit 3)",
        |world| {
            let trees: Vec<Oid> = (0..3)
                .map(|number| world.wide_tree(&format!("t{number}"), 1))
                .collect();
            let bounds = Bounds {
                distinct_trees: 3,
                ..Bounds::DEFAULT
            };
            let steps = trees
                .iter()
                .chain(trees.iter())
                .map(|oid| Read(*oid))
                .collect();
            (bounds, steps, passes())
        },
    ));
    rows.push(bound_row("a fourth tree read past a limit of 3", |world| {
        let trees: Vec<Oid> = (0..4)
            .map(|number| world.wide_tree(&format!("t{number}"), 1))
            .collect();
        let bounds = Bounds {
            distinct_trees: 3,
            ..Bounds::DEFAULT
        };
        let steps = vec![
            Read(trees[0]),
            Read(trees[1]),
            Read(trees[2]),
            Read(trees[0]),
            Read(trees[3]),
        ];
        (bounds, steps, too_large(trees[3]))
    }));

    // Tree entries in all.
    rows.push(bound_row(
        "two trees of 10 entries within a limit of 20",
        |world| {
            let (a, b) = (world.wide_tree("a", 10), world.wide_tree("b", 10));
            let bounds = Bounds {
                entries_in_all: 20,
                ..Bounds::DEFAULT
            };
            (bounds, vec![Walk(a), Walk(b)], passes())
        },
    ));
    rows.push(bound_row(
        "a third tree of 10 entries past a limit of 20",
        |world| {
            let trees: Vec<Oid> = (0..3)
                .map(|number| world.wide_tree(&format!("t{number}"), 10))
                .collect();
            let bounds = Bounds {
                entries_in_all: 20,
                ..Bounds::DEFAULT
            };
            let steps = trees.iter().map(|oid| Walk(*oid)).collect();
            (bounds, steps, too_large(trees[2]))
        },
    ));
    rows.push(bound_row(
        "ten commits with distinct wide root trees past a limit of 55",
        |world| {
            let trees: Vec<Oid> = (0..10)
                .map(|number| world.wide_tree(&format!("c{number}"), 10))
                .collect();
            for (number, tree) in trees.iter().enumerate() {
                world.commit(&CommitSpec {
                    message: format!("commit {number}").as_bytes(),
                    tree: Some(*tree),
                    ..CommitSpec::default()
                });
            }
            let bounds = Bounds {
                entries_in_all: 55,
                ..Bounds::DEFAULT
            };
            let steps = trees.iter().map(|oid| Walk(*oid)).collect();
            (bounds, steps, too_large(trees[5]))
        },
    ));
    rows.push(bound_row(
        "a wide tree two roots share counts once (12 entries, limit 12)",
        |world| {
            let shared = world.wide_tree("w", 10);
            let first = world.raw_tree(&[(b"v", FOLDER, shared)], true);
            let second = world.raw_tree(&[(b"u", FOLDER, shared)], true);
            let bounds = Bounds {
                entries_in_all: 12,
                ..Bounds::DEFAULT
            };
            (bounds, vec![Walk(first), Walk(second)], passes())
        },
    ));
    rows.push(bound_row(
        "a tree whose entries cross the limit is refused before they are validated",
        |world| {
            // Out of order and over the limit: the count answers first.
            let blob = file(world, "x");
            let tree = world.raw_tree(
                &[
                    (b"f", REGULAR, blob),
                    (b"e", REGULAR, blob),
                    (b"d", REGULAR, blob),
                    (b"c", REGULAR, blob),
                    (b"b", REGULAR, blob),
                    (b"a", REGULAR, blob),
                ],
                false,
            );
            let bounds = Bounds {
                entries_in_all: 5,
                ..Bounds::DEFAULT
            };
            (bounds, vec![Walk(tree)], too_large(tree))
        },
    ));

    // Tree bytes in all.
    rows.push(bound_row("two trees within the bytes limit", |world| {
        let (a, b) = (world.wide_tree("a", 3), world.wide_tree("b", 4));
        let bounds = Bounds {
            bytes_in_all: size_of(world, a) + size_of(world, b),
            ..Bounds::DEFAULT
        };
        (bounds, vec![Walk(a), Walk(b)], passes())
    }));
    rows.push(bound_row(
        "a second tree one byte past the bytes limit, not read",
        |world| {
            let a = world.wide_tree("a", 3);
            let second = unparseable_tree(world, 40);
            let bounds = Bounds {
                bytes_in_all: size_of(world, a) + 39,
                ..Bounds::DEFAULT
            };
            (bounds, vec![Walk(a), Walk(second)], too_large(second))
        },
    ));

    // A tree of `{a: T, b: T}` forty levels deep: 2^40 paths, 41 trees.
    fn doubled(world: &World, levels: usize) -> (Oid, Oid) {
        let mut tree = world.raw_tree(&[(b"f", REGULAR, file(world, "leaf"))], true);
        let leaf = tree;
        for _ in 0..levels {
            tree = world.raw_tree(&[(b"a", FOLDER, tree), (b"b", FOLDER, tree)], true);
        }
        (tree, leaf)
    }
    rows.push(bound_row(
        "a 40-level tree of {a: T, b: T} in 41 trees and 81 entries",
        |world| {
            let (root, _) = doubled(world, 40);
            let bounds = Bounds {
                distinct_trees: 41,
                entries_in_all: 81,
                ..Bounds::DEFAULT
            };
            (bounds, vec![Walk(root)], passes())
        },
    ));
    rows.push(bound_row(
        "a 40-level tree of {a: T, b: T} past 80 entries stops at its leaf",
        |world| {
            let (root, leaf) = doubled(world, 40);
            let bounds = Bounds {
                entries_in_all: 80,
                ..Bounds::DEFAULT
            };
            (bounds, vec![Walk(root)], too_large(leaf))
        },
    ));

    let mut wrong = Vec::new();
    for (label, setup) in rows {
        let world = World::new();
        let (bounds, steps, want) = setup(&world);
        let repository = world.reopen();
        let reader = Reader::new(&repository, bounds);
        let mut result = Ok(());
        for step in steps {
            let answer = match step {
                Walk(oid) => reader.check_trees(oid),
                Read(oid) => reader.tree(oid).map(|_| ()),
            };
            if answer.is_err() {
                result = answer;
                break;
            }
        }
        match want {
            Want::Is(expected) => expect(&mut wrong, &label, result, expected),
            Want::SomeTooLarge => {
                if !matches!(result, Err(HistoryProblem::TooLarge(_))) {
                    wrong.push(format!("{label}: {result:?}, expected some TooLarge"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The defaults are the Cycle document's K-3 table, every value of it.
#[test]
fn the_default_bounds_are_k3() {
    assert_eq!(
        Bounds::DEFAULT,
        Bounds {
            commit_bytes: 1024 * 1024,
            new_commits: 10_000,
            new_tickets: 100,
            new_comments: 1_000,
            item_bytes: 256 * 1024,
            document_bytes: 1024 * 1024,
            parsed_bytes: 64 * 1024 * 1024,
            tree_bytes: 16 * 1024 * 1024,
            distinct_trees: 1_000_000,
            entries_in_all: 20_000_000,
            bytes_in_all: 1024 * 1024 * 1024,
            depth: 128,
            path_bytes: 4096,
            snapshot_paths: 8_000_000,
            snapshot_bytes: 512 * 1024 * 1024,
        }
    );
}

/// The one merge base two commits must have (K-4): a fork gives its base,
/// unrelated histories and a criss-cross refuse with a reason of their own,
/// and a commit that cannot be read is no base at all: one of the two named
/// is `MissingObject`, one deeper in the history is not `NoMergeBase`.
#[test]
fn merge_bases_must_be_one() {
    enum Want {
        Is(Result<Oid, HistoryProblem>),
        /// An error that is not `NoMergeBase`, whatever its message.
        Unreadable,
    }
    type Row = (&'static str, fn(&World) -> (Oid, Oid, Option<Oid>, Want));
    let rows: Vec<Row> = vec![
        ("a fork gives its one base", |world| {
            let root = commit(world, &[], "root");
            let a = commit(world, &[root], "a");
            let b = commit(world, &[root], "b");
            (a, b, None, Want::Is(Ok(root)))
        }),
        ("a commit and its ancestor give the ancestor", |world| {
            let c = chain(world, 3);
            (c[2], c[0], None, Want::Is(Ok(c[0])))
        }),
        ("unrelated histories give NoMergeBase", |world| {
            let a = commit(world, &[], "a");
            let b = commit(world, &[], "b");
            (a, b, None, Want::Is(Err(HistoryProblem::NoMergeBase(a, b))))
        }),
        ("a criss-cross gives SeveralMergeBases", |world| {
            let root = commit(world, &[], "root");
            let x = commit(world, &[root], "x");
            let y = commit(world, &[root], "y");
            let first = commit(world, &[x, y], "first");
            let second = commit(world, &[y, x], "second");
            (
                first,
                second,
                None,
                Want::Is(Err(HistoryProblem::SeveralMergeBases(first, second))),
            )
        }),
        ("the first commit removed is MissingObject", |world| {
            let root = commit(world, &[], "root");
            let a = commit(world, &[root], "a");
            let b = commit(world, &[root], "b");
            (
                a,
                b,
                Some(a),
                Want::Is(Err(HistoryProblem::MissingObject(a))),
            )
        }),
        ("the second commit removed is MissingObject", |world| {
            let root = commit(world, &[], "root");
            let a = commit(world, &[root], "a");
            let b = commit(world, &[root], "b");
            (
                a,
                b,
                Some(b),
                Want::Is(Err(HistoryProblem::MissingObject(b))),
            )
        }),
        (
            "a commit deeper in the history removed is no NoMergeBase",
            |world| {
                let root = commit(world, &[], "root");
                let a = commit(world, &[root], "a");
                let b = commit(world, &[root], "b");
                (a, b, Some(root), Want::Unreadable)
            },
        ),
    ];
    let mut wrong = Vec::new();
    for (label, setup) in rows {
        let world = World::new();
        let (a, b, removed, want) = setup(&world);
        if let Some(oid) = removed {
            world.remove_object(oid);
        }
        let repository = world.reopen();
        let reader = Reader::new(&repository, Bounds::DEFAULT);
        let actual = merge_base(&reader, a, b);
        match want {
            Want::Is(expected) => expect(&mut wrong, label, actual, expected),
            Want::Unreadable => {
                if !matches!(actual, Err(HistoryProblem::Unreadable(_))) {
                    wrong.push(format!("{label}: {actual:?}, expected Unreadable"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// A person's parentless commit whose tree is `tree`.
fn commit_of(world: &World, tree: Oid, message: &str) -> Oid {
    world.commit(&CommitSpec {
        tree: Some(tree),
        message: message.as_bytes(),
        ..CommitSpec::default()
    })
}

/// The empty tree, written.
fn empty(world: &World) -> Oid {
    world.raw_tree(&[], true)
}

/// A version of a blob of `text` at `mode`.
fn version(world: &World, text: &str, mode: u32) -> Version {
    Version {
        id: file(world, text),
        mode,
    }
}

/// What a row of the snapshots expects.
enum Held {
    /// Exactly these paths for the last commit, with their versions.
    Paths(Vec<(&'static str, Version)>),
    /// This many paths for the last commit.
    Count(usize),
    /// A `TooLarge` naming this tree, with nothing more held than before the
    /// snapshot began: it refused before it enumerated.
    Refused(Oid),
    /// The snapshot is taken, and the check then holds exactly this many
    /// paths and path bytes in all.
    Totals(usize, usize),
    /// One expectation per commit, in order.
    Each(Vec<Held>),
    /// Nothing is judged for this commit.
    Skip,
}

type SnapshotRow = (String, Box<dyn Fn(&World) -> (Bounds, Vec<Oid>, Held)>);

fn snapshot_row(
    label: impl Into<String>,
    setup: impl Fn(&World) -> (Bounds, Vec<Oid>, Held) + 'static,
) -> SnapshotRow {
    (label.into(), Box::new(setup))
}

/// `levels` of `{a: X, b: X}` over `bottom`, the root last.
fn doubled_over(world: &World, bottom: Oid, levels: usize) -> Oid {
    let mut tree = bottom;
    for _ in 0..levels {
        tree = world.raw_tree(&[(b"a", FOLDER, tree), (b"b", FOLDER, tree)], true);
    }
    tree
}

/// `{f, e1: E, e2: E, e3: E}`: one file and three empty folders.
fn file_and_empty_folders(world: &World) -> Oid {
    let e = empty(world);
    world.raw_tree(
        &[
            (b"f", REGULAR, file(world, "leaf")),
            (b"e1", FOLDER, e),
            (b"e2", FOLDER, e),
            (b"e3", FOLDER, e),
        ],
        true,
    )
}

/// What a snapshot holds and refuses (K-3, X-4): the files, links and
/// submodule entries of a commit with their raw modes, no path for an empty
/// folder, and the paths and their bytes in all counted across the check's
/// snapshots, each refusing before any path is enumerated when the tree's
/// counts say it must.
#[test]
fn snapshots() {
    let mut rows: Vec<SnapshotRow> = Vec::new();

    rows.push(snapshot_row(
        "nested files, an executable, a link and a submodule",
        |world| {
            let readme = version(world, "readme", REGULAR);
            let run = version(world, "run", EXECUTABLE);
            let link = version(world, "target", LINK);
            let module = version(world, "module", REGULAR);
            let sub = Version {
                id: Oid::from_bytes(&[7; 20]).unwrap(),
                mode: SUBMODULE,
            };
            let bin = world.raw_tree(&[(b"run", EXECUTABLE, run.id)], true);
            let lib = world.raw_tree(&[(b"mod.rs", REGULAR, module.id)], true);
            let src = world.raw_tree(&[(b"lib", FOLDER, lib)], true);
            let root = world.raw_tree(
                &[
                    (b"README", REGULAR, readme.id),
                    (b"bin", FOLDER, bin),
                    (b"link", LINK, link.id),
                    (b"src", FOLDER, src),
                    (b"sub", SUBMODULE, sub.id),
                ],
                true,
            );
            let held = Held::Paths(vec![
                ("README", readme),
                ("bin/run", run),
                ("link", link),
                ("src/lib/mod.rs", module),
                ("sub", sub),
            ]);
            (Bounds::DEFAULT, vec![commit_of(world, root, "c")], held)
        },
    ));
    rows.push(snapshot_row("an empty folder holds no path", |world| {
        let leaf = version(world, "leaf", REGULAR);
        let e = empty(world);
        let inner = world.raw_tree(&[(b"e", FOLDER, e)], true);
        let root = world.raw_tree(
            &[
                (b"d", FOLDER, inner),
                (b"e", FOLDER, e),
                (b"f", REGULAR, leaf.id),
            ],
            true,
        );
        (
            Bounds::DEFAULT,
            vec![commit_of(world, root, "c")],
            Held::Paths(vec![("f", leaf)]),
        )
    }));
    rows.push(snapshot_row("the empty tree holds nothing", |world| {
        let root = empty(world);
        (
            Bounds::DEFAULT,
            vec![commit_of(world, root, "c")],
            Held::Paths(vec![]),
        )
    }));

    // Paths in all.
    fn three_files(world: &World) -> Oid {
        world.raw_tree(
            &[
                (b"a", REGULAR, file(world, "a")),
                (b"b", REGULAR, file(world, "b")),
                (b"c", REGULAR, file(world, "c")),
            ],
            true,
        )
    }
    fn three(world: &World) -> Vec<(&'static str, Version)> {
        vec![
            ("a", version(world, "a", REGULAR)),
            ("b", version(world, "b", REGULAR)),
            ("c", version(world, "c", REGULAR)),
        ]
    }
    rows.push(snapshot_row("three paths at a bound of three", |world| {
        let root = three_files(world);
        let bounds = Bounds {
            snapshot_paths: 3,
            ..Bounds::DEFAULT
        };
        (
            bounds,
            vec![commit_of(world, root, "c")],
            Held::Paths(three(world)),
        )
    }));
    rows.push(snapshot_row("three paths at a bound of two", |world| {
        let root = three_files(world);
        let bounds = Bounds {
            snapshot_paths: 2,
            ..Bounds::DEFAULT
        };
        (
            bounds,
            vec![commit_of(world, root, "c")],
            Held::Refused(root),
        )
    }));
    rows.push(snapshot_row(
        "two snapshots of two paths at a bound of four",
        |world| {
            let one = world.raw_tree(
                &[
                    (b"a", REGULAR, file(world, "a")),
                    (b"b", REGULAR, file(world, "b")),
                ],
                true,
            );
            let two = world.raw_tree(
                &[
                    (b"c", REGULAR, file(world, "c")),
                    (b"d", REGULAR, file(world, "d")),
                ],
                true,
            );
            let bounds = Bounds {
                snapshot_paths: 4,
                ..Bounds::DEFAULT
            };
            let held = Held::Each(vec![
                Held::Paths(vec![
                    ("a", version(world, "a", REGULAR)),
                    ("b", version(world, "b", REGULAR)),
                ]),
                Held::Paths(vec![
                    ("c", version(world, "c", REGULAR)),
                    ("d", version(world, "d", REGULAR)),
                ]),
            ]);
            (
                bounds,
                vec![commit_of(world, one, "one"), commit_of(world, two, "two")],
                held,
            )
        },
    ));
    rows.push(snapshot_row(
        "a second snapshot one path past the bound in all",
        |world| {
            let one = world.raw_tree(
                &[
                    (b"a", REGULAR, file(world, "a")),
                    (b"b", REGULAR, file(world, "b")),
                ],
                true,
            );
            let two = world.raw_tree(
                &[
                    (b"c", REGULAR, file(world, "c")),
                    (b"d", REGULAR, file(world, "d")),
                ],
                true,
            );
            let bounds = Bounds {
                snapshot_paths: 3,
                ..Bounds::DEFAULT
            };
            (
                bounds,
                vec![commit_of(world, one, "one"), commit_of(world, two, "two")],
                Held::Each(vec![Held::Count(2), Held::Refused(two)]),
            )
        },
    ));

    // Path bytes in all across snapshots: `a` and `bb` are 3 bytes, `cc` and `dd` 4.
    fn bytes_across(world: &World, bound: usize) -> (Bounds, Vec<Oid>, Oid) {
        let one = world.raw_tree(
            &[
                (b"a", REGULAR, file(world, "a")),
                (b"bb", REGULAR, file(world, "b")),
            ],
            true,
        );
        let two = world.raw_tree(
            &[
                (b"cc", REGULAR, file(world, "c")),
                (b"dd", REGULAR, file(world, "d")),
            ],
            true,
        );
        let bounds = Bounds {
            snapshot_bytes: bound,
            ..Bounds::DEFAULT
        };
        (
            bounds,
            vec![commit_of(world, one, "one"), commit_of(world, two, "two")],
            two,
        )
    }
    rows.push(snapshot_row(
        "two snapshots of 3 and 4 path bytes at a bound of 7",
        |world| {
            let (bounds, commits, _) = bytes_across(world, 7);
            let held = Held::Each(vec![Held::Totals(2, 3), Held::Totals(4, 7)]);
            (bounds, commits, held)
        },
    ));
    rows.push(snapshot_row(
        "two snapshots of 3 and 4 path bytes at a bound of 6",
        |world| {
            let (bounds, commits, two) = bytes_across(world, 6);
            let held = Held::Each(vec![Held::Totals(2, 3), Held::Refused(two)]);
            (bounds, commits, held)
        },
    ));

    // Path bytes in all: `p/f`, `p/gg`, `q/f`, `q/gg` are 3 + 4 + 3 + 4.
    fn shared_folder(world: &World) -> Oid {
        let x = world.raw_tree(
            &[
                (b"f", REGULAR, file(world, "f")),
                (b"gg", REGULAR, file(world, "g")),
            ],
            true,
        );
        world.raw_tree(&[(b"p", FOLDER, x), (b"q", FOLDER, x)], true)
    }
    rows.push(snapshot_row(
        "fourteen path bytes at a bound of 14",
        |world| {
            let root = shared_folder(world);
            let bounds = Bounds {
                snapshot_bytes: 14,
                ..Bounds::DEFAULT
            };
            let held = Held::Paths(vec![
                ("p/f", version(world, "f", REGULAR)),
                ("p/gg", version(world, "g", REGULAR)),
                ("q/f", version(world, "f", REGULAR)),
                ("q/gg", version(world, "g", REGULAR)),
            ]);
            (bounds, vec![commit_of(world, root, "c")], held)
        },
    ));
    rows.push(snapshot_row(
        "fourteen path bytes at a bound of 13",
        |world| {
            let root = shared_folder(world);
            let bounds = Bounds {
                snapshot_bytes: 13,
                ..Bounds::DEFAULT
            };
            (
                bounds,
                vec![commit_of(world, root, "c")],
                Held::Refused(root),
            )
        },
    ));

    // The hostile shapes of X-4.
    rows.push(snapshot_row(
        "a 21-level tree of {a: T, b: T} past the bound, before any path",
        |world| {
            let leaf = world.raw_tree(&[(b"f", REGULAR, file(world, "leaf"))], true);
            let root = doubled_over(world, leaf, 21);
            let bounds = Bounds {
                snapshot_paths: 1_000_000,
                ..Bounds::DEFAULT
            };
            (
                bounds,
                vec![commit_of(world, root, "c")],
                Held::Refused(root),
            )
        },
    ));
    rows.push(snapshot_row(
        "a 40-level tree of {a: E, b: E} over the empty tree holds no path",
        |world| {
            let root = doubled_over(world, empty(world), 40);
            let bounds = Bounds {
                snapshot_paths: 1,
                snapshot_bytes: 1,
                ..Bounds::DEFAULT
            };
            (
                bounds,
                vec![commit_of(world, root, "c")],
                Held::Paths(vec![]),
            )
        },
    ));
    rows.push(snapshot_row(
        "one file and empty folders reached 2^10 ways at a bound of 2^10",
        |world| {
            let root = doubled_over(world, file_and_empty_folders(world), 10);
            let bounds = Bounds {
                snapshot_paths: 1 << 10,
                ..Bounds::DEFAULT
            };
            (
                bounds,
                vec![commit_of(world, root, "c")],
                Held::Count(1 << 10),
            )
        },
    ));
    rows.push(snapshot_row(
        "one file and empty folders reached 2^10 ways at a bound of 2^10 - 1",
        |world| {
            let root = doubled_over(world, file_and_empty_folders(world), 10);
            let bounds = Bounds {
                snapshot_paths: (1 << 10) - 1,
                ..Bounds::DEFAULT
            };
            (
                bounds,
                vec![commit_of(world, root, "c")],
                Held::Refused(root),
            )
        },
    ));

    let mut wrong = Vec::new();
    for (label, setup) in rows {
        let world = World::new();
        let (bounds, commits, want) = setup(&world);
        let repository = world.reopen();
        let reader = Reader::new(&repository, bounds);
        let wants = match want {
            Held::Each(wants) => wants,
            last => {
                // Only the last snapshot of the row is judged.
                let mut wants: Vec<Held> = commits.iter().skip(1).map(|_| Held::Skip).collect();
                wants.push(last);
                wants
            }
        };
        assert_eq!(wants.len(), commits.len(), "{label}: one want per commit");
        for (commit, want) in commits.into_iter().zip(wants) {
            let before = reader.held();
            let result = snapshot(&reader, commit);
            match (want, result) {
                (Held::Skip, _) => {}
                (Held::Paths(expected), Ok(taken)) => {
                    let actual: Vec<(Vec<u8>, Version)> = taken.paths.into_iter().collect();
                    let expected: Vec<(Vec<u8>, Version)> = expected
                        .into_iter()
                        .map(|(path, version)| (path.as_bytes().to_vec(), version))
                        .collect();
                    expect(&mut wrong, &label, actual, expected);
                }
                (Held::Count(count), Ok(taken)) => {
                    expect(&mut wrong, &label, taken.paths.len(), count);
                }
                (Held::Totals(paths, bytes), Ok(_)) => {
                    expect(
                        &mut wrong,
                        &format!("{label}, what is held"),
                        reader.held(),
                        (paths, bytes),
                    );
                }
                (Held::Refused(tree), Err(problem)) => {
                    expect(
                        &mut wrong,
                        &label,
                        problem,
                        HistoryProblem::TooLarge(Some(tree)),
                    );
                    expect(
                        &mut wrong,
                        &format!("{label}, what is held"),
                        reader.held(),
                        before,
                    );
                }
                (_, answer) => wrong.push(format!("{label}: {answer:?}")),
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// One lookup of a row and what it answers.
type Lookup = (Vec<u8>, Result<Option<Version>, HistoryProblem>);

type LookupRow = (String, Box<dyn Fn(&World) -> (Bounds, Oid, Vec<Lookup>)>);

fn lookup_row(
    label: impl Into<String>,
    setup: impl Fn(&World) -> (Bounds, Oid, Vec<Lookup>) + 'static,
) -> LookupRow {
    (label.into(), Box::new(setup))
}

/// What a ticket file's read answers: its status, when it has a file.
type Front = Result<Option<Option<String>>, HistoryProblem>;

type FrontRow = (String, Box<dyn Fn(&World) -> (Oid, Front)>);

fn front_row(
    label: impl Into<String>,
    setup: impl Fn(&World) -> (Oid, Front) + 'static,
) -> FrontRow {
    (label.into(), Box::new(setup))
}

/// A commit whose tree holds the ticket `item_id(500, 1)`'s `ticket.md` as
/// `bytes` at `mode`, and the blob of `bytes`.
fn ticket_commit(world: &World, mode: u32, bytes: &[u8]) -> (Oid, Oid) {
    let blob = world.repository.blob(bytes).unwrap();
    let folder = world.raw_tree(&[(b"ticket.md", mode, blob)], true);
    let id = item_id(500, 1).to_string();
    let tickets = world.raw_tree(&[(id.as_bytes(), FOLDER, folder)], true);
    let manyhands = world.raw_tree(&[(b"tickets", FOLDER, tickets)], true);
    let root = world.raw_tree(&[(b".manyhands", FOLDER, manyhands)], true);
    (commit_of(world, root, "ticket"), blob)
}

/// The ID of the entry at `path` in the tree of `commit`.
fn entry_at(world: &World, commit: Oid, path: &str) -> Oid {
    world
        .repository
        .find_commit(commit)
        .unwrap()
        .tree()
        .unwrap()
        .get_path(std::path::Path::new(path))
        .unwrap()
        .id()
}

/// A ticket text of exactly `size` bytes.
fn ticket_of_size(size: usize) -> Vec<u8> {
    let mut text = ticket_text(&item_id(500, 1), "implementing").into_bytes();
    text.resize(size, b'x');
    text
}

/// A path found a level at a time over trees checked as they are met: an
/// absent entry is `None`; a name, an order or a repeat Git does not write, an
/// entry of another type than its mode says, a removed object and a tree over
/// its size bound are errors; the entry taken is checked on every lookup while
/// a tree's names are checked once (the memo); and a lookup counts toward no
/// bound. A tree's other entries may carry a mode or a name `Reader::tree`
/// refuses: the approval check reads the whole history back. Then the ticket's
/// file as a commit holds it, and its status.
#[test]
fn lookups_and_front_matter() {
    let mut rows: Vec<LookupRow> = Vec::new();
    rows.push(lookup_row("an absent path", |world| {
        let commit = world.commit(&CommitSpec {
            edits: &[("a/b.txt", Some((b"b\n", REGULAR)))],
            ..CommitSpec::default()
        });
        let folder = Ok(Some(Version {
            id: entry_at(world, commit, "a"),
            mode: FOLDER,
        }));
        let answers = vec![
            (b"a/c.txt".to_vec(), Ok(None)),
            (b"x/y".to_vec(), Ok(None)),
            (b"a/b.txt/z".to_vec(), Ok(None)),
            // `a` is a folder: a version, not absent.
            (b"a".to_vec(), folder),
        ];
        (Bounds::DEFAULT, commit, answers)
    }));
    rows.push(lookup_row(
        "a file, an executable, a link and a folder",
        |world| {
            let commit = world.commit(&CommitSpec {
                edits: &[
                    ("d/f", Some((b"f\n", REGULAR))),
                    ("d/x", Some((b"x\n", EXECUTABLE))),
                    ("d/l", Some((b"target", LINK))),
                ],
                ..CommitSpec::default()
            });
            let version = |path: &str, mode| {
                Ok(Some(Version {
                    id: entry_at(world, commit, path),
                    mode,
                }))
            };
            (
                Bounds::DEFAULT,
                commit,
                vec![
                    (b"d/f".to_vec(), version("d/f", REGULAR)),
                    (b"d/x".to_vec(), version("d/x", EXECUTABLE)),
                    (b"d/l".to_vec(), version("d/l", LINK)),
                    (b"d".to_vec(), version("d", FOLDER)),
                ],
            )
        },
    ));
    rows.push(lookup_row("a path under a removed subtree", |world| {
        let (commit, _) = ticket_commit(world, REGULAR, b"x");
        let id = item_id(500, 1);
        let folder = entry_at(world, commit, &format!(".manyhands/tickets/{id}"));
        world.remove_object(folder);
        (
            Bounds::DEFAULT,
            commit,
            vec![(
                ticket_path(&id).into_bytes(),
                Err(HistoryProblem::MissingObject(folder)),
            )],
        )
    }));
    rows.push(lookup_row(
        "a removed blob at the end of the path",
        |world| {
            let (commit, blob) = ticket_commit(world, REGULAR, b"x");
            world.remove_object(blob);
            (
                Bounds::DEFAULT,
                commit,
                vec![(
                    ticket_path(&item_id(500, 1)).into_bytes(),
                    Err(HistoryProblem::MissingObject(blob)),
                )],
            )
        },
    ));
    rows.push(lookup_row("a commit that is not there", |_| {
        let missing = Oid::from_bytes(&[7; 20]).unwrap();
        (
            Bounds::DEFAULT,
            missing,
            vec![(b"a".to_vec(), Err(HistoryProblem::MissingObject(missing)))],
        )
    }));
    rows.push(lookup_row("a tree out of order", |world| {
        let blob = file(world, "x");
        let tree = world.raw_tree(&[(b"b", REGULAR, blob), (b"a", REGULAR, blob)], false);
        (
            Bounds::DEFAULT,
            commit_of(world, tree, "x"),
            // The same answer twice: a tree that failed is not remembered.
            vec![
                (b"a".to_vec(), Err(HistoryProblem::MalformedTree(tree))),
                (b"a".to_vec(), Err(HistoryProblem::MalformedTree(tree))),
            ],
        )
    }));
    rows.push(lookup_row("a name repeated", |world| {
        let blob = file(world, "x");
        let tree = world.raw_tree(&[(b"a", REGULAR, blob), (b"a", REGULAR, blob)], false);
        (
            Bounds::DEFAULT,
            commit_of(world, tree, "x"),
            vec![(b"a".to_vec(), Err(HistoryProblem::MalformedTree(tree)))],
        )
    }));
    rows.push(lookup_row("a file and a folder of one name", |world| {
        let blob = file(world, "x");
        let folder = world.raw_tree(&[(b"f", REGULAR, blob)], true);
        let tree = world.raw_tree(&[(b"a", REGULAR, blob), (b"a", FOLDER, folder)], true);
        (
            Bounds::DEFAULT,
            commit_of(world, tree, "x"),
            vec![(b"a".to_vec(), Err(HistoryProblem::MalformedTree(tree)))],
        )
    }));
    rows.push(lookup_row("a name with a slash", |world| {
        let blob = file(world, "x");
        let tree = world.raw_tree(&[(b"a/b", REGULAR, blob)], false);
        (
            Bounds::DEFAULT,
            commit_of(world, tree, "x"),
            vec![(b"c".to_vec(), Err(HistoryProblem::MalformedTree(tree)))],
        )
    }));
    // Pass 1 of the tree check is shared; the modes and `.git` are not: a
    // legacy mode or a `.git` entry beside the entry taken does not void it.
    rows.push(lookup_row(
        "a legacy mode and a .git beside the entry taken",
        |world| {
            let blob = file(world, "x");
            let tree = world.raw_tree(
                &[
                    (b".git", REGULAR, blob),
                    (b"new", REGULAR, blob),
                    (b"old", 0o100664, blob),
                ],
                true,
            );
            let new = Version {
                id: blob,
                mode: REGULAR,
            };
            (
                Bounds::DEFAULT,
                commit_of(world, tree, "x"),
                // The tree's names were checked by the first lookup; the entry
                // the second takes is still judged, and the third is as the
                // first.
                vec![
                    (b"new".to_vec(), Ok(Some(new))),
                    (b"old".to_vec(), Err(HistoryProblem::MalformedTree(tree))),
                    (b"new".to_vec(), Ok(Some(new))),
                ],
            )
        },
    ));
    rows.push(lookup_row(
        "an entry of another type than its mode says",
        |world| {
            let blob = file(world, "x");
            let folder = world.raw_tree(&[(b"f", REGULAR, blob)], true);
            let tree = world.raw_tree(&[(b"a", REGULAR, folder), (b"b", FOLDER, blob)], true);
            (
                Bounds::DEFAULT,
                commit_of(world, tree, "x"),
                vec![
                    (b"a".to_vec(), Err(HistoryProblem::WrongObjectType(folder))),
                    (b"b/f".to_vec(), Err(HistoryProblem::WrongObjectType(blob))),
                ],
            )
        },
    ));
    rows.push(lookup_row("a submodule entry is a version", |world| {
        let named = Oid::from_bytes(&[9; 20]).unwrap();
        let tree = world.raw_tree(&[(b"sub", SUBMODULE, named)], true);
        (
            Bounds::DEFAULT,
            commit_of(world, tree, "x"),
            vec![(
                b"sub".to_vec(),
                Ok(Some(Version {
                    id: named,
                    mode: SUBMODULE,
                })),
            )],
        )
    }));
    rows.push(lookup_row("a lookup counts toward no bound", |world| {
        let commit = world.commit(&CommitSpec {
            edits: &[("a/b/c/d/e.txt", Some((b"e\n", REGULAR)))],
            ..CommitSpec::default()
        });
        let small = Bounds {
            distinct_trees: 1,
            entries_in_all: 1,
            bytes_in_all: 1,
            depth: 1,
            path_bytes: 1,
            snapshot_paths: 1,
            snapshot_bytes: 1,
            ..Bounds::DEFAULT
        };
        let found = Ok(Some(Version {
            id: entry_at(world, commit, "a/b/c/d/e.txt"),
            mode: REGULAR,
        }));
        (
            small,
            commit,
            vec![
                (b"a/b/c/d/e.txt".to_vec(), found.clone()),
                (b"a/b/c/d/e.txt".to_vec(), found),
            ],
        )
    }));
    rows.push(lookup_row("a tree at the size bound", |world| {
        let commit = world.commit(&CommitSpec {
            edits: &[("a", Some((b"a\n", REGULAR)))],
            ..CommitSpec::default()
        });
        let root = world.repository.find_commit(commit).unwrap().tree_id();
        let found = Ok(Some(Version {
            id: entry_at(world, commit, "a"),
            mode: REGULAR,
        }));
        let bounds = Bounds {
            tree_bytes: size_of(world, root),
            ..Bounds::DEFAULT
        };
        (bounds, commit, vec![(b"a".to_vec(), found)])
    }));
    rows.push(lookup_row("a tree past the size bound", |world| {
        let commit = world.commit(&CommitSpec {
            edits: &[("a", Some((b"a\n", REGULAR)))],
            ..CommitSpec::default()
        });
        let root = world.repository.find_commit(commit).unwrap().tree_id();
        let bounds = Bounds {
            tree_bytes: size_of(world, root) - 1,
            ..Bounds::DEFAULT
        };
        (
            bounds,
            commit,
            vec![(b"a".to_vec(), Err(HistoryProblem::TooLarge(Some(root))))],
        )
    }));
    rows.push(lookup_row(
        "a tree past the size bound, read from its header",
        |world| {
            let big = unparseable_tree(world, 64);
            let tree = world.raw_tree(&[(b"a", FOLDER, big)], true);
            (
                Bounds {
                    tree_bytes: 63,
                    ..Bounds::DEFAULT
                },
                commit_of(world, tree, "x"),
                vec![(b"a/b".to_vec(), Err(HistoryProblem::TooLarge(Some(big))))],
            )
        },
    ));

    let mut wrong = Vec::new();
    for (label, setup) in rows {
        let world = World::new();
        let (bounds, commit, lookups) = setup(&world);
        let repository = world.reopen();
        let reader = Reader::new(&repository, bounds);
        for (path, expected) in lookups {
            let actual = lookup(&reader, commit, &path);
            expect(
                &mut wrong,
                &format!("{label}: {}", String::from_utf8_lossy(&path)),
                actual,
                expected,
            );
        }
    }

    // D-21: a lookup's lighter checks never mark a tree validated, so the
    // tree a lookup passed through is still refused for the `.git` beside the
    // entry taken when the reader is asked for the tree itself.
    {
        let world = World::new();
        let blob = file(&world, "x");
        let tree = world.raw_tree(&[(b".git", REGULAR, blob), (b"new", REGULAR, blob)], true);
        let commit = commit_of(&world, tree, "x");
        let repository = world.reopen();
        let reader = Reader::new(&repository, Bounds::DEFAULT);
        let new = Version {
            id: blob,
            mode: REGULAR,
        };
        expect(
            &mut wrong,
            "a lookup beside a .git",
            lookup(&reader, commit, b"new"),
            Ok(Some(new)),
        );
        expect(
            &mut wrong,
            "the tree after a lookup beside a .git",
            reader.tree(tree).map(|_| ()),
            Err(HistoryProblem::GitDirectory(tree)),
        );
    }

    let id = item_id(500, 1);
    let implementing = ticket_text(&id, "implementing").into_bytes();
    let mut fronts: Vec<FrontRow> = Vec::new();
    fronts.push(front_row("no ticket file", |world| {
        (commit_of(world, empty(world), "x"), Ok(None))
    }));
    fronts.push(front_row("a ticket", |world| {
        let text = ticket_text(&item_id(500, 1), "implementing");
        (
            ticket_commit(world, REGULAR, text.as_bytes()).0,
            Ok(Some(Some("implementing".to_owned()))),
        )
    }));
    let executable = implementing.clone();
    fronts.push(front_row("an executable ticket file reads", move |world| {
        (
            ticket_commit(world, EXECUTABLE, &executable).0,
            Ok(Some(Some("implementing".to_owned()))),
        )
    }));
    fronts.push(front_row("a ticket file of exactly 256 KiB", |world| {
        (
            ticket_commit(world, REGULAR, &ticket_of_size(256 * 1024)).0,
            Ok(Some(Some("implementing".to_owned()))),
        )
    }));
    fronts.push(front_row("a ticket file of 257 KiB", |world| {
        let (commit, blob) = ticket_commit(world, REGULAR, &ticket_of_size(257 * 1024));
        (commit, Err(HistoryProblem::TooLarge(Some(blob))))
    }));
    let link = implementing.clone();
    fronts.push(front_row("a symbolic link", move |world| {
        (
            ticket_commit(world, LINK, &link).0,
            Err(HistoryProblem::TicketUnreadable),
        )
    }));
    let submodule = implementing.clone();
    fronts.push(front_row("a submodule entry", move |world| {
        (
            ticket_commit(world, SUBMODULE, &submodule).0,
            Err(HistoryProblem::TicketUnreadable),
        )
    }));
    fronts.push(front_row("a folder named ticket.md", |world| {
        let id = item_id(500, 1).to_string();
        let inner = world.raw_tree(&[(b"x", REGULAR, file(world, "x"))], true);
        let folder = world.raw_tree(&[(b"ticket.md", FOLDER, inner)], true);
        let tickets = world.raw_tree(&[(id.as_bytes(), FOLDER, folder)], true);
        let manyhands = world.raw_tree(&[(b"tickets", FOLDER, tickets)], true);
        let root = world.raw_tree(&[(b".manyhands", FOLDER, manyhands)], true);
        (
            commit_of(world, root, "x"),
            Err(HistoryProblem::TicketUnreadable),
        )
    }));
    for (label, bytes) in [
        ("bytes that are not UTF-8", b"---\nid: \xff\n---\n".to_vec()),
        (
            "front matter that does not parse",
            b"---\n: : [\n---\nbody\n".to_vec(),
        ),
        ("no front matter", b"just text\n".to_vec()),
        (
            "front matter that is not a mapping",
            b"---\n- a\n---\n".to_vec(),
        ),
    ] {
        fronts.push(front_row(label, move |world| {
            (
                ticket_commit(world, REGULAR, &bytes).0,
                Err(HistoryProblem::TicketUnreadable),
            )
        }));
    }
    fronts.push(front_row("a tagged status", |world| {
        let text = "---\nid: x\nstatus: !x merge_approved\n---\n";
        (
            ticket_commit(world, REGULAR, text.as_bytes()).0,
            Ok(Some(Some("merge_approved".to_owned()))),
        )
    }));
    fronts.push(front_row("a status that is a number", |world| {
        let text = "---\nid: x\nstatus: 3\n---\n";
        (
            ticket_commit(world, REGULAR, text.as_bytes()).0,
            Ok(Some(None)),
        )
    }));
    fronts.push(front_row("no status", |world| {
        let text = "---\nid: x\n---\n";
        (
            ticket_commit(world, REGULAR, text.as_bytes()).0,
            Ok(Some(None)),
        )
    }));
    fronts.push(front_row("the ticket's folder removed", |world| {
        let (commit, _) = ticket_commit(world, REGULAR, b"x");
        let folder = entry_at(
            world,
            commit,
            &format!(".manyhands/tickets/{}", item_id(500, 1)),
        );
        world.remove_object(folder);
        (commit, Err(HistoryProblem::MissingObject(folder)))
    }));
    for (label, setup) in fronts {
        let world = World::new();
        let (commit, expected) = setup(&world);
        let repository = world.reopen();
        let reader = Reader::new(&repository, Bounds::DEFAULT);
        let actual = ticket_front_matter(&reader, commit, &id)
            .map(|front| front.map(|front| status_of(&front)));
        expect(
            &mut wrong,
            &format!("front matter: {label}"),
            actual,
            expected,
        );
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
