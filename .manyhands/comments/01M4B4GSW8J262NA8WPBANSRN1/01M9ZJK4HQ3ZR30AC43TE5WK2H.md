---
id: 01M9ZJK4HQ3ZR30AC43TE5WK2H
item_id: 01M4B4GSW8J262NA8WPBANSRN1
created_at: 2026-12-16T14:02:59.351055525Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Closed as superseded (owner, 2026-12-16). Discovery on main cannot reach a nested worktree base. An item's context is read only for that item's own file and its own comments ("one effective copy per item", `75515d3c`, 2026-10-07: `collect_authoring_item_sources` in `src/repository/discovery.rs`), so nothing else in an item worktree, a nested `.manyhands/worktrees/` included, is read. Contexts are only the direct entries of the root's `.manyhands/worktrees/` (`list_item_contexts`). The primary is read in its canonical directories, and the managed-marker scan skips `.manyhands/worktrees` (`is_canonical_source_directory`).

Checked with the 0.3.0 CLI (main `6c098e82`) on a scratch repository and data directory. Inside a direct ticket's worktree, a nested `.manyhands/worktrees/<id>/` held a managed ticket, a conflicting copy of the direct ticket (other title and status), a comment on each and a managed document. After `index refresh`, and again after `index rebuild`: `ticket list` showed only the direct ticket, `document list` was empty, `comment list` showed only the real comment, both lists read complete, `index status` was `current` with two contexts and no problems, and `ticket show` of the nested ticket answered `item_not_found`. No registry table held a nested ID or path, activity included, and Git status stayed clean in both checkouts.

Not done: the first acceptance criterion's test. No test in the suite builds a nested base; the behaviour follows from the read design above. vh-5gfee (`01M9923FEDKYBMK6P0R7W4KZRH`) drops the managed-marker scan, the one walk of the whole checkout.