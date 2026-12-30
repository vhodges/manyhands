---
slug: vh-3tv0z
assignee: Vince Hodges <vince@imbas.ca>
id: 01M9T45029QHAJQCZBSZM5E5P3
title: Factory agents sign their comments with the agent's name twice
type: defect
status: done
closed_at: 2026-12-15T15:46:46Z
closed_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: ticket
---
Every factory comment ends "— implementer, implementer, Hopper" (and "— reviewer, reviewer, Dijkstra", "— closer, closer, Lovelace"). The definitions' prompts end "End every comment you add with the line: — implementer, {agent}, {worker}" (`.manyhands/factory/agents/implementer.md`, `reviewer.md` and `closer.md`), and `{agent}` is the agent's name, which here is its role. The comment's author is already the worker (`Hopper <noreply@manyhands.invalid>`).

Found in Wave 07 Cycle 08b (vh-w8n63), running this project's factory; its execution ledger, `docs/plans/2026-12-13-wave-07-cycle-08b-running-the-factory-execution.md`, has the evidence (every run).

This edits the factory's definitions under `.manyhands/factory/`, which a factory agent may not change (the guard's rule 4), so it is worked in normal mode. Each changed definition pauses its agent until the operator approves its digest (`factory approve --digest`), as journey 5 showed: plan the three approvals. The `manyhands-factory` skill's example definitions (both copies) carry the same line. Check whether `src/factory/project_tests.rs` or the RFC pins the sentence, and name any test edit for the owner's approval.

Options (the owner chooses):

1. "— {agent}, {worker}": "— implementer, Hopper".
2. "— {worker} ({agent})": "— Hopper (implementer)".
3. "— {worker}, {agent}": "— Hopper, implementer".
4. Drop the line: the comment's author already names the worker, and only the role is lost.

Decided (owner, 2026-12-15): Option 1, "— {agent}, {worker}" ("— implementer, Hopper"). Worked by the agent in normal mode; the test edit is `src/factory/project_tests.rs`, whose expected prompt line changes the same way.
