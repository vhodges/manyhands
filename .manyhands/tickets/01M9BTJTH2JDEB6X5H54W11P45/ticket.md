---
slug: vh-0z35y
deps:
- 01M998ZXJGAAEKNPAT1NB1WRF9
cycle: 06c
wave: '07'
id: 01M9BTJTH2JDEB6X5H54W11P45
title: 'Wave 07 Cycle 06c: The dispatcher: closing, notices, rails and operating commands'
type: cycle
status: done
project: manyhands
team: core
closed_at: 2026-12-11T14:54:01Z
closed_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: ticket
---
Wave 07 Cycle 06c (docs/Waves/wave-07-implementation-queues.md), split from Cycle 06b (vh-ydygm, `01M998ZXJGAAEKNPAT1NB1WRF9`) by the owner's decision of 2026-12-08, made while Cycle 06b was planned. Design: docs/RFC/implementation-queues.md (approved 2026-12-04, with the dated amendments of Cycles 03 to 06), sections "The dispatcher" (step 5 of "After a run"), "The approval check", "Safety rails, notices and operating commands" and "Conflicts and parked tickets"; RFC decisions 11, 12 and 14. PRD: docs/PRD/implementation-queues.md (0.4), `MH-DISPATCH-004`, `MH-DISPATCH-005`, `MH-OPS-001` to `MH-OPS-003` and `MH-TRUST-002`. Design ticket: vh-z9tge. Depends on Cycle 06b, which runs workers through a worker host with a fake harness, checks their work with the guard, publishes it, flags refused runs and parks tickets whose work meets a conflict. Cycle 08 depends on this Cycle.

Scope:

- The `close` action (Cycle 05's obligation 7): bring the primary into the ticket's branch and publish it, poll, run the approval check against T and P, then confirm a close that refuses before it merges when the ticket or the primary has moved from T or P. That is a library change: the close takes expected tips, and the CLI's `ticket close` is unchanged. A void approval or a refused close hands the ticket back with the reason; a close that stops for recovery is reported and not retried.
- The `notify` action, notices about tickets to the assignee, the queue's owner or the operator (`MH-DISPATCH-005`), and clearing the worker record when a ticket passes to a person.
- Rails (`MH-OPS-002`): the run timeout (`SIGTERM`, then `SIGKILL` after 60 s), the maximum runs, stuck tickets and the backoff after a rate limit, with an injected clock, and their `factory.toml` keys.
- `factory stop --now` ending runs in progress, whose work is kept and checked.
- `factory clear` for flagged, parked and stuck tickets, including publishing the operator's resolution of a park. Cycle 06b's planning settled parks (2026-12-08): the dispatcher never leaves a Manyhands conflict in its clone; a park keeps the worker's tip at a ref in the factory clone, and the operator merges it with Git in the ticket's worktree there before `factory clear`. Also `factory status --watch` and `--id` (Cycle 06's decision 6).
- `factory run --once` and `--until-idle` in the dispatcher's loop; their CLI flags answer `command_unavailable` until Cycle 07 can start a worker.
- The Minor findings carried from Cycle 06 (comment `01M9BHBMXKRKER51560JSSVCYG` on vh-ydygm), apart from its item 6, which stays as Cycle 06's decision 16 left it.
- The RFC amendments and the CLI contract rows these need.

Acceptance: the library end-to-end test with a fake harness through review, approval and close, with a void approval and a close refused because the ticket moved; rails with an injected clock; one SSH case in which the dispatcher publishes and closes over the SSH harness, with the reason written in the plan.

Plan it with the planning-a-cycle skill against current main, after Cycle 06b is merged. Tests follow AGENTS.md's Testing Strategy: library tests first, Cycle 06b's test seam for publication, and the one SSH case only.