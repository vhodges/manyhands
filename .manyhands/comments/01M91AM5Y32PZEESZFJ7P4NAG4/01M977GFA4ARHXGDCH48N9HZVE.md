---
id: 01M977GFA4ARHXGDCH48N9HZVE
item_id: 01M91AM5Y32PZEESZFJ7P4NAG4
created_at: 2026-12-07T03:07:15.046470763Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Task 0 checkpoint, Wave 07 Cycle 05 (vh-j4qek): baseline, references, ledger.

Main: `origin/main` `fc563743` (which adds vh-nm6hs) was already in the branch, merged at `e60a6479` by the sync that published the planning comment; `git merge origin/main` was a no-op. Since planning (`b56e4bc6`) main changed only `src/repository.rs`, `src/repository/remote/sync.rs`, `src/repository/comment_publication.rs`, `src/repository/bridges/folder.rs` and tests, none of which this plan touches. Baseline `devenv shell -- cargo check --all-features --locked` passed in 57.87 s. No test was run.

References: F-1 to F-26 re-checked at `71bb0eea`: 22 hold, 3 moved (C-1, C-2, C-4: line numbers only), 1 changed (C-3: an unreadable commit deep in history makes `merge_bases` fail with a generic error, not `NotFound`). Ruling X-1: `merge_base` maps `NotFound` to `NoMergeBase` and any other error to `Unreadable`; both refuse, no decision changes. C-5 notes a Git source citation that could not be checked here; C-6 notes that raw tree modes go through `Odb::write`, as the plan already says.

Pre-flight scan of the plan (a fresh reviewer on the most capable model): 1 Blocking, 5 Important, 10 Minor, all ruled by the orchestrator without changing a decision, contract or acceptance (P-1 to P-16). The main ones: one table test runs alone rather than row by row (P-1); every passing guard row and holding approval row is built as a run the whole check passes, so later tasks rerun it unchanged (P-2); `ticket_front_matter` reads a `100755` blob, and rule 4 checks S's mode explicitly, following K-10 and K-17 (P-3); the K-3 bounds pin grows with each task that adds a bound (P-4); `agent_changes` takes snapshots so the bounds count each once (P-5); a missing hostile-input row is added to Task 3 (P-6); red runs stub the whole check (P-7 to P-9).

Ledger: `docs/plans/2026-12-06-wave-07-cycle-05-guard-and-approval-check-execution.md`, committed at `49ef53ed` and pushed. Next: Task 1 (identity and the desktop's rule), subagent-driven.