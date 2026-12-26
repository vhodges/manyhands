---
id: 01MASED8CAYNXWP0S2JNS08GBZ
item_id: 01MA4DFZGECDNYK22M05QARWG2
created_at: 2026-12-26T15:10:03.027163929Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Fixed and ready for review (commit `fix: wait on conditions in six desktop tests that failed under load`).

Cause, found by running `--bin manyhands desktop:: --test-threads 32` (about 36 minutes, which fails the same tests the nightly retries) and then `desktop::services::scheduler` alone with 32 threads (about 3 minutes, which reproduced the scheduler ones). Each test assumed a moment the load moves:

- `user_job_waits_for_retirement`: read `jobs_seen` as soon as the request showed running; the worker records the job a moment later (`before - 1` underflowed). Now waits at the job's gate (`wait_reached`). A busy answer also makes the backend see a job once per try, so the order check collapses repeated `IndexRefresh`.
- `unlock_after_cancelled_prompt`: counted asks (`asked().len() == 2`); each busy retry of a PollOnce asks again, so the count skipped past 2 and the wait ran its 180 s. It now waits for the request to end and checks that every ask was `Cancelled`, and sends the second Check now only once the worker is idle.
- `check_now_failure_becomes_attention`, `the_stored_outcome_and_shared_copy_are_kept`: the fake poll stores no deadline, so a policy read that lands late makes the repository due again and polls it (phase `Queued`, one extra call). New `World::rest` waits for the launch polls to be applied and no read in flight, then pauses polling, as `idle` in loop_tests already did. `the_stored_...` also makes its extra repository before any read is out (a repository made while a read holds the lock answered busy) and waits for the read's landing, not `!failed`.
- `polling_keyboard`: its 30 s bound was shorter than the harness's wait; now `WAIT`. It also waits at rest after Configure and Resume, and for the switch to read off after Pause, since Space pressed on a stale switch pauses again.
- `edit_the_mode_key_save_and_done_by_keyboard_alone`: I could not make it fail in 4 full parallel runs, so I changed nothing in it; its waits are bounded by `WAIT`. It passed in all of them. Its retry entry is removed with the rest; if it flakes again, the failure message is needed.
- New `#[cfg(test)] Scheduler::is_reading` for the waits. `.config/nextest.toml`: the six-test retry entry is gone.

Evidence (all via `devenv shell`, `MANYHANDS_REQUIRE_SANDBOX=0`):
- Desktop binary, 32 threads, `desktop::`: run 1 (before the fix) failed 4 of the six; run 2 (partial fixes) failed 4 scheduler tests; run 3 failed only `polling_keyboard` (switch wait) plus 3 `submissions::tests`; run 4 passed all six (7 `submissions::tests` failed); after the last change (`at_rest` in `polling_keyboard`) `desktop::services::scheduler` plus `desktop::view::keyboard_tests` at 32 threads: 144 passed, twice for the scheduler module alone (82 passed each).
- `cargo nextest run --profile regression --all-features --locked -E '<the six>'`: 6 passed.
- `cargo fmt --check`, `cargo check --all-features --locked`, `cargo clippy --all-targets --all-features --locked -- -D warnings`, `scripts/check-toolchain.sh`, `scripts/check-cli-no-gpui.sh`, the desktop release clippy (`--features desktop --bin manyhands`): all clean. `cargo test --locked --test e2e`: 5 passed. `nextest list --profile regression` and `show-config test-groups`: both succeed.
- Not run: a whole regression run (AGENTS.md: once nightly); the six under nextest's `regression` profile in a whole run is the owner's check, as the ticket says.

Proposed follow-ups (not done, out of scope): the `desktop::services::submissions::tests` (`restart_moves_to_a_new_comment_id`, `retry_keeps_the_request_id`, `restart_forgets_the_old_comment_of_its_own_repository_only`, `a_second_submit_while_posting_is_refused` and others) fail with `no end in 10s` (`submissions_tests.rs:100`) in the 32-thread full desktop run: a 10 s bound under load, the same class. They are not in the retry list. Also, `polling_keyboard` failed once in the third full run with the switch never turning off (until the `at_rest` change); I did not see it again but could run only about 3 full runs afterwards, so the nightly is the check.

— implementer, Hamilton