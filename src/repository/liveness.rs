//! Whose an operation's row is, as far as this machine can tell: the host a
//! row records is this one's name, read here, and a row is live when its
//! holder is a process that still exists on this host.
//!
//! A row is live when its indexing heartbeat is fresh, or when it names this
//! host and a process id that the system still knows. Anything else, another
//! host, an unknown host or pid, or a process that is gone, is stale. The
//! caveat is a reused pid: after the holder died, the system may give its pid
//! to an unrelated process, and the stale row then looks live. That only ever
//! lengthens a wait, which ends in `busy`; liveness never leads to a takeover
//! of a row that is not provably stale. A process must not judge its own row
//! by it: its own pid always exists. `holder_liveness` is the judgment every
//! reader makes: it judges a row this very process holds by its heartbeat
//! alone, a remote row of another process on this host by that process, and
//! a local row of one by whether its call still works under it.

/// What liveness needs to know of an operation's row. It is plain data; the
/// caller reads the row and computes the heartbeat, so nothing here touches
/// the database.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttributionRow {
    /// The host that last claimed the row, when it recorded one.
    pub host: Option<String>,
    /// The installation that last claimed the row, when it recorded one:
    /// the registry's stable id, which a host's name is not. A row an
    /// earlier build wrote has none.
    pub installation: Option<String>,
    /// The process id that last claimed the row, as SQLite stores it. A
    /// value that is not a positive `u32` is unknown.
    pub pid: Option<i64>,
    /// When that process started, as `ProcessProbe::start_time` reads it,
    /// when the row recorded it. A pid whose process started at another
    /// time is a reused one.
    pub pid_started: Option<i64>,
    /// The row is in `indexing` and its heartbeat is fresh by the existing
    /// rule (`INDEX_OWNER_STALE_AFTER`). The caller applies that rule.
    pub index_heartbeat_fresh: bool,
}

/// Whether a row's holder is still working.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Liveness {
    Live,
    Stale,
}

/// Which host this process runs on: the name it shows, and the id of the
/// installation (the data directory's registry) it works for. A row of the
/// same installation is of this host, whatever its recorded name: a name
/// changes with DHCP and on macOS, the installation's id does not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostIdentity {
    pub name: String,
    /// `None` when the registry holds none yet.
    pub installation: Option<String>,
}

impl HostIdentity {
    /// This host's name, with the installation `installation`.
    pub fn this(installation: Option<String>) -> Self {
        Self {
            name: this_host(),
            installation,
        }
    }

    /// Whether a row was recorded on this host: by installation when both
    /// the row and this host have one, else, as a row an earlier build
    /// wrote is judged, by name.
    fn is_host_of(&self, row: &AttributionRow) -> bool {
        match (&row.installation, &self.installation) {
            (Some(recorded), Some(own)) => recorded == own,
            _ => row.host.as_deref() == Some(self.name.as_str()),
        }
    }
}

/// The columns of an operation row that name its holder, as stored.
#[derive(Debug, Clone, Default)]
pub struct StoredHolder {
    pub host: Option<String>,
    pub installation: Option<String>,
    pub pid: Option<i64>,
    pub pid_started: Option<i64>,
}

impl StoredHolder {
    /// The holder of a row that selected `host, installation, pid,
    /// pid_started`, in that order, from column `first`.
    pub fn from_row(row: &rusqlite::Row<'_>, first: usize) -> rusqlite::Result<Self> {
        Ok(Self {
            host: row.get(first)?,
            installation: row.get(first + 1)?,
            pid: row.get(first + 2)?,
            pid_started: row.get(first + 3)?,
        })
    }
}

/// Asks the system about a process.
pub trait ProcessProbe: Send + Sync {
    /// True when a process with this id exists on this host, whatever its
    /// owner.
    fn exists(&self, pid: u32) -> bool;

    /// When the process with this id started, in a unit of the system's
    /// own that is the same on every read of the same process; `None` when
    /// it cannot be read.
    fn start_time(&self, _pid: u32) -> Option<i64> {
        None
    }
}

/// Whether the process a row names exists: the pid exists and, when the
/// row recorded a start time and the system can tell this one's, they are
/// the same. A different start time is a reused pid.
fn holder_exists(row: &AttributionRow, pid: u32, probe: &dyn ProcessProbe) -> bool {
    probe.exists(pid) && own_instance(row, pid, probe)
}

/// Whether the process `pid`, which exists, is the one the row recorded:
/// true unless both start times are known and differ.
fn own_instance(row: &AttributionRow, pid: u32, probe: &dyn ProcessProbe) -> bool {
    match (row.pid_started, probe.start_time(pid)) {
        (Some(recorded), Some(now)) => recorded == now,
        _ => true,
    }
}

/// Whether the row names this very process: this host, this process's pid
/// and, when both start times are known, the same start time. A pid the
/// system gave this process after the holder died is not it.
pub fn names_this_process(
    row: &AttributionRow,
    this: &HostIdentity,
    this_pid: u32,
    probe: &dyn ProcessProbe,
) -> bool {
    this.is_host_of(row)
        && row.pid == Some(i64::from(this_pid))
        && own_instance(row, this_pid, probe)
}

/// Judges a row: live on a fresh indexing heartbeat, else live only when the
/// row names `this_host` and a positive pid that `probe` finds. Anything
/// unknown is stale.
pub fn row_liveness(
    row: &AttributionRow,
    this: &HostIdentity,
    probe: &dyn ProcessProbe,
) -> Liveness {
    if row.index_heartbeat_fresh {
        return Liveness::Live;
    }
    if !this.is_host_of(row) {
        return Liveness::Stale;
    }
    let Some(pid) = row
        .pid
        .and_then(|pid| u32::try_from(pid).ok())
        .filter(|pid| *pid > 0)
    else {
        return Liveness::Stale;
    };
    if holder_exists(row, pid, probe) {
        Liveness::Live
    } else {
        Liveness::Stale
    }
}

/// How the call that holds a row works under it, for `holder_liveness`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Worked {
    /// A local row: its call works under the repository's lease, or, once
    /// it has let the lease go, under a fresh heartbeat. `lease_held` is
    /// whether a call holds the lease now, as the reader looked without
    /// waiting.
    UnderLease { lease_held: bool },
    /// A remote row: its call holds no lease and keeps no heartbeat. A call
    /// is at work under it only while it holds the repository's
    /// reservation, `holds_reservation`, and then its process says whether
    /// it still works. One that stopped, was interrupted, failed or ended
    /// has no call at work under it, whatever process last held it.
    ByProcess { holds_reservation: bool },
}

/// Judges a row as a reader in this process judges it. A row that names
/// this host and a known pid is judged by that process:
///
/// - this very process, `this_pid`, is live only on a fresh indexing
///   heartbeat. It always exists, so its pid proves nothing: such a row is
///   one an earlier call of this process left, or one another call of it
///   is at work under, and only the heartbeat tells the two apart. So a
///   row this process left after its call ended reads as stale, as it
///   would after a restart;
/// - another process that is gone makes the row stale, whatever the
///   heartbeat says: a heartbeat is only ever beaten by the process that
///   claimed the row, and one that is gone beats no more, though its last
///   beat can still be fresh;
/// - another process that exists makes a row live only while its call
///   works under it: a remote row while it holds the reservation, a local
///   one on a fresh heartbeat or while a call holds the repository's lease.
///   A long-lived process, a desktop app, whose call ended and left the
///   row is not at work under it, and its row reads as stale.
///
/// Any other row, of another host or naming no host or pid, is judged by
/// `row_liveness`: live on a fresh heartbeat and stale otherwise.
pub fn holder_liveness(
    row: &AttributionRow,
    this: &HostIdentity,
    this_pid: u32,
    probe: &dyn ProcessProbe,
    worked: Worked,
) -> Liveness {
    let pid = row
        .pid
        .and_then(|pid| u32::try_from(pid).ok())
        .filter(|pid| *pid > 0);
    match pid {
        Some(pid) if this.is_host_of(row) => {
            let live = if pid == this_pid {
                // A pid this process was given after the holder died is
                // not the holder: its start time tells them apart.
                row.index_heartbeat_fresh && own_instance(row, pid, probe)
            } else if !holder_exists(row, pid, probe) {
                false
            } else {
                match worked {
                    Worked::ByProcess { holds_reservation } => holds_reservation,
                    Worked::UnderLease { lease_held } => row.index_heartbeat_fresh || lease_held,
                }
            };
            if live {
                Liveness::Live
            } else {
                Liveness::Stale
            }
        }
        Some(_) | None => row_liveness(row, this, probe),
    }
}

/// Whether the process a row names is certainly gone: the row names this
/// host and a positive pid, and that process no longer exists (or its pid
/// now belongs to a process that started later). Narrower than a stale
/// `holder_liveness`: a row this very process holds, one that names another
/// host and one that names no process are never gone, since a decision to
/// end a row for good cannot rest on what is only unknown.
pub fn holder_gone(
    row: &AttributionRow,
    this: &HostIdentity,
    this_pid: u32,
    probe: &dyn ProcessProbe,
) -> bool {
    let Some(pid) = row
        .pid
        .and_then(|pid| u32::try_from(pid).ok())
        .filter(|pid| *pid > 0)
    else {
        return false;
    };
    if !this.is_host_of(row) {
        return false;
    }
    if pid == this_pid {
        !own_instance(row, pid, probe)
    } else {
        !holder_exists(row, pid, probe)
    }
}

/// The real probe: the operating system's process table.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemProbe;

impl ProcessProbe for SystemProbe {
    #[cfg(unix)]
    fn exists(&self, pid: u32) -> bool {
        let Ok(pid) = libc::pid_t::try_from(pid) else {
            return false;
        };
        // SAFETY: signal 0 sends nothing; `kill` only checks that the
        // process exists and may be signalled.
        if unsafe { libc::kill(pid, 0) } == 0 {
            return true;
        }
        // EPERM: the process exists but belongs to someone else.
        std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
    }

    #[cfg(target_os = "linux")]
    fn start_time(&self, pid: u32) -> Option<i64> {
        // Field 22 of `/proc/<pid>/stat`, in clock ticks since boot. The
        // command name, field 2, may hold spaces and parentheses: the
        // fields start after its last `)`.
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        let after_name = stat.get(stat.rfind(')')? + 1..)?;
        // `after_name` starts at field 3, so field 22 is its 20th.
        after_name.split_whitespace().nth(19)?.parse().ok()
    }

    #[cfg(target_os = "macos")]
    fn start_time(&self, pid: u32) -> Option<i64> {
        let pid = libc::c_int::try_from(pid).ok()?;
        // SAFETY: an all-zero `proc_bsdinfo` is a valid value of a plain C
        // struct.
        let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
        let size = std::mem::size_of::<libc::proc_bsdinfo>() as libc::c_int;
        // SAFETY: the pointer and the size describe `info`, which lives
        // for the call.
        let written = unsafe {
            libc::proc_pidinfo(pid, libc::PROC_PIDTBSDINFO, 0, (&raw mut info).cast(), size)
        };
        (written == size).then(|| {
            i64::try_from(info.pbi_start_tvsec)
                .unwrap_or(i64::MAX)
                .saturating_mul(1_000_000)
                .saturating_add(i64::try_from(info.pbi_start_tvusec).unwrap_or(0))
        })
    }

    #[cfg(windows)]
    fn exists(&self, pid: u32) -> bool {
        use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ACCESS_DENIED, GetLastError};
        use windows_sys::Win32::System::Threading::{
            GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
        };

        // The exit code a running process reports (`STILL_ACTIVE`).
        const STILL_ACTIVE_CODE: u32 = 259;

        // SAFETY: `OpenProcess` takes plain values and returns a handle or
        // null; a handle it returns is closed below on every path.
        let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if handle.is_null() {
            // Access denied: the process exists but is protected from us.
            // Invalid parameter, and anything else: no such process.
            // SAFETY: reads the calling thread's last error.
            return unsafe { GetLastError() } == ERROR_ACCESS_DENIED;
        }
        let mut exit_code = 0_u32;
        // SAFETY: `handle` is open, and `exit_code` lives for the call.
        let read = unsafe { GetExitCodeProcess(handle, &mut exit_code) };
        // SAFETY: `handle` was opened above and is not used again.
        unsafe { CloseHandle(handle) };
        read != 0 && exit_code == STILL_ACTIVE_CODE
    }

    #[cfg(windows)]
    fn start_time(&self, pid: u32) -> Option<i64> {
        use windows_sys::Win32::Foundation::{CloseHandle, FILETIME};
        use windows_sys::Win32::System::Threading::{
            GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
        };

        // SAFETY: `OpenProcess` takes plain values and returns a handle or
        // null; a handle it returns is closed below on every path.
        let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if handle.is_null() {
            return None;
        }
        let zero = FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
        // SAFETY: `handle` is open, and the four times live for the call.
        let read =
            unsafe { GetProcessTimes(handle, &mut created, &mut exited, &mut kernel, &mut user) };
        // SAFETY: `handle` was opened above and is not used again.
        unsafe { CloseHandle(handle) };
        (read != 0).then(|| {
            i64::try_from(
                (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime),
            )
            .unwrap_or(i64::MAX)
        })
    }
}

/// The name of the host this process runs on, as an operation's row
/// records it: the system's host name, else `COMPUTERNAME`, else
/// `unknown`. It reads nothing else and never fails, so recording it never
/// stops an operation.
pub fn this_host() -> String {
    system_host_name()
        .or_else(|| {
            std::env::var("COMPUTERNAME")
                .ok()
                .filter(|name| !name.is_empty())
        })
        .unwrap_or_else(|| "unknown".to_owned())
}

/// The system's host name, when it has one that is UTF-8.
#[cfg(unix)]
fn system_host_name() -> Option<String> {
    // Longer than any host name POSIX or Linux allows.
    let mut buffer = [0_u8; 256];
    // SAFETY: the pointer and the length describe `buffer`, which lives for
    // the call; `gethostname` writes no more than the length it is given.
    let written = unsafe { libc::gethostname(buffer.as_mut_ptr().cast(), buffer.len()) };
    if written != 0 {
        return None;
    }
    // A name that filled the buffer may have no terminator: it is taken as
    // it is, so every call on this host reads the same one.
    let end = buffer
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(buffer.len());
    std::str::from_utf8(&buffer[..end])
        .ok()
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
}

/// No system call is made for it here: `COMPUTERNAME` names the host.
#[cfg(not(unix))]
fn system_host_name() -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    struct FakeProbe(HashSet<u32>);

    impl ProcessProbe for FakeProbe {
        fn exists(&self, pid: u32) -> bool {
            self.0.contains(&pid)
        }
    }

    /// A probe that knows when each of its processes started.
    struct TimedProbe(Vec<(u32, i64)>);

    impl ProcessProbe for TimedProbe {
        fn exists(&self, pid: u32) -> bool {
            self.0.iter().any(|(known, _)| *known == pid)
        }

        fn start_time(&self, pid: u32) -> Option<i64> {
            self.0
                .iter()
                .find(|(known, _)| *known == pid)
                .map(|(_, started)| *started)
        }
    }

    fn host(name: &str, installation: Option<&str>) -> HostIdentity {
        HostIdentity {
            name: name.to_owned(),
            installation: installation.map(str::to_owned),
        }
    }

    #[test]
    fn liveness_is_live_only_for_a_known_host_and_existing_pid() {
        let probe = FakeProbe(HashSet::from([4242]));
        let here = &host("here", None);
        let row = |host: Option<&str>, pid: Option<i64>, fresh: bool| AttributionRow {
            host: host.map(str::to_owned),
            installation: None,
            pid,
            pid_started: None,
            index_heartbeat_fresh: fresh,
        };
        let cases = [
            (
                "same host, existing pid",
                row(Some("here"), Some(4242), false),
                Liveness::Live,
            ),
            (
                "same host, missing pid",
                row(Some("here"), Some(4243), false),
                Liveness::Stale,
            ),
            (
                "other host, existing pid",
                row(Some("there"), Some(4242), false),
                Liveness::Stale,
            ),
            (
                "host unknown",
                row(None, Some(4242), false),
                Liveness::Stale,
            ),
            (
                "pid unknown",
                row(Some("here"), None, false),
                Liveness::Stale,
            ),
            (
                "pid zero",
                row(Some("here"), Some(0), false),
                Liveness::Stale,
            ),
            (
                "pid negative",
                row(Some("here"), Some(-4242), false),
                Liveness::Stale,
            ),
            (
                "pid above u32::MAX",
                row(Some("here"), Some(i64::from(u32::MAX) + 1), false),
                Liveness::Stale,
            ),
            (
                "fresh indexing heartbeat, missing pid, other host",
                row(Some("there"), Some(4243), true),
                Liveness::Live,
            ),
            (
                "fresh indexing heartbeat, nothing known",
                row(None, None, true),
                Liveness::Live,
            ),
        ];
        for (name, row, expected) in cases {
            assert_eq!(row_liveness(&row, here, &probe), expected, "{name}");
        }
    }

    #[test]
    fn a_row_of_this_host_is_judged_by_its_process_and_of_this_process_by_its_heartbeat() {
        // The probe finds this process, as the system's always does.
        let probe = FakeProbe(HashSet::from([4242, 7]));
        let here = &host("here", None);
        let row = |host: &str, pid: i64, fresh: bool| AttributionRow {
            host: Some(host.to_owned()),
            installation: None,
            pid: Some(pid),
            pid_started: None,
            index_heartbeat_fresh: fresh,
        };
        let free = Worked::UnderLease { lease_held: false };
        let held = Worked::UnderLease { lease_held: true };
        let remote = Worked::ByProcess {
            holds_reservation: true,
        };
        let stopped = Worked::ByProcess {
            holds_reservation: false,
        };
        let cases = [
            (
                "this process, no heartbeat",
                row("here", 7, false),
                held,
                Liveness::Stale,
            ),
            (
                "this process, fresh heartbeat",
                row("here", 7, true),
                free,
                Liveness::Live,
            ),
            (
                "this process, remote",
                row("here", 7, false),
                remote,
                Liveness::Stale,
            ),
            (
                "another process, remote, holding the reservation",
                row("here", 4242, false),
                remote,
                Liveness::Live,
            ),
            (
                "another process, remote, interrupted or failed",
                row("here", 4242, false),
                stopped,
                Liveness::Stale,
            ),
            (
                "another process, local, lease free, no heartbeat",
                row("here", 4242, false),
                free,
                Liveness::Stale,
            ),
            (
                "another process, local, lease held",
                row("here", 4242, false),
                held,
                Liveness::Live,
            ),
            (
                "another process, local, fresh heartbeat",
                row("here", 4242, true),
                free,
                Liveness::Live,
            ),
            (
                "a process that is gone",
                row("here", 4243, false),
                held,
                Liveness::Stale,
            ),
            (
                "a process that is gone, its last beat fresh",
                row("here", 4243, true),
                free,
                Liveness::Stale,
            ),
            (
                "this pid on another host",
                row("there", 7, false),
                held,
                Liveness::Stale,
            ),
            (
                "another host, fresh heartbeat",
                row("there", 4243, true),
                free,
                Liveness::Live,
            ),
        ];
        for (name, row, worked, expected) in cases {
            assert_eq!(
                holder_liveness(&row, here, 7, &probe, worked),
                expected,
                "{name}"
            );
        }
    }

    /// A row of this installation is of this host whatever name it
    /// recorded; a row with no installation is judged by name, as before;
    /// and a recorded start time that is not the process's is a reused pid.
    #[test]
    fn an_installation_id_outranks_the_host_name_and_a_start_time_unmasks_a_reused_pid() {
        let probe = TimedProbe(vec![(4242, 100)]);
        let row = |host: &str, installation: Option<&str>, pid_started: Option<i64>, pid: i64| {
            AttributionRow {
                host: Some(host.to_owned()),
                installation: installation.map(str::to_owned),
                pid: Some(pid),
                pid_started,
                index_heartbeat_fresh: false,
            }
        };
        let now = host("renamed", Some("inst-1"));
        let legacy_host = host("renamed", None);
        let held = Worked::UnderLease { lease_held: true };
        let cases = [
            (
                "recorded name differs, installation matches, process live",
                row("old-name", Some("inst-1"), None, 4242),
                &now,
                Liveness::Live,
            ),
            (
                "same name, installation differs",
                row("renamed", Some("inst-2"), None, 4242),
                &now,
                Liveness::Stale,
            ),
            (
                "legacy row, same name, process live",
                row("renamed", None, None, 4242),
                &now,
                Liveness::Live,
            ),
            (
                "legacy row, other name",
                row("old-name", None, None, 4242),
                &now,
                Liveness::Stale,
            ),
            (
                "row with an installation, host without one: by name",
                row("renamed", Some("inst-1"), None, 4242),
                &legacy_host,
                Liveness::Live,
            ),
            (
                "start time matches",
                row("old-name", Some("inst-1"), Some(100), 4242),
                &now,
                Liveness::Live,
            ),
            (
                "start time differs: the pid was reused",
                row("old-name", Some("inst-1"), Some(99), 4242),
                &now,
                Liveness::Stale,
            ),
            (
                "no start time recorded: the pid decides",
                row("renamed", None, None, 4242),
                &now,
                Liveness::Live,
            ),
        ];
        for (name, row, this, expected) in cases {
            assert_eq!(
                holder_liveness(&row, this, 7, &probe, held),
                expected,
                "{name}"
            );
            assert_eq!(row_liveness(&row, this, &probe), expected, "{name}");
        }
    }

    #[test]
    fn an_own_pid_given_again_is_not_the_holder_whatever_the_heartbeat() {
        let probe = TimedProbe(vec![(4242, 100)]);
        let row = |pid_started: Option<i64>| AttributionRow {
            host: Some("h".to_owned()),
            installation: Some("inst-1".to_owned()),
            pid: Some(4242),
            pid_started,
            index_heartbeat_fresh: true,
        };
        let this = host("h", Some("inst-1"));
        let worked = Worked::UnderLease { lease_held: false };
        for (name, started, expected) in [
            ("same instance, fresh heartbeat", Some(100), Liveness::Live),
            ("reused own pid, fresh heartbeat", Some(99), Liveness::Stale),
            ("no start time recorded", None, Liveness::Live),
        ] {
            assert_eq!(
                holder_liveness(&row(started), &this, 4242, &probe, worked),
                expected,
                "{name}"
            );
        }
    }

    #[test]
    fn the_system_probe_sees_this_process_and_not_a_free_pid() {
        let probe = SystemProbe;
        assert!(probe.exists(std::process::id()), "this process exists");
        let started = probe.start_time(std::process::id());
        assert!(started.is_some(), "this process has a start time");
        assert_eq!(
            started,
            probe.start_time(std::process::id()),
            "a stable one"
        );

        // A reaped child's pid is free; the system may hand it out again
        // within milliseconds, so one hit is retried with a new child.
        let mut free_seen = false;
        for _ in 0..3 {
            let mut child = trivial_child();
            let pid = child.id();
            child.wait().expect("child exits");
            if !probe.exists(pid) {
                free_seen = true;
                break;
            }
        }
        assert!(
            free_seen,
            "a reaped child's pid was reported as existing three times"
        );
    }

    #[cfg(unix)]
    fn trivial_child() -> std::process::Child {
        std::process::Command::new("true")
            .spawn()
            .expect("spawn true")
    }

    #[cfg(windows)]
    fn trivial_child() -> std::process::Child {
        std::process::Command::new("cmd")
            .args(["/C", "exit", "0"])
            .spawn()
            .expect("spawn cmd")
    }
}
