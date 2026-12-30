//! An item whose own worktree is not a valid context is here and needs
//! repair: every read says so instead of answering `item_not_found`.

use std::{fs, path::Path};

use git2::Repository;
use manyhands::{
    repository::{
        ItemContextKind, ItemDto, ItemDtoKind, MetadataMatch, ResolvedRepository, TicketFilter,
    },
    results::{ContextProblemReason, ProblemCode, ResultCode},
};

use super::support::{self, items};

type Break = fn(&Path, &str);

fn worktree(root: &Path, id: &str) -> std::path::PathBuf {
    root.join(".manyhands/worktrees").join(id)
}

/// Each way an item worktree is invalid, with the reason that names it.
const REASONS: [(&str, Break, ContextProblemReason); 8] = [
    (
        "the registered repository cannot be opened",
        |root, id| fs::remove_file(worktree(root, id).join(".git")).unwrap(),
        ContextProblemReason::Unreadable,
    ),
    (
        "the folder is not registered",
        |root, id| fs::remove_dir_all(root.join(".git/worktrees").join(id)).unwrap(),
        ContextProblemReason::NotRegistered,
    ),
    (
        "Git records another path",
        |root, id| {
            let elsewhere = root.join("elsewhere");
            fs::create_dir_all(&elsewhere).unwrap();
            let elsewhere = elsewhere.canonicalize().unwrap();
            fs::write(
                root.join(".git/worktrees").join(id).join("gitdir"),
                format!("{}\n", elsewhere.join(".git").display()),
            )
            .unwrap();
        },
        ContextProblemReason::Misplaced,
    ),
    (
        "another branch is checked out",
        |root, id| {
            let repository = Repository::open(worktree(root, id)).unwrap();
            let head = repository.head().unwrap().target().unwrap();
            repository.set_head_detached(head).unwrap();
        },
        ContextProblemReason::WrongBranch,
    ),
    (
        "the branch has no valid copy",
        |root, id| {
            // A ticket's file is gone; a document gets a second file with its ID.
            let ticket = worktree(root, id).join(items::ticket_path(id));
            if ticket.exists() {
                fs::remove_file(ticket).unwrap();
            } else {
                items::write(
                    &worktree(root, id),
                    "docs/copy.md",
                    &items::document_source(id, "Copy", ""),
                );
            }
        },
        ContextProblemReason::ItemMissing,
    ),
    (
        "a commit deleted the saved copy",
        |root, id| {
            let path = worktree(root, id);
            let ticket = items::ticket_path(id);
            let file = if path.join(&ticket).exists() {
                ticket
            } else {
                "docs/a.md".into()
            };
            fs::remove_file(path.join(&file)).unwrap();
            let repository = Repository::open(&path).unwrap();
            let mut index = repository.index().unwrap();
            index.remove_path(Path::new(&file)).unwrap();
            index.write().unwrap();
            let tree = repository.find_tree(index.write_tree().unwrap()).unwrap();
            let parent = repository.head().unwrap().peel_to_commit().unwrap();
            let signature = git2::Signature::now("Test", "test@example.invalid").unwrap();
            repository
                .commit(
                    Some("HEAD"),
                    &signature,
                    &signature,
                    "delete the item",
                    &tree,
                    &[&parent],
                )
                .unwrap();
        },
        ContextProblemReason::ItemMissing,
    ),
    (
        "the worktree path is a file",
        |root, id| {
            let path = worktree(root, id);
            fs::remove_dir_all(&path).unwrap();
            fs::write(&path, "").unwrap();
        },
        ContextProblemReason::NotAFolder,
    ),
    (
        "the branch has no worktree",
        |root, id| fs::remove_dir_all(worktree(root, id)).unwrap(),
        ContextProblemReason::NoWorktree,
    ),
];

fn assert_entry(
    entry: &ItemDto,
    root: &str,
    id: &str,
    kind: ItemDtoKind,
    reason: ContextProblemReason,
    row: &str,
) {
    let folder = format!(".manyhands/worktrees/{id}");
    assert_eq!(entry.id.as_deref(), Some(id), "{row}");
    assert_eq!(entry.kind, kind, "{row}");
    assert_eq!(entry.path, folder, "{row}");
    assert_eq!(entry.context.kind, ItemContextKind::Invalid, "{row}");
    assert_eq!(entry.context.worktree, root, "{row}");
    assert_eq!(entry.context.head_oid, None, "{row}");
    let branch = match kind {
        ItemDtoKind::Ticket => format!("manyhands/ticket/{id}"),
        ItemDtoKind::Document => format!("manyhands/document/{id}"),
    };
    assert_eq!(
        entry.context.branch.as_deref(),
        Some(branch.as_str()),
        "{row}"
    );
    // Nothing was read from the broken worktree.
    assert!(
        entry.title.is_none()
            && entry.status.is_none()
            && entry.body.is_none()
            && entry.source.is_none()
            && entry.observation.is_none()
            && entry.readiness.is_none()
            && entry.closure.is_none()
            && entry.changed_at.is_none()
            && entry.deps.is_empty(),
        "{row}: {entry:?}"
    );
    let own = &entry.problems[0];
    assert_eq!(own.code, ProblemCode::ContextProblem, "{row}");
    assert_eq!(own.path.as_deref(), Some(folder.as_str()), "{row}");
    assert_eq!(own.reason, Some(reason), "{row}");
    assert_eq!(own.guidance(), reason.guidance(), "{row}");
}

fn nothing_matches() -> TicketFilter {
    TicketFilter {
        status: vec!["no-such-status".to_owned()],
        ..Default::default()
    }
}

fn check_reads(
    service: &manyhands::repository::RepositoryService,
    repo: &ResolvedRepository,
    root: &str,
    id: &str,
    kind: ItemDtoKind,
    reason: ContextProblemReason,
    row: &str,
) {
    let shown = service.show_item(repo, &items::item_id(id)).unwrap();
    assert_entry(&shown, root, id, kind, reason, row);
    assert_eq!(
        shown.index.state,
        manyhands::repository::IndexState::Current
    );

    // Listed under a filter that matches nothing, and in no list of the
    // other kind.
    let (listed, other) = match kind {
        ItemDtoKind::Ticket => (
            service.list_tickets(repo, &nothing_matches()).unwrap(),
            service.list_documents(repo).unwrap(),
        ),
        ItemDtoKind::Document => (
            service
                .list_documents_matching(
                    repo,
                    &[MetadataMatch {
                        key: "absent".to_owned(),
                        value: None,
                    }],
                )
                .unwrap(),
            service
                .list_tickets(repo, &TicketFilter::default())
                .unwrap(),
        ),
    };
    let entry = listed
        .items
        .iter()
        .find(|entry| entry.id.as_deref() == Some(id))
        .unwrap_or_else(|| panic!("{row}: not listed: {listed:?}"));
    assert_entry(entry, root, id, kind, reason, row);
    assert!(
        other
            .items
            .iter()
            .all(|entry| entry.id.as_deref() != Some(id)),
        "{row}"
    );

    let status = service.index_status(repo).unwrap();
    let problem = status
        .problems
        .iter()
        .find(|problem| {
            problem.code == ProblemCode::ContextProblem
                && problem.path.as_deref() == Some(&format!(".manyhands/worktrees/{id}")[..])
        })
        .unwrap_or_else(|| panic!("{row}: {status:?}"));
    assert_eq!(problem.reason, Some(reason), "{row}");
    assert_eq!(problem.guidance(), reason.guidance(), "{row}");
}

#[test]
fn an_item_only_on_its_branch_reads_with_its_context_problem() {
    for kind in [ItemDtoKind::Ticket, ItemDtoKind::Document] {
        for (name, invalidate, reason) in REASONS {
            let row = format!("{kind:?}: {name}");
            let fixture = support::born_repository();
            let enabled = support::enabled_repository(&fixture);
            let root = &fixture.root;
            items::commit(&fixture, &[], 0);
            let id = match kind {
                ItemDtoKind::Ticket => {
                    items::create_ticket_context(&enabled.service, root, items::TICKET_A);
                    items::TICKET_A
                }
                ItemDtoKind::Document => {
                    items::create_document_context(
                        &enabled.service,
                        root,
                        items::DOCUMENT_A,
                        "docs/a.md",
                    );
                    items::DOCUMENT_A
                }
            };
            items::refresh_completely(&enabled.service, root);
            invalidate(root, id);
            items::rebuild(&enabled.service, root);

            let repo = enabled.service.resolve_repository(root).unwrap();
            let root_text = fs::canonicalize(root).unwrap().to_str().unwrap().to_owned();
            check_reads(&enabled.service, &repo, &root_text, id, kind, reason, &row);
        }
    }
}

#[test]
fn a_directory_no_branch_names_is_no_item() {
    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    let root = &fixture.root;
    items::commit(&fixture, &[], 0);
    fs::create_dir_all(worktree(root, items::TICKET_A)).unwrap();
    items::rebuild(&enabled.service, root);
    let repo = enabled.service.resolve_repository(root).unwrap();

    let error = enabled
        .service
        .show_item(&repo, &items::item_id(items::TICKET_A))
        .unwrap_err();
    assert_eq!(error.code(), ResultCode::ItemNotFound);
    assert!(
        enabled
            .service
            .list_tickets(&repo, &TicketFilter::default())
            .unwrap()
            .items
            .is_empty()
    );
    assert!(
        enabled
            .service
            .index_status(&repo)
            .unwrap()
            .problems
            .iter()
            .any(|problem| problem.code == ProblemCode::ContextProblem)
    );
}

/// Create made the item's branch and worktree and nothing is saved yet: the
/// primary's files, even ones that are no managed item, are not the new
/// item's, so no read presents it.
#[test]
fn a_context_made_for_a_new_document_is_no_item_whatever_the_primary_holds() {
    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    let root = &fixture.root;
    items::write(root, "docs/plain.md", "Plain Markdown, no front matter.\n");
    items::commit(&fixture, &["docs/plain.md"], 0);
    let id = items::DOCUMENT_A;
    let made = std::process::Command::new("git")
        .current_dir(root)
        .args(["worktree", "add", "-b", &format!("manyhands/document/{id}")])
        .arg(worktree(root, id))
        .output()
        .unwrap();
    assert!(made.status.success(), "{made:?}");
    items::rebuild(&enabled.service, root);
    let repo = enabled.service.resolve_repository(root).unwrap();

    let error = enabled
        .service
        .show_item(&repo, &items::item_id(id))
        .unwrap_err();
    assert_eq!(error.code(), ResultCode::ItemNotFound);
    let listed = enabled.service.list_documents(&repo).unwrap();
    assert!(
        listed
            .items
            .iter()
            .all(|item| item.id.as_deref() != Some(id)),
        "{:?}",
        listed.items
    );
}

fn branch_only_ticket(
    break_it: Break,
) -> (
    support::TestRepository,
    support::EnabledRepository,
    ResolvedRepository,
) {
    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    items::commit(&fixture, &[], 0);
    items::create_ticket_context(&enabled.service, &fixture.root, items::TICKET_A);
    items::refresh_completely(&enabled.service, &fixture.root);
    break_it(&fixture.root, items::TICKET_A);
    items::rebuild(&enabled.service, &fixture.root);
    let repo = enabled.service.resolve_repository(&fixture.root).unwrap();
    (fixture, enabled, repo)
}

#[test]
fn an_unfinished_operation_holding_the_item_changes_the_reason_and_the_guidance() {
    let (fixture, enabled, repo) = branch_only_ticket(REASONS[3].1);
    let id = items::TICKET_A;
    let reason_of = || {
        enabled
            .service
            .show_item(&repo, &items::item_id(id))
            .unwrap()
            .problems[0]
            .reason
    };
    assert_eq!(reason_of(), Some(ContextProblemReason::WrongBranch));

    // A poll's materialization of the item has not finished.
    // (Without its operation row, which the row is only checked against.)
    let registry = items::index(enabled.data_directory.path());
    registry.pragma_update(None, "foreign_keys", "OFF").unwrap();
    registry
        .execute(
            "INSERT INTO remote_poll_materializations
                 (repository_id, kind, item_id, operation_ulid, target_oid, step)
             SELECT id, 'ticket', ?1, '01ARZ3NDEKTSV4RRFFQ69G5FAV',
                    '0000000000000000000000000000000000000001', 'intended'
               FROM repositories",
            [id],
        )
        .unwrap();
    assert_eq!(reason_of(), Some(ContextProblemReason::OperationPending));
    let status = enabled.service.index_status(&repo).unwrap();
    assert!(status.problems.iter().any(|problem| {
        problem.code == ProblemCode::ContextProblem
            && problem.reason == Some(ContextProblemReason::OperationPending)
            && problem.guidance() == ContextProblemReason::OperationPending.guidance()
    }));

    // It ended: the reason the context was observed with is back, with no
    // refresh in between.
    items::index(enabled.data_directory.path())
        .execute(
            "UPDATE remote_poll_materializations SET step = 'complete'",
            [],
        )
        .unwrap();
    assert_eq!(reason_of(), Some(ContextProblemReason::WrongBranch));
    drop(fixture);
}

#[test]
fn comments_of_an_item_whose_context_is_invalid_say_why_there_are_none() {
    let (_fixture, enabled, repo) = branch_only_ticket(REASONS[3].1);
    let list = enabled
        .service
        .list_comments(&repo, &items::item_id(items::TICKET_A))
        .unwrap();
    assert!(list.items.is_empty());
    assert!(!list.complete);
    assert_eq!(list.context.kind, ItemContextKind::Invalid);
    assert_eq!(list.problems.len(), 1);
    assert_eq!(list.problems[0].code, ProblemCode::ContextProblem);
    assert_eq!(
        list.problems[0].reason,
        Some(ContextProblemReason::WrongBranch)
    );
}

#[test]
fn an_item_on_the_primary_keeps_its_copy_and_carries_the_problem() {
    let fixture = support::born_repository();
    let enabled = support::enabled_repository(&fixture);
    let root = &fixture.root;
    let id = items::TICKET_A;
    let path = items::ticket_path(id);
    items::write(root, &path, &items::ticket_source(id, "On main", ""));
    items::commit(&fixture, &[&path], 0);
    // A folder where its worktree would be, which Git does not register.
    fs::create_dir_all(worktree(root, id)).unwrap();
    items::rebuild(&enabled.service, root);
    let repo = enabled.service.resolve_repository(root).unwrap();
    let folder = format!(".manyhands/worktrees/{id}");

    let shown = enabled
        .service
        .show_item(&repo, &items::item_id(id))
        .unwrap();
    assert_eq!(shown.context.kind, ItemContextKind::Primary);
    assert_eq!(shown.title.as_deref(), Some("On main"));
    assert!(shown.source.is_some());
    let own = shown
        .problems
        .iter()
        .find(|problem| problem.code == ProblemCode::ContextProblem)
        .unwrap();
    assert_eq!(own.path.as_deref(), Some(folder.as_str()));
    assert_eq!(own.reason, Some(ContextProblemReason::NotRegistered));

    let listed = enabled
        .service
        .list_tickets(&repo, &TicketFilter::default())
        .unwrap();
    assert_eq!(listed.items.len(), 1);
    assert_eq!(listed.items[0].title.as_deref(), Some("On main"));
    assert!(
        listed.items[0]
            .problems
            .iter()
            .any(|problem| problem.code == ProblemCode::ContextProblem)
    );
    // The filters apply to it as to any item.
    assert!(
        enabled
            .service
            .list_tickets(&repo, &nothing_matches())
            .unwrap()
            .items
            .is_empty()
    );

    let by_path = enabled
        .service
        .show_path(&repo, None, Path::new(&path))
        .unwrap();
    assert!(
        by_path
            .problems
            .iter()
            .any(|problem| problem.code == ProblemCode::ContextProblem)
    );

    let comments = enabled
        .service
        .list_comments(&repo, &items::item_id(id))
        .unwrap();
    assert!(!comments.complete);
    assert!(
        comments
            .problems
            .iter()
            .any(|problem| problem.code == ProblemCode::ContextProblem)
    );
}

#[test]
fn a_write_looks_up_an_item_with_an_invalid_context_as_a_missing_one() {
    let (_fixture, enabled, repo) = branch_only_ticket(REASONS[1].1);
    let id = items::item_id(items::TICKET_A);

    assert!(enabled.service.show_item(&repo, &id).is_ok());
    let error = enabled.service.show_item_for_write(&repo, &id).unwrap_err();
    assert_eq!(error.code(), ResultCode::ItemNotFound);
    assert_eq!(error.scope.item_id.as_deref(), Some(items::TICKET_A));
}

#[test]
fn an_item_on_the_primary_with_no_folder_or_no_worktree_carries_the_problem() {
    for kind in [ItemDtoKind::Ticket, ItemDtoKind::Document] {
        for (name, reason) in [
            ("a file", ContextProblemReason::NotAFolder),
            ("no worktree", ContextProblemReason::NoWorktree),
        ] {
            let row = format!("{kind:?}: {name}");
            let fixture = support::born_repository();
            let enabled = support::enabled_repository(&fixture);
            let root = &fixture.root;
            let (id, path, source, branch) = match kind {
                ItemDtoKind::Ticket => {
                    let id = items::TICKET_A;
                    (
                        id,
                        items::ticket_path(id),
                        items::ticket_source(id, "On main", ""),
                        format!("manyhands/ticket/{id}"),
                    )
                }
                ItemDtoKind::Document => {
                    let id = items::DOCUMENT_A;
                    (
                        id,
                        "docs/a.md".to_owned(),
                        items::document_source(id, "On main", ""),
                        format!("manyhands/document/{id}"),
                    )
                }
            };
            items::write(root, &path, &source);
            items::commit(&fixture, &[&path], 0);
            let repository = Repository::open(root).unwrap();
            let head = repository.head().unwrap().peel_to_commit().unwrap();
            repository.branch(&branch, &head, false).unwrap();
            if reason == ContextProblemReason::NotAFolder {
                fs::create_dir_all(worktree(root, id).parent().unwrap()).unwrap();
                fs::write(worktree(root, id), "").unwrap();
            }
            items::rebuild(&enabled.service, root);
            let repo = enabled.service.resolve_repository(root).unwrap();

            let shown = enabled
                .service
                .show_item(&repo, &items::item_id(id))
                .unwrap();
            assert_eq!(shown.context.kind, ItemContextKind::Primary, "{row}");
            assert_eq!(shown.title.as_deref(), Some("On main"), "{row}");
            let own = shown
                .problems
                .iter()
                .find(|problem| problem.code == ProblemCode::ContextProblem)
                .unwrap_or_else(|| panic!("{row}: {:?}", shown.problems));
            assert_eq!(
                own.path.as_deref(),
                Some(format!(".manyhands/worktrees/{id}").as_str()),
                "{row}"
            );
            assert_eq!(own.reason, Some(reason), "{row}");
            assert_eq!(own.guidance(), reason.guidance(), "{row}");
        }
    }
}

#[test]
fn an_unfinished_operation_leaves_a_branch_with_no_worktree_pending_not_missing() {
    // (action, target's last part, state, step, held): a release that
    // removed the worktree and has not deleted the branch, and a context
    // made or materialized and not finished, hold the item; one that
    // finished, was abandoned or was refused does not.
    let rows = [
        (
            "release_context",
            "Release",
            "created",
            "context_worktree_released",
            true,
        ),
        ("prepare_context", "Materialize", "failed", "", true),
        (
            "prepare_context",
            "Create",
            "created",
            "worktree_observed",
            true,
        ),
        (
            "prepare_context",
            "Materialize",
            "completed",
            "authoritative_observed",
            false,
        ),
        (
            "prepare_context",
            "Materialize",
            "completed",
            "abandoned",
            false,
        ),
        (
            "prepare_context",
            "Materialize",
            "failed",
            "rejected",
            false,
        ),
    ];
    for (action, last, state, step, held) in rows {
        let row = format!("{action} {last} {state} {step}");
        let (_fixture, enabled, repo) = branch_only_ticket(REASONS[7].1);
        let id = items::TICKET_A;
        let reason_of = || {
            enabled
                .service
                .show_item(&repo, &items::item_id(id))
                .unwrap()
                .problems[0]
                .reason
        };
        assert_eq!(reason_of(), Some(ContextProblemReason::NoWorktree), "{row}");
        let registry = items::index(enabled.data_directory.path());
        registry
            .execute(
                "INSERT INTO operation_records
                     (repository_id, root_path, action, target, state, completed_step, observed_at)
                 SELECT id, root_path, ?1, ?2, ?3, NULLIF(?4, ''), 0
                   FROM repositories",
                rusqlite::params![
                    action,
                    format!("authoring-context-v1/ticket/{id}/{last}"),
                    state,
                    step
                ],
            )
            .unwrap();
        let expected = if held {
            ContextProblemReason::OperationPending
        } else {
            ContextProblemReason::NoWorktree
        };
        assert_eq!(reason_of(), Some(expected), "{row}");
    }
}
