---
slug: vh-3pemh
id: 01M9RVP3WGPYRQRCK54VM4GAJH
title: A factory close should set a done status just before it merges
type: gap
status: open
manyhands_managed: true
manyhands_kind: ticket
---
A ticket the factory closes keeps the status its closer last set. This project's workflow (`.manyhands/factory/workflow.toml`) ends at `merge_ready`, whose action is `close`, and the dispatcher's "Close ticket" commit adds only `closed_at` and `closed_by`. So vh-yh1jn and vh-bctbr, which the factory closed on 2026-12-13 (Wave 07 Cycle 08b, vh-w8n63), read `merge_ready` on main. A closed ticket should read `done`.

Wanted: a workflow key that names the status a close writes, for example `close_status = "done"`. The dispatcher sets it in its "Close ticket" commit, with `closed_at` and `closed_by`, just before it merges the branch into the primary. The status is then `done` only when the close happens; a close that stops (a void approval, a conflict) leaves the status as it was.

To settle in the design: whether `close_status` must be one of `statuses` or stands outside them, since no agent takes a closed ticket; that a workflow without the key keeps today's behaviour; that the approval check is not voided by this change, which is the close's own commit; what a pull-request repository's close (`closing`) does with it; how it meets `reserved_statuses` and the guard; and the RFC's text on the close (`docs/RFC/implementation-queues.md`), the manyhands-factory skill (the published `skills/` copy and the installed `.agents/skills/` copy) and this project's `workflow.toml`, whose change is a definition change the owner approves by its digest.

Tests: the close writes the workflow's status in the close commit; without the key the status is unchanged; a close that stops leaves it unchanged. The change is in `src/factory/`, so its tests run outside the factory before approval (AGENTS.md, "Factory workers").