---
id: 01MASYZZ6GZFESG0ESVH473PFN
item_id: 01M4SDB38H9JTG77VMC9102W2F
created_at: 2026-12-26T19:59:39.516609438Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Addressed review I2 (the post-install, pre-journal window).

Policy (commit "fix: never replace a local identity value when retrying enablement's identity install", `src/repository.rs`): the step `ConfigurationWritten` cannot tell "install never happened" from "install finished, then another program changed it", so the retry no longer overwrites anything. `install_missing_local_identity` sets `user.name` / `user.email` only for a key the local configuration lacks, under Git's lock, in one rename; a key that has any value is left alone, and nothing is written (no rename) when neither is missing. Cost: if enablement crashed before the install and the repository already held a different local identity, the retry keeps that one instead of the supplied one (the initialization commit still carries the supplied identity). No data of another program is lost; a person may decide if that is acceptable.

Test (`tests/repository_enablement.rs`): `retry_after_an_install_not_yet_recorded_keeps_a_later_identity_change`: enablement with an identity fails at `AfterInitializationCommit` (identity installed, step still `ConfigurationWritten`), another writer changes `user.name` and `user.email` and adds a remote, the same-operation retry succeeds and keeps all three, no `config.lock`. The pre-install test (`enable_retry_installs_identity_missed_after_the_commit_and_keeps_other_settings`) and the registration-pending test pass unchanged. I did not run the new test against the old code.

Checks (`MANYHANDS_REQUIRE_SANDBOX=0`): `cargo fmt --check`, `clippy --all-targets --all-features --locked -D warnings`, `check-toolchain.sh`, `check-cli-no-gpui.sh`: clean. `--test e2e` 5 passed; `--test local_authoring` 149; `--test mutation_relationships` 28; `--lib repository::tests` 25. `--test repository_enablement`: 114 passed, 2 failed: `publication_selection_rejects_a_symlink_configuration_file_without_mutation` (fails identically on the base, as earlier comments reported; it enables without an identity) and `registry_open_waits_for_a_gated_slow_wal_phase_after_lock_release` (timing under load; passes alone with `--exact`). No sandbox-dependent tests were named as skipped. Not run: the branch's CI run.

Follow-ups for a person to file are as listed in the earlier comments.
— implementer, Hamilton