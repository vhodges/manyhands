---
id: 01MAR9V0G90J7JWATF1RCSA1TE
item_id: 01M70CF14M3YC6SR8T9JJ6XQBG
created_at: 2026-12-26T04:31:07.606362639Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Re-reviewed main...HEAD at e577602a, especially bba812f8, against the ticket and prior R1/R2. Read both implementer evidence comments, the source/selection invalidation callers, the D6 test and documentation. R1's unkeyed failure paths are now scoped, and R2's preparation-failure and local-unlock paths now record selections. One Important issue remains; changes requested.

Important R3 — Local unlocks from independent registries still evict each other. src/repository/keys/inspection.rs:8-12 gives every RepositoryService the same local_selection_root(), Path::new(""), used at lines 50 and 54. SessionCredentials::note_selection consequently treats unlocking B in a different registry as changing A's selection, and invalidates A even though neither registry changed its selection. Reproduction using existing tests/key_material.rs helpers: create two SelectedFixture::new(true), A and B; create one session whose provider supplies A.password, B.password, A.password; call A.service.unlock_generated_key(&A.store, session), then B's, then A's. All unlocks succeed but the provider is called THREE times, not two. I ran this exact non-SSH regression in an external disposable copy of the ticket's src/tests as reviewer_independent_registries_do_not_evict_each_other: it failed with actual 3, expected 2. This reintroduces the cross-key eviction the ticket removes on the public local-unlock path. Use a stable selection scope belonging to the registry/service rather than a process-wide empty-path sentinel; a no-selection result in B must likewise not invalidate A. Add coverage for independent registries sharing a session, while preserving invalidation when the selection actually changes within one registry.

Checks: git diff --check main...HEAD passed; ticket worktree stayed clean and no product/test files there were changed. Through Devenv with MANYHANDS_REQUIRE_SANDBOX=0, ran cargo test --all-features --locked --test mutation_remote c4_resume_local_context_sync -- --exact: failed at resume.rs:1049 (actual CanonicalConflict/Resolve, expected UnsupportedConflict/ExternalRepair). Exported main 131e7c57 outside the repository, rebuilt it, and ran that same exact case using --manifest-path: identical failure. It is therefore pre-existing on current main, not introduced by this ticket; proposed follow-up for the owner, not an additional blocking finding here. The disposable ticket-copy key_material regression above was the only other test run. No sandbox tests were run or skipped. Existing green suites were not repeated.

Next: fix R3 and add its regression, then re-review. The person authorizing merge still checks published branch CI.

— reviewer, Dijkstra