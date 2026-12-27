//! P13, `share_changes_through_lists_the_folders_remotes` (Wave 04 Cycle
//! 05a design C1; decision 17; R-12's refusal, which C1 applies to a
//! remote sharing cannot use).
//!
//! The select lists the folder's remotes as the check found them, each
//! with its redacted fetch location, then "Keep on this computer". A
//! remote that is not an SSH address is greyed, and refused as B7's
//! branches are: the delegate's `on_will_change` leaves the selection as
//! it was, and a `Confirm` naming it is ignored, the select going back to
//! the choice before it. The check chooses the configuration's sharing
//! remote when it names one sharing can use, else Keep on this computer
//! (decision 17). A real check where it gives the case (a folder with an
//! SSH remote and an HTTPS one); canned checks where it cannot (a
//! configured remote; design Testing). Not drawn in the new mode, nor for a
//! registered folder.

use std::path::Path;

use gpui_kit::{
    TestAppContext,
    component::{
        IndexPath,
        searchable_list::SearchableListChange,
        select::{SelectDelegate, SelectEvent, SelectItem},
    },
};
use manyhands::canonical::{ForgeKind, ForgeSetting, Integration};

use super::{
    enter_in, new_mode, settings, sheet,
    support::{Table, canned, land, remote, set_up},
};
use crate::desktop::{
    services::ReadResult,
    test_support::fixtures::{Fixture, identity},
    view::{
        add_repository::{
            SHARE_HELP, SHARE_THROUGH,
            share::{Share, Shares},
            way::Way,
        },
        harness::{Shell, key},
    },
};

const SSH: &str = "ssh://git@example.invalid/team/repo.git";
const HTTPS: &str = "https://example.invalid/team/repo.git";

/// The item of the remote `name`, fetching from `location`.
fn to(name: &str, location: &str, eligible: bool) -> Share {
    Share {
        remote: Some(name.to_owned()),
        location: Some(location.to_owned()),
        eligible,
    }
}

/// The last item, Keep on this computer.
fn keep() -> Share {
    Share {
        remote: None,
        location: None,
        eligible: true,
    }
}

/// The share the select has chosen, and the items the sheet gave it.
fn shares(shell: &Shell, cx: &mut TestAppContext) -> (Option<Option<String>>, Vec<Share>) {
    shell.frame(cx, |_, _| ());
    sheet(shell, cx).read_with(cx, |sheet, cx| {
        (sheet.chosen_share(cx), sheet.share_items().to_vec())
    })
}

/// The row `row`: the select chose `chosen` (a remote's name, or `None`
/// for Keep on this computer) and lists `items`.
fn expect(
    table: &mut Table,
    shell: &Shell,
    row: &str,
    chosen: Option<&str>,
    items: &[Share],
    cx: &mut TestAppContext,
) {
    let (found, listed) = shares(shell, cx);
    let wanted = Some(chosen.map(str::to_owned));
    table.fact(
        row,
        found == wanted && listed == items,
        &format!("{wanted:?} chosen of {items:?} (it is {found:?} of {listed:?})"),
    );
}

/// The row `row`: the select is drawn, under its label, or it is not.
fn drawn(table: &mut Table, shell: &Shell, row: &str, wanted: bool, cx: &mut TestAppContext) {
    let label = shell.label("add-share", cx);
    let is = label.is_some();
    table.fact(
        &format!("{row} (drawn {wanted})"),
        is == wanted && (!wanted || label.as_deref() == Some(SHARE_THROUGH)),
        &format!("the select drawn {wanted} (its wrapper reads {label:?})"),
    );
}

/// `root` typed in the folder field, checked by Enter, and its check
/// landed.
fn check(shell: &Shell, root: &Path, cx: &mut TestAppContext) {
    super::set(shell, "add-path", &key(root), cx);
    enter_in(shell, "add-path", cx);
    shell.keys_landed(cx);
}

/// A `Confirm` of the select naming `named`, as the Kit's list emits one,
/// the select set to it first.
fn confirm(shell: &Shell, named: Option<Option<&str>>, cx: &mut TestAppContext) {
    let select = sheet(shell, cx).read_with(cx, |sheet, _| sheet.share_select());
    let named = named.map(|to| to.map(str::to_owned));
    shell.visual(cx).update(|window, cx| {
        select.update(cx, |select, cx| {
            if let Some(value) = &named {
                select.set_selected_value(value, window, cx);
            }
            cx.emit(SelectEvent::Confirm(named.clone()));
        })
    });
    shell.run(cx);
}

/// What the add would send once it succeeds, read from the sheet (C2).
fn to_send(shell: &Shell, cx: &mut TestAppContext) -> Option<Option<String>> {
    sheet(shell, cx).read_with(cx, |sheet, _| sheet.share_to_send())
}

/// P13 (C1; decision 17): the folder's remotes and Keep on this computer,
/// greyed and refused where sharing cannot use them, the configured remote
/// or Keep chosen when the check lands; not drawn in the new mode or for a
/// registered folder.
#[gpui_kit::test]
fn share_changes_through_lists_the_folders_remotes(cx: &mut TestAppContext) {
    let mut table = Table::new("P13");
    let fixture = Fixture::new();
    let a = fixture.create_repository("a");
    let plain = fixture.plain_repository("plain", Some(identity()));
    fixture.add_remote(&plain, "origin", SSH);
    fixture.add_remote(&plain, "backup", HTTPS);
    // The oracle: the remotes as the library's check lists them.
    let found = fixture
        .service()
        .inspect_repository(&plain)
        .unwrap()
        .remotes;
    let shell = settings(fixture, cx);

    let row = "Before a check lands";
    drawn(&mut table, &shell, row, true, cx);
    expect(&mut table, &shell, row, None, &[keep()], cx);

    // A real check: the remotes in the library's order, each with its
    // redacted fetch location, then Keep; nothing configured, so Keep.
    check(&shell, &plain, cx);
    let mut listed: Vec<Share> = found
        .iter()
        .map(|found| {
            to(
                &found.name,
                &found.fetch_location,
                found.publication_eligible,
            )
        })
        .collect();
    listed.push(keep());
    let eligible: Vec<(&str, bool)> = found
        .iter()
        .map(|found| (found.name.as_str(), found.publication_eligible))
        .collect();
    table.fact(
        "The oracle: origin over SSH, backup over HTTPS",
        eligible.contains(&("origin", true)) && eligible.contains(&("backup", false)),
        &format!("origin eligible and backup not (they are {eligible:?})"),
    );
    let row = "A real check: the folder's remotes, then Keep, Keep chosen";
    drawn(&mut table, &shell, row, true, cx);
    expect(&mut table, &shell, row, None, &listed, cx);
    let help = shell.label("add-share-help", cx);
    table.fact(
        "The help under the select",
        help.as_deref() == Some(SHARE_HELP),
        &format!("the help {SHARE_HELP:?} (it is {help:?})"),
    );

    // Greyed where sharing cannot use the remote (C1).
    let canned_remotes = vec![remote("origin", SSH, true), remote("backup", HTTPS, false)];
    let items = [to("origin", SSH, true), to("backup", HTTPS, false), keep()];
    let greyed: Vec<bool> = items.iter().map(SelectItem::disabled).collect();
    table.fact(
        "Only the remote sharing cannot use is greyed",
        greyed == [false, true, false],
        &format!("greyed [false, true, false] (it is {greyed:?})"),
    );

    // Not set up: nothing is set up to share, so Keep (decision 17).
    let mut check_of = canned(&plain);
    check_of.remotes = canned_remotes.clone();
    land(&shell, &plain, ReadResult::Ok(check_of), cx);
    let row = "Not set up, an SSH and an HTTPS remote: Keep chosen";
    expect(&mut table, &shell, row, None, &items, cx);

    // Set up, sharing through each kind of remote (canned).
    for (configured, chosen, why) in [
        ("origin", Some("origin"), "an SSH remote: it is chosen"),
        ("backup", None, "a remote that is not SSH: Keep chosen"),
        ("gone", None, "a remote the folder lacks: Keep chosen"),
    ] {
        let mut check_of = set_up(&plain, "main");
        check_of.configuration.publication_remote = Some(configured.to_owned());
        check_of.remotes = canned_remotes.clone();
        land(&shell, &plain, ReadResult::Ok(check_of), cx);
        let row = format!("Set up, sharing through {why}");
        expect(&mut table, &shell, &row, chosen, &items, cx);
    }

    refused_by_the_delegate(&mut table, &items);

    // Chosen, then a `Confirm` naming the remote that cannot be used, or
    // nothing: each is ignored, the choice before it kept (as R-12).
    let mut check_of = canned(&plain);
    check_of.remotes = canned_remotes.clone();
    land(&shell, &plain, ReadResult::Ok(check_of), cx);
    confirm(&shell, Some(Some("origin")), cx);
    let row = "A Confirm naming origin chooses it";
    expect(&mut table, &shell, row, Some("origin"), &items, cx);
    for (named, what) in [(Some(Some("backup")), "backup"), (None, "nothing")] {
        confirm(&shell, named, cx);
        let row = format!("A Confirm naming {what} is ignored");
        expect(&mut table, &shell, &row, Some("origin"), &items, cx);
        let sends = to_send(&shell, cx);
        table.fact(
            &format!("{row} (the add sends origin)"),
            sends == Some(Some("origin".to_owned())),
            &format!("origin kept for the add (it is {sends:?})"),
        );
    }
    confirm(&shell, Some(None), cx);
    let row = "A Confirm naming Keep chooses it";
    expect(&mut table, &shell, row, None, &items, cx);

    // A check that lands again chooses its own default.
    confirm(&shell, Some(Some("origin")), cx);
    let mut check_of = canned(&plain);
    check_of.remotes = canned_remotes.clone();
    land(&shell, &plain, ReadResult::Ok(check_of), cx);
    let row = "A check landing again chooses its default";
    expect(&mut table, &shell, row, None, &items, cx);

    // Not drawn in the new mode, and drawn again back in the folder's.
    new_mode(&shell, cx);
    drawn(&mut table, &shell, "In the new mode", false, cx);
    shell.click("add-mode-existing", cx);
    drawn(
        &mut table,
        &shell,
        "Back in the existing-folder mode",
        true,
        cx,
    );

    // Not drawn for a registered folder.
    check(&shell, &a, cx);
    drawn(&mut table, &shell, "A registered folder", false, cx);

    table.done();
}

/// C1, as R-12: the delegate's `on_will_change` leaves the selection as it
/// was for the remote sharing cannot use, and takes one it can.
fn refused_by_the_delegate(table: &mut Table, items: &[Share]) {
    let row = |ix| IndexPath::default().row(ix);
    let mut delegate = Shares::new(items.to_vec());
    let mut selection = vec![(row(2), keep())];
    delegate.on_will_change(
        &mut selection,
        &[
            SearchableListChange::Deselect { index: row(2) },
            SearchableListChange::Select { index: row(1) },
        ],
    );
    table.fact(
        "on_will_change refuses the remote that is not SSH",
        selection == [(row(2), keep())],
        &format!("the selection kept (it is {selection:?})"),
    );
    delegate.on_will_change(
        &mut selection,
        &[
            SearchableListChange::Deselect { index: row(2) },
            SearchableListChange::Select { index: row(0) },
        ],
    );
    table.fact(
        "on_will_change takes the SSH remote",
        selection == [(row(0), items[0].clone())],
        &format!("origin selected (it is {selection:?})"),
    );
}

/// What an add of the chosen remote would send of its remote, mode and
/// forge (Wave 06 Cycle 06 design Part B items 3 to 5).
type Fields = (Option<String>, Option<Integration>, Option<ForgeSetting>);

/// One row of the mode's table: why, the remote's location, the steps
/// taken, the choice shown, whether Kind and Web address are drawn, and what
/// an add sends.
type Row = (
    &'static str,
    &'static str,
    Vec<Step>,
    Option<Way>,
    bool,
    Fields,
);

/// A step a row takes after its folder was checked.
#[derive(Clone, Copy)]
enum Step {
    /// Choose the remote `origin` to share through.
    Origin,
    /// Choose Kind (`None`: the item None).
    Kind(Option<ForgeKind>),
    /// Choose the mode.
    Way(Way),
    /// Type the Web address.
    Web(&'static str),
}

/// What a row finds: the choice of mode as the select shows it (`None`:
/// the choice is not drawn), whether Kind and Web address are drawn, and
/// what an add would send.
struct Found {
    way: Option<Way>,
    kind: bool,
    web: bool,
    send: Fields,
}

/// Kind chosen (or none), as the Kit's list confirms an item.
fn pick_kind(shell: &Shell, kind: Option<ForgeKind>, cx: &mut TestAppContext) {
    let select = sheet(shell, cx).read_with(cx, |sheet, _| sheet.kind_select());
    shell.visual(cx).update(|window, cx| {
        select.update(cx, |select, cx| {
            select.set_selected_value(&kind, window, cx);
            cx.emit(SelectEvent::Confirm(Some(kind)));
        })
    });
    shell.run(cx);
}

/// The mode chosen, as the Kit's list confirms an item.
fn pick_way(shell: &Shell, way: Way, cx: &mut TestAppContext) {
    let select = sheet(shell, cx).read_with(cx, |sheet, _| sheet.way_select());
    shell.visual(cx).update(|window, cx| {
        select.update(cx, |select, cx| {
            select.set_selected_value(&way, window, cx);
            cx.emit(SelectEvent::Confirm(Some(way)));
        })
    });
    shell.run(cx);
}

/// What the sheet shows and would send, read after two draws.
fn found(shell: &Shell, cx: &mut TestAppContext) -> Found {
    super::support::settle(shell, cx);
    let (way, send) = sheet(shell, cx).read_with(cx, |sheet, cx| {
        (sheet.chosen_way(cx), sheet.enable_to_send(cx))
    });
    Found {
        way: shell.present("add-way", cx).then_some(way).flatten(),
        kind: shell.present("add-forge-kind", cx),
        web: shell.present("add-forge-web", cx),
        send,
    }
}

/// The forge a pull-request add sends for `kind` and `web`.
fn forge_of(kind: ForgeKind, web: Option<&str>) -> Option<ForgeSetting> {
    Some(ForgeSetting {
        kind: Some(kind),
        web_url: web.map(str::to_owned),
        pull_request_url: None,
    })
}

/// A canned check of `root` with the one remote `origin` fetching from
/// `location`, nothing set up.
fn with_origin_at(root: &Path, location: &str) -> manyhands::repository::RepositoryInspectionDto {
    let mut check = canned(root);
    check.remotes = vec![remote("origin", location, true)];
    check
}

/// The sheet's choice of how changes reach the main branch, Wave 06 Cycle
/// 06 design Part B items 1 and 2 (R-4, R-5): preset by the remote the
/// library recognises, Kind and Web address asked for one it does not, a
/// choice made kept when Kind comes after, a Web address alone sending no
/// forge, and no choice at all for Keep on this computer. Each row lands a
/// check of its own, with the one remote `origin`.
#[gpui_kit::test]
fn the_mode_is_preset_by_the_remote(cx: &mut TestAppContext) {
    const GITHUB: &str = "ssh://git@github.com/team/repo.git";
    const BITBUCKET: &str = "ssh://git@bitbucket.org/team/repo.git";
    const GITLAB: &str = "ssh://git@gitlab.com/team/repo.git";
    const OTHER: &str = "ssh://git@example.invalid/team/repo.git";
    let origin = || Some("origin".to_owned());
    let pull = Some(Integration::PullRequest);
    // A pull-request add of `origin`, and the forge it sends.
    let by_pull_request = |forge| (origin(), pull, forge);
    let none: Fields = (None, None, None);
    // (why, the remote's location, the steps, the choice shown, whether
    // Kind and Web address are drawn, what an add sends).
    let rows: Vec<Row> = vec![
        (
            "a GitHub remote: By pull request, no forge fields",
            GITHUB,
            vec![Step::Origin],
            Some(Way::PullRequest),
            false,
            by_pull_request(None),
        ),
        (
            "a Bitbucket Cloud remote: By pull request",
            BITBUCKET,
            vec![Step::Origin],
            Some(Way::PullRequest),
            false,
            by_pull_request(None),
        ),
        (
            "a GitLab remote: By pull request",
            GITLAB,
            vec![Step::Origin],
            Some(Way::PullRequest),
            false,
            by_pull_request(None),
        ),
        (
            "a remote the library does not recognise: forge fields, Directly",
            OTHER,
            vec![Step::Origin],
            Some(Way::Direct),
            true,
            none.clone(),
        ),
        (
            "the same, Kind chosen: By pull request, with the forge",
            OTHER,
            vec![Step::Origin, Step::Kind(Some(ForgeKind::Github))],
            Some(Way::PullRequest),
            true,
            by_pull_request(forge_of(ForgeKind::Github, None)),
        ),
        (
            "the same, Kind and a Web address",
            OTHER,
            vec![
                Step::Origin,
                Step::Web("https://git.example.invalid"),
                Step::Kind(Some(ForgeKind::Gitlab)),
            ],
            Some(Way::PullRequest),
            true,
            by_pull_request(forge_of(
                ForgeKind::Gitlab,
                Some("https://git.example.invalid"),
            )),
        ),
        (
            "the same, Kind chosen and then None: Directly again",
            OTHER,
            vec![
                Step::Origin,
                Step::Kind(Some(ForgeKind::Github)),
                Step::Kind(None),
            ],
            Some(Way::Direct),
            true,
            none.clone(),
        ),
        (
            "the mode chosen first, Kind after: the choice is kept",
            OTHER,
            vec![
                Step::Origin,
                Step::Way(Way::Direct),
                Step::Kind(Some(ForgeKind::Github)),
            ],
            Some(Way::Direct),
            true,
            none.clone(),
        ),
        (
            "a Web address and no Kind: Directly, no forge",
            OTHER,
            vec![Step::Origin, Step::Web("https://git.example.invalid")],
            Some(Way::Direct),
            true,
            none.clone(),
        ),
        (
            "By pull request chosen with a Web address and no Kind: no forge",
            OTHER,
            vec![
                Step::Origin,
                Step::Web("https://git.example.invalid"),
                Step::Way(Way::PullRequest),
            ],
            Some(Way::PullRequest),
            true,
            by_pull_request(None),
        ),
        (
            "a recognised remote, Directly chosen: no forge, today's add",
            GITHUB,
            vec![Step::Origin, Step::Way(Way::Direct)],
            Some(Way::Direct),
            false,
            none.clone(),
        ),
        (
            "Keep on this computer: no choice, nothing sent",
            GITHUB,
            vec![],
            None,
            false,
            none.clone(),
        ),
    ];
    let mut table = Table::new("the mode is preset by the remote");
    let fixture = Fixture::new();
    let plain = fixture.plain_repository("plain", Some(identity()));
    let shell = settings(fixture, cx);
    for (why, location, steps, way, forge, send) in rows {
        land(
            &shell,
            &plain,
            ReadResult::Ok(with_origin_at(&plain, location)),
            cx,
        );
        for step in steps {
            match step {
                Step::Origin => confirm(&shell, Some(Some("origin")), cx),
                Step::Kind(kind) => pick_kind(&shell, kind, cx),
                Step::Way(way) => pick_way(&shell, way, cx),
                Step::Web(web) => super::set(&shell, "add-forge-web", web, cx),
            }
        }
        let found = found(&shell, cx);
        table.fact(
            why,
            found.way == way && found.kind == forge && found.web == forge && found.send == send,
            &format!(
                "the choice {way:?}, forge fields {forge}, sending {send:?} (found {:?}, {}, {:?})",
                found.way, found.kind, found.send
            ),
        );
    }
    table.done();
}

/// A canned check of `root` that is set up on `main` to share through
/// `origin` in `mode` (`direct` or `pull_request`), the folder having the
/// SSH remotes `origin` (at GitHub) and `backup`.
fn configured(root: &Path, mode: &str) -> manyhands::repository::RepositoryInspectionDto {
    let mut check = set_up(root, "main");
    check.configuration.publication_remote = Some("origin".to_owned());
    check.configuration.integration = Some(mode.to_owned());
    check.remotes = vec![
        remote("origin", "ssh://git@github.com/team/repo.git", true),
        remote("backup", SSH, true),
    ];
    check
}

/// A folder that is set up shows its mode as text and offers no choice, no
/// forge fields and, in pull-request mode, no other remote and no Keep on
/// this computer; an add of it sends today's `RepoEnable` (R-31). The rows
/// that send are in the Workspace's add flow.
#[gpui_kit::test]
fn a_configured_folder_shows_its_mode(cx: &mut TestAppContext) {
    let mut table = Table::new("a configured folder shows its mode");
    let fixture = Fixture::new();
    let plain = fixture.plain_repository("plain", Some(identity()));
    let shell = settings(fixture, cx);
    let names = |shares: Vec<Share>| -> Vec<Option<String>> {
        shares.into_iter().map(|share| share.remote).collect()
    };
    // (why, the configured mode, the line, the shares offered).
    let rows = [
        (
            "a direct folder at GitHub",
            "direct",
            "Changes reach main directly",
            vec![Some("origin".to_owned()), Some("backup".to_owned()), None],
        ),
        (
            "a pull-request folder: its remote fixed, no Keep",
            "pull_request",
            "Changes reach main by pull request",
            vec![Some("origin".to_owned())],
        ),
    ];
    for (why, mode, line, shares_offered) in rows {
        land(&shell, &plain, ReadResult::Ok(configured(&plain, mode)), cx);
        super::support::settle(&shell, cx);
        let (listed, chosen, send) = sheet(&shell, cx).read_with(cx, |sheet, cx| {
            (
                sheet.share_items().to_vec(),
                sheet.chosen_share(cx),
                sheet.enable_to_send(cx),
            )
        });
        let text = shell.label("add-way-configured", cx);
        let drawn = ["add-way", "add-forge-kind", "add-forge-web"]
            .into_iter()
            .any(|id| shell.present(id, cx));
        table.fact(
            &format!("{why}: its mode as text, no choice, no forge fields"),
            text.as_deref() == Some(line) && !drawn,
            &format!("{line:?} and nothing to choose (found {text:?}, drawn {drawn})"),
        );
        table.fact(
            &format!("{why}: the shares it offers, origin chosen"),
            names(listed.clone()) == shares_offered && chosen == Some(Some("origin".to_owned())),
            &format!("{shares_offered:?} (found {:?}, {chosen:?})", names(listed)),
        );
        table.fact(
            &format!("{why}: it sends no remote, mode or forge"),
            send == (None, None, None),
            &format!("nothing (found {send:?})"),
        );
    }
    table.done();
}
