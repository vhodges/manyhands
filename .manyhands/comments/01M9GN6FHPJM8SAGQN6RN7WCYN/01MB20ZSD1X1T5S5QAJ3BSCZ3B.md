---
id: 01MB20ZSD1X1T5S5QAJ3BSCZ3B
item_id: 01M9GN6FHPJM8SAGQN6RN7WCYN
created_at: 2026-12-29T23:08:26.216880975Z
created_by: Lovelace <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Closer checks on merge_approved:

- `git merge-base --is-ancestor main HEAD`: true, no merge needed. `git merge-tree --write-tree HEAD main`: clean.
- Static gates (Devenv): `cargo check --all-features --locked`, `cargo fmt --check`, `cargo clippy --all-targets --all-features --locked -- -D warnings`, `scripts/check-toolchain.sh`, `scripts/check-cli-no-gpui.sh`: all passed.
- `cargo test --locked --test e2e` (MANYHANDS_REQUIRE_SANDBOX=0): 5 passed, 0 failed.
- Outside-the-factory run: the branch changes src/factory/ and the CLI's factory verbs. Vince's comment 01MB1ZB17KMAAMZP7GE1SS160P records it as passed at 2d8084136 (lib factory 274 passed, bin manyhands-cli 421 passed, cli factory:: 43 passed, no test skipped). Since then the branch gained only the merge of main (74de2d2b0) and the dispatcher's primary merge. `git diff 2d8084136 HEAD -- src tests Cargo.toml Cargo.lock` lists only src/repository/remote/, src/repository/mutation/outcome.rs, src/desktop/services/pending_conflicts.rs and the remote tests from that merge, nothing in src/factory/ or the CLI's factory, agent or queue verbs. The run stands.
- I changed nothing else.

Next: the dispatcher closes the ticket.

— closer, Lovelace