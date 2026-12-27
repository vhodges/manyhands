---
id: 01MAB0CPBK23H17RWVV7EA6S4T
item_id: 01MA4X8HMBPVQQSWEZYA0XSBMM
created_at: 2026-12-21T00:35:34.195577804Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Review-ready (2026-12-20). Branch `manyhands/ticket/01MA4X8HMBPVQQSWEZYA0XSBMM`, main `6888264e` merged in (no rebase), `git merge-tree --write-tree HEAD origin/main` clean. The full record is the execution ledger, docs/plans/2026-12-20-wave-08-cycle-05-coverage-and-platform-set-execution.md.

K-1 (the coverage tool): Devenv gains `cargo-llvm-cov` 0.9.0 with rustc's own LLVM 21.1.8 tools; `scripts/check-toolchain.sh` fails on another LLVM major (checked by hand with LLVM 19) and on an unreadable version, and checks nothing more where `LLVM_COV` is unset.

K-2 and K-3 (the command, the baseline, per-module filing): `scripts/coverage/measure.py run` and `report`, filing each test's profile under its group through a nextest target runner, run in their own systemd user units with the factory stopped. The baseline, product code only: lines 183,379 of 194,769 (94.2%), regions 292,915 of 322,484 (90.8%), functions 20,369 of 23,169 (87.9%), and each binary's in the ledger; 9,029 of 9,030 tests passed under coverage (the one failure is the instrumentation's: LLVM's runtime sets `__LLVM_PROFILE_RT_INIT_ONCE`, which the sandbox check flags), 27 stray profiles from cleared-environment children named. The trial found a Critical defect (the SSH targets' `tests/../src/` paths dropped), fixed and re-reviewed before the measurement.

K-4 and K-5 (the smaller set and the trade): `select`, the review by hand (the 32 crash-seam groups restored) and `check` (one restoration per lost platform-file region, after the line-based repair over-restored on the first real check: ruling R-E9). The aim list, chosen by the owner and accepted as decision 10: 429 groups excluded on Windows and macOS (2,634 and 2,693 tests), 94.69% of the whole suite's covered regions kept (floor 90% met, aim 95% just short), all 58,045 covered regions of the platform files kept, a failing test kept for every Cycle 04 cause that can still run on its platform (4 causes gated off their platforms cannot be represented, R-E5).

K-6 (Build): the regression profile's per-platform default filter; Build's `whole` input; a filtered run adds `--ignore-default-filter` and selects from every test (Build 50681504717 ran 1/1, the excluded test).

K-7 and K-8 (the time watch, the nightly's timeout): `scripts/test-times.py` and `.config/test-times.json` (budget 1.25, slowest speed 1.8, a 241-test speed sample); the nightly's "Test times" step and its 240-minute timeout. Regression 50648558233 with the budget lowered to 0.5 raised the four budget warnings; it ran 3 h 1 min on a runner the watch measured at 1.81 (the old 165 minutes would have cut it off); at the real budget it raises nothing (normalized whole 22,320 s against 28,614).

K-9 (AGENTS.md): the coverage measurement (the reference must be a `whole=true` run), the smaller set's rule, the time watch and baseline, the scripts' tests in the area table, the CI paragraphs.

K-10 (the end state): Build 50681487190, `suite=regression`, `platforms=all`: every job green. Windows 5,907 tests, 35,444 test-seconds against 81,820 (−57%), jobs 35 to 63 minutes against 65 to 91; macOS 6,264 tests, 12,569 test-seconds against 26,282 (−52%), jobs 41 to 49 against 65 to 67; Linux runs everything (x86_64 141.5 minutes, aarch64 136.6).

Gates at `193e9f55` and after the fix wave: the static gates, `cargo test --locked --test e2e` (5 passed), `nextest list` and `show-config test-groups` with the regression profile, the scripts' 266 unit tests, the toolchain check; CI green on the last change CI does not ignore (run 50684762110 at `36a884f1`). No file under `src/` or `tests/` changed.

Reviews: every task reviewed (Tasks 3, 7 and 10 after fix rounds); a design-checkpoint review of the trial; the final whole-branch review (Opus 5.5) found 1 Important and 11 Minor, fixed in one wave and re-reviewed clean. U-4 to U-6 settled (profile sizes and export times measured; cargo-llvm-cov 0.9.0 drives nextest 0.9.143 with the runner; function names are v0-mangled).

For the owner and Cycle 06: on Windows and macOS the set now skips tests that carry ticketed flake retries — vh-qvz7e's `retirement_specfix_r2_lineage_corruption_stays_fail_closed`, `golden_path::the_golden_path` and `quality2_f11_fences_older_refresh`; vh-tpds8's `discovery_pending_offers_resume_in_a_banner`; five of vh-ewntb's six desktop tests; vh-tcnyx's checkpoint test. Their retries do nothing there now; seeing or closing those tickets on those platforms needs `whole=true` or a filter. `e2e` still runs on both through Build's `suite=ci`. Status `review`.