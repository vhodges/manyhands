---
id: 01MA2TZGX90RNFG6AMYG2X0M8W
item_id: 01M4R1K5VRSRXFM58VQCTQ9F3W
created_at: 2026-12-17T20:27:03.683451804Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Planning checkpoint, 2026-12-17 (planning session).

Base: main `2f36d5cc`, merged into this branch (not rebased). No build or test was run for planning; read-only `gh` queries and `actionlint` (by the reviewer) only.

Documents, managed and published, each on its own branch: Cycle document `01MA2P44YM7ME3PMQ8KDGCG81F` (docs/Cycles/wave-08-cycle-02-ci-and-regime.md), design `01MA2P4Q7HZVAYG4YEJARAH3XW` (docs/plans/2026-12-17-wave-08-cycle-02-ci-and-regime-design.md), plan `01MA2P59D49VSTNTCFJXXYJGP3` (docs/plans/2026-12-17-wave-08-cycle-02-ci-and-regime-implementation.md). Revision 3 at `2f6727e7`, `94e1d5de`, `bf001680`.

Owner decisions: the Cycle document's 1 to 14 (a session implements it; Rust pinned by packaging/tool-versions.env with a check; the pre-release runs are information; the desktop release lint nightly and in Build; the area's own tests at review-ready; a green CI run gates review-ready, checked by the approver for factory tickets; CI on every branch, locked down; departures 1 to 4; Windows' cap a known limit; build time: free fixes then ask; e2e failure ownership; Windows lint warnings a follow-on ticket).

Reviews: round 1, source and feasibility (1 Blocking, 9 Important, 11 Minor) and contract and consistency (2 Blocking, 10 Important, 12 Minor), applied in revision 2; round 2, a scoped re-review (0 Blocking, 2 Important, 14 Minor), applied in revision 3, which has not been independently reviewed.

Open: the owner's approval and the execution method (inline or subagent-driven). Implementation waits for Cycle 01 (vh-4nrmr) to merge.