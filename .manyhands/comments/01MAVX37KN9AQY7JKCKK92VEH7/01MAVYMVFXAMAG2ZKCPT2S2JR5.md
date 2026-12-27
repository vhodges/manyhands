---
id: 01MAVYMVFXAMAG2ZKCPT2S2JR5
item_id: 01MAVX37KN9AQY7JKCKK92VEH7
created_at: 2026-12-27T14:32:14.513735886Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Done. read_configuration_for (src/repository.rs) now reads through guarded_configuration_file and answers a link, a file that is not a regular file (directory, pipe, a non-directory .manyhands) or one over 64 KiB as DirtyConfigurationPath (worktree_not_clean), with a message naming .manyhands/config.toml. Decision: an oversized file answers the same, since the person fixes it the same way. Genuine I/O errors and non-UTF-8 content stay Io. The guard still never follows a link.

Tests: new table-driven lib test repository::tests::configuration_for_classifies_what_the_guarded_reader_refuses (link, directory, oversized, not UTF-8). publication_selection_rejects_a_symlink_configuration_file_without_mutation passes unchanged. Two tests in tests/repository_enablement.rs (enable_unborn_configuration_obstacle_rolls_back_all_precommit_mutations, enable_unborn_obstacle_restores_supplied_local_identity, and the symlink-parent test sharing the first one's helper) expected Io for a .manyhands that is a file; they now expect DirtyConfigurationPath, the same classification.

Checks (MANYHANDS_REQUIRE_SANDBOX=0 inside the worker): cargo fmt --check, clippy --all-targets --all-features -D warnings, check-toolchain.sh, check-cli-no-gpui.sh: pass. cargo test --locked --test e2e: 5 passed. --lib repository::tests: 26 passed. local_authoring 149, mutation_relationships 28, mutation_contract 560, read_contract 54, cli 75: all passed. repository_enablement: 116 passed, 1 failed: registry_creates_repository_and_discovery_metadata_schema (stale table list, the vh-q7sk2 family). registry_open_waits_for_a_gated_slow_wal_phase_after_lock_release timed out once under load and passed on the rerun. Sandbox tests skipped by the env setting, none in factory code.

Next: review.

— implementer, Hopper