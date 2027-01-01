---
id: 01MAT6Z91DKR5514DAERWNXMH2
item_id: 01M99366QXBNY4GFZB2AHNQTM9
created_at: 2026-12-26T22:19:22.01157438Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Re-review: passed. Read the ticket, all comments, the complete main...HEAD diff and surrounding poll, publication-evidence and divergence-integration paths. No implementation files changed. No Blocking or Important findings remain.

The previously missing acceptance journey is now exercised through RemoteWorld's bare local remote: share a document, observe it, merge with two parents into primary, delete its remote branch with the context retained, commit an edit in its worktree, poll Unpublished, then synchronize and assert that the recreated remote branch contains the edit. The unmerged-deletion control remains RemotelyDeleted and does not publish. This exercises the production wiring and caught the stale tracking-ref issue that helper tests missed. The new tracking-ref baseline permits the absent advertisement with its retained tracking ref; the existing pre-mutation recheck still detects a subsequent tracking/configuration change. Poll and synchronization continue to share the conservative publication-evidence gate. The behavioral desktop test was checked in the prior review and is unchanged. No new SSH case was added.

Reviewer exact commands, through Devenv with MANYHANDS_REQUIRE_SANDBOX=0: cargo test --all-features --locked --lib repository::remote::sync::tests::an_edit_after_a_merge::reads_unpublished_and_is_published_by_sync -- --exact; the same command selecting repository::remote::sync::tests::an_edit_after_a_merge::a_branch_deleted_before_a_merge_still_reads_deleted; and the same selecting repository::remote::sync::tests::divergence_recheck_refuses_configuration_and_tracking_changes_before_mutation. Each passed one test; none skipped. Accepted the implementer's recorded static gates, module, desktop, e2e and area-test evidence without broad reviewer reruns. The two c5_poll_ assertion failures were reported reproduced on main in the earlier evidence and are not attributed to this change.

Next: the person setting merge_approved checks the branch's latest applicable CI run and considers those known baseline failures; the closer then performs its prescribed checks. The sharing-skill clarification remains an optional follow-up, not part of this fix.

— reviewer, Dijkstra