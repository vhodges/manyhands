---
slug: vh-2851e
deps:
- 01M9RPKQ22D6763HX50HN28X9E
queue: implementation
priority: 10
assignee: Vince Hodges <vince@imbas.ca>
id: 01M9T46ZDH1GT9NM1BTDHK6BER
title: A person's park resolution in the factory clone is committed under the factory's name
type: defect
status: merge_ready
closed_at: 2026-12-14T14:41:36Z
closed_by: Manyhands Factory <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: ticket
---
The owner resolved vh-gpypt's park in the factory clone's ticket worktree as the `manyhands-factory` skill says, and the merge commit (`b159adb2`) carries `Manyhands Factory <noreply@manyhands.invalid>`, the clone's `user.name` and `user.email`: a person's act recorded under the factory's name.

Found in Wave 07 Cycle 08b (vh-w8n63), running this project's factory; its execution ledger, `docs/plans/2026-12-13-wave-07-cycle-08b-running-the-factory-execution.md`, has the evidence (journey 7's conflict).

Where: the park steps of the `manyhands-factory` skill, in both copies (`skills/manyhands-factory/SKILL.md` and `.agents/skills/manyhands-factory/SKILL.md`), edited the same way. This ticket depends on vh-wvhfz, which edits the same section.

Options:

1. Skill text (recommended): the steps give the person's identity on the command line, `git -c user.name='<name>' -c user.email='<email>' merge …`, and the same for any commit the resolution makes.
2. Skill text: the steps have the person set `GIT_AUTHOR_NAME`, `GIT_AUTHOR_EMAIL`, `GIT_COMMITTER_NAME` and `GIT_COMMITTER_EMAIL` for the resolution's commands.
3. Code: the factory's clone keeps no `user.name` or `user.email` in its configuration and the dispatcher passes its identity to its own commits, so that a person's commit there fails until they give theirs. A change to `src/factory/` (find first where the clone's identity is set); it is worked in normal mode, with the real-sandbox tests run outside the factory, and does not fit this queue.

The owner has not chosen yet. Before changing anything, ask which option with status `waiting`, unless a comment of the owner's has chosen one.