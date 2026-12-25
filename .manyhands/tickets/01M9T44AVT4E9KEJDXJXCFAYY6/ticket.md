---
slug: vh-fbm9z
deps:
- 01M9S750PZRBYDHK7SZKN2R4Y4
queue: implementation
priority: 9
assignee: Vince Hodges <vince@imbas.ca>
id: 01M9T44AVT4E9KEJDXJXCFAYY6
title: Factory mode lets an implementer start the whole fast tier
type: defect
status: merge_ready
closed_at: 2026-12-14T14:37:28Z
closed_by: Manyhands Factory <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: ticket
---
In runs 4 and 10 of this project's factory the implementer, after running the tests relevant to its change, started the whole `--lib` fast tier as well. In run 4 Claude Code ended it at its 30-minute limit on a background command; in run 10 the implementer stopped it at its own 15-minute budget. Each time it took about half the run, with nothing finished. AGENTS.md's "Factory workers" asks the implementer for the static gates, the tests relevant to its change and the SSH targets the Development table selects by path: the fast tier is not among them.

Found in Wave 07 Cycle 08b (vh-w8n63), running this project's factory; its execution ledger, `docs/plans/2026-12-13-wave-07-cycle-08b-running-the-factory-execution.md`, has the evidence (Findings, F-3).

Where: `.agents/skills/working-on-a-ticket/SKILL.md`, section "Factory mode", the implementer's steps. Keep the `## Factory mode` heading as it is: `src/factory/project_tests.rs` pins it. This ticket depends on vh-yqtms, which edits the same file.

Options:

1. Skill text only (recommended): the implementer's step says plainly to run the static gates and only the tests relevant to the change, by exact name or module filter; never the whole fast tier or a whole SSH target; and to run a long command in the foreground with a timeout, not in the background.
2. Option 1, and the same sentence in AGENTS.md's "Factory workers", so that both places an implementer reads say it.
3. Option 1, and the implementer's definition prompt (`.manyhands/factory/agents/implementer.md`) names the limit too. A factory agent may not change a definition (the guard's rule 4), so this one is worked in normal mode, and the changed definition pauses the implementer until the operator approves its digest.

The owner has not chosen yet. Before changing anything, ask which option with status `waiting`, unless a comment of the owner's has chosen one.

Checks at review_ready: the static gates across the whole tree, and `factory::project_tests::` by name.