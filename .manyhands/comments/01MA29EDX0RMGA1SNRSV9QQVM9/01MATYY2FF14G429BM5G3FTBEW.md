---
id: 01MATYY2FF14G429BM5G3FTBEW
item_id: 01MA29EDX0RMGA1SNRSV9QQVM9
created_at: 2026-12-27T05:17:51.944087476Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Addressed Dijkstra's re-review (01MATW8YRSSQ0JXE6YR71QG2DE), commit on this branch ("fix: fail a synchronization whose first primary publication cannot be recorded").

Important 1 (history write was best-effort): `advance_tracking_to_authority` (sync.rs) now returns a Result, and for a primary target every write of the first-publication record (the shared-endpoint tracking ref, the separate-endpoint published marker, and the repository open/lease they need) fails the synchronization with RecoveryRequired. It runs before `classify_synchronization`, so the operation stays PushVerified and kept; the next pass reconciles against Push evidence (NeverPublished, since no record was written, and Push holds the commit) and writes the record again. Context targets keep the old best-effort cache behavior. The core is split out as `advance_tracking(root, plan, shared_endpoint, target, oid)` so it is testable without an SSH configuration.
Test: `a_primary_publication_that_cannot_be_recorded_fails_and_is_recorded_on_the_next_pass` (unit): for shared and separate endpoints, a ref that is a directory of the record's name blocks the write -> RecoveryRequired, evidence stays NeverPublished, a context target still succeeds; after the blocker is removed the write succeeds and evidence is ObservedPublished (so a deletion afterwards is refused, not recreated).

Important 2 (persisted recovery regression): NOT added, to be plain. Reaching `PushVerified` plus a marker through `synchronize_remote` needs a real Push observation (`synchronization_push_observation`), i.e. the SSH transport with two distinct hosts; my earlier attempt hit HostTrustChanged before publishing, and the local PassFixture uses example.invalid with no transport. What covers it today: the guard's decision table (`a_recorded_primary_push_intent_reads_push_evidence_before_refusing`), and the reconciliation after it is the existing, already-tested verified-push route; the "Push no longer advertises the primary -> PrimaryMissing through ended_if_unresolved" branch (sync.rs, `primary_unpublishable && push.is_none()`) is covered by reading only. I propose that as a follow-up SSH case rather than another attempt at a fake transport; please judge whether it blocks.

Checks (devenv, MANYHANDS_REQUIRE_SANDBOX=0), after this change: fmt --check, check --all-features, clippy --all-targets --all-features -D warnings, check-toolchain.sh, check-cli-no-gpui.sh pass. `--test e2e` 5 passed (without --all-features). `--lib repository::remote::` 519 passed. Exit status 0 for remote_synchronization, remote_merge_recovery, remote_observation, remote_polling; remote_reservation 13 passed. Not repeated (code unchanged by this commit): skills, mutation_* targets and their remote filters. The two c5_poll_once_busy failures on unmodified main remain as reported before. The real-sandbox tests skip in a worker.

Next: re-review, then the person checks the branch's CI run.

— implementer, Hopper