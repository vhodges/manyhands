---
id: 01M9RZ7HD036NYTX0DQ4AR4JW6
item_id: 01M8PS0TPK4CSRECKJF9DSMD9J
created_at: 2026-12-14T00:28:51.41920023Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review-ready. Branch head 5dfd7749, main is an ancestor, `git merge-tree --write-tree HEAD main` is clean. No library code changed (only `src/desktop/view/lifecycle*`), so no SSH target applies.

What changed
- Production, no behavior change (ecc528ed, 354 lines moved): `LifecycleDialog::ended_model` decides what an ended run shows (steps and states, outcome lines, blockers, way-out guidance, the code line, offers and the buttons as `Btn` kinds). `ended` draws from it. `button_kinds` and `button_of` replace `ended_buttons`, `repair_buttons` keeps its signature over `repair_kinds`, `republish_buttons` became `republish_kind`. `Plan::ask` decides the Ask stage of a pull-request path, which `pull_request_ask` draws.
- Tests: `outcome_model_tests.rs` holds 9 tests that read the model with no frame drawn per row. `pull_request_outcomes` and `pull_request_failures` are now `pull_request_outcomes_drawn` and `pull_request_failures_drawn` in `outcome_canned_tests.rs`. `seen` reads one frame instead of about 30, and the replayed answers wait for Retry's own request by ID (`until_retried`) so no row depends on how fast an answer arrives.

Timing, each alone, debug, `--all-features`, exact names:
- `pull_request_outcomes` 337 s (the ticket's figure) -> `pull_request_outcomes_drawn` 19.4 s
- `pull_request_failures` 72 s -> `pull_request_failures_drawn` 14.0 s
- `outcome_model_tests` (9 tests) 3.5 s
Together 37 s against 409 s. Mutation check: switching off the Share button decision made `pull_request_outcomes_by_model` fail on F7-16, F7-22b and F7-39 in all three ways.

Where each row went (M = `outcome_model_tests::`, D = drawn in a window)
`pull_request_outcomes`
- Ask, 6 paths: all 6 in M `asks_say_their_lists` (a plain test, no window); D for the new branch, which also asserts no merge paths and no Git line.
- The ~55 rows of `pull_request_rows` (the cleanup rows included), each as A (preview held), B (reopened) and C (a resume's answer, rows with data), with a cleanup's "no cancellation" and cause checks: all in M `pull_request_outcomes_by_model`. D: F7-9 as A, B and C; F7-16, F7-20, F7-24, F7-38 (nothing written) and F7-45 (ticket's cleanup, with its cause checks) as A.
- 10 no-data `recovery_required` rows (F7-16a, F7-18, F7-23, F7-39a): all in M `stops_with_no_data_by_model`; D: F7-16a (held preview).
- F7-28, F7-34, F7-34a: all in M `a_prepare_with_no_preview_says_its_own_words`; D: F7-34 and F7-34a.
- Link box (Open page, Copy link, Copy branch name): D, unchanged.
`pull_request_failures`
- F7-5/F7-30, 6 stale paths: titles of all 6 in M `a_dialog_before_its_run_is_titled_by_its_path`; D for the close and the ticket cleanup, with the Prepare again click. Not drawn for the new branch, withdraw, promote and document cleanup: the flags (stale line, Prepare again, no Confirm, no NO_RECORD) are one phase body (`Phase::Stale` in `view.rs`), path-independent.
- F7-3/F7-4: the Ask title of a blocked and of a held dialog for all 6 paths is in the same M test. The cleanup blocker words are in M `a_blocker_is_worded_by_its_own_words`. D: withdraw blocked, cleanup (dirty and not done), direct blocked, direct closed ticket, direct held. Not drawn: withdraw's closed ticket and held, cleanup's held and its first two blocked rows, the blocked document: the same phase bodies, drawn for the direct path.
- F7-6, 2 stops (close, withdraw): M `a_stop_at_a_safe_point_names_the_completed_steps`.
- F7-7 replays: D for the promote and the cleanup. The withdraw's replay is not drawn: same Retry path as the promote's; its answer is a model row (F7-39b).
- F7-18a, 7 resumed stops: all 7 in M `a_resumed_stop_offers_its_conflict_or_host`; none drawn (C is drawn for F7-9).
- F7-18, 12 own-run stops: all 12 in M `the_stops_of_a_run_with_no_outcome_of_its_own`; D: the close stopped by a child's conflict.
- F7-29 Republish… opens its confirmation: D, unchanged.
The four narrowings above (stale flags, blocked/held bodies, replay of a withdraw, the resumed and own-run stops not drawn beyond one each) are where an assertion now rests on one drawn row of the same phase instead of one per path. Say if you want any of them drawn again; each costs about 1.3 s.

Checks run
- Static gates, whole tree: `cargo check --all-features --locked`, `cargo fmt --check`, `cargo clippy --all-targets --all-features --locked -- -D warnings`, and `check` and `clippy -- -D warnings` with `--features desktop` alone: all clean.
- `cargo test --all-features --locked --bin manyhands` (every desktop test, 33 min, run once at 5dfd7749's parent plus the two later test-only commits): 2104 passed, 4 failed, all in `desktop::services::scheduler::` (`attention_answer_tests::check_now_failure_becomes_attention`, `attention_tests::unlock_after_cancelled_prompt`, `entity_tests::the_stored_outcome_and_shared_copy_are_kept`, `loop_tests::user_job_waits_for_retirement`). They passed when rerun alone by exact name (4 passed in 13 s): timing under the full run's load, not this change. The sandbox-tier tests were run with `MANYHANDS_REQUIRE_SANDBOX=0`; none of this change's tests need a sandbox.
- After that run, only `outcome_model_tests.rs` changed (one more model test, a clippy fix): its 9 tests were run again by name and pass.
- Not run: the library and the integration targets (no library or `tests/` change), the SSH targets (no path of the Development table).

Proposed follow-up, not done: `Shell::present`, `label` and `rows` draw a whole frame (about 50 ms) per query; a batch reader like `seen` in the harness would speed up every other window test the same way.

— implementer, implementer, Hopper