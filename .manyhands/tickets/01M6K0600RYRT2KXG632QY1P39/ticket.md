---
slug: vh-ymjt9
queue: implementation
priority: 20
worker: Dijkstra <noreply@manyhands.invalid>
worker_since: 2026-12-30T23:53:01Z
id: 01M6K0600RYRT2KXG632QY1P39
title: Advance tracking after a push when fetch and push endpoints differ
type: gap
status: changes_requested
project: manyhands
team: core
manyhands_managed: true
manyhands_kind: ticket
---
C5 decision 29 moves a pushed ref's tracking ref forward after a verified push only when Fetch and Push are one endpoint and the ref exists. Since vh-km5zg the primary is the exception: its push also creates a missing tracking ref (shared endpoints) or writes its published marker (split endpoints), and a primary push that cannot take the repository lease fails `recovery_required` until the same request is sent again.

What is left: with split endpoints the primary's tracking ref never moves on a push, so after `document promote` or `repo sync` the next `ticket close --prepare` or `document promote --prepare` is refused `primary_ahead_of_remote` (or `primary_missing`) until `poll once`. A context's first push makes no tracking ref, so that item's close or promote prepares `history_unknown` until `poll once` (decision 35). A context push with split endpoints or a held lease leaves its tracking ref behind. And an advance can fail a fetch that runs beside it.

Found by Wave 03 C5 (ticket 01M4CC0VMXTNXNH78C11DYXS8H). Evidence then: `docs/RFC/cli-contract.md`, "C5 evidence and known limits", follow-up list; and `docs/plans/2026-10-31-wave-03-cli-05-completion-and-polling-execution.md` (C5 execution ledger).

## What changed since it was filed

Rechecked on 2026-12-30 against main 56d59d7c3.

vh-km5zg (commits d1a909a58, 7434e36d4, 9a76078df, 2026-12-26) changed `advance_tracking` (`src/repository/remote/sync.rs:9957-10030`). A primary push with no tracking ref creates it (`sync.rs:10000-10013`). With split endpoints a primary push writes `refs/manyhands/published/<remote>/<branch>` (`sync.rs:9899-9906, 9985-9997`). A lease not taken within 250 ms fails a primary's synchronization `RecoveryRequired` and leaves a context's tracking as it is (`sync.rs:9971-9978`). So the primary's first-fetch case with shared endpoints, and its silent lease skip, are gone. The published marker is read only as publication evidence (`sync.rs:4598-4619`), never by a prepare, so it does not help the close.

The RFC's known limit (`docs/RFC/cli-contract.md:2268-2271`) and the C5 design (`docs/plans/2026-10-31-wave-03-cli-05-completion-and-polling-design.md:669-673, 686-689, 969`) still say that a push never creates a tracking ref and that a held lease skips the move for every push.

## Evidence

- Both prepares compare the local primary with `refs/remotes/<remote>/<primary>` only (`src/repository/promotion/observe.rs:906-939`). The close adds `primary_missing` and, in direct mode, `primary_ahead_of_remote` from it (`src/repository/closure/observe.rs:1127-1148`), as the promote prepare does (`promotion/observe.rs:1114-1135`). Neither prepare fetches.
- A context with no tracking ref and publication evidence prepares `history_unknown` (`closure/observe.rs:1302-1307, 1496-1503`; `promotion/observe.rs:944-977`).
- A pull-request close's `closure.publication` reads the ticket branch's tracking ref, so a stale or missing one reads `pending` (`src/repository/read/items.rs:2148-2185`).
- A context ref left behind adds no other prepare blocker: `context_behind` needs the tracking tip not to be an ancestor (`promotion/observe.rs:930-933`). Comment publication and item sync fetch first.
- The race with a fetch: a fetch captures each tracking ref's old value before its download and outside the lease (`src/repository/transport/remote.rs:797-817, 867`), then takes the lease (`remote.rs:926-939`), fails if a value changed (`remote.rs:985-996`) and writes with `reference_matching` against it (`remote.rs:1004, 1207-1221`), through a forced refspec (`src/repository/remote/refs.rs:87-89`). The advance takes the same lease (`sync.rs:9971`; 250 ms, `src/repository/coordination.rs:14`) and writes with `reference_matching` against the value it read (`sync.rs:10022-10028`). So an advance between a fetch's capture and its write fails that fetch, and a fetch whose advertisement predates the push writes the older tip back.
- Decision 29's four guard rows: `c5_lifecycle_tracking_split_endpoints`, `c5_lifecycle_tracking_moved_past_before_the_update`, `c5_lifecycle_tracking_moved_beside_before_the_update` and `c5_lifecycle_tracking_fenced_at_verification` (`tests/mutation_remote/c5_lifecycle.rs:151-165, 3432-3575`).
- Rows that pin today's behaviour: `c5_lifecycle_tracking_split_endpoints` (tracking unchanged); `c5_lifecycle_tracking_item_sync` (`c5_lifecycle.rs:3243`, no ref made); `c5_lifecycle_tracking_published_untracked_context_is_unknown` (`c5_lifecycle.rs:3270`) and `c5_polling_a_published_untracked_context_names_the_poll` (`tests/cli_remote/polling.rs:1355`), both `history_unknown` until a poll; and the library's `a_published_primary_is_remembered_whatever_the_endpoints` and `a_primary_publication_that_cannot_be_recorded_fails_and_is_recorded_on_the_next_pass` (`src/repository/remote/sync_tests.rs:1320, 1336`). No row runs promote-then-close with split endpoints, and none holds the lease against the advance.

## Expected

Where decision 29 leaves tracking behind today (split endpoints, and a ref that does not exist yet), move it from a fetch-side read of the pushed ref: an exact fetch of that ref from the Fetch endpoint (`fetch_exact`, `src/repository/transport/remote.rs:230-273`), so that tracking only ever holds what Fetch advertises and is written by the fetch's own compare-and-swap. With split endpoints it moves once Fetch serves the pushed commit or a descendant, and otherwise stays, with the answer naming `poll once` as today. A context's first push gets its tracking ref from that read, as a fetch would make it. The shared-endpoint move of an existing ref stays as decision 29 has it, unless the plan finds that it too must go through the read to be safe, which the review-ready comment then says.

Safe against concurrent fetches means: the advance never makes a concurrent poll or synchronization fail, never moves tracking backwards or beside, and the plan says what a concurrent fetch with an older advertisement may write.

A held lease never fails a context's publication, and its tracking may then stay behind as today. A primary's keeps today's `recovery_required`, finished by the same request. The primary's published marker stays.

Amend the RFC's known limit (`docs/RFC/cli-contract.md:2268-2271`) and follow-up candidate 5 (`cli-contract.md:2323-2324`), and say in the C5 design's decision 29 what vh-km5zg and this ticket changed.

## Acceptance

- Library rows in `src/repository/remote/sync_tests.rs` for split endpoints, where Fetch serves the pushed commit (tracking moves) and where it does not (tracking stays, and the primary's marker is written), for a primary and for a context.
- A first-fetch row: a context's first `item sync` makes its tracking ref, and its close prepare is `ok` with no poll. `c5_lifecycle_tracking_item_sync`, `c5_lifecycle_tracking_published_untracked_context_is_unknown` and `c5_polling_a_published_untracked_context_names_the_poll` are updated, or moved to a context that has no tracking ref by other means, and run by exact name.
- A lease row with an injected wait (`repository_lease_waiting`, `src/repository/coordination.rs:150-165`) and no real 250 ms wait: a context's publication is `ok` with tracking unchanged, and a primary's is `recovery_required`, then `ok` for the same request.
- A concurrent-fetch row using the transport's checkpoints (`TrackingDownloaded`, `BeforeTrackingWrite`; `src/repository/transport/remote.rs:897-901, 1000-1003`): a fetch that captured its old tips before the advance does not fail because of it.
- One promote-then-close row with split endpoints through the local remote seam (`src/repository/transport/local_remote.rs`, `RemoteWorld` with a second redirect for the `pushurl`): the close prepare is `ok` with no poll once Fetch serves the push.
- The four decision 29 guard rows, and the cache-loss rows that failed on decision 29's first version, still pass (`--test mutation_remote c5_lifecycle_tracking_`, then `c5_lifecycle_cache_loss_`).

## Testing

Every new row can be a library or local-seam test; only the existing guard rows stay on the SSH harness. Per `AGENTS.md`'s test regime: the local CI tier, the area rows of `src/repository/remote/` and `src/repository/transport/` with their case filters, and each test that names an answer this changes ("A changed answer"), such as the `history_unknown` and `primary_ahead_of_remote` rows above.