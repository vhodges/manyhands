use std::path::Path;

use serde_yaml::Mapping;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

use super::{FieldProblemCode, PRIORITY_MAX, TicketFields, WorkerRecord, ticket_fields};
use crate::canonical::{self, CanonicalItem, FIELD_KEYS};

const ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAV";
const ADA: &str = "Ada Lovelace <ada@example.com>";

use FieldProblemCode::{InvalidAssignee, InvalidPriority, InvalidQueue, InvalidWorker};

fn fields(
    queue: Option<&str>,
    priority: Option<u32>,
    assignee: Option<&str>,
    worker: Option<(&str, &str)>,
    problems: &[FieldProblemCode],
) -> TicketFields {
    TicketFields {
        queue: queue.map(str::to_owned),
        priority,
        assignee: assignee.map(str::to_owned),
        worker: worker.map(|(worker, since)| WorkerRecord {
            worker: worker.to_owned(),
            since: OffsetDateTime::parse(since, &Rfc3339).expect("a test time"),
        }),
        problems: problems.to_vec(),
    }
}

fn problems(problems: &[FieldProblemCode]) -> TicketFields {
    fields(None, None, None, None, problems)
}

fn priority(value: u32) -> TicketFields {
    fields(None, Some(value), None, None, &[])
}

#[test]
fn each_form_of_each_field() {
    let long_name = format!("{} <a@b.c>", "n".repeat(257 - " <a@b.c>".len()));
    let exact_name = format!("{} <a@b.c>", "n".repeat(256 - " <a@b.c>".len()));
    let rows: Vec<(String, TicketFields)> = vec![
        // None of the keys.
        (String::new(), TicketFields::default()),
        // queue
        (
            "queue: implementation\n".into(),
            fields(Some("implementation"), None, None, None, &[]),
        ),
        (
            "queue: two words\n".into(),
            fields(Some("two words"), None, None, None, &[]),
        ),
        ("queue: null\n".into(), TicketFields::default()),
        ("queue: \"\"\n".into(), problems(&[InvalidQueue])),
        ("queue: \"a\\tb\"\n".into(), problems(&[InvalidQueue])),
        ("queue: \"a\\nb\"\n".into(), problems(&[InvalidQueue])),
        ("queue: \"a\\u0007b\"\n".into(), problems(&[InvalidQueue])),
        ("queue: 7\n".into(), problems(&[InvalidQueue])),
        ("queue: true\n".into(), problems(&[InvalidQueue])),
        ("queue: [a, b]\n".into(), problems(&[InvalidQueue])),
        // priority
        ("priority: 0\n".into(), priority(0)),
        ("priority: 2\n".into(), priority(2)),
        ("priority: 2147483647\n".into(), priority(PRIORITY_MAX)),
        ("priority: null\n".into(), TicketFields::default()),
        ("priority: +1\n".into(), priority(1)),
        ("priority: 0x1\n".into(), priority(1)),
        ("priority: 0o1\n".into(), priority(1)),
        ("priority: 0b1\n".into(), priority(1)),
        ("priority: -0\n".into(), priority(0)),
        ("priority: \"1\"\n".into(), problems(&[InvalidPriority])),
        ("priority: 01\n".into(), problems(&[InvalidPriority])),
        ("priority: 1.0\n".into(), problems(&[InvalidPriority])),
        ("priority: true\n".into(), problems(&[InvalidPriority])),
        ("priority: -1\n".into(), problems(&[InvalidPriority])),
        (
            "priority: 2147483648\n".into(),
            problems(&[InvalidPriority]),
        ),
        ("priority: [1]\n".into(), problems(&[InvalidPriority])),
        // assignee
        (
            format!("assignee: {ADA}\n"),
            fields(None, None, Some(ADA), None, &[]),
        ),
        ("assignee: null\n".into(), TicketFields::default()),
        (
            format!("assignee: \"{exact_name}\"\n"),
            fields(None, None, Some(&exact_name), None, &[]),
        ),
        (
            "assignee: Ada <ada.example.com>\n".into(),
            problems(&[InvalidAssignee]),
        ),
        (
            "assignee: Ada <a@b@c>\n".into(),
            problems(&[InvalidAssignee]),
        ),
        (
            "assignee: Ada<ada@example.com>\n".into(),
            problems(&[InvalidAssignee]),
        ),
        (
            "assignee: \"Ada  <ada@example.com>\"\n".into(),
            problems(&[InvalidAssignee]),
        ),
        (
            "assignee: \" <ada@example.com>\"\n".into(),
            problems(&[InvalidAssignee]),
        ),
        (
            "assignee: Ada Lovelace\n".into(),
            problems(&[InvalidAssignee]),
        ),
        (
            "assignee: \"Ada\\u0007 <ada@example.com>\"\n".into(),
            problems(&[InvalidAssignee]),
        ),
        (
            "assignee: \"Ada <ada\\u0007@example.com>\"\n".into(),
            problems(&[InvalidAssignee]),
        ),
        (
            "assignee: \"Ada< <ada@example.com>\"\n".into(),
            problems(&[InvalidAssignee]),
        ),
        (
            "assignee: \"Ada <ada>@example.com>\"\n".into(),
            problems(&[InvalidAssignee]),
        ),
        ("assignee: 7\n".into(), problems(&[InvalidAssignee])),
        (
            format!("assignee: \"{long_name}\"\n"),
            problems(&[InvalidAssignee]),
        ),
        // worker and worker_since
        (
            format!("worker: {ADA}\nworker_since: 2026-12-04T10:00:00Z\n"),
            fields(None, None, None, Some((ADA, "2026-12-04T10:00:00Z")), &[]),
        ),
        (
            format!("worker: {ADA}\nworker_since: 2026-12-04T10:00:00+00:00\n"),
            fields(None, None, None, Some((ADA, "2026-12-04T10:00:00Z")), &[]),
        ),
        (
            "worker: null\nworker_since: null\n".into(),
            TicketFields::default(),
        ),
        (format!("worker: {ADA}\n"), problems(&[InvalidWorker])),
        (
            "worker_since: 2026-12-04T10:00:00Z\n".into(),
            problems(&[InvalidWorker]),
        ),
        (
            format!("worker: {ADA}\nworker_since: null\n"),
            problems(&[InvalidWorker]),
        ),
        (
            "worker: null\nworker_since: 2026-12-04T10:00:00Z\n".into(),
            problems(&[InvalidWorker]),
        ),
        (
            format!("worker: {ADA}\nworker_since: 2026-12-04T10:00:00+01:00\n"),
            problems(&[InvalidWorker]),
        ),
        (
            format!("worker: {ADA}\nworker_since: tomorrow\n"),
            problems(&[InvalidWorker]),
        ),
        (
            format!("worker: {ADA}\nworker_since: 1\n"),
            problems(&[InvalidWorker]),
        ),
        (
            "worker: not-an-identity\nworker_since: 2026-12-04T10:00:00Z\n".into(),
            problems(&[InvalidWorker]),
        ),
        // The fields are independent: one bad value leaves the others.
        (
            format!("queue: q\npriority: -1\nassignee: {ADA}\n"),
            fields(Some("q"), None, Some(ADA), None, &[InvalidPriority]),
        ),
        // All four bad at once, in the order queue, priority, assignee, worker.
        (
            "worker: x\nassignee: y\npriority: z\nqueue: \"\"\nworker_since: 2026-12-04T10:00:00Z\n"
                .into(),
            problems(&[InvalidQueue, InvalidPriority, InvalidAssignee, InvalidWorker]),
        ),
    ];
    for (extra, expected) in rows {
        let source = format!(
            "---\nmanyhands_managed: true\nmanyhands_kind: ticket\nid: {ID}\ntitle: T\ntype: task\nstatus: open\n{extra}---\n"
        );
        let ticket = match canonical::parse_item(
            Path::new(&format!(".manyhands/tickets/{ID}/ticket.md")),
            &source,
        ) {
            Ok(CanonicalItem::Ticket(ticket)) => ticket,
            other => panic!("{extra:?}: the ticket does not parse: {other:?}"),
        };
        let unknown = ticket.unknown.clone();
        assert_eq!(ticket_fields(&ticket), expected, "{extra:?}");
        assert_eq!(ticket.unknown, unknown, "{extra:?}: unknown is left alone");
        let written: Mapping = serde_yaml::from_str(&extra).expect("the keys are YAML");
        assert_eq!(ticket.unknown, written, "{extra:?}: every key stays");
    }
    assert_eq!(
        FIELD_KEYS,
        ["queue", "priority", "assignee", "worker", "worker_since"]
    );
    assert_eq!(
        FieldProblemCode::ALL,
        [
            InvalidQueue,
            InvalidPriority,
            InvalidAssignee,
            InvalidWorker
        ]
    );
}
