//! The action after a run (Cycle 06c, K-4 and K-6, design Part F): a published
//! run whose ticket is at a status the workflow attaches an action to goes to
//! step `acting` and does it. `notify` tells the ticket's person and lets go
//! of the ticket; `close` is Task 7's and leaves the run at `acting` until
//! then.
//!
//! The action is decided once, by `finish_published` (R-13, R-14), and is
//! recorded in the step that goes to `acting`; a restart at `acting` does what
//! is recorded and never reads the status or the workflow again.
//!
//! Nothing here depends on GPUI.

use git2::Repository;

use super::super::{
    Action, ActionResult, Audience, OwedNotice, RunAction, RunProgress, RunStep, StepChange,
};
use super::{
    Repo, Report, RunEnv, file_at, letting_go, parse_ticket, repo_of, store_failed, ticket_path,
    waits_on,
};
use crate::canonical::ItemId;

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
        // The `close` action is Task 7's; until then the run stays here.
        Action::Close => {}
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
