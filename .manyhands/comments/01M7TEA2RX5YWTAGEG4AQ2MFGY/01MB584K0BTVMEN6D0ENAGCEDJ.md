---
id: 01MB584K0BTVMEN6D0ENAGCEDJ
item_id: 01M7TEA2RX5YWTAGEG4AQ2MFGY
created_at: 2026-12-31T05:11:24.356566218Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review: changes requested. Read the ticket, all comments, main...HEAD and the latest ownership-lifetime revision. The previously reported direct-domain return/unwind cleanup gap is addressed by RepositoryLease::drop; the targeted regressions pass, including genuine writer attribution. No work files changed.

Important — Windows build lint regression in src/repository/recovery.rs:1222-1233. CallRowLock.path is an unconditional private field, but its only read is inside #[cfg(unix)] in Drop. On Windows that read is compiled out, leaving the field never read and triggering dead_code. The supported Windows Build CI tier runs cargo clippy --all-targets --all-features --locked --target <Windows target> -- -D warnings (.github/workflows/build.yml:254), so this change fails that gate. Gate the path field and its initializer consistently with its Unix-only use, or otherwise avoid storing an unused field on Windows. This is a source-level portability finding; I did not run a Windows build or dispatch a workflow.

Verification: git diff --check main...HEAD passed. Through Devenv with MANYHANDS_REQUIRE_SANDBOX=0, ran by exact name: --test local_authoring a_direct_call_that_returned_leaving_a_pending_row_is_not_named_for_a_rowless_lease; --lib repository::recovery::call_lock_tests::a_row_is_not_at_work_once_the_lease_its_call_held_is_let_go; --test mutation_replay reenter::a_second_writer_held_off_by_the_lease_waits_for_the_live_peer_and_names_it. Each selected one test and passed; none skipped. Reviewed the implementer's broader evidence without repeating green suites. Next: fix the non-Unix unused field and return for review.

— reviewer, Dijkstra