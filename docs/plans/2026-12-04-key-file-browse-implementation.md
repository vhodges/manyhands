---
id: 01M90E660BDRMZXDS3RDJ0ZDYP
title: Key File Browse… Implementation Plan
manyhands_managed: true
manyhands_kind: document
---
# Key File Browse… Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

Ticket: vh-bwrpp (`01M90DGN5GWQ2Q4WH0PQQAT96V`). Status: **approved** by the owner, 2026-12-04, with the plan's addition to the design and edit E-1. Execution: native (inline), one whole-branch review at the end.

**Goal:** Give the Import a key form's Private key file and Public key file fields a Browse… button each, and fill the public field from the chosen private key's `.pub`.

**Architecture:** A new `browse` module of the keys page, modelled on `src/desktop/view/add_repository/browse.rs`: GPUI's `prompt_for_paths` for one file, the answer handled in a task spawned in the window, the `.pub` check on the background executor. The Import form draws each key file field as a row with its Browse…, one note under the two rows, and a help line.

**Tech Stack:** Rust, `gpui-kit` 0.6 (GPUI's `PathPromptOptions`, `prompt_for_paths`; the test platform's `simulate_path_prompt_response`).

**Spec:** `docs/plans/2026-12-04-key-file-browse-design.md` (managed document `01M90DW1GGRDEXTWDSQNHDDPA5`, approved 2026-12-04).

## Global Constraints

- Work in the ticket's worktree, `/home/vhodges/work/src/manyhands/.manyhands/worktrees/01M90DGN5GWQ2Q4WH0PQQAT96V`, on branch `manyhands/ticket/01M90DGN5GWQ2Q4WH0PQQAT96V`. Never rebase it.
- Desktop only. No change to the library, the CLI or `Intent::KeyImport`. No new dependency; `Cargo.lock` unchanged.
- File system lookups run off the UI thread: `cx.background_executor().spawn(...)`.
- Every handler does nothing while a dialog is open (`window.has_active_dialog(cx)`), as the page's others.
- Copy, verbatim, as constants in `src/desktop/view/settings/keys.rs`:
  - `BROWSE` = `"Browse\u{2026}"`
  - `BROWSE_PROMPT` = `"Choose"`
  - `CHOOSING` = `"Choosing a file\u{2026}"`
  - `BROWSE_UNAVAILABLE` = `"The file chooser could not be opened. Type the file's path instead."`
  - `BROWSE_NOT_TEXT` = `"The chosen file's path cannot be used as text. Type the file's path instead."`
  - `KEYS_LOCATION` = `"Keys are usually in the .ssh folder in your home folder. If the chooser hides it, show hidden files or type the folder's path."`
  - Accessible names (plan's call, so the two buttons are told apart): `BROWSE_PRIVATE` = `"Browse for the private key file"`, `BROWSE_PUBLIC` = `"Browse for the public key file"`.
- Element IDs: `key-import-private-browse`, `key-import-public-browse`, `key-import-browse-note`, `key-import-location`.
- Commands run through Devenv. Between steps run only the tests you changed, by exact name. One full build at a time; never copy a target directory.
- Test behavior, not appearance: no test for the help line, the layout or styles.
- After each commit, publish the branch from the main checkout: `devenv shell -- cargo run -q --locked --bin manyhands-cli -- item sync --repo /home/vhodges/work/src/manyhands --id 01M90DGN5GWQ2Q4WH0PQQAT96V --non-interactive --json --request-id <new ULID from id new>`.

## Plan Addition To The Design

The design says a public path "already typed or chosen is never replaced". It does not say what happens to a path the page filled itself when the person then chooses a different private key. This plan treats the page's own fill as replaceable: a new private choice sets the public field to the new key's `.pub`, or empties it when there is none, so the form never holds a mismatched pair. A path the person typed or chose stays. The owner approved it with the plan, 2026-12-04.

## Review Focus

1. Choosing another private key after the page filled the public field: the public field follows the new key, or empties, never keeping the old key's `.pub`. Task 2, rows 2 and 3.
2. A public path the person typed, or chose with its own Browse…, survives a later private choice. Task 2, rows 4 and 5.
3. A second Browse… pressed while the chooser is open opens no second chooser. Task 1, first test.
4. Browse… reached by Tab and pressed with Enter. Task 1, edit E-1.
5. A chooser answer that arrives after the Import form was hidden still fills its field, which shows when the form is shown again. Task 1, first test.

---

### Task 1: Browse… for both key file fields

**Files:**
- Create: `src/desktop/view/settings/keys/browse.rs`
- Modify: `src/desktop/view/settings/keys.rs` (copy and IDs, `mod browse;`, `KeysPage` fields, the focus list in `KeysPage::new`)
- Modify: `src/desktop/view/settings/keys/forms.rs` (`import_form`)
- Create: `src/desktop/view/settings/keys_tests/browse.rs`
- Modify: `src/desktop/view/settings/keys_tests.rs` (`#[path = "keys_tests/browse.rs"] mod browse;`)
- Modify: `src/desktop/view/keyboard_tests/settings.rs` (`sharing_and_keys_by_keyboard`, edit E-1)

**Interfaces:**
- Produces, in `keys/browse.rs`:
  - `#[derive(Clone, Copy, PartialEq, Eq, Debug)] pub(super) enum KeyFile { Private, Public }` with `fn field(self) -> &'static str` (`PRIVATE_FIELD`, `PUBLIC_FIELD`), `fn browse(self) -> &'static str` (the two Browse… IDs) and `fn name(self) -> &'static str` (`BROWSE_PRIVATE`, `BROWSE_PUBLIC`).
  - `impl KeysPage`: `pub(super) fn browse(&mut self, file: KeyFile, window: &mut Window, cx: &mut Context<Self>)`, `fn browse_disabled(&self) -> bool`, `fn chosen(&mut self, file: KeyFile, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>)`, `pub(super) fn key_file(&self, file: KeyFile, label: &'static str, cx: &mut Context<Self>) -> impl IntoElement + use<>`, `pub(super) fn browse_note(&self) -> Option<impl IntoElement + use<>>`, and, under `#[cfg(all(test, feature = "desktop-test-support"))]`, `pub(crate) fn browse_failed(&mut self, window: &mut Window, cx: &mut Context<Self>)`.
  - New `KeysPage` fields: `browsing: Option<Task<()>>`, `browse_unavailable: bool`, `browse_not_text: bool`.
- Task 2 extends `chosen` for `KeyFile::Private`.

- [ ] **Step 1: Bring main in**

In the ticket worktree: `git fetch origin && git merge origin/main`. Expected: already up to date, or a clean merge commit.

- [ ] **Step 2: Write the failing tests** in `keys_tests/browse.rs`

Test constants there: `PRIVATE_BROWSE`, `PUBLIC_BROWSE` and `BROWSE_NOTE` for the three IDs; the copy comes from `super::super`. Test helpers: `fn answer(shell: &Shell, id: &str, path: Option<PathBuf>, cx: &mut TestAppContext)` clicks `id`, answers the chooser with `path` and runs; `fn browse_failed(shell, cx)` calls `KeysPage::browse_failed` through `page(shell, cx)` and `shell.visual(cx).update`, as `add_repository_tests/support.rs` `browse_failed` does. Use the parent module's `keys`, `set`, `type_into`, `value`, `USE_EXISTING`, `IMPORT_PRIVATE`, `IMPORT_PUBLIC`.

`browse_fills_a_key_file_field_and_a_dismissal_leaves_it` (`#[gpui_kit::test]`, sync):

```rust
let shell = keys(Fixture::new(), cx);
shell.click(USE_EXISTING, cx);
let chosen = shell.fixture.home().join("no-pair");
shell.click(PRIVATE_BROWSE, cx);
shell.click(PUBLIC_BROWSE, cx); // while the chooser is open: nothing more
let answer = chosen.clone();
cx.simulate_path_prompt_response(move |options| {
    assert!(options.files && !options.directories && !options.multiple);
    assert_eq!(options.prompt.as_ref().map(|p| p.as_ref()), Some(BROWSE_PROMPT));
    Some(vec![answer])
});
shell.run(cx);
assert!(!cx.did_prompt_for_paths(), "one chooser at a time");
assert_eq!(value(&shell, IMPORT_PRIVATE, cx), chosen.to_str().unwrap());
assert_eq!(value(&shell, IMPORT_PUBLIC, cx), "");

set(&shell, IMPORT_PUBLIC, "/typed.pub", cx);
answer(&shell, PUBLIC_BROWSE, None, cx);
assert_eq!(value(&shell, IMPORT_PUBLIC, cx), "/typed.pub");

// Answered after the form was hidden: the field is filled all the same.
let late = shell.fixture.home().join("late.pub");
shell.click(PUBLIC_BROWSE, cx);
shell.click(USE_EXISTING, cx);
let answer = late.clone();
cx.simulate_path_prompt_response(move |_| Some(vec![answer]));
shell.run(cx);
shell.click(USE_EXISTING, cx);
assert_eq!(value(&shell, IMPORT_PUBLIC, cx), late.to_str().unwrap());
```

`browse_says_why_under_the_key_file_fields` (`#[gpui_kit::test]`, sync), with `note = shell.label(BROWSE_NOTE, cx)`:
- Before any Browse…: `note` is `None`.
- `shell.click(PRIVATE_BROWSE)`: `cx.did_prompt_for_paths()` and `note == Some(CHOOSING)`. Dismiss: `note` is `None`.
- On Unix only (`#[cfg(unix)]`, as `add_repository_tests/browse.rs` `create_not_text`): answer `PathBuf::from(OsStr::from_bytes(b"/keys/\xff"))`. `note == Some(BROWSE_NOT_TEXT)` and the private field is unchanged. `shell.click(PRIVATE_BROWSE)` then opens the chooser again (`cx.did_prompt_for_paths()`); dismiss it.
- `browse_failed`: `note == Some(BROWSE_UNAVAILABLE)`. Clicking each Browse… opens no chooser (`!cx.did_prompt_for_paths()`). `type_into(IMPORT_PRIVATE, "/typed")` gives `value == "/typed"`.

- [ ] **Step 3: Edit E-1, keyboard reach**

In `sharing_and_keys_by_keyboard` (`src/desktop/view/keyboard_tests/settings.rs`), after the `key-import-public` `type_into` and before `submit(&walk, "key-import-submit", cx)`: `press_by_keys(&walk, "key-import-public-browse", cx)`, assert `cx.did_prompt_for_paths()`, answer `cx.simulate_path_prompt_response(|_| None)` and run the shell. The import that follows is unchanged, since a dismissal leaves the field. E-1 adds steps and changes no existing assertion.

- [ ] **Step 4: Run the tests to see them fail**

Run: `devenv shell -- cargo test --all-features --locked --bin manyhands desktop::view::settings::keys::tests::browse::`
Expected: does not compile (no `KeysPage::browse_failed`, no Browse… IDs).

- [ ] **Step 5: Implement**

- Copy, IDs, `mod browse;` and the three fields in `keys.rs`; `PRIVATE_BROWSE` and `PUBLIC_BROWSE` go into `KeysPage::new`'s focus list right after their fields, so Tab reaches each Browse… after its field.
- `browse`: returns when `window.has_active_dialog(cx)` or `browse_disabled()`; clears `browse_not_text`; asks `cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: false, prompt: Some(BROWSE_PROMPT.into()) })`; stores the task spawned in the window in `browsing`. Map the answer as `add_repository/browse.rs` does: `Ok(Ok(Some(paths)))` is chosen, `Ok(Ok(None))` dismissed, anything else failed. The answer clears `browsing`; chosen calls `chosen`; failed sets `browse_unavailable`; then `cx.notify()`.
- `chosen`: the first path; a path whose `to_str()` is `None` sets `browse_not_text` and leaves the field; otherwise it sets `self.inputs[file.field()]` to the text.
- `browse_disabled`: `browsing.is_some() || browse_unavailable`.
- `browse_note`: `CHOOSING` while browsing, else `BROWSE_UNAVAILABLE`, else `BROWSE_NOT_TEXT`, else none; drawn as a small text line with ID `key-import-browse-note`.
- `key_file`: the field (`self.field(file.field(), label, cx)`) and its Browse… in one row, laid out as `AddRepositorySheet::folder`'s row; the button is `Button::new((file.browse(), 0usize)).label(BROWSE).disabled(self.browse_disabled())` inside `wrapped(file.browse(), file.name(), &self.focus[file.browse()], &self.scroll, button)`.
- `import_form`: the two key file fields become `key_file` rows, followed by `browse_note()` and then the help line (`text("key-import-location", KEYS_LOCATION)` in the muted extra-small style of `IMPORT_NOTE`), then the existing `IMPORT_NOTE`.
- `browse_failed`: answers as a failure would.

- [ ] **Step 6: Run the tests to see them pass**

Run: `devenv shell -- cargo test --all-features --locked --bin manyhands desktop::view::settings::keys::tests::browse::`, then `devenv shell -- cargo test --all-features --locked --bin manyhands desktop::view::keyboard_tests::settings::sharing_and_keys_by_keyboard -- --exact`.
Expected: all PASS. If a module path differs, find it with `-- --list` and filter by the test's name.

- [ ] **Step 7: Check and commit**

Run `devenv shell -- cargo clippy --all-targets --all-features --locked -- -D warnings` and `devenv shell -- cargo fmt --check`. Then commit `feat(desktop): Browse… for the key file fields (vh-bwrpp)` and publish the branch.

### Task 2: Fill the public key file from the chosen private key

**Files:**
- Modify: `src/desktop/view/settings/keys/browse.rs`
- Modify: `src/desktop/view/settings/keys.rs` (two fields)
- Modify: `src/desktop/view/settings/keys_tests/browse.rs`

**Interfaces:**
- Consumes: Task 1's `KeyFile`, `chosen`, the test helper `answer`.
- Produces: `pub(super) fn public_sibling(private: &Path) -> PathBuf`; `KeysPage` fields `public_check: Option<Task<()>>` and `public_filled: Option<String>`; `fn check_public(&mut self, private: PathBuf, window: &mut Window, cx: &mut Context<Self>)` and `fn public_checked(&mut self, public: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>)`.

- [ ] **Step 1: Write the failing tests**

`public_sibling_appends_pub` (`#[test]`): `/k/id_ed25519` gives `/k/id_ed25519.pub`, and `/k/key.pem` gives `/k/key.pem.pub` (appended, never `with_extension`).

`choosing_a_private_key_fills_its_public_key_file` (`#[gpui_kit::test]`, sync), with `let (mine, mine_pub) = shell.fixture.external_key_files("mine")`, `let (other, other_pub) = shell.fixture.external_key_files("other")` and `let lone = shell.fixture.home().join("lone")` (no `.pub`), after `shell.click(USE_EXISTING, cx)`, one row at a time in this order:

| Row | Action | Public key file afterwards |
| --- | --- | --- |
| 1 | `answer(PRIVATE_BROWSE, mine)` | `mine_pub` |
| 2 | `answer(PRIVATE_BROWSE, other)` | `other_pub` (the page's own fill follows) |
| 3 | `answer(PRIVATE_BROWSE, lone)` | `""` (the page's own fill is emptied) |
| 4 | `set(IMPORT_PUBLIC, "/typed.pub")`, then `answer(PRIVATE_BROWSE, mine)` | `"/typed.pub"` |
| 5 | `set(IMPORT_PUBLIC, "")`, `answer(PUBLIC_BROWSE, other_pub)`, then `answer(PRIVATE_BROWSE, mine)` | `other_pub` |

Each row also asserts the private field holds the path its last private answer chose.

- [ ] **Step 2: Run them to see them fail**

Run: `devenv shell -- cargo test --all-features --locked --bin manyhands desktop::view::settings::keys::tests::browse::`
Expected: does not compile (`public_sibling` missing); once it does, row 1 fails with the public field empty.

- [ ] **Step 3: Implement**

- `public_sibling`: the private path's `OsString` with `.pub` pushed on.
- `chosen` for `KeyFile::Private`, once the field is set, calls `check_public` with the chosen path. For `KeyFile::Public` it sets `public_filled` to `None`: the field is the person's now.
- `check_public`: runs `public_sibling(&private).is_file()` on `cx.background_executor()`, giving the sibling or `None`; the result goes to `public_checked` through a task spawned in the window, held in `public_check` (a newer private choice drops an older check).
- `public_checked` decides when the check answers, not before:

```rust
let current = self.text(PUBLIC_FIELD, cx);
let ours = current.is_empty() || self.public_filled.as_deref() == Some(current.as_str());
if !ours {
    return;
}
let text = public.and_then(|path| path.to_str().map(str::to_owned));
// Set the public field to `text`, or empty it, only when that changes it;
// then `self.public_filled = text`.
```

- [ ] **Step 4: Run the tests to see them pass**

Run: the Task 1 Step 6 commands again.
Expected: all PASS, Task 1's tests included (its chosen paths have no `.pub` beside them).

- [ ] **Step 5: Check and commit**

Clippy and fmt as in Task 1, then commit `feat(desktop): fill the public key file from the chosen private key (vh-bwrpp)` and publish the branch.

### Review-ready

- [ ] `git fetch origin`, then `git merge-tree --write-tree HEAD origin/main`: no conflicts. If main moved, merge it in and rerun the static gates.
- [ ] Static gates over the whole tree: `cargo check --all-features --locked`, `cargo fmt --check`, `cargo clippy --all-targets --all-features --locked -- -D warnings`.
- [ ] The fast tier from `AGENTS.md`, with `--no-fail-fast` added. If only the three known scheduler tests fail, rerun each alone by exact name and report them as known load flakes. No SSH tier: this is a desktop-only change.
- [ ] Comment on the ticket: the tests run at each checkpoint, edit E-1, and review-ready status.
- [ ] Owner's on-screen check on Linux Wayland: `devenv shell -- cargo run --locked --features desktop --bin manyhands`, then Settings, Sharing & keys, Use a key I already have…, Browse… for each field, and the `.pub` fill from `~/.ssh`.
