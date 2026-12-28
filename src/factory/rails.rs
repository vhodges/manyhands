//! The rails (Cycle 06c, K-8, K-9, design Part G): the run timeout, the count
//! of a ticket's runs and the stuck mark, the backoff after a rate limit and
//! after two failures of the host to start, and the ending of runs at
//! `stop --now`.
//!
//! A run is ended in two parts. [`end_run`] records why, then asks the host to
//! end the harness and returns at once; the host reports the end when it has
//! packed the results out, and the run's own step records it, as the end the
//! dispatcher gave it unless the host reports `RateLimited`, which wins, or an
//! end that did not reach the host, which is kept (R-17, and see
//! [`recorded_end`]). A run the dispatcher was ending when it stopped ends with the same
//! reason at the restart, not `interrupted`.
//!
//! Nothing here depends on GPUI.

use std::time::Duration;

use time::OffsetDateTime;

use super::dispatcher::{END_GRACE, EventKind, StopReason};
use super::run::{Report, RunEnv, Voiced};
use super::{
    Audience, Backoff, Ending, FactoryStore, FactoryStoreError, OwedNotice, Rails, RefusedLogin,
    RepositoryUrl, RunEnded, RunKind, RunProgress, RunStep, StepChange,
};
use crate::canonical::ItemId;

/// Why `source`'s `ticket` is stuck, when it is (K-8, decision 5): `max_runs`
/// when its counted runs are `rails.max_runs` or more, else `no_commits` when
/// its last two counted runs made no commit.
pub(super) fn stuck(
    store: &FactoryStore,
    rails: &Rails,
    source: &RepositoryUrl,
    ticket: &ItemId,
) -> Result<Option<&'static str>, FactoryStoreError> {
    let counts = store.counts(source, ticket)?;
    Ok(if counts.runs >= rails.max_runs {
        Some("max_runs")
    } else if counts.no_commit_in_a_row >= 2 {
        Some("no_commits")
    } else {
        None
    })
}

/// Whether a run whose window began at `began` has gone on as long as
/// `timeout` at `now` (R-18): from the moment its window is `timeout` old.
pub(super) fn timed_out(began: OffsetDateTime, timeout: Duration, now: OffsetDateTime) -> bool {
    time::Duration::try_from(timeout)
        .ok()
        .and_then(|timeout| began.checked_add(timeout))
        .is_some_and(|due| due <= now)
}

/// What a run's end is written with: the end and whether the run reached the
/// host (K-8, R-35), which every writer of an end gives with it.
pub(super) fn ended_as(end: RunEnded) -> StepChange {
    StepChange {
        reached_host: Some(end.reached_host()),
        ended: Some(end),
        ..StepChange::default()
    }
}

/// The end a run the dispatcher was ending has when the host reports its end.
fn ended_by(ending: Ending) -> RunEnded {
    match ending {
        Ending::TimedOut => RunEnded::TimedOut,
        Ending::Stopped => RunEnded::Stopped,
    }
}

/// The end of a run at `started` or `running` that no live handle belongs to:
/// the ending the dispatcher gave it before it stopped, else `interrupted`
/// (K-13).
pub(super) fn ended_at_restart(run: &RunProgress) -> RunEnded {
    run.ending.map_or(RunEnded::Interrupted, ended_by)
}

/// What the end the host reports is recorded as (R-17): the ending the
/// dispatcher gave the run, whatever the host says it ended with, unless the
/// host reports the rate limit, or an end that did not reach the host (merge
/// fix round 2, I-1, the controller's ruling M-4): a run the dispatcher ended
/// while the host was still preparing it, or before its harness launched,
/// reports `failed:prepare_failed` (Cycle 07, R-24) and its harness never ran,
/// so it keeps that end, as the restart path's `failed:not_this_run` does,
/// instead of being charged to the ticket as a `stopped` or `timed_out` run
/// that used up its trigger. The `ending` column still holds the dispatcher's.
/// Such a run is a start failure, so it counts toward the host's backoff as
/// any failure to start does.
pub(super) fn recorded_end(run: &RunProgress, reported: RunEnded) -> RunEnded {
    match (run.ending, &reported) {
        (_, RunEnded::RateLimited | RunEnded::LoginRefused) | (None, _) => reported,
        (Some(_), _) if !reported.reached_host() => reported,
        (Some(ending), _) => ended_by(ending),
    }
}

/// Asks the host to end `run`'s harness now, for `cause`, once (K-8, K-9):
/// one transaction records the ending, then the host is asked with
/// [`END_GRACE`] and `ending_run` is printed. A run that has an ending, has no
/// live handle, or is of a repository `factory.toml` does not list is left
/// alone.
pub(super) fn end_run(env: &mut RunEnv<'_>, run: &RunProgress, cause: Ending, report: &mut Report) {
    // Read again: an ending given earlier in this tick, or by the wait, is
    // already recorded.
    let current = match env.store.run_progress(run.run) {
        Ok(Some(current)) => current,
        Ok(None) => return,
        Err(_) => {
            report.stop = Some(StopReason::Store);
            return;
        }
    };
    if current.ending.is_some() {
        return;
    }
    let Some(at) = env.live.iter().position(|(id, _)| *id == run.run) else {
        return;
    };
    // A run whose host already reports its end has ended: the wait or the
    // tick records that end, not a timeout or a stop it got in first (the
    // host answers the same at every asking).
    if env.live[at].1.finished().is_some() {
        return;
    }
    let Some(entry) = env
        .config
        .repositories
        .iter()
        .find(|entry| entry.url == run.source)
    else {
        return;
    };
    let advanced = env.store.advance(
        run.run,
        current.step,
        env.clock.now(),
        &StepChange {
            ending: Some(cause),
            ..StepChange::default()
        },
    );
    if advanced.is_err() {
        report.stop = Some(StopReason::Store);
        return;
    }
    env.live[at].1.end(END_GRACE);
    report.events.push(EventKind::EndingRun {
        worker: run.worker.clone(),
        repository: entry.name.clone(),
        ticket: run.ticket.clone(),
        run: run.run,
        cause,
    });
}

/// A run at `running` whose host has not reported its end: ended `timed_out`
/// when its window began a timeout ago (K-8, R-18).
pub(super) fn time_out(env: &mut RunEnv<'_>, run: &RunProgress, report: &mut Report) {
    let now = env.clock.now();
    if run
        .window_began
        .is_some_and(|began| timed_out(began, env.config.rails.run_timeout, now))
    {
        end_run(env, run, Ending::TimedOut, report);
    }
}

/// Ends the runs of `runs` that are at `started` or `running`: every one with
/// `stopped` when `stop_now`, else, when `timeouts`, those whose window began a
/// timeout ago with `timed_out`. A run being ended already is left to end.
pub(super) fn end_runs(
    env: &mut RunEnv<'_>,
    runs: &[RunProgress],
    stop_now: bool,
    timeouts: bool,
    report: &mut Report,
) {
    for run in runs {
        if report.stop.is_some() {
            return;
        }
        let live = matches!(run.step, RunStep::Started | RunStep::Running)
            && run.kind == RunKind::Run
            && run.ending.is_none();
        if !live {
            continue;
        }
        if stop_now {
            end_run(env, run, Ending::Stopped, report);
        } else if timeouts {
            time_out(env, run, report);
        }
    }
}

/// What the end of a run writes with it and says once it is written (K-8): the
/// change, with its end, whether it reached the host and the backoff and
/// notice it causes, and what is printed and forgotten after.
pub(super) struct Ended {
    pub change: StepChange,
    events: Vec<EventKind>,
    forgets: Option<String>,
}

impl Ended {
    /// The write succeeded: print what it did, and forget the `worker:`
    /// subject a run that reached the host ends.
    pub(super) fn said(self, report: &mut Report) {
        report.events.extend(self.events);
        if let Some(subject) = self.forgets {
            report.told.push(Voiced::Forget(subject));
        }
    }
}

/// The harness `run`'s agent runs on, by the definition that serves the
/// repository of its ticket at this tick, else any that serves the agent. A
/// run whose agent is no longer served has none.
fn harness_of<'e>(env: &'e RunEnv<'_>, run: &RunProgress) -> Option<&'e str> {
    let served = env.serving.serves.get(&run.agent)?;
    let name = env
        .repos
        .iter()
        .find(|repo| repo.source == run.source)
        .map(|repo| repo.name.as_str());
    served
        .iter()
        .find(|(repository, _)| Some(repository.as_str()) == name)
        .or_else(|| served.first())
        .map(|(_, definition)| definition.harness.as_str())
}

/// What the end `end` of `run` writes (K-8, R-20). `start_failed`: the host
/// failed to start the run, whatever code it gave, so the run did not reach
/// it. A worker's `rate_limited` run, or its second run of kind `run` in a row
/// whose host failed to start it (a `not_started` run between them is
/// neither), writes the worker's backoff in the same transaction, from the
/// earlier of the run's end and the clock, for `rate_limit_backoff`, and an
/// owed notice to the operator for the host failure.
pub(super) fn ends(
    env: &RunEnv<'_>,
    run: &RunProgress,
    end: RunEnded,
    start_failed: bool,
    now: OffsetDateTime,
) -> Result<Ended, FactoryStoreError> {
    let mut change = ended_as(end.clone());
    if start_failed {
        change.reached_host = Some(false);
    }
    let mut events = Vec::new();
    let mut forgets = None;
    if run.kind == RunKind::Run {
        if change.reached_host == Some(true) {
            forgets = Some(format!("worker:{}", run.worker));
        }
        if end == RunEnded::LoginRefused
            && let Some(harness) = harness_of(env, run)
        {
            // The pause is the harness's, not the worker's: no backoff, and
            // one notice, owed again as one only after a lift.
            change.login_refusal = Some(RefusedLogin {
                harness: harness.to_owned(),
                worker: run.worker.clone(),
                run: run.run,
                since: now,
            });
            change.notices.push(OwedNotice {
                subject: format!("harness:{harness}"),
                source: run.source.clone(),
                ticket: run.ticket.clone(),
                audience: Audience::Operator,
                reason: "login_refused".to_owned(),
                detail: Some(format!(
                    "the provider refused the login of {harness} in run {} of {}: its agents are \
                     paused; sign in again with `factory login --harness {harness}`, or lift the \
                     pause with `factory resume --harness {harness}`",
                    run.run, run.worker
                )),
                created_at: now,
            });
        }
        let host_failed = end.start_failure(change.reached_host == Some(true));
        let reason = if end == RunEnded::RateLimited {
            Some("rate_limited")
        } else if host_failed && env.store.host_failed_before(&run.worker, run.run)? {
            Some("host_failed")
        } else {
            None
        };
        if let Some(reason) = reason {
            let since = run.window_ended.map_or(now, |ended| ended.min(now));
            let rest = time::Duration::try_from(env.config.rails.rate_limit_backoff)
                .unwrap_or(time::Duration::MAX);
            let until = since.saturating_add(rest);
            change.backoff = Some(Backoff {
                worker: run.worker.clone(),
                reason: reason.to_owned(),
                since,
                until,
            });
            if reason == "host_failed" {
                change.notices.push(OwedNotice {
                    subject: format!("worker:{}", run.worker),
                    source: run.source.clone(),
                    ticket: run.ticket.clone(),
                    audience: Audience::Operator,
                    reason: reason.to_owned(),
                    detail: Some(format!(
                        "the host failed to start two runs of {} in a row",
                        run.worker
                    )),
                    created_at: now,
                });
            }
            events.push(EventKind::BackingOff {
                worker: run.worker.clone(),
                reason: reason.to_owned(),
                until,
            });
        }
    }
    Ok(Ended {
        change,
        events,
        forgets,
    })
}
