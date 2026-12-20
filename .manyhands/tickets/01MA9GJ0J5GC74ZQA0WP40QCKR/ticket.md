---
slug: vh-3sb0p
id: 01MA9GJ0J5GC74ZQA0WP40QCKR
title: 'Factory: the imported-login row of the_login_reaches_the_harness failed in prepare on Linux aarch64'
type: defect
status: open
project: manyhands
team: core
manyhands_managed: true
manyhands_kind: ticket
---
Filed from Wave 08 Cycle 04 (vh-bj81s, `01MA4X8FVDZ4VH3KHZMAE4Q3Q6`) with the owner's go-ahead on 2026-12-20 (that Cycle's decision 23).

Evidence: in Build run 50577753475 (aarch64-unknown-linux-gnu, GitHub's runner, at `2445ef27` on the Cycle 04 branch) `factory::host_tests::the_login_reaches_the_harness` failed one row at `src/factory/host_tests.rs` about 5930: "an imported login is imported in prepare: the run ended Failed(PrepareFailed), not Exited(0)"; its other rows passed in the same process. It passed on aarch64 in the inventory run 50365398322 and in the nightly, and on Linux x86_64 in the same run and locally. The failure is in the prepare stage, not in Cycle 04's change to the harness and sign-in launches (they now close inherited descriptors), which the earlier rows went through. The run's log was not printed; Cycle 04 (Task 7e) makes that row's failure print it. Build's regression test step runs under PowerShell on every platform since `012670a4`.

Meanwhile the test is retried (up to two) in `.config/nextest.toml`'s regression profile, with this ticket; the entry goes when this is fixed (AGENTS.md).

Expected: from the next failure's log, find why prepare fails on that runner (load, or a difference of its environment) and fix it; remove the retry entry.