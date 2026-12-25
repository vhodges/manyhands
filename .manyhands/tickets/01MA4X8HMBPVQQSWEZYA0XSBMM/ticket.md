---
slug: vh-srrac
deps:
- 01MA4X8FVDZ4VH3KHZMAE4Q3Q6
cycle: '05'
wave: '08'
id: 01MA4X8HMBPVQQSWEZYA0XSBMM
title: 'Wave 08 Cycle 05: Coverage, a smaller platform test set and a time watch'
type: cycle
status: done
project: manyhands
team: core
closed_at: 2026-12-21T00:45:19Z
closed_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: ticket
---
Wave 08 Cycle 05 (docs/Waves/wave-08-fast-feedback.md). Planned with the owner in chat on 2026-12-18: Wave 08 gains Cycles 04 to 06, in the owner's order of priority: the platform failures first, then coverage tooling and a smaller test set for the slow platforms, then the platforms' speed. The Wave document's sections for them are added in its next save. The owner is content with the local regression suite (22 min 50 s) and the 11 SSH-harness targets (10 min 7 s) as Cycle 03 left them, and wants them kept from creeping back up. Depends on Cycle 04, so that coverage is measured on a suite that passes everywhere.

This ticket is also the coverage-tool ticket the owner asked for on 2026-12-18 (no earlier ticket for it was found), folded into this Cycle by the owner's choice.

Why: GitHub's hosted Windows and macOS runners are slow. Windows' library tests took 13.3 s each on average against 1.98 s on Linux x86_64, and macOS's whole run would take 3.5 to 4 hours. Running fewer tests on those platforms, without giving up much coverage, shortens their runs, if a measurement shows what each test covers.

Scope:

- A coverage tool (for example `cargo-llvm-cov`, which runs under nextest) in Devenv, a documented command, and a baseline measured on Linux and recorded: lines and regions covered by the whole regression suite and by each test binary.
- A smaller Windows and macOS test set chosen from that measurement: it keeps every test of code that differs by platform (`cfg` gates, paths, the file system, processes, terminals, the SSH agent) and leaves out tests whose code is the same everywhere and that Linux's nightly run already covers. Its coverage against the whole suite's is measured and recorded, and what it leaves out is named. It is a nextest profile or filter, and Build's Windows and macOS regression runs use it, with a way to run the whole suite there on dispatch.
- A time watch on the nightly Regression run (the owner's choice, 2026-12-18): it writes each test binary's total and the 40 slowest tests to the run's summary page, and raises a warning annotation, not a failure, when the 11 SSH-harness targets or the whole run go over a budget kept in the repository (about 1.25 times the measured times; GitHub's times vary by about 20%).

Acceptance:

- The coverage command runs through Devenv and its baseline is recorded.
- The smaller set's coverage, its run time on Windows and macOS, and what it leaves out are recorded, and the owner accepts the trade.
- A nightly run shows the summary, and a budget set below the measured time raises the warning (checked once, then set back).
