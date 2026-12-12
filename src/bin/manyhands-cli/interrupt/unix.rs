//! `SIGINT` through `sigaction`, with `SA_RESTART` so that an interrupted
//! system call is restarted rather than failed; and the signals of
//! `factory login`'s window (design R-35): `SIGINT`, `SIGTERM`, `SIGHUP` and
//! `SIGQUIT` handled, `SIGTSTP` ignored.

use super::Press;
use std::ptr::null_mut;

/// The disposition `SIGINT` had before the window installed its own.
pub(super) struct Saved(libc::sigaction);

/// Installs the window's handler. `None` when it was not installed, which
/// leaves the disposition as it was: when it could not be, and when the
/// process inherited an ignore of `SIGINT`, which the window keeps, as a
/// Windows console handler is not called while Ctrl-C is ignored.
pub(super) fn install() -> Option<Saved> {
    // SAFETY: zeroed sigaction storage is valid; the mask is initialized
    // by sigemptyset, and every pointer is to live, initialized storage or
    // null, which only reads or only sets.
    unsafe {
        let mut found: libc::sigaction = std::mem::zeroed();
        if libc::sigaction(libc::SIGINT, std::ptr::null(), &mut found) != 0
            || found.sa_sigaction == libc::SIG_IGN
        {
            return None;
        }
        let mut action: libc::sigaction = std::mem::zeroed();
        action.sa_sigaction = handler as extern "C" fn(libc::c_int) as libc::sighandler_t;
        action.sa_flags = libc::SA_RESTART;
        libc::sigemptyset(&mut action.sa_mask);
        let mut saved: libc::sigaction = std::mem::zeroed();
        (libc::sigaction(libc::SIGINT, &action, &mut saved) == 0).then_some(Saved(saved))
    }
}

/// Puts back the disposition `install` found.
pub(super) fn restore(saved: Saved) {
    // SAFETY: `saved` is the complete action sigaction reported.
    unsafe { libc::sigaction(libc::SIGINT, &saved.0, null_mut()) };
}

/// The first press cancels; a later one restores the default disposition
/// and raises `SIGINT` again. `SIGINT` is blocked while this runs, so the
/// raised signal is delivered when the handler returns, and the process
/// ends by it.
extern "C" fn handler(_: libc::c_int) {
    if super::press() == Press::Again {
        // SAFETY: sigaction and raise are async-signal-safe, and the action
        // is zeroed storage with the default disposition and an empty mask.
        unsafe {
            let mut default: libc::sigaction = std::mem::zeroed();
            default.sa_sigaction = libc::SIG_DFL;
            libc::sigemptyset(&mut default.sa_mask);
            libc::sigaction(libc::SIGINT, &default, null_mut());
            libc::raise(libc::SIGINT);
        }
    }
}

#[cfg(target_os = "linux")]
/// The signals the login window changes, and what each had before.
pub(super) struct LoginSaved([(libc::c_int, Option<libc::sigaction>); 5]);

#[cfg(target_os = "linux")]
/// The signals that end a sign-in, and the one that is ignored while it runs.
const LOGIN_HANDLED: [libc::c_int; 4] = [libc::SIGINT, libc::SIGTERM, libc::SIGHUP, libc::SIGQUIT];

#[cfg(target_os = "linux")]
/// Opens the login window's dispositions: each of `SIGINT`, `SIGTERM`,
/// `SIGHUP` and `SIGQUIT` gets the handler (with `SA_RESTART`), unless the process inherited
/// an ignore of it, which stays; `SIGTSTP` is ignored, so that a stopped CLI
/// does not leave the sign-in reading what the operator types into the shell.
pub(super) fn login_install() -> LoginSaved {
    let mut saved = [(0, None); 5];
    // SAFETY: zeroed sigaction storage is valid; the mask is initialized by
    // sigemptyset, and every pointer is to live, initialized storage.
    unsafe {
        for (slot, signal) in saved
            .iter_mut()
            .zip(LOGIN_HANDLED.into_iter().chain([libc::SIGTSTP]))
        {
            let mut found: libc::sigaction = std::mem::zeroed();
            if libc::sigaction(signal, std::ptr::null(), &mut found) != 0 {
                *slot = (signal, None);
                continue;
            }
            let mut action: libc::sigaction = std::mem::zeroed();
            libc::sigemptyset(&mut action.sa_mask);
            if signal == libc::SIGTSTP {
                action.sa_sigaction = libc::SIG_IGN;
            } else if found.sa_sigaction == libc::SIG_IGN {
                // An inherited ignore stays.
                *slot = (signal, None);
                continue;
            } else {
                action.sa_sigaction =
                    login_handler as extern "C" fn(libc::c_int) as libc::sighandler_t;
                action.sa_flags = libc::SA_RESTART;
            }
            *slot = (
                signal,
                (libc::sigaction(signal, &action, std::ptr::null_mut()) == 0).then_some(found),
            );
        }
    }
    LoginSaved(saved)
}

#[cfg(target_os = "linux")]
/// Puts back what [`login_install`] found.
pub(super) fn login_restore(saved: LoginSaved) {
    for (signal, found) in saved.0.into_iter().rev() {
        if let Some(found) = found {
            // SAFETY: `found` is the complete action sigaction reported.
            unsafe { libc::sigaction(signal, &found, null_mut()) };
        }
    }
}

#[cfg(target_os = "linux")]
/// Sends `signal` to this process, as the signal that ended the CLI would
/// have (after the window put the dispositions back).
pub(super) fn raise(signal: libc::c_int) {
    // SAFETY: raise takes an integer and touches no memory.
    unsafe { libc::raise(signal) };
}

/// What `signal` is set to now (for the tests of the login window).
#[cfg(all(test, target_os = "linux"))]
pub(super) fn disposition_of(signal: libc::c_int) -> libc::sighandler_t {
    // SAFETY: a null new action only reads the current one into valid storage.
    unsafe {
        let mut current: libc::sigaction = std::mem::zeroed();
        assert_eq!(libc::sigaction(signal, std::ptr::null(), &mut current), 0);
        current.sa_sigaction
    }
}

/// Sets `signal` to `handler`, `SIG_DFL` or `SIG_IGN` (for the same tests).
#[cfg(all(test, target_os = "linux"))]
pub(super) fn set_signal(signal: libc::c_int, handler: libc::sighandler_t) {
    // SAFETY: SIG_DFL and SIG_IGN are valid dispositions for these signals.
    unsafe {
        let mut action: libc::sigaction = std::mem::zeroed();
        action.sa_sigaction = handler;
        libc::sigemptyset(&mut action.sa_mask);
        assert_eq!(libc::sigaction(signal, &action, null_mut()), 0);
    }
}

/// Lets this process leave no core file (for the tests that end it by
/// `SIGQUIT`).
#[cfg(all(test, target_os = "linux"))]
pub(super) fn no_core_dump() {
    // SAFETY: the limit is a plain struct that setrlimit only reads.
    unsafe {
        let none = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        assert_eq!(libc::setrlimit(libc::RLIMIT_CORE, &none), 0);
    }
}

#[cfg(target_os = "linux")]
extern "C" fn login_handler(signal: libc::c_int) {
    super::login_signalled(signal);
}
