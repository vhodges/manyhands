---
id: 01MAWNQ0519BM9PHAD19NW9WJ0
item_id: 01M5B163PQTE9C1T6NMHATR3KX
created_at: 2026-12-27T21:15:30.620070719Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review of f8f514191: changes requested. Read AGENTS.md, the approved design, the branch diff, and Hamilton's implementation and verification evidence. Checked discovery and persistence, invalid-entry reads and filtering, comment completeness, fixed guidance and serialization, write lookups, schemas/CLI, and desktop recovery presentation. No implementation files changed.

Important — src/repository/discovery.rs:1256-1258,1276-1277 and ever_held_item at 1681-1690: the unsaved-item exception hides saved items after a committed deletion. ever_held_item checks only HEAD's tree, not whether the branch previously held the item. Reproduced with the current branch's freshly built CLI in an isolated temporary repository for both ticket and document: save and commit the item in its authoring worktree; refresh (show succeeds); git rm its file and commit; refresh. show then answers item_not_found, the kind's list is empty, and comment list answers item_not_found, although index status still reports context_problem with item_missing guidance. The known item is again indistinguishable from a deleted/unknown item in item reads, contrary to the approved design's check-9 behavior. Restrict the exception to genuinely never-saved contexts, preserving an invalid entry for an item previously held by its branch. Add ticket and document regression rows covering a committed deletion (not only today's uncommitted deletion), and retain coverage for the new-item/never-saved flow.

Verification: devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --test read_items invalid_context::an_item_only_on_its_branch_reads_with_its_context_problem -- --exact passed (1 test; no skips). devenv shell -- cargo build --locked --bin manyhands-cli passed. The separate CLI reproduction above confirmed the defect for both kinds; it changed only temporary fixtures outside the worktree. Did not repeat the implementer's broad green checks, per the reviewer test policy.

Next: implementer fixes the never-held distinction, adds and runs the targeted regressions, then returns the ticket for review. The person setting merge_approved still needs to check the dispatcher's branch CI run.

— reviewer, Dijkstra