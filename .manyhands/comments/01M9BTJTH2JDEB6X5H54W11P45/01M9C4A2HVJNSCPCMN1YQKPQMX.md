---
id: 01M9C4A2HVJNSCPCMN1YQKPQMX
item_id: 01M9BTJTH2JDEB6X5H54W11P45
created_at: 2026-12-09T00:47:33.517806772Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Note from Wave 07 Cycle 06b (vh-ydygm), whose documents the owner approved on 2026-12-08 (its decision 4): docs/Cycles/wave-07-cycle-06b-running-and-publishing.md (`01M9BVVSK8RQ1N5RHNAC4R2MWA`) and its design and plan. Nothing has landed yet; names are as planned. Its "Explicit Exclusions And Downstream Obligations" lists these obligations on this Cycle:

1. Counting runs: a run's end (`exited`, `failed`, `interrupted`, `not_started`) and its outcome (`published`, `no_change`, `refused`, `parked`, `released`) are kept apart in the store; the rails count from them, and `release` runs and `not_started` runs count for nothing.
2. Parks: a parked ticket's work is at `refs/manyhands-factory/runs/<run>/`, and the store names the run, the reason and the path. `factory clear` publishes the operator's merge from the ticket's worktree in the factory clone with the factory's synchronization, adopting nothing else of the run (its new tickets were published at the park), then removes the worker record and publishes that.
3. Flags: a flagged ticket's run refs stay until `factory clear` removes them; the store keeps the refusal's rule, reason and subject for `factory status --id`.
4. Telling again: `factory clear` forgets the ticket's `flag:`, `park:` and `run:` subjects, so a later flag is told.
5. Letting go (06b's K-11) is called again by the `notify` action and when a ticket is stuck. 06b already lets go of a ticket whose agent no longer takes it, and of one its worker no longer chooses, so this ticket's "clearing the worker record when a ticket passes to a person" is 06b's for those cases.
6. The factory's synchronization (06b's K-2, which never merges) is the one the `close` action's preliminary publication uses.
7. Help and messages: `factory run --once` and `--until-idle`, `factory status --watch` and `--id`, and `factory stop --now` still say they arrive with Cycle 06b (catalog.rs:125-149, dispatcher.rs:532 and 997, cli-contract.md:219-221, help_root.json:3069-3111, tests/cli/factory.rs:2231 and 2389, tests/cli/exits.rs:29, the bin's dispatcher_tests.rs:556, 899 and 906). The owner chose to leave them to this Cycle, which rewrites each to name the Cycle that delivers it.
8. A run that waits for a person at `returned` (a `pack_out` that keeps failing), or for a repository `factory.toml` no longer lists, is ended `failed` by `factory clear` of its ticket.

Also for planning: a stop lets runs in progress finish (06b's R-25), so this Cycle's `--now` ends them; and the Minor findings 1 to 5 and 7 carried from Cycle 06 (comment `01M9BHBMXKRKER51560JSSVCYG` on vh-ydygm) are this Cycle's, item 6 staying as Cycle 06's decision 16 left it.