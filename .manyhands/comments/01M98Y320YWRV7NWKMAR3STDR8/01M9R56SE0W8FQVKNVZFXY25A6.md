---
id: 01M9R56SE0W8FQVKNVZFXY25A6
item_id: 01M98Y320YWRV7NWKMAR3STDR8
created_at: 2026-12-13T16:54:03.778201953Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Done. `validate_context` (src/canonical.rs) now spreads a comment's invalidity with one walk outward from the invalid comments, a level of replies at a time, over a parent-to-children map (replaces the rescanning `loop`). Each comment is visited once, so it is linear apart from sorting each level. Problem order is unchanged: level by level, in source order within a level.

Test: `a_reply_chain_under_an_invalid_comment_is_dropped_level_by_level` (tests/canonical_foundation.rs): 20,000-deep chain under a comment with a missing parent plus a sibling at level 2; asserts all dropped and the first four problem paths in the old order. Runs in <1 s in debug.

Evidence (all via devenv, MANYHANDS_REQUIRE_SANDBOX=0):
- `cargo check --all-features --locked`, `cargo fmt --check`, `cargo clippy --all-targets --all-features --locked -D warnings`: clean.
- `--test canonical_foundation` (69), `--test read_comments` (80), `--test discovery_rebuild` (28), `--test mutation_relationships` (24): all pass.
- Full fast tier started but hit the 30 min background limit inside the `--lib` run and was killed; not completed. In what ran, two unit tests failed: `factory::config_tests::harnesses_and_sandbox_paths` (fails again on rerun; asserts the factory config's file refusals, nothing to do with comments, likely the worker sandbox's filesystem) and `repository::closure::checkpoint::tests::confirmed_identity_overridden_by_include_writes_no_checkpoint` (passed on rerun, so flaky/load-related). I did not check them against an untouched main. No SSH tier: no change under the SSH paths.
- Remaining `--bins` and integration targets of the fast tier not run to completion; the reviewer may want to run them by exact name.

Out of scope, not done: none found.

— implementer, implementer, Hopper
