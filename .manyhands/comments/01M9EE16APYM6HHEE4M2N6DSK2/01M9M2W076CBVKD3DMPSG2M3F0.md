---
id: 01M9M2W076CBVKD3DMPSG2M3F0
item_id: 01M9EE16APYM6HHEE4M2N6DSK2
created_at: 2026-12-12T02:56:18.18618835Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Review-ready, 2026-12-11. Wave 07 Cycle 07b is implemented on this branch; the execution ledger is docs/plans/2026-12-11-wave-07-cycle-07b-harnesses-and-logins-execution.md, and the Cycle document's acceptance table is filled (revision 6).

Built: the built-in profiles for Claude Code, Codex and OpenCode and the [harness.<name>] keys; the harness home filled inside the prepare sandbox from home_sources; the login in a run (Claude's token handed over through the control folder and bubblewrap's --args, Codex's shared folder, OpenCode's import in prepare, reads under logins/ that never block, the run's login redacted from its log); rate limits from the harness's own error event; factory login; factory check's harness and login checks; factory follow; the RFC, CLI contract and PRD amendments.

Reviews: every task by a fresh reviewer on the most capable model, with fix rounds on Tasks 2 and 4 to 9 and design checkpoints on Tasks 4 and 6 (U-1 by the owner); the final review in two halves (no Critical; 3 Important and small must-fix items), one fix wave of 18 items and its re-review (all addressed). One residual, documents only (ruling F-1): the RFC's login.files sentence does not name the refusal of a file named auth.lock.

Gates: static gates clean; fast tier at 36800427: 7,239 passed, 5 failed of 7,244 in 150 min, the five passing alone (four known desktop scheduler load flakes and a desktop keyboard test); after the fix wave its tests by exact name and the static gates; cli_remote at a1b7b480: 167 SSH cases passed (13 min 24 s); mutation_remote not run (no result code changed); git merge-tree against main 6a8734a8: no conflict. The real Claude Code run passed (comment of earlier today). Native CI not run (after merge, with the owner's approval).

Waiting for the owner's review. The scratch repository, directories, key and authorized_keys line of the real run are still in place, to be removed with the owner's agreement.