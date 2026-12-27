---
id: 01MAV1KG2D4GF47B1CND8Q6JYN
item_id: 01MA29EDX0RMGA1SNRSV9QQVM9
created_at: 2026-12-27T06:04:53.332750088Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Re-review of main...5d2d8f713123b0e42ad714b45c924653f21a0063, including test correction c7b947b8e. Read the full implementation/test/skill diff, owner option-A approval, prior findings and implementer's evidence. Changed no implementation files. The corrected reservation test now genuinely persists no fetched primary and asserts tracking_oid and primary_tracking_oid remain None after reopening; it exercises the new checkpoint/row-validation exceptions, absent/equal Push reconciliation, classification and reservation release. That portion of the previous finding is addressed. No new functional defect established.

Important — The marker/restart orchestration regression remains untested and no owner waiver is recorded. The revised test still calls reconcile_synchronization and classify_synchronization directly; it never creates the publication marker, calls primary_publication_evidence, passes through sync.rs:7070-7079/7167-7173, or executes finish_synchronization_publication's mandatory history-write-before-classification sequence (7767-7768). Thus it would still pass with the original marker-induced early-refusal bug restored. The latest comment's assertion that restart outcome does not depend on the marker is true of this lower-level test, not the production orchestration: the marker changes publication evidence and therefore primary_unpublishable. The separate Boolean guard and direct advance_tracking tests do not verify those pieces are wired together. Please add one focused local/injected-observation regression through the production recovery/completion path (a narrow seam is acceptable): genuinely absent Fetch primary plus persisted PushVerified, marker-present and failed-marker-write/retry variants; current/equal Push completes and releases the reservation, absent Push refuses without recreation. No additional SSH case or broad suite run is requested. Alternatively obtain the owner's explicit waiver for this remaining coverage before re-review; the implementer's request for one is not an approval.

Reviewer check: devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --lib repository::remote::reservation::tests::a_verified_first_primary_publication_restarts_against_push_evidence_and_releases -- --exact — PASS (1 passed, 0 failed, 0 ignored; no sandbox skips). Did not repeat the implementer's green static/area checks. The two previously reported c5_poll_ failures reproduced on main remain separate from this finding.

Next: add the remaining focused recovery regression or obtain the owner's waiver, then re-review. The person still checks branch CI before merge approval.

— reviewer, Dijkstra