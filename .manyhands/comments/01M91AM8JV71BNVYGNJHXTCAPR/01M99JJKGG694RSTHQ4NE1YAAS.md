---
id: 01M99JJKGG694RSTHQ4NE1YAAS
item_id: 01M91AM8JV71BNVYGNJHXTCAPR
created_at: 2026-12-08T00:59:15.196449386Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Planning checkpoint, 2026-12-07. Cycle 06 (this ticket) is planned as the dispatcher's foundations; the rest of the dispatcher is Cycle 06b (vh-ydygm), filed today.

Base: `origin/main` `42fd4ff0` merged into this branch as `56a9e0e9` (merged, not rebased; pushed). Nothing was built or run: no cargo command, no test.

Documents (managed documents, each on its own branch, published): Cycle document `01M999J779MM7KKNHYNEGR7VHZ` (docs/Cycles/wave-07-cycle-06-dispatcher-foundations.md), design `01M999J875TP4688RBGRS8NT7W` and plan `01M999J972RWMFD8Y3J9GHES7D` (docs/plans/2026-12-07-wave-07-cycle-06-dispatcher-foundations-{design,implementation}.md). Revision 1: `21731471`, `c052b0f3`, `db4fb803`. Revision 2: `4892ee5f`, `daa60cdf`, `15a126fe`. Revision 3: `3eff7819`, `8892a7ef`, `adb6e8b6`, not independently reviewed.

Owner decisions of 2026-12-07: 1 two Cycles (this ticket first, Cycle 06b after); 2 setup adopts the operator's `git clone`; 3 the CI rule confirmed at setup; 4 workers named in factory.toml (a team; no single quote); 5 workers sign comments with their role (Cycle 08); 6 `factory clear`, `status --watch` and `--id` move to 06b; 7 one SSH case here (setup's host approval and the first poll); 8 poll interval 300 s; 9 the test seam for publication moves to 06b; 10 `changed_since` is the ticket's own work (the guard's rule 3 reused); 11 `factory setup` and `factory run` keep the terminal's prompts under `--json`; 12 polls' request records accepted, with a follow-up ticket to prune them; 13 a factory directory others can read is refused.

Reviews: revision 1 had three independent reviews (source and feasibility: 2 Blocking, 6 Important, 22 Minor; contract and consistency: 3 Blocking, 20 Important, 27 Minor; adversarial: 1 Blocking, 11 Important, 22 Minor), each finding checked against the source before it was applied. Revision 2: a scoped re-review with an adversarial lens (0 Blocking, 8 Important, 24 Minor), each finding checked against the source before revision 3 applied it. Recording and the dispatcher's loop drew findings in both rounds, so plan Tasks 3 and 7 are test-first with a design checkpoint.

Open for the owner: approve the documents, the two new result codes (`platform_unsupported`, `factory_running`), the named test edits E-1 to E-12, the execution method, and authorize implementation. Proposed execution: subagent-driven, Sonnet 5.5 at high effort as the implementer, the most capable model for the task reviews of Tasks 3, 6 and 7 and for the final review.