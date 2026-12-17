---
id: 01M90DW1GGRDEXTWDSQNHDDPA5
title: 'Design: Browse… For The Key File Fields'
manyhands_managed: true
manyhands_kind: document
---
# Design: Browse… For The Key File Fields

Ticket: vh-bwrpp (`01M90DGN5GWQ2Q4WH0PQQAT96V`). Status: **approved** by the owner, 2026-12-04. Size: a small change, desktop only.

## Intent

The Import a key form (Settings, Sharing & keys, "Use a key I already have…") has two path fields, Private key file and Public key file (optional), that take typed text only. Typing a key's path is slow and easy to get wrong. Give each field a Browse… button that opens the platform's file chooser, as Add repository's Folder field already does.

## Goals

- A Browse… button beside each key file field that asks the chooser for one file and fills that field with the chosen path.
- Choosing the private key fills an empty Public key file field with the private key's path plus `.pub` when that file exists (owner decision). An import without a public key records no fingerprint, which is easy to miss.
- A line of help that says where keys usually are, because the choosers hide `~/.ssh` (owner decision).

## Non-goals

- No change to the library, the CLI or the import request: the form sends the same `Intent::KeyImport`.
- No check of the chosen file's contents in the form. The import's own validation stays the authority.
- No `.pub` fill from a typed private path; only Browse… fills the public field (my call: typing is already deliberate, and filling on every edit would fight the person).
- No Browse… on the Generate form, which has no path fields.

## Constraints

- GPUI's `PathPromptOptions` takes no starting folder, and the Linux portal and macOS choosers hide dot-folders by default.
- Desktop code depends on `gpui-kit` only. No new dependency.
- File system lookups run off the UI thread, as elsewhere in the desktop.
- Desktop tests test behavior, not appearance (`AGENTS.md`).

## Approaches

1. **GPUI's chooser with a help line.** Picked by the owner. Cheap, the same chooser and handling as Add repository, and the test platform drives it.
2. **A second chooser library (`rfd`) that opens in `~/.ssh`.** Shows the keys at once, but adds a dependency and a second chooser that the tests cannot drive.
3. **GPUI's chooser with no help line.** Cheapest, but leaves people at a chooser that hides `~/.ssh`.

## Behavior

- Each key file field gets Browse… beside it, laid out as Add repository's Folder row: the field, then the button. The IDs are `key-import-private-browse` and `key-import-public-browse`. Each has a focus handle in the page's focus map, so Tab reaches it after its field.
- Browse… asks `prompt_for_paths` for one file: `files: true`, `directories: false`, `multiple: false`, `prompt: "Choose"`.
- One chooser at a time: while it is open both Browse… buttons are disabled and a note under the two fields says "Choosing a file…".
- A chosen path fills the field whose Browse… asked. A dismissal leaves it as it was.
- A chosen path that is not valid text leaves the field as it was and shows the note "The chosen file's path cannot be used as text. Type the file's path instead." until the next Browse… or a submit of the form, which also forgets the path the page filled and drops a `.pub` look-up still pending.
- If the chooser cannot open, both Browse… buttons are disabled for the page's life and the note says "The file chooser could not be opened. Type the file's path instead." The fields stay usable.
- The `.pub` fill: when Browse… for the private key chooses a path, the page checks off the UI thread whether that path with `.pub` appended is a file. It appends, as `ssh-keygen` names the pair, so `id_ed25519` gives `id_ed25519.pub` and `key.pem` gives `key.pem.pub`. If it is a file, and the Public key file field is still empty when the check answers, that path fills it. A public path already typed or chosen is never replaced.
- An answer that arrives after the form was hidden still fills its field (my call): the import fields keep their text while hidden, as today, so the person finds it when they show the form again.
- The help line, under the two fields and above the existing import note: "Keys are usually in the .ssh folder in your home folder. If the chooser hides it, show hidden files or type the folder's path."

## Tests

Desktop tests beside the keys page's tests (`src/desktop/view/settings/keys_tests/`), answering the chooser with `simulate_path_prompt_response`:

1. Browse… for the private key: the chooser's options; a choice fills the private field and, with the `.pub` file on disk and the public field empty, the public field; a dismissal leaves both fields as they were.
2. The `.pub` fill, as one table: no `.pub` file; the public field already filled; Browse… for the public key. Each leaves the other field as it was.
3. The notes: a chooser failure, through a test-only hook as `AddRepositorySheet::browse_failed` has, disables both buttons with its note while the fields still take typing; and, on Unix, a path that is not UTF-8 shows the not-text note.

No test for the help line or the layout. Verification: the static gates, the fast tier (a desktop-only change), and an on-screen check by the owner on Linux Wayland.

## Left to the builder

- Whether the browse state lives in the keys page or in a small helper shared with Add repository. Sharing is fine if it stays small; Add repository's notes say "folder" and these say "file".
- The test names, and where the test-only failure hook sits.
