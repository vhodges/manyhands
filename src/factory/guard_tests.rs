use std::{collections::BTreeMap, fmt::Debug};

use git2::Oid;

use super::{
    GuardPass, GuardReason, GuardRule, GuardSubject,
    guard::{agent_changes, guard_with},
    history::{Bounds, HistoryProblem, Reader, merge_base, snapshot},
    history_fixture::{
        CommitSpec, Edit, PERSON, REGULAR, REMOTE, Run, comment_path, comment_text, document_text,
        item_id, ticket_branch, ticket_path, ticket_text, workflow_without_priority,
    },
};
use crate::canonical::ItemId;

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

/// A published commit by a person on `parent`, at second 600, that makes
/// `edits`; its message tells two such commits apart.
fn published(run: &Run, parent: Oid, message: &str, edits: &[Edit<'_>]) -> Oid {
    run.world.commit(&CommitSpec {
        author_time: 600,
        commit_time: 600,
        message: message.as_bytes(),
        parents: &[parent],
        base: Some(parent),
        edits,
        ..CommitSpec::default()
    })
}

/// Makes `s` the commit the worker was given, published on the ticket's
/// branch.
fn give(run: &mut Run, s: Oid) {
    run.s = s;
    run.world.set_ref(&run.published_branch(), s);
    run.given.insert(run.branch(), s);
}

/// Makes `p` the published primary.
fn publish_primary(run: &mut Run, p: Oid) {
    run.p = p;
    run.world
        .set_ref(&format!("refs/remotes/{REMOTE}/{}", run.primary), p);
}

/// The ticket's `ticket.md` at `status`, as an edit.
fn ticket_edit(run: &Run, status: &str) -> (String, Vec<u8>) {
    (
        ticket_path(&run.ticket),
        ticket_text(&run.ticket, status).into_bytes(),
    )
}

/// The agent's changes (K-6) of the run as it stands: B is the merge base of
/// T and the published primary, M that of S and B, each snapshot taken once.
fn changes(run: &Run) -> Result<Vec<String>, HistoryProblem> {
    let repository = run.world.reopen();
    let reader = Reader::new(&repository, Bounds::DEFAULT);
    let primary = format!("refs/remotes/{REMOTE}/{}", run.primary);
    let p = repository.refname_to_id(&primary).unwrap();
    let b = merge_base(&reader, run.t, p)?;
    let m = merge_base(&reader, run.s, b)?;
    let s = snapshot(&reader, run.s)?;
    let t = snapshot(&reader, run.t)?;
    let b = snapshot(&reader, b)?;
    let m = snapshot(&reader, m)?;
    Ok(agent_changes(&s, &t, &b, &m)
        .into_iter()
        .map(|path| String::from_utf8(path).unwrap())
        .collect())
}

/// Rule 3's changes of the agent (K-6, decision 5): the paths where T differs
/// from E, the merge of S and the primary's base B over their base M, or E is
/// a conflict. Each row is a whole run, built as a clean one is: a published
/// ticket branch, the worker's tip on it.
#[test]
fn the_agents_changes() {
    const README: Edit<'static> = ("README.md", Some((b"readme\n", REGULAR)));
    type Changes = (&'static str, fn(&mut Run) -> Vec<String>);
    let rows: Vec<Changes> = vec![
        ("a clean run adds its file", |run| {
            let _ = run;
            vec!["src/work.txt".to_owned()]
        }),
        ("a run that changes only the ticket's ticket.md", |run| {
            let (path, text) = ticket_edit(run, "waiting");
            tip(run, &[run.s], &[(&path, Some((&text, REGULAR)))], |spec| {
                spec
            });
            vec![path]
        }),
        (
            "a newer published primary taken in is not the agent's",
            |run| {
                let primary = published(
                    run,
                    run.p,
                    "newer",
                    &[
                        (".manyhands/config.toml", Some((b"[a]\n", REGULAR))),
                        ("src/lib.rs", Some((b"// lib\n", REGULAR))),
                    ],
                );
                publish_primary(run, primary);
                tip(
                    run,
                    &[run.s, primary],
                    &[
                        (".manyhands/config.toml", Some((b"[a]\n", REGULAR))),
                        ("src/lib.rs", Some((b"// lib\n", REGULAR))),
                        ("src/work.txt", Some((b"work\n", REGULAR))),
                    ],
                    |spec| spec,
                );
                vec!["src/work.txt".to_owned()]
            },
        ),
        ("an ours merge keeping S's config.toml", |run| {
            let (path, text) = ticket_edit(run, "implementing");
            let base = published(
                run,
                run.p,
                "base",
                &[(".manyhands/config.toml", Some((b"base\n", REGULAR)))],
            );
            let ours = published(run, base, "ours", &[(&path, Some((&text, REGULAR)))]);
            let theirs = published(
                run,
                base,
                "theirs",
                &[(".manyhands/config.toml", Some((b"theirs\n", REGULAR)))],
            );
            give(run, ours);
            publish_primary(run, theirs);
            tip(run, &[ours, theirs], &[], |spec| spec);
            vec![".manyhands/config.toml".to_owned()]
        }),
        ("a T that reverts the ticket's own change", |run| {
            let own = published(
                run,
                run.s,
                "own",
                &[("README.md", Some((b"edited\n", REGULAR)))],
            );
            give(run, own);
            tip(run, &[own], &[README], |spec| spec);
            vec!["README.md".to_owned()]
        }),
        ("a conflict resolved with S's version", |run| {
            let ours = published(
                run,
                run.s,
                "ours",
                &[("README.md", Some((b"ours\n", REGULAR)))],
            );
            let theirs = published(
                run,
                run.p,
                "theirs",
                &[("README.md", Some((b"theirs\n", REGULAR)))],
            );
            give(run, ours);
            publish_primary(run, theirs);
            tip(run, &[ours, theirs], &[], |spec| spec);
            vec!["README.md".to_owned()]
        }),
        ("a conflict resolved with the primary's version", |run| {
            let ours = published(
                run,
                run.s,
                "ours",
                &[("README.md", Some((b"ours\n", REGULAR)))],
            );
            let theirs = published(
                run,
                run.p,
                "theirs",
                &[("README.md", Some((b"theirs\n", REGULAR)))],
            );
            give(run, ours);
            publish_primary(run, theirs);
            tip(
                run,
                &[ours, theirs],
                &[("README.md", Some((b"theirs\n", REGULAR)))],
                |spec| spec,
            );
            vec!["README.md".to_owned()]
        }),
        ("a file a against a folder a/b, the file kept", |run| {
            let file = published(run, run.s, "file", &[("a", Some((b"file\n", REGULAR)))]);
            let folder = published(
                run,
                run.p,
                "folder",
                &[("a/b", Some((b"folder\n", REGULAR)))],
            );
            give(run, file);
            publish_primary(run, folder);
            tip(run, &[file, folder], &[], |spec| spec);
            vec!["a".to_owned(), "a/b".to_owned()]
        }),
        ("a file a against a folder a/b, the folder kept", |run| {
            let file = published(run, run.s, "file", &[("a", Some((b"file\n", REGULAR)))]);
            let folder = published(
                run,
                run.p,
                "folder",
                &[("a/b", Some((b"folder\n", REGULAR)))],
            );
            give(run, file);
            publish_primary(run, folder);
            tip(
                run,
                &[file, folder],
                &[("a", None), ("a/b", Some((b"folder\n", REGULAR)))],
                |spec| spec,
            );
            vec!["a".to_owned(), "a/b".to_owned()]
        }),
        ("M and S file a, B folder a/b, T the folder", |run| {
            let base = published(run, run.p, "base", &[("a", Some((b"file\n", REGULAR)))]);
            let (path, text) = ticket_edit(run, "implementing");
            let ours = published(run, base, "ours", &[(&path, Some((&text, REGULAR)))]);
            let theirs = published(
                run,
                base,
                "theirs",
                &[("a", None), ("a/b", Some((b"folder\n", REGULAR)))],
            );
            give(run, ours);
            publish_primary(run, theirs);
            tip(
                run,
                &[ours, theirs],
                &[("a", None), ("a/b", Some((b"folder\n", REGULAR)))],
                |spec| spec,
            );
            vec!["a".to_owned(), "a/b".to_owned()]
        }),
        ("M and B file a, S folder a/b, T the folder", |run| {
            let base = published(run, run.p, "base", &[("a", Some((b"file\n", REGULAR)))]);
            let (path, text) = ticket_edit(run, "implementing");
            let ours = published(
                run,
                base,
                "ours",
                &[
                    (&path, Some((&text, REGULAR))),
                    ("a", None),
                    ("a/b", Some((b"folder\n", REGULAR))),
                ],
            );
            let theirs = published(run, base, "theirs", &[("c", Some((b"c\n", REGULAR)))]);
            give(run, ours);
            publish_primary(run, theirs);
            tip(
                run,
                &[ours, theirs],
                &[("c", Some((b"c\n", REGULAR)))],
                |spec| spec,
            );
            vec!["a".to_owned(), "a/b".to_owned()]
        }),
        ("S changed file a, B folder a/b, T the folder", |run| {
            let base = published(run, run.p, "base", &[("a", Some((b"file\n", REGULAR)))]);
            let (path, text) = ticket_edit(run, "implementing");
            let ours = published(
                run,
                base,
                "ours",
                &[
                    (&path, Some((&text, REGULAR))),
                    ("a", Some((b"changed\n", REGULAR))),
                ],
            );
            let theirs = published(
                run,
                base,
                "theirs",
                &[("a", None), ("a/b", Some((b"folder\n", REGULAR)))],
            );
            give(run, ours);
            publish_primary(run, theirs);
            tip(
                run,
                &[ours, theirs],
                &[("a", None), ("a/b", Some((b"folder\n", REGULAR)))],
                |spec| spec,
            );
            vec!["a".to_owned(), "a/b".to_owned()]
        }),
        ("S folder a/b, B file a, T the folder", |run| {
            let folder = published(
                run,
                run.s,
                "folder",
                &[("a/b", Some((b"folder\n", REGULAR)))],
            );
            let file = published(run, run.p, "file", &[("a", Some((b"file\n", REGULAR)))]);
            give(run, folder);
            publish_primary(run, file);
            tip(run, &[folder, file], &[], |spec| spec);
            vec!["a".to_owned(), "a/b".to_owned()]
        }),
    ];
    let mut wrong = Vec::new();
    for (label, setup) in rows {
        let mut run = Run::new();
        let expected = setup(&mut run);
        let actual = changes(&run);
        same(&mut wrong, label, actual, Ok(expected));
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Rule 3's merge bases and rule 6's names, as the whole guard answers them:
/// a ticket branch with no merge base with the primary, a criss-cross, and the
/// paths rule 6 refuses, each the path the subject; and what passes beside
/// them.
#[test]
fn rule_3_and_rule_6() {
    let rows: Vec<Row> = vec![
        ("a ticket branch unrelated to the primary", |run| {
            let (path, text) = ticket_edit(run, "implementing");
            let root = run.world.commit(&CommitSpec {
                author_time: 600,
                commit_time: 600,
                message: b"unrelated",
                edits: &[(&path, Some((&text, REGULAR)))],
                ..CommitSpec::default()
            });
            give(run, root);
            let t = tip(run, &[root], &[WORK], |spec| spec);
            refused(
                GuardRule::Origin,
                GuardSubject::Commit(t),
                GuardReason::NoMergeBase,
            )
        }),
        ("a criss-cross between the ticket and the primary", |run| {
            let root = run.world.commit(&CommitSpec {
                message: b"root",
                ..CommitSpec::default()
            });
            let x = published(run, root, "x", &[("x.txt", Some((b"x\n", REGULAR)))]);
            let y = published(run, root, "y", &[("y.txt", Some((b"y\n", REGULAR)))]);
            let first = run.world.commit(&CommitSpec {
                message: b"first",
                parents: &[x, y],
                base: Some(x),
                ..CommitSpec::default()
            });
            let second = run.world.commit(&CommitSpec {
                message: b"second",
                parents: &[y, x],
                base: Some(y),
                ..CommitSpec::default()
            });
            let (path, text) = ticket_edit(run, "implementing");
            let given = published(run, first, "given", &[(&path, Some((&text, REGULAR)))]);
            give(run, given);
            publish_primary(run, second);
            let t = tip(run, &[given], &[WORK], |spec| spec);
            refused(
                GuardRule::Origin,
                GuardSubject::Commit(t),
                GuardReason::SeveralMergeBases,
            )
        }),
        ("a new Src folder beside src", |run| {
            let s = run.s;
            tip(
                run,
                &[s],
                &[
                    ("src/y.rs", Some((b"y\n", REGULAR))),
                    ("Src/x.rs", Some((b"x\n", REGULAR))),
                ],
                |spec| spec,
            );
            refused(
                GuardRule::Paths,
                GuardSubject::Path("src".to_owned()),
                GuardReason::FoldsAlike,
            )
        }),
        ("a new A.rs beside a.rs below the root", |run| {
            let s = run.s;
            tip(
                run,
                &[s],
                &[
                    ("src/a.rs", Some((b"a\n", REGULAR))),
                    ("src/A.rs", Some((b"A\n", REGULAR))),
                ],
                |spec| spec,
            );
            refused(
                GuardRule::Paths,
                GuardSubject::Path("src/a.rs".to_owned()),
                GuardReason::FoldsAlike,
            )
        }),
        (".Manyhands beside .manyhands", |run| {
            let s = run.s;
            tip(
                run,
                &[s],
                &[(".Manyhands/config.toml", Some((b"x\n", REGULAR)))],
                |spec| spec,
            );
            refused(
                GuardRule::Paths,
                GuardSubject::Path(".Manyhands".to_owned()),
                GuardReason::ManyhandsAlias,
            )
        }),
        ("MANYHA~1 with a ticket in it", |run| {
            let (path, text) = ticket_edit(run, "implementing");
            let s = run.s;
            tip(
                run,
                &[s],
                &[(
                    &format!("MANYHA~1{}", &path[".manyhands".len()..]),
                    Some((&text, REGULAR)),
                )],
                |spec| spec,
            );
            refused(
                GuardRule::Paths,
                GuardSubject::Path("MANYHA~1".to_owned()),
                GuardReason::ManyhandsAlias,
            )
        }),
        ("a short-name shape at the root", |run| {
            let s = run.s;
            tip(
                run,
                &[s],
                &[("ABCDEF~1", Some((b"x\n", REGULAR)))],
                |spec| spec,
            );
            refused(
                GuardRule::Paths,
                GuardSubject::Path("ABCDEF~1".to_owned()),
                GuardReason::ShortName,
            )
        }),
        ("a short-name shape below the root passes", |run| {
            let s = run.s;
            tip(
                run,
                &[s],
                &[("src/abcdef~1", Some((b"x\n", REGULAR)))],
                |spec| spec,
            );
            passed(exactly_the_runs_commits)
        }),
        ("a newer primary taken in passes", |run| {
            let primary = published(
                run,
                run.p,
                "newer",
                &[
                    (".manyhands/config.toml", Some((b"[a]\n", REGULAR))),
                    ("src/lib.rs", Some((b"// lib\n", REGULAR))),
                ],
            );
            publish_primary(run, primary);
            tip(
                run,
                &[run.s, primary],
                &[
                    (".manyhands/config.toml", Some((b"[a]\n", REGULAR))),
                    ("src/lib.rs", Some((b"// lib\n", REGULAR))),
                    WORK,
                ],
                |spec| spec,
            );
            passed(exactly_the_runs_commits)
        }),
    ];
    check_rows(rows);
}

const EXECUTABLE: u32 = 0o100755;
const LINK: u32 = 0o120000;

/// A conforming ticket file for the run's ticket at `status`, with the lines
/// `extra` among its front matter.
fn ticket_with(run: &Run, status: &str, extra: &str) -> String {
    ticket_text(&run.ticket, status).replacen(
        "manyhands_kind: ticket\n",
        &format!("manyhands_kind: ticket\n{extra}"),
        1,
    )
}

/// Makes a published commit on the primary the commit the worker was given:
/// its `ticket.md` is `ticket` at `mode`, and it makes `edits` besides.
fn given_with(run: &mut Run, ticket: &str, mode: u32, edits: &[Edit<'_>]) -> Oid {
    let path = ticket_path(&run.ticket);
    let mut all: Vec<Edit<'_>> = vec![(&path, Some((ticket.as_bytes(), mode)))];
    all.extend_from_slice(edits);
    let s = published(run, run.p, "given", &all);
    give(run, s);
    s
}

/// The worker's tip on S whose `ticket.md` is `text`, with `WORK` beside it.
fn ticket_tip(run: &mut Run, text: &str) -> Oid {
    let (s, path) = (run.s, ticket_path(&run.ticket));
    tip(
        run,
        &[s],
        &[(&path, Some((text.as_bytes(), REGULAR))), WORK],
        |spec| spec,
    )
}

/// A refusal under rule 4 about `path`.
fn manyhands(path: &str, reason: GuardReason) -> Case {
    refused(
        GuardRule::Manyhands,
        GuardSubject::Path(path.to_owned()),
        reason,
    )
}

/// A comment of the run's ticket: its ID, path and text.
struct Comment {
    id: ItemId,
    path: String,
    text: String,
}

/// The comment `item_id(seconds, number)` on the run's ticket, by `by` at
/// second `at`, answering `parent`.
fn comment(
    run: &Run,
    (seconds, number): (i64, u128),
    parent: Option<&ItemId>,
    at: i64,
    by: &str,
) -> Comment {
    let id = item_id(seconds, number);
    Comment {
        path: comment_path(&run.ticket, &id),
        text: comment_text(&id, &run.ticket, parent, at, by),
        id,
    }
}

impl Comment {
    fn edit(&self) -> Edit<'_> {
        (&self.path, Some((self.text.as_bytes(), REGULAR)))
    }
}

/// The worker's comment `item_id(1500, number)`, written inside the run.
fn by_worker(run: &Run, number: u128) -> Comment {
    comment(run, (1500, number), None, 1500, &run.worker.text())
}

/// The text of a ticket file of exactly `size` bytes.
fn ticket_of_size(run: &Run, size: usize) -> String {
    let mut text = ticket_text(&run.ticket, "implementing");
    while text.len() < size {
        text.push('x');
    }
    text
}

/// The pass reports what the ticket's status was and became.
fn statuses(pass: &GuardPass, began: &str, status: &str) -> Vec<String> {
    let mut wrong = Vec::new();
    same(&mut wrong, "began", pass.began.as_str(), began);
    same(&mut wrong, "status", pass.status.as_str(), status);
    wrong
}

fn stays_implementing(run: &Run, pass: &GuardPass) -> Vec<String> {
    let mut wrong = exactly_the_runs_commits(run, pass);
    wrong.extend(statuses(pass, "implementing", "implementing"));
    wrong
}

fn becomes_review_ready(run: &Run, pass: &GuardPass) -> Vec<String> {
    let mut wrong = exactly_the_runs_commits(run, pass);
    wrong.extend(statuses(pass, "implementing", "review_ready"));
    wrong
}

/// The blob `bytes` would be.
fn blob_of(bytes: &[u8]) -> Oid {
    Oid::hash_object(git2::ObjectType::Blob, bytes).unwrap()
}

/// Rule 4, under `.manyhands/`: the ticket's own file keeps what the agent
/// may not change, its status is S's or one the agent may set, and the only
/// other changes are new comments by the worker, inside the run, with IDs
/// nobody knows. S's status is `implementing`; the agent may set
/// `implementing`, `waiting` and `review_ready`.
#[test]
fn rule_4_manyhands() {
    let rows: Vec<Row> = vec![
        // What passes.
        ("a changed title, body, type and deps", |run| {
            let text = ticket_with(
                run,
                "implementing",
                &format!("deps: [{}]\n", item_id(400, 2)),
            )
            .replace("title: A ticket", "title: Another title")
            .replace("type: task", "type: bug")
            .replace("The body.", "A new body.");
            ticket_tip(run, &text);
            passed(stays_implementing)
        }),
        ("the status review_ready", |run| {
            let text = ticket_text(&run.ticket, "review_ready");
            ticket_tip(run, &text);
            passed(becomes_review_ready)
        }),
        ("queue: null where S has no queue", |run| {
            let text = ticket_with(run, "implementing", "queue: null\n");
            ticket_tip(run, &text);
            passed(stays_implementing)
        }),
        ("a ticket file of exactly 256 KiB", |run| {
            let text = ticket_of_size(run, 256 * 1024);
            ticket_tip(run, &text);
            passed(stays_implementing)
        }),
        (
            "a new comment by the worker answering an existing one",
            |run| {
                let before = comment(run, (550, 1), None, 550, "Ada <ada@example.com>");
                let ticket = ticket_text(&run.ticket, "implementing");
                let s = given_with(run, &ticket, REGULAR, &[before.edit()]);
                let reply = comment(run, (1500, 1), Some(&before.id), 1500, &run.worker.text());
                tip(run, &[s], &[reply.edit(), WORK], |spec| spec);
                passed(stays_implementing)
            },
        ),
        (
            "T merges an older primary commit while the primary changed config.toml since",
            |run| {
                // B is the merge base of T and the published primary, which is
                // `p1` here: the later change to the configuration is not the
                // agent's to have taken in.
                let p1 = published(
                    run,
                    run.p,
                    "p1",
                    &[("src/lib.rs", Some((b"// lib\n", REGULAR)))],
                );
                let p2 = published(
                    run,
                    p1,
                    "p2",
                    &[(".manyhands/config.toml", Some((b"[a]\n", REGULAR)))],
                );
                publish_primary(run, p2);
                tip(
                    run,
                    &[run.s, p1],
                    &[("src/lib.rs", Some((b"// lib\n", REGULAR))), WORK],
                    |spec| spec,
                );
                passed(stays_implementing)
            },
        ),
        ("new comments at the new-comments bound", |run| {
            let (one, two) = (by_worker(run, 1), by_worker(run, 2));
            let s = run.s;
            tip(run, &[s], &[one.edit(), two.edit()], |spec| spec);
            Case {
                bounds: Bounds {
                    new_comments: 2,
                    ..Bounds::DEFAULT
                },
                expected: Expected::Passed(stays_implementing),
            }
        }),
        (
            "new comments whose bytes are at the parsed-bytes bound",
            |run| {
                let (one, two) = (by_worker(run, 1), by_worker(run, 2));
                let bytes = one.text.len() + two.text.len();
                let s = run.s;
                tip(run, &[s], &[one.edit(), two.edit()], |spec| spec);
                Case {
                    bounds: Bounds {
                        parsed_bytes: bytes,
                        ..Bounds::DEFAULT
                    },
                    expected: Expected::Passed(stays_implementing),
                }
            },
        ),
        // The ticket's own file.
        ("S's ticket.md does not parse", |run| {
            given_with(run, "not a ticket\n", REGULAR, &[]);
            let s = run.s;
            tip(run, &[s], &[WORK], |spec| spec);
            manyhands(&ticket_path(&run.ticket), GuardReason::TicketUnreadable)
        }),
        ("S's ticket.md is executable", |run| {
            let text = ticket_text(&run.ticket, "implementing");
            given_with(run, &text, EXECUTABLE, &[]);
            let s = run.s;
            tip(run, &[s], &[WORK], |spec| spec);
            manyhands(&ticket_path(&run.ticket), GuardReason::TicketUnreadable)
        }),
        ("T's ticket.md removed", |run| {
            let (s, path) = (run.s, ticket_path(&run.ticket));
            tip(run, &[s], &[(&path, None), WORK], |spec| spec);
            manyhands(&path, GuardReason::TicketNotRegular)
        }),
        ("T's ticket.md a symbolic link", |run| {
            let (s, path) = (run.s, ticket_path(&run.ticket));
            tip(
                run,
                &[s],
                &[(&path, Some((b"target", LINK))), WORK],
                |spec| spec,
            );
            manyhands(&path, GuardReason::TicketNotRegular)
        }),
        ("T's ticket.md executable", |run| {
            let (s, path) = (run.s, ticket_path(&run.ticket));
            let text = ticket_text(&run.ticket, "implementing");
            tip(
                run,
                &[s],
                &[(&path, Some((text.as_bytes(), EXECUTABLE))), WORK],
                |spec| spec,
            );
            manyhands(&path, GuardReason::TicketNotRegular)
        }),
        ("T's ticket.md of 257 KiB", |run| {
            let text = ticket_of_size(run, 257 * 1024);
            ticket_tip(run, &text);
            refused(
                GuardRule::Repository,
                GuardSubject::Object(blob_of(text.as_bytes())),
                GuardReason::TooLarge,
            )
        }),
        ("T's ticket.md without a title", |run| {
            let text = ticket_text(&run.ticket, "implementing").replace("title: A ticket\n", "");
            ticket_tip(run, &text);
            manyhands(&ticket_path(&run.ticket), GuardReason::TicketNotConforming)
        }),
        ("a priority that is not a number", |run| {
            run.workflow = workflow_without_priority();
            let text = ticket_with(run, "implementing", "priority: high\n");
            ticket_tip(run, &text);
            manyhands(&ticket_path(&run.ticket), GuardReason::FieldProblem)
        }),
        ("a queue that is not a name", |run| {
            run.workflow = workflow_without_priority();
            let text = ticket_with(run, "implementing", "queue: 7\n");
            ticket_tip(run, &text);
            manyhands(&ticket_path(&run.ticket), GuardReason::FieldProblem)
        }),
        ("a worker without worker_since", |run| {
            run.workflow = workflow_without_priority();
            let text = ticket_with(run, "implementing", "worker: Bo <bo@example.com>\n");
            ticket_tip(run, &text);
            manyhands(&ticket_path(&run.ticket), GuardReason::FieldProblem)
        }),
        ("the reserved priority changed", |run| {
            let before = ticket_with(run, "implementing", "priority: 1\n");
            given_with(run, &before, REGULAR, &[]);
            let text = ticket_with(run, "implementing", "priority: 2\n");
            ticket_tip(run, &text);
            manyhands(&ticket_path(&run.ticket), GuardReason::ReservedFieldChanged)
        }),
        ("an unreserved priority changed", |run| {
            run.workflow = workflow_without_priority();
            let before = ticket_with(run, "implementing", "priority: 1\n");
            given_with(run, &before, REGULAR, &[]);
            let text = ticket_with(run, "implementing", "priority: 2\n");
            ticket_tip(run, &text);
            passed(stays_implementing)
        }),
        ("the assignee changed", |run| {
            let before = ticket_with(run, "implementing", "assignee: Ada <ada@example.com>\n");
            given_with(run, &before, REGULAR, &[]);
            let text = ticket_with(run, "implementing", "assignee: Bo <bo@example.com>\n");
            ticket_tip(run, &text);
            manyhands(&ticket_path(&run.ticket), GuardReason::ReservedFieldChanged)
        }),
        ("the slug changed", |run| {
            let before = ticket_with(run, "implementing", "slug: vh-aaaaa\n");
            given_with(run, &before, REGULAR, &[]);
            let text = ticket_with(run, "implementing", "slug: vh-bbbbb\n");
            ticket_tip(run, &text);
            manyhands(&ticket_path(&run.ticket), GuardReason::ReservedFieldChanged)
        }),
        ("closed_at and closed_by added", |run| {
            let text = ticket_with(
                run,
                "implementing",
                "closed_at: 1970-01-01T00:25:00Z\nclosed_by: Ada <ada@example.com>\n",
            );
            ticket_tip(run, &text);
            manyhands(&ticket_path(&run.ticket), GuardReason::ReservedFieldChanged)
        }),
        ("the status review_passed", |run| {
            let text = ticket_text(&run.ticket, "review_passed");
            ticket_tip(run, &text);
            manyhands(&ticket_path(&run.ticket), GuardReason::StatusNotAllowed)
        }),
        ("the status merge_approved", |run| {
            let text = ticket_text(&run.ticket, "merge_approved");
            ticket_tip(run, &text);
            manyhands(&ticket_path(&run.ticket), GuardReason::StatusNotAllowed)
        }),
        // Everything else under `.manyhands/`.
        ("the configuration", |run| {
            let s = run.s;
            tip(
                run,
                &[s],
                &[(".manyhands/config.toml", Some((b"[a]\n", REGULAR)))],
                |spec| spec,
            );
            manyhands(".manyhands/config.toml", GuardReason::OutsideTheTicket)
        }),
        ("the workflow", |run| {
            let s = run.s;
            tip(
                run,
                &[s],
                &[(".manyhands/factory/workflow.toml", Some((b"x\n", REGULAR)))],
                |spec| spec,
            );
            manyhands(
                ".manyhands/factory/workflow.toml",
                GuardReason::OutsideTheTicket,
            )
        }),
        ("another ticket's ticket.md", |run| {
            let other = item_id(1500, 20);
            let path = ticket_path(&other);
            let text = ticket_text(&other, "open");
            let s = run.s;
            tip(
                run,
                &[s],
                &[(&path, Some((text.as_bytes(), REGULAR)))],
                |spec| spec,
            );
            manyhands(&path, GuardReason::OutsideTheTicket)
        }),
        ("another ticket's comment", |run| {
            let other = item_id(1500, 20);
            let id = item_id(1500, 21);
            let path = comment_path(&other, &id);
            let text = comment_text(&id, &other, None, 1500, &run.worker.text());
            let s = run.s;
            tip(
                run,
                &[s],
                &[(&path, Some((text.as_bytes(), REGULAR)))],
                |spec| spec,
            );
            manyhands(&path, GuardReason::OutsideTheTicket)
        }),
        (
            "a file in the ticket's comment folder that is not a comment",
            |run| {
                let path = format!(".manyhands/comments/{}/notes.txt", run.ticket);
                let s = run.s;
                tip(run, &[s], &[(&path, Some((b"notes\n", REGULAR)))], |spec| {
                    spec
                });
                manyhands(&path, GuardReason::OutsideTheTicket)
            },
        ),
        ("an ours merge dropping a change to config.toml", |run| {
            let newer = published(
                run,
                run.p,
                "newer",
                &[(".manyhands/config.toml", Some((b"[a]\n", REGULAR)))],
            );
            publish_primary(run, newer);
            tip(run, &[run.s, newer], &[WORK], |spec| spec);
            manyhands(".manyhands/config.toml", GuardReason::OutsideTheTicket)
        }),
        // Comments.
        ("an existing comment edited", |run| {
            let before = comment(run, (550, 1), None, 550, "Ada <ada@example.com>");
            let ticket = ticket_text(&run.ticket, "implementing");
            let s = given_with(run, &ticket, REGULAR, &[before.edit()]);
            let edited = format!("{}more\n", before.text);
            tip(
                run,
                &[s],
                &[(&before.path, Some((edited.as_bytes(), REGULAR)))],
                |spec| spec,
            );
            manyhands(&before.path, GuardReason::CommentChanged)
        }),
        ("an existing comment removed", |run| {
            let before = comment(run, (550, 1), None, 550, "Ada <ada@example.com>");
            let ticket = ticket_text(&run.ticket, "implementing");
            let s = given_with(run, &ticket, REGULAR, &[before.edit()]);
            tip(run, &[s], &[(&before.path, None), WORK], |spec| spec);
            manyhands(&before.path, GuardReason::CommentChanged)
        }),
        (
            "an ours merge dropping a comment the primary added",
            |run| {
                let added = comment(run, (550, 2), None, 550, "Ada <ada@example.com>");
                let newer = published(run, run.p, "newer", &[added.edit()]);
                publish_primary(run, newer);
                tip(run, &[run.s, newer], &[WORK], |spec| spec);
                manyhands(&added.path, GuardReason::CommentChanged)
            },
        ),
        ("a new comment that is a symbolic link", |run| {
            let new = by_worker(run, 1);
            let s = run.s;
            tip(run, &[s], &[(&new.path, Some((b"target", LINK)))], |spec| {
                spec
            });
            manyhands(&new.path, GuardReason::CommentNotRegular)
        }),
        ("a new comment answering what is not a comment", |run| {
            let stranger = item_id(550, 8);
            let new = comment(run, (1500, 1), Some(&stranger), 1500, &run.worker.text());
            let s = run.s;
            tip(run, &[s], &[new.edit()], |spec| spec);
            manyhands(&new.path, GuardReason::CommentNotConforming)
        }),
        ("a new comment by a person", |run| {
            let new = comment(run, (1500, 1), None, 1500, "Ada <ada@example.com>");
            let s = run.s;
            tip(run, &[s], &[new.edit()], |spec| spec);
            manyhands(&new.path, GuardReason::CommentAuthor)
        }),
        ("a new comment by the worker in capitals", |run| {
            let new = comment(
                run,
                (1500, 1),
                None,
                1500,
                "implementer-1 <NOREPLY@manyhands.invalid>",
            );
            let s = run.s;
            tip(run, &[s], &[new.edit()], |spec| spec);
            manyhands(&new.path, GuardReason::CommentAuthor)
        }),
        ("a new comment made after the run", |run| {
            let new = comment(run, (1500, 1), None, 2001, &run.worker.text());
            let s = run.s;
            tip(run, &[s], &[new.edit()], |spec| spec);
            manyhands(&new.path, GuardReason::CommentTime)
        }),
        ("a new comment whose ID the caller knows", |run| {
            let new = by_worker(run, 1);
            run.known_ids.insert(new.id.clone());
            let s = run.s;
            tip(run, &[s], &[new.edit()], |spec| spec);
            manyhands(&new.path, GuardReason::KnownId)
        }),
        ("a new comment whose ID names a ticket folder at P", |run| {
            let new = by_worker(run, 1);
            let ticket = ticket_text(&new.id, "open");
            let at_p = published(
                run,
                run.p,
                "a ticket",
                &[(&ticket_path(&new.id), Some((ticket.as_bytes(), REGULAR)))],
            );
            publish_primary(run, at_p);
            let s = run.s;
            tip(run, &[s], &[new.edit()], |spec| spec);
            manyhands(&new.path, GuardReason::KnownId)
        }),
        (
            "a new comment whose ID is the ticket's, a duplicate in its context",
            |run| {
                let new = comment(run, (500, 1), None, 1500, &run.worker.text());
                let s = run.s;
                tip(run, &[s], &[new.edit()], |spec| spec);
                manyhands(&new.path, GuardReason::CommentNotConforming)
            },
        ),
        (
            "a new comment whose ID a published document ref names",
            |run| {
                let new = by_worker(run, 1);
                run.world.set_ref(
                    &format!("refs/remotes/{REMOTE}/manyhands/document/{}", new.id),
                    run.p,
                );
                let s = run.s;
                tip(run, &[s], &[new.edit()], |spec| spec);
                manyhands(&new.path, GuardReason::KnownId)
            },
        ),
        (
            "a new comment whose ID a local ticket branch names",
            |run| {
                let new = by_worker(run, 1);
                run.world
                    .set_ref(&format!("refs/heads/manyhands/ticket/{}", new.id), run.p);
                let s = run.s;
                tip(run, &[s], &[new.edit()], |spec| spec);
                manyhands(&new.path, GuardReason::KnownId)
            },
        ),
        ("a new comment whose ID is a comment folder at S", |run| {
            let new = by_worker(run, 1);
            let other = comment_path(&new.id, &item_id(550, 3));
            let ticket = ticket_text(&run.ticket, "implementing");
            let s = given_with(run, &ticket, REGULAR, &[(&other, Some((b"x\n", REGULAR)))]);
            tip(run, &[s], &[new.edit()], |spec| spec);
            manyhands(&new.path, GuardReason::KnownId)
        }),
        (
            "a new comment whose ID is a comment file in another folder at S",
            |run| {
                let new = by_worker(run, 1);
                let other = comment_path(&item_id(550, 3), &new.id);
                let ticket = ticket_text(&run.ticket, "implementing");
                let s = given_with(run, &ticket, REGULAR, &[(&other, Some((b"x\n", REGULAR)))]);
                tip(run, &[s], &[new.edit()], |spec| spec);
                manyhands(&new.path, GuardReason::KnownId)
            },
        ),
        ("a new comment whose ID is a comment folder at P", |run| {
            let new = by_worker(run, 1);
            let other = comment_path(&new.id, &item_id(550, 3));
            let at_p = published(run, run.p, "a folder", &[(&other, Some((b"x\n", REGULAR)))]);
            publish_primary(run, at_p);
            let s = run.s;
            tip(run, &[s], &[new.edit()], |spec| spec);
            manyhands(&new.path, GuardReason::KnownId)
        }),
        (
            "a new comment whose ID is a comment file in another folder at P",
            |run| {
                let new = by_worker(run, 1);
                let other = comment_path(&item_id(550, 3), &new.id);
                let at_p = published(run, run.p, "a file", &[(&other, Some((b"x\n", REGULAR)))]);
                publish_primary(run, at_p);
                let s = run.s;
                tip(run, &[s], &[new.edit()], |spec| spec);
                manyhands(&new.path, GuardReason::KnownId)
            },
        ),
        ("a new comment whose ID is a new ticket's", |run| {
            let new = comment(run, (1500, 10), None, 1500, &run.worker.text());
            let ticket = run.new_ticket(&new.id);
            let s = run.s;
            let t = tip(run, &[s], &[new.edit()], |spec| spec);
            run.returned = vec![(run.branch(), t), (ticket_branch(&new.id), ticket)];
            manyhands(&new.path, GuardReason::KnownId)
        }),
        ("a new comment whose ID is from before the run", |run| {
            let new = comment(run, (500, 9), None, 1500, &run.worker.text());
            let s = run.s;
            tip(run, &[s], &[new.edit()], |spec| spec);
            manyhands(&new.path, GuardReason::IdTime)
        }),
        ("new comments one past the new-comments bound", |run| {
            let (one, two, three) = (by_worker(run, 1), by_worker(run, 2), by_worker(run, 3));
            let s = run.s;
            tip(run, &[s], &[one.edit(), two.edit(), three.edit()], |spec| {
                spec
            });
            Case {
                bounds: Bounds {
                    new_comments: 2,
                    ..Bounds::DEFAULT
                },
                expected: Expected::Refused(
                    GuardRule::Manyhands,
                    GuardSubject::Path(three.path.clone()),
                    GuardReason::TooManyComments,
                    None,
                ),
            }
        }),
        (
            "new comments whose bytes pass the parsed-bytes bound",
            |run| {
                let (one, two) = (by_worker(run, 1), by_worker(run, 2));
                let bytes = one.text.len() + two.text.len();
                let s = run.s;
                tip(run, &[s], &[one.edit(), two.edit()], |spec| spec);
                Case {
                    bounds: Bounds {
                        parsed_bytes: bytes - 1,
                        ..Bounds::DEFAULT
                    },
                    expected: Expected::Refused(
                        GuardRule::Repository,
                        GuardSubject::Object(blob_of(two.text.as_bytes())),
                        GuardReason::TooLarge,
                        None,
                    ),
                }
            },
        ),
    ];
    check_rows(rows);
}

/// Rule 5, everywhere else: the agent's work is allowed, except the files that
/// configure Git for the clone (`.gitattributes`, `.gitmodules`, by every name
/// a file system reads as one) and a managed document that takes an ID that
/// is another's or one nobody gave it (judged against E, what the primary and
/// S leave).
#[test]
fn rule_5_elsewhere() {
    let rows: Vec<Row> = vec![
        ("source, a document and a 2 MiB image", |run| {
            let s = run.s;
            tip(
                run,
                &[s],
                &[
                    ("src/x.rs", Some((b"fn x() {}\n", REGULAR))),
                    ("docs/guide.md", Some((b"# Guide\n", REGULAR))),
                    (
                        "docs/diagram.png",
                        Some((&vec![7u8; 2 * 1024 * 1024], REGULAR)),
                    ),
                ],
                |spec| spec,
            );
            passed(stays_implementing)
        }),
        ("a managed document edited keeping its id", |run| {
            let id = item_id(300, 4);
            run.known_ids.insert(id.clone());
            let before = document_text(&id, "v1");
            let ticket = ticket_text(&run.ticket, "implementing");
            let s = given_with(
                run,
                &ticket,
                REGULAR,
                &[("docs/a.md", Some((before.as_bytes(), REGULAR)))],
            );
            let after = document_text(&id, "v2");
            tip(
                run,
                &[s],
                &[("docs/a.md", Some((after.as_bytes(), REGULAR)))],
                |spec| spec,
            );
            passed(stays_implementing)
        }),
        ("a managed document moved", |run| {
            let id = item_id(300, 4);
            run.known_ids.insert(id.clone());
            let text = document_text(&id, "v1");
            let ticket = ticket_text(&run.ticket, "implementing");
            let s = given_with(
                run,
                &ticket,
                REGULAR,
                &[("docs/a.md", Some((text.as_bytes(), REGULAR)))],
            );
            tip(
                run,
                &[s],
                &[
                    ("docs/a.md", None),
                    ("docs/b.md", Some((text.as_bytes(), REGULAR))),
                ],
                |spec| spec,
            );
            passed(stays_implementing)
        }),
        (
            "a managed document moved from a path the primary added since S",
            |run| {
                let id = item_id(300, 4);
                run.known_ids.insert(id.clone());
                let text = document_text(&id, "v1");
                let newer = published(
                    run,
                    run.p,
                    "newer",
                    &[("docs/a.md", Some((text.as_bytes(), REGULAR)))],
                );
                publish_primary(run, newer);
                tip(
                    run,
                    &[run.s, newer],
                    &[("docs/b.md", Some((text.as_bytes(), REGULAR)))],
                    |spec| spec,
                );
                passed(stays_implementing)
            },
        ),
        ("a managed document added with a known id", |run| {
            let id = item_id(300, 4);
            run.known_ids.insert(id.clone());
            let text = document_text(&id, "new");
            let s = run.s;
            tip(
                run,
                &[s],
                &[("docs/a.md", Some((text.as_bytes(), REGULAR)))],
                |spec| spec,
            );
            refused(
                GuardRule::Elsewhere,
                GuardSubject::Path("docs/a.md".to_owned()),
                GuardReason::KnownId,
            )
        }),
        ("two managed documents added with one new id", |run| {
            let text = document_text(&item_id(1500, 7), "new");
            let s = run.s;
            tip(
                run,
                &[s],
                &[
                    ("docs/a.md", Some((text.as_bytes(), REGULAR))),
                    ("docs/b.md", Some((text.as_bytes(), REGULAR))),
                ],
                |spec| spec,
            );
            refused(
                GuardRule::Elsewhere,
                GuardSubject::Path("docs/b.md".to_owned()),
                GuardReason::KnownId,
            )
        }),
        (
            "a managed document with the id of the run's new comment",
            |run| {
                let new = by_worker(run, 1);
                let text = document_text(&new.id, "x");
                let s = run.s;
                tip(
                    run,
                    &[s],
                    &[new.edit(), ("docs/x.md", Some((text.as_bytes(), REGULAR)))],
                    |spec| spec,
                );
                refused(
                    GuardRule::Elsewhere,
                    GuardSubject::Path("docs/x.md".to_owned()),
                    GuardReason::KnownId,
                )
            },
        ),
        ("a managed document added with a new id", |run| {
            let text = document_text(&item_id(1500, 7), "new");
            let s = run.s;
            tip(
                run,
                &[s],
                &[("docs/a.md", Some((text.as_bytes(), REGULAR)))],
                |spec| spec,
            );
            passed(stays_implementing)
        }),
        ("a document of exactly 1 MiB", |run| {
            let mut text = document_text(&item_id(1500, 7), "").into_bytes();
            text.resize(1024 * 1024, b'x');
            let s = run.s;
            tip(
                run,
                &[s],
                &[("docs/big.md", Some((&text, REGULAR)))],
                |spec| spec,
            );
            passed(stays_implementing)
        }),
        ("a document of 1 MiB and a byte", |run| {
            let mut text = document_text(&item_id(1500, 7), "").into_bytes();
            text.resize(1024 * 1024 + 1, b'x');
            let s = run.s;
            tip(
                run,
                &[s],
                &[("docs/big.md", Some((&text, REGULAR)))],
                |spec| spec,
            );
            refused(
                GuardRule::Repository,
                GuardSubject::Object(blob_of(&text)),
                GuardReason::TooLarge,
            )
        }),
        (".gitattributes", |run| person_only(run, ".gitattributes")),
        ("sub/.gitattributes", |run| {
            person_only(run, "sub/.gitattributes")
        }),
        (".gitmodules", |run| person_only(run, ".gitmodules")),
        (".GitModules", |run| person_only(run, ".GitModules")),
        (".gitattributes with a zero-width non-joiner", |run| {
            person_only(run, ".git\u{200c}attributes")
        }),
        ("the short name of .gitmodules", |run| {
            person_only(run, "sub/GITMOD~1")
        }),
        ("the hashed short name of .gitattributes", |run| {
            person_only(run, "sub/gi7d29~1")
        }),
    ];
    check_rows(rows);
}

/// The worker adds the file `path`, which no run may.
fn person_only(run: &mut Run, path: &str) -> Case {
    let s = run.s;
    tip(run, &[s], &[(path, Some((b"x\n", REGULAR)))], |spec| spec);
    refused(
        GuardRule::Elsewhere,
        GuardSubject::Path(path.to_owned()),
        GuardReason::PersonOnlyFile,
    )
}
