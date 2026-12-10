//! Actions after a run (Cycle 06c, K-4, K-6, design Part F): what a published
//! run does with the status it left the ticket at. `notify` tells the ticket's
//! person and lets go of the ticket whatever the agent's `take` says; a status
//! with no action goes on as in Cycle 06b; the action is decided once. The
//! `close` action is Task 7's.
//!
//! The world is `run_tests`' [`RunWorld`], whose workflow and agent are
//! replaced by ones that attach `notify` to `review_passed` and `close` to
//! `merge_ready` and whose queue `build` has an owner, with the replacements
//! published and approved. Like the tables of `run_tests` the table checks a
//! run through the dispatcher's own `tick` over the publication seam, with the
//! wall clock, and never sleeps (R-29). It runs all its rows and fails at the
//! end naming each row that did not hold (R-16); a row that pins what stays as
//! it is is a control row and is marked so.
//!
//! The module is Unix-only: the exchange's folders are (R-28).

#![cfg(unix)]

use std::cell::RefCell;
use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

use time::OffsetDateTime;

use super::dispatcher_tests::agent_path;
use super::run::calls;
use super::run_tests::{
    AGENT, Opts, RunWorld, Script, WORKER_BODY, branch_ref, drive, edits_the_body, events_of,
    notice_reasons, once, run_events, sets_the_status, then, ticket_file, told_runs,
};
use super::table_tests::{Checks, Rows};
use super::worker::HarnessEnd;
use super::{
    Action, ActionResult, EventKind, FactoryIdentity, RunAction, RunOutcome, RunStep, StepChange,
    WORKFLOW_PATH,
};
use crate::canonical::ItemId;
use crate::results::ResultCode;

/// The owner of queue `build` in the workflow of the table.
const QUINN: &str = "Quinn Queue <quinn@example.com>";

/// The agent may set both statuses with an action, and its `take` matches
/// whatever the ticket's status.
const MAY_SET: &str = "[review_passed, review_ready]";

fn workflow() -> String {
    "statuses = [\"open\", \"review_passed\", \"review_ready\", \"merge_ready\", \
     \"merge_approved\"]\napproval = \"merge_approved\"\n\
     serves = [\"ssh://git@example.invalid/alpha.git\"]\n\n\
     [[queue]]\nname = \"build\"\nowner = \"Quinn Queue <quinn@example.com>\"\n\n\
     [actions]\nreview_passed = \"notify\"\nmerge_ready = \"close\"\n"
        .to_owned()
}

fn agent(may_set: &str) -> String {
    format!(
        "---\nharness: claude\nmay_set: {may_set}\ntake:\n  - queue: [build]\n---\nWork on {{ticket}}.\n"
    )
}

/// A world whose approved workflow and agent are the table's.
fn world(may_set: &str) -> RunWorld {
    let rw = RunWorld::new(&["Ada"]);
    let (workflow, agent) = (workflow(), agent(may_set));
    let person = rw.person();
    person.moves_primary(&agent_path(AGENT), &agent);
    person.moves_primary(WORKFLOW_PATH, &workflow);
    rw.world
        .approve("alpha", &agent_path(AGENT), agent.as_bytes());
    rw.world
        .approve("alpha", WORKFLOW_PATH, workflow.as_bytes());
    assert_eq!(rw.poll_code(), ResultCode::Ok, "the fixture's poll");
    rw
}

/// The world with Ada's run at `holding` on the ticket, which is on its own
/// published branch naming her.
fn assigned(may_set: &str) -> (RunWorld, ItemId, i64) {
    let rw = world(may_set);
    let ticket = rw.ticket(0);
    let published =
        rw.person()
            .pushes_file(&ticket, &ticket_file(&ticket), &text_at(&ticket, "open"));
    assert_eq!(rw.poll_code(), ResultCode::Ok, "the fixture's poll");
    assert_eq!(
        rw.local_tip(&branch_ref(&ticket)),
        Some(published),
        "the poll materialized the ticket's branch (fixture)"
    );
    let run = rw.seed_run("Ada", &ticket);
    (rw, ticket, run)
}

/// The ticket's file as a person publishes it at `status`, still naming Ada.
/// Its front matter is in the order the library writes it, so that a worker's
/// save changes only what the worker changed and a person's edit of another
/// line merges cleanly.
fn text_at(ticket: &ItemId, status: &str) -> String {
    format!(
        "---\nqueue: build\nworker: {}\nworker_since: 2026-12-08T10:00:00Z\nid: {ticket}\n\
         title: Build it\ntype: task\nstatus: {status}\nmanyhands_managed: true\n\
         manyhands_kind: ticket\n---\nBody.\n",
        FactoryIdentity::worker("Ada").text()
    )
}

/// The states the ticket's file went through on the published branch, oldest
/// first from the run's work, each as `(at review_passed, names a worker)`.
fn history_of(rw: &RunWorld, ticket: &ItemId) -> Vec<(bool, bool)> {
    let bare = rw.bare_repository();
    let mut walk = bare.revwalk().unwrap();
    walk.push(bare.refname_to_id(&branch_ref(ticket)).unwrap())
        .unwrap();
    walk.set_sorting(git2::Sort::TOPOLOGICAL | git2::Sort::REVERSE)
        .unwrap();
    walk.map(|oid| {
        let commit = bare.find_commit(oid.unwrap()).unwrap();
        let tree = commit.tree().unwrap();
        let entry = tree
            .get_path(std::path::Path::new(&ticket_file(ticket)))
            .unwrap();
        let text =
            String::from_utf8_lossy(bare.find_blob(entry.id()).unwrap().content()).into_owned();
        (
            text.contains("status: review_passed"),
            text.contains("worker:"),
        )
    })
    .skip_while(|(passed, _)| !passed)
    .collect()
}

/// What a notify of the run is: the action and its result.
fn notified() -> RunAction {
    RunAction::Act {
        action: Action::Notify,
        result: Some(ActionResult::Notified),
        reason: None,
        cleanup: None,
    }
}

/// A run seeded at `acting` with `action`, as a run that went there leaves it.
fn seed_acting(rw: &RunWorld, run: i64, action: RunAction) {
    rw.world
        .store
        .advance(
            run,
            RunStep::Acting,
            OffsetDateTime::now_utc(),
            &StepChange {
                outcome: Some(RunOutcome::Published),
                action: Some(action),
                ..StepChange::default()
            },
        )
        .unwrap();
}

/// The lines of the notice log that tell `reason`, as `(recipient, ticket,
/// detail)`.
fn told_as(rw: &RunWorld, reason: &str) -> Vec<(String, String, String)> {
    rw.world
        .notices()
        .iter()
        .filter(|notice| notice["reason"] == reason)
        .map(|notice| {
            let text = |key: &str| notice[key].as_str().unwrap_or_default().to_owned();
            (text("recipient"), text("ticket"), text("detail"))
        })
        .collect()
}

/// The subjects of the notice events of `events`, in order.
fn notice_subjects(events: &[super::Event]) -> Vec<String> {
    events
        .iter()
        .filter_map(|event| match &event.kind {
            EventKind::Notice { subject, .. } => Some(subject.clone()),
            _ => None,
        })
        .collect()
}

/// A row of the table: it checks a world it builds itself.
type Row = fn(&mut Checks);

#[test]
fn actions_after_a_run() {
    let rows: [(&str, Row); 8] = [
        (
            "a run that sets review_passed goes to acting and notified, tells the queue's owner once, removes and publishes the worker record and releases the hold, although the agent's take still matches",
            notifies_and_lets_go,
        ),
        (
            "(control) a run that sets a status with no action goes on as in Cycle 06b: no acting, no notice",
            a_status_with_no_action,
        ),
        (
            "a status a person changed to review_passed during the run and merged at publication is the status acted on",
            a_persons_status_is_acted_on,
        ),
        (
            "(control) a run flagged at the guard whose status was review_passed has no action",
            a_flagged_run_has_no_action,
        ),
        (
            "a run whose repository has no approved workflow at the tick waits at published, and workflow_missing is told once",
            no_workflow_waits,
        ),
        (
            "a restart at acting after notified was written tells nobody again",
            a_restart_after_notified,
        ),
        (
            "a restart at acting with the action recorded does it once, as recorded, whatever the status says now",
            a_restart_at_acting_does_it_once,
        ),
        (
            "a restart at published decides once: one action, one notice, however many ticks follow",
            a_restart_at_published_decides_once,
        ),
    ];
    let mut report = Rows::new();
    for (label, row) in rows {
        calls::forget();
        let mut checks = Checks::new();
        if let Err(panic) = catch_unwind(AssertUnwindSafe(|| row(&mut checks))) {
            let message = panic
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| panic.downcast_ref::<&str>().map(|text| (*text).to_owned()))
                .unwrap_or_default();
            checks.that(&format!("panicked: {message}"), false);
        }
        report.checked(label, checks);
    }
    report.finish();
}

fn notifies_and_lets_go(checks: &mut Checks) {
    let (rw, ticket, run) = assigned(MAY_SET);
    let script = once(sets_the_status(&ticket, "review_passed"));
    let ticks = drive(&rw, Opts::new().harness(script), |dispatcher| {
        vec![dispatcher.tick(), dispatcher.tick()]
    });
    let events = events_of(&ticks);
    let progress = rw.run(run);
    checks.equal(
        "the run is over, published, and its action is notified",
        (progress.step, progress.outcome, progress.action),
        (
            RunStep::Ended,
            Some(RunOutcome::Published),
            Some(notified()),
        ),
    );
    checks.equal(
        "one notice, to the owner of the ticket's queue, about the ticket, saying its status",
        told_as(&rw, "notify"),
        vec![(
            QUINN.to_owned(),
            ticket.to_string(),
            format!("{ticket} is at review_passed"),
        )],
    );
    checks.equal(
        "under the subject notify:<repository>:<ticket>:<run>",
        notice_subjects(&events)
            .into_iter()
            .filter(|subject| subject.starts_with("notify:"))
            .collect::<Vec<_>>(),
        vec![format!("notify:alpha:{ticket}:{run}")],
    );
    checks.equal(
        "nothing else is told",
        (notice_reasons(&rw), told_runs(&rw)),
        (vec!["notify".to_owned()], Vec::new()),
    );
    checks.equal(
        "run_started, published, let_go and run_ended are printed, in that order",
        run_events(&events, run, &ticket),
        vec!["run_started", "published", "let_go", "run_ended"],
    );
    checks.equal(
        "the published ticket's history: the run's work at the status it left, the record removed, and Ada's next run's record (the ticket matches her take, so she takes it again in the same tick)",
        history_of(&rw, &ticket),
        vec![(true, true), (true, false), (true, true)],
    );
    checks.equal(
        "no owed notice is left",
        rw.world.store.owed_notices().unwrap().len(),
        0,
    );
}

fn a_status_with_no_action(checks: &mut Checks) {
    let (rw, ticket, run) = assigned(MAY_SET);
    let script = once(sets_the_status(&ticket, "review_ready"));
    let ticks = drive(&rw, Opts::new().harness(script), |dispatcher| {
        vec![dispatcher.tick(), dispatcher.tick()]
    });
    let events = events_of(&ticks);
    let progress = rw.run(run);
    checks.equal(
        "the run is over, published, with no action",
        (progress.step, progress.outcome, progress.action),
        (RunStep::Ended, Some(RunOutcome::Published), None),
    );
    checks.equal(
        "nobody is told anything",
        (notice_reasons(&rw), told_runs(&rw)),
        (Vec::new(), Vec::new()),
    );
    checks.equal(
        "the ticket still matches the agent's take, so it is not let go of",
        run_events(&events, run, &ticket),
        vec!["run_started", "published", "run_ended"],
    );
}

fn a_persons_status_is_acted_on(checks: &mut Checks) {
    let (rw, ticket, run) = assigned(MAY_SET);
    // The worker edits the body; a person publishes the status while it goes.
    let person = {
        let (person, ticket) = (rw.person(), ticket.clone());
        let published = Rc::new(RefCell::new(None));
        let seen = published.clone();
        let script: Script = Box::new(move |invocation, _| {
            let text = fs::read_to_string(invocation.worktree.join(ticket_file(&ticket)))
                .expect("the worker was given the ticket");
            *seen.borrow_mut() = Some(person.pushes_file(
                &ticket,
                &ticket_file(&ticket),
                &text.replace("status: open", "status: review_passed"),
            ));
            HarnessEnd::Exited(0)
        });
        (script, published)
    };
    let script = once(then(person.0, edits_the_body(&ticket, WORKER_BODY)));
    let ticks = drive(&rw, Opts::new().harness(script), |dispatcher| {
        vec![dispatcher.tick(), dispatcher.tick()]
    });
    let events = events_of(&ticks);
    let progress = rw.run(run);
    checks.that(
        "the person published (fixture)",
        person.1.borrow().is_some(),
    );
    checks.equal(
        "the run is over, published, and acted on the status that was merged",
        (progress.step, progress.outcome, progress.action),
        (
            RunStep::Ended,
            Some(RunOutcome::Published),
            Some(notified()),
        ),
    );
    checks.equal(
        "the person is told the merged status",
        told_as(&rw, "notify"),
        vec![(
            QUINN.to_owned(),
            ticket.to_string(),
            format!("{ticket} is at review_passed"),
        )],
    );
    checks.equal(
        "the ticket is let go of",
        run_events(&events, run, &ticket),
        vec!["run_started", "published", "let_go", "run_ended"],
    );
}

fn a_flagged_run_has_no_action(checks: &mut Checks) {
    // The agent may not set review_passed.
    let (rw, ticket, run) = assigned("[review_ready]");
    let script = once(sets_the_status(&ticket, "review_passed"));
    let ticks = drive(&rw, Opts::new().harness(script), |dispatcher| {
        vec![dispatcher.tick(), dispatcher.tick()]
    });
    let events = events_of(&ticks);
    let progress = rw.run(run);
    checks.that("the ticket is flagged", rw.flagged(&ticket).is_some());
    checks.equal(
        "the run has no action and nothing was published",
        (
            progress.step,
            progress.action,
            events
                .iter()
                .any(|event| matches!(event.kind, EventKind::Published { .. })),
        ),
        (RunStep::Ended, None, false),
    );
    checks.equal(
        "no notify is told",
        told_as(&rw, "notify"),
        Vec::<(String, String, String)>::new(),
    );
}

fn no_workflow_waits(checks: &mut Checks) {
    let (rw, ticket, run) = assigned(MAY_SET);
    // The run published; the tick finds no workflow for its repository.
    rw.person().pushes_file(
        &ticket,
        &ticket_file(&ticket),
        &text_at(&ticket, "review_passed"),
    );
    assert_eq!(rw.poll_code(), ResultCode::Ok, "the fixture's poll");
    seed_published(&rw, run);
    // The workflow the tick reads does not parse: the repository has none.
    rw.person().moves_primary(WORKFLOW_PATH, "statuses = [\n");
    let ticks = drive(&rw, Opts::new(), |dispatcher| {
        vec![dispatcher.tick(), dispatcher.tick()]
    });
    let events = events_of(&ticks);
    let progress = rw.run(run);
    checks.equal(
        "the run waits at published, with no action",
        (progress.step, progress.action),
        (RunStep::Published, None),
    );
    checks.equal(
        "workflow_missing is told once under the run's subject, in two ticks",
        (
            told_runs(&rw),
            notice_reasons(&rw)
                .iter()
                .filter(|reason| *reason == "workflow_missing")
                .count(),
        ),
        (
            vec![(format!("run:alpha:{ticket}"), "workflow_missing".to_owned())],
            1,
        ),
    );
    checks.equal(
        "the ticket is not let go of",
        run_events(&events, run, &ticket),
        Vec::<&str>::new(),
    );
}

/// A run seeded at `published` on a ticket whose published branch is at
/// `review_passed`.
fn seed_published(rw: &RunWorld, run: i64) {
    rw.world
        .store
        .advance(
            run,
            RunStep::Published,
            OffsetDateTime::now_utc(),
            &StepChange::default(),
        )
        .unwrap();
}

fn a_restart_after_notified(checks: &mut Checks) {
    let (rw, ticket, run) = assigned(MAY_SET);
    seed_acting(&rw, run, notified());
    let ticks = drive(&rw, Opts::new(), |dispatcher| {
        vec![dispatcher.tick(), dispatcher.tick()]
    });
    let events = events_of(&ticks);
    let progress = rw.run(run);
    checks.equal(
        "the run goes on to its end, its action as it was",
        (progress.step, progress.action),
        (RunStep::Ended, Some(notified())),
    );
    checks.equal(
        "nobody is told, and no notice is owed",
        (
            notice_reasons(&rw),
            rw.world.store.owed_notices().unwrap().len(),
        ),
        (Vec::new(), 0),
    );
    checks.that(
        "the ticket was let go of",
        run_events(&events, run, &ticket).contains(&"let_go"),
    );
}

fn a_restart_at_acting_does_it_once(checks: &mut Checks) {
    let (rw, ticket, run) = assigned(MAY_SET);
    // The ticket's published status is `open`, which has no action: the
    // recorded action is what is done.
    seed_acting(
        &rw,
        run,
        RunAction::Act {
            action: Action::Notify,
            result: None,
            reason: None,
            cleanup: None,
        },
    );
    drive(&rw, Opts::new(), |dispatcher| {
        dispatcher.tick();
        dispatcher.tick();
    });
    let progress = rw.run(run);
    checks.equal(
        "the run goes on to its end, notified",
        (progress.step, progress.action),
        (RunStep::Ended, Some(notified())),
    );
    checks.equal(
        "the owner is told once",
        told_as(&rw, "notify")
            .into_iter()
            .map(|(recipient, ticket, _)| (recipient, ticket))
            .collect::<Vec<_>>(),
        vec![(QUINN.to_owned(), ticket.to_string())],
    );
}

fn a_restart_at_published_decides_once(checks: &mut Checks) {
    let (rw, ticket, run) = assigned(MAY_SET);
    rw.person().pushes_file(
        &ticket,
        &ticket_file(&ticket),
        &text_at(&ticket, "review_passed"),
    );
    assert_eq!(rw.poll_code(), ResultCode::Ok, "the fixture's poll");
    seed_published(&rw, run);
    drive(&rw, Opts::new(), |dispatcher| {
        dispatcher.tick();
        dispatcher.tick();
        dispatcher.tick();
    });
    let progress = rw.run(run);
    checks.equal(
        "the run went to acting once and ended, notified",
        (progress.step, progress.outcome, progress.action),
        (
            RunStep::Ended,
            Some(RunOutcome::Published),
            Some(notified()),
        ),
    );
    checks.equal(
        "one notice was told, to the owner",
        told_as(&rw, "notify")
            .into_iter()
            .map(|(recipient, _, detail)| (recipient, detail))
            .collect::<Vec<_>>(),
        vec![(QUINN.to_owned(), format!("{ticket} is at review_passed"))],
    );
}
