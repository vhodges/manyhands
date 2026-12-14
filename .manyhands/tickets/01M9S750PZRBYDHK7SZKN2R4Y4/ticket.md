---
slug: vh-yqtms
queue: implementation
priority: 5
assignee: Vince Hodges <vince@imbas.ca>
id: 01M9S750PZRBYDHK7SZKN2R4Y4
title: 'Retire the ticket loop: delete scripts/ticket-loop and the skill''s loop mode'
type: task
status: merge_ready
closed_at: 2026-12-14T11:12:00Z
closed_by: Manyhands Factory <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: ticket
---
Retire `scripts/ticket-loop`, the sandbox loop that ran the working-on-a-ticket skill before this project had its factory. The factory now works this project's tickets (Wave 07 Cycle 08b, vh-w8n63, design Part H), so the loop and its mode go.

Change these live files, and nothing else:

- Delete `scripts/ticket-loop` (888 lines; nothing calls it).
- `.agents/skills/working-on-a-ticket/SKILL.md`: remove the "Loop mode (`MANYHANDS_LOOP=1`)" section and every loop sentence, so that the skill has normal mode and factory mode only. Among them: the description's "including when that prompt is run repeatedly in a loop"; "This is the loop-friendly variant of `implementing-a-cycle`" (say what the skill is without the loop); the "Sandbox loop, only when `MANYHANDS_LOOP=1`" paragraph under "Choose the operating mode"; and the loop asides in the steps ("In loop …", "Loop mode uses canonical edits and driver publication instead", "Loop mode replaces this step below", "loop mode leaves all cleanup to the owner/driver", "or plain `review_ready` in loop mode before the PR", and the like). Keep the `## Factory mode` heading and the file's path exactly as they are: `src/factory/project_tests.rs` pins that line, and the factory's prompts name `.agents/skills/working-on-a-ticket/SKILL.md`, section "Factory mode".
- `.agents/skills/working-on-a-ticket/references/formats.md`: remove the "Sandbox-only canonical formats (`MANYHANDS_LOOP=1`)" section (its ticket status, closing and comment-file formats) and the loop sentences in the sections normal mode uses (in the comment bodies, "loop mode accepts …" and "in loop mode include it in …"). Keep everything normal mode uses, and retitle "Comment bodies (both modes)".
- `AGENTS.md`, Development: in "They cannot start inside another bubblewrap sandbox, `scripts/ticket-loop`'s box or a factory worker's", drop "`scripts/ticket-loop`'s box". Dogfooding Workflow: in the bullet "Exception: `working-on-a-ticket` status edits and closure keep that skill's own procedure until it is revised. Its loop runs in sandbox clones without the main checkout's registration; C3 does not change that skill.", remove only the second sentence; keep the first, which also covers normal mode.
- `.agents/skills/implementing-a-cycle/references/manyhands-operations.md`: remove "The sole existing exception is `working-on-a-ticket` with `MANYHANDS_LOOP=1`; its sandbox procedure is not a general fallback."

Leave every historical document as it is (`docs/plans/`, `docs/Cycles/`, `docs/Waves/` and the RFCs): they record what was.

Checks at review_ready: the static gates across the whole tree, as AGENTS.md's "Factory workers" gives them; `factory::project_tests::` by name, since it reads the skill's Factory mode line; and this search, which must find nothing: `grep -rniE "ticket-loop|MANYHANDS_LOOP|loop mode|loop-friendly|sandbox loop|run repeatedly in a loop" AGENTS.md .agents/skills scripts`.

The loop's clone and state on the owner's machine (`~/work/src/manyhands-loop` and its cache and harness folders) are the owner's to delete, not this ticket's.
