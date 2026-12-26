---
id: 01MAQADRDGD7W2YFCQTV80T5FD
item_id: 01M6W5HFES1K2PPFB3NQ64B5TE
created_at: 2026-12-25T19:21:49.047809071Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Done; review_ready.

What changed

- Library (`src/repository/mutation/outcome.rs`, `offering_holder`): a `busy` result caused by another operation's reservation now offers, after what it offered before, `operation.show` of the active remote operation and `request.cancel` of the request whose unfinished record holds it. The refused request's own `request.retry` stays first (the CLI's bounded retry reads it). Nothing is added when the reservation is the result's own, cannot be read, or the result already offers `operation.show` of the holder (blocker data, e.g. `operation abandon`). Additive in `recovery`; no schema change, so `Busy` and its many error types are untouched.

- CLI (`render.rs` `action_line`): `request.retry` is no `next:` line any more but `hint: send request <id> again with its original command and input` (also in `human_local_sync.rs`, `retirement.rs`). For `busy`, `operation.show`/`operation.resume`/`request.cancel` print as runnable `next: manyhands-cli ...` commands (`request cancel` takes no `--repo`).

- `docs/RFC/cli-contract.md`: amendment in "JSON v1 and human output". Tests/goldens that pinned `next: request.retry` updated, `recovery_tables` maps the hint to `request.retry`.

Deviation: the ticket asks for a CLI test over a `file://` remote. The binary needs an SSH publication remote and connects before it reserves, so no non-SSH CLI run reaches a holder-caused `busy`. The CLI half is a unit test of the rendering (`render::tests::a_busy_result_names_its_holder_in_commands_that_run`); the library half runs the real reservation (below). No SSH case added.

Tests

- New: `repository::mutation::bind::sync::tests::a_busy_result_names_the_request_and_operation_that_hold_the_reservation` (a refused factory sync holds the reservation; `poll once` is busy and names its operation and request) — passes.

- Static: `cargo fmt --check`, `cargo clippy --all-targets --all-features --locked -D warnings`, `check-toolchain.sh`, `check-cli-no-gpui.sh` clean (check ran via clippy). `cargo test --locked --test e2e`: 5 passed.

- Area (run with MANYHANDS_REQUIRE_SANDBOX=0): `--lib repository::mutation` 228 ok; `--bin manyhands-cli` 415 ok; `--lib factory::` 252 ok (1 ignored); `--test mutation_contract` 53 ok; `--test mutation_replay` whole: 432 ok before my last fix, `publication_wait` rerun after it ok (4); `--test mutation_confirmation` whole: 191 ok before, `abandon::` rerun after ok (27); `--test cli` whole: 556 ok + `recovery_tables::` fixed and rerun ok (5).

- Not run: `mutation_remote` filters `a_resume_`, `c5_cancel_`, and `cli_remote` `interruption`, `_close`, `c5_polling_`, `c4_conflicts_` (SSH harness; cannot start in a worker's sandbox). I changed their expected `next: request.retry ...` strings to the hint text by sed only, so they need running outside the factory. The sandbox-needing tests skipped here.

Follow-up proposal: other `next:` pseudo-actions (`repo.inspect root=...`, `host.approve`, `operation.resume` outside busy) are still not commands.

— implementer, Hopper