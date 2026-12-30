---
id: 01MA2X10VJ3HDD8V50VV8B3MDJ
title: 'Wave 08 Cycle 03: A Faster Regression Suite'
manyhands_managed: true
manyhands_kind: document
---
# Wave 08 Cycle 03: A Faster Regression Suite

Ticket: vh-necew (`01M6RAA5FF2FN3M52QS8TW409W`), branch `manyhands/ticket/01M6RAA5FF2FN3M52QS8TW409W`. Wave: [Wave 08](../Waves/wave-08-fast-feedback.md). Design: [Cycle 03 design](../plans/2026-12-17-wave-08-cycle-03-faster-regression-design.md). Plan: [Cycle 03 implementation plan](../plans/2026-12-17-wave-08-cycle-03-faster-regression-implementation.md). Predecessors: Cycle 01, vh-4nrmr (review passed 2026-12-17, not yet merged), and Cycle 02, vh-x0fx2 (approved 2026-12-17, not yet implemented).

Status: **approved**, 2026-12-17 (decision 11): revision 3 (Cycle document `b17b3641`, design `832de728`, plan `2769346e`), with the approval's edits in revision 4. Revision 1 had two independent reviews and revision 2 a scoped re-review; revisions 3 and 4 have not been independently reviewed. Named edit E-1 approved. Execution: inline, by a session (decision 11). Implementation: authorized, 2026-12-17, to start once Cycle 02 has merged (decision 12). Nothing has been run yet.

## Purpose And Authority

Cycle 02 runs the whole suite as the regression suite: nightly on main, and on all platforms before a release (Wave decision 6). Run as it is, that suite takes 4 h 21 min on the owner's machine and about five hours on Windows, near GitHub's six-hour cap, mostly because the eleven SSH-harness targets run their 1,535 cases one at a time and `cargo test` runs one test binary after another. This Cycle runs the regression suite under `cargo-nextest`, which runs every binary's tests in one parallel pool, and teaches the SSH harness nextest's protocol so its cases run in parallel too (Wave decision 4).

There is no PRD or RFC for this Wave. The authorities, in order: the owner's decisions in the [Wave 08 document](../Waves/wave-08-fast-feedback.md), this document's Product-Owner Decisions, AGENTS.md on main as Cycle 02 leaves it, and [Cycle 02's documents](wave-08-cycle-02-ci-and-regime.md) and [Cycle 01's](wave-08-cycle-01-golden-path-e2e.md), whose notes hand this Cycle its obligations (also in comments on this ticket, 2026-12-17).

## Entry Evidence And Dependency Boundary

- Planned against main `0cea59d9` (2026-12-17). The ticket's branch has main merged in.
- **Depends on Cycle 02's merge**: the regression workflow, Build's `regression` suite and AGENTS.md's regime text this Cycle changes exist only then. Implementation starts after Cycle 02 closes (Task 0).
- Cycle 01 took no serial fallback (its review-ready comment, 2026-12-17): `e2e` is a libtest target, not a twelfth SSH target; it calls `ssh_harness::signals::run_case`, which this Cycle leaves as it is.
- Research and reviews on 2026-12-17 (read-only): nextest's custom-harness protocol; the SSH harness rejects `--format` and `--ignored` and ends its list with a count line, so nextest cannot list it today; `cargo-nextest` 0.9.143 is in Devenv's pinned nixpkgs and not in `devenv.nix`; the crate has doctests, which nextest does not run; nextest's test groups limit only their own members.

## Scope

1. The SSH harness speaks nextest's protocol (K-1).
2. `cargo-nextest` in Devenv, and a `.config/nextest.toml` with a `regression` profile: tight-timing SSH cases run alone, interruption cases one at a time, retries for the named known flakes, JUnit output (K-2, K-3).
3. The regression suite run with nextest, plus doctests, in the Regression workflow, Build's `regression` suite and AGENTS.md (K-4).
4. A documented command for the slowest tests (K-5).
5. Measured before and after times; the gates of decision 5 (K-6).
6. No test lost (K-7).

## Explicit Exclusions And Downstream Obligations

- Everyday commands: between-step and review-ready runs stay `cargo test` (decision 4). Cycle 02's area table, and its rule that `mutation_remote` and `cli_remote` run only by case filters at review-ready, stand: `cargo test` still runs SSH cases one at a time.
- A parallel runner inside the SSH harness (honouring `--test-threads` under `cargo test`): not taken; nextest gives the parallelism where the time is.
- Moving SSH cases down a layer, replacing real sleeps, and vh-necew's comment items of 2026-11-23 (the real `LEASE_TIMEOUT` wait): dropped (Wave decision 8).
- Fixing the known flakes: each gets a ticket (decision 3); this Cycle only retries them.
- The CI tier (Cycle 02's `ci.yml`) is unchanged.

## Departures From The Ticket

The owner approved departures 1 to 4 on 2026-12-17 (decision 7); 5 to 7 follow from nextest and Cycle 02.

1. **Only the time gates are hard.** The ticket says the suite "passes" under nextest. Known flakes are retried; any other failure becomes a follow-on ticket (Wave decision 6) and does not hold this Cycle.
2. **A timing case's reason lives in `.config/nextest.toml`**, beside its filter, not in the test code ("with the reason in the code").
3. **One nextest profile**, `regression`, where the ticket and the Wave's checklist say "profiles".
4. **The 25-minute number was fixed before measuring** (decision 5); the ticket said the plan would set it after.
5. **Doctests run separately** (`cargo test --doc`), since nextest does not run them.
6. **Cycle 02's area table gains a row** for `.config/nextest.toml` (design Part F).
7. **At review-ready, this Cycle's nextest run of the eleven SSH targets stands in for** Cycle 02's `cargo test` of each SSH target whole, which its table asks for after a change to `tests/support/ssh_harness.rs`; `e2e` runs in the local CI tier as usual.

## Required Contract

K-1. **The SSH harness and nextest.** `tests/support/ssh_harness.rs` accepts `--list --format terse` (prints only `<case>: test` lines on standard output, with no count line, and exits 0), `--list --format terse --ignored` (prints nothing and exits 0: there are no ignored cases) and `<case> --exact --nocapture` (runs that one case, isolated as today, with its watchdog and output-privacy scan). Under nextest only, an `--exact` name that matches no case exits with failure; outside nextest a filter that matches nothing exits 0, as libtest does. Every other `cargo test --test <target>` use works as before. No case is renamed, and `signals::run_case` is unchanged.

K-2. **nextest in Devenv.** `devenv.nix` gains `cargo-nextest` from its nixpkgs (0.9.143 at the current lock).

K-3. **`.config/nextest.toml`**, a `regression` profile: no fail-fast; a slow-test warning and a per-test hard stop; JUnit output; `nextest-version` 0.9.143; the SSH cases with tight wall-time bounds, PTY deadlines or closed-output deadlines run with nothing beside them, and early; `cli_remote`'s interruption cases one at a time (decision 8); each filter clause with the lines it protects; retries (up to two) for the named known flakes only, each with its ticket (decision 3).

K-4. **The regression suite with nextest.** The regression command becomes `cargo nextest run --profile regression --all-features --locked --no-fail-fast` followed by `cargo test --doc --all-features --locked`, in `.github/workflows/regression.yml`, Build's `regression` suite (all four platforms, with `--target`, nextest installed at the same version) and AGENTS.md. The workflows upload the JUnit file. Timeouts stay at 345 minutes until each platform has a measured GitHub time, then are set per platform.

K-5. **The slowest tests.** `scripts/slowest-tests.py <junit.xml> [N]` prints the N slowest tests with their times and binaries; AGENTS.md documents it.

K-6. **Times** (decisions 5, 9, 10), recorded in a ticket comment: with the factory stopped, after a separate build, the eleven SSH targets under the regression profile on the owner's machine in **25 minutes or less** of nextest's reported run time (from 101 minutes serial), judged on the better of a 16-thread run and, if memory allowed, a full-thread run; Windows' Build `regression` run **finishing before its timeout**, whatever its test results; the whole local regression run and the GitHub runs, before and after, reported.

K-7. **No test lost.** Each SSH target's case count under nextest equals its count on the merged base before the harness change (Task 0's, 1,535 in all at planning), plus any case main adds since, each named, counted line by line; each libtest binary's count under nextest equals its own list's. Every name difference is listed.

## Acceptance And Exit Evidence

| Row | Evidence |
| --- | --- |
| K-1 | Named edit E-1 (`runner_options_regression`, `tests/support/ssh_harness.rs:345`, an `ssh_transport` case) red before the change and green after; `cargo nextest list` lists every SSH target's cases. |
| K-2 | `devenv shell -- cargo nextest --version` prints 0.9.143 (or the lock's version). |
| K-3 | The file; `cargo nextest show-config test-groups --profile regression` and the filters' lists, in a ticket comment; the flakes' ticket slugs. |
| K-4 | The diff; one Regression run on the branch and one Build `regression` run on all platforms (each dispatched with the owner's approval), links and results; the timeouts set from them. |
| K-5 | The script's output on a real JUnit file, in a ticket comment. |
| K-6 | The times comment: conditions, build time, the SSH targets' run time against 25 minutes, Windows' run against its timeout, the whole-suite and GitHub times before and after. |
| K-7 | The baseline counts (Task 0) and the nextest counts with any name difference, in a ticket comment. |
| Gates | The static gates; the local CI tier; E-1; the SSH measurement at the final SHA if a file it covers changed after it (design Testing); `git merge-tree --write-tree HEAD origin/main` clean; the latest CI run green (Cycle 02 decision 8). |

## Product-Owner Decisions

1. **The Wave's decisions govern** (2026-12-17): Wave 08 decisions 4, 6 and 8 in particular.
2. **A session implements this Cycle** (2026-12-17): it edits CI files, and its acceptance is measured runs, local and on GitHub. Rejected: the factory for the code and a session for the workflows.
3. **nextest retries only named known flakes** (2026-12-17), up to two retries each, each listed with its ticket so the list shrinks; anything else that fails, fails. Rejected: a global retry, and no retries.
4. **nextest runs the regression suite only** (2026-12-17); between-step and review-ready commands stay `cargo test`. Rejected: nextest for everything.
5. **The gates** (2026-12-17): the eleven SSH targets together in 25 minutes or less on the owner's machine, and Windows' regression run inside GitHub's cap; the whole local and GitHub regression times are reported. Rejected: a 90-minute gate on the whole local run, and measuring only.
6. **The planning documents are managed documents** (standing owner preference, 2026-11-25).
7. **Departures 1 to 4 are approved** (2026-12-17). Rejected: requiring a green whole-suite run before the close.
8. **Quiet where time matters** (2026-12-17): the SSH cases with tight wall-time bounds or PTY deadlines run with nothing beside them, started first; the interruption cases run one at a time in their group. Rejected: a one-thread group only, and finding them by running.
9. **Threads for the local measurement** (2026-12-17): the first run at 16 test processes, from the command line, not the profile; a second at nextest's default if memory stays comfortable; the gate on the better run. Rejected: 32 from the start.
10. **Measuring conditions** (2026-12-17): the owner stops the factory for the measurement window; the session builds first and times only the test run, recording the build separately. Rejected: measuring with the factory running.
11. **Approved** (2026-12-17): the three documents at revision 3 and named edit E-1; execution inline, by a session.
12. **Implementation authorized** (2026-12-17), to start once Cycle 02 (vh-x0fx2) has merged.

## Known Limits

- L-1. Under `cargo test`, SSH cases still run one at a time, so Cycle 02's case-filter rule for the big SSH targets stands.
- L-2. nextest runs each test in its own process: per-process setup, such as the real-sandbox start check (three scratch sandboxes), is paid per test.
- L-3. A retried flake is still a flake; its ticket stays open until it is fixed.
- L-4. Tests of different binaries run at the same time for the first time; shared state between them, if any, is found by the first run (design R-13).
- L-5. The run-alone cases (26 on Linux) extend the SSH run by their serial length, about ten minutes by the old times.

## Open Questions

None.

## Notes For Other Records

- **At approval:** promote this Cycle's three documents to main (the owner sees each preview).
- **During the Cycle:** two tickets for the known flakes (the six desktop tests; the closure checkpoint test, citing `confirmed_record`'s likely cause), after a search for existing ones, filed with the owner's go-ahead (decision 3); the owner stops the factory for the measurement window (decision 10).
- **After the close:** the first nightly Regression run under nextest on main, its time; Cycle 03's boxes in the Wave 08 document.

## Review Record

| Source | Concern | Classification | Resolution | Evidence |
| --- | --- | --- | --- | --- |
| Planning, 2026-12-17 | Who implements a Cycle that edits CI files and is measured on GitHub | decision | A session (decision 2) | `src/factory/paths.rs:253-286` |
| Planning | Retries for flaky tests | decision | Named flakes only (decision 3) | design F-7 |
| Planning | nextest everywhere or for the regression suite | decision | The regression suite (decision 4) | the owner's answer in chat |
| Planning | The acceptance gates | decision | SSH 25 minutes and Windows' cap (decision 5) | the owner's answer in chat |
| Planning | nextest does not run doctests; the crate has `compile_fail` doctests | settled | A separate `cargo test --doc` (departure 5) | `src/repository/local_sync/observe.rs:335-346` |
| Planning | Cycle 02's obligations: the three places of the command; nextest on four platforms, read-only; the big-target rule, the timeouts and Windows' cap | settled | K-4 (three places, install action, read-only); the big-target rule stands (decision 4, L-1); 345 until measured, then per platform; Windows' cap a gate (decision 5) | Cycle 02's Notes For Other Records |
| Planning | Cycle 01's hand-off: `run_case` from a libtest target; `e2e` under the fallback | settled | `run_case` unchanged (K-1); Cycle 01 took no fallback, so `e2e` is not an SSH target | vh-4nrmr's review-ready comment |
| Review round 1, source and feasibility, at revision 1 | 0 Blocking, 7 Important, 12 Minor | settled, except decisions 8 and 9 | One-thread groups do not shield from load (decision 8); PTY deadlines added (design F-4); GitHub timeouts kept at 345 until measured, per platform through the matrix; Build's doctests with `--target`; `--exact` failure only under nextest (R-1); a TIMEOUT a configuration finding (R-6); the count check against a pre-change baseline, counted raw (K-7). Minor: 47 interruption cases; the JUnit path; Build's step gating; `nextest-version` (Release's parser refuses a new key in `tool-versions.env`); 16 physical cores; the factory stopped; `show-config test-groups`; the flake tickets aligned; E-1's exit check; the script before its use; a binary-cache check; `cleanup_failure` as a candidate flake | the reviewer's report; `scripts/release/workflow.py:20-36` |
| Review round 1, contract and consistency, at revision 1 | 1 Blocking, 15 Important, 10 Minor | settled, except decisions 7, 9 and 10 | Blocking: K-7 against the pre-change lists (Task 0). Important: departures 1 to 7 recorded (decision 7); the timing groups (decision 8); reasons per clause; Cycle 01's hand-off; timeouts; measurement conditions (decisions 9, 10); threads on the command line (R-7); GitHub's baseline from Cycle 02's runs; Windows' "finishes before its timeout" with a stop; the review-ready rule (design Testing); shared state between binaries (R-13); the local-run sentence dropped and the owner's OK for a retry entry; the area-table row (departure 6); the flake tickets; Build's doctest target. Minor: names aligned, `origin/main`, task order, the precondition, a grep for the old command, Review Record rows, the desktop lint step, the long-run exception, R-11's guard (E-1) | the reviewer's report |
| Review round 1, owner questions | Timing cases, departures, threads, measuring conditions | decision | Decisions 7 to 10 | the owner's answers in chat |
| Review round 2, scoped re-review, at revision 2 | 0 Blocking, 3 Important, 8 Minor | settled | All applied in revision 3: the run-alone list corrected (`c4_conflicts_republish_ctrl_c_at_consent` for the non-PTY case, `no_passphrase_reaches_the_transcript_the_data_or_the_home` added, all six lost-stdout cases run alone) and counted (26 on Linux); one override per binary, each with the lines it protects; the memory condition on swap growth, not swap use; E-1's case count from a static the child mode sets, distinct names, and libtest's behaviour pinned without `NEXTEST`; the priority comment; the numbers; Regression's gating; the `show-config` commands; the JSON count method; K-7's baseline as Task 0's plus main's additions; the `cli` target's PTY tests named in R-13; a JUnit copy per run | the reviewer's report |
| Approval, 2026-12-17 | The documents, E-1, the execution method and implementation | decision | Decisions 11 and 12 | the owner's answer in chat |
