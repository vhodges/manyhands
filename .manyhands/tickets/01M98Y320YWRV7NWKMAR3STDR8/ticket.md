---
slug: vh-bctbr
queue: implementation
priority: 2
assignee: Vince Hodges <vince@imbas.ca>
id: 01M98Y320YWRV7NWKMAR3STDR8
title: validate_context spreads a comment's invalidity down its reply chain in quadratic time
type: defect
status: merge_ready
project: manyhands
team: core
closed_at: 2026-12-13T22:19:09Z
closed_by: Manyhands Factory <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: ticket
---
`validate_context` (`src/canonical.rs`, near line 780) marks every reply under an invalid comment invalid with a loop that rescans the chain, so it costs O(depth squared) when a long chain's first comment is invalid (for example when a person deletes or breaks the root comment of a deep thread).

Measured in release by the Cycle 05 batch B reviewer: 0.23 s at 2,000 comments and 4.8 s at 8,000, about 30 s at 20,000. Every reader of that ticket pays it: index refresh, poll, `comment list`, and the factory's guard.

Why now: the factory (Wave 07 Cycles 05 to 07) lets each passed run lengthen a reply chain by up to 1,000 comments, so deep chains become likely; Cycle 05 made the readers iterative (decision 18) so they no longer overflow the stack, and this is the same family of failure in time rather than stack.

Expected: linear time. Fix: one walk outward from the invalid comments over a parent-to-children map.

Evidence: the Wave 07 Cycle 05 execution ledger (`docs/plans/2026-12-06-wave-07-cycle-05-guard-and-approval-check-execution.md`, vh-j4qek), the follow-ups noted under Task 9; the batch B review in Cycle 05's SDD workspace.