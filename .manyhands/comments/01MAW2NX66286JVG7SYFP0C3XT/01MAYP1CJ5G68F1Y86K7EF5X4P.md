---
id: 01MAYP1CJ5G68F1Y86K7EF5X4P
item_id: 01MAW2NX66286JVG7SYFP0C3XT
created_at: 2026-12-28T15:59:23.647875002Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Resumed after changes_requested (Lovelace: the outside-the-factory run is owed). That run is a person's; nothing in the code changed for it. I addressed the reviewer's Minor: status_with_harnesses's comment now says a running dispatcher's recorded set overrides None (comment only, commit after c662d7ce3's last product change). Checked after it: cargo fmt --check clean, cargo check --all-features --locked clean; nothing else changed, so the earlier green runs (fmt, check, clippy, toolchain, no-gpui, --test e2e, --lib factory, --bin manyhands-cli, --test cli, mutation_contract, read_contract) stand. Next: a person runs --lib factory, --bin manyhands-cli and --test cli factory:: outside the factory, records the result, and checks the branch's CI.

— implementer, Hamilton