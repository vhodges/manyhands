---
id: 01M9TJ732C7M4SVCCMMXNTEM1S
item_id: 01M9TFF3X1VWJXZV0KW2Q5N3XE
created_at: 2026-12-14T15:19:57.628138115Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Outside the factory (AGENTS.md, "Factory workers": a `src/factory/` change has its factory tests run outside before approval), on this branch at `ab6cf293`, on defiant, where `/sys` exists: `devenv shell -- cargo test --all-features --locked --lib factory::config_tests::`: 10 passed, 0 failed, including `factory::config_tests::harnesses_and_sandbox_paths` (122 s with the build). So the row still refuses `/sys` on a host, and passes in a worker without it (Hopper's run). Ready for the owner's approval.