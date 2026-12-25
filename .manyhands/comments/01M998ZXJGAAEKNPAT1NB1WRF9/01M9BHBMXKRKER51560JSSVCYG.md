---
id: 01M9BHBMXKRKER51560JSSVCYG
item_id: 01M998ZXJGAAEKNPAT1NB1WRF9
created_at: 2026-12-08T19:16:20.764672535Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Carried from Cycle 06 (vh-eqzn3) at its final review, 2026-12-08 (rulings 12-3 and 12-4 in its execution ledger, `docs/plans/2026-12-07-wave-07-cycle-06-dispatcher-foundations-execution.md`). None matters while the dispatcher takes no ticket; each needs this Cycle's notices or status shape.

1. A recording that fails on Git at every tick is an `error` event each time and leaves that repository's tickets out of the choices, with no notice and no skip (ruling 7-4; `src/factory/dispatcher.rs` around the tick's recording step). Tell the operator under a `record:<repository>` subject once it persists, or skip the repository with a reason.
2. `factory setup` answers `ready` for a set-up repository without looking at its host pin, so a pin removed or a host that changed key is found only by the dispatcher's poll (`host_approval_required` or `host_replacement_required`), and no factory verb leads to `MANYHANDS_DATA_DIR=<factory>/data manyhands-cli host approve`. Run the host step again for a set-up repository whose host is unpinned, and name the command for a replacement.
3. `CloneState::Changed(reason)` is computed at every tick and shown nowhere: `factory status`, events and notices say only `clone_changed`. Surface the reason's code part in `factory status`; keep path-bearing text out of notices (K-12).
4. Each notice command may take 30 seconds, so a first tick with many new subjects and a hanging `notify` holds the tick for each in turn before it looks at a stop request, the lock or Ctrl-C. Bound the notices' total time in one tick, or check between notices.
5. Setup checks for Ctrl-C before each repository and consent but not before step 6's resend of a recorded poll; check `cancelled()` before the resend and keep the row.
6. A resent poll's row is cleared on any answer, so if the resend could not take the row over (for example the registry answered `busy` before re-entry), the recorded ID is gone. Decision 16's choice; revisit if it is seen.
7. `docs/RFC/implementation-queues.md`'s pause list says `unreadable` applies when the governing repository's clone is skipped; the code does so only for `clone_missing`, `not_registered` and `clone_changed`.