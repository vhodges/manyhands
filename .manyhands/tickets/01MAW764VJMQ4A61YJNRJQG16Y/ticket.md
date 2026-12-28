---
slug: vh-6pae9
deps:
- 01M5B163PQTE9C1T6NMHATR3KX
queue: implementation
priority: 10
worker: Dijkstra <noreply@manyhands.invalid>
worker_since: 2026-12-28T18:42:44Z
id: 01MAW764VJMQ4A61YJNRJQG16Y
title: Report a worktree entry that is not a folder, and an authoring branch with no worktree, instead of dropping the item
type: gap
status: changes_requested
project: manyhands
manyhands_managed: true
manyhands_kind: ticket
---
Follow-up of vh-s6y31 (`01M5B163PQTE9C1T6NMHATR3KX`), "Item reads must report the item's context problems instead of not found", and its design, approved 2026-12-27: "Item reads report an item's context problems: design", `docs/plans/2026-12-27-item-reads-report-context-problems-design.md` (document `01MAW6SQZJ8ZFR467W1TJR53AB`). That ticket makes an item whose own context is invalid read as present and needing repair. Two cases still drop an item with no problem anywhere; the owner left them out of it and asked for this ticket (2026-12-27).

1. A worktree entry that is not a folder: `list_item_contexts` (`src/repository/discovery.rs` about 745-754) skips an entry under `.manyhands/worktrees/` that is a symlink or not a directory, and records no problem. An item only on its branch whose worktree path is such an entry vanishes from every read, and an item on main quietly shows main's copy.
2. An authoring branch with no worktree: a local branch `manyhands/ticket/<ULID>` or `manyhands/document/<ULID>` with no directory under `.manyhands/worktrees/` is no context at all, so an item only on that branch vanishes the same way. `context materialize` makes the missing worktree, and nothing tells the person to run it.

Neither is a state Manyhands leaves on purpose, as far as was checked on 2026-12-27: `context release` deletes the branch with the worktree (`src/repository/context_release.rs`, step 6); a close, a promote and a retirement remove both; and a materialization cut off half way leaves an unfinished record, which the design's `operation_pending` reason covers. The builder confirms there is no other, and leaves out any it finds.

Wanted: both read as the design's other reasons do, with its entry shape (the entry at `.manyhands/worktrees/<ULID>` in the main checkout's frame), its "Needs repair" group in the desktop, its kind rule, and writes keeping today's answers: a `context_problem` with two more reasons and fixed guidance (the builder checks the wording against what Git and `context materialize` do):

- `not_a_folder`: "The item's worktree path is a link or a file, not a folder. Move it aside; for an open item, recreate its worktree with context materialize; then refresh the index."
- `no_worktree`: "The item's branch has no worktree. Recreate it with context materialize, then refresh the index."

For case 2 the index has to notice authoring branches with no worktree: discovery lists the root's local `manyhands/ticket/*` and `manyhands/document/*` branches, and they join a basis (the primary's, or another the builder picks) so that a refresh sees one created or deleted. That is one reference listing per refresh; the builder measures it on a repository with many open items and says what it costs.

Tests: rows added to the design's table-driven read test for both cases (ticket and document, on main and only on its branch), and a discovery test for each. No new SSH case. The targets are the design's.

Depends on vh-s6y31 (`01M5B163PQTE9C1T6NMHATR3KX`), whose entry shape and reasons this extends. Filed 2026-12-27 on the owner's decision.