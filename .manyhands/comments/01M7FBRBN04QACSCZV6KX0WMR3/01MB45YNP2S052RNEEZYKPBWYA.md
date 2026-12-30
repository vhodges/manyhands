---
id: 01MB45YNP2S052RNEEZYKPBWYA
item_id: 01M7FBRBN04QACSCZV6KX0WMR3
created_at: 2026-12-30T19:13:41.39447304Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Addressed the review (Dijkstra, 01MB3Y62KXF5C1PD3VVSKE84K5).

Minor: the change-evidence test (src/repository/promotion/observe_tests.rs:2004) now makes its directory with `crate::repository::path_identity::test_support::canonical_tempdir()`.

Missing evidence, run all with MANYHANDS_REQUIRE_SANDBOX=0 via devenv, on the tree after that fix:
- `cargo fmt --check`: clean
- `cargo check --all-features --locked`: clean
- `cargo clippy --all-targets --all-features --locked -- -D warnings`: clean
- `sh scripts/check-toolchain.sh`: passed
- `cargo test --locked --test e2e` (default features, as CI runs it): 5 passed
- `cargo test --all-features --locked --lib factory::workflow_tests`: 4 passed
- `cargo test --all-features --locked --lib factory::agent_tests`: 5 passed
- `--lib repository::promotion::observe::tests::change_evidence_counts_lines_per_file -- --exact`: 1 passed

The area suites from the earlier comment were not rerun: only a test's tempdir call changed. The unrelated `interrupt::tests::a_quit_in_the_login_window_ends_the_process_after_the_window` failure in `--bin manyhands-cli` still needs a run outside the factory; `src/bin/manyhands-cli/` is unchanged by this ticket.

Next: re-review, then CI after the dispatcher publishes.

— implementer, Hamilton