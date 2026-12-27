//! An item whose own worktree is not a valid context is here and needs
//! repair: every read says so instead of answering `item_not_found`.

use std::{fs, path::Path};

use git2::Repository;
use manyhands::{
    repository::{
        AuthoringKind, AuthoringTarget, ContextIntent, ExpectedPathObservation, ItemContextKind,
        ItemDto, ItemDtoKind, MetadataMatch, ResolvedRepository, SaveTicketRequest, TicketDraft,
        TicketFilter,
    },
    results::{ContextProblemReason, ProblemCode, ResultCode},
};

use super::support::{self, items};

type Break = fn(&Path, &str);

fn worktree(root: &Path, id: &str) -> std::path::PathBuf {
    root.join(".manyhands/worktrees").join(id)
}

/// Each way an item worktree is invalid, with the reason that names it.
const REASONS: [(&str, Break, ContextProblemReason); 5] = [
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
];

fn create_ticket(
    service: &manyhands::repository::RepositoryService,
    root: &Path,
    id: &str,
) {
    service
        .save_ticket(SaveTicketRequest {
            target: AuthoringTarget {
                root: root.to_owned(),
                kind: AuthoringKind::Ticket,
                item_id: items::item_id(id),
                intent: ContextIntent::Create,
                operation_id: support::new_operation_id(),
            },
            draft: TicketDraft {
                title: "Title".to_owned(),
                ticket_type: "task".to_owned(),
                status: "open".to_owned(),
                project: None,
                team: None,
                body: "Body.\n".to_owned(),
            },
            expected_path: ExpectedPathObservation::Missing,
        })
        .unwrap();
}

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
    assert_eq!(entry.context.branch.as_deref(), Some(branch.as_str()), "{row}");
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
    assert_eq!(shown.index.state, manyhands::repository::IndexState::Current);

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
        other.items.iter().all(|entry| entry.id.as_deref() != Some(id)),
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
                    create_ticket(&enabled.service, root, items::TICKET_A);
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
