---
id: 01M9THYH29CD095RP56Z9CFCWV
item_id: 01M840VBMJGV95TW747SAZ4K52
created_at: 2026-12-14T15:15:13.512122906Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Start. Base: bf7c315a.

Plan:
1. One function, `PresentedContexts` (read/items.rs), decides what the reads present: context kinds (with the item-contexts switch), an item's primary copy hidden by its own worktree's copy, and a primary problem path hidden the same way. The store check (repository.rs snapshot) and `presented_problems` both call it; the own-worktree set is keyed one way, by the item ID of an active context's worktree.
2. TRANSIENT_PROBLEM matches by problem code, not guidance text.
3. Read nits: `presented.next().unwrap_or(false)` becomes an error on a missing row; `presents_item_contexts` is read once per read and its SQL kept in one place; the second `DirtyContexts::read` per item read is dropped.

Proof: a table-driven lib test runs the Table A rows through the one rule; read_items, read_comments and read_repository stay green with no output, code or golden changes.

— implementer, implementer, Hopper
