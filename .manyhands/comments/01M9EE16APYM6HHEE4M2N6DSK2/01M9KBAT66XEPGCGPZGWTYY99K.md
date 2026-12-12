---
id: 01M9KBAT66XEPGCGPZGWTYY99K
item_id: 01M9EE16APYM6HHEE4M2N6DSK2
created_at: 2026-12-11T20:04:57.725318468Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Checkpoint after Task 3, 2026-12-11: Tasks 1 to 3 complete, each reviewed by a fresh reviewer on the most capable model.

Task 1 (41c6615e..65dcb339): the built-in profiles for claude, codex and opencode and the [harness.<name>] keys; regex as a direct dependency (Cargo.lock changed by one line); invalid_pattern and invalid_variable (23 problem codes). Review clean; ruling T1-1: the binary's harness_unavailable status test was red from 65dcb339 until Task 2's E-4 (claude became runnable without a login until Task 2's rule).

Task 2 (d54249b1..47b729c5): the refusal of unsafe home_sources and the runnable set needing program, sources and kept login. One fix round: a not-yet-existing credential file under a linked ~/.claude is now checked on its resolved path too. Ruling T2-1: the refusal is stricter than K-4's words in two places, as prepare's binds need.

Task 3 (4e572481..9c764742): the harness home filled inside prepare (copies, links as links, rewrite, the shared login's links, the cleared caches) and OpenCode's import in prepare. Review clean.

Tests by exact name, all green; the real-sandbox rows ran under Devenv, not skipped; static gates clean after each task. Minor review findings are carried to the final review in the ledger (docs/plans/2026-12-11-wave-07-cycle-07b-harnesses-and-logins-execution.md). Next: Task 4, the login in a run, test-first with a design checkpoint on the token's hand-over.