//! Wave 06 Cycle 06, Part C items 2 and 4: a repository with a pending setup
//! offers its pull request's link and Cancel setup…. A published first-time
//! setup keeps its row and loses Share and Update; an unpublished one says
//! how to go on; a setting change keeps the row's state and adds a sentence.
//! The link is `Inspected`'s, read from the schedule, and only while its setup
//! is the list's own (R-44).

use manyhands::repository::PullRequestDto;

use super::{menus::entry, *};
use crate::desktop::{model::link_actions, services::setup_poll::Inspected};

const ADDRESS: &str = "https://example.invalid/team/repo/compare/main...manyhands/setup";

/// The branch `setup()` gives every setup.
fn source() -> String {
    format!("manyhands/setup/{}", ulid(1))
}

/// What the scheduler's read of the repository showed: the setup `id` and its
/// link, with or without an address.
fn read(id: &str, url: Option<&str>) -> Inspected {
    Inspected {
        setup: Some((
            id.to_owned(),
            PullRequestDto {
                source: source(),
                target: "main".to_owned(),
                forge: Some("github".to_owned()),
                url: url.map(str::to_owned),
            },
        )),
        checkout: None,
    }
}

/// A first-time setup in `state`: the repository has no configuration yet.
fn first_time(s: &mut Scene, state: &str) {
    s.invalid(ConfigurationState::Missing, Vec::new());
    s.entry.summary.setup = setup("enable", state);
}

/// A setting change in `state`, on a repository that has its configuration
/// and was checked, in `integration`'s mode.
fn change(s: &mut Scene, state: &str, integration: &str) {
    s.entry.summary.configuration.integration = Some(integration.to_owned());
    s.entry.summary.setup = setup("change", state);
    s.checked(Vec::new(), Vec::new());
}

fn kept(s: &mut Scene, read: Inspected) {
    s.schedule().inspected = Some(read);
}

struct Case {
    name: &'static str,
    set: Set,
    kind: StateKind,
    label: Option<&'static str>,
    /// `sentence_line` of the state.
    sentence: String,
    /// The menu, in order, as `shown` gives it.
    menu: menus::Shown,
}

fn tail() -> menus::Shown {
    vec![
        entry(MenuChoice::OpenFolder, OPEN_FOLDER, true),
        entry(MenuChoice::Settings, SETTINGS, true),
        entry(MenuChoice::Remove, REMOVE_FROM_MANYHANDS, true),
    ]
}

fn menu(parts: Vec<(MenuChoice, &str, bool)>) -> menus::Shown {
    parts
        .into_iter()
        .map(|(choice, label, enabled)| entry(choice, label, enabled))
        .chain(tail())
        .collect()
}

fn waiting_line() -> String {
    SETUP_WAITING_SENTENCE.to_owned()
}

/// What a checked repository says, then what the change adds.
fn checked_line(change: &str) -> String {
    format!("Checked 7 minutes ago \u{b7} up to date. {change}")
}

fn change_waiting() -> String {
    "A setting change is waiting for its pull request to merge into main.".to_owned()
}

fn cases() -> Vec<Case> {
    use MenuChoice::*;
    let share = |pull_request| repo_sync_words(PrimaryName::named("main"), pull_request);
    let open_by_hand = link_actions::open_by_hand(&source(), "main");
    vec![
        Case {
            name: "a published first-time setup, with an address: the link, Cancel setup… and Check now, no Share",
            set: |s| {
                first_time(s, "published");
                kept(s, read(&ulid(1), Some(ADDRESS)));
            },
            kind: StateKind::SetupPending,
            label: Some(SETUP_WAITING),
            sentence: waiting_line(),
            menu: menu(vec![
                (Sentence, SETUP_WAITING_SENTENCE, false),
                (CheckNow, CHECK_NOW, true),
                (OpenPullRequest, link_actions::OPEN_PULL_REQUEST_PAGE, true),
                (CopyLink, link_actions::COPY_LINK, true),
                (CancelSetup, CANCEL_SETUP, true),
            ]),
        },
        Case {
            name: "a published first-time setup, with no address: the sentence and Copy branch name",
            set: |s| {
                first_time(s, "published");
                kept(s, read(&ulid(1), None));
            },
            kind: StateKind::SetupPending,
            label: Some(SETUP_WAITING),
            sentence: waiting_line(),
            menu: menu(vec![
                (Sentence, SETUP_WAITING_SENTENCE, false),
                (CheckNow, CHECK_NOW, true),
                (Sentence, &open_by_hand, false),
                (CopyBranchName, link_actions::COPY_BRANCH_NAME, true),
                (CancelSetup, CANCEL_SETUP, true),
            ]),
        },
        Case {
            name: "an unpublished first-time setup: how to go on, Cancel setup… only, Check now disabled",
            set: |s| {
                first_time(s, "recorded");
                s.unscheduled(None);
            },
            kind: StateKind::SetupPending,
            label: Some(SETUP_NOT_PUBLISHED),
            sentence: "Cancel it and add the repository again to share it.".to_owned(),
            menu: menu(vec![
                (
                    Sentence,
                    "Cancel it and add the repository again to share it.",
                    false,
                ),
                (CheckNow, CHECK_NOW, false),
                (CancelSetup, CANCEL_SETUP, true),
            ]),
        },
        Case {
            name: "an unpublished first-time setup offers no link, whatever was read",
            set: |s| {
                first_time(s, "recorded");
                kept(s, read(&ulid(1), Some(ADDRESS)));
            },
            kind: StateKind::SetupPending,
            label: Some(SETUP_NOT_PUBLISHED),
            sentence: "Cancel it and add the repository again to share it.".to_owned(),
            menu: menu(vec![
                (
                    Sentence,
                    "Cancel it and add the repository again to share it.",
                    false,
                ),
                (CheckNow, CHECK_NOW, true),
                (CancelSetup, CANCEL_SETUP, true),
            ]),
        },
        Case {
            name: "a published change, direct: the state kept, the sentence added, the link and Cancel setup…",
            set: |s| {
                change(s, "published", "direct");
                kept(s, read(&ulid(1), Some(ADDRESS)));
            },
            kind: StateKind::UpToDate,
            label: Some(UP_TO_DATE),
            sentence: checked_line(&change_waiting()),
            menu: menu(vec![
                (Sentence, &checked_line(&change_waiting()), false),
                (CheckNow, CHECK_NOW, true),
                (OpenPullRequest, link_actions::OPEN_PULL_REQUEST_PAGE, true),
                (CopyLink, link_actions::COPY_LINK, true),
                (CancelSetup, CANCEL_SETUP, true),
                (ShareMain, &share(false), true),
            ]),
        },
        Case {
            name: "a published change, pull request: Update, the link and Cancel setup…",
            set: |s| {
                change(s, "published", "pull_request");
                kept(s, read(&ulid(1), Some(ADDRESS)));
            },
            kind: StateKind::UpToDate,
            label: Some(UP_TO_DATE),
            sentence: checked_line(&change_waiting()),
            menu: menu(vec![
                (Sentence, &checked_line(&change_waiting()), false),
                (CheckNow, CHECK_NOW, true),
                (OpenPullRequest, link_actions::OPEN_PULL_REQUEST_PAGE, true),
                (CopyLink, link_actions::COPY_LINK, true),
                (CancelSetup, CANCEL_SETUP, true),
                (ShareMain, &share(true), true),
            ]),
        },
        Case {
            name: "an unpublished change, direct: the sentence and Cancel setup…, no link",
            set: |s| {
                change(s, "recorded", "direct");
                kept(s, read(&ulid(1), Some(ADDRESS)));
            },
            kind: StateKind::UpToDate,
            label: Some(UP_TO_DATE),
            sentence: checked_line("A setting change isn't shared yet."),
            menu: menu(vec![
                (
                    Sentence,
                    &checked_line("A setting change isn't shared yet."),
                    false,
                ),
                (CheckNow, CHECK_NOW, true),
                (CancelSetup, CANCEL_SETUP, true),
                (ShareMain, &share(false), true),
            ]),
        },
        Case {
            name: "an unpublished change, pull request: the sentence and Cancel setup…, no link",
            set: |s| change(s, "recorded", "pull_request"),
            kind: StateKind::UpToDate,
            label: Some(UP_TO_DATE),
            sentence: checked_line("A setting change isn't shared yet."),
            menu: menu(vec![
                (
                    Sentence,
                    &checked_line("A setting change isn't shared yet."),
                    false,
                ),
                (CheckNow, CHECK_NOW, true),
                (CancelSetup, CANCEL_SETUP, true),
                (ShareMain, &share(true), true),
            ]),
        },
        Case {
            name: "a link whose setup is not the list's is not offered",
            set: |s| {
                first_time(s, "published");
                kept(s, read(&ulid(9), Some(ADDRESS)));
            },
            kind: StateKind::SetupPending,
            label: Some(SETUP_WAITING),
            sentence: waiting_line(),
            menu: menu(vec![
                (Sentence, SETUP_WAITING_SENTENCE, false),
                (CheckNow, CHECK_NOW, true),
                (CancelSetup, CANCEL_SETUP, true),
            ]),
        },
        Case {
            name: "a setup nothing has read yet offers no link",
            set: |s| first_time(s, "published"),
            kind: StateKind::SetupPending,
            label: Some(SETUP_WAITING),
            sentence: waiting_line(),
            menu: menu(vec![
                (Sentence, SETUP_WAITING_SENTENCE, false),
                (CheckNow, CHECK_NOW, true),
                (CancelSetup, CANCEL_SETUP, true),
            ]),
        },
    ]
}

/// Part C items 2 and 4, one table: the row's state and sentence and the
/// menu, for a published and an unpublished first-time setup and for a
/// published and an unpublished change in each mode, each reading
/// `Inspected` from the schedule.
#[test]
fn a_pending_setup_offers_its_link_and_cancel() {
    for case in cases() {
        let mut scene = Scene::new();
        (case.set)(&mut scene);
        let titles = |_: &manyhands::canonical::ItemId| None;
        let facts = scene.facts(&titles);
        let state = repository_state(&facts);
        assert_eq!(state.kind, case.kind, "{}: kind", case.name);
        assert_eq!(state.label.as_deref(), case.label, "{}: label", case.name);
        assert_eq!(
            sentence_line(&state),
            case.sentence,
            "{}: sentence",
            case.name
        );
        assert_eq!(
            menus::shown(menu_items(&facts, &state)),
            case.menu,
            "{}: menu",
            case.name
        );
    }
}
