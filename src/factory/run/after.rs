//! After a run (K-11, K-12, K-14, design Part G's rows `running`, `returned`,
//! `refused` and `letting_go`): reading what the worker returned, the guard,
//! the pass or the flag, and letting go of the ticket.
//!
//! Nothing here depends on GPUI.

use std::collections::BTreeSet;

use git2::{Oid, Repository};

use super::super::dispatcher::EventKind;
use super::super::rails;
use super::super::{
    ActionResult, ExchangeBounds, ExchangeFailure, FactoryIdentity, FlagSubject, GuardInput,
    GuardPass, GuardReason, GuardRefusal, GuardSubject, HomePlan, HostFailure, OwedKind,
    PassRecords, RunAction, RunEnd, RunEnded, RunKind, RunOutcome, RunProgress, RunRequest,
    RunStep, RunWindow, StepChange, TicketChange, TicketFlag, TicketStuck, WorkerFolders,
    index_returned, read_returned,
};
use super::{
    Brought, Candidacy, Flow, Published, Recorded, Repo, Report, RunEnv, bring_in, candidacy,
    ended, file_at, forgets_the_waits, letting_go, nothing_to_publish, parse_ticket, passed,
    poll_run, publish, repo_of, send_record, store_failed, ticket_path, waits_on,
    worker_record_arguments,
};
use crate::canonical::{ItemId, ticket_fields};
use crate::repository::{ClosureFilter, OperationId, TicketFilter, TicketOrder};

/// The guard, which only this function calls (R-20); under test it counts its
/// calls.
fn check(repository: &Repository, input: &GuardInput<'_>) -> Result<GuardPass, GuardRefusal> {
    #[cfg(test)]
    super::calls::record_guard();
    super::super::guard(repository, input)
}

/// The folders of a worker's exchange.
fn folders_of(env: &RunEnv<'_>, worker: &str) -> WorkerFolders {
    WorkerFolders {
        input: env.directory.join("exchange").join(worker).join("in"),
        output: env.directory.join("exchange").join(worker).join("out"),
        work: env.directory.join("workers").join(worker),
    }
}

/// What a host is asked for a run again after a restart or a failure: the
/// run's own identity and place; the prompt is not needed to pack out. The
/// harness and model are the agent's definition now, when it is still defined
/// for the repository.
fn request_of(env: &RunEnv<'_>, run: &RunProgress, repo: &Repo) -> RunRequest {
    let definition = env
        .serving
        .serves
        .get(&run.agent)
        .and_then(|served| served.iter().find(|(name, _)| *name == repo.name))
        .map(|(_, definition)| definition);
    RunRequest {
        run: run.run,
        worker: run.worker.clone(),
        identity: FactoryIdentity::worker(&run.worker),
        folders: folders_of(env, &run.worker),
        ticket: run.ticket.clone(),
        primary: repo.primary.clone(),
        prompt: String::new(),
        harness: definition
            .map(|found| found.harness.clone())
            .unwrap_or_default(),
        model: definition.and_then(|found| found.model.clone()),
        home: HomePlan::default(),
    }
}

pub(super) fn reload(env: &RunEnv<'_>, run: i64, report: &mut Report) -> Option<RunProgress> {
    store_failed(report, env.store.run_progress(run)).flatten()
}

// -- running ----------------------------------------------------------------

/// The `running` row: when the host reports the run's end, the run is
/// `returned` with it; after a failure the host is asked to pack out what the
/// worker's clone holds (K-11), and the results are then read. A run with no
/// live handle was ended with the dispatcher: [`interrupted`].
pub(super) fn running(env: &mut RunEnv<'_>, run: &RunProgress, repo: &Repo, report: &mut Report) {
    crash!(report.step(RunStep::Running));
    // A run with no live handle was ended with the dispatcher (K-13).
    let Some(at) = env.live.iter().position(|(id, _)| *id == run.run) else {
        interrupted(env, run, repo, report);
        return;
    };
    let Some(end) = env.live[at].1.finished() else {
        // Still running: it may have gone on as long as it is let (K-8).
        rails::time_out(env, run, report);
        return;
    };
    // The handle stays until the step is written: a failed write must not
    // lose the host's end (it answers the same at every asking).
    let now = env.clock.now();
    let mut refused = None;
    let (reported, packed) = match end {
        RunEnd::Exited(status) => (RunEnded::Exited(status), Ok(())),
        RunEnd::RateLimited => (RunEnded::RateLimited, Ok(())),
        RunEnd::LoginRefused => {
            refused = env.live[at].1.refused_harness();
            (RunEnded::LoginRefused, Ok(()))
        }
        RunEnd::Failed(failure) => {
            let request = request_of(env, run, repo);
            (
                RunEnded::Failed(failure.code().to_owned()),
                env.host.pack_out(&request),
            )
        }
    };
    // The ending the dispatcher gave the run is its end, whatever the host
    // reports, unless the host reports the rate limit or an end that did not
    // reach the host, which is kept (R-17, `recorded_end`).
    let ended = rails::recorded_end(run, reported);
    let Some(written) = store_failed(
        report,
        rails::ends(env, run, ended, false, refused.as_deref(), now),
    ) else {
        return;
    };
    let change = StepChange {
        window_ended: Some(now),
        ..written.change.clone()
    };
    match packed {
        Ok(()) => {
            let advanced = env.store.advance(run.run, RunStep::Returned, now, &change);
            if store_failed(report, advanced).is_none() {
                return;
            }
            written.said(report);
            env.live.retain(|(id, _)| *id != run.run);
        }
        // The host never prepared the clone: it holds nothing of the run.
        Err(HostFailure::NotThisRun) => {
            let advanced = env.store.advance(
                run.run,
                RunStep::LettingGo,
                now,
                &StepChange {
                    outcome: Some(RunOutcome::NoChange),
                    ..change
                },
            );
            if store_failed(report, advanced).is_some() {
                written.said(report);
                env.live.retain(|(id, _)| *id != run.run);
                letting_go(env, run.run, report);
            }
            return;
        }
        Err(failure) => {
            let advanced = env.store.advance(
                run.run,
                RunStep::Returned,
                now,
                &StepChange {
                    pack_owed: Some(true),
                    ..change
                },
            );
            if store_failed(report, advanced).is_some() {
                written.said(report);
                env.live.retain(|(id, _)| *id != run.run);
                waits_on(report, repo, &run.ticket, failure.code());
            }
            return;
        }
    }
    if let Some(progress) = reload(env, run.run, report) {
        returned(env, &progress, repo, report);
    }
}

/// A run at `started` or `running` that no live handle belongs to was ended
/// with the dispatcher that started it (K-13, Part H, rulings 11-1 and 11-2):
/// the host is never started again for it, but asked to pack out whatever the
/// worker's clone holds. `not_this_run` (the clone was never prepared for the
/// run) ends the run `failed:not_this_run` with outcome `no_change`, as it does
/// live; any other failure leaves the run at `returned` with the pack out owed,
/// as after a failure (K-11); a run packed out continues at `returned` with the
/// end `interrupted`, and its work is checked.
pub(super) fn interrupted(
    env: &mut RunEnv<'_>,
    run: &RunProgress,
    repo: &Repo,
    report: &mut Report,
) {
    let request = request_of(env, run, repo);
    let now = env.clock.now();
    // A run the dispatcher was ending ends as it was ended (K-13), and a run
    // that reached the host forgets the `worker:` subject as any does (K-8).
    let Some(written) = store_failed(
        report,
        rails::ends(env, run, rails::ended_at_restart(run), false, None, now),
    ) else {
        return;
    };
    let change = StepChange {
        window_ended: Some(now),
        ..written.change.clone()
    };
    match env.host.pack_out(&request) {
        Ok(()) => {
            let advanced = env.store.advance(run.run, RunStep::Returned, now, &change);
            if store_failed(report, advanced).is_some() {
                written.said(report);
                if let Some(progress) = reload(env, run.run, report) {
                    returned(env, &progress, repo, report);
                }
            }
        }
        Err(HostFailure::NotThisRun) => {
            let advanced = env.store.advance(
                run.run,
                RunStep::LettingGo,
                now,
                &StepChange {
                    outcome: Some(RunOutcome::NoChange),
                    ..StepChange {
                        window_ended: Some(now),
                        ..rails::ended_as(RunEnded::Failed(
                            HostFailure::NotThisRun.code().to_owned(),
                        ))
                    }
                },
            );
            if store_failed(report, advanced).is_some() {
                letting_go(env, run.run, report);
            }
        }
        // The end is left unset until the host answers: a clone that was never
        // prepared must not end as a run whose harness ran (ruling 5-1).
        Err(failure) => {
            let advanced = env.store.advance(
                run.run,
                RunStep::Returned,
                now,
                &StepChange {
                    pack_owed: Some(true),
                    ended: None,
                    reached_host: None,
                    ..change
                },
            );
            if store_failed(report, advanced).is_some() {
                waits_on(report, repo, &run.ticket, failure.code());
            }
        }
    }
}

// -- returned ---------------------------------------------------------------

/// The comment files `ticket` holds in the commit `tip`.
fn comments_at(git: &Repository, tip: Oid, ticket: &ItemId) -> BTreeSet<ItemId> {
    let folder = format!(".manyhands/comments/{ticket}");
    let Ok(tree) = git.find_commit(tip).and_then(|commit| commit.tree()) else {
        return BTreeSet::new();
    };
    let Ok(entry) = tree.get_path(std::path::Path::new(&folder)) else {
        return BTreeSet::new();
    };
    let Ok(folder) = git.find_tree(entry.id()) else {
        return BTreeSet::new();
    };
    folder
        .iter()
        .filter_map(|entry| {
            entry
                .name()
                .and_then(|name| name.strip_suffix(".md"))
                .and_then(|id| id.parse().ok())
        })
        .collect()
}

/// The comment IDs a run's pass adds (R-13): for its ticket those at the
/// ticket branch's tip and not at the given one, for each new ticket every
/// one at its tip.
fn comment_ids(
    git: &Repository,
    run: &RunProgress,
    pass: &GuardPass,
) -> Vec<(ItemId, Vec<ItemId>)> {
    let branch = Repo::branch(&run.ticket);
    let mut found = Vec::new();
    if let Some(tip) = pass.refs.get(&branch) {
        let given = run
            .given
            .as_ref()
            .and_then(|given| given.get(&branch))
            .map(|given| comments_at(git, *given, &run.ticket))
            .unwrap_or_default();
        let added: Vec<ItemId> = comments_at(git, *tip, &run.ticket)
            .difference(&given)
            .cloned()
            .collect();
        found.push((run.ticket.clone(), added));
    }
    for new in &pass.new_tickets {
        if let Some(tip) = pass.refs.get(&Repo::branch(new)) {
            found.push((
                new.clone(),
                comments_at(git, *tip, new).into_iter().collect(),
            ));
        }
    }
    found.retain(|(_, comments)| !comments.is_empty());
    found
}

/// The item IDs the guard treats as known (R-12): every ticket and document
/// the index lists after the last poll, closed ones included, and the new
/// tickets of every other run's persisted pass that is not yet published.
fn known_ids(
    env: &RunEnv<'_>,
    run: &RunProgress,
    repo: &Repo,
    report: &mut Report,
) -> Option<BTreeSet<ItemId>> {
    let resolved = env.service.resolve_repository(&repo.root).ok()?;
    let tickets = env
        .service
        .list_tickets_ordered(
            &resolved,
            &TicketFilter {
                closure: ClosureFilter::All,
                ..TicketFilter::default()
            },
            TicketOrder::Priority,
        )
        .ok()?;
    let documents = env.service.list_documents(&resolved).ok()?;
    let mut known: BTreeSet<ItemId> = tickets
        .items
        .iter()
        .chain(documents.items.iter())
        .filter_map(|item| item.id.as_deref().and_then(|id| id.parse().ok()))
        .collect();
    for other in store_failed(report, env.store.unended_runs())? {
        let unpublished = !matches!(
            other.step,
            RunStep::Published | RunStep::Parked | RunStep::Ended
        );
        if other.run != run.run
            && other.source == run.source
            && unpublished
            && let Some(pass) = &other.pass
        {
            known.extend(pass.new_tickets.iter().cloned());
        }
    }
    Some(known)
}

/// The flag's subject, as the store keeps it.
fn flag_subject(subject: &GuardSubject) -> Option<FlagSubject> {
    match subject {
        GuardSubject::Repository => None,
        GuardSubject::Ref(name) => Some(FlagSubject::Ref(name.clone())),
        GuardSubject::Commit(oid) => Some(FlagSubject::Commit(*oid)),
        GuardSubject::Object(oid) => Some(FlagSubject::Object(*oid)),
        GuardSubject::Path(path) => Some(FlagSubject::Path(path.clone())),
    }
}

/// Whether the guard's refusal is about the dispatcher's own clone, not about
/// what the run returned: the five clone-state reasons of R-26. Every other
/// refusal of the repository rule flags the ticket, `unreadable` included (an
/// I/O error in the clone flags too: a Known Limit of Cycle 06b).
fn is_the_clones(refusal: &GuardRefusal) -> bool {
    matches!(
        refusal.reason,
        GuardReason::Grafts
            | GuardReason::Shallow
            | GuardReason::ReplaceRefs
            | GuardReason::Alternates
            | GuardReason::CommitGraph
    )
}

/// The `returned` row: with a pack out owed, ask for it again; read and index
/// the exchange; judge the run with the guard, with the definitions in force;
/// and persist the pass or flag the ticket.
pub(super) fn returned(env: &mut RunEnv<'_>, run: &RunProgress, repo: &Repo, report: &mut Report) {
    crash!(report.step(RunStep::Returned));
    if run.pack_owed {
        // After a restart whose pack out failed the end is not known yet.
        let unset_end = run.ended.is_none();
        let request = request_of(env, run, repo);
        match env.host.pack_out(&request) {
            Ok(()) => {
                // A run packed out after a restart that could not ask at
                // first was interrupted, or ended as the dispatcher was
                // ending it (K-13), and reached the host: it forgets the
                // `worker:` subject (K-8).
                let written = if unset_end {
                    let end = rails::ended_at_restart(run);
                    let now = env.clock.now();
                    let Some(written) =
                        store_failed(report, rails::ends(env, run, end, false, None, now))
                    else {
                        return;
                    };
                    Some(written)
                } else {
                    None
                };
                let advanced = env.store.advance(
                    run.run,
                    RunStep::Returned,
                    env.clock.now(),
                    &StepChange {
                        pack_owed: Some(false),
                        ..written
                            .as_ref()
                            .map_or_else(StepChange::default, |written| written.change.clone())
                    },
                );
                if store_failed(report, advanced).is_none() {
                    return;
                }
                if let Some(written) = written {
                    written.said(report);
                }
            }
            Err(HostFailure::NotThisRun) => {
                let advanced = env.store.advance(
                    run.run,
                    RunStep::LettingGo,
                    env.clock.now(),
                    &StepChange {
                        pack_owed: Some(false),
                        outcome: Some(RunOutcome::NoChange),
                        ..if unset_end {
                            rails::ended_as(RunEnded::Failed(
                                HostFailure::NotThisRun.code().to_owned(),
                            ))
                        } else {
                            StepChange::default()
                        }
                    },
                );
                if store_failed(report, advanced).is_some() {
                    letting_go(env, run.run, report);
                }
                return;
            }
            Err(failure) => {
                waits_on(report, repo, &run.ticket, failure.code());
                return;
            }
        }
    }
    // The waits that do not depend on the pack are decided first (F-1), so
    // that a run which waits for them does not read and index its exchange at
    // every tick. The definitions in force now (R-11): a paused agent waits;
    // one no longer defined is flagged (R-32), after indexing, so that the
    // run's refs are kept.
    let definition = env
        .serving
        .serves
        .get(&run.agent)
        .and_then(|served| served.iter().find(|(name, _)| *name == repo.name))
        .map(|(_, definition)| definition);
    let mut inputs = None;
    if let Some(definition) = definition {
        // The workflow comes from the same read as the agent's definition
        // (step (3) of the tick): an earlier run's poll in this tick may have
        // fetched a workflow nobody approved.
        let Some(workflow) = env.workflows.get(&repo.name) else {
            waits_on(report, repo, &run.ticket, "workflow_missing");
            return;
        };
        let Some(known) = known_ids(env, run, repo, report) else {
            if report.stop.is_none() {
                waits_on(report, repo, &run.ticket, "index_unavailable");
            }
            return;
        };
        let (Some(given), Some(began)) = (&run.given, run.window_began) else {
            waits_on(report, repo, &run.ticket, "run_window_missing");
            return;
        };
        inputs = Some((definition, workflow, known, given, began));
    } else if env.serving.skipped.contains_key(&repo.name)
        || env
            .serving
            .paused
            .contains_key(&(run.agent.clone(), repo.name.clone()))
    {
        return;
    }
    #[cfg(test)]
    super::calls::record(super::calls::Call::ExchangeRead);
    let folders = folders_of(env, &run.worker);
    let read = match read_returned(&folders, ExchangeBounds::default()) {
        Ok(read) => read,
        Err(ExchangeFailure::Refused(refusal)) => {
            refuse(env, run, repo, "exchange", refusal.code(), None, report);
            return;
        }
        Err(ExchangeFailure::Local(_)) => {
            waits_on(report, repo, &run.ticket, "exchange_unavailable");
            return;
        }
    };
    let Ok(git) = Repository::open(&repo.root) else {
        waits_on(report, repo, &run.ticket, "repository_unreadable");
        return;
    };
    let refs = match index_returned(&git, &read, run.run) {
        Ok(refs) => refs,
        Err(ExchangeFailure::Refused(refusal)) => {
            refuse(env, run, repo, "exchange", refusal.code(), None, report);
            return;
        }
        Err(ExchangeFailure::Local(_)) => {
            waits_on(report, repo, &run.ticket, "exchange_unavailable");
            return;
        }
    };
    let Some((definition, workflow, known, given, began)) = inputs else {
        refuse(env, run, repo, "agent", "agent_gone", None, report);
        return;
    };
    let identity = FactoryIdentity::worker(&run.worker);
    let window = RunWindow {
        began,
        ended: run.window_ended.unwrap_or_else(|| env.clock.now()),
    };
    let judged = check(
        &git,
        &GuardInput {
            ticket: &run.ticket,
            remote: &repo.remote,
            primary: &repo.primary,
            given,
            returned: &refs,
            worker: &identity,
            run: window,
            workflow,
            agent: definition,
            known_ids: &known,
        },
    );
    crash!(report.at(super::crash::Where::AfterGuard));
    match judged {
        // A fault of the dispatcher's clone, not of the run: it waits.
        Err(refusal) if is_the_clones(&refusal) => {
            waits_on(report, repo, &run.ticket, refusal.reason.as_str());
        }
        Err(refusal) => {
            let rule = refusal
                .rule
                .number()
                .map_or_else(|| "repository".to_owned(), |number| number.to_string());
            refuse(
                env,
                run,
                repo,
                &rule,
                refusal.reason.as_str(),
                flag_subject(&refusal.subject),
                report,
            );
        }
        Ok(pass) => {
            let comments = comment_ids(&git, run, &pass);
            let records = PassRecords::of(&pass, comments);
            let advanced = env.store.advance(
                run.run,
                RunStep::Passed,
                env.clock.now(),
                &StepChange {
                    pass: Some(pass),
                    records: Some(records),
                    ..StepChange::default()
                },
            );
            // The pass is persisted, so the run goes on from it (K-11).
            if store_failed(report, advanced).is_some()
                && let Some(progress) = reload(env, run.run, report)
            {
                passed(env, &progress, repo, report);
            }
        }
    }
}

// -- refused ----------------------------------------------------------------

/// A refusal: the ticket is flagged with the rule, the reason and the subject,
/// the run's refs are kept, and nothing of the run is published. The run goes
/// on to its `refused` row.
fn refuse(
    env: &mut RunEnv<'_>,
    run: &RunProgress,
    repo: &Repo,
    rule: &str,
    reason: &str,
    subject: Option<FlagSubject>,
    report: &mut Report,
) {
    let advanced = env.store.advance(
        run.run,
        RunStep::Refused,
        env.clock.now(),
        &StepChange {
            ticket: vec![TicketChange::Flag(TicketFlag {
                run: run.run,
                rule: rule.to_owned(),
                reason: reason.to_owned(),
                subject,
            })],
            ..StepChange::default()
        },
    );
    if store_failed(report, advanced).is_some()
        && let Some(progress) = reload(env, run.run, report)
    {
        refused(env, &progress, repo, report);
    }
}

/// The `refused` row: `flagged` is printed (the notice is told by the tick, as
/// it tells every flag the store holds), and the run goes on to letting go
/// with the outcome `refused`.
pub(super) fn refused(env: &mut RunEnv<'_>, run: &RunProgress, repo: &Repo, report: &mut Report) {
    crash!(report.step(RunStep::Refused));
    let state = store_failed(report, env.store.ticket_state(&run.source, &run.ticket));
    if report.stop.is_some() {
        return;
    }
    let flag = state
        .flatten()
        .and_then(|state| state.flagged)
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok());
    if let Some(flag) = flag
        && let (Some(rule), Some(reason)) = (flag["rule"].as_str(), flag["reason"].as_str())
    {
        report.events.push(EventKind::Flagged {
            repository: repo.name.clone(),
            ticket: run.ticket.clone(),
            run: run.run,
            rule: rule.to_owned(),
            reason: reason.to_owned(),
        });
    }
    let advanced = env.store.advance(
        run.run,
        RunStep::LettingGo,
        env.clock.now(),
        &StepChange {
            outcome: Some(RunOutcome::Refused),
            ..StepChange::default()
        },
    );
    if store_failed(report, advanced).is_some() {
        letting_go(env, run.run, report);
    }
}

// -- letting go -------------------------------------------------------------

/// Whether the ticket is closed as far as anything the dispatcher can see
/// says: the published branch's file, the published primary's (where
/// `ticket close` leaves the closure) or the clone's own.
fn is_closed(git: &Repository, repo: &Repo, ticket: &ItemId) -> bool {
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

/// Whether the ticket's file at the clone's branch tip names the run's worker.
pub(super) fn names_the_worker(git: &Repository, ticket: &ItemId, worker: &str) -> bool {
    let identity = FactoryIdentity::worker(worker).text();
    file_at(git, &Repo::branch(ticket), &ticket_path(ticket))
        .and_then(|text| parse_ticket(ticket, &text))
        .is_some_and(|file| {
            ticket_fields(&file)
                .worker
                .is_some_and(|record| record.worker == identity)
        })
}

/// The run ends, its hold released and `let_go` printed; what a `release` run
/// ends with is written in the same step.
pub(super) fn release_hold(
    env: &mut RunEnv<'_>,
    run: &RunProgress,
    repo: &Repo,
    report: &mut Report,
) {
    release_with(env, run, repo, None, report);
}

/// [`release_hold`], marking the ticket stuck for `stuck` in the same
/// transaction when there is a reason (K-8): `stuck` is printed, and the
/// ticket is told to its person and the operator with the tick's other marks.
fn release_with(
    env: &mut RunEnv<'_>,
    run: &RunProgress,
    repo: &Repo,
    stuck: Option<&'static str>,
    report: &mut Report,
) {
    let mut change = if run.kind == RunKind::Release {
        // The end of a release run overwrites whatever it reached the host
        // with before (the migration gave an unended one 1).
        StepChange {
            outcome: Some(RunOutcome::Released),
            ..rails::ended_as(RunEnded::NotStarted)
        }
    } else {
        StepChange::default()
    };
    change.ticket.push(TicketChange::Release);
    if let Some(reason) = stuck {
        change.ticket.push(TicketChange::Stuck(TicketStuck {
            run: run.run,
            reason: reason.to_owned(),
        }));
    }
    let advanced = env
        .store
        .advance(run.run, RunStep::Ended, env.clock.now(), &change);
    if store_failed(report, advanced).is_none() {
        return;
    }
    if let Some(reason) = stuck {
        report.events.push(EventKind::Stuck {
            repository: repo.name.clone(),
            ticket: run.ticket.clone(),
            run: run.run,
            reason: reason.to_owned(),
        });
    }
    report.events.push(EventKind::LetGo {
        worker: run.worker.clone(),
        repository: repo.name.clone(),
        ticket: run.ticket.clone(),
    });
    forgets_the_waits(report, repo, &run.ticket);
    ended(env, run.run, report);
}

/// A ticket that is closed before a run: the run ends `not_started` and the
/// hold is released, with nothing written (K-12).
pub(super) fn closed_before_a_run(
    env: &mut RunEnv<'_>,
    run: &RunProgress,
    report: &mut Report,
) -> Flow {
    #[cfg(test)]
    super::calls::record(super::calls::Call::ReleasedClosed { run: run.run });
    let Some(repo) = repo_of(env, &run.source) else {
        return Flow::Over;
    };
    let advanced = env.store.advance(
        run.run,
        RunStep::Ended,
        env.clock.now(),
        &StepChange {
            outcome: Some(RunOutcome::NoChange),
            ticket: vec![TicketChange::Release],
            ..rails::ended_as(RunEnded::NotStarted)
        },
    );
    if store_failed(report, advanced).is_some() {
        report.events.push(EventKind::LetGo {
            worker: run.worker.clone(),
            repository: repo.name.clone(),
            ticket: run.ticket.clone(),
        });
        forgets_the_waits(report, repo, &run.ticket);
        ended(env, run.run, report);
    }
    Flow::Over
}

/// A run's `letting_go` step (K-11): the ticket is let go of when it is
/// flagged or closed, or its file at the published tip, the index and the
/// store match no `take` alternative of the run's agent, or always in a
/// `release` run, in a run that did not start, for a worker `factory.toml` no
/// longer lists and in a run whose action notified, handed the ticket back or
/// stopped its close (K-6). A closed ticket only has its hold released. Otherwise the
/// record is removed from the ticket's file and published when there is one
/// to remove or the branch holds something its published copy lacks, and the
/// hold is released (rulings 9-12 and 8-7). A ticket that still matches stays
/// held. A run of kind `run` that makes its ticket stuck (K-8) lets go of it
/// whatever the agent's `take` says, and marks it in the transaction that
/// releases the hold.
pub(super) fn let_go(env: &mut RunEnv<'_>, run: &RunProgress, report: &mut Report) {
    crash!(report.step(RunStep::LettingGo));
    #[cfg(test)]
    super::calls::record(super::calls::Call::LetGo { run: run.run });
    let Some(repo) = repo_of(env, &run.source) else {
        return;
    };
    if !poll_run(env, repo, &run.ticket, report) {
        return;
    }
    let Ok(git) = Repository::open(&repo.root) else {
        waits_on(report, repo, &run.ticket, "repository_unreadable");
        return;
    };
    if is_closed(&git, repo, &run.ticket) {
        release_hold(env, run, repo, report);
        return;
    }
    // A run of kind `run` that is let go of may be the one that makes the
    // ticket stuck (K-8): not a ticket that is closed (above), nor one whose
    // run just closed it.
    let stuck = if run.kind == RunKind::Run && !closed_by_the_run(run) {
        let reason = store_failed(
            report,
            rails::stuck(env.store, &env.config.rails, &run.source, &run.ticket),
        );
        if report.stop.is_some() {
            return;
        }
        reason.flatten()
    } else {
        None
    };
    let state = store_failed(report, env.store.ticket_state(&run.source, &run.ticket));
    if report.stop.is_some() {
        return;
    }
    let flagged = state.flatten().is_some_and(|state| state.flagged.is_some());
    let listed = env
        .config
        .agents
        .iter()
        .any(|agent| agent.workers.contains(&run.worker));
    // A run that notified, handed the ticket back or stopped its close lets go
    // of it whatever the agent's `take` says (K-6).
    let acted = matches!(
        &run.action,
        Some(RunAction::Act {
            result: Some(
                ActionResult::Notified | ActionResult::HandedBack | ActionResult::CloseStopped
            ),
            ..
        })
    );
    let always = run.kind == RunKind::Release
        || flagged
        || acted
        || stuck.is_some()
        || run.ended == Some(RunEnded::NotStarted)
        || !listed;
    if !always {
        match candidacy(env, &run.agent, &run.ticket, repo, None) {
            Candidacy::Yes => {
                let advanced = env.store.advance(
                    run.run,
                    RunStep::Ended,
                    env.clock.now(),
                    &StepChange::default(),
                );
                if store_failed(report, advanced).is_some() {
                    ended(env, run.run, report);
                }
                return;
            }
            Candidacy::Unknown => {
                waits_on(report, repo, &run.ticket, "index_unavailable");
                return;
            }
            Candidacy::No => {}
        }
    }
    let names = names_the_worker(&git, &run.ticket, &run.worker);
    let ahead = git.refname_to_id(&Repo::branch(&run.ticket)).is_ok()
        && git
            .refname_to_id(&repo.published_branch(&run.ticket))
            .is_ok()
        && !nothing_to_publish(&git, repo, &run.ticket);
    drop(git);
    if names || ahead {
        match bring_in(env, run, repo, &run.ticket, None, report) {
            Brought::Done => {}
            // The record is left, and the hold released.
            Brought::Conflict(_) => {
                release_with(env, run, repo, stuck, report);
                return;
            }
            Brought::Waits => return,
        }
        let still_named = Repository::open(&repo.root)
            .is_ok_and(|git| names_the_worker(&git, &run.ticket, &run.worker));
        if still_named {
            match clear_record(env, run, repo, report) {
                Recorded::Done => {}
                // `ticket_closed` has one effect at letting go: the hold is
                // released (K-12), with nothing more published.
                Recorded::Closed => {
                    release_hold(env, run, repo, report);
                    return;
                }
                Recorded::Waits => return,
            }
        }
        match publish(env, run, repo, &run.ticket, report) {
            Published::Done | Published::Closed | Published::Deleted | Published::Conflict(_) => {}
            Published::Waits => return,
        }
    }
    release_with(env, run, repo, stuck, report);
}

/// Whether the run's action closed the ticket, by the factory's close or a
/// person's (K-13): such a run is never the one that makes a ticket stuck.
fn closed_by_the_run(run: &RunProgress) -> bool {
    matches!(
        &run.action,
        Some(RunAction::Act {
            result: Some(ActionResult::Closed | ActionResult::ClosedElsewhere),
            ..
        })
    )
}

/// `write_worker_record(Clear)`, owed first.
pub(super) fn clear_record(
    env: &RunEnv<'_>,
    run: &RunProgress,
    repo: &Repo,
    report: &mut Report,
) -> Recorded {
    let operation = OperationId::new();
    let Some(seq) = store_failed(
        report,
        env.store.owe(
            run.run,
            OwedKind::WorkerRecord,
            &operation.to_string(),
            &worker_record_arguments(&run.ticket, None, None),
        ),
    ) else {
        return Recorded::Waits;
    };
    crash!(report.before_call(OwedKind::WorkerRecord), Recorded::Waits);
    send_record(env, run, repo, seq, operation, None, None, report)
}

/// Tick step 6: starts the `release` run of `worker`, which lets go of
/// `ticket` in `source` through no host (K-9, R-24). Nothing is started while
/// the worker or the ticket has an unended run, so a ticket is released once
/// (ruling 9-7); a ticket of a worker `factory.toml` no longer lists takes the
/// agent of that worker's last run on it.
pub(in super::super) fn release(
    env: &mut RunEnv<'_>,
    worker: &str,
    agent: &str,
    source: &super::super::RepositoryUrl,
    ticket: &ItemId,
    report: &mut Report,
) {
    if report.stop.is_some() {
        return;
    }
    let Some(repo) = env.repos.iter().find(|repo| repo.source == *source) else {
        return;
    };
    let busy = store_failed(report, env.store.worker_has_unended_run(worker))
        .is_none_or(|busy| busy)
        || store_failed(report, env.store.ticket_has_unended_run(source, ticket))
            .is_none_or(|busy| busy);
    if busy {
        return;
    }
    let agent = if agent.is_empty() {
        store_failed(report, env.store.last_agent(source, ticket, worker))
            .flatten()
            .unwrap_or_default()
    } else {
        agent.to_owned()
    };
    #[cfg(test)]
    super::calls::record(super::calls::Call::Release {
        worker: worker.to_owned(),
        ticket: ticket.clone(),
    });
    let started = env.store.start_run(
        &repo.source,
        ticket,
        &agent,
        worker,
        RunKind::Release,
        env.clock.now(),
    );
    let Some(run) = store_failed(report, started) else {
        return;
    };
    if let Some(progress) = reload(env, run, report) {
        let_go(env, &progress, report);
    }
}
