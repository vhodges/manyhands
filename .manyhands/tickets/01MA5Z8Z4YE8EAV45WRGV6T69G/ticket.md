---
slug: vh-w0nd1
id: 01MA5Z8Z4YE8EAV45WRGV6T69G
title: 'The factory fails under core.autocrlf=true: 24 tests'
type: defect
status: open
project: manyhands
team: core
manyhands_managed: true
manyhands_kind: ticket
---
Filed from Wave 08 Cycle 04 (vh-bj81s, `01MA4X8FVDZ4VH3KHZMAE4Q3Q6`) with the owner's go-ahead on 2026-12-19 (that Cycle's decision 11): the factory's sensitivity to `core.autocrlf=true` is left out of the Cycle, which fixes setup, closure and retirement under that setting.

Evidence: the regression profile run on Linux with `core.autocrlf=true` in Git's configuration (an `XDG_CONFIG_HOME` holding `git/config` with `[core] autocrlf = true`), main `6921dafe`, 2026-12-18: 24 factory tests fail that pass without it. `factory::worker_tests`: `the_clone_is_local_only_and_commits_as_the_worker`, `a_rate_limited_host_reports_it`, `a_workers_fault_packs_nothing`, `the_run_file_names_the_run`, `the_pack_out_holds_only_new_objects`, `an_ended_run_reports_its_end`, `the_test_hosts_end_as_told`; `factory::run_tests`: `after_a_run_publishes`, `the_tick_with_runs`, `letting_go`, `after_a_run_checks`, `before_a_run`; `factory::end_to_end_tests`: `review_approve_and_close`, `implement_refuse_and_park`, `sandboxed::a_sandboxed_run_publishes`; `factory::until_tests`: `neither_stops_a_dispatcher_without_them`, `until_idle_stops_when_nothing_is_left`, `once_stops_after_the_first_run`; `factory::act_tests`: `the_close_action`, `actions_after_a_run`; and `factory::stage_tests::stages_and_their_statuses`, `factory::clear_tests::clearing`, `factory::restart_tests::each_step_finishes_once`, `factory::rails_tests::the_rails`. The job's log is not kept; rerun the same way to see the panics.

Why it matters little now: the factory does not run on Windows (its dispatcher lock is Unix-only, `src/factory/lock.rs`, and its sandbox is Linux's), where Git for Windows sets `core.autocrlf=true` by default; on Linux and macOS the setting is rare. A factory host or worker clone with it set would still hit these.

Expected: find whether the factory's clones, packs and checks compare checked-out bytes with blobs (or with each other) without Git's filters, as the Cycle found for setup and closure, and either make them filter-aware or have the factory pin `core.autocrlf=false` in the clones it makes, with the reason in code. Check with the same run: the 24 pass.
