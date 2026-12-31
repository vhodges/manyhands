---
id: 01MB57TC8XM2M14WHWFKQWX5JJ
item_id: 01M7TEA2RX5YWTAGEG4AQ2MFGY
created_at: 2026-12-31T05:05:36.3696991Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review finding addressed (ownership lifetime). The lock a call holds on its row is now released when the repository lease the call held is let go: `RepositoryLease`'s Drop (src/repository/coordination.rs) calls `recovery::release_call_rows()` before it unlocks. That is the return-and-unwind-safe lifetime at every entry point alike: a direct domain call such as `save_ticket`/`save_document` that returns an error or an `IndexPending` with a pending row, or unwinds into a caller that catches it, ends its work under the row when its lease goes, with the thread alive. The release in `called` stays as a backstop. Another call's handle is untouched: `release_call_rows` only clears this thread's own locks, and a row another call holds is never taken. Limit, said plainly: the release is thread-wide, so a second lease dropped on the same thread while an outer call still works (a nested lease of another repository) ends that outer row's work early; the failure direction is the lease reason, not a wrong name.

Tests. New `tests/local_authoring.rs::a_direct_call_that_returned_leaving_a_pending_row_is_not_named_for_a_rowless_lease`: a direct `save_document` returns `IndexPending` (BeforeIndexTransactionCommit), its row is put in `created` naming a live pid, the thread lives on, a peer meets a rowless lease at once (lease wait zero): `RepositoryBusy`, no blocker, reason `repository_lease`. I checked it fails without the Drop change (the peer names the returned row, after a 5 s wait) and passes with it. New `recovery::call_lock_tests::a_row_is_not_at_work_once_the_lease_its_call_held_is_let_go` (return and caught unwind, with a real lease).

Checks (devenv, MANYHANDS_REQUIRE_SANDBOX=0; no sandbox test in these areas, none skipped by name). Static gates green: fmt --check, check --all-features, clippy --all-targets --all-features -D warnings, check-toolchain.sh, check-cli-no-gpui.sh. `--test e2e`: 5 passed. `--lib repository::`: 2278 passed. Targets: local_authoring 150, mutation_contract 54, mutation_replay 440, mutation_confirmation 194, mutation_relationships 28, read_status 31, read_boundary 20, read_contract 76 (as listed in order of the run), journal_rejection 26, cli 564: all passed. Not rerun: the SSH filters, `--bin manyhands-cli`, comment_publication, ticket_closure and document_promotion of the earlier run: this change touches only the lease's Drop and tests, and nothing there reads them; the last run's results stand. No src/factory change, so no outside-the-factory run. Merge-tree and fetch not possible here.

— implementer, Hopper