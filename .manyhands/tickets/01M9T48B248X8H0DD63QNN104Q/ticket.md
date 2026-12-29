---
slug: vh-142bn
assignee: Vince Hodges <vince@imbas.ca>
queue: implementation
priority: 10
deps:
- 01M9GN6FHPJM8SAGQN6RN7WCYN
worker: Dijkstra <noreply@manyhands.invalid>
worker_since: 2026-12-29T23:53:05Z
id: 01M9T48B248X8H0DD63QNN104Q
title: The factory clone keeps a worktree for every open item
type: gap
status: changes_requested
manyhands_managed: true
manyhands_kind: ticket
---
The factory's clone (`clones/manyhands`) holds a worktree for each of the repository's 95 open items, 3.1 GB on disk beside a 63 MB `.git`, although the dispatcher works on a handful at a time. The workers' own folders (16 GB and 8.1 GB, Cargo output) are by design (that Cycle's decision 5) and not this ticket's.

Found in Wave 07 Cycle 08b (vh-w8n63), running this project's factory; its execution ledger, `docs/plans/2026-12-13-wave-07-cycle-08b-running-the-factory-execution.md`, has the evidence (Measurements, disk use).

First find what makes them: most likely the dispatcher's polls materialize every open item, as a person's clone does.

Options (the owner chooses):

1. Only the queues: the factory's clone materializes only the tickets in a queue its agents serve, and any other the dispatcher must bring in (a park, a clear).
2. None until needed: the dispatcher reads tickets from the clone's primary and index without worktrees, and makes a ticket's worktree only when a run takes it.
3. Leave it and say it: the `manyhands-factory` skill says that the factory's clone takes a worktree for each open item, and how much disk that is.

Owner decision, 2026-12-27 (comment `01MAW1XJN77MPYKVDQ5WMSA0PD`): option 2. The dispatcher reads tickets from the clone's primary and index without worktrees, and makes a ticket's worktree only when a run first takes it. That worktree is set up once and then kept until the ticket closes, not made again for each run. It costs a little setup when a ticket is first worked, and keeps the clone as sparse as it can be. The first step stands: find what makes the worktrees today.
