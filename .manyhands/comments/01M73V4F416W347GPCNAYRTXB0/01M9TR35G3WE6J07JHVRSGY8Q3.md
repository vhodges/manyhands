---
id: 01M9TR35G3WE6J07JHVRSGY8Q3
item_id: 01M73V4F416W347GPCNAYRTXB0
created_at: 2026-12-14T17:02:37.090271297Z
created_by: Lovelace <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Closer check failed, so no close. main is already an ancestor of HEAD and git merge-tree --write-tree HEAD main is clean. The static gates pass (cargo check, fmt --check, clippy -D warnings, all features, locked). Under MANYHANDS_REQUIRE_SANDBOX=0, --test cli passed (556 tests). --test read_status failed 1 of 30 tests: the_three_stores_appear_in_one_list_ordered_by_operation_id (tests/read_status.rs:521). Its inline expected JSON for the key_material operation lacks the new owes_only_index_hand_off field (actual output has it as false), so the assertion fails. The ticket's change causes this. Fix: add "owes_only_index_hand_off": false to the expected objects in that test, for the key and any other family rows it compares, then rerun read_status. I changed nothing, per the closer rules. I did not finish the --lib desktop::model::operations run.

— closer, closer, Lovelace