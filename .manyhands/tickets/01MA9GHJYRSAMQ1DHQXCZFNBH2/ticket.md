---
slug: vh-qvz7e
id: 01MA9GHJYRSAMQ1DHQXCZFNBH2
title: 'Windows: four regression tests outrun their deadlines under load'
type: defect
status: done
project: manyhands
team: core
closed_at: 2026-12-21T21:14:17Z
closed_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: ticket
---
Filed from Wave 08 Cycle 04 (vh-bj81s, `01MA4X8FVDZ4VH3KHZMAE4Q3Q6`) with the owner's go-ahead on 2026-12-20 (that Cycle's decision 23), for Wave 08 Cycle 06 (vh-smwk9), which works on Windows' speed.

Evidence: Build run 50577753475 (`suite=regression platforms=all` at `2445ef27` on the Cycle 04 branch; GitHub's free windows-2022 runners, the regression profile in six partitions). `mutation_remote`'s `retirement_specfix_r2_lineage_corruption_stays_fail_closed` was killed by the SSH harness's fixed 100 s watchdog (`tests/support/ssh_harness.rs` about 270); it took 72 s in the lighter filtered run 50514040905. `e2e`'s `golden_path::the_golden_path` failed when one CLI call ran past the 30 s per-call limit (`tests/support/cli.rs` about 199-207); it takes 50 s in all on Windows and passed in Build `suite=ci`. `document_promotion`'s `quality2_f11_does_not_adopt_reclaimed_owner` stopped after its observation 5, waiting 30 s at `b_held.recv_timeout` (`tests/document_promotion/quality.rs` about 250) for the foreign refresh to reach its persist hook; the pre-Cycle inventory run 50365398322 failed the same way, and it passed in 32 s in run 50514040905. `quality2_f11_preserves_active_child_handoff` stopped at `exits::launch(..., 10)` (`quality.rs` about 262), in the separate promotion-exit process's checks, with no 30 s wait run out. All four pass on Linux and macOS. The SSH harness keeps only observation lines, so the two promotion cases' panics are not in the log.

Meanwhile each is retried (up to two) on Windows only, in `.config/nextest.toml`'s regression profile, with this ticket; the entry goes when this is fixed (AGENTS.md).

Expected: make each fit Windows' runners (faster setup, or deadlines that detect hangs rather than measure speed, with the reason in code); have the SSH harness keep a failing case's panic, and find what fails in `quality2_f11_preserves_active_child_handoff`; remove the retry entry. Check: Build `suite=regression platforms=x86_64-pc-windows-msvc` passes them without retries.