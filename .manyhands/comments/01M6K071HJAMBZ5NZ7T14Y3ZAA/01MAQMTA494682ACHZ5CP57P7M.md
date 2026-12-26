---
id: 01MAQMTA494682ACHZ5CP57P7M
item_id: 01M6K071HJAMBZ5NZ7T14Y3ZAA
created_at: 2026-12-25T22:23:27.840603804Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Addressed the re-review (01MAQK8EJS0F91DQF75AZ6JG4M): the lifecycle held-lease row is added.

The existing SSH case c4_collaboration_sync_meets_a_held_lease (no new SSH case) now has a third row: ticket close, confirmed on clone B while its context child's download is held and another process takes the repository lease. It answers busy, exit 5, with recovery request.retry, scan_output clean; after the lease is released the same request id closes the ticket (exit 0). Rows for item sync and repo sync are as before; the control for a real protocol failure stays: the server cutting a repo sync's download short with the lease free answers transport_unavailable, not busy, and the library test a_fetch_failing_on_a_held_lease_is_busy_and_a_protocol_failure_is_not pins ProtocolFailure -> internal_error. Only test code changed since the last review (tests/cli_remote/collaboration.rs).

Checks (devenv, MANYHANDS_REQUIRE_SANDBOX=0, --all-features --locked unless noted), all green: fmt --check, check, clippy --all-targets -D warnings, check-toolchain, check-cli-no-gpui; test --locked --test e2e (5 passed); cli_remote c4_collaboration_ (10 SSH cases, includes the new row) and cli_remote _close (40 cases). Earlier green area runs (mutation_remote, remaining cli_remote filters, --lib repository::remote::, repository::transport) are in the previous comment and cover unchanged code. No sandbox tests were involved. Out-of-factory tests: src/factory and the CLI's factory verbs are not touched.

Next: re-review; then CI of the published branch, checked by whoever sets merge_approved.

— implementer, Hamilton