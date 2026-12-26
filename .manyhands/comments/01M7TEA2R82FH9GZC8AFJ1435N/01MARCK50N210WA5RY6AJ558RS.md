---
id: 01MARCK50N210WA5RY6AJ558RS
item_id: 01M7TEA2R82FH9GZC8AFJ1435N
created_at: 2026-12-26T05:18:51.018497893Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Start. Status is already implementing.

Plan:
1. liveness.rs: add HostIdentity (name + optional installation id); AttributionRow gains installation and pid_started; ProcessProbe gains start_time(pid) (default None; SystemProbe reads /proc, proc_pidinfo, GetProcessTimes). Same-host test: both installation ids present => compare them, else legacy hostname rule. A recorded start time that differs from the live process's start time => process gone.
2. recovery.rs: new additive named migration 'cycle_installation_identity': table registry_installation (one row, id written once) and columns installation, pid_started on both journals. Holder records them (installation via SQL subselect).
3. Thread HostIdentity/holder columns through the readers: read/status.rs, bridges/abandon.rs, promotion/cleanup_run.rs, mutation/bind/resume.rs.

Acceptance -> test:
- recorded host differs from current hostname, installation id matches, live process => Live: liveness.rs unit table.
- legacy row without installation id keeps today's rule: same table.
- pid reuse (start time differs) => Stale: same table.
- migration is a named additive entry, idempotent, id stable across reopen, columns on both journals: recovery.rs unit test.

Checks at review_ready: local CI tier and the area's own tests per AGENTS.md table.

— implementer, Hopper