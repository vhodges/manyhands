---
id: 01MAPK4N1QQSZ4N14V366H5DSQ
item_id: 01M4PB80T7SVB23TQ6466RDHCB
created_at: 2026-12-25T12:34:47.057784377Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Fix: `save_document` now treats the move's source as expected missing for any row at or past the source's removal (`document_move_observed`, `authoring_checkpoint_observed`, `authoritative_observed`), via `source_removed_by` in src/repository.rs. Destination needs no change: a replay already accepts a destination equal to the intended bytes.

Test (written first, failed with ExternalChange on docs/source.md, now passes): `local_authoring::document_move_repeated_after_its_checkpoint_is_not_an_external_change` — move committed, hand-off fails at BeforeIndexTransactionCommit, same operation ID and original expected_source repeated.

Checks (MANYHANDS_REQUIRE_SANDBOX=0): fmt --check, check --all-features, clippy -D warnings, check-toolchain, check-cli-no-gpui all clean; `--test e2e` 5 passed; `--lib repository::tests` 24 passed; `--test local_authoring` 148 passed; `--test mutation_relationships` 28 passed; extra: `--test mutation_replay documents` 26 passed. Sandbox tests skipped by design.

Not done, for the owner: I left the F2 binding's probe in src/repository/mutation/bind/document.rs. The ticket proposes removing it, but it also covers a narrower window the library fix does not: a crash after the source's removal but before `document_move_observed` is recorded (row still at `document_destination_observed`, source absent, original expected_source stale). Removing it would turn that into ExternalChange. Suggested follow-up: decide whether a replayed row with an absent source should expect it missing from `document_destination_observed` on, then drop the probe and its unleased check.

— implementer, Hamilton