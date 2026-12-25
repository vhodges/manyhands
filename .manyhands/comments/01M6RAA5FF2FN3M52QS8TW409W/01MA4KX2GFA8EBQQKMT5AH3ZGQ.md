---
id: 01MA4KX2GFA8EBQQKMT5AH3ZGQ
item_id: 01M6RAA5FF2FN3M52QS8TW409W
created_at: 2026-12-18T13:01:52.588881303Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Independent review, 2026-12-18. Ledger: "Review round 1" and "Review round 2".

Round 1, the whole branch at `775733e8`: 0 Blocking, 1 Important, 6 Minor. I-1: E-1 starts the runner in run mode, so a broken filter could make it run itself again without end (the watchdog kills only its own child). Fixed in `27d02d62`: a runner E-1 starts carries MANYHANDS_SSH_RUNNER_CHECK and exits 3 before running any case. Minor fixes there too: E-1 checks the exact exit code, both --format spellings, a bare --format and run-mode --ignored; Build installs nextest unless cancelled; the JUnit uploads overwrite on a rerun; regression.yml's comment says it can be dispatched on any branch; AGENTS.md's run-alone wording and a re-wrapped line; a comment for the interruption override. Not changed: unused imports on Windows left by Unix-only tests (warnings only; vh-g2tw6's).

Round 2, a scoped re-review of `775733e8..27d02d62`: 0 Blocking, 0 Important, 3 Minor, fixed in `7c276bba`: AGENTS.md's run-alone rule lists a test by its deadline, or by failing beside others with a ticket and the owner's OK; E-1 now tests the guard on another, cheap case (with the guard disabled E-1 failed there and nothing recursed); e2e rerun (5 passed).

After both: E-1 passes, e2e passes, fmt and clippy --all-targets --all-features pass, nextest's group and list checks pass, actionlint clean. tests/support/ssh_harness.rs and .config/nextest.toml changed after the measured `025317f2`, so the SSH run is repeated at the final SHA (design Testing), with the factory stopped again.

Task 7's dispatched runs (Regression 50295744610, Build regression all 50295750329, on `775733e8`) are still running.