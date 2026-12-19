//! The factory's process calls that need `unsafe` (design R-2): the only
//! place in the factory where a raw system call is made.
//!
//! These calls live here for the worker's side of the sandbox: the
//! parent-death signal `launch` sets on itself, the closing of the
//! descriptors a harness's `launch` inherited, the clearing of
//! close-on-exec on the descriptors `launch` hands to bubblewrap, and the
//! three keyring calls a probe makes to see that the seccomp program refuses
//! them. The host adds its own beside them: [`spawn`], which starts a stage's
//! first process in a process group of its own with a parent-death signal and
//! a session keyring of its own, [`spawn_on`], which does the same with the
//! operator's terminal as the stage's three streams, and [`signal_group`] and
//! [`signal_process`].
//!
//! Linux only: the module is not compiled elsewhere, and every caller is
//! behind the same `cfg`.

use std::fs::File;
use std::io;
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};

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

/// Closes every descriptor this process inherited beyond the standard three,
/// so that a parent's open files (a runner's agent leaves some, a dispatcher
/// that inherited one without close-on-exec passes it on) reach neither the
/// `ip` that `launch` runs nor the sandbox it starts. It is called before
/// `launch` makes any descriptor of its own.
///
/// `close_range` does it in one call (Linux 5.9); on an older kernel the
/// descriptors listed in `/proc/self/fd` are closed one by one.
pub(super) fn close_inherited_descriptors() -> io::Result<()> {
    // SAFETY: `close_range(3, u32::MAX, 0)` takes three integers and touches
    // no memory of this process; it closes descriptors this process holds,
    // and `launch` holds none of its own yet.
    let status = unsafe {
        libc::syscall(
            libc::SYS_close_range,
            3 as libc::c_long,
            libc::c_uint::MAX as libc::c_long,
            0 as libc::c_long,
        )
    };
    if status == 0 {
        return Ok(());
    }
    let error = io::Error::last_os_error();
    if error.raw_os_error() != Some(libc::ENOSYS) {
        return Err(error);
    }
    let mut open = Vec::new();
    for entry in std::fs::read_dir("/proc/self/fd")? {
        if let Some(fd) = entry?
            .file_name()
            .to_str()
            .and_then(|name| name.parse::<RawFd>().ok())
            .filter(|fd| *fd >= 3)
        {
            open.push(fd);
        }
    }
    for fd in open {
        // SAFETY: `close` takes the descriptor and touches no memory; one
        // that is not open (the listing's own, already closed) answers
        // `EBADF`, which is ignored.
        unsafe { libc::close(fd) };
    }
    Ok(())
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

/// `keyctl`'s command that joins a new anonymous session keyring (with a null
/// name), so that the stage does not share the dispatcher's.
const KEYCTL_JOIN_SESSION_KEYRING: libc::c_long = 1;

/// Starts `command` as a sandbox stage's first process: standard input
/// `/dev/null`, standard output and error pipes, a process group of its own
/// (so that the host can signal the stage's group), a parent-death signal
/// (SIGKILL) that follows the thread that spawned it, and a session keyring
/// of its own. The spawn fails closed: when the parent is no longer the
/// dispatcher after the signal is set, or the keyring cannot be joined, the
/// child never executes `command`.
///
/// Children are spawned only on the dispatcher's thread, because the
/// parent-death signal follows the thread (U-4).
pub(super) fn spawn(command: &mut Command) -> io::Result<Child> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    guard(command)?;
    command.spawn()
}

/// [`spawn`] for a stage that talks to the operator's terminal (the sign-in
/// of `factory login`, R-19): the same process group, parent-death signal and
/// session keyring, with the three standard streams the descriptor of the
/// terminal device `terminal` (three duplicates of it), so that nothing is
/// piped and the host reads and copies nothing of what the program writes.
/// The process is not made a session leader here: bubblewrap's
/// `--new-session` does that further in, so that the terminal is no longer
/// the sign-in program's controlling terminal and no job-control signal can
/// stop it.
pub(super) fn spawn_on(command: &mut Command, terminal: &File) -> io::Result<Child> {
    command
        .stdin(Stdio::from(terminal.try_clone()?))
        .stdout(Stdio::from(terminal.try_clone()?))
        .stderr(Stdio::from(terminal.try_clone()?));
    guard(command)?;
    command.spawn()
}

/// What [`spawn`] and [`spawn_on`] share: the process group of its own and
/// the child's guard before `exec`.
fn guard(command: &mut Command) -> io::Result<()> {
    let dispatcher = libc::pid_t::try_from(std::process::id())
        .map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
    command.process_group(0);
    // SAFETY: the closure runs in the forked child before `exec`, where only
    // async-signal-safe calls are allowed. It makes exactly three: `prctl`,
    // `getppid` and `syscall(SYS_keyctl, ...)`, each a raw system call that
    // takes integers and a null pointer, allocates nothing, takes no lock and
    // touches no memory of the process; it builds an `io::Error` only from an
    // `errno` or a raw code, which allocates nothing either. `dispatcher` is
    // a `Copy` integer moved into the closure.
    unsafe {
        command.pre_exec(move || {
            if libc::prctl(libc::PR_SET_PDEATHSIG, DEATH_SIGNAL as libc::c_ulong) == -1 {
                return Err(io::Error::last_os_error());
            }
            // The parent may have ended before the signal was set.
            if libc::getppid() != dispatcher {
                return Err(io::Error::from_raw_os_error(libc::ESRCH));
            }
            if libc::syscall(
                libc::SYS_keyctl,
                KEYCTL_JOIN_SESSION_KEYRING,
                std::ptr::null::<libc::c_char>(),
            ) == -1
            {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }
    Ok(())
}

/// A pseudo-terminal for a test: the master and the slave, each an owned
/// file. The calls are here, with the module's other raw calls, so that the
/// tests that need a terminal have none of their own.
#[cfg(test)]
pub(super) fn open_pty() -> io::Result<(File, File)> {
    use std::os::fd::FromRawFd;
    let (mut master, mut slave) = (0, 0);
    // SAFETY: openpty fills the two descriptors and takes null for the name,
    // the mode and the size.
    let opened = unsafe {
        libc::openpty(
            &mut master,
            &mut slave,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null(),
        )
    };
    if opened != 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: openpty returned two fresh descriptors; each File owns one.
    Ok(unsafe { (File::from_raw_fd(master), File::from_raw_fd(slave)) })
}

/// Sends `signal` to every process of process group `group`. A group that no
/// longer exists is no error. The numbers 0 and 1 (and anything that does not
/// fit a group) are refused, so that this never reaches the caller's own group
/// or every process.
pub(super) fn signal_group(group: u32, signal: libc::c_int) -> io::Result<()> {
    let group = signalled_id(group)?;
    // SAFETY: `kill(-group, signal)` takes two integers and touches no
    // memory; `group` is greater than 1, so `-group` names one process group.
    send(unsafe { libc::kill(-group, signal) })
}

/// Sends `signal` to process `pid`; a process that is gone is no error. The
/// numbers 0 and 1 are refused.
pub(super) fn signal_process(pid: u32, signal: libc::c_int) -> io::Result<()> {
    let pid = signalled_id(pid)?;
    // SAFETY: `kill(pid, signal)` takes two integers and touches no memory;
    // `pid` is greater than 1, so it names one process.
    send(unsafe { libc::kill(pid, signal) })
}

/// A process or group number that may be signalled.
fn signalled_id(id: u32) -> io::Result<libc::pid_t> {
    match libc::pid_t::try_from(id) {
        Ok(id) if id > 1 => Ok(id),
        _ => Err(io::Error::from(io::ErrorKind::InvalidInput)),
    }
}

/// The result of a `kill`, with "no such process" as success.
fn send(status: libc::c_int) -> io::Result<()> {
    if status == 0 {
        return Ok(());
    }
    let error = io::Error::last_os_error();
    if error.raw_os_error() == Some(libc::ESRCH) {
        Ok(())
    } else {
        Err(error)
    }
}
