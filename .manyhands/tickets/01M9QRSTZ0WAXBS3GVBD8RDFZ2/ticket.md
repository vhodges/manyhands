---
slug: vh-v8ktz
parent: 01M9N86QJSJ10BE2TRAESHVF84
wave: '07'
id: 01M9QRSTZ0WAXBS3GVBD8RDFZ2
title: Fix the flake's source filter and pin a stable Manyhands build in Devenv for the factory
type: task
status: done
project: manyhands
team: core
closed_at: 2026-12-13T14:12:22Z
closed_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: ticket
---
Prerequisite of Wave 07 Cycle 08b (vh-w8n63), its Task 1 and design Part A (decisions 9 and 10, 2026-12-13): the factory runs a pinned, stable Manyhands build from this repository's own flake, through Devenv.

Problem: the flake cannot build `manyhands-cli` at main. `packaging/nix/source-filter.nix:37` admits only `.rs` files under `src/` besides a fixed list, but the CLI compiles in `src/repository/context_retirement/preserving_v2_catalog.json` and `historical_catalogs.json` (`historical.rs:26`, `:32`, since 2026-11-06), and the desktop `src/desktop/brand/manyhands.png` (`src/desktop/assets.rs:90`).

Change, in two commits:

1. The filter admits regular files under `src/` that end in `.json`, and, for the desktop only, `.png` under `src/desktop/brand/`. `packaging/nix/tests/source-filter.nix` gains two cases (Cycle 08b's named edit E-1): `src/repository/context_retirement/historical_catalogs.json` (CLI and desktop) and `src/desktop/brand/manyhands.png` (desktop only), red before the filter change. Checks: `nix build .#checks.x86_64-linux.source-policy`, and `nix build .#manyhands-cli`. This commit is published on the ticket's branch.
2. `devenv.yaml` gains an input `manyhands` at `github:vhodges/manyhands/<the first commit>`, pinned by revision in its URL; `devenv.nix` adds `inputs.manyhands.packages.${pkgs.stdenv.system}.manyhands-cli` to `packages` on Linux only (the flake builds only for Linux); `devenv update manyhands` writes `devenv.lock` (that input and its flake's `nixpkgs` only), committed; AGENTS.md's Development section gains one sentence: in the Devenv shell, `manyhands-cli` is the pinned build this project's factory account runs, and work on this machine's own registry uses a build of current main.

Checks: the Devenv shell's `manyhands-cli` resolves to the first commit's store path; `devenv shell -- cargo check --all-features --locked` still passes. No Rust changes, so the static gates and the test tiers are not required (AGENTS.md).

Out of scope: OpenCode (it stays the system's 2.2.1, Cycle 08b's R-17 withdrawn), the desktop package's other checks, and any release packaging.

Worked in normal mode by the planning session; an independent review of the diff, the owner's approval, then `ticket close`; no GitHub pull request (Cycle 08b's R-26).