//! Quitting the main window.
//!
//! The Quit action and the window's close request go through one
//! handler. First, a draft an item tab is still beginning is waited for,
//! under "Saving drafts for recovery" and Quit now; then, when item tabs
//! hold unsaved edit text that no draft holds (crash recovery off, or a
//! draft that could not begin), a dialog says how many, naming no item and
//! no text, with Quit anyway and Cancel, the default, which stays and shows
//! the first such tab (Part C fix 1, I1; the Cycle's contract 6). Quit
//! anyway goes on as below. Next, if a draft session's newest text is not
//! yet stored, it refuses, flushes every session and shows "Saving drafts for
//! recovery" with Quit now, which quits at once (the last stored revision
//! survives). If every flush succeeds, quitting goes on as below; if any
//! fails, a dialog says how many drafts could not be saved, with Quit
//! anyway and Cancel, the default, which focuses the first failed draft's
//! Retry in the operation area. Flushing happens before GPUI may quit:
//! `on_app_quit` gets at most 200 ms. While drafts are saved, and while
//! that dialog asks, no confirmation opens and a passphrase prompt is held,
//! neither shown nor answered: quitting going on answers it
//! `Unavailable`, as below; Cancel shows it again.
//!
//! Then, with no job running it quits. With one running it refuses,
//! stops the worker admitting jobs, shows "Finishing" and Quit now, and
//! quits when the job returns. A running automatic poll is cancelled, so
//! it returns at its next safe point (D6 Part D); after ten seconds the
//! words say "Still stopping" and nothing else changes. Either graceful
//! exit joins the worker thread before the app quits. Quit now quits at
//! once: the worker thread is not waited for, and the library's journals
//! recover what it was doing. Either way a prompt the running job waits on
//! is answered `Unavailable` first, so the job can return.
//!
//! From the moment quitting is asked, the polling scheduler starts nothing
//! (R-33); Cancel on either ask lets it go on.
//!
//! When quitting starts to wait, every open dialog closes and Quit now
//! takes focus (design, Quitting: "the focused Quit now button"), so
//! nothing stands in front of it; while it waits, no dialog opens.

use std::rc::Rc;

use gpui_kit::{
    App, ClickEvent, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement,
    Styled, TestSupportExt, Window,
    component::{
        ActiveTheme, WindowExt,
        button::{Button, ButtonVariants},
        dialog::Confirm,
        h_flex, v_flex,
    },
    div,
};

use super::{
    confirm::CANCEL,
    frame::{self, Footer, Header},
    workspace::Workspace,
};
use crate::desktop::{keys::QuitNow, services::requests::DesktopRequestId};

pub(crate) const QUIT_NOW: &str = "Quit now";
pub(crate) const SAVING_DRAFTS: &str = "Saving drafts for recovery";
pub(crate) const QUIT_ANYWAY: &str = "Quit anyway";
/// What quitting says while the job it waits for is an automatic poll,
/// which is no request and has no label of its own (Fact 16).
pub(crate) const FINISHING_POLL: &str = "Finishing a check for updates";
/// What the wait says after ten seconds (decision 7, R-15). The only place
/// the words live: no other view draws stopping feedback.
pub(crate) const STILL_STOPPING: &str =
    "Still stopping \u{2014} waiting for Manyhands to reach a safe point. Your work is saved.";
const NOT_SAVED_TITLE: &str = "Quit";

/// Where quitting stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum QuitPhase {
    Running,
    /// Asked to quit; flushing every draft session first.
    SavingDrafts,
    /// Asked to quit; waiting for this job to return.
    Finishing(DesktopRequestId),
    /// Quitting.
    Quit,
}

impl Workspace {
    /// What quitting waits for: "Saving drafts for recovery", or
    /// "Finishing" and the command, or "Finishing a check for updates" for
    /// a poll; after ten seconds of waiting for a job, "Still stopping".
    /// Fixed text only.
    pub(crate) fn finishing_text(&self, cx: &App) -> Option<String> {
        let id = match self.quit_phase() {
            QuitPhase::SavingDrafts => return Some(SAVING_DRAFTS.to_owned()),
            QuitPhase::Finishing(id) => id,
            QuitPhase::Running | QuitPhase::Quit => return None,
        };
        let operations = self.services().operations().read(cx);
        if operations.still_stopping() {
            return Some(STILL_STOPPING.to_owned());
        }
        Some(match operations.request(id) {
            Some(request) => format!("Finishing {}", self.intent_label(&request.intent)),
            None if self.services().worker().runs_poll(id) => FINISHING_POLL.to_owned(),
            None => "Finishing".to_owned(),
        })
    }

    /// What quitting waits for, with Quit now.
    /// Quit now is one control, a tab stop whose wrapper holds the focus
    /// and is pressed by Enter, Space or a click; the Kit button inside
    /// only draws it.
    pub(super) fn finishing(&self, window: &Window, cx: &App) -> Option<impl IntoElement + use<>> {
        let ring = cx.theme().ring;
        let focused = self.quit_focus().is_focused(window);
        self.finishing_text(cx).map(|text| {
            h_flex()
                .gap_2()
                .child(
                    div()
                        .id("quit-finishing")
                        .test_support()
                        .aria_label(text.clone())
                        .child(text),
                )
                .child(
                    div()
                        .id("quit-now")
                        .test_support()
                        .aria_label(QUIT_NOW)
                        .track_focus(self.quit_focus())
                        .relative()
                        .rounded_sm()
                        .on_click(|_, window, cx| window.dispatch_action(Box::new(QuitNow), cx))
                        .child(
                            Button::new("quit-now-button")
                                .danger()
                                .label(QUIT_NOW)
                                .tab_stop(false),
                        )
                        .children(focused.then(|| {
                            div()
                                .id("quit-now-focus-ring")
                                .test_support()
                                .absolute()
                                .inset_0()
                                .rounded_sm()
                                .border_2()
                                .border_color(ring)
                        })),
                )
        })
    }
}

/// What the drafts-not-saved dialog chose.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum NotSavedChoice {
    QuitAnyway,
    /// Stay: the first failed draft's Flush row is highlighted in Activity
    /// and its list focused, or the item area when Activity is hidden.
    Cancel,
}

type Choose = Rc<dyn Fn(NotSavedChoice, &mut Window, &mut App)>;

/// The dialog a failed flush on quit opens: how many drafts could not be
/// saved, naming no item and no draft, with Quit anyway and Cancel, the
/// default (Enter and Escape).
pub(crate) struct DraftsNotSaved {
    pub count: usize,
}

impl DraftsNotSaved {
    pub(crate) fn message(&self) -> String {
        match self.count {
            1 => "1 draft could not be saved for recovery".to_owned(),
            n => format!("{n} drafts could not be saved for recovery"),
        }
    }

    /// Opens the dialog; `choose` gets the choice once it has closed.
    pub(crate) fn open(
        self,
        window: &mut Window,
        cx: &mut App,
        choose: impl Fn(NotSavedChoice, &mut Window, &mut App) + 'static,
    ) {
        open_asking(DRAFTS_NOT_SAVED, self.message(), window, cx, choose);
    }
}

/// The dialog quitting opens when item tabs hold unsaved edit text that no
/// draft holds (Part C fix 1, I1): crash recovery off, or a draft that
/// could not begin. It says how many, naming no item and no text, with
/// Quit anyway and Cancel, the default (Enter and Escape), which stays and
/// shows the first such tab. D2's own question, when it applies, comes
/// after Quit anyway.
pub(crate) struct EditsNotKept {
    pub count: usize,
}

impl EditsNotKept {
    pub(crate) fn message(&self) -> String {
        unkept_tabs(self.count)
    }

    /// Opens the dialog; `choose` gets the choice once it has closed.
    pub(crate) fn open(
        self,
        window: &mut Window,
        cx: &mut App,
        choose: impl Fn(NotSavedChoice, &mut Window, &mut App) + 'static,
    ) {
        open_asking(EDITS_NOT_KEPT, self.message(), window, cx, choose);
    }
}

/// How many tabs hold unsaved changes that no draft keeps, in words that
/// name no item and no text.
pub(crate) fn unkept_tabs(count: usize) -> String {
    match count {
        1 => "1 tab has unsaved changes that are not kept as a draft".to_owned(),
        n => format!("{n} tabs have unsaved changes that are not kept as drafts"),
    }
}

/// The header's title: the ask's title, as the Kit's title slot drew it.
const TITLE_ID: &str = "quit-ask-title";

/// A quit question's element IDs.
struct AskIds {
    dialog: &'static str,
    message: &'static str,
    cancel: &'static str,
    quit: &'static str,
}

const DRAFTS_NOT_SAVED: AskIds = AskIds {
    dialog: "drafts-not-saved-dialog",
    message: "drafts-not-saved-message",
    cancel: "drafts-not-saved-cancel",
    quit: "drafts-not-saved-quit",
};

const EDITS_NOT_KEPT: AskIds = AskIds {
    dialog: "edits-not-kept-dialog",
    message: "edits-not-kept-message",
    cancel: "edits-not-kept-cancel",
    quit: "edits-not-kept-quit",
};

/// Opens a quit question: `message`, with Cancel, the default, and Quit
/// anyway; `choose` gets the choice once it has closed.
fn open_asking(
    ids: AskIds,
    message: String,
    window: &mut Window,
    cx: &mut App,
    choose: impl Fn(NotSavedChoice, &mut Window, &mut App) + 'static,
) {
    let choose: Choose = Rc::new(choose);
    window.open_dialog(cx, move |base, _, cx| {
        let (ok, cancel) = (choose.clone(), choose.clone());
        let header = Header {
            icon: None,
            title: NOT_SAVED_TITLE.into(),
            description: None,
            ids: (TITLE_ID, None),
        };
        frame::dialog(base, header, cx)
            .close_button(false)
            .overlay_closable(false)
            .child(not_saved_body(&ids, &message, &choose, cx))
            // Enter: Cancel, the default; the Kit closes the dialog.
            .on_ok(move |_, window, cx| {
                ok(NotSavedChoice::Cancel, window, cx);
                true
            })
            .on_cancel(move |_, window, cx| {
                cancel(NotSavedChoice::Cancel, window, cx);
                true
            })
    });
}

fn not_saved_body(
    ids: &AskIds,
    message: &str,
    choose: &Choose,
    cx: &App,
) -> impl IntoElement + use<> {
    let button = |id: &'static str, label: &'static str, choice: NotSavedChoice| {
        let choose = choose.clone();
        let button = Button::new(format!("{id}-button")).label(label);
        let button = match choice {
            NotSavedChoice::Cancel => button.primary(),
            NotSavedChoice::QuitAnyway => button.danger(),
        };
        let press = Rc::new(move |window: &mut Window, cx: &mut App| {
            window.close_dialog(cx);
            choose(choice, window, cx);
        });
        let enter = press.clone();
        // Enter on a focused button presses that button: its wrapper takes
        // the dialog's Enter (`Confirm`, on key down), whose default is
        // Cancel.
        div()
            .id(id)
            .test_support()
            .aria_label(label)
            .on_action(move |_: &Confirm, window, cx| enter(window, cx))
            .child(button.on_click(move |_: &ClickEvent, window, cx| press(window, cx)))
    };
    let content = v_flex().child(
        div()
            .id(ids.message)
            .test_support()
            .aria_label(message.to_owned())
            .text_sm()
            .child(message.to_owned()),
    );
    // The safe choice is the first Tab stop: one stray Tab and Enter does
    // not quit.
    let buttons = vec![
        button(ids.cancel, CANCEL, NotSavedChoice::Cancel).into_any_element(),
        button(ids.quit, QUIT_ANYWAY, NotSavedChoice::QuitAnyway).into_any_element(),
    ];
    v_flex()
        .id(ids.dialog)
        .test_support()
        .child(frame::body(content))
        .child(frame::footer(
            Footer {
                hint: None,
                buttons,
            },
            cx,
        ))
}

#[cfg(all(test, feature = "desktop-test-support"))]
#[path = "quit_support.rs"]
pub(crate) mod support;

#[cfg(all(test, feature = "desktop-test-support"))]
#[path = "quit_tests.rs"]
mod tests;
