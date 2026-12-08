//! The dispatcher's prompt gate (R-13, R-21).
//!
//! Stub: Task 7 phase 1. Every answer is fixed and wrong.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use crate::repository::keys::{PassphraseResponse, SessionCredentialProvider, UnlockRequest};

/// Shared by the gate and its owner: whether the gate still asks.
#[derive(Clone, Debug)]
pub struct GateHandle {
    #[allow(dead_code)]
    open: Arc<AtomicBool>,
}

impl GateHandle {
    /// Closes the gate for good: nothing is asked after this.
    pub fn close(&self) {}

    /// Whether the gate still asks its provider.
    pub fn is_open(&self) -> bool {
        false
    }
}

/// A passphrase provider that asks `P` only while its handle is open.
pub struct PromptGate<P> {
    #[allow(dead_code)]
    inner: P,
    handle: GateHandle,
}

impl<P> PromptGate<P> {
    /// A gate over `inner`, open.
    pub fn new(inner: P) -> Self {
        Self {
            inner,
            handle: GateHandle {
                open: Arc::new(AtomicBool::new(false)),
            },
        }
    }

    /// The handle that closes this gate.
    pub fn handle(&self) -> GateHandle {
        self.handle.clone()
    }
}

impl<P: SessionCredentialProvider> SessionCredentialProvider for PromptGate<P> {
    fn request_passphrase(&mut self, _request: &UnlockRequest) -> PassphraseResponse {
        PassphraseResponse::Cancelled
    }
}
