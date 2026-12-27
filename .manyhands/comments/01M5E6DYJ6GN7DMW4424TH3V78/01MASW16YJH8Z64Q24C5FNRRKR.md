---
id: 01MASW16YJH8Z64Q24C5FNRRKR
item_id: 01M5E6DYJ6GN7DMW4424TH3V78
created_at: 2026-12-26T19:07:54.751129893Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Addressed the three Important findings of the review.

1. `tests/cli/exits.rs`: the wrong-passphrase row now names `a_wrong_passphrase_is_unlock_failed` (`unlock_failed`, exit 3). That left `transport_unavailable` without a row, which the audit test requires, so a row `ssh_transport_stop` names the existing case `c4_conflicts_republish_transport_stop` (`transport_unavailable`, exit 5, a real transport stop). 2. `passphrase_fails_key` now proves a wrong passphrase only for a bcrypt key under a cipher this build decrypts (AES CBC/CTR/GCM, ChaCha20-Poly1305), via `decryption_is_decisive`; the library reports an unsupported cipher as the same error, so any other cipher keeps the connection's answer. No error text is matched. Regression: `operation::passphrase_tests::a_key_under_a_cipher_this_build_cannot_decrypt_is_not_proven_wrong`, with ssh-key's `id_ed25519.3des-cbc.enc` fixture. 3. Library coverage through the local-remote seam (no SSH): `RemoteWorld::protected(passphrase)` makes the selected key an encrypted Ed25519 key, and a test-only seam place refuses a protected key submitted without its passphrase, as a server would, so the call prompts. New `local_remote_tests::protected_key::a_wrong_passphrase_is_unlock_failed_and_changes_nothing`: `poll once`, `host approve` (prepared, confirmed) and `observe_host` each answer `unlock_failed`; the bare and clone refs and the host trust are unchanged; the wrong passphrase is not kept (the right one then unlocks and fetches). `a_failed_connection_after_the_right_passphrase_is_transport_unavailable` removes the remote after a correct unlock and gets `transport_unavailable`.

Checks (factory, `MANYHANDS_REQUIRE_SANDBOX=0`): `cargo fmt --check`, `cargo clippy --all-targets --all-features --locked -D warnings`, `check-toolchain.sh`, `check-cli-no-gpui.sh`, `cargo check --all-features --locked`: pass. `cargo test --locked --test e2e`: 5 passed. `--lib repository::transport`: 54 passed. `--test cli exits::`: 40 passed. `cli_remote` cases `c4_conflicts_republish_transport_stop`, `a_wrong_passphrase`, `unlock` (includes `a_rejected_key_after_the_right_passphrase_is_unlock_failed`): pass. `ssh_transport wrong_passphrase`: pass. Earlier green runs of `ssh_fixture`, `remote_observation`, and the `mutation_remote` filters `_pin`, `approv`, `unlock`, `host_` stand: no code under them changed beyond the test-only seam and the cipher restriction, which only narrows when `unlock_failed` is returned early.

Still for the owner: approve changing `wrong_passphrase_retry` (Wave 02 behavior) and decide the CLI wrong-passphrase hint (keyed on `transport_unavailable`, so it no longer shows). Proposed follow-up, not filed: rekey or remove the hint in `src/bin/manyhands-cli/{render,history,human_admin,polling}.rs`, and the desktop inline error.

— implementer, Hopper