//! The sheet's queue, priority and assignee as pure decisions: how each is
//! read, written and checked, the save gate's order, and what is suggested.
//!
//! Draft fields hold typed text and derive no `Debug`, so they are compared
//! with `assert!`.

use manyhands::{
    drafts::DraftFields,
    repository::{
        ClosureDto, ClosureState, IndexState, IndexStateDto, ItemContextDto, ItemContextKind,
        ItemDto, ItemDtoKind, TicketFieldsDto,
    },
};

use super::{
    ASSIGNEE_NOT_VALID, Field, PRIORITY_NOT_VALID, QUEUE_NOT_VALID, Suggestions, TICKET_NEEDS_TYPE,
    invalid_message, missing, value, with_value,
};
use crate::desktop::model::tickets::TicketRow;

fn ticket(ticket_type: &str) -> DraftFields {
    DraftFields::Ticket {
        title: "A ticket".to_owned(),
        ticket_type: ticket_type.to_owned(),
        status: "open".to_owned(),
        project: None,
        team: None,
        queue: None,
        priority: None,
        assignee: None,
        deps: Vec::new(),
        parent: None,
        body: String::new(),
    }
}

fn row(state: ClosureState, queue: &str) -> TicketRow {
    TicketRow::from_item(&ItemDto {
        id: Some("01ARZ3NDEKTSV4RRFFQ69G5FE0".to_owned()),
        kind: ItemDtoKind::Ticket,
        path: ".manyhands/tickets/01ARZ3NDEKTSV4RRFFQ69G5FE0/ticket.md".to_owned(),
        title: Some("A ticket".to_owned()),
        slug: None,
        ticket_type: Some("task".to_owned()),
        status: Some("open".to_owned()),
        project: None,
        team: None,
        fields: TicketFieldsDto {
            queue: Some(queue.to_owned()),
            ..TicketFieldsDto::default()
        },
        parent: None,
        deps: Vec::new(),
        readiness: None,
        pull_request: None,
        closure: Some(ClosureDto {
            state,
            closed_at: None,
            closed_by: None,
            merged_at: None,
            publication: None,
        }),
        context: ItemContextDto {
            kind: ItemContextKind::Primary,
            branch: Some("main".to_owned()),
            worktree: "/work/a".to_owned(),
            head_oid: None,
        },
        observation: None,
        body: None,
        source: None,
        merged_at: None,
        unknown_metadata: serde_json::Map::new(),
        changed_at: None,
        change_source: None,
        problems: Vec::new(),
        index: IndexStateDto {
            state: IndexState::Current,
            refreshed_at: None,
        },
    })
}

/// Queue, Priority and Assignee are read as Project is: typed text is
/// stored exactly, an empty one is absent and reads as `""`, and a present
/// value is checked (R-4).
#[test]
fn each_new_field_is_read_written_and_checked() {
    let cases: [(Field, &str, &str, &[&str]); 3] = [
        (Field::Queue, "q1", QUEUE_NOT_VALID, &["a\tb"]),
        (Field::Priority, "7", PRIORITY_NOT_VALID, &["01", "+1"]),
        (
            Field::Assignee,
            "Ada Lovelace <ada@example.com>",
            ASSIGNEE_NOT_VALID,
            &["Ada", "Ada <ada>"],
        ),
    ];
    for (field, valid, message, invalid) in cases {
        let base = ticket("task");
        assert_eq!(value(&base, field), Some(""), "{field:?} absent");
        assert_eq!(invalid_message(&base, field), None, "{field:?} absent");
        let typed = with_value(&base, field, valid);
        assert_eq!(value(&typed, field), Some(valid), "{field:?} stored");
        assert_eq!(invalid_message(&typed, field), None, "{field:?} valid");
        assert!(
            with_value(&typed, field, "") == base,
            "{field:?}: an emptied field is absent"
        );
        for text in invalid {
            let typed = with_value(&base, field, text);
            assert_eq!(value(&typed, field), Some(*text), "{field:?} {text:?}");
            assert_eq!(
                invalid_message(&typed, field),
                Some(message),
                "{field:?} {text:?}"
            );
        }
    }
}

/// The save gate gives the first required message, then the first invalid
/// one (R-5).
#[test]
fn the_save_gate_names_a_missing_field_before_an_invalid_one() {
    let invalid_priority = with_value(&ticket(""), Field::Priority, "01");
    assert_eq!(missing(&invalid_priority), Some(TICKET_NEEDS_TYPE));
    let invalid_priority = with_value(&ticket("task"), Field::Priority, "01");
    assert_eq!(missing(&invalid_priority), Some(PRIORITY_NOT_VALID));
    let invalid_assignee = with_value(&ticket("task"), Field::Priority, "7");
    let invalid_assignee = with_value(&invalid_assignee, Field::Assignee, "Ada");
    assert_eq!(missing(&invalid_assignee), Some(ASSIGNEE_NOT_VALID));
    let valid = with_value(&invalid_assignee, Field::Assignee, "Ada <ada@example.com>");
    assert_eq!(missing(&valid), None);
}

/// Queues are suggested from open and closing tickets as Project's are; an
/// assignee is added only when it is a person's identity (R-6); Priority
/// has no suggestions.
#[test]
fn queue_and_assignee_suggestions_follow_their_rules() {
    let rows = [
        row(ClosureState::Open, "q1"),
        row(ClosureState::Closing, "q2"),
        row(ClosureState::Closed, "q3"),
    ];
    let mut suggestions = Suggestions::of_open_rows(&rows);
    assert_eq!(suggestions.offered(Field::Queue, ""), ["q1", "q2"]);
    for text in [
        "Ada Lovelace <ada@example.com>",
        "not an identity",
        "worker-1 <noreply@manyhands.invalid>",
    ] {
        suggestions.add(Field::Assignee, Some(text));
    }
    assert_eq!(
        suggestions.offered(Field::Assignee, ""),
        ["Ada Lovelace <ada@example.com>"]
    );
    assert!(suggestions.offered(Field::Priority, "").is_empty());
    assert!(Field::Queue.suggested() && Field::Assignee.suggested());
    assert!(!Field::Priority.suggested());
}

/// A row of a ticket in `state` with `assignee` and, when closed, `closer`.
fn person_row(state: ClosureState, assignee: Option<&str>, closer: Option<&str>) -> TicketRow {
    let item = ItemDto {
        id: Some("01ARZ3NDEKTSV4RRFFQ69G5FE0".to_owned()),
        kind: ItemDtoKind::Ticket,
        path: ".manyhands/tickets/01ARZ3NDEKTSV4RRFFQ69G5FE0/ticket.md".to_owned(),
        title: Some("A ticket".to_owned()),
        slug: None,
        ticket_type: Some("task".to_owned()),
        status: Some("open".to_owned()),
        project: None,
        team: None,
        fields: TicketFieldsDto {
            assignee: assignee.map(str::to_owned),
            ..TicketFieldsDto::default()
        },
        parent: None,
        deps: Vec::new(),
        readiness: None,
        pull_request: None,
        closure: Some(ClosureDto {
            state,
            closed_at: None,
            closed_by: closer.map(str::to_owned),
            merged_at: None,
            publication: None,
        }),
        context: ItemContextDto {
            kind: ItemContextKind::Primary,
            branch: Some("main".to_owned()),
            worktree: "/work/a".to_owned(),
            head_oid: None,
        },
        observation: None,
        body: None,
        source: None,
        merged_at: None,
        unknown_metadata: serde_json::Map::new(),
        changed_at: None,
        change_source: None,
        problems: Vec::new(),
        index: IndexStateDto {
            state: IndexState::Current,
            refreshed_at: None,
        },
    };
    TicketRow::from_item(&item)
}

/// Identities are suggested from every ticket's assignee and closer,
/// whatever its lifecycle, and only a person's is (R-6).
#[test]
fn identities_are_suggested_from_every_ticket() {
    let rows = [
        person_row(
            ClosureState::Open,
            Some("Grace Hopper <grace@example.com>"),
            None,
        ),
        person_row(
            ClosureState::Closed,
            Some("Ada Lovelace <ada@example.com>"),
            Some("Manyhands"),
        ),
        person_row(
            ClosureState::Closed,
            None,
            Some("Alan Turing <alan@example.com>"),
        ),
        person_row(
            ClosureState::Closed,
            None,
            Some("worker-1 <noreply@manyhands.invalid>"),
        ),
        person_row(
            ClosureState::Closed,
            None,
            Some("Agent <bot@Manyhands.Invalid>"),
        ),
    ];
    let mut suggestions = Suggestions::default();
    suggestions.add_identities(&rows);
    assert_eq!(
        suggestions.offered(Field::Assignee, ""),
        [
            "Ada Lovelace <ada@example.com>",
            "Alan Turing <alan@example.com>",
            "Grace Hopper <grace@example.com>",
        ]
    );
}
