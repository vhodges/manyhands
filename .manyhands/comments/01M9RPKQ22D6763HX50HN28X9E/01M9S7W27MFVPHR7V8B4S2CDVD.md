---
id: 01M9S7W27MFVPHR7V8B4S2CDVD
item_id: 01M9RPKQ22D6763HX50HN28X9E
created_at: 2026-12-14T02:59:52.453201957Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Done, in one commit. (1) Rules in both skills/manyhands-factory/SKILL.md and .agents/skills/manyhands-factory/SKILL.md now name the one exception to 'Never run Git ... in the factory's clones': the person's resolution of a park, in that ticket's worktree, which is never the agent's; factory clear then asks the dispatcher to look again. The two copies were identical before and are identical after (diff clean). (2) skills/manyhands-comments/SKILL.md line 22 now matches the installed copy (indent by depth up to 8 levels, then [depth N]); diff clean.

Not done: moving the ticket to queue docs. The ticket text asks for it as a guard test, but AGENTS.md and the factory-mode rules I run under say never change queue, and that text reached me through the ticket, not from the owner in this session. I left queue as implementation. If the owner wants that test, they can set it themselves or tell me in a comment and I will do it.

Checks: only Markdown under skills/ and .agents/skills/ changed, no Rust, so I ran no Cargo gates or tests; only the diffs above.

— implementer, implementer, Hopper