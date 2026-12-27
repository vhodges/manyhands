---
slug: vh-hrbr4
queue: implementation
priority: 10
worker: Dijkstra <noreply@manyhands.invalid>
worker_since: 2026-12-27T16:58:17Z
id: 01M8KFT1KMYNP29PMA1PTAV81X
title: Close, promote and context cleanup leave the poll's materialization record for the item
type: gap
status: changes_requested
project: manyhands
manyhands_managed: true
manyhands_kind: ticket
---
Found in vh-ssepw (Wave 06 Cycle 05, execution Ruling 15-8, test edit E-52). The poll records each item it checks out from the remote in `remote_poll_materializations`, keyed by repository, kind and item. Only context retirement deletes that row (`src/repository/context_retirement/execution.rs` about 408, `run.rs` about 1041). A ticket close, a document promote and a `context cleanup` end the item's context and leave the row behind. This was already so for close and promote before Cycle 05.

A later poll that finds the item's branch on the remote again with nothing local takes up the old row in its all-absent restart (`src/repository/remote/poll.rs` about 681): it keeps the original operation, owner and target rather than starting a new intent from the tip it now sees. Whether that gives a wrong checkout, a refusal or nothing visible has not been tested.

To do: reproduce it in a library test (the poll checks out an item; the item is closed, promoted or cleaned up; its remote branch appears again at a new tip; poll again). Then make close, promote and cleanup settle the row as retirement does. No new SSH case.

Owner decision, 2026-12-27: a ticket close, a document promote and a `context cleanup` settle the item's `remote_poll_materializations` row as context retirement does, so that a later poll that finds the item's branch on the remote again does not take up the old row.