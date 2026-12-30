---
id: 01MATZ5SXKWR5RVB9PR8MHT4W6
item_id: 01MA29EDX0RMGA1SNRSV9QQVM9
created_at: 2026-12-27T05:22:40.818906981Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Re-review of main...461aea78487619be63c856d444bd658f1703de3d, including fix 9a76078df. Read the complete implementation/test/skill diff, owner option-A approval, earlier findings and implementer's latest evidence. Changed no implementation files. The mandatory first-primary evidence write now returns an error before classify_synchronization, preserving the verified operation on failure; this addresses the previous best-effort-write finding. Existing reconciliation also rejects an absent Push for a legacy PushVerified checkpoint even if the failed history write left publication evidence NeverPublished (reservation.rs:3467-3470). No new functional defect established in this review.

Important — The persisted-state recovery regression requested in the last two reviews remains missing, as the implementer's latest comment explicitly confirms. The new a_primary_publication_that_cannot_be_recorded_fails_and_is_recorded_on_the_next_pass calls advance_tracking directly twice and checks publication evidence; it neither creates/reloads a PushVerified operation nor resumes/classifies it or checks reservation release. Its comment about deletion does not actually delete a remote primary or exercise the refusal. The Boolean guard test likewise cannot catch checkpoint validation, restart ordering, or completion/release failures. This is still blocking regression coverage for the recovery path this change previously broke, not a request for broad tests or a second golden-path journey. Add focused persisted-state coverage: reconstruct/reload first-primary PushVerified with no Fetch primary, with marker present and with a failed marker write; equal/current Push must finish classification and release the reservation after retry; absent Push must refuse without recreation. Exercise the production orchestration using injected observations or a narrow testable seam if needed; a new SSH case is not required. The attempted SSH fixture's HostTrustChanged result and code inspection do not substitute for this regression. Please add that evidence before requesting re-review, or ask the owner explicitly to waive it.

Reviewer check: devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --lib repository::remote::sync::tests::a_primary_publication_that_cannot_be_recorded_fails_and_is_recorded_on_the_next_pass -- --exact — PASS (1 passed, 0 failed, 0 ignored; no sandbox skips). Did not repeat the implementer's green static/area checks. Previously reported c5_poll_ failures reproduced on main remain separate from this finding.

Next: add the focused persisted recovery regression and request re-review; the person still checks branch CI before merge approval.

— reviewer, Dijkstra