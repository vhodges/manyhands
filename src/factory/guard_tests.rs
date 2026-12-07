use std::{collections::BTreeMap, fmt::Debug};

use git2::Oid;

use super::{
    GuardPass, GuardReason, GuardRule, GuardSubject,
    guard::guard_with,
    history::Bounds,
    history_fixture::{CommitSpec, REGULAR, REMOTE, Run, item_id, ticket_branch},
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
