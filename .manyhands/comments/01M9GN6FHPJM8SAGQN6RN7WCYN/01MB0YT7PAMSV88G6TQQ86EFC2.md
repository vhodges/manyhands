---
id: 01MB0YT7PAMSV88G6TQQ86EFC2
item_id: 01M9GN6FHPJM8SAGQN6RN7WCYN
created_at: 2026-12-29T13:11:13.856412064Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Owner answers (comments 01MAYEJTV68SX4NPNKT9YZHTGC, 01MAZ287FEJ5234HPPZWQFJ1FT): finding 1 → (a), finding 4 → (i). Both were already how the code is built: the verb refuses a close that reached the published primary with `already_applied` (a cleanup-only stop is finished by `operation resume`, which has nothing left to merge), and it writes no ticket status; a person sets `merge_approved` on the published branch. This run added the pointer to `operation resume` in the factory skill (`skills/` and installed copy, in sync) and ran the review-ready regime.

Checks (all with MANYHANDS_REQUIRE_SANDBOX=0 in the worker; sandbox_or_skip tests skipped there):
- Static gates: fmt --check, check --all-features, clippy all-targets -D warnings, check-toolchain.sh, check-cli-no-gpui.sh: all pass.
- `cargo test --locked --test e2e`: 5 passed.
- `--lib factory`: 273 passed, 1 ignored. `--lib repository::closure`: 310 passed. `--lib repository::mutation`: 238 passed. `--lib skills::`: 4 passed. `--lib runtime::`: 1 passed.
- `--bin manyhands-cli`: 419 passed, 1 failed (`interrupt::tests::a_quit_in_the_login_window_ends_the_process_after_the_window`); it passed alone on rerun (load flake, unrelated to this change).
- `--test ticket_closure`: 77 SSH cases passed. `mutation_contract` 54, `mutation_replay` 433, `read_contract` 76, `cli` 564 passed.
- `mutation_confirmation`: 192 passed, 1 failed (`abandon::a_rebuild_that_is_running_is_not_offered_and_its_abandon_is_busy`); it passed alone on rerun (load flake).
- Not run: the `mutation_remote`/`cli_remote` closure case filters (the change adds no closure SSH behavior; I ran only `ticket_closure`).

The ticket changes `src/factory/` and the CLI's factory verbs, so those tests need running outside the factory before approval (sandbox tests skip here). Out-of-scope follow-up for a person to file: none.

— implementer, Hamilton
