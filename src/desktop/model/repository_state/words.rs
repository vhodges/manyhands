//! What a repository's state says: its labels, its sentences and the
//! tooltip's lines, each a constant or a formatting function so tests
//! compare them (Cycle 03a, Part B). Sentence case; no text here names a
//! key or a passphrase.

use manyhands::repository::RepositorySummaryDto;

use super::{RepoFacts, RepoState};
use crate::desktop::{
    model::{
        operations::primary_name,
        polling::{AttemptTarget, status},
    },
    services::scheduler::SharedCopy,
};

pub(crate) const CANT_OPEN: &str = "Can't open";
pub(crate) const NEEDS_FIXING: &str = "Needs fixing";
/// A first-time setup whose branch is on the remote, waiting for its pull
/// request to merge (the RFC's words).
pub(crate) const SETUP_WAITING: &str = "Waiting for setup to merge";
/// A first-time setup recorded but not on the remote yet.
pub(crate) const SETUP_NOT_PUBLISHED: &str = "Setup not published yet";
pub(crate) const SETUP_WAITING_SENTENCE: &str =
    "Its setup is on a branch for a pull request. Manyhands starts checking once it merges.";
pub(crate) const SETUP_NOT_PUBLISHED_SENTENCE: &str =
    "Cancel it and add the repository again to share it.";
/// A setting change recorded but not on the remote yet (Wave 06 Cycle 06,
/// Part C item 2).
pub(crate) const CHANGE_NOT_SHARED_SENTENCE: &str = "A setting change isn't shared yet.";

/// A setting change on its branch for a pull request, waiting to merge into
/// the primary (Part C item 2).
pub(crate) fn change_waiting_sentence(primary: PrimaryName<'_>) -> String {
    format!(
        "A setting change is waiting for its pull request to merge into {}.",
        primary.text()
    )
}
/// The setup's kind for a repository with no configuration, and its state
/// once the remote holds the branch, as `repo list` reports them.
pub(crate) const SETUP_FIRST_TIME: &str = "enable";
pub(crate) const SETUP_PUBLISHED: &str = "published";

/// The label of a root checkout that is not on the primary (Wave 06 Cycle
/// 06, Part D).
pub(crate) fn not_on_primary(primary: PrimaryName<'_>) -> String {
    format!("Not on {}", primary.text())
}

/// The label of a primary with changes or an operation in progress.
pub(crate) fn primary_has_changes(primary: PrimaryName<'_>) -> String {
    match primary.known() {
        Some(name) => format!("{name} has changes"),
        None => "The primary branch has changes".to_owned(),
    }
}

/// What either checkout problem costs: a poll cannot bring a merge in, and a
/// setup does not activate (R-11, R-40).
pub(crate) fn off_primary_sentence(primary: PrimaryName<'_>) -> String {
    let name = primary.text();
    format!(
        "Merges into {name} aren't noticed until this folder is back on {name} with no changes."
    )
}
pub(crate) const LOCKED: &str = "Locked";
pub(crate) const NEEDS_ATTENTION: &str = "Needs attention";
/// D6's "Checking…", as Settings says it.
pub(crate) const CHECKING: &str = status::CHECKING;
pub(crate) const CANT_REACH: &str = "Can't reach";
/// D6's "Paused", as Settings says it.
pub(crate) const PAUSED: &str = status::PAUSED;
pub(crate) const UP_TO_DATE: &str = "Up to date";
pub(crate) const THIS_COMPUTER: &str = "This computer";

/// The primary branch's name as the words say it (Part A, R-1): the name the
/// repository's configuration gives, else the target of a first-time setup's
/// pull request, else "the primary branch", which reads correctly in every
/// sentence that names it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct PrimaryName<'a>(Option<&'a str>);

impl<'a> PrimaryName<'a> {
    /// The name when it is known.
    pub(crate) fn new(name: Option<&'a str>) -> Self {
        Self(name)
    }

    /// A known name, as the tests' fixtures have one.
    #[cfg(test)]
    pub(crate) fn named(name: &'a str) -> Self {
        Self(Some(name))
    }

    /// The name, when it is known.
    pub(crate) fn known(self) -> Option<&'a str> {
        self.0
    }

    /// The words: the name, or "the primary branch".
    pub(crate) fn text(self) -> &'a str {
        primary_name(self.0)
    }
}

/// The primary branch of `summary`, as the words name it (R-1).
pub(crate) fn primary_words(summary: &RepositorySummaryDto) -> PrimaryName<'_> {
    PrimaryName(summary.configuration.primary_branch.as_deref().or_else(|| {
        summary
            .setup
            .as_ref()
            .map(|setup| setup.pull_request.target.as_str())
    }))
}

/// The `integration` of a pull-request repository's configuration.
const PULL_REQUEST: &str = "pull_request";

/// Whether `summary`'s repository is in pull-request mode, by its
/// configuration (R-2). A configuration that cannot be read, or one with no
/// mode, is not: it gets the direct words.
pub(crate) fn is_pull_request(summary: &RepositorySummaryDto) -> bool {
    summary.configuration.integration.as_deref() == Some(PULL_REQUEST)
}

/// The repository action's words: "Update {primary}" in a pull-request
/// repository, "Share {primary}" in a direct one (R-2).
pub(crate) fn repo_sync_words(name: PrimaryName<'_>, pull_request: bool) -> String {
    let verb = if pull_request { "Update" } else { "Share" };
    format!("{verb} {}", name.text())
}

/// What the repository action does, said after "Not shared yet" (Part A,
/// item 3): "Share {primary} shares {primary}.", or in a pull-request
/// repository "Update {primary} brings in {primary} from {remote}." (without
/// "from {remote}" when no remote is named).
pub(crate) fn repo_sync_shares(
    name: PrimaryName<'_>,
    pull_request: bool,
    remote: Option<&str>,
) -> String {
    let primary = name.text();
    match (pull_request, remote) {
        (false, _) => format!("Share {primary} shares {primary}."),
        (true, Some(remote)) => format!("Update {primary} brings in {primary} from {remote}."),
        (true, None) => format!("Update {primary} brings in {primary}."),
    }
}

/// "{n} to share".
pub(crate) fn to_share(count: usize) -> String {
    format!("{count} to share")
}

/// The tail of every "can't open" sentence.
pub(crate) const UNCHANGED: &str = "Its files are unchanged. Retry, or remove it from Manyhands.";
pub(crate) const NEEDS_FIXING_SENTENCE: &str = "Its configuration needs fixing:";
/// D6's locked headline with a full stop (fact 54).
pub(crate) const LOCKED_SENTENCE: &str = "Checking is waiting for your key to be unlocked.";
pub(crate) const PAUSED_SENTENCE: &str = "Checking for updates is paused.";
pub(crate) const THIS_COMPUTER_SENTENCE: &str = "No shared copy, so changes stay on this computer.";
/// Where "Not shared yet:" begins.
pub(crate) const NOT_SHARED_YET: &str = "Not shared yet: ";
pub(crate) const SHARE_EACH: &str = "Share each from its tab or from Activity.";
/// How an item whose ID did not parse is named: it has no ID to say.
pub(crate) const UNNAMED_ITEM: &str = "an item";
/// How many items a sentence names before "and {n} more".
pub(crate) const NAMED_AT_MOST: usize = 5;

/// "{repo} is no longer registered with Manyhands. …"
pub(crate) fn kept_sentence(repo: &str) -> String {
    format!("{repo} is no longer registered with Manyhands. {UNCHANGED}")
}

/// "Manyhands was busy opening {repo}. …"
pub(crate) fn busy_sentence(repo: &str) -> String {
    format!("Manyhands was busy opening {repo}. Its files are unchanged. Retry.")
}

/// "Can't check {repo} for updates. Retry."
pub(crate) fn unreadable_sentence(repo: &str) -> String {
    format!("Can't check {repo} for updates. Retry.")
}

/// "{n} items need a look. Activity lists them."
pub(crate) fn problems_sentence(count: usize) -> String {
    match count {
        1 => "1 item needs a look. Activity lists them.".to_owned(),
        count => format!("{count} items need a look. Activity lists them."),
    }
}

/// "Checking {repo} for updates…"
pub(crate) fn checking_sentence(repo: &str) -> String {
    format!("Checking {repo} for updates\u{2026}")
}

/// "Checked {ago} · up to date".
pub(crate) fn up_to_date_sentence(ago: &str) -> String {
    format!("Checked {ago} \u{b7} up to date")
}

/// "{remote} isn't an SSH shared copy, so Manyhands can't check or share it."
pub(crate) fn not_ssh_sentence(remote: &str) -> String {
    format!("{remote} isn't an SSH shared copy, so Manyhands can't check or share it.")
}

/// " and {n} more", after the five items a sentence names.
pub(crate) fn and_more(count: usize) -> String {
    format!(" and {count} more")
}

/// The tooltip's second line.
pub(crate) fn folder_line(root: &str) -> String {
    format!("Folder: {root}")
}

/// The tooltip's third line.
pub(crate) fn main_branch_line(branch: &str) -> String {
    format!("Main branch: {branch}")
}

/// The tooltip's fourth line: the library's redacted push location.
pub(crate) fn shared_copy_line(copy: &SharedCopy) -> String {
    format!("Shared copy: {} \u{b7} {}", copy.name, copy.location)
}

/// How an item not shared yet is named: main by the primary branch's name
/// (the configured one, else the setup's target, else "the primary branch"),
/// an item by its title when it has a kind and its title is known, else by
/// its ID.
fn target_name(facts: &RepoFacts<'_>, target: &AttemptTarget) -> String {
    if target.main {
        return primary_words(&facts.entry.summary).text().to_owned();
    }
    let Some(id) = &target.item_id else {
        return UNNAMED_ITEM.to_owned();
    };
    match target.kind {
        Some(_) => (facts.titles)(id).unwrap_or_else(|| id.to_string()),
        None => id.to_string(),
    }
}

/// "Not shared yet: a, b and 2 more.", then how to share what is listed.
pub(crate) fn to_share_sentence(facts: &RepoFacts<'_>, items: &[AttemptTarget]) -> Vec<String> {
    let names: Vec<String> = items
        .iter()
        .take(NAMED_AT_MOST)
        .map(|target| target_name(facts, target))
        .collect();
    let mut first = format!("{NOT_SHARED_YET}{}", names.join(", "));
    if items.len() > NAMED_AT_MOST {
        first.push_str(&and_more(items.len() - NAMED_AT_MOST));
    }
    first.push('.');
    let mut sentence = vec![first];
    if items.iter().any(|target| !target.main) {
        sentence.push(SHARE_EACH.to_owned());
    }
    if items.iter().any(|target| target.main) {
        let summary = &facts.entry.summary;
        sentence.push(repo_sync_shares(
            primary_words(summary),
            is_pull_request(summary),
            summary.configuration.publication_remote.as_deref(),
        ));
    }
    sentence
}

/// The sentence as one line: the tooltip's first line and the menu's first
/// item. A part followed by another ends in a full stop unless it already
/// ends in terminal punctuation, since D6's statuses carry none.
pub(crate) fn sentence_line(state: &RepoState) -> String {
    let mut line = String::new();
    for (index, part) in state.sentence.iter().enumerate() {
        if index > 0 {
            line.push(' ');
        }
        line.push_str(part);
        let last = index + 1 == state.sentence.len();
        if !last && !part.ends_with(['.', '!', '?', ':', '\u{2026}']) {
            line.push('.');
        }
    }
    line
}
