//! This project's own factory definitions (Cycle 08, K-7), read from the
//! committed files as one set.

use std::path::Path;

use super::read_tests::{REGULAR, commit};
use super::{Action, AgentDefinition, PromptValues, Workflow, read_definition_tree};
use crate::repository::{PresenceFilter, ReadinessFilter};

/// A take alternative: queues, statuses, and whether it waits for a person.
type Take = (Vec<String>, Vec<String>, bool);
/// A K-7 agent row: name, harness, model, `may_set` and takes.
type Row<'a> = (&'a str, &'a str, &'a str, &'a [&'a str], Vec<Take>);

const ROOT: &str = env!("CARGO_MANIFEST_DIR");

fn read(path: &str) -> Vec<u8> {
    std::fs::read(Path::new(ROOT).join(path)).unwrap_or_else(|error| panic!("{path}: {error}"))
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| (*item).to_owned()).collect()
}

/// One alternative of an agent's `take`: its queues, statuses and whether it
/// waits for a person's comment.
fn takes(agent: &AgentDefinition) -> Vec<Take> {
    agent
        .take
        .iter()
        .map(|alternative| {
            let PresenceFilter::AnyOf(queues) = &alternative.filter.queue else {
                panic!("{}: a take without queues", agent.name);
            };
            assert_eq!(
                alternative.filter.readiness,
                Some(ReadinessFilter::Ready),
                "{}",
                agent.name
            );
            assert_eq!(alternative.changed_since, None, "{}", agent.name);
            (
                queues.clone(),
                alternative.filter.status.clone(),
                alternative.person_commented_since,
            )
        })
        .collect()
}

#[test]
fn this_projects_definitions() {
    let paths = [
        ".manyhands/factory/workflow.toml",
        ".manyhands/factory/agents/implementer.md",
        ".manyhands/factory/agents/reviewer.md",
        ".manyhands/factory/agents/closer.md",
    ];
    let files: Vec<_> = paths
        .iter()
        .map(|path| (*path, REGULAR, read(path)))
        .collect();
    let (_directory, repository, oid) = commit(&files);
    let tree = repository.find_commit(oid).unwrap().tree().unwrap();
    let set = read_definition_tree(&repository, &tree)
        .unwrap()
        .expect("the factory directory");

    assert!(set.is_valid(), "{:?}", set.problems);
    assert_eq!(set.files.len(), 4);
    assert!(set.files.iter().all(|file| file.digest.is_some()));

    // K-7's workflow table.
    let Some(Ok(workflow)) = &set.workflow else {
        panic!("the workflow does not parse: {:?}", set.workflow);
    };
    let Workflow {
        statuses,
        approval,
        reserved_statuses,
        reserved_fields,
        serves,
        queues,
        actions,
    } = workflow;
    assert_eq!(
        statuses,
        &strings(&[
            "open",
            "implementing",
            "waiting",
            "review_ready",
            "changes_requested",
            "review_passed",
            "merge_approved",
            "done",
        ])
    );
    assert_eq!(approval, "merge_approved");
    assert!(reserved_statuses.is_empty());
    assert_eq!(reserved_fields, &strings(&["priority"]));
    assert!(serves.is_empty());
    assert_eq!(queues.len(), 1);
    assert_eq!(queues[0].name, "implementation");
    assert_eq!(queues[0].owner, "Vince Hodges <vince@imbas.ca>");
    assert_eq!(actions.len(), 3);
    assert_eq!(actions["waiting"], Action::Notify);
    assert_eq!(actions["review_passed"], Action::Notify);
    assert_eq!(actions["done"], Action::Close);

    // K-7's agent table.
    assert_eq!(set.agents.len(), 3);
    assert!(
        set.agents.iter().all(|entry| entry.is_valid()),
        "{:?}",
        set.agents
    );
    let agent = |name: &str| {
        set.agents
            .iter()
            .find(|entry| entry.name == name)
            .and_then(|entry| entry.parsed.as_ref().ok())
            .unwrap_or_else(|| panic!("no valid agent {name}"))
    };
    let queue = strings(&["implementation"]);
    let rows: [Row<'_>; 3] = [
        (
            "implementer",
            "claude",
            "sonnet",
            &["implementing", "waiting", "review_ready"],
            vec![
                (
                    queue.clone(),
                    strings(&["open", "implementing", "changes_requested"]),
                    false,
                ),
                (queue.clone(), strings(&["waiting"]), true),
            ],
        ),
        (
            "reviewer",
            "opencode",
            "openai/gpt-6.1-sol",
            &["review_passed", "changes_requested"],
            vec![(queue.clone(), strings(&["review_ready"]), false)],
        ),
        (
            "closer",
            "claude",
            "sonnet",
            &["done", "changes_requested"],
            vec![(queue.clone(), strings(&["merge_approved"]), false)],
        ),
    ];
    for (name, harness, model, may_set, expected) in rows {
        let definition = agent(name);
        assert_eq!(definition.harness, harness, "{name}");
        assert_eq!(definition.model.as_deref(), Some(model), "{name}");
        assert_eq!(definition.may_set, strings(may_set), "{name}");
        // Only the implementer marks a ticket it takes (vh-w4cqb, vh-7dmf7).
        assert_eq!(
            definition.take_status.as_deref(),
            (name == "implementer").then_some("implementing"),
            "{name}"
        );
        assert_eq!(takes(definition), expected, "{name}");

        // The parser does not check a take's queue; every one is the
        // workflow's, and every status of it and of `may_set` too.
        for (take_queues, take_statuses, _) in takes(definition) {
            for take_queue in take_queues {
                assert!(queues.iter().any(|q| q.name == take_queue), "{name}");
            }
            for status in take_statuses {
                assert!(statuses.contains(&status), "{name}: {status}");
            }
        }
        for status in &definition.may_set {
            assert!(statuses.contains(status), "{name}: {status}");
            assert!(!workflow.is_reserved_status(status), "{name}: {status}");
        }

        // Each prompt names the role, the ticket, the worktree, AGENTS.md,
        // the skill's section and the signature line (K-7, R-12, R-14).
        let prompt = definition.prompt.render(&PromptValues {
            ticket: "TICKET-ID".to_owned(),
            slug: "SLUG-1".to_owned(),
            title: "TITLE TEXT".to_owned(),
            repo: "REPO-NAME".to_owned(),
            worktree: "/WORKTREE/PATH".to_owned(),
            agent: "AGENT-NAME".to_owned(),
            worker: "WORKER-NAME".to_owned(),
        });
        for expected in [
            format!("You are the {name}"),
            format!("as the {name}"),
            "TICKET-ID".to_owned(),
            "SLUG-1".to_owned(),
            "TITLE TEXT".to_owned(),
            "REPO-NAME".to_owned(),
            "/WORKTREE/PATH".to_owned(),
            "AGENTS.md".to_owned(),
            ".agents/skills/working-on-a-ticket/SKILL.md".to_owned(),
            "\"Factory mode\"".to_owned(),
            format!("the line: — {name}, AGENT-NAME, WORKER-NAME"),
        ] {
            assert!(prompt.contains(&expected), "{name}: {expected}");
        }
    }

    // The section the prompts name exists.
    let skill = String::from_utf8(read(".agents/skills/working-on-a-ticket/SKILL.md")).unwrap();
    assert!(
        skill.lines().any(|line| line == "## Factory mode"),
        "the skill has no \"Factory mode\" section"
    );
}
