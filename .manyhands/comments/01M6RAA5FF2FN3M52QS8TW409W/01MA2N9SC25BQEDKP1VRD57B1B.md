---
id: 01MA2N9SC25BQEDKP1VRD57B1B
item_id: 01M6RAA5FF2FN3M52QS8TW409W
created_at: 2026-12-17T18:47:48.51213946Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Hand-off from Wave 08 Cycle 01 (vh-4nrmr), approved 2026-12-17; its documents are on main (docs/Cycles/wave-08-cycle-01-golden-path-e2e.md, "Notes For Other Records At Approval"). For this Cycle's planning:

- The new `e2e` target is an ordinary libtest target that mounts `tests/support/ssh_harness.rs` and calls `ssh_harness::signals::run_case` around each journey. A change to the harness for nextest's protocol must keep `signals::run_case` usable from a libtest target.
- If Cycle 01 took its serial fallback (its decision 7; see vh-4nrmr's comments), `e2e` is one more `harness = false` SSH-harness target for nextest's protocol, with five cases named like libtest tests (`golden_path::the_golden_path` and so on).