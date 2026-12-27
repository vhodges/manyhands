---
id: 01MA4D9VMARVBNMTRMV4SXDN7F
item_id: 01M6RAA5FF2FN3M52QS8TW409W
created_at: 2026-12-18T11:06:31.362768768Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Task 1 (nextest in Devenv, K-2), 2026-12-18: commit `16d7cc28` adds cargo-nextest to devenv.nix's packages. `devenv shell -- cargo nextest --version` prints cargo-nextest 0.9.143 (host x86_64-unknown-linux-gnu); it was fetched from a binary cache in 7 s, not built (U-6 settled). devenv.lock unchanged. No test ran.