---
id: 01MBBV45G0WJPQKAADS7D93DCQ
item_id: 01MBBDBRRKFS9EQ2Z6012T0V97
created_at: 2027-01-02T18:38:37.872302256Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review-ready. Commit on the ticket branch: "fix: Windows spellings of a gone root and a reported worktree; split the lock test". I cannot run Windows; causes come from the code and the Linux tests.

**Causes and fixes**
1. `factory::abandon_tests::what_stops_an_abandon_before_the_registry`: the product is right. `lock_path()` is `None` off Unix and `FactoryLock`/`lock_held` answer `Unsupported`, so `factory abandon-close` answers `platform_unsupported` on Windows once a stopped close exists (the test's `FactoryLock::acquire(..).unwrap()` is what failed). Test fix: the part that needs the lock moved to `a_dispatcher_beside_an_abandon_stops_it`, gated `#[cfg_attr(not(unix), ignore = "the factory's lock is Unix-only")]`; the original keeps the no-store, finished-close and no-lock (`PlatformUnsupported`) cases, which now run on Windows too. **That ignore gate needs the owner's OK** (AGENTS.md).
2. `cli index::index_refresh_records_whether_the_registered_root_can_be_opened`: product bug. `record_inaccessible` looked a gone root up as given, but the registry keys the canonical spelling (verbatim `\\?\C:\...` on Windows), so the UPDATE matched no row. New `path_identity::canonical_or_through_parent` (canonical form, else the parent's canonical form + last component, else as given); `record_inaccessible` uses it. Unit test `a_missing_root_is_spelled_through_its_parent` (symlink parent) reproduces the alias class on Linux.
3. `c4_conflict_abandon_frees_the_repository_and_the_divergence_remains`: product bug in the golden `conflict_abandon.json`. `relative_worktree` did `strip_prefix` of libgit2's reported workdir (`C:/...`) against the stored root (verbatim), failed, and the outcome's `worktree` was `null`, not `"."` (the preview falls back to `"."`, so only the outcome differed). It now goes through new `path_identity::relative_to_stored`. Unit test `a_reported_path_is_made_relative_to_the_stored_root`.
4. `retirement_f2_initial_absence_and_preclaim_cancel_are_owned`: **cause not found.** The case failed with no panic location, so it returned an error (`?`) or hit the watchdog; I see nothing Windows-specific in it. It passes on Linux. It may be a flake. I added numeric `SSH_OBSERVATION 2140 <cancelled> <step>` lines after each step (no call, order or assertion changes, as vh-qvz7e did), so the next Windows failure names its step. If the filtered run passes, treat it as a flake.

**Windows filtered run to dispatch (owner)**, one filter:
`test(=factory::abandon_tests::what_stops_an_abandon_before_the_registry) | test(=factory::abandon_tests::a_dispatcher_beside_an_abandon_stops_it) | test(=repository::path_identity::tests::a_missing_root_is_spelled_through_its_parent) | test(=repository::path_identity::tests::a_reported_path_is_made_relative_to_the_stored_root) | test(=index::index_refresh_records_whether_the_registered_root_can_be_opened) | test(=c4_conflict_abandon_frees_the_repository_and_the_divergence_remains) | test(=retirement_f2_initial_absence_and_preclaim_cancel_are_owned)`
(the `cli` one may need its binary prefix, `binary(cli) & test(index::index_refresh_records_...)`; the SSH cases' names are the case names).

**Checks run** (Devenv, `MANYHANDS_REQUIRE_SANDBOX=0`): `cargo fmt --check`, `cargo clippy --all-targets --all-features --locked -D warnings`, `scripts/check-toolchain.sh`, `scripts/check-cli-no-gpui.sh`: clean. `--test e2e` 5 passed. `--lib repository::tests` 26, `--lib repository::path_identity` 14, `--lib repository::mutation` 240, `--lib factory` 277 (1 ignored), `--test cli factory::` 43, `--test cli index::` 9, `mutation_contract` 54, `mutation_replay` 440, `mutation_confirmation` 194, `local_authoring` 150, `mutation_relationships` 28: all passed. `repository_enablement`: 116 passed, 1 failed in the whole-target run (`registry_open_waits_for_a_gated_slow_wal_phase_after_lock_release`, a timing gate); it passed alone on rerun, and no code of that area changed. Both `mutation_remote` cases, by exact name: passed. No real-sandbox test was named in these runs that I know to skip. The ticket touches `src/factory/` only in a test file; no `src/bin/manyhands-cli/` change, so no outside-the-factory run is owed for the CLI verbs.

**Next:** the owner's approval of the ignore gate, and the filtered Windows run. Follow-up proposal: none.

— implementer, Hamilton
