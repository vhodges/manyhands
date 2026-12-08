use std::{
    any::Any,
    cell::Cell,
    collections::{BTreeMap, BTreeSet},
    panic::catch_unwind,
};

use git2::Oid;
use rusqlite::types::Value;
use tempfile::TempDir;

use super::history::Bounds;
use super::history_fixture::{
    CommitSpec, Edit, REGULAR, REMOTE, World, comment_path, comment_text, document_text, item_id,
    ticket_path, ticket_text,
};
use super::observe::record_fetch_with;
use super::{FactoryStore, FetchRecord, ObserveError, RepositoryUrl, record_fetch};
use crate::canonical::ItemId;

/// A person's identity, as a comment's `created_by` writes it.
const ADA: &str = "Ada <ada@example.com>";

/// A file a commit writes: its path and its text, or none to remove it.
type File = (String, Option<String>);

fn file(path: impl Into<String>, text: impl Into<String>) -> File {
    (path.into(), Some(text.into()))
}

fn gone(path: impl Into<String>) -> File {
    (path.into(), None)
}

fn ticket_a() -> ItemId {
    item_id(500, 1)
}

/// Sorts after [`ticket_a`], so that a recording that goes by ref names
/// reaches it second.
fn ticket_b() -> ItemId {
    item_id(500, 2)
}

fn comment_id(number: u128) -> ItemId {
    item_id(600, number)
}

fn ticket_file(ticket: &ItemId, status: &str) -> File {
    file(ticket_path(ticket), ticket_text(ticket, status))
}

fn comment_file(ticket: &ItemId, number: u128, by: &str) -> File {
    let id = comment_id(number);
    file(
        comment_path(ticket, &id),
        comment_text(&id, ticket, None, 1_800_000_000 + number as i64, by),
    )
}

/// A ref under the remote's tracking refs, from its name relative to them.
fn tracking(name: &str) -> String {
    format!("refs/remotes/{REMOTE}/{name}")
}

/// A ticket branch's name relative to the remote's tracking refs.
fn branch(ticket: &ItemId) -> String {
    format!("manyhands/ticket/{ticket}")
}

/// What the tips table holds, by the refs' names relative to the remote's.
fn tips(pairs: &[(&str, Oid)]) -> BTreeMap<String, Oid> {
    pairs
        .iter()
        .map(|(name, oid)| (tracking(name), *oid))
        .collect()
}

fn counts(commits: usize, comment_events: usize, change_events: usize) -> FetchRecord {
    FetchRecord {
        commits,
        comment_events,
        change_events,
    }
}

/// A clone with the primary's first commit at the remote's `main`, a store in
/// a temporary directory and a clock that makes each commit's ID its own.
struct Fixture {
    world: World,
    store: FactoryStore,
    _directory: TempDir,
    source: RepositoryUrl,
    clock: Cell<i64>,
    /// The primary's first commit, at `refs/remotes/origin/main`.
    p: Oid,
}

impl Fixture {
    fn new() -> Fixture {
        let directory = TempDir::new().unwrap();
        let store = FactoryStore::open_or_create(directory.path()).unwrap();
        let mut fixture = Fixture {
            world: World::new(),
            store,
            _directory: directory,
            source: RepositoryUrl::parse("host:org/repo").unwrap(),
            clock: Cell::new(0),
            p: Oid::zero(),
        };
        fixture.p = fixture.save(&[], &[file("README.md", "readme\n")]);
        fixture.push("main", fixture.p);
        fixture
    }

    /// A commit on `parents`, whose tree is the first parent's (or an empty
    /// one) with `edits`.
    fn commit(&self, parents: &[Oid], edits: &[Edit<'_>]) -> Oid {
        let number = self.clock.get() + 1;
        self.clock.set(number);
        let message = format!("commit {number}");
        self.world.commit(&CommitSpec {
            author_time: number * 10,
            commit_time: number * 10,
            message: message.as_bytes(),
            parents,
            base: parents.first().copied(),
            edits,
            ..CommitSpec::default()
        })
    }

    /// [`Fixture::commit`] with regular files.
    fn save(&self, parents: &[Oid], files: &[File]) -> Oid {
        let edits: Vec<Edit<'_>> = files
            .iter()
            .map(|(path, text)| {
                (
                    path.as_str(),
                    text.as_deref().map(|text| (text.as_bytes(), REGULAR)),
                )
            })
            .collect();
        self.commit(parents, &edits)
    }

    /// Points the tracking ref `name` at `oid`, as a fetch does.
    fn push(&self, name: &str, oid: Oid) {
        self.world.set_ref(&tracking(name), oid);
    }

    fn push_ticket(&self, ticket: &ItemId, oid: Oid) {
        self.push(&branch(ticket), oid);
    }

    /// Removes the tracking ref `name`, as a fetch that pruned it would.
    fn drop_ref(&self, name: &str) {
        self.world
            .repository
            .find_reference(&tracking(name))
            .unwrap()
            .delete()
            .unwrap();
    }

    fn drop_ticket(&self, ticket: &ItemId) {
        self.drop_ref(&branch(ticket));
    }

    /// A recording on a fresh handle, as the dispatcher makes it.
    fn record(&self) -> Result<FetchRecord, ObserveError> {
        record_fetch(
            &self.store,
            &self.world.reopen(),
            &self.source,
            REMOTE,
            "main",
        )
    }

    fn record_ok(&self) -> FetchRecord {
        self.record().unwrap()
    }

    fn record_in_batches(&self, batch: usize) -> Result<FetchRecord, ObserveError> {
        self.record_with(&self.source, batch, Bounds::DEFAULT)
    }

    /// A recording under the bounds `bounds` of each ticket's judgement.
    fn record_bounded(&self, bounds: Bounds) -> Result<FetchRecord, ObserveError> {
        self.record_with(&self.source, 10_000, bounds)
    }

    /// The same clone recorded as the repository `source`.
    fn record_as(&self, source: &RepositoryUrl) -> Result<FetchRecord, ObserveError> {
        self.record_with(source, 10_000, Bounds::DEFAULT)
    }

    fn record_with(
        &self,
        source: &RepositoryUrl,
        batch: usize,
        bounds: Bounds,
    ) -> Result<FetchRecord, ObserveError> {
        record_fetch_with(
            &self.store,
            &self.world.reopen(),
            source,
            REMOTE,
            "main",
            batch,
            bounds,
        )
    }

    fn execute(&self, sql: &str) {
        self.store.connection.execute_batch(sql).unwrap();
    }

    fn query<T>(
        &self,
        sql: &str,
        parameters: &[&dyn rusqlite::ToSql],
        read: impl Fn(&rusqlite::Row<'_>) -> rusqlite::Result<T>,
    ) -> Vec<T> {
        let mut statement = self.store.connection.prepare(sql).unwrap();
        statement
            .query_map(parameters, read)
            .unwrap()
            .map(Result::unwrap)
            .collect()
    }

    /// Every commit recorded as seen, with its place in the order, by place.
    fn commits_seen(&self) -> Vec<(Oid, i64)> {
        self.query(
            "SELECT oid, sequence FROM seen_commits WHERE source = ?1 ORDER BY sequence",
            &[&self.source.as_str()],
            |row| {
                Ok((
                    Oid::from_str(&row.get::<_, String>(0)?).unwrap(),
                    row.get(1)?,
                ))
            },
        )
    }

    fn commit_ids(&self) -> BTreeSet<Oid> {
        self.commits_seen()
            .into_iter()
            .map(|(oid, _)| oid)
            .collect()
    }

    /// The last seen tip of each ref, by the ref's full name.
    fn tips(&self) -> BTreeMap<String, Oid> {
        self.query(
            "SELECT ref, oid FROM seen_tips WHERE source = ?1",
            &[&self.source.as_str()],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    Oid::from_str(&row.get::<_, String>(1)?).unwrap(),
                ))
            },
        )
        .into_iter()
        .collect()
    }

    /// The IDs of the comments recorded as seen for `ticket`, sorted.
    fn comments_seen(&self, ticket: &ItemId) -> Vec<String> {
        self.query(
            "SELECT comment FROM seen_comments WHERE source = ?1 AND ticket = ?2
             ORDER BY comment",
            &[&self.source.as_str(), &ticket.to_string()],
            |row| row.get(0),
        )
    }

    /// The subjects of `ticket`'s events of `kind`, sorted.
    fn events(&self, ticket: &ItemId, kind: &str) -> Vec<String> {
        self.query(
            "SELECT subject FROM ticket_events WHERE source = ?1 AND ticket = ?2 AND kind = ?3
             ORDER BY subject",
            &[&self.source.as_str(), &ticket.to_string(), &kind],
            |row| row.get(0),
        )
    }

    /// The places in the order of every event of `ticket`.
    fn event_places(&self, ticket: &ItemId) -> Vec<i64> {
        self.query(
            "SELECT sequence FROM ticket_events WHERE source = ?1 AND ticket = ?2
             ORDER BY sequence",
            &[&self.source.as_str(), &ticket.to_string()],
            |row| row.get(0),
        )
    }

    /// Every row of the four tables the recording writes, and the counter.
    fn dump(&self) -> Vec<Vec<Value>> {
        let mut dump = Vec::new();
        for sql in [
            "SELECT source, oid, sequence FROM seen_commits ORDER BY oid",
            "SELECT source, ref, oid FROM seen_tips ORDER BY ref",
            "SELECT source, ticket, comment, sequence FROM seen_comments ORDER BY comment",
            "SELECT id, source, ticket, kind, subject, sequence FROM ticket_events ORDER BY id",
            "SELECT id, value FROM factory_sequence",
        ] {
            let mut statement = self.store.connection.prepare(sql).unwrap();
            let width = statement.column_count();
            let rows = statement
                .query_map([], |row| {
                    (0..width)
                        .map(|column| row.get::<_, Value>(column))
                        .collect()
                })
                .unwrap();
            dump.extend(rows.map(Result::unwrap));
        }
        dump
    }
}

/// The places in the order of `seen`: all distinct, and none before the first.
fn assert_places(seen: &[(Oid, i64)]) {
    let places: BTreeSet<i64> = seen.iter().map(|(_, place)| *place).collect();
    assert_eq!(places.len(), seen.len(), "places repeat: {seen:?}");
    assert!(places.iter().all(|place| *place >= 1), "{seen:?}");
}

/// The place of the commit `oid` in the order first seen.
fn place(fixture: &Fixture, oid: Oid) -> i64 {
    fixture
        .commits_seen()
        .into_iter()
        .find(|(seen, _)| *seen == oid)
        .unwrap_or_else(|| panic!("{oid} is not recorded as seen"))
        .1
}

/// A clone whose primary and whose ticket A's branch, at its `ticket.md`
/// alone, have been recorded: nothing is an event.
fn with_branch() -> (Fixture, Oid) {
    let fixture = Fixture::new();
    let tip = fixture.save(&[fixture.p], &[ticket_file(&ticket_a(), "open")]);
    fixture.push_ticket(&ticket_a(), tip);
    assert_eq!(fixture.record_ok(), counts(2, 0, 0));
    (fixture, tip)
}

/// A clone whose primary alone has been recorded.
fn with_primary() -> Fixture {
    let fixture = Fixture::new();
    assert_eq!(fixture.record_ok(), counts(1, 0, 0));
    fixture
}

type Row = (&'static str, fn());

fn message(payload: Box<dyn Any + Send>) -> String {
    match payload.downcast::<String>() {
        Ok(text) => *text,
        Err(payload) => payload
            .downcast_ref::<&str>()
            .map_or_else(|| "a panic".to_owned(), |text| (*text).to_owned()),
    }
}

/// Runs each row on a fresh fixture of its own and says which ones failed.
fn check_rows(rows: Vec<Row>) {
    let mut wrong = Vec::new();
    for (label, row) in rows {
        if let Err(payload) = catch_unwind(row) {
            wrong.push(format!("{label}: {}", message(payload)));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

// Table 1: the commits.

fn first_recording() {
    let fixture = Fixture::new();
    let c1 = fixture.p;
    let c2 = fixture.save(&[c1], &[file("src/a.rs", "a\n")]);
    fixture.push("main", c2);
    let t1 = fixture.save(&[c1], &[ticket_file(&ticket_a(), "open")]);
    fixture.push_ticket(&ticket_a(), t1);
    let orphan = fixture.save(&[c1], &[file("src/orphan.rs", "o\n")]);
    assert_eq!(fixture.record_ok(), counts(3, 0, 0));
    assert_eq!(fixture.commit_ids(), BTreeSet::from([c1, c2, t1]));
    assert!(!fixture.commit_ids().contains(&orphan));
    assert_places(&fixture.commits_seen());
    assert_eq!(
        fixture.tips(),
        tips(&[("main", c2), (&branch(&ticket_a()), t1)])
    );
    assert!(fixture.event_places(&ticket_a()).is_empty());
}

fn second_recording_with_nothing_new() {
    let fixture = Fixture::new();
    let c2 = fixture.save(&[fixture.p], &[file("src/a.rs", "a\n")]);
    fixture.push("main", c2);
    assert_eq!(fixture.record_ok(), counts(2, 0, 0));
    let before = fixture.dump();
    assert_eq!(fixture.record_ok(), counts(0, 0, 0));
    // The counter is among the rows: nothing took a place.
    assert_eq!(fixture.dump(), before);
}

fn new_commit_on_main() {
    let fixture = with_primary();
    let before = fixture.commits_seen();
    let c2 = fixture.save(&[fixture.p], &[file("src/a.rs", "a\n")]);
    fixture.push("main", c2);
    assert_eq!(fixture.record_ok(), counts(1, 0, 0));
    let latest = before.iter().map(|(_, place)| *place).max().unwrap();
    assert!(place(&fixture, c2) > latest);
    assert_eq!(&fixture.commits_seen()[..before.len()], &before[..]);
    assert_eq!(fixture.tips(), tips(&[("main", c2)]));
}

fn force_push_to_a_new_line() {
    let fixture = Fixture::new();
    let c1 = fixture.p;
    let c2 = fixture.save(&[c1], &[file("src/a.rs", "a\n")]);
    fixture.push("main", c2);
    assert_eq!(fixture.record_ok(), counts(2, 0, 0));
    let before = fixture.commits_seen();
    let d1 = fixture.save(&[c1], &[file("src/d.rs", "d1\n")]);
    let d2 = fixture.save(&[d1], &[file("src/d.rs", "d2\n")]);
    fixture.push("main", d2);
    assert_eq!(fixture.record_ok(), counts(2, 0, 0));
    assert_eq!(fixture.commit_ids(), BTreeSet::from([c1, c2, d1, d2]));
    // The old line keeps the place it had; the new one comes after it.
    assert_eq!(&fixture.commits_seen()[..before.len()], &before[..]);
    assert!(place(&fixture, d1) > place(&fixture, c2));
    assert!(place(&fixture, d2) > place(&fixture, c2));
    assert_eq!(fixture.tips(), tips(&[("main", d2)]));
}

fn force_push_after_the_old_tip_left_the_clone() {
    let fixture = Fixture::new();
    let c1 = fixture.p;
    let c2 = fixture.save(&[c1], &[file("src/a.rs", "a\n")]);
    fixture.push("main", c2);
    assert_eq!(fixture.record_ok(), counts(2, 0, 0));
    let d1 = fixture.save(&[c1], &[file("src/d.rs", "d1\n")]);
    let d2 = fixture.save(&[d1], &[file("src/d.rs", "d2\n")]);
    fixture.push("main", d2);
    // A previous tip that is no longer a commit in the clone hides nothing.
    fixture.world.remove_object(c2);
    assert_eq!(fixture.record_ok(), counts(2, 0, 0));
    assert_eq!(fixture.tips(), tips(&[("main", d2)]));
}

fn refs_outside_the_remote() {
    let fixture = Fixture::new();
    let other = fixture.save(&[fixture.p], &[file("src/other.rs", "o\n")]);
    fixture.world.set_ref("refs/heads/main", other);
    fixture.world.set_ref("refs/remotes/upstream/main", other);
    fixture
        .world
        .set_ref(&format!("refs/remotes/{REMOTE}x/main"), other);
    fixture.world.set_ref("refs/tags/v1", other);
    fixture.world.set_ref("refs/stash", other);
    assert_eq!(fixture.record_ok(), counts(1, 0, 0));
    assert_eq!(fixture.commit_ids(), BTreeSet::from([fixture.p]));
    assert_eq!(fixture.tips(), tips(&[("main", fixture.p)]));
}

fn refs_that_are_not_a_tickets_branch() {
    let fixture = with_primary();
    let document = item_id(500, 7);
    let text = document_text(&document, "A body.");
    let on_document = fixture.save(
        &[fixture.p],
        &[
            file(format!("docs/{document}.md"), text),
            comment_file(&document, 1, ADA),
        ],
    );
    fixture.push(&format!("manyhands/document/{document}"), on_document);
    let on_odd = fixture.save(
        &[fixture.p],
        &[
            file("src/odd.rs", "odd\n"),
            comment_file(&ticket_a(), 2, ADA),
        ],
    );
    fixture.push("manyhands/ticket/not-an-id", on_odd);
    let blob = fixture.world.repository.blob(b"not a commit").unwrap();
    fixture.world.set_ref(&tracking("blob"), blob);
    // A ref at an annotated tag object is skipped, not peeled: its target
    // commit is not recorded either.
    let tagged = fixture.save(&[fixture.p], &[file("src/tagged.rs", "t\n")]);
    let tagger = git2::Signature::new("Ada", "ada@example.com", &git2::Time::new(0, 0)).unwrap();
    let target = fixture.world.repository.find_object(tagged, None).unwrap();
    let tag = fixture
        .world
        .repository
        .tag("v2", &target, &tagger, "a tag", false)
        .unwrap();
    fixture.world.set_ref(&tracking("tag"), tag);
    // Their commits are recorded and their tips written; no event is.
    assert_eq!(fixture.record_ok(), counts(2, 0, 0));
    assert_eq!(
        fixture.tips(),
        tips(&[
            ("main", fixture.p),
            (&format!("manyhands/document/{document}"), on_document),
            ("manyhands/ticket/not-an-id", on_odd),
        ])
    );
    assert!(fixture.event_places(&ticket_a()).is_empty());
    assert!(fixture.comments_seen(&document).is_empty());
}

fn seven_commits_in_batches_of_three() {
    let fixture = Fixture::new();
    let mut tip = fixture.p;
    let mut chain = vec![tip];
    for number in 1..7 {
        tip = fixture.save(&[tip], &[file("src/chain.rs", format!("{number}\n"))]);
        chain.push(tip);
    }
    fixture.push("main", tip);
    assert_eq!(fixture.record_in_batches(3).unwrap(), counts(7, 0, 0));
    assert_eq!(fixture.commit_ids(), chain.into_iter().collect());
    assert_places(&fixture.commits_seen());
    assert_eq!(fixture.tips(), tips(&[("main", tip)]));
    assert_eq!(fixture.record_in_batches(3).unwrap(), counts(0, 0, 0));
}

fn a_recording_cut_short_is_finished_by_the_next() {
    let fixture = Fixture::new();
    let mut tip = fixture.p;
    for number in 1..7 {
        tip = fixture.save(&[tip], &[file("src/chain.rs", format!("{number}\n"))]);
    }
    fixture.push("main", tip);
    // The third batch's first insert is refused: two batches are in.
    fixture.execute(
        "CREATE TRIGGER cut_short BEFORE INSERT ON seen_commits
         WHEN (SELECT COUNT(*) FROM seen_commits) >= 6
         BEGIN SELECT RAISE(ABORT, 'cut short'); END;",
    );
    let result = fixture.record_in_batches(3);
    assert!(matches!(result, Err(ObserveError::Store(_))), "{result:?}");
    let recorded = fixture.commits_seen();
    assert_eq!(recorded.len(), 6);
    // No tip is written before the commits are all in.
    assert_eq!(fixture.tips(), BTreeMap::new());
    fixture.execute("DROP TRIGGER cut_short");
    assert_eq!(fixture.record_in_batches(3).unwrap(), counts(1, 0, 0));
    let all = fixture.commits_seen();
    assert_eq!(all.len(), 7);
    assert_eq!(&all[..6], &recorded[..]);
    assert_places(&all);
    assert_eq!(fixture.tips(), tips(&[("main", tip)]));
}

fn a_failed_ticket_step_keeps_the_tips() {
    let fixture = with_primary();
    let before = fixture.tips();
    let a = ticket_a();
    let on_branch = fixture.save(
        &[fixture.p],
        &[
            ticket_file(&a, "open"),
            comment_file(&a, 1, ADA),
            file("src/x.rs", "x\n"),
        ],
    );
    fixture.push_ticket(&a, on_branch);
    let moved = fixture.save(&[fixture.p], &[file("src/m.rs", "m\n")]);
    fixture.push("main", moved);
    fixture.execute("ALTER TABLE ticket_events RENAME TO ticket_events_away");
    let result = fixture.record();
    assert!(matches!(result, Err(ObserveError::Store(_))), "{result:?}");
    // The ticket's step rolled back whole, and the last step did not run.
    assert_eq!(fixture.tips(), before);
    assert!(fixture.comments_seen(&a).is_empty());
    // The commits were recorded by their own transactions, first.
    assert_eq!(
        fixture.commit_ids(),
        BTreeSet::from([fixture.p, on_branch, moved])
    );
    let commits = fixture.commits_seen();
    fixture.execute("ALTER TABLE ticket_events_away RENAME TO ticket_events");
    assert_eq!(fixture.record_ok(), counts(0, 1, 1));
    assert_eq!(fixture.commits_seen(), commits);
    assert_eq!(
        fixture.tips(),
        tips(&[("main", moved), (&branch(&a), on_branch)])
    );
    assert_eq!(fixture.events(&a, "comment"), [comment_id(1).to_string()]);
    assert_eq!(fixture.events(&a, "change").len(), 1);
}

fn a_failure_at_the_second_ticket_keeps_the_first() {
    let fixture = with_primary();
    let (a, b) = (ticket_a(), ticket_b());
    let on_a = fixture.save(
        &[fixture.p],
        &[
            ticket_file(&a, "open"),
            comment_file(&a, 1, ADA),
            file("src/x.rs", "x\n"),
        ],
    );
    let on_b = fixture.save(
        &[fixture.p],
        &[
            ticket_file(&b, "open"),
            comment_file(&b, 2, ADA),
            file("src/y.rs", "y\n"),
        ],
    );
    fixture.push_ticket(&a, on_a);
    fixture.push_ticket(&b, on_b);
    let moved = fixture.save(&[fixture.p], &[file("src/m.rs", "m\n")]);
    fixture.push("main", moved);
    fixture.execute(&format!(
        "CREATE TRIGGER stop_b BEFORE INSERT ON ticket_events WHEN NEW.ticket = '{b}'
         BEGIN SELECT RAISE(ABORT, 'refused'); END;"
    ));
    let result = fixture.record();
    assert!(matches!(result, Err(ObserveError::Store(_))), "{result:?}");
    // A's step is whole, with its tip; B's is not, and nor is the last step.
    assert_eq!(
        fixture.tips(),
        tips(&[("main", fixture.p), (&branch(&a), on_a)])
    );
    assert_eq!(fixture.events(&a, "comment").len(), 1);
    assert_eq!(fixture.events(&a, "change").len(), 1);
    assert!(fixture.event_places(&b).is_empty());
    let a_places = fixture.event_places(&a);
    fixture.execute("DROP TRIGGER stop_b");
    // A's events are not recorded again; B's, and the last tips, are.
    assert_eq!(fixture.record_ok(), counts(0, 1, 1));
    assert_eq!(fixture.event_places(&a), a_places);
    assert_eq!(fixture.events(&b, "comment").len(), 1);
    assert_eq!(fixture.events(&b, "change").len(), 1);
    assert_eq!(
        fixture.tips(),
        tips(&[("main", moved), (&branch(&a), on_a), (&branch(&b), on_b)])
    );
}

fn grafts_in_the_clone() {
    let fixture = Fixture::new();
    let a = ticket_a();
    let tip = fixture.save(
        &[fixture.p],
        &[ticket_file(&a, "open"), comment_file(&a, 1, ADA)],
    );
    fixture.push_ticket(&a, tip);
    let before = fixture.dump();
    fixture.world.plant("info/grafts", b"");
    let result = fixture.record();
    assert!(
        matches!(result, Err(ObserveError::Repository(_))),
        "{result:?}"
    );
    assert_eq!(fixture.dump(), before);
    assert!(fixture.commits_seen().is_empty());
}

fn a_failure_writing_the_tip_rolls_back_the_events() {
    let fixture = with_primary();
    let a = ticket_a();
    let tip = fixture.save(
        &[fixture.p],
        &[
            ticket_file(&a, "open"),
            comment_file(&a, 1, ADA),
            file("src/x.rs", "x\n"),
        ],
    );
    fixture.push_ticket(&a, tip);
    let name = tracking(&branch(&a));
    for (event, trigger) in [("INSERT", "refuse_insert"), ("UPDATE", "refuse_update")] {
        fixture.execute(&format!(
            "CREATE TRIGGER {trigger} BEFORE {event} ON seen_tips WHEN NEW.ref = '{name}'
             BEGIN SELECT RAISE(ABORT, 'refused'); END;"
        ));
    }
    let result = fixture.record();
    assert!(matches!(result, Err(ObserveError::Store(_))), "{result:?}");
    // The events went with the tip they were recorded for.
    assert!(fixture.event_places(&a).is_empty());
    assert!(fixture.comments_seen(&a).is_empty());
    assert_eq!(fixture.tips(), tips(&[("main", fixture.p)]));
    fixture.execute("DROP TRIGGER refuse_insert; DROP TRIGGER refuse_update");
    assert_eq!(fixture.record_ok(), counts(0, 1, 1));
    assert_eq!(fixture.events(&a, "comment").len(), 1);
    assert_eq!(fixture.events(&a, "change").len(), 1);
}

fn each_repository_has_its_own_records() {
    let fixture = Fixture::new();
    let a = ticket_a();
    let tip = fixture.save(
        &[fixture.p],
        &[
            ticket_file(&a, "open"),
            comment_file(&a, 1, ADA),
            comment_file(&a, 2, ADA),
            file("src/x.rs", "x\n"),
        ],
    );
    fixture.push_ticket(&a, tip);
    fixture
        .store
        .record_published_comments(&fixture.source, &a, None, &[comment_id(2)])
        .unwrap();
    assert_eq!(fixture.record_ok(), counts(2, 1, 1));
    let commits = fixture.commits_seen();
    let first_tips = fixture.tips();
    let events = fixture.events(&a, "comment");
    // The same clone as another repository: nothing is seen yet, and nothing
    // was published, there.
    let fork = RepositoryUrl::parse("host:org/fork").unwrap();
    assert_eq!(fixture.record_as(&fork).unwrap(), counts(2, 2, 1));
    assert_eq!(fixture.commits_seen(), commits);
    assert_eq!(fixture.tips(), first_tips);
    assert_eq!(fixture.events(&a, "comment"), events);
    assert_eq!(fixture.record_as(&fork).unwrap(), counts(0, 0, 0));
}

#[test]
fn a_fetch_records_each_commit_once() {
    check_rows(vec![
        ("the first recording", first_recording),
        (
            "a second with nothing new",
            second_recording_with_nothing_new,
        ),
        ("a new commit on main", new_commit_on_main),
        ("a force-push to a new line", force_push_to_a_new_line),
        (
            "a force-push after the old tip left the clone",
            force_push_after_the_old_tip_left_the_clone,
        ),
        ("refs outside the remote's", refs_outside_the_remote),
        (
            "refs that are not a ticket's branch",
            refs_that_are_not_a_tickets_branch,
        ),
        (
            "7 commits in batches of 3",
            seven_commits_in_batches_of_three,
        ),
        (
            "a recording cut short is finished",
            a_recording_cut_short_is_finished_by_the_next,
        ),
        (
            "ticket_events dropped: the ticket's step fails",
            a_failed_ticket_step_keeps_the_tips,
        ),
        (
            "a failure at the second ticket keeps the first",
            a_failure_at_the_second_ticket_keeps_the_first,
        ),
        ("grafts in the clone", grafts_in_the_clone),
        (
            "a failure writing the tip rolls back the events",
            a_failure_writing_the_tip_rolls_back_the_events,
        ),
        (
            "each repository has its own records",
            each_repository_has_its_own_records,
        ),
    ]);
}

// Table 2: the comment events.

fn a_new_comment() {
    let (fixture, s0) = with_branch();
    let a = ticket_a();
    let s1 = fixture.save(&[s0], &[comment_file(&a, 1, ADA)]);
    fixture.push_ticket(&a, s1);
    assert_eq!(fixture.record_ok(), counts(1, 1, 0));
    assert_eq!(fixture.events(&a, "comment"), [comment_id(1).to_string()]);
    assert_eq!(fixture.comments_seen(&a), [comment_id(1).to_string()]);
    assert!(fixture.events(&a, "change").is_empty());
    // The event comes after the commit's place in the order.
    let places = fixture.event_places(&a);
    assert_eq!(places.len(), 1);
    assert!(places[0] > place(&fixture, s1));
}

fn a_comment_the_factory_published() {
    let (fixture, s0) = with_branch();
    let a = ticket_a();
    fixture
        .store
        .record_published_comments(&fixture.source, &a, None, &[comment_id(1)])
        .unwrap();
    let s1 = fixture.save(&[s0], &[comment_file(&a, 1, ADA)]);
    fixture.push_ticket(&a, s1);
    assert_eq!(fixture.record_ok(), counts(1, 0, 0));
    assert!(fixture.event_places(&a).is_empty());
    // It is seen all the same, so that it is never an event later.
    assert_eq!(fixture.comments_seen(&a), [comment_id(1).to_string()]);
}

fn a_comment_at_a_factory_address() {
    let (fixture, s0) = with_branch();
    let a = ticket_a();
    let s1 = fixture.save(
        &[s0],
        &[comment_file(&a, 1, "Ada <noreply@MANYHANDS.invalid>")],
    );
    fixture.push_ticket(&a, s1);
    assert_eq!(fixture.record_ok(), counts(1, 0, 0));
    assert!(fixture.event_places(&a).is_empty());
    assert_eq!(fixture.comments_seen(&a), [comment_id(1).to_string()]);
}

fn an_address_that_only_resembles_the_factorys() {
    let (fixture, s0) = with_branch();
    let a = ticket_a();
    let s1 = fixture.save(
        &[s0],
        &[
            comment_file(&a, 1, "Ada <ada@manyhands.invalid.example.com>"),
            comment_file(&a, 2, "Ada <manyhands.invalid@example.com>"),
        ],
    );
    fixture.push_ticket(&a, s1);
    assert_eq!(fixture.record_ok(), counts(1, 2, 0));
}

fn a_comment_that_names_nobody() {
    let (fixture, s0) = with_branch();
    let a = ticket_a();
    let (path, text) = comment_file(&a, 1, ADA);
    let text = text.unwrap().replace(&format!("created_by: {ADA}\n"), "");
    assert!(!text.contains("created_by"));
    let s1 = fixture.save(&[s0], &[file(path, text)]);
    fixture.push_ticket(&a, s1);
    assert_eq!(fixture.record_ok(), counts(1, 1, 0));
}

fn a_comment_removed_and_added_back() {
    let (fixture, s0) = with_branch();
    let a = ticket_a();
    let path = comment_path(&a, &comment_id(1));
    let s1 = fixture.save(&[s0], &[comment_file(&a, 1, ADA)]);
    fixture.push_ticket(&a, s1);
    assert_eq!(fixture.record_ok(), counts(1, 1, 0));
    let s2 = fixture.save(&[s1], &[gone(path)]);
    fixture.push_ticket(&a, s2);
    assert_eq!(fixture.record_ok(), counts(1, 0, 0));
    let s3 = fixture.save(&[s2], &[comment_file(&a, 1, ADA)]);
    fixture.push_ticket(&a, s3);
    assert_eq!(fixture.record_ok(), counts(1, 0, 0));
    assert_eq!(fixture.events(&a, "comment"), [comment_id(1).to_string()]);
    assert_eq!(fixture.comments_seen(&a), [comment_id(1).to_string()]);
}

fn a_branch_deleted_and_pushed_again() {
    let (fixture, s0) = with_branch();
    let a = ticket_a();
    let s1 = fixture.save(&[s0], &[comment_file(&a, 1, ADA), comment_file(&a, 2, ADA)]);
    fixture.push_ticket(&a, s1);
    assert_eq!(fixture.record_ok(), counts(1, 2, 0));
    fixture.drop_ticket(&a);
    assert_eq!(fixture.record_ok(), counts(0, 0, 0));
    // The row of a ref that is gone is kept.
    assert_eq!(
        fixture.tips(),
        tips(&[("main", fixture.p), (&branch(&a), s1)])
    );
    let s2 = fixture.save(&[s1], &[comment_file(&a, 3, ADA)]);
    fixture.push_ticket(&a, s2);
    assert_eq!(fixture.record_ok(), counts(1, 1, 0));
    assert_eq!(
        fixture.events(&a, "comment"),
        [1, 2, 3].map(|number| comment_id(number).to_string())
    );
}

fn a_file_that_does_not_parse() {
    let (fixture, s0) = with_branch();
    let a = ticket_a();
    let broken = comment_id(1);
    // A well-formed comment of another ticket, in this ticket's folder under
    // its own ID, is not a comment of this one.
    let another = comment_id(2);
    let s1 = fixture.save(
        &[s0],
        &[
            file(comment_path(&a, &broken), "---\nid: [unclosed\n"),
            file(
                comment_path(&a, &another),
                comment_text(&another, &ticket_b(), None, 1_800_000_002, ADA),
            ),
        ],
    );
    fixture.push_ticket(&a, s1);
    assert_eq!(fixture.record_ok(), counts(1, 0, 0));
    assert!(fixture.event_places(&a).is_empty());
    assert_eq!(
        fixture.comments_seen(&a),
        [broken.to_string(), another.to_string()]
    );
}

fn files_that_are_not_comments() {
    let (fixture, s0) = with_branch();
    let (a, b) = (ticket_a(), ticket_b());
    let id = comment_id(1);
    let nested = format!(".manyhands/comments/{a}/more/{id}.md");
    let (_, text) = comment_file(&a, 1, ADA);
    let text = text.unwrap();
    let other_folder = comment_path(&b, &id);
    let s1 = fixture.commit(
        &[s0],
        &[
            (&nested, Some((text.as_bytes(), REGULAR))),
            (&other_folder, Some((text.as_bytes(), REGULAR))),
            (
                &comment_path(&a, &comment_id(2)),
                Some((text.as_bytes(), 0o120000)),
            ),
            (
                &format!(".manyhands/comments/{a}/notes.md"),
                Some((text.as_bytes(), REGULAR)),
            ),
        ],
    );
    fixture.push_ticket(&a, s1);
    // A file in the other ticket's comment folder is not this ticket's own:
    // it is a change, and no comment.
    assert_eq!(fixture.record_ok(), counts(1, 0, 1));
    assert!(fixture.comments_seen(&a).is_empty());
    assert!(fixture.comments_seen(&b).is_empty());
    assert!(fixture.events(&a, "comment").is_empty());
}

fn a_first_sighting_with_two_comments() {
    let fixture = Fixture::new();
    let a = ticket_a();
    let tip = fixture.save(
        &[fixture.p],
        &[
            ticket_file(&a, "open"),
            comment_file(&a, 1, ADA),
            comment_file(&a, 2, ADA),
        ],
    );
    fixture.push_ticket(&a, tip);
    assert_eq!(fixture.record_ok(), counts(2, 2, 0));
    assert_eq!(
        fixture.events(&a, "comment"),
        [1, 2].map(|number| comment_id(number).to_string())
    );
    assert_eq!(fixture.comments_seen(&a).len(), 2);
}

fn a_comment_added_and_removed_between_two_fetches() {
    let (fixture, s0) = with_branch();
    let a = ticket_a();
    let s1 = fixture.save(&[s0], &[comment_file(&a, 1, ADA)]);
    let s2 = fixture.save(&[s1], &[gone(comment_path(&a, &comment_id(1)))]);
    fixture.push_ticket(&a, s2);
    // Only the tip's files are read, never the commits between two tips.
    assert_eq!(fixture.record_ok(), counts(2, 0, 0));
    assert!(fixture.comments_seen(&a).is_empty());
    assert!(fixture.event_places(&a).is_empty());
}

#[test]
fn comment_events() {
    check_rows(vec![
        ("a new comment", a_new_comment),
        (
            "a comment the factory published",
            a_comment_the_factory_published,
        ),
        (
            "a comment at a factory address",
            a_comment_at_a_factory_address,
        ),
        (
            "an address that only resembles the factory's",
            an_address_that_only_resembles_the_factorys,
        ),
        ("a comment that names nobody", a_comment_that_names_nobody),
        ("removed and added back", a_comment_removed_and_added_back),
        (
            "deleted and pushed again",
            a_branch_deleted_and_pushed_again,
        ),
        ("a file that does not parse", a_file_that_does_not_parse),
        ("files that are not comments", files_that_are_not_comments),
        (
            "a first sighting with two",
            a_first_sighting_with_two_comments,
        ),
        (
            "added and removed between two fetches",
            a_comment_added_and_removed_between_two_fetches,
        ),
    ]);
}

// Table 3: the change events.

/// The ticket A's `ticket.md` at `status`, with the edit `change` applied.
fn edited_ticket(change: fn(String) -> String) -> File {
    let a = ticket_a();
    file(ticket_path(&a), change(ticket_text(&a, "open")))
}

fn only_the_ticket_file_changes(file: File) {
    let (fixture, s0) = with_branch();
    let a = ticket_a();
    let s1 = fixture.save(&[s0], &[file]);
    fixture.push_ticket(&a, s1);
    assert_eq!(fixture.record_ok(), counts(1, 0, 0));
    assert!(fixture.event_places(&a).is_empty());
}

fn the_status_changes() {
    only_the_ticket_file_changes(edited_ticket(|text| {
        text.replace("status: open", "status: waiting")
    }));
}

fn the_title_changes() {
    only_the_ticket_file_changes(edited_ticket(|text| {
        text.replace("title: A ticket", "title: Another title")
    }));
}

fn the_body_changes() {
    only_the_ticket_file_changes(edited_ticket(|text| {
        text.replace("The body.", "A longer body.")
    }));
}

fn a_comment_is_not_a_change() {
    let (fixture, s0) = with_branch();
    let a = ticket_a();
    let s1 = fixture.save(&[s0], &[comment_file(&a, 1, ADA)]);
    fixture.push_ticket(&a, s1);
    assert_eq!(fixture.record_ok(), counts(1, 1, 0));
    assert!(fixture.events(&a, "change").is_empty());
}

fn a_file_of_the_branch() {
    let (fixture, s0) = with_branch();
    let a = ticket_a();
    let s1 = fixture.save(&[s0], &[file("src/x.rs", "fn x() {}\n")]);
    fixture.push_ticket(&a, s1);
    assert_eq!(fixture.record_ok(), counts(1, 0, 1));
    assert_eq!(fixture.events(&a, "change").len(), 1);
    assert!(fixture.events(&a, "comment").is_empty());
    let places = fixture.event_places(&a);
    assert!(places[0] > place(&fixture, s1));
}

fn a_merge_of_the_moved_primary() {
    let (fixture, s0) = with_branch();
    let a = ticket_a();
    let p2 = fixture.save(&[fixture.p], &[file("src/y.rs", "fn y() {}\n")]);
    fixture.push("main", p2);
    let merged = fixture.save(&[s0, p2], &[file("src/y.rs", "fn y() {}\n")]);
    fixture.push_ticket(&a, merged);
    assert_eq!(fixture.record_ok(), counts(2, 0, 0));
    assert!(fixture.event_places(&a).is_empty());
}

fn a_merge_that_also_changes_a_file() {
    let (fixture, s0) = with_branch();
    let a = ticket_a();
    let p2 = fixture.save(&[fixture.p], &[file("src/y.rs", "fn y() {}\n")]);
    fixture.push("main", p2);
    let merged = fixture.save(
        &[s0, p2],
        &[
            file("src/y.rs", "fn y() {}\n"),
            file("src/x.rs", "fn x() {}\n"),
        ],
    );
    fixture.push_ticket(&a, merged);
    assert_eq!(fixture.record_ok(), counts(2, 0, 1));
}

fn a_first_sighting_with_only_its_own_files() {
    let fixture = Fixture::new();
    let a = ticket_a();
    // The primary has moved on since the branch left it: what it brought is
    // not the branch's.
    let p2 = fixture.save(&[fixture.p], &[file("src/y.rs", "fn y() {}\n")]);
    fixture.push("main", p2);
    let tip = fixture.save(
        &[fixture.p],
        &[ticket_file(&a, "open"), comment_file(&a, 1, ADA)],
    );
    fixture.push_ticket(&a, tip);
    assert_eq!(fixture.record_ok(), counts(3, 1, 0));
    assert!(fixture.events(&a, "change").is_empty());
}

fn a_first_sighting_that_also_adds_a_file() {
    let fixture = Fixture::new();
    let a = ticket_a();
    let tip = fixture.save(
        &[fixture.p],
        &[
            ticket_file(&a, "open"),
            comment_file(&a, 1, ADA),
            file("src/x.rs", "fn x() {}\n"),
        ],
    );
    fixture.push_ticket(&a, tip);
    assert_eq!(fixture.record_ok(), counts(2, 1, 1));
}

/// A branch with a change, recorded, then deleted and recorded again.
fn a_deleted_branch() -> (Fixture, Oid) {
    let (fixture, s0) = with_branch();
    let a = ticket_a();
    let s1 = fixture.save(&[s0], &[file("src/x.rs", "fn x() {}\n")]);
    fixture.push_ticket(&a, s1);
    assert_eq!(fixture.record_ok(), counts(1, 0, 1));
    fixture.drop_ticket(&a);
    assert_eq!(fixture.record_ok(), counts(0, 0, 0));
    (fixture, s1)
}

fn deleted_and_pushed_at_the_same_tip() {
    let (fixture, s1) = a_deleted_branch();
    let a = ticket_a();
    fixture.push_ticket(&a, s1);
    assert_eq!(fixture.record_ok(), counts(0, 0, 0));
    assert_eq!(fixture.events(&a, "change").len(), 1);
}

fn deleted_and_pushed_with_a_new_commit() {
    let (fixture, s1) = a_deleted_branch();
    let a = ticket_a();
    let s2 = fixture.save(&[s1], &[file("src/z.rs", "fn z() {}\n")]);
    fixture.push_ticket(&a, s2);
    assert_eq!(fixture.record_ok(), counts(1, 0, 1));
    assert_eq!(fixture.events(&a, "change").len(), 2);
}

/// O is the last seen tip, not where the branch left the primary: a commit
/// that takes the change back out is a change against it.
fn deleted_and_pushed_with_the_change_undone() {
    let (fixture, s1) = a_deleted_branch();
    let a = ticket_a();
    let s2 = fixture.save(&[s1], &[gone("src/x.rs")]);
    fixture.push_ticket(&a, s2);
    assert_eq!(fixture.record_ok(), counts(1, 0, 1));
    assert_eq!(fixture.events(&a, "change").len(), 2);
}

fn a_change_made_and_undone_between_two_fetches() {
    let (fixture, s0) = with_branch();
    let a = ticket_a();
    let s1 = fixture.save(&[s0], &[file("src/x.rs", "fn x() {}\n")]);
    let s2 = fixture.save(&[s1], &[gone("src/x.rs")]);
    fixture.push_ticket(&a, s2);
    assert_eq!(fixture.record_ok(), counts(2, 0, 0));
    assert!(fixture.event_places(&a).is_empty());
}

fn paths_that_are_not_the_tickets_own() {
    let (fixture, s0) = with_branch();
    let (a, b) = (ticket_a(), ticket_b());
    let s1 = fixture.save(&[s0], &[ticket_file(&b, "open")]);
    fixture.push_ticket(&a, s1);
    assert_eq!(fixture.record_ok(), counts(1, 0, 1));
    let s2 = fixture.save(
        &[s1],
        &[file(format!(".manyhands/tickets/{a}/notes.md"), "notes\n")],
    );
    fixture.push_ticket(&a, s2);
    assert_eq!(fixture.record_ok(), counts(1, 0, 1));
    assert_eq!(fixture.events(&a, "change").len(), 2);
}

fn a_branch_with_no_merge_base() {
    let fixture = Fixture::new();
    let a = ticket_a();
    let root = fixture.save(&[], &[ticket_file(&a, "open")]);
    assert_eq!(
        fixture
            .world
            .repository
            .merge_base(root, fixture.p)
            .unwrap_err()
            .code(),
        git2::ErrorCode::NotFound
    );
    fixture.push_ticket(&a, root);
    assert_eq!(fixture.record_ok(), counts(2, 0, 1));
}

fn a_branch_with_several_merge_bases() {
    let fixture = Fixture::new();
    let a = ticket_a();
    let x = fixture.save(&[fixture.p], &[file("src/x.rs", "x\n")]);
    let y = fixture.save(&[fixture.p], &[file("src/y.rs", "y\n")]);
    // A criss-cross: each merge takes the other line's file.
    let m1 = fixture.save(&[x, y], &[file("src/y.rs", "y\n")]);
    let m2 = fixture.save(&[y, x], &[file("src/x.rs", "x\n")]);
    let tip = fixture.save(&[m2], &[ticket_file(&a, "open")]);
    assert_eq!(
        fixture.world.repository.merge_bases(tip, m1).unwrap().len(),
        2
    );
    fixture.push("main", m1);
    assert_eq!(fixture.record_ok(), counts(4, 0, 0));
    fixture.push_ticket(&a, tip);
    assert_eq!(fixture.record_ok(), counts(2, 0, 1));
}

fn a_bound_reached_is_a_change_and_each_ticket_has_its_own() {
    let fixture = Fixture::new();
    let (a, b) = (ticket_a(), ticket_b());
    let tip_a = fixture.save(&[fixture.p], &[ticket_file(&a, "open")]);
    let tip_b = fixture.save(&[fixture.p], &[ticket_file(&b, "open")]);
    fixture.push_ticket(&a, tip_a);
    fixture.push_ticket(&b, tip_b);
    assert_eq!(fixture.record_ok(), counts(3, 0, 0));
    // One judgement holds 6 paths (O, N, B and M: 2, 2, 1 and 1). Two on one
    // reader would pass 8.
    let status = |id: &ItemId, status: &str| ticket_file(id, status);
    let next_a = fixture.save(&[tip_a], &[status(&a, "waiting")]);
    let next_b = fixture.save(&[tip_b], &[status(&b, "waiting")]);
    fixture.push_ticket(&a, next_a);
    fixture.push_ticket(&b, next_b);
    let bounds = Bounds {
        snapshot_paths: 8,
        ..Bounds::DEFAULT
    };
    assert_eq!(fixture.record_bounded(bounds).unwrap(), counts(2, 0, 0));
    // A judgement that passes its bound is a change event, not an error.
    let last_a = fixture.save(&[next_a], &[status(&a, "review_ready")]);
    fixture.push_ticket(&a, last_a);
    let bounds = Bounds {
        snapshot_paths: 1,
        ..Bounds::DEFAULT
    };
    assert_eq!(fixture.record_bounded(bounds).unwrap(), counts(1, 0, 1));
    assert_eq!(fixture.events(&a, "change").len(), 1);
    assert_eq!(fixture.tips().get(&tracking(&branch(&a))), Some(&last_a));
}

#[test]
fn change_events_are_the_tickets_own_work() {
    check_rows(vec![
        ("the status changes", the_status_changes),
        ("the title changes", the_title_changes),
        ("the body changes", the_body_changes),
        ("a new comment", a_comment_is_not_a_change),
        ("a file of the branch", a_file_of_the_branch),
        ("a merge of the moved primary", a_merge_of_the_moved_primary),
        (
            "a merge that also changes a file",
            a_merge_that_also_changes_a_file,
        ),
        (
            "a first sighting with only its own files",
            a_first_sighting_with_only_its_own_files,
        ),
        (
            "a first sighting that also adds a file",
            a_first_sighting_that_also_adds_a_file,
        ),
        (
            "deleted and pushed at the same tip",
            deleted_and_pushed_at_the_same_tip,
        ),
        (
            "deleted and pushed with a new commit",
            deleted_and_pushed_with_a_new_commit,
        ),
        (
            "deleted and pushed with the change undone",
            deleted_and_pushed_with_the_change_undone,
        ),
        (
            "a change made and undone between two fetches",
            a_change_made_and_undone_between_two_fetches,
        ),
        (
            "paths that are not the ticket's own",
            paths_that_are_not_the_tickets_own,
        ),
        ("a branch with no merge base", a_branch_with_no_merge_base),
        (
            "a branch with several merge bases",
            a_branch_with_several_merge_bases,
        ),
        (
            "a bound reached is a change; each ticket has its own",
            a_bound_reached_is_a_change_and_each_ticket_has_its_own,
        ),
    ]);
}
