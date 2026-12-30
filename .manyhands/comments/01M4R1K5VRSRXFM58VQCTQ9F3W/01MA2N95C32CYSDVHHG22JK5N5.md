---
id: 01MA2N95C32CYSDVHHG22JK5N5
item_id: 01M4R1K5VRSRXFM58VQCTQ9F3W
created_at: 2026-12-17T18:47:27.950701653Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Hand-off from Wave 08 Cycle 01 (vh-4nrmr), approved 2026-12-17; its documents are on main (docs/Cycles/wave-08-cycle-01-golden-path-e2e.md, "Notes For Other Records At Approval"). For this Cycle's planning:

- Add `--test e2e` to the Build workflow's test list: a factory worker may not change CI files, so Cycle 01 leaves it to this Cycle.
- `cargo test --all-features --test e2e` links the desktop binary too, which counts against the ten-minute CI budget. The target needs only `manyhands-cli`, so consider running it without `--all-features`. Cycle 01's measurement comment on vh-4nrmr will have the numbers.
- `e2e` mounts `tests/support/ssh_harness.rs`, `ssh_privacy.rs` and `ssh_remote.rs`, so the rewritten path-to-tests table must select it for changes under `tests/support/ssh_*`.
- The SSH fixture's Git helpers inherit the test process's environment (Cycle 01 design, Risks), so a developer's own Git configuration can reach them in a local run.
- Whether Cycle 01's serial fallback (its decision 7) was taken: see vh-4nrmr's comments. If it was, `e2e` is an SSH-harness target.
- Cycle 01's record steps (the empty remote's two polls, a peer's ticket that exists only on its branch, `comment add` with a protected key) will report what the CLI actually answers in vh-4nrmr's review-ready comment: input for this Cycle's skills rewrite.