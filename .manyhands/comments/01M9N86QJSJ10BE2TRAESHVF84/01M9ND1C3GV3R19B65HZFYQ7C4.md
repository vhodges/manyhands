---
id: 01M9ND1C3GV3R19B65HZFYQ7C4
item_id: 01M9N86QJSJ10BE2TRAESHVF84
created_at: 2026-12-12T15:13:14.526193932Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Note from Wave 07 Cycle 08 (vh-pv168), whose documents the owner approved on 2026-12-12 (its decision 12): Cycle document `01M9N9C2WCV8P1SW6ZHKQJKYV5` (docs/Cycles/wave-07-cycle-08-project-factory.md), design `01M9N9C7Z6RTP0WJ4SBKADQ9WK` and plan `01M9N9CD0PWWAE1BZ51ZDMHTJB`. Nothing of Cycle 08 has landed yet; names are as planned.

Its decisions that bind this Cycle: (2) the factory runs on the owner's machine as its own unprivileged account that the Nix daemon does not trust, which the owner sets up from the NixOS flake on their laptop, with nix_daemon = true so that workers run Cargo through Devenv; (3) tun = true gives the harness's sandbox /dev/net/tun; (4) implementer Claude Code on sonnet, reviewer OpenCode on openai/gpt-6.2-sol (the owner's ChatGPT login), closer Claude Code on sonnet, with OpenCode DeepSeek implementers to come; (8) factory check reads a passphrase key that ssh-agent does not hold as ok, since factory run asks for it at its terminal; (11) agents run factory check, status, follow, run --dry-run and the agent and queue reads alone, show and wait before factory stop and clear, and hand factory setup, login and run, and factory approve --digest, to the owner.

Its obligations on this Cycle:

1. Set up the factory under that account with nix_daemon = true, tun = true, the home_sources of Cycle 07b's obligation 2, a run_timeout_minutes that fits the implementer's checks (AGENTS.md's SSH targets alone take about 1 h 36 min here; the default is 180), and the worker roster of Cycle 06's decision 4 with names without spaces; approve Cycle 08's definitions there with factory approve --digest, since they land with Cycle 08's close and not by a definition write.
2. The first real runs settle Cycle 08's U-2 to U-5 (Devenv in a worker, the model names under the factory's logins, the harnesses reading the skill, worker names with spaces) and Cycle 07b's measurements: its U-2 and the rate_limit_event rule, whether each harness's events and rate-limit patterns match what it prints and its decision 15, how long an exported ChatGPT login lasts in OpenCode (its decision 21), and Codex only if the owner uses it. The fast tier in a worker is the first real test of the nested sandboxes beyond Cycle 08's design checkpoint, and tests that probe the host outside any sandbox run there inside the harness's own namespace and filter.
3. Before the hub journey, make the prompts serve a second repository (they name this repository's skill file by path, and MH-AGENT-003 wants a hub's prompts generic), and add serves to workflow.toml if this repository is the hub (no command writes it).
4. Remove loop mode, scripts/ticket-loop, the loop's half of AGENTS.md's sandbox-test sentence, AGENTS.md's Dogfooding Workflow exception for the loop and the operations reference's loop exception, once this project's tickets have run through the factory.
5. Revisit factory mode's rule that workers file no tickets once a real run shows a worker's ticket create passing the guard.