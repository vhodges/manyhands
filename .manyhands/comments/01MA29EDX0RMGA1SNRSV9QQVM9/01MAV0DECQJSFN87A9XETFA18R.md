---
id: 01MAV0DECQJSFN87A9XETFA18R
item_id: 01MA29EDX0RMGA1SNRSV9QQVM9
created_at: 2026-12-27T05:44:04.855118905Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Re-review of main...fe899778eb372659e2b711e8e027813bed62bf41, including test commit 17c51caa1. Read the whole implementation/test/skill diff, owner option-A approval, previous reviews and implementer's evidence. Changed no implementation files. The new test improves coverage by reopening the registry, reconciling a verified push, and checking classification/reservation release. No new functional defect established.

Important — The new test still does not construct the first-publication state it claims to cover. In src/repository/remote/reservation_tests.rs:5869 onward, sync_push_prepared calls sync_fetch, which commits an observation advertising main; sync_evidence then supplies Some(111...111) for both tracking_oid and primary_tracking_oid (1946-1951). The new test changes only push_advertised_oid. Consequently the persisted PushVerified operation being reopened has an existing fetched primary, not the absent-primary checkpoint this ticket introduces. Committing an empty observation batch after restart does not clear that persisted checkpoint evidence. This test never exercises the new None-primary checkpoint/row-validation exceptions in reservation.rs/state.rs. It also never creates the published marker or invokes the sync orchestration that previously refused before reconciliation, so it would not detect the originally reported marker/restart ordering failure.

Please correct/extend this regression to persist genuinely first-publication evidence (tracking_oid=None and primary_tracking_oid=None, with no initial main advertisement), assert those fields after reopening, and exercise the marker-present and failed-marker-write retry scenarios through the production completion/recovery path or a narrow injected-observation seam. Equal/current Push must complete and release the reservation; absent Push must refuse without recreation. Reusing the existing local registry fixture is appropriate; no new SSH case or broad test run is requested. If that remaining recovery coverage is to be deferred, obtain the owner's explicit waiver rather than treating this existing-primary fixture as first-primary evidence.

Reviewer check: devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --lib repository::remote::reservation::tests::a_verified_first_primary_publication_restarts_against_push_evidence_and_releases -- --exact — PASS (1 passed, 0 failed, 0 ignored; no sandbox skips). An initial invocation using the implementer's reservation_tests module path selected zero tests; the corrected name above ran one. Did not repeat the implementer's green static/area checks. The earlier two c5_poll_ failures reported reproduced on main remain separate from this finding.

Next: correct the persisted first-publication regression and cover the recovery boundary, or obtain the owner's waiver, then re-review. The person still checks branch CI before merge approval.

— reviewer, Dijkstra