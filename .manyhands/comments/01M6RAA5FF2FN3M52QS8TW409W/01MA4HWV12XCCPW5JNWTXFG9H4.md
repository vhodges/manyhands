---
id: 01MA4HWV12XCCPW5JNWTXFG9H4
item_id: 01M6RAA5FF2FN3M52QS8TW409W
created_at: 2026-12-18T12:26:48.29293889Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Task 4 (the measurements, K-6), 2026-12-18, at `025317f2` (Task 3's commit). Details in the ledger, commit `041497b8`.

Conditions (decision 10): the owner stopped the factory at 11:38Z. Its dispatcher stayed up with every worker idle and holding nothing (implementers and closer paused, harness_unavailable, which the owner will look at separately); 20-second samples showed no deckhand build in any run. Nothing else built or tested. Build first, separately: `cargo clean -p manyhands`, then `cargo nextest run --profile regression --all-features --locked --no-run`, 181.9 s.

The eleven SSH targets (decision 5's gate, 25 minutes or less): at 16 threads 702.5 s (11 min 43 s); at nextest's default (32) 610.2 s (10 min 10 s). Both 1,535 passed, no retry. Memory stayed comfortable in both (at least 41.5 GB available, swap flat, no swap-out), so both ran (decision 9). Gate met on the better run: 10 min 10 s, from 101 min serial. The 26 run-alone cases ran first, one at a time, about five minutes of each run.

The whole local regression suite at default threads: nextest 1,185.1 s (19 min 45 s), 9,010 passed, 2 skipped (ignored), no retry, no TIMEOUT; doctests 2.8 s (15 passed). With the build, 1,369.8 s (22 min 50 s), from 4 h 21 min on 2026-12-14.

Slowest (scripts/slowest-tests.py, K-5): six factory lib tests from 160 s to 320 s (each_step_finishes_once 320.2 s, the_close_action 310.4 s, after_a_run_publishes 244.9 s, the_rails 210.9 s, clearing 178.4 s, after_a_run_checks 160.3 s) and desktop a_large_body_opens_in_the_editor 230.9 s, the last test to finish. All are inside the 600 s stop. The 40 slowest are in the ledger.

The factory may restart. Next: Task 5 (AGENTS.md) and Task 6 (the workflows).