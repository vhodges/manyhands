use std::collections::BTreeMap;
use std::path::Path;

use git2::Oid;
use rusqlite::{Connection, Transaction, TransactionBehavior, params};
use time::{OffsetDateTime, UtcOffset};

use super::approval::FactoryRecords;
use super::guard::GuardPass;
use super::records::{
    ActionResult, Audience, Backoff, ClearListing, ClearPart, Ending, FlagSubject,
    ListedRepository, OwedKind, OwedNotice, PassRecords, RecordsSnapshot, RepositoryRecord,
    RunAction, RunEnded, RunKind, RunOutcome, RunStep, StepChange, StopKind, TicketChange,
    TicketCounts, TicketEventKind, TicketFlag, TicketPark, TicketStateRecord, TicketStuck,
    next_sequence,
};
use super::store::{ApprovedBy, DISPATCHER_SQL, FactoryStore, FactoryStoreError, RUNS_SQL};
use super::workflow::Action;
use super::{DefinitionDigest, RepositoryUrl, WORKFLOW_PATH};
use crate::canonical::ItemId;
use crate::repository::RequestId;

/// Cycle 04's migration, as it ran then, frozen here.
const CYCLE_04_SQL: &str = "CREATE TABLE IF NOT EXISTS store_migrations (name TEXT PRIMARY KEY);
     CREATE TABLE definition_approvals (
       source TEXT NOT NULL,
       path TEXT NOT NULL,
       digest TEXT NOT NULL,
       content BLOB NOT NULL,
       approved_at TEXT NOT NULL,
       approved_by TEXT NOT NULL CHECK (approved_by IN ('write', 'approve')),
       removed INTEGER NOT NULL DEFAULT 0 CHECK (removed IN (0, 1)),
       PRIMARY KEY (source, path)
     );
     INSERT INTO store_migrations (name) VALUES ('definition_approvals');";

const TABLES: [&str; 23] = [
    "factory_sequence",
    "factory_repositories",
    "seen_commits",
    "seen_tips",
    "seen_comments",
    "ticket_events",
    "runs",
    "published_commits",
    "published_comments",
    "ticket_state",
    "control_requests",
    "notices_told",
    "dispatcher_state",
    "repository_polls",
    "pending_polls",
    "run_progress",
    "run_owed",
    "notice_outbox",
    "notice_attempts",
    "worker_backoffs",
    "clear_requests",
    "ticket_counts",
    "park_resolutions",
];

type Reading = Result<(), FactoryStoreError>;

fn source() -> RepositoryUrl {
    RepositoryUrl::parse("host:org/repo").unwrap()
}

fn other_source() -> RepositoryUrl {
    RepositoryUrl::parse("host:org/other").unwrap()
}

fn ticket() -> ItemId {
    "01M91AM8JV71BNVYGNJHXTCAPR".parse().unwrap()
}

fn other_ticket() -> ItemId {
    "01M999J875TP4688RBGRS8NT7W".parse().unwrap()
}

/// An instant with a nonzero fraction of a second, so that a lost digit shows.
fn at(offset_seconds: i128) -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp_nanos(
        1_800_000_000_123_456_789 + offset_seconds * 1_000_000_000,
    )
    .unwrap()
}

fn oid(number: u8) -> Oid {
    Oid::from_str(&format!("{number:040x}")).unwrap()
}

fn created(dir: &Path) -> FactoryStore {
    FactoryStore::open_or_create(dir).unwrap()
}

fn text(store: &FactoryStore, sql: &str) -> String {
    store
        .connection
        .query_row(sql, [], |row| row.get(0))
        .unwrap()
}

fn number(store: &FactoryStore, sql: &str) -> i64 {
    store
        .connection
        .query_row(sql, [], |row| row.get(0))
        .unwrap()
}

fn sequence_in_new_transaction(store: &FactoryStore, commit: bool) -> i64 {
    let transaction =
        Transaction::new_unchecked(&store.connection, TransactionBehavior::Immediate).unwrap();
    let value = next_sequence(&transaction).unwrap();
    if commit {
        transaction.commit().unwrap();
    }
    value
}

/// Every reader of the new tables answers empty.
fn assert_readers_empty(store: &FactoryStore) {
    assert_eq!(store.repository(&source()).unwrap(), None);
    assert_eq!(store.repositories().unwrap(), vec![]);
    assert_eq!(store.last_run(&source(), &ticket(), "agent").unwrap(), None);
    assert_eq!(store.ticket_state(&source(), &ticket()).unwrap(), None);
    assert_eq!(store.held(&source()).unwrap(), vec![]);
    for kind in [TicketEventKind::Comment, TicketEventKind::Change] {
        assert!(!store.events_after(&source(), &ticket(), kind, 0).unwrap());
    }
    assert_eq!(store.take_stop_requests(0).unwrap(), vec![]);
    assert_eq!(store.told("subject").unwrap(), None);
    assert_eq!(store.told_all().unwrap(), vec![]);
    assert_eq!(store.dispatcher_state().unwrap(), None);
    assert_eq!(store.polls().unwrap(), vec![]);
    assert_eq!(store.pending_polls().unwrap(), vec![]);
    let snapshot = RecordsSnapshot::load(store, &source()).unwrap();
    assert!(!snapshot.seen_from_remote(oid(1)));
    assert!(!snapshot.published_by_factory(oid(1)));
    assert_eq!(snapshot.run_began_at(oid(1)), None);
}

/// K-3: the `dispatcher` migration is added after Cycle 04's, once, and a
/// store never migrated reads the new tables as empty.
#[test]
fn the_migration_upgrades_cycle_04s_store() {
    let dir = tempfile::tempdir().unwrap();
    let content = b"serves = []\n";
    let digest = DefinitionDigest::of(content);
    {
        let old = Connection::open(dir.path().join("store.sqlite3")).unwrap();
        old.execute_batch(CYCLE_04_SQL).unwrap();
        old.execute(
            "INSERT INTO definition_approvals
                (source, path, digest, content, approved_at, approved_by, removed)
             VALUES (?1, ?2, ?3, ?4, '2027-01-01T00:00:00Z', 'approve', 0)",
            params![source().as_str(), WORKFLOW_PATH, digest.to_hex(), content],
        )
        .unwrap();
    }

    let store = created(dir.path());
    assert_eq!(
        text(
            &store,
            "SELECT group_concat(name, ',') FROM (SELECT name FROM store_migrations ORDER BY name)"
        ),
        "definition_approvals,dispatcher,harnesses,login_refusals,rails,runs"
    );
    let approval = store.approved(&source(), WORKFLOW_PATH).unwrap().unwrap();
    assert_eq!(approval.digest, digest);
    assert_eq!(approval.content, content);
    assert_eq!(approval.by, ApprovedBy::Approve);
    for table in TABLES {
        assert_eq!(
            number(
                &store,
                &format!(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = '{table}'"
                )
            ),
            1,
            "{table}"
        );
    }
    assert_eq!(number(&store, "SELECT value FROM factory_sequence"), 0);
    assert_readers_empty(&store);

    // Opening again changes nothing: the counter is not reset, the migration
    // is not run twice.
    assert_eq!(sequence_in_new_transaction(&store, true), 1);
    drop(store);
    let again = created(dir.path());
    assert_eq!(number(&again, "SELECT COUNT(*) FROM store_migrations"), 6);
    assert_eq!(number(&again, "SELECT value FROM factory_sequence"), 1);
    assert_eq!(
        again
            .approved(&source(), WORKFLOW_PATH)
            .unwrap()
            .unwrap()
            .digest,
        digest
    );

    // A store opened and never migrated answers each reader as empty: one
    // with Cycle 04's migration alone, and one with none.
    let old_dir = tempfile::tempdir().unwrap();
    Connection::open(old_dir.path().join("store.sqlite3"))
        .unwrap()
        .execute_batch(CYCLE_04_SQL)
        .unwrap();
    assert_readers_empty(
        &FactoryStore::open_existing(old_dir.path())
            .unwrap()
            .unwrap(),
    );
    let bare_dir = tempfile::tempdir().unwrap();
    drop(Connection::open(bare_dir.path().join("store.sqlite3")).unwrap());
    assert_readers_empty(
        &FactoryStore::open_existing(bare_dir.path())
            .unwrap()
            .unwrap(),
    );
}

/// K-3: one counter that only grows, and every writer and reader of the
/// store's records give back what was written, with times as UTC text of nine
/// fractional digits (stop requests as integer nanoseconds).
#[test]
fn the_order_only_grows() {
    let dir = tempfile::tempdir().unwrap();
    let store = created(dir.path());

    // The counter.
    assert_eq!(sequence_in_new_transaction(&store, true), 1);
    assert_eq!(sequence_in_new_transaction(&store, true), 2);
    assert_eq!(sequence_in_new_transaction(&store, true), 3);
    // A rolled-back transaction's number is given again.
    assert_eq!(sequence_in_new_transaction(&store, false), 4);
    assert_eq!(sequence_in_new_transaction(&store, true), 4);

    // Repositories: written in a zone that is not UTC, kept as UTC text.
    let zone = UtcOffset::from_hms(5, 30, 0).unwrap();
    store
        .register_repository(&source(), "repo", "/clones/repo", at(0).to_offset(zone))
        .unwrap();
    assert_eq!(
        text(&store, "SELECT registered_at FROM factory_repositories"),
        "2027-01-15T08:00:00.123456789Z"
    );
    let registered = RepositoryRecord {
        source: source(),
        name: "repo".to_owned(),
        root: "/clones/repo".to_owned(),
        registered_at: at(0),
        set_up_at: None,
        baseline: None,
        ci_confirmed_at: None,
        ci_confirmed_by: None,
    };
    assert_eq!(
        store.repository(&source()).unwrap(),
        Some(registered.clone())
    );
    assert_eq!(store.repository(&other_source()).unwrap(), None);
    store.confirm_ci(&source(), "operator", at(1)).unwrap();
    store.set_up(&source(), 7, at(2)).unwrap();
    let confirmed = RepositoryRecord {
        set_up_at: Some(at(2)),
        baseline: Some(7),
        ci_confirmed_at: Some(at(1)),
        ci_confirmed_by: Some("operator".to_owned()),
        ..registered
    };
    assert_eq!(
        store.repository(&source()).unwrap(),
        Some(confirmed.clone())
    );
    assert_eq!(
        text(
            &store,
            "SELECT ci_confirmed_at || ' ' || set_up_at FROM factory_repositories"
        ),
        "2027-01-15T08:00:01.123456789Z 2027-01-15T08:00:02.123456789Z"
    );
    // Registering again renames the repository and keeps what it recorded.
    store
        .register_repository(&source(), "renamed", "/elsewhere", at(9))
        .unwrap();
    let renamed = RepositoryRecord {
        name: "renamed".to_owned(),
        root: "/elsewhere".to_owned(),
        ..confirmed
    };
    assert_eq!(store.repository(&source()).unwrap(), Some(renamed.clone()));
    store
        .register_repository(&other_source(), "other", "/clones/other", at(3))
        .unwrap();
    let listed = store.repositories().unwrap();
    assert_eq!(listed.len(), 2);
    assert_eq!(listed[0].source, other_source());
    assert_eq!(listed[1], renamed);
    // A repository nobody registered cannot be confirmed or set up.
    let unknown = RepositoryUrl::parse("host:org/unknown").unwrap();
    assert!(matches!(
        store.confirm_ci(&unknown, "operator", at(1)),
        Err(FactoryStoreError::Corrupt(_))
    ));
    assert!(matches!(
        store.set_up(&unknown, 1, at(1)),
        Err(FactoryStoreError::Corrupt(_))
    ));

    // Polls: the latest answer for a source replaces the earlier.
    store.repository_polled(&source(), at(10), "ok").unwrap();
    store
        .repository_polled(&other_source(), at(11), "recovery_required")
        .unwrap();
    store.repository_polled(&source(), at(12), "busy").unwrap();
    assert_eq!(
        store.polls().unwrap(),
        vec![
            (other_source(), at(11), "recovery_required".to_owned()),
            (source(), at(12), "busy".to_owned()),
        ]
    );
    assert_eq!(
        text(
            &store,
            "SELECT polled_at FROM repository_polls WHERE source = 'host/org/repo'"
        ),
        "2027-01-15T08:00:12.123456789Z"
    );

    // Stop requests, in integer nanoseconds compared as numbers.
    let since: i128 = 1_800_000_000_000_000_000;
    store.request_stop(StopKind::Stop, since - 1).unwrap();
    store.request_stop(StopKind::StopNow, since).unwrap();
    assert_eq!(
        text(
            &store,
            "SELECT group_concat(typeof(requested_at), ',') FROM control_requests"
        ),
        "integer,integer"
    );
    // The request at `since` is taken; the one a nanosecond before is ignored
    // and stays untaken.
    assert_eq!(
        store.take_stop_requests(since).unwrap(),
        vec![StopKind::StopNow]
    );
    assert_eq!(store.take_stop_requests(since).unwrap(), vec![]);
    assert_eq!(
        number(
            &store,
            "SELECT COUNT(*) FROM control_requests WHERE taken_at IS NULL"
        ),
        1
    );
    assert_eq!(
        store.take_stop_requests(since - 1).unwrap(),
        vec![StopKind::Stop]
    );
    assert_eq!(store.take_stop_requests(0).unwrap(), vec![]);
    // Several untaken requests come in the order they were made.
    store.request_stop(StopKind::StopNow, since + 5).unwrap();
    store.request_stop(StopKind::Stop, since + 6).unwrap();
    assert_eq!(
        store.take_stop_requests(since + 5).unwrap(),
        vec![StopKind::StopNow, StopKind::Stop]
    );
    // A time past what the column holds is refused, not truncated.
    assert!(store.request_stop(StopKind::Stop, i128::MAX).is_err());
    assert!(store.take_stop_requests(i128::MIN).is_ok());
    assert_eq!(store.take_stop_requests(i128::MAX).unwrap(), vec![]);

    // Notices told.
    assert_eq!(store.told("b").unwrap(), None);
    store.tell("b", "first", at(20)).unwrap();
    store.tell("a", "other", at(21)).unwrap();
    store.tell("b", "second", at(22)).unwrap();
    assert_eq!(store.told("b").unwrap(), Some("second".to_owned()));
    assert_eq!(
        store.told_all().unwrap(),
        vec![
            ("a".to_owned(), "other".to_owned()),
            ("b".to_owned(), "second".to_owned())
        ]
    );
    assert_eq!(
        text(
            &store,
            "SELECT told_at FROM notices_told WHERE subject = 'b'"
        ),
        "2027-01-15T08:00:22.123456789Z"
    );
    store.untell("b").unwrap();
    store.untell("never told").unwrap();
    assert_eq!(store.told("b").unwrap(), None);
    assert_eq!(
        store.told_all().unwrap(),
        vec![("a".to_owned(), "other".to_owned())]
    );

    // The dispatcher's own row.
    assert_eq!(store.dispatcher_state().unwrap(), None);
    assert!(store.heartbeat(at(30)).is_err());
    store.dispatcher_started(4242, at(30)).unwrap();
    let started = store.dispatcher_state().unwrap().unwrap();
    assert_eq!(started.pid, 4242);
    assert_eq!(started.started_at, at(30));
    assert_eq!(started.heartbeat_at, at(30));
    assert_eq!((started.stopped_at, started.stop_reason), (None, None));
    store.heartbeat(at(31)).unwrap();
    store.dispatcher_stopped(at(32), "stop").unwrap();
    let stopped = store.dispatcher_state().unwrap().unwrap();
    assert_eq!(stopped.started_at, at(30));
    assert_eq!(stopped.heartbeat_at, at(31));
    assert_eq!(stopped.stopped_at, Some(at(32)));
    assert_eq!(stopped.stop_reason.as_deref(), Some("stop"));
    assert_eq!(
        text(
            &store,
            "SELECT heartbeat_at || ' ' || stopped_at FROM dispatcher_state"
        ),
        "2027-01-15T08:00:31.123456789Z 2027-01-15T08:00:32.123456789Z"
    );
    // A new dispatcher replaces the old one's row, stop and all.
    store.dispatcher_started(99, at(40)).unwrap();
    let restarted = store.dispatcher_state().unwrap().unwrap();
    assert_eq!(restarted.pid, 99);
    assert_eq!(
        (
            restarted.heartbeat_at,
            restarted.stopped_at,
            restarted.stop_reason
        ),
        (at(40), None, None)
    );
    assert_eq!(number(&store, "SELECT COUNT(*) FROM dispatcher_state"), 1);

    // A stored time that parses but has no UTC form is corrupt, not a panic;
    // so is an instant that has none to write.
    let past_utc = "9999-12-31T23:59:59-01:00";
    let ticket_state = TicketStateRecord::default();
    store
        .set_ticket_state(&source(), &ticket(), &ticket_state)
        .unwrap();
    let readers: [(&str, &dyn Fn() -> Reading); 4] = [
        (
            "UPDATE factory_repositories SET registered_at = ?1",
            &|| store.repository(&source()).map(drop),
        ),
        ("UPDATE ticket_state SET worker_since = ?1", &|| {
            store.ticket_state(&source(), &ticket()).map(drop)
        }),
        ("UPDATE repository_polls SET polled_at = ?1", &|| {
            store.polls().map(drop)
        }),
        ("UPDATE dispatcher_state SET heartbeat_at = ?1", &|| {
            store.dispatcher_state().map(drop)
        }),
    ];
    for (sql, read) in readers {
        store.connection.execute(sql, params![past_utc]).unwrap();
        assert!(
            matches!(read(), Err(FactoryStoreError::Corrupt(_))),
            "{sql}"
        );
    }
    let edge =
        OffsetDateTime::parse(past_utc, &time::format_description::well_known::Rfc3339).unwrap();
    assert!(matches!(
        store.register_repository(&source(), "repo", "/x", edge),
        Err(FactoryStoreError::Corrupt(_))
    ));
}

/// Decision 16: a poll is recorded before it is sent and cleared when it
/// answers; a row left by a killed process names the request to send again.
/// One row per source, the latest begin replacing the earlier, and a stored
/// time that cannot be read is corrupt.
#[test]
fn pending_polls_are_kept_until_cleared() {
    let dir = tempfile::tempdir().unwrap();
    let store = created(dir.path());
    let request = |text: &str| RequestId::parse(text).unwrap();
    let first = request("01M91AM8JV71BNVYGNJHXTCAPR");
    let second = request("01M999J875TP4688RBGRS8NT7W");
    let third = request("01M999J779MM7KKNHYNEGR7VHZ");
    assert_eq!(store.pending_polls().unwrap(), vec![]);

    store.begin_poll(&source(), first, at(1)).unwrap();
    store.begin_poll(&other_source(), second, at(2)).unwrap();
    assert_eq!(
        store.pending_polls().unwrap(),
        vec![(other_source(), second, at(2)), (source(), first, at(1)),]
    );
    assert_eq!(
        text(
            &store,
            "SELECT started_at FROM pending_polls WHERE source = 'host/org/repo'"
        ),
        "2027-01-15T08:00:01.123456789Z"
    );

    // A new begin for a source replaces its row: one pending poll each.
    store.begin_poll(&source(), third, at(3)).unwrap();
    assert_eq!(
        store.pending_polls().unwrap(),
        vec![(other_source(), second, at(2)), (source(), third, at(3)),]
    );

    // Ending clears one source and nothing else; ending a clear one is
    // nothing.
    store.end_poll(&source()).unwrap();
    store.end_poll(&source()).unwrap();
    assert_eq!(
        store.pending_polls().unwrap(),
        vec![(other_source(), second, at(2))]
    );

    store
        .connection
        .execute(
            "UPDATE pending_polls SET started_at = ?1",
            params!["9999-12-31T23:59:59-01:00"],
        )
        .unwrap();
    assert!(matches!(
        store.pending_polls(),
        Err(FactoryStoreError::Corrupt(_))
    ));
    store
        .connection
        .execute(
            "UPDATE pending_polls SET started_at = ?1, request_id = 'not a ULID'",
            params!["2027-01-15T08:00:02.123456789Z"],
        )
        .unwrap();
    assert!(matches!(
        store.pending_polls(),
        Err(FactoryStoreError::Corrupt(_))
    ));
}

/// K-4: `FactoryRecords` answers from the rows of one source, and a row it
/// cannot read is an error.
#[test]
fn factory_records_answer_from_the_store() {
    let dir = tempfile::tempdir().unwrap();
    let store = created(dir.path());
    for (source, commit) in [(source(), oid(1)), (other_source(), oid(5))] {
        store
            .connection
            .execute(
                "INSERT INTO seen_commits (source, oid, sequence) VALUES (?1, ?2, 1)",
                params![source.as_str(), commit.to_string()],
            )
            .unwrap();
    }
    store
        .record_published(&source(), Some(3), &[oid(2)], Some("open"))
        .unwrap();
    store
        .record_published(&source(), None, &[oid(3)], None)
        .unwrap();
    store
        .record_published(&other_source(), Some(4), &[oid(6)], Some("review"))
        .unwrap();

    let snapshot = RecordsSnapshot::load(&store, &source()).unwrap();
    // A commit in `seen_commits` is seen from the remote, for its source only.
    assert!(snapshot.seen_from_remote(oid(1)));
    assert!(!snapshot.published_by_factory(oid(1)));
    assert_eq!(snapshot.run_began_at(oid(1)), None);
    assert!(!snapshot.seen_from_remote(oid(5)));
    // A commit published by a run has its status.
    assert!(snapshot.published_by_factory(oid(2)));
    assert_eq!(snapshot.run_began_at(oid(2)), Some("open".to_owned()));
    assert!(!snapshot.seen_from_remote(oid(2)));
    // The dispatcher's own commit is published, with no status.
    assert!(snapshot.published_by_factory(oid(3)));
    assert_eq!(snapshot.run_began_at(oid(3)), None);
    // Another source's commit is none of this one's.
    assert!(!snapshot.published_by_factory(oid(6)));
    assert_eq!(snapshot.run_began_at(oid(6)), None);
    // An unknown commit.
    assert!(!snapshot.seen_from_remote(oid(9)));
    assert!(!snapshot.published_by_factory(oid(9)));
    assert_eq!(snapshot.run_began_at(oid(9)), None);
    let second = RecordsSnapshot::load(&store, &other_source()).unwrap();
    assert!(second.seen_from_remote(oid(5)));
    assert_eq!(second.run_began_at(oid(6)), Some("review".to_owned()));

    // A row whose oid does not parse is corrupt, never skipped.
    for (table, bad) in [
        ("seen_commits", "not an oid"),
        ("seen_commits", "abc"),
        ("published_commits", "zz"),
        (
            "published_commits",
            "1111111111111111111111111111111111111111aa",
        ),
    ] {
        let corrupt = tempfile::tempdir().unwrap();
        let broken = created(corrupt.path());
        let columns = if table == "seen_commits" {
            "(source, oid, sequence) VALUES (?1, ?2, 1)"
        } else {
            "(source, oid) VALUES (?1, ?2)"
        };
        broken
            .connection
            .execute(
                &format!("INSERT INTO {table} {columns}"),
                params![source().as_str(), bad],
            )
            .unwrap();
        assert!(
            matches!(
                RecordsSnapshot::load(&broken, &source()),
                Err(FactoryStoreError::Corrupt(_))
            ),
            "{table} {bad}"
        );
        // Another source's snapshot does not read it.
        assert!(RecordsSnapshot::load(&broken, &other_source()).is_ok());
    }
}

/// K-3's write-once: a commit keeps the first status its run began at, and a
/// second, different one makes it none for good. And the run, ticket state
/// and event readers give back what was written.
#[test]
fn a_began_status_is_written_once() {
    let dir = tempfile::tempdir().unwrap();
    let store = created(dir.path());
    let snapshot = |commit: Oid| {
        let records = RecordsSnapshot::load(&store, &source()).unwrap();
        (
            records.published_by_factory(commit),
            records.run_began_at(commit),
        )
    };

    store
        .record_published(&source(), Some(1), &[oid(1)], Some("open"))
        .unwrap();
    assert_eq!(snapshot(oid(1)), (true, Some("open".to_owned())));
    store
        .record_published(&source(), Some(2), &[oid(1)], Some("open"))
        .unwrap();
    assert_eq!(snapshot(oid(1)), (true, Some("open".to_owned())));
    assert_eq!(number(&store, "SELECT run FROM published_commits"), 1);
    store
        .record_published(&source(), Some(3), &[oid(1)], Some("implementing"))
        .unwrap();
    assert_eq!(snapshot(oid(1)), (true, None));
    assert_eq!(
        number(&store, "SELECT began_conflict FROM published_commits"),
        1
    );
    // The conflict sticks.
    store
        .record_published(&source(), Some(4), &[oid(1)], Some("open"))
        .unwrap();
    assert_eq!(snapshot(oid(1)), (true, None));
    store
        .record_published(&source(), Some(4), &[oid(1)], Some("implementing"))
        .unwrap();
    assert_eq!(snapshot(oid(1)), (true, None));
    // A status and none are different claims too, in either order.
    store
        .record_published(&source(), None, &[oid(2), oid(3)], None)
        .unwrap();
    store
        .record_published(&source(), Some(5), &[oid(2)], Some("open"))
        .unwrap();
    store
        .record_published(&source(), None, &[oid(2)], None)
        .unwrap();
    assert_eq!(snapshot(oid(2)), (true, None));
    store
        .record_published(&source(), None, &[oid(3)], None)
        .unwrap();
    assert_eq!(snapshot(oid(3)), (true, None));
    assert_eq!(
        number(
            &store,
            &format!(
                "SELECT began_conflict FROM published_commits WHERE oid = '{}'",
                oid(3)
            )
        ),
        0
    );
    // Several commits in one call are each kept apart.
    store
        .record_published(&source(), Some(6), &[oid(7), oid(8)], Some("review"))
        .unwrap();
    assert_eq!(snapshot(oid(8)), (true, Some("review".to_owned())));
    // The same commit of another source is its own row.
    store
        .record_published(&other_source(), Some(7), &[oid(8)], Some("done"))
        .unwrap();
    assert_eq!(snapshot(oid(8)), (true, Some("review".to_owned())));

    // Published comments: once each, the first run kept.
    let comment: ItemId = "01M91C19HE0264MV1QH1CP7ZJ7".parse().unwrap();
    let second_comment: ItemId = "01M967SNG0AHFBB202NQJX61R6".parse().unwrap();
    store
        .record_published_comments(
            &source(),
            &ticket(),
            Some(1),
            std::slice::from_ref(&comment),
        )
        .unwrap();
    store
        .record_published_comments(
            &source(),
            &ticket(),
            Some(2),
            &[comment.clone(), second_comment.clone()],
        )
        .unwrap();
    assert_eq!(
        text(
            &store,
            "SELECT group_concat(comment || ':' || run, ',') FROM (SELECT * FROM published_comments ORDER BY comment)"
        ),
        "01M91C19HE0264MV1QH1CP7ZJ7:1,01M967SNG0AHFBB202NQJX61R6:2"
    );
    assert_eq!(
        text(&store, "SELECT DISTINCT ticket FROM published_comments"),
        ticket().to_string()
    );

    // Runs: the latest by its place in the order, for one agent on one ticket.
    let first = store
        .begin_run(&source(), &ticket(), "agent", "worker one", at(0))
        .unwrap();
    let second = store
        .begin_run(&source(), &ticket(), "agent", "worker two", at(5))
        .unwrap();
    let elsewhere = store
        .begin_run(&source(), &other_ticket(), "agent", "worker", at(6))
        .unwrap();
    let another_agent = store
        .begin_run(&source(), &ticket(), "reviewer", "worker", at(7))
        .unwrap();
    assert!(first < second);
    let found = store
        .last_run(&source(), &ticket(), "agent")
        .unwrap()
        .unwrap();
    assert_eq!(found.id, second);
    assert_eq!(found.worker, "worker two");
    assert_eq!(found.began_at, at(5));
    assert_eq!(found.ended_at, None);
    assert_eq!(found.result, None);
    let before = store
        .last_run(&source(), &other_ticket(), "agent")
        .unwrap()
        .unwrap();
    assert_eq!(before.id, elsewhere);
    assert_eq!(
        store
            .last_run(&source(), &ticket(), "reviewer")
            .unwrap()
            .unwrap()
            .id,
        another_agent
    );
    assert_eq!(
        store.last_run(&other_source(), &ticket(), "agent").unwrap(),
        None
    );
    assert_eq!(
        store.last_run(&source(), &ticket(), "nobody").unwrap(),
        None
    );
    // Each run began at a place of its own that only grows.
    let places: Vec<i64> = [first, second, elsewhere, another_agent]
        .iter()
        .map(|id| {
            number(
                &store,
                &format!("SELECT began_sequence FROM runs WHERE id = {id}"),
            )
        })
        .collect();
    assert!(
        places.windows(2).all(|pair| pair[0] < pair[1]),
        "{places:?}"
    );
    assert_eq!(found.began_sequence, places[1]);
    store.end_run(second, at(8), "passed").unwrap();
    let ended = store
        .last_run(&source(), &ticket(), "agent")
        .unwrap()
        .unwrap();
    assert_eq!(ended.ended_at, Some(at(8)));
    assert_eq!(ended.result.as_deref(), Some("passed"));
    assert_eq!(
        text(
            &store,
            &format!("SELECT ended_at FROM runs WHERE id = {second}")
        ),
        "2027-01-15T08:00:08.123456789Z"
    );
    assert!(store.end_run(9_999, at(9), "passed").is_err());

    // Events strictly after a place in the order, of one kind, ticket and source.
    for (source, ticket, kind, sequence) in [
        (source(), ticket(), "comment", 5),
        (source(), ticket(), "change", 9),
        (source(), other_ticket(), "comment", 20),
        (other_source(), ticket(), "comment", 30),
    ] {
        store
            .connection
            .execute(
                "INSERT INTO ticket_events (source, ticket, kind, subject, sequence)
                 VALUES (?1, ?2, ?3, 'subject', ?4)",
                params![source.as_str(), ticket.to_string(), kind, sequence],
            )
            .unwrap();
    }
    let after = |kind, sequence| {
        store
            .events_after(&source(), &ticket(), kind, sequence)
            .unwrap()
    };
    assert!(after(TicketEventKind::Comment, 4));
    assert!(!after(TicketEventKind::Comment, 5));
    assert!(after(TicketEventKind::Change, 8));
    assert!(!after(TicketEventKind::Change, 9));
    assert!(!after(TicketEventKind::Comment, 9));

    // Ticket state: absent, written, replaced; `held` lists the workers.
    assert_eq!(store.ticket_state(&source(), &ticket()).unwrap(), None);
    let state = TicketStateRecord {
        worker: Some("worker one".to_owned()),
        worker_since: Some(at(0)),
        flagged: Some("needs a person".to_owned()),
        parked: None,
        stuck: Some("stuck".to_owned()),
    };
    store
        .set_ticket_state(&source(), &ticket(), &state)
        .unwrap();
    assert_eq!(
        store.ticket_state(&source(), &ticket()).unwrap(),
        Some(state.clone())
    );
    store
        .set_ticket_state(
            &source(),
            &other_ticket(),
            &TicketStateRecord {
                worker: Some("worker two".to_owned()),
                ..Default::default()
            },
        )
        .unwrap();
    let free = "01M967SMAK6TGK2GFHE5EBN1R8".parse::<ItemId>().unwrap();
    store
        .set_ticket_state(&source(), &free, &TicketStateRecord::default())
        .unwrap();
    store
        .set_ticket_state(
            &other_source(),
            &free,
            &TicketStateRecord {
                worker: Some("elsewhere".to_owned()),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(
        store.held(&source()).unwrap(),
        vec![
            (ticket(), "worker one".to_owned()),
            (other_ticket(), "worker two".to_owned()),
        ]
    );
    let released = TicketStateRecord {
        parked: Some("parked".to_owned()),
        ..Default::default()
    };
    store
        .set_ticket_state(&source(), &ticket(), &released)
        .unwrap();
    assert_eq!(
        store.ticket_state(&source(), &ticket()).unwrap(),
        Some(released)
    );
    assert_eq!(
        store.held(&source()).unwrap(),
        vec![(other_ticket(), "worker two".to_owned())]
    );
}

// -- the runs (K-6) --

/// The text a ticket's state column holds, as JSON.
fn state_json(store: &FactoryStore, ticket: &ItemId, column: &str) -> serde_json::Value {
    let text: Option<String> = store
        .connection
        .query_row(
            &format!("SELECT {column} FROM ticket_state WHERE ticket = ?1"),
            params![ticket.to_string()],
            |row| row.get(0),
        )
        .unwrap();
    text.map_or(serde_json::Value::Null, |text| {
        serde_json::from_str(&text).unwrap()
    })
}

fn pass() -> GuardPass {
    GuardPass {
        refs: BTreeMap::from([
            ("refs/heads/manyhands/ticket/one".to_owned(), oid(1)),
            ("refs/heads/manyhands/ticket/two".to_owned(), oid(2)),
        ]),
        new_commits: vec![oid(1), oid(3)],
        new_tickets: vec![other_ticket()],
        began: "open".to_owned(),
        status: "review".to_owned(),
    }
}

/// The agent of a worker's last run on a ticket, which a `release` run of a
/// worker `factory.toml` no longer lists takes (ruling 9-7).
#[test]
fn the_last_agent_of_a_worker_on_a_ticket() {
    let dir = tempfile::tempdir().unwrap();
    let store = created(dir.path());
    let agent = |worker: &str| store.last_agent(&source(), &ticket(), worker).unwrap();
    assert_eq!(agent("worker"), None, "no run yet");
    store
        .begin_run(&source(), &ticket(), "agent", "worker", at(0))
        .unwrap();
    store
        .begin_run(&source(), &ticket(), "agent", "other worker", at(1))
        .unwrap();
    store
        .begin_run(&source(), &ticket(), "reviewer", "worker", at(2))
        .unwrap();
    store
        .begin_run(&source(), &other_ticket(), "third", "worker", at(3))
        .unwrap();
    assert_eq!(
        agent("worker"),
        Some("reviewer".to_owned()),
        "the later run"
    );
    assert_eq!(agent("other worker"), Some("agent".to_owned()));
    assert_eq!(agent("nobody"), None);
    assert_eq!(
        store
            .last_agent(&other_source(), &ticket(), "worker")
            .unwrap(),
        None,
        "another repository"
    );
    assert_eq!(
        store
            .last_agent(&source(), &other_ticket(), "worker")
            .unwrap(),
        Some("third".to_owned()),
        "another ticket"
    );
}

/// K-6: each step, end and outcome is stored and read back, with a pass and
/// the refs the run was given; `runs.result` mirrors the outcome; the
/// readers list the runs not ended, in ID order, with their owed writes.
#[test]
fn runs_steps_ends_and_outcomes() {
    let dir = tempfile::tempdir().unwrap();
    let store = created(dir.path());
    let mut wrong = Vec::new();

    // A run: held, at step `holding`, nothing else yet.
    let first = store
        .start_run(&source(), &ticket(), "agent", "Ada", RunKind::Run, at(0))
        .unwrap();
    let progress = store.run_progress(first).unwrap().unwrap();
    if (
        progress.kind,
        progress.step,
        progress.updated_at,
        progress.began_at,
    ) != (RunKind::Run, RunStep::Holding, at(0), at(0))
        || progress.ended.is_some()
        || progress.outcome.is_some()
        || progress.pack_owed
        || progress.given.is_some()
        || progress.pass.is_some()
        || !progress.owed.is_empty()
        || (
            progress.source,
            progress.ticket,
            progress.agent,
            progress.worker,
        ) != (source(), ticket(), "agent".to_owned(), "Ada".to_owned())
    {
        wrong.push("a new run".to_owned());
    }
    let held = store.ticket_state(&source(), &ticket()).unwrap().unwrap();
    if (held.worker.as_deref(), held.worker_since) != (Some("Ada"), Some(at(0))) {
        wrong.push(format!("the hold of a new run: {held:?}"));
    }
    // The run's own row, with its place in the order; a run not ended has
    // not reached the host, so it is no last run.
    if text(
        &store,
        "SELECT id || ' ' || began_sequence || ' ' || COALESCE(ended_at, '-') FROM runs",
    ) != format!("{first} 1 -")
        || store
            .last_run(&source(), &ticket(), "agent")
            .unwrap()
            .is_some()
    {
        wrong.push("the run's own row".to_owned());
    }

    // A release run: step `letting_go`, and it holds nothing new.
    store
        .set_ticket_state(
            &source(),
            &other_ticket(),
            &TicketStateRecord {
                worker: Some("Bob".to_owned()),
                worker_since: Some(at(-5)),
                ..TicketStateRecord::default()
            },
        )
        .unwrap();
    let release = store
        .start_run(
            &source(),
            &other_ticket(),
            "agent",
            "Bob",
            RunKind::Release,
            at(1),
        )
        .unwrap();
    let progress = store.run_progress(release).unwrap().unwrap();
    if (progress.kind, progress.step) != (RunKind::Release, RunStep::LettingGo) {
        wrong.push(format!("a release run: {progress:?}"));
    }
    let kept = store
        .ticket_state(&source(), &other_ticket())
        .unwrap()
        .unwrap();
    if kept.worker_since != Some(at(-5)) {
        wrong.push(format!("a release run keeps the hold as it was: {kept:?}"));
    }

    // Every step is stored and read back, with the time of the step.
    for (n, step) in RunStep::ALL.into_iter().enumerate() {
        let when = at(10 + i128::try_from(n).unwrap());
        store
            .advance(first, step, when, &StepChange::default())
            .unwrap();
        let progress = store.run_progress(first).unwrap().unwrap();
        if (progress.step, progress.updated_at) != (step, when) || progress.ended.is_some() {
            wrong.push(format!("step {}: {progress:?}", step.as_str()));
        }
    }

    // Every end, with the exit status and the host's reason, and every
    // outcome; the result of the run mirrors the outcome.
    let ends = [
        RunEnded::Exited(0),
        RunEnded::Exited(-9),
        RunEnded::Failed("host_unreachable".to_owned()),
        RunEnded::Interrupted,
        RunEnded::NotStarted,
    ];
    for (n, end) in ends.into_iter().enumerate() {
        let run = store
            .start_run(&source(), &ticket(), "ender", "Ada", RunKind::Run, at(20))
            .unwrap();
        let outcome = RunOutcome::ALL[n];
        let when = at(30 + i128::try_from(n).unwrap());
        store
            .advance(
                run,
                RunStep::Ended,
                when,
                &StepChange {
                    ended: Some(end.clone()),
                    outcome: Some(outcome),
                    ..StepChange::default()
                },
            )
            .unwrap();
        let progress = store.run_progress(run).unwrap().unwrap();
        if progress.ended.as_ref() != Some(&end) || progress.outcome != Some(outcome) {
            wrong.push(format!("end {end:?}: {progress:?}"));
        }
        let (ended_at, result): (String, Option<String>) = store
            .connection
            .query_row(
                "SELECT ended_at, result FROM runs WHERE id = ?1",
                params![run],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        if ended_at != super::records::stamp(when).unwrap()
            || result.as_deref() != Some(outcome.as_str())
        {
            wrong.push(format!(
                "the run's own row for {end:?}: {ended_at} {result:?}"
            ));
        }
        let stored: String = store
            .connection
            .query_row(
                "SELECT ended FROM run_progress WHERE run = ?1",
                params![run],
                |row| row.get(0),
            )
            .unwrap();
        let want = [
            "exited:0",
            "exited:-9",
            "failed:host_unreachable",
            "interrupted",
            "not_started",
        ][n];
        if stored != want {
            wrong.push(format!("the end's text: {stored} want {want}"));
        }
    }
    // An outcome with an end that does not fit it is stored as given.
    let sixth = store
        .start_run(&source(), &ticket(), "ender", "Ada", RunKind::Run, at(20))
        .unwrap();
    store
        .advance(
            sixth,
            RunStep::Ended,
            at(40),
            &StepChange {
                ended: Some(RunEnded::Interrupted),
                outcome: Some(RunOutcome::Released),
                ..StepChange::default()
            },
        )
        .unwrap();
    if store.run_progress(sixth).unwrap().unwrap().outcome != Some(RunOutcome::Released) {
        wrong.push("the outcome released".to_owned());
    }

    // A window, the pack owed, the refs given and a pass round-trip, to the
    // nanosecond and to the ref; a field left none keeps what was stored.
    let given = BTreeMap::from([("refs/heads/main".to_owned(), oid(9))]);
    let second = store
        .start_run(&source(), &ticket(), "agent", "Cy", RunKind::Run, at(50))
        .unwrap();
    store
        .advance(
            second,
            RunStep::Passed,
            at(51),
            &StepChange {
                window_began: Some(at(52)),
                window_ended: Some(at(53)),
                pack_owed: Some(true),
                given: Some(given.clone()),
                pass: Some(pass()),
                ..StepChange::default()
            },
        )
        .unwrap();
    store
        .advance(second, RunStep::Published, at(54), &StepChange::default())
        .unwrap();
    let progress = store.run_progress(second).unwrap().unwrap();
    if (
        progress.window_began,
        progress.window_ended,
        progress.pack_owed,
    ) != (Some(at(52)), Some(at(53)), true)
        || progress.given != Some(given)
        || progress.pass != Some(pass())
        || progress.step != RunStep::Published
    {
        wrong.push(format!("window, pack, refs and pass: {progress:?}"));
    }
    store
        .advance(
            second,
            RunStep::Published,
            at(55),
            &StepChange {
                pack_owed: Some(false),
                ..StepChange::default()
            },
        )
        .unwrap();
    if store.run_progress(second).unwrap().unwrap().pack_owed {
        wrong.push("the pack no longer owed".to_owned());
    }
    // An empty pass reads back empty.
    let empty = GuardPass {
        refs: BTreeMap::new(),
        new_commits: vec![],
        new_tickets: vec![],
        began: String::new(),
        status: String::new(),
    };
    store
        .advance(
            second,
            RunStep::Published,
            at(56),
            &StepChange {
                pass: Some(empty.clone()),
                given: Some(BTreeMap::new()),
                ..StepChange::default()
            },
        )
        .unwrap();
    let progress = store.run_progress(second).unwrap().unwrap();
    if progress.pass != Some(empty) || progress.given != Some(BTreeMap::new()) {
        wrong.push(format!("an empty pass: {progress:?}"));
    }

    // The unended runs, in ID order, with their owed writes; an ended one is
    // not listed, and nor is a run from before the migration.
    store
        .begin_run(&source(), &other_ticket(), "old", "Dee", at(60))
        .unwrap();
    store
        .owe(
            release,
            OwedKind::Sync,
            "01M91AM8JV71BNVYGNJHXTCAPR",
            &serde_json::json!({ "ticket": "t" }),
        )
        .unwrap();
    store
        .advance(
            second,
            RunStep::Ended,
            at(61),
            &StepChange {
                ended: Some(RunEnded::Exited(0)),
                ..StepChange::default()
            },
        )
        .unwrap();
    // A run is unended until its step is `ended`, whatever its end says: the
    // end is set at `returned` (and `not_started` before letting go), long
    // before the run is finished. Each of these two has its end set, owes a
    // write and is still listed; `first` stands at step `ended` and is not.
    let returned = store
        .start_run(
            &other_source(),
            &ticket(),
            "agent",
            "Dee",
            RunKind::Run,
            at(62),
        )
        .unwrap();
    store
        .advance(
            returned,
            RunStep::Returned,
            at(63),
            &StepChange {
                ended: Some(RunEnded::Exited(0)),
                window_ended: Some(at(63)),
                ..StepChange::default()
            },
        )
        .unwrap();
    let letting = store
        .start_run(
            &other_source(),
            &other_ticket(),
            "agent",
            "Eve",
            RunKind::Release,
            at(64),
        )
        .unwrap();
    store
        .advance(
            letting,
            RunStep::LettingGo,
            at(65),
            &StepChange {
                ended: Some(RunEnded::NotStarted),
                ..StepChange::default()
            },
        )
        .unwrap();
    for run in [returned, letting] {
        store
            .owe(run, OwedKind::WorkerRecord, "id", &serde_json::json!({}))
            .unwrap();
    }
    let unended = store.unended_runs().unwrap();
    let listed: Vec<i64> = unended.iter().map(|run| run.run).collect();
    if listed != [release, returned, letting] {
        wrong.push(format!(
            "unended runs: {listed:?}, want {:?}",
            [release, returned, letting]
        ));
    }
    let owed: Vec<usize> = unended.iter().map(|run| run.owed.len()).collect();
    if owed != [1, 1, 1]
        || unended[0].owed[0].seq != 1
        || unended[0].owed[0].kind != OwedKind::Sync
        || unended[1].ended != Some(RunEnded::Exited(0))
        || unended[2].ended != Some(RunEnded::NotStarted)
    {
        wrong.push(format!("the owed writes of the unended runs: {owed:?}"));
    }
    // The readers of a ticket and of a worker agree with the list.
    for (label, got, want) in [
        (
            "ticket of a run at returned",
            store
                .ticket_has_unended_run(&other_source(), &ticket())
                .unwrap(),
            true,
        ),
        (
            "ticket of a run at letting_go",
            store
                .ticket_has_unended_run(&other_source(), &other_ticket())
                .unwrap(),
            true,
        ),
        (
            "worker of a run at returned",
            store.worker_has_unended_run("Dee").unwrap(),
            true,
        ),
        (
            "worker of a run at letting_go",
            store.worker_has_unended_run("Eve").unwrap(),
            true,
        ),
        (
            "ticket of a run at step ended",
            store.ticket_has_unended_run(&source(), &ticket()).unwrap(),
            false,
        ),
    ] {
        if got != want {
            wrong.push(format!("{label}: got {got}, want {want}"));
        }
    }
    // Held tickets of a worker, across repositories.
    store
        .update_ticket_state(
            &other_source(),
            &ticket(),
            &TicketChange::Hold {
                worker: "Ada".to_owned(),
                since: at(70),
            },
        )
        .unwrap();
    // Cy's run took the ticket of `source` from Ada.
    store
        .update_ticket_state(
            &other_source(),
            &other_ticket(),
            &TicketChange::Hold {
                worker: "Ada".to_owned(),
                since: at(71),
            },
        )
        .unwrap();
    let held = store.held_tickets("Ada").unwrap();
    if held != [(other_source(), ticket()), (other_source(), other_ticket())]
        || store.held_tickets("Cy").unwrap() != [(source(), ticket())]
    {
        wrong.push(format!("held tickets of Ada: {held:?}"));
    }
    if !store.held_tickets("Nobody").unwrap().is_empty() {
        wrong.push("held tickets of nobody".to_owned());
    }
    // A run that does not exist cannot be advanced or read.
    if store
        .advance(999, RunStep::Ended, at(80), &StepChange::default())
        .is_ok()
        || store.run_progress(999).unwrap().is_some()
    {
        wrong.push("a run that does not exist".to_owned());
    }
    assert!(
        wrong.is_empty(),
        "{} rows wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

fn count(store: &FactoryStore, table: &str) -> i64 {
    number(store, &format!("SELECT COUNT(*) FROM {table}"))
}

/// K-6: a write is owed before it is sent and paid after, and kept; a step
/// writes its change, the ticket's state, the pass and its records all or,
/// when one part fails, none.
#[test]
fn owed_writes_and_atomic_steps() {
    let dir = tempfile::tempdir().unwrap();
    let store = created(dir.path());
    let mut wrong = Vec::new();
    let run = store
        .start_run(&source(), &ticket(), "agent", "Ada", RunKind::Run, at(0))
        .unwrap();

    // Owe, then pay: the row stays, paid; the others stay owed.
    let arguments = serde_json::json!({
        "ticket": ticket().to_string(),
        "from": "a",
        "to": "b",
        "merges": ["m"],
    });
    let sync = store
        .owe(
            run,
            OwedKind::Sync,
            "01M91AM8JV71BNVYGNJHXTCAPR",
            &serde_json::json!({ "ticket": "t" }),
        )
        .unwrap();
    let record = store
        .owe(
            run,
            OwedKind::WorkerRecord,
            "01M999J875TP4688RBGRS8NT7W",
            &serde_json::json!({ "ticket": "t", "value": { "worker": "Ada", "since": "s" } }),
        )
        .unwrap();
    let bring = store
        .owe(run, OwedKind::BringIn, "operation-id", &arguments)
        .unwrap();
    if (sync, record, bring) != (1, 2, 3) {
        wrong.push(format!(
            "the sequence of owed writes: {sync} {record} {bring}"
        ));
    }
    store.paid(run, record, at(1)).unwrap();
    store.paid(run, record, at(2)).unwrap();
    let owed = store.run_progress(run).unwrap().unwrap().owed;
    let paid: Vec<Option<OffsetDateTime>> = owed.iter().map(|write| write.paid_at).collect();
    if paid != [None, Some(at(1)), None]
        || owed[2].arguments != arguments
        || owed[2].id != "operation-id"
        || owed[2].kind != OwedKind::BringIn
        || owed[1].kind != OwedKind::WorkerRecord
    {
        wrong.push(format!("owed writes: {owed:?}"));
    }
    if count(&store, "run_owed") != 3 {
        wrong.push("a paid write is kept".to_owned());
    }
    if store.paid(run, 99, at(3)).is_ok()
        || store
            .owe(999, OwedKind::Sync, "x", &serde_json::json!({}))
            .is_ok()
    {
        wrong.push("a write owed by or paid to nothing".to_owned());
    }

    // A step with a flag, a park, a hold or a release, and a pass's records.
    let flag = TicketFlag {
        run,
        rule: "3".to_owned(),
        reason: "ref_outside_ticket".to_owned(),
        subject: Some(FlagSubject::Commit(oid(7))),
    };
    let comment: ItemId = "01M999J972RWMFD8Y3J9GHES7D".parse().unwrap();
    let new_ticket_comment: ItemId = "01M967SNG0AHFBB202NQJX61R6".parse().unwrap();
    store
        .advance(
            run,
            RunStep::Refused,
            at(10),
            &StepChange {
                ended: Some(RunEnded::Exited(0)),
                outcome: Some(RunOutcome::Refused),
                ticket: vec![TicketChange::Flag(flag), TicketChange::Release],
                records: Some(PassRecords::of(
                    &pass(),
                    vec![
                        (ticket(), vec![comment.clone()]),
                        (other_ticket(), vec![new_ticket_comment.clone()]),
                    ],
                )),
                pass: Some(pass()),
                ..StepChange::default()
            },
        )
        .unwrap();
    let state = store.ticket_state(&source(), &ticket()).unwrap().unwrap();
    if state.worker.is_some() || state.worker_since.is_some() || state.parked.is_some() {
        wrong.push(format!("a released flagged ticket: {state:?}"));
    }
    let want = serde_json::json!({
        "run": run, "rule": "3", "reason": "ref_outside_ticket",
        "subject": { "commit": oid(7).to_string() },
    });
    if state_json(&store, &ticket(), "flagged") != want {
        wrong.push(format!(
            "flagged: {}",
            state_json(&store, &ticket(), "flagged")
        ));
    }
    let snapshot = RecordsSnapshot::load(&store, &source()).unwrap();
    if !snapshot.published_by_factory(oid(1)) || !snapshot.published_by_factory(oid(3)) {
        wrong.push("the commits of the pass are recorded".to_owned());
    }
    if count(&store, "published_comments") != 2
        || number(
            &store,
            "SELECT COUNT(*) FROM published_commits WHERE began = 'open'",
        ) != 2
    {
        wrong.push("the records of the pass".to_owned());
    }

    // The other subjects and a park and a hold, each on its own ticket.
    for (n, subject, key) in [
        (1, Some(FlagSubject::Object(oid(5))), "object"),
        (2, Some(FlagSubject::Path("docs/a.md".to_owned())), "path"),
        (3, Some(FlagSubject::Ref("refs/heads/x".to_owned())), "ref"),
        (4, None, "none"),
    ] {
        let other: ItemId = format!("01M91AM8JV71BNVYGNJHXTCAP{n}").parse().unwrap();
        store
            .update_ticket_state(
                &source(),
                &other,
                &TicketChange::Flag(TicketFlag {
                    run,
                    rule: "exchange".to_owned(),
                    reason: "r".to_owned(),
                    subject: subject.clone(),
                }),
            )
            .unwrap();
        let got = state_json(&store, &other, "flagged");
        let expected = match key {
            "none" => serde_json::Value::Null,
            "object" => serde_json::json!({ "object": oid(5).to_string() }),
            "path" => serde_json::json!({ "path": "docs/a.md" }),
            _ => serde_json::json!({ "ref": "refs/heads/x" }),
        };
        if got["subject"] != expected || got["rule"] != "exchange" {
            wrong.push(format!("a flag with subject {key}: {got}"));
        }
    }
    store
        .update_ticket_state(
            &source(),
            &other_ticket(),
            &TicketChange::Park(TicketPark {
                run,
                reason: "stalled".to_owned(),
                path: Some("a/b".to_owned()),
            }),
        )
        .unwrap();
    store
        .update_ticket_state(
            &source(),
            &other_ticket(),
            &TicketChange::Hold {
                worker: "Bob".to_owned(),
                since: at(11),
            },
        )
        .unwrap();
    // A read-modify-write: the hold keeps the park, and the park its text.
    let state = store
        .ticket_state(&source(), &other_ticket())
        .unwrap()
        .unwrap();
    if state.worker.as_deref() != Some("Bob")
        || state_json(&store, &other_ticket(), "parked")
            != serde_json::json!({ "run": run, "reason": "stalled", "path": "a/b" })
    {
        wrong.push(format!("a hold after a park: {state:?}"));
    }

    // A failing part leaves nothing: the records fail, so the step, the end,
    // the ticket's state and the commits written before them are not.
    let doomed = store
        .start_run(
            &other_source(),
            &other_ticket(),
            "agent",
            "Cy",
            RunKind::Run,
            at(20),
        )
        .unwrap();
    store
        .connection
        .execute_batch(
            "CREATE TRIGGER no_comments BEFORE INSERT ON published_comments
             BEGIN SELECT RAISE(ABORT, 'no'); END;",
        )
        .unwrap();
    let before = store.run_progress(doomed).unwrap().unwrap();
    let commits_before = count(&store, "published_commits");
    let attempt = StepChange {
        ended: Some(RunEnded::Exited(1)),
        outcome: Some(RunOutcome::Published),
        pack_owed: Some(true),
        pass: Some(pass()),
        ticket: vec![TicketChange::Park(TicketPark {
            run: doomed,
            reason: "p".to_owned(),
            path: None,
        })],
        records: Some(PassRecords {
            commits: vec![oid(8)],
            began: Some("open".to_owned()),
            comments: vec![(other_ticket(), vec![comment.clone()])],
        }),
        ..StepChange::default()
    };
    if store
        .advance(doomed, RunStep::Published, at(21), &attempt)
        .is_ok()
    {
        wrong.push("a failing part fails the step".to_owned());
    }
    let after = store.run_progress(doomed).unwrap().unwrap();
    let state = store
        .ticket_state(&other_source(), &other_ticket())
        .unwrap()
        .unwrap();
    if after != before
        || state.parked.is_some()
        || count(&store, "published_commits") != commits_before
    {
        wrong.push(format!("a failed step left something: {after:?} {state:?}"));
    }
    let ended_at: Option<String> = store
        .connection
        .query_row(
            "SELECT ended_at FROM runs WHERE id = ?1",
            params![doomed],
            |row| row.get(0),
        )
        .unwrap();
    if ended_at.is_some() {
        wrong.push("a failed step left the run ended".to_owned());
    }
    // Without the failing part the same step writes.
    store
        .connection
        .execute_batch("DROP TRIGGER no_comments;")
        .unwrap();
    store
        .advance(doomed, RunStep::Published, at(21), &attempt)
        .unwrap();
    let after = store.run_progress(doomed).unwrap().unwrap();
    if after.step != RunStep::Published
        || !after.pack_owed
        || store
            .ticket_state(&other_source(), &other_ticket())
            .unwrap()
            .unwrap()
            .parked
            .is_none()
        || count(&store, "published_commits") != commits_before + 1
    {
        wrong.push(format!("the step once the part works: {after:?}"));
    }
    assert!(
        wrong.is_empty(),
        "{} rows wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

/// R-6: a store with Cycle 06's two migrations and a run gains the two tables
/// once and its rows stay as they were; the readers of a store that is not
/// migrated answer empty.
#[test]
fn the_runs_migration_upgrades_cycle_06s_store() {
    let dir = tempfile::tempdir().unwrap();
    let old = || {
        let connection = Connection::open(dir.path().join("store.sqlite3")).unwrap();
        connection.execute_batch(CYCLE_04_SQL).unwrap();
        connection.execute_batch(DISPATCHER_SQL).unwrap();
        connection
    };
    {
        let connection = old();
        connection
            .execute(
                "INSERT INTO runs (id, source, ticket, agent, worker, began_at, began_sequence, ended_at, result)
                 VALUES (7, ?1, ?2, 'agent', 'Ada', '2027-01-01T00:00:00.000000000Z', 3,
                         '2027-01-01T00:01:00.000000000Z', 'published')",
                params![source().as_str(), ticket().to_string()],
            )
            .unwrap();
        connection
            .execute(
                "INSERT INTO ticket_state (source, ticket, worker, worker_since)
                 VALUES (?1, ?2, 'Ada', '2027-01-01T00:00:00.000000000Z')",
                params![source().as_str(), ticket().to_string()],
            )
            .unwrap();
    }
    // Opened and never migrated: every reader of the new tables is empty.
    let unmigrated = FactoryStore::open_existing(dir.path()).unwrap().unwrap();
    assert_runs_readers_empty(&unmigrated);
    assert_eq!(
        unmigrated.held_tickets("Ada").unwrap(),
        [(source(), ticket())]
    );
    // The old run still reads, as a run from before the migration.
    assert_eq!(
        unmigrated
            .last_run(&source(), &ticket(), "agent")
            .unwrap()
            .unwrap()
            .id,
        7
    );
    drop(unmigrated);

    let store = created(dir.path());
    assert_eq!(
        text(
            &store,
            "SELECT group_concat(name, ',') FROM (SELECT name FROM store_migrations ORDER BY name)"
        ),
        "definition_approvals,dispatcher,harnesses,login_refusals,rails,runs"
    );
    for table in ["run_progress", "run_owed"] {
        assert_eq!(
            number(
                &store,
                &format!(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = '{table}'"
                )
            ),
            1,
            "{table}"
        );
        assert_eq!(count(&store, table), 0, "{table}");
    }
    assert_eq!(
        text(
            &store,
            "SELECT id || '|' || ticket || '|' || began_sequence || '|' || ended_at || '|' || result FROM runs"
        ),
        format!("7|{}|3|2027-01-01T00:01:00.000000000Z|published", ticket())
    );
    assert_eq!(store.held_tickets("Ada").unwrap(), [(source(), ticket())]);
    assert!(store.unended_runs().unwrap().is_empty());
    assert!(!store.ticket_has_unended_run(&source(), &ticket()).unwrap());
    assert!(!store.worker_has_unended_run("Ada").unwrap());
    // The old run, with no progress, is no run that is not ended.
    store
        .start_run(
            &source(),
            &other_ticket(),
            "agent",
            "Ada",
            RunKind::Run,
            at(0),
        )
        .unwrap();
    assert!(store.worker_has_unended_run("Ada").unwrap());
    assert!(
        store
            .ticket_has_unended_run(&source(), &other_ticket())
            .unwrap()
    );
    assert!(!store.ticket_has_unended_run(&source(), &ticket()).unwrap());
    assert!(!store.worker_has_unended_run("Bob").unwrap());

    // Opening again applies nothing twice and changes no row.
    drop(store);
    let again = created(dir.path());
    assert_eq!(count(&again, "store_migrations"), 6);
    assert_eq!(count(&again, "runs"), 2);
    assert_eq!(count(&again, "run_progress"), 1);

    // A bare store reads as empty too.
    let bare = tempfile::tempdir().unwrap();
    drop(Connection::open(bare.path().join("store.sqlite3")).unwrap());
    let bare = FactoryStore::open_existing(bare.path()).unwrap().unwrap();
    assert_runs_readers_empty(&bare);
    assert_eq!(bare.held_tickets("Ada").unwrap(), vec![]);
}

/// Every reader of the runs' tables answers empty.
fn assert_runs_readers_empty(store: &FactoryStore) {
    assert_eq!(store.run_progress(7).unwrap(), None);
    assert_eq!(store.unended_runs().unwrap(), vec![]);
    assert!(!store.ticket_has_unended_run(&source(), &ticket()).unwrap());
    assert!(!store.worker_has_unended_run("Ada").unwrap());
}

// Cycle 06c, Task 3: the `rails` migration and its records.

fn third_ticket() -> ItemId {
    "01M9BTJTH2JDEB6X5H54W11P45".parse().unwrap()
}

/// Whether `sql` is refused by the store (a CHECK, a trigger, a missing row).
fn refused(store: &FactoryStore, sql: &str) -> bool {
    store.connection.execute_batch(sql).is_err()
}

/// A fresh run of `kind` on `ticket` of `source` ended with `end`, `outcome`
/// and `reached`, at the second `when`; the run's ID.
#[allow(clippy::too_many_arguments)]
fn ended_run(
    store: &FactoryStore,
    source: &RepositoryUrl,
    ticket: &ItemId,
    kind: RunKind,
    worker: &str,
    end: RunEnded,
    outcome: Option<RunOutcome>,
    reached: bool,
    when: i128,
) -> i64 {
    let run = store
        .start_run(source, ticket, "agent", worker, kind, at(when))
        .unwrap();
    store
        .advance(
            run,
            RunStep::Ended,
            at(when + 1),
            &StepChange {
                ended: Some(end),
                outcome,
                reached_host: Some(reached),
                ..StepChange::default()
            },
        )
        .unwrap();
    run
}

fn owed_notice(subject: &str, audience: Audience, detail: Option<&str>, when: i128) -> OwedNotice {
    OwedNotice {
        subject: subject.to_owned(),
        source: source(),
        ticket: ticket(),
        audience,
        reason: "notify".to_owned(),
        detail: detail.map(str::to_owned),
        created_at: at(when),
    }
}

/// K-3: a store at Cycle 06b's `runs` migration, with a row in each table the
/// `rails` migration rebuilds, migrates once; every row is kept, the notices
/// read as the operator's, and `reached_host` follows Cycle 06b's ruling 5-1
/// for ended runs, except that `failed:harness_failed` did not reach the host
/// (R-35, merge item 8) and is 1 for an unended run at `running` or later. A
/// store not yet migrated reads as holding none of this Cycle's records.
#[test]
fn the_rails_migration_upgrades_cycle_06bs_store() {
    let dir = tempfile::tempdir().unwrap();
    // The end, the step and whether the run reached the host.
    let old_runs: [(Option<&str>, &str, bool); 13] = [
        (Some("exited:0"), "returned", true),
        (Some("exited:-9"), "ended", true),
        (Some("interrupted"), "ended", true),
        (Some("failed:harness_failed"), "ended", false),
        (Some("failed:pack_failed"), "ended", true),
        (Some("failed:prepare_failed"), "ended", false),
        (Some("failed:not_this_run"), "ended", false),
        (Some("failed:host_unreachable"), "letting_go", false),
        (Some("not_started"), "letting_go", false),
        (None, "holding", false),
        (None, "started", false),
        (None, "running", true),
        (None, "integrated", true),
    ];
    let stamped = "2027-01-01T00:00:00.000000000Z";
    {
        let connection = Connection::open(dir.path().join("store.sqlite3")).unwrap();
        connection.execute_batch(CYCLE_04_SQL).unwrap();
        connection.execute_batch(DISPATCHER_SQL).unwrap();
        connection.execute_batch(RUNS_SQL).unwrap();
        for (n, (ended, step, _)) in old_runs.iter().enumerate() {
            let run = i64::try_from(n).unwrap() + 1;
            connection
                .execute(
                    "INSERT INTO runs (id, source, ticket, agent, worker, began_at, began_sequence)
                     VALUES (?1, ?2, ?3, 'agent', 'Ada', ?4, ?1)",
                    params![run, source().as_str(), ticket().to_string(), stamped],
                )
                .unwrap();
            connection
                .execute(
                    "INSERT INTO run_progress (run, kind, step, ended, pack_owed, updated_at)
                     VALUES (?1, 'run', ?2, ?3, 1, ?4)",
                    params![run, step, ended, stamped],
                )
                .unwrap();
        }
        connection
            .execute(
                "INSERT INTO run_owed (run, seq, kind, id, arguments)
                 VALUES (1, 1, 'sync', 'request', '{\"ticket\":\"t\"}')",
                [],
            )
            .unwrap();
        connection
            .execute(
                "INSERT INTO notices_told (subject, reason, told_at)
                 VALUES ('flag:a', 'flagged', ?1), ('park:b', 'conflict', ?1)",
                params![stamped],
            )
            .unwrap();
        connection
            .execute(
                "INSERT INTO ticket_state (source, ticket, worker, worker_since, flagged, parked, stuck)
                 VALUES (?1, ?2, 'Ada', ?3, 'f', 'p', 's')",
                params![source().as_str(), ticket().to_string(), stamped],
            )
            .unwrap();
    }

    // Not migrated: Cycle 06b's records read as they were, and none of this
    // Cycle's records exist; nothing is written.
    let unmigrated = FactoryStore::open_existing(dir.path()).unwrap().unwrap();
    assert_eq!(
        unmigrated.told_all().unwrap(),
        [
            ("flag:a".to_owned(), "flagged".to_owned()),
            ("park:b".to_owned(), "conflict".to_owned())
        ]
    );
    assert_eq!(
        unmigrated.told("flag:a").unwrap().as_deref(),
        Some("flagged")
    );
    assert_eq!(
        unmigrated.told_to("flag:a", "operator").unwrap().as_deref(),
        Some("flagged")
    );
    assert_eq!(unmigrated.told_to("flag:a", "person:ada").unwrap(), None);
    assert_eq!(
        unmigrated.told_with_recipients().unwrap()[0],
        (
            "flag:a".to_owned(),
            "operator".to_owned(),
            "flagged".to_owned()
        )
    );
    let old = unmigrated.run_progress(1).unwrap().unwrap();
    assert_eq!(
        (old.action, old.ending, old.reached_host),
        (None, None, false)
    );
    assert_eq!(
        unmigrated
            .ticket_runs(&source(), &ticket(), 100)
            .unwrap()
            .len(),
        13
    );
    assert_eq!(unmigrated.owed_notices().unwrap(), vec![]);
    assert_eq!(unmigrated.take_clear_requests().unwrap(), vec![]);
    assert_eq!(unmigrated.pending_clears().unwrap(), vec![]);
    assert_eq!(unmigrated.backoffs(at(0)).unwrap(), vec![]);
    assert_eq!(
        unmigrated.counts(&source(), &ticket()).unwrap(),
        TicketCounts::default()
    );
    assert_eq!(
        unmigrated
            .notice_order(&[("a".to_owned(), "operator".to_owned())])
            .unwrap(),
        [("a".to_owned(), "operator".to_owned())]
    );
    assert_eq!(unmigrated.find_ticket(&ticket()).unwrap(), [source()]);
    drop(unmigrated);

    let store = created(dir.path());
    assert_eq!(
        text(
            &store,
            "SELECT group_concat(name, ',') FROM (SELECT name FROM store_migrations ORDER BY name)"
        ),
        "definition_approvals,dispatcher,harnesses,login_refusals,rails,runs"
    );
    // Every row is kept, with the new columns null and `reached_host` as ruled.
    assert_eq!(count(&store, "run_progress"), 13);
    assert_eq!(
        count(
            &store,
            "run_progress WHERE action IS NOT NULL OR ending IS NOT NULL"
        ),
        0
    );
    let mut wrong = Vec::new();
    for (n, (ended, step, reached)) in old_runs.iter().enumerate() {
        let run = i64::try_from(n).unwrap() + 1;
        let progress = store.run_progress(run).unwrap().unwrap();
        if progress.reached_host != *reached
            || progress.step.as_str() != *step
            || progress.ended.as_ref().map(RunEnded::to_text).as_deref() != *ended
            || progress.kind != RunKind::Run
            || !progress.pack_owed
            || progress.updated_at.unix_timestamp() != 1_798_761_600
            || progress.action.is_some()
            || progress.ending.is_some()
        {
            wrong.push(format!("run {run}: {progress:?}"));
        }
        // An ended run's flag is what its end says, as the new runs' are.
        if let Some(end) = &progress.ended
            && end.reached_host() != *reached
        {
            wrong.push(format!("run {run}: the end {end:?} does not match"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    let owed = &store.run_progress(1).unwrap().unwrap().owed;
    assert_eq!(owed.len(), 1);
    assert_eq!(
        (owed[0].kind, owed[0].id.as_str(), owed[0].paid_at),
        (OwedKind::Sync, "request", None)
    );
    let held = store.ticket_state(&source(), &ticket()).unwrap().unwrap();
    assert_eq!(
        (
            held.worker.as_deref(),
            held.flagged.as_deref(),
            held.parked.as_deref(),
            held.stuck.as_deref()
        ),
        (Some("Ada"), Some("f"), Some("p"), Some("s"))
    );

    // Cycle 06b's notices are the operator's; `tell`, `told` and `untell` go on
    // working on them.
    assert_eq!(
        text(&store, "SELECT group_concat(recipient) FROM notices_told"),
        "operator,operator"
    );
    assert_eq!(
        store.told_all().unwrap(),
        [
            ("flag:a".to_owned(), "flagged".to_owned()),
            ("park:b".to_owned(), "conflict".to_owned())
        ]
    );
    assert_eq!(store.told("flag:a").unwrap().as_deref(), Some("flagged"));
    assert_eq!(
        store.told_to("flag:a", "operator").unwrap().as_deref(),
        Some("flagged")
    );
    store.tell("flag:a", "flagged again", at(1)).unwrap();
    assert_eq!(count(&store, "notices_told"), 2);
    assert_eq!(
        store.told("flag:a").unwrap().as_deref(),
        Some("flagged again")
    );
    store.untell("park:b").unwrap();
    assert_eq!(store.told("park:b").unwrap(), None);
    assert_eq!(count(&store, "notices_told"), 1);

    // This Cycle's tables start empty.
    for table in [
        "notice_outbox",
        "notice_attempts",
        "worker_backoffs",
        "clear_requests",
        "ticket_counts",
        "park_resolutions",
    ] {
        assert_eq!(count(&store, table), 0, "{table}");
    }

    // A second open migrates nothing: a row changed by hand is not
    // recomputed.
    store
        .connection
        .execute("UPDATE run_progress SET reached_host = 0 WHERE run = 1", [])
        .unwrap();
    drop(store);
    let again = created(dir.path());
    assert_eq!(count(&again, "store_migrations"), 6);
    assert_eq!(count(&again, "run_progress"), 13);
    assert!(!again.run_progress(1).unwrap().unwrap().reached_host);
    assert!(again.run_progress(2).unwrap().unwrap().reached_host);
    assert_eq!(count(&again, "notices_told"), 1);
}

/// K-3, Part C: each new step, kind, outcome, owed kind, end, action and ending
/// is written and read back, and a text the store never writes is refused by
/// its CHECK.
#[test]
fn the_new_steps_kinds_and_ends_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let store = created(dir.path());
    let mut wrong = Vec::new();

    // The new steps, each with its time.
    let run = store
        .start_run(&source(), &ticket(), "agent", "Ada", RunKind::Run, at(0))
        .unwrap();
    for (n, step) in [RunStep::Acting, RunStep::Clearing].into_iter().enumerate() {
        let when = at(1 + i128::try_from(n).unwrap());
        store
            .advance(run, step, when, &StepChange::default())
            .unwrap();
        let progress = store.run_progress(run).unwrap().unwrap();
        if (progress.step, progress.updated_at) != (step, when) {
            wrong.push(format!("step {}: {progress:?}", step.as_str()));
        }
    }

    // The clear kind: no worker, no hold, begun at `clearing`; its outcome
    // `cleared` is mirrored by the run's result.
    let clear = store
        .start_run(&source(), &other_ticket(), "", "", RunKind::Clear, at(5))
        .unwrap();
    let progress = store.run_progress(clear).unwrap().unwrap();
    if (progress.kind, progress.step, progress.worker.as_str())
        != (RunKind::Clear, RunStep::Clearing, "")
        || store
            .ticket_state(&source(), &other_ticket())
            .unwrap()
            .is_some()
    {
        wrong.push(format!("a clear run: {progress:?}"));
    }
    store
        .advance(
            clear,
            RunStep::Ended,
            at(6),
            &StepChange {
                ended: Some(RunEnded::Exited(0)),
                outcome: Some(RunOutcome::Cleared),
                ..StepChange::default()
            },
        )
        .unwrap();
    if store.run_progress(clear).unwrap().unwrap().outcome != Some(RunOutcome::Cleared)
        || text(
            &store,
            &format!("SELECT result FROM runs WHERE id = {clear}"),
        ) != "cleared"
    {
        wrong.push("the outcome cleared".to_owned());
    }

    // The new ends, by their texts.
    for (end, want) in [
        (RunEnded::TimedOut, "timed_out"),
        (RunEnded::Stopped, "stopped"),
        (RunEnded::RateLimited, "rate_limited"),
    ] {
        let run = ended_run(
            &store,
            &source(),
            &third_ticket(),
            RunKind::Run,
            "Ada",
            end.clone(),
            Some(RunOutcome::NoChange),
            true,
            20,
        );
        let stored = text(
            &store,
            &format!("SELECT ended FROM run_progress WHERE run = {run}"),
        );
        let progress = store.run_progress(run).unwrap().unwrap();
        if stored != want || progress.ended.as_ref() != Some(&end) {
            wrong.push(format!("end {end:?}: {stored} {progress:?}"));
        }
    }

    // The close's owed write.
    let seq = store
        .owe(
            run,
            OwedKind::Close,
            "request",
            &serde_json::json!({ "ticket": "t" }),
        )
        .unwrap();
    let owed = &store.run_progress(run).unwrap().unwrap().owed;
    if owed.len() != 1 || (owed[0].seq, owed[0].kind) != (seq, OwedKind::Close) {
        wrong.push(format!("an owed close: {owed:?}"));
    }

    // The ending: each is written; a step with none leaves it.
    for ending in Ending::ALL {
        store
            .advance(
                run,
                RunStep::Running,
                at(30),
                &StepChange {
                    ending: Some(ending),
                    ..StepChange::default()
                },
            )
            .unwrap();
        store
            .advance(run, RunStep::Running, at(31), &StepChange::default())
            .unwrap();
        let stored = text(
            &store,
            &format!("SELECT ending FROM run_progress WHERE run = {run}"),
        );
        if store.run_progress(run).unwrap().unwrap().ending != Some(ending)
            || stored != ending.as_str()
        {
            wrong.push(format!("the ending {ending:?}: {stored}"));
        }
    }

    // Whether the run reached the host: written with the end, kept by a step
    // that says nothing.
    for reached in [true, false] {
        store
            .advance(
                run,
                RunStep::Running,
                at(32),
                &StepChange {
                    reached_host: Some(reached),
                    ..StepChange::default()
                },
            )
            .unwrap();
        store
            .advance(run, RunStep::Running, at(33), &StepChange::default())
            .unwrap();
        if store.run_progress(run).unwrap().unwrap().reached_host != reached {
            wrong.push(format!("reached_host {reached}"));
        }
    }

    // Every action of a run, with and without a result, a reason and a
    // cleanup, and the clear run's.
    let mut actions = Vec::new();
    for action in Action::ALL {
        actions.push(RunAction::Act {
            action,
            result: None,
            reason: None,
            cleanup: None,
        });
        for result in ActionResult::ALL {
            actions.push(RunAction::Act {
                action,
                result: Some(result),
                reason: Some("remote_branch_deleted".to_owned()),
                cleanup: Some("cleanup_pending".to_owned()),
            });
        }
    }
    actions.push(RunAction::Clear {
        request: 4,
        done: vec![],
        result: None,
    });
    actions.push(RunAction::Clear {
        request: 4,
        done: ClearPart::ALL.to_vec(),
        result: Some("cleared".to_owned()),
    });
    for action in actions {
        store
            .advance(
                run,
                RunStep::Acting,
                at(40),
                &StepChange {
                    action: Some(action.clone()),
                    ..StepChange::default()
                },
            )
            .unwrap();
        let progress = store.run_progress(run).unwrap().unwrap();
        if progress.action.as_ref() != Some(&action) {
            wrong.push(format!("the action {action:?}: {:?}", progress.action));
        }
    }
    // The text is the JSON of Part C.
    let stored = |run: i64| -> serde_json::Value {
        serde_json::from_str(&text(
            &store,
            &format!("SELECT action FROM run_progress WHERE run = {run}"),
        ))
        .unwrap()
    };
    if stored(run)
        != serde_json::json!({
            "action": "clear", "request": 4,
            "done": ["flag", "park", "stuck", "run"], "result": "cleared"
        })
    {
        wrong.push(format!("the clear action's JSON: {}", stored(run)));
    }
    store
        .advance(
            run,
            RunStep::Acting,
            at(41),
            &StepChange {
                action: Some(RunAction::Act {
                    action: Action::Close,
                    result: Some(ActionResult::ClosedElsewhere),
                    reason: None,
                    cleanup: None,
                }),
                ..StepChange::default()
            },
        )
        .unwrap();
    if stored(run)
        != serde_json::json!({
            "action": "close", "result": "closed_elsewhere", "reason": null, "cleanup": null
        })
    {
        wrong.push(format!("the act action's JSON: {}", stored(run)));
    }
    // A step with no action leaves it.
    store
        .advance(run, RunStep::Acting, at(42), &StepChange::default())
        .unwrap();
    if store.run_progress(run).unwrap().unwrap().action.is_none() {
        wrong.push("a step with no action kept it".to_owned());
    }

    // Unknown texts are refused by their CHECKs.
    for (label, sql) in [
        (
            "step",
            format!("UPDATE run_progress SET step = 'bogus' WHERE run = {run}"),
        ),
        (
            "kind",
            format!("UPDATE run_progress SET kind = 'bogus' WHERE run = {run}"),
        ),
        (
            "outcome",
            format!("UPDATE run_progress SET outcome = 'bogus' WHERE run = {run}"),
        ),
        (
            "ending",
            format!("UPDATE run_progress SET ending = 'bogus' WHERE run = {run}"),
        ),
        (
            "reached_host",
            format!("UPDATE run_progress SET reached_host = 2 WHERE run = {run}"),
        ),
        (
            "owed kind",
            format!(
                "INSERT INTO run_owed (run, seq, kind, id, arguments) VALUES ({run}, 9, 'bogus', 'x', '{{}}')"
            ),
        ),
        (
            "audience",
            "INSERT INTO notice_outbox (subject, source, ticket, audience, reason, created_at)
             VALUES ('s', 'x', 'y', 'bogus', 'r', 'now')"
                .to_owned(),
        ),
    ] {
        if !refused(&store, &sql) {
            wrong.push(format!("an unknown {label} was stored"));
        }
    }
    // The texts it does write are not refused.
    for sql in [
        format!(
            "UPDATE run_progress SET step = 'clearing', kind = 'clear', outcome = 'cleared', ending = 'stopped', reached_host = 1 WHERE run = {run}"
        ),
        format!(
            "INSERT INTO run_owed (run, seq, kind, id, arguments) VALUES ({run}, 9, 'close', 'x', '{{}}')"
        ),
    ] {
        if refused(&store, &sql) {
            wrong.push(format!("the store refused {sql}"));
        }
    }
    // An action the store never writes is not read.
    for bad in [
        "not json",
        r#"{"action":"bogus"}"#,
        r#"{"action":"close","result":"bogus","reason":null,"cleanup":null}"#,
        r#"{"action":"clear","request":1,"done":["bogus"],"result":null}"#,
        r#"{"action":"close","result":null,"reason":1,"cleanup":null}"#,
    ] {
        store
            .connection
            .execute(
                "UPDATE run_progress SET action = ?2 WHERE run = ?1",
                params![run, bad],
            )
            .unwrap();
        if !matches!(store.run_progress(run), Err(FactoryStoreError::Corrupt(_))) {
            wrong.push(format!("the action {bad} was read"));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} rows wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

/// R-10: a notice is told per recipient; `told_all` and `untell` keep to the
/// operator's rows, `untell_all` forgets every recipient's, and a notice told
/// with `finished` leaves the outbox in the same transaction.
#[test]
fn notices_are_told_per_recipient() {
    let dir = tempfile::tempdir().unwrap();
    let store = created(dir.path());
    let person = "person:ada@example.org";

    store
        .notice_told("flag:x", "operator", "flagged", at(1), false)
        .unwrap();
    store
        .notice_told("flag:x", person, "flagged", at(2), false)
        .unwrap();
    store
        .notice_told("park:y", person, "conflict", at(3), false)
        .unwrap();
    assert_eq!(
        store.told_to("flag:x", "operator").unwrap().as_deref(),
        Some("flagged")
    );
    assert_eq!(
        store.told_to("flag:x", person).unwrap().as_deref(),
        Some("flagged")
    );
    assert_eq!(
        store.told_to("flag:x", "person:bob@example.org").unwrap(),
        None
    );
    assert_eq!(store.told_to("other", "operator").unwrap(), None);
    // The operator's rows alone answer `told` and `told_all`.
    assert_eq!(store.told("flag:x").unwrap().as_deref(), Some("flagged"));
    assert_eq!(store.told("park:y").unwrap(), None);
    assert_eq!(
        store.told_all().unwrap(),
        [("flag:x".to_owned(), "flagged".to_owned())]
    );
    assert_eq!(
        store.told_with_recipients().unwrap(),
        [
            (
                "flag:x".to_owned(),
                "operator".to_owned(),
                "flagged".to_owned()
            ),
            ("flag:x".to_owned(), person.to_owned(), "flagged".to_owned()),
            (
                "park:y".to_owned(),
                person.to_owned(),
                "conflict".to_owned()
            ),
        ]
    );
    // Each recipient's reason is its own, and the time is the telling's.
    store
        .notice_told("flag:x", person, "flagged again", at(4), false)
        .unwrap();
    assert_eq!(
        store.told_to("flag:x", "operator").unwrap().as_deref(),
        Some("flagged")
    );
    assert_eq!(
        store.told_to("flag:x", person).unwrap().as_deref(),
        Some("flagged again")
    );
    assert_eq!(
        text(
            &store,
            "SELECT told_at FROM notices_told WHERE recipient LIKE 'person:%' AND subject = 'flag:x'"
        ),
        "2027-01-15T08:00:04.123456789Z"
    );
    // `tell` and `untell` work on the operator's row alone.
    store.tell("flag:x", "flagged twice", at(5)).unwrap();
    assert_eq!(
        store.told_to("flag:x", "operator").unwrap().as_deref(),
        Some("flagged twice")
    );
    assert_eq!(
        store.told_to("flag:x", person).unwrap().as_deref(),
        Some("flagged again")
    );
    store.untell("flag:x").unwrap();
    assert_eq!(store.told_to("flag:x", "operator").unwrap(), None);
    assert_eq!(
        store.told_to("flag:x", person).unwrap().as_deref(),
        Some("flagged again")
    );
    // `untell_all` forgets every recipient's, and only the subject's.
    store
        .notice_told("flag:x", "operator", "flagged", at(6), false)
        .unwrap();
    store.untell_all("flag:x").unwrap();
    assert_eq!(store.told_to("flag:x", "operator").unwrap(), None);
    assert_eq!(store.told_to("flag:x", person).unwrap(), None);
    assert_eq!(
        store.told_to("park:y", person).unwrap().as_deref(),
        Some("conflict")
    );
    store.untell_all("never told").unwrap();

    // `finished` deletes the outbox row with the telling; unfinished leaves it.
    let run = store
        .start_run(&source(), &ticket(), "agent", "Ada", RunKind::Run, at(10))
        .unwrap();
    let advance_with = |notices: Vec<OwedNotice>| {
        store
            .advance(
                run,
                RunStep::Acting,
                at(11),
                &StepChange {
                    notices,
                    ..StepChange::default()
                },
            )
            .unwrap();
    };
    advance_with(vec![
        owed_notice("notify:a", Audience::Person, Some("detail"), 12),
        owed_notice("notify:b", Audience::Operator, None, 13),
    ]);
    store
        .notice_told("notify:a", person, "notify", at(14), false)
        .unwrap();
    assert_eq!(store.owed_notices().unwrap().len(), 2);
    store
        .notice_told("notify:a", person, "notify", at(15), true)
        .unwrap();
    let left = store.owed_notices().unwrap();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].subject, "notify:b");
    assert_eq!(
        store.told_to("notify:a", person).unwrap().as_deref(),
        Some("notify")
    );

    // One transaction: a telling that fails leaves the outbox row, and a row
    // that cannot be deleted leaves no telling.
    store
        .connection
        .execute_batch(
            "CREATE TRIGGER no_telling BEFORE INSERT ON notices_told
             WHEN NEW.recipient = 'person:refused' BEGIN SELECT RAISE(ABORT, 'no'); END;",
        )
        .unwrap();
    assert!(
        store
            .notice_told("notify:b", "person:refused", "notify", at(16), true)
            .is_err()
    );
    assert_eq!(store.owed_notices().unwrap().len(), 1);
    store
        .connection
        .execute_batch("DROP TRIGGER no_telling;")
        .unwrap();
    store
        .connection
        .execute_batch(
            "CREATE TRIGGER no_delete BEFORE DELETE ON notice_outbox BEGIN SELECT RAISE(ABORT, 'no'); END;",
        )
        .unwrap();
    assert!(
        store
            .notice_told("notify:b", "operator", "notify", at(17), true)
            .is_err()
    );
    assert_eq!(store.told_to("notify:b", "operator").unwrap(), None);
    store
        .connection
        .execute_batch("DROP TRIGGER no_delete;")
        .unwrap();
    store
        .notice_told("notify:b", "operator", "notify", at(18), true)
        .unwrap();
    assert_eq!(store.owed_notices().unwrap(), vec![]);
    assert_eq!(
        store.told_to("notify:b", "operator").unwrap().as_deref(),
        Some("notify")
    );
}

/// Part C: a step's owed notices are written with it, both or neither.
#[test]
fn the_outbox_is_written_with_its_step() {
    let dir = tempfile::tempdir().unwrap();
    let store = created(dir.path());
    let run = store
        .start_run(&source(), &ticket(), "agent", "Ada", RunKind::Run, at(0))
        .unwrap();
    let first = owed_notice("notify:one", Audience::Person, Some("it is at review"), 5);
    let second = OwedNotice {
        source: other_source(),
        ticket: other_ticket(),
        reason: "handed_back".to_owned(),
        ..owed_notice("handback:two", Audience::PersonAndOperator, None, 6)
    };
    let step = |notices: Vec<OwedNotice>| StepChange {
        ended: Some(RunEnded::Exited(0)),
        notices,
        ..StepChange::default()
    };

    // A notice that cannot be written leaves the step, the ticket's state and
    // the other notice unwritten.
    store
        .connection
        .execute_batch(
            "CREATE TRIGGER no_outbox BEFORE INSERT ON notice_outbox
             WHEN NEW.subject = 'handback:two' BEGIN SELECT RAISE(ABORT, 'no'); END;",
        )
        .unwrap();
    assert!(
        store
            .advance(
                run,
                RunStep::Acting,
                at(7),
                &step(vec![first.clone(), second.clone()])
            )
            .is_err()
    );
    let progress = store.run_progress(run).unwrap().unwrap();
    assert_eq!((progress.step, progress.ended), (RunStep::Holding, None));
    assert_eq!(store.owed_notices().unwrap(), vec![]);

    // Without the failing part both are written with the step.
    store
        .connection
        .execute_batch("DROP TRIGGER no_outbox;")
        .unwrap();
    store
        .advance(
            run,
            RunStep::Acting,
            at(7),
            &step(vec![second.clone(), first.clone()]),
        )
        .unwrap();
    let progress = store.run_progress(run).unwrap().unwrap();
    assert_eq!(
        (progress.step, progress.ended),
        (RunStep::Acting, Some(RunEnded::Exited(0)))
    );
    // Read back whole, by the time they were created.
    assert_eq!(
        store.owed_notices().unwrap(),
        [first.clone(), second.clone()]
    );
    assert_eq!(
        text(
            &store,
            "SELECT created_at FROM notice_outbox WHERE subject = 'notify:one'"
        ),
        "2027-01-15T08:00:05.123456789Z"
    );

    // A notice owed again keeps what the first write kept: it is one notice.
    let again = OwedNotice {
        reason: "other".to_owned(),
        created_at: at(50),
        ..first.clone()
    };
    store
        .advance(run, RunStep::Acting, at(8), &step(vec![again]))
        .unwrap();
    assert_eq!(store.owed_notices().unwrap(), [first, second]);
}

/// R-34: every notice of a tick is told in one order, never attempted first,
/// then the oldest attempt first, those whose last attempt failed last, whether
/// the key came from an owed notice or from state.
#[test]
fn notices_are_ordered_by_their_attempts() {
    let dir = tempfile::tempdir().unwrap();
    let store = created(dir.path());
    let key = |subject: &str, recipient: &str| (subject.to_owned(), recipient.to_owned());

    // An owed notice and subjects of state, each for two recipients.
    let run = store
        .start_run(&source(), &ticket(), "agent", "Ada", RunKind::Run, at(0))
        .unwrap();
    store
        .advance(
            run,
            RunStep::Acting,
            at(1),
            &StepChange {
                notices: vec![owed_notice("notify:owed", Audience::Person, None, 1)],
                ..StepChange::default()
            },
        )
        .unwrap();
    let operator = "operator";
    let ada = "person:ada";
    store
        .notice_attempted("notify:owed", ada, at(10), false)
        .unwrap();
    store
        .notice_attempted("flag:a", operator, at(5), true)
        .unwrap();
    store.notice_attempted("flag:a", ada, at(20), true).unwrap();
    store
        .notice_attempted("park:b", operator, at(1), false)
        .unwrap();
    store
        .notice_attempted("stuck:c", operator, at(30), false)
        .unwrap();

    let keys = vec![
        key("flag:a", ada),
        key("notify:owed", ada),
        key("flag:a", operator),
        key("never:1", operator),
        key("stuck:c", operator),
        key("park:b", operator),
        key("never:0", ada),
    ];
    let want = vec![
        // Never attempted, in the order given.
        key("never:1", operator),
        key("never:0", ada),
        // Attempted and told, the oldest attempt first.
        key("park:b", operator),
        key("notify:owed", ada),
        key("stuck:c", operator),
        // Last attempt failed, the oldest attempt first.
        key("flag:a", operator),
        key("flag:a", ada),
    ];
    assert_eq!(store.notice_order(&keys).unwrap(), want);
    assert_eq!(store.notice_order(&[]).unwrap(), vec![]);

    // A later attempt replaces the last: a retry that succeeds moves a key
    // from the failed to the told, by its new time; one that fails moves the
    // told to the failed.
    store
        .notice_attempted("flag:a", operator, at(40), false)
        .unwrap();
    store
        .notice_attempted("park:b", operator, at(41), true)
        .unwrap();
    assert_eq!(
        store.notice_order(&keys).unwrap(),
        vec![
            key("never:1", operator),
            key("never:0", ada),
            key("notify:owed", ada),
            key("stuck:c", operator),
            key("flag:a", operator),
            key("flag:a", ada),
            key("park:b", operator),
        ]
    );
    assert_eq!(count(&store, "notice_attempts"), 5);
    assert_eq!(
        text(
            &store,
            "SELECT last_attempt_at || ' ' || failed FROM notice_attempts
             WHERE subject = 'park:b'"
        ),
        "2027-01-15T08:00:41.123456789Z 1"
    );
}

/// K-8, decision 5: the counted runs and the runs in a row that made no commit,
/// by the rules, for each history.
#[test]
fn counts_follow_the_rules() {
    use RunEnded::{Exited, Failed, Interrupted, NotStarted, RateLimited, Stopped, TimedOut};
    use RunKind::{Clear, Release, Run};
    use RunOutcome::{Cleared, NoChange, Published, Released};

    // Each run: its kind, its end, its outcome, and whether it reached the
    // host (a release or clear run is given one, so that its kind alone keeps
    // it from counting).
    type History = Vec<(RunKind, RunEnded, Option<RunOutcome>, bool)>;
    let exited = |outcome| (Run, Exited(0), Some(outcome), true);
    let nothing = || exited(NoChange);
    let published = || exited(Published);
    let failed = |reason: &str| (Run, Failed(reason.to_owned()), Some(NoChange), false);
    let reached = |end: RunEnded, outcome| (Run, end, outcome, true);
    // (label, runs, counted, in a row without a commit, last result)
    let table: Vec<(&str, History, u32, u32, Option<&str>)> = vec![
        ("no runs (control)", vec![], 0, 0, None),
        (
            "a start that failed",
            vec![failed("host_unreachable")],
            0,
            0,
            None,
        ),
        (
            "failed:prepare_failed",
            vec![failed("prepare_failed")],
            0,
            0,
            None,
        ),
        (
            "failed:not_this_run",
            vec![failed("not_this_run")],
            0,
            0,
            None,
        ),
        (
            "not_started",
            vec![(Run, NotStarted, Some(NoChange), false)],
            0,
            0,
            None,
        ),
        (
            "a release run",
            vec![(Release, Exited(0), Some(Released), true)],
            0,
            0,
            None,
        ),
        (
            "a clear run",
            vec![(Clear, Exited(0), Some(Cleared), true)],
            0,
            0,
            None,
        ),
        (
            "a rate_limited run, whose work published",
            vec![reached(RateLimited, Some(Published))],
            0,
            0,
            None,
        ),
        (
            "a run that published",
            vec![published()],
            1,
            0,
            Some("published"),
        ),
        ("no_change", vec![nothing()], 1, 1, Some("no_change")),
        (
            "interrupted, whatever the outcome",
            vec![reached(Interrupted, Some(Published))],
            1,
            1,
            Some("published"),
        ),
        (
            "timed_out",
            vec![reached(TimedOut, Some(Published))],
            1,
            1,
            Some("published"),
        ),
        (
            "stopped",
            vec![reached(Stopped, Some(Published))],
            1,
            1,
            Some("published"),
        ),
        (
            "failed:harness_failed, the harness never having run (merge item 8)",
            vec![failed("harness_failed")],
            0,
            0,
            None,
        ),
        (
            "failed:pack_failed",
            vec![reached(Failed("pack_failed".to_owned()), Some(Published))],
            1,
            1,
            Some("published"),
        ),
        (
            "an end with no outcome reads as its end",
            vec![reached(Interrupted, None)],
            1,
            1,
            Some("interrupted"),
        ),
        (
            "a refused run made a commit",
            vec![exited(RunOutcome::Refused)],
            1,
            0,
            Some("refused"),
        ),
        (
            "no commit, a commit, no commit",
            vec![nothing(), published(), nothing()],
            3,
            1,
            Some("no_change"),
        ),
        (
            "a commit, then two without",
            vec![published(), nothing(), reached(TimedOut, Some(NoChange))],
            3,
            2,
            Some("no_change"),
        ),
        (
            "two without, then a commit",
            vec![nothing(), nothing(), published()],
            3,
            0,
            Some("published"),
        ),
        (
            "runs that count for nothing neither count nor break the row",
            vec![
                nothing(),
                reached(RateLimited, Some(Published)),
                failed("prepare_failed"),
                (Release, Exited(0), Some(Released), true),
                (Clear, Exited(0), Some(Cleared), true),
                nothing(),
            ],
            2,
            2,
            Some("no_change"),
        ),
    ];

    let mut wrong = Vec::new();
    for (label, runs, counted, in_a_row, last) in table {
        let dir = tempfile::tempdir().unwrap();
        let store = created(dir.path());
        // Runs of another ticket and of another repository are not this one's.
        for (other, ticket) in [(&source(), other_ticket()), (&other_source(), ticket())] {
            ended_run(
                &store,
                other,
                &ticket,
                Run,
                "Ada",
                Exited(0),
                Some(Published),
                true,
                0,
            );
        }
        for (n, (kind, end, outcome, reached)) in runs.into_iter().enumerate() {
            let when = 10 + 10 * i128::try_from(n).unwrap();
            ended_run(
                &store,
                &source(),
                &ticket(),
                kind,
                "Ada",
                end,
                outcome,
                reached,
                when,
            );
        }
        let got = store.counts(&source(), &ticket()).unwrap();
        let want = TicketCounts {
            runs: counted,
            no_commit_in_a_row: in_a_row,
            counted_after: 0,
            last_result: last.map(str::to_owned),
        };
        if got != want {
            wrong.push(format!("{label}: {got:?}, want {want:?}"));
        }
    }

    // A run still going is not counted, whatever it reached.
    let dir = tempfile::tempdir().unwrap();
    let store = created(dir.path());
    let going = store
        .start_run(&source(), &ticket(), "agent", "Ada", Run, at(0))
        .unwrap();
    store
        .advance(
            going,
            RunStep::Running,
            at(1),
            &StepChange {
                reached_host: Some(true),
                ..StepChange::default()
            },
        )
        .unwrap();
    if store.counts(&source(), &ticket()).unwrap() != TicketCounts::default() {
        wrong.push("a run still going was counted".to_owned());
    }

    // `counted_after` is honored: clearing a stuck mark counts the runs after
    // the run it names, and counts them from there on.
    let first = ended_run(
        &store,
        &source(),
        &ticket(),
        Run,
        "Ada",
        Exited(0),
        Some(NoChange),
        true,
        10,
    );
    let second = ended_run(
        &store,
        &source(),
        &ticket(),
        Run,
        "Ada",
        Exited(0),
        Some(NoChange),
        true,
        20,
    );
    store
        .update_ticket_state(
            &source(),
            &ticket(),
            &TicketChange::Stuck(TicketStuck {
                run: second,
                reason: "no_commits".to_owned(),
            }),
        )
        .unwrap();
    let stuck = store
        .ticket_state(&source(), &ticket())
        .unwrap()
        .unwrap()
        .stuck;
    let stuck: serde_json::Value = serde_json::from_str(&stuck.unwrap()).unwrap();
    if stuck != serde_json::json!({ "run": second, "reason": "no_commits" }) {
        wrong.push(format!("the stuck mark: {stuck}"));
    }
    if store.counts(&source(), &ticket()).unwrap().runs != 2 {
        wrong.push("two runs counted before the mark is cleared".to_owned());
    }
    store
        .update_ticket_state(
            &source(),
            &ticket(),
            &TicketChange::Unstick {
                counted_after: second,
            },
        )
        .unwrap();
    if store
        .ticket_state(&source(), &ticket())
        .unwrap()
        .unwrap()
        .stuck
        .is_some()
    {
        wrong.push("the stuck mark stayed".to_owned());
    }
    if store.counts(&source(), &ticket()).unwrap()
        != (TicketCounts {
            counted_after: second,
            ..TicketCounts::default()
        })
    {
        wrong.push(format!(
            "after the clear: {:?}",
            store.counts(&source(), &ticket())
        ));
    }
    let third = ended_run(
        &store,
        &source(),
        &ticket(),
        Run,
        "Ada",
        Exited(0),
        Some(Published),
        true,
        30,
    );
    // Another ticket's count is its own (here, never cleared).
    let counts = store.counts(&source(), &ticket()).unwrap();
    if (counts.runs, counts.no_commit_in_a_row, counts.counted_after) != (1, 0, second)
        || store
            .counts(&source(), &other_ticket())
            .unwrap()
            .counted_after
            != 0
        || first >= second
        || second >= third
    {
        wrong.push(format!("a run after the clear: {counts:?}"));
    }
    // A second clearing moves the mark again.
    store
        .update_ticket_state(
            &source(),
            &ticket(),
            &TicketChange::Unstick {
                counted_after: third,
            },
        )
        .unwrap();
    if store.counts(&source(), &ticket()).unwrap()
        != (TicketCounts {
            counted_after: third,
            ..TicketCounts::default()
        })
    {
        wrong.push("a second clear".to_owned());
    }
    assert!(
        wrong.is_empty(),
        "{} rows wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

/// K-10: a flag and a park are removed by their changes, and the other fields
/// stay as they were.
#[test]
fn flags_and_parks_are_removed_alone() {
    let dir = tempfile::tempdir().unwrap();
    let store = created(dir.path());
    let change = |change: TicketChange| {
        store
            .update_ticket_state(&source(), &ticket(), &change)
            .unwrap();
        store.ticket_state(&source(), &ticket()).unwrap().unwrap()
    };
    change(TicketChange::Hold {
        worker: "Ada".to_owned(),
        since: at(1),
    });
    change(TicketChange::Flag(TicketFlag {
        run: 3,
        rule: "1".to_owned(),
        reason: "r".to_owned(),
        subject: None,
    }));
    change(TicketChange::Park(TicketPark {
        run: 3,
        reason: "conflict".to_owned(),
        path: None,
    }));
    let all = change(TicketChange::Stuck(TicketStuck {
        run: 3,
        reason: "max_runs".to_owned(),
    }));
    assert!(all.flagged.is_some() && all.parked.is_some() && all.stuck.is_some());
    let state = change(TicketChange::Unflag);
    assert!(state.flagged.is_none() && state.parked.is_some() && state.stuck.is_some());
    let state = change(TicketChange::Unpark);
    assert!(state.parked.is_none() && state.stuck.is_some());
    let state = change(TicketChange::Unstick { counted_after: 3 });
    assert!(state.stuck.is_none());
    // The hold is as it was throughout.
    assert_eq!(
        (state.worker.as_deref(), state.worker_since),
        (Some("Ada"), Some(at(1)))
    );
    // Removing what is not there changes nothing.
    assert_eq!(change(TicketChange::Unflag), state);
}

/// R-20: a backoff is written once, with the step that causes it, and read
/// until its `until`, however the clock moves; a clear run writes none.
#[test]
fn backoffs_are_written_once() {
    let dir = tempfile::tempdir().unwrap();
    let store = created(dir.path());
    let backoff = Backoff {
        worker: "Ada".to_owned(),
        reason: "rate_limited".to_owned(),
        since: at(100),
        until: at(1900),
    };
    assert_eq!(store.backoffs(at(0)).unwrap(), vec![]);
    let run = store
        .start_run(&source(), &ticket(), "agent", "Ada", RunKind::Run, at(90))
        .unwrap();

    // The step and the backoff are one transaction.
    store
        .connection
        .execute_batch(
            "CREATE TRIGGER no_backoff BEFORE INSERT ON worker_backoffs
             BEGIN SELECT RAISE(ABORT, 'no'); END;",
        )
        .unwrap();
    let ending = StepChange {
        ended: Some(RunEnded::RateLimited),
        backoff: Some(backoff.clone()),
        ..StepChange::default()
    };
    assert!(
        store
            .advance(run, RunStep::Ended, at(100), &ending)
            .is_err()
    );
    assert_eq!(store.run_progress(run).unwrap().unwrap().ended, None);
    store
        .connection
        .execute_batch("DROP TRIGGER no_backoff;")
        .unwrap();
    store
        .advance(run, RunStep::Ended, at(100), &ending)
        .unwrap();
    assert_eq!(
        store.run_progress(run).unwrap().unwrap().ended,
        Some(RunEnded::RateLimited)
    );

    // Read until `until`, at any clock: later, and stepped back.
    for now in [at(0), at(50), at(100), at(101), at(1500), at(1899)] {
        assert_eq!(
            store.backoffs(now).unwrap(),
            std::slice::from_ref(&backoff),
            "{now}"
        );
    }
    for now in [at(1900), at(1901), at(100_000)] {
        assert_eq!(store.backoffs(now).unwrap(), vec![], "{now}");
    }
    // Reading wrote nothing: the row is as the step wrote it.
    assert_eq!(
        text(
            &store,
            "SELECT worker || ' ' || reason || ' ' || since || ' ' || until FROM worker_backoffs"
        ),
        "Ada rate_limited 2027-01-15T08:01:40.123456789Z 2027-01-15T08:31:40.123456789Z"
    );
    assert_eq!(
        store.backoffs(at(101)).unwrap(),
        std::slice::from_ref(&backoff)
    );

    // A later step with no backoff leaves it; one of another worker adds its
    // own, and the survey reads both, by worker.
    store
        .advance(run, RunStep::Ended, at(200), &StepChange::default())
        .unwrap();
    let other = Backoff {
        worker: "Bob".to_owned(),
        reason: "host_failed".to_owned(),
        since: at(150),
        until: at(300),
    };
    let bobs = store
        .start_run(
            &source(),
            &other_ticket(),
            "agent",
            "Bob",
            RunKind::Run,
            at(140),
        )
        .unwrap();
    store
        .advance(
            bobs,
            RunStep::Ended,
            at(150),
            &StepChange {
                backoff: Some(other.clone()),
                ..StepChange::default()
            },
        )
        .unwrap();
    assert_eq!(
        store.backoffs(at(250)).unwrap(),
        [backoff.clone(), other.clone()]
    );
    assert_eq!(
        store.backoffs(at(300)).unwrap(),
        std::slice::from_ref(&backoff)
    );
    // A new backoff of a worker replaces its old one.
    let renewed = Backoff {
        since: at(2000),
        until: at(2500),
        ..backoff.clone()
    };
    let again = ended_run(
        &store,
        &source(),
        &ticket(),
        RunKind::Run,
        "Ada",
        RunEnded::RateLimited,
        None,
        true,
        1990,
    );
    store
        .advance(
            again,
            RunStep::Ended,
            at(2000),
            &StepChange {
                backoff: Some(renewed.clone()),
                ..StepChange::default()
            },
        )
        .unwrap();
    assert_eq!(store.backoffs(at(2100)).unwrap(), [renewed]);
    assert_eq!(count(&store, "worker_backoffs"), 2);

    // A clear run, which has no worker, writes none.
    let before = count(&store, "worker_backoffs");
    let clear = store
        .start_run(&source(), &ticket(), "", "", RunKind::Clear, at(3000))
        .unwrap();
    store
        .advance(
            clear,
            RunStep::Ended,
            at(3001),
            &StepChange {
                ended: Some(RunEnded::Exited(0)),
                outcome: Some(RunOutcome::Cleared),
                ..StepChange::default()
            },
        )
        .unwrap();
    assert_eq!(count(&store, "worker_backoffs"), before);
}

fn listing() -> ClearListing {
    ClearListing {
        repositories: vec![
            ListedRepository {
                repository: source(),
                clears: vec![(ClearPart::Flag, 3), (ClearPart::Run, 4)],
            },
            ListedRepository {
                repository: other_source(),
                clears: vec![(ClearPart::Park, 2), (ClearPart::Stuck, 5)],
            },
        ],
    }
}

/// K-10: a clear request is taken whatever its time, before any dispatcher
/// started included, and only once; its listing and result are kept.
#[test]
fn clear_requests_are_taken_whatever_their_time() {
    let dir = tempfile::tempdir().unwrap();
    let store = created(dir.path());
    assert_eq!(store.take_clear_requests().unwrap(), vec![]);
    assert_eq!(store.pending_clears().unwrap(), vec![]);

    // Made long before the dispatcher that takes it started.
    let first = store
        .request_clear(&ticket(), &listing(), at(-1_000_000))
        .unwrap();
    store.dispatcher_started(1234, at(0)).unwrap();
    let second = store
        .request_clear(&other_ticket(), &ClearListing::default(), at(10))
        .unwrap();
    assert!(first < second);
    let pending = store.pending_clears().unwrap();
    assert_eq!(
        pending.iter().map(|request| request.id).collect::<Vec<_>>(),
        [first, second]
    );
    assert!(
        pending
            .iter()
            .all(|request| request.taken_at.is_none() && request.result.is_none())
    );

    let taken = store.take_clear_requests().unwrap();
    assert_eq!(
        taken.iter().map(|request| request.id).collect::<Vec<_>>(),
        [first, second]
    );
    assert_eq!(
        (
            taken[0].ticket.clone(),
            taken[0].listed.clone(),
            taken[0].requested_at
        ),
        (ticket(), listing(), at(-1_000_000))
    );
    assert_eq!(taken[0].taken_at, Some(at(-1_000_000)));
    assert_eq!(taken[1].listed, ClearListing::default());
    // One taken is not taken again; a request made since is.
    assert_eq!(store.take_clear_requests().unwrap(), vec![]);
    let third = store.request_clear(&ticket(), &listing(), at(20)).unwrap();
    assert_eq!(
        store
            .take_clear_requests()
            .unwrap()
            .iter()
            .map(|request| request.id)
            .collect::<Vec<_>>(),
        [third]
    );

    // Taken and not finished, a request is still pending; finished, it is not,
    // and its listing and result are kept.
    assert_eq!(store.pending_clears().unwrap().len(), 3);
    store.finish_clear(first, "cleared").unwrap();
    assert_eq!(
        store
            .pending_clears()
            .unwrap()
            .iter()
            .map(|request| request.id)
            .collect::<Vec<_>>(),
        [second, third]
    );
    assert_eq!(
        text(
            &store,
            &format!("SELECT result FROM clear_requests WHERE id = {first}")
        ),
        "cleared"
    );
    let kept: String = text(
        &store,
        &format!("SELECT listed FROM clear_requests WHERE id = {first}"),
    );
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&kept).unwrap(),
        serde_json::json!({ "repositories": [
            { "repository": "host/org/repo",
              "clears": [{ "part": "flag", "run": 3 }, { "part": "run", "run": 4 }] },
            { "repository": "host/org/other",
              "clears": [{ "part": "park", "run": 2 }, { "part": "stuck", "run": 5 }] },
        ] })
    );
    assert_eq!(store.take_clear_requests().unwrap(), vec![]);
    // A request that does not exist cannot be finished.
    assert!(matches!(
        store.finish_clear(99, "cleared"),
        Err(FactoryStoreError::Corrupt(_))
    ));
    // A listing the store never wrote is not read.
    store
        .connection
        .execute(
            "UPDATE clear_requests SET listed = '{\"repositories\":[{\"repository\":\"x\",\"clears\":[{\"part\":\"bogus\",\"run\":1}]}]}' WHERE id = ?1",
            params![second],
        )
        .unwrap();
    assert!(matches!(
        store.pending_clears(),
        Err(FactoryStoreError::Corrupt(_))
    ));
}

/// R-21, K-10: `find_ticket` searches every repository the store holds, one
/// `factory.toml` no longer lists included, by any record of the ticket.
#[test]
fn find_ticket_searches_every_repository() {
    let dir = tempfile::tempdir().unwrap();
    let store = created(dir.path());
    let listed = RepositoryUrl::parse("host:org/listed").unwrap();
    let delisted = RepositoryUrl::parse("host:org/delisted").unwrap();
    let events = RepositoryUrl::parse("host:org/events").unwrap();
    let comments = RepositoryUrl::parse("host:org/comments").unwrap();
    let resolved = RepositoryUrl::parse("host:org/resolved").unwrap();
    let elsewhere = RepositoryUrl::parse("host:org/elsewhere").unwrap();
    assert_eq!(store.find_ticket(&ticket()).unwrap(), vec![]);

    // The only registered repository holds a run of the ticket.
    store
        .register_repository(&listed, "listed", "/clones/listed", at(0))
        .unwrap();
    store
        .begin_run(&listed, &ticket(), "agent", "Ada", at(1))
        .unwrap();
    // One nobody registered or lists any more holds a flag of it.
    store
        .update_ticket_state(
            &delisted,
            &ticket(),
            &TicketChange::Flag(TicketFlag {
                run: 1,
                rule: "1".to_owned(),
                reason: "r".to_owned(),
                subject: None,
            }),
        )
        .unwrap();
    store
        .connection
        .execute(
            "INSERT INTO ticket_events (source, ticket, kind, subject, sequence)
             VALUES (?1, ?2, 'change', 's', 1)",
            params![events.as_str(), ticket().to_string()],
        )
        .unwrap();
    store
        .record_published_comments(&comments, &ticket(), None, &[other_ticket()])
        .unwrap();
    store
        .resolve_park(&resolved, &ticket(), 1, oid(1), at(2))
        .unwrap();
    // Another ticket's records, in a repository of their own, are not found.
    store
        .begin_run(&elsewhere, &other_ticket(), "agent", "Ada", at(3))
        .unwrap();

    let mut want = vec![comments, delisted, events, listed, resolved];
    want.sort_by(|a, b| a.as_str().cmp(b.as_str()));
    assert_eq!(store.find_ticket(&ticket()).unwrap(), want);
    assert_eq!(store.find_ticket(&other_ticket()).unwrap(), [elsewhere]);
    assert_eq!(store.find_ticket(&third_ticket()).unwrap(), vec![]);
}

/// R-23, decision 7: the operator's resolution of a park is recorded once per
/// run, and a second resolution of the same park replaces the tip.
#[test]
fn a_park_resolution_is_recorded() {
    let dir = tempfile::tempdir().unwrap();
    let store = created(dir.path());
    store
        .resolve_park(&source(), &ticket(), 4, oid(7), at(1))
        .unwrap();
    store
        .resolve_park(&source(), &ticket(), 4, oid(8), at(2))
        .unwrap();
    store
        .resolve_park(&source(), &ticket(), 5, oid(9), at(3))
        .unwrap();
    store
        .resolve_park(&other_source(), &ticket(), 4, oid(1), at(3))
        .unwrap();
    assert_eq!(count(&store, "park_resolutions"), 3);
    assert_eq!(
        text(
            &store,
            "SELECT tip || ' ' || resolved_at FROM park_resolutions
             WHERE source = 'host/org/repo' AND ticket = '01M91AM8JV71BNVYGNJHXTCAPR' AND run = 4"
        ),
        format!("{} 2027-01-15T08:00:02.123456789Z", oid(8))
    );
}

/// Status detail: a ticket's latest runs, newest first, of every kind, with
/// their writes.
#[test]
fn a_tickets_runs_are_listed_newest_first() {
    let dir = tempfile::tempdir().unwrap();
    let store = created(dir.path());
    let mut made = Vec::new();
    for n in 0..4 {
        made.push(ended_run(
            &store,
            &source(),
            &ticket(),
            RunKind::Run,
            "Ada",
            RunEnded::Exited(0),
            Some(RunOutcome::Published),
            true,
            10 * n,
        ));
    }
    made.push(
        store
            .start_run(&source(), &ticket(), "", "", RunKind::Clear, at(100))
            .unwrap(),
    );
    ended_run(
        &store,
        &other_source(),
        &ticket(),
        RunKind::Run,
        "Ada",
        RunEnded::Exited(0),
        None,
        true,
        5,
    );
    ended_run(
        &store,
        &source(),
        &other_ticket(),
        RunKind::Run,
        "Ada",
        RunEnded::Exited(0),
        None,
        true,
        6,
    );
    store
        .owe(made[3], OwedKind::Close, "id", &serde_json::json!({}))
        .unwrap();

    let ids = |limit| -> Vec<i64> {
        store
            .ticket_runs(&source(), &ticket(), limit)
            .unwrap()
            .iter()
            .map(|run| run.run)
            .collect()
    };
    let newest: Vec<i64> = made.iter().rev().copied().collect();
    assert_eq!(ids(100), newest);
    assert_eq!(ids(2), newest[..2]);
    assert_eq!(ids(0), Vec::<i64>::new());
    assert_eq!(
        store.ticket_runs(&source(), &ticket(), 5).unwrap()[1]
            .owed
            .len(),
        1
    );
}

/// Cycle 06c, ruling 7-6: a step pays an owed write in its own transaction,
/// so that the paid mark and the step's change are both written or neither;
/// a write the run does not owe fails the step and changes nothing.
#[test]
fn a_step_pays_an_owed_write_in_its_transaction() {
    let dir = tempfile::tempdir().unwrap();
    let store = created(dir.path());
    let run = store
        .start_run(&source(), &ticket(), "agent", "Ada", RunKind::Run, at(0))
        .unwrap();
    let close = store
        .owe(
            run,
            OwedKind::Close,
            "01M91AM8JV71BNVYGNJHXTCAPR",
            &serde_json::json!({ "ticket": ticket().to_string() }),
        )
        .unwrap();
    let missing = store.advance(
        run,
        RunStep::LettingGo,
        at(1),
        &StepChange {
            paid: Some(close + 1),
            ..StepChange::default()
        },
    );
    let after_missing = store.run_progress(run).unwrap().unwrap();
    assert!(missing.is_err(), "a write the run does not owe");
    assert_eq!(
        (after_missing.step, after_missing.owed[0].paid_at),
        (RunStep::Holding, None),
        "a failed step changes nothing"
    );
    store
        .advance(
            run,
            RunStep::LettingGo,
            at(2),
            &StepChange {
                paid: Some(close),
                ..StepChange::default()
            },
        )
        .unwrap();
    let progress = store.run_progress(run).unwrap().unwrap();
    assert_eq!(
        (progress.step, progress.owed[0].paid_at),
        (RunStep::LettingGo, Some(at(2))),
        "the step and the paid mark are one change"
    );
}
