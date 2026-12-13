---
slug: vh-tmwwt
parent: 01M9N86QJSJ10BE2TRAESHVF84
wave: '07'
id: 01M9R0V2EX99BXNGB68NXV5HVW
title: Factory reviewer on openai/gpt-6.1-sol
type: task
status: done
project: manyhands
team: core
closed_at: 2026-12-13T15:56:20Z
closed_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: ticket
---
Wave 07 Cycle 08b (vh-w8n63), decision 25 (2026-12-13): the factory's reviewer moves from `openai/gpt-6.2-sol` to `openai/gpt-6.1-sol`. An imported OpenCode login routes only the models built into OpenCode 2.2.1, and 6.2 is not one of them (vh-psr14), so both of the reviewer's first runs failed with `provider.no-route`. This is also Cycle 08b's journey 5: a person's change to one agent's definition, pulled by the factory, which pauses that agent until the operator approves the new digest while the other agents carry on.

Change: `.manyhands/factory/agents/reviewer.md`'s `model` only; `src/factory/project_tests.rs:144`, which pins it (Cycle 08b's named edit E-4, decision 26); the `manyhands-factory` skill's example table (`skills/` and `.agents/skills/`, line 174). Historical documents stay as they are.

Checks: `factory::project_tests::this_projects_definitions` red with E-4 alone, then green; the `skills::` tests of `tests/cli`; the static gates. Worked in normal mode; an independent review; the owner's approval; `ticket close`.