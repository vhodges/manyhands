---
slug: vh-r0fxr
deps:
- 01M91AKV7NSDNE44YMYNP7WHWW
cycle: '04'
wave: '07'
id: 01M91AM397WJBTKNPQ4TMS3ZZ5
title: 'Wave 07 Cycle 04: Factory definitions, agent and queue commands, and definition approval'
type: cycle
status: done
project: manyhands
team: core
closed_at: 2026-12-06T18:31:19Z
closed_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: ticket
---
Wave 07 Cycle 04 (docs/Waves/wave-07-implementation-queues.md). Design: docs/RFC/implementation-queues.md (approved 2026-12-04, merged as 032c2ffc), sections "Definitions" and "The factory directory" (the store's approvals); decisions 9, 10 and 16. PRD: docs/PRD/implementation-queues.md (0.2, approved 2026-12-04), `MH-WORKFLOW-001`, `MH-AGENT-001`, `MH-AGENT-002` and `MH-AGENT-003`. Design ticket: vh-z9tge. Depends on Cycle 01. Cycles 05 and 06 depend on it.

Scope:

- Parse and validate `.manyhands/factory/workflow.toml` and `.manyhands/factory/agents/<name>.md` (YAML front matter and a prompt body), read from the tip of the published primary. A workflow with no approval status, or with `close` attached to a reserved status, is invalid and its agents do not run. `actions` takes only `close` and `notify`.
- Agents' `take` alternatives over Cycle 01's filter type, `readiness`, and the two factory conditions `person_commented_since` and `changed_since` (parsed and validated here; Cycle 06 evaluates them). A ticket in no queue, blocked, closed or closing is never taken. `may_set` and the prompt placeholders.
- Definition sets and hubs: `serves`, URL normalisation of `ssh://user@host/path` and `user@host:path`, and a conflict when two sets cover one repository, which pauses that repository's agents only.
- `agent add`, `agent save`, `agent list`, `agent show`, `agent check`, `queue add` and `queue save` on the registered root's primary branch (checked out and clean; they commit and do not publish; they refuse in a pull-request repository). `queue list` and `queue show` read the data directory in use.
- Definition approval by digest in the factory's store (`MANYHANDS_FACTORY_DIR`, default `~/.local/share/manyhands-factory`): `factory approve` lists what waits, with a diff against the approved version, and approves by digest; `agent` and `queue` commands approve what they wrote when a factory directory exists.
- The CLI contract and canonical content schema amendments for `.manyhands/factory/`.

Out of scope: running agents (Cycle 06) and this project's own definitions (Cycle 08).

Acceptance: table-driven tests for parsing and validation, including invalid workflows, unknown keys, hub conflicts and both URL forms; the commands over a non-SSH integration target; a changed digest at the primary's tip reads as waiting until approved.

Plan it with the planning-a-cycle skill against current main. Tests follow AGENTS.md's Testing Strategy: library tests first, a local remote for CLI contracts, and no SSH case.