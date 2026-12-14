use super::agent::agent_entries;
use super::read_tests::{REGULAR, commit};
use super::{
    AGENTS_DIRECTORY, AgentDefinition, AgentEntry, DefinitionProblem, Workflow, agent_body,
    parse_agent, parse_workflow, read_definition_set,
};
use crate::repository::{
    ClosureFilter, MetadataMatch, PresenceFilter, ReadinessFilter, TicketFilter,
};

const WORKFLOW_PATH: &str = ".manyhands/factory/workflow.toml";
const WORKFLOW: &str = "statuses = [\"open\", \"implementing\", \"waiting\", \"review_ready\", \
    \"changes_requested\", \"merge_approved\"]\napproval = \"merge_approved\"\n";
const BODY: &str = "Work on {ticket} in {worktree}.\n";

fn workflow() -> Workflow {
    parse_workflow(WORKFLOW_PATH, WORKFLOW).expect("a valid workflow")
}

fn path(name: &str) -> String {
    format!("{AGENTS_DIRECTORY}/{name}.md")
}

/// An agent file with the given front-matter lines and a good body.
fn file(front: &str) -> String {
    format!("---\n{front}---\n{BODY}")
}

/// An agent file whose one `take` alternative is `condition`, whose later
/// lines are indented under the alternative.
fn taking(condition: &str) -> String {
    let condition = condition.replace('\n', "\n    ");
    file(&format!("harness: claude\ntake:\n  - {condition}\n"))
}

/// The entry of `name` after the pass over a set of it and one other agent.
fn checked_entry(name: &str, text: &str) -> AgentEntry {
    let other = file("harness: claude\ntake:\n  - queue: [q]\n");
    let mut entries = agent_entries(
        Some(&workflow()),
        vec![
            (path(name), Ok(text.to_owned())),
            (path("other"), Ok(other)),
        ],
    );
    let at = entries.iter().position(|entry| entry.path == path(name));
    entries.remove(at.expect("the entry"))
}

fn pairs(problems: &[DefinitionProblem], name: &str) -> Vec<(&'static str, Option<String>)> {
    problems
        .iter()
        .map(|problem| {
            assert_eq!(problem.path, path(name));
            (problem.code.as_str(), problem.key.clone())
        })
        .collect()
}

/// The codes that need the workflow or the other agents.
const CROSS: [&str; 3] = ["unknown_status", "reserved_status", "unknown_agent"];

type Check = fn(&AgentDefinition) -> bool;
type Row<'a> = (
    &'a str,
    &'a str,
    String,
    Vec<(&'a str, Option<&'a str>)>,
    Option<Check>,
);

/// Whether the first alternative's filter satisfies `check`; false when the
/// definition has no alternative.
fn first(definition: &AgentDefinition, check: impl Fn(&TicketFilter) -> bool) -> bool {
    definition
        .take
        .first()
        .is_some_and(|alternative| check(&alternative.filter))
}

#[test]
fn every_agent_row_parses_or_names_its_problem() {
    let long = "a".repeat(65);
    let longest = "a".repeat(64);
    let rows: Vec<Row<'_>> = vec![
        // The agent table.
        (
            "minimal",
            "worker",
            file("harness: claude\ntake:\n  - queue: [implementation]\n"),
            vec![],
            Some(|d| {
                d.name == "worker"
                    && d.harness == "claude"
                    && d.model.is_none()
                    && d.may_set.is_empty()
                    && d.take.len() == 1
            }),
        ),
        (
            "every key",
            "worker",
            file(
                "harness: claude\nmodel: opus\nmay_set: [implementing, waiting]\n\
                 take:\n  - queue: [q]\n",
            ),
            vec![],
            Some(|d| {
                d.model.as_deref() == Some("opus") && d.may_set == ["implementing", "waiting"]
            }),
        ),
        (
            "a name of 64 characters",
            &longest,
            file("harness: claude\ntake:\n  - queue: [q]\n"),
            vec![],
            None,
        ),
        (
            "a name with a hyphen and digits",
            "review-2",
            file("harness: claude\ntake:\n  - queue: [q]\n"),
            vec![],
            None,
        ),
        (
            "CRLF line ends",
            "worker",
            "---\r\nharness: claude\r\ntake:\r\n  - queue: [q]\r\n---\r\nWork.\r\n".into(),
            vec![],
            None,
        ),
        (
            "manyhands_managed",
            "worker",
            file("manyhands_managed: true\nharness: claude\ntake:\n  - queue: [q]\n"),
            vec![("unknown_key", Some("manyhands_managed"))],
            None,
        ),
        (
            "another unknown key",
            "worker",
            file("colour: red\nharness: claude\ntake:\n  - queue: [q]\n"),
            vec![("unknown_key", Some("colour"))],
            None,
        ),
        (
            "harness missing",
            "worker",
            file("take:\n  - queue: [q]\n"),
            vec![("missing_key", Some("harness"))],
            None,
        ),
        (
            "harness in capitals",
            "worker",
            file("harness: Claude\ntake:\n  - queue: [q]\n"),
            vec![("invalid_value", Some("harness"))],
            None,
        ),
        (
            "harness not text",
            "worker",
            file("harness: 3\ntake:\n  - queue: [q]\n"),
            vec![("invalid_value", Some("harness"))],
            None,
        ),
        (
            "model empty",
            "worker",
            file("harness: claude\nmodel: ''\ntake:\n  - queue: [q]\n"),
            vec![("invalid_value", Some("model"))],
            None,
        ),
        (
            "model with a control character",
            "worker",
            file("harness: claude\nmodel: \"a\\u0001b\"\ntake:\n  - queue: [q]\n"),
            vec![("invalid_value", Some("model"))],
            None,
        ),
        (
            "model not text",
            "worker",
            file("harness: claude\nmodel: [a]\ntake:\n  - queue: [q]\n"),
            vec![("invalid_value", Some("model"))],
            None,
        ),
        (
            "may_set empty: the agent may set no status",
            "worker",
            file("harness: claude\nmay_set: []\ntake:\n  - queue: [q]\n"),
            vec![],
            Some(|d| d.may_set.is_empty()),
        ),
        (
            "may_set not a list",
            "worker",
            file("harness: claude\nmay_set: waiting\ntake:\n  - queue: [q]\n"),
            vec![("invalid_value", Some("may_set"))],
            None,
        ),
        (
            "may_set entries",
            "worker",
            file(
                "harness: claude\nmay_set: [3, nope, merge_approved, waiting]\ntake:\n  - queue: [q]\n",
            ),
            vec![
                ("invalid_value", Some("may_set[0]")),
                ("unknown_status", Some("may_set[1]")),
                ("reserved_status", Some("may_set[2]")),
            ],
            None,
        ),
        (
            "take missing",
            "worker",
            file("harness: claude\n"),
            vec![("missing_key", Some("take"))],
            None,
        ),
        (
            "take not a list",
            "worker",
            file("harness: claude\ntake: x\n"),
            vec![("invalid_value", Some("take"))],
            None,
        ),
        (
            "take empty",
            "worker",
            file("harness: claude\ntake: []\n"),
            vec![("empty_list", Some("take"))],
            None,
        ),
        (
            "an alternative that is not a mapping",
            "worker",
            file("harness: claude\ntake:\n  - x\n"),
            vec![("invalid_value", Some("take[0]"))],
            None,
        ),
        (
            "an alternative with no condition",
            "worker",
            file("harness: claude\ntake:\n  - {}\n"),
            vec![("empty_list", Some("take[0]"))],
            None,
        ),
        (
            "a fault in the second alternative",
            "worker",
            file("harness: claude\ntake:\n  - queue: [q]\n  - status: [nope]\n"),
            vec![("unknown_status", Some("take[1].status[0]"))],
            None,
        ),
        // The `take` conditions.
        (
            "an unknown condition",
            "worker",
            taking("labels: [x]"),
            vec![("unknown_key", Some("take[0].labels"))],
            None,
        ),
        (
            "queue",
            "worker",
            taking("queue: [a, b]"),
            vec![],
            Some(|d| {
                first(d, |f| {
                    f.queue == PresenceFilter::AnyOf(vec!["a".into(), "b".into()])
                })
            }),
        ),
        (
            "queue a scalar",
            "worker",
            taking("queue: a"),
            vec![("invalid_value", Some("take[0].queue"))],
            None,
        ),
        (
            "queue empty",
            "worker",
            taking("queue: []"),
            vec![("empty_list", Some("take[0].queue"))],
            None,
        ),
        (
            "queue entries",
            "worker",
            taking("queue: ['', 3, \"a\\u0001\"]"),
            vec![
                ("invalid_queue", Some("take[0].queue[0]")),
                ("invalid_value", Some("take[0].queue[1]")),
                ("invalid_queue", Some("take[0].queue[2]")),
            ],
            None,
        ),
        (
            "status",
            "worker",
            taking("status: [open, waiting]"),
            vec![],
            Some(|d| first(d, |f| f.status == ["open", "waiting"])),
        ),
        (
            "status a scalar",
            "worker",
            taking("status: open"),
            vec![("invalid_value", Some("take[0].status"))],
            None,
        ),
        (
            "status empty",
            "worker",
            taking("status: []"),
            vec![("empty_list", Some("take[0].status"))],
            None,
        ),
        (
            "status entries",
            "worker",
            taking("status: [nope, 3, merge_approved]"),
            vec![
                ("unknown_status", Some("take[0].status[0]")),
                ("invalid_value", Some("take[0].status[1]")),
            ],
            None,
        ),
        (
            "type, project and team",
            "worker",
            taking("type: [bug]\nproject: [p, q]\nteam: [t]"),
            vec![],
            Some(|d| {
                first(d, |f| {
                    f.ticket_type == ["bug"] && f.project == ["p", "q"] && f.team == ["t"]
                })
            }),
        ),
        (
            "type, project and team faults",
            "worker",
            taking("type: bug\nproject: ['']\nteam: []"),
            vec![
                ("invalid_value", Some("take[0].type")),
                ("invalid_value", Some("take[0].project[0]")),
                ("empty_list", Some("take[0].team")),
            ],
            None,
        ),
        (
            "assignee",
            "worker",
            taking("assignee: ['A B <a@b.c>']"),
            vec![],
            Some(|d| {
                first(d, |f| {
                    f.assignee == PresenceFilter::AnyOf(vec!["A B <a@b.c>".into()])
                })
            }),
        ),
        (
            "assignee faults",
            "worker",
            taking("assignee: [bad, 3]"),
            vec![
                ("invalid_identity", Some("take[0].assignee[0]")),
                ("invalid_value", Some("take[0].assignee[1]")),
            ],
            None,
        ),
        (
            "assignee empty",
            "worker",
            taking("assignee: []"),
            vec![("empty_list", Some("take[0].assignee"))],
            None,
        ),
        (
            "no_assignee",
            "worker",
            taking("no_assignee: true"),
            vec![],
            Some(|d| first(d, |f| f.assignee == PresenceFilter::Absent)),
        ),
        (
            "no_assignee false",
            "worker",
            taking("no_assignee: false"),
            vec![("invalid_value", Some("take[0].no_assignee"))],
            None,
        ),
        (
            "assignee with no_assignee",
            "worker",
            taking("assignee: ['A B <a@b.c>']\nno_assignee: true"),
            vec![("conflicting_conditions", Some("take[0].no_assignee"))],
            None,
        ),
        (
            "priority",
            "worker",
            taking("priority: [0, 5, 2147483647]"),
            vec![],
            Some(|d| first(d, |f| f.priority == [0, 5, 2_147_483_647])),
        ),
        (
            "priority faults",
            "worker",
            taking("priority: [-1, 2147483648, 1.5, '1']"),
            vec![
                ("invalid_priority", Some("take[0].priority[0]")),
                ("invalid_priority", Some("take[0].priority[1]")),
                ("invalid_value", Some("take[0].priority[2]")),
                ("invalid_value", Some("take[0].priority[3]")),
            ],
            None,
        ),
        (
            "priority empty",
            "worker",
            taking("priority: []"),
            vec![("empty_list", Some("take[0].priority"))],
            None,
        ),
        (
            "readiness ready",
            "worker",
            taking("readiness: ready"),
            vec![],
            Some(|d| first(d, |f| f.readiness == Some(ReadinessFilter::Ready))),
        ),
        (
            "readiness blocked",
            "worker",
            taking("readiness: blocked"),
            vec![("invalid_value", Some("take[0].readiness"))],
            None,
        ),
        (
            "readiness not text",
            "worker",
            taking("readiness: true"),
            vec![("invalid_value", Some("take[0].readiness"))],
            None,
        ),
        (
            "metadata of a string, an integer and a boolean",
            "worker",
            taking("metadata: {x: y, cycle: 4, done: true}"),
            vec![],
            Some(|d| {
                let want = |key: &str, value: &str| MetadataMatch {
                    key: key.into(),
                    value: Some(value.into()),
                };
                first(d, |f| {
                    f.metadata == [want("x", "y"), want("cycle", "4"), want("done", "true")]
                })
            }),
        ),
        (
            "metadata on an owned key",
            "worker",
            taking("metadata: {queue: x}"),
            vec![("owned_key", Some("take[0].metadata.queue"))],
            None,
        ),
        (
            "metadata of a list",
            "worker",
            taking("metadata: {x: [1]}"),
            vec![("invalid_value", Some("take[0].metadata.x"))],
            None,
        ),
        (
            "metadata of a float or a null",
            "worker",
            taking("metadata: {x: 1.5, y: null}"),
            vec![
                ("invalid_value", Some("take[0].metadata.x")),
                ("invalid_value", Some("take[0].metadata.y")),
            ],
            None,
        ),
        (
            "metadata empty",
            "worker",
            taking("metadata: {}"),
            vec![("empty_list", Some("take[0].metadata"))],
            None,
        ),
        (
            "metadata not a mapping",
            "worker",
            taking("metadata: [x]"),
            vec![("invalid_value", Some("take[0].metadata"))],
            None,
        ),
        (
            "person_commented_since",
            "worker",
            taking("person_commented_since: true"),
            vec![],
            Some(|d| d.take.first().is_some_and(|t| t.person_commented_since)),
        ),
        (
            "person_commented_since false",
            "worker",
            taking("person_commented_since: false"),
            vec![("invalid_value", Some("take[0].person_commented_since"))],
            None,
        ),
        (
            "changed_since an agent of the set",
            "worker",
            taking("changed_since: other"),
            vec![],
            Some(|d| {
                d.take
                    .first()
                    .is_some_and(|t| t.changed_since.as_deref() == Some("other"))
            }),
        ),
        (
            "changed_since no agent",
            "worker",
            taking("changed_since: nobody"),
            vec![("unknown_agent", Some("take[0].changed_since"))],
            None,
        ),
        (
            "changed_since not text",
            "worker",
            taking("changed_since: 3"),
            vec![("invalid_value", Some("take[0].changed_since"))],
            None,
        ),
        // The file.
        (
            "name with a capital",
            "Reviewer",
            file("harness: claude\ntake:\n  - queue: [q]\n"),
            vec![("invalid_agent_name", None)],
            None,
        ),
        (
            "name with an underscore",
            "a_b",
            file("harness: claude\ntake:\n  - queue: [q]\n"),
            vec![("invalid_agent_name", None)],
            None,
        ),
        (
            "name beginning with a digit",
            "9a",
            file("harness: claude\ntake:\n  - queue: [q]\n"),
            vec![("invalid_agent_name", None)],
            None,
        ),
        (
            "name of 65 characters",
            &long,
            file("harness: claude\ntake:\n  - queue: [q]\n"),
            vec![("invalid_agent_name", None)],
            None,
        ),
        (
            "no front matter",
            "worker",
            "Just a prompt.\n".into(),
            vec![("missing_front_matter", None)],
            None,
        ),
        (
            "front matter that is a list",
            "worker",
            "---\n- a\n- b\n---\nA prompt.\n".into(),
            vec![("malformed_front_matter", None)],
            None,
        ),
        (
            "front matter that is not YAML",
            "worker",
            "---\nharness: [\n---\nA prompt.\n".into(),
            vec![("malformed_front_matter", None)],
            None,
        ),
        (
            "front matter with a key twice",
            "worker",
            "---\nharness: a\nharness: b\n---\nA prompt.\n".into(),
            vec![("malformed_front_matter", None)],
            None,
        ),
        (
            "front matter that is never closed",
            "worker",
            "---\nharness: claude\n".into(),
            vec![("malformed_front_matter", None)],
            None,
        ),
        (
            "a blank body",
            "worker",
            "---\nharness: claude\ntake:\n  - queue: [q]\n---\n  \n\n".into(),
            vec![("blank_prompt", None)],
            None,
        ),
        (
            "a placeholder that does not exist",
            "worker",
            "---\nharness: claude\ntake:\n  - queue: [q]\n---\nWork on {nope}.\n".into(),
            vec![("invalid_placeholder", Some("{nope}"))],
            None,
        ),
        (
            "two faults in the front matter",
            "worker",
            file("colour: red\nharness: claude\n"),
            vec![
                ("unknown_key", Some("colour")),
                ("missing_key", Some("take")),
            ],
            None,
        ),
        (
            "a bad name, a bad key and a blank body",
            "Bad",
            "---\nharness: claude\ntake:\n  - queue: [q]\n  - bogus: 1\n---\n\n".into(),
            vec![
                ("invalid_agent_name", None),
                ("unknown_key", Some("take[1].bogus")),
                ("blank_prompt", None),
            ],
            None,
        ),
    ];
    let mut failures = Vec::new();
    for (label, name, text, expected, check) in rows {
        let plain = parse_agent(&path(name), &text);
        let entry = checked_entry(name, &text);
        let found = |parsed: &Result<AgentDefinition, Vec<DefinitionProblem>>| match parsed {
            Ok(_) => Vec::new(),
            Err(problems) => pairs(problems, name),
        };
        let want: Vec<(&str, Option<String>)> = expected
            .iter()
            .map(|(code, key)| (*code, key.map(str::to_owned)))
            .collect();
        // `parse_agent` runs before the cross-references, which need the
        // workflow and the other agents.
        let uncrossed: Vec<_> = want
            .iter()
            .filter(|(code, _)| !CROSS.contains(code))
            .cloned()
            .collect();
        for (how, parsed, want) in [
            ("parse_agent", &plain, &uncrossed),
            ("checked", &entry.parsed, &want),
        ] {
            if found(parsed) != *want {
                failures.push(format!("{label} ({how}): {:?}", found(parsed)));
            }
            if let (Ok(definition), Some(check)) = (parsed, check)
                && !check(definition)
            {
                failures.push(format!("{label} ({how}): wrong definition {definition:?}"));
            }
        }
        if !entry.checked {
            failures.push(format!("{label}: not checked against a valid workflow"));
        }
        if entry.name != name || entry.path != path(name) {
            failures.push(format!("{label}: entry {} at {}", entry.name, entry.path));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// The first agent block of the RFC's "Definitions" section, as written.
fn rfc_agent() -> String {
    let rfc = include_str!("../../docs/RFC/implementation-queues.md");
    let marker = "```markdown\n---\nharness: claude\n";
    let start = rfc.find(marker).expect("the RFC's agent example") + "```markdown\n".len();
    let end = start + rfc[start..].find("\n```").expect("the example's end");
    rfc[start..end].to_owned()
}

#[test]
fn an_alternative_is_a_ready_open_ticket_filter() {
    let rfc = include_str!("../../docs/RFC/implementation-queues.md");
    let marker = "```toml\n# .manyhands/factory/workflow.toml\n";
    let start = rfc.find(marker).expect("the RFC's workflow") + "```toml\n".len();
    let end = start + rfc[start..].find("\n```").expect("the workflow's end");
    let workflow = parse_workflow(WORKFLOW_PATH, &rfc[start..end]).expect("the RFC's workflow");
    let entries = agent_entries(
        Some(&workflow),
        vec![(path("implementer"), Ok(rfc_agent()))],
    );
    let [entry] = entries.as_slice() else {
        panic!("one entry: {entries:?}");
    };
    assert!(entry.checked);
    let agent = entry.parsed.as_ref().expect("the RFC's agent is valid");
    assert_eq!(agent.harness, "claude");
    assert_eq!(agent.model.as_deref(), Some("opus"));
    assert_eq!(agent.may_set, ["implementing", "waiting", "review_ready"]);
    let [first, second] = agent.take.as_slice() else {
        panic!("two alternatives: {:?}", agent.take);
    };
    assert_eq!(
        first.filter,
        TicketFilter {
            queue: PresenceFilter::AnyOf(vec!["implementation".into()]),
            status: vec![
                "open".into(),
                "implementing".into(),
                "changes_requested".into()
            ],
            readiness: Some(ReadinessFilter::Ready),
            closure: ClosureFilter::Open,
            ..Default::default()
        }
    );
    assert!(!first.person_commented_since);
    assert_eq!(first.changed_since, None);
    assert_eq!(
        second.filter,
        TicketFilter {
            queue: PresenceFilter::AnyOf(vec!["implementation".into()]),
            status: vec!["waiting".into()],
            readiness: Some(ReadinessFilter::Ready),
            closure: ClosureFilter::Open,
            ..Default::default()
        }
    );
    assert!(second.person_commented_since);

    // Readiness and an open ticket hold whether or not the file says so.
    let silent = parse_agent(&path("silent"), &taking("queue: [q]")).expect("valid");
    assert_eq!(
        silent.take[0].filter.readiness,
        Some(ReadinessFilter::Ready)
    );
    assert_eq!(silent.take[0].filter.closure, ClosureFilter::Open);
}

#[test]
fn agents_are_not_checked_against_a_workflow_that_does_not_parse() {
    let agent = |status: &str| {
        file(&format!(
            "harness: claude\nmay_set: [{status}]\ntake:\n  - status: [{status}]\n"
        ))
    };
    let agents = |name: &str, status: &str| {
        (
            format!("{AGENTS_DIRECTORY}/{name}.md"),
            REGULAR,
            agent(status).into_bytes(),
        )
    };
    let set_of = |entries: Vec<(String, i32, Vec<u8>)>| {
        let entries: Vec<_> = entries
            .iter()
            .map(|(path, mode, bytes)| (path.as_str(), *mode, bytes.clone()))
            .collect();
        let (_directory, repository, tip) = commit(&entries);
        read_definition_set(&repository, tip).unwrap().unwrap()
    };
    let workflow = |text: &str| (WORKFLOW_PATH.to_owned(), REGULAR, text.as_bytes().to_vec());

    // A workflow that does not parse: the agent is listed, not checked.
    let set = set_of(vec![workflow("statuses = [\n"), agents("a", "nope")]);
    let [entry] = set.agents.as_slice() else {
        panic!("one agent: {:?}", set.agents);
    };
    assert!(!entry.checked);
    assert!(
        entry.parsed.is_ok(),
        "no unknown_status: {:?}",
        entry.parsed
    );
    assert!(!entry.is_valid());
    assert!(!set.is_valid());
    assert!(set.problems.is_empty());

    // No workflow at all: the set is invalid at the agents' directory.
    let set = set_of(vec![agents("a", "open")]);
    let [problem] = set.problems.as_slice() else {
        panic!("one set problem: {:?}", set.problems);
    };
    assert_eq!(problem.path, AGENTS_DIRECTORY);
    assert_eq!(problem.code.as_str(), "workflow_missing");
    assert_eq!(problem.key, None);
    assert!(!set.agents[0].checked);
    assert!(!set.is_valid());

    // A workflow that parses: agents are checked, and an invalid agent does
    // not make the set invalid.
    let set = set_of(vec![
        workflow(WORKFLOW),
        agents("a", "open"),
        agents("b", "nope"),
    ]);
    let [good, bad] = set.agents.as_slice() else {
        panic!("two agents: {:?}", set.agents);
    };
    assert!(good.checked && good.is_valid());
    assert!(bad.checked && !bad.is_valid());
    let problems = bad.parsed.as_ref().expect_err("b names an unknown status");
    assert!(problems.iter().all(|p| p.code.as_str() == "unknown_status"));
    assert_eq!(problems.len(), 2);
    assert!(set.is_valid());

    // Only a workflow missing from a set with agents is reported.
    let set = set_of(vec![(
        ".manyhands/factory/notes.txt".into(),
        REGULAR,
        b"x".to_vec(),
    )]);
    assert!(set.agents.is_empty());
    assert!(
        set.problems
            .iter()
            .all(|p| p.code.as_str() == "unexpected_path")
    );
    assert!(!set.is_valid());
}

/// The body is what follows the closing line of the front matter, byte for
/// byte, as the parser reads it (the text `agent show` prints and `agent save`
/// replaces); text with no front matter has none.
#[test]
fn an_agent_body_is_what_follows_its_front_matter() {
    for (text, expected) in [
        ("---\nharness: claude\n---\nWork.\n", Some("Work.\n")),
        (
            "---\r\nharness: claude\r\n---\r\nWork.\r\n",
            Some("Work.\r\n"),
        ),
        (
            "---\nharness: claude\n---\n\n\x1b[31mred\n",
            Some("\n\x1b[31mred\n"),
        ),
        ("---\nharness: claude\n---", Some("")),
        ("Work.\n", None),
        ("---\nharness: claude\n", None),
    ] {
        assert_eq!(agent_body(text), expected, "{text:?}");
    }
}

/// `take_status` is a status of the workflow that the agent may set and that
/// is not reserved; an agent without it keeps today's behaviour.
#[test]
fn a_take_status_is_a_status_the_agent_may_set() {
    let with = |lines: &str| {
        file(&format!(
            "harness: claude\n{lines}take:\n  - queue: [q]\n"
        ))
    };
    let may = "may_set: [implementing, waiting]\n";
    let cases: [(&str, String, Option<(&str, &str)>); 6] = [
        ("none", with(may), None),
        (
            "may set",
            with(&format!("{may}take_status: implementing\n")),
            None,
        ),
        (
            "not in may_set",
            with(&format!("{may}take_status: review_ready\n")),
            Some(("invalid_value", "take_status")),
        ),
        (
            "unknown",
            with(&format!("{may}take_status: nowhere\n")),
            Some(("unknown_status", "take_status")),
        ),
        (
            "approval",
            with(&format!("may_set: [merge_approved]\ntake_status: merge_approved\n")),
            Some(("reserved_status", "take_status")),
        ),
        (
            "not text",
            with(&format!("{may}take_status: [implementing]\n")),
            Some(("invalid_value", "take_status")),
        ),
    ];
    for (name, text, problem) in cases {
        let entry = checked_entry("taker", &text);
        let found: Vec<_> = match &entry.parsed {
            Ok(_) => Vec::new(),
            Err(problems) => pairs(problems, "taker"),
        };
        // An approval status in `may_set` is itself reserved, so it is the
        // first problem; the take status adds its own.
        let wanted = problem.map(|(code, key)| (code, Some(key.to_owned())));
        assert!(
            found.last().cloned() == wanted || (wanted.is_none() && found.is_empty()),
            "{name}: {found:?}"
        );
    }
    let kept = checked_entry("taker", &with(&format!("{may}take_status: waiting\n")));
    assert_eq!(
        kept.parsed.expect("valid").take_status.as_deref(),
        Some("waiting")
    );
}
