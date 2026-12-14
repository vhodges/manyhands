//! After a pass (K-11, K-12, K-14, design Part G's rows `passed`, `integrated`,
//! `parked` and `published`): adopting the new tickets, bringing the run's work
//! in, publishing every branch of the pass (the new tickets first, in ID order,
//! then the ticket's own, ruling 10-2), deleting the run's refs and printing
//! `published`.
//!
//! Nothing here depends on GPUI.

use git2::Repository;

use super::super::dispatcher::EventKind;
use super::super::{RunAction, RunOutcome, RunProgress, RunStep, StepChange, delete_run_refs};
use super::{
    Brought, Published, Repo, Report, RunEnv,
    act::{acting, published_status},
    after::reload,
    bring_in, forgets_the_waits, letting_go, park, poll_run, publish, store_failed, waits_on,
};
use crate::canonical::ItemId;
use crate::repository::repository_error_code;

/// The new tickets of the run's pass, in ID order (ruling 10-2).
fn new_tickets(run: &RunProgress) -> Vec<ItemId> {
    let mut tickets = run
        .pass
        .as_ref()
        .map(|pass| pass.new_tickets.clone())
        .unwrap_or_default();
    tickets.sort();
    tickets
}

/// Whether the pass names the run's own ticket's branch (its tip is a new
/// commit).
fn names_the_ticket(run: &RunProgress) -> bool {
    run.pass
        .as_ref()
        .is_some_and(|pass| pass.refs.contains_key(&Repo::branch(&run.ticket)))
}

/// The run deletes its refs: the work is published, or there was none to
/// publish (ruling 9-13). Whether it went; a failure waits.
fn delete_refs(run: &RunProgress, repo: &Repo, report: &mut Report) -> bool {
    let deleted = Repository::open(&repo.root)
        .ok()
        .is_some_and(|git| delete_run_refs(&git, run.run).is_ok());
    if !deleted {
        waits_on(report, repo, &run.ticket, "run_refs_unavailable");
    }
    deleted
}

/// The `passed` row. A pass that names no new commit has nothing to publish:
/// its refs are deleted and it goes to letting go with outcome `no_change`.
/// Otherwise each new ticket is adopted, the repository is polled and
/// recorded, and the work is brought in: into the ticket's branch, when the
/// pass names it, the worker's tip, the published ticket branch and the
/// published primary (a conflict parks), and into each new ticket's the
/// published primary. Then the run is `integrated`.
pub(super) fn passed(env: &mut RunEnv<'_>, run: &RunProgress, repo: &Repo, report: &mut Report) {
    crash!(report.step(RunStep::Passed));
    let Some(pass) = run.pass.clone() else {
        return;
    };
    if pass.new_commits.is_empty() {
        if !delete_refs(run, repo, report) {
            return;
        }
        let advanced = env.store.advance(
            run.run,
            RunStep::LettingGo,
            env.clock.now(),
            &StepChange {
                outcome: Some(RunOutcome::NoChange),
                ..StepChange::default()
            },
        );
        if store_failed(report, advanced).is_some() {
            letting_go(env, run.run, report);
        }
        return;
    }
    for new in new_tickets(run) {
        let Some(tip) = pass.refs.get(&Repo::branch(&new)) else {
            continue;
        };
        // A new ticket whose branch holds the pass's tip and whose worktree
        // is there (an earlier tick adopted it whole) is not adopted again:
        // the library makes the branch first and the worktree after, so an
        // adoption interrupted between the two is made again.
        let adopted = Repository::open(&repo.root).ok().is_some_and(|git| {
            let branch_holds_the_tip = git.refname_to_id(&Repo::branch(&new)).is_ok_and(|local| {
                local == *tip || git.graph_descendant_of(local, *tip).unwrap_or(false)
            });
            branch_holds_the_tip
                && git
                    .find_worktree(&new.to_string())
                    .and_then(|worktree| worktree.validate())
                    .is_ok()
        });
        if adopted {
            continue;
        }
        if let Err(error) = env.service.adopt_context(&repo.root, &new, *tip) {
            waits_on(
                report,
                repo,
                &run.ticket,
                repository_error_code(error.kind).as_str(),
            );
            return;
        }
    }
    if !poll_run(env, repo, &run.ticket, report) {
        return;
    }
    if let Some(tip) = pass.refs.get(&Repo::branch(&run.ticket)) {
        let first = (
            *tip,
            format!("Merge factory run {} into ticket {}", run.run, run.ticket),
        );
        match bring_in(env, run, repo, &run.ticket, Some(first), report) {
            Brought::Done => {}
            Brought::Conflict(path) => {
                park(env, run, "conflict", Some(path), report);
                return;
            }
            Brought::Waits => return,
        }
    }
    for new in new_tickets(run) {
        match bring_in(env, run, repo, &new, None, report) {
            Brought::Done => {}
            // Nothing a worker made can conflict with a primary it was given;
            // if the primary moved so, the run waits for a person.
            Brought::Conflict(_) => {
                waits_on(report, repo, &run.ticket, "conflict");
                return;
            }
            Brought::Waits => return,
        }
    }
    let advanced = env.store.advance(
        run.run,
        RunStep::Integrated,
        env.clock.now(),
        &StepChange::default(),
    );
    if store_failed(report, advanced).is_some() {
        let Some(progress) = reload(env, run.run, report) else {
            return;
        };
        integrated(env, &progress, repo, report);
    }
}

/// The `integrated` row: each branch is published (K-2), the new tickets first
/// and the ticket's own after them; a branch already published is not sent
/// again (ruling 8-7). A `merge_required` or `push_rejected` polls, records,
/// brings the published branch and primary in again and sends a new request; a
/// conflict, `ticket_closed` or `remote_branch_deleted` at the ticket's branch
/// parks it with that reason, its work at the run's refs. When every branch is
/// published the run's refs are deleted, the step is `published` and
/// `published` is printed.
pub(super) fn integrated(
    env: &mut RunEnv<'_>,
    run: &RunProgress,
    repo: &Repo,
    report: &mut Report,
) {
    crash!(report.step(RunStep::Integrated));
    let Some(pass) = run.pass.as_ref() else {
        return;
    };
    for new in new_tickets(run) {
        match publish(env, run, repo, &new, report) {
            Published::Done => {}
            Published::Conflict(_) => {
                waits_on(report, repo, &run.ticket, "conflict");
                return;
            }
            Published::Closed | Published::Deleted | Published::Waits => return,
        }
    }
    if names_the_ticket(run) {
        match publish(env, run, repo, &run.ticket, report) {
            Published::Done => {}
            Published::Closed => {
                park(env, run, "ticket_closed", None, report);
                return;
            }
            Published::Deleted => {
                park(env, run, "remote_branch_deleted", None, report);
                return;
            }
            Published::Conflict(path) => {
                park(env, run, "conflict", Some(path), report);
                return;
            }
            Published::Waits => return,
        }
    }
    if !delete_refs(run, repo, report) {
        return;
    }
    let advanced = env.store.advance(
        run.run,
        RunStep::Published,
        env.clock.now(),
        &StepChange::default(),
    );
    if store_failed(report, advanced).is_none() {
        return;
    }
    crash!(report.at(super::crash::Where::AfterPublishedWrite));
    report.events.push(EventKind::Published {
        repository: repo.name.clone(),
        ticket: run.ticket.clone(),
        run: run.run,
        commits: pass.new_commits.len(),
    });
    finish_published(env, run, repo, report);
}

/// The `published` row: what the run waited for is over. The ticket's status in
/// its file at the published branch tip and the action the repository's
/// workflow, as approved for the tick, attaches to it are read (R-13, R-14),
/// once. With no workflow the run waits here, told once under `run:` with
/// `workflow_missing`. With no action the run goes to letting go with outcome
/// `published`; with one it goes to `acting` with the action recorded in the
/// same step, and does it (K-4).
pub(super) fn finish_published(
    env: &mut RunEnv<'_>,
    run: &RunProgress,
    repo: &Repo,
    report: &mut Report,
) {
    crash!(report.step(RunStep::Published));
    let Some(workflow) = env.workflows.get(&repo.name) else {
        waits_on(report, repo, &run.ticket, "workflow_missing");
        return;
    };
    let Ok(status) = published_status(repo, &run.ticket) else {
        waits_on(report, repo, &run.ticket, "repository_unreadable");
        return;
    };
    let action = status.and_then(|status| workflow.action_for(&status));
    forgets_the_waits(report, repo, &run.ticket);
    let mut change = StepChange {
        outcome: Some(RunOutcome::Published),
        ..StepChange::default()
    };
    let step = match action {
        Some(action) => {
            change.action = Some(RunAction::Act {
                action,
                result: None,
                reason: None,
                cleanup: None,
            });
            RunStep::Acting
        }
        None => RunStep::LettingGo,
    };
    let advanced = env.store.advance(run.run, step, env.clock.now(), &change);
    if store_failed(report, advanced).is_some() {
        if step == RunStep::Acting {
            acting(env, run.run, report);
        } else {
            letting_go(env, run.run, report);
        }
    }
}

/// A parked run's new tickets are still brought in and published (K-11), in ID
/// order. Whether the park can go on: a branch that waits holds the park at
/// `parked` for the next tick, and a conflict is told once under `run:`, as at
/// `passed` and `integrated` (ruling 10-18).
pub(super) fn publish_new_tickets(
    env: &mut RunEnv<'_>,
    run: &RunProgress,
    repo: &Repo,
    report: &mut Report,
) -> bool {
    for new in new_tickets(run) {
        match bring_in(env, run, repo, &new, None, report) {
            Brought::Done => {}
            Brought::Conflict(_) => {
                waits_on(report, repo, &run.ticket, "conflict");
                return false;
            }
            Brought::Waits => return false,
        }
        match publish(env, run, repo, &new, report) {
            Published::Done => {}
            Published::Conflict(_) => {
                waits_on(report, repo, &run.ticket, "conflict");
                return false;
            }
            Published::Closed | Published::Deleted | Published::Waits => return false,
        }
    }
    true
}
