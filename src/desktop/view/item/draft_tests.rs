//! Drafts in an item's tab, over real repositories and a real store: the
//! banner for a stored draft, Restore and what it refuses, the restored
//! draft's section, its recovery and target states, and a refresh after
//! another actor saved the item.
//!
//! Draft types derive no `Debug`; tests read them through `match` and
//! compare text.

use std::path::{Path, PathBuf};

use gpui_kit::{Entity, TestAppContext};
use manyhands::{
    drafts::{DraftBase, DraftFields, DraftId, DraftTarget, Held, ItemKind},
    repository::ItemDtoKind,
};

use super::{ANOTHER_OPEN, DRAFT_KEPT, NO_LONGER_KEPT, NOT_YET_SAVED, RESTORE, SAVED_FOR_RECOVERY};
use crate::desktop::{
    model::{
        drafts::IDLE,
        edit::{
            Phase,
            fields::{Field, PRIORITY_NOT_VALID},
        },
        navigation::OpenTarget,
        tabs::TabKey,
    },
    services::{ReadKind, drafts::DraftRegistry},
    test_support::{
        drafts::{Actor, SOMEONE_ELSES_TITLE, held, second_actor, store_draft, stored_body},
        fixtures::{Fixture, item_id},
        snapshot::RepositorySnapshot,
    },
    view::{
        draft_comparison::{CHANGED, CURRENT, ITEM_NOW, YOUR_DRAFT},
        harness::{Shell, key},
        item::ChipField,
    },
};

const TICKET: &str = "01ARZ3NDEKTSV4RRFFQ69G5FK0";
const DOCUMENT: &str = "01ARZ3NDEKTSV4RRFFQ69G5FK1";

/// A repository `a` holding the ticket One, indexed.
fn with_ticket(fixture: &Fixture) -> PathBuf {
    let root = fixture.create_repository("a");
    fixture.commit_ticket(&root, TICKET, "One", "");
    fixture.refresh(&root);
    root
}

fn ticket(root: &Path) -> OpenTarget {
    OpenTarget::Item {
        repo: key(root),
        kind: ItemDtoKind::Ticket,
        id: item_id(TICKET),
    }
}

fn open(shell: &Shell, target: OpenTarget, cx: &mut TestAppContext) {
    shell
        .workspace
        .update(cx, |workspace, cx| workspace.open_item(target, cx));
    shell.run(cx);
}

fn registry(shell: &Shell, cx: &mut TestAppContext) -> Entity<DraftRegistry> {
    shell
        .workspace
        .read_with(cx, |workspace, _| workspace.services().drafts().clone())
}

/// The session attached to `target`'s tab.
fn attached(shell: &Shell, target: &OpenTarget, cx: &mut TestAppContext) -> Option<DraftId> {
    let tab = TabKey::for_target(target);
    registry(shell, cx).read_with(cx, |registry, _| registry.attached(&tab))
}

fn restore(shell: &Shell, cx: &mut TestAppContext) {
    shell.click("draft-restore-button", cx);
    shell.run(cx);
}

fn label(shell: &Shell, id: &'static str, cx: &mut TestAppContext) -> Option<String> {
    shell.label(id, cx)
}

/// A stored draft shows the banner with Restore; opening the tab restores
/// nothing, and the store still lists the draft unclaimed.
#[gpui_kit::test]
fn a_stored_draft_shows_the_banner_and_opening_the_tab_restores_nothing(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let root = with_ticket(&fixture);
    let id = store_draft(&fixture, &root, ItemDtoKind::Ticket, TICKET, "Draft body");
    let shell = Shell::open(fixture, cx);

    open(&shell, ticket(&root), cx);
    assert_eq!(
        label(&shell, "draft-banner", cx).as_deref(),
        Some(DRAFT_KEPT)
    );
    assert_eq!(label(&shell, "draft-restore", cx).as_deref(), Some(RESTORE));
    assert!(!shell.present("draft-section", cx));
    assert!(attached(&shell, &ticket(&root), cx).is_none());
    assert!(matches!(
        held(&shell.fixture.draft_store(), id),
        Some(Held::No)
    ));
}

/// A draft this process holds is not offered again.
#[gpui_kit::test]
fn a_claimed_draft_shows_no_banner(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let root = with_ticket(&fixture);
    let id = store_draft(&fixture, &root, ItemDtoKind::Ticket, TICKET, "Draft body");
    let _claim = fixture.draft_store().claim(id).ok().unwrap();
    let shell = Shell::open(fixture, cx);

    open(&shell, ticket(&root), cx);
    assert!(shell.present("item-title", cx), "the item is read");
    assert!(!shell.present("draft-banner", cx));
    assert!(!shell.present("draft-restore", cx));
}

/// Restore attaches the draft: its section shows its fields, that it is
/// saved for recovery and that the item is unchanged, with Continue
/// editing and Save (E-8). The repository's files and refs are as they
/// were.
#[gpui_kit::test]
fn restore_attaches_the_draft_and_writes_nothing_to_the_repository(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let root = with_ticket(&fixture);
    let id = store_draft(&fixture, &root, ItemDtoKind::Ticket, TICKET, "Draft body");
    let shell = Shell::open(fixture, cx);
    open(&shell, ticket(&root), cx);
    let before = RepositorySnapshot::take(&root);

    restore(&shell, cx);
    assert_eq!(attached(&shell, &ticket(&root), cx), Some(id));
    assert!(shell.present("draft-section", cx));
    assert_eq!(label(&shell, "draft-title", cx).as_deref(), Some("One"));
    assert_eq!(
        label(&shell, "draft-body", cx).as_deref(),
        Some("Draft body")
    );
    let fields = shell.rows("draft-field", cx);
    assert!(fields.contains(&"Status: open".to_owned()), "{fields:?}");
    let recovery = label(&shell, "draft-recovery", cx).unwrap();
    assert!(recovery.starts_with(SAVED_FOR_RECOVERY), "{recovery}");
    assert_eq!(label(&shell, "draft-target", cx).as_deref(), Some(CURRENT));
    assert!(!shell.present("draft-compare", cx), "nothing to compare");
    assert_eq!(
        label(&shell, "draft-continue", cx).as_deref(),
        Some("Continue editing")
    );
    assert_eq!(label(&shell, "draft-save", cx).as_deref(), Some("Save"));
    assert!(!shell.present("draft-banner", cx), "the draft is restored");

    // Neither is pressed: the text is as it was, the store still holds the
    // draft, claimed here, and nothing is written.
    assert_eq!(
        label(&shell, "draft-body", cx).as_deref(),
        Some("Draft body")
    );
    assert!(matches!(
        held(&shell.fixture.draft_store(), id),
        Some(Held::Here)
    ));
    assert_eq!(RepositorySnapshot::take(&root), before);
}

/// The recovery state follows the session: a write held at its gate
/// reads as not yet saved until it lands.
#[gpui_kit::test]
fn a_held_write_reads_not_yet_saved_until_it_lands(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let root = with_ticket(&fixture);
    let id = store_draft(&fixture, &root, ItemDtoKind::Ticket, TICKET, "Draft body");
    let shell = Shell::open(fixture, cx);
    open(&shell, ticket(&root), cx);
    restore(&shell, cx);

    let gate = shell.backend.hold_read(ReadKind::DraftWrite);
    let drafts = registry(&shell, cx);
    let edited = drafts.read_with(cx, |registry, _| {
        let mut fields = registry.session(id).unwrap().current().clone();
        if let DraftFields::Ticket { body, .. } = &mut fields {
            *body = "Newer body".to_owned();
        }
        fields
    });
    drafts.update(cx, |registry, cx| registry.edit(id, edited, cx));
    cx.executor().advance_clock(IDLE);
    shell.run(cx);
    assert_eq!(
        label(&shell, "draft-recovery", cx).as_deref(),
        Some(NOT_YET_SAVED)
    );
    assert_eq!(
        stored_body(&shell.fixture.draft_store(), id).as_deref(),
        Some("Draft body")
    );

    drop(gate);
    shell.run(cx);
    let recovery = label(&shell, "draft-recovery", cx).unwrap();
    assert!(recovery.starts_with(SAVED_FOR_RECOVERY), "{recovery}");
    assert_eq!(
        stored_body(&shell.fixture.draft_store(), id).as_deref(),
        Some("Newer body")
    );
    assert_eq!(
        label(&shell, "draft-body", cx).as_deref(),
        Some("Newer body")
    );
}

/// One session of an item at a time: with one draft restored, Restore of
/// a second draft of the same item is refused and claims nothing.
#[gpui_kit::test]
fn a_second_draft_of_the_same_item_is_refused(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let root = with_ticket(&fixture);
    let first = store_draft(&fixture, &root, ItemDtoKind::Ticket, TICKET, "First");
    let second = store_draft(&fixture, &root, ItemDtoKind::Ticket, TICKET, "Second");
    let shell = Shell::open(fixture, cx);
    open(&shell, ticket(&root), cx);

    restore(&shell, cx);
    let restored = attached(&shell, &ticket(&root), cx).unwrap();
    let other = if restored == first { second } else { first };
    assert_eq!(
        label(&shell, "draft-banner", cx).as_deref(),
        Some(DRAFT_KEPT),
        "the other draft is still offered"
    );

    restore(&shell, cx);
    assert_eq!(
        label(&shell, "draft-refused", cx).as_deref(),
        Some(ANOTHER_OPEN)
    );
    assert_eq!(attached(&shell, &ticket(&root), cx), Some(restored));
    let store = shell.fixture.draft_store();
    assert!(matches!(held(&store, restored), Some(Held::Here)));
    assert!(matches!(held(&store, other), Some(Held::No)));
}

/// A draft discarded by another process since the listing reads as no
/// longer kept, and the store is listed again: the banner goes.
#[gpui_kit::test]
fn a_draft_discarded_elsewhere_reads_no_longer_kept_and_the_listing_reloads(
    cx: &mut TestAppContext,
) {
    let fixture = Fixture::new();
    let root = with_ticket(&fixture);
    let id = store_draft(&fixture, &root, ItemDtoKind::Ticket, TICKET, "Draft body");
    let shell = Shell::open(fixture, cx);
    open(&shell, ticket(&root), cx);
    assert!(shell.present("draft-banner", cx));

    second_actor(&shell.fixture, Actor::Discard(id));
    let listings = shell.backend.reads_seen(ReadKind::Drafts);
    restore(&shell, cx);
    assert_eq!(
        label(&shell, "draft-refused", cx).as_deref(),
        Some(NO_LONGER_KEPT)
    );
    assert!(shell.backend.reads_seen(ReadKind::Drafts) > listings + 1);
    assert!(!shell.present("draft-banner", cx));
    assert!(!shell.present("draft-section", cx));
    assert!(attached(&shell, &ticket(&root), cx).is_none());
}

/// Another actor saves the item; after Refresh the section's text is as
/// it was and the item reads as changed. Compare names the field the
/// item changed as the item's, and the one the draft changed as the
/// draft's.
#[gpui_kit::test]
async fn a_refresh_after_another_save_keeps_the_text_and_reads_changed(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let fixture = Fixture::new();
    let root = fixture.create_repository("a");
    fixture.create_document(&root, DOCUMENT, "docs/a.md", "Item title");
    fixture.refresh(&root);
    let id = store_draft(
        &fixture,
        &root,
        ItemDtoKind::Document,
        DOCUMENT,
        "Draft body",
    );
    let shell = Shell::open(fixture, cx);
    shell.select(&root, cx);
    let document = OpenTarget::Item {
        repo: key(&root),
        kind: ItemDtoKind::Document,
        id: item_id(DOCUMENT),
    };
    open(&shell, document.clone(), cx);
    restore(&shell, cx);
    assert_eq!(label(&shell, "draft-target", cx).as_deref(), Some(CURRENT));

    second_actor(
        &shell.fixture,
        Actor::SaveDocument {
            root: &root,
            id: DOCUMENT,
        },
    );
    shell.keys("secondary-r", cx);
    let refresh = shell.requests(cx, |_| true)[0];
    shell.until_ended(refresh, cx).await;
    shell.run(cx);

    assert_eq!(
        shell.label("item-title", cx).as_deref(),
        Some(SOMEONE_ELSES_TITLE)
    );
    assert_eq!(
        label(&shell, "draft-title", cx).as_deref(),
        Some("Item title")
    );
    assert_eq!(
        label(&shell, "draft-body", cx).as_deref(),
        Some("Draft body")
    );
    assert_eq!(label(&shell, "draft-target", cx).as_deref(), Some(CHANGED));
    assert!(!shell.present(("comparison-field", 0usize), cx));

    shell.click("draft-compare-button", cx);
    let fields = shell.rows("comparison-field", cx);
    let changes = shell.rows("comparison-change", cx);
    assert_eq!(fields, ["Title", "Body"]);
    assert_eq!(changes, [ITEM_NOW, YOUR_DRAFT]);
    assert_eq!(
        stored_body(&shell.fixture.draft_store(), id).as_deref(),
        Some("Draft body")
    );
    assert_eq!(attached(&shell, &document, cx), Some(id));
}

/// The tab closes while its Restore's claim is held: when the claim lands
/// nothing shows the session, so it is let go of and the draft is offered
/// again, unclaimed.
#[gpui_kit::test]
fn a_restore_that_lands_after_its_tab_closed_lets_the_draft_go(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let root = with_ticket(&fixture);
    let id = store_draft(&fixture, &root, ItemDtoKind::Ticket, TICKET, "Draft body");
    let shell = Shell::open(fixture, cx);
    open(&shell, ticket(&root), cx);

    let claim = shell.backend.hold_read(ReadKind::Drafts);
    restore(&shell, cx);
    shell.click(("tab-close", 0usize), cx);
    assert!(!shell.present("item-view", cx), "the tab closed at once");
    drop(claim);
    shell.run(cx);

    let drafts = registry(&shell, cx);
    assert!(drafts.read_with(cx, |registry, _| registry.session(id).is_none()));
    assert!(attached(&shell, &ticket(&root), cx).is_none());
    assert!(matches!(
        held(&shell.fixture.draft_store(), id),
        Some(Held::No)
    ));
    open(&shell, ticket(&root), cx);
    assert!(
        shell.present("draft-banner", cx),
        "the draft is offered again"
    );
}

/// Stores a draft of the ticket over the item as it reads now, its current
/// fields as `change` leaves them, and lets go of it. The body is changed
/// too, so the draft is not the item's own.
fn store_changed_draft(
    fixture: &Fixture,
    root: &Path,
    change: impl FnOnce(&mut DraftFields),
) -> DraftId {
    let service = fixture.service();
    let repo = service.resolve_repository(root).unwrap();
    let shown = service.show_item(&repo, &item_id(TICKET)).unwrap();
    let mut current = DraftFields::of(&shown).expect("a conforming item");
    if let DraftFields::Ticket { body, .. } = &mut current {
        *body = "Draft body".to_owned();
    }
    change(&mut current);
    let target = DraftTarget {
        repository: root.to_str().unwrap().to_owned(),
        item_kind: ItemKind::Ticket,
        item_id: item_id(TICKET),
        comment: None,
    };
    match fixture
        .draft_store()
        .create(target, DraftBase::of(&shown), current)
    {
        Ok(claim) => claim.draft().id,
        Err(error) => panic!("the draft must be stored: {error}"),
    }
}

/// Opens the shown tab's sheet on All details, and gives what the control
/// of `field` holds.
fn sheet_holds(shell: &Shell, field: Field, cx: &mut TestAppContext) -> String {
    shell.click(ChipField::All.id(), cx);
    shell.frame(cx, |_, _| ());
    let pane = shell
        .workspace
        .read_with(cx, |workspace, _| workspace.item_pane())
        .expect("an item tab is shown");
    let input = pane
        .read_with(cx, |pane, _| pane.sheet_input(field))
        .expect("the control is made");
    input.read_with(cx, |input, _| input.value().to_string())
}

/// A restored draft that holds a queue, a priority and an assignee lists
/// them, and Continue editing puts them in the sheet's controls exactly as
/// they were typed: the priority is not valid as `01`, so it says so and
/// Save is blocked.
#[gpui_kit::test]
async fn a_restored_draft_brings_back_the_three_as_typed(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let ada = "Ada Lovelace <ada@example.com>";
    let fixture = Fixture::new();
    let root = with_ticket(&fixture);
    let id = store_changed_draft(&fixture, &root, |fields| {
        if let DraftFields::Ticket {
            queue,
            priority,
            assignee,
            ..
        } = fields
        {
            *queue = Some("implementation".to_owned());
            *priority = Some("01".to_owned());
            *assignee = Some(ada.to_owned());
        }
    });
    let shell = Shell::open(fixture, cx);
    open(&shell, ticket(&root), cx);
    let before = RepositorySnapshot::take(&root);

    restore(&shell, cx);
    assert_eq!(attached(&shell, &ticket(&root), cx), Some(id));
    let fields = shell.rows("draft-field", cx);
    for line in [
        "Queue: implementation",
        "Priority: 01",
        &format!("Assignee: {ada}"),
    ] {
        assert!(fields.contains(&line.to_owned()), "{line}: {fields:?}");
    }
    assert_eq!(RepositorySnapshot::take(&root), before, "nothing written");

    shell.click("draft-continue-button", cx);
    shell.until_editing(cx).await;
    for (field, typed) in [
        (Field::Queue, "implementation"),
        (Field::Priority, "01"),
        (Field::Assignee, ada),
    ] {
        assert_eq!(sheet_holds(&shell, field, cx), typed, "{field:?}");
        shell.keys("escape", cx);
    }
    sheet_holds(&shell, Field::Queue, cx);
    assert_eq!(
        shell.label("sheet-priority-required", cx).as_deref(),
        Some(PRIORITY_NOT_VALID)
    );
    let pane = shell
        .workspace
        .read_with(cx, |workspace, _| workspace.item_pane())
        .expect("an item tab is shown");
    assert_eq!(
        pane.read_with(cx, |pane, cx| pane.save_blocked(cx)),
        Some(PRIORITY_NOT_VALID),
        "Save is blocked"
    );
}

/// A draft file of the earlier version, written before drafts held a queue,
/// of a ticket that has one: its base and current take the queue from the
/// base's source, so the item is not read as changed, and Continue editing
/// opens no review.
#[gpui_kit::test]
async fn a_version_1_draft_of_a_ticket_with_a_queue_restores_without_a_review(
    cx: &mut TestAppContext,
) {
    cx.executor().allow_parking();
    let fixture = Fixture::new();
    let root = fixture.create_repository("a");
    fixture.commit_ticket(&root, TICKET, "One", "queue: implementation\n");
    fixture.refresh(&root);
    let id = store_changed_draft(&fixture, &root, |_| ());
    // As a build of that version wrote it: version 1, without the three.
    let file = fixture.data_dir().join("drafts").join(format!("{id}.json"));
    let mut value: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    value["version"] = serde_json::json!(1);
    for pointer in ["/current", "/base/fields"] {
        let keys = value
            .pointer_mut(pointer)
            .and_then(|fields| fields.as_object_mut())
            .expect("fields are an object");
        for key in ["queue", "priority", "assignee"] {
            assert!(keys.remove(key).is_some(), "{key} was written");
        }
    }
    std::fs::write(&file, serde_json::to_vec_pretty(&value).unwrap()).unwrap();
    let shell = Shell::open(fixture, cx);
    open(&shell, ticket(&root), cx);

    restore(&shell, cx);
    assert_eq!(attached(&shell, &ticket(&root), cx), Some(id));
    let fields = shell.rows("draft-field", cx);
    assert!(
        fields.contains(&"Queue: implementation".to_owned()),
        "{fields:?}"
    );
    shell.click("draft-continue-button", cx);
    shell.until_editing(cx).await;
    shell.run(cx);
    let pane = shell
        .workspace
        .read_with(cx, |workspace, _| workspace.item_pane())
        .expect("an item tab is shown");
    assert_eq!(
        pane.read_with(cx, |pane, _| pane.edit_phase()),
        Phase::Editing,
        "no review opens"
    );
    assert_eq!(sheet_holds(&shell, Field::Queue, cx), "implementation");
}
