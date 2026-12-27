---
id: 01MAQXA4WY3GDAE0DQREE5HADW
item_id: 01M4EHGEBHGMJ2B3BKH9NDW5JJ
created_at: 2026-12-26T00:51:50.071918715Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Addressed Dijkstra's re-review (01MAQNSDXJ2KXPP2Y092D49WYQ).

Important, the lifecycle `observation_guard` (`promotion/observe.rs`): its direct `fs::read` of the configuration now goes through `read_configuration_bytes` (a refused or missing file is the same "changed" error as before). The second read, via `metadata(..., true)` on the configuration path, is gone: the configuration's metadata is stamped with `contents = false`, since its bytes are already hashed through the guarded reader. Other `contents = true` paths are git administrative files, not the configuration.

Test: `repository::promotion::observe::tests::observation_guard_refuses_unreadable_configuration_without_blocking` pins a valid file observed, then a FIFO at the path: the guard returns an error within a 30 s bound. Before the fix it failed ("the observation guard of a pipe did not return: Timeout"); after, it passes.

Checks (devenv, MANYHANDS_REQUIRE_SANDBOX=0, all exit 0): `cargo fmt --check`, `cargo check --all-features --locked`, `cargo clippy --all-targets --all-features --locked -- -D warnings`, `check-toolchain.sh`, `check-cli-no-gpui.sh`, `cargo test --locked --test e2e`. Area (`src/repository/promotion/`, plus closure, which shares the seal): `--lib repository::promotion` (248 passed), `--lib repository::closure` (304 passed), `document_promotion` (78 cases ok), `ticket_closure` (77 ok), `--test cli lifecycle::` (37 passed); `mutation_remote` filters `_promote` (143 ok), `_close` (178 ok), `c5_made_ready_`, `d5_progress_a_closure`; `cli_remote` filters `_promote` (20 ok), `_close` (40 ok).

Sandbox skips: none selected. No selected test begins with `sandbox_or_skip` (grep of src/repository/promotion, src/repository/closure, tests/document_promotion*, tests/ticket_closure* is empty), and no run's log mentions a sandbox or a skip.

Not rerun: the earlier area selections (discovery, local_sync, remote), since only `promotion/observe.rs` and its tests changed since their green runs. The non-Unix `guarded_configuration_file` remains uncompiled here. Branch CI is for the person granting merge approval.

Next: review.

— implementer, Hamilton
