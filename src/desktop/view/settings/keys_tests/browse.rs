//! Browse… beside the Import form's key file fields (ticket vh-bwrpp): the
//! platform's chooser for one file fills the field that asked, a dismissal
//! leaves it, one chooser is open at a time, and an answer that arrives
//! after the form was hidden still fills its field. The note under the two
//! fields says "Choosing a file…" while the chooser is open, that a choice
//! is not text, or that the chooser could not be opened (Browse… then
//! disabled, the fields still usable). A private key chosen by Browse…
//! fills the public field with its `.pub` when that file exists, unless the
//! person typed or chose a public key; a public path the page filled itself
//! follows the next private choice, and empties when the person types the
//! private path. Each Browse… tells a screen reader which file it chooses.

use std::path::{Path, PathBuf};

use gpui_kit::{Role, TestAppContext, test::TestWindowExt};

#[cfg(unix)]
use super::super::BROWSE_NOT_TEXT;
use super::super::{
    BROWSE_PRIVATE, BROWSE_PROMPT, BROWSE_PUBLIC, BROWSE_UNAVAILABLE, CHOOSING,
    browse::public_sibling,
};
use super::{
    IMPORT_LABEL, IMPORT_PRIVATE, IMPORT_PUBLIC, USE_EXISTING, keys, of, page, set, type_into,
    value,
};
use crate::desktop::{
    services::requests::Intent, test_support::fixtures::Fixture, view::harness::Shell,
};

const PRIVATE_BROWSE: &str = "key-import-private-browse";
const PUBLIC_BROWSE: &str = "key-import-public-browse";
const BROWSE_NOTE: &str = "key-import-browse-note";

/// Presses the Browse… `id` and answers its chooser with `path`, or
/// dismisses it.
fn answer(shell: &Shell, id: &'static str, path: Option<PathBuf>, cx: &mut TestAppContext) {
    shell.click(id, cx);
    assert!(cx.did_prompt_for_paths(), "{id} opened the chooser");
    cx.simulate_path_prompt_response(move |_| path.map(|path| vec![path]));
    shell.run(cx);
}

/// The platform's chooser failed (Browse… is then unavailable).
fn browse_failed(shell: &Shell, cx: &mut TestAppContext) {
    let page = page(shell, cx);
    shell
        .visual(cx)
        .update(|window, cx| page.update(cx, |page, cx| page.browse_failed(window, cx)));
    shell.run(cx);
}

fn note(shell: &Shell, cx: &mut TestAppContext) -> Option<String> {
    shell.label(BROWSE_NOTE, cx)
}

fn text(path: &Path) -> &str {
    path.to_str().unwrap()
}

/// Browse… asks for one file. A choice fills the field that asked; a
/// second Browse… while the chooser is open asks nothing more; a dismissal
/// leaves the field as it was; an answer after the form was hidden fills
/// its field all the same.
#[gpui_kit::test]
fn browse_fills_a_key_file_field_and_a_dismissal_leaves_it(cx: &mut TestAppContext) {
    let shell = keys(Fixture::new(), cx);
    shell.click(USE_EXISTING, cx);
    let chosen = shell.fixture.home().join("no-pair");
    shell.click(PRIVATE_BROWSE, cx);
    // While the chooser is open: nothing more.
    shell.click(PUBLIC_BROWSE, cx);
    let answer_path = chosen.clone();
    cx.simulate_path_prompt_response(move |options| {
        assert!(options.files && !options.directories && !options.multiple);
        assert_eq!(
            options.prompt.as_ref().map(|p| p.as_ref()),
            Some(BROWSE_PROMPT)
        );
        Some(vec![answer_path])
    });
    shell.run(cx);
    assert!(!cx.did_prompt_for_paths(), "one chooser at a time");
    assert_eq!(value(&shell, IMPORT_PRIVATE, cx), text(&chosen));
    assert_eq!(value(&shell, IMPORT_PUBLIC, cx), "");

    set(&shell, IMPORT_PUBLIC, "/typed.pub", cx);
    answer(&shell, PUBLIC_BROWSE, None, cx);
    assert_eq!(value(&shell, IMPORT_PUBLIC, cx), "/typed.pub");

    // Answered after the form was hidden: the field is filled all the same.
    let late = shell.fixture.home().join("late.pub");
    shell.click(PUBLIC_BROWSE, cx);
    shell.click(USE_EXISTING, cx);
    assert!(
        !shell.present(PUBLIC_BROWSE, cx),
        "the Import form is hidden"
    );
    let answer_path = late.clone();
    cx.simulate_path_prompt_response(move |_| Some(vec![answer_path]));
    shell.run(cx);
    shell.click(USE_EXISTING, cx);
    assert_eq!(value(&shell, IMPORT_PUBLIC, cx), text(&late));
}

/// The note under the key file fields: none at first, "Choosing a file…"
/// while the chooser is open, none after a dismissal; a choice that is not
/// text says so and leaves the field, Browse… still enabled; once the
/// chooser failed, the note says so, neither Browse… opens a chooser, and
/// the fields still take typing.
#[gpui_kit::test]
fn browse_says_why_under_the_key_file_fields(cx: &mut TestAppContext) {
    let shell = keys(Fixture::new(), cx);
    shell.click(USE_EXISTING, cx);
    assert_eq!(note(&shell, cx), None, "no note before Browse…");

    shell.click(PRIVATE_BROWSE, cx);
    assert!(cx.did_prompt_for_paths());
    assert_eq!(note(&shell, cx).as_deref(), Some(CHOOSING));
    cx.simulate_path_prompt_response(|_| None);
    shell.run(cx);
    assert_eq!(note(&shell, cx), None, "no note after a dismissal");

    #[cfg(unix)]
    {
        use std::{ffi::OsStr, os::unix::ffi::OsStrExt};

        set(&shell, IMPORT_PRIVATE, "/typed/by/hand", cx);
        let chosen = PathBuf::from(OsStr::from_bytes(b"/keys/\xff"));
        answer(&shell, PRIVATE_BROWSE, Some(chosen), cx);
        assert_eq!(note(&shell, cx).as_deref(), Some(BROWSE_NOT_TEXT));
        assert_eq!(value(&shell, IMPORT_PRIVATE, cx), "/typed/by/hand");
        // Browse… is still enabled.
        answer(&shell, PRIVATE_BROWSE, None, cx);
        assert_eq!(note(&shell, cx), None);
    }

    browse_failed(&shell, cx);
    assert_eq!(note(&shell, cx).as_deref(), Some(BROWSE_UNAVAILABLE));
    shell.click(PRIVATE_BROWSE, cx);
    shell.click(PUBLIC_BROWSE, cx);
    assert!(!cx.did_prompt_for_paths(), "Browse… is disabled");
    set(&shell, IMPORT_PRIVATE, "", cx);
    type_into(&shell, IMPORT_PRIVATE, "/typed", cx);
    assert_eq!(value(&shell, IMPORT_PRIVATE, cx), "/typed");
}

/// The public key's path is the private key's with `.pub` appended, as
/// `ssh-keygen` names the pair: never its extension replaced.
#[test]
fn public_sibling_appends_pub() {
    for (private, public) in [
        ("/k/id_ed25519", "/k/id_ed25519.pub"),
        ("/k/key.pem", "/k/key.pem.pub"),
    ] {
        assert_eq!(public_sibling(Path::new(private)), Path::new(public));
    }
}

/// A row of the `.pub` fill's table: its name, what it does, and the
/// private and public fields afterwards.
type FillRow<'a> = (&'a str, &'a dyn Fn(&mut TestAppContext), &'a Path, &'a str);

/// A private key chosen by Browse… fills the public field with its `.pub`
/// when that file exists. A path the page filled follows the next private
/// choice, or empties when that key has no `.pub`; a public path the
/// person typed, or chose with its own Browse…, stays.
#[gpui_kit::test]
fn choosing_a_private_key_fills_its_public_key_file(cx: &mut TestAppContext) {
    let shell = keys(Fixture::new(), cx);
    let (mine, mine_pub) = shell.fixture.external_key_files("mine");
    let (other, other_pub) = shell.fixture.external_key_files("other");
    let lone = shell.fixture.home().join("lone");
    shell.click(USE_EXISTING, cx);

    let rows: [FillRow; 7] = [
        (
            "1: a private key with its .pub",
            &|cx| answer(&shell, PRIVATE_BROWSE, Some(mine.clone()), cx),
            &mine,
            text(&mine_pub),
        ),
        (
            "2: another private key, the page's fill follows",
            &|cx| answer(&shell, PRIVATE_BROWSE, Some(other.clone()), cx),
            &other,
            text(&other_pub),
        ),
        (
            "3: a private key with no .pub, the page's fill empties",
            &|cx| answer(&shell, PRIVATE_BROWSE, Some(lone.clone()), cx),
            &lone,
            "",
        ),
        (
            "3b: typing the private path empties the page's fill",
            &|cx| {
                answer(&shell, PRIVATE_BROWSE, Some(mine.clone()), cx);
                set(&shell, IMPORT_PRIVATE, "", cx);
                type_into(&shell, IMPORT_PRIVATE, "/typed/key", cx);
            },
            Path::new("/typed/key"),
            "",
        ),
        (
            "4: a typed public path stays",
            &|cx| {
                set(&shell, IMPORT_PUBLIC, "/typed.pub", cx);
                answer(&shell, PRIVATE_BROWSE, Some(mine.clone()), cx);
            },
            &mine,
            "/typed.pub",
        ),
        (
            "5: a chosen public path stays",
            &|cx| {
                set(&shell, IMPORT_PUBLIC, "", cx);
                answer(&shell, PUBLIC_BROWSE, Some(other_pub.clone()), cx);
                answer(&shell, PRIVATE_BROWSE, Some(mine.clone()), cx);
            },
            &mine,
            text(&other_pub),
        ),
        (
            "6: a public path typed over the page's fill stays",
            &|cx| {
                set(&shell, IMPORT_PUBLIC, "", cx);
                answer(&shell, PRIVATE_BROWSE, Some(mine.clone()), cx);
                assert_eq!(value(&shell, IMPORT_PUBLIC, cx), text(&mine_pub));
                set(&shell, IMPORT_PUBLIC, "/typed.pub", cx);
                answer(&shell, PRIVATE_BROWSE, Some(other.clone()), cx);
            },
            &other,
            "/typed.pub",
        ),
    ];
    for (row, act, private, public) in rows {
        act(cx);
        assert_eq!(value(&shell, IMPORT_PRIVATE, cx), text(private), "{row}");
        assert_eq!(value(&shell, IMPORT_PUBLIC, cx), public, "{row}");
    }
}

/// Submitting the Import form ends what Browse… left on it: the "cannot be
/// used as text" note goes, and the path the page filled is forgotten, so
/// the same path typed into the fresh form is not emptied with the private
/// path.
#[gpui_kit::test]
async fn submitting_the_import_form_ends_its_browse_state(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let shell = keys(Fixture::new(), cx);
    let (mine, mine_pub) = shell.fixture.external_key_files("mine");
    shell.click(USE_EXISTING, cx);
    set(&shell, IMPORT_LABEL, "mine", cx);
    answer(&shell, PRIVATE_BROWSE, Some(mine), cx);
    assert_eq!(value(&shell, IMPORT_PUBLIC, cx), text(&mine_pub));
    #[cfg(unix)]
    {
        use std::{ffi::OsStr, os::unix::ffi::OsStrExt};

        let odd = PathBuf::from(OsStr::from_bytes(b"/keys/\xff"));
        answer(&shell, PUBLIC_BROWSE, Some(odd), cx);
        assert_eq!(note(&shell, cx).as_deref(), Some(BROWSE_NOT_TEXT));
    }

    shell.click("key-import-submit", cx);
    let import = of(&shell, cx, |intent| {
        matches!(intent, Intent::KeyImport { .. })
    })[0];
    shell.until_ended(import, cx).await;
    assert_eq!(note(&shell, cx), None, "the note ends with the submit");

    // The page's fill was forgotten: the same path typed over the fresh
    // form's empty field is the person's, and typing the private path
    // leaves it.
    set(&shell, IMPORT_PUBLIC, text(&mine_pub), cx);
    type_into(&shell, IMPORT_PRIVATE, "/typed/key", cx);
    assert_eq!(value(&shell, IMPORT_PUBLIC, cx), text(&mine_pub));
}

/// Each Browse… is a button whose accessible name says which file it
/// chooses, so a screen reader tells the two apart.
#[gpui_kit::test]
fn each_browse_names_the_file_it_chooses(cx: &mut TestAppContext) {
    let shell = keys(Fixture::new(), cx);
    shell.click(USE_EXISTING, cx);
    for (id, name) in [
        (PRIVATE_BROWSE, BROWSE_PRIVATE),
        (PUBLIC_BROWSE, BROWSE_PUBLIC),
    ] {
        let found = shell.frame(cx, |window, _| {
            window
                .try_find((id, 0usize))
                .map(|button| (button.role(), button.label().map(str::to_owned)))
        });
        assert_eq!(
            found,
            Some((Some(Role::Button), Some(name.to_owned()))),
            "{id}"
        );
    }
}
