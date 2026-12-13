//! The lifecycle dialog once a run is sent (D5 design, A2 Running, A3
//! Outcomes), drawn, with its buttons. What it says is `outcome.rs`'s.
//!
//! - **Running.** The lead, then each step with its state, lit from L3's
//!   stages, and the stage's words as the Running step's note; and Stop at
//!   a safe point, which cancels the run's token, alone in the footer. Once
//!   pressed, "Stopping…" takes its place, a Tab stop of its own that does
//!   nothing, so Tab stays in the dialog and Escape still reaches it
//!   (R-23). Escape, or a click on the backdrop, hides the dialog; the run
//!   goes on, and the operation area's entry opens it again.
//! - **Done, Failed, Stopped.** Each step's state, with a failed step's
//!   message as its note; then the outcome box: how it ended; for a stop,
//!   that the cancellation finished and which steps completed
//!   (MH-COLLAB-006); the outcome lines; a failure's blockers, its message
//!   when no step shows it, and its code; and the way out (L1): Retry,
//!   which sends the same request ID again with no confirmation and no
//!   passphrase (`submit_with_request_id`; P7), so a protected key takes
//!   D4's unlock path; Resume; Prepare again,
//!   a new request, where the library deleted the request (P18) or its
//!   stored answer stands before main; Open repository details; Open
//!   folder for a dirty main (P19); and D4's credential recovery: Unlock…,
//!   Open Sharing & keys…, Check host…; and Repair locally… and Review
//!   changes… beside their guidance (`repair.rs`); Stop and republish… and
//!   Republish… beside theirs (`republish.rs`). The rest of L1 is guidance.
//!   Retry, Resume and Unlock… wait while the item's lifecycle is in
//!   flight, which the dialog then says (P22).
//!   Enter retries a failed or stopped run, and closes a done one.
//! - **Made ready.** Below the outcome box of a closure that reached
//!   main, `made_ready.rs`'s part, and its Open ready tickets.

use std::path::Path;

use gpui_kit::{
    AnyElement, App, ClipboardItem, Context, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Styled,
    component::{ActiveTheme, h_flex, v_flex},
};
use manyhands::{
    repository::{
        ItemDtoKind, LifecycleBlocker, LifecyclePublicationPendingReason, LifecycleWayOut,
        MutationDataDto, ProgressStage, PullRequestDto, lifecycle_way_out,
    },
    results::{Envelope, ResultCode},
};

use super::{
    LifecycleDialog, NOT_SENT, OPEN_FOLDER, PREPARE_AGAIN, Phase, Plan, RESUME, RETRY,
    RUNNING_LEAD, STILL_RUNNING,
    actions::Offers,
    button,
    confirm::{Step, git_row},
    outcome::{
        CANCELLATION_FINISHED, CHECK_HOST, Credential, DISMISSED, Ending, FINISHED_BEFORE_STOP,
        NO_RECORD, OPEN_SHARING_AND_KEYS, REMOVED, Reach, STOP, STOPPING, StepState, Titles,
        UNLOCK, guidance, lifecycle_data, outcome_lines, running_states, steps_by_kind, titles,
    },
    prepare::blocker_words,
    rows::{Mark, Note, StepRow, outcome_box, step_rows},
    text,
};
use crate::desktop::{
    model::{
        activity::{
            copy::{
                SHARE_ITEM, VERB_APPROVING, VERB_CLEANING_UP, VERB_CLOSING, VERB_WITHDRAWING,
                setup_pending,
            },
            lifecycle_lines::{
                BranchNames, BranchOutcome, LifecyclePath, answer_blockers, branch_outcome,
                branch_written, cleanup_pending, cleanup_stop_cause, scope_branch,
            },
        },
        link_actions::{LinkAction, LinkActions},
        operations::{conflict_of, primary_name, stage_words},
        publication::host_authority,
    },
    services::requests::{DesktopRequestId, LifecycleVerb, RequestState},
    view::item::ItemRoute,
};

/// What a link action does when pressed.
type LinkEffect = Box<dyn Fn(&mut App)>;

/// What a sent run shows (`LifecycleDialog::shown`).
pub(super) enum Shown<'a> {
    /// A message only: taken off the queue, never sent, or dismissed with
    /// its answer.
    Message(&'static str),
    /// Answered with lifecycle data.
    Ended(&'a Envelope<MutationDataDto>),
    /// A resume answered with no lifecycle data.
    Resumed(ResultCode, &'a str),
    /// Sent, and no answer yet.
    Running,
}

impl LifecycleDialog {
    pub(super) fn item_word(&self) -> &'static str {
        match self.heading.kind {
            ItemDtoKind::Ticket => "ticket",
            ItemDtoKind::Document => "document",
        }
    }

    /// The steps shown: the confirmed preview's, or by the path a run
    /// without its preview takes (LP8), none when nothing says which.
    pub(super) fn shown_steps(
        &self,
        answer: Option<&Envelope<MutationDataDto>>,
        cx: &App,
    ) -> Vec<Step> {
        if let Some(plan) = &self.plan {
            return plan.steps();
        }
        let Some(path) = self.path(answer.and_then(|envelope| envelope.data.as_ref()), cx) else {
            return Vec::new();
        };
        steps_by_kind(
            path,
            self.heading.kind,
            answer.and_then(lifecycle_data),
            &self.primary(),
            self.heading.remote.as_ref().map(Option::as_deref),
        )
    }

    /// The path the shown run takes (LP8, Ruling 6a-5): the held preview's,
    /// else the one its answer's `data`, the request's verb or the
    /// repository's mode names; `None` when none is known.
    pub(super) fn path(&self, data: Option<&MutationDataDto>, cx: &App) -> Option<LifecyclePath> {
        if let Some(plan) = &self.plan {
            return Some(plan.path());
        }
        // The confirm stage holds its preview before Confirm makes the plan.
        if let Phase::Confirm { preview, .. } = &self.phase
            && let Some(plan) = Plan::of(&preview.details)
        {
            return Some(plan.path());
        }
        LifecyclePath::without_preview(
            data,
            self.intent.lifecycle_verb(),
            self.pull_request(cx),
            self.heading.kind,
        )
    }

    /// Whether the dialog's repository is in pull-request mode, as the
    /// workspace's list gave the locks (`give_modes`).
    pub(super) fn pull_request(&self, cx: &App) -> Option<bool> {
        let root = self.root().and_then(Path::to_str)?;
        Some(
            self.services
                .operations()
                .read(cx)
                .locks()
                .pull_request(root),
        )
    }

    /// The publication remote's name for the words of a pull-request path:
    /// the preview's, else the one the workspace knows; `None` when neither
    /// is, and the words say "the remote".
    pub(super) fn known_remote(&self) -> Option<String> {
        self.plan
            .as_ref()
            .and_then(|plan| plan.remote().map(str::to_owned))
            .or_else(|| self.heading.remote.clone().flatten())
    }

    /// A pull-request path's titles (Part F item 5), by the shown run's
    /// path, which the shown answer's data names first, as its lines' do
    /// (LP8's order, `outcome_of`); `None` on a direct path, whose titles are
    /// today's.
    pub(super) fn titles(&self, cx: &App) -> Option<Titles> {
        let data = match self.phase {
            Phase::Submitted(id) => match self.shown(id, cx) {
                Shown::Ended(envelope) => envelope.data.as_ref(),
                _ => None,
            },
            _ => None,
        };
        titles(self.path(data, cx)?, &self.heading.short)
    }

    /// What the answer `envelope` says in a pull-request path's words
    /// (Table F7); `None` on any other path.
    pub(super) fn outcome_of(
        &self,
        envelope: &Envelope<MutationDataDto>,
        cx: &App,
    ) -> Option<BranchOutcome> {
        let path = self.path(envelope.data.as_ref(), cx)?;
        self.with_names(envelope, |names| branch_outcome(envelope, path, names))
    }

    /// `f` of the names the words of `envelope` use: the primary branch, the
    /// publication remote and the branch, from the preview, else from what the
    /// workspace and the answer's scope know.
    fn with_names<R>(
        &self,
        envelope: &Envelope<MutationDataDto>,
        f: impl FnOnce(&BranchNames) -> R,
    ) -> R {
        let (primary, remote) = (self.primary(), self.known_remote());
        // A cleanup's scope names the primary branch it is placed on, not the
        // item's: its words name the branch only where the preview does.
        let cleanup = self.intent.lifecycle_verb() == Some(LifecycleVerb::Cleanup);
        let branch = self
            .plan
            .as_ref()
            .map(|plan| plan.branch().to_owned())
            .or_else(|| scope_branch(envelope, cleanup).map(str::to_owned));
        f(&BranchNames {
            primary: &primary,
            remote: remote.as_deref(),
            branch: branch.as_deref(),
        })
    }

    /// The outcome lines of the ended run (A3): a direct run's merge, sharing
    /// and tidy-up, or a pull-request path's own.
    fn lines_of(
        &self,
        envelope: &Envelope<MutationDataDto>,
        reach: &Reach,
        cx: &App,
    ) -> Vec<String> {
        let path = self
            .path(envelope.data.as_ref(), cx)
            .unwrap_or(LifecyclePath::Direct);
        self.with_names(envelope, |names| {
            outcome_lines(envelope, reach, path, names)
        })
    }

    /// What the shown run's answer says in a pull-request path's words, once
    /// it ended.
    pub(super) fn shown_outcome(&self, cx: &App) -> Option<BranchOutcome> {
        let Phase::Submitted(id) = self.phase else {
            return None;
        };
        match self.shown(id, cx) {
            Shown::Ended(envelope) => self.outcome_of(envelope, cx),
            _ => None,
        }
    }

    /// The path the dialog's held preview plans, once confirmed or at the
    /// confirm stage; `None` where it holds none (a resume or a reopened run).
    fn held_path(&self) -> Option<LifecyclePath> {
        if let Some(plan) = &self.plan {
            return Some(plan.path());
        }
        match &self.phase {
            Phase::Confirm { preview, .. } => Plan::of(&preview.details).map(|plan| plan.path()),
            _ => None,
        }
    }

    /// Whether `envelope` is a close's or a withdraw's unresolved history
    /// (F7-16a, F7-39a, Ruling 8-1a, Ruling 9-1): `recovery_required` with no
    /// data and nothing written, from a run whose held preview names the
    /// existing-branch path or a withdraw. The library's close and withdraw
    /// run their context child before they record anything (`promote_branch`
    /// at `confirmed`), so this stop writes nothing; a no-data stop with a
    /// commit written is F7-23's, and one with no such preview (a new
    /// branch, a resume) is today's.
    pub(super) fn history_stop(&self, envelope: &Envelope<MutationDataDto>) -> bool {
        envelope.data.is_none()
            && envelope.code == ResultCode::RecoveryRequired
            && !branch_written(envelope)
            && matches!(
                self.held_path(),
                Some(LifecyclePath::PullRequestClose | LifecyclePath::Withdraw)
            )
    }

    /// The way out of `envelope`: the library's; for a resume that stopped on
    /// a child's conflict, whose command the library routes none for, Review
    /// changes… on the operation the answer names (decision 11); and for a
    /// close's unresolved history (`history_stop`), the history guidance.
    pub(super) fn way_out(&self, envelope: &Envelope<MutationDataDto>) -> Vec<LifecycleWayOut> {
        let mut route = lifecycle_way_out(envelope);
        if !route
            .iter()
            .any(|step| matches!(step, LifecycleWayOut::ResolveChildConflict { .. }))
            && matches!(
                envelope.data,
                Some(MutationDataDto::SynchronizationConflict(_))
            )
            && let Some(review) = conflict_of(envelope)
        {
            route.push(LifecycleWayOut::ResolveChildConflict {
                operation_id: review.operation_id.to_string(),
            });
        }
        if self.history_stop(envelope) {
            route.push(LifecycleWayOut::ResolveHistory);
        }
        route
    }

    /// The words an answered `setup_pending` says in place of the library's
    /// message (R-27): the repository's setting change has not merged yet,
    /// and the verb of this request waits for it.
    pub(super) fn setup_pending_words(&self) -> String {
        let verb = match (self.intent.lifecycle_verb(), self.heading.kind) {
            (Some(LifecycleVerb::Withdraw), _) => VERB_WITHDRAWING,
            (Some(LifecycleVerb::Cleanup), _) => VERB_CLEANING_UP,
            (_, ItemDtoKind::Ticket) => VERB_CLOSING,
            (_, ItemDtoKind::Document) => VERB_APPROVING,
        };
        setup_pending(&self.heading.repository, verb, &self.primary())
    }

    /// The message an answer shows: R-27's words for `setup_pending`, else
    /// the library's.
    pub(super) fn message_of(&self, code: ResultCode, message: &str) -> String {
        if code == ResultCode::SetupPending {
            self.setup_pending_words()
        } else {
            message.to_owned()
        }
    }

    /// The link box of a pull-request outcome: the link actions of `link`
    /// (R-7). With an address, Open pull request page and Copy link;
    /// without, the sentence that names the branches and Copy branch name.
    fn link_box(&self, link: &PullRequestDto, cx: &App) -> AnyElement {
        let actions = LinkActions::of(link);
        let muted = cx.theme().muted_foreground;
        let buttons = actions.actions.into_iter().map(|action| {
            let label = action.label();
            let (id, act): (&'static str, LinkEffect) = match action {
                LinkAction::OpenPage(url) => (
                    "lifecycle-open-pull-request",
                    Box::new(move |cx| cx.open_url(&url)),
                ),
                LinkAction::CopyLink(text) => (
                    "lifecycle-copy-link",
                    Box::new(move |cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(text.clone()))
                    }),
                ),
                LinkAction::CopyBranchName(text) => (
                    "lifecycle-copy-branch-name",
                    Box::new(move |cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(text.clone()))
                    }),
                ),
            };
            button(id, label, false, move |_, _, cx: &mut App| act(cx)).1
        });
        v_flex()
            .id("lifecycle-link")
            .gap_1()
            .children(actions.sentence.map(|sentence| {
                text("lifecycle-link-sentence", sentence)
                    .text_sm()
                    .text_color(muted)
            }))
            .child(h_flex().gap_2().children(buttons))
            .into_any_element()
    }

    /// The primary branch's name (R-35): the confirmed preview's, else the
    /// one the workspace knows; `None` when neither is.
    pub(super) fn known_primary(&self) -> Option<String> {
        self.plan
            .as_ref()
            .map(|plan| plan.primary_branch().to_owned())
            .or_else(|| self.heading.primary.clone())
    }

    /// `known_primary`, or `PRIMARY_UNKNOWN`'s words.
    pub(super) fn primary(&self) -> String {
        primary_name(self.known_primary().as_deref()).to_owned()
    }

    /// What a sent run shows, by where its request stands. The stage and
    /// the body both read it, so they cannot disagree (R-1).
    pub(super) fn shown<'a>(&self, id: DesktopRequestId, cx: &'a App) -> Shown<'a> {
        let operations = self.services.operations().read(cx);
        let state = operations.request(id).map(|request| &request.state);
        match (state, operations.lifecycle_answer(id)) {
            (Some(RequestState::Removed), _) => Shown::Message(REMOVED),
            (Some(RequestState::NotSent(_)), _) => Shown::Message(NOT_SENT),
            // Its answer went with its entry (review O-1).
            (Some(RequestState::Dismissed), None) => Shown::Message(DISMISSED),
            (_, Some(envelope)) => Shown::Ended(envelope),
            // A resume answered with no lifecycle data (P22).
            (Some(RequestState::Finished(_, code, _, _, message)), None) => {
                Shown::Resumed(*code, message)
            }
            _ => Shown::Running,
        }
    }

    /// The body and buttons of a sent run, by where its request stands;
    /// each button with whether it is primary.
    pub(super) fn submitted_body(
        &self,
        id: DesktopRequestId,
        cx: &Context<Self>,
    ) -> (AnyElement, Vec<(bool, AnyElement)>) {
        match self.shown(id, cx) {
            Shown::Message(words) => (self.message(words), Vec::new()),
            Shown::Ended(envelope) => self.ended(id, envelope, cx),
            Shown::Resumed(code, message) => self.resume_answered(code, message, cx),
            Shown::Running => self.running(id, cx),
        }
    }

    fn message(&self, words: &'static str) -> AnyElement {
        text("lifecycle-message", words)
            .text_sm()
            .into_any_element()
    }

    /// The stage the running request `id` last reported.
    fn stage_at(&self, id: DesktopRequestId, cx: &App) -> Option<ProgressStage> {
        match self
            .services
            .operations()
            .read(cx)
            .request(id)
            .map(|request| &request.state)
        {
            Some(RequestState::Running { stage, .. }) => *stage,
            _ => None,
        }
    }

    fn running(
        &self,
        id: DesktopRequestId,
        cx: &Context<Self>,
    ) -> (AnyElement, Vec<(bool, AnyElement)>) {
        let steps = self.shown_steps(None, cx);
        let keys: Vec<_> = steps.iter().map(|step| step.key).collect();
        let states = running_states(&keys, self.reached);
        // The Running step says which stage the run is at, with or without
        // the preview; the other steps keep the preview's notes (A3).
        let stage = self.stage_at(id, cx);
        let primary = self.known_primary();
        let path = self.path(None, cx).unwrap_or(LifecyclePath::Direct);
        let rows = steps
            .iter()
            .zip(&states)
            .map(|(step, state)| StepRow {
                title: &step.title,
                mark: Mark::State(*state),
                note: Note::Words(match (state, stage) {
                    (StepState::Running, Some(stage)) => {
                        stage_words(stage, primary.as_deref(), path)
                    }
                    _ => step.note.clone(),
                }),
            })
            .collect();
        let body = v_flex()
            .gap_2()
            .child(text("lifecycle-state", RUNNING_LEAD).text_sm())
            .child(step_rows(rows, cx))
            .children(
                self.plan
                    .as_ref()
                    .and_then(Plan::direct)
                    .map(|plan| git_row(plan, cx)),
            )
            .into_any_element();
        let stop = if self.stop_pressed {
            // A Tab stop that does nothing: with none, Tab would leave the
            // dialog, and Escape, bound inside it, would not reach it (R-23).
            let stopping = text("lifecycle-stopping", STOPPING)
                .track_focus(&self.stopping)
                .text_sm()
                .into_any_element();
            (false, stopping)
        } else {
            button(
                "lifecycle-stop",
                STOP,
                false,
                self.on(cx, |dialog, _, cx| dialog.stop(cx)),
            )
        };
        (body, vec![stop])
    }

    fn ended(
        &self,
        id: DesktopRequestId,
        envelope: &Envelope<MutationDataDto>,
        cx: &Context<Self>,
    ) -> (AnyElement, Vec<(bool, AnyElement)>) {
        let muted = cx.theme().muted_foreground;
        let ending = Ending::of(envelope);
        let data = lifecycle_data(envelope);
        let path = self
            .path(envelope.data.as_ref(), cx)
            .unwrap_or(LifecyclePath::Direct);
        let reach = Reach::of(envelope, self.reached, path);
        let way_out = self.way_out(envelope);
        let outcome = self.outcome_of(envelope, cx);
        let message = self.message_of(envelope.code, &envelope.message);
        let offers = self.offers(id, envelope, ending, &reach, &way_out, cx);
        let steps = self.shown_steps(Some(envelope), cx);
        let keys: Vec<_> = steps.iter().map(|step| step.key).collect();
        let local = data.is_some_and(|data| {
            data.publication_pending == Some(LifecyclePublicationPendingReason::NoPublicationRemote)
        });
        let states = match ending {
            Ending::StillRunning => running_states(&keys, self.reached),
            _ => reach.states(&keys, ending, local),
        };
        // The failed step shows the message in place of its own note; with
        // none (Waiting, or every step done) the box shows it (A3, A6).
        let failed = states.iter().position(|state| *state == StepState::Failed);
        let rows = steps
            .iter()
            .zip(&states)
            .enumerate()
            .map(|(ix, (step, state))| StepRow {
                title: &step.title,
                mark: Mark::State(*state),
                note: match failed {
                    Some(failed) if failed == ix => Note::Failure(message.clone()),
                    _ => Note::Words(step.note.clone()),
                },
            })
            .collect();
        let mut lines: Vec<AnyElement> = vec![
            text("lifecycle-ending", ending.words())
                .font_weight(FontWeight::SEMIBOLD)
                .into_any_element(),
        ];
        // A cleanup that stopped says why in its outcome lines, from its
        // `pending` value, not that a cancellation finished.
        if ending == Ending::Stopped && cleanup_pending(envelope).is_none() {
            let completed: Vec<&str> = steps
                .iter()
                .zip(&states)
                .filter(|(_, state)| **state == StepState::Done)
                .map(|(step, _)| step.title.as_str())
                .collect();
            lines.push(
                text("lifecycle-cancellation", CANCELLATION_FINISHED)
                    .text_sm()
                    .into_any_element(),
            );
            if !completed.is_empty() {
                lines.push(
                    text(
                        "lifecycle-completed",
                        format!("Completed: {}.", completed.join(", ")),
                    )
                    .text_sm()
                    .into_any_element(),
                );
            }
        }
        if ending == Ending::Done && self.stop_pressed {
            lines.push(
                text("lifecycle-stop-late", FINISHED_BEFORE_STOP)
                    .text_sm()
                    .into_any_element(),
            );
        }
        let mut made_ready = None;
        let mut open_ready = None;
        if ending != Ending::StillRunning {
            lines.extend(
                self.lines_of(envelope, &reach, cx)
                    .into_iter()
                    .enumerate()
                    .map(|(ix, line)| {
                        text(("lifecycle-outcome", ix), line)
                            .text_sm()
                            .into_any_element()
                    }),
            );
            // A closure that reached main: the tickets it made ready (R-20).
            let (part, button) = self.made_ready_part(envelope, cx);
            made_ready = part;
            open_ready = button;
        }
        let (primary, known) = (self.primary(), self.known_primary());
        // An outcome with a header of its own says what stood in the way in
        // that header's words.
        let blockers: &[LifecycleBlocker] = if outcome
            .as_ref()
            .is_some_and(|outcome| outcome.header.is_some())
        {
            &[]
        } else {
            answer_blockers(envelope)
        };
        lines.extend(blockers.iter().enumerate().map(|(ix, blocker)| {
            text(
                ("lifecycle-blocker", ix),
                blocker_words(*blocker, known.as_deref()),
            )
            .text_sm()
            .into_any_element()
        }));
        if offers.no_record {
            lines.push(
                text("lifecycle-no-record", NO_RECORD)
                    .text_sm()
                    .into_any_element(),
            );
        }
        lines.extend(self.republish_line(id, envelope, cx));
        let item = self.item_word();
        lines.extend(
            way_out
                .iter()
                // A pull-request outcome's own words say what a deleted
                // branch means, so the library's guidance would contradict
                // them (F7-53).
                .filter(|step| {
                    outcome.is_none() || !matches!(step, LifecycleWayOut::Republish { .. })
                })
                .filter_map(|step| guidance(step, item, &primary))
                .enumerate()
                .map(|(ix, words)| {
                    text(("lifecycle-way-out", ix), words)
                        .text_sm()
                        .text_color(muted)
                        .into_any_element()
                }),
        );
        if offers.waiting {
            lines.push(
                text("lifecycle-still-running", STILL_RUNNING)
                    .text_sm()
                    .into_any_element(),
            );
        }
        // A cleanup stopped by another cause says it as a failure does (Ruling
        // 11-1).
        if matches!(ending, Ending::Failed | Ending::StillRunning) || cleanup_stop_cause(envelope) {
            if failed.is_none() {
                lines.push(
                    text("lifecycle-message", message.clone())
                        .text_sm()
                        .text_color(muted)
                        .into_any_element(),
                );
            }
            lines.push(
                text("lifecycle-code", envelope.code.as_str())
                    .text_xs()
                    .text_color(muted)
                    .into_any_element(),
            );
        }
        // The preview this run was confirmed with names its branch (A6).
        let body = v_flex()
            .gap_2()
            .child(step_rows(rows, cx))
            .child(outcome_box(ending, lines, cx))
            .children(
                outcome
                    .as_ref()
                    .and_then(|outcome| outcome.link.as_ref())
                    .map(|link| self.link_box(link, cx)),
            )
            .children(made_ready)
            .children(
                self.plan
                    .as_ref()
                    .and_then(Plan::direct)
                    .map(|plan| git_row(plan, cx)),
            );
        let mut buttons = self.republish_buttons(id, envelope, &way_out, offers.waiting, cx);
        buttons.extend(self.ended_buttons(envelope, &offers, cx));
        buttons.extend(open_ready);
        (body.into_any_element(), buttons)
    }

    fn ended_buttons(
        &self,
        envelope: &Envelope<MutationDataDto>,
        offers: &Offers,
        cx: &Context<Self>,
    ) -> Vec<(bool, AnyElement)> {
        let mut buttons = self.repair_buttons(&self.way_out(envelope), offers.waiting, cx);
        if offers.retry && !offers.waiting {
            let retry = self.on(cx, |dialog, _, cx| dialog.resend(cx));
            buttons.push(button("lifecycle-retry", RETRY, true, retry));
        }
        if offers.prepare {
            let again = self.on(cx, |dialog, _, cx| dialog.prepare_anew(cx));
            buttons.push(button(
                "lifecycle-prepare-again",
                PREPARE_AGAIN,
                !offers.retry,
                again,
            ));
        }
        if let Some(operation) = offers.resume.clone().filter(|_| !offers.waiting) {
            let go = self.on(cx, move |dialog, _, cx| dialog.resume_held(&operation, cx));
            buttons.push(button("lifecycle-resume", RESUME, false, go));
        }
        match offers.credential {
            Some(Credential::Locked) if !offers.waiting => {
                let unlock = self.on(cx, |dialog, _, cx| dialog.unlock(cx));
                buttons.push(button("lifecycle-unlock", UNLOCK, true, unlock));
            }
            Some(Credential::Host) => {
                let authority = host_authority(envelope);
                let go = self.on(cx, move |dialog, window, cx| {
                    if let Some(root) = dialog.root().map(|root| root.to_path_buf()) {
                        let authority = authority.clone();
                        dialog.route(window, cx, ItemRoute::CheckHost { root, authority });
                    }
                });
                buttons.push(button("lifecycle-check-host", CHECK_HOST, false, go));
            }
            _ => {}
        }
        if matches!(
            offers.credential,
            Some(Credential::Locked | Credential::Key)
        ) {
            let go = self.on(cx, |dialog, window, cx| {
                dialog.route(window, cx, ItemRoute::SharingAndKeys)
            });
            buttons.push(button(
                "lifecycle-sharing-and-keys",
                OPEN_SHARING_AND_KEYS,
                false,
                go,
            ));
        }
        if offers.share && !offers.waiting {
            let share = self.on(cx, |dialog, _, cx| dialog.share_item(cx));
            buttons.push(button("lifecycle-share", SHARE_ITEM, true, share));
        }
        if offers.inspect {
            buttons.push(self.inspect_button(cx));
        }
        if offers.open_folder
            && let Some(root) = self.root().map(|root| root.to_path_buf())
        {
            buttons.push(button(
                "lifecycle-open-folder",
                OPEN_FOLDER,
                false,
                move |_, _, cx: &mut App| cx.open_with_system(&root),
            ));
        }
        buttons
    }
}
