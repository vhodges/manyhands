//! What the tab shows of its saves (design, Save states; R-14): the
//! header's Save, the pill while editing, and the banners a save raises,
//! each in the words of `model::edit::save_state`.
//!
//! - **Save** (`save` icon, "Save a checkpoint on this computer (Ctrl S)")
//!   is enabled only while dirty, not saving and not in the review; D2
//!   retiring the last save's revision, or storing newer text again, is
//!   still saving. On an unverified base it reads "Review before saving".
//!   An empty required field, or a relationship rejection held for what
//!   the session proposes, disables it, and every other save, its tooltip
//!   saying why (`save_blocked`).
//! - **The pill** while editing: "Saving…" while D2 finishes the last
//!   save; otherwise unsaved while dirty, and saved on this
//!   computer when clean, not shared yet once a save has found a selected
//!   publication remote (fact 41).
//! - **The banners**: check the current version, with Review…, on an
//!   unverified base until the review opens; a hand-off owed, with Resume;
//!   a pending checkpoint, with Retry; the change banner, after an
//!   `external_change` answer until the review's choices are used, or once
//!   a refresh finds the item changed under the draft, with Compare…,
//!   which opens the review, but for while it is open (R-68); a refusal,
//!   with the library's message and code, and Retry when its recovery
//!   offers the request again. A new item's create refused for another file
//!   at its path says so and that the draft is kept, once D2 has read the
//!   path (R-22), and is shown as any other refusal when D2 could not read
//!   it; one refused for want of initials says so, and its Open Settings
//!   opens Settings on the repository (R-21).

use std::path::PathBuf;

use gpui_kit::{
    AnyElement, App, ClickEvent, Context, EventEmitter, IntoElement, ParentElement, Styled,
    component::{ActiveTheme, Disableable, Icon, Sizable, button::Button, h_flex, v_flex},
};
use manyhands::results::{RecoveryActionKind, ResultCode};

use super::Phase;
use crate::desktop::{
    assets::icon_path,
    model::create::{INITIALS_NEEDED, OPEN_SETTINGS, path_held_draft_kept},
    model::edit::save_state::{
        REVIEW_BEFORE_SAVING, SAVE, SAVE_TOOLTIP, SaveState, before_save, save_banner, save_offer,
        save_state,
    },
    model::edit::{COMPARE, fields::missing},
    view::item::{
        ItemPane,
        banners::Banner,
        pill::{PillState, edit_state, save_pill},
        text,
    },
};

/// A create's `initials_required` banner asked for Settings on its
/// repository, where its initials are set (R-21).
pub(crate) struct InitialsInSettings(pub PathBuf);

impl EventEmitter<InitialsInSettings> for ItemPane {}

/// What the tab says of a create the library refused for its place or its
/// short code.
enum Refused {
    /// The registry is reading the path for whether this draft's own item
    /// is there: the review, or the words, follow.
    Checking,
    Said(String),
}

impl ItemPane {
    /// The words of a never-created session's create the library refused
    /// (R-21, R-22): another file at its path keeps the draft, once the
    /// registry has read the path and found no item of this draft's there
    /// (`create`); a repository with no initials says so, and its banner
    /// points to Settings. `None` for any other refusal, and for a path the
    /// registry could not read, where what is there is not known: the
    /// library's refusal is shown as any other's (Part D fix 1, M5).
    fn create_refused(&self, code: ResultCode, cx: &App) -> Option<Refused> {
        let session = self
            .edit
            .session
            .as_ref()
            .filter(|session| session.never_created())?;
        match code {
            ResultCode::OccupiedPath => {
                let registry = self.services.drafts().read(cx);
                let draft = self.live_draft(cx);
                let checking = draft
                    .and_then(|id| registry.session(id))
                    .is_some_and(|session| session.saving().is_some());
                if checking {
                    return Some(Refused::Checking);
                }
                if draft.is_some_and(|id| registry.path_unread(id)) {
                    return None;
                }
                Some(Refused::Said(path_held_draft_kept(&session.base.path)))
            }
            ResultCode::InitialsRequired => Some(Refused::Said(INITIALS_NEEDED.to_owned())),
            _ => None,
        }
    }

    /// Whether Save can save now: editing, and `save_ready`.
    pub(in crate::desktop::view::item) fn save_offered(&self, cx: &App) -> bool {
        self.edit.phase() == Phase::Editing && self.save_ready(cx)
    }

    /// Whether the session has something Save can save, its phase aside:
    /// no save in flight or waiting for its Retry, D2's finishing of the
    /// last one included, dirty, and nothing blocking it (`save_blocked`).
    /// The one reckoning the header's Save, the close dialog's and Done's
    /// prompt's share (Task 27 fix 1, B2).
    pub(in crate::desktop::view::item) fn save_ready(&self, cx: &App) -> bool {
        self.edit.save.run.is_none()
            && !self.store_settling(cx)
            && self.edit_dirty(cx)
            && self.save_blocked(cx).is_none()
    }

    /// Why nothing can be saved now, in the words the tab shows: a required
    /// field left empty (`missing_field`), else a relationship rejection
    /// held for what the session proposes (`relations_blocked`, R-26). It
    /// is the one call every save consults: each offer, `start_save`, and
    /// `send_save`, where a deferred save is finally sent (Task 20 fix 1).
    pub(in crate::desktop::view::item) fn save_blocked(&self, cx: &App) -> Option<&'static str> {
        self.missing_field(cx).or_else(|| self.relations_blocked())
    }

    /// The message of a field that blocks a save (design, Named controls in
    /// the details sheet): the session's fields, kept or not, or, with no
    /// session, those of the draft restored here, leave a Title, Type or
    /// Status empty, or hold a Queue, Priority or Assignee that is not
    /// valid. Every save waits until it is filled or corrected.
    fn missing_field(&self, cx: &App) -> Option<&'static str> {
        if let Some(session) = &self.edit.session {
            return missing(&session.meta);
        }
        let registry = self.services.drafts().read(cx);
        let id = registry.attached(&self.tab_key())?;
        missing(registry.session(id)?.current())
    }

    /// The header's Save while editing, before Done. While a required field
    /// is empty, its tooltip says so.
    pub(in crate::desktop::view::item) fn save_action(&self, cx: &mut Context<Self>) -> AnyElement {
        let label = match before_save(self.saves_directly()) {
            SaveState::ReviewBeforeSaving => REVIEW_BEFORE_SAVING,
            _ => SAVE,
        };
        Button::new("item-save")
            .label(label)
            .small()
            .icon(Icon::default().path(icon_path("save")))
            .tooltip(self.save_blocked(cx).unwrap_or(SAVE_TOOLTIP))
            .disabled(!self.save_offered(cx))
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                this.save_requested(window, cx);
            }))
            .into_any_element()
    }

    /// The pill while a session is made ready or lives; `None` while
    /// viewing, when the item decides.
    pub(in crate::desktop::view::item) fn edit_pill(&self, cx: &App) -> Option<PillState> {
        let (phase, dirty) = (self.edit.phase(), self.edit_dirty(cx));
        if phase != Phase::Editing {
            return edit_state(phase, dirty);
        }
        // D2 finishing the last save is still saving.
        if self.store_settling(cx) {
            return edit_state(Phase::Saving, dirty);
        }
        let saved = self
            .edit
            .session
            .as_ref()
            .is_some_and(|session| session.saved());
        let state = if dirty {
            SaveState::Unsaved
        } else {
            SaveState::SavedLocally {
                publication_pending: saved && self.edit.save.remote,
            }
        };
        save_pill(state)
    }

    /// The banners the tab's saves raise.
    pub(in crate::desktop::view::item) fn save_banners(
        &self,
        cx: &mut Context<Self>,
    ) -> Vec<(Banner, AnyElement)> {
        let mut banners = Vec::new();
        if !self.editing() {
            return banners;
        }
        // While the review is open, Retry and Resume wait, as Save does; and
        // no review opens while a save is kept for its Retry (I2).
        let reviewing = self.edit.phase() == Phase::Review;
        let kept = self.edit.save.run.is_some();
        // Retry and Resume wait while the item's close or merge is
        // unfinished (R-23).
        let waits = self.edits_wait(cx);
        if !reviewing && !self.saves_directly() {
            let state = before_save(false);
            let action = match kept {
                true => None,
                false => action("item-save-review", state, false, cx, |this, cx| {
                    this.open_review(cx)
                }),
            };
            banners.push((
                Banner::ReviewBeforeSaving,
                row("item-save-unverified", state, action),
            ));
        }
        let state = self
            .edit
            .save
            .answer
            .as_ref()
            .map(|answer| save_state(answer.code, &answer.effects, self.edit.save.remote));
        // The change banner (R-68): a save answered `external_change`, until
        // the review's choices are used, or a refresh found the item changed
        // under the draft. Compare… opens the review, but not over a save
        // kept for its Retry; while it is open the banner stays, with nothing
        // to press.
        let changed = matches!(self.edit.changed, Some((_, _, true)));
        if state == Some(SaveState::Changed) || changed {
            let compare = (self.edit.phase() == Phase::Editing && !kept).then(|| {
                Button::new("item-save-compare")
                    .label(COMPARE)
                    .small()
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.open_review(cx)))
            });
            banners.push((
                Banner::Changed,
                row("item-save-changed", SaveState::Changed, compare),
            ));
        }
        let (Some(answer), Some(state)) = (&self.edit.save.answer, state) else {
            return banners;
        };
        match state {
            SaveState::DiscoveryPending => {
                let resume = match reviewing {
                    true => None,
                    false => action("item-save-resume", state, waits, cx, |this, cx| {
                        this.resume_save(cx)
                    }),
                };
                banners.push((
                    Banner::DiscoveryPending,
                    row("item-save-pending", state, resume),
                ));
            }
            SaveState::CheckpointFailed => {
                let retry = match reviewing {
                    true => None,
                    false => action("item-save-retry", state, waits, cx, |this, cx| {
                        this.retry_save(cx)
                    }),
                };
                banners.push((
                    Banner::CheckpointFailed,
                    row("item-save-failed", state, retry),
                ));
            }
            SaveState::Refused(code) => {
                let refused = match self.create_refused(code, cx) {
                    Some(Refused::Checking) => return banners,
                    Some(Refused::Said(words)) => Some(words),
                    None => save_banner(state).map(str::to_owned),
                };
                let muted = cx.theme().muted_foreground;
                let offered = !reviewing
                    && answer
                        .recovery
                        .iter()
                        .any(|action| action.action == RecoveryActionKind::RequestRetry);
                let again = offered.then(|| {
                    Button::new("item-save-again")
                        .label(super::RETRY)
                        .small()
                        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                            this.save_requested(window, cx);
                        }))
                });
                // R-21: initials are the repository's settings.
                let settings = (code == ResultCode::InitialsRequired).then(|| {
                    Button::new("item-save-settings")
                        .label(OPEN_SETTINGS)
                        .small()
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            cx.emit(InitialsInSettings(PathBuf::from(this.repo())));
                        }))
                });
                banners.push((
                    Banner::Refused,
                    v_flex()
                        .gap_1()
                        .children(refused.map(|words| text("item-save-refused", words)))
                        .child(text("item-save-message", answer.message.clone()).text_color(muted))
                        .child(text("item-save-code", code.as_str()).text_color(muted))
                        .children(again)
                        .children(settings)
                        .into_any_element(),
                ));
            }
            SaveState::Changed
            | SaveState::Unsaved
            | SaveState::SavedLocally { .. }
            | SaveState::ReviewBeforeSaving => {}
        }
        banners
    }
}

/// A banner's words for `state`, as the element `id`, and its action.
fn row(id: &'static str, state: SaveState, action: Option<Button>) -> AnyElement {
    h_flex()
        .flex_wrap()
        .gap_3()
        .items_center()
        .children(save_banner(state).map(|words| text(id, words)))
        .children(action)
        .into_any_element()
}

/// The action `state` offers, as the button `id`, doing `act`; disabled
/// while `waits`.
fn action(
    id: &'static str,
    state: SaveState,
    waits: bool,
    cx: &mut Context<ItemPane>,
    act: impl Fn(&mut ItemPane, &mut Context<ItemPane>) + 'static,
) -> Option<Button> {
    let label = save_offer(state)?;
    Some(
        Button::new(id)
            .label(label)
            .small()
            .disabled(waits)
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| act(this, cx))),
    )
}
