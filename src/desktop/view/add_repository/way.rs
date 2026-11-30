//! How changes reach the main branch (Wave 06 Cycle 06 design Part B; R-4
//! to R-6, R-31, R-41): "By pull request" or "Directly", chosen in the
//! existing-folder mode for a folder that has no configuration yet, once a
//! remote is chosen to share through.
//!
//! **The preset** is the library's own (`forge::default_integration`, on
//! the redacted location the check lists): a remote the library recognises
//! (GitHub, Bitbucket Cloud, GitLab) presets By pull request, any other
//! Directly (R-4). A remote it does not recognise also asks for the
//! forge's Kind and an optional Web address; the preset is worked out again
//! once a Kind is chosen, unless the person has chosen the mode, which is
//! then kept (item 2). Keep on this computer shows no choice and is direct.
//!
//! **What an add sends.** A pull-request add sends one `RepoEnable` with
//! the remote, the mode and the forge, which only By pull request sends and
//! only with a Kind (R-5); the workspace then sends no remote select after
//! it (R-6). Every other add sends today's `RepoEnable`, the three fields
//! `None`, and today's remote select after it. A folder that has a
//! configuration shows its mode as text and sends today's requests: the
//! library refuses a mode, remote or forge that differs from it (R-31).
//!
//! **A refusal** the remote answers (R-41) leaves the sheet open with a
//! notice that says why; the workspace tells it (`set_notice`).

use gpui_kit::{
    AnyElement, App, AppContext, Context, Entity, IntoElement, ParentElement, SharedString, Styled,
    Subscription, Window,
    component::{
        ActiveTheme,
        select::{Select, SelectEvent, SelectItem, SelectState},
    },
    div,
};
use manyhands::{
    canonical::{ForgeKind, ForgeSetting, Integration},
    forge,
    repository::{ConfigurationState, RepositoryInspectionDto},
};

use super::{
    AddRepositorySheet, BITBUCKET_CLOUD, BITBUCKET_DATA_CENTER, BY_PULL_REQUEST, DIRECTLY,
    FORGE_KIND, FORGE_WEB, GITHUB, GITLAB, NO_FORGE,
    checks::{Inspection, allowed_branch},
    how_changes_reach, reach_by_pull_request, reach_directly,
    render::text,
};
use crate::desktop::{
    model::operations::primary_name,
    view::settings::{field_column, wrapped},
};

/// The mode's wrapper, which tracks its focus.
pub(super) const WAY_ID: &str = "add-way";
/// Kind's wrapper.
pub(super) const KIND_ID: &str = "add-forge-kind";
/// Web address's input, and its wrapper.
pub(super) const WEB_ID: &str = "add-forge-web";
/// The line a folder with a configuration shows its mode as.
pub(super) const CONFIGURED_ID: &str = "add-way-configured";
/// The notice a refused add leaves in the sheet.
pub(super) const NOTICE_ID: &str = "add-notice";

/// How changes reach the main branch.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Way {
    PullRequest,
    Direct,
}

/// One item of a select over a plain value.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Choice<T> {
    value: T,
    title: &'static str,
}

impl<T: Clone + PartialEq + 'static> SelectItem for Choice<T> {
    type Value = T;

    fn title(&self) -> SharedString {
        self.title.into()
    }

    fn value(&self) -> &T {
        &self.value
    }
}

/// The mode select's items, and Kind's: its four forges, then none.
pub(crate) type Ways = Vec<Choice<Way>>;
pub(crate) type Kinds = Vec<Choice<Option<ForgeKind>>>;

fn ways() -> Ways {
    vec![
        Choice {
            value: Way::PullRequest,
            title: BY_PULL_REQUEST,
        },
        Choice {
            value: Way::Direct,
            title: DIRECTLY,
        },
    ]
}

fn kinds() -> Kinds {
    let kind = |value, title| Choice { value, title };
    vec![
        kind(Some(ForgeKind::BitbucketCloud), BITBUCKET_CLOUD),
        kind(Some(ForgeKind::BitbucketDataCenter), BITBUCKET_DATA_CENTER),
        kind(Some(ForgeKind::Github), GITHUB),
        kind(Some(ForgeKind::Gitlab), GITLAB),
        kind(None, NO_FORGE),
    ]
}

/// The mode select, and the sheet following its `Confirm`.
pub(super) fn way_select(
    window: &mut Window,
    cx: &mut Context<AddRepositorySheet>,
) -> (Entity<SelectState<Ways>>, Subscription) {
    let select = cx.new(|cx| SelectState::new(ways(), None, window, cx));
    let subscription = cx.subscribe_in(
        &select,
        window,
        |this, _, event: &SelectEvent<Ways>, _, cx| this.way_confirmed(event, cx),
    );
    (select, subscription)
}

/// Kind's select, and the sheet following its `Confirm`.
pub(super) fn kind_select(
    window: &mut Window,
    cx: &mut Context<AddRepositorySheet>,
) -> (Entity<SelectState<Kinds>>, Subscription) {
    let select = cx.new(|cx| SelectState::new(kinds(), None, window, cx));
    let subscription = cx.subscribe_in(
        &select,
        window,
        |this, _, event: &SelectEvent<Kinds>, _, cx| this.kind_confirmed(event, cx),
    );
    (select, subscription)
}

/// The folder is set up already, and uses pull requests.
pub(super) fn pull_request_configured(check: &RepositoryInspectionDto) -> bool {
    check.configuration.state == ConfigurationState::Valid
        && check.configuration.integration.as_deref() == Some(Integration::PullRequest.as_str())
}

impl AddRepositorySheet {
    fn check(&self) -> Option<&RepositoryInspectionDto> {
        match &self.inspection {
            Inspection::Checked { inspection, .. } => Some(inspection),
            _ => None,
        }
    }

    /// The location of the remote chosen to share through, as the check
    /// lists it.
    fn chosen_location(&self) -> Option<&str> {
        let name = self.share_choice.as_deref()?;
        self.shares
            .iter()
            .find(|share| share.remote.as_deref() == Some(name))?
            .location
            .as_deref()
    }

    /// The person chooses how changes reach the main branch: a folder with
    /// no configuration, and a remote chosen to share through (item 1).
    fn choosing_way(&self) -> bool {
        self.check().is_some_and(|check| {
            !check.registered && check.configuration.state != ConfigurationState::Valid
        }) && self.chosen_location().is_some()
    }

    /// The library does not recognise the chosen remote, so Kind and Web
    /// address are asked (item 2).
    fn asks_forge(&self) -> bool {
        self.choosing_way()
            && self
                .chosen_location()
                .is_some_and(|location| forge::recognise(Some(location), None).is_none())
    }

    /// The forge a pull-request add sends: a Kind, with the Web address when
    /// typed. A Web address with no Kind sends none (R-5).
    fn forge_setting(&self, cx: &App) -> Option<ForgeSetting> {
        if !self.asks_forge() {
            return None;
        }
        let kind = self.kind_choice?;
        let web_url = Some(self.text(WEB_ID, cx)).filter(|web| !web.is_empty());
        Some(ForgeSetting {
            kind: Some(kind),
            web_url,
            pull_request_url: None,
        })
    }

    /// The mode the library presets for the chosen remote (R-4), with the
    /// Kind when one is chosen.
    fn preset(&self, cx: &App) -> Way {
        let setting = self.forge_setting(cx);
        match forge::default_integration(self.chosen_location(), setting.as_ref()) {
            Integration::PullRequest => Way::PullRequest,
            Integration::Direct => Way::Direct,
        }
    }

    /// The mode the add would use: the person's choice, once touched, else
    /// the preset.
    fn way(&self, cx: &App) -> Way {
        self.way_choice.unwrap_or_else(|| self.preset(cx))
    }

    /// The add is a pull-request add: no configuration, a remote, and By
    /// pull request.
    pub(super) fn pull_request(&self, cx: &App) -> bool {
        self.choosing_way() && self.way(cx) == Way::PullRequest
    }

    /// What an add sends of its remote, mode and forge: a pull-request add
    /// its three, every other add none, as today's does (R-6, R-31).
    pub(super) fn enable_fields(
        &self,
        cx: &App,
    ) -> (Option<String>, Option<Integration>, Option<ForgeSetting>) {
        if !self.pull_request(cx) {
            return (None, None, None);
        }
        (
            self.share_choice.clone(),
            Some(Integration::PullRequest),
            self.forge_setting(cx),
        )
    }

    /// The main branch as the sheet words it.
    fn primary(&self) -> &str {
        let check = self.check();
        let configured = check
            .filter(|check| check.configuration.state == ConfigurationState::Valid)
            .and_then(|check| check.configuration.primary_branch.as_deref());
        primary_name(configured.or_else(|| check.and_then(allowed_branch)))
    }

    /// Keeps what the person chose, once touched (item 2).
    pub(super) fn way_confirmed(&mut self, event: &SelectEvent<Ways>, cx: &mut Context<Self>) {
        let SelectEvent::Confirm(named) = event;
        if let Some(way) = named {
            self.way_choice = Some(*way);
        }
        cx.notify();
    }

    /// Kind chosen, or none; the preset is worked out again.
    pub(super) fn kind_confirmed(&mut self, event: &SelectEvent<Kinds>, cx: &mut Context<Self>) {
        let SelectEvent::Confirm(named) = event;
        self.kind_choice = named.flatten();
        cx.notify();
    }

    /// A new check, or a new remote: the mode is the preset's again, and a
    /// new check forgets the forge (item 2).
    pub(super) fn forget_way(
        &mut self,
        forge_too: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.way_choice = None;
        self.way_shown = None;
        if forge_too {
            self.kind_choice = None;
            self.kind.update(cx, |select, cx| {
                select.set_selected_value(&None, window, cx)
            });
            self.inputs[WEB_ID].update(cx, |input, cx| input.set_value("", window, cx));
        }
    }

    /// The mode select shows the mode the add would use, once the check or
    /// a choice changed it.
    pub(super) fn sync_way(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let wanted = self.choosing_way().then(|| self.way(cx));
        if wanted == self.way_shown {
            return;
        }
        self.way_shown = wanted;
        if let Some(way) = wanted {
            self.way
                .update(cx, |select, cx| select.set_selected_value(&way, window, cx));
        }
    }

    /// The notice a refused add leaves, or no notice (R-41).
    pub(crate) fn set_notice(&mut self, notice: Option<String>, cx: &mut Context<Self>) {
        if self.notice != notice {
            self.notice = notice;
            cx.notify();
        }
    }

    /// The notice, as the sheet draws it.
    pub(super) fn notice(&self) -> Option<impl IntoElement + use<>> {
        self.notice.clone().map(|notice| text(NOTICE_ID, notice))
    }

    /// Kind and Web address when the remote is not recognised, then the
    /// mode: its choice, or, for a folder with a configuration, its mode as
    /// text (items 1 to 3).
    pub(super) fn way_fields(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let check = self.check()?;
        if check.registered {
            return None;
        }
        if check.configuration.state == ConfigurationState::Valid {
            let primary = self.primary();
            let line = if pull_request_configured(check) {
                reach_by_pull_request(primary)
            } else {
                reach_directly(primary)
            };
            return Some(text(CONFIGURED_ID, line).into_any_element());
        }
        if !self.choosing_way() {
            return None;
        }
        let label = how_changes_reach(self.primary());
        let labelled = |label: SharedString| {
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(label)
        };
        let mode = field_column()
            .gap_0p5()
            .child(labelled(label.clone().into()))
            .child(
                wrapped(
                    WAY_ID,
                    label.clone(),
                    &self.focus[WAY_ID],
                    &self.scroll,
                    Select::new(&self.way)
                        .id("add-way-select")
                        .accessibility_label(label)
                        .placeholder(""),
                )
                .w_full(),
            );
        let forge = self.asks_forge().then(|| {
            let kind = field_column()
                .gap_0p5()
                .child(labelled(FORGE_KIND.into()))
                .child(
                    wrapped(
                        KIND_ID,
                        FORGE_KIND,
                        &self.focus[KIND_ID],
                        &self.scroll,
                        Select::new(&self.kind)
                            .id("add-forge-kind-select")
                            .accessibility_label(FORGE_KIND)
                            .placeholder(""),
                    )
                    .w_full(),
                );
            gpui_kit::component::v_flex()
                .gap_3()
                .child(kind)
                .child(self.field(WEB_ID, FORGE_WEB, cx))
        });
        Some(
            gpui_kit::component::v_flex()
                .gap_3()
                .children(forge)
                .child(mode)
                .into_any_element(),
        )
    }

    /// The mode the select has chosen (the mode the add would use), when
    /// the choice is drawn.
    #[cfg(all(test, feature = "desktop-test-support"))]
    pub(crate) fn chosen_way(&self, cx: &App) -> Option<Way> {
        self.way.read(cx).selected_value().copied()
    }

    /// Kind's select, for a test's `Confirm`.
    #[cfg(all(test, feature = "desktop-test-support"))]
    pub(crate) fn kind_select(&self) -> Entity<SelectState<Kinds>> {
        self.kind.clone()
    }

    /// The mode select, for a test's `Confirm`.
    #[cfg(all(test, feature = "desktop-test-support"))]
    pub(crate) fn way_select(&self) -> Entity<SelectState<Ways>> {
        self.way.clone()
    }

    /// The remote, mode and forge an add confirmed now would send.
    #[cfg(all(test, feature = "desktop-test-support"))]
    pub(crate) fn enable_to_send(
        &self,
        cx: &App,
    ) -> (Option<String>, Option<Integration>, Option<ForgeSetting>) {
        self.enable_fields(cx)
    }

    /// The notice the sheet shows, if any.
    #[cfg(all(test, feature = "desktop-test-support"))]
    pub(crate) fn shown_notice(&self) -> Option<&str> {
        self.notice.as_deref()
    }
}
