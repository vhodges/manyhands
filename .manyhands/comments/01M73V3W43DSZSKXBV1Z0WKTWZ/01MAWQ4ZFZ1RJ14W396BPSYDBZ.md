---
id: 01MAWQ4ZFZ1RJ14W396BPSYDBZ
item_id: 01M73V3W43DSZSKXBV1Z0WKTWZ
created_at: 2026-12-27T21:40:23.143935036Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Done, option A as approved (comment 01MAW4QRX5SM9FJVW3K53AJSFA). Review-ready.

What changed: a `poll once` that stops on a transport error with no host data now answers the new closed data shape `poll_failure` (`{type, error_kind}`, snake-case SshTransportErrorKind, 24 kinds): PollFailureDto/PollFailureKind in dto.rs, schemas/v1/poll_failure.schema.json, `transport_data` in bind/poll.rs (setup poll and plain poll), replay decoding in `MutationDataDto::from_stored`, the CLI's human line `Error kind: <kind>`, docs/RFC/cli-contract.md (table row and amendment). Host stops keep synchronization_mutation. A retiring poll that has its retirement report keeps that report (poll_retirement.rs), so its data is unchanged. Desktop follow-up is separate, as the ticket says.

Acceptance 1: lib test `repository::mutation::bind::poll::tests::a_poll_s_transport_stop_carries_its_error_kind` (host_verification_unavailable, protocol_failure, runtime_uninitialized are distinct, replay equal, every kind decodes), plus the golden `poll_failure` in mutation_contract and SSH case c5_poll_once_transport_stop_is_final.

Changed answer: five poll-once goldens and cli_v1 poll_once_unlock_stop(.json, _text.txt) had `data: null` for these stops; regenerated (data now poll_failure). Test support matches got a PollFailure arm; read_contract pins the enums; inventory and DATA_ROOTS list the schema.

Checks, all through devenv with MANYHANDS_REQUIRE_SANDBOX=0, on the final tree unless noted:
- fmt --check, check --all-features, clippy --all-targets -D warnings, check-toolchain.sh, check-cli-no-gpui.sh: pass (check, toolchain, no-gpui ran before the last test-only edits and the CLI line; clippy and fmt ran after).
- --test e2e: 5 passed.
- --lib repository::mutation: 235 passed; --lib factory::workflow_tests: 4 passed (before the last edits to non-lib code).
- --test mutation_contract 54, read_contract 75, cli 560 passed; mutation_replay whole 433 passed (run before the retirement-merge edit; `mutation_replay poll` 2 passed after); mutation_confirmation 193 and repository_enablement 117 passed (earlier tree).
- --bin manyhands-cli: 416 passed, 1 failed: interrupt::tests::a_quit_in_the_login_window_ends_the_process_after_the_window failed under load and passed alone; it does not touch this change.
- SSH cases by filter: mutation_remote c5_poll_ (90), c4_merging_ (26), a_resume_ (18), c5_cancel_ (99), c5_lifecycle_tracking_ (14); cli_remote c5_polling_ (23), interruption (46): all passed. The earlier run of c5_poll_ and c5_polling_ failed on the old goldens, which is how the changed answers were found.
- Real-sandbox tests (sandbox_or_skip) skip inside the worker by design; I did not list which ones skipped.

Not run: desktop tests (no desktop code changed; src/desktop/ still compiles under clippy --all-features), the other mutation_remote/cli_remote filters of areas this change does not reach, and the remaining rows' targets. No CI run is visible to me.

Proposed follow-up for a person to file: the desktop's check_now_failure (src/desktop/services/poll_convert.rs) should classify by `error_kind` and drop its conservative fallback, with its test.

— implementer, Hopper