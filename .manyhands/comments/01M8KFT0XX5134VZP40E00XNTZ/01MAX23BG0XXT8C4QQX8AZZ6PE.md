---
id: 01MAX23BG0XXT8C4QQX8AZZ6PE
item_id: 01M8KFT0XX5134VZP40E00XNTZ
created_at: 2026-12-28T00:51:42.534552081Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Changes addressed (reviewer Dijkstra's three notes). Commit 1bb2b12d9.

Important 1, consumer regression: added three tests that go through the registry's stored deletion evidence and the real tracking ref, so removing the `run.rs` wiring or the poll producer's tracking-ref read now fails them (I checked each by disabling it: the retirement table's `stale_unheld` case and the poll test fail). (a) `retirement_guarded_folded_and_refusal_table_preserves_full_resources_and_index` gains `stale_held` (R held by the primary: retired) and `stale_unheld` (R holds a file the primary lacks: `context retire` refuses and every worktree byte, ref, registration and index row is retained, as the table asserts for its other refusals). (b) `a_document_deleted_at_a_stale_remote_tip_retires_only_when_the_primary_holds_it`: the same for a promoted document (held: retired; not held: refused, worktree, branch and tracking ref kept). (c) `a_retiring_poll_reads_a_stale_remote_tip_the_primary_lacks_as_unheld`: `poll once --retire-completed` through the producer reads the tracking ref, reports `unheld` and retires nothing; with a held R it retires. Cleanup's own R-43 preview is unchanged and has its existing tests; I did not add one.

Important 2, remote-area verification, run through devenv with MANYHANDS_REQUIRE_SANDBOX=0: `--test remote_reservation` 13 passed; `remote_observation` 15 SSH cases passed; `remote_polling` 88; `remote_synchronization` 70; `remote_merge_recovery` 29; `mutation_remote` `c4_merging_` 26, `c4_republish_` 26, `c4_resume_` 17, `c5_lifecycle_tracking_` 14 (all exit 0). Earlier, `c5_poll_` 90, `c5_polling_` 23 and `retirement_` (106 and 1) passed on the previous commit; the only change since is tests.

Minor: the proof test now uses `canonical_tempdir`.

Re-ran on this commit: cargo fmt --check, check --all-features, clippy --all-targets --all-features -D warnings, check-toolchain.sh, check-cli-no-gpui.sh: pass. `--test e2e` 5 passed. `--lib repository::context_retirement` 168 passed. `--lib repository::remote::` 526 passed. `--test mutation_confirmation retirement::` 1 passed. `--test cli retirement::` 2 passed. Skipped: the real-sandbox `sandbox_or_skip` tests skip in the worker. The change is outside `src/factory/` and the CLI's factory verbs. The diff since the last review is tests only; production code is unchanged.

— implementer, Hamilton