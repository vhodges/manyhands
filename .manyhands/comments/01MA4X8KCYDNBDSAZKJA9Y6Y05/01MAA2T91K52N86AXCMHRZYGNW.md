---
id: 01MAA2T91K52N86AXCMHRZYGNW
item_id: 01MA4X8KCYDNBDSAZKJA9Y6Y05
created_at: 2026-12-20T15:58:42.370121549Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Note from Wave 08 Cycle 05 (vh-srrac), approved 2026-12-20 (its documents on main: docs/Cycles/wave-08-cycle-05-coverage-and-platform-set.md and the design and plan beside it). It changes this Cycle's assumptions in five ways.

1. The nightly Regression run's timeout is now Cycle 05's (its decision 6): it becomes 240 minutes, after the nightly of 2026-12-20 (run 50615983719) was cut off at 165 minutes on a runner 1.8 times slower than usual. Build's matrix timeouts stay this Cycle's.

2. Windows and macOS Build regression runs will run a smaller test set by default (a per-platform `default-filter` in the regression profile), and `--field whole=true` runs every test there. This Cycle measures that set; a whole run, which Cycle 05 does not measure, needs its own partitions and timeouts.

3. Windows' and macOS's `regression_timeout` is still 345 minutes against jobs of 65 to 91 minutes (Build run 50615081947), so "inside its timeout" is loose there until this Cycle sets them from measured runs.

4. AGENTS.md's "Windows' regression run does not fit that yet (vh-nnt39)" stays for this Cycle to remove.

5. Build's Linux x86_64 `regression_timeout` (165 minutes) can still cut off a run on a slow runner (about 190 minutes); Cycle 05 leaves it here (its L-5).

A follow-up comment at Cycle 05's close will give the set's measured Windows and macOS times.