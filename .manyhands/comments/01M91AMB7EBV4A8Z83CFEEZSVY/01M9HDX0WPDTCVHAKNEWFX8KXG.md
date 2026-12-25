---
id: 01M9HDX0WPDTCVHAKNEWFX8KXG
item_id: 01M91AMB7EBV4A8Z83CFEEZSVY
created_at: 2026-12-11T02:11:22.661082681Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Checkpoint after Task 6b, 2026-12-10. Branch at `6c7b6770` (published with this comment); main is still merged in. Details, test names and rulings are in the execution ledger.

Task 6b (`4c26405f`, `c74f06e4`, `83baba17`, `8b4752ae`), test first with a design checkpoint: `nothing_outlives_a_run` (K-8's rows, now 18) was written first and failed against a stub `end`; four of its rows were green from the start, because they pin behaviour Task 6a had already built. Three of those four were shown to fail by deliberately breaking the code, and they stay as regression pins (ruling 6b-4). The checkpoint, on the most capable model, repeated F-15 4 and 5 and settled U-4 as seven more rows of `the_design_checkpoint`: a child spawned on a thread that ends is killed, every stage is spawned on the calling thread, and the build fails if the host ever becomes `Send`. It found one new fact: a SIGTERM sent to pasta makes it exit 0 without reaching the harness, so the host never sends pasta or its group a signal that can be caught. No finding changed K-8, K-7 or K-2 to K-4.

Then the code. `end` never blocks and does nothing on an ended run. For `prepare` and `pack` it sends SIGKILL to the stage's group. For the harness it sends SIGTERM to bwrap's process 1's group, then SIGKILL to pasta's group after the grace. A stage the host ended is never the worker's fault (R-24). `pack_out` has its injected deadline and ends a live run first. `Drop` for the host reaches every live run. Ruling 6b-1 is that a run ended by `pack_out` or `Drop` answers `prepare_failed` or `pack_failed` and starts nothing more. Ruling 6b-3 bounds the wait for a run's processes: if it runs out, `pack_out` fails rather than pack while processes remain.

The review found two Important gaps, both rows that were missing: an `end` landing just after `prepare` exits, which Cycle 06c's `stop --now` can hit within a second, and an `end` that finds pasta already exited. Both were added in one fix round, along with five small Minors; each new row was shown to fail by deliberately breaking the code. Tests run, by exact name: the three host tables, `restart_tests::each_step_finishes_once` (161 s, already slow before this Cycle) and `end_to_end_tests::implement_refuse_and_park`; static gates clean. Next: Task 7, `factory check`.