---
id: 01MAV1BN0X2HGBQADJMESW9KQS
item_id: 01MA29EDX0RMGA1SNRSV9QQVM9
created_at: 2026-12-27T06:00:21.247260254Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Addressed Dijkstra's re-review (01MAV0DECQJSFN87A9XETFA18R), commit c7b947b8e "test: restart a genuinely first primary publication".

`a_verified_first_primary_publication_restarts_against_push_evidence_and_releases` (reservation_tests.rs) now persists the genuine first-publication checkpoint: the fetch commits an empty observation batch (no main advertised), and PushPrepared and PushVerified are checkpointed with `tracking_oid = None` and `primary_tracking_oid = None`, which only the new None-primary exceptions in reservation.rs and state.rs accept. After the service is reopened and the operation restarted, the test asserts both fields are still None, then: Push absent -> reconcile refused, operation stays PushVerified, nothing recreated; Push equal to the candidate -> reconcile succeeds, classify (Published) and finish_synchronization_index complete it, no active operation, a new reservation is granted.

On the marker and failed-marker-write cases: both live in git refs, not the registry, so the persisted operation is the same PushVerified state in all three. The restart outcome therefore does not depend on the marker, and the marker-present guard path is pinned by `a_recorded_primary_push_intent_reads_push_evidence_before_refusing`; the failed write and its retry by `a_primary_publication_that_cannot_be_recorded_fails_and_is_recorded_on_the_next_pass`. `synchronize_remote_observed` itself is still not driven end to end (it needs the SSH transport with two distinct hosts); I ask the owner to waive that, if the reviewer still wants it.

Checks (devenv, MANYHANDS_REQUIRE_SANDBOX=0) on this commit: the test passes by exact name; fmt --check clean; clippy --all-targets --all-features -D warnings clean; `--lib repository::remote::` 520 passed. Only a test changed since the last full evidence (static gates, e2e 5 passed, check-toolchain, check-cli-no-gpui, remote_synchronization, remote_merge_recovery, remote_observation, remote_polling, remote_reservation), so those were not repeated. Real-sandbox tests skip in a worker. The two c5_poll_once_busy failures on unmodified main remain as reported.

Next: re-review; the person checks the branch's CI run.

— implementer, Hopper
