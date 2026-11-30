//! One repository's state, tooltip and menu (Cycle 03a, Part B and D): pure
//! functions of the facts the Workspace holds, so the row, the tooltip, the
//! accessible description and the menu's first line all say the same.
//!
//! The first row of Part B's table that holds wins. Nothing here reads a
//! clock or does I/O: `now` comes from the facts, and the titles of the
//! items not shared yet come through a closure. The row and tooltip count
//! a stored outcome by `status::stored_applies` (R-32), Check all by
//! `status::stored_for_check_all`, which shares its core; a check's words
//! are D6's, from `status::row`, so Settings and the panel agree.
//!
//! No text here carries a key, a passphrase or a URL that is not the
//! library's redacted one (Part I).

mod cause;
mod menu;
mod words;

use manyhands::{
    canonical::ItemId,
    repository::{ConfigurationState, PollingOutcome, PullRequestDto},
};
use time::OffsetDateTime;

pub(crate) use self::cause::AttentionCause;
use self::cause::needs_attention;
#[cfg(test)]
pub(crate) use self::menu::{CANCEL_SETUP, OPEN_FOLDER, REMOVE_FROM_MANYHANDS};
pub(crate) use self::menu::{
    CHECK_NOW, MenuChoice, MenuItem, RETRY_NOW, SET_UP_SHARING, SETTINGS, check_all_applies,
    menu_items, more_items,
};
pub(crate) use self::words::*;
use super::{
    list_view::RETRY,
    navigation::{RepositoryEntry, Resolution},
    polling::{
        Answer, KeyId, Phase, Reason, RepoSchedule, TransportFailure, Why,
        attention::{self, Action, action_of},
        status::{self, Shape, Unplaced, ago},
    },
};
use crate::desktop::services::{
    scheduler::{Holding, SharedCopy},
    setup_poll::CheckoutProblem,
};

/// What a repository's state is made from: what the Workspace has for it.
pub(crate) struct RepoFacts<'a> {
    /// The registration and what resolving it gave.
    pub entry: &'a RepositoryEntry,
    /// The chosen repository the list no longer gives (decision 22).
    pub kept: bool,
    pub schedule: Option<&'a RepoSchedule>,
    pub unplaced: Option<Unplaced>,
    pub holding: Option<Holding>,
    /// How the library's latest check ended, before this process ran. It
    /// speaks only where `status::stored_applies` says.
    pub stored: Option<PollingOutcome>,
    pub shared_copy: Option<&'a SharedCopy>,
    /// This process's own Check now is queued or running.
    pub checking_now: bool,
    /// A share of main is queued or running.
    pub sharing_main: bool,
    /// The scheduler is on (`Services::with_polling`).
    pub polling: bool,
    /// An Unlock… has a key to ask for (fact 46).
    pub unlock_target: bool,
    /// The title of an item not shared yet, when it is known.
    pub titles: &'a dyn Fn(&ItemId) -> Option<String>,
    pub now: OffsetDateTime,
}

impl RepoFacts<'_> {
    /// D6's facts for this repository, whose words and shape the state
    /// reads.
    fn polling_facts<'f>(&'f self, name: &'f str) -> status::Facts<'f> {
        status::Facts {
            name,
            schedule: self.schedule,
            unplaced: self.unplaced,
            holding: self.holding,
            checking_now: self.checking_now,
            stored: self.stored,
            now: self.now,
        }
    }

    /// D6's row for this repository: its status, its detail and its shape.
    pub(crate) fn row(&self) -> status::Row {
        status::row(&self.polling_facts(&self.entry.name()))
    }

    /// Checking: this process's Check now, or a poll queued or running.
    pub(crate) fn checking(&self) -> bool {
        self.checking_now || self.schedule.is_some_and(RepoSchedule::in_flight)
    }
}

/// Part B's rows 1 to 13, in order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum StateKind {
    CantOpen,
    BusyOpening,
    /// A first-time setup on a branch for a pull request, not merged yet
    /// (Wave 06 Cycle 02, Part J).
    SetupPending,
    NeedsFixing,
    Checking,
    Locked,
    NeedsAttention,
    /// The root checkout is not on the primary, or the primary has changes
    /// (Wave 06 Cycle 06, Part D).
    OffPrimary,
    CantReach,
    ToShare(usize),
    Paused,
    UpToDate,
    ThisComputer,
    NotSsh,
    /// Row 13: reading, not checked yet, checking soon, waiting for an
    /// unfinished operation, checking off or polling off.
    Unknown,
}

/// The tone a state's label and icon are drawn in. Never the only signal:
/// a state with a tone has a label and an icon.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Tone {
    Failure,
    Warning,
    Working,
    Muted,
    Success,
    Secondary,
}

/// What a state offers.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum RowAction {
    /// `Navigation::retry_resolution`.
    Retry,
    /// `Scheduler::reread`: the scheduler could not read the repository.
    Reread,
    /// A locked key's Unlock….
    Unlock(KeyId),
    /// D6's action for a reason (`action_of`).
    Attend(Action, Reason),
    CheckNow,
    RetryNow,
    /// Settings for this repository.
    Settings,
    /// Settings › Remotes for this repository.
    SetUpSharing,
}

/// A repository's row: the label and icon at the right, and what it says.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct RepoState {
    pub kind: StateKind,
    pub label: Option<String>,
    pub icon: Option<&'static str>,
    pub tone: Option<Tone>,
    pub action: Option<RowAction>,
    /// The state's sentence, in parts: the first of the tooltip, the
    /// description and the menu. Empty when there is nothing to say.
    pub sentence: Vec<String>,
    /// Why a Needs attention state holds; `None` for every other state, and
    /// for Locked, which `locked()` decides before `attention_cause` runs.
    pub cause: Option<AttentionCause>,
}

impl RepoState {
    fn labelled(
        kind: StateKind,
        (label, icon, tone): (String, &'static str, Tone),
        action: Option<RowAction>,
        sentence: Vec<String>,
    ) -> Self {
        Self {
            kind,
            label: Some(label),
            icon: Some(icon),
            tone: Some(tone),
            action,
            sentence,
            cause: None,
        }
    }

    /// A state with no label, icon or tone (rows 2, 12 and 13).
    fn plain(kind: StateKind, action: Option<RowAction>, sentence: Vec<String>) -> Self {
        Self {
            kind,
            label: None,
            icon: None,
            tone: None,
            action,
            sentence,
            cause: None,
        }
    }
}

/// How a state shows: its label, icon and tone.
fn look(label: &str, icon: &'static str, tone: Tone) -> (String, &'static str, Tone) {
    (label.to_owned(), icon, tone)
}

/// The words for a state's action.
pub(crate) fn action_label(action: &RowAction) -> &'static str {
    match action {
        RowAction::Retry | RowAction::Reread => RETRY,
        RowAction::Unlock(_) => attention::UNLOCK,
        RowAction::Attend(action, _) => action.label(),
        RowAction::CheckNow => CHECK_NOW,
        RowAction::RetryNow => RETRY_NOW,
        RowAction::Settings => SETTINGS,
        RowAction::SetUpSharing => SET_UP_SHARING,
    }
}

/// The one state of a repository: the first row of Part B that holds.
pub(crate) fn repository_state(facts: &RepoFacts<'_>) -> RepoState {
    let mut state = first_row(facts);
    // A setting change keeps the row's state and adds its sentence (R-9).
    state.sentence.extend(change_sentence(facts));
    state
}

/// The first row of Part B that holds, before a setting change's sentence.
fn first_row(facts: &RepoFacts<'_>) -> RepoState {
    let name = facts.entry.name();
    cant_open(facts, &name)
        .or_else(|| setup_pending(facts))
        .or_else(|| needs_fixing(facts))
        .or_else(|| checking(facts, &name))
        .or_else(|| locked(facts))
        .or_else(|| needs_attention(facts, &name))
        .or_else(|| off_primary(facts))
        .or_else(|| rest(facts))
        .unwrap_or_else(|| unknown(facts))
}

/// Rows 1 and 2, from the registration alone.
fn cant_open(facts: &RepoFacts<'_>, repo: &str) -> Option<RepoState> {
    let sentence = |first: &str| vec![first.to_owned(), UNCHANGED.to_owned()];
    let sentence = match &facts.entry.resolution {
        _ if facts.kept => vec![kept_sentence(repo)],
        Resolution::Unavailable(code) => sentence(code.message()),
        Resolution::Failed(failure) => sentence(failure.code.message()),
        Resolution::Busy => {
            return Some(RepoState::plain(
                StateKind::BusyOpening,
                Some(RowAction::Retry),
                vec![busy_sentence(repo)],
            ));
        }
        Resolution::Unknown | Resolution::Resolved(_) => return None,
    };
    Some(RepoState::labelled(
        StateKind::CantOpen,
        look(CANT_OPEN, "circle-alert", Tone::Failure),
        Some(RowAction::Retry),
        sentence,
    ))
}

/// The sentence a setting change adds to its repository's row: it waits for
/// its pull request to merge into the primary, or it is not shared yet. A
/// first-time setup has its own row (`setup_pending`).
fn change_sentence(facts: &RepoFacts<'_>) -> Option<String> {
    let summary = &facts.entry.summary;
    let setup = summary.setup.as_ref()?;
    if setup.kind == SETUP_FIRST_TIME {
        return None;
    }
    Some(if setup.state == SETUP_PUBLISHED {
        change_waiting_sentence(primary_words(summary))
    } else {
        CHANGE_NOT_SHARED_SENTENCE.to_owned()
    })
}

/// The pull request link the row offers: the one the scheduler's last
/// inspection read for the setup the list shows. A link of another setup (a
/// cancelled or replaced one) and a setup not on its remote yet offer none
/// (R-44).
pub(crate) fn offered_link<'a>(
    entry: &'a RepositoryEntry,
    schedule: Option<&'a RepoSchedule>,
) -> Option<&'a PullRequestDto> {
    let setup = entry.summary.setup.as_ref()?;
    if setup.state != SETUP_PUBLISHED {
        return None;
    }
    let (id, link) = schedule?.inspected.as_ref()?.setup.as_ref()?;
    (*id == setup.id).then_some(link)
}

/// The row before Needs fixing, for a first-time setup: the repository has no
/// configuration until the pull request merges, so that is not a fault to
/// fix. It has no action: its menu offers the link, Cancel setup… and Check
/// now (`menu_items`). A setup that changes a configuration the repository
/// has leaves its row as it is.
fn setup_pending(facts: &RepoFacts<'_>) -> Option<RepoState> {
    let setup = facts.entry.summary.setup.as_ref()?;
    if setup.kind != SETUP_FIRST_TIME {
        return None;
    }
    let published = setup.state == SETUP_PUBLISHED;
    let (label, sentence, tone) = if published {
        (SETUP_WAITING, SETUP_WAITING_SENTENCE, Tone::Warning)
    } else {
        (
            SETUP_NOT_PUBLISHED,
            SETUP_NOT_PUBLISHED_SENTENCE,
            Tone::Muted,
        )
    };
    let mut sentence = vec![sentence.to_owned()];
    // Its activation waits on the checkout as a poll's merge does (R-40);
    // a setup not on its remote has nothing to activate.
    if published && checkout_problem(facts).is_some() {
        sentence.push(off_primary_sentence(primary_words(&facts.entry.summary)));
    }
    Some(RepoState::labelled(
        StateKind::SetupPending,
        look(label, "git-merge", tone),
        None,
        sentence,
    ))
}

/// Row 3.
fn needs_fixing(facts: &RepoFacts<'_>) -> Option<RepoState> {
    let configuration = &facts.entry.summary.configuration;
    if configuration.state == ConfigurationState::Valid {
        return None;
    }
    let mut sentence = vec![NEEDS_FIXING_SENTENCE.to_owned()];
    sentence.extend(
        configuration
            .problems
            .iter()
            .map(|problem| problem.guidance().to_owned()),
    );
    Some(RepoState::labelled(
        StateKind::NeedsFixing,
        look(NEEDS_FIXING, "triangle-alert", Tone::Warning),
        Some(RowAction::Settings),
        sentence,
    ))
}

/// Row 4: before every row that waits on the person, so an Unlock…, Retry
/// now or Check now shows that it is working (decision 8).
fn checking(facts: &RepoFacts<'_>, repo: &str) -> Option<RepoState> {
    facts.checking().then(|| {
        RepoState::labelled(
            StateKind::Checking,
            look(CHECKING, "loader-circle", Tone::Working),
            None,
            vec![checking_sentence(repo)],
        )
    })
}

/// Row 5: a live locked key, or a stored `UnlockRequired`.
fn locked(facts: &RepoFacts<'_>) -> Option<RepoState> {
    let action = match facts.schedule.map(|schedule| &schedule.phase) {
        Some(Phase::Attention(Reason::KeyLocked(key))) => RowAction::Unlock(*key),
        _ if stored_outcome(facts) == Some(PollingOutcome::UnlockRequired) => RowAction::CheckNow,
        _ => return None,
    };
    Some(RepoState::labelled(
        StateKind::Locked,
        look(LOCKED, "lock", Tone::Warning),
        Some(action),
        vec![LOCKED_SENTENCE.to_owned()],
    ))
}

/// The stored outcome, when `status::stored_applies` lets it count.
fn stored_outcome(facts: &RepoFacts<'_>) -> Option<PollingOutcome> {
    status::stored_applies(&facts.polling_facts(&facts.entry.name()))
}

/// D6's words for the row, and its detail when present.
fn row_sentence(facts: &RepoFacts<'_>) -> Vec<String> {
    let row = facts.row();
    let mut sentence = vec![row.status];
    sentence.extend(row.detail);
    sentence
}

/// The transport failure the last attempt ended in, while it still speaks:
/// checking is on and not paused, as for a stored outcome. A failed check
/// outlives pausing and switching off, and the state then reads what pausing
/// or switching off says (owner ruling, 2026-11-12).
fn last_answer<'a>(facts: &RepoFacts<'a>) -> Option<&'a TransportFailure> {
    let schedule = facts.schedule?;
    if !schedule.policy.enabled || schedule.policy.paused {
        return None;
    }
    match schedule.last.as_ref().map(|last| &last.answer) {
        Some(Answer::Transport(failure)) => Some(failure),
        _ => None,
    }
}

/// The checkout problem the scheduler's last read of the repository found.
fn checkout_problem(facts: &RepoFacts<'_>) -> Option<CheckoutProblem> {
    facts.schedule?.inspected.as_ref()?.checkout
}

/// The checkout warning, after the rows that wait on the person and before
/// the rest: merges into the primary go unnoticed while the root is off it,
/// which outranks "N to share" and "Up to date" (R-11). It has no action; a
/// repository the scheduler has not read has no `Inspected` and no warning
/// (K-5).
fn off_primary(facts: &RepoFacts<'_>) -> Option<RepoState> {
    let problem = checkout_problem(facts)?;
    let primary = primary_words(&facts.entry.summary);
    let label = match problem {
        CheckoutProblem::NotOnPrimary => not_on_primary(primary),
        CheckoutProblem::Dirty => primary_has_changes(primary),
    };
    Some(RepoState::labelled(
        StateKind::OffPrimary,
        look(&label, "git-branch", Tone::Warning),
        None,
        vec![off_primary_sentence(primary)],
    ))
}

/// Rows 7 to 12.
fn rest(facts: &RepoFacts<'_>) -> Option<RepoState> {
    // A repository waiting for an unfinished operation shows no label and
    // D6's sentence, as Settings does (R-34).
    let unfinished = matches!(
        facts.schedule.map(|schedule| &schedule.phase),
        Some(Phase::Waiting {
            why: Why::Unfinished,
            ..
        })
    );
    if let Some(schedule) = facts.schedule {
        if unfinished {
            return None;
        }
        return scheduled(facts, schedule);
    }
    if !facts.polling || facts.unplaced.is_some() {
        return None;
    }
    // Polling on, no schedule, not unplaced: no SSH shared copy.
    match &facts.entry.summary.configuration.publication_remote {
        None => Some(RepoState::labelled(
            StateKind::ThisComputer,
            look(THIS_COMPUTER, "hard-drive", Tone::Secondary),
            Some(RowAction::SetUpSharing),
            vec![THIS_COMPUTER_SENTENCE.to_owned()],
        )),
        Some(remote) => Some(RepoState::plain(
            StateKind::NotSsh,
            Some(RowAction::SetUpSharing),
            vec![not_ssh_sentence(remote)],
        )),
    }
}

/// Rows 7 to 10, for a repository with a schedule.
fn scheduled(facts: &RepoFacts<'_>, schedule: &RepoSchedule) -> Option<RepoState> {
    let unshared = &schedule.unshared;
    let unreachable = matches!(last_answer(facts), Some(TransportFailure::Unreachable))
        || matches!(
            stored_outcome(facts),
            Some(PollingOutcome::TransportUnavailable | PollingOutcome::ProtocolRejected)
        );
    if unreachable {
        return Some(RepoState::labelled(
            StateKind::CantReach,
            look(CANT_REACH, "circle-alert", Tone::Failure),
            Some(RowAction::RetryNow),
            vec![facts.row().status],
        ));
    }
    if !unshared.items.is_empty() {
        return Some(RepoState::labelled(
            StateKind::ToShare(unshared.items.len()),
            look(
                &to_share(unshared.items.len()),
                "cloud-upload",
                Tone::Warning,
            ),
            None,
            to_share_sentence(facts, &unshared.items),
        ));
    }
    if schedule.policy.paused {
        return Some(RepoState::labelled(
            StateKind::Paused,
            look(PAUSED, "pause", Tone::Muted),
            Some(RowAction::CheckNow),
            vec![PAUSED_SENTENCE.to_owned()],
        ));
    }
    let as_of = unshared.as_of?;
    Some(RepoState::labelled(
        StateKind::UpToDate,
        look(UP_TO_DATE, "circle-check", Tone::Success),
        None,
        vec![up_to_date_sentence(&ago(as_of, facts.now))],
    ))
}

/// Row 13: no label, and D6's sentence, or nothing while polling is off.
fn unknown(facts: &RepoFacts<'_>) -> RepoState {
    let sentence = if facts.polling {
        vec![facts.row().status]
    } else {
        Vec::new()
    };
    RepoState::plain(StateKind::Unknown, None, sentence)
}

/// The tooltip, and with " " the row's accessible description: the state's
/// sentence, the folder, the main branch when known and the shared copy
/// when there is one. Nothing else (P7).
pub(crate) fn repository_tooltip(facts: &RepoFacts<'_>, state: &RepoState) -> Vec<String> {
    let mut lines = Vec::new();
    let sentence = sentence_line(state);
    if !sentence.is_empty() {
        lines.push(sentence);
    }
    lines.push(folder_line(&facts.entry.summary.root));
    lines.extend(
        facts
            .entry
            .summary
            .configuration
            .primary_branch
            .as_deref()
            .map(main_branch_line),
    );
    lines.extend(facts.shared_copy.map(shared_copy_line));
    lines
}

#[cfg(test)]
#[path = "repository_state_tests.rs"]
mod tests;
