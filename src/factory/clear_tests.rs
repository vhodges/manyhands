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
