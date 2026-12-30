//! The dispatcher's prompt gate (R-13, R-21).
//!
//! The dispatcher asks for a key's passphrase at most once, during its first
//! tick, on the terminal it was started from. After that tick nobody may be
//! watching, so a later poll that would need the passphrase must not block on
//! a prompt. [`PromptGate`] wraps the passphrase provider of the dispatcher's
//! session: while its [`GateHandle`] is open it asks the provider and passes
//! the answer; once the handle is closed it answers `Unavailable` without
//! asking, which the transport turns into `unlock_required`.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::repository::keys::{PassphraseResponse, SessionCredentialProvider, UnlockRequest};

/// Shared by the gate and its owner: whether the gate still asks.
#[derive(Clone, Debug)]
pub struct GateHandle {
    open: Arc<AtomicBool>,
}

impl GateHandle {
    /// Closes the gate for good: nothing is asked after this.
    pub fn close(&self) {
        self.open.store(false, Ordering::SeqCst);
    }

    /// Whether the gate still asks its provider.
    pub fn is_open(&self) -> bool {
        self.open.load(Ordering::SeqCst)
    }
}

/// A passphrase provider that asks `P` only while its handle is open.
pub struct PromptGate<P> {
    inner: P,
    handle: GateHandle,
}

impl<P> PromptGate<P> {
    /// A gate over `inner`, open.
    pub fn new(inner: P) -> Self {
        Self {
            inner,
            handle: GateHandle {
                open: Arc::new(AtomicBool::new(true)),
            },
        }
    }

    /// The handle that closes this gate.
    pub fn handle(&self) -> GateHandle {
        self.handle.clone()
    }
}

impl<P: SessionCredentialProvider> SessionCredentialProvider for PromptGate<P> {
    fn request_passphrase(&mut self, request: &UnlockRequest) -> PassphraseResponse {
        if self.handle.is_open() {
            self.inner.request_passphrase(request)
        } else {
            PassphraseResponse::Unavailable
        }
    }
}
