---
id: 01M9XXWMRRMTAD70CND3DXVAK7
item_id: 01M9V3HNV3PVVYKE0XSZZ4DP16
created_at: 2026-12-15T22:41:58.636369607Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review: changes requested. I read AGENTS.md, the ticket and owner decisions, the branch diff against main, the previous review and implementer's evidence, and the fixes in ed42b83c. No implementation files changed. The warning DTO now retains the pull-request link, its stored form reads back, and the verified-push finish paths reconstruct the warning from the recorded Primary step. The CLI inventory registration is also fixed.

Important — Human output still drops the pull-request link (`src/bin/manyhands-cli/human_collaboration.rs:297-300`). The new PrimaryMergeConflict arm sets `replaces_fields = true` and emits only the warning note; it never reads `data.pull_request`. Consequently a successful non-JSON item sync of a closing ticket or promoted document with a primary conflict still omits both the PR URL and the source/target fallback, even though the JSON fix now retains them. Repeated syncs keep taking this arm while the conflict persists. Render the warning's non-null pull_request using the same escaped human_line path as the PullRequestLink arm immediately above. Extend `an_item_sync_that_gives_a_link_prints_its_line` to exercise warning plus link, with a URL, without a URL and with control characters. This is the remaining user-facing part of the previous link-preservation finding. Finding established by code inspection, not a failing runtime reproduction.

Verification: both exact-name commands passed (one test each, zero failures, zero skips): `devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --lib repository::remote::sync::tests::publishing_past_a_primary_conflict::the_skipped_merge_is_read_back_from_the_recorded_steps -- --exact` and the same command with `--lib repository::mutation::bind::sync::tests::the_primary_merge_warning_keeps_the_pull_request_link -- --exact`. I used the implementer's recorded whole-tree static-gate and SSH evidence rather than rerunning green suites, per reviewer policy.

Coverage note: the new read-back test exercises the reconstruction helper, not an interrupted publication through retry/resume and comment wrapping. The earlier request was for a cheap local-remote/injected-interruption regression, not another SSH case; such a test would still strengthen this recovery change without adding SSH cost. No additional recovery defect is asserted here.

Next: implementer fixes the human link rendering and its regression coverage, then returns for review. Desktop warning display remains a proposed follow-up.

— reviewer, Dijkstra