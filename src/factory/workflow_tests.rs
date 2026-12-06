use std::collections::BTreeMap;

use super::{Action, DefinitionProblem, QueueDefinition, Workflow, parse_workflow};

const PATH: &str = ".manyhands/factory/workflow.toml";
const HEAD: &str =
    "statuses = [\"open\", \"working\", \"review\", \"done\"]\napproval = \"done\"\n";
type Row<'a> = (&'a str, String, Vec<(&'a str, Option<&'a str>)>);
const OWNER: &str = "Owner Name <owner@example.com>";

fn pairs(problems: &[DefinitionProblem]) -> Vec<(&'static str, Option<&str>)> {
    problems
        .iter()
        .map(|problem| {
            assert_eq!(problem.path, PATH);
            (problem.code.as_str(), problem.key.as_deref())
        })
        .collect()
}

/// The workflow block of the RFC's "Definitions" section, as written.
fn rfc_workflow() -> String {
    let rfc = include_str!("../../docs/RFC/implementation-queues.md");
    let marker = "```toml\n# .manyhands/factory/workflow.toml\n";
    let start = rfc.find(marker).expect("the RFC's workflow example") + "```toml\n".len();
    let end = start + rfc[start..].find("\n```").expect("the example's end");
    rfc[start..end].to_owned()
}

#[test]
fn every_workflow_row_parses_or_names_its_problem() {
    let queue = |name: &str, owner: &str| format!("[[queue]]\nname = {name}\nowner = {owner}\n");
    let rows: Vec<Row<'_>> = vec![
        ("minimal", HEAD.into(), vec![]),
        (
            "statuses missing",
            "approval = \"done\"\n".into(),
            vec![("missing_key", Some("statuses"))],
        ),
        (
            "statuses not a list",
            "statuses = \"open\"\napproval = \"open\"\n".into(),
            vec![("invalid_value", Some("statuses"))],
        ),
        (
            "statuses empty",
            "statuses = []\napproval = \"open\"\n".into(),
            vec![("empty_list", Some("statuses"))],
        ),
        (
            "status not text",
            "statuses = [\"open\", 3]\napproval = \"open\"\n".into(),
            vec![("invalid_value", Some("statuses[1]"))],
        ),
        (
            "status empty or with a control character",
            "statuses = [\"\", \"a\\u0001b\", \"open\"]\napproval = \"open\"\n".into(),
            vec![
                ("invalid_value", Some("statuses[0]")),
                ("invalid_value", Some("statuses[1]")),
            ],
        ),
        (
            "status twice",
            "statuses = [\"open\", \"open\"]\napproval = \"open\"\n".into(),
            vec![("duplicate_value", Some("statuses[1]"))],
        ),
        (
            "approval missing",
            "statuses = [\"open\"]\n".into(),
            vec![("missing_key", Some("approval"))],
        ),
        (
            "approval not text",
            "statuses = [\"open\"]\napproval = 3\n".into(),
            vec![("invalid_value", Some("approval"))],
        ),
        (
            "approval not a status",
            "statuses = [\"open\"]\napproval = \"nope\"\n".into(),
            vec![("unknown_status", Some("approval"))],
        ),
        (
            "reserved_statuses empty",
            format!("{HEAD}reserved_statuses = []\n"),
            vec![],
        ),
        (
            "reserved_statuses naming the approval status",
            format!("{HEAD}reserved_statuses = [\"done\", \"review\"]\n"),
            vec![],
        ),
        (
            "reserved_statuses not a list",
            format!("{HEAD}reserved_statuses = \"review\"\n"),
            vec![("invalid_value", Some("reserved_statuses"))],
        ),
        (
            "reserved_statuses entries",
            format!("{HEAD}reserved_statuses = [3, \"nope\"]\n"),
            vec![
                ("invalid_value", Some("reserved_statuses[0]")),
                ("unknown_status", Some("reserved_statuses[1]")),
            ],
        ),
        (
            "reserved_fields empty",
            format!("{HEAD}reserved_fields = []\n"),
            vec![],
        ),
        (
            "reserved_fields not a list",
            format!("{HEAD}reserved_fields = \"priority\"\n"),
            vec![("invalid_value", Some("reserved_fields"))],
        ),
        (
            "reserved_fields entries",
            format!(
                "{HEAD}reserved_fields = [\"\", \"a=b\", \"x\\u0001\", 3, \"priority\", \"queue\"]\n"
            ),
            vec![
                ("invalid_value", Some("reserved_fields[0]")),
                ("invalid_value", Some("reserved_fields[1]")),
                ("invalid_value", Some("reserved_fields[2]")),
                ("invalid_value", Some("reserved_fields[3]")),
            ],
        ),
        (
            "serves",
            format!(
                "{HEAD}serves = [\"git@github.com:example/other.git\", \"ssh://host/org/x\"]\n"
            ),
            vec![],
        ),
        ("serves empty", format!("{HEAD}serves = []\n"), vec![]),
        (
            "serves not a list",
            format!("{HEAD}serves = \"git@host:org/x\"\n"),
            vec![("invalid_value", Some("serves"))],
        ),
        (
            "serves entries",
            format!("{HEAD}serves = [3, \"https://example.com/x\", \"not a url\"]\n"),
            vec![
                ("invalid_value", Some("serves[0]")),
                ("invalid_url", Some("serves[1]")),
                ("invalid_url", Some("serves[2]")),
            ],
        ),
        (
            "serves twice after normalisation",
            format!(
                "{HEAD}serves = [\"ssh://git@Host:22/org/repo.git/\", \"git@host:org/repo\"]\n"
            ),
            vec![("duplicate_value", Some("serves[1]"))],
        ),
        (
            "queues",
            format!(
                "{HEAD}{}{}",
                queue("\"a\"", &format!("\"{OWNER}\"")),
                queue("\"b\"", &format!("\"{OWNER}\"")),
            ),
            vec![],
        ),
        (
            "queue as a table",
            format!("{HEAD}[queue]\nname = \"a\"\n"),
            vec![("invalid_value", Some("queue"))],
        ),
        (
            "queue as text",
            format!("{HEAD}queue = \"a\"\n"),
            vec![("invalid_value", Some("queue"))],
        ),
        (
            "queue entry not a table",
            format!("{HEAD}queue = [1]\n"),
            vec![("invalid_value", Some("queue[0]"))],
        ),
        (
            "queue name missing",
            format!("{HEAD}[[queue]]\nowner = \"{OWNER}\"\n"),
            vec![("missing_key", Some("queue[0].name"))],
        ),
        (
            "queue names invalid",
            format!(
                "{HEAD}{}{}",
                queue("\"\"", &format!("\"{OWNER}\"")),
                queue("3", &format!("\"{OWNER}\"")),
            ),
            vec![
                ("invalid_queue", Some("queue[0].name")),
                ("invalid_queue", Some("queue[1].name")),
            ],
        ),
        (
            "queue name twice",
            format!(
                "{HEAD}{}{}",
                queue("\"a\"", &format!("\"{OWNER}\"")),
                queue("\"a\"", &format!("\"{OWNER}\"")),
            ),
            vec![("duplicate_value", Some("queue[1].name"))],
        ),
        (
            "queue name repeated after an invalid owner",
            format!(
                "{HEAD}{}{}",
                queue("\"a\"", "\"nobody\""),
                queue("\"a\"", &format!("\"{OWNER}\"")),
            ),
            vec![
                ("invalid_identity", Some("queue[0].owner")),
                ("duplicate_value", Some("queue[1].name")),
            ],
        ),
        (
            "queue owner missing",
            format!("{HEAD}[[queue]]\nname = \"a\"\n"),
            vec![("missing_key", Some("queue[0].owner"))],
        ),
        (
            "queue owners invalid",
            format!(
                "{HEAD}{}{}",
                queue("\"a\"", "\"nobody\""),
                queue("\"b\"", "3"),
            ),
            vec![
                ("invalid_identity", Some("queue[0].owner")),
                ("invalid_identity", Some("queue[1].owner")),
            ],
        ),
        (
            "unknown key in a queue table",
            format!("{HEAD}[[queue]]\nname = \"a\"\nowner = \"{OWNER}\"\ncolour = \"red\"\n"),
            vec![("unknown_key", Some("queue[0].colour"))],
        ),
        (
            "actions",
            format!("{HEAD}[actions]\nworking = \"notify\"\nreview = \"close\"\n"),
            vec![],
        ),
        (
            "actions not a table",
            format!("{HEAD}actions = \"notify\"\n"),
            vec![("invalid_value", Some("actions"))],
        ),
        (
            "action on an unknown status",
            format!("{HEAD}[actions]\nnope = \"notify\"\n"),
            vec![("unknown_status", Some("actions.nope"))],
        ),
        (
            "action not close or notify",
            format!("{HEAD}[actions]\nopen = \"run\"\nworking = 3\n"),
            vec![
                ("invalid_value", Some("actions.open")),
                ("invalid_value", Some("actions.working")),
            ],
        ),
        (
            "close on two statuses",
            format!("{HEAD}[actions]\nopen = \"close\"\nreview = \"close\"\n"),
            vec![("duplicate_close", Some("actions.review"))],
        ),
        (
            "close on the approval status",
            format!("{HEAD}[actions]\ndone = \"close\"\n"),
            vec![("close_on_reserved", Some("actions.done"))],
        ),
        (
            "close on a reserved status",
            format!("{HEAD}reserved_statuses = [\"review\"]\n[actions]\nreview = \"close\"\n"),
            vec![("close_on_reserved", Some("actions.review"))],
        ),
        (
            "a refused close does not count as the one close",
            format!("{HEAD}[actions]\ndone = \"close\"\nopen = \"close\"\n"),
            vec![("close_on_reserved", Some("actions.done"))],
        ),
        (
            "unknown top-level key",
            format!("{HEAD}colour = \"red\"\n"),
            vec![("unknown_key", Some("colour"))],
        ),
        (
            "malformed toml",
            "statuses = [\n".into(),
            vec![("malformed_toml", None)],
        ),
        (
            "a key given twice",
            "approval = \"a\"\napproval = \"b\"\n".into(),
            vec![("malformed_toml", None)],
        ),
    ];
    for (label, text, expected) in rows {
        match parse_workflow(PATH, &text) {
            Ok(_) => assert!(
                expected.is_empty(),
                "{label}: parsed, expected {expected:?}"
            ),
            Err(problems) => assert_eq!(pairs(&problems), expected, "{label}"),
        }
    }
}

fn rfc_expected(serves: Vec<String>) -> Workflow {
    Workflow {
        statuses: [
            "open",
            "implementing",
            "waiting",
            "review_ready",
            "changes_requested",
            "review_passed",
            "merge_approved",
            "merge_ready",
        ]
        .map(String::from)
        .to_vec(),
        approval: "merge_approved".into(),
        reserved_statuses: vec![],
        reserved_fields: vec!["priority".into()],
        serves,
        queues: vec![QueueDefinition {
            name: "implementation".into(),
            owner: OWNER.into(),
        }],
        actions: BTreeMap::from([
            ("waiting".to_owned(), Action::Notify),
            ("review_passed".to_owned(), Action::Notify),
            ("merge_ready".to_owned(), Action::Close),
        ]),
    }
}

#[test]
fn the_rfc_example_parses_to_the_expected_workflow() {
    let text = rfc_workflow();
    let without: String = text
        .lines()
        .filter(|line| !line.starts_with("serves"))
        .map(|line| format!("{line}\n"))
        .collect();
    assert!(!without.contains("serves"));
    assert_eq!(parse_workflow(PATH, &without), Ok(rfc_expected(vec![])));
    // `serves` is kept as written; normalising is the governance's job.
    assert_eq!(
        parse_workflow(PATH, &text),
        Ok(rfc_expected(vec![
            "git@github.com:example/other.git".into()
        ]))
    );
}

#[test]
fn reservations_and_actions_follow_the_workflow() {
    let workflow = parse_workflow(
        PATH,
        &format!(
            "{HEAD}reserved_statuses = [\"review\"]\nreserved_fields = [\"priority\"]\n[actions]\nworking = \"notify\"\nopen = \"close\"\n"
        ),
    )
    .unwrap();
    for (status, reserved) in [
        ("done", true),
        ("review", true),
        ("open", false),
        ("nope", false),
    ] {
        assert_eq!(workflow.is_reserved_status(status), reserved, "{status}");
    }
    for (field, reserved) in [
        ("queue", true),
        ("assignee", true),
        ("worker", true),
        ("worker_since", true),
        ("priority", true),
        ("title", false),
    ] {
        assert_eq!(workflow.is_reserved_field(field), reserved, "{field}");
    }
    assert_eq!(workflow.action_for("working"), Some(Action::Notify));
    assert_eq!(workflow.action_for("open"), Some(Action::Close));
    assert_eq!(workflow.action_for("review"), None);
    assert_eq!(workflow.close_status(), Some("open"));
    let none = parse_workflow(PATH, HEAD).unwrap();
    assert_eq!(none.close_status(), None);
}

#[test]
fn every_fault_in_a_file_is_reported() {
    let text =
        "statuses = [\"open\"]\ncolour = \"red\"\n[[queue]]\nname = \"a\"\nowner = \"nobody\"\n";
    let problems = parse_workflow(PATH, text).unwrap_err();
    assert_eq!(
        pairs(&problems),
        vec![
            ("unknown_key", Some("colour")),
            ("missing_key", Some("approval")),
            ("invalid_identity", Some("queue[0].owner")),
        ]
    );
}
