//! The Cycle's end-to-end tests: `implement_refuse_and_park` (acceptance row
//! A11, `MH-DISPATCH-006`) and `review_approve_and_close` (Cycle 06c,
//! acceptance A-14), which is described after its helpers.
//!
//! One factory over one repository, `alpha`, with one worker, Ada, of the
//! agent `implementer` (it takes `open` tickets of queue `build` and may set
//! `review_ready`). Four tickets, each run through the dispatcher's own
//! `tick` over the publication seam, with a `TestHost` whose `FakeHarness`
//! does a different thing for each ticket:
//!
//! 1. the first ticket's run comments on it, makes a ticket of its own with a
//!    comment, and sets `review_ready`: its commits, comment and new ticket
//!    are published and the ticket is let go;
//! 2. the second ticket's run sets `merge_approved`, a status the agent may
//!    not set: the ticket is flagged and nothing of the run is published;
//! 3. the third ticket's run edits the ticket's body while a person publishes
//!    an edit of the same lines: the ticket is parked, its worker record
//!    kept and the work kept at the run's refs;
//! 4. an operator then merges the kept work with Git in the third ticket's
//!    worktree in the factory clone and leaves the merge unfinished; the
//!    fourth ticket, published meanwhile, is taken, run and published, and
//!    the parked ticket is not taken again.
//!
//! Like the tables of `run_tests` the test checks a run's work through the
//! guard with the wall clock and drives `tick` directly, never sleeping
//! (ruling 12-1, R-29), and reports every check that did not hold.
//!
//! `a_sandboxed_run_publishes` (Cycle 07, Linux only) is the same
//! dispatcher over a real [`SandboxHost`]: one ticket, whose run's three
//! stages and harness start in real sandboxes, the harness being the test
//! binary (`harness_child`) setting the ticket's status through the library,
//! and the run's commit published to the bare repository of the seam.
//!
//! The module is Unix-only: the exchange's folders are (R-28).

#![cfg(unix)]

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::fs;
use std::rc::Rc;

use git2::{Oid, Repository, RepositoryState};

use super::dispatcher_tests::agent_path;
use super::run_tests::{
    AGENT_TAKING_OPEN, MadeHandle, Opts, PERSON_BODY, RunWorld, Script, WORKER_BODY, WireHandle,
    branch_holds_the_run, branch_ref, comments_and_makes_a_ticket, comments_of, drive,
    edits_the_body, ended_as, events_of, nothing_owed, notice_reasons, reaches, refs_are,
    run_events, sets_the_status, then, ticket_file, told_runs,
};
use super::table_tests::{Checks, Rows};
use super::worker::HarnessEnd;
use super::{
    Action, ActionResult, Event, EventKind, FactoryIdentity, RunAction, RunEnded, RunOutcome,
    RunProgress, RunStep, TickResult, WORKFLOW_PATH,
};
use crate::canonical::ItemId;
use crate::results::ResultCode;

/// How many ticks a phase is given before the test is red for not getting
/// anywhere.
const TICKS: usize = 12;

/// A harness that does, for each ticket once, what `scripts` says, and
/// nothing for a ticket it has none for or has run before. The ticket is the
/// name of the worktree it is given.
fn per_ticket(mut scripts: BTreeMap<ItemId, Script>) -> Script {
    Box::new(move |invocation, service| {
        let ticket: ItemId = invocation
            .worktree
            .file_name()
            .and_then(|name| name.to_str())
            .expect("the worktree is named for its ticket")
            .parse()
            .expect("the worktree is named for its ticket");
        match scripts.remove(&ticket) {
            Some(mut script) => script(invocation, service),
            None => HarnessEnd::Exited(0),
        }
    })
}

/// A person who publishes a new body for `ticket`'s branch while the worker's
/// run goes: the ticket's file as the worker was given it, with another body.
fn a_person_edits_the_body(
    rw: &RunWorld,
    ticket: &ItemId,
    published: &Rc<Cell<Option<Oid>>>,
) -> Script {
    let (person, ticket, published) = (rw.person(), ticket.clone(), published.clone());
    Box::new(move |invocation, _| {
        let text = fs::read_to_string(invocation.worktree.join(ticket_file(&ticket)))
            .expect("the worker was given the ticket");
        let front = &text[..text.rfind("---\n").expect("front matter ends") + "---\n".len()];
        published.set(Some(person.pushes_file(
            &ticket,
            &ticket_file(&ticket),
            &format!("{front}{PERSON_BODY}"),
        )));
        HarnessEnd::Exited(0)
    })
}

/// Ticks `dispatcher` until `done`, or the ticks are used up.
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

/// The run of `ticket`, when it had exactly one.
fn the_run_of(rw: &RunWorld, ticket: &ItemId) -> Option<RunProgress> {
    let mut runs: Vec<RunProgress> = rw
        .runs()
        .into_iter()
        .filter(|run| run.ticket == *ticket)
        .collect();
    (runs.len() == 1).then(|| runs.remove(0))
}

/// Whether every run is over and `count` runs were made.
fn all_over(rw: &RunWorld, count: usize) -> bool {
    let runs = rw.runs();
    runs.len() == count && runs.iter().all(|run| run.step == super::RunStep::Ended)
}

/// The published branch's tip of `ticket`, and its file there.
fn published(rw: &RunWorld, ticket: &ItemId) -> (Option<Oid>, Option<String>) {
    (rw.bare_tip(&branch_ref(ticket)), rw.published_file(ticket))
}

/// What an operator does with Git in `ticket`'s worktree in the factory
/// clone: brings in the person's published work, merges the work kept at the
/// run's refs, and stops at the conflict. Returns the worker's tip.
fn leaves_a_merge(rw: &RunWorld, ticket: &ItemId, run: i64) -> Oid {
    let worktree = Repository::open(
        rw.world
            .clone_path("alpha")
            .join(".manyhands/worktrees")
            .join(ticket.to_string()),
    )
    .expect("the ticket has a worktree in the factory clone");
    let theirs = rw
        .bare_tip(&branch_ref(ticket))
        .expect("the person's work is published");
    let kept = rw
        .world
        .git("alpha")
        .refname_to_id(&format!(
            "refs/manyhands-factory/runs/{run}/{}",
            branch_ref(ticket)
        ))
        .expect("the run's work is kept");
    let annotated = worktree.find_annotated_commit(theirs).unwrap();
    if worktree
        .merge_analysis(&[&annotated])
        .unwrap()
        .0
        .is_fast_forward()
    {
        let commit = worktree.find_commit(theirs).unwrap();
        let mut force = git2::build::CheckoutBuilder::new();
        worktree
            .checkout_tree(commit.as_object(), Some(force.force()))
            .unwrap();
        worktree
            .head()
            .unwrap()
            .set_target(theirs, "operator: fast-forward")
            .unwrap();
    }
    let annotated = worktree.find_annotated_commit(kept).unwrap();
    worktree
        .merge(
            &[&annotated],
            None,
            Some(git2::build::CheckoutBuilder::new().allow_conflicts(true)),
        )
        .unwrap();
    kept
}

/// Reports what did not hold, which is at least the check just made.
fn red(checks: Checks) -> ! {
    let mut report = Rows::new();
    report.checked("implement_refuse_and_park", checks);
    report.finish();
    unreachable!("a check that did not hold makes the report fail")
}

/// Reports what did not hold in `review_approve_and_close`.
fn red_closing(checks: Checks) -> ! {
    let mut report = Rows::new();
    report.checked("review_approve_and_close", checks);
    report.finish();
    unreachable!("a check that did not hold makes the report fail")
}

/// The commit a worktree's merge is in the middle of, when it is.
fn merge_head(worktree: &Repository) -> Option<Oid> {
    let text = fs::read_to_string(worktree.path().join("MERGE_HEAD")).ok()?;
    Oid::from_str(text.trim()).ok()
}

#[test]
fn implement_refuse_and_park() {
    let rw = RunWorld::with_agent(&["Ada"], AGENT_TAKING_OPEN);
    let [one, two, three, four] = [0, 1, 2, 3].map(|index| rw.ticket(index));
    let mut checks = Checks::new();

    // The first ticket is as `ticket create` leaves it, on its own published
    // branch and not on the primary, which is where the guard passes a run
    // that makes a ticket of its own (decision 6). The others are published
    // on their own branches. None names a worker: the dispatcher writes the
    // record.
    rw.on_its_own_branch(&one);
    let base_two = rw.with_branch(&two, "build", None);
    rw.with_branch(&three, "build", None);

    let made = MadeHandle::default();
    let theirs = Rc::new(Cell::new(None));
    let wire = WireHandle::default();
    let scripts: BTreeMap<ItemId, Script> = BTreeMap::from([
        (
            one.clone(),
            then(
                comments_and_makes_a_ticket(&one, &made),
                sets_the_status(&one, "review_ready"),
            ),
        ),
        (two.clone(), sets_the_status(&two, "merge_approved")),
        (
            three.clone(),
            then(
                a_person_edits_the_body(&rw, &three, &theirs),
                edits_the_body(&three, WORKER_BODY),
            ),
        ),
    ]);

    // -- the first three runs ----------------------------------------------

    let mut ticks = Vec::new();
    drive(
        &rw,
        Opts::new().harness(per_ticket(scripts)).wire(&wire),
        |dispatcher| tick_until(dispatcher, &mut ticks, || all_over(&rw, 3)),
    );
    let events = events_of(&ticks);
    checks.that("three runs were made and all are over", all_over(&rw, 3));
    let (Some(first), Some(second), Some(third)) = (
        the_run_of(&rw, &one),
        the_run_of(&rw, &two),
        the_run_of(&rw, &three),
    ) else {
        checks.that("each of the three tickets had exactly one run", false);
        red(checks);
    };
    let (r1, r2, r3) = (first.run, second.run, third.run);
    checks.that(
        "the runs were made in the order of the tickets' IDs",
        r1 < r2 && r2 < r3,
    );

    // Ticket one: published, and let go.
    ended_as(
        &mut checks,
        &rw,
        r1,
        RunEnded::Exited(0),
        RunOutcome::Published,
    );
    checks.equal(
        "ticket one: run_started, published, let_go and run_ended, in that order",
        run_events(&events, r1, &one),
        vec!["run_started", "published", "let_go", "run_ended"],
    );
    let new = made.borrow().tickets.first().cloned();
    match (first.pass.as_ref(), new) {
        (Some(pass), Some(new)) => {
            checks.equal(
                "ticket one: the pass names the new ticket",
                pass.new_tickets.clone(),
                vec![new.clone()],
            );
            branch_holds_the_run(&mut checks, &rw, &one, pass);
            branch_holds_the_run(&mut checks, &rw, &new, pass);
            checks.equal(
                "ticket one: its comment and the new ticket's are recorded as the factory's",
                rw.recorded_comments(),
                comments_of(&made, r1),
            );
            checks.that(
                "ticket one: the new ticket is published, held by nobody",
                rw.bare_tip(&branch_ref(&new)).is_some() && rw.holder(&new).is_none(),
            );
        }
        _ => checks.that(
            "ticket one: a pass is stored and the worker made a ticket",
            false,
        ),
    }
    checks.equal(
        "ticket one: published at the status the run left, with the record gone",
        published(&rw, &one).1.map(|text| {
            (
                text.contains("status: review_ready"),
                text.contains("worker:"),
            )
        }),
        Some((true, false)),
    );
    checks.equal("ticket one: its hold is released", rw.holder(&one), None);
    nothing_owed(&mut checks, &rw, r1);
    refs_are(&mut checks, &rw, r1, false);

    // Ticket two: flagged, with nothing of the run published.
    ended_as(
        &mut checks,
        &rw,
        r2,
        RunEnded::Exited(0),
        RunOutcome::Refused,
    );
    checks.equal(
        "ticket two: flagged, let go and ended, in that order, and nothing is published",
        run_events(&events, r2, &two),
        vec!["run_started", "flagged", "let_go", "run_ended"],
    );
    checks.equal(
        "ticket two: flagged by this run for the status the agent may not set",
        rw.flagged(&two)
            .map(|flag| (flag["run"].clone(), flag["reason"].clone())),
        Some((
            serde_json::json!(r2),
            serde_json::json!("status_not_allowed"),
        )),
    );
    checks.that(
        "ticket two: the published branch holds neither the status nor a record, and does not reach the run's work",
        published(&rw, &two).1.is_some_and(|text| {
            text.contains("status: open") && !text.contains("worker:")
        }) && rw
            .world
            .git("alpha")
            .refname_to_id(&format!(
                "refs/manyhands-factory/runs/{r2}/{}",
                branch_ref(&two)
            ))
            .is_ok_and(|kept| {
                rw.bare_tip(&branch_ref(&two)).is_some_and(|tip| {
                    tip != kept && !rw.world.git("alpha").graph_descendant_of(tip, kept).unwrap()
                })
            }),
    );
    checks.that(
        "ticket two: nothing of the run was published beyond the record's write and its removal",
        rw.bare_tip(&branch_ref(&two)).is_some_and(|tip| {
            let bare = rw.bare_repository();
            let mut walk = bare.revwalk().unwrap();
            walk.push(tip).unwrap();
            walk.hide(base_two).unwrap();
            walk.hide(rw.bare_tip("refs/heads/main").unwrap()).unwrap();
            walk.all(|oid| {
                bare.find_commit(oid.unwrap()).unwrap().author().name()
                    == Some(super::DISPATCHER_NAME)
            })
        }),
    );
    checks.equal("ticket two: its hold is released", rw.holder(&two), None);
    refs_are(&mut checks, &rw, r2, true);
    nothing_owed(&mut checks, &rw, r2);

    // Ticket three: parked, with its record and its work kept.
    ended_as(
        &mut checks,
        &rw,
        r3,
        RunEnded::Exited(0),
        RunOutcome::Parked,
    );
    checks.equal(
        "ticket three: run_started, parked and run_ended, in that order",
        run_events(&events, r3, &three),
        vec!["run_started", "parked", "run_ended"],
    );
    checks.equal(
        "ticket three: parked by this run, for a conflict in its file",
        rw.parked(&three).map(|park| {
            (
                park["run"].clone(),
                park["reason"].clone(),
                park["path"].clone(),
            )
        }),
        Some((
            serde_json::json!(r3),
            serde_json::json!("conflict"),
            serde_json::json!(ticket_file(&three)),
        )),
    );
    checks.equal(
        "ticket three: its hold is released",
        rw.holder(&three),
        None,
    );
    checks.equal(
        "ticket three: nothing of the run is published: its branch is the person's",
        rw.bare_tip(&branch_ref(&three)),
        theirs.get(),
    );
    checks.that(
        "ticket three: the published file still names the worker, so the record is kept",
        published(&rw, &three)
            .1
            .is_some_and(|text| text.contains("worker: Ada <noreply@manyhands.invalid>")),
    );
    refs_are(&mut checks, &rw, r3, true);
    checks.equal(
        "ticket three: the run's pass stays in the store",
        rw.run(r3).pass.is_some(),
        true,
    );
    checks.that(
        "ticket three: the operator was told once, under park:",
        told_runs(&rw).contains(&(format!("park:alpha:{three}:{r3}"), "conflict".to_owned())),
    );

    // -- the operator's merge, and the fourth ticket -----------------------

    let kept = leaves_a_merge(&rw, &three, r3);
    let worktree_path = rw
        .world
        .clone_path("alpha")
        .join(".manyhands/worktrees")
        .join(three.to_string());
    let worktree = Repository::open(&worktree_path).unwrap();
    checks.equal(
        "an unfinished Git merge is left in ticket three's worktree in the factory clone",
        (
            worktree.state(),
            merge_head(&worktree),
            worktree.index().unwrap().has_conflicts(),
        ),
        (RepositoryState::Merge, Some(kept), true),
    );
    let before = (
        rw.local_tip(&branch_ref(&three)),
        rw.bare_tip(&branch_ref(&three)),
        fs::read_to_string(worktree_path.join(ticket_file(&three))).unwrap(),
    );

    // The fourth ticket is published by a person, on its own branch, and the
    // dispatcher's own poll brings it in. Phase 2 runs a fresh `Dispatcher`
    // over the same store and clone because its first tick polls every
    // repository, which a dispatcher that kept running would not do before
    // its interval is up.
    rw.person().pushes_ticket(&four, "build", "Body.\n", false);
    let wire = WireHandle::default();
    let scripts: BTreeMap<ItemId, Script> = BTreeMap::from([(
        four.clone(),
        then(
            comments_and_makes_a_ticket(&four, &made),
            sets_the_status(&four, "review_ready"),
        ),
    )]);
    let mut later = Vec::new();
    drive(
        &rw,
        Opts::new().harness(per_ticket(scripts)).wire(&wire),
        |dispatcher| tick_until(dispatcher, &mut later, || all_over(&rw, 4)),
    );
    // One more tick, so that a parked ticket that would be taken again is.
    drive(&rw, Opts::new().wire(&wire), |dispatcher| {
        later.push(dispatcher.tick());
    });
    let events = events_of(&later);
    checks.that(
        "a fourth run was made and all runs are over",
        all_over(&rw, 4),
    );
    let Some(fourth) = the_run_of(&rw, &four) else {
        checks.that("ticket four had exactly one run", false);
        red(checks);
    };
    let r4 = fourth.run;
    ended_as(
        &mut checks,
        &rw,
        r4,
        RunEnded::Exited(0),
        RunOutcome::Published,
    );
    checks.equal(
        "ticket four: run_started, published, let_go and run_ended, in that order",
        run_events(&events, r4, &four),
        vec!["run_started", "published", "let_go", "run_ended"],
    );
    checks.equal(
        "ticket four: published at the status the run left, with the record gone",
        published(&rw, &four).1.map(|text| {
            (
                text.contains("status: review_ready"),
                text.contains("worker:"),
            )
        }),
        Some((true, false)),
    );
    checks.equal("ticket four: its hold is released", rw.holder(&four), None);
    nothing_owed(&mut checks, &rw, r4);
    refs_are(&mut checks, &rw, r4, false);
    checks.equal(
        "ticket three was not taken again: it has the one run",
        rw.runs().iter().filter(|run| run.ticket == three).count(),
        1,
    );
    checks.that(
        "no event after the merge was left starts a run on ticket three",
        !events.iter().any(|event: &Event| {
            matches!(&event.kind, super::EventKind::RunStarted { ticket, .. } if *ticket == three)
        }),
    );
    checks.that(
        "no synchronization was sent for ticket three",
        wire.syncs().iter().all(|(ticket, _)| *ticket != three),
    );
    let worktree = Repository::open(&worktree_path).unwrap();
    checks.equal(
        "ticket three's worktree, its branches and its file are as the operator left them",
        (
            worktree.state(),
            merge_head(&worktree),
            (
                rw.local_tip(&branch_ref(&three)),
                rw.bare_tip(&branch_ref(&three)),
                fs::read_to_string(worktree_path.join(ticket_file(&three))).unwrap(),
            ),
        ),
        (RepositoryState::Merge, Some(kept), before),
    );
    checks.equal(
        "ticket three is still parked, by its run",
        rw.parked(&three).map(|park| park["run"].clone()),
        Some(serde_json::json!(r3)),
    );
    checks.equal(
        "the operator was told of the flag and the park, once each, and of nothing else",
        {
            let mut told = told_runs(&rw);
            told.sort();
            told
        },
        vec![
            (
                format!("flag:alpha:{two}:{r2}"),
                "status_not_allowed".to_owned(),
            ),
            (format!("park:alpha:{three}:{r3}"), "conflict".to_owned()),
        ],
    );

    let mut report = Rows::new();
    report.checked("implement_refuse_and_park", checks);
    report.finish();
}

// -- review_approve_and_close (Cycle 06c, acceptance A-14) -------------------
//
// One factory over `alpha` with three agents, each with its own worker: the
// implementer Ada (takes `open`, may set `review_ready`), the reviewer Bea
// (takes `review_ready`, may set `review_passed`) and the closer Cy (takes
// `merge_approved`, may set `merge_ready`). The queue `build` has an owner,
// and the workflow attaches `notify` to `review_passed` and `close` to
// `merge_ready`. Three tickets go the same way through review, each told to
// the queue's owner at `review_passed`; a person then approves each by
// `merge_approved`; and then the closer's runs part them:
//
// 1. the first is closed: the bare remote's primary holds its closure, made
//    by the dispatcher's identity, with no worker on it;
// 2. a person adds a file of their own to the second after approving it: the
//    approval is void and the ticket is handed back as `content_changed`,
//    with no close sent;
// 3. a peer pushes the third's published branch just as its close is sent:
//    the close refuses before its checkpoint and the ticket is handed back as
//    `close_refused`, with nothing merged into the primary.
//
// The dispatcher writes no status: the handed-back tickets stay at the
// `merge_ready` the closer left. Like `implement_refuse_and_park` it drives
// `tick` over the publication seam with the wall clock, never sleeping (R-29).

/// How many ticks a phase of `review_approve_and_close` is given.
const MANY_TICKS: usize = 40;

/// The owner of queue `build` in the workflow of the test.
const QUINN: &str = "Quinn Queue <quinn@example.com>";

/// The reviewer: takes what the implementer leaves, and sets `review_passed`.
const REVIEWER: &str = "---\nharness: claude\nmay_set: [review_passed]\ntake:\n  - queue: [build]\n    status: [review_ready]\n---\nWork on {ticket}.\n";

/// The closer: takes what a person approved, and sets `merge_ready`.
const CLOSER: &str = "---\nharness: claude\nmay_set: [merge_ready]\ntake:\n  - queue: [build]\n    status: [merge_approved]\n---\nWork on {ticket}.\n";

/// The workflow: `notify` at `review_passed`, `close` at `merge_ready`, and a
/// queue with an owner.
fn closing_workflow() -> String {
    "statuses = [\"open\", \"review_ready\", \"review_passed\", \"merge_ready\", \
     \"merge_approved\"]\napproval = \"merge_approved\"\n\
     serves = [\"ssh://git@example.invalid/alpha.git\"]\n\n\
     [[queue]]\nname = \"build\"\nowner = \"Quinn Queue <quinn@example.com>\"\n\n\
     [actions]\nreview_passed = \"notify\"\nmerge_ready = \"close\"\n"
        .to_owned()
}

/// A world with the three agents and the workflow, published and approved.
/// The agents' files first take `open`, as the fixture's check of the world
/// wants, and are replaced.
fn closing_world() -> RunWorld {
    let rw = RunWorld::with_agents(&[
        ("implementer", &["Ada"], AGENT_TAKING_OPEN),
        ("reviewer", &["Bea"], AGENT_TAKING_OPEN),
        ("closer", &["Cy"], AGENT_TAKING_OPEN),
    ]);
    let person = rw.person();
    for (name, text) in [("reviewer", REVIEWER), ("closer", CLOSER)] {
        person.moves_primary(&agent_path(name), text);
        rw.world
            .approve("alpha", &agent_path(name), text.as_bytes());
    }
    let workflow = closing_workflow();
    person.moves_primary(WORKFLOW_PATH, &workflow);
    rw.world
        .approve("alpha", WORKFLOW_PATH, workflow.as_bytes());
    assert_eq!(rw.poll_code(), ResultCode::Ok, "the fixture's poll");
    rw
}

/// A harness that does, for each worker, what its script says.
fn per_worker(mut scripts: Vec<(FactoryIdentity, Script)>) -> Script {
    Box::new(move |invocation, service| {
        match scripts
            .iter_mut()
            .find(|(worker, _)| *worker == invocation.identity)
        {
            Some((_, script)) => script(invocation, service),
            None => HarnessEnd::Exited(0),
        }
    })
}

/// A worker that sets each of `tickets` to `status`, once each.
fn sets_each(tickets: &[&ItemId], status: &'static str) -> Script {
    per_ticket(
        tickets
            .iter()
            .map(|ticket| ((*ticket).clone(), sets_the_status(ticket, status)))
            .collect(),
    )
}

/// Ticks `dispatcher` until `done`, or `MANY_TICKS` are used up.
fn tick_for_long(
    dispatcher: &mut super::Dispatcher<'_>,
    ticks: &mut Vec<TickResult>,
    done: impl Fn() -> bool,
) {
    for _ in 0..MANY_TICKS {
        ticks.push(dispatcher.tick());
        if done() {
            return;
        }
    }
}

/// The run of `agent` on `ticket`, when it had exactly one.
fn run_of_agent(rw: &RunWorld, ticket: &ItemId, agent: &str) -> Option<RunProgress> {
    let mut runs: Vec<RunProgress> = rw
        .runs()
        .into_iter()
        .filter(|run| run.ticket == *ticket && run.agent == agent)
        .collect();
    (runs.len() == 1).then(|| runs.remove(0))
}

/// The text of `ticket`'s file at `reference` of the bare remote.
fn text_on(rw: &RunWorld, reference: &str, ticket: &ItemId) -> Option<String> {
    let bare = rw.bare_repository();
    let tip = bare.refname_to_id(reference).ok()?;
    let tree = bare.find_commit(tip).ok()?.tree().ok()?;
    let entry = tree
        .get_path(std::path::Path::new(&ticket_file(ticket)))
        .ok()?;
    Some(String::from_utf8_lossy(bare.find_blob(entry.id()).ok()?.content()).into_owned())
}

/// The `(recipient, ticket)` of each notice told for `reason`, in order.
fn told_for(rw: &RunWorld, reason: &str) -> Vec<(String, String)> {
    rw.world
        .notices()
        .iter()
        .filter(|notice| notice["reason"] == reason)
        .map(|notice| {
            let text = |key: &str| notice[key].as_str().unwrap_or_default().to_owned();
            (text("recipient"), text("ticket"))
        })
        .collect()
}

/// The subjects of the notice events of `events` that start with `prefix`.
fn notice_subjects_of(events: &[Event], prefix: &str) -> Vec<String> {
    events
        .iter()
        .filter_map(|event| match &event.kind {
            EventKind::Notice { subject, .. } if subject.starts_with(prefix) => {
                Some(subject.clone())
            }
            _ => None,
        })
        .collect()
}

/// What `events` print of how closes came out: `closed` and
/// `handed_back:<reason>`, in order.
fn closing(events: &[Event]) -> Vec<String> {
    events
        .iter()
        .filter_map(|event| {
            let json: serde_json::Value = serde_json::from_str(&event.to_json()).ok()?;
            match json["event"].as_str()? {
                "closed" => Some("closed".to_owned()),
                "handed_back" => Some(format!("handed_back:{}", json["reason"].as_str()?)),
                _ => None,
            }
        })
        .collect()
}

/// A run's close action: its result and reason, once it has a result.
fn close_result(run: &RunProgress) -> Option<(ActionResult, Option<String>)> {
    match &run.action {
        Some(RunAction::Act {
            action: Action::Close,
            result: Some(result),
            reason,
            ..
        }) => Some((*result, reason.clone())),
        _ => None,
    }
}

/// How many of `events` are `let_go` of `ticket`.
fn let_go_count(events: &[Event], ticket: &ItemId) -> usize {
    events
        .iter()
        .filter(|event| matches!(&event.kind, EventKind::LetGo { ticket: id, .. } if id == ticket))
        .count()
}

/// The run's events without `let_go` (the ticket's, which more than one run
/// of it has).
fn run_story(events: &[Event], run: &RunProgress) -> Vec<&'static str> {
    run_events(events, run.run, &run.ticket)
        .into_iter()
        .filter(|word| *word != "let_go")
        .collect()
}

#[test]
fn review_approve_and_close() {
    let rw = closing_world();
    let [one, two, three] = [0, 1, 2].map(|index| rw.ticket(index));
    let mut checks = Checks::new();

    // Three tickets, published on their own branches in queue `build`, at
    // `open`, naming no worker.
    for ticket in [&one, &two, &three] {
        rw.with_branch(ticket, "build", None);
    }

    // -- review: the implementer's runs, then the reviewer's -----------------

    let wire = WireHandle::default();
    let script = per_worker(vec![
        (
            FactoryIdentity::worker("Ada"),
            sets_each(&[&one, &two, &three], "review_ready"),
        ),
        (
            FactoryIdentity::worker("Bea"),
            sets_each(&[&one, &two, &three], "review_passed"),
        ),
    ]);
    let mut ticks = Vec::new();
    drive(&rw, Opts::new().harness(script).wire(&wire), |dispatcher| {
        tick_for_long(dispatcher, &mut ticks, || all_over(&rw, 6));
    });
    let events = events_of(&ticks);
    checks.that(
        "six runs were made, two of each ticket, and all are over",
        all_over(&rw, 6),
    );
    for ticket in [&one, &two, &three] {
        let (Some(implemented), Some(reviewed)) = (
            run_of_agent(&rw, ticket, "implementer"),
            run_of_agent(&rw, ticket, "reviewer"),
        ) else {
            checks.that(
                &format!("{ticket}: exactly one run of the implementer and one of the reviewer"),
                false,
            );
            red_closing(checks);
        };
        checks.that(
            "the implementer's run is before the reviewer's",
            implemented.run < reviewed.run,
        );
        checks.equal(
            "the implementer's run published and has no action",
            (
                implemented.step,
                implemented.outcome,
                implemented.action.clone(),
                run_story(&events, &implemented),
            ),
            (
                RunStep::Ended,
                Some(RunOutcome::Published),
                None,
                vec!["run_started", "published", "run_ended"],
            ),
        );
        checks.equal(
            "the reviewer's run published and notified",
            (
                reviewed.step,
                reviewed.outcome,
                reviewed.action.clone(),
                run_story(&events, &reviewed),
            ),
            (
                RunStep::Ended,
                Some(RunOutcome::Published),
                Some(RunAction::Act {
                    action: Action::Notify,
                    result: Some(ActionResult::Notified),
                    reason: None,
                    cleanup: None,
                }),
                vec!["run_started", "published", "run_ended"],
            ),
        );
        checks.equal(
            "the ticket was let go of after each of its two runs",
            let_go_count(&events, ticket),
            2,
        );
        checks.that(
            "published at review_passed, naming no worker",
            rw.published_file(ticket).is_some_and(|text| {
                text.contains("status: review_passed") && !text.contains("worker:")
            }),
        );
        checks.equal("its hold is released", rw.holder(ticket), None);
        nothing_owed(&mut checks, &rw, implemented.run);
        nothing_owed(&mut checks, &rw, reviewed.run);
    }
    checks.equal(
        "the queue's owner is told once per ticket, with `notify`, and nobody is told anything else",
        (
            told_for(&rw, "notify"),
            notice_reasons(&rw),
            notice_subjects_of(&events, "notify:").len(),
        ),
        (
            [&one, &two, &three]
                .map(|ticket| (QUINN.to_owned(), ticket.to_string()))
                .to_vec(),
            vec!["notify".to_owned(); 3],
            3,
        ),
    );
    checks.that(
        "no ticket is closed yet: the primary holds no closure",
        [&one, &two, &three].iter().all(|ticket| {
            !text_on(&rw, "refs/heads/main", ticket).is_some_and(|text| text.contains("closed_at:"))
        }),
    );

    // -- approval: a person approves all three; the second then changes ------

    let person = rw.person();
    for ticket in [&one, &two, &three] {
        let text = rw.published_file(ticket).unwrap_or_default().replacen(
            "status: review_passed",
            "status: merge_approved",
            1,
        );
        person.pushes_file(ticket, &ticket_file(ticket), &text);
    }
    person.pushes_file(&two, "notes.txt", "A person's notes, after the approval.\n");
    rw.poll();

    // -- close: the closer's runs --------------------------------------------

    // The third ticket's close is the second one sent (the second ticket is
    // handed back before its close): a peer pushes its published branch just
    // before the request is sent, and the primary is read as it then is.
    let wire = WireHandle::default();
    let peer = Rc::new(Cell::new(None));
    let primary_then = Rc::new(Cell::new(None));
    let sent_to = Rc::new(RefCell::new(Vec::new()));
    {
        let (person, three, wire, bare) = (
            rw.person(),
            three.clone(),
            wire.clone(),
            rw.bare_repository(),
        );
        let (peer, primary_then, sent_to) = (peer.clone(), primary_then.clone(), sent_to.clone());
        let handle = wire.clone();
        handle.before_close(2, move || {
            let closes = wire.closes();
            let Some((ticket, _, _)) = closes.last() else {
                return;
            };
            sent_to.borrow_mut().push(ticket.clone());
            if *ticket == three {
                peer.set(Some(person.pushes_file(
                    &three,
                    "peer.txt",
                    "A peer's file.\n",
                )));
                primary_then.set(bare.refname_to_id("refs/heads/main").ok());
            }
        });
    }
    let script = per_worker(vec![(
        FactoryIdentity::worker("Cy"),
        sets_each(&[&one, &two, &three], "merge_ready"),
    )]);
    let mut later = Vec::new();
    drive(&rw, Opts::new().harness(script).wire(&wire), |dispatcher| {
        tick_for_long(dispatcher, &mut later, || all_over(&rw, 9));
    });
    let events = events_of(&later);
    checks.that(
        "nine runs were made, one of the closer on each ticket, and all are over",
        all_over(&rw, 9),
    );
    let (Some(closed_run), Some(void_run), Some(refused_run)) = (
        run_of_agent(&rw, &one, "closer"),
        run_of_agent(&rw, &two, "closer"),
        run_of_agent(&rw, &three, "closer"),
    ) else {
        checks.that("each ticket had exactly one run of the closer", false);
        red_closing(checks);
    };
    for run in [&closed_run, &void_run, &refused_run] {
        checks.equal(
            "the closer's run is over, published, with nothing owed",
            (
                run.step,
                run.outcome,
                run.owed
                    .iter()
                    .filter(|owed| owed.paid_at.is_none())
                    .count(),
                run_story(&events, run),
            ),
            (
                RunStep::Ended,
                Some(RunOutcome::Published),
                0,
                vec!["run_started", "published", "run_ended"],
            ),
        );
        checks.equal("its hold is released", rw.holder(&run.ticket), None);
    }

    // The first ticket: closed by the dispatcher, with no worker on it.
    checks.equal(
        "ticket one's close action's result is closed",
        close_result(&closed_run),
        Some((ActionResult::Closed, None)),
    );
    let main = text_on(&rw, "refs/heads/main", &one).unwrap_or_default();
    checks.that(
        "the bare remote's primary holds ticket one's closure",
        main.contains("closed_at:"),
    );
    checks.that(
        "made by the dispatcher's identity",
        main.lines()
            .any(|line| line.starts_with("closed_by:") && line.contains(super::DISPATCHER_NAME)),
    );
    checks.that(
        "with no worker on the ticket",
        !main.lines().any(|line| line.starts_with("worker")),
    );
    checks.equal(
        "ticket one's published branch is removed from the bare remote",
        rw.bare_tip(&branch_ref(&one)),
        None,
    );

    // The second ticket: the approval is void, and no close is sent for it.
    checks.equal(
        "ticket two is handed back, content_changed",
        close_result(&void_run),
        Some((ActionResult::HandedBack, Some("content_changed".to_owned()))),
    );
    // The third: the close refused before its checkpoint.
    checks.equal(
        "ticket three is handed back, close_refused",
        close_result(&refused_run),
        Some((ActionResult::HandedBack, Some("close_refused".to_owned()))),
    );
    checks.equal(
        "closes were sent for tickets one and three only, in that order",
        wire.closes()
            .into_iter()
            .map(|(ticket, _, _)| ticket)
            .collect::<Vec<_>>(),
        vec![one.clone(), three.clone()],
    );
    checks.equal(
        "the hook ran before the second close, which was sent for ticket three",
        sent_to.borrow().clone(),
        vec![three.clone()],
    );
    checks.that("the peer pushed (fixture)", peer.get().is_some());
    checks.that(
        "nothing was merged for ticket three: the primary is as it was when the peer pushed",
        primary_then.get().is_some() && rw.bare_tip("refs/heads/main") == primary_then.get(),
    );
    for (ticket, name) in [(&two, "two"), (&three, "three")] {
        let branch = text_on(&rw, &branch_ref(ticket), ticket).unwrap_or_default();
        checks.that(
            &format!("ticket {name}: the primary holds no closure of it"),
            !text_on(&rw, "refs/heads/main", ticket)
                .is_some_and(|text| text.contains("closed_at:")),
        );
        checks.that(
            &format!("ticket {name}: its published branch names no worker"),
            !branch.lines().any(|line| line.starts_with("worker")),
        );
        checks.that(
            &format!("ticket {name}: its status is still merge_ready, as the closer left it"),
            branch.contains("status: merge_ready") && !branch.contains("closed_at:"),
        );
    }
    checks.that(
        "ticket three's published branch holds the peer's commit",
        match (peer.get(), rw.bare_tip(&branch_ref(&three))) {
            (Some(peer), Some(tip)) => reaches(&rw.bare_repository(), tip, peer),
            _ => false,
        },
    );

    // What was printed and told.
    checks.equal(
        "`closed` and the two hand-backs are printed, in the tickets' order",
        closing(&events),
        vec![
            "closed".to_owned(),
            "handed_back:content_changed".to_owned(),
            "handed_back:close_refused".to_owned(),
        ],
    );
    checks.equal(
        "one handback: notice each, under the run's subject",
        notice_subjects_of(&events, "handback:"),
        vec![
            format!("handback:alpha:{two}:{}", void_run.run),
            format!("handback:alpha:{three}:{}", refused_run.run),
        ],
    );
    checks.equal(
        "the queue's owner is told of each hand-back, with its reason",
        (
            told_for(&rw, "content_changed"),
            told_for(&rw, "close_refused"),
        ),
        (
            vec![(QUINN.to_owned(), two.to_string())],
            vec![(QUINN.to_owned(), three.to_string())],
        ),
    );
    let mut reasons = notice_reasons(&rw);
    reasons.sort();
    checks.equal(
        "nothing else was told: three notifies and the two hand-backs",
        reasons,
        vec![
            "close_refused".to_owned(),
            "content_changed".to_owned(),
            "notify".to_owned(),
            "notify".to_owned(),
            "notify".to_owned(),
        ],
    );

    let mut report = Rows::new();
    report.checked("review_approve_and_close", checks);
    report.finish();
}

// -- a sandboxed run (Cycle 07) ---------------------------------------------

#[cfg(target_os = "linux")]
mod sandboxed {
    use std::collections::BTreeMap;
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use super::*;
    use crate::factory::{
        FactoryIdentity, HarnessSpec, NixSetting, SandboxHost, SandboxSettings,
        run_tests::sets_the_status, sandbox::PROGRAM_IN_SANDBOX, sandbox_support::sandbox_or_skip,
        worker::HarnessInvocation,
    };
    use crate::repository::{RepositoryService, SystemClock};

    /// A variable of the worker program's `extra` list that makes
    /// [`harness_child`] act; without it the test returns at once, as it does
    /// in an ordinary run of the suite.
    const HARNESS_CHILD: &str = "MANYHANDS_TEST_END_TO_END_HARNESS";
    /// The harness every agent of the run names.
    const HARNESS: &str = "scripted";
    /// How long the run is given: a run that never ends fails the test
    /// instead of hanging it. The bound must allow for the parallel fast tier's load, where the run took more than 60 s; the green path returns as soon as the run is published.
    const SANDBOX_RUN: Duration = Duration::from_secs(300);

    /// The harness's side of the run, in the test binary mounted as the worker
    /// program (R-11): works in the ticket's worktree (the sandbox's working
    /// directory) as the worker would, setting the ticket to `review_ready`
    /// through the library in the worker's own data directory. Exits 0, or
    /// with the test harness's 101 when a call fails.
    #[test]
    fn harness_child() {
        if std::env::var_os(HARNESS_CHILD).is_none() {
            return;
        }
        let worktree = std::env::current_dir().expect("the harness starts in the worktree");
        let ticket: ItemId = worktree
            .file_name()
            .and_then(|name| name.to_str())
            .expect("the worktree is named for its ticket")
            .parse()
            .expect("the worktree is named for its ticket");
        let root = worktree
            .ancestors()
            .nth(3)
            .expect("the worktree is in .manyhands/worktrees of the clone")
            .to_owned();
        let data =
            PathBuf::from(std::env::var_os("MANYHANDS_DATA_DIR").expect("the data directory"));
        let invocation = HarnessInvocation {
            root,
            worktree,
            data: data.clone(),
            prompt: String::new(),
            identity: FactoryIdentity::worker("Ada"),
        };
        let service = RepositoryService::open_at(&data)
            .expect("the worker's data directory opens")
            .with_agent_socket_for_testing(None);
        let end = sets_the_status(&ticket, "review_ready")(&invocation, &service);
        std::process::exit(match end {
            HarnessEnd::Exited(status) => status,
            HarnessEnd::Failed => 1,
        });
    }

    /// The host's settings over the world's factory directory: the kit's tools
    /// and worker program (the test binary), and a harness that is the same
    /// binary again, running [`harness_child`].
    fn settings(
        rw: &RunWorld,
        kit: &crate::factory::sandbox_support::SandboxKit,
    ) -> SandboxSettings {
        let own = fs::metadata("/proc/self").expect("/proc/self");
        let mut program = kit.program.clone();
        program.extra.push((HARNESS_CHILD.into(), "1".into()));
        SandboxSettings {
            directory: rw.world.directory.clone(),
            tools: kit.tools.clone(),
            program,
            harnesses: BTreeMap::from([(
                HARNESS.to_owned(),
                HarnessSpec {
                    name: HARNESS.to_owned(),
                    command: [
                        PROGRAM_IN_SANDBOX,
                        "--exact",
                        "factory::end_to_end_tests::sandboxed::harness_child",
                        "--nocapture",
                        "{prompt}",
                    ]
                    .map(str::to_owned)
                    .to_vec(),
                    model_args: Vec::new(),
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
                },
            )]),
            operator_home: PathBuf::new(),
            home_sources: BTreeMap::new(),
            read_only: Vec::new(),
            nix: NixSetting::Off,
            uid: own.uid(),
            gid: own.gid(),
            passed: std::env::vars_os().collect(),
            clock: Arc::new(SystemClock),
            sleep: Box::new(std::thread::sleep),
            pack_deadline: Duration::from_secs(600),
        }
    }

    /// One ticket, run by the dispatcher through a real `SandboxHost`: `prepare`
    /// builds the worker's clone from the exchange, the harness (the test
    /// binary, behind pasta) changes the ticket's status, `pack` returns the
    /// commit, and the dispatcher guards it, merges it and publishes it, with
    /// the worker's record gone. The run's log is the host's.
    #[test]
    fn a_sandboxed_run_publishes() {
        let Some(kit) =
            sandbox_or_skip("factory::end_to_end_tests::sandboxed::a_sandboxed_run_publishes")
        else {
            return;
        };
        let rw = RunWorld::with_agent(
            &["Ada"],
            &AGENT_TAKING_OPEN.replace("harness: claude", &format!("harness: {HARNESS}")),
        );
        let ticket = rw.ticket(0);
        // As `ticket create` leaves it: on its own published branch.
        rw.on_its_own_branch(&ticket);
        let host = SandboxHost::new(settings(&rw, &kit));

        let mut ticks = Vec::new();
        drive(&rw, Opts::new().own_host(host), |dispatcher| {
            let deadline = Instant::now() + SANDBOX_RUN;
            while Instant::now() < deadline {
                ticks.push(dispatcher.tick());
                if all_over(&rw, 1) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        });
        let events = events_of(&ticks);

        let mut checks = Checks::new();
        checks.that("one run was made and it is over", all_over(&rw, 1));
        let Some(run) = the_run_of(&rw, &ticket) else {
            checks.that("the ticket had exactly one run", false);
            let mut report = Rows::new();
            report.checked("a_sandboxed_run_publishes", checks);
            report.finish();
            return;
        };
        ended_as(
            &mut checks,
            &rw,
            run.run,
            RunEnded::Exited(0),
            RunOutcome::Published,
        );
        checks.equal(
            "run_started, published, let_go and run_ended, in that order",
            run_events(&events, run.run, &ticket),
            vec!["run_started", "published", "let_go", "run_ended"],
        );
        checks.equal(
            "published at the status the sandboxed harness left, with the record gone",
            published(&rw, &ticket).1.map(|text| {
                (
                    text.contains("status: review_ready"),
                    text.contains("worker:"),
                )
            }),
            Some((true, false)),
        );
        checks.equal("the hold is released", rw.holder(&ticket), None);
        nothing_owed(&mut checks, &rw, run.run);
        refs_are(&mut checks, &rw, run.run, false);
        let log = rw
            .world
            .directory
            .join("logs")
            .join(format!("run-{}.log", run.run));
        checks.equal(
            "the host opened the run's log with mode 0600",
            fs::metadata(&log)
                .map(|log| log.permissions().mode() & 0o777)
                .ok(),
            Some(0o600),
        );
        let mut report = Rows::new();
        report.checked("a_sandboxed_run_publishes", checks);
        report.finish();
    }
}
