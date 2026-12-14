---
slug: vh-k80r9
assignee: Vince Hodges <vince@imbas.ca>
queue: implementation
priority: 11
worker: Lovelace <noreply@manyhands.invalid>
worker_since: 2026-12-14T15:32:24Z
id: 01M9TFF3X1VWJXZV0KW2Q5N3XE
title: 'harnesses_and_sandbox_paths fails inside a factory worker: it assumes /sys exists'
type: defect
status: merge_approved
manyhands_managed: true
manyhands_kind: ticket
---
`factory::config_tests::harnesses_and_sandbox_paths` fails every time inside a factory worker, alone or in the fast tier (Wave 07 Cycle 08b: run 4, and S-4's report on vh-k5y25, run 40). Panic at `src/factory/config_tests.rs:1358`, "1 wrong", row "the system folders": got `sandbox_paths[0,1,3,4,5,6,7]` refused, want all eight. Outside the factory it passes.

Cause: the row (`config_tests.rs` ~1570, Linux only) checks the real system folders `/proc`, `/proc/self`, `/sys`, `/dev`, `/run`, `/tmp`, `/` and a link to `/proc`. `refuse_with` (`src/factory/config.rs`) leaves out an entry that does not exist (`NotFound`: neither mounted nor refused), by design. A worker's sandbox has no `/sys`, so `sandbox_paths[2]` is left out instead of refused. The product does what it was designed to do; the test assumes the machine has `/sys`.

Decided (owner, 2026-12-14): Option 1. Build the row's entries and its `want` from the folders that exist on the machine, so it passes in a worker and still checks every folder on a host, where the dispatcher runs. Test only; no change to `refuse_with`.

Considered and not taken: Option 2, skip the row with a printed note when `/sys` is absent, as `sandbox_or_skip` does for the sandbox tests. Option 3, refuse an entry that names a system folder as written even when it does not exist (compare the entry with `SYSTEM_REFUSED` before resolving it): factory.toml would be refused the same way on every machine, but it is a behaviour change for the RFC. Option 4, no change: name this test in AGENTS.md as one a worker cannot pass.

Acceptance: the test passes inside a factory worker (no `/sys`) and outside it, and outside it still checks `/sys`. The change is under `src/factory/`, so per AGENTS.md the factory tests are run outside the factory before approval.

Not in this ticket: the four desktop scheduler and keyboard tests that failed in S-4's full `--bins` run and passed alone (`check_now_failure_becomes_attention`, `user_job_waits_for_retirement`, `unlock_after_cancelled_prompt`, `polling_keyboard`), the known load-sensitive kind.