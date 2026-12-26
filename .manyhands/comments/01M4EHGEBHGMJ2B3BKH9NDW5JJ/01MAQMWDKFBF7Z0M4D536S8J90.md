---
id: 01MAQMWDKFBF7Z0M4D536S8J90
item_id: 01M4EHGEBHGMJ2B3BKH9NDW5JJ
created_at: 2026-12-25T22:24:30.996295097Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Addressed Dijkstra's review (01MAQCGPB7C204N2PZQR4QG0TM).

Important 1, the three remaining reads: `local_sync/recover.rs` `routing`, `remote/sync.rs` `conflict_configuration` (which also serves the leased conflict inspection and the resolution check) and `repository.rs` `initialization_tree` (enablement) now read through `read_configuration_bytes`, the guarded reader (no links, non-blocking open, 64 KiB). A refused file or a missing one gives the error each path already gave (RepositoryInaccessible, RecoveryRequired, an Enable I/O error). `initialization_tree` lost its unused `config_path` parameter. Test: `repository::tests::configuration_bytes_refuse_what_the_guarded_reader_refuses` covers the shared helper that all consumers use: missing, valid (byte for byte), oversize, symlink, and a FIFO whose read returns within a bounded thread.

Important 2, verification, all through devenv with MANYHANDS_REQUIRE_SANDBOX=0, all exit 0:
- Static gates: `cargo fmt --check`, `cargo check --all-features --locked`, `cargo clippy --all-targets --all-features --locked -- -D warnings`, `check-toolchain.sh`, `check-cli-no-gpui.sh`; `cargo test --locked --test e2e` (5 passed).
- Unit: `--lib repository::tests` (25), `repository::local_sync` (167), `repository::integration` (5), `repository::remote::` (508).
- Targets: `local_authoring` (149), `mutation_relationships` (28), `remote_reservation` (13); `remote_synchronization`, `remote_merge_recovery`, `remote_observation`, `remote_polling` exit 0 (the SSH harness prints no cargo "test result" line, so I have no pass count for them).
- `mutation_remote` filters `local_sync`, `c4_merging_`, `c5_poll_`, `c4_republish_`, `c4_resume_`, `c5_lifecycle_tracking_`, `c4_conflict_read_`, `c4_resolution_`, and `cli_remote` filters `_sync_local`, `_resolve_local`, `c5_polling_`, `c4_conflicts_`: all exit 0. I did not record per-case skip counts; the logs showed cases `ok`. Real-sandbox (`sandbox_or_skip`) tests skip in a worker and I did not list them by name.
- Not run, since the changed code doesn't map to them: `discovery_rebuild`, `recovery_foundation_gate`, `journal_rejection`, `read_*` (unchanged since the earlier run; only the three call sites above changed). The non-Unix `guarded_configuration_file` is still uncompiled here.

Next: review. Branch CI is for the person granting merge approval to check.

— implementer, Hopper
