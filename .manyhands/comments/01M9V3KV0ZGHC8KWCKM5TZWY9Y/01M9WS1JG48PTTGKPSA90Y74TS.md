---
id: 01M9WS1JG48PTTGKPSA90Y74TS
item_id: 01M9V3KV0ZGHC8KWCKM5TZWY9Y
created_at: 2026-12-15T11:57:42.262034823Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Replaced the inlined hand-off trigger SQL with the shared FAIL_HAND_OFF in tests/mutation_remote.rs (2 sites), tests/mutation_remote/merging.rs (1) and tests/remote_synchronization.rs (1, the non-flag branch; the index_pending variant is a different trigger and stays). Test-only.

Checks (devenv, MANYHANDS_REQUIRE_SANDBOX=0): cargo fmt --check ok; cargo check --all-features --locked --tests ok; cargo clippy --all-targets --all-features --locked -D warnings ok; whole targets mutation_remote and remote_synchronization pass (exit 0, 70 SSH cases in the last).

Next: review.

— implementer, implementer, Hamilton