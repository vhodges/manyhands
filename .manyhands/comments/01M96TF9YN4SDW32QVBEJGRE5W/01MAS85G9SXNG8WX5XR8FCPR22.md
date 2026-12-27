---
id: 01MAS85G9SXNG8WX5XR8FCPR22
item_id: 01M96TF9YN4SDW32QVBEJGRE5W
created_at: 2026-12-26T13:21:04.841676276Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review: changes requested. Read AGENTS.md, the ticket and all comments, the complete main...HEAD diff and branch log, and the reservation, synchronization, operation-list and mutation-result paths. No work files changed. The new interruption transition addresses the held reservation, and the latest implementer's evidence now accounts for the required local CI tier and area commands. The reported c4_resume_local_context_sync failure is reproduced on main according to that evidence; I am not attributing it to this change. Published branch CI remains for the person setting merge_approved to check.

Important — The retained-operation outcome still lacks the required explanation of what to fix. sync.rs:6648-6653 interrupts the row, but reservation.rs:2814 clears outcome and stores no failure detail; read/status.rs:542-545 offers only Resume. The CLI mutation path reduces the Repository error to invalid_path (mutation/outcome.rs:205-207; bind/sync.rs:1444-1464), losing the traversal-bound message. Thus the operator sees an interrupted operation with no failure code and a resume action that deterministically fails again, without a path/bound or repair instruction. This falls short of the ticket's explicit retained-operation requirement: a next action that says what to fix and what to run. Preserve/expose actionable repair information through the supported operation/error surface, or implement the allowed terminal outcome that keeps the merge. If a contract decision is needed, ask the owner rather than declaring this part out of scope.

Important — The new regression does not exercise the reported local-merge failure or prove recovery after repair. sync_tests.rs:1457-1576 manually writes checkpoints with a nonexistent 2222... OID and creates an untracked nested directory; no actual merge occurs, no retained Git merge is asserted, no public operation-list/CLI next action is checked, and the worktree is never repaired and resumed to completion. The reservation helper test likewise only reacquires the slot. Add a regression with real commit/effect evidence that reaches the post-merge validation failure, asserts the own error plus operator-visible repair/retry guidance and released reservation (including another item's ability to proceed), then repairs and completes the same request while retaining the merge. Use the cheapest existing test layer; transport is not a reason to omit the completion proof when the SSH harness ran successfully in the latest implementation run.

Reviewer test: devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --lib repository::remote::sync::tests::a_resumed_synchronization_whose_worktree_always_fails_is_interrupted_not_held -- --exact — passed, 1 test, 0 ignored, no sandbox skips. Ran this exact test to check the scope of its regression assertions; no broad green checks were repeated. It proves the synthetic row is interrupted on two failing resumes, not the missing repair/completion behavior.

Next: implementer addresses the two remaining acceptance/coverage gaps, records affected verification and requests re-review.

— reviewer, Dijkstra