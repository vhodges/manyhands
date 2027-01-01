//! The action after a run (Cycle 06c, K-4 and K-6, design Part F): a published
//! run whose ticket is at a status the workflow attaches an action to goes to
//! step `acting` and does it. `notify` tells the ticket's person and lets go
//! of the ticket; `close` brings the ticket's branch up to date, checks the
//! approval and sends the factory's close, and judges each answer by state
//! (K-5, K-6, K-13).
//!
//! The action is decided once, by `finish_published` (R-13, R-14), and is
//! recorded in the step that goes to `acting`; a restart at `acting` does what
//! is recorded and never reads the status or the workflow again.
//!
//! Nothing here depends on GPUI.

use git2::{Oid, Repository};

use super::super::dispatcher::{EventKind, StopReason, is_key_code};
use super::super::{
    Action, ActionResult, ApprovalInput, ApprovalVoid, Audience, FactoryIdentity, OwedKind,
    OwedNotice, RecordsSnapshot, RunAction, RunProgress, RunStep, StepChange, approval_check,
};
use super::after::{clear_record, names_the_worker};
use super::{
    Brought, Published, Recorded, Repo, Report, RunEnv, SENDINGS, Voiced, bring_in, file_at,
    letting_go, lock_lost, parse_ticket, poll, poll_run, publish, repo_of, run_subject,
    store_failed, ticket_path, waits_on,
};
use crate::canonical::ItemId;
use crate::repository::{ClosureTips, RequestId, transient_code};
use crate::results::ResultCode;

/// The status in `ticket`'s file at its published branch tip, or at the
/// published primary when the branch has none (R-13). `Err` when the clone
/// cannot be read; `Ok(None)` when no file at either tip names a status.
pub(super) fn published_status(repo: &Repo, ticket: &ItemId) -> Result<Option<String>, ()> {
    let git = Repository::open(&repo.root).map_err(|_| ())?;
    let path = ticket_path(ticket);
    Ok([repo.published_branch(ticket), repo.published_primary()]
        .iter()
        .find_map(|reference| file_at(&git, reference, &path))
        .and_then(|text| parse_ticket(ticket, &text))
        .map(|file| file.status))
}

/// Goes on from `run` at `acting`, read again from the store.
pub(super) fn acting(env: &mut RunEnv<'_>, run: i64, report: &mut Report) {
    if let Some(Some(progress)) = store_failed(report, env.store.run_progress(run)) {
        act(env, &progress, report);
    }
}

/// The `acting` row: does the action the run recorded.
pub(super) fn act(env: &mut RunEnv<'_>, run: &RunProgress, report: &mut Report) {
    crash!(report.step(RunStep::Acting));
    let Some(RunAction::Act { action, result, .. }) = &run.action else {
        return;
    };
    match action {
        Action::Notify => notify(env, run, *result, report),
        Action::Close => close(env, run, report),
    }
}

/// `notify`: one transaction records the result, owes the ticket's person a
/// notice and goes on to letting go, which lets go of the ticket whatever the
/// agent's `take` says. A run whose result is recorded already (a restart)
/// tells nobody again.
fn notify(
    env: &mut RunEnv<'_>,
    run: &RunProgress,
    result: Option<ActionResult>,
    report: &mut Report,
) {
    let Some(repo) = repo_of(env, &run.source) else {
        return;
    };
    let mut change = StepChange::default();
    if result.is_none() {
        let Ok(status) = published_status(repo, &run.ticket) else {
            waits_on(report, repo, &run.ticket, "repository_unreadable");
            return;
        };
        let detail = match status {
            Some(status) => format!("{} is at {status}", run.ticket),
            None => format!("{} has reached its status", run.ticket),
        };
        change.action = Some(RunAction::Act {
            action: Action::Notify,
            result: Some(ActionResult::Notified),
            reason: None,
            cleanup: None,
        });
        change.notices = vec![OwedNotice {
            subject: format!("notify:{}:{}:{}", repo.name, run.ticket, run.run),
            source: run.source.clone(),
            ticket: run.ticket.clone(),
            audience: Audience::Person,
            reason: "notify".to_owned(),
            detail: Some(detail),
            created_at: env.clock.now(),
        }];
    }
    let advanced = env
        .store
        .advance(run.run, RunStep::LettingGo, env.clock.now(), &change);
    if store_failed(report, advanced).is_some() {
        letting_go(env, run.run, report);
    }
}

// -- the close action (K-5, K-6, K-13) ----------------------------------------

/// What the published primary shows of the ticket (R-6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Closure {
    /// The ticket is not closed there.
    Open,
    /// Closed by the dispatcher's identity: this close's.
    ByThisClose,
    /// Closed by anyone else.
    ByAPerson,
}

/// What K-13's table makes of an answer, chosen by state first, then by
/// whether the close left its operation unfinished, then by the code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Judged {
    /// Paid, `closed`; `left` is the code when the operation was left to the
    /// operator.
    Closed { left: Option<ResultCode> },
    /// Paid, `closed_elsewhere`; `left` as above.
    ClosedElsewhere { left: Option<ResultCode> },
    /// Not paid: sent again under the same request at the next tick (a key
    /// code stops the dispatcher). `first_cancelled`: this is the first
    /// `cancelled` of the close, to be marked on the owed row.
    Owed {
        code: ResultCode,
        first_cancelled: bool,
    },
    /// Paid; handed back with this reason.
    HandBack(ResultCode),
    /// Paid; the close stopped for the operator.
    Stopped(ResultCode),
}

/// K-13's table. `cancelled_before`: the owed row already holds a `cancelled`
/// answer from an earlier sending.
fn judge(closure: Closure, unfinished: bool, code: ResultCode, cancelled_before: bool) -> Judged {
    match closure {
        Closure::ByThisClose if !unfinished => Judged::Closed { left: None },
        Closure::ByThisClose if transient_code(code) => Judged::Owed {
            code,
            first_cancelled: false,
        },
        Closure::ByThisClose => Judged::Closed { left: Some(code) },
        // A transient code that left the close's operation unfinished keeps
        // the close owed (owner decision 2, 2026-12-10): sent again, the
        // library's refusal finishes the request, and the next judgment pays
        // it `closed_elsewhere`.
        Closure::ByAPerson if unfinished && transient_code(code) => Judged::Owed {
            code,
            first_cancelled: false,
        },
        Closure::ByAPerson => Judged::ClosedElsewhere {
            left: unfinished.then_some(code),
        },
        Closure::Open => {
            if is_key_code(code) {
                return Judged::Owed {
                    code,
                    first_cancelled: false,
                };
            }
            if transient_code(code) {
                return if code == ResultCode::Cancelled && cancelled_before {
                    Judged::Stopped(code)
                } else {
                    Judged::Owed {
                        code,
                        first_cancelled: code == ResultCode::Cancelled,
                    }
                };
            }
            // An answer that says the ticket was closed, with no closure to
            // be seen on the published primary (owner decision 1,
            // 2026-12-10): the close stops, told to the operator, and nothing
            // more is sent.
            if matches!(
                code,
                ResultCode::Ok | ResultCode::AlreadyApplied | ResultCode::DiscoveryPending
            ) {
                return Judged::Stopped(code);
            }
            if unfinished {
                Judged::Stopped(code)
            } else {
                Judged::HandBack(code)
            }
        }
    }
}

/// The reason a close that ended before its checkpoint hands the ticket back
/// with (K-13): `close_refused` for a refusal of the tips, else the code.
fn refusal_reason(code: ResultCode) -> String {
    match code {
        ResultCode::ExternalChange | ResultCode::MergeRequired => "close_refused".to_owned(),
        other => other.as_str().to_owned(),
    }
}

/// What the published primary shows of `ticket`.
fn closure_of(git: &Repository, repo: &Repo, ticket: &ItemId) -> Closure {
    match file_at(git, &repo.published_primary(), &ticket_path(ticket))
        .and_then(|text| parse_ticket(ticket, &text))
    {
        Some(file) if file.closed_at.is_some() => {
            if file.closed_by == Some(FactoryIdentity::dispatcher().text()) {
                Closure::ByThisClose
            } else {
                Closure::ByAPerson
            }
        }
        _ => Closure::Open,
    }
}

/// Whether the ticket is closed at the published branch, the published
/// primary or the clone's branch.
fn is_closed_anywhere(git: &Repository, repo: &Repo, ticket: &ItemId) -> bool {
    [
        repo.published_branch(ticket),
        repo.published_primary(),
        Repo::branch(ticket),
    ]
    .iter()
    .any(|reference| {
        file_at(git, reference, &ticket_path(ticket))
            .and_then(|text| parse_ticket(ticket, &text))
            .is_some_and(|file| file.closed_at.is_some())
    })
}

/// The tips of the close once the branch is as K-5 step 2 wants it: equal to
/// its published copy, containing the published primary, naming no worker.
/// `(T, P)`.
fn settled(git: &Repository, repo: &Repo, run: &RunProgress) -> Option<(Oid, Oid)> {
    let ticket = &run.ticket;
    let local = git.refname_to_id(&Repo::branch(ticket)).ok()?;
    let published = git.refname_to_id(&repo.published_branch(ticket)).ok()?;
    let primary = git.refname_to_id(&repo.published_primary()).ok()?;
    let contains = local == primary || git.graph_descendant_of(local, primary).unwrap_or(false);
    (local == published && contains && !names_the_worker(git, ticket, &run.worker))
        .then_some((local, primary))
}

fn handback_notice(
    repo: &Repo,
    run: &RunProgress,
    reason: &str,
    detail: String,
    at: time::OffsetDateTime,
) -> OwedNotice {
    OwedNotice {
        subject: format!("handback:{}:{}:{}", repo.name, run.ticket, run.run),
        source: run.source.clone(),
        ticket: run.ticket.clone(),
        audience: Audience::Person,
        reason: reason.to_owned(),
        detail: Some(detail),
        created_at: at,
    }
}

/// The operator's notice that a close stopped. `unfinished`: the close left
/// its closure operation unfinished in the factory's registry. `factory
/// abandon-close` ends it without merging what moved and puts the clone back
/// to its published tips, and `operation resume` finishes it as a person's
/// close does, merging the primary as it now stands with no approval check, so
/// the notice says to resume it only after checking what moved, and that for a
/// cleanup stopped by a person's push the abandon's answer names the commits
/// main lacks and how to bring them in. With nothing
/// left, the notice says so. It carries the ticket and a code, no path, ref name or
/// commit ID.
fn close_notice(
    repo: &Repo,
    run: &RunProgress,
    code: ResultCode,
    unfinished: bool,
    at: time::OffsetDateTime,
) -> OwedNotice {
    let left = if unfinished {
        "its operation is left unfinished: factory abandon-close ends it without merging what \
         moved and puts the clone back to its published tips, and operation resume finishes it \
         as a person's close does, merging the primary as it now stands without the approval \
         check, so resume it only after checking what moved; when only its cleanup stopped \
         because a person pushed to the ticket's published branch, abandon-close ends it \
         without putting anything back and its answer names the commits on that branch that \
         main lacks, which you bring in with a new ticket or a merge by hand"
    } else {
        "nothing of it is left to recover"
    };
    OwedNotice {
        subject: format!("close:{}:{}:{}", repo.name, run.ticket, run.run),
        source: run.source.clone(),
        ticket: run.ticket.clone(),
        audience: Audience::Operator,
        reason: code.as_str().to_owned(),
        detail: Some(format!(
            "the close of {} stopped with {}; {left}",
            run.ticket,
            code.as_str()
        )),
        created_at: at,
    }
}

/// What a step of the close writes in its one transaction.
struct Ending {
    result: ActionResult,
    reason: Option<String>,
    cleanup: Option<String>,
    notices: Vec<OwedNotice>,
    event: Option<EventKind>,
}

/// Records the action's result and goes to letting go in one transaction,
/// with the close paid when it was owed. Whether it was written.
fn finish(
    env: &RunEnv<'_>,
    run: &RunProgress,
    paid: Option<i64>,
    ending: Ending,
    report: &mut Report,
) -> bool {
    let advanced = env.store.advance(
        run.run,
        RunStep::LettingGo,
        env.clock.now(),
        &StepChange {
            action: Some(RunAction::Act {
                action: Action::Close,
                result: Some(ending.result),
                reason: ending.reason,
                cleanup: ending.cleanup,
            }),
            notices: ending.notices,
            paid,
            ..StepChange::default()
        },
    );
    if store_failed(report, advanced).is_none() {
        return false;
    }
    report.events.extend(ending.event);
    true
}

/// Hands the ticket back (K-6): the result, the person's notice and letting
/// go, in one transaction.
fn hand_back(
    env: &mut RunEnv<'_>,
    run: &RunProgress,
    repo: &Repo,
    reason: &str,
    detail: &str,
    paid: Option<i64>,
    report: &mut Report,
) -> bool {
    let at = env.clock.now();
    let ending = Ending {
        result: ActionResult::HandedBack,
        reason: Some(reason.to_owned()),
        cleanup: None,
        notices: vec![handback_notice(
            repo,
            run,
            reason,
            format!("{} was handed back{detail}: {reason}", run.ticket),
            at,
        )],
        event: Some(EventKind::HandedBack {
            repository: repo.name.clone(),
            ticket: run.ticket.clone(),
            run: run.run,
            reason: reason.to_owned(),
        }),
    };
    finish(env, run, paid, ending, report)
}

/// The `close` action with no owed close: K-5's steps 1 to 4.
fn close(env: &mut RunEnv<'_>, run: &RunProgress, report: &mut Report) {
    let Some(repo) = repo_of(env, &run.source) else {
        return;
    };
    if lock_lost(env) {
        report.stop = Some(StopReason::LockLost);
        return;
    }
    // A repository with no approved workflow at this tick waits before anything
    // is polled, brought in or published (R-14).
    if !env.workflows.contains_key(&repo.name) {
        waits_on(report, repo, &run.ticket, "workflow_missing");
        return;
    }
    // Step 1: the repository is polled and recorded.
    if !poll_run(env, repo, &run.ticket, report) {
        return;
    }
    // Step 2: until the branch is published, holds the published primary and
    // names no worker; a primary that moves at every sending is waited out.
    let told_from = report.told.len();
    let mut tips = None;
    for _ in 0..=SENDINGS {
        match bring_in(env, run, repo, &run.ticket, None, report) {
            Brought::Done => {}
            Brought::Conflict(_) => {
                if hand_back(env, run, repo, "conflict", "", None, report) {
                    letting_go(env, run.run, report);
                }
                return;
            }
            Brought::Waits => return,
        }
        let names = Repository::open(&repo.root)
            .is_ok_and(|git| names_the_worker(&git, &run.ticket, &run.worker));
        if names {
            match clear_record(env, run, repo, report) {
                Recorded::Done => {}
                Recorded::Closed => return closed_elsewhere(env, run, report),
                Recorded::Waits => return,
            }
        }
        // The tick's publications of this branch are spent (Cycle 06b's
        // limit, shared with the run's own): what is left is the primary that
        // moved, unless the branch is settled already.
        let spent = env
            .counts
            .publications
            .get(&(run.run, run.ticket.to_string()))
            .is_some_and(|sent| *sent >= SENDINGS);
        if spent {
            let found = Repository::open(&repo.root)
                .ok()
                .and_then(|git| settled(&git, repo, run));
            tips = found;
            break;
        }
        match publish(env, run, repo, &run.ticket, report) {
            Published::Done => {}
            Published::Closed => return closed_elsewhere(env, run, report),
            Published::Deleted => {
                if hand_back(env, run, repo, "remote_branch_deleted", "", None, report) {
                    letting_go(env, run.run, report);
                }
                return;
            }
            Published::Conflict(_) => {
                if hand_back(env, run, repo, "conflict", "", None, report) {
                    letting_go(env, run.run, report);
                }
                return;
            }
            Published::Waits => {
                // A branch whose publications are spent while the primary
                // went on moving is the wait to tell (R-15); any other wait
                // was told where it began.
                let spent = report.stop.is_none()
                    && env
                        .counts
                        .publications
                        .get(&(run.run, run.ticket.to_string()))
                        .is_some_and(|sent| *sent >= SENDINGS);
                if spent {
                    break;
                }
                return;
            }
        }
        // What was brought in is looked at again after the publication: the
        // primary may have moved while it went.
        if !poll_run(env, repo, &run.ticket, report) {
            return;
        }
        let Ok(git) = Repository::open(&repo.root) else {
            waits_on(report, repo, &run.ticket, "repository_unreadable");
            return;
        };
        if let Some(found) = settled(&git, repo, run) {
            tips = Some(found);
            break;
        }
    }
    let Some((tip, primary)) = tips else {
        // The action's own publications do not forget the wait it is about to
        // tell: it is told once, however many ticks it lasts.
        let subject = run_subject(repo, &run.ticket);
        let tail = report.told.split_off(told_from);
        report.told.extend(tail.into_iter().filter(
            |voiced| !matches!(voiced, Voiced::Forget(forgotten) if *forgotten == subject),
        ));
        waits_on(report, repo, &run.ticket, "primary_moving");
        return;
    };
    // Step 3: the approval, against T and P, with the records read now (R-16).
    let Ok(git) = Repository::open(&repo.root) else {
        waits_on(report, repo, &run.ticket, "repository_unreadable");
        return;
    };
    if is_closed_anywhere(&git, repo, &run.ticket) {
        return closed_elsewhere(env, run, report);
    }
    let Some(workflow) = env.workflows.get(&repo.name) else {
        waits_on(report, repo, &run.ticket, "workflow_missing");
        return;
    };
    let Some(records) = store_failed(report, RecordsSnapshot::load(env.store, &repo.source)) else {
        return;
    };
    let checked = approval_check(
        &git,
        &ApprovalInput {
            ticket: &run.ticket,
            remote: &repo.remote,
            tip,
            primary,
            workflow,
            records: &records,
        },
    );
    if let Err(void) = checked {
        let (reason, detail) = (void.reason.as_str(), void_step(&void));
        if hand_back(env, run, repo, reason, &detail, None, report) {
            letting_go(env, run.run, report);
        }
        return;
    }
    drop(git);
    // Step 4: the close is owed under a new request with the tips, then sent.
    if lock_lost(env) {
        report.stop = Some(StopReason::LockLost);
        return;
    }
    let request = RequestId::new();
    let arguments = serde_json::json!({
        "ticket": run.ticket.to_string(),
        "context": tip.to_string(),
        "published_primary": primary.to_string(),
    });
    let Some(seq) = store_failed(
        report,
        env.store
            .owe(run.run, OwedKind::Close, &request.to_string(), &arguments),
    ) else {
        return;
    };
    crash!(report.before_call(OwedKind::Close));
    let tips = ClosureTips {
        context: tip,
        published_primary: primary,
    };
    if send_close(env, run, repo, seq, request, tips, None, report) {
        letting_go(env, run.run, report);
    }
}

/// The step an approval's void names, as words with no path or commit.
fn void_step(void: &ApprovalVoid) -> String {
    match void.step {
        Some(step) => format!(" at step {step} of the approval"),
        None => " by the repository's checks".to_owned(),
    }
}

/// A ticket closed by someone else before this close: `closed_elsewhere`,
/// and letting go.
fn closed_elsewhere(env: &mut RunEnv<'_>, run: &RunProgress, report: &mut Report) {
    let ending = Ending {
        result: ActionResult::ClosedElsewhere,
        reason: None,
        cleanup: None,
        notices: Vec::new(),
        event: None,
    };
    if finish(env, run, None, ending, report) {
        letting_go(env, run.run, report);
    }
}

/// Sends the owed close `seq` of `run` under `request` with `tips`, and gives
/// the answer K-13's effect: it polls and records the repository after the
/// answer, reads the published primary, and chooses the row by that state,
/// then by `CloseAnswer.unfinished`, then by the code. `stopped` is what the
/// owed row holds of an earlier `cancelled`. Whether the close was paid and
/// the run is at letting go.
#[allow(clippy::too_many_arguments)]
pub(super) fn send_close(
    env: &mut RunEnv<'_>,
    run: &RunProgress,
    repo: &Repo,
    seq: i64,
    request: RequestId,
    tips: ClosureTips,
    stopped: Option<&str>,
    report: &mut Report,
) -> bool {
    if lock_lost(env) {
        report.stop = Some(StopReason::LockLost);
        return false;
    }
    let answer = env.publisher.close(&repo.root, &run.ticket, tips, &request);
    // After every answer the repository is polled and recorded; only a store
    // failure or a key code stops the handling (ruling 7-1): any other answer
    // of the poll leaves the state as the close's own synchronization left it.
    poll(env, repo, report);
    if report.stop.is_some() {
        return false;
    }
    crash!(report.before_paid(OwedKind::Close), false);
    // A clone that cannot be opened waits, the close still owed: the resend
    // replays the answer, and the state is read when the clone opens.
    let Ok(git) = Repository::open(&repo.root) else {
        waits_on(report, repo, &run.ticket, "repository_unreadable");
        return false;
    };
    let closure = closure_of(&git, repo, &run.ticket);
    drop(git);
    let at = env.clock.now();
    let judged = judge(
        closure,
        answer.unfinished,
        answer.code,
        stopped == Some(ResultCode::Cancelled.as_str()),
    );
    let ending =
        |result, reason: Option<String>, cleanup: Option<ResultCode>, notice, event| Ending {
            result,
            reason,
            cleanup: cleanup.map(|code| code.as_str().to_owned()),
            notices: notice,
            event,
        };
    let (repository, ticket, number) = (repo.name.clone(), run.ticket.clone(), run.run);
    match judged {
        Judged::Closed { left } => {
            let notices = left
                .map(|code| close_notice(repo, run, code, true, at))
                .into_iter()
                .collect();
            let event = EventKind::Closed {
                repository,
                ticket,
                run: number,
            };
            finish(
                env,
                run,
                Some(seq),
                ending(ActionResult::Closed, None, left, notices, Some(event)),
                report,
            )
        }
        Judged::ClosedElsewhere { left } => {
            let notices = left
                .map(|code| close_notice(repo, run, code, true, at))
                .into_iter()
                .collect();
            finish(
                env,
                run,
                Some(seq),
                ending(ActionResult::ClosedElsewhere, None, left, notices, None),
                report,
            )
        }
        Judged::HandBack(code) => {
            hand_back(env, run, repo, &refusal_reason(code), "", Some(seq), report)
        }
        Judged::Stopped(code) => {
            let event = EventKind::CloseStopped {
                repository,
                ticket,
                run: number,
                code: code.as_str().to_owned(),
            };
            finish(
                env,
                run,
                Some(seq),
                ending(
                    ActionResult::CloseStopped,
                    Some(code.as_str().to_owned()),
                    None,
                    vec![close_notice(repo, run, code, answer.unfinished, at)],
                    Some(event),
                ),
                report,
            )
        }
        Judged::Owed {
            code,
            first_cancelled,
        } => {
            if is_key_code(code) {
                report.stop = Some(StopReason::Key(code));
            } else {
                waits_on(report, repo, &run.ticket, code.as_str());
                if first_cancelled {
                    store_failed(
                        report,
                        env.store
                            .stopped(run.run, seq, ResultCode::Cancelled.as_str()),
                    );
                }
            }
            false
        }
    }
}

#[cfg(test)]
mod judge_tests {
    use super::*;

    /// K-13's choice, for every code the library has: by state first, then
    /// by whether the operation was left unfinished, then by the code.
    #[test]
    fn k13_chooses_by_state_then_unfinished_then_code() {
        let mut wrong = Vec::new();
        for code in ResultCode::ALL {
            for unfinished in [false, true] {
                for cancelled_before in [false, true] {
                    let mut expect = |closure: Closure, want: Judged| {
                        let got = judge(closure, unfinished, code, cancelled_before);
                        if got != want {
                            wrong.push(format!(
                                "{closure:?} unfinished={unfinished} {code:?} cancelled_before={cancelled_before}: {got:?}, wanted {want:?}"
                            ));
                        }
                    };
                    let owed = Judged::Owed {
                        code,
                        first_cancelled: false,
                    };
                    let transient = transient_code(code);
                    expect(
                        Closure::ByThisClose,
                        if !unfinished {
                            Judged::Closed { left: None }
                        } else if transient {
                            owed
                        } else {
                            Judged::Closed { left: Some(code) }
                        },
                    );
                    expect(
                        Closure::ByAPerson,
                        if unfinished && transient {
                            owed
                        } else {
                            Judged::ClosedElsewhere {
                                left: unfinished.then_some(code),
                            }
                        },
                    );
                    let open = if is_key_code(code) {
                        owed
                    } else if transient {
                        if code == ResultCode::Cancelled && cancelled_before {
                            Judged::Stopped(code)
                        } else {
                            Judged::Owed {
                                code,
                                first_cancelled: code == ResultCode::Cancelled,
                            }
                        }
                    } else if matches!(
                        code,
                        ResultCode::Ok | ResultCode::AlreadyApplied | ResultCode::DiscoveryPending
                    ) {
                        // An unseen closure stops the close (owner decision 1).
                        Judged::Stopped(code)
                    } else if unfinished {
                        Judged::Stopped(code)
                    } else {
                        Judged::HandBack(code)
                    };
                    expect(Closure::Open, open);
                }
            }
        }
        assert!(
            wrong.is_empty(),
            "{} wrong:\n{}",
            wrong.len(),
            wrong.join("\n")
        );
    }

    #[test]
    fn a_refusal_of_the_tips_is_close_refused_and_any_other_code_is_itself() {
        for code in ResultCode::ALL {
            let want = match code {
                ResultCode::ExternalChange | ResultCode::MergeRequired => "close_refused",
                other => other.as_str(),
            };
            assert_eq!(refusal_reason(code), want);
        }
    }
}
