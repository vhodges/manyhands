---
id: 01M9K6464ATJT19X2SJG9ZM8FX
item_id: 01M9EE16APYM6HHEE4M2N6DSK2
created_at: 2026-12-11T18:33:57.69591213Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Task 0 checkpoint, 2026-12-11: baseline, references and ledger.

Main: origin/main 6a8734a8 was already merged as 99e58670; the fetch found nothing new (no-op merge). Baseline cargo check --all-features --locked clean (57.53 s). The Cycle 06c session runs no cargo, so the build machine is this Cycle's.

References: every citation of design F-1 to F-24 holds at b7af5d57. Corrections C-1 to C-4 (none changes a decision): seven SandboxSpec literals in sandbox_tests and one HarnessSpec helper in config_tests take the new fields (decision 18); the binary's the_production_sandbox_check_names_only_the_check_that_failed pins the harness list ["claude"], which becomes the three built-ins (E-13, under decision 18).

Ledger: docs/plans/2026-12-11-wave-07-cycle-07b-harnesses-and-logins-execution.md (e722388b), with the pre-flight scan (one ruling, P-1: the verb and data-root counts move in two steps, 102 and 95 after Task 6, 103 and 96 after Task 8) and the exact names of the pre-existing tests each task runs. No test was run.