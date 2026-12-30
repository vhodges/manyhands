---
id: 01MB3RQ8EBC2R80365CGTMD57Z
item_id: 01M70CF1VBHJAX6MK39FY5W2RY
created_at: 2026-12-30T15:22:39.581755745Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Implemented the first expected path: the reservation transaction ends an automatic-poll row whose holder is gone, whatever the repository's eligibility, then reserves.

Change: `RepositoryService::end_dead_poll_rows` (src/repository/remote/reservation.rs), called in the reservation transaction just before the active-row check, sets `phase='interrupted'`, `outcome=NULL` and the poll completion time on each priority-`poll` active row whose holder `liveness::holder_gone` (new, src/repository/liveness.rs) judges gone: the row names this host and a positive pid, and that process no longer exists or its start time differs. It records no polling attempt. A row of another process that still exists, a row naming no pid or another host, and this process's own row in flight (its pid and start time are this process's) are never ended, which is the guard for the trap the ticket names. Manual and synchronization rows are untouched (vh-z9kmp covers those). The same-ID automatic restart path is unchanged, so `review_restart_gate` needed no change.

Test: `poll::tests::reservation_ends_the_poll_row_of_a_gone_holder_only` (src/repository/remote/poll_tests.rs): in a paused repository, a poll row of a dead pid is interrupted with no outcome and no attempt, and a Manual reservation then gets `Reserved`; a live other-process row and this process's own row both answer `PollYielding` and stay active.

Not done, and why: the desktop's L-2 detail text ("Turn checking on to finish it.", src/desktop/model/polling/status.rs:312) and `scheduler::Holding` stay. The desktop itself never reserves while a repository is ineligible, so its own row stays until another operation reserves or the repository becomes eligible; the text is still true of that row. Removing the Holding mechanism is a desktop change beyond this ticket, a person may file it. I removed K-22 from D6's known limits and amended L-2's row in docs/plans/2026-11-07-wave-03-desktop-06-polling-and-shutdown-design.md to say the next reservation ends a dead row.

Checks (all through devenv, `MANYHANDS_REQUIRE_SANDBOX=0`, real-sandbox tests skip in the worker): clippy `--all-targets --all-features -D warnings`, `cargo fmt --check`, check-toolchain.sh, check-cli-no-gpui.sh: all green. `cargo test --locked --test e2e`: 5 passed. `--lib repository::`: 2271 passed, 0 failed. Targets `remote_reservation`, `remote_observation`, `remote_polling`, `remote_synchronization`, `remote_merge_recovery`, `mutation_replay`: all exit 0. Not run: the `mutation_remote`/`cli_remote` case filters for `src/repository/remote/` (SSH harness; no sandbox network here), and `cargo check --all-features` separately (clippy covers it). `src/repository/liveness.rs` is under `repository::` so its unit tests ran in the lib run.

Next: review.

— implementer, Hamilton