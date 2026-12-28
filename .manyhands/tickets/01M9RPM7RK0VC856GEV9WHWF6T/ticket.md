---
slug: vh-k5y25
priority: 8
assignee: Vince Hodges <vince@imbas.ca>
queue: implementation
id: 01M9RPM7RK0VC856GEV9WHWF6T
title: Run the fast test tier inside a factory worker and report
type: task
status: merge_ready
closed_at: 2026-12-14T14:33:24Z
closed_by: Manyhands Factory <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: ticket
---
Run AGENTS.md's fast tier (Development, step 1) in this worker, through Devenv, with `MANYHANDS_REQUIRE_SANDBOX=0` and `--no-fail-fast`, and report the results. Change no code and no test.

The whole tier takes over two hours, and in an earlier run Claude Code ended a background test command at 30 minutes. So run it in pieces that each finish well inside that limit: each integration target on its own, and the `--lib` tests split by top-level module filters (the last piece takes the rest, with `--skip` for the modules already run), keeping `--skip repository::local_sync::` on every `--lib` piece. Run the pieces one after another, never two at once.

Report in a comment:
- for each piece, its command, how long it took and its result;
- each failing test by name, with its first assertion or panic line, rerun once alone, saying whether it passed alone;
- how many tests skipped through `sandbox_or_skip`;
- the result of `factory::stage_tests::the_probe_sees_the_host`.

Then set `review_ready`.

What this ticket stages (Wave 07 Cycle 08b, vh-w8n63): Cycle 08's obligation that the fast tier be run in a worker (its decision 15). Each failure seen only in a worker becomes a finding.