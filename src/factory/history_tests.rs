use std::{collections::BTreeSet, fmt::Debug};

use git2::{ObjectType, Oid};

use super::{
    history::{Bounds, HistoryProblem, Reader, check_repository, reachable},
    history_fixture::{CommitSpec, World},
};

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
