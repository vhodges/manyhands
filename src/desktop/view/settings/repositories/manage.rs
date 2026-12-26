//! The Repositories page's registered repositories (design, Settings /
//! Repositories): each registration `list_repositories` gives, and for
//! the one chosen, its identity and initials, and Remove.
//!
//! **Identity and initials.** The identity shown is the one the library
//! reads for the repository, `repository_identity`: the name and email a
//! commit would carry, the configuration level they come from, and the
//! initials a short code would be composed with. (`inspect_repository`
//! says only whether one is available.) The form starts from that name
//! and email; its initials are left as they are, cleared, or set, which
//! is the library's `InitialsChange`. Set identity builds
//! `Intent::RepoIdentitySet` and opens the confirmation dialog; once a
//! request of it finishes, the identity is read again and shown. The
//! first read for a newly chosen root fills only the fields still empty,
//! so a slow read never overwrites typing (Wave 04 Cycle 04 Part G item 5).
//!
//! **Manage** asks the settings host to choose the row's repository, the
//! one choice every page that works on one repository shares (design C1).
//!
//! **Remove** builds `Intent::RepoRemove` for the chosen root and opens
//! the confirmation dialog, which says local files remain. What a
//! removal (succeeded, or `already_applied`) does to the tabs and the
//! selection, the workspace does, for a removal started from anywhere
//! (`Workspace::operations_changed`). Here the list is read again, and
//! a chosen root the list no longer gives is let go, which the host hears
//! (`RepositoriesEvent::Forgot`; R-56).
//!
//! The list is read whenever the page is shown (R-32) and whenever a
//! request that registers, removes or sets an identity finishes, whoever
//! started it. Text is fixed strings, the library's own values, and
//! `ResultCode::message()` with its code.

use std::{collections::HashSet, path::PathBuf};

use gpui_kit::{
    App, ClickEvent, Context, EventEmitter, FocusHandle, Focusable, IntoElement, ParentElement,
    Styled, Window,
    component::{
        ActiveTheme, WindowExt,
        button::{Button, ButtonVariants},
        h_flex, v_flex,
    },
    div,
};
use manyhands::{
    repository::{IdentityDto, InitialsChange},
    results::{Outcome, ResultCode},
};

use super::{RepositoriesPage, text};
use crate::desktop::{
    model::{
        list_state::LABEL_BUSY,
        read_state::Read,
        stamp::{Generations, SettingsPage, ViewScope},
    },
    services::{
        ReadKind, ReadResult, Services,
        requests::{DesktopRequestId, Intent, RequestState},
    },
    view::{confirm::confirm, settings::wrapped},
};

pub(crate) const MANAGED_HEADING: &str = "Registered repositories";
pub(crate) const NO_REGISTRATIONS: &str = "No repository is registered yet.";
pub(crate) const READING_REGISTRATIONS: &str = "Reading the registered repositories";
pub(crate) const MANAGE: &str = "Manage";
pub(crate) const MANAGING: &str = "Managing";
pub(crate) const IDENTITY_HEADING: &str = "Identity";
pub(crate) const READING_IDENTITY: &str = "Reading the identity";
pub(crate) const NO_IDENTITY: &str = "Git finds no name and email for this repository.";
pub(crate) const NO_EMAIL: &str = "No email is set";
pub(crate) const NO_INITIALS: &str = "No initials to compose a short code with";
pub(crate) const INITIALS: &str = "Initials";
pub(crate) const INITIALS_FIELD: &str = "Initials (two or three letters or digits)";
pub(crate) const INITIALS_UNCHANGED: &str = "Leave initials as they are";
pub(crate) const INITIALS_CLEAR: &str = "Clear initials";
pub(crate) const INITIALS_SET: &str = "Set initials";
pub(crate) const CHOSEN: &str = "Chosen";
pub(crate) const SET_IDENTITY: &str = "Set identity";
pub(crate) const REMOVE: &str = "Remove repository\u{2026}";
pub(crate) const REMOVE_NOTE: &str =
    "Removing takes the repository out of Manyhands. Its files stay where they are.";

const NAME_FIELD: &str = "identity-name";
const EMAIL_FIELD: &str = "identity-email";
const INITIALS_INPUT: &str = "identity-initials";
const SUBMIT: &str = "identity-submit";
const REMOVE_SUBMIT: &str = "remove-submit";

/// The identity form's inputs.
pub(super) const FIELDS: [&str; 3] = [NAME_FIELD, EMAIL_FIELD, INITIALS_INPUT];
/// The section's other controls, each in a focus-tracking wrapper.
pub(super) const CONTROLS: [&str; 5] = [
    SUBMIT,
    REMOVE_SUBMIT,
    "identity-initials-unchanged",
    "identity-initials-clear",
    "identity-initials-set",
];

/// What the page asks of the settings host, which keeps the one chosen
/// repository (design C1).
pub(crate) enum RepositoriesEvent {
    /// Manage on a row: choose its repository (R-15).
    Manage(PathBuf),
    /// The chosen repository was let go: removed, or no longer listed
    /// (R-56).
    Forgot(PathBuf),
    /// Add or create a repository…: the Add repository sheet opens (AW-3).
    AddRepository,
}

impl EventEmitter<RepositoriesEvent> for RepositoriesPage {}

/// What becomes of the repository's initials.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Initials {
    Unchanged,
    Clear,
    Set,
}

impl Initials {
    const ALL: [Self; 3] = [Self::Unchanged, Self::Clear, Self::Set];

    fn id(self) -> &'static str {
        match self {
            Self::Unchanged => "identity-initials-unchanged",
            Self::Clear => "identity-initials-clear",
            Self::Set => "identity-initials-set",
        }
    }

    /// The marker drawn beside the chosen one.
    fn chosen_id(self) -> &'static str {
        match self {
            Self::Unchanged => "identity-initials-unchanged-chosen",
            Self::Clear => "identity-initials-clear-chosen",
            Self::Set => "identity-initials-set-chosen",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Unchanged => INITIALS_UNCHANGED,
            Self::Clear => INITIALS_CLEAR,
            Self::Set => INITIALS_SET,
        }
    }
}

/// The section's state.
pub(super) struct Managed {
    /// The roots `list_repositories` last gave.
    registrations: Read<Vec<String>>,
    list_generations: Generations,
    list_read: Option<gpui_kit::Task<()>>,
    /// The root the identity form and Remove act on.
    root: Option<PathBuf>,
    identity: Read<Box<IdentityDto>>,
    identity_generations: Generations,
    identity_read: Option<gpui_kit::Task<()>>,
    initials: Initials,
    /// The first identity read for a newly chosen root fills the form's
    /// empty fields.
    prefill: bool,
    /// The name and email it fills them with, at the next frame, which has
    /// the window a field needs.
    pending: Option<(String, String)>,
    /// The focus of each row's Manage, by row.
    rows: Vec<FocusHandle>,
    /// The finished requests already answered, by attempt.
    seen: HashSet<(DesktopRequestId, u32)>,
    /// The removals the session had recorded when the list was last read
    /// for them (`Operations::removals`).
    removals: u64,
}

/// The requests whose finishing can change what the section lists.
fn concerns(intent: &Intent) -> bool {
    matches!(
        intent,
        Intent::RepoCreate { .. }
            | Intent::RepoEnable { .. }
            | Intent::RepoRemove { .. }
            | Intent::RepoSetupCancel { .. }
            | Intent::RepoIdentitySet { .. }
    )
}

impl Managed {
    pub(super) fn new(services: &Services, cx: &mut Context<RepositoriesPage>) -> Self {
        // What finished before the page was made is already in the list
        // it reads now.
        let seen = services
            .operations()
            .read(cx)
            .requests()
            .iter()
            .filter(|request| matches!(request.state, RequestState::Finished(..)))
            .map(|request| (request.id, request.attempt))
            .collect();
        let removals = services.operations().read(cx).removals();
        Self {
            registrations: Read::None,
            list_generations: Generations::default(),
            list_read: None,
            root: None,
            identity: Read::None,
            identity_generations: Generations::default(),
            identity_read: None,
            initials: Initials::Unchanged,
            prefill: false,
            pending: None,
            rows: Vec::new(),
            seen,
            removals,
        }
    }
}

const SCOPE: ViewScope = ViewScope::Settings(SettingsPage::Repositories);

impl RepositoriesPage {
    /// The roots the section lists.
    #[cfg(all(test, feature = "desktop-test-support"))]
    pub(crate) fn registrations(&self) -> Vec<String> {
        match &self.managed.registrations {
            Read::Ready(roots) => roots.clone(),
            _ => Vec::new(),
        }
    }

    /// The page is shown: it reads the registrations again (R-32), so one
    /// made while Settings was closed is listed.
    pub(crate) fn opened(&mut self, cx: &mut Context<Self>) {
        self.load_registrations(cx);
    }

    /// Manage on `root`'s row: the host chooses it (R-15). Nothing under a
    /// dialog.
    pub(in crate::desktop::view::settings) fn manage(
        &mut self,
        root: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !window.has_active_dialog(cx) {
            cx.emit(RepositoriesEvent::Manage(root));
        }
    }

    /// Lets the chosen root go, and tells the host, which chooses no
    /// repository for any page (R-56).
    fn forget_root(&mut self, cx: &mut Context<Self>) {
        if let Some(root) = self.release_root() {
            cx.emit(RepositoriesEvent::Forgot(root));
        }
    }

    /// The host chose no repository: the chosen root is let go.
    pub(crate) fn let_go(&mut self, cx: &mut Context<Self>) {
        self.release_root();
        cx.notify();
    }

    /// Lets the chosen root go, and gives it.
    fn release_root(&mut self) -> Option<PathBuf> {
        self.managed.identity = Read::None;
        self.managed.identity_read = None;
        self.managed.identity_generations.next(SCOPE);
        self.managed.root.take()
    }

    /// The shown identity's name line.
    #[cfg(all(test, feature = "desktop-test-support"))]
    pub(crate) fn identity_shown(&self) -> Option<String> {
        match &self.managed.identity {
            Read::Ready(identity) => Some(name_line(identity)),
            _ => None,
        }
    }

    /// Reads the registered repositories.
    #[allow(clippy::result_large_err)] // `ReadError` carries its scope by value.
    pub(super) fn load_registrations(&mut self, cx: &mut Context<Self>) {
        let stamp = self.managed.list_generations.next(SCOPE);
        if !matches!(self.managed.registrations, Read::Ready(_)) {
            self.managed.registrations = Read::Loading;
        }
        self.managed.list_read = Some(self.services.read(
            ReadKind::Repositories,
            stamp,
            |service| service.list_repositories(),
            cx,
            |this: &mut Self, stamp, result, cx| {
                if !this.managed.list_generations.is_current(&stamp) {
                    return;
                }
                let listed = this.managed.listed_root();
                this.managed.registrations = Read::from_result(result, |list| {
                    list.items.into_iter().map(|summary| summary.root).collect()
                });
                // A chosen root the list gave and gives no more is gone from
                // the registry (ruling R-T13a). One never listed, as the
                // `repo.identity_set` recovery may choose, stays.
                if listed
                    && matches!(this.managed.registrations, Read::Ready(_))
                    && !this.managed.listed_root()
                {
                    this.forget_root(cx);
                }
                cx.notify();
            },
        ));
        cx.notify();
    }

    /// Reads the chosen root's identity.
    #[allow(clippy::result_large_err)] // `ReadError` carries its scope by value.
    fn load_identity(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.managed.root.clone() else {
            return;
        };
        let stamp = self.managed.identity_generations.next(SCOPE);
        self.managed.identity = Read::Loading;
        self.managed.identity_read = Some(self.services.read(
            ReadKind::Identity,
            stamp,
            move |service| {
                let repo = service.resolve_repository(&root)?;
                service.repository_identity(&repo)
            },
            cx,
            |this: &mut Self, stamp, result, cx| {
                if !this.managed.identity_generations.is_current(&stamp) {
                    return;
                }
                if let ReadResult::Ok(identity) = &result
                    && std::mem::take(&mut this.managed.prefill)
                {
                    this.managed.pending = Some((
                        identity.name.clone().unwrap_or_default(),
                        identity.email.clone().unwrap_or_default(),
                    ));
                }
                this.managed.identity = Read::from_result(result, Box::new);
                cx.notify();
            },
        ));
        cx.notify();
    }

    /// The first identity read for its root fills each of the form's fields
    /// that is still empty: text typed while the read was slow stays
    /// (decision 12).
    pub(super) fn apply_prefill(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((name, email)) = self.managed.pending.take() {
            for (id, value) in [(NAME_FIELD, name), (EMAIL_FIELD, email)] {
                self.inputs[id].update(cx, |input, cx| {
                    if input.value().is_empty() {
                        input.set_value(value, window, cx);
                    }
                });
            }
        }
    }

    /// Manages `root`, the repository Settings chose (`SettingsHost::
    /// choose`): the identity form, emptied, is filled from its identity's
    /// read, and Remove acts on it.
    pub(crate) fn manage_root(
        &mut self,
        root: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.managed.root = Some(root);
        self.managed.initials = Initials::Unchanged;
        self.managed.prefill = true;
        self.managed.pending = None;
        for id in FIELDS {
            self.inputs[id].update(cx, |input, cx| input.set_value("", window, cx));
        }
        self.load_identity(cx);
        cx.notify();
    }

    /// The identity form's name field's focus, which the `repo.identity_set`
    /// recovery's route focuses (Settings' `arrive`).
    pub(crate) fn name_focus(&self, cx: &App) -> FocusHandle {
        self.inputs[NAME_FIELD].read(cx).focus_handle(cx)
    }

    fn choose_initials(&mut self, initials: Initials, cx: &mut Context<Self>) {
        self.managed.initials = initials;
        cx.notify();
    }

    /// Set identity: the form's intent, in the confirmation dialog.
    pub(super) fn submit_identity(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if window.has_active_dialog(cx) {
            return;
        }
        let Some(root) = self.managed.root.clone() else {
            return;
        };
        let initials = match self.managed.initials {
            Initials::Unchanged => InitialsChange::Unchanged,
            Initials::Clear => InitialsChange::Clear,
            Initials::Set => InitialsChange::Set(self.text(INITIALS_INPUT, cx)),
        };
        let intent = Intent::RepoIdentitySet {
            root,
            name: self.text(NAME_FIELD, cx),
            email: self.text(EMAIL_FIELD, cx),
            initials,
        };
        debug_assert!(intent.confirmed());
        let origin = window
            .focused(cx)
            .unwrap_or_else(|| self.focus[SUBMIT].clone());
        confirm(intent, origin, &self.services, window, cx);
    }

    /// Remove: `repo remove` of the chosen root, in the confirmation
    /// dialog.
    fn submit_remove(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if window.has_active_dialog(cx) {
            return;
        }
        let Some(root) = self.managed.root.clone() else {
            return;
        };
        let origin = window
            .focused(cx)
            .unwrap_or_else(|| self.focus[REMOVE_SUBMIT].clone());
        confirm(
            Intent::RepoRemove { root },
            origin,
            &self.services,
            window,
            cx,
        );
    }

    /// A request finished: one that registers, removes or sets an identity
    /// reads the list again; one that set the chosen root's identity reads
    /// it again; a removal of the chosen root that succeeded lets it go.
    pub(super) fn operations_changed(&mut self, cx: &mut Context<Self>) {
        let mut list = false;
        let mut identity = false;
        let mut removed = false;
        let operations = self.services.operations().clone();
        for request in operations.read(cx).requests() {
            let RequestState::Finished(outcome, code, ..) = &request.state else {
                continue;
            };
            if !concerns(&request.intent)
                || !self.managed.seen.insert((request.id, request.attempt))
            {
                continue;
            }
            list = true;
            let chosen = request.intent.root() == self.managed.root.as_deref();
            match request.intent {
                Intent::RepoIdentitySet { .. } if chosen => identity = true,
                Intent::RepoRemove { .. }
                    if chosen
                        && (*outcome == Outcome::Success
                            || *code == ResultCode::AlreadyApplied) =>
                {
                    removed = true
                }
                _ => {}
            }
        }
        // A removal this session recorded, a preview answered
        // `already_applied` among them, changes the list.
        let removals = operations.read(cx).removals();
        if removals != self.managed.removals {
            self.managed.removals = removals;
            list = true;
        }
        if removed {
            self.forget_root(cx);
        } else if identity {
            self.load_identity(cx);
        }
        if list {
            self.load_registrations(cx);
        }
    }
}

/// The identity's email line, or that no email is set.
pub(crate) fn email_line(identity: &IdentityDto) -> String {
    match &identity.email {
        Some(email) => format!("Email: {email}"),
        None => NO_EMAIL.to_owned(),
    }
}

/// The identity's name line, or that there is none.
fn name_line(identity: &IdentityDto) -> String {
    match &identity.name {
        Some(name) => format!("Name: {name}"),
        None => NO_IDENTITY.to_owned(),
    }
}

impl RepositoriesPage {
    /// The registrations, each with Manage.
    fn registration_rows(&mut self, cx: &mut Context<Self>) -> gpui_kit::Div {
        let muted = cx.theme().muted_foreground;
        let body = v_flex().gap_1();
        let roots = match &self.managed.registrations {
            Read::None | Read::Loading => {
                return body.child(text("managed-state", READING_REGISTRATIONS));
            }
            Read::Busy => return body.child(text("managed-state", LABEL_BUSY)),
            Read::Failed(code) => {
                return body
                    .child(text("managed-state", code.message()))
                    .child(div().text_xs().text_color(muted).child(code.as_str()));
            }
            Read::Ready(roots) if roots.is_empty() => {
                return body.child(text("managed-state", NO_REGISTRATIONS));
            }
            Read::Ready(roots) => roots.clone(),
        };
        while self.managed.rows.len() < roots.len() {
            self.managed.rows.push(cx.focus_handle());
        }
        let chosen = self.managed.root.as_deref().and_then(|root| root.to_str());
        let mut body = body;
        for (ix, root) in roots.into_iter().enumerate() {
            let managing = chosen == Some(root.as_str());
            let target = PathBuf::from(&root);
            let button = Button::new(("managed-choose-button", ix))
                .label(MANAGE)
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.manage(target.clone(), window, cx)
                }));
            body = body.child(
                h_flex()
                    .gap_2()
                    .items_center()
                    // The path shrinks and loses its start, so the Manage
                    // button beside it stays on screen (F-10, R-12).
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis_start()
                            .child(text(("managed-row", ix), root)),
                    )
                    .children(managing.then(|| {
                        div()
                            .flex_none()
                            .child(text(("managed-managing", ix), MANAGING))
                    }))
                    .child(wrapped(
                        ("managed-choose", ix),
                        MANAGE,
                        &self.managed.rows[ix],
                        &self.scroll,
                        button,
                    )),
            );
        }
        body
    }

    /// The identity the library reads for the chosen root.
    fn current_identity(&self, cx: &Context<Self>) -> gpui_kit::Div {
        let muted = cx.theme().muted_foreground;
        let body = v_flex().gap_0p5();
        match &self.managed.identity {
            Read::None | Read::Loading => body.child(text("identity-state", READING_IDENTITY)),
            Read::Busy => body.child(text("identity-state", LABEL_BUSY)),
            Read::Failed(code) => body.child(text("identity-failure", code.message())).child(
                div()
                    .text_xs()
                    .text_color(muted)
                    .child(text("identity-failure-code", code.as_str())),
            ),
            Read::Ready(identity) => {
                let body = body.child(text("identity-current-name", name_line(identity)));
                let body = body
                    .child(text("identity-current-email", email_line(identity)))
                    .child(text(
                        "identity-current-source",
                        format!("From: {}", identity.source.as_str()),
                    ));
                body.child(text(
                    "identity-current-initials",
                    match &identity.initials {
                        Some(initials) => format!(
                            "{INITIALS}: {initials} ({})",
                            identity.initials_source.as_str()
                        ),
                        None => NO_INITIALS.to_owned(),
                    },
                ))
            }
        }
    }

    /// The initials choice: Unchanged, Clear or Set, the chosen one said in
    /// text.
    fn initials_choice(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let mut choice = h_flex().gap_2().flex_wrap();
        for initials in Initials::ALL {
            let chosen = self.managed.initials == initials;
            choice = choice
                .child(self.button(
                    initials.id(),
                    initials.label(),
                    chosen,
                    false,
                    move |this, _, cx| this.choose_initials(initials, cx),
                    cx,
                ))
                .children(chosen.then(|| text(initials.chosen_id(), CHOSEN)));
        }
        v_flex().gap_1().child(choice).child(text(
            "identity-initials-chosen",
            chosen(self.managed.initials.label()),
        ))
    }

    /// The section: the registrations, then the chosen one's identity form
    /// and Remove.
    pub(super) fn managed_section(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let muted = cx.theme().muted_foreground;
        let rows = self.registration_rows(cx);
        let section = v_flex()
            .gap_2()
            .child(Self::heading("managed-heading", MANAGED_HEADING))
            .child(rows);
        let Some(root) = self.managed.root.clone() else {
            return section;
        };
        let root = crate::desktop::model::stamp::repo_key(&root);
        let choice = self.initials_choice(cx);
        let initials = (self.managed.initials == Initials::Set)
            .then(|| self.field(INITIALS_INPUT, INITIALS_FIELD, cx));
        let remove = wrapped(
            REMOVE_SUBMIT,
            REMOVE,
            &self.focus[REMOVE_SUBMIT],
            &self.scroll,
            Button::new((REMOVE_SUBMIT, 0usize))
                .danger()
                .label(REMOVE)
                .on_click(
                    cx.listener(|this, _: &ClickEvent, window, cx| this.submit_remove(window, cx)),
                ),
        );
        section.child(
            v_flex()
                .gap_2()
                .child(text("managed-root", root))
                .child(Self::heading("identity-heading", IDENTITY_HEADING))
                .child(self.current_identity(cx))
                .child(self.field(NAME_FIELD, super::NAME, cx))
                .child(self.field(EMAIL_FIELD, super::EMAIL, cx))
                .child(choice)
                .children(initials)
                .child(self.button(
                    SUBMIT,
                    SET_IDENTITY,
                    true,
                    false,
                    |this, window, cx| this.submit_identity(window, cx),
                    cx,
                ))
                .child(div().text_xs().text_color(muted).child(REMOVE_NOTE))
                .child(remove),
        )
    }
}

/// The line that says which initials choice is chosen.
pub(crate) fn chosen(label: &str) -> String {
    format!("{CHOSEN}: {label}")
}

impl Managed {
    /// Whether the chosen root is among the listed registrations.
    fn listed_root(&self) -> bool {
        let (Read::Ready(roots), Some(root)) = (&self.registrations, &self.root) else {
            return false;
        };
        roots
            .iter()
            .any(|listed| std::path::Path::new(listed) == root)
    }
}
