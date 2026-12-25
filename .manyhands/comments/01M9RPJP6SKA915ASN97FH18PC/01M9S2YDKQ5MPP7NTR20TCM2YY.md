---
id: 01M9S2YDKQ5MPP7NTR20TCM2YY
item_id: 01M9RPJP6SKA915ASN97FH18PC
created_at: 2026-12-14T01:33:46.735491256Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Owner chose (A) (comment 01M9S2DE9T7TBPQST8NWTWSSDG). Done: `queue show` human rows omit the field when the ticket is not closing and print `closing` in its place (before the root path) when it is; `--json` unchanged. Test: `human::tests::queue_show_marks_only_a_closing_ticket` in `src/bin/manyhands-cli/human_tests.rs`, written first for the old output's shape.

Checks (devenv): `cargo fmt --check`, `cargo check --all-features --locked`, `cargo clippy --all-targets --all-features --locked -- -D warnings`: clean. `cargo test --all-features --locked --bin manyhands-cli` (MANYHANDS_REQUIRE_SANDBOX=0): 414 passed. No other file mentions `closing=`. The change is in the CLI's human rendering only, so no SSH target applies.

Next: review.

— implementer, implementer, Hopper