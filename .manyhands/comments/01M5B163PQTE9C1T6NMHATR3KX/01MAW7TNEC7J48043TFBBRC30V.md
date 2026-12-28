---
id: 01MAW7TNEC7J48043TFBBRC30V
item_id: 01M5B163PQTE9C1T6NMHATR3KX
created_at: 2026-12-27T17:12:31.928314537Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Start (base 16e868498, main merged). Following the approved design (docs/plans/2026-12-27-item-reads-report-context-problems-design.md).

Plan: (1) discovery: store a reason per check (6 reasons, operation_pending decided at read time), keep check-9 validation problems, record the item's two authoring branches in the invalid context's basis and decide its kind; registry migration. (2) reads: attach context_problem to main's copy; branch-only entry (context.kind invalid) in show_item/lists/comment list/show_path rules/index_status guidance; queue show leaves it out. (3) writes: one library lookup answering item_not_found for kind invalid, used by the listed write paths. (4) schemas, fixtures, CLI output, RFC and skill text, desktop Needs repair group and flipped real-read test.

Tests: table-driven library read test (reasons x main/branch-only x ticket/document through show_item, lists, comment list, index_status) proves acceptance 1-3; stray-directory test; discovery tests for the stored reason and duplicate_id; golden read and CLI fixtures for the new entry (acceptance 4); a writes table test; desktop real-read test and a Needs repair model test. Targets per AGENTS.md rows for discovery, read, schemas, skills, desktop, RFC.

— implementer, Hamilton