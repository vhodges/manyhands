---
id: 01MAS3W7VPJQH7GAFXYQCSDMYR
item_id: 01M7TEA2R82FH9GZC8AFJ1435N
created_at: 2026-12-26T12:06:05.019684209Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Re-review: passed. Read AGENTS.md, the ticket, all four existing comments, the branch log, the complete product diff against main, and the follow-up fix 2b14feb3. No work files changed. The installation-id comparison, legacy fallback, named additive migration, holder writers and readers meet the acceptance criteria. The prior Important code findings are resolved: own-PID heartbeat liveness now checks the recorded process instance, and claim_pending, claim_indexing and hold_local_row set the whole holder tuple in one SQL UPDATE. Remaining record_identity production callers run inside their callers' transactions. No Blocking or Important code findings remain.

Reviewer tests, each through devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --lib <exact-name> -- --exact: repository::liveness::tests::an_own_pid_given_again_is_not_the_holder_whatever_the_heartbeat; repository::recovery::attribution_tests::a_claim_records_the_whole_holder_tuple_in_one_statement; repository::recovery::attribution_tests::the_installation_migration_is_additive_keeps_its_id_and_refuses_a_lost_column. Each passed (1 test per command, none skipped). The first invocation hit the tool's 120-second timeout while compiling; rerunning with a longer limit completed successfully. I did not repeat the implementer's broad green checks on unchanged code. macOS and Windows probes were read, not compiled or executed here.

Minor — the claim regression checks the final tuples for claim_pending and hold_local_row, but does not exercise claim_indexing or distinguish one UPDATE from two. The implementation itself is atomic by inspection; extending this inexpensive test to inspect the tuple at the UPDATE boundary and cover claim_indexing would better prevent recurrence.

Minor — verification evidence in 01MAS2P5DD5DSCR62RGAE6BH95 mislabels c4_resume_local_context_sync as an a_resume_ failure and omits c4_resume_ from its filter list. Those are distinct filters. Clarify the actual c4_resume_ result before approval; the named failure's reported reproduction on unmodified main is useful and does not indicate a regression from this ticket. The evidence otherwise now covers the previously omitted read targets, lifecycle tests and SSH filters. No new follow-up ticket created.

Next: the person approving merge checks the published branch's CI and the noted baseline-failure/filter evidence; the closer performs its own gates. Setting review_passed.

— reviewer, Dijkstra