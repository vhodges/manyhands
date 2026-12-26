---
slug: vh-ewntb
queue: implementation
priority: 20
worker: Dijkstra <noreply@manyhands.invalid>
worker_since: 2026-12-26T15:21:40Z
id: 01MA4DFZGECDNYK22M05QARWG2
title: Six desktop scheduler and keyboard tests fail under load
type: defect
status: merge_approved
project: manyhands
team: core
manyhands_managed: true
manyhands_kind: ticket
---
Filed from Wave 08 Cycle 03 (vh-necew, `01M6RAA5FF2FN3M52QS8TW409W`) with the owner's go-ahead on 2026-12-18 (Cycle 03 decisions 3 and 13). Cycle 03's regression profile, `.config/nextest.toml`, retries these six tests up to twice and names this ticket beside them; the retry entry goes when this is fixed.

Six tests of the desktop binary (`--bin manyhands`) fail under load and pass alone by exact name: `desktop::services::scheduler::attention_answer_tests::check_now_failure_becomes_attention`, `desktop::services::scheduler::attention_tests::unlock_after_cancelled_prompt`, `desktop::services::scheduler::entity_tests::the_stored_outcome_and_shared_copy_are_kept`, `desktop::services::scheduler::loop_tests::user_job_waits_for_retirement`, `desktop::view::keyboard_tests::shell::polling_journey::polling_keyboard` and `desktop::view::keyboard_tests::editing::edit_the_mode_key_save_and_done_by_keyboard_alone`.

Evidence: the 2026-12-14 full suite (docs/plans/2026-12-13-wave-07-cycle-08b-running-the-factory-execution.md:299: the first five failed, each passed alone), the 2026-12-11 fast tier (docs/plans/2026-12-11-wave-07-cycle-07b-harnesses-and-logins-execution.md:122: the four scheduler tests and the editing keyboard test), and vh-necew's comment of 2026-11-23 (the editing keyboard test failed once in a fully parallel desktop run and passed 3 of 3 alone at 7.6 s to 7.8 s; `check_now_failure_becomes_attention` waits through `World::settle`, which is timing-based).

Expected: each passes under load without a retry. AGENTS.md's Testing Strategy says no real waits: inject the clock or wait on a condition instead of wall time. Then remove the six from the retry entry in `.config/nextest.toml` and check them under the regression profile (`cargo nextest run --profile regression --all-features --locked -E '<the six>'`, and once in a whole regression run).