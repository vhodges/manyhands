//! The item's header block, over real repositories: the breadcrumb, the
//! chips and the details they ask for, the state pill, the lifecycle action,
//! the banners that D1's status lines became, a nonconforming file's
//! "Needs fixing", and the tab order from the strip into the page.

use std::{cell::RefCell, path::Path, rc::Rc, time::Duration};

use gpui_kit::{ElementId, Entity, Role, TestAppContext, test::TestWindowExt};
use manyhands::{
    repository::{
        ItemDto, ItemDtoKind, LeaseHolderForTesting, LeaseKind, ProblemDto, RepositoryService,
        TicketFilter,
    },
    results::{ProblemCode, ResultCode},
};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

use super::{
    ItemPane, NOT_REFRESHED, RECOVERY,
    banners::{Banner, NEEDS_FIXING, Tone, most_severe_first},
    chips::{ChipField, JUST_NOW, OpenDetails, relative_time},
    header::{CRUMB_SEPARATOR, LIFECYCLE_ACTION, TICKETS},
    pill::{PillState, pill_words, viewing_state},
};
use crate::desktop::{
    model::{
        item::{APPROVE, APPROVE_AND_MERGE, CLOSE_TICKET, ItemReads, REPAIR, WITHDRAW_CLOSURE},
        list_state::LABEL_BUSY,
        navigation::OpenTarget,
    },
    services::ReadResult,
    test_support::{
        drafts::store_draft,
        fixtures::{Fixture, item_id, ticket_path},
        snapshot::RepositorySnapshot,
    },
    view::harness::{Shell, key},
};

const CODED: &str = "01ARZ3NDEKTSV4RRFFQ69G5FP0";
const UNCODED: &str = "01ARZ3NDEKTSV4RRFFQ69G5FP1";
const PARENT: &str = "01ARZ3NDEKTSV4RRFFQ69G5FP2";
const CHILD: &str = "01ARZ3NDEKTSV4RRFFQ69G5FP3";
const OPEN_DEP: &str = "01ARZ3NDEKTSV4RRFFQ69G5FP4";
const CLOSED_DEP: &str = "01ARZ3NDEKTSV4RRFFQ69G5FP5";
const BLOCKED: &str = "01ARZ3NDEKTSV4RRFFQ69G5FP6";
const READY: &str = "01ARZ3NDEKTSV4RRFFQ69G5FP7";
const SAVED: &str = "01ARZ3NDEKTSV4RRFFQ69G5FP8";
const CLOSED: &str = "01ARZ3NDEKTSV4RRFFQ69G5FP9";
const BROKEN: &str = "01ARZ3NDEKTSV4RRFFQ69G5FPA";
const DOCUMENT: &str = "01ARZ3NDEKTSV4RRFFQ69G5FQ0";
const OTHER_DOCUMENT: &str = "01ARZ3NDEKTSV4RRFFQ69G5FQ1";
const SLUG: &str = "ae-k9x2b";
const PARENT_SLUG: &str = "mh-vh-w03xy";
const MARKER: &str = "docs/marker.md";

/// A managed document's source at `id`, with `extra` front matter lines.
fn document_source(id: &str, title: &str, extra: &str) -> String {
    format!(
        "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: {id}\ntitle: {title}\n\
         {extra}---\nBody of {title}.\n"
    )
}

/// One repository, `a`, built by `build` and refreshed, in an open
/// window.
fn shell(
    cx: &mut TestAppContext,
    build: impl FnOnce(&Fixture, &Path),
) -> (Shell, std::path::PathBuf) {
    let fixture = Fixture::new();
    let root = fixture.create_repository("a");
    build(&fixture, &root);
    fixture.refresh(&root);
    (Shell::open(fixture, cx), root)
}

fn open(shell: &Shell, target: OpenTarget, cx: &mut TestAppContext) {
    shell
        .workspace
        .update(cx, |workspace, cx| workspace.open_item(target, cx));
    shell.run(cx);
}

fn ticket(root: &Path, id: &str) -> OpenTarget {
    OpenTarget::Item {
        repo: key(root),
        kind: ItemDtoKind::Ticket,
        id: item_id(id),
    }
}

fn document(root: &Path, id: &str) -> OpenTarget {
    OpenTarget::Item {
        repo: key(root),
        kind: ItemDtoKind::Document,
        id: item_id(id),
    }
}

/// A file read by its path, from the repository's root.
fn inspect(root: &Path, path: &str) -> OpenTarget {
    OpenTarget::Inspect {
        repo: key(root),
        worktree: key(root),
        path: path.to_owned(),
    }
}

fn shown(shell: &Shell, root: &Path, id: &str) -> ItemDto {
    let service = shell.fixture.service();
    let repo = service.resolve_repository(root).unwrap();
    service.show_item(&repo, &item_id(id)).unwrap()
}

fn pane(shell: &Shell, cx: &mut TestAppContext) -> Entity<ItemPane> {
    shell
        .workspace
        .read_with(cx, |workspace, _| workspace.item_pane())
        .expect("an item tab is shown")
}

/// Whether the element `id` is drawn inside `within`.
fn inside(
    shell: &Shell,
    id: impl Into<ElementId>,
    within: &'static str,
    cx: &mut TestAppContext,
) -> bool {
    let id = id.into();
    shell.frame(cx, |window, _| {
        window
            .try_find(id)
            .is_some_and(|element| element.path().contains(&ElementId::from(within)))
    })
}

fn in_header(shell: &Shell, id: impl Into<ElementId>, cx: &mut TestAppContext) -> bool {
    inside(shell, id, "item-header", cx)
}

/// The role the element `id` reports to assistive tech.
fn role(shell: &Shell, id: impl Into<ElementId>, cx: &mut TestAppContext) -> Option<Role> {
    let id = id.into();
    shell.frame(cx, |window, _| {
        window.try_find(id).and_then(|element| element.role())
    })
}

fn focused(shell: &Shell, id: impl Into<ElementId>, cx: &mut TestAppContext) -> bool {
    let id = id.into();
    shell.frame(cx, |window, _| {
        window
            .try_find(id)
            .is_some_and(|element| element.focused() == Some(true))
    })
}

/// The breadcrumb names the repository, then a ticket's Tickets and short
/// code (its ID when it has none), or a document's or file's folder and
/// file name.
#[gpui_kit::test]
fn the_breadcrumb_names_the_repository_section_and_file(cx: &mut TestAppContext) {
    let (shell, root) = shell(cx, |fixture, root| {
        fixture.commit_ticket(root, CODED, "Coded", &format!("slug: {SLUG}\n"));
        fixture.commit_ticket(root, UNCODED, "Uncoded", "");
        fixture.commit_file(
            root,
            "docs/notes/kept.md",
            document_source(DOCUMENT, "Kept", "").as_bytes(),
        );
        fixture.commit_nonconforming_document(root, MARKER);
    });
    let crumb = |parts: [&str; 3]| parts.join(CRUMB_SEPARATOR);

    open(&shell, ticket(&root, CODED), cx);
    assert_eq!(
        shell.label("item-breadcrumb", cx),
        Some(crumb(["a", TICKETS, SLUG]))
    );
    assert!(in_header(&shell, "item-breadcrumb", cx));

    open(&shell, ticket(&root, UNCODED), cx);
    assert_eq!(
        shell.label("item-breadcrumb", cx),
        Some(crumb(["a", TICKETS, UNCODED]))
    );

    open(&shell, document(&root, DOCUMENT), cx);
    assert_eq!(
        shell.label("item-breadcrumb", cx),
        Some(crumb(["a", "docs/notes", "kept.md"]))
    );

    open(&shell, inspect(&root, MARKER), cx);
    assert_eq!(
        shell.label("item-breadcrumb", cx),
        Some(crumb(["a", "docs", "marker.md"]))
    );
}

/// A ticket's chips: Type, Status, Project, Team and Parent by its short
/// code, then All details. One without project, team or parent has no
/// chip for them, and a ticket has no document chips.
#[gpui_kit::test]
fn ticket_chips_show_type_status_project_team_and_parent(cx: &mut TestAppContext) {
    let (shell, root) = shell(cx, |fixture, root| {
        fixture.commit_ticket(root, PARENT, "Parent", &format!("slug: {PARENT_SLUG}\n"));
        fixture.commit_ticket(
            root,
            CHILD,
            "Child",
            &format!("project: manyhands\nteam: core\nparent: {PARENT}\n"),
        );
        fixture.commit_ticket(root, UNCODED, "Bare", "");
    });
    open(&shell, ticket(&root, CHILD), cx);
    for (field, label) in [
        (ChipField::Type, "Type task"),
        (ChipField::Status, "Status open"),
        (ChipField::Project, "Project manyhands"),
        (ChipField::Team, "Team core"),
        (ChipField::Parent, "Parent mh-vh-w03xy"),
        (ChipField::All, "All details"),
    ] {
        assert_eq!(shell.label(field.id(), cx).as_deref(), Some(label));
        assert!(in_header(&shell, field.id(), cx), "{label}");
    }
    for field in [
        ChipField::WaitingOn,
        ChipField::Author,
        ChipField::Date,
        ChipField::Updated,
    ] {
        assert!(!shell.present(field.id(), cx), "{field:?}");
    }

    open(&shell, ticket(&root, UNCODED), cx);
    assert!(shell.present(ChipField::Type.id(), cx));
    assert!(shell.present(ChipField::Status.id(), cx));
    for field in [ChipField::Project, ChipField::Team, ChipField::Parent] {
        assert!(!shell.present(field.id(), cx), "{field:?}");
    }
    assert!(shell.present(ChipField::All.id(), cx));
}

/// A ticket's queue, priority, assignee and worker show as chips when it
/// has them, the last two by name without the address; one without them has
/// none of the four.
#[gpui_kit::test]
fn the_ticket_field_chips_show_when_present(cx: &mut TestAppContext) {
    let (shell, root) = shell(cx, |fixture, root| {
        fixture.commit_ticket(
            root,
            CHILD,
            "Fielded",
            "queue: implementation\npriority: 2\nassignee: Ada Lovelace <ada@example.com>\n\
             worker: Grace Hopper <grace@example.com>\nworker_since: 2026-12-05T10:00:00Z\n",
        );
        fixture.commit_ticket(root, UNCODED, "Bare", "");
    });
    open(&shell, ticket(&root, CHILD), cx);
    for (field, label) in [
        (ChipField::Queue, "Queue implementation"),
        (ChipField::Priority, "Priority 2"),
        (ChipField::Assignee, "Assignee Ada Lovelace"),
        (ChipField::Worker, "Worker Grace Hopper"),
    ] {
        assert_eq!(shell.label(field.id(), cx).as_deref(), Some(label));
        assert!(in_header(&shell, field.id(), cx), "{label}");
    }

    open(&shell, ticket(&root, UNCODED), cx);
    for field in [
        ChipField::Queue,
        ChipField::Priority,
        ChipField::Assignee,
        ChipField::Worker,
    ] {
        assert!(!shell.present(field.id(), cx), "{field:?}");
    }
}

/// Waiting on shows while the ticket is blocked, naming the open
/// dependency; a ticket whose only dependency is closed, and one with
/// none, show no Waiting on.
#[gpui_kit::test]
fn waiting_on_shows_only_when_blocked(cx: &mut TestAppContext) {
    let (shell, root) = shell(cx, |fixture, root| {
        fixture.create_ticket(root, OPEN_DEP, "Open dependency", "open");
        fixture.commit_closed_ticket(root, CLOSED_DEP, "Closed dependency");
        fixture.create_ticket_with_deps(root, BLOCKED, "Blocked", "open", &[OPEN_DEP]);
        fixture.create_ticket_with_deps(root, READY, "Ready", "open", &[CLOSED_DEP]);
    });
    let dependency = shown(&shell, &root, OPEN_DEP);
    let code = dependency.slug.unwrap_or_else(|| OPEN_DEP.to_owned());

    open(&shell, ticket(&root, BLOCKED), cx);
    assert_eq!(
        shell.label(ChipField::WaitingOn.id(), cx),
        Some(format!("Waiting on {code}"))
    );
    assert!(in_header(&shell, ChipField::WaitingOn.id(), cx));

    open(&shell, ticket(&root, READY), cx);
    assert!(
        shell.present(ChipField::Status.id(), cx),
        "the ticket is read"
    );
    assert!(!shell.present(ChipField::WaitingOn.id(), cx));

    open(&shell, ticket(&root, OPEN_DEP), cx);
    assert!(
        shell.present(ChipField::Status.id(), cx),
        "the ticket is read"
    );
    assert!(!shell.present(ChipField::WaitingOn.id(), cx));
}

/// A document's Status, Author and Date are chips only when their keys
/// hold strings; Updated and All details are always there; a document has
/// no ticket chips.
#[gpui_kit::test]
fn document_chips_show_status_author_and_date_only_when_strings(cx: &mut TestAppContext) {
    let (shell, root) = shell(cx, |fixture, root| {
        fixture.commit_file(
            root,
            "docs/strings.md",
            document_source(
                DOCUMENT,
                "Strings",
                "status: draft\nauthor: Vince Hodges\ndate: 2026-10-05\n",
            )
            .as_bytes(),
        );
        fixture.commit_file(
            root,
            "docs/others.md",
            document_source(
                OTHER_DOCUMENT,
                "Others",
                "status: 3\nauthor: [Ada, Grace]\ndate:\n  year: 2026\n",
            )
            .as_bytes(),
        );
    });
    open(&shell, document(&root, DOCUMENT), cx);
    for (field, label) in [
        (ChipField::Status, "Status draft"),
        (ChipField::Author, "Author Vince Hodges"),
        (ChipField::Date, "Date 2026-10-05"),
        (ChipField::All, "All details"),
    ] {
        assert_eq!(shell.label(field.id(), cx).as_deref(), Some(label));
        assert!(in_header(&shell, field.id(), cx), "{label}");
    }
    assert!(shell.present(ChipField::Updated.id(), cx));
    for field in [
        ChipField::Type,
        ChipField::Project,
        ChipField::Team,
        ChipField::Parent,
        ChipField::WaitingOn,
    ] {
        assert!(!shell.present(field.id(), cx), "{field:?}");
    }

    open(&shell, document(&root, OTHER_DOCUMENT), cx);
    for field in [ChipField::Status, ChipField::Author, ChipField::Date] {
        assert!(!shell.present(field.id(), cx), "{field:?}");
    }
    assert!(shell.present(ChipField::Updated.id(), cx));
    assert!(shell.present(ChipField::All.id(), cx));
}

/// Updated is the document's `changed_at` relative to now: just now, in
/// minutes, hours and days, then the date; a time that cannot be read is
/// shown as given.
#[gpui_kit::test]
fn updated_is_relative_to_changed_at(cx: &mut TestAppContext) {
    let now = OffsetDateTime::parse("2026-10-27T12:00:00Z", &Rfc3339).unwrap();
    for (at, words) in [
        ("2026-10-27T11:59:30Z", JUST_NOW),
        ("2026-10-27T12:05:00Z", JUST_NOW),
        ("2026-10-27T11:35:00Z", "25 min ago"),
        ("2026-10-27T13:35:00+02:00", "25 min ago"),
        ("2026-10-27T10:59:00Z", "1 hour ago"),
        ("2026-10-27T07:00:00Z", "5 hours ago"),
        ("2026-10-26T11:00:00Z", "1 day ago"),
        ("2026-10-20T12:00:00Z", "7 days ago"),
        ("2026-09-01T12:00:00Z", "2026-09-01"),
        ("not a time", "not a time"),
    ] {
        assert_eq!(relative_time(at, now), words, "{at}");
    }

    let (shell, root) = shell(cx, |fixture, root| {
        fixture.create_document(root, DOCUMENT, "docs/first.md", "First");
    });
    let changed = shown(&shell, &root, DOCUMENT)
        .changed_at
        .expect("an indexed document has a change time");
    let before = OffsetDateTime::now_utc();
    open(&shell, document(&root, DOCUMENT), cx);
    let label = shell.label(ChipField::Updated.id(), cx);
    let after = OffsetDateTime::now_utc();
    let wanted = [before, after].map(|now| format!("Updated {}", relative_time(&changed, now)));
    assert!(
        label.as_ref().is_some_and(|label| wanted.contains(label)),
        "{label:?} {wanted:?}"
    );
}

/// Every chip, by click, and a focused chip by Enter, emits
/// `OpenDetails` for its own field.
#[gpui_kit::test]
fn every_chip_emits_open_details_for_its_field(cx: &mut TestAppContext) {
    let (shell, root) = shell(cx, |fixture, root| {
        fixture.commit_ticket(root, PARENT, "Parent", &format!("slug: {PARENT_SLUG}\n"));
        fixture.create_ticket(root, OPEN_DEP, "Open dependency", "open");
        fixture.commit_ticket(
            root,
            CHILD,
            "Child",
            &format!("project: p\nteam: t\nparent: {PARENT}\ndeps: [{OPEN_DEP}]\n"),
        );
        fixture.commit_file(
            root,
            "docs/strings.md",
            document_source(
                DOCUMENT,
                "Strings",
                "status: draft\nauthor: Vince Hodges\ndate: 2026-10-05\n",
            )
            .as_bytes(),
        );
    });
    let seen = Rc::new(RefCell::new(Vec::new()));
    let listen = |pane: &Entity<ItemPane>, cx: &mut TestAppContext| {
        let seen = seen.clone();
        cx.update(|cx| {
            cx.subscribe(pane, move |_, event: &OpenDetails, _| {
                seen.borrow_mut().push(event.0)
            })
        })
    };

    open(&shell, ticket(&root, CHILD), cx);
    let _ticket = listen(&pane(&shell, cx), cx);
    let fields = [
        ChipField::Type,
        ChipField::Status,
        ChipField::Project,
        ChipField::Team,
        ChipField::Parent,
        ChipField::WaitingOn,
        ChipField::All,
    ];
    for field in fields {
        shell.click(field.id(), cx);
        shell.keys("escape", cx);
    }
    assert_eq!(*seen.borrow(), fields);

    seen.borrow_mut().clear();
    shell.keys("secondary-3", cx);
    let mut presses = 0;
    while !focused(&shell, ChipField::Type.id(), cx) {
        presses += 1;
        assert!(presses < 10, "Tab never reached the first chip");
        shell.keys("tab", cx);
    }
    shell.press("enter", cx);
    assert_eq!(*seen.borrow(), [ChipField::Type]);

    seen.borrow_mut().clear();
    open(&shell, document(&root, DOCUMENT), cx);
    let _document = listen(&pane(&shell, cx), cx);
    let fields = [
        ChipField::Status,
        ChipField::Author,
        ChipField::Date,
        ChipField::Updated,
        ChipField::All,
    ];
    for field in fields {
        shell.click(field.id(), cx);
        shell.keys("escape", cx);
    }
    assert_eq!(*seen.borrow(), fields);
}

/// The pill's words for every state, and the viewing state each item
/// reads as: the shared copy, a private copy, a stored draft, a closed
/// ticket, and a context that needs recovery. The pill is never
/// `item-state`.
#[gpui_kit::test]
fn the_pill_reads_each_viewing_state(cx: &mut TestAppContext) {
    for (state, words) in [
        (PillState::ViewingShared, "Viewing the shared copy"),
        (PillState::ViewingPrivate, "Viewing your private copy"),
        (
            PillState::ViewingDraftKept,
            "Viewing · unsaved changes kept",
        ),
        (PillState::Preparing, "Getting a private copy ready…"),
        (PillState::EditingUnsaved, "Editing · unsaved changes"),
        (PillState::Saving, "Saving…"),
        (PillState::Review, "Reviewing changes"),
        (
            PillState::EditingSaved { not_shared: false },
            "Editing · saved on this computer",
        ),
        (
            PillState::EditingSaved { not_shared: true },
            "Editing · saved on this computer · not shared yet",
        ),
        (PillState::Closed, "Closed"),
        (PillState::NeedsAttention, "Needs attention"),
    ] {
        assert_eq!(pill_words(state), words, "{state:?}");
    }

    let fixture = Fixture::new();
    let root = fixture.create_repository("a");
    fixture.commit_ticket(&root, CODED, "Shared", "");
    fixture.commit_ticket(&root, SAVED, "To be saved", "");
    fixture.commit_closed_ticket(&root, CLOSED, "Closed for good");
    fixture.commit_ticket(&root, UNCODED, "Drafted", "");
    fixture.refresh(&root);
    fixture.save_ticket(&root, SAVED, "Saved");
    store_draft(&fixture, &root, ItemDtoKind::Ticket, UNCODED, "Draft body");
    let shell = Shell::open(fixture, cx);

    for (id, state) in [
        (CODED, PillState::ViewingShared),
        (SAVED, PillState::ViewingPrivate),
        (CLOSED, PillState::Closed),
        (UNCODED, PillState::ViewingDraftKept),
    ] {
        open(&shell, ticket(&root, id), cx);
        assert_eq!(
            shell.label("item-pill", cx).as_deref(),
            Some(pill_words(state)),
            "{state:?}"
        );
        assert!(in_header(&shell, "item-pill", cx));
        assert!(!shell.present("item-state", cx), "{state:?}");
    }

    // Recovery comes first, and a stored draft adds its words: a closed
    // ticket with a stored draft whose context needs repair needs attention.
    let mut item = shown(&shell, &root, CLOSED);
    assert_eq!(viewing_state(&item, true), PillState::ClosedDraftKept);
    item.problems.push(ProblemDto {
        code: ProblemCode::ContextProblem,
        path: Some(format!(".manyhands/worktrees/{CLOSED}")),
        target_id: None,
        reason: None,
    });
    assert_eq!(
        viewing_state(&item, true),
        PillState::NeedsAttentionDraftKept
    );
    let shared = shown(&shell, &root, CODED);
    assert_eq!(viewing_state(&shared, true), PillState::ViewingDraftKept);
    assert_eq!(viewing_state(&shared, false), PillState::ViewingShared);

    open(&shell, ticket(&root, CLOSED), cx);
    show_read(&shell, item, cx);
    assert_eq!(
        shell.label("item-pill", cx).as_deref(),
        Some(pill_words(PillState::NeedsAttention))
    );
}

/// Shows `item` in the shown tab as its read gave it, as a library that
/// reports context problems on items would (ticket 01M5B163PQTE9C1T6NMHATR3KX).
fn show_read(shell: &Shell, item: ItemDto, cx: &mut TestAppContext) {
    pane(shell, cx).update(cx, |pane, cx| {
        let stamp = pane.model.reload();
        assert!(pane.model.apply_reads(
            stamp,
            ItemReads {
                item: ReadResult::Ok(item),
                comments: None,
                dependents: None,
                children: None,
                parent: None,
            },
        ));
        cx.notify();
    });
    shell.run(cx);
}

/// Whether the element `id` is a button that is not drawn disabled and
/// that Tab reaches: a disabled Kit button tracks no focus.
fn live_button(shell: &Shell, id: &'static str, cx: &mut TestAppContext) -> bool {
    let enabled = role(shell, id, cx) == Some(Role::Button)
        && shell.frame(cx, |window, _| {
            window
                .try_find(id)
                .is_some_and(|button| button.disabled() != Some(true))
        });
    enabled && shell.tab_reaches(id, 12, cx)
}

/// The header's lifecycle action of the item open in `target`: there, live
/// and with its label, in the header, with no later-release note; pressing
/// it changes no file (Task 6a opens its dialog). E-4: it was the disabled
/// later action.
fn assert_live(
    shell: &Shell,
    root: &Path,
    target: OpenTarget,
    label: &str,
    cx: &mut TestAppContext,
) {
    open(shell, target, cx);
    let before = RepositorySnapshot::take(root);
    assert_eq!(shell.label(LIFECYCLE_ACTION, cx).as_deref(), Some(label));
    assert!(in_header(shell, LIFECYCLE_ACTION, cx), "{label}");
    assert!(live_button(shell, LIFECYCLE_ACTION, cx), "{label}");
    assert!(!shell.present(("later-action", 0usize), cx));
    assert!(!shell.present(("later-note", 0usize), cx));
    let pill = shell.label("item-pill", cx);
    shell.click(LIFECYCLE_ACTION, cx);
    assert_eq!(shell.label("item-pill", cx), pill, "{label} did nothing");
    assert_eq!(RepositorySnapshot::take(root), before, "{label}");
}

/// An open ticket's header offers Close ticket…, live (A1, E-4).
#[gpui_kit::test]
fn close_ticket_is_live_on_a_ticket(cx: &mut TestAppContext) {
    let (shell, root) = shell(cx, |fixture, root| {
        fixture.commit_ticket(root, CODED, "Ticket", "");
    });
    assert_live(&shell, &root, ticket(&root, CODED), CLOSE_TICKET, cx);
}

/// A document's header offers Approve and merge…, live (A1, E-4).
#[gpui_kit::test]
fn approve_and_merge_is_live_on_a_document(cx: &mut TestAppContext) {
    let (shell, root) = shell(cx, |fixture, root| {
        fixture.create_document(root, DOCUMENT, "docs/first.md", "First");
    });
    assert_live(
        &shell,
        &root,
        document(&root, DOCUMENT),
        APPROVE_AND_MERGE,
        cx,
    );
}

/// A document read from the primary branch, with no working copy of its
/// own, has nothing to merge: its header offers no Approve and merge….
#[gpui_kit::test]
fn a_document_on_main_offers_no_approve_and_merge(cx: &mut TestAppContext) {
    let (shell, root) = shell(cx, |fixture, root| {
        let source = format!(
            "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: {DOCUMENT}\ntitle: On main\n---\nBody.\n"
        );
        fixture.commit_file(root, "docs/main.md", source.as_bytes());
    });
    open(&shell, document(&root, DOCUMENT), cx);
    assert_eq!(shell.label("item-title", cx).as_deref(), Some("On main"));
    assert!(!shell.present(LIFECYCLE_ACTION, cx));
}

/// A ticket the lifecycle closed (its closure says `closed`) offers no
/// Close ticket…, while an open one beside it does (A1).
#[gpui_kit::test]
fn a_closed_ticket_offers_no_close(cx: &mut TestAppContext) {
    let (shell, root) = shell(cx, |fixture, root| {
        fixture.commit_closed_ticket(root, CLOSED, "Closed for good");
        fixture.commit_ticket(root, CODED, "Still open", "");
    });
    open(&shell, ticket(&root, CLOSED), cx);
    assert_eq!(
        shell.label("item-title", cx).as_deref(),
        Some("Closed for good")
    );
    assert!(!shell.present(LIFECYCLE_ACTION, cx));
    assert!(!shell.present(("later-action", 0usize), cx));

    open(&shell, ticket(&root, CODED), cx);
    assert_eq!(
        shell.label(LIFECYCLE_ACTION, cx).as_deref(),
        Some(CLOSE_TICKET)
    );
}

/// Holds the registry's cache lease, as a refresh writing it would: every
/// read answers `busy` while it is held.
fn hold_cache_write(shell: &Shell, root: &Path) -> LeaseHolderForTesting {
    RepositoryService::hold_lease_for_testing(root, shell.fixture.data_dir(), LeaseKind::CacheWrite)
        .unwrap()
}

/// Lets a load's busy retries run out.
fn past_the_retries(shell: &Shell, cx: &mut TestAppContext) {
    for _ in 0..6 {
        cx.executor().advance_clock(Duration::from_secs(1));
        shell.run(cx);
    }
}

/// D1's status lines are banners in the header, with D1's IDs and
/// actions: a first load that stays busy with Retry; a reload that kept
/// what was shown with its own Retry; a context that needs recovery,
/// which claims no copy; and an item not found with Refresh.
#[gpui_kit::test]
fn the_status_lines_are_banners_with_their_actions(cx: &mut TestAppContext) {
    // The design's Banners table, row by row, with its tone. The slot shows
    // the most severe first, and the table's order within a tone, whatever
    // order the banners were raised in.
    let table = [
        (Banner::Status { amber: false }, Tone::Info),
        (Banner::Status { amber: true }, Tone::Amber),
        (Banner::Recovery, Tone::Red),
        (Banner::StoredDraft, Tone::Amber),
        (Banner::KeptAfterDone, Tone::Amber),
        (Banner::DraftDiscarded, Tone::Info),
        (Banner::RecoveryOff, Tone::Amber),
        (Banner::CheckpointFailed, Tone::Red),
        (Banner::DiscoveryPending, Tone::Amber),
        (Banner::Changed, Tone::Amber),
        (Banner::ReviewBeforeSaving, Tone::Amber),
        (Banner::Refused, Tone::Red),
        (Banner::NeedsFixing, Tone::Amber),
        (Banner::Unmanaged, Tone::Amber),
        (Banner::Link, Tone::Info),
    ];
    for (banner, tone) in table {
        assert_eq!(banner.tone(), tone, "{banner:?}");
    }
    assert!(
        table.windows(2).all(|rows| rows[0].0 < rows[1].0),
        "the rows are ordered as the table lists them"
    );
    let order = |banners: &[Banner]| -> Vec<Banner> {
        let banners = banners.iter().map(|banner| (*banner, ())).collect();
        most_severe_first(banners)
            .into_iter()
            .map(|(banner, ())| banner)
            .collect()
    };
    assert_eq!(
        order(&[
            Banner::Status { amber: false },
            Banner::NeedsFixing,
            Banner::Status { amber: true },
            Banner::Recovery,
        ]),
        [
            Banner::Recovery,
            Banner::Status { amber: true },
            Banner::NeedsFixing,
            Banner::Status { amber: false },
        ]
    );
    assert_eq!(
        order(&[Banner::Refused, Banner::CheckpointFailed, Banner::Recovery]),
        [Banner::Recovery, Banner::CheckpointFailed, Banner::Refused]
    );
    assert_eq!(
        order(&[
            Banner::Link,
            Banner::Unmanaged,
            Banner::NeedsFixing,
            Banner::KeptAfterDone,
            Banner::StoredDraft,
            Banner::DraftDiscarded,
        ]),
        [
            Banner::StoredDraft,
            Banner::KeptAfterDone,
            Banner::NeedsFixing,
            Banner::Unmanaged,
            Banner::DraftDiscarded,
            Banner::Link,
        ]
    );

    let (shell, root) = shell(cx, |fixture, root| {
        fixture.commit_ticket(root, CODED, "One", "");
        fixture.commit_ticket(root, UNCODED, "Going", "");
    });

    // A first load that stays busy: Busy, with Retry, which loads it.
    let lease = hold_cache_write(&shell, &root);
    open(&shell, ticket(&root, CODED), cx);
    past_the_retries(&shell, cx);
    assert_eq!(shell.label("item-state", cx).as_deref(), Some(LABEL_BUSY));
    assert!(in_header(&shell, "item-state", cx));
    assert!(in_header(&shell, "item-retry", cx));
    assert!(in_header(&shell, ("item-banner", 0usize), cx));
    drop(lease);
    shell.click("item-retry-button", cx);
    assert_eq!(shell.label("item-title", cx).as_deref(), Some("One"));
    assert!(!shell.present("item-retry", cx));
    assert!(
        !shell.present(("item-banner", 0usize), cx),
        "no banner applies"
    );

    // A reload that stays busy keeps the item and says so, with Retry.
    let lease = hold_cache_write(&shell, &root);
    pane(&shell, cx).update(cx, |pane, cx| {
        pane.reload(cx);
    });
    past_the_retries(&shell, cx);
    assert_eq!(
        shell.label("item-not-refreshed", cx).as_deref(),
        Some(NOT_REFRESHED)
    );
    assert!(in_header(&shell, "item-not-refreshed", cx));
    assert!(in_header(&shell, "item-not-refreshed-retry", cx));
    drop(lease);
    shell.click("item-not-refreshed-retry-button", cx);
    assert!(!shell.present("item-not-refreshed", cx));

    // A context that needs recovery says so, and claims no copy.
    let mut item = shown(&shell, &root, CODED);
    item.problems.push(ProblemDto {
        code: ProblemCode::ContextProblem,
        path: Some(format!(".manyhands/worktrees/{CODED}")),
        target_id: None,
        reason: None,
    });
    show_read(&shell, item, cx);
    assert_eq!(shell.label("item-recovery", cx).as_deref(), Some(RECOVERY));
    assert!(in_header(&shell, "item-recovery", cx));
    assert_eq!(
        shell.label(("recovery-problem", 0usize), cx).as_deref(),
        Some(ProblemCode::ContextProblem.as_str())
    );
    assert!(!shell.present("provenance", cx));

    // An item not found, with Refresh.
    shell.fixture.commit_removal(&root, &ticket_path(UNCODED));
    shell.fixture.refresh(&root);
    open(&shell, ticket(&root, UNCODED), cx);
    assert_eq!(
        shell.label("item-failure", cx).as_deref(),
        Some(ResultCode::ItemNotFound.message())
    );
    assert_eq!(
        shell.label("item-failure-code", cx).as_deref(),
        Some(ResultCode::ItemNotFound.as_str())
    );
    for id in ["item-failure", "item-failure-code", "item-refresh"] {
        assert!(in_header(&shell, id, cx), "{id}");
    }
    assert!(!shell.present("item-title", cx));
}

/// A nonconforming file read by its path "Needs fixing": the banner names
/// its problem with D1's reason and guidance, and offers Repair…, which is
/// enabled: pressed, it opens the repair view and writes nothing. Its path
/// and source are still shown, it has no chips, and the header's primary
/// action is its kind's.
#[gpui_kit::test]
fn a_nonconforming_item_shows_needs_fixing_with_repair_offered(cx: &mut TestAppContext) {
    let (shell, root) = shell(cx, |fixture, root| {
        fixture.commit_nonconforming_ticket(root, BROKEN);
        fixture.commit_nonconforming_document(root, MARKER);
    });
    let service = shell.fixture.service();
    let repo = service.resolve_repository(&root).unwrap();
    let list = service
        .list_tickets(&repo, &TicketFilter::default())
        .unwrap();
    let entry = list.items.iter().find(|item| item.id.is_none()).unwrap();
    open(&shell, OpenTarget::for_item(&key(&root), entry), cx);
    let before = RepositorySnapshot::take(&root);

    assert_eq!(
        shell.label("item-needs-fixing", cx).as_deref(),
        Some(NEEDS_FIXING)
    );
    assert!(in_header(&shell, "item-needs-fixing", cx));
    assert_eq!(
        shell.rows("item-problem", cx),
        [ProblemCode::MalformedFrontMatter.as_str()]
    );
    assert_eq!(
        shell.rows("item-problem-guidance", cx),
        [ProblemCode::MalformedFrontMatter.guidance()]
    );
    assert!(in_header(&shell, ("item-problem", 0usize), cx));
    assert_eq!(shell.label("item-repair", cx).as_deref(), Some(REPAIR));
    assert!(inside(&shell, "item-repair", "item-banners", cx));
    assert_eq!(
        shell.label(LIFECYCLE_ACTION, cx).as_deref(),
        Some(CLOSE_TICKET),
        "Repair is not the header's action"
    );

    assert_eq!(shell.label("item-path", cx), Some(entry.path.clone()));
    assert!(shell.present("item-nonconforming", cx));
    assert!(shell.present("item-read", cx));
    assert!(!shell.present(ChipField::All.id(), cx));

    // Enabled: pressed, it opens the repair view, and writes nothing.
    shell.click("item-repair-button", cx);
    assert!(shell.present("repair-source", cx));
    assert_eq!(
        shell.rows("item-problem", cx),
        [ProblemCode::MalformedFrontMatter.as_str()]
    );
    assert_eq!(RepositorySnapshot::take(&root), before);

    open(&shell, inspect(&root, MARKER), cx);
    assert!(shell.present("item-needs-fixing", cx));
    assert_eq!(
        shell.label(LIFECYCLE_ACTION, cx).as_deref(),
        Some(APPROVE_AND_MERGE)
    );
}

/// A conforming item read by its path, as the details sheet's Inspect link
/// will open one (R-64), needs no fixing: no "Needs fixing" banner and no
/// Repair. Only a nonconforming file, which has no ID, shows them.
#[gpui_kit::test]
fn an_inspect_tab_of_a_conforming_item_needs_no_fixing(cx: &mut TestAppContext) {
    let (shell, root) = shell(cx, |fixture, root| {
        fixture.commit_ticket(root, CODED, "Readable", "");
    });
    open(&shell, inspect(&root, &ticket_path(CODED)), cx);
    assert_eq!(shell.label("item-title", cx).as_deref(), Some("Readable"));
    assert!(shell.present("item-source", cx), "the file is read");
    assert!(!shell.present("item-needs-fixing", cx));
    assert!(
        !shell.present(("item-banner", 0usize), cx),
        "no banner applies"
    );
    assert_eq!(
        shell.label(LIFECYCLE_ACTION, cx).as_deref(),
        Some(CLOSE_TICKET),
        "the header's action, with no Repair"
    );
}

/// Tab runs from the tab strip into the header, through Edit, Share,
/// Close ticket… and the chips in order, then into the page. Shift-Tab
/// runs back.
#[gpui_kit::test]
fn tab_order_runs_strip_header_chips_page(cx: &mut TestAppContext) {
    let (shell, root) = shell(cx, |fixture, root| {
        fixture.commit_ticket(root, UNCODED, "Walked", "project: p\nteam: t\n");
    });
    open(&shell, ticket(&root, UNCODED), cx);
    shell.keys("secondary-3", cx);
    assert!(focused(&shell, ("tab", 0usize), cx), "the strip has focus");

    let chips = [
        ChipField::Type,
        ChipField::Status,
        ChipField::Project,
        ChipField::Team,
        ChipField::All,
    ];
    let mut presses = 0;
    while !focused(&shell, "item-comments", cx) {
        presses += 1;
        assert!(presses < 4, "Tab never left the strip for the header");
        assert!(
            on_the_strip(&shell, cx),
            "Tab stays in the strip until the header"
        );
        shell.keys("tab", cx);
    }
    shell.keys("tab", cx);
    assert!(focused(&shell, "item-edit", cx), "Edit after Comments");
    shell.keys("tab", cx);
    assert!(focused(&shell, "item-share", cx), "Share after Edit");
    shell.keys("tab", cx);
    assert!(
        focused(&shell, LIFECYCLE_ACTION, cx),
        "Close ticket… after Share"
    );
    shell.keys("tab", cx);
    assert!(
        focused(&shell, chips[0].id(), cx),
        "the chips after Close ticket…"
    );
    for pair in chips.windows(2) {
        shell.keys("tab", cx);
        assert!(
            focused(&shell, pair[1].id(), cx),
            "{:?} after {:?}",
            pair[1],
            pair[0]
        );
    }
    shell.keys("tab", cx);
    assert!(focused(&shell, "item-page", cx), "the page holds focus");

    shell.keys("shift-tab", cx);
    assert!(focused(&shell, ChipField::All.id(), cx));
    for _ in 1..chips.len() {
        shell.keys("shift-tab", cx);
    }
    assert!(focused(&shell, chips[0].id(), cx));
    shell.keys("shift-tab", cx);
    assert!(
        focused(&shell, LIFECYCLE_ACTION, cx),
        "Close ticket… before the chips"
    );
    shell.keys("shift-tab", cx);
    assert!(
        focused(&shell, "item-share", cx),
        "Share before Close ticket…"
    );
    shell.keys("shift-tab", cx);
    assert!(focused(&shell, "item-edit", cx), "Edit before Share");
    shell.keys("shift-tab", cx);
    assert!(focused(&shell, "item-comments", cx), "Comments before Edit");
    shell.keys("shift-tab", cx);
    assert!(on_the_strip(&shell, cx), "back in the strip");
}

/// Whether the focus is on the strip's only tab or its close button.
fn on_the_strip(shell: &Shell, cx: &mut TestAppContext) -> bool {
    focused(shell, ("tab", 0usize), cx) || focused(shell, ("tab-close", 0usize), cx)
}

/// A kept or stored draft is never hidden by the pill: a closed ticket and
/// one whose context needs recovery add "unsaved changes kept" to their
/// words.
#[gpui_kit::test]
fn the_pill_adds_a_kept_draft_to_closed_and_needs_attention(cx: &mut TestAppContext) {
    for (state, words) in [
        (PillState::ClosedDraftKept, "Closed · unsaved changes kept"),
        (
            PillState::NeedsAttentionDraftKept,
            "Needs attention · unsaved changes kept",
        ),
    ] {
        assert_eq!(pill_words(state), words, "{state:?}");
    }

    let fixture = Fixture::new();
    let root = fixture.create_repository("a");
    fixture.commit_closed_ticket(&root, CLOSED, "Closed for good");
    fixture.refresh(&root);
    store_draft(&fixture, &root, ItemDtoKind::Ticket, CLOSED, "Draft body");
    let shell = Shell::open(fixture, cx);

    open(&shell, ticket(&root, CLOSED), cx);
    assert_eq!(
        shell.label("item-pill", cx).as_deref(),
        Some("Closed · unsaved changes kept")
    );

    let mut item = shown(&shell, &root, CLOSED);
    item.problems.push(ProblemDto {
        code: ProblemCode::ContextProblem,
        path: Some(format!(".manyhands/worktrees/{CLOSED}")),
        target_id: None,
        reason: None,
    });
    show_read(&shell, item, cx);
    assert_eq!(
        shell.label("item-pill", cx).as_deref(),
        Some("Needs attention · unsaved changes kept")
    );
}

/// Wave 06 Cycle 06, Part E (R-12, R-34): a ticket whose closure is on its
/// branch and not yet on the primary reads Closing in its pill, its facts'
/// lifecycle and its closure sentence, which follows the repository's mode
/// (the workspace tells the tab, as it does the primary's name) and, in a
/// pull-request repository, whether the closure is shared yet. A closing
/// ticket still offers Edit, and keeps a kept draft in its words. Each row's
/// failures are collected.
#[gpui_kit::test]
fn the_closing_ticket_s_pill_and_facts(cx: &mut TestAppContext) {
    use manyhands::repository::{ClosureDto, ClosurePublication, ClosureState};

    fn said(failures: &mut Vec<String>, name: &str, what: &str, got: Option<String>, wanted: &str) {
        if got.as_deref() != Some(wanted) {
            failures.push(format!("{name}: {what} reads {got:?}, not {wanted:?}"));
        }
    }

    let (shell, root) = shell(cx, |fixture, root| {
        fixture.commit_ticket(root, CODED, "Closing soon", "");
    });
    open(&shell, ticket(&root, CODED), cx);
    let (by, at) = ("Ada <ada@example.invalid>", "2026-11-29T10:00:00Z");
    let recorded = format!("Closing: recorded by {by} on {at}");
    let mut failures = Vec::new();
    for (name, pull_request, publication, sentence) in [
        (
            "pull request, shared",
            true,
            Some(ClosurePublication::Published),
            format!("{recorded}, waiting for its pull request to merge into main."),
        ),
        (
            "pull request, not read here",
            true,
            None,
            format!("{recorded}, waiting for its pull request to merge into main."),
        ),
        (
            "pull request, not shared yet",
            true,
            Some(ClosurePublication::Pending),
            format!("{recorded}, not shared yet."),
        ),
        (
            "direct",
            false,
            None,
            format!("{recorded}, not yet merged into main."),
        ),
    ] {
        shell.set_mode(pull_request, cx);
        let mut item = shown(&shell, &root, CODED);
        item.closure = Some(ClosureDto {
            state: ClosureState::Closing,
            closed_at: Some(at.to_owned()),
            closed_by: Some(by.to_owned()),
            merged_at: None,
            publication,
        });
        show_read(&shell, item.clone(), cx);
        said(
            &mut failures,
            name,
            "the pill",
            shell.label("item-pill", cx),
            "Closing",
        );
        said(
            &mut failures,
            name,
            "the pill with a draft kept",
            Some(pill_words(viewing_state(&item, true)).to_owned()),
            "Closing · unsaved changes kept",
        );
        if !shell.present("item-edit", cx) {
            failures.push(format!("{name}: Edit is not offered"));
        }
        shell.click(ChipField::All.id(), cx);
        said(
            &mut failures,
            name,
            "the lifecycle",
            shell.label("item-lifecycle", cx),
            "Closing",
        );
        said(
            &mut failures,
            name,
            "the closure",
            shell.label("sheet-closure", cx),
            &sentence,
        );
        shell.keys("escape", cx);
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// Part E item 3, R-13, R-34: in a pull-request repository a ticket's header
/// offers Close ticket… while it is open, Withdraw closure… while it is
/// closing (and no Close ticket…), and nothing once closed; in a direct
/// repository a closing ticket keeps Close ticket…, which finishes it, and
/// has no Withdraw. Edit is offered for a closing ticket in both. Read as the
/// action's words (`lifecycle_action`) and in the open tab's header, with
/// the mode the workspace tells it.
#[gpui_kit::test]
fn a_closing_ticket_offers_withdraw_by_mode(cx: &mut TestAppContext) {
    use manyhands::repository::{ClosureDto, ClosurePublication, ClosureState};

    use super::header::lifecycle_action;

    let (shell, root) = shell(cx, |fixture, root| {
        fixture.commit_ticket(root, CODED, "Closing soon", "");
    });
    open(&shell, ticket(&root, CODED), cx);
    let closure = |state: Option<ClosureState>| {
        state.map(|state| ClosureDto {
            state,
            closed_at: Some("2026-11-29T10:00:00Z".to_owned()),
            closed_by: Some("Ada <ada@example.invalid>".to_owned()),
            merged_at: None,
            publication: Some(ClosurePublication::Published),
        })
    };
    let (open_, closing, closed) = (
        None,
        Some(ClosureState::Closing),
        Some(ClosureState::Closed),
    );
    let mut failures = Vec::new();
    for (name, pull_request, state, want) in [
        (
            "a pull-request ticket, open",
            true,
            open_,
            Some(CLOSE_TICKET),
        ),
        (
            "a pull-request ticket, closing",
            true,
            closing,
            Some(WITHDRAW_CLOSURE),
        ),
        ("a pull-request ticket, closed", true, closed, None),
        ("a direct ticket, open", false, open_, Some(CLOSE_TICKET)),
        (
            "a direct ticket, closing",
            false,
            closing,
            Some(CLOSE_TICKET),
        ),
        ("a direct ticket, closed", false, closed, None),
    ] {
        let mut item = shown(&shell, &root, CODED);
        item.closure = closure(state);
        let found = lifecycle_action(Some(ItemDtoKind::Ticket), Some(&item), pull_request);
        if found != want {
            failures.push(format!("{name}: the words are {found:?}, not {want:?}"));
        }
        // The tab's header, over the mode the list gave it.
        shell.set_mode(pull_request, cx);
        show_read(&shell, item, cx);
        let found = shell.label(LIFECYCLE_ACTION, cx);
        if found.as_deref() != want {
            failures.push(format!("{name}: the header reads {found:?}, not {want:?}"));
        }
        // Edit is offered for an open or a closing ticket, in both.
        if state != closed && !shell.present("item-edit", cx) {
            failures.push(format!("{name}: Edit is not offered"));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// Part F item 8, R-19: in a pull-request repository a document's header
/// action reads Approve…, since nothing is merged; in a direct one it reads
/// Approve and merge…. A ticket's is Close ticket… in both.
#[gpui_kit::test]
fn approve_reads_approve_in_a_pull_request_repository(cx: &mut TestAppContext) {
    use super::header::lifecycle_action;

    let mut failures = Vec::new();
    for (name, kind, pull_request, want) in [
        (
            "a direct document",
            ItemDtoKind::Document,
            false,
            APPROVE_AND_MERGE,
        ),
        (
            "a pull-request document",
            ItemDtoKind::Document,
            true,
            APPROVE,
        ),
        ("a direct ticket", ItemDtoKind::Ticket, false, CLOSE_TICKET),
        (
            "a pull-request ticket",
            ItemDtoKind::Ticket,
            true,
            CLOSE_TICKET,
        ),
    ] {
        let found = lifecycle_action(Some(kind), None, pull_request);
        if found != Some(want) {
            failures.push(format!("{name}: found {found:?}, expected {want:?}"));
        }
    }
    // In the header the pull-request tab's mode decides, as the workspace's
    // list gave it.
    let (shell, root) = shell(cx, |fixture, root| {
        fixture.create_document(root, DOCUMENT, "docs/first.md", "First");
    });
    open(&shell, document(&root, DOCUMENT), cx);
    for (name, pull_request, want) in [
        ("the header of a direct document", false, APPROVE_AND_MERGE),
        ("the header of a pull-request document", true, APPROVE),
    ] {
        shell.set_mode(pull_request, cx);
        let found = shell.label(LIFECYCLE_ACTION, cx);
        if found.as_deref() != Some(want) {
            failures.push(format!("{name}: found {found:?}, expected {want:?}"));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// Part G, R-20, A8: the header's Pull request control, after Share, is
/// offered when the item's read gives a link and not otherwise, for an open
/// or a closing ticket and for a document; its menu is the link actions
/// (`LinkActions`): with an address, Open pull request page and Copy link,
/// without one the sentence and Copy branch name. Open reaches the browser
/// and Copy the clipboard.
#[gpui_kit::test]
fn the_header_offers_the_item_s_link(cx: &mut TestAppContext) {
    use manyhands::repository::{ClosureDto, ClosurePublication, ClosureState, PullRequestDto};

    use super::header::PULL_REQUEST_CONTROL;
    use crate::desktop::{
        model::link_actions::{COPY_BRANCH_NAME, COPY_LINK, OPEN_PULL_REQUEST_PAGE, open_by_hand},
        view::repositories::tests::support::{choose, labels},
    };

    let (shell, root) = shell(cx, |fixture, root| {
        fixture.commit_ticket(root, CODED, "Linked", "");
        fixture.create_document(root, DOCUMENT, "docs/first.md", "First");
    });
    let copied = |cx: &mut TestAppContext| cx.read_from_clipboard().and_then(|item| item.text());
    let mut failures = Vec::new();
    // `address`: None for no link, Some(true) for a link with an address,
    // Some(false) for one without. Each address is its own, so a page opened
    // by an earlier row cannot stand for this one's.
    for (n, (name, document_, state, address)) in [
        ("an open ticket with an address", false, None, Some(true)),
        (
            "a closing ticket with an address",
            false,
            Some(ClosureState::Closing),
            Some(true),
        ),
        ("an open ticket with no link", false, None, None),
        ("a document with no address", true, None, Some(false)),
        ("a document with no link", true, None, None),
    ]
    .into_iter()
    .enumerate()
    {
        let page = format!("https://forge.example.invalid/acme/app/pull/{n}");
        let link = address.map(|address| PullRequestDto {
            source: format!("manyhands/ticket/{n}"),
            target: "main".to_owned(),
            forge: None,
            url: address.then(|| page.clone()),
        });
        let wanted = link.as_ref().map(|link| match &link.url {
            Some(_) => vec![OPEN_PULL_REQUEST_PAGE.to_owned(), COPY_LINK.to_owned()],
            None => vec![
                open_by_hand(&link.source, &link.target),
                COPY_BRANCH_NAME.to_owned(),
            ],
        });
        let target = if document_ {
            document(&root, DOCUMENT)
        } else {
            ticket(&root, CODED)
        };
        open(&shell, target, cx);
        let mut item = shown(&shell, &root, if document_ { DOCUMENT } else { CODED });
        item.closure = state.map(|state| ClosureDto {
            state,
            closed_at: Some("2026-11-29T10:00:00Z".to_owned()),
            closed_by: Some("Ada <ada@example.invalid>".to_owned()),
            merged_at: None,
            publication: Some(ClosurePublication::Published),
        });
        item.pull_request = link.clone();
        show_read(&shell, item, cx);
        let offered = shell.present(PULL_REQUEST_CONTROL, cx);
        if offered != wanted.is_some() {
            failures.push(format!("{name}: the control is offered: {offered}"));
            continue;
        }
        let (Some(wanted), Some(link)) = (wanted, link) else {
            continue;
        };
        if !in_header(&shell, PULL_REQUEST_CONTROL, cx) {
            failures.push(format!("{name}: the control is not in the header"));
        }
        shell.click(PULL_REQUEST_CONTROL, cx);
        let found = labels(&shell, cx);
        if found != wanted {
            failures.push(format!("{name}: the menu reads {found:?}, not {wanted:?}"));
        }
        // Copy link, or Copy branch name when there is no address.
        let (copy, text) = match &link.url {
            Some(url) => (COPY_LINK, url.clone()),
            None => (COPY_BRANCH_NAME, link.source.clone()),
        };
        choose(&shell, copy, cx);
        if copied(cx).as_deref() != Some(text.as_str()) {
            failures.push(format!("{name}: {copy} copied {:?}", copied(cx)));
        }
        if let Some(url) = &link.url {
            shell.click(PULL_REQUEST_CONTROL, cx);
            choose(&shell, OPEN_PULL_REQUEST_PAGE, cx);
            if cx.opened_url().as_deref() != Some(url.as_str()) {
                failures.push(format!("{name}: Open opened {:?}", cx.opened_url()));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// Part H, R-21, A9: when a closed ticket's `closure.merged_at` or a
/// document's `merged_at` is set, the facts say when it reached the primary
/// branch (a ticket's closure sentence gains "; reached main on <time>.", a
/// document's facts gain "Reached main: <time>") and the details give a
/// "Merged at" row, a ticket's beside "Closed at". The times are the
/// library's, as `closed_at`'s are. Unset, nothing is said, and a closed
/// ticket's sentence is as it was. Read as the facts' labels in the item's
/// details sheet and the details row of a file read by its path.
#[gpui_kit::test]
fn merged_at_is_shown_where_known(cx: &mut TestAppContext) {
    use manyhands::repository::{ClosureDto, ClosureState};

    const SHEET: &str = "sheet-closure";
    const REACHED: &str = "item-reached";
    const MERGED_AT: &str = "item-merged-at";

    let (shell, root) = shell(cx, |fixture, root| {
        fixture.commit_ticket(root, CODED, "Merged", "");
        fixture.create_document(root, DOCUMENT, "docs/first.md", "First");
    });
    let (by, closed, merged) = (
        "Ada <ada@example.invalid>",
        "2026-11-29T10:00:00Z",
        "2026-11-30T09:15:00Z",
    );
    let mut failures = Vec::new();
    fn said(
        failures: &mut Vec<String>,
        name: &str,
        what: &str,
        got: Option<String>,
        wanted: Option<String>,
    ) {
        if got != wanted {
            failures.push(format!("{name}: {what} reads {got:?}, not {wanted:?}"));
        }
    }
    for (name, document_, merged_at) in [
        (
            "a closed ticket that reached the primary",
            false,
            Some(merged),
        ),
        ("a closed ticket with no arrival", false, None),
        ("a document that reached the primary", true, Some(merged)),
        ("a document with no record", true, None),
    ] {
        let id = if document_ { DOCUMENT } else { CODED };
        let read = |shell: &Shell| {
            let mut item = shown(shell, &root, id);
            if document_ {
                item.merged_at = merged_at.map(str::to_owned);
            } else {
                item.closure = Some(ClosureDto {
                    state: ClosureState::Closed,
                    closed_at: Some(closed.to_owned()),
                    closed_by: Some(by.to_owned()),
                    merged_at: merged_at.map(str::to_owned),
                    publication: None,
                });
            }
            item
        };
        // The facts, in the item's details sheet.
        open(
            &shell,
            if document_ {
                document(&root, id)
            } else {
                ticket(&root, id)
            },
            cx,
        );
        show_read(&shell, read(&shell), cx);
        shell.click(ChipField::All.id(), cx);
        let (facts, wanted) = if document_ {
            (REACHED, merged_at.map(|at| format!("Reached main: {at}")))
        } else {
            let closed_by = format!("Closed by {by} on {closed}");
            (
                SHEET,
                Some(match merged_at {
                    Some(at) => format!("{closed_by}; reached main on {at}."),
                    None => closed_by,
                }),
            )
        };
        said(
            &mut failures,
            name,
            "the facts",
            shell.label(facts, cx),
            wanted,
        );
        // The clause is read with the part before it, in one element, so
        // the words read "on <closed_at>; reached main on <merged_at>." with
        // no space before the semicolon and no line starting with it.
        if let (false, Some(at)) = (document_, merged_at) {
            for id in ["item-closed-at", REACHED] {
                if !inside(&shell, id, "sheet-closure-end", cx) {
                    failures.push(format!("{name}: {id} is not in the sentence's last part"));
                }
            }
            said(
                &mut failures,
                name,
                "the last part's words",
                Some(format!(
                    "{}{}",
                    shell.label("item-closed-at", cx).unwrap_or_default(),
                    shell.label(REACHED, cx).unwrap_or_default()
                )),
                Some(format!("{closed}; reached main on {at}.")),
            );
        }
        if document_ && merged_at.is_none() && shell.present(REACHED, cx) {
            failures.push(format!("{name}: a Reached fact is drawn with no time"));
        }
        shell.keys("escape", cx);
        // The details of the same item, read by its path.
        let path = if document_ {
            "docs/first.md".to_owned()
        } else {
            ticket_path(CODED)
        };
        open(&shell, inspect(&root, &path), cx);
        show_read(&shell, read(&shell), cx);
        said(
            &mut failures,
            name,
            "the Merged at row",
            shell.label(MERGED_AT, cx),
            merged_at.map(str::to_owned),
        );
        if !document_ {
            said(
                &mut failures,
                name,
                "the Closed at row",
                shell.label("item-closed-at", cx),
                Some(closed.to_owned()),
            );
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// Part I item 3, R-23, R-24, R-36, LP6 (K143 to K148): a closed ticket
/// whose context is still active offers Clean up…, in either mode, once its
/// repository's rows have been read and the last read did not fail (a `Busy`
/// read keeps the last read's standing), no lifecycle row is listed for it,
/// with an operation ID or without, locked or not, and no retirement of it is
/// offered, queued or running. An open ticket keeps Close ticket…, a closing
/// one in a pull-request repository Withdraw closure…, and a document is
/// never offered Clean up from its header, its `merged_at` set or not: only
/// the poll's `merged` offers it.
#[gpui_kit::test]
fn the_header_offers_clean_up(cx: &mut TestAppContext) {
    use manyhands::repository::{
        ClosureDto, ClosurePublication, ClosureState, ItemContextKind, OperationAction,
        OperationDto, OperationFamily, OperationId, OperationListDto, OperationNextAction,
        OperationOwner,
    };

    use super::header::lifecycle_action;
    use crate::desktop::{
        model::{
            item::CLEAN_UP,
            polling::{Answer, AttemptTarget, Clock, Disposition, Policy, PollAttempt, TargetKind},
        },
        services::ReadFailure,
        view::settings::polling_support::{Rig, policy},
    };

    cx.executor().allow_parking();
    let fixture = Fixture::new();
    let root = fixture.create_repository("a");
    fixture.publish_over_ssh(&root);
    fixture.commit_ticket(&root, CODED, "Merged", "");
    fixture.create_document(&root, DOCUMENT, "docs/first.md", "First");
    fixture.refresh(&root);
    fixture.pause_polling(&root);
    let rig = Rig::over(fixture, vec![root.clone()], cx);
    let _ = rig.services.clone().with_polling();
    rig.policy(
        0,
        Policy {
            paused: true,
            ..policy()
        },
        cx,
    );
    let shell = &rig.shell;
    let repo = key(&root);

    /// What the rows of the repository say.
    #[derive(Clone, Copy)]
    enum Rows {
        /// Read, and listing nothing of the item.
        None,
        /// Never read.
        Unread,
        /// The last read failed.
        Failed,
        /// A good read, then a busy one.
        ThenBusy,
        /// A failed read, then a busy one.
        FailedThenBusy,
        /// A lifecycle row of the item in `step`, with an operation ID or not.
        Listed(&'static str, bool),
    }
    /// What the retirement of the item is.
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Retirement {
        None,
        Offered,
        Queued,
    }
    let set_rows = |rows: Rows, cx: &mut TestAppContext| {
        let list = |items| {
            ReadResult::Ok(OperationListDto {
                items,
                complete: true,
            })
        };
        let row = |step: &str, with_id: bool| OperationDto {
            owes_only_index_hand_off: false,
            operation_id: with_id.then(|| OperationId::new().to_string()),
            family: OperationFamily::Remote,
            owner: OperationOwner::Repository,
            action: OperationAction::Close,
            state: step.to_owned(),
            completed_step: None,
            next_action: Some(OperationNextAction::Resume),
            item_id: Some(CODED.to_owned()),
            key_id: None,
            worktree: None,
            updated_at: None,
            failure_code: None,
            failure_detail: None,
            attribution: Default::default(),
        };
        let failed = || {
            ReadResult::<OperationListDto>::Failed(ReadFailure {
                code: ResultCode::RepositoryNotRegistered,
                recovery: Vec::new(),
            })
        };
        shell.operations(cx).update(cx, |operations, _| {
            let locks = operations.locks_mut();
            match rows {
                Rows::None => locks.rows_read(&repo, &list(vec![])),
                Rows::Unread => locks.forget(&repo),
                Rows::Failed => locks.rows_read(&repo, &failed()),
                Rows::ThenBusy => {
                    locks.rows_read(&repo, &list(vec![]));
                    locks.rows_read(&repo, &ReadResult::Busy);
                }
                Rows::FailedThenBusy => {
                    locks.rows_read(&repo, &failed());
                    locks.rows_read(&repo, &ReadResult::Busy);
                }
                Rows::Listed(step, with_id) => {
                    locks.rows_read(&repo, &list(vec![row(step, with_id)]));
                }
            }
        });
    };
    // The poll's latest completed attempt, reporting the item closed, or
    // nothing.
    let report = |offered: bool, cx: &mut TestAppContext| {
        let now = rig.clock.now();
        let attempt = PollAttempt {
            root: repo.clone(),
            operation: OperationId::new(),
            answer: Answer::Completed,
            completed_at: Some(now.utc),
            next_eligible_at: Some(now.utc + time::Duration::seconds(300)),
            targets: offered
                .then(|| AttemptTarget {
                    item_id: Some(item_id(CODED)),
                    kind: Some(TargetKind::Ticket),
                    disposition: Disposition::Closed,
                    main: false,
                })
                .into_iter()
                .collect(),
            index_pending: false,
        };
        rig.services.scheduler().update(cx, |scheduler, cx| {
            scheduler.schedule_mut().after(&now, &attempt);
            cx.notify();
        });
    };
    let item_of = |state: Option<ClosureState>, context: ItemContextKind| {
        let mut item = shown(shell, &root, CODED);
        item.closure = state.map(|state| ClosureDto {
            state,
            closed_at: Some("2026-11-29T10:00:00Z".to_owned()),
            closed_by: Some("Ada <ada@example.invalid>".to_owned()),
            merged_at: Some("2026-11-29T11:00:00Z".to_owned()),
            publication: Some(ClosurePublication::Published),
        });
        item.context.kind = context;
        item
    };
    let (closed, closing) = (Some(ClosureState::Closed), Some(ClosureState::Closing));
    let (active, primary) = (ItemContextKind::Active, ItemContextKind::Primary);

    open(shell, ticket(&root, CODED), cx);
    let mut failures = Vec::new();
    let row = |name: &'static str,
               pull_request: bool,
               state: Option<ClosureState>,
               context: ItemContextKind,
               rows: Rows,
               retirement: Retirement,
               want: Option<&'static str>| {
        (name, pull_request, state, context, rows, retirement, want)
    };
    for (name, pull_request, state, context, rows, retirement, want) in [
        // K143: offered, in either mode.
        row(
            "K143 a closed ticket, an active context, no row, a pull-request repository",
            true,
            closed,
            active,
            Rows::None,
            Retirement::None,
            Some(CLEAN_UP),
        ),
        row(
            "K143 the same in a direct repository",
            false,
            closed,
            active,
            Rows::None,
            Retirement::None,
            Some(CLEAN_UP),
        ),
        // K144, K145: any lifecycle row listed for it, locked or not, with an
        // operation ID or without.
        row(
            "K144 a row with an operation ID, locking",
            true,
            closed,
            active,
            Rows::Listed("integrating", true),
            Retirement::None,
            None,
        ),
        row(
            "K144 a row with an operation ID, not locking",
            true,
            closed,
            active,
            Rows::Listed("confirmed", true),
            Retirement::None,
            None,
        ),
        row(
            "K145 a row with no operation ID, locking",
            true,
            closed,
            active,
            Rows::Listed("integrating", false),
            Retirement::None,
            None,
        ),
        row(
            "K145 a row with no operation ID, not locking",
            false,
            closed,
            active,
            Rows::Listed("context_synchronized", false),
            Retirement::None,
            None,
        ),
        // K146: rows never read, or the last read failed; a busy read keeps
        // the last read's standing.
        row(
            "K146 the rows never read",
            true,
            closed,
            active,
            Rows::Unread,
            Retirement::None,
            None,
        ),
        row(
            "K146 the last read failed",
            true,
            closed,
            active,
            Rows::Failed,
            Retirement::None,
            None,
        ),
        row(
            "K146 a busy read after a good one keeps it",
            true,
            closed,
            active,
            Rows::ThenBusy,
            Retirement::None,
            Some(CLEAN_UP),
        ),
        row(
            "K146 a busy read after a failed one keeps that",
            true,
            closed,
            active,
            Rows::FailedThenBusy,
            Retirement::None,
            None,
        ),
        // K147: a retirement of it offered, queued or running.
        row(
            "K147 a retirement offered",
            true,
            closed,
            active,
            Rows::None,
            Retirement::Offered,
            None,
        ),
        row(
            "K147 a retirement queued or running",
            false,
            closed,
            active,
            Rows::None,
            Retirement::Queued,
            None,
        ),
        // K148: an open ticket offers its close, a closing one its
        // withdrawal; a closed one with no active context has nothing to
        // clean up.
        row(
            "K148 an open ticket",
            true,
            None,
            active,
            Rows::None,
            Retirement::None,
            Some(CLOSE_TICKET),
        ),
        row(
            "K148 a closing ticket, a pull-request repository",
            true,
            closing,
            active,
            Rows::None,
            Retirement::None,
            Some(WITHDRAW_CLOSURE),
        ),
        row(
            "K148 a closed ticket with no active context",
            true,
            closed,
            primary,
            Rows::None,
            Retirement::None,
            None,
        ),
    ] {
        shell.set_mode(pull_request, cx);
        report(retirement == Retirement::Offered, cx);
        set_rows(rows, cx);
        let mark = (retirement == Retirement::Queued).then(|| {
            shell.operations(cx).update(cx, |operations, _| {
                operations.mark_retiring((repo.clone(), ItemDtoKind::Ticket, CODED.to_owned()))
            })
        });
        let item = item_of(state, context);
        let by_item = lifecycle_action(Some(ItemDtoKind::Ticket), Some(&item), pull_request);
        show_read(shell, item, cx);
        let found = shell.label(LIFECYCLE_ACTION, cx);
        if found.as_deref() != want {
            failures.push(format!("{name}: the header reads {found:?}, not {want:?}"));
        }
        // The item's own words never say Clean up…: it is the rows and the
        // retirement that offer it.
        if by_item == Some(CLEAN_UP) {
            failures.push(format!("{name}: the item alone offers Clean up…"));
        }
        if let Some(mark) = mark {
            shell.operations(cx).update(cx, |operations, _| {
                operations.unmark_retiring(mark);
            });
        }
    }

    // K148: a document is never offered Clean up from its header, merged or
    // not, its context active or not (R-23, R-36).
    set_rows(Rows::None, cx);
    report(false, cx);
    open(shell, document(&root, DOCUMENT), cx);
    for (name, pull_request, merged, want) in [
        (
            "K148 a document with merged_at set and an active context",
            true,
            true,
            APPROVE,
        ),
        (
            "K148 a document with merged_at set, a direct repository",
            false,
            true,
            APPROVE_AND_MERGE,
        ),
        ("K148 a document with no merged_at", true, false, APPROVE),
    ] {
        shell.set_mode(pull_request, cx);
        set_rows(Rows::None, cx);
        let mut item = shown(shell, &root, DOCUMENT);
        item.context.kind = active;
        item.merged_at = merged.then(|| "2026-11-29T11:00:00Z".to_owned());
        show_read(shell, item, cx);
        let found = shell.label(LIFECYCLE_ACTION, cx);
        if found.as_deref() != Some(want) {
            failures.push(format!("{name}: the header reads {found:?}, not {want:?}"));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}
