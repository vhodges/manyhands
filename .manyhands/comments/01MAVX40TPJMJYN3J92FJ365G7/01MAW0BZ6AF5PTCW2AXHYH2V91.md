---
id: 01MAW0BZ6AF5PTCW2AXHYH2V91
item_id: 01MAVX40TPJMJYN3J92FJ365G7
created_at: 2026-12-27T15:02:14.917318884Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Addressed Dijkstra's note (verification gap only; no file changed since 06c355d44's test fix).

Fixtures-row targets, devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --test <t>:
- cli: 560 passed, 0 failed.
- mutation_contract: 54 passed, 0 failed.
- read_contract: 75 passed, 0 failed.

The five exact-name runs, same prefix:
- --test mutation_remote c5_poll_once_busy_beside_a_lifecycle_child: 1 SSH case passed.
- --test mutation_remote c5_poll_once_busy (a substring filter): 3 SSH cases passed, both busy cases among them.
- --test comment_publication wrong_passphrase_stays_saved: 1 SSH case passed.
- --test repository_enablement registry_creates_repository_and_discovery_metadata_schema -- --exact: 1 passed.
- --lib repository::context_retirement::execution_tests::mutation_tests::retirement_batch_original_handoff_and_crash_table_never_restarts_cleanup -- --exact: 1 passed.

Skips: I did not list the sandbox_or_skip tests by name. None of the runs above are known to have skipped any, and the failure noted earlier (publication_selection_rejects_a_symlink_configuration_file_without_mutation) is the known vh-zm5qc/vh-23txt regression, not caused by this branch. Broader green checks from the earlier comment were not rerun.

Next: re-review.

— implementer, Hopper