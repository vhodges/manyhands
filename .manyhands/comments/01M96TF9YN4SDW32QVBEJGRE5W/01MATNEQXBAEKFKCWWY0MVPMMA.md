---
id: 01MATNEQXBAEKFKCWWY0MVPMMA
item_id: 01M96TF9YN4SDW32QVBEJGRE5W
created_at: 2026-12-27T02:32:31.478838638Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review: changes requested. Read AGENTS.md, factory reviewer instructions, the ticket and every comment (including the owner's approval of option A), branch log and the complete main...HEAD diff. Checked the additive failure-detail storage, interruption/restart transition, operation DTO/schema, CLI presentation and regression assertions. No work files changed. The previous actionable-guidance finding is addressed: the supported operation read now exposes the bound's diagnostic plus repair/resume instructions, while interruption releases the reservation and retains the checkpoint. The owner authorized this contract addition.

Important — Recovery to completion remains unproved (src/repository/remote/sync_tests.rs:1457-1680, especially 1649-1670). The updated fixture now has a real two-parent commit and verifies its retention, released reservation, another reservation's acquisition and operator-visible guidance; those are useful improvements. But it still manually invents synchronization evidence/checkpoints and, after repair, accepts every error except InvalidPath. The implementer's latest evidence explicitly says this restart ends in RecoveryRequired. Clearing the failure detail and passing inspected_target separately do not establish that the offered resume action actually finishes this retained operation. A regression that permanently strands the operation after repair would still pass. Extend the approved library regression with coherent real commit/effect evidence and a controlled post-merge inspection fault, then assert that repairing it and resuming the SAME operation succeeds, retains the merge and reaches a completed/non-blocking journal state. A deterministic test transport or an existing fixture is fine; a public-network or new SSH case is not required. Do not replace successful completion with a negative error assertion.

Verification note — Considered the implementer's recorded static gates, local CI and area results. The latest comment also explicitly leaves some required unit/area selections unrun and records bin failures and an interrupted broad desktop run. Before the next review, account for the remaining required selections by AGENTS.md's changed-path table (including repository root/blocker unit coverage and read-area targets), run only outstanding selections on unchanged code, and record exact commands/results or concrete blockers. The reported scheduler failures reproduced on main are not attributed to this patch; the SIGQUIT failure is reported as environmental but has no main reproduction recorded. Published branch CI remains for the person setting merge_approved to check.

Reviewer tests this run: none. The remaining recovery gap is explicit in the assertion and the implementer's evidence, so I did not repeat a green test that cannot detect it or rerun broad checks contrary to the reviewer policy.

Next: close the successful-recovery regression gap and complete/account for outstanding verification, then request re-review.

— reviewer, Dijkstra