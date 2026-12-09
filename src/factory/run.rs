//! A run's steps in the dispatcher's tick (K-9 to K-14, design Parts G and H).
//!
//! The tick calls into this module at the places Part G's step table names:
//! [`pay_owed`] sends every write an unended run owes again, before any poll;
//! [`advance`] carries one unended run forward from its step as far as it can
//! go; [`begin`] starts a run for a free worker whose choice is a ticket;
//! [`release`] starts the `release` run of a worker that lets go of a ticket
//! it holds; and [`let_go`] is a run's `letting_go` step. Each step's work is
//! done in order, and every call's answer has the effect K-12 gives it.
//!
//! This is the test-first shell of Task 8: the signatures the tick needs and
//! stub bodies, so that the tables of `run_tests` can be written and run red
//! before the code that answers them. Letting go ([`release`], [`let_go`]) is
//! Task 9's: its stubs only record the call.
//!
//! Nothing here depends on GPUI.

// Phase B of Task 8 calls every function below from the tick and removes this.
#![expect(dead_code)]

use std::path::Path;

use time::OffsetDateTime;

use super::dispatcher::{EventKind, Publisher, StopReason};
use super::{
    Candidate, FactoryConfig, FactoryIdentity, FactoryStore, RepositoryUrl, RunProgress,
    WorkerHost, records::stamp,
};
use crate::canonical::ItemId;
use crate::repository::{Clock, RepositoryService};

/// What a run's steps read and write: the library, the store, the host that
/// runs start on, and the publisher that polls and synchronizes (R-18).
pub(super) struct RunEnv<'e> {
    pub service: &'e RepositoryService,
    pub store: &'e FactoryStore,
    pub config: &'e FactoryConfig,
    pub directory: &'e Path,
    pub clock: &'e dyn Clock,
    pub host: &'e mut dyn WorkerHost,
    pub publisher: &'e mut dyn Publisher,
}

/// What something of the operator is to be told (K-14), before it is cleaned
/// and sent. Reasons are closed codes; nothing here is a path, a ref name, a
/// commit ID or an OS or libgit2 message.
pub(super) struct Told {
    /// `run:<repository>:<ticket>`, `park:<repository>:<ticket>:<run>` or
    /// `flag:<repository>:<ticket>:<run>`.
    pub subject: String,
    pub repository: String,
    pub ticket: ItemId,
    pub reason: String,
    pub detail: String,
}

/// What a call into this module says: the events to print, the notices to
/// tell, and a stop the dispatcher must take (a key code, a lost lock).
#[derive(Default)]
pub(super) struct Report {
    pub events: Vec<EventKind>,
    pub told: Vec<Told>,
    pub stop: Option<StopReason>,
}

/// The arguments an owed `worker_record` is journaled with: the ticket and
/// the record's value (the worker's identity and `since` as the store stamps
/// it), or `null` to clear it. Written once, here, so that what a step owes
/// and what a restart sends again are the same.
pub(super) fn worker_record_arguments(
    ticket: &ItemId,
    record: Option<(&str, OffsetDateTime)>,
) -> serde_json::Value {
    let record = record.map(|(worker, since)| {
        serde_json::json!({
            "worker": FactoryIdentity::worker(worker).text(),
            "since": stamp(since).unwrap_or_default(),
        })
    });
    serde_json::json!({ "ticket": ticket.to_string(), "record": record })
}

/// The arguments an owed `sync` is journaled with: the ticket.
pub(super) fn sync_arguments(ticket: &ItemId) -> serde_json::Value {
    serde_json::json!({ "ticket": ticket.to_string() })
}

/// Tick step 2: every write an unended run owes is sent again under its ID
/// with its arguments, the library writes first and then the synchronizations,
/// before any poll (K-9, Part H). A write the answer finishes is paid.
pub(super) fn pay_owed(_env: &mut RunEnv<'_>, _report: &mut Report) {}

/// Tick step 4: carries `run`, which is not ended, forward from its step as
/// far as it can go (K-10, K-11). A run whose owed write is unpaid waits at
/// its step. Task 8 builds the rows `holding` and `started`; the later steps
/// are Tasks 9 and 10's.
pub(super) fn advance(_env: &mut RunEnv<'_>, _run: &RunProgress, _report: &mut Report) {}

/// Tick step 7, the `(begin)` row: polls the ticket's repository and records
/// it, reads the ticket from the index, and when it is still `worker`'s
/// candidate starts the run (`start_run`, kind `run`) at `holding`.
pub(super) fn begin(
    _env: &mut RunEnv<'_>,
    _worker: &str,
    _agent: &str,
    _candidate: &Candidate,
    _report: &mut Report,
) {
}

/// Tick step 6: starts the `release` run of `worker`, which lets go of
/// `ticket` in `source` through no host (K-9, R-24). Task 9 fills it.
pub(super) fn release(
    _env: &mut RunEnv<'_>,
    worker: &str,
    _agent: &str,
    _source: &RepositoryUrl,
    ticket: &ItemId,
    _report: &mut Report,
) {
    #[cfg(test)]
    calls::record(calls::Call::Release {
        worker: worker.to_owned(),
        ticket: ticket.clone(),
    });
    #[cfg(not(test))]
    let _ = (worker, ticket);
}

/// A run's `letting_go` step (K-11): the ticket is let go of when it is
/// flagged or closed, or matches no `take` alternative of the run's agent, or
/// always in a `release` run. Task 9 fills it.
pub(super) fn let_go(_env: &mut RunEnv<'_>, run: &RunProgress, _report: &mut Report) {
    #[cfg(test)]
    calls::record(calls::Call::LetGo { run: run.run });
    #[cfg(not(test))]
    let _ = run;
}

/// The calls the stubs of Task 9's code record, for Task 8's tables to ask
/// whether letting go was called (and for whom), until Task 9 builds it.
#[cfg(test)]
pub(super) mod calls {
    use std::cell::RefCell;

    use crate::canonical::ItemId;

    #[derive(Clone, Debug, PartialEq, Eq)]
    pub(in super::super) enum Call {
        /// [`release`](super::release) started a `release` run for `worker`.
        Release { worker: String, ticket: ItemId },
        /// [`let_go`](super::let_go) was asked to let go of run `run`'s
        /// ticket.
        LetGo { run: i64 },
    }

    thread_local! {
        static CALLS: RefCell<Vec<Call>> = const { RefCell::new(Vec::new()) };
    }

    pub(super) fn record(call: Call) {
        CALLS.with(|calls| calls.borrow_mut().push(call));
    }

    /// The calls made on this thread since the last [`forget`].
    pub(in super::super) fn made() -> Vec<Call> {
        CALLS.with(|calls| calls.borrow().clone())
    }

    pub(in super::super) fn forget() {
        CALLS.with(|calls| calls.borrow_mut().clear());
    }
}
