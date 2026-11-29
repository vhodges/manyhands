//! P1 for S4: each repository state, with its cause and, for Locked, its
//! action, makes its row or none (R-14, R-15, R-40).

use super::{
    super::support::ROOT,
    world::{self, OTHER, World, assert_rows, counted, key_id, quiet, repository, state, want},
};
use crate::desktop::model::{
    activity::rows::{ActivityAction as Act, Kind, RowKey},
    polling::{Reason, attention::Action},
    repository_state::{AttentionCause as Cause, RowAction, StateKind as K},
};

/// One S4 case: a state, and the row it makes, if any.
struct Repo {
    name: &'static str,
    state: crate::desktop::model::repository_state::RepoState,
    row: Option<world::Want>,
}

fn repo_cases() -> Vec<Repo> {
    let key = RowKey::Repository(ROOT.to_owned());
    let detail = ["Main branch: trunk", "Shared copy: origin"];
    let button = |row: world::Want, action: RowAction, label: &str| {
        row.button(Act::Repository(ROOT.to_owned(), action), label, true)
    };
    let attention = |kind: Kind, title: &str, description: &str, action: RowAction, label: &str| {
        button(
            want(key.clone(), kind, title)
                .desc(description)
                .repo("demo")
                .detail(&detail)
                .group(counted(&[ROOT])),
            action,
            label,
        )
    };
    let held = RowAction::Attend(
        Action::ResumeChecking,
        Reason::RecoveryHeld(ROOT.to_owned()),
    );
    let attend = |name, cause: Cause, action: RowAction, label: &str| Repo {
        name,
        state: state(
            K::NeedsAttention,
            Some(action.clone()),
            &["It needs a look"],
            Some(cause),
        ),
        row: Some(attention(
            Kind::Failure,
            "Checking demo needs attention",
            "It needs a look.",
            action,
            label,
        )),
    };
    let none = |name, kind, action, cause| Repo {
        name,
        state: state(kind, action, &["Says something"], cause),
        row: None,
    };
    vec![
        Repo {
            name: "can't open",
            state: state(
                K::CantOpen,
                Some(RowAction::Retry),
                &[
                    "The repository is not on disk.",
                    "Its files are unchanged. Retry, or remove it from Manyhands.",
                ],
                None,
            ),
            row: Some(attention(
                Kind::Failure,
                "Can't open demo",
                "The repository is not on disk. Its files are unchanged. Retry, or remove it from Manyhands.",
                RowAction::Retry,
                "Retry",
            )),
        },
        Repo {
            name: "needs fixing",
            state: state(
                K::NeedsFixing,
                Some(RowAction::Settings),
                &["Its configuration needs fixing:", "Repair the path."],
                None,
            ),
            row: Some(attention(
                Kind::Failure,
                "demo needs fixing",
                "Its configuration needs fixing: Repair the path.",
                RowAction::Settings,
                "Settings…",
            )),
        },
        Repo {
            name: "can't reach",
            state: state(
                K::CantReach,
                Some(RowAction::RetryNow),
                &["Couldn't reach it"],
                None,
            ),
            row: Some(
                attention(
                    Kind::Failure,
                    "Couldn't reach demo's shared copy",
                    "Your work is safe, and Manyhands tries again.",
                    RowAction::RetryNow,
                    "Retry now",
                )
                .unreachable(),
            ),
        },
        Repo {
            name: "locked by a stored outcome",
            state: state(K::Locked, Some(RowAction::CheckNow), &["Locked"], None),
            row: Some(attention(
                Kind::Locked,
                "Checking demo needs your key's passphrase",
                "Check now asks for it.",
                RowAction::CheckNow,
                "Check now",
            )),
        },
        none(
            "locked by a live key",
            K::Locked,
            Some(RowAction::Unlock(key_id())),
            None,
        ),
        attend(
            "held, no reason in the phase",
            Cause::Held,
            held,
            "Resume checking",
        ),
        attend(
            "a failed wait",
            Cause::WaitingFailed,
            RowAction::RetryNow,
            "Retry now",
        ),
        attend(
            "an unreadable registration",
            Cause::Unreadable,
            RowAction::Reread,
            "Retry",
        ),
        attend(
            "a transport answer",
            Cause::Transport,
            RowAction::RetryNow,
            "Retry now",
        ),
        attend(
            "a stored outcome",
            Cause::Stored,
            RowAction::CheckNow,
            "Check now",
        ),
        none(
            "needs attention, a reason in its phase",
            K::NeedsAttention,
            Some(RowAction::Attend(
                Action::ChooseKey,
                Reason::KeyProblem(key_id()),
            )),
            Some(Cause::Phase(Reason::KeyProblem(key_id()))),
        ),
        none(
            "needs attention, a conflict",
            K::NeedsAttention,
            None,
            Some(Cause::Conflict),
        ),
        none(
            "needs attention, problems",
            K::NeedsAttention,
            None,
            Some(Cause::Problems),
        ),
        none("needs attention, no cause", K::NeedsAttention, None, None),
        Repo {
            name: "this computer",
            state: state(
                K::ThisComputer,
                Some(RowAction::SetUpSharing),
                &["No shared copy, so changes stay on this computer."],
                None,
            ),
            row: Some(button(
                want(
                    key.clone(),
                    Kind::Info,
                    "demo has no shared copy, so changes stay on this computer",
                )
                .repo("demo")
                .detail(&detail)
                .group(quiet(&[ROOT])),
                RowAction::SetUpSharing,
                "Set up sharing…",
            )),
        },
        Repo {
            name: "a remote that is not SSH",
            state: state(
                K::NotSsh,
                Some(RowAction::SetUpSharing),
                &["origin isn't an SSH shared copy, so Manyhands can't check or share it."],
                None,
            ),
            row: Some(button(
                want(
                    key.clone(),
                    Kind::Info,
                    "origin isn't an SSH shared copy, so Manyhands can't check or share it",
                )
                .repo("demo")
                .detail(&detail)
                .group(quiet(&[ROOT])),
                RowAction::SetUpSharing,
                "Set up sharing…",
            )),
        },
        none("busy opening", K::BusyOpening, Some(RowAction::Retry), None),
        none("checking", K::Checking, None, None),
        none("to share", K::ToShare(2), None, None),
        none("paused", K::Paused, Some(RowAction::CheckNow), None),
        none("up to date", K::UpToDate, None, None),
        none("unknown", K::Unknown, None, None),
    ]
}

/// S4: each state, with its cause and, for Locked, its action, makes its
/// row or none (R-14, R-15, R-40); the detail is `repository_detail`'s.
pub(super) fn repositories() {
    for case in repo_cases() {
        let mut world = World::new();
        let mut input = repository(ROOT, "demo", case.state);
        input.primary = Some("trunk".to_owned());
        input.remote = Some("origin".to_owned());
        world.repositories = vec![input];
        let wanted: Vec<world::Want> = case.row.into_iter().collect();
        assert_rows(&world.rows(), &wanted, &format!("S4 {}", case.name));
    }

    // Two repositories, in list order, each with its own row.
    let mut world = World::new();
    let failing = |root: &str, name: &str| {
        repository(
            root,
            name,
            state(
                K::CantReach,
                Some(RowAction::RetryNow),
                &["Couldn't reach it"],
                None,
            ),
        )
    };
    world.repositories = vec![failing(OTHER, "other"), failing(ROOT, "demo")];
    let keys: Vec<RowKey> = world.rows().into_iter().map(|row| row.key).collect();
    assert_eq!(
        keys,
        [
            RowKey::Repository(OTHER.to_owned()),
            RowKey::Repository(ROOT.to_owned())
        ]
    );
}

/// One case of the primary's name in Activity: what the repository calls its
/// primary branch and how it is configured, then what its request row says
/// queued and once `repo sync` refused for local commits, and what the
/// Share button of its main reminder says.
struct Named {
    name: &'static str,
    primary: Option<&'static str>,
    pull_request: bool,
    remote: Option<&'static str>,
    complete: bool,
    queued: &'static str,
    refused: &'static str,
    description: &'static str,
    button: &'static str,
}

#[test]
fn activity_names_the_configured_primary() {
    use crate::desktop::model::{
        activity::{SharingFacts, rows::Target},
        polling::{AttemptTarget, Disposition},
    };
    use manyhands::{
        repository::{
            LocalCommitDto, MutationDataDto, PrimaryLocalCommitsDto, PrimaryLocalCommitsType,
        },
        results::{Outcome, ResultCode},
    };

    use super::super::support::{answer, derive_in, facts, finish, queue, root, row_of};
    use crate::desktop::services::requests::Intent;

    let move_them = "Move them to a branch for a pull request, then update again.";
    let cases = [
        Named {
            name: "trunk, direct",
            primary: Some("trunk"),
            pull_request: false,
            remote: Some("origin"),
            complete: true,
            queued: "Waiting to share trunk",
            refused: "Couldn't update trunk: it has commits origin doesn't have",
            description: "\u{201c}Fix typo\u{201d}, \u{201c}wip\u{201d}. ",
            button: "Share trunk",
        },
        Named {
            name: "trunk, pull request",
            primary: Some("trunk"),
            pull_request: true,
            remote: Some("origin"),
            complete: true,
            queued: "Waiting to update trunk",
            refused: "Couldn't update trunk: it has commits origin doesn't have",
            description: "\u{201c}Fix typo\u{201d}, \u{201c}wip\u{201d}. ",
            button: "Update trunk",
        },
        Named {
            name: "development, pull request, more than listed, no remote named",
            primary: Some("development"),
            pull_request: true,
            remote: None,
            complete: false,
            queued: "Waiting to update development",
            refused: "Couldn't update development: it has commits the shared copy doesn't have",
            description: "\u{201c}Fix typo\u{201d}, \u{201c}wip\u{201d} and more. ",
            button: "Update development",
        },
        Named {
            name: "none known, direct",
            primary: None,
            pull_request: false,
            remote: Some("origin"),
            complete: true,
            queued: "Waiting to share the primary branch",
            refused: "Couldn't update the primary branch: it has commits origin doesn't have",
            description: "\u{201c}Fix typo\u{201d}, \u{201c}wip\u{201d}. ",
            button: "Share the primary branch",
        },
    ];
    for case in cases {
        let sharing = SharingFacts {
            pull_request: case.pull_request,
            remote: case.remote.map(str::to_owned),
        };

        // The request row, queued and then refused.
        let mut operations = crate::desktop::model::operations::Operations::default();
        queue(&mut operations, 1, Intent::RepoSync { root: root() });
        let rows = derive_in(&operations, &|_| facts(), true, case.primary, &sharing);
        assert_eq!(row_of(&rows, 1).title, case.queued, "{}: queued", case.name);
        let mut refused = answer(Outcome::Blocked, ResultCode::PrimaryHasLocalCommits);
        refused.data = Some(MutationDataDto::PrimaryLocalCommits(
            PrimaryLocalCommitsDto {
                r#type: PrimaryLocalCommitsType::PrimaryLocalCommits,
                local_commits: ["Fix typo", "wip"]
                    .into_iter()
                    .map(|summary| LocalCommitDto {
                        oid: "0123456789abcdef0123456789abcdef01234567".to_owned(),
                        summary: summary.to_owned(),
                    })
                    .collect(),
                complete: case.complete,
            },
        ));
        finish(&mut operations, 1, refused);
        let rows = derive_in(&operations, &|_| facts(), true, case.primary, &sharing);
        let row = row_of(&rows, 1);
        assert_eq!(row.title, case.refused, "{}: refused", case.name);
        assert_eq!(
            row.description.as_deref(),
            Some(format!("{}{move_them}", case.description).as_str()),
            "{}: the commits and where they go",
            case.name
        );
        // No retry: nothing can succeed until the commits move.
        let offered: Vec<&str> = row
            .button
            .iter()
            .chain(&row.menu)
            .map(|offer| offer.label.as_str())
            .collect();
        assert_eq!(offered, ["Dismiss"], "{}: no retry", case.name);

        // Other outcomes of the same action name its verb: a pull-only update
        // never shares, so the failures of a pull-request repository say
        // update; a direct one's say what they always did. The first line of
        // each pair is the title, the second the description.
        let verb = if case.pull_request { "update" } else { "share" };
        let sub = case.primary.unwrap_or("the primary branch");
        let mut operations = crate::desktop::model::operations::Operations::default();
        for (n, code, outcome) in [
            (2, ResultCode::PushRejected, Outcome::Error),
            (3, ResultCode::UnlockRequired, Outcome::Blocked),
            (4, ResultCode::Cancelled, Outcome::Cancelled),
        ] {
            queue(&mut operations, n, Intent::RepoSync { root: root() });
            finish(&mut operations, n, answer(outcome, code));
        }
        let rows = derive_in(&operations, &|_| facts(), true, case.primary, &sharing);
        assert_eq!(
            row_of(&rows, 2).title,
            format!("Couldn't {verb} {sub}"),
            "{}: a failed {verb}",
            case.name
        );
        assert_eq!(
            row_of(&rows, 4).title,
            format!(
                "Stopped {} {sub}",
                if case.pull_request {
                    "updating"
                } else {
                    "sharing"
                }
            ),
            "{}: a stopped {verb}",
            case.name
        );
        let locked = row_of(&rows, 3);
        assert_eq!(
            locked.title,
            format!("Couldn't {verb} {sub}: your key is locked"),
            "{}: a locked key",
            case.name
        );
        assert_eq!(
            locked.description.as_deref(),
            Some(format!("Unlock it, then {verb} again.").as_str()),
            "{}: a locked key's way out",
            case.name
        );

        // The main reminder's Share button.
        let mut world = World::new();
        world.primary = case.primary;
        world.sharing = sharing;
        world.repositories[0].unshared.items = vec![AttemptTarget {
            item_id: None,
            kind: None,
            disposition: Disposition::LocalAhead,
            main: true,
        }];
        let key = RowKey::Unshared {
            root: ROOT.to_owned(),
            target: Target::Main,
        };
        let rows = world.rows();
        let row = rows.iter().find(|row| row.key == key).expect("main's row");
        assert_eq!(
            row.button.as_ref().map(|button| button.label.as_str()),
            Some(case.button),
            "{}: the Share button",
            case.name
        );
    }
}
