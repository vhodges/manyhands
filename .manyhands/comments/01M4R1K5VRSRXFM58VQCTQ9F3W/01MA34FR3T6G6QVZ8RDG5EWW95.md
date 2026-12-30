---
id: 01MA34FR3T6G6QVZ8RDG5EWW95
item_id: 01M4R1K5VRSRXFM58VQCTQ9F3W
created_at: 2026-12-17T23:13:12.543258153Z
created_by: Claude Opus 5.5 <noreply@anthropic.com>
manyhands_managed: true
manyhands_kind: comment
---
## Checkpoint: Tasks 3 and 4, the Regression and Build workflows (K-2, K-3, K-8)

Task 3, commit `c5fc0c45` (`ci: run the regression suite nightly`): `.github/workflows/regression.yml` as design Part B (cron 05:17 UTC and dispatch, read-only, 345 minutes, the sandbox required, Build's full apt list and AppArmor step, the pinned Rust and the toolchain check, a main-only cache with `cache-on-failure`, `cargo test --all-features --locked --no-fail-fast`, then the desktop release lint). It runs only once merged (F-11); Task 6's Build regression run checks the same commands first.

Task 4, this checkpoint's commit (`ci: dispatch Build with a suite and platforms`): `.github/workflows/build.yml` as design Part C. Dispatch inputs `suite` (`ci` default, `regression`) and `platforms` (`all` default, or one target); a `matrix` job chooses the entries; per-job timeouts (120 or 345 minutes); no credentials, no cache, no release build; the pinned Rust and the toolchain check; the CI suite's steps (fmt on Linux x86_64, no-GPUI check, clippy, `--test e2e`) and the regression suite's step each report on their own; the desktop release lint in both. Two small additions: `run-name: Build (<suite>, <platforms>)` and a 5-minute timeout on the `matrix` job.

Checks: `actionlint` 1.7.12 with `shellcheck` 0.11.0 on the path, no finding on all three workflows; the `matrix` script run locally for `all`, one target and an unknown value (four entries, one, exit 1).

The push of these commits starts CI runs on the branch (they lint and run `e2e`; neither Regression nor Build runs on push). Next: Task 5a, AGENTS.md and the area table.