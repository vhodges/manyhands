//! Restart (K-13, design Part H): `each_step_finishes_once`.
//!
//! A dispatcher that stopped at any point of a run is replaced by a new one
//! over the same store, folders and clone, and the run is finished exactly
//! once. Each row stops a world's run with a fail point (`run::stop_at`, R-20)
//! at a step's start, at a write's call (after it is owed and before it is
//! sent) or before its `paid`, builds a new `Dispatcher` over the same store,
//! folders and clone, ticks it until the run ends, and checks what the run
//! came to: its end and outcome, that every published branch holds each
//! commit once (the branches' commits, as a multiset of their messages, are
//! those of the same world's uninterrupted run), that a refused run published
//! nothing, that the guard was not asked again for a persisted pass, that an
//! owed write was sent again under its own ID and its reservation is free
//! afterwards, and that the host was never started a second time for the same
//! run (ruling 11-2).
//!
//! The worlds, the worker's scripts and the checks are those of
//! `run_tests`, whose items this module reaches. Every world is real: a clone
//! that publishes through the seam to a bare repository on disk. Like the
//! tables of `run_tests` the test runs every row and names each that was red.
//!
//! The module is Unix-only: the exchange's folders are (R-28).

#![cfg(unix)]

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

use git2::Oid;
use time::OffsetDateTime;

use super::run::{
    self, calls,
    crash::{Point, Where},
};
use super::run_tests::{
    AGENT, AGENT_TAKING_OPEN, HostKind, MadeHandle, OTHER_QUEUE, Opts, PERSON_BODY, RunWorld,
    Script, WORKER_BODY, WireHandle, assigned, branch_ref, comments_and_makes_a_ticket, commits_as,
    drive, edits_the_body, events_of, notice_reasons, once, only_the_ticket_is_published,
    parked_run, polled_between, reaches, refused_and_let_go, released, seeded, sets_the_status,
    the_run_tip_is_not_published, ticket_file,
};
use super::table_tests::{Checks, Rows};
use super::{
    Event, EventKind, FactoryIdentity, OwedKind, RunEnded, RunOutcome, RunRequest, RunStep,
    TickResult, TicketChange,
};
use crate::canonical::ItemId;
use crate::results::ResultCode;

/// The first run of every world has this ID: each row builds a new store.
const RUN: i64 = 1;

/// How many ticks a dispatcher is given before a row is red for not getting
/// anywhere.
const TICKS: usize = 8;

/// What a row's world is, and what its worker does.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Scenario {
    /// A ticket on its own branch that names no worker, behind a moved
    /// primary: the run writes the worker record and brings the primary in
    /// before it starts, passes with a status the agent no longer takes, and
    /// lets the ticket go. Every owed write of every step is made.
    Pass,
    /// `Pass`, with a person publishing to the ticket's branch just before the
    /// run's own synchronization, which then answers `merge_required` with its
    /// reservation held: the stopped synchronization's path (K-12, R-30).
    Stopped,
    /// The worker commits as another identity: the guard refuses.
    Refusal,
    /// A person pushes a conflicting edit while the run goes: the ticket
    /// parks.
    Conflict,
    /// A worker that holds a ticket that matches nothing: a `release` run.
    Release,
    /// The run makes a ticket of its own and the primary moves meanwhile.
    NewTicket,
}

/// Which uninterrupted run a row's published branches are compared with.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Control {
    /// The scenario's run, to its end.
    Whole(Scenario),
    /// The scenario's world with a host that never starts: only what the
    /// steps before the host publish.
    BeforeTheHost(Scenario),
}

/// What a row expects of the run.
#[derive(Clone)]
struct Expect {
    ended: RunEnded,
    outcome: RunOutcome,
    /// How many times the host was started for the run, over both
    /// dispatchers.
    started: usize,
    /// How many times the guard was asked, over both dispatchers.
    guards: usize,
    /// How many times the host was asked to pack out (only the new
    /// dispatcher asks, in these rows).
    packs: usize,
    /// What the operator was told, by reason, over both dispatchers. A flag
    /// and a park are told by their own rows' checks.
    notices: &'static [&'static str],
    control: Control,
}

struct Row {
    label: &'static str,
    scenario: Scenario,
    at: Point,
    /// How many of the first packs out the new dispatcher's host fails.
    failing_packs: usize,
    expect: Expect,
}

/// A world, and what a row needs to know about it.
struct Built {
    rw: RunWorld,
    ticket: ItemId,
    base: Oid,
    /// What a person published while the run went (the conflicting edit, the
    /// late commit).
    theirs: Rc<Cell<Option<Oid>>>,
}

fn build(scenario: Scenario) -> Built {
    let theirs = Rc::new(Cell::new(None));
    let (rw, ticket, base) = match scenario {
        Scenario::Pass | Scenario::Stopped => {
            let rw = RunWorld::with_agent(&["Ada"], AGENT_TAKING_OPEN);
            let ticket = rw.ticket(0);
            let base = rw.with_published_branch(&ticket);
            rw.person().moves_primary("other.txt", "other\n");
            rw.seed_run("Ada", &ticket);
            (rw, ticket, base)
        }
        Scenario::Refusal => {
            let (rw, ticket, _, base) = seeded();
            (rw, ticket, base)
        }
        Scenario::Conflict => {
            let (rw, ticket, _, base) = assigned(false);
            (rw, ticket, base)
        }
        Scenario::NewTicket => {
            let (rw, ticket, _, base) = assigned(true);
            (rw, ticket, base)
        }
        Scenario::Release => {
            let rw = RunWorld::new(&["Ada"]);
            let ticket = rw.ticket(0);
            let base = rw.with_branch(&ticket, OTHER_QUEUE, Some("Ada"));
            rw.world
                .store
                .update_ticket_state(
                    &rw.source(),
                    &ticket,
                    &TicketChange::Hold {
                        worker: "Ada".to_owned(),
                        since: OffsetDateTime::now_utc(),
                    },
                )
                .unwrap();
            (rw, ticket, base)
        }
    };
    Built {
        rw,
        ticket,
        base,
        theirs,
    }
}

/// Whether the world's run is over.
fn is_over(rw: &RunWorld) -> bool {
    rw.world
        .store
        .run_progress(RUN)
        .unwrap()
        .is_some_and(|progress| progress.step == RunStep::Ended)
}

/// What the worker does, for a scenario.
fn script(scenario: Scenario, built: &Built) -> Option<Script> {
    let ticket = &built.ticket;
    match scenario {
        Scenario::Pass | Scenario::Stopped => Some(once(sets_the_status(ticket, "review_ready"))),
        Scenario::Refusal => Some(commits_as(FactoryIdentity::worker("Mallory"))),
        Scenario::Conflict => Some(once(edits_the_body(ticket, WORKER_BODY))),
        Scenario::NewTicket => Some(once(comments_and_makes_a_ticket(
            ticket,
            &MadeHandle::default(),
        ))),
        Scenario::Release => None,
    }
}

/// Who a dispatcher is in a row.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    /// The one that stops, and an uninterrupted one: the world's person acts
    /// when the run ends.
    First,
    /// The new one, over the same store, folders and clone.
    Second { with_the_worker: bool },
}

/// What the dispatchers of a row share: what the publisher was sent, the
/// hosts started and the packs out asked for.
#[derive(Default)]
struct Shared {
    wire: WireHandle,
    starts: Rc<RefCell<Vec<RunRequest>>>,
    packs: Rc<Cell<usize>>,
}

fn opts(scenario: Scenario, built: &Built, shared: &Shared, role: Role) -> Opts {
    let mut opts = Opts::new()
        .wire(&shared.wire)
        .starts(&shared.starts)
        .packs(&shared.packs);
    if role
        == (Role::Second {
            with_the_worker: false,
        })
    {
        return opts;
    }
    if let Some(script) = script(scenario, built) {
        opts = opts.harness(script);
    }
    if role != Role::First {
        return opts;
    }
    let person = built.rw.person();
    let (theirs, ticket) = (built.theirs.clone(), built.ticket.clone());
    match scenario {
        Scenario::Stopped => {
            // The run's second synchronization (the first is the one that
            // writes the record before the run starts) finds the branch moved.
            shared.wire.before_sync(2, move || {
                theirs.set(Some(person.pushes_file(
                    &ticket,
                    "late-1.txt",
                    "A late word.\n",
                )));
            });
        }
        Scenario::Conflict => {
            opts = opts.at_the_end(move || {
                theirs.set(Some(person.pushes_ticket(
                    &ticket,
                    "build",
                    PERSON_BODY,
                    true,
                )));
            });
        }
        Scenario::NewTicket => {
            opts = opts.at_the_end(move || {
                person.moves_primary("other.txt", "other\n");
            });
        }
        _ => {}
    }
    opts
}

/// Ticks `dispatcher` until `done` says so or the ticks are used up.
fn tick_until(
    dispatcher: &mut super::Dispatcher<'_>,
    ticks: &mut Vec<TickResult>,
    done: impl Fn() -> bool,
) {
    for _ in 0..TICKS {
        ticks.push(dispatcher.tick());
        if done() {
            return;
        }
    }
}

/// Every branch the published repository holds but the primary, as the
/// messages of the commits it holds beyond the primary and the ticket's
/// branch's beyond `base`, normalized and sorted: a commit made twice shows
/// as a message twice.
fn published_shapes(built: &Built) -> BTreeMap<String, Vec<String>> {
    let rw = &built.rw;
    let bare = rw.bare_repository();
    let main = rw.bare_tip("refs/heads/main");
    let mut shapes = BTreeMap::new();
    for reference in bare.references_glob("refs/heads/*").unwrap() {
        let reference = reference.unwrap();
        let name = reference.name().unwrap().to_owned();
        if name == "refs/heads/main" {
            continue;
        }
        let mut walk = bare.revwalk().unwrap();
        walk.push(reference.target().unwrap()).unwrap();
        if let Some(main) = main {
            walk.hide(main).unwrap();
        }
        if name == branch_ref(&built.ticket) {
            walk.hide(built.base).unwrap();
        }
        let mut messages: Vec<String> = walk
            .map(|oid| {
                let commit = bare.find_commit(oid.unwrap()).unwrap();
                format!(
                    "{}{}",
                    if commit.parent_count() > 1 {
                        "merge: "
                    } else {
                        ""
                    },
                    normalized(commit.summary().unwrap_or_default())
                )
            })
            .collect();
        messages.sort();
        shapes.insert(normalized(&name), messages);
    }
    shapes
}

/// `text` with every item ID (26 characters of Crockford's alphabet in
/// capitals and digits, as a word) replaced by `<id>`.
fn normalized(text: &str) -> String {
    let mut out = String::new();
    let mut word = String::new();
    let flush = |word: &mut String, out: &mut String| {
        let is_id = word.len() == 26
            && word
                .chars()
                .all(|letter| letter.is_ascii_digit() || letter.is_ascii_uppercase());
        out.push_str(if is_id { "<id>" } else { word });
        word.clear();
    };
    for letter in text.chars() {
        if letter.is_ascii_alphanumeric() {
            word.push(letter);
        } else {
            flush(&mut word, &mut out);
            out.push(letter);
        }
    }
    flush(&mut word, &mut out);
    out
}

type Shapes = BTreeMap<String, Vec<String>>;

/// The published branches of an uninterrupted run of the scenario.
fn control_shapes(control: Control) -> Shapes {
    let (Control::Whole(scenario) | Control::BeforeTheHost(scenario)) = control;
    let built = build(scenario);
    let shared = Shared::default();
    let opts = opts(scenario, &built, &shared, Role::First);
    let mut ticks = Vec::new();
    match control {
        Control::Whole(_) => drive(&built.rw, opts, |dispatcher| {
            tick_until(dispatcher, &mut ticks, || is_over(&built.rw));
        }),
        Control::BeforeTheHost(_) => {
            drive(&built.rw, opts.host(HostKind::Refusing), |dispatcher| {
                ticks.push(dispatcher.tick());
            });
        }
    }
    published_shapes(&built)
}

/// How many `run_ended` events `events` hold for `run`.
fn run_ended_count(events: &[Event], run: i64) -> usize {
    events
        .iter()
        .filter(|event| matches!(&event.kind, EventKind::RunEnded { run: number, .. } if *number == run))
        .count()
}

/// One row: the world, the stop, the new dispatcher, and the checks.
fn run_row(row: &Row, controls: &mut HashMap<Control, Shapes>) -> Checks {
    let mut checks = Checks::new();
    // The control first: a world holds the seam, and only one does at a time.
    let wanted = controls
        .entry(row.expect.control)
        .or_insert_with(|| control_shapes(row.expect.control))
        .clone();
    run::crash::forget();
    calls::forget();
    let built = build(row.scenario);
    let rw = &built.rw;
    let shared = Shared::default();
    let run = RUN;

    // The first dispatcher goes on until the process "ends" at the row's
    // point.
    run::stop_at(row.at);
    let mut first_ticks = Vec::new();
    drive(
        rw,
        opts(row.scenario, &built, &shared, Role::First),
        |dispatcher| {
            tick_until(dispatcher, &mut first_ticks, run::crash::fired);
        },
    );
    checks.that(
        "the process ended at the row's point (the point was reached)",
        run::crash::fired(),
    );
    run::crash::forget();
    let stopped = rw.run(run);
    let unpaid: Vec<(i64, String, OwedKind)> = stopped
        .owed
        .iter()
        .filter(|owed| owed.paid_at.is_none())
        .map(|owed| (owed.seq, owed.id.clone(), owed.kind))
        .collect();
    let syncs_before = shared.wire.syncs().len();

    // A new dispatcher over the same store, folders and clone finishes the
    // run.
    let host_starts_in_the_second = matches!(
        row.at.at,
        Where::Step(RunStep::Holding)
            | Where::BeforeCall(RunStep::Holding, _)
            | Where::BeforePaid(RunStep::Holding, _)
    );
    let mut second_opts = opts(
        row.scenario,
        &built,
        &shared,
        Role::Second {
            with_the_worker: host_starts_in_the_second,
        },
    );
    if row.failing_packs > 0 {
        second_opts = second_opts.failing_packs(row.failing_packs);
    }
    let mut second_ticks = Vec::new();
    drive(rw, second_opts, |dispatcher| {
        tick_until(dispatcher, &mut second_ticks, || is_over(rw));
    });
    let events: Vec<Event> = events_of(&first_ticks)
        .into_iter()
        .chain(events_of(&second_ticks))
        .collect();
    let all_ticks: Vec<TickResult> = first_ticks.into_iter().chain(second_ticks).collect();

    // What every row holds.
    let progress = rw.run(run);
    checks.equal(
        "the run is over, with the end and the outcome",
        (progress.step, progress.ended.clone(), progress.outcome),
        (
            RunStep::Ended,
            Some(row.expect.ended.clone()),
            Some(row.expect.outcome),
        ),
    );
    checks.equal("the run ended once", run_ended_count(&events, run), 1);
    checks.equal(
        "nothing is owed",
        progress
            .owed
            .iter()
            .filter(|owed| owed.paid_at.is_none())
            .count(),
        0,
    );
    for (seq, id, kind) in &unpaid {
        checks.that(
            "an owed write was sent again under its own ID and paid",
            progress
                .owed
                .iter()
                .any(|owed| owed.seq == *seq && owed.id == *id && owed.paid_at.is_some()),
        );
        if *kind == OwedKind::Sync {
            checks.equal(
                "the first synchronization after the restart is under the owed request",
                shared
                    .wire
                    .syncs()
                    .get(syncs_before)
                    .map(|(_, request)| request.to_string()),
                Some(id.clone()),
            );
        }
    }
    let starts: Vec<RunRequest> = shared
        .starts
        .borrow()
        .iter()
        .filter(|request| request.run == run)
        .cloned()
        .collect();
    checks.equal(
        "the host was started for the run as many times as it should be (never twice)",
        starts.len(),
        row.expect.started,
    );
    checks.equal(
        "the guard was asked as often as it should be (not again for a persisted pass)",
        calls::guards(),
        row.expect.guards,
    );
    checks.equal(
        "the host was asked to pack out as often as it should be",
        shared.packs.get(),
        row.expect.packs,
    );
    if matches!(
        row.scenario,
        Scenario::Pass | Scenario::Stopped | Scenario::NewTicket
    ) {
        let printed = events
            .iter()
            .filter(|event| {
                matches!(&event.kind, EventKind::Published { run: number, .. } if *number == run)
            })
            .count();
        let published = row.expect.outcome == RunOutcome::Published;
        checks.equal(
            "published is printed once, except where the step was written and the print lost with the process (11-3: it is not printed again)",
            printed,
            usize::from(published && row.at.at != Where::AfterPublishedWrite),
        );
        checks.equal(
            "the operator is told what the row says, and nothing else",
            notice_reasons(rw),
            row.expect
                .notices
                .iter()
                .map(|reason| (*reason).to_owned())
                .collect::<Vec<_>>(),
        );
    }
    checks.equal(
        "every published branch holds each commit once, as the uninterrupted run's do",
        published_shapes(&built),
        wanted,
    );

    // What a scenario holds.
    let ticket = &built.ticket;
    match row.scenario {
        Scenario::Pass | Scenario::Stopped if row.expect.outcome == RunOutcome::Published => {
            checks.that(
                "the published ticket is at the status the run left, and the record is gone",
                rw.published_file(ticket).is_some_and(|text| {
                    text.contains("status: review_ready") && !text.contains("worker:")
                }),
            );
            checks.equal("its hold is released", rw.holder(ticket), None);
            checks.equal(
                "the clone's branch is the published one",
                rw.local_tip(&branch_ref(ticket)),
                rw.bare_tip(&branch_ref(ticket)),
            );
            checks.that("the run's refs are deleted", rw.run_refs(run).is_empty());
        }
        Scenario::Pass | Scenario::Stopped => {
            checks.equal(
                "the ticket matches its agent still, so it stays held",
                rw.holder(ticket),
                Some("Ada".to_owned()),
            );
            checks.that(
                "and nothing of the run was published: the status is the one it began at",
                rw.published_file(ticket)
                    .is_some_and(|text| text.contains("status: open")),
            );
        }
        Scenario::Refusal => {
            refused_and_let_go(
                &mut checks,
                rw,
                ticket,
                run,
                &all_ticks,
                ("1", "author_not_worker"),
                built.base,
            );
            checks.equal(
                "the flag was told once, and nothing else",
                notice_reasons(rw),
                vec!["author_not_worker".to_owned()],
            );
        }
        Scenario::Conflict => {
            parked_run(
                &mut checks,
                rw,
                ticket,
                run,
                &events,
                "conflict",
                Some(&ticket_file(ticket)),
            );
            checks.equal(
                "nothing of the ticket is published: its branch is the person's",
                rw.bare_tip(&branch_ref(ticket)),
                built.theirs.get(),
            );
            only_the_ticket_is_published(&mut checks, rw, ticket);
        }
        Scenario::Release => {
            released(
                &mut checks,
                rw,
                ("Ada", AGENT),
                ticket,
                &all_ticks,
                built.base,
            );
            checks.equal("no run but the release was begun", rw.runs().len(), 1);
        }
        Scenario::NewTicket => {
            let new = progress
                .pass
                .as_ref()
                .map(|pass| pass.new_tickets.clone())
                .unwrap_or_default();
            checks.equal("the pass names one new ticket", new.len(), 1);
            checks.that(
                "and it is published",
                new.iter()
                    .all(|new| rw.bare_tip(&branch_ref(new)).is_some()),
            );
            checks.equal(
                "nobody holds it",
                new.first().and_then(|new| rw.holder(new)),
                None,
            );
        }
    }
    if row.scenario == Scenario::Stopped {
        // The stop is finished by its first answer: the repository is polled
        // and the branches brought in again before a new request, and the
        // cancelled request is not told as a wait (K-12, R-30).
        let requests = shared.wire.sync_requests();
        checks.equal(
            "four requests: the record's, the stopped one, a new one, and the removal of the record",
            requests.len(),
            4,
        );
        checks.that(
            "a poll came between the stopped request and the new one",
            requests.len() >= 3 && polled_between(&shared.wire, requests[1], requests[2]),
        );
        checks.that(
            "the stopped request was cancelled",
            shared.wire.cancels() >= 1,
        );
        let bare = rw.bare_repository();
        checks.that(
            "the published branch holds the person's late commit",
            rw.bare_tip(&branch_ref(ticket)).is_some_and(|tip| {
                built
                    .theirs
                    .get()
                    .is_some_and(|late| reaches(&bare, tip, late))
            }),
        );
    }
    if row.scenario == Scenario::Refusal {
        the_run_tip_is_not_published(&mut checks, rw, ticket, run);
    }

    // The reservation is free: a poll, which a pending synchronization or a
    // pending lifecycle row would make answer otherwise, goes.
    checks.equal(
        "the reservation is free afterwards: a poll answers ok",
        rw.poll_code(),
        ResultCode::Ok,
    );
    checks
}

// -- the rows ---------------------------------------------------------------

fn step(step: RunStep) -> Point {
    Point::new(Where::Step(step))
}

fn before_call(step: RunStep, kind: OwedKind) -> Point {
    Point::new(Where::BeforeCall(step, kind))
}

fn before_paid(step: RunStep, kind: OwedKind) -> Point {
    Point::new(Where::BeforePaid(step, kind))
}

fn row(label: &'static str, scenario: Scenario, at: Point, expect: Expect) -> Row {
    Row {
        label,
        scenario,
        at,
        failing_packs: 0,
        expect,
    }
}

/// A pass published, to its end, as the worker's host ran it.
fn whole(guards: usize) -> Expect {
    Expect {
        ended: RunEnded::Exited(0),
        outcome: RunOutcome::Published,
        started: 1,
        guards,
        packs: 0,
        notices: &[],
        control: Control::Whole(Scenario::Pass),
    }
}

/// A run packed out after a restart (ruling 11-1): its end is `interrupted`.
fn interrupted() -> Expect {
    Expect {
        ended: RunEnded::Interrupted,
        packs: 1,
        ..whole(1)
    }
}

fn rows() -> Vec<Row> {
    use OwedKind::{BringIn, Sync, WorkerRecord};
    use RunStep::{
        Holding, Integrated, LettingGo, Parked, Passed, Published, Refused, Returned, Running,
        Started,
    };
    let pass = Scenario::Pass;
    let mut rows = vec![
        // Before a run (K-10): the steps and writes up to the host's start.
        row("holding starts", pass, step(Holding), whole(1)),
        row(
            "holding: the bring-in, before its call",
            pass,
            before_call(Holding, BringIn),
            whole(1),
        ),
        row(
            "holding: the bring-in, before its paid",
            pass,
            before_paid(Holding, BringIn),
            whole(1),
        ),
        row(
            "holding: the worker record, before its call",
            pass,
            before_call(Holding, WorkerRecord),
            whole(1),
        ),
        row(
            "holding: the worker record, before its paid",
            pass,
            before_paid(Holding, WorkerRecord),
            whole(1),
        ),
        row(
            "holding: the synchronization, before its call",
            pass,
            before_call(Holding, Sync),
            whole(1),
        ),
        row(
            "holding: the synchronization, before its paid",
            pass,
            before_paid(Holding, Sync),
            whole(1),
        ),
        // 11-1: a run at `started` whose worker never prepared.
        row(
            "started starts, the host never started: not_this_run, no change",
            pass,
            step(Started),
            Expect {
                ended: RunEnded::Failed("not_this_run".to_owned()),
                outcome: RunOutcome::NoChange,
                started: 0,
                guards: 0,
                packs: 1,
                notices: &[],
                control: Control::BeforeTheHost(Scenario::Pass),
            },
        ),
        // 11-1: a run packed out continues at `returned`, interrupted, and
        // its work is checked.
        row(
            "the host started, step running not written: packed out, interrupted, checked",
            pass,
            Point::new(Where::AfterStart),
            interrupted(),
        ),
        row(
            "running starts, no live handle: packed out, interrupted, checked",
            pass,
            step(Running),
            interrupted(),
        ),
        // After a run (K-11).
        row("returned starts", pass, step(Returned), whole(1)),
        row(
            "the guard answered, nothing persisted: the run is checked again",
            pass,
            Point::new(Where::AfterGuard),
            whole(2),
        ),
        row(
            "passed starts: the persisted pass is not checked again",
            pass,
            step(Passed),
            whole(1),
        ),
        row(
            "passed: the bring-in, before its paid",
            pass,
            before_paid(Passed, BringIn),
            whole(1),
        ),
        row("integrated starts", pass, step(Integrated), whole(1)),
        // 11-3: the step is written and the event is not printed.
        row(
            "published written, published not printed: the end and the outcome are right",
            pass,
            Point::new(Where::AfterPublishedWrite),
            whole(1),
        ),
        row("published starts", pass, step(Published), whole(1)),
        row("letting go starts", pass, step(LettingGo), whole(1)),
        row(
            "letting go: the removal of the record, before its call",
            pass,
            before_call(LettingGo, WorkerRecord),
            whole(1),
        ),
        row(
            "letting go: the removal of the record, before its paid",
            pass,
            before_paid(LettingGo, WorkerRecord),
            whole(1),
        ),
        row(
            "letting go: the synchronization, before its call",
            pass,
            before_call(LettingGo, Sync),
            whole(1),
        ),
        row(
            "letting go: the synchronization, before its paid",
            pass,
            before_paid(LettingGo, Sync),
            whole(1),
        ),
    ];
    // A pack out that fails after a restart waits at `returned`, owed, and
    // is asked again.
    rows.push(Row {
        failing_packs: 1,
        ..row(
            "the host started, packed out badly once after the restart: waits at returned, asks again",
            pass,
            Point::new(Where::AfterStart),
            Expect {
                packs: 2,
                notices: &["pack_failed"],
                ..interrupted()
            },
        )
    });
    // A pack out that fails after a restart, and then answers `not_this_run`:
    // the end was not known, so it is not `interrupted` (ruling 5-1).
    rows.push(Row {
        failing_packs: 1,
        ..row(
            "started starts, packed out badly once after the restart, then not_this_run: failed, no change",
            pass,
            step(Started),
            Expect {
                ended: RunEnded::Failed("not_this_run".to_owned()),
                outcome: RunOutcome::NoChange,
                started: 0,
                guards: 0,
                packs: 2,
                notices: &["pack_failed"],
                control: Control::BeforeTheHost(Scenario::Pass),
            },
        )
    });
    // A synchronization that stopped, with its reservation held.
    let stopped = Scenario::Stopped;
    let after_a_stop = || Expect {
        control: Control::Whole(Scenario::Stopped),
        ..whole(1)
    };
    rows.extend([
        row(
            "stopped synchronization: merge_required recorded, before the cancel",
            stopped,
            Point::new(Where::AfterStopRecorded),
            after_a_stop(),
        ),
        row(
            "stopped synchronization: cancelled and sent again, before paid",
            stopped,
            Point::new(Where::BeforeStoppedPaid),
            after_a_stop(),
        ),
    ]);
    // A refusal.
    let refusal = Scenario::Refusal;
    let refused = |guards| Expect {
        ended: RunEnded::Exited(0),
        outcome: RunOutcome::Refused,
        started: 1,
        guards,
        packs: 0,
        notices: &[],
        control: Control::Whole(Scenario::Refusal),
    };
    rows.extend([row(
        "refusal: refused starts, the flag finished",
        refusal,
        step(Refused),
        refused(1),
    )]);
    // A park.
    let conflict = Scenario::Conflict;
    let parked = || Expect {
        ended: RunEnded::Exited(0),
        outcome: RunOutcome::Parked,
        started: 1,
        guards: 1,
        packs: 0,
        notices: &[],
        control: Control::Whole(Scenario::Conflict),
    };
    rows.extend([row(
        "park: parked starts, the park finished",
        conflict,
        step(Parked),
        parked(),
    )]);
    // A `release` run.
    let release = Scenario::Release;
    let let_go = || Expect {
        ended: RunEnded::NotStarted,
        outcome: RunOutcome::Released,
        started: 0,
        guards: 0,
        packs: 0,
        notices: &[],
        control: Control::Whole(Scenario::Release),
    };
    rows.extend([row(
        "release: letting go starts",
        release,
        step(LettingGo),
        let_go(),
    )]);
    // A pass that makes a ticket.
    let new = Scenario::NewTicket;
    let with_a_new_ticket = || Expect {
        control: Control::Whole(Scenario::NewTicket),
        ..whole(1)
    };
    rows.extend([
        row(
            "new ticket: the new ticket's bring-in, before its call",
            new,
            before_call(Passed, BringIn).nth(2),
            with_a_new_ticket(),
        ),
        row(
            "new ticket: the first synchronization (the new ticket's), before its paid",
            new,
            before_paid(Integrated, Sync),
            with_a_new_ticket(),
        ),
        row(
            "new ticket: the second synchronization (the ticket's), before its call",
            new,
            before_call(Integrated, Sync).nth(2),
            with_a_new_ticket(),
        ),
    ]);
    rows
}

#[test]
fn each_step_finishes_once() {
    let mut controls = HashMap::new();
    let mut report = Rows::new();
    for row in rows() {
        let checks = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            run_row(&row, &mut controls)
        }))
        .unwrap_or_else(|panic| {
            let message = panic
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| panic.downcast_ref::<&str>().map(|text| (*text).to_owned()))
                .unwrap_or_default();
            let mut checks = Checks::new();
            checks.that(&format!("panicked: {message}"), false);
            checks
        });
        report.checked(row.label, checks);
    }
    report.finish();
}
