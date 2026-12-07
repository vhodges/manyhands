use std::{collections::BTreeMap, fmt::Debug};

use git2::Oid;

use super::{
    GuardPass, GuardReason, GuardRule, GuardSubject,
    guard::guard_with,
    history::Bounds,
    history_fixture::{CommitSpec, Edit, PERSON, REGULAR, REMOTE, Run, item_id, ticket_branch},
};

/// What a row expects of the guard.
enum Expected {
    /// A refusal: rule, subject, reason, and the refusal's text when the row
    /// is about it.
    Refused(GuardRule, GuardSubject, GuardReason, Option<String>),
    /// A pass, with what the row is about checked by the function, which
    /// returns what is wrong.
    Passed(fn(&Run, &GuardPass) -> Vec<String>),
}

/// A row after its setup: the bounds it runs under and what it expects.
struct Case {
    bounds: Bounds,
    expected: Expected,
}

fn refused(rule: GuardRule, subject: GuardSubject, reason: GuardReason) -> Case {
    Case {
        bounds: Bounds::DEFAULT,
        expected: Expected::Refused(rule, subject, reason, None),
    }
}

fn passed(check: fn(&Run, &GuardPass) -> Vec<String>) -> Case {
    Case {
        bounds: Bounds::DEFAULT,
        expected: Expected::Passed(check),
    }
}

fn same<T: PartialEq + Debug>(wrong: &mut Vec<String>, what: &str, actual: T, expected: T) {
    if actual != expected {
        wrong.push(format!("{what}: {actual:?}, expected {expected:?}"));
    }
}

fn reference(name: &str) -> GuardSubject {
    GuardSubject::Ref(name.to_owned())
}

type Row = (&'static str, fn(&mut Run) -> Case);

/// A person's commit on `parent` that adds `path`, at second 600.
fn person_commit(run: &Run, parent: Oid, path: &str) -> Oid {
    run.world.commit(&CommitSpec {
        author_time: 600,
        commit_time: 600,
        message: path.as_bytes(),
        parents: &[parent],
        base: Some(parent),
        edits: &[(path, Some((b"person\n", REGULAR)))],
        ..CommitSpec::default()
    })
}

/// Rule 2 and the steps before and after it that the refs bring: each
/// refusal of the refs, the passes the rule makes (ignored refs, a given ref
/// not returned, new tickets) and the repository checks that come first.
#[test]
fn rule_2_refs() {
    let rows: Vec<Row> = vec![
        ("a name with two dots", |run| {
            run.returned.push(("refs/heads/a..b".into(), run.t));
            refused(
                GuardRule::Refs,
                reference("refs/heads/a..b"),
                GuardReason::InvalidRef,
            )
        }),
        ("a name holding NUL", |run| {
            run.returned.push(("refs/heads/a\0b".into(), run.t));
            Case {
                bounds: Bounds::DEFAULT,
                expected: Expected::Refused(
                    GuardRule::Refs,
                    reference("refs/heads/a\0b"),
                    GuardReason::InvalidRef,
                    Some("rule 2: refs/heads/a\\u{0}b: invalid_ref".to_owned()),
                ),
            }
        }),
        ("the ticket's branch listed twice", |run| {
            run.returned.push((run.branch(), run.t));
            refused(
                GuardRule::Refs,
                reference(&run.branch()),
                GuardReason::RepeatedRef,
            )
        }),
        ("a ref naming a blob", |run| {
            let blob = run.world.repository.blob(b"not a commit").unwrap();
            run.returned.push(("refs/heads/blob".into(), blob));
            refused(
                GuardRule::Refs,
                reference("refs/heads/blob"),
                GuardReason::NotACommit,
            )
        }),
        ("the given map without the ticket's branch", |run| {
            run.given.remove(&run.branch());
            refused(
                GuardRule::Refs,
                reference(&run.branch()),
                GuardReason::GivenBranchMissing,
            )
        }),
        ("the returned list without the ticket's branch", |run| {
            run.returned.clear();
            refused(
                GuardRule::Refs,
                reference(&run.branch()),
                GuardReason::TicketBranchMissing,
            )
        }),
        ("no published primary", |run| {
            run.primary = "trunk".to_owned();
            refused(
                GuardRule::Refs,
                reference(&format!("refs/remotes/{REMOTE}/trunk")),
                GuardReason::PrimaryMissing,
            )
        }),
        ("S a local commit not on the published branch", |run| {
            let local = person_commit(run, run.p, "local.txt");
            run.given.insert(run.branch(), local);
            refused(
                GuardRule::Refs,
                GuardSubject::Commit(local),
                GuardReason::GivenNotPublished,
            )
        }),
        ("T an ancestor of S", |run| {
            run.returned = vec![(run.branch(), run.p)];
            refused(
                GuardRule::Refs,
                GuardSubject::Commit(run.p),
                GuardReason::NotFromGiven,
            )
        }),
        (
            "T published on another ticket's branch, descending from S",
            |run| {
                let other = person_commit(run, run.s, "other.txt");
                let id = item_id(600, 5);
                run.world.set_ref(
                    &format!("refs/remotes/{REMOTE}/manyhands/ticket/{id}"),
                    other,
                );
                run.returned = vec![(run.branch(), other)];
                refused(
                    GuardRule::Refs,
                    GuardSubject::Commit(other),
                    GuardReason::NotFromGiven,
                )
            },
        ),
        ("T a new commit cut from the primary, not from S", |run| {
            let cut = run.worker_commit(&[run.p], &[("src/cut.txt", Some((b"cut\n", REGULAR)))]);
            run.returned = vec![(run.branch(), cut)];
            refused(
                GuardRule::Refs,
                GuardSubject::Commit(cut),
                GuardReason::NotFromGiven,
            )
        }),
        ("refs/heads/main moved", |run| {
            run.given.insert("refs/heads/main".into(), run.p);
            run.returned.push(("refs/heads/main".into(), run.s));
            refused(
                GuardRule::Refs,
                reference("refs/heads/main"),
                GuardReason::RefChanged,
            )
        }),
        ("another ticket's branch moved", |run| {
            let name = ticket_branch(&item_id(600, 2));
            run.given.insert(name.clone(), run.p);
            run.returned.push((name.clone(), run.s));
            refused(GuardRule::Refs, reference(&name), GuardReason::RefChanged)
        }),
        ("a document branch created", |run| {
            let name = format!("refs/heads/manyhands/document/{}", item_id(600, 3));
            run.returned.push((name.clone(), run.p));
            refused(GuardRule::Refs, reference(&name), GuardReason::RefChanged)
        }),
        ("a ticket branch whose name is not a ULID", |run| {
            let name = "refs/heads/manyhands/ticket/not-a-ulid";
            run.returned.push((name.into(), run.p));
            refused(GuardRule::Refs, reference(name), GuardReason::RefChanged)
        }),
        ("a ticket branch with a lower-case ULID", |run| {
            let name = format!(
                "refs/heads/manyhands/ticket/{}",
                item_id(600, 4).to_string().to_lowercase()
            );
            run.returned.push((name.clone(), run.p));
            refused(GuardRule::Refs, reference(&name), GuardReason::RefChanged)
        }),
        ("one new ticket past the bound", |run| {
            let first = item_id(1500, 10);
            let second = item_id(1500, 11);
            let tip = run.new_ticket(&first);
            run.returned.push((ticket_branch(&first), tip));
            let tip = run.new_ticket(&second);
            run.returned.push((ticket_branch(&second), tip));
            Case {
                bounds: Bounds {
                    new_tickets: 1,
                    ..Bounds::DEFAULT
                },
                expected: Expected::Refused(
                    GuardRule::Refs,
                    reference(&ticket_branch(&second)),
                    GuardReason::TooManyTickets,
                    None,
                ),
            }
        }),
        ("a new commit whose parent object is gone", |run| {
            let work = |name: &'static str| (name, Some((&b"work\n"[..], REGULAR)));
            let middle = run.worker_commit(&[run.s], &[work("src/middle.txt")]);
            let tip = run.worker_commit(&[middle], &[work("src/tip.txt")]);
            run.returned = vec![(run.branch(), tip)];
            run.world.remove_object(middle);
            refused(
                GuardRule::Repository,
                GuardSubject::Object(middle),
                GuardReason::MissingObject,
            )
        }),
        ("a grafts file, before rule 2", |run| {
            run.world.plant("info/grafts", b"");
            run.returned.push(("refs/heads/a..b".into(), run.t));
            refused(
                GuardRule::Repository,
                GuardSubject::Repository,
                GuardReason::Grafts,
            )
        }),
        ("a clean run", |run| {
            let _ = run;
            passed(|run, pass| {
                let mut wrong = Vec::new();
                same(
                    &mut wrong,
                    "refs",
                    &pass.refs,
                    &BTreeMap::from([(run.branch(), run.t)]),
                );
                same(&mut wrong, "new commits", &pass.new_commits, &vec![run.t]);
                same(&mut wrong, "new tickets", &pass.new_tickets.len(), &0);
                wrong
            })
        }),
        ("T is S", |run| {
            run.returned = vec![(run.branch(), run.s)];
            passed(|_, pass| {
                let mut wrong = Vec::new();
                same(&mut wrong, "refs", &pass.refs.len(), &0);
                same(&mut wrong, "new commits", &pass.new_commits.len(), &0);
                wrong
            })
        }),
        ("T on the published branch, past S", |run| {
            let beyond = person_commit(run, run.s, "beyond.txt");
            run.world.set_ref(&run.published_branch(), beyond);
            run.returned = vec![(run.branch(), beyond)];
            passed(|_, pass| {
                let mut wrong = Vec::new();
                same(&mut wrong, "refs", &pass.refs.len(), &0);
                same(&mut wrong, "new commits", &pass.new_commits.len(), &0);
                wrong
            })
        }),
        ("a tag and a stash are ignored", |run| {
            let blob = run.world.repository.blob(b"not a commit").unwrap();
            run.returned.push(("refs/tags/x".into(), blob));
            run.returned.push(("refs/stash".into(), run.t));
            passed(|run, pass| {
                let mut wrong = Vec::new();
                same(
                    &mut wrong,
                    "refs",
                    &pass.refs,
                    &BTreeMap::from([(run.branch(), run.t)]),
                );
                wrong
            })
        }),
        ("a given ref the worker did not return", |run| {
            run.given.insert("refs/heads/main".into(), run.p);
            passed(|run, pass| {
                let mut wrong = Vec::new();
                same(&mut wrong, "new commits", &pass.new_commits, &vec![run.t]);
                wrong
            })
        }),
        ("a new ticket", |run| {
            let id = item_id(1500, 10);
            let tip = run.new_ticket(&id);
            run.returned.push((ticket_branch(&id), tip));
            passed(new_ticket_published)
        }),
        ("a new ticket at the bound", |run| {
            let id = item_id(1500, 10);
            let tip = run.new_ticket(&id);
            run.returned.push((ticket_branch(&id), tip));
            Case {
                bounds: Bounds {
                    new_tickets: 1,
                    ..Bounds::DEFAULT
                },
                expected: Expected::Passed(new_ticket_published),
            }
        }),
    ];
    check_rows(rows);
}

const FOLDER: u32 = 0o040000;

/// The one file the worker's commits add.
const WORK: Edit<'static> = ("src/work.txt", Some((b"work\n", REGULAR)));

/// A worker's commit on `parents` that makes `edits`, with `change` applied
/// to its spec, and the ticket branch's new tip.
fn tip(
    run: &mut Run,
    parents: &[Oid],
    edits: &[Edit<'_>],
    change: impl for<'a> FnOnce(CommitSpec<'a>) -> CommitSpec<'a>,
) -> Oid {
    let spec = change(run.worker_spec(parents, edits));
    let oid = run.world.commit(&spec);
    run.t = oid;
    run.returned = vec![(run.branch(), oid)];
    oid
}

/// The commits the run made: reachable from T and from no published ref.
fn runs_commits(run: &Run) -> Vec<Oid> {
    let mut walk = run.world.repository.revwalk().unwrap();
    walk.push(run.t).unwrap();
    walk.hide_glob("refs/remotes/*").unwrap();
    let mut commits: Vec<Oid> = walk.map(|oid| oid.unwrap()).collect();
    commits.sort();
    commits
}

/// The pass's new commits are exactly the run's, in ID order.
fn exactly_the_runs_commits(run: &Run, pass: &GuardPass) -> Vec<String> {
    let mut wrong = Vec::new();
    same(
        &mut wrong,
        "new commits",
        &pass.new_commits,
        &runs_commits(run),
    );
    wrong
}

/// Rule 1: the author and the committer are the worker's, a merge has at most
/// two parents that the run or the published history already holds, a
/// committer's time is inside the run, and every tree each new commit reaches
/// is well formed and within the bounds, an intermediate commit's included.
/// The run is the worker `implementer-1`, seconds 1000 to 2000.
#[test]
fn rule_1_new_commits() {
    let rows: Vec<Row> = vec![
        ("the author is Ada", |run| {
            let s = run.s;
            let t = tip(run, &[s], &[WORK], |spec| CommitSpec {
                author: PERSON,
                ..spec
            });
            refused(
                GuardRule::NewCommits,
                GuardSubject::Commit(t),
                GuardReason::AuthorNotWorker,
            )
        }),
        ("the committer is Ada", |run| {
            let s = run.s;
            let t = tip(run, &[s], &[WORK], |spec| CommitSpec {
                committer: PERSON,
                ..spec
            });
            refused(
                GuardRule::NewCommits,
                GuardSubject::Commit(t),
                GuardReason::CommitterNotWorker,
            )
        }),
        ("the worker's name with another address", |run| {
            let s = run.s;
            let t = tip(run, &[s], &[WORK], |spec| CommitSpec {
                author: (spec.author.0, "other@example.com"),
                ..spec
            });
            refused(
                GuardRule::NewCommits,
                GuardSubject::Commit(t),
                GuardReason::AuthorNotWorker,
            )
        }),
        ("three parents, each of them allowed", |run| {
            let (s, p) = (run.s, run.p);
            let mid = run.worker_commit(&[s], &[("src/mid.txt", Some((b"mid\n", REGULAR)))]);
            let t = tip(run, &[s, p, mid], &[WORK], |spec| spec);
            refused(
                GuardRule::NewCommits,
                GuardSubject::Commit(t),
                GuardReason::TooManyParents,
            )
        }),
        (
            "a merge of S with a commit of another ticket's published branch",
            |run| {
                let (s, p) = (run.s, run.p);
                let other = person_commit(run, p, "other.txt");
                run.world.set_ref(
                    &format!("refs/remotes/{REMOTE}/manyhands/ticket/{}", item_id(600, 5)),
                    other,
                );
                let t = tip(run, &[s, other], &[WORK], |spec| spec);
                refused(
                    GuardRule::NewCommits,
                    GuardSubject::Commit(t),
                    GuardReason::ParentNotAllowed,
                )
            },
        ),
        (
            "a merge of S with a commit of a published document branch",
            |run| {
                let (s, p) = (run.s, run.p);
                let other = person_commit(run, p, "other.txt");
                run.world.set_ref(
                    &format!(
                        "refs/remotes/{REMOTE}/manyhands/document/{}",
                        item_id(600, 6)
                    ),
                    other,
                );
                let t = tip(run, &[s, other], &[WORK], |spec| spec);
                refused(
                    GuardRule::NewCommits,
                    GuardSubject::Commit(t),
                    GuardReason::ParentNotAllowed,
                )
            },
        ),
        ("a commit time of 999", |run| {
            let s = run.s;
            let t = tip(run, &[s], &[WORK], |spec| CommitSpec {
                commit_time: 999,
                ..spec
            });
            refused(
                GuardRule::NewCommits,
                GuardSubject::Commit(t),
                GuardReason::TimeOutsideRun,
            )
        }),
        ("a commit time of 2001", |run| {
            let s = run.s;
            let t = tip(run, &[s], &[WORK], |spec| CommitSpec {
                commit_time: 2001,
                ..spec
            });
            refused(
                GuardRule::NewCommits,
                GuardSubject::Commit(t),
                GuardReason::TimeOutsideRun,
            )
        }),
        ("three new commits past a bound of 2", |run| {
            let s = run.s;
            let first = run.worker_commit(&[s], &[("src/one.txt", Some((b"one\n", REGULAR)))]);
            let second = run.worker_commit(&[first], &[("src/two.txt", Some((b"two\n", REGULAR)))]);
            tip(run, &[second], &[WORK], |spec| spec);
            Case {
                bounds: Bounds {
                    new_commits: 2,
                    ..Bounds::DEFAULT
                },
                expected: Expected::Refused(
                    GuardRule::NewCommits,
                    GuardSubject::Repository,
                    GuardReason::TooManyCommits,
                    None,
                ),
            }
        }),
        ("two new commits at a bound of 2", |run| {
            let s = run.s;
            let first = run.worker_commit(&[s], &[("src/one.txt", Some((b"one\n", REGULAR)))]);
            tip(run, &[first], &[WORK], |spec| spec);
            Case {
                bounds: Bounds {
                    new_commits: 2,
                    ..Bounds::DEFAULT
                },
                expected: Expected::Passed(exactly_the_runs_commits),
            }
        }),
        ("a new commit whose tree holds an unsorted subtree", |run| {
            let s = run.s;
            let blob = run.world.repository.blob(b"x").unwrap();
            let unsorted = run
                .world
                .raw_tree(&[(b"b", REGULAR, blob), (b"a", REGULAR, blob)], false);
            let root = run.world.raw_tree(&[(b"sub", FOLDER, unsorted)], true);
            tip(run, &[s], &[WORK], |spec| CommitSpec {
                tree: Some(root),
                ..spec
            });
            refused(
                GuardRule::Repository,
                GuardSubject::Object(unsorted),
                GuardReason::MalformedTree,
            )
        }),
        (
            "a .git folder in an intermediate commit, removed by the next",
            |run| {
                let s = run.s;
                let clean = run.world.repository.find_commit(run.t).unwrap().tree_id();
                let blob = run.world.repository.blob(b"x").unwrap();
                let empty = run.world.raw_tree(&[], true);
                let with_git = run
                    .world
                    .raw_tree(&[(b".git", FOLDER, empty), (b"x", REGULAR, blob)], true);
                let middle = run.world.commit(&CommitSpec {
                    tree: Some(with_git),
                    ..run.worker_spec(&[s], &[])
                });
                tip(run, &[middle], &[], |spec| CommitSpec {
                    tree: Some(clean),
                    ..spec
                });
                refused(
                    GuardRule::Repository,
                    GuardSubject::Object(with_git),
                    GuardReason::GitDirectory,
                )
            },
        ),
        (
            "ten new commits with distinct wide trees past an entries bound of 55",
            |run| {
                let mut parent = run.s;
                let mut trees = Vec::new();
                for number in 0..10 {
                    let tree = run.world.wide_tree(&format!("c{number}"), 10);
                    parent = run.world.commit(&CommitSpec {
                        tree: Some(tree),
                        ..run.worker_spec(&[parent], &[])
                    });
                    trees.push((parent, tree));
                }
                run.t = parent;
                run.returned = vec![(run.branch(), parent)];
                // Rule 1 reads the trees in the commits' ID order: the sixth
                // is the one that crosses 55.
                trees.sort();
                Case {
                    bounds: Bounds {
                        entries_in_all: 55,
                        ..Bounds::DEFAULT
                    },
                    expected: Expected::Refused(
                        GuardRule::Repository,
                        GuardSubject::Object(trees[5].1),
                        GuardReason::TooLarge,
                        None,
                    ),
                }
            },
        ),
        ("an author time of 999 with a commit time of 1500", |run| {
            let s = run.s;
            tip(run, &[s], &[WORK], |spec| CommitSpec {
                author_time: 999,
                ..spec
            });
            passed(exactly_the_runs_commits)
        }),
        ("commit times of exactly 1000 and 2000", |run| {
            let s = run.s;
            let first = run.world.commit(&CommitSpec {
                commit_time: 1000,
                ..run.worker_spec(&[s], &[("src/one.txt", Some((b"one\n", REGULAR)))])
            });
            tip(run, &[first], &[WORK], |spec| CommitSpec {
                commit_time: 2000,
                ..spec
            });
            passed(exactly_the_runs_commits)
        }),
        ("a merge of a published primary commit", |run| {
            let (s, p) = (run.s, run.p);
            tip(run, &[s, p], &[WORK], |spec| spec);
            passed(exactly_the_runs_commits)
        }),
        (
            "a merge of a person's published commit with a commit time of 3000",
            |run| {
                let (s, p) = (run.s, run.p);
                let later = run.world.commit(&CommitSpec {
                    author_time: 3000,
                    commit_time: 3000,
                    message: b"later",
                    parents: &[p],
                    base: Some(p),
                    edits: &[("later.txt", Some((b"person\n", REGULAR)))],
                    ..CommitSpec::default()
                });
                run.world
                    .set_ref(&format!("refs/remotes/{REMOTE}/main"), later);
                tip(
                    run,
                    &[s, later],
                    &[WORK, ("later.txt", Some((b"person\n", REGULAR)))],
                    |spec| spec,
                );
                passed(exactly_the_runs_commits)
            },
        ),
        ("a clean run of two commits", |run| {
            let s = run.s;
            let first = run.worker_commit(&[s], &[("src/one.txt", Some((b"one\n", REGULAR)))]);
            tip(run, &[first], &[WORK], |spec| spec);
            passed(exactly_the_runs_commits)
        }),
    ];
    check_rows(rows);
}

/// Runs each row on a fresh clean run, with the bounds it names.
fn check_rows(rows: Vec<Row>) {
    let mut wrong = Vec::new();
    for (label, setup) in rows {
        let mut run = Run::new();
        let case = setup(&mut run);
        let repository = run.world.reopen();
        let result = guard_with(&repository, &run.input(), &case.bounds);
        match (case.expected, result) {
            (Expected::Refused(rule, subject, reason, text), Err(refusal)) => {
                let expected = (rule, subject, reason);
                let actual = (refusal.rule, refusal.subject.clone(), refusal.reason);
                if actual != expected {
                    wrong.push(format!("{label}: {actual:?}, expected {expected:?}"));
                }
                if let Some(text) = text
                    && refusal.to_string() != text
                {
                    wrong.push(format!(
                        "{label}: text {:?}, expected {text:?}",
                        refusal.to_string()
                    ));
                }
            }
            (Expected::Passed(check), Ok(pass)) => {
                wrong.extend(
                    check(&run, &pass)
                        .into_iter()
                        .map(|line| format!("{label}: {line}")),
                );
            }
            (Expected::Refused(rule, subject, reason, _), Ok(pass)) => {
                wrong.push(format!(
                    "{label}: passed {pass:?}, expected {rule:?} {subject:?} {reason:?}"
                ));
            }
            (Expected::Passed(_), Err(refusal)) => {
                wrong.push(format!("{label}: refused {refusal}, expected a pass"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The new ticket `item_id(1500, 10)` is listed and published, beside the
/// ticket's own branch.
fn new_ticket_published(run: &Run, pass: &GuardPass) -> Vec<String> {
    let id = item_id(1500, 10);
    let name = ticket_branch(&id);
    let mut wrong = Vec::new();
    same(&mut wrong, "new tickets", &pass.new_tickets, &vec![id]);
    same(
        &mut wrong,
        "its ref",
        &pass.refs.get(&name),
        &run.returned.last().map(|(_, tip)| tip),
    );
    same(
        &mut wrong,
        "the ticket's ref",
        &pass.refs.get(&run.branch()),
        &Some(&run.t),
    );
    wrong
}
