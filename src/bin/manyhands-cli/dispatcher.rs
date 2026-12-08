//! The factory's dispatcher verbs (Wave 07 Cycle 06, design Part H):
//! `factory setup`, `factory run`, `factory stop` and `factory status`.
//!
//! `factory stop` and `factory status` are catalogued as reads, as
//! `factory approve` is. Neither creates anything: the factory directory's
//! `data/` store is opened only when its file exists (K-1). Each handler
//! takes what the machine supplies as a parameter, the lock path (`status`)
//! and the process probe (`status` and `stop`), so the unit tests give them
//! temporary paths and a fake probe and no CLI row reaches the machine's lock
//! (R-15).

use std::path::Path;

use clap::ArgMatches;
use manyhands::{
    factory::{
        Candidate, FactoryStatus, FactoryStore, LOCK_PATH, StopKind, quote_text, running, status,
    },
    repository::{ProcessProbe, ReadError, RepositoryService},
    results::{Envelope, ResultCode, Scope},
};
use serde::Serialize;
use time::OffsetDateTime;

use crate::{
    mutate::Session,
    render::{self, Human, Output, envelope_output, failure_output},
};

/// The machine's lock file where it can be tested (K-11).
pub fn lock_path() -> Option<&'static Path> {
    cfg!(unix).then(|| Path::new(LOCK_PATH))
}

/// `command_unavailable`, with the sentence the human form adds.
fn unavailable(session: &Session, command: &str, sentence: String) -> Output {
    failure_output(
        session.json,
        &Envelope::failure(
            command,
            Scope::default(),
            render::UNAVAILABLE_CODE,
            Vec::new(),
        ),
        Some(sentence),
    )
}

/// `factory setup`: not available until its handler lands.
pub fn factory_setup(session: &Session) -> Output {
    unavailable(
        session,
        "factory setup",
        "factory setup is not available yet.".to_owned(),
    )
}

/// `factory run`: not available until its handler lands.
pub fn factory_run(session: &Session) -> Output {
    unavailable(
        session,
        "factory run",
        "factory run is not available yet.".to_owned(),
    )
}

/// The data of `factory stop`.
#[derive(Debug, Serialize)]
pub struct FactoryStopDto {
    /// A dispatcher is running by the store's record and its process.
    pub running: bool,
    /// The request this answer wrote; none when it wrote none.
    pub requested: Option<&'static str>,
}

fn internal() -> ReadError {
    ReadError::new(ResultCode::InternalError)
}

/// The answer of `factory stop` for the factory at `directory`: `ok` and one
/// request written when its store shows a dispatcher running, else
/// `already_applied` and nothing written. A store that is not there is not
/// opened or created.
fn stop_answer(
    directory: Option<&Path>,
    kind: StopKind,
    probe: &dyn ProcessProbe,
    now: &dyn Fn() -> OffsetDateTime,
) -> Result<Envelope<FactoryStopDto>, ReadError> {
    let directory = directory.ok_or_else(|| ReadError::new(ResultCode::InvalidPath))?;
    let store = FactoryStore::open_existing(&directory.join("data")).map_err(|_| internal())?;
    let Some(store) = store.filter(|store| running(store, probe)) else {
        return Ok(Envelope::read_answer(
            "factory stop",
            Scope::default(),
            ResultCode::AlreadyApplied,
            FactoryStopDto {
                running: false,
                requested: None,
            },
        ));
    };
    // The time is taken after the read of `running`, so that a dispatcher that
    // started in between, whose start is after the request, does not ignore it
    // while this answers `ok` (K-13).
    store
        .request_stop(kind, now().unix_timestamp_nanos())
        .map_err(|_| internal())?;
    Ok(Envelope::read_success(
        "factory stop",
        Scope::default(),
        FactoryStopDto {
            running: true,
            requested: Some(kind.as_str()),
        },
    ))
}

fn stop_text(data: &FactoryStopDto) -> Human {
    let stdout = match data.requested {
        Some(_) => "Stop requested: the dispatcher stops after its tick.\n",
        None => "No dispatcher is running.\n",
    };
    Human {
        stdout: stdout.to_owned(),
        notes: Vec::new(),
    }
}

/// `factory stop [--now]`: asks the running dispatcher to stop, by one row in
/// its store. It reads whether one runs and nothing else. In this release
/// `--now` stops as `stop` does, after the tick in progress.
pub fn factory_stop(
    service: &RepositoryService,
    session: &Session,
    args: &ArgMatches,
    probe: &dyn ProcessProbe,
) -> Output {
    let kind = if args.get_flag("now") {
        StopKind::StopNow
    } else {
        StopKind::Stop
    };
    match stop_answer(
        service.factory_directory(),
        kind,
        probe,
        &OffsetDateTime::now_utc,
    ) {
        Ok(envelope) => envelope_output(session.json, &envelope, stop_text),
        Err(error) => failure_output(session.json, &error.to_envelope("factory stop"), None),
    }
}

#[derive(Debug, Serialize)]
pub struct ProblemDto {
    pub key: String,
    pub code: &'static str,
}

#[derive(Debug, Serialize)]
pub struct LastPollDto {
    pub code: String,
    pub at: String,
}

#[derive(Debug, Serialize)]
pub struct RepositoryDto {
    pub name: String,
    pub url: String,
    pub state: &'static str,
    pub skip: Option<&'static str>,
    pub last_poll: Option<LastPollDto>,
}

#[derive(Debug, Serialize)]
pub struct CandidateDto {
    pub repository: String,
    pub ticket: String,
    pub slug: Option<String>,
    pub title: Option<String>,
    pub priority: Option<u32>,
    pub alternative: usize,
}

#[derive(Debug, Serialize)]
pub struct WorkerDto {
    pub name: String,
    pub agent: String,
    pub holds: Option<String>,
    pub would_take: Option<CandidateDto>,
    pub idle: Option<&'static str>,
}

#[derive(Debug, Serialize)]
pub struct PausedDto {
    pub agent: String,
    pub repository: String,
    pub reason: &'static str,
}

#[derive(Debug, Serialize)]
pub struct ToldDto {
    pub subject: String,
    pub reason: String,
}

/// The data of `factory status`: what `FactoryStatus` holds, each member
/// present.
#[derive(Debug, Serialize)]
pub struct FactoryStatusDto {
    pub directory: String,
    pub set_up: bool,
    pub modes_ok: bool,
    pub running: bool,
    pub stopped_cleanly: Option<bool>,
    pub started_at: Option<String>,
    pub lock_held_elsewhere: bool,
    pub lock_invalid: bool,
    pub problems: Vec<ProblemDto>,
    pub repositories: Vec<RepositoryDto>,
    pub others: Vec<String>,
    pub workers: Vec<WorkerDto>,
    pub paused: Vec<PausedDto>,
    pub told: Vec<ToldDto>,
}

fn candidate_data(candidate: &Candidate) -> CandidateDto {
    CandidateDto {
        repository: candidate.repository.clone(),
        ticket: candidate.ticket.to_string(),
        slug: candidate.slug.clone(),
        title: candidate.title.clone(),
        priority: candidate.priority,
        alternative: candidate.alternative,
    }
}

/// `status` as the answer publishes it.
pub fn status_data(status: &FactoryStatus) -> FactoryStatusDto {
    FactoryStatusDto {
        directory: status.directory.to_string_lossy().into_owned(),
        set_up: status.set_up,
        modes_ok: status.modes_ok,
        running: status.running,
        stopped_cleanly: status.stopped_cleanly,
        started_at: status.started_at.clone(),
        lock_held_elsewhere: status.lock_held_elsewhere,
        lock_invalid: status.lock_invalid,
        problems: status
            .problems
            .iter()
            .map(|problem| ProblemDto {
                key: problem.key.clone(),
                code: problem.code.as_str(),
            })
            .collect(),
        repositories: status
            .repositories
            .iter()
            .map(|repository| RepositoryDto {
                name: repository.name.clone(),
                url: repository.url.clone(),
                state: repository.state.as_str(),
                skip: repository.skip.map(|skip| skip.as_str()),
                last_poll: repository.last_poll.as_ref().map(|(code, at)| LastPollDto {
                    code: code.clone(),
                    at: at.clone(),
                }),
            })
            .collect(),
        others: status.others.clone(),
        workers: status
            .workers
            .iter()
            .map(|worker| WorkerDto {
                name: worker.name.clone(),
                agent: worker.agent.clone(),
                holds: worker.holds.clone(),
                would_take: worker.would_take.as_ref().map(candidate_data),
                idle: worker.idle.map(|idle| idle.as_str()),
            })
            .collect(),
        paused: status
            .paused
            .iter()
            .map(|(agent, repository, reason)| PausedDto {
                agent: agent.clone(),
                repository: repository.clone(),
                reason: reason.as_str(),
            })
            .collect(),
        told: status
            .told
            .iter()
            .map(|(subject, reason)| ToldDto {
                subject: subject.clone(),
                reason: reason.clone(),
            })
            .collect(),
    }
}

fn quoted_or_null(text: Option<&str>) -> String {
    text.map_or_else(|| "null".to_owned(), quote_text)
}

/// `status` in words, one line for each fact: a word and `name=value` pairs,
/// the way an event's line is written. Text is quoted, with `"` and `\`
/// escaped and every control or hiding character as `\u{..}`; numbers,
/// booleans, and the published enumerations are bare, and none is `null`.
pub fn status_text(status: &FactoryStatus) -> Human {
    let flag = |value: Option<bool>| value.map_or_else(|| "null".to_owned(), |v| v.to_string());
    let mut out = format!(
        "factory directory={} set_up={} modes_ok={}\n",
        quote_text(&status.directory.to_string_lossy()),
        status.set_up,
        status.modes_ok
    );
    out.push_str(&format!(
        "dispatcher running={} stopped_cleanly={} started_at={} lock_held_elsewhere={} lock_invalid={}\n",
        status.running,
        flag(status.stopped_cleanly),
        quoted_or_null(status.started_at.as_deref()),
        status.lock_held_elsewhere,
        status.lock_invalid
    ));
    for problem in &status.problems {
        out.push_str(&format!(
            "problem key={} code={}\n",
            quote_text(&problem.key),
            problem.code.as_str()
        ));
    }
    for repository in &status.repositories {
        let poll = match &repository.last_poll {
            Some((code, at)) => format!(
                "last_poll_code={} last_poll_at={}",
                quote_text(code),
                quote_text(at)
            ),
            None => "last_poll=null".to_owned(),
        };
        out.push_str(&format!(
            "repository name={} url={} state={} skip={} {poll}\n",
            quote_text(&repository.name),
            quote_text(&repository.url),
            repository.state.as_str(),
            repository.skip.map_or("null", |skip| skip.as_str()),
        ));
    }
    for root in &status.others {
        out.push_str(&format!("other root={}\n", quote_text(root)));
    }
    for worker in &status.workers {
        let take = match &worker.would_take {
            Some(candidate) => format!(
                "would_take_repository={} would_take_ticket={} would_take_slug={} would_take_title={} would_take_priority={}",
                quote_text(&candidate.repository),
                quote_text(&candidate.ticket.to_string()),
                quoted_or_null(candidate.slug.as_deref()),
                quoted_or_null(candidate.title.as_deref()),
                candidate
                    .priority
                    .map_or_else(|| "null".to_owned(), |priority| priority.to_string()),
            ),
            None => "would_take=null".to_owned(),
        };
        out.push_str(&format!(
            "worker name={} agent={} holds={} idle={} {take}\n",
            quote_text(&worker.name),
            quote_text(&worker.agent),
            quoted_or_null(worker.holds.as_deref()),
            worker.idle.map_or("null", |idle| idle.as_str()),
        ));
    }
    for (agent, repository, reason) in &status.paused {
        out.push_str(&format!(
            "paused agent={} repository={} reason={}\n",
            quote_text(agent),
            quote_text(repository),
            reason.as_str()
        ));
    }
    for (subject, reason) in &status.told {
        out.push_str(&format!(
            "told subject={} reason={}\n",
            quote_text(subject),
            quote_text(reason)
        ));
    }
    let mut notes = Vec::new();
    if !status.set_up {
        notes.push("The factory is not set up. Run factory setup to set it up.".to_owned());
    }
    Human { stdout: out, notes }
}

/// `factory status`: what the factory is, from its directory, its store and
/// its data, without a lock and without polling. With no factory directory it
/// answers `ok` with nothing set up. `--watch` and `--id` arrive with Cycle
/// 06b.
pub fn factory_status(
    service: &RepositoryService,
    session: &Session,
    args: &ArgMatches,
    lock: Option<&Path>,
    probe: &dyn ProcessProbe,
) -> Output {
    for flag in ["--watch", "--id"] {
        let given = match flag {
            "--watch" => args.get_flag("watch"),
            _ => args.contains_id("id"),
        };
        if given {
            return unavailable(
                session,
                "factory status",
                format!("factory status {flag} arrives with Cycle 06b."),
            );
        }
    }
    let Some(directory) = service.factory_directory() else {
        return failure_output(
            session.json,
            &ReadError::new(ResultCode::InvalidPath).to_envelope("factory status"),
            None,
        );
    };
    let status = status(directory, lock, probe);
    let envelope = Envelope::read_success("factory status", Scope::default(), status_data(&status));
    envelope_output(session.json, &envelope, |_| status_text(&status))
}

#[cfg(test)]
#[path = "dispatcher_tests.rs"]
mod tests;
