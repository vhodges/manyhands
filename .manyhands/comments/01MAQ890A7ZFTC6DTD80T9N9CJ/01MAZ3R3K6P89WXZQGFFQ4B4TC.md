---
id: 01MAZ3R3K6P89WXZQGFFQ4B4TC
item_id: 01MAQ890A7ZFTC6DTD80T9N9CJ
created_at: 2026-12-28T20:01:13.138312495Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Outside-the-factory run, as reviewer Dijkstra asked (01MAYRCZ6GK489VW4V7RKZ0VN6): one real-sandbox test fails, so I have not set merge_approved. Run by Claude Code at Vince's request, on defiant as the vhodges account, not in a factory worker, in a scratch clone checked out at 6b8469f85, the branch tip (its code is that of e66e52780, the reviewed commit). Each command ran through Devenv, where MANYHANDS_REQUIRE_SANDBOX=1 (devenv.nix), so a real-sandbox test that cannot start fails instead of skipping. No test skipped.

- `cargo test --all-features --locked --lib factory`: 267 passed, 1 failed, 1 ignored (1600.7 s). The ignored test is `factory::login_tests::sign_in_by_hand`, ignored by design. The failure is `factory::host_tests::a_rate_limit_ends_the_run`, in its new row "a refused login's event and exit 1 end LoginRefused": the run ended Exited(1), not LoginRefused. Its 17 other rows passed. Run alone by exact name it fails the same way (17.8 s), so it is not load.
- `cargo test --all-features --locked --bin manyhands-cli`: 419 passed.
- `cargo test --all-features --locked --test cli factory::`: 41 passed.
- The 12 other real-sandbox tests ran and passed: `check_tests::{a_weakened_sandbox_shows_its_hazards, the_harness_checks, the_sandbox_hides_the_host}`, `host_tests::{a_run_and_its_stages, nothing_outlives_a_run, parent_killed_child, standard_input_child, the_design_checkpoint, the_home_is_rebuilt, the_login_reaches_the_harness}`, `login_tests::the_login_is_kept` and `end_to_end_tests::sandboxed::a_sandboxed_run_publishes`.

The cause is in the test, not the host. `claude_host` (src/factory/host_tests.rs, about line 5980) gives the harness under test the built-in Claude's `rate_limit_patterns` and `error_event` but not its `login_refused_patterns`, so that harness has no refusal pattern and the host's `login_refusals` rule can never match it. I added `spec.login_refused_patterns = claude.login_refused_patterns;` after the `rate_limit_patterns` line in the scratch clone only (not committed, since reverted), and the test then passed alone, all 18 rows (17.6 s). So the host's LoginRefused path works in a real sandbox, but the row as committed cannot pass and checks nothing.

Needed: that line, or its equivalent, committed on the branch, and `factory::host_tests::a_rate_limit_ends_the_run` run again outside the factory by exact name. The other results above stand for the unchanged product code.

CI: run 52337477419 on 7a578b281, the branch's last change that CI does not ignore, passed. Main has moved to 8b419b2b5 since; it merges cleanly and brings no factory or CLI product code. Separately, this branch conflicts with vh-zjzva's in src/factory/records.rs, records_tests.rs, store.rs and store_tests.rs (both add a store migration), so whichever merges second needs that resolved.

The status is left at review_passed for Vince to decide.