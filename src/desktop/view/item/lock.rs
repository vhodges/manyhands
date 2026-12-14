//! The lifecycle lock in an item's tab (D5 design, A2 "Read-only while
//! unfinished"; rulings R-21 to R-23). While the item's close or merge is
//! unfinished (`model::lifecycle_lock`), the tab is read-only and says
//! what the lifecycle does, "Closing…", "Merging…", "Approving…",
//! "Withdrawing…" or "Cleaning up…" (design Part K, LP4): Edit, Continue editing, Save, Share, Move…,
//! Repair… and a comment's Submit wait, while typing in a composer goes on.
//! So do the sends that would commit into the item's context again: a
//! failed comment's Retry and Post as a new comment, a chip's Retry sharing
//! and Unlock…, a prepare's Resume and Retry, a checkpoint's Retry and
//! Resume, and the lifecycle action's save first. All ask `edits_wait`.
//! While nothing is known yet, they wait with no words.
//!
//! A session shown when a run of the item locks it ends if it is clean and
//! is kept if it holds unsaved text (R-23). A merge whose tidy-up stopped
//! for a change the person can undo says "Merged, but not tidied up:
//! {reason}", with Open folder and Check again, which reads the tab and the
//! repository's rows again and sends the same request again (L-4, R-22).

use std::path::PathBuf;

use gpui_kit::{
    AnyElement, App, ClickEvent, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, TestSupportExt,
    component::{Sizable, button::Button, h_flex},
    div,
};
#[cfg(all(test, feature = "desktop-test-support"))]
use manyhands::repository::ItemDto;
use manyhands::repository::ItemDtoKind;

use super::{ItemPane, banners::Banner, text};
use crate::desktop::{
    model::{
        lifecycle_lock::{Held, LockSource, LockState, Untidied},
        operations::primary_name,
        tabs::TabKey,
    },
    services::requests::LifecycleVerb,
    view::lifecycle::cleanup_reason,
};

/// What a ticket's tab says while its close is unfinished.
pub(crate) const CLOSING: &str = "Closing\u{2026}";
/// What a document's tab says while its merge is unfinished.
pub(crate) const MERGING: &str = "Merging\u{2026}";
/// What a tab says while a pull-request repository's document is approved
/// (no merge into the primary happens there).
pub(crate) const APPROVING: &str = "Approving\u{2026}";
/// What a tab says while its ticket's recorded closure is withdrawn.
pub(crate) const WITHDRAWING: &str = "Withdrawing\u{2026}";
/// What a tab says while its item's merged context is cleaned up.
pub(crate) const CLEANING_UP: &str = "Cleaning up\u{2026}";
/// What a tab says of a cleanup the record lists as stopped: it runs no
/// more, and is not offered as running.
pub(crate) const CLEANUP_STOPPED: &str = "Cleanup stopped";
/// What a tab says while its item's local copy is being retired (D6
/// decision 19), of either kind.
pub(crate) const RETIRING: &str = "Retiring\u{2026}";
/// The note around a control that waits for the lock, carrying its words.
pub(crate) const LOCKED_NOTE: &str = "item-locked-note";
/// Share's note while it waits for the lock.
pub(crate) const SHARE_LOCKED: &str = "item-share-locked";
pub(crate) const CHECK_AGAIN: &str = "Check again";

/// The words of an item of `kind` while its lifecycle, held as `held` says,
/// is unfinished (design Part K, LP4): by the verb when a source knows it; a
/// cleanup the record lists as stopped says so; else by the item's kind and
/// mode, as for a close or a promote.
pub(crate) fn lock_words_of(kind: ItemDtoKind, held: Held) -> &'static str {
    let promotion = || {
        if held.pull_request {
            APPROVING
        } else {
            MERGING
        }
    };
    match held.verb {
        _ if held.stopped => CLEANUP_STOPPED,
        Some(LifecycleVerb::Close) => CLOSING,
        Some(LifecycleVerb::Promote) => promotion(),
        Some(LifecycleVerb::Withdraw) => WITHDRAWING,
        Some(LifecycleVerb::Cleanup) => CLEANING_UP,
        None => match kind {
            ItemDtoKind::Ticket => CLOSING,
            ItemDtoKind::Document => promotion(),
        },
    }
}

/// The words of an item of `kind` that `state` locks, held as `held` says:
/// "Retiring…" for a retirement of its local copy, else its lifecycle's.
/// The tab, the drafts row and the workspace's Activity all say these.
pub(crate) fn locked_text_of(state: LockState, kind: ItemDtoKind, held: Held) -> &'static str {
    match state {
        LockState::Locked(LockSource::Retiring) => RETIRING,
        _ => lock_words_of(kind, held),
    }
}

/// The words of an item of `kind` whose lifecycle no source names a verb
/// of, in a direct repository: a close for a ticket, a merge for a document.
#[cfg(test)]
pub(crate) fn lock_words(kind: ItemDtoKind) -> &'static str {
    lock_words_of(kind, Held::default())
}

/// `locked_text_of` with no verb known, in a direct repository.
#[cfg(test)]
pub(crate) fn locked_text(state: LockState, kind: ItemDtoKind) -> &'static str {
    locked_text_of(state, kind, Held::default())
}

/// "Merged, but not tidied up: {reason}", naming the primary branch
/// `primary` (R-35).
pub(crate) fn not_tidied(untidied: Untidied, primary: &str) -> String {
    format!(
        "Merged, but not tidied up: {}",
        cleanup_reason(Some(untidied.reason), primary)
    )
}

/// Opens `folder` in the system's file manager. A test records it instead:
/// the test platform opens nothing.
pub(crate) fn open_folder(folder: &std::path::Path, cx: &mut App) {
    #[cfg(all(test, feature = "desktop-test-support"))]
    {
        cx.default_global::<OpenedFolders>()
            .0
            .push(folder.to_owned());
    }
    #[cfg(not(all(test, feature = "desktop-test-support")))]
    cx.open_with_system(folder);
}

/// The folders Open folder opened, the banner's or the resolve sheet's,
/// in a test.
#[cfg(all(test, feature = "desktop-test-support"))]
#[derive(Default)]
pub(crate) struct OpenedFolders(pub(crate) Vec<PathBuf>);

#[cfg(all(test, feature = "desktop-test-support"))]
impl gpui_kit::Global for OpenedFolders {}

impl ItemPane {
    /// Where the tab's item stands under the lock; `Open` for an Inspect
    /// tab, which has no lifecycle.
    pub(crate) fn lock_state(&self, cx: &App) -> LockState {
        match self.tab_key() {
            TabKey::Item { repo, kind, id } => self.services.lock(&repo, kind, &id, cx),
            TabKey::Inspect { .. } => LockState::Open,
        }
    }

    /// Whether the tab's edits wait for the lock.
    pub(super) fn edits_wait(&self, cx: &App) -> bool {
        self.lock_state(cx).blocks()
    }

    /// The tab's item's kind, for its words.
    fn lock_kind(&self) -> ItemDtoKind {
        match self.tab_key() {
            TabKey::Item { kind, .. } => kind,
            TabKey::Inspect { .. } => ItemDtoKind::Document,
        }
    }

    /// Who holds the tab's item, for its words (LP4).
    fn lock_held(&self, cx: &App) -> Held {
        match self.tab_key() {
            TabKey::Item { repo, id, .. } => self.services.lock_held(&repo, &id, cx),
            TabKey::Inspect { .. } => Held::default(),
        }
    }

    /// What the tab says while a source locks it; none while nothing is
    /// known yet (R-21) or nothing locks it.
    pub(super) fn locked_words(&self, cx: &App) -> Option<&'static str> {
        let state = self.lock_state(cx);
        matches!(state, LockState::Locked(_))
            .then(|| locked_text_of(state, self.lock_kind(), self.lock_held(cx)))
    }

    /// What a refused action says: the item's words, whatever locks it.
    pub(super) fn refused_words(&self, cx: &App) -> &'static str {
        locked_text_of(self.lock_state(cx), self.lock_kind(), self.lock_held(cx))
    }

    /// Whether the item's local copy is being retired (D6 decision 19): the
    /// tab says "Retiring…" and starts nothing, and a composer takes no new
    /// text.
    pub(in crate::desktop::view::item) fn retiring(&self, cx: &App) -> bool {
        self.lock_state(cx) == LockState::Locked(LockSource::Retiring)
    }

    /// Whether a run of the item, its record or a retirement of its local
    /// copy says so in the header's pill.
    pub(super) fn shows_lock_progress(&self, cx: &App) -> bool {
        self.run_locks(cx) || self.retiring(cx)
    }

    /// `control` inside the lock's note while a source locks the tab;
    /// as it is otherwise.
    pub(super) fn locked_note(
        &self,
        id: &'static str,
        control: AnyElement,
        cx: &App,
    ) -> AnyElement {
        match self.locked_words(cx) {
            Some(words) => div()
                .id(id)
                .aria_label(words)
                .test_support()
                .flex_none()
                .child(control)
                .into_any_element(),
            None => control,
        }
    }

    /// Whether a run of the item, or its record, locks it: not only the
    /// dialog, whose save first goes on.
    pub(super) fn run_locks(&self, cx: &App) -> bool {
        matches!(
            self.lock_state(cx),
            LockState::Locked(LockSource::Worker | LockSource::Record)
        )
    }

    /// The lock moved: a session shown while a run of the item, or its
    /// record, locks it ends if clean and is kept otherwise (R-23). The
    /// dialog's own lock waits for its save first.
    pub(super) fn lock_changed(&mut self, cx: &mut Context<Self>) {
        // A retirement of the item's local copy ends a clean session too:
        // Retire… marked it after it checked that no text is unkept (E4
        // step 4), and the loop never retires an item with a session.
        if self.run_locks(cx) || self.retiring(cx) {
            self.lock_session(cx);
        }
    }

    /// "Merged, but not tidied up: {reason}", with Open folder and Check
    /// again (L-4).
    pub(super) fn not_tidied_banner(&self, cx: &mut Context<Self>) -> Option<(Banner, AnyElement)> {
        let LockState::Untidied(untidied) = self.lock_state(cx) else {
            return None;
        };
        let folder = self
            .model
            .item()
            .rows()
            .map(|item| PathBuf::from(&item.context.worktree));
        let open = folder.map(|folder| {
            Button::new("item-not-tidied-open-folder")
                .label(crate::desktop::view::lifecycle::OPEN_FOLDER)
                .small()
                .on_click(move |_: &ClickEvent, _, cx: &mut App| open_folder(&folder, cx))
        });
        let check = Button::new("item-not-tidied-check-again")
            .label(CHECK_AGAIN)
            .small()
            .on_click(cx.listener(move |pane, _: &ClickEvent, _, cx| {
                pane.check_again_untidied(untidied, cx);
            }));
        let banner = h_flex()
            .flex_wrap()
            .gap_2()
            .items_center()
            .child(text(
                "item-not-tidied",
                not_tidied(untidied, primary_name(self.primary_branch())),
            ))
            .children(open)
            .child(check)
            .into_any_element();
        Some((Banner::NotTidied, banner))
    }

    /// Check again: the tab and its repository's rows are read again, and
    /// the request that stopped is sent again under its own ID (R-22).
    fn check_again_untidied(&mut self, untidied: Untidied, cx: &mut Context<Self>) {
        let root = self.repo().to_owned();
        self.services.operations().update(cx, |operations, cx| {
            operations.mark_changed(root, true);
            cx.notify();
        });
        self.services.worker().retry(untidied.request, None);
        cx.notify();
    }

    /// The item as the tab last read it.
    #[cfg(all(test, feature = "desktop-test-support"))]
    pub(crate) fn shown_item(&self) -> Option<&ItemDto> {
        self.model.item().rows()
    }
}
