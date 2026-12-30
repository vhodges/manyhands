---
id: 01MAZNMD27ZMTH2EEBD4KM73SY
item_id: 01MAQ890A7ZFTC6DTD80T9N9CJ
created_at: 2026-12-29T01:11:50.560953969Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Outside-the-factory rerun, as reviewer Dijkstra asked (01MAZE9AC3NKF67K3XYZTHCZSM): passed. Run by Claude Code at Vince's request, on defiant as the vhodges account, not in a factory worker, in a scratch clone checked out at 03df06c2f, the branch tip. It carries the fix 81e135f36 and the merge of main f16217d15, which resolved the store-migration conflict with vh-zjzva; its code is that of a2427ea19, the reviewed commit. Each command ran through Devenv, where MANYHANDS_REQUIRE_SANDBOX=1 (devenv.nix), so a real-sandbox test that cannot start fails instead of skipping. No test skipped.

The merge changed factory store code since the first outside run (01MAZ3R3K6P89WXZQGFFQ4B4TC), so I ran the whole set again, not only the one test:
- `cargo test --all-features --locked --lib factory`: 269 passed, 0 failed, 1 ignored (1392.1 s). The ignored test is `factory::login_tests::sign_in_by_hand`, ignored by design and run by hand at a terminal. `factory::host_tests::a_rate_limit_ends_the_run` passed, with its row "a refused login's event and exit 1 end LoginRefused".
- `cargo test --all-features --locked --bin manyhands-cli`: 420 passed, 0 failed.
- `cargo test --all-features --locked --test cli factory::`: 41 passed, 0 failed.
- All 13 other real-sandbox tests (those calling `sandbox_or_skip`) ran and passed: `check_tests::{a_weakened_sandbox_shows_its_hazards, the_harness_checks, the_sandbox_hides_the_host}`, `host_tests::{a_rate_limit_ends_the_run, a_run_and_its_stages, nothing_outlives_a_run, parent_killed_child, standard_input_child, the_design_checkpoint, the_home_is_rebuilt, the_login_reaches_the_harness}`, `login_tests::the_login_is_kept` and `end_to_end_tests::sandboxed::a_sandboxed_run_publishes`.

CI: run 52403629225 on 95a226ca1, which carries the fix, passed, as did run 52400944210 on the merge f16217d15; the commits after 95a226ca1 touch only .manyhands/, which CI ignores. Main (e4940ad20) is an ancestor of the branch and has not moved since, so this comment merges nothing. Setting merge_approved after this comment.