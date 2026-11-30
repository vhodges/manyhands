//! `LinkActions::of`: an address gives Open pull request page and Copy link;
//! none gives the sentence and Copy branch name (R-7).

use manyhands::repository::PullRequestDto;

use super::*;

/// One table over the link's address: the actions, their words and the text
/// each acts on.
#[test]
fn link_actions_follow_the_url() {
    let link = |url: Option<&str>| PullRequestDto {
        source: "manyhands/setup/01JD".to_owned(),
        target: "trunk".to_owned(),
        forge: Some("github".to_owned()),
        url: url.map(str::to_owned),
    };
    let address = "https://example.invalid/team/repo/compare/trunk...manyhands/setup/01JD";
    struct Case {
        name: &'static str,
        link: PullRequestDto,
        sentence: Option<&'static str>,
        actions: Vec<(&'static str, LinkAction)>,
    }
    let cases = [
        Case {
            name: "an address",
            link: link(Some(address)),
            sentence: None,
            actions: vec![
                (
                    "Open pull request page",
                    LinkAction::OpenPage(address.to_owned()),
                ),
                ("Copy link", LinkAction::CopyLink(address.to_owned())),
            ],
        },
        Case {
            name: "no address",
            link: link(None),
            sentence: Some("Open a pull request from manyhands/setup/01JD into trunk"),
            actions: vec![(
                "Copy branch name",
                LinkAction::CopyBranchName("manyhands/setup/01JD".to_owned()),
            )],
        },
    ];
    for case in cases {
        let offered = LinkActions::of(&case.link);
        assert_eq!(
            offered.sentence.as_deref(),
            case.sentence,
            "{}: sentence",
            case.name
        );
        let labelled: Vec<(&str, LinkAction)> = offered
            .actions
            .iter()
            .map(|action| (action.label(), action.clone()))
            .collect();
        assert_eq!(labelled, case.actions, "{}: actions", case.name);
    }
}
