---
id: 01MAT3KFT1P4ADJ6B8D1B0MNWR
item_id: 01M4SDB38H9JTG77VMC9102W2F
created_at: 2026-12-26T21:20:13.434249687Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Implemented the owner's decision (01MAT2HJHTJDTGVV5BF018EYPK: Option C with D's no-overwrite rule), commit "fix: fail closed when enablement's identity install is unproven and the identity differs".

What changed (`src/repository.rs`, `install_missing_local_identity`): a retry at `ConfigurationWritten` with a supplied identity now reads both keys under Git's lock. Both equal to the supplied values: finish, no write. Both absent: install both in one rename. Anything else (a different value, a partial identity, one key deleted): `recovery_required` naming the keys, nothing written, no `config.lock` left. Resolves review finding I3. The deleted-key case is the known limit: when only one key is gone the retry reports it; when both are gone it is treated as a never-run install and reinstalled. There is no design text in the repo that names enablement's restore, so the limit is recorded in the function's doc comment.

Tests (`tests/repository_enablement.rs`): `retry_with_an_unproven_identity_install_never_overwrites_and_reports` (table: installed and unchanged; never installed with none before; never installed with a different identity before; with a partial identity before; installed then both changed; each asserts the outcome, the configuration bytes and the foreign remote), and `retry_with_an_unproven_install_after_a_deleted_identity_key_reports`. These replace `retry_after_an_install_not_yet_recorded_keeps_a_later_identity_change`. The pre-install and registration-pending tests are unchanged and pass.

Checks (`MANYHANDS_REQUIRE_SANDBOX=0`): `cargo fmt --check`, `cargo check --all-features --locked`, `clippy --all-targets --all-features --locked -D warnings`, `check-toolchain.sh`, `check-cli-no-gpui.sh`: clean. `--test e2e` 5 passed; `--test local_authoring` 149; `--test mutation_relationships` 28; `--lib repository::tests` 25. `--test repository_enablement`: 115 passed, 2 failed, the same two as in earlier runs: `publication_selection_rejects_a_symlink_configuration_file_without_mutation` (fails identically on the base) and `registry_open_waits_for_a_gated_slow_wal_phase_after_lock_release` (load timing; passes alone with `--exact`). No sandbox-dependent tests were named as skipped. Not run: the branch's CI run.

Follow-ups for a person to file are as listed in the earlier comments.

— implementer, Hamilton