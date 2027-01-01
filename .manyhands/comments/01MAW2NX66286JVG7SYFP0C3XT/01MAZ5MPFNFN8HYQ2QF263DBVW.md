---
id: 01MAZ5MPFNFN8HYQ2QF263DBVW
item_id: 01MAW2NX66286JVG7SYFP0C3XT
created_at: 2026-12-28T20:32:30.090522603Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Outside-the-factory run, as the closer (Lovelace, 01MAYMCAR58CQNAA4B2495WDG0) and the reviewer (Dijkstra, 01MAYPDVFRQRBY9GM9CRXS43X3) asked: passed. Run by Claude Code at Vince's request, on defiant as the vhodges account, not in a factory worker, in a scratch clone checked out at d3abbfaff, the branch tip (its code is that of 7ad2fd3d2, the reviewed commit). Each command ran through Devenv, where MANYHANDS_REQUIRE_SANDBOX=1 (devenv.nix), so a real-sandbox test that cannot start fails instead of skipping. No test skipped.

- `cargo test --all-features --locked --lib factory`: 268 passed, 0 failed, 1 ignored (1519.5 s). The ignored test is `factory::login_tests::sign_in_by_hand`, ignored by design and run by hand at a terminal.
- `cargo test --all-features --locked --bin manyhands-cli`: 418 passed, 0 failed.
- `cargo test --all-features --locked --test cli factory::`: 40 passed, 0 failed.
- All 13 other real-sandbox tests (those calling `sandbox_or_skip`) ran and passed: `check_tests::{a_weakened_sandbox_shows_its_hazards, the_harness_checks, the_sandbox_hides_the_host}`, `host_tests::{a_rate_limit_ends_the_run, a_run_and_its_stages, nothing_outlives_a_run, parent_killed_child, standard_input_child, the_design_checkpoint, the_home_is_rebuilt, the_login_reaches_the_harness}`, `login_tests::the_login_is_kept` and `end_to_end_tests::sandboxed::a_sandboxed_run_publishes`.

CI: run 52331851096 on 9c4dd0a5c passed; the commits after it touch only .manyhands/, which CI ignores. This comment merges main (8b419b2b5) into the branch; that merge is clean and brings no factory or CLI product code (only a test file, src/bin/manyhands-cli/human_collaboration_tests.rs). I will check its CI run before setting merge_approved.

For the closer: this branch conflicts with vh-ra8h5's (01MAQ890A7ZFTC6DTD80T9N9CJ) in src/factory/records.rs, records_tests.rs, store.rs and store_tests.rs, since both add a factory store migration. vh-ra8h5 is not approved (a real-sandbox test of its own fails), so this one merges first; vh-ra8h5 will need the conflict resolved after.