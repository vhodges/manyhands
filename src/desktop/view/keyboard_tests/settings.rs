//! One command per settings page, by keyboard alone: add an existing
//! repository by typing its path (in the Add repository sheet the
//! toolbar's `+` opens, Wave 04 Cycle 05a E-5), add a remote, generate a
//! key, and
//! check a host to its typed failure (no desktop test reaches a network,
//! ruling R11); and every key action of Sharing & keys (Wave 04 Cycle 04,
//! P19).

use gpui_kit::{ElementId, TestAppContext};
use manyhands::results::{Outcome, ResultCode};

use super::Walk;
use crate::desktop::{
    services::requests::{Intent, Lane, RequestState},
    test_support::fixtures::{Fixture, identity, remote_names},
    view::{
        harness::{Shell, key},
        settings::{PAGES, Shown},
        workspace::Region,
    },
};

/// `secondary-,`, then Tab to the page list's entry `ix` and Enter: the
/// page is shown, with focus on its entry.
fn open_page(walk: &Walk, ix: usize, cx: &mut TestAppContext) {
    walk.keys("secondary-,", cx);
    walk.on(("settings-page", 0usize), Region::Content, cx);
    if ix > 0 {
        walk.tab_to("tab", ("settings-page", ix), cx);
        walk.enter(cx);
    }
    assert_eq!(walk.settings_shown(cx), Shown::Settings(PAGES[ix]));
    walk.on(("settings-page", ix), Region::Content, cx);
}

/// Tab to the page's `submit` control and press it.
fn submit(walk: &Walk, id: &'static str, cx: &mut TestAppContext) {
    walk.tab_to("tab", id, cx);
    walk.on(id, Region::Content, cx);
    walk.enter(cx);
}

/// A window over the repository `a`, selected by keyboard.
fn selected(fixture: Fixture, cx: &mut TestAppContext) -> Walk {
    let a = fixture.create_repository("a");
    fixture.refresh(&a);
    let walk = Walk::over(Shell::open(fixture, cx), a);
    walk.select_a_repository(cx);
    walk
}

/// The Add repository sheet: the toolbar's `+` reached by Tab and pressed
/// with Enter, the path of an existing repository typed into Add, Add
/// pressed, and the preview confirmed by Enter registers it. The sheet
/// closes and focus is back on `+` (E-5; G1, G7).
#[gpui_kit::test]
async fn add_an_existing_repository_by_keyboard(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let fixture = Fixture::new();
    let plain = fixture.plain_repository("plain", Some(identity()));
    let walk = Walk::over(Shell::open(fixture, cx), plain.clone());
    walk.keys("secondary-1", cx);
    walk.tab_to("tab", PLUS, cx);
    walk.on(PLUS, Region::Repositories, cx);
    walk.enter(cx);
    assert!(walk.shell.present("add-sheet", cx), "+ opened the sheet");
    walk.on("add-path", Region::Content, cx);
    walk.type_into("add-path", plain.to_str().unwrap(), Region::Content, cx);
    submit(&walk, "add-submit", cx);
    assert!(walk.shell.present("confirm-ok", cx));
    walk.keys("enter", cx);
    let ended = walk
        .ended(|intent| matches!(intent, Intent::RepoEnable { .. }), cx)
        .await;
    assert_eq!(ended, Some((Outcome::Success, ResultCode::Ok)));
    let wanted = plain.clone();
    walk.shell
        .until(cx, move |operations| {
            operations.requests().iter().any(|request| {
                request.lane == Lane::Background
                    && matches!(&request.intent, Intent::IndexRefresh { root } if *root == wanted)
                    && matches!(request.state, RequestState::Finished(..))
            })
        })
        .await;
    let listed = walk.shell.fixture.service().list_repositories().unwrap();
    assert!(listed.items.iter().any(|item| item.root == key(&plain)));
    assert!(
        !walk.shell.present("add-sheet", cx),
        "the success closed the sheet"
    );
    walk.on(PLUS, Region::Repositories, cx);
}

/// The Repositories toolbar's `+` (`ToolbarButton::AddRepository`).
const PLUS: &str = "add-repository-button";

/// Remotes: the repository chosen by its Manage on the Repositories page,
/// then a name and a URL typed under Sharing, Add pressed: the remote is
/// added to the chosen repository (R-15).
#[gpui_kit::test]
async fn add_a_remote_by_keyboard(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let fixture = Fixture::new();
    let a = fixture.create_repository("a");
    fixture.refresh(&a);
    let walk = Walk::over(Shell::open(fixture, cx), a);
    open_page(&walk, 0, cx);
    let manage = ("managed-choose", 0usize);
    walk.tab_to("tab", manage, cx);
    walk.on(manage, Region::Content, cx);
    walk.enter(cx);
    walk.type_into("remote-add-name", "backup", Region::Content, cx);
    walk.type_into(
        "remote-add-url",
        "ssh://git@example.invalid/team/backup.git",
        Region::Content,
        cx,
    );
    submit(&walk, "remote-add-submit", cx);
    let ended = walk
        .ended(|intent| matches!(intent, Intent::RemoteAdd { .. }), cx)
        .await;
    assert_eq!(ended, Some((Outcome::Success, ResultCode::Ok)));
    assert!(remote_names(&walk.a).contains(&"backup".to_owned()));
    walk.region(Region::Content, cx);
}

/// Sharing & keys: Make a new key pressed, a label typed and Generate
/// pressed, with no passphrase: the key is generated and listed.
#[gpui_kit::test]
async fn generate_a_key_by_keyboard(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let walk = selected(Fixture::new(), cx);
    open_page(&walk, 1, cx);
    press_by_keys(&walk, "keys-make", cx);
    walk.type_into("key-generate-label", "keyboard", Region::Content, cx);
    submit(&walk, "key-generate-submit", cx);
    let ended = walk
        .ended(|intent| matches!(intent, Intent::KeyGenerate { .. }), cx)
        .await;
    assert_eq!(ended, Some((Outcome::Success, ResultCode::Ok)));
    walk.until_drawn(("key-label", 0usize), cx).await;
    assert_eq!(
        walk.shell.label(("key-label", 0usize), cx).as_deref(),
        Some("keyboard")
    );
    walk.region(Region::Content, cx);
}

/// Tab to the control `id` and press Enter, as a keyboard does.
fn press_by_keys(walk: &Walk, id: impl Into<ElementId>, cx: &mut TestAppContext) {
    let id = id.into();
    walk.tab_to("tab", id.clone(), cx);
    walk.on(id, Region::Content, cx);
    walk.enter(cx);
}

/// P19 (fact 45; Part H; design C2): every key action of Sharing & keys by
/// keys alone. Space on a key's radio puts it in use, and Enter on Stop
/// using this key takes it out; Make a new key shows the Generate form, and
/// a key is generated; Use a key I already have… shows the Import form, and
/// a key is imported; the trash removes the imported key from Manyhands,
/// its files kept; Delete key file… opens its confirmation, and Enter
/// deletes the file; Copy public key copies exactly the public key text.
#[gpui_kit::test]
async fn sharing_and_keys_by_keyboard(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let fixture = Fixture::new();
    let one = fixture.generate_key("one");
    let two = fixture.generate_key("two");
    let a = fixture.create_repository("a");
    let (private, public) = fixture.external_key_files("mine");
    let walk = Walk::over(Shell::open(fixture, cx), a);
    open_page(&walk, 1, cx);
    walk.until_drawn(("key-radio", 1usize), cx).await;

    // Choose a key: Space on its radio.
    walk.tab_to("tab", ("key-radio", 1usize), cx);
    walk.on(("key-radio", 1usize), Region::Content, cx);
    walk.shell.press("space", cx);
    let ended = walk
        .ended(
            |intent| matches!(intent, Intent::KeySelect { id } if *id == two),
            cx,
        )
        .await;
    assert_eq!(ended, Some((Outcome::Success, ResultCode::Ok)), "chosen");
    walk.until_drawn(("key-selected", 1usize), cx).await;

    // Stop using it.
    press_by_keys(&walk, "keys-stop", cx);
    let ended = walk
        .ended(|intent| matches!(intent, Intent::KeyClear), cx)
        .await;
    assert_eq!(ended, Some((Outcome::Success, ResultCode::Ok)), "stopped");

    // Make a new key, and generate.
    press_by_keys(&walk, "keys-make", cx);
    walk.type_into("key-generate-label", "keyboard", Region::Content, cx);
    submit(&walk, "key-generate-submit", cx);
    let ended = walk
        .ended(|intent| matches!(intent, Intent::KeyGenerate { .. }), cx)
        .await;
    assert_eq!(ended, Some((Outcome::Success, ResultCode::Ok)), "generated");
    walk.until_drawn(("key-label", 2usize), cx).await;

    // Use a key I already have…, and import.
    press_by_keys(&walk, "keys-use-existing", cx);
    walk.type_into("key-import-label", "mine", Region::Content, cx);
    walk.type_into(
        "key-import-private",
        private.to_str().unwrap(),
        Region::Content,
        cx,
    );
    // One Tab from a key file field reaches its Browse….
    walk.keys("tab", cx);
    walk.on("key-import-private-browse", Region::Content, cx);
    walk.type_into(
        "key-import-public",
        public.to_str().unwrap(),
        Region::Content,
        cx,
    );
    // Browse… after its field opens the chooser; a dismissal leaves it.
    walk.keys("tab", cx);
    walk.on("key-import-public-browse", Region::Content, cx);
    press_by_keys(&walk, "key-import-public-browse", cx);
    assert!(cx.did_prompt_for_paths(), "Browse… opened the chooser");
    cx.simulate_path_prompt_response(|_| None);
    walk.shell.run(cx);
    submit(&walk, "key-import-submit", cx);
    let ended = walk
        .ended(|intent| matches!(intent, Intent::KeyImport { .. }), cx)
        .await;
    assert_eq!(ended, Some((Outcome::Success, ResultCode::Ok)), "imported");
    walk.until_drawn(("key-label", 3usize), cx).await;

    // Remove the imported key from Manyhands: its files stay.
    press_by_keys(&walk, ("key-remove", 3usize), cx);
    let ended = walk
        .ended(|intent| matches!(intent, Intent::KeyRemove { .. }), cx)
        .await;
    assert_eq!(ended, Some((Outcome::Success, ResultCode::Ok)), "removed");
    assert!(private.exists() && public.exists(), "the files stay");

    // Delete key file… of `one`, through its confirmation.
    walk.until_drawn(("key-label", 2usize), cx).await;
    press_by_keys(&walk, ("key-delete-file", 0usize), cx);
    assert!(walk.shell.present("confirm-ok", cx), "the confirmation");
    walk.keys("enter", cx);
    let ended = walk
        .ended(
            |intent| matches!(intent, Intent::KeyDelete { id } if *id == one),
            cx,
        )
        .await;
    assert_eq!(ended, Some((Outcome::Success, ResultCode::Ok)), "deleted");

    // Copy public key of `two`, now the first row.
    walk.shell
        .until_drawn(cx, "two is first", |shell, cx| {
            shell.label(("key-label", 0usize), cx).as_deref() == Some("two")
        })
        .await;
    let wanted = walk
        .shell
        .fixture
        .service()
        .public_key_text(two)
        .unwrap()
        .public_key;
    cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("before".to_owned()));
    press_by_keys(&walk, ("key-copy", 0usize), cx);
    walk.until_drawn("keys-copied", cx).await;
    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied.as_deref(), Some(wanted.as_str()), "the public key");
    walk.region(Region::Content, cx);
}

/// Hosts: Check host on a repository that publishes over SSH, pressed by
/// Enter, ends in its typed failure: no transport here.
#[gpui_kit::test]
async fn check_a_host_by_keyboard(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let fixture = Fixture::new();
    let a = fixture.create_repository("a");
    fixture.publish_over_ssh(&a);
    fixture.refresh(&a);
    let walk = Walk::over(Shell::open(fixture, cx), a);
    walk.select_a_repository(cx);
    open_page(&walk, 1, cx);
    submit(&walk, "hosts-check", cx);
    walk.until_drawn("hosts-observation-code", cx).await;
    let code = walk.shell.label("hosts-observation-code", cx).unwrap();
    assert_ne!(code, ResultCode::Ok.as_str());
    walk.region(Region::Content, cx);
}

/// Checking for updates: the interval, Check now and the switch are each
/// reached by Tab, show focus on screen, and are operated by the keyboard
/// alone. The interval opens with Enter, Down moves and Enter picks; Check
/// now is Enter; the switch is Space. Each sends its request on the user
/// lane (D6 contract 9, E-2).
#[gpui_kit::test]
async fn checking_for_updates_by_keyboard(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let fixture = Fixture::new();
    let a = fixture.create_repository("a");
    fixture.publish_over_ssh(&a);
    fixture.refresh(&a);
    let shell = Shell::open(fixture, cx);
    let services = shell
        .workspace
        .read_with(cx, |workspace, _| workspace.services().clone());
    let root = key(&a);
    services.scheduler().update(cx, |scheduler, cx| {
        scheduler.schedule_mut().add(
            root,
            crate::desktop::view::settings::polling_support::policy(),
            None,
        );
        cx.notify();
    });
    let walk = Walk::over(shell, a.clone());
    walk.select_a_repository(cx);
    open_page(&walk, 2, cx);
    walk.until_drawn(("polling-name", 0usize), cx).await;

    let sent = |pick: fn(&Intent) -> bool, cx: &mut TestAppContext| {
        walk.shell.requests(cx, |request| {
            request.lane == Lane::User && pick(&request.intent)
        })
    };
    // The interval: Enter opens it, Down moves to Every 10 minutes, Enter
    // picks it.
    walk.tab_to("tab", ("polling-interval", 0usize), cx);
    walk.on(("polling-interval", 0usize), Region::Content, cx);
    walk.enter(cx);
    walk.keys("down", cx);
    walk.enter(cx);
    walk.until_drawn(("polling-interval", 0usize), cx).await;
    let picked = sent(
        |intent| {
            matches!(
                intent,
                Intent::PollConfigure {
                    interval_seconds: 600,
                    ..
                }
            )
        },
        cx,
    );
    assert_eq!(picked.len(), 1, "Every 10 minutes");

    // Check now: Enter.
    walk.tab_to("tab", ("polling-check", 0usize), cx);
    walk.on(("polling-check", 0usize), Region::Content, cx);
    walk.enter(cx);
    assert_eq!(sent(|i| matches!(i, Intent::PollOnce { .. }), cx).len(), 1);

    // The switch: Space turns it off, which pauses.
    walk.tab_to("tab", ("polling-switch", 0usize), cx);
    walk.on(("polling-switch", 0usize), Region::Content, cx);
    walk.shell.press("space", cx);
    assert_eq!(sent(|i| matches!(i, Intent::PollPause { .. }), cx).len(), 1);
    walk.region(Region::Content, cx);
}
