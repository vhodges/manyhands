---
id: 01M9HK2B65HA7BXT3ZE3BSJKJG
item_id: 01M91AMB7EBV4A8Z83CFEEZSVY
created_at: 2026-12-11T03:41:40.121232145Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Checkpoint after Tasks 7 and 8, 2026-12-10. Branch at `7fdd1321` (published with this comment); main is still merged in, and Cycle 06c has not merged yet. Details, test names and rulings are in the execution ledger.

Task 7 (`53eb6d33`, `49fa860e`): `factory check`. It starts a scratch worker's sandboxes in a system temporary folder and reports K-13's 18 checks in order, with their skips, and the Nix trust query. U-5 is settled on this machine: `nix store info --json` answers trusted, so `nix_daemon = true` fails the check, as designed. The new verb has its catalog entry, schema, golden and D-5 row, and the CLI's verb count goes from 99 to 100. The four items carried from Task 6a are done: the scratch worker is shared with the test gate, the host's addresses are read and prohibited, the probe's report is read from its own output, and only fixed reasons are published. Amendment A-4: the `sandbox` check uses the pack-shaped sandbox, since the builder runs a prepare or pack sandbox's own stage. The review found one Critical (the Linux-only module was not gated, so Windows and macOS would not compile) and one Important (no test showed that a probe finding fails its check); both were fixed in one round, along with five small Minors.

Task 8 (`693fc958`): `factory run` gets its real sandbox host. After the folder checks and before the lock, it runs the same checks as `factory check`, never for `--dry-run`, and refuses with the new `sandbox_unavailable` (blocked, exit 3). Its published reason names only the tool or the check that failed, never a probe finding, a path or an address. The host is built from exactly what the check was given, and the set of runnable harnesses goes to the run, the dry run and `factory status`. Review: approved with no fix needed; its Minors are in the ledger for the final review. `--once` and `--until-idle` stay with whichever of Cycles 06c and 07 merges second.

Tests run, by exact name only, with static gates clean after each task. The Windows and macOS builds are checked by reading only, since no non-Linux standard library is installed here; this Cycle's gating needed two fixes, so the final review will audit every cfg, and native CI after merge would confirm it. Next: Task 9, the end-to-end test of a sandboxed run that publishes its work, and the document amendments.