---
id: 01MAR16GTHY7JJ8GCZ0KA23HKG
item_id: 01M70CF14M3YC6SR8T9JJ6XQBG
created_at: 2026-12-26T01:59:42.694532204Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Implemented a per-key passphrase cache (commits e27a86be and the two after it).

What changed: SessionCredentials now keeps one cached passphrase and one refusal (the blocked slot) per key. A job using key B no longer evicts key A. An entry is dropped by invalidate(key), by a failed or rejected unlock with it, by a source change for that key (reconcile_source), by a selection change for a repository root (new note_selection: the root's previous key is forgotten), and by the key-material paths in keys/inspection.rs and transport/operation.rs, which now invalidate the one key they know instead of clearing all. clear() still clears everything, and the unkeyed clear_cached_passphrase() (observation and poll plan failures, where no key is known) still drops every cached passphrase. Nothing is persisted, and no new type derives Debug or Display. SessionCredentials' Debug output is unchanged.

Tests: tests/session_credentials.rs: a_job_using_another_key_does_not_evict_a_cached_passphrase (unlock A, B, A again: provider called twice) and clearing_one_key_leaves_the_others (invalidate, source change, rejected unlock, clear). Unit tests in keys/session.rs: refusals per key, and a selection change. Desktop: two_keys_evict became two_keys_stay_unlocked (A stays unlocked and no attention returns). D6's Cycle doc and design drop K-23 as a known limit.

Checks (run with MANYHANDS_REQUIRE_SANDBOX=0; no sandbox test was needed or skipped by name): fmt --check, cargo check, clippy --all-targets --all-features -D warnings, check-toolchain.sh, check-cli-no-gpui.sh, desktop release clippy: all clean. cargo test --locked --test e2e: 5 passed. Area's own tests: --lib repository::keys (19 ok), --lib repository::transport (48 ok), tests key_material (39), key_storage (2), session_credentials (13), shared_key_registry (39), read_credentials (25), ssh_transport (124 SSH cases), ssh_fixture (35), remote_observation (15); mutation_remote filters _pin (13), approv (14), unlock (11), host_ (21); cli_remote filters observ (12), approv (7), replac (4), unlock (10): all passed. Desktop: desktop::services::scheduler passed (82) with --test-threads=4. Under default threads 5 timing-sensitive cases failed once under load and passed alone and on the rerun.

Not run: the cli target (no CLI source changed). The desktop and library tests that touch src/bin/manyhands-cli were not affected.

Next: review, then CI after the dispatcher publishes the branch.

— implementer, Hopper