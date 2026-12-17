---
id: 01MA2X10VJ3HDD8V50VV8B3MDJ
title: 'Wave 08 Cycle 03: A Faster Regression Suite'
manyhands_managed: true
manyhands_kind: document
---
# Wave 08 Cycle 03: A Faster Regression Suite

Ticket: vh-necew (`01M6RAA5FF2FN3M52QS8TW409W`), branch `manyhands/ticket/01M6RAA5FF2FN3M52QS8TW409W`. Wave: [Wave 08](../Waves/wave-08-fast-feedback.md). Design: [Cycle 03 design](../plans/2026-12-17-wave-08-cycle-03-faster-regression-design.md). Plan: [Cycle 03 implementation plan](../plans/2026-12-17-wave-08-cycle-03-faster-regression-implementation.md). Predecessors: Cycle 01, vh-4nrmr, and Cycle 02, vh-x0fx2, both approved 2026-12-17 and not yet merged.

Status: **draft**, revision 1, 2026-12-17. Not yet reviewed. Nothing has been run.

## Purpose And Authority

Cycle 02 runs the whole suite as the regression suite: nightly on main, and on all platforms before a release (Wave decision 6). Run as it is, that suite takes 4 h 21 min on the owner's machine and about five hours on Windows, near GitHub's six-hour cap, mostly because the eleven SSH-harness targets run their 1,535 cases one at a time and `cargo test` runs one test binary after another. This Cycle runs the regression suite under `cargo-nextest`, which runs every binary's tests in one parallel pool, and teaches the SSH harness nextest's protocol so its cases run in parallel too (Wave decision 4).

There is no PRD or RFC for this Wave. The authorities, in order: the owner's decisions in the [Wave 08 document](../Waves/wave-08-fast-feedback.md), this document's Product-Owner Decisions, AGENTS.md on main as Cycle 02 leaves it, and [Cycle 02's documents](wave-08-cycle-02-ci-and-regime.md), whose notes hand this Cycle its obligations (also in a comment on this ticket, 2026-12-17).

## Entry Evidence And Dependency Boundary

- Planned against main `0cea59d9` (2026-12-17), which holds the Wave 08 document and Cycles 01's and 02's approved documents. The ticket's branch has main merged in.
- **Depends on Cycle 02's merge**: the regression workflow, Build's `regression` suite and AGENTS.md's regime text this Cycle changes exist only then. Implementation starts after Cycle 02 closes (Task 0).
- Research on 2026-12-17 (read-only): nextest's custom-harness protocol; the SSH harness rejects `--format` and `--ignored` and ends its list with a count line, so nextest cannot list it today; `cargo-nextest` 0.9.143 is in Devenv's pinned nixpkgs and not in `devenv.nix`; the crate has doctests, which nextest does not run.

## Scope

1. The SSH harness speaks nextest's protocol (K-1).
2. `cargo-nextest` in Devenv, and a `.config/nextest.toml` with a `regression` profile: a serial group for cases that assert wall time, retries for the named known flakes, JUnit output (K-2, K-3).
3. The regression suite run with nextest, plus doctests, in the Regression workflow, Build's `regression` suite and AGENTS.md (K-4).
4. A documented command for the slowest tests (K-5).
5. Measured before and after times; the targets of decision 5 (K-6).
6. No test lost (K-7).

## Explicit Exclusions And Downstream Obligations

- Everyday commands: between-step and review-ready runs stay `cargo test` (decision 4). Cycle 02's area table, and its rule that `mutation_remote` and `cli_remote` run only by case filters at review-ready, stand: `cargo test` still runs SSH cases one at a time.
- A parallel runner inside the SSH harness (honouring `--test-threads` under `cargo test`): not taken; nextest gives the parallelism where the time is.
- Moving SSH cases down a layer and replacing real sleeps: dropped from this ticket (Wave decision 8).
- Fixing the known flakes: each has a ticket (decision 3); this Cycle only retries them.
- The CI tier (Cycle 02's `ci.yml`) is unchanged.

## Departures From The Ticket

1. **The SSH-tier target, 25 minutes, measures the eleven SSH targets under nextest's regression profile**, not under `cargo test`: the ticket's harness-level parallel runner is not built (exclusion 2). Decision 5.
2. **Doctests run separately** (`cargo test --doc`), since nextest does not run them; the ticket does not mention them.

## Required Contract

K-1. **The SSH harness and nextest.** `tests/support/ssh_harness.rs` accepts `--list --format terse` (and prints only `<case>: test` lines on standard output, with no count line), `--list --format terse --ignored` (prints nothing: there are no ignored cases), and `<case> --exact --nocapture` (runs that one case, isolated as today, with its watchdog and output-privacy scan). An `--exact` name that matches no case exits with failure. `cargo test --test <target>` with its existing filters works as before. No case is renamed.

K-2. **nextest in Devenv.** `devenv.nix` gains `cargo-nextest` from its nixpkgs (0.9.143 at the current lock).

K-3. **`.config/nextest.toml`**, a `regression` profile: no fail-fast; a slow-test warning and a per-test hard stop; JUnit output under `target/nextest/regression/`; a test group with one thread for every SSH case that asserts wall time (each named, with the assertion it protects); retries (up to two) for the named known flakes only, each with its ticket in a comment (decision 3).

K-4. **The regression suite with nextest.** The regression command becomes `cargo nextest run --profile regression --all-features --locked --no-fail-fast` followed by `cargo test --doc --all-features --locked`, in `.github/workflows/regression.yml`, Build's `regression` suite (all four platforms, nextest installed at the same version) and AGENTS.md. The workflows upload the JUnit file as an artifact. Their timeouts are set from the measured times.

K-5. **The slowest tests.** `scripts/slowest-tests.py <junit.xml> [N]` prints the N slowest tests with their times and binaries; AGENTS.md documents it.

K-6. **Times** (decision 5), recorded in a ticket comment: the eleven SSH targets together under nextest's regression profile, on the owner's machine, **25 minutes or less** (from about 101 minutes serial); Windows' regression run inside GitHub's cap (a Build `regression` dispatch on Windows completes); the whole local regression run and the Linux Regression run, before and after, reported.

K-7. **No test lost.** For every test binary, nextest lists the same tests that `cargo test -- --list` lists (and the SSH runner's own list for its targets), compared by count and by name.

## Acceptance And Exit Evidence

| Row | Evidence |
| --- | --- |
| K-1 | `runner_options_regression` (`tests/support/ssh_harness.rs:345`, an `ssh_transport` case) extended as named edit E-1 and passing; `cargo nextest list` lists every SSH target's cases. |
| K-2 | `devenv shell -- cargo nextest --version` prints 0.9.143 (or the lock's version). |
| K-3 | The file; each wall-time case and each flake named with its reason or ticket. |
| K-4 | The diff; one Build `regression` dispatch on all platforms and one Regression run (each with the owner's approval), links and results. |
| K-5 | The script's output on a real JUnit file, in a ticket comment. |
| K-6 | The times comment: the SSH targets' time against 25 minutes; Windows' run completing inside the cap; the whole-suite times before and after. |
| K-7 | The counts and the name diff, in a ticket comment. |
| Gates | The static gates; the local CI tier; for `tests/support/ssh_harness.rs`, Cycle 02's table runs `e2e` and every SSH-harness target whole, which K-6's nextest run is; `git merge-tree --write-tree HEAD origin/main` clean; the latest CI run green. |

## Product-Owner Decisions

1. **The Wave's decisions govern** (2026-12-17): Wave 08 decisions 4, 6 and 8 in particular.
2. **A session implements this Cycle** (2026-12-17): it edits CI files, and its acceptance is measured runs, local and on GitHub. Rejected: the factory for the code and a session for the workflows.
3. **nextest retries only named known flakes** (2026-12-17), up to two retries each, each listed with its ticket so the list shrinks; anything else that fails, fails. Rejected: a global retry, and no retries.
4. **nextest runs the regression suite only** (2026-12-17); between-step and review-ready commands stay `cargo test`. Rejected: nextest for everything.
5. **The targets** (2026-12-17): the eleven SSH targets together in 25 minutes or less on the owner's machine, and Windows' regression run inside GitHub's cap, are gates; the whole local and Linux regression times are reported. Rejected: a 90-minute gate on the whole local run, and measuring only.
6. **The planning documents are managed documents** (standing owner preference, 2026-11-25).

## Known Limits

- L-1. Under `cargo test`, SSH cases still run one at a time, so Cycle 02's case-filter rule for the big SSH targets stands.
- L-2. nextest runs each test in its own process: per-process setup, such as the real-sandbox start check (three scratch sandboxes), is paid per test.
- L-3. A retried flake is still a flake; its ticket stays open until it is fixed.

## Open Questions

None.

## Notes For Other Records

- **At approval:** promote this Cycle's three documents to main (the owner sees each preview).
- **During the Cycle:** a ticket for the desktop scheduler and keyboard load flakes, if none exists, filed with the owner's go-ahead (decision 3).
- **After the close:** the first nightly Regression run under nextest on main, its time; Cycle 03's boxes in the Wave 08 document.

## Review Record

| Source | Concern | Classification | Resolution | Evidence |
| --- | --- | --- | --- | --- |
| Planning, 2026-12-17 | Who implements a Cycle that edits CI files and is measured on GitHub | decision | A session (decision 2) | `src/factory/paths.rs:253-286` |
| Planning | Retries for flaky tests | decision | Named flakes only (decision 3) | the known flakes in `docs/plans/2026-12-13-wave-07-cycle-08b-running-the-factory-execution.md:299` and `docs/plans/2026-12-11-wave-07-cycle-07b-harnesses-and-logins-execution.md:122` |
| Planning | nextest everywhere or for the regression suite | decision | The regression suite (decision 4) | the owner's answer in chat |
| Planning | The acceptance targets | decision | SSH 25 minutes and Windows' cap as gates (decision 5) | the owner's answer in chat |
| Planning | nextest does not run doctests; the crate has `compile_fail` doctests | settled | A separate `cargo test --doc` (departure 2) | `src/repository/local_sync/observe.rs:335-346` |
