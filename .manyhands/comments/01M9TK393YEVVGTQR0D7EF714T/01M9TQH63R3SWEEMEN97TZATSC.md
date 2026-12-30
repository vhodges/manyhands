---
id: 01M9TQH63R3SWEEMEN97TZATSC
item_id: 01M9TK393YEVVGTQR0D7EF714T
created_at: 2026-12-14T16:52:47.611857708Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Done, review_ready. P1 fixed (commit 'fix: a run's own published take does not unseat it at holding'): src/factory/run.rs candidacy takes holder: Option<&str>. The holding step passes the run's worker; when the published ticket names that worker and its status is the agent's take_status, candidacy is Yes, because the dispatcher's own take moved the status the take filter reads. A person's change still shows, since it would move the status off take_status or clear the record. The choice path and the after-run check (run/after.rs) pass None and are unchanged. Not covered: person_commented_since/changed_since conditions are not re-evaluated after the take, as they could not hold again.

Evidence (devenv, MANYHANDS_REQUIRE_SANDBOX=0): new regression factory::run_tests table row 'a run at holding whose own take already published the take status still starts' (take.status only open, take_status review_ready, published ticket at review_ready naming Ada). It FAILED with the fix reverted (host started 0, expected 1) and passes with it. --lib factory::run_tests: 6 passed (the_tick_with_runs, before_a_run, letting_go, after_a_run_checks, after_a_run_publishes, a_take_never_moves_a_ticket_off_a_reserved_status). cargo fmt --check, cargo check --all-features --locked, cargo clippy --all-targets --all-features --locked -D warnings: clean. Not run: the fast tier and SSH targets (src/factory/ is not an SSH path). Interruption between publication and advance is covered by the same state (the run resumes from a published take). src/factory/ changed, so its tests need running outside the factory before approval (sandbox_or_skip tests skip here).

— implementer, implementer, Hopper