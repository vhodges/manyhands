---
id: 01MA2NFH9JP5RPCXBNH73BPTG3
item_id: 01MA27VT2WFKFC4HW19T9J51Q1
created_at: 2026-12-17T18:50:51.84980267Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Start. Base: main `2f36d5cc`, branch at `8140a40d`. Status was already `implementing`; no earlier implementer comment. No citation check yet beyond the files I read (tests/support/cli.rs, cli_pair.rs, cli_remote lifecycle/journeys/journeys_c5/collaboration/polling/retirement, remote_polling key code): the cited patterns match the design.

Plan (the approved plan's tasks):
0. References: confirm design F-13 flags (`ticket list --help`) once the binary is built.
1. `tests/e2e.rs`, `tests/e2e/driver.rs` and `golden_path::the_golden_path` step 1; run it alone (U-1: libtest vs R-1 fallback).
2. Golden path steps 2 to 9.
3. `offline::closed_and_promoted_offline_then_published`, `new_repository::a_new_repository_shared_the_documented_way`; first parallel run.
4. `collaborator::two_clones_share_and_retire`.
5. `refusals::refusals_and_a_changed_host_key`.
6. Whole target once, AGENTS.md `--test e2e`, the measurements.
7. Review-ready: diff checks, no `sleep`, merge-tree, static gates, whole-target rerun if a file moved.

Coverage rows to proving steps: as the design's Coverage table (init existing J1.1; init new J2.2; key J1.1; host approve J1.1; ticket create/update J1.2/J1.3; comment J1.4; document create/update J1.5; close J1.7; promote J1.8; repo inspect J1.1/J1.9; ticket list J1.6/J1.9; existing repo and changed host key J4.3/J5.3; offline J3; collaborator J4; refusals J5.1, J5.2, J5.4).

Tests run so far: none. Cargo runs through Devenv with `MANYHANDS_REQUIRE_SANDBOX=0`; only the journey a step wrote, by exact name, until Task 6.

— implementer, Hopper
