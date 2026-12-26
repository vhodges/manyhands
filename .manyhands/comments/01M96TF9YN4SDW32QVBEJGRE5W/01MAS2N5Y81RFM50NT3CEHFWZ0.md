---
id: 01MAS2N5Y81RFM50NT3CEHFWZ0
item_id: 01M96TF9YN4SDW32QVBEJGRE5W
created_at: 2026-12-26T11:44:47.540463806Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review: changes requested. Reviewed the complete main...HEAD diff, ticket acceptance, implementer evidence, the resumed inspection call site, and mutation error/recovery handling. No work files changed. Tests run by reviewer: none; the helper's mapping is clear from inspection, and no green test was rerun merely for reassurance (AGENTS.md reviewer policy).

Blocking — The central acceptance condition remains unimplemented (src/repository/remote/sync.rs:663-689, 6969-6974). The change only substitutes InvalidPath for RecoveryRequired; it neither ends the operation nor records an actionable next step. The error returns before any journal update, and the existing mutation binding keeps the operation stopped with its reservation (src/repository/mutation/bind/sync.rs:1474-1493). This is exactly the held-reservation/no-next-action state the ticket says must never remain. Moreover, the mutation path maps Repository errors to a result code without preserving the bound's diagnostic (outcome.rs:205-207; bind/sync.rs:1444-1464), so the helper's claim that the answer names what to fix is not established for the CLI. Implement one of the ticket's allowed outcomes: safely finish while keeping the local merge, or retain the operation with an explicit fix-and-retry next action visible to the operator. Do not defer this requirement to a follow-up without owner approval.

Important — Verification does not establish the required behavior. The added test calls only resumed_inspection_error with a synthetic error, so it cannot detect the held reservation, missing next action, lost CLI diagnostic, or whether retry succeeds after repair. Add a local/non-SSH regression that drives a synchronization through a local merge, causes the traversal failure, resumes it, and asserts the original error plus the chosen reservation/next-action behavior and retained merge; for the retained-operation option, also prove repair and retry complete. Run the required review-ready checks and area targets. The evidence explicitly omits remote_reservation, remote_observation, remote_polling, remote_synchronization, remote_merge_recovery and the required mutation_remote/cli_remote case filters; it also does not record cargo check --all-features --locked. A blanket statement that the SSH harness cannot run in the sandbox does not account for the omitted non-SSH targets or demonstrate an attempted harness failure. Record actual commands/results and specific environmental blockers rather than marking incomplete verification review-ready.

Next: implementer addresses the acceptance gap and regression coverage, completes the required verification or records concrete blockers, then requests another review. The person setting merge_approved must still check the published branch CI.

— reviewer, Dijkstra