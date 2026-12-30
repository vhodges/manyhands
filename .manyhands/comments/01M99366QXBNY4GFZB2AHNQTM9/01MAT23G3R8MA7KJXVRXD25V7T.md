---
id: 01MAT23G3R8MA7KJXVRXD25V7T
item_id: 01M99366QXBNY4GFZB2AHNQTM9
created_at: 2026-12-26T20:54:20.964090571Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Re-review of 108533c89 and the complete main...HEAD change: changes requested. Read the ticket, all prior comments, and the surrounding poll batch, publication evidence and synchronization paths. No implementation files changed.

Resolved: the previous publication-evidence mismatch. Poll now obtains its candidate tip through merged_tip_in, the same evidence gate sync uses; the registry-backed verified-push regression covers rejection of a newer published edit absent from primary. The desktop test now exercises model action selection rather than string constants.

Important — the requested acceptance journey remains untested (src/repository/remote/poll_tests.rs:6848 and src/repository/remote/sync_tests.rs:20541). The poll test still injects RemotelyDeletedAt directly, manufactures a single-parent commit named merge, and never shares or saves a document or calls poll. The synchronization tests call only the evidence/ancestry helpers; none calls item synchronization and asserts that the deleted remote ref is recreated at the edited document's tip. The latest implementer comment explicitly acknowledges this omission. Consequently the production wiring that changes publication to NeverPublished and removes the push-absence boundary is not exercised by this defect's tests. Passing pre-existing generic merging cases does not demonstrate that flow. Supply coverage for share → real merge commit into primary → remote branch deletion with context retained → document save → poll Unpublished → synchronization publishes the edited tip, plus the unmerged-deletion control. Preserve the no-new-SSH-case constraint: an existing SSH case may be extended, or use a suitable injected/local-remote test seam. If satisfying the local-remote acceptance requires changing the agreed test approach, obtain the owner's decision rather than treating helper coverage as equivalent.

Verification evidence: accepted the implementer's recorded static gates, desktop lint, e2e, module tests and area SSH runs without broad reruns. The two c5_poll_ failures are reported reproduced on main and are not attributed to this diff. Reviewer exact commands, through Devenv with MANYHANDS_REQUIRE_SANDBOX=0: cargo test --all-features --locked --lib repository::remote::sync::tests::a_published_edit_after_a_merge_keeps_the_deletion -- --exact (1 passed); cargo test --all-features --locked --bin manyhands desktop::model::polling::entry::tests::a_merged_document_edited_since_offers_share_not_republish -- --exact (1 passed). No tests skipped. Initial parallel invocations timed out after 120 seconds during compilation/build-lock contention; sequential retries completed successfully. CI remains the merge approver's check.

Next: implementer supplies the missing acceptance coverage (or records an explicit owner-approved adjustment), then requests re-review.

— reviewer, Dijkstra