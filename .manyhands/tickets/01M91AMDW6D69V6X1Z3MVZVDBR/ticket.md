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
title: 'Wave 07 Cycle 08: This project''s factory: definitions, skills and checks'
type: cycle
status: done
project: manyhands
team: core
closed_at: 2026-12-13T00:41:28Z
closed_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: ticket
---
Wave 07 Cycle 08 (docs/Waves/wave-07-implementation-queues.md). Design: docs/RFC/implementation-queues.md (approved 2026-12-04, merged as 032c2ffc), sections "Skills and documents", "Related tickets" and "Required evidence"; decisions 16, 17 and 18. PRD: docs/PRD/implementation-queues.md (0.2, approved 2026-12-04), `MH-FACTORY-002`, `MH-WORKFLOW-003` and the success evaluation. Design ticket: vh-z9tge. Depends on Cycles 02, 06, 06b (vh-ydygm, split from Cycle 06 on 2026-12-07), 06c (vh-0z35y, split from Cycle 06b on 2026-12-08), 07 and 07b (vh-d0s9y, split from Cycle 07 on 2026-12-09).

Split on 2026-12-12 by the owner's decision, made while this Cycle was planned (its decision 1): this Cycle builds and lands what the factory needs to run this project's tickets, and Cycle 08b (vh-w8n63, `01M9N86QJSJ10BE2TRAESHVF84`) sets up this project's factory, runs the journeys and retires the ticket loop. The dispatcher runs only the definitions on the published primary, and workers follow the skills on the ticket branches they work, which are cut from it, so both must reach main before any real run.

Scope:

- `factory check`'s definition and key checks (Cycle 07b's decision 6): local checks only, counted in `ready`, skipped before `factory setup`.
- `tun = true` in `factory.toml`: `/dev/net/tun` in the harness's sandbox, so that this project's sandbox tests run in a worker under Devenv, with a `factory check` probe.
- This project's `.manyhands/factory/` definitions: its workflow (statuses, `merge_approved`, `merge_ready`, the actions) and its implementer, reviewer and closer agents, committed on this branch; the owner approves them on their machine in Cycle 08b.
- A factory mode in the working-on-a-ticket skill, beside loop mode until Cycle 08b removes it; a new `manyhands-factory` skill covering definitions, the operating commands and the rule never to run Git in a worker's folder; AGENTS.md's rules for factory workers.

Out of scope: the factory's account and `factory.toml`, setup, logins, real runs, the journeys, the hub, Cycle 07b's measurements, retiring `scripts/ticket-loop` and loop mode, vh-0ry0a and vh-0tcrp (Cycle 08b).

Acceptance: library and CLI tests for the new checks and the setting; a test that reads this project's definitions as one valid set; the skills' tests; reviewed, and closed with `ticket close`.

Plan it with the planning-a-cycle skill against current main.