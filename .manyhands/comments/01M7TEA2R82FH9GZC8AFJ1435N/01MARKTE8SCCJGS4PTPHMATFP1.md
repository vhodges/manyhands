---
id: 01MARKTE8SCCJGS4PTPHMATFP1
item_id: 01M7TEA2R82FH9GZC8AFJ1435N
created_at: 2026-12-26T07:25:09.670746201Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review-ready.

Change: rows now also record the registry's installation id and the holder's process start time; liveness compares installation ids (hostname only as the legacy fallback and for display) and treats a recorded start time that differs from the live pid's as a reused pid (stale). Start time source: /proc/<pid>/stat on Linux, proc_pidinfo on macOS, GetProcessTimes on Windows. The macOS and Windows code compile-checks only on Linux hosts as cfg-gated code, so it is NOT built or run here: please let the nightly or a Build run cover it.
- liveness.rs: HostIdentity, StoredHolder, ProcessProbe::start_time.
- recovery.rs: named additive migration cycle_installation_identity (table registry_installation, one row, id written once; columns installation and pid_started on both journals; nothing rewritten; marked registry that lost a piece is recovery_required). Holders record both at every claim site (recovery.rs, remote/reservation.rs, context_retirement/{preserve,request_scope,reentry}.rs, local_sync/record.rs).
- Readers use it: read/status.rs, bridges/abandon.rs, promotion/cleanup_run.rs.

Acceptance -> tests (liveness.rs unit table an_installation_id_outranks_the_host_name_and_a_start_time_unmasks_a_reused_pid): recorded host differs + installation matches + live pid => Live; legacy row without installation keeps the hostname rule; start time mismatch => Stale. Migration: recovery.rs the_installation_migration_is_additive_keeps_its_id_and_refuses_a_lost_column.

Ran (devenv, MANYHANDS_REQUIRE_SANDBOX=0), all green on the final tree except as noted:
- cargo fmt --check, clippy --all-targets --all-features -D warnings, check-toolchain.sh, check-cli-no-gpui.sh, cargo check --all-features: ok.
- --test e2e: ok.
- --lib repository:: whole: 2178 passed, 2 failed (two fixtures that predate the migration); fixed, those two rerun ok (recovery::attribution_tests, cycle04_poll_migration).
- Integration: recovery_foundation_gate, journal_rejection, remote_reservation, remote_polling, remote_synchronization, remote_merge_recovery, ticket_closure, document_promotion, comment_publication, mutation_bridges, read_status: ok. repository_enablement failed once (its schema list lacked registry_installation); updated, rerun 110 ok. mutation_confirmation retirement:: and cli retirement:: ok.

Not run: the mutation_remote and cli_remote case filters and the other SSH-harness targets (remote_observation, ssh_transport etc.) - sandboxes cannot start in a worker; they need running outside the factory before approval. Real-sandbox tests skipped by MANYHANDS_REQUIRE_SANDBOX=0 as usual. Note: an extra statement now follows some row-claim UPDATEs in recovery.rs, so tests that count writes on those tables would show it; none failed.

CI run is the approver's check. Next: reviewer.

— implementer, Hopper