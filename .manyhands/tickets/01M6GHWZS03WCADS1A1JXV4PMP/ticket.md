---
slug: vh-z9kmp
queue: implementation
priority: 20
worker: Dijkstra <noreply@manyhands.invalid>
worker_since: 2026-12-30T14:19:35Z
id: 01M6GHWZS03WCADS1A1JXV4PMP
title: A held remote reservation cannot be released after a restart
type: gap
status: changes_requested
project: manyhands
team: core
manyhands_managed: true
manyhands_kind: ticket
---
If a resumed share's synchronization is not stopped and its transport then fails, the repository's sharing reservation stays held by a process that no longer exists. After a restart nothing the desktop shows offers a way to release it, so every other share in the repository answers busy.

Found by Wave 03 D4 (ticket 01M4CC0VN1KTQFSVR99378TDHV), Lane B Task 10b (U-5); D4's Known Limit K-16. Related, for automatic-poll rows: `01M70CF1VBHJAX6MK39FY5W2RY` (vh-xmhsj).

## What changed since it was filed

Rechecked on 2026-12-30 against main 56d59d7c3. The library can now end such a row: since df180ee5c (2026-11-18) `operation abandon` accepts a synchronization that no live process of this host works under (`src/repository/bridges/abandon.rs:676-705, 713-814`; `abandonable`, `src/repository/remote/reservation.rs:925-963`). The operation list now names the owning request and whether its holder is alive (`attribution.request_id`, `attribution.live`, `src/repository/read/dto.rs:1143-1172`). What is left is that nothing a person sees after a restart offers the way out.

## Evidence

- A resume sets the row `reconciling` with no completed step (`reservation.rs:3464`), and a transport failure leaves it there: a sync's row is ended on failure only for `InvalidPath` and an aborted merge (`src/repository/remote/sync.rs:6731-6757`). A plain share's sync meets every condition the abandon sets.
- The operation list gives it no `next_action`: `remote_standing` answers `(true, None)` for any row that holds the reservation, before liveness is looked at (`src/repository/read/status.rs:563-570`), and `OperationNextAction` has no abandon value (`dto.rs:1023-1028`).
- The abandon is offered only in mutation results whose code is `recovery_required` or `external_change` and that offer `repo.inspect` (`src/repository/mutation/outcome.rs:1324-1332, 1736-1768`), such as a save of the same item. A share of another item answers `busy` (`reservation.rs:1795-1808`), whose result offers only `operation.show` and `request.cancel <holder>` (`outcome.rs:1457-1493`). A restarted desktop cannot send that cancel: it maps only requests its own session holds (`src/desktop/model/operations/recovery.rs:65-77, 226`).
- The desktop's pending list offers neither action. `resume_offer` needs `next_action == Resume`, except for a poll row left active (`src/desktop/model/operations/pending.rs:191-258`), and `abandon_offered` is false for every remote row that is not a cleanup (`pending.rs:284-292`), so the row has no buttons (`src/desktop/model/activity/states/pending.rs:98-141`). `src/desktop/model/operations_tests.rs:533-543` pins `!abandon_offered(&remote)`.
- No reservation releases itself: a new one meets the active row and answers `Busy` without a liveness check, and `reserving` waits only while the holder is live (`reservation.rs:1906-1922`).

## Expected

When a synchronization row's holder is not live and the abandon would accept the row, the operation list offers Resume and Abandon for it (for example a new `next_action`, or the desktop deciding on `attribution.live`), and the desktop's pending list shows both. A row that a live process holds is offered neither.

## Acceptance

- A test where a resumed sync fails its transport and its process ends; a new session lists the row with the action and ends it through that action; another share in the repository then reserves.
- `operations_tests.rs:533-543` changed to match.
- The nearest existing test, `abandon_of_a_remote_push_prepared_row_previews_the_evidence_then_clears_it` (`tests/mutation_confirmation/abandon.rs:1047`), builds a dead pid's `push_prepared` row and offers the way out on a blocked save: a model for the library half.