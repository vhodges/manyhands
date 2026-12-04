//! The state pill (design, State pill): where the tab stands, in an icon
//! and words that always go together, never colour alone. Its tooltip
//! gives the context kind, branch and worktree the item was read from; a
//! new item's stand-in, read from nowhere, has none.
//!
//! While viewing, the pill reads the item: a context that needs recovery,
//! a closed or closing ticket, a kept or stored draft, then the copy it was read
//! from. While a session is made ready or lives, the pill reads its phase
//! (`edit_state`). While a share or a post of the item runs, the pill
//! reads its stage instead (`progress_pill`): "Sharing · …" or
//! "Posting · …" (design, Stage text). Once the item's share has
//! finished, while no session lives, the pill reads its outcome
//! (`outcome_pill`, design, Outcomes and routes).

use gpui_kit::{
    App, Hsla, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, TestSupportExt,
    component::{ActiveTheme, Icon, h_flex, spinner::Spinner, tooltip::Tooltip},
    div, px,
};
use manyhands::repository::{ClosureState, ItemContextKind, ItemDto};

use crate::desktop::{
    assets::icon_path,
    model::{
        edit::{Phase, save_state::SaveState},
        item::{context_problems, provenance_label},
    },
};

/// While a post's index refresh runs, before the thread is read again
/// (design, Lane D, Posting; RFC desktop IA :204-205).
pub(crate) const UPDATING_LIST: &str = "Updating the list\u{2026}";

/// The pill's text.
const TEXT_SIZE: f32 = 12.;
/// Its icon.
const ICON_SIZE: f32 = 13.;

/// Where the tab stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PillState {
    /// Viewing the primary copy.
    ViewingShared,
    /// Viewing the item's own context copy.
    ViewingPrivate,
    /// Viewing, with a kept or stored draft (decision 15).
    ViewingDraftKept,
    /// Preparing or Loading the private copy.
    Preparing,
    Saving,
    Review,
    /// Editing, dirty.
    EditingUnsaved,
    /// Editing, saved and clean; `not_shared` with a selected publication
    /// remote.
    EditingSaved {
        not_shared: bool,
    },
    /// A closed ticket.
    Closed,
    /// A closed ticket, with a kept or stored draft.
    ClosedDraftKept,
    /// A ticket whose closure is on its branch and not yet on the primary
    /// (Part E).
    Closing,
    /// A closing ticket, with a kept or stored draft.
    ClosingDraftKept,
    /// The item's context needs recovery.
    NeedsAttention,
    /// Recovery needed, with a kept or stored draft.
    NeedsAttentionDraftKept,
}

/// The pill's words for `state`.
pub(crate) fn pill_words(state: PillState) -> &'static str {
    match state {
        PillState::ViewingShared => "Viewing the shared copy",
        PillState::ViewingPrivate => "Viewing your private copy",
        PillState::ViewingDraftKept => "Viewing · unsaved changes kept",
        PillState::Preparing => "Getting a private copy ready…",
        PillState::Saving => "Saving…",
        PillState::Review => "Reviewing changes",
        PillState::EditingUnsaved => "Editing · unsaved changes",
        PillState::EditingSaved { not_shared: false } => "Editing · saved on this computer",
        PillState::EditingSaved { not_shared: true } => {
            "Editing · saved on this computer · not shared yet"
        }
        PillState::Closed => "Closed",
        PillState::ClosedDraftKept => "Closed · unsaved changes kept",
        PillState::Closing => "Closing",
        PillState::ClosingDraftKept => "Closing · unsaved changes kept",
        PillState::NeedsAttention => "Needs attention",
        PillState::NeedsAttentionDraftKept => "Needs attention · unsaved changes kept",
    }
}

/// The viewing state of `item`, read while no edit session lives:
/// recovery first, then closure, then a kept or stored draft, then the
/// copy it was read from. An unverified root is the shared copy.
pub(crate) fn viewing_state(item: &ItemDto, draft_kept: bool) -> PillState {
    if !context_problems(item).is_empty() {
        if draft_kept {
            PillState::NeedsAttentionDraftKept
        } else {
            PillState::NeedsAttention
        }
    } else if item
        .closure
        .as_ref()
        .is_some_and(|closure| closure.state == ClosureState::Closed)
    {
        if draft_kept {
            PillState::ClosedDraftKept
        } else {
            PillState::Closed
        }
    } else if item
        .closure
        .as_ref()
        .is_some_and(|closure| closure.state == ClosureState::Closing)
    {
        if draft_kept {
            PillState::ClosingDraftKept
        } else {
            PillState::Closing
        }
    } else if draft_kept {
        PillState::ViewingDraftKept
    } else if item.context.kind == ItemContextKind::Active {
        PillState::ViewingPrivate
    } else {
        PillState::ViewingShared
    }
}

/// The state of a tab whose session is being made ready or lives, from
/// its `phase`; `None` while viewing, when the item decides
/// (`viewing_state`). A clean editor has nothing unsaved: what it shows is
/// what is saved on this computer. Whether it is shared yet is read only
/// after a save (fact 41), so a session that has not saved says nothing
/// of it.
pub(crate) fn edit_state(phase: Phase, dirty: bool) -> Option<PillState> {
    match phase {
        Phase::Viewing => None,
        Phase::Preparing(_) | Phase::Loading => Some(PillState::Preparing),
        Phase::Editing if dirty => Some(PillState::EditingUnsaved),
        Phase::Editing => Some(PillState::EditingSaved { not_shared: false }),
        Phase::Saving => Some(PillState::Saving),
        Phase::Review => Some(PillState::Review),
    }
}

/// The pill of a save `state` the pill says (design, Save states): unsaved,
/// or saved on this computer, not shared yet with a selected publication
/// remote; `None` for a state a banner says.
pub(crate) fn save_pill(state: SaveState) -> Option<PillState> {
    match state {
        SaveState::Unsaved => Some(PillState::EditingUnsaved),
        SaveState::SavedLocally {
            publication_pending,
        } => Some(PillState::EditingSaved {
            not_shared: publication_pending,
        }),
        SaveState::DiscoveryPending
        | SaveState::CheckpointFailed
        | SaveState::Changed
        | SaveState::ReviewBeforeSaving
        | SaveState::Refused(_) => None,
    }
}

/// What the pill draws beside its words.
enum Mark {
    Icon(&'static str),
    Spinner,
}

/// The mark and its colour for `state` (design, State pill).
fn look(state: PillState, cx: &App) -> (Mark, Hsla) {
    let theme = cx.theme();
    match state {
        PillState::ViewingShared | PillState::ViewingPrivate => {
            (Mark::Icon("circle-check"), theme.success)
        }
        PillState::ViewingDraftKept
        | PillState::Review
        | PillState::EditingUnsaved
        | PillState::EditingSaved { .. } => (Mark::Icon("pencil"), theme.warning),
        PillState::Preparing | PillState::Saving => (Mark::Spinner, theme.info),
        PillState::Closed | PillState::ClosedDraftKept => {
            (Mark::Icon("archive"), theme.secondary_foreground)
        }
        PillState::Closing | PillState::ClosingDraftKept => {
            (Mark::Icon("git-merge"), theme.warning)
        }
        PillState::NeedsAttention | PillState::NeedsAttentionDraftKept => {
            (Mark::Icon("circle-alert"), theme.danger)
        }
    }
}

/// The pill for `state`, with the context of `read`, the item as the tab
/// read it, in its tooltip. A new item's stand-in, read from nowhere, has
/// no tooltip (Part D fix 1, M2).
pub(super) fn pill(state: PillState, read: Option<&ItemDto>, cx: &App) -> impl IntoElement + use<> {
    let (mark, color) = look(state, cx);
    drawn(mark, color, pill_words(state).into(), read, cx)
}

/// The pill of a running share or post of the item, in `words` with a
/// spinner, and the context of `read` in its tooltip.
pub(super) fn progress_pill(
    words: String,
    read: Option<&ItemDto>,
    cx: &App,
) -> impl IntoElement + use<> {
    drawn(Mark::Spinner, cx.theme().info, words.into(), read, cx)
}

/// The pill of the item's finished share, in its outcome's `words`: one
/// that needs `attention` has its look; the rest, the shared copy's.
pub(super) fn outcome_pill(
    words: &str,
    attention: bool,
    read: Option<&ItemDto>,
    cx: &App,
) -> impl IntoElement + use<> {
    let state = if attention {
        PillState::NeedsAttention
    } else {
        PillState::ViewingShared
    };
    let (mark, color) = look(state, cx);
    drawn(mark, color, words.to_owned().into(), read, cx)
}

fn drawn(
    mark: Mark,
    color: Hsla,
    words: SharedString,
    read: Option<&ItemDto>,
    cx: &App,
) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let tooltip = read.map(|item| provenance_label(&item.context));
    let mark = match mark {
        Mark::Icon(name) => Icon::default()
            .path(icon_path(name))
            .w(px(ICON_SIZE))
            .h(px(ICON_SIZE))
            .text_color(color)
            .into_any_element(),
        Mark::Spinner => Spinner::new().color(color).into_any_element(),
    };
    let mut pill = div()
        .id("item-pill")
        .test_support()
        .aria_label(words.clone())
        .flex_none();
    if let Some(tooltip) = tooltip {
        pill = pill.tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx));
    }
    pill.child(
        h_flex()
            .gap(px(6.))
            .items_center()
            .px(px(10.))
            .py(px(4.))
            .rounded(px(5.))
            .bg(theme.secondary)
            .border_1()
            .border_color(theme.border)
            .whitespace_nowrap()
            .text_size(px(TEXT_SIZE))
            .text_color(color)
            .child(mark)
            .child(words),
    )
}
