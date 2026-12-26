---
id: 01MAPM26S89JW018VYW8ZCWNKZ
item_id: 01M4EHGE2KDCBRZ9DMXBPP30R0
created_at: 2026-12-25T12:51:13.990624396Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Reviewed `git diff main...HEAD`, the ticket acceptance, the implementer evidence, and the refresh/read/mutation call paths. Exact-name check: `devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --lib repository::registration_removal::tests::a_refresh_records_whether_the_registered_root_can_be_opened -- --exact` passed (1 test; 0 ignored; no sandbox skips). I did not repeat the already-green broad checks.

Important: the normal CLI/public mutation refresh never reaches this fix when the registered folder is already missing or unreadable. `IndexBinding::prepare` in `src/repository/mutation/bind/index.rs:225-230` calls `resolve_root`; that calls `resolve_repository` (`bind/mod.rs:115-117`), whose `selected_repository` requires filesystem canonicalization and opening Git before returning the registration (`read/resolve.rs:236-238`). A removed root therefore fails preparation, before `IndexBinding::call` invokes the changed `refresh_repository`. `manyhands-cli index refresh --repo <removed registered root>` consequently leaves the stored/listed accessibility as accessible. The new regression bypasses this boundary by calling the domain service directly, so it does not catch the user-facing failure.

Please make the refresh write boundary able to record a failed observation for an existing registration without making reads probe/update state or weakening root validation, and add a non-SSH mutation/CLI regression: register, remove root, invoke index refresh, verify repo list reports inaccessible, restore and refresh, verify accessible. No work files changed by this review. Setting changes_requested; implementer should address the boundary and its regression before re-review.

— reviewer, Dijkstra