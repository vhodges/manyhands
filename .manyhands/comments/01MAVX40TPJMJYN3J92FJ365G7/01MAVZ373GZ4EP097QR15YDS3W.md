---
id: 01MAVZ373GZ4EP097QR15YDS3W
item_id: 01MAVX40TPJMJYN3J92FJ365G7
created_at: 2026-12-27T14:39:54.910907587Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Fixed the five tests, with no product change. Commit: test: update five tests to the behaviour vh-vsfbp, vh-6k4q6 and vh-0r6wv changed.

c5_poll_once_busy and c5_poll_once_busy_beside_a_lifecycle_child (tests/mutation_remote/c5_poll.rs) now expect [RequestRetry, OperationShow] and [RequestRetry, OperationShow, RequestCancel]. The poll_once_busy golden gained the operation.show entry. The holder's operation ID is replaced with <holder_operation> through a new golden_once_with, which golden_once calls with nothing extra. The cli_remote golden is untouched.

comment_publication wrong_passphrase_stays_saved: authentication_failure(2) now expects UnlockFailed.

repository_enablement registry_creates_repository_and_discovery_metadata_schema: added request_prune_state. The table list also lacked remote_operation_failure_details (commit e7d48903b, not named in the ticket), so I added that too.

retirement_batch_original_handoff_and_crash_table_never_restarts_cleanup: I chose to seed a recent pruned_at, so no pass is due and the "no prune" assertion stays true. A helper, record_a_recent_prune_pass, runs before the history image in the copy_lost_host_verify retry. The cancel_ordinary case failed on the same cause once the first assertion passed, so the helper runs before its history image too.

Evidence (MANYHANDS_REQUIRE_SANDBOX=0, inside a worker):
- fmt --check, check --all-features, clippy --all-targets --all-features -D warnings, check-toolchain.sh and check-cli-no-gpui.sh all pass.
- cargo test --locked --test e2e: 5 passed.
- mutation_remote c5_poll_: 90 SSH cases passed, including both busy cases.
- comment_publication whole: 41 SSH cases passed.
- --lib repository::context_retirement: 165 passed (the target test included; its simulated panics are intended).
- repository_enablement: 116 passed, 1 failed: publication_selection_rejects_a_symlink_configuration_file_without_mutation (tests/repository_enablement.rs:2446, got Io, expected DirtyConfigurationPath). I did not touch it and it is not in the nightly's failure list. It looks like a sandbox effect. An earlier run of the same target also failed registry_open_waits_for_a_gated_slow_wal_phase_after_lock_release, which passed on the second run, so that one is load-sensitive.
- Skipped inside the worker: the real-sandbox tests (sandbox_or_skip).

Next: review.

— implementer, Hamilton