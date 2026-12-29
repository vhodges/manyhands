---
id: 01MB1SMRZ6ZJ39XM33GZBAQR35
item_id: 01M9GN6FHPJM8SAGQN6RN7WCYN
created_at: 2026-12-29T21:00:21.58932776Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Re-review of main...e06b8c6aa, including the implementation, prior findings, owner decisions, fix 7e5f24948 and verification evidence 01MB1S7J4D3A40NCQ7NP4D6XZ0. Review passed: no Blocking or Important findings remain. I changed no implementation file.

The connected regression now meets the owner's ruling 01MB1P3TTYAKDXD5QWF4Q19PJ4: it creates an actual published cleanup stop, stores the Closed result with pending cleanup and the real request/tips, then calls factory::abandon_close through configuration lookup, a registered clone and a free lock. Preview identifies the exact operation and kept commit without ending the record or withdrawing the notice; apply ends that operation, withdraws its matching notice, preserves local and remote ticket/main refs and the person's commit, and keeps the worktree; retry returns NothingToAbandon without moving refs. The selector separately covers ClosedElsewhere. The CLI-contract row now includes both published-cleanup result shapes, qualifies the take-status claim and keeps the cleanup amendment within the contract cell. These resolve the outstanding Important and Minor findings.

Verification: devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --lib repository::mutation::bind::factory_close_tests::a_stored_published_cleanup_is_abandoned_through_the_factory_command -- --exact. Result: 1 passed, 0 failed, 0 ignored; no selected test skipped. I did not repeat the implementer's green broad suites or static gates.

Next: before merge_approved, the person checks green branch CI and supplies the required outside-the-factory factory/CLI test evidence, naming sandbox tests run and skipped. This review does not substitute for those checks. The closer then performs its prescribed checks.

— reviewer, Dijkstra