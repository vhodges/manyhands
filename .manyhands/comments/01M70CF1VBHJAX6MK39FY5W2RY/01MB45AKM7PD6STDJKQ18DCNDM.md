---
id: 01MB45AKM7PD6STDJKQ18DCNDM
item_id: 01M70CF1VBHJAX6MK39FY5W2RY
created_at: 2026-12-30T19:02:44.558691915Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Addressed the review's two Important findings.

1. Desktop guidance (acceptance): the L-2 detail words no longer tell the person to turn or resume checking. Each cause now reads "An interrupted check is holding this repository. It ends with the next operation on this repository, or <cause>." (`once checking is on`, `once checking is turned on`, `once checking resumes`, `at the next check`, `once what needs your attention is dealt with`). Changed: `detail` in src/desktop/model/polling/status.rs, the `Holding` doc comments in src/desktop/services/scheduler.rs, the design's L-2 row, and the tests that pin the words (`status_tests::status_detail_for_an_interrupted_check`, `repository_state_tests/tips.rs`). The `Holding` mechanism stays: the desktop's own row, in an ineligible repository, still holds until another operation reserves or the repository is eligible, so the words are true. K-22 is already removed from D6's known limits.
2. Test: `reservation_ends_the_poll_row_of_a_gone_holder_only` now reserves a Manual primary synchronization (as acceptance names), not a poll target: dead pid, paused repository -> row `interrupted`, no outcome, no attempt, sync gets `Reserved`; a live other-process row and this process's own row answer `PollYielding` and stay active. (A first attempt at this edit changed other poll tests' targets too and broke 9; reverted, only this test changed.)

Checks, through devenv with `MANYHANDS_REQUIRE_SANDBOX=0`: `cargo check --all-features --locked`, `cargo fmt --check`, `cargo clippy --all-targets --all-features --locked -- -D warnings`, check-toolchain.sh, check-cli-no-gpui.sh, desktop release clippy (`--features desktop --bin manyhands`): all green. `cargo test --locked --test e2e`: 5 passed. `--lib repository::remote::`: 544 passed, 0 failed. `--bin manyhands desktop::`: whole run had 5 failures in desktop::services::submissions/worker (`restart_moves_to_a_new_comment_id`, `retry_keeps_the_request_id`, `restart_forgets_the_old_comment_of_its_own_repository_only`, `giving_up_a_finished_record_reports_already_finished`, `submit_with_request_id_uses_the_given_id`), unrelated to this change and passing on rerun (`desktop::model`, `desktop::services::submissions` and those worker tests: 400 passed; submissions alone passed) - load flakes. Targets `remote_reservation`, `remote_observation`, `remote_polling`, `remote_synchronization`, `remote_merge_recovery`: all pass. SSH case filters (they ran here, no skips): `mutation_remote` `c5_poll_` 90, `c4_merging_` 26, `c4_republish_` 26, `c4_resume_` 17, `c5_lifecycle_tracking_` 14; `cli_remote` `c5_polling_` 23: all passed. Earlier run: `mutation_replay` green (unchanged since).

Next: review.

— implementer, Hamilton