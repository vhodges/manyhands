//! The publication gate (Wave 07 Cycle 03, design Part B): in a registration
//! with publication off, the commands that would reach the publication
//! remote or reserve its row are refused with `publication_off`.
//!
//! The gate runs on a first call before the binding's `prepare`, on a
//! `prepare` before its preview, and inside the acceptance transaction; the
//! re-entry of an accepted request reads the setting itself (`reenter`). It
//! is a pure read (R-6): it writes nothing and finishes nothing, and a
//! refusal keeps no request record.
//!
//! The registry holds the canonical root as UTF-8 text, so the root a request
//! names is keyed as the setup gate keys it, by `std::fs::canonicalize`. A
//! root that cannot be resolved is none the registry holds.

use std::path::Path;

use super::{
    Command,
    bind::{Answer, Place},
    command::PublicationGate,
    setup_gate,
};
use crate::{
    repository::{Publication, ReadError, RepositoryService, publication},
    results::ResultCode,
};

/// Refuses `command` at `root` when its registration has publication off,
/// for a first call and a prepare. An unregistered root, or a registry that
/// cannot be read here, refuses nothing: the command's own reads answer for
/// it as they always have, and the acceptance reads the setting again.
pub(super) fn check(
    service: &RepositoryService,
    command: Command,
    root: &Path,
) -> Result<(), Answer> {
    if command.publication_gate() == PublicationGate::Carries {
        return Ok(());
    }
    match service.registration_publication(root) {
        Ok(Some(Publication::Off)) => Err(Answer::stopped(ResultCode::PublicationOff)),
        Ok(Some(Publication::On) | None) | Err(_) => Ok(()),
    }
}

/// `check`, inside the acceptance transaction, which fails with a read
/// error: the refusal travels as its code. The setting is read from the
/// registry in the write transaction, so one made off since the first call's
/// check still refuses and nothing is accepted. A registry that cannot be
/// read there fails closed, as the setup gate does.
pub(super) fn admit(
    tx: &rusqlite::Transaction<'_>,
    command: Command,
    place: Place<'_>,
) -> Result<(), ReadError> {
    if command.publication_gate() == PublicationGate::Carries {
        return Ok(());
    }
    let Some(root) = setup_gate::root_of(place) else {
        return Ok(());
    };
    // One that does not exist, or cannot be written as text, is none the
    // registry holds.
    let Ok(root) = std::fs::canonicalize(root) else {
        return Ok(());
    };
    let Some(key) = root.to_str() else {
        return Ok(());
    };
    match publication::of(tx, key) {
        Ok(Some(Publication::Off)) => Err(ReadError::new(ResultCode::PublicationOff)),
        Ok(Some(Publication::On) | None) => Ok(()),
        Err(_) => Err(ReadError::new(ResultCode::RecoveryRequired)),
    }
}

#[cfg(test)]
#[path = "publication_gate_tests.rs"]
mod tests;
