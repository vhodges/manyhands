---
slug: vh-necew
deps:
- 01M4R1K5VRSRXFM58VQCTQ9F3W
cycle: '03'
wave: '08'
id: 01M6RAA5FF2FN3M52QS8TW409W
title: 'Wave 08 Cycle 03: A faster regression suite'
type: cycle
status: done
project: manyhands
team: core
closed_at: 2026-12-18T15:14:19Z
closed_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: ticket
---
Wave 08 Cycle 03 (docs/Waves/wave-08-fast-feedback.md). The Wave has no PRD or RFC: the owner's decisions of 2026-12-17, recorded in the Wave document (decisions 1 to 8), are the design authority. Depends on Cycle 02 (vh-x0fx2), whose regression workflow and AGENTS.md text this Cycle updates.

Filed on 2026-11-23 as "Speed up the test suite: parallel SSH runner, fewer SSH cases, no real sleeps, timings". Narrowed on 2026-12-17 to this Cycle (decision 8): the regression suite stays whole and becomes faster. Moving SSH cases down a layer and replacing real sleeps are dropped from this ticket, and so are the two items of the comment of 2026-11-23 (the real 250 ms `LEASE_TIMEOUT` wait, and the load flakes, which nextest's retries now cover).

Evidence (2026-12-08 to 2026-12-14 ledgers): the regression suite is about 7,500 libtest tests and 1,535 SSH cases and takes 4 h 21 min on the owner's machine. The SSH-harness targets run every case in its own child process, one after another (`tests/support/ssh_harness.rs`, `run_mode`), and parse `--test-threads` and then ignore it: 1 h 41 min, `mutation_remote`'s 811 cases alone 52 min. No per-test timing is collected. `cargo-nextest` is not in Devenv. Five desktop tests fail under load and pass alone.

Scope:

- `cargo-nextest` in `devenv.nix` (commit `devenv.lock`) and in the regression workflows, with a `.config/nextest.toml` that gives this project's profiles, retries for the known load flakes, and serial test groups where a test needs them.
- The SSH harness speaks nextest's protocol (`--list --format terse`, and a single case run with `--exact`), so nextest runs its cases in parallel, each still isolated in its own temporary root, with its watchdog and output-privacy scan. Shared state that makes a case unsafe in parallel (fixed ports, process-global settings, timing assertions) is found first, and such a case runs serially with the reason in the code.
- A documented command that prints the slowest tests, with the regression suite's before and after times recorded in a ticket comment.
- AGENTS.md's regression command and the regression workflows switched to nextest.

Out of scope: the CI tier and its workflow (Cycles 01 and 02); deleting, moving or rewriting existing tests, beyond what running them in parallel requires.

Acceptance:

- The regression suite passes under nextest locally, with before and after times recorded; the SSH-harness targets together take a fraction of their serial 1 h 41 min (the plan sets the number once nextest has measured them).
- No test is lost: nextest lists every test and SSH case that `cargo test` runs today, with the counts compared.
- The static gates pass. Reviewed and closed.

Plan it with the planning-a-cycle skill against current main, once Cycle 02 has fixed the regression workflow.