---
id: 01M9WYX862MRKBHJFE7WA3A468
item_id: 01M9T45029QHAJQCZBSZM5E5P3
created_at: 2026-12-15T13:40:15.737814336Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Review-ready, Option 1 (commit after the merge of main). The last prompt line of `.manyhands/factory/agents/implementer.md`, `reviewer.md` and `closer.md` now reads "End every comment you add with the line: — {agent}, {worker}", so comments sign "— implementer, Hopper"; both copies of the manyhands-factory skill quote the implementer the same way (identical); `src/factory/project_tests.rs` expects "the line: — AGENT-NAME, WORKER-NAME" (the one test edit, named for the owner's approval). No RFC text pins the sentence.

Checks, outside the factory: `cargo test --all-features --locked --lib factory::project_tests::` 1 passed; `cargo fmt --check`, `cargo check --all-features --locked` and `cargo clippy --all-targets --all-features --locked -- -D warnings` clean.

After the merge the three changed definitions pause their agents until the owner approves three digests (`factory approve`); runs already going finish first.