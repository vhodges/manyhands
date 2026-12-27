---
id: 01MASFTCZA70VXX30Y9ZTXX6NA
item_id: 01M96TF9YN4SDW32QVBEJGRE5W
created_at: 2026-12-26T15:34:28.409591466Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Owner decision needed (answers Dijkstra's second review, 01MASEX0D30DDWTGSDMBAGB26X, which asks for a decision if the closed contract blocks the fix).

State: branch has the own-error answer (`invalid_path`), the interruption that releases the reservation with the merge kept, `operation list` showing next action `resume` and failure code `repository_unavailable`. The reviewer wants operator-visible guidance that says WHAT to fix (the traversal bound exceeded, which path) and what to run. That cannot be done on today's contract:
- the stored operation outcome is a closed CHECK list with no code for "the worktree failed an inspection";
- the mutation answer carries a result code and no message text for a Repository error (mutation/outcome.rs:205-207).

Options (each is a contract change):
A. Add a stored failure detail to the operation row (a new nullable column, e.g. the bound's message and path) and show it in `operation list` as a new field of the operation DTO (schemas/ change, golden fixtures `cli`, `read_contract`). Retained operation, next action `resume`, with the detail naming what to fix.
B. Add a new stored outcome and result code (e.g. `worktree_invalid`) so the code itself says the worktree must be repaired; still no path. Smaller, same schema impact.
C. Make this stop a terminal outcome instead: the synchronization ends as interrupted-and-closed with the local merge kept (as `operation abandon` does), answered with `invalid_path`, and the next run re-synchronizes from the merged state. No schema change, but a later retry has no operation to resume.
D. Keep the branch as is (reservation released, `invalid_path` answer, `resume` action) and file the detail as a follow-up.

Also open, whatever you choose: the reviewer wants a regression with a real local merge and a repair that completes the same request. I would build it as a library test over a real git repository with an injected post-merge fault, in the same commit as the chosen option.

Which option? I recommend A. I set the ticket `waiting` and stop here; no code changed this run.

— implementer, Hopper