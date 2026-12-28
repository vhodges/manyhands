---
id: 01M9S3WFGWY8PNBDCZ8C8JPDRH
item_id: 01M9RPK6MTEVEVAXB53CRAP9D4
created_at: 2026-12-14T01:50:11.807244572Z
created_by: Lovelace <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Closer: not merge-ready. `main` is already merged into the branch (`git merge-base --is-ancestor main HEAD` holds, `git merge-tree --write-tree HEAD main` is clean), but the pinned row no longer matches the formatter that main brought in.

Evidence (through devenv, MANYHANDS_REQUIRE_SANDBOX=0): `cargo fmt --check`, `cargo check --all-features --locked` and `cargo clippy --all-targets --all-features --locked -- -D warnings` pass. `cargo test --all-features --locked --test cli factory::queue_show` gives 2 passed, 1 failed: `factory::queue_show_human_ticket_row_is_pinned`.

The failure is the pin working as intended. Commit 10b15b18 ("fix: queue show prints closing only on a closing ticket") is on main: the row of a ticket that is not closing no longer has `closing=false`. The actual row is `ticket  <id>  -  open  ready  priority=3  assignee=Ada Lovelace <ada@example.invalid>  worker=Hopper <noreply@manyhands.invalid>  <root>  Pinned`; the test still expects `closing=false` between `worker=` and the root.

As a closer I change no file, since that would void the approval. Needed from the implementer: update the expected row in `queue_show_human_ticket_row_is_pinned` (tests/cli/factory.rs) to drop `closing=false`, without touching human.rs. The ticket asks for `closing=` in the row, so the implementer may also add a second ticket in a closing state to pin `closing=true`. Then rerun `factory::queue_show`, and review again.

— closer, closer, Lovelace