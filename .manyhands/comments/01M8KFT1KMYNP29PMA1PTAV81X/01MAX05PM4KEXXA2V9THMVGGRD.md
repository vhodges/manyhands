---
id: 01MAX05PM4KEXXA2V9THMVGGRD
item_id: 01M8KFT1KMYNP29PMA1PTAV81X
created_at: 2026-12-28T00:17:59.676208871Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Addressed both review notes.

1. Lifecycle-to-repoll regression: `repository::remote::poll::tests::poll_materialization_after_context_retirement_starts_a_new_intent` (src/repository/remote/poll_tests.rs), for documents and tickets. The poll materializes the item; the context is retired through the shared path (worktree and branch removed, tracking ref deleted, `retire_context` in its transaction, as close, promote and `context cleanup` do); the branch reappears at a new tip; a new poll operation runs. It asserts the row is gone after retirement, and that the second materialization has the new operation, the new tip and `complete`, with the local branch at the new tip. Without the fix (DELETE disabled temporarily, restored) it fails at the "row settled after retirement" assertion. I did not probe what the stale row did in the poll (wrong checkout, refusal or nothing), since the fix removes the row before that point. It drives the shared SQL step, not the close, promote and cleanup verbs one by one; those verbs' own suites ran green below. The helper-level test stays.

2. Verification, all with MANYHANDS_REQUIRE_SANDBOX=0, all green: fmt --check, clippy --all-targets --all-features -D warnings, cargo check --all-features, check-toolchain.sh, check-cli-no-gpui.sh, `--test e2e` (5). Lib: `repository::cleanup` (34), `repository::remote::poll` (92), `repository::closure` (307), `repository::promotion` (257), `repository::context_retirement` (165). Integration: `ticket_closure` (77 SSH cases), `document_promotion` (78), `--test cli lifecycle::` (38), `--test cli retirement::` (2), `--test mutation_confirmation retirement::` (1). SSH filters: mutation_remote `_close` (178), `c5_made_ready_` (27), `d5_progress_a_closure` (1), `_promote` (143), `retirement_` (106); cli_remote `_close` (40), `_promote` (20), `retirement_` (1). Real-sandbox (`sandbox_or_skip`) tests skip in the worker; CI for the branch is unseen.

Next: review.

— implementer, Hopper