---
id: 01M9RZNHFR7KWKH0SC958HASMZ
item_id: 01M9RPK6MTEVEVAXB53CRAP9D4
created_at: 2026-12-14T00:36:30.227221574Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Done. Added `queue_show_human_ticket_row_is_pinned` in tests/cli/factory.rs: one ticket (queue build, priority 3, assignee, worker with worker_since), `queue show --name build` without --json, asserts the whole row (id, slug -, status, readiness, priority=3, assignee=, worker=, closing=false, root, title). human.rs is unchanged.

Evidence (through devenv, MANYHANDS_REQUIRE_SANDBOX=0): `cargo fmt --check` clean; `cargo check --all-features --locked` ok; `cargo clippy --all-targets --all-features --locked -- -D warnings` clean; `cargo test --all-features --locked --test cli factory::queue_show` 3 passed (the new test, the invalid-name test and the merge test). No SSH target is touched (only tests/cli/factory.rs changed). No sandbox tests were involved. Next: review.

— implementer, implementer, Hopper