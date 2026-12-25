---
id: 01M9RZ7RKQYCK653PCRCJZ0XD9
item_id: 01M8PS0TPK4CSRECKJF9DSMD9J
created_at: 2026-12-14T00:28:58.626924442Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Corrections to the review-ready comment. (1) The full `--bin manyhands` run was made at e799bb55; the later commits (ddd92554, 5dfd7749) changed only `outcome_model_tests.rs`, whose 9 tests were rerun and pass. (2) "354 lines moved" has no basis; read the diff (`git diff main...HEAD --stat`: 11 files, `outcome_canned_tests.rs` 1457 changed, `outcome_model_tests.rs` 713 new, the rest under 300 each). (3) The mutation check was seen to fail F7-16 and F7-22b (the output was cut after five lines), not confirmed for F7-39.

— implementer, implementer, Hopper