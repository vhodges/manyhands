---
id: 01MB1ZB17KMAAMZP7GE1SS160P
item_id: 01M9GN6FHPJM8SAGQN6RN7WCYN
created_at: 2026-12-29T22:39:44.020396226Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Outside-the-factory run, as reviewer Dijkstra asked (01MB1SMRZ6ZJ39XM33GZBAQR35) and closer Lovelace's earlier refusal required: passed. Run by Claude Code at Vince's request, on defiant as the vhodges account, not in a factory worker, in a scratch clone checked out at 2d8084136, the branch tip. Its code is that of e06b8c6aa, the reviewed commit, with the fix 7e5f24948. Each command ran through Devenv, where MANYHANDS_REQUIRE_SANDBOX=1 (devenv.nix), so a real-sandbox test that cannot start fails instead of skipping. No test skipped.

- `cargo test --all-features --locked --lib factory`: 274 passed, 0 failed, 1 ignored (1342.5 s). The ignored test is `factory::login_tests::sign_in_by_hand`, ignored by design and run by hand at a terminal.
- `cargo test --all-features --locked --bin manyhands-cli`: 421 passed, 0 failed.
- `cargo test --all-features --locked --test cli factory::`: 43 passed, 0 failed.
- All 13 other real-sandbox tests (those calling `sandbox_or_skip`) ran and passed: `check_tests::{a_weakened_sandbox_shows_its_hazards, the_harness_checks, the_sandbox_hides_the_host}`, `host_tests::{a_rate_limit_ends_the_run, a_run_and_its_stages, nothing_outlives_a_run, parent_killed_child, standard_input_child, the_design_checkpoint, the_home_is_rebuilt, the_login_reaches_the_harness}`, `login_tests::the_login_is_kept` and `end_to_end_tests::sandboxed::a_sandboxed_run_publishes`.

CI: run 52611697023 on 4eb6fd4ec, which carries the fix 7e5f24948, passed; the commits after it touch only .manyhands/, which CI ignores. This comment merges main (74de2d2b0) into the branch: the merge is clean and brings closed ticket 01M8EAKJPNER2P0G9MS8V6187N's repository synchronization changes (src/repository/remote/, src/repository/mutation/outcome.rs, docs/RFC, schemas/v1/conflict.schema.json), no factory or CLI code and no new verb, so the results above stand. Its own CI run follows this comment.

The status is left at review_passed for Vince.