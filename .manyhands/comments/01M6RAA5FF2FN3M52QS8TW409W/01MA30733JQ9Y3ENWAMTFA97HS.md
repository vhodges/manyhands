---
id: 01MA30733JQ9Y3ENWAMTFA97HS
item_id: 01M6RAA5FF2FN3M52QS8TW409W
created_at: 2026-12-17T21:58:34.721918875Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Planning checkpoint, 2026-12-17 (planning session).

Base: main `0cea59d9`, merged into this branch (not rebased). No build or test was run for planning; reviewers listed the existing 2026-12-14 SSH test binaries with `--list` and read nextest's docs and source.

Documents, managed and published, each on its own branch: Cycle document `01MA2X10VJ3HDD8V50VV8B3MDJ` (docs/Cycles/wave-08-cycle-03-faster-regression.md), design `01MA2X1JFJAJ5Y148HR5C6VK12` (docs/plans/2026-12-17-wave-08-cycle-03-faster-regression-design.md), plan `01MA2X25T2XN6HHDDXC86QZ84Y` (docs/plans/2026-12-17-wave-08-cycle-03-faster-regression-implementation.md). Revision 3.

Owner decisions: the Cycle document's 1 to 10 (a session implements it; retries only for named flakes, each with a ticket; nextest for the regression suite only; gates: the eleven SSH targets in 25 minutes or less locally and Windows' regression run inside GitHub's cap; departures 1 to 4; tight-timing cases run alone, interruption cases one at a time; 16 threads first; the factory stopped for the measurements).

Reviews: round 1, source and feasibility (0 Blocking, 7 Important, 12 Minor) and contract and consistency (1 Blocking, 15 Important, 10 Minor), applied in revision 2; round 2, a scoped re-review (0 Blocking, 3 Important, 8 Minor), applied in revision 3, which has not been independently reviewed.

Open: the owner's approval, named edit E-1 (runner_options_regression), and the execution method. Implementation waits for Cycle 02 (vh-x0fx2) to merge.