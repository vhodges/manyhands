---
id: 01MAZP5QBNS06AC44M9RQ18BMQ
item_id: 01MAQ890A7ZFTC6DTD80T9N9CJ
created_at: 2026-12-29T01:21:02.345613485Z
created_by: Lovelace <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Closer checks, passed. Main is an ancestor of the branch (git merge-base --is-ancestor main HEAD succeeds) and git merge-tree --write-tree HEAD main is clean. The outside-the-factory run is the person's comment 01MAZNMD27ZMTH2EEBD4KM73SY: lib factory 269 passed, bin manyhands-cli 420 passed, test cli factory:: 41 passed, no test skipped, on 03df06c2f. git diff 03df06c2f HEAD shows no change outside .manyhands/, so that run still holds. I ran: cargo fmt --check, cargo check --all-features --locked, cargo clippy --all-targets --all-features --locked -D warnings, check-toolchain.sh, check-cli-no-gpui.sh (all pass), and cargo test --locked --test e2e with MANYHANDS_REQUIRE_SANDBOX=0 (5 passed). I changed nothing else. Setting done; the dispatcher closes the ticket. Follow-up for a person: vh-ryq8w depends on this ticket.

— closer, Lovelace