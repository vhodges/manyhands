---
slug: vh-0vtgn
assignee: Vince Hodges <vince@imbas.ca>
id: 01M9T45N96V5YN208S6W41DTYJ
title: Nothing tells an agent that skills/ is the published source of the installed skills
type: gap
status: open
manyhands_managed: true
manyhands_kind: ticket
---
The repository keeps each published skill twice: `skills/<name>/` is what releases ship, and `.agents/skills/<name>/` (which `.claude/skills` links to) is the installed copy agents read. Nothing an agent reads says so. In vh-yh1jn the implementer changed only the installed `manyhands-comments` line and the reviewer passed it. On main, seven skills differ between their two copies: manyhands-comments (vh-wvhfz brings it into line), manyhands-finding-work, manyhands-overview, manyhands-polling-and-index, manyhands-recovery, manyhands-repositories and manyhands-tickets.

Found in Wave 07 Cycle 08b (vh-w8n63), running this project's factory; its execution ledger, `docs/plans/2026-12-13-wave-07-cycle-08b-running-the-factory-execution.md`, has the evidence (Findings, F-5).

Options (the owner chooses; they combine):

1. Say it: AGENTS.md (Structure) says that a change to a published skill edits both copies the same way, and names the skills that are project-only (only under `.agents/skills/`).
2. Bring the six other pairs into line, each difference shown to the owner, who says which side is right.
3. A test that fails when a published skill's two copies differ, so the drift cannot come back.
4. One copy: each published skill's `.agents/skills/<name>` becomes a link to `skills/<name>`, so there is nothing to keep in line. Check first what the release packaging and `.claude/skills` make of links.

Option 2 needs the owner at each difference, so this ticket is worked in normal mode, not by the factory.