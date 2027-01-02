---
slug: vh-j01tj
queue: implementation
priority: 10
worker: Dijkstra <noreply@manyhands.invalid>
worker_since: 2027-01-02T18:29:11Z
id: 01MAD3PR8MYC347ZYRS4FVWVT0
title: Flakes seen once in Wave 08 Cycle 06's final runs (Linux factory sandbox tests, a Windows desktop scheduler test)
type: defect
status: changes_requested
project: manyhands
team: core
manyhands_managed: true
manyhands_kind: ticket
---
Filed from Wave 08 Cycle 06 (vh-smwk9, `01MA4X8KCYDNBDSAZKJA9Y6Y05`) with the owner's go-ahead on 2026-12-21 (that Cycle's decision 21): tests that failed once in its final Build runs and passed when the job was rerun (decision 20). None was retried by the regression profile, and none has a retry entry: adding one needs the owner's OK (AGENTS.md).

Linux x86_64 only (Linux aarch64 passed them in the same runs): `manyhands` `factory::host_tests::nothing_outlives_a_run` (Build 50851764064, job 1/5: "K-8 end before the harness's processes exist: the run ended Failed(PrepareFailed) before pasta-started appeared"; it also failed in Cycle 06's trial with 8 threads), `factory::host_tests::a_run_and_its_stages` (50851764064 4/5 and 50851769652 4/5: "K-7 … pasta starts but cannot set itself up: the run ended Failed(PrepareFailed), not Failed(HarnessFailed)" and "K-7 info and marker files of an earlier run are removed before each spawn: pack did not run"), `factory::host_tests::the_design_checkpoint` (50851769652 5/5, panicked at `src/factory/host_tests.rs:4646`; it was one of vh-pb7rv's) and `repository::transport::operation::registry_tests::a_call_keeps_its_lock_on_the_registry_across_reads_and_opens` (50851769652 4/5, panicked at `src/repository/transport/operation_registry_tests.rs:465`).

Windows: `bin/manyhands` `desktop::services::preempt::tests::preemption_table` (50851764064 6/6: "ObserveHost: an Ok did not end it", a cancel seen twice; near vh-ewntb's desktop scheduler flakes).

Context: since Cycle 06 every platform's regression suite is split with nextest's `slice:` partitions (Linux x86_64 and aarch64 into 5 jobs each), so these tests now run beside different neighbours than in the single Linux job before. All passed in Cycle 05's two runs.

Expected: find each cause (load, the sandbox's start under concurrency, the scheduler race) and fix it, or, with the owner's OK, a retry entry with this ticket in the meantime.

Queued at 10 by the owner on 2027-01-02. This ticket's comments add later occurrences. A factory worker cannot start a sandbox that uses the network, so the real-sandbox tests here (those that begin with `sandbox_or_skip`) skip inside it: work from the code, the failures recorded here and the tests that do run there, and say in the review-ready comment which sandbox tests must be run outside the factory before approval (AGENTS.md, "Factory workers").
