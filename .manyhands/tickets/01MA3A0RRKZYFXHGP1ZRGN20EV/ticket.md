---
slug: vh-a7mda
queue: implementation
priority: 10
worker: Lovelace <noreply@manyhands.invalid>
worker_since: 2026-12-25T20:21:50Z
id: 01MA3A0RRKZYFXHGP1ZRGN20EV
title: 'Skills: two clarity points the e2e journeys showed'
type: task
status: merge_approved
project: manyhands
team: core
manyhands_managed: true
manyhands_kind: ticket
---
Found by Wave 08 Cycle 02 (vh-x0fx2, `01M4R1K5VRSRXFM58VQCTQ9F3W`), which made Build a dispatched four-platform workflow; filed with the owner's go-ahead on 2026-12-17. Task 0 compared Wave 08 Cycle 01's record steps (vh-4nrmr's review-ready comment) with the published skills: every answer matched, so no skill was wrong (that Cycle's departure 4), but two passages were easy to misread.

1. `skills/manyhands-comments/SKILL.md`, "What the answer tells you": the table's first column "You see" lists outcome and code together ("`partial`, `unlock_required`, exit 4"); Cycle 01's implementer first read `partial` as the code. Head the column "`outcome`, `code`" or spell the pairs out.

2. `skills/manyhands-keys-and-hosts/SKILL.md`, "A changed host key": it does not say how the write that stopped at `host_replacement_required` finishes. `tests/e2e/refusals.rs:113` shows it: after `host replace`, the same request sent again (here without `--confirm`) completes the close. Say so, and which form of the retry the tickets skill's stopped-close steps expect.

Edit under `skills/`, refresh the installed copies with `skills install --target agents --scope project --confirm`, and run the drift test, as AGENTS.md's Structure section says.