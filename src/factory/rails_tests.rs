//! The rails and `stop --now` (Cycle 06c, K-8, K-9, decision 5, design Part
//! G): `the_rails` and the tests of the pieces under it.
//!
//! The world is `run_tests`' [`RunWorld`] over the publication seam, driven
//! through the dispatcher's own `tick` and `run`. A run that must stay at
//! `running` until it is asked to end is a `PatientRun`; the clock is the
//! wall clock moved forward by what the test skips (`Opts::skew`) or what the
//! wait's sleeper skips, so that the guard still finds a worker's commits
//! inside a run's window and nothing sleeps (R-29). A table runs all its
//! rows and fails at the end naming each row that did not hold (R-16); a row
//! that pins what stays as it is is a control row and says so.
//!
//! The module is Unix-only: the exchange's folders are (R-28).

#![cfg(unix)]

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use time::OffsetDateTime;

use super::dispatcher::END_GRACE;
use super::dispatcher_tests::{TestClock, agent_path};
use super::run_tests::{
    AGENT, HostKind, MadeHandle, OTHER_QUEUE, Opts, RunWorld, Script, SkewClock, comment_on, drive,
    events_of, forget_graces, graces, open_store, table, ticket_file,
};
use super::table_tests::{Checks, Rows};
use super::worker::{HarnessEnd, HarnessInvocation};
use super::{
    Action, ActionResult, Backoff, Dispatcher, Ending, Event, EventKind, FactoryConfig, Rails,
    RunAction, RunEnded, RunKind, RunOutcome, RunStep, StepChange, StopKind, StopReason,
    TicketCounts,
};
use crate::canonical::ItemId;
use crate::repository::Clock;

// -- the fixtures -----------------------------------------------------------

/// The rails of a row: the timeout in minutes, `max_runs`, and the backoff
/// `factory.toml` gives when it says nothing (30 minutes).
fn rails(timeout_minutes: u64, max_runs: u32) -> Rails {
    Rails {
        run_timeout: Duration::from_secs(timeout_minutes * 60),
        max_runs,
        rate_limit_backoff: Duration::from_secs(30 * 60),
    }
}

/// The world's `factory.toml` with `rails`.
fn with_rails(rw: &RunWorld, rails: Rails) -> FactoryConfig {
    let mut config = rw.world.config.clone();
    config.rails = rails;
    config
}

/// A world whose ticket is published on its own branch, for `workers`.
fn world(workers: &[&str]) -> (RunWorld, ItemId) {
    let rw = RunWorld::new(workers);
    let ticket = rw.ticket(0);
    rw.with_published_branch(&ticket);
    (rw, ticket)
}

/// The ticket a worker's worktree is of, named as the ticket is.
fn ticket_of(invocation: &HarnessInvocation) -> ItemId {
    invocation
        .worktree
        .file_name()
        .and_then(|name| name.to_str())
        .and_then(|name| name.parse().ok())
        .expect("a worktree is named for its ticket (fixture)")
}

/// A worker that comments on its own ticket at every run, so that each run
/// publishes.
fn commenting(made: &MadeHandle) -> Script {
    let made = made.clone();
    Box::new(move |invocation, service| {
        comment_on(service, invocation, &ticket_of(invocation), &made);
        HarnessEnd::Exited(0)
    })
}

/// A worker that comments at the runs `plan` says (`true`) and makes no
/// commit at the others, in order.
fn commenting_as(made: &MadeHandle, plan: &'static [bool]) -> Script {
    let (made, mut asked) = (made.clone(), 0usize);
    Box::new(move |invocation, service| {
        if plan.get(asked).copied().unwrap_or(false) {
            comment_on(service, invocation, &ticket_of(invocation), &made);
        }
        asked += 1;
        HarnessEnd::Exited(0)
    })
}

/// `script` at the first run, and nothing at every run after.
fn first(mut script: Script) -> Script {
    let mut done = false;
    Box::new(move |invocation, service| {
        if done {
            return HarnessEnd::Exited(0);
        }
        done = true;
        script(invocation, service)
    })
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

fn counts(rw: &RunWorld, ticket: &ItemId) -> TicketCounts {
    rw.world.store.counts(&rw.source(), ticket).unwrap()
}

/// The ticket's stuck mark, as the store keeps it.
fn stuck_of(rw: &RunWorld, ticket: &ItemId) -> Option<serde_json::Value> {
    rw.world
        .store
        .ticket_state(&rw.source(), ticket)
        .unwrap()
        .and_then(|state| state.stuck)
        .map(|text| serde_json::from_str(&text).unwrap())
}

/// The backoffs in force at `at`.
fn backoffs(rw: &RunWorld, at: OffsetDateTime) -> Vec<Backoff> {
    rw.world.store.backoffs(at).unwrap()
}

/// How many events of `events` satisfy `matches`.
fn printed(events: &[Event], matches: impl Fn(&EventKind) -> bool) -> usize {
    events.iter().filter(|event| matches(&event.kind)).count()
}

fn ending_runs(events: &[Event]) -> Vec<(String, i64, Ending)> {
    events
        .iter()
        .filter_map(|event| match &event.kind {
            EventKind::EndingRun {
                worker, run, cause, ..
            } => Some((worker.clone(), *run, *cause)),
            _ => None,
        })
        .collect()
}

fn backing_offs(events: &[Event]) -> Vec<(String, String)> {
    events
        .iter()
        .filter_map(|event| match &event.kind {
            EventKind::BackingOff { worker, reason, .. } => Some((worker.clone(), reason.clone())),
            _ => None,
        })
        .collect()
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

/// The `stop` request kinds as a request made at the dispatcher's start.
fn request(directory: &std::path::Path, kinds: &[StopKind]) {
    let store = open_store(directory);
    for kind in kinds {
        store
            .request_stop(*kind, TestClock::at(0).unix_timestamp_nanos())
            .unwrap();
    }
}

/// A run of `worker` on `ticket` as it stands when it is let go of: ended
/// `end`, reached the host, with `outcome`, and the ticket held.
fn seed_counted(rw: &RunWorld, worker: &str, ticket: &ItemId, outcome: RunOutcome) -> i64 {
    let run = rw.seed_run(worker, ticket);
    rw.world
        .store
        .advance(
            run,
            RunStep::Ended,
            OffsetDateTime::now_utc(),
            &StepChange {
                ended: Some(RunEnded::Exited(0)),
                outcome: Some(outcome),
                reached_host: Some(true),
                ..StepChange::default()
            },
        )
        .unwrap();
    run
}

// -- the table --------------------------------------------------------------

#[test]
fn the_rails() {
    table(&[
        (
            "a run past run_timeout_minutes is ended once, with a grace of 60 s, ends timed_out, and its work is checked and published",
            a_run_past_the_timeout,
        ),
        (
            "a run the timeout ended while its host was still preparing it, whose host then reports failed:prepare_failed: recorded failed:prepare_failed, not reached, its ending timed_out, not counted",
            a_timeout_during_prepare,
        ),
        (
            "control: a run short of the timeout is not ended",
            a_run_short_of_the_timeout,
        ),
        (
            "the timeout is seen at a one-second step of the wait between ticks",
            the_timeout_at_a_step,
        ),
        (
            "a run the timeout ended whose host reports RateLimited ends rate_limited, and is not counted",
            a_timeout_and_a_rate_limit,
        ),
        (
            "three counted runs that each published, with max_runs = 3: stuck max_runs, let go, told, and not taken again",
            max_runs_reached,
        ),
        (
            "two runs in a row with no commit: stuck no_commits",
            two_runs_without_a_commit,
        ),
        (
            "control: no commit, then a run that published, then no commit: not stuck",
            no_commits_not_in_a_row,
        ),
        (
            "a closer run that is the third counted run, max_runs = 3, and closed the ticket: not stuck; the same run without its close is",
            a_closer_at_max_runs,
        ),
        (
            "control: a ticket a person closed during its run that reaches max_runs: not stuck",
            a_ticket_closed_by_a_person,
        ),
        (
            "a rate_limited run: not counted, its work published; its worker begins nothing until the backoff passes, then resumes its ticket; backing_off is printed once",
            a_rate_limited_run,
        ),
        (
            "a login its provider refused: the run is not counted and no backoff or stuck mark is written, every agent of the harness is paused, the operator is told once, and a lift serves them again",
            a_refused_login,
        ),
        (
            "a refusal pauses the harness the host ran the run with, not one read from the definitions serving now",
            a_refusal_names_the_harness_the_host_ran,
        ),
        (
            "a backoff with the clock stepped back between ticks ends at its written until",
            a_backoff_and_a_clock_stepped_back,
        ),
        (
            "two runs whose host failed to start: a host_failed backoff, one worker: notice, neither counted; the next run that reaches the host forgets the notice",
            two_start_failures,
        ),
        (
            "two runs whose host reported Failed(PrepareFailed) through finished: a host_failed backoff, one worker: notice, neither counted",
            two_prepare_failures,
        ),
        (
            "two runs that ended failed:harness_failed, the harness never having run: not reached, a host_failed backoff, neither counted toward max_runs or the runs without a commit, so the ticket is not stuck",
            two_harness_failures,
        ),
        (
            "control: one start failure writes no backoff",
            one_start_failure,
        ),
        (
            "control: two runs in a row that ended not_started write no backoff, and are not counted",
            two_runs_not_started,
        ),
        (
            "a not_started run between two host failures neither counts nor breaks the row: a host_failed backoff",
            a_not_started_run_between_failures,
        ),
        (
            "a release run is not counted, and its end writes reached_host 0 over the migration's 1",
            a_release_run,
        ),
        (
            "stop --now with two runs at running: each is ended once with stopped, its work published, and the dispatcher stops when neither is running",
            stop_now_with_two_runs,
        ),
        (
            "stop --now while a plain stop drains: the runs are ended",
            stop_now_while_a_stop_drains,
        ),
        (
            "a stop and a stop_now taken together: the runs are ended",
            a_stop_and_a_stop_now,
        ),
        (
            "control: stop --now with nothing running stops as stop",
            stop_now_with_nothing_running,
        ),
        (
            "a drain with a run of a repository factory.toml no longer lists at running: the dispatcher stops",
            a_drain_with_a_delisted_run,
        ),
        (
            "a restart with a run whose ending is timed_out: it ends timed_out, not interrupted",
            a_restart_after_the_ending,
        ),
        (
            "a stop --now taken at the tick with a run going and the lock lost: nothing is ended, the dispatcher stops for the lock",
            stop_now_with_the_lock_lost,
        ),
        (
            "a run that ended by itself before a stop --now reaches it ends as it exited: not stopped, no ending_run",
            stop_now_after_a_run_ended_by_itself,
        ),
        (
            "a restart that ends a run that reached the host forgets the worker: subject, so the next host failure is told",
            a_restart_forgets_the_worker_subject,
        ),
        (
            "a run a clear ended is not a host failure, so a start failure after it writes no backoff",
            a_cleared_run_before_a_start_failure,
        ),
    ]);
}

// -- the timeout ------------------------------------------------------------

fn a_run_past_the_timeout(checks: &mut Checks) {
    let (rw, _) = world(&["Ada"]);
    let made = MadeHandle::default();
    let skew = Arc::new(SkewClock::default());
    forget_graces();
    let config = with_rails(&rw, rails(1, 15));
    let opts = Opts::new()
        .host(HostKind::PatientRun)
        .harness(commenting(&made))
        .config(config)
        .skew(&skew);
    let (asked, ticks) = drive(&rw, opts, |dispatcher| {
        let mut ticks = vec![dispatcher.tick()];
        skew.skip(61);
        ticks.push(dispatcher.tick());
        let asked = (rw.run(1), graces());
        ticks.push(dispatcher.tick());
        (asked, ticks)
    });
    let (at_the_ending, asked_with) = asked;
    checks.equal(
        "the first tick after the timeout ends the run: its ending is recorded, and the host was asked once, with 60 s",
        (at_the_ending.ending, at_the_ending.ended.clone(), asked_with),
        (Some(Ending::TimedOut), None, vec![END_GRACE]),
    );
    checks.equal("the grace is 60 s", END_GRACE, Duration::from_secs(60));
    let progress = rw.run(1);
    checks.equal(
        "the run ends timed_out, its work published, having reached the host",
        (
            progress.step,
            progress.ended.clone(),
            progress.outcome,
            progress.reached_host,
        ),
        (
            RunStep::Ended,
            Some(RunEnded::TimedOut),
            Some(RunOutcome::Published),
            true,
        ),
    );
    checks.equal("it was asked to end once", graces(), vec![END_GRACE]);
    checks.equal(
        "ending_run is printed once, for the run, with the cause",
        ending_runs(&events_of(&ticks)),
        vec![("Ada".to_owned(), 1, Ending::TimedOut)],
    );
    checks.equal(
        "its work was published: the comment is recorded",
        rw.recorded_comments().len(),
        1,
    );
    let counted = counts(&rw, &rw.ticket(0));
    checks.equal(
        "it counts, as a run that made no commit",
        (counted.runs, counted.no_commit_in_a_row),
        (1, 1),
    );
}

/// Fix round 2, I-1 (the controller's ruling M-4): under Cycle 07's host a run
/// the dispatcher ends during `prepare` reports `failed:prepare_failed`. Its
/// harness never ran, so the end the host reports is the one recorded (the
/// `ending` column keeps the dispatcher's), the run did not reach the host,
/// and it is not counted: not toward `max_runs` and not as a run without a
/// commit.
fn a_timeout_during_prepare(checks: &mut Checks) {
    let (rw, ticket) = world(&["Ada"]);
    let skew = Arc::new(SkewClock::default());
    forget_graces();
    let config = with_rails(&rw, rails(1, 1));
    let opts = Opts::new()
        .host(HostKind::PatientPrepare)
        .config(config)
        .skew(&skew);
    let ticks = drive(&rw, opts, |dispatcher| {
        let mut ticks = vec![dispatcher.tick()];
        skew.skip(61);
        ticks.push(dispatcher.tick());
        ticks.push(dispatcher.tick());
        ticks
    });
    let progress = rw.run(1);
    checks.equal(
        "the host was asked once; the run is recorded as the host reported it, with the dispatcher's ending kept, and did not reach the host",
        (
            graces(),
            progress.ended.clone(),
            progress.ending,
            progress.reached_host,
        ),
        (
            vec![END_GRACE],
            Some(RunEnded::Failed("prepare_failed".to_owned())),
            Some(Ending::TimedOut),
            false,
        ),
    );
    checks.equal(
        "it is not counted toward max_runs (1) or as a run without a commit, and the ticket is not stuck",
        (counts(&rw, &ticket), stuck_of(&rw, &ticket)),
        (TicketCounts::default(), None),
    );
    checks.equal(
        "ending_run is printed once, with the cause",
        ending_runs(&events_of(&ticks)),
        vec![("Ada".to_owned(), 1, Ending::TimedOut)],
    );
}

fn a_run_short_of_the_timeout(checks: &mut Checks) {
    let (rw, _) = world(&["Ada"]);
    let made = MadeHandle::default();
    let skew = Arc::new(SkewClock::default());
    forget_graces();
    let config = with_rails(&rw, rails(10, 15));
    let opts = Opts::new()
        .host(HostKind::PatientRun)
        .harness(commenting(&made))
        .config(config)
        .skew(&skew);
    let ticks = drive(&rw, opts, |dispatcher| {
        let mut ticks = vec![dispatcher.tick()];
        // Short of the timeout by five minutes, a margin the wall clock's own
        // time between this and the tick cannot spend, however loaded the
        // machine; the boundary itself is pinned, exactly, by
        // `a_run_is_due_at_its_deadline`.
        skew.skip(5 * 60);
        ticks.push(dispatcher.tick());
        ticks
    });
    let progress = rw.run(1);
    checks.equal(
        "the run is as it was: running, with no ending",
        (progress.step, progress.ending, progress.ended),
        (RunStep::Running, None, None),
    );
    checks.equal("the host was not asked to end it", graces(), Vec::new());
    checks.equal(
        "nothing is printed about an ending",
        ending_runs(&events_of(&ticks)),
        Vec::new(),
    );
}

fn the_timeout_at_a_step(checks: &mut Checks) {
    let (rw, _) = world(&["Ada"]);
    let made = MadeHandle::default();
    forget_graces();
    let config = with_rails(&rw, rails(1, 15));
    let skew = Arc::new(SkewClock::default());
    // The step, and the seconds since the run's window began, at which the
    // run's ending was first seen.
    let seen: Rc<RefCell<Option<(usize, i64)>>> = Rc::new(RefCell::new(None));
    let directory = rw.world.directory.clone();
    let person = rw.person();
    let clock = skew.clone();
    let mut taken = false;
    // The lock is taken at the first step after the tick that recorded the
    // run's end, before that step ends any run, so that no second run is ever
    // asked to end however much real time has passed: the skewed clock moves
    // with it, and a second run's own minute could come due before any fixed
    // step. Step 100 is the backstop.
    let opts = Opts::new()
        .host(HostKind::PatientRun)
        .harness(commenting(&made))
        .config(config)
        .skew(&skew)
        .sleeping({
            let seen = seen.clone();
            move |count| {
                let run = open_store(&directory).run_progress(1).unwrap();
                let began = run.as_ref().and_then(|run| run.window_began);
                let ending = run.as_ref().is_some_and(|run| run.ending.is_some());
                let ended = run.as_ref().is_some_and(|run| run.ended.is_some());
                if ending && seen.borrow().is_none() {
                    let seconds = began.map_or(0, |began| (clock.now() - began).whole_seconds());
                    *seen.borrow_mut() = Some((count, seconds));
                }
                if !taken && (count == 100 || ended) {
                    taken = true;
                    person.takes_the_lock();
                }
            }
        });
    let (stop, events) = drive(&rw, opts, running);
    checks.equal(
        "the dispatcher ends with the lost lock",
        stop,
        StopReason::LockLost,
    );
    // The seconds are the skewed clock's, which only real time can add to: the
    // step is early at most by what the load cost, never late.
    let (count, seconds) = seen.borrow().unwrap_or_default();
    checks.that(
        "the ending came at a step of the first wait, a minute in, long before the next tick is due",
        count <= 70 && seconds >= 60,
    );
    let progress = rw.run(1);
    checks.equal(
        "the run ended timed_out, ended once",
        (progress.ended, graces()),
        (Some(RunEnded::TimedOut), vec![END_GRACE]),
    );
    checks.equal(
        "ending_run was printed once",
        ending_runs(&events),
        vec![("Ada".to_owned(), 1, Ending::TimedOut)],
    );
}

fn a_timeout_and_a_rate_limit(checks: &mut Checks) {
    let (rw, ticket) = world(&["Ada"]);
    let made = MadeHandle::default();
    let skew = Arc::new(SkewClock::default());
    forget_graces();
    let config = with_rails(&rw, rails(1, 15));
    let opts = Opts::new()
        .host(HostKind::PatientRateLimited)
        .harness(commenting(&made))
        .config(config)
        .skew(&skew);
    let ticks = drive(&rw, opts, |dispatcher| {
        let mut ticks = vec![dispatcher.tick()];
        skew.skip(61);
        ticks.push(dispatcher.tick());
        ticks.push(dispatcher.tick());
        ticks
    });
    let progress = rw.run(1);
    checks.equal(
        "the host's rate limit wins over the ending: it ends rate_limited, which the dispatcher asked for, once",
        (progress.ended.clone(), progress.ending, graces()),
        (
            Some(RunEnded::RateLimited),
            Some(Ending::TimedOut),
            vec![END_GRACE],
        ),
    );
    checks.equal(
        "its work is published",
        (progress.outcome, rw.recorded_comments().len()),
        (Some(RunOutcome::Published), 1),
    );
    checks.equal("it is not counted", counts(&rw, &ticket).runs, 0);
    checks.equal(
        "and its worker is in backoff for it",
        backoffs(&rw, skew_now(&skew))
            .iter()
            .map(|backoff| (backoff.worker.clone(), backoff.reason.clone()))
            .collect::<Vec<_>>(),
        vec![("Ada".to_owned(), "rate_limited".to_owned())],
    );
    checks.equal(
        "backing_off is printed once",
        backing_offs(&events_of(&ticks)),
        vec![("Ada".to_owned(), "rate_limited".to_owned())],
    );
}

/// The skewed clock's time.
fn skew_now(skew: &Arc<SkewClock>) -> OffsetDateTime {
    skew.now()
}

// -- counting and stuck ------------------------------------------------------

fn max_runs_reached(checks: &mut Checks) {
    let (rw, ticket) = world(&["Ada"]);
    let made = MadeHandle::default();
    let config = with_rails(&rw, rails(180, 3));
    let opts = Opts::new().harness(commenting(&made)).config(config);
    let ticks = drive(&rw, opts, |dispatcher| {
        (0..6).map(|_| dispatcher.tick()).collect::<Vec<_>>()
    });
    let events = events_of(&ticks);
    checks.equal(
        "three runs were made, and no more: the ticket is not taken again",
        rw.runs().len(),
        3,
    );
    checks.equal(
        "each published, having reached the host",
        rw.runs()
            .iter()
            .map(|run| (run.outcome, run.reached_host))
            .collect::<Vec<_>>(),
        vec![(Some(RunOutcome::Published), true); 3],
    );
    checks.equal(
        "the ticket is stuck, with the run that made it so and the reason",
        stuck_of(&rw, &ticket),
        Some(serde_json::json!({ "run": 3, "reason": "max_runs" })),
    );
    checks.equal("the ticket is let go of", rw.holder(&ticket), None);
    checks.equal(
        "stuck is printed once, and let_go with it",
        (
            printed(&events, |kind| {
                matches!(kind, EventKind::Stuck { run: 3, reason, .. } if reason == "max_runs")
            }),
            printed(&events, |kind| matches!(kind, EventKind::LetGo { .. })),
        ),
        (1, 1),
    );
    let subject = format!("stuck:alpha:{ticket}:3");
    checks.equal(
        "the stuck: subject is told, with its reason",
        rw.world
            .told()
            .into_iter()
            .find(|(told, _)| *told == subject),
        Some((subject, "max_runs".to_owned())),
    );
    checks.that("a notice was sent for it", rw.notices_of("max_runs") >= 1);
}

fn two_runs_without_a_commit(checks: &mut Checks) {
    let (rw, ticket) = world(&["Ada"]);
    let config = with_rails(&rw, rails(180, 15));
    let ticks = drive(&rw, Opts::new().config(config), |dispatcher| {
        (0..4).map(|_| dispatcher.tick()).collect::<Vec<_>>()
    });
    checks.equal("two runs, and the third never begins", rw.runs().len(), 2);
    checks.equal(
        "the ticket is stuck for no_commits",
        stuck_of(&rw, &ticket),
        Some(serde_json::json!({ "run": 2, "reason": "no_commits" })),
    );
    checks.equal("it is let go of", rw.holder(&ticket), None);
    checks.equal(
        "stuck is printed once",
        printed(
            &events_of(&ticks),
            |kind| matches!(kind, EventKind::Stuck { reason, .. } if reason == "no_commits"),
        ),
        1,
    );
}

fn no_commits_not_in_a_row(checks: &mut Checks) {
    let (rw, ticket) = world(&["Ada"]);
    let made = MadeHandle::default();
    let config = with_rails(&rw, rails(180, 15));
    let opts = Opts::new()
        .harness(commenting_as(&made, &[false, true, false]))
        .config(config);
    drive(&rw, opts, |dispatcher| {
        for _ in 0..4 {
            dispatcher.tick();
        }
    });
    let counted = counts(&rw, &ticket);
    checks.equal(
        "three counted runs, the last without a commit, the one before it with",
        (counted.runs, counted.no_commit_in_a_row),
        (3, 1),
    );
    checks.equal(
        "the ticket is not stuck, and Ada holds it, in a fourth run",
        (stuck_of(&rw, &ticket), rw.holder(&ticket), rw.runs().len()),
        (None, Some("Ada".to_owned()), 4),
    );
}

/// A world where three runs of Ada's are counted and the third is at letting
/// go, the ticket open on its own published branch, naming Ada.
fn at_the_third_run(action: Option<ActionResult>) -> (RunWorld, ItemId, i64) {
    let rw = RunWorld::new(&["Ada"]);
    let ticket = rw.ticket(0);
    rw.with_branch(&ticket, "build", Some("Ada"));
    seed_counted(&rw, "Ada", &ticket, RunOutcome::Published);
    seed_counted(&rw, "Ada", &ticket, RunOutcome::Published);
    let third = rw.seed_run("Ada", &ticket);
    rw.world
        .store
        .advance(
            third,
            RunStep::LettingGo,
            OffsetDateTime::now_utc(),
            &StepChange {
                ended: Some(RunEnded::Exited(0)),
                outcome: Some(RunOutcome::Published),
                reached_host: Some(true),
                action: action.map(|result| RunAction::Act {
                    action: Action::Close,
                    result: Some(result),
                    reason: None,
                    cleanup: None,
                }),
                ..StepChange::default()
            },
        )
        .unwrap();
    (rw, ticket, third)
}

fn a_closer_at_max_runs(checks: &mut Checks) {
    for (label, result, stuck) in [
        ("with its close", Some(ActionResult::Closed), None),
        (
            "closed elsewhere",
            Some(ActionResult::ClosedElsewhere),
            None,
        ),
        (
            "without a close (control)",
            None,
            Some(serde_json::json!({ "run": 3, "reason": "max_runs" })),
        ),
    ] {
        let (rw, ticket, _) = at_the_third_run(result);
        let config = with_rails(&rw, rails(180, 3));
        drive(&rw, Opts::new().config(config), |dispatcher| {
            dispatcher.tick();
        });
        checks.equal(
            &format!("the third counted run, {label}: whether the ticket is stuck"),
            stuck_of(&rw, &ticket),
            stuck,
        );
    }
}

fn a_ticket_closed_by_a_person(checks: &mut Checks) {
    let rw = RunWorld::new(&["Ada"]);
    let ticket = rw.ticket(0);
    // As `ticket close` leaves it: the closure is on the published primary,
    // and the published branch is at its open tip, naming the worker.
    rw.with_branch(&ticket, "build", Some("Ada"));
    rw.person().moves_primary(
        &ticket_file(&ticket),
        &super::run_tests::closed_text(&ticket, None),
    );
    rw.poll();
    let run = rw.seed_run("Ada", &ticket);
    rw.world
        .store
        .advance(
            run,
            RunStep::LettingGo,
            OffsetDateTime::now_utc(),
            &StepChange {
                ended: Some(RunEnded::Exited(0)),
                outcome: Some(RunOutcome::Published),
                reached_host: Some(true),
                ..StepChange::default()
            },
        )
        .unwrap();
    let config = with_rails(&rw, rails(180, 1));
    drive(&rw, Opts::new().config(config), |dispatcher| {
        dispatcher.tick();
    });
    checks.equal(
        "the one counted run reaches max_runs = 1 on a closed ticket: not stuck, and only its hold released",
        (
            counts(&rw, &ticket).runs,
            stuck_of(&rw, &ticket),
            rw.holder(&ticket),
        ),
        (1, None, None),
    );
}

// -- the backoff ------------------------------------------------------------

fn a_rate_limited_run(checks: &mut Checks) {
    let (rw, ticket) = world(&["Ada"]);
    let made = MadeHandle::default();
    let skew = Arc::new(SkewClock::default());
    let config = with_rails(&rw, rails(180, 15));
    let opts = || {
        Opts::new()
            .host(HostKind::RateLimited)
            .harness(first(commenting(&made)))
            .config(config.clone())
            .skew(&skew)
    };
    let ticks = drive(&rw, opts(), |dispatcher| {
        (0..4).map(|_| dispatcher.tick()).collect::<Vec<_>>()
    });
    let events = events_of(&ticks);
    let progress = rw.run(1);
    checks.equal(
        "the run ended rate_limited, having reached the host, and its work was published",
        (
            progress.ended.clone(),
            progress.reached_host,
            progress.outcome,
            rw.recorded_comments().len(),
        ),
        (
            Some(RunEnded::RateLimited),
            true,
            Some(RunOutcome::Published),
            1,
        ),
    );
    checks.equal("it is not counted", counts(&rw, &ticket).runs, 0);
    let now = skew_now(&skew);
    let in_force = backoffs(&rw, now);
    checks.equal(
        "Ada is in backoff for the rate limit, for the 30 minutes factory.toml says",
        in_force
            .iter()
            .map(|backoff| {
                (
                    backoff.worker.clone(),
                    backoff.reason.clone(),
                    backoff.until - backoff.since,
                )
            })
            .collect::<Vec<_>>(),
        vec![(
            "Ada".to_owned(),
            "rate_limited".to_owned(),
            time::Duration::minutes(30),
        )],
    );
    checks.equal(
        "backing_off is printed once, in four ticks, and Ada began nothing in them",
        (backing_offs(&events), rw.runs().len()),
        (vec![("Ada".to_owned(), "rate_limited".to_owned())], 1),
    );
    checks.equal(
        "she keeps her ticket",
        rw.holder(&ticket),
        Some("Ada".to_owned()),
    );
    // The backoff passes.
    skew.skip(30 * 60 + 5);
    let later = drive(&rw, opts(), |dispatcher| vec![dispatcher.tick()]);
    let resumed = rw.runs();
    checks.equal(
        "when the backoff has passed she resumes her ticket in a new run",
        (
            resumed.len(),
            resumed
                .get(1)
                .map(|run| (run.worker.clone(), run.ticket.clone())),
        ),
        (2, Some(("Ada".to_owned(), ticket.clone()))),
    );
    checks.equal(
        "and nothing is printed about a backoff again",
        backing_offs(&events_of(&later)),
        Vec::new(),
    );
}

fn a_refused_login(checks: &mut Checks) {
    let (rw, ticket) = world(&["Ada"]);
    let made = MadeHandle::default();
    let skew = Arc::new(SkewClock::default());
    let config = with_rails(&rw, rails(180, 15));
    let opts = |host| {
        Opts::new()
            .host(host)
            .harness(first(commenting(&made)))
            .config(config.clone())
            .skew(&skew)
    };
    drive(&rw, opts(HostKind::LoginRefused), |dispatcher| {
        (0..4).map(|_| dispatcher.tick()).collect::<Vec<_>>()
    });
    let progress = rw.run(1);
    checks.equal(
        "the run ended login_refused, having reached the host",
        (progress.ended.clone(), progress.reached_host),
        (Some(RunEnded::LoginRefused), true),
    );
    checks.equal(
        "it is not counted, writes no backoff and leaves no stuck mark",
        (
            counts(&rw, &ticket).runs,
            backoffs(&rw, skew_now(&skew)).len(),
            stuck_of(&rw, &ticket),
        ),
        (0, 0, None),
    );
    checks.equal(
        "the harness is paused, from this worker's run",
        rw.world
            .store
            .login_refusals()
            .unwrap()
            .iter()
            .map(|refusal| (refusal.harness.clone(), refusal.worker.clone(), refusal.run))
            .collect::<Vec<_>>(),
        vec![("claude".to_owned(), "Ada".to_owned(), 1)],
    );
    checks.equal(
        "no run began in the three ticks after it, and the operator was told once, under the harness",
        (
            rw.runs().len(),
            rw.notices_of("login_refused"),
            rw.told("harness:claude"),
        ),
        (1, 1, Some("login_refused".to_owned())),
    );
    checks.equal(
        "a lift answers that it lifted, once",
        (
            rw.world.store.lift_login_refusal("claude").unwrap(),
            rw.world.store.lift_login_refusal("claude").unwrap(),
        ),
        (true, false),
    );
    checks.equal(
        "and forgets what the operator was told",
        rw.told("harness:claude"),
        None,
    );
    drive(&rw, opts(HostKind::Instant), |dispatcher| {
        dispatcher.tick();
    });
    checks.equal(
        "the agent is served again: its ticket runs in a new run",
        rw.runs().len(),
        2,
    );
}

/// The harness a refusal pauses is the one the host reports the run started
/// with, not one read from the definitions serving at the tick: a definition
/// that changed while the run was in flight, or a repository's that is no
/// longer served, cannot move the pause to another harness.
fn a_refusal_names_the_harness_the_host_ran(checks: &mut Checks) {
    let (rw, _ticket) = world(&["Ada"]);
    let made = MadeHandle::default();
    let config = with_rails(&rw, rails(180, 15));
    drive(
        &rw,
        Opts::new()
            .host(HostKind::LoginRefusedByOpencode)
            .harness(first(commenting(&made)))
            .config(config),
        |dispatcher| {
            (0..3).for_each(|_| {
                dispatcher.tick();
            })
        },
    );
    checks.equal(
        "the host's harness is paused, though the agent is served on claude",
        (
            rw.world
                .store
                .login_refusals()
                .unwrap()
                .iter()
                .map(|refusal| refusal.harness.clone())
                .collect::<Vec<_>>(),
            rw.told("harness:opencode"),
        ),
        (
            vec!["opencode".to_owned()],
            Some("login_refused".to_owned()),
        ),
    );
}

fn a_backoff_and_a_clock_stepped_back(checks: &mut Checks) {
    let (rw, ticket) = world(&["Ada"]);
    let made = MadeHandle::default();
    let skew = Arc::new(SkewClock::default());
    let config = with_rails(&rw, rails(180, 15));
    let opts = || {
        Opts::new()
            .host(HostKind::RateLimited)
            .harness(first(commenting(&made)))
            .config(config.clone())
            .skew(&skew)
    };
    drive(&rw, opts(), |dispatcher| {
        dispatcher.tick();
        dispatcher.tick();
    });
    let written = backoffs(&rw, skew_now(&skew));
    let until = written.first().map(|backoff| backoff.until);
    // The clock is stepped back by ten minutes: the backoff is as it was, and
    // nothing begins.
    skew.skip(-600);
    drive(&rw, opts(), |dispatcher| {
        dispatcher.tick();
    });
    checks.equal(
        "after a step back the backoff is the one written, unchanged, and no run began",
        (
            backoffs(&rw, skew_now(&skew))
                .first()
                .map(|backoff| backoff.until),
            rw.runs().len(),
        ),
        (until, 1),
    );
    // Five minutes before the written end, nothing begins either: a margin the
    // wall clock's own time between this and the tick cannot spend.
    if let Some(until) = until {
        let wait = (until - skew_now(&skew)).whole_seconds() - 5 * 60;
        skew.skip(wait);
        drive(&rw, opts(), |dispatcher| {
            dispatcher.tick();
        });
        checks.equal(
            "five minutes before the written end the worker begins nothing",
            rw.runs().len(),
            1,
        );
        skew.skip(5 * 60 + 10);
        drive(&rw, opts(), |dispatcher| {
            dispatcher.tick();
        });
        checks.equal(
            "after the written end she resumes her ticket, whatever the clock did between",
            rw.runs()
                .get(1)
                .map(|run| (run.worker.clone(), run.ticket.clone())),
            Some(("Ada".to_owned(), ticket.clone())),
        );
    }
}

fn two_start_failures(checks: &mut Checks) {
    let (rw, ticket) = world(&["Ada"]);
    let skew = Arc::new(SkewClock::default());
    let config = with_rails(&rw, rails(180, 15));
    let opts = |host| Opts::new().host(host).config(config.clone()).skew(&skew);
    let ticks = drive(&rw, opts(HostKind::Refusing), |dispatcher| {
        (0..3).map(|_| dispatcher.tick()).collect::<Vec<_>>()
    });
    let events = events_of(&ticks);
    checks.equal(
        "two runs failed to start, neither having reached the host; the third tick began nothing",
        rw.runs()
            .iter()
            .map(|run| (run.ended.clone(), run.reached_host))
            .collect::<Vec<_>>(),
        vec![(Some(RunEnded::Failed("prepare_failed".to_owned())), false); 2],
    );
    checks.equal("neither is counted", counts(&rw, &ticket).runs, 0);
    checks.equal(
        "Ada is in backoff, host_failed, printed once",
        (
            backoffs(&rw, skew_now(&skew))
                .iter()
                .map(|backoff| (backoff.worker.clone(), backoff.reason.clone()))
                .collect::<Vec<_>>(),
            backing_offs(&events),
        ),
        (
            vec![("Ada".to_owned(), "host_failed".to_owned())],
            vec![("Ada".to_owned(), "host_failed".to_owned())],
        ),
    );
    checks.equal(
        "the operator is told once under worker:, with the reason",
        (rw.told("worker:Ada"), rw.notices_of("host_failed")),
        (Some("host_failed".to_owned()), 1),
    );
    // The backoff passes, and a run reaches the host.
    skew.skip(30 * 60 + 5);
    drive(&rw, opts(HostKind::Instant), |dispatcher| {
        dispatcher.tick();
        dispatcher.tick();
    });
    checks.equal(
        "a run that reached the host forgets the worker: subject",
        (
            rw.runs()
                .get(2)
                .map(|run| (run.ended.clone(), run.reached_host)),
            rw.told("worker:Ada"),
        ),
        (Some((Some(RunEnded::Exited(0)), true)), None),
    );
}

/// Merge item 8 (the owner's ruling of 2026-12-11, "not reached"): a run that
/// ends `failed:harness_failed` did not reach the host, since a failure of
/// the sandbox's own setup ends it before the harness runs, so it is a host
/// failure like `prepare_failed` is, and not a counted run. With `max_runs`
/// at 2 the ticket would be stuck at the second run were it counted.
fn two_harness_failures(checks: &mut Checks) {
    let (rw, ticket) = world(&["Ada"]);
    let skew = Arc::new(SkewClock::default());
    let config = with_rails(&rw, rails(180, 2));
    let failing: Script = Box::new(|_, _| HarnessEnd::Failed);
    let ticks = drive(
        &rw,
        Opts::new().harness(failing).config(config).skew(&skew),
        |dispatcher| (0..8).map(|_| dispatcher.tick()).collect::<Vec<_>>(),
    );
    let events = events_of(&ticks);
    checks.equal(
        "two runs ended failed:harness_failed, neither having reached the host; no third began",
        rw.runs()
            .iter()
            .map(|run| (run.ended.clone(), run.reached_host))
            .collect::<Vec<_>>(),
        vec![(Some(RunEnded::Failed("harness_failed".to_owned())), false); 2],
    );
    checks.equal(
        "neither is counted: not toward max_runs, and not as runs without a commit",
        counts(&rw, &ticket),
        TicketCounts::default(),
    );
    checks.equal("the ticket is not stuck", stuck_of(&rw, &ticket), None);
    checks.equal(
        "Ada is in backoff, host_failed, printed once",
        (
            backoffs(&rw, skew_now(&skew))
                .iter()
                .map(|backoff| (backoff.worker.clone(), backoff.reason.clone()))
                .collect::<Vec<_>>(),
            backing_offs(&events),
        ),
        (
            vec![("Ada".to_owned(), "host_failed".to_owned())],
            vec![("Ada".to_owned(), "host_failed".to_owned())],
        ),
    );
    checks.equal(
        "the operator is told once under worker:, with the reason",
        (rw.told("worker:Ada"), rw.notices_of("host_failed")),
        (Some("host_failed".to_owned()), 1),
    );
}

fn two_prepare_failures(checks: &mut Checks) {
    let (rw, ticket) = world(&["Ada"]);
    let skew = Arc::new(SkewClock::default());
    let config = with_rails(&rw, rails(180, 15));
    let ticks = drive(
        &rw,
        Opts::new()
            .host(HostKind::PrepareFails)
            .config(config)
            .skew(&skew),
        |dispatcher| (0..4).map(|_| dispatcher.tick()).collect::<Vec<_>>(),
    );
    let events = events_of(&ticks);
    checks.equal(
        "two runs ended failed:prepare_failed, neither having reached the host",
        rw.runs()
            .iter()
            .map(|run| (run.ended.clone(), run.reached_host))
            .collect::<Vec<_>>(),
        vec![(Some(RunEnded::Failed("prepare_failed".to_owned())), false); 2],
    );
    checks.equal("neither is counted", counts(&rw, &ticket).runs, 0);
    checks.equal(
        "Ada is in backoff, host_failed, printed once, and began no third run",
        (
            backoffs(&rw, skew_now(&skew))
                .iter()
                .map(|backoff| (backoff.worker.clone(), backoff.reason.clone()))
                .collect::<Vec<_>>(),
            backing_offs(&events),
        ),
        (
            vec![("Ada".to_owned(), "host_failed".to_owned())],
            vec![("Ada".to_owned(), "host_failed".to_owned())],
        ),
    );
    checks.equal(
        "the operator is told once under worker:",
        (rw.told("worker:Ada"), rw.notices_of("host_failed")),
        (Some("host_failed".to_owned()), 1),
    );
}

fn one_start_failure(checks: &mut Checks) {
    let (rw, _) = world(&["Ada"]);
    let skew = Arc::new(SkewClock::default());
    let ticks = drive(
        &rw,
        Opts::new().host(HostKind::Refusing).skew(&skew),
        |dispatcher| vec![dispatcher.tick()],
    );
    checks.equal(
        "one run failed to start, and no backoff was written",
        (
            rw.runs().len(),
            backoffs(&rw, skew_now(&skew)).len(),
            backing_offs(&events_of(&ticks)),
            rw.told("worker:Ada"),
        ),
        (1, 0, Vec::new(), None),
    );
}

/// The text of the agent's file once a person has changed it, so that it
/// waits for approval and a run of its worker does not start.
const AGENT_CHANGED: &str =
    "---\nharness: claude\ntake:\n  - queue: [build]\n---\nWork differently on {ticket}.\n";

fn two_runs_not_started(checks: &mut Checks) {
    let (rw, ticket) = world(&["Ada"]);
    rw.person().moves_primary(&agent_path(AGENT), AGENT_CHANGED);
    rw.poll();
    let skew = Arc::new(SkewClock::default());
    let first_run = rw.seed_run("Ada", &ticket);
    drive(&rw, Opts::new().skew(&skew), |dispatcher| {
        dispatcher.tick();
    });
    let second = rw.seed_run("Ada", &ticket);
    drive(&rw, Opts::new().skew(&skew), |dispatcher| {
        dispatcher.tick();
    });
    checks.equal(
        "two runs ended not_started, neither having reached the host",
        [first_run, second]
            .iter()
            .map(|run| (rw.run(*run).ended, rw.run(*run).reached_host))
            .collect::<Vec<_>>(),
        vec![(Some(RunEnded::NotStarted), false); 2],
    );
    checks.equal(
        "no backoff was written, and neither run is counted",
        (
            backoffs(&rw, skew_now(&skew)).len(),
            counts(&rw, &ticket).runs,
        ),
        (0, 0),
    );
}

fn a_not_started_run_between_failures(checks: &mut Checks) {
    let (rw, ticket) = world(&["Ada"]);
    let skew = Arc::new(SkewClock::default());
    for end in [
        RunEnded::Failed("prepare_failed".to_owned()),
        RunEnded::NotStarted,
    ] {
        let run = rw.seed_run("Ada", &ticket);
        rw.world
            .store
            .advance(
                run,
                RunStep::Ended,
                OffsetDateTime::now_utc(),
                &StepChange {
                    ended: Some(end),
                    outcome: Some(RunOutcome::NoChange),
                    reached_host: Some(false),
                    ..StepChange::default()
                },
            )
            .unwrap();
    }
    drive(
        &rw,
        Opts::new().host(HostKind::Refusing).skew(&skew),
        |dispatcher| {
            dispatcher.tick();
        },
    );
    checks.equal(
        "the third run failed to start: the second failure in a row, the not_started run between them neither counted nor breaking the row",
        backoffs(&rw, skew_now(&skew))
            .iter()
            .map(|backoff| (backoff.worker.clone(), backoff.reason.clone()))
            .collect::<Vec<_>>(),
        vec![("Ada".to_owned(), "host_failed".to_owned())],
    );
}

fn a_release_run(checks: &mut Checks) {
    let rw = RunWorld::new(&["Ada"]);
    let ticket = rw.ticket(0);
    rw.with_branch(&ticket, OTHER_QUEUE, Some("Ada"));
    let run = rw
        .world
        .store
        .start_run(
            &rw.source(),
            &ticket,
            AGENT,
            "Ada",
            RunKind::Release,
            OffsetDateTime::now_utc(),
        )
        .unwrap();
    // The value the migration gave an unended release run.
    rw.world
        .store
        .connection
        .execute(
            "UPDATE run_progress SET reached_host = 1 WHERE run = ?1",
            [run],
        )
        .unwrap();
    drive(&rw, Opts::new(), |dispatcher| {
        dispatcher.tick();
    });
    let progress = rw.run(run);
    checks.equal(
        "the release run ended not_started, and wrote reached_host 0",
        (progress.step, progress.ended.clone(), progress.reached_host),
        (RunStep::Ended, Some(RunEnded::NotStarted), false),
    );
    checks.equal(
        "it is not counted, and breaks nothing",
        counts(&rw, &ticket).runs,
        0,
    );
}

// -- stop --now -------------------------------------------------------------

/// A world with two tickets and a worker for each, whose runs stay at
/// `running` until they are asked to end.
fn two_runs_running() -> (RunWorld, ItemId, ItemId) {
    let rw = RunWorld::new(&["Ada", "Grace"]);
    let (first, second) = (rw.ticket(0), rw.ticket(1));
    rw.person().adds_ticket(&second);
    (rw, first, second)
}

/// What `stop --now` does to two runs, however the requests are made:
/// `arrange` makes them, at the sleeper's steps.
fn stopped_now(
    checks: &mut Checks,
    arrange: impl Fn(&std::path::Path, usize) + 'static,
    runs: (i64, i64),
) {
    let (rw, first, second) = two_runs_running();
    let made = MadeHandle::default();
    forget_graces();
    let directory = rw.world.directory.clone();
    let backstop = Rc::new(RefCell::new(lock_lost_at(&rw, 3000)));
    let opts = Opts::new()
        .host(HostKind::PatientRun)
        .harness(commenting(&made))
        .skewed()
        .sleeping(move |count| {
            arrange(&directory, count);
            (backstop.borrow_mut())(count);
        });
    let (stop, events) = drive(&rw, opts, running);
    checks.equal(
        "the dispatcher stops for the request",
        stop,
        StopReason::Request,
    );
    let ended: Vec<_> = [runs.0, runs.1]
        .iter()
        .map(|run| {
            let progress = rw.run(*run);
            (
                progress.step,
                progress.ended,
                progress.ending,
                progress.outcome,
                progress.reached_host,
            )
        })
        .collect();
    checks.equal(
        "each run ended stopped, once, its work published",
        ended,
        vec![
            (
                RunStep::Ended,
                Some(RunEnded::Stopped),
                Some(Ending::Stopped),
                Some(RunOutcome::Published),
                true
            );
            2
        ],
    );
    let mut ending = ending_runs(&events);
    ending.sort_by_key(|(worker, run, _)| (worker.clone(), *run));
    checks.equal(
        "ending_run is printed once for each, with the cause",
        ending,
        vec![
            ("Ada".to_owned(), runs.0, Ending::Stopped),
            ("Grace".to_owned(), runs.1, Ending::Stopped),
        ],
    );
    checks.equal(
        "the host was asked to end each once, with 60 s",
        graces(),
        vec![END_GRACE; 2],
    );
    checks.equal(
        "their work was published, and no run began after",
        (rw.recorded_comments().len(), rw.runs().len()),
        (2, 2),
    );
    for ticket in [&first, &second] {
        let counted = counts(&rw, ticket);
        checks.equal(
            "each counts as a run that made no commit",
            (counted.runs, counted.no_commit_in_a_row),
            (1, 1),
        );
    }
}

fn stop_now_with_two_runs(checks: &mut Checks) {
    stopped_now(
        checks,
        |directory, count| {
            if count == 1 {
                request(directory, &[StopKind::StopNow]);
            }
        },
        (1, 2),
    );
}

fn stop_now_while_a_stop_drains(checks: &mut Checks) {
    stopped_now(
        checks,
        |directory, count| match count {
            1 => request(directory, &[StopKind::Stop]),
            3 => request(directory, &[StopKind::StopNow]),
            _ => {}
        },
        (1, 2),
    );
}

fn a_stop_and_a_stop_now(checks: &mut Checks) {
    stopped_now(
        checks,
        |directory, count| {
            if count == 1 {
                request(directory, &[StopKind::Stop, StopKind::StopNow]);
            }
        },
        (1, 2),
    );
}

fn stop_now_with_nothing_running(checks: &mut Checks) {
    let (rw, _) = world(&["Ada"]);
    forget_graces();
    request(&rw.world.directory, &[StopKind::StopNow]);
    let opts = Opts::new()
        .host(HostKind::PatientRun)
        .skewed()
        .sleeping(lock_lost_at(&rw, 3000));
    let (stop, events) = drive(&rw, opts, running);
    checks.equal(
        "the dispatcher stops for the request, as for stop, and nothing ran or was ended",
        (stop, rw.runs().len(), ending_runs(&events), graces()),
        (StopReason::Request, 0, Vec::new(), Vec::new()),
    );
}

fn a_drain_with_a_delisted_run(checks: &mut Checks) {
    let (rw, ticket) = world(&["Ada"]);
    let run = rw.seed_run("Ada", &ticket);
    rw.world
        .store
        .advance(
            run,
            RunStep::Running,
            OffsetDateTime::now_utc(),
            &StepChange::default(),
        )
        .unwrap();
    let mut config = rw.world.config.clone();
    config.repositories.clear();
    let directory = rw.world.directory.clone();
    let backstop = Rc::new(RefCell::new(lock_lost_at(&rw, 1500)));
    let opts = Opts::new()
        .host(HostKind::PatientRun)
        .config(config)
        .skewed()
        .sleeping(move |count| {
            if count == 1 {
                request(&directory, &[StopKind::Stop]);
            }
            (backstop.borrow_mut())(count);
        });
    let (stop, _) = drive(&rw, opts, running);
    checks.equal(
        "the run is at running in a repository no longer listed, and the dispatcher stops for the request, not for a lost lock",
        (stop, rw.run(run).step),
        (StopReason::Request, RunStep::Running),
    );
}

fn a_restart_after_the_ending(checks: &mut Checks) {
    let (rw, ticket) = world(&["Ada"]);
    let made = MadeHandle::default();
    let skew = Arc::new(SkewClock::default());
    let config = with_rails(&rw, rails(1, 15));
    // The first dispatcher ends the run and is gone before it records the end.
    drive(
        &rw,
        Opts::new()
            .host(HostKind::PatientRun)
            .harness(commenting(&made))
            .config(config)
            .skew(&skew),
        |dispatcher| {
            dispatcher.tick();
            skew.skip(61);
            dispatcher.tick();
        },
    );
    let before = rw.run(1);
    // The second has no live run to ask: it takes the end from the host's
    // packed-out results.
    drive(&rw, Opts::new(), |dispatcher| {
        dispatcher.tick();
    });
    let progress = rw.run(1);
    checks.equal(
        "fixture: the first dispatcher recorded the ending and no end",
        (before.step, before.ending, before.ended),
        (RunStep::Running, Some(Ending::TimedOut), None),
    );
    checks.equal(
        "the second ends the run timed_out, not interrupted, and publishes its work",
        (
            progress.ended.clone(),
            progress.reached_host,
            progress.outcome,
        ),
        (Some(RunEnded::TimedOut), true, Some(RunOutcome::Published)),
    );
    checks.equal("it counts once", counts(&rw, &ticket).runs, 1);
}

/// K-9: every ending is a write, so the lock is checked before it, also at
/// the tick's first step: a `stop --now` taken there with a run going ends
/// nothing when the lock was lost.
fn stop_now_with_the_lock_lost(checks: &mut Checks) {
    let (rw, _) = world(&["Ada"]);
    let made = MadeHandle::default();
    forget_graces();
    let person = rw.person();
    let directory = rw.world.directory.clone();
    let opts = Opts::new()
        .host(HostKind::PatientRun)
        .harness(commenting(&made));
    let (first, second) = drive(&rw, opts, |dispatcher| {
        let first = dispatcher.tick();
        person.takes_the_lock();
        request(&directory, &[StopKind::StopNow]);
        (first, dispatcher.tick())
    });
    checks.equal(
        "the first tick began the run, and the second stops for the lock",
        (rw.run(1).step, first.stop, second.stop),
        (RunStep::Running, None, Some(StopReason::LockLost)),
    );
    checks.equal(
        "nothing was written or asked of the host: no ending, no grace, nothing printed",
        (rw.run(1).ending, graces(), ending_runs(&second.events)),
        (None, Vec::new(), Vec::new()),
    );
}

/// A run whose host already reports its end has ended: a `stop --now` that
/// reaches it first does not record the end as `stopped`.
fn stop_now_after_a_run_ended_by_itself(checks: &mut Checks) {
    let (rw, _) = world(&["Ada"]);
    let made = MadeHandle::default();
    forget_graces();
    let directory = rw.world.directory.clone();
    let backstop = Rc::new(RefCell::new(lock_lost_at(&rw, 3000)));
    let opts = Opts::new()
        .host(HostKind::Instant)
        .harness(commenting(&made))
        .skewed()
        .sleeping(move |count| {
            if count == 1 {
                request(&directory, &[StopKind::StopNow]);
            }
            (backstop.borrow_mut())(count);
        });
    let (stop, events) = drive(&rw, opts, running);
    let progress = rw.run(1);
    checks.equal(
        "the dispatcher stops for the request, and the run ended as it exited",
        (stop, progress.ended, progress.ending),
        (StopReason::Request, Some(RunEnded::Exited(0)), None),
    );
    checks.equal(
        "no ending_run is printed, and the host was not asked to end it",
        (ending_runs(&events), graces()),
        (Vec::new(), Vec::new()),
    );
}

/// K-8: a run that reaches the host forgets the `worker:` subject, also when
/// a restart ends it, so that the worker's next host failure is told.
fn a_restart_forgets_the_worker_subject(checks: &mut Checks) {
    let (rw, _) = world(&["Ada"]);
    let made = MadeHandle::default();
    drive(
        &rw,
        Opts::new()
            .host(HostKind::PatientRun)
            .harness(commenting(&made)),
        |dispatcher| {
            dispatcher.tick();
        },
    );
    rw.world
        .store
        .notice_told(
            "worker:Ada",
            "operator",
            "host_failed",
            TestClock::at(0),
            false,
        )
        .unwrap();
    checks.equal(
        "fixture: the run is at running and the worker: subject is told",
        (rw.run(1).step, rw.told("worker:Ada")),
        (RunStep::Running, Some("host_failed".to_owned())),
    );
    drive(&rw, Opts::new(), |dispatcher| {
        dispatcher.tick();
    });
    checks.equal(
        "the second dispatcher ends the run interrupted, and forgets the subject",
        (rw.run(1).ended, rw.told("worker:Ada")),
        (Some(RunEnded::Interrupted), None),
    );
}

/// One definition of a host that failed to start: a run a clear ended
/// (`failed:cleared`, which did not reach the host) is not one.
fn a_cleared_run_before_a_start_failure(checks: &mut Checks) {
    let (rw, ticket) = world(&["Ada"]);
    let skew = Arc::new(SkewClock::default());
    let run = rw.seed_run("Ada", &ticket);
    rw.world
        .store
        .advance(
            run,
            RunStep::Ended,
            OffsetDateTime::now_utc(),
            &StepChange {
                ended: Some(RunEnded::Failed("cleared".to_owned())),
                outcome: Some(RunOutcome::NoChange),
                reached_host: Some(false),
                ..StepChange::default()
            },
        )
        .unwrap();
    drive(
        &rw,
        Opts::new().host(HostKind::Refusing).skew(&skew),
        |dispatcher| {
            dispatcher.tick();
        },
    );
    checks.equal(
        "the start failure is the worker's first: no backoff, and no worker: notice",
        (
            rw.runs().len(),
            backoffs(&rw, skew_now(&skew)).len(),
            rw.told("worker:Ada"),
        ),
        (2, 0, None),
    );
}

// -- the pieces -------------------------------------------------------------

#[test]
fn the_ends_write_reached_host() {
    // What a step writes with a run's end (K-8, R-35), for each end.
    let mut rows = Rows::new();
    for (end, reached) in [
        (RunEnded::Exited(0), true),
        (RunEnded::Exited(143), true),
        (RunEnded::Interrupted, true),
        (RunEnded::TimedOut, true),
        (RunEnded::Stopped, true),
        (RunEnded::RateLimited, true),
        (RunEnded::Failed("harness_failed".to_owned()), false),
        (RunEnded::Failed("pack_failed".to_owned()), true),
        (RunEnded::Failed("prepare_failed".to_owned()), false),
        (RunEnded::Failed("not_this_run".to_owned()), false),
        (RunEnded::Failed("anything_else".to_owned()), false),
        (RunEnded::NotStarted, false),
    ] {
        let change = super::rails::ended_as(end.clone());
        let mut checks = Checks::new();
        checks.equal(
            "the end is written with the change",
            change.ended.clone(),
            Some(end.clone()),
        );
        checks.equal(
            "and whether the run reached the host",
            change.reached_host,
            Some(reached),
        );
        rows.checked(&end.to_text(), checks);
    }
    rows.finish();
}

#[test]
fn a_run_is_due_at_its_deadline_and_the_events_print() {
    let began = OffsetDateTime::UNIX_EPOCH + time::Duration::hours(1);
    let timeout = Duration::from_secs(60);
    let mut rows = Rows::new();
    for (label, now, due) in [
        ("a second short", began + time::Duration::seconds(59), false),
        ("at the deadline", began + time::Duration::seconds(60), true),
        ("a second past", began + time::Duration::seconds(61), true),
        ("at its beginning", began, false),
        (
            "with the clock stepped back before its beginning",
            began - time::Duration::hours(1),
            false,
        ),
    ] {
        rows.row(label, super::rails::timed_out(began, timeout, now) == due);
    }
    // The events, as a line and as JSON (K-13).
    let at = OffsetDateTime::UNIX_EPOCH;
    let ticket: ItemId = "01ARZ3NDEKTSV4RRFFQ69G5FD0".parse().unwrap();
    for (label, kind, line, json) in [
        (
            "stuck",
            EventKind::Stuck {
                repository: "alpha".to_owned(),
                ticket: ticket.clone(),
                run: 3,
                reason: "max_runs".to_owned(),
            },
            "1970-01-01T00:00:00.000000000Z stuck repository=\"alpha\" ticket=\"01ARZ3NDEKTSV4RRFFQ69G5FD0\" run=3 reason=\"max_runs\"",
            "{\"at\":\"1970-01-01T00:00:00.000000000Z\",\"event\":\"stuck\",\"reason\":\"max_runs\",\"repository\":\"alpha\",\"run\":3,\"ticket\":\"01ARZ3NDEKTSV4RRFFQ69G5FD0\"}",
        ),
        (
            "ending_run",
            EventKind::EndingRun {
                worker: "Ada".to_owned(),
                repository: "alpha".to_owned(),
                ticket: ticket.clone(),
                run: 2,
                cause: Ending::Stopped,
            },
            "1970-01-01T00:00:00.000000000Z ending_run worker=\"Ada\" repository=\"alpha\" ticket=\"01ARZ3NDEKTSV4RRFFQ69G5FD0\" run=2 cause=\"stopped\"",
            "{\"at\":\"1970-01-01T00:00:00.000000000Z\",\"cause\":\"stopped\",\"event\":\"ending_run\",\"repository\":\"alpha\",\"run\":2,\"ticket\":\"01ARZ3NDEKTSV4RRFFQ69G5FD0\",\"worker\":\"Ada\"}",
        ),
        (
            "backing_off",
            EventKind::BackingOff {
                worker: "Ada".to_owned(),
                reason: "rate_limited".to_owned(),
                until: at + time::Duration::minutes(30),
            },
            "1970-01-01T00:00:00.000000000Z backing_off worker=\"Ada\" reason=\"rate_limited\" until=\"1970-01-01T00:30:00.000000000Z\"",
            "{\"at\":\"1970-01-01T00:00:00.000000000Z\",\"event\":\"backing_off\",\"reason\":\"rate_limited\",\"until\":\"1970-01-01T00:30:00.000000000Z\",\"worker\":\"Ada\"}",
        ),
    ] {
        let event = Event { at, kind };
        let mut checks = Checks::new();
        checks.equal("its line", event.to_line(), line.to_owned());
        checks.equal(
            "its JSON",
            serde_json::from_str::<serde_json::Value>(&event.to_json()).unwrap(),
            serde_json::from_str::<serde_json::Value>(json).unwrap(),
        );
        rows.checked(label, checks);
    }
    rows.finish();
}

#[test]
fn stuck_and_the_baseline_follow_the_ends() {
    let rw = RunWorld::new(&["Ada"]);
    let mut rows = Rows::new();
    let source = rw.source();
    // `stuck` over the runs a ticket has, by (kind, end, outcome, reached).
    type Seeded = (RunKind, RunEnded, RunOutcome, bool);
    let published = || {
        (
            RunKind::Run,
            RunEnded::Exited(0),
            RunOutcome::Published,
            true,
        )
    };
    let no_change = || {
        (
            RunKind::Run,
            RunEnded::Exited(0),
            RunOutcome::NoChange,
            true,
        )
    };
    let table: Vec<(&str, Vec<Seeded>, u32, Option<&str>)> = vec![
        ("no run", vec![], 3, None),
        (
            "two runs that published, max 3",
            vec![published(); 2],
            3,
            None,
        ),
        (
            "three runs that published, max 3",
            vec![published(); 3],
            3,
            Some("max_runs"),
        ),
        (
            "three runs that made no commit, max 3: the count first",
            vec![no_change(); 3],
            3,
            Some("max_runs"),
        ),
        (
            "two that made no commit, max 3",
            vec![no_change(); 2],
            3,
            Some("no_commits"),
        ),
        (
            "no commit, published, no commit",
            vec![no_change(), published(), no_change()],
            15,
            None,
        ),
        (
            "published, then two without a commit",
            vec![published(), no_change(), no_change()],
            15,
            Some("no_commits"),
        ),
        (
            "a timed out and a stopped run made no commit",
            vec![
                (
                    RunKind::Run,
                    RunEnded::TimedOut,
                    RunOutcome::Published,
                    true,
                ),
                (RunKind::Run, RunEnded::Stopped, RunOutcome::Published, true),
            ],
            15,
            Some("no_commits"),
        ),
        (
            "a rate_limited run between two that made no commit counts for nothing and breaks nothing",
            vec![
                no_change(),
                (
                    RunKind::Run,
                    RunEnded::RateLimited,
                    RunOutcome::Published,
                    true,
                ),
                no_change(),
            ],
            15,
            Some("no_commits"),
        ),
        (
            "a release run and a run that did not reach the host count for nothing",
            vec![
                (
                    RunKind::Release,
                    RunEnded::NotStarted,
                    RunOutcome::Released,
                    false,
                );
                1
            ]
            .into_iter()
            .chain([(
                RunKind::Run,
                RunEnded::Failed("prepare_failed".to_owned()),
                RunOutcome::NoChange,
                false,
            )])
            .chain(vec![published(); 2])
            .collect(),
            3,
            None,
        ),
    ];
    for (label, runs, max_runs, want) in table {
        let ticket = ItemId::generate();
        for (kind, end, outcome, reached) in runs {
            let run = rw
                .world
                .store
                .start_run(
                    &source,
                    &ticket,
                    AGENT,
                    "Ada",
                    kind,
                    OffsetDateTime::now_utc(),
                )
                .unwrap();
            rw.world
                .store
                .advance(
                    run,
                    RunStep::Ended,
                    OffsetDateTime::now_utc(),
                    &StepChange {
                        ended: Some(end),
                        outcome: Some(outcome),
                        reached_host: Some(reached),
                        ..StepChange::default()
                    },
                )
                .unwrap();
        }
        let got =
            super::rails::stuck(&rw.world.store, &rails(180, max_runs), &source, &ticket).unwrap();
        rows.row(label, got == want);
    }
    // Which ends move the baseline of `changed_since` (ruling 3-2).
    for (end, moves) in [
        (RunEnded::Exited(0), true),
        (RunEnded::Interrupted, true),
        (RunEnded::TimedOut, true),
        (RunEnded::Stopped, true),
        (RunEnded::Failed("harness_failed".to_owned()), false),
        (RunEnded::Failed("pack_failed".to_owned()), true),
        (RunEnded::RateLimited, false),
        (RunEnded::NotStarted, false),
        (RunEnded::Failed("prepare_failed".to_owned()), false),
        (RunEnded::Failed("not_this_run".to_owned()), false),
    ] {
        let ticket = ItemId::generate();
        let run = rw
            .world
            .store
            .start_run(
                &source,
                &ticket,
                AGENT,
                "Ada",
                RunKind::Run,
                OffsetDateTime::now_utc(),
            )
            .unwrap();
        rw.world
            .store
            .advance(
                run,
                RunStep::Ended,
                OffsetDateTime::now_utc(),
                &StepChange {
                    ended: Some(end.clone()),
                    outcome: Some(RunOutcome::NoChange),
                    reached_host: Some(end.reached_host()),
                    ..StepChange::default()
                },
            )
            .unwrap();
        let last = rw.world.store.last_run(&source, &ticket, AGENT).unwrap();
        rows.row(
            &format!("the baseline after a run that ended {}", end.to_text()),
            last.is_some() == moves,
        );
    }
    rows.finish();
}
