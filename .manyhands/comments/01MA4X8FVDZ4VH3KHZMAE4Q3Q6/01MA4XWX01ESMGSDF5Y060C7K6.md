---
id: 01MA4XWX01ESMGSDF5Y060C7K6
item_id: 01MA4X8FVDZ4VH3KHZMAE4Q3Q6
created_at: 2026-12-18T15:56:33.368032759Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Checkpoint 0, 2026-12-18: the Cycle is filed and its first step is done, ahead of its plan, by the owner's choice. Base: main `6921dafe`.

Owner decisions in chat, 2026-12-18: Wave 08 gains Cycles 04 (this ticket), 05 (vh-srrac: coverage, a smaller Windows and macOS test set, and a time watch on the nightly) and 06 (vh-smwk9: Windows and macOS speed); this Cycle folds in vh-nnt39's failures, vh-8wpw1, vh-8ntfh, vh-g2tw6, vh-fq505, vh-ve2se, vh-pb7rv and vh-2cp89; and Build's filter input and partitions come first, so that one run lists every failure before the plan is written. The Wave document's sections for Cycles 04 to 06 are drafted and go into its one save owed after the first nightly run under nextest.

Evidence for the plan, gathered before the change: all 235 Windows library failures of Build run 50295750329 were run on Linux with `core.autocrlf=true` (an `XDG_CONFIG_HOME` holding `git/config`): 232 passed and 3 failed, and those 3 pass without the setting (`repository::context_retirement::execution_tests::mutation_tests::acceptance_tests::retirement_d14_two_clone_new_same_id_edit_gets_a_new_materialization_intent`, `repository::closure::run_tests::pull_request::lifecycles::another_clone_reads_closing_after_its_poll` and `::a_ticket_after_its_merge`). So line endings explain only those 3, and the 145 that fail at `src/repository/local_sync/record_tests.rs:125` need a Windows run to show their error, which `observe_with` currently maps to `ExternalChange`.

The first step, `f3944d5a`: Build takes an optional `filter` input (a nextest filterset; regression only; one job per platform; no doctests or desktop release lint), and its regression suite runs as 6 jobs on Windows and 3 on macOS (`--partition count:k/n`), each with its own JUnit artifact `junit-<target>-<k>of<n>`; the doctests and the desktop release lint run in a platform's first job. AGENTS.md's CI section says how to use the filter. Checks: actionlint clean; the matrix step run locally for all, one platform, a filtered run, a filter with `suite=ci` (refused) and an unknown platform (refused); `cargo nextest list --partition count:k/6` gives 1,517, 1,512, 1,506, 1,498, 1,493 and 1,484 tests, 9,010 in all, the whole list. CI green: https://github.com/vhodges/manyhands/actions/runs/50331208751.

Dispatched with the owner's approval: Build (regression, all) https://github.com/vhodges/manyhands/actions/runs/50331970003 on `f3944d5a`, 11 jobs. Its failure lists are the plan's evidence.