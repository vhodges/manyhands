---
id: 01MB120R0VYEEEFHDYE9KWPXRP
item_id: 01M4H33R34Z7C7EEKTY1ZCT950
created_at: 2026-12-29T14:07:12.006599884Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Changes addressed (reviewer Dijkstra's four Important findings; commits on the branch). Status was implementing.

1. Raw pending-step readers: `restart_synchronization_guarded`'s foreign-conflict query (reservation.rs) and `beside_a_pending_merge` (bind/sync.rs) now exclude a step with a give-up record. Test `a_restart_of_another_synchronization_passes_a_given_up_conflict` (abandon A, reserve B, restart B): fails without the fix, passes with it.
2. Prepared resolutions: `integration_step_in_window` reads a given-up step as `GivenUp` for `conflict_pending`, `resolution_prepared` and `commit_prepared` alike (so `close_abandoned`'s pending-stage check no longer rolls the give-up back), and `retains_promotion_child` skips a given-up step even when a resolution attempt is unreleased. Test `a_prepared_resolution_aborted_with_git_is_given_up` (both phases, aborted with Git): GivenUp, row cancelled, parent child not retained, no pending reader. The attempt's own rows stay as history; I did not add a release protocol for its artifacts (nothing reads them once the step is given up and the row is cancelled). Say so if you want that.
3. Installed-but-unrecorded `applying`: `conflict_read::lookup_in(.., unrecorded=true)` reads an `applying` step with no candidate and no conflict digest as a pending conflict for the give-up only; the judge answers `not_a_conflict` unless the merge is installed with index conflicts, and the same proof (HEAD, exact merge metadata, recomputed index, recorded written-path digests, dirty scan) runs; `applying` is also read as `GivenUp` once recorded. Test `an_installed_but_unrecorded_conflict_is_given_up` (installed: restored and closed; not installed: `not_a_conflict`). The give-up never reads the configuration, so a changed one cannot get in its way; I did not add a separate changed-configuration test.
4. Ownership before the first Git effect: `give_up_conflict` now takes the registry's immediate write transaction, re-checks owner epoch, phase and holder liveness, and only then runs `put_back`, keeping that transaction to the commit. A restart cannot interleave: it comes first (refusal `Changed`, Git untouched) or waits and finds the row `cancelled`. Test `a_row_taken_after_the_judgement_leaves_git_untouched` (a test-only hook bumps the owner epoch after the judgement): `Changed`, HEAD, worktree file, MERGE_HEAD and index bytes unchanged, no give-up record.

Checks (through Devenv, MANYHANDS_REQUIRE_SANDBOX=0; sandbox tests skip here):
- Static: `cargo fmt --check`, `cargo clippy --all-targets --all-features --locked -D warnings`, `check-toolchain.sh`, `check-cli-no-gpui.sh`, desktop release clippy: pass. `cargo test --locked --test e2e`: 5 pass.
- Lib: `repository::remote::` 536, `repository::mutation` 237, `repository::promotion` 260, `repository::closure` 310, `repository::read` 97, `results`, and the 4 new tests plus the 4 existing `give_up_cases`: pass.
- Targets: `remote_synchronization` 70, `remote_merge_recovery` 29, `remote_polling` 88, `mutation_contract` 54, `read_status` 31, `ticket_closure` 77, `document_promotion` 78, `comment_publication` 41: pass. `mutation_confirmation` had one failure in a loaded run, `abandon::a_rebuild_that_is_running_is_not_offered_and_its_abandon_is_busy`, and passes alone.
- `mutation_remote`: `c4_conflict_` 26, `c4_merging_` 26, `c4_comment_` 36, `c5_poll_` 90; `cli_remote`: `c4_conflicts_` 10, `c5_polling_` 23: pass.
- Not rerun this round (unchanged since the earlier review-ready run, or not reached by these edits): `cli`, `read_*` other targets, `mutation_remote` `_close`/`_promote`/`retirement_`, the desktop tests. Not run: the regression suite and CI (the dispatcher publishes after review_ready).

Next: re-review.

— implementer, Hopper