//! The resolve conflict sheet (D5 design, B3): its parts and progress,
//! Save resolution and its keys, what it submits, and how it reads again,
//! over real local conflicts (`Fixture::conflict_locally`). A remote
//! conflict is canned (`answer_next_conflict_read`; decision 9): the SSH
//! harness does not reach desktop tests, so the library's real
//! `show_conflict` runs against an operation the repository does not hold,
//! and a conflict built from library types, of the shape the cited library
//! test reads, stands in place of its answer. Nothing is asserted of the
//! repository in a canned test. How the sheet follows an answer is
//! `conflict/answer_tests.rs`, and its note and an unkept set
//! `conflict/sheet_tests.rs`; both share these helpers.
//!
//! Each test waits on the worker, so it allows parking. A real resolution
//! may take over twenty seconds under the whole suite: those tests wait up
//! to `RESOLVING`.

use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use gpui_kit::{Entity, Focusable, TestAppContext};
use manyhands::{
    repository::{
        ConflictDto, ConflictPathDto, ConflictPathKind, ConflictPathStructure,
        ConflictReadEligibility, ConflictReadNextAction, ConflictStage, ConflictState,
        ConflictTarget, ItemDtoKind, OperationId,
    },
    results::ResultCode,
};

use super::{
    CHANGED, CHOSEN, KEEP_MINE, OpenedSheet, Opening, PartAt, ResolveSheet, SAVE_RESOLUTION,
    SheetSource, TAKEN_THEIRS, chosen_choice,
};
use crate::desktop::{
    model::conflict::{BodyChoice, Choice, STANDARD_LAYOUT_NOTE, SideLabels},
    services::{
        JobKind, Services,
        requests::{DesktopRequest, DesktopRequestId, Intent, RequestState},
    },
    test_support::fixtures::{Fixture, item_id, ticket_path, ticket_source},
    view::{harness::Shell, lifecycle::Heading},
};

pub(crate) const TICKET: &str = "01ARZ3NDEKTSV4RRFFQ69G5FG0";
pub(super) const OTHER: &str = "01ARZ3NDEKTSV4RRFFQ69G5FH0";

/// How long a real resolution may take under the whole suite, as
/// `services/resolutions_tests.rs`'s `RESOLVING`.
pub(super) const RESOLVING: Duration = Duration::from_secs(90);

/// One repository, `a`, in an open window, with what `build` made in it
/// before the window opened: a real local conflict's operation.
pub(in crate::desktop::view) fn local_shell(
    cx: &mut TestAppContext,
    build: impl FnOnce(&Fixture, &Path) -> OperationId,
) -> (Shell, PathBuf, OperationId) {
    local_shell_on(cx, "main", build)
}

/// `local_shell`, the repository's primary branch named `primary` (R-35).
pub(super) fn local_shell_on(
    cx: &mut TestAppContext,
    primary: &str,
    build: impl FnOnce(&Fixture, &Path) -> OperationId,
) -> (Shell, PathBuf, OperationId) {
    cx.executor().allow_parking();
    let fixture = Fixture::new();
    let root = fixture.create_repository_on("a", primary);
    let operation = build(&fixture, &root);
    (Shell::open(fixture, cx), root, operation)
}

/// A repository with no conflict of its own, for a canned one.
pub(super) fn remote_shell(cx: &mut TestAppContext) -> (Shell, PathBuf) {
    let (shell, root, _) = local_shell(cx, |_, _| OperationId::new());
    (shell, root)
}

pub(super) fn services(shell: &Shell, cx: &mut TestAppContext) -> Services {
    shell
        .workspace
        .read_with(cx, |workspace, _| workspace.services().clone())
}

/// Opens the sheet on `operation` of `root`, from `source`.
pub(super) fn open_sheet(
    shell: &Shell,
    source: SheetSource,
    root: &Path,
    operation: OperationId,
    cx: &mut TestAppContext,
) -> Entity<ResolveSheet> {
    open_sheet_in(shell, source, root, operation, None, cx)
}

/// Opens the sheet as `open_sheet` does, naming `folder` as the item's
/// work folder (B4's Open folder). It opens as every way in opens it,
/// through the workspace's `show_resolve` (Wave 04 Cycle 05b E-1).
pub(super) fn open_sheet_in(
    shell: &Shell,
    source: SheetSource,
    root: &Path,
    operation: OperationId,
    folder: Option<PathBuf>,
    cx: &mut TestAppContext,
) -> Entity<ResolveSheet> {
    let opening = Opening {
        source,
        root: root.to_owned(),
        operation_id: operation,
        item: item_id(TICKET),
        heading: heading(),
        folder,
        origin: cx.update(|cx| cx.focus_handle()),
    };
    let sheet = shell
        .visual(cx)
        .update(|window, cx| {
            shell.workspace.update(cx, |workspace, cx| {
                workspace.show_resolve(opening, window, cx)
            })
        })
        .expect("the sheet opens");
    shell.run(cx);
    sheet
}

pub(super) const SHORT: &str = "ae-c10s3";

/// Who the sheet speaks of: the ticket, its repository `a`, and the main
/// branch and remote a reopened lifecycle dialog shows.
pub(super) fn heading() -> Heading {
    Heading {
        kind: ItemDtoKind::Ticket,
        short: SHORT.to_owned(),
        title: Some("Mine".to_owned()),
        repository: "a".to_owned(),
        primary: Some("main".to_owned()),
        remote: Some(None),
    }
}

/// The sheet last opened, while it is open.
pub(in crate::desktop::view) fn opened(cx: &mut TestAppContext) -> Option<Entity<ResolveSheet>> {
    cx.update(|cx| {
        cx.try_global::<OpenedSheet>()
            .and_then(|opened| opened.0.upgrade())
    })
}

/// Draws frames until `id` is drawn.
pub(in crate::desktop::view) async fn until_present(
    shell: &Shell,
    id: impl Into<gpui_kit::ElementId>,
    cx: &mut TestAppContext,
) {
    let id = id.into();
    shell
        .until_drawn(cx, "the awaited element", |shell, cx| {
            shell.present(id.clone(), cx)
        })
        .await;
}

/// Waits, past the harness's `WAIT`, until `done` holds of the window.
pub(in crate::desktop::view) async fn until_long(
    shell: &Shell,
    what: &str,
    cx: &mut TestAppContext,
    done: impl Fn(&Shell, &mut TestAppContext) -> bool,
) {
    let deadline = Instant::now() + RESOLVING;
    loop {
        shell.frame(cx, |_, _| ());
        shell.run(cx);
        if done(shell, cx) {
            return;
        }
        assert!(Instant::now() < deadline, "{what} did not happen");
        cx.executor().timer(Duration::from_millis(10)).await;
    }
}

pub(super) fn is_resolve(request: &DesktopRequest) -> bool {
    matches!(
        request.intent,
        Intent::ConflictResolve { .. } | Intent::LocalContextResolve { .. }
    )
}

pub(super) fn resolves(shell: &Shell, cx: &mut TestAppContext) -> Vec<DesktopRequestId> {
    shell.requests(cx, is_resolve)
}

pub(super) fn request(
    shell: &Shell,
    id: DesktopRequestId,
    cx: &mut TestAppContext,
) -> DesktopRequest {
    shell
        .operations(cx)
        .read_with(cx, |operations, _| operations.request(id).cloned())
        .expect("the request is listed")
}

/// The request's code, once it has its answer.
pub(in crate::desktop::view) fn code(
    shell: &Shell,
    id: DesktopRequestId,
    cx: &mut TestAppContext,
) -> Option<ResultCode> {
    match request(shell, id, cx).state {
        RequestState::Finished(_, code, ..) => Some(code),
        _ => None,
    }
}

/// The paths a resolve request submits: each token and its result.
pub(super) fn submitted(intent: &Intent) -> (String, Vec<(String, String)>) {
    match intent {
        Intent::ConflictResolve {
            observation,
            resolutions,
            ..
        }
        | Intent::LocalContextResolve {
            observation,
            resolutions,
            ..
        } => (
            observation.clone(),
            resolutions
                .iter()
                .map(|path| (path.token.clone(), path.source.clone()))
                .collect(),
        ),
        _ => panic!("a resolve request"),
    }
}

/// A canned remote conflict of `operation` over `paths`, live and to be
/// resolved, of the shape `tests/mutation_remote/conflict_read.rs`
/// `c4_conflict_read_canonical` reads.
pub(crate) fn canned(operation: OperationId, paths: Vec<ConflictPathDto>) -> ConflictDto {
    ConflictDto {
        merge_base: None,
        operation_id: operation.to_string(),
        comment_operation_id: None,
        target: ConflictTarget::Primary,
        item_id: None,
        stage: ConflictStage::Primary,
        state: ConflictState::ConflictPending,
        next_action: ConflictReadNextAction::Resolve,
        request_id: None,
        eligibility: Some(ConflictReadEligibility::EligibleCanonical),
        local_parent: "1".repeat(40),
        incoming_parent: "2".repeat(40),
        observation: Some(format!("conflict-v1:{}", "0".repeat(64))),
        historical: false,
        paths,
    }
}

/// A ticket's path of a canned conflict whose title both sides changed,
/// and nothing else.
pub(in crate::desktop::view) fn canned_path(id: &str, n: char) -> ConflictPathDto {
    let source = |title: &str| same_body(&ticket_source(id, title, ""), title);
    ConflictPathDto {
        local_change: None,
        incoming_change: None,
        display_path: ticket_path(id),
        token: format!("conflict-path-v1:{}", n.to_string().repeat(64)),
        kind: ConflictPathKind::Ticket,
        structure: ConflictPathStructure::Regular,
        content_available: true,
        base: Some(source("Base")),
        local: Some(source("Local")),
        incoming: Some(source("Incoming")),
    }
}

/// `source`, the ticket titled `title`, with the body every side shares.
pub(super) fn same_body(source: &str, title: &str) -> String {
    source.replace(&format!("Body of {title}."), "Body.")
}

/// B3, R-5, real local: progress counts the parts, and Save resolution is
/// disabled until each is chosen: Tab, which a disabled Kit button does not
/// take, reaches it only then, and a click before sends nothing. The body, which only theirs changed, is
/// taken from theirs and says so; a chosen merge is saved in the standard
/// layout (R-9).
#[gpui_kit::test]
async fn save_is_disabled_until_every_part_is_chosen(cx: &mut TestAppContext) {
    let (shell, root, operation) = local_shell(cx, |fixture, root| {
        fixture.conflict_locally(root, TICKET, "Mine", "Theirs")
    });
    let sheet = open_sheet(&shell, SheetSource::Local, &root, operation, cx);
    until_present(&shell, "conflict-save", cx).await;

    assert_eq!(
        shell.label("conflict-progress", cx).as_deref(),
        Some("0 of 1 chosen")
    );
    assert_eq!(shell.rows("conflict-field", cx), ["Title"]);
    assert_eq!(
        shell.label(("conflict-body-taken", 0usize), cx),
        Some(format!("Description: {TAKEN_THEIRS}"))
    );
    assert!(shell.inert_button("conflict-save", cx));
    assert!(!shell.tab_reaches("conflict-save", 24, cx), "disabled");
    shell.click("conflict-save", cx);
    assert!(resolves(&shell, cx).is_empty(), "nothing is saved");
    // A Save that has nothing to send (Ctrl+Enter) leaves the notice.
    sheet.update(cx, |sheet, _| sheet.notice = Some(CHANGED));
    shell.visual(cx).update(|window, cx| {
        sheet.update(cx, |sheet, cx| sheet.save(window, cx));
    });
    shell.run(cx);
    assert_eq!(
        shell.label("conflict-notice", cx).as_deref(),
        Some(CHANGED),
        "the notice stays"
    );
    sheet.update(cx, |sheet, _| sheet.notice = None);
    // A choice's accessible name says so once it is chosen, which its
    // style and check show only on screen; the others keep their labels.
    let names = |shell: &Shell, cx: &mut TestAppContext| {
        (
            shell.label(("conflict-keep-mine", 0usize), cx),
            shell.label(("conflict-keep-theirs", 0usize), cx),
        )
    };
    assert_eq!(
        names(&shell, cx),
        (
            Some(KEEP_MINE.to_owned()),
            Some(SideLabels::plain().keep_theirs)
        ),
        "nothing chosen yet"
    );

    shell.click(("conflict-keep-theirs", 0usize), cx);
    assert_eq!(
        names(&shell, cx),
        (
            Some(KEEP_MINE.to_owned()),
            Some(chosen_choice(&SideLabels::plain().keep_theirs))
        ),
        "Keep theirs reads as chosen, Keep mine does not"
    );
    assert_eq!(
        shell.label("conflict-progress", cx).as_deref(),
        Some("1 of 1 chosen")
    );
    assert_eq!(
        shell.label(("conflict-choice", 0usize), cx).as_deref(),
        Some(CHOSEN)
    );
    assert_eq!(
        sheet.read_with(cx, |sheet, _| sheet.choice_of(PartAt::Field(0))),
        Some(BodyChoice::Theirs),
        "Keep theirs was the choice"
    );
    assert_eq!(
        shell.label("conflict-save", cx).as_deref(),
        Some(SAVE_RESOLUTION)
    );
    assert!(shell.tab_reaches("conflict-save", 24, cx), "enabled");
    assert_eq!(
        shell.label(("conflict-layout", 0usize), cx).as_deref(),
        Some(STANDARD_LAYOUT_NOTE)
    );
}

/// B3, real local: Enter in the Result editor is a newline and saves
/// nothing; Ctrl+Enter saves, with the edited result.
#[gpui_kit::test]
async fn ctrl_enter_saves_and_enter_is_a_newline(cx: &mut TestAppContext) {
    let (shell, root, operation) = local_shell(cx, |fixture, root| {
        fixture.conflict_locally_with_body(root, TICKET, "Mine", Some("Mine body.\n"), "Theirs")
    });
    let sheet = open_sheet(&shell, SheetSource::Local, &root, operation, cx);
    until_present(&shell, "conflict-save", cx).await;
    assert_eq!(
        shell.label("conflict-progress", cx).as_deref(),
        Some("0 of 2 chosen")
    );
    shell.click(("conflict-keep-mine", 0usize), cx);
    shell.click(("conflict-body-both", 0usize), cx);
    assert_eq!(
        shell.label("conflict-progress", cx).as_deref(),
        Some("2 of 2 chosen")
    );

    let editor = sheet
        .read_with(cx, |sheet, _| sheet.result_editor(0))
        .expect("the Result editor");
    let end = editor.read_with(cx, |editor, _| {
        let text = editor.text();
        text.find("Body of Theirs.").expect("theirs is kept too") + "Body of Theirs.".len()
    });
    editor.update(cx, |editor, cx| editor.set_cursor(end, cx));
    let handle = editor.read_with(cx, |editor, cx| editor.focus_handle(cx));
    shell.frame(cx, |window, cx| window.focus(&handle, cx));
    shell.frame(cx, |_, _| ());
    shell.press("enter", cx);
    shell.visual(cx).simulate_input("Added");
    shell.run(cx);
    assert!(resolves(&shell, cx).is_empty(), "Enter saves nothing");

    shell.keys("secondary-enter", cx);
    let sent = resolves(&shell, cx);
    assert_eq!(sent.len(), 1, "Ctrl+Enter saves");
    let (_, paths) = submitted(&request(&shell, sent[0], cx).intent);
    assert!(
        paths[0].1.contains("Body of Theirs.\nAdded"),
        "the edited result, with its newline"
    );
    until_long(&shell, "the resolution's answer", cx, |shell, cx| {
        code(shell, sent[0], cx).is_some()
    })
    .await;
    assert_eq!(code(&shell, sent[0], cx), Some(ResultCode::Ok));
}

/// B3, canned (decision 9): Save resolution sends `conflict resolve` for
/// the operation, with the read's observation and every path's token and
/// result: mine's bytes where every part is mine (R-9), the standard
/// layout otherwise. The real call is refused, as the repository holds no
/// such operation; the conflict is the shape `c4_conflict_read_canonical`
/// reads, with a second path.
#[gpui_kit::test]
async fn save_submits_every_path_with_the_observation(cx: &mut TestAppContext) {
    let (shell, root) = remote_shell(cx);
    let operation = OperationId::new();
    let conflict = canned(
        operation,
        vec![canned_path(TICKET, '1'), canned_path(OTHER, '2')],
    );
    let observation = conflict.observation.clone().unwrap();
    shell.backend.answer_next_conflict_read(conflict);
    open_sheet(&shell, SheetSource::Share, &root, operation, cx);
    until_present(&shell, "conflict-save", cx).await;
    assert_eq!(
        shell.label("conflict-progress", cx).as_deref(),
        Some("0 of 2 chosen")
    );
    shell.click(("conflict-keep-mine", 0usize), cx);
    shell.click(("conflict-keep-theirs", 1usize), cx);
    shell.click("conflict-save", cx);

    let sent = resolves(&shell, cx);
    assert_eq!(sent.len(), 1);
    let sent = request(&shell, sent[0], cx);
    let Intent::ConflictResolve {
        root: sent_root,
        operation_id,
        ..
    } = &sent.intent
    else {
        panic!("a remote conflict is resolved with `conflict resolve`");
    };
    assert_eq!(sent_root, &root);
    assert_eq!(*operation_id, operation);
    let (sent_observation, paths) = submitted(&sent.intent);
    assert_eq!(sent_observation, observation);
    assert_eq!(
        paths
            .iter()
            .map(|(token, _)| token.clone())
            .collect::<Vec<_>>(),
        [
            format!("conflict-path-v1:{}", "1".repeat(64)),
            format!("conflict-path-v1:{}", "2".repeat(64)),
        ]
    );
    assert_eq!(
        paths[0].1,
        same_body(&ticket_source(TICKET, "Local", ""), "Local"),
        "mine's bytes"
    );
    assert!(paths[1].1.contains("title: Incoming"), "theirs chosen");
    shell.until_ended(sent.id, cx).await;
}

/// R-11, real local: a local resolution presents the inspection's
/// observation, and applies; the sheet then closes.
#[gpui_kit::test]
async fn a_local_resolution_uses_the_inspections_observation(cx: &mut TestAppContext) {
    let (shell, root, operation) = local_shell(cx, |fixture, root| {
        fixture.conflict_locally(root, TICKET, "Mine", "Theirs")
    });
    let (inspection, _) = shell.fixture.read_local_conflict(&root, operation);
    open_sheet(&shell, SheetSource::Local, &root, operation, cx);
    until_present(&shell, "conflict-save", cx).await;
    shell.click(("conflict-keep-mine", 0usize), cx);
    shell.click("conflict-save", cx);

    let sent = resolves(&shell, cx);
    assert_eq!(sent.len(), 1);
    let intent = request(&shell, sent[0], cx).intent;
    assert!(
        matches!(intent, Intent::LocalContextResolve { operation_id, .. } if operation_id == operation)
    );
    assert_eq!(Some(submitted(&intent).0), inspection.observation);
    until_long(&shell, "the resolution's answer", cx, |shell, cx| {
        code(shell, sent[0], cx).is_some()
    })
    .await;
    assert_eq!(code(&shell, sent[0], cx), Some(ResultCode::Ok));
    until_long(&shell, "the sheet's closing", cx, |shell, cx| {
        !shell.present("conflict-sheet", cx)
    })
    .await;
}

fn editor_text(editor: &Entity<zorite_editor::EditorState>, cx: &mut TestAppContext) -> String {
    editor.read_with(cx, |editor, _| editor.text().to_owned())
}

/// Focuses the Result editor of path 0 and puts the caret at its end.
fn focus_result(
    shell: &Shell,
    editor: &Entity<zorite_editor::EditorState>,
    cx: &mut TestAppContext,
) {
    let end = editor.read_with(cx, |editor, _| editor.text().len());
    editor.update(cx, |editor, cx| editor.set_cursor(end, cx));
    let handle = editor.read_with(cx, |editor, cx| editor.focus_handle(cx));
    shell.frame(cx, |window, cx| window.focus(&handle, cx));
    shell.frame(cx, |_, _| ());
}

/// A sheet over a real local conflict of the title and the body, both
/// chosen, its Result editor focused.
async fn sheet_with_result(
    cx: &mut TestAppContext,
) -> (
    Shell,
    Entity<ResolveSheet>,
    Entity<zorite_editor::EditorState>,
) {
    let (shell, root, operation) = local_shell(cx, |fixture, root| {
        fixture.conflict_locally_with_body(root, TICKET, "Mine", Some("Mine body.\n"), "Theirs")
    });
    let sheet = open_sheet(&shell, SheetSource::Local, &root, operation, cx);
    until_long(&shell, "the sheet", cx, |shell, cx| {
        shell.present("conflict-save", cx)
    })
    .await;
    shell.click(("conflict-keep-mine", 0usize), cx);
    shell.click(("conflict-body-mine", 0usize), cx);
    let editor = sheet
        .read_with(cx, |sheet, _| sheet.result_editor(0))
        .expect("the Result editor");
    focus_result(&shell, &editor, cx);
    (shell, sheet, editor)
}

/// V1: undo and redo in the Result editor emit no `Changed`, and the
/// sheet read only that: Save resolution wrote the text the person had
/// undone. The sheet follows the editor's text, however it changed.
#[gpui_kit::test]
async fn save_writes_the_text_after_an_undo(cx: &mut TestAppContext) {
    let (shell, _sheet, editor) = sheet_with_result(cx).await;
    let before = editor_text(&editor, cx);
    shell.visual(cx).simulate_input("Added");
    shell.run(cx);
    assert!(editor_text(&editor, cx).contains("Added"));
    for _ in 0..10 {
        if editor_text(&editor, cx) == before {
            break;
        }
        shell.keys("ctrl-z", cx);
    }
    assert_eq!(editor_text(&editor, cx), before, "the typing is undone");

    // Held, so the answer is not waited for: what is asserted is what was
    // sent.
    let _held = shell.backend.hold_job(JobKind::LocalContextResolve);
    shell.keys("secondary-enter", cx);
    let sent = resolves(&shell, cx);
    assert_eq!(sent.len(), 1);
    let (_, paths) = submitted(&request(&shell, sent[0], cx).intent);
    assert!(!paths[0].1.contains("Added"), "the undone text is saved");
}

/// A canned conflict of the ticket's title and body, both changed by both
/// sides, under `token` and `observation`, with theirs titled `theirs`.
fn canned_body(
    operation: OperationId,
    token: char,
    observation: &str,
    theirs: &str,
) -> ConflictDto {
    let mut path = canned_path(TICKET, token);
    path.base = Some(ticket_source(TICKET, "Base", ""));
    path.local = Some(ticket_source(TICKET, "Local", ""));
    path.incoming = Some(ticket_source(TICKET, theirs, ""));
    let mut conflict = canned(operation, vec![path]);
    conflict.observation = Some(format!("conflict-v1:{}", observation.repeat(64)));
    conflict
}

/// Veditors: a landed re-read rebuilt every Result editor, so a focused
/// one lost its caret, focus and undo history. A part whose three sides
/// are as they were keeps its editor: the same entity, focused, with its
/// text and history, even when the read is of another observation and its
/// path has another token, as after `external_change`. A part whose sides
/// changed gets a new editor, showing the new Result.
#[gpui_kit::test]
async fn a_read_again_keeps_an_unchanged_result_editor(cx: &mut TestAppContext) {
    let (shell, root) = remote_shell(cx);
    let operation = OperationId::new();
    shell
        .backend
        .answer_next_conflict_read(canned_body(operation, '1', "0", "Incoming"));
    let sheet = open_sheet(&shell, SheetSource::Share, &root, operation, cx);
    until_present(&shell, "conflict-save", cx).await;
    shell.click(("conflict-keep-mine", 0usize), cx);
    shell.click(("conflict-body-mine", 0usize), cx);
    let editor = sheet
        .read_with(cx, |sheet, _| sheet.result_editor(0))
        .expect("the Result editor");
    focus_result(&shell, &editor, cx);
    let before = editor_text(&editor, cx);
    shell.visual(cx).simulate_input("Added");
    shell.run(cx);
    let typed = editor_text(&editor, cx);
    assert_ne!(typed, before);

    let read_again = |conflict: ConflictDto, cx: &mut TestAppContext| {
        shell.backend.answer_next_conflict_read(conflict);
        sheet.update(cx, |sheet, cx| sheet.read_conflict(cx));
        cx.executor().allow_parking();
    };
    // Another observation, another token, the same sides.
    read_again(canned_body(operation, '2', "3", "Incoming"), cx);
    until_long(&shell, "the read", cx, |_, cx| {
        !sheet.read_with(cx, |sheet, _| sheet.reading)
    })
    .await;
    shell.frame(cx, |_, _| ());
    assert_eq!(
        sheet.read_with(cx, |sheet, _| sheet.observation()),
        Some(format!("conflict-v1:{}", "3".repeat(64))),
        "the second read landed"
    );

    let again = sheet
        .read_with(cx, |sheet, _| sheet.result_editor(0))
        .expect("the Result editor");
    assert_eq!(again.entity_id(), editor.entity_id(), "the same editor");
    assert_eq!(editor_text(&again, cx), typed);
    let handle = again.read_with(cx, |editor, cx| editor.focus_handle(cx));
    assert!(shell.frame(cx, |window, _| handle.is_focused(window)));
    for _ in 0..10 {
        if editor_text(&again, cx) == before {
            break;
        }
        shell.keys("ctrl-z", cx);
    }
    assert_eq!(editor_text(&again, cx), before, "its history is kept");

    // Theirs changed the body again: the part is new.
    read_again(canned_body(operation, '4', "5", "Another"), cx);
    until_long(&shell, "the read", cx, |_, cx| {
        !sheet.read_with(cx, |sheet, _| sheet.reading)
    })
    .await;
    shell.frame(cx, |_, _| ());
    let rebuilt = sheet
        .read_with(cx, |sheet, _| sheet.result_editor(0))
        .expect("the Result editor");
    assert_ne!(rebuilt.entity_id(), editor.entity_id(), "a new editor");
}

/// V3: the choosers and the Result editor stayed live while Save
/// resolution was out. The request carries the choices at the click; a
/// later choice was shown and then lost as the sheet closed. While the
/// request is out, they do nothing, and the editor shows what was sent.
#[gpui_kit::test]
async fn choices_wait_while_a_save_is_out(cx: &mut TestAppContext) {
    let (shell, sheet, editor) = sheet_with_result(cx).await;
    let held = shell.backend.hold_job(JobKind::LocalContextResolve);
    shell.click("conflict-save", cx);
    held.wait_reached();
    let sent = resolves(&shell, cx);
    assert_eq!(sent.len(), 1);
    let sent_text = editor_text(&editor, cx);
    let progress = shell.label("conflict-progress", cx);

    shell.click(("conflict-keep-theirs", 0usize), cx);
    shell.click(("conflict-body-theirs", 0usize), cx);
    sheet.update(cx, |sheet, cx| {
        sheet.choose_field(0, 0, Choice::Theirs, cx);
        sheet.choose_body(0, BodyChoice::Both, cx);
    });
    shell.visual(cx).simulate_input("Late");
    shell.run(cx);
    assert_eq!(
        shell.label(("conflict-choice", 0usize), cx).as_deref(),
        Some(CHOSEN),
        "the title is as it was sent"
    );
    assert_eq!(
        sheet.read_with(cx, |sheet, _| sheet.choice_of(PartAt::Field(0))),
        Some(BodyChoice::Mine),
        "the title is still Keep mine"
    );
    assert_eq!(
        shell.label(("conflict-body-choice", 0usize), cx).as_deref(),
        Some(CHOSEN),
        "the body is as it was sent"
    );
    assert_eq!(
        sheet.read_with(cx, |sheet, _| sheet.choice_of(PartAt::Body(0))),
        Some(BodyChoice::Mine),
        "the body is still Keep mine"
    );
    assert_eq!(editor_text(&editor, cx), sent_text, "the Result is as sent");
    assert_eq!(shell.label("conflict-progress", cx), progress);

    held.release();
    until_long(&shell, "the resolution's answer", cx, |shell, cx| {
        code(shell, sent[0], cx).is_some()
    })
    .await;
}
