---
id: 01MA2WAEFK4KPMRMA2RPT4CH9J
item_id: 01M6RAA5FF2FN3M52QS8TW409W
created_at: 2026-12-17T20:50:30.511776017Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Hand-off from Wave 08 Cycle 02 (vh-x0fx2), approved 2026-12-17; its documents are on main (docs/Cycles/wave-08-cycle-02-ci-and-regime.md, "Notes For Other Records"). For this Cycle's planning:

- The regression command to replace with nextest is in three places: `.github/workflows/regression.yml`, Build's `regression` suite in `.github/workflows/build.yml`, and AGENTS.md's regime text (Cycle 02 design Part F).
- nextest must install on all four platforms within the workflows' read-only permissions (no secrets, `persist-credentials: false`).
- Once SSH cases run in parallel, revisit: Cycle 02's big-target rule (K-7, R-11: `mutation_remote` and `cli_remote` run only by case filters at review-ready), the 345- and 120-minute timeouts, and Windows' regression run, which may exceed GitHub's 360-minute cap until then (Cycle 02 L-6, decision 11).
- Owner decisions for this Cycle, 2026-12-17: a session implements it (it edits CI files and its acceptance is measured runs); nextest retries only the named known-flaky tests, each listed with its ticket; nextest runs the regression suite only, and everyday commands stay `cargo test`.