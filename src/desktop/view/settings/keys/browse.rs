//! Browse… beside the Import form's key file fields (ticket vh-bwrpp), as
//! Add repository's Folder has (`add_repository/browse.rs`): the platform's
//! chooser for one file, one at a time. While it is open both Browse… are
//! disabled and the note under the fields says "Choosing a file…"; a
//! dismissal leaves the field as it was; after a platform failure Browse…
//! is disabled for the page's life, the note saying why, and the fields
//! stay usable; a choice that is not text leaves the field and the note
//! says so, until the next Browse… or a submit of the form. An answer that
//! arrives after the form was hidden still fills its field, which keeps its
//! text while hidden.
//!
//! A private key chosen by Browse… fills the public field with its `.pub`,
//! looked up off the UI thread, when that file exists and the field, when
//! the look-up answers, is empty or holds what the page filled before. A
//! path the page filled follows the next private choice, or empties, and
//! empties when the person types the private path; one the person typed or
//! chose stays. A submit forgets the page's fill and drops a look-up still
//! pending.

use std::path::{Path, PathBuf};

use gpui_kit::{
    ClickEvent, Context, IntoElement, ParentElement, PathPromptOptions, Styled, Window,
    component::{ActiveTheme, Disableable, WindowExt, button::Button, h_flex},
    div,
};

use super::super::wrapped;
use super::render::note;
use super::{
    BROWSE, BROWSE_NOT_TEXT, BROWSE_PRIVATE, BROWSE_PROMPT, BROWSE_PUBLIC, BROWSE_UNAVAILABLE,
    CHOOSING, KeysPage, PRIVATE_BROWSE, PRIVATE_FIELD, PUBLIC_BROWSE, PUBLIC_FIELD,
};

/// A key file field with a Browse….
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum KeyFile {
    Private,
    Public,
}

impl KeyFile {
    /// The field the chosen path fills.
    fn field(self) -> &'static str {
        match self {
            Self::Private => PRIVATE_FIELD,
            Self::Public => PUBLIC_FIELD,
        }
    }

    /// Its Browse…'s ID.
    fn browse(self) -> &'static str {
        match self {
            Self::Private => PRIVATE_BROWSE,
            Self::Public => PUBLIC_BROWSE,
        }
    }

    /// Its Browse…'s accessible name, which tells the two apart.
    fn name(self) -> &'static str {
        match self {
            Self::Private => BROWSE_PRIVATE,
            Self::Public => BROWSE_PUBLIC,
        }
    }
}

/// The public key beside `private`: its path with `.pub` appended, as
/// `ssh-keygen` names the pair, so `key.pem` gives `key.pem.pub`.
pub(super) fn public_sibling(private: &Path) -> PathBuf {
    let mut public = private.as_os_str().to_owned();
    public.push(".pub");
    PathBuf::from(public)
}

/// What the platform's chooser answered.
enum Answer {
    Chosen(Vec<PathBuf>),
    Dismissed,
    Failed,
}

impl KeysPage {
    /// Browse… is disabled: the chooser is open, or the platform failed.
    fn browse_disabled(&self) -> bool {
        self.browsing.is_some() || self.browse_unavailable
    }

    /// A submit ends what Browse… left on the form it emptied: the note, the
    /// path the page filled and a `.pub` look-up still pending. A chooser
    /// still open stays, and fills the fresh form when it answers.
    pub(super) fn end_browse(&mut self) {
        self.browse_not_text = false;
        self.public_filled = None;
        self.public_check = None;
    }

    /// Browse…: asks the platform for one file for `file`.
    pub(super) fn browse(&mut self, file: KeyFile, window: &mut Window, cx: &mut Context<Self>) {
        if window.has_active_dialog(cx) || self.browse_disabled() {
            return;
        }
        self.browse_not_text = false;
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(BROWSE_PROMPT.into()),
        });
        self.browsing = Some(cx.spawn_in(window, async move |this, cx| {
            let answer = match answer.await {
                Ok(Ok(Some(paths))) => Answer::Chosen(paths),
                Ok(Ok(None)) => Answer::Dismissed,
                Ok(Err(_)) | Err(_) => Answer::Failed,
            };
            let _ = this.update_in(cx, |this, window, cx| {
                this.answered(file, answer, window, cx)
            });
        }));
        cx.notify();
    }

    fn answered(
        &mut self,
        file: KeyFile,
        answer: Answer,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.browsing = None;
        match answer {
            Answer::Chosen(paths) => self.chosen(file, paths, window, cx),
            // Dismissed: the field stays as it was.
            Answer::Dismissed => {}
            Answer::Failed => self.browse_unavailable = true,
        }
        cx.notify();
    }

    /// Browse… chose `paths`: the first fills `file`'s field, unless it is
    /// not text.
    fn chosen(
        &mut self,
        file: KeyFile,
        paths: Vec<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(path) = paths.into_iter().next() else {
            return;
        };
        let Some(text) = path.to_str() else {
            self.browse_not_text = true;
            return;
        };
        let text = text.to_owned();
        self.inputs[file.field()].update(cx, |input, cx| input.set_value(text, window, cx));
        match file {
            KeyFile::Private => self.check_public(path, window, cx),
            // The person's choice, which a private choice never replaces.
            KeyFile::Public => self.public_filled = None,
        }
    }

    /// Looks up, off the UI thread, whether `private`'s `.pub` exists, and
    /// answers `public_checked`. A newer private choice drops an older
    /// look-up.
    fn check_public(&mut self, private: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let public = public_sibling(&private);
        let found = cx
            .background_executor()
            .spawn(async move { public.is_file().then_some(public) });
        self.public_check = Some(cx.spawn_in(window, async move |this, cx| {
            let public = found.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.public_checked(public, window, cx)
            });
        }));
    }

    /// The person typed in the private key field: a pending look-up is
    /// dropped, and a public path the page filled, still there, is emptied,
    /// so the form never pairs it with another private key.
    pub(super) fn private_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.public_check = None;
        let Some(filled) = self.public_filled.take() else {
            return;
        };
        if self.text(PUBLIC_FIELD, cx) == filled {
            self.inputs[PUBLIC_FIELD].update(cx, |input, cx| input.set_value("", window, cx));
            cx.notify();
        }
    }

    /// The look-up answered `public`. The public field takes it, or is
    /// emptied when there is none, only while it is empty or holds what
    /// the page filled: decided now, not when the key was chosen.
    fn public_checked(
        &mut self,
        public: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.public_check = None;
        let current = self.text(PUBLIC_FIELD, cx);
        let ours = current.is_empty() || self.public_filled.as_deref() == Some(current.as_str());
        if !ours {
            return;
        }
        let text = public.and_then(|path| path.to_str().map(str::to_owned));
        let wanted = text.clone().unwrap_or_default();
        if current != wanted {
            self.inputs[PUBLIC_FIELD].update(cx, |input, cx| input.set_value(wanted, window, cx));
        }
        self.public_filled = text;
        cx.notify();
    }

    /// `file`'s field with its Browse… beside it.
    pub(super) fn key_file(
        &self,
        file: KeyFile,
        label: &'static str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let button = Button::new((file.browse(), 0usize))
            .label(BROWSE)
            .accessibility_label(file.name())
            .disabled(self.browse_disabled())
            .on_click(
                cx.listener(move |this, _: &ClickEvent, window, cx| this.browse(file, window, cx)),
            );
        h_flex()
            .gap_2()
            .items_end()
            .child(self.field(file.field(), label, cx))
            .child(wrapped(
                file.browse(),
                file.name(),
                &self.focus[file.browse()],
                &self.scroll,
                button,
            ))
    }

    /// The note under the key file fields, when it has one to say.
    pub(super) fn browse_note(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let why = if self.browsing.is_some() {
            CHOOSING
        } else if self.browse_unavailable {
            BROWSE_UNAVAILABLE
        } else if self.browse_not_text {
            BROWSE_NOT_TEXT
        } else {
            return None;
        };
        let muted = cx.theme().muted_foreground;
        Some(
            div()
                .text_xs()
                .text_color(muted)
                .child(note("key-import-browse-note", why)),
        )
    }

    /// The platform's chooser answered with a failure, which the test
    /// platform cannot give.
    #[cfg(all(test, feature = "desktop-test-support"))]
    pub(crate) fn browse_failed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.answered(KeyFile::Private, Answer::Failed, window, cx);
    }
}
