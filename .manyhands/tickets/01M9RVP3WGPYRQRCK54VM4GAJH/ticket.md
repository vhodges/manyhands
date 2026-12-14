---
slug: vh-3pemh
id: 01M9RVP3WGPYRQRCK54VM4GAJH
title: A factory close should set a done status just before it merges
type: gap
status: done
closed_at: 2026-12-14T15:06:25Z
closed_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: ticket
---
A ticket the factory closes keeps the status its closer last set. This project's workflow (`.manyhands/factory/workflow.toml`) ends at `merge_ready`, whose action is `close`, and the dispatcher's "Close ticket" commit adds only `closed_at` and `closed_by`. So vh-yh1jn and vh-bctbr, which the factory closed on 2026-12-13 (Wave 07 Cycle 08b, vh-w8n63), read `merge_ready` on main. A closed ticket should read `done`.

Wanted: a workflow key that names the status a close writes, for example `close_status = "done"`. The dispatcher sets it in its "Close ticket" commit, with `closed_at` and `closed_by`, just before it merges the branch into the primary. The status is then `done` only when the close happens; a close that stops (a void approval, a conflict) leaves the status as it was.

To settle in the design: whether `close_status` must be one of `statuses` or stands outside them, since no agent takes a closed ticket; that a workflow without the key keeps today's behaviour; that the approval check is not voided by this change, which is the close's own commit; what a pull-request repository's close (`closing`) does with it; how it meets `reserved_statuses` and the guard; and the RFC's text on the close (`docs/RFC/implementation-queues.md`), the manyhands-factory skill (the published `skills/` copy and the installed `.agents/skills/` copy) and this project's `workflow.toml`, whose change is a definition change the owner approves by its digest.

Tests: the close writes the workflow's status in the close commit; without the key the status is unchanged; a close that stops leaves it unchanged. The change is in `src/factory/`, so its tests run outside the factory before approval (AGENTS.md, "Factory workers").

Decided (owner, 2026-12-14): the closer route, not the dispatcher's. The owner was content with either the closer or the dispatcher setting `done`. This project's workflow renames the closer's last status `merge_ready` to `done`: `statuses` and `[actions] done = "close"` in `.manyhands/factory/workflow.toml`, `may_set: [done, changes_requested]` in `agents/closer.md`, the closer's steps in the `working-on-a-ticket` skill, the example of this project's workflow in the manyhands-factory skill (both copies), and `factory::project_tests`, which pins this project's definitions. No dispatcher code changes, so it needs no new pinned build: it takes effect when the owner approves the new digests (`factory approve --digest`).

Cost of this route: the closer sets `done` before the dispatcher merges, so a close that stops (a void approval, a conflict) leaves an unclosed ticket reading `done` until it is handed back. Tickets closed before the change keep `merge_ready`. The dispatcher's `close_status` key described above is not built now; it can be filed again if the stopped-close case matters.

Done outside the factory, since the factory's guard refuses an agent's change to the definitions: the change is made on this ticket's branch, the owner approves it, `ticket close` merges it, then the owner approves the digests.
