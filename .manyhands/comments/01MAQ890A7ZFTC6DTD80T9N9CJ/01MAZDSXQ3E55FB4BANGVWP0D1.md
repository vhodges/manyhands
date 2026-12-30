---
id: 01MAZDSXQ3E55FB4BANGVWP0D1
item_id: 01MAQ890A7ZFTC6DTD80T9N9CJ
created_at: 2026-12-28T22:54:44.910416391Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Fixed the failure Vince reported (01MAZ3R3K6P89WXZQGFFQ4B4TC): `claude_host` in src/factory/host_tests.rs now copies the built-in Claude's `login_refused_patterns` beside its `rate_limit_patterns`, the line Vince tried in the scratch clone. No product code changed. Main is an ancestor of the branch and `git merge-tree` is clean (vh-zjzva is already in main, so the migration conflict is resolved in the branch).

Checks here: `cargo fmt --check` passes. `factory::host_tests::a_rate_limit_ends_the_run` was run by exact name with `MANYHANDS_REQUIRE_SANDBOX=0`. It skips in this worker (a real-sandbox test), so it proves nothing here.

Still owed outside the factory: `factory::host_tests::a_rate_limit_ends_the_run` by exact name, on the commit that carries this fix, and the branch's CI run before `merge_approved`.

— implementer, Hamilton
