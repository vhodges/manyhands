//! Stop and republish… and Republish… in the lifecycle dialog (D5 design,
//! A3; Part C; P21), where L1's way out names them.
//!
//! - **Stop and republish…** (`CancelThenSendAgain`, the one button for a
//!   deleted shared branch): the run is given up, its record cancelled and
//!   the same request sent again (`Worker::give_up`), and the dialog follows
//!   that attempt. Only a Give up sent on an accepted record and answered
//!   `cancelled` goes on: the dialog says "Stopped; ready to republish.", and
//!   Republish… opens over it. Any other answer is shown and ends there.
//! - **Republish…** (`Republish`, with no cancellation to ask for, as under
//!   a resume; or once stopped): the confirmation dialog on `item
//!   republish`. Once it is done, the drain sends the run on: the same
//!   request again, or the resume L1 names (C5 decision 19).
//!
//! Neither is offered while the item's lifecycle is in flight (P22), while
//! a republish of the item is queued or running, or while one confirmed
//! from this run's way out waits to be done (review I-2): one republish,
//! and one resend after it. A Give up that could not be queued says so.
//! Republish… opens over the dialog, and gives focus back to it. The
//! workspace runs both (`view/operations/republish.rs`).

use gpui_kit::{AnyElement, App, Context, IntoElement, Styled, Window};
use manyhands::{
    repository::{LifecycleWayOut, MutationDataDto, OperationId, lifecycle_way_out},
    results::{Envelope, ResultCode},
};

use super::{LifecycleDialog, Phase, actions::Btn, text};
use crate::desktop::{
    services::{requests::DesktopRequestId, resends::AfterRepublish, worker::GaveUp},
    view::{
        operations::republish::{REPUBLISHING, Republishing},
        workspace::{Workspace, window_workspace},
    },
};

/// A run given up by Stop and republish…, stopped: Republish… is next.
pub(crate) const STOPPED_READY: &str = "Stopped; ready to republish.";
/// Stop and republish… could not give the run up: it is queued or running,
/// or this session does not hold it.
pub(crate) const NOT_STOPPED: &str = "This run could not be stopped now.";
/// A republish of the item, confirmed from a way out, stopped: its own
/// entry sends it again, by Retry or Prepare again.
pub(crate) const REPUBLISH_STOPPED: &str =
    "The republish stopped; send it again from its entry in Activity.";

impl LifecycleDialog {
    /// Whether the run `id`, answered `envelope`, is a Give up of an
    /// accepted record that stopped: what Stop and republish… waits for.
    fn stopped_to_republish(
        &self,
        id: DesktopRequestId,
        envelope: &Envelope<MutationDataDto>,
    ) -> bool {
        envelope.code == ResultCode::Cancelled
            && self.services.worker().gave_up(id) == Some(GaveUp::Resent)
    }

    /// Where a republish for the run `id` stands, in words: Stop and
    /// republish… could not give this attempt up; a republish of the item
    /// runs, or waits having stopped, which is why Republish… is not
    /// offered; or Stop and republish… stopped the run, and Republish… is
    /// next.
    pub(super) fn republish_line(
        &self,
        id: DesktopRequestId,
        envelope: &Envelope<MutationDataDto>,
        cx: &App,
    ) -> Option<AnyElement> {
        let attempt = self
            .services
            .operations()
            .read(cx)
            .request(id)
            .map(|request| request.attempt);
        if self.stop_refused.is_some() && self.stop_refused == attempt {
            return Some(
                text("lifecycle-stop-refused", NOT_STOPPED)
                    .text_sm()
                    .into_any_element(),
            );
        }
        // Only a run whose way out is a republish speaks of one.
        let stopped = self.stopped_to_republish(id, envelope);
        let own = self.services.resends().pending_for(id);
        let named = stopped
            || own
            || lifecycle_way_out(envelope).iter().any(|step| {
                matches!(
                    step,
                    LifecycleWayOut::Republish { .. } | LifecycleWayOut::CancelThenSendAgain { .. }
                )
            });
        if !named {
            return None;
        }
        let waiting = own || self.republish_waiting();
        let (part, words) = if self.republish_in_flight() {
            ("lifecycle-republishing", REPUBLISHING)
        } else if waiting {
            ("lifecycle-republish-stopped", REPUBLISH_STOPPED)
        } else if stopped {
            ("lifecycle-stopped-ready", STOPPED_READY)
        } else {
            return None;
        };
        Some(text(part, words).text_sm().into_any_element())
    }

    /// Whether a republish of the item is queued or running.
    fn republish_in_flight(&self) -> bool {
        let (Some(root), Some(item)) = (self.root(), self.item_id()) else {
            return false;
        };
        self.services.republish_running(root, item)
    }

    /// Whether a republish of the item, confirmed from any run's way out,
    /// waits to be done (R-30).
    fn republish_waiting(&self) -> bool {
        let (Some(root), Some(item)) = (self.root(), self.item_id()) else {
            return false;
        };
        self.services.resends().waiting_for(root, item)
    }

    /// Whether a republish of the item is queued or running, or one
    /// confirmed from the way out of `run`, or of another run of the item,
    /// waits to be done.
    fn republishing_now(&self, run: DesktopRequestId) -> bool {
        self.services.resends().pending_for(run)
            || self.republish_in_flight()
            || self.republish_waiting()
    }

    /// Stop and republish… or Republish…, primary, where the way out of the
    /// run `id`, answered `envelope`, names them; none while the item's
    /// lifecycle is in flight (`waiting`). Republish… goes on as once
    /// stopped, a retry of the run; else as the way out names after it, with
    /// nothing named (a resume's way out that names no operation) the
    /// republish alone (review M2).
    pub(super) fn republish_kind(
        &self,
        id: DesktopRequestId,
        envelope: &Envelope<MutationDataDto>,
        way_out: &[LifecycleWayOut],
        waiting: bool,
    ) -> Option<Btn> {
        if waiting || self.republishing_now(id) {
            return None;
        }
        if self.stopped_to_republish(id, envelope) {
            return Some(Btn::Republish(Some(AfterRepublish::Retry(id))));
        }
        if way_out
            .iter()
            .any(|step| matches!(step, LifecycleWayOut::CancelThenSendAgain { .. }))
        {
            return Some(Btn::StopAndRepublish);
        }
        if !way_out
            .iter()
            .any(|step| matches!(step, LifecycleWayOut::Republish { .. }))
        {
            return None;
        }
        let after = way_out.iter().find_map(|step| match step {
            LifecycleWayOut::SendAgain => Some(AfterRepublish::Retry(id)),
            LifecycleWayOut::ResumeOperation { operation_id } => {
                let root = self.root()?.to_path_buf();
                let operation_id = OperationId::parse(operation_id).ok()?;
                Some(AfterRepublish::Resume {
                    shown: id,
                    root,
                    operation_id,
                })
            }
            _ => None,
        });
        Some(Btn::Republish(after))
    }

    /// The item to republish, the run going on as `after` says.
    fn republishing(&self, after: Option<AfterRepublish>) -> Option<Republishing> {
        Some(Republishing {
            root: self.root()?.to_path_buf(),
            kind: self.authoring_kind(),
            id: self.item_id()?.clone(),
            after,
        })
    }

    /// Republish…, over the dialog, which has focus again once it closes.
    pub(super) fn republish(
        &mut self,
        after: Option<AfterRepublish>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(target) = self.republishing(after) else {
            return;
        };
        let origin = self.focus.clone();
        self.with_workspace(window, cx, move |workspace, window, cx| {
            workspace.republish(target, origin, window, cx);
        });
    }

    /// Stop and republish…: the shown run given up; the workspace opens
    /// Republish… once it has stopped.
    pub(super) fn stop_and_republish(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Phase::Submitted(shown) = self.phase else {
            return;
        };
        if self.in_flight_with(None, cx) {
            return;
        }
        let Some(target) = self.republishing(Some(AfterRepublish::Retry(shown))) else {
            return;
        };
        let origin = self.focus.clone();
        let dialog = cx.entity().downgrade();
        let mut queued = false;
        self.with_workspace(window, cx, |workspace, _, cx| {
            queued = workspace.stop_and_republish(shown, target, origin, Some(dialog), cx);
        });
        if queued {
            self.following_anew();
        } else {
            // A3: the sequence stops, and says so, for this attempt.
            self.stop_refused = self
                .services
                .operations()
                .read(cx)
                .request(shown)
                .map(|request| request.attempt);
        }
        cx.notify();
    }

    /// Runs `f` on the window's workspace, the dialog staying open.
    fn with_workspace(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut Workspace, &mut Window, &mut Context<Workspace>),
    ) {
        if let Some(workspace) = window_workspace(window, cx) {
            workspace.update(cx, |workspace, cx| f(workspace, window, cx));
        }
    }
}
