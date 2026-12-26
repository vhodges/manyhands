---
id: 01MASXR8RRJZVXCAC2JCEAR960
item_id: 01M4SDB38H9JTG77VMC9102W2F
created_at: 2026-12-26T19:37:58.854160175Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Addressed review I2 (identity recovery ran after the install was known to have finished).

Change (`src/repository.rs`): the retry's `install_missing_local_identity` now runs only when the journal row is at `ConfigurationWritten`. `InitializationCommitted` is recorded after `install()` succeeds, so a retry at that step (for example a pending registration) no longer touches Git configuration and keeps a later change by another program. The pre-install recovery test is unchanged and passes.

Test (`tests/repository_enablement.rs`): `registration_retry_after_the_identity_install_keeps_a_later_identity_change`: enablement with an identity fails at `BeforeRegistryWrite` (RegistrationPending, step `InitializationCommitted`), another writer changes `user.name` and adds a remote, the same-operation retry registers (`AlreadyEnabled`) and keeps both changes, no lock left. It fails (name reverts to the supplied one) without the source change and passes with it.

Known remaining window: a failure at `AfterInitializationCommit` leaves the step at `ConfigurationWritten` with the identity already installed; a retry there that supplies the identity compares and rewrites only if the stored values differ from the supplied ones. A change by another program in that short window would be reverted. Not addressed; a person may decide.

Checks (`MANYHANDS_REQUIRE_SANDBOX=0`; no sandbox-dependent tests in these targets were skipped as far as I saw):
- `cargo fmt --check`, `clippy --all-targets --all-features --locked -D warnings`, `check-toolchain.sh`, `check-cli-no-gpui.sh`: clean.
- `--test e2e` 5 passed; `--test local_authoring` 149 passed; `--test mutation_relationships` 28 passed; `--lib repository::tests` 25 passed.
- `--test repository_enablement`: 114 passed, 1 failed: `publication_selection_rejects_a_symlink_configuration_file_without_mutation` (Io instead of DirtyConfigurationPath), which fails identically on the base before this ticket's change, as the earlier comments reported; it enables without an identity.
- Not run: the branch's CI run.

Follow-ups for a person to file are as listed in the earlier comments.
— implementer, Hamilton
