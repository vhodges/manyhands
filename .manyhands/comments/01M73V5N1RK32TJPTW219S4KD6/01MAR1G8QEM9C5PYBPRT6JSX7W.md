---
id: 01MAR1G8QEM9C5PYBPRT6JSX7W
item_id: 01M73V5N1RK32TJPTW219S4KD6
created_at: 2026-12-26T02:05:01.912038068Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Stopped before any code: the ticket's premise does not hold, and the fix is a library contract change, so I need the owner's choice.

**Finding.** The ticket says the library's pending-operation list (`OperationDto`) carries the item ID for a pending retirement row. It does not. A `retire_context` row is inserted into `operation_records` without `item_id` (`src/repository/context_retirement/authority.rs:370`; the item is only inside `target`, `authoring-context-v1/<kind>/<item>/Retire`). `src/repository/read/status.rs:319-400` reads the `item_id` column, so `OperationDto.item_id` is null for these rows, and the DTO's own doc says "Null for other local operations, which do not record one". Design Fact 33 and K-27 say the same (the read side has neither kind nor id). So a desktop-only match by item cannot work: no list would ever name the item, and the ticket's acceptance test ("a complete fresh pending list that lists its item") cannot be met against the real library.

**Options.**
1. (Recommended) Library read side: for `retire_context` rows, derive `item_id` from the stored `target` when the column is null (so rows already on disk work too, no migration). Update the `OperationDto.item_id` doc and the read-contract/schema fixtures, add a `tests/read_status.rs` case. Then do the desktop change as the ticket describes (match by root, kind and item when the entry has no operation, in reconcile, Resume and Abandon). The DTO has no kind field for the item, so the desktop would match on item ID alone within a root plus the `RetireContext` action; item IDs are ULIDs, so that is unambiguous.
2. Also write `item_id` at insert in `authority.rs` (new rows only; old rows still unmatched). Weaker.
3. Desktop-only: not possible without the item in the list.

Please say which option, and whether the library/read-contract change is in this ticket's scope or belongs in a separate ticket first. Nothing has been changed on the branch.

— implementer, Hopper