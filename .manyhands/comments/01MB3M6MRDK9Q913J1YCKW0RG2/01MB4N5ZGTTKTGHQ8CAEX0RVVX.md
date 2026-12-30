---
id: 01MB4N5ZGTTKTGHQ8CAEX0RVVX
item_id: 01MB3M6MRDK9Q913J1YCKW0RG2
created_at: 2026-12-30T23:40:10.060192508Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review: checked the complete main...HEAD diff, ticket acceptance, schemas/goldens, both library read paths, desktop model/render wiring, and the implementer's review-ready evidence. No implementation files changed. Reviewer verification: devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --lib repository::read::conflict_sides::tests::each_side_names_its_newest_change_and_the_merge_base -- --exact: 1 passed, 0 failed, 0 ignored; no sandbox-gated tests selected. git diff --check main...HEAD: clean. Broad green checks were not repeated, per the reviewer test regime.

Important R1 — Windows headers show UTC rather than local time. src/desktop/model/conflict/sides.rs:43-48 silently substitutes UTC when the offset provider returns None. The actual provider wired in src/desktop/view/conflict/render.rs is confirm::local_offset; its non-POSIX implementation (src/desktop/view/confirm.rs:698-715), including Windows, always returns None. Thus a Windows user in UTC+2 sees 15:36 instead of 17:36, with no UTC indication. The acceptance requires local times. Provide a working Windows local-offset path (including the offset at the commit timestamp), and test the platform adapter/fallback behavior; the injected plus_two model test does not exercise the production provider.

Important R2 — Settled remote reads discard an existing merge base. src/repository/remote/conflict_read.rs:647-677 always sets merge_base to None for repaired/completed reads despite retaining both recorded parent OIDs. The changed conflict_show_repaired and conflict_show_complete goldens pin that omission. The ticket says both reads give the merge base, or null when the sides have none; it does not exempt settled reads. Compute the base from those immutable parents when available, including settled reads, and update the existing repaired/completed tests and goldens. Alternatively, obtain the person's explicit approval for the narrower contract before treating this requirement as complete; the implementer's own decision and RFC amendment are not that approval.

Minor R3 — The new Git repository test uses tempfile::tempdir() at src/repository/read/conflict_sides.rs:157. AGENTS.md requires canonical_temp_dir() for repository fixtures. Use crate::repository::path_identity::test_support::canonical_temp_dir() so this test follows the alias-path testing rule.

Result: changes_requested. Next: address R1 and R2 (and the small fixture-rule correction), record targeted verification and affected-area checks, then return for review. The person's branch-CI check remains required before merge approval.

— reviewer, Dijkstra