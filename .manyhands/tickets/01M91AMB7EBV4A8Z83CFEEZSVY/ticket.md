---
slug: vh-pwd36
deps:
- 01M91AM8JV71BNVYGNJHXTCAPR
- 01M998ZXJGAAEKNPAT1NB1WRF9
cycle: '07'
wave: '07'
id: 01M91AMB7EBV4A8Z83CFEEZSVY
title: 'Wave 07 Cycle 07: Workers: sandbox, network, harnesses and logins'
type: cycle
status: open
project: manyhands
team: core
manyhands_managed: true
manyhands_kind: ticket
---
Wave 07 Cycle 07 (docs/Waves/wave-07-implementation-queues.md). Design: docs/RFC/implementation-queues.md (approved 2026-12-04, merged as 032c2ffc), section "Workers", and the sandboxed steps of "The dispatcher"; decisions 6, 15, 19 and 20. PRD: docs/PRD/implementation-queues.md (0.2, approved 2026-12-04), `MH-WORKER-001`, `MH-WORKER-002`, `MH-TRUST-001` and `MH-OPS-003`. Design ticket: vh-z9tge. Depends on Cycle 06b (vh-ydygm), which depends on Cycle 06 (split on 2026-12-07). Cycle 08 depends on it.

Scope:

- The bubblewrap sandbox, mounting by allow-list, with the environment cleared to an allow-list. The worker's clone and data directory are rebuilt from the pack inside it, and its results are packed inside a fresh one with no network.
- The network (decision 19): a new network namespace with pasta. A worker does not start without `pasta`.
- Each worker's own package caches and build output, kept between its runs; the Nix store is the only shared store (decision 20). Whether to remove configuration files from the caches before each run is decided at planning (RFC Risks).
- Harness profiles for Claude Code, Codex and OpenCode, and a custom harness from `factory.toml`; the rate-limit patterns.
- The harness home rebuilt for every run from the configured sources, keeping only the credential file from `logins/<harness>/`; `factory login --harness`.
- `factory check`, probing from inside the sandbox that keys, sockets, the home and the host's loopback services are absent; `factory follow`.

Out of scope: this project's definitions and skills (Cycle 08).

Acceptance: sandbox tests that run where `bwrap` and `pasta` exist and probe from inside; a harness home that holds nothing from an earlier run except the credential file; one real harness run on a test ticket in a scratch repository, recorded in the ticket.

Plan it with the planning-a-cycle skill against current main. Tests follow AGENTS.md's Testing Strategy: library tests first; no SSH case.