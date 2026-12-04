---
slug: vh-eqzn3
deps:
- 01M91AM0JEM7MB1FCV6CQ8P1WB
- 01M91AM397WJBTKNPQ4TMS3ZZ5
- 01M91AM5Y32PZEESZFJ7P4NAG4
cycle: '06'
wave: '07'
id: 01M91AM8JV71BNVYGNJHXTCAPR
title: 'Wave 07 Cycle 06: The dispatcher'
type: cycle
status: open
project: manyhands
team: core
manyhands_managed: true
manyhands_kind: ticket
---
Wave 07 Cycle 06 (docs/Waves/wave-07-implementation-queues.md). Design: docs/RFC/implementation-queues.md (approved 2026-12-04, merged as 032c2ffc), sections "The factory directory", "The dispatcher", "Safety rails, notices and operating commands" and "Conflicts and parked tickets"; decisions 4, 6, 11, 12, 13 and 14, and PRD decisions 2 and 3. PRD: docs/PRD/implementation-queues.md (0.2, approved 2026-12-04), `MH-DISPATCH-001` to `MH-DISPATCH-006`, `MH-FIELD-004`, `MH-OPS-001` to `MH-OPS-003`, `MH-TRUST-002` and `MH-TRUST-003`. Design ticket: vh-z9tge. Depends on Cycles 03, 04 and 05. Cycles 07 and 08 depend on it.

Scope:

- The factory directory, `factory.toml` and the store (runs, ticket state, published commits, first-seen order, approvals, control requests), extending Cycle 04's store.
- `factory setup` at the operator's terminal: clones (planning chooses the clone step), host approval, registration, the dispatcher's identity and key in `data/`.
- `factory run`: the lock in `/tmp`, the key, the poll timer, pull-request repositories skipped with a notice; `--once`, `--until-idle` and `--dry-run`; one line, or one JSON object, per event.
- Choosing work; the worker record written, published and cleared; the exchange (packs in and out, the defensive read, quarantine refs); the guard and the approval check; bringing the worker's tip into the ticket branch, adopting new tickets' branches and publishing with `item sync`; the `close` and `notify` actions; notices through the environment and standard input.
- Rails (timeout, maximum runs, stuck, backoff, rate limits), parked tickets on conflicts, restart recovery, and `factory stop`, `status` and `clear`; `platform_unsupported` off Linux.
- Workers run through a fake harness in this Cycle; the sandbox and real harnesses are Cycle 07.
- The runtime, authentication and Git workflow RFC amendments and the CLI contract rows.

Planning may split this Cycle in two, for example the directory, setup, store and choosing work first, then running, checking and publishing.

Acceptance: the library end-to-end test with a fake harness through implement, review, approval and close, with a guard refusal and a conflict; restart cases at each step; rails with an injected clock; one SSH case in which the dispatcher publishes and closes over the SSH harness, with the reason written in the plan.

Plan it with the planning-a-cycle skill against current main. Tests follow AGENTS.md's Testing Strategy: library tests first, the poll's test seam and a new seam for publication, and the one SSH case only.