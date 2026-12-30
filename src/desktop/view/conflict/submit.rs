//! The sheet's Save resolution, its kept sets and how it follows an
//! answer (D5 design, B3's table; R-10, R-12, R-25; P8, P11, P15, P24).

use gpui_kit::{App, Context, Window, component::WindowExt};
use manyhands::{
    repository::RequestId,
    results::{CheckpointEffect, Effects, RecoveryAction, ResultCode},
};

use super::{CHANGED, EARLIER_USED, NOT_SENT_AGAIN, ResolveSheet, SheetSource};
use crate::desktop::{
    model::conflict::ConflictModel,
    services::{
        requests::{DesktopRequestId, Intent, Lane, LifecycleVerb, PathResolution, RequestState},
        resolutions::{Followed, Followup, KeptSet, ResolutionStore, ResolutionStoreError},
    },
    view::{
        lifecycle::{follow_resume, reopen_repaired},
        workspace::window_workspace,
    },
};

impl ResolveSheet {
    pub(super) fn store(&self) -> Option<&ResolutionStore> {
        self.services.resolutions().ok()
    }

    /// The requests whose sets are not another window's of this conflict:
    /// those this sheet saw answered, and those this session holds
    /// finished or dismissed from the operation area (review I-2), as R-25
    /// may keep a refused set.
    pub(super) fn except(&self, cx: &App) -> Vec<RequestId> {
        let mut except = self.spent.clone();
        except.extend(
            self.services
                .operations()
                .read(cx)
                .requests()
                .iter()
                .filter(|request| {
                    matches!(
                        request.state,
                        RequestState::Finished(..) | RequestState::Dismissed
                    )
                })
                .map(|request| request.request_id),
        );
        except
    }

    /// K-10: a local attempt has written paths, and no set of it is kept,
    /// so no request can finish it here.
    pub(super) fn lost(&self) -> bool {
        self.source == SheetSource::Local
            && self.kept.is_none()
            && self.store().is_some()
            && self.model.as_ref().is_some_and(ConflictModel::historical)
    }

    /// Resume is offered: the read says the commit is prepared, or the
    /// resolution stopped after its checkpoint (P15).
    pub(super) fn resumable(&self) -> bool {
        self.stopped || self.model.as_ref().is_some_and(ConflictModel::resume)
    }

    /// Whether a request the sheet sent is still out, or the conflict is
    /// being read again: Save waits for either.
    pub(super) fn waiting(&self) -> bool {
        self.saving() || self.reading
    }

    /// Whether a Save resolution is out: its set is being kept, or its
    /// request is out. The choices are then as they were sent.
    pub(super) fn saving(&self) -> bool {
        self.following.is_some() || self.submitting
    }

    /// Save resolution, by click or Ctrl+Enter: Retry with the kept set
    /// when there is one; another window's set of this conflict, when one
    /// is kept; otherwise a new set, once every part is chosen.
    pub(super) fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.waiting() || self.resumable() || self.lost() {
            return;
        }
        if let Some(kept) = self.kept.clone() {
            self.notice = None;
            self.answer = None;
            self.send_kept(kept, window, cx);
            return;
        }
        // Nothing to send leaves the notice and the answer as they are.
        let Some((resolutions, observation)) = self
            .model
            .as_ref()
            .and_then(|model| Some((model.resolutions()?, model.observation()?.to_owned())))
        else {
            return;
        };
        self.notice = None;
        self.answer = None;
        // Another window's set of this conflict, looked up off the UI
        // thread (Task 16, fix 2); Save waits meanwhile.
        self.submitting = true;
        let found = self.services.find_kept(
            None,
            self.root.clone(),
            self.operation_id,
            self.except(cx),
            cx,
        );
        cx.spawn_in(window, async move |sheet, cx| {
            let earlier = found.await;
            let _ = sheet.update_in(cx, |sheet, window, cx| {
                sheet.earlier_found(earlier, resolutions, observation, window, cx)
            });
        })
        .detach();
        cx.notify();
    }

    /// Save's lookup of another window's set landed: that set is sent
    /// again, saying so when its choices differ; with none, a new set of
    /// `resolutions` over `observation`.
    fn earlier_found(
        &mut self,
        earlier: Option<KeptSet>,
        resolutions: Vec<PathResolution>,
        observation: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.submitting = false;
        if let Some(earlier) = earlier {
            if !same(&earlier.resolutions, &resolutions) {
                self.notice = Some(EARLIER_USED);
            }
            self.send_kept(earlier, window, cx);
            return;
        }
        let set = KeptSet {
            request_id: RequestId::new(),
            root: self.root.clone(),
            operation_id: self.operation_id,
            item: self.item.clone(),
            source: self.source.conflict(),
            observation,
            resolutions,
        };
        self.submit(set, window, cx);
    }

    /// Sends `set` again under its own request ID: follows its request
    /// while this session has it out, retries it when it has its answer,
    /// and submits it otherwise (after a restart).
    pub(super) fn send_kept(&mut self, set: KeptSet, window: &mut Window, cx: &mut Context<Self>) {
        let held = self
            .services
            .operations()
            .read(cx)
            .requests()
            .iter()
            .find_map(|request| {
                (request.request_id == set.request_id)
                    .then(|| (request.id, request.attempt, request.state.clone()))
            });
        match held {
            Some((id, attempt, RequestState::Queued | RequestState::Running { .. })) => {
                self.follow(set.request_id, id, attempt);
            }
            Some((id, attempt, _)) => {
                // Registered first: the drain reads it when the retry ends.
                self.register(set.request_id);
                if self.services.worker().retry(id, None) {
                    self.following = Some((id, attempt + 1));
                } else {
                    // M-c: quitting closed the queue, or a later request of
                    // the item stands in its way.
                    self.error = Some(NOT_SENT_AGAIN.to_owned());
                }
            }
            None => self.submit(set, window, cx),
        }
        cx.notify();
    }

    /// Follows the request `id`, of `request`, from its attempt `from`.
    fn follow(&mut self, request: RequestId, id: DesktopRequestId, from: u32) {
        self.register(request);
        self.following = Some((id, from));
    }

    /// A lifecycle child's resolution `request` sends the lifecycle on once
    /// applied, whether or not this sheet is still open (R-10, I-3): the
    /// drain runs it.
    fn register(&mut self, request: RequestId) {
        let Some((_, lifecycle)) = self.source.lifecycle() else {
            return;
        };
        // Watched until the sheet closes (`ResolveSheet::new`).
        if !self.watching.contains(&request) {
            self.watching.push(request);
            self.services.followups().watch(request);
        }
        self.services.followups().register(
            request,
            Followup {
                lifecycle,
                root: self.root.clone(),
                operation_id: self.operation_id,
            },
        );
    }

    /// Keeps `set`, then sends it; one that cannot be kept is not sent.
    pub(super) fn submit(&mut self, set: KeptSet, window: &mut Window, cx: &mut Context<Self>) {
        self.error = None;
        self.submitting = true;
        let request = set.request_id;
        // Registered before it is sent, so no answer comes before it; a
        // set that could not be kept takes it away again.
        self.register(request);
        let submitted = self.services.submit_resolution(set, cx);
        cx.spawn_in(window, async move |sheet, cx| {
            let submitted = submitted.await;
            let _ = sheet.update_in(cx, |sheet, window, cx| {
                sheet.submitted(request, submitted, window, cx)
            });
        })
        .detach();
    }

    /// The set of `request` was kept and its request queued, or not. The
    /// answer may have come already, while the set was being kept: it is
    /// taken now (review I-A).
    pub(super) fn submitted(
        &mut self,
        request: RequestId,
        submitted: Result<DesktopRequestId, ResolutionStoreError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.submitting = false;
        match submitted {
            Ok(id) => {
                self.following = Some((id, 1));
                self.operations_changed(window, cx);
            }
            Err(error) => {
                self.services.followups().forget(request);
                self.error = Some(error.to_string());
            }
        }
        cx.notify();
    }

    /// The followed request's answer, once per attempt.
    pub(super) fn operations_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((id, from)) = self.following else {
            return;
        };
        // A request the drain has not recorded yet stays followed: the
        // request model never drops one it holds (Task 12 review).
        let Some(request) = self.services.operations().read(cx).request(id).cloned() else {
            return;
        };
        match request.state {
            RequestState::Finished(_, code, effects, recovery, message)
                if request.attempt >= from =>
            {
                self.following = None;
                self.answered(
                    request.request_id,
                    code,
                    &effects,
                    &recovery,
                    message,
                    window,
                    cx,
                );
            }
            RequestState::Removed | RequestState::Dismissed | RequestState::NotSent(_) => {
                self.following = None;
                cx.notify();
            }
            _ => {}
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn answered(
        &mut self,
        request: RequestId,
        code: ResultCode,
        effects: &Effects,
        recovery: &[RecoveryAction],
        message: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.spent.push(request);
        self.answer = None;
        match code {
            ResultCode::Ok | ResultCode::AlreadyApplied => self.applied(request, window, cx),
            ResultCode::Cancelled if effects.checkpoint == CheckpointEffect::Committed => {
                self.stopped = true;
            }
            ResultCode::ExternalChange => {
                self.notice = Some(CHANGED);
                self.kept = None;
                self.read_conflict(cx);
            }
            ResultCode::OriginalRequestRequired => {
                let named = recovery
                    .iter()
                    .find_map(|action| action.arguments.get("request_id")?.as_str())
                    .and_then(|named| RequestId::parse(named).ok());
                // Looked up off the UI thread (Task 16 re-review, M-2);
                // Save waits for it.
                self.kept = None;
                self.submitting = true;
                let found = self.services.find_kept_named(named, cx);
                cx.spawn(async move |sheet, cx| {
                    let kept = found.await;
                    let _ = sheet.update(cx, |sheet, cx| {
                        sheet.submitting = false;
                        if kept.is_none() {
                            sheet.answer = Some((code, message));
                        }
                        sheet.kept = kept;
                        cx.notify();
                    });
                })
                .detach();
            }
            _ => {
                self.answer = Some((code, message));
                self.kept = None;
                self.read_conflict(cx);
            }
        }
        cx.notify();
    }

    /// Applied (B3's table): the sheet closes. A lifecycle child's is sent
    /// on by the drain's follow-up (R-10, I-3), which says what it did
    /// (M-b): the lifecycle's request sent again, whose run its dialog then
    /// shows; or the operation resumed, which the lifecycle dialog follows,
    /// Running, then how it ends, never the earlier run: when that resume
    /// names the request that holds the lifecycle, the drain sends that
    /// request again (D5 Part C, `Resends`), and the dialog follows it (E-16,
    /// owner 2026-11-05). Under a dialog (an Unlock prompt over the sheet)
    /// the rest waits in the workspace until none is open, which then runs
    /// this again (Wave 04 Cycle 05b R-26). A sheet the workspace no longer
    /// keeps, closed by Escape before the answer landed, does nothing more,
    /// under a dialog or not: it leaves the open sheet's waiting close
    /// alone, no focus moves, and no lifecycle dialog opens again (R-22,
    /// R-27).
    pub(in crate::desktop::view) fn applied(
        &mut self,
        resolution: RequestId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if window.has_active_dialog(cx) {
            let sheet = cx.entity();
            if let Some(workspace) = window_workspace(window, cx) {
                workspace.update(cx, |workspace, cx| {
                    // A stale sheet's answer waits for nothing: it would
                    // replace the open sheet's waiting close.
                    if workspace.keeps_resolve(&sheet, window, cx) {
                        workspace.wait_to_close_resolve(sheet.downgrade(), resolution, cx)
                    }
                });
            }
            return;
        }
        if !self.close(window, cx) {
            return;
        }
        // A local resolution its Repair locally… led to: the lifecycle
        // dialog again, on its way on (B6, P9).
        if let (SheetSource::Local, Some(reopen)) = (self.source, self.reopen.take()) {
            reopen_repaired(reopen, self.origin.clone(), &self.services, window, cx);
            return;
        }
        let followed = self.services.followups().take_followed(resolution);
        if let (Some(Followed::Resumed(resume)), Some(intent)) = (
            followed,
            self.source.lifecycle().map(|(verb, held)| {
                // A source that holds no request, a pending row's, reads
                // as its kind's close or promote; the verb is the listed
                // row's, by its command (LP11).
                let verb = match held {
                    None => self.listed_verb(cx).unwrap_or(verb),
                    Some(_) => verb,
                };
                verb.request(self.root.clone(), self.item.clone(), self.heading.kind)
            }),
        ) {
            follow_resume(
                intent,
                self.heading.clone(),
                resume,
                self.origin.clone(),
                &self.services,
                window,
                cx,
            );
            return;
        }
        let (Some(Followed::Resent), Some((_, Some(lifecycle)))) =
            (followed, self.source.lifecycle())
        else {
            return;
        };
        let request = self
            .services
            .operations()
            .read(cx)
            .request(lifecycle)
            .cloned();
        if let Some(request) = request {
            crate::desktop::view::lifecycle::reopen_as(
                &request,
                self.heading.clone(),
                self.origin.clone(),
                &self.services,
                window,
                cx,
            );
        }
    }

    /// The verb of the lifecycle row the sheet's operation is, as the rows
    /// last read list it (`LifecycleVerb::of_row`), when it is listed.
    fn listed_verb(&self, cx: &App) -> Option<LifecycleVerb> {
        self.services
            .operations()
            .read(cx)
            .locks()
            .verb_of(self.root.to_str()?, &self.operation_id.to_string())
    }

    /// Resume: the synchronization goes on with no input (P15), and the
    /// sheet closes.
    pub(super) fn resume(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.resume_operation();
        self.close(window, cx);
    }

    /// Give up: the sheet closes, and the workspace opens the confirmation of
    /// `conflict abandon` of the conflict, which shows the paths the merge
    /// wrote and what Manyhands will do to the worktree. A local
    /// synchronization's conflict is no such conflict, and has none.
    pub(super) fn give_up(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.source == SheetSource::Local {
            return;
        }
        let (root, operation, origin) = (
            self.root.to_str().map(str::to_owned),
            self.operation_id.to_string(),
            self.origin.clone(),
        );
        let Some(root) = root else {
            return;
        };
        if !self.close(window, cx) {
            return;
        }
        if let Some(workspace) = window_workspace(window, cx) {
            workspace.update(cx, |workspace, cx| {
                workspace.give_up(root, &operation, origin, window, cx)
            });
        }
    }

    /// Sends `operation resume` of the operation the conflict was read by.
    fn resume_operation(&self) {
        self.services.worker().submit(
            Intent::OperationResume {
                root: self.root.clone(),
                operation_id: self.operation_id,
            },
            Lane::User,
            None,
            None,
        );
    }

    /// The one way the sheet closes itself: Cancel, Resume and an applied
    /// resolution. It closes only while the workspace keeps this sheet
    /// (`Workspace::close_resolve`, R-22), and gives whether it did; on
    /// false the caller does nothing more (R-27). The Kit's `close_sheet`
    /// runs no `on_close`, so focus goes back to the origin here (Wave 04
    /// Cycle 05b B3).
    pub(super) fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let sheet = cx.entity();
        let closed = window_workspace(window, cx).is_some_and(|workspace| {
            workspace.update(cx, |workspace, cx| {
                workspace.close_resolve(&sheet, window, cx)
            })
        });
        if closed {
            window.focus(&self.origin, cx);
        }
        closed
    }
}

/// Whether two sets submit the same paths with the same results.
fn same(a: &[PathResolution], b: &[PathResolution]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(a, b)| a.token == b.token && a.source == b.source)
}
