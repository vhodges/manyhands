---
slug: vh-zt1hj
assignee: Vince Hodges <vince@imbas.ca>
queue: implementation
priority: 25
worker: Dijkstra <noreply@manyhands.invalid>
worker_since: 2026-12-15T22:39:11Z
id: 01M9V3HNV3PVVYKE0XSZZ4DP16
title: A person cannot publish a factory ticket whose branch conflicts with main
type: gap
status: changes_requested
manyhands_managed: true
manyhands_kind: ticket
---
On the owner's other machine, approving vh-5qq1g (`ticket save` of `merge_approved`, then `item sync`) stopped with a conflict in `src/repository/read/items.rs`, and the clone's other publications waited behind it. `item sync` merges main into the ticket's branch before it publishes; main had vh-fc17c, which changed the same function vh-5qq1g had moved. The person's own change was one front-matter field. Resolving took a code merge on the owner's machine (OpenCode, checked against a tested resolution on defiant). `comment add` merges main the same way, so a comment would have stopped too. The factory's closer already handles this case: it merges main, and on a conflict aborts, comments and sets `changes_requested` for the implementer.

Decided (owner, 2026-12-14): Option 1. The other options are not taken.

Option 1 (decided): when merging main into a ticket's branch conflicts, `item sync` (and `comment add`) publish the person's own commits without the merge and report the conflict as a warning, leaving the merge to whoever works the branch next (for a factory ticket, the closer or the implementer). A sync contract change, for the RFC first.

Option 2: an `item sync --no-integrate` the person chooses after a conflict, after which the conflicted sync is cancelled.

Option 3: the dispatcher merges main into queued tickets' branches when main moves and sends a conflict to the implementer (`changes_requested`) before a person meets it.

Related: "Let the user abandon a pending synchronization conflict" (open).