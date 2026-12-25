---
slug: vh-d0s9y
deps:
- 01M91AMB7EBV4A8Z83CFEEZSVY
- 01M9BTJTH2JDEB6X5H54W11P45
cycle: 07b
wave: '07'
id: 01M9EE16APYM6HHEE4M2N6DSK2
title: 'Wave 07 Cycle 07b: Workers: harnesses, harness homes and logins'
type: cycle
status: done
project: manyhands
team: core
closed_at: 2026-12-12T12:06:40Z
closed_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: ticket
---
Wave 07 Cycle 07b (docs/Waves/wave-07-implementation-queues.md), split from Cycle 07 (vh-pwd36, `01M91AMB7EBV4A8Z83CFEEZSVY`) on 2026-12-09 by the owner's decision, made while Cycle 07 was planned (its decision 1). Design: docs/RFC/implementation-queues.md (approved 2026-12-04), section "Workers" (harnesses, the harness home), "Safety rails, notices and operating commands" (`factory check`, `factory login`, `factory follow`) and decision 15. PRD: docs/PRD/implementation-queues.md, `MH-WORKER-001` (the harness's skills, plugins and settings copied fresh), `MH-WORKER-002`, `MH-OPS-002` (rate limits), `MH-OPS-003` and `MH-TRUST-001`. Design ticket: vh-z9tge. Depends on Cycle 07 (its sandbox host) and Cycle 06c (vh-0z35y, whose `RunEnd::RateLimited` this Cycle's host reports). Cycle 08 depends on it.

Scope:

- Built-in harness profiles for Claude Code, Codex and OpenCode: the command, the model, the home variables, the credential file, the rate-limit patterns and the login command. The custom harness's rate-limit patterns in `factory.toml`. The host reports a run a rate limit ended as Cycle 06c's `RunEnd::RateLimited`.
- The harness home rebuilt for every run from the skill, plugin and settings sources named in `factory.toml`, with the paths in them rewritten, keeping only the harness's credential file from `logins/<harness>/`, shared by that harness's workers (decision 15).
- `factory login --harness`, in the sandbox with an otherwise empty home, by sign-in flows that need no browser on the factory's machine, since the factory runs mostly on a headless server (Cycle 07's decision 3).
- `factory check`'s checks of the harnesses, their logins, the definitions and the key, beside Cycle 07's sandbox probes; `factory follow [--worker <name>]`.
- One real harness run on a test ticket in a scratch repository.

Out of scope: the sandbox, the network, the host, the pack bounds, the custom harness's command, per-run logs and `factory check`'s sandbox probes (Cycle 07); the rails and the backoff (Cycle 06c); this project's definitions and skills (Cycle 08).

Acceptance: a harness home that holds nothing from an earlier run except the credential file; the profiles' commands, home variables and rate-limit patterns as library tests; one real harness run on a test ticket in a scratch repository, recorded in the ticket.

Plan it with the planning-a-cycle skill against current main. Tests follow AGENTS.md's Testing Strategy: library tests first; no SSH case.