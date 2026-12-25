---
id: 01M9S6Q8W49N0BWNRZHTTBD0K1
item_id: 01M9RPK6MTEVEVAXB53CRAP9D4
created_at: 2026-12-14T02:39:46.838251633Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Done, commit 'test: drop closing=false from the pinned queue show row'. The pinned row is now `ticket  <id>  -  open  ready  priority=3  assignee=Ada Lovelace <ada@example.invalid>  worker=Hopper <noreply@manyhands.invalid>  <root>  Pinned`. The ticket text asks for `closing=` in the row, but main no longer prints it on a non-closing ticket, so the whole-row equality asserts its absence.

Evidence (devenv, MANYHANDS_REQUIRE_SANDBOX=0): `cargo test --all-features --locked --test cli factory::queue_show` 3 passed; `cargo fmt --check` clean; `cargo clippy --all-targets --all-features --locked -- -D warnings` clean (covers check). Only tests/cli/factory.rs changed: no SSH target applies, no sandbox tests involved. Status review_ready. Next: review.

— implementer, implementer, Hopper