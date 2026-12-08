use std::path::Path;

use git2::Oid;
use rusqlite::{Connection, Transaction, TransactionBehavior, params};
use time::{OffsetDateTime, UtcOffset};

use super::approval::FactoryRecords;
use super::records::{
    RecordsSnapshot, RepositoryRecord, StopKind, TicketEventKind, TicketStateRecord, next_sequence,
};
use super::store::{ApprovedBy, FactoryStore, FactoryStoreError};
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

const TABLES: [&str; 15] = [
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
        "definition_approvals,dispatcher"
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
    assert_eq!(number(&again, "SELECT COUNT(*) FROM store_migrations"), 2);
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
