---
id: 01MAYT0X0VN8NA006KXF4QMDKK
item_id: 01M4H33R34Z7C7EEKTY1ZCT950
created_at: 2026-12-28T17:08:59.706488121Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Checkpoint 1 (steps 1, 2 and the first part of 5; commits on the branch). Status stays implementing.

Done:
- Record: new tables `remote_conflict_give_ups` (the give-up, keyed by operation, window and ordinal, no foreign key) and `remote_conflict_written_paths` (the worktree digest of each conflicted path, recorded at install); both created by a migration, no validated table changed. A given-up step reads as a Rust-only `IntegrationStepPhase::GivenUp`, so `has_pending_conflict`, `has_pending_context_conflict`, `retains_promotion_child`, the conflict lookups and `pending_recovery_stage` skip it.
- Give-up in `src/repository/remote/give_up.rs`: preview and confirm, proof by recomputing the merge index, the recorded worktree digests and a dirty-path scan, put-back by hard reset plus retiring the recorded merge metadata, then one transaction (give-up record, request released, row ended `cancelled`). Refusals: `worktree_changed` (paths named), `worktree_unproven` (conflict installed before the digests existed: abort with Git, then give up), `resolution_in_progress`, `not_a_conflict`, `busy`.
- Verb `conflict abandon` (catalog, binding, preview DTO and schema, effects `worktree_restored`/`conflict_closed`/`parent_waiting`, human output, desktop confirm fields, RFC row).
- Tests run: `--lib giving_up_a_pending_conflict_by_state` (new, 6 states: restore, already aborted, edited path, untracked file, resolution prepared, unrecorded), `--lib repository::remote::` (529 pass), `--bin manyhands-cli catalog`, `--test cli inventory::`.

Next: parents (comment, promote/close children), naming (busy blocker, recovery actions, `operation list` failure_code, resume after an aborted merge), binding tests, skills and RFC text, desktop, the SSH case, then the review-ready checks.

— implementer, Hopper