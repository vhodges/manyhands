---
id: 01MAVT9H9J2G4Y5ZBEWNTNDFJV
item_id: 01MA29EDX0RMGA1SNRSV9QQVM9
created_at: 2026-12-27T13:16:18.633338131Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Re-review of main...4b5bf55d0d4b746dc71055541cc19d67e6b6ebf8 against the ticket, the owner's option-A approval, AGENTS.md, prior findings and implementer's evidence. Read the complete implementation/test/skill diff, including checkpoint validation, first-publication evidence, missing-primary refusal, push reconciliation and mandatory history recording before classification. Changed no implementation files.

Findings: no remaining Blocking or Important findings. The corrected persisted-state test genuinely retains tracking_oid=None and primary_tracking_oid=None across restart, checks absent/equal Push reconciliation and verifies classification/reservation release. The added marker test connects the real publication-evidence read to the retry guard. The remaining production-orchestration/end-to-end recovery coverage is explicitly waived by Vince in comment 01MAVNB1MG1X98EFXPDXCQGDXE (2026-12-27T11:49:48Z); this closes the remaining coverage finding, not a claim that the waived path was tested. The fallible first-primary history record and pull-only terminal refusal address the earlier functional findings.

Reviewer checks on the current merged tree: `devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --lib repository::remote::sync::tests::a_published_marker_with_no_fetched_primary_reaches_push_evidence_only_for_a_recorded_intent -- --exact` — PASS (1 passed); the same command selecting `repository::remote::reservation::tests::a_verified_first_primary_publication_restarts_against_push_evidence_and_releases` — PASS (1 passed). These exact checks address the prior marker-ordering concern and the persisted checkpoint/reconciliation path after main's merge. No skipped tests in either selected run. Did not repeat the implementer's green static/area checks. The previously reported two c5_poll_ failures reproduced on main remain outside this change.

Result: review_passed. Next: the person checks the branch's latest CI before merge approval; the closer performs its required checks. Proposed follow-ups remain the waived separate-endpoint recovery journey and clearer unpublished reporting for the first empty-remote poll; no follow-up tickets filed.

— reviewer, Dijkstra