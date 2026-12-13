---
slug: vh-wfzzd
deps:
- 01M9N86QJSJ10BE2TRAESHVF84
wave: '07'
id: 01M9QRP7TAYA36FSBQ60CECYSS
title: 'Wave 07 follow-up: one hub serving two repositories (journey 6), generic prompts and serves'
type: task
status: open
project: manyhands
team: core
manyhands_managed: true
manyhands_kind: ticket
---
Follow-up of Wave 07 Cycle 08b (vh-w8n63, `01M9N86QJSJ10BE2TRAESHVF84`), whose decision 3 (2026-12-13) deferred the hub journey until the owner adds a second repository. Cycle document: `01M9QK1TV23VAFTNN203FP6AAA` (docs/Cycles/wave-07-cycle-08b-running-the-factory.md), section "Explicit Exclusions And Downstream Obligations". Authorities: the Implementation Queues PRD's journey 6 ("One Hub, Two Repositories"), `MH-AGENT-003`, `MH-AGENT-004` and the Success Evaluation ("at least one hub serving more than one repository"); the RFC's "Required evidence" ("one hub serving two repositories") and its definitions' `serves`.

Obligations carried from Cycle 08b:

1. Choose the hub and the second repository; give the second repository a `.manyhands/config.toml` with a publication remote (direct mode: a hub in pull-request mode serves no repository), and its own instructions for factory workers.
2. Make the prompts serve a repository that has no `.agents/skills/working-on-a-ticket/SKILL.md` (Cycle 08's R-12 and obligation 3: `MH-AGENT-003` wants a hub's prompts generic), editing `src/factory/project_tests.rs`'s pins of the prompts' path and of `serves` being empty (`:102`, `:197-198`).
3. Add `serves` to this repository's `workflow.toml` if it is the hub (no command writes `serves`); approve the changed definitions on the factory's machine with `factory approve --digest`; demonstrate journey 6 with real harnesses, which completes the PRD's Success Evaluation and the RFC's required evidence. The factory's account (`deckhand`) pushes with a key on the owner's `vhodges` GitHub account, so the second repository needs no other access.
4. Revisit Cycle 08's R-13 (factory mode files no tickets) once a real run shows a worker's `ticket create` passing the guard (Cycle 08's obligation 5): factory mode forbids `ticket create`, so Cycle 08b's runs cannot show it.
5. If Cycle 08b leaves them open, it adds them here: Cycle 07b's U-2 (whether Claude Code exits non-zero when a usage limit ends a run, and the `rate_limit_event` rule; Cycle 08b's decision 6) and journey 4 (Cycle 08b's decision 11).

Depends on Cycle 08b, which sets the factory up and runs it.