//! The Add flow's pull-request rows (Wave 06 Cycle 06 design Part B items
//! 3 to 6; R-5, R-6, R-31, R-41), over the Workspace's pending adds: what an
//! add sends of its remote, mode and forge, whether a remote select follows
//! it, and what a refused or stopped pull-request add says in the sheet and
//! in Activity's row.
//!
//! Every add's enable is a canned answer (`answer_job`), so no test reaches a
//! remote, and so is every select that follows a direct add. The folders are
//! real plain repositories with the SSH remote `origin`, at an address the
//! library does not recognise (Kind is then asked for), or canned checks
//! over them as P14's are; the previews are the library's own.

use std::path::Path;

use gpui_kit::{TestAppContext, component::select::SelectEvent};
use manyhands::{
    canonical::{ForgeKind, ForgeSetting, Integration},
    repository::{MutationDataDto, RepositoryInspectionDto},
    results::{
        Effects, Envelope, RecoveryAction, RecoveryActionKind, ResultCode, Scope, WriteEffect,
    },
};

use super::{
    share::{
        canned, choose, ended, expect, land, origin_shell, press_add, selections, with_origin,
    },
    support::*,
};
use crate::desktop::{
    model::{
        activity::{copy::UNLOCK, rows::RowKey},
        operations::recovery_label,
    },
    services::{
        JobKind,
        requests::{DesktopRequestId, Intent},
    },
    view::{
        activity::tests::cases::answered,
        activity_support::{offered, refresh, row as log_row},
        add_repository::{ADD, ADDING, Way},
        harness::Shell,
    },
};

/// What an add sends of its remote, mode and forge.
type Fields = (Option<String>, Option<Integration>, Option<ForgeSetting>);

/// No remote, mode or forge: today's `RepoEnable` (R-6, R-31).
const NOTHING: Fields = (None, None, None);

/// A step a row takes once its folder was checked.
#[derive(Clone, Copy)]
enum Step {
    /// Share through `origin`.
    Origin,
    /// Keep on this computer.
    Keep,
    /// Choose Kind.
    Kind(ForgeKind),
    /// Choose the mode.
    Way(Way),
}

/// The answer of an enable that registered the repository.
fn registered() -> Envelope<MutationDataDto> {
    Envelope::classified_mutation(
        "repo enable",
        Scope::default(),
        false,
        ResultCode::Ok,
        Effects {
            write: WriteEffect::Written,
            ..Effects::not_requested()
        },
        true,
    )
}

/// What a pull-request add of `origin` through GitHub sends.
fn github() -> Fields {
    (
        Some("origin".to_owned()),
        Some(Integration::PullRequest),
        Some(ForgeSetting {
            kind: Some(ForgeKind::Github),
            web_url: None,
            pull_request_url: None,
        }),
    )
}

fn pick_kind(shell: &Shell, kind: ForgeKind, cx: &mut TestAppContext) {
    let Some(select) = of_sheet(shell, cx, |sheet| sheet.kind_select()) else {
        return;
    };
    shell.visual(cx).update(|window, cx| {
        select.update(cx, |select, cx| {
            select.set_selected_value(&Some(kind), window, cx);
            cx.emit(SelectEvent::Confirm(Some(Some(kind))));
        })
    });
    shell.run(cx);
}

fn pick_way(shell: &Shell, way: Way, cx: &mut TestAppContext) {
    let Some(select) = of_sheet(shell, cx, |sheet| sheet.way_select()) else {
        return;
    };
    shell.visual(cx).update(|window, cx| {
        select.update(cx, |select, cx| {
            select.set_selected_value(&way, window, cx);
            cx.emit(SelectEvent::Confirm(Some(way)));
        })
    });
    shell.run(cx);
}

fn take(shell: &Shell, steps: &[Step], cx: &mut TestAppContext) {
    for step in steps {
        match *step {
            Step::Origin => choose(shell, Some("origin"), cx),
            Step::Keep => choose(shell, None, cx),
            Step::Kind(kind) => pick_kind(shell, kind, cx),
            Step::Way(way) => pick_way(shell, way, cx),
        }
    }
}

/// The remote, mode and forge of the enables sent for `root`.
fn enables_for(shell: &Shell, root: &Path, cx: &mut TestAppContext) -> Vec<Fields> {
    shell.operations(cx).read_with(cx, |operations, _| {
        operations
            .requests()
            .iter()
            .filter_map(|request| match &request.intent {
                Intent::RepoEnable {
                    root: to,
                    publication_remote,
                    integration,
                    forge,
                    ..
                } if to == root => Some((publication_remote.clone(), *integration, forge.clone())),
                _ => None,
            })
            .collect()
    })
}

/// One add a row makes: its name, the folder, the check to land for it
/// (none: the folder is typed and checked) and the steps taken once it
/// landed.
struct Flow<'a> {
    row: &'a str,
    root: &'a Path,
    check: Option<RepositoryInspectionDto>,
    steps: &'a [Step],
}

impl<'a> Flow<'a> {
    fn new(row: &'a str, root: &'a Path, steps: &'a [Step]) -> Self {
        Self {
            row,
            root,
            check: None,
            steps,
        }
    }

    fn landed(self, check: RepositoryInspectionDto) -> Self {
        Self {
            check: Some(check),
            ..self
        }
    }
}

/// Opens the sheet on the folder of `flow`, takes its steps, queues
/// `answer` for the enable's job and presses Add and Confirm. Gives the
/// request the press sent, once it has ended; `None`, and a failed row,
/// when there was none.
async fn add(
    table: &mut Table,
    shell: &Shell,
    flow: Flow<'_>,
    answer: Envelope<MutationDataDto>,
    cx: &mut TestAppContext,
) -> Option<DesktopRequestId> {
    let Flow {
        row,
        root,
        check,
        steps,
    } = flow;
    press_plus(shell, cx);
    let landed = match check {
        Some(check) => opened(table, shell, row, cx) && land(shell, root, check, cx),
        None => opened(table, shell, row, cx) && checked_folder(shell, root, cx),
    };
    if !landed {
        return None;
    }
    take(shell, steps, cx);
    shell.backend.answer_job(JobKind::RepoEnable, answer);
    if !press_add(shell, cx) {
        table.fact(&format!("{row} (its preview)"), false, "the add's preview");
        return None;
    }
    let sent = confirm_and_end(shell, cx).await;
    table.fact(&format!("{row} (its add)"), sent.is_some(), "the add sent");
    settle(shell, cx);
    sent
}

/// One add that registered its folder: the one enable it sent, and the
/// refresh and selections it leaves ended.
async fn added(
    table: &mut Table,
    shell: &Shell,
    flow: Flow<'_>,
    wanted: &Fields,
    cx: &mut TestAppContext,
) {
    let (row, root) = (flow.row.to_owned(), flow.root.to_owned());
    let sent = add(table, shell, flow, registered(), cx).await;
    if sent.is_some() {
        ended(shell, &[&root], cx).await;
    }
    let found = enables_for(shell, &root, cx);
    table.fact(
        &format!("{row}: one enable, with its remote, mode and forge"),
        found == [wanted.clone()],
        &format!("one enable of {wanted:?} (found {found:?})"),
    );
    table.fact(
        &format!("{row}: the sheet closed on its success"),
        all_closed(shell, cx),
        "the sheet closed",
    );
}

/// R-5, R-6: a pull-request add sends one enable, with the remote, the mode
/// and the forge, and no remote select after it; Directly, chosen after a
/// forge was entered, sends no forge and today's select.
#[gpui_kit::test]
async fn a_pull_request_add_sends_one_enable(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let mut table = Table::new("a pull-request add sends one enable");
    let (shell, first) = origin_shell(cx);
    let second = with_origin(&shell, "second");

    let row = "Kind chosen";
    let steps = [Step::Origin, Step::Kind(ForgeKind::Github)];
    added(
        &mut table,
        &shell,
        Flow::new(row, &first, &steps),
        &github(),
        cx,
    )
    .await;
    expect(
        &mut table,
        &shell,
        &format!("{row}: no select"),
        &first,
        &[],
        cx,
    );
    table.fact(
        &format!("{row}: no remote select was sent"),
        selections(&shell, cx).is_empty(),
        "no select",
    );

    shell.backend.answer_job(
        JobKind::RemoteSelect,
        answered("remote select", ResultCode::Ok),
    );
    let row = "Directly chosen after a forge was entered";
    let steps = [
        Step::Origin,
        Step::Kind(ForgeKind::Github),
        Step::Way(Way::Direct),
    ];
    added(
        &mut table,
        &shell,
        Flow::new(row, &second, &steps),
        &NOTHING,
        cx,
    )
    .await;
    expect(
        &mut table,
        &shell,
        &format!("{row}: today's select"),
        &second,
        &[Some("origin")],
        cx,
    );
    table.done();
}

/// A direct add is unchanged (exempt: it pins what was before): one enable
/// with nothing of the mode, then today's select of the chosen remote, or
/// none for Keep on this computer.
#[gpui_kit::test]
async fn a_direct_add_sends_todays_requests(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let mut table = Table::new("a direct add sends today's requests");
    let (shell, first) = origin_shell(cx);
    let second = with_origin(&shell, "second");

    shell.backend.answer_job(
        JobKind::RemoteSelect,
        answered("remote select", ResultCode::Ok),
    );
    let row = "A remote the library does not recognise, no Kind";
    let steps = [Step::Origin];
    added(
        &mut table,
        &shell,
        Flow::new(row, &first, &steps),
        &NOTHING,
        cx,
    )
    .await;
    expect(
        &mut table,
        &shell,
        &format!("{row}: today's select"),
        &first,
        &[Some("origin")],
        cx,
    );

    let row = "Keep on this computer";
    added(
        &mut table,
        &shell,
        Flow::new(row, &second, &[]),
        &NOTHING,
        cx,
    )
    .await;
    expect(
        &mut table,
        &shell,
        &format!("{row}: no select"),
        &second,
        &[],
        cx,
    );
    table.done();
}

/// `check`, its remote `origin` at an address the library recognises as
/// GitHub's: an add that read the mode from the remote would use pull
/// requests, which a configured folder must not.
fn at_github(mut check: RepositoryInspectionDto) -> RepositoryInspectionDto {
    for remote in check
        .remotes
        .iter_mut()
        .filter(|remote| remote.name == "origin")
    {
        remote.fetch_location = "ssh://git@github.com/team/repo.git".to_owned();
        remote.push_location = remote.fetch_location.clone();
    }
    check
}

/// R-31: a folder that is set up sends today's enable, which registers it
/// only: nothing of its mode, remote or forge, whether it uses pull
/// requests or not, and today's select of the remote chosen, none when it
/// is the configured one.
#[gpui_kit::test]
async fn a_configured_folder_sends_todays_requests(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let mut table = Table::new("a configured folder sends today's requests");
    let (shell, plain) = origin_shell(cx);
    let direct = with_origin(&shell, "direct");
    let kept = with_origin(&shell, "kept");

    let row = "A pull-request folder";
    let mut check = at_github(canned(&plain, Some("origin")));
    check.configuration.integration = Some("pull_request".to_owned());
    let flow = Flow::new(row, &plain, &[]).landed(check);
    added(&mut table, &shell, flow, &NOTHING, cx).await;
    expect(
        &mut table,
        &shell,
        &format!("{row}: no select"),
        &plain,
        &[],
        cx,
    );

    let row = "A direct folder at GitHub, its remote kept";
    let flow = Flow::new(row, &kept, &[]).landed(at_github(canned(&kept, Some("origin"))));
    added(&mut table, &shell, flow, &NOTHING, cx).await;
    expect(
        &mut table,
        &shell,
        &format!("{row}: no select"),
        &kept,
        &[],
        cx,
    );

    shell.backend.answer_job(
        JobKind::RemoteSelect,
        answered("remote select", ResultCode::Ok),
    );
    let row = "A direct folder, Keep chosen";
    let steps = [Step::Keep];
    let flow = Flow::new(row, &direct, &steps).landed(at_github(canned(&direct, Some("origin"))));
    added(&mut table, &shell, flow, &NOTHING, cx).await;
    expect(
        &mut table,
        &shell,
        &format!("{row}: today's select"),
        &direct,
        &[None],
        cx,
    );
    table.done();
}

/// The notice the sheet shows, as its state and as drawn.
fn notice(shell: &Shell, cx: &mut TestAppContext) -> (Option<String>, Option<String>) {
    settle(shell, cx);
    (
        of_sheet(shell, cx, |sheet| sheet.shown_notice().map(str::to_owned)).flatten(),
        shell.label("add-notice", cx),
    )
}

/// The answer of an enable stopped by `code`, durable on this computer, with
/// `recovery`.
fn stopped(code: ResultCode, recovery: Vec<RecoveryAction>) -> Envelope<MutationDataDto> {
    Envelope::classified_mutation(
        "repo enable",
        Scope::default(),
        false,
        code,
        Effects::not_requested(),
        true,
    )
    .with_recovery(recovery)
}

/// R-41, U-8: what the sheet and Activity's row say for a pull-request add
/// that did not go ahead. The remote's three refusals leave the sheet open
/// with their words, in the sheet and in the row, and add nothing. A host,
/// key or network stop that offers its Retry keeps the add pending, the
/// library's message in the sheet's notice and the answer's recovery actions
/// on the row, with no Unlock… for an enable. The worker's own retry of
/// `busy` shows nothing.
#[gpui_kit::test]
async fn a_refused_pull_request_add_says_why(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let mut table = Table::new("a refused pull-request add says why");
    refusals(&mut table, cx).await;
    stops(&mut table, cx).await;
    busy(&mut table, cx).await;
    table.done();
}

/// The three refusals, one after another from the sheet that stays open.
async fn refusals(table: &mut Table, cx: &mut TestAppContext) {
    let (shell, plain) = origin_shell(cx);
    press_plus(&shell, cx);
    let row = "A refused add";
    if !opened(table, &shell, row, cx) || !checked_folder(&shell, &plain, cx) {
        return;
    }
    take(&shell, &[Step::Origin, Step::Kind(ForgeKind::Github)], cx);
    let rows = [
        (
            ResultCode::RemotePrimaryMissing,
            "The remote origin has no main branch yet. Create it on the forge, or add the repository again and choose to change main directly.",
        ),
        (
            ResultCode::PrimaryHasLocalCommits,
            "This folder's main has commits the remote origin doesn't have. Move them to a branch first, then add the repository again.",
        ),
        (
            ResultCode::RemoteAlreadySetUp,
            "The remote origin already holds a Manyhands setup on main. Bring it in, then add the folder again.",
        ),
    ];
    for (code, words) in rows {
        let row = code.as_str().to_owned();
        shell
            .backend
            .answer_job(JobKind::RepoEnable, answered("repo enable", code));
        if !press_add(&shell, cx) {
            table.fact(&format!("{row} (its preview)"), false, "the add's preview");
            return;
        }
        let Some(id) = confirm_and_end(&shell, cx).await else {
            table.fact(&format!("{row} (its add)"), false, "the add sent");
            return;
        };
        settle(&shell, cx);
        let (state, drawn) = notice(&shell, cx);
        table.fact(
            &format!("{row}: the sheet stays open and says why"),
            add_open(&shell, cx)
                && state.as_deref() == Some(words)
                && drawn.as_deref() == Some(words),
            &format!("{words:?} in the open sheet (state {state:?}, drawn {drawn:?})"),
        );
        let label = shell.label("add-submit", cx);
        table.fact(
            &format!("{row}: Add is not pending"),
            label.as_deref() == Some(ADD),
            &format!("{ADD:?} (it reads {label:?})"),
        );
        refresh(&shell, cx);
        let said = log_row(&shell, &RowKey::Request(id), cx).and_then(|row| row.row.description);
        table.fact(
            &format!("{row}: Activity's row says the same"),
            said.as_deref().is_some_and(|said| said.starts_with(words)),
            &format!("{words:?} (the row says {said:?})"),
        );
        let added = shell.requests(cx, |request| {
            matches!(request.intent, Intent::IndexRefresh { .. })
        });
        table.fact(
            &format!("{row}: nothing was added"),
            added.is_empty() && selections(&shell, cx).is_empty(),
            "no refresh and no select",
        );
    }
    shell.keys("escape", cx);
}

/// A host, key or network stop, each in a window of its own: the add stays
/// pending, and the sheet's notice and the row's offers are the answer's.
async fn stops(table: &mut Table, cx: &mut TestAppContext) {
    let host = RecoveryAction::new(
        RecoveryActionKind::HostApprove,
        [
            ("authority", "git.example.com:2222".into()),
            ("root", "/fixture/repo".into()),
        ],
    );
    let retry = || RecoveryAction::new(RecoveryActionKind::RequestRetry, []);
    let rows = [
        (
            ResultCode::HostApprovalRequired,
            vec![retry(), host.clone()],
            vec![
                recovery_label(RecoveryActionKind::RequestRetry),
                recovery_label(RecoveryActionKind::HostApprove),
            ],
        ),
        (
            ResultCode::UnlockRequired,
            vec![retry()],
            vec![recovery_label(RecoveryActionKind::RequestRetry)],
        ),
        (
            ResultCode::NoSelectedKey,
            vec![retry()],
            vec![recovery_label(RecoveryActionKind::RequestRetry)],
        ),
        (
            ResultCode::TransportUnavailable,
            vec![retry()],
            vec![recovery_label(RecoveryActionKind::RequestRetry)],
        ),
    ];
    for (code, recovery, offers) in rows {
        let (shell, plain) = origin_shell(cx);
        let row = format!("A stop at {}", code.as_str());
        let steps = [Step::Origin, Step::Kind(ForgeKind::Github)];
        let flow = Flow::new(&row, &plain, &steps);
        let Some(id) = add(table, &shell, flow, stopped(code, recovery), cx).await else {
            continue;
        };
        let (state, drawn) = notice(&shell, cx);
        let words = code.message();
        table.fact(
            &format!("{row}: the sheet says the library's message"),
            add_open(&shell, cx)
                && state.as_deref() == Some(words)
                && drawn.as_deref() == Some(words),
            &format!("{words:?} in the open sheet (state {state:?}, drawn {drawn:?})"),
        );
        let label = shell.label("add-submit", cx);
        table.fact(
            &format!("{row}: the add waits for its Retry"),
            label.as_deref() == Some(ADDING),
            &format!("{ADDING:?} (it reads {label:?})"),
        );
        refresh(&shell, cx);
        let key = RowKey::Request(id);
        let missing: Vec<&str> = offers
            .iter()
            .copied()
            .filter(|label| !offered(&shell, &key, label, cx).is_some_and(|offer| offer.enabled))
            .collect();
        table.fact(
            &format!("{row}: Activity's row offers the answer's recovery actions"),
            missing.is_empty(),
            &format!("{offers:?} enabled (missing {missing:?})"),
        );
        table.fact(
            &format!("{row}: and no Unlock…"),
            offered(&shell, &key, UNLOCK, cx).is_none(),
            "no Unlock…",
        );
    }
}

/// The worker takes a `busy` enable again by itself: one request, and the
/// sheet shows nothing of it.
async fn busy(table: &mut Table, cx: &mut TestAppContext) {
    let (shell, plain) = origin_shell(cx);
    let row = "A busy answer, then the add";
    shell.backend.answer_job(
        JobKind::RepoEnable,
        answered("repo enable", ResultCode::Busy),
    );
    let steps = [Step::Origin, Step::Kind(ForgeKind::Github)];
    let sent = add(
        table,
        &shell,
        Flow::new(row, &plain, &steps),
        registered(),
        cx,
    )
    .await;
    if sent.is_some() {
        ended(&shell, &[&plain], cx).await;
    }
    let found = enables_for(&shell, &plain, cx);
    table.fact(
        &format!("{row}: one request, taken again by the worker"),
        found == [github()],
        &format!("one enable of {:?} (found {found:?})", github()),
    );
    let (state, drawn) = notice(&shell, cx);
    table.fact(
        &format!("{row}: the sheet closed, saying nothing"),
        all_closed(&shell, cx) && state.is_none() && drawn.is_none(),
        &format!("closed with no notice (state {state:?}, drawn {drawn:?})"),
    );
}
