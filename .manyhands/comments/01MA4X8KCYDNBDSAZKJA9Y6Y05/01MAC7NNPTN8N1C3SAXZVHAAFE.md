---
id: 01MAC7NNPTN8N1C3SAXZVHAAFE
item_id: 01MA4X8KCYDNBDSAZKJA9Y6Y05
created_at: 2026-12-21T12:02:03.601988539Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Task 3 done (2026-12-21): vh-qvz7e's five tests now have hang bounds, not speed bounds: the SSH harness's watchdog 300 s (was 100), the CLI helper's per-call limit and the broken-pipe test 120 s (were 30), the promotion tests' waits 120 and 300 s (were 30), the helper-audit wait 60 s (was 10), each with its reason in code; `exits::launch` reports each step and the exit child's status (observation prefix 2120); and the Windows-only retry entry for the five is removed (commit `d1126641`). Tests on Linux by exact name, all ok: the three `quality2_f11_*` cases, `retirement_specfix_r2_lineage_corruption_stays_fail_closed`, `golden_path::the_golden_path` and the broken-pipe test; `nextest list` and `show-config test-groups` with the regression profile succeed; clippy and fmt clean. Task review approved.