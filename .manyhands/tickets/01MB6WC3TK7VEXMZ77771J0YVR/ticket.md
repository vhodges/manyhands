---
slug: vh-jz2x9
queue: implementation
priority: 10
worker: Lovelace <noreply@manyhands.invalid>
worker_since: 2026-12-31T21:24:08Z
id: 01MB6WC3TK7VEXMZ77771J0YVR
title: Eleven tests still expect the answers that vh-n8e0g, vh-ymjt9 and vh-nkp8c changed
type: defect
status: merge_approved
manyhands_managed: true
manyhands_kind: ticket
---
The nightly Regression run of 2026-12-31 (run 52971250287, main at 94a1d598c) failed 11 tests of 9,230. Each still expects an answer that a ticket merged on 2026-12-30 changed on purpose: vh-n8e0g (01M7TEA2RX5YWTAGEG4AQ2MFGY, integrated at 2c2f4e096), vh-ymjt9 (01M6K0600RYRT2KXG632QY1P39, at c38023104) and vh-nkp8c (01M7FBRBN04QACSCZV6KX0WMR3, at b0ec7bff0). The tests are in targets or SSH cases outside those tickets' area rows, so none of them ran there. The doctests and the desktop release lint passed, and the night before's one failure passes since vh-rhqnc.

Change no product code: each new answer is what its ticket asked for. If a test, once brought up to date, fails on something else, stop and say so in a comment rather than change product code.

## vh-n8e0g: a busy held back by a lock now carries its reason

A `busy` held back by the repository's lease or the index's lock, with no operation row to name, now has `data` `{"reason": ..., "data": <the command's own data, or null>}` (`BusyDto`, `src/repository/mutation/dto.rs`; `schemas/v1/busy_reason.schema.json`). Every test below holds the lease with no row (`hold_lease_for_testing`, or the lock file itself), so its reason is `repository_lease`.

1. `mutation_remote` `c5_lifecycle_busy_after_a_checkpoint_close`, `c5_lifecycle_busy_lease_on_reentry_close`, `c5_lifecycle_busy_with_a_standing_parent_close`, `c5_resume_concurrent_same_id_close`, `c5_resume_concurrent_same_id_promote`, `c5_resume_running_elsewhere_close` and `c5_resume_running_elsewhere_promote` all panic in `called` (`tests/mutation_remote/c5_lifecycle.rs:335-344`) with "the lifecycle data schema: $: missing required key \"type\"": it checks any data that is not null against `lifecycle_mutation.schema.json`. Check a busy reason against `busy_reason.schema.json`, and its inner `data`, when not null, against the schema it is checked against now. The cases' own assertions after that check have not run yet.
2. `c5_lifecycle_busy_with_a_standing_parent_close` then compares its answer with `tests/fixtures/mutation_v1/ticket_close_busy.json` through `recovery_golden` (`tests/support/lifecycle_world.rs:412-429`), which also names `lifecycle_mutation.schema.json` for any data. Make the busy reason's schema apply there from `c5_lifecycle.rs` (for example by calling `golden_at` with it from that case) rather than by changing `tests/support/`: a change to a `tests/support/` file that `mutation_remote` mounts makes the whole target this change's own test (about 52 minutes, `AGENTS.md`). Regenerate the fixture with `MANYHANDS_UPDATE_GOLDEN=1` and check that its diff only wraps the old data as `{"reason": "repository_lease", "data": <the old data>}`.
3. `cli_remote` `c5_polling_a_second_process_holds_the_lease` (`tests/cli_remote/polling.rs:1137`) fails at its golden comparison (`tests/support/cli.rs:722`). Regenerate `tests/fixtures/cli_v1/poll_once_busy.json` and `tests/fixtures/cli_v1/poll_once_busy_text.txt`, and check that only `data` (now the lease reason) and the reason's line in the human output changed.
4. `mutation_bridges` `folder::boundary::a_repository_another_operation_holds_is_busy_and_nothing_is_made` (`tests/mutation_bridges/folder.rs:1426`) uses `assert_refused` (`folder.rs:131-148`), which asserts that `data` is `None` for every code. Keep that for the other codes, and in this test expect `MutationDataDto::Busy` with `BusyReason::RepositoryLease` and no inner data.

## vh-ymjt9: a context's first push now makes its tracking ref

5. `mutation_remote` `c5_lifecycle_contained_context_without_tracking_is_deleted_at_its_push` (`tests/mutation_remote/c5_lifecycle.rs:3631`) asserts after its `item sync` that the context has no tracking ref (`:3649`, now `Some`), and its doc comment says that a first push makes none. Keep what the case covers, a contained context with no tracking ref whose remote branch the close deletes, guarded by the tip its push left: assert that the sync made the tracking ref, then delete it (as split endpoints or a held lease can still leave a context), and update the doc comment.

## vh-nkp8c: a preview's changes now carry line counts

6. `cli_remote` `c5_journey_document_promotion` (`tests/cli_remote/journeys_c5.rs:459`) compares `details["changes"]` exactly with `[{"path": DOCUMENT_PATH, "change": "added"}]` (`:499-502`). Each entry now also has `added_lines` and `removed_lines` (`LifecycleChangedFileDto`, `src/repository/mutation/dto.rs:394`): add the counts the promoted document gives.

## Tests

A worker's command stops at 10 minutes, so no run below is longer; the times are the nightly's.

- Each of the 11 by exact name: `devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --test mutation_remote <case> -- --exact` for the eight `mutation_remote` cases, the same with `--test cli_remote` for the two `cli_remote` cases, and `--test mutation_bridges folder::boundary::a_repository_another_operation_holds_is_busy_and_nothing_is_made -- --exact`.
- The case prefixes of the module files changed. `c5_lifecycle.rs`'s prefix `c5_lifecycle_` is 171 cases and about 17 minutes, so run it in parts: `c5_lifecycle_c` (48 cases, about 7 minutes), then one run for each other letter that follows the prefix (`a`, `b`, `d`, `e`, `i`, `k`, `l`, `n`, `p`, `r`, `s`, `t`, `u`; each 2 minutes or less), and check that the parts add up to 171. Also `c5_resume_` (about 6 minutes), whose cases go through `called`, and for `cli_remote` `c5_polling_` (about 4 minutes) and `c5_journey_` (under 2 minutes).
- `--test mutation_bridges folder::`, and, for the regenerated fixtures (the `tests/fixtures/*_v1/` row), the `cli`, `mutation_contract` and `read_contract` targets.
- The local CI tier.

List in the review-ready comment each run and its result. The change touches no `src/factory/` code, so it needs no run outside the factory.