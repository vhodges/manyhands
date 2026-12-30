//! Human output of C4's collaboration verbs. Every result keeps C2's
//! success and refusal lines. C4 adds what its data and codes need:
//!
//! - a conflict's `conflict:` line, and the `conflict show` command that
//!   looks at it;
//! - a pull-only refusal's `local commit:` line for each commit it lists, and
//!   a note when the list is not all of them;
//! - a comment's note on what publishing it publishes;
//! - a local-context sync's state, reason and next action (R-37);
//! - for `remote_branch_deleted`, three `next:` lines: cancel the request that
//!   holds the reservation, send it again, which ends it cancelled and
//!   releases the reservation, then prepare the republish (Task 2b's ruling).
//!   For a `conflict resolve` that request is the one holding the
//!   synchronization, not the resolve;
//! - for `remote_branch_deleted` of an `operation resume`, which offers no
//!   cancellation because a resume stops at no safe point, a note that the
//!   publication's own request holds the reservation and how to free it,
//!   and the `item republish --prepare` line when the item is known
//!   (controller ruling, Task 12a);
//! - for a `busy` `item republish`, a note before the retry line: the
//!   reservation may be held by an earlier `item sync` of the item that was
//!   refused, and no public read names that request, so the note says to
//!   cancel it with its ID (controller ruling, Task 10);
//! - for the no-op preview of `item republish`, the `item sync` to run first,
//!   because the library offers no recovery action that names a sync. That
//!   is not this module's code: it is `human_admin::republish_noop`, called
//!   from `render::prepare_output`, because a preview is not a mutation
//!   result and `tests/cli_remote.rs` mounts `render.rs` but not this module;
//! - for `original_request_required` of `operation resume`, a `next:` line
//!   naming the request, and the supersede note when that request's remote
//!   resolution has written paths only;
//! - for `original_request_required` of `conflict resolve`, the same
//!   `next:` line and a note that the attempt's written paths were edited,
//!   because that is the only way a resolve meets it;
//! - for `external_change` of `conflict resolve` on a conflict whose attempt
//!   has written paths, the note that a hand-edited file must be restored to
//!   the request's resolution before the request is sent again;
//! - for `conflict show`, the conflict's state, next step and paths. A side
//!   is content, so only JSON carries it.
//!
//! Where a `next:` line C4 prints renders a recovery action the library
//! offered, it is that action in full, in place of C2's line for it. Some
//! are built from the result's data or code instead, because no recovery
//! action names their command: `conflict show` from a conflict's next step,
//! `item republish --prepare` from `remote_branch_deleted`, and the `item
//! sync` of the republish no-op preview (`human_admin.rs`). None of these
//! adds a result code or a recovery-action kind (decision 8).

use crate::{
    human_admin::REPUBLISH,
    render::{self, Human, Output, field, note_lines, quoted},
};
use manyhands::{
    repository::*,
    results::{Envelope, RecoveryActionKind, ResultCode},
};

/// What the CLI read beside the envelope, which the envelope cannot say.
#[derive(Default)]
pub struct Seen {
    /// The request an `original_request_required` names owns a remote
    /// resolution attempt whose paths are written and not committed: a
    /// new `conflict resolve` may supersede it while those paths are
    /// unchanged (decision 18).
    pub supersedable: bool,
    /// A `conflict resolve` was refused as `external_change` on a conflict
    /// whose attempt has written paths (`historical`, R-39): one of them may
    /// have been edited by hand.
    pub written: bool,
    /// The item a `conflict resolve` that met a deleted remote branch was
    /// synchronizing, which its envelope does not name.
    pub item: Option<String>,
    /// The operation a `conflict resolve` named when it failed on the file
    /// system after writing a path (`internal_error` with a durable write
    /// and no conflict data): `conflict show` of it reads the way on.
    pub stopped_after_write: Option<String>,
}

const RESERVATION_NOTE: &str = "the refused request keeps its reservation until it is cancelled; sending it again then ends it and releases the reservation.";
/// What a synchronization that published past a conflict with the primary
/// tells (the branch is left to whoever works it next).
fn primary_merge_note(paths: &[String]) -> String {
    let paths: Vec<String> = paths.iter().map(|path| field(path)).collect();
    format!(
        "published without merging the primary: it conflicts with this branch in {}; merge it before the branch is closed.",
        paths.join(", ")
    )
}

/// What a published comment also publishes (design, Human Output).
const PUBLICATION_NOTE: &str = "publishing the comment also publishes this item's other checkpointed work; unsaved drafts are not included.";
/// A pull-only refusal that lists the newest of the local commits only.
const MORE_COMMITS_NOTE: &str = "more local commits are not listed";
/// Said when the refusal lists no commit: the push endpoint, not the person's
/// primary branch, is what is out of step.
const NO_COMMITS_NOTE: &str = "no local-only commits are listed; the push endpoint is out of step with the fetch, so run repo sync again";
const SUPERSEDE_NOTE: &str =
    "a new conflict resolve may supersede its resolution while the paths it wrote are unchanged.";
/// A `conflict resolve` refused with `original_request_required`: the
/// library answers so only when the attempt's written paths changed, and
/// without a change a new request supersedes the attempt.
///
/// The library's rule (`integration/resolution.rs`, `remote/sync.rs`): a path
/// the request has written must hold its result; only a path it has not
/// written yet may hold its conflicted content.
const EDITED_NOTE: &str = "the attempt's written paths were edited by hand. Restore each file the request wrote to the request's resolution; a file it has not written yet may keep its conflicted content. Then send that request again, or a new conflict resolve may supersede it.";
/// A `conflict resolve` refused with `external_change` on an attempt with
/// written paths. The JSON message stays the code's own (Global
/// Constraints), so this is where the way out is told.
const HAND_EDIT_NOTE: &str = "a resolved file edited by hand must be restored to the request's resolution before the request is sent again.";
const CLOSURES_NOTE: &str =
    "two clones closed this ticket differently; repair it outside Manyhands.";
pub const RESOLVE: &str = "conflict resolve";
const RESUME: &str = "operation resume";
/// An `operation resume` refused as `remote_branch_deleted`. A resume stops
/// at no safe point, so the library offers no `request.cancel`, and no
/// public read gives the ID of the request that holds the reservation: the
/// note says which request that is and what frees it (controller ruling,
/// Task 12a).
const RESUME_DELETED_NOTE: &str = "the request that started this publication, its comment add or item sync, still holds the reservation: run request cancel with that request's ID, then send that request once more, then run item republish.";
/// A `busy` `item republish`. Its reservation can be held by an `item sync`
/// of the same item that was refused as `remote_branch_deleted`, which keeps
/// it until it is cancelled (design, Republish). No public read gives that
/// request's ID, so the note says where it comes from.
const BUSY_REPUBLISH_NOTE: &str = "if an earlier item sync of this item was refused, its request still holds the reservation: run request cancel with that request's ID, then send that request once more, before retrying this request.";

/// How a request whose command cannot be named is sent again.
pub fn resend(request: &str) -> String {
    format!(
        "send request {} again with its original command and input",
        field(request)
    )
}

/// The `next:` lines of `remote_branch_deleted`, without their prefix:
/// cancel the request that holds the reservation, send it again (`again`,
/// when its command can be named), then prepare the republish of the item.
/// The republish line needs the repository and the item.
pub fn branch_deleted(
    root: Option<&str>,
    item: Option<&str>,
    request: &str,
    again: Option<String>,
) -> Vec<String> {
    let mut lines = vec![
        format!(
            "manyhands-cli request cancel --request-id {}",
            field(request)
        ),
        again.unwrap_or_else(|| resend(request)),
    ];
    if let (Some(root), Some(item)) = (root, item) {
        lines.push(republish(root, item));
    }
    lines
}

/// The `item republish` preview of `item` in the repository at `root`.
pub(crate) fn republish(root: &str, item: &str) -> String {
    format!(
        "manyhands-cli item republish --repo {} --id {} --prepare",
        quoted(root),
        field(item)
    )
}

/// The `conflict:` line of a conflict's next step, and the command that
/// shows the conflict when the repository is known.
pub fn conflict(next: &ConflictNextDto, root: Option<&str>) -> (String, Option<String>) {
    let operation = field(&next.operation_id);
    (
        format!(
            "conflict: operation {operation} stopped on a conflict; next action: {}",
            next.next_action.as_str()
        ),
        root.map(|root| show_line(root, &operation)),
    )
}

/// The `conflict show` of `operation` in the repository at `root`.
fn show_line(root: &str, operation: &str) -> String {
    format!(
        "manyhands-cli conflict show --repo {} --operation-id {}",
        quoted(root),
        field(operation)
    )
}

/// The command that sends `request` again, when the envelope is that
/// request's own and its command and selectors can be named in full.
fn again(envelope: &Envelope<MutationDataDto>, request: &str) -> Option<String> {
    if envelope.request_id.as_deref() != Some(request) {
        return None;
    }
    let root = quoted(envelope.scope.repository.as_deref()?);
    let request = field(request);
    match envelope.command.as_str() {
        "item sync" => Some(format!(
            "manyhands-cli item sync --repo {root} --id {} --request-id {request}",
            field(envelope.scope.item_id.as_deref()?)
        )),
        "repo sync" => Some(format!(
            "manyhands-cli repo sync --repo {root} --request-id {request}"
        )),
        _ => None,
    }
}

/// The note on the reservation `request` holds. A refused request that holds
/// its own reservation says so. A `conflict resolve` holds none: the request
/// that does is the synchronization's or the comment's, so the note names it.
fn reservation_note(envelope: &Envelope<MutationDataDto>, request: &str) -> String {
    if envelope.request_id.as_deref() == Some(request) {
        return RESERVATION_NOTE.into();
    }
    RESERVATION_NOTE.replacen(
        "the refused request",
        &format!("request {}", field(request)),
        1,
    )
}

/// The request a recovery action names, when it names one.
fn named(arguments: &serde_json::Map<String, serde_json::Value>) -> Option<&str> {
    arguments.get("request_id")?.as_str()
}

/// The `request.retry` actions that name a request other than the
/// envelope's own, with their index in `recovery`: the request an
/// `original_request_required` sends the caller back to.
pub fn other_requests(envelope: &Envelope<MutationDataDto>) -> impl Iterator<Item = (usize, &str)> {
    envelope
        .recovery
        .iter()
        .enumerate()
        .filter(|(_, action)| action.action == RecoveryActionKind::RequestRetry)
        .filter_map(|(index, action)| Some((index, named(&action.arguments)?)))
        .filter(|(_, request)| envelope.request_id.as_deref() != Some(*request))
}

/// What C4 adds to one result.
#[derive(Default)]
struct Lines {
    /// The data, shown in place of C2's field list.
    data: Vec<String>,
    /// `next:` lines, without the prefix.
    next: Vec<String>,
    notes: Vec<String>,
    /// Notes of a refusal that come before C2's `next:` lines for its
    /// recovery actions, because they say what to do before the first.
    lead: Vec<String>,
    /// The recovery actions a `next:` line above renders.
    rendered: Vec<usize>,
    /// Whether `data` replaces C2's field list.
    replaces_fields: bool,
}

impl Lines {
    fn of(envelope: &Envelope<MutationDataDto>, seen: &Seen) -> Self {
        let root = envelope.scope.repository.as_deref();
        let mut lines = Self::default();
        let step = |lines: &mut Self, next: &ConflictNextDto| {
            let (line, show) = conflict(next, root);
            lines.data.push(line);
            lines.next.extend(show);
        };
        match &envelope.data {
            Some(MutationDataDto::SynchronizationConflict(data)) => {
                lines.replaces_fields = true;
                step(&mut lines, &data.conflict);
            }
            Some(MutationDataDto::PrimaryLocalCommits(data)) => {
                // Shown in place of the field list, which would not escape
                // a summary as a field of its own line. Even with no commit
                // to list the data is shown, and so left out of that list.
                lines.replaces_fields = true;
                lines.data.extend(data.local_commits.iter().map(|commit| {
                    format!(
                        "local commit: {} {}",
                        field(commit.oid.get(..7).unwrap_or(&commit.oid)),
                        field(&commit.summary)
                    )
                }));
                if data.local_commits.is_empty() {
                    lines.notes.push(NO_COMMITS_NOTE.into());
                }
                if !data.complete {
                    lines.notes.push(MORE_COMMITS_NOTE.into());
                }
            }
            // The link a ticket's pull request is opened by, as `ticket show`
            // and the closure verbs print it, in place of its fields.
            Some(MutationDataDto::PullRequestLink(data)) => {
                lines.replaces_fields = true;
                let link = manyhands::forge::PullRequestLink {
                    source: data.pull_request.source.clone(),
                    target: data.pull_request.target.clone(),
                    forge: None,
                    url: data.pull_request.url.clone(),
                };
                lines.data.push(field(&link.human_line()));
            }
            // A branch published without the primary merged into it, in
            // place of the fields.
            Some(MutationDataDto::PrimaryMergeConflict(data)) => {
                lines.replaces_fields = true;
                if let Some(pull_request) = &data.pull_request {
                    let link = manyhands::forge::PullRequestLink {
                        source: pull_request.source.clone(),
                        target: pull_request.target.clone(),
                        forge: None,
                        url: pull_request.url.clone(),
                    };
                    lines.data.push(field(&link.human_line()));
                }
                lines.notes.push(primary_merge_note(&data.paths));
            }
            Some(MutationDataDto::Comment(comment)) => {
                // Only a checkpointed comment is published, so only a
                // result that carries one has something to say about it.
                lines.notes.push(PUBLICATION_NOTE.into());
                if let Some(warning) = &comment.primary_merge_conflict {
                    lines.notes.push(primary_merge_note(&warning.paths));
                }
                if let Some(next) = &comment.conflict {
                    step(&mut lines, next);
                }
            }
            Some(MutationDataDto::ConflictResolution(ConflictResolutionMutationDto {
                conflict: Some(next),
                ..
            })) => step(&mut lines, next),
            Some(MutationDataDto::LocalContextSync(data)) => {
                lines.replaces_fields = true;
                lines.data.extend([
                    format!("state: {}", data.state.as_str()),
                    format!("reason: {}", data.reason.as_str()),
                    format!("next action: {}", data.next_action.as_str()),
                ]);
            }
            _ => {}
        }
        // A synchronization that can't tell whether the remote holds the item's
        // branch is final and offers the repair read.
        if let Some((index, action)) = envelope
            .recovery
            .iter()
            .enumerate()
            .find(|(_, action)| action.action == RecoveryActionKind::RemoteHistory)
        {
            let named = action
                .arguments
                .get("root")
                .and_then(|value| value.as_str());
            if let Some(root) = named.or(root) {
                lines.rendered.push(index);
                lines.next.push(crate::history::remote_history_line(root));
                lines.notes.push(crate::history::SYNC_NOTE.into());
            }
        }
        match envelope.code {
            ResultCode::RemoteBranchDeleted => {
                let cancel = envelope
                    .recovery
                    .iter()
                    .enumerate()
                    .filter(|(_, action)| action.action == RecoveryActionKind::RequestCancel)
                    .find_map(|(index, action)| Some((index, named(&action.arguments)?)));
                if let Some((index, request)) = cancel {
                    lines.rendered.push(index);
                    // A `conflict resolve` names no item: the conflict read does.
                    let item = envelope.scope.item_id.as_deref().or(seen.item.as_deref());
                    lines.next.extend(branch_deleted(
                        root,
                        item,
                        request,
                        again(envelope, request),
                    ));
                    lines.notes.push(reservation_note(envelope, request));
                } else if envelope.command == RESUME {
                    // The resume's scope names no item when it took up a
                    // comment's publication; the comment's data does.
                    let item = envelope.scope.item_id.as_deref().or(match &envelope.data {
                        Some(MutationDataDto::Comment(comment)) => Some(comment.item_id.as_str()),
                        _ => None,
                    });
                    if let (Some(root), Some(item)) = (root, item) {
                        lines.next.push(republish(root, item));
                    }
                    lines.notes.push(RESUME_DELETED_NOTE.into());
                }
            }
            ResultCode::OriginalRequestRequired => {
                let mut requests = Vec::new();
                for (index, request) in other_requests(envelope) {
                    lines.rendered.push(index);
                    requests.push(request.to_owned());
                }
                if let Some(MutationDataDto::LocalContextSync(LocalContextSyncMutationDto {
                    required_request_id: Some(required),
                    ..
                })) = &envelope.data
                    && !requests.contains(required)
                {
                    requests.push(required.clone());
                }
                lines
                    .next
                    .extend(requests.iter().map(|request| resend(request)));
                if envelope.command == RESOLVE {
                    lines.notes.push(EDITED_NOTE.into());
                } else if seen.supersedable {
                    lines.notes.push(SUPERSEDE_NOTE.into());
                }
            }
            ResultCode::ExternalChange if seen.written => {
                lines.notes.push(HAND_EDIT_NOTE.into());
            }
            // No recovery action names `conflict show`, so the line is built
            // from the operation the request named (decision 8).
            ResultCode::InternalError => {
                if let (Some(root), Some(operation)) = (root, &seen.stopped_after_write) {
                    lines.next.push(show_line(root, operation));
                }
            }
            ResultCode::Busy if envelope.command == REPUBLISH => {
                lines.lead.push(BUSY_REPUBLISH_NOTE.into());
            }
            _ => {}
        }
        lines
    }

    fn is_empty(&self) -> bool {
        // Data that replaces the field list is shown, whatever it holds.
        !self.replaces_fields
            && self.data.is_empty()
            && self.next.is_empty()
            && self.notes.is_empty()
            && self.lead.is_empty()
    }

    /// The data and `next:` lines, each ended.
    fn body(&self) -> String {
        let mut out = String::new();
        for line in &self.data {
            out.push_str(line);
            out.push('\n');
        }
        for line in &self.next {
            out.push_str("next: ");
            out.push_str(line);
            out.push('\n');
        }
        out
    }

    fn notes(&self) -> String {
        note_lines(&self.notes)
    }

    /// The notes that precede a refusal's recovery lines.
    fn lead(&self) -> String {
        note_lines(&self.lead)
    }
}

fn put(out: &mut String, label: &str, value: &str) {
    out.push_str(label);
    out.push_str(": ");
    out.push_str(&field(value));
    out.push('\n');
}

/// The human output of `conflict show`: the state, the next step and each
/// path with its kind, structure and token (design, Human Output).
///
/// `display_path` is printed as the library escaped it (R-11), so it is
/// printed once through `field`, which leaves that text as it is and only
/// escapes a raw control, which the library never emits. A path comes last
/// on its line, so a name that looks like another field cannot forge one.
/// A side is content, and only `--json` prints it, so a terminal is never
/// repainted by what a conflict holds.
pub fn conflict_show(data: &ConflictDto) -> Human {
    let mut stdout = String::new();
    put(&mut stdout, "operation", &data.operation_id);
    if let Some(comment) = &data.comment_operation_id {
        put(&mut stdout, "comment operation", comment);
    }
    put(&mut stdout, "target", data.target.as_str());
    if let Some(item) = &data.item_id {
        put(&mut stdout, "item", item);
    }
    put(&mut stdout, "stage", data.stage.as_str());
    put(&mut stdout, "state", data.state.as_str());
    put(&mut stdout, "next action", data.next_action.as_str());
    if let Some(request) = &data.request_id {
        put(&mut stdout, "request", request);
    }
    put(
        &mut stdout,
        "observation",
        data.observation.as_deref().unwrap_or("-"),
    );
    if data.historical {
        put(&mut stdout, "historical", "yes");
    }
    for path in &data.paths {
        put(
            &mut stdout,
            "path",
            &format!(
                "kind={} structure={} token={} display={}",
                path.kind.as_str(),
                path.structure.as_str(),
                path.token,
                path.display_path
            ),
        );
    }
    let mut notes = Vec::new();
    if data
        .paths
        .iter()
        .any(|path| path.structure == ConflictPathStructure::IncompatibleClosures)
    {
        notes.push(CLOSURES_NOTE.to_owned());
    }
    Human { stdout, notes }
}

/// The human output of a collaboration verb's result: C2's, with C4's lines.
pub fn output(envelope: &Envelope<MutationDataDto>, supplied: bool, seen: &Seen) -> Output {
    let lines = Lines::of(envelope, seen);
    if lines.is_empty() {
        return render::mutation_output(false, envelope, supplied);
    }
    // C2's lines, with the field list left out where C4's lines show the data.
    let mut shown = envelope.clone();
    if lines.replaces_fields {
        shown.data = None;
    }
    // C2's lines for the actions C4 did not render.
    let recovery = envelope
        .recovery
        .iter()
        .enumerate()
        .filter(|(index, _)| !lines.rendered.contains(index))
        .map(|(_, action)| action.clone())
        .collect();
    // The lead is printed before the recovery lines the refusal carries.
    render::compact(
        &shown,
        supplied,
        &lines.body(),
        &lines.lead(),
        recovery,
        &lines.notes(),
    )
}

#[cfg(test)]
#[path = "human_collaboration_tests.rs"]
mod tests;
