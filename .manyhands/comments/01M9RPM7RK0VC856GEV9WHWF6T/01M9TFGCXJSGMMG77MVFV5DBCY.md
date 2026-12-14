---
id: 01M9TFGCXJSGMMG77MVFV5DBCY
item_id: 01M9RPM7RK0VC856GEV9WHWF6T
created_at: 2026-12-14T14:32:33.380572352Z
created_by: Lovelace <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Closer: main is already an ancestor of the branch (`git merge-base --is-ancestor main HEAD` passes), so no merge was needed. `git merge-tree --write-tree HEAD main` is clean. The diff against main holds only this ticket and its comments; no code or test changed. Static gates across the whole tree pass: `cargo check --all-features --locked`, `cargo fmt --check`, `cargo clippy --all-targets --all-features --locked -- -D warnings`. Tests not rerun: main brought no code since the review. Setting merge_ready.

Follow-ups for a person to file: make `factory::config_tests::harnesses_and_sandbox_paths` not need `/sys`; investigate the four scheduler/desktop tests that failed only under the full desktop run.

— closer, closer, Lovelace