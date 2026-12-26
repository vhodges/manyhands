---
id: 01MAPK564CVW1F445E2GEXR95K
item_id: 01M4EHGE60PK1WQ8DM4FRJV9YF
created_at: 2026-12-25T12:35:13.69400731Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Checked against main at 6382349a on 2026-12-25: this is fixed at its root cause. Commit 2215834a ("fix: refresh committed authoring paths in the Git index", 2026-10-09, merged in 842fd167 for ticket 01M4GD0KKXW684QBA49F6EX3WE) added `refresh_owned_index` in src/repository.rs. The save path calls it after its commit and after a save that changes nothing (src/repository.rs, about lines 4928 and 4961), so the worktree's Git index matches the commit and a refresh no longer stores the committed file as uncommitted.

What is left: no test does what this ticket's acceptance asks, that is, save and commit an item through the authoring path in its worktree, refresh, and check that the stored source reads committed, then that an edit after the commit reads uncommitted.

The owner's view (2026-12-25): close this as mostly fixed, since the residual's cost and impact are low. It was left out of the factory queue for that reason.