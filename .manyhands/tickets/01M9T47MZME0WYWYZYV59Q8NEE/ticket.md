---
slug: vh-18wj1
assignee: Vince Hodges <vince@imbas.ca>
queue: implementation
priority: 16
worker: Lovelace <noreply@manyhands.invalid>
worker_since: 2026-12-14T16:37:25Z
id: 01M9T47MZME0WYWYZYV59Q8NEE
title: 'factory stop: the dispatcher exits a poll interval late, and a stopped run keeps its ticket'
type: gap
status: merge_approved
manyhands_managed: true
manyhands_kind: ticket
---
Journey 7's stop (run 24): the run ended within a second of `factory stop --now` and its work was published within three, but the dispatcher exited only at its next tick, five minutes later. And the stopped run kept its ticket (no `let_go`; the worker record stayed published), so after the restart the worker took that ticket again ahead of a more urgent one at `changes_requested`. The RFC says so (a run lets go only when the ticket is flagged or closed, or matches no `take`), but it means a stop does not free a worker for more urgent work.

Found in Wave 07 Cycle 08b (vh-w8n63), running this project's factory; its execution ledger, `docs/plans/2026-12-13-wave-07-cycle-08b-running-the-factory-execution.md`, has the evidence (Runs, the stop).

Options (the owner chooses one of 1 and 2, and one of 3 and 4; 1 and 3 are contract changes to the RFC first):

1. Exit at once: `stop --now` exits as soon as its runs have ended and their work is published, not at the next tick.
2. Keep the exit time and say it: `factory stop`'s answer and the skill say that the dispatcher exits at its next tick, up to `poll_interval_seconds` later.
3. Let go on a stop: a run ended by a stop lets go of its ticket, so that the next choice follows priority again.
4. Keep the hold and say it: a stopped run keeps its ticket, as now, so that the worker resumes the work it began, and the skill says so.

Decided (owner, 2026-12-14): Options 1 and 4. The dispatcher exits as soon as the runs in flight have ended and their work is published, not at the next tick: a contract change, so amend the RFC first. A stopped run keeps its ticket, as now, and the RFC and the manyhands-factory skill (both copies, `skills/` and `.agents/skills/`) say so.
