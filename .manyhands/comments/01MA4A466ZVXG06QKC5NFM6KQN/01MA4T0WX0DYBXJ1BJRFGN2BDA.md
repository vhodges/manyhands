---
id: 01MA4T0WX0DYBXJ1BJRFGN2BDA
item_id: 01MA4A466ZVXG06QKC5NFM6KQN
created_at: 2026-12-18T14:48:49.167881963Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
More evidence, from Wave 08 Cycle 03 (vh-necew), 2026-12-18: the regression suite under nextest on `775733e8`, Regression https://github.com/vhodges/manyhands/actions/runs/50295744610 and Build (regression, all) https://github.com/vhodges/manyhands/actions/runs/50295750329, with `MANYHANDS_REQUIRE_SANDBOX=1`.

Both tests fail the same way under nextest, in all three Linux jobs (Regression and Build on x86_64, Build on aarch64): `the_design_checkpoint` at `src/factory/host_tests.rs:4607` (F-15 3: "No routable interface for IPv6: IPv6 is disabled"), `launch_hands_bubblewrap_its_descriptors` at `src/factory/stage_tests.rs:1237` ("`ip` inherited descriptors: 0 1 10 11 142 145 2"). So nextest's one process per test does not change them.

New on aarch64 under nextest (the job was cancelled at 89%, with these failed by then; both passed there under cargo test in Cycle 02's run): `factory::check_tests::a_weakened_sandbox_shows_its_hazards` (`src/factory/check_tests.rs:347`, `left == right`) and `factory::host_tests::nothing_outlives_a_run` (`src/factory/host_tests.rs:2540`). They may share a cause with the two above, or be load under nextest; check them when this ticket is worked.

vh-d5tnf, filed from the same runs, duplicated this ticket and is closed as a duplicate (owner, 2026-12-18).