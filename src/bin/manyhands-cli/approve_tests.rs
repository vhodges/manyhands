use std::path::PathBuf;

use manyhands::factory::{
    ApprovedBy, DefinitionDigest, DefinitionFile, DefinitionSet, FactoryStore, PriorState,
    RegisteredSet, RepositoryUrl,
};
use time::OffsetDateTime;

use super::*;

const WORKFLOW: &str = ".manyhands/factory/workflow.toml";
const AGENT_A: &str = ".manyhands/factory/agents/a.md";
const AGENT_B: &str = ".manyhands/factory/agents/b.md";

fn now() -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(1_800_000_000).unwrap()
}

fn url(text: &str) -> RepositoryUrl {
    RepositoryUrl::parse(text).unwrap()
}

fn digest(text: &str) -> DefinitionDigest {
    DefinitionDigest::of(text.as_bytes())
}

fn set(files: &[(&str, &str)]) -> Option<DefinitionSet> {
    Some(DefinitionSet {
        workflow: None,
        files: files
            .iter()
            .map(|(path, text)| DefinitionFile {
                path: (*path).to_owned(),
                bytes: Some(text.as_bytes().to_vec()),
                digest: Some(digest(text)),
            })
            .collect(),
        agents: Vec::new(),
        problems: Vec::new(),
    })
}

/// A registration at `root` with a published tip of `files`.
fn clone(root: &str, source: &str, files: &[(&str, &str)]) -> RegisteredSet {
    RegisteredSet {
        root: PathBuf::from(root),
        url: Some(url(source)),
        pull_request: false,
        tip_exists: true,
        has_configuration: true,
        set: Ok(set(files)),
    }
}

fn approve(store: &FactoryStore, source: &str, path: &str, text: &str) {
    let source = url(source);
    let prior = match store.approved(&source, path).unwrap() {
        None => PriorState::Absent,
        Some(row) if row.removed => PriorState::Removed(row.digest),
        Some(row) => PriorState::Approved(row.digest),
    };
    store
        .approve(
            &source,
            path,
            text.as_bytes(),
            digest(text),
            prior,
            ApprovedBy::Approve,
            now(),
        )
        .unwrap();
}

/// Each `(source, path, digest)` is one entry with every registration that
/// holds it; a registration with no published primary, no URL, a pending
/// setup or an unreadable set is unread and offers no removal of what its
/// source has approved (ruling 3-6); one whose published tip has no factory
/// directory does.
#[test]
fn the_listing_is_one_entry_per_source_path_and_digest() {
    let dir = tempfile::tempdir().unwrap();
    let store = FactoryStore::open_or_create(dir.path()).unwrap();
    // Approved workflows of the two other sources.
    approve(&store, "host:org/unpublished", WORKFLOW, "w\n");
    approve(&store, "host:org/deleted", WORKFLOW, "w\n");

    let mut unpublished = clone("/d", "host:org/unpublished", &[]);
    unpublished.tip_exists = false;
    unpublished.set = Ok(None);
    let mut no_url = clone("/e", "host:org/x", &[]);
    no_url.url = None;
    let mut unreadable = clone("/f", "host:org/x", &[]);
    unreadable.set = Err(ResultCode::InvalidConfiguration);
    let mut pending = clone("/g", "host:org/x", &[]);
    pending.has_configuration = false;
    pending.url = None;
    let mut emptied = clone("/h", "host:org/deleted", &[]);
    emptied.set = Ok(None);
    let sets = [
        clone(
            "/a",
            "host:org/hub",
            &[(WORKFLOW, "one\n"), (AGENT_A, "x\n")],
        ),
        clone("/b", "host:org/hub", &[(WORKFLOW, "one\n")]),
        clone("/c", "host:org/hub", &[(WORKFLOW, "two\n")]),
        unpublished,
        no_url,
        unreadable,
        pending,
        emptied,
    ];

    let found = listing(&sets, Some(&store)).unwrap();
    let rows: Vec<(String, String, String, Vec<String>)> = found
        .waiting
        .iter()
        .map(|entry| {
            (
                entry.file.source.as_str().to_owned(),
                entry.file.path.clone(),
                format!(
                    "{:?}",
                    (entry.file.change, entry.file.digest == digest("one\n"))
                ),
                entry.roots.clone(),
            )
        })
        .collect();
    let hub = url("host:org/hub").as_str().to_owned();
    let deleted = url("host:org/deleted").as_str().to_owned();
    assert_eq!(
        rows,
        vec![
            (
                hub.clone(),
                WORKFLOW.to_owned(),
                "(Added, true)".to_owned(),
                vec!["/a".to_owned(), "/b".to_owned()]
            ),
            (
                hub.clone(),
                AGENT_A.to_owned(),
                "(Added, false)".to_owned(),
                vec!["/a".to_owned()]
            ),
            (
                hub,
                WORKFLOW.to_owned(),
                "(Added, false)".to_owned(),
                vec!["/c".to_owned()]
            ),
            (
                deleted,
                WORKFLOW.to_owned(),
                "(Removed, false)".to_owned(),
                vec!["/h".to_owned()]
            ),
        ]
    );
    let unread: Vec<(&str, &str, Option<&str>)> = found
        .unread
        .iter()
        .map(|entry| {
            (
                entry.root.as_str(),
                entry.reason.as_str(),
                entry.code.map(ResultCode::as_str),
            )
        })
        .collect();
    assert_eq!(
        unread,
        vec![
            ("/d", "no_published_primary", None),
            ("/e", "no_url", None),
            ("/f", "unreadable", Some("invalid_configuration")),
            ("/g", "setup_pending", None),
        ]
    );
}

/// Every entry under the digest is approved in one transaction: a row that
/// another process changed after the listing is `external_change` and
/// nothing is approved, not even the entries whose rows did not change.
#[test]
fn a_row_changed_after_the_listing_is_external_change_and_approves_nothing() {
    let dir = tempfile::tempdir().unwrap();
    FactoryStore::open_or_create(dir.path()).unwrap();
    // Two agent files with the same content have the same digest.
    let sets = [clone(
        "/a",
        "host:org/hub",
        &[(AGENT_A, "same\n"), (AGENT_B, "same\n")],
    )];
    let wanted = Some(digest("same\n"));

    let stale = answer(
        &sets,
        Some(dir.path()),
        true,
        wanted,
        now(),
        // Another process approves the second file's content meanwhile.
        || {
            let other = FactoryStore::open_or_create(dir.path()).unwrap();
            approve(&other, "host:org/hub", AGENT_B, "elsewhere\n");
        },
    )
    .unwrap_err();
    assert_eq!(stale.code(), ResultCode::ExternalChange);
    let store = FactoryStore::open_existing(dir.path()).unwrap().unwrap();
    assert!(
        store
            .approved(&url("host:org/hub"), AGENT_A)
            .unwrap()
            .is_none(),
        "the first file was approved although the second row changed"
    );
    assert_eq!(
        store
            .approved(&url("host:org/hub"), AGENT_B)
            .unwrap()
            .unwrap()
            .digest,
        digest("elsewhere\n")
    );

    // Run again with nothing in between: both files, one answer.
    let fresh = tempfile::tempdir().unwrap();
    let approved = answer(&sets, Some(fresh.path()), true, wanted, now(), || {}).unwrap();
    assert_eq!(approved.code, ResultCode::Ok);
    let store = FactoryStore::open_existing(fresh.path()).unwrap().unwrap();
    for path in [AGENT_A, AGENT_B] {
        assert_eq!(
            store
                .approved(&url("host:org/hub"), path)
                .unwrap()
                .unwrap()
                .digest,
            digest("same\n")
        );
    }
    assert_eq!(approved.data.unwrap().approved.len(), 2);
}

/// A row of the table: its label, the registrations, and the entries (the
/// change and the roots) the listing gives.
type Row<'a> = (&'a str, Vec<RegisteredSet>, Vec<(&'a str, Vec<&'a str>)>);

/// A clone whose published tip lacks the workflow removes nothing a readable
/// clone of the same URL still holds (ruling 10-1): the file is `removed`
/// only when no readable registration of the URL holds it, and then once,
/// with every root that lacks it.
#[test]
fn a_removal_is_listed_only_when_no_readable_clone_of_the_url_holds_the_file() {
    let source = "host:org/hub";
    let empty = |root: &str| {
        let mut clone = clone(root, source, &[]);
        clone.set = Ok(None);
        clone
    };
    let unreadable = |root: &str| {
        let mut clone = clone(root, source, &[]);
        clone.set = Err(ResultCode::InvalidConfiguration);
        clone
    };
    let mut kept = clone("/x", source, &[]);
    // A file held with no bytes (one the reader could not take) still holds
    // the path.
    kept.set = Ok(Some(DefinitionSet {
        workflow: None,
        files: vec![DefinitionFile {
            path: WORKFLOW.to_owned(),
            bytes: None,
            digest: None,
        }],
        agents: Vec::new(),
        problems: Vec::new(),
    }));
    let rows: Vec<Row> = vec![
        (
            "a clone holds the approved version, one lacks it",
            vec![
                clone("/x", source, &[(WORKFLOW, "approved\n")]),
                empty("/y"),
            ],
            vec![],
        ),
        (
            "a clone holds another version, one lacks it",
            vec![clone("/x", source, &[(WORKFLOW, "newer\n")]), empty("/y")],
            vec![("Changed", vec!["/x"])],
        ),
        (
            "a clone holds a file with no bytes, one lacks it",
            vec![kept, empty("/y")],
            vec![],
        ),
        (
            "both lack it",
            vec![empty("/x"), empty("/y")],
            vec![("Removed", vec!["/x", "/y"])],
        ),
        (
            "an unreadable clone does not hold it",
            vec![unreadable("/x"), empty("/y")],
            vec![("Removed", vec!["/y"])],
        ),
    ];
    for (label, sets, expected) in rows {
        let dir = tempfile::tempdir().unwrap();
        let store = FactoryStore::open_or_create(dir.path()).unwrap();
        approve(&store, source, WORKFLOW, "approved\n");
        let found = listing(&sets, Some(&store)).unwrap();
        let rows: Vec<(String, Vec<String>)> = found
            .waiting
            .iter()
            .map(|entry| (format!("{:?}", entry.file.change), entry.roots.clone()))
            .collect();
        let expected: Vec<(String, Vec<String>)> = expected
            .into_iter()
            .map(|(change, roots)| {
                (
                    change.to_owned(),
                    roots.into_iter().map(str::to_owned).collect(),
                )
            })
            .collect();
        assert_eq!(rows, expected, "{label}");
    }
}

/// One digest waiting in two sources, whose rows differ (none, and another
/// version), is approved with each source's own prior row: a prior shared
/// between them would be a conflict, and nothing would be approved.
#[test]
fn one_digest_in_two_sources_is_approved_against_each_source_s_own_row() {
    let dir = tempfile::tempdir().unwrap();
    let store = FactoryStore::open_or_create(dir.path()).unwrap();
    approve(&store, "host:org/second", WORKFLOW, "old\n");
    let sets = [
        clone("/a", "host:org/first", &[(WORKFLOW, "new\n")]),
        clone("/b", "host:org/second", &[(WORKFLOW, "new\n")]),
    ];
    let approved = answer(
        &sets,
        Some(dir.path()),
        true,
        Some(digest("new\n")),
        now(),
        || {},
    )
    .unwrap();
    assert_eq!(approved.code, ResultCode::Ok);
    assert_eq!(approved.data.unwrap().approved.len(), 2);
    let store = FactoryStore::open_existing(dir.path()).unwrap().unwrap();
    for source in ["host:org/first", "host:org/second"] {
        assert_eq!(
            store
                .approved(&url(source), WORKFLOW)
                .unwrap()
                .unwrap()
                .digest,
            digest("new\n"),
            "{source}"
        );
    }
}
