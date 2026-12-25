---
slug: vh-wvhfz
priority: 7
assignee: Vince Hodges <vince@imbas.ca>
queue: implementation
id: 01M9RPKQ22D6763HX50HN28X9E
title: The factory skill forbids Git in the factory's clones but has the person resolve a park there
type: defect
status: merge_ready
closed_at: 2026-12-14T12:06:28Z
closed_by: Manyhands Factory <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: ticket
---
`skills/manyhands-factory/SKILL.md` says, under `factory clear` (line 286), that the person resolves a conflict that parked a ticket in the ticket's worktree in the factory's clone. Under Rules (line 299) it says "Never run Git, or anything else, in a worker's folder or in the factory's clones." Make the rule name its one exception: the person's resolution of a park, in that ticket's worktree, which is never the agent's. Then `factory clear` asks the dispatcher to look again. Change both copies the same way: the published `skills/manyhands-factory/SKILL.md` and the installed `.agents/skills/manyhands-factory/SKILL.md`.

Also bring the published `skills/manyhands-comments/SKILL.md` line 22 into line with its installed copy, `.agents/skills/manyhands-comments/SKILL.md` line 22, which vh-yh1jn changed. The human output indents by depth up to 8 levels, then prints `[depth N]`.
