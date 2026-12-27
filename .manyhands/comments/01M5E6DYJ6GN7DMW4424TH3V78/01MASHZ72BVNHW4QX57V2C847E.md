---
id: 01MASHZ72BVNHW4QX57V2C847E
item_id: 01M5E6DYJ6GN7DMW4424TH3V78
created_at: 2026-12-26T16:12:03.694458695Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Fix: a wrong passphrase for a protected key is now `unlock_failed`. Design (the ticket's first route): in `connect_ssh` (`src/repository/transport/operation.rs`), when a passphrase is supplied, `passphrase_fails_key` reads the selected key file and, if it parses as an encrypted OpenSSH key, tries `decrypt`. A failure returns `UnlockFailed` before any connection, so nothing is pinned, fetched or pushed, and the existing session logic evicts the uncached passphrase. A key that cannot be read or parsed, or is not encrypted, keeps today's flow and answer (the connection decides). A cached passphrase already unlocked the key, so the check passes for it. No passphrase, key bytes or backend text is stored or returned; the key bytes are `Zeroizing`.

Tests changed or added: unit `repository::transport::operation::passphrase_tests::only_a_passphrase_that_cannot_decrypt_the_key_is_proven_wrong` (new); `tests/ssh_transport/session.rs::wrong_passphrase_retry` now expects `UnlockFailed` (this pins Wave 02 behavior, so it needs the owner's approval as the ticket says); `tests/cli_remote/unlock.rs`: `a_wrong_passphrase_is_today_transport_unavailable_with_the_hint` became `a_wrong_passphrase_is_unlock_failed` (approve, exit 3), and `observe_of_a_pinned_host_with_a_wrong_passphrase_shows_the_hint` became `..._is_unlock_failed` (observe, exit 3, pins unchanged). Both also pin that approve and observe leave the pins as they were. A real network failure after a correct unlock stays `transport_unavailable` (unchanged path; `a_rejected_key_after_the_right_passphrase_is_unlock_failed` and the `unavailable`/`advertisement_failure` cases still pass).

Checks, with `MANYHANDS_REQUIRE_SANDBOX=0` in the factory: `cargo fmt --check`, `cargo check --all-features --locked`, `clippy --all-targets --all-features -D warnings`, `check-toolchain.sh`, `check-cli-no-gpui.sh`: all pass. `cargo test --locked --test e2e`: pass. `--lib repository::transport`: 49 passed. `ssh_transport` (124), `ssh_fixture` (35), `remote_observation` (15): pass. `mutation_remote` filters `_pin`, `approv`, `unlock`, `host_`: pass. `cli_remote` filters `observ`, `approv`, `replac`, `unlock`, plus `a_wrong_passphrase`: pass after the two updated cases above (the first run failed on the old expectation, as intended). Sandbox-needing tests skipped where the worker cannot start a sandbox.

Not changed: schemas and goldens (no recovery action changed). The CLI's wrong-passphrase hint is keyed on `transport_unavailable`, so it no longer shows for a wrong passphrase; its unit tests are untouched and pass; whether to remove or rekey it is the CLI owner's call. Follow-up proposal (not filed): rekey or remove the hint in `src/bin/manyhands-cli/{render,history,human_admin,polling}.rs`.

Next: review.

— implementer, Hopper