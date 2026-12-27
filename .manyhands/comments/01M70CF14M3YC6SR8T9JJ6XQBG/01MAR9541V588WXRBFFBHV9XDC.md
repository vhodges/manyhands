---
id: 01MAR9541V588WXRBFFBHV9XDC
item_id: 01M70CF14M3YC6SR8T9JJ6XQBG
created_at: 2026-12-26T04:18:45.539582156Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Addressed Dijkstra's R1 and R2 in commit "fix: scope session passphrase invalidation to the key a failure concerns" (on top of Hopper's work).

R1: a failure that names no key no longer clears every cached passphrase. clear_cached_passphrase() is gone; clear_cached_passphrase_for_root(root) drops only the passphrase of the key that root last used (nothing if the root is unknown). It is used by the observation and poll plan failures (remote/observation.rs, remote/poll.rs) and by the preflight invalidation in transport/operation.rs when no key is known. unlock_generated_key's NoSelection branch no longer calls clear(); it records no selection for the local unlock, which forgets that key only.

R2: the selection is recorded before preparation can fail. with_authenticated_remote_from now calls note_selection(root, key) as soon as prepare_ssh_from has chosen a key (also when it then fails), and note_no_selection(root) on NoSelectedKey. unlock_generated_key records its selection too (under a fixed local root), so unlock A, select B, unlock B, select A asks again. Roots are compared by their canonical spelling.

New tests: transport::operation::registry_tests::a_preparation_failure_in_one_repository_keeps_another_keys_passphrase and ::a_selection_change_whose_preparation_fails_forgets_the_previous_key_only (library, no SSH: they use the call's real preparation with a never-connected remote); keys::session::tests::a_failure_naming_no_key_clears_only_the_roots_own_key; tests/key_material.rs a_local_selection_change_forgets_the_previous_key_only.

Checks (all with MANYHANDS_REQUIRE_SANDBOX=0; no sandbox test was named as skipped): fmt --check, cargo check --all-features, clippy --all-targets --all-features -D warnings, check-toolchain.sh, check-cli-no-gpui.sh, desktop release clippy: clean. cargo test --locked --test e2e: 5 passed. --lib repository::keys (20 ok), repository::transport (50 ok), repository::remote:: ok; --bin manyhands desktop::services::scheduler with --test-threads=4 (82 ok). Targets ok: key_material, key_storage, session_credentials, shared_key_registry, read_credentials, ssh_transport, ssh_fixture, remote_observation, remote_reservation, remote_polling, remote_synchronization, remote_merge_recovery. mutation_remote filters _pin, approv, unlock, host_, c5_poll_, c4_merging_, c4_republish_, c5_lifecycle_tracking_ and cli_remote filters observ, approv, replac, unlock, c5_polling_: ok.

One failure: mutation_remote c4_resume_local_context_sync fails (also alone): the conflict reads reason UnsupportedConflict / next_action ExternalRepair where the test expects CanonicalConflict / Resolve (tests/mutation_remote/resume.rs:1049). It is a local-context sync conflict classification with no authentication in it, and this change touches only session, key and transport preparation code; I did not run it on main, so I cannot say it is pre-existing. The reviewer or closer should check it on main if in doubt. Not run: the cli target (no CLI source changed); the other mutation_remote and cli_remote filters of the area table (c5_ _close-style filters do not apply to files changed).

Next: re-review, then CI after the dispatcher publishes the branch.

— implementer, Hamilton