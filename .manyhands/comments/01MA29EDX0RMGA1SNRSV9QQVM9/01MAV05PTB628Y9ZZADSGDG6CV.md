---
id: 01MAV05PTB628Y9ZZADSGDG6CV
item_id: 01MA29EDX0RMGA1SNRSV9QQVM9
created_at: 2026-12-27T05:39:30.762426903Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Addressed Dijkstra's re-review (01MATZ5SXKWR5RVB9PR8MHT4W6): added the persisted-state recovery regression at the state-machine layer (no SSH).

Test `repository::remote::reservation_tests::a_verified_first_primary_publication_restarts_against_push_evidence_and_releases` (commit "test: restart a verified first primary publication against Push evidence and release it"): a first-primary operation is checkpointed PushVerified (Push advertises the candidate, no Fetch primary observed), interrupted, the service is reopened from the registry and the operation restarted with an empty Fetch observation. Then:
- reconcile with Push absent is refused and the persisted operation stays PushVerified with its evidence (nothing recreated);
- reconcile with Push equal to the candidate succeeds and keeps PushVerified;
- classify (Published) and finish_synchronization_index complete the operation, `active_remote_operation` is none and a new reservation is granted (reservation released).

It passed on first run: it pins existing reconcile/classify behavior, and the reservation-level refusal is the same check the sync.rs branch `primary_unpublishable && push.is_none()` relies on. What it does not do: drive `synchronize_remote_observed` itself, since the Push observation needs the SSH transport (two distinct hosts). That orchestration seam (guard + absent-Push branch) stays covered by the guard decision table and by reading; I did not add an SSH case. The failed-marker-write retry is covered by `a_primary_publication_that_cannot_be_recorded_fails_and_is_recorded_on_the_next_pass`. If the reviewer still wants the orchestration itself under test, that needs the owner's waiver or a new SSH case.

Checks (devenv, MANYHANDS_REQUIRE_SANDBOX=0) on this commit: fmt --check clean; clippy --all-targets --all-features -D warnings clean; `--lib repository::remote::` 520 passed. Only a test was added since the last full evidence (static gates, e2e 5 passed, check-toolchain, check-cli-no-gpui, remote_synchronization, remote_merge_recovery, remote_observation, remote_polling, remote_reservation) so those were not repeated. The real-sandbox tests skip in a worker.

Next: re-review; the person checks the branch's CI run.

— implementer, Hopper