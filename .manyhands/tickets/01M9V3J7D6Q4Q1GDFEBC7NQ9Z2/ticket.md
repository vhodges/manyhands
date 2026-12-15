---
slug: vh-n6vpd
assignee: Vince Hodges <vince@imbas.ca>
queue: implementation
priority: 26
worker: Lovelace <noreply@manyhands.invalid>
worker_since: 2026-12-15T16:51:40Z
id: 01M9V3J7D6Q4Q1GDFEBC7NQ9Z2
title: A src/factory/ ticket can be approved before its outside-the-factory run is reported
type: gap
status: merge_approved
manyhands_managed: true
manyhands_kind: ticket
---
AGENTS.md ("Factory workers") says a ticket that changes `src/factory/` (or the CLI's factory verbs) has its factory tests run outside the factory before its approval. On vh-w4cqb the owner set `merge_approved` while that run was going, and the closer closed it at 17:29, about seven minutes before the run finished (it passed: 57 tests, none skipped). Nothing in the workflow waits for the run: the reviewer's `review_passed` notice reads the same with or without it.

Decided (owner, 2026-12-14): Option 1. The other options are not taken.

Option 1 (decided): the closer checks for it. Its steps in `working-on-a-ticket` (Factory mode) say: for a branch that changes `src/factory/` or the CLI's factory verbs, find a comment by a person recording the outside run on a commit whose code the branch still has; without one, comment and set `changes_requested`. A skill-text change the factory can make.

Option 2: the reviewer does not set `review_passed` on such a branch until the outside run is recorded, and says so in its comment.

Option 3: process only: the person approves such a ticket only after the outside-run comment; AGENTS.md says it already.