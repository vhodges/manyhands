use std::fs;
use std::path::Path;

use rusqlite::Connection;
use time::OffsetDateTime;

use super::store::{
    ApprovalEntry, ApprovedBy, FactoryStore, FactoryStoreError, PriorState, WaitingChange, waiting,
};
use super::{DefinitionDigest, DefinitionFile, RepositoryUrl, WORKFLOW_PATH, approved_coverage};

const AGENT: &str = ".manyhands/factory/agents/a.md";
const HEAD: &str = "statuses = [\"open\", \"done\"]\napproval = \"done\"\n";

fn source() -> RepositoryUrl {
    RepositoryUrl::parse("host:org/repo").unwrap()
}

fn at() -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(1_800_000_000).unwrap()
}

fn file(path: &str, text: &str) -> DefinitionFile {
    DefinitionFile {
        path: path.to_owned(),
        bytes: Some(text.as_bytes().to_vec()),
        digest: Some(DefinitionDigest::of(text.as_bytes())),
    }
}

fn digest(text: &str) -> DefinitionDigest {
    DefinitionDigest::of(text.as_bytes())
}

/// The state a row holds now, as an approval of it would expect.
fn prior(store: &FactoryStore, source: &RepositoryUrl, path: &str) -> PriorState {
    match store.approved(source, path).unwrap() {
        None => PriorState::Absent,
        Some(row) if row.removed => PriorState::Removed(row.digest),
        Some(row) => PriorState::Approved(row.digest),
    }
}

fn approve(store: &FactoryStore, source: &RepositoryUrl, path: &str, text: &str) {
    store
        .approve(
            source,
            path,
            text.as_bytes(),
            digest(text),
            prior(store, source, path),
            ApprovedBy::Approve,
            at(),
        )
        .unwrap();
}

fn created(dir: &Path) -> FactoryStore {
    FactoryStore::open_or_create(dir).unwrap()
}

/// Decision 1: a file waits while its digest differs from its approval, and
/// nothing waits once the tip's digest is approved.
#[test]
fn a_changed_digest_waits_until_approved() {
    let dir = tempfile::tempdir().unwrap();
    let store = created(dir.path());
    let source = source();
    approve(&store, &source, AGENT, "a\nb\n");

    assert_eq!(
        waiting(Some(&store), &source, &[file(AGENT, "a\nb\n")]).unwrap(),
        vec![]
    );

    let changed = [file(AGENT, "a\nB\n")];
    let found = waiting(Some(&store), &source, &changed).unwrap();
    assert_eq!(found.len(), 1);
    let entry = &found[0];
    assert_eq!(entry.source, source);
    assert_eq!(entry.path, AGENT);
    assert_eq!(entry.digest, digest("a\nB\n"));
    assert_eq!(entry.approved, Some(digest("a\nb\n")));
    assert_eq!(entry.change, WaitingChange::Changed);
    for expected in ["-b", "+B"] {
        assert!(
            entry.diff.lines().any(|line| line == expected),
            "{}",
            entry.diff
        );
    }

    approve(&store, &source, AGENT, "a\nB\n");
    assert_eq!(waiting(Some(&store), &source, &changed).unwrap(), vec![]);
}

/// Decision 1: one approved version per file, so a revert to an older
/// approved digest waits again.
#[test]
fn one_version_per_file_and_a_revert_waits() {
    let dir = tempfile::tempdir().unwrap();
    let store = created(dir.path());
    let source = source();
    approve(&store, &source, AGENT, "A\n");
    approve(&store, &source, AGENT, "B\n");

    let approval = store.approved(&source, AGENT).unwrap().unwrap();
    assert_eq!(approval.digest, digest("B\n"));
    assert_eq!(approval.content, b"B\n");
    assert_eq!(approval.at, at());
    assert_eq!(approval.by, ApprovedBy::Approve);
    assert!(!approval.removed);

    let found = waiting(Some(&store), &source, &[file(AGENT, "A\n")]).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].approved, Some(digest("B\n")));
    assert_eq!(found[0].change, WaitingChange::Changed);
    assert!(
        found[0].diff.lines().any(|line| line == "-B"),
        "{}",
        found[0].diff
    );
    assert!(
        found[0].diff.lines().any(|line| line == "+A"),
        "{}",
        found[0].diff
    );
}

fn only_additions(diff: &str) -> bool {
    !diff
        .lines()
        .any(|line| line.starts_with('-') && !line.starts_with("---"))
}

fn only_removals(diff: &str) -> bool {
    !diff
        .lines()
        .any(|line| line.starts_with('+') && !line.starts_with("+++"))
}

/// Absent files, removals (R-48) and missing stores.
#[test]
fn absent_files_and_missing_stores() {
    let source = source();
    let workflow = file(WORKFLOW_PATH, HEAD);
    let agent = file(AGENT, "x\ny\n");

    // No store: every present file waits, from empty.
    let found = waiting(None, &source, &[workflow.clone(), agent.clone()]).unwrap();
    assert_eq!(found.len(), 2);
    for entry in &found {
        assert_eq!(entry.approved, None);
        assert_eq!(entry.change, WaitingChange::Added);
        assert!(only_additions(&entry.diff), "{}", entry.diff);
    }
    assert!(found[1].diff.lines().any(|line| line == "+x"));
    assert_eq!(waiting(None, &source, &[]).unwrap(), vec![]);

    // Approved files absent: the agent never waits; the workflow waits as a
    // removal.
    let dir = tempfile::tempdir().unwrap();
    let store = created(dir.path());
    approve(&store, &source, WORKFLOW_PATH, HEAD);
    approve(&store, &source, AGENT, "x\ny\n");
    let found = waiting(Some(&store), &source, &[]).unwrap();
    assert_eq!(found.len(), 1);
    let removal = &found[0];
    let token = DefinitionDigest::removal(&source, WORKFLOW_PATH, &digest(HEAD));
    assert_eq!(removal.path, WORKFLOW_PATH);
    assert_eq!(removal.change, WaitingChange::Removed);
    assert_eq!(removal.digest, token);
    assert_ne!(removal.digest, digest(HEAD));
    assert_eq!(removal.approved, Some(digest(HEAD)));
    assert!(
        removal
            .diff
            .lines()
            .any(|line| line == "-statuses = [\"open\", \"done\"]")
    );
    assert!(only_removals(&removal.diff), "{}", removal.diff);
    // With the workflow present and approved, nothing waits.
    assert_eq!(
        waiting(Some(&store), &source, std::slice::from_ref(&workflow)).unwrap(),
        vec![]
    );

    // Approving the removal keeps its row.
    store
        .approve_all(&[ApprovalEntry::removal(
            &source,
            WORKFLOW_PATH,
            &digest(HEAD),
            ApprovedBy::Approve,
            at(),
        )])
        .unwrap();
    let row = store.approved(&source, WORKFLOW_PATH).unwrap().unwrap();
    assert!(row.removed);
    assert_eq!(row.digest, token);
    assert!(row.content.is_empty());
    assert_eq!(waiting(Some(&store), &source, &[]).unwrap(), vec![]);
    // The file present again waits as added, from empty.
    let found = waiting(Some(&store), &source, &[workflow]).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].change, WaitingChange::Added);
    assert_eq!(found[0].approved, None);
    assert_eq!(found[0].digest, digest(HEAD));
    assert!(only_additions(&found[0].diff), "{}", found[0].diff);

    opening_creates_and_migrates_only_when_asked();
}

/// The store's opening: what `open_existing` never does, and what
/// `open_or_create` accepts and refuses.
fn opening_creates_and_migrates_only_when_asked() {
    let root = tempfile::tempdir().unwrap();
    let source = source();

    // An absent directory.
    let absent = root.path().join("absent");
    assert!(FactoryStore::open_existing(&absent).unwrap().is_none());
    assert!(!absent.exists());
    assert!(FactoryStore::open_or_create(&absent).is_err());
    assert!(!absent.exists());

    // A directory without a store.
    let empty = root.path().join("empty");
    fs::create_dir(&empty).unwrap();
    assert!(FactoryStore::open_existing(&empty).unwrap().is_none());
    assert_eq!(fs::read_dir(&empty).unwrap().count(), 0);

    // A 0-byte store: no approvals, nothing migrated.
    let blank = root.path().join("blank");
    fs::create_dir(&blank).unwrap();
    fs::write(blank.join("store.sqlite3"), b"").unwrap();
    let store = FactoryStore::open_existing(&blank).unwrap().unwrap();
    assert!(store.approved(&source, AGENT).unwrap().is_none());
    assert!(
        approved_coverage(&store)
            .unwrap()
            .serves(&source)
            .is_empty()
    );
    let found = waiting(Some(&store), &source, &[file(AGENT, "x\n")]).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].approved, None);
    drop(store);
    assert_eq!(fs::metadata(blank.join("store.sqlite3")).unwrap().len(), 0);
    assert_eq!(fs::read_dir(&blank).unwrap().count(), 1);

    // An existing store keeps its rows and its mode.
    let kept = root.path().join("kept");
    fs::create_dir(&kept).unwrap();
    let store = created(&kept);
    approve(&store, &source, AGENT, "x\n");
    drop(store);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(
            kept.join("store.sqlite3"),
            fs::Permissions::from_mode(0o640),
        )
        .unwrap();
    }
    let store = created(&kept);
    assert_eq!(
        store.approved(&source, AGENT).unwrap().unwrap().digest,
        digest("x\n")
    );
    drop(store);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(kept.join("store.sqlite3"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o640);
    }
    let store = FactoryStore::open_existing(&kept).unwrap().unwrap();
    assert!(store.approved(&source, AGENT).unwrap().is_some());
}

/// R-35: the file is created private, whatever the umask, and migrated once.
#[cfg(unix)]
#[test]
fn the_store_is_private_and_migrates_once() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    drop(created(dir.path()));
    drop(created(dir.path()));
    let path = dir.path().join("store.sqlite3");
    let mode = fs::metadata(&path).unwrap().permissions().mode();
    assert_eq!(mode & 0o077, 0, "mode {mode:o}");

    let connection = Connection::open(&path).unwrap();
    let rows: Vec<String> = connection
        .prepare("SELECT name FROM store_migrations")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(
        rows,
        [
            "definition_approvals",
            "dispatcher",
            "runs",
            "rails",
            "harnesses",
            "login_refusals"
        ]
    );
}

/// Approving several entries is one transaction: a failing entry leaves none.
#[test]
fn a_batch_of_approvals_is_one_transaction() {
    let dir = tempfile::tempdir().unwrap();
    let store = created(dir.path());
    let source = source();
    let first = ApprovalEntry::file(
        &source,
        AGENT,
        b"x\n",
        digest("x\n"),
        PriorState::Absent,
        ApprovedBy::Write,
        at(),
    );
    // A trigger refuses the second entry; the first must be rolled back.
    Connection::open(dir.path().join("store.sqlite3"))
        .unwrap()
        .execute_batch("CREATE TRIGGER fail BEFORE INSERT ON definition_approvals WHEN NEW.path = 'bad' BEGIN SELECT RAISE(ABORT, 'no'); END;")
        .unwrap();
    let second = ApprovalEntry::file(
        &source,
        "bad",
        b"y\n",
        digest("y\n"),
        PriorState::Absent,
        ApprovedBy::Write,
        at(),
    );
    assert!(store.approve_all(&[first.clone(), second]).is_err());
    assert!(store.approved(&source, AGENT).unwrap().is_none());
    store.approve_all(&[first]).unwrap();
    assert_eq!(
        store.approved(&source, AGENT).unwrap().unwrap().by,
        ApprovedBy::Write
    );
}

/// What governance reads: the `serves` of each source's approved workflow
/// (a removal and agent approvals add nothing; a workflow that is TOML but
/// not valid still gives the `serves` that normalise; one that is not TOML
/// gives none).
#[test]
fn approved_coverage_reads_each_approved_workflow_s_serves() {
    let dir = tempfile::tempdir().unwrap();
    let store = created(dir.path());
    let url = |text: &str| RepositoryUrl::parse(text).unwrap();
    let valid = url("host:org/valid");
    let agent_only = url("host:org/agents");
    let removed = url("host:org/removed");
    let invalid = url("host:org/invalid");
    let not_toml = url("host:org/not-toml");

    approve(
        &store,
        &valid,
        WORKFLOW_PATH,
        &format!("{HEAD}serves = [\"ssh://git@Host:22/org/other.git\", \"host:org/third\"]\n"),
    );
    approve(&store, &agent_only, AGENT, "x\n");
    let removed_text = format!("{HEAD}serves = [\"host:org/gone\"]\n");
    approve(&store, &removed, WORKFLOW_PATH, &removed_text);
    store
        .approve_all(&[ApprovalEntry::removal(
            &removed,
            WORKFLOW_PATH,
            &digest(&removed_text),
            ApprovedBy::Approve,
            at(),
        )])
        .unwrap();
    approve(
        &store,
        &invalid,
        WORKFLOW_PATH,
        "approval = \"x\"\nserves = [\"host:org/one\", \"https://nope/x\", 3]\n",
    );
    approve(&store, &not_toml, WORKFLOW_PATH, "= = =\n");

    let coverage = approved_coverage(&store).unwrap();
    assert!(coverage.has_workflow(&valid));
    assert_eq!(
        coverage.serves(&valid),
        [url("host:org/other"), url("host:org/third")]
    );
    assert!(!coverage.has_workflow(&agent_only));
    assert!(!coverage.has_workflow(&removed));
    assert!(coverage.serves(&removed).is_empty());
    assert_eq!(coverage.serves(&invalid), [url("host:org/one")]);
    assert!(coverage.has_workflow(&not_toml));
    assert!(coverage.serves(&not_toml).is_empty());
}

/// A stored row whose digest is not the BLAKE3 hash of its content never
/// reports those bytes as approved; a removal's row holds a token instead.
#[test]
fn a_row_whose_digest_is_not_its_content_s_is_corrupt() {
    let dir = tempfile::tempdir().unwrap();
    let store = created(dir.path());
    let source = source();
    let connection = Connection::open(dir.path().join("store.sqlite3")).unwrap();
    let insert = |path: &str, digest: DefinitionDigest, content: &[u8], removed: bool| {
        connection
            .execute(
                "INSERT INTO definition_approvals
                    (source, path, digest, content, approved_at, approved_by, removed)
                 VALUES (?1, ?2, ?3, ?4, '2027-01-15T08:00:00Z', 'approve', ?5)",
                rusqlite::params![source.as_str(), path, digest.to_hex(), content, removed],
            )
            .unwrap();
    };
    insert(AGENT, digest("a\n"), b"b\n", false);
    insert(
        ".manyhands/factory/agents/ok.md",
        digest("c\n"),
        b"c\n",
        false,
    );
    insert(
        ".manyhands/factory/agents/gone.md",
        DefinitionDigest::removal(&source, "x", &digest("c\n")),
        b"",
        true,
    );

    assert!(matches!(
        store.approved(&source, AGENT),
        Err(FactoryStoreError::Corrupt(_))
    ));
    assert!(matches!(
        waiting(Some(&store), &source, &[file(AGENT, "b\n")]),
        Err(FactoryStoreError::Corrupt(_))
    ));
    assert!(
        store
            .approved(&source, ".manyhands/factory/agents/ok.md")
            .unwrap()
            .is_some()
    );
    assert!(
        store
            .approved(&source, ".manyhands/factory/agents/gone.md")
            .unwrap()
            .unwrap()
            .removed
    );
}

/// Each approval checks the row it expects inside the transaction: a batch
/// with one failing expectation writes nothing, and a removal reviewed against
/// a version that has since changed is a conflict.
#[test]
fn an_approval_expects_the_row_it_was_reviewed_against() {
    let dir = tempfile::tempdir().unwrap();
    let store = created(dir.path());
    let source = source();
    let other = ".manyhands/factory/agents/b.md";
    let conflict = |result: Result<(), FactoryStoreError>, path: &str| match result {
        Err(FactoryStoreError::Conflict { path: found }) => assert_eq!(found, path),
        other => panic!("expected a conflict at {path}, got {other:?}"),
    };

    // The second entry's expectation fails: the first is not written.
    let first = ApprovalEntry::file(
        &source,
        AGENT,
        b"x\n",
        digest("x\n"),
        PriorState::Absent,
        ApprovedBy::Write,
        at(),
    );
    let stale = ApprovalEntry::file(
        &source,
        other,
        b"y\n",
        digest("y\n"),
        PriorState::Approved(digest("old\n")),
        ApprovedBy::Write,
        at(),
    );
    conflict(store.approve_all(&[first.clone(), stale]), other);
    assert!(store.approved(&source, AGENT).unwrap().is_none());
    assert!(store.approved(&source, other).unwrap().is_none());

    // A row that exists is not "absent"; one that is absent is not "approved".
    approve(&store, &source, AGENT, "x\n");
    conflict(store.approve_all(&[first]), AGENT);
    conflict(
        store.approve(
            &source,
            other,
            b"y\n",
            digest("y\n"),
            PriorState::Approved(digest("x\n")),
            ApprovedBy::Approve,
            at(),
        ),
        other,
    );
    // The right digest is not enough when the other kind of row is there.
    conflict(
        store.approve(
            &source,
            AGENT,
            b"z\n",
            digest("z\n"),
            PriorState::Removed(digest("x\n")),
            ApprovedBy::Approve,
            at(),
        ),
        AGENT,
    );
    assert_eq!(
        store.approved(&source, AGENT).unwrap().unwrap().digest,
        digest("x\n")
    );

    // A removal reviewed against "x" while the row moved on to "y".
    approve(&store, &source, AGENT, "y\n");
    let removal = ApprovalEntry::removal(&source, AGENT, &digest("x\n"), ApprovedBy::Approve, at());
    conflict(store.approve_all(&[removal]), AGENT);
    let row = store.approved(&source, AGENT).unwrap().unwrap();
    assert!(!row.removed);
    assert_eq!(row.digest, digest("y\n"));

    // Against the row it holds, the removal is written; a second removal of
    // the same version now finds a removal row and conflicts.
    let removal = ApprovalEntry::removal(&source, AGENT, &digest("y\n"), ApprovedBy::Approve, at());
    store.approve_all(std::slice::from_ref(&removal)).unwrap();
    assert!(store.approved(&source, AGENT).unwrap().unwrap().removed);
    conflict(store.approve_all(&[removal]), AGENT);
    // And a file approved over the removal row names its token.
    let token = DefinitionDigest::removal(&source, AGENT, &digest("y\n"));
    store
        .approve(
            &source,
            AGENT,
            b"w\n",
            digest("w\n"),
            PriorState::Removed(token),
            ApprovedBy::Approve,
            at(),
        )
        .unwrap();
    assert_eq!(
        store.approved(&source, AGENT).unwrap().unwrap().digest,
        digest("w\n")
    );
}

/// A file whose diff Git cannot make is an error, not a waiting file shown
/// with no diff.
#[test]
fn a_failed_diff_fails_waiting() {
    let source = source();
    let files = [file("agents/a\0.md", "x\n")];
    assert!(matches!(
        waiting(None, &source, &files),
        Err(FactoryStoreError::Diff(_))
    ));
}

/// An approval records the content that was reviewed: bytes whose digest is
/// not the reviewed one (the tip moved after the review) are a conflict.
#[test]
fn an_approval_records_only_the_content_that_was_reviewed() {
    let dir = tempfile::tempdir().unwrap();
    let store = created(dir.path());
    let source = source();
    let moved = store.approve(
        &source,
        AGENT,
        b"d2\n",
        digest("d1\n"),
        PriorState::Absent,
        ApprovedBy::Approve,
        at(),
    );
    assert!(
        matches!(&moved, Err(FactoryStoreError::Conflict { path }) if path == AGENT),
        "{moved:?}"
    );
    assert!(store.approved(&source, AGENT).unwrap().is_none());

    // In a batch, the mismatch writes nothing of the other entries.
    let good = ApprovalEntry::file(
        &source,
        AGENT,
        b"a\n",
        digest("a\n"),
        PriorState::Absent,
        ApprovedBy::Write,
        at(),
    );
    let bad = ApprovalEntry::file(
        &source,
        ".manyhands/factory/agents/b.md",
        b"d2\n",
        digest("d1\n"),
        PriorState::Absent,
        ApprovedBy::Write,
        at(),
    );
    assert!(matches!(
        store.approve_all(&[good, bad]),
        Err(FactoryStoreError::Conflict { .. })
    ));
    assert!(store.approved(&source, AGENT).unwrap().is_none());

    approve(&store, &source, AGENT, "d2\n");
    assert_eq!(
        store.approved(&source, AGENT).unwrap().unwrap().digest,
        digest("d2\n")
    );
}

/// A source whose text `parse` would shorten (`.git.git` loses one `.git`
/// on each parse) is stored and read back as written; a stored source that
/// is no normalised URL is corrupt, never a panic; the digest of a workflow
/// row is checked as `approved` checks it.
#[test]
fn approved_coverage_reads_odd_sources_and_refuses_corrupt_rows() {
    let dir = tempfile::tempdir().unwrap();
    let store = created(dir.path());
    let odd = RepositoryUrl::parse("host:a.git.git").unwrap();
    assert_eq!(odd.as_str(), "host/a.git");
    approve(
        &store,
        &odd,
        WORKFLOW_PATH,
        &format!("{HEAD}serves = [\"host:org/x\"]\n"),
    );
    // Whitespace in a path is a URL `parse` produces, so it reads back.
    let spaced = RepositoryUrl::parse("host:org/my repo").unwrap();
    let nbsp = RepositoryUrl::parse("host:org/my\u{a0}repo").unwrap();
    for url in [&spaced, &nbsp] {
        approve(&store, url, WORKFLOW_PATH, HEAD);
    }
    let coverage = approved_coverage(&store).unwrap();
    assert!(coverage.has_workflow(&spaced));
    assert!(coverage.has_workflow(&nbsp));
    assert_ne!(spaced, nbsp);
    assert!(coverage.has_workflow(&odd));
    assert_eq!(
        coverage.serves(&odd),
        [RepositoryUrl::parse("host:org/x").unwrap()]
    );

    let connection = Connection::open(dir.path().join("store.sqlite3")).unwrap();
    let insert = |source: &str, digest: DefinitionDigest, content: &[u8]| {
        connection
            .execute(
                "INSERT INTO definition_approvals
                    (source, path, digest, content, approved_at, approved_by, removed)
                 VALUES (?1, ?2, ?3, ?4, '2027-01-15T08:00:00Z', 'approve', 0)",
                rusqlite::params![source, WORKFLOW_PATH, digest.to_hex(), content],
            )
            .unwrap();
    };
    for source in ["", "host", "/org/repo", "host/", "ho st/a", "host/a\u{1}b"] {
        insert(source, digest(HEAD), HEAD.as_bytes());
        assert!(
            matches!(
                approved_coverage(&store),
                Err(FactoryStoreError::Corrupt(_))
            ),
            "{source:?}"
        );
        connection
            .execute(
                "DELETE FROM definition_approvals WHERE source = ?1",
                [source],
            )
            .unwrap();
    }
    assert!(approved_coverage(&store).is_ok());

    insert("host/mismatch", digest("other\n"), HEAD.as_bytes());
    assert!(matches!(
        approved_coverage(&store),
        Err(FactoryStoreError::Corrupt(_))
    ));
}

/// `factory approve --digest` answers `already_applied` when the store holds
/// the digest: an approved file's, or an approved removal's token, under any
/// source and path; a store without the approvals table, or without the
/// digest, holds none.
#[test]
fn the_store_says_whether_it_holds_a_digest() {
    let dir = tempfile::tempdir().unwrap();
    assert!(
        !FactoryStore::open_existing(dir.path())
            .unwrap()
            .is_some_and(|store| store.holds_digest(&digest("a\n")).unwrap())
    );
    let store = created(dir.path());
    let source = source();
    assert!(!store.holds_digest(&digest("a\n")).unwrap());
    approve(&store, &source, AGENT, "a\n");
    assert!(store.holds_digest(&digest("a\n")).unwrap());
    // One version per file: the digest of the replaced content is gone.
    approve(&store, &source, AGENT, "b\n");
    assert!(!store.holds_digest(&digest("a\n")).unwrap());
    assert!(store.holds_digest(&digest("b\n")).unwrap());
    // A removal's token is held once the removal is approved.
    approve(&store, &source, WORKFLOW_PATH, HEAD);
    let token = DefinitionDigest::removal(&source, WORKFLOW_PATH, &digest(HEAD));
    assert!(!store.holds_digest(&token).unwrap());
    store
        .approve_all(&[ApprovalEntry::removal(
            &source,
            WORKFLOW_PATH,
            &digest(HEAD),
            ApprovedBy::Approve,
            at(),
        )])
        .unwrap();
    assert!(store.holds_digest(&token).unwrap());
}

/// A waiting file carries the row it was read against, so that approving it
/// expects exactly that row: none, an approved version (a change, or a
/// removal of the workflow), or an approved removal (the file added again).
#[test]
fn a_waiting_file_carries_the_row_it_was_read_against() {
    let dir = tempfile::tempdir().unwrap();
    let store = created(dir.path());
    let source = source();
    let prior = |files: &[DefinitionFile]| -> Vec<PriorState> {
        waiting(Some(&store), &source, files)
            .unwrap()
            .iter()
            .map(|entry| entry.prior)
            .collect()
    };

    assert_eq!(prior(&[file(AGENT, "a\n")]), vec![PriorState::Absent]);
    approve(&store, &source, AGENT, "a\n");
    assert_eq!(
        prior(&[file(AGENT, "b\n")]),
        vec![PriorState::Approved(digest("a\n"))]
    );

    approve(&store, &source, WORKFLOW_PATH, HEAD);
    assert_eq!(
        prior(&[]),
        vec![PriorState::Approved(digest(HEAD))],
        "the removal of the approved workflow"
    );
    store
        .approve_all(&[ApprovalEntry::removal(
            &source,
            WORKFLOW_PATH,
            &digest(HEAD),
            ApprovedBy::Approve,
            at(),
        )])
        .unwrap();
    let token = DefinitionDigest::removal(&source, WORKFLOW_PATH, &digest(HEAD));
    assert_eq!(
        prior(&[file(WORKFLOW_PATH, HEAD)]),
        vec![PriorState::Removed(token)],
        "the workflow present again after its removal was approved"
    );
}
