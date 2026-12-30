---
slug: vh-xmhsj
queue: implementation
priority: 20
worker: Dijkstra <noreply@manyhands.invalid>
worker_since: 2026-12-30T15:27:00Z
id: 01M70CF1VBHJAX6MK39FY5W2RY
title: End a dead desktop poll's row whatever the repository's eligibility
type: gap
status: changes_requested
project: manyhands
team: core
manyhands_managed: true
manyhands_kind: ticket
---
A desktop poll killed by Quit now or a crash leaves its automatic-poll row (priority `poll`) active and holding the repository's remote reservation. Every Manual remote operation on that repository then answers `poll_yielding`, and every other one `busy`, until the repository becomes eligible and the desktop restarts the row under the same ID, or a configuration change fences it. If the repository is paused, disabled, held for recovery or not yet due when the app relaunches, that wait has no end the person can see.

Follow-up from Wave 03 D6 (ticket `01M4CC0VN3VPVVQ3RNWJKXWEVX`), owner decision 27 and Known Limit K-22. Related, for synchronization rows: `01M6GHWZS03WCADS1A1JXV4PMP` (vh-z9kmp).

## What changed since it was filed

Rechecked on 2026-12-30 against main 56d59d7c3. Each remote row now records its holder: host, installation, pid and process start time (`Holder::this_process`, `src/repository/recovery.rs:1108`; written at `src/repository/remote/reservation.rs:1497` on a restart and `:1823` on a new row). `liveness::holder_liveness` (`src/repository/liveness.rs:195-229`) judges whether that process still works the row. Only three places use the judgment: the status read's `attribution.live` (`src/repository/read/status.rs:113-152`), `judge_blocker` (`src/repository/blocker.rs:254-277`), which `reserving` (`reservation.rs:1899-1923`) uses to decide whether to wait, and `operation abandon` of a synchronization. No reservation decision consults it, so this ticket is still wholly needed.

## Evidence

- A reservation that meets an active row does not look at its holder: a Manual one sets `yield_requested` and answers `PollYielding`, any other answers `Busy` (`reservation.rs:1795-1808`). `PollYielding` is not `Busy`, so `reserving` does not wait for it (`reservation.rs:1915`), and a sync turns it into `SynchronizationError::PollYielding`.
- The only path that ends active rows without their holder is still the configuration fence (`src/repository/remote/state.rs:3216`).
- An automatic poll still checks eligibility (`src/repository/remote/poll.rs:1976-1986`) before its same-ID restart can take the row over (`poll.rs:2055-2056`), so a paused, disabled, held or not-due repository answers `NotEligible` and leaves the row untouched. `poll_tests::review_restart_auto_gate_paused` and its `_disabled`, `_recovery_suspended` and `_not_due` siblings (through `review_restart_gate`, `src/repository/remote/poll_tests.rs:489`) pin that the row is not written.
- The person has no way to end it by hand. `operation abandon` refuses a row that is not a synchronization (`abandonable`, `reservation.rs:925-931`; `src/repository/bridges/abandon.rs:643, 859`). `operation resume` treats a poll that no request record holds as `NotResumable` (`src/repository/mutation/bind/resume.rs:458-467`), and desktop polls are not requests (`src/desktop/services/poll.rs:60`). The status read lists the row with no `next_action` (`status.rs:567-568`), only `attribution.live: false`.
- `tests/mutation_replay/publication_wait.rs:269` pins today's behaviour for a synchronization row: behind a stale holder the caller answers `busy` at once.

## A trap for the fix

The status read judges a remote row with no index heartbeat (`status.rs:198`), and `holder_liveness` reads a row whose pid is this process's own as live only when that heartbeat is fresh and the start time matches (`liveness.rs:208-211`). So a remote row this very process holds reads as stale. A fix that ends stale rows must not end the desktop's own poll while it is still running: this process's rows need a guard of their own.

## Expected

One of:

- the reservation transaction of the operation that meets an automatic-poll row whose holder is judged stale ends that row (`interrupted`, no attempt recorded) whatever the repository's eligibility, then reserves; or
- a same-ID automatic restart takes its own row over whatever the eligibility, ends it, and records no attempt when the repository is not eligible.

Either way, a live row of another process, and this process's own poll in flight, are never taken over or ended.

## Acceptance

- A library test: a poll row left active by a dead pid, with the repository paused, is ended by the chosen path, and a Manual sync then reserves.
- A test that a live row of another process, and this process's own poll row in flight, are not ended.
- `review_restart_gate`'s expectations updated if the restart path changes.
- D6's L-2 then needs no "Turn checking on to finish it." text (`docs/plans/2026-11-07-wave-03-desktop-06-polling-and-shutdown-design.md:766`; `src/desktop/model/polling/status.rs:312`, `src/desktop/services/scheduler.rs:139`), and K-22 is removed from D6's known limits (the same design, `:1741-1746`).