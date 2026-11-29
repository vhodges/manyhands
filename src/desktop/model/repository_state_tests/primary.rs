//! Part A: every sentence that names the primary branch names the one the
//! repository's configuration gives (R-1), and the repository action says
//! Update in a pull-request repository and Share in a direct one (R-2).

use super::*;

/// What a repository's menu says of the action on its primary branch, and
/// what its row says of that branch among the items not shared yet.
struct Primary {
    name: &'static str,
    set: Set,
    /// The menu's item for `repo sync`.
    item: &'static str,
    /// What the row's sentence says of main, when the case has a schedule.
    row: Option<[&'static str; 2]>,
}

fn configured(s: &mut Scene, primary: Option<&str>, integration: &str, remote: Option<&str>) {
    let configuration = &mut s.entry.summary.configuration;
    configuration.primary_branch = primary.map(str::to_owned);
    configuration.integration = Some(integration.to_owned());
    configuration.publication_remote = remote.map(str::to_owned);
    s.checked(vec![main_ahead()], Vec::new());
}

#[test]
fn primary_words_name_the_configured_primary() {
    let cases = [
        Primary {
            name: "development, direct",
            set: |s| configured(s, Some("development"), "direct", Some("origin")),
            item: "Share development",
            row: Some([
                "Not shared yet: development.",
                "Share development shares development.",
            ]),
        },
        Primary {
            name: "development, pull request",
            set: |s| configured(s, Some("development"), "pull_request", Some("origin")),
            item: "Update development",
            row: Some([
                "Not shared yet: development.",
                "Update development brings in development from origin.",
            ]),
        },
        Primary {
            name: "main, direct",
            set: |s| configured(s, Some("main"), "direct", Some("origin")),
            item: "Share main",
            row: Some(["Not shared yet: main.", "Share main shares main."]),
        },
        Primary {
            name: "main, pull request",
            set: |s| configured(s, Some("main"), "pull_request", Some("origin")),
            item: "Update main",
            row: Some([
                "Not shared yet: main.",
                "Update main brings in main from origin.",
            ]),
        },
        Primary {
            name: "main, direct, no remote opens Settings",
            set: |s| s.unscheduled(None),
            item: "Share main\u{2026}",
            row: None,
        },
        Primary {
            name: "main, pull request, no remote opens Settings",
            set: |s| {
                s.unscheduled(None);
                s.entry.summary.configuration.integration = Some("pull_request".to_owned());
            },
            item: "Update main\u{2026}",
            row: None,
        },
        Primary {
            name: "none: a first-time setup's target names it, with no mode to read",
            set: |s| {
                s.invalid(ConfigurationState::Missing, Vec::new());
                let configuration = &mut s.entry.summary.configuration;
                configuration.primary_branch = None;
                configuration.publication_remote = None;
                configuration.integration = None;
                let mut setup = setup("enable", "published");
                setup.as_mut().unwrap().pull_request.target = "trunk".to_owned();
                s.entry.summary.setup = setup;
                s.unscheduled(None);
            },
            item: "Share trunk\u{2026}",
            row: None,
        },
        Primary {
            name: "none at all",
            set: |s| configured(s, None, "direct", Some("origin")),
            item: "Share the primary branch",
            row: Some([
                "Not shared yet: the primary branch.",
                "Share the primary branch shares the primary branch.",
            ]),
        },
        Primary {
            name: "none at all, in a configuration with no mode",
            set: |s| {
                configured(s, None, "direct", Some("origin"));
                s.entry.summary.configuration.integration = None;
            },
            item: "Share the primary branch",
            row: Some([
                "Not shared yet: the primary branch.",
                "Share the primary branch shares the primary branch.",
            ]),
        },
    ];
    for case in cases {
        let mut scene = Scene::new();
        (case.set)(&mut scene);
        let titles = |_: &manyhands::canonical::ItemId| None;
        let facts = scene.facts(&titles);
        let state = repository_state(&facts);
        let item = menu_items(&facts, &state)
            .into_iter()
            .find(|item| item.choice == MenuChoice::ShareMain)
            .expect("the menu always has the action");
        assert_eq!(item.label, case.item, "{}: the menu's item", case.name);
        if let Some(row) = case.row {
            assert_eq!(state.sentence, row, "{}: the row's sentence", case.name);
        }
    }
}
