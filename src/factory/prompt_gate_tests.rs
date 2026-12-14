//! The prompt gate (R-13, R-21): open, it asks the provider it wraps and
//! passes the answer; closed, it answers `Unavailable` and asks nobody, also
//! through a session's `with_passphrase`.

use std::cell::Cell;
use std::rc::Rc;

use super::PromptGate;
use super::table_tests::Rows;
use crate::repository::SharedKeyId;
use crate::repository::keys::{
    KeySourceToken, PassphraseResponse, SecretPassphrase, SessionCredentialProvider,
    SessionCredentials, SessionUnlockFailure, UnlockReason, UnlockRequest,
};

/// A provider that counts how often it is asked, and always supplies `pw`.
struct Counting {
    asked: Rc<Cell<usize>>,
}

impl SessionCredentialProvider for Counting {
    fn request_passphrase(&mut self, _request: &UnlockRequest) -> PassphraseResponse {
        self.asked.set(self.asked.get() + 1);
        PassphraseResponse::Supplied(SecretPassphrase::new("pw".to_owned()).unwrap())
    }
}

fn request(directory: &std::path::Path) -> UnlockRequest {
    let path = directory.join("key");
    std::fs::write(&path, "not a real key\n").unwrap();
    UnlockRequest {
        key_id: SharedKeyId::new(),
        label: "factory".to_owned(),
        source: KeySourceToken::observe(&path).unwrap(),
        reason: UnlockReason::ProtectedKey,
    }
}

/// Each row is one thing the gate must do; the table reports every row that
/// fails, so that a stub shows each one red.
#[test]
fn a_closed_gate_asks_nobody() {
    let directory = tempfile::tempdir().unwrap();
    let mut rows = Rows::new();
    let mut row = |label: &str, held: bool| rows.row(label, held);

    // Directly: open, the inner answer passes.
    let asked = Rc::new(Cell::new(0));
    let mut gate = PromptGate::new(Counting {
        asked: asked.clone(),
    });
    let handle = gate.handle();
    row("a new gate is open", handle.is_open());
    let answer = gate.request_passphrase(&request(directory.path()));
    row(
        "open: the inner answer passes",
        matches!(answer, PassphraseResponse::Supplied(_)),
    );
    row("open: the inner provider was asked once", asked.get() == 1);

    // Closed through a clone of the handle: unavailable, nobody asked.
    let open_before = handle.is_open();
    handle.clone().close();
    row(
        "closing through a clone closes the gate",
        open_before && !handle.is_open(),
    );
    let answer = gate.request_passphrase(&request(directory.path()));
    row(
        "closed: the answer is unavailable",
        matches!(answer, PassphraseResponse::Unavailable),
    );
    row("closed: the inner count did not move", asked.get() == 1);

    // Through a session: the passphrase is used while open, and a closed
    // gate leaves the session with an unavailable provider.
    let asked = Rc::new(Cell::new(0));
    let gate = PromptGate::new(Counting {
        asked: asked.clone(),
    });
    let handle = gate.handle();
    let mut session = SessionCredentials::new(gate);
    let used = session.with_passphrase(request(directory.path()), |passphrase| {
        Ok(passphrase.to_owned())
    });
    row(
        "session, open: the passphrase reaches the caller",
        used.as_deref() == Ok("pw"),
    );
    row("session, open: asked once", asked.get() == 1);
    handle.close();
    session.clear();
    let used = session.with_passphrase(request(directory.path()), |_| Ok(()));
    row(
        "session, closed: provider_unavailable",
        used == Err(SessionUnlockFailure::ProviderUnavailable),
    );
    row(
        "session, closed: the inner count did not move",
        asked.get() == 1,
    );

    rows.finish();
}
