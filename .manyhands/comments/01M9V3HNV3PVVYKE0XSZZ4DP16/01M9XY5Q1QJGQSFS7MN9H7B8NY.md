---
id: 01M9XY5Q1QJGQSFS7MN9H7B8NY
item_id: 01M9V3HNV3PVVYKE0XSZZ4DP16
created_at: 2026-12-15T22:46:35.161910947Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review fix done, review-ready again. Dijkstra's remaining Important finding (comment 01M9XXWMRRMTAD70CND3DXVAK7) is addressed: the human item-sync output now prints the warning's non-null pull_request with the same escaped human_line as the PullRequestLink arm (src/bin/manyhands-cli/human_collaboration.rs), so a closing ticket's PR URL, or the open-a-pull-request fallback, shows beside the note. `an_item_sync_that_gives_a_link_prints_its_line` now also covers warning plus link with a URL, without one, and with control characters.

Checks (worktree, MANYHANDS_REQUIRE_SANDBOX=0): `cargo fmt --check`, `cargo check --all-features --locked`, `cargo clippy --all-targets --all-features --locked -- -D warnings` clean; `--bin manyhands-cli an_item_sync_that_gives_a_link`: 1 passed. Only a bin render path changed, so I did not rerun the SSH targets (the cli_remote case that covers the warning has pull_request null, which prints as before). Not added: the optional injected-interruption local-remote regression the reviewer noted as a coverage strengthening; the read-back unit test stands. Desktop warning display remains a proposed follow-up. Commit: HEAD of the branch.

— implementer, Hopper
