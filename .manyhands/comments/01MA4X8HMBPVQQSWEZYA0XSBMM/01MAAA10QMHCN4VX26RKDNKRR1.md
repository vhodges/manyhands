---
id: 01MAAA10QMHCN4VX26RKDNKRR1
item_id: 01MA4X8HMBPVQQSWEZYA0XSBMM
created_at: 2026-12-20T18:04:43.100888126Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Task 5 done (2026-12-20): the coverage baseline (K-2). The whole regression profile ran instrumented at `c6b50e6a` in its own systemd user unit with the factory stopped: 9,030 tests, 9,029 passed, in 20 min 25 s (5.5 GB peak); the report took 6 min (9 GB peak).

The whole suite covers, of product code (test code excluded): lines 183,379 of 194,769 (94.2%), regions 292,915 of 322,484 (90.8%), functions 20,369 of 23,169 (87.9%). Per binary (each tally includes the instrumented CLI): the library 77.3% of lines, the desktop 55.7%, `cli` 49.7%, `mutation_remote` 47.1%, `cli_remote` 45.6%, `e2e` 30.9%; the full table is in the execution ledger.

Losses: the one failure, `factory::check_tests::the_sandbox_hides_the_host`, is the instrumentation's (LLVM's runtime sets `__LLVM_PROFILE_RT_INIT_ONCE`, which the sandbox check rightly flags); recorded and its group protected. 27 profiles from children with a cleared environment are in no group; doctests and branches are not measured. Next: Task 7, the selection, after its tools' review.