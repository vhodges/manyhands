use std::collections::{HashMap, HashSet};

use git2::Oid;

use super::{
    ApprovalHolds, ApprovalInput, ApprovalReason, ApprovalVoid, FactoryIdentity, FactoryRecords,
    WORKFLOW_PATH, Workflow,
    approval::approval_check_with,
    history::Bounds,
    history_fixture::{
        CommitSpec, Edit, PERSON, REGULAR, REMOTE, WORKFLOW, World, comment_path, comment_text,
        item_id, ticket_path, ticket_text,
    },
    parse_workflow,
};
use crate::canonical::ItemId;

const BOB: (&str, &str) = ("Bob", "bob@example.com");
const APPROVED: &str = "merge_approved";
const READY: &str = "merge_ready";
const PASSED: &str = "review_passed";
const REQUESTED: &str = "changes_requested";
const EXECUTABLE: u32 = 0o100755;
const LINK: u32 = 0o120000;

/// The store's three sets, as the test sets them.
#[derive(Default)]
struct Records {
    seen: HashSet<Oid>,
    published: HashSet<Oid>,
    began: HashMap<Oid, String>,
}

impl FactoryRecords for Records {
    fn seen_from_remote(&self, commit: Oid) -> bool {
        self.seen.contains(&commit)
    }

    fn published_by_factory(&self, commit: Oid) -> bool {
        self.published.contains(&commit)
    }

    fn run_began_at(&self, commit: Oid) -> Option<String> {
        self.began.get(&commit).cloned()
    }
}

/// Who makes a commit.
#[derive(Clone, Copy)]
enum Who<'a> {
    /// A person: seen from the remote.
    Person((&'a str, &'a str)),
    /// A worker `implementer-1`: published by the factory, from a run that
    /// began at the status given.
    Worker(&'a str),
    /// The dispatcher: published by the factory, from no run.
    Dispatcher,
}

/// Where the ticket's published branch points.
enum Published {
    /// At the tip the check is given.
    Tip,
    At(Oid),
    Missing,
    /// A symbolic reference to the primary's.
    Symbolic,
}

/// A history to judge: the commits are written by the row, in order, with a
/// fixed second each; the records hold what the row says about them.
struct Hist {
    world: World,
    ticket: ItemId,
    records: Records,
    /// The published primary the check is given.
    primary: Oid,
    tip: Oid,
    published: Published,
    workflow: Workflow,
    /// The mode of every ticket file written.
    mode: u32,
    clock: i64,
}

/// What a row expects.
enum Expected {
    Holds(Oid, &'static str),
    /// Step, reason, commit and the answer's text when the row is about it.
    Void(Option<u8>, ApprovalReason, Option<Oid>, Option<String>),
}

fn void(step: Option<u8>, reason: ApprovalReason, commit: Option<Oid>) -> Expected {
    Expected::Void(step, reason, commit, None)
}

/// The base history's commits: `p0` the primary, `o` the ticket at
/// `review_passed`, `a` Ada's approval, `c` the worker's `merge_ready`.
struct Base {
    o: Oid,
    a: Oid,
    c: Oid,
}

impl Hist {
    fn new() -> Hist {
        let world = World::new();
        let primary = world.commit(&CommitSpec {
            message: b"primary",
            edits: &[("README.md", Some((b"readme\n", REGULAR)))],
            ..CommitSpec::default()
        });
        let mut records = Records::default();
        records.seen.insert(primary);
        Hist {
            world,
            ticket: item_id(500, 1),
            records,
            primary,
            tip: primary,
            published: Published::Tip,
            workflow: parse_workflow(WORKFLOW_PATH, WORKFLOW).expect("a valid workflow"),
            mode: REGULAR,
            clock: 100,
        }
    }

    /// A commit by `who` on `parents`, whose tree is the first parent's with
    /// the ticket's file `text` and `extra` applied.
    fn commit_text(
        &mut self,
        who: Who<'_>,
        label: &str,
        parents: &[Oid],
        text: &str,
        extra: &[Edit<'_>],
    ) -> Oid {
        let path = ticket_path(&self.ticket);
        let mut edits: Vec<Edit<'_>> = vec![(&path, Some((text.as_bytes(), self.mode)))];
        edits.extend_from_slice(extra);
        self.write(who, label, parents, &edits)
    }

    /// A commit by `who` on `parents` that makes `edits`.
    fn write(&mut self, who: Who<'_>, label: &str, parents: &[Oid], edits: &[Edit<'_>]) -> Oid {
        self.clock += 1;
        let identity = FactoryIdentity::worker("implementer-1");
        let author = match who {
            Who::Person(person) => person,
            Who::Worker(_) => (identity.name.as_str(), identity.email.as_str()),
            Who::Dispatcher => (super::DISPATCHER_NAME, super::FACTORY_EMAIL),
        };
        let oid = self.world.commit(&CommitSpec {
            author,
            committer: author,
            author_time: self.clock,
            commit_time: self.clock,
            message: label.as_bytes(),
            parents,
            base: parents.first().copied(),
            edits,
            tree: None,
        });
        self.records.seen.insert(oid);
        match who {
            Who::Person(_) => {}
            Who::Worker(began) => {
                self.records.published.insert(oid);
                self.records.began.insert(oid, began.to_owned());
            }
            Who::Dispatcher => {
                self.records.published.insert(oid);
            }
        }
        oid
    }

    /// A commit by `who` that leaves the ticket at `status`.
    fn at(&mut self, who: Who<'_>, label: &str, parents: &[Oid], status: &str) -> Oid {
        let text = ticket_text(&self.ticket, status);
        self.commit_text(who, label, parents, &text, &[])
    }

    fn person(&mut self, label: &str, parents: &[Oid], status: &str) -> Oid {
        self.at(Who::Person(PERSON), label, parents, status)
    }

    fn worker(&mut self, label: &str, parents: &[Oid], status: &str, began: &str) -> Oid {
        self.at(Who::Worker(began), label, parents, status)
    }

    fn dispatcher(&mut self, label: &str, parents: &[Oid], status: &str) -> Oid {
        self.at(Who::Dispatcher, label, parents, status)
    }

    /// The base history, with its tip at `c`.
    fn base(&mut self) -> Base {
        let primary = self.primary;
        let o = self.person("O", &[primary], PASSED);
        let a = self.person("A", &[o], APPROVED);
        let c = self.worker("C", &[a], READY, APPROVED);
        self.tip = c;
        Base { o, a, c }
    }

    /// Writes the refs and judges the history.
    fn judge(&self) -> Result<ApprovalHolds, ApprovalVoid> {
        self.world
            .set_ref(&format!("refs/remotes/{REMOTE}/main"), self.primary);
        let name = format!("refs/remotes/{REMOTE}/manyhands/ticket/{}", self.ticket);
        match self.published {
            Published::Tip => self.world.set_ref(&name, self.tip),
            Published::At(oid) => self.world.set_ref(&name, oid),
            Published::Missing => {}
            Published::Symbolic => self
                .world
                .set_symbolic_ref(&name, &format!("refs/remotes/{REMOTE}/main")),
        }
        let repository = self.world.reopen();
        let input = ApprovalInput {
            ticket: &self.ticket,
            remote: REMOTE,
            tip: self.tip,
            primary: self.primary,
            workflow: &self.workflow,
            records: &self.records,
        };
        approval_check_with(&repository, &input, &Bounds::DEFAULT)
    }
}

const ADA: &str = "Ada <ada@example.com>";

/// A step-4 answer about `path`: the reason, no commit, and the text that
/// names the path.
fn void_at(reason: ApprovalReason, path: &str) -> Expected {
    Expected::Void(
        Some(4),
        reason,
        None,
        Some(format!("step 4: {path}: {}", reason.as_str())),
    )
}

/// A ticket file at `status` with the front-matter lines `extra` after its
/// kind.
fn ticket_with(id: &ItemId, status: &str, extra: &str) -> String {
    ticket_text(id, status).replace(
        "manyhands_kind: ticket\n",
        &format!("manyhands_kind: ticket\n{extra}"),
    )
}

impl Hist {
    /// The base history on a primary that holds `path` as `at_primary`, with
    /// A changing it to `at_a`: `p0` is the primary, and the tip is `c`.
    fn file_history(&mut self, path: &str, at_primary: &str, at_a: &str) -> Base {
        let primary = self.primary;
        let p0 = self.write(
            Who::Person(PERSON),
            "P0",
            &[primary],
            &[(path, Some((at_primary.as_bytes(), REGULAR)))],
        );
        self.primary = p0;
        let o = self.person("O", &[p0], PASSED);
        let text = ticket_text(&self.ticket, APPROVED);
        let a = self.commit_text(
            Who::Person(PERSON),
            "A",
            &[o],
            &text,
            &[(path, Some((at_a.as_bytes(), REGULAR)))],
        );
        let c = self.worker("C", &[a], READY, APPROVED);
        self.tip = c;
        Base { o, a, c }
    }

    /// A person's commit on `parents` that leaves the ticket at `merge_ready`
    /// and makes `edits`.
    fn ready(&mut self, label: &str, parents: &[Oid], edits: &[Edit<'_>]) -> Oid {
        let text = ticket_text(&self.ticket, READY);
        self.commit_text(Who::Person(PERSON), label, parents, &text, edits)
    }
}

/// A file the primary and A change in turn, and what each makes of it.
const LIB: &str = "src/lib.rs";
const LIB_BASE: &str = "1\n2\n3\n4\n5\n6\n7\n";
const LIB_A: &str = "one\n2\n3\n4\n5\n6\n7\n";
const LIB_PRIMARY: &str = "1\n2\n3\n4\n5\n6\nseven\n";
const LIB_BOTH: &str = "one\n2\n3\n4\n5\n6\nseven\n";
const LIB_A_LINE_2: &str = "1\ntwo\n3\n4\n5\n6\n7\n";
const LIB_PRIMARY_LINE_2: &str = "1\nII\n3\n4\n5\n6\n7\n";

type Row = (&'static str, fn(&mut Hist) -> Expected);

/// Steps 1, 2, 5 and 3 of the approval check (design Part C; K-18, K-20), the
/// required outcomes of plan Task 7. Every holding row is also a history
/// step 4 passes (P-2): after the approval only the status, comments and the
/// primary the history last merged change.
#[test]
fn steps_1_2_5_and_3() {
    let rows: Vec<Row> = vec![
        // Step 1: the approval.
        ("the base holds", |h| {
            let b = h.base();
            Expected::Holds(b.a, ADA)
        }),
        ("no approval", |h| {
            let primary = h.primary;
            let o = h.person("O", &[primary], PASSED);
            h.tip = h.worker("C", &[o], READY, PASSED);
            void(Some(1), ApprovalReason::NoApproval, None)
        }),
        ("an approval by a worker's commit", |h| {
            let primary = h.primary;
            let o = h.person("O", &[primary], PASSED);
            let a = h.worker("A", &[o], APPROVED, PASSED);
            h.tip = h.worker("C", &[a], READY, APPROVED);
            void(Some(1), ApprovalReason::NoApproval, None)
        }),
        (
            "an approval by a commit recorded as published by the factory",
            |h| {
                let b = h.base();
                h.records.published.insert(b.a);
                void(Some(1), ApprovalReason::NoApproval, None)
            },
        ),
        ("an approval by a commit not seen from the remote", |h| {
            let b = h.base();
            h.records.seen.remove(&b.a);
            void(Some(1), ApprovalReason::NoApproval, None)
        }),
        ("two approvals on parallel lines, merged", |h| {
            let primary = h.primary;
            let o = h.person("O", &[primary], PASSED);
            let first = h.person("Ax", &[o], APPROVED);
            let second = h.at(Who::Person(BOB), "Ay", &[o], APPROVED);
            let merge = h.person("Mg", &[first, second], APPROVED);
            h.tip = h.worker("C", &[merge], READY, APPROVED);
            void(
                Some(1),
                ApprovalReason::ConcurrentApprovals,
                Some(first.max(second)),
            )
        }),
        (
            "a re-approval after a revocation holds with the later",
            |h| {
                let primary = h.primary;
                let o = h.person("O", &[primary], PASSED);
                let first = h.person("A1", &[o], APPROVED);
                let revoked = h.person("R", &[first], REQUESTED);
                let second = h.at(Who::Person(BOB), "A2", &[revoked], APPROVED);
                h.tip = h.worker("C", &[second], READY, APPROVED);
                Expected::Holds(second, "Bob <bob@example.com>")
            },
        ),
        (
            "concurrent approvals merged, then a revocation and a later approval (decision 11)",
            |h| {
                let primary = h.primary;
                let o = h.person("O", &[primary], PASSED);
                let first = h.person("Ax", &[o], APPROVED);
                let second = h.at(Who::Person(BOB), "Ay", &[o], APPROVED);
                let merge = h.person("Mg", &[first, second], APPROVED);
                let revoked = h.person("R", &[merge], REQUESTED);
                let latest = h.person("Z", &[revoked], APPROVED);
                h.tip = h.worker("C", &[latest], READY, APPROVED);
                Expected::Holds(latest, ADA)
            },
        ),
        // K-16 on raw authors: the part after the last `@`.
        (
            "an approval whose address holds the factory's domain before its last @",
            |h| {
                let primary = h.primary;
                let o = h.person("O", &[primary], PASSED);
                let author = ("Ada", "ada@manyhands.invalid@example.com");
                let a = h.at(Who::Person(author), "A", &[o], APPROVED);
                h.tip = h.worker("C", &[a], READY, APPROVED);
                Expected::Holds(a, "Ada <ada@manyhands.invalid@example.com>")
            },
        ),
        (
            "an approval whose address ends in the factory's domain, in capitals",
            |h| {
                let primary = h.primary;
                let o = h.person("O", &[primary], PASSED);
                let author = ("Ada", "ada@example.com@MANYHANDS.INVALID");
                let a = h.at(Who::Person(author), "A", &[o], APPROVED);
                h.tip = h.worker("C", &[a], READY, APPROVED);
                void(Some(1), ApprovalReason::NoApproval, None)
            },
        ),
        // A status is the `status` of `ticket.md` whatever its mode (P-3),
        // none when the file is not a regular blob.
        ("an executable ticket file still has a status", |h| {
            h.mode = EXECUTABLE;
            let b = h.base();
            Expected::Holds(b.a, ADA)
        }),
        ("a ticket file that is a symbolic link has no status", |h| {
            let primary = h.primary;
            let o = h.person("O", &[primary], PASSED);
            h.mode = LINK;
            let a = h.person("A", &[o], APPROVED);
            h.mode = REGULAR;
            h.tip = h.worker("C", &[a], READY, APPROVED);
            void(Some(1), ApprovalReason::NoApproval, None)
        }),
        // D-29 (d): the mode test comes before the memo. A symbolic link whose
        // blob is the one an earlier commit holds as a regular file, in the
        // order the commits are read, still has no status.
        (
            "a symbolic link to the blob of a regular ticket file read earlier",
            |h| {
                let b = h.base();
                // The commits are read in ID order, and so the link's commit
                // must sort after C's.
                let linked = (0..)
                    .map(|number| {
                        h.mode = LINK;
                        let text = ticket_text(&h.ticket, READY);
                        let linked = h.commit_text(
                            Who::Person(PERSON),
                            &format!("L{number}"),
                            &[b.c],
                            &text,
                            &[],
                        );
                        h.mode = REGULAR;
                        linked
                    })
                    .find(|linked| *linked > b.c)
                    .unwrap();
                h.tip = linked;
                void(Some(2), ApprovalReason::Revoked, Some(linked))
            },
        ),
        // Step 2: revocation.
        ("a person's changes_requested after A", |h| {
            let b = h.base();
            let r = h.person("R", &[b.c], REQUESTED);
            h.tip = r;
            Expected::Void(
                Some(2),
                ApprovalReason::Revoked,
                Some(r),
                Some(format!("step 2: {r}: revoked")),
            )
        }),
        (
            "one on a parallel line made before A and merged after",
            |h| {
                let primary = h.primary;
                let o = h.person("O", &[primary], PASSED);
                let early = h.person("R", &[o], REQUESTED);
                let a = h.person("A", &[o], APPROVED);
                let c = h.worker("C", &[a], READY, APPROVED);
                h.tip = h.person("Mg", &[c, early], READY);
                void(Some(2), ApprovalReason::Revoked, Some(early))
            },
        ),
        ("one not seen from the remote", |h| {
            let b = h.base();
            let r = h.person("R", &[b.c], REQUESTED);
            h.records.seen.remove(&r);
            h.tip = r;
            void(Some(2), ApprovalReason::Revoked, Some(r))
        }),
        ("an oversize ticket file after A reads as no status", |h| {
            let b = h.base();
            let text = ticket_text(&h.ticket, READY).replace("The body.", &"x".repeat(300 * 1024));
            let big = h.commit_text(Who::Person(PERSON), "Big", &[b.c], &text, &[]);
            h.tip = big;
            void(Some(2), ApprovalReason::Revoked, Some(big))
        }),
        // Owner decision 20 (amends K-18): a commit with no parents changes
        // the status only when its `ticket.md` has one.
        (
            "a person's parentless commit without the ticket's file, merged after A",
            |h| {
                let b = h.base();
                let root = h.write(
                    Who::Person(PERSON),
                    "Root",
                    &[],
                    &[("vendor/x.txt", Some((b"x\n", REGULAR)))],
                );
                h.tip = h.person("Mg", &[b.c, root], READY);
                Expected::Holds(b.a, ADA)
            },
        ),
        (
            "a person's parentless commit with the ticket's file at another status, merged after A",
            |h| {
                let b = h.base();
                let root = h.person("Root", &[], REQUESTED);
                h.tip = h.person("Mg", &[b.c, root], READY);
                void(Some(2), ApprovalReason::Revoked, Some(root))
            },
        ),
        (
            "a person's comment from a stale checkout at A, merged with C",
            |h| {
                let b = h.base();
                let id = item_id(600, 7);
                let text = comment_text(&id, &h.ticket, None, 600, ADA);
                let path = comment_path(&h.ticket, &id);
                let comment: Edit<'_> = (&path, Some((text.as_bytes(), REGULAR)));
                let stale = {
                    let file = ticket_text(&h.ticket, APPROVED);
                    h.commit_text(Who::Person(PERSON), "K", &[b.a], &file, &[comment])
                };
                let file = ticket_text(&h.ticket, READY);
                h.tip = h.commit_text(Who::Person(PERSON), "M", &[stale, b.c], &file, &[]);
                Expected::Holds(b.a, ADA)
            },
        ),
        ("a person's merge of the primary after C", |h| {
            let b = h.base();
            let moved: Edit<'_> = ("README.md", Some((b"moved\n", REGULAR)));
            let primary = h.primary;
            let p1 = h.write(Who::Person(PERSON), "P1", &[primary], &[moved]);
            let file = ticket_text(&h.ticket, READY);
            h.tip = h.commit_text(Who::Person(PERSON), "Mx", &[b.c, p1], &file, &[moved]);
            h.primary = p1;
            Expected::Holds(b.a, ADA)
        }),
        (
            "Bob's merge of a factory commit not after A, keeping review_passed",
            |h| {
                let b = h.base();
                let w = h.worker("W", &[b.o], PASSED, PASSED);
                h.tip = h.at(Who::Person(BOB), "Bm", &[b.c, w], PASSED);
                void(Some(2), ApprovalReason::Revoked, Some(h.tip))
            },
        ),
        // Step 3: the close status's path.
        (
            "a factory commit after A, Bob's merge, then a worker's commit from review_passed",
            |h| {
                let b = h.base();
                let w = h.worker("W", &[b.a], PASSED, APPROVED);
                let merge = h.at(Who::Person(BOB), "Bm", &[b.c, w], PASSED);
                let t = h.worker("T", &[merge, b.c], READY, PASSED);
                h.tip = t;
                void(Some(3), ApprovalReason::CloseNotFromApprovedRun, Some(t))
            },
        ),
        ("the dispatcher's own commit after C", |h| {
            let b = h.base();
            let text = ticket_text(&h.ticket, READY).replace(
                &format!("status: {READY}\n"),
                &format!("status: {READY}\nworker: implementer-1\n"),
            );
            h.tip = h.commit_text(Who::Dispatcher, "D", &[b.c], &text, &[]);
            Expected::Holds(b.a, ADA)
        }),
        // Not revoked: step 2 passes it, and step 4 voids it as changed
        // content.
        (
            "a person's commit after A that changes only the body",
            |h| {
                let b = h.base();
                let text = ticket_text(&h.ticket, READY).replace("The body.", "Another body.");
                h.tip = h.commit_text(Who::Person(PERSON), "Body", &[b.c], &text, &[]);
                void_at(ApprovalReason::ContentChanged, &ticket_path(&h.ticket))
            },
        ),
        // Step 5.
        ("a workflow with no close", |h| {
            h.base();
            let text = WORKFLOW.replace("merge_ready = \"close\"", "merge_ready = \"notify\"");
            h.workflow = parse_workflow(WORKFLOW_PATH, &text).expect("a valid workflow");
            void(Some(5), ApprovalReason::NoCloseAction, None)
        }),
        ("T a worker's commit at review_passed", |h| {
            let b = h.base();
            let t = h.worker("T", &[b.a], PASSED, APPROVED);
            h.tip = t;
            void(Some(5), ApprovalReason::NotCloseStatus, Some(t))
        }),
        (
            "merge_ready set by a run that began at review_passed",
            |h| {
                let primary = h.primary;
                let o = h.person("O", &[primary], PASSED);
                let a = h.person("A", &[o], APPROVED);
                let c = h.worker("C", &[a], READY, PASSED);
                h.tip = c;
                void(Some(3), ApprovalReason::CloseNotFromApprovedRun, Some(c))
            },
        ),
        (
            "merge_ready set before a revocation and a re-approval, carried by the dispatcher",
            |h| {
                let primary = h.primary;
                let o = h.person("O", &[primary], PASSED);
                let a1 = h.person("A1", &[o], APPROVED);
                let c1 = h.worker("C1", &[a1], READY, APPROVED);
                let r = h.person("R", &[a1], REQUESTED);
                let a2 = h.person("A2", &[r], APPROVED);
                h.tip = h.dispatcher("D", &[c1, a2], READY);
                void(Some(3), ApprovalReason::CloseBeforeApproval, Some(c1))
            },
        ),
        (
            "a dispatcher's merge whose parents both carry merge_ready, one setter from an unapproved run",
            |h| {
                let b = h.base();
                let other = h.worker("C2", &[b.a], READY, PASSED);
                h.tip = h.dispatcher("D", &[b.c, other], READY);
                void(
                    Some(3),
                    ApprovalReason::CloseNotFromApprovedRun,
                    Some(other),
                )
            },
        ),
        (
            "row 19's history with T at the factory's address but not recorded as published (decision 12)",
            |h| {
                let b = h.base();
                let w = h.worker("W", &[b.a], PASSED, APPROVED);
                let merge = h.at(Who::Person(BOB), "Bm", &[b.c, w], PASSED);
                let t = h.worker("T", &[merge, b.c], READY, APPROVED);
                h.records.published.remove(&t);
                h.tip = t;
                void(Some(3), ApprovalReason::CloseNotFromApprovedRun, Some(t))
            },
        ),
        ("the dispatcher's commit sets merge_ready on A", |h| {
            let primary = h.primary;
            let o = h.person("O", &[primary], PASSED);
            let a = h.person("A", &[o], APPROVED);
            let d = h.dispatcher("D", &[a], READY);
            h.tip = d;
            void(Some(3), ApprovalReason::CloseNotFromApprovedRun, Some(d))
        }),
        (
            "a worker's commit on C keeps merge_ready, published, with no start status",
            |h| {
                let b = h.base();
                let kept = h.worker("K", &[b.c], READY, APPROVED);
                h.records.began.remove(&kept);
                h.tip = kept;
                void(Some(3), ApprovalReason::CloseNotFromApprovedRun, Some(kept))
            },
        ),
        (
            "C has a start status recorded but is not held as published",
            |h| {
                let b = h.base();
                h.records.published.remove(&b.c);
                void(Some(3), ApprovalReason::CloseNotFromApprovedRun, Some(b.c))
            },
        ),
        // D-29 (a): the dispatcher's exemption is its name and address exactly;
        // the factory's address in other capitals is a worker's, and a worker
        // commit on the path needs a run's start status.
        (
            "a commit published as the dispatcher with the factory's address in capitals, no start status",
            |h| {
                let b = h.base();
                let author = (super::DISPATCHER_NAME, "NOREPLY@manyhands.invalid");
                let it = h.at(Who::Person(author), "D", &[b.c], READY);
                h.records.published.insert(it);
                h.tip = it;
                void(Some(3), ApprovalReason::CloseNotFromApprovedRun, Some(it))
            },
        ),
        // D-29 (c): B-4 alone. The setter is a person's commit, whose address
        // is not the factory's, so only the record that the factory published
        // it can refuse it. It is below A, where step 2 does not judge it, and
        // the dispatcher carries its status to the tip.
        (
            "a setter authored by a person, a start status recorded, not held as published",
            |h| {
                let primary = h.primary;
                let o = h.person("O", &[primary], PASSED);
                let c = h.person("C", &[o], READY);
                h.records.began.insert(c, APPROVED.to_owned());
                let a = h.person("A", &[c], APPROVED);
                h.tip = h.dispatcher("D", &[c, a], READY);
                void(Some(3), ApprovalReason::CloseNotFromApprovedRun, Some(c))
            },
        ),
        // The published branch and the repository checks.
        ("a published branch holding a commit T lacks", |h| {
            let b = h.base();
            let ahead = h.person("X", &[b.c], READY);
            h.published = Published::At(ahead);
            void(None, ApprovalReason::BehindPublished, Some(ahead))
        }),
        ("no published ticket branch", |h| {
            h.base();
            h.published = Published::Missing;
            void(None, ApprovalReason::BehindPublished, None)
        }),
        // X-12: a ref that names another ref is not one the store published.
        (
            "a published ticket branch that is a symbolic reference",
            |h| {
                h.base();
                h.published = Published::Symbolic;
                void(None, ApprovalReason::Unreadable, None)
            },
        ),
        ("a planted commit-graph", |h| {
            h.base();
            h.world.plant("objects/info/commit-graph", b"CGPH");
            Expected::Void(
                None,
                ApprovalReason::CommitGraph,
                None,
                Some("repository: commit_graph".to_owned()),
            )
        }),
    ];
    run_rows(rows);
}

/// Judges each row on a history of its own and reports every row that is
/// answered wrongly.
fn run_rows(rows: Vec<Row>) {
    let mut wrong = Vec::new();
    for (label, setup) in rows {
        let mut hist = Hist::new();
        let expected = setup(&mut hist);
        let result = hist.judge();
        match (expected, result) {
            (Expected::Holds(approval, approver), Ok(holds)) => {
                let actual = (holds.approval, holds.approver);
                if actual != (approval, approver.to_owned()) {
                    wrong.push(format!(
                        "{label}: holds {actual:?}, expected {:?}",
                        (approval, approver)
                    ));
                }
            }
            (Expected::Void(step, reason, commit, text), Err(answer)) => {
                let actual = (answer.step, answer.reason, answer.commit);
                if actual != (step, reason, commit) {
                    wrong.push(format!(
                        "{label}: {actual:?}, expected {:?}",
                        (step, reason, commit)
                    ));
                }
                if let Some(text) = text
                    && answer.to_string() != text
                {
                    wrong.push(format!(
                        "{label}: text {:?}, expected {text:?}",
                        answer.to_string()
                    ));
                }
            }
            (Expected::Holds(approval, _), Err(answer)) => {
                wrong.push(format!(
                    "{label}: void ({answer}), expected to hold {approval}"
                ));
            }
            (Expected::Void(step, reason, commit, _), Ok(holds)) => {
                wrong.push(format!(
                    "{label}: held {holds:?}, expected {:?}",
                    (step, reason, commit)
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// A void answer's text names its step, its commit or path (control
/// characters escaped) and its reason.
#[test]
fn a_void_answer_reads_as_text() {
    let answer = ApprovalVoid {
        step: Some(4),
        reason: ApprovalReason::MergeConflict,
        commit: None,
        path: Some("a\0b".to_owned()),
    };
    assert_eq!(answer.to_string(), "step 4: a\\u{0}b: merge_conflict");
}

/// Step 4 of the approval check (design Part D; K-19, decisions 2 and 6): the
/// content T holds is what the person approved, merged file by file with the
/// primary, and T's merge with the primary the close will use is clean. Every
/// holding row holds the whole check (P-2).
#[test]
fn step_4_content() {
    let rows: Vec<Row> = vec![
        // What holds: only what the factory and the person's comments change.
        ("a person's comment after A", |h| {
            let b = h.base();
            let id = item_id(600, 7);
            let text = comment_text(&id, &h.ticket, None, 600, ADA);
            let path = comment_path(&h.ticket, &id);
            h.tip = h.ready("K", &[b.c], &[(&path, Some((text.as_bytes(), REGULAR)))]);
            Expected::Holds(b.a, ADA)
        }),
        (
            "the factory's changes to the status and the five fields",
            |h| {
                let b = h.base();
                let text = ticket_with(
                    &h.ticket,
                    READY,
                    "queue: implementation\npriority: 3\nassignee: Bob\nworker: implementer-1\n\
                     worker_since: 2026-12-06T10:00:00Z\n",
                );
                h.tip = h.commit_text(Who::Worker(APPROVED), "D", &[b.c], &text, &[]);
                Expected::Holds(b.a, ADA)
            },
        ),
        ("a person's change to fields A held", |h| {
            let primary = h.primary;
            let o = h.person("O", &[primary], PASSED);
            let held = ticket_with(&h.ticket, APPROVED, "priority: 1\nqueue: implementation\n");
            let a = h.commit_text(Who::Person(PERSON), "A", &[o], &held, &[]);
            let c = h.worker("C", &[a], READY, APPROVED);
            let moved = ticket_with(&h.ticket, READY, "priority: 5\nassignee: Bob\n");
            h.tip = h.commit_text(Who::Person(PERSON), "F", &[c], &moved, &[]);
            Expected::Holds(a, ADA)
        }),
        (
            "deps reordered and parent: null dropped by a save (F-23)",
            |h| {
                let (d1, d2) = (item_id(1, 1), item_id(2, 2));
                let primary = h.primary;
                let o = h.person("O", &[primary], PASSED);
                let held = ticket_with(
                    &h.ticket,
                    APPROVED,
                    &format!("parent: null\ndeps: [{d2}, {d1}]\n"),
                );
                let a = h.commit_text(Who::Person(PERSON), "A", &[o], &held, &[]);
                let saved = ticket_with(&h.ticket, READY, &format!("deps: [{d1}, {d2}]\n"));
                h.tip = h.commit_text(Who::Worker(APPROVED), "C", &[a], &saved, &[]);
                Expected::Holds(a, ADA)
            },
        ),
        ("parent: null added after A", |h| {
            let b = h.base();
            let text = ticket_with(&h.ticket, READY, "parent: null\n");
            h.tip = h.commit_text(Who::Person(PERSON), "T", &[b.c], &text, &[]);
            Expected::Holds(b.a, ADA)
        }),
        ("an empty deps added after A", |h| {
            let b = h.base();
            let text = ticket_with(&h.ticket, READY, "deps: []\n");
            h.tip = h.commit_text(Who::Person(PERSON), "T", &[b.c], &text, &[]);
            Expected::Holds(b.a, ADA)
        }),
        ("a null deps added after A", |h| {
            let b = h.base();
            let text = ticket_with(&h.ticket, READY, "deps: ~\n");
            h.tip = h.commit_text(Who::Person(PERSON), "T", &[b.c], &text, &[]);
            Expected::Holds(b.a, ADA)
        }),
        ("an empty deps dropped by a save", |h| {
            let primary = h.primary;
            let o = h.person("O", &[primary], PASSED);
            let held = ticket_with(&h.ticket, APPROVED, "deps: []\n");
            let a = h.commit_text(Who::Person(PERSON), "A", &[o], &held, &[]);
            h.tip = h.worker("C", &[a], READY, APPROVED);
            Expected::Holds(a, ADA)
        }),
        (
            "a clean merge of a primary that changed another file",
            |h| {
                let b = h.base();
                let primary = h.primary;
                let other: Edit<'_> = ("src/other.rs", Some((b"other\n", REGULAR)));
                let p1 = h.write(Who::Person(PERSON), "P1", &[primary], &[other]);
                h.tip = h.ready("Mx", &[b.c, p1], &[other]);
                h.primary = p1;
                Expected::Holds(b.a, ADA)
            },
        ),
        (
            "a clean merge of a primary that changed another line of A's file",
            |h| {
                let b = h.file_history(LIB, LIB_BASE, LIB_A);
                let p0 = h.primary;
                let moved: Edit<'_> = (LIB, Some((LIB_PRIMARY.as_bytes(), REGULAR)));
                let p1 = h.write(Who::Person(PERSON), "P1", &[p0], &[moved]);
                let both: Edit<'_> = (LIB, Some((LIB_BOTH.as_bytes(), REGULAR)));
                h.tip = h.ready("Mx", &[b.c, p1], &[both]);
                h.primary = p1;
                Expected::Holds(b.a, ADA)
            },
        ),
        // What is content_changed.
        ("a title changed", |h| {
            let b = h.base();
            let text = ticket_text(&h.ticket, READY).replace("A ticket", "Another ticket");
            h.tip = h.commit_text(Who::Person(PERSON), "T", &[b.c], &text, &[]);
            void_at(ApprovalReason::ContentChanged, &ticket_path(&h.ticket))
        }),
        ("a body changed", |h| {
            let b = h.base();
            let text = ticket_text(&h.ticket, READY).replace("The body.", "The body, changed.");
            h.tip = h.commit_text(Who::Person(PERSON), "T", &[b.c], &text, &[]);
            void_at(ApprovalReason::ContentChanged, &ticket_path(&h.ticket))
        }),
        ("the members of deps changed", |h| {
            let b = h.base();
            let text = ticket_with(&h.ticket, READY, &format!("deps: [{}]\n", item_id(3, 3)));
            h.tip = h.commit_text(Who::Person(PERSON), "T", &[b.c], &text, &[]);
            void_at(ApprovalReason::ContentChanged, &ticket_path(&h.ticket))
        }),
        ("a key added to the ticket", |h| {
            let b = h.base();
            let text = ticket_with(&h.ticket, READY, "customer: acme\n");
            h.tip = h.commit_text(Who::Person(PERSON), "T", &[b.c], &text, &[]);
            void_at(ApprovalReason::ContentChanged, &ticket_path(&h.ticket))
        }),
        // A null value equals an absent key only for `parent` (the canonical
        // writer drops it, F-23) and the factory's keys; `deps` null, empty
        // and absent are alike (decision 16).
        ("a key with a null value added", |h| {
            let b = h.base();
            let text = ticket_with(&h.ticket, READY, "\"x\": null\n");
            h.tip = h.commit_text(Who::Person(PERSON), "T", &[b.c], &text, &[]);
            void_at(ApprovalReason::ContentChanged, &ticket_path(&h.ticket))
        }),
        // A key or value with a YAML tag is a different one, not the plain
        // key or null it wraps.
        ("a tagged key named status added", |h| {
            let b = h.base();
            let text = ticket_with(&h.ticket, READY, "!x status: x\n");
            h.tip = h.commit_text(Who::Person(PERSON), "T", &[b.c], &text, &[]);
            void_at(ApprovalReason::ContentChanged, &ticket_path(&h.ticket))
        }),
        ("a tagged key named deps with an empty value added", |h| {
            let b = h.base();
            let text = ticket_with(&h.ticket, READY, "!x deps: []\n");
            h.tip = h.commit_text(Who::Person(PERSON), "T", &[b.c], &text, &[]);
            void_at(ApprovalReason::ContentChanged, &ticket_path(&h.ticket))
        }),
        ("a key with a tagged null value added", |h| {
            let b = h.base();
            let text = ticket_with(&h.ticket, READY, "k: !payload ~\n");
            h.tip = h.commit_text(Who::Person(PERSON), "T", &[b.c], &text, &[]);
            void_at(ApprovalReason::ContentChanged, &ticket_path(&h.ticket))
        }),
        ("the ticket file's mode changed", |h| {
            let b = h.base();
            h.mode = EXECUTABLE;
            h.tip = h.ready("T", &[b.c], &[]);
            h.mode = REGULAR;
            void_at(ApprovalReason::ContentChanged, &ticket_path(&h.ticket))
        }),
        (
            "a file that is not a comment added in the comment folder",
            |h| {
                let b = h.base();
                let path = format!(".manyhands/comments/{}/notes.txt", h.ticket);
                h.tip = h.ready("T", &[b.c], &[(&path, Some((b"notes\n", REGULAR)))]);
                void_at(ApprovalReason::ContentChanged, &path)
            },
        ),
        (
            "a comment of another ticket added in the comment folder",
            |h| {
                let b = h.base();
                let id = item_id(600, 8);
                let other = item_id(700, 9);
                let text = comment_text(&id, &other, None, 600, ADA);
                let path = comment_path(&h.ticket, &id);
                h.tip = h.ready("T", &[b.c], &[(&path, Some((text.as_bytes(), REGULAR)))]);
                void_at(ApprovalReason::ContentChanged, &path)
            },
        ),
        ("src/lib.rs changed", |h| {
            let b = h.file_history(LIB, LIB_BASE, LIB_A);
            let changed: Edit<'_> = (LIB, Some((b"changed\n", REGULAR)));
            h.tip = h.ready("T", &[b.c], &[changed]);
            void_at(ApprovalReason::ContentChanged, LIB)
        }),
        (
            "the first path in byte order is named: the ticket before src/lib.rs",
            |h| {
                let b = h.file_history(LIB, LIB_BASE, LIB_A);
                let changed: Edit<'_> = (LIB, Some((b"changed\n", REGULAR)));
                let text = ticket_text(&h.ticket, READY).replace("A ticket", "Another ticket");
                h.tip = h.commit_text(Who::Person(PERSON), "T", &[b.c], &text, &[changed]);
                void_at(ApprovalReason::ContentChanged, &ticket_path(&h.ticket))
            },
        ),
        ("an ours merge of the primary after A", |h| {
            let b = h.file_history(LIB, LIB_BASE, LIB_A);
            let p0 = h.primary;
            let moved: Edit<'_> = (LIB, Some((LIB_PRIMARY.as_bytes(), REGULAR)));
            let p1 = h.write(Who::Person(PERSON), "P1", &[p0], &[moved]);
            h.tip = h.ready("Mo", &[b.c, p1], &[]);
            h.primary = p1;
            void_at(ApprovalReason::ContentChanged, LIB)
        }),
        // What is merge_conflict.
        (
            "A changed a line the primary later changed differently, T holding a resolution",
            |h| {
                let b = h.file_history(LIB, LIB_BASE, LIB_A_LINE_2);
                let p0 = h.primary;
                let moved: Edit<'_> = (LIB, Some((LIB_PRIMARY_LINE_2.as_bytes(), REGULAR)));
                let p1 = h.write(Who::Person(PERSON), "P1", &[p0], &[moved]);
                let resolved: Edit<'_> = (
                    LIB,
                    Some((b"1\nresolved\n3\n4\n5\n6\n7\n".as_slice(), REGULAR)),
                );
                h.tip = h.ready("Mr", &[b.c, p1], &[resolved]);
                h.primary = p1;
                void_at(ApprovalReason::MergeConflict, LIB)
            },
        ),
        (
            "A edited a file the primary later renamed, T holding git's rename-aware result",
            |h| {
                let b = h.file_history("src/old.rs", LIB_BASE, LIB_A);
                let p0 = h.primary;
                let renamed: [Edit<'_>; 2] = [
                    ("src/old.rs", None),
                    ("src/new.rs", Some((LIB_BASE.as_bytes(), REGULAR))),
                ];
                let p1 = h.write(Who::Person(PERSON), "P1", &[p0], &renamed);
                let result: [Edit<'_>; 2] = [
                    ("src/old.rs", None),
                    ("src/new.rs", Some((LIB_A.as_bytes(), REGULAR))),
                ];
                h.tip = h.ready("Mx", &[b.c, p1], &result);
                h.primary = p1;
                void_at(ApprovalReason::MergeConflict, "src/old.rs")
            },
        ),
        // What is close_conflict (decision 6).
        (
            "the primary moved after T's last merge and changed a line T changed",
            |h| {
                let b = h.file_history(LIB, LIB_BASE, LIB_A_LINE_2);
                let p0 = h.primary;
                let moved: Edit<'_> = (LIB, Some((LIB_PRIMARY_LINE_2.as_bytes(), REGULAR)));
                h.primary = h.write(Who::Person(PERSON), "P1", &[p0], &[moved]);
                h.tip = b.c;
                void_at(ApprovalReason::CloseConflict, LIB)
            },
        ),
        (
            "the primary moved after T's last merge and changed another line",
            |h| {
                let b = h.file_history(LIB, LIB_BASE, LIB_A);
                let p0 = h.primary;
                let moved: Edit<'_> = (LIB, Some((LIB_PRIMARY.as_bytes(), REGULAR)));
                h.primary = h.write(Who::Person(PERSON), "P1", &[p0], &[moved]);
                h.tip = b.c;
                Expected::Holds(b.a, ADA)
            },
        ),
        // The merge base.
        ("a primary with no history in common with T", |h| {
            let b = h.base();
            h.primary = h.write(
                Who::Person(PERSON),
                "U",
                &[],
                &[("x", Some((b"x", REGULAR)))],
            );
            void(Some(4), ApprovalReason::NoMergeBase, Some(b.c))
        }),
    ];
    run_rows(rows);
}

/// The merge ignores gitattributes (decision 2, F-9): A changed a line the
/// primary later changed differently, T holds the union of both, and
/// `* merge=union` is planted in `info/attributes` and in the clone's
/// working-tree `.gitattributes`, where libgit2's own merge would resolve the
/// conflict silently. The check still voids with `merge_conflict`.
#[test]
fn the_merge_ignores_gitattributes() {
    let rows: Vec<Row> = vec![("a union of two changes of one line", |h| {
        h.world.plant("info/attributes", b"* merge=union\n");
        let workdir = h.world.repository.workdir().unwrap().to_path_buf();
        std::fs::write(workdir.join(".gitattributes"), "* merge=union\n").unwrap();
        // The attribute is in effect for libgit2, so the row shows the check
        // does not read it.
        let attribute = h
            .world
            .repository
            .get_attr(
                std::path::Path::new(LIB),
                "merge",
                git2::AttrCheckFlags::FILE_THEN_INDEX,
            )
            .unwrap();
        assert_eq!(attribute, Some("union"));
        let b = h.file_history(LIB, LIB_BASE, LIB_A_LINE_2);
        let p0 = h.primary;
        let moved: Edit<'_> = (LIB, Some((LIB_PRIMARY_LINE_2.as_bytes(), REGULAR)));
        let p1 = h.write(Who::Person(PERSON), "P1", &[p0], &[moved]);
        let union: Edit<'_> = (
            LIB,
            Some((b"1\ntwo\nII\n3\n4\n5\n6\n7\n".as_slice(), REGULAR)),
        );
        h.tip = h.ready("Mu", &[b.c, p1], &[union]);
        h.primary = p1;
        void_at(ApprovalReason::MergeConflict, LIB)
    })];
    run_rows(rows);
}

/// A void answer is an error, and its text escapes the control and format
/// characters of a path as the guard's does (D-32, D-34): the bidirectional
/// controls, the other format characters, and a NUL; a letter outside ASCII
/// stays as it is.
#[test]
fn a_void_is_an_error_with_escaped_text() {
    let answer = ApprovalVoid {
        step: Some(4),
        reason: ApprovalReason::ContentChanged,
        commit: None,
        path: Some("a\u{202e}b\u{2066}c\u{200f}\u{61c}\u{feff}\u{0}\u{e9}/x".to_owned()),
    };
    let error: &dyn std::error::Error = &answer;
    assert_eq!(
        error.to_string(),
        "step 4: a\\u{202e}b\\u{2066}c\\u{200f}\\u{61c}\\u{feff}\\u{0}\u{e9}/x: content_changed"
    );
}
