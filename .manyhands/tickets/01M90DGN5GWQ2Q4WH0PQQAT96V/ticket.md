---
slug: vh-bwrpp
id: 01M90DGN5GWQ2Q4WH0PQQAT96V
title: Browse… buttons for the key file fields in Import a key
type: gap
status: done
project: manyhands
team: core
closed_at: 2026-12-04T14:54:24Z
closed_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: ticket
---
The Import a key form in Settings, Sharing & keys (shown by "Use a key I already have…") has two path fields, Private key file and Public key file (optional), that take typed text only. Add a Browse… button beside each that opens the platform's file chooser and fills the field with the chosen file's path, as Add repository's Folder field already does for a folder.

## Where

- The form: `import_form` in `src/desktop/view/settings/keys/forms.rs`; the fields `PRIVATE_FIELD` and `PUBLIC_FIELD` in `src/desktop/view/settings/keys.rs`.
- The pattern to follow: `src/desktop/view/add_repository/browse.rs`. While the chooser is open Browse… is disabled and a note says so; a dismissal leaves the field as it was; a platform failure disables Browse… for the session with a note and the field stays usable; a chosen path that is not text is refused with a note.

## Scope

- A Browse… button for each key file field, asking the chooser for one file (`files: true`, `directories: false`, `multiple: false`).
- A chosen path fills that field; a dismissal leaves it unchanged.
- The same unavailable and not-text handling as Add repository.

## Open questions for planning

- Whether choosing the private key also fills an empty Public key file field with `<private>.pub` when that file exists. Without a public key the import records no fingerprint.
- GPUI's open-file chooser takes no starting folder, and the Linux portal and macOS choosers hide dot-folders such as `~/.ssh` by default. Decide whether to accept that, add a hint, or work around it.

## Acceptance

- Desktop tests of behavior, not appearance, through the test platform's `simulate_path_prompt_response`: the chooser's options, a choice fills the right field, a dismissal leaves it, the failure and not-text notes.
- Desktop-only change: the fast tier.
- On-screen check by the owner.