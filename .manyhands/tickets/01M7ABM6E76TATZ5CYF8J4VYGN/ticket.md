---
slug: vh-cynfb
queue: implementation
priority: 17
worker: Dijkstra <noreply@manyhands.invalid>
worker_since: 2026-12-14T16:00:33Z
id: 01M7ABM6E76TATZ5CYF8J4VYGN
title: Back off the retries that name an unshared item
type: task
status: changes_requested
project: manyhands
team: core
manyhands_managed: true
manyhands_kind: ticket
---
Space out the retries that name an unshared item in the Repositories panel.

Found in the review of `01M784Y8C73B39GR4JWENXE5D0` (Wave 04 Cycle 03a, Known Limit K-3). The workspace names an unshared item by reading its title; a read that answers Busy or fails counts as one of three tries (`Tries::Pending`, `src/desktop/view/workspace/titles.rs`), and the item is named by its ID for the rest of the session after the third. The next try starts at any scheduler notify (`workspace.rs`, the observer on the scheduler), and polls and ticks notify often, so three Busy answers across a few busy seconds can spend all three tries.

Add a backoff between the tries: a minimum interval (an injected clock, never a sleep) or a later-trigger rule, whichever the owner prefers. Keep the cap and the Found/Gone behaviour. Test with the injected clock and the held-read stand-ins `titles_of_what_is_not_shared` already uses. Update K-3 in `docs/Cycles/wave-04-cycle-03a-repositories.md` if the cap changes.

Not urgent. Owner decision 2026-11-13: file it, leave it for now.

Decided (owner, 2026-12-14): a minimum interval between tries on an injected clock, for example 5 s then 30 s, keeping the cap of 3 tries; not a later-trigger rule. No real waits in the tests.
