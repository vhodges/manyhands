use super::*;
use crate::repository::read::{ReadinessDto, ReadinessReasonCode, ReadinessReasonDto};

fn digest(input: &[u8]) -> String {
    format!("v1:{}", blake3::hash(input).to_hex())
}

fn length(bytes: &[u8]) -> [u8; 8] {
    (bytes.len() as u64).to_le_bytes()
}

#[test]
fn observation_token_is_the_digest_of_the_documented_bytes() {
    let (branch, path, source) = ("main", "docs/a.md", b"---\nid: x\n---\nbody\n".as_slice());
    let mut with_branch = vec![1];
    with_branch.extend(length(branch.as_bytes()));
    with_branch.extend(branch.as_bytes());
    let mut rest = Vec::new();
    rest.extend(length(path.as_bytes()));
    rest.extend(path.as_bytes());
    rest.extend(length(source));
    rest.extend(source);
    let mut without_branch = vec![0];
    with_branch.extend(&rest);
    without_branch.extend(&rest);

    let token = observation_token(Some(branch), path, source);

    assert_eq!(token, digest(&with_branch));
    assert_eq!(
        observation_token(None, path, source),
        digest(&without_branch)
    );
    assert_eq!(token.len(), 3 + 64);
    assert_eq!(token, token.to_lowercase());
    // Pinned: this value is part of what a caller stores and sends back.
    assert_eq!(
        observation_token(Some("main"), "docs/a.md", b"source"),
        "v1:8d41b412a774defa1e4bfb8c7a4512f2a1d907c0303c238e2eb81856ce10f50c"
    );
}

#[test]
fn observation_token_changes_with_the_branch_the_path_and_the_source() {
    let token = observation_token(Some("main"), "docs/a.md", b"source");

    assert_eq!(
        token,
        observation_token(Some("main"), "docs/a.md", b"source")
    );
    for other in [
        observation_token(Some("other"), "docs/a.md", b"source"),
        observation_token(None, "docs/a.md", b"source"),
        observation_token(Some(""), "docs/a.md", b"source"),
        observation_token(Some("main"), "docs/b.md", b"source"),
        observation_token(Some("main"), "docs/a.md", b"source "),
        observation_token(Some("main"), "docs/a.md", b""),
        // The same bytes, divided differently between the parts.
        observation_token(Some("maind"), "ocs/a.md", b"source"),
        observation_token(Some("main"), "docs/a.mds", b"ource"),
        observation_token(Some("main"), "docs/a.mdsource", b""),
    ] {
        assert_ne!(other, token);
    }
}

#[test]
fn only_document_and_ticket_paths_name_an_item_file() {
    let id = "01ARZ3NDEKTSV4RRFFQ69G5FAV";
    let kind = canonical_item_kind;

    assert_eq!(kind("docs/a.md"), Some(ItemDtoKind::Document));
    assert_eq!(kind("docs/a/b/c.md"), Some(ItemDtoKind::Document));
    assert_eq!(
        kind(&format!(".manyhands/tickets/{id}/ticket.md")),
        Some(ItemDtoKind::Ticket)
    );
    for path in [
        "",
        "/docs/a.md",
        "../docs/a.md",
        "docs/../a.md",
        "docs/./a.md",
        "docs//a.md",
        "docs/a.md/",
        "docs",
        "docs/a.txt",
        "a.md",
        ".manyhands/config.toml",
        ".manyhands/tickets/ticket.md",
        ".manyhands/tickets/x/ticket.md",
        &format!(".manyhands/tickets/{id}/other.md"),
        &format!(".manyhands/tickets/{id}/ticket.md/x"),
        &format!(".manyhands/comments/{id}/{id}.md"),
        &format!(".manyhands/worktrees/{id}/docs/a.md"),
        "docs\\a.md",
    ] {
        assert_eq!(kind(path), None, "{path:?}");
    }
}

/// A graph of no tickets, for a filter that does not ask about readiness.
fn no_graph() -> TicketGraph {
    TicketGraph::new(Vec::new())
}

fn context(worktree: &str) -> StoredContext {
    StoredContext {
        kind: ItemContextKind::Primary,
        branch: Some("main".to_owned()),
        worktree: worktree.to_owned(),
        head_oid: None,
    }
}

fn index() -> IndexStateDto {
    index_state(false, Some(0), true, false)
}

// A context the index stores as invalid is never an item context a read may
// use: it reads as the kind no read acts on, the one a context that could not
// be verified has, and no stored kind is refused for being new.
#[test]
fn an_invalid_stored_context_kind_reads_as_a_context_no_read_acts_on() {
    for (stored, kind) in [
        ("primary", ItemContextKind::Primary),
        ("unverified", ItemContextKind::Unverified),
        ("active", ItemContextKind::Active),
        ("invalid", ItemContextKind::Unverified),
    ] {
        assert_eq!(stored_context_kind(stored).unwrap(), kind, "{stored}");
    }
    assert!(stored_context_kind("Invalid").is_err());
    assert!(stored_context_kind("").is_err());
}

#[test]
fn the_index_state_is_never_refreshed_only_when_nothing_was_ever_stored() {
    for (refresh_required, refreshed_at, has_contexts, state) in [
        (true, None, false, IndexState::NeverRefreshed),
        (false, None, false, IndexState::NeverRefreshed),
        // Written before refresh times were recorded: rows, and no time.
        (true, None, true, IndexState::Stale),
        (false, None, true, IndexState::Stale),
        (true, Some(0), true, IndexState::Stale),
        (false, Some(0), true, IndexState::Current),
        (true, Some(0), false, IndexState::Stale),
        (false, Some(0), false, IndexState::Current),
    ] {
        let index = index_state(refresh_required, refreshed_at, has_contexts, false);
        assert_eq!(
            index.state, state,
            "{refresh_required} {refreshed_at:?} {has_contexts}"
        );
        assert_eq!(index.refreshed_at.is_some(), refreshed_at.is_some());
    }
    assert_eq!(
        index_state(false, Some(1_700_000_000), true, false)
            .refreshed_at
            .as_deref(),
        Some("2023-11-14T22:13:20Z")
    );
    // Only a current index becomes stale; what is worse stays what it is.
    assert_eq!(
        behind(&index_state(false, Some(0), true, false)).state,
        IndexState::Stale
    );
    assert_eq!(
        behind(&index_state(true, Some(0), true, false)).state,
        IndexState::Stale
    );
    assert_eq!(
        behind(&index_state(true, None, false, false)).state,
        IndexState::NeverRefreshed
    );
}

#[test]
fn a_plain_relative_path_has_only_normal_components_outside_the_worktrees() {
    for path in [
        "docs/a.md",
        "a",
        ".manyhands/tickets/not-an-id/ticket.md",
        ".manyhands/worktreesx/a",
        ".git/config",
    ] {
        assert!(is_plain_relative(path), "{path:?}");
    }
    for path in [
        "",
        "/",
        "/docs/a.md",
        "docs//a.md",
        "docs/a.md/",
        "./docs/a.md",
        "docs/./a.md",
        "..",
        "../a.md",
        "docs/../a.md",
        "docs/..",
        "docs\\a.md",
        "docs/a\0b.md",
        ".manyhands/worktrees",
        ".manyhands/worktrees/x/docs/a.md",
    ] {
        assert!(!is_plain_relative(path), "{path:?}");
    }
}

#[test]
fn a_file_that_is_not_text_or_not_an_item_keeps_only_its_problem_code() {
    let sentinel = "SENTINEL-2b6f";
    let parse = |bytes: &[u8]| {
        parse_file(
            ReadSource::of(bytes.to_vec(), "docs/a.md"),
            "docs/a.md",
            &context("/r"),
            &index(),
            &Related::of(&[], PrimaryClosures::default(), &[]),
        )
    };

    let ParsedFile::Nonconforming { code, source } = parse(&[0xff, 0xfe]) else {
        panic!("bytes that are not UTF-8 are not an item");
    };
    assert_eq!((code, source), (ProblemCode::SourceUnreadable, None));

    let text = format!("---\n{sentinel}: 1\n{sentinel}: 2\n---\n");
    let ParsedFile::Nonconforming { code, source } = parse(text.as_bytes()) else {
        panic!("a key given twice is not an item");
    };
    assert_eq!(code, ProblemCode::MalformedFrontMatter);
    assert_eq!(source.as_deref(), Some(text.as_str()));
    // The parser's message does repeat the key, which is why it is dropped.
    let message = canonical::parse_item(Path::new("docs/a.md"), &text)
        .unwrap_err()
        .message;
    assert!(message.contains(sentinel), "{message}");
}

#[test]
fn nonconforming_entries_need_a_conformity_code_at_an_item_path_with_no_item() {
    let item = |worktree: &str, path: &str| StoredItem {
        row_id: 0,
        context: context(worktree),
        id: "01ARZ3NDEKTSV4RRFFQ69G5FAV".to_owned(),
        kind: ItemDtoKind::Document,
        path: path.to_owned(),
        title: "T".to_owned(),
        ticket_type: None,
        status: None,
        project: None,
        team: None,
        closed_at: None,
        closed_by: None,
        fields: Default::default(),
        unknown: UnknownMetadata::default(),
        relationships: Relationships::default(),
        activity_at: 0,
        change_source: ChangeSource::GitCommit,
    };
    let stored_problem = |worktree: &str, path: &str, code| StoredProblem {
        context: context(worktree),
        path: path.to_owned(),
        code,
    };
    let items = [item("/r", "docs/listed.md")];
    let problems = [
        stored_problem("/r", "docs/a.md", ProblemCode::MissingField),
        stored_problem("/r", "docs/a.md", ProblemCode::InvalidField),
        // Stored twice, listed once.
        stored_problem("/r", "docs/a.md", ProblemCode::MissingField),
        stored_problem("/r", "docs/listed.md", ProblemCode::DuplicateId),
        stored_problem("/r", "docs/source.md", ProblemCode::SourceUnreadable),
        stored_problem("/r", "docs/unknown.md", ProblemCode::UnknownProblem),
        stored_problem("/r", "notes/a.md", ProblemCode::InvalidPath),
        stored_problem(
            "/r",
            ".manyhands/tickets/x/ticket.md",
            ProblemCode::InvalidPath,
        ),
        // The same path in another context is another file.
        stored_problem("/w", "docs/a.md", ProblemCode::MissingField),
        stored_problem("/w", "docs/listed.md", ProblemCode::MissingField),
    ];
    let entries = |kind| {
        nonconforming_entries(kind, &items, &problems, &index())
            .into_iter()
            .map(|entry| {
                (
                    entry.context.worktree.clone(),
                    entry.path.clone(),
                    entry.problems.iter().map(|problem| problem.code).collect(),
                )
            })
            .collect::<Vec<(String, String, Vec<ProblemCode>)>>()
    };
    let entry = |worktree: &str, path: &str, codes: &[ProblemCode]| {
        (worktree.to_owned(), path.to_owned(), codes.to_vec())
    };

    assert_eq!(
        entries(ItemDtoKind::Document),
        [
            entry(
                "/r",
                "docs/a.md",
                &[ProblemCode::MissingField, ProblemCode::InvalidField]
            ),
            entry("/w", "docs/a.md", &[ProblemCode::MissingField]),
            entry("/w", "docs/listed.md", &[ProblemCode::MissingField]),
        ]
    );
    assert_eq!(
        entries(ItemDtoKind::Ticket),
        [entry(
            "/r",
            ".manyhands/tickets/x/ticket.md",
            &[ProblemCode::InvalidPath]
        )]
    );
    for entry in nonconforming_entries(ItemDtoKind::Document, &items, &problems, &index()) {
        assert_eq!(entry.id, None);
        assert_eq!(entry.kind, ItemDtoKind::Document);
        assert!(
            entry
                .problems
                .iter()
                .all(|problem| problem.path.as_deref() == Some(&entry.path))
        );
    }
}

#[test]
fn ticket_filters_compare_whole_values_and_closure_reads_only_closed_at() {
    let ticket = |status: &str, closed_at| StoredItem {
        row_id: 0,
        context: context("/r"),
        id: "01ARZ3NDEKTSV4RRFFQ69G5FAV".to_owned(),
        kind: ItemDtoKind::Ticket,
        path: "p".to_owned(),
        title: "T".to_owned(),
        ticket_type: Some("task".to_owned()),
        status: Some(status.to_owned()),
        project: None,
        team: None,
        closed_at,
        closed_by: None,
        fields: Default::default(),
        unknown: UnknownMetadata::default(),
        relationships: Relationships::default(),
        activity_at: 0,
        change_source: ChangeSource::GitCommit,
    };
    let text = |value: &str| vec![value.to_owned()];
    let closure = |closure| TicketFilter {
        closure,
        ..Default::default()
    };
    let says_closed = ticket("closed", None);
    // In the primary's context: its own closure closes it.
    let is_closed = ticket("open", Some(1));
    // In an item's worktree, with no closure in the primary's copy.
    let is_closing = StoredItem {
        context: StoredContext {
            kind: ItemContextKind::Active,
            ..context("/r/.manyhands/worktrees/x")
        },
        ..ticket("open", Some(1))
    };
    // The state a read gives each of them is derived from both copies.
    let primary = PrimaryClosures::default();
    let matches = |filter: &TicketFilter, row: &StoredItem| {
        filter.matches(row, row.closure_state(&primary), &no_graph())
    };
    assert_eq!(says_closed.closure_state(&primary), ClosureState::Open);
    assert_eq!(is_closed.closure_state(&primary), ClosureState::Closed);
    assert_eq!(is_closing.closure_state(&primary), ClosureState::Closing);

    assert!(matches(&closure(ClosureFilter::Open), &says_closed));
    assert!(!matches(&closure(ClosureFilter::Closed), &says_closed));
    assert!(matches(&closure(ClosureFilter::Closed), &is_closed));
    assert!(!matches(&closure(ClosureFilter::Open), &is_closed));
    assert!(matches(&closure(ClosureFilter::All), &says_closed));
    assert!(matches(&closure(ClosureFilter::All), &is_closed));
    // A closing ticket is open, and is closing, and is not closed.
    assert!(matches(&closure(ClosureFilter::Open), &is_closing));
    assert!(matches(&closure(ClosureFilter::Closing), &is_closing));
    assert!(!matches(&closure(ClosureFilter::Closed), &is_closing));
    assert!(matches(&closure(ClosureFilter::All), &is_closing));
    assert!(!matches(&closure(ClosureFilter::Closing), &says_closed));
    assert!(!matches(&closure(ClosureFilter::Closing), &is_closed));
    // A filter on a field the ticket does not have matches nothing.
    let by_project = TicketFilter {
        project: text("alpha"),
        ..Default::default()
    };
    assert!(!matches(&by_project, &is_closed));
    for (status, expected) in [("open", true), ("Open", false), ("ope", false), ("", false)] {
        let filter = TicketFilter {
            status: text(status),
            ..Default::default()
        };
        assert_eq!(matches(&filter, &is_closed), expected, "{status:?}");
    }
}

#[test]
fn field_filters_match_any_of_within_and_all_across() {
    let fields = |queue: Option<&str>, priority, assignee: Option<&str>| StoredFields {
        queue: queue.map(str::to_owned),
        priority,
        assignee: assignee.map(str::to_owned),
        ..Default::default()
    };
    let ticket = |team: Option<&str>, fields| StoredItem {
        ticket_type: Some("task".to_owned()),
        status: Some("open".to_owned()),
        project: Some("alpha".to_owned()),
        team: team.map(str::to_owned),
        fields,
        ..stored("01ARZ3NDEKTSV4RRFFQ69G5FAV", ItemDtoKind::Ticket, None)
    };
    let strings = |values: &[&str]| values.iter().map(|text| (*text).to_owned()).collect();
    // Index 0 has every field, 1 has other values, 2 has none of the three.
    let rows = [
        ticket(Some("core"), fields(Some("fast"), Some(1), Some("ada"))),
        ticket(Some("web"), fields(Some("slow"), Some(7), Some("bob"))),
        ticket(None, fields(None, None, None)),
    ];
    let document = StoredItem {
        ticket_type: None,
        ..stored("01ARZ3NDEKTSV4RRFFQ69G5FAW", ItemDtoKind::Document, None)
    };
    let selected = |filter: &TicketFilter| -> Vec<usize> {
        rows.iter()
            .enumerate()
            .filter(|(_, row)| filter.matches(row, ClosureState::Open, &no_graph()))
            .map(|(index, _)| index)
            .collect()
    };
    let anyof = |values: &[&str]| PresenceFilter::AnyOf(strings(values));
    let cases: Vec<(&str, TicketFilter, Vec<usize>)> = vec![
        ("no condition", TicketFilter::default(), vec![0, 1, 2]),
        (
            "one team",
            TicketFilter {
                team: strings(&["core"]),
                ..Default::default()
            },
            vec![0],
        ),
        (
            "two teams are any of",
            TicketFilter {
                team: strings(&["core", "web"]),
                ..Default::default()
            },
            vec![0, 1],
        ),
        (
            "a team is case-sensitive",
            TicketFilter {
                team: strings(&["Core"]),
                ..Default::default()
            },
            vec![],
        ),
        (
            "two statuses are any of",
            TicketFilter {
                status: strings(&["closed", "open"]),
                ..Default::default()
            },
            vec![0, 1, 2],
        ),
        (
            "one queue",
            TicketFilter {
                queue: anyof(&["slow"]),
                ..Default::default()
            },
            vec![1],
        ),
        (
            "two queues are any of",
            TicketFilter {
                queue: anyof(&["slow", "fast"]),
                ..Default::default()
            },
            vec![0, 1],
        ),
        (
            "a queue is case-sensitive",
            TicketFilter {
                queue: anyof(&["FAST"]),
                ..Default::default()
            },
            vec![],
        ),
        (
            "an empty queue never names a ticket",
            TicketFilter {
                queue: anyof(&[""]),
                ..Default::default()
            },
            vec![],
        ),
        (
            "no queue",
            TicketFilter {
                queue: PresenceFilter::Absent,
                ..Default::default()
            },
            vec![2],
        ),
        (
            "an assignee",
            TicketFilter {
                assignee: anyof(&["bob", "cy"]),
                ..Default::default()
            },
            vec![1],
        ),
        (
            "no assignee",
            TicketFilter {
                assignee: PresenceFilter::Absent,
                ..Default::default()
            },
            vec![2],
        ),
        (
            "one priority",
            TicketFilter {
                priority: vec![7],
                ..Default::default()
            },
            vec![1],
        ),
        (
            "two priorities are any of",
            TicketFilter {
                priority: vec![1, 7, 9],
                ..Default::default()
            },
            vec![0, 1],
        ),
        (
            "an empty list is no condition",
            TicketFilter {
                team: Vec::new(),
                priority: Vec::new(),
                queue: PresenceFilter::AnyOf(Vec::new()),
                assignee: PresenceFilter::AnyOf(Vec::new()),
                ..Default::default()
            },
            vec![0, 1, 2],
        ),
        (
            "two flags are both required",
            TicketFilter {
                team: strings(&["core", "web"]),
                queue: anyof(&["slow"]),
                ..Default::default()
            },
            vec![1],
        ),
        (
            "two flags that no ticket meets together",
            TicketFilter {
                team: strings(&["core"]),
                queue: anyof(&["slow"]),
                ..Default::default()
            },
            vec![],
        ),
        (
            "a present field and an absent one",
            TicketFilter {
                queue: PresenceFilter::Absent,
                assignee: anyof(&["ada"]),
                ..Default::default()
            },
            vec![],
        ),
    ];
    for (name, filter, expected) in cases {
        assert_eq!(selected(&filter), expected, "{name}");
    }
    // A document has no type, project, team or fields: a non-empty list
    // names none of it, and an empty one, or an absent field, takes it.
    let on_document =
        |filter: TicketFilter| filter.matches(&document, ClosureState::Open, &no_graph());
    for filter in [
        TicketFilter {
            ticket_type: strings(&["task"]),
            ..Default::default()
        },
        TicketFilter {
            ticket_type: strings(&[""]),
            ..Default::default()
        },
        TicketFilter {
            priority: vec![0],
            ..Default::default()
        },
        TicketFilter {
            queue: anyof(&["fast"]),
            ..Default::default()
        },
    ] {
        assert!(!on_document(filter.clone()), "{filter:?}");
    }
    assert!(on_document(TicketFilter::default()));
    assert!(on_document(TicketFilter {
        queue: PresenceFilter::Absent,
        assignee: PresenceFilter::Absent,
        ..Default::default()
    }));
}

const SELF: &str = "01ARZ3NDEKTSV4RRFFQ69G5FA0";
const OPEN: &str = "01ARZ3NDEKTSV4RRFFQ69G5FA1";
const CLOSED: &str = "01ARZ3NDEKTSV4RRFFQ69G5FA2";
const DOCUMENT: &str = "01ARZ3NDEKTSV4RRFFQ69G5FA3";
const ABSENT: &str = "01ARZ3NDEKTSV4RRFFQ69G5FA4";

fn stored(id: &str, kind: ItemDtoKind, closed_at: Option<i64>) -> StoredItem {
    StoredItem {
        row_id: 0,
        context: context("/r"),
        id: id.to_owned(),
        kind,
        path: "p".to_owned(),
        title: "T".to_owned(),
        ticket_type: None,
        status: None,
        project: None,
        team: None,
        closed_at,
        closed_by: None,
        fields: Default::default(),
        unknown: UnknownMetadata::default(),
        relationships: Relationships::default(),
        activity_at: 0,
        change_source: ChangeSource::GitCommit,
    }
}

const COMMENT: &str = "01ARZ3NDEKTSV4RRFFQ69G5FA5";

fn about(code: ProblemCode, target_id: Option<&str>) -> ProblemDto {
    ProblemDto {
        target_id: target_id.map(str::to_owned),
        ..problem(code, "p"),
        reason: None,
    }
}

#[test]
fn a_target_says_what_it_is_and_a_document_or_comment_is_not_a_ticket() {
    let rows = [
        // A status that says closed closes nothing.
        StoredItem {
            status: Some("closed".to_owned()),
            ..stored(OPEN, ItemDtoKind::Ticket, None)
        },
        stored(CLOSED, ItemDtoKind::Ticket, Some(1)),
        stored(DOCUMENT, ItemDtoKind::Document, None),
    ];
    // An ID that is both an item's and a comment's is the item's.
    let comments = [COMMENT.to_owned(), CLOSED.to_owned()];
    let related = Related::of(
        &rows.iter().collect::<Vec<_>>(),
        PrimaryClosures::of(&rows),
        &comments,
    );
    let dependency = |id: &str, state| DependencyDto {
        id: id.to_owned(),
        state,
    };
    let ticket = StoredItem {
        relationships: Relationships {
            slug: Some("mh-vh-k9x2b".to_owned()),
            parent: Some(ABSENT.to_owned()),
            deps: [ABSENT, DOCUMENT, CLOSED, COMMENT, OPEN]
                .map(str::to_owned)
                .to_vec(),
            problems: vec![
                (ProblemCode::RelationshipWrongType, None),
                (ProblemCode::InvalidSlug, None),
                (ProblemCode::RelationshipWrongType, None),
                (ProblemCode::DuplicateDependency, Some(OPEN.to_owned())),
                (ProblemCode::DuplicateDependency, Some(CLOSED.to_owned())),
                (ProblemCode::DuplicateDependency, Some(OPEN.to_owned())),
            ],
        },
        unknown: UnknownMetadata {
            not_representable: true,
            ..Default::default()
        },
        ..stored(SELF, ItemDtoKind::Ticket, None)
    };

    let dto = stored_item_dto(&ticket, &related, &index());

    assert_eq!(dto.slug.as_deref(), Some("mh-vh-k9x2b"));
    // A parent no context holds is still the parent, and says so.
    assert_eq!(
        dto.parent,
        Some(dependency(ABSENT, DependencyState::Unresolved))
    );
    // In the file's order, without the document and the comment.
    assert_eq!(
        dto.deps,
        [
            dependency(ABSENT, DependencyState::Unresolved),
            dependency(CLOSED, DependencyState::Closed),
            dependency(OPEN, DependencyState::Open),
        ]
    );
    // Blocked by what is unresolved and by what is open, in the file's
    // order; the closed ticket, the document and the comment block nothing.
    let reason = |code, id: &str| ReadinessReasonDto {
        code,
        ids: vec![id.to_owned()],
        complete: true,
    };
    let with_ticket = Related::of(
        &rows.iter().chain([&ticket]).collect::<Vec<_>>(),
        PrimaryClosures::of(&rows),
        &comments,
    );
    assert_eq!(
        stored_item_dto(&ticket, &with_ticket, &index()).readiness,
        Some(ReadinessDto {
            state: ReadinessState::Blocked,
            reasons: vec![
                reason(ReadinessReasonCode::UnresolvedDependency, ABSENT),
                reason(ReadinessReasonCode::OpenDependency, OPEN),
            ],
        })
    );
    // A document has no readiness, whatever its ID is to a ticket.
    let document = stored_item_dto(&rows[2], &related, &index());
    assert_eq!(document.readiness, None);
    // The item's own problems first. Problems alike in every way are one;
    // problems about different IDs are not.
    assert_eq!(
        dto.problems,
        [
            about(ProblemCode::MetadataNotRepresentable, None),
            about(ProblemCode::RelationshipWrongType, None),
            about(ProblemCode::InvalidSlug, None),
            about(ProblemCode::DuplicateDependency, Some(OPEN)),
            about(ProblemCode::DuplicateDependency, Some(CLOSED)),
            about(ProblemCode::RelationshipNotATicket, Some(DOCUMENT)),
            about(ProblemCode::RelationshipNotATicket, Some(COMMENT)),
        ]
    );

    for (parent, state) in [
        (OPEN, Some(DependencyState::Open)),
        (CLOSED, Some(DependencyState::Closed)),
        (DOCUMENT, None),
        (COMMENT, None),
    ] {
        let child = StoredItem {
            relationships: Relationships {
                parent: Some(parent.to_owned()),
                ..Default::default()
            },
            ..stored(SELF, ItemDtoKind::Ticket, None)
        };
        let dto = stored_item_dto(&child, &related, &index());
        assert_eq!(dto.parent, state.map(|state| dependency(parent, state)));
        let expected = match state {
            Some(_) => Vec::new(),
            None => vec![about(ProblemCode::RelationshipNotATicket, Some(parent))],
        };
        assert_eq!(dto.problems, expected, "{parent}");
    }
}

#[test]
fn the_slug_filter_matches_the_whole_short_code_without_regard_to_case() {
    let with_slug = StoredItem {
        relationships: Relationships {
            slug: Some("mh-vh-k9x2b".to_owned()),
            ..Default::default()
        },
        ..stored(SELF, ItemDtoKind::Ticket, None)
    };
    let without = stored(OPEN, ItemDtoKind::Ticket, None);
    let by_slug = |slug: &str| TicketFilter {
        slug: Some(slug.to_owned()),
        ..Default::default()
    };

    let matches = |filter: &TicketFilter, row: &StoredItem| {
        filter.matches(row, ClosureState::Open, &no_graph())
    };
    for (slug, expected) in [
        ("mh-vh-k9x2b", true),
        ("MH-VH-K9X2B", true),
        ("Mh-vH-k9X2b", true),
        ("vh-k9x2b", false),
        ("mh-vh-k9x2", false),
        ("k9x2b", false),
        ("", false),
    ] {
        assert_eq!(matches(&by_slug(slug), &with_slug), expected, "{slug:?}");
        assert!(!matches(&by_slug(slug), &without), "{slug:?}");
    }
    assert!(matches(&TicketFilter::default(), &without));
}

#[test]
fn each_relationship_problem_is_stored_under_its_registry_string() {
    let codes = canonical::RelationshipProblemCode::ALL.map(|code| {
        let registered = ProblemCode::from(code);
        assert_eq!(
            registered.stored(),
            Some(crate::repository::relationship_problem_code_name(code)),
            "{code:?}"
        );
        registered
    });
    assert_eq!(codes, RELATIONSHIP_PROBLEMS);
}

#[test]
fn each_field_problem_is_stored_under_its_registry_string() {
    let codes = canonical::FieldProblemCode::ALL.map(|code| {
        let registered = ProblemCode::from(code);
        assert_eq!(
            registered.stored(),
            Some(crate::repository::field_problem_code_name(code)),
            "{code:?}"
        );
        // A stored field problem reads back as itself.
        assert_eq!(
            ProblemCode::from_stored(registered.stored().unwrap()),
            registered
        );
        registered
    });
    assert_eq!(codes, FIELD_PROBLEMS);
}

fn related_to(id: &str, parent: Option<&str>, deps: &[&str], closed_at: Option<i64>) -> StoredItem {
    StoredItem {
        relationships: Relationships {
            parent: parent.map(str::to_owned),
            deps: deps.iter().map(|id| (*id).to_owned()).collect(),
            ..Default::default()
        },
        ..stored(id, ItemDtoKind::Ticket, closed_at)
    }
}

#[test]
fn the_readiness_filter_keeps_ready_or_blocked_tickets_and_never_a_closed_one() {
    let rows = [
        related_to(SELF, None, &[CLOSED], None),
        related_to(OPEN, None, &[SELF], None),
        related_to(CLOSED, None, &[ABSENT], Some(1)),
        // A document's ID blocks nothing and is ready for nothing.
        stored(DOCUMENT, ItemDtoKind::Document, None),
    ];
    let related = Related::of(
        &rows.iter().collect::<Vec<_>>(),
        PrimaryClosures::of(&rows),
        &[],
    );
    let kept = |readiness| {
        let filter = TicketFilter {
            readiness,
            ..Default::default()
        };
        rows.iter()
            .filter(|row| related.matches(&filter, row))
            .map(|row| row.id.as_str())
            .collect::<Vec<_>>()
    };

    assert_eq!(kept(None), [SELF, OPEN, CLOSED, DOCUMENT]);
    assert_eq!(kept(Some(ReadinessFilter::Ready)), [SELF]);
    assert_eq!(kept(Some(ReadinessFilter::Blocked)), [OPEN]);
    let state = |row: &StoredItem| {
        stored_item_dto(row, &related, &index())
            .readiness
            .map(|readiness| (readiness.state, readiness.reasons.len()))
    };
    assert_eq!(state(&rows[0]), Some((ReadinessState::Ready, 0)));
    assert_eq!(state(&rows[1]), Some((ReadinessState::Blocked, 1)));
    // Closed, though what it depends on is no ticket at all.
    assert_eq!(state(&rows[2]), Some((ReadinessState::Closed, 0)));
    assert_eq!(state(&rows[3]), None);
}

#[test]
fn a_ticket_on_a_parent_cycle_keeps_its_parent_and_says_so() {
    let rows = [
        related_to(SELF, Some(OPEN), &[], None),
        related_to(OPEN, Some(SELF), &[], None),
        // Under the cycle, not on it.
        related_to(CLOSED, Some(SELF), &[], Some(1)),
    ];
    let related = Related::of(
        &rows.iter().collect::<Vec<_>>(),
        PrimaryClosures::of(&rows),
        &[],
    );
    let dto = |row: &StoredItem| stored_item_dto(row, &related, &index());

    for (row, parent) in [(&rows[0], OPEN), (&rows[1], SELF)] {
        let dto = dto(row);
        assert_eq!(dto.parent.map(|parent| parent.id).as_deref(), Some(parent));
        assert_eq!(
            dto.problems,
            [about(ProblemCode::ParentCycle, Some(parent))]
        );
        // A parent never blocks.
        assert_eq!(
            dto.readiness.map(|readiness| readiness.state),
            Some(ReadinessState::Ready)
        );
    }
    assert_eq!(dto(&rows[2]).problems, []);
}

#[test]
fn a_file_decides_its_own_readiness_against_what_the_index_holds_of_the_rest() {
    // The index holds SELF as depending on nothing, and OPEN on SELF.
    let rows = [
        related_to(SELF, None, &[], None),
        related_to(OPEN, None, &[SELF], None),
        related_to(CLOSED, None, &[], Some(1)),
    ];
    let related = Related::of(
        &rows.iter().collect::<Vec<_>>(),
        PrimaryClosures::of(&rows),
        &[],
    );
    let read = |front_matter: &str| {
        let source = format!(
            "---\nmanyhands_managed: true\nmanyhands_kind: ticket\nid: {SELF}\ntitle: T\n\
             type: task\nstatus: open\n{front_matter}---\n"
        );
        let path = format!(".manyhands/tickets/{SELF}/ticket.md");
        let ParsedFile::Item { dto, .. } = parse_file(
            ReadSource::of(source.into_bytes(), &path),
            &path,
            &context("/r"),
            &index(),
            &related,
        ) else {
            panic!("the file is a ticket");
        };
        let readiness = dto.readiness.unwrap();
        (
            readiness.state,
            readiness
                .reasons
                .into_iter()
                .map(|reason| (reason.code, reason.ids))
                .collect::<Vec<_>>(),
        )
    };
    let ids = |ids: &[&str]| ids.iter().map(|id| (*id).to_owned()).collect::<Vec<_>>();

    assert_eq!(read(""), (ReadinessState::Ready, vec![]));
    assert_eq!(
        read(&format!("deps: [{CLOSED}]\n")),
        (ReadinessState::Ready, vec![])
    );
    // The file now depends on the ticket that depends on it: a cycle the
    // index has not stored, found all the same.
    assert_eq!(
        read(&format!("deps: [{OPEN}]\n")),
        (
            ReadinessState::Blocked,
            vec![
                (ReadinessReasonCode::OpenDependency, ids(&[OPEN])),
                (ReadinessReasonCode::DependencyCycle, ids(&[SELF, OPEN])),
            ]
        )
    );
    // Closed in the file: closed, whatever the index stored.
    assert_eq!(
        read(&format!(
            "deps: [{OPEN}]\nclosed_at: 2026-09-30T12:34:56Z\nclosed_by: A\n"
        )),
        (ReadinessState::Closed, vec![])
    );
}

#[test]
fn every_ticket_on_a_dependency_cycle_says_so_whether_or_not_it_blocks() {
    // The links run in a ring through CLOSED, so no open ticket waits for
    // itself and nothing is blocked by the ring.
    let rows = [
        related_to(SELF, None, &[OPEN], None),
        related_to(OPEN, None, &[CLOSED], None),
        related_to(CLOSED, None, &[SELF], Some(1)),
        // Waits for the ring and is not on it.
        related_to(ABSENT, None, &[SELF], None),
    ];
    let related = Related::of(
        &rows.iter().collect::<Vec<_>>(),
        PrimaryClosures::of(&rows),
        &[],
    );
    let dto = |row: &StoredItem| stored_item_dto(row, &related, &index());
    let state = |row: &StoredItem| dto(row).readiness.map(|readiness| readiness.state);

    // Each names the cycle by its lowest ID, the closed ticket included.
    for row in &rows[..3] {
        assert_eq!(
            dto(row).problems,
            [about(ProblemCode::DependencyCycle, Some(SELF))],
            "{}",
            row.id
        );
    }
    assert_eq!(dto(&rows[3]).problems, []);
    assert_eq!(state(&rows[0]), Some(ReadinessState::Blocked));
    assert_eq!(state(&rows[1]), Some(ReadinessState::Ready));
    assert_eq!(state(&rows[2]), Some(ReadinessState::Closed));
    // The problem is found when a ticket is read and is never stored: a
    // stored row that claims either cycle is one this build does not know.
    for stored in [
        "dependency_cycle",
        "dependency-cycle",
        "parent_cycle",
        "parent-cycle",
    ] {
        assert_eq!(
            ProblemCode::from_stored(stored),
            ProblemCode::UnknownProblem
        );
    }
    assert!(!RELATIONSHIP_PROBLEMS.contains(&ProblemCode::DependencyCycle));
}

#[test]
fn a_list_of_documents_is_related_without_a_graph_of_tickets() {
    let rows = [
        related_to(SELF, None, &[OPEN], None),
        related_to(OPEN, None, &[SELF], None),
        stored(DOCUMENT, ItemDtoKind::Document, None),
    ];
    let rows: Vec<&StoredItem> = rows.iter().collect();
    let related = Related::for_documents(&rows, &[]);

    let document = stored_item_dto(rows[2], &related, &index());
    assert_eq!(document.readiness, None);
    assert_eq!(document.problems, []);
    // What an ID names is still known, which is all a document needs.
    assert_eq!(related.targets.state(SELF), Some(DependencyState::Open));
    assert_eq!(related.targets.state(DOCUMENT), None);
    assert_eq!(related.graph.readiness_state(SELF), None);
}

/// `serde_json::Map::remove` moves the last key into the removed key's place
/// when the map keeps insertion order, as it does in the desktop build.
#[test]
fn relationship_keys_are_removed_without_reordering_the_keys_that_stay() {
    let mut values = serde_json::Map::new();
    for key in ["alpha", "deps", "middle", "parent", "slug", "zeta"] {
        values.insert(key.to_owned(), key.into());
    }

    remove_relationship_keys(&mut values);

    assert_eq!(
        values.keys().map(String::as_str).collect::<Vec<_>>(),
        ["alpha", "middle", "zeta"]
    );

    // A key in the middle, with every later key still after it.
    let mut values = serde_json::Map::new();
    for key in ["a", "b", "parent", "c", "d", "e"] {
        values.insert(key.to_owned(), key.into());
    }
    remove_relationship_keys(&mut values);
    assert_eq!(
        serde_json::Value::Object(values).to_string(),
        r#"{"a":"a","b":"b","c":"c","d":"d","e":"e"}"#
    );
}

#[test]
fn metadata_matches_by_text() {
    let values = |json: serde_json::Value| match json {
        serde_json::Value::Object(values) => values,
        other => panic!("not an object: {other}"),
    };
    let wants = |key: &str, value: Option<&str>| MetadataMatch {
        key: key.to_owned(),
        value: value.map(str::to_owned),
    };
    let stored = values(serde_json::json!({
        "state": "open",
        "padded": "06",
        "count": 6,
        "ratio": 3.5,
        "negative": -2,
        "flag": true,
        "off": false,
        "tags": ["a", 7, false, null, ["nested"], {"k": "v"}],
        "nested": [["deep"]],
        "map": {"k": "v"},
        "none": null,
        "empty": "",
    }));

    // (what the filter asks for, whether it holds)
    let cases: Vec<(Vec<MetadataMatch>, bool)> = vec![
        // No match asks for nothing.
        (vec![], true),
        // A string, exactly and case-sensitively (R-11).
        (vec![wants("state", Some("open"))], true),
        (vec![wants("state", Some("closed"))], false),
        (vec![wants("state", Some("Open"))], false),
        (vec![wants("state", Some("ope"))], false),
        // A number matches by serde_json's text, a string by its own.
        (vec![wants("count", Some("6"))], true),
        (vec![wants("count", Some("06"))], false),
        (vec![wants("padded", Some("06"))], true),
        (vec![wants("padded", Some("6"))], false),
        (vec![wants("ratio", Some("3.5"))], true),
        (vec![wants("negative", Some("-2"))], true),
        // A boolean matches its spelling.
        (vec![wants("flag", Some("true"))], true),
        (vec![wants("flag", Some("false"))], false),
        (vec![wants("off", Some("false"))], true),
        (vec![wants("flag", Some("True"))], false),
        // A list matches by any element that is a string, number or boolean.
        (vec![wants("tags", Some("a"))], true),
        (vec![wants("tags", Some("7"))], true),
        (vec![wants("tags", Some("false"))], true),
        (vec![wants("tags", Some("b"))], false),
        // A null, a nested list and a map inside a list never match a value.
        (vec![wants("tags", Some("null"))], false),
        (vec![wants("tags", Some("nested"))], false),
        (vec![wants("tags", Some("v"))], false),
        // A nested list and a map never match a value, whatever is in them.
        (vec![wants("nested", Some("deep"))], false),
        (vec![wants("map", Some("v"))], false),
        (vec![wants("map", Some("{\"k\":\"v\"}"))], false),
        // A null matches presence only.
        (vec![wants("none", Some("null"))], false),
        (vec![wants("none", Some(""))], false),
        (vec![wants("none", None)], true),
        // Presence holds for any value at all.
        (vec![wants("state", None)], true),
        (vec![wants("map", None)], true),
        (vec![wants("nested", None)], true),
        (vec![wants("tags", None)], true),
        // The empty text matches the empty string (P-2), and presence too.
        (vec![wants("empty", Some(""))], true),
        (vec![wants("empty", None)], true),
        (vec![wants("state", Some(""))], false),
        // A missing key matches nothing.
        (vec![wants("missing", None)], false),
        (vec![wants("missing", Some("open"))], false),
        (vec![wants("missing", Some(""))], false),
        // Every match must hold.
        (
            vec![wants("state", Some("open")), wants("count", Some("6"))],
            true,
        ),
        (
            vec![wants("state", Some("open")), wants("count", Some("7"))],
            false,
        ),
        (
            vec![wants("state", Some("open")), wants("missing", None)],
            false,
        ),
        (
            vec![wants("state", None), wants("state", Some("open"))],
            true,
        ),
    ];

    for (matches, expected) in &cases {
        assert_eq!(
            metadata_holds(&stored, matches),
            *expected,
            "matches {matches:?}"
        );
    }
    // Nothing is stored and nothing is asked: it holds; asked, it does not.
    let nothing = serde_json::Map::new();
    assert!(metadata_holds(&nothing, &[]));
    assert!(!metadata_holds(&nothing, &[wants("state", None)]));
}

#[test]
fn ticket_priority_order_puts_priorities_first_then_ids() {
    // Each row is (ID, priority, activity time); the expected order is by
    // priority, smallest first, then ID, with no priority last by ID.
    let rows = [
        ("01ARZ3NDEKTSV4RRFFQ69G5FA9", None, 10),
        ("01ARZ3NDEKTSV4RRFFQ69G5FA3", Some(5), 99),
        ("01ARZ3NDEKTSV4RRFFQ69G5FA1", None, 50),
        ("01ARZ3NDEKTSV4RRFFQ69G5FA7", Some(0), 1),
        ("01ARZ3NDEKTSV4RRFFQ69G5FA2", Some(5), 2),
        ("01ARZ3NDEKTSV4RRFFQ69G5FA5", Some(u32::MAX), 70),
    ]
    .map(|(id, priority, activity_at)| StoredItem {
        fields: StoredFields {
            priority,
            ..Default::default()
        },
        activity_at,
        ..stored(id, ItemDtoKind::Ticket, None)
    });
    let mut listed: Vec<&StoredItem> = rows.iter().collect();

    ticket_priority_order(&mut listed);

    let ids: Vec<&str> = listed.iter().map(|item| item.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "01ARZ3NDEKTSV4RRFFQ69G5FA7",
            "01ARZ3NDEKTSV4RRFFQ69G5FA2",
            "01ARZ3NDEKTSV4RRFFQ69G5FA3",
            "01ARZ3NDEKTSV4RRFFQ69G5FA5",
            "01ARZ3NDEKTSV4RRFFQ69G5FA1",
            "01ARZ3NDEKTSV4RRFFQ69G5FA9",
        ]
    );
}

/// `observed_comments` recursed once per level of replies, and so did the
/// drop of the threads. On a stack this small that aborts the process, so a
/// red run is a crash, not a failed assertion.
#[test]
fn a_reply_chain_twenty_thousand_deep_is_listed_for_storing_on_a_small_stack() {
    let listed = canonical::on_a_small_stack(|| {
        let mut chain = Vec::new();
        for index in (0..canonical::DEEP_CHAIN).rev() {
            let id = canonical::reply_chain_id(index);
            chain = vec![ObservedCommentThread {
                path: PathBuf::from(format!("{id}.md")),
                id,
                created_at: OffsetDateTime::UNIX_EPOCH,
                replies: chain,
            }];
        }
        let mut listed = Vec::new();
        observed_comments(-1, &chain, &mut listed);
        listed
    });

    assert_eq!(
        listed,
        (0..canonical::DEEP_CHAIN)
            .map(|index| (-1, canonical::reply_chain_id(index).to_string()))
            .collect::<Vec<_>>()
    );
}

#[test]
fn a_closed_ticket_is_retire_pending_only_while_an_item_context_is_read() {
    let active = |id: &str, kind, closed_at| StoredItem {
        context: StoredContext {
            kind: ItemContextKind::Active,
            ..context("/r/.manyhands/worktrees/x")
        },
        ..stored(id, kind, closed_at)
    };
    let ticket = |closed_at| stored(CLOSED, ItemDtoKind::Ticket, closed_at);
    let copy = |closed_at| active(CLOSED, ItemDtoKind::Ticket, closed_at);
    let document = active(DOCUMENT, ItemDtoKind::Document, None);
    // The primary closed it and the item's worktree still holds it open.
    let rows = [ticket(Some(1)), copy(None)];
    assert!(retire_pending(&rows[1], &rows));
    // Reading the primary's own copy is current.
    assert!(!retire_pending(&rows[0], &rows));
    // Closed on the item's branch only: closing, not closed.
    let rows = [ticket(None), copy(Some(1))];
    assert!(!retire_pending(&rows[1], &rows));
    // Open everywhere.
    let rows = [ticket(None), copy(None)];
    assert!(!retire_pending(&rows[1], &rows));
    // Only tickets close.
    assert!(!retire_pending(&document, std::slice::from_ref(&document)));
}
