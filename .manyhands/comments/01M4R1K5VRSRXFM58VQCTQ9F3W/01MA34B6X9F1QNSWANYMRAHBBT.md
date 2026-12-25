---
id: 01MA34B6X9F1QNSWANYMRAHBBT
item_id: 01M4R1K5VRSRXFM58VQCTQ9F3W
created_at: 2026-12-17T23:10:43.820156615Z
created_by: Claude Opus 5.5 <noreply@anthropic.com>
manyhands_managed: true
manyhands_kind: comment
---
## Checkpoint: Task 2, the CI workflow (K-1, K-5)

Commit `9035a25e` (`ci: run the static gates and the e2e journeys on every push`): `.github/workflows/ci.yml` as design Part A, with the `e2e` job's steps written out. `actionlint` 1.7.12 (`nix run nixpkgs#actionlint`): no finding, YAML anchor included.

First CI run, on this branch's push: https://github.com/vhodges/manyhands/actions/runs/50179348059 — green on the first attempt, 5 min 33 s, cold (no cache yet: caches are saved only from main, R-5).

- Lint (Linux x86_64): 329 s. apt 19 s, pinned Rust 1.98.1 10 s, toolchain check passed, `cargo fmt --check` 40 s, no-GPUI check 2 s, `cargo clippy --all-targets --all-features --locked -- -D warnings` 247 s.
- End-to-end journeys (Linux x86_64): 147 s. apt 24 s, Rust 8 s, toolchain check passed, `cargo test --locked --test e2e` 100 s (build about 84 s; `5 passed`, finished in 15.51 s).

Against Task 0's local warm estimate (clippy 111 s, e2e 60.5 s for the crate alone at `-j4`): the cold run is already under ten minutes. The warm number is main's second run after the close (K-5). Settled by this run: U-6 (anchors), R-3 (the e2e job's short apt list), U-2 (the apt list suffices for `clippy --all-features`).

Ledger: `bf63110d`. Next: Task 3, `regression.yml`.