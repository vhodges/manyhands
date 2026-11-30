//! The lifecycle dialog's pull-request words (Wave 06 Cycle 06, Part F
//! items 5 to 7, Part C item 5): the titles, each outcome's header and
//! lines, the Ask stage's lists and the `setup_pending` sentence. A constant,
//! or a formatting function for a string with values.
//!
//! Every header and line is the design's, for the owner's eye (R-18, R-19).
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

/// The outcome headers of a pull-request close and a new branch.
pub(crate) const CLOSURE_RECORDED: &str = "Closure recorded";
pub(crate) const CLOSURE_RECORDED_ON_NEW_BRANCH: &str = "Closure recorded on a new branch";
pub(crate) const ALREADY_CLOSING: &str = "Already closing";
/// A close's `ticket_closed`, in the withdraw's words (decision 9).
pub(crate) const ALREADY_CLOSED: &str = "Already closed";
/// A deleted shared branch, for a close, a new branch and a promote.
pub(crate) const BRANCH_DELETED: &str = "Its branch was deleted";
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
