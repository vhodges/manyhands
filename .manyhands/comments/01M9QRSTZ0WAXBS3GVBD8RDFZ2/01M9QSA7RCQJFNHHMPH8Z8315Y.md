---
id: 01M9QSA7RCQJFNHHMPH8Z8315Y
item_id: 01M9QRSTZ0WAXBS3GVBD8RDFZ2
created_at: 2026-12-13T13:26:16.815482263Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Review-ready, 2026-12-13. Branch at 42bf13ff (published), cut from main e70c5f73. Three commits:

1. cbdee0e4: the flake's source filter admits `.json` under `src/` and, for the desktop only, `.png` under `src/desktop/brand/`; two cases added to `packaging/nix/tests/source-filter.nix` (Cycle 08b's named edit E-1, approved).
2. cc034398: `devenv.yaml` input `manyhands` pinned to cbdee0e4; `devenv.nix` adds its `manyhands-cli` on Linux only; `devenv.lock` (new nodes `manyhands` and `nixpkgs_2`; no locked revision moved); one AGENTS.md bullet.
3. 42bf13ff: the AGENTS.md bullet now says not to run the pinned build on this machine's own registry (from the review).

Checks: red first, the policy check failed at evaluation with the two cases and the unchanged filter (and the committed revision evaluated); green, `nix build .#checks.x86_64-linux.source-policy` and `nix build .#manyhands-cli` (2 min 48 s, licence notices included) to /nix/store/kk17nznyha9a1c6k5bbmcisvw74g6lvx-manyhands-cli-0.2.2; in the worktree's Devenv shell `manyhands-cli` resolves to that same path; `devenv shell -- cargo check --all-features --locked` passed. No Rust changed, so the static gates and the test tiers were not run (AGENTS.md). The desktop package was not built.

Independent review (Sonnet): no Blocking; Important: the pinned build shadows a bare `manyhands-cli` in the Devenv shell (answered by commit 3), and the pin must stay reachable: close this ticket only with `ticket close`'s true merge, never a squash or rebase; Minor: the filter's `src/` prefix is redundant but clear, only positive cases were added (the approved edit), the desktop package was not built.

Asks the owner: approve, then `ticket close` (which merges it into main). Cycle 08b's Task 2 follows: deckhand's checkout of main and its Devenv shell.