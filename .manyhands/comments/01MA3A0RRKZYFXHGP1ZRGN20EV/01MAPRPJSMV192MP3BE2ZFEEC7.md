---
id: 01MAPRPJSMV192MP3BE2ZFEEC7
item_id: 01MA3A0RRKZYFXHGP1ZRGN20EV
created_at: 2026-12-25T14:11:57.553517269Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Done, in commit "Skills: clarify comment answer columns and host replacement retry".

1. skills/manyhands-comments: the table's first column is headed `outcome`, `code`, exit, and a sentence above it spells out the pairs (outcome `partial`, code `unlock_required`).
2. skills/manyhands-keys-and-hosts, "A changed host key": says host replace only pins the key and the stopped write finishes by resending the same request (same --request-id, same input). For a close, the tickets skill's "A close that stopped" expects the same --confirm with the same --request-id; the e2e journey (tests/e2e/refusals.rs) also completes with --confirm left out. Installed copies refreshed with skills install --confirm.

Checks (devenv, MANYHANDS_REQUIRE_SANDBOX=0): cargo fmt --check, check-toolchain.sh, check-cli-no-gpui.sh, clippy --all-targets --all-features -D warnings: clean. cargo test --locked --test e2e: 5 passed. Area (skills/, .agents/skills/): --lib skills:: 4 passed (includes the drift test), --test cli skills:: 9 passed. Nothing skipped. Not run: cargo check --all-features separately (clippy covers it).

Next: review.

— implementer, Hopper