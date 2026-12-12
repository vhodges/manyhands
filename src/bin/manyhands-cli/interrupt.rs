//! The Ctrl-C window (R-21, R-36). While a stoppable verb's `execute` runs,
//! a process-wide handler turns the first Ctrl-C into a cancellation of the
//! call's token, which the library honours at its next safe point, and lets
//! a second one end the process. Outside a window Ctrl-C keeps the
//! disposition the process had, which by default ends it at once. A process
//! that inherited an ignore of Ctrl-C keeps it inside a window too: no
//! handler is installed, and a press does nothing.
//!
//! One latch per run: the press count is shared by every window of one CLI
//! run, so a press stays latched across C2's bounded retry, and the retry
//! loop stops once a press is latched. `mutate::drive`, which every run goes
//! through, resets it on entry.
//!
//! The handler only does atomic loads and stores, which are
//! async-signal-safe. The token it cancels lives in a slot that teardown
//! clears, after restoring the disposition and before the token is dropped;
//! teardown also waits for a handler already running on another thread.

use manyhands::repository::CancellationToken;
#[cfg(target_os = "linux")]
use std::sync::atomic::{AtomicI32, AtomicU8};
use std::{
    ptr::null_mut,
    sync::atomic::{AtomicPtr, AtomicUsize, Ordering::SeqCst},
};

#[cfg(unix)]
#[path = "interrupt/unix.rs"]
mod platform;
#[cfg(windows)]
#[path = "interrupt/windows.rs"]
mod platform;

/// The token of the open window, or null when no window is open.
static SLOT: AtomicPtr<CancellationToken> = AtomicPtr::new(null_mut());
/// The presses of this run, in every window (R-36).
static PRESSES: AtomicUsize = AtomicUsize::new(0);
/// Handlers between reading the slot and finishing with its token.
static ACTIVE: AtomicUsize = AtomicUsize::new(0);

/// What a press is to the handler that saw it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Press {
    /// The run's first: the window's token is cancelled.
    First,
    /// A later one: the process is to end as Ctrl-C ends it.
    Again,
}

/// Clears the run's latch. A run starts with no press.
pub(crate) fn reset() {
    PRESSES.store(0, SeqCst);
}

/// Whether a press has been latched in this run.
pub(crate) fn latched() -> bool {
    PRESSES.load(SeqCst) > 0
}

/// Counts a press and, for the run's first, cancels the open window's
/// token. Called by the platform's handler, so it only uses atomics.
fn press() -> Press {
    ACTIVE.fetch_add(1, SeqCst);
    let first = PRESSES.fetch_add(1, SeqCst) == 0;
    if first {
        let token = SLOT.load(SeqCst);
        if !token.is_null() {
            // SAFETY: the slot holds a live token until teardown clears it,
            // and teardown drops the token only once ACTIVE is back to zero,
            // which this handler holds above zero until it is done with it.
            unsafe { (*token).cancel() };
        }
    }
    ACTIVE.fetch_sub(1, SeqCst);
    if first { Press::First } else { Press::Again }
}

/// Runs `work` with Ctrl-C handled: the first press of the run cancels the
/// token `work` is given, and a second ends the process. A token begins
/// cancelled when the run has already latched a press. The disposition the
/// process had is restored when `work` returns or unwinds.
pub(crate) fn during<T>(work: impl FnOnce(&CancellationToken) -> T) -> T {
    let token = Box::new(CancellationToken::new());
    if latched() {
        token.cancel();
    }
    let window = Window::open(token);
    // SAFETY: the window owns the token until it is dropped below.
    work(unsafe { &*window.token })
}

/// An open window: its token is in the slot and the handler is installed.
/// Dropping it, on return or on unwind, tears the window down. Windows
/// never nest: one wraps one `execute`, and the CLI runs one at a time.
struct Window {
    token: *mut CancellationToken,
    saved: Option<platform::Saved>,
}

impl Window {
    fn open(token: Box<CancellationToken>) -> Self {
        let token = Box::into_raw(token);
        let opened = SLOT.compare_exchange(null_mut(), token, SeqCst, SeqCst);
        debug_assert!(opened.is_ok(), "a window is already open");
        Self {
            token,
            saved: platform::install(),
        }
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        if let Some(saved) = self.saved.take() {
            platform::restore(saved);
        }
        SLOT.store(null_mut(), SeqCst);
        // A handler that read the slot before it was cleared is done with
        // the token once ACTIVE is zero again.
        while ACTIVE.load(SeqCst) != 0 {
            std::hint::spin_loop();
        }
        // SAFETY: the pointer came from Box::into_raw in `open`, nothing
        // else frees it, and no handler can reach it any more.
        drop(unsafe { Box::from_raw(self.token) });
    }
}

// The login window (design R-35) ------------------------------------------
//
// While `factory login`'s sign-in runs, `SIGINT` asks it to end (a second one
// ends it at once instead of ending the CLI), `SIGTERM`, `SIGHUP` and `SIGQUIT`
// (Ctrl-\) end it at once, and `SIGTSTP` is ignored. The handler only does
// atomic stores. When the window closes the dispositions are put back, and a
// termination, hang-up or quit that came meanwhile is raised again, so that it
// ends the CLI as it would have.

/// What the signals of the login window ask of the sign-in.
#[cfg(target_os = "linux")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LoginSignal {
    /// Nothing was sent.
    None,
    /// The first `SIGINT`.
    End,
    /// A second `SIGINT`, a `SIGTERM`, a `SIGHUP` or a `SIGQUIT`.
    EndNow,
}

#[cfg(target_os = "linux")]
const LOGIN_NONE: u8 = 0;
#[cfg(target_os = "linux")]
const LOGIN_END: u8 = 1;
#[cfg(target_os = "linux")]
const LOGIN_END_NOW: u8 = 2;
/// What the signals of the open login window have asked.
#[cfg(target_os = "linux")]
static LOGIN_STATE: AtomicU8 = AtomicU8::new(LOGIN_NONE);
/// The `SIGTERM`, `SIGHUP` or `SIGQUIT` that came in the open window; 0 when
/// none did.
#[cfg(target_os = "linux")]
static LOGIN_ENDED_BY: AtomicI32 = AtomicI32::new(0);

/// What the platform's handler does with `signal`. Atomics only.
#[cfg(target_os = "linux")]
fn login_signalled(signal: libc::c_int) {
    if signal == libc::SIGINT {
        if LOGIN_STATE
            .compare_exchange(LOGIN_NONE, LOGIN_END, SeqCst, SeqCst)
            .is_err()
        {
            LOGIN_STATE.store(LOGIN_END_NOW, SeqCst);
        }
    } else {
        LOGIN_ENDED_BY.store(signal, SeqCst);
        LOGIN_STATE.store(LOGIN_END_NOW, SeqCst);
    }
}

/// What the open login window has been asked, as the sign-in is told.
#[cfg(target_os = "linux")]
fn login_signal() -> LoginSignal {
    match LOGIN_STATE.load(SeqCst) {
        LOGIN_NONE => LoginSignal::None,
        LOGIN_END => LoginSignal::End,
        _ => LoginSignal::EndNow,
    }
}

/// An open login window: closing it, on return or unwind, puts the
/// dispositions back and raises a termination, hang-up or quit again.
#[cfg(target_os = "linux")]
struct LoginWindow(Option<platform::LoginSaved>);

#[cfg(target_os = "linux")]
impl Drop for LoginWindow {
    fn drop(&mut self) {
        if let Some(saved) = self.0.take() {
            platform::login_restore(saved);
        }
        let ended_by = LOGIN_ENDED_BY.swap(0, SeqCst);
        if ended_by != 0 {
            platform::raise(ended_by);
        }
    }
}

/// Runs `work` in the login window, given what the signals have asked of it.
#[cfg(target_os = "linux")]
pub(crate) fn during_login<T>(work: impl FnOnce(&dyn Fn() -> LoginSignal) -> T) -> T {
    LOGIN_STATE.store(LOGIN_NONE, SeqCst);
    LOGIN_ENDED_BY.store(0, SeqCst);
    let _window = LoginWindow(Some(platform::login_install()));
    work(&login_signal)
}

#[cfg(test)]
#[path = "interrupt_tests.rs"]
mod tests;
