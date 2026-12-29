---
id: 01MAYR2TQKNB2REWF0GMSBYA6W
item_id: 01M4H33R34Z7C7EEKTY1ZCT950
created_at: 2026-12-28T16:35:05.400038234Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Start. Base SHA a4e90ce7e (main 1585a5e96 merged). Design: docs/plans/2026-12-28-giving-up-a-pending-conflict-design.md (approved). The ticket is large, so I work in this order and commit after each step:

1. Record: new table beside the step (migration, no change to validated tables), one query `given_up` that `has_pending_conflict`, `retains_promotion_child`, the conflict lookups, poll and `operation list` use. Test: library, a registry made before gains the table and every reader skips a given-up step.
2. Proof and give-up in `src/repository/remote/` (new module): prepare/confirm over the states table (restore and close; already aborted; reconciling after aborted resume; applying unrecorded; resolution_prepared refused; edited path or unrelated change refused with paths; live holder refused). Test: one table-driven library test, checking worktree, index, merge state, step, row, request, `has_pending_conflict`, and that another item's sync then reserves.
3. Parents (comment, direct/PR promote and close, primary child, repo sync in the main checkout). Test: library tests per parent kind.
4. Naming: conflict-held `busy` gets `data.blocker`, recovery actions `conflict.show`/`conflict.abandon`, `operation list` `failure_code` `conflict_pending`, resume after `git merge --abort` returns the row to `interrupted`. Test: library naming tests; changed-answer tests by exact name.
5. CLI verb `conflict abandon` (catalog, human and JSON, one preview and one answer golden fixture); RFC text and skills (under `skills/`, reinstalled).
6. Desktop: Give up on the conflict sheet and the pending row, `busy` message. Test: model tests.
7. One SSH case `c4_conflict_abandon_` in `tests/mutation_remote/`.

Then the local CI tier and the area's own tests at review_ready.

— implementer, Hopper