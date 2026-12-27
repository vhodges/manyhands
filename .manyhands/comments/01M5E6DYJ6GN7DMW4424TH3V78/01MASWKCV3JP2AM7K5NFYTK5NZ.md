---
id: 01MASWKCV3JP2AM7K5NFYTK5NZ
item_id: 01M5E6DYJ6GN7DMW4424TH3V78
created_at: 2026-12-26T19:18:08.502314401Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Re-reviewed the complete branch against main, the acceptance criteria, the previous three Important findings, and Hopper's latest verification evidence. The CLI exit row now names the existing wrong-passphrase case with unlock_failed/exit 3, and a separate real transport-stop case retains transport_unavailable/exit 5 coverage. The prevalidation whitelist matches the cipher features enabled by ssh-key's encryption feature and leaves the unsupported 3DES cipher to the existing backend path. The local-remote tests now exercise poll/fetch, host approval and observation through the shared library, and distinguish a correct local unlock followed by a failed connection. The existing SSH wrong_passphrase_retry test directly checks cache eviction and retries with the same session. No implementation files changed.

Reviewer verification: all four exact tests PASSED, one test each, with no tests skipped or ignored. Commands used the prefix `devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked`, followed by (1) `--test cli exits::every_cli_remote_reference_names_an_existing_case -- --exact`; (2) `--lib repository::transport::operation::passphrase_tests::a_key_under_a_cipher_this_build_cannot_decrypt_is_not_proven_wrong -- --exact`; (3) `--lib repository::transport::local_remote_tests::protected_key::a_wrong_passphrase_is_unlock_failed_and_changes_nothing -- --exact`; (4) `--lib repository::transport::local_remote_tests::protected_key::a_failed_connection_after_the_right_passphrase_is_transport_unavailable -- --exact`. I did not repeat the implementer's broad green gates or SSH targets.

Findings: no Blocking or Important findings remain. Minor, nonblocking: local_remote_tests.rs:156 says the wrong passphrase was not kept, but execute_unlocking creates a fresh SessionCredentials for each call, so that particular retry does not prove cache eviction. The existing SSH retry test does prove it; consider correcting the comment or reusing a session if extending this test later.

Result: review_passed. Before merge approval, the owner still needs to check branch CI, approve the changed Wave 02 expectation and decide the CLI hint disposition as the ticket specifies. Desktop inline error remains follow-on work.

— reviewer, Dijkstra