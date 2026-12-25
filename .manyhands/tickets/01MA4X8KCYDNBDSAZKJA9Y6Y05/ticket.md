---
slug: vh-smwk9
deps:
- 01MA4X8HMBPVQQSWEZYA0XSBMM
cycle: '06'
wave: '08'
id: 01MA4X8KCYDNBDSAZKJA9Y6Y05
title: 'Wave 08 Cycle 06: Faster regression runs on Windows and macOS'
type: cycle
status: done
project: manyhands
team: core
closed_at: 2026-12-21T21:12:34Z
closed_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: ticket
---
Wave 08 Cycle 06 (docs/Waves/wave-08-fast-feedback.md). Planned with the owner in chat on 2026-12-18: Wave 08 gains Cycles 04 to 06, in the owner's order of priority: the platform failures first, then coverage tooling and a smaller test set for the slow platforms, then the platforms' speed. The Wave document's sections for them are added in its next save. The owner is content with the local regression suite (22 min 50 s) and the 11 SSH-harness targets (10 min 7 s) as Cycle 03 left them, and wants them kept from creeping back up. Depends on Cycle 05, whose smaller test set this Cycle measures.

Takes vh-nnt39's speed part (Cycle 03's decision 15 moved its Windows gate there) and closes vh-nnt39. Windows' library tests took 13.3 s each on average (median 3.6 s) against 1.98 s (median 0.43 s) on Linux x86_64, while its fastest tenth took 0.012 s, so the time is the tests' own work (Git processes, the file system), not nextest's process start-up. macOS was on course for 3.5 to 4 hours when Cycle 03's run was cancelled at 49%.

Scope, each measured before it is kept:

- Windows: the work and temporary directories on a Dev Drive or outside Microsoft Defender's real-time scan, and Git's settings for the runner (for example `core.fscache`).
- Test threads above the core count where the tests wait on processes and the disk.
- Building once and sharing the test archive across a platform's partitions (`cargo nextest archive`), and the number of partitions per platform.
- A measured Build `regression` run on each platform, and each matrix entry's `regression_timeout` set from it (Cycle 03's R-10: about 1.5 times the measured time, never above 345 minutes).

Acceptance:

- Every platform's regression run fits its timeout, with the before and after times recorded.
- AGENTS.md's "Windows' regression run does not fit that yet (vh-nnt39)" is gone, and vh-nnt39 is closed.
