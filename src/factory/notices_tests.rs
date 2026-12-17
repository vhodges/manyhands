//! Notices to people (Cycle 06c, K-7, K-9, design Part E): who is told of what,
//! once per recipient and reason, in one order, within a time budget, with a
//! check between notices for a stop, a lost lock and a Ctrl-C.
//!
//! The dispatcher sends through a function the test installs, so that each
//! command's outcome and the time its waits take are the test's to decide; the
//! sleeper adds whole durations and moves nothing. Nothing waits, and nothing
//! reads the developer's registry, data or factory directory.
//!
//! Every table runs all its rows and fails at the end naming each row that did
//! not hold (R-16). A row that pins what stays as it is is a control row and
//! is marked so.
//!
//! The machine's lock is Unix-only, so the whole module is.

#![cfg(unix)]

use std::cell::{Cell, RefCell};
use std::fs;
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

use git2::{Oid, Repository, Signature, Time};
use time::OffsetDateTime;

use super::dispatcher_tests::{Kind, TestClock, World, agent_path};
use super::run::{Told, Voiced};
use super::table_tests::{Checks, Rows};
use super::{
    Audience, Dispatcher, DispatcherOptions, FactoryLock, FactoryStore, Notice, NoticeOutcome,
    OwedNotice, Polls, RunKind, RunStep, StepChange, StopKind, StopReason, TicketChange,
    TicketFlag, TicketPark, TicketStuck, WORKFLOW_PATH, record_fetch, survey_at,
};
use crate::canonical::ItemId;
use crate::repository::RequestId;
use crate::results::ResultCode;

const OPERATOR: &str = "Olive Operator <olive@example.com>";
const ADA: &str = "Ada Lovelace <ada@example.com>";
const BEA: &str = "Bea Babbage <bea@example.com>";
const QUINN: &str = "Quinn Queue <quinn@example.com>";
const T0: i64 = 1_800_000_000;
const SIGNED_AT: i64 = 1_700_000_000;
const THIRTY: Duration = Duration::from_secs(30);

// -- the sender -------------------------------------------------------------

/// One command the dispatcher started.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Sent {
    subject: String,
    recipient: String,
    reason: String,
    limit: Duration,
}

/// What a command does: it may wait through the sleeper, and answers how it
/// ended.
type Behavior = Box<dyn FnMut(&Notice, &mut dyn FnMut(Duration)) -> NoticeOutcome>;

thread_local! {
    static SENT: RefCell<Vec<Sent>> = const { RefCell::new(Vec::new()) };
    static BEHAVIOR: RefCell<Option<Behavior>> = const { RefCell::new(None) };
}

/// The sender the dispatcher is given: it records the command and lets the
/// test's behavior decide how it went.
fn sender(
    _command: Option<&[String]>,
    notice: &Notice,
    _log: &Path,
    limit: Duration,
    sleep: &mut dyn FnMut(Duration),
) -> NoticeOutcome {
    SENT.with(|sent| {
        sent.borrow_mut().push(Sent {
            subject: notice.subject.clone(),
            recipient: notice.recipient.clone(),
            reason: notice.reason.clone(),
            limit,
        });
    });
    let behavior = BEHAVIOR.with(|slot| slot.borrow_mut().take());
    let Some(mut behavior) = behavior else {
        return NoticeOutcome::Sent;
    };
    let outcome = behavior(notice, sleep);
    BEHAVIOR.with(|slot| *slot.borrow_mut() = Some(behavior));
    outcome
}

fn behave(behavior: impl FnMut(&Notice, &mut dyn FnMut(Duration)) -> NoticeOutcome + 'static) {
    BEHAVIOR.with(|slot| *slot.borrow_mut() = Some(Box::new(behavior)));
}

fn behave_normally() {
    BEHAVIOR.with(|slot| *slot.borrow_mut() = None);
}

/// Forgets every command sent, and how commands behave.
fn reset() {
    SENT.with(|sent| sent.borrow_mut().clear());
    behave_normally();
}

fn sent() -> Vec<Sent> {
    SENT.with(|sent| sent.borrow().clone())
}

/// The commands sent since the last call: their subject and recipient.
fn take_sent() -> Vec<(String, String)> {
    SENT.with(|sent| {
        sent.borrow_mut()
            .drain(..)
            .map(|command| (command.subject, command.recipient))
            .collect()
    })
}

/// Who `subject` was sent to, in the order it was sent.
fn recipients_of(subject: &str) -> Vec<String> {
    sent()
        .into_iter()
        .filter(|command| command.subject == subject)
        .map(|command| command.recipient)
        .collect()
}

// -- driving ----------------------------------------------------------------

/// A poll that answers one code, whoever is asked.
struct Answers(ResultCode);

impl Polls for Answers {
    fn poll(&mut self, _root: &Path, _request: &RequestId) -> ResultCode {
        self.0
    }
}

/// The durations the dispatcher's sleeper was given.
type Calls = Rc<RefCell<Vec<Duration>>>;

fn spent(calls: &Calls) -> Duration {
    calls.borrow().iter().sum()
}

fn t0_nanos() -> i128 {
    i128::from(T0) * 1_000_000_000
}

/// Builds a dispatcher over `world` that sends through [`sender`], with the
/// world's lock held, and runs `body` with it and its sleeper's calls.
fn drive<R>(
    world: &World,
    poll: ResultCode,
    body: impl FnOnce(&mut Dispatcher<'_>, &Calls) -> R,
) -> R {
    let lock = FactoryLock::acquire(&world.lock_path()).unwrap();
    let calls: Calls = Rc::default();
    let seen = calls.clone();
    let mut sleep = move |duration: Duration| seen.borrow_mut().push(duration);
    let mut polls = Answers(poll);
    let mut dispatcher = Dispatcher::new(
        &world.service,
        &world.store,
        DispatcherOptions {
            directory: &world.directory,
            config: &world.config,
            clock: world.clock.clone(),
            started_nanos: t0_nanos(),
            dry_run: false,
            prompts: None,
        },
        Some(&lock),
        &mut polls,
        &mut sleep,
    )
    .unwrap()
    .with_sender(sender);
    body(&mut dispatcher, &calls)
}

// -- the world --------------------------------------------------------------

fn at(seconds: i64) -> OffsetDateTime {
    TestClock::at(seconds)
}

fn signature() -> Signature<'static> {
    Signature::new(
        "Fixture",
        "fixture@example.invalid",
        &Time::new(SIGNED_AT, 0),
    )
    .unwrap()
}

/// A commit on `parent` with `edits` applied to its tree; moves `reference`
/// to it.
fn commit_edits(
    repository: &Repository,
    parent: Oid,
    reference: &str,
    edits: &[(String, String)],
) -> Oid {
    let parent = repository.find_commit(parent).unwrap();
    let mut index = git2::Index::new().unwrap();
    index.read_tree(&parent.tree().unwrap()).unwrap();
    for (path, text) in edits {
        index
            .add(&git2::IndexEntry {
                ctime: git2::IndexTime::new(0, 0),
                mtime: git2::IndexTime::new(0, 0),
                dev: 0,
                ino: 0,
                mode: 0o100644,
                uid: 0,
                gid: 0,
                file_size: u32::try_from(text.len()).unwrap(),
                id: repository.blob(text.as_bytes()).unwrap(),
                flags: 0,
                flags_extended: 0,
                path: path.as_bytes().to_vec(),
            })
            .unwrap();
    }
    let tree = repository
        .find_tree(index.write_tree_to(repository).unwrap())
        .unwrap();
    let signature = signature();
    repository
        .commit(
            Some(reference),
            &signature,
            &signature,
            "fixture",
            &tree,
            &[&parent],
        )
        .unwrap()
}

fn ticket_path(ticket: &ItemId) -> String {
    format!(".manyhands/tickets/{ticket}/ticket.md")
}

fn ticket_text(ticket: &ItemId, assignee: Option<&str>) -> String {
    let assignee = assignee
        .map(|identity| format!("assignee: {identity}\n"))
        .unwrap_or_default();
    format!(
        "---\nmanyhands_managed: true\nmanyhands_kind: ticket\nid: {ticket}\ntitle: Build it\n\
         type: task\nstatus: open\nqueue: build\n{assignee}---\nBody.\n"
    )
}

fn url_text(name: &str) -> String {
    format!("ssh://git@example.invalid/{name}.git")
}

/// The workflow of the fixture, with a queue `build` owned by `owner`.
fn workflow_with_owner(name: &str, owner: &str) -> String {
    format!(
        "statuses = [\"open\", \"review_ready\", \"merge_approved\"]\n\
         approval = \"merge_approved\"\nserves = [{:?}]\n\n\
         [[queue]]\nname = \"build\"\nowner = {owner:?}\n",
        url_text(name)
    )
}

/// A ticket nobody has: on no branch and not on the primary.
fn missing_ticket() -> ItemId {
    "01ARZ3NDEKTSV4RRFFQ69G5FAV".parse().unwrap()
}

/// Where a ticket's person is written, and who it is (K-7).
struct Case {
    label: &'static str,
    /// The assignee in the ticket's file at the published branch tip, when
    /// the branch exists.
    branch: Option<&'static str>,
    /// The assignee in the ticket's file at the published primary.
    primary: Option<&'static str>,
    /// The owner of queue `build` in the approved workflow.
    owner: Option<&'static str>,
    /// The ticket is in no file anywhere.
    no_file: bool,
    /// Who is told as the ticket's person.
    person: &'static str,
}

/// Puts a ticket's files where `case` says, and gives the ticket.
fn arrange(world: &World, name: &str, case: &Case) -> ItemId {
    if case.no_file {
        return missing_ticket();
    }
    let ticket: ItemId = world.first_ticket(name).parse().unwrap();
    let repository = world.git(name);
    if let Some(owner) = case.owner {
        let workflow = workflow_with_owner(name, owner);
        world.publish(name, &[(WORKFLOW_PATH, workflow.as_bytes())]);
        world.approve(name, WORKFLOW_PATH, workflow.as_bytes());
    }
    if let Some(assignee) = case.primary {
        let text = ticket_text(&ticket, Some(assignee));
        world.publish(name, &[(&ticket_path(&ticket), text.as_bytes())]);
    }
    if let Some(assignee) = case.branch {
        let tip = repository
            .refname_to_id("refs/remotes/origin/main")
            .unwrap();
        commit_edits(
            &repository,
            tip,
            &format!("refs/remotes/origin/manyhands/ticket/{ticket}"),
            &[(ticket_path(&ticket), ticket_text(&ticket, Some(assignee)))],
        );
    }
    ticket
}

/// The key a recipient's row has in the store.
fn key_of(identity: &str) -> String {
    if identity == OPERATOR {
        "operator".to_owned()
    } else {
        format!("person:{identity}")
    }
}

/// What a step owes, as its subject, audience and reason.
fn owe(world: &World, name: &str, ticket: &ItemId, owed: &[(&str, Audience, &str)]) {
    let source = world.url(name);
    let run = world
        .store
        .start_run(&source, ticket, "implementer", "Ada", RunKind::Run, at(0))
        .unwrap();
    let notices = owed
        .iter()
        .enumerate()
        .map(|(position, (subject, audience, reason))| OwedNotice {
            subject: (*subject).to_owned(),
            source: source.clone(),
            ticket: ticket.clone(),
            audience: *audience,
            reason: (*reason).to_owned(),
            detail: None,
            created_at: at(10 + i64::try_from(position).unwrap()),
        })
        .collect();
    world
        .store
        .advance(
            run,
            RunStep::Acting,
            at(1),
            &StepChange {
                notices,
                ..StepChange::default()
            },
        )
        .unwrap();
}

fn flag(world: &World, name: &str, ticket: &ItemId, reason: &str) {
    world
        .store
        .update_ticket_state(
            &world.url(name),
            ticket,
            &TicketChange::Flag(TicketFlag {
                run: 1,
                rule: "3".to_owned(),
                reason: reason.to_owned(),
                subject: None,
            }),
        )
        .unwrap();
}

/// The subjects of the K-7 table that belong to a ticket, with who is told:
/// the person, the operator, or both.
const TICKET_SUBJECTS: [(&str, Audience); 9] = [
    ("flag", Audience::PersonAndOperator),
    ("park", Audience::PersonAndOperator),
    ("stuck", Audience::PersonAndOperator),
    ("notify", Audience::Person),
    ("handback", Audience::Person),
    ("close", Audience::Operator),
    ("clear", Audience::Operator),
    ("worker", Audience::Operator),
    ("record", Audience::Operator),
];

fn subject_of(kind: &str, name: &str, ticket: &ItemId) -> String {
    match kind {
        "worker" => "worker:Ada".to_owned(),
        "record" => format!("record:{name}"),
        _ => format!("{kind}:{name}:{ticket}:1"),
    }
}

/// Raises every subject of [`TICKET_SUBJECTS`] for `ticket`.
fn raise_every_subject(world: &World, name: &str, ticket: &ItemId) {
    flag(world, name, ticket, "unknown_id");
    world
        .store
        .update_ticket_state(
            &world.url(name),
            ticket,
            &TicketChange::Park(TicketPark {
                run: 1,
                reason: "conflict".to_owned(),
                path: None,
            }),
        )
        .unwrap();
    world
        .store
        .update_ticket_state(
            &world.url(name),
            ticket,
            &TicketChange::Stuck(TicketStuck {
                run: 1,
                reason: "max_runs".to_owned(),
            }),
        )
        .unwrap();
    let owed: Vec<(String, Audience, &str)> = TICKET_SUBJECTS
        .iter()
        .filter(|(kind, _)| !["flag", "park", "stuck"].contains(kind))
        .map(|(kind, audience)| (subject_of(kind, name, ticket), *audience, "notify"))
        .collect();
    let owed: Vec<(&str, Audience, &str)> = owed
        .iter()
        .map(|(subject, audience, reason)| (subject.as_str(), *audience, *reason))
        .collect();
    owe(world, name, ticket, &owed);
}

// -- who is told ------------------------------------------------------------

/// K-7: who is told of each subject, for each way a ticket has a person; a
/// person whose identity is the operator's is told once, as the operator; a
/// notice that is about no ticket goes to the operator alone, whoever the
/// tickets belong to. The recipients are the identities the sender received,
/// and the store holds a telling for each, under the role `operator` or
/// `person:<identity>`.
#[test]
fn who_is_told() {
    reset();
    let cases = [
        Case {
            label: "an assignee on the published branch, over the queue's owner",
            branch: Some(ADA),
            primary: None,
            owner: Some(QUINN),
            no_file: false,
            person: ADA,
        },
        Case {
            label: "the branch tip's assignee, over the primary's",
            branch: Some(BEA),
            primary: Some(ADA),
            owner: None,
            no_file: false,
            person: BEA,
        },
        Case {
            label: "the branch is gone: the assignee at the published primary",
            branch: None,
            primary: Some(ADA),
            owner: None,
            no_file: false,
            person: ADA,
        },
        Case {
            label: "no assignee, a queue with an owner: the owner",
            branch: None,
            primary: None,
            owner: Some(QUINN),
            no_file: false,
            person: QUINN,
        },
        Case {
            label: "an invalid assignee is passed over, to the queue's owner",
            branch: None,
            primary: Some("not an identity"),
            owner: Some(QUINN),
            no_file: false,
            person: QUINN,
        },
        Case {
            label: "neither an assignee nor an owner: the operator (control)",
            branch: None,
            primary: None,
            owner: None,
            no_file: false,
            person: OPERATOR,
        },
        Case {
            label: "an assignee that is the operator is told once, as the operator (control for a flag and a park)",
            branch: Some(OPERATOR),
            primary: None,
            owner: None,
            no_file: false,
            person: OPERATOR,
        },
        Case {
            label: "a ticket whose file is at neither is told to the operator (control for a flag and a park)",
            branch: None,
            primary: None,
            owner: Some(QUINN),
            no_file: true,
            person: OPERATOR,
        },
    ];
    let mut rows = Rows::new();
    for case in &cases {
        reset();
        let world = World::ready(&["alpha"]);
        let ticket = arrange(&world, "alpha", case);
        raise_every_subject(&world, "alpha", &ticket);
        drive(&world, ResultCode::Ok, |dispatcher, _| {
            dispatcher.tick();
        });
        let told = world.store.told_with_recipients().unwrap();
        for (kind, audience) in TICKET_SUBJECTS {
            let subject = subject_of(kind, "alpha", &ticket);
            let person = if case.person == OPERATOR {
                vec![OPERATOR]
            } else {
                vec![case.person]
            };
            let expected: Vec<&str> = match audience {
                Audience::Operator => vec![OPERATOR],
                Audience::Person => person,
                Audience::PersonAndOperator if case.person == OPERATOR => vec![OPERATOR],
                Audience::PersonAndOperator => vec![case.person, OPERATOR],
            };
            let mut keys: Vec<String> = expected.iter().map(|who| key_of(who)).collect();
            keys.sort();
            let rows_told: Vec<String> = told
                .iter()
                .filter(|(told_subject, _, _)| *told_subject == subject)
                .map(|(_, recipient, _)| recipient.clone())
                .collect();
            let mut checks = Checks::new();
            checks.equal(
                "the command went to",
                recipients_of(&subject),
                expected.iter().map(|who| (*who).to_owned()).collect(),
            );
            checks.equal("the store holds told", rows_told, keys);
            rows.checked(&format!("{kind}: {}", case.label), checks);
        }
    }

    // Subjects that are about no ticket go to the operator, whoever holds the
    // repository's tickets; each is raised in a world whose ticket has an
    // assignee that must not be told.
    reset();
    let world = World::build(
        &[("x", Kind::Ready), ("y", Kind::Missing)],
        &[("implementer", &["Ada"]), ("reviewer", &["Grace"])],
        None,
    );
    let assigned = Case {
        label: "",
        branch: Some(ADA),
        primary: Some(ADA),
        owner: Some(QUINN),
        no_file: false,
        person: ADA,
    };
    arrange(&world, "x", &assigned);
    // The reviewer's file changes at the published primary and waits.
    let changed = format!("{}Take care.\n", super::dispatcher_tests::AGENT);
    world.publish("x", &[(&agent_path("reviewer"), changed.as_bytes())]);
    record_fetch(
        &world.store,
        &world.git("x"),
        &world.url("x"),
        "origin",
        "main",
    )
    .unwrap();
    drive(&world, ResultCode::RemotePrimaryMissing, |dispatcher, _| {
        dispatcher.tick();
    });
    let told = world.store.told_with_recipients().unwrap();
    for subject in ["skip:y", "pause:reviewer:x", "poll:x"] {
        let mut checks = Checks::new();
        checks.equal(
            "the command went to",
            recipients_of(subject),
            vec![OPERATOR.to_owned()],
        );
        checks.equal(
            "the store holds told",
            told.iter()
                .filter(|(told_subject, _, _)| told_subject == subject)
                .map(|(_, recipient, _)| recipient.clone())
                .collect::<Vec<_>>(),
            vec!["operator".to_owned()],
        );
        rows.checked(&format!("{subject} is told to the operator"), checks);
    }
    // The dispatcher's own stop is told to the operator.
    let mut checks = Checks::new();
    let (reason, _) = drive(&world, ResultCode::NoSelectedKey, |dispatcher, _| {
        let events = RefCell::new(0usize);
        let reason = dispatcher.run(
            &mut |_| {
                *events.borrow_mut() += 1;
                Ok(())
            },
            &|| false,
        );
        (reason, events.into_inner())
    });
    checks.equal(
        "it stopped on the key",
        reason,
        StopReason::Key(ResultCode::NoSelectedKey),
    );
    checks.equal(
        "the command went to",
        recipients_of("dispatcher"),
        vec![OPERATOR.to_owned()],
    );
    rows.checked("dispatcher is told to the operator", checks);
    rows.finish();
}

// -- once per recipient and reason ------------------------------------------

/// K-7: each recipient of a subject is told once per reason. A flag told at
/// two ticks is sent once per recipient; a person's send that fails is sent
/// again at the next tick while the operator's, which went, is not; a new
/// reason tells both again.
#[test]
fn told_once_per_recipient_and_reason() {
    reset();
    let world = World::ready(&["alpha"]);
    let case = Case {
        label: "",
        branch: Some(ADA),
        primary: None,
        owner: None,
        no_file: false,
        person: ADA,
    };
    let ticket = arrange(&world, "alpha", &case);
    flag(&world, "alpha", &ticket, "unknown_id");
    let subject = subject_of("flag", "alpha", &ticket);
    let failing = Rc::new(Cell::new(true));
    let person_fails = failing.clone();
    behave(move |notice, _| {
        if notice.recipient == ADA && person_fails.get() {
            NoticeOutcome::Failed(Some(1))
        } else {
            NoticeOutcome::Sent
        }
    });
    let mut rows = Rows::new();
    drive(&world, ResultCode::Ok, |dispatcher, _| {
        dispatcher.tick();
        rows.equal(
            "the first tick sends to each, the person first",
            take_sent(),
            vec![
                (subject.clone(), ADA.to_owned()),
                (subject.clone(), OPERATOR.to_owned()),
            ],
        );
        rows.equal(
            "the operator is recorded told and the person, who failed, is not",
            world.store.told_with_recipients().unwrap(),
            vec![(
                subject.clone(),
                "operator".to_owned(),
                "unknown_id".to_owned(),
            )],
        );
        world.clock.set(1);
        failing.set(false);
        dispatcher.tick();
        rows.equal(
            "the next tick sends to the person alone",
            take_sent(),
            vec![(subject.clone(), ADA.to_owned())],
        );
        rows.equal(
            "both are told now",
            world.store.told_with_recipients().unwrap().len(),
            2,
        );
        world.clock.set(2);
        dispatcher.tick();
        rows.equal("a told flag is not sent again", take_sent(), vec![]);

        // A new reason for the same subject is told to each again.
        flag(&world, "alpha", &ticket, "other_reason");
        world.clock.set(3);
        dispatcher.tick();
        // Both were attempted and told, the operator's first: the order of
        // R-34 puts the oldest attempt first.
        rows.equal(
            "a changed reason is told to each once",
            take_sent(),
            vec![
                (subject.clone(), OPERATOR.to_owned()),
                (subject.clone(), ADA.to_owned()),
            ],
        );
        world.clock.set(4);
        dispatcher.tick();
        rows.equal("and then not again", take_sent(), vec![]);
    });
    rows.finish();
}

// -- the outbox -------------------------------------------------------------

/// Part C and E: a `notify:` notice owed when the tick is stopped before it
/// tells is told at the next dispatcher's first tick, once, to the person.
#[test]
fn the_outbox_survives_a_stop() {
    reset();
    let world = World::ready(&["alpha"]);
    let case = Case {
        label: "",
        branch: Some(ADA),
        primary: None,
        owner: None,
        no_file: false,
        person: ADA,
    };
    let ticket = arrange(&world, "alpha", &case);
    let subject = subject_of("notify", "alpha", &ticket);
    owe(
        &world,
        "alpha",
        &ticket,
        &[(subject.as_str(), Audience::Person, "notify")],
    );
    let mut rows = Rows::new();

    // The first dispatcher loses its lock before the tick can tell.
    let lock = world.lock_path();
    {
        let held = FactoryLock::acquire(&lock).unwrap();
        fs::remove_file(&lock).unwrap();
        let mut sleep = |_: Duration| {};
        let mut polls = Answers(ResultCode::Ok);
        let mut dispatcher = Dispatcher::new(
            &world.service,
            &world.store,
            DispatcherOptions {
                directory: &world.directory,
                config: &world.config,
                clock: world.clock.clone(),
                started_nanos: t0_nanos(),
                dry_run: false,
                prompts: None,
            },
            Some(&held),
            &mut polls,
            &mut sleep,
        )
        .unwrap()
        .with_sender(sender);
        let tick = dispatcher.tick();
        rows.equal(
            "the tick stops, its lock lost",
            tick.stop,
            Some(StopReason::LockLost),
        );
        rows.equal("nothing was told", take_sent(), vec![]);
    }
    rows.equal(
        "the notice is still owed",
        world.store.owed_notices().unwrap().len(),
        1,
    );

    // The next dispatcher's first tick tells it, once.
    drive(&world, ResultCode::Ok, |dispatcher, _| {
        let first = dispatcher.tick();
        rows.equal("the first tick goes on", first.stop, None);
        rows.equal(
            "it is told to the person",
            take_sent(),
            vec![(subject.clone(), ADA.to_owned())],
        );
        world.clock.set(1);
        dispatcher.tick();
        rows.equal("and not again", take_sent(), vec![]);
    });
    rows.equal(
        "the outbox is empty",
        world.store.owed_notices().unwrap(),
        vec![],
    );
    rows.equal(
        "the person's telling is recorded",
        world.store.told_to(&subject, &key_of(ADA)).unwrap(),
        Some("notify".to_owned()),
    );
    rows.finish();
}

// -- the budget -------------------------------------------------------------

fn owe_five(world: &World, name: &str, ticket: &ItemId) -> Vec<String> {
    let subjects: Vec<String> = (1..=5)
        .map(|n| format!("close:{name}:{ticket}:{n}"))
        .collect();
    let owed: Vec<(&str, Audience, &str)> = subjects
        .iter()
        .map(|subject| (subject.as_str(), Audience::Operator, "stopped"))
        .collect();
    owe(world, name, ticket, &owed);
    subjects
}

/// R-34: one tick spends at most 60 s on notice commands, measured by the time
/// their waits take, and starts no command with less than its 30 s limit
/// left; with quick commands every notice of the tick is told.
#[test]
fn notices_keep_to_the_budget() {
    let mut rows = Rows::new();

    // Commands whose waits take their whole limit, and which are killed.
    {
        reset();
        let world = World::ready(&["alpha"]);
        let ticket: ItemId = world.first_ticket("alpha").parse().unwrap();
        let subjects = owe_five(&world, "alpha", &ticket);
        let operator_of = |range: std::ops::Range<usize>| -> Vec<(String, String)> {
            subjects[range]
                .iter()
                .map(|subject| (subject.clone(), OPERATOR.to_owned()))
                .collect()
        };
        drive(&world, ResultCode::Ok, |dispatcher, calls| {
            let starts: Rc<RefCell<Vec<Duration>>> = Rc::default();
            let (seen, before) = (calls.clone(), starts.clone());
            behave(move |_, sleep| {
                before.borrow_mut().push(spent(&seen));
                sleep(THIRTY);
                NoticeOutcome::Killed
            });
            dispatcher.tick();
            rows.equal(
                "each command was given its limit of 30 s",
                sent()
                    .iter()
                    .map(|command| command.limit)
                    .collect::<Vec<_>>(),
                vec![THIRTY; 2],
            );
            rows.equal(
                "one tick starts two commands and no third",
                take_sent(),
                operator_of(0..2),
            );
            rows.equal(
                "its notice time is 60 s",
                spent(calls),
                Duration::from_secs(60),
            );
            rows.equal(
                "a command is never started with less than its limit left",
                starts.borrow().clone(),
                vec![Duration::ZERO, THIRTY],
            );
            rows.equal(
                "killed notices are not told, and stay owed (control)",
                (
                    world.store.told_with_recipients().unwrap(),
                    world.store.owed_notices().unwrap().len(),
                ),
                (vec![], 5),
            );

            // The next ticks start the never attempted first, oldest first,
            // and the failed after them.
            world.clock.set(1);
            dispatcher.tick();
            rows.equal(
                "the next tick starts the next two",
                take_sent(),
                operator_of(2..4),
            );
            world.clock.set(2);
            dispatcher.tick();
            let mut last = operator_of(4..5);
            last.extend(operator_of(0..1));
            rows.equal(
                "then the last never attempted, then the oldest failed",
                take_sent(),
                last,
            );
        });
    }

    // With quick commands every notice of the tick is told.
    {
        reset();
        let world = World::ready(&["alpha"]);
        let ticket: ItemId = world.first_ticket("alpha").parse().unwrap();
        let subjects = owe_five(&world, "alpha", &ticket);
        drive(&world, ResultCode::Ok, |dispatcher, calls| {
            behave(|_, sleep| {
                sleep(Duration::from_millis(100));
                NoticeOutcome::Sent
            });
            dispatcher.tick();
            rows.equal(
                "every notice of the tick is told, oldest first",
                take_sent(),
                subjects
                    .iter()
                    .map(|subject| (subject.clone(), OPERATOR.to_owned()))
                    .collect::<Vec<_>>(),
            );
            rows.equal(
                "in well under the budget",
                spent(calls),
                Duration::from_millis(500),
            );
        });
        rows.equal(
            "the outbox is empty",
            world.store.owed_notices().unwrap(),
            vec![],
        );
    }
    rows.finish();
}

// -- one order --------------------------------------------------------------

/// R-34: a recipient whose command fails goes after the rest at the next
/// tick: two flags whose person's command fails and three owed notices; at the
/// next tick the three are told before the flags' persons, so that the slow
/// failures cannot use the budget first.
#[test]
fn a_failing_recipient_does_not_starve_the_rest() {
    reset();
    let world = World::ready(&["alpha"]);
    let first: ItemId = world.first_ticket("alpha").parse().unwrap();
    let second: ItemId = "01ARZ3NDEKTSV4RRFFQ69G5FAV".parse().unwrap();
    // Both tickets have the same assignee, in files at the published primary.
    world.publish(
        "alpha",
        &[
            (
                &ticket_path(&first),
                ticket_text(&first, Some(ADA)).as_bytes(),
            ),
            (
                &ticket_path(&second),
                ticket_text(&second, Some(ADA)).as_bytes(),
            ),
        ],
    );
    flag(&world, "alpha", &first, "unknown_id");
    flag(&world, "alpha", &second, "unknown_id");
    // The store lists marked tickets by ticket ID.
    let mut flag_subjects = [
        subject_of("flag", "alpha", &first),
        subject_of("flag", "alpha", &second),
    ];
    flag_subjects.sort();
    let mut rows = Rows::new();
    drive(&world, ResultCode::Ok, |dispatcher, calls| {
        // The person's command fails at once at the first tick.
        behave(|notice, _| {
            if notice.recipient == ADA {
                NoticeOutcome::Failed(Some(1))
            } else {
                NoticeOutcome::Sent
            }
        });
        dispatcher.tick();
        let attempted = take_sent();
        rows.equal(
            "the first tick tells both flags' operators and tries both persons",
            attempted.len(),
            4,
        );
        rows.equal(
            "only the operator's rows are told (control)",
            world
                .store
                .told_with_recipients()
                .unwrap()
                .iter()
                .map(|(subject, recipient, _)| (subject.clone(), recipient.clone()))
                .collect::<Vec<_>>(),
            flag_subjects
                .iter()
                .map(|subject| (subject.clone(), "operator".to_owned()))
                .collect::<Vec<_>>(),
        );

        // Three notices are owed after that; the persons' commands now take
        // their whole limit, so that two of them use the budget.
        let owed = ["close:alpha:a:1", "close:alpha:b:1", "close:alpha:c:1"];
        owe(
            &world,
            "alpha",
            &first,
            &owed
                .iter()
                .map(|subject| (*subject, Audience::Operator, "stopped"))
                .collect::<Vec<_>>(),
        );
        behave(|notice, sleep| {
            if notice.recipient == ADA {
                sleep(THIRTY);
                NoticeOutcome::Killed
            } else {
                NoticeOutcome::Sent
            }
        });
        let before = spent(calls);
        world.clock.set(1);
        dispatcher.tick();
        let mut expected: Vec<(String, String)> = owed
            .iter()
            .map(|subject| ((*subject).to_owned(), OPERATOR.to_owned()))
            .collect();
        expected.extend(
            flag_subjects
                .iter()
                .map(|subject| (subject.clone(), ADA.to_owned())),
        );
        rows.equal(
            "the three are told before the flags' persons, and both persons are tried",
            take_sent(),
            expected,
        );
        rows.equal(
            "the persons used the whole budget",
            spent(calls) - before,
            Duration::from_secs(60),
        );
    });
    rows.finish();
}

// -- checks between notices -------------------------------------------------

/// What happens while the first of three notices runs.
#[derive(Clone, Copy)]
enum During {
    Stop,
    StopNow,
    StopThenStopNow,
    StopNowThenStop,
    LockLost,
    CtrlC,
}

/// R-12, K-9: a stop request, a `stop_now`, a lost lock or a Ctrl-C that
/// comes while the first of three notices runs ends the telling; the rest
/// wait, a stop is taken and kept with its kind, and a `stop_now` wins over a
/// `stop` taken with it. An interrupt that was set when the telling began
/// (during a drain) does not end it.
#[test]
fn a_stop_between_notices_ends_the_telling() {
    // (label, what happens, the stop of the tick, the kind kept); one notice
    // is told in each.
    type Row = (&'static str, During, Option<StopReason>, Option<StopKind>);
    let table: [Row; 6] = [
        (
            "a stop request",
            During::Stop,
            Some(StopReason::Request),
            Some(StopKind::Stop),
        ),
        (
            "a stop_now",
            During::StopNow,
            Some(StopReason::Request),
            Some(StopKind::StopNow),
        ),
        (
            "a stop and then a stop_now: the stop_now wins",
            During::StopThenStopNow,
            Some(StopReason::Request),
            Some(StopKind::StopNow),
        ),
        (
            "a stop_now and then a stop: the stop_now still wins",
            During::StopNowThenStop,
            Some(StopReason::Request),
            Some(StopKind::StopNow),
        ),
        (
            "a lost lock",
            During::LockLost,
            Some(StopReason::LockLost),
            None,
        ),
        ("a Ctrl-C", During::CtrlC, Some(StopReason::Interrupt), None),
    ];
    let mut rows = Rows::new();
    let told = 1;
    for (label, during, stop, kind) in table {
        reset();
        let world = World::ready(&["alpha"]);
        let ticket: ItemId = world.first_ticket("alpha").parse().unwrap();
        let subjects: Vec<String> = (1..=3)
            .map(|n| format!("close:alpha:{ticket}:{n}"))
            .collect();
        let owed: Vec<(&str, Audience, &str)> = subjects
            .iter()
            .map(|subject| (subject.as_str(), Audience::Operator, "stopped"))
            .collect();
        owe(&world, "alpha", &ticket, &owed);
        let ctrl_c = Rc::new(Cell::new(false));
        let pressed = ctrl_c.clone();
        let lock = world.lock_path();
        let data = world.directory.clone();
        behave(move |_, _| {
            let store = FactoryStore::open_existing(&data).unwrap().unwrap();
            let request = |kind| store.request_stop(kind, t0_nanos()).unwrap();
            match during {
                During::Stop => request(StopKind::Stop),
                During::StopNow => request(StopKind::StopNow),
                During::StopThenStopNow => {
                    request(StopKind::Stop);
                    request(StopKind::StopNow);
                }
                During::StopNowThenStop => {
                    request(StopKind::StopNow);
                    request(StopKind::Stop);
                }
                During::LockLost => fs::remove_file(&lock).unwrap(),
                During::CtrlC => pressed.set(true),
            }
            NoticeOutcome::Sent
        });
        let (tick, pending, commands) = drive(&world, ResultCode::Ok, |dispatcher, _| {
            let tick = dispatcher.tick_with(&|| ctrl_c.get());
            (tick, dispatcher.pending_stop(), take_sent())
        });
        let mut checks = Checks::new();
        checks.equal("the tick's stop", tick.stop, stop);
        checks.equal("the stop kept, with its kind", pending, kind);
        checks.equal("commands started", commands.len(), told);
        checks.equal(
            "the notices that wait are still owed",
            world.store.owed_notices().unwrap().len(),
            subjects.len() - told,
        );
        rows.checked(label, checks);
    }

    // Control: an interrupt already set when the telling began, as during a
    // drain, does not end it.
    reset();
    let world = World::ready(&["alpha"]);
    let ticket: ItemId = world.first_ticket("alpha").parse().unwrap();
    let subjects: Vec<String> = (1..=3)
        .map(|n| format!("close:alpha:{ticket}:{n}"))
        .collect();
    let owed: Vec<(&str, Audience, &str)> = subjects
        .iter()
        .map(|subject| (subject.as_str(), Audience::Operator, "stopped"))
        .collect();
    owe(&world, "alpha", &ticket, &owed);
    let (tick, commands) = drive(&world, ResultCode::Ok, |dispatcher, _| {
        let tick = dispatcher.tick_with(&|| true);
        (tick, take_sent())
    });
    let mut checks = Checks::new();
    checks.equal("no stop is made of it (control)", tick.stop, None);
    checks.equal("every notice is told (control)", commands.len(), 3);
    rows.checked("an interrupt already set does not end the telling", checks);
    rows.finish();
}

// -- forgetting -------------------------------------------------------------

/// A subject forgotten and raised again is a new notice, never attempted: its
/// attempts are forgotten with its tellings, whether it was told to everyone
/// (`untell_all`) or to the operator alone (`untell`).
#[test]
fn a_forgotten_subject_is_never_attempted_again() {
    let dir = tempfile::tempdir().unwrap();
    let store = FactoryStore::open_or_create(dir.path()).unwrap();
    let person = "person:ada@example.org";
    let key = |subject: &str, recipient: &str| (subject.to_owned(), recipient.to_owned());
    for (subject, recipient) in [
        ("flag:a", person),
        ("flag:a", "operator"),
        ("flag:b", "operator"),
    ] {
        store
            .notice_attempted(subject, recipient, at(5), true)
            .unwrap();
    }
    store
        .notice_attempted("other", "operator", at(1), false)
        .unwrap();
    let keys = [
        key("flag:a", person),
        key("flag:a", "operator"),
        key("flag:b", "operator"),
        key("fresh", "operator"),
        key("other", "operator"),
    ];

    store.untell_all("flag:a").unwrap();
    store.untell("flag:b").unwrap();
    let mut rows = Rows::new();
    rows.equal(
        "forgotten subjects order as never attempted, in the order given, before the attempted",
        store.notice_order(&keys).unwrap(),
        vec![
            key("flag:a", person),
            key("flag:a", "operator"),
            key("flag:b", "operator"),
            key("fresh", "operator"),
            key("other", "operator"),
        ],
    );
    // Another subject's attempts stay: `other` was attempted and told, so it
    // goes after one never attempted even when it comes first.
    rows.equal(
        "a subject not forgotten keeps its attempt",
        store
            .notice_order(&[key("other", "operator"), key("fresh", "operator")])
            .unwrap(),
        vec![key("fresh", "operator"), key("other", "operator")],
    );
    rows.finish();
}

// -- one order, and a tick without a survey ---------------------------------

/// K-7: a tick whose survey could not be gathered still tells the operator of
/// a mark, as Cycle 06b told it; the ticket's person is told at the next tick
/// that has a survey, and the operator is not told twice.
#[test]
fn a_tick_without_a_survey_tells_the_operator_of_a_mark() {
    reset();
    let world = World::ready(&["alpha"]);
    let ticket: ItemId = world.first_ticket("alpha").parse().unwrap();
    world.publish(
        "alpha",
        &[(
            &ticket_path(&ticket),
            ticket_text(&ticket, Some(ADA)).as_bytes(),
        )],
    );
    flag(&world, "alpha", &ticket, "unknown_id");
    let subject = subject_of("flag", "alpha", &ticket);
    let mut rows = Rows::new();
    drive(&world, ResultCode::Ok, |dispatcher, _| {
        let mut events = Vec::new();
        dispatcher
            .tell(None, &[], &[], &[], at(0), &mut events, &|| false)
            .unwrap();
        rows.equal(
            "with no survey the operator alone is told of the flag",
            take_sent(),
            vec![(subject.clone(), OPERATOR.to_owned())],
        );
        let survey = survey_at(
            &world.service,
            &world.store,
            &world.config,
            &world.directory,
            at(1),
            None,
        )
        .unwrap_or_else(|error| panic!("the survey: {}", error.code().as_str()));
        dispatcher
            .tell(Some(&survey), &[], &[], &[], at(1), &mut events, &|| false)
            .unwrap();
        rows.equal(
            "the next tick with a survey tells the person, and the operator is not told twice",
            take_sent(),
            vec![(subject.clone(), ADA.to_owned())],
        );
    });
    rows.finish();
}

/// K-7: all the notices of a tick are told in one order, whatever is
/// forgotten in the tick. A start failure tells `run:` and lets go of it in
/// the same tick; the notices that failed before rank after the tick's new
/// ones, the new flag included, so they cannot spend the budget ahead of it.
#[test]
fn a_tick_tells_in_one_order_whatever_it_forgets() {
    reset();
    let world = World::ready(&["alpha"]);
    let ticket: ItemId = world.first_ticket("alpha").parse().unwrap();
    let owed = ["close:alpha:a:1", "close:alpha:b:1"];
    owe(
        &world,
        "alpha",
        &ticket,
        &owed
            .iter()
            .map(|subject| (*subject, Audience::Operator, "stopped"))
            .collect::<Vec<_>>(),
    );
    // Their commands hang the whole limit, whenever they are tried.
    let hang = || {
        behave(|notice, sleep| {
            if notice.subject.starts_with("close:") {
                sleep(THIRTY);
                NoticeOutcome::Killed
            } else {
                NoticeOutcome::Sent
            }
        });
    };
    let run_subject = format!("run:alpha:{ticket}");
    let mut rows = Rows::new();
    drive(&world, ResultCode::Ok, |dispatcher, _| {
        let mut events = Vec::new();
        hang();
        dispatcher
            .tell(None, &[], &[], &[], at(0), &mut events, &|| false)
            .unwrap();
        take_sent();
        // The next tick: a flag is raised, and a start failure is told and
        // forgotten.
        flag(&world, "alpha", &ticket, "unknown_id");
        let told = [
            Voiced::Tell(Told {
                subject: run_subject.clone(),
                repository: "alpha".to_owned(),
                ticket: ticket.clone(),
                reason: "prepare_failed".to_owned(),
                detail: "its host failed to start the run".to_owned(),
            }),
            Voiced::Forget(run_subject.clone()),
        ];
        hang();
        dispatcher
            .tell(None, &[], &[], &told, at(1), &mut events, &|| false)
            .unwrap();
        rows.equal(
            "the new notices come first, the flag among them, and the two that failed before go last",
            take_sent(),
            vec![
                (run_subject.clone(), OPERATOR.to_owned()),
                (subject_of("flag", "alpha", &ticket), OPERATOR.to_owned()),
                (owed[0].to_owned(), OPERATOR.to_owned()),
                (owed[1].to_owned(), OPERATOR.to_owned()),
            ],
        );
        rows.equal(
            "the start failure's subject is forgotten after it was told",
            world
                .store
                .told_all()
                .unwrap()
                .iter()
                .any(|(subject, _)| *subject == run_subject),
            false,
        );
    });
    rows.finish();
}
