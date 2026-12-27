---
id: 01MA9Y2XWH3NACYA3678FWB0FZ
title: 'Wave 08 Cycle 05: Coverage, A Smaller Platform Test Set And A Time Watch'
manyhands_managed: true
manyhands_kind: document
---
# Wave 08 Cycle 05: Coverage, A Smaller Platform Test Set And A Time Watch

Ticket: vh-srrac (`01MA4X8HMBPVQQSWEZYA0XSBMM`), branch `manyhands/ticket/01MA4X8HMBPVQQSWEZYA0XSBMM`. Wave: [Wave 08](../Waves/wave-08-fast-feedback.md). Design: [Cycle 05 design](../plans/2026-12-20-wave-08-cycle-05-coverage-and-platform-set-design.md). Plan: [Cycle 05 implementation plan](../plans/2026-12-20-wave-08-cycle-05-coverage-and-platform-set-implementation.md). Predecessor: Cycle 04, vh-bj81s (closed 2026-12-20, merged at `f82cbe57`). Successor: Cycle 06, vh-smwk9 (Windows and macOS speed), which measures with this Cycle's smaller set.

Status: **approved**, 2026-12-20 (decision 9): revision 3 (Cycle document `d0db8253`, design `e11d214f`, plan `6fce6771`), with the approval's edits in revision 4. Revision 1 had two independent reviews and revision 2 a scoped re-review; revisions 3 and 4 have not been independently reviewed. Execution: subagent-driven (decision 9). Implementation: authorized, 2026-12-20. Nothing of the Cycle has been run.

## Purpose And Authority

Cycle 04 made the regression suite pass on all four platforms, but GitHub's free Windows and macOS runners are slow. In Build run 50615081947, Windows' tests took 81,820 test-seconds against Linux x86_64's 22,891, in six jobs of 65 to 91 minutes; macOS's took 26,282, in three jobs of 65 to 67 minutes. This Cycle does three things:
- it adds a coverage tool and a measured baseline;
- it uses a per-module measurement to choose a smaller test set that Windows and macOS run by default, without giving up much coverage;
- it adds a time watch to the nightly run, so that the suite does not creep back up.

There is no PRD or RFC for this Wave. The authorities, in order:
1. the owner's decisions in the [Wave 08 document](../Waves/wave-08-fast-feedback.md): decision 11 (Cycles 04 to 06) and decision 13 (the time watch warns);
2. this document's Product-Owner Decisions;
3. AGENTS.md on main;
4. the ticket, which is also the coverage-tool ticket (decision 1).

## Entry Evidence And Dependency Boundary

- Planned against main `73fda2ee` (2026-12-20). The ticket's branch has main merged in (`3447e31e`).
- Cycle 04 is closed, merged at `f82cbe57`. Its Build run 50615081947 (`a0f5b1fa`, `suite=regression`, all platforms) passed, apart from known flakes and one macOS desktop test (vh-tpds8, Wave decision 14). That run's JUnit files are this Cycle's timing reference (design F-7).
- Read-only research, 2026-12-20, covered three areas (design Baseline Facts):
  - GitHub's run data: the six full Linux x86_64 jobs since 2026-12-18, and the Windows and macOS partitions;
  - the platform-specific code in `src/` and `tests/`;
  - the coverage tool's behaviour with Nix, nextest and this suite.
- The nightly Regression run of 2026-12-20 (50615983719) was cancelled by its 165-minute timeout. Its runner was about 1.8 times slower than the reference; 8,137 of 9,010 tests had passed and none had failed (design F-9).
- Cycle 04's inventory runs hold the failures that this Cycle's set must still catch (decision 3): Build 50365398322 (Windows, 607 failures) and 50331970003 (macOS, 75). Their JUnit artifacts expire about 2027-03-18.

## Scope

1. **A coverage tool in Devenv** and a documented command (K-1, K-2).
2. **A baseline** of the coverage of the whole regression suite and of each test binary, measured on Linux (K-2).
3. **A per-module measurement** (decision 2): each test module's coverage, from one instrumented run (K-3).
4. **A smaller Windows and macOS test set**, chosen from that measurement under the owner's rule (decision 3), with its coverage, run time and exclusions recorded. Build uses it by default on those platforms (decision 4; K-4 to K-6).
5. **A time watch** on the nightly run (Wave decision 13; decision 5; K-7).
6. **The nightly's timeout**, set from the slow runners (decision 6; K-8).

## Explicit Exclusions And Downstream Obligations

- **Speed on Windows and macOS** is Cycle 06's (vh-smwk9): Defender or a Dev Drive, test threads, a shared test archive, the number of partitions and their kind (`count:` against `slice:`), and Build's per-platform `regression_timeout`s, including Linux x86_64's 165 minutes (L-5).
- **Coverage on Windows and macOS** is not measured; the set's coverage is Linux's (L-1).
- **Coverage in CI:** no workflow measures coverage; the command is local.
- **Doctests and branch coverage** both need nightly Rust (design F-4). Doctests still run on every platform.
- **Tests that fail only under coverage** are recorded, not fixed (design R-15).
- **Linux's runs**, the nightly and Build's Linux jobs, keep the whole suite (decision 4).
- **vh-qvz7e, vh-tpds8 and vh-3sb0p** keep their retries.

## Departures From The Ticket And AGENTS.md

1. **The whole regression suite runs locally for this ticket**, under coverage: once as a trial of four groups, then whole (design Part C). AGENTS.md says nobody runs it for a ticket, and its Testing Strategy stops any command at 15 minutes and keeps whole targets out of the steps. Neither rule applies to these two runs, nor to the instrumented build each one makes, because the measurement is this ticket's scope. Every other command between steps stays an exact name.
2. **The nightly's timeout is this Cycle's** (decision 6). Cycle 04's documents left it to Cycle 06 (Cycle 04's Exclusions and its L-4).
3. **The budget is normalized for the runner's speed** (decision 5). The ticket said "about 1.25 times the measured times"; Wave decision 13 had already asked for a measure less sensitive to the runner's speed.
4. **The owner's rule decides what the set keeps** (decision 3), in place of the ticket's "keeps every test of code that differs by platform (cfg gates, paths, the file system, processes, terminals, the SSH agent)". Three things stand in for the ticket's list:
   - every covered region of a platform file is kept;
   - every test that runs only on Windows or macOS is kept;
   - a review by hand of the excluded groups restores any group whose tests are about one of the ticket's subjects and that no kept group also tests (design Part D).

## Required Contract

K-1. **The coverage tool** (design Part A). Devenv provides `cargo-llvm-cov` and the LLVM tools of the LLVM version that rustc reports, with `LLVM_COV` and `LLVM_PROFDATA` set, and `devenv shell -- cargo llvm-cov --version` runs. `scripts/check-toolchain.sh` fails when those tools' LLVM major version differs from rustc's. It checks nothing more when `LLVM_COV` is unset, as in the workflows.

K-2. **The command and the baseline** (design Parts B and C). AGENTS.md documents the measurement command. One run of it on Linux records:
- the whole suite's line, region and function coverage of product code (design Conventions), and each test binary's;
- the tests that failed or were stopped under coverage;
- the groups that left no profile;
- the classes of profile the design knows are lost (design F-6).

The numbers are in the execution ledger and the review-ready comment.

K-3. **The per-module measurement** (decision 2; design Part C). The same run files each test's coverage, together with the processes the test starts, under its group (design Conventions), and a report gives each candidate group's covered product lines, and each binary's small groups' together. The tooling is committed under `scripts/coverage/`, so the measurement can be repeated, and its pure logic has unit tests.

K-4. **The smaller set** (decisions 2 to 4; design Parts D and E). It is a list of excluded groups, chosen by the selection rule from each group's Windows and macOS seconds in run 50615081947 and its covered lines, and then reviewed by hand. The list never excludes a group that:
- holds a test that runs only on Windows or macOS;
- holds a test that failed or was stopped under coverage, or left no profile;
- holds the last kept failing test of a Cycle 04 cause;
- is the only kept coverage of a line in a platform file.

Each restoration by hand is recorded with its reason. The list is written as a per-platform `default-filter` override of the regression profile for Windows and macOS, each excluded group with its seconds in a comment. Linux runs everything.

K-5. **The trade, recorded** (decision 3):
- the check holds the set to at least 90% of the whole suite's covered product regions, and reports whether it reaches the 95% aim;
- it keeps every covered region in platform files;
- a table of Cycle 04's causes names, for each cause, a failing test that the set keeps and that runs on that cause's platform today;
- the excluded groups are named with their seconds;
- Windows' and macOS's run times with the set come from a Build run;
- the owner accepts the trade (decision 10).

K-6. **Build** (decision 4; design Part E):
- Windows' and macOS's `suite=regression` jobs run the set by default;
- a `whole` input runs every test there;
- a filtered run ignores the default filter, so its filter selects from every test;
- the run's name says when it is whole;
- the doctests and the desktop release lint are unchanged.

K-7. **The time watch** (Wave decision 13, decision 5; design Part F). After the nightly's tests, a step writes to the run's summary page:
- each test binary's test count and seconds;
- the run's speed against a committed baseline;
- the whole run's and the SSH-harness targets' normalized and raw seconds, with their budgets;
- the 40 slowest tests.

It raises a warning annotation in three cases:
- a normalized total is over 1.25 times its baseline;
- a raw total is over 1.25 times its baseline at the slowest runner speed measured;
- the baseline has grown stale, a guard beyond decision 5.

It never fails the run, and the same script reads a local run's JUnit files.

K-8. **The nightly's timeout** (decision 6; design Part G): `regression.yml`'s job timeout is 240 minutes, about 1.25 times the slow runners' run.

K-9. **AGENTS.md** (design Part H) covers:
- the coverage command, and when to use it;
- the smaller set, how to run the whole suite, and how the list changes;
- the time watch, and how its baseline changes;
- the new scripts' tests in the area table.

`slowest-tests.py`'s line stays.

K-10. **The end state:**
- Build `suite=regression`, `platforms=all`, runs with the set. Every Windows and macOS job is green, with its time recorded, apart from known flakes passing on retry and vh-tpds8's macOS test (Wave decision 14).
- A Regression run of the branch shows the summary. With its budget set below the measured time, it raises the warning; the budget is then set back.

## Acceptance And Exit Evidence

| Row | Evidence |
| --- | --- |
| K-1 | `devenv shell -- cargo llvm-cov --version`; `scripts/check-toolchain.sh` passing, and failing once by hand with `LLVM_COV` pointed at a tool of another major version |
| K-2 | The measurement's summary (whole and per binary) in the ledger and the review-ready comment, with the failed and stopped tests, the groups without a profile and the known losses named |
| K-3 | The per-group report; the tooling's unit tests (`python3 -B -m unittest discover -s scripts/tests`); the trial recorded at the design checkpoint (plan Task 4) |
| K-4 | The override in `.config/nextest.toml`; `cargo nextest list` counts on Linux with and without it applied (design Part E); the protections and the restorations in `selection.md` |
| K-5 | The check's output (regions kept, the platform files' regions kept, the cause table); the excluded list with seconds; the Build run's times; decision 10 |
| K-6 | The diff; the Build run with the set, with nextest's skipped count on Windows and macOS (K-10); one filtered Windows run that names an excluded test and runs it; `whole`'s own path by reading (L-8) |
| K-7 | The script's unit tests; the Regression run's summary page; its warning with the budget lowered |
| K-8 | The diff |
| K-9 | The diff |
| K-10 | Build `suite=regression`, `platforms=all`, and a Regression dispatch of the branch, each with the owner's approval: links and results |
| Gates | The static gates; the local CI tier; `nextest list` and `show-config test-groups` with the regression profile; the scripts' unit tests; `git merge-tree --write-tree HEAD origin/main` clean; the latest CI run green |

## Product-Owner Decisions

1. **The scope** (2026-12-18, when Wave 08 gained Cycles 04 to 06): a coverage tool, a documented command and a Linux baseline; a smaller Windows and macOS test set chosen from the measurement; and a time watch on the nightly. No coverage-tool ticket existed, so this ticket is it.
2. **Coverage per test module** (2026-12-20). One instrumented local run files each test's coverage under its module. A script proposes which groups Windows and macOS skip, by their time there and by what only they cover, and the proposal is reviewed by hand. Rejected: coverage per binary only; time and judgment only.
3. **The trade rule** (2026-12-20). The set keeps at least 90% of the whole suite's covered regions, measured on Linux, aiming for 95%; every covered region in files with platform gates; and a failing test for every Cycle 04 failure cause. The owner accepts the result at the end. Rejected: a 99% floor; half the time as the target; no target.
4. **Where the set is used** (2026-12-20). Every Build regression run on Windows and macOS uses it by default, the pre-release runs too, and a Build input runs the whole suite there on demand. Linux, nightly and Build, always runs everything. Rejected: whole pre-release runs; Linux aarch64 too.
5. **The budget** (2026-12-20). Totals are divided by the run's speed (the median per-test ratio against a committed baseline), with a warning over 1.25 times the baseline. A second warning fires when a raw total passes 1.25 times the slowest runner speed measured, which catches a slowdown that hits every test alike. Rejected: normalized only; an absolute budget from several runs.
6. **The nightly's timeout in this Cycle** (2026-12-20): set from the slow runners, about 240 minutes, under the 345 cap. Build's matrix timeouts stay with Cycle 06, and the red night of 2026-12-20 gets no follow-on ticket. Rejected: leaving it to Cycle 06; a separate ticket.
7. **The planning documents are managed documents** (standing owner preference, 2026-11-25), and the owner said to write them on 2026-12-20.
8. **Platform files are those whose product code is gated** (2026-12-20, at approval): a file whose platform gates are only in its inline tests is not one (design R-20, F-17). Rejected: counting gates in test code too, which would keep the entry-limit tests in `discovery.rs`.
9. **Approved** (2026-12-20): the three documents at revision 3; execution subagent-driven, implementers on Sonnet 5.5 high, this session as controller for the measurement runs, the dispatches and the ledger; implementation authorized; the plan's three dispatches approved in advance (Task 2's Regression run, Task 9's Build runs on all platforms and on Windows with a filter), any other dispatch or rerun needing its own approval; the factory not running (the owner, for Tasks 4 and 5). Rejected: inline execution.
10. **The trade accepted** (2026-12-20, after Build 50681487190): Windows and macOS skip 2,634 and 2,693 tests by default (the aim list's 429 groups), cutting their test-seconds by 57% and 52% (Windows' jobs 35 to 63 minutes against 65 to 91, macOS's 41 to 49 against 65 to 67), keeping 94.69% of the whole suite's covered regions, all 58,045 covered regions of the platform files, and a failing test for every Cycle 04 cause that can still run on its platform. Rejected: the floor list (502 groups, 93.35%); changes to the list.

## Known Limits

- L-1. Coverage is measured on Linux x86_64, so code compiled only for Windows or macOS (design F-12) is not measured. The set keeps every test that runs only there (K-4), and every group that alone covers a line of a platform file; those groups hold that code's shared callers.
- L-2. Some profiles are lost: from processes that end by a signal, `_exit` or `abort`, and from children started in the factory's sandbox, which clears the environment (design F-6). One test's lost profile inside a pooled group cannot be seen. Doctests and branches are not measured.
- L-3. A test added later to an excluded group is excluded on Windows and macOS too. AGENTS.md's rule (K-9) is the guard; nothing checks it.
- L-4. Normalizing hides a slowdown that hits every test alike, until a run on a slow runner passes the raw ceiling.
- L-5. Build's Linux x86_64 `regression_timeout` (165 minutes) still cuts off a run on a slow runner, until Cycle 06 resets it.
- L-6. The selection rests on one run's times (50615081947) and one coverage run.
- L-7. A nightly that its timeout cancels has no JUnit file, so no summary and no warning; the timeout itself is that night's signal.
- L-8. `whole`'s own path is checked by reading. A filtered run shows the flag it shares with `whole`, and no unfiltered `whole=true` run is dispatched.
- L-9. The new scripts' unit tests run locally only, as the release scripts' do; CI runs no Python tests.

## Open Questions

None. What makes a file a platform file, and the execution method, were settled at approval (decisions 8 and 9).

## Notes For Other Records

- **At approval:** promote the three documents to main, each with its own preview (promotion pre-authorized by the owner, 2026-12-20).
- **vh-smwk9:** a comment at approval covering five points, and a follow-up at the close with the set's measured times:
  - the nightly's timeout is now this Cycle's (decision 6), and Build's matrix timeouts stay Cycle 06's;
  - Windows and macOS run the smaller set by default, so Cycle 06 measures that set; `whole=true` runs, which this Cycle does not measure, need their own partitions and timeouts;
  - Windows' and macOS's `regression_timeout` is still 345 minutes, against jobs of 65 to 91 minutes;
  - AGENTS.md's "Windows' regression run does not fit that yet (vh-nnt39)" stays for Cycle 06;
  - Build's Linux x86_64 job can still be cut off on a slow runner (L-5).
- **At the close:** the Wave 08 document gains a decision recording this Cycle's choices (decisions 2 to 6, 8 and 10), and Cycle 05's boxes are ticked; it is saved and promoted with the owner's go-ahead.

## Review Record

| Source | Concern | Classification | Resolution | Evidence |
| --- | --- | --- | --- | --- |
| Planning, 2026-12-20 | How to choose the smaller set | decision | Coverage per test module (decision 2) | the owner's answer in chat |
| Planning | How much coverage to give up | decision | At least 90%, aiming for 95%, with the platform files and Cycle 04's causes kept (decision 3) | the owner's answers in chat |
| Planning | Which runs use the set | decision | Windows and macOS by default, with a whole-suite input (decision 4) | the owner's answer in chat |
| Planning | GitHub's runners vary 1.0 to 1.8 times | decision | A normalized budget with a raw ceiling (decision 5) | design F-8 |
| Planning | The nightly of 2026-12-20 was cut off | decision | Its timeout in this Cycle (decision 6) | run 50615983719 (design F-9) |
| Planning | Most of Cycle 04's Windows failures came from shared code | settled | The set drops groups whose coverage other kept groups repeat, never the only kept coverage of a platform file's line (K-4) | design F-10 |
| Review round 1, source and feasibility, at revision 1 | 0 Blocking, 4 Important, 15 Minor | settled | Summarized after the table | design F-3, F-5, F-7, F-10; the reviewer's counts from the reference JUnit |
| Review round 1, contract and consistency, at revision 1 | 0 Blocking, 11 Important, 12 Minor | settled | Summarized after the table | Departure 4, K-2 and K-4 to K-6, decision 6's wording, L-7 to L-9, the plan's Tasks 0 to 11 |
| Review round 2, scoped re-review, at revision 2 | 0 Blocking, 5 Important, 15 Minor | settled; its open question became decision 8 | Summarized after the table | design Parts B to D, F-16, F-17, R-13, R-20; the plan's Tasks 1 to 11 |
| Approval, 2026-12-20 | Platform files; the execution method; dispatches | decision | Decisions 8 and 9 | the owner's answer in chat |

Round 1's resolutions, source and feasibility (Important findings):
- Groups as first defined gave 1,913 groups, not 692. They are now modules, SSH case names by three words and other short names by two, with tests of 300 seconds or more alone and groups under 30 seconds never candidates: 2,343 groups, 681 candidates.
- A profile that `inherits` loses the overrides, so the measurement uses the regression profile.
- The one-test instrumented check was a full build; it moved into the trial.
- The trial now samples four binary classes.

Its Minor findings were fixed in place: v0.9.0's citations; the settled U-1 to U-3; the product-code rule's gaps; an absolute `LLVM_PROFILE_FILE`; `binary_id(=…)` and a `'''` string; multi-file JUnit input; a negative toolchain check that can fail; the citations; and list-phase profiles.

Round 1's resolutions, contract and consistency (Important findings):
- Lines select and the check enforces regions (R-19).
- The ticket's rule became departure 4, with a review by hand.
- Groups with failed, stopped or lost profiles are protected.
- The tools' inputs are named.
- Cause tests must run on their platform today.
- The filtered run is planned, and `whole` is checked by reading (L-8).
- Linux's cut-off rule is written down.
- `slowest-tests.py` stays.
- The acceptance is a decision (now decision 10), with a path back.
- The vh-smwk9 note is widened.

Its Minor findings were fixed in place.

Round 2's resolutions (Important findings):
- A module's or key's clause left its solo tests in, so it now leaves them out.
- The review's restorations reach `check` through `restored.json`.
- The measurement runs in its own systemd unit, since systemd-oomd kills by cgroup and `setsid` stays in the terminal's.
- The cause table's unit test reads a fixture, not the downloads.
- `check` writes one output per list.

Its Minor findings were fixed in place: the check's restoration fallback and ties; `report --inputs`; a stale JUnit file; the revert rule; the product-code scan; the trial's groups, now candidates; the group example; this document's wording; the stop's task; decision 8's save; checks that can fail; the self-review rows. One, M-6, became decision 8.
