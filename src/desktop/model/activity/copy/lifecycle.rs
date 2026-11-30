//! The lifecycle dialog's pull-request words (Wave 06 Cycle 06, Part F
//! items 5 to 7, Part C item 5): the titles, each outcome's header and
//! lines, the Ask stage's lists and the `setup_pending` sentence. A constant,
//! or a formatting function for a string with values.
//!
//! Every header and line is the design's, for the owner's eye (R-18, R-19),
//! the withdraw's among them (Part F items 4 to 7, the tables of record).
//! None of them says a merge into the primary branch or a sharing of it:
//! nothing reaches it on a pull-request path (Ruling 0-1).

/// The titles of a pull-request close (Ask is `close_title`'s).
pub(crate) const RECORDING_THE_CLOSURE: &str = "Recording the closure\u{2026}";
/// Failed, a pull-request promote.
pub(crate) const COULDNT_FINISH_APPROVING: &str = "Couldn't finish approving";
/// Ask, a pull-request promote, naming the item's short ID.
pub(crate) fn approve_for_pull_request_title(short: &str) -> String {
    format!("Approve {short} for a pull request?")
}

/// The titles of a withdraw: Ask names the item's short code or ID, Running
/// and Failed are fixed, and Done is the outcome's own header
/// (`CLOSURE_WITHDRAWN`).
pub(crate) fn withdraw_title(short: &str) -> String {
    format!("Withdraw the closure of {short}?")
}
pub(crate) const WITHDRAWING: &str = "Withdrawing\u{2026}";
pub(crate) const COULDNT_WITHDRAW: &str = "Couldn't withdraw the closure";

/// The titles of a cleanup (Part F item 5): Ask names the item's short code
/// or ID, Running and Failed are fixed, and Done is the outcome's own header
/// (`CLEANED_UP`).
pub(crate) fn clean_up_title(short: &str) -> String {
    format!("Clean up {short}?")
}
pub(crate) const CLEANING_UP_TITLE: &str = "Cleaning up\u{2026}";
pub(crate) const COULDNT_CLEAN_UP: &str = "Couldn't clean up";
/// What a pull-request path's running stages read where the words are the
/// dialog's own: `publishing` ("Sharing the branch…"). Its `recording` is
/// `RECORDING_THE_CLOSURE`, and a cleanup's `cleaning_up` `CLEANING_UP_TITLE`.
pub(crate) const SHARING_THE_BRANCH: &str = "Sharing the branch\u{2026}";
/// What a running request reads at its `writing` stage, whatever its intent
/// (F3), and a post's own `writing` words.
pub(crate) const SAVING: &str = "Saving\u{2026}";
/// What the words call the remote where none is known.
pub(crate) const THE_REMOTE: &str = "the remote";
/// What a withdraw's `recording` stage reads, which only a rerun, retry,
/// resend or resume reports (Ruling 6a-4; for the owner's eye): it lights
/// the withdraw's own second step.
pub(crate) const WITHDRAWING_THE_CLOSURE: &str = "Withdrawing the closure\u{2026}";

/// The outcome headers of a pull-request close and a new branch.
pub(crate) const CLOSURE_RECORDED: &str = "Closure recorded";
pub(crate) const CLOSURE_RECORDED_ON_NEW_BRANCH: &str = "Closure recorded on a new branch";
pub(crate) const ALREADY_CLOSING: &str = "Already closing";
/// A close's `ticket_closed`, in the withdraw's words (decision 9).
pub(crate) const ALREADY_CLOSED: &str = "Already closed";
/// A deleted shared branch, for a close, a new branch and a promote.
pub(crate) const BRANCH_DELETED: &str = "Its branch was deleted";
/// The outcome headers of a withdraw. A withdraw's `ticket_closed` reads
/// `ALREADY_CLOSED`, and its deleted branch `BRANCH_DELETED`.
pub(crate) const CLOSURE_WITHDRAWN: &str = "Closure withdrawn";
pub(crate) const NOTHING_TO_WITHDRAW: &str = "Nothing to withdraw";
/// The outcome header of a cleanup that finished.
pub(crate) const CLEANED_UP: &str = "Cleaned up";
/// The outcome headers of a pull-request promote.
pub(crate) const READY_FOR_A_PULL_REQUEST: &str = "Ready for a pull request";
pub(crate) const ALREADY_APPROVED: &str = "Already approved";
/// The primary branch `primary` already holds the document.
pub(crate) fn already_in(primary: &str) -> String {
    format!("Already in {primary}")
}

/// The outcome lines.
pub(crate) fn recorded_on(branch: &str) -> String {
    format!("Recorded on {branch}.")
}
pub(crate) fn shared_with(remote: &str) -> String {
    format!("Shared with {remote}.")
}
pub(crate) const SHARING_IS_PENDING: &str = "Sharing is pending: share the ticket to finish.";
pub(crate) const OLD_COPY_REMOVED: &str = "The old copy was removed.";
pub(crate) const BRANCH_HOLDS_A_CLOSURE: &str = "The branch already holds a closure.";
pub(crate) fn primary_holds_a_closure(primary: &str) -> String {
    format!("{primary} already holds a closure of this ticket.")
}
pub(crate) fn branch_gone_close_again(remote: &str) -> String {
    format!(
        "Its branch is gone from {remote}. Close the ticket again to record the closure on a new branch."
    )
}
/// A withdraw's lines (Part F item 7, decisions 9 and 10, Ruling 6a-8).
pub(crate) const BRANCH_HOLDS_NO_CLOSURE: &str = "The branch holds no closure.";
pub(crate) const PULL_REQUEST_STAYS_OPEN: &str =
    "The pull request stays open: decline it on the forge, or close the ticket again later.";
pub(crate) fn primary_holds_the_closure(primary: &str) -> String {
    format!("{primary} already holds the closure, so it can't be withdrawn.")
}
/// A withdraw's `ticket_closed` whose data cannot tell the primary's closure
/// from the shared branch's (Ruling 6a-8).
pub(crate) fn primary_or_branch_holds_a_closure(primary: &str) -> String {
    format!(
        "{primary} or the ticket's shared branch already holds a closure, so it can't be withdrawn."
    )
}
pub(crate) fn branch_gone_withdraw_again(remote: &str) -> String {
    format!("Its branch is gone from {remote}. Republish it, then withdraw again.")
}
pub(crate) const REPUBLISH_TO_SHARE_THE_WITHDRAWAL: &str = "Republish it to share the withdrawal.";
pub(crate) fn withdrawn_on(branch: &str) -> String {
    format!("Withdrawn on {branch}.")
}
/// A cleanup's lines (Part F item 7): what became of the branch on the
/// remote, then the copy on this computer. `branch` is the item's branch
/// where the dialog knows it, else the words say "the branch".
pub(crate) fn deleted_on(branch: Option<&str>, remote: &str) -> String {
    format!("Deleted {} on {remote}.", branch.unwrap_or("the branch"))
}
pub(crate) fn already_gone_from(branch: Option<&str>, remote: &str) -> String {
    match branch {
        Some(branch) => format!("{branch} was already gone from {remote}."),
        None => format!("The branch was already gone from {remote}."),
    }
}
pub(crate) const NO_REMOTE_BRANCH: &str = "No remote branch to delete.";
pub(crate) const COPY_REMOVED: &str = "Removed the copy on this computer.";
/// What a cleanup that stopped says of why, by its `pending` value (Part F
/// item 7; for the owner's eye).
pub(crate) const CLEANUP_CANCELLED: &str = "The cleanup was stopped before it finished.";
pub(crate) const CLEANUP_NEEDS_RECOVERY: &str =
    "The cleanup stopped, and the repository needs attention before it can finish.";
pub(crate) const CLEANUP_CONFIGURATION_CHANGED: &str = "The publication remote or the primary branch changed since the cleanup began. Restore it, then retry.";
pub(crate) const CLEANUP_BUSY: &str =
    "Another operation holds the repository. Retry once it has finished.";
pub(crate) const CLEANUP_POLL_YIELDING: &str =
    "A check for others' changes holds the repository. Retry once it has finished.";
pub(crate) fn branch_gone_approve_again(remote: &str) -> String {
    format!("Its branch is gone from {remote}. Republish it, then approve again.")
}
/// A close whose publication remote changed after its commit was written
/// (decision 10).
pub(crate) const REMOTE_CHANGED: &str =
    "The remote changed, so the branch wasn't shared: share the ticket to finish.";
pub(crate) const ALREADY_SHARED_BRANCH: &str = "Already shared.";
pub(crate) const SAVES_SINCE_SHARED: &str = "Saves made since were shared.";
pub(crate) fn primary_holds_the_document(primary: &str) -> String {
    format!("{primary} already holds this document.")
}
/// Share…, which a stop at a changed remote offers (decision 10): the
/// item's share request.
pub(crate) const SHARE_ITEM: &str = "Share\u{2026}";

/// The Ask stage's leads. A close's is the direct close's.
pub(crate) const LEAD_APPROVE: &str = "Approving runs these steps in order. If one fails, it stops there and nothing after it happens.";
/// A cleanup's, for the owner's eye.
pub(crate) const LEAD_CLEANUP: &str =
    "Cleaning up runs this step. If it fails, it stops there and nothing after it happens.";
/// A withdraw's, for the owner's eye.
pub(crate) const LEAD_WITHDRAW: &str = "Withdrawing runs these steps in order. If one fails, it stops there and nothing after it happens.";
/// The Ask stage's facts: the branch, the remote and the tip that is shared
/// (Part F item 6).
pub(crate) fn branch_line(branch: &str) -> String {
    format!("Branch: {branch}")
}
pub(crate) fn remote_line(remote: Option<&str>) -> String {
    format!("Remote: {}", remote.unwrap_or("none"))
}
pub(crate) fn tip_line(oid: &str) -> String {
    format!("Shared tip: {}", short_oid(oid))
}
/// What a new branch leaves behind, which the primary does not hold.
pub(crate) fn primary_lacks(primary: &str) -> String {
    format!("{primary} doesn't hold these changes")
}
pub(crate) fn old_copy_line(oid: &str) -> String {
    format!("The old copy, at {}, is removed.", short_oid(oid))
}
/// A commit's first eight characters.
pub(crate) fn short_oid(oid: &str) -> &str {
    oid.get(..8).unwrap_or(oid)
}

/// A lifecycle prepare or confirm answered `setup_pending` (R-27): the
/// repository's setting change has not merged yet, and `verb` waits for it.
pub(crate) fn setup_pending(repository: &str, verb: &str, primary: &str) -> String {
    format!(
        "A setting change in {repository} hasn't merged yet. {verb} waits until a check sees it on {primary}."
    )
}
pub(crate) const VERB_CLOSING: &str = "Closing";
pub(crate) const VERB_APPROVING: &str = "Approving";
pub(crate) const VERB_WITHDRAWING: &str = "Withdrawing the closure";
pub(crate) const VERB_CLEANING_UP: &str = "Cleaning up";
/// A withdraw's steps (Table F3): it has no Save step, and it brings in the
/// primary and shares before it withdraws.
pub(crate) const WITHDRAW_AND_SHARE: &str = "Withdraw the closure and share the branch";
/// A cleanup's one step (Table F3): the branch on the remote, then the copy on
/// this computer. `branch` is where the dialog knows it, and `remote` the
/// remote's name; with none (`Some(None)`) there is no remote branch to
/// delete, and with none known (`None`) the words say "the remote".
pub(crate) fn delete_and_remove_copy(branch: Option<&str>, remote: Option<Option<&str>>) -> String {
    match remote {
        Some(None) => REMOVE_THE_COPY.to_owned(),
        Some(Some(remote)) => format!(
            "Delete {} on {remote} and remove the copy on this computer",
            branch.unwrap_or("the branch")
        ),
        None => format!(
            "Delete {} on the remote and remove the copy on this computer",
            branch.unwrap_or("the branch")
        ),
    }
}
/// A cleanup's step in a repository with no publication remote.
pub(crate) const REMOVE_THE_COPY: &str = "Remove the copy on this computer";
