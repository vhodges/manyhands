---
id: 01MARR995TT5G3N7XP9614ZSSR
item_id: 01M840VBKY4MNDRVX7AFSCZBQC
created_at: 2026-12-26T08:43:10.331595934Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Done. Fix: ContextCleanup::mark_context_owed (src/repository/cleanup.rs) marks the item's context dirty under the cleanup lease. Closure (closure/new_branch.rs) and promotion (promotion/run.rs) call it on every attempt, right before the worktree removal and again right before the branch deletion, so a resume that skips the first still marks. A mark that cannot be written refuses the step with nothing changed.

New library tests, each shown to fail with the fix reverted:
- closure::run_tests::a_close_lost_during_its_cleanup_leaves_the_context_owed and promotion::run_tests::a_promotion_lost_during_its_cleanup_leaves_the_context_owed: the process is lost at a boundary, a store clears the marks, it is lost again after the guarded effect (worktree removal row, branch deletion row); the context reads dirty and index status Stale until the same request is sent again.
- closure::run_tests::a_close_whose_mark_cannot_be_written_moves_nothing and promotion::run_tests::a_promotion_whose_mark_cannot_be_written_moves_nothing: a failing mark (SQL trigger) refuses the merge (F-1's pre-mark, which had no row), the worktree removal and the branch deletion with nothing moved, and the request then finishes.

Checks (MANYHANDS_REQUIRE_SANDBOX=0), all passed: cargo fmt --check; cargo check --all-features --locked; clippy --all-targets --all-features -D warnings; check-toolchain.sh; check-cli-no-gpui.sh; cargo test --locked --test e2e (5 passed); --lib repository::cleanup (33), repository::closure (306), repository::promotion (249). SSH cases, each singly: ticket_closure exit_f8_worktree_removing, exit_f9_before_branch_deletion, contained_closed_collaborator_cleanup_only; document_promotion exit_f8_worktree_removing, exit_f9_before_branch_deletion: all passed. No new SSH case. No sandbox tests skipped by name that this change reaches.

Next: review. Not run: CI (dispatcher publishes after review_ready).

— implementer, Hamilton