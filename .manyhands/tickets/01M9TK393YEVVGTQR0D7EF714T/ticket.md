---
slug: vh-w4cqb
assignee: Vince Hodges <vince@imbas.ca>
queue: implementation
priority: 21
worker: Dijkstra <noreply@manyhands.invalid>
worker_since: 2026-12-14T16:39:54Z
id: 01M9TK393YEVVGTQR0D7EF714T
title: 'Show that a factory ticket is being worked: it reads open until the run ends'
type: gap
status: changes_requested
manyhands_managed: true
manyhands_kind: ticket
---
A ticket a factory worker is working on reads `open` in a person's clone until the run ends. Seen in Wave 07 Cycle 08b (vh-w8n63), 2026-12-14, finding H: during runs 54 (vh-fc17c, Hopper) and 58 (vh-xmza1, Hamilton) the owner saw no ticket at `implementing`, and the owner's clone, after a poll, read both `open`, with the worker record set (`worker` Hopper and Hamilton, `worker_since` 15:13:04Z and 15:21:45Z).

Why: the implementer sets `implementing` as a commit in its own clone, and the dispatcher publishes a run's commits only when the run ends, after the guard (`docs/RFC/implementation-queues.md`, the dispatcher's steps). By then the status is usually `review_ready` or `waiting`, so `implementing` is seen from outside only when a run stops midway. The one live sign is the worker record, which the dispatcher writes and publishes when it takes the ticket (step 1). `ticket show` prints it as `Worker:` and `Worker since:`; the desktop does not show it.

Decided (owner, 2026-12-14): Options 1 and 2, both in this ticket. Option 3, saying in the docs that the worker record is the sign, is not taken.

Option 1, the dispatcher publishes a status when it takes a ticket: in the same commit as the worker record, it sets the status the taking agent's definition names for a take, for example `implementing` for this project's implementer. To settle in the design: where that status is named (an agent key such as `take_status`, or the workflow); that it must be one of `statuses` and one the agent may set; that an agent that names none keeps today's behaviour; that a take never moves a ticket off the approval status, since moving the status away from `merge_approved` revokes the approval, so this project's closer names none; a `waiting` ticket taken again after a person's comment; how the guard and `reserved_statuses` treat a status that is the dispatcher's write, not the agent's; the RFC's text on the take and the manyhands-factory skill (both copies, `skills/` and `.agents/skills/`). This project's `agents/implementer.md` then gains the key, a definition change the owner approves by its digest, after the pinned build that knows the key is in place (check first whether the current pinned build refuses an agent key it does not know).

Option 2, the desktop shows the worker record: in the ticket list and the ticket's details, a ticket with a worker shows who has it and since when (for example "Hopper, since 15:13"), so a ticket being worked looks different from an idle `open` one. Test the model state and what the view is given, not its appearance; the owner looks at it on screen after the merge.

Tests: a take publishes the worker record and the named status in one commit; with no status named, the status is unchanged; a take of a ticket at the approval status never changes its status; a desktop model test that a ticket with a worker record exposes the worker and the time. Option 1 is in `src/factory/`, so its tests run outside the factory before approval (AGENTS.md, "Factory workers").

Queued (owner, 2026-12-14) at priority 21. The factory guard refuses an agent's change to `.manyhands/factory/`, so leave this project's `agents/implementer.md` as it is: the owner adds the take status there after the merge, once the pinned build knows the key.
