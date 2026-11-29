//! The link actions (Wave 06 Cycle 06, Part C item 4, R-7): what a pull
//! request's link offers wherever this Cycle shows one. With an address, Open
//! pull request page and Copy link. Without one (the forge's address cannot
//! be built), a sentence that names the two branches and Copy branch name, so
//! the person can open the pull request by hand.
//!
//! Pure: it names what to offer and the text each action opens or copies.
//! The view does the opening and the copying.

use manyhands::repository::PullRequestDto;

pub(crate) const OPEN_PULL_REQUEST_PAGE: &str = "Open pull request page";
pub(crate) const COPY_LINK: &str = "Copy link";
pub(crate) const COPY_BRANCH_NAME: &str = "Copy branch name";

/// One action of a link, with the text it acts on.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum LinkAction {
    /// Opens the address in the browser.
    OpenPage(String),
    /// Copies the address.
    CopyLink(String),
    /// Copies the pull request's source branch.
    CopyBranchName(String),
}

impl LinkAction {
    /// The words of the action.
    pub(crate) fn label(&self) -> &'static str {
        match self {
            Self::OpenPage(_) => OPEN_PULL_REQUEST_PAGE,
            Self::CopyLink(_) => COPY_LINK,
            Self::CopyBranchName(_) => COPY_BRANCH_NAME,
        }
    }
}

/// What a link offers.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct LinkActions {
    /// The sentence that stands for the address when there is none; in a menu
    /// it is a disabled item above the actions.
    pub sentence: Option<String>,
    pub actions: Vec<LinkAction>,
}

/// "Open a pull request from <source> into <target>".
pub(crate) fn open_by_hand(source: &str, target: &str) -> String {
    format!("Open a pull request from {source} into {target}")
}

impl LinkActions {
    /// The actions of `link`.
    pub(crate) fn of(link: &PullRequestDto) -> Self {
        match &link.url {
            Some(url) => Self {
                sentence: None,
                actions: vec![
                    LinkAction::OpenPage(url.clone()),
                    LinkAction::CopyLink(url.clone()),
                ],
            },
            None => Self {
                sentence: Some(open_by_hand(&link.source, &link.target)),
                actions: vec![LinkAction::CopyBranchName(link.source.clone())],
            },
        }
    }
}

#[cfg(all(test, feature = "desktop-test-support"))]
#[path = "link_actions_tests.rs"]
mod tests;
