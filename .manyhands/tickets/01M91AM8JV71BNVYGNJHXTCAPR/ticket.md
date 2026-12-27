---
slug: vh-eqzn3
deps:
- 01M91AM0JEM7MB1FCV6CQ8P1WB
- 01M91AM397WJBTKNPQ4TMS3ZZ5
- 01M91AM5Y32PZEESZFJ7P4NAG4
cycle: '06'
wave: '07'
id: 01M91AM8JV71BNVYGNJHXTCAPR
title: 'Wave 07 Cycle 06: The dispatcher: setup, store and choosing work'
type: cycle
status: done
project: manyhands
team: core
closed_at: 2026-12-08T19:15:40Z
closed_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: ticket
---
Wave 07 Cycle 06 (docs/Waves/wave-07-implementation-queues.md). Design: docs/RFC/implementation-queues.md (approved 2026-12-04, merged as 032c2ffc, with the dated amendments of Cycles 03 to 05), sections "The factory directory", "The dispatcher", "Safety rails, notices and operating commands" and "Conflicts and parked tickets"; decisions 4, 6, 11, 12, 13 and 14, and PRD decisions 2 and 3. PRD: docs/PRD/implementation-queues.md (0.4), `MH-DISPATCH-001` to `MH-DISPATCH-006`, `MH-FIELD-004`, `MH-OPS-001` to `MH-OPS-003`, `MH-TRUST-002` and `MH-TRUST-003`. Design ticket: vh-z9tge. Depends on Cycles 03, 04 and 05.

Split on 2026-12-07 by the owner's decision, made while this Cycle was planned: this ticket is the dispatcher's foundations, and Cycle 06b (vh-ydygm, `01M998ZXJGAAEKNPAT1NB1WRF9`) runs workers, checks and publishes their work, closes tickets, and carries the end-to-end and SSH acceptance. Cycle 06b depends on this Cycle, and Cycles 07 and 08 depend on Cycle 06b.

Scope:

- The factory directory, `factory.toml` (the repositories, each agent's workers by name, the operator's identity, the notice command, the poll interval, and the settings Cycles 06b and 07 read) and the store, extending Cycle 04's: runs, ticket state, the commits seen from the remote with the order they were first seen, the commits the factory published with the status their run began at, and control requests; `FactoryRecords` over them.
- `factory setup` at the operator's terminal: it checks and adopts the operator's `git clone` of each repository, approves each host after showing its fingerprint, registers each clone, sets the dispatcher's identity, imports and selects the key in `data/`, and asks the operator to confirm that the remote runs no CI with the repository's secrets or a write token on ticket branches (Cycle 05's obligation 11).
- Choosing work: `take` evaluated across repositories, `person_commented_since` and `changed_since` from the store, the exclusions and the order; agents paused for governance, waiting approvals, invalid sets and definitions holding format characters, with a notice to the operator.
- `factory run` as a resident process that holds the lock, uses the key, polls on its timer, records what it sees, skips pull-request repositories with a notice and shows what each worker would take, but starts no worker; `--dry-run`; `factory stop` and `factory status`; `platform_unsupported` off Linux. `factory clear`, `status --watch` and `--id` and the test seam for publication moved to Cycle 06b (this Cycle's decisions 6 and 9).
- The RFC amendments and the CLI contract rows for these.

Acceptance: library tests for the store and its records, setup, choosing work and pausing, and the resident loop with an injected clock; CLI tests without SSH for the new commands' inputs, outputs and codes; one SSH case in which setup approves the host and the first poll records what it saw (decision 7). The Cycle document (docs/Cycles/wave-07-cycle-06-dispatcher-foundations.md) holds the contract, approved on 2026-12-07.

Plan it with the planning-a-cycle skill against current main. Tests follow AGENTS.md's Testing Strategy.