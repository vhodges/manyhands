---
id: 01MAB7XR73TMAHSTBYQ4TFA6GS
title: 'Wave 08 Cycle 06: Faster Build Regression Runs'
manyhands_managed: true
manyhands_kind: document
---
# Wave 08 Cycle 06: Faster Build Regression Runs

Ticket: vh-smwk9 (`01MA4X8KCYDNBDSAZKJA9Y6Y05`), branch `manyhands/ticket/01MA4X8KCYDNBDSAZKJA9Y6Y05`. Wave: [Wave 08](../Waves/wave-08-fast-feedback.md). Design: [Cycle 06 design](../plans/2026-12-20-wave-08-cycle-06-faster-build-runs-design.md). Plan: [Cycle 06 implementation plan](../plans/2026-12-20-wave-08-cycle-06-faster-build-runs-implementation.md). Predecessor: Cycle 05, vh-srrac (closed 2026-12-20, merged at `085a07da`). It takes vh-nnt39's speed part and vh-qvz7e, and closes both (Wave decision 14).

Status: **approved**, 2026-12-21 (decision 16): revision 4 (Cycle document `8e162be8`, design `3bee6f79`, plan `c17351db`). Revision 1 had two independent reviews, and revisions 2 and 3 a scoped re-review each (Review Record); revision 4's edits have not been reviewed. Execution: subagent-driven (decision 16). Implementation: done and reviewed, 2026-12-21 (decisions 17 to 23; the execution ledger, `docs/plans/2026-12-20-wave-08-cycle-06-faster-build-runs-execution.md`, holds every run).

## Purpose And Authority

Cycle 05's smaller set brought Windows' and macOS's Build regression jobs to 35 to 63 and 41 to 49 minutes (Build 50681487190), well inside their 345-minute timeout. Three things are left:
- a Build regression run now lasts as long as its Linux jobs, which run the whole suite in one job each: Linux x86_64 took 141.5 of its 165 minutes;
- about half of every Windows and macOS job is compiling, and Windows' tests run three to four times slower than Linux's;
- Windows', macOS's and Linux aarch64's timeouts are the 345-minute cap, Linux x86_64's 165 minutes came from one run of 108 (Cycle 03's R-10), and five Windows tests outrun their deadlines under load (vh-qvz7e).

This Cycle measures candidate speed-ups on GitHub's runners and keeps those that help, splits every platform's run into jobs of about the same length, makes vh-qvz7e's tests detect hangs instead of measuring speed, and sets each platform's timeout from measured runs.

There is no PRD or RFC for this Wave. The authorities, in order:
1. the owner's decisions in the [Wave 08 document](../Waves/wave-08-fast-feedback.md): decision 10 (Cargo profile changes were Cycle 02's, against CI's measured timings; this Cycle's are Build-only), 11 (Cycles 04 to 06), 12 (Build's filter and partitions), 13 (the time watch), 14 (vh-qvz7e is this Cycle's) and 15 (the smaller set);
2. this document's Product-Owner Decisions;
3. AGENTS.md on main;
4. the ticket, and the two it closes: vh-nnt39 (`01MA4SJ5AVCDBZFV1F0VX0H22P`) and vh-qvz7e (`01MA9GHJYRSAMQ1DHQXCZFNBH2`).

## Entry Evidence And Dependency Boundary

- Planned against main `6e7bfed2` (2026-12-20). The ticket's branch has main merged in (`9e100b19`).
- Cycle 05 is closed, merged at `085a07da`. Its Build 50681487190 (`suite=regression`, all platforms, the smaller set) is this Cycle's "before" for the set; Build 50615081947 (every test, at `a0f5b1fa`) is its "before" for a whole run (design F-2, F-3).
- Read-only research, 2026-12-20 (design Baseline Facts): the step times and logs of every job of Builds 50681487190, 50615081947 and 50681504717 and of the four Regression runs; the JUnit files of the two Build runs; Cycle 04's Windows logs of Build 50577753475; the runner images and nextest's documentation; the test code that starts processes, makes temporary directories or waits.
- The ticket's comments: the nightly's timeout moved to Cycle 05; the set's measured times; `count:` partitions uneven; three of vh-qvz7e's tests now skipped on Windows by default.

## Scope

1. **A trial on GitHub's runners**, measuring each candidate against today's setting on one runner at a time, on all four platforms (K-1): Windows' temporary directory on D:, test threads above the core count, debug information as line tables, and on Windows the `rust-lld` linker.
2. **The kept speed-ups** in Build (K-2 to K-4).
3. **Partitions** of even size on every platform, Linux included (decision 2; K-5).
4. **The entry-limit tests start first** on Windows unless D: brings them down (decision 7; K-6).
5. **vh-qvz7e**: its five tests made to fit Windows' runners, a failing SSH case's panic printed as decision 11 allows, and their retry entry removed (K-7).
6. **Each platform's timeout** from measured runs (decisions 5 and 6; K-8).
7. **The coverage tools** reading a partitioned Linux run (K-9).
8. **AGENTS.md** (K-10).

## Explicit Exclusions And Downstream Obligations

- **The nightly Regression run** stays one Linux x86_64 job with its 240-minute timeout (Cycle 05, decision 6); its slowest run took 180.9 minutes (design F-10). Its build keeps today's settings.
- **The CI workflow** is unchanged.
- **The smaller set** is unchanged (Wave decision 15): its list changes only from a new measurement.
- **No shared test archive and no dependency cache** (decision 4). **No Defender change, no Dev Drive and no Git setting** (decision 10; Departure 3).
- **macOS's runner** is not tuned beyond threads and compile settings: its tests already run at Linux's speed (design F-6).
- **The other retried tests** (vh-ewntb, vh-tcnyx, vh-tpds8, vh-3sb0p) keep their entries.
- **The entry-limit tests' 60-minute Windows limit** (Cycle 04's decision 21, which its ledger left for Cycle 06 to revisit) stays: a bound costs nothing while the tests pass (design R-13).
- **Local runs** are unchanged: the settings are Build's (design Part D).

## Departures From The Ticket And AGENTS.md

1. **Linux is partitioned too** (decision 2). The ticket named Windows and macOS; Linux is now the longest part of a Build run.
2. **Timeouts are twice the slowest measured job** (decision 5), in place of AGENTS.md's "about 1.5 times a measured run" (Cycle 03's R-10).
3. **Four of the ticket's candidates are settled without a run**, against its "each measured before it is kept" and the Wave's first Cycle 06 box. Defender's real-time scan is already off on the runner image, with C:\ and D:\ excluded, so a Defender change or a Dev Drive has nothing to remove; the trial prints Defender's live state as evidence (design F-11). Git's settings for the runner, such as `core.fscache`, concern the `git` program: the product starts none and uses libgit2, whose reading of `core.fscache` is unchecked (design U-6), and most of the tests' `git` processes ignore the system configuration; those that read it are few (design F-20). These three are decision 10. A shared archive cannot shorten a job, since every test job still waits for one compile (design F-13; decision 4).
4. **A temporary `trial` input** in Build exists only on the ticket branch, for the trial's dispatches, and is removed before review-ready (design Part A). Main's tree never holds it; its commits reach main's history through `ticket close`. It adds jobs and narrows nothing, so AGENTS.md's "The workflow's matrix is never narrowed in a commit" is kept.
5. **The plan's dispatches are approved in advance** (decisions 9 and 14), against AGENTS.md's "Each dispatch of Build or Regression needs the owner's approval; approval for one run does not carry over to the next". The plan's Global Constraints list them; anything else asks.
6. **vh-qvz7e's check and expectation:**
   - its check, "Build `suite=regression platforms=x86_64-pc-windows-msvc` passes them without retries", becomes the whole final run, because the smaller set skips three of the five on Windows;
   - its "have the SSH harness keep a failing case's panic" is met within decision 11: the location everywhere, the message only in the targets with output privacy;
   - its "find what fails in `quality2_f11_preserves_active_child_handoff`" may close as "cause not reproduced" (decision 13).
7. **The end-state evidence is the final runs' commit** (decision 15), not the branch's last commit: the later commits are limited, as K-11 says.

## Required Contract

K-1. **The trial** (design Part A). A Build dispatch on the ticket branch with `trial=true` runs one trial job each on Windows, macOS, Linux x86_64 and Linux aarch64. Each job:
- records its free disk, and on Windows Defender's live state and the 8.3 settings;
- builds the test targets once with today's settings and once for each candidate compile setting, and records each build's time;
- runs one fixed subset of the regression profile's tests under each variant in turn, the baseline variant first and again last;
- on Windows, runs one entry-limit test on D: without and with an 8.3 short name;
- uploads its JUnit files and `trial.json`.

A test-run candidate is kept only when it shortens its subset's wall by at least 10% and adds no failure, on a runner whose baseline repeated within 10%. A compile setting is kept on a platform when it builds at least 10% faster there. The results and each verdict, per platform, go in the execution ledger.

K-2. **Windows' temporary directory** (decision 3; design Part B). If kept, every Windows Build `suite=regression` job builds its tests first, then points `TMP` and `TEMP` at the 8.3 short spelling of a long-named directory on D:, then runs them. The step fails with a message naming the cause if D: gives no short name. If the trial showed that D: cannot make 8.3 names, the step uses the long path instead, and the review-ready comment says so. `suite=ci` keeps the runner's own temporary directory.

K-3. **Test threads** (design Part C). Each matrix entry names its thread count: the core count, or the count the trial kept on that platform.

K-4. **Compile settings** (decision 4; design Part D). Each matrix entry names the compile settings the trial kept on that platform, among debug information as line tables only and, on Windows, the `rust-lld` linker. Build's jobs of both suites use them. Local builds, the nightly and CI are unchanged.

K-5. **Partitions** (decision 2; design Part E):
- every platform's regression suite is split with nextest's `slice:k/n`, Linux x86_64 and aarch64 included;
- the counts are set at the trial checkpoint by design Part E's rule: no platform below today's count, sized for the set run, filled to 20 jobs in a run with at most 5 on macOS;
- each platform's first job still runs the doctests and the desktop release lint;
- each job's JUnit artifact is `junit-<target>-<k>of<n>`, or `junit-<target>` for an unsplit or filtered run.

K-6. **The entry-limit tests start first** on Windows (decision 7; design Part F), through a nextest priority, unless D: is kept and the trial's entry-limit test with its short name took 150 seconds or less, alone.

K-7. **vh-qvz7e** (design Part G):
- for a failed SSH case, the harness prints the panic's source location in every SSH target, and its message in the targets with output privacy, once the message has been checked for the case's probes, and its isolation directory's random name, in their raw, escaped and Debug forms; a message that holds one, or is over the length limit, is withheld, and the case's failure keeps its kind (decision 11). It also prints the case's exit code and a watchdog stop, as numbers (decision 12). A committed table test checks the selection on every platform;
- the bounds on the five tests' waits become bounds on a hang, not on speed, each with its reason in code, and `exits::launch` reports each step it passes by numeric observations; further edits of these two kinds follow decision 12;
- the five tests' Windows-only retry entry is removed;
- the five pass first time on Windows in the whole final run; a test whose original failure is never seen again is recorded as "cause not reproduced" (decision 13).

K-8. **Timeouts** (decisions 5 and 6; design Part H). Each matrix entry's `regression_timeout` is twice the longest completed job of that platform in the final set and whole runs, rounded up to 5 minutes and at most 345. A filtered run's timeout is 345.

K-9. **The coverage tools** (design Part I). `scripts/coverage/measure.py` reads every partition of Linux x86_64's JUnit artifact together, as it reads Windows' and macOS's, and no other Linux platform's, with a unit test.

K-10. **AGENTS.md** (design Part J): the timeout rule; the partitions on every platform and their artifact names; Windows' temporary directory; the compile settings; "Windows' regression run does not fit that yet (vh-nnt39)" removed.

K-11. **The end state** (decision 15), at the final runs' commit (the three runs' `headSha`, equal), each dispatched under decision 14:
- Build `suite=regression`, `platforms=all`, with the set: every job green, apart from vh-tpds8's macOS test and the known flakes passing on retry, and inside the timeouts in force when it ran;
- Build `suite=regression`, `platforms=all`, `whole=true`: the same, with vh-qvz7e's five tests passing first time on Windows;
- Build `suite=ci`, `platforms=all`: green;
- every platform's before and after times recorded.

After that commit the branch changes only the `regression_timeout` numbers, the job timeout's filtered branch and their comments (checked by one filtered run), AGENTS.md, the ledger, the ticket's own records and comments under `.manyhands/`, and merges of main that touch no code, test, configuration or workflow. Anything else gets new runs, with the owner's approval. vh-nnt39 and vh-qvz7e close with the Cycle.

## Acceptance And Exit Evidence

| Row | Evidence |
| --- | --- |
| K-1 | The trial run's link; its per-platform table of builds and variants in the ledger, with each verdict |
| K-2 | The diff; the smoke run's and the final runs' Windows logs printing the short path; the review-ready comment if the long path is used |
| K-3 | The diff; the test step's printed arguments |
| K-4 | The diff; the final runs' compile times against F-2's |
| K-5 | The diff; the final runs' job lists, with each job's tests and minutes |
| K-6 | The diff, if kept; the entry-limit tests' `timestamp`s in the final runs' Windows JUnit files (one test in the set run, six in the whole run) |
| K-7 | The diff; the table test; the filtered Windows run's result; the whole run's Windows JUnit, showing the five passing on their first attempt |
| K-8 | The diff; the table of each platform's longest job and its timeout; the filtered run after the timeouts commit |
| K-9 | The unit test (`python3 -B -m unittest discover -s scripts/tests`) |
| K-10 | The diff |
| K-11 | The three final runs' links and results; the before and after table; `git diff --stat` from their commit to the branch's last |
| Gates | The static gates; the local CI tier; the area's own tests for `tests/support/ssh_*` (`e2e` and every SSH-harness target, whole) and for `tests/support/cli.rs` and the other changed test files; `nextest list` and `show-config test-groups` with the regression profile; the scripts' unit tests; actionlint; `git merge-tree --write-tree HEAD origin/main` clean; the latest CI run green |

## Product-Owner Decisions

1. **The scope** (2026-12-18, when Wave 08 gained Cycles 04 to 06; Wave decisions 11 and 14): the ticket's list, measured before it is kept, with vh-nnt39's speed part and vh-qvz7e.
2. **The whole Build run** (2026-12-20). The Cycle shortens Build's whole regression run, so Linux x86_64's and aarch64's runs are split across jobs too, besides Windows' and macOS's speed-ups. Rejected: Windows and macOS only, with Linux's timeout raised.
3. **Windows' temporary directory** (2026-12-20). If D: is faster, `TMP` and `TEMP` move there through the 8.3 short spelling of a long-named directory, so the short-name alias that Cycle 04 fixed stays tested; if D: cannot make 8.3 names, the long path, said so. Rejected: the long path from the start; leaving it on C:.
4. **Compile time** (2026-12-20). Build-only settings are measured (debug information as line tables, `rust-lld` on Windows) and kept if they help. Rejected: a shared nextest archive, which cannot shorten a job's wall time; a dependency cache, which only a run on main can save, expires after 7 idle days and shares CI's 10 GB.
5. **Timeouts** (2026-12-20): twice the slowest job measured on the platform in this Cycle's runs, rounded up to 5 minutes, never above 345. Rejected: 1.5 times a measured run (Cycle 03's R-10), which a runner 1.8 times slower would outrun; keeping 345 on Windows and macOS.
6. **Whole runs** (2026-12-20): one timeout per platform, set from both a set run and a `whole=true` run. Rejected: 345 for whole runs, unmeasured; more jobs for whole runs.
7. **The entry-limit tests** (2026-12-20): if moving the temporary directory does not bring them down, they start first in their job. Rejected: injecting a smaller limit into product code; leaving them.
8. **The planning documents are managed documents** (standing owner preference, 2026-11-25), and the owner said to write them on 2026-12-20.
9. **Dispatches pre-authorized** (2026-12-20, "Dispatches are pre-authorized"), their reach set by decision 14.
10. **Candidates settled without a run** (2026-12-21): Defender, a Dev Drive and Git's settings for the runner, with evidence: the image's Defender script, Defender's live state printed by the trial, and the reasons in Departure 3. The Wave's first Cycle 06 box is ticked with that reason at the close. Rejected: measuring `core.fscache` in the trial.
11. **What the SSH harness prints for a failed case** (2026-12-21), in public CI logs: the panic's source file and line in every SSH target; its message only in the 7 targets with output privacy, after the case's probes are checked against it in raw and escaped forms; a message over the limit withheld, not cut. Rejected: the location only; nothing more than today.
12. **Test edits found while fixing vh-qvz7e** (2026-12-21): timing bounds on waits raised to hang bounds, and numeric observations added, each with its reason in code and listed in the review-ready comment, need no further approval. Any other test edit goes to the owner first. Rejected: every edit to the owner.
13. **vh-qvz7e closes** (2026-12-21) when all five tests pass first time in the whole final run, with "cause not reproduced" recorded for any test whose original failure is never seen again. A failure there goes to the owner with its printed location and observations. Rejected: keeping vh-qvz7e open until every cause is found.
14. **The dispatches decision 9 covers** (2026-12-21): the trial, and a second trial of an inconclusive platform; the filtered Windows run of vh-qvz7e's five tests, and one more after a fix; a short filtered smoke run on all platforms before the final runs; the three final runs; one filtered run after the timeouts commit; and one rerun per run of a job that failed only by a known flake or was cut off. A real failure, AGENTS.md's one-platform procedure and any dispatch after review ask the owner. Rejected: anything the Cycle needs; no reruns.
15. **The evidence's commit** (2026-12-21): the final runs' commit, with the later changes limited as K-11 says and the timeouts commit checked by one filtered run. Rejected: dispatching the three final runs again at the branch's last commit.
16. **Approved** (2026-12-21): the three documents at revision 4; the named test edits E-1 to E-8; execution subagent-driven, implementers on Sonnet 5.5 high, this session as controller for the dispatches, the trial's analysis and the ledger; implementation authorized; the documents promoted to main at approval. Rejected: inline execution.
17. **Diagnose vh-qvz7e's reclaimed-owner case further** (2026-12-21, in execution): after it failed alone on Windows with its first refresh never reaching its persist hook (Build 50799273445), numeric observations of each refresh's result are added under decision 12 and one more filtered run reads them. Rejected: gating it on Windows; keeping its retry.
18. **Re-run the whole trial** (2026-12-21): the first trial (Build 50799268185) measured only its first builds, because the trial script reset Cargo variables to empty strings; after the fix, the trial runs again on all four platforms, outside decision 14's list. Rejected: Windows only.
19. **Windows' short alias, then 8.3 off** (2026-12-21): 8.3 names on D: made the 100,001-entry test 20 times slower (367.6 s against 17.7 s), so the D: step turns 8.3 generation on, makes the short-named directory and turns it off again; the short name stays. Rejected: 8.3 on throughout; the long path. With generation off, the entry-limit tests take 18 to 130 s, so the start-first priority (K-6) is not kept (ruling R-E6), and `path_identity`'s own 8.3 case still runs and passes.
20. **Rerun once, then classify** (2026-12-21): the final runs' failures, none a known flake, and three macOS jobs that never got a runner, are rerun once; a test that fails again is investigated as caused or exposed by this Cycle, one that passes is a flake for a ticket. Rejected: diagnosing first; filing them as flakes at once.
21. **A targeted fix of the receive-update race** (2026-12-21): three Windows SSH cases failed twice by reading the fixture's receive updates before its audits settled, which the faster disk exposed; the fixture's barrier goes before every such read in `tests/remote_synchronization.rs` and `tests/document_promotion/quality.rs` (a test edit beyond decision 12), checked by a filtered Windows run of both targets in place of new final runs; follow-on tickets vh-qzrw7 (the same pattern elsewhere) and vh-j01tj (the flakes seen once). Rejected: retries under a ticket; a fixture-wide fix now.
22. **The unexplained failure is tracked on vh-j01tj** (2026-12-21): `quality2_f11_does_not_adopt_reclaimed_owner`'s one failure, whose cause was not found, is recorded there; vh-qvz7e closes under decision 13. Rejected: its own ticket; keeping vh-qvz7e open.
23. **The branch approved for the close** (2026-12-21), after its whole-branch review and fixes.

## Known Limits

- L-1. The trial compares variants on one runner per platform. Runners of one class vary by up to 1.8 times (design F-9), so a final run's minutes differ from the trial's projection; the 10% rule and the repeated baseline guard the comparison, not the projection. The builds are compared once each (design R-2).
- L-2. Each timeout rests on two runs per platform. A runner more than twice as slow as the slowest measured still cuts a job off.
- L-3. A filtered run's timeout is 345 whatever it selects, so a filter that hangs costs up to 345 minutes.
- L-4. The 8.3 alias is tested through one short component of the temporary directory's path, as `RUNNER~1` was, and only in `suite=regression`; `path_identity`'s own 8.3 case still skips on a volume without short names.
- L-5. The kept compile settings apply to Build only: the nightly and local runs keep full debug information. With line tables, a Build failure's backtrace keeps file and line but loses variable information.
- L-6. vh-qvz7e's evidence is one whole run under load; a flake rarer than that is not seen.
- L-7. In the SSH targets without output privacy (`cli_remote`, `remote_observation`, `ssh_fixture`, `ssh_transport`), a failed case's message stays withheld; only its location is printed (decision 11). A case that fails by returning an error, not by a panic, prints no location; only its observations show where it stopped.
- L-8. The probe check of a panic message (decision 11) finds a probe whole, in its raw, escaped and Debug forms, and any absolute path under the case's isolation directory by its random name. It does not find a part of a probe, a probe split across lines, a byte vector in pretty Debug (`{:#?}`, one number per line), a fully short spelling of the isolation directory itself, a path outside it in a spelling other than the probe's, or a probe in another encoding (base64, hexadecimal); no privacy target produces these today. A failed case's message, in the 7 privacy targets, reaches whatever log the run writes: local runs, factory workers, the nightly and public CI logs.

## Open Questions

None. The execution method was settled at approval (decision 16).

## Notes For Other Records

- **At approval:** promote the three documents to main, each with its own preview.
- **Review-ready:** a comment on vh-nnt39 and on vh-qvz7e with this Cycle's evidence.
- **At the close, in order:** the Wave 08 document gains a decision recording this Cycle's choices (decisions 2 to 7 and 10 to 13), with Cycle 06's first two boxes ticked (the first with decisions 4 and 10's reasons for the archive, Defender and the Dev Drive), saved after the owner sees it; this ticket's `ticket close`; vh-nnt39's and vh-qvz7e's closes, each after the owner sees its preview; then the last box ticked with the merge's SHA and the Wave document promoted. Cycle 06 is the Wave's last: whether the Wave closes then is the owner's.

## Review Record

| Source | Concern | Classification | Resolution | Evidence |
| --- | --- | --- | --- | --- |
| Planning, 2026-12-20 | Linux is now the longest part of a Build run | decision | Linux split too (decision 2) | design F-2, F-9 |
| Planning | Windows' temporary directory is on C: as an 8.3 alias that Cycle 04's fixes depend on | decision | D: through a short alias (decision 3) | design F-11, F-12 |
| Planning | Compiling is about half of each job | decision | Build settings measured, no archive or cache (decision 4) | design F-2, F-4, F-13 |
| Planning | Runners vary 1.8 times | decision | Twice the slowest measured (decision 5) | design F-9 |
| Planning | Whole runs are longer than the set's | decision | One timeout from both runs (decision 6) | design F-3 |
| Planning | One entry-limit test sets Windows' longest set job | decision | Start first unless D: brings it down (decision 7) | design F-7 |
| Planning | `measure.py` reads only the first Linux artifact | settled | Linux x86_64's partitions read together (K-9) | design F-17 |
| Review round 1, source and feasibility, at revision 1 | 1 Blocking, 13 Important, 16 Minor | settled; two became decisions 11 and 13 | Summarized after the table | design F-3, F-6, F-7, F-16, F-17, F-19, Parts A, B, D, E, G |
| Review round 1, contract and consistency, at revision 1 | 2 Blocking, 16 Important, 21 Minor | settled; its questions became decisions 10 to 15 | Summarized after the table | Departures 3 to 7, K-6, K-7, K-8, K-11, Notes, the plan's Tasks 0 to 11 |
| Owner, 2026-12-21 | Six questions from round 1 | decision | Decisions 10 to 15 | the owner's answers in chat |
| Review round 2, scoped re-review, at revision 2 | 1 Blocking, 3 Important, 17 Minor | settled | Summarized after the table | design Parts A, B, E, G, H, Testing, Risks, R-11, R-14, R-16, F-3, F-20; Cycle Authorities, Scope 1, Departure 3, K-5, K-6, K-7, K-11, L-8, Notes; the plan's Global Constraints and Tasks 3, 7, 8, 9 |
| Approval, 2026-12-21 | The documents, the named edits, the execution method | decision | Decision 16 | the owner's answer in chat |
| Execution, 2026-12-21 | The trial, the final runs and the diagnosis | decision | Decisions 17 to 22; ruling R-E6 replaces K-6's priority (decision 19 made its condition false) | the execution ledger |
| Final review, the whole branch `b4bf18d5..594ed058` | 0 Critical, 3 Important, 6 Minor | settled | The evidence recorded in the ledger; the stand-in runs green; the unexplained failure tracked (decision 22); AGENTS.md's wording fixed | the execution ledger, Task 11 |
| Review round 3, scoped re-review, at revision 3 | 0 Blocking, 1 Important, 14 Minor | settled; not re-reviewed | Summarized after the table | design Parts A, B, G, R-11, R-14, R-16, R-17; Cycle Departure 3, K-7, L-8; the plan's Tasks 2 and 8 |

Round 1's resolutions, source and feasibility:
- Blocking: the Cycle 04 failure of `quality2_f11_preserves_active_child_handoff` was an error returned inside `exits::launch`, not a panic (observations `2110 7 1`, `2110 9 0`, no `2110 8`; Build 50577753475). `launch` now reports each step, its 10 s audit wait becomes a hang bound, and the test closes under decision 13.
- Windows' panic locations use `\`, so the location filter accepts both separators; the message's probe check covers raw and escaped forms; a committed table test in `raw_output_regression` replaces R-10's hand check; the persist hooks' own 30 s waits rise with the main thread's.
- The thread candidates are kept on wall time alone; `rust-lld` is measured apart from line tables; Linux aarch64 joins the trial; per-platform settings are matrix fields.
- The count rule is sized for the set run and fills up to 20 jobs; the 8.3 system setting is checked; 8.3 is enabled after the builds, and its cost is measured on the entry-limit test; the directory name has no space; the D: step sits between a build step and the test step.
- The function is `read_reference`, not `reference_costs`; F-3, F-6, F-7, R-11 and `boundaries.rs` corrected (its loop is not run alone, so it becomes a hang bound too).
- Minor findings fixed in place: the subsets' sizes, the second trial for one platform, the trial's skipped steps, early panics in privacy targets, deliberate panics in passing cases, a stale watchdog comment, the test-file grep, the AGENTS.md quote, Defender's live state.

Round 1's resolutions, contract and consistency:
- Blocking: `core.fscache` settled without a run (decision 10); the evidence's commit defined (decision 15, K-11).
- The trial runs after the hang bounds land, with the retry rule stated; compile builds single-shot (R-2); the priority's trigger follows decision 7 (K-6); R-9 became decision 11; decision 9's reach became decision 14, with real failures going to the owner; further test edits became decision 12, and vh-qvz7e's close decision 13; the close order follows the Wave; Defender and Dev Drive are decision 10; actionlint and a PowerShell parse check after each workflow change, and a smoke run before the final runs; K-8's "slowest job" defined.
- Minor findings fixed in place: the task cross-references, the authorities, Departures 4 and 5, the execution method as an open question, `trial.json`'s fields, the matrix checks, Cycle 04's decision 21, the Purpose's Linux timeout, the local CI tier's features, the ledger's order, tasks in turn, the tests recorded per checkpoint, the SSH targets' run in a systemd unit.

Round 2's resolutions:
- Blocking: the count rule stalled at 10 jobs and gave Windows and macOS fewer jobs than today. It now starts at today's counts and fills to 20 (Windows 8, macOS 4, each Linux 4 on F-2's data).
- The location filter accepts a leading `tests/../src`, which six SSH targets' library mounts produce; the message check adds `{:?}` forms and the case's isolation directory's random name, which covers every spelling of its paths, and L-8 names what it still misses; the evidence's commit is the final runs' `headSha`, and the ticket's own records join K-11's list.
- Minor findings fixed in place: the test step waits for the build and D: steps; the smoke run's unreadable skip check dropped; `transport_privacy` gets no probes; locations when probes cannot be loaded; the hook only in the case child; `failure_lines`' result type; the table's rows; deliberate panics under the new scan; the observation prefix search and the exit code's encoding; R-11's arithmetic and E-7's callers; F-20 and Departure 3's Git processes; Wave decision 10's wording and box 1's reasons; U-1 to U-4 at the checkpoint; Scope 1's `rust-lld`; F-3's numbers; R-14's evidence; the priority's threshold at 150 s alone (R-16); C:'s 8.3 state recorded; every `pwsh` block parsed and the heredoc dedented; vh-tpds8's test not a rerun trigger; a cut-off attempt reported; a second inconclusive trial to the owner; a fix's filtered run green before the final runs.

Round 3's resolutions, in revision 4, which has had no independent review:
- Important: with the isolation directory's name as a probe, refusing a message failed the case as `OutputPrivacy` and lost its location. A probe in a message now withholds only the message, the location still prints, and the case keeps its failure's kind.
- Minor findings fixed in place: the isolation name's claim and which string is added; L-8's pretty Debug and its log reach; the Windows form `tests\../src\…` in the table; a huge message withheld in the child, so the capture cannot overflow; the case's exit code and the watchdog's stop printed as numbers (R-17, decision 12); the test step's condition only names the D: step when it exists; the parse check in plan Task 8; the C: stop condition; R-16's reasoning; R-11's and R-14's figures; Departure 3 and U-6; plan Task 2's list; the Review Record's evidence column.
