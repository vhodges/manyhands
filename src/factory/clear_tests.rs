use std::path::Path;

use rusqlite::{Connection, params};
use serde_json::json;
use time::OffsetDateTime;

use super::RepositoryUrl;
use super::clear::{ClearRefusal, request_clear};
use super::records::{
    ClearListing, ClearPart, ListedRepository, OwedKind, RunEnded, RunKind, RunOutcome, RunStep,
    StepChange, TicketChange, TicketFlag, TicketPark, TicketStuck,
};
use super::store::{DISPATCHER_SQL, FactoryStore, RUNS_SQL};
use crate::{canonical::ItemId, repository::ProcessProbe};

/// A factory directory with a `factory.toml` that lists `hub` only (or none).
const CONFIGURATION: &str = "\
operator = \"Ada Lovelace <ada@example.com>\"

[[repository]]
name = \"hub\"
url = \"git@example.com:org/hub.git\"
";

/// The repository `factory.toml` lists, and one it does not.
const LISTED: &str = "example.com/org/hub";
const DELISTED: &str = "example.com/org/gone";
const TICKET: &str = "01M91AM8JV71BNVYGNJHXTCAPR";
const OTHER_TICKET: &str = "01M999J875TP4688RBGRS8NT7W";

struct Probe(bool);

impl ProcessProbe for Probe {
    fn exists(&self, _pid: u32) -> bool {
        self.0
    }
}

fn ticket() -> ItemId {
    TICKET.parse().unwrap()
}

fn source(text: &str) -> RepositoryUrl {
    RepositoryUrl::from_normalised(text).unwrap()
}

fn at(seconds: i128) -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp_nanos(1_800_000_000_123_456_789 + seconds * 1_000_000_000)
        .unwrap()
}

/// A run of `repository` for `id` that has ended with `change` made to the
/// ticket's state, given the run's number.
fn finished(
    store: &FactoryStore,
    repository: &str,
    id: &ItemId,
    change: impl FnOnce(i64) -> TicketChange,
) -> i64 {
    let run = store
        .start_run(&source(repository), id, "agent", "Ada", RunKind::Run, at(1))
        .unwrap();
    store
        .advance(
            run,
            RunStep::Ended,
            at(2),
            &StepChange {
                ended: Some(RunEnded::Exited(0)),
                outcome: Some(RunOutcome::Parked),
                ticket: vec![change(run), TicketChange::Release],
                ..StepChange::default()
            },
        )
        .unwrap();
    run
}

/// A run of `repository` for the ticket at `step`, with its pack out owed or
/// not.
fn run_at(store: &FactoryStore, repository: &str, step: RunStep, pack_owed: bool) -> i64 {
    let run = store
        .start_run(
            &source(repository),
            &ticket(),
            "agent",
            "Ada",
            RunKind::Run,
            at(1),
        )
        .unwrap();
    store
        .advance(
            run,
            step,
            at(2),
            &StepChange {
                pack_owed: pack_owed.then_some(true),
                ..StepChange::default()
            },
        )
        .unwrap();
    run
}

/// The notice a run that waits tells under `run:<name>:<ticket>`.
fn waits(store: &FactoryStore, name: &str, reason: &str) {
    store
        .tell(&format!("run:{name}:{TICKET}"), reason, at(3))
        .unwrap();
}

fn listing(repositories: &[(&str, &[(ClearPart, i64)])]) -> ClearListing {
    ClearListing {
        repositories: repositories
            .iter()
            .map(|(repository, clears)| ListedRepository {
                repository: source(repository),
                clears: clears.to_vec(),
            })
            .collect(),
    }
}

/// What a clear of the ticket answers.
#[derive(Debug, PartialEq, Eq)]
enum Answer {
    /// `item_not_found`.
    NotFound,
    /// `already_applied`, with what the repositories hold.
    Nothing(ClearListing),
    /// A request recorded with this listing.
    Requested(ClearListing),
}

fn answer_of(directory: &Path, probe: &dyn ProcessProbe) -> Answer {
    match request_clear(directory, &ticket(), at(10), probe) {
        Ok(requested) => Answer::Requested(requested.listing),
        Err(ClearRefusal::ItemNotFound) => Answer::NotFound,
        Err(ClearRefusal::AlreadyApplied { listing, .. }) => Answer::Nothing(listing),
        Err(ClearRefusal::Failed(error)) => panic!("the clear failed: {error:?}"),
    }
}

struct Row {
    name: &'static str,
    /// Whether `factory.toml` is there; a missing file lists every
    /// repository the store holds.
    configured: bool,
    build: fn(&FactoryStore),
    expected: fn() -> Answer,
}

/// What a clear lists (K-10, R-22): each row builds a store, and the answer
/// it gets is the listing and the request recorded, or the refusal.
#[test]
fn what_a_clear_lists() {
    use ClearPart::{Flag, Park, Run, Stuck};
    let rows = [
        Row {
            name: "a flag",
            configured: true,
            build: |store| {
                finished(store, LISTED, &ticket(), |run| {
                    TicketChange::Flag(TicketFlag {
                        run,
                        rule: "1".to_owned(),
                        reason: "wrote_outside".to_owned(),
                        subject: None,
                    })
                });
            },
            expected: || Answer::Requested(listing(&[(LISTED, &[(Flag, 1)])])),
        },
        Row {
            name: "a park",
            configured: true,
            build: |store| {
                finished(store, LISTED, &ticket(), |run| {
                    TicketChange::Park(TicketPark {
                        run,
                        reason: "conflict".to_owned(),
                        path: Some("/clones/hub".to_owned()),
                    })
                });
            },
            expected: || Answer::Requested(listing(&[(LISTED, &[(Park, 1)])])),
        },
        Row {
            name: "a stuck mark",
            configured: true,
            build: |store| {
                finished(store, LISTED, &ticket(), |run| {
                    TicketChange::Stuck(TicketStuck {
                        run,
                        reason: "max_runs".to_owned(),
                    })
                });
            },
            expected: || Answer::Requested(listing(&[(LISTED, &[(Stuck, 1)])])),
        },
        Row {
            name: "a run at returned whose pack out keeps failing",
            configured: true,
            build: |store| {
                run_at(store, LISTED, RunStep::Returned, true);
                waits(store, "hub", "pack_failed");
            },
            expected: || Answer::Requested(listing(&[(LISTED, &[(Run, 1)])])),
        },
        Row {
            name: "a flag, a park and a stuck mark of one repository come in order",
            configured: true,
            build: |store| {
                // One ticket state holds the three marks of the latest runs.
                finished(store, LISTED, &ticket(), |run| {
                    TicketChange::Stuck(TicketStuck {
                        run,
                        reason: "no_commits".to_owned(),
                    })
                });
                finished(store, LISTED, &ticket(), |run| {
                    TicketChange::Park(TicketPark {
                        run,
                        reason: "ticket_closed".to_owned(),
                        path: None,
                    })
                });
                finished(store, LISTED, &ticket(), |run| {
                    TicketChange::Flag(TicketFlag {
                        run,
                        rule: "exchange".to_owned(),
                        reason: "no_such_ref".to_owned(),
                        subject: None,
                    })
                });
            },
            expected: || {
                Answer::Requested(listing(&[(LISTED, &[(Flag, 3), (Park, 2), (Stuck, 1)])]))
            },
        },
        Row {
            name: "an unended run, at running, of a repository factory.toml no longer lists",
            configured: true,
            build: |store| {
                run_at(store, DELISTED, RunStep::Running, false);
            },
            expected: || Answer::Requested(listing(&[(DELISTED, &[(Run, 1)])])),
        },
        Row {
            name: "a flag of a repository factory.toml no longer lists",
            configured: true,
            build: |store| {
                finished(store, DELISTED, &ticket(), |run| {
                    TicketChange::Flag(TicketFlag {
                        run,
                        rule: "2".to_owned(),
                        reason: "forbidden_path".to_owned(),
                        subject: None,
                    })
                });
            },
            expected: || Answer::Requested(listing(&[(DELISTED, &[(Flag, 1)])])),
        },
        Row {
            name: "a run of such a repository whose writes are all paid",
            configured: true,
            build: |store| {
                let run = run_at(store, DELISTED, RunStep::Published, false);
                let seq = store
                    .owe(run, OwedKind::Sync, "request", &json!({"ticket": TICKET}))
                    .unwrap();
                store.paid(run, seq, at(4)).unwrap();
            },
            expected: || Answer::Requested(listing(&[(DELISTED, &[(Run, 1)])])),
        },
        Row {
            name: "such a run that owes an unpaid sync is not listed",
            configured: true,
            build: |store| {
                let run = run_at(store, DELISTED, RunStep::Published, false);
                store
                    .owe(run, OwedKind::Sync, "request", &json!({"ticket": TICKET}))
                    .unwrap();
            },
            expected: || Answer::Nothing(listing(&[(DELISTED, &[])])),
        },
        Row {
            name: "a run at returned with nothing owed is not listed",
            configured: true,
            build: |store| {
                run_at(store, LISTED, RunStep::Returned, false);
                waits(store, "hub", "pack_failed");
            },
            expected: || Answer::Nothing(listing(&[(LISTED, &[])])),
        },
        Row {
            name: "a run at acting with an owed close is not listed",
            configured: true,
            build: |store| {
                let run = run_at(store, LISTED, RunStep::Acting, false);
                store
                    .owe(run, OwedKind::Close, "request", &json!({"ticket": TICKET}))
                    .unwrap();
            },
            expected: || Answer::Nothing(listing(&[(LISTED, &[])])),
        },
        Row {
            name: "a run at returned that waits for another reason is not listed",
            configured: true,
            build: |store| {
                run_at(store, LISTED, RunStep::Returned, true);
                waits(store, "hub", "conflict");
            },
            expected: || Answer::Nothing(listing(&[(LISTED, &[])])),
        },
        Row {
            name: "a pack out that fails but owes a write is not listed",
            configured: true,
            build: |store| {
                let run = run_at(store, LISTED, RunStep::Returned, true);
                waits(store, "hub", "harness_failed");
                store
                    .owe(run, OwedKind::Sync, "request", &json!({"ticket": TICKET}))
                    .unwrap();
            },
            expected: || Answer::Nothing(listing(&[(LISTED, &[])])),
        },
        Row {
            name: "a run of a listed repository that is running is not listed",
            configured: true,
            build: |store| {
                run_at(store, LISTED, RunStep::Running, false);
            },
            expected: || Answer::Nothing(listing(&[(LISTED, &[])])),
        },
        Row {
            name: "a clear run of a repository factory.toml no longer lists is not listed",
            configured: true,
            build: |store| {
                store
                    .start_run(&source(DELISTED), &ticket(), "", "", RunKind::Clear, at(1))
                    .unwrap();
            },
            expected: || Answer::Nothing(listing(&[(DELISTED, &[])])),
        },
        Row {
            name: "an ended run holds nothing to clear",
            configured: true,
            build: |store| {
                let run = run_at(store, DELISTED, RunStep::Running, false);
                store
                    .advance(
                        run,
                        RunStep::Ended,
                        at(5),
                        &StepChange {
                            ended: Some(RunEnded::Exited(0)),
                            outcome: Some(RunOutcome::NoChange),
                            ticket: vec![TicketChange::Release],
                            ..StepChange::default()
                        },
                    )
                    .unwrap();
            },
            expected: || Answer::Nothing(listing(&[(DELISTED, &[])])),
        },
        Row {
            name: "two repositories are listed by source, each with its own parts",
            configured: true,
            build: |store| {
                finished(store, LISTED, &ticket(), |run| {
                    TicketChange::Stuck(TicketStuck {
                        run,
                        reason: "max_runs".to_owned(),
                    })
                });
                run_at(store, DELISTED, RunStep::Running, false);
            },
            expected: || {
                Answer::Requested(listing(&[(DELISTED, &[(Run, 2)]), (LISTED, &[(Stuck, 1)])]))
            },
        },
        Row {
            name: "another ticket's marks are not this ticket's",
            configured: true,
            build: |store| {
                finished(store, LISTED, &OTHER_TICKET.parse().unwrap(), |run| {
                    TicketChange::Stuck(TicketStuck {
                        run,
                        reason: "max_runs".to_owned(),
                    })
                });
            },
            expected: || Answer::NotFound,
        },
        Row {
            name: "without a factory.toml every repository counts as listed",
            configured: false,
            build: |store| {
                finished(store, DELISTED, &ticket(), |run| {
                    TicketChange::Stuck(TicketStuck {
                        run,
                        reason: "max_runs".to_owned(),
                    })
                });
                run_at(store, DELISTED, RunStep::Running, false);
            },
            expected: || Answer::Requested(listing(&[(DELISTED, &[(Stuck, 1)])])),
        },
    ];
    for row in rows {
        let directory = tempfile::tempdir().unwrap();
        if row.configured {
            std::fs::write(directory.path().join("factory.toml"), CONFIGURATION).unwrap();
        }
        let store = FactoryStore::open_or_create(directory.path()).unwrap();
        (row.build)(&store);
        let expected = (row.expected)();
        let got = answer_of(directory.path(), &Probe(false));
        assert_eq!(got, expected, "{}", row.name);

        // A request is recorded exactly when the answer is ok, with the list
        // it answered, made at the time given, and not taken.
        let pending = store.pending_clears().unwrap();
        match expected {
            Answer::Requested(listed) => {
                assert_eq!(pending.len(), 1, "{}", row.name);
                assert_eq!(pending[0].ticket, ticket(), "{}", row.name);
                assert_eq!(pending[0].listed, listed, "{}", row.name);
                assert_eq!(pending[0].requested_at, at(10), "{}", row.name);
                assert_eq!(pending[0].taken_at, None, "{}", row.name);
            }
            Answer::Nothing(_) | Answer::NotFound => {
                assert!(pending.is_empty(), "{}: a request was written", row.name);
            }
        }
    }
}

/// With no store, or a directory that is not there, the ticket is not found
/// and nothing is created (K-10).
#[test]
fn a_clear_without_a_store_finds_nothing_and_creates_nothing() {
    let parent = tempfile::tempdir().unwrap();
    let absent = parent.path().join("absent");
    assert_eq!(answer_of(&absent, &Probe(false)), Answer::NotFound);
    assert!(!absent.exists());
    let empty = parent.path().join("empty");
    std::fs::create_dir(&empty).unwrap();
    assert_eq!(answer_of(&empty, &Probe(false)), Answer::NotFound);
    assert!(std::fs::read_dir(&empty).unwrap().next().is_none());
}

/// A request says whether a dispatcher runs by the store's record and its
/// process, as `factory stop` does.
#[test]
fn a_clear_says_whether_a_dispatcher_runs() {
    for (alive, started, expected) in [
        (true, true, true),
        (false, true, false),
        (true, false, false),
    ] {
        let directory = tempfile::tempdir().unwrap();
        let store = FactoryStore::open_or_create(directory.path()).unwrap();
        finished(&store, DELISTED, &ticket(), |run| {
            TicketChange::Stuck(TicketStuck {
                run,
                reason: "max_runs".to_owned(),
            })
        });
        if started {
            store.dispatcher_started(4242, at(0)).unwrap();
        }
        let requested = request_clear(directory.path(), &ticket(), at(10), &Probe(alive)).unwrap();
        assert_eq!(
            requested.dispatcher_running, expected,
            "alive {alive}, started {started}"
        );
        assert_eq!(requested.request, 1);
        assert_eq!(requested.ticket, ticket());
    }
}

/// A clear migrates the store it writes the request to (R-36), and lists from
/// a store of Cycle 06b as one that holds none of this Cycle's records.
#[test]
fn a_clear_migrates_a_cycle_06b_store() {
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(directory.path().join("factory.toml"), CONFIGURATION).unwrap();
    let stamped = "2027-01-01T00:00:00.000000000Z";
    {
        let connection = Connection::open(directory.path().join("store.sqlite3")).unwrap();
        connection
            .execute_batch(
                "CREATE TABLE IF NOT EXISTS store_migrations (name TEXT PRIMARY KEY);
                 CREATE TABLE definition_approvals (
                   source TEXT NOT NULL, path TEXT NOT NULL, digest TEXT NOT NULL,
                   content BLOB NOT NULL, approved_at TEXT NOT NULL,
                   approved_by TEXT NOT NULL CHECK (approved_by IN ('write', 'approve')),
                   removed INTEGER NOT NULL DEFAULT 0 CHECK (removed IN (0, 1)),
                   PRIMARY KEY (source, path)
                 );
                 INSERT INTO store_migrations (name) VALUES ('definition_approvals');",
            )
            .unwrap();
        connection.execute_batch(DISPATCHER_SQL).unwrap();
        connection.execute_batch(RUNS_SQL).unwrap();
        connection
            .execute(
                "INSERT INTO runs (id, source, ticket, agent, worker, began_at, began_sequence)
                 VALUES (1, ?1, ?2, 'agent', 'Ada', ?3, 1)",
                params![DELISTED, TICKET, stamped],
            )
            .unwrap();
        connection
            .execute(
                "INSERT INTO run_progress (run, kind, step, updated_at)
                 VALUES (1, 'run', 'running', ?1)",
                params![stamped],
            )
            .unwrap();
    }
    // Opened without migrating, the store has none of the Cycle's tables.
    let old = FactoryStore::open_existing(directory.path())
        .unwrap()
        .unwrap();
    assert!(old.pending_clears().unwrap().is_empty());
    drop(old);

    let requested = request_clear(directory.path(), &ticket(), at(10), &Probe(false)).unwrap();
    assert_eq!(
        requested.listing,
        listing(&[(DELISTED, &[(ClearPart::Run, 1)])])
    );
    let store = FactoryStore::open_existing(directory.path())
        .unwrap()
        .unwrap();
    let pending = store.pending_clears().unwrap();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].id, requested.request);
    assert_eq!(pending[0].listed, requested.listing);
}

/// How a request's runs' results make the request's result (K-10): the first
/// result that is not `cleared` or `nothing_to_clear`, else `cleared` when any
/// run cleared, else `nothing_to_clear`.
#[test]
fn a_requests_result_combines_its_runs() {
    let rows: [(&[&str], &str); 8] = [
        (&["cleared"], "cleared"),
        (&["nothing_to_clear"], "nothing_to_clear"),
        (&["nothing_to_clear", "cleared"], "cleared"),
        (&["cleared", "nothing_to_clear"], "cleared"),
        (&["cleared", "park_unresolved"], "park_unresolved"),
        (
            &["park_unresolved", "cleared", "conflict"],
            "park_unresolved",
        ),
        (
            &["nothing_to_clear", "ticket_closed", "park_unresolved"],
            "ticket_closed",
        ),
        (&[], "nothing_to_clear"),
    ];
    for (results, expected) in rows {
        assert_eq!(
            super::run::clear::combine(results),
            expected,
            "the results {results:?}"
        );
    }
}

/// Whether a park's worktree is ready to clear (R-25): on the ticket's
/// branch, no merge in progress, no conflict, no change other than ignored
/// files, the branch holding the kept tip when there is one.
#[cfg(unix)]
#[test]
fn park_ready_judges_the_worktree() {
    use git2::{Repository, Signature, Time};

    let directory = tempfile::tempdir().unwrap();
    let main = directory.path().join("main");
    let git = Repository::init(&main).unwrap();
    git.set_head("refs/heads/main").unwrap();
    let signature = Signature::new("A", "a@example.invalid", &Time::new(1_800_000_000, 0)).unwrap();
    let commit = |parents: &[&git2::Commit<'_>], name: &str, reference: Option<&str>| {
        std::fs::write(main.join(name), name).ok();
        let mut index = git.index().unwrap();
        index.add_path(Path::new(name)).ok();
        let tree = git.find_tree(index.write_tree().unwrap()).unwrap();
        git.commit(reference, &signature, &signature, name, &tree, parents)
            .unwrap()
    };
    let first = commit(&[], "first", Some("refs/heads/main"));
    let first = git.find_commit(first).unwrap();
    let branch = "refs/heads/manyhands/ticket/01ARZ3NDEKTSV4RRFFQ69G5FD0";
    git.reference(branch, first.id(), true, "fixture").unwrap();
    let ticket: ItemId = "01ARZ3NDEKTSV4RRFFQ69G5FD0".parse().unwrap();
    let path = main.join(".manyhands/worktrees").join(ticket.to_string());
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let reference = git.find_reference(branch).unwrap();
    let mut options = git2::WorktreeAddOptions::new();
    options.reference(Some(&reference));
    git.worktree("ticket", &path, Some(&options)).unwrap();
    let worktree = Repository::open(&path).unwrap();
    std::fs::write(main.join(".git/info/exclude"), "scratch.txt\n").unwrap();

    // The kept tip is a commit the branch gets on top of the first.
    let kept = {
        let parent = worktree.head().unwrap().peel_to_commit().unwrap();
        std::fs::write(path.join("kept"), "kept").unwrap();
        let mut index = worktree.index().unwrap();
        index.add_path(Path::new("kept")).unwrap();
        index.write().unwrap();
        let tree = worktree.find_tree(index.write_tree().unwrap()).unwrap();
        worktree
            .commit(
                Some("HEAD"),
                &signature,
                &signature,
                "kept",
                &tree,
                &[&parent],
            )
            .unwrap()
    };
    let other = {
        // A commit the branch does not hold.
        let tree = first.tree().unwrap();
        git.commit(None, &signature, &signature, "other", &tree, &[&first])
            .unwrap()
    };
    let ready = |kept: Option<git2::Oid>| super::run::clear::park_ready(&path, &ticket, kept);

    assert!(
        ready(Some(kept)),
        "a clean worktree on the branch holding the kept tip"
    );
    assert!(ready(None), "no kept tip: the worktree alone");
    assert!(!ready(Some(other)), "the branch lacks the kept tip");
    std::fs::write(path.join("scratch.txt"), "ignored").unwrap();
    assert!(ready(Some(kept)), "an ignored file does not block");
    std::fs::write(path.join("notes.txt"), "untracked").unwrap();
    assert!(!ready(Some(kept)), "an untracked file blocks (R-25)");
    std::fs::remove_file(path.join("notes.txt")).unwrap();
    std::fs::write(path.join("kept"), "changed").unwrap();
    assert!(!ready(Some(kept)), "an uncommitted change blocks");
    std::fs::write(path.join("kept"), "kept").unwrap();
    assert!(ready(Some(kept)), "and clean again");
    std::fs::write(worktree.path().join("MERGE_HEAD"), format!("{other}\n")).unwrap();
    assert!(!ready(Some(kept)), "a merge in progress blocks");
    std::fs::remove_file(worktree.path().join("MERGE_HEAD")).unwrap();
    worktree.set_head_detached(kept).unwrap();
    assert!(!ready(Some(kept)), "a worktree off the branch is not ready");
    worktree.set_head(branch).unwrap();
    assert!(ready(Some(kept)), "back on the branch");
    assert!(
        !super::run::clear::park_ready(&path.join("missing"), &ticket, None),
        "a worktree that does not open is not ready"
    );
}

/// The dispatcher's clear (K-10, decision 7, Part H; Cycle 06c Task 10): each
/// row builds a world, records a request, drives the dispatcher and checks
/// what the clear run did. The ticks that clear run with a configuration whose
/// agents have no workers, so that no worker takes the ticket again in the
/// tick that clears it (ruling 10-1).
#[cfg(unix)]
#[test]
fn clearing() {
    super::run_tests::table(&clearing_rows::ROWS);
}

/// Cycle 06c, Task 12 (K-15): the event `cleared` names the repository the
/// clear run worked in and the parts it cleared, in K-10's order.
#[cfg(unix)]
#[test]
fn cleared_names_its_repository_and_the_parts_it_cleared() {
    super::run_tests::table(&clearing_rows::NAMED);
}

#[cfg(unix)]
mod clearing_rows {
    use std::cell::Cell;
    use std::fs;
    use std::path::Path;
    use std::rc::Rc;

    use git2::{IndexEntry, IndexTime, Oid, Repository, Signature, Time};
    use rusqlite::params;
    use serde_json::{Value, json};
    use time::OffsetDateTime;

    use super::super::records::{RunAction, stamp};
    use super::super::run::calls::{self, Call};
    use super::super::run::{self, crash::Point, crash::Where};
    use super::super::run_tests::{
        HostKind, MadeHandle, Opts, PERSON_BODY, Row, RunWorld, Script, WORKER_BODY, WireHandle,
        assigned, branch_ref, comments, commits_as, drive, edits_the_body, events_of, once,
        open_store, reaches, seeded, ticket_file,
    };
    use super::super::table_tests::Checks;
    use super::super::{
        ClearListing, ClearPart, Dispatcher, FactoryConfig, FactoryIdentity, HarnessEnd, OwedKind,
        RunEnded, RunKind, RunOutcome, RunProgress, RunStep, StepChange, TickResult, TicketChange,
        TicketFlag, TicketPark, TicketStuck,
    };
    use super::{Probe, listing, request_clear};
    use crate::canonical::ItemId;
    use crate::results::ResultCode;

    const ALPHA: &str = "alpha";
    const RESOLVED: &str = "Words resolved by the operator.\n";

    pub(super) const NAMED: [(&str, Row); 1] = [(
        "a flag and a stuck mark cleared by one run: the event names the repository and both parts",
        the_event_names_what_it_cleared,
    )];

    fn the_event_names_what_it_cleared(checks: &mut Checks) {
        let (rw, ticket, flagged) = a_flag();
        let stuck_run = ended_with(&rw, &ticket, stuck);
        let request = ask_listing(
            &rw,
            &ticket,
            &[(ClearPart::Flag, flagged), (ClearPart::Stuck, stuck_run)],
            now(),
        );
        let ticks = tick(&rw, clearing_opts(&rw), 2);
        let said: Vec<Value> = events_named(&ticks, "cleared")
            .into_iter()
            .filter(|event| event["request"] == request)
            .collect();
        checks.equal(
            "one event, with its repository, the parts cleared in order and the result",
            said.iter()
                .map(|event| {
                    (
                        event["repository"].clone(),
                        event["cleared"].clone(),
                        event["result"].clone(),
                    )
                })
                .collect::<Vec<_>>(),
            vec![(json!(ALPHA), json!(["flag", "stuck"]), json!("cleared"))],
        );
    }

    pub(super) const ROWS: [(&str, Row); 37] = [
        (
            "a flagged ticket: its refs deleted, its flag removed, flag: and run: forgotten for both recipients, a clear run with no worker, the request cleared, the event cleared, and the ticket taken again later",
            a_flagged_ticket,
        ),
        (
            "a flagged ticket that has another run, in a listed repository, that the request did not list: the request waits untaken until that run ends",
            an_unlisted_run_of_the_ticket,
        ),
        (
            "a flagged ticket whose flagged run waits at letting_go on a busy publication: the request waits untaken until that run ends, then clears",
            a_flagged_run_that_waits,
        ),
        (
            "a request made long before the dispatcher started is taken at its first tick",
            a_request_made_before_the_dispatcher,
        ),
        (
            "two requests listing the same parts: one clear run, both finished with its result",
            two_requests_for_the_same_parts,
        ),
        (
            "two requests listing different parts: the second is taken after the first",
            two_requests_for_different_parts,
        ),
        (
            "a stuck ticket: the mark removed, runs counted from its latest run, the ticket taken again",
            a_stuck_ticket,
        ),
        (
            "a clear run while its ticket's last worker runs another ticket: the worker is not held and its run goes on",
            a_worker_on_another_ticket,
        ),
        (
            "a conflict park whose worktree holds the operator's committed merge of the kept tip: resolution recorded, branch published, record removed and published (the clear's own writes, in order), refs deleted, park removed, ticket taken again; an ignored file does not block",
            a_resolved_park,
        ),
        (
            "a conflict park with a merge in progress: park_unresolved, one clear: notice, still parked, nothing published, park: still told",
            a_park_with_a_merge_in_progress,
        ),
        (
            "a conflict park with a conflict in the index: park_unresolved, one clear: notice, still parked, nothing published",
            a_park_with_a_conflict,
        ),
        (
            "a conflict park with an uncommitted change: park_unresolved, one clear: notice, still parked, nothing published",
            a_park_with_an_uncommitted_change,
        ),
        (
            "a conflict park whose committed branch lacks the kept tip: park_unresolved, still parked, nothing published",
            a_park_whose_branch_lacks_the_kept_tip,
        ),
        (
            "a conflict park made before a run, with no kept tip and a clean worktree holding the operator's merge: cleared by its worktree alone",
            a_resolved_park_before_a_run,
        ),
        (
            "a conflict park made before a run whose worktree has an uncommitted change: park_unresolved",
            an_unready_park_before_a_run,
        ),
        (
            "a resolution that conflicts with a branch published since: conflict, still parked, one clear: notice, nothing published",
            a_resolution_that_conflicts,
        ),
        (
            "a clear whose publication meets a conflict, then a later request after the worktree was spoiled: the resolution of the first is not trusted, park_unresolved, nothing published",
            a_later_request_after_a_conflict_at_publication,
        ),
        (
            "a park for ticket_closed: refs deleted, park removed, nothing published, the worktree not looked at",
            a_closed_park,
        ),
        (
            "a park for remote_branch_deleted: refs deleted, park removed, nothing published",
            a_deleted_park,
        ),
        (
            "the resolution's publication answers busy: the clear run waits at clearing with the write owed, silently, and the next tick sends it again and finishes",
            a_busy_publication,
        ),
        (
            "the resolution's publication answers ticket_closed: the park takes that reason (K-12), its refs kept, result ticket_closed, one clear: notice",
            a_publication_that_finds_the_ticket_closed,
        ),
        (
            "a restart after the resolution's publication goes on from the record's removal: the worktree is not judged again",
            a_restart_after_the_publication,
        ),
        (
            "a run waiting at returned with its pack_out owed and failing: ended failed:cleared with outcome no_change, hold released, its refs deleted, its record removed and published",
            a_run_waiting_at_returned,
        ),
        (
            "a later request that lists a run an earlier clear ended, after the ticket was taken again: nothing_to_clear, the new holder's record stays published",
            a_later_request_leaves_a_new_holders_record,
        ),
        (
            "a store error reading the listed run: the part waits, the run is not ended and the request not finished, and the dispatcher stops for the store",
            a_store_error_reading_the_listed_run,
        ),
        (
            "a store error reading the earlier request that would cover a later one: the dispatcher stops and the later request is not taken",
            a_store_error_reading_the_covering_request,
        ),
        (
            "a store error reading where a delisted repository's clone is: the part waits, the flag is not cleared and its refs are kept",
            a_store_error_finding_a_delisted_clone,
        ),
        (
            "a worktree that holds the kept tip while the clone's branch does not: park_unresolved, nothing published, the refs kept",
            a_worktree_that_is_not_the_clones_branch,
        ),
        (
            "a waiting run whose record removal waits on busy: it is ended first and does not move on when its pack_out would now succeed",
            a_waiting_run_whose_removal_waits,
        ),
        (
            "a listed waiting run whose pack_out succeeded before the take: nothing_to_clear, the run goes on",
            a_waiting_run_that_moved_on,
        ),
        (
            "a run of a repository no longer listed, left at running: ended failed:cleared with no_change, refs deleted, hold released, the worker free, nothing sent",
            a_delisted_run,
        ),
        (
            "a delisted run that owes a write while its ticket's flag is cleared: the request does not wait for it, the run stays",
            a_delisted_run_that_owes_a_write,
        ),
        (
            "a flag, a park and a stuck mark of a repository no longer listed: removed in the store only, refs deleted, nothing sent",
            delisted_marks,
        ),
        (
            "a request whose listed flag was cleared meanwhile and a new flag set: nothing_to_clear, the new flag and both runs' refs stay",
            a_flag_replaced_meanwhile,
        ),
        (
            "a request listing a flag and a park whose worktree is not ready: park_unresolved, the flag cleared and flag: forgotten, park: and run: still told",
            a_flag_and_an_unready_park,
        ),
        (
            "a request across a listed and a delisted repository (registered under another name): one clear run each, both cleared, one cleared event per run, the registered clone's refs deleted",
            a_request_across_two_repositories,
        ),
        (
            "a request whose listing holds a repository with no parts: the clear goes through the parts",
            a_listing_with_an_empty_repository,
        ),
    ];

    // -- fixtures ---------------------------------------------------------

    fn now() -> OffsetDateTime {
        OffsetDateTime::now_utc()
    }

    /// A harness that changes nothing and fails.
    fn fails() -> Script {
        Box::new(|_, _| HarnessEnd::Failed)
    }

    /// The world's configuration with no worker in any agent: nothing becomes
    /// delisted, and no worker takes a ticket in the tick that clears it.
    fn no_workers(rw: &RunWorld) -> FactoryConfig {
        let mut config = rw.world.config.clone();
        for agent in &mut config.agents {
            agent.workers.clear();
        }
        config
    }

    /// The options of the ticks that clear.
    fn clearing_with(rw: &RunWorld, wire: &WireHandle) -> Opts {
        Opts::new().config(no_workers(rw)).wire(wire)
    }

    fn clearing_opts(rw: &RunWorld) -> Opts {
        Opts::new().config(no_workers(rw))
    }

    fn tick(rw: &RunWorld, opts: Opts, count: usize) -> Vec<TickResult> {
        drive(rw, opts, |dispatcher| {
            (0..count).map(|_| dispatcher.tick()).collect()
        })
    }

    /// Ticks until `done` holds, at most `limit` times; a fixture that does not
    /// get there panics.
    fn until(
        dispatcher: &mut Dispatcher<'_>,
        ticks: &mut Vec<TickResult>,
        limit: usize,
        what: &str,
        describe: impl Fn() -> String,
        done: impl Fn() -> bool,
    ) {
        for _ in 0..limit {
            if done() {
                return;
            }
            ticks.push(dispatcher.tick());
        }
        assert!(done(), "the fixture did not reach: {what}: {}", describe());
    }

    /// The request the verb records for `ticket`.
    fn ask(rw: &RunWorld, ticket: &ItemId) -> i64 {
        request_clear(&rw.world.directory, ticket, now(), &Probe(false))
            .expect("the fixture's request is recorded")
            .request
    }

    /// A request with this listing, made at `when`, as the verb would have
    /// recorded it.
    fn ask_listing(
        rw: &RunWorld,
        ticket: &ItemId,
        parts: &[(ClearPart, i64)],
        when: OffsetDateTime,
    ) -> i64 {
        let source = rw.source();
        rw.world
            .store
            .request_clear(ticket, &listing(&[(source.as_str(), parts)]), when)
            .unwrap()
    }

    /// `(taken, result)` of request `id`.
    fn request_row(rw: &RunWorld, id: i64) -> (bool, Option<String>) {
        rw.world
            .store
            .connection
            .query_row(
                "SELECT taken_at IS NOT NULL, result FROM clear_requests WHERE id = ?1",
                params![id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap()
    }

    fn clear_runs(rw: &RunWorld) -> Vec<RunProgress> {
        rw.runs()
            .into_iter()
            .filter(|run| run.kind == RunKind::Clear)
            .collect()
    }

    /// The events of `ticks` named `name`, as JSON.
    fn events_named(ticks: &[TickResult], name: &str) -> Vec<Value> {
        events_of(ticks)
            .iter()
            .map(|event| serde_json::from_str::<Value>(&event.to_json()).unwrap())
            .filter(|event| event["event"] == name)
            .collect()
    }

    /// How many times `subject` was told in `ticks` (one notice event each).
    fn notices_told(ticks: &[TickResult], subject: &str) -> usize {
        events_named(ticks, "notice")
            .iter()
            .filter(|event| event["subject"] == subject)
            .count()
    }

    fn clear_subject(ticket: &ItemId, request: i64) -> String {
        format!("clear:{ALPHA}:{ticket}:{request}")
    }

    /// The request is taken and finished with `result`, and the event
    /// `cleared` says so once.
    fn finished_with(
        checks: &mut Checks,
        rw: &RunWorld,
        ticks: &[TickResult],
        ticket: &ItemId,
        request: i64,
        result: &str,
    ) {
        checks.equal(
            "the request is taken and finished with the result",
            request_row(rw, request),
            (true, Some(result.to_owned())),
        );
        let said: Vec<Value> = events_named(ticks, "cleared")
            .into_iter()
            .filter(|event| event["request"] == request)
            .collect();
        checks.equal(
            "the event cleared says so, once",
            said.iter()
                .map(|event| (event["ticket"].clone(), event["result"].clone()))
                .collect::<Vec<_>>(),
            vec![(json!(ticket.to_string()), json!(result))],
        );
    }

    fn syncs_owed(run: &RunProgress) -> Vec<&super::super::OwedWrite> {
        run.owed
            .iter()
            .filter(|owed| owed.kind == OwedKind::Sync)
            .collect()
    }

    /// The clear run of `request`, ended with outcome `cleared`, with no worker
    /// and no agent and no write owed; none when there is not one.
    fn the_clear_run(checks: &mut Checks, rw: &RunWorld, request: i64) -> Option<RunProgress> {
        let runs: Vec<RunProgress> = clear_runs(rw)
            .into_iter()
            .filter(|run| {
                matches!(&run.action, Some(RunAction::Clear { request: asked, .. }) if *asked == request)
            })
            .collect();
        checks.equal("one clear run serves the request", runs.len(), 1);
        let run = runs.into_iter().next()?;
        checks.equal(
            "it has no worker and no agent and ended with outcome cleared",
            (run.worker.clone(), run.agent.clone(), run.step, run.outcome),
            (
                String::new(),
                String::new(),
                RunStep::Ended,
                Some(RunOutcome::Cleared),
            ),
        );
        checks.equal(
            "no write of it is owed",
            run.owed
                .iter()
                .filter(|owed| owed.paid_at.is_none())
                .count(),
            0,
        );
        Some(run)
    }

    /// A ticket held by Ada's run that ended, with `changes` made to the ticket
    /// in its end; the run's number.
    fn ended_with(
        rw: &RunWorld,
        ticket: &ItemId,
        changes: impl FnOnce(i64) -> TicketChange,
    ) -> i64 {
        let run = rw.seed_run("Ada", ticket);
        rw.world
            .store
            .advance(
                run,
                RunStep::Ended,
                now(),
                &StepChange {
                    ended: Some(RunEnded::Exited(0)),
                    outcome: Some(RunOutcome::Parked),
                    ticket: vec![changes(run), TicketChange::Release],
                    ..StepChange::default()
                },
            )
            .unwrap();
        run
    }

    fn flag(run: i64) -> TicketChange {
        TicketChange::Flag(TicketFlag {
            run,
            rule: "1".to_owned(),
            reason: "author_not_worker".to_owned(),
            subject: None,
        })
    }

    fn park(run: i64, reason: &str) -> TicketChange {
        TicketChange::Park(TicketPark {
            run,
            reason: reason.to_owned(),
            path: None,
        })
    }

    fn stuck(run: i64) -> TicketChange {
        TicketChange::Stuck(TicketStuck {
            run,
            reason: "max_runs".to_owned(),
        })
    }

    /// A ticket on its own published branch, flagged by a run that ended, with
    /// a ref of the run kept.
    fn a_flag() -> (RunWorld, ItemId, i64) {
        let rw = RunWorld::new(&["Ada"]);
        let ticket = rw.ticket(0);
        rw.with_published_branch(&ticket);
        let run = ended_with(&rw, &ticket, flag);
        keep_refs(&rw, &ticket, run);
        (rw, ticket, run)
    }

    /// A ref of `run`'s returned work, as indexing it leaves one.
    fn keep_refs(rw: &RunWorld, ticket: &ItemId, run: i64) {
        let git = rw.world.git(ALPHA);
        let tip = git.head().unwrap().peel_to_commit().unwrap().id();
        git.reference(
            &format!("refs/manyhands-factory/runs/{run}/{}", branch_ref(ticket)),
            tip,
            true,
            "fixture",
        )
        .unwrap();
    }

    /// `subject` is told to the operator and to a person.
    fn told_both(rw: &RunWorld, subject: &str) {
        let at = stamp(now()).unwrap();
        for recipient in ["operator", "person:Grace Hopper <grace@example.com>"] {
            rw.world
                .store
                .connection
                .execute(
                    "INSERT OR REPLACE INTO notices_told (subject, recipient, reason, told_at)
                     VALUES (?1, ?2, 'fixture', ?3)",
                    params![subject, recipient, at],
                )
                .unwrap();
        }
    }

    /// The tellings among `subjects`, with their recipients.
    fn told_among(rw: &RunWorld, subjects: &[String]) -> Vec<(String, String)> {
        rw.world
            .store
            .told_with_recipients()
            .unwrap()
            .into_iter()
            .filter(|(subject, _, _)| subjects.contains(subject))
            .map(|(subject, recipient, _)| (subject, recipient))
            .collect()
    }

    fn flag_run_of(rw: &RunWorld, ticket: &ItemId) -> Option<i64> {
        rw.flagged(ticket).and_then(|flag| flag["run"].as_i64())
    }

    fn stuck_of(rw: &RunWorld, ticket: &ItemId) -> Option<Value> {
        rw.world
            .store
            .ticket_state(&rw.source(), ticket)
            .unwrap()
            .and_then(|state| state.stuck)
            .map(|text| serde_json::from_str(&text).unwrap())
    }

    /// Ordinary runs after run `after`.
    fn runs_after(rw: &RunWorld, after: i64) -> usize {
        rw.runs()
            .iter()
            .filter(|run| run.kind == RunKind::Run && run.run > after)
            .count()
    }

    // -- the operator's side of a park --------------------------------------

    /// A conflict park made after a run: the worker's edit of the ticket's body
    /// conflicts with a person's, who pushed while it ran.
    struct Parked {
        rw: RunWorld,
        ticket: ItemId,
        run: i64,
        /// The person's tip on the published branch.
        theirs: Oid,
        /// The branch tip the run returned, kept at its refs.
        kept: Oid,
        wire: WireHandle,
    }

    fn a_conflict_park() -> Parked {
        let (rw, ticket, run, _) = assigned(false);
        let wire = WireHandle::default();
        let theirs = Rc::new(Cell::new(None));
        let opts = {
            let (person, theirs, ticket) = (rw.person(), theirs.clone(), ticket.clone());
            Opts::new()
                .harness(once(edits_the_body(&ticket, WORKER_BODY)))
                .wire(&wire)
                .at_the_end(move || {
                    theirs.set(Some(person.pushes_ticket(
                        &ticket,
                        "build",
                        PERSON_BODY,
                        true,
                    )));
                })
        };
        tick(&rw, opts, 2);
        assert_eq!(
            rw.parked(&ticket).map(|park| park["reason"].clone()),
            Some(json!("conflict")),
            "the fixture's park"
        );
        let kept = *rw
            .run(run)
            .pass
            .expect("the park keeps the run's pass")
            .refs
            .get(&branch_ref(&ticket))
            .expect("the pass holds the ticket's branch");
        assert_eq!(wire.syncs().len(), 0, "the park published nothing");
        Parked {
            theirs: theirs.get().unwrap(),
            rw,
            ticket,
            run,
            kept,
            wire,
        }
    }

    fn worktree(rw: &RunWorld, ticket: &ItemId) -> Repository {
        Repository::open(
            rw.world
                .clone_path(ALPHA)
                .join(".manyhands/worktrees")
                .join(ticket.to_string()),
        )
        .unwrap()
    }

    fn operator() -> Signature<'static> {
        Signature::new(
            "Operator",
            "operator@example.invalid",
            &Time::new(1_800_000_000, 0),
        )
        .unwrap()
    }

    /// The operator commits `text` as the ticket's file in the worktree, with
    /// the branch's tip and each of `others` as parents.
    fn operator_commits(rw: &RunWorld, ticket: &ItemId, others: &[Oid], text: &str) -> Oid {
        let repository = worktree(rw, ticket);
        let file = ticket_file(ticket);
        fs::write(repository.workdir().unwrap().join(&file), text).unwrap();
        let mut index = repository.index().unwrap();
        index.add_path(Path::new(&file)).unwrap();
        index.write().unwrap();
        let tree = repository.find_tree(index.write_tree().unwrap()).unwrap();
        let head = repository.head().unwrap().peel_to_commit().unwrap();
        let others: Vec<git2::Commit<'_>> = others
            .iter()
            .filter(|other| **other != head.id())
            .map(|other| repository.find_commit(*other).unwrap())
            .collect();
        let mut parents = vec![&head];
        parents.extend(others.iter());
        let signature = operator();
        repository
            .commit(
                Some("HEAD"),
                &signature,
                &signature,
                "Resolve",
                &tree,
                &parents,
            )
            .unwrap()
    }

    impl Parked {
        /// The operator resolves the conflict in the worktree: a commit that
        /// merges the kept tip and the person's, with its own words.
        fn resolved(&self) -> Oid {
            let text = self
                .rw
                .published_file(&self.ticket)
                .expect("the person's file")
                .replace(PERSON_BODY, RESOLVED);
            assert!(text.contains(RESOLVED), "the person's body is in the file");
            operator_commits(&self.rw, &self.ticket, &[self.kept, self.theirs], &text)
        }

        /// The options of the ticks that clear: no worker takes anything.
        fn opts(&self) -> Opts {
            clearing_with(&self.rw, &self.wire)
        }

        fn park_subject(&self) -> String {
            format!("park:{ALPHA}:{}:{}", self.ticket, self.run)
        }

        fn run_subject(&self) -> String {
            format!("run:{ALPHA}:{}", self.ticket)
        }

        fn spoil(&self) {
            fs::write(
                worktree(&self.rw, &self.ticket)
                    .workdir()
                    .unwrap()
                    .join("notes.txt"),
                "scratch",
            )
            .unwrap();
        }
    }

    /// What every row of a park that stays holds: not cleared, nothing
    /// published (the clear run owes no synchronization), its refs kept,
    /// `park:` still told, and one `clear:` notice with `result`.
    fn park_stays(
        checks: &mut Checks,
        p: &Parked,
        ticks: &[TickResult],
        request: i64,
        result: &str,
    ) {
        finished_with(checks, &p.rw, ticks, &p.ticket, request, result);
        let clear = the_clear_run(checks, &p.rw, request);
        checks.equal(
            "still parked by the same run, for the same reason",
            p.rw.parked(&p.ticket)
                .map(|park| (park["run"].clone(), park["reason"].clone())),
            Some((json!(p.run), json!("conflict"))),
        );
        checks.equal(
            "the clear run owes and sent no synchronization",
            clear.map(|clear| syncs_owed(&clear).len()),
            Some(0),
        );
        checks.equal(
            "the run's refs are kept",
            p.rw.run_refs(p.run).is_empty(),
            false,
        );
        let subject = clear_subject(&p.ticket, request);
        checks.equal(
            "the operator is told once under clear:, with the result",
            (
                p.rw.world.store.told(&subject).unwrap(),
                notices_told(ticks, &subject),
            ),
            (Some(result.to_owned()), 1),
        );
        checks.equal(
            "the park's subject is still told",
            told_among(&p.rw, &[p.park_subject()]).is_empty(),
            false,
        );
    }

    /// The park is cleared as the resolved row says.
    fn park_cleared(checks: &mut Checks, p: &Parked, ticks: &[TickResult], request: i64) {
        finished_with(checks, &p.rw, ticks, &p.ticket, request, "cleared");
        the_clear_run(checks, &p.rw, request);
        checks.equal("the park is removed", p.rw.parked(&p.ticket), None);
        checks.equal(
            "the run's refs are deleted",
            p.rw.run_refs(p.run),
            Vec::<String>::new(),
        );
        checks.equal(
            "park: and run: are forgotten for both recipients",
            told_among(&p.rw, &[p.park_subject(), p.run_subject()]),
            Vec::new(),
        );
        checks.equal(
            "no clear: notice: the result was cleared",
            notices_told(ticks, &clear_subject(&p.ticket, request)),
            0,
        );
    }

    // -- rows: taking and waiting -------------------------------------------

    fn a_flagged_ticket(checks: &mut Checks) {
        let (rw, ticket, run) = a_flag();
        let subjects = [
            format!("flag:{ALPHA}:{ticket}:{run}"),
            format!("run:{ALPHA}:{ticket}"),
        ];
        for subject in &subjects {
            told_both(&rw, subject);
        }
        let request = ask(&rw, &ticket);
        let ticks = tick(&rw, clearing_opts(&rw), 2);
        finished_with(checks, &rw, &ticks, &ticket, request, "cleared");
        let clear = the_clear_run(checks, &rw, request);
        checks.equal("the flag is removed", rw.flagged(&ticket), None);
        checks.equal(
            "the run's refs are deleted",
            rw.run_refs(run),
            Vec::<String>::new(),
        );
        checks.equal(
            "flag: and run: are forgotten for both recipients",
            told_among(&rw, &subjects),
            Vec::new(),
        );
        // A worker takes the ticket again.
        tick(&rw, Opts::new(), 3);
        checks.that(
            "a worker takes the ticket again later",
            clear.is_some_and(|clear| runs_after(&rw, clear.run) > 0),
        );
    }

    fn an_unlisted_run_of_the_ticket(checks: &mut Checks) {
        let (rw, ticket, flagged) = a_flag();
        // A run of the ticket in a listed repository that waits for ever: its
        // write is owed and the publication answers busy.
        let waiting = rw.seed_run("Ada", &ticket);
        rw.world
            .store
            .owe(
                waiting,
                OwedKind::Sync,
                &crate::repository::RequestId::new().to_string(),
                &json!({ "ticket": ticket.to_string() }),
            )
            .unwrap();
        let wire = WireHandle::default();
        for nth in 1..=12 {
            wire.answer_sync(nth, ResultCode::Busy);
        }
        let request = ask_listing(&rw, &ticket, &[(ClearPart::Flag, flagged)], now());
        let (while_it_runs, ticks) = drive(&rw, clearing_with(&rw, &wire), |dispatcher| {
            let mut ticks: Vec<TickResult> = (0..3).map(|_| dispatcher.tick()).collect();
            let while_it_runs = (
                request_row(&rw, request),
                rw.flagged(&ticket).is_some(),
                clear_runs(&rw).len(),
            );
            // The run ends.
            rw.world
                .store
                .advance(
                    waiting,
                    RunStep::Ended,
                    now(),
                    &StepChange {
                        ended: Some(RunEnded::Exited(0)),
                        outcome: Some(RunOutcome::NoChange),
                        ticket: vec![TicketChange::Release],
                        ..StepChange::default()
                    },
                )
                .unwrap();
            ticks.extend((0..3).map(|_| dispatcher.tick()));
            (while_it_runs, ticks)
        });
        checks.equal(
            "while the other run goes on: the request untaken, the flag kept, no clear run",
            while_it_runs,
            ((false, None), true, 0),
        );
        finished_with(checks, &rw, &ticks, &ticket, request, "cleared");
        checks.equal("then the flag is removed", rw.flagged(&ticket), None);
    }

    fn a_flagged_run_that_waits(checks: &mut Checks) {
        let (rw, ticket, run, _) = assigned(false);
        let wire = WireHandle::default();
        for nth in 1..=3 {
            wire.answer_sync(nth, ResultCode::Busy);
        }
        let opts = Opts::new()
            .harness(once(commits_as(FactoryIdentity::worker("Mallory"))))
            .wire(&wire);
        let (request, waiting) = drive(&rw, opts, |dispatcher| {
            let mut ticks = Vec::new();
            until(
                dispatcher,
                &mut ticks,
                6,
                "a flag and a run waiting at letting_go",
                || format!("{:?} {:?}", rw.run(run).step, rw.flagged(&ticket)),
                || rw.flagged(&ticket).is_some() && rw.run(run).step == RunStep::LettingGo,
            );
            let request = ask(&rw, &ticket);
            let mut waiting = Vec::new();
            for _ in 0..2 {
                ticks.push(dispatcher.tick());
                waiting.push((
                    request_row(&rw, request).0,
                    rw.flagged(&ticket).is_some(),
                    clear_runs(&rw).len(),
                    rw.run(run).step,
                ));
            }
            // Not a fixture: the dispatcher takes the request when the run ends.
            for _ in 0..8 {
                if request_row(&rw, request).0 {
                    break;
                }
                ticks.push(dispatcher.tick());
            }
            ticks.push(dispatcher.tick());
            ticks.push(dispatcher.tick());
            (request, (waiting, ticks))
        });
        checks.equal(
            "while the flagged run waits: untaken, flag kept, no clear run, the run at letting_go",
            waiting.0,
            vec![(false, true, 0, RunStep::LettingGo); 2],
        );
        finished_with(checks, &rw, &waiting.1, &ticket, request, "cleared");
        checks.equal("the flag is gone", rw.flagged(&ticket), None);
        checks.equal(
            "the flagged run ended before the clear run began",
            (
                rw.run(run).step,
                clear_runs(&rw)
                    .first()
                    .map(|clear| rw.run(run).updated_at <= clear.began_at),
            ),
            (RunStep::Ended, Some(true)),
        );
    }

    fn a_request_made_before_the_dispatcher(checks: &mut Checks) {
        let (rw, ticket, run) = a_flag();
        let long_ago = OffsetDateTime::from_unix_timestamp(1_000_000_000).unwrap();
        let request = ask_listing(&rw, &ticket, &[(ClearPart::Flag, run)], long_ago);
        let ticks = tick(&rw, clearing_opts(&rw), 1);
        finished_with(checks, &rw, &ticks, &ticket, request, "cleared");
        checks.equal(
            "the flag is removed in that tick",
            rw.flagged(&ticket),
            None,
        );
    }

    fn two_requests_for_the_same_parts(checks: &mut Checks) {
        let (rw, ticket, run) = a_flag();
        let parts = [(ClearPart::Flag, run)];
        let first = ask_listing(&rw, &ticket, &parts, now());
        let second = ask_listing(&rw, &ticket, &parts, now());
        let ticks = tick(&rw, clearing_opts(&rw), 3);
        checks.equal("one clear run", clear_runs(&rw).len(), 1);
        finished_with(checks, &rw, &ticks, &ticket, first, "cleared");
        finished_with(checks, &rw, &ticks, &ticket, second, "cleared");
        checks.equal("the flag is removed", rw.flagged(&ticket), None);
    }

    fn two_requests_for_different_parts(checks: &mut Checks) {
        let (rw, ticket, run) = a_flag();
        let counted = ended_with(&rw, &ticket, stuck);
        let first = ask_listing(&rw, &ticket, &[(ClearPart::Flag, run)], now());
        let second = ask_listing(&rw, &ticket, &[(ClearPart::Stuck, counted)], now());
        let mut ticks = tick(&rw, clearing_opts(&rw), 1);
        checks.equal(
            "after one tick the first is finished and the second waits untaken",
            (request_row(&rw, first), request_row(&rw, second)),
            ((true, Some("cleared".to_owned())), (false, None)),
        );
        ticks.extend(tick(&rw, clearing_opts(&rw), 2));
        finished_with(checks, &rw, &ticks, &ticket, first, "cleared");
        finished_with(checks, &rw, &ticks, &ticket, second, "cleared");
        checks.equal(
            "two clear runs, the second after the first",
            clear_runs(&rw)
                .windows(2)
                .all(|pair| pair[0].run < pair[1].run)
                && clear_runs(&rw).len() == 2,
            true,
        );
        checks.equal(
            "the flag and the stuck mark are both gone",
            (rw.flagged(&ticket), stuck_of(&rw, &ticket)),
            (None, None),
        );
    }

    fn a_stuck_ticket(checks: &mut Checks) {
        let rw = RunWorld::new(&["Ada"]);
        let ticket = rw.ticket(0);
        rw.with_published_branch(&ticket);
        let mut last = 0;
        for _ in 0..3 {
            last = ended_with(&rw, &ticket, stuck);
            rw.world
                .store
                .advance(
                    last,
                    RunStep::Ended,
                    now(),
                    &StepChange {
                        outcome: Some(RunOutcome::NoChange),
                        reached_host: Some(true),
                        ..StepChange::default()
                    },
                )
                .unwrap();
        }
        assert_eq!(
            rw.world.store.counts(&rw.source(), &ticket).unwrap().runs,
            3,
            "three counted runs (fixture)"
        );
        let request = ask_listing(&rw, &ticket, &[(ClearPart::Stuck, last)], now());
        let subject = format!("stuck:{ALPHA}:{ticket}:{last}");
        told_both(&rw, &subject);
        let ticks = tick(&rw, clearing_opts(&rw), 2);
        let counts = rw.world.store.counts(&rw.source(), &ticket).unwrap();
        checks.equal("the mark is removed", stuck_of(&rw, &ticket), None);
        checks.equal(
            "runs are counted from the ticket's latest run: none counted yet",
            (counts.runs, counts.counted_after),
            (0, last),
        );
        finished_with(checks, &rw, &ticks, &ticket, request, "cleared");
        checks.equal(
            "stuck: is forgotten for both recipients",
            told_among(&rw, &[subject]),
            Vec::new(),
        );
        // A worker takes the ticket again.
        tick(&rw, Opts::new(), 3);
        checks.that(
            "a worker takes the ticket again",
            clear_runs(&rw)
                .first()
                .is_some_and(|clear| runs_after(&rw, clear.run) > 0),
        );
    }

    fn a_worker_on_another_ticket(checks: &mut Checks) {
        let (rw, ticket, run) = a_flag();
        let other = rw.ticket(1);
        rw.person().adds_ticket(&other);
        rw.poll();
        let busy = rw.seed_run("Ada", &other);
        let request = ask_listing(&rw, &ticket, &[(ClearPart::Flag, run)], now());
        let ticks = tick(&rw, Opts::new().host(HostKind::Endless), 3);
        finished_with(checks, &rw, &ticks, &ticket, request, "cleared");
        let clear = the_clear_run(checks, &rw, request);
        checks.equal(
            "the worker's other ticket is still its own and its run goes on",
            (rw.holder(&other), rw.run(busy).step == RunStep::Ended),
            (Some("Ada".to_owned()), false),
        );
        checks.equal(
            "the cleared ticket is held by no one through the clear run",
            clear.map(|clear| clear.worker),
            Some(String::new()),
        );
    }

    // -- rows: parks ----------------------------------------------------------

    fn a_resolved_park(checks: &mut Checks) {
        let p = a_conflict_park();
        let merge = p.resolved();
        // An ignored file does not make the worktree unready.
        fs::write(
            p.rw.world.git(ALPHA).path().join("info/exclude"),
            "scratch.txt\n",
        )
        .unwrap();
        fs::write(
            worktree(&p.rw, &p.ticket)
                .workdir()
                .unwrap()
                .join("scratch.txt"),
            "x",
        )
        .unwrap();
        told_both(&p.rw, &p.run_subject());
        told_both(&p.rw, &p.park_subject());
        let request = ask(&p.rw, &p.ticket);
        let ticks = tick(&p.rw, p.opts(), 3);
        park_cleared(checks, &p, &ticks, request);
        let resolution: Option<String> =
            p.rw.world
                .store
                .connection
                .query_row(
                    "SELECT tip FROM park_resolutions WHERE ticket = ?1 AND run = ?2",
                    params![p.ticket.to_string(), p.run],
                    |row| row.get(0),
                )
                .ok();
        checks.equal(
            "the branch's tip was recorded as the operator's resolution",
            resolution.map(|tip| Oid::from_str(&tip).unwrap()),
            Some(merge),
        );
        checks.that(
            "the branch was published with the operator's merge",
            p.rw.bare_tip(&branch_ref(&p.ticket))
                .is_some_and(|tip| reaches(&p.rw.bare_repository(), tip, merge)),
        );
        checks.that(
            "the worker's record is removed from the published file",
            p.rw.published_file(&p.ticket)
                .is_some_and(|text| !text.contains("worker: Ada")),
        );
        let clear = clear_runs(&p.rw).into_iter().next();
        let owed: Vec<(OwedKind, bool)> = clear
            .iter()
            .flat_map(|clear| &clear.owed)
            .filter(|owed| owed.kind != OwedKind::BringIn)
            .map(|owed| (owed.kind, owed.paid_at.is_some()))
            .collect();
        checks.equal(
            "the clear's own writes, in order and paid: the resolution's publication, the record's removal, the removal's publication",
            owed,
            vec![
                (OwedKind::Sync, true),
                (OwedKind::WorkerRecord, true),
                (OwedKind::Sync, true),
            ],
        );
        let syncs = clear.as_ref().map(syncs_owed).unwrap_or_default();
        checks.that(
            "the two publications have distinct request IDs",
            syncs.len() == 2 && syncs[0].id != syncs[1].id,
        );
        checks.that(
            "the record's removal writes a null record",
            clear.iter().flat_map(|clear| &clear.owed).any(|owed| {
                owed.kind == OwedKind::WorkerRecord && owed.arguments["record"].is_null()
            }),
        );
        // A worker takes the ticket again.
        tick(&p.rw, Opts::new(), 3);
        checks.that(
            "the ticket is taken again later",
            clear.is_some_and(|clear| runs_after(&p.rw, clear.run) > 0),
        );
    }

    /// A park whose worktree is made unready by `spoil`, which gets the merge
    /// the operator committed.
    fn an_unready_park(checks: &mut Checks, spoil: impl FnOnce(&Parked, Oid)) {
        let p = a_conflict_park();
        let merge = p.resolved();
        spoil(&p, merge);
        let request = ask(&p.rw, &p.ticket);
        told_both(&p.rw, &p.park_subject());
        let ticks = tick(&p.rw, p.opts(), 3);
        park_stays(checks, &p, &ticks, request, "park_unresolved");
    }

    fn a_park_with_a_merge_in_progress(checks: &mut Checks) {
        an_unready_park(checks, |p, _| {
            let repository = worktree(&p.rw, &p.ticket);
            fs::write(
                repository.path().join("MERGE_HEAD"),
                format!("{}\n", p.theirs),
            )
            .unwrap();
            assert_eq!(repository.state(), git2::RepositoryState::Merge, "fixture");
        });
    }

    fn a_park_with_a_conflict(checks: &mut Checks) {
        an_unready_park(checks, |p, merge| {
            let repository = worktree(&p.rw, &p.ticket);
            let file = ticket_file(&p.ticket);
            let blob = repository
                .find_commit(merge)
                .unwrap()
                .tree()
                .unwrap()
                .get_path(Path::new(&file))
                .unwrap()
                .id();
            let mut index = repository.index().unwrap();
            index.remove_path(Path::new(&file)).unwrap();
            for stage in 1..=3_u16 {
                index
                    .add(&IndexEntry {
                        ctime: IndexTime::new(0, 0),
                        mtime: IndexTime::new(0, 0),
                        dev: 0,
                        ino: 0,
                        mode: 0o100_644,
                        uid: 0,
                        gid: 0,
                        file_size: 0,
                        id: blob,
                        flags: stage << 12,
                        flags_extended: 0,
                        path: file.clone().into_bytes(),
                    })
                    .unwrap();
            }
            index.write().unwrap();
            assert!(repository.index().unwrap().has_conflicts(), "fixture");
        });
    }

    fn a_park_with_an_uncommitted_change(checks: &mut Checks) {
        an_unready_park(checks, |p, _| {
            let repository = worktree(&p.rw, &p.ticket);
            let file = repository.workdir().unwrap().join(ticket_file(&p.ticket));
            let text = fs::read_to_string(&file).unwrap();
            fs::write(&file, format!("{text}An edit nobody committed.\n")).unwrap();
        });
    }

    fn a_park_whose_branch_lacks_the_kept_tip(checks: &mut Checks) {
        let p = a_conflict_park();
        // The operator merged the person's work only: the worker's tip is not
        // in the branch.
        let text =
            p.rw.published_file(&p.ticket)
                .unwrap()
                .replace(PERSON_BODY, RESOLVED);
        operator_commits(&p.rw, &p.ticket, &[p.theirs], &text);
        assert!(
            !reaches(
                &p.rw.world.git(ALPHA),
                p.rw.local_tip(&branch_ref(&p.ticket)).unwrap(),
                p.kept
            ),
            "the branch lacks the kept tip (fixture)"
        );
        let request = ask(&p.rw, &p.ticket);
        told_both(&p.rw, &p.park_subject());
        let ticks = tick(&p.rw, p.opts(), 3);
        park_stays(checks, &p, &ticks, request, "park_unresolved");
    }

    fn a_resolved_park_before_a_run(checks: &mut Checks) {
        let (rw, ticket, run, _) = seeded();
        let remote = a_park_before_a_run(&rw, &ticket);
        let text = rw
            .published_file(&ticket)
            .unwrap()
            .replace("Words of the remote's.\n", RESOLVED);
        let merge = operator_commits(&rw, &ticket, &[remote], &text);
        let request = ask(&rw, &ticket);
        let ticks = tick(&rw, clearing_opts(&rw), 3);
        finished_with(checks, &rw, &ticks, &ticket, request, "cleared");
        the_clear_run(checks, &rw, request);
        checks.equal("the park is removed", rw.parked(&ticket), None);
        checks.that(
            "the branch was published with the operator's merge",
            rw.bare_tip(&branch_ref(&ticket))
                .is_some_and(|tip| reaches(&rw.bare_repository(), tip, merge)),
        );
        checks.equal(
            "the parked run is the run that parked",
            rw.run(run).outcome,
            Some(RunOutcome::Parked),
        );
    }

    fn an_unready_park_before_a_run(checks: &mut Checks) {
        let (rw, ticket, run, _) = seeded();
        let remote = a_park_before_a_run(&rw, &ticket);
        let text = rw
            .published_file(&ticket)
            .unwrap()
            .replace("Words of the remote's.\n", RESOLVED);
        operator_commits(&rw, &ticket, &[remote], &text);
        let file = worktree(&rw, &ticket)
            .workdir()
            .unwrap()
            .join(ticket_file(&ticket));
        fs::write(
            &file,
            format!(
                "{}An edit nobody committed.\n",
                fs::read_to_string(&file).unwrap()
            ),
        )
        .unwrap();
        let request = ask(&rw, &ticket);
        let ticks = tick(&rw, clearing_opts(&rw), 3);
        finished_with(checks, &rw, &ticks, &ticket, request, "park_unresolved");
        let clear = the_clear_run(checks, &rw, request);
        checks.equal(
            "still parked by the same run, nothing published",
            (
                rw.parked(&ticket).map(|park| park["run"].clone()),
                clear.map(|clear| syncs_owed(&clear).len()),
            ),
            (Some(json!(run)), Some(0)),
        );
        checks.equal(
            "one clear: notice",
            (
                rw.world
                    .store
                    .told(&clear_subject(&ticket, request))
                    .unwrap(),
                notices_told(&ticks, &clear_subject(&ticket, request)),
            ),
            (Some("park_unresolved".to_owned()), 1),
        );
    }

    /// A park before a run: the clone's own commit conflicts with the remote's,
    /// found when the run begins. The remote's tip.
    fn a_park_before_a_run(rw: &RunWorld, ticket: &ItemId) -> Oid {
        let worktree_repository = worktree(rw, ticket);
        let file = worktree_repository
            .workdir()
            .unwrap()
            .join(ticket_file(ticket));
        let local = fs::read_to_string(&file)
            .unwrap()
            .replace("Body.\n", "Words of the clone's.\n");
        assert!(local.contains("clone's"), "fixture");
        operator_commits(rw, ticket, &[], &local);
        let remote = rw
            .person()
            .pushes_ticket(ticket, "build", "Words of the remote's.\n", false);
        tick(rw, Opts::new(), 1);
        assert_eq!(
            rw.parked(ticket).map(|park| park["reason"].clone()),
            Some(json!("conflict")),
            "the fixture's park before a run"
        );
        remote
    }

    fn a_resolution_that_conflicts(checks: &mut Checks) {
        let p = a_conflict_park();
        p.resolved();
        // A person publishes the same lines again after the operator resolved.
        p.rw.person()
            .pushes_ticket(&p.ticket, "build", "Words published since.\n", true);
        let request = ask(&p.rw, &p.ticket);
        told_both(&p.rw, &p.park_subject());
        let ticks = tick(&p.rw, p.opts(), 3);
        park_stays(checks, &p, &ticks, request, "conflict");
        checks.equal(
            "no resolution was recorded",
            p.rw.world
                .store
                .connection
                .query_row("SELECT COUNT(*) FROM park_resolutions", [], |row| {
                    row.get::<_, i64>(0)
                })
                .unwrap(),
            0,
        );
    }

    fn a_later_request_after_a_conflict_at_publication(checks: &mut Checks) {
        let p = a_conflict_park();
        p.resolved();
        told_both(&p.rw, &p.park_subject());
        // A person publishes the same lines again just before the clear's
        // first synchronization, which the remote then refuses.
        {
            let (person, ticket) = (p.rw.person(), p.ticket.clone());
            p.wire.before_sync(1, move || {
                person.pushes_ticket(&ticket, "build", "Words published since.\n", true);
            });
        }
        let first = ask(&p.rw, &p.ticket);
        let ticks = tick(&p.rw, p.opts(), 3);
        park_stays_for_publication(checks, &p, &ticks, first, "conflict");
        checks.equal(
            "the first clear recorded a resolution",
            p.rw.world
                .store
                .connection
                .query_row("SELECT COUNT(*) FROM park_resolutions", [], |row| {
                    row.get::<_, i64>(0)
                })
                .unwrap(),
            1,
        );
        // The operator asks again after the worktree was spoiled: the first
        // clear's resolution is not trusted.
        p.spoil();
        let second = ask(&p.rw, &p.ticket);
        let again = tick(&p.rw, p.opts(), 3);
        finished_with(checks, &p.rw, &again, &p.ticket, second, "park_unresolved");
        let clear = clear_runs(&p.rw)
            .into_iter()
            .find(|run| matches!(&run.action, Some(RunAction::Clear { request, .. }) if *request == second));
        checks.equal(
            "the second clear owes no synchronization and the park stays",
            (
                clear.map(|clear| syncs_owed(&clear).len()),
                p.rw.parked(&p.ticket).map(|park| park["run"].clone()),
            ),
            (Some(0), Some(json!(p.run))),
        );
    }

    /// As `park_stays`, for a clear that published: only its result and its
    /// park are pinned.
    fn park_stays_for_publication(
        checks: &mut Checks,
        p: &Parked,
        ticks: &[TickResult],
        request: i64,
        result: &str,
    ) {
        finished_with(checks, &p.rw, ticks, &p.ticket, request, result);
        checks.equal(
            "still parked by the same run, refs kept, one clear: notice",
            (
                p.rw.parked(&p.ticket).map(|park| park["run"].clone()),
                p.rw.run_refs(p.run).is_empty(),
                notices_told(ticks, &clear_subject(&p.ticket, request)),
            ),
            (Some(json!(p.run)), false, 1),
        );
    }

    /// A park for a reason the clear clears in the store only, made by one of
    /// Cycle 06b's publications that stops.
    fn a_stopped_park(reason: &str) -> (RunWorld, ItemId, i64, WireHandle) {
        let (rw, ticket, run, _) = assigned(false);
        let (made, wire) = (MadeHandle::default(), WireHandle::default());
        let script = once(comments(&ticket, &made, HarnessEnd::Exited(0)));
        if reason == "ticket_closed" {
            wire.answer_sync(1, ResultCode::TicketClosed);
            wire.answer_sync(2, ResultCode::TicketClosed);
        } else {
            let (bare, ticket) = (rw.bare_repository().path().to_owned(), ticket.clone());
            wire.before_sync(1, move || {
                Repository::open_bare(&bare)
                    .unwrap()
                    .find_reference(&branch_ref(&ticket))
                    .unwrap()
                    .delete()
                    .unwrap();
            });
        }
        tick(&rw, Opts::new().harness(script).wire(&wire), 2);
        assert_eq!(
            rw.parked(&ticket).map(|park| park["reason"].clone()),
            Some(json!(reason)),
            "the fixture's park"
        );
        (rw, ticket, run, wire)
    }

    fn stopped_park_row(checks: &mut Checks, reason: &str) {
        let (rw, ticket, run, wire) = a_stopped_park(reason);
        // The worktree is not looked at: a change in it does not matter.
        fs::write(
            worktree(&rw, &ticket).workdir().unwrap().join("notes.txt"),
            "scratch",
        )
        .unwrap();
        let subjects = [
            format!("park:{ALPHA}:{ticket}:{run}"),
            format!("run:{ALPHA}:{ticket}"),
        ];
        told_both(&rw, &subjects[1]);
        let request = ask(&rw, &ticket);
        let ticks = tick(&rw, clearing_with(&rw, &wire), 3);
        finished_with(checks, &rw, &ticks, &ticket, request, "cleared");
        let clear = the_clear_run(checks, &rw, request);
        checks.equal("the park is removed", rw.parked(&ticket), None);
        checks.equal(
            "the run's refs are deleted",
            rw.run_refs(run),
            Vec::<String>::new(),
        );
        checks.equal(
            "nothing was published: the clear run owes no synchronization",
            clear.map(|clear| syncs_owed(&clear).len()),
            Some(0),
        );
        checks.equal(
            "park: and run: are forgotten",
            told_among(&rw, &subjects),
            Vec::new(),
        );
    }

    fn a_closed_park(checks: &mut Checks) {
        stopped_park_row(checks, "ticket_closed");
    }

    fn a_deleted_park(checks: &mut Checks) {
        stopped_park_row(checks, "remote_branch_deleted");
    }

    fn a_busy_publication(checks: &mut Checks) {
        let p = a_conflict_park();
        p.resolved();
        p.wire.answer_sync(1, ResultCode::Busy);
        let request = ask(&p.rw, &p.ticket);
        let first = tick(&p.rw, p.opts(), 1);
        let clear = clear_runs(&p.rw);
        checks.equal(
            "after one tick the clear run waits at clearing with the write owed, the request taken and unfinished, the park still there",
            (
                clear.first().map(|run| {
                    (
                        run.step,
                        run.owed
                            .iter()
                            .filter(|owed| owed.paid_at.is_none() && owed.kind == OwedKind::Sync)
                            .count(),
                    )
                }),
                request_row(&p.rw, request),
                p.rw.parked(&p.ticket).is_some(),
            ),
            (Some((RunStep::Clearing, 1)), (true, None), true),
        );
        checks.equal(
            "busy is told to no one",
            p.rw.world
                .told()
                .into_iter()
                .filter(|(subject, _)| subject.starts_with("run:") || subject.starts_with("clear:"))
                .count(),
            0,
        );
        let mut ticks = first;
        ticks.extend(tick(&p.rw, p.opts(), 3));
        park_cleared(checks, &p, &ticks, request);
        let ids: Vec<String> = clear_runs(&p.rw)
            .first()
            .map(|run| syncs_owed(run).iter().map(|owed| owed.id.clone()).collect())
            .unwrap_or_default();
        checks.that(
            "two publications, each owed once under its own request ID (the busy one was sent again, not owed again)",
            ids.len() == 2 && ids[0] != ids[1],
        );
    }

    fn a_publication_that_finds_the_ticket_closed(checks: &mut Checks) {
        let p = a_conflict_park();
        p.resolved();
        p.wire.answer_sync(1, ResultCode::TicketClosed);
        p.wire.answer_sync(2, ResultCode::TicketClosed);
        let request = ask(&p.rw, &p.ticket);
        let ticks = tick(&p.rw, p.opts(), 3);
        finished_with(checks, &p.rw, &ticks, &p.ticket, request, "ticket_closed");
        the_clear_run(checks, &p.rw, request);
        checks.equal(
            "the ticket stays parked, now for ticket_closed, by the same run",
            p.rw.parked(&p.ticket)
                .map(|park| (park["run"].clone(), park["reason"].clone())),
            Some((json!(p.run), json!("ticket_closed"))),
        );
        checks.equal("its refs are kept", p.rw.run_refs(p.run).is_empty(), false);
        let subject = clear_subject(&p.ticket, request);
        checks.equal(
            "one clear: notice with the code",
            (
                p.rw.world.store.told(&subject).unwrap(),
                notices_told(&ticks, &subject),
            ),
            (Some("ticket_closed".to_owned()), 1),
        );
    }

    fn a_restart_after_the_publication(checks: &mut Checks) {
        let p = a_conflict_park();
        let merge = p.resolved();
        told_both(&p.rw, &p.park_subject());
        told_both(&p.rw, &p.run_subject());
        let request = ask(&p.rw, &p.ticket);
        run::crash::forget();
        run::stop_at(Point::new(Where::BeforeCall(
            RunStep::Clearing,
            OwedKind::WorkerRecord,
        )));
        let mut first = Vec::new();
        drive(&p.rw, p.opts(), |dispatcher| {
            for _ in 0..4 {
                first.push(dispatcher.tick());
                if run::crash::fired() {
                    break;
                }
            }
        });
        let fired = run::crash::fired();
        run::crash::forget();
        checks.that(
            "the process ended where the record's removal is owed, after the resolution was recorded",
            fired,
        );
        if !fired {
            return;
        }
        let judged = |calls: Vec<Call>| {
            calls
                .iter()
                .filter(|call| matches!(call, Call::ParkReady { .. }))
                .count()
        };
        checks.equal(
            "the worktree was judged once before the stop",
            judged(calls::made()),
            1,
        );
        checks.that(
            "the resolution was published before the stop",
            p.rw.bare_tip(&branch_ref(&p.ticket))
                .is_some_and(|tip| reaches(&p.rw.bare_repository(), tip, merge)),
        );
        let mut ticks = first;
        ticks.extend(tick(&p.rw, p.opts(), 4));
        checks.equal("and not again after the restart", judged(calls::made()), 1);
        park_cleared(checks, &p, &ticks, request);
        checks.that(
            "the worker's record is removed from the published file",
            p.rw.published_file(&p.ticket)
                .is_some_and(|text| !text.contains("worker: Ada")),
        );
    }

    // -- rows: waiting runs -----------------------------------------------------

    /// A world whose run waits at `returned` with its pack out owed and failing
    /// and `run:` told, with refs kept by hand; the request is made then.
    fn a_waiting_run(
        rw: &RunWorld,
        ticket: &ItemId,
        run: i64,
        dispatcher: &mut Dispatcher<'_>,
        ticks: &mut Vec<TickResult>,
    ) -> i64 {
        until(
            dispatcher,
            ticks,
            6,
            "a run waiting at returned",
            || format!("{:?}", rw.run(run)),
            || {
                let waiting = rw.run(run);
                waiting.step == RunStep::Returned
                    && waiting.pack_owed
                    && rw.told(&format!("run:{ALPHA}:{ticket}")).is_some()
            },
        );
        ask(rw, ticket)
    }

    fn a_run_waiting_at_returned(checks: &mut Checks) {
        let (rw, ticket, run, _) = assigned(false);
        keep_refs(&rw, &ticket, run);
        let (request, mut ticks, reached) = {
            let mut ticks = Vec::new();
            let (request, reached) = drive(
                &rw,
                Opts::new().harness(fails()).failing_packs(100),
                |dispatcher| {
                    let request = a_waiting_run(&rw, &ticket, run, dispatcher, &mut ticks);
                    (request, rw.run(run).reached_host)
                },
            );
            (request, ticks, reached)
        };
        // The ticks that clear: no worker takes the ticket again.
        ticks.extend(drive(
            &rw,
            clearing_opts(&rw).harness(fails()).failing_packs(100),
            |dispatcher| {
                let mut ticks = Vec::new();
                for _ in 0..4 {
                    ticks.push(dispatcher.tick());
                    if request_row(&rw, request).1.is_some() {
                        break;
                    }
                }
                ticks
            },
        ));
        finished_with(checks, &rw, &ticks, &ticket, request, "cleared");
        let ended = rw.run(run);
        checks.equal(
            "the run ended failed:cleared with outcome no_change, nothing owed, keeping what it had reached the host as",
            (
                ended.step,
                ended.ended,
                ended.outcome,
                ended.pack_owed,
                ended.reached_host,
            ),
            (
                RunStep::Ended,
                Some(RunEnded::Failed("cleared".to_owned())),
                Some(RunOutcome::NoChange),
                false,
                reached,
            ),
        );
        checks.equal(
            "its hold is released, and no release run was needed",
            (
                rw.holder(&ticket),
                rw.runs()
                    .iter()
                    .filter(|run| run.kind == RunKind::Release)
                    .count(),
            ),
            (None, 0),
        );
        checks.equal(
            "its refs are deleted",
            rw.run_refs(run),
            Vec::<String>::new(),
        );
        checks.that(
            "the worker's record is removed from the published file",
            rw.published_file(&ticket)
                .is_some_and(|text| !text.contains("worker: Ada")),
        );
        checks.equal(
            "run: is forgotten",
            rw.told(&format!("run:{ALPHA}:{ticket}")),
            None,
        );
    }

    /// An earlier request's clear run ended the waiting run and removed its
    /// record; a worker then took the ticket, and a later request that lists
    /// the same run is not an earlier clear's work to go on with: it finds
    /// nothing to clear and leaves the new holder's record where it is.
    fn a_later_request_leaves_a_new_holders_record(checks: &mut Checks) {
        let (rw, ticket, run, _) = assigned(false);
        keep_refs(&rw, &ticket, run);
        let mut ticks = Vec::new();
        let first = drive(
            &rw,
            Opts::new().harness(fails()).failing_packs(100),
            |dispatcher| a_waiting_run(&rw, &ticket, run, dispatcher, &mut ticks),
        );
        ticks.extend(drive(
            &rw,
            clearing_opts(&rw).harness(fails()).failing_packs(100),
            |dispatcher| {
                let mut ticks = Vec::new();
                for _ in 0..4 {
                    ticks.push(dispatcher.tick());
                    if request_row(&rw, first).1.is_some() {
                        break;
                    }
                }
                ticks
            },
        ));
        finished_with(checks, &rw, &ticks, &ticket, first, "cleared");
        // The ticket is taken again: a new holder's record is published.
        let published = rw.published_file(&ticket).unwrap_or_default();
        checks.that(
            "fixture: the first clear removed the first holder's record",
            !published.contains("worker:"),
        );
        let record = format!(
            "queue: build\nworker: {}\nworker_since: 2026-12-10T10:00:00Z\n",
            FactoryIdentity::worker("Grace").text()
        );
        rw.person().pushes_file(
            &ticket,
            &ticket_file(&ticket),
            &published.replacen("queue: build\n", &record, 1),
        );
        rw.poll();
        // A request made now lists the same run, which an earlier clear
        // ended before this request's clear run began.
        let second = ask_listing(&rw, &ticket, &[(ClearPart::Run, run)], now());
        let ticks = drive(&rw, clearing_opts(&rw), |dispatcher| {
            let mut ticks = Vec::new();
            for _ in 0..4 {
                ticks.push(dispatcher.tick());
                if request_row(&rw, second).1.is_some() {
                    break;
                }
            }
            ticks
        });
        finished_with(checks, &rw, &ticks, &ticket, second, "nothing_to_clear");
        checks.that(
            "the new holder's record is still on the published branch",
            rw.published_file(&ticket)
                .is_some_and(|text| text.contains(&FactoryIdentity::worker("Grace").text())),
        );
    }

    /// A run of another ticket that the store cannot read, listed by a
    /// request of `ticket`: the only way to make one read fail and not the
    /// rest of the tick's.
    fn an_unreadable_run(rw: &RunWorld) -> i64 {
        let other = rw.seed_run("Ada", &rw.ticket(1));
        rw.world
            .store
            .advance(
                other,
                RunStep::Ended,
                now(),
                &StepChange {
                    ended: Some(RunEnded::Exited(0)),
                    outcome: Some(RunOutcome::NoChange),
                    ticket: vec![TicketChange::Release],
                    ..StepChange::default()
                },
            )
            .unwrap();
        rw.world
            .store
            .connection
            .execute(
                "UPDATE run_progress SET ended = 'unreadable' WHERE run = ?1",
                params![other],
            )
            .unwrap();
        other
    }

    fn a_store_error_reading_the_listed_run(checks: &mut Checks) {
        let (rw, ticket, _) = a_flag();
        let other = an_unreadable_run(&rw);
        let request = ask_listing(&rw, &ticket, &[(ClearPart::Run, other)], now());
        let ticks = tick(&rw, clearing_opts(&rw), 3);
        checks.that(
            "a tick stops for the store",
            ticks
                .iter()
                .any(|tick| tick.stop == Some(super::super::StopReason::Store)),
        );
        // (The fixture's own run listing cannot read the unreadable run.)
        let steps: Vec<String> = rw
            .world
            .store
            .connection
            .prepare("SELECT step FROM run_progress WHERE kind = 'clear'")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        checks.equal(
            "the request is taken and not finished, and its clear run waits at clearing",
            (request_row(&rw, request), steps),
            ((true, None), vec!["clearing".to_owned()]),
        );
    }

    fn a_store_error_reading_the_covering_request(checks: &mut Checks) {
        let (rw, ticket, flagged) = a_flag();
        let first = ask(&rw, &ticket);
        let ticks = tick(&rw, clearing_opts(&rw), 2);
        finished_with(checks, &rw, &ticks, &ticket, first, "cleared");
        // A request listing the same part, made before the first one's clear
        // run ended, which only an earlier clear's covering could finish.
        let long_ago = OffsetDateTime::from_unix_timestamp(1_000_000_000).unwrap();
        let second = ask_listing(&rw, &ticket, &[(ClearPart::Flag, flagged)], long_ago);
        rw.world
            .store
            .connection
            .execute(
                "UPDATE clear_requests SET listed = 'unreadable' WHERE id = ?1",
                params![first],
            )
            .unwrap();
        let ticks = tick(&rw, clearing_opts(&rw), 1);
        checks.equal(
            "the tick stops for the store, the later request is not taken, and no clear run began for it",
            (
                ticks[0].stop,
                request_row(&rw, second),
                clear_runs(&rw).len(),
            ),
            (Some(super::super::StopReason::Store), (false, None), 1),
        );
    }

    fn a_store_error_finding_a_delisted_clone(checks: &mut Checks) {
        let (rw, ticket, _) = a_flag();
        let retired = super::source("example.com/org/gone");
        let clone = rw.world.root.path().join("retired-clone");
        let git = Repository::init(&clone).unwrap();
        git.set_head("refs/heads/main").unwrap();
        let signature = operator();
        let tree = git
            .find_tree(git.index().unwrap().write_tree().unwrap())
            .unwrap();
        let tip = git
            .commit(
                Some("refs/heads/main"),
                &signature,
                &signature,
                "first",
                &tree,
                &[],
            )
            .unwrap();
        rw.world
            .store
            .register_repository(&retired, "retired", &clone.to_string_lossy(), now())
            .unwrap();
        let old = rw
            .world
            .store
            .start_run(&retired, &ticket, "agent", "Ada", RunKind::Run, now())
            .unwrap();
        rw.world
            .store
            .advance(
                old,
                RunStep::Ended,
                now(),
                &StepChange {
                    ended: Some(RunEnded::Exited(0)),
                    outcome: Some(RunOutcome::Parked),
                    ticket: vec![flag(old), TicketChange::Release],
                    ..StepChange::default()
                },
            )
            .unwrap();
        git.reference(
            &format!("refs/manyhands-factory/runs/{old}/refs/heads/x"),
            tip,
            true,
            "fixture",
        )
        .unwrap();
        let request = rw
            .world
            .store
            .request_clear(
                &ticket,
                &listing(&[(retired.as_str(), &[(ClearPart::Flag, old)])]),
                now(),
            )
            .unwrap();
        // The registry of repositories becomes unreadable after the poll of
        // the listed repository, before the clear looks for the clone.
        let wire = WireHandle::default();
        {
            let directory = rw.world.directory.clone();
            wire.before_poll(1, move || {
                open_store(&directory)
                    .connection
                    .execute_batch("ALTER TABLE factory_repositories RENAME TO repositories_away")
                    .unwrap();
            });
        }
        let ticks = tick(&rw, clearing_with(&rw, &wire), 1);
        let kept = git
            .references_glob(&format!("refs/manyhands-factory/runs/{old}/*"))
            .unwrap()
            .count();
        checks.equal(
            "the tick stops for the store, the retired flag is not cleared and its refs are kept",
            (
                ticks[0].stop,
                rw.world
                    .store
                    .ticket_state(&retired, &ticket)
                    .ok()
                    .flatten()
                    .and_then(|state| state.flagged)
                    .is_some(),
                kept,
            ),
            (Some(super::super::StopReason::Store), true, 1),
        );
        let _ = request;
    }

    /// What is published is the clone's branch: a worktree that holds the
    /// kept tip is not enough when the clone's branch does not.
    fn a_worktree_that_is_not_the_clones_branch(checks: &mut Checks) {
        let p = a_conflict_park();
        // The ticket's worktree is replaced by a separate repository whose
        // branch is the kept tip, clean and on the ticket's branch.
        let path =
            p.rw.world
                .clone_path(ALPHA)
                .join(".manyhands/worktrees")
                .join(p.ticket.to_string());
        fs::remove_dir_all(&path).unwrap();
        let separate = Repository::init(&path).unwrap();
        let name = branch_ref(&p.ticket);
        separate
            .remote_anonymous(p.rw.world.clone_path(ALPHA).to_str().unwrap())
            .unwrap()
            .fetch(
                &[format!(
                    "+refs/manyhands-factory/runs/{}/{name}:{name}",
                    p.run
                )],
                None,
                None,
            )
            .unwrap();
        separate.set_head(&name).unwrap();
        separate
            .checkout_head(Some(git2::build::CheckoutBuilder::new().force()))
            .unwrap();
        assert_eq!(
            separate.refname_to_id(&name).unwrap(),
            p.kept,
            "the separate repository holds the kept tip (fixture)"
        );
        assert!(
            !reaches(
                &p.rw.world.git(ALPHA),
                p.rw.local_tip(&name).unwrap(),
                p.kept
            ),
            "the clone's branch lacks the kept tip (fixture)"
        );
        let request = ask(&p.rw, &p.ticket);
        told_both(&p.rw, &p.park_subject());
        let ticks = tick(&p.rw, p.opts(), 3);
        park_stays(checks, &p, &ticks, request, "park_unresolved");
    }

    fn a_waiting_run_whose_removal_waits(checks: &mut Checks) {
        let (rw, ticket, run, _) = assigned(false);
        let mut ticks = Vec::new();
        let request = drive(
            &rw,
            Opts::new().harness(fails()).failing_packs(100),
            |dispatcher| a_waiting_run(&rw, &ticket, run, dispatcher, &mut ticks),
        );
        // The pack out fails once more (the waiting run is carried before the
        // clear run in the tick) and would succeed after; the first
        // synchronization of the clear is busy.
        let wire = WireHandle::default();
        wire.answer_sync(1, ResultCode::Busy);
        let (first, rest) = drive(
            &rw,
            clearing_with(&rw, &wire).harness(fails()).failing_packs(1),
            |dispatcher| {
                let first = vec![dispatcher.tick()];
                let waiting = (
                    rw.run(run).step,
                    rw.run(run).ended,
                    clear_runs(&rw).first().map(|run| run.step),
                );
                let rest: Vec<TickResult> = (0..3).map(|_| dispatcher.tick()).collect();
                (waiting, (first, rest))
            },
        );
        checks.equal(
            "after one tick the waiting run is ended already and the clear run waits at clearing",
            first,
            (
                RunStep::Ended,
                Some(RunEnded::Failed("cleared".to_owned())),
                Some(RunStep::Clearing),
            ),
        );
        ticks.extend(rest.0);
        ticks.extend(rest.1);
        finished_with(checks, &rw, &ticks, &ticket, request, "cleared");
        checks.equal(
            "the run never moved on: its exchange was not read",
            calls::made()
                .iter()
                .filter(|call| matches!(call, Call::ExchangeRead))
                .count(),
            0,
        );
        checks.equal(
            "it ended failed:cleared",
            rw.run(run).ended,
            Some(RunEnded::Failed("cleared".to_owned())),
        );
    }

    fn a_waiting_run_that_moved_on(checks: &mut Checks) {
        let (rw, ticket, run, _) = assigned(false);
        let (request, ticks) = drive(
            &rw,
            Opts::new().harness(fails()).failing_packs(100),
            |dispatcher| {
                let mut ticks = Vec::new();
                let request = a_waiting_run(&rw, &ticket, run, dispatcher, &mut ticks);
                // The pack out succeeded before the request was taken.
                rw.world
                    .store
                    .advance(
                        run,
                        RunStep::Returned,
                        now(),
                        &StepChange {
                            pack_owed: Some(false),
                            ..StepChange::default()
                        },
                    )
                    .unwrap();
                for _ in 0..4 {
                    ticks.push(dispatcher.tick());
                }
                (request, ticks)
            },
        );
        finished_with(checks, &rw, &ticks, &ticket, request, "nothing_to_clear");
        let went_on = rw.run(run);
        checks.equal(
            "the run went on to its own end, not failed:cleared",
            (went_on.step, went_on.ended),
            (
                RunStep::Ended,
                Some(RunEnded::Failed("harness_failed".to_owned())),
            ),
        );
    }

    // -- rows: repositories no longer listed ---------------------------------------

    fn delisted(rw: &RunWorld) -> FactoryConfig {
        let mut config = rw.world.config.clone();
        config.repositories.clear();
        config
    }

    fn a_delisted_run(checks: &mut Checks) {
        let rw = RunWorld::new(&["Ada"]);
        let ticket = rw.ticket(0);
        rw.with_published_branch(&ticket);
        let run = rw.seed_run("Ada", &ticket);
        rw.world
            .store
            .advance(
                run,
                RunStep::Running,
                now(),
                &StepChange {
                    reached_host: Some(true),
                    ..StepChange::default()
                },
            )
            .unwrap();
        keep_refs(&rw, &ticket, run);
        let subject = format!("run:{ALPHA}:{ticket}");
        told_both(&rw, &subject);
        let request = ask_listing(&rw, &ticket, &[(ClearPart::Run, run)], now());
        let wire = WireHandle::default();
        let ticks = tick(&rw, Opts::new().config(delisted(&rw)).wire(&wire), 3);
        finished_with(checks, &rw, &ticks, &ticket, request, "cleared");
        the_clear_run(checks, &rw, request);
        let ended = rw.run(run);
        checks.equal(
            "the run ended failed:cleared with outcome no_change",
            (ended.step, ended.ended, ended.outcome),
            (
                RunStep::Ended,
                Some(RunEnded::Failed("cleared".to_owned())),
                Some(RunOutcome::NoChange),
            ),
        );
        checks.equal(
            "refs deleted, hold released, the worker free",
            (
                rw.run_refs(run),
                rw.holder(&ticket),
                rw.world.store.worker_has_unended_run("Ada").unwrap(),
            ),
            (Vec::new(), None, false),
        );
        checks.equal(
            "nothing was sent or polled",
            (wire.syncs().len(), wire.polls()),
            (0, 0),
        );
        checks.equal("run: is forgotten", told_among(&rw, &[subject]), Vec::new());
    }

    fn a_delisted_run_that_owes_a_write(checks: &mut Checks) {
        let (rw, ticket, flagged) = a_flag();
        let owing = rw.seed_run("Ada", &ticket);
        rw.world
            .store
            .owe(
                owing,
                OwedKind::Sync,
                &crate::repository::RequestId::new().to_string(),
                &json!({ "ticket": ticket.to_string() }),
            )
            .unwrap();
        let request = ask_listing(&rw, &ticket, &[(ClearPart::Flag, flagged)], now());
        let ticks = tick(&rw, Opts::new().config(delisted(&rw)), 3);
        finished_with(checks, &rw, &ticks, &ticket, request, "cleared");
        checks.equal("the flag is removed", rw.flagged(&ticket), None);
        checks.equal(
            "the run that owes a write stays, with its write owed",
            (
                rw.run(owing).step,
                rw.run(owing)
                    .owed
                    .iter()
                    .filter(|owed| owed.paid_at.is_none())
                    .count(),
            ),
            (RunStep::Holding, 1),
        );
    }

    fn delisted_marks(checks: &mut Checks) {
        let rw = RunWorld::new(&["Ada"]);
        let ticket = rw.ticket(0);
        rw.with_published_branch(&ticket);
        let flagged = ended_with(&rw, &ticket, flag);
        let parked = ended_with(&rw, &ticket, |run| park(run, "conflict"));
        let counted = ended_with(&rw, &ticket, stuck);
        for run in [flagged, parked, counted] {
            keep_refs(&rw, &ticket, run);
        }
        let request = ask_listing(
            &rw,
            &ticket,
            &[
                (ClearPart::Flag, flagged),
                (ClearPart::Park, parked),
                (ClearPart::Stuck, counted),
            ],
            now(),
        );
        let wire = WireHandle::default();
        let ticks = tick(&rw, Opts::new().config(delisted(&rw)).wire(&wire), 3);
        finished_with(checks, &rw, &ticks, &ticket, request, "cleared");
        checks.equal(
            "flag, park and mark are removed",
            (
                rw.flagged(&ticket),
                rw.parked(&ticket),
                stuck_of(&rw, &ticket),
            ),
            (None, None, None),
        );
        checks.equal(
            "the refs of the flag's, the park's and the mark's runs are deleted",
            (
                rw.run_refs(flagged),
                rw.run_refs(parked),
                rw.run_refs(counted),
            ),
            (Vec::new(), Vec::new(), Vec::new()),
        );
        checks.equal(
            "nothing was sent or polled",
            (wire.syncs().len(), wire.polls()),
            (0, 0),
        );
        checks.equal(
            "counted from the latest run",
            rw.world
                .store
                .counts(&rw.source(), &ticket)
                .unwrap()
                .counted_after,
            counted,
        );
    }

    // -- rows: parts no longer so, and several repositories -------------------------

    fn a_flag_replaced_meanwhile(checks: &mut Checks) {
        let (rw, ticket, old) = a_flag();
        let request = ask_listing(&rw, &ticket, &[(ClearPart::Flag, old)], now());
        rw.world
            .store
            .advance(
                old,
                RunStep::Ended,
                now(),
                &StepChange {
                    ticket: vec![TicketChange::Unflag],
                    ..StepChange::default()
                },
            )
            .unwrap();
        let new = ended_with(&rw, &ticket, flag);
        keep_refs(&rw, &ticket, new);
        let ticks = tick(&rw, clearing_opts(&rw), 3);
        finished_with(checks, &rw, &ticks, &ticket, request, "nothing_to_clear");
        checks.equal(
            "the new flag stays, and both runs' refs",
            (
                flag_run_of(&rw, &ticket),
                rw.run_refs(new).is_empty(),
                rw.run_refs(old).is_empty(),
            ),
            (Some(new), false, false),
        );
    }

    fn a_flag_and_an_unready_park(checks: &mut Checks) {
        let p = a_conflict_park();
        let flagged = ended_with(&p.rw, &p.ticket, flag);
        keep_refs(&p.rw, &p.ticket, flagged);
        p.resolved();
        let flag_subject = format!("flag:{ALPHA}:{}:{flagged}", p.ticket);
        told_both(&p.rw, &flag_subject);
        told_both(&p.rw, &p.run_subject());
        told_both(&p.rw, &p.park_subject());
        p.spoil();
        let request = ask(&p.rw, &p.ticket);
        let ticks = tick(&p.rw, p.opts(), 3);
        park_stays(checks, &p, &ticks, request, "park_unresolved");
        checks.equal(
            "the flag is cleared and its refs deleted",
            (flag_run_of(&p.rw, &p.ticket), p.rw.run_refs(flagged)),
            (None, Vec::new()),
        );
        checks.equal(
            "flag: is forgotten; park: and run: are still told",
            (
                told_among(&p.rw, &[flag_subject]).is_empty(),
                told_among(&p.rw, &[p.park_subject()]).is_empty(),
                told_among(&p.rw, &[p.run_subject()]).is_empty(),
            ),
            (true, false, false),
        );
    }

    fn a_request_across_two_repositories(checks: &mut Checks) {
        let (rw, ticket, run) = a_flag();
        // The same ticket under a source `factory.toml` no longer lists,
        // registered under a name that is not its URL's last segment, with its
        // clone elsewhere than `clones/`.
        let retired = super::source("example.com/org/gone");
        let clone = rw.world.root.path().join("retired-clone");
        let git = Repository::init(&clone).unwrap();
        git.set_head("refs/heads/main").unwrap();
        let signature = operator();
        let tree = git
            .find_tree(git.index().unwrap().write_tree().unwrap())
            .unwrap();
        let tip = git
            .commit(
                Some("refs/heads/main"),
                &signature,
                &signature,
                "first",
                &tree,
                &[],
            )
            .unwrap();
        rw.world
            .store
            .register_repository(&retired, "retired", &clone.to_string_lossy(), now())
            .unwrap();
        let old = rw
            .world
            .store
            .start_run(&retired, &ticket, "agent", "Ada", RunKind::Run, now())
            .unwrap();
        rw.world
            .store
            .advance(
                old,
                RunStep::Ended,
                now(),
                &StepChange {
                    ended: Some(RunEnded::Exited(0)),
                    outcome: Some(RunOutcome::Parked),
                    ticket: vec![flag(old), TicketChange::Release],
                    ..StepChange::default()
                },
            )
            .unwrap();
        git.reference(
            &format!("refs/manyhands-factory/runs/{old}/refs/heads/x"),
            tip,
            true,
            "fixture",
        )
        .unwrap();
        let request = ask(&rw, &ticket);
        let ticks = tick(&rw, clearing_opts(&rw), 3);
        checks.equal(
            "the request is finished cleared",
            request_row(&rw, request),
            (true, Some("cleared".to_owned())),
        );
        let runs: Vec<(i64, String)> = clear_runs(&rw)
            .iter()
            .map(|clear| (clear.run, clear.source.as_str().to_owned()))
            .collect();
        let sources: Vec<String> = runs.iter().map(|(_, source)| source.clone()).collect();
        checks.equal(
            "one clear run for each repository, each with its own source",
            (
                runs.len(),
                sources.contains(&retired.as_str().to_owned()),
                sources.contains(&rw.source().as_str().to_owned()),
            ),
            (2, true, true),
        );
        checks.equal(
            "both runs ended with outcome cleared",
            clear_runs(&rw)
                .iter()
                .map(|clear| (clear.step, clear.outcome))
                .collect::<Vec<_>>(),
            vec![(RunStep::Ended, Some(RunOutcome::Cleared)); 2],
        );
        checks.equal(
            "one cleared event for each run, each for the request, the ticket and the result",
            events_named(&ticks, "cleared")
                .iter()
                .map(|event| {
                    (
                        event["request"].clone(),
                        event["ticket"].clone(),
                        event["result"].clone(),
                    )
                })
                .collect::<Vec<_>>(),
            vec![(json!(request), json!(ticket.to_string()), json!("cleared")); 2],
        );
        checks.equal(
            "both flags are gone and both runs' refs deleted, the retired one in its registered clone",
            (
                rw.flagged(&ticket),
                rw.run_refs(run),
                git.references_glob(&format!("refs/manyhands-factory/runs/{old}/*"))
                    .unwrap()
                    .count(),
            ),
            (None, Vec::new(), 0),
        );
    }

    fn a_listing_with_an_empty_repository(checks: &mut Checks) {
        let (rw, ticket, run) = a_flag();
        let source = rw.source();
        let other = super::source("example.com/org/gone");
        let request = rw
            .world
            .store
            .request_clear(
                &ticket,
                &ClearListing {
                    repositories: vec![
                        super::ListedRepository {
                            repository: other,
                            clears: Vec::new(),
                        },
                        super::ListedRepository {
                            repository: source,
                            clears: vec![(ClearPart::Flag, run)],
                        },
                    ],
                },
                now(),
            )
            .unwrap();
        let ticks = tick(&rw, clearing_opts(&rw), 3);
        finished_with(checks, &rw, &ticks, &ticket, request, "cleared");
        checks.equal("one clear run", clear_runs(&rw).len(), 1);
        checks.equal("the flag is removed", rw.flagged(&ticket), None);
    }
}
