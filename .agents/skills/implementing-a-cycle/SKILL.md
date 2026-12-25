---
name: implementing-a-cycle
description: Use when implementing or resuming an approved Manyhands Cycle plan, addressing its review or CI failures, or delivering and closing that Cycle after explicit authorization.
---

# Implementing a Cycle

Complete the approved Cycle in its ticket branch/worktree, with evidence that
survives session changes and a clear distinction between local checks, the
branch's CI run and Build's dispatched platform runs.

**Required:** follow [Manyhands operations](references/manyhands-operations.md).
Load `manyhands-overview` first; use `manyhands-finding-work` for ticket reads,
`manyhands-tickets` for saves and closure, and `manyhands-comments` for
checkpoint comments. Use `manyhands-sharing-and-sync` for item publication
and `manyhands-recovery` for blocked or interrupted CLI operations. The shared
reference distinguishes ticket-owned Cycle artifacts from independently
managed documents, which use `manyhands-documents`.

## 1. Resume from evidence

Read current `AGENTS.md`, the ticket/comments, approved Cycle/design/plan, and
any execution ledger. Confirm implementation authorization and the execution
method; preserve approvals and user decisions already given. If approval is
missing, use `planning-a-cycle` to finish the reviewable artifacts first.

**Before new implementation, perform the
[worktree and merge preflight](references/worktree-preflight.md).**
Fetch current main and merge it into the existing ticket branch, even if
planning already merged it. Never rebase. If the branch is already current,
the merge is a no-op, and that is fine. Reconcile the plan's assumptions with
what main changed, without restarting completed tasks.

Use a durable, plan-specific ledger for task state, commit ranges, decisions,
review findings, and verification. Trust recorded completed work and inspect
contradictory evidence; compaction is not a reason to redispatch completed tasks.

## 2. Execute the approved tasks

Honor the chosen execution method. When subagent-driven development is selected,
use that skill if available: give each fresh implementer a bounded task brief,
global constraints, existing interfaces, owned files, and covering checks. Require
a concise result with changed files, commands/results, risks, and a clear return.
Keep overlapping implementations sequential; independent review follows each
task. The controller coordinates and sends code fixes back to the implementer.
Use inline execution when that is the agreed mode.

Write meaningful regression tests before behavior changes. Preserve existing
contracts, RFC exclusions, privacy rules, and recovery guarantees. Debug failures
from evidence rather than skipping tests. Record small implementation decisions;
return material scope or requirement changes for approval.

Review actual commit ranges from the recorded task base, not merely `HEAD~1`.
Resolve blocking findings and carry deferred findings explicitly into final review.
Avoid duplicate broad test runs without a changed tree, failure, or concrete doubt.
If a worker stalls, retrieve its diff and command state and resume or reassign the
remaining work; do not silently abandon it or redo verified tasks.

At plan checkpoints update the ticket with `manyhands-tickets` and add comments
with `manyhands-comments` from the registered main checkout. Do not fall back
to canonical filesystem writes when the CLI is blocked or unavailable. Record
progress, decisions, blockers, test evidence, and review readiness. Keep the ticket
open through implementation and unresolved review findings.

## 3. Verify and deliver

Follow [verification and delivery](references/verification-and-delivery.md).
Run the required Devenv checks for Rust changes, exercise supported front ends,
and obtain independent final review of the complete branch and deferred findings.

A Cycle is review-ready when its local gates pass (AGENTS.md's local CI tier
and the area's own tests) and the latest CI run that covers its last change CI
does not ignore is green. The regression suite runs nightly on main; Build
runs on other platforms only when dispatched, with the owner's approval each
time.

- A red nightly run, or a Build failure, found after merge is follow-on work
  in a separate session. Do not hold or reopen the merged Cycle for it.
- Report platform limitations honestly. Workflow YAML and Linux success do not
  prove Windows or macOS behavior.

Carry authorized work through review fixes. Push/create a PR only at its
authorization stage. Close through `manyhands-tickets` after review approval
and lifecycle preview approval; the close performs the merge and cleanup, not
a separate PR merge or worktree removal. Skill invocation or plan approval
alone does not grant those permissions; existing explicit authorization need
not be requested again. End with concrete links, verified results, and any
remaining gates.
