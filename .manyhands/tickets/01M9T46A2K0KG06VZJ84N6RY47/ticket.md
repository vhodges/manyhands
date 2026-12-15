---
slug: vh-8t0q1
assignee: Vince Hodges <vince@imbas.ca>
queue: implementation
priority: 28
worker: Dijkstra <noreply@manyhands.invalid>
worker_since: 2026-12-15T13:08:19Z
id: 01M9T46A2K0KG06VZJ84N6RY47
title: A person's clone keeps a factory-closed ticket's old state until it is retired
type: gap
status: changes_requested
manyhands_managed: true
manyhands_kind: ticket
---
After the factory closes a ticket, the person's own clone keeps the ticket's old local branch and worktree. `ticket show` then gives the status the person last saved (`merge_approved`), `comment list` lacks the closer's comment, and only `closure` reads `closed` from main. `poll once` reports the ticket `closed` with outcome `ok` and nothing to act on, and nothing tells the person to retire it. The desktop retires such tickets itself (`scheduler/retire.rs`, `retire_loop.rs`); the CLI does so only with `poll once --retire-completed` or `context retire`.

Found in Wave 07 Cycle 08b (vh-w8n63), running this project's factory; its execution ledger, `docs/plans/2026-12-13-wave-07-cycle-08b-running-the-factory-execution.md`, has the evidence (Findings, F-6).

Options (the owner chooses; they combine):

1. Skill: the `manyhands-factory` skill's "A person's part" gains a fourth step, in both copies: once the factory has closed a ticket, retire it in your clone (`poll once --retire-completed`, or `context retire --kind ticket`; the desktop does it itself).
2. CLI warning: a read of a closed ticket whose context is still active says so, for example a problem `retire_pending` on `ticket show` and `comment list`, so that a stale status is never read as current. A contract change: the RFC first.
3. CLI retires by itself: `poll once` retires a closed ticket's clean context as the desktop does, without `--retire-completed`. A contract change too, and it changes what a plain poll does to the person's worktrees.

Decided (owner, 2026-12-15, comment): Options 1 and 2, the skill step and the CLI warning on a closed ticket whose context is still active. Option 2 is a contract change: amend the RFC first. Option 3 is not taken.
