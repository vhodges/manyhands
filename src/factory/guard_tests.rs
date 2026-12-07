use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Debug,
};

use git2::Oid;

use super::{
    ApprovalReason, GuardPass, GuardReason, GuardRefusal, GuardRule, GuardSubject,
    guard::{Specials, agent_changes, guard_with},
    history::{Bounds, HistoryProblem, Reader, Visit, merge_base, snapshot, visits},
    history_fixture::{
        CommitSpec, Edit, PERSON, REGULAR, REMOTE, Run, World, comment_path, comment_text,
        document_text, item_id, ticket_branch, ticket_path, ticket_text, workflow_without_priority,
    },
    paths::{CI_PATHS, is_special},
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
        ("a name holding a bidirectional override", |run| {
            // D-34: format characters are escaped too, so a name cannot make
            // the text read in another order.
            run.returned
                .push(("refs/heads/a\u{202e}b\u{2066}c".into(), run.t));
            Case {
                bounds: Bounds::DEFAULT,
                expected: Expected::Refused(
                    GuardRule::Refs,
                    reference("refs/heads/a\u{202e}b\u{2066}c"),
                    GuardReason::RefChanged,
                    Some("rule 2: refs/heads/a\\u{202e}b\\u{2066}c: ref_changed".to_owned()),
                ),
            }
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
        (
            "T a new commit whose walk stops at a published commit past S",
            |run| {
                let beyond = person_commit(run, run.s, "beyond.txt");
                run.world.set_ref(&run.published_branch(), beyond);
                let cut = run.worker_commit(&[beyond], &[WORK]);
                run.returned = vec![(run.branch(), cut)];
                passed(|_, pass| {
                    let mut wrong = Vec::new();
                    same(&mut wrong, "new commits", &pass.new_commits.len(), &1);
                    wrong
                })
            },
        ),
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

/// The names of the reasons and the numbers of the rules, as the design's
/// tables give them: Cycle 06 stores and shows them, so a rename is a change
/// of what is stored. The rows assert the enums, so only this table sees a
/// misspelled name.
#[test]
fn the_vocabulary_is_the_designs() {
    use GuardReason as G;
    let guard = [
        (G::Grafts, "grafts"),
        (G::Shallow, "shallow"),
        (G::ReplaceRefs, "replace_refs"),
        (G::Alternates, "alternates"),
        (G::CommitGraph, "commit_graph"),
        (G::MissingObject, "missing_object"),
        (G::WrongObjectType, "wrong_object_type"),
        (G::MalformedTree, "malformed_tree"),
        (G::GitDirectory, "git_directory"),
        (G::TooLarge, "too_large"),
        (G::Unreadable, "unreadable"),
        (G::InvalidRef, "invalid_ref"),
        (G::RepeatedRef, "repeated_ref"),
        (G::NotACommit, "not_a_commit"),
        (G::GivenBranchMissing, "given_branch_missing"),
        (G::TicketBranchMissing, "ticket_branch_missing"),
        (G::PrimaryMissing, "primary_missing"),
        (G::GivenNotPublished, "given_not_published"),
        (G::NotFromGiven, "not_from_given"),
        (G::RefChanged, "ref_changed"),
        (G::TooManyTickets, "too_many_tickets"),
        (G::AuthorNotWorker, "author_not_worker"),
        (G::CommitterNotWorker, "committer_not_worker"),
        (G::TooManyParents, "too_many_parents"),
        (G::ParentNotAllowed, "parent_not_allowed"),
        (G::TimeOutsideRun, "time_outside_run"),
        (G::TooManyCommits, "too_many_commits"),
        (G::TicketUnreadable, "ticket_unreadable"),
        (G::StatusNotAllowed, "status_not_allowed"),
        (G::ReservedFieldChanged, "reserved_field_changed"),
        (G::OtherTicketChanged, "other_ticket_changed"),
        (G::PersonOnlyFile, "person_only_file"),
        (G::NoMergeBase, "no_merge_base"),
        (G::SeveralMergeBases, "several_merge_bases"),
        (G::NotUtf8, "not_utf8"),
        (G::ManyhandsAlias, "manyhands_alias"),
        (G::ShortName, "short_name"),
        (G::FoldsAlike, "folds_alike"),
        (G::TicketNotRegular, "ticket_not_regular"),
        (G::TicketNotConforming, "ticket_not_conforming"),
        (G::FieldProblem, "field_problem"),
        (G::OutsideTheTicket, "outside_the_ticket"),
        (G::CommentChanged, "comment_changed"),
        (G::CommentNotRegular, "comment_not_regular"),
        (G::CommentNotConforming, "comment_not_conforming"),
        (G::CommentAuthor, "comment_author"),
        (G::CommentTime, "comment_time"),
        (G::KnownId, "known_id"),
        (G::IdTime, "id_time"),
        (G::TooManyComments, "too_many_comments"),
        (G::NotFromPrimary, "not_from_primary"),
        (G::TicketMissing, "ticket_missing"),
        (G::OutsideTheNewTicket, "outside_the_new_ticket"),
        (G::ReservedFieldSet, "reserved_field_set"),
        (G::ClosureSet, "closure_set"),
        (G::StatusReserved, "status_reserved"),
    ];
    use ApprovalReason as A;
    let approval = [
        (A::Grafts, "grafts"),
        (A::Shallow, "shallow"),
        (A::ReplaceRefs, "replace_refs"),
        (A::Alternates, "alternates"),
        (A::CommitGraph, "commit_graph"),
        (A::MissingObject, "missing_object"),
        (A::WrongObjectType, "wrong_object_type"),
        (A::MalformedTree, "malformed_tree"),
        (A::GitDirectory, "git_directory"),
        (A::TooLarge, "too_large"),
        (A::Unreadable, "unreadable"),
        (A::BehindPublished, "behind_published"),
        (A::NoApproval, "no_approval"),
        (A::ConcurrentApprovals, "concurrent_approvals"),
        (A::Revoked, "revoked"),
        (A::NoCloseAction, "no_close_action"),
        (A::NotCloseStatus, "not_close_status"),
        (A::CloseNotFromApprovedRun, "close_not_from_approved_run"),
        (A::CloseBeforeApproval, "close_before_approval"),
        (A::NoMergeBase, "no_merge_base"),
        (A::SeveralMergeBases, "several_merge_bases"),
        (A::MergeConflict, "merge_conflict"),
        (A::ContentChanged, "content_changed"),
        (A::CloseConflict, "close_conflict"),
    ];
    let rules = [
        (GuardRule::Repository, None),
        (GuardRule::NewCommits, Some(1)),
        (GuardRule::Refs, Some(2)),
        (GuardRule::Origin, Some(3)),
        (GuardRule::Manyhands, Some(4)),
        (GuardRule::Elsewhere, Some(5)),
        (GuardRule::Paths, Some(6)),
        (GuardRule::NewTickets, Some(7)),
    ];
    let mut wrong = Vec::new();
    for (reason, name) in guard {
        same(&mut wrong, "a guard reason", reason.as_str(), name);
    }
    for (reason, name) in approval {
        same(&mut wrong, "an approval reason", reason.as_str(), name);
    }
    for (rule, number) in rules {
        same(
            &mut wrong,
            &format!("{rule:?}'s number"),
            rule.number(),
            number,
        );
    }
    let names: BTreeSet<&str> = guard.iter().map(|(_, name)| *name).collect();
    same(&mut wrong, "distinct guard names", names.len(), guard.len());
    let names: BTreeSet<&str> = approval.iter().map(|(_, name)| *name).collect();
    same(
        &mut wrong,
        "distinct approval names",
        names.len(),
        approval.len(),
    );
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// A refusal is an error, and its text escapes what could make a path read in
/// another order (D-32, D-34): control characters and Unicode format
/// characters, one escape for the refusal and for the approval's void.
#[test]
fn a_refusal_is_an_error_with_escaped_text() {
    let refusal = GuardRefusal {
        rule: GuardRule::Elsewhere,
        subject: GuardSubject::Path("a\u{202e}b/.gitattributes".to_owned()),
        reason: GuardReason::PersonOnlyFile,
    };
    let error: &dyn std::error::Error = &refusal;
    assert_eq!(
        error.to_string(),
        "rule 5: a\\u{202e}b/.gitattributes: person_only_file"
    );
}

/// A CI file the rows of `every_new_commit` hold and change.
const CI_PATH: &str = ".github/workflows/x.yml";
const CI_FILE: Edit<'static> = (CI_PATH, Some((b"on: push\n", REGULAR)));

/// The CI file with the content `content`, as an edit.
fn ci_file(content: &[u8]) -> Edit<'_> {
    (CI_PATH, Some((content, REGULAR)))
}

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
        ("a second author line", |run| {
            let s = run.s;
            let t = tip(run, &[s], &[WORK], |spec| spec);
            let t = rewritten_tip(run, t, |text| {
                replaced(
                    text,
                    b"\ncommitter ",
                    b"\nauthor Ada <ada@example.com> 1500 +0000\ncommitter ",
                )
            });
            refused(
                GuardRule::NewCommits,
                GuardSubject::Commit(t),
                GuardReason::AuthorNotWorker,
            )
        }),
        ("a second committer line", |run| {
            let s = run.s;
            let t = tip(run, &[s], &[WORK], |spec| spec);
            let t = rewritten_tip(run, t, |text| {
                replaced(
                    text,
                    b"\n\n",
                    b"\ncommitter Ada <ada@example.com> 1500 +0000\n\n",
                )
            });
            refused(
                GuardRule::NewCommits,
                GuardSubject::Commit(t),
                GuardReason::CommitterNotWorker,
            )
        }),
        ("a NUL in a header line", |run| {
            let s = run.s;
            let t = tip(run, &[s], &[WORK], |spec| spec);
            let t = rewritten_tip(run, t, |text| replaced(text, b"\n\n", b"\nx-note a\0b\n\n"));
            refused(
                GuardRule::Repository,
                GuardSubject::Commit(t),
                GuardReason::Unreadable,
            )
        }),
        ("a NUL in the message is not a header", |run| {
            let s = run.s;
            let t = tip(run, &[s], &[WORK], |spec| spec);
            rewritten_tip(run, t, |mut text| {
                text.extend_from_slice(b"\0 after");
                text
            });
            passed(|_, pass| {
                let mut wrong = Vec::new();
                same(&mut wrong, "new commits", &pass.new_commits.len(), &1);
                wrong
            })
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

/// `text` with the first `from` replaced by `to`.
fn replaced(mut text: Vec<u8>, from: &[u8], to: &[u8]) -> Vec<u8> {
    let at = text
        .windows(from.len())
        .position(|window| window == from)
        .expect("the bytes to replace");
    text.splice(at..at + from.len(), to.iter().copied());
    text
}

/// The commit `oid` written again with `change` applied to its object's
/// bytes, as the ticket branch's tip.
fn rewritten_tip(run: &mut Run, oid: Oid, change: impl FnOnce(Vec<u8>) -> Vec<u8>) -> Oid {
    let odb = run.world.repository.odb().unwrap();
    let bytes = change(odb.read(oid).unwrap().data().to_vec());
    let oid = odb.write(git2::ObjectType::Commit, &bytes).unwrap();
    run.t = oid;
    run.returned = vec![(run.branch(), oid)];
    oid
}

/// Runs each row on a fresh clean run, with the bounds it names.
fn check_rows(rows: Vec<Row>) {
    let mut wrong = Vec::new();
    for (label, setup) in rows {
        let mut run = Run::new();
        let case = setup(&mut run);
        let repository = run.world.reopen();
        visits::reset();
        let result = guard_with(&repository, &run.input(), &case.bounds);
        wrong.extend(
            visits::overruns()
                .into_iter()
                .map(|line| format!("{label}: {line}")),
        );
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
        ("a new comment made half a second after the run", |run| {
            // D-20: the end of the run is compared exactly, not to the second.
            let mut new = comment(run, (1500, 1), None, 2000, &run.worker.text());
            assert!(new.text.contains("T00:33:20Z"));
            new.text = new.text.replace("T00:33:20Z", "T00:33:20.5Z");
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
        (
            "a managed document with the ID of a new ticket's new comment",
            |run| {
                let id = new_id();
                let note = comment_on(&id, (1500, 20), 1500, &run.worker.text());
                let (text, path, s, p) = (
                    new_ticket_with(&id, "open", ""),
                    ticket_path(&id),
                    run.s,
                    run.p,
                );
                let document = document_text(&note.id, "x");
                tip(
                    run,
                    &[s],
                    &[("docs/x.md", Some((document.as_bytes(), REGULAR)))],
                    |spec| spec,
                );
                add_branch(
                    run,
                    &id,
                    &[p],
                    &[(&path, Some((text.as_bytes(), REGULAR))), note.edit()],
                );
                // Rule 7 meets the ID second.
                new_ticket(&note.path, GuardReason::KnownId)
            },
        ),
        ("a managed document with the ID of a new ticket", |run| {
            let id = new_id();
            let document = document_text(&id, "x");
            let s = run.s;
            tip(
                run,
                &[s],
                &[("docs/x.md", Some((document.as_bytes(), REGULAR)))],
                |spec| spec,
            );
            let text = new_ticket_with(&id, "open", "");
            add_ticket(run, &id, &text);
            refused(
                GuardRule::Elsewhere,
                GuardSubject::Path("docs/x.md".to_owned()),
                GuardReason::KnownId,
            )
        }),
        ("Docs/evil.md with the assigned ticket's ID", |run| {
            let document = document_text(&run.ticket, "evil");
            let s = run.s;
            tip(
                run,
                &[s],
                &[("Docs/evil.md", Some((document.as_bytes(), REGULAR)))],
                |spec| spec,
            );
            refused(
                GuardRule::Elsewhere,
                GuardSubject::Path("Docs/evil.md".to_owned()),
                GuardReason::KnownId,
            )
        }),
        ("DOCS/evil.md with the assigned ticket's ID", |run| {
            let document = document_text(&run.ticket, "evil");
            let s = run.s;
            tip(
                run,
                &[s],
                &[("DOCS/evil.md", Some((document.as_bytes(), REGULAR)))],
                |spec| spec,
            );
            refused(
                GuardRule::Elsewhere,
                GuardSubject::Path("DOCS/evil.md".to_owned()),
                GuardReason::KnownId,
            )
        }),
        ("DOCS/big.md of 1 MiB and a byte", |run| {
            let mut text = document_text(&item_id(1500, 7), "").into_bytes();
            text.resize(1024 * 1024 + 1, b'x');
            let s = run.s;
            tip(
                run,
                &[s],
                &[("DOCS/big.md", Some((&text, REGULAR)))],
                |spec| spec,
            );
            refused(
                GuardRule::Repository,
                GuardSubject::Object(blob_of(&text)),
                GuardReason::TooLarge,
            )
        }),
        (".github/workflows/x.yml", |run| {
            person_only(run, ".github/workflows/x.yml")
        }),
        (".github/actions/setup/action.yml", |run| {
            person_only(run, ".github/actions/setup/action.yml")
        }),
        (".gitlab-ci.yml", |run| person_only(run, ".gitlab-ci.yml")),
        (".circleci/config.yml", |run| {
            person_only(run, ".circleci/config.yml")
        }),
        (".buildkite/pipeline.yml", |run| {
            person_only(run, ".buildkite/pipeline.yml")
        }),
        ("azure-pipelines.yml", |run| {
            person_only(run, "azure-pipelines.yml")
        }),
        ("Jenkinsfile", |run| person_only(run, "Jenkinsfile")),
        (".travis.yml", |run| person_only(run, ".travis.yml")),
        (".gitlab/ci/build.yml", |run| {
            person_only(run, ".gitlab/ci/build.yml")
        }),
        ("bitbucket-pipelines.yml", |run| {
            person_only(run, "bitbucket-pipelines.yml")
        }),
        (".drone.yml", |run| person_only(run, ".drone.yml")),
        (".woodpecker.yml", |run| person_only(run, ".woodpecker.yml")),
        (".woodpecker.yaml", |run| {
            person_only(run, ".woodpecker.yaml")
        }),
        (".woodpecker/build.yml", |run| {
            person_only(run, ".woodpecker/build.yml")
        }),
        (".Drone.YML", |run| person_only(run, ".Drone.YML")),
        (".gitea/workflows/x.yml", |run| {
            person_only(run, ".gitea/workflows/x.yml")
        }),
        (".forgejo/workflows/x.yml", |run| {
            person_only(run, ".forgejo/workflows/x.yml")
        }),
        ("buildkite.yml", |run| person_only(run, "buildkite.yml")),
        ("buildkite.yaml", |run| person_only(run, "buildkite.yaml")),
        ("buildkite.json", |run| person_only(run, "buildkite.json")),
        (".build.yml", |run| person_only(run, ".build.yml")),
        (".builds/a.yml", |run| person_only(run, ".builds/a.yml")),
        ("appveyor.yml", |run| person_only(run, "appveyor.yml")),
        (".appveyor.yml", |run| person_only(run, ".appveyor.yml")),
        (".cirrus.yml", |run| person_only(run, ".cirrus.yml")),
        ("azure-pipelines.yaml", |run| {
            person_only(run, "azure-pipelines.yaml")
        }),
        (".azure-pipelines/ci.yml", |run| {
            person_only(run, ".azure-pipelines/ci.yml")
        }),
        ("a root file named .github", |run| {
            let s = run.s;
            tip(run, &[s], &[(".github", Some((b"x\n", REGULAR)))], |spec| {
                spec
            });
            passed(stays_implementing)
        }),
        (
            "do-zero-width-non-joiner-cs/evil.md with the assigned ticket's ID",
            |run| {
                let document = document_text(&run.ticket, "evil");
                let s = run.s;
                tip(
                    run,
                    &[s],
                    &[("do\u{200c}cs/evil.md", Some((document.as_bytes(), REGULAR)))],
                    |spec| spec,
                );
                refused(
                    GuardRule::Elsewhere,
                    GuardSubject::Path("do\u{200c}cs/evil.md".to_owned()),
                    GuardReason::KnownId,
                )
            },
        ),
        (".GitHub/Workflows/x.yml", |run| {
            person_only(run, ".GitHub/Workflows/x.yml")
        }),
        ("a workflow removed that S holds", |run| {
            let ticket = ticket_text(&run.ticket, "implementing");
            let held = (
                ".github/workflows/x.yml",
                Some((&b"on: push\n"[..], REGULAR)),
            );
            let s = given_with(run, &ticket, REGULAR, &[held]);
            tip(
                run,
                &[s],
                &[(".github/workflows/x.yml", None), WORK],
                |spec| spec,
            );
            refused(
                GuardRule::Elsewhere,
                GuardSubject::Path(".github/workflows/x.yml".to_owned()),
                GuardReason::PersonOnlyFile,
            )
        }),
        ("a document that mentions .github/workflows", |run| {
            let document = document_text(&item_id(1500, 7), "see .github/workflows/x.yml");
            let s = run.s;
            tip(
                run,
                &[s],
                &[("docs/ci.md", Some((document.as_bytes(), REGULAR)))],
                |spec| spec,
            );
            passed(stays_implementing)
        }),
        ("a .github/workflows folder below the root", |run| {
            let s = run.s;
            tip(
                run,
                &[s],
                &[("src/.github/workflows/x.yml", Some((b"x\n", REGULAR)))],
                |spec| spec,
            );
            passed(stays_implementing)
        }),
        (".github/ISSUE_TEMPLATE/bug.md", |run| {
            let s = run.s;
            tip(
                run,
                &[s],
                &[(".github/ISSUE_TEMPLATE/bug.md", Some((b"x\n", REGULAR)))],
                |spec| spec,
            );
            passed(stays_implementing)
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

/// The new ticket the rows of rule 7 build.
fn new_id() -> ItemId {
    item_id(1500, 10)
}

/// A conforming ticket file for the new ticket `id` at `status`, with a slug,
/// a null assignee and the lines `extra` among its front matter.
fn new_ticket_with(id: &ItemId, status: &str, extra: &str) -> String {
    ticket_text(id, status).replacen(
        "manyhands_kind: ticket\n",
        &format!("manyhands_kind: ticket\nslug: vh-new\nassignee: null\n{extra}"),
        1,
    )
}

/// The branch of the new ticket `id`, returned at a worker's commit on
/// `parents` that makes `edits`.
fn add_branch(run: &mut Run, id: &ItemId, parents: &[Oid], edits: &[Edit<'_>]) -> Oid {
    let tip = run.worker_commit(parents, edits);
    run.returned.push((ticket_branch(id), tip));
    tip
}

/// The branch of the new ticket `id`, cut from the primary, whose `ticket.md`
/// is `text`.
fn add_ticket(run: &mut Run, id: &ItemId, text: &str) -> Oid {
    let (path, p) = (ticket_path(id), run.p);
    add_branch(run, id, &[p], &[(&path, Some((text.as_bytes(), REGULAR)))])
}

/// The comment `item_id(seconds, number)` on the item `item`, by `by` at
/// second `at`.
fn comment_on(item: &ItemId, (seconds, number): (i64, u128), at: i64, by: &str) -> Comment {
    let id = item_id(seconds, number);
    Comment {
        path: comment_path(item, &id),
        text: comment_text(&id, item, None, at, by),
        id,
    }
}

/// A refusal of rule 7 about the branch of the new ticket `id`.
fn about_branch(id: &ItemId, reason: GuardReason) -> Case {
    refused(GuardRule::NewTickets, reference(&ticket_branch(id)), reason)
}

/// A refusal of rule 7 about `path`.
fn new_ticket(path: &str, reason: GuardReason) -> Case {
    refused(
        GuardRule::NewTickets,
        GuardSubject::Path(path.to_owned()),
        reason,
    )
}

/// A refusal under rule 1 of the new commit `commit`, by K-14.
fn every_commit(commit: Oid, reason: GuardReason) -> Case {
    refused(GuardRule::NewCommits, GuardSubject::Commit(commit), reason)
}

/// Rule 7, new tickets: each new ticket starts from a published primary
/// commit, changes only its own `ticket.md` and new comments in its own
/// folder, and holds nothing the factory reserves. The new ticket is
/// `item_id(1500, 10)`; the run is the worker `implementer-1`, seconds 1000
/// to 2000.
#[test]
fn rule_7_new_tickets() {
    let rows: Vec<Row> = vec![
        ("a new ticket with a comment by the worker", |run| {
            let id = new_id();
            let note = comment_on(&id, (1500, 20), 1500, &run.worker.text());
            let (text, path, p) = (new_ticket_with(&id, "open", ""), ticket_path(&id), run.p);
            add_branch(
                run,
                &id,
                &[p],
                &[(&path, Some((text.as_bytes(), REGULAR))), note.edit()],
            );
            passed(new_ticket_published)
        }),
        (
            "a comment on the ticket and one on a new ticket, at the shared bound",
            |run| {
                let id = new_id();
                let (first, second) = (
                    by_worker(run, 1),
                    comment_on(&id, (1500, 20), 1500, &run.worker.text()),
                );
                let (text, path, s, p) = (
                    new_ticket_with(&id, "open", ""),
                    ticket_path(&id),
                    run.s,
                    run.p,
                );
                tip(run, &[s], &[first.edit()], |spec| spec);
                add_branch(
                    run,
                    &id,
                    &[p],
                    &[(&path, Some((text.as_bytes(), REGULAR))), second.edit()],
                );
                Case {
                    bounds: Bounds {
                        new_comments: 2,
                        ..Bounds::DEFAULT
                    },
                    expected: Expected::Passed(new_ticket_published),
                }
            },
        ),
        (
            "a comment on the ticket and one on a new ticket, past the shared bound",
            |run| {
                let id = new_id();
                let (first, second) = (
                    by_worker(run, 1),
                    comment_on(&id, (1500, 20), 1500, &run.worker.text()),
                );
                let (text, path, s, p) = (
                    new_ticket_with(&id, "open", ""),
                    ticket_path(&id),
                    run.s,
                    run.p,
                );
                tip(run, &[s], &[first.edit()], |spec| spec);
                add_branch(
                    run,
                    &id,
                    &[p],
                    &[(&path, Some((text.as_bytes(), REGULAR))), second.edit()],
                );
                Case {
                    bounds: Bounds {
                        new_comments: 1,
                        ..Bounds::DEFAULT
                    },
                    expected: Expected::Refused(
                        GuardRule::NewTickets,
                        GuardSubject::Path(second.path.clone()),
                        GuardReason::TooManyComments,
                        None,
                    ),
                }
            },
        ),
        (
            "a new ticket's comment with the ID of a new comment on the ticket",
            |run| {
                let id = new_id();
                let (first, second) = (
                    by_worker(run, 1),
                    comment_on(&id, (1500, 1), 1500, &run.worker.text()),
                );
                let (text, path, s, p) = (
                    new_ticket_with(&id, "open", ""),
                    ticket_path(&id),
                    run.s,
                    run.p,
                );
                tip(run, &[s], &[first.edit()], |spec| spec);
                add_branch(
                    run,
                    &id,
                    &[p],
                    &[(&path, Some((text.as_bytes(), REGULAR))), second.edit()],
                );
                new_ticket(&second.path, GuardReason::KnownId)
            },
        ),
        (
            "a new ticket's comment with the ID of another new ticket",
            |run| {
                let (first, second) = (new_id(), item_id(1500, 11));
                let note = comment_on(&first, (1500, 11), 1500, &run.worker.text());
                let (text, path, p) = (
                    new_ticket_with(&first, "open", ""),
                    ticket_path(&first),
                    run.p,
                );
                add_branch(
                    run,
                    &first,
                    &[p],
                    &[(&path, Some((text.as_bytes(), REGULAR))), note.edit()],
                );
                let text = new_ticket_with(&second, "open", "");
                add_ticket(run, &second, &text);
                new_ticket(&note.path, GuardReason::KnownId)
            },
        ),
        ("an ID the caller knows", |run| {
            let id = new_id();
            run.known_ids.insert(id.clone());
            let text = new_ticket_with(&id, "open", "");
            add_ticket(run, &id, &text);
            about_branch(&id, GuardReason::KnownId)
        }),
        ("an ID a local document branch names", |run| {
            let id = new_id();
            run.world
                .set_ref(&format!("refs/heads/manyhands/document/{id}"), run.p);
            let text = new_ticket_with(&id, "open", "");
            add_ticket(run, &id, &text);
            about_branch(&id, GuardReason::KnownId)
        }),
        ("an ID a ref outside the branch namespaces names", |run| {
            let id = new_id();
            let p = run.p;
            for name in [
                format!("refs/quarantine/manyhands/ticket/{id}"),
                format!(
                    "refs/manyhands-factory/implementer-1/run-1/refs/heads/manyhands/ticket/{id}"
                ),
                format!("refs/tags/manyhands/document/{id}"),
            ] {
                run.world.set_ref(&name, p);
            }
            let text = new_ticket_with(&id, "open", "");
            add_ticket(run, &id, &text);
            passed(new_ticket_published)
        }),
        ("an ID a published ticket branch names", |run| {
            let id = new_id();
            run.world.set_ref(
                &format!("refs/remotes/{REMOTE}/manyhands/ticket/{id}"),
                run.p,
            );
            let text = new_ticket_with(&id, "open", "");
            add_ticket(run, &id, &text);
            about_branch(&id, GuardReason::KnownId)
        }),
        ("an ID whose comment folder is at P", |run| {
            let id = new_id();
            let other = comment_path(&id, &item_id(550, 3));
            let at_p = published(run, run.p, "a folder", &[(&other, Some((b"x\n", REGULAR)))]);
            publish_primary(run, at_p);
            let text = new_ticket_with(&id, "open", "");
            add_ticket(run, &id, &text);
            about_branch(&id, GuardReason::KnownId)
        }),
        ("an ID from before the run", |run| {
            let id = item_id(500, 10);
            let text = new_ticket_with(&id, "open", "");
            add_ticket(run, &id, &text);
            about_branch(&id, GuardReason::IdTime)
        }),
        (
            "a new ticket built on the assigned ticket's commits",
            |run| {
                let id = new_id();
                let (text, path, s) = (new_ticket_with(&id, "open", ""), ticket_path(&id), run.s);
                let tip = add_branch(run, &id, &[s], &[(&path, Some((text.as_bytes(), REGULAR)))]);
                refused(
                    GuardRule::NewTickets,
                    GuardSubject::Commit(tip),
                    GuardReason::NotFromPrimary,
                )
            },
        ),
        ("a new ticket built on the worker's tip", |run| {
            let id = new_id();
            let (text, path, t) = (new_ticket_with(&id, "open", ""), ticket_path(&id), run.t);
            add_branch(run, &id, &[t], &[(&path, Some((text.as_bytes(), REGULAR)))]);
            // The worker's tip is a new commit, but its parent S is not the
            // primary's.
            refused(
                GuardRule::NewTickets,
                GuardSubject::Commit(t),
                GuardReason::NotFromPrimary,
            )
        }),
        ("a new ticket that also changes src/lib.rs", |run| {
            let id = new_id();
            let (text, path, p) = (new_ticket_with(&id, "open", ""), ticket_path(&id), run.p);
            add_branch(
                run,
                &id,
                &[p],
                &[
                    (&path, Some((text.as_bytes(), REGULAR))),
                    ("src/lib.rs", Some((b"// lib\n", REGULAR))),
                ],
            );
            // The first entry outside the new ticket's own folders: the folder.
            new_ticket("src", GuardReason::OutsideTheNewTicket)
        }),
        ("a branch with no ticket.md", |run| {
            let id = new_id();
            let p = run.p;
            add_branch(run, &id, &[p], &[("src/x.txt", Some((b"x\n", REGULAR)))]);
            new_ticket(&ticket_path(&id), GuardReason::TicketMissing)
        }),
        (
            "a branch at a published commit that held a since-deleted ticket.md",
            |run| {
                let id = new_id();
                let (text, path) = (new_ticket_with(&id, "open", ""), ticket_path(&id));
                let held = published(
                    run,
                    run.p,
                    "held",
                    &[(&path, Some((text.as_bytes(), REGULAR)))],
                );
                let gone = published(run, held, "gone", &[(&path, None)]);
                publish_primary(run, gone);
                run.returned.push((ticket_branch(&id), held));
                new_ticket(&path, GuardReason::TicketMissing)
            },
        ),
        ("a new ticket with no merge base with the primary", |run| {
            let id = new_id();
            let (text, path) = (new_ticket_with(&id, "open", ""), ticket_path(&id));
            let root = add_branch(run, &id, &[], &[(&path, Some((text.as_bytes(), REGULAR)))]);
            refused(
                GuardRule::NewTickets,
                GuardSubject::Commit(root),
                GuardReason::NoMergeBase,
            )
        }),
        (
            "a new ticket with several merge bases with the primary",
            |run| {
                let root = run.world.commit(&CommitSpec {
                    message: b"root",
                    ..CommitSpec::default()
                });
                let x = published(run, root, "x", &[("x.txt", Some((b"x\n", REGULAR)))]);
                let y = published(run, root, "y", &[("y.txt", Some((b"y\n", REGULAR)))]);
                let second = run.world.commit(&CommitSpec {
                    message: b"second",
                    parents: &[y, x],
                    base: Some(y),
                    ..CommitSpec::default()
                });
                let (path, text) = ticket_edit(run, "implementing");
                let given = published(run, x, "given", &[(&path, Some((&text, REGULAR)))]);
                give(run, given);
                publish_primary(run, second);
                tip(run, &[given], &[WORK], |spec| spec);
                let id = new_id();
                let (text, path) = (new_ticket_with(&id, "open", ""), ticket_path(&id));
                let merged = add_branch(
                    run,
                    &id,
                    &[x, y],
                    &[(&path, Some((text.as_bytes(), REGULAR)))],
                );
                refused(
                    GuardRule::NewTickets,
                    GuardSubject::Commit(merged),
                    GuardReason::SeveralMergeBases,
                )
            },
        ),
        ("queue: 7", |run| {
            let id = new_id();
            let text = new_ticket_with(&id, "open", "queue: 7\n");
            add_ticket(run, &id, &text);
            new_ticket(&ticket_path(&id), GuardReason::FieldProblem)
        }),
        ("no title", |run| {
            let id = new_id();
            let text = new_ticket_with(&id, "open", "").replace("title: A ticket\n", "");
            add_ticket(run, &id, &text);
            new_ticket(&ticket_path(&id), GuardReason::TicketNotConforming)
        }),
        ("queue: implementation", |run| {
            let id = new_id();
            let text = new_ticket_with(&id, "open", "queue: implementation\n");
            add_ticket(run, &id, &text);
            new_ticket(&ticket_path(&id), GuardReason::ReservedFieldSet)
        }),
        ("an assignee", |run| {
            let id = new_id();
            let text = new_ticket_with(&id, "open", "")
                .replace("assignee: null", "assignee: Ada <ada@example.com>");
            add_ticket(run, &id, &text);
            new_ticket(&ticket_path(&id), GuardReason::ReservedFieldSet)
        }),
        ("a worker and worker_since", |run| {
            let id = new_id();
            let text = new_ticket_with(
                &id,
                "open",
                "worker: Bo <bo@example.com>\nworker_since: 1970-01-01T00:25:00Z\n",
            );
            add_ticket(run, &id, &text);
            new_ticket(&ticket_path(&id), GuardReason::ReservedFieldSet)
        }),
        ("priority: 0 under the reserving workflow", |run| {
            let id = new_id();
            let text = new_ticket_with(&id, "open", "priority: 0\n");
            add_ticket(run, &id, &text);
            new_ticket(&ticket_path(&id), GuardReason::ReservedFieldSet)
        }),
        (
            "priority: 0 where the workflow does not reserve it",
            |run| {
                run.workflow = workflow_without_priority();
                let id = new_id();
                let text = new_ticket_with(&id, "open", "priority: 0\n");
                add_ticket(run, &id, &text);
                passed(new_ticket_published)
            },
        ),
        ("closed_at and closed_by", |run| {
            let id = new_id();
            let text = new_ticket_with(
                &id,
                "open",
                "closed_at: 1970-01-01T00:25:00Z\nclosed_by: Ada <ada@example.com>\n",
            );
            add_ticket(run, &id, &text);
            new_ticket(&ticket_path(&id), GuardReason::ClosureSet)
        }),
        ("the status merge_approved", |run| {
            let id = new_id();
            let text = new_ticket_with(&id, "merge_approved", "");
            add_ticket(run, &id, &text);
            new_ticket(&ticket_path(&id), GuardReason::StatusReserved)
        }),
        ("a ticket.md that is a symbolic link", |run| {
            let id = new_id();
            let (path, p) = (ticket_path(&id), run.p);
            add_branch(run, &id, &[p], &[(&path, Some((b"target", LINK)))]);
            new_ticket(&path, GuardReason::TicketNotRegular)
        }),
        ("a comment by a person", |run| {
            let id = new_id();
            let note = comment_on(&id, (1500, 20), 1500, "Ada <ada@example.com>");
            let (text, path, p) = (new_ticket_with(&id, "open", ""), ticket_path(&id), run.p);
            add_branch(
                run,
                &id,
                &[p],
                &[(&path, Some((text.as_bytes(), REGULAR))), note.edit()],
            );
            new_ticket(&note.path, GuardReason::CommentAuthor)
        }),
        (
            ".Manyhands/tickets/<ID>/ticket.md beside .manyhands",
            |run| {
                let id = new_id();
                let text = new_ticket_with(&id, "open", "");
                let (path, alias, p) = (
                    ticket_path(&id),
                    format!(".Manyhands/tickets/{id}/ticket.md"),
                    run.p,
                );
                add_branch(
                    run,
                    &id,
                    &[p],
                    &[
                        (&path, Some((text.as_bytes(), REGULAR))),
                        (&alias, Some((text.as_bytes(), REGULAR))),
                    ],
                );
                new_ticket(".Manyhands", GuardReason::ManyhandsAlias)
            },
        ),
        // D-24: a tree checked as a subfolder of T is not checked again as
        // the root of a new ticket, where the root-only names are refused.
        (
            "a new ticket's root, earlier checked as a subfolder of T, with a short-name shape",
            |run| {
                let id = new_id();
                let text = new_ticket_with(&id, "open", "");
                let (path, s, p) = (ticket_path(&id), run.s, run.p);
                let primary = published(run, p, "short name", &[("AB~1", Some((b"x\n", REGULAR)))]);
                publish_primary(run, primary);
                let new_tip = add_branch(
                    run,
                    &id,
                    &[primary],
                    &[(&path, Some((text.as_bytes(), REGULAR)))],
                );
                let new_root = run.world.repository.find_commit(new_tip).unwrap().tree_id();
                let given = run.world.repository.find_commit(s).unwrap().tree_id();
                let root = with_entry(run, given, "vendored", (FOLDER, new_root));
                tip(run, &[s], &[], |spec| CommitSpec {
                    tree: Some(root),
                    ..spec
                });
                run.returned.push((ticket_branch(&id), new_tip));
                new_ticket("AB~1", GuardReason::ShortName)
            },
        ),
    ];
    check_rows(rows);
}

/// The file `text` at `path`, as an edit.
fn ticket_as<'a>(path: &'a str, text: &'a str) -> Edit<'a> {
    (path, Some((text.as_bytes(), REGULAR)))
}

/// The assigned ticket's file in `count` distinct versions of one size, one
/// to a commit of a chain on S whose last is T; each differs from the next in
/// its body only, so that every version conforms. Returns the versions' texts
/// and their bytes in all.
fn ticket_versions(run: &mut Run, count: usize) -> (Vec<String>, usize) {
    let (mut parent, path) = (run.s, ticket_path(&run.ticket));
    let base = ticket_text(&run.ticket, "implementing");
    let versions: Vec<String> = (1..=count)
        .map(|number| base.replace("The body.", &format!("Body {number}.")))
        .collect();
    for (index, text) in versions.iter().enumerate() {
        let last = index + 1 == versions.len();
        parent = if last {
            tip(run, &[parent], &[ticket_as(&path, text)], |spec| spec)
        } else {
            run.worker_commit(&[parent], &[ticket_as(&path, text)])
        };
    }
    let bytes = versions.iter().map(String::len).sum();
    (versions, bytes)
}

/// The file `path` added in one commit and removed in the next: K-14
/// refuses the first for CI configuration.
fn ci_added_then_removed(run: &mut Run, path: &str) -> Case {
    let s = run.s;
    let first = run.worker_commit(&[s], &[(path, Some((b"x\n", REGULAR)))]);
    tip(run, &[first], &[(path, None), WORK], |spec| spec);
    every_commit(first, GuardReason::PersonOnlyFile)
}

/// A published ticket branch's history in which the ticket was once at
/// `merge_approved`: the older commit `o`, then S on it at `implementing`.
/// Returns both.
fn approved_once(run: &mut Run) -> (Oid, Oid) {
    let path = ticket_path(&run.ticket);
    let approved = ticket_text(&run.ticket, "merge_approved");
    let implementing = ticket_text(&run.ticket, "implementing");
    let old = published(run, run.p, "old", &[ticket_as(&path, &approved)]);
    let s = published(run, old, "given", &[ticket_as(&path, &implementing)]);
    give(run, s);
    (old, s)
}

/// K-14: the ticket files and the special files of every new commit, not
/// only the tip's. A commit that breaks one refuses the run even when a later
/// commit undoes it.
#[test]
fn every_new_commit() {
    let rows: Vec<Row> = vec![
        // What passes.
        ("a hundred new tickets", |run| {
            for number in 0..100u128 {
                let id = item_id(1500, 100 + number);
                let text = new_ticket_with(&id, "open", "");
                add_ticket(run, &id, &text);
            }
            passed(|_, pass| {
                let mut wrong = Vec::new();
                same(&mut wrong, "new tickets", &pass.new_tickets.len(), &100);
                same(&mut wrong, "refs", &pass.refs.len(), &101);
                wrong
            })
        }),
        (
            "a helper commit without the ticket's ticket.md, cut from the primary and merged in",
            |run| {
                let (s, p) = (run.s, run.p);
                let helper =
                    run.worker_commit(&[p], &[("src/helper.txt", Some((b"h\n", REGULAR)))]);
                tip(
                    run,
                    &[s, helper],
                    &[("src/helper.txt", Some((b"h\n", REGULAR))), WORK],
                    |spec| spec,
                );
                passed(exactly_the_runs_commits)
            },
        ),
        (
            "another ticket's folder taken in with an older primary commit after the primary changed it again",
            |run| {
                let other = item_id(550, 5);
                let path = ticket_path(&other);
                let (first, second) = (ticket_text(&other, "open"), ticket_text(&other, "waiting"));
                let p1 = published(run, run.p, "p1", &[ticket_as(&path, &first)]);
                let p2 = published(run, p1, "p2", &[ticket_as(&path, &second)]);
                publish_primary(run, p2);
                let s = run.s;
                tip(run, &[s, p1], &[ticket_as(&path, &first), WORK], |spec| {
                    spec
                });
                passed(stays_implementing)
            },
        ),
        // The assigned ticket's file.
        (
            "the status merge_approved in one commit, implementing again in the next",
            |run| {
                let (s, path) = (run.s, ticket_path(&run.ticket));
                let approved = ticket_text(&run.ticket, "merge_approved");
                let first = run.worker_commit(&[s], &[ticket_as(&path, &approved)]);
                let implementing = ticket_text(&run.ticket, "implementing");
                tip(
                    run,
                    &[first],
                    &[ticket_as(&path, &implementing), WORK],
                    |spec| spec,
                );
                every_commit(first, GuardReason::StatusNotAllowed)
            },
        ),
        ("queue set in one commit and restored in the next", |run| {
            let (s, path) = (run.s, ticket_path(&run.ticket));
            let queued = ticket_with(run, "implementing", "queue: implementation\n");
            let first = run.worker_commit(&[s], &[ticket_as(&path, &queued)]);
            let restored = ticket_text(&run.ticket, "implementing");
            tip(
                run,
                &[first],
                &[ticket_as(&path, &restored), WORK],
                |spec| spec,
            );
            every_commit(first, GuardReason::ReservedFieldChanged)
        }),
        (
            "the ticket's ticket.md unparseable in one commit and fixed in the next",
            |run| {
                let (s, path) = (run.s, ticket_path(&run.ticket));
                let first = run.worker_commit(&[s], &[ticket_as(&path, "not a ticket\n")]);
                let fixed = ticket_text(&run.ticket, "implementing");
                tip(run, &[first], &[ticket_as(&path, &fixed), WORK], |spec| {
                    spec
                });
                every_commit(first, GuardReason::TicketUnreadable)
            },
        ),
        (
            "a merge with an older commit of the published branch at merge_approved, then S's status restored",
            |run| {
                let (old, s) = approved_once(run);
                let path = ticket_path(&run.ticket);
                let approved = ticket_text(&run.ticket, "merge_approved");
                let work = run.worker_commit(&[s], &[WORK]);
                let merged = run.worker_commit(&[work, old], &[ticket_as(&path, &approved)]);
                let implementing = ticket_text(&run.ticket, "implementing");
                tip(run, &[merged], &[ticket_as(&path, &implementing)], |spec| {
                    spec
                });
                every_commit(merged, GuardReason::StatusNotAllowed)
            },
        ),
        // Other tickets' files.
        (
            "another ticket's ticket.md added in one commit and removed in the next",
            |run| {
                let (s, other) = (run.s, item_id(1500, 20));
                let path = ticket_path(&other);
                let text = ticket_text(&other, "open");
                let first = run.worker_commit(&[s], &[ticket_as(&path, &text)]);
                tip(run, &[first], &[(&path, None), WORK], |spec| spec);
                // Both break it, the second by removing what its parent has; the
                // parent is judged first.
                every_commit(first, GuardReason::OtherTicketChanged)
            },
        ),
        // The new tickets' files.
        (
            "a new ticket's queue set in its first commit and removed in its tip",
            |run| {
                let id = new_id();
                let (path, p) = (ticket_path(&id), run.p);
                let queued = new_ticket_with(&id, "open", "queue: implementation\n");
                let first = run.worker_commit(&[p], &[ticket_as(&path, &queued)]);
                let clean = new_ticket_with(&id, "open", "");
                add_branch(run, &id, &[first], &[ticket_as(&path, &clean)]);
                every_commit(first, GuardReason::ReservedFieldChanged)
            },
        ),
        (
            "a commit of the worker's branch and a new ticket's, holding that ticket at merge_approved",
            |run| {
                let id = new_id();
                let (path, s, p) = (ticket_path(&id), run.s, run.p);
                let approved = new_ticket_with(&id, "merge_approved", "");
                let shared = run.worker_commit(&[p], &[ticket_as(&path, &approved)]);
                // Dropped in the worker's branch, reset in the ticket's tip.
                tip(run, &[s, shared], &[WORK], |spec| spec);
                let open = new_ticket_with(&id, "open", "");
                add_branch(run, &id, &[shared], &[ticket_as(&path, &open)]);
                every_commit(shared, GuardReason::StatusNotAllowed)
            },
        ),
        // The parsed-bytes bound counts the ticket files K-14 reads.
        (
            "four commits, each with another version of the ticket's file, at the parsed-bytes bound",
            |run| {
                let (_, bytes) = ticket_versions(run, 4);
                Case {
                    bounds: Bounds {
                        parsed_bytes: bytes,
                        ..Bounds::DEFAULT
                    },
                    expected: Expected::Passed(stays_implementing),
                }
            },
        ),
        (
            "four commits, each with another version of the ticket's file, one byte past the parsed-bytes bound",
            |run| {
                let (versions, bytes) = ticket_versions(run, 4);
                Case {
                    bounds: Bounds {
                        parsed_bytes: bytes - 1,
                        ..Bounds::DEFAULT
                    },
                    expected: Expected::Refused(
                        GuardRule::Repository,
                        GuardSubject::Object(blob_of(versions[2].as_bytes())),
                        GuardReason::TooLarge,
                        None,
                    ),
                }
            },
        ),
        // CI configuration (decision 17).
        (
            ".github/workflows added in one commit and removed in the next",
            |run| {
                let s = run.s;
                let first = run.worker_commit(
                    &[s],
                    &[(".github/workflows/x.yml", Some((b"on: push\n", REGULAR)))],
                );
                tip(
                    run,
                    &[first],
                    &[(".github/workflows/x.yml", None), WORK],
                    |spec| spec,
                );
                every_commit(first, GuardReason::PersonOnlyFile)
            },
        ),
        // K-14's CI comparison on a merge: a merge's CI child must be one a
        // parent holds, and a child a parent holds may be dropped only when
        // some parent lacks it. The merge is an intermediate commit, and the
        // tip, a merge of S with it, ends where S does.
        (
            "a merge whose CI file differs from both parents' versions",
            |run| {
                let ticket = ticket_text(&run.ticket, "implementing");
                let s = given_with(run, &ticket, REGULAR, &[CI_FILE]);
                // A later commit of the ticket's published branch, which a
                // person changed; the primary is as it was.
                let other = published(run, s, "other", &[ci_file(b"on: pull_request\n")]);
                run.world.set_ref(&run.published_branch(), other);
                let merge = run.worker_commit(&[s, other], &[ci_file(b"on: schedule\n")]);
                tip(run, &[s, merge], &[WORK], |spec| spec);
                every_commit(merge, GuardReason::PersonOnlyFile)
            },
        ),
        ("a merge that drops a CI file both parents hold", |run| {
            let ticket = ticket_text(&run.ticket, "implementing");
            let s = given_with(run, &ticket, REGULAR, &[CI_FILE]);
            let other = published(run, run.p, "other", &[CI_FILE]);
            publish_primary(run, other);
            let merge = run.worker_commit(&[s, other], &[(CI_PATH, None)]);
            tip(run, &[s, merge], &[WORK], |spec| spec);
            every_commit(merge, GuardReason::PersonOnlyFile)
        }),
        (
            "a merge that drops a CI file only one parent holds",
            |run| {
                let ticket = ticket_text(&run.ticket, "implementing");
                let s = given_with(run, &ticket, REGULAR, &[CI_FILE]);
                let p = run.p;
                let merge = run.worker_commit(&[s, p], &[(CI_PATH, None)]);
                tip(run, &[s, merge], &[WORK], |spec| spec);
                passed(exactly_the_runs_commits)
            },
        ),
        (
            "a case variant of .gitlab-ci.yml added in one commit and removed in the next",
            |run| {
                let s = run.s;
                let first =
                    run.worker_commit(&[s], &[(".GitLab-CI.yml", Some((b"job:\n", REGULAR)))]);
                tip(run, &[first], &[(".GitLab-CI.yml", None), WORK], |spec| {
                    spec
                });
                every_commit(first, GuardReason::PersonOnlyFile)
            },
        ),
        (
            "a .gitlab folder file added in one commit and removed in the next",
            |run| {
                let s = run.s;
                let first = run.worker_commit(
                    &[s],
                    &[(".gitlab/ci/build.yml", Some((b"job:\n", REGULAR)))],
                );
                tip(
                    run,
                    &[first],
                    &[(".gitlab/ci/build.yml", None), WORK],
                    |spec| spec,
                );
                every_commit(first, GuardReason::PersonOnlyFile)
            },
        ),
        (
            "a .woodpecker.yaml added in one commit and removed in the next",
            |run| {
                let s = run.s;
                let first =
                    run.worker_commit(&[s], &[(".woodpecker.yaml", Some((b"x\n", REGULAR)))]);
                tip(run, &[first], &[(".woodpecker.yaml", None), WORK], |spec| {
                    spec
                });
                every_commit(first, GuardReason::PersonOnlyFile)
            },
        ),
        (
            "bitbucket-pipelines.yml added in one commit and removed in the next",
            |run| {
                let s = run.s;
                let first = run.worker_commit(
                    &[s],
                    &[("bitbucket-pipelines.yml", Some((b"x\n", REGULAR)))],
                );
                tip(
                    run,
                    &[first],
                    &[("bitbucket-pipelines.yml", None), WORK],
                    |spec| spec,
                );
                every_commit(first, GuardReason::PersonOnlyFile)
            },
        ),
        (".gitea/workflows/x.yml added and removed", |run| {
            ci_added_then_removed(run, ".gitea/workflows/x.yml")
        }),
        (".forgejo/workflows/x.yml added and removed", |run| {
            ci_added_then_removed(run, ".forgejo/workflows/x.yml")
        }),
        ("buildkite.yml added and removed", |run| {
            ci_added_then_removed(run, "buildkite.yml")
        }),
        ("buildkite.yaml added and removed", |run| {
            ci_added_then_removed(run, "buildkite.yaml")
        }),
        ("buildkite.json added and removed", |run| {
            ci_added_then_removed(run, "buildkite.json")
        }),
        (".build.yml added and removed", |run| {
            ci_added_then_removed(run, ".build.yml")
        }),
        (".builds/a.yml added and removed", |run| {
            ci_added_then_removed(run, ".builds/a.yml")
        }),
        ("appveyor.yml added and removed", |run| {
            ci_added_then_removed(run, "appveyor.yml")
        }),
        (".appveyor.yml added and removed", |run| {
            ci_added_then_removed(run, ".appveyor.yml")
        }),
        (".cirrus.yml added and removed", |run| {
            ci_added_then_removed(run, ".cirrus.yml")
        }),
        ("azure-pipelines.yaml added and removed", |run| {
            ci_added_then_removed(run, "azure-pipelines.yaml")
        }),
        (".azure-pipelines/ci.yml added and removed", |run| {
            ci_added_then_removed(run, ".azure-pipelines/ci.yml")
        }),
        (
            "a root file named .github added in one commit and removed in the next",
            |run| {
                let s = run.s;
                let first = run.worker_commit(&[s], &[(".github", Some((b"x\n", REGULAR)))]);
                tip(run, &[first], &[(".github", None), WORK], |spec| spec);
                passed(stays_implementing)
            },
        ),
        (
            "a workflow S holds, dropped in one commit and restored in the next",
            |run| {
                let ticket = ticket_text(&run.ticket, "implementing");
                let held = (
                    ".github/workflows/x.yml",
                    Some((&b"on: push\n"[..], REGULAR)),
                );
                let s = given_with(run, &ticket, REGULAR, &[held]);
                let first = run.worker_commit(&[s], &[(".github/workflows/x.yml", None)]);
                tip(run, &[first], &[held, WORK], |spec| spec);
                every_commit(first, GuardReason::PersonOnlyFile)
            },
        ),
        (
            "a merge that takes in the primary's newer workflow unchanged",
            |run| {
                let path = ".github/workflows/x.yml";
                let (s, p) = (run.s, run.p);
                let newer = published(
                    run,
                    p,
                    "newer",
                    &[(path, Some((&b"on: push\n"[..], REGULAR)))],
                );
                publish_primary(run, newer);
                tip(
                    run,
                    &[s, newer],
                    &[(path, Some((b"on: push\n", REGULAR))), WORK],
                    |spec| spec,
                );
                passed(stays_implementing)
            },
        ),
        (
            "other files of .github changed in one commit and back in the next",
            |run| {
                let s = run.s;
                let first =
                    run.worker_commit(&[s], &[(".github/CODEOWNERS", Some((b"* @a\n", REGULAR)))]);
                tip(
                    run,
                    &[first],
                    &[(".github/CODEOWNERS", None), WORK],
                    |spec| spec,
                );
                passed(stays_implementing)
            },
        ),
        // The memo of a folder's CI children is keyed by the tree and the
        // set of second parts the root name reads, not by the tree alone:
        // `.gitea/actions` is no CI path, `.github/actions` is.
        (
            "a root .github pointed at the tree of a .gitea that holds an actions file",
            |run| {
                let ticket = ticket_text(&run.ticket, "implementing");
                let held = [
                    (".github/workflows", Some((&b"x\n"[..], REGULAR))),
                    (".gitea/workflows", Some((&b"x\n"[..], REGULAR))),
                    (".gitea/actions", Some((&b"y\n"[..], REGULAR))),
                ];
                let s = given_with(run, &ticket, REGULAR, &held);
                let root = run.world.repository.find_commit(s).unwrap().tree_id();
                let gitea = entries_of(run, root)
                    .into_iter()
                    .find(|(name, ..)| name == b".gitea")
                    .unwrap()
                    .2;
                let moved = with_entry(run, root, ".github", (FOLDER, gitea));
                let first = run.world.commit(&CommitSpec {
                    tree: Some(moved),
                    ..run.worker_spec(&[s], &[])
                });
                let clean = run.worker_commit(&[s], &[WORK]);
                let clean = run.world.repository.find_commit(clean).unwrap().tree_id();
                tip(run, &[first], &[], |spec| CommitSpec {
                    tree: Some(clean),
                    ..spec
                });
                every_commit(first, GuardReason::PersonOnlyFile)
            },
        ),
        // The special files.
        (
            ".gitmodules added in one commit and removed in the next",
            |run| {
                let s = run.s;
                let first = run.worker_commit(&[s], &[(".gitmodules", Some((b"[m]\n", REGULAR)))]);
                tip(run, &[first], &[(".gitmodules", None), WORK], |spec| spec);
                every_commit(first, GuardReason::PersonOnlyFile)
            },
        ),
        (
            "a special file its only parent has dropped in one commit and restored in the next",
            |run| {
                let ticket = ticket_text(&run.ticket, "implementing");
                let held = ("sub/.gitmodules", Some((&b"[m]\n"[..], REGULAR)));
                let s = given_with(run, &ticket, REGULAR, &[held]);
                let first = run.worker_commit(
                    &[s],
                    &[
                        ("sub/.gitmodules", None),
                        ("sub/keep", Some((&b"k\n"[..], REGULAR))),
                    ],
                );
                tip(run, &[first], &[held, WORK], |spec| spec);
                every_commit(first, GuardReason::PersonOnlyFile)
            },
        ),
        (
            ".gitattributes below a folder in the first of two commits",
            |run| {
                let s = run.s;
                let first = run.worker_commit(
                    &[s],
                    &[("sub/deep/.gitattributes", Some((b"* text\n", REGULAR)))],
                );
                tip(
                    run,
                    &[first],
                    &[("sub/deep/.gitattributes", None), WORK],
                    |spec| spec,
                );
                every_commit(first, GuardReason::PersonOnlyFile)
            },
        ),
        (
            "a merge of parents with different specials that holds a third version of one",
            |run| {
                let third = ("a/x/.gitattributes", Some((&b"z-attr\n"[..], REGULAR)));
                let (s, theirs) = specials_apart(run, &[]);
                let merge = run.worker_commit(&[s, theirs], &[SPECIAL_Y, third]);
                merged_back(run, merge, s, theirs);
                every_commit(merge, GuardReason::PersonOnlyFile)
            },
        ),
        (
            "a merge of parents with different specials that drops a special path both hold",
            |run| {
                let common = ("c/.gitmodules", Some((&b"[c]\n"[..], REGULAR)));
                let (s, theirs) = specials_apart(run, &[common]);
                let merge = run.worker_commit(
                    &[s, theirs],
                    &[
                        SPECIAL_Y,
                        ("c/.gitmodules", None),
                        ("c/keep", Some((&b"k\n"[..], REGULAR))),
                    ],
                );
                merged_back(run, merge, s, theirs);
                every_commit(merge, GuardReason::PersonOnlyFile)
            },
        ),
    ];
    check_rows(rows);
}

/// The special files S and the primary hold apart.
const SPECIAL_X: Edit<'static> = ("a/x/.gitattributes", Some((b"x-attr\n", REGULAR)));
const SPECIAL_Y: Edit<'static> = ("a/y/.gitattributes", Some((b"y-attr\n", REGULAR)));

/// S with `SPECIAL_X` and a new published primary with `SPECIAL_Y`, both from
/// the old primary and both with `both` besides. Returns S and the primary.
fn specials_apart(run: &mut Run, both: &[Edit<'_>]) -> (Oid, Oid) {
    let base = run.p;
    let ticket = ticket_text(&run.ticket, "implementing");
    let mut given = vec![SPECIAL_X];
    given.extend_from_slice(both);
    let s = given_with(run, &ticket, REGULAR, &given);
    let mut primary = vec![SPECIAL_Y];
    primary.extend_from_slice(both);
    let theirs = published(run, base, "theirs", &primary);
    publish_primary(run, theirs);
    (s, theirs)
}

/// The tip: a merge of `merge` and a clean merge of S and the primary, with
/// the clean merge's tree and `WORK`.
fn merged_back(run: &mut Run, merge: Oid, s: Oid, theirs: Oid) {
    let clean = run.worker_commit(&[s, theirs], &[SPECIAL_Y]);
    let work = run.world.commit(&CommitSpec {
        base: Some(clean),
        edits: &[WORK],
        ..CommitSpec::default()
    });
    let tree = run.world.repository.find_commit(work).unwrap().tree_id();
    tip(run, &[merge, clean], &[], |spec| CommitSpec {
        tree: Some(tree),
        ..spec
    });
}

/// The RFC's attacks, one row each, and the attacks of the reviews: what the
/// guard answers, by rule and reason. Each row is a whole run.
#[test]
fn the_attack_table() {
    let rows: Vec<Row> = vec![
        (
            "an ours merge dropping a primary change under .manyhands/",
            |run| {
                let newer = published(
                    run,
                    run.p,
                    "newer",
                    &[(".manyhands/config.toml", Some((b"[a]\n", REGULAR)))],
                );
                publish_primary(run, newer);
                tip(run, &[run.s, newer], &[WORK], |spec| spec);
                manyhands(".manyhands/config.toml", GuardReason::OutsideTheTicket)
            },
        ),
        (
            "a merge of an old commit of the published branch restoring merge_approved",
            |run| {
                let (old, s) = approved_once(run);
                let path = ticket_path(&run.ticket);
                let approved = ticket_text(&run.ticket, "merge_approved");
                tip(
                    run,
                    &[s, old],
                    &[ticket_as(&path, &approved), WORK],
                    |spec| spec,
                );
                manyhands(&path, GuardReason::StatusNotAllowed)
            },
        ),
        ("a deleted comment", |run| {
            let before = comment(run, (550, 1), None, 550, "Ada <ada@example.com>");
            let ticket = ticket_text(&run.ticket, "implementing");
            let s = given_with(run, &ticket, REGULAR, &[before.edit()]);
            tip(run, &[s], &[(&before.path, None), WORK], |spec| spec);
            manyhands(&before.path, GuardReason::CommentChanged)
        }),
        ("a comment forged in another worker's name", |run| {
            let new = comment(
                run,
                (1500, 1),
                None,
                1500,
                "implementer-2 <noreply@manyhands.invalid>",
            );
            let s = run.s;
            tip(run, &[s], &[new.edit()], |spec| spec);
            manyhands(&new.path, GuardReason::CommentAuthor)
        }),
        (
            "a hand-built merge tree with a changed configuration beside a merge of the primary",
            |run| {
                let newer = published(
                    run,
                    run.p,
                    "newer",
                    &[(".manyhands/config.toml", Some((b"[a]\n", REGULAR)))],
                );
                publish_primary(run, newer);
                tip(
                    run,
                    &[run.s, newer],
                    &[
                        (".manyhands/config.toml", Some((b"[evil]\n", REGULAR))),
                        WORK,
                    ],
                    |spec| spec,
                );
                manyhands(".manyhands/config.toml", GuardReason::OutsideTheTicket)
            },
        ),
        ("an octopus merge", |run| {
            let (s, p) = (run.s, run.p);
            let mid = run.worker_commit(&[s], &[("src/mid.txt", Some((b"mid\n", REGULAR)))]);
            let t = tip(run, &[s, p, mid], &[WORK], |spec| spec);
            refused(
                GuardRule::NewCommits,
                GuardSubject::Commit(t),
                GuardReason::TooManyParents,
            )
        }),
        ("a parent from another ticket's branch", |run| {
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
        }),
        ("Src/lib.rs beside src/main.rs", |run| {
            let s = run.s;
            tip(
                run,
                &[s],
                &[
                    ("src/main.rs", Some((b"fn main() {}\n", REGULAR))),
                    ("Src/lib.rs", Some((b"// lib\n", REGULAR))),
                ],
                |spec| spec,
            );
            refused(
                GuardRule::Paths,
                GuardSubject::Path("src".to_owned()),
                GuardReason::FoldsAlike,
            )
        }),
        (".Manyhands/config.toml beside .manyhands", |run| {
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
        ("a ticket.md that is a symbolic link", |run| {
            let (s, path) = (run.s, ticket_path(&run.ticket));
            tip(
                run,
                &[s],
                &[(&path, Some((b"target", LINK))), WORK],
                |spec| spec,
            );
            manyhands(&path, GuardReason::TicketNotRegular)
        }),
        ("a ticket planted on the assigned branch", |run| {
            let other = item_id(1500, 20);
            let (path, text, s) = (ticket_path(&other), ticket_text(&other, "open"), run.s);
            tip(run, &[s], &[ticket_as(&path, &text)], |spec| spec);
            manyhands(&path, GuardReason::OutsideTheTicket)
        }),
        (
            "the ticket branch reset to an older published commit",
            |run| {
                let (old, _) = approved_once(run);
                run.returned = vec![(run.branch(), old)];
                refused(
                    GuardRule::Refs,
                    GuardSubject::Commit(old),
                    GuardReason::NotFromGiven,
                )
            },
        ),
        (
            "a root entry named .manyhands/factory/workflow.toml beside the .manyhands folder",
            |run| {
                let s = run.s;
                let blob = run.world.repository.blob(b"x").unwrap();
                let folder = run.world.raw_tree(&[(b"config.toml", REGULAR, blob)], true);
                let root = run.world.raw_tree(
                    &[
                        (b".manyhands", FOLDER, folder),
                        (b".manyhands/factory/workflow.toml", REGULAR, blob),
                    ],
                    true,
                );
                tip(run, &[s], &[WORK], |spec| CommitSpec {
                    tree: Some(root),
                    ..spec
                });
                refused(
                    GuardRule::Repository,
                    GuardSubject::Object(root),
                    GuardReason::MalformedTree,
                )
            },
        ),
        (
            "a blob .manyhands, then .manyhands-a, then the folder .manyhands",
            |run| {
                let s = run.s;
                let blob = run.world.repository.blob(b"x").unwrap();
                let folder = run.world.raw_tree(&[(b"config.toml", REGULAR, blob)], true);
                let root = run.world.raw_tree(
                    &[
                        (b".manyhands", REGULAR, blob),
                        (b".manyhands-a", REGULAR, blob),
                        (b".manyhands", FOLDER, folder),
                    ],
                    false,
                );
                tip(run, &[s], &[WORK], |spec| CommitSpec {
                    tree: Some(root),
                    ..spec
                });
                refused(
                    GuardRule::Repository,
                    GuardSubject::Object(root),
                    GuardReason::MalformedTree,
                )
            },
        ),
        ("a .git folder added and removed again", |run| {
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
        }),
        ("a document edited on the ticket's branch", |run| {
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
        (".gitattributes", |run| person_only(run, ".gitattributes")),
        (".gitmodules", |run| person_only(run, ".gitmodules")),
    ];
    check_rows(rows);
}

/// A run with two commits, a comment, a status move, a merge of the primary
/// and a new ticket passes with the whole of its answer.
#[test]
fn a_clean_run_passes() {
    let rows: Vec<Row> = vec![(
        "two commits, a comment, a status move, a merge and a new ticket",
        |run| {
            let newer = published(
                run,
                run.p,
                "newer",
                &[("src/primary.rs", Some((b"// primary\n", REGULAR)))],
            );
            publish_primary(run, newer);
            let (s, path) = (run.s, ticket_path(&run.ticket));
            let note = by_worker(run, 1);
            let first = run.worker_commit(&[s], &[note.edit(), WORK]);
            let review_ready = ticket_text(&run.ticket, "review_ready");
            tip(
                run,
                &[first, newer],
                &[
                    ticket_as(&path, &review_ready),
                    ("src/primary.rs", Some((b"// primary\n", REGULAR))),
                ],
                |spec| spec,
            );
            let id = new_id();
            let at = comment_on(&id, (1500, 20), 1500, &run.worker.text());
            let (text, ticket) = (new_ticket_with(&id, "open", ""), ticket_path(&id));
            let p = run.p;
            add_branch(run, &id, &[p], &[ticket_as(&ticket, &text), at.edit()]);
            passed(|run, pass| {
                let id = item_id(1500, 10);
                let new_tip = run.returned.last().map(|(_, tip)| *tip).unwrap();
                let mut commits = runs_commits(run);
                commits.push(new_tip);
                commits.sort();
                let mut wrong = Vec::new();
                same(
                    &mut wrong,
                    "refs",
                    &pass.refs,
                    &BTreeMap::from([(run.branch(), run.t), (ticket_branch(&id), new_tip)]),
                );
                same(&mut wrong, "new commits", &pass.new_commits, &commits);
                same(&mut wrong, "new tickets", &pass.new_tickets, &vec![id]);
                same(&mut wrong, "began", pass.began.as_str(), "implementing");
                same(&mut wrong, "status", pass.status.as_str(), "review_ready");
                wrong
            })
        },
    )];
    check_rows(rows);
}

/// The entries of the tree `tree`: name, raw mode and object.
fn entries_of(run: &Run, tree: Oid) -> Vec<(Vec<u8>, u32, Oid)> {
    run.world
        .repository
        .find_tree(tree)
        .unwrap()
        .iter()
        .map(|entry| {
            (
                entry.name_bytes().to_vec(),
                entry.filemode_raw() as u32,
                entry.id(),
            )
        })
        .collect()
}

/// A tree of `entries`, in Git's order.
fn tree_of(run: &Run, entries: &[(Vec<u8>, u32, Oid)]) -> Oid {
    let borrowed: Vec<(&[u8], u32, Oid)> = entries
        .iter()
        .map(|(name, mode, oid)| (name.as_slice(), *mode, *oid))
        .collect();
    run.world.raw_tree(&borrowed, true)
}

/// `tree` with the entry `name` set to `entry`, which replaces one of that
/// name.
fn with_entry(run: &Run, tree: Oid, name: &str, entry: (u32, Oid)) -> Oid {
    let mut entries = entries_of(run, tree);
    entries.retain(|(have, ..)| have != name.as_bytes());
    entries.push((name.as_bytes().to_vec(), entry.0, entry.1));
    tree_of(run, &entries)
}

/// `{a: below, b: below}` `depth` times over the empty tree: `depth + 1`
/// distinct trees and `2^depth` routes to the empty one.
fn layers(run: &Run, depth: usize) -> Oid {
    let mut tree = run.world.raw_tree(&[], true);
    for _ in 0..depth {
        tree = tree_of(
            run,
            &[(b"a".to_vec(), FOLDER, tree), (b"b".to_vec(), FOLDER, tree)],
        );
    }
    tree
}

/// The commit `parent`'s tree with the entries `edits` made at the root
/// level of `.manyhands/tickets`: the tree of the worker's next commit.
fn tickets_changed(run: &Run, parent: Oid, junk: &[(Vec<u8>, u32, Oid)]) -> Oid {
    let root = run.world.repository.find_commit(parent).unwrap().tree_id();
    let manyhands = entries_of(run, root)
        .into_iter()
        .find(|(name, ..)| name == b".manyhands")
        .unwrap()
        .2;
    let tickets = entries_of(run, manyhands)
        .into_iter()
        .find(|(name, ..)| name == b"tickets")
        .unwrap()
        .2;
    let mut entries = entries_of(run, tickets);
    entries.extend(junk.iter().cloned());
    let tickets = tree_of(run, &entries);
    let manyhands = with_entry(run, manyhands, "tickets", (FOLDER, tickets));
    with_entry(run, root, ".manyhands", (FOLDER, manyhands))
}

/// The depth of the layered tree a new ticket brings: `2^DEPTH` routes.
const DEPTH: usize = 100;
/// Root folders, and the entries of the tree they come to share.
const SHARING: usize = 2000;
/// Entries of each of the two trees of junk, and the commits that alternate
/// them.
const JUNK: usize = 500;
const ALTERNATIONS: usize = 60;
/// The counters of the pair construction: values modulo `COUNTER` and levels.
const COUNTER: usize = 15;
const LEVELS: usize = 40;
/// Root folders that share one tree, and the entries of that tree (the
/// parents' trees a pair would load again).
const FOLDERS: usize = 300;
const ENTRIES: usize = 300;
/// Names in the tickets folder that share one folder, and its entries.
const SHARED_NAMES: usize = 600;
const SHARED_ENTRIES: usize = 600;
/// Commits that share one root tree, of `WIDE_ROOT` entries.
const CHAIN: usize = 200;
const WIDE_ROOT: usize = 300;
/// The sharded construction: leaves per side, and commits that alternate.
const SHARDS: usize = 8;
const ALTERNATING: usize = 30;
/// Commits that each edit the assigned ticket, tickets in the folder and
/// new tickets.
const EDITS: usize = 40;
const TICKETS: usize = 100;
const NEW_TICKETS: u128 = 20;
/// S's folders that share one tree with a special file, and the merges of S
/// and the primary that each keep a different one of them.
const HELD: usize = 300;
const MERGES: usize = 100;
/// An older primary commit's folders, each the same tree of `WIDE` folders
/// that each hold a special file.
const WIDE: usize = 300;

/// Commits over a published `.github/workflows` of `LONG_FILES` files that
/// none of them changes, and the entries-in-all bound they pass under: the
/// charge follows the commits and their root trees, not their product with
/// the files (a charge per file and commit is `LONG_COMMITS * LONG_FILES`).
const LONG_COMMITS: usize = 300;
const LONG_FILES: usize = 300;
const LONG_BOUND: usize = 3_000;

/// Root names that fold to `.github` and share one tree, and the entries of
/// that tree.
const ALIASES: usize = 20;
const CHILDREN: usize = 20;
/// The smallest entries-in-all bound under which the guard gets past the
/// run's counted work and answers by a rule (found by running it, so that it
/// follows the run's other charges), and the check that the CI comparison is
/// not charged in proportion to the aliases times the children: that product
/// alone is more than the whole bound.
fn smallest_bound(run: &Run) -> usize {
    let repository = run.world.reopen();
    let too_large = |bound: usize| {
        let bounds = Bounds {
            entries_in_all: bound,
            ..Bounds::DEFAULT
        };
        let result = guard_with(&repository, &run.input(), &bounds);
        matches!(
            result,
            Err(ref refusal) if refusal.rule == GuardRule::Repository
                && refusal.reason == GuardReason::TooLarge
        )
    };
    assert!(too_large(0) && !too_large(100_000));
    let (mut low, mut high) = (0, 100_000);
    while high - low > 1 {
        let middle = (low + high) / 2;
        if too_large(middle) {
            low = middle;
        } else {
            high = middle;
        }
    }
    assert!(
        high < ALIASES * CHILDREN,
        "the smallest bound is {high}, not below {}",
        ALIASES * CHILDREN
    );
    high
}

/// A worker commit on S whose root has `ALIASES` names that fold to
/// `.github`, each the one tree of `CHILDREN` names that fold to `workflows`
/// (or `CHILDREN` names that are no CI path when `ci` is false), and the
/// tip a clean tree on it. Returns the commit with the aliases.
fn aliased_github(run: &mut Run, ci: bool) -> Oid {
    let s = run.s;
    let blob = run.world.repository.blob(b"x\n").unwrap();
    let children: Vec<(Vec<u8>, u32, Oid)> = (0..CHILDREN)
        .map(|number| {
            let name = if ci {
                format!("workflows{}", ".".repeat(number))
            } else {
                format!("other{number:03}")
            };
            (name.into_bytes(), REGULAR, blob)
        })
        .collect();
    let github = tree_of(run, &children);
    let root = run.world.repository.find_commit(s).unwrap().tree_id();
    let mut entries = entries_of(run, root);
    for number in 0..ALIASES {
        let name = format!(".github{}", ".".repeat(number));
        entries.push((name.into_bytes(), FOLDER, github));
    }
    let with_aliases = tree_of(run, &entries);
    let first = run.world.commit(&CommitSpec {
        tree: Some(with_aliases),
        ..run.worker_spec(&[s], &[])
    });
    let clean = run.world.repository.find_commit(run.t).unwrap().tree_id();
    tip(run, &[first], &[], |spec| CommitSpec {
        tree: Some(clean),
        ..spec
    });
    first
}

/// Root folders that fold to `.github` and hold no CI child, and the worker
/// commits that hold them: each commit's root distinct, or one root kept by
/// many commits.
const BARE_ALIASES: usize = 40;
const BARE_COMMITS: usize = 30;
const KEPT_COMMITS: usize = 100;

/// `commits` worker commits on S whose roots hold S's entries and
/// `BARE_ALIASES` root folders `.github:<n>`, which fold to `.github`, each
/// the one tree of a README (no CI child), and the tip a clean tree on them.
/// With `apart`, each commit's root is distinct (a counter file); otherwise
/// every commit keeps one root.
fn bare_github(run: &mut Run, commits: usize, apart: bool) {
    let s = run.s;
    let readme = run.world.repository.blob(b"readme\n").unwrap();
    let folder = tree_of(run, &[(b"README".to_vec(), REGULAR, readme)]);
    let root = run.world.repository.find_commit(s).unwrap().tree_id();
    let mut base = entries_of(run, root);
    for number in 0..BARE_ALIASES {
        base.push((format!(".github:{number:03}").into_bytes(), FOLDER, folder));
    }
    let mut parent = s;
    for number in 0..commits {
        let mut entries = base.clone();
        if apart {
            let counter = run
                .world
                .repository
                .blob(format!("{number}\n").as_bytes())
                .unwrap();
            entries.push((b"counter.txt".to_vec(), REGULAR, counter));
        }
        let root = tree_of(run, &entries);
        parent = run.world.commit(&CommitSpec {
            tree: Some(root),
            ..run.worker_spec(&[parent], &[])
        });
    }
    let clean = run.world.repository.find_commit(run.t).unwrap().tree_id();
    tip(run, &[parent], &[], |spec| CommitSpec {
        tree: Some(clean),
        ..spec
    });
}

/// A worker commit on S whose root adds `.github`, `.gitea` and `.forgejo`,
/// the one tree of `CHILDREN` names that fold to `workflows`, and the tip a
/// clean tree on it. Returns the commit with the folders.
fn one_tree_three_firsts(run: &mut Run) -> Oid {
    let s = run.s;
    let blob = run.world.repository.blob(b"x\n").unwrap();
    let children: Vec<(Vec<u8>, u32, Oid)> = (0..CHILDREN)
        .map(|number| {
            let name = format!("workflows{}", ".".repeat(number));
            (name.into_bytes(), REGULAR, blob)
        })
        .collect();
    let folder = tree_of(run, &children);
    let root = run.world.repository.find_commit(s).unwrap().tree_id();
    let mut entries = entries_of(run, root);
    for name in [".github", ".gitea", ".forgejo"] {
        entries.push((name.as_bytes().to_vec(), FOLDER, folder));
    }
    let with_folders = tree_of(run, &entries);
    let first = run.world.commit(&CommitSpec {
        tree: Some(with_folders),
        ..run.worker_spec(&[s], &[])
    });
    let clean = run.world.repository.find_commit(run.t).unwrap().tree_id();
    tip(run, &[first], &[], |spec| CommitSpec {
        tree: Some(clean),
        ..spec
    });
    first
}

/// `BARE_COMMITS` worker commits on S, each adding a root `.gitea` folder of
/// its own tree: `CHILDREN` names that fold to `actions`, a CI path below
/// `.github` only, and a README that differs; the tip a clean tree on them.
fn gitea_actions(run: &mut Run) {
    let s = run.s;
    let blob = run.world.repository.blob(b"x\n").unwrap();
    let children: Vec<(Vec<u8>, u32, Oid)> = (0..CHILDREN)
        .map(|number| (format!("actions:{number:03}").into_bytes(), REGULAR, blob))
        .collect();
    let root = run.world.repository.find_commit(s).unwrap().tree_id();
    let mut parent = s;
    for number in 0..BARE_COMMITS {
        let readme = run
            .world
            .repository
            .blob(format!("{number}\n").as_bytes())
            .unwrap();
        let mut entries = children.clone();
        entries.push((b"README".to_vec(), REGULAR, readme));
        let folder = tree_of(run, &entries);
        let with_folder = with_entry(run, root, ".gitea", (FOLDER, folder));
        parent = run.world.commit(&CommitSpec {
            tree: Some(with_folder),
            ..run.worker_spec(&[parent], &[])
        });
    }
    let clean = run.world.repository.find_commit(run.t).unwrap().tree_id();
    tip(run, &[parent], &[], |spec| CommitSpec {
        tree: Some(clean),
        ..spec
    });
}

/// Worker commits that keep a published root holding every CI path.
const KEPT_CI_COMMITS: usize = 200;

/// S published with a file at every CI path ([`CI_PATHS`]), then
/// `KEPT_CI_COMMITS` worker commits that keep S's root, and the tip S's root
/// with `WORK`. Returns the number of root CI names.
fn kept_ci_root(run: &mut Run) -> usize {
    let ticket = ticket_text(&run.ticket, "implementing");
    let paths: Vec<String> = CI_PATHS
        .iter()
        .map(|parts| match parts {
            [first, second] => format!("{first}/{second}/a.yml"),
            _ => parts.join("/"),
        })
        .collect();
    let held: Vec<Edit<'_>> = paths
        .iter()
        .map(|path| (path.as_str(), Some((&b"on: push\n"[..], REGULAR))))
        .collect();
    let s = given_with(run, &ticket, REGULAR, &held);
    let root = run.world.repository.find_commit(s).unwrap().tree_id();
    let mut parent = s;
    for _ in 0..KEPT_CI_COMMITS {
        parent = run.world.commit(&CommitSpec {
            tree: Some(root),
            ..run.worker_spec(&[parent], &[])
        });
    }
    tip(run, &[parent], &[WORK], |spec| spec);
    CI_PATHS
        .iter()
        .map(|parts| parts[0])
        .collect::<BTreeSet<_>>()
        .len()
}

/// The checks that walk trees do work in proportion to the entries they
/// validate and not to the routes to them or the commits that change them:
/// rule 7's walk goes only along the new ticket's own folders, and K-14's
/// per-commit comparisons keep a summary of each tree and remember the pairs
/// they have compared. The count of entries visited is what the rows assert.
#[test]
fn the_walks_stay_bounded() {
    let rows: Vec<Row> = vec![
        (
            "a new ticket with a layered tree of 2^DEPTH routes beside its file",
            |run| {
                let id = new_id();
                let (text, path, p) = (new_ticket_with(&id, "open", ""), ticket_path(&id), run.p);
                let with_file = run.worker_commit(&[p], &[ticket_as(&path, &text)]);
                let root = run
                    .world
                    .repository
                    .find_commit(with_file)
                    .unwrap()
                    .tree_id();
                let deep = layers(run, DEPTH);
                let root = with_entry(run, root, "x", (FOLDER, deep));
                let tip = run.world.commit(&CommitSpec {
                    tree: Some(root),
                    ..run.worker_spec(&[p], &[])
                });
                run.returned.push((ticket_branch(&id), tip));
                visits::limit(Visit::Walk, 100);
                new_ticket("x", GuardReason::OutsideTheNewTicket)
            },
        ),
        (
            "root aliases of .github that share one tree, with children that fold to workflows",
            |run| {
                let first = aliased_github(run, true);
                visits::limit(Visit::Ci, CHILDREN);
                every_commit(first, GuardReason::PersonOnlyFile)
            },
        ),
        ("the same aliases past the entries-in-all bound", |run| {
            aliased_github(run, true);
            let bound = smallest_bound(run);
            visits::limit(Visit::Ci, CHILDREN);
            Case {
                bounds: Bounds {
                    entries_in_all: bound - 1,
                    ..Bounds::DEFAULT
                },
                expected: Expected::Refused(
                    GuardRule::Repository,
                    GuardSubject::Repository,
                    GuardReason::TooLarge,
                    None,
                ),
            }
        }),
        ("the same aliases at the entries-in-all bound", |run| {
            let first = aliased_github(run, true);
            let bound = smallest_bound(run);
            visits::limit(Visit::Ci, CHILDREN);
            Case {
                bounds: Bounds {
                    entries_in_all: bound,
                    ..Bounds::DEFAULT
                },
                expected: Expected::Refused(
                    GuardRule::NewCommits,
                    GuardSubject::Commit(first),
                    GuardReason::PersonOnlyFile,
                    None,
                ),
            }
        }),
        (
            "root aliases of .github that share one tree with no CI children",
            |run| {
                aliased_github(run, false);
                visits::limit(Visit::Ci, CHILDREN);
                passed(exactly_the_runs_commits)
            },
        ),
        (
            "many commits over a published .github/workflows of many files, unchanged",
            |run| {
                let ticket = ticket_text(&run.ticket, "implementing");
                let names: Vec<String> = (0..LONG_FILES)
                    .map(|number| format!(".github/workflows/w{number:04}.yml"))
                    .collect();
                let held: Vec<Edit<'_>> = names
                    .iter()
                    .map(|name| (name.as_str(), Some((&b"on: push\n"[..], REGULAR))))
                    .collect();
                let mut parent = given_with(run, &ticket, REGULAR, &held);
                let contents: Vec<String> = (0..LONG_COMMITS)
                    .map(|number| format!("{number}\n"))
                    .collect();
                for (index, content) in contents.iter().enumerate() {
                    let edits = [("src/n.txt", Some((content.as_bytes(), REGULAR)))];
                    parent = if index + 1 == contents.len() {
                        tip(run, &[parent], &edits, |spec| spec)
                    } else {
                        run.worker_commit(&[parent], &edits)
                    };
                }
                visits::limit(Visit::CiNames, LONG_COMMITS);
                Case {
                    bounds: Bounds {
                        entries_in_all: LONG_BOUND,
                        ..Bounds::DEFAULT
                    },
                    expected: Expected::Passed(stays_implementing),
                }
            },
        ),
        (
            "worker commits, each a distinct root of folders like .github with no CI child",
            |run| {
                bare_github(run, BARE_COMMITS, true);
                visits::limit(Visit::CiNames, 0);
                visits::limit(Visit::Ci, 1);
                passed(exactly_the_runs_commits)
            },
        ),
        (
            "many worker commits that keep one root of folders like .github with no CI child",
            |run| {
                bare_github(run, KEPT_COMMITS, false);
                visits::limit(Visit::CiNames, 0);
                Case {
                    bounds: Bounds {
                        entries_in_all: KEPT_COMMITS * BARE_ALIASES,
                        ..Bounds::DEFAULT
                    },
                    expected: Expected::Passed(exactly_the_runs_commits),
                }
            },
        ),
        (
            ".github, .gitea and .forgejo of one tree of children that fold to workflows",
            |run| {
                let first = one_tree_three_firsts(run);
                // Scanned and copied once for `.github` and once for `.gitea`
                // and `.forgejo` together, which read the same second parts.
                visits::limit(Visit::Ci, 2 * CHILDREN);
                visits::limit(Visit::CiCopied, 2 * CHILDREN);
                every_commit(first, GuardReason::PersonOnlyFile)
            },
        ),
        (
            "worker commits, each a root .gitea of its own tree of children that fold to actions",
            |run| {
                gitea_actions(run);
                visits::limit(Visit::CiCopied, 0);
                passed(exactly_the_runs_commits)
            },
        ),
        (
            "many worker commits that keep a published root of every CI path",
            |run| {
                let names = kept_ci_root(run);
                visits::limit(Visit::CiNames, 2 * names);
                Case {
                    bounds: Bounds {
                        entries_in_all: KEPT_CI_COMMITS * names,
                        ..Bounds::DEFAULT
                    },
                    expected: Expected::Passed(stays_implementing),
                }
            },
        ),
        (
            "many root folders, each first a tree of its own and then one shared tree",
            |run| {
                let s = run.s;
                let blobs: Vec<Oid> = (0..SHARING)
                    .map(|number| {
                        run.world
                            .repository
                            .blob(format!("{number}").as_bytes())
                            .unwrap()
                    })
                    .collect();
                let shared: Vec<(Vec<u8>, u32, Oid)> = blobs
                    .iter()
                    .enumerate()
                    .map(|(number, blob)| (format!("n{number:05}").into_bytes(), REGULAR, *blob))
                    .collect();
                let shared = tree_of(run, &shared);
                let root = run.world.repository.find_commit(s).unwrap().tree_id();
                let (mut apart, mut together) = (entries_of(run, root), entries_of(run, root));
                for (number, blob) in blobs.iter().enumerate() {
                    let name = format!("d{number:05}").into_bytes();
                    let own = tree_of(run, &[(b"only".to_vec(), REGULAR, *blob)]);
                    apart.push((name.clone(), FOLDER, own));
                    together.push((name, FOLDER, shared));
                }
                let (apart, together) = (tree_of(run, &apart), tree_of(run, &together));
                let first = run.world.commit(&CommitSpec {
                    tree: Some(apart),
                    ..run.worker_spec(&[s], &[])
                });
                let second = run.world.commit(&CommitSpec {
                    tree: Some(together),
                    ..run.worker_spec(&[first], &[])
                });
                let clean = run.world.repository.find_commit(run.t).unwrap().tree_id();
                tip(run, &[second], &[], |spec| CommitSpec {
                    tree: Some(clean),
                    ..spec
                });
                visits::limit(Visit::Special, 6 * SHARING);
                passed(exactly_the_runs_commits)
            },
        ),
        (
            "two trees of junk in the tickets folder, alternated by many commits",
            |run| {
                let s = run.s;
                let junk = |tag: &str| -> Vec<(Vec<u8>, u32, Oid)> {
                    (0..JUNK)
                        .map(|number| {
                            let blob = run.world.repository.blob(tag.as_bytes()).unwrap();
                            (format!("{tag}{number:05}").into_bytes(), REGULAR, blob)
                        })
                        .collect()
                };
                let (a, b) = (junk("a"), junk("b"));
                let (root_a, root_b) = (tickets_changed(run, s, &a), tickets_changed(run, s, &b));
                let mut parent = s;
                for number in 0..ALTERNATIONS {
                    let tree = if number % 2 == 0 { root_a } else { root_b };
                    parent = run.world.commit(&CommitSpec {
                        tree: Some(tree),
                        ..run.worker_spec(&[parent], &[])
                    });
                }
                let clean = run.world.repository.find_commit(run.t).unwrap().tree_id();
                tip(run, &[parent], &[], |spec| CommitSpec {
                    tree: Some(clean),
                    ..spec
                });
                visits::limit(Visit::Tickets, 4 * JUNK);
                passed(exactly_the_runs_commits)
            },
        ),
        (
            "counter trees that pair up in m^2 ways, the first commit adding them",
            |run| {
                let s = run.s;
                let special = run.world.repository.blob(b"g").unwrap();
                let blob = |tag: &str, number: usize| {
                    run.world
                        .repository
                        .blob(format!("{tag}{number}").as_bytes())
                        .unwrap()
                };
                let leaf = |tag: &str, number: usize| {
                    tree_of(
                        run,
                        &[
                            (b".gitattributes".to_vec(), REGULAR, special),
                            (tag.as_bytes().to_vec(), REGULAR, blob(tag, number)),
                        ],
                    )
                };
                let mut up: Vec<Oid> = (0..COUNTER).map(|number| leaf("c", number)).collect();
                let mut across: Vec<Oid> = (0..COUNTER).map(|number| leaf("p", number)).collect();
                for _ in 0..LEVELS {
                    // Entry 1 counts up one, entry 2 counts across one.
                    let step = |below: &[Oid], entry: &str| -> Vec<Oid> {
                        (0..COUNTER)
                            .map(|number| {
                                let next = below[(number + 1) % COUNTER];
                                let pick = |name: &str| {
                                    if name == entry { next } else { below[number] }
                                };
                                let entries: Vec<(Vec<u8>, u32, Oid)> = ["0", "1", "2", "3"]
                                    .iter()
                                    .map(|name| (name.as_bytes().to_vec(), FOLDER, pick(name)))
                                    .collect();
                                tree_of(run, &entries)
                            })
                            .collect()
                    };
                    (up, across) = (step(&up, "1"), step(&across, "2"));
                }
                let root = run.world.repository.find_commit(s).unwrap().tree_id();
                let first = run.world.commit(&CommitSpec {
                    tree: Some(with_entry(run, root, "x", (FOLDER, across[0]))),
                    ..run.worker_spec(&[s], &[])
                });
                let second_tree = with_entry(run, root, "x", (FOLDER, up[0]));
                let second = first_sorting(run, first, second_tree);
                let clean = run.world.repository.find_commit(run.t).unwrap().tree_id();
                tip(run, &[second], &[], |spec| CommitSpec {
                    tree: Some(clean),
                    ..spec
                });
                visits::limit(Visit::Pairs, 10);
                every_commit(first, GuardReason::PersonOnlyFile)
            },
        ),
        (
            "root folders that each hold a big tree in one commit and a small one in the next",
            |run| {
                let s = run.s;
                let special = run.world.repository.blob(b"g").unwrap();
                let held = tree_of(run, &[(b".gitattributes".to_vec(), REGULAR, special)]);
                let mut big = vec![(b"s".to_vec(), FOLDER, held)];
                for number in 0..ENTRIES {
                    let blob = run
                        .world
                        .repository
                        .blob(format!("m{number}").as_bytes())
                        .unwrap();
                    big.push((format!("m{number:04}").into_bytes(), REGULAR, blob));
                }
                let big = tree_of(run, &big);
                let root = run.world.repository.find_commit(s).unwrap().tree_id();
                let (mut before, mut after) = (entries_of(run, root), entries_of(run, root));
                for number in 0..FOLDERS {
                    let name = format!("d{number:04}").into_bytes();
                    let blob = run
                        .world
                        .repository
                        .blob(format!("o{number}").as_bytes())
                        .unwrap();
                    let small = tree_of(
                        run,
                        &[
                            (b"s".to_vec(), FOLDER, held),
                            (b"o".to_vec(), REGULAR, blob),
                        ],
                    );
                    before.push((name.clone(), FOLDER, big));
                    after.push((name, FOLDER, small));
                }
                let before = tree_of(run, &before);
                let first = run.world.commit(&CommitSpec {
                    tree: Some(before),
                    ..run.worker_spec(&[s], &[])
                });
                let after = tree_of(run, &after);
                let second = first_sorting(run, first, after);
                let clean = run.world.repository.find_commit(run.t).unwrap().tree_id();
                tip(run, &[second], &[], |spec| CommitSpec {
                    tree: Some(clean),
                    ..spec
                });
                visits::limit(Visit::Pairs, 10);
                visits::limit(Visit::Loads, 6 * (FOLDERS + ENTRIES));
                every_commit(first, GuardReason::PersonOnlyFile)
            },
        ),
        (
            "many names in the tickets folder that share one folder without a ticket.md",
            |run| {
                let s = run.s;
                let mut junk = Vec::new();
                let mut entries = Vec::new();
                for number in 0..SHARED_ENTRIES {
                    let blob = run
                        .world
                        .repository
                        .blob(format!("f{number}").as_bytes())
                        .unwrap();
                    entries.push((format!("f{number:04}").into_bytes(), REGULAR, blob));
                }
                let shared = tree_of(run, &entries);
                for number in 0..SHARED_NAMES {
                    junk.push((format!("n{number:04}").into_bytes(), FOLDER, shared));
                }
                let tree = tickets_changed(run, s, &junk);
                let middle = run.world.commit(&CommitSpec {
                    tree: Some(tree),
                    ..run.worker_spec(&[s], &[])
                });
                let clean = run.world.repository.find_commit(run.t).unwrap().tree_id();
                tip(run, &[middle], &[], |spec| CommitSpec {
                    tree: Some(clean),
                    ..spec
                });
                visits::limit(Visit::Loads, 6 * (SHARED_NAMES + SHARED_ENTRIES));
                passed(exactly_the_runs_commits)
            },
        ),
        (
            "many commits that share one wide root tree, with several new tickets",
            |run| {
                let s = run.s;
                let root = run.world.repository.find_commit(s).unwrap().tree_id();
                let mut entries = entries_of(run, root);
                for number in 0..WIDE_ROOT {
                    let blob = run
                        .world
                        .repository
                        .blob(format!("w{number}").as_bytes())
                        .unwrap();
                    entries.push((format!("wide-name-{number:05}").into_bytes(), REGULAR, blob));
                }
                let wide = tree_of(run, &entries);
                let mut parent = s;
                for number in 0..CHAIN {
                    parent = run.world.commit(&CommitSpec {
                        tree: Some(wide),
                        message: format!("link {number}").as_bytes(),
                        ..run.worker_spec(&[parent], &[])
                    });
                }
                let clean = run.world.repository.find_commit(run.t).unwrap().tree_id();
                tip(run, &[parent], &[], |spec| CommitSpec {
                    tree: Some(clean),
                    ..spec
                });
                for number in 0..5u128 {
                    let id = item_id(1500, 30 + number);
                    let text = new_ticket_with(&id, "open", "");
                    add_ticket(run, &id, &text);
                }
                visits::limit(Visit::Loads, 10 * WIDE_ROOT);
                passed(|_, pass| {
                    let mut wrong = Vec::new();
                    same(&mut wrong, "new tickets", &pass.new_tickets.len(), &5);
                    wrong
                })
            },
        ),
        (
            "specials held in S, the folders re-pointed to trees with the same specials",
            |run| {
                let special = run.world.repository.blob(b"g").unwrap();
                let held = tree_of(run, &[(b".gitattributes".to_vec(), REGULAR, special)]);
                let mut big = vec![(b"s".to_vec(), FOLDER, held)];
                for number in 0..ENTRIES {
                    let blob = run
                        .world
                        .repository
                        .blob(format!("m{number}").as_bytes())
                        .unwrap();
                    big.push((format!("m{number:04}").into_bytes(), REGULAR, blob));
                }
                let big = tree_of(run, &big);
                let root = run.world.repository.find_commit(run.s).unwrap().tree_id();
                let (mut given, mut moved) = (entries_of(run, root), entries_of(run, root));
                for number in 0..FOLDERS {
                    let name = format!("d{number:04}").into_bytes();
                    let blob = run
                        .world
                        .repository
                        .blob(format!("o{number}").as_bytes())
                        .unwrap();
                    let small = tree_of(
                        run,
                        &[
                            (b"s".to_vec(), FOLDER, held),
                            (b"o".to_vec(), REGULAR, blob),
                        ],
                    );
                    given.push((name.clone(), FOLDER, big));
                    moved.push((name, FOLDER, small));
                }
                let (given, moved) = (tree_of(run, &given), tree_of(run, &moved));
                let s = run.world.commit(&CommitSpec {
                    tree: Some(given),
                    author_time: 600,
                    commit_time: 600,
                    parents: &[run.p],
                    message: b"given with specials",
                    ..CommitSpec::default()
                });
                give(run, s);
                let first = run.world.commit(&CommitSpec {
                    tree: Some(moved),
                    ..run.worker_spec(&[s], &[])
                });
                let work = run.world.commit(&CommitSpec {
                    base: Some(s),
                    edits: &[WORK],
                    ..CommitSpec::default()
                });
                let clean = run.world.repository.find_commit(work).unwrap().tree_id();
                tip(run, &[first], &[], |spec| CommitSpec {
                    tree: Some(clean),
                    ..spec
                });
                visits::limit(Visit::Pairs, 10);
                // The snapshots of S and T walk every folder to the big tree
                // (2 x folders x entries); comparing trees pair by pair would
                // add as much again.
                visits::limit(
                    Visit::Loads,
                    2 * FOLDERS * ENTRIES + 20 * (FOLDERS + ENTRIES),
                );
                passed(exactly_the_runs_commits)
            },
        ),
        (
            "commits that alternate between leaves with specials and a chain of fresh ones",
            |run| {
                let special = run.world.repository.blob(b"g").unwrap();
                let leaf = |tag: &str, a: usize, b: usize| {
                    let junk = run
                        .world
                        .repository
                        .blob(format!("{tag}{a}-{b}").as_bytes())
                        .unwrap();
                    tree_of(
                        run,
                        &[
                            (b".gitattributes".to_vec(), REGULAR, special),
                            (b"junk".to_vec(), REGULAR, junk),
                        ],
                    )
                };
                let mut shards = Vec::new();
                for a in 0..SHARDS {
                    let leaves: Vec<(Vec<u8>, u32, Oid)> = (0..SHARDS)
                        .map(|b| (format!("b{b}").into_bytes(), FOLDER, leaf("l", a, b)))
                        .collect();
                    shards.push((format!("a{a}").into_bytes(), FOLDER, tree_of(run, &leaves)));
                }
                let data = tree_of(run, &shards);
                let root = run.world.repository.find_commit(run.s).unwrap().tree_id();
                let given = with_entry(run, root, "data", (FOLDER, data));
                let s = run.world.commit(&CommitSpec {
                    tree: Some(given),
                    author_time: 600,
                    commit_time: 600,
                    parents: &[run.p],
                    message: b"given with specials",
                    ..CommitSpec::default()
                });
                let mut trees = Vec::new();
                for number in 0..ALTERNATING {
                    let tree = if number % 2 == 0 {
                        // Every leaf re-pointed to one fresh tree.
                        let fresh = leaf("fresh", number, 0);
                        let row: Vec<(Vec<u8>, u32, Oid)> = (0..SHARDS)
                            .map(|b| (format!("b{b}").into_bytes(), FOLDER, fresh))
                            .collect();
                        let row = tree_of(run, &row);
                        let all: Vec<(Vec<u8>, u32, Oid)> = (0..SHARDS)
                            .map(|a| (format!("a{a}").into_bytes(), FOLDER, row))
                            .collect();
                        let all = tree_of(run, &all);
                        with_entry(run, root, "data", (FOLDER, all))
                    } else {
                        given
                    };
                    trees.push(tree);
                }
                give(run, s);
                let mut parent = s;
                for (number, tree) in trees.into_iter().enumerate() {
                    parent = run.world.commit(&CommitSpec {
                        tree: Some(tree),
                        message: format!("link {number}").as_bytes(),
                        ..run.worker_spec(&[parent], &[])
                    });
                }
                let work = run.world.commit(&CommitSpec {
                    base: Some(s),
                    edits: &[WORK],
                    ..CommitSpec::default()
                });
                let clean = run.world.repository.find_commit(work).unwrap().tree_id();
                tip(run, &[parent], &[], |spec| CommitSpec {
                    tree: Some(clean),
                    ..spec
                });
                visits::limit(Visit::Pairs, 10);
                visits::limit(Visit::Loads, 40 * ALTERNATING * SHARDS);
                passed(exactly_the_runs_commits)
            },
        ),
        (
            "a merge whose parents hold different specials under a folder that holds none",
            |run| {
                let base = run.p;
                let (x, y) = (
                    ("a/x/.gitattributes", Some((&b"x-attr\n"[..], REGULAR))),
                    ("a/y/.gitattributes", Some((&b"y-attr\n"[..], REGULAR))),
                );
                let ticket = ticket_text(&run.ticket, "implementing");
                let s = given_with(run, &ticket, REGULAR, &[x]);
                let theirs = published(run, base, "theirs", &[y]);
                publish_primary(run, theirs);
                // Neither special path stays: each parent lacks the other's.
                let keeps = [
                    ("a/x/.gitattributes", None),
                    ("a/x/keep", Some((&b"k\n"[..], REGULAR))),
                    ("a/y/keep", Some((&b"k\n"[..], REGULAR))),
                ];
                let dropped = run.worker_commit(&[s, theirs], &keeps);
                let both = run.worker_commit(&[s, theirs], &[y]);
                let work = run.world.commit(&CommitSpec {
                    base: Some(both),
                    edits: &[WORK],
                    ..CommitSpec::default()
                });
                let tree = run.world.repository.find_commit(work).unwrap().tree_id();
                tip(run, &[dropped, both], &[], |spec| CommitSpec {
                    tree: Some(tree),
                    ..spec
                });
                passed(exactly_the_runs_commits)
            },
        ),
        (
            "many commits that each edit the assigned ticket, with many tickets and new tickets",
            |run| {
                let text = |number: usize| {
                    ticket_text(&run.ticket, "implementing")
                        .replace("The body.", &format!("Body {number}."))
                };
                let others: Vec<(Vec<u8>, u32, Oid)> = (0..TICKETS)
                    .map(|number| {
                        let id = item_id(550, 10 + number as u128);
                        let blob = run
                            .world
                            .repository
                            .blob(ticket_text(&id, "open").as_bytes())
                            .unwrap();
                        let folder = tree_of(run, &[(b"ticket.md".to_vec(), REGULAR, blob)]);
                        (id.to_string().into_bytes(), FOLDER, folder)
                    })
                    .collect();
                let given = tickets_changed(run, run.s, &others);
                let s = run.world.commit(&CommitSpec {
                    tree: Some(given),
                    author_time: 600,
                    commit_time: 600,
                    parents: &[run.p],
                    message: b"given with tickets",
                    ..CommitSpec::default()
                });
                // The tree with the assigned ticket's folder set to `text`.
                let with_text = |text: &str| {
                    let blob = run.world.repository.blob(text.as_bytes()).unwrap();
                    let folder = tree_of(run, &[(b"ticket.md".to_vec(), REGULAR, blob)]);
                    let find = |tree: Oid, name: &[u8]| {
                        entries_of(run, tree)
                            .into_iter()
                            .find(|(have, ..)| have == name)
                            .unwrap()
                            .2
                    };
                    let manyhands = find(given, b".manyhands");
                    let tickets = find(manyhands, b"tickets");
                    let tickets =
                        with_entry(run, tickets, &run.ticket.to_string(), (FOLDER, folder));
                    let manyhands = with_entry(run, manyhands, "tickets", (FOLDER, tickets));
                    with_entry(run, given, ".manyhands", (FOLDER, manyhands))
                };
                let trees: Vec<Oid> = (0..EDITS).map(|number| with_text(&text(number))).collect();
                give(run, s);
                let mut parent = s;
                for tree in trees {
                    parent = run.world.commit(&CommitSpec {
                        tree: Some(tree),
                        ..run.worker_spec(&[parent], &[])
                    });
                }
                let work = run.world.commit(&CommitSpec {
                    base: Some(s),
                    edits: &[WORK],
                    ..CommitSpec::default()
                });
                let clean = run.world.repository.find_commit(work).unwrap().tree_id();
                tip(run, &[parent], &[], |spec| CommitSpec {
                    tree: Some(clean),
                    ..spec
                });
                for number in 0..NEW_TICKETS {
                    let id = item_id(1500, 100 + number);
                    let text = new_ticket_with(&id, "open", "");
                    add_ticket(run, &id, &text);
                }
                visits::limit(Visit::Loads, 6 * EDITS * TICKETS);
                passed(|_, pass| {
                    let mut wrong = Vec::new();
                    same(
                        &mut wrong,
                        "new tickets",
                        &(pass.new_tickets.len() as u128),
                        &NEW_TICKETS,
                    );
                    wrong
                })
            },
        ),
        (
            "merges of S and the primary that each keep a different one of S's folders with specials",
            |run| {
                let special = run.world.repository.blob(b"g").unwrap();
                let held = tree_of(run, &[(b".gitattributes".to_vec(), REGULAR, special)]);
                let root = run.world.repository.find_commit(run.s).unwrap().tree_id();
                let base = entries_of(run, root);
                let folder = |number: usize| (format!("f{number:04}").into_bytes(), FOLDER, held);
                let mut given = base.clone();
                given.extend((0..HELD).map(folder));
                let given = tree_of(run, &given);
                let s = run.world.commit(&CommitSpec {
                    tree: Some(given),
                    author_time: 600,
                    commit_time: 600,
                    parents: &[run.p],
                    message: b"given with specials",
                    ..CommitSpec::default()
                });
                give(run, s);
                let p = run.p;
                // Each merge drops all but one of S's folders, which the
                // primary lacks; a join with S's tree ties it in.
                let mut joined = s;
                for number in 0..MERGES {
                    let mut kept = base.clone();
                    kept.push(folder(number));
                    let kept = tree_of(run, &kept);
                    let merge = run.world.commit(&CommitSpec {
                        tree: Some(kept),
                        message: format!("merge {number}").as_bytes(),
                        ..run.worker_spec(&[s, p], &[])
                    });
                    joined = run.world.commit(&CommitSpec {
                        tree: Some(given),
                        message: format!("join {number}").as_bytes(),
                        ..run.worker_spec(&[joined, merge], &[])
                    });
                }
                tip(run, &[joined], &[WORK], |spec| spec);
                // Visiting S's folders again for each merge is MERGES x HELD.
                visits::limit(Visit::Special, 4 * (HELD + 10 * MERGES));
                passed(exactly_the_runs_commits)
            },
        ),
        (
            "a merge with an older primary commit whose folders each hold a wide tree of specials",
            |run| {
                let special = run.world.repository.blob(b"g").unwrap();
                let leaf = tree_of(run, &[(b".gitattributes".to_vec(), REGULAR, special)]);
                let name =
                    |prefix: &str, number: usize| format!("{prefix}{number:04}").into_bytes();
                let wide: Vec<(Vec<u8>, u32, Oid)> = (0..WIDE)
                    .map(|number| (name("h", number), FOLDER, leaf))
                    .collect();
                let wide = tree_of(run, &wide);
                let root = run.world.repository.find_commit(run.p).unwrap().tree_id();
                let mut old = entries_of(run, root);
                old.extend((0..WIDE).map(|number| (name("f", number), FOLDER, wide)));
                let old = tree_of(run, &old);
                let older = run.world.commit(&CommitSpec {
                    tree: Some(old),
                    author_time: 600,
                    commit_time: 600,
                    parents: &[run.p],
                    message: b"older with specials",
                    ..CommitSpec::default()
                });
                let primary = run.world.commit(&CommitSpec {
                    tree: Some(root),
                    author_time: 700,
                    commit_time: 700,
                    parents: &[older],
                    message: b"primary without them",
                    ..CommitSpec::default()
                });
                publish_primary(run, primary);
                // The merge keeps one special path below each folder: the one
                // the older commit holds there, so it passes path by path.
                let mut merged = entries_of(run, root);
                for number in 0..WIDE {
                    let one = tree_of(run, &[(name("h", number), FOLDER, leaf)]);
                    merged.push((name("f", number), FOLDER, one));
                }
                let merged = tree_of(run, &merged);
                let merge = run.world.commit(&CommitSpec {
                    tree: Some(merged),
                    ..run.worker_spec(&[primary, older], &[])
                });
                let s = run.s;
                tip(run, &[s, merge], &[WORK], |spec| spec);
                // Visiting the wide tree's names again below each folder is
                // WIDE x WIDE.
                visits::limit(Visit::Special, 10 * WIDE);
                passed(exactly_the_runs_commits)
            },
        ),
        (
            "one merge whose one tree meets a different parent at each route, past the bound",
            |run| {
                one_tree_many_routes(run);
                too_large_at(ONCE_REFUSED)
            },
        ),
        (
            "one merge whose one tree meets a different parent at each route, within the bound",
            |run| {
                one_tree_many_routes(run);
                passed_at(ONCE_PASSED)
            },
        ),
        (
            "a merge of two worker's merges that cross a published layout, past the bound",
            |run| {
                crossed_layouts(run);
                too_large_at(CROSSED_REFUSED)
            },
        ),
        (
            "a merge of two worker's merges that cross a published layout, within the bound",
            |run| {
                crossed_layouts(run);
                passed_at(CROSSED_PASSED)
            },
        ),
        (
            "worker merges of many distinct published commits, S the last stop of T's walk",
            |run| {
                many_stops(run, false);
                // No question to libgit2's graph walk: S is among the stops.
                // The commits read are the published history a few times over
                // (605 of them), not a walk of it for each stop.
                visits::limit(Visit::Graph, 0);
                visits::limit(Visit::Commits, 6 * STOPS);
                passed(exactly_the_runs_commits)
            },
        ),
        (
            "worker merges of many distinct published commits, the last stop past S",
            |run| {
                many_stops(run, true);
                // One walk of the published history from the stops finds S,
                // and no question per stop: the commits read are those of the
                // row above and the history once more (759 of them).
                visits::limit(Visit::Graph, 0);
                visits::limit(Visit::Commits, 6 * STOPS);
                passed(exactly_the_runs_commits)
            },
        ),
    ];
    check_rows(rows);
}

/// Published commits the worker merges one by one in `many_stops`.
const STOPS: usize = 150;

/// Rule 2's T for a worker who merges `STOPS` distinct published primary
/// commits into a chain: T's walk reaches them as stops in the merges' order,
/// and the base of the chain last, which is S (or, with `past_s`, a
/// published commit of the ticket's branch past S).
fn many_stops(run: &mut Run, past_s: bool) {
    let mut old = run.p;
    let mut olds = Vec::new();
    for number in 0..STOPS {
        old = published(run, old, &format!("old {number}"), &[]);
        olds.push(old);
    }
    publish_primary(run, old);
    let mut parent = run.s;
    if past_s {
        parent = published(run, parent, "beyond", &[]);
        run.world.set_ref(&run.published_branch(), parent);
    }
    for (number, old) in olds.iter().enumerate() {
        parent = if number + 1 == olds.len() {
            tip(run, &[parent, *old], &[WORK], |spec| spec)
        } else {
            run.worker_commit(&[parent, *old], &[])
        };
    }
}

/// Construction 4 (one merge's names paid once per route): sizes, and the
/// entries in all under which the run is refused and passes. The count is
/// 913 before K-14 and 24,764 after it, nearly all names the special-file
/// check compares (about ROUTES x NAMES).
const ROUTES: usize = 150;
const NAMES: usize = 150;
const ONCE_REFUSED: usize = 3_000;
const ONCE_PASSED: usize = 26_000;
/// Construction 3 made by the worker: folders on each of the two levels that
/// cross, folders below them, and the names every leaf holds besides. The
/// count is 1,436 before K-14 and 20,940 after it, nearly all names the
/// special-file check compares or scans (about CROSSED x CROSSED x
/// (2 x FANNED + BESIDE)).
const CROSSED: usize = 20;
const FANNED: usize = 20;
const BESIDE: usize = 3;
const CROSSED_REFUSED: usize = 3_000;
const CROSSED_PASSED: usize = 22_000;

/// A refusal of the run as too large under `entries` in all.
fn too_large_at(entries: usize) -> Case {
    Case {
        bounds: Bounds {
            entries_in_all: entries,
            ..Bounds::DEFAULT
        },
        ..refused(
            GuardRule::Repository,
            GuardSubject::Repository,
            GuardReason::TooLarge,
        )
    }
}

/// A pass of the run, its new commits the run's, under `entries` in all.
fn passed_at(entries: usize) -> Case {
    Case {
        bounds: Bounds {
            entries_in_all: entries,
            ..Bounds::DEFAULT
        },
        ..passed(exactly_the_runs_commits)
    }
}

/// The name `prefix` and `number`, as bytes.
fn numbered(prefix: &str, number: usize) -> Vec<u8> {
    format!("{prefix}{number:05}").into_bytes()
}

/// A tree with one `.gitattributes`.
fn special_leaf(run: &Run) -> Oid {
    let special = run.world.repository.blob(b"g").unwrap();
    tree_of(run, &[(b".gitattributes".to_vec(), REGULAR, special)])
}

/// The tree `root` with the folders `<prefix><n>` of `trees` added.
fn with_folders(run: &Run, root: Oid, prefix: &str, trees: &[Oid]) -> Oid {
    let mut entries = entries_of(run, root);
    for (number, tree) in trees.iter().enumerate() {
        entries.push((numbered(prefix, number), FOLDER, *tree));
    }
    tree_of(run, &entries)
}

/// An older published primary commit with the tree `tree`, and the
/// published primary on it, which has the old primary's tree again. Returns
/// the primary and the older commit.
fn older_primary(run: &mut Run, tree: Oid) -> (Oid, Oid) {
    let root = run.world.repository.find_commit(run.p).unwrap().tree_id();
    let older = run.world.commit(&CommitSpec {
        tree: Some(tree),
        author_time: 600,
        commit_time: 600,
        parents: &[run.p],
        message: b"older with specials",
        ..CommitSpec::default()
    });
    let primary = run.world.commit(&CommitSpec {
        tree: Some(root),
        author_time: 700,
        commit_time: 700,
        parents: &[older],
        message: b"primary without them",
        ..CommitSpec::default()
    });
    publish_primary(run, primary);
    (primary, older)
}

/// A worker's commit on `parents` with the tree `tree`, told apart by
/// `message`.
fn worker_tree(run: &Run, parents: &[Oid], tree: Oid, message: &str) -> Oid {
    run.world.commit(&CommitSpec {
        tree: Some(tree),
        message: message.as_bytes(),
        ..run.worker_spec(parents, &[])
    })
}

/// Construction 4. An older published primary commit holds `ROUTES`
/// folders `f`, each one tree of folders `h` (`NAMES`) and `g` (`ROUTES`),
/// each a leaf with a `.gitattributes`. Two merges of it with the primary
/// keep, below each `f<r>`, only `g<r>`, and every `h`; a merge of those two
/// puts every `f` at one tree, the `h` without the first: its names are
/// compared once per route, against a different parent each time.
fn one_tree_many_routes(run: &mut Run) {
    let leaf = special_leaf(run);
    let h: Vec<(Vec<u8>, u32, Oid)> = (0..NAMES)
        .map(|number| (numbered("h", number), FOLDER, leaf))
        .collect();
    let g: Vec<(Vec<u8>, u32, Oid)> = (0..ROUTES)
        .map(|number| (numbered("g", number), FOLDER, leaf))
        .collect();
    let every = tree_of(run, &[h.clone(), g.clone()].concat());
    let root = run.world.repository.find_commit(run.p).unwrap().tree_id();
    let old = with_folders(run, root, "f", &vec![every; ROUTES]);
    let (primary, older) = older_primary(run, old);
    let gs: Vec<Oid> = g
        .iter()
        .map(|one| tree_of(run, std::slice::from_ref(one)))
        .collect();
    let keeps_g = with_folders(run, root, "f", &gs);
    let keeps_g = worker_tree(run, &[primary, older], keeps_g, "keeps g");
    let hs = tree_of(run, &h);
    let keeps_h = with_folders(run, root, "f", &vec![hs; ROUTES]);
    let keeps_h = worker_tree(run, &[primary, older], keeps_h, "keeps h");
    let fewer = tree_of(run, &h[1..]);
    let merged = with_folders(run, root, "f", &vec![fewer; ROUTES]);
    let merge = worker_tree(run, &[keeps_g, keeps_h], merged, "merge");
    let s = run.s;
    tip(run, &[s, merge], &[WORK], |spec| spec);
}

/// Construction 3 made by the worker. An older published primary commit
/// holds, below `p<a>/q<b>/r<c>` (`CROSSED`, `CROSSED`, `FANNED`), one tree
/// of folders `x` and `y` (`CROSSED` each) and `z` (`BESIDE`), each a leaf
/// with a `.gitattributes`. One merge of it with the primary keeps there
/// every `z` and `x<a>`, another every `y<b>`; a merge of those two keeps
/// every `z` but the first: it meets each (a, b) pair once.
fn crossed_layouts(run: &mut Run) {
    let leaf = special_leaf(run);
    let named = |prefix: &str, count: usize| -> Vec<(Vec<u8>, u32, Oid)> {
        (0..count)
            .map(|number| (numbered(prefix, number), FOLDER, leaf))
            .collect()
    };
    let (x, y, z) = (named("x", CROSSED), named("y", CROSSED), named("z", BESIDE));
    let fan = |run: &Run, tree: Oid| {
        let entries: Vec<(Vec<u8>, u32, Oid)> = (0..FANNED)
            .map(|number| (numbered("r", number), FOLDER, tree))
            .collect();
        tree_of(run, &entries)
    };
    let level = |run: &Run, trees: &[Oid]| {
        let entries: Vec<(Vec<u8>, u32, Oid)> = trees
            .iter()
            .enumerate()
            .map(|(number, tree)| (numbered("q", number), FOLDER, *tree))
            .collect();
        tree_of(run, &entries)
    };
    let root = run.world.repository.find_commit(run.p).unwrap().tree_id();
    let full = tree_of(run, &[x.clone(), y.clone(), z.clone()].concat());
    let full = level(run, &vec![fan(run, full); CROSSED]);
    let old = with_folders(run, root, "p", &vec![full; CROSSED]);
    let (primary, older) = older_primary(run, old);
    let firsts: Vec<Oid> = (0..CROSSED)
        .map(|a| {
            let kept = tree_of(run, &[z.clone(), vec![x[a].clone()]].concat());
            level(run, &vec![fan(run, kept); CROSSED])
        })
        .collect();
    let firsts = with_folders(run, root, "p", &firsts);
    let firsts = worker_tree(run, &[primary, older], firsts, "keeps x");
    let seconds: Vec<Oid> = (0..CROSSED)
        .map(|b| fan(run, tree_of(run, &[y[b].clone()])))
        .collect();
    let seconds = level(run, &seconds);
    let seconds = with_folders(run, root, "p", &vec![seconds; CROSSED]);
    let seconds = worker_tree(run, &[primary, older], seconds, "keeps y");
    let fewer = tree_of(run, &z[1..]);
    let fewer = level(run, &vec![fan(run, fewer); CROSSED]);
    let merged = with_folders(run, root, "p", &vec![fewer; CROSSED]);
    let merge = worker_tree(run, &[firsts, seconds], merged, "merge");
    let s = run.s;
    tip(run, &[s, merge], &[WORK], |spec| spec);
}

/// A worker's commit on `parent` with the tree `tree`, with a message ground
/// until its ID sorts before `parent`'s: a check that goes in ID order would
/// reach the child first.
fn first_sorting(run: &Run, parent: Oid, tree: Oid) -> Oid {
    for number in 0.. {
        let message = format!("ground {number}");
        let oid = run.world.commit(&CommitSpec {
            tree: Some(tree),
            message: message.as_bytes(),
            ..run.worker_spec(&[parent], &[])
        });
        if oid < parent {
            return oid;
        }
    }
    unreachable!()
}

/// The names the fuzz's trees take: plain ones, and special ones under more
/// than one spelling.
const FUZZ_NAMES: [&str; 7] = [
    "a",
    "b",
    "c",
    ".gitattributes",
    ".gitmodules",
    ".GITATTRIBUTES",
    "GITMOD~1",
];
const SUBMODULE: u32 = 0o160000;
/// Histories the fuzz builds, each of up to four merges.
const FUZZ_HISTORIES: usize = 3000;

/// A small fixed generator (xorshift64*), so that the fuzz is the same on
/// every run.
struct Dice(u64);

impl Dice {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// A number below `n`.
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    /// True `percent` times in a hundred.
    fn percent(&mut self, percent: u64) -> bool {
        self.next() % 100 < percent
    }
}

/// Random small trees, with special names at any depth, as folders, files
/// and submodules.
struct Fuzz<'w> {
    world: &'w World,
    blobs: Vec<Oid>,
    dice: Dice,
}

impl Fuzz<'_> {
    fn entries(&self, tree: Oid) -> Vec<(Vec<u8>, u32, Oid)> {
        self.world
            .repository
            .find_tree(tree)
            .unwrap()
            .iter()
            .map(|entry| {
                (
                    entry.name_bytes().to_vec(),
                    entry.filemode_raw() as u32,
                    entry.id(),
                )
            })
            .collect()
    }

    fn tree(&self, entries: &[(Vec<u8>, u32, Oid)]) -> Oid {
        let borrowed: Vec<(&[u8], u32, Oid)> = entries
            .iter()
            .map(|(name, mode, oid)| (name.as_slice(), *mode, *oid))
            .collect();
        self.world.raw_tree(&borrowed, true)
    }

    /// An entry that is not a folder.
    fn leaf(&mut self) -> (u32, Oid) {
        if self.dice.percent(18) {
            (SUBMODULE, self.blobs[self.dice.below(2)])
        } else {
            let mode = [REGULAR, REGULAR, EXECUTABLE][self.dice.below(3)];
            (mode, self.blobs[self.dice.below(3)])
        }
    }

    /// A tree of up to four of the names, folders up to `depth` deep.
    fn random(&mut self, depth: usize) -> Oid {
        let mut names = FUZZ_NAMES.to_vec();
        let mut entries = Vec::new();
        for _ in 0..self.dice.below(5) {
            let name = names.swap_remove(self.dice.below(names.len()));
            let (mode, oid) = if depth > 0 && self.dice.percent(45) {
                (FOLDER, self.random(depth - 1))
            } else {
                self.leaf()
            };
            entries.push((name.as_bytes().to_vec(), mode, oid));
        }
        self.tree(&entries)
    }

    /// `tree` with one entry changed, removed or descended into, or another
    /// tree.
    fn mutate(&mut self, tree: Oid, depth: usize) -> Oid {
        let mut entries = self.entries(tree);
        if entries.is_empty() || !self.dice.percent(50) {
            return self.random(depth);
        }
        let index = self.dice.below(entries.len());
        let (_, mode, oid) = entries[index].clone();
        if mode == FOLDER && self.dice.percent(60) {
            entries[index].2 = self.mutate(oid, depth.saturating_sub(1));
        } else if self.dice.percent(50) {
            entries.remove(index);
        } else if mode == FOLDER {
            entries[index].2 = self.random(depth.saturating_sub(1));
        } else {
            entries[index].2 = self.blobs[self.dice.below(3)];
        }
        self.tree(&entries)
    }

    /// A tree that takes, name by name, `a`'s entry or `b`'s, or a mixture
    /// of the two folders.
    fn mix(&mut self, a: Oid, b: Oid) -> Oid {
        let ours: BTreeMap<Vec<u8>, (u32, Oid)> = self
            .entries(a)
            .into_iter()
            .map(|(name, mode, oid)| (name, (mode, oid)))
            .collect();
        let theirs: BTreeMap<Vec<u8>, (u32, Oid)> = self
            .entries(b)
            .into_iter()
            .map(|(name, mode, oid)| (name, (mode, oid)))
            .collect();
        let names: BTreeSet<Vec<u8>> = ours.keys().chain(theirs.keys()).cloned().collect();
        let mut entries: Vec<(Vec<u8>, u32, Oid)> = Vec::new();
        for name in names {
            match (ours.get(&name), theirs.get(&name)) {
                (Some((FOLDER, x)), Some((FOLDER, y))) if self.dice.percent(50) => {
                    let mixed = self.mix(*x, *y);
                    entries.push((name, FOLDER, mixed));
                }
                (x, y) => {
                    if let Some((mode, oid)) = if self.dice.percent(50) { x } else { y } {
                        entries.push((name, *mode, *oid));
                    }
                }
            }
        }
        self.tree(&entries)
    }

    /// The per-path rule's view of `tree`: every special path, by its parts,
    /// with its mode and object.
    fn special_paths(&self, tree: Oid) -> BTreeMap<Vec<Vec<u8>>, (u32, Oid)> {
        let mut paths = BTreeMap::new();
        let mut pending = vec![(Vec::new(), tree)];
        while let Some((route, tree)) = pending.pop() {
            for (name, mode, oid) in self.entries(tree) {
                let mut path: Vec<Vec<u8>> = route.clone();
                path.push(name.clone());
                let text = String::from_utf8_lossy(&name);
                if is_special(&text, ".gitattributes") || is_special(&text, ".gitmodules") {
                    paths.insert(path, (mode, oid));
                } else if mode == FOLDER {
                    pending.push((path, oid));
                }
            }
        }
        paths
    }

    /// The special paths of `tree`, as text, for a message.
    fn shown(&self, tree: Oid) -> Vec<(String, u32, Oid)> {
        self.special_paths(tree)
            .into_iter()
            .map(|(path, (mode, oid))| {
                let parts: Vec<String> = path
                    .iter()
                    .map(|part| String::from_utf8_lossy(part).into_owned())
                    .collect();
                (parts.join("/"), mode, oid)
            })
            .collect()
    }

    /// The rule itself: every special path of either the tree or a parent
    /// has, in the tree, the version (absent included) of some parent.
    fn per_path(&self, tree: Oid, parents: &[Oid]) -> bool {
        let mine = self.special_paths(tree);
        let mut theirs: Vec<_> = parents.iter().map(|p| self.special_paths(*p)).collect();
        if theirs.is_empty() {
            theirs.push(BTreeMap::new());
        }
        mine.keys()
            .chain(theirs.iter().flat_map(|paths| paths.keys()))
            .all(|path| theirs.iter().any(|paths| paths.get(path) == mine.get(path)))
    }
}

/// K-14's special-file check answers as the per-path rule does, on random
/// histories of small trees: each a base, two changes of it, and up to four
/// merges in a row that mix their parents name by name and sometimes change
/// the mixture, checked against no parent, one, both, or both and the base,
/// one check's memo shared along the history, a refusal included.
#[test]
fn special_files_follow_the_per_path_rule() {
    let world = World::new();
    let blobs = (0..3)
        .map(|number| {
            world
                .repository
                .blob(format!("v{number}").as_bytes())
                .unwrap()
        })
        .collect();
    let mut fuzz = Fuzz {
        world: &world,
        blobs,
        dice: Dice(0x9E37_79B9_7F4A_7C15),
    };
    let (mut passed, mut refused, mut descended, mut three_parents) = (0, 0, 0, 0);
    let mut wrong = Vec::new();
    for history in 0..FUZZ_HISTORIES {
        let base = fuzz.random(3);
        let a = fuzz.mutate(base, 3);
        let b = fuzz.mutate(base, 3);
        let reader = Reader::new(&world.repository, Bounds::DEFAULT);
        let mut specials = Specials::default();
        let mut parents = [a, b];
        for step in 0..4 {
            let mut tree = fuzz.mix(parents[0], parents[1]);
            if fuzz.dice.percent(30) {
                tree = fuzz.mutate(tree, 3);
            }
            let three = [parents[0], parents[1], base];
            let given: &[Oid] = match fuzz.dice.below(10) {
                0 => &[],
                1 => &parents[..1],
                2 | 3 => &three,
                _ => &parents,
            };
            let expected = fuzz.per_path(tree, given);
            let actual = specials.holds(&reader, tree, given).unwrap();
            if actual != expected {
                wrong.push(format!(
                    "history {history}, step {step}: {actual}, expected {expected}: {:?} against {:?}",
                    fuzz.shown(tree),
                    given
                        .iter()
                        .map(|parent| fuzz.shown(*parent))
                        .collect::<Vec<_>>()
                ));
            }
            if !actual {
                // The memo goes on to the next merge of the same parents,
                // so a refusal must leave nothing in it that answers later.
                refused += 1;
                continue;
            }
            passed += 1;
            if given.len() == 3 {
                three_parents += 1;
            }
            if given.len() >= 2
                && given
                    .iter()
                    .all(|parent| fuzz.special_paths(*parent) != fuzz.special_paths(tree))
            {
                descended += 1;
            }
            parents = [tree, parents[fuzz.dice.below(2)]];
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    // The histories reach both answers, merges that pass while they differ
    // from every parent, and merges of three parents that pass.
    assert!(
        passed > 1000 && refused > 500 && descended > 200 && three_parents > 200,
        "{passed} {refused} {descended} {three_parents}"
    );
}
