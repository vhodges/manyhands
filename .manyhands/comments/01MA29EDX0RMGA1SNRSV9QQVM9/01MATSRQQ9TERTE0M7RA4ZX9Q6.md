---
id: 01MATSRQQ9TERTE0M7RA4ZX9Q6
item_id: 01MA29EDX0RMGA1SNRSV9QQVM9
created_at: 2026-12-27T03:47:53.262509339Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Re-review of main...4830b7bdcf2007c7c8a10cea6e3ae0f1cc6a34bc, including fix 7434e36d4. Read the complete code/test/skill diff, prior review, owner approval and implementer's verification evidence. Changed no implementation files. The pull-only missing-primary refusal now reaches ended_if_unresolved with keep=false and releases the operation. The new publication marker prevents a fresh synchronization from recreating the primary after a separate-endpoint publication.

Important — The marker introduces an unrecoverable first-publication checkpoint window with separate Fetch/Push endpoints. finish_synchronization_publication writes the marker at sync.rs:7751, then separately calls classify_synchronization at 7752. A process stop (or classification error) between those steps leaves a PushVerified operation with no completed authority and a persisted marker. On resume, Fetch still has no primary, primary_publication_evidence returns ObservedPublished from the marker, and the guard at 7067-7073 returns PrimaryMissing before reaching the existing verified-push reconciliation at 7127-7260. Because evidence.push_oid is present, keep=true, so ended_if_unresolved deliberately leaves the operation and reservation in place. Every resume follows that same path, although Push still holds the successfully published commit; later syncs remain busy. This is a code-path finding, not a runtime reproduction. Allow an existing push intent/verified publication to reconcile against fresh Push evidence before interpreting the marker as grounds to reject a new publication, without permitting recreation of a deleted primary. Add a unit regression that reconstructs the persisted marker plus unclassified PushVerified state and verifies resume completes/releases the reservation (and still refuses a genuinely deleted Push primary). The existing marker test only creates a ref and tests its classification, so it cannot catch this ordering failure.

Reviewer checks: devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --lib repository::remote::sync::tests::a_published_primary_is_remembered_whatever_the_endpoints -- --exact — PASS (1 test); the same command selecting repository::remote::sync::tests::only_a_direct_never_published_primary_goes_on_without_a_remote_primary — PASS (1 test). No sandbox skips in these selected tests. An initial invocation used the wrong sync_tests module path and selected zero tests; the corrected exact names above each ran one. Did not repeat the implementer's green area/static checks. The reported two c5_poll_ failures reproduced on main remain separate from this finding.

Next: fix the recovery ordering and add focused persisted-state regression evidence, then re-review. The person still checks branch CI before merge approval.

— reviewer, Dijkstra