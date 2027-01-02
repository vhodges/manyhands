use std::path::Path;

use serde_json::json;
use time::OffsetDateTime;

use super::abandon::{AbandonRefusal, abandon_close, stopped_tips};
use super::records::{ActionResult, OwedKind, RunAction, RunKind, RunStep, StepChange};
use super::store::FactoryStore;
use super::workflow::Action;
use super::{FactoryLock, RepositoryUrl};
use crate::{
    canonical::ItemId,
    repository::{ProcessProbe, RepositoryService},
};

const SOURCE: &str = "example.com/org/hub";
const TICKET: &str = "01M91AM8JV71BNVYGNJHXTCAPR";
const CONTEXT: &str = "1111111111111111111111111111111111111111";
const PRIMARY: &str = "2222222222222222222222222222222222222222";

struct Probe(bool);

impl ProcessProbe for Probe {
    fn exists(&self, _pid: u32) -> bool {
        self.0
    }
}

fn ticket() -> ItemId {
    TICKET.parse().unwrap()
}

fn at(seconds: i128) -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp_nanos(1_800_000_000_123_456_789 + seconds * 1_000_000_000)
        .unwrap()
}

/// A run of the ticket whose close was sent with tips and ended with
/// `result`, its close paid.
fn closed_with(store: &FactoryStore, result: ActionResult) -> i64 {
    closed_leaving(store, result, None)
}

/// As `closed_with`, the run's `cleanup` being what the close left.
fn closed_leaving(store: &FactoryStore, result: ActionResult, cleanup: Option<&str>) -> i64 {
    let source = RepositoryUrl::from_normalised(SOURCE).unwrap();
    let run = store
        .start_run(&source, &ticket(), "agent", "Ada", RunKind::Run, at(1))
        .unwrap();
    let seq = store
        .owe(
            run,
            OwedKind::Close,
            "01M9GN6FHPJM8SAGQN6RN7WCYN",
            &json!({"ticket": TICKET, "context": CONTEXT, "published_primary": PRIMARY}),
        )
        .unwrap();
    store
        .advance(
            run,
            RunStep::LettingGo,
            at(2),
            &StepChange {
                action: Some(RunAction::Act {
                    action: Action::Close,
                    result: Some(result),
                    reason: None,
                    cleanup: cleanup.map(str::to_owned),
                }),
                paid: Some(seq),
                ..StepChange::default()
            },
        )
        .unwrap();
    run
}

fn abandon(directory: &Path, lock: &Path, probe: &dyn ProcessProbe) -> AbandonRefusal {
    let own = RepositoryService::open_at(&directory.join("data")).unwrap();
    abandon_close(directory, Some(lock), &own, &ticket(), true, probe)
        .expect_err("nothing could be abandoned")
}

/// Which stops the command ends, read from the store alone: the ticket's
/// stopped close, its tips from the close it owed, and nothing for a close
/// that finished or a run that never sent one.
#[test]
fn a_stopped_close_is_read_from_the_store() {
    let directory = tempfile::tempdir().unwrap();
    let store = FactoryStore::open_or_create(directory.path()).unwrap();
    for (result, stopped) in [
        (ActionResult::CloseStopped, true),
        (ActionResult::Closed, false),
        (ActionResult::ClosedElsewhere, false),
        (ActionResult::HandedBack, false),
    ] {
        let run = closed_with(&store, result);
        let progress = store.run_progress(run).unwrap().unwrap();
        let tips = stopped_tips(&progress);
        assert_eq!(tips.is_some(), stopped, "{result:?}");
        if let Some((request, tips)) = tips {
            assert_eq!(request.to_string(), "01M9GN6FHPJM8SAGQN6RN7WCYN");
            assert_eq!(tips.context.to_string(), CONTEXT);
            assert_eq!(tips.published_primary.to_string(), PRIMARY);
        }
    }
    // A close that published its primary and stopped at its cleanup is
    // selected too, with the tips its owed close carries.
    for result in [ActionResult::Closed, ActionResult::ClosedElsewhere] {
        let run = closed_leaving(&store, result, Some("remote_context_changed"));
        let progress = store.run_progress(run).unwrap().unwrap();
        let (request, tips) = stopped_tips(&progress).expect("{result:?}");
        assert_eq!(request.to_string(), "01M9GN6FHPJM8SAGQN6RN7WCYN");
        assert_eq!(tips.published_primary.to_string(), PRIMARY);
    }
}

/// What the command refuses before it reaches the registry, each with
/// nothing written.
#[test]
fn what_stops_an_abandon_before_the_registry() {
    // No store: the ticket is not found, and nothing is created.
    let directory = tempfile::tempdir().unwrap();
    let lock = directory.path().join("lock");
    std::fs::write(&lock, "").unwrap();
    let absent = directory.path().join("absent");
    std::fs::create_dir(&absent).unwrap();
    let own = RepositoryService::open_at(&absent.join("data")).unwrap();
    let refused = abandon_close(&absent, Some(&lock), &own, &ticket(), true, &Probe(false));
    assert!(
        matches!(refused, Err(AbandonRefusal::ItemNotFound)),
        "{refused:?}"
    );

    // A store that holds the ticket, whose only close finished: nothing to end.
    let finished = directory.path().join("finished");
    std::fs::create_dir(&finished).unwrap();
    let store = FactoryStore::open_or_create(&finished).unwrap();
    closed_with(&store, ActionResult::Closed);
    assert!(matches!(
        abandon(&finished, &lock, &Probe(false)),
        AbandonRefusal::NothingToAbandon
    ));

    // With no lock to test (Windows has none), the command cannot say no
    // dispatcher runs.
    let stopped = directory.path().join("stopped");
    std::fs::create_dir(&stopped).unwrap();
    let store = FactoryStore::open_or_create(&stopped).unwrap();
    closed_with(&store, ActionResult::CloseStopped);
    let own = RepositoryService::open_at(&stopped.join("data")).unwrap();
    assert!(matches!(
        abandon_close(&stopped, None, &own, &ticket(), true, &Probe(false)),
        Err(AbandonRefusal::PlatformUnsupported)
    ));
}

/// The gates that need the machine's lock, which only Unix has.
#[test]
#[cfg_attr(not(unix), ignore = "the factory's lock is Unix-only")]
fn a_dispatcher_beside_an_abandon_stops_it() {
    let directory = tempfile::tempdir().unwrap();
    let lock = directory.path().join("lock");
    std::fs::write(&lock, "").unwrap();

    // A stopped close, with a dispatcher that holds the lock, or that the
    // store shows running: never beside a dispatcher.
    let stopped = directory.path().join("stopped");
    std::fs::create_dir(&stopped).unwrap();
    let store = FactoryStore::open_or_create(&stopped).unwrap();
    closed_with(&store, ActionResult::CloseStopped);
    {
        let _held = FactoryLock::acquire(&lock).unwrap();
        assert!(matches!(
            abandon(&stopped, &lock, &Probe(false)),
            AbandonRefusal::FactoryRunning
        ));
    }
    store.dispatcher_started(4242, at(0)).unwrap();
    assert!(matches!(
        abandon(&stopped, &lock, &Probe(true)),
        AbandonRefusal::FactoryRunning
    ));
    // A close that published and stopped at its cleanup (a stored `closed`
    // run with a cleanup code) is selected by the command and reaches the
    // same gates; with no cleanup left it is still nothing to end.
    let published = directory.path().join("published");
    std::fs::create_dir(&published).unwrap();
    let store = FactoryStore::open_or_create(&published).unwrap();
    closed_leaving(&store, ActionResult::Closed, Some("remote_context_changed"));
    {
        let _held = FactoryLock::acquire(&lock).unwrap();
        assert!(matches!(
            abandon(&published, &lock, &Probe(false)),
            AbandonRefusal::FactoryRunning
        ));
    }
}

/// The notice the stopped close told is withdrawn whole, told or owed, and
/// no other.
#[test]
fn an_answered_notice_is_withdrawn() {
    let directory = tempfile::tempdir().unwrap();
    let store = FactoryStore::open_or_create(directory.path()).unwrap();
    let subject = format!("close:hub:{TICKET}:1");
    let other = format!("close:hub:{TICKET}:2");
    store.tell(&subject, "recovery_required", at(3)).unwrap();
    store.tell(&other, "recovery_required", at(3)).unwrap();
    store.withdraw_notice(&subject).unwrap();
    assert_eq!(store.told(&subject).unwrap(), None);
    assert_eq!(
        store.told(&other).unwrap().as_deref(),
        Some("recovery_required")
    );
}
