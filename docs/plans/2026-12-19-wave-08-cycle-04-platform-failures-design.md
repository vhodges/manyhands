---
id: 01MA5ZTKNNTJEG2HECFFY37SVC
title: 'Wave 08 Cycle 04 Design: The Regression Suite Passes On Every Platform'
manyhands_managed: true
manyhands_kind: document
---
# Wave 08 Cycle 04 Design: The Regression Suite Passes On Every Platform

Ticket: vh-bj81s (`01MA4X8FVDZ4VH3KHZMAE4Q3Q6`). Cycle document: [Cycle 04](../Cycles/wave-08-cycle-04-platform-failures.md). Plan: [Cycle 04 implementation plan](2026-12-19-wave-08-cycle-04-platform-failures-implementation.md).

Status: **draft**, revision 1, 2026-12-19. Not yet independently reviewed. Nothing in it is approved.

## Intent And Approval Boundary

This design says how the Cycle document's contract K-1 to K-16 is built: one new library module and the product sites that use it, a source-scan test, fixes in test support, a `.gitattributes` line, a desktop layout change, a nextest override, fixes and gates for single causes, lint fixes and a workflow condition. A finding that would change the contract, a decision, the CLI's answers or the acceptance goes to the owner.

## Conventions

- References are to main `6921dafe` (2026-12-18), which the ticket's branch holds, and to the branch's Build change (`f3944d5a`, `012670a4`). Line numbers are approximate where marked "about"; the implementer finds the site by its expression.
- "Run A" is the regression profile on Linux with `core.autocrlf=true` in Git's global configuration (an `XDG_CONFIG_HOME` whose `git/config` holds `[core] autocrlf = true`); "run B" is the same with `TMPDIR` through a symlink (checkpoint 3). "A filtered run" is a Build `suite=regression` dispatch with `filter` (K-1), approved by the owner each time.
- "Libgit2 paths" are the paths `git2` returns from `Repository::path()`, `workdir()`, `commondir()` and `Worktree::path()`.
- Ruling numbers R-n and named edits E-n are this design's.

## Baseline Facts

F-1. **One directory has several spellings.** On Windows `std::fs::canonicalize` returns the verbatim form `\\?\C:\Users\…`; libgit2 returns `C:/Users/…` with forward slashes (the failing `mklink /J` call in `src/repository/context_retirement/execution_tests.rs` at about line 1178 printed `Invalid switch - "Users".`, from a `git.commondir()` path); and `TEMP` on GitHub's runner is the 8.3 short form `C:\Users\RUNNER~1\…` (run 50365398322). On macOS `/var/folders/…` is a symlink to `/private/var/folders/…`. Rust's `Path` equality, `strip_prefix` and `starts_with` compare components as spelled, and SQL `=` compares strings.

F-2. **Roots enter canonical.** `read/resolve.rs`'s `selected_repository` and `repository_root`, `canonical_repository_root` (`src/repository.rs:12563`) and `ScopeKey::for_repository` (`src/repository/mutation/identity.rs`, about line 85) canonicalize the path a caller gives, and the registry stores `root.to_str()` of that (`registry_root_key`, `src/repository.rs:12630`). A valid item context's `contexts.worktree_path` is `worktree.canonicalize()` (`src/repository/discovery.rs`, about line 1123). Two read-only audits (2026-12-18) found no production caller that hands `preserve::owns` or the retirement request-scope check a non-canonical root.

F-3. **The raw one-sided comparisons** (audits, re-checked here): `src/repository/local_sync/observe.rs:135` (`root.find_worktree(name).ok().is_some_and(|w| w.path() == facts.worktree)`), `src/repository/local_sync/recover.rs:179-180` (`git.workdir() != Some(row.worktree.as_path())`, twice) and `:188` (`w.path() == row.worktree`); and context retirement's `absent_path` (`src/repository/context_retirement/execution.rs:44-45`: `path.strip_prefix(root).map_err(|_| recovery_required())?`) and `ref_file_absent` (`:74`), whose `root` is the canonical request root and whose `path` is built on `git.commondir()` in many callers (`admin()`, `src/repository/context_retirement/instance.rs:136`: `git.commondir().join("worktrees").join(item.to_string())`; 35 lines in `context_retirement/`'s non-test files call `commondir()`). On Linux and macOS libgit2 returns canonical paths for a repository opened by its canonical root, so these hold there; on Windows the spellings differ (F-1) and every such check fails: observation answers `ExternalChange` and retirement `recovery_required` (`refused`).

F-4. **Two failed canonicalizations compare equal** at `src/repository/cleanup.rs:262-264` and `src/repository/context_retirement/instance.rs:323-329` (`linked.commondir().canonicalize().ok() != git.commondir().canonicalize().ok()`), `src/repository/promotion/observe.rs:171` and `src/repository/remote/sync.rs:685`: `None == None`.

F-5. **Deleted-directory fallbacks** use the raw input: `read_registration` (`src/repository.rs:2527-2530`, `NotFound => root.to_owned()`) and `with_transaction` (`src/repository/remote/state.rs:7537`, `canonicalize(root).unwrap_or_else(|_| root.to_owned())`). `registration_removal.rs`'s `removal_target` matches the exact stored root first, deliberately (its comment, about lines 251-252).

F-6. **Test support hands the library raw roots**: `tests/support/mod.rs:262`, `:297`, `:363` (`tempfile::tempdir()` roots), `tests/support/cli.rs:700-702` (`born_repository_in`), `tests/support/cli_pair.rs:147` (`directory.join(format!("clone-{letter}"))`) and `:198` (`root()` for `--repo`), `tests/support/lifecycle_world.rs:193-194`, `tests/support/remote_world.rs:195`; and test-local raw roots in `src/repository/remote/history_tests.rs` (about line 256), `src/repository/context_retirement/store_tests.rs` (about lines 39, 147, 286) and `mutation_tests.rs` (about lines 1638 and 3486). Others already canonicalize (`tempdir_in(std::env::temp_dir().canonicalize())`, for example `src/repository/local_sync/record_tests.rs:38`; the desktop fixtures' `parent()`, `src/desktop/test_support/fixtures.rs:217-219`). Run B reproduces this class on Linux: 26 failures besides vh-ve2se's.

F-7. **Tests that match roots by `/`**: `root_path LIKE '%/s'` and `'%/n'` in `src/desktop/view/documents_tests.rs:587-600` and `src/desktop/view/tickets_tests.rs:1123-1136`; `root_path LIKE ?1` with `"%/{name}"` in `src/desktop/view/operations/attention_tests.rs:298`, `:309` and `src/desktop/services/scheduler_quit_tests.rs:112`, `:216`; `worktree_path || '/.manyhands/worktrees/x'` in `tests/read_status.rs:1107`. On Windows the stored roots use `\`.

F-8. **`core.autocrlf=true`** (run A): outside the factory, `repository::setup::poll::tests::the_merged_file_wins_over_the_intended_one` (worktree bytes hold `13, 10`), `::activation_leaves_the_repository_as_a_direct_enable_would`, `repository::setup::complete::tests::the_command_a_gate_finished_a_setup_for_runs_and_a_read_follows`, `repository::closure::run_tests::pull_request::lifecycles::another_clone_reads_closing_after_its_poll` and `::a_ticket_after_its_merge` (enable answers `DirtyWorktree`, "initialization requires a clean worktree", at the fixture `src/repository/closure/run_pull_request_lifecycle_tests.rs:1029`) and `retirement_d14_two_clone_new_same_id_edit_gets_a_new_materialization_intent` (`src/repository/context_retirement/acceptance_tests.rs:381` compares a file's bytes, LF expected, CRLF read). Many fixtures pin `core.autocrlf=false` (for example `src/repository/closure/test_support.rs:128`); `src/repository/setup/`'s do not. Whether each is the product or the fixture is not yet known (R-9).

F-9. **The repository's own files in a Windows checkout** get CRLF: `.gitattributes` marks only `schemas/**`, six `tests/fixtures/*_v1/**` folders and `packaging/licenses/supplemental/**` `-text`, and `tests/fixtures/editor/` and `tests/fixtures/editor_feasibility/` have their own `-text` files. Tests that search a document or a source file for a string holding `\n` fail on Windows: `src/factory/workflow_tests.rs:23-25` and `src/factory/agent_tests.rs:687-698` (the RFC's workflow), `tests/cli/recovery_tables.rs:215`, `tests/cli/inventory.rs:492`, `tests/cli/exits.rs:638`, `tests/cli/authoring_exits.rs:295` and `:311`, `tests/cli/collaboration_exits.rs:319`, `:357`, `:1066`, `:1351`, and `tests/drafts/format.rs:29`, `:57` (`tests/fixtures/drafts/`). In the index, every text file is LF except three fixtures already `-text` (`git ls-files --eol`: 4,415 `i/lf`, 2 `i/crlf` and 1 `i/mixed`, all `attr/-text`).

F-10. **The Manage button** (`src/desktop/view/settings/repositories/manage.rs:528-548`): each managed repository is an `h_flex()` of `text(("managed-row", ix), root)` (a plain div, `src/desktop/view/settings/repositories.rs:130`), an optional "Managing" text and the `managed-choose` button. GPUI Kit's test support marks an element visible only if its painted bounds intersect the content mask; the Settings scroll area clips horizontally. With macOS's canonical temporary root (`/private/var/folders/…/T/.tmpXXXXXX/a`, about 69 characters) the row overflows and the button's visible width is zero; Linux's `/tmp/.tmpXXXXXX/a` fits. The harness's test window is the same on every platform (GPUI's test platform, a fixed scale, `src/desktop/view/harness.rs`). GPUI offers `text_ellipsis()`, `text_ellipsis_start()` and `text_ellipsis_middle()` (`gpui-pre-0.3.6/src/styled.rs:89-105`); the desktop already uses `text_ellipsis()` (for example `src/desktop/view/repositories/row.rs:245`).

F-11. **macOS single causes** (research, 2026-12-18; asserting lines re-checked): the conflict and resolve-sheet tests press `"ctrl-enter"` (`src/desktop/view/conflict_tests.rs:404`, `:574`; `src/desktop/view/workspace/resolve_sheet_tests/focus.rs:384`, `:402`) where the binding is `"secondary-enter"` (`src/desktop/keys.rs:455-459`), which GPUI reads as `cmd` on macOS; the terminal test (`src/bin/manyhands-cli/terminal/unix.rs:180`, "the mode is back") sees `0x200005CB` for `0x5CB`, Darwin's `PENDIN` bit; `src/repository/context_retirement/instance_tests.rs:343` writes `refs/heads/manyhand\u{017f}/…`, which APFS folds onto `manyhands`; `src/repository/local_sync/checkout_write_tests.rs` (about lines 49-68) relies on `RLIMIT_FSIZE` and a `SIGXFSZ` handler, and its child ended by a signal on macOS; `ssh_transport`'s `verify_through_agent` fails without detail, and its fake agent's socket sits under the harness's long temporary directory (inference: over macOS's 104-byte `sun_path`); `tests/mutation_remote/conflict_read.rs:1384-1386` returns before its world on every platform but Linux, so it saves no privacy probes and the harness's check fails.

F-12. **Windows single causes** (run 50365398322): the CLI's key verbs answer `internal_error` (`tests/cli/mutation.rs:99`, and `cli`'s `keys`, `human` and `privacy` cases), because `KeyStore::for_current_user` (`src/repository/keys/storage.rs:26-30`, `directories::BaseDirs::new()` then `for_home`) fails and `src/bin/manyhands-cli/admin.rs` (about lines 565 and 801) maps the error to `internal_error` with `map_err(|_| …)`, keeping no cause; the factory's dispatcher lock is Unix-only (`src/factory/lock.rs`, `LockError::Unsupported` elsewhere), so the factory's setup stops with `invalid_path` (`src/bin/manyhands-cli/dispatcher_tests.rs`'s `setup_runs_inside_the_interrupt_window` and `setup_stops_when_the_window_is_cancelled`; `remote_polling`'s SSH cases `factory_setup_approves_the_host_and_the_first_poll_records` and `factory_publishes_and_closes_over_ssh`, `tests/remote_polling.rs`); five tests create 100,001 entries against `MAX_MANAGED_DIRECTORY_ENTRIES` (`src/repository.rs:209`, 100,000) and pass 600 s on Windows (17 to 46 s elsewhere): `src/repository/discovery.rs:6140`, `:6547`, `:6569` and `tests/local_authoring.rs`'s two `context_rejects_*_exceeding_the_traversal_entry_limit_without_mutation`; and smaller groups listed in Part F.

F-13. **GitHub's Linux runners**: vh-pb7rv's `factory::stage_tests::launch_hands_bubblewrap_its_descriptors` (`src/factory/stage_tests.rs:1237`, allows `0,1,2,255`, got `0 1 10 11 142 145 2`) and `factory::host_tests::the_design_checkpoint`'s F-15 3 and 6 (`src/factory/host_tests.rs`, about lines 3375-3466; the runner's `/etc/resolv.conf` leads to systemd-resolved's stub, IPv6 is off, and Ubuntu's bubblewrap 0.9.0 and passt 2024-02-20 against Devenv's 0.12.0 and 2026-07-16); vh-ve2se's `desktop::view::lifecycle::confirm_tests::enter_confirms_esc_cancels_and_focus_returns` (`confirm_tests.rs:387` asserts focus before `shell.until_ended(sent[0], cx)` at `:388`; it also failed on this machine under full load in runs A and B); and `desktop::view::item::edit_tests::done`'s `a_drafts_page_discard_ends_the_kept_session_and_says_so`, `a_drafts_page_discard_ends_a_live_session_and_says_so` and `done_after_typing_and_undoing_discards_the_stored_draft` (`edit_done_tests.rs`, about lines 621, 898, 539: the pill read before the real service's re-read lands; macOS and the slow Linux x86_64 runner).

F-14. **nextest** 0.9.143 (Cycle 03): profiles, overrides with `filter`, `threads-required`, `priority`, `retries` and `slow-timeout`; the regression profile's `slow-timeout` is 120 s with `terminate-after = 5`. Overrides also take a `platform` key (a target triple or `cfg()` expression): unverified here (Unverified U-1).

## Part A: The Path-Identity Module (K-2)

`src/repository/path_identity.rs`, declared in `src/repository.rs`, `pub(crate)`. Four functions; names are the implementer's to choose within these meanings:

- `canonical(path) -> io::Result<PathBuf>`: `fs::canonicalize`, the error returned as it is.
- `same(a, b) -> io::Result<bool>`: `canonical(a)? == canonical(b)?`. An error when either fails (R-2).
- `under(base, tail) -> io::Result<PathBuf>`: `canonical(base)?` joined with `tail`, which is relative and holds no `..` (checked, else an `InvalidInput` error); the tail is not resolved (R-1).
- `resolved_or_ancestor(path) -> io::Result<PathBuf>`: for an absolute path, the canonical form of its deepest existing ancestor joined with the remaining components; a remaining `..` is an error; a path that exists gives its canonical form (R-3).

Unit tests, table-driven in `src/repository/path_identity_tests.rs` (the repository's sibling-module pattern): on every platform, a symlinked directory and its target are `same`; two different directories are not; a missing path is an error for `same`, and a double failure is an error, not `true`; `under` keeps a symlink in its tail unresolved and refuses `..`; `resolved_or_ancestor` of a missing child of a symlinked directory resolves through the link and keeps the child. On Windows (`#[cfg(windows)]`, run by Build): `\\?\C:\…`, `C:\…` and `C:/…` spellings of one directory are `same`, and its 8.3 short name when the volume has one (skipped with a message when `GetShortPathNameW` returns no short form), and a case variant. On macOS (`#[cfg(target_os = "macos")]`): `/var/folders/…` and `/private/var/folders/…` of `std::env::temp_dir()`.

## Part B: The Product's Sites (K-3)

| Site | Today | With the module |
| --- | --- | --- |
| `local_sync/observe.rs`, about 110-140 | canonical commondir and workdir (kept); `w.path() == facts.worktree` raw | `same(w.path(), &facts.worktree)`, a failure answering `ExternalChange` as now |
| `local_sync/recover.rs`, about 175-190 | canonical commondir and `git.path()` (kept); `workdir() != Some(row.worktree)` twice and `w.path() == row.worktree` raw | `same` for all three, a failure answering `Fault::foreign()` as now |
| `context_retirement/instance.rs:136` `admin()` and every path built on `git.commondir()` in `context_retirement/` | raw join | `under(git.commondir(), "worktrees/<id>")` and the like, so `absent_path` and `ref_file_absent` strip a canonical root from a path on the canonical common directory; their link and reparse checks walk the tail as today |
| `cleanup.rs:262-264`, `context_retirement/instance.rs:323-329`, `promotion/observe.rs:171`, `remote/sync.rs:685` | `a.canonicalize().ok() != b.canonicalize().ok()` | `same(a, b)`, an error refusing as the site's mismatch does today |
| `repository.rs:2527-2530` `read_registration`; `remote/state.rs:7537` `with_transaction` | raw input when canonicalize fails | `resolved_or_ancestor`, so a deleted directory's registration is found from any spelling of a living ancestor |
| Sites the scan (Part C) finds that the audits missed | | added to this table in a ticket comment, each fixed or allowlisted with its reason |

Tests: Part A's unit tests; the existing tests of these modules, which pass on Linux unchanged (they are the regression check); Windows' failing local-sync, retirement, `cli_remote` and `mutation_remote` retirement cases in a filtered run (K-3's evidence). No new SSH case: path identity is not transport behaviour.

## Part C: The Source Scan (K-4)

A library unit test, `src/repository/path_identity_tests.rs::no_raw_libgit2_path_comparison` (name the implementer's), reads every `.rs` file under `src/` except `*_tests.rs`, `tests.rs`, `test_support/` and `#[cfg(test)]` modules it cannot tell apart (R-11), and fails on a line that matches any of: a libgit2 accessor (`.path()`, `.workdir()`, `.commondir()`) directly beside `==` or `!=`; `.strip_prefix(` on such an accessor's value within the same expression; `.commondir().join(`. `path_identity.rs` itself is exempt. An allowlist in the test names each audited same-source site (file and expression), with its reason, for example `remote/sync.rs`'s `root == linked.path()` (both libgit2) and the index-path checks at about `remote/sync.rs:2346` and `windows_resolution.rs:355` (the index was opened from that path). A planted line in a scratch copy fails it once (K-4's evidence); the line is not committed. The existing lifecycle source scan (`src/desktop/lifecycle_places_tests.rs:1637`, `no_lifecycle_match_outside_the_ledger`) is the model for reading the tree.

## Part D: Test-Side Paths (K-5)

Each helper of F-6 makes its temporary directory, then canonicalizes it before building a root, a world or a data directory on it (E-1 to E-6); the test-local raw roots of F-6 do the same (E-7 to E-9). F-7's queries match the stored root by the platform's separator or by the canonical root itself (E-10, E-11). Run B on Linux checks the class; the counterparts on Windows (`RUNNER~1`) and macOS (`/var`) pass in filtered runs. The `cli` skills test (`tests/cli/skills.rs`, about lines 584-599, `--source` raw while the redaction uses the canonical root) is E-12.

## Part E: Line Endings (K-6, K-7)

K-7: `.gitattributes` gains, as its first line, `* text=auto eol=lf`, with a comment that tests read documents and sources byte for byte. Later lines and the nested `.gitattributes` files keep their `-text` (R-5). `git ls-files --eol` before and after shows no `i/` change; a checkout's `w/` becomes `lf` on Windows.

K-6: for each of F-8's six tests, the implementer reproduces it under run A's setting by exact name, finds whether the product compares checked-out bytes with blob bytes without Git's filters (a product defect: fixed with a filter-aware comparison, as `src/repository/definition_write.rs` does at about line 362, or by comparing blobs) or the fixture writes or expects LF where Git converts (a fixture defect: the fixture pins `core.autocrlf=false` in the repository it makes, as `src/repository/closure/test_support.rs:128` does, or expects the converted bytes), and states the cause in a ticket comment before the fix (R-9). The six pass under run A's setting and without it. The Windows counterparts (`setup::poll`, `setup::complete`, the closure lifecycles at `:1029`, `acceptance_tests.rs:381`) pass in a filtered run.

## Part F: The Manage Button And The Single Causes (K-8 to K-12)

**The Manage button** (K-8, R-12): the managed row's path text gets `min_w_0()`, `overflow_hidden()` and `text_ellipsis_start()`, and is the row's flexible child, so it shrinks first and keeps the path's end (its folder) visible; the Managing text and the button do not shrink. The full path stays the element's text (tests read it). A new test in `src/desktop/view/settings/repositories_manage_tests.rs` registers a repository under a directory with a long name (enough to overflow on Linux today, about 120 characters), asserts the button visible and clicks it; it fails before the change. Behaviour, not appearance: it tests that the action is reachable (AGENTS.md).

**macOS** (K-9):

| Failure | Cause | Outcome |
| --- | --- | --- |
| 39 Settings and title tests (`chosen_tests` 2, `remotes` 18, `repositories::manage_tests` 14, `shell::title` 1, `settings_sheet` 3, `keyboard_tests::settings::add_a_remote_by_keyboard`) | F-10 | fixed by the Manage button change; any left after it, diagnosed |
| `conflict::tests::ctrl_enter_saves_and_enter_is_a_newline`, `save_writes_the_text_after_an_undo`, `resolve_sheet::tests::focus_around_the_resolve_sheet` | F-11, `ctrl-enter` | E-13: the tests send `"secondary-enter"` (as `keys_tests.rs` already switches `cmd-b` and `ctrl-b`) |
| `terminal::platform::tests::a_terminal_mode_is_restored_as_it_was_saved` | `PENDIN` | E-14: the comparison masks `PENDIN` on macOS (the kernel sets it on re-enabling `ICANON`), not the whole word |
| `retirement_quality_unicode_head_is_refused_under_branch_ref_lock` | APFS case folding | E-15: gated off case-insensitive file systems (macOS and Windows) with the reason (K-15), unless the test can probe the file system and skip itself, which it then does |
| `local_sync::run_tests::checkout_write_tests::quality_first_file_partial_write_is_partial_without_granting_resume_authority` | `RLIMIT_FSIZE` and `SIGXFSZ` on macOS | diagnosed: if macOS ends the child before the handler runs, E-16 gates it to Linux with the reason; otherwise fixed |
| `ssh_transport` `verify_through_agent` | the agent socket's path length (inference) | E-17: the fake agent's socket in a short directory (`/tmp` on Unix) |
| `mutation_remote` `c4_conflict_read_display_path` | its non-Linux early return saves no probes | E-18: the case is left out of the case list off Linux (R-6) |
| The `/var` class (`history`, `store_tests`, `migration_tests`, `mutation_tests`, `integration::tests::mutable_path_preflight_refuses_unproven_paths_without_writes`, `cli` skills, `mutation_remote`'s 13 `retirement_f2_*` and `retirement_quality_verified_history_survives_observer_completion_clear_attempt`) | F-6 | Part D |
| `confirm_tests::enter_confirms_esc_cancels_and_focus_returns`, the three `edit_tests::done` tests | F-13 | K-12 below |

**Windows** (K-10, K-11):

| Failure | Cause | Outcome |
| --- | --- | --- |
| About 300 local-sync `ExternalChange` (lib, `cli` `local_sync` 42, `mutation_replay` `local_sync` 59, `read_items` 5, desktop conflict) and about 130 retirement (`mutation_remote` `retirement_*` 83, lib, the 18 refused poll retirements, `e2e`'s `collaborator::two_clones_share_and_retire`, `cli` `retirement`, `mutation_contract`, `mutation_confirmation`, `cli_remote`) | F-3 | Part B |
| `RegistryRefreshPending` "the repository registration is missing" (`remote::sync_tests.rs:6985` and others), `skills_install`, `document_promotion`'s `quality2_f11_*` ("the root is not canonical"), `cli`'s `factory::the_reads_change_nothing` | F-6, the short-name `TEMP` | Part D |
| About 20 document and source searches, the `drafts` golden files | F-9 | Part E (K-7) |
| `setup::poll` 2, `setup::complete` 1, the closure lifecycles at `:1029` (6), `acceptance_tests.rs:381` | F-8 | Part E (K-6) |
| Desktop `attention_tests` 4, `scheduler_quit_tests` 2, `documents_tests`, `tickets_tests`, `read_status`'s `index_status_is_stale_when_the_index_holds_an_item_twice` | F-7 | Part D |
| Settings on Windows (`repositories_manage_tests.rs:125`: left `None`, right the verbatim root; the `managed-choose` tests) | F-10 or a comparison | diagnosed after Parts B and D; fixed at its cause |
| CLI key verbs `internal_error` (`cli` `keys` 4, `mutation`, `human`, `privacy`) | F-12 | R-8 |
| The factory's setup (`dispatcher_tests.rs`'s `setup_*` 2, `remote_polling`'s 2 `factory_*`) | F-12, the Unix-only lock | E-19: gated to Unix with the reason (K-15) |
| The five entry-limit tests | F-12 | K-11: a Windows-only override (R-7) |
| `remote::sync` journal-stop tests (`sync_tests.rs`, about lines 14375, 14692, 14869, 16251, 16359, 18688), `drafts` `targets::a_repository_folder_renamed_away_is_unavailable`, `desktop::model::resources::a_case_variant_of_git_is_refused` (os error 3), `setup::poll::tests::activation_leaves_the_repository_as_a_direct_enable_would` (`config_blob_oid` null), `mutation_remote`'s `c4_conflict` 3, `c4_resolution` 2, `c4_resume` 2, `c5_lifecycle` 2, `c5_poll` 2, `c4_comment` 1, the other `cli_remote` cases | unknown, many probably F-3 or F-6 | re-run in a filtered run after Parts B, D and E; what still fails is diagnosed and fixed at its cause (R-9) |

**GitHub's Linux runners** (K-12): `launch_hands_bubblewrap_its_descriptors`: if descriptors the runner leaves open reach the hands sandbox through Manyhands, the factory closes inherited descriptors before it starts a sandbox (a product fix; vh-vcc7m asks the same of the prepare and pack sandboxes and is noted); if they reach it only through the test's own child (`child()` at about `stage_tests.rs:98` clears the environment and closes nothing), the test closes them (E-20). F-15 3 and 6 in `the_design_checkpoint`: diagnosed against the runner's resolver layout and its older bubblewrap and passt; a host assumption of the test is fixed in the test (E-21), a product defect in the product. `confirm_tests.rs:387` waits for the close to end before asserting focus (E-22); the three `edit_tests::done` tests wait for the service's re-read before reading the pill (E-23); each with the harness's existing waits, no sleep.

## Part G: The Entry-Limit Override (K-11)

`.config/nextest.toml` gains, after the existing overrides, a regression-profile override with `platform = 'cfg(windows)'`, a filter naming the five tests exactly (three in `binary_id(manyhands)`, two in `binary_id(manyhands::local_authoring)`), and `slow-timeout = { period = "300s", terminate-after = 4 }` (20 minutes), with a comment citing the 600 s timeouts and the 17 to 46 s elsewhere. `cargo nextest show-config test-groups --profile regression` and `cargo nextest list --profile regression` must succeed (AGENTS.md's row for the file). If the `platform` key is refused (U-1), the override names the filter only, and the longer timeout applies everywhere; the plan records which.

## Part H: Lints And The Toolchain Condition (K-13, K-14)

The errors vh-g2tw6 and vh-fq505 list are fixed by gating code and test helpers to the platforms that use them (`#[cfg(unix)]`, `#[cfg(target_os = "linux")]`, `cfg_attr` on imports), by `let` without `mut` where the platform never mutates, and by the lint's own fix where it is right on every platform (`while_let_loop`, `large_enum_variant` with a `Box` where the lint is right, or `#[expect]` with a reason where boxing would change a public layout). No `#[allow]` at module or crate level. K-14: the toolchain check step gets `id: toolchain`, and each suite step's condition adds `&& steps.toolchain.outcome == 'success'`, in `build.yml` and in `regression.yml`'s steps after the toolchain check.

## Part I: AGENTS.md

In "Testing Strategy", "Where a new test goes": a test that creates a repository, a world or a data directory in a temporary directory canonicalizes it first; a comparison of a path libgit2 reports goes through `path_identity` (the scan enforces it); a test whose subject a platform lacks is gated with `#[cfg_attr(…, ignore = "…")]` and its reason (decision 5); and the two local reproductions (run A's `XDG_CONFIG_HOME` and run B's symlinked `TMPDIR`) as the way to check Windows' and macOS's classes on Linux. In the area table, `src/repository/path_identity*` takes `--lib repository::path_identity`.

## Testing

Between steps (AGENTS.md): the tests a step wrote or changed, by exact name, and the named failing tests it should fix, by exact name, under run A's or run B's setting where they belong. A filtered run per task, or per two tasks, with the owner's approval (R-10). At review-ready: the static gates, the local CI tier, and, because the Cycle touches nearly every area's code or tests, the whole regression profile locally twice, under run A's and run B's settings, which together are a superset of the area's own tests (the factory's 24 run-A failures, vh-w0nd1, excepted and named); then Build `suite=ci` and `suite=regression`, `platforms=all` (K-16).

## Named Edits To Pre-Existing Tests

E-1 `tests/support/mod.rs` (about lines 262, 297, 363); E-2 `tests/support/cli.rs` `born_repository_in`; E-3 `tests/support/cli_pair.rs` (about 147, 198); E-4 `tests/support/lifecycle_world.rs` (about 193); E-5 `tests/support/remote_world.rs` (about 195); E-6 `src/desktop/test_support/fixtures.rs` data and home (about 87-88), if run B or a filtered run shows them; E-7 `src/repository/remote/history_tests.rs`; E-8 `src/repository/context_retirement/store_tests.rs` and `migration_tests.rs`; E-9 `src/repository/context_retirement/mutation_tests.rs` (about 1638, 3486); E-10 the desktop `LIKE` queries of F-7; E-11 `tests/read_status.rs:1107`; E-12 `tests/cli/skills.rs`; E-13 the four `ctrl-enter` presses; E-14 `src/bin/manyhands-cli/terminal/unix.rs:180`; E-15 `instance_tests.rs:343`'s test, gated; E-16 `checkout_write_tests.rs`, gated or fixed; E-17 the fake agent's socket directory; E-18 `c4_conflict_read_display_path` left out off Linux; E-19 the factory setup tests, gated to Unix; E-20 `stage_tests.rs`'s child, if the test is the cause; E-21 `host_tests.rs` F-15 3 and 6, if the test is the cause; E-22 `confirm_tests.rs:387`; E-23 `edit_done_tests.rs`'s three; E-24 the test-only lint fixes of Part H; E-25 each fixture Part E's diagnosis finds at fault. A test edit not in this list is proposed to the owner before it is made, or covered by a blanket approval at approval time (Open Questions).

## Document Amendments

None to other documents. The Wave 08 document's next save adds this Cycle's section (Cycle document, Notes For Other Records).

## Rulings

- R-1. **Tails are not resolved.** `under` canonicalizes only the libgit2 directory and joins the rest, so `absent_path`'s "even a dangling symlink is presence" and its reparse-point checks still see a link in the tail. Cost if wrong: a redirected path under the common directory would be followed and read as absent, and a retirement could proceed past a planted link.
- R-2. **A double failure is not equality.** Cost if wrong: two missing paths read as the same place, as today at F-4's sites.
- R-3. **A deleted directory resolves through its deepest living ancestor.** Cost if wrong: on macOS, `repo remove` of a deleted repository typed as `/var/…` would not find a registration stored as `/private/var/…`; with the ruling it does, and it still cannot find one whose ancestors are gone too.
- R-4. **Test roots are canonicalized where they are made**, not compared canonically in each test. Cost if wrong: a test that means to check raw input would lose that; none was found (such tests pass raw paths explicitly and stay).
- R-5. **One `* text=auto eol=lf` line**, not per-folder rules or CRLF-tolerant test parsing. Cost if wrong: a text file meant to keep CRLF would lose it on checkout; none exists outside the `-text` fixtures (F-9).
- R-6. **How a gate looks.** A libtest test is gated with `#[cfg_attr(<platforms>, ignore = "<reason>")]`, so it is listed as skipped with its reason; an SSH case is left out of its target's case list on those platforms, with the reason beside it (the harness has no ignored cases). Cost if wrong: a gate hidden by `#[cfg]` would vanish from the lists the review counts.
- R-7. **The entry-limit override is Windows-only** where nextest allows it (Part G). Cost if wrong: five slow tests would hold one Windows job about 15 minutes longer each run; Cycle 06 may change it.
- R-8. **Key store errors.** The CLI's key verbs keep their result code (`internal_error`) unless the owner approves another, and add the key store's error kind to the answer's message; the cause found on Windows is fixed in `KeyStore`. If `BaseDirs::new()` cannot see the profile in a test, the tests that need a key store on Windows use `for_home` with the test's home, as the library's tests do. Cost if wrong: the answer's message changes, which golden fixtures may pin (`tests/fixtures/cli_v1/`); those updates are named edits.
- R-9. **Diagnose before fixing.** Every failure whose cause is unknown (Part E's six, Part F's last Windows row, vh-pb7rv) has its cause stated in a ticket comment before its fix, and the fix's test fails without it. Cost if wrong: fixes that pass a test without addressing a cause.
- R-10. **Dispatches are batched.** One filtered run covers a task or two, on one platform or all; the owner approves each. Cost if wrong: more or fewer approvals; each Windows dispatch costs about 20 minutes of compile.
- R-11. **The scan reads text, not syntax**, line by line with a short look-ahead, and over-matches rather than misses; the allowlist absorbs what is safe. Cost if wrong: an allowlist that grows with each new safe site.
- R-12. **The path truncates at its start** (`text_ellipsis_start()`), keeping the folder name. Cost if wrong: a one-line change if the owner prefers the end or the middle.

## Unverified

- U-1. nextest 0.9.143's `platform` key in profile overrides (Part G): checked by `show-config` in the plan; fallback stated.
- U-2. Whether `fs::canonicalize` on macOS gives a path's stored case (Cycle document L-1).
- U-3. The cause of `KeyStore::for_current_user`'s failure on Windows (F-12): `BaseDirs::new()` returning `None`, or `canonicalize` failing; found by the plan's first Windows dispatch with the message R-8 adds.
- U-4. The macOS agent socket's length (F-11) and `SIGXFSZ`'s behaviour on macOS.
- U-5. That `TEMP`'s short name is the whole cause of the `RegistryRefreshPending` group (F-12).
- U-6. vh-pb7rv's descriptors: whether they reach the sandbox through Manyhands or only through the test's child.

## Alternatives Rejected

- **The `dunce` crate** (strip `\\?\` for display and comparison): it does not resolve 8.3 names, links or case, so it does not decide identity; and it is a display change this Cycle leaves out (L-2).
- **Lowercased or slash-normalized string comparison**: wrong for case-sensitive volumes and for links.
- **Making libgit2 return canonical paths** (opening repositories by a canonical path): libgit2 rewrites them on Windows regardless (F-1).
- **A nightly job with `TMPDIR` through a symlink** (decision 8), and **a test-lowerable entry limit** (decision 9).

## Risks

- **Retirement's refusals are safety checks.** Part B changes how their paths are built; the existing refusal tests (redirected common directories, reparse points, links in tails) must keep passing on Linux and on Windows, where the `mklink /J` tests now reach their subject.
- **The Windows loop is slow**: about 20 minutes of compile per filtered run. Batching (R-10) and Linux reproduction (runs A and B) keep the number of dispatches down.
- **Unknown causes** (Part F's last rows) may hide more than one more class; the filtered run after Parts B, D and E shows how many remain before they are planned in detail.
- **Many test edits** (E-1 to E-25): most are mechanical, in test support; the review checks each against the list.
