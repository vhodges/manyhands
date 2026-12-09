---
slug: vh-pv168
deps:
- 01M91AKXWABH7V40A19JQ0ZV8E
- 01M91AM8JV71BNVYGNJHXTCAPR
- 01M91AMB7EBV4A8Z83CFEEZSVY
- 01M998ZXJGAAEKNPAT1NB1WRF9
- 01M9BTJTH2JDEB6X5H54W11P45
- 01M9EE16APYM6HHEE4M2N6DSK2
cycle: '08'
wave: '07'
id: 01M91AMDW6D69V6X1Z3MVZVDBR
title: 'Wave 07 Cycle 08: This project''s factory, and retiring the ticket loop'
type: cycle
status: open
project: manyhands
team: core
manyhands_managed: true
manyhands_kind: ticket
---
Wave 07 Cycle 08 (docs/Waves/wave-07-implementation-queues.md). Design: docs/RFC/implementation-queues.md (approved 2026-12-04, merged as 032c2ffc), sections "Skills and documents", "Related tickets" and "Required evidence"; decisions 16, 17 and 18. PRD: docs/PRD/implementation-queues.md (0.2, approved 2026-12-04), `MH-FACTORY-002`, `MH-WORKFLOW-003` and the success evaluation. Design ticket: vh-z9tge. Depends on Cycles 02, 06, 06b (vh-ydygm, split from Cycle 06 on 2026-12-07), 06c (vh-0z35y, split from Cycle 06b on 2026-12-08), 07 and 07b (vh-d0s9y, split from Cycle 07 on 2026-12-09).

Scope:

- This project's `.manyhands/factory/` definitions: its workflow (statuses, `merge_approved`, `merge_ready`, the actions) and its implementer, reviewer and closer agents, approved on the owner's machine.
- The working-on-a-ticket skill's loop mode replaced by a factory mode, and a new `manyhands-factory` skill covering definitions, the operating commands and the rule never to run Git in a worker's folder.
- This project's tickets worked from a queue to closure through the factory, and the PRD's journeys demonstrated with real harnesses and a hub serving two repositories (the owner chooses the second repository and the hub).
- `scripts/ticket-loop` and loop mode removed.
- vh-0ry0a proposed for closure as superseded for factory agents (decision 18), and vh-0tcrp updated with what is left of it.

Acceptance: the RFC's required evidence, recorded in the ticket from real runs: each PRD journey, and one hub serving two repositories. Simulated runs or fabricated evidence do not count.

Plan it with the planning-a-cycle skill against current main.