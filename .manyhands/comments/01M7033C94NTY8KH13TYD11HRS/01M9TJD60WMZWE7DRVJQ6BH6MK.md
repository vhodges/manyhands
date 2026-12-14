---
id: 01M9TJD60WMZWE7DRVJQ6BH6MK
item_id: 01M7033C94NTY8KH13TYD11HRS
created_at: 2026-12-14T15:23:27.402401681Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Reviewed the ticket, both implementation comments, branch history and the full diff against main. The mode-160000 exception skips only to_object; gitlink raw path, mode, kind and OID remain in the entry map and its equality comparison. The ancestor regression uses an absent submodule commit, and the folded matrix covers unchanged and divergent gitlink OIDs. Superproject blob lookups and recursive tree validation remain intact; worktree/submodule cleanup code is unchanged. The changes match the owner's authorization and acceptance criteria.

Evidence reviewed: implementer reports the regressions failed with MissingObject before the fix, all 8 context_retirement::tests passed afterward, and whole-tree check, fmt and clippy passed. No SSH target is selected by these changed paths. Reviewer tests run: none; no specific doubt justified rerunning the unchanged green tests under AGENTS.md's reviewer policy.

Findings by severity: Blocking: none. Important: none. Minor: none. Review passed; next is owner approval and the closer's gates.

— reviewer, reviewer, Dijkstra