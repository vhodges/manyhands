//! One repository's schedule (D6 design A2).

use std::time::{Duration, Instant};

use manyhands::repository::OperationId;
use time::OffsetDateTime;

use super::{
    attempt::{AttemptSummary, AttemptTarget, Authority, KeyId, Root},
    clock::Now,
};
use crate::desktop::services::setup_poll::Inspected;

/// The last `polling_status` read. The library owns the arithmetic; the
/// model only follows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Policy {
    pub enabled: bool,
    pub paused: bool,
    pub interval: Duration,
    pub backoff: Option<Duration>,
    pub recovery_suspended: bool,
    /// The stored deadline. None, or a past one, is due.
    pub next_eligible_at: Option<OffsetDateTime>,
    pub active_operation: Option<OperationId>,
}

impl Policy {
    /// Enabled, unpaused and unsuspended: the person's and the library's
    /// say-so, before any deadline.
    pub fn allows(&self) -> bool {
        self.enabled && !self.paused && !self.recovery_suspended
    }
}

/// Why a repository is waiting on the monotonic clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Why {
    Busy,
    Interrupted,
    /// A local operation is pending (`recovery_required`).
    Unfinished,
    /// Any other repository error (R-35).
    Failed,
    NotDue,
}

/// What holds a repository back until the person acts. Per key, per host,
/// or per repository (R-8, decision 11): a locked key or an unapproved host
/// names every repository it holds back; the rest are one repository's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Reason {
    KeyLocked(KeyId),
    /// A key missing, unreadable, invalid or rejected: one entry per key
    /// (decision 11), naming every repository it holds back.
    KeyProblem(KeyId),
    /// No key selected, so there is no key to name: per repository.
    NoKeySelected(Root),
    HostUnapproved(Authority),
    /// A host answer that names no host: per repository.
    HostUnidentified(Root),
    ConfigurationRequired(Root),
    RecoveryHeld(Root),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Phase {
    Idle,
    Queued,
    /// Never entered while `mark_running` is uncalled (see there).
    #[cfg_attr(not(test), allow(dead_code))]
    Running {
        op: OperationId,
    },
    /// R-4's schedule and the not-due wait. `op` is the operation a restart
    /// resends (`restart=true`); `None` means a new one.
    Waiting {
        until: Instant,
        why: Why,
        op: Option<OperationId>,
    },
    /// Until the user lane empties; no time (B2).
    Preempted,
    Attention(Reason),
    /// A retirement loop runs (R-32).
    Retiring,
    Stopped,
}

/// R-4: 5 s, 15 s, 60 s, then the interval.
pub(super) const RESTART_DELAYS: [Duration; 3] = [
    Duration::from_secs(5),
    Duration::from_secs(15),
    Duration::from_secs(60),
];

/// R-34.
pub(super) const PREEMPTIONS_BEFORE_INTERVAL: u8 = 3;

/// What a repository has not shared yet, as the last completed check with
/// targets found it, changed since by this app's saves and shares (Part A,
/// rules 1 to 5). A failed, interrupted or cancelled check never replaces
/// it, and neither does a replay with no targets.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Unshared {
    /// Every `LocalAhead`, `Unpublished` and `Diverged` item, main included.
    pub items: Vec<AttemptTarget>,
    /// What needs a look.
    pub problems: Vec<AttemptTarget>,
    /// When the check that set the list completed; `None` before any did.
    pub as_of: Option<OffsetDateTime>,
}

#[derive(Clone, Debug)]
pub(crate) struct RepoSchedule {
    pub policy: Policy,
    pub phase: Phase,
    pub last: Option<AttemptSummary>,
    /// What is not shared yet: what rows, the footer and Settings read,
    /// not `last`.
    pub unshared: Unshared,
    /// The last completed attempt's time, for fairness (R-7). Only a
    /// `Completed` answer moves it (R-9).
    pub last_completed: Option<OffsetDateTime>,
    /// Preempted this many times in a row (R-34).
    pub preempted: u8,
    /// Steps taken on R-4's schedule in a row.
    pub(super) streak: u8,
    /// Do not poll before this, whatever the stored deadline says: the
    /// interval after an answer the library stores no deadline for (R-35).
    pub(super) hold_until: Option<Instant>,
    /// The policy may be out of date; it is read again before this
    /// repository is polled.
    pub stale: bool,
    /// The last answer was `ConflictPending`: the poll waits for a conflict
    /// to be resolved, and the row says so (A4). Nothing else of that answer
    /// is kept, since it is not an attempt.
    pub conflict_pending: bool,
    /// The retirements since the latest attempt, for its entry (E3). A
    /// newer recorded attempt replaces them with itself.
    pub retirements: Vec<super::entry::RetireLine>,
    /// What the last `repo inspect` read showed that the row needs: the
    /// pending setup's link (Wave 06 Cycle 06, R-8). `None` before a read
    /// landed.
    pub inspected: Option<Inspected>,
    /// The sequence of the read `inspected` came from, so an older read
    /// never replaces a newer one (R-44).
    pub(super) inspected_at: u64,
}

impl RepoSchedule {
    pub fn new(policy: Policy, last_completed: Option<OffsetDateTime>) -> Self {
        Self {
            policy,
            phase: Phase::Idle,
            last: None,
            unshared: Unshared::default(),
            last_completed,
            preempted: 0,
            streak: 0,
            hold_until: None,
            stale: false,
            conflict_pending: false,
            retirements: Vec::new(),
            inspected: None,
            inspected_at: 0,
        }
    }

    pub fn in_flight(&self) -> bool {
        matches!(self.phase, Phase::Queued | Phase::Running { .. })
    }

    /// When this repository may next be polled, on the monotonic clock, or
    /// `None` when something else must happen first: it is off, paused or
    /// held, its policy is stale, or its phase is not a waiting one.
    pub fn wake_at(&self, now: &Now) -> Option<Instant> {
        if self.stale || !self.policy.allows() {
            return None;
        }
        match &self.phase {
            Phase::Idle => {
                let deadline = self
                    .policy
                    .next_eligible_at
                    .map_or(now.mono, |at| now.mono_at(at));
                Some(self.hold_until.map_or(deadline, |hold| hold.max(deadline)))
            }
            Phase::Waiting { until, .. } => Some(*until),
            _ => None,
        }
    }

    pub fn ready(&self, now: &Now) -> bool {
        self.wake_at(now).is_some_and(|at| at <= now.mono)
    }

    /// Back to a plain `Idle`, forgetting every wait.
    pub(super) fn rearm(&mut self) {
        self.phase = Phase::Idle;
        self.streak = 0;
        self.hold_until = None;
        self.conflict_pending = false;
    }
}
