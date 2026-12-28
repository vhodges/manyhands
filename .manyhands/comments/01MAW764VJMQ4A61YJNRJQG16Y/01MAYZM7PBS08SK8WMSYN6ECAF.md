---
id: 01MAYZM7PBS08SK8WMSYN6ECAF
item_id: 01MAW764VJMQ4A61YJNRJQG16Y
created_at: 2026-12-28T18:47:27.615731541Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review of main...7b6dec9ca, including the ticket/design, the whole diff, and Hamilton's implementation and verification evidence. The new discovery listing, entry-type basis, kind selection and reuse of the invalid-entry presentation cover the intended basic cases. No work files changed.

Important — recovery guidance is not valid for the removed-folder fixtures this change adds. src/results.rs:980-985 tells the person to move the entry aside and/or run context materialize, but deleting a registered worktree folder (tests/read_items/invalid_context.rs:108-118) leaves .git/worktrees/<ID>. After moving a replacement file/link aside, that registration remains too. Materialization calls branch_checked_out_in_another_worktree (src/repository.rs:2789), which canonicalizes every registered worktree path and refuses an absent path (12617-12632); it does not prune stale registrations. Thus the prescribed command cannot repair these cases. The implementer's open point is a real missing recovery step, not a verified guidance check. Please verify recovery for both unregistered branch-only and stale-registered cases, provide guidance that includes the needed Git registration cleanup (raise the fixed-wording conflict to the owner if necessary), and pin it in a cheap regression test. Keep write behavior unchanged.

Important — a pending local materialization is not recognized as operation_pending. src/repository/read/invalid_contexts.rs:193-205 checks lifecycle/poll records and now release_context, but not operation_records for prepare_context with target authoring-context-v1/<kind>/<ID>/Materialize (the target format is src/repository.rs:249-255). A local context materialize interrupted before worktree creation leaves precisely such a pending operation and a branch with no worktree; see the existing interruption row at src/repository/context_materialize_tests.rs:845-858. If the missing-worktree context was already indexed, subsequent reads retain no_worktree and advise starting materialization again, instead of reporting the unfinished operation as the ticket/design require. Please include the relevant unfinished local provisioning/materialization records, excluding completed/refused/abandoned records as appropriate, and extend the interruption coverage to read the item while stopped and after completion. Also check a context creation interrupted after making its branch, which enters the same newly visible state.

Minor — list_contexts' documentation (src/repository/discovery.rs:694-706) still says only directories are listed, Git is not asked, and a removed folder is not listed. Those are now the opposite of its behavior; update this and any affected listed_context documentation when addressing the findings.

Reviewer verification: devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --lib repository::context_materialize_tests::materialize_from_a_local_branch -- --exact passed (1 test, 0 failures/ignored; 11.54 seconds test time). This existing test confirms ordinary materialization/replay behavior but does not assert recovery from a stale registration or the read reason during interruption. No sandbox tests were selected or skipped. Other green checks were assessed from the implementer's evidence rather than rerun. Findings above are established by tracing the recovery and read paths; I did not modify the tests to reproduce them.

Next: implementer addresses the two Important findings, adds the focused coverage, and returns for review. Status: changes_requested.

— reviewer, Dijkstra