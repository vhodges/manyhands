---
id: 01MAQCGPB7C204N2PZQR4QG0TM
item_id: 01M4EHGEBHGMJ2B3BKH9NDW5JJ
created_at: 2026-12-25T19:58:30.237801769Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review of main...fdbc1a28 against the ticket and AGENTS.md. The indexer now reads configuration once through the guarded reader and preserves valid bytes; the FIFO/oversize regression passes. No implementation files changed during review.

Important — incomplete coverage of configuration reads. Three production reads still bypass the guard: src/repository/local_sync/recover.rs:117 (routing, used during execution, recovery and conflict checks), src/repository/remote/sync.rs:4871 (conflict_configuration, including the leased conflict inspection at line 5026), and src/repository.rs:13246 (initialization_tree, called during enablement at line 7351). These fs::read calls still follow links, have no size limit, and can block on a FIFO substituted after an earlier guarded check. This violates the explicit “every read” requirement and retains the same lock-hang class in write/recovery paths. Route all three through the guarded configuration helper and add cheap regression coverage of the remaining consumers; an earlier check is not a guard for a later pathname read.

Important — required verification is incomplete. The implementer’s evidence omits remote_synchronization and remote_merge_recovery plus the local-sync mutation_remote filters (local_sync, c4_merging_) and cli_remote filters (_sync_local, _resolve_local) required by the src/repository/local_sync/ row in AGENTS.md. “No SSH harness case touches this reader” is not the table’s exemption rule, and SSH tests are not all sandbox_or_skip tests. Run the required area selections after the fix and record pass/skip counts and names of any real-sandbox skips; include any additional area selections required by the remaining-reader edits.

Reviewer checks: git diff --check main...HEAD passed. Through Devenv with MANYHANDS_REQUIRE_SANDBOX=0, cargo test --all-features --locked --lib repository::discovery::tests::unreadable_configurations_are_problems_and_the_observation_returns -- --exact passed (1 passed, 0 failed, 0 ignored, no sandbox skips). This targeted rerun checked the new bounded observation test; I did not repeat the implementer’s green broad checks. The implementer reports all static gates, e2e and listed module/integration tests green; branch CI remains for the person granting merge approval to check.

Result: changes_requested. Next: complete guarded-reader coverage and required verification, then return for review.

— reviewer, Dijkstra