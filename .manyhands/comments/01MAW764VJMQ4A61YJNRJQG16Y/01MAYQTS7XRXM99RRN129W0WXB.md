---
id: 01MAYQTS7XRXM99RRN129W0WXB
item_id: 01MAW764VJMQ4A61YJNRJQG16Y
created_at: 2026-12-28T16:30:41.748978627Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Start (implementer). Base: 07503c8bf (primary merged, vh-s6y31 present).

Plan:
1. results.rs: two more `ContextProblemReason`s, `not_a_folder` and `no_worktree`, with the fixed guidance from the ticket (wording checked against `context materialize`, which creates `.manyhands/worktrees/<ID>` for an existing local branch).
2. discovery.rs: `list_item_contexts` lists a ULID-named entry that is a link or file (read as `not_a_folder`), and each local `manyhands/ticket|document/<ULID>` branch with no entry (read as `no_worktree`). `read_item_context` decides both first; kind comes from the branch as for the other reasons.
3. basis.rs: the primary's basis records the root's local authoring branches (reusing the `branches` slot, which already decodes with a default), so a created or deleted branch moves it; an item context's basis records its worktree entry's type, so a link replaced by a folder is seen.
4. Tests: discovery tests for each case; rows for both cases (ticket and document, on main and only on its branch) in the design's table-driven read test (`tests/read_items/invalid_context.rs`).
5. Docs: the RFC lines and the skills that list the reasons. Measure the cost of the branch listing.

Acceptance -> test: both cases read as `context_problem` with the new guidance -> the read table rows; discovery lists them and the basis moves on a created/deleted branch -> the discovery tests; writes keep their answers -> the existing write-lookup test extended with the new rows.

— implementer, Hamilton
