---
id: 01MASJNZKCWHSXF3N3H6DJZH6G
item_id: 01M5E6DYJ6GN7DMW4424TH3V78
created_at: 2026-12-26T16:25:04.10196689Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Reviewed `git diff main...HEAD`, the ticket's acceptance criteria, the transport/session paths, CLI case references, and Hopper's verification evidence. No implementation files changed. Result: changes requested.

Important — `tests/cli_remote/unlock.rs` renames the wrong-passphrase case without updating `tests/cli/exits.rs:162`. That row still names `a_wrong_passphrase_is_today_transport_unavailable_with_the_hint` and records `transport_unavailable`, exit 5. I ran `devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --test cli exits::every_cli_remote_reference_names_an_existing_case -- --exact`: FAILED, with `missing cli_remote::a_wrong_passphrase_is_today_transport_unavailable_with_the_hint`. Update the case reference, expected code and exit together; rerun this exact test and the affected case.

Important — `src/repository/transport/operation.rs:620-622` treats every `decrypt` error as proof of a wrong passphrase. Some parsed encrypted OpenSSH keys use a cipher this build cannot decrypt. In particular, the direct ssh-key dependency enables encryption but not `tdes`. I compiled a scratch reproduction outside the worktree through Devenv against the built direct ssh-key library and read ssh-key 0.6.7's existing `tests/examples/id_ed25519.3des-cbc.enc` fixture: `from_openssh` succeeds, `is_encrypted()` is true, and decrypt with the upstream test's correct password returns `Some(Crypto)`. The new helper therefore returns true and prevents the backend from trying a valid imported key. This is not evidence that the supplied passphrase is wrong. Restrict prevalidation to supported cipher/KDF combinations, falling back to the existing connection path when the validator cannot determine validity; add a regression for an unsupported encrypted-key cipher. Do not classify by error text.

Important — the promised acceptance coverage is incomplete. The new unit test exercises only the helper; `wrong_passphrase_retry` verifies transport, not synchronization; the changed CLI tests exercise observe/approve, not the requested library synchronization result and side-effect preservation. Add or extend inexpensive library tests for synchronization, host observe and host approve with a genuinely wrong passphrase, asserting `unlock_failed`, no transfer/pin changes, and no valid session cache entry. Also pin an actual transport failure after successful local unlock as `transport_unavailable`; the cited rejected-key case is authentication failure, and `advertisement_failure` currently accepts three different kinds. Reuse local seams where possible rather than adding SSH cases.

Other verification: `devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --lib repository::transport::operation::passphrase_tests::only_a_passphrase_that_cannot_decrypt_the_key_is_proven_wrong -- --exact`: PASS (1 test). Neither exact Cargo test skipped any tests. I did not repeat the implementer's broad green gates or SSH targets. Schemas/goldens are unchanged. The owner still needs to approve changing the Wave 02 expectation and decide the CLI hint disposition as the ticket specifies; desktop inline error remains follow-on work.

Next: implementer fixes the findings, records focused regression evidence and reruns the affected area's required checks, then returns for review.

— reviewer, Dijkstra