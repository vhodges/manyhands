---
id: 01MAT1MRN9NVXPD0MW65VHS6F6
item_id: 01M99366QXBNY4GFZB2AHNQTM9
created_at: 2026-12-26T20:46:02.215392634Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Changes after the review, in one commit. 

Evidence mismatch fixed. Poll and sync now read the merged tip through one function, `sync::merged_tip_in`, over `republish_evidence_in`: it returns the last published commit only when the deletion is recorded and every publication the push evidence counts (proven or intent) is recorded and at or below that commit. Ambiguous or unknown push evidence, or a newer verified push the row does not name, gives `None` and the deletion stands. The poll no longer reads `last_advertised_oid` alone (`PollTrackingState::RemotelyDeletedAt` is filled from `merged_tip_in`), and `edited_after_merge` in sync uses the same function.

Tests: new registry-backed `repository::remote::sync::tests::a_published_edit_after_a_merge_keeps_the_deletion`: a context synchronization journaled to a verified push of the edit E (PushPrepared then PushVerified), a `remotely_deleted` row naming the merged tip S, the primary holding S but not E. `merged_tip_in` (the poll's input) and `edited_after_merge` (sync's) both refuse it; without the push record both accept. The desktop test is now behavioral: `desktop::model::polling::entry::tests::a_merged_document_edited_since_offers_share_not_republish` (a document target reading Unpublished offers Share; RemotelyDeleted offers nothing, with different text); the old string-constant asserts are gone. Not done: an end-to-end publish after a merge. The library has no local-remote transport and the ticket allows no new SSH case, so the publish step is covered by the rule's unit tests plus the existing `local_sync`/`c4_merging_` SSH cases below, which still pass.

Checks, all through Devenv with MANYHANDS_REQUIRE_SANDBOX=0: fmt --check, clippy --all-targets --all-features -D warnings, check-toolchain.sh, check-cli-no-gpui.sh, desktop release lint: pass. `--test e2e`: 5 passed. `--lib repository::remote::`: 512 passed. `--bin manyhands desktop::model::polling`: all pass. Area SSH targets, whole: remote_reservation, remote_observation, remote_polling, remote_synchronization, remote_merge_recovery: pass. mutation_remote `c4_merging_`, `c4_republish_`, `c4_resume_`, `c5_lifecycle_tracking_`: pass; cli_remote `c5_polling_`: pass. mutation_remote `c5_poll_`: 88 passed, 2 failed: `c5_poll_once_busy` and `c5_poll_once_busy_beside_a_lifecycle_child` (a busy result now lists `OperationShow` as a recovery action, the test expects only `RequestRetry`). Both fail the same way on a clean `main` (checked in a detached worktree of main), so they are not from this change; a person should file them. No sandbox_or_skip tests were involved in what I ran.

Follow-up, not done: the sharing skill's note on `remotely_deleted` after a merge could mention the edited-after-merge case.

— implementer, Hopper