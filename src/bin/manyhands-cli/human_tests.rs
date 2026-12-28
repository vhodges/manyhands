use super::*;
use manyhands::repository::*;
use manyhands::results::{OperationFailureCode, ProblemCode};

fn contains(output: Human, needles: &[&str]) {
    for needle in needles {
        assert!(
            output.stdout.contains(needle),
            "missing {needle}: {}",
            output.stdout
        );
    }
    assert!(output.stdout.ends_with('\n'));
}

fn configuration() -> ConfigurationDto {
    ConfigurationDto {
        state: ConfigurationState::Valid,
        primary_branch: Some("main".into()),
        publication_remote: Some("origin".into()),
        problems: vec![],
        integration: Some("direct".into()),
        forge: None,
    }
}

fn content_index(state: IndexState) -> IndexStateDto {
    IndexStateDto {
        state,
        refreshed_at: None,
    }
}

fn content_context() -> ItemContextDto {
    ItemContextDto {
        kind: ItemContextKind::Primary,
        branch: Some("main\nbranch".into()),
        worktree: "/repo\nworktree".into(),
        head_oid: None,
    }
}

fn content_item() -> ItemDto {
    ItemDto {
        id: Some("01ARZ3NDEKTSV4RRFFQ69G5FD0".into()),
        kind: ItemDtoKind::Document,
        path: "docs/é\nfile.md".into(),
        title: Some("Title\nforged\r\t\u{1b}\u{85}".into()),
        ticket_type: None,
        status: None,
        project: None,
        team: None,
        fields: TicketFieldsDto::default(),
        closure: None,
        slug: None,
        parent: None,
        deps: vec![],
        readiness: None,
        pull_request: None,
        merged_at: None,
        unknown_metadata: serde_json::Map::new(),
        body: Some("\nRequested\t正文\r\n\u{1b}body without final newline".into()),
        source: Some("SOURCE_NOT_BODY".into()),
        observation: None,
        context: content_context(),
        changed_at: Some("2026-10-19T12:00:00Z".into()),
        change_source: None,
        problems: vec![],
        index: content_index(IndexState::Current),
    }
}

fn nonconforming_item() -> ItemDto {
    ItemDto {
        id: None,
        title: None,
        body: None,
        source: Some("\nraw\t\r\n\u{1b}source".into()),
        problems: vec![ProblemDto {
            code: ProblemCode::MissingFrontMatter,
            path: Some("docs/é\nfile.md".into()),
            target_id: None,
            reason: None,
        }],
        ..content_item()
    }
}

fn relationship_ticket() -> ItemDto {
    ItemDto {
        kind: ItemDtoKind::Ticket,
        slug: Some("mh-vh-k9x2b".into()),
        closure: Some(ClosureDto {
            state: ClosureState::Open,
            closed_at: None,
            closed_by: None,
            merged_at: None,
            publication: None,
        }),
        readiness: Some(ReadinessDto {
            state: ReadinessState::Blocked,
            reasons: vec![
                ReadinessReasonDto {
                    code: ReadinessReasonCode::OpenDependency,
                    ids: vec!["01ARZ3NDEKTSV4RRFFQ69G5FR1".into()],
                    complete: true,
                },
                ReadinessReasonDto {
                    code: ReadinessReasonCode::DependencyCycle,
                    ids: vec![CONTROL_FIELD.into()],
                    complete: false,
                },
            ],
        }),
        ..content_item()
    }
}

fn dependency_node(depth: u32, repeated: bool) -> DependencyTreeNodeDto {
    DependencyTreeNodeDto {
        id: "01ARZ3NDEKTSV4RRFFQ69G5FR1".into(),
        state: DependencyState::Closed,
        slug: Some("mh-vh-k9x2b".into()),
        title: Some(CONTROL_FIELD.into()),
        depth,
        repeated,
        truncated: false,
    }
}

#[test]
fn relationship_blocked_places_each_reason_under_its_ticket_and_escapes_fields() {
    let data = ItemListDto {
        items: vec![relationship_ticket(), relationship_ticket()],
        complete: true,
        index: content_index(IndexState::Current),
    };
    let output = ticket_blocked(&data);
    let lines: Vec<_> = output.stdout.lines().collect();
    assert_eq!(lines.len(), 6);
    for group in lines.as_chunks::<3>().0 {
        assert!(group[0].starts_with("01ARZ3NDEKTSV4RRFFQ69G5FD0  mh-vh-k9x2b  open"));
        assert_eq!(group[1], "  open_dependency: 01ARZ3NDEKTSV4RRFFQ69G5FR1");
        assert_eq!(
            group[2],
            format!("  dependency_cycle: {ESCAPED_FIELD} (incomplete)")
        );
    }
    assert!(output.notes.is_empty());
    assert!(!output.stdout.contains("Requested"));
}

#[test]
fn relationship_deps_indents_both_directions_and_marks_repetition_and_truncation() {
    let mut data = DependencyTreeDto {
        ticket: dependency_node(0, false),
        direction: DependencyDirection::Both,
        depth: Some(2),
        dependencies: vec![dependency_node(1, false), dependency_node(2, true)],
        dependents: vec![dependency_node(1, false)],
        complete: true,
        index: content_index(IndexState::Current),
    };
    data.dependents[0].truncated = true;
    let output = ticket_deps(&data);
    let lines: Vec<_> = output.stdout.lines().collect();
    assert_eq!(lines.len(), 6);
    assert!(lines[0].starts_with("01ARZ3NDEKTSV4RRFFQ69G5FR1  mh-vh-k9x2b  closed"));
    assert_eq!(lines[1], "Dependencies:");
    assert!(lines[2].starts_with("  01ARZ3NDEKTSV4RRFFQ69G5FR1"));
    assert!(lines[3].starts_with("    01ARZ3NDEKTSV4RRFFQ69G5FR1"));
    assert!(lines[3].ends_with(" (repeated)"));
    assert_eq!(lines[4], "Dependents:");
    assert!(lines[5].ends_with(" (truncated)"));
    assert_eq!(output.stdout.matches(ESCAPED_FIELD).count(), 4);
    assert_eq!(output.stdout.matches("(repeated)").count(), 1);
    assert!(output.notes.is_empty());
}

#[test]
fn relationship_cycles_prints_one_line_per_set_and_escapes_ids() {
    let data = CycleListDto {
        items: vec![
            CycleDto {
                kind: CycleKind::Deps,
                ids: vec!["01ARZ3NDEKTSV4RRFFQ69G5FR1".into(), CONTROL_FIELD.into()],
            },
            CycleDto {
                kind: CycleKind::Parent,
                ids: vec!["01ARZ3NDEKTSV4RRFFQ69G5FR2".into()],
            },
        ],
        complete: true,
        index: content_index(IndexState::Current),
    };
    let output = ticket_cycles(&data);
    assert_eq!(
        output.stdout,
        format!(
            "deps: 01ARZ3NDEKTSV4RRFFQ69G5FR1, {ESCAPED_FIELD}\nparent: 01ARZ3NDEKTSV4RRFFQ69G5FR2\n"
        )
    );
    assert!(output.notes.is_empty());
}

#[test]
fn relationship_plan_preserves_filtered_batch_numbers_and_places_unplannable_reasons_last() {
    let data = PlanDto {
        batches: vec![
            PlanBatchDto {
                batch: 2,
                items: vec![relationship_ticket()],
            },
            PlanBatchDto {
                batch: 4,
                items: vec![relationship_ticket()],
            },
        ],
        unplannable: vec![UnplannableTicketDto {
            ticket: relationship_ticket(),
            reasons: vec![
                UnplannableReasonDto {
                    code: UnplannableReasonCode::UnresolvedDependency,
                    ids: vec!["01ARZ3NDEKTSV4RRFFQ69G5FR1".into()],
                    complete: true,
                },
                UnplannableReasonDto {
                    code: UnplannableReasonCode::UnplannableDependency,
                    ids: vec![CONTROL_FIELD.into()],
                    complete: false,
                },
            ],
        }],
        complete: true,
        index: content_index(IndexState::Current),
    };
    let output = ticket_plan(&data);
    let lines: Vec<_> = output.stdout.lines().collect();
    assert_eq!(lines.len(), 8);
    assert_eq!(
        [lines[0], lines[2], lines[4]],
        ["Batch 2:", "Batch 4:", "Unplannable:"]
    );
    for position in [1, 3, 5] {
        assert!(lines[position].starts_with("  01ARZ3NDEKTSV4RRFFQ69G5FD0  mh-vh-k9x2b"));
        assert!(lines[position].contains("Title\\nforged"));
    }
    assert_eq!(
        lines[6],
        "    unresolved_dependency: 01ARZ3NDEKTSV4RRFFQ69G5FR1"
    );
    assert_eq!(
        lines[7],
        format!("    unplannable_dependency: {ESCAPED_FIELD} (incomplete)")
    );
    assert!(!output.stdout.contains("open_dependency"));
    assert!(!output.stdout.contains("Requested"));
    assert!(output.notes.is_empty());
}

#[test]
fn relationship_renderers_keep_empty_lists_empty_and_report_each_snapshot_condition() {
    for state in [
        IndexState::Current,
        IndexState::Stale,
        IndexState::NeverRefreshed,
    ] {
        for complete in [true, false] {
            let list = ItemListDto {
                items: vec![],
                complete,
                index: content_index(state),
            };
            let outputs = [
                item_list(&list), // ready, children, critical-path and find
                ticket_blocked(&list),
                ticket_cycles(&CycleListDto {
                    items: vec![],
                    complete,
                    index: content_index(state),
                }),
                ticket_plan(&PlanDto {
                    batches: vec![],
                    unplannable: vec![],
                    complete,
                    index: content_index(state),
                }),
            ];
            let mut expected = vec![];
            if state != IndexState::Current {
                expected.push(format!("Index is {}.", state.as_str()));
            }
            if !complete {
                expected.push("The list is incomplete.".into());
            }
            for output in outputs {
                assert!(output.stdout.is_empty());
                assert_eq!(output.notes, expected);
            }
            let deps = ticket_deps(&DependencyTreeDto {
                ticket: dependency_node(0, false),
                direction: DependencyDirection::Up,
                depth: Some(0),
                dependencies: vec![],
                dependents: vec![],
                complete,
                index: content_index(state),
            });
            assert_eq!(deps.stdout.lines().count(), 1);
            assert_eq!(deps.notes, expected);
        }
    }
}

#[test]
fn content_item_lists_keep_one_line_per_entry_and_mark_lifecycle_and_nonconforming() {
    let document = content_item();
    let mut ticket = content_item();
    ticket.kind = ItemDtoKind::Ticket;
    ticket.slug = Some("mh-vh-k9x2b".into());
    ticket.status = Some("open\nstatus".into());
    ticket.closure = Some(ClosureDto {
        state: ClosureState::Closed,
        closed_at: Some("2026-10-19T12:00:00Z".into()),
        closed_by: Some("Ada\nLovelace".into()),
        merged_at: None,
        publication: None,
    });
    let data = ItemListDto {
        items: vec![document, ticket, nonconforming_item()],
        complete: true,
        index: content_index(IndexState::Current),
    };
    let output = item_list(&data);
    assert_eq!(output.stdout.lines().count(), 3);
    assert!(output.notes.is_empty());
    let lines: Vec<_> = output.stdout.lines().collect();
    assert!(lines[0].contains("01ARZ3NDEKTSV4RRFFQ69G5FD0  -"));
    assert!(lines[0].contains("Title\\nforged\\r\\t\\u{1b}\\u{85}"));
    assert!(lines[1].contains("mh-vh-k9x2b  closed  open\\nstatus"));
    assert!(lines[2].contains("nonconforming  docs/é\\nfile.md  missing_front_matter"));
    assert!(!output.stdout.contains("Requested"));
    assert!(!output.stdout.contains("SOURCE_NOT_BODY"));
}

#[test]
fn ticket_show_prints_the_fields_after_team() {
    let lines = |item: &ItemDto| -> Vec<String> {
        item_show(item)
            .stdout
            .lines()
            .skip_while(|line| !line.starts_with("Team:"))
            .take_while(|line| !line.is_empty())
            .map(str::to_owned)
            .collect()
    };
    let mut ticket = content_item();
    ticket.kind = ItemDtoKind::Ticket;
    ticket.team = Some("core".into());
    ticket
        .unknown_metadata
        .insert("a".into(), serde_json::json!(1));

    // All five set: in order, right after `Team:`, before `Metadata:`.
    ticket.fields = TicketFieldsDto {
        queue: Some("implementation".into()),
        priority: Some(2),
        assignee: Some("Ada Lovelace <ada@example.com>".into()),
        worker: Some("impl-1 <noreply@manyhands.invalid>".into()),
        worker_since: Some("2026-12-04T09:30:00Z".into()),
    };
    assert_eq!(
        lines(&ticket)[..7],
        [
            "Team: core",
            "Queue: implementation",
            "Priority: 2",
            "Assignee: Ada Lovelace <ada@example.com>",
            "Worker: impl-1 <noreply@manyhands.invalid>",
            "Worker since: 2026-12-04T09:30:00Z",
            "Metadata: a = 1",
        ]
    );

    // None set: dashes, and no worker lines.
    ticket.fields = TicketFieldsDto::default();
    assert_eq!(
        lines(&ticket)[..5],
        [
            "Team: core",
            "Queue: -",
            "Priority: -",
            "Assignee: -",
            "Metadata: a = 1",
        ]
    );
    assert!(!item_show(&ticket).stdout.contains("Worker"));

    // A control character in a field is escaped as `field` escapes it.
    ticket.fields.queue = Some("impl\nforged\u{1b}".into());
    assert_eq!(lines(&ticket)[1], "Queue: impl\\nforged\\u{1b}");

    // A document prints none of the five lines.
    let mut document = content_item();
    document.fields = TicketFieldsDto {
        queue: Some("implementation".into()),
        priority: Some(2),
        assignee: Some("Ada".into()),
        worker: Some("impl-1".into()),
        worker_since: Some("2026-12-04T09:30:00Z".into()),
    };
    let stdout = item_show(&document).stdout;
    for label in [
        "Queue:",
        "Priority:",
        "Assignee:",
        "Worker:",
        "Worker since:",
    ] {
        assert!(!stdout.contains(label), "{label}");
    }
}

#[test]
fn show_names_the_publication_and_the_pull_request_link_when_it_has_them() {
    let mut item = content_item();
    item.kind = ItemDtoKind::Ticket;
    item.closure = Some(ClosureDto {
        state: ClosureState::Closing,
        closed_at: Some("2026-10-19T12:00:00Z".into()),
        closed_by: Some("Ada".into()),
        merged_at: None,
        publication: Some(ClosurePublication::Pending),
    });
    let link = |url: Option<&str>| PullRequestDto {
        source: "manyhands/ticket/01ARZ3NDEKTSV4RRFFQ69G5FD0".into(),
        target: "main".into(),
        forge: Some("github".into()),
        url: url.map(str::to_owned),
    };
    let lines = |item: &ItemDto| -> Vec<String> {
        item_show(item)
            .stdout
            .lines()
            .map(str::to_owned)
            .take_while(|line| !line.is_empty())
            .collect()
    };
    assert!(lines(&item).contains(&"Publication: pending".to_owned()));
    assert!(
        !lines(&item)
            .iter()
            .any(|line| line.contains("pull request"))
    );

    item.pull_request = Some(link(Some("https://github.com/o/r/pull/new/b")));
    assert!(lines(&item).contains(&"pull request: https://github.com/o/r/pull/new/b".to_owned()));
    item.pull_request = Some(link(None));
    assert!(
        lines(&item).contains(
            &"open a pull request from manyhands/ticket/01ARZ3NDEKTSV4RRFFQ69G5FD0 into main"
                .to_owned()
        )
    );
    item.closure = Some(ClosureDto {
        publication: None,
        ..item.closure.unwrap()
    });
    assert!(
        !lines(&item)
            .iter()
            .any(|line| line.starts_with("Publication"))
    );
}

#[test]
fn show_prints_merged_at_after_the_closure_lines_or_the_title_when_it_is_set() {
    let lines = |item: &ItemDto| -> Vec<String> {
        item_show(item)
            .stdout
            .lines()
            .map(str::to_owned)
            .take_while(|line| !line.is_empty())
            .collect()
    };
    let after = |lines: &[String], previous: &str| -> Option<String> {
        let at = lines.iter().position(|line| line.starts_with(previous))?;
        lines.get(at + 1).cloned()
    };

    // A ticket: after the closure lines, only when its closure has a time.
    let mut ticket = content_item();
    ticket.kind = ItemDtoKind::Ticket;
    ticket.closure = Some(ClosureDto {
        state: ClosureState::Closed,
        closed_at: Some("2026-10-19T12:00:00Z".into()),
        closed_by: Some("Ada".into()),
        merged_at: Some("2026-10-20T09:30:00Z".into()),
        publication: None,
    });
    assert_eq!(
        after(&lines(&ticket), "Closed by:").as_deref(),
        Some("Merged at: 2026-10-20T09:30:00Z")
    );
    ticket.closure.as_mut().unwrap().merged_at = None;
    assert!(
        !lines(&ticket)
            .iter()
            .any(|line| line.starts_with("Merged at"))
    );

    // A document: after the title, and not for one without a time.
    let mut document = content_item();
    document.merged_at = Some("2026-10-20T09:30:00Z".into());
    assert_eq!(
        after(&lines(&document), "Title:").as_deref(),
        Some("Merged at: 2026-10-20T09:30:00Z")
    );
    document.merged_at = None;
    assert!(
        !lines(&document)
            .iter()
            .any(|line| line.starts_with("Merged at"))
    );
}

#[test]
fn content_show_escapes_metadata_but_preserves_requested_body_bytes() {
    let mut item = content_item();
    item.kind = ItemDtoKind::Ticket;
    item.ticket_type = Some("task\ntype".into());
    item.project = Some("manyhands\nproject".into());
    item.team = Some("core\nteam".into());
    item.slug = Some("mh-vh-k9x2b".into());
    item.closure = Some(ClosureDto {
        state: ClosureState::Closed,
        closed_at: Some("2026-10-19T12:00:00Z".into()),
        closed_by: Some("Ada\nLovelace".into()),
        merged_at: None,
        publication: None,
    });
    // Inserted out of byte order: the lines must come out sorted (P-3).
    item.unknown_metadata
        .insert("b".into(), serde_json::json!([1, "x"]));
    item.unknown_metadata
        .insert("a\u{9b}".into(), serde_json::json!("\u{9b}31m"));
    let output = item_show(&item);
    let (metadata, body) = output.stdout.split_once("\n\n").unwrap();
    assert_eq!(body, item.body.as_deref().unwrap());
    let after_team: Vec<_> = metadata
        .lines()
        .skip_while(|line| !line.starts_with("Assignee:"))
        .skip(1)
        .take(2)
        .collect();
    assert_eq!(
        after_team,
        [
            "Metadata: a\\u{9b} = \"\\u{9b}31m\"",
            "Metadata: b = [1,\"x\"]"
        ]
    );
    for expected in [
        "ID: 01ARZ3NDEKTSV4RRFFQ69G5FD0",
        "Slug: mh-vh-k9x2b",
        "Title: Title\\nforged\\r\\t\\u{1b}\\u{85}",
        "Path: docs/é\\nfile.md",
        "Closure: closed",
        "Closed by: Ada\\nLovelace",
        "Type: task\\ntype",
        "Project: manyhands\\nproject",
        "Team: core\\nteam",
        "Changed at: 2026-10-19T12:00:00Z",
    ] {
        assert!(
            metadata.contains(expected),
            "missing {expected}: {metadata}"
        );
    }
    assert!(!metadata.chars().any(|c| c.is_control() && c != '\n'));
    assert!(!output.stdout.contains("SOURCE_NOT_BODY"));
    assert!(output.notes.is_empty());
}

#[test]
fn content_nonconforming_show_preserves_source_and_reports_problems() {
    let item = nonconforming_item();
    let output = item_show(&item);
    let (metadata, source) = output.stdout.split_once("\n\n").unwrap();
    assert_eq!(source, item.source.as_deref().unwrap());
    assert!(metadata.contains("nonconforming"));
    assert!(metadata.contains("docs/é\\nfile.md"));
    assert!(metadata.contains("missing_front_matter"));
    let mut unreadable = item;
    unreadable.source = None;
    assert_eq!(
        item_show(&unreadable).stdout.split_once("\n\n").unwrap().1,
        ""
    );
}

#[test]
fn content_folder_list_escapes_paths_and_marks_empty_folders() {
    let data = DocumentFolderListDto {
        items: vec![
            DocumentFolderDto {
                path: "docs/é\nempty".into(),
                empty: true,
            },
            DocumentFolderDto {
                path: "docs/full".into(),
                empty: false,
            },
        ],
        complete: true,
        index: content_index(IndexState::Current),
    };
    let output = folder_list(&data);
    assert_eq!(output.stdout.lines().count(), 2);
    assert!(
        output
            .stdout
            .lines()
            .next()
            .unwrap()
            .contains("docs/é\\nempty")
    );
    assert!(output.stdout.lines().next().unwrap().contains("empty"));
    assert!(output.notes.is_empty());
}

#[test]
fn content_comment_list_indents_each_depth_and_never_prints_bodies() {
    let comment = CommentDto {
        id: Some("01ARZ3NDEKTSV4RRFFQ69G5FE0".into()),
        item_id: "01ARZ3NDEKTSV4RRFFQ69G5FC0".into(),
        parent_id: None,
        author: Some("Ada\nLovelace\u{1b}".into()),
        created_at: Some("2026-10-19T12:00:00Z".into()),
        body: Some("BODY_SENTINEL".into()),
        path: ".manyhands/comments/comment.md".into(),
        unknown_metadata: serde_json::Map::new(),
        problems: vec![],
        depth: 0,
    };
    let data = CommentListDto {
        items: vec![
            comment.clone(),
            CommentDto {
                depth: 1,
                ..comment.clone()
            },
            CommentDto {
                depth: 2,
                ..comment.clone()
            },
            CommentDto {
                id: None,
                depth: 0,
                path: "bad\ncomment.md".into(),
                problems: nonconforming_item().problems,
                ..comment
            },
        ],
        complete: true,
        context: content_context(),
        problems: Vec::new(),
        index: content_index(IndexState::Current),
    };
    let output = comment_list(&data);
    let lines: Vec<_> = output.stdout.lines().collect();
    assert_eq!(lines.len(), 4);
    assert!(lines[0].starts_with("01ARZ"));
    assert!(lines[1].starts_with("  01ARZ"));
    assert!(lines[2].starts_with("    01ARZ"));
    assert!(lines[0].contains("Ada\\nLovelace\\u{1b}"));
    assert!(lines[0].contains("2026-10-19T12:00:00Z"));
    assert!(lines[3].contains("nonconforming  bad\\ncomment.md  missing_front_matter"));
    assert!(!output.stdout.contains("BODY_SENTINEL"));
    assert!(output.notes.is_empty());
}

#[test]
fn content_comment_list_caps_indentation_and_shows_deeper_levels_as_numbers() {
    let comment = CommentDto {
        id: Some("01ARZ3NDEKTSV4RRFFQ69G5FE0".into()),
        item_id: "01ARZ3NDEKTSV4RRFFQ69G5FC0".into(),
        parent_id: None,
        author: Some("Ada".into()),
        created_at: Some("2026-10-19T12:00:00Z".into()),
        body: None,
        path: ".manyhands/comments/comment.md".into(),
        unknown_metadata: serde_json::Map::new(),
        problems: vec![],
        depth: 0,
    };
    let depths = [COMMENT_INDENT_LEVELS, COMMENT_INDENT_LEVELS + 1, 20_000];
    let data = CommentListDto {
        items: depths
            .iter()
            .map(|&depth| CommentDto {
                depth,
                ..comment.clone()
            })
            .collect(),
        complete: true,
        context: content_context(),
        problems: Vec::new(),
        index: content_index(IndexState::Current),
    };
    let output = comment_list(&data);
    let lines: Vec<_> = output.stdout.lines().collect();
    let indent = " ".repeat(2 * COMMENT_INDENT_LEVELS as usize);
    assert!(lines[0].starts_with(&format!("{indent}01ARZ")));
    assert!(lines[1].starts_with(&format!(
        "{indent}[depth {}] 01ARZ",
        COMMENT_INDENT_LEVELS + 1
    )));
    assert!(lines[2].starts_with(&format!("{indent}[depth 20000] 01ARZ")));
    assert!(lines.iter().all(|line| line.len() < 200));
}

#[test]
fn content_empty_lists_and_each_index_and_incomplete_condition_have_exact_notes() {
    for (state, note) in [
        (IndexState::Current, None),
        (IndexState::Stale, Some("Index is stale.")),
        (
            IndexState::NeverRefreshed,
            Some("Index is never_refreshed."),
        ),
    ] {
        for complete in [true, false] {
            let mut expected: Vec<String> = note.into_iter().map(Into::into).collect();
            if !complete {
                expected.push("The list is incomplete.".into());
            }
            for output in [
                item_list(&ItemListDto {
                    items: vec![],
                    complete,
                    index: content_index(state),
                }),
                folder_list(&DocumentFolderListDto {
                    items: vec![],
                    complete,
                    index: content_index(state),
                }),
                comment_list(&CommentListDto {
                    items: vec![],
                    complete,
                    context: content_context(),
                    problems: Vec::new(),
                    index: content_index(state),
                }),
            ] {
                assert!(output.stdout.is_empty());
                assert_eq!(output.notes, expected);
            }
        }
        let output = item_show(&ItemDto {
            index: content_index(state),
            ..content_item()
        });
        assert_eq!(
            output.notes,
            note.into_iter().map(str::to_owned).collect::<Vec<_>>()
        );
    }
}

fn remote() -> RemoteDto {
    RemoteDto {
        name: "origin".into(),
        fetch_location: "ssh://git@example.invalid/repo".into(),
        push_location: "[redacted]".into(),
        publication_eligible: true,
        selected_for_publication: true,
    }
}

fn key() -> KeyDto {
    KeyDto {
        id: "01ARZ3NDEKTSV4RRFFQ69G5FAV".into(),
        label: "Work key".into(),
        ownership: KeyOwnership::Imported,
        selected: true,
        fingerprint: Some("SHA256:public-fingerprint".into()),
        private_source_state: KeyPrivateSourceState::Missing,
        public_metadata_state: KeyPublicMetadataState::Available,
        private_key_path: "/keys/private".into(),
        public_key_path: Some("/keys/public".into()),
    }
}

fn pin() -> HostPinDto {
    HostPinDto {
        host: "::1".into(),
        port: 2222,
        pinned_algorithm: "ssh-ed25519".into(),
        pinned_fingerprint: "SHA256:host-fingerprint".into(),
        reapproval_required: true,
    }
}

fn operation() -> OperationDto {
    OperationDto {
        owes_only_index_hand_off: false,
        operation_id: Some("01ARZ3NDEKTSV4RRFFQ69G5FA0".into()),
        family: OperationFamily::Remote,
        owner: OperationOwner::Repository,
        action: OperationAction::SynchronizePrimary,
        state: "failed".into(),
        completed_step: Some("before_fetch".into()),
        next_action: Some(OperationNextAction::Resume),
        item_id: None,
        key_id: None,
        worktree: Some("/repository".into()),
        updated_at: Some("2026-10-19T12:00:00Z".into()),
        failure_code: Some(OperationFailureCode::ProtocolRejected),
        failure_detail: None,
        attribution: Default::default(),
    }
}

#[test]
fn repository_list_reports_each_registration_and_index_notes() {
    let mut data = RepositoryListDto {
        items: vec![RepositorySummaryDto {
            setup: None,
            root: "/repository".into(),
            enabled_at: Some("2026-10-19T12:00:00Z".into()),
            accessibility: Accessibility::Accessible,
            configuration: configuration(),
            index: IndexStateDto {
                state: IndexState::Stale,
                refreshed_at: None,
            },
            problem_count: 2,
            publication: Publication::On,
        }],
        complete: false,
    };
    let output = repository_list(&data);
    assert_eq!(output.stdout.lines().count(), 1);
    assert!(output.stdout.contains("/repository"));
    assert!(output.notes.iter().any(|note| note.contains("stale")));
    assert!(output.notes.iter().any(|note| note.contains("incomplete")));
    data.items[0].index.state = IndexState::NeverRefreshed;
    assert!(
        repository_list(&data)
            .notes
            .iter()
            .any(|note| note.contains("never_refreshed"))
    );
    data.items.clear();
    data.complete = true;
    assert!(repository_list(&data).stdout.is_empty());
}

fn outstanding(
    kind: &str,
    slug: Option<&str>,
    url: Option<&str>,
) -> manyhands::repository::OutstandingPullRequestDto {
    manyhands::repository::OutstandingPullRequestDto {
        id: "01ARZ3NDEKTSV4RRFFQ69G5FA1".into(),
        kind: if kind == "ticket" {
            ItemDtoKind::Ticket
        } else {
            ItemDtoKind::Document
        },
        slug: slug.map(str::to_owned),
        pull_request: PullRequestDto {
            source: "manyhands/branch".into(),
            target: "main".into(),
            forge: None,
            url: url.map(str::to_owned),
        },
    }
}

#[test]
fn repository_inspection_reports_registration_configuration_and_remotes() {
    let data = RepositoryInspectionDto {
        setup: None,
        selected_path: "/linked".into(),
        root: "/repository".into(),
        registered: false,
        head_branch: Some("main".into()),
        local_branches: vec!["main".into(), "topic".into()],
        configuration: configuration(),
        identity_state: IdentityAvailability::Available,
        remotes: vec![remote()],
        operations: vec![operation()],
        pull_requests: vec![
            outstanding("ticket", Some("vh-1"), Some("https://forge.invalid/pr/1")),
            outstanding("document", None, None),
        ],
        publication: Some(Publication::On),
    };
    contains(
        repository_inspection(&data),
        &[
            "Pull request: ticket 01ARZ3NDEKTSV4RRFFQ69G5FA1 vh-1: pull request: https://forge.invalid/pr/1",
            "Pull request: document 01ARZ3NDEKTSV4RRFFQ69G5FA1 -: open a pull request from manyhands/branch into main",
            "Operation: 01ARZ3NDEKTSV4RRFFQ69G5FA0  remote  synchronize_primary  failed",
            "/linked",
            "/repository",
            "false",
            "main",
            "topic",
            "valid",
            "available",
            "origin",
            "[redacted]",
        ],
    );
}

#[test]
fn repository_inspection_names_mode_and_forge() {
    let inspect = |integration: &str, forge: Option<ForgeDto>| {
        repository_inspection(&RepositoryInspectionDto {
            setup: None,
            selected_path: "/repository".into(),
            root: "/repository".into(),
            registered: true,
            head_branch: Some("main".into()),
            local_branches: vec!["main".into()],
            configuration: ConfigurationDto {
                integration: Some(integration.into()),
                forge,
                ..configuration()
            },
            identity_state: IdentityAvailability::Available,
            remotes: vec![],
            operations: vec![],
            pull_requests: vec![],
            publication: Some(Publication::On),
        })
        .stdout
    };
    let forge = |kind: Option<&str>, template: Option<&str>| ForgeDto {
        kind: kind.map(Into::into),
        web_url: None,
        pull_request_url: template.map(Into::into),
    };

    let cloud = inspect("pull_request", Some(forge(Some("bitbucket-cloud"), None)));
    assert!(cloud.contains("Integration: pull_request\n"), "{cloud}");
    assert!(cloud.contains("Forge: bitbucket-cloud\n"), "{cloud}");

    let direct = inspect("direct", None);
    assert!(direct.contains("Integration: direct\n"), "{direct}");
    assert!(!direct.contains("Forge:"), "{direct}");

    let template = inspect(
        "direct",
        Some(forge(
            None,
            Some("https://git.example.com/compare?source={source}"),
        )),
    );
    assert!(
        template.contains("Forge: https://git.example.com/compare?source={source}\n"),
        "{template}"
    );
}

#[test]
fn identity_reports_sources_and_absent_values() {
    let data = IdentityDto {
        name: Some("A Name".into()),
        email: Some("a@example.invalid".into()),
        source: IdentitySource::Repository,
        initials: Some("an".into()),
        initials_source: InitialsSource::Derived,
    };
    contains(
        identity(&data),
        &["A Name", "a@example.invalid", "repository", "an", "derived"],
    );
    contains(
        identity(&IdentityDto {
            name: None,
            email: None,
            source: IdentitySource::None,
            initials: None,
            initials_source: InitialsSource::None,
        }),
        &["none", "-"],
    );
}

#[test]
fn remote_list_reports_redacted_locations_and_completeness() {
    let data = RemoteListDto {
        items: vec![remote()],
        complete: false,
    };
    assert_eq!(remote_list(&data).notes.len(), 1);
    contains(
        remote_list(&data),
        &[
            "origin",
            "ssh://git@example.invalid/repo",
            "[redacted]",
            "true",
        ],
    );
    assert!(
        remote_list(&RemoteListDto {
            items: vec![],
            complete: true
        })
        .stdout
        .is_empty()
    );
}

#[test]
fn key_list_reports_ids_labels_selection_and_incomplete_note() {
    let data = KeyListDto {
        items: vec![key()],
        complete: false,
    };
    contains(
        key_list(&data),
        &[&data.items[0].id, "Work key", "selected"],
    );
    assert_eq!(key_list(&data).notes.len(), 1);
    assert!(
        key_list(&KeyListDto {
            items: vec![],
            complete: true
        })
        .stdout
        .is_empty()
    );
}

#[test]
fn key_show_reports_metadata_without_reading_files() {
    contains(
        key_show(&key()),
        &[
            "Work key",
            "imported",
            "true",
            "SHA256:public-fingerprint",
            "missing",
            "available",
            "/keys/private",
            "/keys/public",
        ],
    );
}

#[test]
fn public_key_is_only_key_text_and_newline() {
    let data = PublicKeyDto {
        id: "not printed".into(),
        public_key: "ssh-ed25519 AAAA fixture".into(),
        fingerprint: "not printed".into(),
        matches_registration: false,
    };
    let output = public_key(&data);
    assert_eq!(output.stdout, "ssh-ed25519 AAAA fixture\n");
    assert!(output.notes.is_empty());
}

#[test]
fn host_list_reports_ipv6_and_reapproval_even_without_pins() {
    let mut data = HostPinListDto {
        items: vec![pin()],
        complete: false,
        reapproval_required: true,
    };
    contains(
        host_list(&data),
        &["[::1]:2222", "ssh-ed25519", "SHA256:host-fingerprint"],
    );
    assert_eq!(host_list(&data).notes.len(), 2);
    data.items.clear();
    data.complete = true;
    let output = host_list(&data);
    assert!(output.stdout.is_empty());
    assert!(output.notes[0].contains("reapproval"));
}

#[test]
fn host_inspection_reports_pin_and_reapproval() {
    contains(
        host_inspect(&pin()),
        &[
            "[::1]:2222",
            "ssh-ed25519",
            "SHA256:host-fingerprint",
            "true",
        ],
    );
}

#[test]
fn index_status_reports_counts_problems_operations_times_and_state_notes() {
    let mut data = IndexStatusDto {
        state: IndexStatusState::Stale,
        refreshed_at: Some("2026-10-19T12:00:00Z".into()),
        context_count: Some(1),
        item_count: Some(2),
        problem_count: Some(1),
        problems: vec![IndexProblemDto {
            code: ProblemCode::RetryRequired,
            path: Some("docs/a.md".into()),
            worktree: Some("/repository".into()),
            reason: None,
        }],
        pending_operations: vec![operation()],
    };
    contains(
        index_status(&data),
        &[
            "stale",
            "2026-10-19T12:00:00Z",
            "retry_required",
            "docs/a.md",
            "01ARZ3NDEKTSV4RRFFQ69G5FA0",
        ],
    );
    assert_eq!(index_status(&data).notes.len(), 1);
    data.state = IndexStatusState::NeverRefreshed;
    assert!(index_status(&data).notes[0].contains("never_refreshed"));
}

#[test]
fn polling_status_reports_stored_policy_outcome_and_times() {
    let data = PollingStatusDto {
        enabled: true,
        paused: false,
        interval_seconds: 600,
        backoff_seconds: Some(120),
        recovery_suspended: true,
        latest_outcome: Some(PollingOutcome::HostApprovalRequired),
        latest_observed_at: Some("2026-10-19T12:00:00Z".into()),
        active_operation_id: Some("01ARZ3NDEKTSV4RRFFQ69G5FA0".into()),
        next_eligible_at: None,
    };
    contains(
        polling_status(&data),
        &[
            "600",
            "120",
            "true",
            "false",
            "host_approval_required",
            "2026-10-19T12:00:00Z",
            "01ARZ3NDEKTSV4RRFFQ69G5FA0",
            "-",
        ],
    );
}

#[test]
fn operation_list_reports_ids_states_actions_and_incompleteness() {
    let data = OperationListDto {
        items: vec![operation()],
        complete: false,
    };
    contains(
        operation_list(&data),
        &[
            "01ARZ3NDEKTSV4RRFFQ69G5FA0",
            "failed",
            "synchronize_primary",
        ],
    );
    assert_eq!(operation_list(&data).notes.len(), 1);
    assert!(
        operation_list(&OperationListDto {
            items: vec![],
            complete: true
        })
        .stdout
        .is_empty()
    );
}

#[test]
fn operation_show_reports_stored_fields_and_fixed_failure_code() {
    contains(
        operation_show(&operation()),
        &[
            "01ARZ3NDEKTSV4RRFFQ69G5FA0",
            "remote",
            "repository",
            "synchronize_primary",
            "failed",
            "before_fetch",
            "resume",
            "/repository",
            "2026-10-19T12:00:00Z",
            "protocol_rejected",
        ],
    );
}

#[test]
fn new_id_is_only_id_and_newline_without_notes() {
    let data = NewIdDto {
        id: "01M4CC0VMSZ7BRS740C8VSQ5ZK".into(),
    };
    let output = new_id(&data);
    assert_eq!(output.stdout, "01M4CC0VMSZ7BRS740C8VSQ5ZK\n");
    assert!(output.notes.is_empty());
}

// Ordinary Unicode survives; field-owned LF/CR/ESC cannot create metadata
// lines or terminal sequences. Tabs and C1 controls follow the same rule.
const CONTROL_FIELD: &str = "é 中文\nLabel: forged\r\u{1b}[31m\t\u{85}";
const ESCAPED_FIELD: &str = "é 中文\\nLabel: forged\\r\\u{1b}[31m\\t\\u{85}";

fn escaped_metadata(output: Human, lines: usize, fields: usize) {
    assert_eq!(output.stdout.lines().count(), lines, "{}", output.stdout);
    assert_eq!(output.stdout.matches(ESCAPED_FIELD).count(), fields);
    assert!(output.stdout.ends_with('\n'));
    assert!(output.stdout.chars().all(|c| c == '\n' || !c.is_control()));
    assert!(
        output
            .notes
            .iter()
            .all(|note| !note.chars().any(char::is_control))
    );
}

#[test]
fn identity_metadata_escapes_controls_without_escaping_unicode_or_layout() {
    escaped_metadata(
        identity(&IdentityDto {
            name: Some(CONTROL_FIELD.into()),
            email: Some(CONTROL_FIELD.into()),
            source: IdentitySource::Repository,
            initials: Some("é".into()),
            initials_source: InitialsSource::Derived,
        }),
        5,
        2,
    );
}

#[test]
fn key_metadata_escapes_controls_in_labels_and_paths() {
    let mut data = key();
    data.label = CONTROL_FIELD.into();
    data.private_key_path = CONTROL_FIELD.into();
    data.public_key_path = Some(CONTROL_FIELD.into());
    escaped_metadata(key_show(&data), 9, 3);
    escaped_metadata(
        key_list(&KeyListDto {
            items: vec![data.clone(), data],
            complete: true,
        }),
        2,
        2,
    );
}

#[test]
fn repository_and_remote_metadata_escape_controls_at_field_boundaries() {
    escaped_metadata(
        repository_list(&RepositoryListDto {
            items: vec![RepositorySummaryDto {
                setup: None,
                root: CONTROL_FIELD.into(),
                enabled_at: None,
                accessibility: Accessibility::Accessible,
                configuration: configuration(),
                index: IndexStateDto {
                    state: IndexState::Current,
                    refreshed_at: None,
                },
                problem_count: 0,
                publication: Publication::On,
            }],
            complete: true,
        }),
        1,
        1,
    );
    let mut remote = remote();
    remote.name = CONTROL_FIELD.into();
    remote.fetch_location = CONTROL_FIELD.into();
    remote.push_location = CONTROL_FIELD.into();
    escaped_metadata(
        remote_list(&RemoteListDto {
            items: vec![remote.clone()],
            complete: true,
        }),
        1,
        3,
    );
    let mut configuration = configuration();
    configuration.primary_branch = Some(CONTROL_FIELD.into());
    configuration.publication_remote = Some(CONTROL_FIELD.into());
    configuration.problems.push(ProblemDto {
        code: ProblemCode::RetryRequired,
        path: Some(CONTROL_FIELD.into()),
        target_id: None,
        reason: None,
    });
    escaped_metadata(
        repository_inspection(&RepositoryInspectionDto {
            setup: None,
            root: CONTROL_FIELD.into(),
            selected_path: CONTROL_FIELD.into(),
            registered: true,
            head_branch: Some(CONTROL_FIELD.into()),
            local_branches: vec![CONTROL_FIELD.into(), "普通".into()],
            configuration,
            identity_state: IdentityAvailability::Available,
            remotes: vec![remote],
            operations: Vec::new(),
            pull_requests: vec![],
            publication: Some(Publication::On),
        }),
        12,
        10,
    );
}

#[test]
fn host_and_status_metadata_escape_controls_consistently() {
    let mut pin = pin();
    pin.host = CONTROL_FIELD.into();
    pin.pinned_algorithm = CONTROL_FIELD.into();
    pin.pinned_fingerprint = CONTROL_FIELD.into();
    escaped_metadata(host_inspect(&pin), 4, 3);
    escaped_metadata(
        host_list(&HostPinListDto {
            items: vec![pin],
            complete: true,
            reapproval_required: false,
        }),
        1,
        3,
    );
    let mut operation = operation();
    operation.state = CONTROL_FIELD.into();
    operation.completed_step = Some(CONTROL_FIELD.into());
    operation.worktree = Some(CONTROL_FIELD.into());
    operation.updated_at = Some(CONTROL_FIELD.into());
    escaped_metadata(operation_show(&operation), 12, 4);
    escaped_metadata(
        operation_list(&OperationListDto {
            items: vec![operation.clone()],
            complete: true,
        }),
        1,
        1,
    );
    escaped_metadata(
        index_status(&IndexStatusDto {
            state: IndexStatusState::Stale,
            refreshed_at: Some(CONTROL_FIELD.into()),
            context_count: Some(1),
            item_count: Some(0),
            problem_count: Some(1),
            problems: vec![IndexProblemDto {
                code: ProblemCode::RetryRequired,
                path: Some(CONTROL_FIELD.into()),
                worktree: Some(CONTROL_FIELD.into()),
                reason: None,
            }],
            pending_operations: vec![operation],
        }),
        7,
        4,
    );
    escaped_metadata(
        polling_status(&PollingStatusDto {
            enabled: true,
            paused: false,
            interval_seconds: 300,
            backoff_seconds: None,
            recovery_suspended: false,
            latest_outcome: None,
            latest_observed_at: Some(CONTROL_FIELD.into()),
            active_operation_id: None,
            next_eligible_at: Some(CONTROL_FIELD.into()),
        }),
        9,
        2,
    );
}

fn pending_setup(state: &str, url: Option<&str>) -> RepositorySetupDto {
    RepositorySetupDto {
        id: "01ARZ3NDEKTSV4RRFFQ69G5FAV".into(),
        kind: "enable".into(),
        state: state.into(),
        request_id: "01BX5ZZKBKACTAV9WEVGEMMVRZ".into(),
        branch: "manyhands/setup/01ARZ3NDEKTSV4RRFFQ69G5FAV".into(),
        remote: "origin".into(),
        integration: "pull_request".into(),
        pull_request: PullRequestDto {
            source: "manyhands/setup/01ARZ3NDEKTSV4RRFFQ69G5FAV".into(),
            target: "main".into(),
            forge: Some("github".into()),
            url: url.map(Into::into),
        },
    }
}

#[test]
fn repository_inspection_names_a_pending_setup() {
    let inspect = |setup: Option<RepositorySetupDto>| {
        repository_inspection(&RepositoryInspectionDto {
            selected_path: "/repository".into(),
            root: "/repository".into(),
            registered: true,
            head_branch: Some("main".into()),
            local_branches: vec!["main".into()],
            configuration: configuration(),
            setup,
            identity_state: IdentityAvailability::Available,
            remotes: vec![],
            operations: vec![],
            pull_requests: vec![],
            publication: Some(Publication::On),
        })
        .stdout
    };

    let recorded = inspect(Some(pending_setup("recorded", None)));
    assert!(
        recorded.contains("Setup: recorded, not published yet\n"),
        "{recorded}"
    );
    assert!(
        recorded.contains(
            "open a pull request from manyhands/setup/01ARZ3NDEKTSV4RRFFQ69G5FAV into main\n"
        ),
        "{recorded}"
    );

    let published = inspect(Some(pending_setup(
        "published",
        Some("https://github.com/acme/widgets/compare/main...x"),
    )));
    assert!(
        published.contains(
            "Setup: waiting for manyhands/setup/01ARZ3NDEKTSV4RRFFQ69G5FAV to merge into main\n"
        ),
        "{published}"
    );
    assert!(
        published.contains("pull request: https://github.com/acme/widgets/compare/main...x\n"),
        "{published}"
    );

    let none = inspect(None);
    assert!(
        !none.contains("Setup:") && !none.contains("pull request"),
        "{none}"
    );
}

#[test]
fn repository_list_marks_a_pending_setup() {
    let list = |setup: Option<RepositorySetupDto>| {
        repository_list(&RepositoryListDto {
            items: vec![RepositorySummaryDto {
                root: "/repository".into(),
                enabled_at: None,
                accessibility: Accessibility::Accessible,
                configuration: configuration(),
                setup,
                index: IndexStateDto {
                    state: IndexState::Current,
                    refreshed_at: None,
                },
                problem_count: 0,
                publication: Publication::On,
            }],
            complete: true,
        })
        .stdout
    };
    assert!(
        list(Some(pending_setup("published", None))).ends_with("problems=0  setup=published\n")
    );
    assert!(list(Some(pending_setup("recorded", None))).ends_with("problems=0  setup=recorded\n"));
    assert!(list(None).ends_with("problems=0\n"));
}

#[test]
fn an_off_registration_says_so() {
    let list = |publication: Publication| {
        repository_list(&RepositoryListDto {
            items: vec![RepositorySummaryDto {
                root: "/repository".into(),
                enabled_at: None,
                accessibility: Accessibility::Accessible,
                configuration: configuration(),
                setup: None,
                index: IndexStateDto {
                    state: IndexState::Current,
                    refreshed_at: None,
                },
                problem_count: 0,
                publication,
            }],
            complete: true,
        })
        .stdout
    };
    let inspect = |publication: Option<Publication>| {
        repository_inspection(&RepositoryInspectionDto {
            selected_path: "/repository".into(),
            root: "/repository".into(),
            registered: publication.is_some(),
            head_branch: Some("main".into()),
            local_branches: vec!["main".into()],
            configuration: configuration(),
            setup: None,
            identity_state: IdentityAvailability::Available,
            remotes: vec![],
            operations: vec![],
            pull_requests: vec![],
            publication,
        })
        .stdout
    };

    assert!(list(Publication::Off).ends_with("problems=0  publication=off\n"));
    let off = inspect(Some(Publication::Off));
    assert!(off.contains("\nPublication: off\n"), "{off}");

    // An on registration, and a root that is not registered, are worded as
    // they were before the setting existed.
    assert!(list(Publication::On).ends_with("problems=0\n"));
    assert!(!inspect(Some(Publication::On)).contains("Publication:"));
    assert!(!inspect(None).contains("Publication:"));
}

/// `factory approve`'s diff prints line by line with every control character
/// escaped, a carriage return before a newline included (a change of a line's
/// ending is not a pair of identical lines), and `already_applied` says so.
#[test]
fn factory_approve_escapes_each_diff_line_and_says_when_nothing_is_to_do() {
    let data = crate::approve::FactoryApproveDto {
        factory_directory: crate::approve::FactoryDirectoryDto {
            path: Some("/factory".into()),
            exists: true,
        },
        waiting: vec![crate::approve::WaitingFileDto {
            source: "host:org/hub".into(),
            path: "a.md".into(),
            digest: "d".repeat(64),
            approved_digest: None,
            change: "changed",
            diff: "@@ -1 +1 @@\n-a\n+a\r\n+\u{1b}[31m\n".into(),
            roots: vec!["/r".into()],
        }],
        unread: Vec::new(),
        approved: Vec::new(),
    };
    let listed = factory_approve(&data, ResultCode::Ok).stdout;
    assert!(!listed.contains("Already approved"), "{listed}");
    assert!(
        !listed.contains('\r') && !listed.contains('\u{1b}'),
        "{listed:?}"
    );
    let lines: Vec<&str> = listed.lines().skip(2).collect();
    assert_eq!(
        lines,
        vec!["  @@ -1 +1 @@", "  -a", "  +a\\r", "  +\\u{1b}[31m"],
        "{listed}"
    );
    let applied = factory_approve(&data, ResultCode::AlreadyApplied).stdout;
    assert!(
        applied
            .lines()
            .any(|line| line == "Already approved: nothing to do."),
        "{applied}"
    );
}

/// A Unicode format character (a tag character, a right-to-left override)
/// is not a control character, yet it hides text from the operator who
/// reads a diff or a prompt, so the definition renderers print it escaped.
#[test]
fn definition_text_escapes_format_characters_in_the_approve_diff() {
    let data = crate::approve::FactoryApproveDto {
        factory_directory: crate::approve::FactoryDirectoryDto {
            path: Some("/factory".into()),
            exists: true,
        },
        waiting: vec![crate::approve::WaitingFileDto {
            source: "host:org/hub".into(),
            path: "a.md".into(),
            digest: "d".repeat(64),
            approved_digest: None,
            change: "changed",
            diff: "+a\u{e0041}b\n+c\u{202e}d\n+caf\u{e9}\n".into(),
            roots: vec!["/r".into()],
        }],
        unread: Vec::new(),
        approved: Vec::new(),
    };
    let listed = factory_approve(&data, ResultCode::Ok).stdout;
    let lines: Vec<&str> = listed.lines().skip(2).collect();
    assert_eq!(
        lines,
        vec!["  +a\\u{e0041}b", "  +c\\u{202e}d", "  +café"],
        "{listed:?}"
    );
}

#[test]
fn definition_text_escapes_format_characters_in_the_agent_show_body() {
    let data = AgentShowDto {
        name: "worker".into(),
        harness: Some("claude".into()),
        model: None,
        may_set: None,
        take: None,
        body: Some("do a\u{e0041}b\nthen c\u{202e}d\n".into()),
        digest: None,
        observation: None,
        published: None,
        valid: true,
        problems: Vec::new(),
    };
    let shown = agent_show(&data).stdout;
    assert!(
        shown.contains("\n  do a\\u{e0041}b\n  then c\\u{202e}d\n"),
        "{shown:?}"
    );
    assert!(
        !shown.contains('\u{e0041}') && !shown.contains('\u{202e}'),
        "{shown:?}"
    );
}

#[test]
fn queue_show_marks_only_a_closing_ticket() {
    let ticket = |id: &str, closing: bool| QueueTicketDto {
        root: "/repo".into(),
        id: id.into(),
        slug: Some(format!("vh-{id}")),
        title: Some("A title".into()),
        status: Some("open".into()),
        readiness: ReadinessState::Ready,
        priority: Some(5),
        assignee: None,
        worker: Some("Hopper".into()),
        closing,
    };
    let data = QueueShowDto {
        name: "implementation".into(),
        tickets: vec![ticket("A", false), ticket("B", true)],
        repositories: Vec::new(),
        unreadable: Vec::new(),
    };
    let stdout = queue_show(&data).stdout;
    let rows: Vec<&str> = stdout.lines().filter(|l| l.starts_with("ticket")).collect();
    assert_eq!(
        rows,
        [
            "ticket  A  vh-A  open  ready  priority=5  assignee=-  worker=Hopper  /repo  A title",
            "ticket  B  vh-B  open  ready  priority=5  assignee=-  worker=Hopper  closing  /repo  A title",
        ]
    );
    assert!(!stdout.contains("closing="));
}
