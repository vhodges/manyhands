//! `factory clear`'s request (Wave 07 Cycle 06c, K-10, Part H): what the
//! command lists for a ticket and the request it records for the running
//! dispatcher to carry out (Task 10).

use std::path::Path;

use time::OffsetDateTime;

use super::{
    ClearListing, ClearPart, FactoryStore, FactoryStoreError, HostFailure, ListedRepository,
    RepositoryUrl, RunKind, RunProgress, RunStep, read_factory_config, running,
};
use crate::{canonical::ItemId, repository::ProcessProbe};

/// A clear request the command recorded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClearRequested {
    pub ticket: ItemId,
    /// Each repository that holds the ticket, with what could be cleared in it.
    pub listing: ClearListing,
    /// The request's ID.
    pub request: i64,
    pub dispatcher_running: bool,
}

/// Why a clear request was not recorded.
#[derive(Debug)]
pub enum ClearRefusal {
    /// The directory holds no store, or the store holds nothing of the ticket.
    ItemNotFound,
    /// The store holds the ticket, and nothing of it can be cleared (R-21).
    AlreadyApplied {
        listing: ClearListing,
        dispatcher_running: bool,
    },
    /// The store, or the configuration, could not be read or written.
    Failed(FactoryStoreError),
}

/// Whether `factory.toml` lists a repository the store holds, and the name it
/// gives it: the name a `run:<name>:<ticket>` notice of its runs carries.
enum Standing {
    Listed(String),
    Delisted,
}

/// The name a notice calls a repository by when `factory.toml` gives none: the
/// last path segment of its source, never the URL (K-14).
pub(super) fn name_of(source: &RepositoryUrl) -> String {
    source
        .as_str()
        .rsplit('/')
        .next()
        .unwrap_or_default()
        .trim_end_matches(".git")
        .to_owned()
}

/// The codes a failing `pack_out` tells under `run:` (the host's failures
/// other than `not_this_run`, which ends the run instead of waiting).
fn pack_out_codes() -> [&'static str; 3] {
    [
        HostFailure::PrepareFailed,
        HostFailure::HarnessFailed,
        HostFailure::PackFailed,
    ]
    .map(HostFailure::code)
}

/// The run a mark in `ticket_state` names: its `run` member. A mark whose text
/// cannot be read names none, and is not listed.
pub(super) fn marked_run(text: Option<&str>) -> Option<i64> {
    serde_json::from_str::<serde_json::Value>(text?)
        .ok()?
        .get("run")?
        .as_i64()
}

/// Whether a run waits where a clear may end it, by what it owes and tells:
/// of a repository `factory.toml` no longer lists, at any step; of a listed
/// one, at `returned` with its pack out owed and failing (Cycle 06b's
/// obligation 8). A run that owes an unpaid write never is (R-22).
fn clearable(
    store: &FactoryStore,
    run: &RunProgress,
    standing: &Standing,
) -> Result<bool, FactoryStoreError> {
    if run.kind == RunKind::Clear || run.owed.iter().any(|owed| owed.paid_at.is_none()) {
        return Ok(false);
    }
    match standing {
        Standing::Delisted => Ok(true),
        Standing::Listed(name) => {
            if run.step != RunStep::Returned || !run.pack_owed {
                return Ok(false);
            }
            let told = store.told(&format!("run:{name}:{}", run.ticket))?;
            Ok(told.is_some_and(|reason| pack_out_codes().contains(&reason.as_str())))
        }
    }
}

/// What can be cleared of `ticket` in each repository `store` holds it in
/// (K-10): its flag, park and stuck mark, in that order, then its runs that
/// wait. With no readable `factory.toml` there is no repository it no longer
/// lists, and every one counts as listed.
fn list(
    store: &FactoryStore,
    directory: &Path,
    ticket: &ItemId,
) -> Result<ClearListing, FactoryStoreError> {
    let entries = read_factory_config(directory)
        .ok()
        .map(|config| config.repositories);
    let unended = store.unended_runs()?;
    let mut repositories = Vec::new();
    for source in store.find_ticket(ticket)? {
        let standing = match &entries {
            Some(entries) => entries
                .iter()
                .find(|entry| entry.url == source)
                .map_or(Standing::Delisted, |entry| {
                    Standing::Listed(entry.name.clone())
                }),
            None => Standing::Listed(name_of(&source)),
        };
        let mut clears = Vec::new();
        if let Some(state) = store.ticket_state(&source, ticket)? {
            for (part, text) in [
                (ClearPart::Flag, &state.flagged),
                (ClearPart::Park, &state.parked),
                (ClearPart::Stuck, &state.stuck),
            ] {
                if let Some(run) = marked_run(text.as_deref()) {
                    clears.push((part, run));
                }
            }
        }
        for run in unended
            .iter()
            .filter(|run| run.source == source && run.ticket == *ticket)
        {
            if clearable(store, run, &standing)? {
                clears.push((ClearPart::Run, run.run));
            }
        }
        repositories.push(ListedRepository {
            repository: source,
            clears,
        });
    }
    Ok(ClearListing { repositories })
}

/// Lists what a clear of `ticket` can clear in the factory at `directory` and
/// records a request with that list (K-10), made at `now`. Nothing is written
/// unless the list holds something, and the store is created by nothing: with
/// no store the ticket is not found. The store a request is written to is
/// migrated (R-36). It takes no lock and reads no key.
pub fn request_clear(
    directory: &Path,
    ticket: &ItemId,
    now: OffsetDateTime,
    probe: &dyn ProcessProbe,
) -> Result<ClearRequested, ClearRefusal> {
    let store = FactoryStore::open_existing(directory)
        .map_err(ClearRefusal::Failed)?
        .ok_or(ClearRefusal::ItemNotFound)?;
    let listing = list(&store, directory, ticket).map_err(ClearRefusal::Failed)?;
    if listing.repositories.is_empty() {
        return Err(ClearRefusal::ItemNotFound);
    }
    let dispatcher_running = running(&store, probe);
    if listing
        .repositories
        .iter()
        .all(|listed| listed.clears.is_empty())
    {
        return Err(ClearRefusal::AlreadyApplied {
            listing,
            dispatcher_running,
        });
    }
    drop(store);
    let request = FactoryStore::open_or_create(directory)
        .and_then(|store| store.request_clear(ticket, &listing, now))
        .map_err(ClearRefusal::Failed)?;
    Ok(ClearRequested {
        ticket: ticket.clone(),
        listing,
        request,
        dispatcher_running,
    })
}
