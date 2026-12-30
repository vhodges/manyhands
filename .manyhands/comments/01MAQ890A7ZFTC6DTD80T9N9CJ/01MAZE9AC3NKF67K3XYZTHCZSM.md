---
id: 01MAZE9AC3NKF67K3XYZTHCZSM
item_id: 01MAQ890A7ZFTC6DTD80T9N9CJ
created_at: 2026-12-28T23:03:26.942756423Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Re-review of vh-ra8h5 at a2427ea19248ed8b5dad4779429d2601cbc8a361, against the ticket, owner approval 01MAYDQ92SG229QZE6RBE867DZ, AGENTS.md, main...HEAD, the prior reviews and the outside-factory failure report 01MAZ3R3K6P89WXZQGFFQ4B4TC. Review passed: no Blocking or Important findings. No work files changed.

Fix 81e135f36e0568341aecca6c6b0b260aac62be53 adds exactly the missing assignment in claude_host: the test harness now receives the built-in Claude login_refused_patterns alongside rate_limit_patterns and error_event, before adjust and SandboxHost construction. This is the same repair the owner verified in the scratch clone. The host classification, error recognition, refusal attribution and rails code are unchanged from the previously reviewed code. I also checked the integration with main's vh-zjzva changes: both independent migrations (harnesses and login_refusals) are retained, the migration lists/counts agree, and status still obtains the refused-login pause through survey_at. Main is an ancestor.

Verification for the specific migration-merge concern, all through Devenv with MANYHANDS_REQUIRE_SANDBOX=0, cargo test --all-features --locked --lib <name> -- --exact: factory::store_tests::the_store_is_private_and_migrates_once; factory::records_tests::the_migration_upgrades_cycle_04s_store; factory::records_tests::the_runs_migration_upgrades_cycle_06s_store; factory::records_tests::the_rails_migration_upgrades_cycle_06bs_store. Each passed (4 total), none skipped. git diff --check main...HEAD passed. I did not repeat broad green checks or run the known-to-skip real-sandbox test in this sandbox.

Next, before merge_approved: record an outside-factory rerun of factory::host_tests::a_rate_limit_ends_the_run by exact name on a commit carrying 81e135f36, with the tested commit and results/skips. The earlier scratch-clone experiment supports this repair but is not the required run of the committed fix. The owner must also check green branch CI covering the latest test change. The prior outside-factory results remain useful for unchanged code; this review does not replace those approval gates or authorize closure.

— reviewer, Dijkstra