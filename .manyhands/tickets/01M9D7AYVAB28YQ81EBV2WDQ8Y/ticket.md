---
slug: vh-a094c
id: 01M9D7AYVAB28YQ81EBV2WDQ8Y
title: The guard refuses a run's new tickets when the assigned ticket's file is on the primary
type: bug
status: open
project: manyhands
team: core
manyhands_managed: true
manyhands_kind: ticket
---
Found while Wave 07 Cycle 06b (vh-ydygm) was implemented, in its Task 9 (2026-12-09); the owner chose to record it as a Known Limit of Cycle 06b and fix it here, under its own review (Cycle 06b's decision 6).

The factory's guard (Wave 07 Cycle 05, `src/factory/guard.rs`, `check_assigned_file` at about :2005) checks the assigned ticket's file in every new commit of a run: its status must be one the agent may set and its protected keys (the reserved fields, `queue`, `assignee`, `worker` and `worker_since`) must equal the given ticket branch's. A commit that holds no copy of the assigned file is not checked. A new ticket's branch is built on the published primary, so when the assigned ticket's file is on the primary while the ticket is open (a ticket committed straight to the primary, not made with `ticket create`), every commit of the new ticket's branch carries the primary's copy. That copy differs from the given branch's (it lacks the worker record Cycle 06b writes before a run, and may lack status changes made on the branch), so the guard refuses the run with `reserved_field_changed` (or `status_not_allowed`), and the dispatcher flags the ticket. Confirmed with the real library and guard by Cycle 06b's Task 9 implementer.

Tickets made with `ticket create` live on their own branch and are not on the primary while open, so the normal flow is unaffected.

Likely fix: in a commit that does not descend from the given ticket branch, compare the assigned file with the version its own branch started from (the published primary's copy), so that only a change the run made counts; keep the check against the given branch for commits that descend from it, and keep the every-commit rule (a status set in one commit and restored in a later one is still refused). Add rows to the guard's table tests, and a security review of the change, as Cycle 05 had.

Acceptance: a run that creates a new ticket while working on an assigned ticket whose file is on the primary passes when it leaves the assigned file as given, and is still refused when any of its commits changes the assigned file's status or a protected key; Cycle 06b's Known Limit row for this case is turned around.