---
id: 01M9TKQYW7P7XVAN6QNCB640VK
item_id: 01M73V4F416W347GPCNAYRTXB0
created_at: 2026-12-14T15:46:35.28973024Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review-ready. Code at 0fcd02a3.

Done: `OperationDto.owes_only_index_hand_off` (bool, `src/repository/read/dto.rs`), set in `src/repository/read/status.rs` from `LocalRow::owes_only_its_hand_off`, false for remote and key-material operations. Schema `schemas/v1/operation.schema.json`, the 7 golden fixtures and a dated amendment in `docs/RFC/cli-contract.md` carry it. The desktop's `owes_only_hand_off` is deleted; `resume_offer_among` reads the field, and its test sets the field on the rows that owe only the hand-off. About 79 test literals got `owes_only_index_hand_off: false`.

Evidence (all through devenv):
- `cargo fmt --check`: clean. `cargo check --all-features --locked`: clean. `cargo clippy --all-targets --all-features --locked -D warnings`: clean.
- `--test read_status` (whole target, 30 tests, incl. the new `a_local_operation_says_whether_it_owes_only_its_index_hand_off`): pass. `--test cli`: 556 passed. `--test read_contract`: 74 passed (golden + schema, after setting the one `authoritative_observed` row's fixture value to true).
- `--bin manyhands retire` (MANYHANDS_REQUIRE_SANDBOX=0): 71 passed, 1 failed: `user_job_waits_for_retirement`; rerun alone it passed (timing under load, unrelated to this change). `retirement_resume_needs_an_entry_or_only_a_hand_off` passed.
- No SSH target touched (no change under the transport, remote, keys, or mutation paths). The full fast tier was not run (not the implementer's).

Note: the desktop test no longer pins the state/step matrix; the library owns it (`recovery.rs` test `a_row_owes_only_its_hand_off_once_its_work_is_recorded_and_it_has_handed_off` plus the new read_status test).

— implementer, implementer, Hamilton
