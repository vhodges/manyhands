//! End-to-end journeys: the CLI binary against an in-process SSH server.
#![allow(clippy::result_large_err)]
pub use manyhands::{repository, runtime};
#[path = "e2e/collaborator.rs"]
mod collaborator;
#[path = "e2e/driver.rs"]
mod driver;
#[path = "e2e/golden_path.rs"]
mod golden_path;
#[path = "e2e/new_repository.rs"]
mod new_repository;
#[path = "e2e/offline.rs"]
mod offline;
#[path = "e2e/refusals.rs"]
mod refusals;
#[path = "support/ssh_harness.rs"]
mod ssh_harness;
#[path = "support/ssh_privacy.rs"]
mod ssh_privacy;
#[path = "support/ssh_remote.rs"]
mod ssh_remote;
mod support;
