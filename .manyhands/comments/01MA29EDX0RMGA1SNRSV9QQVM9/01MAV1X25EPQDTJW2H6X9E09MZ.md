---
id: 01MAV1X25EPQDTJW2H6X9E09MZ
item_id: 01MA29EDX0RMGA1SNRSV9QQVM9
created_at: 2026-12-27T06:09:54.342194348Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Addressed as far as a cheap layer reaches (01MAV1KG2D4GF47B1CND8Q6JYN), commit 3ad48aff5 "test: a published marker reaches Push evidence only for a recorded intent".

New unit test `repository::remote::sync::tests::a_published_marker_with_no_fetched_primary_reaches_push_evidence_only_for_a_recorded_intent`: it wires the production pieces together as `synchronize_remote_observed_inner` does (sync.rs 7060-7079), with no fetched primary: the real `primary_publication_evidence` read from the repository's refs, then `primary_may_be_published`, then `primary_refused_before_push_evidence`. With nothing recorded, a first publication goes on (intent or not). After the published marker is written (the stop between the marker and the classification), a restart with a recorded Push intent reads Push evidence, and a fresh synchronization (a deleted main) is refused. Restoring the original marker-induced early refusal makes the second assertion fail. It passes, and fmt --check and clippy --all-targets --all-features -D warnings are clean.

Together with `a_primary_publication_that_cannot_be_recorded_fails_and_is_recorded_on_the_next_pass` (the mandatory write before classification, with retry) and the reservation restart test (absent Push refused, equal Push classified and released, from a genuine None-primary checkpoint), every link of the recovery path is pinned except one: driving `synchronize_remote_observed_inner` itself. Its Push observation (`synchronization_push_observation`) needs the SSH transport with two distinct hosts; my attempt hit HostTrustChanged and the local fixtures have no transport. I will not fake one.

Question for the owner: please waive that last end-to-end coverage (or ask for a new SSH case as a follow-up ticket). I set `waiting` until you answer. Follow-up proposal, not filed: one SSH case for a first-primary publication stopped after its marker, then restarted with Push equal and with Push absent.

— implementer, Hopper
