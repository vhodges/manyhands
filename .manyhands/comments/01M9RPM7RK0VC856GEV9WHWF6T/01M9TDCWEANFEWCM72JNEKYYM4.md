---
id: 01M9TDCWEANFEWCM72JNEKYYM4
item_id: 01M9RPM7RK0VC856GEV9WHWF6T
created_at: 2026-12-14T13:55:41.147216099Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Fast tier run in this worker (`devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --no-fail-fast …`, abbreviated `T` below). Build done first with `--no-run`; times are test runs only. Pieces ran one after another. No code or test changed.

**Result: 5 failures, all tests of every other piece passed.** Four failed only under the 2108-test desktop run and pass alone; one (`harnesses_and_sandbox_paths`) fails alone and is a real worker-only finding.

Pieces (command is `T` plus the part shown; every `--lib` piece also carries `--skip repository::local_sync::`):
| piece | args | time | result |
| --- | --- | --- | --- |
| bins | `--bins` | 2094 s | FAILED: manyhands 2104 pass, 4 fail; manyhands-cli 414 pass |
| canonical_foundation | `--test` | 1 s | ok |
| cli | `--test` | 358 s | ok |
| discovery_rebuild | `--test` | 46 s | ok |
| drafts | `--test` | 4 s | ok |
| journal_rejection | `--test` | 13 s | ok |
| key_material | `--test` | 15 s | ok |
| key_storage | `--test` | 1 s | ok |
| local_authoring | `--test` | 80 s | ok |
| mutation_bridges | `--test` | 143 s | ok |
| mutation_confirmation | `--test` | 167 s | ok |
| mutation_contract | `--test` | 36 s | ok |
| mutation_relationships | `--test` | 14 s | ok |
| mutation_replay | `--test` | 688 s | ok |
| read_boundary | `--test` | 15 s | ok |
| read_characterization | `--test` | 1 s | ok |
| read_comments | `--test` | 14 s | ok |
| read_contract | `--test` | 22 s | ok |
| read_credentials | `--test` | 9 s | ok |
| read_items | `--test` | 87 s | ok |
| read_relationships | `--test` | 9 s | ok |
| read_repository | `--test` | 19 s | ok |
| read_status | `--test` | 17 s | ok |
| recovery_foundation_gate | `--test` | 23 s | ok |
| remote_reservation | `--test` | 6 s | ok |
| repository_enablement | `--test` | 57 s | ok |
| session_credentials | `--test` | 0 s | ok |
| shared_key_registry | `--test` | 10 s | ok |
| lib canonical | `--lib -- canonical::` | 0 s | ok (6) |
| lib drafts | `--lib -- drafts::` | 1 s | ok (70) |
| lib factory | `--lib -- factory::` | 1077 s | FAILED: 248 pass, 1 fail, 1 ignored |
| lib forge | `--lib -- forge::` | 1 s | ok (4) |
| lib results | `--lib -- results::` | 0 s | ok (50) |
| lib runtime | `--lib -- runtime::` | 0 s | ok (1) |
| lib repository::remote | `--lib -- repository::remote::` | 672 s | ok (504) |
| lib repository::closure | same pattern | 672 s | ok (304) |
| lib repository::promotion | same | 669 s | ok (247) |
| lib repository::mutation | same | 95 s | ok (224) |
| lib repository::context_retirement | same | 410 s | ok (162) |
| lib repository rest | `repository::` with `--skip` of the five above | 449 s | ok (535) |
| lib rest | `--skip` of every module above | 1 s | ok (0 left) |

Other notes: the first try at one `--lib -- repository::` piece was cut off by the 2 h background limit (not a test failure), so it was redone as the six pieces above. `--bins` alone took 35 min, over the 30 min guidance; it ran to the end here. Piece commands came from a script that ran them sequentially; logs are in the worker's /tmp only.

Failures (first panic line; rerun alone with `--exact`):
1. `desktop::services::scheduler::attention_answer_tests::check_now_failure_becomes_attention`: `src/desktop/services/scheduler_attention_answer_tests.rs:106:5: assertion left == right failed, left: Some(Queued), right: Some(Idle)`. Passed alone (5.6 s).
2. `desktop::services::scheduler::loop_tests::user_job_waits_for_retirement`: `scheduler_loop_tests.rs:1208:5: the user job runs before the rest of the loop; left: [ContextRetire, IndexRefresh, IndexRefresh, IndexRefresh, ContextRetire, ContextRetire], right: [ContextRetire, IndexRefresh, ContextRetire, ContextRetire]`. Passed alone (8.8 s).
3. `desktop::services::scheduler::attention_tests::unlock_after_cancelled_prompt`: `scheduler_support.rs:161:13: timed out waiting for the second Check now to ask`. Passed alone (0.8 s).
4. `desktop::view::keyboard_tests::shell::polling_journey::polling_keyboard`: `polling_journey.rs:233:5: on resumes; left: 0, right: 1`. Passed alone (3.8 s).
   Cause of 1-4 is not established; all are scheduler/timing tests that passed alone, so they look load- or timing-sensitive in the full desktop run. Not rerun together.
5. `factory::config_tests::harnesses_and_sandbox_paths`: `src/factory/config_tests.rs:1358:5: 1 wrong (39 parse rows, then the refusals)`, row "the system folders": got `sandbox_paths[0,1,3,4,5,6,7]` refused, want `[0..7]`. **Failed alone too** (fails every time). Cause: the test (`config_tests.rs` ~1568, under `cfg(target_os = "linux")`) expects `/sys` as `sandbox_paths[2]` to be refused as a system folder, but a factory worker's sandbox has no `/sys` (`ls /sys`: No such file or directory), so `sandbox_paths[2]` is not refused. Finding: this test assumes `/sys` exists.

`sandbox_or_skip` skips: 11 tests skipped (each printed "the pack-shaped sandbox's first process did not start"): `check_tests::{the_sandbox_hides_the_host, a_weakened_sandbox_shows_its_hazards, the_harness_checks}`, `end_to_end_tests::sandboxed::a_sandboxed_run_publishes`, `host_tests::{a_run_and_its_stages, nothing_outlives_a_run, the_design_checkpoint, the_home_is_rebuilt, the_login_reaches_the_harness, a_rate_limit_ends_the_run}`, `login_tests::the_login_is_kept`. Counted by rerunning those four modules with `--nocapture` (27 pass, 1 ignored: `sign_in_by_hand`, which is manual). They count as passed in the piece results above; none were run for real.

`factory::stage_tests::the_probe_sees_the_host`: passed, in the factory piece and again alone (0.33 s).

Next: the reviewer. Follow-up for a person to file: fix `harnesses_and_sandbox_paths` to not need `/sys`; look at the four scheduler/desktop tests for load sensitivity.

— implementer, implementer, Hopper
