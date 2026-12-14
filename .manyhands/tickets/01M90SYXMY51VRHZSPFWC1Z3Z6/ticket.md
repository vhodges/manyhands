---
slug: vh-755g0
queue: implementation
priority: 18
worker: Lovelace <noreply@manyhands.invalid>
worker_since: 2026-12-14T17:08:14Z
id: 01M90SYXMY51VRHZSPFWC1Z3Z6
title: 'Deferred minor findings from vh-bwrpp''s review: key file Browse… tests and polish'
type: task
status: merge_approved
project: manyhands
team: core
manyhands_managed: true
manyhands_kind: ticket
---
Follow-up to vh-bwrpp (`01M90DGN5GWQ2Q4WH0PQQAT96V`, closed 2026-12-04, merged as 23d2e71), which added Browse… and the `.pub` fill to the Import a key form. Its whole-branch review found six minor issues that were deferred. None is a defect a person hits in normal use; the two Important findings were fixed before the merge.

## Findings

1. Test gap, `choosing_a_private_key_fills_its_public_key_file` (`src/desktop/view/settings/keys_tests/browse.rs`): rows 4 and 5 start with `public_filled` already `None`, so no row checks that a public path the person types over a page fill survives the next private choice. A wrong check such as `ours = current.is_empty() || self.public_filled.is_some()` passes every row. Add a row: page fill, then `set(IMPORT_PUBLIC, "/typed.pub")`, then a private Browse… to another key; the typed path must stay.

2. Test gap: no test separates "decided when the `.pub` look-up answers" (`KeysPage::public_checked`, `src/desktop/view/settings/keys/browse.rs`) from "decided when the key is chosen". The code is right; every row would also pass with a choice-time snapshot. Hard to stage with `run_until_parked`: it needs a way to hold the background look-up open while the public field is edited.

3. Behavior: `submit_import` (`src/desktop/view/settings/keys/commands.rs`) empties the fields but leaves the browse state. The "cannot be used as text" note can stay under the emptied form, `public_filled` stays set, and a `.pub` look-up still pending can fill the fresh form's public field. Reset `browse_not_text`, `public_filled` and `public_check` there, as Add repository's `clear` resets its not-text flag. The design says the note stays "until the next Browse…", so decide whether a submit should end it too.

4. Test gap, edit E-1 in `sharing_and_keys_by_keyboard` (`src/desktop/view/keyboard_tests/settings.rs`): `press_by_keys` Tabs until it reaches `key-import-public-browse`, so it passes wherever the button sits in the Tab order. The design says Tab reaches each Browse… right after its field: assert that one Tab from `key-import-public` lands on `key-import-public-browse` (and the same for the private field).

5. Appearance, for an on-screen look: the note under the key file fields (`browse_note`) and the help line (`key-import-location` in `import_form`, `src/desktop/view/settings/keys/forms.rs`) draw through `render::text`, which sets `text_sm` inside the `text_xs` wrapper, so they are larger than `IMPORT_NOTE` beside them. The page's existing `keys-use-existing-reason` line has the same pattern. Decide on the size; no test (appearance).

6. Doc nit: the module doc of `src/desktop/view/settings/keys_tests.rs` says the key rows and forms are tested in `rows` and `forms`; it does not mention `browse`.

## Acceptance

- Items 1, 2 (if a deterministic way to stage it is found), 4 and 6 are done, or each is recorded as not worth doing with the reason.

- Item 3 is decided and, if changed, has a test.

- Item 5 is decided by the owner on screen.

- Desktop-only: the fast tier from `AGENTS.md`.

Decided (owner, 2026-12-14): item 3, yes: a submit ends the browse state (`submit_import` also resets `browse_not_text`, `public_filled` and `public_check`), with a test, and the design's "until the next Browse…" is amended to say so. Item 5: use `text_xs`, as `IMPORT_NOTE` does, with no test; the owner looks at it on screen after the merge.
