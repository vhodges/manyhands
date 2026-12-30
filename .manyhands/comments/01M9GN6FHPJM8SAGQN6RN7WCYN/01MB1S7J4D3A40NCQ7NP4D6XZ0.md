---
id: 01MB1S7J4D3A40NCQ7NP4D6XZ0
item_id: 01M9GN6FHPJM8SAGQN6RN7WCYN
created_at: 2026-12-29T20:52:52.844634297Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Done on the owner's ruling (01MB1P3TTYAKDXD5QWF4Q19PJ4), commit 7e5f24948.

**Connected regression (Important).** New test `repository::mutation::bind::factory_close_tests::a_stored_published_cleanup_is_abandoned_through_the_factory_command`. Local, non-SSH. It builds the real cleanup-only stop (close cancelled after its checkpoint, a person's push to the published ticket branch, the same request: record at `published`, cleanup `remote_context_changed`), then a factory directory with a `factory.toml`, the registered clone at `clones/hub` and a store holding what the dispatcher stores: a `closed` run with `cleanup: remote_context_changed`, its owed close carrying the real request and tips, and the told `close:hub:<ticket>:<run>` notice. It calls `factory::abandon_close` with a free lock. Preview: returns that run and operation, step `published`, `cleanup_only`, nothing reset, the kept commit (the person's push); the registry writes nothing, the operation stays unfinished, the notice stays. Apply: ends that exact operation, withdraws that notice, moves no ref (clone and bare, ticket and main), keeps the worktree and the person's commit. Retry: `NothingToAbandon`, refs unchanged. Selector tests still cover both stored result shapes (Closed, ClosedElsewhere).

**Minor.** `docs/RFC/cli-contract.md`'s `factory abandon-close` row: names `closed` and `closed_elsewhere` with a cleanup pending beside `close_stopped` (a `closed` run with no cleanup is done), uses the same conditional wording as the skill and implementation-queues (`which no worker takes when no agent's take names that status`), and the cleanup amendment now sits inside the contract cell (no extra column; 2 columns as the rest of the table).

**Checks** (MANYHANDS_REQUIRE_SANDBOX=0): fmt --check, clippy all-targets all-features -D warnings, check-toolchain, check-cli-no-gpui clean (exit 0 each); `--test e2e` 5 passed; `--lib factory` 274 passed (1 ignored; one earlier run showed 1 failure of 273 that I did not capture, under load, the rerun passed 274); `--lib repository::mutation` 239 passed; `--test cli` `inventory::` 6, `exits::` 40, `recovery_tables::` 5, `factory::` 43 passed. The code under src/repository/closure, remote, keys, and the CLI binary did not change this run (only the test file and the RFC), so the other areas' green runs from earlier comments stand. Skipped: the sandbox_or_skip tests, which skip in a worker.

This ticket changes src/factory/ and the CLI's factory verbs, so those tests need running outside the factory before approval.

— implementer, Hamilton