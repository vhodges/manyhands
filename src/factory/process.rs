//! The factory's process calls that need `unsafe` (design R-2): the only
//! place in the factory where a raw system call is made.
//!
//! Three calls live here for the worker's side of the sandbox: the
//! parent-death signal `launch` sets on itself, the clearing of
//! close-on-exec on the descriptors `launch` hands to bubblewrap, and the
//! three keyring calls a probe makes to see that the seccomp program refuses
//! them. Task 6a adds the host's own calls beside them.
//!
//! Linux only: the module is not compiled elsewhere, and every caller is
//! behind the same `cfg`.

use std::io;
use std::os::fd::{AsRawFd, RawFd};

/// `PR_SET_PDEATHSIG`'s signal for [`set_parent_death_signal`]: the process
/// is killed outright when its parent ends.
const DEATH_SIGNAL: libc::c_int = libc::SIGKILL;

/// Asks the kernel to send this process SIGKILL when its parent process
/// ends, so that a `launch` whose pasta was killed does not go on to start a
/// sandbox nobody waits for (F-15 5).
pub(super) fn set_parent_death_signal() -> io::Result<()> {
    // SAFETY: `prctl(PR_SET_PDEATHSIG, signal)` reads two integer arguments,
    // takes no pointer and touches no memory of this process; the signal
    // number is a valid constant.
    let status = unsafe { libc::prctl(libc::PR_SET_PDEATHSIG, DEATH_SIGNAL as libc::c_ulong) };
    if status == -1 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

/// Clears `FD_CLOEXEC` on `fd`, so that the descriptor survives the `exec`
/// of bubblewrap. The descriptor stays owned by whoever holds it.
pub(super) fn inheritable(fd: &impl AsRawFd) -> io::Result<()> {
    let fd: RawFd = fd.as_raw_fd();
    // SAFETY: `fcntl` with `F_GETFD` and `F_SETFD` takes the descriptor and
    // an integer and touches no memory; `fd` is held open by the caller for
    // the whole call, because it is borrowed through `AsRawFd`.
    let flags = unsafe { libc::fcntl(fd, libc::F_GETFD) };
    if flags == -1 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: as above.
    let status = unsafe { libc::fcntl(fd, libc::F_SETFD, flags & !libc::FD_CLOEXEC) };
    if status == -1 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

/// The three system calls of the kernel keyring that the sandbox's seccomp
/// program refuses (decision 18).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum KeyringCall {
    Keyctl,
    AddKey,
    RequestKey,
}

impl KeyringCall {
    /// The call's name, as it is reported.
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Keyctl => "keyctl",
            Self::AddKey => "add_key",
            Self::RequestKey => "request_key",
        }
    }
}

/// Makes `call` with arguments that change nothing the caller keeps: a
/// `keyctl` that only looks up the session keyring's ID without making one,
/// an `add_key` into the thread's own keyring, which ends with the thread,
/// and a `request_key` of a name nothing holds. `Ok` when the kernel
/// answered success; otherwise the error it gave, which the seccomp program
/// makes `EPERM`.
pub(super) fn keyring_call(call: KeyringCall) -> io::Result<()> {
    const KEY_SPEC_THREAD_KEYRING: libc::c_long = -1;
    const KEY_SPEC_SESSION_KEYRING: libc::c_long = -3;
    const KEYCTL_GET_KEYRING_ID: libc::c_long = 0;
    let key_type = c"user";
    let description = c"manyhands-probe";
    let payload = c"x";
    let status = match call {
        // SAFETY: `keyctl(KEYCTL_GET_KEYRING_ID, id, create)` takes three
        // integers and no pointer; with create 0 it makes nothing.
        KeyringCall::Keyctl => unsafe {
            libc::syscall(
                libc::SYS_keyctl,
                KEYCTL_GET_KEYRING_ID,
                KEY_SPEC_SESSION_KEYRING,
                0 as libc::c_long,
            )
        },
        // SAFETY: `add_key` reads the NUL-terminated type and description
        // and `payload.count_bytes()` bytes of the payload, all of which
        // `c"..."` literals hold for the whole call; the length is theirs.
        KeyringCall::AddKey => unsafe {
            libc::syscall(
                libc::SYS_add_key,
                key_type.as_ptr(),
                description.as_ptr(),
                payload.as_ptr(),
                payload.count_bytes(),
                KEY_SPEC_THREAD_KEYRING,
            )
        },
        // SAFETY: `request_key` reads the two NUL-terminated strings, which
        // the literals hold for the whole call, and takes a null callout
        // pointer and a zero destination keyring.
        KeyringCall::RequestKey => unsafe {
            libc::syscall(
                libc::SYS_request_key,
                key_type.as_ptr(),
                description.as_ptr(),
                std::ptr::null::<libc::c_char>(),
                0 as libc::c_long,
            )
        },
    };
    if status == -1 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}
