---
slug: vh-hc0bp
queue: implementation
priority: 10
worker: Dijkstra <noreply@manyhands.invalid>
worker_since: 2027-01-02T18:42:40Z
id: 01MBBDBRRKFS9EQ2Z6012T0V97
title: 'Windows: four tests fail in its first regression run since 2026-12-21'
type: defect
status: changes_requested
manyhands_managed: true
manyhands_kind: ticket
---
Build `suite=regression`, `platforms=all`, run 53303904121 of 2027-01-02, on vh-hwf8k's branch at 7e86b45c4 (main 2231f94f1 plus vh-hwf8k's three test-code compile fixes), was Windows' first test run since Wave 08 Cycle 06's of 2026-12-21: until vh-hwf8k the test targets did not build there. Four tests failed on Windows that are not known flakes. The same run's `desktop::services::preempt::tests::preemption_table` failure is vh-j01tj's.

Filed with the owner's go-ahead on 2027-01-02. 0.4.0 was released without waiting for it, since Build results are information, and the owner queued it at 10 the same day.

## The failures

1. `manyhands` `factory::abandon_tests::what_stops_an_abandon_before_the_registry` (job 6/6): "called `Result::unwrap()` on an `Err` value: Unsupported" at `src/factory/abandon_tests.rs:152`, `FactoryLock::acquire(&lock).unwrap()`. From 9cd0fb258 (vh-2twr9, 2026-12-28). The factory's lock is not supported on Windows. Find whether `factory abandon-close` itself works on Windows (the factory skill says that only `factory setup`, `check`, `login` and `run` answer `platform_unsupported` elsewhere), and fix the product or the test.
2. `manyhands::cli` `index::index_refresh_records_whether_the_registered_root_can_be_opened` (job 5/6): after the registered root is renamed away, `index refresh` answers `invalid_path` as expected, but `repo list` then still reads `accessibility` `accessible`, not `inaccessible` (`tests/cli/index.rs:342`). From b152a3552 (vh-ftvn7, 2026-12-25). It looks as if the refresh does not record the inaccessibility on Windows.
3. `manyhands::mutation_remote` `c4_conflict_abandon_frees_the_repository_and_the_divergence_remains` (job 2/6): a golden comparison fails at `tests/support/mutation_golden.rs:377`; the target withholds the panic's text (2,107 bytes). From f56025b93 (vh-kx76k, 2026-12-28).
4. `manyhands::mutation_remote` `retirement_f2_initial_absence_and_preclaim_cancel_are_owned` (job 5/6): the isolated child failed, and the log gives no panic location. It may be a flake; run it alone on Windows first.

## Expected

Find each cause and fix it: in the product where Windows behaves otherwise than the contract says, else in the test. A test limited to other platforms needs the owner's OK (`AGENTS.md`). A factory worker can neither run Windows nor dispatch a workflow: work from the code and the Linux tests, and name in the review-ready comment each test the filtered Windows run below must select. The owner dispatches it before `merge_approved`. To check a fix on Windows, a filtered Build run, with the owner's approval: `gh workflow run build.yml --ref <branch> --field suite=regression --field platforms=x86_64-pc-windows-msvc --field filter='test(=<name>)'` (a filter selects from every test, so it also reaches tests outside Windows' smaller set).

## Tests

Per `AGENTS.md`'s test regime: the local CI tier, and the area's own tests of each changed path, with the two `mutation_remote` cases by exact name; then the filtered Windows run above for the four tests.