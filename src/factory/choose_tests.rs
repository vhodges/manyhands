use std::collections::{BTreeMap, BTreeSet};

use tempfile::TempDir;
use time::OffsetDateTime;

use super::{
    AGENTS_DIRECTORY, AgentDefinition, Candidate, ChoiceInput, ChoiceState, FactoryConfig,
    FactoryStore, IdleReason, PauseReason, RepositoryUrl, RunEnded, RunKind, RunStep, Serving,
    StepChange, StoreChoiceState, TicketEventKind, TicketStateRecord, WorkerChoice, candidates,
    choose, parse_agent, parse_factory_config,
};
use crate::canonical::ItemId;
use crate::repository::{
    ClosureDto, ClosureState, IndexState, IndexStateDto, ItemContextDto, ItemContextKind, ItemDto,
    ItemDtoKind, ItemListDto, ProblemDto, ReadinessDto, ReadinessState, TicketFieldsDto,
};
use crate::results::ProblemCode;

/// The ticket with the ID `n`: IDs order as `n` does.
fn id(n: u8) -> ItemId {
    format!("01ARZ3NDEKTSV4RRFFQ69G5FD{n}").parse().unwrap()
}

// -- candidates --

fn item(n: u8) -> ItemDto {
    ItemDto {
        id: Some(id(n).to_string()),
        kind: ItemDtoKind::Ticket,
        path: format!(".manyhands/tickets/{n}/ticket.md"),
        title: Some(format!("Ticket {n}")),
        ticket_type: None,
        status: Some("open".to_owned()),
        project: None,
        team: None,
        fields: TicketFieldsDto {
            queue: Some("q".to_owned()),
            priority: Some(u32::from(n)),
            ..TicketFieldsDto::default()
        },
        closure: Some(ClosureDto {
            state: ClosureState::Open,
            closed_at: None,
            closed_by: None,
            merged_at: None,
            publication: None,
        }),
        slug: Some(format!("mh-vh-{n}")),
        parent: None,
        deps: vec![],
        readiness: Some(ReadinessDto {
            state: ReadinessState::Ready,
            reasons: vec![],
        }),
        pull_request: None,
        merged_at: None,
        unknown_metadata: serde_json::Map::new(),
        body: None,
        source: None,
        observation: None,
        context: ItemContextDto {
            kind: ItemContextKind::Primary,
            branch: Some("main".to_owned()),
            worktree: "/clone".to_owned(),
            head_oid: None,
        },
        changed_at: None,
        change_source: None,
        problems: vec![],
        index: IndexStateDto {
            state: IndexState::Current,
            refreshed_at: None,
        },
    }
}

fn with_problem(mut item: ItemDto, code: ProblemCode) -> ItemDto {
    item.problems.push(ProblemDto {
        code,
        path: None,
        target_id: None,
        reason: None,
    });
    item
}

fn list(items: Vec<ItemDto>) -> ItemListDto {
    ItemListDto {
        items,
        complete: true,
        index: IndexStateDto {
            state: IndexState::Current,
            refreshed_at: None,
        },
    }
}

fn candidate(repository: &str, n: u8, priority: Option<u32>, alternative: usize) -> Candidate {
    Candidate {
        repository: repository.to_owned(),
        ticket: id(n),
        slug: Some(format!("mh-vh-{n}")),
        title: Some(format!("Ticket {n}")),
        priority,
        alternative,
    }
}

#[test]
fn candidates_from_the_index() {
    // Each row: its label, the item that must be dropped.
    let mut closing = item(1);
    closing.closure.as_mut().unwrap().state = ClosureState::Closing;
    let mut closed = item(1);
    closed.closure.as_mut().unwrap().state = ClosureState::Closed;
    let mut no_queue = item(1);
    no_queue.fields.queue = None;
    let mut blocked = item(1);
    blocked.readiness.as_mut().unwrap().state = ReadinessState::Blocked;
    let mut no_readiness = item(1);
    no_readiness.readiness = None;
    let mut no_closure = item(1);
    no_closure.closure = None;
    let mut nonconforming = item(1);
    nonconforming.id = None;
    let mut document = item(1);
    document.kind = ItemDtoKind::Document;
    document.closure = None;
    document.readiness = None;
    document.fields = TicketFieldsDto::default();
    let mut bad_id = item(1);
    bad_id.id = Some("not an ID".to_owned());
    let dropped: Vec<(&str, ItemDto)> = vec![
        ("a closing ticket", closing),
        ("a closed ticket", closed),
        ("a ticket with no queue", no_queue),
        ("a blocked ticket", blocked),
        ("a ticket with no readiness", no_readiness),
        ("a ticket with no closure", no_closure),
        (
            "invalid_queue",
            with_problem(item(1), ProblemCode::InvalidQueue),
        ),
        (
            "invalid_priority",
            with_problem(item(1), ProblemCode::InvalidPriority),
        ),
        (
            "invalid_assignee",
            with_problem(item(1), ProblemCode::InvalidAssignee),
        ),
        (
            "invalid_worker",
            with_problem(item(1), ProblemCode::InvalidWorker),
        ),
        ("a nonconforming entry", nonconforming),
        ("a document", document),
        ("an ID that is not one", bad_id),
    ];
    let mut wrong = Vec::new();
    for (label, bad) in dropped {
        let got = candidates(&list(vec![bad, item(2)]), 0, "alpha");
        let want = vec![candidate("alpha", 2, Some(2), 0)];
        if got != want {
            wrong.push(format!("{label}: got {got:?}"));
        }
    }

    // A problem that is not one of the four keeps the ticket.
    let got = candidates(
        &list(vec![with_problem(item(1), ProblemCode::InvalidSlug)]),
        0,
        "alpha",
    );
    if got != vec![candidate("alpha", 1, Some(1), 0)] {
        wrong.push(format!("another problem: got {got:?}"));
    }

    // The rest keep the answer's order and the given alternative and repository;
    // a ticket without a priority keeps its place and has none.
    let mut unprioritised = item(5);
    unprioritised.fields.priority = None;
    unprioritised.slug = None;
    unprioritised.title = None;
    let mut no_queue = item(6);
    no_queue.fields.queue = None;
    let got = candidates(
        &list(vec![item(4), no_queue, unprioritised, item(3)]),
        2,
        "beta",
    );
    let want = vec![
        candidate("beta", 4, Some(4), 2),
        Candidate {
            slug: None,
            title: None,
            priority: None,
            ..candidate("beta", 5, None, 2)
        },
        candidate("beta", 3, Some(3), 2),
    ];
    if got != want {
        wrong.push(format!("the answer's order: got {got:?}"));
    }
    assert!(
        wrong.is_empty(),
        "{} rows wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

// -- choose --

/// An agent with these `take` alternatives, each a line of YAML.
fn agent(name: &str, take: &[&str]) -> AgentDefinition {
    let lines: String = take.iter().map(|line| format!("  - {line}\n")).collect();
    parse_agent(
        &format!("{AGENTS_DIRECTORY}/{name}.md"),
        &format!("---\nharness: claude\ntake:\n{lines}---\nWork.\n"),
    )
    .expect("a valid agent")
}

fn plain(name: &str) -> AgentDefinition {
    agent(name, &["queue: [q]", "queue: [r]"])
}

/// A `factory.toml` of these repositories and (agent, workers).
fn config(repositories: &[&str], agents: &[(&str, &[&str])]) -> FactoryConfig {
    let mut text = String::from("operator = \"Ada Lovelace <ada@example.com>\"\n");
    for name in repositories {
        text += &format!(
            "[[repository]]\nname = \"{name}\"\nurl = \"git@example.com:org/{name}.git\"\n"
        );
    }
    for (agent, workers) in agents {
        let list: Vec<String> = workers.iter().map(|worker| format!("{worker:?}")).collect();
        text += &format!("[agents.{agent}]\nworkers = [{}]\n", list.join(", "));
    }
    parse_factory_config(&text).expect("a valid file")
}

/// A state with these facts and nothing else.
#[derive(Default)]
struct Fake {
    held: Vec<(&'static str, &'static str, u8)>,
    holders: Vec<(&'static str, u8, &'static str)>,
    excluded: Vec<(&'static str, u8)>,
    commented: Vec<(&'static str, u8, &'static str)>,
    changed: Vec<(&'static str, u8, &'static str)>,
}

impl ChoiceState for Fake {
    fn held_by(&self, worker: &str) -> Option<(String, ItemId)> {
        self.held
            .iter()
            .find(|(held, _, _)| *held == worker)
            .map(|(_, repository, n)| ((*repository).to_owned(), id(*n)))
    }

    fn holder(&self, repository: &str, ticket: &ItemId) -> Option<String> {
        self.holders
            .iter()
            .find(|(held, n, _)| *held == repository && id(*n) == *ticket)
            .map(|(_, _, worker)| (*worker).to_owned())
    }

    fn excluded(&self, repository: &str, ticket: &ItemId) -> bool {
        self.excluded
            .iter()
            .any(|(held, n)| *held == repository && id(*n) == *ticket)
    }

    fn person_commented_since(&self, repository: &str, ticket: &ItemId, agent: &str) -> bool {
        self.commented
            .iter()
            .any(|(held, n, by)| *held == repository && id(*n) == *ticket && *by == agent)
    }

    fn changed_since(&self, repository: &str, ticket: &ItemId, agent: &str) -> bool {
        self.changed
            .iter()
            .any(|(held, n, by)| *held == repository && id(*n) == *ticket && *by == agent)
    }
}

/// What one agent serves: its repositories and definition.
fn serves(agent: &str, repositories: &[&str], definition: &AgentDefinition) -> Serving {
    let mut serving = Serving::default();
    serving.serves.insert(
        agent.to_owned(),
        repositories
            .iter()
            .map(|name| ((*name).to_owned(), definition.clone()))
            .collect(),
    );
    serving
}

type Lists = BTreeMap<(String, String), Vec<Candidate>>;

fn lists(entries: &[(&str, &str, Vec<Candidate>)]) -> Lists {
    entries
        .iter()
        .map(|(agent, repository, found)| {
            (
                ((*agent).to_owned(), (*repository).to_owned()),
                found.clone(),
            )
        })
        .collect()
}

fn take(worker: &str, agent: &str, candidate: Candidate) -> WorkerChoice {
    WorkerChoice::Take {
        worker: worker.to_owned(),
        agent: agent.to_owned(),
        candidate,
    }
}

fn idle(worker: &str, agent: &str, reason: IdleReason) -> WorkerChoice {
    WorkerChoice::Idle {
        worker: worker.to_owned(),
        agent: agent.to_owned(),
        reason,
    }
}

fn chosen(
    config: &FactoryConfig,
    serving: &Serving,
    candidates: &Lists,
    state: &dyn ChoiceState,
) -> Vec<WorkerChoice> {
    choose(&ChoiceInput {
        config,
        serving,
        candidates,
        state,
        backoff: &BTreeSet::new(),
    })
}

/// The tickets (as repository and number) the workers of a row take, in the
/// workers' order, `-` for an idle one.
fn names(choices: &[WorkerChoice]) -> Vec<String> {
    choices
        .iter()
        .map(|choice| match choice {
            WorkerChoice::Take { candidate, .. } => format!(
                "{}:{}",
                candidate.repository,
                candidate.ticket.to_string().chars().last().unwrap()
            ),
            WorkerChoice::Idle { .. } => "-".to_owned(),
        })
        .collect()
}

/// One row: what the workers of the implementer (Ada, Bob and Cy) take.
fn check_order(rows: Vec<(&str, Vec<&str>, Lists, Vec<&str>)>) {
    let configuration = config(
        &["alpha", "beta"],
        &[("implementer", &["Ada", "Bob", "Cy"])],
    );
    let mut wrong = Vec::new();
    for (label, repositories, found, want) in rows {
        let serving = serves("implementer", &repositories, &plain("implementer"));
        let got = names(&chosen(&configuration, &serving, &found, &Fake::default()));
        if got != want {
            wrong.push(format!("{label}: got {got:?}, want {want:?}"));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} rows wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

#[test]
fn the_order_across_repositories() {
    check_order(vec![
        (
            "priority 1 in the second repository before priority 2 in the first",
            vec!["alpha", "beta"],
            lists(&[
                (
                    "implementer",
                    "alpha",
                    vec![candidate("alpha", 1, Some(2), 0)],
                ),
                (
                    "implementer",
                    "beta",
                    vec![candidate("beta", 2, Some(1), 0)],
                ),
            ]),
            vec!["beta:2", "alpha:1", "-"],
        ),
        (
            "a ticket without priority after both",
            vec!["alpha", "beta"],
            lists(&[
                (
                    "implementer",
                    "alpha",
                    vec![
                        candidate("alpha", 1, None, 0),
                        candidate("alpha", 2, Some(7), 0),
                    ],
                ),
                (
                    "implementer",
                    "beta",
                    vec![candidate("beta", 3, Some(1), 0)],
                ),
            ]),
            vec!["beta:3", "alpha:2", "alpha:1"],
        ),
        (
            "equal priorities by ID, whatever the repository",
            vec!["alpha", "beta"],
            lists(&[
                (
                    "implementer",
                    "alpha",
                    vec![candidate("alpha", 5, Some(3), 0)],
                ),
                (
                    "implementer",
                    "beta",
                    vec![
                        candidate("beta", 6, Some(3), 0),
                        candidate("beta", 4, Some(3), 0),
                    ],
                ),
            ]),
            vec!["beta:4", "alpha:5", "beta:6"],
        ),
        (
            "two tickets without priority by ID",
            vec!["alpha"],
            lists(&[(
                "implementer",
                "alpha",
                vec![
                    candidate("alpha", 8, None, 0),
                    candidate("alpha", 7, None, 0),
                ],
            )]),
            vec!["alpha:7", "alpha:8", "-"],
        ),
        (
            "candidates from two alternatives merged in that order",
            vec!["alpha"],
            lists(&[(
                "implementer",
                "alpha",
                vec![
                    candidate("alpha", 1, Some(2), 0),
                    candidate("alpha", 2, Some(1), 1),
                    candidate("alpha", 3, Some(2), 1),
                ],
            )]),
            vec!["alpha:2", "alpha:1", "alpha:3"],
        ),
        (
            "a ticket both alternatives list is taken once",
            vec!["alpha"],
            lists(&[(
                "implementer",
                "alpha",
                vec![
                    candidate("alpha", 1, Some(1), 0),
                    candidate("alpha", 1, Some(1), 1),
                ],
            )]),
            vec!["alpha:1", "-", "-"],
        ),
        (
            "a repository the agent does not serve is not read",
            vec!["alpha"],
            lists(&[
                (
                    "implementer",
                    "alpha",
                    vec![candidate("alpha", 1, Some(2), 0)],
                ),
                (
                    "implementer",
                    "beta",
                    vec![candidate("beta", 2, Some(1), 0)],
                ),
            ]),
            vec!["alpha:1", "-", "-"],
        ),
    ]);
}

#[test]
fn the_exclusions() {
    let one = config(&["alpha", "beta"], &[("implementer", &["Ada", "Bob"])]);
    let two = config(
        &["alpha", "beta"],
        &[("implementer", &["Ada"]), ("reviewer", &["Grace"])],
    );
    let both = |found: Vec<Candidate>| lists(&[("implementer", "alpha", found)]);
    let three = || {
        vec![
            candidate("alpha", 1, Some(1), 0),
            candidate("alpha", 2, Some(2), 0),
            candidate("alpha", 3, Some(3), 0),
        ]
    };
    let implementer = serves("implementer", &["alpha"], &plain("implementer"));
    let mut wrong = Vec::new();
    let mut row = |label: &str, got: Vec<String>, want: &[&str]| {
        if got != want {
            wrong.push(format!("{label}: got {got:?}, want {want:?}"));
        }
    };

    row(
        "nothing excluded: two workers take the first two",
        names(&chosen(
            &one,
            &implementer,
            &both(three()),
            &Fake::default(),
        )),
        &["alpha:1", "alpha:2"],
    );
    row(
        "a flagged, parked or stuck ticket is skipped",
        names(&chosen(
            &one,
            &implementer,
            &both(three()),
            &Fake {
                excluded: vec![("alpha", 1), ("alpha", 3)],
                ..Fake::default()
            },
        )),
        &["alpha:2", "-"],
    );
    let listed = config(
        &["alpha", "beta"],
        &[("implementer", &["Ada", "Bob", "Cy"])],
    );
    row(
        "a ticket held by another listed worker is skipped",
        names(&chosen(
            &listed,
            &implementer,
            &both(three()),
            &Fake {
                holders: vec![("alpha", 1, "Cy")],
                held: vec![("Cy", "alpha", 1)],
                ..Fake::default()
            },
        )),
        &["alpha:2", "alpha:3", "alpha:1"],
    );

    // Two agents whose takes overlap never take one ticket twice.
    let mut overlap = serves("implementer", &["alpha"], &plain("implementer"));
    overlap.serves.insert(
        "reviewer".to_owned(),
        vec![("alpha".to_owned(), plain("reviewer"))],
    );
    row(
        "two agents whose takes overlap take two tickets",
        names(&chosen(
            &two,
            &overlap,
            &lists(&[
                (
                    "implementer",
                    "alpha",
                    vec![
                        candidate("alpha", 1, Some(1), 0),
                        candidate("alpha", 2, Some(2), 0),
                    ],
                ),
                (
                    "reviewer",
                    "alpha",
                    vec![
                        candidate("alpha", 1, Some(1), 0),
                        candidate("alpha", 2, Some(2), 0),
                    ],
                ),
            ]),
            &Fake::default(),
        )),
        &["alpha:1", "alpha:2"],
    );
    row(
        "two agents with one ticket between them: the second is idle",
        names(&chosen(
            &two,
            &overlap,
            &lists(&[
                (
                    "implementer",
                    "alpha",
                    vec![candidate("alpha", 1, Some(1), 0)],
                ),
                ("reviewer", "alpha", vec![candidate("alpha", 1, Some(1), 0)]),
            ]),
            &Fake::default(),
        )),
        &["alpha:1", "-"],
    );

    // One ticket ID under two repositories is taken once.
    let across = serves("implementer", &["alpha", "beta"], &plain("implementer"));
    row(
        "one ticket ID offered under two repositories is taken once",
        names(&chosen(
            &one,
            &across,
            &lists(&[
                (
                    "implementer",
                    "alpha",
                    vec![candidate("alpha", 1, Some(1), 0)],
                ),
                (
                    "implementer",
                    "beta",
                    vec![
                        candidate("beta", 1, Some(1), 0),
                        candidate("beta", 2, Some(5), 0),
                    ],
                ),
            ]),
            &Fake::default(),
        )),
        &["alpha:1", "beta:2"],
    );

    // The idle reasons.
    let reviewer_paused = {
        let mut serving = serves("implementer", &["alpha"], &plain("implementer"));
        serving.paused.insert(
            ("reviewer".to_owned(), "alpha".to_owned()),
            PauseReason::AgentWaiting,
        );
        serving.paused.insert(
            ("reviewer".to_owned(), "beta".to_owned()),
            PauseReason::WorkflowInvalid,
        );
        serving
    };
    let choices = chosen(&two, &reviewer_paused, &both(vec![]), &Fake::default());
    if choices
        != vec![
            idle("Ada", "implementer", IdleReason::NothingMatches),
            idle("Grace", "reviewer", IdleReason::Paused),
        ]
    {
        wrong.push(format!("paused and nothing matches: got {choices:?}"));
    }
    let choices = chosen(&two, &implementer, &both(three()), &Fake::default());
    if choices
        != vec![
            take("Ada", "implementer", candidate("alpha", 1, Some(1), 0)),
            idle("Grace", "reviewer", IdleReason::NoRepository),
        ]
    {
        wrong.push(format!("no repository: got {choices:?}"));
    }
    let choices = chosen(&one, &Serving::default(), &Lists::new(), &Fake::default());
    if choices
        != vec![
            idle("Ada", "implementer", IdleReason::NoRepository),
            idle("Bob", "implementer", IdleReason::NoRepository),
        ]
    {
        wrong.push(format!("serving nothing: got {choices:?}"));
    }
    // An agent paused in one repository and served in another is not idle for being paused.
    let mut mixed = serves("implementer", &["alpha"], &plain("implementer"));
    mixed.paused.insert(
        ("implementer".to_owned(), "beta".to_owned()),
        PauseReason::Conflict,
    );
    let choices = chosen(&one, &mixed, &both(vec![]), &Fake::default());
    if choices
        != vec![
            idle("Ada", "implementer", IdleReason::NothingMatches),
            idle("Bob", "implementer", IdleReason::NothingMatches),
        ]
    {
        wrong.push(format!("paused in one repository only: got {choices:?}"));
    }
    assert!(
        wrong.is_empty(),
        "{} rows wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

#[test]
fn a_held_ticket_comes_first() {
    let configuration = config(&["alpha"], &[("implementer", &["Ada", "Bob"])]);
    let serving = serves("implementer", &["alpha"], &plain("implementer"));
    let commenting = serves(
        "implementer",
        &["alpha"],
        &agent(
            "implementer",
            &["queue: [q]\n    person_commented_since: true"],
        ),
    );
    let found = || {
        lists(&[(
            "implementer",
            "alpha",
            vec![
                candidate("alpha", 1, Some(1), 0),
                candidate("alpha", 2, Some(5), 0),
            ],
        )])
    };
    let mut wrong = Vec::new();
    let mut row =
        |label: &str, serving: &Serving, state: Fake, found: Lists, want: Vec<WorkerChoice>| {
            let got = chosen(&configuration, serving, &found, &state);
            if got != want {
                wrong.push(format!("{label}: got {got:?}"));
            }
        };

    row(
        "a held ticket that is still a candidate before a more urgent one",
        &serving,
        Fake {
            held: vec![("Ada", "alpha", 2)],
            holders: vec![("alpha", 2, "Ada")],
            ..Fake::default()
        },
        found(),
        vec![
            take("Ada", "implementer", candidate("alpha", 2, Some(5), 0)),
            take("Bob", "implementer", candidate("alpha", 1, Some(1), 0)),
        ],
    );
    row(
        "a held ticket that no longer matches: the first candidate",
        &serving,
        Fake {
            held: vec![("Ada", "alpha", 9)],
            holders: vec![("alpha", 9, "Ada")],
            ..Fake::default()
        },
        found(),
        vec![
            take("Ada", "implementer", candidate("alpha", 1, Some(1), 0)),
            take("Bob", "implementer", candidate("alpha", 2, Some(5), 0)),
        ],
    );
    row(
        "a held ticket whose conditions fail no longer matches",
        &commenting,
        Fake {
            held: vec![("Ada", "alpha", 2)],
            holders: vec![("alpha", 2, "Ada")],
            commented: vec![("alpha", 1, "implementer")],
            ..Fake::default()
        },
        found(),
        vec![
            take("Ada", "implementer", candidate("alpha", 1, Some(1), 0)),
            idle("Bob", "implementer", IdleReason::NothingMatches),
        ],
    );
    row(
        "a held ticket whose conditions hold stays first",
        &commenting,
        Fake {
            held: vec![("Ada", "alpha", 2)],
            holders: vec![("alpha", 2, "Ada")],
            commented: vec![("alpha", 1, "implementer"), ("alpha", 2, "implementer")],
            ..Fake::default()
        },
        found(),
        vec![
            take("Ada", "implementer", candidate("alpha", 2, Some(5), 0)),
            take("Bob", "implementer", candidate("alpha", 1, Some(1), 0)),
        ],
    );
    for kind in ["flagged", "parked", "stuck"] {
        row(
            &format!("a {kind} held ticket falls through to the first other candidate"),
            &serving,
            Fake {
                held: vec![("Ada", "alpha", 2)],
                holders: vec![("alpha", 2, "Ada")],
                excluded: vec![("alpha", 2)],
                ..Fake::default()
            },
            found(),
            vec![
                take("Ada", "implementer", candidate("alpha", 1, Some(1), 0)),
                idle("Bob", "implementer", IdleReason::NothingMatches),
            ],
        );
    }
    row(
        "a ticket held by a worker factory.toml no longer lists is free",
        &serving,
        Fake {
            holders: vec![("alpha", 1, "Gone")],
            ..Fake::default()
        },
        found(),
        vec![
            take("Ada", "implementer", candidate("alpha", 1, Some(1), 0)),
            take("Bob", "implementer", candidate("alpha", 2, Some(5), 0)),
        ],
    );
    assert!(
        wrong.is_empty(),
        "{} rows wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

// -- the store's state --

fn at(offset: i64) -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(1_800_000_000 + offset).unwrap()
}

fn source(name: &str) -> RepositoryUrl {
    RepositoryUrl::parse(&format!("git@example.com:org/{name}.git")).unwrap()
}

fn event(store: &FactoryStore, name: &str, n: u8, kind: TicketEventKind, sequence: i64) {
    store
        .connection
        .execute(
            "INSERT INTO ticket_events (source, ticket, kind, subject, sequence)
             VALUES (?1, ?2, ?3, 'subject', ?4)",
            rusqlite::params![
                source(name).as_str(),
                id(n).to_string(),
                kind.as_str(),
                sequence
            ],
        )
        .unwrap();
}

/// `count` runs of `agent` on a ticket nobody asks about, to move the counter.
fn advance(store: &FactoryStore, name: &str, agent: &str, count: usize) {
    for _ in 0..count {
        store
            .begin_run(&source(name), &id(9), agent, "Filler", at(0))
            .unwrap();
    }
}

fn state_of<'a>(store: &'a FactoryStore, configuration: &'a FactoryConfig) -> StoreChoiceState<'a> {
    StoreChoiceState::new(store, configuration)
}

#[test]
fn the_factory_conditions() {
    let directory = TempDir::new().unwrap();
    let store = FactoryStore::open_or_create(directory.path()).unwrap();
    let configuration = config(
        &["alpha"],
        &[("implementer", &["Ada", "Bob"]), ("reviewer", &["Grace"])],
    );
    store
        .register_repository(&source("alpha"), "alpha", "/clone", at(0))
        .unwrap();
    // The counter stands at 5 before the baseline, so places 6 and after are later.
    advance(&store, "alpha", "filler", 5);
    store.set_up(&source("alpha"), 10, at(1)).unwrap();
    let state = state_of(&store, &configuration);
    let mut wrong = Vec::new();
    let mut row = |label: &str, got: &[bool], want: &[bool]| {
        if got != want {
            wrong.push(format!("{label}: got {got:?}, want {want:?}"));
        }
    };

    // No run: events after the baseline count, at or before it do not.
    event(&store, "alpha", 1, TicketEventKind::Comment, 11);
    event(&store, "alpha", 2, TicketEventKind::Comment, 10);
    event(&store, "alpha", 3, TicketEventKind::Comment, 9);
    event(&store, "alpha", 4, TicketEventKind::Change, 11);
    event(&store, "alpha", 0, TicketEventKind::Comment, 12);
    row(
        "person_commented_since with no run: after the baseline, at it, before it, another kind",
        &[
            state.person_commented_since("alpha", &id(1), "implementer"),
            state.person_commented_since("alpha", &id(2), "implementer"),
            state.person_commented_since("alpha", &id(3), "implementer"),
            state.person_commented_since("alpha", &id(4), "implementer"),
        ],
        &[true, false, false, false],
    );
    row(
        "changed_since with no run reads the baseline",
        &[
            state.changed_since("alpha", &id(4), "reviewer"),
            state.changed_since("alpha", &id(1), "reviewer"),
        ],
        &[true, false],
    );

    // With a run: after the run's place, not before, whatever the baseline.
    // The run takes place 6 (the counter stood at 5), below the baseline.
    store
        .begin_run(&source("alpha"), &id(5), "implementer", "Ada", at(2))
        .unwrap();
    let began = store
        .last_run(&source("alpha"), &id(5), "implementer")
        .unwrap()
        .unwrap()
        .began_sequence;
    event(&store, "alpha", 5, TicketEventKind::Comment, began + 2);
    event(&store, "alpha", 5, TicketEventKind::Change, began - 1);
    store
        .begin_run(&source("alpha"), &id(6), "implementer", "Ada", at(3))
        .unwrap();
    let began_six = store
        .last_run(&source("alpha"), &id(6), "implementer")
        .unwrap()
        .unwrap()
        .began_sequence;
    event(&store, "alpha", 6, TicketEventKind::Comment, began_six - 1);
    event(&store, "alpha", 6, TicketEventKind::Comment, began_six);
    row(
        "person_commented_since with a run: after it, and not before it or at it",
        &[
            state.person_commented_since("alpha", &id(5), "implementer"),
            state.person_commented_since("alpha", &id(6), "implementer"),
        ],
        &[true, false],
    );
    // A later run of the agent moves the range on.
    store
        .begin_run(&source("alpha"), &id(5), "implementer", "Bob", at(4))
        .unwrap();
    row(
        "a later run of the agent moves the range past the comment",
        &[state.person_commented_since("alpha", &id(5), "implementer")],
        &[false],
    );
    // Another agent's runs do not move it: the reviewer never ran on ticket 5.
    row(
        "the reviewer, who never ran there, reads the baseline",
        &[state.person_commented_since("alpha", &id(5), "reviewer")],
        &[false],
    );

    // changed_since: the named agent's runs, not the asking agent's own.
    store
        .begin_run(&source("alpha"), &id(7), "reviewer", "Grace", at(5))
        .unwrap();
    let reviewed = store
        .last_run(&source("alpha"), &id(7), "reviewer")
        .unwrap()
        .unwrap()
        .began_sequence;
    store
        .begin_run(&source("alpha"), &id(7), "implementer", "Ada", at(6))
        .unwrap();
    event(&store, "alpha", 7, TicketEventKind::Change, reviewed + 1);
    row(
        "changed_since: reviewer reads the reviewer's runs, not the implementer's",
        &[
            state.changed_since("alpha", &id(7), "reviewer"),
            state.changed_since("alpha", &id(7), "implementer"),
        ],
        &[true, false],
    );

    // The records: held, holders, exclusions; a worker factory.toml does not list is ignored.
    store
        .set_ticket_state(
            &source("alpha"),
            &id(1),
            &TicketStateRecord {
                worker: Some("Ada".to_owned()),
                worker_since: Some(at(7)),
                ..TicketStateRecord::default()
            },
        )
        .unwrap();
    store
        .set_ticket_state(
            &source("alpha"),
            &id(2),
            &TicketStateRecord {
                worker: Some("Gone".to_owned()),
                worker_since: Some(at(7)),
                ..TicketStateRecord::default()
            },
        )
        .unwrap();
    for (n, flagged, parked, stuck) in [
        (3, Some("f"), None, None),
        (4, None, Some("p"), None),
        (5, None, None, Some("s")),
    ] {
        store
            .set_ticket_state(
                &source("alpha"),
                &id(n),
                &TicketStateRecord {
                    flagged: flagged.map(str::to_owned),
                    parked: parked.map(str::to_owned),
                    stuck: stuck.map(str::to_owned),
                    ..TicketStateRecord::default()
                },
            )
            .unwrap();
    }
    row(
        "excluded: flagged, parked, stuck, a held one, one with no state",
        &[
            state.excluded("alpha", &id(3)),
            state.excluded("alpha", &id(4)),
            state.excluded("alpha", &id(5)),
            state.excluded("alpha", &id(1)),
            state.excluded("alpha", &id(8)),
        ],
        &[true, true, true, false, false],
    );
    row(
        "holder: a listed worker, an unlisted one, none",
        &[
            state.holder("alpha", &id(1)).as_deref() == Some("Ada"),
            state.holder("alpha", &id(2)).is_none(),
            state.holder("alpha", &id(8)).is_none(),
            state.holder("nowhere", &id(1)).is_none(),
        ],
        &[true, true, true, true],
    );
    row(
        "held_by: a listed worker, an unlisted one, one holding nothing",
        &[
            state.held_by("Ada") == Some(("alpha".to_owned(), id(1))),
            state.held_by("Gone").is_none(),
            state.held_by("Bob").is_none(),
        ],
        &[true, true, true],
    );

    // An alternative whose condition fails does not list the ticket.
    let definition = agent(
        "implementer",
        &["queue: [q]\n    person_commented_since: true"],
    );
    let serving = serves("implementer", &["alpha"], &definition);
    let found = lists(&[(
        "implementer",
        "alpha",
        vec![
            candidate("alpha", 3, Some(1), 0),
            candidate("alpha", 0, Some(2), 0),
            candidate("alpha", 4, Some(3), 0),
        ],
    )]);
    // Ticket 0 has a comment after the baseline; 3 and 4 have none after it, and are
    // flagged or parked besides.
    let choices = chosen(&configuration, &serving, &found, &state);
    if choices
        != vec![
            take("Ada", "implementer", candidate("alpha", 0, Some(2), 0)),
            idle("Bob", "implementer", IdleReason::NothingMatches),
            idle("Grace", "reviewer", IdleReason::NoRepository),
        ]
    {
        wrong.push(format!(
            "person_commented_since in an alternative: {choices:?}"
        ));
    }
    let definition = agent("implementer", &["queue: [q]\n    changed_since: reviewer"]);
    let serving = serves("implementer", &["alpha"], &definition);
    let found = lists(&[(
        "implementer",
        "alpha",
        vec![
            candidate("alpha", 8, Some(1), 0),
            candidate("alpha", 7, Some(2), 0),
        ],
    )]);
    let choices = chosen(&configuration, &serving, &found, &state);
    if choices
        != vec![
            take("Ada", "implementer", candidate("alpha", 7, Some(2), 0)),
            idle("Bob", "implementer", IdleReason::NothingMatches),
            idle("Grace", "reviewer", IdleReason::NoRepository),
        ]
    {
        wrong.push(format!("changed_since in an alternative: {choices:?}"));
    }
    assert!(
        wrong.is_empty(),
        "{} rows wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

/// K-9, R-17, R-24: a ticket with an unended run is chosen by no worker and
/// a worker with an unended run makes no choice; the factory conditions count
/// from an agent's last run that reached the host, so a `release` run, a run
/// that ended `not_started` and a run not ended move no baseline.
#[test]
fn a_ticket_with_an_unended_run_is_not_chosen() {
    let directory = TempDir::new().unwrap();
    let store = FactoryStore::open_or_create(directory.path()).unwrap();
    let configuration = config(
        &["alpha"],
        &[("implementer", &["Ada", "Bob"]), ("reviewer", &["Grace"])],
    );
    let alpha = source("alpha");
    let definition = plain("implementer");
    let serving = serves("implementer", &["alpha"], &definition);
    let found = lists(&[(
        "implementer",
        "alpha",
        vec![
            candidate("alpha", 1, Some(1), 0),
            candidate("alpha", 2, Some(2), 0),
        ],
    )]);
    let run = |worker: &str, n: u8, kind: RunKind| {
        store
            .start_run(&alpha, &id(n), "implementer", worker, kind, at(5))
            .unwrap()
    };
    let end = |run: i64, ended: RunEnded| {
        store
            .advance(
                run,
                RunStep::Ended,
                at(6),
                &StepChange {
                    ended: Some(ended),
                    ..StepChange::default()
                },
            )
            .unwrap();
    };
    let mut wrong = Vec::new();
    let mut row = |label: &str, got: String, want: &str| {
        if got != want {
            wrong.push(format!("{label}: got {got}, want {want}"));
        }
    };

    // Nothing runs: Ada takes ticket 1, Bob ticket 2.
    let choices = |store: &FactoryStore| {
        let state = state_of(store, &configuration);
        names(&chosen(&configuration, &serving, &found, &state))
    };
    row(
        "no run",
        format!("{:?}", choices(&store)),
        r#"["alpha:1", "alpha:2", "-"]"#,
    );

    // Ada's run on ticket 1: the ticket is chosen by no one and Ada makes no
    // choice (no entry for her), so Bob takes the other ticket.
    let ada = run("Ada", 1, RunKind::Run);
    {
        let state = state_of(&store, &configuration);
        row(
            "excluded with an unended run",
            format!(
                "{} {} {}",
                state.excluded("alpha", &id(1)),
                state.excluded("alpha", &id(2)),
                state.first_error().is_none()
            ),
            "true false true",
        );
    }
    row(
        "an unended run: its worker makes no choice, its ticket is not chosen",
        format!("{:?}", choices(&store)),
        r#"["alpha:2", "-"]"#,
    );
    let state = state_of(&store, &configuration);
    let listed: Vec<String> = chosen(&configuration, &serving, &found, &state)
        .iter()
        .map(|choice| match choice {
            WorkerChoice::Take { worker, .. } | WorkerChoice::Idle { worker, .. } => worker.clone(),
        })
        .collect();
    row(
        "the workers that choose",
        format!("{listed:?}"),
        r#"["Bob", "Grace"]"#,
    );
    // A run of another worker on ticket 2 leaves Bob a ticket that is held.
    let bob = run("Bob", 2, RunKind::Release);
    row(
        "two unended runs, one of them a release",
        format!("{:?}", choices(&store)),
        r#"["-"]"#,
    );
    end(bob, RunEnded::NotStarted);
    row(
        "a release that ended frees its ticket and worker",
        format!("{:?}", choices(&store)),
        r#"["alpha:2", "-"]"#,
    );
    end(ada, RunEnded::Exited(0));
    row(
        "every run ended",
        format!("{:?}", choices(&store)),
        r#"["alpha:1", "alpha:2", "-"]"#,
    );
    drop(state);

    // The baseline. Events sit at place 5, above the baseline 2 and below
    // every run made after the counter reaches 9.
    store
        .register_repository(&alpha, "alpha", "/clone", at(0))
        .unwrap();
    store.set_up(&alpha, 2, at(1)).unwrap();
    let earlier = run("Ada", 0, RunKind::Run);
    end(earlier, RunEnded::Exited(0));
    advance(&store, "alpha", "filler", 9);
    for n in 0..=9 {
        event(&store, "alpha", n, TicketEventKind::Comment, 5);
        event(&store, "alpha", n, TicketEventKind::Change, 5);
    }
    let release = run("Ada", 0, RunKind::Release);
    end(release, RunEnded::NotStarted);
    let alone = run("Ada", 1, RunKind::Release);
    end(alone, RunEnded::NotStarted);
    let not_started = run("Ada", 2, RunKind::Run);
    end(not_started, RunEnded::NotStarted);
    let exited = run("Ada", 3, RunKind::Run);
    end(exited, RunEnded::Exited(0));
    let failed = run("Ada", 4, RunKind::Run);
    end(failed, RunEnded::Failed("harness_failed".to_owned()));
    let interrupted = run("Ada", 5, RunKind::Run);
    end(interrupted, RunEnded::Interrupted);
    store
        .begin_run(&alpha, &id(6), "implementer", "Ada", at(7))
        .unwrap();
    let unended = run("Ada", 7, RunKind::Run);
    let state = state_of(&store, &configuration);
    for (label, n, want) in [
        ("a release run after a run that reached the host", 0, true),
        (
            "a release run after a run that reached the host, again",
            1,
            true,
        ),
        ("a run that ended not_started", 2, true),
        ("a run that exited", 3, false),
        (
            "a run that failed in the harness (the host's setup of it)",
            4,
            true,
        ),
        ("a run that was interrupted", 5, false),
        ("a run from before the migration", 6, false),
        ("a run not ended", 7, true),
    ] {
        let got = (
            state.person_commented_since("alpha", &id(n), "implementer"),
            state.changed_since("alpha", &id(n), "implementer"),
        );
        row(label, format!("{got:?}"), &format!("{:?}", (want, want)));
    }

    // Only a run whose harness ran moves the baseline: the reviewer's runs
    // that failed to prepare, to start or to be this run's do not; those that
    // failed in the pack do (a `harness_failed` end is the host's setup of the
    // harness failing, before it ran).
    for (n, reason) in [
        (4, "prepare_failed"),
        (5, "pack_failed"),
        (6, "not_this_run"),
        (7, "start_failed"),
    ] {
        let reviewer = store
            .start_run(&alpha, &id(n), "reviewer", "Grace", RunKind::Run, at(8))
            .unwrap();
        end(reviewer, RunEnded::Failed(reason.to_owned()));
    }
    let state = state_of(&store, &configuration);
    for (label, n, want) in [
        ("a run that failed to prepare", 4, true),
        ("a run that failed in the pack", 5, false),
        ("a run that was not this run's", 6, true),
        ("a run that failed to start", 7, true),
    ] {
        let got = (
            state.person_commented_since("alpha", &id(n), "reviewer"),
            state.changed_since("alpha", &id(n), "reviewer"),
        );
        row(label, format!("{got:?}"), &format!("{:?}", (want, want)));
    }

    // A run is unended until its step is `ended`, whatever its end says: a
    // run at `returned` (exited) and a release at `letting_go` (not_started)
    // still exclude their tickets and keep their workers from choosing; the
    // first moves the baseline and the second does not.
    let at_step = |run: i64, step: RunStep, ended: RunEnded| {
        store
            .advance(
                run,
                step,
                at(9),
                &StepChange {
                    ended: Some(ended),
                    ..StepChange::default()
                },
            )
            .unwrap();
    };
    let returned = run("Ada", 8, RunKind::Run);
    at_step(returned, RunStep::Returned, RunEnded::Exited(0));
    let letting = run("Bob", 9, RunKind::Release);
    at_step(letting, RunStep::LettingGo, RunEnded::NotStarted);
    let workers = |store: &FactoryStore| -> Vec<String> {
        let state = state_of(store, &configuration);
        chosen(&configuration, &serving, &found, &state)
            .iter()
            .map(|choice| match choice {
                WorkerChoice::Take { worker, .. } | WorkerChoice::Idle { worker, .. } => {
                    worker.clone()
                }
            })
            .collect()
    };
    let state = state_of(&store, &configuration);
    let moved = |n: u8| {
        (
            state.person_commented_since("alpha", &id(n), "implementer"),
            state.changed_since("alpha", &id(n), "implementer"),
        )
    };
    row(
        "the baseline: a run at returned (exited) moves it, a release at letting_go does not",
        format!("{:?} {:?}", moved(8), moved(9)),
        "(false, false) (true, true)",
    );
    row(
        "their tickets are excluded and their workers busy",
        format!(
            "{} {} {} {}",
            state.excluded("alpha", &id(8)),
            state.excluded("alpha", &id(9)),
            state.has_unended_run("Ada"),
            state.has_unended_run("Bob")
        ),
        "true true true true",
    );
    row(
        "the workers that choose while both are busy",
        format!("{:?}", workers(&store)),
        r#"["Grace"]"#,
    );
    end(unended, RunEnded::Exited(0));
    end(returned, RunEnded::Exited(0));
    end(letting, RunEnded::NotStarted);
    row(
        "the workers that choose once both runs are at step ended",
        format!("{:?}", workers(&store)),
        r#"["Ada", "Bob", "Grace"]"#,
    );
    assert!(
        wrong.is_empty(),
        "{} rows wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

/// A worker in backoff (K-8) makes no choice, as one with a run not ended
/// makes none (K-9): it begins nothing, and, not being idle either, its hold
/// is let go of by no release. The ticket it holds is not taken by another
/// worker; the others choose as they did.
#[test]
fn a_worker_in_backoff_chooses_nothing() {
    let configuration = config(&["alpha"], &[("implementer", &["Ada", "Bob"])]);
    let serving = serves("implementer", &["alpha"], &plain("implementer"));
    let found = lists(&[(
        "implementer",
        "alpha",
        vec![
            candidate("alpha", 1, Some(1), 0),
            candidate("alpha", 2, Some(5), 0),
        ],
    )]);
    let mut wrong = Vec::new();
    for (label, backoff, held, want) in [
        (
            "no one in backoff (control): each takes a ticket",
            vec![],
            vec![],
            vec![
                take("Ada", "implementer", candidate("alpha", 1, Some(1), 0)),
                take("Bob", "implementer", candidate("alpha", 2, Some(5), 0)),
            ],
        ),
        (
            "Ada in backoff: she chooses nothing, and Bob takes the first",
            vec!["Ada"],
            vec![],
            vec![take(
                "Bob",
                "implementer",
                candidate("alpha", 1, Some(1), 0),
            )],
        ),
        (
            "Ada in backoff holding the first ticket: nothing for her, and Bob does not take the ticket she holds",
            vec!["Ada"],
            vec![("Ada", "alpha", 1)],
            vec![take(
                "Bob",
                "implementer",
                candidate("alpha", 2, Some(5), 0),
            )],
        ),
        (
            "everyone in backoff: no choice at all",
            vec!["Ada", "Bob"],
            vec![],
            vec![],
        ),
    ] {
        let holders: Vec<(&'static str, u8, &'static str)> = held
            .iter()
            .map(|(worker, repository, n): &(&str, &str, u8)| {
                let _ = repository;
                ("alpha", *n, *worker)
            })
            .collect();
        let state = Fake {
            held: held
                .iter()
                .map(|(worker, repository, n)| (*worker, *repository, *n))
                .collect(),
            holders,
            ..Fake::default()
        };
        let names: BTreeSet<String> = backoff.iter().map(|worker| (*worker).to_owned()).collect();
        let got = choose(&ChoiceInput {
            config: &configuration,
            serving: &serving,
            candidates: &found,
            state: &state,
            backoff: &names,
        });
        if got != want {
            wrong.push(format!("{label}: got {got:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
