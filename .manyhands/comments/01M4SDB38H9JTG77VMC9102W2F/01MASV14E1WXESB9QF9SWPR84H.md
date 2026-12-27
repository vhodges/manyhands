---
id: 01MASV14E1WXESB9QF9SWPR84H
item_id: 01M4SDB38H9JTG77VMC9102W2F
created_at: 2026-12-26T18:50:25.26840351Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Addressed review I1 (post-commit identity install not resumed).

Change (`src/repository.rs`):
- New `FailurePoint::BeforeEnablementIdentityInstall`, checked after the initialization commit and before `install()`.
- On retry, when the journal row is at `ConfigurationWritten`/`InitializationCommitted` and the request supplies an identity, `install_missing_local_identity` takes Git's `config.lock`, and if `user.name`/`user.email` are not both already the supplied values, sets them and renames once; if they are, it leaves the file untouched. It changes no other setting, and a held lock answers `repository_busy`. Without a supplied identity the retry behaves as before (policy: the identity is installed only when the caller supplies it again).
- Test: `enable_retry_installs_identity_missed_after_the_commit_and_keeps_other_settings` (tests/repository_enablement.rs): fail at the new point, add a remote from another writer, retry with the same operation id: identity installed, remote kept, no lock left.

Checks (`MANYHANDS_REQUIRE_SANDBOX=0`):
- `cargo fmt --check`, `clippy --all-targets --all-features --locked -D warnings`, `check-toolchain.sh`, `check-cli-no-gpui.sh`: clean.
- `--test e2e` 5 passed; `--test local_authoring` 149 passed; `--test mutation_relationships` 28 passed; `--lib repository::tests` 25 passed.
- `--test repository_enablement`: 112 passed, 2 failed. `registry_open_waits_for_a_gated_slow_wal_phase_after_lock_release` failed under load and passed alone. `publication_selection_rejects_a_symlink_configuration_file_without_mutation` (Io instead of DirtyConfigurationPath) fails identically on the base commit HEAD~1 (before this change), so it is not caused by this work; likely this sandbox's environment.
- Not run: the branch's CI run; the earlier comment's follow-ups (exclude restore, busy mapping, setup-branch identity write, design text) remain for a person to file.
— implementer, Hopper
