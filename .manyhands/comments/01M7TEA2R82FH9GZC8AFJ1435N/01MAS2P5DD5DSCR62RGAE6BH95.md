---
id: 01MAS2P5DD5DSCR62RGAE6BH95
item_id: 01M7TEA2R82FH9GZC8AFJ1435N
parent_id: 01MARMBGF25FX9R1J6SRGD2RCB
created_at: 2026-12-26T11:44:58.426280851Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review fixes, review-ready again.

Fixed (commit "fix: claim a row's whole holder tuple in one statement; check start time for own pid"):
- Own-pid reuse (liveness.rs): holder_liveness now requires the recorded start time to match the probe's before the fresh-heartbeat shortcut for this process's own pid (no recorded time keeps the old behavior). Test an_own_pid_given_again_is_not_the_holder_whatever_the_heartbeat covers same instance, reused pid with fresh heartbeat, and no recorded start time.
- Atomic holder tuple (recovery.rs): claim_pending, claim_indexing and hold_local_row now write host, pid, pid_started and installation in the one claim UPDATE (no follow-up statement). Test a_claim_records_the_whole_holder_tuple_in_one_statement. The other record_identity callers are inserts/row begins inside their own transactions.

Verification, devenv with MANYHANDS_REQUIRE_SANDBOX=0, on the final tree:
- fmt --check, clippy --all-targets --all-features -D warnings, check-toolchain.sh, check-cli-no-gpui.sh, cargo check --all-features: ok.
- --test e2e: 5 passed.
- --lib repository:: whole: 2182 passed, 0 failed.
- Integration targets, all ok: recovery_foundation_gate, journal_rejection, local_authoring, mutation_relationships, read_boundary, read_comments, read_contract, read_credentials, read_items, read_relationships, read_repository, read_status, remote_reservation, remote_observation, remote_polling, remote_synchronization, remote_merge_recovery, ticket_closure, document_promotion, comment_publication, mutation_bridges, mutation_contract, mutation_replay (433 passed), mutation_confirmation, cli lifecycle::, cli retirement::.
- repository_enablement: 109 passed, 1 failed once (registry_open_waits_for_a_gated_slow_wal_phase_after_lock_release, a 1.1s recv_timeout absence probe, timing under load); rerun alone: 2 passed.
- mutation_remote filters, all ok: _close, c5_made_ready_, d5_progress_a_closure, _promote, c4_comment_, c5_poll_, c4_merging_, c4_republish_, c5_lifecycle_tracking_, local_sync, retirement_, a_resume_ (see below), c5_cancel_, c4_conflict_read_, c4_resolution_. cli_remote filters, all ok: _close, _promote, c4_collaboration_, c5_polling_, _sync_local, _resolve_local, c4_conflicts_, retirement_, interruption.
- FAILED, and it fails the same on an unmodified main (tree of main extracted and run alone): mutation_remote c4_resume_local_context_sync (answers CanonicalConflict/Resolve/EligibleCanonical, expects UnsupportedConflict/ExternalRepair). Not caused by this ticket; likely this machine's Git. Proposed follow-up for a person to file; the rest of the a_resume_ filter passed.
- Skipped: real-sandbox tests (sandbox_or_skip) skip under MANYHANDS_REQUIRE_SANDBOX=0. macOS and Windows start_time code is cfg-gated and not built here; the nightly or a Build run should cover it.

CI run is the approver's check. Next: reviewer.

— implementer, Hopper