---
id: 01MA4TCTYG8YM41SYHZGMK7XMX
item_id: 01M6RAA5FF2FN3M52QS8TW409W
created_at: 2026-12-18T14:55:20.800996909Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Review-ready, 2026-12-18 (status review). Branch at `242b7880` and later (main `aa4df40e` merged in, not rebased; `git merge-tree --write-tree HEAD origin/main` clean). Ledger: docs/plans/2026-12-17-wave-08-cycle-03-faster-regression-execution.md.

K-1, the harness speaks nextest: tests/support/ssh_harness.rs lists only `<case>: test` lines, accepts `--format terse` and `--ignored`, and fails an `--exact` miss only under NEXTEST. E-1 (runner_options_regression) was red before and green after, and also guards against a runner that E-1 starts running cases. `cargo nextest list` lists every SSH case.

K-2: cargo-nextest 0.9.143 in devenv.nix, from the binary cache; devenv.lock unchanged.

K-3: .config/nextest.toml's regression profile. 26 cases run alone and first on Linux; the ssh-interruption group holds 40; retries for the 7 named flakes, with vh-ewntb and vh-tcnyx. Filters and groups were checked with `nextest list -E` and `show-config test-groups`.

K-4: the regression command is `cargo nextest run --profile regression --all-features --locked --no-fail-fast`, then `cargo test --doc --all-features --locked`. It's in AGENTS.md, regression.yml and Build's regression suite (install pinned, JUnit uploaded). Timeouts: Linux x86_64 165 min from its measured 108 min, the others 345.

K-5: scripts/slowest-tests.py; its output on the whole local run is in the ledger.

K-6, times. Factory stopped; build measured separately. Gate 1, the eleven SSH targets in 25 minutes or less: met, at 10 min 10 s (32 threads) and 11 min 43 s (16) at the measured SHA, and 10 min 7 s at the final SHA after the review fixes; 101 min serial before. The whole local suite: 19 min 45 s of nextest plus 2.8 s of doctests, 22 min 50 s with the build, from 4 h 21 min. GitHub, Linux x86_64: Regression 108.7 min and Build 108.3 min, from 274.8. Gate 2, Windows inside its timeout: not met. Windows' own tests are slow (lib 13.3 s each against 2 s on Linux), and 237 of its first 1,749 failed. Decision 15 moved that gate to vh-nnt39. aarch64 and macOS were cancelled part-way (89% after 111 min, 49% after 91 min).

K-7, no test lost: 11 SSH targets, 1,535 cases, names identical to the pre-change lists; 32 libtest binaries, 7,477 tests, names identical to their own lists; 9,012 in all.

Gates: static gates pass (fmt, clippy --all-targets --all-features, check, toolchain, no-GPUI); `cargo test --locked --test e2e` 5 passed; E-1 passes; the desktop release lint passes; actionlint clean. CI on this push still to be read (Cycle 02 decision 8).

Owner decisions in execution: 13 (flake tickets), 14 (vh-648rh folded in, named edit E-2, fixed: Windows compiled every test target), 15 (Windows gate to vh-nnt39), 16 (follow-ons vh-ve2se, vh-s3hqv, vh-nnt39; vh-d5tnf closed as a duplicate of vh-pb7rv).

Review: round 1 on the whole branch found 0 Blocking, 1 Important and 6 Minor, all fixed but one deferred to vh-g2tw6. Round 2, scoped, found 0, 0 and 3, all fixed. Not independently reviewed: round 2's fixes and the timeouts commit (b69fee8a, three lines and text).

Old-suite failures in the GitHub runs are follow-on work (departure 1): vh-pb7rv (factory sandbox tests on Linux runners) and vh-8wpw1 (macOS). Not part of this Cycle, and not blocking it.

After the close: vh-648rh closes (fixed here); the first nightly Regression run under nextest on main, with its time; Cycle 03's boxes in the Wave 08 document.