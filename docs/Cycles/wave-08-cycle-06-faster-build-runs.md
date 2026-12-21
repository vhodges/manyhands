---
id: 01MAB7XR73TMAHSTBYQ4TFA6GS
title: 'Wave 08 Cycle 06: Faster Build Regression Runs'
manyhands_managed: true
manyhands_kind: document
---
# Wave 08 Cycle 06: Faster Build Regression Runs

Ticket: vh-smwk9 (`01MA4X8KCYDNBDSAZKJA9Y6Y05`), branch `manyhands/ticket/01MA4X8KCYDNBDSAZKJA9Y6Y05`. Wave: [Wave 08](../Waves/wave-08-fast-feedback.md). Design: [Cycle 06 design](../plans/2026-12-20-wave-08-cycle-06-faster-build-runs-design.md). Plan: [Cycle 06 implementation plan](../plans/2026-12-20-wave-08-cycle-06-faster-build-runs-implementation.md). Predecessor: Cycle 05, vh-srrac (closed 2026-12-20, merged at `085a07da`). It takes vh-nnt39's speed part and vh-qvz7e, and closes both (Wave decision 14).

Status: **draft**, revision 1 (2026-12-20). Not yet independently reviewed. Nothing of the Cycle has been run.

## Purpose And Authority

Cycle 05's smaller set brought Windows' and macOS's Build regression jobs to 35 to 63 and 41 to 49 minutes (Build 50681487190), so they fit their 345-minute timeout by a wide margin. Three things are left:
- Build's regression run is now as long as its Linux jobs, which run the whole suite in one job each: Linux x86_64 took 141.5 of its 165 minutes;
- about half of every Windows and macOS job is compiling, and Windows' tests run three to four times slower than Linux's;
- no timeout is set from a measured run, and five Windows tests outrun their deadlines under load (vh-qvz7e).

This Cycle measures the candidate speed-ups on GitHub's runners and keeps those that help, splits every platform's run across jobs of about the same length, makes vh-qvz7e's tests detect hangs instead of measuring speed, and sets each platform's timeout from measured runs.

There is no PRD or RFC for this Wave. The authorities, in order:
1. the owner's decisions in the [Wave 08 document](../Waves/wave-08-fast-feedback.md): decision 11 (Cycles 04 to 06), decision 14 (vh-qvz7e is this Cycle's) and decision 15 (the smaller set);
2. this document's Product-Owner Decisions;
3. AGENTS.md on main;
4. the ticket, and the two it closes: vh-nnt39 (`01MA4SJ5AVCDBZFV1F0VX0H22P`) and vh-qvz7e (`01MA9GHJYRSAMQ1DHQXCZFNBH2`).

## Entry Evidence And Dependency Boundary

- Planned against main `6e7bfed2` (2026-12-20). The ticket's branch has main merged in (`9e100b19`).
- Cycle 05 is closed, merged at `085a07da`. Its Build 50681487190 (`suite=regression`, all platforms, the smaller set) is this Cycle's "before" for the set; Build 50615081947 (every test, at `a0f5b1fa`) is its "before" for a whole run (design F-2, F-3).
- Read-only research, 2026-12-20 (design Baseline Facts): every job's step times and logs of Builds 50681487190, 50615081947 and 50681504717 and of the four Regression runs; the JUnit files of the two Build runs; the runner images and nextest's documentation; the test code that starts processes, makes temporary directories or waits.
- The ticket's comments of 2026-12-19 and 2026-12-20 (the nightly's timeout moved to Cycle 05; the set's measured times; `count:` partitions uneven; three of vh-qvz7e's tests now skipped on Windows by default).

## Scope

1. **A trial on GitHub's runners** that measures, on one runner at a time, each candidate against today's setting (K-1): Windows' temporary directory on D:, test threads above the core count, and two compile settings.
2. **The kept speed-ups** in Build (K-2 to K-4).
3. **Partitions** of even size on every platform, Linux included (decision 2; K-5).
4. **The entry-limit tests start first** on Windows if they are still long (decision 7; K-6).
5. **vh-qvz7e**: its five tests made to fit Windows' runners, the SSH harness keeping a failing case's panic, and their retry entry removed (K-7).
6. **Each platform's timeout** from measured runs (decisions 5 and 6; K-8).
7. **The coverage tools** reading a partitioned Linux run (K-9).
8. **AGENTS.md** (K-10).

## Explicit Exclusions And Downstream Obligations

- **The nightly Regression run** stays one Linux x86_64 job with its 240-minute timeout (Cycle 05, decision 6); its slowest run took 180.9 minutes (design F-10). Its build keeps today's settings.
- **The CI workflow** is unchanged.
- **The smaller set** is unchanged (Wave decision 15): its list changes only from a new measurement.
- **No shared test archive, no dependency cache, no Dev Drive, no Defender change** (decision 4; design F-11, F-13; Departure 3).
- **macOS's runner** is not tuned beyond threads and compile settings: its tests already run at Linux's speed (design F-6).
- **The other retried tests** (vh-ewntb, vh-tcnyx, vh-tpds8, vh-3sb0p) keep their entries.
- **Local runs** are unchanged: the settings are Build's (design Part D).

## Departures From The Ticket And AGENTS.md

1. **Linux is partitioned too** (decision 2). The ticket named Windows and macOS; Linux is now the longest part of a Build run.
2. **Timeouts are twice the slowest measured job** (decision 5), in place of AGENTS.md's "about 1.5 times a measured run" (Cycle 03's R-10).
3. **Two of the ticket's candidates are settled without a run**, against its "each measured before it is kept". Defender's real-time scan is already off on the runner image, with C:\ and D:\ excluded (design F-11), so a Defender change or a Dev Drive has nothing to remove. A shared archive cannot shorten a job: every test job still waits for one compile (design F-13; decision 4).
4. **A temporary `trial` input** in Build exists only on the ticket branch, for the trial's dispatches, and is removed before review-ready (design Part A). It never reaches main.

## Required Contract

K-1. **The trial** (design Part A). A Build dispatch on the ticket branch with `trial=true` runs one trial job each on Windows, macOS and Linux x86_64. Each job:
- builds the test targets twice on its runner, with today's settings and with the candidate settings, and records each build's time;
- runs one fixed subset of the regression profile's tests under each variant in turn, the baseline variant first and again last;
- on Windows, records whether D: makes 8.3 short names, and runs one entry-limit test with the temporary directory on D:;
- uploads its JUnit files and timings.

A candidate is kept only when it shortens its measure by at least 10% and adds no failure, on a runner whose baseline repeated within 10% (design Part A). The results and each candidate's verdict go in the execution ledger.

K-2. **Windows' temporary directory** (decision 3; design Part B). If kept, every Windows Build job, both suites, points `TMP` and `TEMP` at the 8.3 short spelling of a long-named directory on D: before it compiles, and fails with a message naming the cause if D: gives it no short name. If the trial shows that D: cannot make 8.3 names, the step uses the plain path instead and the review-ready comment says so.

K-3. **Test threads** (design Part C). Each matrix entry names its thread count; a count above the core count is used only where the trial kept it.

K-4. **Compile settings** (decision 4; design Part D). The kept settings are environment variables of Build's jobs, both suites: debug information as line tables only on every platform, and the `rust-lld` linker for `x86_64-pc-windows-msvc`. Local builds, the nightly and CI are unchanged.

K-5. **Partitions** (decision 2; design Part E):
- every platform's regression suite is split with nextest's `slice:k/n`;
- Linux x86_64 and aarch64 are split too;
- each platform's count is set at the trial checkpoint, so that its slowest job is projected at about 60 minutes or less, with at most 20 jobs in a run and at most 5 on macOS;
- each platform's first job still runs the doctests and the desktop release lint;
- each job's JUnit artifact is `junit-<target>-<k>of<n>`, or `junit-<target>` for an unsplit run.

K-6. **The entry-limit tests start first** on Windows (decision 7; design Part F), through a nextest priority, if the trial's entry-limit test on D: still takes more than 300 seconds.

K-7. **vh-qvz7e** (design Part G):
- the SSH harness prints a failing case's panic location (source file and line) in every SSH target, and its panic message in the targets with output privacy once their output scan has passed;
- the SSH harness's watchdog, the CLI helper's per-call limit and the promotion cases' waits become bounds on a hang, not on speed, each with its reason in code;
- what fails in `quality2_f11_preserves_active_child_handoff` is found, or recorded as not reproduced;
- the five tests' Windows-only retry entry is removed;
- the five pass on Windows, without retries, in a whole run.

K-8. **Timeouts** (decisions 5 and 6; design Part H). Each matrix entry's `regression_timeout` is twice the slowest job of that platform in the Cycle's final set run and whole run (K-11), rounded up to 5 minutes and at most 345. A filtered run's timeout is 345.

K-9. **The coverage tools** (design Part I). `scripts/coverage/measure.py` reads every partition of Linux x86_64's JUnit artifact together, as it reads Windows' and macOS's, and no other Linux platform's, with a unit test.

K-10. **AGENTS.md** (design Part J): the timeout rule; the partitions and their artifact names; Windows' temporary directory; the compile settings; "Windows' regression run does not fit that yet (vh-nnt39)" removed.

K-11. **The end state**, at the final commit, each run dispatched under decision 9:
- Build `suite=regression`, `platforms=all`, with the set: every job green and inside the timeout K-8 sets, apart from vh-tpds8's macOS test and the known flakes passing on retry;
- Build `suite=regression`, `platforms=all`, `whole=true`: the same, with vh-qvz7e's five tests passing on Windows without retries;
- Build `suite=ci`, `platforms=all`: green;
- every platform's before and after times recorded, and vh-nnt39 and vh-qvz7e closed with the Cycle.

## Acceptance And Exit Evidence

| Row | Evidence |
| --- | --- |
| K-1 | The trial run's link; its per-variant and per-build table in the ledger, with each candidate's verdict |
| K-2 | The diff; a Windows job log printing the short path; the review-ready comment if the plain path is used |
| K-3 | The diff; the test step's printed arguments |
| K-4 | The diff; the compile times of the final runs against F-2's |
| K-5 | The diff; the final runs' job list, with each job's tests and minutes |
| K-6 | The diff, if kept; the entry-limit tests' start times in the final runs' JUnit files |
| K-7 | The diff; the filtered Windows run's result; the whole run's JUnit showing the five without retries |
| K-8 | The diff; the table of each platform's slowest job and its timeout |
| K-9 | The unit test (`python3 -B -m unittest discover -s scripts/tests`) |
| K-10 | The diff |
| K-11 | The three Build runs' links and results; the before and after table |
| Gates | The static gates; the local CI tier; the area's own tests for `tests/support/ssh_*` (every SSH-harness target, whole) and for `tests/support/cli.rs`; `nextest list` and `show-config test-groups` with the regression profile; the scripts' unit tests; `git merge-tree --write-tree HEAD origin/main` clean; the latest CI run green |

## Product-Owner Decisions

1. **The scope** (2026-12-18, when Wave 08 gained Cycles 04 to 06; Wave decisions 11 and 14): the ticket's list, measured before it is kept, with vh-nnt39's speed part and vh-qvz7e.
2. **The whole Build run** (2026-12-20). The Cycle shortens Build's whole regression run, so Linux x86_64's and aarch64's runs are split across jobs too, besides Windows' and macOS's speed-ups. Rejected: Windows and macOS only, with Linux's timeout raised.
3. **Windows' temporary directory** (2026-12-20). If D: is faster, `TMP` and `TEMP` move there through the 8.3 short spelling of a long-named directory, so the short-name alias that Cycle 04 fixed stays tested; if D: cannot make 8.3 names, the plain path, said so. Rejected: the plain path from the start; leaving it on C:.
4. **Compile time** (2026-12-20). Build-only settings are measured (debug information as line tables, `rust-lld` on Windows) and kept if they help. Rejected: a shared nextest archive, which cannot shorten a job's wall time; a dependency cache, which only a run on main can save, expires after 7 idle days and shares CI's 10 GB.
5. **Timeouts** (2026-12-20): twice the slowest job measured on the platform in this Cycle's runs, rounded up to 5 minutes, never above 345. Rejected: 1.5 times a measured run (Cycle 03's R-10), which a runner 1.8 times slower would outrun; keeping 345 on Windows and macOS.
6. **Whole runs** (2026-12-20): one timeout per platform, set from both a set run and a `whole=true` run. Rejected: 345 for whole runs, unmeasured; more jobs for whole runs.
7. **The entry-limit tests** (2026-12-20): if moving the temporary directory does not bring them down, they start first in their job. Rejected: injecting a smaller limit into product code; leaving them.
8. **The planning documents are managed documents** (standing owner preference, 2026-11-25), and the owner said to write them on 2026-12-20.
9. **Dispatches pre-authorized** (2026-12-20, "Dispatches are pre-authorized"): the plan's dispatches, as its Global Constraints list them, each recorded in the ledger.

## Known Limits

- L-1. The trial compares variants on one runner per platform. Runners of one class vary by up to 1.8 times (design F-9), so a final run's minutes differ from the trial's projection; the 10% rule and the repeated baseline guard the comparison, not the projection.
- L-2. Each timeout rests on two runs per platform. A runner more than twice as slow as the slowest measured still cuts a job off.
- L-3. A filtered run's timeout is 345 whatever it selects, so a filter that hangs costs up to 345 minutes.
- L-4. The 8.3 alias is tested through one short component of the temporary directory's path, as `RUNNER~1` was; `path_identity`'s own 8.3 case still skips on a volume without short names.
- L-5. The kept compile settings apply to Build only: the nightly and local runs keep full debug information, so a Build failure's backtrace carries file and line but no variable information.
- L-6. vh-qvz7e's evidence is one whole run under load; a flake rarer than that is not seen.
- L-7. In the SSH targets without output privacy (`cli_remote`, `remote_observation`, `ssh_fixture`, `ssh_transport`), a panic's message stays withheld; only its location is printed (design R-9).

## Open Questions

None.

## Notes For Other Records

- **At approval:** promote the three documents to main, each with its own preview.
- **vh-nnt39 and vh-qvz7e:** a comment on each at review-ready with this Cycle's evidence; each closed with the Cycle, after the owner sees its close preview.
- **At the close:** the Wave 08 document gains a decision recording this Cycle's choices (decisions 2 to 7), Cycle 06's boxes are ticked, and AGENTS.md's CI numbers are its record; it is saved and promoted with the owner's go-ahead. Cycle 06 is the Wave's last: whether the Wave closes then is the owner's.

## Review Record

| Source | Concern | Classification | Resolution | Evidence |
| --- | --- | --- | --- | --- |
| Planning, 2026-12-20 | Linux is now the longest part of a Build run | decision | Linux split too (decision 2) | design F-2, F-9 |
| Planning | Windows' temporary directory is on C: as an 8.3 alias that Cycle 04's fixes depend on | decision | D: through a short alias (decision 3) | design F-11, F-12 |
| Planning | Compiling is about half of each job | decision | Build settings measured, no archive or cache (decision 4) | design F-2, F-4, F-13 |
| Planning | Runners vary 1.8 times | decision | Twice the slowest measured (decision 5) | design F-9 |
| Planning | Whole runs are longer than the set's | decision | One timeout from both runs (decision 6) | design F-3 |
| Planning | One entry-limit test sets Windows' longest job | decision | Start first if still long (decision 7) | design F-7 |
| Planning | Defender is already off on the image | settled | Not measured (Departure 3) | design F-11 |
| Planning | `measure.py` reads only the first Linux artifact | settled | Read Linux x86_64's partitions together (K-9) | design F-17 |
| Planning | The SSH harness copies no child output into failures, for privacy | settled | Location always, message only after the scan (K-7, R-9) | design F-16 |
