use super::*;
use crate::repository::path_identity::test_support::canonical_tempdir;
use crate::repository::{REGISTRY_FILE, RepositoryService, open_registry};
use crate::results::{Effects, Outcome, ResultCode};
use rusqlite::Connection;

use super::super::{
    identity::{DigestSalt, IntentDigest, RequestId, ScopeKey},
    records::{NewRequest, RequestResult},
};

const DAY: i64 = 24 * 60 * 60;
const NOW: i64 = 1_800_000_000;

struct Fixture {
    _data: tempfile::TempDir,
    db: Connection,
}

impl Fixture {
    fn new() -> Self {
        let data = canonical_tempdir();
        RepositoryService::open_at(data.path()).unwrap();
        let db = open_registry(&data.path().join(REGISTRY_FILE), &mut |_| {}).unwrap();
        Self { _data: data, db }
    }

    /// A finished record of `scope` finished `age` seconds before `NOW`,
    /// with an operation row, named `id`.
    fn finished(&self, id: &str, scope: &str, age: i64, confirmation: Option<&str>) {
        self.insert(id, scope, "finished", Some(NOW - age), confirmation);
    }

    fn insert(
        &self,
        id: &str,
        scope: &str,
        state: &str,
        finished_at: Option<i64>,
        confirmation: Option<&str>,
    ) {
        let finished = state == "finished";
        let text = finished.then_some("x");
        self.db
            .execute(
                "INSERT INTO request_records (
                    request_ulid, attempt, scope_key, command, target, intent_digest,
                    confirmation_ulid, state, outcome, code, effect_write, effect_checkpoint,
                    effect_discovery, effect_publication, effect_integration, effect_cleanup,
                    accepted_at, finished_at)
                 VALUES (?1, 1, ?2, 'poll once', '', ?3, ?4, ?5, ?6, ?6, ?6, ?6, ?6, ?6, ?6, ?6,
                         1, ?7)",
                params![
                    id,
                    scope,
                    "0".repeat(64),
                    confirmation,
                    state,
                    text,
                    finished_at
                ],
            )
            .unwrap();
        self.db
            .execute(
                "INSERT INTO request_operations (request_ulid, ordinal, family, operation_ulid)
                 VALUES (?1, 0, 'local', ?1)",
                [id],
            )
            .unwrap();
    }

    fn confirmation(&self, id: &str, expires_at: i64, accepted_by: Option<&str>) {
        self.db
            .execute(
                "INSERT INTO confirmation_records (
                    confirmation_ulid, scope_key, command, target, intent_digest,
                    created_at, expires_at, accepted_by_request, accepted_at)
                 VALUES (?1, 's', 'poll once', '', ?2, 1, ?3, ?4, ?5)",
                params![
                    id,
                    "0".repeat(64),
                    expires_at,
                    accepted_by,
                    accepted_by.map(|_| 1)
                ],
            )
            .unwrap();
    }

    fn requests(&self) -> Vec<String> {
        self.names("SELECT request_ulid FROM request_records ORDER BY request_ulid")
    }

    fn names(&self, query: &str) -> Vec<String> {
        self.db
            .prepare(query)
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    }

    fn prune(&mut self, retention: i64, floor: i64) -> usize {
        let tx = self.db.transaction().unwrap();
        let pruned = prune(&tx, NOW, retention, floor).unwrap();
        tx.commit().unwrap();
        pruned
    }
}

#[test]
fn only_a_finished_record_older_than_the_age_and_outside_the_floor_goes() {
    // (the records as (id, scope, state, age in days), the floor, the ones left)
    type Case<'a> = (&'a [(&'a str, &'a str, &'a str, i64)], i64, &'a [&'a str]);
    let cases: [Case; 5] = [
        // Age alone: a record inside the window stays.
        (
            &[("a", "s", "finished", 31), ("b", "s", "finished", 29)],
            0,
            &["b"],
        ),
        // The floor keeps the newest records of a scope, old as they are.
        (
            &[
                ("a", "s", "finished", 90),
                ("b", "s", "finished", 80),
                ("c", "s", "finished", 70),
            ],
            2,
            &["b", "c"],
        ),
        // Each scope has its own floor.
        (
            &[
                ("a", "s", "finished", 90),
                ("b", "s", "finished", 80),
                ("c", "t", "finished", 70),
            ],
            1,
            &["b", "c"],
        ),
        // An accepted record is never pruned, and takes no place in the floor.
        (
            &[("a", "s", "accepted", 90), ("b", "s", "finished", 80)],
            0,
            &["a"],
        ),
        // A record at exactly the age stays.
        (&[("a", "s", "finished", 30)], 0, &["a"]),
    ];
    for (records, floor, left) in cases {
        let mut f = Fixture::new();
        for (id, scope, state, days) in records {
            if *state == "finished" {
                f.finished(id, scope, days * DAY, None);
            } else {
                f.insert(id, scope, "accepted", None, None);
            }
        }
        f.prune(30 * DAY, floor);
        assert_eq!(f.requests(), left, "{records:?} with floor {floor}");
    }
}

#[test]
fn a_pruned_record_takes_its_operations_and_its_accepted_confirmation() {
    let mut f = Fixture::new();
    f.confirmation("c1", NOW - 80 * DAY, Some("a"));
    f.finished("a", "s", 90 * DAY, Some("c1"));
    f.finished("b", "s", 1, None);
    // Another request's confirmation is not touched.
    f.confirmation("c2", NOW - 80 * DAY, Some("b"));

    assert_eq!(f.prune(30 * DAY, 0), 1);

    assert_eq!(f.requests(), ["b"]);
    assert_eq!(
        f.names("SELECT request_ulid FROM request_operations"),
        ["b"]
    );
    assert_eq!(
        f.names("SELECT confirmation_ulid FROM confirmation_records"),
        ["c2"]
    );
}

#[test]
fn a_confirmation_that_can_still_be_used_keeps_its_request() {
    let mut f = Fixture::new();
    // Unexpired at NOW, and a lifetime longer than the window is possible.
    f.confirmation("live", NOW + 10, Some("a"));
    f.finished("a", "s", 90 * DAY, Some("live"));
    // Unaccepted.
    f.confirmation("free", NOW - DAY, None);
    f.finished("b", "s", 90 * DAY, Some("free"));
    // Expired and accepted.
    f.confirmation("spent", NOW - DAY, Some("c"));
    f.finished("c", "s", 90 * DAY, Some("spent"));

    f.prune(30 * DAY, 0);

    assert_eq!(f.requests(), ["a", "b"]);
}

#[test]
fn a_request_another_row_names_stays() {
    let mut f = Fixture::new();
    // A foreign key that does not cascade, found from the schema: deleting
    // its target would fail.
    f.db.execute_batch(
        "CREATE TABLE holder (request TEXT REFERENCES request_records(request_ulid)
             ON DELETE NO ACTION);",
    )
    .unwrap();
    // A value column with no key.
    f.db.execute(
        "INSERT INTO remote_resolution_owners (attempt_ulid, request_ulid, input_digest)
         VALUES ('r', 'b', zeroblob(32))",
        [],
    )
    .unwrap();
    // Both journals name a request in a nullable column with no key. The
    // remote row has no repository to belong to here, so keys are off for it.
    f.db.execute_batch(
        "PRAGMA foreign_keys = OFF;
         INSERT INTO remote_operation_records (repository_id, operation_ulid,
                configuration_generation, remote_name, primary_branch, primary_ref,
                primary_tracking_ref, action, priority, phase, created_at, updated_at,
                request_ulid)
             VALUES (1, 'o', 1, 'origin', 'main', 'refs/heads/main',
                'refs/remotes/origin/main', 'poll', 'poll', 'completed', 1, 1, 'd');
         PRAGMA foreign_keys = ON;
         INSERT INTO operation_records (root_path, action, state, observed_at, request_ulid)
             VALUES ('/r', 'poll', 'pending', 1, 'e');",
    )
    .unwrap();
    for id in ["a", "b", "c", "d", "e", "f"] {
        f.finished(id, "s", 90 * DAY, None);
    }
    f.db.execute("INSERT INTO holder VALUES ('a')", []).unwrap();

    assert_eq!(f.prune(30 * DAY, 0), 2);

    assert_eq!(f.requests(), ["a", "b", "d", "e"]);
}

#[test]
fn the_pass_runs_once_per_interval_and_records_itself() {
    let mut f = Fixture::new();
    let run = |f: &mut Fixture, now: i64| {
        let tx = f.db.transaction().unwrap();
        let ran = try_prune_if_due(&tx, now, 30 * DAY, 0).unwrap();
        tx.commit().unwrap();
        ran
    };
    f.finished("a", "s", 90 * DAY, None);
    assert!(run(&mut f, NOW));
    assert!(f.requests().is_empty());

    f.finished("b", "s", 90 * DAY, None);
    assert!(!run(&mut f, NOW + INTERVAL_SECONDS - 1));
    assert_eq!(f.requests(), ["b"]);

    assert!(run(&mut f, NOW + INTERVAL_SECONDS));
    assert!(f.requests().is_empty());

    // A clock that went back is not "recent".
    f.finished("c", "s", 90 * DAY, None);
    assert!(run(&mut f, NOW));
    assert!(f.requests().is_empty());
}

#[test]
fn finishing_a_request_prunes_with_the_products_retention() {
    let f = Fixture::new();
    // One more finished record of 1970 than the floor keeps.
    for n in 0..=FLOOR {
        f.insert(&format!("old{n:05}"), "s", "finished", Some(n), None);
    }
    let service = RepositoryService::open_at(f._data.path()).unwrap();
    let request_id = RequestId::new();
    let scope = ScopeKey::for_repository(f._data.path()).unwrap();
    let digest =
        IntentDigest::builder(DigestSalt::Request(request_id), "poll once", &scope, "").finish();
    service
        .insert_request(&NewRequest {
            request_id,
            scope,
            command: "poll once".into(),
            target: String::new(),
            intent_digest: digest,
            confirmation: None,
            base_ref: None,
            base_oid: None,
            expected_digest: None,
            operations: Vec::new(),
        })
        .unwrap();
    let result = RequestResult {
        outcome: Outcome::Noop,
        code: ResultCode::AlreadyApplied,
        effects: Effects::not_requested(),
        data: None,
    };
    assert!(service.finish_request(request_id, 1, &result).unwrap());

    let left = f.requests();
    // The oldest of the 1970 records is the one outside the floor.
    assert_eq!(left.len(), usize::try_from(FLOOR).unwrap() + 1);
    assert!(!left.contains(&"old00000".to_owned()));
    assert!(left.contains(&request_id.to_string()));
}
