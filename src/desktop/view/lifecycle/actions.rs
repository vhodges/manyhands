//! The lifecycle dialog's actions on a sent run (D5 design, A2, A3): Stop
//! at a safe point; Retry, which sends the same request ID again with no
//! confirmation and no passphrase (`submit_with_request_id`, P7), so a
//! protected key takes D4's unlock path; Unlock…, which first clears the
//! keys the run was declined for (R-3); Prepare again, a new request; the
//! places the way out opens in the workspace; what an ended run offers;
//! and Enter.

use std::path::PathBuf;

use gpui_kit::{AnyElement, App, Context, Window};
use manyhands::{
    repository::{LifecycleBlocker, LifecycleWayOut, MutationDataDto, transport::SshAuthority},
    results::{Envelope, RecoveryActionKind, ResultCode},
};

use super::{
    LifecycleDialog, OPEN_FOLDER, PREPARE_AGAIN, Phase, REPAIR_LOCALLY, RESUME, RETRY,
    REVIEW_CHANGES, button,
    outcome::{
        CHECK_HOST, Credential, Ending, LifecyclePath, OPEN_REPOSITORY_DETAILS,
        OPEN_SHARING_AND_KEYS, Reach, UNLOCK,
    },
};
use crate::desktop::{
    model::{
        activity::{
            copy::SHARE_ITEM,
            lifecycle_lines::{answer_blockers, branch_written},
        },
        publication::host_authority,
    },
    services::{
        requests::{DesktopRequestId, Intent, Lane},
        resends::AfterRepublish,
        worker::{CancelResult, GaveUp, RecordState},
    },
    view::{
        item::ItemRoute,
        operations::republish::{REPUBLISH, STOP_AND_REPUBLISH},
        workspace::{AddRoute, Workspace, window_workspace},
    },
};

/// A button an ended run offers, by what it does: decided apart from its
/// element (`button_of`), so that a test reads what is offered (A3, L1).
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) enum Btn {
    /// Republish…, then what follows it.
    Republish(Option<AfterRepublish>),
    StopAndRepublish,
    RepairLocally,
    ResolveChildConflict(String),
    Retry,
    /// Prepare again, primary where Retry is not offered.
    PrepareAgain(bool),
    Resume(String),
    Unlock,
    CheckHost(Option<SshAuthority>),
    SharingAndKeys,
    Share,
    Inspect,
    OpenFolder,
}

impl Btn {
    /// The ID of the button's element.
    #[cfg(all(test, feature = "desktop-test-support"))]
    pub(super) fn id(&self) -> &'static str {
        match self {
            Self::Republish(_) => "lifecycle-republish",
            Self::StopAndRepublish => "lifecycle-stop-and-republish",
            Self::RepairLocally => "lifecycle-repair-locally",
            Self::ResolveChildConflict(_) => "lifecycle-resolve-conflict",
            Self::Retry => "lifecycle-retry",
            Self::PrepareAgain(_) => "lifecycle-prepare-again",
            Self::Resume(_) => "lifecycle-resume",
            Self::Unlock => "lifecycle-unlock",
            Self::CheckHost(_) => "lifecycle-check-host",
            Self::SharingAndKeys => "lifecycle-sharing-and-keys",
            Self::Share => "lifecycle-share",
            Self::Inspect => "lifecycle-inspect",
            Self::OpenFolder => "lifecycle-open-folder",
        }
    }
}

/// What an ended run offers.
#[derive(Default)]
pub(super) struct Offers {
    pub(super) retry: bool,
    pub(super) prepare: bool,
    /// Nothing of the run is kept: the library deleted its request, or
    /// stopped it before any record (P18, review I-1).
    pub(super) no_record: bool,
    pub(super) resume: Option<String>,
    pub(super) credential: Option<Credential>,
    pub(super) inspect: bool,
    pub(super) open_folder: bool,
    /// Share…, the item's share, which a stop at a changed publication remote
    /// leaves to finish (decision 10).
    pub(super) share: bool,
    /// Retry, Resume and Unlock… wait: the item's lifecycle is in flight.
    pub(super) waiting: bool,
}

impl LifecycleDialog {
    /// A new run is followed: what the last one reached, and its Stop, are
    /// forgotten.
    pub(super) fn following_anew(&mut self) {
        self.reached = None;
        self.stop_pressed = false;
        self.stop_refused = None;
    }

    /// Stop at a safe point: the run's token is cancelled, and it stops at
    /// its next safe point; a queued run is taken off the queue.
    pub(super) fn stop(&mut self, cx: &mut Context<Self>) {
        let Phase::Submitted(id) = self.phase else {
            return;
        };
        match self.services.worker().cancel(id) {
            CancelResult::Signalled => {
                self.stop_pressed = true;
                self.services.operations().update(cx, |operations, cx| {
                    operations.stopping(id);
                    cx.notify();
                });
            }
            CancelResult::Removed => self.stop_pressed = true,
            CancelResult::TooLate => {}
        }
        cx.notify();
    }

    /// Retry: the shown run's request sent again under its own request ID,
    /// with no confirmation and no passphrase (A2), unless the item's
    /// lifecycle is in flight.
    pub(super) fn resend(&mut self, cx: &mut Context<Self>) {
        let Phase::Submitted(shown) = self.phase else {
            return;
        };
        if self.in_flight_with(None, cx) {
            return;
        }
        let Some((intent, request_id)) = self
            .services
            .operations()
            .read(cx)
            .request(shown)
            .map(|request| (request.intent.clone(), request.request_id))
        else {
            return;
        };
        self.following_anew();
        let request = self
            .services
            .worker()
            .submit_with_request_id(intent, Lane::User, request_id);
        self.set_phase(Phase::Submitted(request), cx);
        cx.notify();
    }

    /// Unlock…: the keys the run was declined for prompt again (R-3), and
    /// the same request is sent again.
    pub(super) fn unlock(&mut self, cx: &mut Context<Self>) {
        if let Phase::Submitted(shown) = self.phase {
            self.services.worker().clear_declined_for(shown);
        }
        self.resend(cx);
    }

    /// Prepare again after an ended run: a fresh preview, whose Confirm sends
    /// a new request.
    pub(super) fn prepare_anew(&mut self, cx: &mut Context<Self>) {
        self.confirmed = None;
        self.plan = None;
        self.following_anew();
        self.prepare(cx);
    }

    /// Closes the dialog and opens `route`'s place in the window's
    /// workspace.
    pub(super) fn route(&mut self, window: &mut Window, cx: &mut Context<Self>, route: ItemRoute) {
        self.in_workspace(window, cx, move |workspace, window, cx| {
            workspace.open_route(route, window, cx)
        });
    }

    /// Closes the dialog and runs `f` on the window's workspace, giving
    /// what it gives; `None` with no workspace.
    pub(super) fn in_workspace<R>(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut Workspace, &mut Window, &mut Context<Workspace>) -> R,
    ) -> Option<R> {
        self.close(window, cx);
        let workspace = window_workspace(window, cx)?;
        Some(workspace.update(cx, |workspace, cx| f(workspace, window, cx)))
    }

    /// Open repository details, not primary: the Add repository sheet,
    /// checking the repository (L1's `Inspect`; Wave 04 Cycle 05a AW-4).
    pub(super) fn inspect_button(&self, cx: &Context<Self>) -> (bool, AnyElement) {
        let go = self.on(cx, |dialog, window, cx| {
            if let Some(root) = dialog.root().map(|root| root.to_path_buf()) {
                dialog.in_workspace(window, cx, move |workspace, window, cx| {
                    workspace.show_add_repository(AddRoute::Inspect(root), None, window, cx)
                });
            }
        });
        button("lifecycle-inspect", OPEN_REPOSITORY_DETAILS, false, go)
    }

    /// Share…: the item's share (`item sync`), sent on the user lane, unless
    /// one is queued or running or the item's lifecycle is (decision 10).
    pub(super) fn share_item(&mut self, cx: &mut Context<Self>) {
        let (Some(root), Some(id)) = (self.root().map(|root| root.to_path_buf()), self.item_id())
        else {
            return;
        };
        let (kind, id) = (self.authoring_kind(), id.clone());
        if self.in_flight_with(None, cx) {
            return;
        }
        let sharing = self.services.worker().in_flight(|intent| {
            matches!(intent, Intent::ItemSync { root: asked, kind: asked_kind, id: asked_id }
                if *asked == root && *asked_kind == kind && *asked_id == id)
        });
        if sharing {
            return;
        }
        self.services
            .worker()
            .submit(Intent::ItemSync { root, kind, id }, Lane::User, None, None);
        cx.notify();
    }

    /// What the ended run `id`, answered `envelope`, offers.
    pub(super) fn offers(
        &self,
        id: DesktopRequestId,
        envelope: &Envelope<MutationDataDto>,
        ending: Ending,
        reach: &Reach,
        way_out: &[LifecycleWayOut],
        cx: &App,
    ) -> Offers {
        let offered = |kind| envelope.recovery.iter().any(|action| action.action == kind);
        let record = self.services.worker().record_state(id);
        let credential = Credential::of(envelope.code);
        // Republish… and Stop and republish… go first (`republish.rs`): the
        // same request cannot get past a deleted branch, nor can a run Stop
        // and republish… stopped.
        let republish = way_out.iter().any(|step| {
            matches!(
                step,
                LifecycleWayOut::Republish { .. } | LifecycleWayOut::CancelThenSendAgain { .. }
            )
        }) || (envelope.code == ResultCode::Cancelled
            && self.services.worker().gave_up(id) == Some(GaveUp::Resent));
        // A run that ended short of main with its record finished or gone
        // has nothing left to continue: a stored refusal, or a stop with no
        // parent, whose request the library deleted (review I-1).
        let ended_short = matches!(ending, Ending::Failed | Ending::Stopped)
            && !reach.integrated
            && record == Some(RecordState::Finished)
            && !offered(RecoveryActionKind::RequestRetry);
        // A pull-request path whose commit was written, or whose answer has a
        // way on of its own, never says that nothing of it is kept, and offers
        // Prepare again only where the library's route names it (Ruling 6a-3,
        // decisions 9 and 10).
        let kept = self
            .outcome_of(envelope, cx)
            .is_some_and(|outcome| outcome.own_way_on || branch_written(envelope))
            || self.history_stop(envelope);
        let prepare = if kept {
            way_out.contains(&LifecycleWayOut::PrepareAgain)
        } else {
            offered(RecoveryActionKind::RequestPrepare) || ended_short
        };
        // A stored refusal names its blockers; one with none kept nothing.
        let blocked = !answer_blockers(envelope).is_empty();
        let no_record =
            !kept && (offered(RecoveryActionKind::RequestPrepare) || (ended_short && !blocked));
        let retry = ending != Ending::Done
            && !prepare
            && !republish
            && credential != Some(Credential::Locked)
            && (offered(RecoveryActionKind::RequestRetry)
                || record == Some(RecordState::Accepted)
                || way_out.contains(&LifecycleWayOut::SendAgain));
        let resume = way_out.iter().find_map(|step| match step {
            LifecycleWayOut::ResumeOperation { operation_id } => Some(operation_id.clone()),
            _ => None,
        });
        // Retry and Resume both go on with the run: the one L1 routes is
        // offered, and Retry when it routes neither (review O-4).
        let retry = retry && (resume.is_none() || way_out.contains(&LifecycleWayOut::SendAgain));
        let resume = resume.filter(|_| !retry);
        let waiting = self.in_flight_with(resume.as_deref(), cx);
        Offers {
            retry: ending != Ending::Done && retry,
            prepare,
            no_record,
            resume,
            credential: credential.filter(|_| ending != Ending::Done),
            inspect: way_out.contains(&LifecycleWayOut::Inspect),
            open_folder: answer_blockers(envelope).contains(&LifecycleBlocker::PrimaryDirty),
            share: way_out
                .iter()
                .any(|step| matches!(step, LifecycleWayOut::SyncItem { .. })),
            waiting,
        }
    }

    /// The buttons an ended run offers, in the order they are drawn:
    /// Stop and republish… or Republish…, Repair locally… and Review
    /// changes…, then the way out's own.
    pub(super) fn button_kinds(
        &self,
        id: DesktopRequestId,
        envelope: &Envelope<MutationDataDto>,
        way_out: &[LifecycleWayOut],
        offers: &Offers,
    ) -> Vec<Btn> {
        let mut buttons: Vec<Btn> = self
            .republish_kind(id, envelope, way_out, offers.waiting)
            .into_iter()
            .collect();
        buttons.extend(self.repair_kinds(way_out, offers.waiting));
        if offers.retry && !offers.waiting {
            buttons.push(Btn::Retry);
        }
        if offers.prepare {
            buttons.push(Btn::PrepareAgain(!offers.retry));
        }
        buttons.extend(
            offers
                .resume
                .clone()
                .filter(|_| !offers.waiting)
                .map(Btn::Resume),
        );
        match offers.credential {
            Some(Credential::Locked) if !offers.waiting => buttons.push(Btn::Unlock),
            Some(Credential::Host) => buttons.push(Btn::CheckHost(host_authority(envelope))),
            _ => {}
        }
        if matches!(
            offers.credential,
            Some(Credential::Locked | Credential::Key)
        ) {
            buttons.push(Btn::SharingAndKeys);
        }
        if offers.share && !offers.waiting {
            buttons.push(Btn::Share);
        }
        if offers.inspect {
            buttons.push(Btn::Inspect);
        }
        if offers.open_folder && self.root().is_some() {
            buttons.push(Btn::OpenFolder);
        }
        buttons
    }

    /// The element of `button`, with whether it is primary.
    pub(super) fn button_of(&self, button: &Btn, cx: &Context<Self>) -> (bool, AnyElement) {
        match button {
            Btn::Republish(after) => {
                let after = after.clone();
                let go = self.on(cx, move |dialog, window, cx| {
                    dialog.republish(after.clone(), window, cx)
                });
                super::button("lifecycle-republish", REPUBLISH, true, go)
            }
            Btn::StopAndRepublish => {
                let go = self.on(cx, |dialog, window, cx| {
                    dialog.stop_and_republish(window, cx)
                });
                super::button("lifecycle-stop-and-republish", STOP_AND_REPUBLISH, true, go)
            }
            Btn::RepairLocally => {
                let go = self.on(cx, |dialog, window, cx| dialog.repair_locally(window, cx));
                super::button("lifecycle-repair-locally", REPAIR_LOCALLY, false, go)
            }
            Btn::ResolveChildConflict(operation) => {
                let operation = operation.clone();
                let go = self.on_inside(cx, move |dialog, window, cx| {
                    dialog.resolve_child_conflict(&operation, window, cx)
                });
                super::button("lifecycle-resolve-conflict", REVIEW_CHANGES, false, go)
            }
            Btn::Retry => {
                let retry = self.on(cx, |dialog, _, cx| dialog.resend(cx));
                super::button("lifecycle-retry", RETRY, true, retry)
            }
            Btn::PrepareAgain(primary) => {
                let again = self.on(cx, |dialog, _, cx| dialog.prepare_anew(cx));
                super::button("lifecycle-prepare-again", PREPARE_AGAIN, *primary, again)
            }
            Btn::Resume(operation) => {
                let operation = operation.clone();
                let go = self.on(cx, move |dialog, _, cx| dialog.resume_held(&operation, cx));
                super::button("lifecycle-resume", RESUME, false, go)
            }
            Btn::Unlock => {
                let unlock = self.on(cx, |dialog, _, cx| dialog.unlock(cx));
                super::button("lifecycle-unlock", UNLOCK, true, unlock)
            }
            Btn::CheckHost(authority) => {
                let authority = authority.clone();
                let go = self.on(cx, move |dialog, window, cx| {
                    if let Some(root) = dialog.root().map(|root| root.to_path_buf()) {
                        let authority = authority.clone();
                        dialog.route(window, cx, ItemRoute::CheckHost { root, authority });
                    }
                });
                super::button("lifecycle-check-host", CHECK_HOST, false, go)
            }
            Btn::SharingAndKeys => {
                let go = self.on(cx, |dialog, window, cx| {
                    dialog.route(window, cx, ItemRoute::SharingAndKeys)
                });
                super::button(
                    "lifecycle-sharing-and-keys",
                    OPEN_SHARING_AND_KEYS,
                    false,
                    go,
                )
            }
            Btn::Share => {
                let share = self.on(cx, |dialog, _, cx| dialog.share_item(cx));
                super::button("lifecycle-share", SHARE_ITEM, true, share)
            }
            Btn::Inspect => self.inspect_button(cx),
            Btn::OpenFolder => {
                let root: PathBuf = self.root().map(PathBuf::from).unwrap_or_default();
                super::button(
                    "lifecycle-open-folder",
                    OPEN_FOLDER,
                    false,
                    move |_, _, cx: &mut App| cx.open_with_system(&root),
                )
            }
        }
    }

    /// Enter on a sent run: a done one closes, a failed or stopped one
    /// retries, unlocks a locked key, or prepares again where that is its
    /// way on.
    pub(super) fn enter_submitted(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Phase::Submitted(id) = self.phase else {
            return;
        };
        let Some(envelope) = self
            .services
            .operations()
            .read(cx)
            .lifecycle_answer(id)
            .cloned()
        else {
            return;
        };
        let ending = Ending::of(&envelope);
        if ending == Ending::Done {
            self.close(window, cx);
            return;
        }
        let path = self
            .path(envelope.data.as_ref(), cx)
            .unwrap_or(LifecyclePath::Direct);
        let reach = Reach::of(&envelope, self.reached, path);
        let offers = self.offers(id, &envelope, ending, &reach, &self.way_out(&envelope), cx);
        if offers.retry && !offers.waiting {
            self.resend(cx);
        } else if offers.credential == Some(Credential::Locked) && !offers.waiting {
            // Unlock… is a locked key's retry (review M-6).
            self.unlock(cx);
        } else if offers.prepare {
            self.prepare_anew(cx);
        }
    }
}
