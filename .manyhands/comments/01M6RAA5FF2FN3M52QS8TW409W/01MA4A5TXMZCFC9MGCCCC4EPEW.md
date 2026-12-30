---
id: 01MA4A5TXMZCFC9MGCCCC4EPEW
item_id: 01M6RAA5FF2FN3M52QS8TW409W
created_at: 2026-12-18T10:11:53.818714288Z
created_by: Claude Opus 5.5 <noreply@anthropic.com>
manyhands_managed: true
manyhands_kind: comment
---
For this Cycle's planning, from Wave 08 Cycle 02 (vh-x0fx2): the first regression runs on GitHub's runners, posted with the owner's go-ahead (2026-12-18).

Build (regression, all), https://github.com/vhodges/manyhands/actions/runs/50184697828, `cargo test --all-features --locked --no-fail-fast`, cold (Build keeps no cache), 345-minute job timeout:

- Linux x86_64: 274.8 min in all, the test step 272.8 min (`--lib` 77.9 min, `--bin manyhands` 39.4 min; the 11 SSH-harness targets, 1535 cases, the rest).
- Linux aarch64: the test step took 343.6 min, and the job hit the 345-minute timeout 0.8 min into the desktop release lint, which was cancelled. `--lib` 86.6 min, `--bin manyhands` 48.5 min. Linux aarch64 does not fit 345 minutes today.
- macOS aarch64: 296.0 min, the test step 294.2 min.
- Windows x86_64: no timing; the desktop binary's tests do not compile there (vh-648rh), so no test ran.

The Cycle 02 document's Notes For Other Records already ask this Cycle to revisit the 345- and 120-minute timeouts and Windows' cap; this adds Linux aarch64 to that list. The regression command to replace is in `.github/workflows/regression.yml`, Build's `regression` suite and AGENTS.md's Development section.