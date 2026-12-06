use super::{
    AgentFields, AgentPatch, DefinitionWrite, MetadataPair, MetadataValue, TakeInput, WriteResult,
    apply_definition_write, definition_path, parse_agent,
};
use crate::results::ResultCode;

const WORKFLOW_PATH: &str = ".manyhands/factory/workflow.toml";
const BODY: &str = "Work on {ticket}.\n\n  Indented, no trailing newline";

/// A workflow whose comments, layout and a trailing comment must survive.
const WORKFLOW: &str = "\
statuses = [\"open\", \"review\"] # the statuses
approval = \"review\"

# the queues
[[queue]]
name = \"a\"
owner = \"Alice <a@x.io>\" # keep me

[[queue]]
name = \"b\"
owner = \"Bob <b@x.io>\"

[actions]
open = \"notify\"
";

fn text(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| (*item).to_owned()).collect()
}

fn queue_add(name: &str, owner: &str) -> DefinitionWrite {
    DefinitionWrite::QueueAdd {
        name: name.into(),
        owner: owner.into(),
    }
}

fn queue_save(name: &str, owner: &str) -> DefinitionWrite {
    DefinitionWrite::QueueSave {
        name: name.into(),
        owner: owner.into(),
    }
}

fn agent_save(patch: AgentPatch) -> DefinitionWrite {
    DefinitionWrite::AgentSave {
        name: "coder".into(),
        observation: "sha256:ignored-here".into(),
        patch,
    }
}

fn agent_add(
    model: Option<&str>,
    may_set: Option<&[&str]>,
    take: Vec<TakeInput>,
) -> DefinitionWrite {
    DefinitionWrite::AgentAdd(AgentFields {
        name: "coder".into(),
        harness: "claude".into(),
        model: model.map(str::to_owned),
        may_set: may_set.map(text),
        take,
        body: BODY.into(),
    })
}

/// An `agent add` of a valid agent under `name`.
fn named(name: &str) -> DefinitionWrite {
    DefinitionWrite::AgentAdd(AgentFields {
        name: name.into(),
        harness: "claude".into(),
        model: None,
        may_set: None,
        take: vec![queue_take(&["q"])],
        body: BODY.into(),
    })
}

/// One alternative whose `metadata` names the key `a` twice.
fn twice() -> TakeInput {
    let pair = |value| MetadataPair {
        key: "a".into(),
        value: MetadataValue::Integer(value),
    };
    TakeInput {
        metadata: Some(vec![pair(1), pair(2)]),
        ..TakeInput::default()
    }
}

fn queue_take(queues: &[&str]) -> TakeInput {
    TakeInput {
        queue: Some(text(queues)),
        ..TakeInput::default()
    }
}

/// An agent file with a comment and a flow list in its front matter, which a
/// save rewrites canonically.
const AGENT_BASE: &str = "\
---
# who
take: [{queue: [q], priority: [1, 2]}]
may_set: [open]
model: opus
harness: claude
---
Old body.
";

const AGENT_BASE_CANONICAL: &str = "\
---
harness: claude
model: opus
may_set:
- open
take:
- queue:
  - q
  priority:
  - 1
  - 2
---
Old body.
";

enum Expect {
    /// These bytes; an agent file also parses back to what `same_as` parses to.
    Bytes(&'static str),
    Unchanged,
    Refused(ResultCode),
}

struct Row {
    label: &'static str,
    base: Option<&'static str>,
    write: DefinitionWrite,
    path: &'static str,
    expect: Expect,
    same_as: Option<&'static str>,
}

fn row(
    label: &'static str,
    base: Option<&'static str>,
    write: DefinitionWrite,
    expect: Expect,
) -> Row {
    let path = match &write {
        DefinitionWrite::QueueAdd { .. } | DefinitionWrite::QueueSave { .. } => WORKFLOW_PATH,
        _ => ".manyhands/factory/agents/coder.md",
    };
    Row {
        label,
        base,
        write,
        path,
        expect,
        same_as: None,
    }
}

/// Marks the row labelled with `prefix` as parsing to the same definition as
/// `text`.
fn same_as(rows: &mut [Row], prefix: &str, text: &'static str) {
    let row = rows
        .iter_mut()
        .find(|row| row.label.starts_with(prefix))
        .expect("a row with that label");
    row.same_as = Some(text);
}

fn rows() -> Vec<Row> {
    let full_take = TakeInput {
        queue: Some(text(&["q"])),
        status: Some(text(&["open"])),
        ticket_type: Some(text(&["bug"])),
        project: Some(text(&["p"])),
        team: Some(text(&["t"])),
        assignee: Some(text(&["Alice <a@x.io>"])),
        priority: Some(vec![0, 3]),
        readiness: Some("ready".into()),
        metadata: Some(vec![
            MetadataPair {
                key: "wave".into(),
                value: MetadataValue::Text("07".into()),
            },
            MetadataPair {
                key: "n".into(),
                value: MetadataValue::Integer(5),
            },
            MetadataPair {
                key: "flag".into(),
                value: MetadataValue::Boolean(true),
            },
        ]),
        person_commented_since: Some(true),
        changed_since: Some("reviewer".into()),
        ..TakeInput::default()
    };
    let unassigned = TakeInput {
        no_assignee: Some(true),
        ..TakeInput::default()
    };
    let mut rows = vec![
        // queue add
        row(
            "queue add: after the last table, the rest byte for byte",
            Some(WORKFLOW),
            queue_add("c", "Carol <c@x.io>"),
            Expect::Bytes(
                "statuses = [\"open\", \"review\"] # the statuses\n\
approval = \"review\"\n\n# the queues\n[[queue]]\nname = \"a\"\nowner = \"Alice <a@x.io>\" # keep me\n\n\
[[queue]]\nname = \"b\"\nowner = \"Bob <b@x.io>\"\n\n[[queue]]\nname = \"c\"\nowner = \"Carol <c@x.io>\"\n\n\
[actions]\nopen = \"notify\"\n",
            ),
        ),
        row(
            "queue add: CRLF file, last line without a line ending",
            Some("[[queue]]\r\nname = \"a\"\r\nowner = \"Alice <a@x.io>\""),
            queue_add("c", "Ca\"rol <c@x.io>"),
            Expect::Bytes(
                "[[queue]]\r\nname = \"a\"\r\nowner = \"Alice <a@x.io>\"\r\n\r\n[[queue]]\r\nname = \"c\"\r\nowner = 'Ca\"rol <c@x.io>'\r\n",
            ),
        ),
        row(
            "queue save: a table without an owner gets one after its last line",
            Some("[[queue]]\nname = \"a\"\n\n[[queue]]\nname = \"b\"\nowner = \"Bob <b@x.io>\"\n"),
            queue_save("a", "Zed <z@x.io>"),
            Expect::Bytes(
                "[[queue]]\nname = \"a\"\nowner = \"Zed <z@x.io>\"\n\n[[queue]]\nname = \"b\"\nowner = \"Bob <b@x.io>\"\n",
            ),
        ),
        row(
            "queue add: an empty workflow, no leading blank line",
            Some(""),
            queue_add("c", "Carol <c@x.io>"),
            Expect::Bytes("[[queue]]\nname = \"c\"\nowner = \"Carol <c@x.io>\"\n"),
        ),
        row(
            "queue add: LF file, last line without a line ending",
            Some("[[queue]]\nname = \"a\"\nowner = \"Alice <a@x.io>\""),
            queue_add("c", "Carol <c@x.io>"),
            Expect::Bytes(
                "[[queue]]\nname = \"a\"\nowner = \"Alice <a@x.io>\"\n\n[[queue]]\nname = \"c\"\nowner = \"Carol <c@x.io>\"\n",
            ),
        ),
        row(
            "queue add: a multi-line value in the last queue",
            Some("[[queue]]\nname = \"a\"\nowner = \"\"\"\nAlice <a@x.io>\"\"\"\n"),
            queue_add("c", "Carol <c@x.io>"),
            Expect::Bytes(
                "[[queue]]\nname = \"a\"\nowner = \"\"\"\nAlice <a@x.io>\"\"\"\n\n[[queue]]\nname = \"c\"\nowner = \"Carol <c@x.io>\"\n",
            ),
        ),
        row(
            "queue save: a multi-line value in the last queue",
            Some("[[queue]]\nname = \"a\"\nowner = \"\"\"\nAlice <a@x.io>\"\"\"\n# end\n"),
            queue_save("a", "Zed <z@x.io>"),
            Expect::Bytes("[[queue]]\nname = \"a\"\nowner = \"Zed <z@x.io>\"\n# end\n"),
        ),
        row(
            "queue add: a comment line after the last owner stays below the new table",
            Some("[[queue]]\nname = \"a\"\nowner = \"Alice <a@x.io>\"\n# the end\n"),
            queue_add("c", "Carol <c@x.io>"),
            Expect::Bytes(
                "[[queue]]\nname = \"a\"\nowner = \"Alice <a@x.io>\"\n\n[[queue]]\nname = \"c\"\nowner = \"Carol <c@x.io>\"\n# the end\n",
            ),
        ),
        row(
            "queue add: an empty last queue table",
            Some("[[queue]]\nname = \"a\"\nowner = \"Alice <a@x.io>\"\n\n[[queue]]\n"),
            queue_add("c", "Carol <c@x.io>"),
            Expect::Refused(ResultCode::InvalidInput),
        ),
        row(
            "queue add: a queue table with a sub-table",
            Some("[[queue]]\nname = \"a\"\nowner = \"Alice <a@x.io>\"\n[queue.extra]\nx = 1\n"),
            queue_add("c", "Carol <c@x.io>"),
            Expect::Refused(ResultCode::InvalidInput),
        ),
        row(
            "queue add: a queue table with an array of tables",
            Some("[[queue]]\nname = \"a\"\nowner = \"Alice <a@x.io>\"\n[[queue.extra]]\nx = 1\n"),
            queue_add("c", "Carol <c@x.io>"),
            Expect::Refused(ResultCode::InvalidInput),
        ),
        row(
            "queue save: a queue table with another key",
            Some("[[queue]]\nname = \"a\"\nowner = \"Alice <a@x.io>\"\nnote = \"x\"\n"),
            queue_save("a", "Zed <z@x.io>"),
            Expect::Refused(ResultCode::InvalidInput),
        ),
        row(
            "queue add: an empty queue name",
            Some(WORKFLOW),
            queue_add("", "Carol <c@x.io>"),
            Expect::Refused(ResultCode::InvalidInput),
        ),
        row(
            "queue add: an owner that is not an identity",
            Some(WORKFLOW),
            queue_add("c", "carol"),
            Expect::Refused(ResultCode::InvalidInput),
        ),
        row(
            "queue save: an owner that is not an identity",
            Some(WORKFLOW),
            queue_save("a", "zed"),
            Expect::Refused(ResultCode::InvalidInput),
        ),
        row(
            "queue add: a workflow with no queue gets its first",
            Some("statuses = [\"open\"]\napproval = \"open\"\n"),
            queue_add("c", "Carol <c@x.io>"),
            Expect::Bytes(
                "statuses = [\"open\"]\napproval = \"open\"\n\n[[queue]]\nname = \"c\"\nowner = \"Carol <c@x.io>\"\n",
            ),
        ),
        row(
            "queue add: same name and owner",
            Some(WORKFLOW),
            queue_add("b", "Bob <b@x.io>"),
            Expect::Unchanged,
        ),
        row(
            "queue add: same name, another owner",
            Some(WORKFLOW),
            queue_add("b", "Carol <c@x.io>"),
            Expect::Refused(ResultCode::OccupiedPath),
        ),
        row(
            "queue add: queues as an inline array",
            Some("queue = [{name = \"a\", owner = \"Alice <a@x.io>\"}]\n"),
            queue_add("c", "Carol <c@x.io>"),
            Expect::Refused(ResultCode::InvalidInput),
        ),
        row(
            "queue add: queue as a plain table",
            Some("[queue]\nname = \"a\"\n"),
            queue_add("c", "Carol <c@x.io>"),
            Expect::Refused(ResultCode::InvalidInput),
        ),
        row(
            "queue add: not TOML",
            Some("statuses = [\n"),
            queue_add("c", "Carol <c@x.io>"),
            Expect::Refused(ResultCode::InvalidInput),
        ),
        row(
            "queue add: no workflow",
            None,
            queue_add("c", "Carol <c@x.io>"),
            Expect::Refused(ResultCode::PathNotFound),
        ),
        // queue save
        row(
            "queue save: one owner, its trailing comment kept",
            Some(WORKFLOW),
            queue_save("a", "Zed <z@x.io>"),
            Expect::Bytes(
                "statuses = [\"open\", \"review\"] # the statuses\n\
approval = \"review\"\n\n# the queues\n[[queue]]\nname = \"a\"\nowner = \"Zed <z@x.io>\" # keep me\n\n\
[[queue]]\nname = \"b\"\nowner = \"Bob <b@x.io>\"\n\n[actions]\nopen = \"notify\"\n",
            ),
        ),
        row(
            "queue save: CRLF lines stay",
            Some("[[queue]]\r\nname = \"a\"\r\nowner = \"Alice <a@x.io>\"  # c\r\n"),
            queue_save("a", "Zed <z@x.io>"),
            Expect::Bytes("[[queue]]\r\nname = \"a\"\r\nowner = \"Zed <z@x.io>\"  # c\r\n"),
        ),
        row(
            "queue save: same owner",
            Some(WORKFLOW),
            queue_save("a", "Alice <a@x.io>"),
            Expect::Unchanged,
        ),
        row(
            "queue save: absent queue",
            Some(WORKFLOW),
            queue_save("nope", "Zed <z@x.io>"),
            Expect::Refused(ResultCode::PathNotFound),
        ),
        row(
            "queue save: queues as an inline array",
            Some("queue = [{name = \"a\", owner = \"Alice <a@x.io>\"}]\n"),
            queue_save("a", "Zed <z@x.io>"),
            Expect::Refused(ResultCode::InvalidInput),
        ),
        row(
            "queue save: no workflow",
            None,
            queue_save("a", "Zed <z@x.io>"),
            Expect::Refused(ResultCode::PathNotFound),
        ),
        // agent add
        row(
            "agent add: every member, in the canonical order",
            None,
            agent_add(
                Some("opus"),
                Some(&["open", "waiting"]),
                vec![full_take, unassigned],
            ),
            Expect::Bytes(
                "---
harness: claude
model: opus
may_set:
- open
- waiting
take:
- queue:
  - q
  status:
  - open
  type:
  - bug
  project:
  - p
  team:
  - t
  assignee:
  - Alice <a@x.io>
  priority:
  - 0
  - 3
  readiness: ready
  metadata:
    wave: '07'
    n: 5
    flag: true
  person_commented_since: true
  changed_since: reviewer
- no_assignee: true
---
Work on {ticket}.

  Indented, no trailing newline",
            ),
        ),
        row(
            "agent add: model and may_set left out when absent",
            None,
            agent_add(None, None, vec![queue_take(&["q"])]),
            Expect::Bytes(
                "---\nharness: claude\ntake:\n- queue:\n  - q\n---\nWork on {ticket}.\n\n  Indented, no trailing newline",
            ),
        ),
        row(
            "agent add: a name that climbs out of agents",
            None,
            named("../x"),
            Expect::Refused(ResultCode::InvalidInput),
        ),
        row(
            "agent add: a name with a slash",
            None,
            named("a/b"),
            Expect::Refused(ResultCode::InvalidInput),
        ),
        row(
            "agent add: a name in capitals",
            None,
            named("A"),
            Expect::Refused(ResultCode::InvalidInput),
        ),
        row(
            "agent add: an empty name",
            None,
            named(""),
            Expect::Refused(ResultCode::InvalidInput),
        ),
        row(
            "agent save: a name that climbs out of agents",
            Some(AGENT_BASE),
            DefinitionWrite::AgentSave {
                name: "../x".into(),
                observation: "x".into(),
                patch: AgentPatch::default(),
            },
            Expect::Refused(ResultCode::InvalidInput),
        ),
        row(
            "agent add: the same file again",
            Some(
                "---\nharness: claude\ntake:\n- queue:\n  - q\n---\nWork on {ticket}.\n\n  Indented, no trailing newline",
            ),
            agent_add(None, None, vec![queue_take(&["q"])]),
            Expect::Unchanged,
        ),
        row(
            "agent add: another file there",
            Some(AGENT_BASE),
            agent_add(None, None, vec![queue_take(&["q"])]),
            Expect::Refused(ResultCode::OccupiedPath),
        ),
        // agent save
        row(
            "agent save: harness only, the rest as the file has it, canonical",
            Some(AGENT_BASE),
            agent_save(AgentPatch {
                harness: Some("codex".into()),
                ..AgentPatch::default()
            }),
            Expect::Bytes(
                "---\nharness: codex\nmodel: opus\nmay_set:\n- open\ntake:\n- queue:\n  - q\n  priority:\n  - 1\n  - 2\n---\nOld body.\n",
            ),
        ),
        row(
            "agent save: take and body",
            Some(AGENT_BASE),
            agent_save(AgentPatch {
                take: Some(vec![queue_take(&["r"])]),
                body: Some("New {ticket}\n".into()),
                ..AgentPatch::default()
            }),
            Expect::Bytes(
                "---\nharness: claude\nmodel: opus\nmay_set:\n- open\ntake:\n- queue:\n  - r\n---\nNew {ticket}\n",
            ),
        ),
        row(
            "agent save: model set",
            Some(AGENT_BASE),
            agent_save(AgentPatch {
                model: Some(Some("sonnet".into())),
                ..AgentPatch::default()
            }),
            Expect::Bytes(
                "---\nharness: claude\nmodel: sonnet\nmay_set:\n- open\ntake:\n- queue:\n  - q\n  priority:\n  - 1\n  - 2\n---\nOld body.\n",
            ),
        ),
        row(
            "agent save: null clears model and may_set",
            Some(AGENT_BASE),
            agent_save(AgentPatch {
                model: Some(None),
                may_set: Some(None),
                ..AgentPatch::default()
            }),
            Expect::Bytes(
                "---\nharness: claude\ntake:\n- queue:\n  - q\n  priority:\n  - 1\n  - 2\n---\nOld body.\n",
            ),
        ),
        row(
            "agent save: an empty may_set is kept as an empty list",
            Some(AGENT_BASE),
            agent_save(AgentPatch {
                may_set: Some(Some(Vec::new())),
                ..AgentPatch::default()
            }),
            Expect::Bytes(
                "---\nharness: claude\nmodel: opus\nmay_set: []\ntake:\n- queue:\n  - q\n  priority:\n  - 1\n  - 2\n---\nOld body.\n",
            ),
        ),
        row(
            "agent save: a canonical file, nothing patched",
            Some(AGENT_BASE_CANONICAL),
            agent_save(AgentPatch::default()),
            Expect::Unchanged,
        ),
        row(
            "agent save: CRLF body kept as given",
            Some("---\r\nharness: claude\r\ntake:\r\n- queue: [q]\r\n---\r\nBody\r\nlines\r\n"),
            agent_save(AgentPatch {
                harness: Some("codex".into()),
                ..AgentPatch::default()
            }),
            Expect::Bytes("---\nharness: codex\ntake:\n- queue:\n  - q\n---\nBody\r\nlines\r\n"),
        ),
        row(
            "agent save: a key a save would drop",
            Some("---\nharness: claude\nmanyhands_managed: true\ntake:\n- queue: [q]\n---\nb\n"),
            agent_save(AgentPatch::default()),
            Expect::Refused(ResultCode::InvalidInput),
        ),
        row(
            "agent save: a key that is not text",
            Some("---\nharness: claude\n1: x\ntake:\n- queue: [q]\n---\nb\n"),
            agent_save(AgentPatch::default()),
            Expect::Refused(ResultCode::InvalidInput),
        ),
        row(
            "agent add: a metadata key twice",
            None,
            agent_add(None, None, vec![twice()]),
            Expect::Refused(ResultCode::InvalidInput),
        ),
        row(
            "agent save: a metadata key twice",
            Some(AGENT_BASE),
            agent_save(AgentPatch {
                take: Some(vec![queue_take(&["q"]), twice()]),
                ..AgentPatch::default()
            }),
            Expect::Refused(ResultCode::InvalidInput),
        ),
        row(
            "agent save: no file",
            None,
            agent_save(AgentPatch::default()),
            Expect::Refused(ResultCode::PathNotFound),
        ),
        row(
            "agent save: no front matter",
            Some("just a body\n"),
            agent_save(AgentPatch::default()),
            Expect::Refused(ResultCode::InvalidInput),
        ),
        row(
            "agent save: front matter never closed",
            Some("---\nharness: claude\n"),
            agent_save(AgentPatch::default()),
            Expect::Refused(ResultCode::InvalidInput),
        ),
        row(
            "agent save: front matter that is not YAML",
            Some("---\nharness: [\n---\nbody\n"),
            agent_save(AgentPatch::default()),
            Expect::Refused(ResultCode::InvalidInput),
        ),
        row(
            "agent save: front matter that is not a mapping",
            Some("---\n- harness\n---\nbody\n"),
            agent_save(AgentPatch::default()),
            Expect::Refused(ResultCode::InvalidInput),
        ),
    ];
    // An agent file written parses back to the definition of the same file
    // written another way.
    same_as(
        &mut rows,
        "agent add: every member",
        concat!(
            "---\nharness: claude\nmodel: opus\nmay_set: [open, waiting]\ntake:\n",
            "  - {queue: [q], status: [open], type: [bug], project: [p], team: [t],\n",
            "     assignee: ['Alice <a@x.io>'], priority: [0, 3], readiness: ready,\n",
            "     metadata: {wave: \"07\", n: 5, flag: true},\n",
            "     person_commented_since: true, changed_since: reviewer}\n",
            "  - {no_assignee: true}\n---\n",
            "Work on {ticket}.\n\n  Indented, no trailing newline",
        ),
    );
    same_as(
        &mut rows,
        "agent add: model and may_set",
        "---\ntake: [{queue: [q]}]\nharness: claude\n---\nWork on {ticket}.\n\n  Indented, no trailing newline",
    );
    rows
}

#[test]
fn every_write_produces_its_bytes_or_refusal() {
    let mut failures = Vec::new();
    for row in rows() {
        let label = row.label;
        match definition_path(&row.write) {
            Ok(path) if path == row.path => {}
            Err(refusal) if matches!(row.expect, Expect::Refused(code) if code == refusal.code) => {
            }
            other => failures.push(format!("{label}: path {other:?}")),
        }
        let got = apply_definition_write(row.base.map(str::as_bytes), &row.write);
        match (&row.expect, got) {
            (Expect::Unchanged, Ok(WriteResult::Unchanged)) => {}
            (Expect::Refused(code), Err(refusal)) if refusal.code == *code => {}
            (Expect::Bytes(want), Ok(WriteResult::Bytes(bytes))) => {
                if bytes != want.as_bytes() {
                    failures.push(format!(
                        "{label}: wrong bytes\n--- got\n{}\n--- want\n{want}",
                        String::from_utf8_lossy(&bytes)
                    ));
                } else if let Some(same_as) = row.same_as {
                    let written = parse_agent(row.path, &String::from_utf8(bytes).unwrap());
                    let other = parse_agent(row.path, same_as);
                    if written.is_err() || written != other {
                        failures.push(format!("{label}: parses to {written:?}, not {other:?}"));
                    }
                }
            }
            (_, got) => failures.push(format!("{label}: got {got:?}")),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}
