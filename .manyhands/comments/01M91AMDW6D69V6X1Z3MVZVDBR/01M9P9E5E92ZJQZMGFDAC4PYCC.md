---
id: 01M9P9E5E92ZJQZMGFDAC4PYCC
item_id: 01M91AMDW6D69V6X1Z3MVZVDBR
created_at: 2026-12-12T23:29:33.846159206Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Review-ready (2026-12-12). The branch is at `cd37adf1`, with main (`140682f3`) already merged; `git merge-tree --write-tree HEAD origin/main` is clean. The Cycle document's acceptance table is filled in: A1 to A3 are withdrawn by decision 17, A4 to A13 passed, and A14 waits on your review. The record is in the execution ledger, `docs/plans/2026-12-12-wave-07-cycle-08-project-factory-execution.md`.

What landed:
- Task 3 (`e18c2028`): `KeyReadiness` and `RepositoryService::selected_key_readiness`, which judge the selected key from its file at the time of the check and never prompt, and `publication_authorities`, which reads the SSH authorities of a registration's publication remote.
- Task 4 (`ab98f078`): `factory check`'s setup rows, `key` and `definitions:<name>` for each repository in `factory.toml`. Each row is computed from facts gathered from the factory's own data, and each reason is a fixed sentence that names no path.
- Task 5 (`42a30c45`): the CLI reports those rows. It opens the factory's data only once setup has created it, and `ready` now also needs the setup rows. The schema and golden are updated (25 rows, `key` last).
- Task 6 (`1de90b6f`): worker clones and the factory's own clone turn off Git's automatic gc, maintenance and commit-graph writes (`keep_git_from_the_commit_graph`).
- Task 7 (`b789ba28`..`b367c3ba`): the working-on-a-ticket skill's "Factory mode" section (G-0 to G-14), and AGENTS.md's "Factory workers" section with the corrected sentence about sandbox tests.
- Task 8 (`e846a66b`): this project's definitions: `.manyhands/factory/workflow.toml` and `agents/{implementer,reviewer,closer}.md`. The implementer and closer run on Claude Code with Sonnet, and the reviewer on OpenCode with gpt-6.2-sol (decision 5).
- Task 9 (`2fcf8d49`): the `manyhands-factory` skill in both skill trees, the overview's row for it, the operating verbs in autonomy, and the README.
- Task 10 (`6d78451b`): dated amendments to the Implementation Queues RFC and to the CLI contract's `factory check` row.

Withdrawn: K-1 and K-2 (`tun`), by decision 17. With `/dev/net/tun` available, pasta starts inside a worker. Even so, no network-using Manyhands sandbox can start inside another bubblewrap sandbox on this machine: there `no_new_privs` holds, pasta's command keeps only `CAP_NET_BIND_SERVICE`, `CAP_NET_ADMIN` and `CAP_SYS_ADMIN`, and a nested bubblewrap fails with "setting up uid map: Operation not permitted". The real-sandbox tests' shared start check starts both shapes, so every real-sandbox test skips in a worker under `MANYHANDS_REQUIRE_SANDBOX=0`. A ticket that changes `src/factory/` or the CLI's factory commands has those tests run outside the factory before approval (ruling F-1). The same experiments show that the loop's box does not run them either, despite Cycle 07's record.

Gate, run at `6d78451b` through Devenv:
- `cargo check`, `cargo fmt --check` and `cargo clippy -D warnings`: clean.
- Fast tier: 7,249 passed, 4 failed and 2 ignored, in 2 h 36 min. The four failures are the desktop scheduler tests that are known to fail under load, and all four passed when rerun alone.
- SSH tier: all eleven targets green, 1 h 43 min in all.
- After the documentation-only fix wave, I reran the tests that read the changed files: the `skills::`, `inventory::`, `recovery_tables::` and `factory_check_without_the_tools` cli tests; the factory `project_tests`, `workflow_tests` and `agent_tests`; and `read_contract` and `mutation_contract` in full. All are green.

Final whole-branch review (Opus 5.5, with security lenses on the key check and on the worker clone's settings): ready with fixes, with no Critical, 1 Important and 8 Minor. The fix wave made ten documentation fixes, and its scoped re-review found all ten addressed.

Rulings I made:
- P-1: the exact test paths.
- P-2: struct-literal edits are checked by clippy compiling them.
- P-3: Task 2 would also run the two hazard tests.
- P-4: task numbers are kept after decision 17, with Tasks 1 and 2 marked withdrawn.
- P-5: new text keeps each file's own wrapping style.
- F-1: the outside run of the real-sandbox tests covers any ticket that changes `src/factory/` or the CLI's factory commands, not only the sandbox files.
- F-8: `factory check`'s help summary is left short.
- F-9: `check_setting_up`'s single caller is left as it is.
- Two parked wording items are left as they are: the closer's merge commit, and AGENTS.md:27.
The other deferred Minor findings are listed in the ledger's Review and closure section, each with its reason.

Next, after your review: status `done`, then `ticket close --prepare` and its preview for your go-ahead. After that, Cycle 08's boxes in the Wave document, and the three planning documents promoted with you, each after a `poll once`. Native CI runs after merge, only if you approve it.