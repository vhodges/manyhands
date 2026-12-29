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

use std::cell::{Cell, RefCell};
use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

use time::OffsetDateTime;

use super::dispatcher_tests::agent_path;
use super::history_fixture::{comment_path, comment_text, item_id};
use super::run::{self, calls, crash::Point, crash::Where};
use super::run_tests::{
    AGENT, CloseScript, Opts, Person, RunWorld, Script, WORKER_BODY, WireHandle, branch_ref, drive,
    edits_the_body, events_of, notice_reasons, once, reaches, run_events, sets_the_status, then,
    ticket_file, told_runs,
};
use super::table_tests::{Checks, Rows};
use super::worker::HarnessEnd;
use super::{
    Action, ActionResult, Event, EventKind, FactoryIdentity, FactoryRecords, OwedKind,
    RecordsSnapshot, RunAction, RunOutcome, RunStep, StepChange, StopReason, TickResult,
    WORKFLOW_PATH,
};
use crate::canonical::ItemId;
use crate::repository::RequestId;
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
    world_with(&agent(may_set))
}

/// A world whose approved workflow is the table's and whose agent is
/// `agent`, the text of its file.
fn world_with(agent: &str) -> RunWorld {
    let rw = RunWorld::new(&["Ada"]);
    let (workflow, agent) = (workflow(), agent.to_owned());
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

// -- the close action (Task 7) ----------------------------------------------
//
// K-5, K-6 and K-13: after a closer agent's run publishes `merge_ready`, the
// dispatcher polls, brings the published branches in, removes the worker
// record and publishes, checks the approval against T and P, owes and sends
// the factory's close under a request ID with those tips, and judges each
// answer by state (the published primary, and whether the close left its
// operation unfinished) before the code.
//
// The world is Task 6's, with a closer: a person's approval is pushed to the
// ticket's branch before the run, the closer's run sets `merge_ready`, and
// the workflow attaches `close` to it. Answers the library cannot be made to
// give are scripted through `Wire` (`CloseScript`): `Instead` is an answer
// the close never made, `AfterReal` the answer of a close whose effects
// landed. What a row reads of the close is read from the bare remote, as a
// person would, and from the store.

/// The operator of the table's world.
const OLIVE: &str = "Olive Operator <olive@example.com>";

/// A person who closes tickets and comments on them.
const PAT: &str = "Pat Person <pat@example.com>";

/// The closer: it takes a ticket at `open` or at the approval status, and
/// sets `merge_ready`, which no longer matches its `take`.
fn closer() -> String {
    "---\nharness: claude\nmay_set: [merge_ready]\ntake:\n  - queue: [build]\n    \
     status: [open, merge_approved]\n---\nWork on {ticket}.\n"
        .to_owned()
}

/// What the ticket's branch holds before the closer's run.
#[derive(Clone, Copy)]
enum Before {
    /// A person's approval, and nothing after it.
    Approved,
    /// No approval: the ticket is at `open`.
    Unapproved,
    /// An approval, and a person who then set the status back to `open`.
    Revoked,
    /// An approval, and a person who then added a file of their own.
    Changed,
    /// An approval, and after it a person's comment and a person's change of
    /// `priority` (what stays approved).
    Both,
}

/// A closer's world and its run, seeded at `holding`.
struct Scene {
    rw: RunWorld,
    ticket: ItemId,
    run: i64,
    wire: WireHandle,
}

impl Scene {
    fn new(before: Before) -> Self {
        let rw = world_with(&closer());
        let ticket = rw.ticket(0);
        let person = rw.person();
        let file = ticket_file(&ticket);
        let push = |status: &str| person.pushes_file(&ticket, &file, &text_at(&ticket, status));
        match before {
            Before::Unapproved => {
                push("open");
            }
            Before::Approved => {
                push("merge_approved");
            }
            Before::Revoked => {
                push("merge_approved");
                push("open");
            }
            Before::Changed => {
                push("merge_approved");
                person.pushes_file(&ticket, "notes.txt", "A person's notes.\n");
            }
            Before::Both => {
                push("merge_approved");
                let comment = item_id(600, 7);
                person.pushes_file(
                    &ticket,
                    &comment_path(&ticket, &comment),
                    &comment_text(&comment, &ticket, None, 600, PAT),
                );
                person.pushes_file(
                    &ticket,
                    &file,
                    &text_at(&ticket, "merge_approved").replacen(
                        "queue: build\n",
                        "queue: build\npriority: 3\n",
                        1,
                    ),
                );
            }
        }
        assert_eq!(rw.poll_code(), ResultCode::Ok, "the fixture's poll");
        let run = rw.seed_run("Ada", &ticket);
        Self {
            rw,
            ticket,
            run,
            wire: WireHandle::default(),
        }
    }

    fn person(&self) -> Person {
        self.rw.person()
    }

    /// One dispatcher, ticking until a tick stops it, at most `most` times:
    /// the run needs two ticks to reach `acting`.
    fn until_stopped(&self, most: usize) -> Vec<TickResult> {
        drive(&self.rw, self.opts(), |dispatcher| {
            let mut ticks = Vec::new();
            while ticks.len() < most {
                let tick = dispatcher.tick();
                let stopped = tick.stop.is_some();
                ticks.push(tick);
                if stopped {
                    break;
                }
            }
            ticks
        })
    }

    /// The options of a dispatcher whose closer sets `merge_ready` the first
    /// time it runs, over this scene's wire.
    fn opts(&self) -> Opts {
        Opts::new()
            .harness(once(sets_the_status(&self.ticket, "merge_ready")))
            .wire(&self.wire)
    }

    /// One dispatcher, `count` ticks.
    fn ticks(&self, count: usize) -> Vec<TickResult> {
        drive(&self.rw, self.opts(), |dispatcher| {
            (0..count).map(|_| dispatcher.tick()).collect()
        })
    }

    /// The ticket's file on the bare remote's primary.
    fn main_text(&self) -> String {
        text_on(&self.rw, "refs/heads/main", &self.ticket).unwrap_or_default()
    }

    /// The ticket's file on its published branch, when it has one.
    fn branch_text(&self) -> Option<String> {
        text_on(&self.rw, &branch_ref(&self.ticket), &self.ticket)
    }

    /// The close action's result and reason, once it has a result.
    fn result(&self) -> Option<(ActionResult, Option<String>)> {
        match self.rw.run(self.run).action {
            Some(RunAction::Act {
                action: Action::Close,
                result: Some(result),
                reason,
                ..
            }) => Some((result, reason)),
            _ => None,
        }
    }

    /// The close writes the run owes: `(request, arguments, paid)`.
    fn owed_closes(&self) -> Vec<(String, serde_json::Value, bool)> {
        self.rw
            .run(self.run)
            .owed
            .into_iter()
            .filter(|owed| owed.kind == OwedKind::Close)
            .map(|owed| (owed.id, owed.arguments, owed.paid_at.is_some()))
            .collect()
    }

    /// How many writes of the run are owed and unpaid.
    fn unpaid(&self) -> usize {
        self.rw
            .run(self.run)
            .owed
            .iter()
            .filter(|owed| owed.paid_at.is_none())
            .count()
    }

    /// The `(recipient, reason)` of each notice told so far.
    fn told(&self) -> Vec<(String, String)> {
        self.rw
            .world
            .notices()
            .iter()
            .map(|notice| {
                let text = |key: &str| notice[key].as_str().unwrap_or_default().to_owned();
                (text("recipient"), text("reason"))
            })
            .collect()
    }

    /// The subject of the `run:` wait of the ticket.
    fn run_subject(&self) -> String {
        format!("run:alpha:{}", self.ticket)
    }

    /// The reasons told under the ticket's `run:` subject, in order, from the
    /// notice events (the log does not carry the subject, and the store
    /// forgets the subject when the hold is let go).
    fn waits_told(&self, events: &[Event]) -> Vec<String> {
        events
            .iter()
            .filter_map(|event| match &event.kind {
                EventKind::Notice {
                    subject, reason, ..
                } if *subject == self.run_subject() => Some(reason.clone()),
                _ => None,
            })
            .collect()
    }

    /// The close action as the store holds it.
    fn action(&self) -> Option<RunAction> {
        self.rw.run(self.run).action
    }
}

/// The text of `path` at `reference` of the bare remote.
fn text_on_file(rw: &RunWorld, reference: &str, path: &str) -> Option<String> {
    let bare = rw.bare_repository();
    let tip = bare.refname_to_id(reference).ok()?;
    let tree = bare.find_commit(tip).ok()?.tree().ok()?;
    let entry = tree.get_path(std::path::Path::new(path)).ok()?;
    Some(String::from_utf8_lossy(bare.find_blob(entry.id()).ok()?.content()).into_owned())
}

/// The text of the ticket's file at `reference` of the bare remote.
fn text_on(rw: &RunWorld, reference: &str, ticket: &ItemId) -> Option<String> {
    text_on_file(rw, reference, &ticket_file(ticket))
}

/// Whether `text` records a closure by the dispatcher.
fn closed_by_the_dispatcher(text: &str) -> bool {
    text.contains("closed_at:")
        && text
            .lines()
            .any(|line| line.starts_with("closed_by:") && line.contains("Manyhands Factory"))
}

/// Whether `text` records a closure by someone else.
fn closed_by_a_person(text: &str) -> bool {
    text.contains("closed_at:") && !closed_by_the_dispatcher(text)
}

/// The ticket as a person leaves it when they close it on the primary.
fn closed_by_pat(ticket: &ItemId) -> String {
    format!(
        "---\nqueue: build\nid: {ticket}\ntitle: Build it\ntype: task\nstatus: merge_ready\n\
         closed_at: 2026-12-09T12:00:00Z\nclosed_by: {PAT}\nmanyhands_managed: true\n\
         manyhands_kind: ticket\n---\nBody.\n"
    )
}

/// What `events` print of how the close came out: `closed`,
/// `handed_back:<reason>` and `close_stopped:<code>`, in order. Read from the
/// events' JSON, which is what the operator sees.
fn closing(events: &[Event]) -> Vec<String> {
    events
        .iter()
        .filter_map(|event| {
            let json: serde_json::Value = serde_json::from_str(&event.to_json()).ok()?;
            match json["event"].as_str()? {
                "closed" => Some("closed".to_owned()),
                "handed_back" => Some(format!("handed_back:{}", json["reason"].as_str()?)),
                "close_stopped" => Some(format!("close_stopped:{}", json["code"].as_str()?)),
                _ => None,
            }
        })
        .collect()
}

/// The subjects of the notice events of `events` that start with `prefix`.
fn subjects(events: &[Event], prefix: &str) -> Vec<String> {
    notice_subjects(events)
        .into_iter()
        .filter(|subject| subject.starts_with(prefix))
        .collect()
}

/// What the ticket and the repository look like when this close closed the
/// ticket and nothing more is left (K-13's first row).
fn closed_by_this_close(checks: &mut Checks, s: &Scene, events: &[Event]) {
    checks.equal(
        "the run is over, its close paid and its result `closed`",
        (s.rw.run(s.run).step, s.result(), s.unpaid()),
        (RunStep::Ended, Some((ActionResult::Closed, None)), 0),
    );
    let main = s.main_text();
    checks.that(
        "the bare primary holds the closure, made by the dispatcher's identity",
        closed_by_the_dispatcher(&main),
    );
    checks.that(
        "with no worker on the ticket",
        !main.lines().any(|line| line.starts_with("worker")),
    );
    checks.equal(
        "the published ticket branch is removed from the bare remote",
        s.rw.bare_tip(&branch_ref(&s.ticket)),
        None,
    );
    checks.equal(
        "`closed` is printed, and nothing else of the close",
        closing(events),
        vec!["closed".to_owned()],
    );
    checks.equal("the hold is released", s.rw.holder(&s.ticket), None);
    checks.equal(
        "nobody is told anything",
        (notice_reasons(&s.rw), told_runs(&s.rw)),
        (Vec::<String>::new(), Vec::new()),
    );
}

/// The ticket is handed back with `reason` (K-6), and nothing was closed.
fn handed_back(checks: &mut Checks, s: &Scene, events: &[Event], reason: &str) {
    checks.equal(
        "the run is over, its result `handed_back` with the reason",
        (s.rw.run(s.run).step, s.result(), s.unpaid()),
        (
            RunStep::Ended,
            Some((ActionResult::HandedBack, Some(reason.to_owned()))),
            0,
        ),
    );
    checks.equal(
        "`handed_back` is printed with the reason",
        closing(events),
        vec![format!("handed_back:{reason}")],
    );
    checks.equal(
        "one handback: notice, to the queue's owner, with the reason, and nothing else is told",
        (
            subjects(events, "handback:"),
            told_as(&s.rw, reason)
                .into_iter()
                .map(|(recipient, ticket, _)| (recipient, ticket))
                .collect::<Vec<_>>(),
            notice_reasons(&s.rw),
        ),
        (
            vec![format!("handback:alpha:{}:{}", s.ticket, s.run)],
            vec![(QUINN.to_owned(), s.ticket.to_string())],
            vec![reason.to_owned()],
        ),
    );
    checks.that(
        "the primary does not hold a closure",
        !s.main_text().contains("closed_at:"),
    );
    checks.equal("the hold is released", s.rw.holder(&s.ticket), None);
}

/// A ticket's published branch after a handback: the worker record removed
/// and published, and the status still `merge_ready` (the dispatcher never
/// writes a status).
fn record_removed_status_kept(checks: &mut Checks, s: &Scene) {
    let branch = s.branch_text().unwrap_or_default();
    checks.that(
        "the published branch names no worker",
        !branch.lines().any(|line| line.starts_with("worker")),
    );
    checks.that(
        "its status is still merge_ready",
        branch.contains("status: merge_ready"),
    );
}

#[test]
fn the_close_action() {
    let rows: [(&str, Row); 32] = [
        (
            "an approval that holds: polled, brought in and published with the record removed, then owed and closed under one request with the tips, polled and recorded after the answer; closed by this close",
            a_close_that_holds,
        ),
        (
            "(control) a person's comment and a person's change of priority after the approval still close",
            a_comment_and_a_priority_after_the_approval,
        ),
        (
            "the primary moved at the action's first poll: brought in before the publication, which is one request answered ok, then closed with the moved primary as P",
            the_primary_moved_at_the_first_poll,
        ),
        (
            "the primary moving at every sending: primary_moving told once over two ticks at acting, nothing owed or sent",
            the_primary_moving_at_every_sending,
        ),
        (
            "a conflict bringing in the primary (an overlapping edit after the run's publication): handed back, conflict",
            a_conflict_bringing_in,
        ),
        (
            "remote_branch_deleted at the preliminary publication: handed back with it",
            deleted_at_the_preliminary_publication,
        ),
        (
            "ticket_closed at the preliminary publication: closed_elsewhere",
            closed_at_the_preliminary_publication,
        ),
        (
            "no approval: handed back, no_approval, the record removed and published, the status kept, no close sent",
            |checks| a_void_approval(checks, Before::Unapproved, "no_approval"),
        ),
        ("a revoked approval: handed back, revoked", |checks| {
            a_void_approval(checks, Before::Revoked, "revoked")
        }),
        (
            "content a person changed after the approval: handed back, content_changed",
            |checks| a_void_approval(checks, Before::Changed, "content_changed"),
        ),
        (
            "a workflow missing at a later tick: the run waits at acting, workflow_missing told once, nothing owed or sent",
            a_workflow_missing_at_a_later_tick,
        ),
        (
            "the close answers merge_required before its checkpoint: handed back, close_refused, the record removed, never sent again",
            |checks| refused_before_the_checkpoint(checks, ResultCode::MergeRequired),
        ),
        (
            "a peer pushes the primary after the tips were read: the real close refuses, handed back, close_refused, nothing merged",
            a_peer_pushed_before_the_close,
        ),
        (
            "ticket_closed before the checkpoint after a person closed the ticket: closed_elsewhere, read from the published primary",
            a_person_closed_before_the_checkpoint,
        ),
        (
            "remote_branch_deleted before the checkpoint after a person deleted the branch: handed back with the code",
            deleted_before_the_checkpoint,
        ),
        (
            "busy, busy, poll_yielding, transport_unavailable and both host codes, then ok: one request throughout, one sending a tick, each code told once under run: (the notice log), then closed",
            transient_answers_then_ok,
        ),
        (
            "a transient answer whose following poll answers busy: still told once under run:, owed, sent again and closed",
            a_busy_poll_after_a_transient_answer,
        ),
        (
            "a stop for the operator whose following poll answers busy: still close_stopped",
            a_busy_poll_after_a_stop,
        ),
        (
            "cancelled at two ticks in a row: close_stopped, one close: notice to the operator, never sent again",
            cancelled_twice,
        ),
        (
            "unlock_required: the dispatcher stops; the next dispatcher sends the same request first and closes",
            unlock_required_then_a_restart,
        ),
        (
            "recovery_required with the ticket not closed: close_stopped, one close: notice, the record removed, never sent again",
            |checks| stopped_for_the_operator(checks, ResultCode::RecoveryRequired),
        ),
        (
            "ok with no closure on the published primary (owner decision 1): close_stopped with the code, one close: notice that says nothing is left, the ticket let go, sent once",
            an_unseen_closure_stops_the_close,
        ),
        (
            "a transient answer that left the operation unfinished, then a person's closure on the primary (owner decision 2): owed and sent again under the same request, then closed_elsewhere, nobody told of the close",
            a_persons_closure_after_a_transient_answer,
        ),
        (
            "a clone that cannot be opened after the answer: told once under run: with repository_unreadable, the run waits at acting, the close still owed and unpaid",
            an_unreadable_clone_after_the_answer,
        ),
        (
            "a cleanup stopped after this close published the primary, transport_unavailable: owed, sent again under the same request, closed",
            a_cleanup_stopped_transiently,
        ),
        (
            "a cleanup stopped after this close published the primary, push_rejected: closed, the cleanup recorded, one close: notice, never sent again",
            a_cleanup_stopped_for_good,
        ),
        (
            "a person closed the ticket while this close stopped after its checkpoint: closed_elsewhere, one close: notice for the operation left",
            a_person_closed_while_it_stopped,
        ),
        (
            "the push landed, its answer lost, and the resend answers merge_required: closed, judged by the published primary",
            the_answer_was_lost,
        ),
        (
            "the lock lost before the close: nothing owed or sent, the dispatcher stops",
            the_lock_is_lost_before_the_close,
        ),
        (
            "a restart after the close was owed and before it was sent: the same request, sent before any poll, closes once",
            a_restart_before_the_close_was_sent,
        ),
        (
            "a restart after the close answered and before the answer was recorded: the same request, sent before any poll, its answer applied once",
            a_restart_before_the_answer_was_recorded,
        ),
        (
            "a restart at acting before anything was owed: prepared again from the poll",
            a_restart_before_anything_was_owed,
        ),
    ];
    let mut report = Rows::new();
    for (label, row) in rows {
        calls::forget();
        run::crash::forget();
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
    run::crash::forget();
    report.finish();
}

// -- the rows ---------------------------------------------------------------

fn a_close_that_holds(checks: &mut Checks) {
    let s = Scene::new(Before::Approved);
    // What the bare remote holds just as the close is sent: the tips are
    // those, since the approval was checked against them.
    let at_the_close = Rc::new(Cell::new((None, None)));
    {
        let bare = s.rw.bare_repository();
        let (ticket, seen) = (s.ticket.clone(), at_the_close.clone());
        s.wire.before_close(1, move || {
            seen.set((
                bare.refname_to_id(&branch_ref(&ticket)).ok(),
                bare.refname_to_id("refs/heads/main").ok(),
            ));
        });
    }
    let events = events_of(&s.ticks(4));
    closed_by_this_close(checks, &s, &events);
    let closes = s.wire.closes();
    checks.equal("one close was sent", closes.len(), 1);
    let Some((ticket, request, tips)) = closes.first().cloned() else {
        return;
    };
    checks.equal("for the ticket", ticket, s.ticket.clone());
    checks.equal(
        "the tips are what the bare remote held as the close was sent: its ticket branch and its primary",
        (Some(tips.context), Some(tips.published_primary)),
        at_the_close.get(),
    );
    checks.equal(
        "it was owed first, under that request with the tips, and paid",
        s.owed_closes(),
        vec![(
            request.to_string(),
            serde_json::json!({
                "ticket": s.ticket.to_string(),
                "context": tips.context.to_string(),
                "published_primary": tips.published_primary.to_string(),
            }),
            true,
        )],
    );
    let bare = s.rw.bare_repository();
    let main = s.rw.bare_tip("refs/heads/main");
    checks.that(
        "the tips are the ticket's branch and the primary, both inside the closure",
        main.is_some_and(|main| {
            reaches(&bare, main, tips.context) && reaches(&bare, main, tips.published_primary)
        }),
    );
    let order = s.wire.order();
    checks.that(
        "the repository was polled after the close, before anything later",
        order
            .iter()
            .rposition(|call| *call == "close")
            .is_some_and(|at| order[at + 1..].contains(&"poll")),
    );
    checks.that(
        "and what the poll fetched, the closure, is recorded as seen",
        main.is_some_and(|main| {
            RecordsSnapshot::load(&s.rw.world.store, &s.rw.source())
                .is_ok_and(|records| records.seen_from_remote(main))
        }),
    );
}

fn a_comment_and_a_priority_after_the_approval(checks: &mut Checks) {
    let s = Scene::new(Before::Both);
    let events = events_of(&s.ticks(4));
    closed_by_this_close(checks, &s, &events);
}

/// The primary moves at the first poll after the run's own publication, which
/// is K-5's step 1: the action's publication is then one request, answered
/// `ok`, with no `merge_required` and no cancellation to teach it.
fn the_primary_moved_at_the_first_poll(checks: &mut Checks) {
    let s = Scene::new(Before::Approved);
    let moved = Rc::new(Cell::new(None));
    let armed = Rc::new(Cell::new(false));
    {
        let armed = armed.clone();
        s.wire.before_sync(1, move || armed.set(true));
    }
    for nth in 1..=60 {
        let (person, armed, moved) = (s.person(), armed.clone(), moved.clone());
        s.wire.before_poll(nth, move || {
            if armed.replace(false) {
                moved.set(Some(person.moves_primary("other.txt", "other\n")));
            }
        });
    }
    let events = events_of(&s.ticks(4));
    closed_by_this_close(checks, &s, &events);
    checks.that("the primary moved (fixture)", moved.get().is_some());
    checks.equal(
        "the close was given the moved primary as P",
        s.wire
            .closes()
            .first()
            .map(|(_, _, tips)| tips.published_primary),
        moved.get(),
    );
    checks.that(
        "and the closure holds what the person published",
        text_on_file(&s.rw, "refs/heads/main", "other.txt").is_some(),
    );
    checks.equal(
        "the run's publication and the action's: two requests, no cancellation",
        (s.wire.sync_requests().len(), s.wire.cancels()),
        (2, 0),
    );
}

fn the_primary_moving_at_every_sending(checks: &mut Checks) {
    let s = Scene::new(Before::Approved);
    for nth in 2..=24 {
        let person = s.person();
        s.wire.before_sync(nth, move || {
            person.moves_primary(&format!("moved-{nth}.txt"), "moved\n");
        });
    }
    // The run reaches `acting` in tick 2; ticks 2 and 3 are the action's.
    let (seen, ticks) = drive(&s.rw, s.opts(), |dispatcher| {
        let mut ticks = Vec::new();
        let mut seen = Vec::new();
        for _ in 0..3 {
            ticks.push(dispatcher.tick());
            seen.push((s.wire.sync_requests().len(), s.rw.run(s.run).step));
        }
        (seen, ticks)
    });
    let events = events_of(&ticks);
    checks.that(
        "tick 2 sent between two and four requests for the branch, and the run waits at acting",
        (2..=4).contains(&(seen[1].0 - seen[0].0)) && seen[1].1 == RunStep::Acting,
    );
    checks.that(
        "tick 3 sent between one and four, and the run still waits at acting",
        (1..=4).contains(&(seen[2].0 - seen[1].0)) && seen[2].1 == RunStep::Acting,
    );
    checks.equal(
        "primary_moving is told once under the run's subject, to the operator, over the two ticks",
        (s.waits_told(&events), s.told()),
        (
            vec!["primary_moving".to_owned()],
            vec![(OLIVE.to_owned(), "primary_moving".to_owned())],
        ),
    );
    checks.equal(
        "nothing was owed or sent as a close, and no result is recorded",
        (s.wire.closes().len(), s.owed_closes().len(), s.result()),
        (0, 0, None),
    );
}

fn a_conflict_bringing_in(checks: &mut Checks) {
    let s = Scene::new(Before::Approved);
    {
        // After the run's own publication a person changes the very line the
        // branch changed (`status`) on the primary; the next poll is the
        // action's first, and its bring-in conflicts.
        let (person, ticket) = (s.person(), s.ticket.clone());
        let current = s.main_text();
        let armed = Rc::new(Cell::new(false));
        {
            let armed = armed.clone();
            s.wire.before_sync(1, move || armed.set(true));
        }
        for nth in 1..=60 {
            let (person, ticket, armed, current) = (
                person.clone(),
                ticket.clone(),
                armed.clone(),
                current.clone(),
            );
            s.wire.before_poll(nth, move || {
                if armed.replace(false) {
                    person.moves_primary(
                        &ticket_file(&ticket),
                        &current.replace("status: open", "status: review_ready"),
                    );
                }
            });
        }
    }
    let events = events_of(&s.ticks(4));
    checks.equal(
        "the run is over, handed back for the conflict",
        (s.rw.run(s.run).step, s.result()),
        (
            RunStep::Ended,
            Some((ActionResult::HandedBack, Some("conflict".to_owned()))),
        ),
    );
    checks.equal(
        "`handed_back` is printed with the reason",
        closing(&events),
        vec!["handed_back:conflict".to_owned()],
    );
    checks.equal(
        "one handback: notice, to the queue's owner",
        (
            subjects(&events, "handback:"),
            told_as(&s.rw, "conflict").len(),
        ),
        (vec![format!("handback:alpha:{}:{}", s.ticket, s.run)], 1),
    );
    checks.equal(
        "no close was sent, and the hold is released",
        (s.wire.closes().len(), s.rw.holder(&s.ticket)),
        (0, None),
    );
}

fn deleted_at_the_preliminary_publication(checks: &mut Checks) {
    let s = Scene::new(Before::Approved);
    {
        let (bare, ticket) = (s.rw.bare_repository(), s.ticket.clone());
        s.wire.before_sync(2, move || {
            bare.find_reference(&branch_ref(&ticket))
                .unwrap()
                .delete()
                .unwrap();
        });
    }
    let events = events_of(&s.ticks(4));
    handed_back(checks, &s, &events, "remote_branch_deleted");
    checks.equal("no close was sent", s.wire.closes().len(), 0);
}

fn closed_at_the_preliminary_publication(checks: &mut Checks) {
    let s = Scene::new(Before::Approved);
    // The action's first request and its resend after the cancellation.
    s.wire.answer_sync(2, ResultCode::TicketClosed);
    s.wire.answer_sync(3, ResultCode::TicketClosed);
    let events = events_of(&s.ticks(4));
    checks.equal(
        "the run is over, closed_elsewhere, with nothing owed",
        (s.rw.run(s.run).step, s.result(), s.unpaid()),
        (
            RunStep::Ended,
            Some((ActionResult::ClosedElsewhere, None)),
            0,
        ),
    );
    checks.equal(
        "no close was sent, nobody is told, and the hold is released",
        (
            s.wire.closes().len(),
            closing(&events),
            notice_reasons(&s.rw),
            s.rw.holder(&s.ticket),
        ),
        (0, Vec::<String>::new(), Vec::<String>::new(), None),
    );
}

fn a_void_approval(checks: &mut Checks, before: Before, reason: &str) {
    let s = Scene::new(before);
    let events = events_of(&s.ticks(4));
    handed_back(checks, &s, &events, reason);
    record_removed_status_kept(checks, &s);
    checks.equal("no close request was sent", s.wire.closes().len(), 0);
    checks.equal("nor owed", s.owed_closes().len(), 0);
}

fn refused_before_the_checkpoint(checks: &mut Checks, code: ResultCode) {
    let s = Scene::new(Before::Approved);
    s.wire.answer_close([CloseScript::Instead(code, false)]);
    let events = events_of(&s.ticks(4));
    handed_back(checks, &s, &events, "close_refused");
    record_removed_status_kept(checks, &s);
    checks.equal(
        "the close was sent once and never again, its request paid",
        (
            s.wire.closes().len(),
            s.owed_closes().iter().filter(|(_, _, paid)| *paid).count(),
        ),
        (1, 1),
    );
}

fn a_peer_pushed_before_the_close(checks: &mut Checks) {
    let s = Scene::new(Before::Approved);
    let moved = Rc::new(Cell::new(None));
    {
        let (person, moved) = (s.person(), moved.clone());
        s.wire.before_close(1, move || {
            moved.set(Some(person.moves_primary("peer.txt", "a peer's file\n")));
        });
    }
    let events = events_of(&s.ticks(4));
    handed_back(checks, &s, &events, "close_refused");
    record_removed_status_kept(checks, &s);
    checks.equal(
        "nothing was merged with the peer's commit and nothing pushed: the primary is the peer's",
        s.rw.bare_tip("refs/heads/main"),
        moved.get(),
    );
    checks.equal("the close was sent once", s.wire.closes().len(), 1);
}

fn a_person_closed_before_the_checkpoint(checks: &mut Checks) {
    let s = Scene::new(Before::Approved);
    s.wire
        .answer_close([CloseScript::Instead(ResultCode::TicketClosed, false)]);
    {
        let (person, ticket) = (s.person(), s.ticket.clone());
        s.wire.before_close(1, move || {
            person.moves_primary(&ticket_file(&ticket), &closed_by_pat(&ticket));
        });
    }
    let events = events_of(&s.ticks(4));
    checks.equal(
        "the run is over, closed_elsewhere (the primary shows a person's closure), paid",
        (s.rw.run(s.run).step, s.result(), s.unpaid()),
        (
            RunStep::Ended,
            Some((ActionResult::ClosedElsewhere, None)),
            0,
        ),
    );
    checks.that(
        "the primary's closure is the person's",
        closed_by_a_person(&s.main_text()),
    );
    checks.equal(
        "nobody is told, nothing of the close is printed, the hold is released, the close was sent once",
        (
            notice_reasons(&s.rw),
            closing(&events),
            s.rw.holder(&s.ticket),
            s.wire.closes().len(),
        ),
        (Vec::<String>::new(), Vec::<String>::new(), None, 1),
    );
}

fn deleted_before_the_checkpoint(checks: &mut Checks) {
    let s = Scene::new(Before::Approved);
    s.wire
        .answer_close([CloseScript::Instead(ResultCode::RemoteBranchDeleted, false)]);
    {
        let (bare, ticket) = (s.rw.bare_repository(), s.ticket.clone());
        s.wire.before_close(1, move || {
            bare.find_reference(&branch_ref(&ticket))
                .unwrap()
                .delete()
                .unwrap();
        });
    }
    let events = events_of(&s.ticks(4));
    handed_back(checks, &s, &events, "remote_branch_deleted");
    checks.equal("the close was sent once", s.wire.closes().len(), 1);
}

fn transient_answers_then_ok(checks: &mut Checks) {
    let s = Scene::new(Before::Approved);
    let codes = [
        (ResultCode::Busy, false),
        (ResultCode::Busy, false),
        (ResultCode::PollYielding, false),
        (ResultCode::TransportUnavailable, true),
        (ResultCode::HostApprovalRequired, true),
        (ResultCode::HostReplacementRequired, false),
    ];
    s.wire.answer_close(
        codes
            .iter()
            .map(|(code, unfinished)| CloseScript::Instead(*code, *unfinished)),
    );
    let ticks = s.ticks(codes.len() + 3);
    let events = events_of(&ticks);
    let closes = s.wire.closes();
    checks.equal(
        "one sending each tick, all under one request",
        (
            closes.len(),
            closes
                .iter()
                .map(|(_, request, _)| *request)
                .collect::<std::collections::HashSet<RequestId>>()
                .len(),
        ),
        (codes.len() + 1, 1),
    );
    checks.that(
        "the same tips each time",
        closes.windows(2).all(|pair| pair[0].2 == pair[1].2),
    );
    let mut told = s.waits_told(&events);
    told.sort();
    checks.equal(
        "each wait is told once under run:, with its code",
        told,
        [
            "busy",
            "host_approval_required",
            "host_replacement_required",
            "poll_yielding",
            "transport_unavailable",
        ]
        .map(str::to_owned)
        .to_vec(),
    );
    checks.equal(
        "the last answer closes it, by this close, with one request paid",
        (
            s.rw.run(s.run).step,
            s.result(),
            closing(&events),
            s.owed_closes().len(),
            s.unpaid(),
        ),
        (
            RunStep::Ended,
            Some((ActionResult::Closed, None)),
            vec!["closed".to_owned()],
            1,
            0,
        ),
    );
}

fn cancelled_twice(checks: &mut Checks) {
    let s = Scene::new(Before::Approved);
    s.wire.answer_close([
        CloseScript::Instead(ResultCode::Cancelled, true),
        CloseScript::Instead(ResultCode::Cancelled, true),
    ]);
    let events = events_of(&s.ticks(4));
    checks.equal(
        "the run is over, close_stopped with the code",
        (s.rw.run(s.run).step, s.result(), s.unpaid()),
        (
            RunStep::Ended,
            Some((ActionResult::CloseStopped, Some("cancelled".to_owned()))),
            0,
        ),
    );
    checks.equal(
        "`close_stopped` is printed with the code",
        closing(&events),
        vec!["close_stopped:cancelled".to_owned()],
    );
    checks.equal(
        "one close: notice, to the operator; the first answer was told under run:",
        (subjects(&events, "close:"), s.told()),
        (
            vec![format!("close:alpha:{}:{}", s.ticket, s.run)],
            vec![
                (OLIVE.to_owned(), "cancelled".to_owned()),
                (OLIVE.to_owned(), "cancelled".to_owned()),
            ],
        ),
    );
    checks.equal(
        "sent twice and never again, in four ticks; the hold is released",
        (s.wire.closes().len(), s.rw.holder(&s.ticket)),
        (2, None),
    );
}

fn unlock_required_then_a_restart(checks: &mut Checks) {
    let s = Scene::new(Before::Approved);
    s.wire
        .answer_close([CloseScript::Instead(ResultCode::UnlockRequired, true)]);
    let first = s.until_stopped(5);
    checks.equal(
        "the dispatcher stops, for the key",
        first.last().and_then(|tick| tick.stop),
        Some(StopReason::Key(ResultCode::UnlockRequired)),
    );
    checks.equal(
        "the close is still owed, sent once, the run still at acting",
        (s.unpaid(), s.wire.closes().len(), s.rw.run(s.run).step),
        (1, 1, RunStep::Acting),
    );
    let sent = s.wire.closes();
    let again = WireHandle::default();
    let ticks = drive(&s.rw, Opts::new().wire(&again), |dispatcher| {
        vec![dispatcher.tick(), dispatcher.tick()]
    });
    checks.equal(
        "the next dispatcher's first call is the close, before any poll",
        again.order().first().copied(),
        Some("close"),
    );
    checks.equal(
        "under the same request, with the same tips",
        again
            .closes()
            .first()
            .map(|(_, request, tips)| (*request, *tips)),
        sent.first().map(|(_, request, tips)| (*request, *tips)),
    );
    closed_by_this_close(checks, &s, &events_of(&ticks));
}

/// The answer is scripted (`Instead`), so no closure operation is left in the
/// registry and the hold's release here is the dispatcher's own. What the
/// poll that follows a real stop past the checkpoint answers is pinned in
/// `repository::closure::tips_tests` (`ok`, ruling 7-14), which is what
/// `let_go`'s poll meets.
fn stopped_for_the_operator(checks: &mut Checks, code: ResultCode) {
    let s = Scene::new(Before::Approved);
    s.wire.answer_close([CloseScript::Instead(code, true)]);
    let events = events_of(&s.ticks(4));
    checks.equal(
        "the run is over, close_stopped with the code",
        (s.rw.run(s.run).step, s.result(), s.unpaid()),
        (
            RunStep::Ended,
            Some((ActionResult::CloseStopped, Some(code.as_str().to_owned()))),
            0,
        ),
    );
    record_removed_status_kept(checks, &s);
    checks.equal(
        "`close_stopped` is printed with the code",
        closing(&events),
        vec![format!("close_stopped:{}", code.as_str())],
    );
    checks.equal(
        "one close: notice, to the operator, and nothing else is told",
        (
            subjects(&events, "close:"),
            told_as(&s.rw, code.as_str())
                .into_iter()
                .map(|(recipient, _, _)| recipient)
                .collect::<Vec<_>>(),
            notice_reasons(&s.rw),
        ),
        (
            vec![format!("close:alpha:{}:{}", s.ticket, s.run)],
            vec![OLIVE.to_owned()],
            vec![code.as_str().to_owned()],
        ),
    );
    let detail = told_as(&s.rw, code.as_str())
        .into_iter()
        .next()
        .map(|(_, _, detail)| detail)
        .unwrap_or_default();
    checks.that(
        "its text says the operation is left, that factory abandon-close ends it without merging what moved, that operation resume merges without the approval check, and never advises operation abandon; no ref or path",
        detail.contains("factory abandon-close")
            && detail.contains("operation resume")
            && detail.contains("without the approval check")
            && !detail.contains("operation abandon")
            && !detail.contains("refs/")
            && !detail.contains('/'),
    );
    checks.equal(
        "sent once and never again; the ticket is not closed on the primary; the hold is released",
        (
            s.wire.closes().len(),
            s.main_text().contains("closed_at:"),
            s.rw.holder(&s.ticket),
        ),
        (1, false, None),
    );
}

/// Owner decision 1: an answer that says the ticket was closed, while the
/// published primary shows no closure, stops the close and tells the
/// operator, whatever else the close did. The ticket is let go and no status
/// is written.
fn an_unseen_closure_stops_the_close(checks: &mut Checks) {
    let s = Scene::new(Before::Approved);
    s.wire
        .answer_close([CloseScript::Instead(ResultCode::Ok, false)]);
    let events = events_of(&s.ticks(4));
    checks.equal(
        "the run is over, close_stopped with the code, paid",
        (s.rw.run(s.run).step, s.result(), s.unpaid()),
        (
            RunStep::Ended,
            Some((ActionResult::CloseStopped, Some("ok".to_owned()))),
            0,
        ),
    );
    record_removed_status_kept(checks, &s);
    checks.equal(
        "`close_stopped` is printed with the code, one close: notice, and the wait is not told under run:",
        (
            closing(&events),
            subjects(&events, "close:"),
            s.waits_told(&events),
        ),
        (
            vec!["close_stopped:ok".to_owned()],
            vec![format!("close:alpha:{}:{}", s.ticket, s.run)],
            Vec::<String>::new(),
        ),
    );
    let notices = told_as(&s.rw, "ok");
    checks.equal(
        "told to the operator only, for this ticket",
        notices
            .iter()
            .map(|(recipient, ticket, _)| (recipient.clone(), ticket.clone()))
            .collect::<Vec<_>>(),
        vec![(OLIVE.to_owned(), s.ticket.to_string())],
    );
    let detail = notices.first().map(|(_, _, detail)| detail.as_str());
    checks.that(
        "its text says nothing is left, and points at no recovery",
        detail
            .is_some_and(|text| text.contains("nothing of it is left") && !text.contains("resume")),
    );
    checks.equal(
        "sent once and never again; the ticket is not closed on the primary; the hold is released",
        (
            s.wire.closes().len(),
            s.main_text().contains("closed_at:"),
            s.rw.holder(&s.ticket),
        ),
        (1, false, None),
    );
}

/// Owner decision 2: a person's closure judged with a transient code while
/// the close left its operation unfinished keeps the close owed; the resend
/// reaches the library's refusal and is then paid `closed_elsewhere`.
fn a_persons_closure_after_a_transient_answer(checks: &mut Checks) {
    let s = Scene::new(Before::Approved);
    s.wire.answer_close([
        CloseScript::Instead(ResultCode::TransportUnavailable, true),
        CloseScript::Instead(ResultCode::TicketClosed, false),
    ]);
    {
        let (person, ticket) = (s.person(), s.ticket.clone());
        s.wire.before_close(1, move || {
            person.moves_primary(&ticket_file(&ticket), &closed_by_pat(&ticket));
        });
    }
    let events = events_of(&s.ticks(5));
    checks.equal(
        "the run is over, closed_elsewhere, paid",
        (s.rw.run(s.run).step, s.result(), s.unpaid()),
        (
            RunStep::Ended,
            Some((ActionResult::ClosedElsewhere, None)),
            0,
        ),
    );
    checks.equal(
        "the transient code was told once under run:, nobody is told of the close, and nothing of it is printed",
        (
            s.waits_told(&events),
            subjects(&events, "close:"),
            closing(&events),
        ),
        (
            vec!["transport_unavailable".to_owned()],
            Vec::<String>::new(),
            Vec::<String>::new(),
        ),
    );
    checks.equal(
        "sent twice, under one request; the hold is released",
        (
            s.wire
                .closes()
                .iter()
                .map(|(_, request, _)| *request)
                .collect::<std::collections::HashSet<RequestId>>()
                .len(),
            s.wire.closes().len(),
            s.rw.holder(&s.ticket),
        ),
        (1, 2, None),
    );
}

/// A clone that cannot be opened when the answer is read does not read as
/// an open ticket: the run waits at `acting`, told once under run:, and the
/// close stays owed and unpaid, to be sent again under its request.
fn an_unreadable_clone_after_the_answer(checks: &mut Checks) {
    let s = Scene::new(Before::Approved);
    s.wire
        .answer_close([CloseScript::Instead(ResultCode::Ok, false)]);
    let clone = s.rw.world.clone_path("alpha");
    let head = if clone.join(".git").exists() {
        clone.join(".git")
    } else {
        clone
    }
    .join("HEAD");
    let away = head.with_file_name("HEAD.away");
    s.wire
        .before_close(1, move || fs::rename(&head, &away).unwrap());
    let events = events_of(&s.ticks(3));
    checks.equal(
        "told once under run: with repository_unreadable",
        s.waits_told(&events),
        vec!["repository_unreadable".to_owned()],
    );
    checks.equal(
        "sent once; the run waits at acting with no result, the close owed and unpaid; nothing of a stop is told",
        (
            s.wire.closes().len(),
            s.rw.run(s.run).step,
            s.result(),
            s.owed_closes().iter().map(|(_, _, paid)| *paid).collect::<Vec<_>>(),
            closing(&events),
        ),
        (1, RunStep::Acting, None, vec![false], Vec::<String>::new()),
    );
}

fn a_cleanup_stopped_transiently(checks: &mut Checks) {
    let s = Scene::new(Before::Approved);
    s.wire.answer_close([CloseScript::AfterReal(
        ResultCode::TransportUnavailable,
        true,
    )]);
    let events = events_of(&s.ticks(4));
    checks.that(
        "the primary holds this close's closure",
        closed_by_the_dispatcher(&s.main_text()),
    );
    checks.equal(
        "sent again at the next tick under the same request",
        (
            s.wire.closes().len(),
            s.wire
                .closes()
                .iter()
                .map(|(_, request, _)| *request)
                .collect::<std::collections::HashSet<RequestId>>()
                .len(),
        ),
        (2, 1),
    );
    checks.equal(
        "told once under run:, with the code; no close: notice (the second answer finished it)",
        (s.waits_told(&events), notice_reasons(&s.rw)),
        (
            vec!["transport_unavailable".to_owned()],
            vec!["transport_unavailable".to_owned()],
        ),
    );
    checks.equal(
        "closed, once printed",
        (s.rw.run(s.run).step, s.result(), closing(&events)),
        (
            RunStep::Ended,
            Some((ActionResult::Closed, None)),
            vec!["closed".to_owned()],
        ),
    );
}

fn a_cleanup_stopped_for_good(checks: &mut Checks) {
    let s = Scene::new(Before::Approved);
    s.wire
        .answer_close([CloseScript::AfterReal(ResultCode::PushRejected, true)]);
    let events = events_of(&s.ticks(4));
    checks.equal(
        "closed by this close, the request finished, the operation left to the operator: the action records the cleanup's code",
        (
            s.rw.run(s.run).step,
            s.action(),
            s.unpaid(),
            closing(&events),
        ),
        (
            RunStep::Ended,
            Some(RunAction::Act {
                action: Action::Close,
                result: Some(ActionResult::Closed),
                reason: None,
                cleanup: Some("push_rejected".to_owned()),
            }),
            0,
            vec!["closed".to_owned()],
        ),
    );
    checks.that(
        "the primary holds this close's closure",
        closed_by_the_dispatcher(&s.main_text()),
    );
    checks.equal(
        "one close: notice, to the operator, with the code; sent once and never again",
        (
            subjects(&events, "close:"),
            told_as(&s.rw, "push_rejected")
                .into_iter()
                .map(|(recipient, _, _)| recipient)
                .collect::<Vec<_>>(),
            notice_reasons(&s.rw),
            s.wire.closes().len(),
        ),
        (
            vec![format!("close:alpha:{}:{}", s.ticket, s.run)],
            vec![OLIVE.to_owned()],
            vec!["push_rejected".to_owned()],
            1,
        ),
    );
}

fn a_person_closed_while_it_stopped(checks: &mut Checks) {
    let s = Scene::new(Before::Approved);
    s.wire
        .answer_close([CloseScript::Instead(ResultCode::RecoveryRequired, true)]);
    {
        let (person, ticket) = (s.person(), s.ticket.clone());
        s.wire.before_close(1, move || {
            person.moves_primary(&ticket_file(&ticket), &closed_by_pat(&ticket));
        });
    }
    let events = events_of(&s.ticks(4));
    checks.equal(
        "the person's closure: closed_elsewhere, paid",
        (s.rw.run(s.run).step, s.result(), s.unpaid()),
        (
            RunStep::Ended,
            Some((ActionResult::ClosedElsewhere, None)),
            0,
        ),
    );
    checks.equal(
        "one close: notice, to the operator, for the operation left; nothing of the close is printed",
        (
            subjects(&events, "close:"),
            told_as(&s.rw, "recovery_required")
                .into_iter()
                .map(|(recipient, _, _)| recipient)
                .collect::<Vec<_>>(),
            closing(&events),
        ),
        (
            vec![format!("close:alpha:{}:{}", s.ticket, s.run)],
            vec![OLIVE.to_owned()],
            Vec::<String>::new(),
        ),
    );
    checks.equal(
        "sent once; the hold is released",
        (s.wire.closes().len(), s.rw.holder(&s.ticket)),
        (1, None),
    );
}

fn the_answer_was_lost(checks: &mut Checks) {
    let s = Scene::new(Before::Approved);
    s.wire.answer_close([
        CloseScript::AfterReal(ResultCode::TransportUnavailable, true),
        CloseScript::Instead(ResultCode::MergeRequired, false),
    ]);
    let events = events_of(&s.ticks(4));
    checks.that(
        "the primary holds this close's closure",
        closed_by_the_dispatcher(&s.main_text()),
    );
    checks.equal(
        "closed by this close, whatever the resend answered: the state is judged first; one request",
        (
            s.rw.run(s.run).step,
            s.result(),
            closing(&events),
            s.wire.closes().len(),
        ),
        (
            RunStep::Ended,
            Some((ActionResult::Closed, None)),
            vec!["closed".to_owned()],
            2,
        ),
    );
    checks.equal(
        "never handed back, and only the first answer's wait is told",
        notice_reasons(&s.rw),
        vec!["transport_unavailable".to_owned()],
    );
}

fn the_lock_is_lost_before_the_close(checks: &mut Checks) {
    let s = Scene::new(Before::Approved);
    {
        let lock = s.rw.world.lock_path();
        s.wire.before_sync(2, move || {
            fs::remove_file(&lock).unwrap();
        });
    }
    let ticks = s.ticks(2);
    checks.that(
        "the dispatcher stops, for the lock",
        ticks
            .iter()
            .any(|tick| tick.stop == Some(StopReason::LockLost)),
    );
    checks.equal(
        "nothing was owed or sent as a close, and the run is still at acting",
        (
            s.wire.closes().len(),
            s.owed_closes().len(),
            s.rw.run(s.run).step,
        ),
        (0, 0, RunStep::Acting),
    );
}

fn a_restart_before_the_close_was_sent(checks: &mut Checks) {
    let s = Scene::new(Before::Approved);
    run::stop_at(Point::new(Where::BeforeCall(
        RunStep::Acting,
        OwedKind::Close,
    )));
    let first = s.until_stopped(5);
    checks.that("the process ended there", run::crash::fired());
    checks.equal(
        "the close is owed, unpaid, and was not sent",
        (
            s.owed_closes().iter().filter(|(_, _, paid)| !paid).count(),
            s.wire.closes().len(),
        ),
        (1, 0),
    );
    let owed = s.owed_closes();
    let again = WireHandle::default();
    let ticks = drive(&s.rw, Opts::new().wire(&again), |dispatcher| {
        vec![dispatcher.tick(), dispatcher.tick()]
    });
    checks.equal(
        "the new dispatcher's first call is the close, before any poll",
        again.order().first().copied(),
        Some("close"),
    );
    checks.equal(
        "under the owed request with the owed tips",
        again.closes().first().map(|(_, request, tips)| {
            (
                request.to_string(),
                serde_json::json!({
                    "ticket": s.ticket.to_string(),
                    "context": tips.context.to_string(),
                    "published_primary": tips.published_primary.to_string(),
                }),
            )
        }),
        owed.first()
            .map(|(request, arguments, _)| (request.clone(), arguments.clone())),
    );
    let mut events = events_of(&first);
    events.extend(events_of(&ticks));
    closed_by_this_close(checks, &s, &events);
    checks.equal("sent once in all", again.closes().len(), 1);
}

fn a_restart_before_the_answer_was_recorded(checks: &mut Checks) {
    let s = Scene::new(Before::Approved);
    run::stop_at(Point::new(Where::BeforePaid(
        RunStep::Acting,
        OwedKind::Close,
    )));
    let first = s.until_stopped(5);
    checks.that("the process ended there", run::crash::fired());
    let closed_at = s.rw.bare_tip("refs/heads/main");
    checks.equal(
        "the close was sent and made, its request still owed and unpaid",
        (
            s.wire.closes().len(),
            s.owed_closes().iter().filter(|(_, _, paid)| !paid).count(),
            closed_by_the_dispatcher(&s.main_text()),
        ),
        (1, 1, true),
    );
    let again = WireHandle::default();
    let ticks = drive(&s.rw, Opts::new().wire(&again), |dispatcher| {
        vec![dispatcher.tick(), dispatcher.tick()]
    });
    checks.equal(
        "the new dispatcher's first call is the close, before any poll, under the same request",
        (
            again.order().first().copied(),
            again.closes().first().map(|(_, request, _)| *request),
        ),
        (
            Some("close"),
            s.wire.closes().first().map(|(_, request, _)| *request),
        ),
    );
    let mut events = events_of(&first);
    events.extend(events_of(&ticks));
    closed_by_this_close(checks, &s, &events);
    checks.equal(
        "the answer was applied once: the primary is as the first close left it",
        s.rw.bare_tip("refs/heads/main"),
        closed_at,
    );
}

fn a_restart_before_anything_was_owed(checks: &mut Checks) {
    let s = Scene::new(Before::Approved);
    run::stop_at(Point::new(Where::Step(RunStep::Acting)));
    s.until_stopped(5);
    checks.that("the process ended there", run::crash::fired());
    checks.equal(
        "the run is at acting with its action recorded and nothing owed or sent",
        (
            s.rw.run(s.run).step,
            s.rw.run(s.run).action,
            s.owed_closes().len(),
            s.wire.closes().len(),
        ),
        (
            RunStep::Acting,
            Some(RunAction::Act {
                action: Action::Close,
                result: None,
                reason: None,
                cleanup: None,
            }),
            0,
            0,
        ),
    );
    let again = WireHandle::default();
    let ticks = drive(&s.rw, Opts::new().wire(&again), |dispatcher| {
        vec![dispatcher.tick(), dispatcher.tick()]
    });
    checks.equal(
        "the new dispatcher prepares the close again from the poll: its first call is a poll, and one close is sent",
        (again.order().first().copied(), again.closes().len()),
        (Some("poll"), 1),
    );
    closed_by_this_close(checks, &s, &events_of(&ticks));
}

fn a_workflow_missing_at_a_later_tick(checks: &mut Checks) {
    let s = Scene::new(Before::Approved);
    run::stop_at(Point::new(Where::Step(RunStep::Acting)));
    s.until_stopped(5);
    checks.that(
        "the process ended at the start of acting",
        run::crash::fired(),
    );
    // The workflow a person publishes next does not parse: the repository has
    // none at the next tick.
    s.person().moves_primary(WORKFLOW_PATH, "statuses = [\n");
    let again = WireHandle::default();
    let ticks = drive(&s.rw, Opts::new().wire(&again), |dispatcher| {
        (0..3).map(|_| dispatcher.tick()).collect::<Vec<_>>()
    });
    let events = events_of(&ticks);
    checks.equal(
        "the run waits at acting with no result, nothing owed or sent",
        (
            s.rw.run(s.run).step,
            s.result(),
            s.owed_closes().len(),
            again.closes().len(),
        ),
        (RunStep::Acting, None, 0, 0),
    );
    checks.equal(
        "workflow_missing is told once under the run's subject, over three ticks",
        s.waits_told(&events),
        vec!["workflow_missing".to_owned()],
    );
}

/// The poll that follows the close's answer answers `busy`, as the library
/// expects after a transient stop (ruling 7-1): the close's own answer and
/// the state still decide.
fn a_busy_poll_after_a_transient_answer(checks: &mut Checks) {
    let s = Scene::new(Before::Approved);
    s.wire
        .answer_close([CloseScript::Instead(ResultCode::TransportUnavailable, true)]);
    busy_after_the_first_close(&s);
    let events = events_of(&s.ticks(4));
    checks.equal(
        "told once under run: with the close's code, not the poll's",
        s.waits_told(&events),
        vec!["transport_unavailable".to_owned()],
    );
    checks.equal(
        "sent again at the next tick under the same request, then closed once",
        (
            s.wire.closes().len(),
            s.wire
                .closes()
                .iter()
                .map(|(_, request, _)| *request)
                .collect::<std::collections::HashSet<RequestId>>()
                .len(),
            s.rw.run(s.run).step,
            s.result(),
            closing(&events),
        ),
        (
            2,
            1,
            RunStep::Ended,
            Some((ActionResult::Closed, None)),
            vec!["closed".to_owned()],
        ),
    );
}

fn a_busy_poll_after_a_stop(checks: &mut Checks) {
    let s = Scene::new(Before::Approved);
    s.wire
        .answer_close([CloseScript::Instead(ResultCode::RecoveryRequired, true)]);
    busy_after_the_first_close(&s);
    let events = events_of(&s.ticks(4));
    checks.equal(
        "close_stopped with the code, one close: notice, sent once",
        (
            s.result(),
            closing(&events),
            subjects(&events, "close:"),
            s.wire.closes().len(),
        ),
        (
            Some((
                ActionResult::CloseStopped,
                Some("recovery_required".to_owned()),
            )),
            vec!["close_stopped:recovery_required".to_owned()],
            vec![format!("close:alpha:{}:{}", s.ticket, s.run)],
            1,
        ),
    );
}

/// The poll right after the first close answers `busy`, without being made.
fn busy_after_the_first_close(s: &Scene) {
    let wire = s.wire.clone();
    s.wire.before_close(1, move || {
        wire.answer_poll(wire.polls() + 1, ResultCode::Busy);
    });
}
