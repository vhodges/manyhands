---
slug: vh-xmhsj
id: 01M70CF1VBHJAX6MK39FY5W2RY
title: End a dead desktop poll's row whatever the repository's eligibility
type: gap
status: open
project: manyhands
team: core
manyhands_managed: true
manyhands_kind: ticket
---
A desktop poll killed by Quit now or a crash leaves its remote row active. If the repository is paused, disabled, held for recovery or not yet due when the app relaunches, the desktop cannot take the row over, so other remote work on that repository answers busy or yielding until the repository becomes eligible again or a configuration change fences the row.

Follow-up from Wave 03 D6 (ticket `01M4CC0VN3VPVVQ3RNWJKXWEVX`), owner decision 27 and Known Limit K-22. D6 shows the cause and takes the row over once the repository is eligible (design B3, L-2); this ticket removes the wait. Related, for synchronization rows: `01M6GHWZS03WCADS1A1JXV4PMP` (vh-z9kmp).

## Evidence

- No liveness check reclaims a stale owner; only a configuration fence moves active rows to `interrupted` (`src/repository/remote/state.rs:2925, 3003-3025`).
- An automatic poll checks eligibility before a same-ID restart can take its row over (`src/repository/remote/poll.rs:1608-1617`), so a paused, disabled, held or not-due repository answers `NotEligible` and leaves the row untouched.
- A takeover checks target, priority and kind, not liveness (`src/repository/remote/reservation.rs:1255-1273, 1577-1647`).
- An automatic poll row is `NotResumable` (`src/repository/mutation/bind/resume.rs:439-447`), and a row holding its reservation is listed with no next action (`src/repository/read/status.rs:325-332`).
- Meanwhile any Manual reservation meets the Poll row and answers `PollYielding`, and any other answers `Busy` (`reservation.rs:1296-1313`).

## Expected

One of:

- a same-ID automatic restart takes its own row over whatever the eligibility, ends it, and records no attempt when the repository is not eligible; or
- a dead owner's poll row can be reclaimed (a lease or liveness record), without ever taking over a live row of another process.

## Acceptance

- A library test: a poll row left active by a killed process, with the repository paused, is ended by the documented path, and a Manual operation then reserves.
- A test that a live row of another process is never taken over.
- D6's L-2 then needs no "turn checking on" text, and K-22 is removed from D6's known limits.
