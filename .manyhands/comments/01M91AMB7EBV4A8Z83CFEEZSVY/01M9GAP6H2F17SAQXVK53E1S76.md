---
id: 01M9GAP6H2F17SAQXVK53E1S76
item_id: 01M91AMB7EBV4A8Z83CFEEZSVY
created_at: 2026-12-10T15:55:58.862460866Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Checkpoint after Tasks 1 to 3, 2026-12-10. Branch at `93fb7f78` (published); main `c21a5394` is still merged in. Every task was reviewed by a fresh reviewer; Tasks 2 and 3 on the most capable model. Details, test names and rulings are in docs/plans/2026-12-09-wave-07-cycle-07-workers-sandbox-execution.md.

Task 1 (`2e68ad2c`): `Tools::find` for bwrap, pasta and `ip`; Devenv gains bubblewrap, passt and iproute2 and sets `MANYHANDS_REQUIRE_SANDBOX=1` (`devenv.lock` unchanged); the Build workflow installs the three and lifts Ubuntu's user-namespace restriction; AGENTS.md's sentence (decision 15); the test gate `sandbox_or_skip`. Review: approved, four Minors deferred.

Task 2 (`aadbd2d3`, `6c018c61`): the worker's side writes a pack of whole objects (decision 2) with a SHA-1 trailer (decision 9), and the dispatcher scans every entry before indexing, refusing `pack_delta`, `object_too_large` (512 MiB) and `inflated_too_large` (4 GiB in all); a worker's fault leaves an empty pack, flagged rather than waited on. E-10 applied: "a corrupt body" now answers `pack_delta` and "a truncated pack" `pack_malformed`; "a flipped checksum byte" is unchanged. Review found one Important (the depth bound bypassable through a shared subtree), fixed in one round by judging each tree by its height.

Task 3 (`d288e484`, `e845e3de`): `factory.toml`'s `[harness.<name>]` tables (decision 12), `sandbox_paths` with the canonical refusals of decision 13, `nix_daemon` (decision 17); the run request's harness and model; the `harness_unavailable` pause (decision 7), off unless the dispatcher is given the set of runnable harnesses. Review found one Important (which harness programs count as runnable judged the host's view, not the sandbox's), fixed in one round.

Tests run, by exact name only: each task's new tables (red first) and the existing tests the tasks touch, among them `factory::restart_tests::each_step_finishes_once` and `factory::end_to_end_tests::implement_refuse_and_park`; static gates clean after each task. The fast tier and the SSH targets run once, at Task 10. Builds are taken in turns with Cycle 06c's session. Next: Task 4, the sandbox builder and the seccomp program.