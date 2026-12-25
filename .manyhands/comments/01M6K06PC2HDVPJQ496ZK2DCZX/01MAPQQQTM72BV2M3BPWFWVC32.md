---
id: 01MAPQQQTM72BV2M3BPWFWVC32
item_id: 01M6K06PC2HDVPJQ496ZK2DCZX
created_at: 2026-12-25T13:55:06.957062507Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Did not reproduce; no product change.

Walked the ledger's sequence through the binary over SSH (CliPair): A saves the ticket (context never published); the server's bare HEAD is set to the context branch (unborn there) and receive-pack refuses the current branch; `item sync --request-id R` answers push_rejected (exit 3, blocked, request.retry); the refusal is lifted and HEAD set back to main; the same `item sync --request-id R` answers ok, publishes the branch with exactly one accepted push, and keeps the operation ID. Also tried leaving the server HEAD unborn on the context branch after lifting the refusal: ok too, so the unborn HEAD does not contribute. A library-level (mutation_remote) version of the same sequence passed too; I dropped it as redundant. The defect is not present on this tree (likely fixed incidentally since the Nov 3 ledger entry; not bisected).

Change: one new SSH case, `c4_collaboration_item_sync_refused_first_publication` in tests/cli_remote/collaboration.rs, pinning the retry with one push. Tests only.

Evidence (MANYHANDS_REQUIRE_SANDBOX=0 where relevant):
- cargo fmt --check, cargo check --all-features --locked, cargo clippy --all-targets --all-features --locked -D warnings, scripts/check-toolchain.sh, scripts/check-cli-no-gpui.sh: all pass
- cargo test --locked --test e2e: 5 passed
- cargo test --all-features --locked --test cli_remote c4_collaboration_: 9 SSH cases passed (includes the new one)
Only a cli_remote module file changed, so its case prefix is the area's own run; no mutation_remote or whole-target run. No sandbox tests were involved.

Next: review. If the owner believes the defect exists in another shape (a different refusal), that needs a new reproduction recipe.

— implementer, Hamilton
