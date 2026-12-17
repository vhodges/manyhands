---
id: 01MA2X1JFJAJ5Y148HR5C6VK12
title: 'Wave 08 Cycle 03 Design: A Faster Regression Suite'
manyhands_managed: true
manyhands_kind: document
---
# Wave 08 Cycle 03 Design: A Faster Regression Suite

Ticket: vh-necew (`01M6RAA5FF2FN3M52QS8TW409W`). Cycle document: [Cycle 03](../Cycles/wave-08-cycle-03-faster-regression.md). Plan: [Cycle 03 implementation plan](2026-12-17-wave-08-cycle-03-faster-regression-implementation.md).

Status: **draft**, revision 1, 2026-12-17. Not yet reviewed. Nothing has been run.

## Intent And Approval Boundary

This design says how the Cycle document's contract K-1 to K-7 is built: a change to the SSH harness's option handling, a nextest configuration, a Devenv package, a script, two workflow edits and AGENTS.md text. It changes no product code. A finding that would change the contract, a decision or the acceptance goes to the owner.

## Conventions

- References are to main `0cea59d9` (2026-12-17). Cycle 02's workflows and AGENTS.md text are described from its approved design; they are not on main yet.
- "The regression profile" is `.config/nextest.toml`'s `[profile.regression]`. "The SSH targets" are the eleven `harness = false` targets (`Cargo.toml:63-105`).
- Ruling numbers R-n are this design's.

## Baseline Facts

F-1. **nextest's custom-harness protocol** (<https://nexte.st/docs/design/custom-test-harnesses/>; nextest-runner `src/list/test_list.rs`): to list, nextest runs each test binary with `--list --format terse`, and again with `--list --format terse --ignored`, concurrently; every standard-output line must be `<name>: test` or `<name>: benchmark`, and any other line is a parse error; the `--ignored` list must be empty when there are no ignored tests. To run a test it runs `<binary> --exact <name> --nocapture` (adding `--ignored` for an ignored test), one process per test, and passes no `--test-threads`. A zero exit status is a pass. It sets `NEXTEST=1`, `NEXTEST_RUN_ID` and, from 0.9.116, `NEXTEST_TEST_NAME` and others. It does not run doctests.

F-2. **The SSH harness today** (`tests/support/ssh_harness.rs`): `run_mode` (`:66`) first handles `--ssh-case <name>`, the isolated child (`:74-89`). `parse_options` (`:316-344`) accepts `--test-threads N` or `=N` (checked above zero, then ignored), `--exact`, `--list`, `--nocapture`, `--show-output`, `--quiet` and one positional filter, and rejects anything else; `run_mode` then prints "unsupported SSH runner options" and exits 2 (`:90-95`). The filter (`:100-109`) is an exact match under `--exact` and a substring otherwise; only cases are listed or filtered, never controls. In list mode it prints `{name}: test` for each case and then falls through to `println!("{count} SSH cases passed")` (`:110-112`, `:129`), so the list ends with a line nextest cannot parse. In run mode each case runs through `run_isolated` or `run_isolated_with_output_privacy` (`:113-117`), a child with its own temporary home, data and probe directories and a 100-second watchdog (`:154-279`, `:237`); the target exits 1 if any case failed, and 0 when the filter matches nothing.

F-3. **The harness's own test**, `runner_options_regression` (`tests/support/ssh_harness.rs:345-362`), run as a case of `ssh_transport`: `--list --test-threads 1` succeeds and prints a line containing `: test`; `--test-threads 0` and `--unsupported` are refused by `parse_options`.

F-4. **SSH cases that assert wall time** (2026-12-17 research): `tests/ssh_fixture.rs:665-666` (`recoverable_stall`, two to ten seconds), `:703`, `:706-711` (five `*_timeout` cases, 28 to 40 seconds, 55 for the exec acknowledgement, around a 45-second stall), `:775-776` (`progressing_transfer`, 30 to 90 seconds); `tests/remote_polling.rs:2568`, `:2586` with bounds at `:2602`, `:2692` (under 20 or 40 seconds); `tests/ssh_transport/poll.rs:330` (under two seconds); `tests/cli_remote/lifecycle.rs:1511` (`exit_within(40 s)`); `tests/cli_remote/interruption.rs`'s 500-millisecond landings and 30-second waits. No SSH case binds a fixed port, sets an environment variable or shares a path (`ssh_remote.rs:322` binds port 0).

F-5. **One process per test** changes: `src/factory/sandbox_support.rs:115`'s `VERDICT`, the real-sandbox start check (three scratch sandboxes, each waited on up to 30 seconds, `src/factory/host.rs:2110`), runs once per process, so each of its fourteen callers pays it; `tests/support/git_home.rs:93`'s home is made per process; tests that re-run `current_exe()` with libtest's `--exact` (44 sites) still work, since the binaries stay libtest; `OWNED_PATH_HOOK_TEST_LOCK` (`tests/support/mutation.rs:1446`) serializes within a process only.

F-6. **nextest's availability**: Devenv's nixpkgs (`devenv.lock`, nixpkgs-src `c7def046`) has `cargo-nextest` 0.9.143 (`pkgs/by-name/ca/cargo-nextest/package.nix`); `devenv.nix:20-47` does not list it.

F-7. **The known load flakes**, each passing alone (`docs/plans/2026-12-13-wave-07-cycle-08b-running-the-factory-execution.md:299`; `docs/plans/2026-12-11-wave-07-cycle-07b-harnesses-and-logins-execution.md:122`; vh-necew's comment of 2026-11-23): in `--bin manyhands`, `desktop::services::scheduler::attention_answer_tests::check_now_failure_becomes_attention`, `desktop::services::scheduler::attention_tests::unlock_after_cancelled_prompt`, `desktop::services::scheduler::entity_tests::the_stored_outcome_and_shared_copy_are_kept`, `desktop::services::scheduler::loop_tests::user_job_waits_for_retirement`, `desktop::view::keyboard_tests::shell::polling_journey::polling_keyboard`, `desktop::view::keyboard_tests::editing::edit_the_mode_key_save_and_done_by_keyboard_alone`; in `--lib`, `repository::closure::checkpoint::tests::confirmed_identity_overridden_by_include_writes_no_checkpoint` (`docs/plans/2026-12-09-wave-07-cycle-06c-closing-notices-and-rails-execution.md:476`).

F-8. **Doctests**: `src/repository/local_sync/observe.rs:335-346` holds `compile_fail` doctests, which `cargo test` runs and nextest does not.

F-9. **Times before** (the baseline; not rerun, AGENTS.md's Testing Strategy): the full suite, 15,669 seconds, with `--lib` 5,675 seconds (2026-12-14, `docs/plans/2026-12-13-wave-07-cycle-08b-running-the-factory-execution.md:299`); the eleven SSH targets, 1 h 41 min (2026-12-08, `docs/plans/2026-12-08-wave-07-cycle-06b-running-and-publishing-execution.md:197`: `mutation_remote` 3,114 s, `cli_remote` 791, `document_promotion` 428, `ticket_closure` 405, `remote_synchronization` 329, `remote_polling` 255, `ssh_fixture` 246, `remote_merge_recovery` 185, `comment_publication` 169, `ssh_transport` 154, `remote_observation` 12); GitHub Build 2026-11-23, Windows' test step 299 minutes.

F-10. **Cycle 02's regression command**, `cargo test --all-features --locked --no-fail-fast`, is in `.github/workflows/regression.yml` (Cycle 02 design Part B), Build's `regression` suite (Part C) and AGENTS.md (Part F). `regression.yml` will be on main, so it can be dispatched with `--ref <branch>`, which runs the branch's file (Cycle 02 design F-11).

F-11. **The owner's machine**: 32 cores, 62 GB of memory (2026-12-17). Memory pressure there has ended whole sessions (oomd).

## Part A: The SSH Harness (K-1)

In `tests/support/ssh_harness.rs`:

- `parse_options` accepts `--format <value>` and `--format=<value>`, only with the value `terse` (anything else is refused), and `--ignored`. It records both in its options.
- **List mode** (`--list`): with `--ignored`, it prints nothing; otherwise it prints `<case>: test` for each case the filter selects, and nothing else on standard output. It returns before the run loop, so no count line is printed. `--format terse` changes nothing in the output, which is already terse.
- **Run mode with `--ignored`**: runs nothing and exits 0, as libtest does when no ignored test is selected.
- **Run mode with `--exact`** and a name that matches no case: prints "no SSH case is named <name>" to standard error and exits 1. A substring filter that matches nothing still exits 0, as libtest does.
- Everything else is unchanged: the `--ssh-case` child mode, the isolation, the watchdog, the output-privacy scan, `test <name> ... ok` and the count line in run mode.

Under nextest each case is its own process: `<target> --exact <case> --nocapture` runs that one case through `run_isolated`, so it has its own child, home and watchdog as today.

## Part B: The nextest Configuration (K-3)

`.config/nextest.toml`:

```toml
# The regression suite (AGENTS.md): `cargo nextest run --profile regression`.
# Everyday runs stay `cargo test` (Wave 08 Cycle 03, decision 4).

[test-groups]
# SSH cases that assert wall time: one at a time, so load cannot break them.
ssh-timing = { max-threads = 1 }

[profile.regression]
fail-fast = false
slow-timeout = { period = "120s", terminate-after = 5 }
final-status-level = "slow"

[profile.regression.junit]
path = "junit.xml"

# The SSH cases that assert wall time, or wait a fixed time for an
# arrival (design F-4, R-4).
[[profile.regression.overrides]]
filter = """
  (binary_id(manyhands::ssh_fixture) & (test(=recoverable_stall) | test(~_timeout) | test(=progressing_transfer)))
  | (binary_id(manyhands::remote_polling) & (test(=poll_cancel_during_handshake_stall) | test(=poll_cancel_during_connect_stall)))
  | (binary_id(manyhands::ssh_transport) & test(=poll_progress_stop))
  | (binary_id(manyhands::cli_remote) & (test(=c5_lifecycle_unlock_stop_then_same_request_close) | test(~interruption)))
"""
test-group = "ssh-timing"

# Known load flakes (design F-7, R-5); each passes alone. Ticket: <slug>.
[[profile.regression.overrides]]
filter = """
  test(=desktop::services::scheduler::attention_answer_tests::check_now_failure_becomes_attention)
  | test(=desktop::services::scheduler::attention_tests::unlock_after_cancelled_prompt)
  | test(=desktop::services::scheduler::entity_tests::the_stored_outcome_and_shared_copy_are_kept)
  | test(=desktop::services::scheduler::loop_tests::user_job_waits_for_retirement)
  | test(=desktop::view::keyboard_tests::shell::polling_journey::polling_keyboard)
  | test(=desktop::view::keyboard_tests::editing::edit_the_mode_key_save_and_done_by_keyboard_alone)
  | test(=repository::closure::checkpoint::tests::confirmed_identity_overridden_by_include_writes_no_checkpoint)
"""
retries = 2
```

The case names come from each target's `CASES` (`tests/ssh_fixture.rs:66-72`, `tests/remote_polling.rs:178-184`, `tests/ssh_transport/poll.rs:18`, `tests/cli_remote/lifecycle.rs:70`); `test(~interruption)` takes `cli_remote/interruption.rs`'s 46 cases, whose fixed 500-millisecond landings and 30-second arrival waits (`:1011`, `:1491`) load can stretch. Plan Task 3 confirms each filter selects what it names (`cargo nextest list --profile regression` with `-E` and the filter), and writes the flakes' ticket slugs into the comment: one ticket for the six desktop tests and one for the closure test, filed with the owner's go-ahead (decision 3). The JUnit file lands at `target/nextest/regression/junit.xml`.

## Part C: Devenv (K-2)

`devenv.nix`'s `packages` gains `cargo-nextest`, after `gh`. It comes from the pinned nixpkgs, so `devenv.lock` does not change.

## Part D: The Workflows (K-4)

In `.github/workflows/regression.yml` and in Build's `regression` suite:

- After the pinned Rust, install nextest: `taiki-e/install-action@v2` with `tool: cargo-nextest@0.9.143` (the Devenv version, F-6), which downloads a release binary with no token beyond the job's read-only one.
- The test step becomes `cargo nextest run --profile regression --all-features --locked --no-fail-fast` (in Build with `--target ${{ matrix.target }}`), then a step `cargo test --doc --all-features --locked` with `if: ${{ !cancelled() }}`.
- A step `actions/upload-artifact@v4` with `if: ${{ !cancelled() }}`, `name: junit-<target>`, `path: target/nextest/regression/junit.xml` (in Build, under `target/<triple>/nextest/…` if the target directory differs: the plan checks the path on the first run).
- `timeout-minutes` set from the measured times (R-10).

The CI workflow and Build's `ci` suite do not change.

## Part E: The Slowest Tests (K-5)

`scripts/slowest-tests.py`, Python 3 standard library only:

```
usage: slowest-tests.py JUNIT_XML [N]
```

It reads the JUnit file's `testcase` elements (`classname` is the binary, `name` the test, `time` in seconds), sorts by time, and prints the N slowest (default 25) as `seconds  binary  test`, then the total time and the count. AGENTS.md documents: `python3 scripts/slowest-tests.py target/nextest/regression/junit.xml 40`, and that the workflows upload the file as an artifact.

## Part F: AGENTS.md (K-4, K-5)

Cycle 02's regime text changes in three places:

1. **The regression suite**: `devenv shell -- cargo nextest run --profile regression --all-features --locked --no-fail-fast`, then `devenv shell -- cargo test --doc --all-features --locked`. It runs nightly on main and, before a release, through Build; nobody runs it for a ticket; a person may run it locally to check a large change, one build at a time on this machine.
2. **The slowest tests**: Part E's command.
3. **Flaky tests**: a test that fails under load and passes alone is listed in `.config/nextest.toml` with up to two retries and its ticket; the list shrinks as the tickets close; a test is never retried without a ticket.

Between-step and review-ready commands, and Cycle 02's area table, are unchanged (decision 4).

## Part G: Measurement And The Count Check (K-6, K-7)

- **The SSH targets**: `time devenv shell -- cargo nextest run --profile regression --all-features --locked --no-fail-fast -E '<binary(...) for each of the eleven targets, joined with |>'`, on the owner's machine with no other build or test running. Gate: 25 minutes or less (decision 5).
- **The whole local suite**: the regression command of Part F, timed the same way; reported.
- **GitHub**: the Linux Regression run's and each Build `regression` job's times; Windows' must complete inside the cap (decision 5).
- **The count check**: `devenv shell -- cargo nextest list --all-features --locked --message-format json` gives every binary's tests; for each binary, `cargo test --all-features --locked --<kind> <name> -- --list` (and for an SSH target the runner's `--list`) gives libtest's; the names must match one to one. The comparison is a small script run once and pasted into the ticket comment, not committed.

## Testing

- **Named edit E-1** extends `runner_options_regression` (F-3), test-first: it also asserts that `--list --format terse` prints only lines ending in `: test` (no count line); that `--list --format terse --ignored` prints nothing; that `--format json` is refused; and that `--exact` with a name no case has exits with failure. It fails before Part A and passes after. Between steps it runs by exact name: `devenv shell -- cargo test --all-features --locked --test ssh_transport runner_options_regression -- --exact`.
- A change to `tests/support/ssh_harness.rs` selects `e2e` and every SSH-harness target whole in Cycle 02's area table; Part G's nextest run of the eleven targets is that run, plus `e2e` in the local CI tier.
- No other test changes. The configuration, the script and the workflows are checked by running them.

## Named Edits To Pre-Existing Tests

E-1. `runner_options_regression` (`tests/support/ssh_harness.rs:345-362`): extended with the four assertions of Testing. Its existing assertions stay.

No other existing test is edited. Proof: the plan's last task checks `git diff --stat main...HEAD -- tests src` lists only `tests/support/ssh_harness.rs`.

## Document Amendments

- AGENTS.md: Part F.
- `devenv.nix`: Part C.
- Wave 08 document: Cycle 03's boxes ticked after the close.

## Rulings

R-1. **The harness keeps libtest's semantics** where nextest does not need a change: a substring filter that matches nothing exits 0; `--ignored` in run mode runs nothing. Only `--exact` with no match fails, so a misspelled name in nextest's run phase (or a person's `--exact` run) cannot pass silently. Cost if wrong: none for nextest, which only asks for listed names.

R-2. **No count line in list mode**; run mode keeps it, as libtest prints its summary.

R-3. **`--format` accepts only `terse`**: nextest uses nothing else, and a refused value surfaces a wrong caller.

R-4. **Wall-time cases run one at a time** (the `ssh-timing` group), not every SSH case: the other cases do not assert time, and serializing them would lose the parallelism the Cycle exists for. Cost if wrong: a time-sensitive case missed by F-4's research flakes under load; it is added to the group when seen.

R-5. **Retries only for F-7's named flakes** (decision 3), each with its ticket in a comment. `factory::rails_tests::the_rails` is slow (102 seconds), not flaky, and is not retried; the slow-timeout warns of it.

R-6. **Slow-timeout**: a warning at 120 seconds and a stop at 600; the SSH harness's own watchdog (100 seconds per case) stops a stuck case first.

R-7. **Threads**: nextest's default, one per core (32 on the owner's machine). If the measured run shows memory pressure (swap, or oomd killing anything), the regression profile gains `test-threads = 16`, the run is repeated, and the ledger says why.

R-8. **One nextest version**, 0.9.143, in Devenv and the workflows; moving it is the same change in both.

R-9. **The JUnit file is uploaded** as an artifact from every regression run, so the slowest-tests report works on any run.

R-10. **Timeouts from measurement**: each regression job's `timeout-minutes` becomes about one and a half times its measured time, rounded up, never above 345; Build's `ci` suite keeps 120.

R-11. **The count check is evidence, not a test**: it runs once and is pasted into the ticket; a later change to how tests are listed is caught by the nightly run's JUnit counts.

R-12. **Doctests after nextest**, in the same job, independent of its result.

## Unverified

- U-1. That the eleven SSH targets finish in 25 minutes or less under nextest on the owner's machine (decision 5). If not, the remedies in order: R-7's threads if memory is the limit; then the owner.
- U-2. That Windows' regression run finishes inside GitHub's cap.
- U-3. That the desktop binary's tests, one process each, run as they do under libtest (GPUI initialised per process).
- U-4. That fourteen real-sandbox tests, each paying the start check (F-5), add minutes, not more.
- U-5. That nextest 0.9.143 has every feature Part B uses (test groups, per-profile overrides with `retries` and `test-group`, JUnit, `final-status-level`, filtersets with `binary()` and `test(=…)`).
- U-6. That `taiki-e/install-action` installs `cargo-nextest@0.9.143` on all four runners.

## Alternatives Rejected

- **A parallel runner inside the SSH harness** (honouring `--test-threads` under `cargo test`): the ticket's first idea; nextest gives the parallelism for the regression suite, and everyday runs use case filters (decision 4).
- **nextest for everyday commands**: decision 4.
- **Retrying every test**: decision 3.
- **A per-test JSON report instead of JUnit**: JUnit is nextest's stable machine output and GitHub renders it.

## Risks

- **Memory on the owner's machine** with 32 test processes, each SSH case with a server, a child and Git helpers (R-7).
- **A flake not in F-7 appears** once tests run in parallel across binaries. It fails the run; it gets a ticket and, with the owner's OK, a retry entry.
- **The SSH gate is missed** because one target dominates: `mutation_remote`'s 811 cases at about 3.8 seconds each are about 51 minutes of work, about two minutes on 32 cores if nothing serializes them.
