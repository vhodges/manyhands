---
slug: vh-s3hqv
queue: implementation
priority: 10
worker: Dijkstra <noreply@manyhands.invalid>
worker_since: 2026-12-25T20:30:25Z
id: 01MA4SHXTFRG03F64CPYF9ZBJE
title: 'no_c3_verb_echoes_a_sentinel can fail at random: the initials sentinel ''qx'' can occur in a temporary path'
type: defect
status: changes_requested
project: manyhands
team: core
manyhands_managed: true
manyhands_kind: ticket
---
Filed from Wave 08 Cycle 03 (vh-necew, `01M6RAA5FF2FN3M52QS8TW409W`) with the owner's go-ahead on 2026-12-18 (Cycle 03 decision 16), from its GitHub evidence runs on `775733e8`: Regression https://github.com/vhodges/manyhands/actions/runs/50295744610 and Build (regression, all) https://github.com/vhodges/manyhands/actions/runs/50295750329; details in Cycle 03's execution ledger (docs/plans/2026-12-17-wave-08-cycle-03-faster-regression-execution.md, "Task 7: the results").

`authoring_exits::no_c3_verb_echoes_a_sentinel` (`--test cli`) failed once, in Build's Linux x86_64 job, at `tests/cli/authoring_exits.rs:1177` (`assert!(!stdout.contains(sentinel))` for a refusal), and passed in the Regression job on the same commit and in every earlier run.

Likely cause: one of the five sentinels checked there is `INITIALS_SENTINEL`, the two letters `qx` (`:1077`). A refusal's stdout carries the repository's path (the answer's `scope.repository`), which holds a random temporary-directory name; two random letters match `qx` by chance often enough over the test's many commands. The assertion does not say which sentinel matched, so this is the likely cause, not a proven one.

Expected: the check cannot be met by chance: an initials sentinel that is checked only where initials could appear (a slug), or stdout with the fixture's own paths removed before the check, and the assertion names the sentinel it found.