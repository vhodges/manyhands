---
id: 01M90ZWFGE80BXA859MT2YYMAG
title: Implementation Queues PRD
manyhands_managed: true
manyhands_kind: document
---
# Implementation Queues Product Requirements Document

**Status:** Approved by the owner, 2026-12-04, version 0.2 included. Version 0.3's amendments were approved with Wave 07 Cycle 04's design on 2026-12-05, and the version on 2026-12-06. Version 0.4's amendments were approved with Wave 07 Cycle 05's design on 2026-12-06, and the owner's decisions 11, 16 and 17 to 20 of 2026-12-07 are recorded in it; the version was approved on 2026-12-07, with the Cycle's review.

**Version:** 0.4

**Owner:** The product owner maintains this document. Requirement IDs are stable once published; changes to intent or acceptance criteria require an updated version and changelog entry.

**Sources:** the [Implementation Queues design](../research/implementation_queues.md), agreed on 2026-12-04 (its decision record, decisions 1 to 15, is the authority for this PRD), and the design ticket vh-z9tge (`01M90YXW8DCBMGR0TRP6K05W6P`), which records the owner's later decisions on how this PRD and its RFC are organised.

## Changelog

### 0.4 - 2026-12-07

- Wave 07 Cycle 05 (vh-j4qek) amended three requirements, from its design's D-3 and the security review's decision 17. Each has a dated note under it.
- `MH-DISPATCH-002`: the forges' CI configuration is a person's to change, never an agent's (decision 17), so a ticket that needs one is done by a person.
- `MH-DISPATCH-003`: the third clause, "changes something outside what the agent may publish", is judged on the run's net result, as the RFC's decision 7 says; the status and the reserved fields of the ticket's files are checked in every commit of the run as well, by the Cycle document's decision 1, so a run that sets a reserved status in one commit and restores it in a later one is still refused.
- `MH-WORKFLOW-002`: a clean merge of the primary branch keeps an approval only when it merges file by file without renames and the close's own merge does not conflict (the Cycle document's decisions 2 and 6); a later approval cures two on parallel lines (decision 11); a key added to the ticket's front matter after the approval voids it (decision 16); a commit with no parents changes the status only when its `ticket.md` has one (decision 20); a commit at the factory's address that the dispatcher did not publish voids it (decision 12).
- Approved by the owner: the amendments with the Cycle's design, 2026-12-06; decisions 11, 16 and 17 to 20, 2026-12-07; the version, 2026-12-07, with the Cycle's review.

### 0.3 - 2026-12-06

- Wave 07 Cycle 04 (vh-r0fxr) amended three requirements, from its design's D-4. Each has a dated note under it.
- `MH-AGENT-001`: a set's `serves` is stated once, in its workflow, and not for each agent; a set with agent files and no workflow is invalid.
- `MH-AGENT-002`: narrowed, by the Cycle document's decision 2. A definition written through the CLI is approved by the write only when the file it replaced was absent or was the approved version, so a write never approves a pulled change nobody reviewed.
- `MH-AGENT-003`: a repository that two sets cover pauses every agent for it, and not only an agent whose name both sets define.
- Approved by the owner: the amendments with the Cycle's design, 2026-12-05; this version, 2026-12-06.

### 0.2 - 2026-12-04

- Owner decisions of 2026-12-04 on the [RFC](../RFC/implementation-queues.md)'s open questions, listed under "Decisions": workers share only the Nix store (`MH-WORKER-001`), and ready work is ordered by priority, then oldest first, in every repository (`MH-FACTORY-001`, `MH-FIELD-002`).
- Approved by the owner, 2026-12-04.

### 0.1 - 2026-12-04

- First draft, from the agreed design.
- Owner decisions of 2026-12-04, listed under "Decisions": what keeps an approval, standing consent for the factory, and the dispatcher's own identity and Manyhands data.
- Approved by the owner, 2026-12-04.

## Product Purpose

Implementation queues let a person hand tickets to agents that implement, review and close them, unattended, while the person decides what enters the factory and approves every change before it merges. It is the autonomous software factory pattern, built into Manyhands. It replaces `scripts/ticket-loop`, which does this in a rudimentary way for Manyhands today.

The factory is optional. A repository that does not configure it works exactly as it does without it. A repository that does configure it chooses its own agents, their duties and its own workflow, so other projects can use the feature with their own agents and their own process.

This PRD extends the [MVP PRD](mvp.md). Its terms (enabled repository, item, ticket, configured primary branch, checkpoint, close, promote, publication remote) and its requirements still apply, except where the next section says otherwise.

## Changes to the MVP PRD

When this PRD is approved, the MVP PRD's version 0.9 records these changes. Its other requirements are unchanged.

- **Standing consent for the factory** (decision 2). `MH-COLLAB-004`, `MH-COLLAB-005` and `MH-COLLAB-006` let Manyhands publish or merge only on a person's direct request or confirmation. For the factory only: starting the dispatcher is the operator's standing consent to publish agents' work that passes the guard (`MH-DISPATCH-003`), and a person's approval that still holds (`MH-WORKFLOW-002`) stands in for the close confirmation (`MH-DISPATCH-004`). Background polling still never publishes, and a person's own close and promote still need their confirmation.
- **Roadmap: priority and assignment.** This PRD delivers "a ticket priority and priority ordering of ready work" and the assignment half of "assigning tickets and claiming a ticket to work on" (Ticket Graph And Workflow Enhancements). Claiming a ticket stays on that roadmap: in the factory the dispatcher hands out work, so no claim is needed.
- **Roadmap: a resident process.** This PRD brings a resident process into scope for the factory on one machine only. General watching and triggers for servers and CI (Server-Side Change Watching and Automation) stay on the roadmap.
- **Hubs are not meta-repositories.** A hub repository shares factory definitions only. It is not the meta-repository propagation or multi-repository planning that the MVP PRD excludes and keeps on its roadmap.

The dispatcher's use of a passphrase-protected key needs no change: as `MH-CRED-001` says, Manyhands asks once per session (when the dispatcher starts in a terminal) and keeps the key unlocked for that session, or uses a key the operator loaded into an SSH agent.

## Goals

- Process tickets across repositories unattended, with one machine running the whole factory.
- A person decides what enters the factory, by putting a ticket in a queue, and approves every change before it merges.
- Agents, their duties and the workflow are configuration, not built in, so the feature is reusable. A repository with no definitions works exactly as it does today.
- Agents hold no publishing or forge credentials. The only credential in an agent's sandbox is the harness's own model login. Everything agents do reaches the remote through the dispatcher.

## Non-Goals

These are out of scope for this release. The Roadmap section says which are expected later.

- More than one dispatcher working the same queues, or a factory spread over several machines.
- Repositories in pull-request mode, including a hub in pull-request mode. Manyhands has no forge API, so the dispatcher could neither open nor watch a pull request, and the forge merge would be a second approval.
- macOS and Windows. The dispatcher and its workers run on Linux only.
- A view of the factory in the desktop app, a remote view of the dispatcher, or a web app.
- Planning fields other than `priority`: estimates, labels, deferral until a date and due dates wait for the automatic ticket planning design.
- Messaging between agents, an MCP server, and gates on external conditions, all rejected in the 2026-10-07 review. Agents communicate only through ticket fields, statuses and comments.
- Signed commits and approver lists. In this release anyone who can push to a repository can approve a change in it.

## Target Users

- **The operator:** a person who runs the factory on their machine, chooses which agents run there and how many, approves definitions, watches and stops the factory, and clears tickets it has set aside.
- **The approver:** a person who puts tickets in queues, sets their priority and assignee, reads the reviewer's notes and evidence, approves changes and answers agents that are waiting for a person. The operator and the approver may be the same person.
- **Collaborators:** people who pull a repository the factory works on. They see the agents' work, and which worker holds which ticket, through Manyhands as they see anyone else's.
- **Adopters:** people who configure the factory for their own projects, with their own agents and workflow.
- **Agents:** the factory's workers, which read and change tickets through the Manyhands CLI like any other user.

## Terms

- **Direct repository, pull-request mode:** a direct repository is one into whose primary branch Manyhands merges and publishes. A repository in pull-request mode changes its primary branch only through pull requests ([Pull-Request Mode RFC](../RFC/pull-request-mode.md)).
- **Queue:** a named stream of work. A ticket is in at most one queue. Queues with the same name in several repositories are one queue.
- **Queue owner:** the person a workflow names as the owner of a queue, who is notified about its tickets when nobody is assigned.
- **Agent:** a named role with duties: which tickets it takes (its filter), its prompt, its harness and model, and the statuses it may set.
- **Worker:** one running instance of an agent on this machine, working one ticket at a time. An agent can have several workers.
- **Harness:** the coding-agent program a worker runs, such as Claude Code, Codex or OpenCode.
- **Workflow:** the statuses the factory understands, the approval status, the statuses and fields reserved for a person, the queues and their owners, and the dispatcher actions attached to statuses.
- **Definitions:** the agents and the workflow, kept as configuration files in a repository. **Definition approval** is the operator's acceptance, on their machine, of a version of a definition.
- **Dispatcher:** the trusted process that runs the factory on one machine. It holds the publishing key, starts and watches the workers, hands out tickets and publishes all agent work.
- **Hub repository:** a repository that holds shared definitions for several repositories.
- **A person's change:** a change that reaches the dispatcher from the remote, rather than from one of its workers. Git identities are self-declared, so in this release this is the only test of whether a person made a change.
- **Approval:** a person's change that sets the workflow's approval status (`merge_approved` in this project's workflow) on a ticket.
- **Guard:** the dispatcher's check of an agent's work before it is published (`MH-DISPATCH-003`).
- **Flagged, parked, stuck:** three ways the factory sets a ticket aside until a person clears it. A ticket is flagged when the guard refuses an agent's work, parked when publishing meets a conflict, and stuck when its runs stop making progress or reach their limit.

## Scope

This release adds three optional ticket fields (`queue`, `priority`, `assignee`) and a published record of which worker holds a ticket, with filters and desktop editing; configurable agents and workflows, defined in a repository or a hub and run only at a version approved on the machine; a dispatcher that hands out work, guards and publishes everything agents do, closes approved tickets and hands tickets back to people; isolated worker environments with the three built-in harnesses and a custom one; the operating commands, the safety rails and the operating features of `scripts/ticket-loop`, and a terminal status view; and this project's own workflow as an example configuration. It covers direct repositories, with one dispatcher on one Linux machine.

## Requirement Conventions

The [MVP PRD's conventions](mvp.md) apply. This PRD's requirement areas are `FACTORY`, `FIELD`, `WORKFLOW`, `AGENT`, `DISPATCH`, `WORKER`, `OPS` and `TRUST`, none of which the MVP PRD uses. The [Implementation Queues RFC](../RFC/implementation-queues.md) and the RFC amendments it calls for own the technical decisions: file formats, how fields are represented, the name of the worker-record field, command names, the dispatcher's store, and how the guard and the approval check are computed. Status and type stay free text, as the canonical schema RFC says: the workflow gives statuses their meaning.

## The Factory

### MH-FACTORY-001: An Optional, Configurable Factory

**Priority:** Must

**Rationale:** The factory must be usable by other projects with their own agents and process, and must cost nothing to a project that does not use it.

**Acceptance Criteria:**

- A repository with no factory definitions behaves as it does without this release. No existing command needs a new argument or answers differently, apart from accepting, showing, filtering and ordering by the new optional fields, and the order of ready work (`MH-FIELD-002`), which becomes oldest first even where no ticket has a priority.
- An adopter can define their own agents, duties, statuses and queues without changing Manyhands. Manyhands has no built-in workflow and no status with built-in meaning.
- This project's workflow (`MH-WORKFLOW-003`) is expressed entirely as configuration, and the documentation offers it as an example to copy.

### MH-FACTORY-002: Replace the Ticket Loop for This Project

**Priority:** Must

**Rationale:** The factory is first used to run this project's own tickets, and it must do at least what `scripts/ticket-loop` does today so the script can be retired.

**Acceptance Criteria:**

- This project's tickets go from a queue to closure through the factory, with a person's approval before each merge.
- The factory provides the script's sandbox (`MH-WORKER-001`), harnesses (`MH-WORKER-002`), safety rails (`MH-OPS-002`) and operating features (`MH-OPS-003`).
- Agents no longer edit Manyhands files by hand: they read and change tickets through the Manyhands CLI (the script's "loop mode" is retired).
- The agent's result is read from the ticket (its status and comments), not from the last line of the agent's output.

## Ticket Fields

### MH-FIELD-001: Put a Ticket in a Queue

**Priority:** Must

**Rationale:** Putting a ticket in a queue is the deliberate act that lets agents work on it, so an unrelated edit can never move a ticket into automated work.

**Acceptance Criteria:**

- A ticket may name at most one queue. A ticket without a queue is never taken by any agent.
- A person can put a ticket in a queue, move it to another queue, and take it out of the factory by clearing its queue.
- When a ticket's queue is cleared or changed while a worker runs it, the run is not interrupted and its work is checked and published as usual. No new run starts unless the new queue is one the agent serves.
- Only a person can set or clear a ticket's queue (`MH-WORKFLOW-001`).
- Queues with the same name in several repositories are one queue: viewing a queue lists its tickets from every repository, and they are taken in one order (`MH-DISPATCH-001`).
- A ticket's queue is shown wherever its other fields are, and lists of tickets can be filtered by queue.

### MH-FIELD-002: Order Work by Priority

**Priority:** Must

**Rationale:** The factory needs an order in which to take work, and automatic ticket planning will need it too.

**Acceptance Criteria:**

- A ticket may have a priority: a whole number, where a smaller number is more urgent and `0` is the most urgent.
- A ticket without a priority is valid and comes after every ticket that has one.
- Lists of tickets can be filtered and ordered by priority.
- Ready work, and the tickets within each batch of the plan of open work, are ordered by priority, then oldest first by creation time, in every repository, including one where no ticket has a priority.
- Priority is the only planning field in this release.

### MH-FIELD-003: Name the Person Whose Move It Is

**Priority:** Must

**Rationale:** The factory hands tickets back to people (next actions, handoffs) and needs someone to hand them to. That person is not the queue and not the worker that holds the ticket.

**Acceptance Criteria:**

- A ticket may name one assignee, written as an identity (a name and an email address), like the identities Manyhands already records.
- Only a person can set or clear the assignee (`MH-WORKFLOW-001`). The factory never sets it.
- Lists of tickets can be filtered by assignee.
- Assigning a person does not put a ticket in a queue, and putting a ticket in a queue does not assign anyone.

### MH-FIELD-004: See Who Is Working on a Ticket

**Priority:** Must

**Rationale:** Collaborators should be able to see which worker is working on which ticket without asking the operator.

**Acceptance Criteria:**

- While a worker holds a ticket, the ticket records which worker it is and since when.
- The record is published when the worker takes the ticket, and cleared when the worker lets go of it: the ticket passes to another agent or to a person, or leaves the queue.
- The record is information, not a lock: it does not stop a person from editing the ticket.
- The record never changes the ticket's assignee.

### MH-FIELD-005: Edit and Filter the New Fields

**Priority:** Must

**Rationale:** The people who set these fields should be able to do it where they read the ticket, and other tools should be able to query them.

**Acceptance Criteria:**

- The CLI's ticket create and save set and clear `queue`, `priority` and `assignee`.
- The desktop's ticket details show and edit the three fields, with suggestions (known queues, and known identities for the assignee), and show the worker record. The desktop's ticket list filters by queue and assignee.
- A person can approve a change, and set the three fields, from the CLI or the desktop.
- The CLI, the desktop and other tools that read the repository index can filter tickets by the three fields.
- Ticket lists support the same structured conditions that agents' filters use (`MH-AGENT-001`): equality and "any of" on queue, status, type, project, team and assignee, readiness, and equality on a custom front-matter field.
- A ticket with a malformed value in one of these fields (for example, edited by hand) is reported as a problem on the ticket, is not silently corrected, and is not taken by any agent until it is fixed.

## Workflow

### MH-WORKFLOW-001: Configure the Workflow

**Priority:** Must

**Rationale:** Each project has its own statuses and its own idea of who does what. The factory must follow the project's workflow rather than impose one.

**Acceptance Criteria:**

- A workflow names the statuses the factory understands, exactly one approval status, the statuses and fields reserved for a person, the queues and their owners, and the dispatcher actions attached to statuses.
- The approval status, `queue` and `assignee` are always reserved for a person, whatever else the workflow says.
- A status reserved for a person is set, and a field reserved for a person is changed, only by a person's change. The guard refuses an agent's attempt (`MH-DISPATCH-003`).
- Which agent a status wakes is stated only by the agents' filters, not by the workflow, so that it is said in one place.
- A queue's owner is the one named by the workflow that governs the ticket's repository.
- Closure stays separate from status: a ticket is closed only by the close lifecycle, whatever its status says. Blocking stays derived from dependencies, and a blocked ticket is never taken.

### MH-WORKFLOW-002: A Person Approves Every Change Before It Merges

**Priority:** Must

**Rationale:** Unattended agents must never merge work that a person has not approved, and an approval must cover exactly what the person saw.

**Acceptance Criteria:**

- The dispatcher closes a ticket only when an approval of its branch still holds. No workflow can configure a close without an approval.
- An approval covers the ticket's branch as it stood at the commit that recorded the approval.
- After an approval, these changes keep it (decision 1): a change to the ticket's fields (its status, queue, priority, assignee or worker record), a comment, and a clean merge of the primary branch into the ticket's branch with no other change. Any other change voids it, including a change to the ticket's title or body and a change to any other file.
- A voided approval sends the ticket back through review and approval before any close.
- The approval check runs again immediately before the close.
- In this release anyone who can push to the repository can approve.

Amended 2026-12-07 by Wave 07 Cycle 05 (vh-j4qek; the Cycle's design D-3, the Cycle document's decisions 2, 3, 6, 11, 12, 16 and 20): the third bullet's clean merge of the primary branch keeps an approval when it merges file by file without renames and the close's own merge of the ticket's branch with the primary does not conflict, so a file renamed on one side and edited on the other, a file against a folder, or a primary that has moved since and conflicts with the ticket voids the approval, and a person merges and approves again. The listed fields are the ticket's `status`, `queue`, `priority`, `assignee`, `worker` and `worker_since`; any other key added to the ticket's front matter after the approval voids it, even with a null value, other than `parent` and `deps`. Two approvals on parallel lines, neither an ancestor of the other, leave no approval until a later approval that follows both cures them (decision 11). A person's change of the status that was made on a parallel line before the approval and merged after it revokes the approval, whether or not the dispatcher saw it from the remote, while a person's merge from a stale checkout that keeps the approved status does not (decision 3), and a commit with no parents changes the status only when its `ticket.md` has one (decision 20). A close status set by a run that did not begin at the approval status, or a commit at the factory's address that the dispatcher did not publish, voids the approval (decision 12). The [Implementation Queues RFC](../RFC/implementation-queues.md)'s "The approval check" gives the steps.

### MH-WORKFLOW-003: This Project's Workflow

**Priority:** Must

**Rationale:** This project is the factory's first user, and its workflow is the reference example for adopters.

**Acceptance Criteria:**

- This project's configuration uses these statuses, with `merge_approved` as its approval status:

| Status | Set by | Wakes |
| --- | --- | --- |
| `open` (with a queue) | a person | an implementer |
| `implementing` | the implementer | the same implementer, to resume |
| `waiting` | the implementer, when it needs a person | the implementer, once a person comments |
| `review_ready` | the implementer | a reviewer |
| `changes_requested` | the reviewer, or the closer when a final check fails | the implementer |
| `review_passed` | the reviewer | nobody: it is a person's turn |
| `merge_approved` | a person only | a closer |
| `merge_ready` | the closer, when the final checks pass | the dispatcher's close action |

- `waiting` and `review_passed` carry the notify action (`MH-DISPATCH-005`), and `merge_ready` carries the close action (`MH-DISPATCH-004`).
- An `implementing` ticket goes back to the worker that held it, or to another worker of the same agent when that one is gone.
- The reviewer leaves its notes and evidence (what it checked, which tests ran and their results) as one comment on the ticket, which is what the person reads before approving.
- The closer merges the latest primary branch into the ticket's branch and runs the final checks. If they pass, it sets `merge_ready` and the dispatcher closes the ticket. If a check fails or a conflict needs resolving, it leaves a note and sets `changes_requested`, and the ticket goes through review and approval again.
- The reviewer is a separate agent: the implementer no longer reviews its own work, and approval is no longer a person's comment.
- The final name of `merge_ready` is settled in the RFC.

## Agents and Definitions

### MH-AGENT-001: Define Agents

**Priority:** Must

**Rationale:** An agent's duties are what make the factory reusable: each project says what its agents do, with which tools.

**Acceptance Criteria:**

- An agent definition states its filter (the queues and statuses it serves, in the structured conditions of `MH-FIELD-005`), its prompt template, its harness and model, the statuses it may set, and any other repositories it serves.
- An agent's filter may also use two conditions that are not fields: "a person has commented since this agent last did" and "the branch has commits newer than the last review".
- Definitions are configuration files committed in the repository they belong to. A person can add and change them with CLI commands, and only what is on the primary branch is used.
- An agent's prompt template is filled in with the ticket for each run.

Amended 2026-12-06 by Wave 07 Cycle 04 (vh-r0fxr; the Cycle's design D-4): the first bullet's "any other repositories it serves" is stated once for the whole set, in the workflow's `serves`, as the [Implementation Queues RFC](../RFC/implementation-queues.md)'s decision 9 has it, and not once for each agent: an agent file has no `serves`. A set with agent files and no workflow is invalid.

### MH-AGENT-002: Approve Definitions on This Machine

**Priority:** Must

**Rationale:** A collaborator's commit must not change what runs unattended on someone else's machine.

**Acceptance Criteria:**

- The dispatcher runs a definition only at a version the operator approved on this machine.
- A definition the operator adds or changes through the CLI on this machine is approved by doing so.
- A new definition, or a change to one (a prompt, a harness, a command, a filter or the workflow), that arrives from the remote pauses the agents it affects and notifies the operator. They run again once the operator approves the new version.
- Definition approvals are kept on this machine and never committed.
- Definition approval covers definitions only. Changes to a repository's own content (its agent instructions, skills and build scripts) reach agents as they reach the people who work in the repository, bounded by the sandbox (`MH-WORKER-001`) and the guard (`MH-DISPATCH-003`).
- A repository that is added, or whose definitions change, is picked up without a separate import step.

Amended 2026-12-06 by Wave 07 Cycle 04 (vh-r0fxr; the Cycle's design D-4, the Cycle document's decision 2): the second bullet is narrowed. A definition the operator adds or changes through the CLI on this machine is approved by doing so only when the file it replaced was absent or was the approved version; when it was not (a change that arrived from the remote and nobody approved), the write commits and says the file still waits, so that a write never approves a pulled change nobody reviewed, and `factory approve` shows the pulled change and the write together against the approved version.

### MH-AGENT-003: Serve Several Repositories from a Hub

**Priority:** Must

**Rationale:** The factory must process tickets across repositories, and shared definitions belong in one place rather than copied into each repository.

**Acceptance Criteria:**

- A definition serves the repository it is in, and can also name other repositories it serves by their remote URL. The dispatcher maps each URL to the clone registered on this machine.
- The workflow that governs a ticket comes from the same place as the definitions that cover its repository.
- A repository covered by two definitions of one agent name pauses that agent for that repository. A repository covered by two workflows (its own and a hub's, or two hubs') pauses every agent for that repository. The operator is told why, and other repositories carry on.
- An agent working in a repository follows that repository's own agent instructions (its AGENTS.md and skills), so a hub's prompt templates can stay generic.

Amended 2026-12-06 by Wave 07 Cycle 04 (vh-r0fxr; the Cycle's design D-4): `serves` is per set, as the first requirement's note says, so a repository that two sets cover pauses every agent for it, the sources named, while other repositories carry on, and not only an agent whose name both sets define: a set without a workflow is invalid, so a repository covered by two sets is covered by two workflows, the third bullet's second case, which the first case, "two definitions of one agent name", falls under.

### MH-AGENT-004: Choose Which Agents Run Here

**Priority:** Must

**Rationale:** Capacity is a local, deliberate choice, and pulling shared definitions must not start anything.

**Acceptance Criteria:**

- The operator chooses which agents run on this machine and how many workers each has.
- These are local settings, never committed: which agents run and how many workers each has, sandbox and cache paths, harness logins, and the safety settings (`MH-OPS-002`).
- A collaborator who pulls definitions runs nothing until they choose to.
- Worker names and commit identities do not change when another repository adds an agent.

## The Dispatcher

### MH-DISPATCH-001: Hand Out Work

**Priority:** Must

**Rationale:** Each ticket must be worked by one worker at a time, in an order people can predict and control.

**Acceptance Criteria:**

- One dispatcher on one machine hands out all the work, and never gives one ticket to two workers at once.
- A free worker takes, across all the queues and repositories its agent serves, in one order: the ticket it already has in progress; then only tickets whose dependencies are closed; tickets with a priority before tickets without one, the most urgent first; then the oldest first, by creation time.
- A ticket is not taken when it is not in a queue, is blocked or closed, has a malformed factory field, or is flagged, parked or stuck.
- Before each run the worker's copy of the repository is brought up to date with the remote.

### MH-DISPATCH-002: Publish Agents' Work Through the Dispatcher

**Priority:** Must

**Rationale:** The guard and the approval only hold if every change an agent makes passes through the dispatcher before it reaches the remote.

**Acceptance Criteria:**

- Agents cannot publish. Their saves and comments are recorded locally, and the dispatcher publishes them after the guard checks them.
- An agent's work can publish only its assigned ticket and new tickets the agent created. A run that changes anything else (another existing ticket, a document or the primary branch) is refused like any other guard refusal.
- A ticket an agent creates is not in a queue (`MH-FIELD-001`), so nothing runs on it until a person puts it in one.
- Nothing inside a worker's sandbox can change what the dispatcher publishes or where it publishes it, including the worker's Manyhands data, host trust, unfinished operations, remote settings, Git configuration and Git hooks.
- Collaborators see the agents' published work as they see anyone else's: on the ticket's branch, with the worker's identity on each change.

Amended 2026-12-07 by Wave 07 Cycle 05 (vh-j4qek; the Cycle document's decision 17 and obligation 11): what an agent's work may publish excludes the forges' CI configuration (`.github/workflows/`, `.gitlab-ci.yml`, `Jenkinsfile` and the others the [Implementation Queues RFC](../RFC/implementation-queues.md)'s guard amendment lists), which a person changes, since a forge runs it with the repository's secrets on a pushed branch. The guard refuses such a change as it refuses any other outside what the agent may publish (`MH-DISPATCH-003`), and a ticket that needs one is done by a person. The refusal does not cover an agent's unchanged code that a person's own workflow runs, so the publication remote must run no CI with the repository's secrets or a write token on the factory's ticket branches.

### MH-DISPATCH-003: Guard What Agents Change

**Priority:** Must

**Rationale:** An agent that sets a status it should not, or approves its own work, must be stopped before the change leaves the machine.

**Acceptance Criteria:**

- The guard checks every new commit in a run, not only Manyhands saves, including edits to Manyhands files made by hand.
- It refuses a run when any of its commits sets a status the agent may not set, sets a status or changes a field reserved for a person, or changes something outside what the agent may publish (`MH-DISPATCH-002`).
- Nothing from a refused run is published. Its commits are kept on this machine for a person to inspect.
- The ticket is flagged, and the reason is given in the notice (`MH-DISPATCH-005`) and the status view (`MH-OPS-001`).

Amended 2026-12-07 by Wave 07 Cycle 05 (vh-j4qek; the Cycle's design D-3, the Cycle document's decisions 1 and 7): the second bullet's "any of its commits" holds for the status and the reserved fields of the ticket's files, which the guard checks in every commit of the run, so a run that sets a status or changes a field reserved for a person in one commit and restores it in a later one is refused, though it leaves nothing behind. The second bullet's third clause, "changes something outside what the agent may publish", is judged on the run's net result, as the [Implementation Queues RFC](../RFC/implementation-queues.md)'s decision 7 has it: a path the agent leaves as it was given, or that the published primary brought in, is not a change, and a path an "ours" merge reverts is. The guard also refuses the changes the RFC's amended rules list, among them a change to `.gitattributes`, `.gitmodules` or the forges' CI configuration (decision 17), which a person makes.

### MH-DISPATCH-004: Close Approved Work

**Priority:** Must

**Rationale:** Closing a ticket merges it into the primary branch and publishes it, which needs the key, so it is the dispatcher's job and never an agent's.

**Acceptance Criteria:**

- Steps that need the key are dispatcher actions that the workflow attaches to a status an agent sets. They are a fixed set built into Manyhands (close and notify), never commands a workflow defines.
- The close action uses Manyhands' existing ticket close, so the ticket is closed, merged into the primary branch and published as a person's close would be.
- The dispatcher's own commits (the close, its merges and the worker record) carry its own commit identity, a name with a no-reply address like a worker's (decision 3). The history shows that the factory closed the ticket, and the approval's commit shows who approved it.
- The dispatcher has its own Manyhands data, apart from the operator's, although it runs under the operator's account. Its identity, its copies of the repositories, its key selection and its state never mix with the operator's own use of Manyhands.
- The close action runs only when the approval holds (`MH-WORKFLOW-002`). When it does not, the ticket is not closed and is handed back to a person with the reason (`MH-DISPATCH-005`).
- A close that stops for recovery is reported to the operator, and the ticket is not closed again automatically.

### MH-DISPATCH-005: Hand Tickets Back to People

**Priority:** Must

**Rationale:** Unattended work stops at points where a person must act, and the right person must find out.

**Acceptance Criteria:**

- A ticket is handed to a person when an agent sets a status to which the workflow attaches the notify action, when the factory flags, parks or marks the ticket stuck, or when it refuses to close it.
- The notice goes to the ticket's assignee, or the queue's owner when nobody is assigned, or the operator when there is neither, and says why.
- Flagged and parked tickets are also reported to the operator, who clears them on this machine (`MH-OPS-001`).
- The operator is also told about events that concern the machine rather than one ticket: an agent paused for a definition approval or a conflict between definitions, a repository skipped for pull-request mode, and a worker or dispatcher failure.
- Notices go through a command the operator configures.

### MH-DISPATCH-006: Park Tickets That Meet a Conflict

**Priority:** Must

**Rationale:** Manyhands leaves conflicts to people, and one conflicting ticket must not stop the factory.

**Acceptance Criteria:**

- When publishing an agent's work meets a conflict (for example, a person edited the ticket during the run), the dispatcher parks the ticket and sends the notices (`MH-DISPATCH-005`). No agent's work is lost.
- The operator resolves the conflict with Manyhands' conflict recovery in the dispatcher's copy of the repository, and then clears the park.
- A parked ticket is not taken again until its park is cleared. Other tickets carry on.

Amended 2026-12-09 by Wave 07 Cycle 06b (vh-ydygm; the Cycle document's decision 2, and the Cycle's design D-4): the second bullet is narrowed. The dispatcher makes its own merges and publishes with a synchronization that never merges, so it leaves no Manyhands conflict in its copy of the repository. When publishing an agent's work meets a conflict, the ticket is parked, its worker record stays, and the work is kept aside under the run's refs in the dispatcher's copy, so no agent's work is lost. The operator resolves the park with Git, in the ticket's worktree in the dispatcher's copy of the repository (not with Manyhands' conflict recovery), and then clears the park with `factory clear` (Cycle 06c). The third bullet stands, and an unfinished resolution in the parked ticket's worktree does not stop the other tickets of the repository.

## Workers

### MH-WORKER-001: Isolated Worker Environments

**Priority:** Must

**Rationale:** Agents run unattended code on the operator's machine, and must not be able to reach the operator's credentials, checkout or other workers.

**Acceptance Criteria:**

- Each worker has its own sandbox, its own Manyhands data, its own copy of each repository it serves and its own commit identity.
- The home directory is read-only inside the sandbox, and these are hidden: the operator's SSH keys and SSH agent, Git and forge credentials, cloud and container credentials, the password store and keyrings, browser profiles, the desktop session bus, the operator's checkout and the operator's harness logins. The harness's own model login, which belongs to the factory and not to the operator, is the only credential there.
- The harness's skills, plugins and settings are copied fresh into the sandbox before each run, so one run cannot leave hooks for the next.
- A worker's commit identity is its own name with a no-reply address, so people and tools can tell agents' changes and comments from people's.
- The factory's package caches are its own, apart from the operator's. Workers share only a package store that no run can change (the Nix store); each worker has its own writable package caches and its own build output, so one run cannot plant code that another worker runs.
- Several workers, of one agent or of several, run at once: a build or a Manyhands write in one worker never waits for another worker's.

Amended 2026-12-10 by Wave 07 Cycle 07 (vh-pwd36; the Cycle's design D-6, and the Cycle document's departures from the RFC and the ticket): the second bullet's read-only home with hidden paths is replaced by no home of the operator's at all. Besides the worker's own folders of the factory directory (which by default lies under the operator's home), the sandbox mounts nothing of the operator's home: its `HOME` is the worker's own folder, empty before each run, and the things that bullet lists (the operator's SSH keys and SSH agent, Git and forge credentials, cloud and container credentials, the password store and keyrings, browser profiles, the desktop session bus, the operator's checkout and harness logins) are absent rather than hidden. The folders the operator names in `factory.toml`'s `sandbox_paths` are the only other part of the home a sandbox can read, read-only: a toolchain under the home is allowed, a credential or harness-login folder, the factory directory and the Manyhands data directory are refused, and credential files of known names inside an allowed folder are covered with an empty file. The worker program, bound read-only from the running executable, is the one other thing a sandbox mounts that may lie under the home (for example `~/.cargo/bin`). The operator's kernel keyring is closed to the sandbox, and its network reaches neither the host's services nor the link-local and metadata addresses. The end of that bullet, the harness's own model login as the only credential there, arrives with Cycle 07b.

Amended 2026-12-11 by Wave 07 Cycle 07b (vh-d0s9y; the Cycle document's K-4, K-5 and departure 1, and the Cycle's design D-5): the end of the second bullet, that the harness's own model login, which belongs to the factory and not to the operator, is the only credential in the sandbox, now holds, by the kinds of login of the Cycle's K-5. Claude Code's login is a long-lived token that `factory login --harness claude` keeps and a run gets in its harness's environment alone; Codex's is a folder, `logins/codex`, that every Codex worker mounts read-write; OpenCode's is an export that `prepare` imports into the run's home. None is the operator's own harness login, which stays absent: a harness's own credential files (`~/.claude/.credentials.json`, `~/.codex/auth.json`) may not be copied into a run, so naming `~/.claude` as a source is refused. The Cycle 07 note's statement that the sandbox mounts nothing of the operator's home now holds except for the `home_sources` the operator names in `factory.toml`: each is mounted read-only for `prepare` alone, which copies it into the run's home, so that the third bullet's skills, plugins and settings are copied fresh before each run; for a built-in harness a source must lie in the harness's own folders (`~/.claude`, `~/.codex`, `~/.agents`, `~/.config/opencode`), and what a source holds, a secret included, is in every run's home. The harness's sandbox itself still mounts none of the operator's home beyond the factory directory's folders: the worker's own and, for a shared login, `logins/<harness>` (Codex's, or a custom harness's). No version change, as Cycle 07's decision 23 made none.

### MH-WORKER-002: Choose a Harness

**Priority:** Must

**Rationale:** Adopters use different coding agents, and this project uses three today.

**Acceptance Criteria:**

- Claude Code, Codex and OpenCode are built in, each with its model chosen in the agent's definition.
- Any other harness can be used through a custom command template, which also says how to recognise its rate-limit refusals.
- A harness's rate-limit refusal leads to backoff (`MH-OPS-002`), not to a failed or stuck ticket.

## Operating the Factory

### MH-OPS-001: Set Up, Start, Stop and Watch the Factory

**Priority:** Must

**Rationale:** The operator must be able to run the factory and see what it is doing without reading logs.

**Acceptance Criteria:**

- The operator can set up each worker's environment, start the dispatcher and stop it.
- A stop lets each run in progress finish, then shuts the factory down in order. An immediate stop ends runs in progress: their work is kept and checked before anything from them is published, and each such run counts as one that made no commit.
- A terminal status view shows each worker, the ticket it is working on, the run's elapsed time, the ticket's run count and last result, and which workers and agents are idle or paused, and why.
- The operator can view a queue with its tickets from every repository and their statuses, list agents and workers and what each is working on, approve a waiting definition version, and clear a stuck, flagged or parked ticket.
- The dispatcher starts each worker, watches it, and restarts one that dies.
- A repository in pull-request mode is skipped, and a hub in pull-request mode serves no repository. The operator is told why, and other repositories carry on.

### MH-OPS-002: Safety Rails

**Priority:** Must

**Rationale:** Unattended runs must not loop, hang or spend without limit.

**Acceptance Criteria:**

- A run ends at the run timeout (3 hours by default). A run that times out or fails counts as one that made no commit.
- A ticket is stuck after two runs in a row that made no commit (any commit, including a status change, resets the count), or when it reaches the maximum number of runs (15 by default).
- A run that a harness's rate limit ended does not count toward either limit. The worker backs off and tries again later.
- A stuck ticket is not taken again until the operator clears it.
- The timeout, the maximum and the backoff are local settings. Run state (runs, stalls, last result) is kept on this machine and never committed.

### MH-OPS-003: The Script's Operating Features

**Priority:** Must

**Rationale:** The operator relies on these features of `scripts/ticket-loop` today.

**Acceptance Criteria:**

- Each run's log is kept, and the operator can follow a run live.
- A self-check reports whether the sandbox, the harnesses and their logins are ready, without running a ticket.
- The operator signs each harness in once under the factory's own login, separate from their own.
- Only one dispatcher runs on a machine. A second one refuses to start.
- The dispatcher looks for new work at an interval the operator sets.
- The operator can run the factory for one ticket and stop, run it until there is no work left and stop, or see what each worker would take next without running anything.

## Trust and Resilience

### MH-TRUST-001: No Publishing Credential in a Sandbox

**Priority:** Must

**Rationale:** The guards rely on agents being unable to reach the remote except through the dispatcher.

**Acceptance Criteria:**

- No SSH key, SSH agent, Git or forge credential, or Manyhands key material is reachable inside a worker's sandbox.
- The dispatcher publishes with the key the operator selects for it, under `MH-CRED-001` and `MH-NFR-003`: a passphrase-protected key is unlocked once when the dispatcher starts, or comes from an SSH agent the operator loaded, and the passphrase is never stored.
- No credential or secret appears in the factory's logs, notices or status view.

Amended 2026-12-11 by Wave 07 Cycle 07b (vh-d0s9y; the Cycle document's K-5, decision 12 and departure 6, and the Cycle's design D-5): the third bullet's "No credential or secret appears in the factory's logs" now holds for the run's own login, within limits. The host reads the run's login when the run starts and replaces every exact occurrence of its values in the output of each of the run's stages by `[login]` before the log is written: the token, Codex's `OPENAI_API_KEY` and its `id_token`, `access_token` and `refresh_token`, each of at least 16 characters (at most 4), a custom harness's shared JSON files' string values of at least 16 characters (at most 8), and the OpenCode export's string values of at least 16 characters (at most 64), each as far as its first 4 KiB. The limits: a value the harness writes during the run (a renewed token) and an encoded form (base64, URL-encoded, split) are not redacted; a value over 4 KiB is redacted only in its first 4 KiB; an export string that holds a control character other than newline and tab never matches, since the filter drops it first; a custom harness's shared file that is not JSON is not redacted; the redaction covers the log only, so a commit that holds the login, or the harness sending it over the network, is not prevented; and `factory follow` shows the log as redacted, not the harness's raw output. No version change.

### MH-TRUST-002: Recoverable, Without Silent Loss

**Priority:** Must

**Rationale:** The MVP PRD's recoverability and data-loss rules (`MH-NFR-006`, `MH-NFR-008`) must hold for unattended work too.

**Acceptance Criteria:**

- A dispatcher or worker interrupted during a run, while the guard checks a run's work, while publishing, or during a close, loses no work an agent recorded and publishes nothing the guard has not checked.
- On restart the dispatcher resumes, or reports what needs a person.
- Who changed a ticket, and what they changed, can be read from the ticket: its fields, its comments with their authors, the worker record and its branch's history. Why the factory set a ticket aside is in the notice and the status view.

### MH-TRUST-003: Linux Only in This Release

**Priority:** Must

**Rationale:** The sandbox the factory relies on is Linux-only, and process handling on macOS has a known issue to resolve first.

**Acceptance Criteria:**

- The dispatcher and its workers run on Linux. On other platforms the commands that start them say that the factory is not available there.
- The new fields, editing definitions and viewing queues work on every platform Manyhands supports.

## End-to-End Acceptance Journeys

### From Queue to Closure

1. A person puts a ticket in a queue, gives it a priority and an assignee, and publishes the change.
2. A free implementer worker takes it and works on it. Collaborators see which worker holds it. The worker records its progress through the CLI and sets `review_ready`, and the dispatcher checks and publishes each run's work.
3. A reviewer worker takes it, leaves one comment with its notes and evidence, and sets `review_passed`. The assignee is notified.
4. The person reads the comment, sets `merge_approved` and publishes it. A closer worker merges the latest primary branch, runs the final checks and sets `merge_ready`.
5. The dispatcher confirms the approval still holds and closes the ticket, merging it into the primary branch and publishing it.

This journey demonstrates `MH-FIELD-001`, `MH-FIELD-002`, `MH-FIELD-003`, `MH-FIELD-004`, `MH-WORKFLOW-002`, `MH-WORKFLOW-003`, `MH-DISPATCH-001`, `MH-DISPATCH-002`, `MH-DISPATCH-004` and `MH-DISPATCH-005`.

### Changes Requested and a Voided Approval

1. A reviewer sets `changes_requested`, and the implementer takes the ticket again and returns it for review.
2. After a person approves, the closer's final checks fail. It leaves a note and sets `changes_requested`, which keeps the approval for now.
3. The implementer's next change to the code voids the approval, and the ticket goes through review and approval again before any close.

This journey demonstrates `MH-WORKFLOW-002` and `MH-WORKFLOW-003`.

### An Agent Needs a Person

1. An implementer asks a question in a comment and sets `waiting`. The ticket's assignee is notified, or the queue's owner if nobody is assigned.
2. The person answers in a comment and publishes it, and the implementer resumes.

This journey demonstrates `MH-DISPATCH-005` and `MH-AGENT-001`.

### The Guard Refuses an Agent's Run

1. An agent's run includes a commit that sets `merge_approved`, or changes the ticket's queue.
2. The dispatcher publishes nothing from that run and flags the ticket. The assignee (or the queue's owner) and the operator are notified with the reason, and no agent takes the ticket until the operator clears it.

This journey demonstrates `MH-DISPATCH-003` and `MH-WORKFLOW-001`.

### A Pulled Definition Change Waits for Approval

1. A collaborator changes an agent's prompt and pushes it. The operator's machine pulls the change.
2. The dispatcher pauses that agent and notifies the operator. Other agents carry on.
3. The operator approves the new version on their machine, and the agent runs again with it.

This journey demonstrates `MH-AGENT-002`.

### One Hub, Two Repositories

1. A hub repository's definitions serve two repositories, both registered on the operator's machine.
2. Tickets queued in both are worked by the same agents, in one order across both.
3. Each repository's own agent instructions apply to the work in that repository.

This journey demonstrates `MH-AGENT-003`, `MH-AGENT-004` and `MH-DISPATCH-001`.

### Conflict, Stuck Ticket and Stop

1. A person edits a ticket while an agent works on it, and publishing the agent's work meets a conflict. The ticket is parked and the notices are sent, and other tickets carry on. The operator resolves the conflict and clears the park.
2. Another ticket's runs twice in a row end without a commit. It is marked stuck, the notices are sent, and the operator clears it.
3. The operator stops the factory immediately during a run. After a restart the dispatcher resumes, the interrupted run's work is checked before anything from it is published, and nothing is lost.

This journey demonstrates `MH-DISPATCH-006`, `MH-OPS-001`, `MH-OPS-002` and `MH-TRUST-002`.

## Success Evaluation

The release succeeds when this project's own tickets are worked from a queue to closure by the factory, with the owner's approval before each merge, and `scripts/ticket-loop` is retired. The journeys above are demonstrated with real repositories, real harnesses and at least one hub serving more than one repository. Simulated runs or fabricated evidence do not establish success.

## Risks And Decisions

### Risks

- **Unattended publishing with the operator's key:** a fault in the guard or the approval check could publish or merge work nobody approved. Accountable role: Security Lead. Mitigation: nothing from a run is published unless every commit in it passes the guard, the guard checks every commit rather than only Manyhands saves, and the approval is checked again immediately before closing. The RFC defines the checks and their tests.
- **Self-declared Git identities:** a commit's author is whatever the committer says, so neither approvals nor fields reserved for a person can be tied to a particular person. Accountable role: Security Lead. Mitigation: in this release only a change from the remote counts as a person's, and anyone who can push can approve; signed commits and approver lists are roadmap work.
- **Instructions that reach agents through repository content:** ticket text, comments and repository files are input to agents, and a collaborator can change them without approval. Accountable role: Security Lead. Mitigation: the sandbox holds no publishing credential, and the guard bounds what an agent's work can change.
- **A resident process:** MVP PRD 0.5 removed resident CLI operation from the MVP. This PRD brings one into scope for the factory. Accountable role: Technical Lead. Mitigation: the RFC defines the dispatcher's interaction with the desktop's polling and with other writers in the same repositories.
- **Cost of isolation:** a copy of each repository per worker costs a cold build and a build directory each. Accountable role: Technical Lead. Mitigation: each worker keeps its package caches and build output between its runs, and workers share the Nix store; measure before optimising further.
- **Harnesses outside Manyhands' control:** harness commands, output and rate limits change without notice. Accountable role: Technical Lead. Mitigation: the custom command template, and reading results from the ticket rather than from harness output.
- **Overlap with project-defined fields:** vh-4wqvr adds free-form front-matter fields with filters, and vh-wahys adds declared fields. Accountable role: Technical Lead. Mitigation: the RFC defines how the three official fields relate to them. Neither known deployment uses `queue`, `priority` or `assignee` as a front-matter field today (vh-z9tge), so no migration is expected.

### Decisions

Made by the owner on 2026-12-04, after the first draft.

1. **What keeps an approval** (`MH-WORKFLOW-002`). The design said any commit after an approval other than a clean merge of the primary branch voids it, but the closer's own `merge_ready`, its notes, the worker record and a person's comment are all commits, so no close could pass. Changes to the ticket's fields and comments keep the approval; a change to the ticket's title or body, or to any other file, voids it.
2. **Standing consent for the factory** (Changes to the MVP PRD). Starting the dispatcher is the operator's standing consent to publish agents' work that passes the guard, and a held approval stands in for the close confirmation, for the factory only.
3. **The dispatcher's own identity and Manyhands data** (`MH-DISPATCH-004`). The dispatcher commits under its own identity, so the history shows the factory closed a ticket rather than reading as if the operator had closed it by hand. Because it runs under the operator's account, it has its own Manyhands data directory, apart from the operator's.

Made by the owner on 2026-12-04, answering the RFC's open questions (version 0.2):

4. **Workers share only the Nix store** (`MH-WORKER-001`). A writable cache shared between workers would let one run plant code, such as a Cargo configuration or a patched package source, that every other worker then runs, on other repositories. Only the Nix store, which its daemon keeps immutable, is shared; each worker has its own language package caches.
5. **One ready order everywhere** (`MH-FACTORY-001`, `MH-FIELD-002`). Ready work is ordered by priority, then oldest first, for people and the factory alike. In a repository without priorities the ready list, which lists newest activity first today, lists oldest first.

## RFC Dependencies

- **Implementation Queues RFC (new):** the definitions and the workflow, their files and definition approval; the dispatcher, its store, the guard, the approval check and publishing; worker environments and harnesses; the operating commands; how the factory relates to vh-4wqvr, vh-wahys and vh-0ry0a. It amends the RFCs below where its sections say so, and the exact wording of those amendments is written at Cycle planning.
- **Canonical content and comment schema RFC:** the three fields and the worker record.
- **Ticket relationships and short codes RFC:** priority in the ordering of ready work and of the plan.
- **Repository/index persistence and refresh RFC:** indexing and filtering the fields; the structured conditions.
- **CLI contract RFC:** the new inputs and filters, and the factory's commands.
- **Desktop information architecture and editor RFC:** the three fields and the worker record in the ticket details, and the list filters.
- **Application runtime and polling RFC:** the resident dispatcher alongside the desktop and other writers.
- **Authentication and credential-handling RFC:** the dispatcher's unattended use of the key, its key selection in its own Manyhands data, and the dispatcher's and workers' identities.
- **Git workflow and conflict/recovery RFC:** publishing agents' work from the dispatcher's copy, the approval check, and parking a conflict.
- **Pull-Request Mode RFC:** skipping repositories in pull-request mode now, and the factory's later pull-request mode.
- **Test and compatibility strategy RFC:** testing the dispatcher, the guard and the approval check without real harnesses, and the Linux-only platform.

## Roadmap

- **A remote view of the dispatcher,** and a web view of its status. This is probably preferable to anything in the desktop app.
- **Several dispatchers on several machines,** with a claim between machines: the first to publish a claim wins, with a lease that expires.
- **macOS,** with another sandbox, and either a fix for libgit2's socket inheritance or the child-process mitigation in [Future Ideas](../future-ideas.md).
- **Planning fields beyond priority,** with the automatic ticket planning design.
- **Repositories in pull-request mode,** with the forge's merge as the approval: the workflow skips `merge_approved`, the dispatcher publishes the branch and records the link, and the person merges the pull request.
- **Signed commits and approver lists,** partly in place of pull requests and as part of a broader set of governance features (the MVP PRD's Expanded Governance and Access Models).
