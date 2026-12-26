---
id: 01MAS2B3B7WQKFZQE14VRR3H13
item_id: 01M96TF9YN4SDW32QVBEJGRE5W
created_at: 2026-12-26T11:38:55.570816905Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Work done on commit "fix: answer a resumed inspection that always fails with its own error".

Change (src/repository/remote/sync.rs): the inspection a resumed synchronization makes (the `initial` inspection) used to turn any error after a LocalPrepared/LocalFastForwarded/Push* checkpoint into RecoveryRequired. New `resumed_inspection_error` keeps that, except for `InvalidPath` (the traversal bound's own error, which fails identically on every resume): that is answered as itself (`invalid_path`, naming the bound), and the same request goes on once the worktree is fixed.

Tests: new unit test `a_resumed_inspection_that_always_fails_is_answered_with_its_own_error` (passes). Local CI tier: fmt, clippy -D warnings, check-toolchain, check-cli-no-gpui all green; `cargo test --locked --test e2e` 5 passed (MANYHANDS_REQUIRE_SANDBOX=0). Area: `--lib repository::remote::` 510 passed.
Not run: the `mutation_remote`/`cli_remote` SSH case filters for src/repository/remote/ (c5_poll_, c4_merging_, c4_republish_, c4_resume_, c5_lifecycle_tracking_, c5_polling_) and the remote_* integration targets; SSH harness cannot run in this sandbox. Please run them outside the factory.

Limits, stated plainly: not reproduced end to end (no test drives a full resume through a worktree past the bound); only the mapping is tested. The change fixes the misleading `recovery_required` answer. It does not itself end the operation or add a recorded next action: the operation still holds its reservation until the worktree is fixed and the request is resubmitted (or `operation abandon`). If the owner wants the operation to end with its local merge kept, that is a further behavior choice for a follow-up.

— implementer, Hamilton