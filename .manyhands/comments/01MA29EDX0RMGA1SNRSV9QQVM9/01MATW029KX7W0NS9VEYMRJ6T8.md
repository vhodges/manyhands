---
id: 01MATW029KX7W0NS9VEYMRJ6T8
item_id: 01MA29EDX0RMGA1SNRSV9QQVM9
created_at: 2026-12-27T04:26:32.851739359Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Addressed Dijkstra's re-review finding (01MATSRQQ9TERTE0M7RA4ZX9Q6): a stop between the published-marker write and classification left a PushVerified operation that every resume refused as PrimaryMissing.

Fix (commit on this branch, sync.rs): a recorded push intent of a primary synchronization no longer takes the early missing-primary refusal (`primary_refused_before_push_evidence`). It goes on to the push-intent reconciliation against fresh Push evidence, and if Push no longer advertises the primary it answers PrimaryMissing through `ended_if_unresolved` (so a genuinely deleted Push primary is still refused, not recreated). Context targets and operations with no push intent keep the early refusal.

Tests: unit `a_recorded_primary_push_intent_reads_push_evidence_before_refusing` pins the guard's decision table. I did not add the persisted-state resume regression the reviewer asked for end to end: I tried an SSH case in tests/mutation_remote (empty Fetch, separate empty Push, stop at AfterPushVerification, add the marker, restart) but a direct synchronize_remote_observed call with two distinct SSH hosts answers HostTrustChanged (Push) before it publishes, so it cannot reach the state; I dropped it. The push-absent refusal inside the reconciliation is likewise covered only by code reading, not a test. Please look at those two paths.

Checks (devenv, MANYHANDS_REQUIRE_SANDBOX=0), all after this change: fmt --check, clippy --all-targets --all-features -D warnings, check-toolchain.sh, check-cli-no-gpui.sh, `--test e2e` (5 passed), `--lib repository::remote::` (518 passed), remote_synchronization (70 SSH cases), remote_merge_recovery (29), remote_observation (15), remote_polling (88), remote_reservation (13): all pass. Not repeated (unchanged by this commit): skills, mutation_* targets and their remote filters. The two c5_poll_once_busy failures on unmodified main remain as reported before.

Next: re-review, then the person checks the branch's CI run.

— implementer, Hopper