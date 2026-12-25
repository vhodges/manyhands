---
slug: vh-fz92n
cycle: '03'
wave: '07'
id: 01M91AM0JEM7MB1FCV6CQ8P1WB
title: 'Wave 07 Cycle 03: Local-only registrations'
type: cycle
status: done
project: manyhands
team: core
closed_at: 2026-12-05T15:36:33Z
closed_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: ticket
---
Wave 07 Cycle 03 (docs/Waves/wave-07-implementation-queues.md). Design: docs/RFC/implementation-queues.md (approved 2026-12-04, merged as 032c2ffc), decision 5, sections "Approaches considered" (B and D), "Registry and index" (`repositories.publication`) and "Today" (Publication); decisions 5. PRD: docs/PRD/implementation-queues.md (0.2, approved 2026-12-04), `MH-DISPATCH-002` and `MH-TRUST-001`. Design ticket: vh-z9tge. No dependencies: it can run beside Cycle 01. Cycle 06 depends on it.

Scope:

- `repositories` gains `publication` (`on` or `off`, default `on`), a registry setting that is never committed. `repo enable --local-only` sets it. A local-only registration needs no remote, key or host trust, including in a clone whose committed configuration names a publication remote the clone lacks.
- In a local-only registration, saves and comments are local only and leave nothing pending. `item sync`, `repo sync`, `poll once` and every other synchronization answer a new code, `publication_off`, before reserving anything. Close and promote refuse.
- The library shape for materializing a ticket's worktree from a branch the clone already has, without a poll (the RFC leaves it to planning). The dispatcher and workers use it in Cycles 06 and 07.
- `repo inspect` and `repo list` show the setting. The CLI contract, the Git workflow RFC and the repositories skill describe it.

Out of scope: the factory's use of it (Cycles 06 and 07). vh-0tcrp (registration without a remote or key) keeps whatever this does not cover: update it when this closes.

Acceptance: in a clone whose configuration names a remote it lacks, registered local-only, ticket create, save and comment add work and leave no pending publication and no reserved remote row; each synchronization verb answers `publication_off` with the remote row untouched; close and promote refuse; an ordinary registration behaves as before.

Plan it with the planning-a-cycle skill against current main. Tests follow AGENTS.md's Testing Strategy: library tests first, a non-SSH integration target for the CLI, and no SSH case, since nothing here reaches the transport.