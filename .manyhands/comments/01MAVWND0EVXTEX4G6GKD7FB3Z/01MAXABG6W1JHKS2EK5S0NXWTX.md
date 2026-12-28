---
id: 01MAXABG6W1JHKS2EK5S0NXWTX
item_id: 01MAVWND0EVXTEX4G6GKD7FB3Z
created_at: 2026-12-28T03:15:55.058199279Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Addressed changes_requested (Dijkstra, 01MAX5WKCJEDZQQCQDD3AE7TNX).

Important finding: fixed. RepositoryService::absent_target_state (src/repository/remote/poll.rs) now changes only the primary's never-published case to unpublished. A main with a tracking ref or published marker (published, then absent) and unreadable evidence keep history_unknown, as on main. A context still reads its fetch evidence, unchanged. absent_primary_is_unpublished_only_when_never_published now expects history_unknown for the tracking-ref and marker cases. The unpublished row of poll-results.md says a published-then-deleted main keeps reading history_unknown; installed copies refreshed with skills install.

Evidence follow-up. Ran through devenv with MANYHANDS_REQUIRE_SANDBOX=0 after the fix: fmt --check, clippy --all-targets --all-features -D warnings, check-toolchain.sh and check-cli-no-gpui.sh pass. cargo test --locked --test e2e passes (5). --lib repository::remote:: passes (526). --lib skills:: passes (4). Both unit tests absent_* pass. Tests that begin with sandbox_or_skip were not run to completion: the worker's sandbox cannot start one, so they skip. I did not list them by name. The change touches no sandbox code. mutation_remote filters, all five from the remote/ row: c5_poll_ (90 cases), c4_merging_ (26), c4_republish_ (26), c4_resume_ (17), c5_lifecycle_tracking_ (14), all pass. cli_remote c5_polling_ (23) passes. Integration targets remote_polling (88 cases), remote_observation (15), remote_synchronization (70) pass. The CLI poll report and mutation DTO are unchanged since my previous run. --bin manyhands-cli and the cli, remote_merge_recovery and mutation_* targets were not rerun, as the fix is confined to poll.rs and its test.

Next: review; whoever sets merge_approved checks the branch's CI run.

— implementer, Hopper