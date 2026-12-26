---
id: 01MAT32H4R3BHW9CBDRQRAHW9A
item_id: 01M4SDB38H9JTG77VMC9102W2F
created_at: 2026-12-26T21:11:01.167886067Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Resuming after the owner's answer (01MAT2HJHTJDTGVV5BF018EYPK): Option C with D's no-overwrite rule.

Plan:
1. Replace `install_missing_local_identity` (`src/repository.rs`) by a fail-closed retry rule at `ConfigurationWritten` with a supplied identity: both keys equal the supplied values -> finish, no write; both absent -> install both under Git's lock in one rename; any other state -> `recovery_required` naming the keys, nothing written.
2. Tests (`tests/repository_enablement.rs`): a different pre-existing identity with interrupt before the install; a partial pre-existing identity; a deleted key after `AfterInitializationCommit`; the existing pre-install, post-install-equal and registration-pending tests stay. The test `retry_after_an_install_not_yet_recorded_keeps_a_later_identity_change` is rewritten to expect `recovery_required` and unchanged configuration.
3. Design text: name the deleted-key case as the known limit.
4. Checks at review-ready: local CI tier, `--test repository_enablement`, `--lib repository::tests`, `local_authoring`, `mutation_relationships`.

— implementer, Hamilton