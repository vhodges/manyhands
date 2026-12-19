# Wave 08 Cycle 04 Execution Ledger: The Regression Suite Passes On Every Platform

Ticket: vh-bj81s (`01MA4X8FVDZ4VH3KHZMAE4Q3Q6`), branch `manyhands/ticket/01MA4X8FVDZ4VH3KHZMAE4Q3Q6`. Cycle document: [Cycle 04](../Cycles/wave-08-cycle-04-platform-failures.md). Design: [Cycle 04 design](2026-12-19-wave-08-cycle-04-platform-failures-design.md). Plan: [Cycle 04 implementation plan](2026-12-19-wave-08-cycle-04-platform-failures-implementation.md).

Approved 2026-12-19 (Cycle decision 18): revision 4, execution subagent-driven (implementers on Sonnet 5.5 high; the session as controller for the dispatches, this ledger and runs A and B); implementation authorized. Documents promoted to main at `e3e1745a`.

## Baseline (Task 0)

- Base: main `e3e1745a` merged into the branch by Manyhands at `010fd64b` (a merge, never a rebase). Since the planning base `6921dafe`, main changed only `docs/` and `.manyhands/`; the branch's own code changes are the Build change (`f3944d5a`, `012670a4`) and its AGENTS.md lines. So the citations the three review rounds checked against `6921dafe` stand; no correction C-n.
- Inventory: Build run 50331970003 (all platforms, `f3944d5a`): macOS 75 failures, Linux aarch64 3, Linux x86_64 cut off at 8,016 of 9,010 (1.83 times slower runner); Build run 50365398322 (Windows, `012670a4`): 602 failures and 5 timeouts in 8,525. Logs kept outside the tree.
- Local runs on Linux at `6921dafe`, the factory stopped (decision 10): run A (`core.autocrlf=true`) 31 failures (24 factory, vh-w0nd1; 6 line endings; vh-ve2se's confirm test); run B (`TMPDIR` through a symlink) 27 failures (26 path class; vh-ve2se's).
- `devenv shell -- cargo check --all-features --locked` at `010fd64b`: clean, 1 min 2 s (2026-12-19 12:47Z).

## The to-do list

The design's Part F tables and Part B2's outcomes O-1 to O-6 are the list; each row's state is recorded under its task below.

## Tasks

### Task 0

Done 2026-12-19: main merged (`010fd64b`), citations stand (no code change since `6921dafe`), this ledger started, `cargo check` clean.

### Task 1: the module and its first sites

Done 2026-12-19, commits `5249fbd0` and `c862ce89` (implementer on Sonnet; task review on Opus: one Important finding, the link walk copied from `branch_checked_out_in_another_worktree`; fixed in one round, re-review clean).

- `src/repository/path_identity.rs` (`pub(crate)`): `canonical`, `is_at`, `same`, `registered_at`, and `plain_spelling`, which now owns the link and reparse-point walk that `registered_at` and `src/repository.rs`'s `branch_checked_out_in_another_worktree` both use. The walk goes over `components()`, so a trailing `.` or separator no longer hides a link (a gap both copies had). `registered_at` checks `is_at` first and walks only a match.
- Sites: `local_sync/observe.rs` (worktree and commondir checks; the registration search through `registered_at`, an error counting as "not this one"), `local_sync/recover.rs` (the pairs through `same`, the two `workdir()` checks through `is_at`, the registration through `registered_at`), `cleanup.rs:262-263` (`same`), `context_retirement/instance.rs:323-329` (`same` for both pairs until Task 2), `promotion/observe.rs:171` (`same`), `remote/sync.rs:685` (`is_at(registered.path(), &context.worktree)`). Each keeps its answer.
- Tests: `repository::path_identity` table, 5 tests on Linux (RED: compile failure, then the `alias/.` rows with the walk reverted; GREEN); the Windows rows (verbatim, plain, `C:/`, `Worktree::path()` under a verbatim root, 8.3 with a skip message, case) and the macOS row (`/var`, with a skip message) are unrun until the filtered run after Task 4. Decision 17's module runs, all green: `--lib repository::local_sync` 167, `repository::cleanup` 33, `repository::promotion` 247, `repository::remote::sync` 219, `repository::context_retirement::instance` 8; and by exact name `context_release::tests::a_branch_checked_out_in_another_worktree_is_refused_and_the_row_is_discarded`, `repository::factory_writes_tests::adopting_a_branch_at_a_commit`, `repository::remote::poll::tests::poll_materialization_local_obstruction_matrix_is_byte_exact_unchanged`, and `repository::remote::poll::tests::poll_materialization` 15. Clippy `-D warnings` and fmt clean.
- Deferred to the final review: no site test pins R-2 at F-4's sites; `observe.rs` canonicalizes the root's common directory twice; `branch_checked_out_in_another_worktree`'s link refusal has no test of its own; `..` in a recorded path is walked through links, as before. For Task 2: `instance.rs:323-325`'s comment names Task 2 and `let admin = admin(…)` shadows the function.
- To watch: `remote/sync.rs:685` now refuses a non-canonical root (R-13); roots enter canonical (F-2), and run B and the filtered runs will show any fixture that does not.

### Task 2: retirement's paths and the scan

Done 2026-12-19, commits `0f741cf4` (2a), `b1fcf909`, `fa0b6cd3` and `f78e0a0b` (implementer on Sonnet; the design checkpoint reviewed by a fresh reviewer on Opus, its changes applied; task review on Opus: one Important finding, the scan's `#[cfg(test)]` blanker running past guarded fields and variants and hiding about 2,600 product lines, fixed with three spec gaps in one round; re-review clean).

- Retirement (design Part B2, R-1): `common_path(git, root, tail)` in `execution.rs` refuses a linked-worktree handle, checks `is_at(git.commondir(), &root.join(".git"))` and returns `under(&root.join(".git"), tail)`; every path under the common directory that the absence checks strip or walk is built through it (`require_registration_identity`, whose walk now passes `.git` and whose canonicalize-once line is gone; `initial_inventory`; `admin()`, now a `Result` taking the root; `require_checkout_inventory`, its `selected` and `worktrees` listing built together; `identity()`; `verify_frozen`, `compare_frozen`; `branch_only`; `compare_local_proof`, `HEAD.lock` included; `preserve::metadata`). The worktree path, the item file and the recorded links keep their form. `run.rs:952` became `is_at`.
- Tests: the O-3 guard `repository::context_retirement::instance::tests::retirement_b2_o3_git_swapped_for_a_link_after_the_plain_check_is_refused` (8 rows, branch-only rows added at the checkpoint; a one-off uncommitted mutant without the `is_at` made the branch-only rows fail and not the worktree rows); a `.git`-swap table (a link at `.git`, a link at `.git/worktrees`, a gitfile naming a separate Git directory inside the root) through `branch_only`, `initial_inventory` and `preserve::metadata`: the first two were refused before the change, the separate directory was accepted by all three before and is refused now (stricter, as O-4 intends); both tests pin `Err` with `RecoveryRequired`. E-28 (the seven `admin()` test callers); E-26 (`mklink_native` for the two `retirement_quality_q1_redirected_commondir_*` tests). Decision 17's run: `--lib repository::context_retirement` 164 passed. `under` rows; `--lib repository::path_identity` 11.
- The scan (design Part C): `scan(root)` with a tree test, a planted-line test and a guarded-member test. It listed 11 product sites: converted `factory/setup.rs:1058` (`same`; two failed canonicalizations no longer compare equal, R-2: fail-closed, reachable only by a race), `cleanup.rs:718` and `:892`, `discovery.rs:1153` (and its registered-path pair), `mutation/bind/mod.rs:118`, `read/items.rs:2554`, `read/resolve.rs:153, 162`, `remote/poll.rs:157-211` (stored-derived and held-canonical sides through `is_at`), `repository.rs:13002` and `validate_context_worktree_identity`; allowlisted as same-source only `factory/history.rs:269` (both sides read from one libgit2 repository). `remote/sync.rs`'s two `workdir()` uses hoisted into a `let`, removing a false match.
- Module runs for the converted sites: `repository::read` 97, `repository::remote::poll` 90, `repository::remote::resolve` 6, `repository::remote::sync` 219, and the cleanup, discovery, factory::setup, repository::tests and mutation::bind filters. Clippy and fmt clean.
- Unrun until a filtered Windows run: the `under` prefix row and `mklink_native`. To watch there: `execution_tests.rs`'s other two `mklink /J` calls (they passed on Windows before).
- Deferred to the final review: the scan's member rule leaks test-code fragments for guarded fields with generic commas or `let … else`; its marker regex would treat `cfg(all(unix, not(test)))` as test code (none in the tree); no check that the allowlist entry still matches; two coverage rows (`fs::canonicalize(…)?`, a pattern-3 negative).

### Task 3: test-side paths

Done 2026-12-19, commit `de2fe453` (implementer on Sonnet; task review on Sonnet: approved, one Minor carried to Task 9).

- `canonical_temp_dir()` (Unix: `fs::canonicalize(std::env::temp_dir())`; Windows: the canonical form without a plain-drive verbatim prefix) in `tests/support/canonical_temp.rs`, re-exported from `tests/support/mod.rs` and mounted by `remote_world.rs`, because the SSH targets mount `remote_world` without `support` (ruling in execution: this placement over `mod.rs` alone; `cli_remote` mounts it twice, so its `mod` declarations carry an item-scoped `#[allow(clippy::duplicate_mod)]`); the library's copy in `path_identity.rs`'s `#[cfg(test)] test_support`.
- Edits: E-1 (`tests/support/mod.rs`'s `unborn_repository`, `born_repository`, `bare_repository`), E-2 (`cli.rs`), E-3 (`cli_pair.rs`), E-4 (`lifecycle_world.rs`), E-5 (`remote_world.rs`), E-7 (`history_tests`), E-8 (`store_tests`, `migration_tests`), E-9 (`execution_tests.rs`'s `Fixture::new`, which `mutation_tests.rs` compares against), E-10 (the desktop `LIKE` queries, now with `MAIN_SEPARATOR` bound, and `Path::file_name` in the quit tests), E-11 (`tests/read_status.rs`), E-12 (`tests/cli/skills.rs`), E-27 (all three test-side: `factory::check_tests::the_harness_checks`, `repository::integration::tests::mutable_path_preflight_refuses_unproven_paths_without_writes`, `repository::tests::guarded_missing_file_install_rejects_a_renamed_temp_source`); same-kind extras listed in the report (decision 16). E-6 untouched: no run-B failure needs it, and the desktop fixtures' `parent()` already canonicalizes.
- Evidence: run B's 26 pass by exact name with `TMPDIR` through a symlink (lib 11, `cli` 1, `mutation_remote` 14), RED first; the changed helpers' other users pass without it (lib 124, desktop 5, `cli` 94, `read_status` 30, `canonical_foundation` 69, `mutation_remote`'s `c5_cancel_` 99, and one case each of `cli_remote`, `remote_synchronization`, `document_promotion`, `ticket_closure`); the scan green; clippy and fmt clean. Tests that check aliased input build their symlinks explicitly and are unchanged.
- To watch in the filtered Windows and macOS runs: raw `tempfile::tempdir()` data, home and SSH-fixture directories left in `tests/support/` (none is a stored root a test compares; the SSH fixture's are the likeliest to matter).

### Task 4: line endings

Done 2026-12-19, commits `ce655ec7`, `ff6805dc`, `6bd185bf` (implementer on Sonnet; task review on Opus: approved).

- K-7: `.gitattributes` begins `* text=auto eol=lf` (with a comment); `git ls-files --eol`'s `i/` column and paths identical before and after; `git add --renormalize .` staged only `.gitattributes`; `python3 -B -m unittest discover -s scripts/release/tests` 272 OK.
- K-6, causes (R-9: each recorded with its RED under run A before its fix): product, three functions that compared a file on disk with a blob without Git's filters, now through one helper `disk_holds_blob` (`integration/filtered.rs`, libgit2's checkout filter through the repository's own configuration and attributes): `discovery.rs`'s `configuration_blob_oid` (`setup::poll`'s `activation_leaves_the_repository_as_a_direct_enable_would`), `repository.rs`'s `ensure_configuration_path_clean` (`setup::complete`'s `the_command_a_gate_finished_a_setup_for_runs_and_a_read_follows`) and retirement's `compare_local_proof` (`run.rs`, found by the audit; a person's edit, a CRLF-only change in a `-text` file and a binary file are still caught); `committed_configuration_matches_worktree` had the same defect and is fixed too. Tests: `setup::poll`'s `the_merged_file_wins_over_the_intended_one` and the D14 retirement test expected LF bytes (now the bytes Git checks out), and the closure `Peer` fixture pinned `core.autocrlf=false` after its clone (the pin removed: nothing pins now). The six pass under run A and without it; the new clone-then-retire test (`acceptance_tests.rs` about 322) failed before the fix (`ExternalChange`) and passes after, under run A and without it. No CLI answer, schema or golden fixture changed.
- The audit of disk-against-blob comparisons in `setup/`, `closure/` and `context_retirement/`: only `run.rs`'s, now fixed (the others there read Git's admin files).
- Carried to Task 9: the new test sets `core.autocrlf=true` in its clone's own configuration so CI guards the fixes without run A's setting; the fixture helper reads the setting with `get_bool`. Deferred to the final review: no test that fails without `committed_configuration_matches_worktree`'s fix; a comment on `run.rs`'s lone `find_blob`.
- Found by the review, outside decision 11's scope, and taken to the owner (R-9): `mutation/observe.rs`'s `is_committed` compares raw bytes with a blob, so under `core.autocrlf=true` the editing verbs misreport a checked-out primary file as not committed.

### Task 5: the Manage button

Done 2026-12-19, commit `0aeebbdb` (implementer on Sonnet; task review on Sonnet: approved). In `src/desktop/view/settings/repositories/manage.rs` the managed row's path sits in a wrapper with `flex_1().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis_start()` (R-12), the Managing text in `flex_none()`; the element's text stays the full path. New test `desktop::view::settings::repositories::manage_tests::manage_is_reachable_for_a_repository_under_a_long_path` (a 120-character directory name): failed before ("Manage is on screen beside the long path"), passes after; it ends in a real click. Decision 17's runs: `desktop::view::settings` 102, `desktop::view::workspace::settings_sheet` 14, `desktop::view::keyboard_tests::settings` 6; the desktop release lint, clippy and fmt clean. The macOS failures are checked by Task 6's filtered run. Deferred to the final review: the visibility check passes for a sliver of a button; the detail line under the list shows the full path unshrunk.

(Each task: base and head commits, what ran by exact name and its result, causes found, test edits beyond E-1 to E-28 with their kind (decision 16), filtered runs with their filters, clause counts and results.)

## Gate list (K-15)

None yet.

## Rulings in execution

- Task 3: `canonical_temp_dir()` in `tests/support/canonical_temp.rs`, mounted from `mod.rs` and `remote_world.rs`, not defined in `mod.rs` alone: the SSH targets mount `remote_world` without `support`, and editing their top-level files would force whole-target runs. Cost if wrong: an item-scoped `duplicate_mod` allow in `cli_remote`.
