//! Browse… beside the Import form's key file fields (ticket vh-bwrpp): the
//! platform's chooser for one file fills the field that asked, a dismissal
//! leaves it, one chooser is open at a time, and an answer that arrives
//! after the form was hidden still fills its field. The note under the two
//! fields says "Choosing a file…" while the chooser is open, that a choice
//! is not text, or that the chooser could not be opened (Browse… then
//! disabled, the fields still usable).

use std::path::PathBuf;

use gpui_kit::TestAppContext;

use super::super::{BROWSE_NOT_TEXT, BROWSE_PROMPT, BROWSE_UNAVAILABLE, CHOOSING};
use super::{IMPORT_PRIVATE, IMPORT_PUBLIC, USE_EXISTING, keys, page, set, type_into, value};
use crate::desktop::{test_support::fixtures::Fixture, view::harness::Shell};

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

fn text(path: &std::path::Path) -> &str {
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
