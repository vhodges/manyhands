---
slug: vh-0aka2
queue: implementation
priority: 10
worker: Dijkstra <noreply@manyhands.invalid>
worker_since: 2026-12-27T21:56:04Z
id: 01M8KFT0XX5134VZP40E00XNTZ
title: Retiring a closed ticket drops commits on its deleted branch's stale remote tip without listing them
type: defect
status: changes_requested
project: manyhands
manyhands_managed: true
manyhands_kind: ticket
---
Found in vh-ssepw's final review (Wave 06 Cycle 05, execution Ruling 15-4). When a ticket reads `closed` and its remote branch was observed deleted at a tip `R` other than the local branch's tip `L`, `context retire` and `poll once --retire-completed` retire the context on `L`'s content proof alone. If `R` holds commits the primary does not (someone pushed to the branch before the forge deleted it), the retirement removes the worktree, the local branch and the tracking ref without listing them, and nothing else in this clone references those commits.

`context cleanup` already handles this case: its preview's `unheld` joins `R`'s entries with `L`'s when the branch was observed deleted at an `R` other than `L` (Cycle 05 design CC7 and R-43, Ruling 8-7). The poll's dispositions read only `L` (design Part D), so such a ticket still reads `closed` and is offered for retirement. The reviewer named closed tickets; check whether a `promoted` document's retirement has the same gap.

Options: give the poll's detection and the retirement R-43's check, so that a closed ticket whose stale `R` holds content the primary lacks reads `unheld` and goes to `context cleanup`'s confirmed preview; or have the retirement refuse and name the cause. Either changes what the poll reports, so lay the options out for the owner before planning.

Tests per AGENTS.md: one table-driven library test in `context_retirement` (`R` equal to `L`; `R` other than `L` and held by the primary; `R` other than `L` and not held), with an injected clock and a local remote. No new SSH case: the transport does not change.

Owner decision, 2026-12-27: the first option. The poll's detection and the retirement take `context cleanup`'s R-43 check, so that a closed ticket whose stale remote tip `R` holds content the primary lacks reads `unheld` and goes to `context cleanup`'s confirmed preview instead of being retired. Check a promoted document's retirement for the same gap, as above.
