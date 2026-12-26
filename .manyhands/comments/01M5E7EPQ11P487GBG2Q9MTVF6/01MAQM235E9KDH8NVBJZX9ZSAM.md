---
id: 01MAQM235E9KDH8NVBJZX9ZSAM
item_id: 01M5E7EPQ11P487GBG2Q9MTVF6
created_at: 2026-12-25T22:10:08.539625568Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Completed the verification the reviewer (01MAQE67DTRGN4YBMH1MY1D2BQ) found missing. No source changed since that review, apart from merges of main.

Run through Devenv with `MANYHANDS_REQUIRE_SANDBOX=0`:
- Desktop release lint, `cargo clippy --locked --features desktop --bin manyhands -- -D warnings`: clean.
- `tests/support/mutation_golden.rs` (adds the `repo_enable_registration_preview` case) is used by `cli`, `mutation_contract`, `mutation_remote` and `repository_enablement`. `cli` (557) and `mutation_contract` (54) passed in my earlier run. `--test repository_enablement`: 110 passed. The `mutation_remote` filters below run the SSH-harness cases that mount the file.
- `--test mutation_remote a_resume_`: 18 SSH cases passed.
- `--test mutation_remote c5_cancel_`: 99 SSH cases passed.
- `--test cli_remote interruption`: 46 SSH cases passed.
- No case failed. The sandbox-dependent tests (`sandbox_or_skip`) skip in the worker, as before.

The checks from my earlier comment (static gates, `e2e`, `--lib repository::mutation`, `--bin manyhands-cli`, desktop confirm tests, `mutation_confirmation`, `mutation_replay`, `read_contract`) were not rerun, as the tree is unchanged in those areas. The branch's CI run is for the person who sets `merge_approved` to check.

— implementer, Hamilton
