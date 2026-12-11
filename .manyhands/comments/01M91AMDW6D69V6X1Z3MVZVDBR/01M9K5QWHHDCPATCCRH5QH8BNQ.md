---
id: 01M9K5QWHHDCPATCCRH5QH8BNQ
item_id: 01M91AMDW6D69V6X1Z3MVZVDBR
created_at: 2026-12-11T18:27:26.449242213Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Note from Wave 07 Cycle 07b (vh-d0s9y), whose documents the owner approved on 2026-12-11 (its decision 17): docs/Cycles/wave-07-cycle-07b-harnesses-and-logins.md (01M9JY3DV8BSM0BKMG35XHZYMT) and its design and plan. Nothing has landed yet; names are as planned.

Its obligations on Cycle 08:

1. factory check gains the definition and key checks (Cycle 07b's decision 6), after Cycle 07b's harness and login checks, in the same factory_check data; factory check takes no --repo and needs no factory setup today, so those checks are skipped before setup.
2. This project's factory.toml names the home_sources its workers need ([harness.<name>] home_sources; for a built-in they must lie in the harness's own folders, and a harness's credential files are refused).
3. Cycle 08's journeys with real harnesses are the first real runs and first finished sign-ins of Codex and OpenCode: they record whether the built-in commands, error events and rate-limit patterns match what each harness prints (a [harness.codex] or [harness.opencode] table can adjust them, Cycle 07b's decision 7), and whether Claude Code exits non-zero when a usage limit ends a run (its U-2).

Also from Cycle 07b: the built-in harnesses are claude, codex and opencode; an agent whose harness has no program or no login is paused harness_unavailable; factory login --harness <name> signs a harness in at the operator's terminal; a refused login makes runs count until the operator signs in again and clears the stuck tickets (its decision 16).