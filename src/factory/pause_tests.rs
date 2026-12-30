use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use time::OffsetDateTime;

use super::paths::{is_definition_hidden, is_format};
use super::read_tests::{REGULAR, commit};
use super::{
    AGENTS_DIRECTORY, AgentDefinition, ApprovedCoverage, CloneState, DefinitionDigest,
    DefinitionSet, FactoryConfig, PauseInput, PauseReason, PriorState, RegisteredSet,
    RepositoryFacts, RepositoryRecord, RepositoryUrl, Serving, SkipReason, WORKFLOW_PATH,
    WaitingChange, WaitingFile, governance, parse_agent, parse_factory_config, read_definition_set,
    serving,
};
#[cfg(unix)]
use super::{HarnessSpec, runnable_harnesses};
use crate::results::ResultCode;

const WORKFLOW: &str =
    "statuses = [\"open\", \"review_ready\", \"merge_approved\"]\napproval = \"merge_approved\"\n";
const AGENT: &str = "---\nharness: claude\ntake:\n  - queue: [q]\n---\nWork on {ticket}.\n";

type Waiting = BTreeMap<RepositoryUrl, Vec<WaitingFile>>;

fn url(name: &str) -> RepositoryUrl {
    RepositoryUrl::parse(&format!("git@example.com:org/{name}.git")).unwrap()
}

fn root(name: &str) -> PathBuf {
    PathBuf::from(format!("/factory/{name}"))
}

/// A `factory.toml` listing `repositories` and two agents, each with a worker.
fn config(repositories: &[&str]) -> FactoryConfig {
    let mut text = String::from("operator = \"Ada Lovelace <ada@example.com>\"\n");
    for name in repositories {
        text += &format!(
            "[[repository]]\nname = \"{name}\"\nurl = \"git@example.com:org/{name}.git\"\n"
        );
    }
    text += "[agents.implementer]\nworkers = [\"Ada\"]\n[agents.reviewer]\nworkers = [\"Grace\"]\n";
    parse_factory_config(&text).expect("a valid file")
}

/// The set a tip with this workflow (none for no workflow file) and these
/// agent files would read as, through Git.
fn read_set(workflow: Option<&str>, agents: &[(&str, &str)]) -> DefinitionSet {
    let mut files: Vec<(String, i32, Vec<u8>)> = Vec::new();
    if let Some(workflow) = workflow {
        files.push((
            WORKFLOW_PATH.to_owned(),
            REGULAR,
            workflow.as_bytes().to_vec(),
        ));
    }
    for (name, text) in agents {
        files.push((
            format!("{AGENTS_DIRECTORY}/{name}.md"),
            REGULAR,
            text.as_bytes().to_vec(),
        ));
    }
    let entries: Vec<(&str, i32, Vec<u8>)> = files
        .iter()
        .map(|(path, mode, bytes)| (path.as_str(), *mode, bytes.clone()))
        .collect();
    let (_directory, repository, oid) = commit(&entries);
    read_definition_set(&repository, oid)
        .unwrap()
        .expect("a set")
}

/// A set whose workflow serves `serves` and that defines the two agents.
fn full_set(serves: &[&str]) -> DefinitionSet {
    let list: Vec<String> = serves
        .iter()
        .map(|name| format!("{:?}", url_text(name)))
        .collect();
    let workflow = format!("{WORKFLOW}serves = [{}]\n", list.join(", "));
    read_set(
        Some(&workflow),
        &[("implementer", AGENT), ("reviewer", AGENT)],
    )
}

fn url_text(name: &str) -> String {
    format!("git@example.com:org/{name}.git")
}

fn registered(name: &str, set: Result<Option<DefinitionSet>, ResultCode>) -> RegisteredSet {
    RegisteredSet {
        root: root(name),
        url: Some(url(name)),
        pull_request: false,
        tip_exists: true,
        has_configuration: true,
        set,
    }
}

fn record(name: &str) -> RepositoryRecord {
    let at = OffsetDateTime::from_unix_timestamp(1_800_000_000).unwrap();
    RepositoryRecord {
        source: url(name),
        name: name.to_owned(),
        root: root(name).to_string_lossy().into_owned(),
        registered_at: at,
        set_up_at: Some(at),
        baseline: Some(1),
        ci_confirmed_at: Some(at),
        ci_confirmed_by: Some("Ada Lovelace".to_owned()),
    }
}

fn facts(name: &str) -> RepositoryFacts {
    RepositoryFacts {
        name: name.to_owned(),
        source: url(name),
        root: root(name),
        clone: CloneState::Present,
        registered: true,
        record: Some(record(name)),
        pull_request: false,
        last_poll: Some("ok".to_owned()),
    }
}

fn waiting_file(source: &str, path: &str) -> WaitingFile {
    WaitingFile {
        source: url(source),
        path: path.to_owned(),
        digest: DefinitionDigest::of(path.as_bytes()),
        approved: None,
        change: WaitingChange::Added,
        diff: String::new(),
        prior: PriorState::Absent,
    }
}

fn agent_path(name: &str) -> String {
    format!("{AGENTS_DIRECTORY}/{name}.md")
}

fn definition(name: &str) -> AgentDefinition {
    parse_agent(&agent_path(name), AGENT).expect("a valid agent")
}

/// What `serving` answers over `config`, these facts and registrations, with
/// governance read as the dispatcher reads it, and no check of harnesses.
fn served(
    config: &FactoryConfig,
    repositories: &[RepositoryFacts],
    sets: &[RegisteredSet],
    approved: &ApprovedCoverage,
    waiting: &Waiting,
) -> Serving {
    served_with(config, repositories, sets, approved, waiting, None)
}

/// [`served`] with the harnesses the machine can run.
fn served_with(
    config: &FactoryConfig,
    repositories: &[RepositoryFacts],
    sets: &[RegisteredSet],
    approved: &ApprovedCoverage,
    waiting: &Waiting,
    harnesses: Option<&BTreeSet<String>>,
) -> Serving {
    served_refused(
        config,
        repositories,
        sets,
        approved,
        waiting,
        harnesses,
        &BTreeSet::new(),
    )
}

/// [`served_with`] with the harnesses whose login the provider refused.
fn served_refused(
    config: &FactoryConfig,
    repositories: &[RepositoryFacts],
    sets: &[RegisteredSet],
    approved: &ApprovedCoverage,
    waiting: &Waiting,
    harnesses: Option<&BTreeSet<String>>,
    refused: &BTreeSet<String>,
) -> Serving {
    let governed = governance(sets, Some(approved));
    serving(&PauseInput {
        config,
        repositories,
        sets,
        governance: &governed,
        waiting,
        harnesses,
        refused,
    })
}

/// The expected answer: the skipped, the paused as (agent, repository,
/// reason) and the serves as (agent, repositories).
fn expect(
    skipped: &[(&str, SkipReason)],
    paused: &[(&str, &str, PauseReason)],
    serves: &[(&str, &[&str])],
) -> Serving {
    Serving {
        skipped: skipped
            .iter()
            .map(|(name, reason)| ((*name).to_owned(), *reason))
            .collect(),
        paused: paused
            .iter()
            .map(|(agent, name, reason)| (((*agent).to_owned(), (*name).to_owned()), *reason))
            .collect(),
        serves: serves
            .iter()
            .map(|(agent, names)| {
                (
                    (*agent).to_owned(),
                    names
                        .iter()
                        .map(|name| ((*name).to_owned(), definition(agent)))
                        .collect(),
                )
            })
            .collect(),
    }
}

/// Both agents paused for `name`, for one reason.
fn both(name: &'static str, reason: PauseReason) -> [(&'static str, &'static str, PauseReason); 2] {
    [("implementer", name, reason), ("reviewer", name, reason)]
}

/// One row: its label, what it gives and what it must give.
struct Row {
    label: &'static str,
    got: Serving,
    want: Serving,
}

/// A serving without the definitions, which each row's agents share.
fn brief(serving: &Serving) -> String {
    let paused: Vec<String> = serving
        .paused
        .iter()
        .map(|((agent, name), reason)| format!("{agent}@{name}={}", reason.as_str()))
        .collect();
    let skipped: Vec<String> = serving
        .skipped
        .iter()
        .map(|(name, reason)| format!("{name}={}", reason.as_str()))
        .collect();
    let serves: Vec<String> = serving
        .serves
        .iter()
        .map(|(agent, found)| {
            let names: Vec<&str> = found.iter().map(|(name, _)| name.as_str()).collect();
            format!("{agent}->{}", names.join("+"))
        })
        .collect();
    format!(
        "skipped [{}] paused [{}] serves [{}]",
        skipped.join(", "),
        paused.join(", "),
        serves.join(", ")
    )
}

fn failures(rows: Vec<Row>) -> Vec<String> {
    rows.into_iter()
        .filter(|row| row.got != row.want)
        .map(|row| {
            format!(
                "{}\n  got  {}\n  want {}",
                row.label,
                brief(&row.got),
                brief(&row.want)
            )
        })
        .collect()
}

fn check(rows: Vec<Row>) {
    let wrong = failures(rows);
    assert!(
        wrong.is_empty(),
        "{} rows wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

/// `alpha` governs itself, with the full set.
fn alone(change: impl FnOnce(&mut RepositoryFacts)) -> Serving {
    let mut one = facts("alpha");
    change(&mut one);
    served(
        &config(&["alpha"]),
        &[one],
        &[registered("alpha", Ok(Some(full_set(&[]))))],
        &ApprovedCoverage::new(),
        &Waiting::new(),
    )
}

#[test]
fn skips_and_pauses() {
    let none = ApprovedCoverage::new();
    let unwaiting = Waiting::new();
    let mut rows = Vec::new();

    // One row per skip reason, then the order of the reasons.
    let skipped = |reason| expect(&[("alpha", reason)], &[], &[]);
    rows.push(Row {
        label: "a repository with nothing wrong serves both agents",
        got: alone(|_| {}),
        want: expect(
            &[],
            &[],
            &[("implementer", &["alpha"]), ("reviewer", &["alpha"])],
        ),
    });
    rows.push(Row {
        label: "clone_missing",
        got: alone(|facts| facts.clone = CloneState::Missing),
        want: skipped(SkipReason::CloneMissing),
    });
    rows.push(Row {
        label: "not_registered",
        got: alone(|facts| facts.registered = false),
        want: skipped(SkipReason::NotRegistered),
    });
    rows.push(Row {
        label: "clone_changed",
        got: alone(|facts| facts.clone = CloneState::Changed("the URL differs".to_owned())),
        want: skipped(SkipReason::CloneChanged),
    });
    rows.push(Row {
        label: "ci_unconfirmed",
        got: alone(|facts| facts.record.as_mut().unwrap().ci_confirmed_at = None),
        want: skipped(SkipReason::CiUnconfirmed),
    });
    rows.push(Row {
        label: "ci_unconfirmed for a repository with no record",
        got: alone(|facts| facts.record = None),
        want: skipped(SkipReason::CiUnconfirmed),
    });
    rows.push(Row {
        label: "not_set_up",
        got: alone(|facts| {
            let record = facts.record.as_mut().unwrap();
            record.set_up_at = None;
            record.baseline = None;
        }),
        want: skipped(SkipReason::NotSetUp),
    });
    rows.push(Row {
        label: "pull_request_mode",
        got: alone(|facts| facts.pull_request = true),
        want: skipped(SkipReason::PullRequestMode),
    });
    rows.push(Row {
        label: "recovery_required",
        got: alone(|facts| facts.last_poll = Some("recovery_required".to_owned())),
        want: skipped(SkipReason::RecoveryRequired),
    });
    rows.push(Row {
        label: "another poll code skips nothing",
        got: alone(|facts| facts.last_poll = Some("conflict_pending".to_owned())),
        want: expect(
            &[],
            &[],
            &[("implementer", &["alpha"]), ("reviewer", &["alpha"])],
        ),
    });
    rows.push(Row {
        label: "no poll yet skips nothing",
        got: alone(|facts| facts.last_poll = None),
        want: expect(
            &[],
            &[],
            &[("implementer", &["alpha"]), ("reviewer", &["alpha"])],
        ),
    });
    rows.push(Row {
        label: "ci_unconfirmed before not_set_up",
        got: alone(|facts| {
            let record = facts.record.as_mut().unwrap();
            record.ci_confirmed_at = None;
            record.set_up_at = None;
        }),
        want: skipped(SkipReason::CiUnconfirmed),
    });
    rows.push(Row {
        label: "every reason at once keeps clone_missing",
        got: alone(|facts| {
            facts.clone = CloneState::Missing;
            facts.registered = false;
            facts.record = None;
            facts.pull_request = true;
            facts.last_poll = Some("recovery_required".to_owned());
        }),
        want: skipped(SkipReason::CloneMissing),
    });
    rows.push(Row {
        label: "clone_changed before pull_request_mode and recovery_required",
        got: alone(|facts| {
            facts.clone = CloneState::Changed("shallow".to_owned());
            facts.pull_request = true;
            facts.last_poll = Some("recovery_required".to_owned());
        }),
        want: skipped(SkipReason::CloneChanged),
    });
    rows.push(Row {
        label: "pull_request_mode before recovery_required",
        got: alone(|facts| {
            facts.pull_request = true;
            facts.last_poll = Some("recovery_required".to_owned());
        }),
        want: skipped(SkipReason::PullRequestMode),
    });
    // A hub skipped for a reason other than its clone still governs: the
    // repository it serves is served.
    rows.push(Row {
        label: "a hub skipped for its CI rule still governs the repository it serves",
        got: served(
            &config(&["alpha", "beta"]),
            &[
                {
                    let mut one = facts("alpha");
                    one.record.as_mut().unwrap().ci_confirmed_at = None;
                    one
                },
                facts("beta"),
            ],
            &[
                registered("alpha", Ok(Some(full_set(&["beta"])))),
                registered("beta", Ok(None)),
            ],
            &none,
            &unwaiting,
        ),
        want: expect(
            &[("alpha", SkipReason::CiUnconfirmed)],
            &[],
            &[("implementer", &["beta"]), ("reviewer", &["beta"])],
        ),
    });
    // A hub skipped for its clone cannot be trusted to govern: unreadable.
    for (label, reason, change) in [
        (
            "a hub skipped as clone_changed pauses the repository it serves as unreadable",
            SkipReason::CloneChanged,
            (|facts: &mut RepositoryFacts| {
                facts.clone = CloneState::Changed("the URL differs".to_owned())
            }) as fn(&mut RepositoryFacts),
        ),
        (
            "a hub skipped as clone_missing pauses the repository it serves as unreadable",
            SkipReason::CloneMissing,
            |facts: &mut RepositoryFacts| facts.clone = CloneState::Missing,
        ),
        (
            "a hub skipped as not_registered pauses the repository it serves as unreadable",
            SkipReason::NotRegistered,
            |facts: &mut RepositoryFacts| facts.registered = false,
        ),
    ] {
        let mut hub = facts("alpha");
        change(&mut hub);
        rows.push(Row {
            label,
            got: served(
                &config(&["alpha", "beta"]),
                &[hub, facts("beta")],
                &[
                    registered("alpha", Ok(Some(full_set(&["beta"])))),
                    registered("beta", Ok(None)),
                ],
                &none,
                &unwaiting,
            ),
            want: expect(
                &[("alpha", reason)],
                &both("beta", PauseReason::Unreadable),
                &[],
            ),
        });
    }

    // Conflict: two sources cover gamma.
    rows.push(Row {
        label: "conflict",
        got: served(
            &config(&["alpha", "beta", "gamma"]),
            &[facts("alpha"), facts("beta"), facts("gamma")],
            &[
                registered("alpha", Ok(Some(full_set(&["gamma"])))),
                registered("beta", Ok(Some(full_set(&["gamma"])))),
                registered("gamma", Ok(None)),
            ],
            &none,
            &unwaiting,
        ),
        want: expect(
            &[],
            &both("gamma", PauseReason::Conflict),
            &[
                ("implementer", &["alpha", "beta"]),
                ("reviewer", &["alpha", "beta"]),
            ],
        ),
    });
    // Unreadable and incomplete: alpha's set could not be read, so beta's
    // governance is incomplete.
    rows.push(Row {
        label: "unreadable, and incomplete for the repository beside it",
        got: served(
            &config(&["alpha", "beta"]),
            &[facts("alpha"), facts("beta")],
            &[
                registered("alpha", Err(ResultCode::InvalidConfiguration)),
                registered("beta", Ok(Some(full_set(&[])))),
            ],
            &none,
            &unwaiting,
        ),
        want: expect(
            &[],
            &[
                both("alpha", PauseReason::Unreadable),
                both("beta", PauseReason::Incomplete),
            ]
            .concat(),
            &[],
        ),
    });
    rows.push(Row {
        label: "incomplete governance pauses a repository governed by none",
        got: served(
            &config(&["alpha", "beta"]),
            &[facts("alpha"), facts("beta")],
            &[
                registered("alpha", Err(ResultCode::InvalidConfiguration)),
                registered("beta", Ok(None)),
            ],
            &none,
            &unwaiting,
        ),
        want: expect(
            &[],
            &[
                both("alpha", PauseReason::Unreadable),
                both("beta", PauseReason::Incomplete),
            ]
            .concat(),
            &[],
        ),
    });
    // The hub in pull-request mode keeps its approved coverage and its
    // repositories wait; the hub itself is skipped.
    {
        let mut approved = ApprovedCoverage::new();
        approved.insert(url("alpha"), vec![url("beta")]);
        let mut hub = registered("alpha", Ok(Some(full_set(&[]))));
        hub.pull_request = true;
        let mut alpha = facts("alpha");
        alpha.pull_request = true;
        rows.push(Row {
            label: "hub_pull_request",
            got: served(
                &config(&["alpha", "beta"]),
                &[alpha, facts("beta")],
                &[hub, registered("beta", Ok(None))],
                &approved,
                &unwaiting,
            ),
            want: expect(
                &[("alpha", SkipReason::PullRequestMode)],
                &both("beta", PauseReason::HubPullRequest),
                &[],
            ),
        });
    }
    // A hub in pull-request mode with no set at its tip: both apply, and the
    // hub's mode comes first.
    {
        let mut approved = ApprovedCoverage::new();
        approved.insert(url("alpha"), vec![url("beta")]);
        let mut hub = registered("alpha", Ok(None));
        hub.pull_request = true;
        let mut alpha = facts("alpha");
        alpha.pull_request = true;
        rows.push(Row {
            label: "hub_pull_request before workflow_missing",
            got: served(
                &config(&["alpha", "beta"]),
                &[alpha, facts("beta")],
                &[hub, registered("beta", Ok(None))],
                &approved,
                &unwaiting,
            ),
            want: expect(
                &[("alpha", SkipReason::PullRequestMode)],
                &both("beta", PauseReason::HubPullRequest),
                &[],
            ),
        });
    }
    // An approval-only source: its approved workflow governs, its tip has no set.
    {
        let mut approved = ApprovedCoverage::new();
        approved.insert(url("alpha"), vec![url("beta")]);
        rows.push(Row {
            label: "workflow_missing for an approval-only source",
            got: served(
                &config(&["alpha", "beta"]),
                &[facts("alpha"), facts("beta")],
                &[registered("alpha", Ok(None)), registered("beta", Ok(None))],
                &approved,
                &unwaiting,
            ),
            want: expect(
                &[],
                &[
                    both("alpha", PauseReason::WorkflowMissing),
                    both("beta", PauseReason::WorkflowMissing),
                ]
                .concat(),
                &[],
            ),
        });
        rows.push(Row {
            label: "workflow_missing for a set of agents alone",
            got: served(
                &config(&["alpha"]),
                &[facts("alpha")],
                &[registered(
                    "alpha",
                    Ok(Some(read_set(None, &[("implementer", AGENT)]))),
                )],
                &approved,
                &unwaiting,
            ),
            want: expect(&[], &both("alpha", PauseReason::WorkflowMissing), &[]),
        });
    }
    rows.push(Row {
        label: "workflow_invalid",
        got: served(
            &config(&["alpha"]),
            &[facts("alpha")],
            &[registered(
                "alpha",
                Ok(Some(read_set(
                    Some("statuses = [\"open\"]\napproval = \"nope\"\n"),
                    &[("implementer", AGENT), ("reviewer", AGENT)],
                ))),
            )],
            &none,
            &unwaiting,
        ),
        want: expect(&[], &both("alpha", PauseReason::WorkflowInvalid), &[]),
    });
    rows.push(Row {
        label: "workflow_waiting pauses both agents, and comes before agent_invalid",
        got: served(
            &config(&["alpha"]),
            &[facts("alpha")],
            &[registered("alpha", Ok(Some(full_set(&[]))))],
            &none,
            &Waiting::from([(
                url("alpha"),
                vec![
                    waiting_file("alpha", WORKFLOW_PATH),
                    waiting_file("alpha", &agent_path("reviewer")),
                ],
            )]),
        ),
        want: expect(&[], &both("alpha", PauseReason::WorkflowWaiting), &[]),
    });
    rows.push(Row {
        label: "waiting files of a source that does not govern pause nothing",
        got: served(
            &config(&["alpha", "beta"]),
            &[facts("alpha"), facts("beta")],
            &[
                registered("alpha", Ok(Some(full_set(&["beta"])))),
                registered("beta", Ok(None)),
            ],
            &none,
            &Waiting::from([(url("beta"), vec![waiting_file("beta", WORKFLOW_PATH)])]),
        ),
        want: expect(
            &[],
            &[],
            &[
                ("implementer", &["alpha", "beta"]),
                ("reviewer", &["alpha", "beta"]),
            ],
        ),
    });
    // Agents.
    rows.push(Row {
        label: "agent_invalid pauses that agent only",
        got: served(
            &config(&["alpha"]),
            &[facts("alpha")],
            &[registered(
                "alpha",
                Ok(Some(read_set(
                    Some(WORKFLOW),
                    &[("implementer", AGENT), ("reviewer", "no front matter\n")],
                ))),
            )],
            &none,
            &unwaiting,
        ),
        want: expect(
            &[],
            &[("reviewer", "alpha", PauseReason::AgentInvalid)],
            &[("implementer", &["alpha"])],
        ),
    });
    rows.push(Row {
        label: "agent_waiting pauses that agent only, while the other serves",
        got: served(
            &config(&["alpha"]),
            &[facts("alpha")],
            &[registered("alpha", Ok(Some(full_set(&[]))))],
            &none,
            &Waiting::from([(
                url("alpha"),
                vec![waiting_file("alpha", &agent_path("implementer"))],
            )]),
        ),
        want: expect(
            &[],
            &[("implementer", "alpha", PauseReason::AgentWaiting)],
            &[("reviewer", &["alpha"])],
        ),
    });
    rows.push(Row {
        label: "an agent the set does not define neither serves nor is paused",
        got: served(
            &config(&["alpha"]),
            &[facts("alpha")],
            &[registered(
                "alpha",
                Ok(Some(read_set(Some(WORKFLOW), &[("implementer", AGENT)]))),
            )],
            &none,
            &unwaiting,
        ),
        want: expect(&[], &[], &[("implementer", &["alpha"])]),
    });
    rows.push(Row {
        label: "an agent of the set that factory.toml does not list serves nothing",
        got: served(
            &config(&["alpha"]),
            &[facts("alpha")],
            &[registered(
                "alpha",
                Ok(Some(read_set(
                    Some(WORKFLOW),
                    &[("implementer", AGENT), ("stranger", AGENT)],
                ))),
            )],
            &none,
            &unwaiting,
        ),
        want: expect(&[], &[], &[("implementer", &["alpha"])]),
    });
    // Governed by no source.
    rows.push(Row {
        label: "a repository governed by no source is served by no agent and not paused",
        got: served(
            &config(&["alpha", "beta"]),
            &[facts("alpha"), facts("beta")],
            &[
                registered("alpha", Ok(Some(full_set(&[])))),
                registered("beta", Ok(None)),
            ],
            &none,
            &unwaiting,
        ),
        want: expect(
            &[],
            &[],
            &[("implementer", &["alpha"]), ("reviewer", &["alpha"])],
        ),
    });
    // A hub that serves another repository: both are served, in factory.toml's order.
    rows.push(Row {
        label: "a hub and the repository it serves, in factory.toml's order",
        got: served(
            &config(&["beta", "alpha"]),
            &[facts("beta"), facts("alpha")],
            &[
                registered("beta", Ok(None)),
                registered("alpha", Ok(Some(full_set(&["beta"])))),
            ],
            &none,
            &unwaiting,
        ),
        want: expect(
            &[],
            &[],
            &[
                ("implementer", &["beta", "alpha"]),
                ("reviewer", &["beta", "alpha"]),
            ],
        ),
    });
    // The harnesses the machine can run (K-12): `None` checks nothing, and a
    // set pauses the agents whose harness it lacks, after the agent's own
    // reasons.
    let harnesses = |names: &[&str]| -> BTreeSet<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    };
    let with = |set: Option<&BTreeSet<String>>, waiting: &Waiting| {
        served_with(
            &config(&["alpha"]),
            &[facts("alpha")],
            &[registered("alpha", Ok(Some(full_set(&[]))))],
            &none,
            waiting,
            set,
        )
    };
    rows.push(Row {
        label: "no set pauses nothing, whatever the agents' harness",
        got: with(None, &unwaiting),
        want: expect(
            &[],
            &[],
            &[("implementer", &["alpha"]), ("reviewer", &["alpha"])],
        ),
    });
    rows.push(Row {
        label: "a set with the agents' harness pauses nothing",
        got: with(Some(&harnesses(&["claude", "codex"])), &unwaiting),
        want: expect(
            &[],
            &[],
            &[("implementer", &["alpha"]), ("reviewer", &["alpha"])],
        ),
    });
    rows.push(Row {
        label: "a set without the agents' harness pauses both: an unknown harness",
        got: with(Some(&harnesses(&["codex"])), &unwaiting),
        want: expect(&[], &both("alpha", PauseReason::HarnessUnavailable), &[]),
    });
    rows.push(Row {
        label: "an empty set pauses both",
        got: with(Some(&harnesses(&[])), &unwaiting),
        want: expect(&[], &both("alpha", PauseReason::HarnessUnavailable), &[]),
    });
    rows.push(Row {
        label: "the agent's own reasons come first",
        got: with(
            Some(&harnesses(&[])),
            &Waiting::from([(
                url("alpha"),
                vec![waiting_file("alpha", &agent_path("implementer"))],
            )]),
        ),
        want: expect(
            &[],
            &[
                ("implementer", "alpha", PauseReason::AgentWaiting),
                ("reviewer", "alpha", PauseReason::HarnessUnavailable),
            ],
            &[],
        ),
    });
    rows.push(Row {
        label: "a skipped repository is not paused for a harness",
        got: served_with(
            &config(&["alpha"]),
            &[{
                let mut facts = facts("alpha");
                facts.registered = false;
                facts
            }],
            &[registered("alpha", Ok(Some(full_set(&[]))))],
            &none,
            &unwaiting,
            Some(&harnesses(&[])),
        ),
        want: expect(&[("alpha", SkipReason::NotRegistered)], &[], &[]),
    });
    // A refused login pauses every agent of its harness, after the agent's own
    // reasons and a harness this machine cannot run.
    let refusing = |refused: &[&str], runnable: Option<&BTreeSet<String>>, waiting: &Waiting| {
        served_refused(
            &config(&["alpha"]),
            &[facts("alpha")],
            &[registered("alpha", Ok(Some(full_set(&[]))))],
            &none,
            waiting,
            runnable,
            &harnesses(refused),
        )
    };
    rows.push(Row {
        label: "a refused login pauses both agents of its harness",
        got: refusing(&["claude"], None, &unwaiting),
        want: expect(&[], &both("alpha", PauseReason::LoginRefused), &[]),
    });
    rows.push(Row {
        label: "another harness's refused login pauses nothing",
        got: refusing(&["codex"], None, &unwaiting),
        want: expect(
            &[],
            &[],
            &[("implementer", &["alpha"]), ("reviewer", &["alpha"])],
        ),
    });
    rows.push(Row {
        label: "an unavailable harness is paused as such, though its login was refused",
        got: refusing(&["claude"], Some(&harnesses(&[])), &unwaiting),
        want: expect(&[], &both("alpha", PauseReason::HarnessUnavailable), &[]),
    });
    rows.push(Row {
        label: "the agent's own reasons come before a refused login",
        got: refusing(
            &["claude"],
            None,
            &Waiting::from([(
                url("alpha"),
                vec![waiting_file("alpha", &agent_path("implementer"))],
            )]),
        ),
        want: expect(
            &[],
            &[
                ("implementer", "alpha", PauseReason::AgentWaiting),
                ("reviewer", "alpha", PauseReason::LoginRefused),
            ],
            &[],
        ),
    });
    // A program that is not on this machine leaves its harness out of the set.
    #[cfg(unix)]
    {
        let mut configured = config(&["alpha"]);
        configured.harnesses = ["claude", "codex"]
            .iter()
            .map(|name| HarnessSpec {
                name: (*name).to_owned(),
                command: vec![format!("/nonexistent/{name}"), "{prompt}".to_owned()],
                model_args: vec![],
                model_after: 1,
                environment: Vec::new(),
                login: None,
                rate_limit_patterns: Vec::new(),
                login_refused_patterns: Vec::new(),
                error_event: None,
                home_sources: Vec::new(),
                rewrite: Vec::new(),
                own_folders: Vec::new(),
                credential_files: Vec::new(),
                cleared_caches: Vec::new(),
            })
            .collect();
        let runnable = runnable_harnesses(
            &configured,
            &[],
            std::ffi::OsStr::new("/nonexistent"),
            std::path::Path::new("/nonexistent/logins"),
            &|_| true,
        );
        rows.push(Row {
            label: "a harness whose program is missing is not runnable, so its agents are paused",
            got: with(Some(&runnable), &unwaiting),
            want: expect(&[], &both("alpha", PauseReason::HarnessUnavailable), &[]),
        });
    }
    check(rows);
}

#[test]
fn hidden_characters() {
    // The classification: every format character, the selectors and the fillers.
    let mut wrong = Vec::new();
    for code in 0..=0x10_FFFFu32 {
        let Some(character) = char::from_u32(code) else {
            continue;
        };
        if is_format(character) && !is_definition_hidden(character) {
            wrong.push(format!("U+{code:04X} is a format character and not hidden"));
        }
    }
    let hidden = [
        '\u{FE00}',
        '\u{FE0F}',
        '\u{E0100}',
        '\u{E01EF}',
        '\u{180B}',
        '\u{180C}',
        '\u{180D}',
        '\u{180F}',
        '\u{115F}',
        '\u{1160}',
        '\u{3164}',
        '\u{FFA0}',
        '\u{202E}',
    ];
    for character in hidden {
        if !is_definition_hidden(character) {
            wrong.push(format!("U+{:04X} is not hidden", u32::from(character)));
        }
    }
    for character in [
        '\n',
        '\t',
        'é',
        'a',
        ' ',
        '\u{FE10}',
        '\u{E01F0}',
        '\u{1161}',
    ] {
        if is_definition_hidden(character) {
            wrong.push(format!("U+{:04X} is hidden", u32::from(character)));
        }
    }
    // What a hidden character in a file does.
    let one = |workflow: String, implementer: String| {
        served(
            &config(&["alpha"]),
            &[facts("alpha")],
            &[registered(
                "alpha",
                Ok(Some(read_set(
                    Some(&workflow),
                    &[("implementer", &implementer), ("reviewer", AGENT)],
                ))),
            )],
            &ApprovedCoverage::new(),
            &Waiting::new(),
        )
    };
    let mut rows = Vec::new();
    rows.push(Row {
        label: "U+202E in the workflow's bytes pauses every agent",
        got: one(format!("{WORKFLOW}# \u{202e}\n"), AGENT.to_owned()),
        want: expect(&[], &both("alpha", PauseReason::WorkflowHidden), &[]),
    });
    rows.push(Row {
        label: "U+FE0F in one agent's bytes pauses that agent only",
        got: one(WORKFLOW.to_owned(), AGENT.replace("Work", "Wor\u{fe0f}k")),
        want: expect(
            &[],
            &[("implementer", "alpha", PauseReason::AgentHidden)],
            &[("reviewer", &["alpha"])],
        ),
    });
    rows.push(Row {
        label: "é pauses nothing",
        got: one(
            format!("{WORKFLOW}# é\n"),
            AGENT.replace("claude\n", "claude\n# \u{e9}\n"),
        ),
        want: expect(
            &[],
            &[],
            &[("implementer", &["alpha"]), ("reviewer", &["alpha"])],
        ),
    });
    if !wrong.is_empty() {
        wrong = vec![format!("the classification: {wrong:?}")];
    }
    wrong.extend(failures(rows));
    assert!(
        wrong.is_empty(),
        "{} rows wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}
