---
slug: vh-pwd36
deps:
- 01M91AM8JV71BNVYGNJHXTCAPR
- 01M998ZXJGAAEKNPAT1NB1WRF9
cycle: '07'
wave: '07'
id: 01M91AMB7EBV4A8Z83CFEEZSVY
title: 'Wave 07 Cycle 07: Workers: sandbox, network and the host'
type: cycle
status: done
project: manyhands
team: core
closed_at: 2026-12-11T11:25:15Z
closed_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: ticket
---
Wave 07 Cycle 07 (docs/Waves/wave-07-implementation-queues.md). Split on 2026-12-09 by the owner's decision, made while the Cycle was planned (its decision 1): this Cycle builds the sandbox, the network and the host that runs workers, and Cycle 07b (vh-d0s9y, `01M9EE16APYM6HHEE4M2N6DSK2`) the built-in harnesses, the harness home, `factory login` and `factory follow`. Design: docs/RFC/implementation-queues.md (approved 2026-12-04), section "Workers", the sandboxed steps of "The dispatcher" and its amendments by Cycles 06 and 06b, and decisions 6, 19 and 20. PRD: docs/PRD/implementation-queues.md, `MH-WORKER-001`, `MH-TRUST-001`, `MH-TRUST-003` and `MH-OPS-003`. Design ticket: vh-z9tge. Depends on Cycles 06 and 06b (closed). Cycles 07b and 08 depend on it.

Scope:

- The bubblewrap sandbox, mounting by allow-list, with the environment cleared to an allow-list. The worker's clone and data directory are rebuilt from the pack inside it, and its results are packed inside a fresh one; both with no network. The sandbox neither mounts the factory directory nor sets `MANYHANDS_FACTORY_DIR` (Cycle 06's obligation).
- The network (decision 19): the harness's sandbox in a new network namespace with pasta. A worker does not start without `bwrap` and `pasta`.
- The sandbox host behind Cycle 06b's `WorkerHost` and `WorkerRun`: the worker's side run in the sandbox, the harness unable to write `exchange/<worker>/out/run`, no process on the worker's side outliving its run, a `pack_out` that first ends a harness still running, and Cycle 06c's `WorkerRun::end`.
- Each worker's own package caches and build output, kept between its runs; the Nix store is the only shared store (decision 20). Whether to remove configuration files from the caches before each run is decided at planning (RFC Risks).
- Bounding the returned pack before it is indexed (Cycle 05's obligation 9, Cycle 06b's decision 3), as this Cycle's decision 2 chose: the worker's side writes a pack with no deltas, and the dispatcher refuses a delta and bounds the inflated size while it reads the pack.
- A custom harness from `factory.toml` (an argument list with `{prompt}`, `{model}` and `{worktree}`) and the sandbox's extra read-only paths, with the code that reads them; one log per run under `logs/`.
- `factory run` given the sandbox host, and `--once` and `--until-idle` made available once Cycle 06c has built them.
- `factory check`'s sandbox probes: from inside the sandbox, that keys, sockets, the home and the host's loopback services are absent.
- Devenv provides bubblewrap and passt, and the native Build workflow's Linux jobs install them (this Cycle's decision 4).

Out of scope: the built-in profiles for Claude Code, Codex and OpenCode, the rate-limit patterns, the harness home and its credential file, `factory login`, `factory follow`, `factory check`'s harness and login checks, and the real harness run (Cycle 07b); the rails (Cycle 06c); this project's definitions and skills (Cycle 08).

Acceptance: sandbox tests that run where `bwrap` and `pasta` exist and probe from inside, required under Devenv (decision 4); a run through the sandbox host with a scripted custom harness; the pack's bounds refusing a delta and an oversized pack; AGENTS.md's local gate.

Plan it with the planning-a-cycle skill against current main. Tests follow AGENTS.md's Testing Strategy: library tests first; no SSH case.