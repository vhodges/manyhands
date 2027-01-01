//! The lifecycle dialog's confirm stage (D5 design, A2): the lead, the step
//! list, the whole branch's changed paths with their tags, the code note,
//! the Git line and the expiry; Confirm, by click or Enter; and a consent the
//! library refuses as stale.
//!
//! - **Steps** (handoff 2c, R-8): Save your latest edits; Share with the
//!   remote, or "Keep on this computer (sharing pending)" when publication
//!   is `pending_no_remote`; Mark as closed (closure only, "Closed by
//!   {name} · today" from the preview's `closed_by`, or "Closed by {name}"
//!   for "Already marked closed"; A4); Merge into main, or "Already in
//!   main"; Share main (omitted when local-only); Tidy up, naming what
//!   `cleanup` removes.
//! - **Paths.** One row per `changes[]` entry: its change, the path and a
//!   tag from `item_path_kind`, else `code` (R-2), and `+N −M` lines (none for a
//!   binary file). Any `code` row adds the
//!   code note.
//! - **Stale (contract 3).** The first Confirm sends the run once with the
//!   preview's confirmation. When the library refuses that consent (an
//!   answer `offers_prepare_again` takes: a stale confirmation, or
//!   `external_change` offering `request.prepare`), nothing ran: the
//!   dialog says "Something changed since you confirmed." and offers Prepare
//!   again, which shows the new summary. Confirm then queues the same
//!   request again with the new confirmation (`Worker::reconfirm`) (P2, P3).
//!
//! The summary holds paths and `closed_by`; its types derive no `Debug`.

use std::path::Path;

use gpui_kit::{
    AnyElement, App, Context, FontWeight, Hsla, InteractiveElement, IntoElement, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, TestSupportExt, Window,
    component::{ActiveTheme, Icon, h_flex, v_flex},
    div, px,
};
use manyhands::{
    canonical::{ItemKind, item_path_kind},
    repository::{
        ItemDtoKind, LifecycleChangedFileDto, LifecyclePathChangeDto, LifecyclePathChangeKind,
        LifecyclePlannedCleanupDto, LifecyclePlannedIntegration, LifecyclePlannedPublication,
        LifecyclePreviewDto, LifecycleRecording, PreviewDetailsDto, PreviewDto,
        PullRequestClosureAction,
    },
    results::ResultCode,
};

use super::{
    LifecycleDialog, Phase, Plan, closed_by, closed_by_today,
    outcome::{LifecyclePath, StepKey, lit},
    rows::{Mark, Note, StepRow, step_rows},
    text,
};
use crate::desktop::{
    assets::icon_path,
    model::activity::copy::{
        LEAD_APPROVE, LEAD_CLEANUP, LEAD_WITHDRAW, THE_REMOTE, WITHDRAW_AND_SHARE, branch_line,
        delete_and_remove_copy, old_copy_line, primary_lacks, remote_line, tip_line,
    },
    services::requests::{Lane, RequestState},
    view::confirm::{NOT_QUEUED, local_time, offers_prepare_again},
};

/// A refused consent's words (A2, Stale).
pub(crate) const STALE: &str = "Something changed since you confirmed.";
pub(crate) const SAVE_STEP: &str = "Save your latest edits";
/// Step 2 for a repository with no publication remote.
pub(crate) const KEEP_LOCAL: &str = "Keep on this computer (sharing pending)";
/// Step 2 for a repository whose publication remote is not named.
pub(crate) const SHARE_WITH_THE_REMOTE: &str = "Share with the remote";
pub(crate) const MARK_CLOSED: &str = "Mark as closed";
pub(crate) const ALREADY_MARKED: &str = "Already marked closed";
pub(crate) const TIDY_UP: &str = "Tidy up";
/// A pull-request path's steps (Part F item 3), naming the primary branch
/// and the remote; `THE_REMOTE` where the workspace knows none.
const RECORD_CLOSURE: &str = "Record the closure";
fn bring_in_and_share(primary: &str, remote: &str) -> String {
    format!("Bring in {primary} and share with {remote}")
}
fn record_on_new_branch(primary: &str) -> String {
    format!("Record the closure on a new branch from {primary}")
}
fn share_branch(remote: &str) -> String {
    format!("Share the branch with {remote}")
}
fn bring_in_and_share_branch(primary: &str, remote: &str) -> String {
    format!("Bring in {primary} and share the branch with {remote}")
}
/// The changed paths' list scrolls past this height.
const PATHS_MAX_HEIGHT: f32 = 180.;

/// One step of the list: which it is, its title and what it does. It may
/// name who closes the ticket, and derives no `Debug`.
pub(crate) struct Step {
    pub key: StepKey,
    pub title: String,
    pub note: String,
}

impl Step {
    pub(super) fn new(key: StepKey, title: impl Into<String>, note: impl Into<String>) -> Self {
        Self {
            key,
            title: title.into(),
            note: note.into(),
        }
    }
}

fn item_word(kind: ItemDtoKind) -> &'static str {
    match kind {
        ItemDtoKind::Ticket => "ticket",
        ItemDtoKind::Document => "document",
    }
}

/// The steps the preview plans, in the library's order (R-8): a closure is
/// recorded before the merge.
pub(crate) fn steps(details: &LifecyclePreviewDto) -> Vec<Step> {
    let primary = details.primary_branch.as_str();
    // The remote, where the work is shared: the library names one with
    // every `publish` publication, and none with `pending_no_remote`.
    let sharing = details
        .remote
        .as_deref()
        .filter(|_| details.publication == LifecyclePlannedPublication::Publish);
    let mut steps = vec![Step::new(
        StepKey::Save,
        SAVE_STEP,
        "Anything unsaved in this tab is saved first.",
    )];
    steps.push(match sharing {
        Some(remote) => Step::new(
            StepKey::ShareContext,
            format!("Share with {remote}"),
            "Bring in other people's changes, then send yours.",
        ),
        None => Step::new(
            StepKey::ShareContext,
            KEEP_LOCAL,
            "This repository has no remote, so nothing is sent.",
        ),
    });
    if let Some(closure) = &details.closure {
        let title = match closure.recording {
            LifecycleRecording::Record => MARK_CLOSED,
            LifecycleRecording::Existing => ALREADY_MARKED,
        };
        // `closed_by` is "Name <email>": the name is what the note says.
        let name = closure
            .closed_by
            .split_once(" <")
            .map_or(closure.closed_by.as_str(), |(name, _)| name);
        let note = match closure.recording {
            LifecycleRecording::Record => closed_by_today(name),
            LifecycleRecording::Existing => closed_by(name),
        };
        steps.push(Step::new(StepKey::MarkClosed, title, note));
    }
    steps.push(match details.integration {
        LifecyclePlannedIntegration::MergeCommit => Step::new(
            StepKey::Merge,
            format!("Merge into {primary}"),
            format!("The files below become part of {primary}."),
        ),
        LifecyclePlannedIntegration::AlreadyContained => Step::new(
            StepKey::Merge,
            format!("Already in {primary}"),
            format!("The {primary} branch already holds every change below."),
        ),
    });
    if let Some(remote) = sharing {
        steps.push(Step::new(
            StepKey::SharePrimary,
            format!("Share {primary} with {remote}"),
            format!("Send {primary} to {remote}."),
        ));
    }
    steps.push(Step::new(
        StepKey::TidyUp,
        TIDY_UP,
        tidy_note(&details.cleanup, details.remote.as_deref()),
    ));
    steps
}

impl Plan {
    /// The steps the plan shows (Part F item 3, Table F3): a direct
    /// preview's own, or a pull-request path's.
    pub(super) fn steps(&self) -> Vec<Step> {
        match self {
            Self::Direct(details) => steps(details),
            Self::PullRequestClose(details) => pull_request_steps(
                LifecyclePath::of_action(details.action),
                &details.primary_branch,
                details.remote.as_deref(),
            ),
            Self::PullRequestPromote(details) => pull_request_steps(
                LifecyclePath::PullRequestPromote,
                &details.primary_branch,
                details.remote.as_deref(),
            ),
            Self::Cleanup(details) => {
                cleanup_steps(Some(&details.branch), Some(details.remote.as_deref()))
            }
        }
    }
}

/// What the Ask stage of a pull-request path says (Part F item 6, R-35),
/// decided apart from its elements: the steps, the branch, the remote and
/// the tip that is shared; for a new branch also what the old copy holds that
/// the primary does not, and the old copy that goes. It lists no paths of a
/// merge, because nothing is integrated.
pub(super) struct Ask {
    pub steps: Vec<Step>,
    pub branch: String,
    pub remote: String,
    pub tip: Option<String>,
    /// What the primary does not hold, and the heading that says so.
    pub unheld: Vec<LifecyclePathChangeDto>,
    pub unheld_heading: Option<String>,
    pub old_copy: Option<String>,
}

impl Plan {
    /// The Ask stage of this plan, a pull-request path's.
    pub(super) fn ask(&self) -> Ask {
        let (tip, unheld, retired) = match self {
            // A new branch's `context_oid` is the old copy's tip, which its
            // old-copy line names (F7-19).
            Plan::PullRequestClose(details) => (
                details
                    .context_oid
                    .as_deref()
                    .filter(|_| details.action != PullRequestClosureAction::NewBranch),
                details.unheld.as_slice(),
                details.retired_context.as_deref(),
            ),
            Plan::PullRequestPromote(details) => {
                (Some(details.context_oid.as_str()), &[][..], None)
            }
            // The remote branch's tip is what goes; what the primary does
            // not hold is listed (F7-40).
            Plan::Cleanup(details) => (
                details.remote_context_oid.as_deref(),
                details.unheld.as_slice(),
                None,
            ),
            Plan::Direct(_) => (None, &[][..], None),
        };
        Ask {
            steps: self.steps(),
            branch: branch_line(self.branch()),
            remote: remote_line(self.remote()),
            tip: tip.map(tip_line),
            unheld: unheld.to_vec(),
            unheld_heading: (!unheld.is_empty()).then(|| primary_lacks(self.primary_branch())),
            old_copy: retired.map(old_copy_line),
        }
    }
}

/// A cleanup's one step (Table F3): the branch on the remote deleted and the
/// copy on this computer removed, naming `branch` where it is known. `remote`
/// is `None` where the workspace knows none, and `Some(None)` where the
/// repository has none.
pub(crate) fn cleanup_steps(branch: Option<&str>, remote: Option<Option<&str>>) -> Vec<Step> {
    vec![Step::new(
        StepKey::TidyUp,
        delete_and_remove_copy(branch, remote),
        "",
    )]
}

/// The steps of a pull-request path, naming the primary branch and the
/// remote: none for the direct path, whose steps are the preview's, and for
/// a cleanup, whose step is `cleanup_steps`.
pub(crate) fn pull_request_steps(
    path: LifecyclePath,
    primary: &str,
    remote: Option<&str>,
) -> Vec<Step> {
    let remote = remote.unwrap_or(THE_REMOTE);
    let save = Step::new(StepKey::Save, SAVE_STEP, "");
    let share_branch = Step::new(StepKey::ShareBranch, share_branch(remote), "");
    match path {
        LifecyclePath::PullRequestClose => vec![
            save,
            Step::new(
                StepKey::ShareContext,
                bring_in_and_share(primary, remote),
                "",
            ),
            Step::new(StepKey::RecordClosure, RECORD_CLOSURE, ""),
            share_branch,
        ],
        LifecyclePath::NewBranch => vec![
            Step::new(StepKey::RecordClosure, record_on_new_branch(primary), ""),
            share_branch,
        ],
        LifecyclePath::PullRequestPromote => vec![
            save,
            Step::new(
                StepKey::ShareContext,
                bring_in_and_share_branch(primary, remote),
                "",
            ),
        ],
        // No Save step: a withdraw offers its action on the item as it is.
        LifecyclePath::Withdraw => vec![
            Step::new(
                StepKey::ShareContext,
                bring_in_and_share(primary, remote),
                "",
            ),
            Step::new(StepKey::ShareBranch, WITHDRAW_AND_SHARE, ""),
        ],
        LifecyclePath::Direct | LifecyclePath::Cleanup => Vec::new(),
    }
}

/// What the tidy-up removes, in words: the remote branch by its remote's
/// name, when the preview names one.
pub(super) fn tidy_note(cleanup: &LifecyclePlannedCleanupDto, remote: Option<&str>) -> String {
    let on_remote = match remote {
        Some(remote) => format!("the branch on {remote}"),
        None => "the remote branch".to_owned(),
    };
    let parts: Vec<&str> = [
        (cleanup.worktree, "the working copy"),
        (cleanup.local_branch, "the local branch"),
        (cleanup.remote_branch, on_remote.as_str()),
    ]
    .into_iter()
    .filter_map(|(planned, words)| planned.then_some(words))
    .collect();
    match parts.as_slice() {
        [] => "Nothing is left to remove.".to_owned(),
        [one] => format!("Remove {one}."),
        [rest @ .., last] => format!("Remove {} and {last}.", rest.join(", ")),
    }
}

/// The changed paths `changes` list, one row each with its change and its tag
/// (R-2), in a list of its own that scrolls, so Confirm and Cancel stay in
/// view on a long branch.
fn change_rows(
    changes: Vec<(String, LifecyclePathChangeKind, Option<String>)>,
    mono: SharedString,
    muted: Hsla,
    info: Hsla,
) -> impl IntoElement + use<> {
    // Its own scroll, so Confirm and Cancel stay in view on
    // a long branch.
    v_flex()
        .id("lifecycle-paths")
        .gap_1()
        .max_h(px(PATHS_MAX_HEIGHT))
        .overflow_y_scroll()
        .children(
            changes
                .into_iter()
                .enumerate()
                .map(|(ix, (path, kind, lines))| {
                    let (words, icon) = change_words(kind);
                    let tag = path_tag(&path);
                    h_flex()
                        .id(("lifecycle-path-row", ix))
                        .test_support()
                        .gap_2()
                        .items_center()
                        .child(
                            div()
                                .id(("lifecycle-path-change", ix))
                                .test_support()
                                .aria_label(words)
                                .flex_none()
                                .child(Icon::default().path(icon_path(icon)).w(px(14.)).h(px(14.))),
                        )
                        .child(
                            text(("lifecycle-path", ix), path)
                                .min_w_0()
                                .text_xs()
                                .font_family(mono.clone()),
                        )
                        .children(lines.map(|lines| {
                            text(("lifecycle-path-lines", ix), lines)
                                .flex_none()
                                .text_xs()
                                .font_family(mono.clone())
                                .text_color(muted)
                        }))
                        .child(
                            text(("lifecycle-path-tag", ix), tag)
                                .flex_none()
                                .text_xs()
                                .text_color(if tag == "code" { info } else { muted }),
                        )
                }),
        )
}

/// A file's counts as its row shows them (`+182 −12`), or `None` for a binary
/// file, which has none.
pub(crate) fn lines_label(file: &LifecycleChangedFileDto) -> Option<String> {
    Some(format!(
        "+{} \u{2212}{}",
        file.added_lines?, file.removed_lines?
    ))
}

fn file_rows(
    files: &[LifecycleChangedFileDto],
) -> Vec<(String, LifecyclePathChangeKind, Option<String>)> {
    files
        .iter()
        .map(|file| (file.path.clone(), file.change, lines_label(file)))
        .collect()
}

/// The Git line: what Git is asked to do, in its own terms.
pub(crate) fn git_line(details: &LifecyclePreviewDto) -> String {
    let (branch, primary) = (&details.branch, &details.primary_branch);
    let mut parts = vec![match details.integration {
        LifecyclePlannedIntegration::MergeCommit => format!("merge {branch} into {primary}"),
        LifecyclePlannedIntegration::AlreadyContained => {
            format!("{branch} already in {primary}")
        }
    }];
    if details.publication == LifecyclePlannedPublication::Publish
        && let Some(remote) = &details.remote
    {
        parts.push(format!("push {remote}"));
    }
    let cleanup = &details.cleanup;
    let deleted: Vec<&str> = [
        (cleanup.worktree, "worktree"),
        (cleanup.local_branch, "local branch"),
        (cleanup.remote_branch, "remote branch"),
    ]
    .into_iter()
    .filter_map(|(planned, name)| planned.then_some(name))
    .collect();
    if !deleted.is_empty() {
        parts.push(format!("delete {}", deleted.join(", ")));
    }
    format!("Git: {}", parts.join(" \u{b7} "))
}

/// The Git line, as the dialog draws it at every stage that holds the
/// preview (A4, A5, A6).
pub(super) fn git_row(details: &LifecyclePreviewDto, cx: &App) -> impl IntoElement + use<> {
    let theme = cx.theme();
    text("lifecycle-git", git_line(details))
        .text_xs()
        .font_family(theme.mono_font_family.clone())
        .text_color(theme.muted_foreground)
}

/// A changed path's tag, by its path alone (R-2).
pub(crate) fn path_tag(path: &str) -> &'static str {
    match item_path_kind(Path::new(path)) {
        Ok(ItemKind::Ticket) => "ticket",
        Ok(ItemKind::Document) => "document",
        Ok(ItemKind::Comment) => "comment",
        Err(_) => "code",
    }
}

/// The note a branch that holds code adds.
pub(crate) fn code_note(kind: ItemDtoKind) -> String {
    format!(
        "This working copy includes code as well as the {}. All of it is merged.",
        item_word(kind)
    )
}

pub(super) fn change_words(change: LifecyclePathChangeKind) -> (&'static str, &'static str) {
    match change {
        LifecyclePathChangeKind::Added => ("added", "plus"),
        LifecyclePathChangeKind::Modified => ("modified", "pencil"),
        LifecyclePathChangeKind::Deleted => ("deleted", "minus"),
    }
}

impl LifecycleDialog {
    /// Confirm: the first run, sent once with the preview's confirmation;
    /// after Prepare again, the same request queued again with the new one.
    /// Anything but a held preview does nothing.
    pub(crate) fn confirm(&mut self, cx: &mut Context<Self>) {
        let Phase::Confirm {
            confirmation,
            preview,
        } = &self.phase
        else {
            return;
        };
        let confirmation = *confirmation;
        self.plan = Plan::of(&preview.details);
        self.following_anew();
        let worker = self.services.worker();
        let (request, attempt) = match self.confirmed {
            None => (
                worker.submit(self.intent.clone(), Lane::User, Some(confirmation), None),
                1,
            ),
            Some((request, _)) => match worker.reconfirm(request, confirmation) {
                Some(attempt) => (request, attempt),
                None => {
                    self.set_phase(Phase::Message(NOT_QUEUED), cx);
                    cx.notify();
                    return;
                }
            },
        };
        self.confirmed = Some((request, attempt));
        self.set_phase(Phase::Submitted(request), cx);
        cx.notify();
    }

    /// Enter in the dialog: Confirm on the confirm stage, Prepare again on
    /// a refused consent, and on a sent run what its outcome takes
    /// (`enter_submitted`); nothing elsewhere.
    pub(crate) fn enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.phase {
            Phase::Confirm { .. } => self.confirm(cx),
            Phase::Stale { .. } | Phase::Repaired => self.prepare(cx),
            Phase::Submitted(_) => self.enter_submitted(window, cx),
            _ => {}
        }
    }

    /// The shown run moved on: its stage lights its step (L3), and the
    /// dialog draws it again. An answer to the confirmed request that
    /// refuses the consent shows Stale, with Prepare again.
    pub(super) fn operations_changed(&mut self, cx: &mut Context<Self>) {
        // A resume sent on as the request it named: that run is followed.
        self.follow_resend(cx);
        let Phase::Submitted(shown) = self.phase else {
            return;
        };
        let attempt = self
            .services
            .operations()
            .read(cx)
            .request(shown)
            .map(|request| request.attempt);
        // The shown request sent again under its own ID (a republish's
        // follow-on, which this dialog did not send): a new run, with its
        // own Stop and none of the last one's progress.
        if let Some(attempt) = attempt {
            if self
                .attempt_seen
                .is_some_and(|(id, seen)| id == shown && attempt > seen)
            {
                self.following_anew();
            }
            self.attempt_seen = Some((shown, attempt));
        }
        let stage = match self
            .services
            .operations()
            .read(cx)
            .request(shown)
            .map(|request| &request.state)
        {
            Some(RequestState::Running {
                stage: Some(stage), ..
            }) => self.path(None, cx).zip(Some(*stage)),
            _ => None,
        };
        // Stages come in order: the latest seen is the furthest.
        self.reached = lit(self.reached, stage);
        self.read_made_ready(cx);
        cx.notify();
        let Some((request, attempt)) = self.confirmed else {
            return;
        };
        if shown != request {
            return;
        }
        let stale = {
            let operations = self.services.operations().read(cx);
            match operations.request(request) {
                // The model holds an earlier attempt until this one's
                // `Queued` event arrives.
                Some(asked) if asked.attempt == attempt => match &asked.state {
                    RequestState::Finished(_, code, _, recovery, message)
                        if offers_prepare_again(*code, recovery) =>
                    {
                        Some((*code, message.clone()))
                    }
                    _ => None,
                },
                _ => None,
            }
        };
        if let Some((code, message)) = stale {
            self.set_phase(Phase::Stale { code, message }, cx);
            cx.notify();
        }
    }

    /// The confirm stage: lead, steps, changed paths, code note, Git line
    /// and expiry.
    pub(super) fn confirm_body(&self, preview: &PreviewDto, cx: &App) -> AnyElement {
        let theme = cx.theme();
        let (muted, mono, info) = (
            theme.muted_foreground,
            theme.mono_font_family.clone(),
            theme.info,
        );
        let lead = match (self.heading.kind, &preview.details) {
            (_, PreviewDetailsDto::PullRequestPromotion(_)) => LEAD_APPROVE,
            (_, PreviewDetailsDto::PullRequestClosure(details))
                if details.action == PullRequestClosureAction::Withdraw =>
            {
                LEAD_WITHDRAW
            }
            (_, PreviewDetailsDto::ContextCleanup(_)) => LEAD_CLEANUP,
            (ItemDtoKind::Ticket, _) => {
                "Closing runs these steps in order. If one fails, it stops there and nothing after it happens."
            }
            (ItemDtoKind::Document, _) => {
                "Merging runs these steps in order. If one fails, it stops there and nothing after it happens."
            }
        };
        let mut body = v_flex()
            .gap_2()
            .child(text("lifecycle-lead", lead).text_sm());
        if let PreviewDetailsDto::Lifecycle(details) = &preview.details {
            let list = step_rows(
                steps(details)
                    .iter()
                    .map(|step| StepRow {
                        title: &step.title,
                        mark: Mark::Planned,
                        note: Note::Words(step.note.clone()),
                    })
                    .collect(),
                cx,
            );
            let code = details
                .changes
                .iter()
                .any(|change| path_tag(&change.path) == "code");
            let paths = v_flex()
                .gap_1()
                .child(
                    text(
                        "lifecycle-paths-heading",
                        format!(
                            "Files that will be merged into {} ({})",
                            details.primary_branch,
                            details.changes.len()
                        ),
                    )
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD),
                )
                .child(change_rows(
                    file_rows(&details.changes),
                    mono.clone(),
                    muted,
                    info,
                ));
            body =
                body.child(list)
                    .child(paths)
                    .children(code.then(|| {
                        text("lifecycle-code-note", code_note(self.heading.kind)).text_sm()
                    }))
                    .child(git_row(details, cx));
        } else if let Some(plan) = Plan::of(&preview.details) {
            body = body.child(self.pull_request_ask(&plan, cx));
        }
        body.child(
            text(
                "lifecycle-expires",
                format!("Expires {}", local_time(&preview.expires_at)),
            )
            .text_xs()
            .text_color(muted),
        )
        .into_any_element()
    }

    /// The Ask stage of a pull-request path (Part F item 6, R-35): the steps,
    /// the branch, the remote and the tip that is shared; for a new branch
    /// also what the old copy holds that the primary does not, and the old
    /// copy that goes. It lists no paths of a merge, because nothing is
    /// integrated.
    fn pull_request_ask(&self, plan: &Plan, cx: &App) -> AnyElement {
        let theme = cx.theme();
        let (muted, mono, info) = (
            theme.muted_foreground,
            theme.mono_font_family.clone(),
            theme.info,
        );
        let ask = plan.ask();
        let list = step_rows(
            ask.steps
                .iter()
                .map(|step| StepRow {
                    title: &step.title,
                    mark: Mark::Planned,
                    note: Note::Words(step.note.clone()),
                })
                .collect(),
            cx,
        );
        v_flex()
            .gap_2()
            .child(list)
            .child(
                v_flex()
                    .gap_1()
                    .child(text("lifecycle-branch", ask.branch).text_sm())
                    .child(text("lifecycle-remote", ask.remote).text_sm())
                    .children(ask.tip.map(|tip| text("lifecycle-tip", tip).text_sm())),
            )
            .children(ask.unheld_heading.map(|heading| {
                v_flex()
                    .gap_1()
                    .child(
                        text("lifecycle-unheld-heading", heading)
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .child(change_rows(
                        ask.unheld
                            .iter()
                            .map(|entry| (entry.path.clone(), entry.change, None))
                            .collect(),
                        mono,
                        muted,
                        info,
                    ))
            }))
            .children(
                ask.old_copy
                    .map(|line| text("lifecycle-old-copy", line).text_sm()),
            )
            .into_any_element()
    }

    /// A refused consent: what changed, its message and code.
    pub(super) fn stale_body(code: ResultCode, message: &str, cx: &App) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        v_flex()
            .gap_1()
            .child(text("lifecycle-stale", STALE).text_sm())
            .child(
                text("lifecycle-message", message.to_owned())
                    .text_sm()
                    .text_color(muted),
            )
            .child(
                text("lifecycle-code", code.as_str())
                    .text_xs()
                    .text_color(muted),
            )
            .into_any_element()
    }
}
