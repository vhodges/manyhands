---
id: 01MAQYATZ0RBQB42TM7SQ2G9EF
item_id: 01M6W5HFES1K2PPFB3NQ64B5TE
created_at: 2026-12-26T01:09:38.4514036Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review notes addressed (commit after fc05fbd); review_ready.

- Stale expectation: tests/cli_remote/conflicts.rs c4_conflicts_republish_busy_then_confirmed now expects the runnable . You were right that the SSH fixture starts in a worker: I ran the SSH filters here. My earlier claim was wrong.
- Cancel guidance: in a busy result, the  next line is now followed by  (render.rs action_line). The refused request's  stays first (its request.retry is still the first recovery action). Runnable lines now print IDs unquoted like the existing lines; only the repo path is quoted.
- Tests: render::tests::a_busy_result_names_its_holder_in_commands_that_run now checks the refused request's hint comes first and differs from the holder, and the cancel line is followed by the holder resend hint. The library test a_busy_result_names_the_request_and_operation_that_hold_the_reservation also asserts the first recovery action is the refused request's request.retry and is not the holder's. The busy-envelope-to-text boundary is the render unit test; still no non-SSH CLI path reaches a holder-caused busy (the binary connects over SSH before it reserves), and the SSH case c4_conflicts_republish_busy_then_confirmed covers the real envelope to text.

Results (MANYHANDS_REQUIRE_SANDBOX=0): fmt --check, clippy --all-targets --all-features -D warnings, check-toolchain.sh, check-cli-no-gpui.sh clean. e2e 5 ok. --bin manyhands-cli 417 ok (one run failed once under concurrent load with another cargo run, passed twice alone). --test cli recovery_tables:: 5, lifecycle:: 37, local_sync 60 ok. SSH: cli_remote c4_conflicts_ 10, interruption 46, _close 40, c5_polling_ 23 ok; mutation_remote a_resume_ 18, c5_cancel_ 99 ok. Earlier runs stand for the rest (--lib repository::mutation, factory::, mutation_contract, mutation_replay, mutation_confirmation, cli): only render.rs rendering and test files changed since.

Follow-up proposal: other  pseudo-actions (repo.inspect root=..., host.approve, operation.resume outside busy) are still not commands.

— implementer, Hopper