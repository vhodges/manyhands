---
id: 01M98VJVKMGFX0RSNTGWSW4KA1
item_id: 01M91AM5Y32PZEESZFJ7P4NAG4
created_at: 2026-12-07T18:17:19.264874244Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Task 9 checkpoint, Wave 07 Cycle 05 (vh-j4qek): amendments and the security review.

Amendments (`61f7a6c2`): the Implementation Queues RFC gains dated amendments after "The guard" (D-1) and "The approval check" (D-2), and the PRD notes under `MH-DISPATCH-003` and `MH-WORKFLOW-002` (D-3), recording the design and the owner's decisions 10 to 16; the PRD is at 0.4 with a changelog entry, its status line to be updated when the owner approves 0.4. No RFC example block changed; the two Cycle 04 tests that read the RFC pass. The Cycle document is at revision 8 (`9d0b7eba`), recording decisions 10 to 19 and the contract text they change; the design has a section "Amendments In Execution" (`d004467b`).

Security review (a fresh reviewer on the most capable model, with a probe calling the public API): 1 Critical, 3 Important, 8 Minor. The approval check, the `unsafe` block and the path folding held up. Found and fixed: a new managed document could carry a new comment's ID (Critical); `Docs/` was not judged as `docs/`; a second `author` line passed; quarantine refs would name IDs; K-14's ticket-file reads were uncounted; the short-name shape was narrower than Git's. The owner decided three questions (decisions 17 to 19): the guard refuses changes to the forges' CI configuration and Cycle 06 must keep privileged CI off the factory's branches; Manyhands' recursive comment-thread readers, which a deep reply chain could crash, are made iterative here; Cycle 07 must bound a returned pack's delta depth.

The CI check took five fix rounds to bound in time and memory (the last two by a fresh implementer on the most capable model), each re-reviewed with the probe; its verdicts stayed identical across the last three. The readers' change (`e85f599d`) was checked by a 200,000-round differential of the old and new code: identical in output, order, problems and stored rows, with deep-chain tests that aborted before and pass now.

Next: Task 10: the static gates and the fast tier, the final review on the most capable model, then review-ready. Two pre-existing slowdowns on deep threads, outside this Cycle's code, are proposed as follow-up tickets at review-ready. Ledger at `2f573202`.