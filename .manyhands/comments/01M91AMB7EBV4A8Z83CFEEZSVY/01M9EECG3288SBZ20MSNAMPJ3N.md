---
id: 01M9EECG3288SBZ20MSNAMPJ3N
item_id: 01M91AMB7EBV4A8Z83CFEEZSVY
created_at: 2026-12-09T22:22:06.19858567Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Planning checkpoint, 2026-12-09: research done and the owner's first decisions. Nothing is drafted yet.

Base: main `88d0d891`, merged into this ticket's branch at `e0462ff9` (pushed). Four read-only research passes covered Cycle 06b's worker interfaces as landed (`src/factory/worker.rs`), `scripts/ticket-loop`, the PRD and RFC obligations, the 06 and 06b planning records with their execution ledgers, Cycle 06c's ticket, and the platform (bwrap 0.12.0 is on this machine's PATH only through the Claude Code and Codex wrappers; pasta is in neither the host, Devenv nor CI; nixpkgs has it as `passt`).

Product-owner decisions, 2026-12-09:

1. **Two Cycles.** This Cycle keeps the sandbox, the pasta network, the host, the pack bounds, a custom harness from `factory.toml`, per-run logs, `factory run`'s host and `factory check`'s sandbox probes. Cycle 07b (vh-d0s9y, `01M9EE16APYM6HHEE4M2N6DSK2`, created today) takes the built-in profiles, the rate-limit patterns, the harness home and credential file, `factory login`, `factory follow` and the real harness run. Cycle 08 (vh-pv168) now depends on 07b too, and the Wave 07 document has both sections.
2. **The returned pack has no deltas.** The worker's side writes a pack of whole objects; before indexing, the dispatcher reads it once, refuses any delta and bounds the inflated size as it inflates. `flate2`, already in Cargo.lock, becomes a direct dependency.
3. **`factory login` uses sign-in flows that need no browser on the factory's machine** (device code or a pasted code), since the factory runs mostly on a headless server; the host's network was also acceptable. Carried to 07b.
4. **Devenv and CI provide bubblewrap and passt.** Sandbox tests skip with a note where the tools are missing, except under Devenv, where a missing tool fails them; the Build workflow's Linux jobs install both.
5. **Configuration files are removed from a worker's kept caches before each run** (a fixed list: Cargo's `config`, `config.toml` and credentials files, npm's `.npmrc`).
6. **`factory run` refuses to start without bwrap or pasta,** with a new code, before any poll; `--dry-run` still works and `factory check` reports the same.
7. **An agent whose harness this machine lacks is paused** with a new pause reason, rather than its runs failing.

Agreed with Cycle 06c's planning (vh-0z35y): 06c defines `WorkerRun::end(grace)` and `RunEnd::RateLimited`; this Cycle's host implements `end`, and 07b's reports `RateLimited`. 06c owns `run_timeout_minutes`, `max_runs` and `rate_limit_backoff_minutes`. This Cycle wires `Dispatcher::with_host` and makes `--once` and `--until-idle` available once 06c has built them. This Cycle changes `RunRequest`, `pack_worker` and the exchange's indexing, and no store tables; whichever Cycle lands second merges `config.rs` and `worker.rs`.

Next: the owner's go-ahead to write the Cycle document, design and plan.