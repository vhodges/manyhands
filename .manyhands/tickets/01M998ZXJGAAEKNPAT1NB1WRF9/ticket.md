---
slug: vh-ydygm
deps:
- 01M91AM8JV71BNVYGNJHXTCAPR
cycle: 06b
wave: '07'
id: 01M998ZXJGAAEKNPAT1NB1WRF9
title: 'Wave 07 Cycle 06b: The dispatcher: running, checking and publishing'
type: cycle
status: open
project: manyhands
team: core
manyhands_managed: true
manyhands_kind: ticket
---
Wave 07 Cycle 06b (docs/Waves/wave-07-implementation-queues.md), split from Cycle 06 (vh-eqzn3, `01M91AM8JV71BNVYGNJHXTCAPR`) by the owner's decision of 2026-12-07, made while Cycle 06 was planned. Design: docs/RFC/implementation-queues.md (approved 2026-12-04, with the dated amendments of Cycles 03 to 05), sections "The dispatcher", "Safety rails, notices and operating commands" and "Conflicts and parked tickets"; RFC decisions 6, 11, 12, 13 and 14. PRD: docs/PRD/implementation-queues.md (0.4), `MH-DISPATCH-001` to `MH-DISPATCH-006`, `MH-FIELD-004`, `MH-OPS-001` to `MH-OPS-003`, `MH-TRUST-002` and `MH-TRUST-003`. Design ticket: vh-z9tge. Depends on Cycle 06, which builds the factory directory, `factory.toml`, the store and `FactoryRecords`, `factory setup`, choosing work and pausing agents, and a resident `factory run` that polls, records and notifies but starts no worker, with `--dry-run`, `factory stop` and `factory status`. Cycles 07 and 08 depend on this Cycle.

Scope:

- The worker record written, published and cleared (`MH-FIELD-004`).
- The exchange: packs in and out, the defensive read of the worker's two files, quarantine refs, and the bounds on a returned pack (Cycle 05's obligation 9, with Cycle 07).
- Running a worker through a harness interface with a fake harness; the sandbox and the real harnesses are Cycle 07's.
- Calling the guard, recording, bringing the worker's tip into the ticket branch, adopting new tickets' branches and publishing with `item sync` (Cycle 05's obligations 1 to 6 and 12).
- The `close` action (obligation 7) and the `notify` action, and notices about tickets.
- Rails (timeout, maximum runs, stuck, backoff, rate limits), parked tickets on conflicts, restart recovery, and `factory run --once` and `--until-idle`.
- `factory clear`, `factory status --watch` and `--id` (Cycle 06's decision 6).
- The test seam for publication (Cycle 06's decision 9): the transport checks an observed host, one key submission and the remote's SSH URL before and after every step, and a push opens a second connection, so a seam that fetches from and pushes to a local repository needs test-only branches in about six places.
- The RFC amendments and the CLI contract rows these need.

Found while Cycle 06 was planned, for this Cycle's planning: a pending synchronization conflict blocks every poll of its repository (`has_pending_conflict` in src/repository/remote/state.rs, checked in src/repository/remote/poll.rs), so a parked ticket would stop the other tickets of its repository, against `MH-DISPATCH-006`; with a remote, `ticket close`'s own synchronization can merge a change pushed after the approval check, and obligation 7 needs a close that stops when the ticket or the primary moved; no library function merges an arbitrary commit into a ticket's branch; the journals record the verb's name, not `factory`; and the guard and the approval check can use a few GiB on hostile input (Cycle 05's note of 2026-12-07).

Acceptance: the library end-to-end test with a fake harness through implement, review, approval and close, with a guard refusal and a conflict; restart cases at each step; rails with an injected clock; one SSH case in which the dispatcher publishes and closes over the SSH harness, with the reason written in the plan.

Plan it with the planning-a-cycle skill against current main, after Cycle 06 is merged. Tests follow AGENTS.md's Testing Strategy: library tests first, this Cycle's test seam for publication, and the one SSH case only.