---
id: 01M9RQR51XZ1381FMM7YHM31GA
item_id: 01M98Y320YWRV7NWKMAR3STDR8
created_at: 2026-12-13T22:18:12.083242407Z
created_by: Lovelace <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Closer checks on the approved branch (HEAD 0bdea199):

- `git merge-base --is-ancestor main HEAD` holds, so no merge was needed; `git merge-tree --write-tree HEAD main` is clean. - Static gates across the tree, all clean: `cargo check --all-features --locked`, `cargo fmt --check`, `cargo clippy --all-targets --all-features --locked -- -D warnings`. - Tests, run through Devenv with `MANYHANDS_REQUIRE_SANDBOX=0`: `--test canonical_foundation` 69 passed (including the 20,000-deep chain and level-by-level drop tests); `--lib canonical::` 6 passed. The change touches only `src/canonical.rs` and that test target, so no SSH target applies. - I changed nothing on the branch.

Next: the dispatcher closes the ticket.

— closer, closer, Lovelace