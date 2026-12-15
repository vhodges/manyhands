---
slug: vh-0rzwt
assignee: Vince Hodges <vince@imbas.ca>
queue: implementation
priority: 27
worker: Dijkstra <noreply@manyhands.invalid>
worker_since: 2026-12-15T16:40:30Z
id: 01M9V3JRCZQNMQK8B11ECG1NTR
title: Nothing drops an unpublished local commit from a closed ticket's branch
type: gap
status: changes_requested
manyhands_managed: true
manyhands_kind: ticket
---
My `comment add` on vh-w4cqb committed the comment locally (`6765e540`) before its publication met the branch the close had deleted (`remote_branch_deleted`). After the request was cancelled and the operation abandoned, `context retire` refused with `external_change` (the branch held work not in main), `item republish` refuses a closed ticket, and only a Git reset of the local branch, by the owner, let the retirement through.

Decided (owner, 2026-12-14): Option 1. The other options are not taken.

Option 1 (decided): a comment or save on a ticket whose closure the fetch shows on the remote's main answers `ticket_closed` before anything is committed (it checks after the fetch, as it already checks a locally known closure).

Option 2: `context retire` of a closed ticket whose local branch is ahead of main offers a confirmed discard: the preview lists the commits it would drop, a person confirms.

Option 3: both.

Related: vh-0aka2 (retiring a closed ticket drops commits on its deleted branch's stale remote tip without listing them).