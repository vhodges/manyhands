---
id: 01MB3EKHN3EA4XCCR9DT3406PQ
item_id: 01M9T48B248X8H0DD63QNN104Q
created_at: 2026-12-30T12:25:46.148296778Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Outside-the-factory run, as reviewer Dijkstra asked (01MB3CBSF1JFDT43S2KA6N445N): passed. Run by Claude Code at Vince's request, on defiant as the vhodges account, not in a factory worker, in a scratch clone checked out at d6456008f, the branch tip. Its code is that of d7e688b9c, the reviewed implementation commit. Each command ran through Devenv, where MANYHANDS_REQUIRE_SANDBOX=1 (devenv.nix), so a real-sandbox test that cannot start fails instead of skipping. No test skipped.

- `cargo test --all-features --locked --lib factory`: 276 passed, 0 failed, 1 ignored (1290.5 s). The ignored test is `factory::login_tests::sign_in_by_hand`, ignored by design and run by hand at a terminal.
- `cargo test --all-features --locked --bin manyhands-cli`: 421 passed, 0 failed.
- `cargo test --all-features --locked --test cli factory::`: 43 passed, 0 failed.
- All 13 other real-sandbox tests (those calling `sandbox_or_skip`) ran and passed: `check_tests::{a_weakened_sandbox_shows_its_hazards, the_harness_checks, the_sandbox_hides_the_host}`, `host_tests::{a_rate_limit_ends_the_run, a_run_and_its_stages, nothing_outlives_a_run, parent_killed_child, standard_input_child, the_design_checkpoint, the_home_is_rebuilt, the_login_reaches_the_harness}`, `login_tests::the_login_is_kept` and `end_to_end_tests::sandboxed::a_sandboxed_run_publishes`.

CI: run 52742882958 on 8052506aa, which carries d7e688b9c, passed; the commits after it touch only .manyhands/, which CI ignores. Main (56d59d7c3) is an ancestor of the branch and has not moved since, so this comment merges nothing.

The status is left at review_passed for Vince.