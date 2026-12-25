---
id: 01MA4D88RSBMGF0PSAS6H4MT8G
item_id: 01M6RAA5FF2FN3M52QS8TW409W
created_at: 2026-12-18T11:05:39.274878147Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Task 0 (baseline), 2026-12-18. Implementation started (decisions 11 and 12): Cycle 02 (vh-x0fx2) is merged. Execution inline, by this session. Ledger: docs/plans/2026-12-17-wave-08-cycle-03-faster-regression-execution.md on this branch.

Main `ed153223` merged into the ticket branch (not rebased): HEAD `01b7eb35` before, `762caf2d` after, no conflict. The design's Baseline Facts hold at that base: F-2's and F-3's lines in tests/support/ssh_harness.rs, every F-4 case name, and F-10's three places for the old regression command (AGENTS.md:64, regression.yml:79, build.yml:184), which is nowhere else.

Count baseline (K-7), before any harness change: the eleven SSH targets built in 2 min 55 s (cold, own target/), then each target's `cargo test --all-features --locked --test <target> -- --list` counted raw: ssh_fixture 35, cli_remote 167, ssh_transport 124, remote_observation 15, remote_synchronization 70, remote_merge_recovery 29, mutation_remote 811, comment_publication 41, remote_polling 88, document_promotion 78, ticket_closure 77; 1,535 in all, equal to the planning counts.

Baselines: local, the 2026-12-14 full suite (15,669 s with the build, factory stopped) and the 2026-12-08 SSH run (6,088 s), not rerun. GitHub, Cycle 02's Build (regression, all) run 50184697828: Linux x86_64 274.8 min, Linux aarch64 hit the 345-minute timeout, macOS aarch64 296.0 min, Windows no tests (vh-648rh). Regression has not run yet; its first nightly is 2026-12-19 05:17Z.

Owner decisions in execution, 2026-12-18: 13, file both flake tickets of the Cycle document's notes (Task 3); 14, fold vh-648rh's fix into this Cycle, so Windows' Build regression run tests something. The fix is named edit E-2: three unconditional imports of the Unix-only FolderMode and superuser (retire_tests.rs:33, polling_privacy_tests.rs:104, quit_tests.rs:27) gated on Unix, and polling_privacy, whose read-only drafts folder is a Unix mode, made #[cfg(unix)]. Only a Windows Build run shows whether other errors hid behind those three.

Status in_progress. No test has run yet.