//! The desktop's own account of one automatic poll (D6 design B1, A4).
//!
//! A [`PollAttempt`] holds ids, kinds, counts, times and dispositions, and
//! nothing a person wrote: no title, body, comment or key material. Task 3
//! fills it from the library's answers; the model only reads it. The
//! classification of the answer is the desktop's, so the table in `table.rs`
//! needs no library error type.

use manyhands::{canonical::ItemId, repository::OperationId, repository::SharedKeyId};
use time::OffsetDateTime;

use crate::desktop::model::stamp::RepoKey;

/// A repository, by its registration root.
pub(crate) type Root = RepoKey;
/// A shared SSH key.
pub(crate) type KeyId = SharedKeyId;

/// A remote's host and port: what a host approval is for.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Authority {
    pub host: String,
    pub port: u16,
}

/// What an `Err(Transport)` answer comes to (A4's rows; Task 3 sorts the
/// library's `SshTransportErrorKind` into them). Every kind lands in
/// exactly one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum TransportFailure {
    /// Transport unavailable, remote unavailable, protocol failure or push
    /// rejected: retry at the stored backoff deadline.
    Unreachable,
    /// Unlock cancelled, provider unavailable or unlock failed.
    KeyLocked { key: Option<KeyId> },
    /// No selected key, or one missing, unreadable, invalid or rejected.
    KeyProblem { key: Option<KeyId> },
    /// Host approval or replacement required, or host verification
    /// unavailable.
    HostUnapproved { authority: Option<Authority> },
    /// Configuration invalid, username required or publication remote
    /// missing.
    ConfigurationRequired,
    /// Key source, selection, endpoint or host trust changed.
    Changed,
    /// Registry unavailable or runtime uninitialized.
    Unavailable,
}

/// Why a poll answered `Cancelled`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CancelCause {
    /// A user job asked for the worker (R-3).
    Preemption,
    /// Quit.
    Quit,
    /// A configuration change (R-11).
    Reconfiguration,
    /// A launch takeover's stored cancel (L-1).
    Takeover,
}

/// Why the library would not poll (`PollIneligibility`), with the deadline
/// it names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NotEligible {
    Paused,
    Disabled,
    RecoverySuspended,
    NotDue,
}

/// The answer, classified into A4's rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    /// `Ok(Polled{Completed})`, or a replayed terminal row's category
    /// already sorted by Task 3.
    Completed,
    /// `Err(Transport(e))`.
    Transport(TransportFailure),
    /// `Ok(Polled{Cancelled})`.
    Cancelled(CancelCause),
    /// `Ok(Polled{Interrupted})` or `Err(Interrupted)`: the same row of A4.
    Interrupted,
    /// `Err(Busy)`.
    Busy,
    /// `Err(Repository(_))`; `recovery_required` is a local operation still
    /// pending (Fact 32).
    Repository { recovery_required: bool },
    /// `Err(Repository(OperationMismatch))`: the row under this operation is
    /// of another target, priority or kind (U-13). The schedule treats it as
    /// any other repository failure; the in-flight record drops its entry
    /// (L-3).
    OperationMismatch,
    /// `Err(ConflictPending)`.
    ConflictPending,
    /// `Complete(NotEligible{reason, _})`.
    NotEligible(NotEligible),
}

/// What a poll saw of one item (`PollDisposition`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Disposition {
    Current,
    FastForwarded,
    LocalAhead,
    Diverged,
    Dirty,
    Conflicted,
    Inaccessible,
    Materialized,
    Nonconforming,
    BlockedByLocalState,
    MaterializationIncomplete,
    Malformed,
    RemotelyDeleted,
    Closed,
    Promoted,
    HistoryUnknown,
    Unpublished,
    NotReached,
    Merged,
    Unheld,
}

/// A ticket or a document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TargetKind {
    Ticket,
    Document,
}

/// One item a poll reported: its ID, its kind and what happened to it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct AttemptTarget {
    pub item_id: Option<ItemId>,
    pub kind: Option<TargetKind>,
    pub disposition: Disposition,
    /// The primary branch itself: the library's target with a target and no
    /// kind. An item whose ID did not parse has `item_id: None` too, and is
    /// not main, so nothing identifies main by a missing ID.
    pub main: bool,
}

/// One automatic poll, as the desktop understands it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PollAttempt {
    pub root: Root,
    pub operation: OperationId,
    pub answer: Answer,
    /// The library's `completed_at`, for every answer that came from a report,
    /// a replayed terminal row's included (L-1 ages it). The model moves
    /// `last_completed` only for `Answer::Completed`.
    pub completed_at: Option<OffsetDateTime>,
    /// The deadline the answer names or the stored one, when it is known.
    pub next_eligible_at: Option<OffsetDateTime>,
    pub targets: Vec<AttemptTarget>,
    /// The poll completed but its index refresh did not (R-10).
    pub index_pending: bool,
}

/// What the model keeps of an attempt (A2 `last`), and hands back to its
/// caller to act on (counts, the repository changed, what Part E retires).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct AttemptSummary {
    pub answer: Answer,
    pub completed_at: Option<OffsetDateTime>,
    /// `FastForwarded` and `Materialized`.
    pub brought_in: u32,
    /// `Current` and `LocalAhead`, and `Merged` and `Unheld` unless a completed
    /// attempt reported them with an ID and a kind (`cleanup`): those from
    /// any other attempt count as `Current`.
    pub up_to_date: u32,
    /// Every `LocalAhead`, `Unpublished` and `Diverged` target, main
    /// included: what the attempt found not shared yet.
    pub to_share: Vec<AttemptTarget>,
    /// Every `Dirty`, `Conflicted`, `Inaccessible`, `Nonconforming`,
    /// `BlockedByLocalState`, `MaterializationIncomplete`, `Malformed`,
    /// `RemotelyDeleted`, `HistoryUnknown` and `NotReached` target: what
    /// needs a look.
    pub problems: Vec<AttemptTarget>,
    /// Listed under the attempt entry with their text; none is an error.
    pub listed: Vec<AttemptTarget>,
    /// `Closed` and `Promoted`, from a `Completed` attempt only (E1).
    pub retire: Vec<AttemptTarget>,
    /// `Merged` and `Unheld`, from a `Completed` attempt only: what Clean
    /// up… is offered for (Part I item 1, R-22). The poll's automatic
    /// retirement never acts on them.
    pub cleanup: Vec<AttemptTarget>,
    pub index_pending: bool,
}

impl AttemptSummary {
    /// The repository changed: something was brought in, even by a
    /// cancelled or interrupted attempt.
    pub fn changed(&self) -> bool {
        self.brought_in > 0
    }

    /// Whether the attempt reported any target. Every poll's targets start
    /// with main, so a completed one with none is a replay (fact 50).
    pub fn carries_targets(&self) -> bool {
        self.brought_in > 0
            || self.up_to_date > 0
            || !self.to_share.is_empty()
            || !self.problems.is_empty()
            || !self.listed.is_empty()
            || !self.retire.is_empty()
            || !self.cleanup.is_empty()
    }

    pub fn of(attempt: &PollAttempt) -> Self {
        let completed = attempt.answer == Answer::Completed;
        let mut summary = Self {
            answer: attempt.answer.clone(),
            completed_at: completed.then_some(attempt.completed_at).flatten(),
            brought_in: 0,
            up_to_date: 0,
            to_share: Vec::new(),
            problems: Vec::new(),
            listed: Vec::new(),
            retire: Vec::new(),
            cleanup: Vec::new(),
            index_pending: attempt.index_pending,
        };
        for target in &attempt.targets {
            use Disposition::*;
            match target.disposition {
                LocalAhead | Unpublished | Diverged => summary.to_share.push(target.clone()),
                Dirty
                | Conflicted
                | Inaccessible
                | Nonconforming
                | BlockedByLocalState
                | MaterializationIncomplete
                | Malformed
                | RemotelyDeleted
                | HistoryUnknown
                | NotReached => summary.problems.push(target.clone()),
                Current | FastForwarded | Materialized | Closed | Promoted | Merged | Unheld => {}
            }
            match target.disposition {
                FastForwarded | Materialized => summary.brought_in += 1,
                Merged | Unheld
                    if completed && target.item_id.is_some() && target.kind.is_some() =>
                {
                    summary.cleanup.push(target.clone());
                }
                Current | Merged | Unheld | LocalAhead => summary.up_to_date += 1,
                Closed | Promoted
                    if completed && target.item_id.is_some() && target.kind.is_some() =>
                {
                    summary.retire.push(target.clone());
                }
                _ => summary.listed.push(target.clone()),
            }
        }
        summary
    }

    /// Whether an answer that ended an attempt replaces `last`: one that
    /// reached the remote and said how it went, or a cancelled one that
    /// brought something in or listed something. A busy or not-eligible
    /// answer, a repository error and an empty cancel are not attempts.
    pub fn is_recorded(&self) -> bool {
        match self.answer {
            Answer::Completed | Answer::Transport(_) | Answer::Interrupted => true,
            Answer::Cancelled(_) => self.brought_in > 0 || !self.listed.is_empty(),
            _ => false,
        }
    }
}
