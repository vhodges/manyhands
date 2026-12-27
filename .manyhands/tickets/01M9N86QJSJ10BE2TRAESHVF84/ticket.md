---
slug: vh-w8n63
deps:
- 01M91AMDW6D69V6X1Z3MVZVDBR
cycle: 08b
wave: '07'
id: 01M9N86QJSJ10BE2TRAESHVF84
title: 'Wave 07 Cycle 08b: Running this project''s factory, the journeys, and retiring the ticket loop'
type: cycle
status: done
project: manyhands
team: core
closed_at: 2026-12-15T11:37:42Z
closed_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: ticket
---
Wave 07 Cycle 08b (docs/Waves/wave-07-implementation-queues.md), split from Cycle 08 (vh-pv168, `01M91AMDW6D69V6X1Z3MVZVDBR`) on 2026-12-12 by the owner's decision, made while Cycle 08 was planned (its decision 1). The dispatcher runs only the definitions on the published primary, and workers follow the skills on the ticket branches they work, which are cut from it, so this project's definitions and the factory-mode skill must reach main, as Cycle 08's close does, before any real journey. Design: docs/RFC/implementation-queues.md (approved 2026-12-04), sections "Skills and documents", "Related tickets" and "Required evidence"; decisions 16, 17 and 18. PRD: docs/PRD/implementation-queues.md, `MH-FACTORY-002`, `MH-WORKFLOW-003`, the End-to-End Acceptance Journeys and the Success Evaluation. Design ticket: vh-z9tge. Depends on Cycle 08.

Scope:

- This project's factory on the owner's machine, run by a dedicated, unprivileged account that Nix does not trust, which the owner sets up from the NixOS flake on their laptop (Cycle 08's decision 2): its `factory.toml` (the operator, the notify command, the worker roster of Cycle 06's decision 4, the `home_sources` of Cycle 07b's obligation 2, `nix_daemon = true`, `tun = true`, the timeouts), `factory setup` with the factory's own key and its access to the Git host, `factory login` for Claude Code and OpenCode, and `factory approve` of this project's definitions, the steps that need the owner at their terminal.
- This project's tickets worked from a queue to closure through the factory, and the PRD's seven journeys demonstrated with real harnesses, with one hub serving two repositories (the owner chooses the second repository and the hub).
- Cycle 07b's measurements: whether Claude Code exits non-zero when a usage limit ends a run (its U-2), a rate-limit rule from Claude's `rate_limit_event` line, whether each harness's events and rate-limit patterns match what it prints, and how long an exported ChatGPT login lasts in OpenCode (its decision 21). Codex only if the owner uses it.
- `scripts/ticket-loop`, the working-on-a-ticket skill's loop mode, AGENTS.md's loop sentences and the operations reference's loop exception removed, once this project's tickets have run through the factory.
- vh-0ry0a proposed for closure as superseded for factory agents (RFC decision 18), and vh-0tcrp checked for anything left after Cycle 03's update.

Out of scope: `factory check`'s definition and key checks, the `tun` setting, this project's definitions, the factory mode of the working-on-a-ticket skill and the `manyhands-factory` skill (Cycle 08).

Acceptance: the RFC's required evidence, recorded in the ticket from real runs: each PRD journey, and one hub serving two repositories. Simulated runs or fabricated evidence do not count.

Plan it with the planning-a-cycle skill against current main, once Cycle 08 has closed.