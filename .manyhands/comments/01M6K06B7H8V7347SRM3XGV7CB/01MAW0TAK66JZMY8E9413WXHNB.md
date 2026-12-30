---
id: 01MAW0TAK66JZMY8E9413WXHNB
item_id: 01M6K06B7H8V7347SRM3XGV7CB
created_at: 2026-12-27T15:10:01.212293305Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Start. Base 981131ac9.

Plan: (1) sync.rs gets a read of the newest proven push of a context's branch when no deletion is recorded (`pushed_context_tip_in`). (2) Closure and promotion observations read it in their registry view; for a contained context with a remote and no tracking ref, the cleanup plan's `remote_branch` is true iff that tip exists, so the preview says what the run does. (3) The runner's context step (no child ran) records that tip as the record's `remote_context_oid` when the tracking ref is absent, so the existing guard (`remote_delete_guard`, `remote_deletion_required`, `delete_exact`) deletes the branch only at that tip; a moved branch refuses as it does for a tracked one, an already-absent branch is fine. (4) Local retirement is unchanged: an absent tracking ref passes.

Acceptance and proof: guarded against a moved branch: a closure.run_tests case where the remote branch is at another OID (guard io sees the push tip, a moved delete is refused, branch kept). Cache-loss recovery row passes: the existing `c5_lifecycle_cache_loss_*` rows (exact names) plus the contained-without-tracking rows. Preview matches the run: a preview/run pair in closure observe_tests and the promotion equivalent, and the old `without_a_child_or_tracking_context_nothing_is_reserved_or_deleted` stays for never-pushed.

— implementer, Hamilton