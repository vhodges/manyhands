//! The dispatcher's clear (Cycle 06c, K-10, decision 7, Part H, rulings 10-1
//! to 10-9): [`take_clears`] takes the requests `factory clear` recorded, and
//! [`clearing`] is the step of a run of kind `clear`.
//!
//! A request is taken only when the dispatcher starts runs for it, so a
//! request that waits stays untaken (ruling 3-1). One run is started for each
//! repository the request lists parts in, so that a run's `done` and its owed
//! writes belong to one repository. Each run clears its parts in K-10's order
//! (flag, park, stuck mark, waiting run), each part in one transaction with
//! its record in the run's action, and ends with outcome `cleared`; the
//! request is finished by the run that ends last.

use std::path::Path;

use git2::{Oid, Repository, RepositoryState, StatusOptions};

use super::super::clear::{marked_run, name_of};
use super::super::dispatcher::EventKind;
use super::super::exchange::delete_run_refs;
use super::super::rails;
use super::super::{
    Audience, ClearPart, ClearRequest, OwedNotice, RunAction, RunEnded, RunKind, RunOutcome,
    RunProgress, RunStep, StepChange, TicketChange, TicketPark, TicketStateRecord,
};
use super::after::clear_record;
use super::{
    Brought, Published, Recorded, Repo, Report, RunEnv, Voiced, bring_in, ended, file_at,
    not_listed, nothing_to_publish, parse_ticket, poll_run, publish, repo_of, store_failed,
    ticket_path, waits_on,
};
use crate::canonical::{ItemId, ticket_fields};

/// The results of a part or a request that mean it was done or was not needed.
const CLEARED: &str = "cleared";
const NOTHING: &str = "nothing_to_clear";

/// How the results of a request's runs (or of a run's parts) make one result
/// (K-10): the first that is neither `cleared` nor `nothing_to_clear`, else
/// `cleared` when any cleared, else `nothing_to_clear`.
pub(in super::super) fn combine<'a>(results: &[&'a str]) -> &'a str {
    if let Some(other) = results
        .iter()
        .find(|result| **result != CLEARED && **result != NOTHING)
    {
        return other;
    }
    if results.contains(&CLEARED) {
        CLEARED
    } else {
        NOTHING
    }
}

// -- taking the requests ----------------------------------------------------

/// Every run of `ticket`, in every repository the store holds it in, by run.
fn runs_of(env: &RunEnv<'_>, ticket: &ItemId, report: &mut Report) -> Option<Vec<RunProgress>> {
    let sources = store_failed(report, env.store.find_ticket(ticket))?;
    let mut runs = Vec::new();
    for source in sources {
        runs.extend(store_failed(
            report,
            env.store.ticket_runs(&source, ticket, 50),
        )?);
    }
    runs.sort_by_key(|run| run.run);
    Some(runs)
}

/// The request a clear run serves.
fn request_of_run(run: &RunProgress) -> Option<i64> {
    match &run.action {
        Some(RunAction::Clear { request, .. }) => Some(*request),
        _ => None,
    }
}

/// The result of a request from its runs' own results, in listing order.
fn request_result(runs: &[&RunProgress]) -> String {
    let results: Vec<&str> = runs
        .iter()
        .filter_map(|run| match &run.action {
            Some(RunAction::Clear {
                result: Some(result),
                ..
            }) => Some(result.as_str()),
            _ => None,
        })
        .collect();
    combine(&results).to_owned()
}

/// What a request lists, as one set of `(repository, part, run)`.
fn triples(request: &ClearRequest) -> Vec<(String, ClearPart, i64)> {
    request
        .listed
        .repositories
        .iter()
        .flat_map(|listed| {
            listed
                .clears
                .iter()
                .map(|(part, run)| (listed.repository.as_str().to_owned(), *part, *run))
        })
        .collect()
}

/// Tick step: takes the clear requests (K-10, after the owed writes and the
/// polls, before the runs are carried). Each pending request is, in order:
///
/// 1. taken and not finished: finished now when every run of it has ended (a
///    stop between a run's end and the request's finish);
/// 2. untaken, its ticket having an unended clear run: left waiting;
/// 3. untaken, the latest clear run of its ticket having ended since the
///    request was made, of an earlier request, and having listed every part
///    this one lists: finished with that request's result;
/// 4. untaken, its ticket having an unended run that the request did not list,
///    in a repository `factory.toml` lists: left waiting;
/// 5. otherwise taken, by starting a clear run for each repository it lists
///    parts in.
///
/// Step 3 compares the verb's `requested_at` (the system clock) with a clear
/// run's last update (the dispatcher's clock): they are the same clock in
/// production.
pub(in super::super) fn take_clears(env: &mut RunEnv<'_>, report: &mut Report) {
    let Some(pending) = store_failed(report, env.store.pending_clears()) else {
        return;
    };
    for request in pending {
        if report.stop.is_some() {
            return;
        }
        let Some(runs) = runs_of(env, &request.ticket, report) else {
            return;
        };
        let own: Vec<&RunProgress> = runs
            .iter()
            .filter(|run| run.kind == RunKind::Clear && request_of_run(run) == Some(request.id))
            .collect();
        if request.taken_at.is_some() {
            if !own.is_empty() && own.iter().all(|run| run.step == RunStep::Ended) {
                let result = request_result(&own);
                store_failed(report, env.store.finish_clear(request.id, &result));
            }
            continue;
        }
        if runs
            .iter()
            .any(|run| run.kind == RunKind::Clear && run.step != RunStep::Ended)
        {
            continue;
        }
        let covered = cover(env, &request, &runs, report);
        // A store error reading the covering request ends the take: nothing
        // is started on a store that just failed.
        if report.stop.is_some() {
            return;
        }
        if covered {
            continue;
        }
        let listed: Vec<i64> = request
            .listed
            .repositories
            .iter()
            .flat_map(|listed| &listed.clears)
            .filter(|(part, _)| *part == ClearPart::Run)
            .map(|(_, run)| *run)
            .collect();
        let waits = runs.iter().any(|run| {
            run.kind != RunKind::Clear
                && run.step != RunStep::Ended
                && !listed.contains(&run.run)
                && env
                    .config
                    .repositories
                    .iter()
                    .any(|entry| entry.url == run.source)
        });
        if waits {
            continue;
        }
        let sources: Vec<_> = request
            .listed
            .repositories
            .iter()
            .filter(|listed| !listed.clears.is_empty())
            .map(|listed| listed.repository.clone())
            .collect();
        if sources.is_empty() {
            if store_failed(report, env.store.finish_clear(request.id, NOTHING)).is_some() {
                let repository = first_repository(env, &request, report);
                report.events.push(EventKind::Cleared {
                    repository,
                    cleared: Vec::new(),
                    ticket: request.ticket.clone(),
                    request: request.id,
                    result: NOTHING.to_owned(),
                });
            }
            continue;
        }
        store_failed(
            report,
            env.store
                .start_clears(&request.ticket, request.id, &sources, env.clock.now()),
        );
    }
}

/// The name of the first repository `request` lists, for an event that says
/// a request was finished without a clear run of its own (an empty name when it
/// lists none).
fn first_repository(env: &RunEnv<'_>, request: &ClearRequest, report: &mut Report) -> String {
    request
        .listed
        .repositories
        .first()
        .map(|listed| name_for(env, &listed.repository, report))
        .unwrap_or_default()
}

/// Finishes `request` with the result of the clear that just ended on its
/// ticket, when that clear was of an earlier request, ended after this one was
/// made, and listed every part this one lists (K-10). No notice is written for
/// it: the covering request's was told (ruling 10-8).
fn cover(
    env: &RunEnv<'_>,
    request: &ClearRequest,
    runs: &[RunProgress],
    report: &mut Report,
) -> bool {
    let Some(latest) = runs
        .iter()
        .rfind(|run| run.kind == RunKind::Clear && run.step == RunStep::Ended)
    else {
        return false;
    };
    let Some(earlier) = request_of_run(latest).filter(|earlier| *earlier < request.id) else {
        return false;
    };
    if latest.updated_at < request.requested_at {
        return false;
    }
    let Some(Some(covering)) = store_failed(report, env.store.clear_request(earlier)) else {
        return false;
    };
    let covered = triples(&covering);
    if !triples(request).iter().all(|part| covered.contains(part)) {
        return false;
    }
    let of_request: Vec<&RunProgress> = runs
        .iter()
        .filter(|run| run.kind == RunKind::Clear && request_of_run(run) == Some(earlier))
        .collect();
    let result = request_result(&of_request);
    if store_failed(report, env.store.finish_clear(request.id, &result)).is_some() {
        let repository = first_repository(env, request, report);
        report.events.push(EventKind::Cleared {
            repository,
            cleared: Vec::new(),
            ticket: request.ticket.clone(),
            request: request.id,
            result,
        });
    }
    true
}

// -- the step ---------------------------------------------------------------

/// What a part came to.
enum Step {
    /// A write waits, or the repository does: the run stays at `clearing`.
    Wait,
    /// The part is finished with `result`; `changes` are made to the ticket's
    /// state in the same transaction that records it done, and each of
    /// `forget` is a subject to forget for every recipient.
    Done {
        result: String,
        changes: Vec<TicketChange>,
        forget: Vec<String>,
    },
}

impl Step {
    fn nothing() -> Self {
        Self::result(NOTHING)
    }

    fn result(result: &str) -> Self {
        Self::Done {
            result: result.to_owned(),
            changes: Vec::new(),
            forget: Vec::new(),
        }
    }
}

/// Why publishing a park's branch did not go on.
enum Stop {
    Wait,
    /// The part's result is this code and the park stays.
    Result(&'static str),
    /// A publication answered that the ticket is closed or the published
    /// branch is gone: the ticket parks with that reason (K-12), the part's
    /// result is that code.
    Repark(&'static str),
}

/// A clear run's step (K-10): each part still listed, in order, recorded done
/// as it finishes.
pub(in super::super) fn clearing(env: &mut RunEnv<'_>, run: &RunProgress, report: &mut Report) {
    crash!(report.step(RunStep::Clearing));
    if run.step != RunStep::Clearing {
        return;
    }
    let repo = repo_of(env, &run.source);
    let listed = env
        .config
        .repositories
        .iter()
        .any(|entry| entry.url == run.source);
    if run.owed.iter().any(|owed| owed.paid_at.is_none()) {
        // A clear run whose repository was delisted across a restart, with a
        // write owed, waits as every run of a delisted repository does.
        if repo.is_none() && !listed {
            not_listed(report, run);
        }
        return;
    }
    // A repository `factory.toml` lists and the tick skips is Cycle 06's.
    if repo.is_none() && listed {
        return;
    }
    let Some(RunAction::Clear {
        request,
        mut done,
        result,
    }) = run.action.clone()
    else {
        return;
    };
    let Some(Some(asked)) = store_failed(report, env.store.clear_request(request)) else {
        return;
    };
    let parts: Vec<(ClearPart, i64)> = asked
        .listed
        .repositories
        .iter()
        .find(|listed| listed.repository == run.source)
        .map(|listed| listed.clears.clone())
        .unwrap_or_default();
    let mut result = result;
    // The parts this run cleared: those finished at an earlier tick count
    // when the result so far is `cleared`.
    let mut cleared: Vec<ClearPart> = if result.as_deref() == Some(CLEARED) {
        done.clone()
    } else {
        Vec::new()
    };
    let Some(state) = store_failed(report, env.store.ticket_state(&run.source, &run.ticket)) else {
        return;
    };
    // A forget a crash lost is made again: each part done whose mark the
    // store no longer holds for its run (idempotent).
    for (part, listed_run) in &parts {
        if done.contains(part) && mark_of(&state, *part) != Some(*listed_run) {
            for subject in subjects(env, run, *part, *listed_run, report) {
                report.told.push(Voiced::Forget(subject));
            }
        }
    }
    // A store error in the replay above stops the run before any part.
    if report.stop.is_some() {
        return;
    }
    for kind in ClearPart::ALL {
        let entries: Vec<i64> = parts
            .iter()
            .filter(|(part, _)| *part == kind)
            .map(|(_, listed_run)| *listed_run)
            .collect();
        if entries.is_empty() || done.contains(&kind) {
            continue;
        }
        for (index, listed_run) in entries.iter().enumerate() {
            let step = match kind {
                ClearPart::Flag => flag(env, run, repo, *listed_run, report),
                ClearPart::Park => park(env, run, repo, *listed_run, report),
                ClearPart::Stuck => stuck(env, run, repo, *listed_run, report),
                ClearPart::Run => waiting_run(env, run, repo, *listed_run, report),
            };
            // A store error in a part, whatever it came to, stops the run
            // where it is: the part is not recorded, and the run not ended.
            if report.stop.is_some() {
                return;
            }
            let Step::Done {
                result: part_result,
                changes,
                forget,
            } = step
            else {
                return;
            };
            let results: Vec<&str> = result
                .iter()
                .map(String::as_str)
                .chain([part_result.as_str()])
                .collect();
            let accumulated = combine(&results).to_owned();
            if part_result == CLEARED && !cleared.contains(&kind) {
                cleared.push(kind);
            }
            result = Some(accumulated);
            if index + 1 == entries.len() {
                done.push(kind);
            }
            let advanced = env.store.advance(
                run.run,
                RunStep::Clearing,
                env.clock.now(),
                &StepChange {
                    action: Some(RunAction::Clear {
                        request,
                        done: done.clone(),
                        result: result.clone(),
                    }),
                    ticket: changes,
                    ..StepChange::default()
                },
            );
            if store_failed(report, advanced).is_none() {
                return;
            }
            for subject in forget {
                report.told.push(Voiced::Forget(subject));
            }
        }
    }
    if report.stop.is_some() {
        return;
    }
    cleared.sort_by_key(|part| ClearPart::ALL.iter().position(|other| other == part));
    end(env, run, request, done, cleared, result, report);
}

/// Every part is done: the run ends with outcome `cleared` and, when its
/// result is neither `cleared` nor `nothing_to_clear`, owes the operator one
/// `clear:` notice; the request is finished when this was its last run.
fn end(
    env: &mut RunEnv<'_>,
    run: &RunProgress,
    request: i64,
    done: Vec<ClearPart>,
    cleared: Vec<ClearPart>,
    result: Option<String>,
    report: &mut Report,
) {
    let result = result.unwrap_or_else(|| NOTHING.to_owned());
    let name = name_for(env, &run.source, report);
    if report.stop.is_some() {
        return;
    }
    let now = env.clock.now();
    let notices = if result == CLEARED || result == NOTHING {
        Vec::new()
    } else {
        vec![OwedNotice {
            subject: format!("clear:{name}:{}:{request}", run.ticket),
            source: run.source.clone(),
            ticket: run.ticket.clone(),
            audience: Audience::Operator,
            reason: result.clone(),
            detail: Some(format!(
                "a clear of {} in {name} ended: {result}",
                run.ticket
            )),
            created_at: now,
        }]
    };
    let advanced = env.store.advance(
        run.run,
        RunStep::Ended,
        now,
        &StepChange {
            outcome: Some(RunOutcome::Cleared),
            action: Some(RunAction::Clear {
                request,
                done,
                result: Some(result.clone()),
            }),
            notices,
            ..rails::ended_as(RunEnded::NotStarted)
        },
    );
    if store_failed(report, advanced).is_none() {
        return;
    }
    if result == CLEARED {
        // Every part is cleared: what the ticket's runs waited for is over
        // (R-37), under every name the repository was told by.
        for name in names(env, &run.source, report) {
            report
                .told
                .push(Voiced::Forget(format!("run:{name}:{}", run.ticket)));
        }
    }
    report.events.push(EventKind::Cleared {
        repository: name,
        cleared,
        ticket: run.ticket.clone(),
        request,
        result: result.clone(),
    });
    // The request is finished by the run that ends last.
    let Some(runs) = runs_of(env, &run.ticket, report) else {
        return;
    };
    let of_request: Vec<&RunProgress> = runs
        .iter()
        .filter(|other| other.kind == RunKind::Clear && request_of_run(other) == Some(request))
        .collect();
    if of_request.iter().all(|other| other.step == RunStep::Ended) {
        store_failed(
            report,
            env.store
                .finish_clear(request, &request_result(&of_request)),
        );
    }
}

// -- names and marks --------------------------------------------------------

/// The name a repository is told by: its `factory.toml` entry's, else the one
/// it was registered under, else the last segment of its URL. A store that
/// cannot be read stops the tick (the caller waits) and gives the URL's.
fn name_for(
    env: &RunEnv<'_>,
    source: &crate::factory::RepositoryUrl,
    report: &mut Report,
) -> String {
    if let Some(entry) = env
        .config
        .repositories
        .iter()
        .find(|entry| entry.url == *source)
    {
        return entry.name.clone();
    }
    match store_failed(report, env.store.repository(source)) {
        Some(Some(registered)) => registered.name,
        _ => name_of(source),
    }
}

/// Every name a notice about `source` may have been told under: the entry's or
/// the registered one, and the URL's last segment (`not_listed` uses it).
fn names(
    env: &RunEnv<'_>,
    source: &crate::factory::RepositoryUrl,
    report: &mut Report,
) -> Vec<String> {
    let mut names = vec![name_for(env, source, report)];
    let url = name_of(source);
    if !names.contains(&url) {
        names.push(url);
    }
    names
}

fn subjects(
    env: &RunEnv<'_>,
    run: &RunProgress,
    part: ClearPart,
    listed_run: i64,
    report: &mut Report,
) -> Vec<String> {
    let kind = match part {
        ClearPart::Flag => "flag",
        ClearPart::Park => "park",
        ClearPart::Stuck => "stuck",
        ClearPart::Run => return Vec::new(),
    };
    names(env, &run.source, report)
        .into_iter()
        .map(|name| format!("{kind}:{name}:{}:{listed_run}", run.ticket))
        .collect()
}

fn mark_of(state: &Option<TicketStateRecord>, part: ClearPart) -> Option<i64> {
    let state = state.as_ref()?;
    match part {
        ClearPart::Flag => marked_run(state.flagged.as_deref()),
        ClearPart::Park => marked_run(state.parked.as_deref()),
        ClearPart::Stuck => marked_run(state.stuck.as_deref()),
        ClearPart::Run => None,
    }
}

// -- the clone and the run's refs -------------------------------------------

/// The clone of `source`: a listed repository's root, else the root the store
/// registered it with, else `clones/<registered name>`. A store that cannot be
/// read stops the tick (`report.stop`) and finds none.
fn open_clone(
    env: &RunEnv<'_>,
    source: &crate::factory::RepositoryUrl,
    report: &mut Report,
) -> Option<Repository> {
    if let Some(repo) = repo_of(env, source) {
        return Repository::open(&repo.root).ok();
    }
    let registered = store_failed(report, env.store.repository(source))??;
    Repository::open(&registered.root)
        .or_else(|_| {
            let listed = env
                .config
                .repositories
                .iter()
                .find(|entry| entry.name == registered.name);
            Repository::open(listed.map_or_else(
                || env.directory.join("clones").join(&registered.name),
                |entry| entry.clone_path(env.directory),
            ))
        })
        .ok()
}

/// Deletes the refs of run `doomed` in the repository's clone (idempotent).
/// A listed repository's clone that cannot be read waits; a delisted one that
/// cannot be found has no refs the store can say where to find; a store that
/// cannot say where waits.
fn delete_refs(
    env: &RunEnv<'_>,
    run: &RunProgress,
    repo: Option<&Repo>,
    doomed: i64,
    report: &mut Report,
) -> bool {
    let clone = open_clone(env, &run.source, report);
    if report.stop.is_some() {
        return false;
    }
    let deleted = clone.as_ref().map_or(Ok(()), |clone| {
        delete_run_refs(clone, doomed).map_err(|_| ())
    });
    match (repo, clone.is_some(), deleted) {
        (Some(repo), false, _) | (Some(repo), _, Err(())) => {
            waits_on(report, repo, &run.ticket, "repository_unreadable");
            false
        }
        _ => true,
    }
}

// -- the parts --------------------------------------------------------------

fn flag(
    env: &mut RunEnv<'_>,
    run: &RunProgress,
    repo: Option<&Repo>,
    listed_run: i64,
    report: &mut Report,
) -> Step {
    let Some(state) = store_failed(report, env.store.ticket_state(&run.source, &run.ticket)) else {
        return Step::Wait;
    };
    if mark_of(&state, ClearPart::Flag) != Some(listed_run) {
        return Step::nothing();
    }
    if !delete_refs(env, run, repo, listed_run, report) {
        return Step::Wait;
    }
    Step::Done {
        result: CLEARED.to_owned(),
        changes: vec![TicketChange::Unflag],
        forget: subjects(env, run, ClearPart::Flag, listed_run, report),
    }
}

fn stuck(
    env: &mut RunEnv<'_>,
    run: &RunProgress,
    repo: Option<&Repo>,
    listed_run: i64,
    report: &mut Report,
) -> Step {
    let Some(state) = store_failed(report, env.store.ticket_state(&run.source, &run.ticket)) else {
        return Step::Wait;
    };
    if mark_of(&state, ClearPart::Stuck) != Some(listed_run) {
        return Step::nothing();
    }
    // The ticket's runs are counted from the one after its latest (K-10).
    let Some(runs) = store_failed(report, env.store.ticket_runs(&run.source, &run.ticket, 50))
    else {
        return Step::Wait;
    };
    let counted_after = runs
        .iter()
        .filter(|other| other.kind != RunKind::Clear && other.run < run.run)
        .map(|other| other.run)
        .max()
        .unwrap_or(0);
    if repo.is_none() && !delete_refs(env, run, repo, listed_run, report) {
        return Step::Wait;
    }
    Step::Done {
        result: CLEARED.to_owned(),
        changes: vec![TicketChange::Unstick { counted_after }],
        forget: subjects(env, run, ClearPart::Stuck, listed_run, report),
    }
}

fn branch(ticket: &ItemId) -> String {
    format!("refs/heads/manyhands/ticket/{ticket}")
}

fn park(
    env: &mut RunEnv<'_>,
    run: &RunProgress,
    repo: Option<&Repo>,
    listed_run: i64,
    report: &mut Report,
) -> Step {
    let Some(state) = store_failed(report, env.store.ticket_state(&run.source, &run.ticket)) else {
        return Step::Wait;
    };
    if mark_of(&state, ClearPart::Park) != Some(listed_run) {
        return Step::nothing();
    }
    let reason = state
        .and_then(|state| state.parked)
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .and_then(|parked| parked["reason"].as_str().map(str::to_owned))
        .unwrap_or_default();
    let forget = subjects(env, run, ClearPart::Park, listed_run, report);
    let cleared = |forget: Vec<String>| Step::Done {
        result: CLEARED.to_owned(),
        changes: vec![TicketChange::Unpark],
        forget,
    };
    // A park whose ticket was closed or whose branch a person deleted, and any
    // park of a repository no longer listed, is cleared in the store only
    // (decision 7, R-32).
    let Some(repo) = repo else {
        return if delete_refs(env, run, None, listed_run, report) {
            cleared(forget)
        } else {
            Step::Wait
        };
    };
    if reason == "ticket_closed" || reason == "remote_branch_deleted" {
        return if delete_refs(env, run, Some(repo), listed_run, report) {
            cleared(forget)
        } else {
            Step::Wait
        };
    }

    // A conflict: the operator's resolution is in the ticket's worktree.
    let ticket = &run.ticket;
    // A resolution recorded by this clear run (not an earlier one's) says the
    // worktree was judged and the branch brought in: a restart goes on from
    // its publication (R-23).
    let trusted = store_failed(
        report,
        env.store.park_resolution(&run.source, ticket, listed_run),
    )
    .flatten()
    .filter(|(_, at)| *at >= run.began_at);
    if trusted.is_none() {
        #[cfg(test)]
        super::calls::record(super::calls::Call::ParkReady { run: run.run });
        let kept = store_failed(report, env.store.run_progress(listed_run))
            .flatten()
            .and_then(|parked| parked.pass)
            .and_then(|pass| pass.refs.get(&branch(ticket)).copied());
        let worktree = repo
            .root
            .join(".manyhands/worktrees")
            .join(ticket.to_string());
        if report.stop.is_some() {
            return Step::Wait;
        }
        if !park_ready(&worktree, ticket, kept) {
            return Step::result("park_unresolved");
        }
        // What is published is the clone's own branch: it must hold the kept
        // tip, whatever the worktree holds (decision 7).
        if let Some(kept) = kept
            && !branch_holds(repo, ticket, kept)
        {
            return Step::result("park_unresolved");
        }
        if !poll_run(env, repo, ticket, report) {
            return Step::Wait;
        }
        match bring_in(env, run, repo, ticket, None, report) {
            Brought::Done => {}
            Brought::Conflict(_) => return Step::result("conflict"),
            Brought::Waits => return Step::Wait,
        }
        let Some(tip) = Repository::open(&repo.root)
            .ok()
            .and_then(|git| git.refname_to_id(&branch(ticket)).ok())
        else {
            waits_on(report, repo, ticket, "repository_unreadable");
            return Step::Wait;
        };
        let recorded =
            env.store
                .resolve_park(&run.source, ticket, listed_run, tip, env.clock.now());
        if store_failed(report, recorded).is_none() {
            return Step::Wait;
        }
    }
    match publish_and_remove_the_record(env, run, repo, report) {
        Ok(()) => {}
        Err(Stop::Wait) => return Step::Wait,
        Err(Stop::Result(code)) => return Step::result(code),
        Err(Stop::Repark(code)) => {
            return Step::Done {
                result: code.to_owned(),
                changes: vec![TicketChange::Park(TicketPark {
                    run: listed_run,
                    reason: code.to_owned(),
                    path: None,
                })],
                forget: Vec::new(),
            };
        }
    }
    if !delete_refs(env, run, Some(repo), listed_run, report) {
        return Step::Wait;
    }
    cleared(forget)
}

/// A publication's answers (K-12) as a part sees them.
fn published(
    env: &mut RunEnv<'_>,
    run: &RunProgress,
    repo: &Repo,
    report: &mut Report,
) -> Result<(), Stop> {
    match publish(env, run, repo, &run.ticket, report) {
        Published::Done => Ok(()),
        Published::Conflict(_) => Err(Stop::Result("conflict")),
        Published::Waits => Err(Stop::Wait),
        Published::Closed => Err(Stop::Repark("ticket_closed")),
        Published::Deleted => Err(Stop::Repark("remote_branch_deleted")),
    }
}

/// Whether the clone's branch of `ticket` is at `kept` or holds it.
fn branch_holds(repo: &Repo, ticket: &ItemId, kept: Oid) -> bool {
    Repository::open(&repo.root)
        .ok()
        .and_then(|git| {
            let tip = git.refname_to_id(&branch(ticket)).ok()?;
            Some(tip == kept || git.graph_descendant_of(tip, kept).unwrap_or(false))
        })
        .unwrap_or(false)
}

/// Whether the ticket's file at the clone's branch tip names any worker.
fn has_a_record(repo: &Repo, ticket: &ItemId) -> Option<bool> {
    let git = Repository::open(&repo.root).ok()?;
    Some(
        file_at(&git, &branch(ticket), &ticket_path(ticket))
            .and_then(|text| parse_ticket(ticket, &text))
            .is_some_and(|file| ticket_fields(&file).worker.is_some()),
    )
}

/// The resolution's publication, the removal of the ticket's worker record and
/// that removal's publication (decision 7, Cycle 06b's obligation 2).
fn publish_and_remove_the_record(
    env: &mut RunEnv<'_>,
    run: &RunProgress,
    repo: &Repo,
    report: &mut Report,
) -> Result<(), Stop> {
    published(env, run, repo, report)?;
    match has_a_record(repo, &run.ticket) {
        None => {
            waits_on(report, repo, &run.ticket, "repository_unreadable");
            return Err(Stop::Wait);
        }
        Some(false) => return Ok(()),
        Some(true) => {}
    }
    match clear_record(env, run, repo, report) {
        Recorded::Done => {}
        Recorded::Closed => return Err(Stop::Repark("ticket_closed")),
        Recorded::Waits => return Err(Stop::Wait),
    }
    published(env, run, repo, report)
}

/// A run that waits for a person (Cycle 06b's obligation 8).
fn waiting_run(
    env: &mut RunEnv<'_>,
    run: &RunProgress,
    repo: Option<&Repo>,
    listed_run: i64,
    report: &mut Report,
) -> Step {
    // A store error leaves the part to wait; only a run the store does not
    // hold is nothing to clear.
    let waiting = match store_failed(report, env.store.run_progress(listed_run)) {
        None => return Step::Wait,
        Some(None) => return Step::nothing(),
        Some(Some(waiting)) => waiting,
    };
    // A run this clear ended before a restart goes on with its writes.
    // ... and only one this clear run ended: a run an earlier request's clear
    // ended, before this run began, may have been taken by a new holder.
    let by_the_clear = waiting.step == RunStep::Ended
        && waiting.ended == Some(RunEnded::Failed("cleared".to_owned()))
        && waiting.updated_at >= run.began_at;
    let still_so = waiting.kind != RunKind::Clear
        && waiting.step != RunStep::Ended
        && waiting.owed.iter().all(|owed| owed.paid_at.is_some())
        && (repo.is_none() || (waiting.step == RunStep::Returned && waiting.pack_owed));
    if !by_the_clear && !still_so {
        return Step::nothing();
    }
    // The run is ended first, in one transaction with the release of its hold,
    // so that it cannot move on while a write of the clear waits (ruling
    // 10-4). It keeps what it had reached the host as.
    if !by_the_clear {
        let advanced = env.store.advance(
            listed_run,
            RunStep::Ended,
            env.clock.now(),
            &StepChange {
                ended: Some(RunEnded::Failed("cleared".to_owned())),
                outcome: Some(RunOutcome::NoChange),
                pack_owed: Some(false),
                ticket: vec![TicketChange::Release],
                ..StepChange::default()
            },
        );
        if store_failed(report, advanced).is_none() {
            return Step::Wait;
        }
        ended(env, listed_run, report);
    }
    if !delete_refs(env, run, repo, listed_run, report) {
        return Step::Wait;
    }
    let Some(repo) = repo else {
        return Step::result(CLEARED);
    };
    // The worker's record is removed and published when there is one to
    // remove, or the branch holds something its published copy lacks, as
    // letting go does.
    let Ok(git) = Repository::open(&repo.root) else {
        waits_on(report, repo, &run.ticket, "repository_unreadable");
        return Step::Wait;
    };
    let ahead = git.refname_to_id(&branch(&run.ticket)).is_ok()
        && git
            .refname_to_id(&repo.published_branch(&run.ticket))
            .is_ok()
        && !nothing_to_publish(&git, repo, &run.ticket);
    drop(git);
    if has_a_record(repo, &run.ticket) == Some(true) || ahead {
        match bring_in(env, run, repo, &run.ticket, None, report) {
            Brought::Done => {}
            // The record is left, as letting go leaves it.
            Brought::Conflict(_) => return Step::result("conflict"),
            Brought::Waits => return Step::Wait,
        }
        if has_a_record(repo, &run.ticket) == Some(true) {
            match clear_record(env, run, repo, report) {
                Recorded::Done => {}
                Recorded::Closed => return Step::result("ticket_closed"),
                Recorded::Waits => return Step::Wait,
            }
        }
        match published(env, run, repo, report) {
            Ok(()) => {}
            Err(Stop::Wait) => return Step::Wait,
            Err(Stop::Result(code) | Stop::Repark(code)) => return Step::result(code),
        }
    }
    Step::result(CLEARED)
}

// -- the park's worktree ----------------------------------------------------

/// Whether the park's worktree is ready to clear (R-25, decision 7): it opens;
/// no merge or other operation is in progress; it is on the ticket's branch;
/// the index has no conflict; no status entry is left but ignored files; and,
/// when the run kept a tip, the branch holds it (a park made before a run has
/// none, and the worktree alone is judged).
pub(in super::super) fn park_ready(worktree: &Path, ticket: &ItemId, kept: Option<Oid>) -> bool {
    let Ok(git) = Repository::open(worktree) else {
        return false;
    };
    if git.state() != RepositoryState::Clean {
        return false;
    }
    let branch = branch(ticket);
    let on_the_branch = git
        .find_reference("HEAD")
        .is_ok_and(|head| head.symbolic_target() == Some(branch.as_str()));
    if !on_the_branch || git.index().map_or(true, |index| index.has_conflicts()) {
        return false;
    }
    let mut options = StatusOptions::new();
    options
        .include_untracked(true)
        .recurse_untracked_dirs(true)
        .include_ignored(false);
    if !git
        .statuses(Some(&mut options))
        .is_ok_and(|statuses| statuses.is_empty())
    {
        return false;
    }
    let Some(kept) = kept else {
        return true;
    };
    git.refname_to_id(&branch)
        .is_ok_and(|tip| tip == kept || git.graph_descendant_of(tip, kept).unwrap_or(false))
}
