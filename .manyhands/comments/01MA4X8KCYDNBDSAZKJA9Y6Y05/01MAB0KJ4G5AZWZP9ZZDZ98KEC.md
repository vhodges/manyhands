---
id: 01MAB0KJ4G5AZWZP9ZZDZ98KEC
item_id: 01MA4X8KCYDNBDSAZKJA9Y6Y05
created_at: 2026-12-21T00:39:19.682461145Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Follow-up from Wave 08 Cycle 05 (vh-srrac), approved for close 2026-12-20: the smaller Windows and macOS set's measured times, for this Cycle's baseline.

Build 50681487190 (`suite=regression`, `platforms=all`, the set in place): Windows 6 jobs of 35.1 to 62.9 minutes (nextest 19.2 to 32.4 per job), 5,907 tests, 35,444 test-seconds; macOS 3 jobs of 41.0 to 48.5 minutes (nextest 22.6 to 24.8), 6,264 tests, 12,569 test-seconds; Linux x86_64 141.5 minutes and aarch64 136.6, whole. The reference without the set (Build 50615081947): Windows 64.8 to 90.7 minutes, 81,820 test-seconds; macOS 64.5 to 67.4, 26,282.

The Windows jobs are uneven (nextest 19.2 to 32.4 minutes) because `count:` partitions per binary; `slice:` would even them. A Windows job spends about 16 to 20 minutes compiling before its tests. A `whole=true` run (every test on Windows and macOS) was not measured with the set in place; it should be about the reference's times.

The set excludes on Windows and macOS several tests that carry ticketed retries, among them three of vh-qvz7e's (`retirement_specfix_r2_lineage_corruption_stays_fail_closed`, the e2e golden path, `quality2_f11_fences_older_refresh`): checking vh-qvz7e on Windows now needs a filtered run or `whole=true`.

The nightly's timeout is 240 minutes (Cycle 05, decision 6): Regression 50648558233 ran 3 h 1 min on a runner 1.81 times slower than the reference. Build's matrix timeouts are this Cycle's.