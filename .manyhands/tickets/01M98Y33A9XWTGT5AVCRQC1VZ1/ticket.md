---
slug: vh-yh1jn
queue: implementation
priority: 1
assignee: Vince Hodges <vince@imbas.ca>
id: 01M98Y33A9XWTGT5AVCRQC1VZ1
title: Human comment list output grows with the square of reply depth
type: defect
status: merge_ready
project: manyhands
team: core
closed_at: 2026-12-13T22:10:17Z
closed_by: Manyhands Factory <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: ticket
---
The human-readable `manyhands-cli comment list` (`src/bin/manyhands-cli/human.rs`, near line 513) indents each reply two spaces per level, so its output grows with the square of a thread's depth: a 20,000-deep chain prints about 400 MB.

Why now: the factory (Wave 07 Cycles 05 to 07) lets each passed run lengthen a reply chain by up to 1,000 comments, so very deep threads become likely; Cycle 05 made the comment readers iterative (decision 18), which makes such threads readable at all.

Expected: output linear in the number of comments. Fix: cap the indentation (for example at a fixed depth, showing the level as a number beyond it) or show depth without leading spaces past a limit. `--json` output is unaffected.

Evidence: the Wave 07 Cycle 05 execution ledger (`docs/plans/2026-12-06-wave-07-cycle-05-guard-and-approval-check-execution.md`, vh-j4qek), the follow-ups noted under Task 9; the batch B review in Cycle 05's SDD workspace.