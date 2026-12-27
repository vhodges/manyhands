---
slug: vh-nnt39
id: 01MA4SJ5AVCDBZFV1F0VX0H22P
title: 'Windows'' regression run: 237 failures in its first 1,749 tests, and too slow for Build''s timeout'
type: defect
status: done
project: manyhands
team: core
closed_at: 2026-12-21T21:13:33Z
closed_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: ticket
---
Filed from Wave 08 Cycle 03 (vh-necew, `01M6RAA5FF2FN3M52QS8TW409W`) with the owner's go-ahead on 2026-12-18 (Cycle 03 decision 16), from its GitHub evidence runs on `775733e8`: Regression https://github.com/vhodges/manyhands/actions/runs/50295744610 and Build (regression, all) https://github.com/vhodges/manyhands/actions/runs/50295750329; details in Cycle 03's execution ledger (docs/plans/2026-12-17-wave-08-cycle-03-faster-regression-execution.md, "Task 7: the results").

With vh-648rh fixed on Cycle 03's branch, Windows compiled every test target with `--all-features` for the first time and ran under nextest. The owner had the run cancelled at 14:33Z after 101 minutes of tests: 1,749 of 9,010 had run and **237 had failed** (235 in the lib: closure, context retirement, local sync, discovery, polling, promotion, read freshness, factory workflow parsing; and `cli_remote`'s `c5_interruption_lost_stdout_of_resolve_local` and `c5_interruption_lost_stdout_of_sync_local`). The full list is in the job's log (job `x86_64-pc-windows-msvc` of run 50295750329).

**Too slow**: Windows' lib tests took 13.3 s each on average (median 3.6 s) against 1.98 s (median 0.43 s) on Linux x86_64, while its fastest tenth took 0.012 s, so the time is the tests' own work (Git processes, the file system), not nextest's process start-up. The whole suite would run far past Build's 345-minute job timeout on a 4-vCPU runner. Cycle 03's decision 15 (2026-12-18) moved its Windows gate here: Windows' regression run must finish inside the timeout.

Expected, in order: the Windows failures fixed (some may be one cause, such as paths or line endings; related: vh-8ntfh, e2e's collaborator journey refused on Windows, and vh-g2tw6, Windows clippy, which also lists unused imports left by Unix-only tests); then the run made to fit: nextest's `--partition hash:k/N` across several Windows jobs in Build's matrix, more test threads if the tests wait on processes and the disk, or both; then a measured Build `regression` run on Windows, its job timeout set from it (Cycle 03's R-10: about 1.5 times the measured time, never above 345).

Related: vh-8wpw1 is macOS's counterpart (73 failures under cargo test in Cycle 02's run).