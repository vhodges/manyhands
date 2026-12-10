//! `--once`, `--until-idle` and the events (Cycle 06c, K-12, K-15, design Part
//! J and the Events section).
//!
//! The library's loop stops after one run that reached the host
//! (`Until::OneRun`, R-28, R-38) and when idle (`Until::Idle`): the runs rows
//! use `run_tests`' [`RunWorld`] driven through `run`; the rows that pin one
//! condition of idleness use Cycle 06's non-hosted [`World`], with the store
//! seeded by hand, so that a condition holds at the end of a tick without a
//! run to keep it. Nothing sleeps: the sleeper adds whole durations and moves
//! nothing, or moves a skewed clock. Nothing reads the developer's registry,
//! data or factory directory.
//!
//! Every table runs all its rows and fails at the end naming each row that did
//! not hold (R-16). A row that pins what stays as it is is a control row and
//! is marked so.
//!
//! The machine's lock is Unix-only, so the whole module is.

#![cfg(unix)]

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::time::Duration;

use serde_json::{Value, json};
use time::OffsetDateTime;

use super::dispatcher_tests::{TestClock, World};
use super::run::calls;
use super::run_tests::{HostKind, Opts, RunWorld, drive, table};
use super::table_tests::{Checks, Rows};
use super::{
    Audience, Backoff, ClearListing, ClearPart, Dispatcher, DispatcherOptions, Ending, Event,
    EventKind, FactoryLock, Notice, NoticeOutcome, OwedNotice, Polls, RunEnded, RunKind,
    RunOutcome, RunStep, StepChange, StopReason, TicketChange, Until,
};
use crate::canonical::ItemId;
use crate::repository::RequestId;
use crate::results::ResultCode;

const AT_TEXT: &str = "2027-01-15T08:00:00.123456789Z";
const LATER_TEXT: &str = "2027-01-15T09:00:00.123456789Z";
const TICKET: &str = "01ARZ3NDEKTSV4RRFFQ69G5FD0";
const T0: i64 = 1_800_000_000;
const THIRTY: Duration = Duration::from_secs(30);

// -- the events -------------------------------------------------------------

fn at_nanos() -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp_nanos(1_800_000_000_123_456_789).unwrap()
}

fn event(kind: EventKind) -> Event {
    Event {
        at: at_nanos(),
        kind,
    }
}

fn ticket() -> ItemId {
    TICKET.parse().unwrap()
}

/// One row of the events table: the event, the text of its line after the
/// time, and the members its JSON object has besides `event` and `at`.
struct Reads {
    label: &'static str,
    /// The event already read as designed before this task (a control row).
    control: bool,
    name: &'static str,
    kind: EventKind,
    line: String,
    members: Value,
}

fn reads() -> Vec<Reads> {
    let ticket = ticket();
    let until = at_nanos() + time::Duration::hours(1);
    vec![
        Reads {
            label: "closed",
            control: true,
            name: "closed",
            kind: EventKind::Closed {
                repository: "x".to_owned(),
                ticket: ticket.clone(),
                run: 7,
            },
            line: format!("repository=\"x\" ticket=\"{TICKET}\" run=7"),
            members: json!({"repository": "x", "ticket": TICKET, "run": 7}),
        },
        Reads {
            label: "handed_back",
            control: true,
            name: "handed_back",
            kind: EventKind::HandedBack {
                repository: "x".to_owned(),
                ticket: ticket.clone(),
                run: 7,
                reason: "not_closable".to_owned(),
            },
            line: format!("repository=\"x\" ticket=\"{TICKET}\" run=7 reason=\"not_closable\""),
            members: json!({"repository": "x", "ticket": TICKET, "run": 7, "reason": "not_closable"}),
        },
        Reads {
            label: "close_stopped",
            control: true,
            name: "close_stopped",
            kind: EventKind::CloseStopped {
                repository: "x".to_owned(),
                ticket: ticket.clone(),
                run: 7,
                code: "unlock_required".to_owned(),
            },
            line: format!("repository=\"x\" ticket=\"{TICKET}\" run=7 code=\"unlock_required\""),
            members: json!({"repository": "x", "ticket": TICKET, "run": 7, "code": "unlock_required"}),
        },
        Reads {
            label: "stuck",
            control: true,
            name: "stuck",
            kind: EventKind::Stuck {
                repository: "x".to_owned(),
                ticket: ticket.clone(),
                run: 7,
                reason: "no_commits".to_owned(),
            },
            line: format!("repository=\"x\" ticket=\"{TICKET}\" run=7 reason=\"no_commits\""),
            members: json!({"repository": "x", "ticket": TICKET, "run": 7, "reason": "no_commits"}),
        },
        Reads {
            label: "ending_run, timed out",
            control: true,
            name: "ending_run",
            kind: EventKind::EndingRun {
                worker: "Ada".to_owned(),
                repository: "x".to_owned(),
                ticket: ticket.clone(),
                run: 7,
                cause: Ending::TimedOut,
            },
            line: format!(
                "worker=\"Ada\" repository=\"x\" ticket=\"{TICKET}\" run=7 cause=\"timed_out\""
            ),
            members: json!({"worker": "Ada", "repository": "x", "ticket": TICKET, "run": 7, "cause": "timed_out"}),
        },
        Reads {
            label: "ending_run, stopped",
            control: true,
            name: "ending_run",
            kind: EventKind::EndingRun {
                worker: "Ada".to_owned(),
                repository: "x".to_owned(),
                ticket: ticket.clone(),
                run: 7,
                cause: Ending::Stopped,
            },
            line: format!(
                "worker=\"Ada\" repository=\"x\" ticket=\"{TICKET}\" run=7 cause=\"stopped\""
            ),
            members: json!({"worker": "Ada", "repository": "x", "ticket": TICKET, "run": 7, "cause": "stopped"}),
        },
        Reads {
            label: "backing_off",
            control: true,
            name: "backing_off",
            kind: EventKind::BackingOff {
                worker: "Ada".to_owned(),
                reason: "rate_limited".to_owned(),
                until,
            },
            line: format!("worker=\"Ada\" reason=\"rate_limited\" until=\"{LATER_TEXT}\""),
            members: json!({"worker": "Ada", "reason": "rate_limited", "until": LATER_TEXT}),
        },
        Reads {
            label: "cleared, with the parts it cleared",
            control: false,
            name: "cleared",
            kind: EventKind::Cleared {
                repository: "x".to_owned(),
                ticket: ticket.clone(),
                request: 3,
                cleared: vec![ClearPart::Flag, ClearPart::Stuck],
                result: "cleared".to_owned(),
            },
            line: format!(
                "repository=\"x\" ticket=\"{TICKET}\" request=3 cleared=[\"flag\",\"stuck\"] result=\"cleared\""
            ),
            members: json!({"repository": "x", "ticket": TICKET, "request": 3, "cleared": ["flag", "stuck"], "result": "cleared"}),
        },
        Reads {
            label: "cleared, with none",
            control: false,
            name: "cleared",
            kind: EventKind::Cleared {
                repository: "x".to_owned(),
                ticket,
                request: 4,
                cleared: Vec::new(),
                result: "park_unresolved".to_owned(),
            },
            line: format!(
                "repository=\"x\" ticket=\"{TICKET}\" request=4 cleared=[] result=\"park_unresolved\""
            ),
            members: json!({"repository": "x", "ticket": TICKET, "request": 4, "cleared": [], "result": "park_unresolved"}),
        },
        Reads {
            label: "stopping once",
            control: false,
            name: "stopping",
            kind: EventKind::Stopping {
                reason: StopReason::Once,
            },
            line: "reason=\"once\"".to_owned(),
            members: json!({"reason": "once"}),
        },
        Reads {
            label: "stopped once",
            control: false,
            name: "stopped",
            kind: EventKind::Stopped {
                reason: StopReason::Once,
                code: StopReason::Once.code(),
            },
            line: "reason=\"once\" code=\"ok\"".to_owned(),
            members: json!({"reason": "once", "code": "ok"}),
        },
        Reads {
            label: "stopping idle",
            control: false,
            name: "stopping",
            kind: EventKind::Stopping {
                reason: StopReason::Idle,
            },
            line: "reason=\"idle\"".to_owned(),
            members: json!({"reason": "idle"}),
        },
        Reads {
            label: "stopped idle",
            control: false,
            name: "stopped",
            kind: EventKind::Stopped {
                reason: StopReason::Idle,
                code: StopReason::Idle.code(),
            },
            line: "reason=\"idle\" code=\"ok\"".to_owned(),
            members: json!({"reason": "idle", "code": "ok"}),
        },
    ]
}

/// K-15: each event the Events section adds, and `stopped` with the two new
/// reasons, as one line and as one JSON object with the members the design
/// gives, in the order it gives them. Events, like notices, carry no path, ref
/// name, commit ID or system text, so the members are what is listed and no
/// more.
#[test]
fn each_event_reads_as_designed() {
    let mut rows = Rows::new();
    for row in reads() {
        let mut checks = Checks::new();
        let event = event(row.kind.clone());
        checks.equal(
            "the line",
            event.to_line(),
            format!("{AT_TEXT} {} {}", row.name, row.line),
        );
        let json = event.to_json();
        let mut expected = row.members.clone();
        expected["event"] = json!(row.name);
        expected["at"] = json!(AT_TEXT);
        checks.equal(
            "the object",
            serde_json::from_str::<Value>(&json).ok(),
            Some(expected),
        );
        checks.that("on one line", !json.contains('\n'));
        let label = if row.control {
            format!("(control) {}", row.label)
        } else {
            row.label.to_owned()
        };
        rows.checked(&label, checks);
    }
    rows.finish();
}

/// `stopped` and `stopping` of the two reasons are not told: a notice goes to
/// the operator for a cause, and a stop by `once` or `idle` is the operator's
/// own asking (K-12).
#[test]
fn once_and_idle_are_not_causes() {
    let mut rows = Rows::new();
    for reason in [StopReason::Once, StopReason::Idle] {
        let mut checks = Checks::new();
        checks.equal(
            "the text",
            reason.as_str(),
            if reason == StopReason::Once {
                "once"
            } else {
                "idle"
            },
        );
        checks.equal("the code", reason.code(), ResultCode::Ok);
        rows.checked(reason.as_str(), checks);
    }
    rows.finish();
}

// -- the world of a run -----------------------------------------------------

/// Two tickets on their own published branches, a worker for each name.
fn two_tickets(workers: &[&str]) -> (RunWorld, ItemId, ItemId) {
    let rw = RunWorld::new(workers);
    let (first, second) = (rw.ticket(0), rw.ticket(1));
    rw.person().adds_ticket(&second);
    rw.with_published_branch(&first);
    rw.with_published_branch(&second);
    (rw, first, second)
}

/// Takes the dispatcher's lock from under it at the `count`th step of the
/// wait: the row's backstop, so that a row that never stops still ends.
fn lock_lost_at(rw: &RunWorld, count: usize) -> impl FnMut(usize) + 'static {
    let person = rw.person();
    move |at| {
        if at == count {
            person.takes_the_lock();
        }
    }
}

/// `run` with its events collected.
fn running(dispatcher: &mut Dispatcher<'_>) -> (StopReason, Vec<Event>) {
    let mut events = Vec::new();
    let stop = dispatcher.run(
        &mut |event| {
            events.push(event.clone());
            Ok(())
        },
        &|| false,
    );
    (stop, events)
}

fn count(events: &[Event], matches: impl Fn(&EventKind) -> bool) -> usize {
    events.iter().filter(|event| matches(&event.kind)).count()
}

/// Whether the last two events are `stopping` and `stopped`, both for
/// `reason`, the second with the code `ok`.
fn ends_with(events: &[Event], reason: StopReason) -> bool {
    matches!(
        events,
        [
            ..,
            Event {
                kind: EventKind::Stopping { reason: first },
                ..
            },
            Event {
                kind: EventKind::Stopped {
                    reason: second,
                    code: ResultCode::Ok,
                },
                ..
            },
        ] if *first == reason && *second == reason
    )
}

// -- --once -----------------------------------------------------------------

#[test]
fn once_stops_after_the_first_run() {
    table(&[
        (
            "two workers and two tickets: one run begins, reaches the host, ends through its letting go, and the dispatcher stops once; the second worker begins nothing",
            one_run_then_once,
        ),
        (
            "tick by tick: one run begins though two workers have tickets, and the tick that ends it stops once and begins nothing",
            one_run_by_ticks,
        ),
        (
            "a first run that ended without reaching the host is replaced by the next",
            a_first_run_that_did_not_reach_the_host,
        ),
    ]);
}

fn one_run_then_once(checks: &mut Checks) {
    let (rw, first, _) = two_tickets(&["Ada", "Grace"]);
    let opts = Opts::new()
        .until(Until::OneRun)
        .skewed()
        .sleeping(lock_lost_at(&rw, 3000));
    let (stop, events) = drive(&rw, opts, running);
    checks.equal("the dispatcher stops once", stop, StopReason::Once);
    let runs = rw.runs();
    checks.equal("one run began, and no more", runs.len(), 1);
    if let Some(run) = runs.first() {
        checks.equal(
            "it ended through its action and letting go, having reached the host",
            (
                run.step,
                run.reached_host,
                run.ended.clone(),
                run.worker.clone(),
                run.ticket.clone(),
            ),
            (
                RunStep::Ended,
                true,
                Some(RunEnded::Exited(0)),
                "Ada".to_owned(),
                first.clone(),
            ),
        );
    }
    checks.that(
        "letting go was called for it",
        calls::made().contains(&calls::Call::LetGo { run: 1 }),
    );
    checks.equal(
        "run_started was printed once",
        count(&events, |kind| matches!(kind, EventKind::RunStarted { .. })),
        1,
    );
    checks.that(
        "the events end with stopping and stopped, once",
        ends_with(&events, StopReason::Once),
    );
}

fn one_run_by_ticks(checks: &mut Checks) {
    let (rw, first, second) = two_tickets(&["Ada", "Grace"]);
    let opts = Opts::new().until(Until::OneRun).skewed();
    let ticks = drive(&rw, opts, |dispatcher| {
        (0..2).map(|_| dispatcher.tick()).collect::<Vec<_>>()
    });
    checks.equal("the first tick stops for nothing", ticks[0].stop, None);
    checks.equal(
        "the second tick ends the run and stops once",
        ticks[1].stop,
        Some(StopReason::Once),
    );
    checks.equal(
        "only the first ticket ran: Grace's ticket was never taken",
        rw.runs()
            .iter()
            .map(|run| run.ticket.clone())
            .collect::<Vec<_>>(),
        vec![first],
    );
    checks.equal(
        "and the second ticket is held by no one",
        rw.holder(&second),
        None,
    );
}

fn a_first_run_that_did_not_reach_the_host(checks: &mut Checks) {
    let (rw, _, _) = two_tickets(&["Ada", "Grace"]);
    let opts = Opts::new()
        .until(Until::OneRun)
        .host(HostKind::FirstFails)
        .skewed()
        .sleeping(lock_lost_at(&rw, 3000));
    let (stop, events) = drive(&rw, opts, running);
    checks.equal("the dispatcher stops once", stop, StopReason::Once);
    let runs = rw.runs();
    checks.equal(
        "two runs began: the first did not count, and the next took its place",
        runs.len(),
        2,
    );
    checks.equal(
        "the first ended, and did not reach the host",
        runs.first().map(|run| (run.step, run.reached_host)),
        Some((RunStep::Ended, false)),
    );
    checks.equal(
        "the second ended, having reached it",
        runs.get(1).map(|run| (run.step, run.reached_host)),
        Some((RunStep::Ended, true)),
    );
    checks.equal(
        "run_started was printed for each",
        count(&events, |kind| matches!(kind, EventKind::RunStarted { .. })),
        2,
    );
}

// -- --until-idle -----------------------------------------------------------

#[test]
fn until_idle_stops_when_nothing_is_left() {
    table(&[
        (
            "two tickets: both run, until each is stuck, then the dispatcher stops idle",
            two_tickets_then_idle,
        ),
        (
            "nothing to take, nothing owed, nothing running: idle at the first tick",
            nothing_to_do,
        ),
        (
            "(control) a worker that chose a ticket holds it: the tick does not stop",
            a_worker_chose_a_ticket,
        ),
        (
            "an untaken clear request holds it a tick more",
            an_untaken_clear_request,
        ),
        (
            "an owed notice not yet attempted holds it a tick more",
            an_owed_notice_not_attempted,
        ),
        (
            "a worker in backoff holding a ticket holds it a tick more",
            a_backoff_holding_a_ticket,
        ),
        (
            "a worker in backoff holding nothing does not hold it",
            a_backoff_holding_nothing,
        ),
        (
            "a run that waits on a told run: reason does not hold it",
            a_run_that_waits,
        ),
        (
            "a clear that waits on a told run: reason (as production tells it) does not hold it",
            a_clear_that_waits,
        ),
        (
            "(control) a run that waits on nothing told holds it",
            a_run_that_waits_on_nothing,
        ),
        (
            "(control) a run of another ticket that waits does not excuse this run",
            a_wait_of_another_ticket,
        ),
        (
            "a run mid-flight with a stale clear: notice on its ticket holds it",
            a_stale_clear_notice,
        ),
        (
            "a clear notice, even the clear run's own request, excuses no clear run",
            a_clear_notice_excuses_no_clear_run,
        ),
        (
            "a run: wait told under another repository's name does not excuse this run",
            a_wait_of_another_repository,
        ),
        (
            "a run at running holds it, whatever run: subject is told for its ticket",
            a_running_run_with_a_stale_subject,
        ),
        (
            "a run that ended keeping its ticket leaves a subject that excuses no later run at started",
            a_run_after_one_that_waited,
        ),
        (
            "a run at running of a repository factory.toml no longer lists, with its run: subject told, does not hold it",
            a_delisted_run_at_running,
        ),
    ]);
}

fn two_tickets_then_idle(checks: &mut Checks) {
    let (rw, first, second) = two_tickets(&["Ada", "Grace"]);
    let opts = Opts::new()
        .until(Until::Idle)
        .skewed()
        .sleeping(lock_lost_at(&rw, 3000));
    let (stop, events) = drive(&rw, opts, running);
    checks.equal("the dispatcher stops idle", stop, StopReason::Idle);
    let runs = rw.runs();
    checks.equal(
        "each ticket ran twice, as two runs without a commit are counted",
        [&first, &second].map(|ticket| runs.iter().filter(|run| run.ticket == *ticket).count()),
        [2, 2],
    );
    checks.that(
        "every run is over",
        runs.iter().all(|run| run.step == RunStep::Ended),
    );
    checks.that(
        "the events end with stopping and stopped, once",
        ends_with(&events, StopReason::Idle),
    );
}

/// A factory over one repository and no worker, in Cycle 06's non-hosted
/// world: nothing is chosen, so only what a row seeds can hold idleness.
fn bare() -> World {
    let mut world = World::ready(&["alpha"]);
    for agent in &mut world.config.agents {
        agent.workers.clear();
    }
    world
}

fn world_ticket(world: &World) -> ItemId {
    world.first_ticket("alpha").parse().unwrap()
}

struct Quiet;

impl Polls for Quiet {
    fn poll(&mut self, _root: &Path, _request: &RequestId) -> ResultCode {
        ResultCode::Ok
    }
}

thread_local! {
    /// How many of the next commands wait the whole limit and are killed.
    static KILLS: Cell<usize> = const { Cell::new(0) };
}

fn sender(
    _command: Option<&[String]>,
    _notice: &Notice,
    _log: &Path,
    _limit: Duration,
    sleep: &mut dyn FnMut(Duration),
) -> NoticeOutcome {
    let killed = KILLS.with(|kills| {
        let waiting = kills.get();
        kills.set(waiting.saturating_sub(1));
        waiting > 0
    });
    if killed {
        sleep(THIRTY);
        NoticeOutcome::Killed
    } else {
        NoticeOutcome::Sent
    }
}

/// Builds a non-hosted dispatcher over `world` that stops idle, and runs
/// `body` with it.
fn quiet<R>(world: &World, body: impl FnOnce(&mut Dispatcher<'_>) -> R) -> R {
    let lock = FactoryLock::acquire(&world.lock_path()).unwrap();
    let mut polls = Quiet;
    let calls = RefCell::new(Vec::<Duration>::new());
    let mut sleep = |duration: Duration| calls.borrow_mut().push(duration);
    let mut dispatcher = Dispatcher::new(
        &world.service,
        &world.store,
        DispatcherOptions {
            directory: &world.directory,
            config: &world.config,
            clock: world.clock.clone(),
            started_nanos: i128::from(T0) * 1_000_000_000,
            dry_run: false,
            prompts: None,
        },
        Some(&lock),
        &mut polls,
        &mut sleep,
    )
    .unwrap()
    .with_sender(sender)
    .until(Until::Idle);
    body(&mut dispatcher)
}

fn nothing_to_do(checks: &mut Checks) {
    let world = bare();
    let tick = quiet(&world, |dispatcher| dispatcher.tick());
    checks.equal(
        "the first tick stops idle",
        tick.stop,
        Some(StopReason::Idle),
    );
}

fn a_worker_chose_a_ticket(checks: &mut Checks) {
    let world = World::ready(&["alpha"]);
    let ticks = quiet(&world, |dispatcher| {
        let first = dispatcher.tick();
        world.clock.set(1);
        (first, dispatcher.tick())
    });
    checks.that(
        "the first tick says what Ada would take",
        ticks
            .0
            .events
            .iter()
            .any(|event| matches!(event.kind, EventKind::WouldTake { .. })),
    );
    checks.equal(
        "neither tick stops: Ada still has a ticket to take",
        (ticks.0.stop, ticks.1.stop),
        (None, None),
    );
}

fn an_untaken_clear_request(checks: &mut Checks) {
    let world = bare();
    let ticket = world_ticket(&world);
    world
        .store
        .request_clear(&ticket, &ClearListing::default(), TestClock::at(0))
        .unwrap();
    let (held, then) = quiet(&world, |dispatcher| {
        let held = dispatcher.tick();
        world.store.take_clear_requests().unwrap();
        world.clock.set(1);
        (held, dispatcher.tick())
    });
    checks.equal("a request nobody took holds it", held.stop, None);
    checks.equal(
        "the next tick, the request taken, stops idle",
        then.stop,
        Some(StopReason::Idle),
    );
}

fn an_owed_notice_not_attempted(checks: &mut Checks) {
    let world = bare();
    let ticket = world_ticket(&world);
    // Three notices are owed by a run that ended; the first two commands wait
    // their whole limit, which spends the tick's budget before the third.
    let notices: Vec<OwedNotice> = ["close:alpha:a:1", "close:alpha:b:1", "close:alpha:c:1"]
        .iter()
        .enumerate()
        .map(|(position, subject)| OwedNotice {
            subject: (*subject).to_owned(),
            source: world.url("alpha"),
            ticket: ticket.clone(),
            audience: Audience::Operator,
            reason: "stopped".to_owned(),
            detail: None,
            created_at: TestClock::at(10 + i64::try_from(position).unwrap()),
        })
        .collect();
    ended_run(
        &world,
        &ticket,
        StepChange {
            notices,
            ..StepChange::default()
        },
    );
    KILLS.with(|kills| kills.set(2));
    let (held, then) = quiet(&world, |dispatcher| {
        let held = dispatcher.tick();
        world.clock.set(1);
        (held, dispatcher.tick())
    });
    checks.equal(
        "the third notice is not attempted: the tick does not stop",
        held.stop,
        None,
    );
    checks.equal(
        "the next tick attempts it, and stops idle",
        then.stop,
        Some(StopReason::Idle),
    );
}

/// A run of Ada's on `ticket` that ended, the ticket held for her, with
/// `change` written in the end's transaction.
fn ended_run(world: &World, ticket: &ItemId, change: StepChange) -> i64 {
    let run = world
        .store
        .start_run(
            &world.url("alpha"),
            ticket,
            "implementer",
            "Ada",
            RunKind::Run,
            TestClock::at(0),
        )
        .unwrap();
    world
        .store
        .advance(
            run,
            RunStep::Ended,
            TestClock::at(0),
            &StepChange {
                ended: Some(RunEnded::Exited(0)),
                outcome: Some(RunOutcome::NoChange),
                reached_host: Some(true),
                ..change
            },
        )
        .unwrap();
    run
}

fn backoff_of_ada() -> StepChange {
    StepChange {
        backoff: Some(Backoff {
            worker: "Ada".to_owned(),
            reason: "rate_limited".to_owned(),
            since: TestClock::at(0),
            until: TestClock::at(100),
        }),
        ..StepChange::default()
    }
}

fn a_backoff_holding_a_ticket(checks: &mut Checks) {
    let world = bare();
    let ticket = world_ticket(&world);
    ended_run(&world, &ticket, backoff_of_ada());
    let (held, then) = quiet(&world, |dispatcher| {
        let held = dispatcher.tick();
        world.clock.set(200);
        (held, dispatcher.tick())
    });
    checks.equal(
        "Ada, in backoff, holds a ticket: the tick does not stop",
        held.stop,
        None,
    );
    checks.equal(
        "the backoff over, the next tick stops idle",
        then.stop,
        Some(StopReason::Idle),
    );
}

fn a_backoff_holding_nothing(checks: &mut Checks) {
    let world = bare();
    let ticket = world_ticket(&world);
    ended_run(&world, &ticket, backoff_of_ada());
    world
        .store
        .update_ticket_state(&world.url("alpha"), &ticket, &TicketChange::Release)
        .unwrap();
    let tick = quiet(&world, |dispatcher| dispatcher.tick());
    checks.equal(
        "Ada in backoff holds nothing: the first tick stops idle",
        tick.stop,
        Some(StopReason::Idle),
    );
}

/// A run of Ada's at `holding` on `ticket`, the ticket held for her.
fn unended_run(world: &World, ticket: &ItemId) -> i64 {
    world
        .store
        .start_run(
            &world.url("alpha"),
            ticket,
            "implementer",
            "Ada",
            RunKind::Run,
            TestClock::at(0),
        )
        .unwrap()
}

fn told(world: &World, subject: &str) {
    world
        .store
        .notice_told(subject, "operator", "busy", TestClock::at(0), false)
        .unwrap();
}

fn a_run_that_waits(checks: &mut Checks) {
    let world = bare();
    let ticket = world_ticket(&world);
    unended_run(&world, &ticket);
    told(&world, &format!("run:alpha:{ticket}"));
    let tick = quiet(&world, |dispatcher| dispatcher.tick());
    checks.equal(
        "an unended run waiting on a told run: reason does not hold it",
        tick.stop,
        Some(StopReason::Idle),
    );
}

fn a_clear_that_waits(checks: &mut Checks) {
    let world = bare();
    let ticket = world_ticket(&world);
    let request = world
        .store
        .request_clear(&ticket, &ClearListing::default(), TestClock::at(0))
        .unwrap();
    world
        .store
        .start_clears(&ticket, request, &[world.url("alpha")], TestClock::at(0))
        .unwrap();
    // A clear run's waits are told under `run:`, through `waits_on`.
    told(&world, &format!("run:alpha:{ticket}"));
    let tick = quiet(&world, |dispatcher| dispatcher.tick());
    checks.equal(
        "an unended clear waiting on its told run: reason does not hold it",
        tick.stop,
        Some(StopReason::Idle),
    );
}

fn a_run_that_waits_on_nothing(checks: &mut Checks) {
    let world = bare();
    let ticket = world_ticket(&world);
    unended_run(&world, &ticket);
    let tick = quiet(&world, |dispatcher| dispatcher.tick());
    checks.equal(
        "an unended run that waits on nothing told holds it",
        tick.stop,
        None,
    );
}

/// A `clear:` notice is the owed end of an ended clear run: it is no wait, so
/// a stale one, or a sibling clear run's, excuses no run of the ticket.
fn a_stale_clear_notice(checks: &mut Checks) {
    let world = bare();
    let ticket = world_ticket(&world);
    unended_run(&world, &ticket);
    told(&world, &format!("clear:alpha:{ticket}:1"));
    let tick = quiet(&world, |dispatcher| dispatcher.tick());
    checks.equal(
        "a run mid-flight with a stale clear: notice on its ticket holds it",
        tick.stop,
        None,
    );
}

fn a_clear_notice_excuses_no_clear_run(checks: &mut Checks) {
    let world = bare();
    let ticket = world_ticket(&world);
    let request = world
        .store
        .request_clear(&ticket, &ClearListing::default(), TestClock::at(0))
        .unwrap();
    world
        .store
        .start_clears(&ticket, request, &[world.url("alpha")], TestClock::at(0))
        .unwrap();
    told(&world, &format!("clear:alpha:{ticket}:{request}"));
    let tick = quiet(&world, |dispatcher| dispatcher.tick());
    checks.equal(
        "a clear run that waits on nothing it told holds it, whatever clear: notice exists",
        tick.stop,
        None,
    );
}

fn a_wait_of_another_repository(checks: &mut Checks) {
    let world = bare();
    let ticket = world_ticket(&world);
    unended_run(&world, &ticket);
    told(&world, &format!("run:beta:{ticket}"));
    let tick = quiet(&world, |dispatcher| dispatcher.tick());
    checks.equal(
        "a run: wait told under another repository's name does not excuse this run",
        tick.stop,
        None,
    );
}

/// A run in progress waits on nothing, whatever `run:` subject its ticket
/// still has from a wait that is over (K-12).
fn a_running_run_with_a_stale_subject(checks: &mut Checks) {
    let world = bare();
    let ticket = world_ticket(&world);
    let run = unended_run(&world, &ticket);
    world
        .store
        .advance(
            run,
            RunStep::Running,
            TestClock::at(0),
            &StepChange::default(),
        )
        .unwrap();
    told(&world, &format!("run:alpha:{ticket}"));
    let tick = quiet(&world, |dispatcher| dispatcher.tick());
    checks.equal(
        "a run at running with a told run: subject holds it",
        tick.stop,
        None,
    );
}

/// A run that waited, was ended with the ticket kept, and a new run of the
/// ticket: the new run, at `started`, is not excused by the old wait.
fn a_run_after_one_that_waited(checks: &mut Checks) {
    let world = bare();
    let ticket = world_ticket(&world);
    ended_run(&world, &ticket, StepChange::default());
    told(&world, &format!("run:alpha:{ticket}"));
    let run = unended_run(&world, &ticket);
    world
        .store
        .advance(
            run,
            RunStep::Started,
            TestClock::at(0),
            &StepChange::default(),
        )
        .unwrap();
    let tick = quiet(&world, |dispatcher| dispatcher.tick());
    checks.equal(
        "the new run at started holds it, the old wait's subject notwithstanding",
        tick.stop,
        None,
    );
}

/// A run of a repository `factory.toml` no longer lists never leaves its step
/// (`repository_not_listed`): it is excused by its told subject, as before.
fn a_delisted_run_at_running(checks: &mut Checks) {
    let world = bare();
    let ticket = world_ticket(&world);
    let run = unended_run(&world, &ticket);
    world
        .store
        .advance(
            run,
            RunStep::Running,
            TestClock::at(0),
            &StepChange::default(),
        )
        .unwrap();
    told(&world, &format!("run:alpha:{ticket}"));
    let mut config = world.config.clone();
    config.repositories.clear();
    let lock = FactoryLock::acquire(&world.lock_path()).unwrap();
    let mut polls = Quiet;
    let mut sleep = |_: Duration| {};
    let mut dispatcher = Dispatcher::new(
        &world.service,
        &world.store,
        DispatcherOptions {
            directory: &world.directory,
            config: &config,
            clock: world.clock.clone(),
            started_nanos: i128::from(T0) * 1_000_000_000,
            dry_run: false,
            prompts: None,
        },
        Some(&lock),
        &mut polls,
        &mut sleep,
    )
    .unwrap()
    .with_sender(sender)
    .until(Until::Idle);
    let tick = dispatcher.tick();
    checks.equal(
        "a run at running of a delisted repository with its run: subject told: the tick stops idle",
        tick.stop,
        Some(StopReason::Idle),
    );
}

fn a_wait_of_another_ticket(checks: &mut Checks) {
    let world = bare();
    let ticket = world_ticket(&world);
    let other: ItemId = "01ARZ3NDEKTSV4RRFFQ69G5FAV".parse().unwrap();
    unended_run(&world, &ticket);
    told(&world, &format!("run:alpha:{other}"));
    let tick = quiet(&world, |dispatcher| dispatcher.tick());
    checks.equal(
        "the told wait is another ticket's: the run holds it",
        tick.stop,
        None,
    );
}

// -- neither ----------------------------------------------------------------

/// The control: a dispatcher given neither goes on after one run reached the
/// host, and after every ticket is stuck and nothing is left to do, until a
/// cause stops it (here, a lost lock at a step of the wait).
#[test]
fn neither_stops_a_dispatcher_without_them() {
    table(&[
        (
            "control: with neither, runs go on past the first, and the dispatcher waits when nothing is left, until a cause stops it",
            runs_go_on,
        ),
        (
            "control: with neither, a quiet world does not stop at its first tick",
            a_quiet_world_goes_on,
        ),
    ]);
}

fn runs_go_on(checks: &mut Checks) {
    let (rw, first, second) = two_tickets(&["Ada", "Grace"]);
    let opts = Opts::new().skewed().sleeping(lock_lost_at(&rw, 3000));
    let (stop, events) = drive(&rw, opts, running);
    checks.equal("only the lost lock stops it", stop, StopReason::LockLost);
    let runs = rw.runs();
    checks.equal(
        "both tickets ran to the end, twice each",
        [&first, &second].map(|ticket| runs.iter().filter(|run| run.ticket == *ticket).count()),
        [2, 2],
    );
    checks.that(
        "the events end with stopping and stopped for the lost lock",
        matches!(
            events.as_slice(),
            [
                ..,
                Event {
                    kind: EventKind::Stopping {
                        reason: StopReason::LockLost
                    },
                    ..
                },
                Event {
                    kind: EventKind::Stopped {
                        reason: StopReason::LockLost,
                        ..
                    },
                    ..
                },
            ]
        ),
    );
}

fn a_quiet_world_goes_on(checks: &mut Checks) {
    let world = bare();
    let lock = FactoryLock::acquire(&world.lock_path()).unwrap();
    let mut polls = Quiet;
    let mut sleep = |_: Duration| {};
    let mut dispatcher = Dispatcher::new(
        &world.service,
        &world.store,
        DispatcherOptions {
            directory: &world.directory,
            config: &world.config,
            clock: world.clock.clone(),
            started_nanos: i128::from(T0) * 1_000_000_000,
            dry_run: false,
            prompts: None,
        },
        Some(&lock),
        &mut polls,
        &mut sleep,
    )
    .unwrap();
    let stops: Vec<Option<StopReason>> = (0..3)
        .map(|at| {
            world.clock.set(at);
            dispatcher.tick().stop
        })
        .collect();
    checks.equal("no tick stops", stops, vec![None, None, None]);
}
