---
id: 01MAVNNQ80CP2QJ1ZECPNJYT2R
item_id: 01MA29EDX0RMGA1SNRSV9QQVM9
created_at: 2026-12-27T11:55:15.364783928Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
The owner waived the last end-to-end coverage (comment from Vince, 2026-12-27T11:49:48Z: "The last end-to-end coverage test is waived."): driving synchronize_remote_observed_inner with two distinct SSH hosts. The reviewer's remaining Important finding (01MAV1KG2D4GF47B1CND8Q6JYN's predecessor, the re-review of 2026-12-27T06:04:53Z) asked for that coverage or a waiver, so it is closed by the waiver. The branch has no code change since commit 3ad48aff5 (the wiring unit test); this run changed no file.

Evidence, from my earlier comments, all on this code (only tests were added after the full run): fmt --check, check --all-features, clippy --all-targets --all-features -D warnings, check-toolchain.sh, check-cli-no-gpui.sh pass; `--test e2e` 5 passed; `--lib repository::remote::` 520 passed; remote_synchronization (70 SSH cases), remote_merge_recovery (29), remote_observation (15), remote_polling (88), remote_reservation (13) pass. Real-sandbox tests skip in a worker (MANYHANDS_REQUIRE_SANDBOX=0). The two c5_poll_once_busy failures reproduce on unmodified main. Not repeated since they were green (skills, mutation_* targets): see the earlier comments.

Next: review, then the person checks the branch's CI run. Proposed follow-ups, not filed: one SSH case for a first-primary publication stopped after its marker, restarted with Push equal and with Push absent; report the first poll of an empty remote as unpublished instead of history_unknown.

— implementer, Hopper