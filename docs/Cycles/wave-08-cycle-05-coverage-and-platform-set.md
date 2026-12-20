---
id: 01MA9Y2XWH3NACYA3678FWB0FZ
title: 'Wave 08 Cycle 05: Coverage, A Smaller Platform Test Set And A Time Watch'
manyhands_managed: true
manyhands_kind: document
---
# Wave 08 Cycle 05: Coverage, A Smaller Platform Test Set And A Time Watch

Ticket: vh-srrac (`01MA4X8HMBPVQQSWEZYA0XSBMM`), branch `manyhands/ticket/01MA4X8HMBPVQQSWEZYA0XSBMM`. Wave: [Wave 08](../Waves/wave-08-fast-feedback.md). Design: [Cycle 05 design](../plans/2026-12-20-wave-08-cycle-05-coverage-and-platform-set-design.md). Plan: [Cycle 05 implementation plan](../plans/2026-12-20-wave-08-cycle-05-coverage-and-platform-set-implementation.md). Predecessor: Cycle 04, vh-bj81s (closed 2026-12-20, `788ca002`). Successor: Cycle 06, vh-smwk9 (Windows and macOS speed), which measures with this Cycle's smaller set.

Status: **draft**, revision 1, 2026-12-20. Not reviewed yet. Nothing of the Cycle has been run.

## Purpose And Authority

Cycle 04 made the regression suite pass on all four platforms, but GitHub's free Windows and macOS runners are slow: in Build run 50615081947 Windows' tests took 81,820 test-seconds against Linux x86_64's 22,891, in six jobs of 65 to 91 minutes, and macOS's 26,282 in three of 65 to 67. This Cycle adds a coverage tool and a measured baseline, uses a per-module measurement to choose a smaller test set that Windows and macOS run by default without giving up much coverage, and adds a time watch to the nightly run so that the suite does not creep back up.

There is no PRD or RFC for this Wave. The authorities, in order: the owner's decisions in the [Wave 08 document](../Waves/wave-08-fast-feedback.md) (decision 11, Cycles 04 to 06; decision 13, the time watch warns); this document's Product-Owner Decisions; AGENTS.md on main; the ticket, which is also the coverage-tool ticket (decision 1).

## Entry Evidence And Dependency Boundary

- Planned against main `73fda2ee` (2026-12-20). The ticket's branch has main merged in (`3447e31e`).
- Cycle 04 is closed (`788ca002`): Build run 50615081947 (`a0f5b1fa`, `suite=regression`, all platforms) passed apart from known flakes and one macOS desktop test (vh-tpds8, Wave decision 14). Its JUnit files are the timing reference of this Cycle (design F-7).
- Read-only research, 2026-12-20: GitHub's run data (seven Linux x86_64 runs and the Windows and macOS partitions), the platform-specific code in `src/` and `tests/`, and the coverage tool's behaviour with Nix, nextest and this suite (design Baseline Facts).
- The nightly Regression run of 2026-12-20 (50615983719) was cancelled by its 165-minute timeout on a runner about 1.8 times slower than the reference, with 8,137 of 9,010 tests passed and none failed (design F-9).
- Cycle 04's inventory runs, whose failures this Cycle's set must still catch (decision 3): Build 50365398322 (Windows, 607 failures) and 50331970003 (macOS, 75). Their JUnit artifacts expire about 2027-03-18.

## Scope

1. **A coverage tool in Devenv** and a documented command (K-1, K-2).
2. **A baseline** of the whole regression suite's coverage and each test binary's, measured on Linux (K-2).
3. **A per-module measurement** (decision 2): each test module's coverage, from one instrumented run (K-3).
4. **A smaller Windows and macOS test set** chosen from it under the owner's rule (decision 3), its coverage, run time and exclusions recorded, used by Build by default on those platforms (decision 4; K-4 to K-6).
5. **A time watch** on the nightly run (Wave decision 13; decision 5; K-7).
6. **The nightly's timeout** set from the slow runners (decision 6; K-8).

## Explicit Exclusions And Downstream Obligations

- **Speed on Windows and macOS**: Cycle 06 (vh-smwk9): Defender or a Dev Drive, test threads, a shared test archive, the number of partitions and their kind (`count:` against `slice:`), and Build's per-platform `regression_timeout`s, Linux x86_64's 165 minutes included (L-5).
- **Coverage on Windows and macOS**: not measured; the set's coverage is Linux's (L-1).
- **Coverage in CI**: no workflow measures coverage; the command is local.
- **Doctests and branch coverage**: both need nightly Rust (design F-4); doctests still run on every platform.
- **Fixing tests that fail only under coverage**: recorded, not fixed (design R-15).
- **Linux's runs** (the nightly and Build's Linux jobs) keep the whole suite (decision 4).
- **vh-qvz7e, vh-tpds8, vh-3sb0p** keep their retries.

## Departures From The Ticket And AGENTS.md

1. **The whole regression suite runs locally for this ticket**, under coverage (design Part C). AGENTS.md says nobody runs it for a ticket; the measurement is this ticket's scope. Between steps the commands stay exact names.
2. **The nightly's timeout is this Cycle's** (decision 6). Cycle 04's documents left it to Cycle 06 (Cycle 04's Exclusions and L-4).
3. **The budget is normalized for the runner's speed** (decision 5). The ticket said "about 1.25 times the measured times"; Wave decision 13 already asked for a measure less sensitive to the runner's speed.
4. **`scripts/slowest-tests.py` is replaced** by the time watch's script, which prints the same 40 slowest tests (design R-11). AGENTS.md's command changes with it.

## Required Contract

K-1. **The coverage tool** (design Part A): Devenv provides `cargo-llvm-cov` and the LLVM tools of the LLVM version rustc reports, with `LLVM_COV` and `LLVM_PROFDATA` set; `devenv shell -- cargo llvm-cov --version` runs; `scripts/check-toolchain.sh` fails when those tools' LLVM major version differs from rustc's, and checks nothing when `LLVM_COV` is unset (the workflows).

K-2. **The command and the baseline** (design Parts B and C): AGENTS.md documents the measurement command; one run of it on Linux records the whole suite's line, region and function coverage of product code (design Conventions) and each test binary's, with the tests that failed under coverage and the profiles it could not collect (design F-6) named. The numbers are in the execution ledger and the review-ready comment.

K-3. **The per-module measurement** (decision 2; design Part C): the same run files each test's coverage, with the processes it starts, under its group (design Conventions), and a report gives each group's covered product lines; the tooling is committed under `scripts/coverage/`, so that the measurement can be repeated, and its pure logic has unit tests.

K-4. **The smaller set** (decisions 2 to 4; design Parts D and E): a list of excluded groups, chosen by the selection rule from each group's Windows and macOS seconds in run 50615081947 and its covered lines, never excluding a group that holds a test that runs only on Windows or macOS, the last kept test of a Cycle 04 cause, or the only kept coverage of a line in a platform file; written as a per-platform `default-filter` override of the regression profile for Windows and macOS, each excluded group with its seconds in a comment. Linux runs everything.

K-5. **The trade, recorded** (decision 3): the set keeps at least 90% of the whole suite's covered product regions, aiming for 95%, and every covered region in platform files; a table of Cycle 04's causes names a failing test of each that the set keeps; the excluded groups are named with their seconds; Windows' and macOS's run times with the set come from a Build run; the owner accepts the trade.

K-6. **Build** (decision 4; design Part E): Windows' and macOS's `suite=regression` jobs run the set by default; a `whole` input runs every test there; a filtered run ignores the default filter, so its filter selects from every test; the run's name says when it is whole. The doctests and the desktop release lint are unchanged.

K-7. **The time watch** (Wave decision 13, decision 5; design Part F): after the nightly's tests, a step writes to the run's summary page each test binary's test count and seconds, the run's speed against a committed baseline, the whole run's and the SSH-harness targets' normalized and raw seconds with their budgets, and the 40 slowest tests; it raises a warning annotation when a normalized total is over 1.25 times its baseline, when a raw total is over 1.25 times its baseline at the slowest runner speed measured, or when the baseline has grown stale; it never fails the run. The same script reads a local run's JUnit file.

K-8. **The nightly's timeout** (decision 6; design Part G): `regression.yml`'s job timeout is 240 minutes, about 1.25 times the slow runners' run.

K-9. **AGENTS.md** (design Part H): the coverage command and when to use it; the smaller set, how to run the whole suite, and how the list changes; the time watch and how its baseline changes; the new scripts' tests in the area table; `slowest-tests.py`'s line replaced.

K-10. **The end state:** Build `suite=regression`, `platforms=all`, with the set, each Windows and macOS job green inside its timeout apart from known flakes passing on retry and vh-tpds8's macOS test (Wave decision 14); a Regression run of the branch shows the summary, and with its budget set below the measured time raises the warning, after which the budget is set back.

## Acceptance And Exit Evidence

| Row | Evidence |
| --- | --- |
| K-1 | `devenv shell -- cargo llvm-cov --version`; `scripts/check-toolchain.sh` passing, and failing with `LLVM_COV` pointed at a tool of another major version (once, by hand) |
| K-2 | The measurement's summary (whole and per binary) in the ledger and the review-ready comment, with the coverage run's failures and lost profiles named |
| K-3 | The per-group report; the tooling's unit tests (`python3 -B -m unittest discover -s scripts/tests`); a trial on two groups recorded at the design checkpoint (plan Task 3) |
| K-4 | The override in `.config/nextest.toml`; `cargo nextest list` counts on Linux with and without it applied (design Part E); the protections' check output |
| K-5 | The check's output (regions kept, platform files' regions kept, the cause table), the excluded list with seconds, the Build run's times; the owner's acceptance recorded as a decision |
| K-6 | The diff; Build run with the set (K-10); one filtered Windows run that names an excluded test and runs it, if the owner approves its dispatch |
| K-7 | The script's unit tests; the Regression run's summary page; its warning with the budget lowered |
| K-8 | The diff |
| K-9 | The diff |
| K-10 | Build `suite=regression`, `platforms=all`, and a Regression dispatch of the branch, each with the owner's approval: links and results |
| Gates | The static gates; the local CI tier; `nextest list` and `show-config test-groups` with the regression profile; the scripts' unit tests; `git merge-tree --write-tree HEAD origin/main` clean; the latest CI run green |

## Product-Owner Decisions

1. **The scope** (2026-12-18, when Wave 08 gained Cycles 04 to 06): a coverage tool, a documented command and a Linux baseline; a smaller Windows and macOS test set chosen from the measurement; a time watch on the nightly. No coverage-tool ticket existed, so this ticket is it.
2. **Coverage per test module** (2026-12-20): one instrumented local run files each test's coverage under its module, and a script proposes which groups Windows and macOS skip, by their time there and what only they cover, reviewed by hand. Rejected: coverage per binary only; time and judgment only.
3. **The trade rule** (2026-12-20): the set keeps at least 90% of the whole suite's covered regions, measured on Linux, aiming for 95%; every covered region in files with platform gates; and a failing test for every Cycle 04 failure cause. The owner accepts the result at the end. Rejected: a 99% floor; half the time as the target; no target.
4. **Where the set is used** (2026-12-20): every Build regression run on Windows and macOS by default, the pre-release runs too; a Build input runs the whole suite there on demand; Linux, nightly and Build, always runs everything. Rejected: pre-release runs whole; Linux aarch64 too.
5. **The budget** (2026-12-20): totals divided by the run's speed (the median per-test ratio against a committed baseline), with a warning over 1.25 times the baseline; and a warning when a raw total passes 1.25 times the slowest runner speed measured, which catches a slowdown that hits every test alike. Rejected: normalized only; an absolute budget from several runs.
6. **The nightly's timeout in this Cycle** (2026-12-20): set from the slow runners, about 240 minutes, under the 345 cap; Cycle 06 keeps Build's matrix timeouts; no follow-on ticket for the red night of 2026-12-20. Rejected: leaving it to Cycle 06; a separate ticket.
7. **The planning documents are managed documents** (standing owner preference, 2026-11-25), and the owner said to write them on 2026-12-20.

## Known Limits

- L-1. Coverage is measured on Linux x86_64. Code compiled only for Windows or macOS (design F-12) is not measured; the set keeps every test that runs only there (K-4), and every group that alone covers a line of a platform file, which holds that code's shared callers.
- L-2. Profiles are lost from processes that end by a signal, `_exit` or `abort`, and from children started in the factory's sandbox, which clears the environment (design F-6). Doctests and branches are not measured.
- L-3. A test added later to an excluded group is excluded on Windows and macOS too. AGENTS.md's rule (K-9) is the guard; nothing checks it.
- L-4. Normalizing hides a slowdown that hits every test alike, until a run on a slow runner passes the raw ceiling.
- L-5. Build's Linux x86_64 `regression_timeout` (165 minutes) still cuts off a run on a slow runner until Cycle 06 resets it.
- L-6. The selection rests on one run's times (50615081947) and one coverage run.

## Open Questions

- The execution method (Cycle 04 was subagent-driven, with this session as controller): settled at approval.

## Notes For Other Records

- **At approval:** promote the three documents to main, each with its own preview.
- **vh-smwk9:** a comment that the nightly's timeout is now this Cycle's (decision 6) and that Windows and macOS run the smaller set by default, so Cycle 06 measures that set (and `whole=true` for the whole suite).
- **At the close:** the Wave 08 document gains a decision for this Cycle's choices (decisions 2 to 6) and Cycle 05's boxes ticked, saved and promoted with the owner's go-ahead.

## Review Record

| Source | Concern | Classification | Resolution | Evidence |
| --- | --- | --- | --- | --- |
| Planning, 2026-12-20 | How to choose the smaller set | decision | Coverage per test module (decision 2) | the owner's answer in chat |
| Planning | How much coverage to give up | decision | At least 90%, aiming for 95%, with the platform files and Cycle 04's causes kept (decision 3) | the owner's answers in chat |
| Planning | Which runs use the set | decision | Windows and macOS by default, a whole-suite input (decision 4) | the owner's answer in chat |
| Planning | GitHub's runners vary 1.0 to 1.8 times | decision | Normalized budget with a raw ceiling (decision 5) | design F-8 |
| Planning | The nightly of 2026-12-20 was cut off | decision | Its timeout in this Cycle (decision 6) | run 50615983719 (design F-9) |
| Planning | Most of Cycle 04's Windows failures came from shared code | settled | The set drops repetition within modules, never a module's only coverage of a platform file (K-4) | design F-10 |
