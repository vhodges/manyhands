use std::collections::BTreeMap;
use std::path::Path;

use git2::Oid;
use rusqlite::{Connection, Transaction, TransactionBehavior, params};
use time::{OffsetDateTime, UtcOffset};

use super::approval::FactoryRecords;
use super::guard::GuardPass;
use super::records::{
    FlagSubject, OwedKind, PassRecords, RecordsSnapshot, RepositoryRecord, RunEnded, RunKind,
    RunOutcome, RunStep, StepChange, StopKind, TicketChange, TicketEventKind, TicketFlag,
    TicketPark, TicketStateRecord, next_sequence,
};
use super::store::{ApprovedBy, DISPATCHER_SQL, FactoryStore, FactoryStoreError};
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

const TABLES: [&str; 17] = [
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
        "definition_approvals,dispatcher,runs"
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
    assert_eq!(number(&again, "SELECT COUNT(*) FROM store_migrations"), 3);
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

/// K-6: each step, end and outcome is stored and read back, with a pass and
/// the refs the run was given; `runs.result` mirrors the outcome; the
/// readers list the runs not ended, in ID order, with their owed writes.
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
        "definition_approvals,dispatcher,runs"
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
    assert_eq!(count(&again, "store_migrations"), 3);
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
