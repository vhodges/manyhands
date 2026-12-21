---
id: 01MA27VRFP86953GFRGEPT7ENT
title: 'Wave 08: Fast feedback'
manyhands_managed: true
manyhands_kind: document
---
# Wave 08: Fast feedback

## Theme

The test suite has outgrown the loop it is meant to serve. The full suite took 4 h 21 min on the owner's machine (2026-12-14). The fast tier that AGENTS.md asks for at every review-ready takes over two hours, and the SSH tier adds more than one and a half. On GitHub the last Build run took 3.5 to 5.3 hours per platform (2026-11-23), the last green run was 2026-10-20, and nothing has run since. Agents working a ticket spend most of their wall clock waiting for tests, and a factory worker cannot hold a run that long.

This Wave sets up a fast feedback loop. A new CI tier of end-to-end journeys drives the CLI binary through the flows people use, and runs with the static gates on every push in under ten minutes, the journeys themselves ideally in under two. Every existing test stays, as a regression suite that runs nightly and before a release, and is made faster. AGENTS.md, CONTRIBUTING and the skills move to the new regime. From 2026-12-18 (decision 11) the Wave also brings the regression suite green on Windows, macOS and GitHub's Linux runners, and makes it fit their jobs.

Planned with the owner in chat on 2026-12-17, from four tickets in this area: vh-necew (speed up the test suite), vh-x0fx2 (shorten the native CI loop), vh-fdp7z (hygiene and test-support leftovers) and vh-fcpb6 (a real context retirement in tests without SSH). There is no PRD or RFC: the owner's decisions below are the design authority, and each Cycle's own documents carry the detail.

Each ticket is one Cycle with its own branch and worktree, and carries `wave: "08"` and its `cycle` number as front-matter fields. Tick a ticket's last box when `ticket close` has merged it.

## Owner decisions

Made in chat on 2026-12-17: decisions 1 to 8 while the Wave was planned, 9 and 10 while Cycle 01 was planned. Decisions 11 to 13 were made on 2026-12-18, after Cycle 03, decision 14 on 2026-12-20, when Cycle 04 closed, decision 15 the same day, when Cycle 05 closed, and decision 16 on 2026-12-21, when Cycle 06 closed.

1. **The CI tier** is the static gates (`cargo fmt --check`, `cargo clippy --all-targets --all-features -D warnings`, `cargo check --all-features`) and a new end-to-end target. Unit and integration tests run for the code a change touches at review-ready, and all together in the regression suite. It replaces AGENTS.md's fast tier, its SSH-tier path table and its 2026-11-02 stopgap.
2. **The end-to-end journeys** drive the `manyhands-cli` binary with `--json` and cover: initialize a repository, add a key, approve the remote's host key, create a ticket, update a ticket, add a comment, create a document, update a document, close a ticket, promote a document, `repo inspect` and `ticket list`. Their edge cases: enabling an existing repository and a changed host key refused; a close and a promote made with no remote, published once the remote is approved; a collaborator's clone that sees the other's ticket and comments and retires a ticket the other closed; and refusals (a stale save, a protected key in a non-interactive run, `ticket list --ready` and `--blocked` with a dependency).
3. **The remote** for the journeys is the existing in-process SSH server (`SshRemoteFixture`, on `russh`), not a container (testcontainers was considered). The server is not what makes the SSH tests slow: their number, their strictly serial runner and a child process per case are. It runs on all four CI platforms, where Docker does not.
4. **Every existing test is kept** as the regression suite, and none is deleted in this Wave. The suite is made faster (Cycle 03).
5. **GitHub CI** runs the CI tier on every push and pull request on Linux x86_64. All four platforms run it on dispatch and before a release.
6. **Regression runs nightly** on main on Linux x86_64, as a scheduled GitHub run, and on all four platforms before a release. A red night becomes a follow-on ticket, not a blocker of other work.
7. **At review-ready** an implementer runs the static gates, the end-to-end target, and the tests of the code the change touches. Between steps the rule stays: only the tests a step wrote or changed, by exact name.
8. **Tickets.** vh-x0fx2 (`01M4R1K5VRSRXFM58VQCTQ9F3W`, given its short code on 2026-12-17) becomes Cycle 02 and vh-necew becomes Cycle 03, narrowed (moving SSH cases down a layer and removing real sleeps are dropped). vh-fcpb6 is closed as superseded by Cycle 01's collaborator journey, and its desktop-only rows are dropped. vh-fdp7z stays open outside the Wave; Cycle 02 replaces the stale AGENTS.md timing line it lists.
9. **Initializing and sharing** (made while Cycle 01 was planned). The golden path starts from a clone of an existing remote (`repo enable`). A new repository (`repo create`) gets its own journey that follows the documented way to share it: the person pushes the first main branch with Git, which the test does, and Manyhands publishes the rest. Manyhands cannot yet publish a first main branch to an empty remote; that gap is filed as vh-km5zg, outside the Wave.
10. **Build-time tuning** (made while Cycle 01 was planned): Cargo profile changes belong to Cycle 02, against CI's measured timings. Cycle 01 only measures.
11. **Cycles 04 to 06** (2026-12-18). The Wave takes on the other platforms' regression runs, in the owner's order: their failures (Cycle 04), coverage tooling and a smaller test set for GitHub's slow hosted Windows and macOS runners (Cycle 05), then those platforms' speed (Cycle 06). The local regression suite (22 min 50 s with its build) and the 11 SSH-harness targets (10 min 7 s) are where the owner wants them, and are watched so that they do not creep back up (decision 13).
12. **A filter and partitions first** (2026-12-18). Before Cycle 04's plan, Build gains a nextest filter input and splits Windows' and macOS's regression runs across several jobs, so that one run lists every failure (only 1,749 of Windows' 8,525 tests had run) and a fix is checked in about the compile time (20 minutes on Windows, 30 on macOS). The repository is public, so the extra hosted jobs cost nothing.
13. **The time watch warns** (2026-12-18). The nightly Regression run writes each test binary's total and the 40 slowest tests to its summary page, and raises a warning, not a failure, when the SSH-harness targets or the whole run go over a budget kept in the repository, about 1.25 times the measured times. GitHub's runners vary more than first assumed (one Linux x86_64 run was 1.83 times slower than another on the same image, 2026-12-18), so Cycle 05 sets the budget from several runs or from a measure less sensitive to the runner's speed (vh-srrac).
14. **Cycle 04 closes with known flakes** (2026-12-20, Cycle 04's decisions 23 to 28). The timing failures its final runs left, none caused by the Cycle, become three tickets, and each test is retried in the regression profile with its ticket: vh-qvz7e (five Windows tests that outrun their deadlines under load; Cycle 06 takes it), vh-tpds8 (a desktop race that drops a save's discovery-pending answer) and vh-3sb0p (a factory login row on Linux aarch64). One of vh-tpds8's tests still fails on macOS after its retries: Cycle 04 closes with it as a stated departure from its end state.
15. **Windows and macOS run a smaller regression set** (2026-12-20, Cycle 05's decisions 2 to 6 and 10). A coverage measurement filed by test module chose 429 groups (2,634 Windows and 2,693 macOS tests) that Windows and macOS skip by default, as the regression profile's per-platform default filter, keeping 94.69% of the whole suite's covered regions (measured on Linux), every covered region of the files with platform gates, and a failing test for every Cycle 04 cause that can still run there; their test time fell by 57% and 52% (Windows' jobs 35 to 63 minutes, macOS's 41 to 49). Build's `whole=true` runs every test there; Linux always does. The nightly's time watch divides by the runner's speed and warns over 1.25 times its baseline, and the nightly's timeout is 240 minutes, after a nightly was cut off at 165 on a runner 1.8 times slower. Some ticketed flake tests (vh-qvz7e's three, vh-tpds8's, vh-ewntb's, vh-tcnyx's) are among the skipped tests on Windows and macOS.
16. **Build's regression runs fit their jobs** (2026-12-21, Cycle 06's decisions 2 to 7, 10 to 13, 19 and 21). Measured on GitHub's runners: Windows' tests make their directories on D:, through an 8.3 short alias with 8.3 name generation turned off again, and run 56% shorter; every Build job builds with debug information as line tables, 16 to 31% faster. More test threads, `rust-lld`, a shared test archive, a dependency cache, a Dev Drive, Defender and Git settings were measured and not kept, or settled without a run (Defender is already off on the image). Every platform's regression suite is split with nextest's `slice:` partitions (Windows 6 jobs, macOS 4, each Linux 5), and each platform's timeout is twice its slowest measured job (Windows 115 minutes, macOS 120, Linux x86_64 95, aarch64 75). A Build regression run's longest job fell from 141.5 to 47 minutes. vh-qvz7e's five tests have hang bounds instead of speed bounds; the SSH harness prints a failed case's panic location, and in the targets with output privacy its message after a probe check. A receive-update race in the SSH tests that the faster disk exposed is fixed in two targets and filed for the rest (vh-qzrw7); the flakes seen once are vh-j01tj.

## Baseline

Measured before the Wave, from the execution ledgers and `gh run view`:

| What | Size | Time |
| --- | --- | --- |
| Full suite, owner's machine (2026-12-14) | about 7,500 libtest tests and 1,535 SSH cases | 4 h 21 min |
| `--lib` | about 2,500 tests | 68 to 95 min |
| `--bin manyhands` (desktop) | about 2,100 tests | about 35 min |
| The 11 SSH-harness targets | 1,535 cases, one at a time | about 1 h 41 min (`mutation_remote`, 811 cases, 52 min) |
| GitHub Build, Linux x86_64 (2026-11-23) | the same list, debug build after a release build | 226 min (build 11, tests 212) |
| GitHub Build, Windows x86_64 (2026-11-23) | | 320 min (debug compile alone about 15) |

## Implementation Cycles

Filed and rewritten on 2026-12-17. Cycle 02 depends on Cycle 01, and Cycle 03 on Cycle 02. Cycles 04 to 06 were filed on 2026-12-18 (decision 11); each depends on the one before.

### Cycle 01, vh-4nrmr: Golden-path end-to-end suite

- [x] An `e2e` target whose journeys drive the CLI binary against the in-process SSH server, in parallel, with no sleeps
- [x] The golden path through the twelve flows, from a clone of an existing remote, the remote checked with Git
- [x] A new repository, shared the documented way (decision 9)
- [x] The edge cases of decision 2
- [x] Build and run time measured; the run under two minutes on the owner's machine, or the gap reported (about 9 s; 22 s from a library change to the result)
- [x] vh-fcpb6 closed as superseded
- [x] Reviewed and closed (merged 2026-12-17 at `397e8372`)

### Cycle 02, vh-x0fx2: CI and the new test regime

- [x] A CI workflow on push and pull request (Linux x86_64): the static gates and `e2e`, under ten minutes (main's first warm run, 50324155331 on `95cdf242`: lint 3.3 min and `e2e` 1.4 min, in parallel; the cold first run, 50277651003: 5.7 and 2.2)
- [x] A nightly regression workflow on main (Linux x86_64); the Build workflow on dispatch and before a release (four platforms) (the first nightly, 50478434908 on 2026-12-19 under nextest: 122 min, the tests 112 min after a 7.8-minute build; red with three known failures, vh-pb7rv's two and vh-ve2se's, folded into Cycle 04)
- [x] One pinned Rust toolchain for CI and release; job timeouts; Cargo profile changes if CI's timings call for them (decision 10)
- [x] AGENTS.md, CONTRIBUTING, the published and installed skills and the factory role checks on the new regime
- [x] Reviewed and closed (merged 2026-12-18 at `ed153223`)

### Cycle 03, vh-necew: A faster regression suite

- [x] `cargo-nextest` in Devenv and in the regression workflows, with this project's profiles
- [x] The SSH harness speaks nextest's list and exact protocol, so its cases run in parallel (the 11 SSH targets in 10 min 7 s on the owner's machine, from 101 min; the whole local suite 22 min 50 s with its build, from 4 h 21 min; Windows' gate moved to vh-nnt39, its Cycle decision 15)
- [x] A documented slowest-tests report; before and after numbers recorded (GitHub Linux x86_64 about 108 min, from 274.8)
- [x] Reviewed and closed (merged 2026-12-18 at `95cdf242`)

### Cycle 04, vh-bj81s: The regression suite passes on every platform

- [x] Build's filter input and the Windows and macOS partitions (decision 12) (`f3944d5a`, `012670a4`)
- [x] Every failure on Windows, macOS and GitHub's Linux runners fixed at its cause, or gated to the platforms where it can run, with its reason and the owner's OK (607 on Windows, 75 on macOS and 3 on GitHub's Linux runners; four tests gated, approved 2026-12-20; the timing failures left are retried with their tickets, decision 14)
- [x] Clippy and the desktop release lint clean on Windows and macOS (Build `suite=ci` 50615079372)
- [x] Build green with `suite=ci` and with `suite=regression` on all four platforms, apart from one macOS desktop test (vh-tpds8, decision 14): `suite=ci` 50615079372 green on all four; `suite=regression` 50615081947 green on both Linux runners (x86_64 109 min, aarch64 143 min) and on every Windows partition (65 to 91 min each, six partitions) and macOS partition (65 to 67 min, three) but one each, the Windows case since retried under vh-qvz7e
- [x] Reviewed and closed, with the tickets it folds in (vh-8wpw1, vh-8ntfh, vh-g2tw6, vh-fq505, vh-ve2se, vh-pb7rv, vh-2cp89) (merged 2026-12-20 at `f82cbe57`)

### Cycle 05, vh-srrac: Coverage, a smaller platform test set and a time watch

- [x] A coverage tool in Devenv, a documented command, and a baseline recorded: `cargo-llvm-cov` 0.9.0 with rustc's own LLVM 21 tools and a toolchain check; `scripts/coverage/measure.py` (AGENTS.md); the baseline on Linux, product code only, lines 94.2%, regions 90.8%, functions 87.9%, and each binary's (Cycle 05's execution ledger)
- [x] A smaller Windows and macOS test set chosen from that measurement, with its coverage, its time and what it leaves out recorded, and the owner's acceptance: 429 groups named with their seconds in `.config/nextest.toml`; 94.69% of covered regions kept; Build 50681487190 Windows 35,444 test-seconds against 81,820, macOS 12,569 against 26,282; accepted (decision 15)
- [x] The nightly's summary page and budget warning (decision 13): `scripts/test-times.py` and `.config/test-times.json`; Regression 50648558233 with the budget lowered raised its four warnings, on a runner the watch measured at 1.81; the nightly's timeout 240 minutes
- [x] Reviewed and closed: merged 2026-12-20 at `085a07da`

### Cycle 06, vh-smwk9: Faster regression runs on Windows and macOS

- [x] Measured speed-ups kept (Microsoft Defender or a Dev Drive, test threads, a shared test archive, the number of partitions): Windows' temporary directory on D: (tests 56% shorter) and line tables on every platform (builds 16 to 31% faster), from the trial Builds 50811625423 and 50833087910; test threads and `rust-lld` measured and not kept; the archive (Cycle 06's decision 4), Defender and a Dev Drive (Defender already off on the image; decision 10) settled without a run; `slice:` partitions, Windows 6, macOS 4, each Linux 5
- [x] Every platform's regression run inside its timeout, set from a measured run: Builds 50851764064 (the set) and 50851769652 (whole), longest jobs Windows 56.5 minutes, macOS 59.5, Linux x86_64 47.4, aarch64 37.3; timeouts 115, 120, 95 and 75 (twice the slowest, Cycle 06's decision 5)
- [x] Reviewed and closed, with vh-nnt39 and vh-qvz7e (decision 14): merged 2026-12-21 at `74325cb5`; vh-nnt39 and vh-qvz7e closed the same day

## Related tickets

- **vh-fdp7z** (hygiene and test-support leftovers): stays open outside the Wave. Cycle 02 replaces its stale AGENTS.md timing line.
- **vh-fcpb6** (`01M73V523V9Y51FVSC7CRZH839`, a real context retirement in tests without SSH): superseded by Cycle 01's collaborator journey (decision 8).
- **vh-h461k** (factory mode's long-command rule): the regime of decision 7 shortens what a factory worker runs at review-ready, but a regression run can still outlast a harness's foreground limit, so its skill text still applies.
- **vh-km5zg** (publish a new repository's first main branch to an empty remote): found while Cycle 01 was planned, filed outside the Wave (decision 9). When it lands, Cycle 01's new-repository journey drops its Git push.
- **Folded into Cycle 04** (decision 11): vh-nnt39's failures (its speed part is Cycle 06's, which closes it), vh-8wpw1 (macOS), vh-8ntfh (Windows `e2e`), vh-g2tw6 and vh-fq505 (clippy on Windows and macOS), vh-ve2se and vh-pb7rv (GitHub's Linux runners) and vh-2cp89 (Build's toolchain condition). All but vh-nnt39 closed with it on 2026-12-20.
- **vh-ewntb, vh-tcnyx** (the load flakes the regression profile retries) and **vh-s3hqv** (a random sentinel clash): Cycle 03's follow-ons, outside the Wave.
- **vh-w0nd1** (the factory under `core.autocrlf=true`; eight of its 24 tests pass since Cycle 04) and **vh-fzd2g** (Windows answers showing verbatim or mixed-separator paths): Cycle 04's follow-ons, outside the Wave.
- **vh-qvz7e** (five Windows tests that outrun their deadlines under load), **vh-tpds8** (the desktop save race, priority 10) and **vh-3sb0p** (the factory's imported-login row on Linux aarch64): Cycle 04's flakes, each retried with its ticket (decision 14); vh-qvz7e is Cycle 06's and closes with it, the other two are outside the Wave.
- **vh-qzrw7** (the SSH tests read the fixture's receive updates without settling its audits) and **vh-j01tj** (flakes seen once in Cycle 06's final runs, with one unexplained Windows failure of a vh-qvz7e test): Cycle 06's follow-ons, outside the Wave.
