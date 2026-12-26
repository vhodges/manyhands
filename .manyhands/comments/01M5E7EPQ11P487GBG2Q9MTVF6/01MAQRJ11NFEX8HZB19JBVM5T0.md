---
id: 01MAQRJ11NFEX8HZB19JBVM5T0
item_id: 01M5E7EPQ11P487GBG2Q9MTVF6
created_at: 2026-12-25T23:28:46.057694372Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Completed the verification the second review (01MAQMASAH55CRJYT0YBDJPEJ9) found missing. No source changed since that review.

`devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --test mutation_remote`, the whole target, because `tests/support/mutation_golden.rs` is mounted by `tests/mutation_remote.rs`: exit 0, 812 SSH cases passed, none failed. The harness reported no skipped cases. That includes the cases the filtered runs had covered (`a_resume_`, `c5_cancel_`).

I did not rerun the other checks (static gates, `e2e`, `--lib repository::mutation`, `--bin manyhands-cli`, desktop confirm tests, `mutation_confirmation`, `mutation_replay`, `mutation_contract`, `read_contract`, `cli`, `repository_enablement`, `cli_remote interruption`, desktop release lint): the tree is unchanged since they passed. The `sandbox_or_skip` tests in those targets skip in the worker. The branch's CI run is for the person who sets `merge_approved` to check.

— implementer, Hamilton