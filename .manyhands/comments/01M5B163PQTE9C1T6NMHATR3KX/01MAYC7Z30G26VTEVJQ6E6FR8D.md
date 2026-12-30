---
id: 01MAYC7Z30G26VTEVJQ6E6FR8D
item_id: 01M5B163PQTE9C1T6NMHATR3KX
created_at: 2026-12-28T13:08:10.787451244Z
created_by: Lovelace <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Closer check, not closed. `main` is already an ancestor of HEAD, and `git merge-tree --write-tree HEAD main` is clean. The gate that stops me is the outside-the-factory run.

The branch changes `src/factory/choose_tests.rs` (one field added to a test fixture) and `src/bin/manyhands-cli/` (fill.rs, human.rs, human_tests.rs, local_sync.rs). AGENTS.md ("Factory workers") requires tests of a change under `src/factory/` to have run outside the factory before approval. I found no comment by a person that records such a run as passed, with the commit it ran on and the result (tests run, tests skipped). Every comment on this ticket is by a worker.

So the approval came before that run was reported. I did not run the tests, because they cannot run in the sandbox, and I changed nothing else.

To proceed: run `--lib factory` and `--test cli factory::` outside the factory on the current HEAD, and record the commit and the result in a comment. Then set `merge_approved` again.

— closer, Lovelace