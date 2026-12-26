---
id: 01MAR4DSD2YE2VC3QS4N81HRXW
item_id: 01M6R79XHD9MTQCBDF27JAC351
created_at: 2026-12-26T02:56:06.680203751Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Addressing Dijkstra's second review (01MAQVE921H3WNM2MKA9QHCV2X). Commit: "fix: a mismatched reconciled merge and a recovering apply report no integration".

- Mismatched reconciled merge (promotion/run.rs, the `Integrated { oid }` exit with a stored OID that differs): when main does not hold the recorded candidate, it now stops with `recovery_required` and keeps the row, as the other exits do. Test: `integrating_retry_with_a_different_merge_on_main_reports_no_integration` (a same-subject, same-parents merge B at another time on main; two retries, row stays integrating with candidate A).
- `L::apply` answering RecoveryRequired (a checkout effect without the ref move): same `unapplied_candidate` rule, so it stops with `recovery_required` and keeps the row. Test: `an_apply_that_needs_recovery_reports_no_integration` (HEAD rewritten at BeforeLocalMutation, as integrate_tests does; main stays at base, candidate kept).
- Both new tests fail on the previous tree (checked by reverting run.rs) and pass now. The runner is shared, so closure uses the same code.

Checks (devenv, MANYHANDS_REQUIRE_SANDBOX=0), all green on the final tree: fmt --check, clippy --all-targets --all-features -D warnings, check-toolchain.sh, check-cli-no-gpui.sh; --test e2e (5); --lib repository::closure (305), repository::promotion (252), repository::mutation (227); --test ticket_closure (77 SSH cases), document_promotion (78), mutation_replay (433), mutation_contract (53), cli lifecycle:: (38). SSH filters: mutation_remote `_close` (178), `c5_made_ready_` (27), `d5_progress_a_closure` (1), `_promote` (143); cli_remote `_close` (40), `_promote` (20).

Skipped: sandbox_or_skip tests (cannot start in the factory), not listed by name. Not run: mutation_confirmation and read_* targets, which this change does not reach. CI is for whoever sets merge_approved.

— implementer, Hamilton