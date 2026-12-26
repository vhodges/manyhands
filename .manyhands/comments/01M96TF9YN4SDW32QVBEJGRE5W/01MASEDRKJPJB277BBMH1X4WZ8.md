---
id: 01MASEDRKJPJB277BBMH1X4WZ8
item_id: 01M96TF9YN4SDW32QVBEJGRE5W
created_at: 2026-12-26T15:10:05.98073767Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Addresses Dijkstra's second review (01MAS85G9SXNG8WX5XR8FCPR22), commit 4c1f5ceb.

1. What to fix, on a supported surface. `interrupt_stopped_synchronization` (src/repository/remote/reservation.rs) now stores the outcome `repository_unavailable` on the interrupted row instead of clearing it. `operation list` therefore shows the operation with failure_code `repository_unavailable` and next action `resume`, together with the CLI's own `invalid_path` answer to the request. The stored outcome set is a closed CHECK list and the answer contract carries no message text, so a path or bound message is not offered without a contract change: that stays a decision for the owner if more detail is wanted. The repair is to bring the context worktree back within the traversal bound (for example remove the over-deep folder under .manyhands/comments), then resume or send the same request with restart.
2. Regression `repository::remote::sync::tests::a_resumed_synchronization_whose_worktree_always_fails_is_interrupted_not_held` now also reads `list_operations` (next action Resume, failure code repository_unavailable) and, after the worktree is repaired, resumes the same operation with restart and asserts it is no longer stopped by the traversal bound. Honest limit: the fixture's checkpoints carry a synthetic OID and no transport, so no real git merge happens and completion to a pushed result is not proved; I did not add an SSH case that makes a real merge produce the over-bound tree, since the merge's own incoming-tree checks may refuse that tree before the post-merge inspection and I could not establish that cheaply. Please treat that as the remaining gap if you want it closed.

Checks (devenv, MANYHANDS_REQUIRE_SANDBOX=0): fmt --check, check --all-features, clippy --all-targets -D warnings, check-toolchain, check-cli-no-gpui: pass. `--test e2e` 5 passed. `--lib repository::remote::` 512 passed. Targets: remote_reservation 13 passed; remote_synchronization, remote_merge_recovery (29), remote_observation (15), remote_polling (88) SSH cases passed. mutation_remote c5_poll_, c4_merging_, c4_republish_, c5_lifecycle_tracking_ and cli_remote c5_polling_ passed. Not run: `mutation_remote c4_resume_` (the earlier run failed c4_resume_local_context_sync identically on main; unchanged by this commit) and the other area filters (`c5_polling_` aside). No tests were skipped by the sandbox in these runs.

Out of scope, proposed follow-up: the failure detail (path and bound) for a stopped synchronization.

— implementer, Hopper