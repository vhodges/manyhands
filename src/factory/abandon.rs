//! `factory abandon-close`: the way out for a close the dispatcher stopped
//! after its checkpoint. The close's closure operation is left unfinished in
//! the factory's registry (`<factory>/data`) for the operator, and the
//! dispatcher tells the operator once under `close:` and never sends it
//! again. This ends that operation without merging what moved, and puts the
//! factory's clone back to the tips the close was prepared against; see
//! `RepositoryService::factory_abandon_close` for what it undoes and what it
//! refuses.
//!
//! The command takes the dispatcher's machine-wide lock, so that it never runs
//! beside a dispatcher, and reads which close it ends from the store: the
//! ticket's newest run whose close stopped, with the tips its owed close
//! carries. It writes no ticket: the clone's ticket stays at the status the
//! close was sent at, which no worker takes when no agent's `take` names that status, and a person's new
//! `merge_approved` on the published branch is the approval again. The
//! notice the stopped close told is withdrawn, and the next close of the
//! ticket, being another run, tells its own.

use std::path::{Path, PathBuf};

use git2::Oid;

use super::{
    Action, ActionResult, FactoryLock, FactoryStore, FactoryStoreError, LockError, OwedKind,
    RepositoryUrl, RunAction, RunProgress, lock_held, read_factory_config, running,
};
use crate::{
    canonical::ItemId,
    repository::{
        ClosureTips, FactoryCloseAbandon, FactoryCloseAbandonError, KeptCommit, ProcessProbe,
        RepositoryService, RequestId,
    },
};

/// How many of a ticket's latest runs are looked through for its stopped
/// close.
const RUNS_LOOKED_AT: usize = 200;

/// A close that was ended, or with `applied` false, that would be.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CloseAbandoned {
    pub ticket: ItemId,
    /// The repository's URL as the store keeps it.
    pub repository: RepositoryUrl,
    /// The run whose close stopped.
    pub run: i64,
    /// The closure operation ended.
    pub operation: String,
    /// The step the operation was left at.
    pub step: &'static str,
    /// The ticket's branch was put back to its published tip.
    pub context_reset: bool,
    /// The clone's primary was put back to its published tip.
    pub primary_reset: bool,
    /// The close was stopped only at its cleanup, its primary published: the
    /// ticket is closed on the published primary and nothing was put back.
    pub cleanup_only: bool,
    /// The commits of the published ticket branch, as the clone last saw it,
    /// that the primary does not hold (a person's push, most likely a comment
    /// added while the close ran), newest first. Nothing deletes them.
    pub kept: Vec<KeptCommit>,
    pub applied: bool,
}

/// Why a close was not abandoned. Nothing is changed by any of them.
#[derive(Debug)]
pub enum AbandonRefusal {
    /// The directory holds no store, or the store holds nothing of the ticket.
    ItemNotFound,
    /// A dispatcher holds the lock or the store shows one running.
    FactoryRunning,
    /// The lock cannot be tested on this machine.
    PlatformUnsupported,
    /// The lock's path cannot be used.
    InvalidPath,
    /// The ticket's runs show no close that stopped, or its operation is not
    /// unfinished any more: the end state holds.
    NothingToAbandon,
    /// The closure reached the published primary: the close is done.
    Published,
    /// A ref or a worktree of the clone holds what the close did not add.
    Moved,
    /// The ticket's unfinished closure operation is not the one the stopped
    /// close's request began: another close stands in the way.
    Foreign,
    /// A live process works under the operation.
    Busy,
    /// The store, the configuration or the registry could not be read or
    /// written.
    Failed(String),
}

impl From<FactoryStoreError> for AbandonRefusal {
    fn from(error: FactoryStoreError) -> Self {
        Self::Failed(error.to_string())
    }
}

/// The close of `run` as the store holds it: the request its owed close was
/// sent under and the tips it carries, when its action is a stopped close.
pub(super) fn stopped_tips(run: &RunProgress) -> Option<(RequestId, ClosureTips)> {
    // A close that stopped, or one that published its primary and stopped at
    // its cleanup: the run then ended `closed` or `closed_elsewhere` with the
    // stop's code in `cleanup`. A close with no cleanup left is done.
    let Some(RunAction::Act {
        action: Action::Close,
        result: Some(result),
        cleanup,
        ..
    }) = &run.action
    else {
        return None;
    };
    match result {
        ActionResult::CloseStopped => {}
        ActionResult::Closed | ActionResult::ClosedElsewhere if cleanup.is_some() => {}
        _ => return None,
    }
    let owed = run.owed.iter().find(|owed| owed.kind == OwedKind::Close)?;
    let oid = |key: &str| Oid::from_str(owed.arguments.get(key)?.as_str()?).ok();
    let request = RequestId::parse(&owed.id).ok()?;
    Some((
        request,
        ClosureTips {
            context: oid("context")?,
            published_primary: oid("published_primary")?,
        },
    ))
}

/// The clone of `source`: its folder under `clones`, named by `factory.toml`.
fn clone_of(directory: &Path, source: &RepositoryUrl) -> Option<(String, PathBuf)> {
    let config = read_factory_config(directory).ok()?;
    let entry = config
        .repositories
        .into_iter()
        .find(|entry| entry.url == *source)?;
    let root = directory.join("clones").join(&entry.name);
    Some((entry.name, root))
}

/// Ends `ticket`'s stopped close in the factory at `directory`, whose own
/// registry `own` is. With `apply` false it checks everything and writes
/// nothing.
pub fn abandon_close(
    directory: &Path,
    lock: Option<&Path>,
    own: &RepositoryService,
    ticket: &ItemId,
    apply: bool,
    probe: &dyn ProcessProbe,
) -> Result<CloseAbandoned, AbandonRefusal> {
    let store = FactoryStore::open_existing(directory)?.ok_or(AbandonRefusal::ItemNotFound)?;
    let sources = store.find_ticket(ticket)?;
    if sources.is_empty() {
        return Err(AbandonRefusal::ItemNotFound);
    }
    // What the store says first, so that a ticket with no stopped close is
    // answered without the lock; read again under it, since a dispatcher that
    // ran between may have sent another close.
    let find =
        || -> Result<Option<(RepositoryUrl, i64, RequestId, ClosureTips)>, AbandonRefusal> {
            for source in &sources {
                let runs = store.ticket_runs(source, ticket, RUNS_LOOKED_AT)?;
                if let Some(run) = runs.iter().find_map(|run| {
                    stopped_tips(run).map(|(request, tips)| (run.run, request, tips))
                }) {
                    return Ok(Some((source.clone(), run.0, run.1, run.2)));
                }
            }
            Ok(None)
        };
    if find()?.is_none() {
        return Err(AbandonRefusal::NothingToAbandon);
    }
    let Some(lock) = lock else {
        return Err(AbandonRefusal::PlatformUnsupported);
    };
    // Never beside a dispatcher: the machine's lock, held while this runs, and
    // the store's record of one.
    let held = match lock_held(lock) {
        Ok(held) => held,
        Err(LockError::Unsupported) => return Err(AbandonRefusal::PlatformUnsupported),
        Err(_) => return Err(AbandonRefusal::InvalidPath),
    };
    if held || running(&store, probe) {
        return Err(AbandonRefusal::FactoryRunning);
    }
    let _lock = match FactoryLock::acquire(lock) {
        Ok(lock) => lock,
        Err(LockError::Held) => return Err(AbandonRefusal::FactoryRunning),
        Err(LockError::Unsupported) => return Err(AbandonRefusal::PlatformUnsupported),
        Err(_) => return Err(AbandonRefusal::InvalidPath),
    };
    let Some((source, run, request, tips)) = find()? else {
        return Err(AbandonRefusal::NothingToAbandon);
    };
    let Some((name, root)) = clone_of(directory, &source) else {
        return Err(AbandonRefusal::ItemNotFound);
    };
    match own.factory_abandon_close(&root, ticket, request, tips, apply) {
        Ok(FactoryCloseAbandon::NothingUnfinished) => {
            // An abandon whose notice withdrawal was lost after the registry
            // commit finds nothing unfinished: the withdrawal is made again
            // (it is idempotent), so that the notice is not listed for ever.
            if apply {
                store.withdraw_notice(&format!("close:{name}:{ticket}:{run}"))?;
            }
            Err(AbandonRefusal::NothingToAbandon)
        }
        Ok(FactoryCloseAbandon::Abandoned {
            applied,
            operation_id,
            step,
            context_reset,
            primary_reset,
            cleanup_only,
            kept,
        }) => {
            if applied {
                store.withdraw_notice(&format!("close:{name}:{ticket}:{run}"))?;
            }
            Ok(CloseAbandoned {
                ticket: ticket.clone(),
                repository: source,
                run,
                operation: operation_id.to_string(),
                step,
                context_reset,
                primary_reset,
                cleanup_only,
                kept,
                applied,
            })
        }
        Err(FactoryCloseAbandonError::Published) => Err(AbandonRefusal::Published),
        Err(FactoryCloseAbandonError::Moved) => Err(AbandonRefusal::Moved),
        Err(FactoryCloseAbandonError::Foreign) => Err(AbandonRefusal::Foreign),
        Err(FactoryCloseAbandonError::Busy) => Err(AbandonRefusal::Busy),
        Err(FactoryCloseAbandonError::Repository(error)) => {
            Err(AbandonRefusal::Failed(error.to_string()))
        }
    }
}
