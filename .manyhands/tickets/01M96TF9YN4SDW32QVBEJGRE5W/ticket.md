---
slug: vh-fkhp3
queue: implementation
priority: 20
worker: Dijkstra <noreply@manyhands.invalid>
worker_since: 2026-12-26T13:17:20Z
id: 01M96TF9YN4SDW32QVBEJGRE5W
title: A sync stopped after its local merge by a check that fails every time holds its reservation with no next action
type: defect
status: changes_requested
project: manyhands
team: core
manyhands_managed: true
manyhands_kind: ticket
---
A remote synchronization that has merged locally, and whose next check then fails the same way every time, can be neither finished nor resumed: it holds the repository's synchronization reservation with no next action, and `operation abandon` is the only way out. The owner: "it shouldn't really get stuck that way". Split from vh-nm6hs (`01M96RNMVGCTGS9SNQDJ15F9ZM`) by the owner's decision of 2026-12-06, which fixes the bound that caused the one case seen.

Seen 2026-12-06 on vh-j4qek: a `comment add` (request `01M96CJ8ENTZHTAAHTMEJEWB5D`) merged main into the ticket's branch, which took the worktree past the comment entry bound of vh-nm6hs. Remote operation `01M96CJ9FCEB40PVWAS0YT1R8R` (`synchronize_context`) stopped at state `local_fast_forwarded`, completed step `after_fetch`, next action none, its process gone (`live` false). The merge-applied checkpoint sets `local_fast_forwarded` (`src/repository/remote/reservation.rs:2570-2591`); the step before the push inspects the worktree again (`sync.rs:9121`, or `:7571`/`:7612`; which one fired is inferred) and failed; a synchronization that stops with an error keeps its reservation and its accepted record (`src/repository/mutation/bind/sync.rs:43-47`). On resume the restart runs the same check (`sync.rs:6724`) and turns any error after a `LocalPrepared`, `LocalFastForwarded`, `PushPrepared`, `PushReturned` or `PushVerified` checkpoint into `RecoveryRequired` (`sync.rs:6725-6741`), so `operation resume` (twice) and resending the request answered `recovery_required` naming the same operation. The answer's `recovery` did offer `operation.abandon`, which the owner authorized.

Expected: a check that fails the same way on every resume is answered with its own error, and the operation either ends with its local merge kept (as abandon does) or carries a next action that says what to fix and what to run. It should never stand with no next action while it holds the reservation that every other item's publication needs.

Found by reading the source and the registry read-only; not reproduced in a test. A repro shape: a context sync whose merge of main makes the worktree fail `validate_context_worktree` (on today's code, by taking `.manyhands/comments` past 1,024 entries; once vh-nm6hs lands, a nested directory under an item's comment folder breaks the depth bound the same way).