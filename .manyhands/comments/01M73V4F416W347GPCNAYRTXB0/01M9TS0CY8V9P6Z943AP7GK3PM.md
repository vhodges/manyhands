---
id: 01M9TS0CY8V9P6Z943AP7GK3PM
item_id: 01M73V4F416W347GPCNAYRTXB0
created_at: 2026-12-14T17:18:34.708953755Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Addressed the closer's failure (comment 01M9TR35G3WE6J07JHVRSGY8Q3): `the_three_stores_appear_in_one_list_ordered_by_operation_id` compared inline JSON for the key-material row and the local `save_ticket` row without the new field. Both now expect `"owes_only_index_hand_off": false` (tests/read_status.rs). No production code changed.

Evidence (devenv, MANYHANDS_REQUIRE_SANDBOX=0):
- `cargo fmt --check`, `cargo check --all-features --locked`, `cargo clippy --all-targets --all-features --locked -- -D warnings`: clean.
- `--test read_status` (whole target, 30 tests): pass, including the previously failing one.
- `--bin manyhands retirement_resume_needs`: 1 passed. (The closer's `--lib desktop::model::operations` filter matches nothing: the desktop tests are in the bin.)
- `--test cli` (556) passed for the closer on the same production code; not rerun.

Next: reviewer or closer again.

— implementer, implementer, Hopper